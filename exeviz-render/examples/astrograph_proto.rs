//! §7.16's astrograph, as a **prototype**: the orrery's sky with its ink
//! replaced by light, and §7.16.6's join test — plus a third condition — run on
//! the result.
//!
//! ```text
//! exeviz features /usr/bin/ls --out /tmp/astro/ls.json
//! cargo run --release --example astrograph_proto -- /tmp/astro/ls.json gallery/v2 2048
//! cargo run --release --example astrograph_proto -- /tmp/astro/ls.json /tmp/out 2048 flow
//! cargo run --release --example astrograph_proto -- /tmp/astro/ls.json /tmp/out 2048 sweep
//! cargo run --release --example astrograph_proto -- /tmp/astro/ls.json /tmp/out 2048 score a.png b.png
//! ```
//!
//! This is PR 33a and it is **not a plate**. Nothing is registered, no golden
//! is cut, no version moves, nothing under `src/` is touched.
//!
//! # Round 2, and what round 1 got wrong
//!
//! Round 1 passed the gate and failed the picture: a posterised camouflage
//! disc with glitter on it. The diagnosis was not banding. **The orrery's tone
//! field is a stipple density map** — smooth, low-frequency and blobby by
//! construction, because an engraver's halftone wants it that way — and
//! recolouring a blobby field cannot produce a nebula, because gas looks like
//! gas by being *turbulent*: stretched and folded into filaments across many
//! scales.
//!
//! Four changes, and every one of them moves measured material rather than
//! inventing any:
//!
//! 1. **Filaments by advection.** The emission field is carried through the
//!    plate's own divergence-free flow ([`field::noise`]'s `Curl`, §7.8 stage
//!    3) for [`FIELD_ADVECTION`] units of time rather than the warp's one. The
//!    flow is **area-preserving**, so it moves the field without creating any
//!    of it: a bright filament is high-entropy material that has been stirred,
//!    and the histogram of the field is unchanged to the precision of the
//!    integrator. This is the opposite of the caustics §7.8 rejected, where a
//!    compressing map manufactured density. The fold area and `det J` are
//!    measured at every integration time in the `flow` mode.
//! 2. **Dynamic range**, from `archive/proto-nebula`, which is the half of the
//!    photograph round 1 lacked: an `asinh` stretch with its knee at the 55th
//!    percentile mixed with a log-histogram equalisation, a deepening
//!    exponent, two wide haze blurs, additive compositing in linear light and
//!    a filmic `1 − exp(−exposure · x)` shoulder. Every one of those is a
//!    **monotone** map of the measured tone, so the ordering §7.16.4 asks for
//!    survives all of it.
//! 3. **Dust lanes as absorption.** The low-entropy end of the same measured
//!    field, applied **multiplicatively**: `exp(−k · dust)` against the light
//!    the haze has spread from its neighbours, so a cold table silhouettes
//!    against the glow behind it. This needs no depth order and so is not the
//!    extinction §7.16.3 cut: absorption inside one emissive layer is a
//!    product, not a sort.
//! 4. **The two known defects.** Hue is dithered across the entropy curve's
//!    quantisation rather than read straight off `values_q`, and the
//!    diffraction vanes are gauged to a *fraction* of the star population
//!    (§7.2.3 tier 1) instead of §7.16.7's fixed 256, which on a 327-star sky
//!    spiked four fifths of it.
//!
//! **Nothing here adds fractal noise, turbulence textures or any invented
//! field as nebulosity.** The only noise in this program is the plate's flow
//! (which transports and does not emit), the ground grain (§7.2.1's dark is
//! not a hole) and the hue dither (which is sub-quantum and centred). Every
//! luminous thing on the sheet is the measured field, moved or tone-mapped.
//!
//! # What is copied, and why copying is the right move here
//!
//! §7.16.1's promotion into `field::sky` is PR 33b and has to be proved
//! pixel-neutral for the orrery first, so this prototype **copies** the four
//! projection stages, the tone field, the star statistic and the clustering
//! out of `plates/orrery/` rather than refactoring them.
//!
//! # The gate
//!
//! * **A**, the decider (§7.16.6): 64 equal-area patches, each patch's mean
//!   colour over its inked pixels, renormalised to a common luminance, median
//!   pairwise distance in sRGB code values, bar 6 on three of four subjects.
//! * **B**, the wiring assertion: the hue channel's between-patch variance
//!   share must beat a spatially permuted render by 25 points.
//! * **C**, new this round, because A passed a camouflage disc 4 of 4 and
//!   cannot see posterisation: the share of the disc lying in **flat
//!   plateaus**, a plateau being a pixel whose 3 × 3 luminance neighbourhood
//!   spans less than the two sRGB codes this document already uses as the
//!   boundary of what a reader can see.

use exeviz_core::features::{
    BinaryFormat, ByteClass, CallTarget, ClassRun, EntropyCurve, Features, Function, Thunk,
};
use exeviz_render::field::hilbert;
use exeviz_render::field::light::{srgb_to_linear, Rgb, SrgbEncoder};
use exeviz_render::field::noise::{fold_unit, Curl, Noise};
use exeviz_render::flatness;
use exeviz_render::plate::{
    CapReport, CostClass, FurnitureMode, Plate, RenderError, RenderOpts, RenderOutput, Tier,
    REFERENCE_SIZE,
};
use exeviz_render::seed::{LayerNoise, PlateSeeds};
use exeviz_render::AddressMap;
use palette::convert::FromColorUnclamped;
use tiny_skia::Pixmap;

// ===========================================================================
// Stages 1–4: the projection, copied from `plates/orrery/project.rs`
// ===========================================================================

/// Hilbert order of the fold (§7.8 stage 2): a 4096² lattice.
const FOLD_ORDER: u32 = 12;

/// Lattice side, `2^FOLD_ORDER`.
const FOLD_SIDE: u64 = 1 << FOLD_ORDER;

/// Weight of one byte of code on the offset axis (§7.8 stage 1).
const WEIGHT_CODE: f64 = 1.0;

/// Weight of one byte of table, string or padding (§7.8 stage 1).
const WEIGHT_OTHER: f64 = 0.34;

/// §7.8 stage 3's ladder, declared here rather than imported: the astrograph
/// draws the same *construction* on its own field (§7.16.1).
const WARP: Curl = Curl {
    displacement: 0.06,
    frequency: 2.30,
    lacunarity: 3.0,
    persistence: 0.62,
    octaves: 4,
    steps: 8,
};

/// Layers in the depth stack.
///
/// Eight, chosen by the `stack` mode's measurement rather than by taste: the
/// consecutive-layer correlation table is in the notes, and eight at
/// [`LAYER_STEP`] spans the stir times round 2 rendered one at a time.
const LAYERS: usize = 8;

/// Stir-time spacing between layers, in flow units.
///
/// **Small, and that is the measurement of this round.** The `stack` mode
/// reports what a step buys: at 0.75 units consecutive layers are 21.6 px
/// apart at 2048², which is far wider than a filament, so eight of them are
/// eight independent pictures averaged — the sum keeps the coarse structure,
/// loses the fine, and because the hue channel averages too it comes out
/// pastel. At 0.1 units they are 2.9 px apart and 0.985 correlated in
/// brightness: neighbouring depths resemble each other, distant ones less so,
/// which is what a ray through a real medium meets.
const LAYER_STEP: f64 = 0.10;

/// Stir time of the **front** layer, in flow units.
///
/// Reached in coarse hops before the fine layer steps begin, so the stack sits
/// in well-stirred material without paying for the whole depth at the layer
/// step. Every layer is filamentary; none of them is the Hilbert-blocked field
/// at zero.
const FRONT_DEPTH: f64 = 4.5;

/// Coarse hop used to reach [`FRONT_DEPTH`], in flow units.
const APPROACH_STEP: f64 = 0.75;

/// Resolution reduction for the transport maps.
///
/// The flow's position map is a diffeomorphism and smooth at the pixel, so
/// interpolating *it* costs nothing visible, where interpolating the field it
/// carries would cost everything. This is what makes eight layers affordable:
/// the marching cost falls by four and the picture does not (measured — the
/// same sheet at full-resolution transports differs by a median of 0 codes and
/// a p99 of 1 code, in the notes).
const TRANSPORT_STEP: u32 = 2;

/// Octaves, frequency and amplitude of the seeded fallback's fractal
/// modulation, and the per-layer phase shift that makes the stack a volume.
const WISP_OCTAVES: u32 = 6;
const WISP_FREQUENCY: f64 = 5.0;
const WISP_AMPLITUDE: f64 = 2.8;
const WISP_EXPONENT: f64 = 2.0;
const WISP_LAYER_SHIFT: f64 = 3.1;

/// Units of time the **marks** are advected: the plate's warp, unchanged.
///
/// The stars are where the addresses are; the gas has moved. That is the one
/// place this plate departs from §7.8's "every mark passes through all four
/// stages" and it is declared rather than hidden — see the notes, and the
/// honesty row it owes.
const MARK_ADVECTION: u32 = 1;

/// Is this byte class "code" for the purpose of stage 1's weighting?
fn is_code_class(class: ByteClass) -> bool {
    matches!(
        class,
        ByteClass::Code | ByteClass::CodeUnclaimed | ByteClass::ImportStub
    )
}

/// §7.8 stage 1: the monotone piecewise-linear offset → sky map.
#[derive(Debug, Clone)]
struct Axis {
    edges: Vec<u64>,
    axis: Vec<f64>,
    code: Vec<bool>,
    file_size: u64,
}

impl Axis {
    fn build(runs: &[ClassRun], file_size: u64) -> Self {
        let file_size = file_size.max(1);
        let mut edges = Vec::with_capacity(runs.len() + 2);
        let mut code = Vec::with_capacity(runs.len() + 1);
        let mut offset = 0_u64;
        for run in runs {
            if offset >= file_size {
                break;
            }
            let len = u64::from(run.len).min(file_size - offset);
            if len == 0 {
                continue;
            }
            edges.push(offset);
            code.push(is_code_class(run.class));
            offset += len;
        }
        if offset < file_size {
            edges.push(offset);
            code.push(false);
        }
        edges.push(file_size);

        let mut cumulative = Vec::with_capacity(edges.len());
        let mut total = 0.0_f64;
        cumulative.push(0.0);
        for (index, is_code) in code.iter().enumerate() {
            let span = (edges[index + 1] - edges[index]) as f64;
            total += if *is_code { WEIGHT_CODE } else { WEIGHT_OTHER } * span;
            cumulative.push(total);
        }
        let scale = if total > 0.0 { 1.0 / total } else { 0.0 };
        let axis: Vec<f64> = cumulative.iter().map(|value| value * scale).collect();

        Axis {
            edges,
            axis,
            code,
            file_size,
        }
    }

    fn file_size(&self) -> u64 {
        self.file_size
    }

    /// Stage 1 forward: file offset → axis position in `[0, 1]`.
    fn at(&self, offset: u64) -> f64 {
        let offset = offset.min(self.file_size);
        let index = self
            .edges
            .partition_point(|edge| *edge <= offset)
            .clamp(1, self.edges.len() - 1)
            - 1;
        let (lo, hi) = (self.edges[index], self.edges[index + 1]);
        let (a, b) = (self.axis[index], self.axis[index + 1]);
        if hi <= lo {
            return a;
        }
        let fraction = (offset - lo) as f64 / (hi - lo) as f64;
        (a + (b - a) * fraction).clamp(0.0, 1.0)
    }

    /// Stage 1 inverse: axis position → the file offset under it.
    fn offset_of(&self, t: f64) -> u64 {
        let t = if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let index = self
            .axis
            .partition_point(|value| *value <= t)
            .clamp(1, self.axis.len() - 1)
            - 1;
        let (a, b) = (self.axis[index], self.axis[index + 1]);
        let (lo, hi) = (self.edges[index], self.edges[index + 1]);
        if b <= a {
            return lo;
        }
        let fraction = ((t - a) / (b - a)).clamp(0.0, 1.0);
        let span = (hi - lo) as f64;
        let step = (fraction * span) as u64;
        (lo + step).min(self.file_size.saturating_sub(1))
    }

    /// How much of the sky the three code classes earned.
    fn code_share(&self) -> f64 {
        self.code
            .iter()
            .enumerate()
            .filter(|(_, is_code)| **is_code)
            .map(|(index, _)| self.axis[index + 1] - self.axis[index])
            .sum()
    }
}

/// Stage 4: Shirley–Chiu concentric square → disc.
fn to_disc(u: f64, v: f64) -> (f64, f64) {
    let a = 2.0 * u.clamp(0.0, 1.0) - 1.0;
    let b = 2.0 * v.clamp(0.0, 1.0) - 1.0;
    if a == 0.0 && b == 0.0 {
        return (0.0, 0.0);
    }
    let quarter = core::f64::consts::FRAC_PI_4;
    let (radius, phi) = if a * a > b * b {
        (a, quarter * (b / a))
    } else {
        (b, 2.0 * quarter - quarter * (a / b))
    };
    (radius * libm::cos(phi), radius * libm::sin(phi))
}

/// Stage 4 inverted: a point of the unit disc → its square coordinates.
///
/// Derived from [`to_disc`]'s own four cases rather than lifted from a paper:
/// the published inverse assumes the opposite sign convention in the third
/// quadrant, which is the kind of detail that shows up as a reflected quarter
/// of the sky.
fn from_disc(x: f64, y: f64) -> (f64, f64) {
    let radius = (x * x + y * y).sqrt();
    if radius <= 0.0 {
        return (0.5, 0.5);
    }
    let quarter = core::f64::consts::FRAC_PI_4;
    let theta = libm::atan2(y, x);
    let (a, b) = if theta.abs() <= quarter {
        (radius, radius * theta / quarter)
    } else if theta > quarter && theta <= 3.0 * quarter {
        (
            radius * (core::f64::consts::FRAC_PI_2 - theta) / quarter,
            radius,
        )
    } else if theta < -quarter && theta >= -3.0 * quarter {
        (
            radius * (theta + core::f64::consts::FRAC_PI_2) / quarter,
            -radius,
        )
    } else {
        let phi = if theta > 0.0 {
            theta - core::f64::consts::PI
        } else {
            theta + core::f64::consts::PI
        };
        (-radius, -radius * phi / quarter)
    };
    (0.5 * (a + 1.0), 0.5 * (b + 1.0))
}

/// Stages 2–4, forward and backward, at a declared number of flow units.
#[derive(Debug, Clone, Copy)]
struct Projection {
    noise: Noise,
    warp: Curl,
}

impl Projection {
    fn new(noise: Noise) -> Self {
        Projection { noise, warp: WARP }
    }

