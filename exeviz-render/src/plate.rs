//! The [`Plate`] trait and its render options (design §7.1).
//!
//! A plate is one composition: it takes a finished [`Features`] value and a
//! [`RenderOpts`], and returns a [`RenderOutput`] — a pixmap, plus the §12.3
//! caps that bound while it drew ([`CapReport`], the channel `exeviz:caps` is
//! written from). Nothing else. In particular a plate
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
//! # The two fields PR 24 added, and why they were not a version event
//!
//! `RenderOpts` carries [`Treatment`] and `Option<Orchestration>` (§7.1),
//! which name types the score owns; PR 11 deliberately did not add them and
//! PR 24 did. Adding a defaulted field that **one** plate reads moves no pixel
//! in the other eleven, so it is not a
//! [`FOUNDATION_VERSION`](crate::FOUNDATION_VERSION) event even though the
//! enums live in a foundation-adjacent module (PR plan, Phase A, item 3) —
//! and "provably" there means the golden set says so, which it does: every
//! other plate's pixel golden came back byte-identical.
//!
//! `ArcWeighting` is **gone**, with the mandala it served (Resolved Question 4
//! is void). Nothing else read it.

use core::fmt;

use exeviz_core::features::Features;
use tiny_skia::Pixmap;

use crate::score::{Orchestration, Treatment};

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
    /// How the binary is read as music (§13.3). **Consumed by the score plate
    /// only**, and ignored with a stderr note by every other plate (§8.2) —
    /// it is a *musical* choice rather than a playback setting, so it changes
    /// the page.
    pub treatment: Treatment,
    /// Who plays it (§13.4); `None` takes the treatment's own default, which
    /// is what `--orchestration auto` means. Score plate only, as above.
    pub orchestration: Option<Orchestration>,
}

impl Default for RenderOpts {
    fn default() -> Self {
        RenderOpts {
            size: DEFAULT_SIZE,
            furniture: true,
            treatment: Treatment::default(),
            orchestration: None,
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
            ..RenderOpts::default()
        }
    }

    /// The same options reading the binary as `treatment` (§13.3).
    #[must_use]
    pub fn with_treatment(self, treatment: Treatment) -> Self {
        RenderOpts { treatment, ..self }
    }

