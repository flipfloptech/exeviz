//! Plate — **marbling** (design §7.12), `PLATE_VERSION` **1**.
//!
//! > Suminagashi and ebru on a virtual size bath.
//!
//! `Tier::Bytes`, `FurnitureMode::None`, `CostClass::Slow`. Ground: the same
//! size, untouched. Palette provenance **authored** (§7.2.5) — four boxes of
//! six deeply saturated traditional dyes, because "thirteen equal pastels is
//! precisely the failure the first tapestry was rejected for".
//!
//! # Nothing here is a raster being pushed around
//!
//! The sheet is a **pure function of a point**, evaluated by inverse mapping:
//! given an output point, [`fluid::Bath::sample`] undoes the entire history of
//! the bath backwards until some drop claims the point. Two primitives, both
//! exactly area preserving with closed-form inverses ([`fluid`]), one ordered
//! event list ([`score`]), and a renderer that supersamples only the pixels
//! whose four-neighbourhood is not uniform — so interiors are flat and
//! *exact*, and only the boundary is filtered. That is where the razor-sharp
//! veins come from, and it is why they are sharp at any resolution rather than
//! at the one the simulation was run at.
//!
//! The construction, in order:
//!
//! 1. **The dye box** ([`dyes::dye_set_for`]) — the binary's own disorder.
//! 2. **The score** ([`score::compose`]) — 2,000 drops and §7.12's fixed
//!    nineteen-gesture working order, in one ordered list.
//! 3. **The sheet** ([`Marbling::render`]) — two passes over eight row bands,
//!    every pixel independent.
//!
//! # What is different from the prototype, and why
//!
//! Where §7.12 and `archive/proto-08-marbling` disagree, §7.12 wins.
//!
//! | | prototype | here | why |
//! |---|---|---|---|
//! | drop count | **1,996–2,017** ground drops on the three subjects — `PROTO-8`'s published 2,038 / 2,032 / 2,053 less the flowers' 36 petals. Each region's share was rounded up independently, so the "2,000 budget" was a target the throw missed in both directions | **exactly 2,000**, by Hamilton largest-remainder with one drop reserved per region ([`score::apportion`]) | §12.3 calls it a **fixed count**, and 2,017 is not 2,000. §7.12's stage table budgets the *ground* at 2,000 and floats 36 petals on top, which is what ships. Measured cost of the old arithmetic on a 40-section subject: 2,020 (`the_fixed_counts_are_fixed_and_nothing_is_reported`) |
//! | no code tier | **no gestures at all**: `score` returned the bare throw when the walk was empty | §7.12's byte-tier analogue — sections in file order, topped up to eleven, with the substitution list applied ([`score::Hand`]) | §7.12's "Degradation with no code tier": "The sheet is still nineteen gestures over 2,000 drops". This plate is `Tier::Bytes`, so the degenerate case is one it must draw |
//! | fewer than six busy functions | fewer flowers, fewer vortices, fewer than nineteen gestures | six flowers and six swirls on every input | §7.12: "Nineteen gestures, always" |
//! | Hilbert fold | a private `d2xy` | [`crate::field::hilbert`] | §7.2.6: one curve in the tree |
//! | caps | none (it predates PR 14c) | a `CapReport` that is **always empty**, with the fixed counts proved instead | §12.3: "Fixed counts, not data caps; nothing is reported", and §11.8.1 rule 3 for what a plate owes instead |
//! | throw order | `sort_unstable_by_key(key)` | `(key, file-order id)` | a total order, so a 64-bit collision cannot make the picture depend on the sort |
//! | `Plate::ground` | — | the same size, untouched (§11.11.5) |
//! | trait surface | `id`/`version`/`description`/`render → Pixmap` | plus `requires`/`furniture_mode`/`cost`, `render → RenderOutput`, `ground` | §7.1 as it stands after PRs 13–19 |
//!
//! Every constant §7.12 quotes — the 2,000 drops, the 2.2 sheets of pigment,
//! the 0.82 concavity, the 30% territory pull, the 0.15–0.34 rake amplitudes,
//! the comb pitch's `0.0135 − 0.0055·soft`, `λ = 0.78 · pitch`, the 100°
//! convergence window at 17% and the 12% quieting, the four entropy
//! thresholds, the 512-point quadrature, the 4×4 edge supersample and the
//! ±1.6% grain — is shipped at the value §7.12 gives it. (§7.12's *quoted*
//! pitch and radius, "~0.013 against ~0.024", are re-measured in this PR to
//! 0.0094–0.0135 against 0.024–0.030: the formula is unchanged and the
//! numbers it produces moved when the throw began spending its budget
//! exactly.)
//!
//! # Flatness, and §11.11.2's proximity clause
//!
//! §11.11.2's prototype row is **10.51 / 26.0**, **15.80 / 19.7** and
//! **14.41 / 24.6** on `ls`, `kernel32` and `bat`. Measured on this port's
//! shipped 2048² renders, §11.11.1's metric throughout:
//!
//! | subject | shipped `M` / `F` | §11.11.2's prototype row | this plate's ground |
//! |---|---|---|---|
//! | `ls` | **11.264** / 24.47 | 10.51 / 26.0 | 1.961 / 100.00 |
//! | `kernel32` | **15.237** / 19.95 | 15.80 / 19.7 | 2.200 / 100.00 |
//! | `bat` | **13.812** / 24.94 | 14.41 / 24.6 | 2.076 / 100.00 |
//!
//! **+7.2%, −3.6% and −4.1%** on `M`, and within 1.6 points on `F`. The plate
//! sits on its prototype row, which is the strongest available evidence that
//! the port is faithful — `M` is a median over 15,376 blocks of a picture
//! rebuilt from a different codebase. `ls` is the row that moved most, and in
//! the direction the one deliberate change predicts: the throw now spends
//! exactly 2,000 drops where the prototype spent 1,996–2,017, so each slice is
//! slightly larger, each drop slightly wider, and the sheet slightly more
//! strongly coloured.
//!
//! **Both halves of the gate are live here, and both are answered by the
//! drawing rather than by the paper**, which is unusual: the ground is bare
//! size plus the ±1.6% grain, so it reads `M` 1.96–2.20 against a drawn
//! sheet's 11–15, and `F` 100.00 against 20–25. At 512² on the frozen
//! fixtures the blank-ground control is **4 of 4**, and **both halves of
//! §11.11.4's rule fire on every row**
//! (`marbling_corpus`'s `the_freeze_is_not_satisfied_by_this_plates_own_ground`:
//! `M` −72.2% to −91.9%, `F` +64.29 to +81.08). Among the plates whose ground
//! carries a texture that is the strongest verdict so far — specimen is 1 of
//! 4, murmuration 1 of 4, loom 3 of 4 with `F` dead in both directions, and
//! cartography 4 of 4 on `F` alone because its paper grain is noisier than its
//! finished map.
//!
//! What that costs is the other instrument, and the argument takes **two**
//! premises rather than one — the second being the one that is easy to leave
//! out, and the one §7.12's own second failure is about:
//!
//! 1. **Every gesture is exactly area preserving**, so the area of pigment in
//!    the *plane* is invariant under the whole working order.
//! 2. **The pigment saturates the window.** The sheet is a window onto that
//!    plane, and premise 1 says nothing about what crosses its edge — pigment
//!    leaving the frame is precisely §7.12's "do not throw in file order",
//!    where `kernel32`'s `.text` ended up outside the visible square. What
//!    closes the argument here is [`score::COVER`]: 2.2 sheets of pigment
//!    leave bare size at **1.3–2.2%** of the sheet on the three subjects and
//!    **0.5–2.2%** across the committed fixtures, so the flux
//!    across the window edge trades pigment for pigment, and both sides of the
//!    trade are far more than `flatness::INK_CODES` from the size.
//!
//! Together those make §11.11.5's `ink%` and `depth` — a coverage count and a
//! mean contrast against this plate's own ground — near-invariants of all
//! nineteen gestures. Measured: removing every one of them moves `ink%` by
//! **−0.22%** and `depth` by **+0.38%**, where the flatness pair reads `M`
//! −80.4% and `F` +24.16 on the same render.
//!
//! **Near-invariant, not invariant, and the difference is a third of the
//! band.** 0.22% and 0.38% against ±1% is the residual premise 2 leaves — a
//! theorem alone would give exactly 0.00% — so the second premise is
//! load-bearing rather than decorative, and a gesture-side change three times
//! larger than *deleting the working order* would still fire. The pair also
//! keeps full grip on the half of the plate that is not a gesture: the two
//! *throw* regressions are what it catches, at `depth` −8.44% and +6.88%. The
//! measured table is in `marbling_corpus`'s
//! `the_flatness_gate_is_this_plates_instrument_and_the_ink_pair_is_not`, and
//! §11.11.5 now carries the derivation as its second, *derivable* class of
//! limit beside cartography's measured one.
//!
//! # Cost
//!
//! `CostClass::Slow` (≤ 120 s at 2048²), and §7.12 quotes ~85 s "over eight
//! cores". Measured on this port, `exeviz render --size 2048`, wall clock:
//! **60.8 s** for `ls`, **51.9 s** for `kernel32` and **58.2 s** for `bat`,
//! on the same eight row bands. The per-pixel walk is `O(drops)` and nothing
//! prunes — a point claimed by an early drop still pays for the whole list —
//! so the cost is `size² × drops` and 512² is ~1/16 of it (measured: 6.13 s
//! and 6.27 s on two runs of `ls`, against §11.3's quoted 7.4 s).
//! §7.12 names the optimisation this plate does not have: a spatial index over
//! the drop centres in *pre-gesture* coordinates, which changes no pixel and
//! so can land without a `PLATE_VERSION` bump.

