//! The plate's own tests (design §7.6), under §11.8.1's seven conventions.
//!
//! Every assertion here was broken before it was believed: each test's doc
//! comment names the mutation and quotes the failure it produced.
//!
//! # What is *not* here, and where it is
//!
//! Anything that needs a real analysis is in `exeviz-cli/tests/interference_corpus.rs`,
//! because this crate's tests resolve `exeviz-core` with `types-only` — the B1
//! boundary working as intended (§2.3). That is where §12.3's fixed count on
//! real material, §11.11.5's blank-ground control, §11.8.1 rule 4's
//! parameter reconstruction, and the measurement of §7.6's speckle claim live.

use exeviz_core::features::{
    Arch, BinaryFormat, ByteClass, ByteFeatures, CallEdge, CallTarget, ClassMapBuilder,
    CodeFeatures, CodeTexture, Container, DigramField, Discovery, DiscoveryProvenance,
    EntropyCurve, Features, FingerprintKind, Function, Identity, InputInfo, RelocDensity, Section,
    SectionKind, StringSample, TrigramCloud, ValueCurve, ANALYSIS_VERSION, FEATURES_FORMAT_VERSION,
    NORMALIZATION_VERSION, PERM_R, PERM_X, TOOL_VERSION,
};

use crate::plate::{Plate, RenderOpts, REFERENCE_SIZE};

use super::field::{self, FieldBuf, Trig};
use super::source::{self, Shape};
use super::*;

// ---------------------------------------------------------------------------
// A synthetic sidecar carrying every field this plate reads
// ---------------------------------------------------------------------------

/// What one synthetic subject varies. Every field here is one §7.6's quantity
/// table names as a source.
#[derive(Debug, Clone, Copy)]
struct Subject {
    /// Functions — the address axis this plate samples.
    functions: usize,
    /// Bytes each function claims. With `stride` above it, the difference is
    /// the gap between functions, which is what the sampler drops.
    claimed: u64,
    /// Distance between consecutive entry addresses.
    stride: u64,
    /// File size in bytes.
    file_size: u64,
    /// Where the entropy curve sits, in quanta.
    entropy_base: u16,
    /// How far it wanders, in quanta. Zero is a flat file, which is §11.8.1
    /// rule 6's featureless input for the placement law.
    entropy_spread: u16,
    /// How many `callers_in` the busiest function has.
    callers_peak: u32,
    /// Modal instruction length cycle: 0 holds every function at one mode,
    /// which pins `k`.
    length_spread: u32,
    /// Ramp the entropy curve monotonically across the file, the way a real
    /// binary does — low headers, high code, low data. That is what puts a
    /// **seam** in the signal where the address loop closes: measured on the
    /// three dogfood subjects, the raw seam is 42.3–61.7% of the raw span.
    trend: bool,
}

impl Default for Subject {
    fn default() -> Self {
        Subject {
            functions: 240,
            claimed: 512,
            stride: 640,
            file_size: 262_144,
            entropy_base: 2_400,
            entropy_spread: 900,
            callers_peak: 40,
            length_spread: 5,
            trend: false,
        }
    }
}

impl Subject {
    /// Functions packed end to end, so the sampler drops nothing.
    fn gapless() -> Self {
        Subject {
            claimed: 640,
            ..Subject::default()
        }
    }

    /// A file whose entropy curve is one value everywhere — §11.8.1 rule 6's
    /// "what would a featureless input produce".
    fn featureless() -> Self {
        Subject {
            entropy_spread: 0,
            ..Subject::default()
        }
    }

    /// A file whose entropy trends across it, so the address loop's signal
    /// has a seam in it the way a real binary's does.
    fn trended() -> Self {
        Subject {
            trend: true,
            ..Subject::default()
        }
    }
}

/// A finalized sidecar for one synthetic subject.
fn features_for(subject: Subject) -> Features {
    let mut features = raw_features(subject);
    features.finalize();
    features.verify().expect("a subject analysis could produce");
    features
}

#[allow(clippy::too_many_lines)]
fn raw_features(subject: Subject) -> Features {
    let file_size = subject.file_size;
    let windows = EntropyCurve::window_count_for(file_size);
    let entropy = EntropyCurve {
        window: EntropyCurve::window_size_for(file_size),
        values_q: (0..windows)
            .map(|window| {
                let phase = (window * 29 + (window * window) % 71) % 256;
                let ramp = if subject.trend {
                    3 * window * u64::from(subject.entropy_spread) / windows.max(1)
                } else {
                    0
                };
                #[allow(clippy::cast_possible_truncation)]
                let value = (u64::from(subject.entropy_base)
                    + ramp
                    + phase * u64::from(subject.entropy_spread) / 256)
                    .min(4_096) as u16;
                value
            })
            .collect(),
    };

    let mut class_map = ClassMapBuilder::new();
    class_map.push(ByteClass::Code, file_size);
    let mut tally = [0_u64; 13];
    tally[ByteClass::Code.index()] = file_size;

    #[allow(clippy::cast_possible_truncation)]
    let file: Vec<u8> = (0..file_size).map(|offset| (offset % 251) as u8).collect();
    let mut counts = [0_u32; 65_536];
    for pair in file.windows(2) {
        counts[DigramField::cell_index(pair[0], pair[1])] += 1;
    }
    let stride = TrigramCloud::stride_for(file_size);
    let points: Vec<[u8; 3]> = (0..file.len().saturating_sub(2))
        .step_by(stride.max(1) as usize)
        .map(|offset| [file[offset], file[offset + 1], file[offset + 2]])
        .collect();

    // One code section covering the whole file at VA 0x1000, so `AddressMap`
    // resolves every sampled address to a file offset.
    let sections = vec![Section {
        index: 0,
        name: ".text".to_owned(),
        kind: SectionKind::Code,
        va: 0x1000,
        vsize: file_size,
        file_off: 0,
        file_size,
        perms: PERM_R | PERM_X,
        entropy_q: entropy.mean_q(file_size, 0, file_size).unwrap_or(0),
        class_tally: tally,
    }];

    let functions: Vec<Function> = (0..subject.functions)
        .map(|index| function_at(index, subject))
        .collect();
    let mut call_edges: Vec<CallEdge> = Vec::new();
    for child in 1..subject.functions {
        #[allow(clippy::cast_possible_truncation)]
        let parent = (child % (subject.callers_peak.max(1) as usize)) as u32;
        #[allow(clippy::cast_possible_truncation)]
        call_edges.push(CallEdge {
            from: parent,
            to: CallTarget::Function(child as u32),
            count: 1 + (child % 5) as u32,
        });
    }
    call_edges.sort_by(CallEdge::canonical_cmp);
    call_edges.dedup_by(|a, b| a.from == b.from && a.to == b.to);

    Features {
        format_version: FEATURES_FORMAT_VERSION,
        analysis_version: ANALYSIS_VERSION,
        tool_version: TOOL_VERSION.to_owned(),
        input: InputInfo {
            filename: "interference-sample.elf".to_owned(),
            file_size,
            file_blake3: "9c".repeat(32),
            format: BinaryFormat::Elf64,
            arch: Arch::X86_64,
            little_endian: true,
            entry_va: 0x1000,
        },
        identity: Identity {
            kind: FingerprintKind::Semantic,
            fingerprint: "4e81".repeat(16),
            normalization_version: NORMALIZATION_VERSION,
            sketch: [7, 3, 19, 41, 23, 5, 11, 2],
            discovery: DiscoveryProvenance::none(),
        },
        container: Container {
            sections,
            segments: Vec::new(),
            imports: Vec::new(),
            exports: Vec::new(),
            relocs: RelocDensity::empty(),
            strings: StringSample::empty(),
        },
        bytes: ByteFeatures {
            entropy,
            value_curve: ValueCurve::for_bytes(&file),
            digram: DigramField::from_counts(&counts),
            trigram: TrigramCloud::from_points(stride, &points),
            class_map: class_map.finish(),
        },
        code: CodeFeatures {
            functions,
            call_edges,
            thunks: Vec::new(),
            texture: CodeTexture::empty(),
            opclass_totals: [64; 16],
        },
        warnings: Vec::new(),
        finalized: false,
    }
}