    /// The same options played by `orchestration`; `None` is
    /// `--orchestration auto` (§13.4).
    #[must_use]
    pub fn with_orchestration(self, orchestration: Option<Orchestration>) -> Self {
        RenderOpts {
            orchestration,
            ..self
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

/// Which of a plate's §12.3 render caps **bound** during one render — the
/// channel `exeviz:caps` (§7.4.4) is written from.
///
/// §12.3 gives every plate a row of caps and a selection order, and says each
/// one "is reported in the PNG's `exeviz:caps` key when it binds". A plate is
/// the only thing that knows whether one did, so a plate has to be able to say
/// so; before this type existed it could not, and §11.8.1 rule 3 stood in for
/// the missing channel by making a plate *prove* its caps could not bind.
///
/// # Order is the specification, so this never sorts
///
/// §7.4.4: "a comma-separated list of the cap names from §12.3, **in that
/// table's order**". The order is per plate, so alphabetical would be
/// coincidence rather than compliance — a plate records its caps in its own
/// row's order and this preserves that order exactly. Insertion order, a
/// `Vec`, a linear de-duplication: no hash container anywhere on the path
/// (§10 mechanism 3, and `clippy.toml` bans `HashMap`/`HashSet` tree-wide).
///
/// # Why `&'static str`
///
/// Every cap name in §12.3 is a compile-time constant, and keeping the type
/// that way has two consequences worth more than the flexibility it costs: a
/// report costs no allocation until a cap actually binds (`Vec::new` does not
/// allocate), and a name cannot be built at run time from a count — which
/// would put a data-dependent string into a `tEXt` key that §7.4.4 specifies
/// as a fixed vocabulary.
///
/// # What a cap may depend on — read this before writing the eleventh plate
///
/// **A cap may bind as a function of `Features`, of [`RenderOpts`], or of
/// both.** The tempting stronger rule — "caps are a function of the sidecar
/// alone" — happens to describe the two plates that exist and is *false* as a
/// contract: §12.3 gives orrery "1.1 M stipple candidates **per 2048² scaled by
/// area**", which is a budget on render cost and therefore a cap whose binding
/// depends on the canvas. Forbidding that would leave the plate unable to
/// report the cap it is most likely to hit, which is the opposite of why this
/// channel exists.
///
/// **What that obliges, and it is on the plate author because nothing else can
/// check it:** a plate whose report can differ between two canvas sizes must
/// have provenance goldens (§11.3) at every size where the answer differs. The
/// table is keyed by `(plate, size, fixture)`, so it can hold a row per size —
/// what it cannot do is notice that the row proving the *other* answer was
/// never committed. A cap that binds only at 8192² and is never rendered at
/// 8192² in the golden set is a cap whose reporting is untested, and the golden
/// diff will not say so.
///
/// The two plates in the tree today decide from `Features` alone — the tapestry
/// from `input.file_size` through `hilbert::order_is_capped`, girih from
/// `Params::derive`, and neither reads `opts` on that path — so their 512² and
/// 2048² provenance rows agree by construction. That is a property of these two
/// plates, checked by their own tests
/// (`the_cell_cap_is_reported_only_when_it_binds`,
/// `the_composition_does_not_depend_on_the_canvas_size`), not a rule the next
/// plate inherits.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CapReport {
    /// Cap names in the order the plate recorded them, de-duplicated.
    bound: Vec<&'static str>,
}

impl CapReport {
    /// No cap bound — the common case, and the one that must cost nothing.
    #[must_use]
    pub const fn none() -> Self {
        CapReport { bound: Vec::new() }
    }

    /// Record a cap that bound, keeping the plate's own order.
    ///
    /// Recording the same name twice is a no-op rather than a duplicate: a
    /// plate that checks one cap in two places must not produce
    /// `exeviz:caps=girih_tiles,girih_tiles`.
    pub fn record(&mut self, cap: &'static str) {
        if !self.bound.contains(&cap) {
            self.bound.push(cap);
        }
    }

    /// [`record`](Self::record) the cap when `bound` — the form a plate writes,
    /// so the predicate and the name it reports sit on one line and cannot
    /// drift apart.
    pub fn record_if(&mut self, bound: bool, cap: &'static str) {
        if bound {
            self.record(cap);
        }
    }

    /// The caps that bound, in the plate's order — what
    /// [`PngMetadata::with_caps`](crate::png::PngMetadata::with_caps) consumes.
    #[must_use]
    pub fn names(&self) -> &[&'static str] {
        &self.bound
    }

    /// Did no cap bind? Then §7.4.4 omits the key entirely.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bound.is_empty()
    }

    /// How many caps bound.
    #[must_use]
    pub fn len(&self) -> usize {
        self.bound.len()
    }

    /// Did this cap bind?
    #[must_use]
    pub fn contains(&self, cap: &str) -> bool {
        self.bound.contains(&cap)
    }
}

impl FromIterator<&'static str> for CapReport {
    fn from_iter<I: IntoIterator<Item = &'static str>>(names: I) -> Self {
        let mut report = CapReport::none();
        for name in names {
            report.record(name);
        }
        report
    }
}

/// What one render produced: the picture, and what the plate has to say about
/// it (§7.4.4, §12.3).
///
/// # Why a struct and not a caps out-parameter
///
/// §12.3 floats both shapes. This one is chosen against how the *remaining ten*
/// plates will use it rather than against the two that exist:
///
/// * **The common case says nothing and allocates nothing.** Three of the
///   twelve §12.3 rows report nothing ever — interference's 3,000 emitters and
///   marbling's 2,000 drops are fixed counts rather than data caps, and the
///   score's staves are bounded by the page — and the other nine report only on
///   the renders where a cap actually bound, which for most subjects is none of
///   them. Every one of those renders is `Ok(pixmap.into())`: nothing said, no
///   allocation (`Vec::new` makes none). An out-parameter would instead put
///   `_caps: &mut CapReport` in all twelve signatures, three of which can never
///   have anything to put in it.
/// * **A caller cannot reuse a dirty buffer.** `--plate all` renders twelve
///   plates in one loop (§8.2); with an out-parameter, one forgotten reset
///   leaks the orrery's caps into the loom's PNG, and the bug is a wrong `tEXt`
///   value rather than a compile error. A returned value has no previous
///   contents to leak.
/// * **Growing it later costs one file, not twelve.** The `Pixmap`-only return
///   is exactly what had to be widened here; the next datum a plate needs to
///   hand back (a plate's own stats, a degraded-tier note) extends this struct
///   instead of every implementation's parameter list.
///
/// What the out-parameter would have bought — callers that ignore caps needing
/// no change — is worth little here: `exeviz render` is the only shipping
/// caller, the golden harness and the tests are the rest, and all of them were
/// updated once, in this change.
#[derive(Debug, Clone)]
pub struct RenderOutput {
    /// The picture.
    pub pixmap: Pixmap,
    /// The §12.3 caps that bound, in this plate's own order (§7.4.4).
    ///
    /// A cap may depend on `Features`, on [`RenderOpts`], or on both, and a
    /// plate whose answer varies with the canvas owes a provenance golden at
    /// each size — see [`CapReport`], which states the contract in full.
    pub caps: CapReport,
}

