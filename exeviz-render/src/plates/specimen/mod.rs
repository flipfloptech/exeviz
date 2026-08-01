//! Plate — **specimen** (design §7.5), `PLATE_VERSION` **1**.
//!
//! > The call graph grown as an organism and drawn as a Haeckel plate.
//!
//! `Tier::Code`, `FurnitureMode::Integral`, `CostClass::Medium`. Ground: sepia
//! ink on warm paper; palette provenance **authored** (§7.2.5).
//!
//! # The construction, in order
//!
//! 1. **Skeleton** (`grow`): breadth-first from the entry function over
//!    `call_edges`, heaviest call first, yielding a spanning forest.
//! 2. **Limbs**: the 11 largest components, seated on the central capsule and
//!    laid out heaviest-first from the **low edge** of the growth wedge, so the
//!    mass grades from a crown down to fine tendrils.
//! 3. **Grafting**: every remaining component folded onto a limb, orphans
//!    sorted by `entry_va` and cut into 11 **equal-count contiguous slices**.
//! 4. **De-comb**: no axis carries more than 5 laterals.
//! 5. **Heads** (`bloom`): the top [`Tuning::head_fraction`] of tips by
//!    `instr_count` flower, with the filaments placed under a **collision
//!    constraint** rather than scattered.
//! 6. **Symbionts** (`symbiont`): imports as colonies on the organism's own
//!    measured outline.
//! 7. **Capsule**: the container at the centre — one strut per section, and
//!    the entropy curve read round as a rosette, in **VA order** (§4.8).
//! 8. **Fit**: the drawn extent is measured and the whole organism scaled and
//!    re-centred into the plate window.
//!
//! # The four provisional constants, and the sweep that settled them
//!
//! §7.5 shipped four numbers marked provisional, and the PR plan gives this PR
//! "the rendered sweep that settles their four provisional constants". They
//! are, with the value that froze and the reason:
//!
//! | constant | §7.5 | shipped | settled by |
//! |---|---|---|---|
//! | [`Tuning::head_fraction`] | ~12% (from 20%) | **12%** | the 20/12/8% sweep at matched ink |
//! | [`Tuning::harmonic`] | "doubled" (0.88 from 0.44) | **0.88** | the profile's own **clamp rate** — 9.4–13.6% of the turn against 1.32's 31.4–40.7% over four head pairs. *Not* a maximum of the differentiation curve: that reading did not survive a finer grid (review C1) |
//! | [`Tuning::darts`] | 32 per tip | **32** | the crops. 16/32/64 keep 9/12/21 filaments on one plate-scale head, and no statistic chose between them |
//! | [`Tuning::separation`] | 0.6 gauge | **0.60 gauge** | measured: 12 of 32 darts kept against 26 at 0.09, and no accepted pair inside the distance |
//!
//! **All four froze at the value §7.5 proposed**, which is worth stating
//! plainly because the PR was commissioned on the premise that they might not.
//! What the sweep did for each of them differs, and the table says which:
//! two are measurements, one is a deterministic property of the profile, and
//! the dart count was chosen by eye on the crops with the sweep failing to
//! contradict it. Calling all four "settled by measurement" would be the
//! overstatement (review C4).
//! Head size is the one that moved, and it moved by a *reading* rather than a
//! value — see `head_reach_gauge`.
//!
//! §7.5 carries the numbers behind each, and the tests in `tests.rs`
//! re-measure them on every run. **Head size is not a fifth free constant**:
//! §7.5 says "head size up in proportion", and the proportion is the matched
//! ink the sweep is specified at, so `head_reach_gauge` derives it from the
//! fraction as `√(0.20 / fraction)` and only the base `HEAD_REACH_GAUGE` is a
//! number of its own.
//!
//! # What is different from the prototype, and why
//!
//! Where §7.5 and `archive/proto-specimen` disagree, §7.5 wins:
//!
//! | | prototype | here | why |
//! |---|---|---|---|
//! | segment cap | 24,000 nodes, truncated mid-walk | **8,192, mass conserved** | §12.3's row and §7.5's conservation rule |
//! | symbiont order | (`call_count` desc, index asc) | (`call_count` desc, **library** asc) | §12.3's row |
//! | flowering | top 20%, clamped at 340 | top **12%**, unclamped | §7.5's correction, settled by the sweep |
//! | filaments | scattered, count from a budget | **32 darts, distance rejection** | §7.5's collision constraint |
//! | harmonics | 0.44 | **0.88** | §7.5's "amplitude doubled" |
//! | grounds | `specimen` + `specimen-noir` | **sepia only** | Open Question 1's interim position |
//! | wedge share | 0.72/34% at the root, 0.55/30% below | **0.55/30% everywhere** | §7.5's table gives one exponent |
//! | closed contours | stroked as open polylines | [`crate::canvas::ring_path`] | §11.3.1 |
//! | paper | a private value-noise grid | [`crate::field::noise`] | §7.2.6 |
//! | rosette | `values_q` in file order | **VA order** through [`crate::address`] | §4.8 names this plate |
//!
//! # Flatness, what `M` is reading on this plate, and the control that says so
//!
//! §11.11.2's prototype row is **0.62 / 62.6** on `ls`, and `flatness.txt`'s
//! header asks a plate that does not sit near its reference to say why, in its
//! own module documentation, with the attribution measured constant by
//! constant. Measured on the shipped 2048² renders, §11.11.1's metric
//! throughout:
//!
//! | subject | shipped `M` / `F` | §11.11.2's prototype row | with `PAPER_GRAIN` = 0 |
//! |---|---|---|---|
//! | `ls` | 1.380 / 69.67 | 0.62 / 62.6 | **0.296** / 69.75 |
//! | `kernel32` | 1.395 / 63.76 | 0.61 / 67.0 | — |
//! | `bat` | 1.398 / 61.77 | 0.63 / 60.3 | **0.346** / 61.81 |
//!
//! **`F` is within 1.5–7 points of the prototype on all three, and `M` is 2.2×
//! it — and the whole of that 2.2× is the paper.** Turning the ground grain
//! off takes `M` from 1.380 to 0.296 on `ls` and from 1.398 to 0.346 on `bat`,
//! while `F` moves by **0.08 and 0.04 points**. That is the metric working
//! exactly as §7.2.3 says it does on line art: this plate is a fine drawing on
//! a large ground, so the *median* block is bare paper and `M` reads the
//! ground's own texture rather than anything the organism did. `F`, which
//! counts blocks under σ 4, is the half that reads the drawing, and it says
//! the shipped plate covers the sheet the way the prototype did.
//!
//! **`M` on this plate is the paper, and the gate therefore needs a control**
//! (§11.11.5). At the frozen 512² size the grain accounts for 96.1%, 93.1%,
//! 77.1% and 97.3% of `M` on the four fast fixtures, and a sheet with no
//! organism on it — [`render_ground`] — trips only one of the four frozen
//! rows. `the_freeze_is_not_satisfied_by_this_plates_own_ground` is what
//! asserts that one and reports the other three; §11.11.5 carries the
//! cross-plate measurement, which is that the four plates shipped before this
//! one trip all four of their own rows.
//!
//! The frozen 512² pairs are higher on `F` — 93.70, 89.35, 64.16 and 94.49 —
//! for a reason that is about the *subjects* rather than the plate: the fast
//! set's fixtures carry a few dozen functions each, so the organism is a small
//! figure on a 512² sheet and nine tenths of the blocks are paper. The sparse
//! fixture, which is the one in §7.2.3's regime, is the outlier at 64.16 and
//! the row with the most grip.

mod bloom;
mod grow;
mod ink;
mod symbiont;

#[cfg(test)]
mod tests;

use exeviz_core::features::{Arch, BinaryFormat, Features};

use crate::address::AddressMap;
use crate::canvas::{Canvas, Point};
use crate::field::noise::Noise;
use crate::font;
use crate::palette::Oklch;
use crate::plate::{
    CapReport, CostClass, FurnitureMode, Plate, RenderError, RenderOpts, RenderOutput, Tier,
};
use crate::seed::{layer_seed, LayerNoise, PlateSeeds};

