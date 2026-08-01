//! The flatness metric (design §11.11.1) and the **ink pair** beside it
//! (§11.11.5) — the shared helpers every plate's harness row calls.
//!
//! > The measurement that diagnosed the rejected tapestry, promoted to a
//! > **per-plate regression test**. Its job is to notice that a plate got
//! > flatter, not to decide whether a plate is good.
//!
//! Two instruments live here, and they answer different questions. `(M, F)` is
//! §11.11.1's flatness pair, measured on one image. `(ink%, depth)` is
//! §11.11.5's ink pair, measured on **two** — the plate and its own
//! [`Plate::ground`](crate::Plate) — because on a plate whose ground is the
//! extremum of block variance and block coverage, the flatness pair can only
//! notice near-total erasure (measured: murmuration, §11.11.5).
//!
//! # Why this is a module and not a paragraph in a test
//!
//! A normative test cannot leave its own inputs to convention. Measured on one
//! tapestry render, the median block σ is **10.06** with Rec.709 luma on sRGB
//! codes, **10.27** with mean-RGB, **10.71** with L\*×2.55 and **5.59** with
//! linear-light Y×255 — so an unstated convention flips the verdict against
//! any threshold near 6. Every one of the following is therefore fixed here,
//! in one place, and the harnesses read it rather than restating it:
//!
//! * **Luminance** is `Y = 0.2126·R + 0.7152·G + 0.0722·B` on **0–255 sRGB
//!   codes, with no linearisation**. (Linear light is a defensible choice and
//!   a different test; it is not this one.)
//! * **The content region** comes from
//!   [`Layout::content_rect`](crate::canvas::Layout::content_rect), which is
//!   the plate's own geometry — the rectangle above the band for
//!   `FurnitureMode::Band`, the canvas inset 1.5% for `Integral` and `None`.
//! * **Blocks** are `b = max(4, round(16 × size/2048))` — 16 px at the
//!   reference canvas, 4 px at 512² — with the grid origin at the content
//!   region's **top-left** and any partial trailing row or column
//!   **discarded**.
//! * **`M`** is the median over blocks of the block's *population* standard
//!   deviation of `Y`; **`F`** is the percentage of blocks with σ < 4.
//!
//! # What this measurement is not
//!
//! It is **not a quality bar**, and §11.11.3 is four pages of measurement
//! saying why: over twelve plates × three subjects, under six different
//! statistics, the minimum across the shipping plates is *below* the minimum
//! across the plate that was rejected. The score page is a single flat cream
//! over 67% of its sheet against the rejected tapestry's 57% void; murmuration
//! is 90% dead blocks against its 25–67%. The v1 tapestry was not rejected for
//! being statistically flat — it was rejected for being flat *where it claimed
//! to be showing data*, and no image statistic can see a claim.
//!
//! So the gate is a **per-plate frozen regression test**: each plate records
//! its own `(M, F)` and CI notices when they move (§11.11.4). Nothing here
//! knows or asserts a threshold.
//!
//! # This module cannot move a pixel
//!
//! It reads a finished pixmap and returns numbers. It is compiled into the
//! library so that both the render crate's tests and the CLI's harness call
//! the *same* code — a metric with two implementations is a metric with two
//! answers — and it is outside `FOUNDATION_VERSION`'s blast radius by
//! construction, because **nothing on a plate's rendering path calls it**.
//! Plate *tests* and the sweeps do call [`luma`] and [`luma_plane`], which is
//! the point of their being public and cannot move a pixel: a `#[cfg(test)]`
//! module and an example are not in any shipped render.

use tiny_skia::{Pixmap, PremultipliedColorU8};

use crate::canvas::{ContentRect, Layout};
use crate::plate::{FurnitureMode, RenderOpts, REFERENCE_SIZE};

/// Block edge at the 2048² reference canvas, in pixels (§11.11.1).
pub const REFERENCE_BLOCK: f64 = 16.0;

/// Smallest block edge, in pixels — 4 px, which is what 512² gives.
pub const MIN_BLOCK: u32 = 4;

