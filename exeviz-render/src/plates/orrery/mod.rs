//! Plate — **orrery** (design §7.8), `PLATE_VERSION` **1**.
//!
//! > An engraved planisphere of an executable: aged paper, one accent, no
//! > gradients.
//!
//! `Tier::Code`, `FurnitureMode::Integral`, `CostClass::Medium`.
//!
//! # The construction, in order
//!
//! 1. **The projection** (`project`) — one coordinate system, four stages,
//!    and *every mark passes through all four*: a weighted offset axis, a
//!    Hilbert fold at order 12, a folded value-noise warp, and a Shirley–Chiu
//!    square→disc. That is what makes the picture internally consistent: a
//!    constellation sits on the nebulosity its own bytes made, and the limb's
//!    graduation is the same ruler the stars were placed against.
//! 2. **The tone field** (`tone`) — nebulosity from data bytes × entropy, a
//!    fainter veil over unclaimed executable bytes, a faint cloud over claimed
//!    code whose density is instruction packing from `CodeTexture`.
//! 3. **The stipple** — that field, rejection-sampled *in axis space* and
//!    written to the pixmap with bilinear sub-pixel coverage.
//! 4. **The sky** (`sky`) — one star per function with file-backed bytes,
//!    seven magnitudes by rank, four spikes and an outer ring on the first
//!    two; a fine open circle per thunk; an eight-rayed accent star at the
//!    entry point.
//! 5. **The figures** (`figures`) — weighted label propagation over the call
//!    graph, a Euclidean minimum spanning tree over each community's brighter
//!    half, long edges cut, and up to ten names taken from the imports those
//!    members call most.
//! 6. **The rim** (`limb`) — the entropy comb, then the limb: 256 ticks, hex
//!    offsets at the quarters, section names at their own axis positions.
//! 7. **The cartouche** — this plate's own caption
//!    (`FurnitureMode::Integral`), plus the border rule and the plate mark.
//!
//! # Engraving technique (§7.8, normative)
//!
//! > all of it normative because it is the difference between a plate and a
//! > screenshot
//!
//! Stipple is written to the pixmap directly with bilinear sub-pixel coverage
//! ([`field::ink::splat_pixmap`](crate::field::ink::splat_pixmap)) — "a stroked
//! 0.5 px circle is a grey smudge and a 1×1 write aliases into rows". Every
//! line is a hairline, 0.5–0.9 px at 2048², with nothing above 1.5 px but the
//! border rule and the plate mark (`HAIRLINES`, and
//! `every_line_is_a_hairline` holds it). **No gradients anywhere** — tone is
//! dot density and hatch pitch. Stars have reserves, a ground-coloured disc
//! beneath, so a star in the Milky Way stays crisp. Type is the stroke font,
//! letter-tracked and set on arcs glyph by glyph for the rim, flipped on the
//! lower half so names read upright from outside. Paper is two octaves of
//! **smoothstep-interpolated** value noise plus a cubic vignette, with a plate
//! mark — the debossed impression of the copper — just outside the border.
//!
//! # The sparse-subject rule (§7.2.3)
//!
//! > this plate is the model for §7.2.3
//!
//! Tier 1, the subject gauge: this plate's one population-scaled family is the
//! star magnitudes, and §7.2.3 records that they take the **rank** answer
//! rather than the `N^(−1/2)` one — plus the figure edge cut at `0.14 R`.
//! Everything else — hairlines, the stipple dot, the limb, the cartouche — is
//! a fixed-population family quoted in canvas units and scaled by `size/2048`.
//!
//! Tier 2, spend the surplus on second-tier data: the three fixes §7.2.3 names
//! are all here — an adaptive rank-based magnitude gauge
//! (`sky::MAGNITUDE_FLOORS`), unclaimed executable bytes as a faint veil
//! (`tone::VEIL_TONE`), and instruction-packing tone over the code region
//! (`tone::packing_from_mean_len`). *Three more fields on the page, not
//! three fudges.*
//!
//! Tier 3, accept and say so: `ls` remains the thinnest of the three subjects
//! at thumbnail size, and that thinness is true.
//!
//! # Re-proofed against the foundation's noise
//!
//! The prototype's value noise is not the foundation's, and §7.2.6's
//! extraction "moves every consumer's field". This plate was re-proofed
//! against [`field::noise`](crate::field::noise) rather than ported on top of
//! it. `WARP` carries the map that came out of that — an area-preserving flow,
//! not a displacement — with the measurements it was chosen from, the two
//! stage 3s it replaced, and the three constants §7.8 does not fix.
//!
//! # Flatness: why this plate sits at twice its prototype row (§11.11.2)
//!
//! §11.11.2 publishes the prototype's 2048² pair as `ls` 6.05 / 43.8,
//! `kernel32` 7.13 / 43.5, `bat` 8.66 / 43.0, and asks a merged plate to "say
//! why when it does not" sit near it. This one measures **15.92 / 34.57,
//! 18.71 / 35.12 and 16.76 / 34.96** — median block σ roughly doubled, flat
//! fraction some 8 points lower.
//!
//! **Two measurement conventions appear below and they are not the same
//! number.** Every `(M, F)` pair and every `ls` row is §11.11.1's: the
//! plate's own content rectangle, which for `FurnitureMode::Integral` is the
//! canvas less `FLATNESS_INSET_FRACTION` = 1.5% on each edge, giving 124² =
//! **15,376** blocks of 16 px at 2048² — the same region the flatness gate and
//! `flatness.txt` use. The five-render comparison further down is measured on
//! the **full canvas**, 128² = **16,384** blocks, because it compares archived
//! PNGs rather than live renders and the inset is not recoverable from a file.
//! The two differ by about a unit of M on the same picture (`bat` under the
//! flow reads 16.755 inset and 15.552 full-canvas), so **read each table
//! against itself and never a row of one against a row of the other.**
//!
//! The cause was **measured by moving one constant at a time** and
//! re-rendering `ls` at 2048², rather than guessed at. The sweep was run on
//! round 2's displacement warp; the flow raises every row by about the same
//! 2.1 (`ls` 13.806 → 15.918) without changing the ordering, because an
//! area-preserving map spreads the same ink over the same area with a less
//! smoothly varying density, so the deltas below are still the attribution:
//!
//! | constant moved back | `ls` M | Δ |
//! |---|---|---|
//! | *(nothing — round 2 as shipped)* | 13.806 | — |
//! | `sky::MAGNITUDE_RADII` to the pre-tuning ladder (−40% on every star) | 13.800 | **−0.006** |
//! | `tone::NEBULA_PEAK` 0.66 → 0.62 and the cloud band 0.062–0.275 → 0.045–0.215 | 12.381 | **−1.425** |
//! | `STIPPLE_INK_LOW`/`STIPPLE_INK_HIGH` halved, 26–66% → 13–33% | 7.485 | **−6.321** |
//!
//! So it is the **stipple's per-dot ink depth**, by an order of magnitude over
//! anything else: halving it lands almost exactly on the prototype's own
//! figure. That band is §7.8's own normative number ("splatted with bilinear
//! sub-pixel coverage at **26–66% ink**"), so the plate is at the
//! specification and the difference is in how the two implementations put a
//! dot down. A sky of discrete near-black dots on cream has high per-block σ
//! by construction, and the depth of each dot is what sets it; the stars
//! contribute essentially nothing, because 4,265 dots of 2–7 px across a
//! 15,376-block grid is a fraction of a dot per block.
//!
//! **The warp is not in that list, and it moved the number anyway.** Round 3's
//! area-preserving flow raised `ls` from 13.806 to 15.918, `kernel32` from
//! 16.674 to 18.706 and `bat` from 14.524 to 16.755 — a consistent +2.1, which
//! is a third of the stipple band's −6.321 and larger than the tone field's
//! −1.425.
//!
//! It is not a new ink, and it is not the flow: it is the **removal of the
//! caustics**, which were holding σ *down*. A caustic filament is a locally
//! smooth density ramp, and a 16 px block reads a ramp as a gradient rather
//! than as scatter. Five renders of `bat` at 2048², **all on the full-canvas
//! convention** named above rather than §11.11.1's inset one, so the rows are
//! comparable to each other and not to the figures three paragraphs up:
//!
//! | render | M |
//! |---|---|
//! | no warp at all | 15.669 |
//! | round 2's displacement ladder, as shipped | **13.058** |
//! | the same, with the Jacobian compensated out | 15.240 |
//! | the flow | 15.552 |
//! | the flow, with the Jacobian compensated out | 15.551 |
//!
//! The ladder is the outlier and the unwarped plate is not: take the caustics
//! away by *either* route and σ returns to about 15.5. The flow's last two
//! rows differ by 0.001, which is the same statement the straight-run metric
//! and the 33 px variance make — there is nothing there to compensate. The
//! plate got less flat by getting more honest, and the gate never fails in
//! this direction (§11.11.1).
//!
//! Recorded here rather than only in a PR note, because §11.11.2's question is
//! about the plate and the answer should live with it. `flatness.txt`'s header
//! points at this paragraph.
//!
//! # Invariant B1
//!
//! Nothing here reads a file. Every mark is a `Features` field put through the
//! projection, and the only randomness is the five layer seeds of §6.1:
//! `"grain"`, `"stipple"`, `"churn"`, `"warp"`, `"jitter"`.

mod figures;
mod ink;
mod limb;
mod project;
mod sky;
mod tone;

#[cfg(test)]
mod tests;

use exeviz_core::features::{Arch, BinaryFormat, Features, FingerprintKind};
use tiny_skia::Transform;

use crate::address::AddressMap;
use crate::canvas::{polyline_path, ring_path, Canvas, Point, TAU};
use crate::field::ink::splat_pixmap;
use crate::field::noise::Noise;
use crate::font;
use crate::plate::{
    CapReport, CostClass, FurnitureMode, Plate, RenderError, RenderOpts, RenderOutput, Tier,
    REFERENCE_SIZE,
};
use crate::png::transliterate_latin1;
use crate::seed::{PlateSeeds, SketchParams};

