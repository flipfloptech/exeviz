//! The tone field and the stipple that renders it (design §7.8).
//!
//! > **stipple** — the tone field: nebulosity from data bytes × entropy, a
//! > fainter veil over *unclaimed* executable bytes, and a faint cloud over
//! > claimed code whose density is instruction packing from `CodeTexture`.
//!
//! Three signals, and the second and third are §7.2.3 tier 2 in the flesh:
//! this plate is the design's model for the sparse-subject rule, and the fix
//! it names is "*three more fields on the page, not three fudges*". The veil
//! and the cloud exist because 327 marks cannot fill a 1.4 Mpx disc and the
//! surplus has to be spent on `Features` the plate was not yet reading.
//!
//! # The field lives on the axis, not on the canvas
//!
//! Tone is a function of **axis position**, sampled into
//! [`TONE_BINS`] bins, and the stipple is rejection-sampled *in axis space*:
//! draw `t` uniformly, accept with probability `tone(t)`, project the accepted
//! point through all four stages of [`project`](super::project). Two
//! consequences, and both are why it is done this way:
//!
//! * The projection is area-preserving end to end — a Hilbert fold is a
//!   bijection of cells and Shirley–Chiu is area-preserving — so *uniform in
//!   `t`* is *uniform on the disc*, and accepting with probability `tone`
//!   gives a spatial density proportional to `tone`. No Jacobian, no
//!   correction term.
//! * A dot is therefore a *byte*, drawn where that byte's own address puts it,
//!   through the same warp that moved the stars. The nebulosity and the
//!   constellations cannot come apart, which is the §7.8 sentence about one
//!   coordinate system doing its work.
//!
//! Sampling in image space and inverting the projection was the alternative,
//! and it is worse in the way that matters: the warp's inverse is
//! first-order only ([`Noise::unwarp`](crate::field::noise::Noise::unwarp)),
//! so the tone a pixel got would disagree with the byte a star was placed
//! from by up to the warp's own residual.
//!
//! # `"churn"`
//!
//! A tone field driven by the axis alone is a 1-D signal wrapped onto a curve,
//! and it reads as one: the nebulosity comes out in filaments that follow the
//! fold. The `"churn"` layer (§6.1) multiplies it by a two-octave fractal sum
//! evaluated in **plane** coordinates, which is what gives a nebula the
//! cloud structure it needs to look like weather rather than like wiring. It
//! is a *modulation* of a measured field and never a source of one: it cannot
//! put nebulosity where the bytes are dark, because it multiplies.

use exeviz_core::features::{ByteClass, ClassRun, EntropyCurve};

use crate::field::noise::Noise;

/// Bins the tone field is sampled into along the axis.
///
/// `2^18`, which is `4^9` — a whole number of Hilbert sub-squares, so a bin is
/// a compact 8×8 patch of the order-12 lattice rather than a shape that
/// straddles quadrant boundaries. At 2048² that patch is about 1.2 px across,
/// so the field resolves to roughly a pixel and no finer, which is the right
/// place to stop: below a pixel the stipple's own sampling noise dominates
/// anything the field could say.
pub(super) const TONE_BINS: usize = 1 << 18;

/// Peak tone of the nebulosity over data bytes (§7.8).
pub(super) const NEBULA_PEAK: f64 = 0.66;

/// Floor of the nebulosity, so a low-entropy data region is dim rather than
/// absent — a completely empty region reads as a hole punched in the plate.
pub(super) const NEBULA_FLOOR: f64 = 0.055;

/// Exponent on normalised entropy in the nebulosity term.
///
/// §7.4.3's caveat applies and is the reason this is not 1.6: "the mapping was
/// flatter than the data", and entropy inside one binary spans perhaps two
/// bits. The plate stretches against its own distribution (see
/// [`ToneField::build`]) and then applies a mild exponent, rather than
/// applying a steep one to an unstretched signal.
pub(super) const NEBULA_EXPONENT: f64 = 1.35;

/// Tone of the veil over **unclaimed** executable bytes (§7.2.3 tier 2).
///
/// "Fainter" than the nebulosity, and deliberately flat: the plate is saying
/// *there are executable bytes here that no function claimed*, which is a
/// binary fact and not a graded one.
pub(super) const VEIL_TONE: f64 = 0.115;