fn function_at(index: usize, subject: Subject) -> Function {
    #[allow(clippy::cast_possible_truncation)]
    let index32 = index as u32;
    let start = 0x1000 + (index as u64) * subject.stride;
    let cfg_edges = 6 + index32 % 23;
    let basic_blocks = 4 + index32 % 5;
    let mut len_hist = [0_u32; 15];
    let mode = if subject.length_spread == 0 {
        2
    } else {
        1 + (index32 % subject.length_spread)
    } as usize;
    len_hist[mode] = 40;
    len_hist[(mode + 3) % 15] = 9;
    Function {
        index: index32,
        entry_va: start,
        ranges: vec![(start, subject.claimed)],
        claimed_len: subject.claimed,
        name: None,
        discovery: Discovery::Symbol,
        fingerprint_member: true,
        norm_hash: format!("{:02x}", index % 256).repeat(16),
        instr_count: 40 + (index32 * 37) % 400,
        basic_blocks,
        cfg_edges,
        cyclomatic: Function::cyclomatic_for(cfg_edges, basic_blocks),
        loop_depth_max: (index32 % 5) as u16,
        branch_count: index32 % 17,
        opclass_mix_b64: Function::encode_opclass_mix(&[64; 16]),
        len_hist,
        callees_out: 0,
        callers_in: index32 % subject.callers_peak.max(1),
    }
}

// ---------------------------------------------------------------------------
// The source: address samples, not functions (§7.6)
// ---------------------------------------------------------------------------

/// **The sampler offers exactly 3,000 slots, whatever the subject, and a gap
/// is a hole rather than a closed-up ring** (§7.6, §12.3).
///
/// Three things at once, because they are three halves of one decision: the
/// count is the plate's and not the subject's (240 functions and 2,400
/// functions both offer 3,000); the samples that land in the gaps between
/// functions are dropped; and the survivors keep their *slot*, so `θ = 2π·t`
/// leaves the hole where the hole is.
///
/// Mutation: `slot: out.len()` in [`source::address_samples`] — giving a
/// sample the rank of the survivors rather than its position on the axis,
/// which is the shape that closes the ring up over a gap — fails with
/// *"30 functions: no gap survived into the slot sequence"*. That the count
/// itself is 3,000 and not the subject's is asserted in
/// [`the_fixed_count_is_never_reported_as_a_cap`], against the literal.
#[test]
fn the_address_axis_is_sampled_uniformly_and_gaps_stay_gaps() {
    for functions in [30_usize, 240, 2_400] {
        let subject = Subject {
            functions,
            ..Subject::default()
        };
        let features = features_for(subject);
        let samples = source::address_samples(&features.code.functions, source::EMITTERS);
        let slots: Vec<usize> = samples.iter().map(|sample| sample.slot).collect();
        // Every slot is distinct and ascending: the sweep is monotone in
        // address, which is what lets the cursor be a single forward scan.
        assert!(
            slots.windows(2).all(|pair| pair[0] < pair[1]),
            "{functions} functions: slots are not ascending"
        );
        assert!(
            slots.iter().all(|slot| *slot < source::EMITTERS),
            "{functions} functions offered {} samples",
            slots.last().copied().unwrap_or(0) + 1
        );
        // 512 of every 640 bytes are claimed, so 80% of the axis is inside a
        // function and the rest is gap.
        let kept = samples.len();
        assert!(
            (2_300..=2_450).contains(&kept),
            "{functions} functions kept {kept} of {} samples, and 80% of the \
             address axis is claimed",
            source::EMITTERS
        );
        // …and the holes are holes: at least one pair of consecutive
        // survivors is more than one slot apart.
        assert!(
            slots.windows(2).any(|pair| pair[1] > pair[0] + 1),
            "{functions} functions: no gap survived into the slot sequence"
        );
    }

    // A gapless subject drops nothing, which is the control that says the
    // dropping above is the gaps and not the arithmetic.
    let packed = features_for(Subject::gapless());
    let samples = source::address_samples(&packed.code.functions, source::EMITTERS);
    assert_eq!(
        samples.len(),
        source::EMITTERS,
        "a gapless address axis should keep every sample"
    );
    for (index, sample) in samples.iter().enumerate() {
        assert_eq!(
            sample.slot, index,
            "slot {index} should be the {index}th offered address, not the \
             {index}th survivor"
        );
    }
}

/// **§7.6's amplitude bound is ±35% about unity, hard** — and the prototype's
/// was ±87.5%.
///
/// `callers_in` spans two orders of magnitude and an unsmoothed hot arc on a
/// coherent source radiates a hard bright streak across the plate, so the
/// bound is not cosmetic. This asserts the shipped bound on a subject whose
/// in-degree is as skewed as the schema allows, and the prototype's bound
/// under [`Port::PROTOTYPE`], so the two numbers are both live.
///
/// Mutation: `Port::amp_limit` returning the prototype's `PROTO_AMP_CLAMP`
/// on the shipped path too fails with *"amplitude fell to 0.1250, and §7.6
/// bounds it to 0.65"*.
#[test]
fn the_amplitude_is_bounded_to_thirty_five_percent_about_unity() {
    let features = features_for(Subject {
        callers_peak: 900,
        ..Subject::default()
    });
    let built = source::build(&features, REFERENCE_SIZE, Shape::Subject);
    let (low, high) =
        built
            .emitters
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |acc, emitter| {
                (
                    acc.0.min(f64::from(emitter.amp)),
                    acc.1.max(f64::from(emitter.amp)),
                )
            });
    assert!(
        high <= 1.0 + source::AMP_BOUND + 1e-6,
        "amplitude reached {high:.4}, and §7.6 bounds it to {:.2}",
        1.0 + source::AMP_BOUND
    );
    assert!(
        low >= 1.0 - source::AMP_BOUND - 1e-6,
        "amplitude fell to {low:.4}, and §7.6 bounds it to {:.2}",
        1.0 - source::AMP_BOUND
    );
    // The bound binds: on this subject the signal really does reach it — the
    // quiet end, because one function with no callers at all against a peak of
    // 239 is an eight-RMS excursion downward — so the assertion above is not
    // vacuously true of a flat input.
    assert!(
        (low - 0.65).abs() < 1e-6,
        "the bound never bound: the quietest amplitude was {low:.4}"
    );

    // The prototype's, from the same builder and the same subject.
    let wide = source::build_with(&features, REFERENCE_SIZE, Shape::Subject, Port::PROTOTYPE);
    let quietest = wide
        .emitters
        .iter()
        .fold(f64::INFINITY, |acc: f64, emitter| {
            acc.min(f64::from(emitter.amp))
        });
    assert!(
        (quietest - 0.125).abs() < 1e-6,
        "the prototype's ±87.5% bound reaches 0.125 about unity, and reached \
         {quietest:.4}"
    );
    assert!(
        (Port::PROTOTYPE.amplitude_bound() - 0.875).abs() < 1e-12,
        "the prototype's bound is ±87.5%"
    );
    assert!((Port::SHIPPED.amplitude_bound() - 0.35).abs() < 1e-12);
}