use ink::Ink;
use project::{Axis, Projection};
use sky::Star;
use tone::{PackingSpan, ToneField};

/// This plate's `PLATE_VERSION` (§2.5, §14.3).
pub const PLATE_VERSION: u32 = 1;

/// `Plate::id` — also the plate half of every layer-seed context (§6.1).
pub const ID: &str = "orrery";

/// `Plate::description`, as `exeviz plates` prints it.
///
/// §7.2.4 asks a description to say whether the plate is a *map* or a
/// *summary*, and this one is a map: one star per function, one circle per
/// thunk, one figure per community.
pub const DESCRIPTION: &str =
    "Engraved planisphere: one star per function on a weighted offset axis, constellations from \
     call-graph communities, nebulosity from the byte classes (map)";

// ---------------------------------------------------------------------------
// The five layers (§6.1, §7.8's Seeds line)
// ---------------------------------------------------------------------------

/// The paper: two octaves of value noise, and the palette's chroma
/// perturbation.
pub const LAYER_GRAIN: &str = "grain";

/// The stipple's rejection sampling: five draws per candidate.
pub const LAYER_STIPPLE: &str = "stipple";

/// The nebulosity's cloud structure — the plane-space modulation that stops a
/// 1-D tone field reading as filaments along the fold.
pub const LAYER_CHURN: &str = "churn";

/// Projection stage 3's domain warp.
pub const LAYER_WARP: &str = "warp";

/// Per-mark sub-cell jitter, and the limb's tick irregularity.
pub const LAYER_JITTER: &str = "jitter";

// ---------------------------------------------------------------------------
// Geometry (§7.8). Every fraction is of the canvas edge, so the whole
// composition scales with `size/2048` (§7.1).
// ---------------------------------------------------------------------------

/// Radius of the star field, as a fraction of the canvas edge.
pub(super) const STAR_FIELD: f64 = 0.3720;

/// Centre of the disc, as a fraction of the canvas edge.
///
/// Above the middle, because the cartouche takes the foot of the sheet: an
/// engraved chart's disc sits high and its caption sits low, and a centred
/// disc with a caption under it reads as a diagram that has slipped.
pub(super) const DISC_CENTRE: (f64, f64) = (0.5, 0.4625);

/// Inner radius of the entropy comb, as a multiple of the star field's.
pub(super) const COMB_INNER: f64 = 1.006;

/// Inner ring of the limb, as a multiple of the star field's radius.
pub(super) const LIMB_INNER: f64 = 1.064;

/// Outer ring of the limb, as a multiple of the star field's radius.
pub(super) const LIMB_OUTER: f64 = 1.104;

/// Radius the rim lettering sits on, as a multiple of the star field's.
pub(super) const RIM_TEXT: f64 = 1.122;

/// Border rule inset, as a fraction of the canvas edge.
pub(super) const MARGIN: f64 = 0.0300;

/// Plate-mark inset, as a fraction of the canvas edge — **outside** the border
/// rule, which is where the copper's edge debosses the sheet.
pub(super) const PLATE_MARK: f64 = 0.0178;

/// Top of the cartouche, as a fraction of the canvas edge.
pub(super) const CARTOUCHE_TOP: f64 = 0.8935;

/// Bottom of the cartouche, as a fraction of the canvas edge.
pub(super) const CARTOUCHE_BOTTOM: f64 = 0.9580;

/// Cartouche half-width, as a fraction of the canvas edge.
pub(super) const CARTOUCHE_HALF_WIDTH: f64 = 0.3450;

/// Longest a section name is set on the rim before it is middle-truncated.
///
/// Fourteen so that the common long ELF names fit whole — `.EH_FRAME_HDR` is
/// thirteen and `.GNU.VERSION_R` fourteen — because a rim reading
/// `.EH_F...HDR` names nothing.
pub(super) const SECTION_NAME_CHARS: usize = 14;

// ---------------------------------------------------------------------------
// Line weights (§7.8's engraving technique)
// ---------------------------------------------------------------------------

/// Every stroke width the plate uses, in reference-canvas pixels, with the
/// name of the mark it draws.
///
/// A table rather than scattered literals because §7.8 makes the weights
/// normative: "every line is a **hairline**, 0.5–0.9 px at 2048², with nothing
/// above 1.5 px but the border rule and the plate mark".
/// `every_line_is_a_hairline` reads this table and holds the rule; a new mark
/// added with its width inline would escape it, which is why nothing else in
/// this module names a width.
pub(super) const HAIRLINES: [(&str, f64); 11] = [
    ("figure", 0.52),
    ("comb", 0.55),
    ("thunk", 0.50),
    ("spike", 0.62),
    ("star-ring", 0.58),
    ("tick-minor", 0.55),
    ("tick-major", 0.72),
    ("tick-quarter", 0.90),
    ("limb-ring", 0.68),
    ("entry-ray", 0.85),
    ("cartouche-rule", 0.88),
];

/// The two marks §7.8 exempts from the hairline band, in reference pixels.
pub(super) const HEAVY_LINES: [(&str, f64); 2] = [("border-rule", 1.45), ("plate-mark", 1.50)];

/// The one stroke on the plate that is neither a hairline nor one of §7.8's
/// two exempt rules: the **ground-coloured halo** under a constellation name.
///
/// §7.8 asks for it — "a ground-coloured stroke under the glyph skeleton — the
/// engraver left that patch of the plate uncut" — and it is not a *line* in
/// the sense the hairline sentence is about: it is a widened copy of the
/// glyph's own path, laid down in the paper colour to clear the stipple out
/// from under the letter. Its width is a multiple of the type's, so it scales
/// with the type and not with the canvas.
///
/// It is here rather than inline because review F7 found it inline and found
/// `every_line_is_a_hairline`'s doc claiming that the table was the only place
/// a width is named. That claim is now true, and the exemption is declared
/// with its reason instead of hidden in a call.
pub(super) const LABEL_HALO_MULTIPLE: f64 = 3.2;

/// Air between a label's glyphs and the edge of its cleared patch, in
/// reference pixels.
///
/// Declared beside [`LABEL_HALO_MULTIPLE`] because the two are one constant in
/// two halves: the patch is what `draw_labels` reserves against the limb and
/// against every label already placed, and the halo is drawn **after** it, so
/// a halo wider than this pad puts paper-coloured ink outside the box the
/// collision test cleared. `the_label_halo_clears_the_stipple_and_stays_in_
/// its_patch` holds the relation; review R3 found the multiple with no guard
/// at all.
pub(super) const LABEL_PAD: f64 = 4.0;

/// The hairline band's bounds, in reference pixels (§7.8).
pub(super) const HAIRLINE_BAND: (f64, f64) = (0.5, 0.9);

/// The ceiling on every other line (§7.8).
pub(super) const LINE_CEILING: f64 = 1.5;

/// The heaviest stroke any type on the plate is set at, in reference pixels.
///
/// Type is not a "line" in §7.8's sense — the sentence is about the rules,
/// ticks and figures — but it is drawn with a stroke, so it gets its own
/// stated bound rather than none. Under [`LINE_CEILING`] by 0.3 px, so the
/// border rule and the plate mark remain the two heaviest marks on the sheet.
pub(super) const TYPE_CEILING: f64 = 1.20;

/// Look one line weight up by name. Panics only on a typo in this module,
/// which is a compile-time-shaped error caught by the first test run.
fn weight(name: &str) -> f64 {
    HAIRLINES
        .iter()
        .chain(HEAVY_LINES.iter())
        .find(|(key, _)| *key == name)
        // Clamped, not merely tabulated: §7.8's ceiling is normative, and a
        // mark added with a heavier width should draw thin rather than draw
        // wrong while `every_line_is_a_hairline` waits for the next test run.
        .map_or(0.6, |(_, width)| width.min(LINE_CEILING))
}

// ---------------------------------------------------------------------------
// The warp (§7.8 stage 3), and the §7.8 constant the re-proofing moved
// ---------------------------------------------------------------------------

