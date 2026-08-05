//! The two measured channels, sampled along the shared axis: **the orrery's
//! tone field, and the window entropy the orrery has nowhere to put** (§7.16.2).
//!
//! # What is inherited, and what "inherited" means here
//!
//! Every constant in the first half of this file is §7.8's, at §7.8's value.
//! The astrograph declares them rather than reaching for them, which is
//! §7.2.6's rule read the only way it can be read for numbers like these: they
//! are **art that is tuned** — [`NEBULA_PEAK`] decides how bright a
//! high-entropy blob gets, [`CLOUD_LOW`] and [`CLOUD_HIGH`] how much of the
//! sheet instruction packing earns — and §7.2.6's line is that a shared module
//! holds numerics that are *right*, not art that is *tuned*. §11.9 prices a
//! shared constant at 143 goldens against a plate's 11.
//!
//! **What that costs is a drift channel and it is declared rather than
//! papered over.** Two plates now carry §7.8's tone constants and nothing in
//! the compiler binds them: re-tune the orrery's [`NEBULA_PEAK`] and this
//! plate's sky stops being the same sky, silently. The cheapest available
//! binding is a *measurement* rather than a shared constant, and it is
//! `the_two_plates_agree_about_where_the_sky_is_bright` in
//! `exeviz-render/tests/sky_registration.rs` — which compares the two plates'
//! mean tone and code share over the same sidecar through their own public
//! `describe`, from outside both of them (a plate may not reach into another
//! plate's module, and `scripts/lint-wall.sh` check 6 enforces it). That test
//! fails the day either plate re-tunes one of these numbers, which is the
//! property a shared constant would have given and the only part of it this
//! plate is entitled to.
//!
//! # What is this plate's own
//!
//! Two things, and both are in the second half of the file:
//!
//! * **the hue channel** — raw window entropy per bin, which the orrery does
//!   not carry at all. §7.16.2 measures what one ink cannot hold: over claimed
//!   code, 42.1% to 85.0% of the entropy variance is unrecoverable from the
//!   engraved tone, against 0.1–0.3% over data bytes where the tone already
//!   *is* an entropy map.
//! * **the photographic stretch** ([`stretch_tone`]) — an `asinh` knee, a
//!   log-histogram equalisation and an exponent, which is what turns an
//!   engraver's factor-of-ten tone range into light.
//!
//! # The stretch is monotone at a pixel and the sheet is not
//!
//! Every step of [`stretch_tone`] is monotone in the measured tone, and that
//! does **not** make the finished sheet monotone in it: the haze is a spatial
//! average and no per-pixel monotonicity survives one (§11.8.1 rule 1's rows 20
//! and 22). §7.16.4's row says the ordering with a figure and a stage rather
//! than the word "monotone", and this plate's
//! `the_finished_sheet_still_ranks_the_measured_tone` measures it.

use exeviz_core::features::{ByteClass, ClassRun, EntropyCurve, Features};

use crate::address::AddressMap;
use crate::field::sky::Axis;
use crate::plate::RenderError;
use crate::seed::LayerNoise;

/// Bins the field is sampled into along the axis (`4^9`), §7.8's own count.
pub(super) const TONE_BINS: usize = 1 << 18;

/// Peak tone of the nebulosity over data bytes (§7.8).
pub(super) const NEBULA_PEAK: f64 = 0.66;

/// Floor of the nebulosity (§7.8).
pub(super) const NEBULA_FLOOR: f64 = 0.055;

/// Exponent on normalised entropy in the nebulosity term (§7.8).
pub(super) const NEBULA_EXPONENT: f64 = 1.35;

/// Tone of the veil over unclaimed executable bytes (§7.8, §7.2.3 tier 2).
pub(super) const VEIL_TONE: f64 = 0.115;

/// Tone of the cloud over claimed code at the loosest instruction packing.
pub(super) const CLOUD_LOW: f64 = 0.062;

/// Tone of the cloud over claimed code at the tightest packing.
pub(super) const CLOUD_HIGH: f64 = 0.275;

/// Mean decoded instruction length that reads as loose packing, in bytes.
pub(super) const PACKING_LOOSE_LEN: f64 = 6.0;

/// Mean decoded instruction length that reads as tight packing, in bytes.
pub(super) const PACKING_TIGHT_LEN: f64 = 2.4;

/// Tone of an import-stub run (§7.8).
pub(super) const STUB_TONE: f64 = 0.03;

/// Tone of padding — zero runs and pad runs (§7.8).
pub(super) const PAD_TONE: f64 = 0.012;