/// Tone of the cloud over **claimed** code at the loosest instruction packing.
pub(super) const CLOUD_LOW: f64 = 0.062;

/// Tone of the cloud over claimed code at the tightest packing.
///
/// Faint at both ends — §7.8 calls it "a faint cloud" — because the code
/// region is where the stars are and a bright ground would swallow them.
pub(super) const CLOUD_HIGH: f64 = 0.275;

/// Mean decoded instruction length that reads as *loose* packing, in bytes.
///
/// x86-64 instruction lengths run 1–15; a region averaging 6 bytes an
/// instruction is SIMD and long displacements, one averaging 2.5 is register
/// moves and tests.
pub(super) const PACKING_LOOSE_LEN: f64 = 6.0;

/// Mean decoded instruction length that reads as *tight* packing, in bytes.
pub(super) const PACKING_TIGHT_LEN: f64 = 2.4;

/// Tone of an import-stub run.
///
/// Nearly nothing: a PLT is drawn as an open cluster of fine circles (§7.8),
/// and toning the ground under them would fill the cluster in.
pub(super) const STUB_TONE: f64 = 0.03;

/// Tone of padding — zero runs and pad runs.
///
/// Not quite zero. An exact zero makes a hard-edged void, and §7.2.1 corollary
/// 2 is explicit that a hard edge in a process is a defect; at 0.012 the
/// padding is the darkest sky on the plate and still has a grain in it.
pub(super) const PAD_TONE: f64 = 0.012;

/// Amplitude of the `"churn"` modulation, as a fraction of the tone.
pub(super) const CHURN_AMPLITUDE: f64 = 0.42;

/// Spatial frequency of the `"churn"` modulation, in unit-square periods.
pub(super) const CHURN_FREQUENCY: f64 = 3.4;

/// Octaves of the `"churn"` sum.
pub(super) const CHURN_OCTAVES: u32 = 3;

/// One span of file offsets whose claimed code has a known instruction
/// packing, in `[0, 1]` (0 = loosest, 1 = tightest).
#[derive(Debug, Clone, Copy)]
pub(super) struct PackingSpan {
    pub(super) start: u64,
    pub(super) end: u64,
    pub(super) packing: f32,
}

/// The tone field, sampled along the axis.
#[derive(Debug, Clone)]
pub(super) struct ToneField {
    bins: Vec<f32>,
    /// Mean of `bins` — what the stipple's own budget is judged against and
    /// what [`super::describe`] reports.
    mean: f64,
}

impl ToneField {
    /// Sample the field into [`TONE_BINS`] bins.
    ///
    /// One coordinated walk: the axis is monotone in offset and the bins are
    /// monotone in axis, so the class-run cursor, the entropy cursor and the
    /// packing cursor all advance forward only. No hash map, no sort, no
    /// per-bin search (§10 mechanism 3).
    pub(super) fn build(
        axis: &super::project::Axis,
        runs: &[ClassRun],
        entropy: &EntropyCurve,
        packing: &[PackingSpan],
    ) -> Self {
        let file_size = axis.file_size();
        let (entropy_lo, entropy_hi) = entropy_range(entropy);
        let mut bins = vec![0.0_f32; TONE_BINS];

        let mut run_cursor = 0_usize;
        let mut run_end = runs.first().map_or(file_size, |run| u64::from(run.len));
        let mut packing_cursor = 0_usize;

        for (index, slot) in bins.iter_mut().enumerate() {
            #[allow(clippy::cast_precision_loss)]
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

            let normalised = normalised_entropy(entropy, file_size, offset, entropy_lo, entropy_hi);
            #[allow(clippy::cast_possible_truncation)]
            {
                *slot = tone_for(class, normalised, f64::from(packed)) as f32;
            }
        }

        let mean = if bins.is_empty() {
            0.0
        } else {
            #[allow(clippy::cast_precision_loss)]
            let total: f64 = bins.iter().map(|value| f64::from(*value)).sum();
            total / (bins.len() as f64)
        };
        ToneField { bins, mean }
    }