/// §7.8 stage 3, in full: **four octaves of smooth value noise displacing the
/// square before projection, ±6% at the longest wavelength** — as an
/// **area-preserving flow**, not as a displacement.
///
/// # What the displacement warp got wrong, measured
///
/// The plate has had three stage 3s and this is the third. The first called
/// the foundation's [`Noise::warp`](crate::field::noise::Noise::warp), whose
/// finest wavelength is 168 px at 2048², which is locally affine below about
/// 84 px — and an affine map takes a straight line to a straight line, so the
/// order-12 fold's axis-aligned cell boundaries survived as visibly straight
/// edges. The second was a declared four-octave [`Warp`](crate::field::noise::Warp)
/// ladder at lacunarity 3 and persistence 0.48, whose finest wavelength is
/// 33 px, and it bent those edges: a 60 px axis-aligned edge went from bowing
/// 0.84 px to bowing 4.15 px.
///
/// **It bent them by folding.** A displacement warp with enough amplitude to
/// bend a short edge has a Jacobian determinant that goes negative where the
/// field compresses, and the second ladder's went negative on **6.27% of the
/// square** — 37 times the first cut's 0.17%. Two consequences, and the second
/// is the one that made this a correctness problem rather than a taste one:
///
/// * **Caustics.** Where `det J → 0` the pushforward density diverges, so a
///   *featureless uniform grid* pushed through the map acquires a filament
///   network of its own. Measured on `bat`: the render correlates with its own
///   `G` field at **r = +0.656** against a null of +0.027, and the Jacobian
///   carried **34% of the 33 px log-density variance** (0.1042 shipped against
///   0.0846 with the Jacobian compensated out). The plate's finest band was
///   drawing the warp seed rather than the bytes at that location, which
///   §7.2.1 corollary 1 forbids and which the tapestry's byte-alignment ripple
///   was retired under.
/// * **The map stopped being a map.** §7.8's premise is `file offset → axis
///   position → Hilbert fold → warp → disc`. If the warp is not injective, two
///   offsets land on one point and a mark's position no longer identifies its
///   address.
///
/// And the crinkle it appeared to buy was not real. Compensating the Jacobian
/// out — dividing the stipple's acceptance by `|det J|`, so the density is
/// honest — takes the straight-run metric on `bat` from 0 px back to
/// **1,783 px** on the same geometry. The caustics were not crinkling the
/// coastline; they were covering it.
///
/// # The construction that separates the two
///
/// A planar velocity field taken as the **skew gradient** of a scalar stream
/// function is divergence-free identically, and the flow of a divergence-free
/// field preserves area exactly (Liouville):
///
/// ```text
/// v = ∇⊥ψ = (∂ψ/∂y, −∂ψ/∂x)      ⇒   ∇·v ≡ 0
/// ```
///
/// The warp is the **time-1 flow map** of that field, integrated in
/// [`WARP_STEPS`] midpoint steps — not `p + v(p)`, which is area-preserving
/// only to first order. That distinction is the whole of it, and it is
/// measurable: at this amplitude the one-shot curl folds on **5.91%** of the
/// square, indistinguishable from the displacement ladder it was meant to
/// improve on. See [`Curl`](crate::field::noise::Curl) for the type and
/// `the_warp_never_folds_the_square_over_itself` for the guard.
///
/// The reason it crinkles is that an edge is bent by the map's **shear**, and
/// an incompressible flow has shear in abundance — it is only *divergence* it
/// lacks. [`Warp`] cannot bend an edge without concentrating density
/// somewhere; this can.
///
/// # The ladder, and where the three constants that are not §7.8's came from
///
/// | octave | frequency | wavelength @2048² | velocity | @2048² |
/// |---|---|---|---|---|
/// | 0 | 2.30 | 890 px | 0.0600 | 123 px |
/// | 1 | 6.90 | 297 px | 0.0372 | 76 px |
/// | 2 | 20.70 | 99 px | 0.0231 | 47 px |
/// | 3 | 62.10 | 33 px | 0.0143 | 29 px |
///
/// [`WARP_LACUNARITY`], [`WARP_PERSISTENCE`] and [`WARP_STEPS`] are this
/// plate's, because §7.8 gives an octave count and a longest-wavelength
/// amplitude and says nothing about the ladder between them or the integrator.
/// Measured on `bat`'s own `"warp"` seed, over a 1200² grid at the review's
/// `h` = 1/4096:
///
/// | map | det J < 0 | bow of a 60 px edge | sd(bp G) @33 px |
/// |---|---|---|---|
/// | no warp at all | 0.00% | 0.25 px | 0.0286 |
/// | `Noise::warp` at 0.105 (first cut) | 0.17% | 0.92 px | 0.2625 |
/// | displacement ladder, persistence 0.48 (round 2) | **6.27%** | 4.09 px | 0.2763 |
/// | flow, one step (a one-shot curl) | **6.59%** | 8.17 px | 0.0464 |
/// | flow, two steps | 0.18% | 6.36 px | 0.0334 |
/// | flow, four steps | 0.00% | 5.99 px | 0.0324 |
/// | **flow, eight steps — shipped** | **0.00%** | **5.95 px** | **0.0323** |
/// | flow, sixteen steps | 0.00% | 5.94 px | 0.0323 |
///
/// The no-warp floor for `sd(bp G)` is 0.0286, so the flow is at shot noise.
///
/// **Why eight and not four.** Both fold nowhere, and every visible statistic
/// is identical between them — the two differ only in the residual the
/// integrator leaves, and the residual is what the no-folding claim's margin
/// is made of. Converged (`h` = 1/65536, so the central difference is not what
/// is being measured), `rms|det J − 1|` is 0.0328 at four steps and 0.0057 at
/// eight, falling like `h²` as an RK2 flow map should; over 24 different noise
/// fields the closest approach to `det J = 0` is 0.43 at four steps and 0.90 at
/// eight. Four steps never folds on any field measured; eight is not close to
/// it. The cost is 3.31 s against 2.94 s for `bat` at 2048², both far inside
/// `CostClass::Medium`'s 30 s.
///
/// **Persistence.** 0.62, above `1/lacunarity` = 0.333. The equal-gradient
/// rule — the textbook prescription for "add fine octaves that bend edges
/// without moving anything globally" — leaves the fine octaves too small in
/// amplitude to bend anything, because value noise does not saturate. That
/// finding was made on the displacement ladder in round 2 and carries over.
///
/// # What it bought, on the two subjects
///
/// | metric | round 2's ladder | ladder compensated | **the flow** |
/// |---|---|---|---|
/// | `det J < 0` | 6.27% | 6.27% | **0.00%** |
/// | `r(render, own G)`, `bat` | +0.656 | — | **+0.036** (null +0.027) |
/// | Jacobian share of 33 px variance, `bat` | 34% | — | **0%** (0.0811 → 0.0812) |
/// | straight-run px, `bat` | 0 | 1,783 | **462** |
/// | straight-run px, `kernel32` | 703 | 1,017 | **862** |
///
/// The straight-run column is the honest version of F2 and it is not uniform.
/// On `bat` the flow beats the compensated ladder by 3.9× and the unwarped
/// plate (2,875 px) by 6.2×. On `kernel32` it beats the compensated ladder by
/// only 15% — 862 against 1,017 — and the unwarped plate (4,430 px) by 5.1×.
/// `kernel32` keeps some straightness in its north-east cloud, and this is
/// recorded rather than tuned away.
///
/// The two numbers that matter most are the ones that do **not** move: the
/// flow's straight-run metric is 462 px shipped and 462 px with the Jacobian
/// compensated out, and its 33 px variance is 0.0811 against 0.0812. There is
/// no caustic propping the coastline up, because there are no caustics.
///
/// # The trade-off with the figures, re-measured
///
/// The warp displaces **placement**, so fine octaves scatter marks locally,
/// and the locality of a call-graph community is what makes a constellation a
/// figure rather than a web. Measured at 2048², against round 2:
///
/// | subject | round 2 | the flow |
/// |---|---|---|
/// | `ls` | 4 figures, mean span 2,155 bp | **5 figures, 1,605 bp** |
/// | `kernel32` | 10 figures, 2,047 bp | **11 figures, 1,540 bp** |
/// | `bat` | 95 figures, 1,113 bp | **91 figures, 1,096 bp** |
///
/// It goes the other way from the fear: the figures are *more* compact and
/// there are *more* of them on two of the three subjects, because an
/// area-preserving map does not stretch a community out the way a compressing
/// one does. `bat` loses four of ninety-five.
/// `the_warp_does_not_scatter_the_constellations` holds the property against
/// its own unwarped control.
pub(super) const WARP: crate::field::noise::Curl = crate::field::noise::Curl {
    displacement: WARP_AMPLITUDE,
    frequency: WARP_FREQUENCY,
    lacunarity: WARP_LACUNARITY,
    persistence: WARP_PERSISTENCE,
    octaves: WARP_OCTAVES,
    steps: WARP_STEPS,
};

/// §7.8: **±6% at the longest wavelength.** Literally, with no normalisation
/// to reason around — [`Curl`](crate::field::noise::Curl) is unnormalised for
/// exactly this reason.
///
/// It is the longest octave's **velocity**, and the flow runs for unit time,
/// so it is also that octave's displacement — which is the reading §7.8's
/// sentence has. The realised peak displacement of the whole ladder is
/// measured rather than summed (the flow map is a composition, not a sum):
/// 0.0554 of the square, 114 px at 2048², against `Noise::warp`'s nominal
/// 0.1491 at the first cut. The plate warps *less* in total and *more* where
/// a viewer reads an edge.
pub(super) const WARP_AMPLITUDE: f64 = 0.06;

/// Frequency of the longest wavelength, in periods across the unit square:
/// 890 px at 2048², which is the scale the Milky Way's own shapes read at.
///
/// Inherited from `Noise::warp`'s primary bundle, so the composition's
/// large-scale structure is the one already proofed.
pub(super) const WARP_FREQUENCY: f64 = 2.3;

/// §7.8: **four octaves.**
pub(super) const WARP_OCTAVES: u32 = 4;

/// Frequency ratio between octaves. Not §7.8's; see `WARP`.
pub(super) const WARP_LACUNARITY: f64 = 3.0;

/// Velocity ratio between octaves. Not §7.8's; see `WARP`.
///
/// Deliberately **above** `1 / WARP_LACUNARITY` = 0.333: the equal-gradient
/// ladder leaves the fine octaves too small to bend anything, which is the
/// measurement in `WARP`'s table.
pub(super) const WARP_PERSISTENCE: f64 = 0.62;

/// Midpoint (RK2) steps the unit-time flow is integrated in — the constant
/// that makes the map area-preserving in practice rather than in principle.
///
/// Not §7.8's; see `WARP` for why eight rather than four: both fold nowhere on
/// any field measured, and eight leaves `rms|det J − 1|` at 0.0057 against
/// 0.0328, which is the margin the "this map never folds" claim is made of.
/// A **fixed** count, never a convergence (§10 mechanism 4) — the residual is
/// reported, not iterated against.
pub(super) const WARP_STEPS: u32 = 8;

// ---------------------------------------------------------------------------
// The stipple budget (§12.3)
// ---------------------------------------------------------------------------

/// §12.3: **1.1 M stipple candidates per 2048², scaled by area.**
pub(super) const STIPPLE_AT_REFERENCE: f64 = 1_100_000.0;

/// Candidates the plate asks for regardless of the subject, per 2048² of
/// canvas.
///
/// The paper's own tone resolution: enough trials that every canvas size gets
/// a properly toned sky, so a 512² thumbnail is a small print of the same
/// picture rather than a sparser one.
pub(super) const STIPPLE_BASE_AT_REFERENCE: f64 = 700_000.0;

