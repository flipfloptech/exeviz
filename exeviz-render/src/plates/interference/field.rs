//! The complex field sum (design §7.6, §12.2, §12.3).
//!
//! ```text
//! psi(x) = Σ_i  A_i · G_i(x) · exp( i·( k_i·|x − p_i| + φ_i ) ) / (|x − p_i| + r₀)
//! ```
//!
//! with `φ_i = 0` for every emitter, `G_i` a cardioid pointing at the canvas
//! centre and never above 1.0, and `r₀` = [`R0_PX`](super::source::R0_PX)
//! reference pixels.
//!
//! # Cost, and the three things that make it tractable
//!
//! This is `O(pixels × emitters)` — **12.6 G inner iterations at 2048²** — the
//! only super-linear-in-pixels term in the twelve (§12.2), and the reason the
//! plate is `CostClass::Slow`. Three decisions pay for it:
//!
//! 1. A 16,384-entry cos/sin table indexed by integer wrap, so there is no
//!    transcendental in the inner loop. 2^14 entries is 0.38 mrad of phase
//!    quantisation, far below anything eight bits can show.
//! 2. **32×32 pixel tiling with the emitter loop outermost**, so one emitter's
//!    constants stay in registers across 1,024 pixels and the accumulator tile
//!    (8 KiB) stays in L1.
//! 3. [`BANDS`] row bands over `std::thread::scope`.
//!
//! # Why the split cannot change a pixel, and why that is not obvious
//!
//! Summing a complex field is a **reduction**, and floating-point reductions
//! are order-dependent: `(a+b)+c` and `a+(b+c)` differ in the last bits. The
//! fix is not a tolerance, it is a fixed order — and the order is fixed by
//! partitioning the **output** rather than the reduction:
//!
//! * every pixel belongs to exactly one band, and a band is a contiguous run
//!   of whole rows, so no pixel's sum is split across threads;
//! * inside a band a pixel accumulates emitters in one canonical
//!   address-ascending pass, whatever tile it lands in, because the tile loop
//!   is outside the emitter loop only in *space*, never in *sequence*;
//! * the trig table is built once, before the split, from `libm`.
//!
//! So the number of bands is a scheduling parameter and nothing else, which is
//! what [`sum`] takes it as. §11.8.1 rule 7 requires the plate to prove that
//! rather than assert it, and
//! `the_split_across_row_bands_cannot_change_a_pixel` renders one subject at
//! 1, 3, 7, 8 and 64 bands and byte-compares — the property §11.4's harness
//! checks across *processes*, checked here across *partitions*, because
//! §11.4 varies `RAYON_NUM_THREADS` and this plate never reads it (reading it
//! would be ambient authority and is banned outright, §6.2).

use super::source::Emitter;

/// Trig table size, as a power of two so the index is an integer AND.
const TRIG_BITS: u32 = 14;

/// Entries in the cos/sin table.
pub const TRIG_N: usize = 1 << TRIG_BITS;

/// Mask that wraps a phase index into the table.
const TRIG_MASK: i32 = (TRIG_N as i32) - 1;

/// Pixel tile edge for the emitter-outermost accumulation loop.
pub const TILE: u32 = 32;

/// Row bands the field sum is split across.
///
/// Six because §7.6's "~30 s at 2048²" is quoted on six threads. It is a
/// *scheduling* constant and nothing else — see the module docs for why the
/// split cannot change a pixel, and
/// `the_split_across_row_bands_cannot_change_a_pixel` for the proof.
pub const BANDS: usize = 6;

/// A cos/sin pair table, built once per render with `libm` (§10 mechanism 11).
#[derive(Debug, Clone)]
pub struct Trig {
    cos: Vec<f32>,
    sin: Vec<f32>,
    scale: f32,
}

impl Default for Trig {
    fn default() -> Self {
        Trig::new()
    }
}

impl Trig {
    /// Build the table.
    #[must_use]
    pub fn new() -> Self {
        let mut cos = Vec::with_capacity(TRIG_N);
        let mut sin = Vec::with_capacity(TRIG_N);
        for index in 0..TRIG_N {
            #[allow(clippy::cast_precision_loss)]
            let theta = core::f64::consts::TAU * (index as f64) / (TRIG_N as f64);
            #[allow(clippy::cast_possible_truncation)]
            cos.push(libm::cos(theta) as f32);
            #[allow(clippy::cast_possible_truncation)]
            sin.push(libm::sin(theta) as f32);
        }
        #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
        let scale = ((TRIG_N as f64) / core::f64::consts::TAU) as f32;
        Trig { cos, sin, scale }
    }