    /// Stage 2: axis position → unit square, before the warp.
    fn fold(t: f64, jitter: (f64, f64)) -> (f64, f64) {
        let t = if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let cells = FOLD_SIDE * FOLD_SIDE;
        let scaled = t * (cells as f64);
        let index = (scaled as u64).min(cells - 1);
        let (x, y) = hilbert::d2xy(FOLD_ORDER, index);
        let side = FOLD_SIDE as f64;
        (
            (f64::from(x) + jitter.0.clamp(0.0, 1.0)) / side,
            (f64::from(y) + jitter.1.clamp(0.0, 1.0)) / side,
        )
    }

    /// The flow, run forward for `units` units of time.
    ///
    /// `Curl::advect` integrates one unit in eight midpoint steps, so `units`
    /// calls is `units` of time at the ladder's own step size — the residual
    /// per unit is the one §7.8 measured and it is not being stretched by
    /// taking longer steps.
    fn flow(&self, units: u32, x: f64, y: f64) -> (f64, f64) {
        let (mut px, mut py) = (x, y);
        for _ in 0..units {
            let (nx, ny) = self.warp.advect(self.noise, px, py);
            px = nx;
            py = ny;
        }
        (px, py)
    }

    /// The same ladder run backwards for `units` units — the inverse map.
    fn flow_back(&self, units: u32, x: f64, y: f64) -> (f64, f64) {
        let reversed = self.warp.reversed();
        let (mut px, mut py) = (x, y);
        for _ in 0..units {
            let (nx, ny) = reversed.advect(self.noise, px, py);
            px = nx;
            py = ny;
        }
        (px, py)
    }

    /// All four stages: axis position → a point on the unit disc.
    fn place(&self, units: u32, t: f64, jitter: (f64, f64)) -> (f64, f64) {
        let (u, v) = Projection::fold(t, jitter);
        let (wx, wy) = self.flow(units, u, v);
        to_disc(fold_unit(wx), fold_unit(wy))
    }
}

// ===========================================================================
// The tone field, copied from `plates/orrery/tone.rs`
// ===========================================================================

/// Bins the field is sampled into along the axis (`4^9`).
const TONE_BINS: usize = 1 << 18;

/// Peak tone of the nebulosity over data bytes (§7.8).
const NEBULA_PEAK: f64 = 0.66;

/// Floor of the nebulosity.
const NEBULA_FLOOR: f64 = 0.055;

/// Exponent on normalised entropy in the nebulosity term.
const NEBULA_EXPONENT: f64 = 1.35;

/// Tone of the veil over unclaimed executable bytes.
const VEIL_TONE: f64 = 0.115;

/// Tone of the cloud over claimed code at the loosest instruction packing.
const CLOUD_LOW: f64 = 0.062;

/// Tone of the cloud over claimed code at the tightest packing.
const CLOUD_HIGH: f64 = 0.275;

/// Mean decoded instruction length that reads as loose packing, in bytes.
const PACKING_LOOSE_LEN: f64 = 6.0;

/// Mean decoded instruction length that reads as tight packing, in bytes.
const PACKING_TIGHT_LEN: f64 = 2.4;

/// Tone of an import-stub run.
const STUB_TONE: f64 = 0.03;

/// Tone of padding — zero runs and pad runs.
const PAD_TONE: f64 = 0.012;

/// One span of claimed code with a known instruction packing.
#[derive(Debug, Clone, Copy)]
struct PackingSpan {
    start: u64,
    end: u64,
    packing: f32,
}

/// The tone one byte class earns (§7.8's three signals).
fn tone_for(class: ByteClass, entropy: f64, packing: f64) -> f64 {
    match class {
        ByteClass::CodeUnclaimed => VEIL_TONE,
        ByteClass::Code => CLOUD_LOW + (CLOUD_HIGH - CLOUD_LOW) * packing.clamp(0.0, 1.0),
        ByteClass::ImportStub => STUB_TONE,
        ByteClass::ZeroRun | ByteClass::PadRun => PAD_TONE,
        _ => {
            let lift = libm::pow(entropy.clamp(0.0, 1.0), NEBULA_EXPONENT);
            NEBULA_FLOOR + (NEBULA_PEAK - NEBULA_FLOOR) * lift
        }
    }
}

/// Instruction packing in `[0, 1]` from a span's mean decoded length.
fn packing_from_mean_len(mean_len: f64) -> f64 {
    if !mean_len.is_finite() || mean_len <= 0.0 {
        return 0.5;
    }
    ((PACKING_LOOSE_LEN - mean_len) / (PACKING_LOOSE_LEN - PACKING_TIGHT_LEN)).clamp(0.0, 1.0)
}

/// The entropy curve's own p5/p95, which the *nebulosity* is stretched
/// against — the orrery's, unchanged. The hue channel has its own, different
/// stretch (§7.16.2), which is [`CodeStretch`].
fn entropy_range(entropy: &EntropyCurve) -> (f64, f64) {
    if entropy.values_q.is_empty() {
        return (0.0, 4_096.0);
    }
    let mut sorted: Vec<u16> = entropy.values_q.clone();
    sorted.sort_unstable();
    let pick = |percentile: f64| -> f64 {
        let position = percentile * (sorted.len() - 1) as f64;
        let index = (position.round() as usize).min(sorted.len() - 1);
        f64::from(sorted[index])
    };
    let lo = pick(0.05);
    let hi = pick(0.95);
    if hi - lo < 64.0 {
        (0.0, 4_096.0)
    } else {
        (lo, hi)
    }
}

/// Raw window entropy at a file offset, interpolated between window centres.
fn entropy_at(entropy: &EntropyCurve, file_size: u64, offset: u64) -> f64 {
    let values = &entropy.values_q;
    if values.is_empty() {
        return 2_048.0;
    }
    let width = f64::from(entropy.window.max(1));
    let position = (offset.min(file_size.saturating_sub(1)) as f64) / width - 0.5;
    let base = position.floor();
    let fraction = position - base;
    let index = base as i64;
    let last = values.len() as i64 - 1;
    let a = f64::from(values[index.clamp(0, last) as usize]);
    let b = f64::from(values[(index + 1).clamp(0, last) as usize]);
    a + (b - a) * fraction
}

/// The two channels, sampled along the axis, plus the tone's photographic
/// stretch.
#[derive(Debug, Clone)]
struct Field {
    /// The orrery's tone, unchanged, per bin.
    tone: Vec<f32>,
    /// That tone through [`stretch_tone`] — monotone, so the ordering the
    /// orrery draws is preserved exactly, and the contrast is spent where the
    /// data lives.
    bright: Vec<f32>,
    /// Raw window entropy per bin, in quanta.
    entropy: Vec<f32>,
    claimed_code: Vec<bool>,
    mean_tone: f64,
}

/// Percentile of the tone distribution that sets the `asinh` knee
/// (`archive/proto-nebula`).
const SOFT_PCT: f64 = 0.55;

/// Percentile that maps to full scale.
const FULL_PCT: f64 = 0.999;

/// Weight of the log-histogram equalisation in the blend.
const EQ_MIX: f64 = 0.45;

/// Bins in the log-histogram equalisation.
const EQ_BINS: usize = 2048;

/// Exponent applied after the stretch.
///
/// The stretch spends contrast where the tone actually lives, which is what
/// makes the code region's packing texture visible; this puts the darkness
/// back underneath it, so the sheet runs from a blazing core to a faint wisp
/// rather than sitting in the middle. Monotone, like everything else in the
/// chain.
const BRIGHT_EXPONENT: f64 = 5.60;

/// Every step of the tone chain is monotone in the measured tone, so a
/// brighter place on the orrery is a brighter place here (§7.16.4's row, with
/// "bin for bin" read as the ordering it is there to defend).
fn stretch_tone(tone: &[f32]) -> Vec<f32> {
    let mut sorted: Vec<f32> = tone.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    if sorted.is_empty() {
        return Vec::new();
    }
    let pick = |percentile: f64| -> f64 {
        let position = percentile * (sorted.len() - 1) as f64;
        let index = (position.round() as usize).min(sorted.len() - 1);
        f64::from(sorted[index])
    };
    let soft = pick(SOFT_PCT).max(1e-4);
    let full = pick(FULL_PCT).max(2.0 * soft);
    let denominator = libm::asinh(full / soft).max(1e-9);

    let log_max = libm::log1p(f64::from(*sorted.last().unwrap_or(&1.0))).max(1e-9);
    let mut histogram = vec![0_u64; EQ_BINS];
    for value in &sorted {
        let bin = ((libm::log1p(f64::from(*value)) / log_max) * (EQ_BINS as f64 - 1.0)).floor();
        let bin = (bin.max(0.0) as usize).min(EQ_BINS - 1);
        histogram[bin] += 1;
    }
    let total = sorted.len() as f64;
    let mut cdf = vec![0.0_f64; EQ_BINS + 1];
    let mut running = 0_u64;
    for (bin, count) in histogram.iter().enumerate() {
        running += count;
        cdf[bin + 1] = running as f64 / total;
    }

    tone.iter()
        .map(|value| {
            let value = f64::from(*value);
            let stretched = (libm::asinh(value / soft) / denominator).clamp(0.0, 1.0);
            let position = (libm::log1p(value) / log_max).clamp(0.0, 1.0) * (EQ_BINS as f64 - 1.0);
            let bin = position.floor();
            let fraction = position - bin;
            let bin = (bin as usize).min(EQ_BINS - 1);
            let equalised = cdf[bin] + fraction * (cdf[bin + 1] - cdf[bin]);
            let mixed = (1.0 - EQ_MIX) * stretched + EQ_MIX * equalised;
            libm::pow(mixed.clamp(0.0, 1.0), BRIGHT_EXPONENT) as f32
        })
        .collect()
}

impl Field {
    fn build(
        axis: &Axis,
        runs: &[ClassRun],
        entropy: &EntropyCurve,
        packing: &[PackingSpan],
        dither: LayerNoise,
    ) -> Self {
        let file_size = axis.file_size();
        let (entropy_lo, entropy_hi) = entropy_range(entropy);
        let mut tone = vec![0.0_f32; TONE_BINS];
        let mut raw = vec![0.0_f32; TONE_BINS];
        let mut claimed_code = vec![false; TONE_BINS];

        let mut run_cursor = 0_usize;
        let mut run_end = runs.first().map_or(file_size, |run| u64::from(run.len));
        let mut packing_cursor = 0_usize;

        for index in 0..TONE_BINS {
            let t = (index as f64 + 0.5) / (TONE_BINS as f64);
            let offset = axis.offset_of(t);

            while run_cursor + 1 < runs.len() && offset >= run_end {
                run_cursor += 1;
                run_end = run_end.saturating_add(u64::from(runs[run_cursor].len));
            }
            let class = runs
                .get(run_cursor)
                .map_or(ByteClass::Data, |run| run.class);

            while packing_cursor < packing.len() && packing[packing_cursor].end <= offset {
                packing_cursor += 1;
            }
            let packed = packing
                .get(packing_cursor)
                .filter(|span| offset >= span.start && offset < span.end)
                .map_or(0.5_f32, |span| span.packing);

            // The curve is quantised to 4,096 levels per window and read at
            // window resolution, so a plateau in `values_q` is a plateau in
            // hue with a hard edge at its border — round 1's flat colour
            // regions, and a defect §7.16 never accounted for. A centred
            // dither of **half a quantum**, indexed by the bin so it is a pure
            // function of position (§6.3), spreads that step across the
            // boundary without moving the field's mean or its ordering at any
            // scale a patch can see.
            let quantum = entropy_at(entropy, file_size, offset)
                + HUE_DITHER_QUANTA * (dither.unit(index as u64) - 0.5);
            let normalised = ((quantum - entropy_lo) / (entropy_hi - entropy_lo)).clamp(0.0, 1.0);
            tone[index] = tone_for(class, normalised, f64::from(packed)) as f32;
            raw[index] = quantum as f32;
            claimed_code[index] = matches!(class, ByteClass::Code);
        }

        let total: f64 = tone.iter().map(|value| f64::from(*value)).sum();
        let mean_tone = total / (TONE_BINS as f64);
        let bright = stretch_tone(&tone);
        Field {
            tone,
            bright,
            entropy: raw,
            claimed_code,
            mean_tone,
        }
    }

    /// A bin-interpolated read of one channel.
    fn sample(values: &[f32], t: f64) -> f64 {
        if values.is_empty() || !t.is_finite() {
            return 0.0;
        }
        let scaled = t.clamp(0.0, 1.0) * (values.len() as f64) - 0.5;
        let base = scaled.floor();
        let fraction = scaled - base;
        let index = base as i64;
        let last = values.len() as i64 - 1;
        let lo = f64::from(values[index.clamp(0, last) as usize]);
        let hi = f64::from(values[(index + 1).clamp(0, last) as usize]);
        lo + (hi - lo) * fraction
    }

    fn bright_at(&self, t: f64) -> f64 {
        Field::sample(&self.bright, t)
    }

    fn entropy_at_axis(&self, t: f64) -> f64 {
        Field::sample(&self.entropy, t)
    }

    /// Share of the sky the claimed-code class holds.
    fn claimed_code_share(&self) -> f64 {
        let count = self.claimed_code.iter().filter(|flag| **flag).count();
        count as f64 / (TONE_BINS as f64)
    }

    /// The dynamic range the tone chain buys, as `(p05, p50, p95)` of the
    /// engraved tone and of the stretched brightness, plus the ratio of the
    /// two spreads.
    ///
    /// The number the round-1 picture was short of: an engraver's tone field
    /// runs over a factor of about ten between its 5th and 95th percentile,
    /// which is a flat sheet in light.
    fn range(&self) -> ([f64; 3], [f64; 3], f64) {
        let quantiles = |values: &[f32]| -> [f64; 3] {
            let mut sorted = values.to_vec();
            sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
            let pick = |p: f64| {
                f64::from(sorted[((p * (sorted.len() - 1) as f64) as usize).min(sorted.len() - 1)])
            };
            [pick(0.05), pick(0.50), pick(0.95)]
        };
        let tone = quantiles(&self.tone);
        let bright = quantiles(&self.bright);
        let before = tone[2] / tone[0].max(1e-9);
        let after = bright[2] / bright[0].max(1e-9);
        (tone, bright, after / before.max(1e-9))
    }
}

// ===========================================================================
// §7.16.2's hue: one monotone map, stretched against the code region
// ===========================================================================

/// Lightness of the emission ramp, in Oklch (§7.16.6's own figure).
const RAMP_LIGHTNESS: f64 = 0.62;

/// Chroma of the emission ramp, in Oklch. **Authored** (§7.16.5).
const RAMP_CHROMA: f64 = 0.11;

/// Hue of the ramp's low end — a deep red, in the manner of Hα.
const RAMP_HUE_LOW: f64 = 25.0;

/// Hue of the ramp's high end — a teal.
const RAMP_HUE_HIGH: f64 = 195.0;

/// Width of the hue dither, in entropy quanta (the curve's own step is 1).
const HUE_DITHER_QUANTA: f64 = 0.5;

/// Entries in the hue lookup table.
const HUE_LUT_LEN: usize = 512;