/// The σ below which a block counts toward `F` (§11.11.1).
pub const FLAT_SIGMA: f64 = 4.0;

/// Rec. 709 luminance coefficients, applied to **sRGB codes** (§11.11.1).
///
/// Private, and reached through [`luma`] and [`luma_plane`]: a caller that
/// wanted the array wanted the convention, and the convention is the pair of
/// functions. `scripts/lint-wall.sh` enforces the other half — the literal
/// `0.2126` appears in exactly two files in the tree, this one and
/// `field/light.rs`, whose copy is the same coefficients on **linear light**
/// and is a different measurement on purpose (§11.11.1: 10.06 against 5.59 on
/// one render).
const LUMA: [f64; 3] = [0.2126, 0.7152, 0.0722];

/// How far from the ground a pixel must be to count as ink, in sRGB codes of
/// Rec.709 luminance (§11.11.5).
///
/// Two, not one: the plates that dither their ground move a pixel by ±0.5
/// codes on purpose (murmuration's sky, §7.15), and a ±1 threshold would count
/// the dither as drawing on every plate that has one. The two renders being
/// differenced are the *same* dither at every pixel, so it cancels exactly —
/// this constant is the margin for the rounding either side of it, not an
/// estimate of the ground.
pub const INK_CODES: f64 = 2.0;

/// One render's flatness (§11.11.1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flatness {
    /// `M` — the median block σ of luminance.
    pub median_sigma: f64,
    /// `F` — the percentage of blocks with σ < 4.
    pub flat_percent: f64,
    /// How many whole blocks the content region held. Reported because a
    /// metric over three blocks is not a measurement, and a reviewer should be
    /// able to see that.
    pub blocks: usize,
    /// The block edge used, in pixels.
    pub block_edge: u32,
}

impl Flatness {
    /// The measurement of an empty region: no blocks, no statistics.
    #[must_use]
    pub const fn empty(block_edge: u32) -> Self {
        Flatness {
            median_sigma: 0.0,
            flat_percent: 0.0,
            blocks: 0,
            block_edge,
        }
    }
}

