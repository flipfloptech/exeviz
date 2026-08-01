//! Plate — **girih** (design §7.14), `PLATE_VERSION` **1**.
//!
//! > A shrine door: quasiperiodic tiling, woven strapwork, gilded rosettes,
//! > every line meeting exactly.
//!
//! `Tier::Bytes`, `FurnitureMode::Integral`, `CostClass::Medium`.
//!
//! # The construction, in order
//!
//! 1. **The tiling** (`tiling`) — a de Bruijn multigrid of `m` line families
//!    dualised to a rhombic tiling whose corners are *integer vectors*, so two
//!    tiles sharing a corner compute bit-identical coordinates and the tiling
//!    does not merely nearly close. Near-concurrent grid lines merge into
//!    regular `2q`-gons, which is where the great rosettes come from.
//! 2. **The strapwork** (`strap`) — polygons-in-contact by Hankin's rule at a
//!    contact angle taken from the opcode mixture, planarised inside each tile,
//!    with a weave that alternates *by proof* rather than by a repair pass.
//! 3. **The compartments** — the strap network's own faces, coloured by shape:
//!    rhombus interiors by rhombus type, stars by how many points they have.
//! 4. **The rosettes** — the largest merged polygons and stars are gilded, as
//!    many of them as the call graph has heavily-called centres, ranked against
//!    weighted in-degree.
//! 5. **The border** (`border`) — four interlace runs and a woven octagram at
//!    each corner, with the bottom run given over to the inscription band when
//!    furniture is on.
//!
//! # What this plate takes from the prototype, and what §7.14 changed
//!
//! The geometry is the prototype's, including the two bugs it found and fixed
//! (mis-based zonogons and implicit strap crossings — `tiling` and `strap`
//! document both). Five things are **not** the prototype's, and every one of
//! them is §7.14:
//!
//! | | prototype | shipped (§7.14) |
//! |---|---|---|
//! | symmetry order `m` | `fingerprint[16]` blended with fan-out | **`4 + (lane₂ mod 3)`** — an identity draw, labelled as one |
//! | grid offsets `γ_j` | `sketch[j mod 8]`, folded `(lane mod 100_003)/100_003` | **lanes 4–7, mixed with `j` through `splitmix64`** |
//! | `Σγ` | pinned to an integer to force exact concurrency | **not pinned**; the merge tolerance does the work |
//! | palette | lane 0 blended with `fingerprint[2]` | **lane 0 alone** |
//! | palette values | raw sRGB bytes | **Oklch through the shared machinery** (§7.2.5) |
//!
//! The first two are on the design's Unvalidated list with this PR named, and
//! the reasoning behind both is the same: **a MinHash lane survives a rebuild
//! and a fingerprint byte does not.** `fingerprint[16]` avalanches on a
//! one-instruction edit, so two builds of the same program would get unrelated
//! symmetry orders and the panel's family resemblance — the property §5 exists
//! to provide — would be destroyed at the plate's most structural parameter.
//! Lane 2 survives an f-fraction code change with probability ≈ 1 − 2f (§5.5).
//!
//! The prototype's stderr probe is gone; [`describe`] returns the same tallies
//! as data, which is what the tests and the gallery notes read.
//!
//! # Bandwidth (§7.2.4): thin, and the `description()` says so
//!
//! Eight scalars plus four to six grid offsets carry the whole panel. The class
//! map and the section table barely reach it — colouring tiles by the semantic
//! class of the address region they stand for was tried and makes confetti,
//! because a tile panel that changes colour by position stops being a tile
//! panel — so the byte data arrives only through the entropy → merge-tolerance
//! path, and the call graph only through the rosette count. This is a
//! defensible aesthetic call and a real reduction, and both halves of that
//! sentence are true.
//!
//! # The subject gauge (§7.2.3 tier 1)
//!
//! One mark family here has a population that scales with a `Features` count —
//! the tiles — and §7.2.3 puts the whole plate's answer in one row: **tiles
//! across the panel, by function count**. Everything else is quoted against
//! that gauge or against the canvas:
//!
//! * the **strap width** is a fraction of the *tile edge*, not of the canvas,
//!   because an interlace whose band does not scale with its tiling is not an
//!   interlace; the fraction itself is the mean cyclomatic complexity;
//! * the **border repeat** is pinned to the band's own width, which is a
//!   fraction of the canvas — a fixed-population family, scaling with
//!   `size/2048` exactly as §7.2.3 says such a family should.
//!
//! So a sparse subject gets a *coarser* panel rather than an emptier one, and
//! the border stays finer than the field whatever the subject.
//!
//! # Degradation with no code tier (§9.2)
//!
//! Six parameters read the code tier, so `Tier::Bytes` obliges this plate to
//! say what happens when it is empty — raw salvage, or an ISA with no Tier 2.
//! Every fallback is a byte-tier statistic of the same shape and **none of them
//! divides by zero**; `Params::derive` carries them line by line. A salvaged
//! panel is a real panel: the tiling and the strapwork never needed the code
//! tier.
//!
//! # Invariant B1
//!
//! Nothing here reads a file. Every parameter is a `Features` field, and the
//! only randomness is the `"grid"` layer seed (§6.1).

mod border;
mod scheme;
mod strap;
mod tiling;

use std::collections::BTreeMap;

use exeviz_core::features::{
    Arch, BinaryFormat, ByteClass, CallTarget, Features, FingerprintKind, OpClass,
};
use tiny_skia::{Color, LineCap, LineJoin, Rect, Stroke};

// `ring_path` is the foundation's (§7.2.6): PR 14 found the open-stroked
// closed shape here, PR 14b found the same defect in the stroke font, and a
// helper two plates need is foundation code by definition.
use crate::canvas::{polygon_path, polyline_path, ring_path, Canvas, Point, TAU};
use crate::font;
use crate::plate::{
    CapReport, CostClass, FurnitureMode, Plate, RenderError, RenderOpts, RenderOutput, Tier,
};
use crate::png::transliterate_latin1;
use crate::seed::{LayerNoise, PlateSeeds, SketchParams};

use scheme::{Ink, Scheme};
use strap::{NodeKind, Strapwork};

pub use scheme::SCHEME_COUNT;
pub use tiling::{MAX_GRIDS, MAX_TILES, MIN_GRIDS};

/// This plate's `PLATE_VERSION` (§2.5, §14.3).
pub const PLATE_VERSION: u32 = 1;

/// `Plate::id` — also the plate half of every layer-seed context (§6.1).
pub const ID: &str = "girih";

/// `Plate::description`, as `exeviz plates` prints it.
///
/// §7.2.4 asks a description to say whether the plate is a *map* or a
/// *summary*, and this one is obliged to be blunt about it: the whole binary
/// reaches the page as eight scalars and four to six grid offsets.
pub const DESCRIPTION: &str =
    "Girih panel: a quasiperiodic tiling from the sketch lanes, woven strapwork from the opcode \
     mixture, gilded rosettes at the call graph's centres (thin summary)";

/// The layer that fixes the fine half of the multigrid offsets (§6.1, §7.14's
/// Seeds line).
pub const LAYER_GRID: &str = "grid";

// ---------------------------------------------------------------------------
// The plate's constants (§7.14). Every one of them decides pixels, so every one
// of them is a named constant rather than a literal in an expression.
// ---------------------------------------------------------------------------

/// Weight of the fine (layer-noise) half of a grid offset, against the coarse
/// (lane) half.
///
/// Small on purpose: the lanes are what make two related binaries make related
/// panels, and the layer seed is what stops two binaries that share a lane from
/// sharing a tiling.
const GRID_FINE_WEIGHT: f64 = 0.17;

/// Narrowest contact angle any family may use, in degrees. Below this the strap
/// runs so nearly along the tile edge that the compartments close up.
const CONTACT_ANGLE_MIN_DEG: f64 = 24.0;

/// How far into the thinnest rhombus a motif may reach before it is refused, as
/// a fraction of that rhombus's own corner-to-corner span.
const CONTACT_REACH_LIMIT: f64 = 0.94;