impl RenderOutput {
    /// A render no cap bound on.
    #[must_use]
    pub fn new(pixmap: Pixmap) -> Self {
        RenderOutput {
            pixmap,
            caps: CapReport::none(),
        }
    }

    /// The same render, reporting these caps.
    #[must_use]
    pub fn with_caps(mut self, caps: CapReport) -> Self {
        self.caps = caps;
        self
    }

    /// The picture alone, for a caller with no interest in the caps — the
    /// tests and the flatness gate.
    #[must_use]
    pub fn into_pixmap(self) -> Pixmap {
        self.pixmap
    }
}

impl From<Pixmap> for RenderOutput {
    fn from(pixmap: Pixmap) -> Self {
        RenderOutput::new(pixmap)
    }
}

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
    /// Returns the pixmap and the [`CapReport`] §7.4.4 writes `exeviz:caps`
    /// from. A plate whose §12.3 caps did not bind — the common case — returns
    /// `Ok(pixmap.into())` and says nothing.
    ///
    /// # Errors
    /// [`RenderError::Canvas`] when the pixmap cannot be allocated, and
    /// [`RenderError::MalformedFeatures`] when a sidecar field is present but
    /// unusable. Degenerate-but-valid inputs — zero functions, one section, an
    /// empty class map — are not errors: they render.
    fn render(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError>;

    /// This plate's **ground** (§11.11.5): the sheet it would have printed if
    /// the binary had decided nothing.
    ///
    /// Everything the input decides is suppressed and the plate's own paper —
    /// its colour, its texture, its vignette — and whatever furniture is
    /// *fixed-population* is kept. Each implementation's doc comment says
    /// which furniture that is on that plate, because the answer is not the
    /// same on all of them: a rule drawn at a fixed inset is ground, a
    /// cartouche whose contents are read off the analysis is not.
    ///
    /// # Why this is a trait method and not a table beside the harness
    ///
    /// §11.11's flatness freeze is two numbers per plate per fixture, and on
    /// its own it cannot say **which layer of the picture those numbers
    /// describe**. On a plate whose ground carries a texture the honest answer
    /// can be "the ground", and then the freeze cannot notice the drawing at
    /// all. The control for that is this render, compared against the frozen
    /// pair under the gate's own rule; the obligation is *per plate*, and
    /// §11.8.1 rule 6 is the reason it must exist at all.
    ///
    /// The obligation was written into §11.11.5 as prose first, and prose is
    /// exactly what the sixth plate — written after the sentence was filed —
    /// does not read. A `GROUNDS: &[(&str, fn(..))]` table beside the harness
    /// would be a second list to forget a plate in. A **required** method with
    /// no default is the only shape where the enumeration is the compiler's:
    /// a new plate does not compile until it answers, and
    /// `every_plate_is_distinguished_from_its_own_ground` (§11.11.5, in the
    /// golden harness) walks [`crate::plates::all`] and asks whether the
    /// answer is any good — that the ground is not the render itself, and that
    /// at least one of the plate's frozen rows can tell the two apart.
    ///
    /// A plate cannot satisfy it by delegating to [`Plate::render`]: that is
    /// the first thing the walker checks.
    ///
    /// # Errors
    /// As [`Plate::render`].
    fn ground(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError>;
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

    /// The defaults §8.2 documents, including the two PR 24 added.
    ///
    /// Mutation: `RenderOpts::new` building the struct literally again
    /// (rather than `..RenderOpts::default()`) is the shape that silently
    /// drops a later field; giving `orchestration` a `Some(..)` default fails
    /// here with `left: Some(Strings), right: None` and would make
    /// `--orchestration auto` unreachable, since `auto` *is* `None` (§13.4).
    #[test]
    fn defaults_are_the_documented_ones() {
        let opts = RenderOpts::default();
        assert_eq!(opts.size, 2048);
        assert!(opts.furniture, "furniture is on by default (RQ 6)");
        assert_eq!(opts.treatment, Treatment::Modal, "§13.3's default");
        assert_eq!(opts.orchestration, None, "§13.4's `auto`");
        // …and every constructor carries them through.
        assert_eq!(RenderOpts::new(1024, false).treatment, Treatment::Modal);
        assert_eq!(
            RenderOpts::new(1024, false)
                .with_treatment(Treatment::Ambient)
                .with_size(512)
                .treatment,
            Treatment::Ambient,
            "`with_size` must not reset the musical fields"
        );
        assert_eq!(
            RenderOpts::default()
                .with_orchestration(Some(Orchestration::Brass))
                .with_furniture(false)
                .orchestration,
            Some(Orchestration::Brass)
        );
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

    /// The channel's ordering contract: §7.4.4's list is the plate's §12.3
    /// row order, so recording never sorts and never reorders.
    ///
    /// Mutation: `record` pushing into a sorted position (or the field being a
    /// `BTreeSet`) turns the second assertion into
    /// `["murmuration_birds", "murmuration_springs"] != ["murmuration_springs",
    /// "murmuration_birds"]` — the two orders are *both* legal §12.3 rows for
    /// some plate, which is exactly why alphabetical is not compliance.
    #[test]
    fn a_cap_report_keeps_the_plates_own_order() {
        let mut report = CapReport::none();
        report.record("murmuration_birds");
        report.record("murmuration_springs");
        assert_eq!(report.names(), ["murmuration_birds", "murmuration_springs"]);

        // The same two names in the other order stay in the other order: a
        // sort would make these two reports equal, and they are not.
        let mut reversed = CapReport::none();
        reversed.record("murmuration_springs");
        reversed.record("murmuration_birds");
        assert_eq!(
            reversed.names(),
            ["murmuration_springs", "murmuration_birds"]
        );
        assert_ne!(report, reversed);
    }

    /// Recording is idempotent, and `record_if` is the predicate form.
    ///
    /// Mutation: dropping the `contains` guard in `record` fails the first
    /// assertion with `left: ["girih_tiles", "girih_tiles"]`, which would
    /// encode as `exeviz:caps=girih_tiles,girih_tiles`. Dropping `record_if`'s
    /// condition — the always-reporting channel, the vacuous version of this
    /// feature — fails the `mixed` assertion with
    /// `left: ["carto_towns", "carto_roads"], right: ["carto_towns"]`.
    #[test]
    fn recording_deduplicates_and_the_predicate_form_can_say_no() {
        let mut twice = CapReport::none();
        twice.record("girih_tiles");
        twice.record("girih_tiles");
        assert_eq!(twice.names(), ["girih_tiles"]);
        assert_eq!(twice.len(), 1);
        assert!(twice.contains("girih_tiles"));
        assert!(!twice.contains("girih_crossings"));

        let mut mixed = CapReport::none();
        mixed.record_if(true, "carto_towns");
        mixed.record_if(false, "carto_roads");
        assert_eq!(mixed.names(), ["carto_towns"]);

        let mut silent = CapReport::none();
        silent.record_if(false, "carto_towns");
        assert!(silent.is_empty());
        assert_eq!(silent, CapReport::none());
        assert_eq!(CapReport::none(), CapReport::default());
        assert_eq!(
            ["orrery_labels", "orrery_labels"]
                .into_iter()
                .collect::<CapReport>()
                .names(),
            ["orrery_labels"]
        );
    }

    /// A plate that binds no cap says nothing — including through the
    /// `From<Pixmap>` shorthand ten plates will use.
    ///
    /// Mutation: giving `CapReport::none` a one-element `Vec` (or making
    /// `RenderOutput::new` record a placeholder) fails here with
    /// `assertion failed: output.caps.is_empty()` and, downstream, writes an
    /// `exeviz:caps` key into every PNG in the tree.
    #[test]
    fn the_common_case_is_an_empty_report() {
        let output = RenderOutput::new(Pixmap::new(4, 4).expect("a canvas"));
        assert!(output.caps.is_empty());
        assert_eq!(output.caps.len(), 0);
        assert_eq!(output.caps.names(), [] as [&str; 0]);

        let from = RenderOutput::from(Pixmap::new(4, 4).expect("a canvas"));
        assert!(from.caps.is_empty());
        assert_eq!(from.into_pixmap().width(), 4);
    }

    /// …and a plate that binds one carries it through `with_caps`.
    #[test]
    fn a_reported_cap_survives_into_the_output() {
        let caps: CapReport = ["tapestry_cells"].into_iter().collect();
        let output = RenderOutput::new(Pixmap::new(2, 2).expect("a canvas")).with_caps(caps);
        assert_eq!(output.caps.names(), ["tapestry_cells"]);
        assert!(!output.caps.is_empty());
        assert_eq!(output.pixmap.width(), 2);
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