/// **The seam of the closed loop is closed — by the circular low-pass, and
/// then exactly by the normaliser** (§7.6's second required smoothing).
///
/// The address space is a closed loop; a closed loop whose signal does not
/// close is a discontinuity, a discontinuity in a coherent source is an edge,
/// and an edge diffracts. There are **two** mechanisms and the first version
/// of this test only defended the second — which is how it stayed green when
/// the second was deleted:
///
/// 1. The low-pass is **circular**, over prefix sums of a tripled series, so
///    the wrap is exact. That is what does almost all of the work: on the
///    three dogfood subjects the *raw* signal's seam is 42.3–61.7% of its own
///    span and the smoothed one's is 0.33–0.46%.
/// 2. [`source::normalize_closed`] then removes the residual linear ramp, so
///    the closure is **exact** rather than nearly. That is worth 1.97, 2.83
///    and 3.54 reference pixels of radius on `ls`, `kernel32` and `bat` — a
///    third to a half of a wavelength on a coherent source, so it moves
///    pixels, and it is not what closes the seam.
///
/// The same argument kills a cumulative-sum aberration term, which is why
/// §7.6 names it here: a cumulative sum carries a linear drift, and a linear
/// phase ramp across an aperture is *tilt*, which slides the focus sideways
/// and adds nothing.
///
/// Mutation A — the low-pass made non-circular, by pinning its window inside
/// the middle copy of the tripled series instead of letting it wrap: fails
/// with *"the smoothed seam is 418.5629 and the median step is 0.5737, a
/// factor of 729.6"*.
/// Mutation B — the ramp removal deleted from
/// [`source::normalize_closed`]: fails with *"the normaliser left the seam
/// open by 2.33e-2 RMS"*, and **is the mutation the first version of this test
/// stayed green under**, because the circular low-pass had already closed the
/// seam to within a step.
#[test]
fn the_seam_of_the_closed_loop_is_closed() {
    let features = features_for(Subject::trended());
    let samples = source::address_samples(&features.code.functions, source::EMITTERS);
    // The raw signal this plate shapes, read the way the plate reads it.
    let map = crate::address::AddressMap::from_sections(&features.container.sections);
    let curve = &features.bytes.entropy.values_q;
    let window = u64::from(features.bytes.entropy.window.max(1));
    let raw: Vec<f64> = samples
        .iter()
        .map(|sample| {
            map.file_off(sample.va).map_or(0.0, |offset| {
                #[allow(clippy::cast_possible_truncation)]
                let index = (offset / window) as usize;
                f64::from(curve[index.min(curve.len() - 1)])
            })
        })
        .collect();
    let n = raw.len();
    let raw_span = raw.iter().copied().fold(f64::NEG_INFINITY, f64::max)
        - raw.iter().copied().fold(f64::INFINITY, f64::min);
    let raw_seam = (raw[n - 1] - raw[0]).abs();
    assert!(
        raw_seam > 0.05 * raw_span,
        "the raw signal's seam is {raw_seam:.1} of a span of {raw_span:.1}, \
         so there is nothing here for either mechanism to close"
    );

    // 1. The circular low-pass.
    let smoothed = source::circular_smooth(&raw, source::SMOOTH_SHAPE);
    let mut steps: Vec<f64> = smoothed
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .collect();
    let seam = (smoothed[n - 1] - smoothed[0]).abs();
    steps.sort_by(f64::total_cmp);
    let median = steps[steps.len() / 2];
    let biggest = steps[steps.len() - 1];
    assert!(
        seam <= 4.0 * biggest,
        "the smoothed seam is {seam:.4} and the median step is {median:.4}, a \
         factor of {:.1}",
        seam / median
    );

    // 2. …and the normaliser closes the residual exactly.
    let shaped = source::normalize_closed(&smoothed);
    let closed = (shaped[n - 1] - shaped[0]).abs();
    assert!(
        closed < 1e-12,
        "the normaliser left the seam open by {closed:.2e} RMS"
    );
    // …and doing so is not free, which is what keeps the assertion above from
    // being a statement about zero: the ramp it removes displaces the source
    // curve by a measurable fraction of a wavelength.
    let mut without = smoothed.clone();
    #[allow(clippy::cast_precision_loss)]
    let countf = n as f64;
    let mean = without.iter().sum::<f64>() / countf;
    for value in &mut without {
        *value -= mean;
    }
    let rms = libm::sqrt(without.iter().map(|v| v * v).sum::<f64>() / countf);
    for value in &mut without {
        *value /= rms;
    }
    let radius = f64::from(REFERENCE_SIZE) / 2.0 * source::RADIUS_FRAC;
    let bend = |signal: f64| source::BEND_LIMIT * libm::tanh(signal / source::BEND_LIMIT);
    let moved = shaped
        .iter()
        .zip(&without)
        .map(|(a, b)| (radius * source::WOBBLE * (bend(*a) - bend(*b))).abs())
        .fold(0.0_f64, f64::max);
    assert!(
        moved > 0.2,
        "the ramp removal moves the source curve by {moved:.4} reference px, \
         which is nothing"
    );

    // Mean-zero and unit-RMS, which is the other half of the normaliser and
    // what makes the tanh soft limit mean the same thing on every binary.
    let mean = shaped.iter().sum::<f64>() / countf;
    let rms = libm::sqrt(shaped.iter().map(|v| v * v).sum::<f64>() / countf);
    assert!(mean.abs() < 1e-12, "the signal's mean is {mean:e}");
    assert!((rms - 1.0).abs() < 1e-12, "the signal's RMS is {rms}");
}