/// The block edge for a canvas of `size` pixels (§11.11.1).
#[must_use]
pub fn block_edge(size: u32) -> u32 {
    let scaled = REFERENCE_BLOCK * f64::from(size) / f64::from(REFERENCE_SIZE);
    if !scaled.is_finite() {
        return MIN_BLOCK;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let rounded = scaled.round().clamp(0.0, f64::from(u32::MAX)) as u32;
    rounded.max(MIN_BLOCK)
}

/// Measure a finished render of a plate with this furniture mode.
///
/// The form a harness row calls: it derives the content region from the
/// plate's own geometry rather than from a rectangle the caller invented.
#[must_use]
pub fn measure_plate(pixmap: &Pixmap, opts: RenderOpts, mode: FurnitureMode) -> Flatness {
    measure(pixmap, Layout::new(opts).content_rect(mode))
}

/// Measure a finished render over an explicit content rectangle.
#[must_use]
pub fn measure(pixmap: &Pixmap, region: ContentRect) -> Flatness {
    let size = pixmap.width().min(pixmap.height());
    let edge = block_edge(size);
    let (x0, y0, width, height) = region.pixels(size);
    let (across, down) = (width / edge, height / edge);
    if across == 0 || down == 0 {
        return Flatness::empty(edge);
    }

    let luminance = luma_plane(pixmap);
    let stride = pixmap.width() as usize;
    let mut sigmas = Vec::with_capacity((across * down) as usize);
    for block_y in 0..down {
        for block_x in 0..across {
            let block = |row: u32| -> core::ops::Range<usize> {
                let y = (y0 + block_y * edge + row) as usize;
                let base = y * stride + (x0 + block_x * edge) as usize;
                base..base + edge as usize
            };
            let mut sum = 0.0_f64;
            let mut count = 0.0_f64;
            for row in 0..edge {
                for value in &luminance[block(row)] {
                    sum += value;
                    count += 1.0;
                }
            }
            let mean = sum / count;
            // Population σ in **two passes**. `E[x²] − E[x]²` is the same
            // number in exact arithmetic and a worse one in floating point: on
            // a flat block it cancels to ~1e-6 instead of to zero, and a
            // frozen table full of 0.00000095 invites a reader to wonder what
            // it means. The accumulation order is the block's raster order in
            // both passes, so this is no less deterministic (§10 mechanism 3).
            let mut deviations = 0.0_f64;
            for row in 0..edge {
                for value in &luminance[block(row)] {
                    let delta = value - mean;
                    deviations += delta * delta;
                }
            }
            sigmas.push((deviations / count).sqrt());
        }
    }

    let flat = sigmas.iter().filter(|sigma| **sigma < FLAT_SIGMA).count();
    #[allow(clippy::cast_precision_loss)]
    let flat_percent = 100.0 * flat as f64 / sigmas.len() as f64;
    Flatness {
        median_sigma: median(&mut sigmas),
        flat_percent,
        blocks: sigmas.len(),
        block_edge: edge,
    }
}

/// §11.11.5's band on the ink pair: **±1% relative, two-sided**.
///
/// Not the flatness gate's 25%, not the ±5% this instrument shipped with, and
/// not one-sided. Every part of that is measured rather than chosen:
///
/// * **±1%, because slack that buys nothing costs grip.** With nothing
///   mutated, all 24 committed rows read **±0.00%** — the two numbers are
///   deterministic functions of two renders and the same render measures them
///   to the last digit twice. Nor is the spread a cross-triple allowance:
///   §11.3 asserts *one shared set* of pixel goldens on all three pinned
///   triples, so the renders are bit-identical, and this measurement uses no
///   transcendental at all — multiply, add, divide, absolute value, compare —
///   so identical pixels give identical bits. The band is a courtesy to
///   rounding, not an estimate of noise.
/// * **And the cost of the slack was measurable.** At ±5%, tapestry with its
///   one kept overlay switched off (`SEAM_WEIGHT` 0.22 → 0.0) passed; at ±1%
///   it fails on the sparse fixture, `depth` +3.45%. At ±25% — the flatness
///   gate's own tolerance — murmuration's 26% absorption cut (`depth` −13.2%),
///   its 37% streak cut (`ink%` −22.8%) and its springs-off regression
///   (`ink%` −24.1%) all pass.
/// * **Two-sided** because the failure that motivated the instrument moved the
///   *wrong* way through the flatness gate: murmuration's featureless-blob
///   regression is `F` −5.97 — an improvement, said the gate — and `ink%`
///   **+67.5%**. A plate that suddenly lays down two thirds more ink has
///   changed as much as one that stopped drawing.
///
/// One constant, here, because two test binaries freeze against it
/// (`golden_images`'s registry walk and `murmuration_corpus`'s grip table) and
/// a band with two spellings is a band with two answers.
pub const INK_BAND: f64 = 0.01;

/// One render's **ink against its own ground** (§11.11.5) — the second frozen
/// instrument, and the one with grip where the flatness pair has none.
///
/// Both numbers are *differences* between two images of the same subject at
/// the same size: the plate's render and the plate's own
/// [`Plate::ground`](crate::Plate). Everything the ground carries — a
/// gradient, a glow, a paper grain, a ±0.5-code dither — is identical in both
/// at every pixel and cancels **exactly** rather than being estimated, which
/// is §11.8.1 rule 6's compensated control built into the statistic instead of
/// bolted beside it. That is what makes a coverage statistic usable at all on
/// a plate whose ground is a gradient.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ink {
    /// `ink%` — the percentage of content pixels at least [`INK_CODES`] codes
    /// of luminance from the same pixel of the ground.
    pub coverage: f64,
    /// `depth` — the mean |ΔY| over those pixels, in sRGB codes. Zero when
    /// nothing is inked, which is the same number a plate that drew nothing
    /// would report and is why a harness asserts on the pair.
    pub depth: f64,
    /// How many pixels the content region held. Reported for the same reason
    /// [`Flatness::blocks`] is: a statistic over an empty region is not a
    /// measurement, and a reader should be able to see that it was not one.
    pub pixels: usize,
}