use grow::{hash2, norm, Habit, Skeleton};

/// This plate's `PLATE_VERSION` (§2.5, §14.3).
pub const PLATE_VERSION: u32 = 1;

/// `Plate::id` — also the plate half of every layer-seed context (§6.1).
pub const ID: &str = "specimen";

/// `Plate::description`, as `exeviz plates` prints it.
///
/// §7.2.4 asks whether the plate is a *map* or a *summary*; §7.5's Bandwidth
/// line says **a map**: every function is a segment up to the cap, every
/// import a symbiont up to 210, every section a strut.
pub const DESCRIPTION: &str =
    "Specimen: the call graph grown as an organism and drawn as a Haeckel plate, sepia ink on \
     warm paper (map: functions, imports, sections)";

// ---------------------------------------------------------------------------
// The four layers (§6.1, §7.5's Seeds line)
// ---------------------------------------------------------------------------

/// Everything about the body's shape: wedges, sway, wander, lobes.
pub const LAYER_GROWTH: &str = "growth";

/// The dart-throwing sequence and the heads' own jitter.
pub const LAYER_FILAMENT: &str = "filament";

/// The paper's mottle and grain.
pub const LAYER_PAPER: &str = "paper";

/// The colonies' lean, curl and cilia.
pub const LAYER_SYMBIONT: &str = "symbiont";

// ---------------------------------------------------------------------------
// The subject gauge (§7.2.3 tier 1)
// ---------------------------------------------------------------------------

/// §7.2.3: specimen's subject-gauged families are "segment length and girth,
/// head size, filament separation", and the gauge is `N^(−1/2)` in the plane.
///
/// The gauge is the organism's **mean tip spacing**: `T` tips spread over the
/// half-disc of radius `extent` have `√(π/2T) · extent` between them, which is
/// the same construction murmuration uses for its flock. Everything a head is
/// made of is quoted in this unit, so a 327-function utility is engraved with
/// bigger marks and a 4,265-function binary with smaller ones, without either
/// number appearing anywhere in the code.
fn gauge(extent: f64, tips: usize) -> f64 {
    let mean_spacing = extent * (core::f64::consts::FRAC_PI_2 / (tips.max(1) as f64)).sqrt();
    // §7.2.3: "clamped to the plate's own legibility floor and ceiling". The
    // floor keeps a dense body's heads above the width of the pen; the ceiling
    // stops a five-function sidecar growing four flowers the size of the plate.
    mean_spacing.clamp(extent * GAUGE_FLOOR, extent * GAUGE_CEILING)
}

/// Legibility floor of the gauge, as a fraction of the organism's extent.
const GAUGE_FLOOR: f64 = 0.018;

/// Legibility ceiling of the gauge, as a fraction of the organism's extent.
const GAUGE_CEILING: f64 = 0.065;

/// A head's radius at the reference head fraction, in gauge units.
const HEAD_REACH_GAUGE: f64 = 1.10;

/// The head fraction the head size is quoted against — the prototype's 20%,
/// which is the point §7.5's "in proportion" is measured from.
const HEAD_FRACTION_BASE: f64 = 0.20;

/// §7.5's "**head size up in proportion**", and the rule that makes the
/// sweep's "at matched ink" true: with the count down by `f / 0.20`, the
/// head's **area** goes up by the reciprocal and its radius by the square root
/// of it.
///
/// # Which reading is "in proportion", and what actually decided it
///
/// The other reading — radius up by the whole ratio, so that `count × radius`,
/// the total *length* of a family of lines, is constant — is the one the
/// arithmetic recommends. Both are in the code, as [`HeadSize`], and the sweep
/// renders both: a claim about which reading matches the ink has to be
/// reproducible from the tree (review C3).
///
/// **The geometric comparison is not the evidence, because it cannot come out
/// any other way.** Under the area rule the flowering count falls as `f` while
/// `radius²` rises as `1/f`, so `Σ (radius/gauge)²` is invariant *by
/// construction*: its 240.1 / 241.0 / 245.2 against the length rule's
/// 240.1 / 401.6 / 613.1 is an identity of the two definitions, and only the
/// 2.1% residual is measured at all.
///
/// The evidence is the rendered ink, as a percentage of the content region at
/// 2048² over the three fractions §7.5 names:
///
/// | rule | `ls` 20 / 12 / 8% | `kernel32` | `bat` | spread |
/// |---|---|---|---|---|
/// | radius `∝ (0.20/f)^½` (**this**) | 9.404 / 8.261 / 7.117 | 14.202 / 14.698 / 14.444 | 17.962 / 17.737 / 17.354 | 32.1% / 3.5% / 3.5% |
/// | radius `∝ 0.20/f` | 9.404 / 7.571 / 5.891 | 14.202 / 14.629 / 14.138 | 17.962 / 18.904 / 19.114 | 59.6% / 3.5% / 6.4% |
///
/// The area rule is flatter on `ls` and on `bat` and level on `kernel32`. That
/// is a real result and a modest one, and it is the honest weight to put on
/// it: on a dense subject the two readings are within a third of a point of
/// each other.
///
/// Both are less separated than the geometry, for a reason worth naming: the
/// fit (§7.5) scales the whole body to the space its heads claim, so a rule
/// that makes heads bigger also makes the organism smaller and the two partly
/// cancel. On `ls`, whose 23 heads dominate its extent, the cancellation is
/// incomplete either way and neither rule is matched — which is what a sparse
/// subject does to every ratio on this plate (§7.2.3).
///
/// This is why head size is not a fifth free constant.
///
/// See also `HEAD_REACH_GAUGE`, the base this multiplies.
fn head_reach_gauge(head_fraction: f64, rule: HeadSize) -> f64 {
    let ratio = HEAD_FRACTION_BASE / head_fraction.max(1e-6);
    HEAD_REACH_GAUGE
        * match rule {
            HeadSize::Area => ratio.sqrt(),
            HeadSize::Length => ratio,
        }
}

/// §7.5's "single global ink budget … over the tips the body actually grew".
///
/// Never `callees_out == 0` on the features, which after grafting is the wrong
/// number and "drew half a million filaments into `bat`".
const FILAMENT_BUDGET: usize = 13_000;

/// Thinnest a filament's own pen may be, in reference pixels.
///
/// The prototype's floor was 0.44, which at 2048² draws a hair between 0.27
/// and 0.51 px wide — under one device pixel, so tiny-skia renders it as
/// partial coverage and a head of thirty of them is grey mist rather than
/// thirty lines. That is the *other* half of "the mid-scale masses read as
/// soft rather than engraved": the prototype's own next step was "fewer,
/// heavier, more deliberate filaments with collision avoidance", and the
/// collision avoidance is only half of it.
const FILAMENT_FLOOR: f64 = 0.80;

/// Fewest filaments a flowering head may be allotted.
const FILAMENTS_MIN: usize = 4;

/// Most filaments a flowering head may be allotted.
const FILAMENTS_MAX: usize = 40;

// ---------------------------------------------------------------------------
// Tuning — §7.5's four provisional constants, in one place
// ---------------------------------------------------------------------------

/// The four numbers §7.5 marked provisional and this PR settled by render.
///
/// A struct rather than four constants because the sweep has to be able to
/// *render* each combination: "settle them by rendering, not by taste" is only
/// checkable if the alternative renders exist, and
/// `head_size_is_matched_ink_against_the_head_fraction` re-measures the sweep
/// on every run rather than quoting a number that no longer exists in the tree
/// (§11.8.1 rule 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tuning {
    /// Fraction of tips, by `instr_count`, that flower.
    pub head_fraction: f64,
    /// Harmonic amplitude of a head's radius profile.
    pub harmonic: f64,
    /// Darts thrown per tip — fixed, never adaptive (§10 mechanism 4).
    pub darts: usize,
    /// Rejection distance between two accepted darts, in gauge units.
    pub separation: f64,
    /// Which reading of §7.5's "head size up **in proportion**" applies.
    pub head_size: HeadSize,
}