/// **The wavenumber stays inside §7.6's Nyquist band**, and the band is what
/// keeps the minimum two-source fringe just inside two pixels at 2048².
///
/// Fringe scale is a Nyquist question: at `k ≈ 0.5 rad/px` a 2048² render
/// reads as knitting, and `[0.90, 1.20]` puts the closest fringe at ~2.7
/// reference pixels.
///
/// Mutation: dropping the `.clamp(0.0, 1.0)` in [`source::wavenumber_of`] —
/// so a mode above 9 bytes extrapolates past the band — fails with *"mode 10:
/// k reached 1.2375 rad/px, outside [0.90, 1.20]"*.
#[test]
fn the_wavenumber_stays_inside_the_nyquist_band() {
    // Every reachable modal length, including the two ends of `len_hist`.
    for mode in 1_u32..=15 {
        let mut hist = [0_u32; 15];
        hist[(mode - 1) as usize] = 17;
        let k = source::wavenumber_of(&hist);
        assert!(
            (source::K_MIN..=source::K_MAX).contains(&k),
            "mode {mode}: k reached {k:.4} rad/px, outside [{:.2}, {:.2}]",
            source::K_MIN,
            source::K_MAX
        );
    }
    // A histogram that decoded nothing maps to the floor rather than to a
    // negative wavenumber.
    assert!((source::wavenumber_of(&[0; 15]) - source::K_MIN).abs() < 1e-12);
    // The band's own consequence, in pixels: two sources of wavenumber k
    // interfere with a fringe period 2π/(2k) when they are opposed.
    let closest = core::f64::consts::TAU / (2.0 * source::K_MAX);
    assert!(
        (closest - 2.618).abs() < 0.01,
        "§7.6's minimum two-source fringe is ~2.7 px; this band gives \
         {closest:.4} px"
    );
    // …and on a real subject every emitter is inside the band.
    let features = features_for(Subject::default());
    let built = source::build(&features, REFERENCE_SIZE, Shape::Subject);
    for emitter in &built.emitters {
        let k = f64::from(emitter.k);
        assert!(
            (source::K_MIN - 1e-6..=source::K_MAX + 1e-6).contains(&k),
            "a smoothed wavenumber left the band at {k:.6}"
        );
    }
}

/// **`G_i` is a cardioid and never exceeds 1.0** (§7.6).
///
/// Past 1.0 everything concentrates inward and the interior saturates into a
/// flat coloured silhouette; at 0 the ring throws as much light outward as
/// inward and the outward half is structureless radial fur. The factor is
/// `(1 + cos θ)/2` with θ measured from the emitter's axis toward the canvas
/// centre, so it is 1 straight at the centre, ½ broadside and 0 straight away.
///
/// Read out of the **renderer** rather than re-derived beside it: one emitter
/// at `k = 0` makes the field real and equal to `A·G/(r + r₀)`, so `G` is
/// recoverable from the pixels the shipped inner loop wrote.
///
/// Mutation: `0.5 + 1.0 * ((dx * nx + dy * ny) * inv)` in [`field`] — the
/// shape a "stronger directivity" edit takes — fails with *"the cardioid
/// reached 1.4754 at its brightest"*.
#[test]
fn the_directivity_is_a_cardioid_that_never_exceeds_one() {
    let size = 512_u32;
    let half = f64::from(size) / 2.0;
    let scale = f64::from(size) / f64::from(REFERENCE_SIZE);
    let radius = 160.0_f64;
    #[allow(clippy::cast_possible_truncation)]
    let emitters = [source::Emitter {
        x: (half + radius) as f32,
        y: half as f32,
        k: 0.0,
        amp: 1.0,
        nx: -1.0,
        ny: 0.0,
    }];
    let field = field::sum(size, &emitters, field::BANDS);
    let r0 = source::R0_PX * scale;

    let mut worst = 0.0_f64;
    let mut inward = 0.0_f64;
    let mut outward = 1.0_f64;
    let mut broadside = 0.0_f64;
    for step in 0..720 {
        #[allow(clippy::cast_precision_loss)]
        let angle = core::f64::consts::TAU * (step as f64) / 720.0;
        let probe = 60.0_f64;
        let x = f64::from(emitters[0].x) + probe * libm::cos(angle);
        let y = f64::from(emitters[0].y) + probe * libm::sin(angle);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (px, py) = (x.floor() as u32, y.floor() as u32);
        // The pixel centre the renderer actually used.
        let (dx, dy) = (
            f64::from(px) + 0.5 - f64::from(emitters[0].x),
            f64::from(py) + 0.5 - f64::from(emitters[0].y),
        );
        let r = libm::sqrt(dx * dx + dy * dy);
        let (re, im) = field.at(px, py);
        assert!(im.abs() < 1e-6, "k = 0 should leave the field real");
        let gain = f64::from(re) * (r + r0);
        worst = worst.max(gain);
        if step == 360 {
            inward = gain;
        }
        if step == 0 {
            outward = gain;
        }
        if step == 180 {
            broadside = gain;
        }
    }
    assert!(
        worst <= 1.0 + 1e-6,
        "the cardioid reached {worst:.4} at its brightest"
    );
    assert!(
        inward > 0.97,
        "straight at the centre the cardioid should be ~1, and is {inward:.4}"
    );
    assert!(
        outward < 0.03,
        "straight away from the centre the cardioid should be ~0, and is \
         {outward:.4}"
    );
    assert!(
        (broadside - 0.5).abs() < 0.02,
        "broadside the cardioid should be ~0.5, and is {broadside:.4}"
    );
}

// ---------------------------------------------------------------------------
// The field sum (§7.6, §11.8.1 rule 7)
// ---------------------------------------------------------------------------

/// **The split across row bands cannot change a pixel** (§11.8.1 rule 7,
/// §10.10).
///
/// Summing a complex field is a reduction and reduction order changes
/// floating-point results, so this is not the free property it is on a plate
/// whose pixels are independent lookups. What makes it hold is that the
/// partition is of the **output**: a band is a run of whole rows, every pixel
/// belongs to one band, and inside a band a pixel accumulates emitters in one
/// canonical address-ascending pass.
///
/// 1, 3, 7, 8 and 64 bands over 96 rows: 1 is the whole image in one band, 3
/// and 8 divide 96 evenly, 7 does not (thirteen-row bands and a remainder of
/// five), and 64 saturates — `ceil(96/64)` is a two-row band, so the plate
/// makes 48 chunks rather than the 64 asked for, which is the arithmetic a
/// partition test should exercise rather than assume.
///
/// Mutation: seeding the tile accumulator with the band's own first row
/// (`tile.fill(y0 as f32 * 1e-9)`) instead of `0.0` — a pixel's sum made to
/// depend on which band its row landed in, which is the bookkeeping half of
/// the property rather than the arithmetic half — fails with *"1 bands and 3
/// bands disagree at byte 24576"*.
#[test]
fn the_split_across_row_bands_cannot_change_a_pixel() {
    let features = features_for(Subject::default());
    let size = 96_u32;
    let built = source::build(&features, size, Shape::Subject);
    assert!(built.emitters.len() > 2_000, "a thin source proves little");
    let reference = field::sum(size, &built.emitters, 1);
    for bands in [3_usize, 7, 8, 64] {
        let other = field::sum(size, &built.emitters, bands);
        let first = reference
            .data
            .iter()
            .zip(&other.data)
            .position(|(a, b)| a.to_bits() != b.to_bits());
        assert!(
            first.is_none(),
            "1 bands and {bands} bands disagree at byte {}",
            first.unwrap_or(0) * 4
        );
    }
    // …and the whole render, not just the field: the tone chain reads a
    // histogram of the image, so a partition-dependent bit anywhere would
    // move the pivot and therefore every pixel.
    let opts = RenderOpts::new(512, true);
    let one = render_with_bands(&features, &opts, 1).expect("a render");
    for bands in [3_usize, 7, 8, 64] {
        let other = render_with_bands(&features, &opts, bands).expect("a render");
        assert!(
            one.pixmap.data() == other.pixmap.data(),
            "the rendered sheet differs at {bands} bands"
        );
    }
    // The band arithmetic is what it says: 64 bands over 96 rows is 48 chunks.
    assert_eq!(96_usize.div_ceil(64), 2);
    assert_eq!(96_usize.div_ceil(96_usize.div_ceil(64)), 48);
}