    /// `(cos φ, sin φ)` from the table, wrapping by integer AND.
    #[must_use]
    pub fn at(&self, phase: f32) -> (f32, f32) {
        #[allow(clippy::cast_possible_truncation)]
        let index = ((phase * self.scale) as i32 & TRIG_MASK) as usize;
        (self.cos[index], self.sin[index])
    }

    /// Worst phase quantisation, in radians — one table step.
    #[must_use]
    pub fn quantum() -> f64 {
        core::f64::consts::TAU / (TRIG_N as f64)
    }
}

/// The complex field over the canvas, interleaved `[re, im]` per pixel.
#[derive(Debug, Clone)]
pub struct FieldBuf {
    /// Canvas edge in pixels; the canvas is square.
    pub size: u32,
    /// `2 × size²` floats.
    pub data: Vec<f32>,
}

impl FieldBuf {
    /// `(Re ψ, Im ψ)` at one pixel.
    #[must_use]
    pub fn at(&self, x: u32, y: u32) -> (f32, f32) {
        let base = ((y as usize) * (self.size as usize) + (x as usize)) * 2;
        (self.data[base], self.data[base + 1])
    }

    /// `|ψ|` at every pixel, in row-major order.
    #[must_use]
    pub fn magnitude(&self) -> Vec<f32> {
        self.data
            .chunks_exact(2)
            .map(|pair| (pair[0] * pair[0] + pair[1] * pair[1]).sqrt())
            .collect()
    }
}

/// **Is this field speckle?** — two statistics with exact predictions for the
/// answer "yes" (§7.6, §11.8.1 rules 1 and 4).
///
/// A fully developed Gaussian speckle field has a circular-Gaussian complex
/// amplitude, so its intensity `I = |ψ|²` is *exponentially* distributed, and
/// two consequences of that are numbers rather than impressions:
///
/// * **contrast** `σ(I)/⟨I⟩` is exactly **1**;
/// * the brightest 1% of pixels carry exactly `(1 + ln 100)·0.01` =
///   **5.605%** of the light, since `E[I·1{I>x}]/E[I] = (1 + x/μ)·e^(−x/μ)`.
///
/// A caustic field is the opposite object: the light is concentrated onto the
/// folds, so the share is far above 5.6% and the contrast far above 1.
/// Both are measured **locally**, in blocks, and that is §11.8.1 rule 6 rather
/// than a detail: a contrast taken over the whole disc is a statistic of the
/// illumination envelope as much as of the texture, and every process that
/// varies the envelope — the cardioid, the wobble carrying the source curve
/// through the middle, the `1/(r + r₀)` spreading — would move it. Inside one
/// block the envelope is nearly constant, so the median block is a statistic
/// of the texture. The two singular confounds are excluded by construction:
/// no block that contains an emitter, or a pixel within
/// [`SPECKLE_EXCLUSION_PX`] reference pixels of one, is counted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Speckle {
    /// Median over blocks of the block's `σ(I)/⟨I⟩`. Exactly 1 for fully
    /// developed speckle.
    pub contrast: f64,
    /// The same statistic over every sampled pixel at once, envelope
    /// included — reported so the difference between the two is visible
    /// rather than asserted.
    pub global_contrast: f64,
    /// Share of the total intensity carried by the brightest 1% of the
    /// sampled pixels, as a percentage. 5.605 for fully developed speckle.
    pub top_share: f64,
    /// How many blocks survived the exclusion.
    pub blocks: usize,
    /// How many pixels were sampled.
    pub pixels: usize,
}

/// The contrast statistic for [`Speckle`]'s prediction: 1 exactly.
pub const SPECKLE_CONTRAST: f64 = 1.0;

/// The brightest-1% share for [`Speckle`]'s prediction, as a percentage.
pub const SPECKLE_TOP_SHARE: f64 = 5.605;

/// The disc [`speckle`] measures over, as a fraction of the half-canvas: the
/// interior, where §7.6 says the caustic web lives.
pub const SPECKLE_DISC: f64 = 0.40;

/// Block edge for the local contrast, in **reference** pixels.
///
/// 32 px is ~5 fringes across a block at the shipped wavenumbers, which is
/// enough samples for a ratio of moments and small enough that the
/// illumination envelope is nearly flat inside it.
pub const SPECKLE_BLOCK_PX: f64 = 32.0;