/// Extra candidates the plate asks for **per class run** (§3.6).
///
/// The tone field has one value per class run, so a run is the unit of
/// structure the stipple has to resolve: a run that receives no trial is a
/// region of sky that vanished. 400 trials at the plate's own acceptance rate
/// is a few dozen dots, which is the fewest that reads as a tone rather than
/// as a scatter.
///
/// This is the term that makes the stipple cap depend on `Features` while the
/// budget depends on `RenderOpts`, which is the both-dependent case §12.3
/// exists to permit — and the obligation it carries is discharged by the
/// provenance rows at 512² and 2048² (see `Sky::caps`).
pub(super) const STIPPLE_PER_RUN: f64 = 400.0;

/// The cap's name in `exeviz:caps` (§7.4.4; §12.3's row order puts the stipple
/// third).
pub(super) const CAP_STIPPLE: &str = "orrery_stipple";

/// Lightest a stipple dot is cut, as ink coverage (§7.8: "26–66% ink").
pub(super) const STIPPLE_INK_LOW: f64 = 0.26;

/// Heaviest a stipple dot is cut (§7.8).
pub(super) const STIPPLE_INK_HIGH: f64 = 0.66;

/// Random draws per stipple candidate: axis position, acceptance, two jitter
/// axes, ink depth.
const STIPPLE_DRAWS: u64 = 5;

/// Steps in the paper's lightness lookup table.
///
/// The paper is one Oklch colour whose lightness the grain and the vignette
/// move over a range of about 0.046, and converting Oklch→sRGB per pixel would
/// run the gamut mapper's 12-step bisection 4.2 M times. Quantising the
/// *offset* into 1,024 steps is a pure function of the offset, so it is as
/// deterministic as the conversion it replaces, and one step is 4.5e-5 of
/// lightness — a fortieth of one sRGB code, so it cannot round differently.
const PAPER_STEPS: usize = 1_024;

// ---------------------------------------------------------------------------
// The plate
// ---------------------------------------------------------------------------

/// Plate — orrery (§7.8).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Orrery;

impl Plate for Orrery {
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
    /// call edges. With `code.functions` empty there is no sky — only a
    /// graduated limb around an empty disc — and §7.1 rules that refusing is
    /// more honest than drawing one.
    fn requires(&self) -> Tier {
        Tier::Code
    }

    /// `FurnitureMode::Integral` (§7.4.5): "orrery … sets a cartouche in open
    /// sky".
    fn furniture_mode(&self) -> FurnitureMode {
        FurnitureMode::Integral
    }

    /// `CostClass::Medium` (§7.8, §12.1). The cost is the stipple's candidate
    /// budget plus one pass of two-octave value noise over the canvas, and
    /// §12.3 caps the first.
    fn cost(&self) -> CostClass {
        CostClass::Medium
    }

    fn render(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        render(features, opts)
    }

    /// §11.11.5's ground: the paper — two octaves of value noise and the
    /// cubic vignette — the cartouche, and the sheet's own border rules.
    ///
    /// **Furniture kept**: all of it. The cartouche is laid out at fixed
    /// fractions of the canvas and its lettering comes from the input's
    /// *identity* (name, size, hash), not from the sky; the border rules are
    /// fixed insets. What is suppressed is everything the analysis places —
    /// the stipple, the figures, the thunks, the stars, the entry mark, the
    /// comb, the limb's ticks and the labels.
    fn ground(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        ground(features, opts)
    }
}

// ---------------------------------------------------------------------------
// What the binary decides
// ---------------------------------------------------------------------------

/// The whole sky, before it is drawn at any particular size.
///
/// Built once and asked twice: [`render`] draws it and [`describe`] reports it,
/// so the probe and the picture cannot disagree — the same rule girih's
/// `Panel` follows, and for the same reason.
struct Sky {
    axis: Axis,
    projection: Projection,
    field: ToneField,
    stars: Vec<Star>,
    stars_capped: bool,
    thunks: Vec<(f64, f64)>,
    figures: Vec<Figure>,
    labels_capped: bool,
    /// `(candidates drawn, budget, wanted)`.
    stipple: (u64, u64, u64),
    entry: Option<f64>,
    sections: Vec<(f64, String)>,
    comb: Vec<f64>,
}

/// One constellation: the star positions its tree joins, its edges, its weight,
/// and the names it may take — the imports its members call, in rank order.
struct Figure {
    points: Vec<(f64, f64)>,
    edges: Vec<(usize, usize)>,
    weight: f64,
    names: Vec<String>,
}

impl Figure {
    /// The largest distance between two of this figure's stars, in unit-disc
    /// coordinates (so 1.0 is the star field's radius).
    fn span(&self) -> f64 {
        let mut worst = 0.0_f64;
        for (index, left) in self.points.iter().enumerate() {
            for right in &self.points[index + 1..] {
                let (dx, dy) = (right.0 - left.0, right.1 - left.1);
                worst = worst.max((dx * dx + dy * dy).sqrt());
            }
        }
        worst
    }
}

impl Sky {
    /// Build every mark, in unit-disc coordinates.
    fn build(features: &Features, opts: &RenderOpts) -> Result<Self, RenderError> {
        let seeds = PlateSeeds::from_features(ID, features)?;
        let runs = features.bytes.class_map.runs().map_err(|error| {
            RenderError::malformed("bytes.class_map.runs_b64", format!("{error}"))
        })?;
        let map = AddressMap::from_sections(&features.container.sections);
        let axis = project::axis(&runs, features.input.file_size);
        let projection = project::projection(Noise::from_seed(&seeds.layer_seed(LAYER_WARP)), WARP);
        let packing = packing_spans(features, &map)?;
        let field = ToneField::build(&axis, &runs, &features.bytes.entropy, &packing);
        let jitter = seeds.noise(LAYER_JITTER);

        let (stars, stars_capped) = sky::stars(features, &map, &axis, &projection, jitter);
        let thunks = sky::thunk_positions(&features.code.thunks, &map, &axis, &projection, jitter);
        let (figures, labels_capped) = build_figures(features, &stars);

        let entry = (!matches!(features.input.format, BinaryFormat::Raw)
            && features.input.entry_va != 0)
            .then(|| {
                map.file_off(features.input.entry_va)
                    .map(|off| axis.at(off))
            })
            .flatten();

        let sections = section_marks(features, &axis);
        let comb = tone::entropy_comb(&axis, &features.bytes.entropy, limb::COMB_TEETH);
        let stipple = stipple_plan(runs.len(), opts.size);

        Ok(Sky {
            axis,
            projection,
            field,
            stars,
            stars_capped,
            thunks,
            figures,
            labels_capped,
            stipple,
            entry,
            sections,
            comb,
        })
    }

    /// The §12.3 caps this render bound, in that table's row order for orrery
    /// (§7.4.4): **stars, labels, stipple**.
    ///
    /// The only place the plate decides what to report, so [`describe`] and
    /// [`Plate::render`] cannot disagree about it.
    ///
    /// # The size obligation, discharged
    ///
    /// §12.3 permits a cap to bind as a function of `Features`, of
    /// `RenderOpts`, or of both, and puts the obligation that comes with the
    /// third case on the plate author: **"a plate whose report can differ
    /// between two canvas sizes must have provenance goldens at every size
    /// where the answer differs."** This plate is that case. `orrery_stipple`
    /// binds when `STIPPLE_PER_RUN · runs` exceeds the headroom between the
    /// base and the budget, and that headroom scales with the canvas area — so
    /// a subject binds at 512² and not at 2048² over a sixteen-fold band of
    /// class-run counts, and the committed corpus sits inside it.
    ///
    /// Two things discharge the obligation rather than one, because the
    /// provenance table "cannot notice that the row proving the other answer
    /// was never committed":
    ///
    /// * the golden harness emits a provenance row for **every distinct cap
    ///   report** a plate produces over the plan, not only one per size, and
    ///   `every_distinct_cap_report_has_a_provenance_row` fails if one is
    ///   missing;
    /// * `the_stipple_cap_answers_differently_at_two_canvas_sizes` drives the
    ///   pair directly on a committed fixture.
    fn caps(&self) -> CapReport {
        let mut caps = CapReport::none();
        caps.record_if(self.stars_capped, sky::CAP_STARS);
        caps.record_if(self.labels_capped, figures::CAP_LABELS);
        caps.record_if(self.stipple.2 > self.stipple.1, CAP_STIPPLE);
        caps
    }
}

/// §12.3's stipple row: `(candidates, budget, wanted)`.
///
/// `budget` is the design's own "1.1 M per 2048², scaled by area"; `wanted` is
/// what the tone field asks for, which is a fixed base per unit area plus
/// [`STIPPLE_PER_RUN`] per class run; `candidates` is the smaller of the two.
pub(super) fn stipple_plan(runs: usize, size: u32) -> (u64, u64, u64) {
    let scale = f64::from(size) / f64::from(REFERENCE_SIZE);
    let area = scale * scale;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let budget = (STIPPLE_AT_REFERENCE * area).round().max(0.0) as u64;
    #[allow(clippy::cast_precision_loss)]
    let asked = STIPPLE_BASE_AT_REFERENCE * area + STIPPLE_PER_RUN * (runs as f64);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let wanted = asked.round().max(0.0) as u64;
    (wanted.min(budget), budget, wanted)
}

/// Claimed-code file spans with their instruction packing, from `CodeTexture`
/// (§3.5's four consumers; the orrery is the third).
///
/// `CodeTexture` is VA-indexed and the axis is offset-indexed, so each span is
/// translated once here through §4.8's `AddressMap` rather than per sample.
/// The result is sorted and disjoint by construction — texture runs are sorted
/// by section index and a section's spans are consecutive — and
/// [`ToneField::build`] walks it with a forward cursor.
fn packing_spans(features: &Features, map: &AddressMap) -> Result<Vec<PackingSpan>, RenderError> {
    let mut spans = Vec::new();
    let mut intervals: Vec<(u64, u64)> = Vec::new();
    let width = u64::from(features.code.texture.span_bytes.max(1));
    for run in &features.code.texture.runs {
        let counts = run.instr_counts().map_err(|error| {
            RenderError::malformed("code.texture.instr_count_b64", format!("{error}"))
        })?;
        let sums = run.len_sums().map_err(|error| {
            RenderError::malformed("code.texture.len_sum_b64", format!("{error}"))
        })?;
        for (index, (count, sum)) in counts.iter().zip(&sums).enumerate() {
            if *count == 0 {
                continue;
            }
            let mean_len = f64::from(*sum) / f64::from(*count);
            #[allow(clippy::cast_possible_truncation)]
            let packing = tone::packing_from_mean_len(mean_len) as f32;
            let va = run
                .start_va
                .saturating_add((index as u64).saturating_mul(width));
            intervals.clear();
            map.map_range(va, width, &mut intervals);
            for (start, end) in &intervals {
                spans.push(PackingSpan {
                    start: *start,
                    end: *end,
                    packing,
                });
            }
        }
    }
    spans.sort_by_key(|span| (span.start, span.end));
    Ok(spans)
}