/// Interpolate the ramp **straight through Oklab** rather than along the hue
/// arc at constant chroma.
///
/// §7.16.6 specifies "an Oklch ramp from a deep red to a teal at lightness
/// 0.62" and measures its calibration table at constant chroma, which walks
/// the hue circle through a saturated yellow and a saturated green: at every
/// chroma the middle of the ramp is as colourful as its ends, and the render
/// reads as an oil slick rather than as a sky. A straight line between the two
/// authored endpoints in Oklab is the same two colours and the same monotone
/// map — §7.16.5's own words are "two chosen colours and a stretch between
/// them" — and it passes through *neutral* instead, which is what a two-line
/// emission palette does and what the reference images look like. The cost is
/// measured rather than assumed: the `plate-arc` row of every run is the same
/// sheet on the hue arc.
const RAMP_STRAIGHT: bool = true;

/// Bisection steps for gamut mapping — `palette::convert`'s, copied.
const GAMUT_SEARCH_STEPS: u32 = 12;

/// Slack allowed on a channel before a colour counts as out of gamut.
const GAMUT_EPSILON: f64 = 1e-9;

/// The low and high percentiles the hue is stretched against (§7.16.2).
const STRETCH_LOW: f64 = 0.02;
const STRETCH_HIGH: f64 = 0.98;

/// The hue stretch, fitted to the claimed-code region (§7.16.2).
#[derive(Debug, Clone, Copy)]
struct CodeStretch {
    low: f64,
    high: f64,
    code_clipped: f64,
    sky_clipped: f64,
    code_occupancy: f64,
}

impl CodeStretch {
    fn fit(field: &Field) -> Self {
        let mut code: Vec<f32> = field
            .entropy
            .iter()
            .zip(&field.claimed_code)
            .filter(|(_, is_code)| **is_code)
            .map(|(value, _)| *value)
            .collect();
        if code.is_empty() {
            code = field.entropy.clone();
        }
        code.sort_by(|left, right| {
            left.partial_cmp(right)
                .unwrap_or(core::cmp::Ordering::Equal)
        });
        let pick = |percentile: f64| -> f64 {
            let position = percentile * (code.len() - 1) as f64;
            let index = (position.round() as usize).min(code.len() - 1);
            f64::from(code[index])
        };
        let (mut low, mut high) = (pick(STRETCH_LOW), pick(STRETCH_HIGH));
        if high - low < 1.0 {
            low = 0.0;
            high = 4_096.0;
        }
        let clipped = |values: &[f32]| -> f64 {
            let outside = values
                .iter()
                .filter(|value| f64::from(**value) < low || f64::from(**value) > high)
                .count();
            outside as f64 / values.len().max(1) as f64
        };
        let occupancy = ((pick(0.95) - pick(0.05)) / (high - low)).clamp(0.0, 1.0);
        CodeStretch {
            low,
            high,
            code_clipped: clipped(&code),
            sky_clipped: clipped(&field.entropy),
            code_occupancy: occupancy,
        }
    }

    /// Where a window entropy lands on the ramp, in `[0, 1]`.
    fn position(&self, quantum: f64) -> f64 {
        ((quantum - self.low) / (self.high - self.low)).clamp(0.0, 1.0)
    }
}

/// The ramp, as linear-light RGB, gamut-mapped by chroma reduction exactly as
/// `palette::convert` maps a colour — never a channel clamp, because clamping
/// shifts the hue and hue is the channel this plate is about.
#[derive(Debug, Clone)]
struct HueRamp {
    lut: Vec<Rgb>,
    realised: Vec<f64>,
}

impl HueRamp {
    fn new(chroma: f64) -> Self {
        HueRamp::shaped(chroma, RAMP_STRAIGHT)
    }

    fn shaped(chroma: f64, straight: bool) -> Self {
        let radians = core::f64::consts::PI / 180.0;
        let (a_low, b_low) = (
            chroma * libm::cos(RAMP_HUE_LOW * radians),
            chroma * libm::sin(RAMP_HUE_LOW * radians),
        );
        let (a_high, b_high) = (
            chroma * libm::cos(RAMP_HUE_HIGH * radians),
            chroma * libm::sin(RAMP_HUE_HIGH * radians),
        );
        let mut lut = Vec::with_capacity(HUE_LUT_LEN);
        let mut realised = Vec::with_capacity(HUE_LUT_LEN);
        for index in 0..HUE_LUT_LEN {
            let position = index as f64 / (HUE_LUT_LEN - 1) as f64;
            let (chroma, hue) = if straight {
                let a = a_low + (a_high - a_low) * position;
                let b = b_low + (b_high - b_low) * position;
                ((a * a + b * b).sqrt(), libm::atan2(b, a) / radians)
            } else {
                (
                    chroma,
                    RAMP_HUE_LOW + (RAMP_HUE_HIGH - RAMP_HUE_LOW) * position,
                )
            };
            let (rgb, scale) = gamut_mapped(RAMP_LIGHTNESS, chroma, hue);
            // Normalised to unit luminance so the ramp carries *colour* and
            // the emission field carries *brightness*; without this the ramp's
            // own lightness variation across the hue arc would read as
            // structure that no measurement put there.
            let luma = rgb.luma().max(1e-6);
            lut.push(rgb.scale(1.0 / luma));
            realised.push(chroma * scale);
        }
        HueRamp { lut, realised }
    }

    fn at(&self, position: f64) -> Rgb {
        let scaled = position.clamp(0.0, 1.0) * (HUE_LUT_LEN - 1) as f64;
        let index = (scaled as usize).min(HUE_LUT_LEN - 1);
        self.lut[index]
    }

    fn realised_chroma(&self) -> (f64, f64, f64) {
        (
            self.realised[0],
            self.realised[HUE_LUT_LEN / 2],
            self.realised[HUE_LUT_LEN - 1],
        )
    }
}

/// One Oklch colour as linear-light sRGB, with the chroma scale the gamut
/// mapper had to apply to get it there.
fn gamut_mapped(lightness: f64, chroma: f64, hue: f64) -> (Rgb, f64) {
    let srgb_of = |scale: f64| -> palette::Srgb<f64> {
        palette::Srgb::from_color_unclamped(palette::Oklch::new(lightness, chroma * scale, hue))
    };
    let in_gamut = |rgb: &palette::Srgb<f64>| -> bool {
        let range = -GAMUT_EPSILON..=(1.0 + GAMUT_EPSILON);
        range.contains(&rgb.red) && range.contains(&rgb.green) && range.contains(&rgb.blue)
    };
    let direct = srgb_of(1.0);
    let (rgb, scale) = if in_gamut(&direct) {
        (direct, 1.0)
    } else {
        let mut lo = 0.0_f64;
        let mut hi = 1.0_f64;
        for _ in 0..GAMUT_SEARCH_STEPS {
            let mid = 0.5 * (lo + hi);
            if in_gamut(&srgb_of(mid)) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        (srgb_of(lo), lo)
    };
    (
        Rgb::new(
            srgb_to_linear(rgb.red),
            srgb_to_linear(rgb.green),
            srgb_to_linear(rgb.blue),
        ),
        scale,
    )
}

// ===========================================================================
// The sky: stars, spikes, glow
// ===========================================================================

/// §12.3's cap, inherited: `stars ≤ 65,536`, selected in function order.
const MAX_STARS: usize = 65_536;

/// Weight of `log2(1 + callers_in)` in a star's brightness (§7.8).
const CALLERS_WEIGHT: f64 = 0.55;

/// Sub-cell jitter, as a fraction of one order-12 lattice cell (§7.8).
const CELL_JITTER: f64 = 0.9;

/// Share of the star population that carries diffraction vanes.
///
/// §7.16.7 fixes this at 256 stars, which is 6% of `bat` and **78% of `ls`**:
/// a fixed count on a population §7.2.3 tier 1 requires to be gauged, and on
/// the two ~310-star subjects it turned the sheet into a lattice of crosses.
/// Gauged, with the design's 256 kept as the ceiling it was written as.
const SPIKED_FRACTION: f64 = 0.004;

/// Ceiling and floor on the vaned population.
const SPIKED_MAX: usize = 64;
const SPIKED_MIN: usize = 6;

/// §7.8's brightness statistic, unquantised here (§7.16.2's third measurement).
fn brightness(instr_count: u32, callers_in: u32) -> f64 {
    libm::log2(1.0 + f64::from(instr_count))
        + CALLERS_WEIGHT * libm::log2(1.0 + f64::from(callers_in))
}

/// Sub-cell jitter for an element, from the `"jitter"` layer (§6.3).
fn cell_jitter(noise: LayerNoise, index: u64) -> (f64, f64) {
    (
        0.5 + CELL_JITTER * (noise.unit(2 * index) - 0.5),
        0.5 + CELL_JITTER * (noise.unit(2 * index + 1) - 0.5),
    )
}

/// The file offset a function is placed at (§7.8: entry first, ranges after).
fn function_offset(
    function: &Function,
    map: &AddressMap,
    scratch: &mut Vec<(u64, u64)>,
) -> Option<u64> {
    if let Some(offset) = map.file_off(function.entry_va) {
        return Some(offset);
    }
    for (start, length) in &function.ranges {
        scratch.clear();
        map.map_range(*start, *length, scratch);
        if let Some((first, _)) = scratch.first() {
            return Some(*first);
        }
    }
    None
}

/// One star: the statistic, its rank, and where the projection put it.
#[derive(Debug, Clone, Copy)]
struct Star {
    function: u32,
    statistic: f64,
    /// The statistic as a **rank** in `[0, 1]` over this sky's own population,
    /// brightest at 1.0 — continuous where the orrery's ladder has seven
    /// steps, strictly monotone in the statistic, and a rank rather than a
    /// min–max stretch because on a subject whose functions are all much of a
    /// size the statistic spans 1.58–4.19 (the sparse fixture, against `ls`'s
    /// 1.00–13.25) and a stretch puts the median star at level 0.85.
    level: f64,
    /// The star's own axis position, which is its depth in the stack.
    depth: f64,
    at: (f64, f64),
}

fn stars(
    features: &Features,
    map: &AddressMap,
    axis: &Axis,
    projection: &Projection,
    jitter: LayerNoise,
) -> (Vec<Star>, bool) {
    let functions = &features.code.functions;
    let capped = functions.len() > MAX_STARS;
    let mut stars: Vec<Star> = Vec::with_capacity(functions.len().min(MAX_STARS));
    let mut intervals: Vec<(u64, u64)> = Vec::new();
    for function in functions.iter().take(MAX_STARS) {
        let Some(offset) = function_offset(function, map, &mut intervals) else {
            continue;
        };
        let t = axis.at(offset);
        let at = projection.place(
            MARK_ADVECTION,
            t,
            cell_jitter(jitter, u64::from(function.index)),
        );
        stars.push(Star {
            function: function.index,
            statistic: brightness(function.instr_count, function.callers_in),
            level: 0.0,
            depth: t,
            at,
        });
    }
    let mut order: Vec<usize> = (0..stars.len()).collect();
    order.sort_by(|left, right| {
        stars[*left]
            .statistic
            .partial_cmp(&stars[*right].statistic)
            .unwrap_or(core::cmp::Ordering::Equal)
            .then_with(|| stars[*left].function.cmp(&stars[*right].function))
    });
    let last = (stars.len().max(2) - 1) as f64;
    for (rank, slot) in order.into_iter().enumerate() {
        stars[slot].level = (rank as f64 / last).clamp(0.0, 1.0);
    }
    (stars, capped)
}

/// Thunk points, as the orrery draws them — one per file-backed `Thunk`.
fn thunk_positions(
    thunks: &[Thunk],
    map: &AddressMap,
    axis: &Axis,
    projection: &Projection,
    jitter: LayerNoise,
) -> Vec<(f64, (f64, f64))> {
    thunks
        .iter()
        .enumerate()
        .filter_map(|(index, thunk)| {
            let offset = map.file_off(thunk.va)?;
            let t = axis.at(offset);
            let identity = MAX_STARS as u64 + index as u64;
            Some((
                t,
                projection.place(MARK_ADVECTION, t, cell_jitter(jitter, identity)),
            ))
        })
        .collect()
}

// ===========================================================================
// Clustering, copied from `plates/orrery/figures.rs` — reported, never drawn
// ===========================================================================

/// §7.8: fourteen sweeps, fixed rather than converged.
const SWEEPS: usize = 14;

/// Weighted label propagation over the undirected call graph.
fn propagate(features: &Features) -> Vec<u32> {
    let count = features.code.functions.len();
    let mut labels: Vec<u32> = (0..count)
        .map(|index| u32::try_from(index).unwrap_or(u32::MAX))
        .collect();
    if count == 0 {
        return labels;
    }
    let mut degree = vec![0_u32; count];
    let mut edges: Vec<(u32, u32, u32)> = Vec::new();
    for edge in &features.code.call_edges {
        let CallTarget::Function(to) = edge.to else {
            continue;
        };
        let (from, to) = (edge.from as usize, to as usize);
        if from >= count || to >= count || from == to {
            continue;
        }
        degree[from] += 1;
        degree[to] += 1;
        edges.push((from as u32, to as u32, edge.count.max(1)));
    }
    let mut offsets = vec![0_usize; count + 1];
    for index in 0..count {
        offsets[index + 1] = offsets[index] + degree[index] as usize;
    }
    let mut cursor = offsets.clone();
    let mut neighbours = vec![(0_u32, 0_u32); offsets[count]];
    for (from, to, weight) in edges {
        neighbours[cursor[from as usize]] = (to, weight);
        cursor[from as usize] += 1;
        neighbours[cursor[to as usize]] = (from, weight);
        cursor[to as usize] += 1;
    }
    for slot in 0..count {
        neighbours[offsets[slot]..offsets[slot + 1]].sort_unstable();
    }

    let mut tally: Vec<(u32, u64)> = Vec::new();
    for _ in 0..SWEEPS {
        for node in 0..count {
            let span = &neighbours[offsets[node]..offsets[node + 1]];
            if span.is_empty() {
                continue;
            }
            tally.clear();
            for (neighbour, weight) in span {
                let label = labels[*neighbour as usize];
                match tally.binary_search_by_key(&label, |(key, _)| *key) {
                    Ok(slot) => tally[slot].1 += u64::from(*weight),
                    Err(slot) => tally.insert(slot, (label, u64::from(*weight))),
                }
            }
            let mut best = tally[0];
            for entry in &tally[1..] {
                if entry.1 > best.1 {
                    best = *entry;
                }
            }
            labels[node] = best.0;
        }
    }
    labels
}

/// What the clustering says about a subject, without drawing any of it.
#[derive(Debug, Clone, Copy)]
struct Communities {
    total: usize,
    drawn_size: usize,
    median_rms: f64,
}

fn communities(features: &Features, stars: &[Star]) -> Communities {
    let labels = propagate(features);
    let mut position = vec![None; features.code.functions.len()];
    for star in stars {
        let index = star.function as usize;
        if index < position.len() {
            position[index] = Some(star.at);
        }
    }
    let mut order: Vec<(u32, usize)> = labels
        .iter()
        .enumerate()
        .map(|(index, label)| (*label, index))
        .collect();
    order.sort_unstable();
    let mut radii: Vec<f64> = Vec::new();
    let mut total = 0_usize;
    let mut start = 0_usize;
    while start < order.len() {
        let label = order[start].0;
        let mut end = start;
        while end < order.len() && order[end].0 == label {
            end += 1;
        }
        total += 1;
        let members: Vec<(f64, f64)> = order[start..end]
            .iter()
            .filter_map(|(_, index)| position[*index])
            .collect();
        if members.len() >= 3 {
            let count = members.len() as f64;
            let centre = members.iter().fold((0.0, 0.0), |sum, point| {
                (sum.0 + point.0 / count, sum.1 + point.1 / count)
            });
            let variance: f64 = members
                .iter()
                .map(|point| {
                    let (dx, dy) = (point.0 - centre.0, point.1 - centre.1);
                    dx * dx + dy * dy
                })
                .sum::<f64>()
                / count;
            radii.push(variance.sqrt());
        }
        start = end;
    }
    let drawn_size = radii.len();
    radii.sort_by(|left, right| {
        left.partial_cmp(right)
            .unwrap_or(core::cmp::Ordering::Equal)
    });
    let median_rms = if radii.is_empty() {
        0.0
    } else {
        radii[radii.len() / 2]
    };
    Communities {
        total,
        drawn_size,
        median_rms,
    }
}

// ===========================================================================
// The photograph
// ===========================================================================

/// Radius of the star field, as a fraction of the canvas edge — 881 px at
/// 2048², the figure §7.16.1 measures its displacement against.
const DISC_RADIUS: f64 = 0.43;

/// Multiplier on the emission field's linear light.
const EMISSION_GAIN: f64 = 3.20;

/// Weight of the un-blurred volume integral in the composite; the haze is
/// added on top of it.
const CORE_WEIGHT: f64 = 0.35;

/// The two haze blurs, as `(sigma in reference pixels, weight)`.
///
/// `archive/proto-nebula`'s pair, in this plate's units: the near one is the
/// glow immediately around bright gas and the far one is the atmosphere over
/// a whole region. They are blurs **of the emission itself**, so they add no
/// structure — they spread measured light, which is what an emission nebula
/// does to the sky around it and what makes a dust lane readable as a
/// silhouette.
const HAZE: [(f64, f64); 2] = [(4.0, 0.62), (26.0, 0.38)];

/// Optical depth at the dustiest point of the sky.
///
/// Absorption, not occlusion: `exp(−k · dust)` over a single emissive layer is
/// a product and needs no depth order, which is why it is not the extinction
/// §7.16.3 cut for want of one.
const DUST_DEPTH: f64 = 3.6;

/// Exponent that decides how much of the low-entropy end counts as dust.
const DUST_EXPONENT: f64 = 2.4;

/// Where the sky begins to fade, as a fraction of the disc radius.
///
/// The orrery ends its sky at a graduated limb; this plate cut the limb, and
/// something still has to happen at the edge of a disc that is the whole
/// picture. A hard circle reads as an orb — a photographed *object* rather
/// than a photographed *sky* — so the emission is faded to nothing over the
/// outer tenth with a smoothstep. Authored composition, like the vignette and
/// the ground, and it carries no measurement: it is a uniform dimming per
/// patch, which condition A's luminance renormalisation removes exactly.
const RIM_FADE: f64 = 0.88;

/// Ground grain amplitude, in linear light.
const GRAIN_AMPLITUDE: f64 = 0.0016;

/// Grain frequency, in periods across the canvas.
const GRAIN_FREQUENCY: f64 = 220.0;

/// Cubic vignette depth at the corner of the frame.
const VIGNETTE_DEPTH: f64 = 0.34;

/// Star core radius at the reference canvas, in pixels — a fixed-population
/// family (§7.2.3 tier 1): a star is a point, and the halo carries the gauge.
const CORE_RADIUS_PX: f64 = 0.72;

/// Peak linear luminance of the faintest and brightest star cores.
const CORE_LIGHT_LOW: f64 = 0.10;
const CORE_LIGHT_HIGH: f64 = 6.0;

/// Halo radius as a fraction of the mean on-screen star separation.
const HALO_SPACING_LOW: f64 = 0.015;
const HALO_SPACING_HIGH: f64 = 0.10;

/// Exponent on the star's level in the halo radius: a halo's area grows as the
/// square of its radius, so a ladder linear in a rank floods the sheet.
const HALO_EXPONENT: f64 = 2.6;

/// Legibility floor and ceiling on the halo radius, in reference pixels.
const HALO_MIN_PX: f64 = 1.2;
const HALO_MAX_PX: f64 = 16.0;

/// Fraction of a star's light that goes into its halo.
const HALO_SHARE: f64 = 0.030;

/// Vane length as a multiple of the star's own halo radius, and the vane's
/// half-width in reference pixels.
const SPIKE_REACH: f64 = 4.2;
const SPIKE_WIDTH_PX: f64 = 0.80;

/// Fraction of a spiked star's core light carried by its four vanes.
const SPIKE_SHARE: f64 = 0.10;

/// Radius of a thunk's point, in reference pixels, and its light.
const THUNK_RADIUS_PX: f64 = 1.0;
const THUNK_LIGHT: f64 = 0.22;

/// The entry accent: eight rays, the orrery's own gate (§7.16.4).
const ENTRY_RAY_PX: f64 = 17.0;
const ENTRY_LIGHT: f64 = 3.2;

/// Exposure of the filmic shoulder, `1 − exp(−exposure · x)`.
const EXPOSURE: f64 = 1.0;

/// Which entropy curve the render is built from — the plate, and §7.16.6's two
/// controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Entropy {
    Measured,
    Flattened,
    Permuted,
}