pub mod dyes;
pub mod fluid;
pub mod score;
pub mod veins;

#[cfg(test)]
mod tests;

use exeviz_core::features::Features;
use tiny_skia::Pixmap;

use crate::plate::{
    CapReport, CostClass, FurnitureMode, Plate, RenderError, RenderOpts, RenderOutput, Tier,
};
use crate::seed::{LayerNoise, PlateSeeds};

use fluid::{Bath, Event, NO_DROP};
use score::{Hand, HandTier, Rules};

/// This plate's `PLATE_VERSION` (§2.5, §14.3).
pub const PLATE_VERSION: u32 = 1;

/// `Plate::id` — also the plate half of every layer-seed context (§6.1).
pub const ID: &str = "marbling";

/// §7.12's Seeds line, layer 1: where each drop lands.
pub const THROW: &str = "throw";

/// §7.12's Seeds line, layer 2: the per-drop dye jitter.
pub const DYE: &str = "dye";

/// §7.12's Seeds line, layer 3: the marbler's own hand on the signature
/// stroke.
pub const GESTURE: &str = "gesture";

/// §7.12's Seeds line, layer 4: the flowers' placement, dye and petal jitter.
pub const BOUQUET: &str = "bouquet";

/// §7.12's Seeds line, layer 5: the ±1.6% lightness grain.
pub const GRAIN: &str = "grain";