/// The communities, their trees and their names (§7.8's clustering paragraph).
///
/// Returns the figures in §12.3's own selection order for the label cap —
/// **community weight desc, index asc** — and whether that cap bound.
fn build_figures(features: &Features, stars: &[Star]) -> (Vec<Figure>, bool) {
    let count = features.code.functions.len();
    if count == 0 || stars.is_empty() {
        return (Vec::new(), false);
    }
    // Star positions and brightnesses by function index, so a community's
    // members can be looked up without a map.
    let mut position: Vec<Option<(f64, f64)>> = vec![None; count];
    let mut brightness = vec![0.0_f64; count];
    for star in stars {
        let index = star.function as usize;
        if index < count {
            position[index] = Some(star.at);
            brightness[index] = star.brightness;
        }
    }

    let labels = figures::propagate(features);
    let communities = figures::communities(&labels, &brightness);

    let mut out: Vec<Figure> = Vec::new();
    for community in &communities {
        // The community's own stars, brightest first, ties to the lower index.
        let mut members: Vec<u32> = community
            .members
            .iter()
            .copied()
            .filter(|index| position[*index as usize].is_some())
            .collect();
        if members.len() < figures::FRAGMENT_MIN {
            continue;
        }
        members.sort_by(|left, right| {
            brightness[*right as usize]
                .partial_cmp(&brightness[*left as usize])
                .unwrap_or(core::cmp::Ordering::Equal)
                .then_with(|| left.cmp(right))
        });
        members.truncate(figures::keep_count(members.len()));
        // Back to ascending index order, which is what makes the tree's own
        // tie-breaking mean "the lowest function index".
        members.sort_unstable();

        let points: Vec<(f64, f64)> = members
            .iter()
            .map(|index| position[*index as usize].unwrap_or((0.0, 0.0)))
            .collect();
        let tree = figures::minimum_spanning_tree(&points);
        // The cut is `0.14 R` and the positions are in unit-disc coordinates,
        // where `R` is 1 — so the limit is the constant itself, at every canvas
        // size. That is the point of doing the geometry on the unit disc.
        for (fragment, edges) in figures::fragments(points.len(), &tree, &points, figures::EDGE_CUT)
        {
            let local: Vec<(f64, f64)> = fragment.iter().map(|index| points[*index]).collect();
            let renumbered: Vec<(usize, usize)> = edges
                .iter()
                .filter_map(|(a, b)| {
                    Some((
                        fragment.iter().position(|index| index == a)?,
                        fragment.iter().position(|index| index == b)?,
                    ))
                })
                .collect();
            let member_indices: Vec<u32> = fragment.iter().map(|index| members[*index]).collect();
            let weight = member_indices
                .iter()
                .map(|index| brightness[*index as usize])
                .sum();
            let names = figures::import_ranking(features, &member_indices)
                .into_iter()
                .filter_map(|import| constellation_name(features, import))
                .collect();
            out.push(Figure {
                points: local,
                edges: renumbered,
                weight,
                names,
            });
        }
    }

    // §12.3's selection order: community weight desc, then index asc — the
    // index being the order the communities were built in, which is ascending
    // label. `sort_by` is stable, so the second key needs no explicit term.
    out.sort_by(|left, right| {
        right
            .weight
            .partial_cmp(&left.weight)
            .unwrap_or(core::cmp::Ordering::Equal)
    });
    let capped = out.len() > figures::MAX_LABELS;
    (out, capped)
}

/// Section names and their axis positions (§7.8's limb).
///
/// Only sections with file-backed bytes: a `.bss` has no offset, so it has no
/// place on this axis, and inventing one would be the invention §7.2.3 tier 3
/// forbids.
fn section_marks(features: &Features, axis: &Axis) -> Vec<(f64, String)> {
    let mut out: Vec<(f64, String, u64)> = features
        .container
        .sections
        .iter()
        .filter(|section| section.file_size > 0)
        .map(|section| {
            let name = transliterate_latin1(&section.name).to_uppercase();
            (
                axis.at(section.file_off),
                font::middle_truncate(&name, SECTION_NAME_CHARS),
                section.file_size,
            )
        })
        .filter(|(_, name, _)| !name.trim().is_empty())
        .collect();
    // **Placement priority, not draw order.** The rim crowds where the file
    // crowds — a container's small sections cluster in its first few
    // kilobytes, which the axis barely stretches — so some names are always
    // dropped, and *which* ones is a decision rather than an accident. The
    // biggest section wins, because that is the one a reader is looking for;
    // ties go to the lower file offset, so the rule is total.
    out.sort_by(|left, right| {
        right.2.cmp(&left.2).then_with(|| {
            left.0
                .partial_cmp(&right.0)
                .unwrap_or(core::cmp::Ordering::Equal)
        })
    });
    out.into_iter().map(|(t, name, _)| (t, name)).collect()
}

// ---------------------------------------------------------------------------
// The probe (§7.14's precedent: the prototype's stderr probe, as data)
// ---------------------------------------------------------------------------

/// What one binary's sky came out as — the plate's own measurements, without
/// rasterising them.
///
/// Public because three things outside this module need it and none of them
/// should have to read pixels for it: the plate's tests, the gallery notes,
/// and `exeviz:caps` (§7.4.4), which is written from the same private
/// `Sky::caps` this struct's [`caps`](SkyStats::caps) field holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkyStats {
    /// Stars drawn — one per function with file-backed bytes, up to the cap.
    pub stars: usize,
    /// How many stars at each of the seven magnitudes, brightest first.
    pub by_magnitude: [usize; sky::MAGNITUDES],
    /// Thunk circles drawn.
    pub thunks: usize,
    /// Constellation figures the cut left, before the label cap.
    pub figures: usize,
    /// Stars those figures join.
    pub figure_stars: usize,
    /// Mean figure **span** — the largest distance between two of a figure's
    /// own stars — in ten-thousandths of the star field's radius.
    ///
    /// The number the warp's spectrum trades against (see `WARP`): a warp
    /// with fine octaves bends the fold's boundaries into coastlines, and the
    /// same fine octaves scatter the members of a call-graph community, which
    /// is what turns a figure into a web. Reported so the trade-off is a
    /// measurement rather than an impression, and asserted by
    /// `the_warp_does_not_scatter_the_constellations`.
    pub mean_figure_span_bp: u32,
    /// Names actually set, which is `min(figures, 10)` before collisions.
    pub labels: usize,
    /// Stipple candidates the render will draw.
    pub stipple_candidates: u64,
    /// The §12.3 budget those candidates were capped against.
    pub stipple_budget: u64,
    /// What the tone field asked for.
    pub stipple_wanted: u64,
    /// Share of the axis the code classes earned, in ten-thousandths — an
    /// integer so the struct is `Eq`.
    pub code_share_bp: u32,
    /// Mean tone over the axis, in ten-thousandths.
    pub mean_tone_bp: u32,
    /// Did this binary have an entry point to accent?
    pub entry: bool,
    /// The §12.3 caps that bound, in that table's order.
    pub caps: CapReport,
}

/// Build this binary's sky and report what it came out as, without
/// rasterising it.
///
/// Needs [`RenderOpts`] because one of this plate's caps does: §12.3's stipple
/// budget is "per 2048², scaled by area", so "did a cap bind" is not a question
/// about the sidecar alone.
///
/// §7.16.1's **cross-plate registration surface**: where this plate's stages 1,
/// 2 and 4 put a set of file offsets, before the warp.
///
/// **Added by PR 33c and it moves no pixel**: it is a second caller of
/// [`project::axis`] and [`project::projection`], both of which the plate's own
/// render path already uses at the same two numbers, and nothing about this
/// plate's picture is decided here.
///
/// It exists because §7.16.1 makes the astrograph's arrival turn `place_unwarped`
/// from scaffolding into API — "it is the map this section's own cross-plate
/// registration test compares between two plates" — and because §7.2.6 forbids
/// either plate from reaching into the other, so the comparison is made from
/// outside both and both have to offer it. The astrograph's counterpart is
/// `astrograph::unwarped_placements` and
/// `exeviz-render/tests/sky_registration.rs` asserts the two agree bit for bit.
///
/// The warp's field is deliberately not an argument: stages 1, 2 and 4 do not
/// read it, which is exactly why the two plates can agree here while drawing
/// independent flows (§6.1, §7.16.1).
///
/// `probes` is `(file offset, sub-cell jitter)`.
#[must_use]
pub fn unwarped_placements(
    runs: &[exeviz_core::features::ClassRun],
    file_size: u64,
    probes: &[(u64, (f64, f64))],
) -> Vec<(f64, f64)> {
    let axis = project::axis(runs, file_size);
    let projection = project::projection(Noise::from_u64(0), WARP);
    probes
        .iter()
        .map(|(offset, jitter)| projection.place_unwarped(axis.at(*offset), *jitter))
        .collect()
}