/// The two thresholds on the opcode mixture `(control + 2·simd)/total` that
/// choose between the usable contact-angle families, widest first.
///
/// Measured on the three demo subjects: `ls` 0.275, `kernel32.dll` 0.257,
/// `bat` 0.306 — so the first threshold separates two of the three and the
/// choice is live. **The second is inert today**, and saying so is cheaper
/// than letting a reader assume otherwise: `usable_families` offers exactly
/// two families at every symmetry order this plate draws (m = 4 gives 67.5°
/// and 45°, m = 5 gives 54° and 36°, m = 6 gives 45° and 30°), so slot 2
/// clamps onto slot 1. The third slot exists because the reach test is a
/// computation and not a table — a future symmetry order that admitted three
/// families would use it.
const CONTACT_MIX_THRESHOLDS: [f64; 2] = [0.28, 0.33];

/// The same two thresholds for the byte-tier fallback statistic,
/// `(high-entropy + code-unclaimed bytes)/file_size` (§7.14's degraded form).
///
/// Different numbers because it is a different measurement, and **measured
/// rather than guessed** — the failure §7.14 records is a threshold chosen
/// after seeing that it separated three subjects. Over the committed corpus
/// plus the three dogfood subjects the statistic runs:
///
/// | material | value |
/// |---|---|
/// | ordinary unpacked containers (12 fixtures, `ls`, `kernel32.dll`) | 0.003 – 0.088 |
/// | the two code-less fixtures, which are the ones that reach this path | 0.034 |
/// | `bat`, which carries a large high-entropy region | 0.252 |
/// | the packed PE | 0.878 |
///
/// So the first threshold sits above ordinary unpacked material and the second
/// below packed material. The same caveat as above applies: with two families
/// offered per symmetry order, slot 2 clamps onto slot 1, so the second
/// threshold is a statement of intent rather than a live boundary.
const CONTACT_SALVAGE_THRESHOLDS: [f64; 2] = [0.10, 0.50];

/// Tiles across the panel: the floor, and the span the function count adds to
/// it (§7.14 — "13–16 on the demo subjects").
const TILES_ACROSS_FLOOR: f64 = 11.0;

/// See [`TILES_ACROSS_FLOOR`].
const TILES_ACROSS_SPAN: f64 = 5.5;

/// Ceiling on tiles across.
const TILES_ACROSS_MAX: f64 = 16.5;

/// Population that saturates the tiles-across curve.
const TILES_ACROSS_SATURATION: f64 = 6_000.0;

/// Exponent of the tiles-across curve — a slow function of the population, so
/// that a sparse subject gets a *coarser* panel rather than an empty one
/// (§7.2.3 tier 1: the mark size is quoted against a per-subject gauge).
const TILES_ACROSS_EXPONENT: f64 = 0.34;

/// Strap width as a fraction of the tile edge: the floor.
///
/// **0.09 is §7.14's own constant**, named there as the value the byte-tier
/// fallback takes ("strap width takes its floor constant 0.09 in place of mean
/// cyclomatic"), so the floor and the fallback are one number and not two.
const STRAP_FLOOR: f64 = 0.090;

/// Strap width per doubling of mean cyclomatic complexity.
const STRAP_SLOPE: f64 = 0.006;

/// Ceiling on the strap width; past this the interlace closes the compartments
/// in the thinnest rhombi.
const STRAP_CEIL: f64 = 0.115;

/// Merge tolerance: the floor, and the span peak section entropy adds to it.
const MERGE_TOLERANCE_FLOOR: f64 = 0.09;

/// See [`MERGE_TOLERANCE_FLOOR`].
const MERGE_TOLERANCE_SPAN: f64 = 0.14;

/// Ceiling on the merge tolerance before the `5/m` scaling.
const MERGE_TOLERANCE_MAX: f64 = 0.22;

/// The symmetry order the merge tolerance is quoted against: higher orders
/// merge more readily for the same tolerance, and too many merged polygons in a
/// 12-fold field reads as crackle glaze.
const MERGE_TOLERANCE_REFERENCE: f64 = 5.0;

/// Rosettes: the floor, the call edges per additional rosette, and the ceiling.
const ROSETTE_FLOOR: usize = 3;

/// See [`ROSETTE_FLOOR`].
const ROSETTE_EDGES_EACH: usize = 300;

/// See [`ROSETTE_FLOOR`].
const ROSETTE_MAX: usize = 26;

/// The rosette count a code-less panel takes when the container has no sections
/// either (§7.14's degraded form).
const ROSETTE_SALVAGE_DEFAULT: usize = 6;

/// Weight given to a rosette with no call-graph centre behind it.
const ROSETTE_DEFAULT_WEIGHT: f64 = 0.35;

/// Rings the focal rosette gets; §7.14 fixes it at three.
const FOCUS_RINGS: usize = 3;

/// Rings a lesser rosette gets, per unit of weighted in-degree.
const ROSETTE_RINGS_PER_WEIGHT: f64 = 2.2;

/// Border repeat: the base multiple of the band width, and the stretch the
/// import count applies to it.
const BORDER_STRETCH_BASE: f64 = 0.72;

/// See [`BORDER_STRETCH_BASE`].
const BORDER_STRETCH_PER_OCTAVE: f64 = 0.09;

/// Import count, in octaves, at which the stretch is unmodified.
const BORDER_STRETCH_PIVOT: f64 = 6.0;

/// Bounds on the border repeat.
const BORDER_PERIODS: (f64, f64) = (8.0, 30.0);

/// The border's own strap, as a fraction of the border band's width — its
/// ceiling, before the field's strap is taken into account.
const BORDER_BAND_OF_WIDTH: f64 = 0.17;

/// The border's strap as a fraction of the *field's*, which is what normally
/// binds: the border motif must read finer than the field's (§7.14).
const BORDER_BAND_OF_FIELD: f64 = 0.85;

/// The border outline as a fraction of the field's.
const BORDER_EDGE_OF_FIELD: f64 = 0.85;

/// Margin outside the border, as a fraction of the canvas.
const MARGIN_FRACTION: f64 = 0.030;

/// Border-band width, as a fraction of the canvas.
const BORDER_FRACTION: f64 = 0.058;

/// How far past the panel the tiling is built, as a multiple of the reach the
/// panel itself needs — the slack the focus search looks in (§7.14: "the tiling
/// is built well past the panel and the view centred on its largest merged
/// polygon").
const FOCUS_SLACK: f64 = 0.80;

/// Half-diagonal of the panel in tile edges, as a fraction of tiles-across.
const PANEL_REACH: f64 = 0.74;

/// Strap outline width as a fraction of the strap, and its floor at the
/// reference canvas.
const STRAP_EDGE_FRACTION: f64 = 0.30;

/// See [`STRAP_EDGE_FRACTION`]: the floor, in reference-canvas pixels.
const STRAP_EDGE_FLOOR_PX: f64 = 2.1;

/// Width of the fine rules that frame the panel, in reference-canvas pixels.
const RULE_PX: f64 = 2.2;

/// Cap height of the inscription, as a fraction of the border band.
const INSCRIPTION_CAP_FRACTION: f64 = 0.34;

/// Fraction of the run width the inscription may occupy before it is set
/// smaller.
const INSCRIPTION_FILL: f64 = 0.92;

/// Hex characters of the fingerprint the inscription carries (§7.4.5 asks for a
/// prefix; the shared band uses 32).
const INSCRIPTION_FINGERPRINT_CHARS: usize = 32;

/// Longest filename the inscription sets before middle-truncating it.
const INSCRIPTION_NAME_CHARS: usize = 34;

/// Plate — girih (§7.14).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Girih;

