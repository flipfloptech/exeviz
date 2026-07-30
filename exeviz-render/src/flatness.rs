//! The flatness metric (design §11.11.1) — the shared helper every plate's
//! harness row calls.
//!
//! > The measurement that diagnosed the rejected tapestry, promoted to a
//! > **per-plate regression test**. Its job is to notice that a plate got
//! > flatter, not to decide whether a plate is good.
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
//! It reads a finished pixmap and returns two numbers. It is compiled into the
//! library so that both the render crate's tests and the CLI's harness call
//! the *same* code — a metric with two implementations is a metric with two
//! answers — and it is outside `FOUNDATION_VERSION`'s blast radius by
//! construction, because no plate calls it.

use tiny_skia::Pixmap;

use crate::canvas::{ContentRect, Layout};
use crate::plate::{FurnitureMode, RenderOpts, REFERENCE_SIZE};

/// Block edge at the 2048² reference canvas, in pixels (§11.11.1).
pub const REFERENCE_BLOCK: f64 = 16.0;

/// Smallest block edge, in pixels — 4 px, which is what 512² gives.
pub const MIN_BLOCK: u32 = 4;

/// The σ below which a block counts toward `F` (§11.11.1).
pub const FLAT_SIGMA: f64 = 4.0;

/// Rec. 709 luminance coefficients, applied to **sRGB codes** (§11.11.1).
pub const LUMA: [f64; 3] = [0.2126, 0.7152, 0.0722];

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

/// Luminance of every pixel, row-major, on 0–255 sRGB codes.
fn luma_plane(pixmap: &Pixmap) -> Vec<f64> {
    pixmap
        .pixels()
        .iter()
        .map(|pixel| {
            let colour = pixel.demultiply();
            LUMA[0] * f64::from(colour.red())
                + LUMA[1] * f64::from(colour.green())
                + LUMA[2] * f64::from(colour.blue())
        })
        .collect()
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
    use tiny_skia::{Color, PremultipliedColorU8};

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