/// **The trig table is the transcendental, and it is within one quantum of
/// `libm`** (§7.6's "no transcendental in the inner loop").
///
/// 2^14 entries is 0.38 mrad, which is 1/16,000 of a fringe — far below
/// anything eight bits can show, and the reason the inner loop can be an
/// integer AND.
///
/// Mutation: dropping `TRIG_BITS` to 6 fails with *"one quantum is
/// 9.817477042468103e-2 rad"* — 256× the shipped table's step.
#[test]
fn the_trig_table_is_within_one_quantum_of_libm() {
    let trig = Trig::new();
    let quantum = Trig::quantum();
    assert!(
        (quantum - 0.000_383_495_196_971_410_3).abs() < 1e-18,
        "one quantum is {quantum:e} rad"
    );
    let mut worst = 0.0_f64;
    for step in 0..10_000 {
        #[allow(clippy::cast_precision_loss)]
        let phase = (step as f64) * 0.0491;
        #[allow(clippy::cast_possible_truncation)]
        let (cos, sin) = trig.at(phase as f32);
        let wrapped = phase % core::f64::consts::TAU;
        // The table truncates toward the bin below, so the exact answer is
        // somewhere in [bin, bin + quantum): compare the recovered angle.
        let recovered = libm::atan2(f64::from(sin), f64::from(cos));
        let mut delta = wrapped - recovered;
        while delta > core::f64::consts::PI {
            delta -= core::f64::consts::TAU;
        }
        while delta < -core::f64::consts::PI {
            delta += core::f64::consts::TAU;
        }
        worst = worst.max(delta.abs());
    }
    // One quantum plus the f32 rounding of the tabulated pair: measured
    // 3.9718e-4 against a quantum of 3.8350e-4, i.e. 3.6% of a step of table.
    assert!(
        worst <= 1.05 * quantum,
        "the table is off by {worst:e} rad, and one quantum is {quantum:e}"
    );
    assert!(
        (worst - 3.971_752_633_209_48e-4).abs() < 1e-12,
        "the worst table error is {worst:e} rad"
    );
}

/// **A global scale on every amplitude cancels in the pivot** — which is why
/// the prototype's amplitude renormalisation is not one of [`Port`]'s
/// switches.
///
/// The exposure pivot is a percentile of the render's own log-magnitude
/// histogram, so scaling every emitter scales every magnitude and moves the
/// pivot by the same factor. What does *not* cancel exactly is the
/// quantisation: the pivot is the bottom of one of 4,096 bins spread over 14
/// nepers, so the residual is at most one bin — 0.3425% of exposure, which is
/// a fraction of a code on all but the steepest part of the ramp.
///
/// Measured on the shaded sheet rather than on the pivot, so the mechanism
/// under test is the plate's and not the test's arithmetic.
///
/// Mutation: taking a *fixed* pivot in [`tone::shade_with`] (`let pivot =
/// 1.0;`) fails with *"a 4x amplitude scale moved 98.01% of the sheet, and
/// the pivot is supposed to absorb it"*.
#[test]
fn a_global_amplitude_scale_cancels_in_the_pivot() {
    let features = features_for(Subject::default());
    let size = 256_u32;
    let built = source::build(&features, size, Shape::Subject);
    let scaled: Vec<source::Emitter> = built
        .emitters
        .iter()
        .map(|emitter| source::Emitter {
            amp: emitter.amp * 4.0,
            ..*emitter
        })
        .collect();
    let plain = tone::shade(&field::sum(size, &built.emitters, field::BANDS));
    let brighter = tone::shade(&field::sum(size, &scaled, field::BANDS));

    let mut moved = 0_usize;
    let mut worst = 0_i32;
    for (a, b) in plain.chunks_exact(4).zip(brighter.chunks_exact(4)) {
        let delta = (0..3)
            .map(|channel| (i32::from(a[channel]) - i32::from(b[channel])).abs())
            .max()
            .unwrap_or(0);
        if delta >= 2 {
            moved += 1;
        }
        worst = worst.max(delta);
    }
    #[allow(clippy::cast_precision_loss)]
    let share = 100.0 * (moved as f64) / ((size as f64) * (size as f64));
    assert!(
        share < 1.0 && worst <= 4,
        "a 4x amplitude scale moved {share:.2}% of the sheet, and the pivot is \
         supposed to absorb it"
    );
    // The residual is the bin width and not zero, which is the honest form of
    // the claim: one of 4,096 bins over 14 nepers is 0.3425% of exposure.
    let bin = libm::exp(crate::tone::pivot::LOG_RANGE / (crate::tone::pivot::BINS as f64 - 1.0));
    assert!(
        (bin - 1.003_425).abs() < 1e-5,
        "one histogram bin is {:.4}% of exposure",
        100.0 * (bin - 1.0)
    );
}

// ---------------------------------------------------------------------------
// Tone (§7.6)
// ---------------------------------------------------------------------------

