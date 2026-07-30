//! The [`Plate`] trait and its render options (design §7.1).
//!
//! A plate is one composition: it takes a finished [`Features`] value and a
//! [`RenderOpts`], and returns a pixmap. Nothing else. In particular a plate
//! never sees the input file (invariant B1, §2.2) and never reads the clock,
//! the environment, or the working directory (§10 mechanisms 2 and 11) — the
//! render is a pure function of `(Features, RenderOpts, versions)`.
//!
//! v1 ships two plates, and neither lands here: the tapestry is PR 10 and the
//! mandala is PR 11. This module is the seam they implement, plus the two
//! numbers every plate's geometry is written against — the 2048² reference
//! canvas and the `[512, 8192]` clamp of §7.1.

use core::fmt;

use exeviz_core::features::Features;
use tiny_skia::Pixmap;

/// The canvas size every coordinate in §7.2 and §7.3 is quoted at.
///
/// Stroke widths and font sizes scale linearly with `size / 2048` (§7.1); see
/// [`RenderOpts::scale`].
pub const REFERENCE_SIZE: u32 = 2048;

/// Default `--size` (§7.1): the reference canvas itself.
pub const DEFAULT_SIZE: u32 = REFERENCE_SIZE;

/// Smallest canvas §7.1 permits. Also the golden-image fast size (§11.3).
pub const MIN_SIZE: u32 = 512;

/// Largest canvas §7.1 and §12.3 permit.
pub const MAX_SIZE: u32 = 8_192;

/// Section-arc weighting for the mandala (§7.2.1, Resolved Question 4).
///
/// Render-side geometry only: it never reaches `exeviz-core`, touches no
/// `Features` field, and so cannot move the fingerprint or the sketch. Both
/// modes are libm-free — `sqrt` is an IEEE-exact basic operation (§10.11).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ArcWeighting {
    /// `w_i = sqrt(vsize_i)` — the default; tempers lopsided binaries.
    #[default]
    Sqrt,
    /// `w_i = vsize_i` — the strictly literal mapping.
    Proportional,
}

impl ArcWeighting {
    /// The spelling `--arc-weighting` takes and `exeviz plates` prints.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            ArcWeighting::Sqrt => "sqrt",
            ArcWeighting::Proportional => "proportional",
        }
    }
}

impl fmt::Display for ArcWeighting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Everything a plate may vary that is not derived from `Features` (§7.1).
///
/// `size` is clamped to `[MIN_SIZE, MAX_SIZE]` by every constructor here, so a
/// plate may take `opts.size` at face value: an out-of-range CLI value becomes
/// a clamped render, never a panic and never an 8 GiB allocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RenderOpts {
    /// Canvas edge in pixels; the canvas is always square. Clamped to
    /// `[512, 8192]`.
    pub size: u32,
    /// Draw the poster furniture band (§7.4.5). Default on for both plates
    /// (Resolved Question 6); `--no-furniture` is the full-bleed escape.
    pub furniture: bool,
    /// Consumed by the mandala only (§7.2.1).
    pub arc_weighting: ArcWeighting,
}

impl Default for RenderOpts {
    fn default() -> Self {
        RenderOpts {
            size: DEFAULT_SIZE,
            furniture: true,
            arc_weighting: ArcWeighting::Sqrt,
        }
    }
}

impl RenderOpts {
    /// Options with `size` clamped into `[MIN_SIZE, MAX_SIZE]` (§7.1).
    #[must_use]
    pub fn new(size: u32, furniture: bool, arc_weighting: ArcWeighting) -> Self {
        RenderOpts {
            size: size.clamp(MIN_SIZE, MAX_SIZE),
            furniture,
            arc_weighting,
        }
    }

    /// The same options at a different (clamped) size.
    #[must_use]
    pub fn with_size(self, size: u32) -> Self {
        RenderOpts {
            size: size.clamp(MIN_SIZE, MAX_SIZE),
            ..self
        }
    }

    /// The same options with furniture forced on or off.
    #[must_use]
    pub fn with_furniture(self, furniture: bool) -> Self {
        RenderOpts { furniture, ..self }
    }

    /// The same options with a different section-arc weighting.
    #[must_use]
    pub fn with_arc_weighting(self, arc_weighting: ArcWeighting) -> Self {
        RenderOpts {
            arc_weighting,
            ..self
        }
    }

    /// `size / 2048` — the linear scale every §7.2/§7.3 coordinate is
    /// multiplied by (§7.1).
    ///
    /// Both operands are exactly representable and the quotient is a single
    /// IEEE division, so this is bit-identical everywhere (§10.11).
    #[must_use]
    pub fn scale(self) -> f64 {
        f64::from(self.size) / f64::from(REFERENCE_SIZE)
    }

    /// A length quoted for the 2048² reference canvas, in this render's pixels.
    #[must_use]
    pub fn px(self, at_reference_size: f64) -> f64 {
        at_reference_size * self.scale()
    }
}