/// The two readings of §7.5's "head size up in proportion", as a switch, so
/// that the rejected one can be **rendered** rather than described.
///
/// Review C3: the geometric comparison between the two is an algebraic
/// identity — under [`HeadSize::Area`] the flowering count falls as `f` while
/// `radius²` rises as `1/f`, so `Σ (radius/gauge)²` is invariant *by
/// construction* — and the only evidence that could have come out otherwise is
/// the rendered ink. That evidence has to be reproducible from the tree, which
/// means the other rule has to be a thing the plate can draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadSize {
    /// Radius `∝ √(0.20/f)`: the head's **area** is up by the reciprocal of
    /// the fraction. What ships.
    Area,
    /// Radius `∝ 0.20/f`: the total *length* of a family of lines is up by the
    /// reciprocal instead. Rendered only by the sweep.
    Length,
}

impl Tuning {
    /// What ships (§7.5, as settled by this PR's sweep).
    pub const SHIPPED: Tuning = Tuning {
        head_fraction: 0.12,
        harmonic: 0.88,
        darts: 32,
        separation: 0.60,
        head_size: HeadSize::Area,
    };

    /// What `archive/proto-specimen` drew, for §11.8.1 rule 4's
    /// parameter-reconstruction check.
    ///
    /// `separation: 0.0` is the prototype faithfully: it had no collision
    /// constraint at all, and a zero rejection distance accepts every dart,
    /// which is the same picture.
    pub const PROTOTYPE: Tuning = Tuning {
        head_fraction: 0.20,
        harmonic: 0.44,
        darts: 32,
        separation: 0.0,
        head_size: HeadSize::Area,
    };
}

// ---------------------------------------------------------------------------
// Palette — authored (§7.2.5)
// ---------------------------------------------------------------------------

/// Warm paper.
const PAPER: Oklch = Oklch::new(0.9220, 0.0240, 84.0);

/// The deep sepia of the trunk.
const INK_DEEP: Oklch = Oklch::new(0.1850, 0.0480, 46.0);

/// The pale sepia of a hair.
const INK_PALE: Oklch = Oklch::new(0.5600, 0.0460, 62.0);

/// Symbionts, most libraries.
const ACCENT: Oklch = Oklch::new(0.4300, 0.0980, 32.0);

/// Symbionts, every third library — a colony of one colour is a border.
const ACCENT_COOL: Oklch = Oklch::new(0.4400, 0.0520, 178.0);

/// Alpha of a rosette's membrane.
const VEIL_ALPHA: f64 = 0.055;

/// Paper grain amplitude, in Oklch lightness (§7.2.1 corollary 1's exempt
/// uniform ground texture).
const PAPER_GRAIN: f64 = 0.020;

/// Vignette depth — the plate's own shadow.
const VIGNETTE: f64 = 0.16;

/// Ink at `t`, where 0 is the heaviest structure and 1 the finest.
///
/// Driven by **girth**, not by depth: §7.5 rejects colouring by call depth
/// ("one middling tone everywhere — girth is the right variable"), and a
/// grafted twig eight levels down a short limb is the same kind of thing as a
/// twig two levels down a long one.
fn ink_at(t: f64, alpha: f64) -> tiny_skia::Color {
    INK_DEEP
        .mix(INK_PALE, t.clamp(0.0, 1.0))
        .to_color_alpha(alpha)
}

/// Ink tone from girth: 0 at the trunk, 1 at a hair.
fn tone(h: f64, trunk: f64) -> f64 {
    1.0 - (h / trunk).clamp(0.0, 1.0).sqrt()
}

// ---------------------------------------------------------------------------
// Composition (§7.5's Authored list)
// ---------------------------------------------------------------------------

/// Radius the bulk of the tips is normalised to, as a fraction of the canvas.
const EXTENT_FRAC: f64 = 0.385;

/// Half-width of the plate window the fit scales the **body** into.
///
/// §7.5's fit rule measures "spines plus the space each head will claim", and
/// that is not everything the plate draws: the symbiont colonies are seated on
/// the body's outline and grow *outward* from it. With the body fitted to
/// 0.452 and a colony reaching 136 reference pixels past the rim, a dense
/// subject puts ink 1.4% from the canvas edge — measured on
/// `elf64-x86_64-static-stripped.elf`, which is what
/// `the_fit_keeps_every_organism_inside_its_own_sheet` found. So the window is
/// the body's, [`SHEET_BOUND`] is the whole plate's, and the difference
/// between them is the colony's room.
///
/// The pair settled at **0.448 and 0.480** after the head padding was
/// corrected: an exact pad let the body back out to nearly its original size,
/// and the measured slack is the corpus test's 3.3%, not the 0.24 px the two
/// constants leave against each other at 512².
const WINDOW_HALF_W: f64 = 0.448;

/// Half-height of the same window.
const WINDOW_HALF_H: f64 = 0.412;

/// The noise salt the mirrored half redraws its fine detail from (§7.5's
/// **Authored** list: "redrawn from a different noise salt so the halves
/// answer rather than copy each other").
const MIRROR_SALT: u64 = 0x5eed_1eaf;

/// Smallest and largest the fit may scale a body by.
///
/// A bound rather than a tolerance: the ratio is a measurement over the drawn
/// spines, and a degenerate body — one segment, or none — makes it arbitrarily
/// large. §10 mechanism 4 forbids a convergence loop; this is the fixed-step
/// answer.
const FIT_FLOOR: f64 = 0.20;

/// As [`FIT_FLOOR`].
const FIT_CEILING: f64 = 4.0;

/// Furthest from the centre **anything** the plate draws may reach, as a
/// fraction of the canvas — the fringe included.
///
/// Cartography learned the same thing at its own review ("the coast must not
/// be the frame"): a composition that runs to the edge has no sheet around it.
const SHEET_BOUND: f64 = 0.480;

/// Where the organism's own middle sits on the sheet — above centre, because
/// the caption and its rule take the foot.
const BODY_CENTRE_Y: f64 = 0.462;

/// Widest half-width of a segment, at the trunk, in reference pixels.
const TRUNK_HALF: f64 = 7.6;

/// Thinnest half-width, at a tip, in reference pixels.
const TIP_HALF: f64 = 0.28;

// ---------------------------------------------------------------------------
// The plate
// ---------------------------------------------------------------------------

/// Plate — specimen (§7.5).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Specimen;

impl Plate for Specimen {
    fn id(&self) -> &'static str {
        ID
    }

    fn version(&self) -> u32 {
        PLATE_VERSION
    }

    fn description(&self) -> &'static str {
        DESCRIPTION
    }

    /// `Tier::Code` (§7.1): the plate *is* a construction over functions and
    /// call edges, and with `code.functions` empty there is no organism.
    fn requires(&self) -> Tier {
        Tier::Code
    }

    /// `FurnitureMode::Integral` (§7.4.5): "specimen sets a caption and
    /// hairline rule at the foot of the sheet, as its prototype already does".
    fn furniture_mode(&self) -> FurnitureMode {
        FurnitureMode::Integral
    }

    /// `CostClass::Medium` (§7.5).
    fn cost(&self) -> CostClass {
        CostClass::Medium
    }

    fn render(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        render_tuned(features, opts, Tuning::SHIPPED)
    }

    /// §11.11.5's ground: the warm paper, its mottle and grain, the caption
    /// and the vignette — [`render_ground`], which shares `lay_ground` with
    /// the plate so the control cannot drift from the thing it controls.
    ///
    /// **Furniture kept**: all of it. The caption and its rule sit at fixed
    /// fractions of the sheet and their text is the input's identity, not the
    /// organism. What is suppressed is the organism, its filaments, its blooms
    /// and its symbionts — this is the plate the control was written for, and
    /// the one whose freeze it caught measuring the paper.
    fn ground(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        render_ground(features, opts)
    }
}