    /// Mean tone over the whole axis.
    pub(super) fn mean(&self) -> f64 {
        self.mean
    }

    /// The field at an axis position, linearly interpolated between bin
    /// centres.
    ///
    /// Interpolated rather than stepped because a bin edge is not a fact about
    /// the binary — it is an artefact of the sampling — and a stepped read
    /// would put a §7.2.1 corollary-2 hard edge every 1.2 px.
    pub(super) fn at(&self, t: f64) -> f64 {
        if self.bins.is_empty() || !t.is_finite() {
            return 0.0;
        }
        #[allow(clippy::cast_precision_loss)]
        let scaled = t.clamp(0.0, 1.0) * (self.bins.len() as f64) - 0.5;
        let base = scaled.floor();
        let fraction = scaled - base;
        #[allow(clippy::cast_possible_truncation)]
        let index = base as i64;
        let last = self.bins.len() as i64 - 1;
        let lo = f64::from(self.bins[index.clamp(0, last) as usize]);
        let hi = f64::from(self.bins[(index + 1).clamp(0, last) as usize]);
        lo + (hi - lo) * fraction
    }
}

/// The tone one byte class earns (§7.8's three signals).
pub(super) fn tone_for(class: ByteClass, entropy: f64, packing: f64) -> f64 {
    match class {
        // The veil: executable bytes no function claimed.
        ByteClass::CodeUnclaimed => VEIL_TONE,
        // The cloud: claimed code, density from instruction packing.
        ByteClass::Code => CLOUD_LOW + (CLOUD_HIGH - CLOUD_LOW) * packing.clamp(0.0, 1.0),
        ByteClass::ImportStub => STUB_TONE,
        ByteClass::ZeroRun | ByteClass::PadRun => PAD_TONE,
        // The nebulosity: data bytes × entropy.
        _ => {
            let lift = libm::pow(entropy.clamp(0.0, 1.0), NEBULA_EXPONENT);
            NEBULA_FLOOR + (NEBULA_PEAK - NEBULA_FLOOR) * lift
        }
    }
}

/// Instruction packing in `[0, 1]` from a span's mean decoded length.
///
/// Tight packing is *short* instructions, so the map is descending: 2.4 bytes
/// an instruction is 1.0 and 6.0 is 0.0. A span with no instructions in it is
/// 0.5 — the middle — rather than 0 or 1, because "nothing decoded here" is
/// not evidence either way and both extremes would be a claim.
pub(super) fn packing_from_mean_len(mean_len: f64) -> f64 {
    if !mean_len.is_finite() || mean_len <= 0.0 {
        return 0.5;
    }
    ((PACKING_LOOSE_LEN - mean_len) / (PACKING_LOOSE_LEN - PACKING_TIGHT_LEN)).clamp(0.0, 1.0)
}

/// The `"churn"` modulation at a point on the disc.
///
/// Multiplicative and centred on 1, so it can shade a nebula but cannot
/// invent one.
pub(super) fn churn(noise: Noise, x: f64, y: f64) -> f64 {
    let sum = noise.fbm(x, y, CHURN_FREQUENCY, CHURN_OCTAVES);
    (1.0 + CHURN_AMPLITUDE * sum).clamp(0.0, 2.0)
}

/// §7.8's entropy comb, resampled to `teeth` positions on the plate's axis.
///
/// The comb reads the **entropy curve** and not the tone field, which is the
/// difference between "how much information is at this offset" and "how much
/// ink the plate decided to put there". §7.8 calls it an *entropy* comb, and
/// the two are not the same signal: the tone field folds in the byte class and
/// the instruction packing, so a comb driven by it would report the plate's own
/// art direction back to the reader as a measurement.
///
/// Resampled on the axis rather than per window, "so the pitch is even on every
/// binary": a curve has ≈4,096 windows even in *file offset*, and the axis has
/// stretched offset by the code weighting.
pub(super) fn entropy_comb(
    axis: &super::project::Axis,
    entropy: &EntropyCurve,
    teeth: usize,
) -> Vec<f64> {
    let (lo, hi) = entropy_range(entropy);
    let file_size = axis.file_size();
    (0..teeth)
        .map(|index| {
            #[allow(clippy::cast_precision_loss)]
            let t = (index as f64 + 0.5) / (teeth.max(1) as f64);
            normalised_entropy(entropy, file_size, axis.offset_of(t), lo, hi)
        })
        .collect()
}