/// Why a render could not be produced.
///
/// Rendering is a total function of well-formed `Features`, so this type is
/// deliberately small. It exists for the two things that are not the plate's
/// fault: a canvas the allocator refused, and a sidecar whose *values* are
/// structurally wrong in a way `Features::verify` would have rejected — a
/// hand-edited `fingerprint`, a packed field that does not decode. Neither is
/// a panic: §9.6 reserves panics for internal invariant violations, and a
/// hand-edited sidecar is an input, not a bug.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenderError {
    /// `Pixmap::new` refused the canvas — the size is out of range for
    /// tiny-skia, or the allocation failed.
    Canvas {
        /// Requested canvas width in pixels.
        width: u32,
        /// Requested canvas height in pixels.
        height: u32,
    },
    /// A `Features` field is present but unusable (§3.9's `verify()` rejects
    /// these; a hand-edited sidecar can still carry one).
    MalformedFeatures {
        /// Dotted path of the offending field, e.g. `identity.fingerprint`.
        field: &'static str,
        /// What was wrong with it.
        detail: String,
    },
}

impl RenderError {
    /// Shorthand for [`RenderError::MalformedFeatures`].
    #[must_use]
    pub fn malformed(field: &'static str, detail: impl Into<String>) -> Self {
        RenderError::MalformedFeatures {
            field,
            detail: detail.into(),
        }
    }
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RenderError::Canvas { width, height } => {
                write!(f, "could not allocate a {width}x{height} canvas")
            }
            RenderError::MalformedFeatures { field, detail } => {
                write!(f, "features field `{field}` is unusable: {detail}")
            }
        }
    }
}

impl std::error::Error for RenderError {}

/// One composition (§7.1).
///
/// Implementors are zero-sized and registered in a static, ordered list by the
/// CLI (PR 10); `id`, `version` and `description` are what `exeviz plates`
/// prints and what the PNG `tEXt` chunks record (§7.4.4).
pub trait Plate {
    /// Stable identifier: `"mandala"`, `"tapestry"`. Appears in
    /// `exeviz:plate`, in `--plate`, and in every layer-seed context (§6.1),
    /// so changing one reshuffles that plate's randomness.
    fn id(&self) -> &'static str;

    /// This plate's `PLATE_VERSION` (§2.5). Bumped whenever the plate's output
    /// changes for the same `Features`; stamped into `exeviz:plate_version`.
    ///
    /// Deliberately **not** part of any seed context (§6.1): a version bump
    /// must not reshuffle layers that did not change.
    fn version(&self) -> u32;

    /// One line, shown by `exeviz plates`.
    fn description(&self) -> &'static str;

    /// Render this plate.
    ///
    /// # Errors
    /// [`RenderError::Canvas`] when the pixmap cannot be allocated, and
    /// [`RenderError::MalformedFeatures`] when a sidecar field is present but
    /// unusable. Degenerate-but-valid inputs — zero functions, one section, an
    /// empty class map — are not errors: they render.
    fn render(&self, features: &Features, opts: &RenderOpts) -> Result<Pixmap, RenderError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_is_clamped_by_every_constructor() {
        assert_eq!(RenderOpts::new(1, true, ArcWeighting::Sqrt).size, MIN_SIZE);
        assert_eq!(
            RenderOpts::new(u32::MAX, true, ArcWeighting::Sqrt).size,
            MAX_SIZE
        );
        assert_eq!(RenderOpts::default().with_size(0).size, MIN_SIZE);
        assert_eq!(RenderOpts::default().with_size(99_999).size, MAX_SIZE);
        assert_eq!(RenderOpts::default().with_size(1024).size, 1024);
    }

    #[test]
    fn the_clamp_bounds_are_the_ones_the_design_fixes() {
        // §7.1 fixes the range and §12.3 the ceiling; both are promises to a
        // user with a `--size` flag, and neither is visible in a rendered
        // pixel, so nothing else would notice them moving.
        assert_eq!(MIN_SIZE, 512);
        assert_eq!(MAX_SIZE, 8_192);
        assert_eq!(DEFAULT_SIZE, 2_048);
        assert_eq!(REFERENCE_SIZE, 2_048);
    }

    #[test]
    fn defaults_are_the_documented_ones() {
        let opts = RenderOpts::default();
        assert_eq!(opts.size, 2048);
        assert!(opts.furniture, "furniture is on by default (RQ 6)");
        assert_eq!(opts.arc_weighting, ArcWeighting::Sqrt);
        assert_eq!(ArcWeighting::default(), ArcWeighting::Sqrt);
    }

    #[test]
    fn scale_is_exact_at_the_reference_size_and_its_halves() {
        // Powers of two divide exactly, so these comparisons are exact rather
        // than approximate — which is the point of §10.11's IEEE-exact rule.
        assert!(RenderOpts::default().scale().to_bits() == 1.0_f64.to_bits());
        assert!(
            RenderOpts::default().with_size(1024).scale().to_bits() == 0.5_f64.to_bits(),
            "size/2048 must be a single exact division"
        );
        assert!(RenderOpts::default().with_size(512).px(8.0).to_bits() == 2.0_f64.to_bits());
    }

    #[test]
    fn errors_print_something_actionable() {
        let canvas = RenderError::Canvas {
            width: 8192,
            height: 8192,
        };
        assert!(canvas.to_string().contains("8192x8192"));
        let bad = RenderError::malformed("identity.fingerprint", "not 64 hex chars");
        assert!(bad.to_string().contains("identity.fingerprint"));
        assert!(bad.to_string().contains("not 64 hex chars"));
    }
}