/// Render the plate at an arbitrary [`Tuning`] — **the sweep surface**, and
/// the reason [`Tuning`] is public at all.
///
/// §7.5 makes "a rendered sweep of three head fractions (20%, 12%, 8%) at
/// matched ink" this plate's acceptance condition, and a sweep that cannot be
/// re-run is a number in a commit message. `examples/specimen_sweep.rs` is the
/// driver; `Plate::render` is always [`Tuning::SHIPPED`], so nothing about the
/// shipped picture depends on which binary is in front of it (§7.2.2).
///
/// # Errors
/// As [`Plate::render`].
pub fn render_tuned(
    features: &Features,
    opts: &RenderOpts,
    tuning: Tuning,
) -> Result<RenderOutput, RenderError> {
    render_with(features, opts, tuning)
}

// ---------------------------------------------------------------------------
// What the binary decides, before anything is drawn
// ---------------------------------------------------------------------------

/// One flowering tip.
#[derive(Debug, Clone)]
pub(crate) struct Head {
    /// Node-arena index of the tip this head sits on.
    node: usize,
    /// The decoded mixture.
    bloom: bloom::Bloom,
    /// Which habit its argmax chose.
    form: bloom::Form,
    /// The head's radius before the fit.
    reach: f64,
    /// The space this head will claim, for the fit measurement.
    pad: f64,
}

/// The grown body: built once and asked twice, so the probe and the picture
/// cannot disagree.
pub(crate) struct Organism {
    skeleton: Skeleton,
    heads: Vec<Head>,
    fringe: symbiont::Fringe,
    centre: Point,
    extent: f64,
    capsule: f64,
    gauge: f64,
    /// Filaments allotted to each flowering head by the global ink budget.
    per_head: usize,
    tuning: Tuning,
}

/// Everything a test or a corpus sweep needs to know about a render without
/// rasterising one.
#[derive(Debug, Clone, PartialEq)]
pub struct Census {
    /// Functions drawn as segments.
    pub segments: usize,
    /// Did §12.3's 8,192-segment cap bind?
    pub segments_capped: bool,
    /// Symbionts selected.
    pub symbionts: usize,
    /// Did §12.3's 210-symbiont cap bind?
    pub symbionts_capped: bool,
    /// Components in the spanning forest (§7.5's table).
    pub components: usize,
    /// Components of exactly one function.
    pub singletons: usize,
    /// Tips the body grew.
    pub tips: usize,
    /// Tips that flower.
    pub flowering: usize,
    /// Filaments the darts actually placed, over the whole body.
    pub filaments: usize,
    /// Darts **actually thrown** over one half of the body.
    ///
    /// `flowering × Tuning::darts` until the global ink budget binds, and less
    /// after that: the loop stops when a head has filled its allotment, which
    /// is a count fixed before the first dart rather than a convergence test
    /// (§10 mechanism 4). Review G3: this field used to report the product,
    /// which overstates the count — but by far less than the 38% this line
    /// used to claim, which was the allotment ratio rather than a measurement
    /// (review F5). Measured: **19,712 against 19,635 — 0.4%** — on the tests'
    /// 8,000-function subject, and 1,472 against 1,059 on the sweep's
    /// `dart-64-sep-0.09` row, where the rejection distance is small enough
    /// that heads reach their allotment.
    pub thrown: usize,
    /// Per-head filament allotment from the global ink budget.
    pub per_head: usize,
    /// The subject gauge, in canvas pixels.
    pub gauge: f64,
    /// Widest number of laterals on any one axis (§7.5's de-comb bound).
    pub max_laterals: usize,
    /// Limbs seated on the capsule.
    pub limbs: usize,
    /// Total subtree mass at the root — conserved across the segment cap.
    pub mass: f64,
}

/// The §12.3 caps this render bound, in §12.3's row order.
fn caps_of(organism: &Organism) -> CapReport {
    let mut caps = CapReport::none();
    caps.record_if(organism.skeleton.segments_capped, grow::CAP_SEGMENTS);
    caps.record_if(organism.fringe.capped, symbiont::CAP_SYMBIONTS);
    caps
}

/// Measure a render without drawing it.
pub fn describe(features: &Features, opts: &RenderOpts, tuning: Tuning) -> Census {
    let organism = build(features, opts, tuning);
    organism.census(features)
}

/// The smallest distance between two accepted darts on any head, **in gauge
/// units** — the collision constraint's own geometry.
///
/// `f64::INFINITY` when no head placed two filaments, which is itself the
/// answer at a rejection distance wide enough to reject everything.
///
/// This is the statistic §7.5's filament pair is settled against, and it is
/// geometric rather than photometric on purpose: §11.8.1 rule 6 — "a statistic
/// computed on a rendered image is a statistic of everything in the image" —
/// and a saturation reading inside a head disc counts the neighbouring stems,
/// the barbs and the mirrored half as well as the filaments, so a change that
/// only added ink elsewhere would improve it. A distance between placed marks
/// does not move under anything drawn on top of it.
#[must_use]
pub fn min_dart_separation(features: &Features, opts: &RenderOpts, tuning: Tuning) -> f64 {
    let organism = build(features, opts, tuning);
    let noise = LayerNoise::from_seed(&layer_seed(&fingerprint_of(features), ID, LAYER_FILAMENT));
    let mut smallest = f64::INFINITY;
    for head in &organism.heads {
        let placed = organism.darts_for(head, &organism.skeleton, 0, noise);
        for (i, a) in placed.placed.iter().enumerate() {
            for b in &placed.placed[i + 1..] {
                smallest = smallest.min(a.tip.distance(b.tip));
            }
        }
    }
    smallest / organism.gauge.max(1e-9)
}

impl Organism {
    fn census(&self, features: &Features) -> Census {
        let noise =
            LayerNoise::from_seed(&layer_seed(&fingerprint_of(features), ID, LAYER_FILAMENT));
        // One half of the body: the mirror redraws the same heads from its own
        // salt, so a census over both would double every count.
        let throws: Vec<bloom::Placement> = self
            .heads
            .iter()
            .map(|head| self.darts_for(head, &self.skeleton, 0, noise))
            .collect();
        let filaments: usize = throws.iter().map(|throw| throw.placed.len()).sum();
        let thrown: usize = throws.iter().map(|throw| throw.thrown).sum();
        let max_laterals = self
            .skeleton
            .nodes
            .iter()
            .skip(1)
            .map(|node| node.kids.len())
            .max()
            .unwrap_or(0);
        Census {
            segments: self.skeleton.segments,
            segments_capped: self.skeleton.segments_capped,
            symbionts: self.fringe.selected,
            symbionts_capped: self.fringe.capped,
            components: self.skeleton.components,
            singletons: self.skeleton.singletons,
            tips: self.skeleton.tips().len(),
            flowering: self.heads.len(),
            filaments,
            thrown,
            per_head: self.per_head,
            gauge: self.gauge,
            max_laterals,
            limbs: self.skeleton.nodes[0].kids.len(),
            mass: self.skeleton.nodes[0].weight,
        }
    }

    /// The placed filaments of one head on one half of the body.
    fn darts_for(
        &self,
        head: &Head,
        half: &Skeleton,
        salt: u64,
        noise: LayerNoise,
    ) -> bloom::Placement {
        let node = &half.nodes[head.node];
        let jitter = 0.62 + 0.75 * noise.unit(hash2(node.func as u64, 7 ^ salt));
        bloom::darts(
            &head.bloom,
            head.form,
            bloom::Throw {
                at: node.pos,
                axis: node.angle,
                reach: head.reach * jitter,
                gauge: self.gauge,
                darts: self.tuning.darts,
                separation: self.tuning.separation,
                budget: self.per_head,
                amplitude: self.tuning.harmonic,
            },
            (node.func as u64) ^ salt,
            noise,
        )
    }
}

fn fingerprint_of(features: &Features) -> [u8; 32] {
    PlateSeeds::from_features(ID, features).map_or([0_u8; 32], |seeds| *seeds.fingerprint())
}