/// **The nodal estimate is a distance, and the mask is a Gaussian in it**
/// (§7.6).
///
/// `d = |Re ψ| / |∇ Re ψ|` is the first-order distance to the zero set, which
/// is what makes a nodal line a *constant width* whatever the local gradient —
/// a threshold on `|Re ψ|` would be wide where the field is flat and invisible
/// where it is steep. Measured on a synthetic field whose zero set is a known
/// straight line, at three gradients spanning a factor of 100.
///
/// Mutation: thresholding `|Re ψ|` directly (`d = re.abs()`) fails with *"at
/// gradient 0.01 the line is 17.90x the width it is at gradient 1.00"* — the
/// full 100× being cut off only because the mask saturates at 1.
#[test]
fn the_nodal_estimate_is_a_distance_not_a_threshold() {
    let size = 64_u32;
    let width = 2.0_f64;
    let mut widths = Vec::new();
    for gradient in [0.01_f32, 0.1, 1.0] {
        // Re ψ = gradient · (x − 31.5), Im ψ = 0: a straight nodal line down
        // the middle, at three very different gradients.
        let mut data = vec![0.0_f32; (size as usize) * (size as usize) * 2];
        for y in 0..size as usize {
            for x in 0..size as usize {
                #[allow(clippy::cast_precision_loss)]
                let value = gradient * ((x as f32) - 31.5);
                data[(y * (size as usize) + x) * 2] = value;
            }
        }
        let field = FieldBuf { size, data };
        let mask = tone::nodal_mask(&field, width);
        // The mask's own integral across the line, in pixels — the width the
        // line actually draws.
        let row = 32_usize;
        let drawn: f64 = (0..size as usize)
            .map(|x| f64::from(mask[row * (size as usize) + x]))
            .sum();
        widths.push(drawn);
        // At the zero the mask is 1 and two widths away it is e^-4.
        let centre = f64::from(mask[row * (size as usize) + 31]);
        assert!(
            centre > 0.9,
            "gradient {gradient}: the mask is {centre:.4} at the zero"
        );
    }
    let spread = widths[0] / widths[2];
    assert!(
        (spread - 1.0).abs() < 0.02,
        "at gradient 0.01 the line is {spread:.2}x the width it is at \
         gradient 1.00"
    );
    // …and the width is the Gaussian's: ∫exp(−(d/w)²) dd = w·√π.
    let expected = width * libm::sqrt(core::f64::consts::PI);
    assert!(
        (widths[2] - expected).abs() < 0.05,
        "the drawn width is {:.4} px and a Gaussian of w = {width} integrates \
         to {expected:.4}",
        widths[2]
    );
}

/// **The compression chain is monotone and lands where §7.6 says it does.**
///
/// A tone curve rearranges emphasis and never rearranges the data: a brighter
/// sample is never drawn darker. The three stages are `asinh` at `a = 8`, a
/// `t^2.4` shadow curve and a `1 − exp(−t/0.8)` highlight rolloff, and the
/// shoulder is what stops a caustic cusp clipping to a flat white scab —
/// nothing reaches exactly 1.
///
/// Mutation: replacing the shadow curve with the identity (`SHADOW_GAMMA`
/// 2.4 → 1.0) fails with *"a twentieth of the pivot draws 0.280973 with the
/// shadow curve and 0.280973 without it"* — the two become the same number,
/// which is the point.
#[test]
fn the_compression_chain_is_monotone_and_reaches_neither_end() {
    let mut previous = -1.0_f64;
    for step in 0..=4_000 {
        let value = f64::from(step) / 100.0;
        let t = tone::compress(value);
        assert!(t >= previous, "the curve dips at v = {value}");
        assert!((0.0..1.0).contains(&t), "v = {value} left [0, 1): {t}");
        previous = t;
    }
    assert!(tone::compress(0.0).abs() < 1e-15, "zero draws black");

    // **What the shadow curve is worth**, against the same chain without it.
    // A twentieth of the pivot is an ordinary pixel of the field, and asinh
    // plus the shoulder alone leave it at 0.2810 — a flat mid-grey over most
    // of the frame, which is exactly §7.6's complaint that "a
    // Rayleigh-distributed field has a *narrow* dynamic range and asinh alone
    // leaves everything at mid-grey".
    let ordinary = tone::compress(0.05);
    let without_shadow = crate::tone::shoulder(
        crate::tone::asinh(0.05 * tone::EXPOSURE, tone::ASINH_A),
        tone::HIGHLIGHT_SOFT,
    );
    assert!(
        (ordinary - 0.049_803).abs() < 1e-5 && (without_shadow - 0.280_973).abs() < 1e-5,
        "a twentieth of the pivot draws {ordinary:.6} with the shadow curve \
         and {without_shadow:.6} without it"
    );
    assert!(
        without_shadow / ordinary > 5.0,
        "the shadow curve is worth {:.2}x at a twentieth of the pivot",
        without_shadow / ordinary
    );

    // **What the shoulder is worth**: without it, four times the pivot and
    // forty times it are both past 1 and clip to the same flat white; with it
    // they are 0.9915 and 0.999995, so a cusp keeps its gradient.
    let four = tone::compress(4.0);
    let forty = tone::compress(40.0);
    let four_clipped = crate::tone::gamma(
        crate::tone::asinh(4.0 * tone::EXPOSURE, tone::ASINH_A),
        tone::SHADOW_GAMMA,
    );
    assert!(
        (four - 0.991_542).abs() < 1e-5 && (forty - 0.999_995).abs() < 1e-5,
        "four and forty times the pivot draw {four:.6} and {forty:.6}"
    );
    assert!(
        four_clipped > 1.0 && four < forty,
        "without the shoulder four times the pivot is already {four_clipped:.4}, \
         so it and everything above it clip to one flat white"
    );
}