impl Ink {
    /// The measurement of an empty region, or of two renders that are not the
    /// same shape: no pixels, no statistics.
    #[must_use]
    pub const fn empty() -> Self {
        Ink {
            coverage: 0.0,
            depth: 0.0,
            pixels: 0,
        }
    }
}

/// Measure a plate's ink against its own ground, over the plate's own content
/// rectangle (§11.11.5).
///
/// The form a harness row calls, and the mirror of [`measure_plate`]: same
/// region rule, same luminance convention, same `RenderOpts`. The two pixmaps
/// must be the same size — they are two renders of one `(plate, fixture,
/// size)` — and a mismatch returns [`Ink::empty`] rather than measuring
/// nonsense.
#[must_use]
pub fn measure_ink_plate(
    drawn: &Pixmap,
    ground: &Pixmap,
    opts: RenderOpts,
    mode: FurnitureMode,
) -> Ink {
    measure_ink(drawn, ground, Layout::new(opts).content_rect(mode))
}

/// Measure ink against a ground over an explicit content rectangle.
///
/// The region is [`measure`]'s, *without* its block grid: `M` and `F` are
/// block statistics and must discard a partial trailing row, and this one is a
/// per-pixel statistic with no blocks to make partial. On a 512² canvas that
/// is the difference between 15,376 4-pixel blocks and the 497² rectangle they
/// sit in — the same rectangle, read at the resolution each statistic is
/// defined at.
#[must_use]
pub fn measure_ink(drawn: &Pixmap, ground: &Pixmap, region: ContentRect) -> Ink {
    if drawn.width() != ground.width() || drawn.height() != ground.height() {
        return Ink::empty();
    }
    let size = drawn.width().min(drawn.height());
    let (x0, y0, width, height) = region.pixels(size);
    if width == 0 || height == 0 {
        return Ink::empty();
    }

    let stride = drawn.width() as usize;
    let drawn = luma_plane(drawn);
    let bare = luma_plane(ground);
    let mut inked = 0_usize;
    let mut sum = 0.0_f64;
    // Raster order, and summed in it, so the accumulation is the same on every
    // run and every triple (§10 mechanism 3).
    for row in 0..height {
        let base = (y0 + row) as usize * stride + x0 as usize;
        for offset in 0..width as usize {
            let delta = (drawn[base + offset] - bare[base + offset]).abs();
            if delta >= INK_CODES {
                inked += 1;
                sum += delta;
            }
        }
    }

    let pixels = (width as usize) * (height as usize);
    #[allow(clippy::cast_precision_loss)]
    let coverage = 100.0 * inked as f64 / pixels as f64;
    #[allow(clippy::cast_precision_loss)]
    let depth = if inked == 0 { 0.0 } else { sum / inked as f64 };
    Ink {
        coverage,
        depth,
        pixels,
    }
}

/// §11.11.1's luminance of one pixel, on 0–255 sRGB codes.
///
/// The one spelling of the convention in the tree, and public because seven
/// harnesses outside this module were spelling it out themselves — three in
/// murmuration's own tests, two in the sweeps, two in the CLI's corpus tests.
/// §11.11.1 says "the measurement ships as a shared test helper, not as prose,
/// and the helper is what every plate's harness row calls"; this is the
/// smallest piece of it a harness can want.
///
/// The argument is a **premultiplied** pixel because that is what
/// [`Pixmap::pixels`] yields; the demultiply happens here, so a caller cannot
/// forget it.
#[must_use]
pub fn luma(pixel: PremultipliedColorU8) -> f64 {
    let colour = pixel.demultiply();
    LUMA[0] * f64::from(colour.red())
        + LUMA[1] * f64::from(colour.green())
        + LUMA[2] * f64::from(colour.blue())
}

/// Luminance of every pixel, row-major, on 0–255 sRGB codes.
#[must_use]
pub fn luma_plane(pixmap: &Pixmap) -> Vec<f64> {
    pixmap.pixels().iter().copied().map(luma).collect()
}