/// Grow the body and decide everything the picture is made of.
pub(crate) fn build(features: &Features, opts: &RenderOpts, tuning: Tuning) -> Organism {
    let fingerprint = fingerprint_of(features);
    let n_grow = LayerNoise::from_seed(&layer_seed(&fingerprint, ID, LAYER_GROWTH));
    let size = f64::from(opts.size);
    let px = |at_2048: f64| at_2048 * (size / 2048.0);

    let centre = Point::new(size * 0.5, size * 0.470);
    let extent = size * EXTENT_FRAC;
    let capsule = extent * 0.105;

    let habit = Habit {
        extent,
        packing: 0.90,
        lean: 0.34,
        trunk: px(TRUNK_HALF),
        tip: px(TIP_HALF),
        capsule,
        // The body plan is the binary's; the organs are the functions'.
        lobes: [
            (
                3.0 + (n_grow.below(0x1001, 4) as f64),
                0.16 + 0.20 * n_grow.unit(0x1002),
                crate::canvas::TAU * n_grow.unit(0x1003),
            ),
            (
                6.0 + (n_grow.below(0x1004, 6) as f64),
                0.06 + 0.12 * n_grow.unit(0x1005),
                crate::canvas::TAU * n_grow.unit(0x1006),
            ),
        ],
        // The wedge over-runs the mirror axis at the crown, so the two heaviest
        // limbs interleave there instead of leaving a notch. Closed at the
        // crown, open at the base: it stops short of straight down so the two
        // mirrored halves do not overlap into a dangling tail, and the specimen
        // reads as suspended.
        wedge: (
            -core::f64::consts::FRAC_PI_2 - 0.05,
            core::f64::consts::FRAC_PI_2 - 0.34,
        ),
    };
    let mut skeleton = grow::grow(features, centre, habit, n_grow);

    // --- which tips flower --------------------------------------------------
    //
    // Giving every terminal a head is what turned `bat` into felt: "4000 equal
    // starbursts is felt, not a plate". The threshold is a **rank** over the
    // body's own tips, so a sparse binary flowers freely and a dense one is
    // selective.
    let funcs = &features.code.functions;
    let tips = skeleton.tips();
    let mut ranked: Vec<(usize, u32)> = tips
        .iter()
        .map(|&i| (i, funcs[skeleton.nodes[i].func].instr_count))
        .collect();
    ranked.sort_unstable_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let flowering = ((ranked.len() as f64) * tuning.head_fraction).round() as usize;
    let flowering = flowering.clamp(1, ranked.len().max(1)).min(ranked.len());

    let subject_gauge = gauge(extent, ranked.len());
    let reach_unit = subject_gauge * head_reach_gauge(tuning.head_fraction, tuning.head_size);
    let per_head = (FILAMENT_BUDGET / flowering.max(1)).clamp(FILAMENTS_MIN, FILAMENTS_MAX);

    let mut heads: Vec<Head> = Vec::with_capacity(flowering);
    for (rank, &(i, instr)) in ranked.iter().take(flowering).enumerate() {
        // Size from the function, and also from the girth of the branch that
        // carries it — a head on a main limb is the specimen's showpiece, one
        // on a twig is a bud. That hierarchy is what a flat field of equal
        // starbursts was missing.
        let scale = 0.40 + 1.60 * norm(f64::from(instr), 320.0);
        let borne = 0.55 + 1.25 * norm(skeleton.nodes[i].h1, px(4.0));
        let fade = 1.0 - 0.35 * ((rank as f64) / (flowering as f64));
        let reach = reach_unit * scale * borne * fade;
        let func = &funcs[skeleton.nodes[i].func];
        let decoded = bloom::decode(func);
        let form = bloom::form_of(decoded.dominant);
        heads.push(Head {
            node: i,
            bloom: decoded,
            form,
            reach,
            // Filled below, once the darts this head will actually place are
            // known.
            pad: 0.0,
        });
    }

    // The space each head will claim (§7.5's fit rule) is **the length of the
    // longest filament it actually places**, not a bound over the ones it
    // could: a head throws thirty-two darts and keeps a dozen, so the profile's
    // peak and the habit's longest variation are almost never both drawn. The
    // darts are computed here at the pre-fit reach — every length in the throw
    // scales with the reach and the rejection distance scales with the gauge,
    // so the accepted set is the one the render will draw — for **both** noise
    // salts, because the mirrored half re-jitters its own.
    //
    // Padding by the bound instead costs 40% of the plate: measured on `ls` at
    // 2048², the subject gauge falls from 46.6 px to 35.9 and the inked
    // fraction from 8.6% to 6.1%.
    let n_hair = LayerNoise::from_seed(&layer_seed(&fingerprint, ID, LAYER_FILAMENT));
    for head in &mut heads {
        let node = &skeleton.nodes[head.node];
        let mut longest = 0.0_f64;
        for salt in [0_u64, MIRROR_SALT] {
            let jitter = 0.62 + 0.75 * n_hair.unit(hash2(node.func as u64, 7 ^ salt));
            let placed = bloom::darts(
                &head.bloom,
                head.form,
                bloom::Throw {
                    at: node.pos,
                    axis: node.angle,
                    reach: head.reach * jitter,
                    gauge: subject_gauge,
                    darts: tuning.darts,
                    separation: tuning.separation,
                    budget: per_head,
                    amplitude: tuning.harmonic,
                },
                (node.func as u64) ^ salt,
                n_hair,
            );
            for dart in &placed.placed {
                longest = longest.max(dart.len);
            }
            // A rosette's shell is drawn at 0.94 of the head's radius whether
            // or not a filament reaches that far.
            if head.form == bloom::Form::Rosette {
                longest = longest.max(head.reach * jitter * 0.94);
            }
        }
        head.pad = longest;
    }

    // --- fit to the plate ----------------------------------------------------
    //
    // The reach of a grown body is not predictable from the feature counts —
    // one deep chain and the crown walks off the top edge. Measure what was
    // actually drawn (spines plus the space each head will claim) and scale the
    // whole organism into the plate's window.
    let mut pad_of = vec![0.0_f64; skeleton.nodes.len()];
    for head in &heads {
        pad_of[head.node] = head.pad;
    }
    let (mut half_w, mut y_lo, mut y_hi) = (1.0_f64, centre.y, centre.y);
    for (i, node) in skeleton.nodes.iter().enumerate() {
        let pad = pad_of[i];
        for p in &node.spine {
            half_w = half_w.max((p.x - centre.x).abs() + pad);
            y_lo = y_lo.min(p.y - pad);
            y_hi = y_hi.max(p.y + pad);
        }
    }
    // A body with no spines to measure — a sidecar with **no code tier**,
    // which §7.1 says must render rather than error — has no extent, and the
    // ratio below is then `size · WINDOW_HALF_W / 1.0`: 917 at 2048², which
    // [`FIT_CEILING`] cuts to 4 and which would still draw the capsule alone
    // at four times its size. No committed fixture reaches this branch (the
    // sparsest, `pe64-x86_64-packed.exe`, has **one** function and therefore a
    // spine); the 0-function sidecar in
    // `the_capsule_is_not_scaled_up_when_there_is_no_body_to_fit` is what
    // drives it, and that test fails if either this guard or the ceiling is
    // removed.
    let measured = half_w > 2.0 && (y_hi - y_lo) > 2.0;
    let fit = if measured {
        (size * WINDOW_HALF_W / half_w)
            .min(2.0 * size * WINDOW_HALF_H / (y_hi - y_lo))
            .clamp(FIT_FLOOR, FIT_CEILING)
    } else {
        1.0
    };
    let mid_y = 0.5 * (y_lo + y_hi);
    let dy = size * BODY_CENTRE_Y - (centre.y + (mid_y - centre.y) * fit);
    skeleton.fit(centre, fit, dy);
    for head in &mut heads {
        head.reach *= fit;
        head.pad *= fit;
    }

    Organism {
        skeleton,
        heads,
        fringe: symbiont::select(features),
        centre: Point::new(centre.x, centre.y + dy),
        extent: extent * fit,
        capsule: capsule * fit,
        gauge: subject_gauge * fit,
        per_head,
        tuning,
    }
}

// ---------------------------------------------------------------------------
// The picture
// ---------------------------------------------------------------------------