/// `Plate::description`, as `exeviz plates` prints it.
///
/// §7.2.4 asks whether the plate is a *map* or a *summary*; §7.12's Bandwidth
/// line says **a summary, and the thinnest of the twelve** — 2,000 drops over
/// 6 MB of `bat` is 3 KB per drop — and says so in the same words.
pub const DESCRIPTION: &str =
    "Marbling: pigment drops and rake gestures on a virtual size bath, resolved by inverse \
     mapping so the veins stay razor sharp (summary: 2,000 drops and 19 gestures for the whole \
     file)";

/// Supersampling factor on the pixels that straddle a pigment boundary
/// (§7.12): **4×4**.
pub const EDGE_SS: u32 = 4;

/// Row bands each of the two passes is split across (§7.12).
///
/// Eight because that is the machine §7.12's 85 s was measured on. It is a
/// *scheduling* constant and nothing else: every output pixel is an
/// independent pure function of the bath, so the split cannot change a pixel,
/// and `the_split_across_row_bands_cannot_change_a_pixel` renders the same
/// subject at 1, 3, 7, 8 and 64 bands and byte-compares.
pub const BANDS: usize = 8;

/// The ±1.6% lightness grain (§7.12), applied last.
///
/// Nearly invisible, deliberately: §7.2.1 corollary 1 exempts a uniform ground
/// grain as *material*, and "the whole value of this technique is the sharp
/// edge, and grain fights it".
pub const GRAIN_AMPLITUDE: f64 = 0.016;