impl Entropy {
    fn tag(self) -> &'static str {
        match self {
            Entropy::Measured => "plate",
            Entropy::Flattened => "flat",
            Entropy::Permuted => "permuted",
        }
    }

    /// The curve this variant renders from. Both controls are built **before
    /// anything reads the curve**, so they travel through the hue stretch, the
    /// percentiles and the nebulosity exactly as a real sidecar would.
    fn apply(self, curve: &EntropyCurve, noise: LayerNoise) -> EntropyCurve {
        match self {
            Entropy::Measured => curve.clone(),
            Entropy::Flattened => {
                let mut sorted = curve.values_q.clone();
                sorted.sort_unstable();
                let median = sorted.get(sorted.len() / 2).copied().unwrap_or(2_048);
                EntropyCurve {
                    window: curve.window,
                    values_q: vec![median; curve.values_q.len()],
                }
            }
            Entropy::Permuted => {
                let mut values = curve.values_q.clone();
                for index in (1..values.len()).rev() {
                    let pick = noise.below(index as u64, index as u64 + 1) as usize;
                    values.swap(index, pick);
                }
                EntropyCurve {
                    window: curve.window,
                    values_q: values,
                }
            }
        }
    }
}

/// Everything the binary decides, before it is drawn at any size.
struct Sky {
    field: Field,
    stretch: CodeStretch,
    projection: Projection,
    stars: Vec<Star>,
    stars_capped: bool,
    thunks: Vec<(f64, (f64, f64))>,
    entry: Option<f64>,
    grain: Noise,
    /// The seeded fallback's field, from its own layer (§6.1).
    wisp: Noise,
    communities: Communities,
    code_share: f64,
}

impl Sky {
    fn build(features: &Features, entropy: Entropy) -> Result<Self, RenderError> {
        let seeds = PlateSeeds::from_features(ID, features)?;
        let runs = features.bytes.class_map.runs().map_err(|error| {
            RenderError::malformed("bytes.class_map.runs_b64", format!("{error}"))
        })?;
        let map = AddressMap::from_sections(&features.container.sections);
        let axis = Axis::build(&runs, features.input.file_size);
        // §7.16.1: the astrograph draws its own warp, from its own `"warp"`
        // layer of its own plate id. The name is the orrery's; the field is
        // not.
        let projection = Projection::new(Noise::from_seed(&seeds.layer_seed("warp")));
        let packing = packing_spans(features, &map)?;
        let curve = entropy.apply(&features.bytes.entropy, seeds.noise("permute"));
        let field = Field::build(&axis, &runs, &curve, &packing, seeds.noise("dither"));
        let stretch = CodeStretch::fit(&field);
        let jitter = seeds.noise("jitter");
        let (stars, stars_capped) = stars(features, &map, &axis, &projection, jitter);
        let thunks = thunk_positions(&features.code.thunks, &map, &axis, &projection, jitter);
        let entry = (!matches!(features.input.format, BinaryFormat::Raw)
            && features.input.entry_va != 0)
            .then(|| {
                map.file_off(features.input.entry_va)
                    .map(|off| axis.at(off))
            })
            .flatten();
        let communities = communities(features, &stars);
        Ok(Sky {
            field,
            stretch,
            projection,
            stars,
            stars_capped,
            thunks,
            entry,
            grain: Noise::from_seed(&seeds.layer_seed("grain")),
            wisp: Noise::from_seed(&seeds.layer_seed("churn")),
            communities,
            code_share: axis.code_share(),
        })
    }

    /// Mean on-screen star separation, in unit-disc units — §7.16.7's gauge.
    fn spacing(&self) -> f64 {
        let count = self.stars.len().max(1) as f64;
        2.0 / count.sqrt()
    }

    /// How many stars carry vanes on this subject (§7.2.3 tier 1).
    ///
    /// A genuine handful. §7.16.7 fixes it at 256, which is 78% of a 327-star
    /// sky; round 2 gauged it at 3%, which still put crosses on a tenth of the
    /// field. A diffraction spike is what a *bright foreground star* does to a
    /// telescope, and there are a few of those in a frame, not a hundred.
    fn spiked(&self) -> usize {
        let gauged = (SPIKED_FRACTION * self.stars.len() as f64).round() as usize;
        gauged.clamp(SPIKED_MIN.min(self.stars.len()), SPIKED_MAX)
    }
}

/// Claimed-code spans with their instruction packing, copied from the orrery.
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
            let packing = packing_from_mean_len(mean_len) as f32;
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

/// The depth stack: the measured emission field transported to several stir
/// times, front to back.
///
/// **Why a stack is not a second field.** §7.16.3 rules that nothing is behind
/// anything because the projection is injective, so "no two data are ever
/// stacked". That rule is about stacking two *different* quantities, where a
/// viewer cannot tell which one a bright patch belongs to. This is one
/// quantity at several stir depths: every layer is the same measured emission
/// field carried by the same area-preserving flow, a bright filament is
/// genuinely high-emission bytes at every depth it appears, and the one
/// ambiguity introduced is the ambiguity a telescope has — in a photograph of
/// a real nebula you cannot tell how far along the ray a bright patch lies
/// either. §7.16.3 is amended in this round with that reasoning and with its
/// limit: **one field at several depths, never two fields at one.**
///
/// Built **once per subject and canvas**, because it depends only on the
/// fingerprint's `"warp"` field and the class map — never on the entropy
/// curve. The plate and both of §7.16.6's controls share one stack, which is
/// what makes them a control pair rather than three programs.
///
/// Held at [`TRANSPORT_STEP`]-reduced resolution and bilinearly interpolated,
/// which is the cost that makes the stack affordable and costs nothing
/// visible: what is interpolated is the flow's **position** map, which is a
/// diffeomorphism and smooth at the pixel, rather than the field itself, which
/// is not.
struct Volume {
    size: u32,
    /// Reduced-resolution edge.
    edge: usize,
    /// Per layer, the source `(u, v)` in the unit square, interleaved.
    layers: Vec<Vec<f32>>,
    /// The stir time of each layer, front to back.
    depths: Vec<f64>,
}

impl Volume {
    fn build(sky: &Sky, size: u32) -> Self {
        Volume::at(sky, size, LAYERS, LAYER_STEP, FRONT_DEPTH)
    }

    fn at(sky: &Sky, size: u32, count: usize, step: f64, front: f64) -> Self {
        let edge = (size / TRANSPORT_STEP).max(2) as usize;
        let radius_px = DISC_RADIUS * f64::from(size);
        let centre = 0.5 * f64::from(size);
        let stride = f64::from(TRANSPORT_STEP);

        // Every sample of the reduced grid, including the ones outside the
        // disc: the interpolation at the rim needs its neighbours, so a point
        // beyond the limb is answered with the disc point it projects onto.
        let mut position: Vec<(f64, f64)> = Vec::with_capacity(edge * edge);
        for y in 0..edge {
            let py = ((y as f64 + 0.5) * stride - centre) / radius_px;
            for x in 0..edge {
                let px = ((x as f64 + 0.5) * stride - centre) / radius_px;
                let radius = (px * px + py * py).sqrt();
                let (px, py) = if radius > 1.0 {
                    (px / radius, py / radius)
                } else {
                    (px, py)
                };
                position.push(from_disc(px, py));
            }
        }

        // One reversed ladder, applied repeatedly: the flow is autonomous, so
        // marching the whole stack costs what the depth costs and not what the
        // layer count costs. That is the difference between a stack being
        // affordable and not.
        let reversed = |units: f64| Curl {
            displacement: -WARP.displacement * units,
            ..WARP
        };
        let approach = reversed(APPROACH_STEP);
        let back = reversed(step);
        let mut layers = Vec::with_capacity(count);
        let mut depths = Vec::with_capacity(count);
        let mut travelled = 0.0_f64;
        let approach_hops = (front / APPROACH_STEP).round().max(0.0) as usize;
        for layer in 0..count {
            let (hops, curl, units) = if layer == 0 {
                (approach_hops, approach, APPROACH_STEP)
            } else {
                (1, back, step)
            };
            for _ in 0..hops {
                for slot in &mut position {
                    *slot = curl.advect(sky.projection.noise, slot.0, slot.1);
                }
                travelled += units;
            }
            let mut plane = Vec::with_capacity(edge * edge * 2);
            for (u, v) in &position {
                plane.push(*u as f32);
                plane.push(*v as f32);
            }
            layers.push(plane);
            depths.push(travelled);
        }
        Volume {
            size,
            edge,
            layers,
            depths,
        }
    }