/// Draw the plate at one tuning.
#[allow(clippy::too_many_lines)]
fn render_with(
    features: &Features,
    opts: &RenderOpts,
    tuning: Tuning,
) -> Result<RenderOutput, RenderError> {
    let seeds = PlateSeeds::from_features(ID, features)?;
    let fingerprint = *seeds.fingerprint();
    let n_grow = LayerNoise::from_seed(&layer_seed(&fingerprint, ID, LAYER_GROWTH));
    let n_hair = LayerNoise::from_seed(&layer_seed(&fingerprint, ID, LAYER_FILAMENT));
    let n_paper = Noise::from_seed(&layer_seed(&fingerprint, ID, LAYER_PAPER));
    let n_grain = LayerNoise::from_seed(&layer_seed(&fingerprint, ID, LAYER_PAPER));
    let n_sym = LayerNoise::from_seed(&layer_seed(&fingerprint, ID, LAYER_SYMBIONT));

    let mut canvas = Canvas::for_opts(*opts)?;
    let size = f64::from(opts.size);
    let px = |at_2048: f64| at_2048 * (size / 2048.0);

    lay_ground(&mut canvas, n_paper, n_grain);

    let organism = build(features, opts, tuning);
    let skeleton = &organism.skeleton;
    let mirror = skeleton.mirrored(organism.centre.x);

    let mut order: Vec<usize> = (1..skeleton.nodes.len()).collect();
    order.sort_by_key(|&i| (skeleton.nodes[i].depth, skeleton.nodes[i].func));

    for (half, salt) in [(skeleton, 0_u64), (&mirror, MIRROR_SALT)] {
        // Segments, trunk before tip: later ink overlays earlier ink, which is
        // the order a pen would take.
        for &i in &order {
            segment(&mut canvas, features, half, i, &px, n_grow, salt);
        }
        for head in &organism.heads {
            let node = &half.nodes[head.node];
            let placed = organism.darts_for(head, half, salt, n_hair);
            let t = tone(node.h1, px(TRUNK_HALF));
            let jitter = 0.62 + 0.75 * n_hair.unit(hash2(node.func as u64, 7 ^ salt));
            bloom::draw(
                &mut canvas,
                &head.bloom,
                head.form,
                bloom::Throw {
                    at: node.pos,
                    axis: node.angle,
                    reach: head.reach * jitter,
                    gauge: organism.gauge,
                    darts: organism.tuning.darts,
                    separation: organism.tuning.separation,
                    budget: organism.per_head,
                    amplitude: organism.tuning.harmonic,
                },
                &placed.placed,
                (node.h1 * 0.95).max(px(FILAMENT_FLOOR)),
                ink_at(t, 1.0),
                INK_DEEP.mix(INK_PALE, t).to_color_alpha(VEIL_ALPHA * 1.4),
            );
        }
    }

    capsule(
        &mut canvas,
        features,
        organism.centre,
        organism.capsule,
        &px,
        n_grow,
    );

    for flip in [false, true] {
        symbiont::draw(
            &mut canvas,
            features,
            &organism.fringe,
            skeleton,
            organism.centre,
            organism.extent,
            size * SHEET_BOUND,
            px(1.0),
            n_sym,
            ACCENT,
            ACCENT_COOL,
            INK_DEEP.to_color_alpha(0.45),
            flip,
        );
    }

    if opts.furniture {
        caption(&mut canvas, features, size, &px);
    }
    vignette(&mut canvas);

    Ok(RenderOutput::new(canvas.into_pixmap()).with_caps(caps_of(&organism)))
}

/// The ground: the warm paper and its texture, and nothing the binary decides.
///
/// One function, called by [`render_with`] and by [`render_ground`], so the
/// blank-ground control cannot drift from the ground it is a control for.
fn lay_ground(canvas: &mut Canvas, mottle: Noise, grain: LayerNoise) {
    canvas.fill(PAPER.to_color());
    paper(canvas, mottle, grain);
}

/// **§11.11's blank-ground control**: this plate's ground and furniture, with
/// everything the binary decides suppressed.
///
/// The flatness freeze is a per-plate regression value, and the question it
/// cannot answer on its own is whether the value describes *the drawing* or
/// the paper it is drawn on. On this plate the honest answer is mostly the
/// paper — `M` is 77–97% ground grain at the frozen size — so three of the
/// four frozen rows are satisfied by a sheet with no organism on it at all.
/// This is the render that says so, and
/// `the_freeze_is_not_satisfied_by_this_plates_own_ground` is what reads it.
///
/// Not a plate a user can ask for: it takes the same `Features` and produces
/// the sheet the plate would have printed if the binary had decided nothing.
///
/// # Errors
/// As [`Plate::render`].
pub fn render_ground(features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
    let seeds = PlateSeeds::from_features(ID, features)?;
    let fingerprint = *seeds.fingerprint();
    let mut canvas = Canvas::for_opts(*opts)?;
    let size = f64::from(opts.size);
    let px = |at_2048: f64| at_2048 * (size / 2048.0);
    lay_ground(
        &mut canvas,
        Noise::from_seed(&layer_seed(&fingerprint, ID, LAYER_PAPER)),
        LayerNoise::from_seed(&layer_seed(&fingerprint, ID, LAYER_PAPER)),
    );
    if opts.furniture {
        caption(&mut canvas, features, size, &px);
    }
    vignette(&mut canvas);
    Ok(RenderOutput::new(canvas.into_pixmap()))
}

/// One segment: its stored spine filled as a tapering ribbon, plus the
/// engraving that makes it read as ink rather than as a stroke.
fn segment(
    canvas: &mut Canvas,
    features: &Features,
    skeleton: &Skeleton,
    i: usize,
    px: &impl Fn(f64) -> f64,
    noise: LayerNoise,
    salt: u64,
) {
    let node = &skeleton.nodes[i];
    if node.spine.len() < 2 {
        return;
    }
    let func = &features.code.functions[node.func];
    let pts = &node.spine;
    let d = node.spine[0].distance(node.pos);
    let t = tone(node.h1, px(TRUNK_HALF));
    let color = ink_at(t, 1.0);

    ink::fill_taper(canvas, pts, node.h0, node.h1, color);

    // Engraved striation on anything thick enough to hold it: the pale burin
    // lines that model a stem's roundness, and the difference between a branch
    // and a length of rubber tubing.
    if node.h1 > px(1.15) {
        let inner = PAPER
            .mix(INK_DEEP.mix(INK_PALE, t), 0.24)
            .to_color_alpha(0.92);
        let ln = pts.len();
        let rails: &[f64] = if node.h1 > px(3.0) {
            &[-0.72, -0.46, -0.16, 0.16, 0.46, 0.72]
        } else {
            &[-0.55, 0.0, 0.55]
        };
        for &frac in rails {
            let mut line = pts.clone();
            let (h0, h1) = (node.h0, node.h1);
            ink::displace(&mut line, |u| {
                let s = u * u * (3.0 - 2.0 * u);
                (h0 + (h1 - h0) * s) * frac
            });
            let a = ln / 12;
            let b = ln - ln / 6;
            if b > a + 2 {
                ink::hairline(canvas, &line[a..b], inner, px(0.62).min(node.h1 * 0.34));
            }
        }
    }

    // §7.5: barbs along the stem from `branch_count`. A branchy function grows
    // pinnae.
    if node.h1 > px(1.05) && func.branch_count > 2 {
        let barbs = (((f64::from(func.branch_count)).sqrt() * 1.7) as usize).clamp(2, 18);
        let ln = pts.len();
        for k in 0..barbs {
            let u = 0.20 + 0.72 * ((k as f64) / (barbs as f64));
            let idx = ((u * ((ln - 1) as f64)) as usize).min(ln - 2);
            let at = pts[idx];
            let a = libm::atan2(pts[idx + 1].y - at.y, pts[idx + 1].x - at.x);
            let side = if k % 2 == 0 { 1.0 } else { -1.0 };
            let jit = noise.signed(hash2((node.func as u64) ^ salt, 0x300 + k as u64));
            let theta = a + side * (1.02 + 0.24 * jit);
            let len = (node.h1 * 5.5).min(d * 0.34)
                * (0.6 + 0.5 * noise.unit(hash2((node.func as u64) ^ salt, 0x400 + k as u64)));
            let mid = Point::new(
                at.x + len * 0.55 * libm::cos(a + side * 0.55),
                at.y + len * 0.55 * libm::sin(a + side * 0.55),
            );
            let tip = Point::new(at.x + len * libm::cos(theta), at.y + len * libm::sin(theta));
            let barb = ink::sample_cubic(at, mid, mid, tip, 8);
            ink::fill_taper(canvas, &barb, node.h1 * 0.5, 0.0, color);
        }
    }
}