/// Width of the hue dither, in entropy quanta (the curve's own step is 1).
///
/// The entropy curve is quantised to 4,096 levels per window and read at window
/// resolution, so a plateau in `values_q` is a plateau in hue with a hard edge
/// at its border — which is §7.2.1 corollary 2's hard edge arriving through the
/// *data* rather than through a decision. A centred dither of **half a
/// quantum**, indexed by the bin so that it is a pure function of position
/// (§6.3), spreads that step across the boundary without moving the field's
/// mean or its ordering at any scale a patch can see.
///
/// It is also the one reason this plate's tone field is not bit-identical to
/// the orrery's: the dither perturbs the *entropy* the nebulosity term reads,
/// so over data bytes the two plates' tone differs by up to half a quantum of
/// entropy through [`NEBULA_EXPONENT`]. The cross-plate test quotes the
/// resulting difference in mean tone rather than asserting equality, and that
/// is the honest form of §7.16.2's "the orrery's tone field, unchanged".
pub(super) const HUE_DITHER_QUANTA: f64 = 0.5;

/// One span of claimed code with a known instruction packing.
#[derive(Debug, Clone, Copy)]
pub(super) struct PackingSpan {
    pub(super) start: u64,
    pub(super) end: u64,
    pub(super) packing: f32,
}

/// The tone one byte class earns (§7.8's three signals).
pub(super) fn tone_for(class: ByteClass, entropy: f64, packing: f64) -> f64 {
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

/// Instruction packing in `[0, 1]` from a span's mean decoded length (§7.8).
pub(super) fn packing_from_mean_len(mean_len: f64) -> f64 {
    if !mean_len.is_finite() || mean_len <= 0.0 {
        return 0.5;
    }
    ((PACKING_LOOSE_LEN - mean_len) / (PACKING_LOOSE_LEN - PACKING_TIGHT_LEN)).clamp(0.0, 1.0)
}

/// The entropy curve's own p5/p95, which the **nebulosity** is stretched
/// against — the orrery's, unchanged.
///
/// The hue channel has its own, different stretch, fitted to the claimed-code
/// region because that is where §7.16.2 measured the ramp to have work to do
/// ([`super::emission::CodeStretch`]).
fn entropy_range(entropy: &EntropyCurve) -> (f64, f64) {
    if entropy.values_q.is_empty() {
        return (0.0, 4_096.0);
    }
    let mut sorted: Vec<u16> = entropy.values_q.clone();
    sorted.sort_unstable();
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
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
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap
)]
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
    #[allow(clippy::cast_sign_loss)]
    let a = f64::from(values[index.clamp(0, last) as usize]);
    #[allow(clippy::cast_sign_loss)]
    let b = f64::from(values[(index + 1).clamp(0, last) as usize]);
    a + (b - a) * fraction
}

/// Percentile of the tone distribution that sets the `asinh` knee.
const SOFT_PCT: f64 = 0.55;

/// Percentile that maps to full scale.
const FULL_PCT: f64 = 0.999;

/// Weight of the log-histogram equalisation in the blend.
const EQ_MIX: f64 = 0.45;

/// Bins in the log-histogram equalisation.
const EQ_BINS: usize = 2048;

/// Exponent applied after the stretch — the emission transfer.
///
/// The stretch spends contrast where the tone actually lives, which is what
/// makes the code region's packing texture visible; this puts the darkness back
/// underneath it, so the sheet runs from a blazing core to a faint wisp rather
/// than sitting in the middle.
///
/// **5.00 is a deliberate trade and not a tuning, and §7.16.7 records what it
/// buys and what it costs.** The reference photographs are simultaneously
/// narrow in tone and rich in fine structure; this plate cannot be both,
/// because its only source of local contrast is its global contrast — the field
/// is smooth, so a narrow tonal band is a flat one. Measured over the
/// prototype's sweep, with the gain compensating to hold the median:
///
/// | exponent | 2.40 | 3.60 | **5.00** | 6.50 | 8.00 |
/// |---|---|---|---|---|---|
/// | flatness `C`, `kernel32` | 21.40 | 18.28 | **16.18** | 14.56 | 13.85 |
/// | flatness `C`, `ls` | 19.17 | 13.91 | **9.97** | 7.27 | 5.57 |
/// | median luminance, `ls` | 96 | 86 | **72** | 58 | 48 |
///
/// 5.00 is the last point at which both subjects' medians are inside the
/// references' 70–103, and it costs the 95th percentile of luminance: 218
/// against the references' 99–188.
///
/// **It is also what moved §7.16.4's ordering figure from 0.9888 to 0.9640**
/// (rule 1's row 22): the transfer is strictly monotone at every exponent — the
/// volume integral alone ranks the field at ρ = 1.00000 either way — and making
/// the field three times more contrasty makes the *haze* a bigger violation of
/// the ordering, because a spatial average moves a pixel by an amount
/// proportional to the difference between it and its neighbours.
pub(super) const BRIGHT_EXPONENT: f64 = 5.00;