    /// The source point under a full-resolution pixel, bilinear in the reduced
    /// grid.
    fn source(&self, layer: usize, x: f64, y: f64) -> (f64, f64) {
        let stride = f64::from(TRANSPORT_STEP);
        let gx = (x / stride - 0.5).clamp(0.0, self.edge as f64 - 1.0);
        let gy = (y / stride - 0.5).clamp(0.0, self.edge as f64 - 1.0);
        let (x0, y0) = (gx.floor() as usize, gy.floor() as usize);
        let (fx, fy) = (gx - x0 as f64, gy - y0 as f64);
        let x1 = (x0 + 1).min(self.edge - 1);
        let y1 = (y0 + 1).min(self.edge - 1);
        let plane = &self.layers[layer];
        let at = |x: usize, y: usize| -> (f64, f64) {
            let base = 2 * (y * self.edge + x);
            (f64::from(plane[base]), f64::from(plane[base + 1]))
        };
        let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
        let top = (a.0 + (b.0 - a.0) * fx, a.1 + (b.1 - a.1) * fx);
        let bottom = (c.0 + (d.0 - c.0) * fx, c.1 + (d.1 - c.1) * fx);
        (
            top.0 + (bottom.0 - top.0) * fy,
            top.1 + (bottom.1 - top.1) * fy,
        )
    }
}

/// The axis position at a point of the unit square, through the fold.
fn axis_at(u: f64, v: f64) -> f64 {
    let side = FOLD_SIDE as f64;
    let ix = ((fold_unit(u) * side) as u64).min(FOLD_SIDE - 1) as u32;
    let iy = ((fold_unit(v) * side) as u64).min(FOLD_SIDE - 1) as u32;
    let index = hilbert::xy2d(FOLD_ORDER, ix, iy);
    (index as f64 + 0.5) / ((FOLD_SIDE * FOLD_SIDE) as f64)
}

/// What the prototype was asked to draw.
#[derive(Debug, Clone, Copy)]
struct Look {
    chroma: f64,
    /// Straight through Oklab, or along the hue arc (§[`RAMP_STRAIGHT`]).
    straight: bool,
    /// Draw the marks — stars, vanes, thunks, the entry accent.
    marks: bool,
    /// Draw the emission field.
    field: bool,
    /// Hold the emission field at one brightness, so the picture is the hue
    /// channel and nothing else — the driver §7.16.6's table is measured on.
    driver: bool,
    /// Modulate every layer by seeded fractal noise in material coordinates —
    /// the fallback, and the one thing in this program that is **not a
    /// measurement**. Declared under §7.2.1 corollary 1.
    seeded: bool,
    /// Layers of the depth stack actually composited.
    layers: usize,
}

impl Look {
    const SHIPPED: Look = Look {
        chroma: RAMP_CHROMA,
        straight: RAMP_STRAIGHT,
        marks: true,
        field: true,
        driver: false,
        seeded: false,
        layers: LAYERS,
    };

    const SEEDED: Look = Look {
        seeded: true,
        ..Look::SHIPPED
    };

    fn driver(chroma: f64) -> Look {
        Look {
            chroma,
            marks: false,
            driver: true,
            ..Look::SHIPPED
        }
    }
}

/// The render: a march through the depth stack, front to back, in linear
/// light, encoded once at the end.
fn render_look(sky: &Sky, volume: &Volume, opts: RenderOpts, look: Look) -> Pixmap {
    let size = opts.size.min(volume.size);
    let edge = size as usize;
    let ramp = HueRamp::shaped(look.chroma, look.straight);
    let radius_px = DISC_RADIUS * f64::from(size);
    let centre = 0.5 * f64::from(size);
    let scale = f64::from(size) / f64::from(REFERENCE_SIZE);
    let pixels = edge * edge;
    let layers = look.layers.min(volume.layers.len()).max(1);

    let mut light = [
        vec![0.0_f32; pixels],
        vec![0.0_f32; pixels],
        vec![0.0_f32; pixels],
    ];
    let mut starlight = vec![0.0_f32; pixels];
    // Transmission of everything in front of the current layer: 1.0 is clear.
    let mut clear = vec![1.0_f32; pixels];

    // Which stars sit in which slab. A star's depth is **its own axis
    // position** — the coordinate every other mark on this plate already uses
    // — so front-to-back is file order and means that and nothing else. The
    // alternative, depth by brightness, would assert that bright is near,
    // which is not a fact about a binary.
    let mut by_layer: Vec<Vec<usize>> = vec![Vec::new(); layers];
    let mut spiked = vec![false; sky.stars.len()];
    if look.marks {
        let mut order: Vec<usize> = (0..sky.stars.len()).collect();
        order.sort_by(|left, right| {
            sky.stars[*right]
                .level
                .partial_cmp(&sky.stars[*left].level)
                .unwrap_or(core::cmp::Ordering::Equal)
                .then_with(|| sky.stars[*left].function.cmp(&sky.stars[*right].function))
        });
        for slot in order.iter().take(sky.spiked()) {
            spiked[*slot] = true;
        }
        for (index, star) in sky.stars.iter().enumerate() {
            let slab = ((star.depth * layers as f64) as usize).min(layers - 1);
            by_layer[slab].push(index);
        }
    }

    let weight = 1.0 / layers as f64;
    let per_layer_dust = DUST_DEPTH / layers as f64;
    // One slab's transmission as a function of ramp position, tabulated at the
    // ramp's own resolution: `exp(−k·(1−p)^e)` is two transcendentals per pixel
    // per layer, which at eight layers over 2.44 M disc pixels is 39 M calls a
    // render and was 20% of the frame.
    let transmission: Vec<f64> = (0..HUE_LUT_LEN)
        .map(|index| {
            let position = index as f64 / (HUE_LUT_LEN - 1) as f64;
            libm::exp(-per_layer_dust * libm::pow(1.0 - position, DUST_EXPONENT))
        })
        .collect();
    let spacing_px = sky.spacing() * radius_px;

    // The index is the depth, and it selects from three things — the volume's
    // transports, the slab's stars and the layer count — so it stays an index.
    #[allow(clippy::needless_range_loop)]
    for layer in 0..layers {
        if look.field {
            for slot in 0..pixels {
                let (x, y) = (slot % edge, slot / edge);
                let (px, py) = (
                    (x as f64 + 0.5 - centre) / radius_px,
                    (y as f64 + 0.5 - centre) / radius_px,
                );
                let radius = (px * px + py * py).sqrt();
                if radius > 1.0 {
                    continue;
                }
                let (u, v) = volume.source(layer, x as f64 + 0.5, y as f64 + 0.5);
                let t = axis_at(u, v);
                let mut bright = if look.driver {
                    0.5
                } else {
                    sky.field.bright_at(t)
                };
                if look.seeded {
                    bright *= seeded_wisp(sky.wisp, u, v, layer);
                }
                let position = sky.stretch.position(sky.field.entropy_at_axis(t));
                let fade = rim_fade(radius);
                let emit = ramp
                    .at(position)
                    .scale(bright * weight * EMISSION_GAIN * fade);
                let transmitted = f64::from(clear[slot]);
                light[0][slot] += (emit.r * transmitted) as f32;
                light[1][slot] += (emit.g * transmitted) as f32;
                light[2][slot] += (emit.b * transmitted) as f32;
                if !look.driver {
                    // Dust is the low-entropy end of the same field: cold,
                    // dense material that absorbs rather than emits. With a
                    // depth order in hand it attenuates what is *behind* it,
                    // which is the extinction §7.16.3 cut for want of one.
                    let index = ((position.clamp(0.0, 1.0) * (HUE_LUT_LEN - 1) as f64) as usize)
                        .min(HUE_LUT_LEN - 1);
                    clear[slot] = (transmitted * transmission[index]) as f32;
                }
            }
        }
        if look.marks {
            // The thunk cluster and the entry accent sit in the volume too,
            // at their own axis positions — an import table is a regular
            // table, and it reads as an open cluster wherever the depth order
            // puts it (§7.8's mark row, inherited).
            for (t, point) in &sky.thunks {
                if ((t * layers as f64) as usize).min(layers - 1) != layer {
                    continue;
                }
                splat_core(
                    &mut starlight,
                    edge,
                    centre + point.0 * radius_px,
                    centre + point.1 * radius_px,
                    THUNK_RADIUS_PX * scale,
                    THUNK_LIGHT,
                    &clear,
                );
            }
            if let Some(t) = sky.entry {
                if ((t * layers as f64) as usize).min(layers - 1) == layer {
                    let (x, y) = sky.projection.place(MARK_ADVECTION, t, (0.5, 0.5));
                    let (cx, cy) = (centre + x * radius_px, centre + y * radius_px);
                    splat_core(
                        &mut starlight,
                        edge,
                        cx,
                        cy,
                        CORE_RADIUS_PX * scale,
                        ENTRY_LIGHT,
                        &clear,
                    );
                    for ray in 0..8 {
                        let angle = core::f64::consts::PI * f64::from(ray) / 4.0;
                        splat_ray(
                            &mut starlight,
                            edge,
                            cx,
                            cy,
                            angle,
                            ENTRY_RAY_PX * scale,
                            SPIKE_WIDTH_PX * scale,
                            ENTRY_LIGHT * 0.35,
                            &clear,
                        );
                    }
                }
            }
            for index in &by_layer[layer] {
                let star = sky.stars[*index];
                let cx = centre + star.at.0 * radius_px;
                let cy = centre + star.at.1 * radius_px;
                let core_light = CORE_LIGHT_LOW
                    + (CORE_LIGHT_HIGH - CORE_LIGHT_LOW) * libm::pow(star.level, 1.9);
                let halo_px = (spacing_px
                    * (HALO_SPACING_LOW
                        + (HALO_SPACING_HIGH - HALO_SPACING_LOW)
                            * libm::pow(star.level, HALO_EXPONENT)))
                .clamp(HALO_MIN_PX * scale, HALO_MAX_PX * scale);
                splat_core(
                    &mut starlight,
                    edge,
                    cx,
                    cy,
                    CORE_RADIUS_PX * scale,
                    core_light,
                    &clear,
                );
                splat_halo(
                    &mut starlight,
                    edge,
                    cx,
                    cy,
                    halo_px,
                    core_light * HALO_SHARE,
                    &clear,
                );
                if spiked[*index] {
                    splat_vanes(
                        &mut starlight,
                        edge,
                        cx,
                        cy,
                        halo_px * SPIKE_REACH,
                        SPIKE_WIDTH_PX * scale,
                        core_light * SPIKE_SHARE,
                        &clear,
                    );
                }
            }
        }
    }

    // The haze: two blurs of the composited gas, spreading light that has
    // already been absorbed on its way out. Marks are added after it, so a
    // star stays a point.
    if look.field {
        for lane in &mut light {
            let mut summed: Vec<f32> = lane.iter().map(|v| (CORE_WEIGHT as f32) * v).collect();
            for (sigma, weight) in HAZE {
                let mut blurred = lane.clone();
                blur(&mut blurred, edge, sigma * scale);
                for slot in 0..pixels {
                    summed[slot] += (weight as f32) * blurred[slot];
                }
            }
            *lane = summed;
        }
    }

    if look.marks {
        // Starlight is **neutral**: a star's colour is not measured, and hue
        // on this plate means one thing (§7.16.4).
        for lane in &mut light {
            for slot in 0..pixels {
                lane[slot] += starlight[slot];
            }
        }
    }

    encode(&light, sky, size)
}