/// The entropy curve's own p5/p95, which the nebulosity is stretched against.
///
/// §7.4.3: "the mapping was flatter than the data … a plate that wants the
/// ramp's full range must stretch entropy against its own distribution first".
/// Percentiles rather than min/max because one 4096-quantum window of
/// compressed data in an otherwise flat file would otherwise set the whole
/// scale; a **fixed** pair of percentiles read off a sorted copy, not a
/// convergence (§10 mechanism 4).
fn entropy_range(entropy: &EntropyCurve) -> (f64, f64) {
    if entropy.values_q.is_empty() {
        return (0.0, 4_096.0);
    }
    let mut sorted: Vec<u16> = entropy.values_q.clone();
    sorted.sort_unstable();
    let pick = |percentile: f64| -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let position = percentile * (sorted.len() - 1) as f64;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let index = (position.round() as usize).min(sorted.len() - 1);
        f64::from(sorted[index])
    };
    let lo = pick(0.05);
    let hi = pick(0.95);
    // A file whose entropy does not vary gets the full nominal range rather
    // than a division by zero, which renders it as a uniform mid nebulosity —
    // truthful, since it is uniform.
    if hi - lo < 64.0 {
        (0.0, 4_096.0)
    } else {
        (lo, hi)
    }
}

/// Entropy at a file offset, normalised into `[0, 1]` against the curve's own
/// p5/p95 and interpolated between window centres.
fn normalised_entropy(
    entropy: &EntropyCurve,
    file_size: u64,
    offset: u64,
    lo: f64,
    hi: f64,
) -> f64 {
    let values = &entropy.values_q;
    if values.is_empty() {
        return 0.5;
    }
    let width = f64::from(entropy.window.max(1));
    #[allow(clippy::cast_precision_loss)]
    let position = (offset.min(file_size.saturating_sub(1)) as f64) / width - 0.5;
    let base = position.floor();
    let fraction = position - base;
    #[allow(clippy::cast_possible_truncation)]
    let index = base as i64;
    let last = values.len() as i64 - 1;
    let a = f64::from(values[index.clamp(0, last) as usize]);
    let b = f64::from(values[(index + 1).clamp(0, last) as usize]);
    let raw = a + (b - a) * fraction;
    ((raw - lo) / (hi - lo)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// §7.8's three signals are three *different* tones, in the documented
    /// order, at every point of the reachable parameter rectangle.
    ///
    /// The rectangle is entropy × packing over `[0, 1]²`, swept at 21 × 21,
    /// not the point today's subjects land on. What it defends is the sentence
    /// the plate's whole sparse-subject answer rests on: nebulosity over data,
    /// a *fainter* veil over unclaimed executable bytes, a *faint* cloud over
    /// claimed code, and padding darker than all three.
    ///
    /// Mutation: swapping [`VEIL_TONE`] and [`NEBULA_PEAK`] fails with
    /// `veil 0.660 is not fainter than nebulosity 0.064 at entropy 0.25`.
    #[test]
    fn the_three_tone_signals_keep_their_documented_order() {
        for step in 0..=20 {
            let entropy = f64::from(step) / 20.0;
            let nebula = tone_for(ByteClass::Data, entropy, 0.5);
            let veil = tone_for(ByteClass::CodeUnclaimed, entropy, 0.5);
            let pad = tone_for(ByteClass::ZeroRun, entropy, 0.5);
            // The veil is fainter than the nebulosity over anything but the
            // very dullest data. The crossover is measured below rather than
            // guessed at here, because *where* it sits is the interesting
            // number: a veil that outweighed ordinary data would make every
            // unclaimed byte look like a nebula.
            assert!(
                veil < nebula || entropy < 0.25,
                "veil {veil:.3} is not fainter than nebulosity {nebula:.3} at entropy {entropy:.2}"
            );
            assert!(pad < veil, "padding {pad:.3} is not the darkest sky");
            for other in 0..=20 {
                let packing = f64::from(other) / 20.0;
                let cloud = tone_for(ByteClass::Code, entropy, packing);
                assert!(
                    (CLOUD_LOW..=CLOUD_HIGH).contains(&cloud),
                    "cloud {cloud:.3} left its band"
                );
            }
        }
        // "A **faint** cloud over claimed code" and "a **fainter** veil" are
        // statements about the *peaks*, and they are what the star field needs:
        // the code region is where the stars are, so its ground may not reach
        // the nebulosity's own weight. They are not statements about every
        // point — a data region at zero entropy is dimmer than a densely
        // packed code region, and truthfully so.
        // The crossover, measured: below this entropy the data is duller than
        // the veil over unclaimed code, which is true of padding-like material
        // and of nothing a reader would call data.
        let crossover = (0..=1_000)
            .map(|step| f64::from(step) / 1_000.0)
            .find(|entropy| tone_for(ByteClass::Data, *entropy, 0.5) >= VEIL_TONE)
            .unwrap_or(1.0);
        eprintln!("orrery tone: the veil outweighs the nebulosity below entropy {crossover:.3}");
        assert!(
            crossover < 0.25,
            "the veil outweighs data up to entropy {crossover:.3}, which is most of a real file"
        );
        // Read through a table so these are run-time comparisons: an
        // assertion the compiler can const-fold is one that can only fail on a
        // recompile, and clippy refuses it outright under `-D warnings`.
        let peaks = [
            ("nebulosity", NEBULA_PEAK),
            ("veil", VEIL_TONE),
            ("cloud", CLOUD_HIGH),
            ("padding", PAD_TONE),
            ("cloud floor", CLOUD_LOW),
        ];
        let peak = |name: &str| {
            peaks
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| *value)
                .expect("a named tone")
        };
        assert!(
            peak("cloud") < peak("nebulosity"),
            "the cloud is not faint: {:.3} against {:.3}",
            peak("cloud"),
            peak("nebulosity")
        );
        assert!(
            peak("veil") < peak("nebulosity"),
            "the veil is not fainter: {:.3} against {:.3}",
            peak("veil"),
            peak("nebulosity")
        );
        assert!(
            peak("padding") < peak("cloud floor"),
            "padding is not the darkest sky: {:.3} against {:.3}",
            peak("padding"),
            peak("cloud floor")
        );
        // The cloud rises with packing, and the nebulosity with entropy.
        let mut previous = -1.0;
        for step in 0..=20 {
            let packing = f64::from(step) / 20.0;
            let cloud = tone_for(ByteClass::Code, 0.5, packing);
            assert!(cloud > previous, "the cloud must rise with packing");
            previous = cloud;
        }
        let mut previous = -1.0;
        for step in 0..=20 {
            let entropy = f64::from(step) / 20.0;
            let nebula = tone_for(ByteClass::HighEntropy, entropy, 0.5);
            assert!(nebula > previous, "the nebulosity must rise with entropy");
            previous = nebula;
        }
    }

    /// Instruction packing is read as *instructions per byte*, so short
    /// instructions are tight, and an undecoded span is agnostic.
    ///
    /// Mutation: returning `0.0` instead of `0.5` for an undecoded span makes
    /// every gap in the code region read as the loosest possible packing,
    /// which is a claim the data does not support; this fails with
    /// `an undecoded span must not claim loose packing` (verified).
    #[test]
    fn packing_reads_short_instructions_as_tight() {
        assert!((packing_from_mean_len(PACKING_TIGHT_LEN) - 1.0).abs() < 1e-12);
        assert!(packing_from_mean_len(PACKING_LOOSE_LEN).abs() < 1e-12);
        assert!(
            packing_from_mean_len(1.0) > 0.99,
            "clamped at the tight end"
        );
        assert!(
            packing_from_mean_len(15.0) < 0.01,
            "clamped at the loose end"
        );
        let mut previous = 2.0;
        for tenths in 10..=150 {
            let packing = packing_from_mean_len(f64::from(tenths) / 10.0);
            assert!(packing <= previous, "packing must fall as length rises");
            previous = packing;
        }
        assert!(
            (packing_from_mean_len(0.0) - 0.5).abs() < 1e-12
                && (packing_from_mean_len(f64::NAN) - 0.5).abs() < 1e-12,
            "an undecoded span must not claim loose packing"
        );
    }

    /// The churn multiplies and cannot invent: a dark region stays dark
    /// however the noise falls.
    ///
    /// Two mutations, because the test has two halves and each catches one.
    /// Pinning the factor at 1.0 — a dead layer — fails the second with
    /// `the churn barely moves: 1.000..1.000`. Making the churn *additive*
    /// (`tone + amplitude · sum`) fails the first, because the padding's 0.012
    /// would gain up to 0.42 of tone from a field the bytes had no part in —
    /// exactly the "decoration standing in for data" §7.2.1 corollary 1
    /// forbids.
    #[test]
    fn the_churn_shades_a_nebula_and_cannot_invent_one() {
        let noise = Noise::from_u64(0x51DE_51DE_51DE_51DE);
        let mut lit = 0.0_f64;
        let mut peak = 0.0_f64;
        let mut trough = f64::MAX;
        for step in 0..2_000 {
            let x = f64::from(step) / 97.0;
            let y = f64::from(step) / 61.0;
            let factor = churn(noise, x, y);
            peak = peak.max(factor);
            trough = trough.min(factor);
            lit = lit.max(PAD_TONE * factor);
        }
        assert!(lit < 0.05, "churn lit a dark region to {lit:.4}");
        // …and it does modulate: a factor pinned at 1 would be a dead layer.
        assert!(
            peak > 1.15 && trough < 0.85,
            "the churn barely moves: {trough:.3}..{peak:.3}"
        );
        assert!(peak <= 2.0 && trough >= 0.0);
    }

    /// The field is stretched against the binary's **own** entropy
    /// distribution (§7.4.3), so a file whose entropy sits in a narrow band
    /// still spends the nebulosity's whole range.
    ///
    /// Mutation: replacing the p5/p95 stretch with the nominal `[0, 4096]`
    /// fails with `a narrow-band file spends 0.0588 of the range, wanted over
    /// 0.5` — every such binary would render as one flat grey nebulosity,
    /// which is §7.4.3's "the mapping was flatter than the data" reproduced.
    #[test]
    fn the_nebulosity_stretches_against_the_files_own_entropy() {
        // A file whose entropy runs 2900..3100 out of 4096 — one eighth of a
        // bit of variation, which is ordinary for real material.
        let values: Vec<u16> = (0..512)
            .map(|index| 2_900 + u16::try_from(index % 200).unwrap_or(0))
            .collect();
        let entropy = EntropyCurve {
            window: 256,
            values_q: values,
        };
        let file_size = 512 * 256;
        let (lo, hi) = entropy_range(&entropy);
        let mut low = f64::MAX;
        let mut high = 0.0_f64;
        for window in 0..512_u64 {
            let normalised = normalised_entropy(&entropy, file_size, window * 256 + 128, lo, hi);
            low = low.min(normalised);
            high = high.max(normalised);
        }
        let spread = tone_for(ByteClass::Data, high, 0.5) - tone_for(ByteClass::Data, low, 0.5);
        let range = NEBULA_PEAK - NEBULA_FLOOR;
        assert!(
            spread / range > 0.5,
            "a narrow-band file spends {:.4} of the range, wanted over 0.5",
            spread / range
        );
        // A file with no variation at all falls back to the nominal range
        // rather than dividing by zero.
        let flat = EntropyCurve {
            window: 256,
            values_q: vec![2_048; 32],
        };
        assert_eq!(entropy_range(&flat), (0.0, 4_096.0));
        assert!(normalised_entropy(&flat, 8_192, 0, 0.0, 4_096.0) > 0.49);
        // …and an empty curve is a mid field, not a panic.
        let empty = EntropyCurve::empty();
        assert_eq!(entropy_range(&empty), (0.0, 4_096.0));
        assert!((normalised_entropy(&empty, 0, 0, 0.0, 4_096.0) - 0.5).abs() < 1e-12);
    }
}