impl Plate for Girih {
    fn id(&self) -> &'static str {
        ID
    }

    fn version(&self) -> u32 {
        PLATE_VERSION
    }

    fn description(&self) -> &'static str {
        DESCRIPTION
    }

    /// `Tier::Bytes` (§7.1, §9.2): the tiling and the strapwork never needed
    /// the code tier, and every parameter that does read it has a byte-tier
    /// fallback of the same shape (`Params::derive`).
    fn requires(&self) -> Tier {
        Tier::Bytes
    }

    /// `FurnitureMode::Integral` (§7.4.5): "girih carries an inscription band
    /// in the border".
    fn furniture_mode(&self) -> FurnitureMode {
        FurnitureMode::Integral
    }

    /// `CostClass::Medium` (§7.14, §12.1): the cost is `O(tiles + crossings)`
    /// and both are capped by §12.3.
    fn cost(&self) -> CostClass {
        CostClass::Medium
    }

    fn render(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        render(features, opts)
    }

    /// §11.11.5's ground: paper, the mortar behind the field, the border
    /// ground the frame cuts, the three rules and the inscription.
    ///
    /// **Furniture kept**: the inscription (§7.4.5's bottom run) and the
    /// rules, both laid out from the canvas size alone. What is suppressed is
    /// the panel — the tiling, the compartment fills, the rosettes and the
    /// interlace — and the border ornament with them, because the border's
    /// period count is derived from the panel it frames (`params.across`,
    /// `params.border_stretch`) and so is a mark the input decides.
    fn ground(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        ground(features, opts)
    }
}

// ---------------------------------------------------------------------------
// What the binary controls (§7.14's parameter table)
// ---------------------------------------------------------------------------

/// §7.14's symmetry order: **`m = 4 + (lane₂ mod 3)`**, an identity draw.
///
/// 8-, 10- or 12-fold. `m = 7` (14-fold) is not offered: the rhombus set at 7
/// is varied enough that the strapwork reads as crackle glaze rather than
/// geometry, and the tradition uses 8, 10 and 12 anyway.
///
/// Lane 2's §6.4 meaning is the coarse structural tier — "any small-cardinality
/// structural choice a plate must keep stable across rebuilds" — which is
/// exactly what a symmetry order is. The lane is read raw here rather than
/// through [`SketchParams::texture_tier`], because that field is `lane % 4` and
/// this rule is `lane mod 3`; both are the same lane, used the way each plate's
/// own cardinality requires.
#[must_use]
pub fn symmetry_order(sketch: &[u64; 8]) -> usize {
    #[allow(clippy::cast_possible_truncation)]
    let step = (sketch[2] % 3) as usize;
    MIN_GRIDS + step
}

/// The `m` grid offsets `γ_j` (§7.14).
///
/// > coarse half `frac(splitmix64(lane[4 + (j mod 4)] ⊕ j) / 2⁶⁴)`, fine half
/// > `"grid"` layer noise.
///
/// The offsets are **the load-bearing input**: they select which tiling out of a
/// continuum you get — where the decagons land, which vertex configurations
/// occur, the whole large-scale rhythm — and they come mostly from the MinHash
/// lanes, so two related binaries make related panels while two unrelated ones
/// cannot make the same one.
///
/// Both halves differ from the prototype, which read `sketch[j mod 8]` and
/// folded it as `(lane mod 100_003)/100_003`: the lane choice because lanes 0–3
/// carry fixed global meanings (§6.4) and a plate may not quietly repurpose
/// them, the mixing because without it `γ_4` would be exactly `γ_0` and the
/// two families would coincide, degenerating the tiling to a lower symmetry.
///
/// `LayerNoise::from_u64(lane).unit(j)` *is* `frac(splitmix64(lane ⊕ j)/2⁶⁴)`
/// (§6.3), computed by the foundation's own helper rather than by a second
/// copy of the fold.
#[must_use]
pub fn grid_offsets(sketch: &[u64; 8], noise: LayerNoise, grids: usize) -> Vec<f64> {
    (0..grids)
        .map(|j| {
            let lane = sketch[4 + (j % 4)];
            let index = j as u64;
            let coarse = LayerNoise::from_u64(lane).unit(index);
            let fine = noise.unit(index) * GRID_FINE_WEIGHT;
            let value = coarse + fine;
            // §7.14 refuses the prototype's pinning of Σγ to an integer:
            // over-determined, measure zero, and it returns a tiling of
            // nothing but rhombi. The offsets go in as they are drawn.
            value - value.floor()
        })
        .collect()
}

/// Contact angles the thinnest rhombus of an `m`-grid tiling can carry, widest
/// first (§7.14).
///
/// The classical families are `θ = π/2 − k·π/(2m)`; not all `k` are usable,
/// because once the motif's reach passes the far corner of the *thinnest*
/// rhombus it spills into a neighbour's, so the plate computes the reach and
/// offers only the families that stay inside.
#[must_use]
pub fn usable_families(grids: usize) -> Vec<f64> {
    #[allow(clippy::cast_precision_loss)]
    let m = grids as f64;
    let acute = TAU / 2.0 / m;
    // Distance across the thinnest rhombus, corner to opposite corner, along
    // the obtuse bisector.
    let span = 2.0 * libm::sin(acute / 2.0);
    let alpha = TAU / 2.0 - acute;
    let mut out = Vec::new();
    for k in 1..grids {
        #[allow(clippy::cast_precision_loss)]
        let theta = TAU / 4.0 - (k as f64) * TAU / (4.0 * m);
        if theta < TAU * CONTACT_ANGLE_MIN_DEG / 360.0 {
            continue;
        }
        // Hankin's meeting point: (L/2)·sin θ / sin(α/2 + θ).
        let reach = 0.5 * libm::sin(theta) / libm::sin(alpha / 2.0 + theta);
        if reach < span * CONTACT_REACH_LIMIT {
            out.push(theta);
        }
    }
    if out.is_empty() {
        out.push(TAU / 4.0 - 2.0 * TAU / (4.0 * m));
    }
    out
}

/// Everything the binary decides about one panel.
#[derive(Debug, Clone)]
struct Params {
    /// Symmetry order `m`.
    grids: usize,
    /// The `m` grid offsets.
    offsets: Vec<f64>,
    /// Contact angle, radians from the tile edge.
    theta: f64,
    /// Tiles across the panel.
    across: f64,
    /// Rotation within one symmetry sector, radians.
    rotation: f64,
    /// Strap width as a fraction of the tile edge.
    band_frac: f64,
    /// Merge tolerance, already scaled by `5/m`.
    merge_tol: f64,
    /// The scheme lane 0 selected.
    scheme: Scheme,
    /// Weave phase: which colour class counts as black.
    weave_flip: bool,
    /// Border repeat, as a multiple of the band width.
    border_stretch: f64,
    /// How many rosettes to gild.
    rosette_count: usize,
    /// Weighted in-degree of the call-graph centres they stand for.
    rosette_weights: Vec<f64>,
    /// Was the code tier present? Decides the six degraded parameters, and is
    /// reported by [`describe`].
    code: bool,
}