/// The rim fade, as a fraction of the disc radius.
fn rim_fade(radius: f64) -> f64 {
    if radius <= RIM_FADE {
        return 1.0;
    }
    let t = ((1.0 - radius) / (1.0 - RIM_FADE)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The seeded fallback: fractal value noise in **material** coordinates, so it
/// is carried by the flow rather than pinned to the canvas, with a different
/// phase per layer so the stack reads as a volume.
///
/// **This is not a measurement and the document says so** (§7.2.1 corollary 1,
/// and the declaration written into §7.16 this round). It is multiplicative
/// and clamped at zero, so like the orrery's `"churn"` it can shade a cloud
/// and cannot invent one: where the bytes are dark it stays dark. What it
/// changes is the *finest structural band*, which is exactly the band the
/// corollary is about, and that is why it is declared rather than merely
/// disclosed in a comment.
fn seeded_wisp(noise: Noise, u: f64, v: f64, layer: usize) -> f64 {
    let shift = WISP_LAYER_SHIFT * layer as f64;
    let sum = noise.fbm(u + shift, v - shift, WISP_FREQUENCY, WISP_OCTAVES);
    let lifted = (0.5 + WISP_AMPLITUDE * sum).clamp(0.0, 2.0);
    libm::pow(lifted, WISP_EXPONENT)
}

/// The plate's own ground (§11.11.5): the black sky, its grain and its
/// vignette, with every mark and the whole emission field suppressed.
fn render_ground(sky: &Sky, opts: RenderOpts) -> Pixmap {
    let edge = opts.size as usize;
    let light = [
        vec![0.0_f32; edge * edge],
        vec![0.0_f32; edge * edge],
        vec![0.0_f32; edge * edge],
    ];
    encode(&light, sky, opts.size)
}

/// Add the ground, apply the shoulder, encode once (§7.4.4).
fn encode(light: &[Vec<f32>; 3], sky: &Sky, size: u32) -> Pixmap {
    let edge = size as usize;
    let encoder = SrgbEncoder::new();
    let mut pixmap = Pixmap::new(size, size).expect("a square canvas");
    let pixels = pixmap.pixels_mut();
    let centre = 0.5 * f64::from(size);
    let half = 0.5 * f64::from(size);
    for y in 0..edge {
        let py = (y as f64 + 0.5 - centre) / half;
        for x in 0..edge {
            let px = (x as f64 + 0.5 - centre) / half;
            let grain = GRAIN_AMPLITUDE
                * (0.5
                    + 0.5
                        * sky.grain.fbm(
                            (x as f64) / f64::from(size),
                            (y as f64) / f64::from(size),
                            GRAIN_FREQUENCY,
                            2,
                        ));
            let vignette = vignette_at(px, py);
            let slot = y * edge + x;
            let ground = grain * vignette;
            let shoulder = |channel: f64| -> f64 {
                let total = (channel * vignette + ground).max(0.0);
                1.0 - libm::exp(-EXPOSURE * total)
            };
            let [r, g, b] = encoder.encode_rgb(Rgb::new(
                shoulder(f64::from(light[0][slot])),
                shoulder(f64::from(light[1][slot])),
                shoulder(f64::from(light[2][slot])),
            ));
            pixels[slot] = tiny_skia::ColorU8::from_rgba(r, g, b, 255).premultiply();
        }
    }
    pixmap
}

/// The cubic vignette, in canvas coordinates where 1.0 is half the edge.
fn vignette_at(x: f64, y: f64) -> f64 {
    let radius = ((x * x + y * y) / 2.0).sqrt().clamp(0.0, 1.0);
    1.0 - VIGNETTE_DEPTH * radius * radius * radius
}

/// Three box passes, which is a Gaussian to within a percent and is `O(1)` per
/// pixel whatever the radius — the wide haze is 46 px at the reference canvas
/// and a direct kernel there is 277 taps.
///
/// Accumulated through an `f64` prefix sum per row and per column rather than
/// a running add-and-subtract, so the result does not depend on how far along
/// the row the window has travelled (§10 mechanism 3).
fn blur(plane: &mut [f32], edge: usize, sigma: f64) {
    if sigma <= 0.0 || !sigma.is_finite() || edge == 0 {
        return;
    }
    // Radius of the three box passes whose composition has this sigma.
    let radius = (((4.0 * sigma * sigma + 1.0).sqrt() - 1.0) * 0.5)
        .round()
        .max(1.0) as usize;
    let mut scratch = vec![0.0_f32; plane.len()];
    for _ in 0..3 {
        box_pass_rows(plane, &mut scratch, edge, radius);
        transpose(&scratch, plane, edge);
        box_pass_rows(plane, &mut scratch, edge, radius);
        transpose(&scratch, plane, edge);
    }
}

/// One box pass along the rows, edges extended.
fn box_pass_rows(source: &[f32], target: &mut [f32], edge: usize, radius: usize) {
    let mut prefix = vec![0.0_f64; edge + 1];
    for y in 0..edge {
        let row = &source[y * edge..(y + 1) * edge];
        prefix[0] = 0.0;
        for x in 0..edge {
            prefix[x + 1] = prefix[x] + f64::from(row[x]);
        }
        let total = prefix[edge];
        for x in 0..edge {
            let lo = x.saturating_sub(radius);
            let hi = (x + radius + 1).min(edge);
            // Edge extension: the samples off each end repeat the end value.
            let left = (radius - (x - lo)) as f64 * f64::from(row[0]);
            let right = ((x + radius + 1) - hi) as f64 * f64::from(row[edge - 1]);
            let inside = prefix[hi] - prefix[lo];
            let _ = total;
            target[y * edge + x] = ((left + inside + right) / (2 * radius + 1) as f64) as f32;
        }
    }
}

fn transpose(source: &[f32], target: &mut [f32], edge: usize) {
    for y in 0..edge {
        for x in 0..edge {
            target[x * edge + y] = source[y * edge + x];
        }
    }
}

/// A star core: an analytic Gaussian, written into the additive plane and
/// **attenuated by the column of dust in front of it** — which is what makes a
/// star sit *in* the volume rather than on top of it.
fn splat_core(
    plane: &mut [f32],
    edge: usize,
    cx: f64,
    cy: f64,
    radius: f64,
    light: f64,
    clear: &[f32],
) {
    let reach = (radius * 3.0).max(1.0);
    let sigma = radius.max(0.35);
    for_box(edge, cx, cy, reach, |x, y, dx, dy| {
        let square = dx * dx + dy * dy;
        if square > reach * reach {
            return;
        }
        let slot = y * edge + x;
        let falloff = libm::exp(-square / (2.0 * sigma * sigma));
        plane[slot] += (light * falloff * f64::from(clear[slot])) as f32;
    });
}

/// A halo: an analytic radial falloff with photographic wings, `1/(1+r²)^1.5`,
/// clipped to a circle and tapered to zero at its own reach — the first cut
/// stopped at 1.2% of its peak, which several hundred overlapping halos turn
/// into a visible rectangular tiling.
fn splat_halo(
    plane: &mut [f32],
    edge: usize,
    cx: f64,
    cy: f64,
    radius: f64,
    light: f64,
    clear: &[f32],
) {
    let reach = radius * 2.6;
    let sigma = radius.max(0.5);
    let floor = libm::pow(1.0 + (reach * reach) / (sigma * sigma), -1.5);
    let gain = light / (1.0 - floor);
    for_box(edge, cx, cy, reach, |x, y, dx, dy| {
        let square = dx * dx + dy * dy;
        if square > reach * reach {
            return;
        }
        let slot = y * edge + x;
        let falloff = libm::pow(1.0 + square / (sigma * sigma), -1.5);
        plane[slot] += (gain * (falloff - floor) * f64::from(clear[slot])) as f32;
    });
}

/// Four diffraction vanes — a cross, as a four-vane spider throws it.
#[allow(clippy::too_many_arguments)]
fn splat_vanes(
    plane: &mut [f32],
    edge: usize,
    cx: f64,
    cy: f64,
    reach: f64,
    width: f64,
    light: f64,
    clear: &[f32],
) {
    for vane in 0..4 {
        let angle = core::f64::consts::FRAC_PI_2 * f64::from(vane);
        splat_ray(plane, edge, cx, cy, angle, reach, width, light, clear);
    }
}

/// One ray: a line of light that fades along its length and across its width.
#[allow(clippy::too_many_arguments)]
fn splat_ray(
    plane: &mut [f32],
    edge: usize,
    cx: f64,
    cy: f64,
    angle: f64,
    reach: f64,
    width: f64,
    light: f64,
    clear: &[f32],
) {
    let (ux, uy) = (libm::cos(angle), libm::sin(angle));
    let sigma = width.max(0.4);
    for_box(edge, cx, cy, reach, |x, y, dx, dy| {
        let along = dx * ux + dy * uy;
        if along < 0.0 || along > reach {
            return;
        }
        let across = dx * -uy + dy * ux;
        let slot = y * edge + x;
        let taper = 1.0 - along / reach;
        let falloff = libm::exp(-(across * across) / (2.0 * sigma * sigma));
        plane[slot] += (light * falloff * taper * taper * f64::from(clear[slot])) as f32;
    });
}

/// Walk the pixels of a box around a centre, handing each its offset.
fn for_box(
    edge: usize,
    cx: f64,
    cy: f64,
    reach: f64,
    mut visit: impl FnMut(usize, usize, f64, f64),
) {
    if !cx.is_finite() || !cy.is_finite() || !reach.is_finite() {
        return;
    }
    let low_x = (cx - reach).floor().max(0.0) as usize;
    let low_y = (cy - reach).floor().max(0.0) as usize;
    let high_x = ((cx + reach).ceil().max(0.0) as usize).min(edge.saturating_sub(1));
    let high_y = ((cy + reach).ceil().max(0.0) as usize).min(edge.saturating_sub(1));
    for y in low_y..=high_y.max(low_y) {
        if y >= edge {
            break;
        }
        for x in low_x..=high_x.max(low_x) {
            if x >= edge {
                break;
            }
            let dx = x as f64 + 0.5 - cx;
            let dy = y as f64 + 0.5 - cy;
            visit(x, y, dx, dy);
        }
    }
}

// ===========================================================================
// §7.16.6's join test, and the third condition round 1 needed
// ===========================================================================

/// Patches the disc is partitioned into (§7.16.6).
const PATCHES: usize = 64;

/// Patches across the square the disc is unrolled onto — 8 × 8 = 64, equal in
/// area because Shirley–Chiu is (§7.8 stage 4).
const PATCH_SIDE: usize = 8;

/// The bar condition A has to clear, in sRGB code values (§7.16.6).
const JOIN_BAR: f64 = 6.0;

/// The margin condition B has to clear, in points of variance share.
const WIRING_MARGIN: f64 = 25.0;

/// The ceiling condition C has to stay under, in percent of the disc.
///
/// **Placed after measuring both populations, which is stated rather than
/// hidden**: the four rejected round-1 emission fields score 59.88 / 72.80 /
/// 83.36 / 90.49% and this round's score 27–35%, so 45 is the midpoint of a
/// gap with nothing in it. A bar chosen before either measurement would have
/// been a guess, and the round-1 renders are exactly the control that makes
/// the choice checkable — the condition has to fail them, and does, by 15 to
/// 45 points.
const PLATEAU_CEILING: f64 = 45.0;

/// A pixel carrying at least this many sRGB codes of luminance is lit.
///
/// Four times the two-code floor: a pixel a reader can see *and* see into.
const LIT_CODES: f64 = 8.0;

/// A neighbourhood spanning less than this many sRGB codes is flat.
///
/// The project's own visibility floor, twice over: §11.11.1's ink definition
/// and §7.7's optics comparison both count a pixel as moved at **2 codes**.
const PLATEAU_CODES: f64 = 2.0;

/// Reference luminance every patch is renormalised to, in linear light — the
/// light the ramp's own Oklch lightness sits at, so the render's numbers are
/// on the scale §7.16.6's calibration table was measured on.
const PATCH_LUMINANCE: f64 = RAMP_LIGHTNESS * RAMP_LIGHTNESS * RAMP_LIGHTNESS;

/// Which patch each pixel belongs to, or `-1` outside the disc.
fn patch_map(size: u32) -> Vec<i16> {
    let edge = size as usize;
    let radius_px = DISC_RADIUS * f64::from(size);
    let centre = 0.5 * f64::from(size);
    let mut map = vec![-1_i16; edge * edge];
    for y in 0..edge {
        let py = (y as f64 + 0.5 - centre) / radius_px;
        for x in 0..edge {
            let px = (x as f64 + 0.5 - centre) / radius_px;
            if px * px + py * py > 1.0 {
                continue;
            }
            let (u, v) = from_disc(px, py);
            let cell_u = ((u * PATCH_SIDE as f64) as usize).min(PATCH_SIDE - 1);
            let cell_v = ((v * PATCH_SIDE as f64) as usize).min(PATCH_SIDE - 1);
            map[y * edge + x] = (cell_v * PATCH_SIDE + cell_u) as i16;
        }
    }
    map
}

/// The inked mask: §11.11.5's definition, two sRGB codes of Rec.709 luminance
/// from the plate's own ground at the same pixel.
fn inked(plate: &Pixmap, ground: &Pixmap) -> Vec<bool> {
    let left = flatness::luma_plane(plate);
    let right = flatness::luma_plane(ground);
    left.iter()
        .zip(&right)
        .map(|(a, b)| (a - b).abs() >= flatness::INK_CODES)
        .collect()
}

/// Condition A: the decider.
#[derive(Debug, Clone, Copy)]
struct ConditionA {
    median: f64,
    median_code_space: f64,
    patches: usize,
    ink: f64,
}

fn condition_a(plate: &Pixmap, ground: &Pixmap, patches: &[i16]) -> ConditionA {
    let pixels = plate.pixels();
    let mask = inked(plate, ground);
    let mut linear = vec![[0.0_f64; 3]; PATCHES];
    let mut coded = vec![[0.0_f64; 3]; PATCHES];
    let mut counts = vec![0_u64; PATCHES];
    let mut disc = 0_u64;
    for (slot, patch) in patches.iter().enumerate() {
        if *patch < 0 {
            continue;
        }
        disc += 1;
        if !mask[slot] {
            continue;
        }
        let pixel = pixels[slot].demultiply();
        let index = *patch as usize;
        let channels = [
            f64::from(pixel.red()) / 255.0,
            f64::from(pixel.green()) / 255.0,
            f64::from(pixel.blue()) / 255.0,
        ];
        for lane in 0..3 {
            linear[index][lane] += srgb_to_linear(channels[lane]);
            coded[index][lane] += channels[lane] * 255.0;
        }
        counts[index] += 1;
    }

    let mut colours: Vec<[f64; 3]> = Vec::new();
    let mut coded_colours: Vec<[f64; 3]> = Vec::new();
    for index in 0..PATCHES {
        if counts[index] == 0 {
            continue;
        }
        let count = counts[index] as f64;
        let mean = Rgb::new(
            linear[index][0] / count,
            linear[index][1] / count,
            linear[index][2] / count,
        );
        let luminance = mean.luma();
        if luminance > 0.0 {
            let scaled = mean.scale(PATCH_LUMINANCE / luminance).to_srgb();
            colours.push([
                255.0 * scaled.r.clamp(0.0, 1.0),
                255.0 * scaled.g.clamp(0.0, 1.0),
                255.0 * scaled.b.clamp(0.0, 1.0),
            ]);
        }
        let mean_code = Rgb::new(
            coded[index][0] / count,
            coded[index][1] / count,
            coded[index][2] / count,
        );
        let code_luma = mean_code.luma();
        if code_luma > 0.0 {
            let reference = 255.0
                * Rgb::new(PATCH_LUMINANCE, PATCH_LUMINANCE, PATCH_LUMINANCE)
                    .to_srgb()
                    .r;
            let factor = reference / code_luma;
            coded_colours.push([
                (mean_code.r * factor).clamp(0.0, 255.0),
                (mean_code.g * factor).clamp(0.0, 255.0),
                (mean_code.b * factor).clamp(0.0, 255.0),
            ]);
        }
    }

    ConditionA {
        median: median_pairwise(&colours),
        median_code_space: median_pairwise(&coded_colours),
        patches: colours.len(),
        ink: if disc == 0 {
            0.0
        } else {
            mask.iter()
                .zip(patches)
                .filter(|(is_ink, patch)| **is_ink && **patch >= 0)
                .count() as f64
                / disc as f64
        },
    }
}

/// The median of every pairwise Euclidean distance in a set of colours.
fn median_pairwise(colours: &[[f64; 3]]) -> f64 {
    if colours.len() < 2 {
        return 0.0;
    }
    let mut distances = Vec::with_capacity(colours.len() * (colours.len() - 1) / 2);
    for (index, left) in colours.iter().enumerate() {
        for right in &colours[index + 1..] {
            let (dr, dg, db) = (left[0] - right[0], left[1] - right[1], left[2] - right[2]);
            distances.push((dr * dr + dg * dg + db * db).sqrt());
        }
    }
    distances.sort_by(|left, right| {
        left.partial_cmp(right)
            .unwrap_or(core::cmp::Ordering::Equal)
    });
    let middle = distances.len() / 2;
    if distances.len() % 2 == 0 {
        0.5 * (distances[middle - 1] + distances[middle])
    } else {
        distances[middle]
    }
}

/// Condition B: the between-patch variance share of the hue channel, read as a
/// signed delta from the ramp's red end so the ramp's 170° arc is a monotone
/// scalar with no wrap in it.
fn condition_b(plate: &Pixmap, ground: &Pixmap, patches: &[i16]) -> f64 {
    let pixels = plate.pixels();
    let mask = inked(plate, ground);
    let mut sums = vec![0.0_f64; PATCHES];
    let mut counts = vec![0.0_f64; PATCHES];
    let mut values: Vec<(usize, f64)> = Vec::new();
    for (slot, patch) in patches.iter().enumerate() {
        if *patch < 0 || !mask[slot] {
            continue;
        }
        let pixel = pixels[slot].demultiply();
        let srgb = palette::Srgb::new(
            f64::from(pixel.red()) / 255.0,
            f64::from(pixel.green()) / 255.0,
            f64::from(pixel.blue()) / 255.0,
        );
        let oklch = palette::Oklch::<f64>::from_color_unclamped(srgb);
        let hue = exeviz_render::palette::signed_hue_delta(RAMP_HUE_LOW, oklch.hue.into_degrees());
        let index = *patch as usize;
        sums[index] += hue;
        counts[index] += 1.0;
        values.push((index, hue));
    }
    if values.len() < 2 {
        return 0.0;
    }
    let grand: f64 = sums.iter().sum::<f64>() / counts.iter().sum::<f64>();
    let between: f64 = (0..PATCHES)
        .filter(|index| counts[*index] > 0.0)
        .map(|index| {
            let mean = sums[index] / counts[index];
            counts[index] * (mean - grand) * (mean - grand)
        })
        .sum();
    let total: f64 = values
        .iter()
        .map(|(_, value)| (value - grand) * (value - grand))
        .sum();
    if total <= 0.0 {
        return 0.0;
    }
    100.0 * between / total
}

/// Condition C: the share of the **lit** disc lying in flat plateaus.
///
/// A pixel is flat when the span of Rec.709 luminance over its 3 × 3
/// neighbourhood is under [`PLATEAU_CODES`], which is the difference this
/// document already treats as the boundary of what a reader can see. A span
/// rather than a gradient magnitude on purpose: a smooth ramp has a small
/// gradient and is not posterised, and posterisation *is* a neighbourhood in
/// which nothing happens next to an edge where everything does.
///
/// Two choices in it, and both were forced by measuring the first version:
///
/// * **Measured on the emission field alone**, with every mark suppressed. A
///   star field adds local variation over the whole sheet, and on the round-1
///   renders it masked the defect the condition exists to catch — the same
///   four sheets score 33–59% with their marks on and 60–90% with them off.
///   Marks cannot cure a posterised field and are not allowed to hide it.
/// * **Over lit pixels only**, a pixel counting as lit at [`LIT_CODES`]. Dark
///   sky is flat in *every* render, posterised or not, so counting it measures
///   the exposure rather than the picture; and §11.11.3's finding is exactly
///   that the defect is "a flat field **where the plate claimed data was**".
///
/// Returns `(lit share, whole-disc share, lit fraction)`, all in percent, so
/// the restriction can be read as well as applied.
fn condition_c(plate: &Pixmap, patches: &[i16]) -> (f64, f64, f64) {
    let luminance = flatness::luma_plane(plate);
    let edge = plate.width() as usize;
    let (mut flat_lit, mut lit) = (0_u64, 0_u64);
    let (mut flat_all, mut counted) = (0_u64, 0_u64);
    for (slot, patch) in patches.iter().enumerate() {
        if *patch < 0 {
            continue;
        }
        let (x, y) = (slot % edge, slot / edge);
        if x == 0 || y == 0 || x + 1 >= edge || y + 1 >= edge {
            continue;
        }
        let mut low = f64::MAX;
        let mut high = f64::MIN;
        for dy in 0..3 {
            for dx in 0..3 {
                let value = luminance[(y + dy - 1) * edge + (x + dx - 1)];
                low = low.min(value);
                high = high.max(value);
            }
        }
        let flat = high - low < PLATEAU_CODES;
        counted += 1;
        if flat {
            flat_all += 1;
        }
        if luminance[slot] >= LIT_CODES {
            lit += 1;
            if flat {
                flat_lit += 1;
            }
        }
    }
    if counted == 0 {
        return (0.0, 0.0, 0.0);
    }
    (
        100.0 * flat_lit as f64 / lit.max(1) as f64,
        100.0 * flat_all as f64 / counted as f64,
        100.0 * lit as f64 / counted as f64,
    )
}

// ===========================================================================
// The flow, measured the way §7.8 measures it
// ===========================================================================

/// Grid the fold measurement is taken on.
const FLOW_GRID: usize = 320;

/// Central-difference step, §7.8's own: 1/4096 of the square.
const FLOW_H: f64 = 1.0 / 4096.0;

/// What a given integration time does to the square.
#[derive(Debug, Clone, Copy)]
struct FlowReport {
    units: u32,
    folded: f64,
    min_det: f64,
    rms_residual: f64,
    peak_displacement: f64,
    median_displacement: f64,
    fold_window: f64,
}

/// `det J` and the boundary excursion of the flow at `units` of time,
/// measured **before** the boundary reflection — `fold_unit` is a deliberate
/// two-to-one map at the rim and a determinant taken through it would report
/// the plate's own intent as a defect (§7.8).
///
/// `step` is the central difference's own step and it is not a detail: a flow
/// that has stretched the square by a factor of a hundred has structure below
/// any fixed `h`, and a difference taken across it measures the sampling
/// rather than the map.
fn measure_flow_at(projection: &Projection, units: u32, step: f64) -> FlowReport {
    let mut folded = 0_u64;
    let mut min_det = f64::MAX;
    let mut residual = 0.0_f64;
    for gy in 0..FLOW_GRID {
        let v = (gy as f64 + 0.5) / FLOW_GRID as f64;
        for gx in 0..FLOW_GRID {
            let u = (gx as f64 + 0.5) / FLOW_GRID as f64;
            let (xr, yr) = projection.flow(units, u + step, v);
            let (xl, yl) = projection.flow(units, u - step, v);
            let (xu, yu) = projection.flow(units, u, v + step);
            let (xd, yd) = projection.flow(units, u, v - step);
            let dxdu = (xr - xl) / (2.0 * step);
            let dydu = (yr - yl) / (2.0 * step);
            let dxdv = (xu - xd) / (2.0 * step);
            let dydv = (yu - yd) / (2.0 * step);
            let det = dxdu * dydv - dxdv * dydu;
            if det < 0.0 {
                folded += 1;
            }
            min_det = min_det.min(det);
            residual += (det - 1.0) * (det - 1.0);
        }
    }
    let cells = (FLOW_GRID * FLOW_GRID) as f64;
    FlowReport {
        units,
        folded: 100.0 * folded as f64 / cells,
        min_det,
        rms_residual: (residual / cells).sqrt(),
        peak_displacement: 0.0,
        median_displacement: 0.0,
        fold_window: 0.0,
    }
}

/// The same, at §7.8's own step, plus the displacement statistics.
fn measure_flow(projection: &Projection, units: u32) -> FlowReport {
    let mut folded = 0_u64;
    let mut min_det = f64::MAX;
    let mut residual = 0.0_f64;
    let mut peak = 0.0_f64;
    let mut window = 0.0_f64;
    let mut displacements: Vec<f64> = Vec::with_capacity(FLOW_GRID * FLOW_GRID);
    for gy in 0..FLOW_GRID {
        let v = (gy as f64 + 0.5) / FLOW_GRID as f64;
        for gx in 0..FLOW_GRID {
            let u = (gx as f64 + 0.5) / FLOW_GRID as f64;
            let (x0, y0) = projection.flow(units, u, v);
            let (xr, yr) = projection.flow(units, u + FLOW_H, v);
            let (xl, yl) = projection.flow(units, u - FLOW_H, v);
            let (xu, yu) = projection.flow(units, u, v + FLOW_H);
            let (xd, yd) = projection.flow(units, u, v - FLOW_H);
            let dxdu = (xr - xl) / (2.0 * FLOW_H);
            let dydu = (yr - yl) / (2.0 * FLOW_H);
            let dxdv = (xu - xd) / (2.0 * FLOW_H);
            let dydv = (yu - yd) / (2.0 * FLOW_H);
            let det = dxdu * dydv - dxdv * dydu;
            if det < 0.0 {
                folded += 1;
            }
            min_det = min_det.min(det);
            residual += (det - 1.0) * (det - 1.0);
            let travel = ((x0 - u) * (x0 - u) + (y0 - v) * (y0 - v)).sqrt();
            displacements.push(travel);
            peak = peak.max(travel);
            window = window
                .max((-x0).max(x0 - 1.0).max(0.0))
                .max((-y0).max(y0 - 1.0).max(0.0));
        }
    }
    displacements.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    let cells = (FLOW_GRID * FLOW_GRID) as f64;
    FlowReport {
        units,
        folded: 100.0 * folded as f64 / cells,
        min_det,
        rms_residual: (residual / cells).sqrt(),
        peak_displacement: peak,
        median_displacement: displacements[displacements.len() / 2],
        fold_window: window,
    }
}

/// How correlated two layers of the stack are, and how far the material moved
/// between them.
///
/// The measurement that chooses the spacing. A stack whose layers are
/// *uncorrelated* is not a volume — it is N independent pictures averaged,
/// which flattens the contrast and, because the hue channel averages too,
/// desaturates the one thing this plate is for. A stack whose layers are
/// *identical* is one picture at N times the cost. What a real medium looks
/// like along a ray is neither: neighbouring depths resemble each other and
/// distant ones do not.
///
/// Returns `(median source separation in px at this canvas, Pearson
/// correlation of the two layers' brightness, correlation of their hue)`.
fn layer_coupling(sky: &Sky, size: u32, step: f64) -> (f64, f64, f64) {
    let volume = Volume::at(sky, size, 2, step, FRONT_DEPTH);
    let radius_px = DISC_RADIUS * f64::from(size);
    let centre = 0.5 * f64::from(size);
    let stride = (size / 96).max(1) as usize;
    let side = 2.0 * radius_px;
    let mut separations: Vec<f64> = Vec::new();
    let (mut near, mut far) = (Vec::new(), Vec::new());
    let (mut hue_near, mut hue_far) = (Vec::new(), Vec::new());
    let mut y = 0_usize;
    while y < size as usize {
        let py = (y as f64 + 0.5 - centre) / radius_px;
        let mut x = 0_usize;
        while x < size as usize {
            let px = (x as f64 + 0.5 - centre) / radius_px;
            if px * px + py * py <= 1.0 {
                let a = volume.source(0, x as f64 + 0.5, y as f64 + 0.5);
                let b = volume.source(1, x as f64 + 0.5, y as f64 + 0.5);
                separations
                    .push(((b.0 - a.0) * (b.0 - a.0) + (b.1 - a.1) * (b.1 - a.1)).sqrt() * side);
                let (ta, tb) = (axis_at(a.0, a.1), axis_at(b.0, b.1));
                near.push(sky.field.bright_at(ta));
                far.push(sky.field.bright_at(tb));
                hue_near.push(sky.stretch.position(sky.field.entropy_at_axis(ta)));
                hue_far.push(sky.stretch.position(sky.field.entropy_at_axis(tb)));
            }
            x += stride;
        }
        y += stride;
    }
    separations.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    (
        separations[separations.len() / 2],
        pearson(&near, &far),
        pearson(&hue_near, &hue_far),
    )
}

fn pearson(left: &[f64], right: &[f64]) -> f64 {
    let count = left.len() as f64;
    if count < 2.0 {
        return 0.0;
    }
    let mean_l = left.iter().sum::<f64>() / count;
    let mean_r = right.iter().sum::<f64>() / count;
    let mut cov = 0.0;
    let mut var_l = 0.0;
    let mut var_r = 0.0;
    for (a, b) in left.iter().zip(right) {
        cov += (a - mean_l) * (b - mean_r);
        var_l += (a - mean_l) * (a - mean_l);
        var_r += (b - mean_r) * (b - mean_r);
    }
    if var_l <= 0.0 || var_r <= 0.0 {
        return 0.0;
    }
    cov / (var_l * var_r).sqrt()
}

/// How far apart the preimages of two adjacent pixels are, in pixels.
///
/// One is the point where the flow has stretched the field to exactly the
/// sampling rate; far above it the render is sampling material that is no
/// longer neighbouring, which is aliasing and not structure. Measured on a
/// stride through the disc rather than on every pixel, because it is a
/// distribution and not a picture.
fn source_separation(projection: &Projection, units: u32, size: u32) -> (f64, f64, f64) {
    let radius_px = DISC_RADIUS * f64::from(size);
    let centre = 0.5 * f64::from(size);
    let stride = (size / 128).max(1) as usize;
    let mut separations: Vec<f64> = Vec::new();
    let mut y = 0_usize;
    while y < size as usize {
        let py = (y as f64 + 0.5 - centre) / radius_px;
        let mut x = 0_usize;
        while x + 1 < size as usize {
            let px = (x as f64 + 0.5 - centre) / radius_px;
            let qx = (x as f64 + 1.5 - centre) / radius_px;
            if px * px + py * py <= 1.0 && qx * qx + py * py <= 1.0 {
                let (u0, v0) = from_disc(px, py);
                let (u1, v1) = from_disc(qx, py);
                let (a, b) = projection.flow_back(units, u0, v0);
                let (c, d) = projection.flow_back(units, u1, v1);
                // The square's side is `2 · radius_px` pixels wide on screen.
                let side = 2.0 * radius_px;
                separations.push(((c - a) * (c - a) + (d - b) * (d - b)).sqrt() * side);
            }
            x += stride;
        }
        y += stride;
    }
    if separations.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let over = separations.iter().filter(|value| **value > 1.0).count() as f64;
    let total = separations.len() as f64;
    separations.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    (
        separations[separations.len() / 2],
        separations[(0.99 * (separations.len() - 1) as f64) as usize],
        100.0 * over / total,
    )
}

// ===========================================================================
// The plate face — for the PNG's provenance chunks only. Nothing registers it.
// ===========================================================================

/// The prototype's id. Deliberately not `astrograph`: nothing here is the
/// plate, and a PNG from this program must not claim to be one.
const ID: &str = "astrograph-proto";

/// The prototype's version. **Zero**: `PLATE_VERSION` 1 is PR 33c's to spend.
const PROTO_VERSION: u32 = 0;

#[derive(Debug, Clone, Copy, Default)]
struct AstrographProto;

impl Plate for AstrographProto {
    fn id(&self) -> &'static str {
        ID
    }

    fn version(&self) -> u32 {
        PROTO_VERSION
    }

    fn description(&self) -> &'static str {
        "PROTOTYPE (§7.16, PR 33a): the orrery's sky photographed rather than engraved"
    }

    fn requires(&self) -> Tier {
        Tier::Code
    }

    fn furniture_mode(&self) -> FurnitureMode {
        FurnitureMode::None
    }

    fn cost(&self) -> CostClass {
        CostClass::Medium
    }

    fn render(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        let sky = Sky::build(features, Entropy::Measured)?;
        let volume = Volume::build(&sky, opts.size);
        let mut caps = CapReport::none();
        caps.record_if(sky.stars_capped, "astrograph_stars");
        Ok(RenderOutput {
            pixmap: render_look(&sky, &volume, *opts, Look::SHIPPED),
            caps,
        })
    }

    fn ground(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        let sky = Sky::build(features, Entropy::Measured)?;
        Ok(RenderOutput::new(render_ground(&sky, *opts)))
    }
}