/// Plate — marbling (§7.12).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Marbling;

impl Plate for Marbling {
    fn id(&self) -> &'static str {
        ID
    }

    fn version(&self) -> u32 {
        PLATE_VERSION
    }

    fn description(&self) -> &'static str {
        DESCRIPTION
    }

    /// `Tier::Bytes` (§7.1): the 2,000-drop ground is pure byte tier, and
    /// §7.12's degradation rule gives the nineteen gestures a byte-tier aim as
    /// well — so this plate draws a full sheet under `--raw-salvage` and on an
    /// ISA with no Tier 2 support.
    fn requires(&self) -> Tier {
        Tier::Bytes
    }

    /// `FurnitureMode::None` (§7.4.5): "a marbled sheet with one is a marbled
    /// sheet someone printed a receipt on". `--no-furniture` is a documented
    /// no-op, which `exeviz plates` marks so the no-op is discoverable.
    fn furniture_mode(&self) -> FurnitureMode {
        FurnitureMode::None
    }

    /// `CostClass::Slow` (§7.12: ~85 s at 2048², the slowest plate in the
    /// set).
    fn cost(&self) -> CostClass {
        CostClass::Slow
    }

    fn render(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        render_with(features, opts, Rules::SHIPPED, Sheet::Marbled)
    }

    /// §11.11.5's ground: **the same bath, sized and grained, with nothing
    /// thrown on it.**
    ///
    /// A marbler's bath before the first drop is a real object, and it is what
    /// this renders: the size at the colour the subject's own dye box gives
    /// it, carrying the same ±1.6% lightness grain at the same per-pixel
    /// indices as the finished sheet.
    ///
    /// **Kept**, because §7.2.3's table calls them this plate's
    /// fixed-population families and because they are the *material* rather
    /// than the drawing: the grain, and the size's own colour — the paper's
    /// colour, the way murmuration's ground keeps its seeded glow and loom's
    /// keeps its undyed shade. Keeping the grain at the same indices is what
    /// makes §11.11.5's ink pair a *difference* rather than an estimate: the
    /// grain cancels exactly, pixel for pixel.
    ///
    /// **Suppressed**, because it is what the binary decides *and draws*:
    /// every one of the 2,000 drops, all nineteen gestures, the six flowers
    /// and their swirls. Nothing the sheet shows survives.
    ///
    /// `FurnitureMode::None`, so there is no furniture to keep or suppress and
    /// `--no-furniture` changes nothing here either.
    ///
    /// One builder — [`score::compose`] with `marbled = false`, through the
    /// same private renderer — so the control cannot drift from the thing it
    /// controls: the two renders differ by one argument.
    fn ground(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        render_with(features, opts, Rules::SHIPPED, Sheet::Ground)
    }
}

/// Which sheet this plate is drawing: the marbled one, or §11.11.5's
/// blank-ground control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sheet {
    /// The plate.
    Marbled,
    /// The bath before the first drop — [`Marbling::ground`].
    Ground,
}

impl Sheet {
    /// Is anything thrown on this sheet?
    #[must_use]
    pub fn marbled(self) -> bool {
        matches!(self, Sheet::Marbled)
    }
}

/// Render the plate under arbitrary [`score::Rules`] — **the control
/// surface**, and the reason `Rules` is public.
///
/// §7.12's four named failures are controls this plate ships rather than
/// describes (§11.8.1 rule 1): [`Rules::TERRITORIES`] is "one class owns 60%
/// of the sheet as a flat mass", [`Rules::FILE_ORDER`] is `kernel32`'s `.text`
/// buried under everything thrown after it, [`Rules::WEAK_RAKE`] is confetti
/// and [`Rules::COARSE_COMB`] is the mechanical staircase.
/// [`Plate::render`] is always [`Rules::SHIPPED`], so nothing about the
/// shipped picture depends on which binary is in front of it (§7.2.2).
///
/// # Errors
/// As [`Plate::render`].
pub fn render_tuned(
    features: &Features,
    opts: &RenderOpts,
    rules: Rules,
) -> Result<RenderOutput, RenderError> {
    render_with(features, opts, rules, Sheet::Marbled)
}