/// **The transfer curves are three monotone-in-luminance ramps through
/// §7.6's four colours, and every anchor is inside sRGB** (§7.4.2).
///
/// Near-black indigo → teal → pale gold → white. Monotone in luminance is what
/// makes the plate's palette legible as *intensity*: the colour says where on
/// the tone curve a pixel sits, and never says two things at once. It is also
/// what puts this plate **outside** §11.11.5's third class of ink-instrument
/// limitation: `ink%` and `depth` are differences of luminance, and a change
/// to this picture is a change to its luminance by construction.
///
/// **The gamut half is §7.4.2's obligation on an authored palette**, which
/// this plate acquired in PR 22 when its provenance was corrected from
/// *computed*. It is satisfied by construction and this is what says so: the
/// anchors are display sRGB triples inside `[0, 1]`, so no gamut mapping is
/// reachable, and §7.4.2's "all 25 hue nudges lane 1 can produce and the
/// chroma perturbation's bound" cannot reach them either, because
/// [`Ramp::new`](tone::Ramp::new) takes **no arguments** — the plate reads no
/// sketch lane, constructs no `PlateSeeds` and draws no `LayerNoise`
/// ([`a_featureless_input_draws_the_grounds_own_circle`] is the behavioural
/// form of the same fact).
///
/// Mutation: swapping the 0.62 and 0.92 anchors — a plausible "more gold in
/// the midtones" edit — fails with *"the ramp's luminance dips at t = 0.62:
/// 0.7603 after 0.7620"*. Mutation for the gamut half: pushing the top
/// anchor's red to 1.040 fails with *"the coded ramp's r leaves sRGB at
/// t = 0.955: 1.0006249999999999"*.
#[test]
fn the_transfer_curves_are_monotone_in_luminance() {
    let ramp = tone::Ramp::new();
    let mut previous = -1.0_f64;
    for step in 0..=1_000 {
        let t = f64::from(step) / 1_000.0;
        let luma = ramp.at(t).luma();
        assert!(
            luma >= previous - 1e-12,
            "the ramp's luminance dips at t = {t:.2}: {luma:.4} after \
             {previous:.4}"
        );
        previous = luma;
    }
    // The four colours §7.6 names, as sRGB codes, so a re-tune of an anchor
    // has to be a deliberate act.
    let encoder = crate::field::light::SrgbEncoder::new();
    assert_eq!(encoder.encode_rgb(ramp.at(0.00)), [3, 4, 8], "near-black");
    assert_eq!(encoder.encode_rgb(ramp.at(0.18)), [9, 14, 33], "indigo");
    assert_eq!(encoder.encode_rgb(ramp.at(0.62)), [31, 115, 133], "teal");
    assert_eq!(
        encoder.encode_rgb(ramp.at(0.92)),
        [247, 224, 168],
        "pale gold"
    );
    assert_eq!(encoder.encode_rgb(ramp.at(1.00)), [255, 250, 237], "white");
    // An anchor read as a **display** colour is the anchor: converting to
    // linear and back is the identity to one code, which is what makes the
    // linear-light interpolation §7.4.4 asks for cost nothing at the stops.
    assert_eq!(
        encoder.encode_rgb(ramp.at(0.80)),
        [158, 184, 168],
        "the 0.80 anchor"
    );

    // §7.4.2's gamut obligation on an authored palette: every colour the ramp
    // can emit, at either reading of the anchors, is inside sRGB with the
    // 1e-9 tolerance that section fixes — so the normative gamut mapper is
    // never reached and there is nothing for it to do.
    for (label, ramp) in [
        ("linear", tone::Ramp::new()),
        ("coded", tone::Ramp::coded()),
    ] {
        for step in 0..=1_000 {
            let t = f64::from(step) / 1_000.0;
            let colour = ramp.at(t);
            for (channel, value) in [("r", colour.r), ("g", colour.g), ("b", colour.b)] {
                assert!(
                    (-1e-9..=1.0 + 1e-9).contains(&value),
                    "the {label} ramp's {channel} leaves sRGB at t = {t:.3}: {value}"
                );
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The plate (§7.1, §7.6, §11.11.5)
// ---------------------------------------------------------------------------

/// **The composition is a faithful reduction of the reference canvas** (§7.1,
/// §7.2.3).
///
/// Positions scale by `s`, wavenumbers by `1/s`, and the phase `k·r` is
/// therefore invariant — so a 512² render is the 2048² picture at a quarter
/// the sampling rate rather than a different picture. That is what §7.2.3's
/// "a fixed-population family is quoted in canvas units and scales with
/// `size/2048`" means for a fringe.
///
/// Mutation: leaving `k` in reference units (dropping the `/ scale`) fails
/// with *"k·r moved by 75.00% between 512² and 2048²"*, and the 512² golden
/// would then be a picture with a quarter of the fringes.
#[test]
fn the_composition_is_a_faithful_reduction_of_the_reference_canvas() {
    let features = features_for(Subject::default());
    let reference = source::build(&features, REFERENCE_SIZE, Shape::Subject);
    let small = source::build(&features, 512, Shape::Subject);
    assert_eq!(reference.emitters.len(), small.emitters.len());
    let scale = 512.0 / f64::from(REFERENCE_SIZE);
    let mut worst_position = 0.0_f64;
    let mut worst_phase = 0.0_f64;
    for (big, little) in reference.emitters.iter().zip(&small.emitters) {
        let want_x = f64::from(big.x) * scale;
        let want_y = f64::from(big.y) * scale;
        worst_position = worst_position
            .max((f64::from(little.x) - want_x).abs())
            .max((f64::from(little.y) - want_y).abs());
        // k·r at a fixed reference distance of 300 px.
        let big_phase = f64::from(big.k) * 300.0;
        let little_phase = f64::from(little.k) * 300.0 * scale;
        worst_phase = worst_phase.max((little_phase - big_phase).abs() / big_phase.max(1e-9));
    }
    assert!(
        worst_position < 1e-3,
        "an emitter moved {worst_position:.6} px off the reduction"
    );
    assert!(
        worst_phase < 1e-6,
        "k·r moved by {:.2}% between 512² and 2048²",
        100.0 * worst_phase
    );
}

/// **`Plate::ground` is the Bessel bullseye, and it is not the render**
/// (§11.11.5).
///
/// A perfect circle of 3,000 equal, in-phase emitters at one wavenumber. §7.6:
/// "for a perfect circle that envelope collapses to a Bessel bullseye, and for
/// a wobbled circle it opens into a web of folds and cusps filling the
/// interior" — so the ground is the plate with the binary taken out and none
/// of the physics.
///
/// Mutation: pointing [`Interference::ground`] at `Shape::Subject` — §11.11.5's
/// own named mutation, "pointing a plate's `ground` at its `render`" — fails
/// with *"a control that is the thing it controls proves nothing"*.
#[test]
fn the_ground_is_a_circle_of_equal_in_phase_emitters() {
    let features = features_for(Subject::default());
    let built = source::build(&features, REFERENCE_SIZE, Shape::Ground);
    assert_eq!(
        built.emitters.len(),
        source::EMITTERS,
        "the ground drops nothing: the holes are the binary's"
    );
    let half = f64::from(REFERENCE_SIZE) / 2.0;
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for emitter in &built.emitters {
        let dx = f64::from(emitter.x) - half;
        let dy = f64::from(emitter.y) - half;
        let radius = libm::sqrt(dx * dx + dy * dy) / (half * source::RADIUS_FRAC);
        low = low.min(radius);
        high = high.max(radius);
        assert!(
            (f64::from(emitter.amp) - 1.0).abs() < 1e-6,
            "a ground emitter carries amplitude {}",
            emitter.amp
        );
        assert!(
            (f64::from(emitter.k) - source::K_GROUND).abs() < 1e-6,
            "a ground emitter carries k {}",
            emitter.k
        );
    }
    assert!(
        (low - 1.0).abs() < 1e-5 && (high - 1.0).abs() < 1e-5,
        "the ground's radius spans [{low:.4}, {high:.4}] of R and a circle \
         spans [1.0000, 1.0000]"
    );
    assert!((source::K_GROUND - 1.05).abs() < 1e-12);

    // And the walker's first question: the ground is not the render.
    let opts = RenderOpts::new(128, true);
    let drawn = Interference.render(&features, &opts).expect("a render");
    let bare = Interference.ground(&features, &opts).expect("a ground");
    assert!(
        drawn.pixmap.data() != bare.pixmap.data(),
        "a control that is the thing it controls proves nothing"
    );
}

/// **A featureless input produces the ground, not a picture** (§11.8.1
/// rule 6's third question).
///
/// > Ask what a featureless input would produce.
///
/// A file whose entropy curve is one value everywhere has no shape to give the
/// loop, so the wobble is exactly zero and the plate draws a circle — which is
/// the ground's geometry, reached from the other direction. What that says is
/// that the web in a real render is the *bytes* at those addresses and not the
/// plate's own arithmetic (§7.2.1 corollary 1).
///
/// Mutation: seeding the placement law with anything of the plate's own — a
/// `LayerNoise` jitter at 0.5% of the radius, which is the shape the
/// prototype's `jitter` knob had and this port deletes — fails with *"a
/// featureless input still wobbled: radius spans [0.995002, 1.004994]"*.
#[test]
fn a_featureless_input_draws_the_grounds_own_circle() {
    let features = features_for(Subject::featureless());
    let built = source::build(&features, REFERENCE_SIZE, Shape::Subject);
    let half = f64::from(REFERENCE_SIZE) / 2.0;
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    for emitter in &built.emitters {
        let dx = f64::from(emitter.x) - half;
        let dy = f64::from(emitter.y) - half;
        let radius = libm::sqrt(dx * dx + dy * dy) / (half * source::RADIUS_FRAC);
        low = low.min(radius);
        high = high.max(radius);
    }
    assert!(
        (low - 1.0).abs() < 1e-5 && (high - 1.0).abs() < 1e-5,
        "a featureless input still wobbled: radius spans [{low:.6}, {high:.6}]"
    );
}

/// **An empty code tier is an unexposed frame, not a panic** (§7.1, §9.6).
///
/// `Tier::Code` means the CLI declines the input with exit 3 before the plate
/// is reached, but the golden harness renders every plate on every fixture in
/// its plan, so the degenerate path has to be total. A degenerate-but-valid
/// input renders; it does not error.
///
/// Mutation: indexing `functions[0]` in `va_span_of` without the `first()`
/// guard fails here with *"index out of bounds: the len is 0 but the index is
/// 0"*.
#[test]
fn an_empty_code_tier_renders_an_unexposed_frame() {
    let features = features_for(Subject {
        functions: 0,
        ..Subject::default()
    });
    let opts = RenderOpts::new(64, true);
    let output = Interference.render(&features, &opts).expect("a render");
    assert!(output.caps.is_empty());
    let census = describe(&features);
    assert_eq!(census.kept, 0);
    assert_eq!(census.offered, source::EMITTERS);
    // Every pixel is the ramp's own floor plus the vignette — the sheet
    // before any light.
    let data = output.pixmap.data();
    assert!(
        data.chunks_exact(4).all(|pixel| pixel[3] == 255),
        "the frame is opaque"
    );
    let brightest = data
        .chunks_exact(4)
        .map(|pixel| pixel[0].max(pixel[1]).max(pixel[2]))
        .max()
        .unwrap_or(255);
    assert!(
        brightest <= 48,
        "an unexposed frame reached code {brightest}"
    );
    // The ground of an empty subject is still the bullseye: the ground is the
    // plate's own paper and does not depend on the code tier.
    let bare = Interference.ground(&features, &opts).expect("a ground");
    assert!(output.pixmap.data() != bare.pixmap.data());
}

/// **Nothing is reported, because 3,000 is a count and not a cap** (§12.3,
/// §11.8.1 rule 3).
///
/// The plate-side half; `interference_corpus`'s
/// `the_sampling_count_is_fixed_and_nothing_is_reported` is the same claim on
/// real material and at both canvas sizes.
///
/// Mutation: `caps.record_if(built.kept < source::EMITTERS, "interference_emitters")`
/// — the shape a plate that mistook the count for a cap would write — fails
/// with *"240 functions reported [\"interference_emitters\"]"*, on every
/// subject with a gap in it.
#[test]
fn the_fixed_count_is_never_reported_as_a_cap() {
    for subject in [
        Subject::default(),
        Subject::gapless(),
        Subject {
            functions: 1,
            ..Subject::default()
        },
        Subject {
            functions: 0,
            ..Subject::default()
        },
    ] {
        let features = features_for(subject);
        let census = describe(&features);
        assert_eq!(
            census.offered, 3_000,
            "{} functions offered {} samples, and §12.3's row is 3,000",
            subject.functions, census.offered
        );
        let output = Interference
            .render(&features, &RenderOpts::new(64, true))
            .expect("a render");
        assert!(
            output.caps.is_empty(),
            "{} functions reported {:?}",
            subject.functions,
            output.caps.names()
        );
    }
}

/// **The circular low-pass wraps exactly and its kernel is triangular.**
///
/// Prefix sums over a tripled series make the wrap-around exact rather than
/// approximate at the seam, and two boxcar passes make the kernel triangular
/// rather than a box — a box is a sinc in frequency and rings, which on a
/// source curve is a ripple nobody asked for.
///
/// Mutation: one pass instead of two leaves the impulse response a rectangle
/// and fails with *"the kernel is flat: the peak is 1.00x the shoulder, and a
/// triangle is 2.00x"*.
#[test]
fn the_low_pass_wraps_exactly_and_its_kernel_is_a_triangle() {
    // An impulse in a circular series: the response is the kernel.
    let mut impulse = vec![0.0_f64; 400];
    impulse[200] = 400.0;
    let response = source::circular_smooth(&impulse, 0.10);
    // Two boxcars of half-width 20 give a triangle of half-width 40.
    let peak = response[200];
    let shoulder = response[180];
    assert!(
        (peak / shoulder - 2.0).abs() < 0.06,
        "the kernel is flat: the peak is {:.2}x the shoulder, and a triangle \
         is 2.00x",
        peak / shoulder
    );
    assert!(
        response[159] < 1e-12 && response[241] < 1e-12,
        "the kernel reaches past its support"
    );
    // Mass is conserved and the wrap is exact: an impulse at the seam gives
    // the same kernel, rotated.
    let mut at_seam = vec![0.0_f64; 400];
    at_seam[0] = 400.0;
    let wrapped = source::circular_smooth(&at_seam, 0.10);
    for offset in 0..40 {
        assert!(
            (wrapped[(400 + offset - 20) % 400] - response[180 + offset]).abs() < 1e-9,
            "the seam response differs at offset {offset}"
        );
    }
    let before: f64 = impulse.iter().sum();
    let after: f64 = response.iter().sum();
    assert!((before - after).abs() < 1e-9, "the low-pass lost mass");
    // Degenerate inputs are the identity rather than a panic.
    assert_eq!(source::circular_smooth(&[1.0, 2.0], 0.5), vec![1.0, 2.0]);
    assert_eq!(source::circular_smooth(&[], 0.5), Vec::<f64>::new());
    assert_eq!(
        source::circular_smooth(&[1.0, 2.0, 3.0], 0.0),
        vec![1.0, 2.0, 3.0]
    );
    assert_eq!(source::circular_smooth(&[1.0, 2.0, 3.0], 0.5).len(), 3);
}

/// **The modal instruction length is the mode, and a tie goes to the shorter
/// length** (§10 mechanism 3: a total order, even over a histogram that ties).
///
/// Mutation: `count >= best` instead of `count > best` — the one-character
/// version of "ties go to the longer" — fails with *"a tie between 3 and 7
/// resolved to 7"*.
#[test]
fn the_modal_length_is_the_mode_and_ties_go_short() {
    let mut hist = [0_u32; 15];
    hist[2] = 9;
    hist[6] = 9;
    assert!(
        (source::modal_length(&hist) - 3.0).abs() < 1e-12,
        "a tie between 3 and 7 resolved to {}",
        source::modal_length(&hist)
    );
    hist[6] = 10;
    assert!((source::modal_length(&hist) - 7.0).abs() < 1e-12);
    assert!(source::modal_length(&[0; 15]).abs() < 1e-12);
    let mut top = [0_u32; 15];
    top[14] = 3;
    assert!((source::modal_length(&top) - 15.0).abs() < 1e-12);
}