// ===========================================================================
// main
// ===========================================================================

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(sidecar), Some(outdir)) = (args.first(), args.get(1)) else {
        eprintln!(
            "usage: astrograph_proto <sidecar.json> <outdir> [size] [flow|sweep|one|score …]"
        );
        std::process::exit(2);
    };
    let size: u32 = args
        .get(2)
        .and_then(|value| value.parse().ok())
        .unwrap_or(2048);
    let extra = args.get(3).cloned().unwrap_or_default();
    let text = std::fs::read_to_string(sidecar).unwrap_or_else(|error| {
        eprintln!("reading {sidecar}: {error}");
        std::process::exit(2);
    });
    let features = Features::from_json_str(&text).unwrap_or_else(|error| {
        eprintln!("parsing {sidecar}: {error}");
        std::process::exit(2);
    });
    std::fs::create_dir_all(outdir).expect("output directory");
    let stem = std::path::Path::new(sidecar).file_stem().map_or_else(
        || "subject".to_owned(),
        |value| value.to_string_lossy().into_owned(),
    );

    let opts = RenderOpts::new(size, true);
    let patches = patch_map(size);
    let sky = Sky::build(&features, Entropy::Measured).expect("the sky builds");

    // Scoring somebody else's PNGs — round 1's, under round 2's condition C.
    if extra == "score" {
        for path in args.iter().skip(4) {
            match read_png(path) {
                Ok(pixmap) => {
                    let map = patch_map(pixmap.width());
                    let (lit, all, share) = condition_c(&pixmap, &map);
                    println!(
                        "{:<34} C = {lit:6.2}% of the lit disc ({share:5.2}% lit), {all:6.2}% of \
                         the whole disc",
                        short(path)
                    );
                }
                Err(error) => eprintln!("{path}: {error}"),
            }
        }
        return;
    }

    if extra == "stack" {
        // The spacing measurement: what a layer step buys, and where the
        // layers stop being a medium and start being an average.
        println!(
            "{:<8} {:>12} {:>14} {:>12}",
            "step", "sep (px)", "bright corr", "hue corr"
        );
        for step in [0.05_f64, 0.1, 0.15, 0.25, 0.375, 0.5, 0.75, 1.5] {
            let (sep, bright, hue) = layer_coupling(&sky, size, step);
            println!("{step:<8.3} {sep:>12.2} {bright:>14.3} {hue:>12.3}");
        }
        return;
    }

    if extra == "flow" {
        // The advection measurement §7.8 would ask for, at every integration
        // time this prototype might use.
        println!(
            "{:<6} {:>9} {:>9} {:>11} {:>11} {:>11} {:>11}",
            "units", "folded%", "min detJ", "rms|detJ-1|", "peak displ", "med displ", "fold window"
        );
        for units in [1_u32, 2, 4, 6, 8, 12, 16] {
            let report = measure_flow(&sky.projection, units);
            println!(
                "{:<6} {:>9.4} {:>9.4} {:>11.5} {:>11.4} {:>11.4} {:>11.4}",
                report.units,
                report.folded,
                report.min_det,
                report.rms_residual,
                report.peak_displacement,
                report.median_displacement,
                report.fold_window,
            );
        }
        // Is that folding the *map's* or the *measurement's*? A stretching
        // flow has structure below any fixed central-difference step, so the
        // same map is re-measured at four steps: a fold that is real does not
        // go away as `h` shrinks, and one that is the estimator's does.
        println!(
            "\n{:<6} {:>10} {:>9} {:>9} {:>11}",
            "units", "h", "folded%", "min detJ", "rms|detJ-1|"
        );
        for units in [1_u32, 2, 4, 6] {
            for step in [1.0 / 4096.0, 1.0 / 16384.0, 1.0 / 65536.0, 1.0 / 262144.0] {
                let report = measure_flow_at(&sky.projection, units, step);
                println!(
                    "{:<6} {:>10.2e} {:>9.4} {:>9.4} {:>11.5}",
                    units, step, report.folded, report.min_det, report.rms_residual,
                );
            }
        }
        // And the limit that actually decides the integration time: once the
        // flow has stretched the field below the pixel, neighbouring pixels
        // stop sampling neighbouring material and the picture is aliasing
        // rather than filaments. Reported in pixels of source separation
        // between horizontally adjacent pixels, at this canvas.
        println!(
            "\n{:<6} {:>12} {:>12} {:>12}",
            "units", "median sep", "p99 sep", "over 1 px %"
        );
        for units in [1_u32, 2, 3, 4, 6, 8] {
            let (median, p99, aliased) = source_separation(&sky.projection, units, size);
            println!("{units:<6} {median:>12.3} {p99:>12.3} {aliased:>12.2}");
        }
        return;
    }

    let ramp = HueRamp::new(RAMP_CHROMA);
    let (low, mid, high) = ramp.realised_chroma();
    println!(
        "{stem}: {} stars ({} vaned), {} thunks, code share {:.1}% (all three classes), claimed \
         code {:.1}% of the sky, mean tone {:.4}",
        sky.stars.len(),
        sky.spiked(),
        sky.thunks.len(),
        100.0 * sky.code_share,
        100.0 * sky.field.claimed_code_share(),
        sky.field.mean_tone,
    );
    println!(
        "{stem}: hue stretch p2 {:.0} p98 {:.0} of 4096; clips {:.1}% of the code region and \
         {:.1}% of the sky; the code region occupies {:.1}% of the ramp",
        sky.stretch.low,
        sky.stretch.high,
        100.0 * sky.stretch.code_clipped,
        100.0 * sky.stretch.sky_clipped,
        100.0 * sky.stretch.code_occupancy,
    );
    println!(
        "{stem}: authored chroma {RAMP_CHROMA:.3}; realised after gamut mapping {low:.3} (red) \
         {mid:.3} (mid) {high:.3} (teal)",
    );
    println!(
        "{stem}: {} communities, {} with three or more placed members, median rms radius {:.3} \
         of the disc — reported, not drawn (§7.16.3)",
        sky.communities.total, sky.communities.drawn_size, sky.communities.median_rms,
    );
    let volume = Volume::build(&sky, size);
    let (tone_q, bright_q, widened) = sky.field.range();
    println!(
        "{stem}: engraved tone p5/p50/p95 {:.4} / {:.4} / {:.4} (a factor of {:.1}); stretched \
         brightness {:.5} / {:.4} / {:.4} (a factor of {:.0}), so the chain widens the field's own \
         range {widened:.0}-fold before the haze and the shoulder",
        tone_q[0],
        tone_q[1],
        tone_q[2],
        tone_q[2] / tone_q[0].max(1e-9),
        bright_q[0],
        bright_q[1],
        bright_q[2],
        bright_q[2] / bright_q[0].max(1e-9),
    );
    println!(
        "{stem}: the stack is {} layers at stir times {:.2}…{:.2}, transports at 1/{} resolution",
        volume.depths.len(),
        volume.depths.first().copied().unwrap_or_default(),
        volume.depths.last().copied().unwrap_or_default(),
        TRANSPORT_STEP,
    );
    println!(
        "{stem}: {} entropy windows of {} bytes — {:.1} windows per patch at {PATCHES} patches",
        features.bytes.entropy.values_q.len(),
        features.bytes.entropy.window,
        features.bytes.entropy.values_q.len() as f64 / PATCHES as f64,
    );

    let volume = Volume::build(&sky, size);

    if extra == "look" {
        // The stack sweep, as pictures: how many layers, and how far apart.
        // The `stack` mode says which are legal; this one says which reads.
        let map = patch_map(size);
        for (count, step) in [
            (1_usize, 0.10_f64),
            (4, 0.10),
            (8, 0.05),
            (8, 0.10),
            (8, 0.20),
            (16, 0.10),
            (8, 0.75),
        ] {
            let volume = Volume::at(&sky, size, count, step, FRONT_DEPTH);
            let look = Look {
                layers: count,
                ..Look::SHIPPED
            };
            let pixmap = render_look(&sky, &volume, opts, look);
            println!(
                "{count:>2} layers at {step:.3}: C = {:.2}%",
                condition_c(&pixmap, &map).0
            );
            write_png(
                &pixmap,
                &features,
                &format!("{outdir}/{stem}-L{count}-s{:.0}.png", step * 1000.0),
            );
        }
        return;
    }

    if extra == "one" {
        let pixmap = render_look(&sky, &volume, opts, Look::SHIPPED);
        write_png(&pixmap, &features, &format!("{outdir}/{stem}-one.png"));
        return;
    }

    if extra == "driver" || extra == "sweep" {
        println!("{:<10} {:>10} {:>10}", "chroma", "A (codes)", "B (%)");
        for chroma in [0.0, 0.01, 0.02, 0.04, 0.08, 0.12] {
            let pixmap = render_look(&sky, &volume, opts, Look::driver(chroma));
            let ground = render_ground(&sky, opts);
            let a = condition_a(&pixmap, &ground, &patches);
            let b = condition_b(&pixmap, &ground, &patches);
            println!("{chroma:<10.2} {:>10.2} {:>10.2}", a.median, b);
            if extra == "driver" {
                let path = format!("{outdir}/{stem}-driver-c{:.0}.png", chroma * 1000.0);
                write_png(&pixmap, &features, &path);
            }
        }
        return;
    }

    println!(
        "{:<16} {:>9} {:>9} {:>7} {:>7} {:>8} {:>8} {:>7} {:>7}",
        "variant", "A", "A(code)", "B%", "C%", "patches", "ink%", "M", "F%"
    );
    let mut plate_a = [0.0_f64; 2];
    let mut plate_b = [0.0_f64; 2];
    let mut plate_c = [0.0_f64; 2];
    let mut permuted_b = [0.0_f64; 2];
    let mut seeded_a = [0.0_f64; 2];
    let mut seeded_b = [0.0_f64; 2];
    let mut seeded_c = [0.0_f64; 2];
    for (lane, marks) in [(0_usize, true), (1_usize, false)] {
        for variant in [Entropy::Measured, Entropy::Flattened, Entropy::Permuted] {
            let sky = Sky::build(&features, variant).expect("the sky builds");
            let look = Look {
                marks,
                ..Look::SHIPPED
            };
            let pixmap = render_look(&sky, &volume, opts, look);
            let ground = render_ground(&sky, opts);
            let a = condition_a(&pixmap, &ground, &patches);
            let b = condition_b(&pixmap, &ground, &patches);
            let c = condition_c(&pixmap, &patches).0;
            let measured = flatness::measure_plate(&pixmap, opts, FurnitureMode::None);
            let suffix = if marks { "" } else { "-field" };
            let name = format!("{}{suffix}", variant.tag());
            write_png(&pixmap, &features, &format!("{outdir}/{stem}-{name}.png"));
            if variant == Entropy::Measured {
                plate_a[lane] = a.median;
                plate_b[lane] = b;
                plate_c[lane] = c;
            }
            if variant == Entropy::Permuted {
                permuted_b[lane] = b;
            }
            println!(
                "{name:<16} {:>9.2} {:>9.2} {:>7.2} {:>7.2} {:>8} {:>8.2} {:>7.2} {:>7.2}",
                a.median,
                a.median_code_space,
                b,
                c,
                a.patches,
                100.0 * a.ink,
                measured.median_sigma,
                measured.flat_percent,
            );
        }
        // The fallback, rendered beside the honest one so the choice is by eye
        // and not by argument: the same stack, modulated by seeded fractal
        // noise in material coordinates. Its own controls are rendered too,
        // because a fallback that cannot be measured is not an option.
        for variant in [Entropy::Measured, Entropy::Permuted] {
            let sky = Sky::build(&features, variant).expect("the sky builds");
            let look = Look {
                marks,
                ..Look::SEEDED
            };
            let pixmap = render_look(&sky, &volume, opts, look);
            let ground = render_ground(&sky, opts);
            let a = condition_a(&pixmap, &ground, &patches);
            let b = condition_b(&pixmap, &ground, &patches);
            let c = condition_c(&pixmap, &patches).0;
            let measured = flatness::measure_plate(&pixmap, opts, FurnitureMode::None);
            let suffix = if marks { "" } else { "-field" };
            let name = format!("seeded-{}{suffix}", variant.tag());
            write_png(&pixmap, &features, &format!("{outdir}/{stem}-{name}.png"));
            if variant == Entropy::Measured {
                seeded_a[lane] = a.median;
                seeded_b[lane] = b;
                seeded_c[lane] = c;
            } else {
                seeded_b[lane] -= b;
            }
            println!(
                "{name:<16} {:>9.2} {:>9.2} {:>7.2} {:>7.2} {:>8} {:>8.2} {:>7.2} {:>7.2}",
                a.median,
                a.median_code_space,
                b,
                c,
                a.patches,
                100.0 * a.ink,
                measured.median_sigma,
                measured.flat_percent,
            );
        }
    }
    for (lane, what) in [(0_usize, "sheet"), (1_usize, "field")] {
        println!(
            "{stem} seeded ({what}): A = {:.2}, B margin = {:.2}, C = {:.2}% — the fallback, \
             whose finest structural band is not a measurement",
            seeded_a[lane], seeded_b[lane], seeded_c[lane],
        );
        println!(
            "{stem} ({what}): A = {:.2} of {JOIN_BAR:.0} — {}; B = {:.2}% against {:.2}%, margin \
             {:.2} of {WIRING_MARGIN:.0} — {}; C = {:.2}% of {PLATEAU_CEILING:.0}% — {}",
            plate_a[lane],
            verdict(plate_a[lane] >= JOIN_BAR),
            plate_b[lane],
            permuted_b[lane],
            plate_b[lane] - permuted_b[lane],
            verdict(plate_b[lane] - permuted_b[lane] > WIRING_MARGIN),
            plate_c[lane],
            verdict(plate_c[lane] <= PLATEAU_CEILING),
        );
    }
}