/// **§11.11.5's blank-ground control**, as a free function: the bath with
/// nothing thrown on it.
///
/// Not a plate a user can ask for. See [`Marbling::ground`] for exactly what
/// it keeps.
///
/// # Errors
/// As [`Plate::render`].
pub fn render_ground(features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
    render_with(features, opts, Rules::SHIPPED, Sheet::Ground)
}

/// The bath one subject makes, without rendering it — the cheap half, for the
/// tests, the census and the sweep.
///
/// # Errors
/// [`RenderError::MalformedFeatures`] when the fingerprint is unusable, which
/// is the only thing the score needs beyond `Features` itself.
pub fn bath_of(features: &Features, rules: Rules, sheet: Sheet) -> Result<Bath, RenderError> {
    let seeds = PlateSeeds::from_features(ID, features)?;
    Ok(score::compose(features, &seeds, rules, sheet.marbled()))
}

fn render_with(
    features: &Features,
    opts: &RenderOpts,
    rules: Rules,
    sheet: Sheet,
) -> Result<RenderOutput, RenderError> {
    let seeds = PlateSeeds::from_features(ID, features)?;
    let bath = score::compose(features, &seeds, rules, sheet.marbled());
    let pixmap = paint(&bath, opts.size, seeds.noise(GRAIN), BANDS)?;
    // §12.3: this plate's three limits are fixed counts rather than data caps,
    // so there is nothing to report on any render — `the_fixed_counts_are_the
    // _same_on_every_subject_and_nothing_is_reported` is the half of §11.8.1
    // rule 3 that keeps that honest.
    Ok(RenderOutput::new(pixmap).with_caps(CapReport::none()))
}

/// Rasterise a finished bath — §7.12's two passes.
///
/// 1. resolve the drop id at every pixel centre;
/// 2. supersample 4×4 **only** the pixels whose four-neighbourhood is not
///    uniform, because those are the ones a vein crosses. Everything else
///    keeps its exact, unfiltered colour, which is the point of inverse
///    mapping.
///
/// `bands` is a scheduling parameter and nothing else; see [`BANDS`].
///
/// # Errors
/// [`RenderError::Canvas`] when the pixmap cannot be allocated.
fn paint(bath: &Bath, size: u32, grain: LayerNoise, bands: usize) -> Result<Pixmap, RenderError> {
    let mut pixmap = Pixmap::new(size, size).ok_or(RenderError::Canvas {
        width: size,
        height: size,
    })?;
    let side = size as usize;
    let mut ids = vec![NO_DROP; side * side];
    resolve_rows(bath, side, bands, &mut ids);
    let mut rgba = vec![0_u8; side * side * 4];
    shade_rows(bath, side, &ids, grain, bands, &mut rgba);
    // Alpha is 255 everywhere, so premultiplied and straight agree and the
    // buffer moves across wholesale (§7.4.4 permits writing RGB bytes straight
    // into the pixmap, and names this plate).
    pixmap.data_mut().copy_from_slice(&rgba);
    Ok(pixmap)
}

/// **Pass 1 at an arbitrary grid**: the drop id at every pixel centre of a
/// `grid`-square canvas, and nothing else.
///
/// The plate's geometry before any colour, and the field [`veins`] measures.
/// Public because a statistic on the id field is the property test §11.3
/// prescribes ("on the geometry rather than on the picture") and because the
/// corpus test and the sweep read the same field the renderer does.
#[must_use]
pub fn resolve_ids(bath: &Bath, grid: usize) -> Vec<u32> {
    let mut ids = vec![NO_DROP; grid * grid];
    resolve_rows(bath, grid, BANDS, &mut ids);
    ids
}