/// The central capsule: the reticulated test every limb is seated on.
///
/// Its lattice is the section table — one strut per section, weighted by
/// virtual size — and its rosette is the entropy curve read **in VA order**
/// (§4.8 names this rosette as one of the three VA-space consumers), so the
/// middle of the plate carries the shape of the file rather than a blank disc.
///
/// # The eye, and the three things that stop it being one
///
/// §7.5: "Struts must **not** converge on the centre: any ringed disc with a
/// bright convergent middle becomes an eye, and the eye is then the only thing
/// anyone looks at." The prototype obeyed the letter of that — nothing reached
/// the middle — and the first render of this port still drew a perfect eye: a
/// blank pale disc inside a ring, with the rosette's rays around it reading as
/// an iris. Not converging is necessary and not sufficient. Three changes
/// together:
///
/// * the shells are an **ovoid**, not a circle, so the outline is a frustule
///   rather than a pupil;
/// * the struts are a **rib band** between the two shells, so they are a
///   texture on the wall instead of a halo around a hole;
/// * the rosette is **areolate** — the entropy curve read round the interior
///   as a phyllotaxis of pores, at the golden angle — so the middle of the
///   capsule is exactly as busy as its edge and there is nothing at the centre
///   to look at. A sunflower's rosette has uniform areal density by
///   construction (`r ∝ √i`), which is the property being used.
///
/// The star polygon `{M/k}` was the first repair and it was not enough: every
/// chord of a fixed skip is tangent to one circle, so the mesh drew its own
/// bright pupil inside the envelope. Measured on the render, not reasoned
/// about — see `the_capsule_has_no_eye` for the statistic that decides it.
fn capsule(
    canvas: &mut Canvas,
    features: &Features,
    centre: Point,
    r: f64,
    px: &impl Fn(f64) -> f64,
    noise: LayerNoise,
) {
    if r < 2.0 {
        return;
    }
    let ink_c = INK_DEEP.to_color_alpha(0.95);
    let faint = INK_DEEP.to_color_alpha(0.55);
    let mesh_ink = INK_DEEP.to_color_alpha(0.42);
    // The test is taller than it is wide, the way a central capsule is when
    // the pseudopodia leave it radially.
    let ovoid = |a: f64| 1.0 + CAPSULE_OVOID * libm::cos(2.0 * a - core::f64::consts::PI);

    // Two shells, hand-wobbled, each **one closed contour** (§11.3.1).
    for (k, (rr, w)) in [(1.00_f64, 1.20_f64), (0.78, 0.55)].into_iter().enumerate() {
        let profile = ink::blob(centre, 240, |a| {
            r * rr
                * ovoid(a)
                * (1.0
                    + 0.018 * libm::sin(7.0 * a + (k as f64))
                    + 0.010 * noise.signed(hash2(k as u64, (a * 40.0) as u64)))
        });
        ink::stroke_ring(canvas, &profile, ink_c, px(w));
    }

    // Struts, one per section, in proportion to virtual size.
    let sections = &features.container.sections;
    let n = sections.len().clamp(8, 40);
    for i in 0..n {
        let a = crate::canvas::TAU * (i as f64) / (n as f64) + 0.11;
        let heavy = sections
            .get(i)
            .map_or(0.5, |s| norm(s.vsize as f64, 1_048_576.0));
        // Struts stop well short of the middle (§7.5).
        let inner = r * CAPSULE_BAND * ovoid(a);
        let outer = r * (1.0 + 0.03 * heavy) * ovoid(a);
        let pts: Vec<Point> = (0..=8)
            .map(|k| {
                let t = (k as f64) / 8.0;
                let rr = inner + (outer - inner) * t;
                let wob = 0.030
                    * libm::sin(core::f64::consts::PI * t)
                    * noise.signed(hash2(i as u64, 0x31));
                Point::new(
                    centre.x + rr * libm::cos(a + wob),
                    centre.y + rr * libm::sin(a + wob),
                )
            })
            .collect();
        ink::fill_taper(canvas, &pts, px(0.9) * (0.6 + heavy), px(0.35), ink_c);
    }

    // The areolate rosette: the entropy curve read round the interior at the
    // golden angle, one pore per sample, sized by the entropy there. A bearing
    // whose VA is backed by no file bytes leaves a **vacancy**, so the pattern
    // carries the container's holes as well as its bytes.
    let rosette = entropy_rosette(features, ROSETTE_SLOTS);
    let field = r * CAPSULE_BAND * 1.52;
    let spacing = field / (ROSETTE_SLOTS as f64).sqrt();
    for (i, value) in rosette.iter().enumerate() {
        let Some(e) = value else { continue };
        let t = ((i as f64) + 0.5) / (ROSETTE_SLOTS as f64);
        let a = (i as f64) * GOLDEN_ANGLE;
        let rr = field * t.sqrt() * ovoid(a);
        let at = Point::new(centre.x + rr * libm::cos(a), centre.y + rr * libm::sin(a));
        let pore = spacing * (0.20 + 0.46 * e.clamp(0.0, 1.0));
        if pore < px(0.35) {
            continue;
        }
        let profile = ink::blob(at, 12, |theta| {
            pore * (1.0 + 0.10 * libm::cos(3.0 * theta + a))
        });
        ink::fill_polygon(canvas, &profile, faint);
        ink::stroke_ring(canvas, &profile, mesh_ink, px(0.34));
    }
}

/// Pores in the capsule's areolate rosette.
const ROSETTE_SLOTS: usize = 144;

/// The golden angle, `τ · (1 − 1/φ)` in radians — a literal, because it is a
/// constant and constants do not need a rounding argument.
const GOLDEN_ANGLE: f64 = 2.399_963_229_728_653;

/// How much taller than wide the capsule's ovoid is.
const CAPSULE_OVOID: f64 = 0.11;

/// Radius the strut band starts at, as a fraction of the capsule.
const CAPSULE_BAND: f64 = 0.50;