fn verdict(passed: bool) -> &'static str {
    if passed {
        "clears"
    } else {
        "FAILS"
    }
}

fn short(path: &str) -> String {
    std::path::Path::new(path).file_name().map_or_else(
        || path.to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// Read a finished PNG back, so a render from an earlier round can be scored
/// under a condition that did not exist when it was made.
fn read_png(path: &str) -> Result<Pixmap, String> {
    let file = std::fs::File::open(path).map_err(|error| format!("{error}"))?;
    let mut reader = png::Decoder::new(file)
        .read_info()
        .map_err(|error| format!("{error}"))?;
    let mut buffer = vec![0_u8; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buffer)
        .map_err(|error| format!("{error}"))?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return Err(format!(
            "{:?}/{:?}, wanted 8-bit RGBA",
            info.color_type, info.bit_depth
        ));
    }
    let mut pixmap = Pixmap::new(info.width, info.height).ok_or("a square canvas")?;
    for (slot, pixel) in pixmap.pixels_mut().iter_mut().enumerate() {
        let base = slot * 4;
        // The renders are opaque, so straight and premultiplied agree.
        *pixel = tiny_skia::ColorU8::from_rgba(
            buffer[base],
            buffer[base + 1],
            buffer[base + 2],
            buffer[base + 3],
        )
        .premultiply();
    }
    Ok(pixmap)
}

/// Writing files is the example's job, not the library's (invariant B1).
fn write_png(pixmap: &Pixmap, features: &Features, path: &str) {
    let metadata =
        exeviz_render::png::PngMetadata::new(features, &AstrographProto, &CapReport::none());
    let encoded = exeviz_render::png::encode(pixmap, &metadata).expect("the PNG encodes");
    std::fs::write(path, encoded).expect("writing the render");
}