/// Pass 1: resolve every pixel centre, in row bands.
///
/// Every output pixel is an independent pure function of the bath, so the
/// split changes nothing about the result — only the wall clock.
fn resolve_rows(bath: &Bath, size: usize, bands: usize, ids: &mut [u32]) {
    let band = size.div_ceil(bands.max(1)).max(1);
    #[allow(clippy::cast_precision_loss)]
    let inv = 1.0 / size as f64;
    std::thread::scope(|scope| {
        for (b, chunk) in ids.chunks_mut(band * size).enumerate() {
            let y0 = b * band;
            scope.spawn(move || {
                for (row, out) in chunk.chunks_mut(size).enumerate() {
                    #[allow(clippy::cast_precision_loss)]
                    let by = ((y0 + row) as f64 + 0.5) * inv;
                    for (x, slot) in out.iter_mut().enumerate() {
                        #[allow(clippy::cast_precision_loss)]
                        let bx = (x as f64 + 0.5) * inv;
                        *slot = bath.sample(bx, by);
                    }
                }
            });
        }
    });
}

/// Pass 2: colour every pixel, supersampling only the boundary ones.
fn shade_rows(
    bath: &Bath,
    size: usize,
    ids: &[u32],
    grain: LayerNoise,
    bands: usize,
    out: &mut [u8],
) {
    let band = size.div_ceil(bands.max(1)).max(1);
    #[allow(clippy::cast_precision_loss)]
    let inv = 1.0 / size as f64;
    let ss = f64::from(EDGE_SS);
    std::thread::scope(|scope| {
        for (b, chunk) in out.chunks_mut(band * size * 4).enumerate() {
            let y0 = b * band;
            scope.spawn(move || {
                for (row, line) in chunk.chunks_mut(size * 4).enumerate() {
                    let y = y0 + row;
                    for (x, slot) in line.chunks_mut(4).enumerate() {
                        let here = ids[y * size + x];
                        let mut colour = if neighbour_differs(ids, size, x, y, here) {
                            let mut acc = [0_u32; 3];
                            for sy in 0..EDGE_SS {
                                for sx in 0..EDGE_SS {
                                    #[allow(clippy::cast_precision_loss)]
                                    let bx = (x as f64 + (f64::from(sx) + 0.5) / ss) * inv;
                                    #[allow(clippy::cast_precision_loss)]
                                    let by = (y as f64 + (f64::from(sy) + 0.5) / ss) * inv;
                                    let c = bath.rgb(bath.sample(bx, by));
                                    acc[0] += u32::from(c[0]);
                                    acc[1] += u32::from(c[1]);
                                    acc[2] += u32::from(c[2]);
                                }
                            }
                            let n = EDGE_SS * EDGE_SS;
                            #[allow(clippy::cast_possible_truncation)]
                            [(acc[0] / n) as u8, (acc[1] / n) as u8, (acc[2] / n) as u8]
                        } else {
                            bath.rgb(here)
                        };
                        // A whisper of paper grain: marbled sheets are not
                        // vector art. Indexed by the pixel (§6.3), so it is
                        // the same grain in the ground and in the sheet and
                        // §11.11.5's ink pair differences it away exactly.
                        let g = grain.signed((y * size + x) as u64);
                        colour = [
                            grained(colour[0], g),
                            grained(colour[1], g),
                            grained(colour[2], g),
                        ];
                        slot.copy_from_slice(&[colour[0], colour[1], colour[2], 255]);
                    }
                }
            });
        }
    });
}

/// One channel, with the ±1.6% lightness grain applied.
fn grained(channel: u8, g: f64) -> u8 {
    let value = f64::from(channel) * (1.0 + g * GRAIN_AMPLITUDE);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let rounded = value.clamp(0.0, 255.0) as u8;
    rounded
}

/// Does this pixel straddle a pigment boundary? Its four-neighbourhood says.
fn neighbour_differs(ids: &[u32], size: usize, x: usize, y: usize, here: u32) -> bool {
    (x > 0 && ids[y * size + x - 1] != here)
        || (x + 1 < size && ids[y * size + x + 1] != here)
        || (y > 0 && ids[(y - 1) * size + x] != here)
        || (y + 1 < size && ids[(y + 1) * size + x] != here)
}