/// How far from an emitter a pixel must be to be counted, in reference pixels:
/// three times the `r₀` softening length.
pub const SPECKLE_EXCLUSION_PX: f64 = 3.0 * super::source::R0_PX;

/// Measure [`Speckle`] over the centred [`SPECKLE_DISC`], in
/// [`SPECKLE_BLOCK_PX`] blocks, excluding everything within
/// [`SPECKLE_EXCLUSION_PX`] of an emitter.
#[must_use]
pub fn speckle(field: &FieldBuf, emitters: &[Emitter]) -> Speckle {
    let side = field.size as usize;
    let scale = f64::from(field.size) / f64::from(crate::plate::REFERENCE_SIZE);
    #[allow(clippy::cast_precision_loss)]
    let half = (side as f64) * 0.5;
    let reach = half * SPECKLE_DISC;
    let reach2 = reach * reach;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let block = ((SPECKLE_BLOCK_PX * scale).round() as usize).max(2);
    let exclusion = SPECKLE_EXCLUSION_PX * scale;

    // A per-pixel exclusion mask, stamped once per emitter rather than tested
    // per pixel: `O(emitters × exclusion²)` instead of `O(pixels × emitters)`.
    let mut excluded = vec![false; side * side];
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let radius = exclusion.ceil() as i64;
    for emitter in emitters {
        #[allow(clippy::cast_possible_truncation)]
        let (ex, ey) = (f64::from(emitter.x), f64::from(emitter.y));
        #[allow(clippy::cast_possible_truncation)]
        let (cx, cy) = (ex.floor() as i64, ey.floor() as i64);
        for y in (cy - radius).max(0)..=(cy + radius).min(side as i64 - 1) {
            for x in (cx - radius).max(0)..=(cx + radius).min(side as i64 - 1) {
                #[allow(clippy::cast_precision_loss)]
                let dx = (x as f64) + 0.5 - ex;
                #[allow(clippy::cast_precision_loss)]
                let dy = (y as f64) + 0.5 - ey;
                if dx * dx + dy * dy <= exclusion * exclusion {
                    #[allow(clippy::cast_sign_loss)]
                    let index = (y as usize) * side + (x as usize);
                    excluded[index] = true;
                }
            }
        }
    }

    let mut all: Vec<f64> = Vec::new();
    let mut contrasts: Vec<f64> = Vec::new();
    let mut by = 0_usize;
    while by + block <= side {
        let mut bx = 0_usize;
        while bx + block <= side {
            let mut sum = 0.0_f64;
            let mut square = 0.0_f64;
            let mut count = 0_usize;
            let mut usable = true;
            for y in by..by + block {
                for x in bx..bx + block {
                    #[allow(clippy::cast_precision_loss)]
                    let dx = (x as f64) + 0.5 - half;
                    #[allow(clippy::cast_precision_loss)]
                    let dy = (y as f64) + 0.5 - half;
                    if dx * dx + dy * dy > reach2 {
                        usable = false;
                        break;
                    }
                    if excluded[y * side + x] {
                        usable = false;
                        break;
                    }
                    #[allow(clippy::cast_possible_truncation)]
                    let (re, im) = field.at(x as u32, y as u32);
                    let intensity = f64::from(re) * f64::from(re) + f64::from(im) * f64::from(im);
                    sum += intensity;
                    square += intensity * intensity;
                    count += 1;
                    all.push(intensity);
                }
                if !usable {
                    break;
                }
            }
            if usable && count > 1 {
                #[allow(clippy::cast_precision_loss)]
                let countf = count as f64;
                let mean = sum / countf;
                let variance = (square / countf - mean * mean).max(0.0);
                if mean > 0.0 {
                    contrasts.push(libm::sqrt(variance) / mean);
                }
            } else {
                all.truncate(all.len() - count);
            }
            bx += block;
        }
        by += block;
    }

    let pixels = all.len();
    if pixels == 0 || contrasts.is_empty() {
        return Speckle {
            contrast: 0.0,
            global_contrast: 0.0,
            top_share: 0.0,
            blocks: 0,
            pixels,
        };
    }
    #[allow(clippy::cast_precision_loss)]
    let countf = pixels as f64;
    let total: f64 = all.iter().sum();
    let mean = total / countf;
    let variance = all
        .iter()
        .map(|value| (value - mean) * (value - mean))
        .sum::<f64>()
        / countf;
    all.sort_by(f64::total_cmp);
    let top = (pixels / 100).max(1);
    let tail: f64 = all[pixels - top..].iter().sum();
    contrasts.sort_by(f64::total_cmp);

    Speckle {
        contrast: contrasts[contrasts.len() / 2],
        global_contrast: if mean > 0.0 {
            libm::sqrt(variance) / mean
        } else {
            0.0
        },
        top_share: if total > 0.0 {
            100.0 * tail / total
        } else {
            0.0
        },
        blocks: contrasts.len(),
        pixels,
    }
}