impl Params {
    /// §7.14's parameter table, with §9.2's degraded form beside each row that
    /// needs one.
    ///
    /// # Errors
    /// [`RenderError::MalformedFeatures`] when a byte-tier packed field the
    /// degraded form reads does not decode — a hand-edited sidecar, which is an
    /// input error and not a panic (§9.6).
    fn derive(features: &Features, seeds: &PlateSeeds) -> Result<Self, RenderError> {
        let sketch = SketchParams::from_features(features);
        let lanes = &features.identity.sketch;
        let noise = seeds.noise(LAYER_GRID);
        let code = !features.code.functions.is_empty();

        // Symmetry order: lane 2 (§7.14; see `symmetry_order`). Needs nothing
        // from the code tier — lane 2 exists for both identity kinds (§5.6).
        let grids = symmetry_order(lanes);

        // Grid offsets: lanes 4–7, mixed with `j`, plus the "grid" layer's fine
        // half.
        let offsets = grid_offsets(lanes, noise, grids);

        // Contact angle family: the opcode mixture, or the byte landscape.
        let usable = usable_families(grids);
        let (mix, thresholds) = if code {
            (opcode_mixture(features), CONTACT_MIX_THRESHOLDS)
        } else {
            (foreign_byte_fraction(features)?, CONTACT_SALVAGE_THRESHOLDS)
        };
        let slot = if mix < thresholds[0] {
            0
        } else if mix < thresholds[1] {
            1
        } else {
            2
        };
        let theta = usable[slot.min(usable.len() - 1)];

        // Density: the function count, or the class-run count.
        let population = if code {
            features.code.functions.len()
        } else {
            class_runs(features)?.len()
        };
        let across = tiles_across(population);

        // Rotation: lane 3, over one symmetry sector.
        #[allow(clippy::cast_precision_loss)]
        let rotation = sketch.rotation_turns() * TAU / (2.0 * grids as f64);

        // Strap weight: how tightly the code branches, or the floor.
        let band_frac = if code {
            strap_width(mean_cyclomatic(features))
        } else {
            STRAP_FLOOR
        };

        // How readily near-concurrent grid lines merge into a great polygon:
        // the panel's appetite for rosettes, from peak section entropy.
        let merge_tol = merge_tolerance(peak_entropy(features), grids);

        // Palette: lane 0 alone (§7.14), dropping the prototype's
        // `fingerprint[2]` blend — a scheme that changes on every rebuild is
        // not a family resemblance.
        let scheme = scheme::scheme_for(sketch.palette_family);

        // Weave phase: the parity of the opclass totals, or of the digram
        // field's total.
        let weave_flip = if code {
            (features.code.opclass_totals.iter().sum::<u64>() & 1) == 1
        } else {
            (digram_total(features)? & 1) == 1
        };

        // The border motif must read finer than the field's, so its repeat is
        // pinned to the band's own width; the import count only stretches it.
        #[allow(clippy::cast_precision_loss)]
        let imports = features.container.imports.len() as f64;
        let border_stretch = BORDER_STRETCH_BASE
            + BORDER_STRETCH_PER_OCTAVE
                * (libm::log2(1.0 + imports) - BORDER_STRETCH_PIVOT).clamp(-2.0, 2.0);

        // Rosettes: as many as the call graph has heavily-called centres, or as
        // the container has sections.
        let rosette_count = if code {
            (ROSETTE_FLOOR + features.code.call_edges.len() / ROSETTE_EDGES_EACH)
                .clamp(ROSETTE_FLOOR, ROSETTE_MAX)
        } else {
            let sections = features.container.sections.len();
            if sections == 0 {
                ROSETTE_SALVAGE_DEFAULT
            } else {
                sections
            }
            .clamp(ROSETTE_FLOOR, ROSETTE_MAX)
        };
        let rosette_weights = call_graph_centres(features, rosette_count);

        Ok(Params {
            grids,
            offsets,
            theta,
            across,
            rotation,
            band_frac,
            merge_tol,
            scheme,
            weave_flip,
            border_stretch,
            rosette_count,
            rosette_weights,
            code,
        })
    }
}

/// `(control + 2·simd) / total` over the opcode totals (§7.14).
///
/// The denominator is floored at 1: a code tier with functions but no decoded
/// instructions is a degenerate sidecar, not a division by zero.
fn opcode_mixture(features: &Features) -> f64 {
    let totals = &features.code.opclass_totals;
    let sum: u64 = totals.iter().sum::<u64>().max(1);
    let control = totals[OpClass::CondBranch.index()]
        + totals[OpClass::Jump.index()]
        + totals[OpClass::Call.index()]
        + totals[OpClass::Ret.index()];
    let simd = totals[OpClass::SimdInt.index()] + totals[OpClass::SimdFp.index()];
    #[allow(clippy::cast_precision_loss)]
    let mix = (control as f64 + 2.0 * simd as f64) / sum as f64;
    mix
}

/// §7.14's degraded contact-angle statistic: the fraction of the file that is
/// high-entropy or executable-but-unclaimed.
///
/// The same *shape* as the opcode mixture — "how foreign is the material" — read
/// off the byte landscape instead of the instruction stream. `file_size` is
/// floored at 1, so an empty input is 0.0 rather than a division by zero.
fn foreign_byte_fraction(features: &Features) -> Result<f64, RenderError> {
    let runs = class_runs(features)?;
    let foreign: u64 = runs
        .iter()
        .filter(|run| matches!(run.class, ByteClass::HighEntropy | ByteClass::CodeUnclaimed))
        .map(|run| u64::from(run.len))
        .sum();
    #[allow(clippy::cast_precision_loss)]
    let fraction = foreign as f64 / features.input.file_size.max(1) as f64;
    Ok(fraction.clamp(0.0, 1.0))
}

/// The class map's runs, or an input error (§9.6).
fn class_runs(features: &Features) -> Result<Vec<exeviz_core::features::ClassRun>, RenderError> {
    features
        .bytes
        .class_map
        .runs()
        .map_err(|error| RenderError::malformed("bytes.class_map.runs_b64", format!("{error}")))
}

/// Total of the digram field, whose parity is the degraded weave phase.
///
/// An **absent** grid is 0 rather than an error: `DigramField::empty()` is the
/// schema's documented pre-byte-pass placeholder, and a plate that refused to
/// draw a whole panel because a parity bit's source was missing would be
/// declining for the wrong reason. A **corrupt** grid — present and not
/// decodable — is still an input error (§9.6), because that is a hand-edited
/// sidecar rather than an unfilled one.
fn digram_total(features: &Features) -> Result<u64, RenderError> {
    if features.bytes.digram.is_empty() {
        return Ok(0);
    }
    let counts =
        features.bytes.digram.counts().map_err(|error| {
            RenderError::malformed("bytes.digram.counts_b64", format!("{error}"))
        })?;
    Ok(counts.iter().map(|count| u64::from(*count)).sum())
}

/// Tiles across the panel, from a population (§7.14: function count, or the
/// class-run count with no code tier).
fn tiles_across(population: usize) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let population = population.max(1) as f64;
    let scaled = (population / TILES_ACROSS_SATURATION).min(2.0);
    (TILES_ACROSS_FLOOR + TILES_ACROSS_SPAN * libm::pow(scaled, TILES_ACROSS_EXPONENT))
        .clamp(TILES_ACROSS_FLOOR, TILES_ACROSS_MAX)
}

/// Mean cyclomatic complexity, or 1.0 for a code tier with no functions.
fn mean_cyclomatic(features: &Features) -> f64 {
    let functions = &features.code.functions;
    if functions.is_empty() {
        return 1.0;
    }
    #[allow(clippy::cast_precision_loss)]
    let count = functions.len() as f64;
    functions
        .iter()
        .map(|function| f64::from(function.cyclomatic))
        .sum::<f64>()
        / count
}

/// Strap width as a fraction of the tile edge (§7.14: mean cyclomatic
/// complexity, floored at [`STRAP_FLOOR`]).
fn strap_width(mean_cyclo: f64) -> f64 {
    (STRAP_FLOOR + STRAP_SLOPE * libm::log2(mean_cyclo.max(1.0))).clamp(STRAP_FLOOR, STRAP_CEIL)
}

/// Peak section entropy, normalised to `[0, 1]`. No sections is 0.0.
fn peak_entropy(features: &Features) -> f64 {
    features
        .container
        .sections
        .iter()
        .map(|section| f64::from(section.entropy_q))
        .fold(0.0_f64, f64::max)
        / 4096.0
}

/// Merge tolerance (§7.14: peak section entropy, scaled by `5/m`).
fn merge_tolerance(entropy: f64, grids: usize) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let m = grids.max(1) as f64;
    (MERGE_TOLERANCE_FLOOR + MERGE_TOLERANCE_SPAN * entropy.clamp(0.0, 1.0))
        .clamp(MERGE_TOLERANCE_FLOOR, MERGE_TOLERANCE_MAX)
        * MERGE_TOLERANCE_REFERENCE
        / m
}