/// What one subject makes of this plate, without rasterising a pixel.
///
/// Everything §12.3 asks about — the three fixed counts, over what population
/// — plus the numbers §7.12's four quality rules are stated in. Cheap: it
/// composes the bath and stops before the sampler, so a corpus sweep over
/// every fixture at two canvas sizes costs milliseconds.
#[derive(Debug, Clone, PartialEq)]
pub struct Census {
    /// Drops of every kind — §12.3's 2,000 plus the six flowers' 36 petals.
    pub drops: usize,
    /// Drops in the ground throw alone: §12.3's fixed 2,000.
    pub ground_drops: usize,
    /// Gestures — §12.3's fixed 19.
    pub gestures: usize,
    /// Nodes the call-graph walk produced, capped at §12.3's 64.
    pub walk_nodes: usize,
    /// Which of §7.12's two halves aimed the gestures.
    pub tier: HandTier,
    /// File regions the ground throw was apportioned over.
    pub regions: usize,
    /// The dye box the file's own disorder chose.
    pub dye_box: &'static str,
    /// The whole-file mean entropy that chose it, in quanta.
    pub mean_entropy: u16,
    /// The dye every other dye converged onto.
    pub dominant_dye: &'static str,
    /// The nonpareil's pitch, in sheets — §7.12's ~0.013.
    pub comb_pitch: f64,
    /// The nonpareil's tine softness λ, in sheets — §7.12's `0.78 · pitch`.
    pub comb_lambda: f64,
    /// The median ground-throw drop radius, in sheets — §7.12's ~0.024, and
    /// the number the comb pitch has to be finer than.
    pub median_radius: f64,
    /// The four gel-git amplitudes, in sheets — §7.12's 0.15–0.34.
    pub gel_git: Vec<f64>,
}

impl Census {
    /// Are all three of §12.3's counts at their fixed values?
    ///
    /// The drop budget is the one that can legitimately fall short, and only
    /// for a file with fewer bytes than drops or more regions than drops; the
    /// other two are fixed for every input there is.
    #[must_use]
    pub fn counts_are_fixed(&self) -> bool {
        self.ground_drops <= score::DROP_BUDGET
            && self.gestures == score::GESTURES
            && self.walk_nodes <= score::MAX_WALK
    }
}

/// Describe what this plate would marble for a subject (§12.3's counts,
/// answered without a rasterised pixel).
///
/// `opts` is deliberately **not** a parameter: nothing in the score reads
/// [`RenderOpts`], so this plate's answer to every §12.3 question is the same
/// at 512² and at 8192², and `the_cap_report_is_a_constant_at_every_canvas_size`
/// is what says so rather than this sentence.
///
/// # Errors
/// As [`Plate::render`].
pub fn describe(features: &Features, rules: Rules) -> Result<Census, RenderError> {
    let bath = bath_of(features, rules, Sheet::Marbled)?;
    let hand = Hand::of(features);
    let (comb_pitch, _, comb_lambda) = score::nonpareil(&hand, rules);
    let mut radii: Vec<f64> = bath
        .events
        .iter()
        .filter_map(|event| match event {
            Event::Throw(drop) => Some(drop.radius()),
            Event::Move(_) => None,
        })
        .take(bath.drops().saturating_sub(score::FLOWERS * score::PETALS))
        .collect();
    radii.sort_unstable_by(f64::total_cmp);
    let median_radius = radii.get(radii.len() / 2).copied().unwrap_or(0.0);
    let set = dyes::dye_set_for(score::mean_entropy(features));
    let dominant = dyes::dominant_slot(&score::class_bytes(features));
    let gel_git = (0..score::GEL_GIT)
        .map(|k| score::gel_git_amplitude(hand.at(k), rules))
        .collect();
    Ok(Census {
        drops: bath.drops(),
        ground_drops: bath.drops().saturating_sub(score::FLOWERS * score::PETALS),
        gestures: bath.gestures(),
        walk_nodes: hand.nodes().len(),
        tier: hand.tier(),
        regions: score::region_count(features),
        dye_box: set.name,
        mean_entropy: score::mean_entropy(features),
        dominant_dye: dyes::DYE_NAMES[dominant],
        comb_pitch,
        comb_lambda,
        median_radius,
        gel_git,
    })
}