/// Sum the field over a `size²` canvas, split across `bands` row bands.
///
/// `bands` is a scheduling parameter; see the module docs.
#[must_use]
pub fn sum(size: u32, emitters: &[Emitter], bands: usize) -> FieldBuf {
    let side = size as usize;
    let mut data = vec![0.0_f32; side * side * 2];
    if emitters.is_empty() {
        return FieldBuf { size, data };
    }
    let trig = Trig::new();
    let scale = f64::from(size) / f64::from(crate::plate::REFERENCE_SIZE);
    #[allow(clippy::cast_possible_truncation)]
    let r0 = (super::source::R0_PX * scale) as f32;

    let stride = side * 2;
    let rows_per = (side.div_ceil(bands.max(1))).max(1);
    std::thread::scope(|scope| {
        for (index, chunk) in data.chunks_mut(rows_per * stride).enumerate() {
            let trig = &trig;
            scope.spawn(move || {
                #[allow(clippy::cast_possible_truncation)]
                let y0 = (index * rows_per) as u32;
                #[allow(clippy::cast_possible_truncation)]
                let rows = (chunk.len() / stride) as u32;
                band(chunk, size, y0, rows, emitters, r0, trig);
            });
        }
    });

    FieldBuf { size, data }
}

/// One band of rows: `[y0, y0 + rows)`, tiled 32×32 with the emitter loop
/// outermost.
fn band(
    out: &mut [f32],
    width: u32,
    y0: u32,
    rows: u32,
    emitters: &[Emitter],
    r0: f32,
    trig: &Trig,
) {
    let stride = (width as usize) * 2;
    let mut tile = vec![0.0_f32; (TILE as usize) * (TILE as usize) * 2];

    let mut ty = 0_u32;
    while ty < rows {
        let th = TILE.min(rows - ty);
        let mut tx = 0_u32;
        while tx < width {
            let tw = TILE.min(width - tx);
            let cells = (tw as usize) * (th as usize) * 2;
            tile[..cells].fill(0.0);

            for emitter in emitters {
                let (ex, ey, k, amp, nx, ny) = (
                    emitter.x,
                    emitter.y,
                    emitter.k,
                    emitter.amp,
                    emitter.nx,
                    emitter.ny,
                );
                for row in 0..th {
                    #[allow(clippy::cast_precision_loss)]
                    let y = (y0 + ty + row) as f32 + 0.5;
                    let dy = y - ey;
                    let dy2 = dy * dy;
                    let base = (row as usize) * (tw as usize) * 2;
                    for col in 0..tw {
                        #[allow(clippy::cast_precision_loss)]
                        let x = (tx + col) as f32 + 0.5;
                        let dx = x - ex;
                        let r = (dx * dx + dy2).sqrt();
                        let inv = 1.0 / (r + r0);
                        // G_i: the cardioid (1 + cos θ)/2, θ measured from the
                        // emitter's axis toward the canvas centre. Never above
                        // 1.0 — past it everything concentrates inward and the
                        // interior saturates into a flat coloured silhouette.
                        let gain = 0.5 + 0.5 * ((dx * nx + dy * ny) * inv);
                        let a = amp * inv * gain.max(0.0);
                        let (cos, sin) = trig.at(k * r);
                        let slot = base + (col as usize) * 2;
                        tile[slot] += a * cos;
                        tile[slot + 1] += a * sin;
                    }
                }
            }

            for row in 0..th {
                let from = (row as usize) * (tw as usize) * 2;
                let to = ((ty + row) as usize) * stride + (tx as usize) * 2;
                let width = (tw as usize) * 2;
                out[to..to + width].copy_from_slice(&tile[from..from + width]);
            }
            tx += TILE;
        }
        ty += TILE;
    }
}