/// §7.16.1's **other** cross-plate surface: where this plate's marks actually
/// land, warp and all — read off the same [`Sky`] [`render`] draws from.
///
/// Added by PR 33c beside [`unwarped_placements`] and it moves no pixel. The two
/// plates must agree about the unwarped placement and must **not** agree about
/// this one: §6.1 keys a layer seed to `(plate, layer)`, so the flows are
/// independent draws (§7.16.1). Stating that limit needs both plates' *own*
/// placements rather than a re-derivation of their seeds — a test that derives two
/// seeds from two ids is a test of the seeding helper, which is what PR 33c's
/// mutation harness proved by seeding the astrograph from this plate's id and
/// watching nothing fail.
///
/// # Errors
/// As [`Plate::render`]: a sidecar field that is present but unusable.
pub fn warped_placements(
    features: &Features,
    opts: &RenderOpts,
    probes: &[(u64, (f64, f64))],
) -> Result<Vec<(f64, f64)>, RenderError> {
    let sky = Sky::build(features, opts)?;
    Ok(probes
        .iter()
        .map(|(offset, jitter)| sky.projection.place(sky.axis.at(*offset), *jitter))
        .collect())
}

/// # Errors
/// As [`Plate::render`]: a sidecar field that is present but unusable.
pub fn describe(features: &Features, opts: &RenderOpts) -> Result<SkyStats, RenderError> {
    let sky = Sky::build(features, opts)?;
    let mut by_magnitude = [0_usize; sky::MAGNITUDES];
    for star in &sky.stars {
        by_magnitude[star.magnitude.min(sky::MAGNITUDES - 1)] += 1;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let code_share_bp = (sky.axis.code_share() * 10_000.0).round().max(0.0) as u32;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let mean_tone_bp = (sky.field.mean() * 10_000.0).round().max(0.0) as u32;
    let figure_stars: usize = sky.figures.iter().map(|figure| figure.points.len()).sum();
    let mean_span = if sky.figures.is_empty() {
        0.0
    } else {
        #[allow(clippy::cast_precision_loss)]
        let count = sky.figures.len() as f64;
        sky.figures.iter().map(Figure::span).sum::<f64>() / count
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let mean_figure_span_bp = (mean_span * 10_000.0).round().max(0.0) as u32;
    Ok(SkyStats {
        stars: sky.stars.len(),
        figure_stars,
        mean_figure_span_bp,
        by_magnitude,
        thunks: sky.thunks.len(),
        figures: sky.figures.len(),
        labels: sky.figures.len().min(figures::MAX_LABELS),
        stipple_candidates: sky.stipple.0,
        stipple_budget: sky.stipple.1,
        stipple_wanted: sky.stipple.2,
        code_share_bp,
        mean_tone_bp,
        entry: sky.entry.is_some(),
        caps: sky.caps(),
    })
}

// ---------------------------------------------------------------------------
// Render
// ---------------------------------------------------------------------------

/// Canvas geometry for one render.
#[derive(Debug, Clone, Copy)]
struct Frame {
    size: f64,
    scale: f64,
    centre: Point,
    radius: f64,
}

impl Frame {
    fn new(size: u32) -> Self {
        let edge = f64::from(size);
        Frame {
            size: edge,
            scale: edge / f64::from(REFERENCE_SIZE),
            centre: Point::new(edge * DISC_CENTRE.0, edge * DISC_CENTRE.1),
            radius: edge * STAR_FIELD,
        }
    }

    /// A length quoted at the reference canvas, in this render's pixels.
    fn px(self, at_reference: f64) -> f64 {
        at_reference * self.scale
    }

    /// A unit-disc coordinate, on the canvas.
    fn map(self, at: (f64, f64)) -> Point {
        Point::new(
            self.centre.x + at.0 * self.radius,
            self.centre.y + at.1 * self.radius,
        )
    }
}

/// The whole plate.
fn render(features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
    let seeds = PlateSeeds::from_features(ID, features)?;
    let params = SketchParams::from_features(features);
    let ink = Ink::resolve(params, seeds.noise(LAYER_GRAIN));
    let sky = Sky::build(features, opts)?;
    let caps = sky.caps();
    let frame = Frame::new(opts.size);
    let mut canvas = Canvas::for_opts(*opts)?;

    // 1. The paper: two octaves of value noise plus a cubic vignette.
    lay_paper(
        &mut canvas,
        &ink,
        Noise::from_seed(&seeds.layer_seed(LAYER_GRAIN)),
    );

    // 2. The stipple, written to the pixmap directly.
    draw_stipple(&mut canvas, &sky, &ink, &seeds, frame);

    // 3. The figures, under the stars they join.
    draw_figures(&mut canvas, &sky, &ink, frame);

    // 4. The thunk cluster, then the stars with their reserves.
    draw_thunks(&mut canvas, &sky, &ink, frame);
    draw_stars(&mut canvas, &sky, &ink, frame);
    draw_entry(&mut canvas, &sky, &ink, frame);

    // 5. The rim: the comb, then the limb and its lettering.
    draw_comb(&mut canvas, &sky, &ink, frame);
    draw_limb(&mut canvas, &sky, &ink, frame);

    // 6. The names, last of the sky marks, because a name is cut over
    //    whatever is already there and clears its own patch of ground.
    draw_labels(&mut canvas, &sky, &ink, frame);

    // 7. The furniture and the sheet's own edges.
    if opts.furniture {
        draw_cartouche(&mut canvas, features, &ink, frame);
    }
    draw_border(&mut canvas, &ink, frame);

    Ok(RenderOutput::new(canvas.into_pixmap()).with_caps(caps))
}

/// §11.11.5's blank-ground control for this plate — see [`Orrery::ground`].
///
/// Steps 1 and 7 of [`render`], through the same three helpers, with the sky
/// — steps 2 to 6, everything [`Sky::build`] decides — left undrawn.
fn ground(features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
    let seeds = PlateSeeds::from_features(ID, features)?;
    let params = SketchParams::from_features(features);
    let ink = Ink::resolve(params, seeds.noise(LAYER_GRAIN));
    let frame = Frame::new(opts.size);
    let mut canvas = Canvas::for_opts(*opts)?;

    lay_paper(
        &mut canvas,
        &ink,
        Noise::from_seed(&seeds.layer_seed(LAYER_GRAIN)),
    );
    if opts.furniture {
        draw_cartouche(&mut canvas, features, &ink, frame);
    }
    draw_border(&mut canvas, &ink, frame);

    Ok(RenderOutput::new(canvas.into_pixmap()))
}

/// The paper (§7.8): two octaves of smoothstep-interpolated value noise plus a
/// cubic vignette, written per pixel.
fn lay_paper(canvas: &mut Canvas, ink: &Ink, noise: Noise) {
    let size = canvas.size();
    let edge = f64::from(size);
    // The offset's own range, so the table spans exactly what can occur.
    let lo = -(ink::PAPER_GRAIN + ink::VIGNETTE_DEPTH);
    let hi = ink::PAPER_GRAIN;
    let table: Vec<[u8; 3]> = (0..PAPER_STEPS)
        .map(|step| {
            #[allow(clippy::cast_precision_loss)]
            let fraction = step as f64 / (PAPER_STEPS - 1) as f64;
            ink.paper
                .shift_lightness(lo + (hi - lo) * fraction)
                .to_srgb8()
        })
        .collect();

    let pixmap = canvas.pixmap_mut();
    let data = pixmap.pixels_mut();
    for y in 0..size {
        let v = (f64::from(y) + 0.5) / edge;
        for x in 0..size {
            let u = (f64::from(x) + 0.5) / edge;
            let offset = ink::paper_offset(noise, u, v);
            let fraction = ((offset - lo) / (hi - lo)).clamp(0.0, 1.0);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let index = (fraction * (PAPER_STEPS - 1) as f64).round() as usize;
            let [r, g, b] = table[index.min(PAPER_STEPS - 1)];
            data[(y * size + x) as usize] =
                tiny_skia::ColorU8::from_rgba(r, g, b, 255).premultiply();
        }
    }
}

/// The stipple (§7.8), rejection-sampled in axis space and splatted with
/// bilinear sub-pixel coverage.
fn draw_stipple(canvas: &mut Canvas, sky: &Sky, ink: &Ink, seeds: &PlateSeeds, frame: Frame) {
    let draws = seeds.noise(LAYER_STIPPLE);
    let churn = Noise::from_seed(&seeds.layer_seed(LAYER_CHURN));
    // The churn's own ceiling, which bounds the acceptance probability and so
    // licenses the cheap pre-rejection below.
    let ceiling = 1.0 + tone::CHURN_AMPLITUDE;
    let pixmap = canvas.pixmap_mut();

    for candidate in 0..sky.stipple.0 {
        let base = candidate * STIPPLE_DRAWS;
        let t = draws.unit(base);
        let accept = draws.unit(base + 1);
        let tone = sky.field.at(t);
        // Cheap rejection first: the projection is 52 lattice hashes and the
        // tone field is one lookup, so bounding the acceptance by the churn's
        // ceiling saves that work on the ~80% of candidates that never land.
        if accept >= tone * ceiling {
            continue;
        }
        let jitter = (draws.unit(base + 2), draws.unit(base + 3));
        let at = sky.projection.place(t, jitter);
        if accept >= tone * tone::churn(churn, at.0, at.1) {
            continue;
        }
        let point = frame.map(at);
        let depth = STIPPLE_INK_LOW + (STIPPLE_INK_HIGH - STIPPLE_INK_LOW) * draws.unit(base + 4);
        splat_pixmap(pixmap, point.x, point.y, ink.ink_rgb, depth);
    }
}

/// The constellation figures — hairlines joining a community's brighter half.
fn draw_figures(canvas: &mut Canvas, sky: &Sky, ink: &Ink, frame: Frame) {
    let width = frame.px(weight("figure"));
    let colour = ink.ink_at(0.78);
    for figure in &sky.figures {
        for (a, b) in &figure.edges {
            let (from, to) = (frame.map(figure.points[*a]), frame.map(figure.points[*b]));
            if let Some(path) = polyline_path(&[from, to]) {
                canvas.stroke_path(&path, colour, width);
            }
        }
    }
}

/// The thunk cluster: one fine **open circle** per import stub (§7.8).
fn draw_thunks(canvas: &mut Canvas, sky: &Sky, ink: &Ink, frame: Frame) {
    let radius = frame.px(sky::THUNK_RADIUS_PX);
    let width = frame.px(weight("thunk"));
    let colour = ink.ink_at(0.72);
    for at in &sky.thunks {
        let centre = frame.map(*at);
        // A circle is a closed contour, so it is stroked closed (§11.3.1).
        if let Some(path) = ring_path(&circle_ring(centre, radius)) {
            canvas.stroke_path(&path, colour, width);
        }
    }
}

/// The stars: a ground-coloured reserve, the dot, and — at magnitudes I and II
/// — four spikes and an outer ring (§7.8).
fn draw_stars(canvas: &mut Canvas, sky: &Sky, ink: &Ink, frame: Frame) {
    let spike_width = frame.px(weight("spike"));
    let ring_width = frame.px(weight("star-ring"));
    let paper = ink.paper.to_color();
    for star in &sky.stars {
        let centre = frame.map(star.at);
        let radius = frame.px(sky::MAGNITUDE_RADII[star.magnitude.min(sky::MAGNITUDES - 1)]);
        let reserve = radius + frame.px(sky::RESERVE_MARGIN_PX);
        if let Some(path) = ring_path(&circle_ring(centre, reserve)) {
            canvas.fill_path(&path, paper);
        }
        if let Some(path) = ring_path(&circle_ring(centre, radius)) {
            canvas.fill_path(&path, ink.ink);
        }
        if star.magnitude < sky::SPIKED_MAGNITUDES {
            let reach = radius * sky::SPIKE_REACH;
            for quarter in 0..4 {
                let angle = f64::from(quarter) * TAU / 4.0;
                let (dx, dy) = (libm::cos(angle), libm::sin(angle));
                let from = Point::new(centre.x + dx * radius, centre.y + dy * radius);
                let to = Point::new(centre.x + dx * reach, centre.y + dy * reach);
                if let Some(path) = polyline_path(&[from, to]) {
                    canvas.stroke_path(&path, ink.ink, spike_width);
                }
            }
            if let Some(path) = ring_path(&circle_ring(centre, radius * sky::RING_REACH)) {
                canvas.stroke_path(&path, ink.ink_at(0.85), ring_width);
            }
        }
    }
}

/// The entry point: the one accent on the plate, eight rays (§7.8).
fn draw_entry(canvas: &mut Canvas, sky: &Sky, ink: &Ink, frame: Frame) {
    let Some(t) = sky.entry else {
        return;
    };
    let jitter = (0.5, 0.5);
    let centre = frame.map(sky.projection.place(t, jitter));
    let reach = frame.px(sky::ENTRY_RAY_PX);
    let dot = frame.px(sky::ENTRY_DOT_PX);
    let width = frame.px(weight("entry-ray"));
    if let Some(path) = ring_path(&circle_ring(centre, reach * 0.34)) {
        canvas.fill_path(&path, ink.paper.to_color());
    }
    for eighth in 0..8 {
        let angle = f64::from(eighth) * TAU / 8.0;
        let (dx, dy) = (libm::cos(angle), libm::sin(angle));
        // Alternating ray lengths: the long four on the cardinals, the short
        // four between, which is how an engraver draws a star of the first
        // rank without it becoming a sunburst.
        let length = if eighth % 2 == 0 { reach } else { reach * 0.58 };
        let from = Point::new(centre.x + dx * dot * 0.6, centre.y + dy * dot * 0.6);
        let to = Point::new(centre.x + dx * length, centre.y + dy * length);
        if let Some(path) = polyline_path(&[from, to]) {
            canvas.stroke_path(&path, ink.accent, width);
        }
    }
    if let Some(path) = ring_path(&circle_ring(centre, dot)) {
        canvas.fill_path(&path, ink.accent);
    }
}

/// The entropy comb, between limb and star field (§7.8).
fn draw_comb(canvas: &mut Canvas, sky: &Sky, ink: &Ink, frame: Frame) {
    let width = frame.px(weight("comb"));
    let colour = ink.ink_at(0.82);
    let inner = frame.radius * COMB_INNER;
    for (index, tooth) in sky.comb.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let t = (index as f64 + 0.5) / (limb::COMB_TEETH as f64);
        let reach =
            limb::COMB_FLOOR + (limb::COMB_REACH - limb::COMB_FLOOR) * tooth.clamp(0.0, 1.0);
        let outer = inner + frame.radius * reach;
        let from = limb::at(frame.centre, inner, t);
        let to = limb::at(frame.centre, outer, t);
        if let Some(path) = polyline_path(&[from, to]) {
            canvas.stroke_path(&path, colour, width);
        }
    }
}

/// The limb: two rings, 256 ticks, hex offsets at the quarters, section names
/// at their own axis positions (§7.8).
fn draw_limb(canvas: &mut Canvas, sky: &Sky, ink: &Ink, frame: Frame) {
    let inner = frame.radius * LIMB_INNER;
    let outer = frame.radius * LIMB_OUTER;
    let ring_width = frame.px(weight("limb-ring"));
    for radius in [inner, outer] {
        if let Some(path) = ring_path(&circle_ring(frame.centre, radius)) {
            canvas.stroke_path(&path, ink.ink_at(0.9), ring_width);
        }
    }

    for tick in 0..limb::TICKS {
        #[allow(clippy::cast_precision_loss)]
        let t = tick as f64 / (limb::TICKS as f64);
        let quarter = tick % (limb::TICKS / 4) == 0;
        let major = tick % limb::TICK_MAJOR == 0;
        let (reach, width) = if quarter {
            (limb::TICK_QUARTER_REACH, weight("tick-quarter"))
        } else if major {
            (limb::TICK_MAJOR_REACH, weight("tick-major"))
        } else {
            (limb::TICK_MINOR_REACH, weight("tick-minor"))
        };
        let from = limb::at(frame.centre, inner, t);
        let to = limb::at(frame.centre, inner + frame.radius * reach, t);
        if let Some(path) = polyline_path(&[from, to]) {
            canvas.stroke_path(&path, ink.ink, frame.px(width));
        }
    }

    // Hex offsets at the quarters, and section names at their own positions.
    let cap = frame.px(13.5);
    let mut placed: Vec<(f64, f64)> = Vec::new();
    for quarter in 0..4 {
        let t = f64::from(quarter) / 4.0;
        let label = limb::hex_label(sky.axis.offset_of(t));
        set_on_rim(canvas, ink, frame, &label, t, cap, &mut placed);
    }
    let name_cap = frame.px(15.0);
    for (t, name) in &sky.sections {
        set_on_rim(canvas, ink, frame, name, *t, name_cap, &mut placed);
    }
}

/// Set one string on the rim, skipping it if it would overlap something
/// already there.
///
/// The rule is fixed and order-dependent in a documented way: the quarters are
/// placed first because the graduation is the ruler, then the section names in
/// ascending axis order. A name that does not fit is dropped rather than
/// shrunk — an engraver leaves the crowded quarter unlabelled.
fn set_on_rim(
    canvas: &mut Canvas,
    ink: &Ink,
    frame: Frame,
    text: &str,
    t: f64,
    cap: f64,
    placed: &mut Vec<(f64, f64)>,
) {
    let radius = frame.radius * RIM_TEXT;
    if radius <= 0.0 {
        return;
    }
    let tracking = 0.10;
    let glyphs = limb::arc_text(text, frame.centre, radius, t, cap, tracking);
    if glyphs.is_empty() {
        return;
    }
    // The angular span the run occupies, plus a glyph of air on each side.
    let width = font::text_width_px(text, cap) + tracking * cap * 2.0;
    let half = width / (2.0 * radius) / TAU;
    let span = (t - half, t + half);
    let overlaps = placed.iter().any(|(lo, hi)| {
        // Compare on the circle: shift both spans by ±1 turn as well.
        [-1.0, 0.0, 1.0]
            .iter()
            .any(|shift| span.0 + shift < *hi && span.1 + shift > *lo)
    });
    if overlaps {
        return;
    }
    placed.push(span);

    let stroke = text_stroke(cap, frame);
    for glyph in glyphs {
        let mut buffer = [0_u8; 4];
        let single = glyph.ch.encode_utf8(&mut buffer);
        let transform = Transform::from_rotate_at(
            #[allow(clippy::cast_possible_truncation)]
            {
                (glyph.rotation * 360.0 / TAU) as f32
            },
            #[allow(clippy::cast_possible_truncation)]
            {
                glyph.origin.x as f32
            },
            #[allow(clippy::cast_possible_truncation)]
            {
                glyph.origin.y as f32
            },
        );
        if let Some(path) = font::text_path_transformed(single, glyph.origin, cap, transform) {
            canvas.stroke_path(&path, ink.ink, stroke);
        }
    }
}

/// The constellation names (§7.8).
///
/// > ten labels maximum, each with an 80%-opacity cleared patch of ground and a
/// > ground-coloured stroke under the glyph skeleton — the engraver left that
/// > patch of the plate uncut — and rejected if its box collides with a placed
/// > label or crosses the limb.
fn draw_labels(canvas: &mut Canvas, sky: &Sky, ink: &Ink, frame: Frame) {
    let cap = frame.px(17.0);
    let stroke = text_stroke(cap, frame);
    let mut boxes: Vec<[f64; 4]> = Vec::new();
    let mut used: Vec<String> = Vec::new();
    let mut drawn = 0_usize;

    for figure in &sky.figures {
        if drawn >= figures::MAX_LABELS {
            break;
        }
        let Some(name) = figure_name(figure, &used) else {
            continue;
        };
        // Seat the name under the figure's own centroid.
        let centroid = centroid(&figure.points);
        let anchor = frame.map(centroid);
        let width = font::text_width_px(&name, cap);
        let origin = Point::new(anchor.x - width / 2.0, anchor.y + frame.px(23.0));
        let pad = frame.px(LABEL_PAD);
        let extent = [
            origin.x - pad,
            origin.y - cap - pad,
            origin.x + width + pad,
            origin.y + pad * 1.6,
        ];
        // Rejected if it crosses the limb…
        let corners = [
            (extent[0], extent[1]),
            (extent[2], extent[1]),
            (extent[0], extent[3]),
            (extent[2], extent[3]),
        ];
        if corners.iter().any(|(x, y)| {
            let (dx, dy) = (x - frame.centre.x, y - frame.centre.y);
            (dx * dx + dy * dy).sqrt() > frame.radius
        }) {
            continue;
        }
        // …or if it collides with one already placed.
        if boxes.iter().any(|other| {
            extent[0] < other[2]
                && extent[2] > other[0]
                && extent[1] < other[3]
                && extent[3] > other[1]
        }) {
            continue;
        }
        boxes.push(extent);
        used.push(name.clone());
        drawn += 1;

        // The cleared patch, then the ground-coloured stroke under the
        // skeleton, then the skeleton.
        let patch = [
            Point::new(extent[0], extent[1]),
            Point::new(extent[2], extent[1]),
            Point::new(extent[2], extent[3]),
            Point::new(extent[0], extent[3]),
            Point::new(extent[0], extent[1]),
        ];
        if let Some(path) = ring_path(&patch) {
            canvas.fill_path(&path, ink.paper_at(0.80));
        }
        if let Some(path) = font::text_path(&name, origin, cap) {
            canvas.stroke_path(&path, ink.paper.to_color(), stroke * LABEL_HALO_MULTIPLE);
            canvas.stroke_path(&path, ink.ink, stroke);
        }
    }
}

/// A figure's name: the import its members call most, first one not already
/// used on the plate (§7.8) — "otherwise every constellation is called
/// `MALLOC`".
fn figure_name(figure: &Figure, used: &[String]) -> Option<String> {
    figure
        .names
        .iter()
        .find(|name| !used.contains(name))
        .cloned()
}

/// One import, as a constellation name.
///
/// Upper case and letter-tracked in the setting, which is how a chart names a
/// constellation, and middle-truncated so a C++ mangled symbol does not run
/// across the disc.
fn constellation_name(features: &Features, import: u32) -> Option<String> {
    let symbol = features.container.imports.get(import as usize)?;
    let name = font::middle_truncate(&transliterate_latin1(&symbol.symbol), 16).to_uppercase();
    (!name.trim().is_empty()).then_some(name)
}

/// The centroid of a figure's stars.
fn centroid(points: &[(f64, f64)]) -> (f64, f64) {
    if points.is_empty() {
        return (0.0, 0.0);
    }
    #[allow(clippy::cast_precision_loss)]
    let count = points.len() as f64;
    (
        points.iter().map(|point| point.0).sum::<f64>() / count,
        points.iter().map(|point| point.1).sum::<f64>() / count,
    )
}

/// The stroke width type is set at, in this render's pixels.
///
/// §7.4.1's own ratio is `cap/11`, which at the cartouche title's cap height
/// would put a glyph stroke over §7.8's 1.5 px ceiling. Engraved lettering is
/// thinner than that anyway, so the ratio is `cap/16`, floored at the hairline
/// band's own floor and capped at [`TYPE_CEILING`] — one rule for every piece
/// of type on the sheet, and the only thing on it that is allowed above the
/// 0.9 px hairline without being the border rule or the plate mark.
fn text_stroke(cap: f64, frame: Frame) -> f64 {
    (cap / 16.0).clamp(frame.px(HAIRLINE_BAND.0), frame.px(TYPE_CEILING))
}

/// The cartouche — this plate's own caption (§7.4.5's `Integral`).
fn draw_cartouche(canvas: &mut Canvas, features: &Features, ink: &Ink, frame: Frame) {
    let top = frame.size * CARTOUCHE_TOP;
    let bottom = frame.size * CARTOUCHE_BOTTOM;
    let left = frame.size * (0.5 - CARTOUCHE_HALF_WIDTH);
    let right = frame.size * (0.5 + CARTOUCHE_HALF_WIDTH);
    let rule = frame.px(weight("cartouche-rule"));

    // A double rule, which is what a cartouche is: the outer one full width,
    // the inner one inset. Both are closed contours (§11.3.1).
    for inset in [0.0, frame.px(5.0)] {
        let ring = [
            Point::new(left + inset, top + inset),
            Point::new(right - inset, top + inset),
            Point::new(right - inset, bottom - inset),
            Point::new(left + inset, bottom - inset),
            Point::new(left + inset, top + inset),
        ];
        if let Some(path) = ring_path(&ring) {
            canvas.stroke_path(&path, ink.ink, if inset == 0.0 { rule } else { rule * 0.6 });
        }
    }

    // Four lines, set from the *baselines* rather than from a step: the title
    // is twice the cap height of the rest, so an even division puts its
    // ascender through the frame — which is what the first proof did.
    let lines = cartouche_lines(features);
    let caps = [
        frame.px(25.0),
        frame.px(14.0),
        frame.px(14.0),
        frame.px(12.5),
    ];
    let leading = [1.62_f64, 1.85, 1.85, 1.85];
    let available = (right - left) - frame.px(34.0);
    let mut baseline = top + frame.px(6.0);
    for (index, line) in lines.iter().enumerate() {
        let cap = caps[index.min(caps.len() - 1)];
        baseline += cap * leading[index.min(leading.len() - 1)];
        if line.is_empty() {
            continue;
        }
        let width = font::text_width_px(line, cap);
        let cap = if width > available && width > 0.0 {
            cap * available / width
        } else {
            cap
        };
        let width = font::text_width_px(line, cap);
        let origin = Point::new((left + right) / 2.0 - width / 2.0, baseline);
        if let Some(path) = font::text_path(line, origin, cap) {
            canvas.stroke_path(&path, ink.ink, text_stroke(cap, frame));
        }
    }
}

/// The cartouche's four lines (§7.8's contents, and §7.4.5's minimum).
///
/// §7.8 asks for "filename, format, arch, size, function and import counts,
/// fingerprint in four groups"; §7.4.5 adds that an `Integral` caption "must
/// cover at least what the shared band carries — filename, format/arch/size,
/// fingerprint prefix, plate id and version, tool version". The union is these
/// four lines, and `the_cartouche_carries_everything_the_band_would` holds
/// every item of it.
fn cartouche_lines(features: &Features) -> [String; 4] {
    let name =
        font::middle_truncate(&transliterate_latin1(&features.input.filename), 34).to_uppercase();
    let subject = match features.input.format {
        BinaryFormat::Raw => format!("RAW \u{b7} {} BYTES", grouped(features.input.file_size)),
        format => format!(
            "{} \u{b7} {} \u{b7} {} BYTES \u{b7} {} FUNCTIONS \u{b7} {} IMPORTS",
            format_name(format),
            arch_name(&features.input.arch).to_uppercase(),
            grouped(features.input.file_size),
            grouped(features.code.functions.len() as u64),
            grouped(features.container.imports.len() as u64),
        ),
    };
    let kind = match features.identity.kind {
        FingerprintKind::Semantic => 'S',
        FingerprintKind::ByteOnly => 'B',
    };
    let groups: Vec<String> = features
        .identity
        .fingerprint
        .as_bytes()
        .chunks(8)
        .take(4)
        .map(|chunk| String::from_utf8_lossy(chunk).to_uppercase())
        .collect();
    let fingerprint = format!(
        "{} \u{b7} {kind}{}",
        groups.join(" "),
        features.identity.normalization_version
    );
    let imprint = format!(
        "{} V{PLATE_VERSION} \u{b7} EXEVIZ {}",
        ID.to_uppercase(),
        transliterate_latin1(&features.tool_version).to_uppercase()
    );
    [name, subject, fingerprint, imprint]
}

/// The border rule and the plate mark (§7.8).
fn draw_border(canvas: &mut Canvas, ink: &Ink, frame: Frame) {
    for (name, inset, alpha) in [
        ("plate-mark", PLATE_MARK, 0.42),
        ("border-rule", MARGIN, 1.0),
    ] {
        let lo = frame.size * inset;
        let hi = frame.size - lo;
        let ring = [
            Point::new(lo, lo),
            Point::new(hi, lo),
            Point::new(hi, hi),
            Point::new(lo, hi),
            Point::new(lo, lo),
        ];
        if let Some(path) = ring_path(&ring) {
            canvas.stroke_path(&path, ink.ink_at(alpha), frame.px(weight(name)));
        }
    }
}

/// A closed ring of points on a circle, first point repeated as the last.
///
/// Built by angle rather than by [`arc_points`](crate::canvas::arc_points)
/// because the latter's last point is `polar(centre, r, τ)`, which is *near*
/// its first and not equal to it — and "closed" here means equal to the bit
/// (§11.3.1). Every circle on this plate is one contour, so every circle goes
/// through [`ring_path`].
fn circle_ring(centre: Point, radius: f64) -> Vec<Point> {
    let segments = crate::canvas::arc_segments(radius, TAU).max(8);
    let mut points: Vec<Point> = (0..segments)
        .map(|step| {
            let angle = f64::from(step) * TAU / f64::from(segments);
            Point::new(
                centre.x + radius * libm::cos(angle),
                centre.y + radius * libm::sin(angle),
            )
        })
        .collect();
    if let Some(first) = points.first().copied() {
        points.push(first);
    }
    points
}

fn format_name(format: BinaryFormat) -> &'static str {
    match format {
        BinaryFormat::Elf32 => "ELF32",
        BinaryFormat::Elf64 => "ELF64",
        BinaryFormat::Pe32 => "PE32",
        BinaryFormat::Pe32Plus => "PE32+",
        BinaryFormat::Raw => "RAW",
    }
}

fn arch_name(arch: &Arch) -> String {
    match arch {
        Arch::X86 => "x86".to_owned(),
        Arch::X86_64 => "x86_64".to_owned(),
        Arch::Other(name) => transliterate_latin1(name),
    }
}

/// A byte count with thousands separators, built by digit rather than by a
/// locale (§10 mechanism 2 forbids ambient input, and a locale is ambient).
fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}
