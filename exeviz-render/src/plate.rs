//! The [`Plate`] trait and its render options (design §7.1).
//!
//! A plate is one composition: it takes a finished [`Features`] value and a
//! [`RenderOpts`], and returns a pixmap. Nothing else. In particular a plate
//! never sees the input file (invariant B1, §2.2) and never reads the clock,
//! the environment, or the working directory (§10 mechanisms 2 and 11) — the
//! render is a pure function of `(Features, RenderOpts, versions)`.
//!
//! This module is the seam the twelve plates implement, plus the two numbers
//! every plate's geometry is written against — the 2048² reference canvas and
//! the `[512, 8192]` clamp of §7.1 — and the three self-descriptions §7.1
//! added when the design went from two plates to twelve: [`Tier`] (what a
//! plate needs from `Features` in order to be a picture at all),
//! [`FurnitureMode`] (what `--no-furniture` means for it) and [`CostClass`]
//! (its advisory wall-clock class at 2048², which is also what splits the
//! golden set, §11.3).
//!
//! # What is deliberately *not* here
//!
//! `RenderOpts` does **not** carry `treatment` and `orchestration`. Those name
//! types the score owns and the score lands in PR 24; adding a defaulted field
//! that one plate reads moves no pixel in the other eleven, so extending this
//! struct then is not a [`FOUNDATION_VERSION`](crate::FOUNDATION_VERSION)
//! event even though the enum would live in a foundation file (PR plan,
//! Phase A, item 3).
//!
//! `ArcWeighting` is **gone**, with the mandala it served (Resolved Question 4
//! is void). Nothing else read it.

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

/// What a plate needs from `Features` in order to be a picture at all (§7.1).
///
/// The generalisation of "raw salvage renders the tapestry only" (§4.10): a
/// `Tier::Bytes` plate draws from the byte tier alone and is available under
/// `--raw-salvage`; a `Tier::Code` plate *is* a construction over functions or
/// call edges, and with `code.functions` empty there is no organism, no flock
/// and no music — only an empty frame with a caption, which §7.1 rules is
/// worse than declining.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tier {
    /// Byte tier only. Renders under `--raw-salvage` (§4.10).
    Bytes,
    /// Needs a non-empty code tier. Named with `--raw-salvage` it is a usage
    /// error (exit 2); reached with an empty code tier for a reason the user
    /// did not choose it is an input error (exit 3).
    Code,
}

impl Tier {
    /// How `exeviz plates` spells this tier (§8.2).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Tier::Bytes => "bytes",
            Tier::Code => "code",
        }
    }
}

impl fmt::Display for Tier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// How a plate carries its caption, and therefore what `--no-furniture` means
/// for it (§7.1, §7.4.5).
///
/// Twelve plates do not agree about captions, and pretending they do would
/// mean either a band over a full-bleed marbled sheet or a flag that silently
/// does nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FurnitureMode {
    /// The shared band (§7.4.5); `--no-furniture` removes it.
    Band,
    /// The plate draws its own cartouche inside the composition;
    /// `--no-furniture` suppresses that.
    Integral,
    /// The plate has no furniture; `--no-furniture` is a documented no-op,
    /// which `exeviz plates` marks so the no-op is discoverable.
    None,
}

impl FurnitureMode {
    /// How `exeviz plates` spells this mode (§8.2).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            FurnitureMode::Band => "band",
            FurnitureMode::Integral => "integral",
            FurnitureMode::None => "none",
        }
    }

    /// Does `--no-furniture` do anything on this plate?
    ///
    /// `false` for [`FurnitureMode::None`] — the documented no-op §8.2 wants
    /// discoverable rather than surprising.
    #[must_use]
    pub fn honours_no_furniture(self) -> bool {
        !matches!(self, FurnitureMode::None)
    }
}

impl fmt::Display for FurnitureMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Advisory wall-clock class at 2048² (§12.1).
///
/// Consumed by `--plate all` messaging and by the golden-set split (§11.3) —
/// it is *advisory*, so a plate whose measured cost drifts within its class is
/// not a defect, and one that leaves its class is a `cost()` to correct.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CostClass {
    /// ≤ 15 s at 2048².
    Fast,
    /// ≤ 30 s at 2048².
    Medium,
    /// ≤ 120 s at 2048².
    Slow,
}