/// Weighted in-degree over the call graph, descending — the routines everything
/// calls, normalised against the busiest one.
fn call_graph_centres(features: &Features, wanted: usize) -> Vec<f64> {
    let mut weights: Vec<u64> = vec![0; features.code.functions.len()];
    for edge in &features.code.call_edges {
        if let CallTarget::Function(to) = edge.to {
            if let Some(slot) = weights.get_mut(to as usize) {
                *slot += u64::from(edge.count);
            }
        }
    }
    weights.sort_unstable_by(|a, b| b.cmp(a));
    #[allow(clippy::cast_precision_loss)]
    let peak = weights.first().copied().unwrap_or(1).max(1) as f64;
    weights
        .iter()
        .take(wanted)
        .map(|weight| {
            #[allow(clippy::cast_precision_loss)]
            let weight = *weight as f64;
            (weight / peak).clamp(0.12, 1.0)
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Panel statistics — the prototype's stderr probe, as data
// ---------------------------------------------------------------------------

/// What one binary's panel came out as (§7.14's counts, §12.3's caps).
///
/// Public because three things outside this module need it and none of them
/// should have to read pixels for it: the plate's own tests (the symmetry order
/// over the fixture corpus is PR 14's stated acceptance check), the gallery
/// notes, and `exeviz:caps` (§7.4.4), which is written from the same private
/// `Panel::caps` this struct's [`caps`](PanelStats::caps) field holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelStats {
    /// Symmetry order `m` — 4, 5 or 6, i.e. 8-, 10- or 12-fold.
    pub symmetry_order: usize,
    /// The scheme lane 0 chose.
    pub scheme: &'static str,
    /// Contact angle, in tenths of a degree (an integer so the struct is `Eq`).
    pub contact_angle_tenths: u32,
    /// Tiles across the panel, in hundredths.
    pub tiles_across_hundredths: u32,
    /// How many tiles of each order the tiling holds: order 2 is a rhombus,
    /// order `q` a regular `2q`-gon.
    pub tiles_by_order: BTreeMap<usize, usize>,
    /// Compartments — the strap network's own faces.
    pub compartments: usize,
    /// Crossings, including the planarised intra-tile ones.
    pub crossings: usize,
    /// Rosettes gilded.
    pub rosettes: usize,
    /// Was the code tier present, or is this the degraded form (§9.2)?
    pub code_tier: bool,
    /// The §12.3 caps that bound, in that table's order — the same
    /// [`CapReport`] [`Plate::render`] hands back, so the probe and the PNG
    /// cannot disagree about what bound (one private `Panel::caps` builds
    /// both).
    ///
    /// For girih nothing can bind at any parameter the plate can reach, and
    /// that is checked rather than assumed:
    /// `no_cap_can_bind_at_the_shipped_parameter_range` drives the densest
    /// panel the parameters allow and measures how much headroom is left.
    /// The report exists anyway, because "cannot bind today" is a measurement
    /// with an expiry date and the channel is what makes its expiry visible.
    pub caps: CapReport,
}

impl PanelStats {
    /// Total tiles.
    #[must_use]
    pub fn tiles(&self) -> usize {
        self.tiles_by_order.values().sum()
    }

    /// Tiles that are merged polygons rather than rhombi.
    #[must_use]
    pub fn merged(&self) -> usize {
        self.tiles_by_order
            .iter()
            .filter(|(order, _)| **order > 2)
            .map(|(_, count)| *count)
            .sum()
    }
}

/// Build this binary's panel geometry and report what it came out as, without
/// rasterising it.
///
/// The tiling is in tiling units and the strapwork with it, so nothing here
/// depends on the canvas size — which is why this needs no [`RenderOpts`].
///
/// # Errors
/// As [`Plate::render`]: a sidecar field that is present but unusable.
pub fn describe(features: &Features) -> Result<PanelStats, RenderError> {
    let seeds = PlateSeeds::from_features(ID, features)?;
    let params = Params::derive(features, &seeds)?;
    let panel = Panel::build(&params);
    Ok(panel.stats(&params))
}

/// The tiling, the strapwork and the focus — everything the raster stage draws.
struct Panel {
    tiling: tiling::Tiling,
    work: Strapwork,
    focus_tile: Option<usize>,
    focus: Point,
}

impl Panel {
    fn build(params: &Params) -> Self {
        let reach = params.across * PANEL_REACH + 2.0;
        let slack = reach * FOCUS_SLACK;
        let tiling = tiling::build(
            params.grids,
            &params.offsets,
            reach + slack,
            params.merge_tol,
        );
        let work = strap::build(&tiling, params.theta);
        let focus_tile = choose_focus(&tiling, slack);
        let focus = focus_tile.map_or(Point::new(0.0, 0.0), |index| tiling.tiles[index].center);
        Panel {
            tiling,
            work,
            focus_tile,
            focus,
        }
    }

    /// The §12.3 caps this panel bound, in that table's row order for girih
    /// (§7.4.4): tiles, compartments, crossings.
    ///
    /// **The only place girih decides what to report.** [`Panel::stats`] and
    /// [`Plate::render`] both call it rather than each testing the three
    /// predicates, because two code paths that agree always eventually
    /// disagree — and here the disagreement would be a `tEXt` chunk that
    /// contradicts the plate's own probe.
    fn caps(&self) -> CapReport {
        let mut caps = CapReport::none();
        caps.record_if(self.tiling.tiles_capped, tiling::CAP_TILES);
        caps.record_if(self.work.compartments_capped(), strap::CAP_COMPARTMENTS);
        caps.record_if(self.work.crossings_capped(), strap::CAP_CROSSINGS);
        caps
    }

    fn stats(&self, params: &Params) -> PanelStats {
        let mut tiles_by_order: BTreeMap<usize, usize> = BTreeMap::new();
        for tile in &self.tiling.tiles {
            *tiles_by_order.entry(tile.order).or_insert(0) += 1;
        }
        let caps = self.caps();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let contact_angle_tenths = (params.theta * 3600.0 / TAU).round().max(0.0) as u32;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let tiles_across_hundredths = (params.across * 100.0).round().max(0.0) as u32;
        PanelStats {
            symmetry_order: params.grids,
            scheme: params.scheme.name,
            contact_angle_tenths,
            tiles_across_hundredths,
            tiles_by_order,
            // Both counts are what the plate *draws*, which is the capped
            // prefix — `classify` and `draw_straps` take the same one, so a
            // capped panel reports the panel and not the geometry behind it.
            compartments: self
                .work
                .face_area
                .iter()
                .take(strap::MAX_COMPARTMENTS)
                .filter(|area| **area > 0.0)
                .count(),
            crossings: self.work.crossings.len().min(strap::MAX_CROSSINGS),
            rosettes: params.rosette_count,
            code_tier: params.code,
            caps,
        }
    }
}

/// A panel needs a focus, and the tiling already has one — its highest-order
/// merged polygon near the middle.
///
/// **Authored** (§7.2.2): the polygon is genuinely there and genuinely where the
/// binary put it, but *which* one the panel centres on is the renderer's
/// composition, not a measurement, and §7.14 lists it as such.
fn choose_focus(tiling: &tiling::Tiling, slack: f64) -> Option<usize> {
    tiling
        .tiles
        .iter()
        .enumerate()
        .filter(|(_, tile)| {
            tile.order > 2
                && tile.center.x * tile.center.x + tile.center.y * tile.center.y < slack * slack
        })
        .min_by(|(ai, a), (bi, b)| {
            // Biggest merged polygon wins, then the one nearest the middle: a
            // great decagon a third of the way out still beats a thin hexagon
            // at dead centre.
            tiling
                .double_area(b)
                .abs()
                .partial_cmp(&tiling.double_area(a).abs())
                .unwrap_or(core::cmp::Ordering::Equal)
                .then_with(|| {
                    let da = a.center.x * a.center.x + a.center.y * a.center.y;
                    let db = b.center.x * b.center.x + b.center.y * b.center.y;
                    da.partial_cmp(&db)
                        .unwrap_or(core::cmp::Ordering::Equal)
                        .then(ai.cmp(bi))
                })
        })
        .map(|(index, _)| index)
}

// ---------------------------------------------------------------------------
// Render
// ---------------------------------------------------------------------------

/// Tiling units → canvas pixels: scale, rotate, and put the focus in the middle.
struct Xf {
    cx: f64,
    cy: f64,
    scale: f64,
    cos: f64,
    sin: f64,
}

impl Xf {
    fn map(&self, p: Point) -> Point {
        Point::new(
            self.cx + self.scale * (p.x * self.cos - p.y * self.sin),
            self.cy - self.scale * (p.x * self.sin + p.y * self.cos),
        )
    }
}

/// Strapwork stroke: butt caps so a band that continues through a crossing is
/// seamless, mitred joins so a strap turns with a corner rather than a bead.
fn band_stroke(width: f64) -> Stroke {
    stroke_with(width, LineCap::Butt)
}

fn stroke_with(width: f64, cap: LineCap) -> Stroke {
    Stroke {
        width: if width.is_finite() && width > 0.0 {
            #[allow(clippy::cast_possible_truncation)]
            let width = width as f32;
            width
        } else {
            0.0
        },
        line_cap: cap,
        line_join: LineJoin::Miter,
        miter_limit: 24.0,
        ..Stroke::default()
    }
}

/// The whole plate.
fn render(features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
    let seeds = PlateSeeds::from_features(ID, features)?;
    let params = Params::derive(features, &seeds)?;
    let ink = Ink::resolve(&params.scheme);
    let mut canvas = Canvas::for_opts(*opts)?;
    let size = f64::from(opts.size);

    let geometry = PanelGeometry::new(size, params.across, params.band_frac);
    let PanelGeometry {
        margin,
        border_w,
        field_lo,
        field_side,
        unit,
        band,
        edge,
        ..
    } = geometry;

    // 1. Ground: paper outside, mortar behind the pattern.
    canvas.fill(ink.paper);
    if let Some(rect) = rect_of(field_lo, field_lo, field_side, field_side) {
        canvas.fill_rect(rect, ink.mortar);
    }

    let panel = Panel::build(&params);
    let caps = panel.caps();
    let cos = libm::cos(params.rotation);
    let sin = libm::sin(params.rotation);
    let xf = Xf {
        cx: size / 2.0 - unit * (panel.focus.x * cos - panel.focus.y * sin),
        cy: size / 2.0 + unit * (panel.focus.x * sin + panel.focus.y * cos),
        scale: unit,
        cos,
        sin,
    };
    let points: Vec<Point> = panel.work.nodes.iter().map(|node| xf.map(*node)).collect();

    // 2. Compartments, coloured by shape.
    let faces = classify(&panel, &points);
    let rosettes = select_rosettes(&faces, &params, (field_lo, field_side));
    fill_compartments(&mut canvas, &faces, &rosettes, &ink);

    // 3. Rosette rings, 4. the interlace.
    gild_rosettes(
        &mut canvas,
        &faces,
        &rosettes,
        &params.rosette_weights,
        &ink,
        unit,
        edge,
    );
    draw_straps(
        &mut canvas,
        &panel.work,
        &points,
        band,
        edge,
        &ink,
        params.weave_flip,
    );

    // 5. The frame: everything outside the field becomes border ground, then
    //    the outer margin is painted back to paper — the pattern is cut by the
    //    frame the way a real panel's is.
    frame_out(&mut canvas, size, field_lo, field_side, ink.border_ground);
    frame_out(&mut canvas, size, margin, size - 2.0 * margin, ink.paper);

    // 6. The border, with the bottom run given over to the inscription when
    //    furniture is on (§7.4.5).
    let run = size - 2.0 * (margin + border_w);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let periods = (run / (border_w * params.border_stretch))
        .round()
        .clamp(BORDER_PERIODS.0, BORDER_PERIODS.1) as u32;
    border::draw(
        &mut canvas,
        border::Geometry {
            size,
            outer: margin,
            width: border_w,
            periods,
            band: geometry.knot_band,
            edge: geometry.knot_edge,
            knot_radius: geometry.knot_radius,
            phase: params.weave_flip,
            omit_run: opts.furniture.then_some(border::BOTTOM_RUN),
        },
        &ink,
    );

    // 7. Rules, and the inscription.
    let rule = (size / 2048.0 * RULE_PX).max(1.0);
    for inset in [margin, margin + border_w] {
        outline_square(&mut canvas, size, inset, ink.rule, rule);
    }
    outline_square(&mut canvas, size, margin * 0.40, ink.rule, rule * 0.55);
    if opts.furniture {
        inscribe(&mut canvas, features, size, margin, border_w, &ink);
    }

    // §12.3's three girih caps, from the panel that was actually drawn
    // (§7.4.4). `Panel::caps` is the one place the three predicates live.
    Ok(RenderOutput::new(canvas.into_pixmap()).with_caps(caps))
}

/// §11.11.5's blank-ground control for this plate — see [`Girih::ground`].
///
/// Steps 1, 5 and 7 of [`render`], in the same order and through the same
/// helpers, with 2, 3, 4 and 6 — everything the input decides — left out.
fn ground(features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
    let seeds = PlateSeeds::from_features(ID, features)?;
    let params = Params::derive(features, &seeds)?;
    let ink = Ink::resolve(&params.scheme);
    let mut canvas = Canvas::for_opts(*opts)?;
    let size = f64::from(opts.size);

    let geometry = PanelGeometry::new(size, params.across, params.band_frac);
    let PanelGeometry {
        margin,
        border_w,
        field_lo,
        field_side,
        ..
    } = geometry;

    canvas.fill(ink.paper);
    if let Some(rect) = rect_of(field_lo, field_lo, field_side, field_side) {
        canvas.fill_rect(rect, ink.mortar);
    }
    frame_out(&mut canvas, size, field_lo, field_side, ink.border_ground);
    frame_out(&mut canvas, size, margin, size - 2.0 * margin, ink.paper);

    let rule = (size / 2048.0 * RULE_PX).max(1.0);
    for inset in [margin, margin + border_w] {
        outline_square(&mut canvas, size, inset, ink.rule, rule);
    }
    outline_square(&mut canvas, size, margin * 0.40, ink.rule, rule * 0.55);
    if opts.furniture {
        inscribe(&mut canvas, features, size, margin, border_w, &ink);
    }

    Ok(RenderOutput::new(canvas.into_pixmap()))
}

/// Every length the panel is laid out from, at one canvas size.
///
/// **One function, called by the renderer and by the tests.** It exists because
/// the test that claimed to pin the knot's proportions had its own copy of the
/// arithmetic — a comment describing intent rather than a check, which is the
/// exact failure mode review found in the fix above it.
#[derive(Debug, Clone, Copy)]
struct PanelGeometry {
    /// Paper margin outside the border.
    margin: f64,
    /// Border-band width.
    border_w: f64,
    /// Field square's origin and side.
    field_lo: f64,
    /// See [`PanelGeometry::field_lo`].
    field_side: f64,
    /// One tile edge, in pixels.
    unit: f64,
    /// The field's strap and outline.
    band: f64,
    /// See [`PanelGeometry::band`].
    edge: f64,
    /// The border's strap, its outline, and the corner knot's circumradius.
    knot_band: f64,
    /// See [`PanelGeometry::knot_band`].
    knot_edge: f64,
    /// See [`PanelGeometry::knot_band`].
    knot_radius: f64,
}

impl PanelGeometry {
    fn new(size: f64, across: f64, band_frac: f64) -> Self {
        let margin = size * MARGIN_FRACTION;
        let border_w = size * BORDER_FRACTION;
        let field_lo = margin + border_w;
        let field_side = size - 2.0 * field_lo;
        let unit = field_side / across;
        let band = unit * band_frac;
        let edge = (band * STRAP_EDGE_FRACTION).max(size / 2048.0 * STRAP_EDGE_FLOOR_PX);
        let knot_band = (border_w * BORDER_BAND_OF_WIDTH).min(band * BORDER_BAND_OF_FIELD);
        let knot_edge = edge * BORDER_EDGE_OF_FIELD;
        PanelGeometry {
            margin,
            border_w,
            field_lo,
            field_side,
            unit,
            band,
            edge,
            knot_band,
            knot_edge,
            knot_radius: border::medallion_radius(border_w, knot_band, knot_edge),
        }
    }
}

fn rect_of(x: f64, y: f64, width: f64, height: f64) -> Option<Rect> {
    #[allow(clippy::cast_possible_truncation)]
    Rect::from_xywh(x as f32, y as f32, width as f32, height as f32)
}

/// Is this run a closed loop — the same node at both ends?
fn is_closed_run(run: &[u32]) -> bool {
    run.len() >= 4 && run[0] == run[run.len() - 1]
}

fn outline_square(canvas: &mut Canvas, size: f64, inset: f64, color: Color, width: f64) {
    let lo = inset;
    let hi = size - inset;
    let square = [
        Point::new(lo, lo),
        Point::new(hi, lo),
        Point::new(hi, hi),
        Point::new(lo, hi),
        Point::new(lo, lo),
    ];
    if let Some(path) = ring_path(&square) {
        canvas.stroke_path(&path, color, width);
    }
}

/// Paint everything outside a centred square.
fn frame_out(canvas: &mut Canvas, size: f64, lo: f64, side: f64, color: Color) {
    let hi = lo + side;
    let bars = [
        (0.0, 0.0, size, lo),
        (0.0, hi, size, size - hi),
        (0.0, lo, lo, side),
        (hi, lo, size - hi, side),
    ];
    for (x, y, w, h) in bars {
        if w <= 0.0 || h <= 0.0 {
            continue;
        }
        if let Some(rect) = rect_of(x, y, w, h) {
            canvas.fill_rect(rect, color);
        }
    }
}

// ---------------------------------------------------------------------------
// The inscription band (§7.4.5)
// ---------------------------------------------------------------------------

/// The caption, in the plate's own idiom: one line of stroke-font text in the
/// border's bottom run, which [`border::draw`] left empty for it.
///
/// §7.4.5 fixes the contents — "filename, format/arch/size, fingerprint prefix,
/// plate id and version, tool version" — and leaves the typography to the
/// plate. The separator is a middle dot, which is in the 191-glyph repertoire
/// §7.4.4's transliteration emits, so the inscription and the `tEXt` chunks
/// carry the same characters by construction.
fn inscribe(
    canvas: &mut Canvas,
    features: &Features,
    size: f64,
    margin: f64,
    border_w: f64,
    ink: &Ink,
) {
    let text = inscription(features);
    if text.is_empty() {
        return;
    }
    let run = size - 2.0 * (margin + border_w);
    if run <= 0.0 {
        return;
    }
    // Set it as large as the band allows, then shrink until it fits the run.
    let mut cap = border_w * INSCRIPTION_CAP_FRACTION;
    let width = font::text_width_px(&text, cap);
    if width > run * INSCRIPTION_FILL && width > 0.0 {
        cap *= run * INSCRIPTION_FILL / width;
    }
    let width = font::text_width_px(&text, cap);
    let origin = Point::new(
        (size - width) / 2.0,
        size - margin - border_w / 2.0 + cap / 2.0,
    );
    if let Some(path) = font::text_path(&text, origin, cap) {
        canvas.stroke_path(&path, ink.rule, font::stroke_width_px(cap));
    }
}

/// The inscription's text (§7.4.5's required contents).
fn inscription(features: &Features) -> String {
    let name = font::middle_truncate(
        &transliterate_latin1(&features.input.filename),
        INSCRIPTION_NAME_CHARS,
    );
    let kind = match features.identity.kind {
        FingerprintKind::Semantic => 'S',
        FingerprintKind::ByteOnly => 'B',
    };
    let fingerprint: String = features
        .identity
        .fingerprint
        .chars()
        .take(INSCRIPTION_FINGERPRINT_CHARS)
        .collect();
    format!(
        "{name} \u{b7} {} \u{b7} {fingerprint} {kind}{} \u{b7} {ID} v{PLATE_VERSION} \u{b7} exeviz {}",
        subject_line(features),
        features.identity.normalization_version,
        transliterate_latin1(&features.tool_version),
    )
}

/// `ELF64 x86_64 · 5,242,880 bytes`, or §7.4.5's raw-salvage form.
fn subject_line(features: &Features) -> String {
    let bytes = grouped(features.input.file_size);
    match features.input.format {
        BinaryFormat::Raw => format!("RAW \u{b7} {bytes} bytes"),
        format => format!(
            "{} {} \u{b7} {bytes} bytes",
            format_name(format),
            arch_name(&features.input.arch)
        ),
    }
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

// ---------------------------------------------------------------------------
// Compartments (§7.14's colour table)
// ---------------------------------------------------------------------------

/// What a compartment is, in tile-panel terms.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// Inside a rhombus, by normalised rhombus type: slot 0 the fattest, slot 1
    /// the thinnest, slot 2 everything between.
    Rhomb(usize),
    /// The star that rings a tiling corner.
    Star,
    /// The motif inside a merged `2q`-gon.
    Poly(usize),
}

#[derive(Clone)]
struct FaceInfo {
    poly: Vec<Point>,
    centre: Point,
    /// Star points, i.e. crossings on the boundary.
    points: usize,
    kind: Kind,
    radius: f64,
    /// Area in square pixels — how a rosette is *ranked* (§7.14 gilds "the
    /// largest merged polygons and biggest stars"). Area rather than radius,
    /// because a sliver of a merged polygon's motif can be long and thin: it
    /// has a large radius and is not a rosette.
    area: f64,
}

/// Classify every compartment by shape (§7.14's table).
fn classify(panel: &Panel, points: &[Point]) -> Vec<Option<FaceInfo>> {
    let work = &panel.work;
    // The tiling's own clamped order, not the parameter's: the two agree, and
    // reading it from the geometry is what makes them agree by construction.
    let grids = panel.tiling.grids;
    work.faces
        .iter()
        .enumerate()
        .take(strap::MAX_COMPARTMENTS)
        .map(|(index, cycle)| {
            if work.face_area[index] <= 0.0 || cycle.len() < 3 {
                return None;
            }
            let mut poly = Vec::with_capacity(cycle.len());
            let mut corners = 0;
            let mut cx = 0.0;
            let mut cy = 0.0;
            for &he in cycle {
                let node = work.tail(he);
                if work.kinds[node as usize] == NodeKind::Crossing {
                    corners += 1;
                }
                let p = points[node as usize];
                cx += p.x;
                cy += p.y;
                poly.push(p);
            }
            #[allow(clippy::cast_precision_loss)]
            let n = poly.len() as f64;
            let centre = Point::new(cx / n, cy / n);
            let radius = poly
                .iter()
                .map(|p| centre.distance(*p))
                .fold(0.0_f64, f64::max);
            let mut twice_area = 0.0;
            for k in 0..poly.len() {
                let u = poly[k];
                let v = poly[(k + 1) % poly.len()];
                twice_area += u.x * v.y - v.x * u.y;
            }
            let area = twice_area.abs() / 2.0;
            let kind = match work.face_tile[index] {
                Some(tile) => {
                    let t = &panel.tiling.tiles[tile as usize];
                    if panel.focus_tile == Some(tile as usize) {
                        Kind::Poly(t.order.max(4))
                    } else if t.order > 2 {
                        Kind::Poly(t.order)
                    } else {
                        let gap = usize::from(t.gap);
                        let narrow = gap.min(grids.saturating_sub(gap)).max(1);
                        Kind::Rhomb(if narrow == grids / 2 {
                            0
                        } else if narrow == 1 {
                            1
                        } else {
                            2
                        })
                    }
                }
                None => Kind::Star,
            };
            Some(FaceInfo {
                poly,
                centre,
                points: corners,
                kind,
                radius,
                area,
            })
        })
        .collect()
}

fn fill_compartments(
    canvas: &mut Canvas,
    faces: &[Option<FaceInfo>],
    rosettes: &[usize],
    ink: &Ink,
) {
    let gold: std::collections::BTreeSet<usize> = rosettes.iter().copied().collect();
    for (index, face) in faces.iter().enumerate() {
        let Some(face) = face else { continue };
        let color = if gold.contains(&index) {
            ink.star_great
        } else {
            match face.kind {
                Kind::Rhomb(slot) => ink.rhomb[slot.min(ink.rhomb.len() - 1)],
                Kind::Poly(_) => ink.hexagon,
                // By point count: 3–4 recede into the ground, 5+ take the
                // secondary (§7.14).
                Kind::Star => match face.points {
                    0..=4 => ink.star_small,
                    _ => ink.star_mid,
                },
            }
        };
        if let Some(path) = polygon_path(&face.poly) {
            canvas.fill_path(&path, color);
        }
    }
}

// ---------------------------------------------------------------------------
// Straps
// ---------------------------------------------------------------------------

/// Walk along a strand from `start`, collecting canvas points up to `max_len`.
fn walk(work: &Strapwork, points: &[Point], start: u32, max_len: f64) -> Vec<Point> {
    let mut out = vec![points[work.tail(start) as usize]];
    let mut he = start;
    let mut used = 0.0;
    loop {
        let head = work.head(he);
        let next_point = points[head as usize];
        let last = *out.last().expect("seeded above");
        let step = last.distance(next_point);
        if used + step >= max_len {
            let t = if step > 0.0 {
                (max_len - used) / step
            } else {
                0.0
            };
            out.push(Point::new(
                last.x + (next_point.x - last.x) * t,
                last.y + (next_point.y - last.y) * t,
            ));
            break;
        }
        out.push(next_point);
        used += step;
        if work.out[head as usize].len() != 2 {
            break;
        }
        let twin = Strapwork::twin(he);
        let Some(&next) = work.out[head as usize]
            .iter()
            .find(|&&candidate| candidate != twin)
        else {
            break;
        };
        he = next;
    }
    out
}

fn draw_straps(
    canvas: &mut Canvas,
    work: &Strapwork,
    points: &[Point],
    band: f64,
    edge: f64,
    ink: &Ink,
    flip: bool,
) {
    let outline = band_stroke(band + 2.0 * edge);
    let fill = band_stroke(band);
    // The fill pass overshoots each run end by half a width. Two runs that meet
    // head-on at a crossing would otherwise each anti-alias to 50% coverage on
    // the shared pixel column and let the outline beneath show as a grey seam.
    let fill_lapped = stroke_with(band, LineCap::Square);
    let runs = strap::runs(work);
    // Every outline, then every fill: the crossings come out flat, and the
    // over-passes below cut them.
    // A closed loop is stroked as a closed path, so it joins where it meets
    // itself instead of butt-capping (`ring_path`); an open run keeps its caps,
    // which are what the lapped fill below relies on.
    for run in &runs {
        let poly: Vec<Point> = run.iter().map(|&n| points[n as usize]).collect();
        let path = if is_closed_run(run) {
            ring_path(&poly)
        } else {
            polyline_path(&poly)
        };
        if let Some(path) = path {
            canvas.stroke_path_with_stroke(&path, ink.band_edge, &outline);
        }
    }
    for run in &runs {
        let poly: Vec<Point> = run.iter().map(|&n| points[n as usize]).collect();
        let path = if is_closed_run(run) {
            ring_path(&poly)
        } else {
            polyline_path(&poly)
        };
        if let Some(path) = path {
            canvas.stroke_path_with_stroke(&path, ink.band, &fill_lapped);
        }
    }

    for crossing in work.crossings.iter().take(strap::MAX_CROSSINGS) {
        let (over, _under) = if flip {
            (crossing.under, crossing.over)
        } else {
            (crossing.over, crossing.under)
        };
        let here = points[crossing.node as usize];
        let direction = |he: u32| {
            let q = points[work.head(he) as usize];
            let dx = q.x - here.x;
            let dy = q.y - here.y;
            let len = (dx * dx + dy * dy).sqrt().max(1e-9);
            (dx / len, dy / len)
        };
        let a = direction(if flip {
            crossing.under[0]
        } else {
            crossing.over[0]
        });
        let b = direction(if flip {
            crossing.over[0]
        } else {
            crossing.under[0]
        });
        let sin = (a.0 * b.1 - a.1 * b.0).abs().max(0.16);
        let reach = (band / 2.0 + edge) / sin * 1.30 + edge * 1.5;

        // The over-pass fill runs a hair further than its outline, so the
        // outline's butt end cannot leave a tick across the band.
        let lap = edge * 1.8;
        let strand = |reach: f64| -> Vec<Point> {
            let left = walk(work, points, over[0], reach);
            let right = walk(work, points, over[1], reach);
            let mut poly: Vec<Point> = left.into_iter().rev().collect();
            poly.extend(right.into_iter().skip(1));
            poly
        };
        if let Some(path) = polyline_path(&strand(reach)) {
            canvas.stroke_path_with_stroke(&path, ink.band_edge, &outline);
        }
        if let Some(path) = polyline_path(&strand(reach + lap)) {
            canvas.stroke_path_with_stroke(&path, ink.band, &fill);
        }
    }
}

// ---------------------------------------------------------------------------
// Rosettes
// ---------------------------------------------------------------------------

/// Which compartments become gilded rosettes: the largest merged polygons and
/// the biggest stars inside the frame, as many of them as the call graph has
/// heavily-called centres, with the panel's own focus first (§7.14).
fn select_rosettes(faces: &[Option<FaceInfo>], params: &Params, field: (f64, f64)) -> Vec<usize> {
    let (lo, side) = field;
    let centre = Point::new(lo + side / 2.0, lo + side / 2.0);
    let mut candidates: Vec<(usize, &FaceInfo)> = faces
        .iter()
        .enumerate()
        .filter_map(|(index, face)| face.as_ref().map(|f| (index, f)))
        .filter(|(_, f)| {
            matches!(f.kind, Kind::Poly(q) if q >= 4) || (f.kind == Kind::Star && f.points >= 6)
        })
        // Only what the frame actually shows: the tiling is built well past the
        // panel so the focus search has somewhere to look, and gilding a
        // rosette three hundred pixels off the edge helps nobody.
        .filter(|(_, f)| {
            f.centre.x > lo - f.radius
                && f.centre.x < lo + side + f.radius
                && f.centre.y > lo - f.radius
                && f.centre.y < lo + side + f.radius
        })
        .collect();
    // **By size, across classes.** An earlier version ranked class before size
    // — every compartment of a merged polygon ahead of every star — so with a
    // high rosette count the panel gilded slivers of a polygon's motif next to
    // whole rosettes: measured on `kernel32` at twelve rosettes, gold blobs
    // from 17,649 px² down to ~1,000 px². §7.14 gilds "the largest merged
    // polygons and biggest stars", which is one ordering and not two, so this
    // is one comparison on area with the composition's own focus in front of
    // it.
    let gauge = side / params.across.max(1.0);
    candidates.sort_by(|a, b| {
        let near = |f: &FaceInfo| centre.distance(f.centre) < gauge * 1.2;
        near(b.1)
            .cmp(&near(a.1))
            .then_with(|| {
                b.1.area
                    .partial_cmp(&a.1.area)
                    .unwrap_or(core::cmp::Ordering::Equal)
            })
            .then(a.0.cmp(&b.0))
    });
    candidates
        .into_iter()
        .take(params.rosette_count)
        .map(|(index, _)| index)
        .collect()
}

/// The concentric rings inside each gilded rosette.
///
/// The inner rings are the star's *own* outline shrunk toward its centre, so
/// whatever the star's real shape the rings are concentric with it and cannot
/// drift out of register. How many rings a rosette gets is how central the
/// routine it stands for is (§7.14).
fn gild_rosettes(
    canvas: &mut Canvas,
    faces: &[Option<FaceInfo>],
    rosettes: &[usize],
    weights: &[f64],
    ink: &Ink,
    unit: f64,
    edge: f64,
) {
    for (rank, &index) in rosettes.iter().enumerate() {
        let Some(Some(face)) = faces.get(index) else {
            continue;
        };
        // A rosette with no call-graph centre behind it — a salvaged panel, or
        // a rank past the end of the ranking — gets the default weight rather
        // than no ring at all.
        let weight = weights.get(rank).copied().unwrap_or(ROSETTE_DEFAULT_WEIGHT);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let rings = if rank == 0 {
            FOCUS_RINGS
        } else {
            1 + (weight * ROSETTE_RINGS_PER_WEIGHT) as usize
        };
        let stroke = band_stroke((edge * 1.25).max(unit * 0.010));
        for ring in 1..=rings {
            #[allow(clippy::cast_precision_loss)]
            let t = 1.0 - (ring as f64) / (rings as f64 + 1.15);
            let shrunk: Vec<Point> = face
                .poly
                .iter()
                .map(|q| {
                    Point::new(
                        face.centre.x + (q.x - face.centre.x) * t,
                        face.centre.y + (q.y - face.centre.y) * t,
                    )
                })
                .collect();
            let mut closed = shrunk.clone();
            if let Some(first) = shrunk.first() {
                closed.push(*first);
            }
            if let Some(path) = ring_path(&closed) {
                canvas.stroke_path_with_stroke(&path, ink.band_edge, &stroke);
            }
        }
    }
}

#[cfg(test)]
mod tests;