/// The entropy curve read round the capsule **in VA order** (§4.8).
///
/// §3.4's windows are file-offset based, and §4.8 names this rosette as a
/// VA-space consumer: the address space is sampled uniformly at `slots`
/// bearings, each sample translated to a file offset through
/// [`AddressMap`] — the foundation's one implementation of that rule, so six
/// plates cannot disagree about where a function is — and the entropy window
/// containing that offset supplies the radius. A bearing whose VA is backed by
/// no file bytes (`.bss` is the everyday case) draws no ray, which is why this
/// returns `Option`s rather than zeros: an unbacked slot is a *gap* in the
/// lattice, not a zero-entropy reading.
///
/// With no mapped sections at all — a hand-edited or salvage sidecar — the
/// curve is read in file order instead, which is the same rosette for a
/// subject where the two orders cannot differ.
fn entropy_rosette(features: &Features, slots: usize) -> Vec<Option<f64>> {
    let curve = &features.bytes.entropy.values_q;
    if curve.is_empty() || slots == 0 {
        return vec![None; slots];
    }
    let window = u64::from(features.bytes.entropy.window).max(1);
    let map = AddressMap::from_sections(&features.container.sections);
    let span = features
        .container
        .sections
        .iter()
        .filter(|s| s.mapped_len() > 0)
        .fold(None::<(u64, u64)>, |acc, s| {
            let end = s.va.saturating_add(s.mapped_len());
            Some(match acc {
                None => (s.va, end),
                Some((lo, hi)) => (lo.min(s.va), hi.max(end)),
            })
        });
    let at_offset = |offset: u64| -> f64 {
        let index = (offset / window) as usize;
        f64::from(curve[index.min(curve.len() - 1)]) / 4096.0
    };
    match span {
        Some((lo, hi)) if hi > lo && !map.is_empty() => (0..slots)
            .map(|i| {
                let va = lo + (hi - lo) * (i as u64) / (slots as u64);
                map.file_off(va).map(at_offset)
            })
            .collect(),
        _ => (0..slots)
            .map(|i| {
                let index = i * curve.len() / slots;
                Some(f64::from(curve[index.min(curve.len() - 1)]) / 4096.0)
            })
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// Paper
// ---------------------------------------------------------------------------

/// Mottle and grain, laid down before any ink.
///
/// The mottle is two octaves of the foundation's value noise (§7.2.6 — "six
/// prototypes wrote their own value noise"); the grain is one indexed draw per
/// pixel. Both are §7.2.1 corollary 1's *exempt* uniform ground texture: they
/// are uniform by construction and carry no spatial claim.
fn paper(canvas: &mut Canvas, mottle: Noise, grain: LayerNoise) {
    let size = canvas.size() as usize;
    let pixels = canvas.pixmap_mut().pixels_mut();
    for y in 0..size {
        let fy = (y as f64) / (size as f64);
        for x in 0..size {
            let fx = (x as f64) / (size as f64);
            let m = 0.62 * mottle.at(fx * PAPER_MOTTLE_FREQ, fy * PAPER_MOTTLE_FREQ)
                + 0.38 * mottle.at(fx * PAPER_FIBRE_FREQ + 31.0, fy * PAPER_FIBRE_FREQ + 17.0);
            let g = grain.signed(hash2(x as u64, ((y as u64) << 20) | 0x5a5a));
            let dl = PAPER_GRAIN * (m * 2.0 - 1.0) + PAPER_GRAIN * 0.35 * g;
            let c = PAPER.shift_lightness(dl).to_color();
            if let Some(slot) = pixels.get_mut(y * size + x) {
                *slot = tiny_skia::ColorU8::from_rgba(
                    (c.red() * 255.0 + 0.5) as u8,
                    (c.green() * 255.0 + 0.5) as u8,
                    (c.blue() * 255.0 + 0.5) as u8,
                    255,
                )
                .premultiply();
            }
        }
    }
}

/// Lattice frequency of the paper's broad mottle, over the canvas.
const PAPER_MOTTLE_FREQ: f64 = 9.0;

/// Lattice frequency of its fibre.
const PAPER_FIBRE_FREQ: f64 = 41.0;

/// A soft darkening toward the corners — the plate's own shadow.
fn vignette(canvas: &mut Canvas) {
    let size = canvas.size() as usize;
    let half = (size as f64) * 0.5;
    let max_d2 = 2.0 * half * half;
    let pixels = canvas.pixmap_mut().pixels_mut();
    for y in 0..size {
        let dy = (y as f64) - half;
        for x in 0..size {
            let dx = (x as f64) - half;
            let r = (dx * dx + dy * dy) / max_d2;
            let k = 1.0 - VIGNETTE * r * r;
            if let Some(slot) = pixels.get_mut(y * size + x) {
                let c = slot.demultiply();
                *slot = tiny_skia::ColorU8::from_rgba(
                    (f64::from(c.red()) * k) as u8,
                    (f64::from(c.green()) * k) as u8,
                    (f64::from(c.blue()) * k) as u8,
                    c.alpha(),
                )
                .premultiply();
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Furniture (§7.4.5's `Integral`)
// ---------------------------------------------------------------------------

/// Cap height of the plate's title, in reference pixels.
const TITLE_CAP: f64 = 17.0;

/// Letter-spacing of the title.
const TITLE_TRACK: f64 = 9.0;

/// Cap height of the two determination lines.
const LEGEND_CAP: f64 = 8.6;

/// Letter-spacing of those lines.
const LEGEND_TRACK: f64 = 2.6;

/// The caption and its hairline rule at the foot of the sheet.
///
/// §7.4.5: the contents "must cover at least what the shared band carries —
/// filename, format/arch/size, fingerprint prefix, plate id and version, tool
/// version — in the plate's own typography". The prototype carried the
/// filename alone; the two determination lines under the rule are the rest,
/// set the way a plate's Latin names are set.
fn caption(canvas: &mut Canvas, features: &Features, size: f64, px: &impl Fn(f64) -> f64) {
    let title =
        crate::png::transliterate_latin1(features.input.filename.rsplit('/').next().unwrap_or(ID))
            .to_uppercase();
    let cap = px(TITLE_CAP);
    let track = px(TITLE_TRACK);
    let width = tracked_width(&title, cap, track);
    let colour = INK_DEEP.to_color_alpha(0.80);
    tracked_text(
        canvas,
        &title,
        Point::new(size * 0.5 - width * 0.5, size * 0.938),
        cap,
        track,
        colour,
    );

    // A hairline rule under the specimen, the width of the caption plus air.
    let half = (width * 0.5 + px(38.0)).min(size * 0.34);
    ink::hairline(
        canvas,
        &[
            Point::new(size * 0.5 - half, size * 0.898),
            Point::new(size * 0.5 + half, size * 0.898),
        ],
        INK_DEEP.to_color_alpha(0.35),
        px(0.9),
    );

    let faint = INK_DEEP.to_color_alpha(0.62);
    for (line, y) in legend_lines(features).iter().zip([0.963, 0.981]) {
        let cap = px(LEGEND_CAP);
        let track = px(LEGEND_TRACK);
        let width = tracked_width(line, cap, track);
        tracked_text(
            canvas,
            line,
            Point::new(size * 0.5 - width * 0.5, size * y),
            cap,
            track,
            faint,
        );
    }
}

/// The two determination lines, as text — the same strings the plate draws, so
/// a test can read them without rasterising (§7.4.5's five requirements).
fn legend_lines(features: &Features) -> [String; 2] {
    let fingerprint = features
        .identity
        .fingerprint
        .get(..16)
        .unwrap_or(features.identity.fingerprint.as_str())
        .to_uppercase();
    [
        format!(
            "{} · {} · {} BYTES · {} FUNCTIONS",
            format_kind(features.input.format),
            format_arch(&features.input.arch),
            grouped(features.input.file_size),
            grouped(features.code.functions.len() as u64)
        ),
        format!(
            "{fingerprint} · {} V{PLATE_VERSION} · EXEVIZ {}",
            ID.to_uppercase(),
            crate::png::transliterate_latin1(&features.tool_version).to_uppercase()
        ),
    ]
}

fn format_kind(format: BinaryFormat) -> &'static str {
    match format {
        BinaryFormat::Elf32 => "ELF32",
        BinaryFormat::Elf64 => "ELF64",
        BinaryFormat::Pe32 => "PE32",
        BinaryFormat::Pe32Plus => "PE32+",
        BinaryFormat::Raw => "RAW",
    }
}

fn format_arch(arch: &Arch) -> String {
    match arch {
        Arch::X86 => "X86".to_owned(),
        Arch::X86_64 => "X86-64".to_owned(),
        Arch::Other(name) => crate::png::transliterate_latin1(name).to_uppercase(),
    }
}

/// `12,345` — grouped decimals, the way a plate sets a number.
fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Width of a letter-spaced run.
fn tracked_width(text: &str, cap: f64, track: f64) -> f64 {
    let chars = text.chars().count();
    font::text_width_px(text, cap) + track * ((chars.max(1) - 1) as f64)
}

/// Draw a letter-spaced run, one glyph at a time.
fn tracked_text(
    canvas: &mut Canvas,
    text: &str,
    origin: Point,
    cap: f64,
    track: f64,
    colour: tiny_skia::Color,
) {
    let mut x = origin.x;
    for ch in text.chars() {
        let s = ch.to_string();
        if let Some(path) = font::text_path(&s, Point::new(x, origin.y), cap) {
            canvas.stroke_path(&path, colour, font::stroke_width_px(cap) * 1.1);
        }
        x += font::text_width_px(&s, cap) + track;
    }
}