/// The median of a sample, by sorting.
///
/// An even count takes the mean of the two middle values, which is the
/// ordinary definition and matters here because a 512² fast-set render has an
/// even block count more often than not.
fn median(values: &mut [f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_unstable_by(f64::total_cmp);
    let middle = values.len() / 2;
    if values.len() % 2 == 1 {
        values[middle]
    } else {
        0.5 * (values[middle - 1] + values[middle])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::Color;

    fn filled(size: u32, colour: Color) -> Pixmap {
        let mut pixmap = Pixmap::new(size, size).expect("a canvas");
        pixmap.fill(colour);
        pixmap
    }

    #[test]
    fn the_block_edge_is_the_documented_ladder() {
        assert_eq!(block_edge(2048), 16);
        assert_eq!(block_edge(1024), 8);
        assert_eq!(block_edge(512), 4);
        // The floor bites below 512, which cannot happen through `RenderOpts`
        // but must not divide by zero if it ever does.
        assert_eq!(block_edge(256), MIN_BLOCK);
        assert_eq!(block_edge(0), MIN_BLOCK);
        assert_eq!(block_edge(8192), 64);
    }

    #[test]
    fn a_flat_plate_measures_zero_and_a_hundred_percent() {
        let pixmap = filled(512, Color::from_rgba8(30, 40, 50, 255));
        let flatness = measure_plate(&pixmap, RenderOpts::new(512, false), FurnitureMode::None);
        assert_eq!(flatness.median_sigma.to_bits(), 0.0_f64.to_bits());
        assert_eq!(flatness.flat_percent.to_bits(), 100.0_f64.to_bits());
        assert!(flatness.blocks > 100, "{} blocks", flatness.blocks);
        assert_eq!(flatness.block_edge, 4);
    }

    /// A checkerboard at the block scale: every block holds both values, so
    /// every block's σ is exactly half the difference.
    #[test]
    fn a_two_value_checkerboard_measures_the_arithmetic_answer() {
        let size = 512_u32;
        let mut pixmap = Pixmap::new(size, size).expect("a canvas");
        for (index, pixel) in pixmap.pixels_mut().iter_mut().enumerate() {
            let x = index % size as usize;
            let value = if x % 2 == 0 { 0 } else { 200 };
            *pixel = PremultipliedColorU8::from_rgba(value, value, value, 255).expect("opaque");
        }
        let flatness = measure_plate(&pixmap, RenderOpts::new(512, false), FurnitureMode::None);
        // Half the pixels at Y = 0 and half at Y = 200 gives σ = 100 exactly.
        assert!(
            (flatness.median_sigma - 100.0).abs() < 1e-9,
            "median σ {}",
            flatness.median_sigma
        );
        assert_eq!(flatness.flat_percent.to_bits(), 0.0_f64.to_bits());
    }

    #[test]
    fn luminance_is_rec_709_on_srgb_codes_and_not_linear_light() {
        // A mid-grey and a saturated green, whose luma differs by a factor of
        // three between the two conventions — the discrepancy §11.11.1 exists
        // to close.
        let green = filled(512, Color::from_rgba8(0, 255, 0, 255));
        let flat = measure_plate(&green, RenderOpts::new(512, false), FurnitureMode::None);
        assert!(
            flat.median_sigma < 1e-9,
            "a flat green is still flat: {}",
            flat.median_sigma
        );

        let mut pixmap = Pixmap::new(512, 512).expect("a canvas");
        for (index, pixel) in pixmap.pixels_mut().iter_mut().enumerate() {
            *pixel = if index % 2 == 0 {
                PremultipliedColorU8::from_rgba(0, 0, 0, 255).expect("opaque")
            } else {
                PremultipliedColorU8::from_rgba(0, 255, 0, 255).expect("opaque")
            };
        }
        let measured = measure_plate(&pixmap, RenderOpts::new(512, false), FurnitureMode::None);
        // Rec.709 on codes: half at 0, half at 0.7152 × 255 = 182.4, so
        // σ = 91.2. Under linear light the same pair would give a different
        // number entirely.
        assert!(
            (measured.median_sigma - 91.188).abs() < 1e-2,
            "median σ {}",
            measured.median_sigma
        );
    }

    #[test]
    fn the_band_region_excludes_the_furniture() {
        // A canvas that is flat above the band and violently varied inside it:
        // under the `Band` rule the measurement must not see the band at all.
        let size = 512_u32;
        let mut pixmap = Pixmap::new(size, size).expect("a canvas");
        let band_top = (f64::from(size) * 0.9) as usize;
        for (index, pixel) in pixmap.pixels_mut().iter_mut().enumerate() {
            let y = index / size as usize;
            let value = if y >= band_top {
                if index % 2 == 0 {
                    0
                } else {
                    255
                }
            } else {
                80
            };
            *pixel = PremultipliedColorU8::from_rgba(value, value, value, 255).expect("opaque");
        }
        let banded = measure_plate(&pixmap, RenderOpts::new(512, true), FurnitureMode::Band);
        assert!(
            banded.median_sigma < 1e-9,
            "the band leaked into the metric: {}",
            banded.median_sigma
        );
        // …whereas the full-bleed rule does see it, which is what makes the
        // per-mode region a real decision rather than a formality.
        let full = measure_plate(&pixmap, RenderOpts::new(512, false), FurnitureMode::None);
        assert!(full.flat_percent < 100.0);
    }

    #[test]
    fn a_degenerate_canvas_measures_nothing_rather_than_panicking() {
        let tiny = Pixmap::new(3, 3).expect("a canvas");
        let flatness = measure(
            &tiny,
            ContentRect {
                x: 0.0,
                y: 0.0,
                width: 3.0,
                height: 3.0,
            },
        );
        assert_eq!(flatness.blocks, 0);
        assert_eq!(flatness.median_sigma.to_bits(), 0.0_f64.to_bits());
        let flatness = measure(
            &tiny,
            ContentRect {
                x: f64::NAN,
                y: 0.0,
                width: -5.0,
                height: 1.0,
            },
        );
        assert_eq!(flatness.blocks, 0);
    }

    /// A canvas that differs from its ground on a known count of pixels by a
    /// known amount measures exactly that (§11.11.5).
    ///
    /// The arithmetic is the assertion: on a 512² canvas the `None` content
    /// rectangle is the 1.5% inset — `ceil(7.68) = 8` to `floor(504.32) = 504`
    /// on both axes, so 496 × 496 = 246,016 pixels — and one row of 496 pixels
    /// lifted by 10 codes of green (`0.7152 × 10 = 7.152`) is 496/246,016 =
    /// 0.2016% coverage at depth 7.152.
    ///
    /// Mutation: dropping the `.abs()` from the per-pixel difference — the
    /// obvious way to write it, and one that makes the instrument blind to a
    /// plate that got *darker* — leaves this test green (the mark here is
    /// brighter than its ground) and fails
    /// `ink_is_two_sided_because_a_plate_can_get_darker_or_brighter`, which is
    /// why that one exists as well.
    #[test]
    fn ink_is_the_count_and_the_mean_depth_over_the_content_rectangle() {
        let ground = filled(512, Color::from_rgba8(20, 30, 40, 255));
        let mut drawn = ground.clone();
        let row = 200_usize;
        for x in 0..512_usize {
            drawn.pixels_mut()[row * 512 + x] =
                PremultipliedColorU8::from_rgba(20, 40, 40, 255).expect("opaque");
        }
        let ink = measure_ink_plate(
            &drawn,
            &ground,
            RenderOpts::new(512, false),
            FurnitureMode::None,
        );
        assert_eq!(ink.pixels, 496 * 496);
        // 496 of the row's 512 pixels are inside the inset rectangle.
        assert!(
            (ink.coverage - 100.0 * 496.0 / 246_016.0).abs() < 1e-9,
            "coverage {}",
            ink.coverage
        );
        assert!((ink.depth - 7.152).abs() < 1e-9, "depth {}", ink.depth);

        // …and the region is the plate's, not the canvas: the same row drawn
        // where only the furniture can see it is not ink.
        let mut outside = ground.clone();
        for x in 0..512_usize {
            outside.pixels_mut()[x] =
                PremultipliedColorU8::from_rgba(20, 40, 40, 255).expect("opaque");
        }
        let ink = measure_ink_plate(
            &outside,
            &ground,
            RenderOpts::new(512, false),
            FurnitureMode::None,
        );
        assert_eq!(ink.coverage.to_bits(), 0.0_f64.to_bits());
        assert_eq!(ink.depth.to_bits(), 0.0_f64.to_bits());
        assert_eq!(ink.pixels, 496 * 496);
    }

    /// The threshold is `>= 2` codes, and it is what makes a dithered ground
    /// cancel instead of counting (§11.11.5).
    ///
    /// Mutation: `INK_CODES` at 1.0 counts the ±1-code row as ink too, and
    /// this test says so — *"one row of two, not two rows or none:
    /// 0.4032258064516129"* — which is the failure a plate whose ground
    /// carries a ±0.5-code dither would see on every row of its freeze.
    #[test]
    fn a_pixel_one_code_from_the_ground_is_not_ink() {
        let ground = filled(512, Color::from_rgba8(60, 60, 60, 255));
        let mut drawn = ground.clone();
        for x in 0..512_usize {
            // ΔY = 1.0 exactly: below the threshold, above zero.
            drawn.pixels_mut()[200 * 512 + x] =
                PremultipliedColorU8::from_rgba(61, 61, 61, 255).expect("opaque");
            // ΔY = 2.0 exactly: the boundary is inclusive.
            drawn.pixels_mut()[300 * 512 + x] =
                PremultipliedColorU8::from_rgba(62, 62, 62, 255).expect("opaque");
        }
        let ink = measure_ink_plate(
            &drawn,
            &ground,
            RenderOpts::new(512, false),
            FurnitureMode::None,
        );
        assert!(
            (ink.coverage - 100.0 * 496.0 / 246_016.0).abs() < 1e-9,
            "one row of two, not two rows or none: {}",
            ink.coverage
        );
        assert!((ink.depth - 2.0).abs() < 1e-9, "depth {}", ink.depth);
    }

    /// Two-sided by construction: ink that got *paler* and ink that got
    /// *darker* both register (§11.11.5).
    ///
    /// This is the half the flatness pair cannot express — `F` moved the wrong
    /// way on murmuration's featureless-blob regression and the gate read that
    /// as an improvement — so the absolute value is load-bearing rather than
    /// tidy.
    ///
    /// Mutation: `(drawn - bare)` without `.abs()` never counts the dark
    /// mark, because `-10.0 >= 2.0` is false, and the two sides stop agreeing:
    /// *"assertion failed: (dark.coverage - bright.coverage).abs() < 1e-12"*.
    #[test]
    fn ink_is_two_sided_because_a_plate_can_get_darker_or_brighter() {
        let ground = filled(512, Color::from_rgba8(128, 128, 128, 255));
        let mut darker = ground.clone();
        let mut brighter = ground.clone();
        for x in 0..512_usize {
            darker.pixels_mut()[200 * 512 + x] =
                PremultipliedColorU8::from_rgba(118, 118, 118, 255).expect("opaque");
            brighter.pixels_mut()[200 * 512 + x] =
                PremultipliedColorU8::from_rgba(138, 138, 138, 255).expect("opaque");
        }
        let opts = RenderOpts::new(512, false);
        let dark = measure_ink_plate(&darker, &ground, opts, FurnitureMode::None);
        let bright = measure_ink_plate(&brighter, &ground, opts, FurnitureMode::None);
        assert!((dark.coverage - bright.coverage).abs() < 1e-12);
        assert!((dark.depth - bright.depth).abs() < 1e-12);
        assert!((dark.depth - 10.0).abs() < 1e-9, "depth {}", dark.depth);
    }

    /// A ground that is the render measures no ink at all — the degenerate
    /// answer, stated so a harness can assert against it.
    #[test]
    fn a_render_against_itself_has_no_ink() {
        let pixmap = filled(512, Color::from_rgba8(10, 20, 30, 255));
        let ink = measure_ink_plate(
            &pixmap,
            &pixmap,
            RenderOpts::new(512, false),
            FurnitureMode::None,
        );
        assert_eq!(ink.coverage.to_bits(), 0.0_f64.to_bits());
        assert_eq!(ink.depth.to_bits(), 0.0_f64.to_bits());
        assert!(ink.pixels > 0, "the region is not empty: {}", ink.pixels);
    }

    /// Two renders of different shapes are not a measurement, and a
    /// degenerate region is not one either.
    ///
    /// Mutation: deleting the shape guard reads the smaller plane out of
    /// bounds — *"index out of bounds: the len is 65536 but the index is
    /// 65544"* — which is a panic in a harness rather than a verdict.
    #[test]
    fn a_mismatched_or_degenerate_pair_measures_nothing_rather_than_panicking() {
        let big = filled(512, Color::from_rgba8(0, 0, 0, 255));
        let small = filled(256, Color::from_rgba8(255, 255, 255, 255));
        let ink = measure_ink_plate(
            &big,
            &small,
            RenderOpts::new(512, false),
            FurnitureMode::None,
        );
        assert_eq!(ink, Ink::empty());

        let tiny = Pixmap::new(3, 3).expect("a canvas");
        let ink = measure_ink(
            &tiny,
            &tiny,
            ContentRect {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 3.0,
            },
        );
        assert_eq!(ink, Ink::empty());
        let ink = measure_ink(
            &tiny,
            &tiny,
            ContentRect {
                x: f64::NAN,
                y: 0.0,
                width: -5.0,
                height: 1.0,
            },
        );
        assert_eq!(ink, Ink::empty());
    }

    /// The band region rule is the flatness pair's, on both instruments: the
    /// furniture is not ink (§11.11.1's content region, §11.11.5's "measured
    /// over the plate's own content rectangle for its `FurnitureMode`").
    ///
    /// Mutation: measuring over the whole canvas instead — which is what
    /// murmuration's plate-local instrument did before this moved into the
    /// shared helper — counts the band: *"the band leaked into the ink metric:
    /// 10.15625"*.
    #[test]
    fn the_band_region_excludes_the_furniture_from_the_ink_too() {
        let size = 512_usize;
        let ground = filled(512, Color::from_rgba8(70, 70, 70, 255));
        let mut drawn = ground.clone();
        // Ink drawn only inside the bottom 10% — the band's own territory.
        let band_top = (512.0_f64 * 0.9) as usize;
        for y in band_top..size {
            for x in 0..size {
                drawn.pixels_mut()[y * size + x] =
                    PremultipliedColorU8::from_rgba(200, 200, 200, 255).expect("opaque");
            }
        }
        let banded = measure_ink_plate(
            &drawn,
            &ground,
            RenderOpts::new(512, true),
            FurnitureMode::Band,
        );
        assert!(
            banded.coverage.to_bits() == 0.0_f64.to_bits(),
            "the band leaked into the ink metric: {}",
            banded.coverage
        );
        // …and the full-bleed rule does see part of it, which is what makes
        // the per-mode region a decision rather than a formality.
        let full = measure_ink_plate(
            &drawn,
            &ground,
            RenderOpts::new(512, false),
            FurnitureMode::None,
        );
        assert!(full.coverage > 0.0, "coverage {}", full.coverage);
    }

    #[test]
    fn the_median_is_the_ordinary_one() {
        assert_eq!(median(&mut []).to_bits(), 0.0_f64.to_bits());
        assert_eq!(median(&mut [3.0]).to_bits(), 3.0_f64.to_bits());
        assert_eq!(median(&mut [3.0, 1.0]).to_bits(), 2.0_f64.to_bits());
        assert_eq!(median(&mut [5.0, 1.0, 3.0]).to_bits(), 3.0_f64.to_bits());
        assert_eq!(
            median(&mut [4.0, 1.0, 3.0, 2.0]).to_bits(),
            2.5_f64.to_bits()
        );
    }
}