/// The two channels, sampled along the axis, plus the tone's photographic
/// stretch.
#[derive(Debug, Clone)]
pub(super) struct Field {
    /// The orrery's tone through [`stretch_tone`].
    pub(super) bright: Vec<f32>,
    /// Raw window entropy per bin, in quanta — the hue channel's driver.
    pub(super) entropy: Vec<f32>,
    /// Which bins are *claimed* code, which is the region §7.16.2 fits the hue
    /// stretch to.
    pub(super) claimed_code: Vec<bool>,
    /// Mean engraved tone over the axis, reported by `super::describe`.
    pub(super) mean_tone: f64,
}

/// Every step of the tone chain is monotone in the measured tone.
///
/// **And that does not make the composite monotone**, which is the inference
/// §11.8.1 rule 1's row 20 exists to record as false. The haze is a spatial
/// average, not a step of this chain, so a brighter place on the orrery is a
/// brighter place here only to a rank correlation of 0.9285 with every term of
/// the chain on — 0.9640 over the emission field alone (§7.16.4).
///
/// **There is no emission floor**, and its absence is measured rather than
/// assumed: `floor + (1 − floor)·x^k` is the one operation that provably cannot
/// cost §7.16.4's ordering anything, and a pedestal under the field compresses
/// the relative contrast of everything standing on it — at this exponent a
/// floor of 0.055 takes flatness `C` from 16.18% to 26.96% on `kernel32` and
/// from 9.97% to 27.42% on `ls`. The picture goes with the number: hazier, and
/// less like a photograph. So the transfer is `x^k` and the floor is not a
/// parameter of this plate (§7.16.7's round-5 amendment).
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub(super) fn stretch_tone(tone: &[f32]) -> Vec<f32> {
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
    /// Sample both channels along the axis, once per bin, and stretch the tone.
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    pub(super) fn build(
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
        // The engraved tone itself is not kept past this point: what the plate
        // draws is `bright`, and what it *reports* is the mean, which is the
        // quantity the cross-plate test compares against the orrery's
        // (`tone`'s module docs). A per-bin copy nothing reads is a second
        // channel a reader would look for a meaning in.
        Field {
            bright,
            entropy: raw,
            claimed_code,
            mean_tone,
        }
    }

    /// A bin-interpolated read of one channel.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap
    )]
    fn sample(values: &[f32], t: f64) -> f64 {
        if values.is_empty() || !t.is_finite() {
            return 0.0;
        }
        let scaled = t.clamp(0.0, 1.0) * (values.len() as f64) - 0.5;
        let base = scaled.floor();
        let fraction = scaled - base;
        let index = base as i64;
        let last = values.len() as i64 - 1;
        #[allow(clippy::cast_sign_loss)]
        let lo = f64::from(values[index.clamp(0, last) as usize]);
        #[allow(clippy::cast_sign_loss)]
        let hi = f64::from(values[(index + 1).clamp(0, last) as usize]);
        lo + (hi - lo) * fraction
    }

    /// The stretched brightness at an axis position — the emission field.
    pub(super) fn bright_at(&self, t: f64) -> f64 {
        Field::sample(&self.bright, t)
    }

    /// The raw window entropy at an axis position — the hue driver.
    pub(super) fn entropy_at_axis(&self, t: f64) -> f64 {
        Field::sample(&self.entropy, t)
    }

    /// Share of the sky the *claimed*-code class holds.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn claimed_code_share(&self) -> f64 {
        let count = self.claimed_code.iter().filter(|flag| **flag).count();
        count as f64 / (TONE_BINS as f64)
    }
}

/// Claimed-code spans with their instruction packing, from `CodeTexture`
/// (§3.5) — §7.8's third tone signal and §7.2.3 tier 2's third fix.
///
/// # Errors
/// A `code.texture` run whose base64 payload is present but undecodable, which
/// §9.1 makes a malformed-sidecar error rather than a panic.
pub(super) fn packing_spans(
    features: &Features,
    map: &AddressMap,
) -> Result<Vec<PackingSpan>, RenderError> {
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