impl CostClass {
    /// How `exeviz plates` spells this class (§8.2).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            CostClass::Fast => "fast",
            CostClass::Medium => "medium",
            CostClass::Slow => "slow",
        }
    }

    /// The class's advisory ceiling at 2048², in seconds (§7.1, §12.1).
    #[must_use]
    pub fn budget_secs_at_reference(self) -> u32 {
        match self {
            CostClass::Fast => 15,
            CostClass::Medium => 30,
            CostClass::Slow => 120,
        }
    }
}

impl fmt::Display for CostClass {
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
    /// Draw this plate's furniture (§7.4.5); what that means depends on the
    /// plate's [`FurnitureMode`]. Default on; `--no-furniture` is the
    /// full-bleed escape, and a documented no-op on `FurnitureMode::None`.
    pub furniture: bool,
}

impl Default for RenderOpts {
    fn default() -> Self {
        RenderOpts {
            size: DEFAULT_SIZE,
            furniture: true,
        }
    }
}

impl RenderOpts {
    /// Options with `size` clamped into `[MIN_SIZE, MAX_SIZE]` (§7.1).
    #[must_use]
    pub fn new(size: u32, furniture: bool) -> Self {
        RenderOpts {
            size: size.clamp(MIN_SIZE, MAX_SIZE),
            furniture,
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
/// Implementors are zero-sized and registered in the static, ordered list of
/// [`crate::plates`]; `id`, `version` and `description` are what
/// `exeviz plates` prints and what the PNG `tEXt` chunks record (§7.4.4), and
/// [`Plate::requires`], [`Plate::furniture_mode`] and [`Plate::cost`] are the
/// three self-descriptions the CLI and the harnesses read instead of keeping a
/// table of their own — a table that would be a second place to forget a
/// plate.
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
    ///
    /// §7.2.4 asks it to say whether the plate is a *map* (per-element) or a
    /// *summary* (aggregated), so a user choosing a plate knows what they are
    /// getting.
    fn description(&self) -> &'static str;

    /// What this plate needs from `Features` (§7.1).
    fn requires(&self) -> Tier;

    /// How this plate carries its caption (§7.1, §7.4.5).
    fn furniture_mode(&self) -> FurnitureMode;

    /// This plate's advisory wall-clock class at 2048² (§7.1, §12.1).
    fn cost(&self) -> CostClass;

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
        assert_eq!(RenderOpts::new(1, true).size, MIN_SIZE);
        assert_eq!(RenderOpts::new(u32::MAX, true).size, MAX_SIZE);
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
    }

    #[test]
    fn the_three_self_descriptions_spell_themselves_the_way_the_cli_prints_them() {
        // `exeviz plates` prints these strings (§8.2) and a test elsewhere
        // pins the column order; here we pin the vocabulary itself, because a
        // renamed value is a changed CLI contract and not a refactor.
        assert_eq!(Tier::Bytes.name(), "bytes");
        assert_eq!(Tier::Code.name(), "code");
        assert_eq!(FurnitureMode::Band.name(), "band");
        assert_eq!(FurnitureMode::Integral.name(), "integral");
        assert_eq!(FurnitureMode::None.name(), "none");
        assert_eq!(CostClass::Fast.name(), "fast");
        assert_eq!(CostClass::Medium.name(), "medium");
        assert_eq!(CostClass::Slow.name(), "slow");
        // …and the `--no-furniture` no-op is a property of the mode, so the
        // CLI can say so without a table of plate ids.
        assert!(FurnitureMode::Band.honours_no_furniture());
        assert!(FurnitureMode::Integral.honours_no_furniture());
        assert!(!FurnitureMode::None.honours_no_furniture());
        // §7.1's ceilings, which §11.3's golden split reads.
        assert_eq!(CostClass::Fast.budget_secs_at_reference(), 15);
        assert_eq!(CostClass::Medium.budget_secs_at_reference(), 30);
        assert_eq!(CostClass::Slow.budget_secs_at_reference(), 120);
        assert!(CostClass::Fast < CostClass::Slow);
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
