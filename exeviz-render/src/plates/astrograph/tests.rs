//! The plate's own tests (design §7.16), under §11.8.1's seven conventions.
//!
//! The pieces are tested where they live — [`field::sky`](crate::field::sky)
//! owns the four projection stages since §7.16.1's promotion, [`super::tone`]
//! the two channels, [`super::emission`] the ramp, [`super::marks`] the star
//! statistic, [`super::volume`] the stack, [`super::compose`] the optics. What is
//! tested *here* is the plate: the marks that reach the page, the crop's cost in
//! functions, the claims §7.16.4 makes mark by mark, and the things a 512² pixel
//! golden cannot see.
//!
//! **§7.16.1's cross-plate registration test is not here**, and it cannot be: it
//! compares this plate's coordinates with the orrery's, a plate may not reach
//! into another plate's module (§7.2.6, `scripts/lint-wall.sh` check 6), so it
//! lives in `exeviz-render/tests/sky_registration.rs` where it can see both
//! plates' public surfaces and neither of them can see it.
//!
//! # §11.8.1 rule 3, stated for this plate
//!
//! This plate reports **no** cap, and §7.16.7 says why: `MAX_FUNCTIONS` is
//! 65,536, so a star cap at 65,536 can never bind. Rule 3's other half is
//! therefore the whole of its cap obligation, and
//! [`the_densest_reachable_subject_leaves_every_limit_clear`] is it — the
//! schema's own maximum function count, every mark family measured against its
//! limit, and `exeviz:caps` asserted empty.
//!
//! # §11.8.1 rule 4, and what this plate can honestly offer
//!
//! Rule 4 asks a ported plate for a parameter-reconstruction check against the
//! prototype's published figures, and this plate is the only one in the set whose
//! prototype **cannot** be compared digest to digest: §6.1 keys a seed to
//! `(plate, layer)` and the prototype renders under `astrograph-proto`, so every
//! seeded layer differs and not one of its sixty-six recorded digests is
//! reachable from here. What is offered instead is
//! [`every_number_the_design_states_is_the_number_the_code_uses`], which pins
//! §7.16's specification against the code, and — in the PR notes rather than
//! here, because it needs a sidecar `gallery/` holds and the repository excludes
//! — the four 2048² sheets rendered by both programs with the prototype's id
//! forced to this plate's, compared pixel for pixel.
//!
//! # §11.8.1 rule 5, stated for this plate
//!
//! The reachable parameter rectangle is *(function count) × (class runs) ×
//! (canvas size)*, and the sweeps below cover it rather than the point the
//! fixtures land on: the function count at 0, 1, the schema's 65,536 and past
//! it; the canvas at 512, 1024, 2048 and 8192, which is §7.1's whole clamp; and
//! the degenerate class maps (empty, short, overshooting) that
//! [`a_degenerate_sidecar_still_produces_a_sheet`] drives.
//!
//! # §11.8.1 rule 6, and this plate's two image statistics
//!
//! Rule 6 — an image statistic can be satisfied by *covering* a defect rather
//! than removing it — has caught this plate's own statistics three times
//! (§7.16.3, §7.16.6), and the shipped consequence is that **no test here
//! asserts an image statistic as a quality bar**. What the tests assert about the
//! picture is either exact (a byte-compare, a population count, a monotone
//! ordering) or a floor on a rank correlation whose *own* control is in the same
//! test. The flatness pair is frozen in `flatness.txt` as a regression, which is
//! what §11.11 makes it.
//!
//! # §11.8.1 rule 7
//!
//! This plate partitions nothing: one pass, one thread, no bands, no tiles. Rule
//! 7 asks nothing of it, and [`the_plate_draws_in_one_pass`] is the one-line
//! statement of that so a future partition arrives with the rule attached.

use std::sync::OnceLock;

use exeviz_core::features::limits::MAX_FUNCTIONS;
use exeviz_core::features::{
    Arch, BinaryFormat, ByteClass, ByteFeatures, CallEdge, CallTarget, ClassMapBuilder, ClassRun,
    CodeFeatures, CodeTexture, Container, DigramField, Discovery, DiscoveryProvenance,
    EntropyCurve, Features, FingerprintKind, Function, Identity, Import, InputInfo, RelocDensity,
    Section, SectionKind, StringSample, Thunk, ThunkKind, TrigramCloud, ValueCurve,
    ANALYSIS_VERSION, FEATURES_FORMAT_VERSION, NORMALIZATION_VERSION, PERM_R, PERM_W, PERM_X,
    TOOL_VERSION,
};
use tiny_skia::Pixmap;

use crate::field::light::Rgb;
use crate::field::noise::Noise;
use crate::field::sky;
use crate::plate::REFERENCE_SIZE;

use super::compose::Draw;
use super::*;

// ---------------------------------------------------------------------------
// A synthetic sidecar with every field this plate reads
// ---------------------------------------------------------------------------

/// How the synthetic file is laid out, in bytes. The class runs below cover it
/// exactly, which is §3.4's own invariant.
const FILE_SIZE: u64 = 24_576;

/// What one synthetic subject varies.
#[derive(Debug, Clone, Copy)]
struct Subject {
    functions: usize,
    thunks: usize,
    imports: usize,
    entry: bool,
    /// Give the functions file-backed ranges. Without them a function whose
    /// entry VA is unmapped has no offset and earns no star, which is the
    /// population claim §7.16.4's star row makes.
    ranges: bool,
    format: BinaryFormat,
    /// Where the functions' entry VAs start. Outside every section's range it
    /// makes them **unplaceable**, which is the population §7.16.4's star row is
    /// about: a star is a function with *file-backed* bytes.
    code_va: u64,
}

impl Default for Subject {
    fn default() -> Self {
        Subject {
            functions: 48,
            thunks: 6,
            imports: 4,
            entry: true,
            ranges: true,
            format: BinaryFormat::Elf64,
            code_va: 0x1000,
        }
    }
}

/// A sidecar whose **claimed code is a narrow entropy band inside a wide sky** —
/// the shape §7.16.2's hue fit exists for, and the one `sample()` does not have.
///
/// `sample()`'s entropy curve is `900 + (window · 613) % 3100`, a sawtooth with no
/// relation to its class map, so its code region and its whole sky have the same
/// distribution and a fit to either produces the same stretch. Measured: with the
/// fit widened to the whole sky, every assertion in
/// `the_hue_stretch_is_fitted_to_the_claimed_code_region` stayed green (`E4`,
/// `PASSED (bad)` on its first run) — a claim whose instrument could not see it,
/// which is §11.8.1 rule 1's PR-24 clause. On this subject the same mutation
/// prints "the code region occupies **487** of the ramp", 4.87% against 8,446.
///
/// Here the windows over the `Code` run carry 1,800–1,960 and every other window
/// spans 200–4,000, so the region is 4% of the sky's range. Fitted to the region,
/// the ramp is spent on that band; fitted to the sky, the band gets 4% of the ramp.
/// §7.16.2's two measured figures — 55.0–81.1% fitted against 19.8–25.6% globally —
/// are that difference on real subjects.
fn features_with_a_narrow_code_band() -> Features {
    let mut features = raw_features(Subject::default());
    let window = EntropyCurve::window_size_for(FILE_SIZE);
    let windows = features.bytes.entropy.values_q.len();
    // The `Code` run of `raw_features`' class map: 8,192 bytes after a 1,024-byte
    // header. Read off the map rather than restated, so the two cannot drift.
    let runs = features
        .bytes
        .class_map
        .runs()
        .expect("the class map decodes");
    let mut start = 0_u64;
    let mut code = 0_u64..0_u64;
    for run in &runs {
        let end = start + u64::from(run.len);
        if run.class == ByteClass::Code {
            code = start..end;
            break;
        }
        start = end;
    }
    assert!(
        code.end > code.start,
        "the fixture has no claimed code in it"
    );
    features.bytes.entropy = EntropyCurve {
        window,
        values_q: (0..windows)
            .map(|index| {
                let offset = (index as u64) * u64::from(window);
                #[allow(clippy::cast_possible_truncation)]
                if code.contains(&offset) {
                    (1_800 + (index % 5) * 40) as u16
                } else {
                    (200 + (index * 613) % 3_800) as u16
                }
            })
            .collect(),
    };
    // §3.3's invariant, the same one the flattened control had to respect: a
    // section's `entropy_q` is the coverage-weighted mean of the curve over its file
    // range, and `finalize()` re-verifies it. Found here the way it was found there
    // — by the panic, which is `finalize()` doing its job on a hand-built subject.
    let size = features.input.file_size;
    for section in &mut features.container.sections {
        let end = section.file_off.saturating_add(section.file_size);
        section.entropy_q = features
            .bytes
            .entropy
            .mean_q(size, section.file_off, end)
            .unwrap_or(0);
    }
    features.finalized = false;
    features.finalize();
    features
}

/// A finalized sidecar for one synthetic subject.
fn features_for(subject: Subject) -> Features {
    let mut features = raw_features(subject);
    features.finalize();
    features
}

/// The same sidecar without `finalize()` — for the cap sweep, whose function
/// count is large enough that the schema's own re-verification dominates the test
/// and proves nothing about this plate.
#[allow(clippy::cast_possible_truncation, clippy::too_many_lines)]
fn raw_features(subject: Subject) -> Features {
    let entropy = EntropyCurve {
        window: EntropyCurve::window_size_for(FILE_SIZE),
        values_q: (0..EntropyCurve::window_count_for(FILE_SIZE))
            .map(|window| (900 + (window * 613) % 3_100) as u16)
            .collect(),
    };

    let mut class_map = ClassMapBuilder::new();
    class_map.push(ByteClass::Header, 1_024);
    class_map.push(ByteClass::Code, 8_192);
    class_map.push(ByteClass::CodeUnclaimed, 1_024);
    class_map.push(ByteClass::ImportStub, 512);
    class_map.push(ByteClass::AsciiString, 2_048);
    class_map.push(ByteClass::Relocation, 2_048);
    class_map.push(ByteClass::Data, 4_096);
    class_map.push(ByteClass::HighEntropy, 4_096);
    class_map.push(ByteClass::ZeroRun, 1_024);
    class_map.push(
        ByteClass::PadRun,
        FILE_SIZE - (1_024 + 8_192 + 1_024 + 512 + 2_048 + 2_048 + 4_096 + 4_096 + 1_024),
    );

    let file: Vec<u8> = (0..FILE_SIZE).map(|offset| (offset % 251) as u8).collect();
    let mut counts = [0_u32; 65_536];
    for pair in file.windows(2) {
        counts[DigramField::cell_index(pair[0], pair[1])] += 1;
    }
    let stride = TrigramCloud::stride_for(FILE_SIZE);
    let points: Vec<[u8; 3]> = (0..file.len().saturating_sub(2))
        .step_by(stride as usize)
        .map(|offset| [file[offset], file[offset + 1], file[offset + 2]])
        .collect();

    let functions: Vec<Function> = (0..subject.functions)
        .map(|index| {
            let index = index as u32;
            let cfg_edges = 8 + index % 7;
            let basic_blocks = 6 + index % 4;
            let start = subject.code_va + u64::from(index) * 24;
            Function {
                index,
                entry_va: start,
                ranges: if subject.ranges {
                    vec![(start, 24)]
                } else {
                    Vec::new()
                },
                claimed_len: if subject.ranges { 24 } else { 0 },
                name: None,
                discovery: Discovery::Symbol,
                fingerprint_member: true,
                norm_hash: format!("{:02x}", index % 256).repeat(16),
                instr_count: 4 + index % 400,
                basic_blocks,
                cfg_edges,
                cyclomatic: Function::cyclomatic_for(cfg_edges, basic_blocks),
                loop_depth_max: 1,
                branch_count: 3,
                opclass_mix_b64: Function::encode_opclass_mix(&[1; 16]),
                len_hist: [2, 4, 6, 4, 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0],
                callees_out: 1,
                callers_in: index % 9,
            }
        })
        .collect();

    let mut call_edges: Vec<CallEdge> = Vec::new();
    for index in 0..subject.functions.saturating_sub(1) {
        call_edges.push(CallEdge {
            from: index as u32,
            to: CallTarget::Function(index as u32 + 1),
            count: 3,
        });
    }
    for index in 0..subject.functions.min(subject.imports * 3) {
        call_edges.push(CallEdge {
            from: index as u32,
            to: CallTarget::Import((index % subject.imports.max(1)) as u32),
            count: 7 - (index % 5) as u32,
        });
    }

    Features {
        format_version: FEATURES_FORMAT_VERSION,
        analysis_version: ANALYSIS_VERSION,
        tool_version: TOOL_VERSION.to_owned(),
        input: InputInfo {
            filename: "astrograph-sample.elf".to_owned(),
            file_size: FILE_SIZE,
            file_blake3: "4d".repeat(32),
            format: subject.format,
            arch: Arch::X86_64,
            little_endian: true,
            entry_va: if subject.entry { 0x1000 } else { 0 },
        },
        identity: Identity {
            kind: FingerprintKind::Semantic,
            fingerprint: "9b2e".repeat(16),
            normalization_version: NORMALIZATION_VERSION,
            sketch: [11, 7, 3, 129, 41, 5, 19, 2],
            discovery: DiscoveryProvenance::none(),
        },
        container: Container {
            sections: vec![
                Section {
                    index: 0,
                    name: ".text".to_owned(),
                    kind: SectionKind::Code,
                    va: 0x1000,
                    vsize: 8_192,
                    file_off: 1_024,
                    file_size: 8_192,
                    perms: PERM_R | PERM_X,
                    entropy_q: entropy.mean_q(FILE_SIZE, 1_024, 9_216).unwrap_or(0),
                    class_tally: {
                        let mut tally = [0_u64; 13];
                        tally[ByteClass::Code.index()] = 8_192;
                        tally
                    },
                },
                Section {
                    index: 1,
                    name: ".rodata".to_owned(),
                    kind: SectionKind::Rodata,
                    va: 0x4000,
                    vsize: 4_096,
                    file_off: 10_752,
                    file_size: 4_096,
                    perms: PERM_R,
                    entropy_q: entropy.mean_q(FILE_SIZE, 10_752, 14_848).unwrap_or(0),
                    class_tally: {
                        let mut tally = [0_u64; 13];
                        tally[ByteClass::AsciiString.index()] = 2_048;
                        tally[ByteClass::Relocation.index()] = 2_048;
                        tally
                    },
                },
                Section {
                    index: 2,
                    name: ".data".to_owned(),
                    kind: SectionKind::Data,
                    va: 0x6000,
                    vsize: 8_192,
                    file_off: 14_848,
                    file_size: 8_192,
                    perms: PERM_R | PERM_W,
                    entropy_q: entropy.mean_q(FILE_SIZE, 14_848, 23_040).unwrap_or(0),
                    class_tally: {
                        let mut tally = [0_u64; 13];
                        tally[ByteClass::Data.index()] = 4_096;
                        tally[ByteClass::HighEntropy.index()] = 4_096;
                        tally
                    },
                },
            ],
            segments: Vec::new(),
            imports: (0..subject.imports)
                .map(|index| Import {
                    index: index as u32,
                    library: "libc.so.6".to_owned(),
                    symbol: format!("sym_{index}"),
                    call_count: 3 + index as u32,
                })
                .collect(),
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
            thunks: (0..subject.thunks)
                .map(|index| Thunk {
                    va: 0x1000 + (index as u64) * 16,
                    import: (index % subject.imports.max(1)) as u32,
                    kind: ThunkKind::Plt,
                })
                .collect(),
            texture: CodeTexture::empty(),
            opclass_totals: [7; 16],
        },
        warnings: Vec::new(),
        finalized: false,
    }
}

fn sample() -> &'static Features {
    static SAMPLE: OnceLock<Features> = OnceLock::new();
    SAMPLE.get_or_init(|| features_for(Subject::default()))
}

/// One 512² sheet of the sample, kept once: several tests below ask questions of
/// the same picture, and a render each would be several seconds of `Slow`.
fn proof() -> &'static Pixmap {
    static PROOF: OnceLock<Pixmap> = OnceLock::new();
    PROOF.get_or_init(|| {
        Astrograph
            .render(sample(), &RenderOpts::new(512, true))
            .expect("the sample renders")
            .pixmap
    })
}

fn stats() -> &'static SkyStats {
    static STATS: OnceLock<SkyStats> = OnceLock::new();
    STATS.get_or_init(|| describe(sample()).expect("the sky describes"))
}

fn opts(size: u32) -> RenderOpts {
    RenderOpts::new(size, true)
}

/// Rec. 709 luminance of every pixel of a sheet, in the one convention §11.11.1
/// fixes for this tree.
fn luma_of(sheet: &Pixmap) -> Vec<f64> {
    sheet
        .pixels()
        .iter()
        .map(|pixel| {
            let pixel = pixel.demultiply();
            Rgb::new(
                f64::from(pixel.red()) / 255.0,
                f64::from(pixel.green()) / 255.0,
                f64::from(pixel.blue()) / 255.0,
            )
            .luma()
        })
        .collect()
}

/// Spearman's rank correlation between two equal-length samples.
///
/// Ties get their average rank, which matters here: an eight-bit sheet has at
/// most 256 luminance levels and a strided sample of 262,144 pixels therefore
/// has thousands of ties, and the mid-rank convention is the only one under which
/// a tie costs no correlation.
#[allow(clippy::cast_precision_loss)]
fn spearman(left: &[f64], right: &[f64]) -> f64 {
    fn ranks(values: &[f64]) -> Vec<f64> {
        let mut order: Vec<usize> = (0..values.len()).collect();
        order.sort_by(|a, b| {
            values[*a]
                .partial_cmp(&values[*b])
                .unwrap_or(core::cmp::Ordering::Equal)
        });
        let mut out = vec![0.0_f64; values.len()];
        let mut index = 0;
        while index < order.len() {
            let mut end = index + 1;
            while end < order.len()
                && (values[order[end]] - values[order[index]]).abs() <= f64::EPSILON
            {
                end += 1;
            }
            let mid = (index + end - 1) as f64 / 2.0;
            for slot in &order[index..end] {
                out[*slot] = mid;
            }
            index = end;
        }
        out
    }
    let (a, b) = (ranks(left), ranks(right));
    let n = a.len() as f64;
    let mean = (n - 1.0) / 2.0;
    let mut numerator = 0.0;
    let mut left_sq = 0.0;
    let mut right_sq = 0.0;
    for (x, y) in a.iter().zip(&b) {
        numerator += (x - mean) * (y - mean);
        left_sq += (x - mean) * (x - mean);
        right_sq += (y - mean) * (y - mean);
    }
    numerator / (left_sq.sqrt() * right_sq.sqrt()).max(1e-12)
}

// ---------------------------------------------------------------------------
// The plate's self-description
// ---------------------------------------------------------------------------

#[test]
fn the_plate_describes_itself_the_way_the_design_does() {
    let plate = Astrograph;
    assert_eq!(plate.id(), "astrograph");
    assert_eq!(plate.version(), PLATE_VERSION);
    assert_eq!(
        plate.version(),
        1,
        "§7.16 ships astrograph at PLATE_VERSION 1"
    );
    assert_eq!(plate.requires(), Tier::Code);
    assert_eq!(plate.furniture_mode(), FurnitureMode::None);
    // §7.16.7 corrects §7.16's declared `Medium` on three rounds of measurement
    // (31–39 s a sheet against a budgeted ≈ 3.7 s); §11.8.1 rule 1's row 24
    // records the falsified estimate.
    assert_eq!(plate.cost(), CostClass::Slow);
    // §7.2.4: the description says whether the plate is a map or a summary, and
    // §7.16.7's Bandwidth line calls it a map.
    assert!(
        plate.description().contains("map"),
        "{}",
        plate.description()
    );
    assert!(!plate.description().contains('\t'));
    // §6.1: a layer name is part of the plate's output definition — renaming one
    // moves every pixel it touches — and the fourth of them is this PR's own
    // amendment to §7.16's three-name seed list.
    assert_eq!(
        [LAYER_WARP, LAYER_GRAIN, LAYER_JITTER, LAYER_DITHER],
        ["warp", "grain", "jitter", "dither"]
    );
    // And the id is not the prototype's, which is what makes every seeded layer
    // a different field from the prototype's (§6.1).
    assert_ne!(ID, "astrograph-proto");
}

/// §11.8.1 rule 4, in the form this plate can honestly offer: every number §7.16
/// states in prose is the number the code computes with.
///
/// The design's figures for this plate are a specification and a decision record
/// rather than a tally, so this is a transcription check — and the failure it
/// prevents is the one §11.8.1 rule 1's row 27 is about: a number that exists in
/// two places and is measured in one.
///
/// Mutation: any one of these moved fails on its own line —
/// [`tone::BRIGHT_EXPONENT`] 5.00 → 2.40 fails with `assertion `left == right`
/// failed left: 4612586738352862003 right: 4617315517961601024` (`E1`), which is
/// what a bit-pattern comparison prints, and it moves every pixel of every golden.
/// **This comment used to read `left: 4612811918334230528, right:
/// 4617315517961601024`, and that left-hand side is `0x4004000000000000` — 2.5, not
/// 2.40, and a number no run has printed.** It was
/// written for a mutation that had no harness row, so nothing could compare it with
/// anything; `E1` is that row, and the digits above are its own. The review's
/// blocker 38, first of three, quoted here from
/// `33c-mutate-full-r3.log`. **[`DISC_RADIUS`] is the one exception and
/// it is worth stating:** 0.75 → 0.7071 never reaches this assertion, because the
/// compile-time assertion beside that constant refuses the edit first
/// (`error[E0080]: evaluation panicked: the crop draws §7.16.3's boundary fold`),
/// and 0.75 → 0.80 is caught by
/// `the_crop_costs_the_share_of_the_functions_the_design_states` before it would be
/// caught here. This comment used to quote `left: 0.7071, right: 0.75` from that
/// non-compiling edit — a message this assertion cannot print, since it compares bit
/// patterns — which is the review's blocker 2.
#[test]
fn every_number_the_design_states_is_the_number_the_code_uses() {
    // §7.16.1: "the weighted offset axis → the Hilbert fold at order 12". The
    // side is not a constant beside the order — the shared composer derives it —
    // so the second half is read off the projection this plate builds.
    assert_eq!(FOLD_ORDER, 12);
    assert_eq!(
        sky::Projection::new(FOLD_ORDER, Noise::from_u64(0), WARP).side(),
        4_096
    );
    // §7.8's two weights, which this plate declares and inherits.
    assert_eq!(WEIGHT_CODE.to_bits(), 1.0_f64.to_bits());
    assert_eq!(WEIGHT_OTHER.to_bits(), 0.34_f64.to_bits());
    // §7.8's flow ladder, inherited unchanged (§7.16.1: "do not redesign the
    // flow").
    assert_eq!(WARP.displacement.to_bits(), 0.06_f64.to_bits());
    assert_eq!(WARP.frequency.to_bits(), 2.30_f64.to_bits());
    assert_eq!(WARP.lacunarity.to_bits(), 3.0_f64.to_bits());
    assert_eq!(WARP.persistence.to_bits(), 0.62_f64.to_bits());
    assert_eq!(WARP.octaves, 4);
    assert_eq!(WARP.steps, 8);
    // §7.16.7's amendment: "0.75 of the canvas edge", and the fold at 0.955.
    assert_eq!(DISC_RADIUS.to_bits(), 0.75_f64.to_bits());
    assert_eq!(FOLD_RIM.to_bits(), 0.955_f64.to_bits());
    // §7.16.2's brightness statistic: `log2(1+instr) + 0.55·log2(1+callers)`.
    assert_eq!(marks::CALLERS_WEIGHT.to_bits(), 0.55_f64.to_bits());
    // §7.16.3's amendment: "eight stir times 0.10 apart", reached at 4.5.
    assert_eq!(volume::LAYERS, 8);
    assert_eq!(volume::LAYER_STEP.to_bits(), 0.10_f64.to_bits());
    assert_eq!(volume::FRONT_DEPTH.to_bits(), 4.5_f64.to_bits());
    assert_eq!(volume::TRANSPORT_STEP, 2);
    assert_eq!(volume::MARK_ADVECTION, 1);
    // §7.16.5's two authored colours, at §7.16.5's own numbers.
    assert_eq!(
        emission::Palette::SHIPPED.low.chroma.to_bits(),
        0.132_f64.to_bits()
    );
    assert_eq!(
        emission::Palette::SHIPPED.high.chroma.to_bits(),
        0.045_f64.to_bits()
    );
    assert_eq!(
        emission::Palette::SHIPPED.low.hue.to_bits(),
        34.0_f64.to_bits()
    );
    assert_eq!(
        emission::Palette::SHIPPED.high.hue.to_bits(),
        172.0_f64.to_bits()
    );
    assert_eq!(
        emission::Palette::SHIPPED.low.lightness.to_bits(),
        emission::Palette::SHIPPED.high.lightness.to_bits(),
        "§7.16.5: lightness is not varied along the ramp, because the LUT is \
         normalised to unit luminance and a varied lightness would be inert"
    );
    assert_eq!(emission::RAMP_LIGHTNESS.to_bits(), 0.62_f64.to_bits());
    assert_eq!(emission::HUE_LUT_LEN, 512);
    // §7.16.4's amendment: `BRIGHT_EXPONENT` is 5.00, and the star tint 0.55.
    assert_eq!(tone::BRIGHT_EXPONENT.to_bits(), 5.00_f64.to_bits());
    assert_eq!(compose::STAR_TINT.to_bits(), 0.55_f64.to_bits());
    // §7.16.7's round-5 amendment: the absorption's shape, not its amount.
    assert_eq!(compose::DUST_EXPONENT.to_bits(), 2.4_f64.to_bits());
    assert_eq!(compose::DUST_DEPTH.to_bits(), 7.5_f64.to_bits());
    // §7.8's tone field, at §7.8's numbers, declared here and inherited
    // (`tone`'s module docs on what "inherited" means and what it costs).
    assert_eq!(tone::TONE_BINS, 1 << 18);
    assert_eq!(tone::NEBULA_PEAK.to_bits(), 0.66_f64.to_bits());
    assert_eq!(tone::NEBULA_FLOOR.to_bits(), 0.055_f64.to_bits());
    assert_eq!(tone::NEBULA_EXPONENT.to_bits(), 1.35_f64.to_bits());
    assert_eq!(tone::VEIL_TONE.to_bits(), 0.115_f64.to_bits());
    assert_eq!(tone::CLOUD_LOW.to_bits(), 0.062_f64.to_bits());
    assert_eq!(tone::CLOUD_HIGH.to_bits(), 0.275_f64.to_bits());
    assert_eq!(tone::STUB_TONE.to_bits(), 0.03_f64.to_bits());
    assert_eq!(tone::PAD_TONE.to_bits(), 0.012_f64.to_bits());
    assert_eq!(tone::PACKING_LOOSE_LEN.to_bits(), 6.0_f64.to_bits());
    assert_eq!(tone::PACKING_TIGHT_LEN.to_bits(), 2.4_f64.to_bits());
    // §7.16.4's entry accent: eight rays. Composition rather than a datum, so it is
    // pinned here rather than measured on the picture — the review found `0..3` in
    // place of `0..8` invisible to all 23 tests (its note 24).
    assert_eq!(compose::ENTRY_RAYS, 8);
    // §7.16.7's amendment and row 34: a centred **half-quantum** dither on the
    // entropy read, which `the_hue_dither_breaks_a_plateau_in_the_entropy_curve`
    // measures and which was unpinned until the review asked (its finding 8).
    assert_eq!(tone::HUE_DITHER_QUANTA.to_bits(), 0.5_f64.to_bits());
    // §7.16.7's amendment to §12.3's "256 spikes": a gauged handful.
    assert_eq!(marks::SPIKED_FRACTION.to_bits(), 0.004_f64.to_bits());
    assert_eq!(marks::SPIKED_MIN, 6);
    assert_eq!(marks::SPIKED_MAX, 64);
}

/// **The weights this plate declares are the weights the shared axis uses**,
/// measured on the axis rather than read off the constants.
///
/// **Named for the plate rather than for "this plate", and the reason is a
/// citation rather than a preference.** The orrery's own seam test is
/// `the_weights_this_plate_declares_are_the_weights_the_shared_axis_uses`, and
/// with two plates sharing that name a doc comment citing it names two tests and
/// `scripts/lint-wall.sh`'s citation check cannot tell which — it resolves a name
/// against the tree's identifiers and both exist. PR 33c's mutation harness is
/// what noticed: it refuses to run a mutation whose test name resolves to more
/// than one test, which is the substring family's own defect one level up.
///
/// The seam has two halves and only this one is about the plate:
/// [`every_number_the_design_states_is_the_number_the_code_uses`] pins the two
/// numbers against §7.8's literals, and what that leaves unpinned is whether
/// [`Sky::build`] *passes* them. A build that handed
/// [`sky::Axis`](crate::field::sky::Axis) any other pair would leave both the
/// constants and the foundation's own
/// `the_axis_weights_a_code_byte_by_exactly_the_ratio_it_is_given` green, which
/// is the nearly-vacuous shape §11.8.1 rule 1 is about.
///
/// Mutation: swapping [`WEIGHTS`]' two fields fails with `0.3400, wanted 2.9412`
/// (`B1`); passing `sky::Weights { code: 1.0, other: 1.0 }` from [`Sky::build`]
/// fails at the *second* assertion, the one that recomputes the share from the axis,
/// with `assertion `left == right` failed left: 3958 right: 6584` (`E2`) — an even
/// pair weights a code byte the same as any other, so the plate's reported share and
/// the share §7.8's weights earn part company. **For that second mutation this
/// comment used to read `1.0000, wanted 2.9412`**, which is the first assertion's
/// shape, from before this test grew the recomputation: the citation survived the
/// rewrite that invalidated it, which is blocker 1's shape and blocker 38's subject.
/// `E2` is the row that says what it prints.
#[test]
fn the_weights_the_astrograph_declares_are_the_weights_the_shared_axis_uses() {
    let halves = [
        ClassRun {
            len: 1_024,
            class: ByteClass::Code,
        },
        ClassRun {
            len: 1_024,
            class: ByteClass::Relocation,
        },
    ];
    let built = sky::Axis::build(&halves, 2_048, WEIGHTS);
    let ratio = (built.at(1_024) - built.at(0)) / (built.at(2_048) - built.at(1_024));
    assert!(
        (ratio - WEIGHT_CODE / WEIGHT_OTHER).abs() < 1e-9,
        "{ratio:.4}, wanted {:.4}",
        WEIGHT_CODE / WEIGHT_OTHER
    );
    // And the plate's own render path reports the same code share the shared axis
    // computes, which is what the cross-plate test compares against the orrery's.
    let stats = stats();
    let direct = sky::Axis::build(
        &sample()
            .bytes
            .class_map
            .runs()
            .expect("the class map decodes"),
        sample().input.file_size,
        WEIGHTS,
    );
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let wanted = (direct.code_share() * 10_000.0).round() as u32;
    assert_eq!(stats.code_share_bp, wanted);
}

// ---------------------------------------------------------------------------
// The crop: §7.2.4's bandwidth cost, in this plate's own units
// ---------------------------------------------------------------------------

/// **The crop keeps §7.16.3's boundary fold out of the picture, at every size.**
///
/// §7.16.3 forbids drawing the fold — "drawing the fold would be drawing the
/// projection rather than the binary" — and §7.16.7's amendment picks 0.75 as the
/// smallest crop that both fills the frame and keeps the outer 4.5% off it
/// (`0.5·√2 / 0.955 = 0.7405`). The compile-time assertion beside [`DISC_RADIUS`]
/// states that arithmetic; this **measures** the realised corner radius at four
/// canvases, which is the half a `const` cannot do.
///
/// **Measured through the plate's own frame → disc expression**, which is the
/// repair the review's blocker 2 asked for. The first version recomputed the corner
/// from `DISC_RADIUS` and compared it against `FOLD_RIM` — two constants checked
/// against each other, with no plate code in the loop — and the only mutation that
/// could falsify it, `DISC_RADIUS` 0.75 → 0.7071, **does not compile**: the
/// compile-time assertion beside that constant is the same inequality without the
/// half-pixel inset, so it is strictly stronger and panics in const evaluation first
/// (`error[E0080]: evaluation panicked: the crop draws §7.16.3's boundary fold`). A
/// citation quoting an assertion failure from a build that never ran is §11.8.2's
/// second scraping family arriving through a doc comment, which is exactly where the
/// harness cannot see it.
///
/// So this drives [`volume::disc_at`] — the expression `Volume::build` maps every
/// transport sample through — at the four extreme pixels of four canvases. The third
/// assertion is also gone: `corner > 0.5 / DISC_RADIUS` was "a square's corner is
/// farther from its centre than its edge midpoint", true of every canvas and every
/// crop (the review's note 27).
///
/// Mutation: `disc_at` dividing by `disc * edge * 0.9` — a 10% error in the frame's
/// own scale, which compiles — fails with `at 512² the frame's corner sits at 1.0455
/// of the disc radius, past the fold at 0.955` (`C9`). *(This comment said 1.0476, which is
/// `0.5·√2/(0.75·0.9)` worked out by hand — the corner **pixel centre** is half a
/// pixel inside the frame, so the measured ratio is 1.0455. A predicted number in a
/// citation, in the citation written to repair a predicted citation: the review's
/// blocker 2 one turn later, found by checking every number the clean run printed
/// against the comment that quotes it.)*
#[test]
fn the_crop_keeps_the_boundary_fold_out_of_the_frame() {
    for size in [512_u32, 1_024, 2_048, 8_192] {
        let edge = f64::from(size);
        // The four extreme pixel centres of the frame, through the plate's own map.
        let mut corner = 0.0_f64;
        for (x, y) in [
            (0.5, 0.5),
            (edge - 0.5, 0.5),
            (0.5, edge - 0.5),
            (edge - 0.5, edge - 0.5),
        ] {
            let (px, py) = volume::disc_at(x, y, size, DISC_RADIUS);
            corner = corner.max((px * px + py * py).sqrt());
        }
        assert!(
            corner < FOLD_RIM,
            "at {size}² the frame's corner sits at {corner:.4} of the disc radius, \
             past the fold at {FOLD_RIM}"
        );
        assert!(
            corner < 1.0,
            "at {size}² the frame leaves the disc, so the sheet has a rim in it"
        );
        // Full bleed as a property rather than as a tautology: the frame's furthest
        // point is most of the way to the rim, so the disc is the picture and not an
        // object inside it.
        assert!(
            corner > 0.7,
            "at {size}² the frame's corner is only {corner:.4} of the way to the \
             rim, so the disc is drawn far larger than the frame and the crop has \
             stopped being a crop"
        );
        // **The map's offset, which a maximum over four corners cannot see.** The
        // three assertions above reduce the frame with `max`, so an error that
        // preserves the largest radius is invisible to them: the review shifted
        // `disc_at`'s centre half a pixel (its finding 43), which moves every pixel
        // of every sheet, took the corner ratio from 0.9409 to 0.9428 — still under
        // `FOLD_RIM` — and left all 26 tests green. The frame's centre is the disc's
        // centre; that is what the name `disc_at` claims, and it costs one line.
        // Mutation: `centre = 0.5·size` → `0.5·size − 0.5` fails here with `at 512²
        // the frame's centre maps to (0.001302, 0.001302) rather than to the disc's
        // centre, so the frame→disc map carries an offset that the corner radius
        // cannot see` (`E7`) — 0.5 px of a 512 px frame scaled by the disc radius,
        // which is the whole displacement and is what a maximum could not report.
        let (mid_x, mid_y) = volume::disc_at(edge / 2.0, edge / 2.0, size, DISC_RADIUS);
        assert!(
            mid_x.abs() < 1e-12 && mid_y.abs() < 1e-12,
            "at {size}² the frame's centre maps to ({mid_x:.6}, {mid_y:.6}) rather \
             than to the disc's centre, so the frame→disc map carries an offset that \
             the corner radius cannot see"
        );
    }
}

/// **What the crop costs, in functions**, which is the unit §7.2.4 requires.
///
/// §7.2.4 requires the cost stated in the plate's own units, and §7.16.7's
/// amendment states this plate's as an area and a population: the frame retains
/// `4·(0.5/0.75)²/π` = **56.6%** of the disc, and the marks outside it are not
/// drawn. Three things are checked, and the middle one is the one that connects
/// the two units:
///
/// 1. **the area**, from the geometry rather than from the sentence;
/// 2. **the map**, over a uniform sweep of the axis: stages 2–4 are
///    area-preserving end to end, so an axis-uniform sample is a disc-uniform
///    sample (§7.16.2 says so and this measures it), and a disc-uniform sample
///    lands in frame at exactly the frame's area share. That is the sense in
///    which "two fifths of the sky is off the frame" is a fact about the *plate*
///    rather than about a subject;
/// 3. **this subject's own share**, which is reported per render in
///    `SkyStats::stars_in_frame_bp` so that no reader has to trust a comment.
///
/// **Why (3) is not a band, and this is a correction to the first version of this
/// test.** The four dogfooding subjects keep 57.1% / 57.4% / 73.4% / 64.1% of
/// their stars, and this fixture's 48 functions — all inside one 1,152-byte
/// stretch of `.text`, hence one small patch of sky — keep 41.7%. A band drawn
/// round the dogfooding numbers rejected the fixture for being what it is: a
/// population of 48 marks in one place, which is a *smaller* sample than the
/// statistic needs and not a defect in the crop. So the population claim is made
/// where it is a property of the map (2), and the subject's own figure is asserted
/// only to be a real share — the crop costs it something and does not cost it
/// everything. §11.8.1 rule 1's own instruction is to name the population behind a
/// range, and the honest answer here was that the range had the wrong population
/// under it.
///
/// Mutation, on claim 1: `DISC_RADIUS` 0.75 → 0.80 fails with `the frame retains
/// 0.4974 of the disc's area, not §7.16.7's 0.566` (`B2`). **Mutation, on claim 3** — the one
/// the review's finding 7 says was unbound: reporting the share over a half-frame 20%
/// too wide (`sky.stars_in_frame(0.6 / DISC_RADIUS)`, so the published number is
/// simply wrong) fails with `the plate publishes 7083 of its stars in frame and 20 of
/// 48 are, at the half-frame the crop draws (0.6667 disc radii)` (`C6`). A crop in the
/// *other* direction cannot be
/// mutated at all — 0.7071 and below is refused by the compile-time assertion
/// beside that constant, because every crop that leaves a margin also draws
/// §7.16.3's boundary fold — which is why the sweep that chose 0.75 had a floor
/// and not a range.
#[test]
fn the_crop_costs_the_share_of_the_functions_the_design_states() {
    // 1. The area §7.16.7 states, from the geometry rather than from the sentence.
    let retained = 4.0 * (0.5 / DISC_RADIUS) * (0.5 / DISC_RADIUS) / core::f64::consts::PI;
    assert!(
        (retained - 0.566).abs() < 0.001,
        "the frame retains {retained:.4} of the disc's area, not §7.16.7's 0.566"
    );

    // 2. The map: a uniform sweep of the axis, through the placement the marks
    // actually take, lands in frame at the frame's own area share.
    let sky = Sky::build(sample()).expect("a sky");
    let half = 0.5 / DISC_RADIUS;
    let samples = 4_096;
    let mut in_frame = 0_u32;
    for step in 0..samples {
        let t = (f64::from(step) + 0.5) / f64::from(samples);
        // A jitter that varies with the sample, so the sweep is over the map and
        // not over one sub-cell offset.
        let jitter = (f64::from(step % 7) / 7.0, f64::from(step % 11) / 11.0);
        let at = sky.flow.place(volume::MARK_ADVECTION, t, jitter);
        if at.0.abs() <= half && at.1.abs() <= half {
            in_frame += 1;
        }
    }
    let share = f64::from(in_frame) / f64::from(samples);
    assert!(
        (share - retained).abs() < 0.02,
        "an axis-uniform sweep lands in frame {share:.4} of the time against the \
         frame's area share of {retained:.4}; either the crop moved or stages 2–4 \
         have stopped being area-preserving"
    );

    // 3. This subject's own figure, against the **frame the plate draws** rather
    // than against nothing. The review measured what the two degenerate bounds were
    // worth: reporting the share over a half-frame 20% too wide — so the published
    // number is simply wrong — left all 23 plate tests green (its finding 7), because
    // `< 10_000` and `> 0` exclude the two degenerate answers and nothing between
    // them. This counts the stars in frame here, from their own positions, and
    // requires the plate's report to be that count.
    let stats = stats();
    let inside = sky
        .stars
        .iter()
        .filter(|star| star.at.0.abs() <= half && star.at.1.abs() <= half)
        .count();
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let wanted = ((inside as f64 / sky.stars.len() as f64) * 10_000.0).round() as u32;
    assert_eq!(
        stats.stars_in_frame_bp,
        wanted,
        "the plate publishes {} of its stars in frame and {inside} of {} are, at the \
         half-frame the crop draws ({half:.4} disc radii)",
        stats.stars_in_frame_bp,
        sky.stars.len()
    );
    assert!(
        (1..10_000).contains(&stats.stars_in_frame_bp),
        "the crop costs this subject nothing or everything: {}",
        stats.stars_in_frame_bp
    );
}

// ---------------------------------------------------------------------------
// §7.16.4, mark by mark
// ---------------------------------------------------------------------------

/// **A star is a function with file-backed bytes, and a thunk point is a
/// thunk** — §7.16.4's star and thunk rows, as populations.
///
/// The thunk row's claim is the sharp one: "assert the population equals
/// `code.thunks`", and the reason it is worth asserting is that a thunk is *not*
/// a function and a plate that placed one per import, or one per PLT slot it
/// found itself, would draw a plausible sky that means something else.
///
/// Mutation: placing a star per function *without* the file-backed test — falling
/// back to offset 0 when the address map has no answer — fails on the second half
/// of this test, at the subject whose functions sit past every section, with
/// `48 stars for functions no section can place` (`B3`). That second subject is the whole
/// reason the first assertion is not vacuous: on the fixture every function is
/// backed, so the same mutation leaves the first count green.
#[test]
fn every_star_is_a_function_with_file_backed_bytes() {
    let features = sample();
    let map = crate::address::AddressMap::from_sections(&features.container.sections);
    let backed = features
        .code
        .functions
        .iter()
        .filter(|function| {
            map.file_off(function.entry_va).is_some()
                || function.ranges.iter().any(|(start, length)| {
                    let mut scratch = Vec::new();
                    map.map_range(*start, *length, &mut scratch);
                    !scratch.is_empty()
                })
        })
        .count();
    let stats = stats();
    assert_eq!(
        stats.stars, backed,
        "{} stars for {backed} functions with file-backed bytes",
        stats.stars
    );
    let thunks = features
        .code
        .thunks
        .iter()
        .filter(|thunk| map.file_off(thunk.va).is_some())
        .count();
    assert_eq!(
        stats.thunks, thunks,
        "{} thunk points for {thunks} thunks",
        stats.thunks
    );
    assert!(
        stats.stars > 0 && stats.thunks > 0,
        "a sky with nothing in it"
    );

    // **The case that makes the filter load-bearing.** On the fixture above every
    // function *is* file-backed, so a render that ignored the address map would
    // draw the same 48 stars and the assertion above would pass. Here the entry
    // VAs sit past every section and the functions carry no ranges, so none of
    // them has a file offset and the honest star count is zero.
    let unplaceable = features_for(Subject {
        ranges: false,
        code_va: 0x9_0000,
        ..Subject::default()
    });
    let thin = describe(&unplaceable).expect("describes");
    assert_eq!(
        thin.stars, 0,
        "{} stars for functions no section can place",
        thin.stars
    );
    // …and the plate still draws a sheet, because a sky with no stars in it is a
    // legitimate answer to a sidecar like that (§9.6, §7.2.3 tier 3).
    let sheet = Astrograph
        .render(&unplaceable, &opts(512))
        .expect("a starless sky renders")
        .pixmap;
    assert_eq!(sheet.width(), 512);
}

/// **Luminance is strictly monotone in §7.8's brightness statistic** — the star
/// row's first claim, and the one the seven-rank ladder cannot make.
///
/// Two halves, because a rank and a light are two maps: the rank is
/// non-decreasing in the statistic and *strictly* increasing wherever the
/// statistic differs, and the core light is strictly increasing in the rank. The
/// wrong inference the row guards against — that a bright star is a *large*
/// function — is not a thing a test can prevent, but it is a thing the
/// composition of these two maps makes checkable: brightness is the statistic and
/// the statistic weights instruction count *and* callers.
///
/// Mutation: ranking on `(statistic desc)` fails with `star 0 is brighter than star
/// 1 at a lower statistic` (`E5`) — the first pair the sweep reaches, because a
/// reversed rank puts the whole order the wrong way round rather than one pair of it.
/// **This citation used to read `star 47 is brighter than star 46`, which no run has
/// printed**: two-digit counts sit below the checker's measurement threshold, so it
/// could not see them (the review's finding 50, and this is that hole holding a live
/// misquote at `386ecdd`). Taking the level from a min–max stretch of the
/// statistic leaves this test green and is caught by
/// [`the_brightness_gauge_adapts_to_the_subject`], which is the sparse-subject
/// half of the same claim and the reason §7.2.3 records rank-based sizing as its
/// own answer.
#[test]
fn luminance_is_strictly_monotone_in_the_brightness_statistic() {
    let sky = Sky::build(sample()).expect("a sky");
    let mut ordered: Vec<&marks::Star> = sky.stars.iter().collect();
    ordered.sort_by(|a, b| {
        a.statistic
            .partial_cmp(&b.statistic)
            .unwrap_or(core::cmp::Ordering::Equal)
            .then_with(|| a.function.cmp(&b.function))
    });
    for pair in ordered.windows(2) {
        let (lower, higher) = (pair[0], pair[1]);
        assert!(
            higher.level >= lower.level,
            "star {} is brighter than star {} at a lower statistic",
            lower.function,
            higher.function
        );
        if higher.statistic > lower.statistic {
            assert!(
                higher.level > lower.level,
                "stars {} and {} share a level at different statistics",
                lower.function,
                higher.function
            );
        }
        assert!(
            compose::core_light(higher.level) >= compose::core_light(lower.level),
            "the core light is not monotone in the level"
        );
    }
    // The statistic is the orrery's, weighted the design's way: a function called
    // nine times outranks one with the same instruction count called once.
    assert!(marks::brightness(100, 9) > marks::brightness(100, 1));
    assert!(marks::brightness(200, 0) > marks::brightness(100, 0));
}

/// **The mean on-screen star separation is a function of the population**, which is
/// what §7.2.3 tier 1 means by a gauge.
///
/// `Sky::spacing` is `2/√N` and §7.16.7 makes it this plate's whole answer to the
/// sparse-subject rule. Measured by the review: replacing its body with the constant
/// `0.05` — no longer a function of the population at all — left all 23 plate tests
/// green (its finding 11), because
/// `the_glow_and_the_vanes_are_functions_of_the_stars_own_level` derives its own
/// `spacing_px` from `spacing()`, so both sides of every comparison moved together.
///
/// So this asserts the **relation** rather than any value: a hundred times the
/// population is a tenth of the spacing, which is what `N^(−1/2)` says and what a
/// constant cannot satisfy.
///
/// Mutation: `spacing()` → the constant 0.05 fails with `a 100× population changed
/// the gauge by 1.000×, wanted 10.000×` (`C5`); `2/√N` → `2/N` fails with `100.000×`.
#[test]
fn the_star_separation_gauge_is_a_function_of_the_population() {
    let thin = Sky::build(sample()).expect("a sky");
    let mut dense_features = raw_features(Subject {
        functions: 100 * thin.stars.len(),
        ..Subject::default()
    });
    // A .text section wide enough to place them all, so the population is the
    // variable and the address map is not.
    dense_features.container.sections[0].vsize = 4 << 20;
    dense_features.container.sections[0].file_size = 4 << 20;
    dense_features.input.file_size = 8 << 20;
    let dense = Sky::build(&dense_features).expect("a dense sky");
    assert_eq!(
        dense.stars.len(),
        100 * thin.stars.len(),
        "the dense subject placed {} stars for {} functions",
        dense.stars.len(),
        100 * thin.stars.len()
    );
    let ratio = thin.spacing() / dense.spacing();
    assert!(
        (ratio - 10.0).abs() < 0.01,
        "a 100× population changed the gauge by {ratio:.3}×, wanted 10.000× — \
         §7.2.3 tier 1's `N^(−1/2)` in the plane"
    );
}

/// **The gauge adapts to the subject**, which is what a rank buys over a stretch
/// (§7.2.3 tier 1, §7.16.7).
///
/// On a subject whose functions are all much of a size the statistic spans a
/// factor of three, and a min–max stretch would put the median star near the top
/// of the range and the whole sky at one brightness. A rank cannot: its median is
/// 0.5 by construction, on every subject.
///
/// Mutation: replacing the rank with `(statistic − min) / (max − min)` fails at the
/// first spread with `at a statistic spread of 1 the median star sits at level
/// 1.00` (`B4`) — every star at the top of the range, which is the flat sky §7.2.3 tier 1
/// is about.
#[test]
fn the_brightness_gauge_adapts_to_the_subject() {
    for spread in [1_u32, 9, 400] {
        let mut features = raw_features(Subject::default());
        for (index, function) in features.code.functions.iter_mut().enumerate() {
            #[allow(clippy::cast_possible_truncation)]
            let index = index as u32;
            function.instr_count = 4 + index % spread.max(1);
            function.callers_in = 0;
        }
        features.finalize();
        let sky = Sky::build(&features).expect("a sky");
        let mut levels: Vec<f64> = sky.stars.iter().map(|star| star.level).collect();
        levels.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
        let median = levels[levels.len() / 2];
        assert!(
            (0.35..=0.65).contains(&median),
            "at a statistic spread of {spread} the median star sits at level {median:.2}"
        );
    }
}

/// **The glow and the vanes are functions of the star's own level and of nothing
/// else** — §7.16.4's glow row, in the form that row asks for.
///
/// "The halo radius is a function of luminance alone, so it cannot smuggle in a
/// second variable" is a claim about an *arity*, and the cheapest proof of an
/// arity is a function with one argument: [`compose::halo_px`] takes the level,
/// the subject's own gauge and the canvas scale, and the vane reach is the halo
/// radius times a constant. So two stars at one level get one halo whatever else
/// differs about them.
///
/// The ladders are also monotone and bounded, which is the other half: a halo's
/// area grows as the square of its radius, so a radius linear in a rank floods the
/// sheet — [`compose::HALO_EXPONENT`] is why it does not.
///
/// Mutation: dropping the clamp fails with `a halo of 9.3 px at 512², over the
/// legibility ceiling of 6.5` (`B5`) — the *ceiling* rather than the floor, on this
/// subject, because a 48-star sky has a wide mean separation and the gauge scales
/// with it. The floor is what binds on a dense subject, and both halves of the
/// clamp are §7.2.3 tier 1's requirement. A halo made a function of the star's
/// `depth` as well would fail the equal-level assertion above, and that mutation is
/// not run: `halo_px` takes three arguments and none of them is a depth, so there is
/// no edit that adds one without writing a different function.
#[test]
fn the_glow_and_the_vanes_are_functions_of_the_stars_own_level() {
    let sky = Sky::build(sample()).expect("a sky");
    let spacing_px = sky.spacing() * DISC_RADIUS * 512.0;
    let scale = 512.0 / f64::from(REFERENCE_SIZE);
    // The ladder's two ends, at the levels the population actually spans. (The
    // assertion that used to open this loop compared `halo_px(l, s, c)` with itself —
    // no implementation can fail it, and the arity it stood in for is proved by the
    // signature: the review's note 20. What replaced it is
    // `the_star_separation_gauge_is_a_function_of_the_population`, which asserts the
    // relation the gauge is.)
    for level in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let first = compose::halo_px(level, spacing_px, scale);
        assert!(
            first >= compose::HALO_MIN_PX * scale - 1e-12,
            "a halo of {first:.1} px at 512², under the legibility floor"
        );
        assert!(
            first <= compose::HALO_MAX_PX * scale + 1e-12,
            "a halo of {first:.1} px at 512², over the legibility ceiling of {:.1}",
            compose::HALO_MAX_PX * scale
        );
    }
    // Monotone in the level, and in nothing else.
    let mut previous = 0.0;
    for step in 0..=32 {
        let level = f64::from(step) / 32.0;
        let radius = compose::halo_px(level, spacing_px, scale);
        assert!(radius >= previous, "the halo is not monotone in the level");
        previous = radius;
    }
    // The vaned population is the subject gauge's, not a fixed 256 (§7.16.7).
    assert_eq!(marks::spiked(sky.stars.len()), stats().vaned);
    assert!(
        stats().vaned <= marks::SPIKED_MAX,
        "{} vaned stars",
        stats().vaned
    );
}

/// **A tinted star and a white star of the same rank have bit-identical
/// luminance** — §7.16.4's amended star row, and the sharpest test on this plate.
///
/// The ramp LUT is normalised to unit luminance ([`emission::HueRamp::new`]), so
/// mixing white toward any ramp entry by any amount leaves the luminance exactly
/// where it was. That is what makes the star tint free: hue on this sheet means
/// one thing everywhere including on the marks, and the tint provably cannot move
/// a magnitude.
///
/// Mutation: dropping the `1.0 / luma` normalisation from the LUT fails on the
/// ramp itself, before the mix — `ramp entry at 0.000 has luminance 0.222243` (`B6`),
/// where a normalised entry is 1.0 — so a star's magnitude would be decided by its
/// colour, which is the one thing §7.16.4's row promises cannot happen. Applying
/// the filmic shoulder **per channel** instead of to luminance fails the second
/// half, with `at light 0.1 the shoulder separates a tinted star (0.094212) from a
/// white one (0.095163)`: that is the round-3 defect the luminance-mapped shoulder
/// was built to remove, and this is the test that can see it — the stage ladder in
/// `the_finished_sheet_still_ranks_the_measured_tone` cannot, because both sides of
/// its comparison go through the same shoulder.
#[test]
fn a_tinted_star_and_a_white_star_of_one_rank_have_one_luminance() {
    let ramp = emission::HueRamp::new(emission::Palette::SHIPPED);
    let white = Rgb::new(1.0, 1.0, 1.0);
    for step in 0..=64 {
        let position = f64::from(step) / 64.0;
        let entry = ramp.at(position);
        assert!(
            (entry.luma() - 1.0).abs() < 1e-9,
            "ramp entry at {position:.3} has luminance {:.6}",
            entry.luma()
        );
        let tinted = white.mix(entry, compose::STAR_TINT);
        let ratio = tinted.luma() / white.luma();
        assert!(
            (ratio - 1.0).abs() < 1e-9,
            "a tinted star at rank {position:.2} is {ratio:.4} of the white star's luminance"
        );
        // …and through the shoulder, which is where a luminance actually becomes
        // a pixel: the curve is applied to luminance, so it cannot separate them
        // either.
        for light in [0.1, 1.0, 6.0] {
            let plain = compose::shoulder(white.scale(light)).luma();
            let coloured = compose::shoulder(tinted.scale(light)).luma();
            assert!(
                (plain - coloured).abs() < 1e-9,
                "at light {light} the shoulder separates a tinted star ({coloured:.6}) \
                 from a white one ({plain:.6})"
            );
        }
    }
    // The realised chroma is the palette's, which is what §7.16.6's join
    // condition is calibrated against: two ends and a near-neutral crossing.
    let (warm, thinnest, cool) = ramp_chroma();
    assert!(
        (warm - 0.132).abs() < 0.002,
        "the warm end realises chroma {warm:.4}"
    );
    assert!(
        (cool - 0.045).abs() < 0.002,
        "the cool end realises chroma {cool:.4}"
    );
    assert!(
        thinnest > 0.015 && thinnest < warm,
        "the ramp's thinnest point is {thinnest:.4}; §7.16.5 measures 0.024, and \
         a straight segment between two nearly opposite hues passes near neutral"
    );
}

/// **The entry accent's rays tile the circle in equal steps**, which is the
/// second half of §7.16.4's accent and the half that was spelled twice.
///
/// [`compose::ENTRY_RAYS`] is pinned as a *count* by
/// `every_number_the_design_states_is_the_number_the_code_uses`, and until this test
/// the *geometry* was a second, independent spelling of the same eight — a `/ 4.0`
/// divisor — so one could move without the other and nothing would notice: the
/// review's finding 42, measured at eight rays over 8π/3 with all 26 tests green.
/// The count and the geometry are one expression now, and this asserts the property
/// that expression is *for*, against the mathematical circle rather than against the
/// plate's own constant: equal steps, and a last step that closes.
///
/// Why it does not assert the step equals `TAU / ENTRY_RAYS`: that reads the
/// constant under test, which is the defect this plate produced one review pass ago
/// (`C4`'s bound moved with the constant it bounded). A closed circle in equal steps
/// is checkable without naming the count.
///
/// Mutation: `TAU` → `PI` in [`compose::entry_ray_angle`] fails with `the 8 rays
/// close 3.1416 radians rather than a circle's 6.2832, so they overlap each other or
/// leave a gap` (`E6`) — eight rays over half a turn, which is the finding 42 shape
/// with the divisor doubled instead of tripled and is caught by the same assertion.
#[test]
fn the_entry_accents_rays_tile_the_circle_in_equal_steps() {
    let rays = compose::ENTRY_RAYS;
    let angles: Vec<f64> = (0..rays).map(compose::entry_ray_angle).collect();
    println!(
        "the entry accent's {rays} rays, in radians: {:?}",
        angles
            .iter()
            .map(|angle| (angle * 1e4).round() / 1e4)
            .collect::<Vec<f64>>()
    );
    assert!(rays >= 4, "an accent of {rays} rays is not a star");
    let steps: Vec<f64> = angles.windows(2).map(|pair| pair[1] - pair[0]).collect();
    let widest = steps.iter().copied().fold(f64::MIN, f64::max);
    let narrowest = steps.iter().copied().fold(f64::MAX, f64::min);
    assert!(
        widest - narrowest < 1e-12,
        "the rays are spaced unevenly: steps run {narrowest:.6} to {widest:.6} radians"
    );
    // The closing step is what a divisor gets wrong: eight rays at π/4 close a
    // circle, eight rays at π/3 close 8π/3 and overlap themselves twice.
    let closed = angles.last().copied().unwrap_or(0.0) + narrowest;
    assert!(
        (closed - core::f64::consts::TAU).abs() < 1e-12,
        "the {rays} rays close {closed:.4} radians rather than a circle's 6.2832, so \
         they overlap each other or leave a gap"
    );
    // And no two rays are the same ray, which is what "tile" means.
    for (index, angle) in angles.iter().enumerate() {
        for other in &angles[index + 1..] {
            assert!(
                (angle - other).abs() > 1e-9,
                "two of the {rays} rays are drawn at the same angle {angle:.6}"
            );
        }
    }
}

/// **The entry accent is the orrery's own gate**: suppressed for `Raw` and for a
/// container that declares no entry point (§7.16.4, §7.3.7).
///
/// Mutation: dropping the `BinaryFormat::Raw` test fails with `a raw-salvage bag
/// of bytes drew an entry accent`; dropping the `entry_va != 0` test fails with
/// `a container with no entry point drew one`.
#[test]
fn the_entry_accent_is_suppressed_for_raw_and_for_a_zero_entry() {
    assert!(stats().entry, "the sample has an entry point to accent");
    let no_entry = features_for(Subject {
        entry: false,
        ..Subject::default()
    });
    assert!(
        !describe(&no_entry).expect("describes").entry,
        "a container with no entry point drew one"
    );
    let raw = features_for(Subject {
        format: BinaryFormat::Raw,
        ..Subject::default()
    });
    assert!(
        !describe(&raw).expect("describes").entry,
        "a raw-salvage bag of bytes drew an entry accent"
    );
}

/// **No pixel depends on the order the marks were drawn in** — §7.16.4's last
/// row, which is the one to keep.
///
/// Having cut extinction between different data (§7.16.3), the plate must not
/// *look* as though it has it: a dark lane that reads as a foreground object is
/// the same false claim arrived at by rendering rather than by design. The row
/// asks for a reverse-order byte-compare, and this is it — every slab's mark list
/// reversed, everything else identical.
///
/// **What it actually shows, measured rather than asserted as an equality:** the
/// two sheets agree on every pixel but the handful where reversing the *order of
/// an `f32` addition* changes its last bit and an 8-bit encode then rounds across a
/// code boundary. The assertion is "no pixel moves by more than one code, and under
/// 0.1% move at all", because floating-point addition is not associative and a test
/// that demanded bit-equality would be asserting something about `f32` that this
/// plate does not control. What it *does* control — that no mark occludes another,
/// that nothing is written over rather than added to, that the glare is computed
/// from the finished frame rather than from a draw order — is exactly what a
/// one-code bound proves.
///
/// **What it cannot see, in the same spirit as the full-bleed test's paragraph:**
/// its own control disabled. Making the `draw.reverse` branch unreachable leaves it
/// green, because it then compares a render with itself (the review's note 25). That
/// is inherent to an A/B compare — the B side is the thing under test — and the
/// cheapest guard against it is that `Draw::reverse` has exactly one reader, three
/// lines from the field it names.
///
/// Mutation: writing a star's core with `=` rather than `+=` fails with `12 of
/// 262144 pixels differ under a reversed mark order, the worst by 10 codes — a mark
/// that occludes rather than adds` (`B8`). Twelve pixels is a small number and it is the
/// right one: overwriting only matters where two marks land on one pixel, and on a
/// 48-star sky that is twelve pixels — which is exactly why the bound is one code
/// rather than a share of the frame.
#[test]
fn no_pixel_depends_on_the_order_the_marks_were_drawn_in() {
    let sky = Sky::build(sample()).expect("a sky");
    let opts = opts(512);
    let forward = compose::render(
        &sky,
        volume::Volume::build(&sky.flow, opts.size, DISC_RADIUS),
        &opts,
        Draw::SHEET,
    );
    let reversed = compose::render(
        &sky,
        volume::Volume::build(&sky.flow, opts.size, DISC_RADIUS),
        &opts,
        Draw {
            reverse: true,
            ..Draw::SHEET
        },
    );
    let mut moved = 0_u64;
    let mut worst = 0_i32;
    for (left, right) in forward.pixels().iter().zip(reversed.pixels()) {
        let (left, right) = (left.demultiply(), right.demultiply());
        let delta = [
            i32::from(left.red()) - i32::from(right.red()),
            i32::from(left.green()) - i32::from(right.green()),
            i32::from(left.blue()) - i32::from(right.blue()),
        ]
        .into_iter()
        .map(i32::abs)
        .max()
        .unwrap_or(0);
        if delta > 0 {
            moved += 1;
            worst = worst.max(delta);
        }
    }
    let total = u64::from(forward.width()) * u64::from(forward.height());
    #[allow(clippy::cast_precision_loss)]
    let share = moved as f64 / total as f64;
    assert!(
        worst <= 1,
        "{moved} of {total} pixels differ under a reversed mark order, the worst \
         by {worst} codes — a mark that occludes rather than adds"
    );
    assert!(
        share < 0.001,
        "{moved} of {total} pixels ({:.3}%) differ under a reversed mark order",
        share * 100.0
    );
}

/// **The finished sheet still ranks the measured tone**, and the figure is not 1
/// (§7.16.4's amended row, §11.8.1 rule 1's rows 20 and 22).
///
/// The claim §7.16.4 makes is a *rank correlation at a stage*, not monotonicity:
/// every step of the tone chain is monotone at a pixel, and the haze is a spatial
/// average, so no per-pixel monotonicity survives the composite.
///
/// **The reference is the depth-integrated emission's own composited light**, in
/// linear light before any encode, which is the quantity §7.16.4's row is about.
/// The first version used the integral stage's *encoded sheet* instead, which made
/// the first rung `spearman(x, x)` — 1.0 for any implementation, and quoted in this
/// comment as "the control that says the instrument is measuring what it claims",
/// which it was not (the review's note 21). So the four rungs are §7.16.4's own —
/// the integral encoded, then the haze, then the glare, then the marks, each against
/// the light — and three things are asserted:
///
/// * the first rung clears a **high** floor and is **not** 1.0: what it measures is
///   the eight-bit encode's own cost to the ordering, which §7.16.4 puts at 0.0041
///   on `kernel32` at 2048², and a 1.0 there means the reference has silently become
///   the sheet again;
/// * every later stage clears a floor;
/// * the correlation **falls** as terms are added, which is the shape §7.16.4
///   measures and the reason round 4's glare was admitted on a ratio rather than on
///   an argument.
///
/// **Measured, this fixture at 512²: 0.98696 / 0.93554 / 0.90949 / 0.90503.** The
/// floor is 0.88 rather than 0.90: two and a half points under the measurement is a
/// regression floor, five thousandths under it is a tripwire. §7.16.4's own figures
/// are 0.99588 / 0.96160 / 0.95014 / 0.92578 — the same pair of quantities on
/// `kernel32` at 2048², which is why floors are asserted and the ladder is printed.
///
/// Mutation: `GLARE_WEIGHT` 0.085 → 3.0 — a spatial term made to swamp the field —
/// fails with `+ glare ranks the emission field at 0.65999, under this plate's floor
/// of 0.88` (`C10`). Reverting the reference to the encoded integral makes the first rung
/// exactly 1.00000 and fails the `not 1.0` assertion.
///
/// **And what this ladder cannot see, measured rather than assumed:** applying the
/// shoulder **per channel** moves it from 0.90503 to 0.90500 — three
/// hundred-thousandths — so it cannot fire at any floor this test could carry. This
/// comment used to cite that mutation as a failure (the review's blocker 1) and the
/// citation was false in both versions of the test: with the sheet as the reference
/// because both sides went through the same shoulder, and with the light as the
/// reference because a rank correlation over a near-neutral field barely moves when
/// one monotone curve replaces another. The test that sees it is
/// `a_tinted_star_and_a_white_star_of_one_rank_have_one_luminance`, which compares
/// two colours at one field value algebraically instead of comparing an image with a
/// field statistically: `at light 0.1 the shoulder separates a tinted star
/// (0.094212) from a white one (0.095163)`. Two instruments, one defect, and only
/// one of them can see it.
#[test]
fn the_finished_sheet_still_ranks_the_measured_tone() {
    let sky = Sky::build(sample()).expect("a sky");
    let opts = opts(512);
    let ladder = [
        ("integral only", Draw::INTEGRAL),
        (
            "+ haze",
            Draw {
                haze: true,
                ..Draw::INTEGRAL
            },
        ),
        (
            "+ glare",
            Draw {
                haze: true,
                glare: true,
                ..Draw::INTEGRAL
            },
        ),
        ("+ marks (shipped)", Draw::SHEET),
    ];
    // The reference: the depth-integrated emission's own light, in linear light,
    // before the encode — §7.16.4's own first column, and the quantity its row is a
    // claim about.
    let (light, _) = compose::compose(
        &sky,
        volume::Volume::build(&sky.flow, opts.size, DISC_RADIUS),
        &opts,
        Draw::INTEGRAL,
    );
    let emission: Vec<f64> = (0..light[0].len())
        .map(|slot| {
            Rgb::new(
                f64::from(light[0][slot]),
                f64::from(light[1][slot]),
                f64::from(light[2][slot]),
            )
            .luma()
        })
        .collect();
    let mut measured: Vec<(&str, f64)> = Vec::new();
    for (name, draw) in ladder {
        let sheet = compose::render(
            &sky,
            volume::Volume::build(&sky.flow, opts.size, DISC_RADIUS),
            &opts,
            draw,
        );
        measured.push((name, spearman(&emission, &luma_of(&sheet))));
    }
    println!("§7.16.4's ladder, this fixture at 512²:");
    for (name, rho) in &measured {
        println!("    {name:<20} rho = {rho:.5}");
    }
    // The first rung is the encode's own cost and nothing else, so it is high — and
    // it is **not** one: a 1.0 here means the reference has become the sheet.
    assert!(
        measured[0].1 > 0.97,
        "the encoded integral ranks the emission field at {:.5}, under the floor of \
         0.97 — §7.16.4 puts the encode's own cost at 0.0041",
        measured[0].1
    );
    assert!(
        measured[0].1 < 1.0 - 1e-9,
        "the encoded integral ranks the emission field at exactly {:.5}, so this \
         ladder is comparing the sheet with itself rather than with the light (the \
         review's note 21)",
        measured[0].1
    );
    for (name, rho) in &measured[1..] {
        assert!(
            *rho > 0.88,
            "{name} ranks the emission field at {rho:.5}, under this plate's floor \
             of 0.88 — measured at 0.93554 / 0.90949 / 0.90503 on this fixture, and \
             §7.16.4's own figures are 0.96160 / 0.95014 / 0.92578 on `kernel32` at \
             2048²"
        );
    }
    for pair in measured.windows(2) {
        assert!(
            pair[1].1 <= pair[0].1 + 1e-9,
            "{} ranks the emission field higher ({:.5}) than {} does ({:.5}); \
             every spatial term costs the ordering and none can buy it back",
            pair[1].0,
            pair[1].1,
            pair[0].0,
            pair[0].1
        );
    }
    // **And the four rungs have to be four.** Nothing above says they differ, so a
    // `Draw` flag that is read nowhere collapses two of them and the test still
    // passes: the review made `Draw::haze` inert (its finding 44), which hazes the
    // reference *and* rung 1, makes rungs 1 and 2 the same render, and satisfies
    // both the floors and the non-increasing check. Every term here is a blur or a
    // splat over a field that is not constant, so each one has to cost the ordering
    // something a five-decimal print can see. Mutation: `if draw.field && draw.haze`
    // → `if draw.field` fails here with `integral only and + haze rank the emission
    // field the same to five decimals (0.99110 and 0.99110), so one of those two
    // draws is not drawing its own term` (`E8`) — and the figure the collapsed pair
    // agrees on is *not* rung 1's shipped 0.98696, because hazing the reference
    // changes the reference too, which is why this had to be an equality between
    // rungs rather than a floor under one.
    for pair in measured.windows(2) {
        assert!(
            pair[0].1 - pair[1].1 > 1e-5,
            "{} and {} rank the emission field the same to five decimals ({:.5} and \
             {:.5}), so one of those two draws is not drawing its own term",
            pair[0].0,
            pair[1].0,
            pair[0].1,
            pair[1].1
        );
    }
}

// ---------------------------------------------------------------------------
// The projection, the stack, and what the plate does with them
// ---------------------------------------------------------------------------

/// **The marks are placed at the warp's own single unit, and the medium is not.**
///
/// This is the one place the plate departs from §7.8's "every mark passes through
/// all four stages": the stars are where the addresses are and the gas has moved,
/// so [`volume::MARK_ADVECTION`] is 1 while the front slab is at
/// [`volume::FRONT_DEPTH`] = 4.5 units. Declared in [`volume`]'s docs and
/// measured here, because a departure nobody checks is a departure that drifts.
///
/// Mutation: advecting the marks to the medium's own front depth
/// ([`volume::MARK_ADVECTION`] 1 → 5) fails with `a star at t=0.0236 is 0.0000 from
/// the medium's own front slab` (`B10`), which is the plate drawing its stars in the gas's
/// coordinates rather than in the file's.
#[test]
fn the_marks_are_placed_at_the_warps_own_single_unit() {
    let sky = Sky::build(sample()).expect("a sky");
    let flow = sky.flow;
    for star in sky.stars.iter().take(8) {
        // The star sits exactly where one unit of the plate's own warp puts its
        // own axis position — the same expression `field::sky::Projection::place`
        // evaluates, from the shared composer.
        let jitter_free = flow.place(volume::MARK_ADVECTION, star.depth, (0.5, 0.5));
        let unwarped = flow.projection().place_unwarped(star.depth, (0.5, 0.5));
        let moved = {
            let (dx, dy) = (jitter_free.0 - unwarped.0, jitter_free.1 - unwarped.1);
            (dx * dx + dy * dy).sqrt()
        };
        assert!(
            moved > 1e-9,
            "the warp does not move the placement at t={:.4}",
            star.depth
        );
        // …and the medium at the front of the stack is somewhere else entirely.
        let front = flow.place(5, star.depth, (0.5, 0.5));
        let (dx, dy) = (front.0 - jitter_free.0, front.1 - jitter_free.1);
        let apart = (dx * dx + dy * dy).sqrt();
        assert!(
            apart > 1e-6,
            "a star at t={:.4} is {apart:.4} from the medium's own front slab",
            star.depth
        );
    }
    assert_eq!(volume::MARK_ADVECTION, 1);
}

/// **The stack is eight layers of one field at eight stir times**, front to back,
/// and the depths are the ones [`volume::LAYER_STEP`] declares.
///
/// §7.16.3's limit is *one field at several depths, never two fields at one*, and
/// what a test can check of that is the construction: the depths are strictly
/// increasing, the first is [`volume::FRONT_DEPTH`], consecutive layers differ by
/// exactly the layer step, and every layer's transport is a different map from
/// every other's (a stack of eight copies of one plane would integrate to the
/// same picture eight times and read as one slab).
///
/// Mutation: marching the approach hops *per layer* rather than once fails inside
/// [`volume::Volume::build`]'s own §9.6 assertion, before this test sees it — `the
/// depth stack does not march forward: [4.5, 9.0, 13.5, 18.0, 22.5, 27.0, 31.5,
/// 36.0]` (`B11`) — which is the invariant doing its job at the cheapest point.
/// Reusing layer 0's plane for every layer fails here, with `layers 3 and 4
/// transport one point to the same place` (`B12`).
#[test]
fn the_stack_is_eight_stir_times_of_one_field() {
    let sky = Sky::build(sample()).expect("a sky");
    let volume = volume::Volume::build(&sky.flow, 512, DISC_RADIUS);
    assert_eq!(volume.layers(), volume::LAYERS);
    let depths = volume.depths();
    assert!(
        (depths[0] - volume::FRONT_DEPTH).abs() < 1e-9,
        "the front slab is at {:.4}, not {}",
        depths[0],
        volume::FRONT_DEPTH
    );
    for layer in 1..depths.len() {
        let step = depths[layer] - depths[layer - 1];
        assert!(
            (step - volume::LAYER_STEP).abs() < 1e-9,
            "layers {} and {layer} are {step:.4} apart, not {:.4}",
            layer - 1,
            volume::LAYER_STEP
        );
    }
    // Every layer transports a probe point somewhere else: eight slabs, eight
    // maps.
    let probes = [(120.0, 200.0), (256.0, 256.0), (400.0, 90.0)];
    for (x, y) in probes {
        let mut seen: Vec<(f64, f64)> = Vec::new();
        for layer in 0..volume.layers() {
            let at = volume.source(layer, x, y);
            for (other, previous) in seen.iter().enumerate() {
                let (dx, dy) = (at.0 - previous.0, at.1 - previous.1);
                let apart = (dx * dx + dy * dy).sqrt();
                assert!(
                    apart > 1e-12,
                    "layers {other} and {layer} transport one point to the same place"
                );
            }
            seen.push(at);
        }
    }
}

/// **The inverse fold is the fold's inverse**, to within the lattice cell the
/// fold quantises to.
///
/// [`volume::Flow::axis_at`] is this plate's own machinery — `field::sky` is the
/// forward map only — and its hazard is the one §7.16.1's headline finding names:
/// a second spelling of the lattice side. It reads `side()` and `order()` off the
/// shared composer, so the round trip is exact to the cell, and this measures it
/// over the whole axis rather than at the three points a render happens to visit.
///
/// Mutation: spelling the side as `1 << FOLD_ORDER` inside `axis_at` leaves this
/// green at order 12 and fails at order 17 — which is precisely why the constant
/// is not spelled there at all, and why the guard that matters is
/// `the_lattice_is_the_one_the_declared_order_asks_for` in the shared module.
/// Dividing by `side` instead of by `side²` fails here with `t=0.0000 round-trips
/// to 0.0001, off by 2048.0 lattice cells`.
#[test]
fn the_inverse_fold_returns_the_axis_position_the_fold_was_given() {
    let sky = Sky::build(sample()).expect("a sky");
    let flow = sky.flow;
    let cells = (flow.projection().side() * flow.projection().side()) as f64;
    let cell = 1.0 / cells;
    for step in 0..=512 {
        let t = f64::from(step) / 512.0;
        let (u, v) = flow.fold(t, (0.5, 0.5));
        let back = flow.axis_at(u, v);
        assert!(
            (back - t).abs() <= cell,
            "t={t:.4} round-trips to {back:.4}, off by {:.1} lattice cells",
            (back - t).abs() / cell
        );
    }
}

/// **The plate's inverse of stage 4 inverts stage 4**, in all four quadrants.
///
/// [`volume::from_disc`]'s own doc comment names its risk — "the published inverse
/// assumes the opposite sign convention in the third quadrant, which is the kind of
/// detail that shows up as a reflected quarter of the sky" — and nothing tested it:
/// `the_inverse_fold_returns_the_axis_position_the_fold_was_given` exercises stage 2
/// and its inverse and never touches stage 4's. Measured by the review: flipping the
/// sign in exactly that branch left all 23 plate tests and all 3 registration tests
/// green, and the only thing that would have caught it is the pixel goldens — which
/// were cut from this code, so a wrong quarter of the sky would have been frozen as
/// correct. That is §11.3's own worked example (PR 14's severed medallion) arriving
/// on this plate.
///
/// A round trip rather than a table, because [`sky::to_disc`] is the definition and
/// this is its inverse: the composition must be the identity to 1e-12 over the whole
/// square, and the quadrant the doc comment worries about is a quarter of that grid.
///
/// Mutation: `-radius` → `radius` in the third-quadrant branch fails with
/// `(0.0000, 0.0000) round-trips to (0.0000, 1.0000), off by 1.0e0` (`C2`) — the
/// reflected quarter, reported at the *first* probe that reaches the worst error,
/// because `worst_at` is updated only on `off > worst` and the sweep's first row
/// already reaches 1.0: `to_disc(0, 0)` is `(−0.7071, −0.7071)`, whose `theta` of
/// −3π/4 takes the mutated branch, so `v` comes back 1.0 instead of 0.0.
/// **This comment gave the failure as `(0.0625, 0.4375) round-trips to (0.0625,
/// 0.5625), off by 1.2e-1`, which no run has printed and none can** — the review's
/// blocker 38, second of three, and it is a citation whose numbers were *predicted*
/// from the geometry rather than read off the row that exists for it.
#[test]
fn the_plates_inverse_of_stage_four_inverts_stage_four() {
    let mut worst = 0.0_f64;
    let mut worst_at = ((0.0, 0.0), (0.0, 0.0));
    let mut quadrants = [0_u32; 4];
    for step in 0..=64 {
        for other in 0..=64 {
            let (u, v) = (f64::from(step) / 64.0, f64::from(other) / 64.0);
            let (x, y) = sky::to_disc(u, v);
            let (back_u, back_v) = volume::from_disc(x, y);
            let off = ((back_u - u).abs()).max((back_v - v).abs());
            if off > worst {
                worst = off;
                worst_at = ((u, v), (back_u, back_v));
            }
            // Which quadrant of the *disc* the probe landed in, so the population
            // this sweep covers is counted rather than assumed: the sign convention
            // the doc comment names is the third one.
            let index = usize::from(x < 0.0) | (usize::from(y < 0.0) << 1);
            quadrants[index] += 1;
        }
    }
    assert!(
        worst < 1e-12,
        "({:.4}, {:.4}) round-trips to ({:.4}, {:.4}), off by {worst:.1e}",
        worst_at.0 .0,
        worst_at.0 .1,
        worst_at.1 .0,
        worst_at.1 .1
    );
    // Every quadrant is exercised, which is the half a round trip could otherwise
    // be silent about: a sweep of the square's corner alone would miss the branch
    // `from_disc`'s doc comment is about.
    for (index, count) in quadrants.iter().enumerate() {
        assert!(
            *count > 500,
            "quadrant {index} of the disc got {count} of the sweep's 4,225 probes, \
             so the sign convention there is not covered"
        );
    }
    // …and the centre, which is the one point `from_disc` answers by construction
    // rather than by arithmetic.
    assert_eq!(volume::from_disc(0.0, 0.0), (0.5, 0.5));
}

// ---------------------------------------------------------------------------
// §11.8.1 rule 3's other half, rule 5's rectangle, and §9.6
// ---------------------------------------------------------------------------

/// **The densest reachable subject leaves every limit clear** — §11.8.1 rule 3's
/// other half, which is this plate's whole cap obligation.
///
/// §12.3 gives this plate no reportable cap and §7.16.7 says why: `MAX_FUNCTIONS`
/// is 65,536, so a star cap at 65,536 can never bind, and a channel that never
/// reports is as vacuous as one that always does. So the test rule 3 asks for is
/// this one: drive the densest parameters the schema can produce and assert every
/// limit stays clear.
///
/// The limits, and where each stands at the schema's own maximum:
///
/// * **stars** — bounded by `MAX_FUNCTIONS`, and this plate truncates nothing, so
///   65,536 functions draw 65,536 stars and `exeviz:caps` stays empty. That is
///   100% of the *schema's* bound and 0% of any of this plate's.
/// * **vaned stars** — gauged at 0.4% with a ceiling of 64, which binds from
///   16,000 stars up. It is an authored ladder's legibility ceiling and not a cap
///   on data (§7.2.3 tier 1 requires the ceiling), and nothing is dropped when it
///   binds: every star is still drawn, four vanes fewer.
/// * **emission-field samples** — `LAYERS × size²`, fixed by the canvas and the
///   layer count, so the densest *subject* cannot move them at all.
///
/// Mutation: adding a `stars.truncate(MAX_FUNCTIONS - 1)` fails with `65535 stars
/// for 65536 functions` (`B13`). Reporting a cap unconditionally would fail the second
/// assertion with `caps ["astrograph_stars"] at the schema's own maximum` — the
/// always-on channel rule 3 calls vacuous — and that edit is not run, because this
/// plate has no cap name to report and adding one is writing a different plate.
#[test]
fn the_densest_reachable_subject_leaves_every_limit_clear() {
    let mut features = raw_features(Subject {
        functions: 0,
        thunks: 0,
        ..Subject::default()
    });
    // One section covering a 4 MiB file, so that every function has file-backed
    // bytes: the point of the sweep is the mark count, not the address map.
    features.input.file_size = 4 << 20;
    features.container.sections = vec![Section {
        index: 0,
        name: ".text".to_owned(),
        kind: SectionKind::Code,
        va: 0x1000,
        vsize: 4 << 20,
        file_off: 0,
        file_size: 4 << 20,
        perms: PERM_R | PERM_X,
        entropy_q: 2_048,
        class_tally: [0; 13],
    }];
    features.code.functions = (0..MAX_FUNCTIONS)
        .map(|index| {
            #[allow(clippy::cast_possible_truncation)]
            let index = index as u32;
            Function {
                index,
                entry_va: 0x1000 + u64::from(index) * 16,
                ranges: vec![(0x1000 + u64::from(index) * 16, 16)],
                claimed_len: 16,
                name: None,
                discovery: Discovery::Symbol,
                fingerprint_member: true,
                norm_hash: "00".repeat(16),
                instr_count: index % 97,
                basic_blocks: 1,
                cfg_edges: 1,
                cyclomatic: 1,
                loop_depth_max: 0,
                branch_count: 0,
                opclass_mix_b64: Function::encode_opclass_mix(&[0; 16]),
                len_hist: [0; 15],
                callees_out: 0,
                callers_in: 0,
            }
        })
        .collect();
    let stats = describe(&features).expect("the densest sky describes");
    assert_eq!(
        stats.stars, MAX_FUNCTIONS,
        "{} stars for {MAX_FUNCTIONS} functions",
        stats.stars
    );
    // This one is a literal and says so: `describe` and `render` both write
    // `CapReport::none()` unconditionally, so it cannot fail on this plate (the
    // review's note 22). It is kept because §11.8.1 rule 3 asks for the *statement*
    // — the densest reachable subject reports no cap — and because the day this plate
    // gains a cap it is the line that has to be reconsidered. The load-bearing
    // assertion is the one above it: 65,536 functions drawing 65,536 stars with
    // nothing truncated, which `B13` catches.
    assert!(
        stats.caps.is_empty(),
        "caps {:?} at the schema's own maximum",
        stats.caps.names()
    );
    // The one limit that binds at the maximum is the vane ladder's legibility
    // ceiling, and it drops no mark.
    assert_eq!(stats.vaned, marks::SPIKED_MAX);
    assert_eq!(marks::spiked(16_000), marks::SPIKED_MAX);
    assert!(marks::spiked(15_000) < marks::SPIKED_MAX);
    // And the floor holds at the other end of the rectangle, which is where the
    // fixtures actually are: six vaned stars on a sky of fifty.
    assert_eq!(marks::spiked(50), marks::SPIKED_MIN);
    assert_eq!(marks::spiked(0), 0);
}

/// **A degenerate sidecar produces a sheet rather than a panic** (§9.6, §11.8.1
/// rule 5's rectangle at its corners).
///
/// A hand-edited sidecar reaches the renderer, so every degenerate case answers:
/// no functions, one function, no thunks, an empty class map, a class map that
/// overshoots the file, a zero-length file, an entropy curve with no values.
///
/// Mutation: dropping [`emission::CodeStretch::fit`]'s empty-region fallback
/// fails with a panic inside the percentile pick on the subject whose class map
/// has no `Code` run.
#[test]
fn a_degenerate_sidecar_still_produces_a_sheet() {
    let mut cases: Vec<(&str, Features)> = Vec::new();
    cases.push((
        "no functions",
        features_for(Subject {
            functions: 0,
            thunks: 0,
            ..Subject::default()
        }),
    ));
    cases.push((
        "one function, no ranges",
        features_for(Subject {
            functions: 1,
            ranges: false,
            ..Subject::default()
        }),
    ));
    let mut no_class_map = raw_features(Subject::default());
    no_class_map.bytes.class_map = ClassMapBuilder::new().finish();
    cases.push(("an empty class map", no_class_map));
    let mut flat_entropy = raw_features(Subject::default());
    flat_entropy.bytes.entropy = EntropyCurve {
        window: flat_entropy.bytes.entropy.window,
        values_q: Vec::new(),
    };
    cases.push(("an entropy curve with no values", flat_entropy));
    let mut short = raw_features(Subject::default());
    short.input.file_size = 64;
    cases.push(("a class map that overshoots the file", short));

    for (name, features) in cases {
        let stats = describe(&features).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(stats.caps.is_empty(), "{name} reported a cap");
        let sheet = Astrograph
            .render(&features, &opts(512))
            .unwrap_or_else(|error| panic!("{name}: {error}"))
            .pixmap;
        assert_eq!(sheet.width(), 512, "{name}");
        // A sheet, not a hole: every pixel is a colour and none is a NaN that
        // encoded to zero by accident.
        assert!(
            sheet.pixels().iter().all(|pixel| pixel.alpha() == 255),
            "{name}"
        );
    }
}

/// **The plate's own ground is a black sky with a grain and a vignette on it**,
/// and the sheet is distinguishable from it (§11.11.5).
///
/// `FurnitureMode::None` makes this plate the extreme case §11.11.5 exists for:
/// its ground is its *unexposed plate*, so a flatness pair on the ground alone
/// would be the pair of an almost-empty canvas. What the ink pair in
/// `flatness.txt` says is that the plate laid something down over it, and this is
/// the same statement at the level a unit test can make it.
///
/// Mutation: rendering the ground with the field and the marks on fails with `the
/// ground and the sheet agree on 100.0% of the frame` (`B14`) — the control being the thing
/// it controls, which §11.11.5 says proves nothing.
#[test]
fn the_ground_is_the_unexposed_plate_and_the_sheet_is_not_it() {
    let ground = Astrograph
        .ground(sample(), &opts(512))
        .expect("a ground")
        .pixmap;
    let sheet = proof();
    assert_eq!(ground.width(), sheet.width());
    let mut same = 0_u64;
    for (left, right) in ground.pixels().iter().zip(sheet.pixels()) {
        if left.demultiply().red() == right.demultiply().red()
            && left.demultiply().green() == right.demultiply().green()
            && left.demultiply().blue() == right.demultiply().blue()
        {
            same += 1;
        }
    }
    let total = u64::from(ground.width()) * u64::from(ground.height());
    #[allow(clippy::cast_precision_loss)]
    let share = same as f64 / total as f64;
    assert!(
        share < 0.5,
        "the ground and the sheet agree on {:.1}% of the frame",
        share * 100.0
    );
    // The ground is dark, and it is not *black*: the grain and the vignette are
    // authored material (§7.2.1 corollary 1's named exemption) and a ground of
    // literally one colour would make §11.11.5's ink pair unmeasurable.
    let luma = luma_of(&ground);
    let peak = luma.iter().copied().fold(0.0_f64, f64::max);
    let levels: std::collections::BTreeSet<u8> = ground
        .pixels()
        .iter()
        .map(|pixel| pixel.demultiply().red())
        .collect();
    // Measured: the peak is the grain's own amplitude at the middle of the
    // frame, where the vignette is 1.0 — 0.0075 of linear light, which the sRGB
    // encode lifts to about 21 code values and a Rec. 709 luminance of 0.082.
    // The bound is 0.12 because that is the measurement plus room for the
    // grain's fbm to peak higher on another fingerprint, and it is nowhere near
    // the 0.5 a sheet reaches: what it says is that the ground is a *dark* plate
    // and the picture is the exposure.
    assert!(
        peak < 0.12,
        "the ground is not dark: peak luminance {peak:.4} (the grain's own \
         amplitude at the frame's centre encodes to about 0.082)"
    );
    assert!(
        levels.len() > 1,
        "the ground is one flat colour, so the ink pair cannot measure anything"
    );
}

/// **This plate draws in one pass** — §11.8.1 rule 7, stated so that a future
/// partition arrives with the rule attached.
///
/// Rule 7 asks a plate that partitions its own rendering for a test that varies the
/// partition, and it asks nothing of a plate that draws in one pass. This one has no
/// bands, no tiles, no double buffering and no threads of its own: the layer loop is
/// sequential because each slab's transmission depends on the one in front of it,
/// which is the depth order §7.16.3's amendment is about.
///
/// So what this asserts is the whole of what it can: the same subject renders to the
/// same bytes twice, at two sizes. **It does not vary a thread count**, and the first
/// version of this comment said it did — "at two thread counts of the *ambient*
/// pool" — and cited a mutation ("a thread count") that could not fail here, in a
/// tree where `RAYON_NUM_THREADS` appears once and not in this plate (the review's
/// finding 12). Cross-process determinism, which is the property that claim was
/// reaching for, is covered where it belongs:
/// `the_fast_fixtures_render_identically_in_two_processes` sweeps four fixtures ×
/// thirteen registered plates in two processes on every PR, and §11.4's full leg does
/// the corpus nightly.
///
/// Mutation: any ambient input inside the plate — a clock read, an unordered
/// iteration, a `HashMap` — fails here, which is §10's promise at the plate level.
#[test]
fn the_plate_draws_in_one_pass() {
    let first = Astrograph
        .render(sample(), &opts(512))
        .expect("a sheet")
        .pixmap;
    let second = Astrograph
        .render(sample(), &opts(512))
        .expect("a sheet")
        .pixmap;
    assert_eq!(
        first.data(),
        second.data(),
        "two renders of one subject disagree, so something ambient reached the sheet"
    );
    // …and twice at a second size, because "a render asked for 1,024 px is 1,024 px
    // wide" is not a determinism claim and was the whole of what this clause used to
    // assert (the review's finding 12).
    let large = Astrograph
        .render(sample(), &opts(1_024))
        .expect("a sheet")
        .pixmap;
    let large_again = Astrograph
        .render(sample(), &opts(1_024))
        .expect("a sheet")
        .pixmap;
    assert_eq!(large.width(), 1_024);
    assert_eq!(
        large.data(),
        large_again.data(),
        "two 1024² renders of one subject disagree"
    );
}

/// The tone field's two channels are the two the design names, and the hue
/// stretch is fitted where §7.16.2 says it is.
///
/// Three claims, all of them measurements on the sample: claimed code is a real
/// share of the axis (so the fit has a population), the stretch clips about 4% of
/// the region it is fitted to *by construction* and §7.16.2 says so rather than
/// claiming otherwise, and it clips much more of the whole sky — which is the
/// cost that section states and defends, because the places it clips are the
/// places where hue was measured to add 0.1–0.3% and where brightness already
/// carries entropy at `r = +0.99`.
///
/// Mutation: fitting the stretch to the whole sky rather than to the code region
/// fails, on the narrow-band subject below, with `the code region occupies 487 of
/// the ramp` (`E4`) against the 8,446 its own fit gives it — §7.16.2's globally stretched
/// 19.8–25.6% against the 55.0–81.1% the code fit buys, in this test's units of
/// ten-thousandths. **This citation used to read `the code region occupies 0.24 of
/// the ramp`, which no run has ever printed**: the number is §7.16.2's global band
/// read as a fraction, in a message that prints ten-thousandths, cited for a
/// mutation that had no harness row — the review's blocker 38 exactly, a fourth
/// time, found by the repaired checker that blocker asked for. And the review's
/// own mutation, which nothing caught until this test was rebuilt against the axis:
/// widening the predicate to `Code | CodeUnclaimed` fails with `the plate fits its hue
/// stretch to 6237 of the axis and the class map's `Code` runs are 5544 of it` — a
/// different region under the same name, which is what a report compared only with
/// another report cannot see.
#[test]
fn the_hue_stretch_is_fitted_to_the_claimed_code_region() {
    let stats = stats();
    // **The region is the one §7.16.2 names — `Code` and no other class — measured
    // against the axis rather than against another render's copy of the same
    // number.** The review widened the predicate to include `CodeUnclaimed` and all
    // 23 tests stayed green (its note 23): the three bands below all still held, and
    // `claimed_code_bp` was only ever compared with another render's
    // `claimed_code_bp`. What binds it now is the axis's own arithmetic: a `Code`
    // run earns `WEIGHT_CODE` per byte and everything else earns `WEIGHT_OTHER`, so
    // the share is computable here without reading the field at all.
    let runs = sample()
        .bytes
        .class_map
        .runs()
        .expect("the class map decodes");
    let weighted = |class: ByteClass| -> f64 {
        if sky::is_code_class(class) {
            WEIGHT_CODE
        } else {
            WEIGHT_OTHER
        }
    };
    let total: f64 = runs
        .iter()
        .map(|run| weighted(run.class) * f64::from(run.len))
        .sum();
    let claimed: f64 = runs
        .iter()
        .filter(|run| matches!(run.class, ByteClass::Code))
        .map(|run| weighted(run.class) * f64::from(run.len))
        .sum();
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let wanted = ((claimed / total) * 10_000.0).round() as u32;
    assert!(
        stats.claimed_code_bp.abs_diff(wanted) <= 20,
        "the plate fits its hue stretch to {} of the axis and the class map's \
         `Code` runs are {wanted} of it — the region is `Code` alone (§7.16.2), and \
         a wider predicate would be a different region with the same name",
        stats.claimed_code_bp
    );
    assert!(
        stats.claimed_code_bp > 1_000,
        "claimed code is {} of the axis, so the fit has no population",
        stats.claimed_code_bp
    );
    // 4% by construction — a 2nd-to-98th-percentile stretch clips exactly that,
    // and §7.16.2's amendment is explicit that the code fit does not stop
    // clipping.
    assert!(
        (300..=500).contains(&stats.code_clipped_bp),
        "the stretch clips {} of the region it is fitted to, not the 4% a \
         2–98 percentile stretch clips by construction",
        stats.code_clipped_bp
    );
    assert!(
        stats.sky_clipped_bp >= stats.code_clipped_bp,
        "the stretch clips less of the whole sky ({}) than of the code region \
         ({}), so it is not fitted to the code region at all",
        stats.sky_clipped_bp,
        stats.code_clipped_bp
    );
    // **The claim about the *fit* is asserted on a subject where the fit matters.**
    // On `sample()` it cannot be: its entropy is uncorrelated with its class map, so
    // the code region and the sky have one distribution and fitting to either gives
    // the same stretch. Mutation: the stretch fitted to the whole sky
    // (`emission::CodeStretch::fit` taking its endpoints from `field.entropy`) fails
    // here with "the code region occupies **487** of the ramp" — 4.87%, which is the
    // band's share of the sky's range, against the 8,446 the region's own fit gives
    // it. That is `E4`, and it took two runs and two repairs to become visible: the
    // first returned `PASSED (bad)` for want of this subject, the second for want of
    // a statistic that does not move its denominator with its numerator (see
    // `CodeStretch::fit`). The review's blocker 38 — every citation gets a harness
    // row — is what asked for the row that found both.
    let banded = features_with_a_narrow_code_band();
    let banded_stats = describe(&banded).expect("the narrow-band sky describes");
    println!(
        "ramp occupancy: sample {} bp, narrow-code-band subject {} bp",
        stats.ramp_occupancy_bp, banded_stats.ramp_occupancy_bp
    );
    assert!(
        banded_stats.ramp_occupancy_bp > 5_000,
        "on a subject whose claimed code is a narrow band inside a wide sky, the code \
         region occupies {} of the ramp — fitted to that region it owns most of the \
         ramp (§7.16.2 measures 5500–8110 on real subjects), and a whole-sky fit \
         leaves it near that section's globally stretched 1980–2560",
        banded_stats.ramp_occupancy_bp
    );
    assert!(
        stats.ramp_occupancy_bp > 4_000,
        "the code region occupies {} of the ramp; §7.16.2 measures 5500–8110 \
         fitted and 1980–2560 globally",
        stats.ramp_occupancy_bp
    );
}

/// **The hue channel is wired to the measured entropy field, and a sidecar with
/// no entropy in it draws no hue** — §7.16.4's hue row, and the replacement for
/// §7.16.6's retired condition B.
///
/// §7.16.4's hue row proposes exactly this test: "rebuild from a sidecar whose
/// entropy curve is constant and assert the hue channel goes uniform while
/// brightness is untouched". It is the control §7.16.6 spent three rounds wanting
/// and never had: condition B's own control — a *spatially permuted* entropy curve
/// — is not a null, because permuting the entropy leaves the **packing** statistic
/// untouched and that is the tone field over 55–80% of the sky, so the control kept
/// real spatial structure and scored 22–26% where a null scores zero. A
/// **flattened** curve removes the channel instead of rearranging it, which is
/// §11.8.1 rule 1's third clause read exactly: run the control on an input for
/// which it must fire.
///
/// The statistic is condition **A**'s, which is the one §7.16.6 keeps: partition
/// the sheet into 64 equal-area patches, take each patch's mean colour over the
/// pixels it holds, **renormalise every patch to a common luminance** so the
/// statistic is chromatic rather than a restatement of brightness, and report the
/// median pairwise distance between those patch colours in sRGB code values. It is
/// absolute rather than scale-invariant — halve the chroma and it halves — which is
/// what makes a wash fail it, and it has no achromatic floor, which is the 44-point
/// defect that retired B.
///
/// **Measured on this fixture at 512²: the plate reads 16.53 codes and the
/// flattened control 1.34.** §7.16.6's bar is 6 codes and its own words for the
/// control are "0.00 on the driver, and under 2 codes on a finished sheet", so the
/// plate clears the bar by 2.8× and the control sits inside the ceiling that
/// section states. On the four dogfooding subjects at 2048² the same instrument
/// reads **16.16 / 28.68 / 12.30 / 24.74** (`ls` / `kernel32` / `bat` / sparse) and
/// the *orrery's* own sheet reads **0.14** — one ink, measured with the statistic
/// that decides this plate's join, which is the control §7.16.6 could not build
/// from a synthetic input: a real plate with one ink. *(This said "the control
/// §7.16.6 never had", which is false as written — that subsection's round-4
/// amendment reports A's flattened-entropy control measured in three successive
/// rounds, 6.87–24.01, then 0.65–6.15, then 0.08–1.51, and this test uses that
/// control and quotes its standard four lines above. What §7.16.6 spent three
/// rounds wanting was a rebuilt condition **B**. The review's finding 19.)*
///
/// The patches here are equal-area on the *sheet* rather than on the disc, and
/// each patch's mean is over **all** its pixels where §7.16.6's is over its inked
/// ones — which at this crop is the same partition of the same gas and a different
/// one of the projection, and a mean that is pulled toward the ground rather than
/// away from it. Stated because §7.16.6's own partition is the disc's: the
/// deviation is conservative for the plate (a darker patch mean shrinks the
/// pairwise distances this test needs to exceed 6.0) and immaterial for the
/// control, whose sheet has no chroma to dilute.
///
/// Mutation: reading the ramp at a constant position — the wash the gate exists to
/// catch — fails with `the plate scores 1.7 codes against a bar of 6.0` (`B15`). That 1.7
/// against the control's 1.34 is the other half of the measurement: a washed *plate*
/// and a flattened *sidecar* score the same thing, which is what it means for the
/// statistic to be measuring the channel rather than the subject.
#[test]
fn the_hue_channel_is_wired_to_the_measured_entropy_field() {
    /// §7.16.6's bar for condition A, in sRGB code values.
    const JOIN_BAR: f64 = 6.0;
    /// What a colourless sheet may score, in the same units (§7.16.6: "under 2
    /// codes on a finished sheet").
    const CONTROL_CEILING: f64 = 2.0;

    let plate = proof();
    // A sidecar whose entropy curve is one value everywhere: the channel is gone
    // rather than rearranged, and everything else — the class map, the packing,
    // the star population, the flow — is the fixture's own.
    let mut flat = raw_features(Subject::default());
    let median = {
        let mut sorted = flat.bytes.entropy.values_q.clone();
        sorted.sort_unstable();
        sorted[sorted.len() / 2]
    };
    flat.bytes.entropy = EntropyCurve {
        window: flat.bytes.entropy.window,
        values_q: vec![median; flat.bytes.entropy.values_q.len()],
    };
    // §3.3's own invariant: a section's `entropy_q` is the coverage-weighted mean
    // of the curve over its file range, and `finalize()` re-verifies it — so a
    // control that edits the curve has to move the sections with it or it is not a
    // sidecar the schema would accept. Found by the panic, which is `finalize()`
    // doing its job on a hand-built control.
    let size = flat.input.file_size;
    for section in &mut flat.container.sections {
        let end = section.file_off.saturating_add(section.file_size);
        section.entropy_q = flat
            .bytes
            .entropy
            .mean_q(size, section.file_off, end)
            .unwrap_or(0);
    }
    flat.finalize();
    let control = Astrograph
        .render(&flat, &opts(512))
        .expect("the flattened control renders")
        .pixmap;

    let measured = patch_chroma_spread(plate);
    let washed = patch_chroma_spread(&control);
    // Printed as well as asserted, because §11.8.1 rule 1's row 25 asks for the
    // ladder beside any statement about it and this is a two-rung ladder.
    println!("condition A: plate {measured:.2} codes, flattened control {washed:.2}");
    assert!(
        measured >= JOIN_BAR,
        "the plate scores {measured:.1} codes against a bar of {JOIN_BAR:.1}"
    );
    assert!(
        washed <= CONTROL_CEILING,
        "a flattened entropy curve still scores {washed:.1} codes, so the hue \
         channel is not reading the entropy field"
    );
    // …and the brightness is untouched by the flattening over the code region,
    // which is the other half of §7.16.4's hue row: the tone field there is
    // instruction packing and not entropy, so removing the entropy channel must
    // leave it alone.
    let engraved = describe(sample()).expect("describes");
    let flattened = describe(&flat).expect("describes");
    assert_eq!(
        engraved.claimed_code_bp, flattened.claimed_code_bp,
        "flattening the entropy curve moved the claimed-code region"
    );
    assert!(
        flattened.mean_tone_bp > 0,
        "the flattened control has no tone field at all, so it controls nothing"
    );
}

/// §7.16.6's condition A, on a finished sheet: 64 equal-area patches, each
/// renormalised to a common luminance, median pairwise distance in sRGB codes.
///
/// The renormalisation is what makes it chromatic: without it the statistic is a
/// restatement of brightness, which every plate in the set would pass.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn patch_chroma_spread(sheet: &Pixmap) -> f64 {
    /// Patches across the sheet: 8 × 8 = 64 (§7.16.6).
    const SIDE: usize = 8;
    /// The luminance every patch is renormalised to, in code values.
    const COMMON: f64 = 128.0;

    let edge = sheet.width() as usize;
    let step = edge / SIDE;
    let mut colours: Vec<[f64; 3]> = Vec::with_capacity(SIDE * SIDE);
    for py in 0..SIDE {
        for px in 0..SIDE {
            let mut sum = [0.0_f64; 3];
            let mut count = 0.0_f64;
            for y in py * step..(py + 1) * step {
                for x in px * step..(px + 1) * step {
                    let pixel = sheet.pixels()[y * edge + x].demultiply();
                    sum[0] += f64::from(pixel.red());
                    sum[1] += f64::from(pixel.green());
                    sum[2] += f64::from(pixel.blue());
                    count += 1.0;
                }
            }
            let mean = [sum[0] / count, sum[1] / count, sum[2] / count];
            let luma = Rgb::new(mean[0], mean[1], mean[2]).luma().max(1e-6);
            let scale = COMMON / luma;
            colours.push([mean[0] * scale, mean[1] * scale, mean[2] * scale]);
        }
    }
    let mut distances: Vec<f64> = Vec::with_capacity(colours.len() * colours.len() / 2);
    for (index, left) in colours.iter().enumerate() {
        for right in &colours[index + 1..] {
            let (dr, dg, db) = (left[0] - right[0], left[1] - right[1], left[2] - right[2]);
            // Plain Euclidean distance in code space, which is the convention
            // §7.16.6's calibration table and its bar of 6 are stated in — the
            // prototype's `median_pairwise`, to the expression. A per-channel
            // mean instead (dividing by three) reads 1.73× smaller and would
            // have made this test stricter than the gate while *looking* like
            // the gate, which is the kind of near-miss §11.8.1 rule 1's row 27
            // is about: two numbers in one unit, or they are not comparable.
            distances.push((dr * dr + dg * dg + db * db).sqrt());
        }
    }
    distances.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    distances[distances.len() / 2]
}

/// **The hue dither breaks a plateau in the entropy curve**, which is what row 34's
/// fourth seeded layer is for.
///
/// `tone::HUE_DITHER_QUANTA` is the mechanism behind §11.8.1 rule 1's row 34 — the
/// layer §7.16's seed list did not name — and §7.2.1 corollary 2's answer to a
/// quantised curve read at window resolution: without it, a plateau in `values_q` is
/// a plateau in hue with a hard edge at its border. Measured by the review: setting
/// it to **0.0**, deleting the layer's whole effect, left all 23 plate tests and all
/// 3 registration tests green, and widening it 16× to 8.0 quanta left the
/// registration tests green too (its finding 8) — so the constant the cross-plate
/// tolerance is *derived from* bound nothing.
///
/// This drives a **staircase**: an entropy curve that is one value for its first half
/// and another for its second, which is the plateau the corollary is about. Over the
/// bins that land inside one tread, the field's entropy must vary — by about half a
/// quantum, which is what the dither is — and it must not vary by more, because a
/// dither wider than the curve's own step would be inventing structure rather than
/// spreading a step (§7.2.1 corollary 1's line between material and data).
///
/// Mutation: `HUE_DITHER_QUANTA` 0.5 → 0.0 fails with `the tread's 97010 bins hold
/// 1 distinct entropy value, so a plateau in the curve is a plateau in hue` (`C3`);
/// 0.5 → 8.0 fails with `the dither spreads a tread over 8.00 quanta, wider than the
/// half quantum §7.16.7 declares and the one quantum the curve steps by` (`C4`).
/// **This comment gave that second figure as `7.99` and the clause as "wider than the
/// curve's own step"**: the run prints 8.00 and prints the assertion's own wording,
/// and 8.00 occurs in `tone.rs`'s exponent table, which is how a whole-corpus check
/// called the wrong digits matched. The review's blocker 38, third of three.
#[test]
fn the_hue_dither_breaks_a_plateau_in_the_entropy_curve() {
    let mut staircase = raw_features(Subject::default());
    let windows = staircase.bytes.entropy.values_q.len();
    staircase.bytes.entropy = EntropyCurve {
        window: staircase.bytes.entropy.window,
        values_q: (0..windows)
            .map(|index| if index * 2 < windows { 1_000 } else { 3_000 })
            .collect(),
    };
    let size = staircase.input.file_size;
    for section in &mut staircase.container.sections {
        let end = section.file_off.saturating_add(section.file_size);
        section.entropy_q = staircase
            .bytes
            .entropy
            .mean_q(size, section.file_off, end)
            .unwrap_or(0);
    }
    staircase.finalize();
    let sky = Sky::build(&staircase).expect("a staircase sky");

    // The bins that land in the **first quarter of the file**, which is well inside
    // the lower tread: `entropy_at` interpolates between window centres, so bins
    // selected by their *value* would include the ramp across the step — measured, a
    // spread of 94 quanta, which is the interpolation and not the dither. Selecting
    // by offset instead makes the two windows either side of the read equal, so what
    // is left in the spread is the dither and nothing else.
    let quarter = staircase.input.file_size / 4;
    let tread: Vec<f64> = (0..tone::TONE_BINS)
        .filter(|index| {
            #[allow(clippy::cast_precision_loss)]
            let t = (*index as f64 + 0.5) / (tone::TONE_BINS as f64);
            sky.axis.offset_of(t) < quarter
        })
        .map(|index| f64::from(sky.field.entropy[index]))
        .collect();
    assert!(
        tread.len() > 1_000,
        "only {} bins landed inside the tread, so this measures nothing",
        tread.len()
    );
    let lo = tread.iter().copied().fold(f64::MAX, f64::min);
    let hi = tread.iter().copied().fold(f64::MIN, f64::max);
    let distinct: std::collections::BTreeSet<u64> =
        tread.iter().map(|value| value.to_bits()).collect();
    assert!(
        distinct.len() > 1,
        "the tread's {} bins hold {} distinct entropy value, so a plateau in the \
         curve is a plateau in hue",
        tread.len(),
        distinct.len()
    );
    let spread = hi - lo;
    assert!(
        spread > 0.1,
        "the dither spreads a tread over {spread:.2} quanta, which is no dither"
    );
    // **A literal, not `tone::HUE_DITHER_QUANTA`.** Reading the constant under test
    // makes the bound move with it: the review's own M7 — the dither widened
    // sixteenfold to 8.0 quanta — passed this assertion when it was written as
    // `spread <= HUE_DITHER_QUANTA`, which is finding 11's defect (both sides of a
    // comparison moving together) reproduced in the test written to close finding 8.
    // The claim being bounded is §7.16.7's and §7.2.1 corollary 1's — the dither is
    // **half a quantum**, and the curve's own step is one — so the bound is that
    // number and the constant is pinned separately in
    // `every_number_the_design_states_is_the_number_the_code_uses`.
    assert!(
        spread < 0.55,
        "the dither spreads a tread over {spread:.2} quanta, wider than the half \
         quantum §7.16.7 declares and the one quantum the curve steps by — at that \
         width it is inventing structure rather than spreading a step (§7.2.1 \
         corollary 1)"
    );
}

/// The sheet is a photograph of a *sky*, not of an orb: the frame is full of
/// picture and the corners are lit.
///
/// The composition claim §7.16.7's amendment makes — "at 0.75 the frame is
/// entirely inside the disc, so the gas runs off all four edges and there is no
/// rim in the picture at all" — is checkable on the render rather than only on the
/// geometry, and this is the check: the four corners carry light, and no ring of
/// black separates the picture from its edge.
///
/// **What this test can see, measured rather than claimed, because three mutations
/// were tried at it and two of them are invisible here.** The corner ratio on this
/// fixture is **0.375**. Restoring the retired rim fade — a smoothstep over the
/// outer tenth of the disc, 1.0 inside 0.88 of the radius and **0.46** at the
/// frame's corner (`smoothstep((1 − 0.9428)/0.12)`, which this comment gave as 0.34
/// four lines further down: the review's note 26) — moves it to **0.370**, a change
/// of 1.3%; clipping the emission dead at
/// 0.90 of the radius moves it less than the floor. Both are invisible for the same
/// reason, and it is a fact about the plate rather than about the test: the haze and
/// the veiling glare spread light outward from *inside* the faded band, and the
/// marks and the ground are not faded at all, so the corners of this sheet are lit
/// by their neighbours as much as by their own gas.
///
/// So what this assertion excludes is a **black margin** — a disc that does not
/// reach the frame — and nothing subtler. Two other things cover the rest, and
/// naming them is the point: the compile-time assertion beside [`DISC_RADIUS`]
/// refuses every crop that would leave a margin *or* draw §7.16.3's fold, and the
/// **pixel goldens** catch a radial envelope, because a fade over the outer tenth
/// moves every pixel out there. §7.16.7 retired the fade because at this crop it
/// dims the frame's corners and nothing else; that it is also nearly unmeasurable
/// on the finished sheet is the same fact from the other side.
///
/// Mutation: a crop that leaves a black margin is refused at compile time (`0.5·√2
/// / 0.3536 = 2.0`, past [`FOLD_RIM`]), so the mutation this assertion *can* see is
/// one no constant can express — the emission suppressed over the outer third —
/// which fails with `the corners are 0.166 of the sheet's own mean luminance` (`B16`).
#[test]
fn the_sheet_is_full_bleed_and_its_corners_are_lit() {
    let sheet = proof();
    let luma = luma_of(sheet);
    let edge = sheet.width() as usize;
    let at = |x: usize, y: usize| luma[y * edge + x];
    // Four 32-pixel corner blocks against the whole sheet, because one pixel is a
    // sample of the gas and a block is a sample of the *frame*.
    let block = edge / 16;
    let mut corner_sum = 0.0;
    let mut corner_count = 0.0;
    for (ox, oy) in [
        (0, 0),
        (edge - block, 0),
        (0, edge - block),
        (edge - block, edge - block),
    ] {
        for y in oy..oy + block {
            for x in ox..ox + block {
                corner_sum += at(x, y);
                corner_count += 1.0;
            }
        }
    }
    let corners = corner_sum / corner_count;
    let sheet = luma.iter().sum::<f64>() / luma.len() as f64;
    println!(
        "corner mean {corners:.4}, sheet mean {sheet:.4}, ratio {:.3}",
        corners / sheet
    );
    assert!(
        corners > 0.002,
        "the sheet's corners are dark ({corners:.4}), so the disc does not fill \
         the frame"
    );
    // **And the corners are lit at the same order as the rest of the sheet**, which
    // is what distinguishes a full-bleed sky from a disc with a soft edge. The
    // floor is a *fifth* of the sheet's own mean rather than a tight band: the gas
    // is where the gas is, and on the four dogfooding subjects this ratio runs
    // 0.29–1.04 at 512², and on this fixture it is 0.375. What it excludes is a
    // **black margin**; a radial envelope over the outer tenth — the retired rim
    // fade — is *not* excluded, which the doc comment measures (1.3%), and the
    // margin is a fifth because a fifth is what the measurement supports rather
    // than what would look decisive.
    assert!(
        corners > sheet / 5.0,
        "the corners are {:.3} of the sheet's own mean luminance, under a fifth of \
         it: what this excludes is a **black margin**, and a radial envelope over \
         the outer tenth is *not* excluded — the retired rim fade reaches 0.46 at \
         the frame's corner and this assertion would pass it",
        corners / sheet
    );
    let centre = at(edge / 2, edge / 2);
    assert!(centre > 0.0);
    // And the ground's own vignette is the only radial dimming on the sheet: the
    // corner of the *ground* is exactly the cubic vignette's value there.
    let corner_vignette = compose::vignette_at(1.0, 1.0);
    assert!(
        (corner_vignette - (1.0 - compose::VIGNETTE_DEPTH)).abs() < 1e-12,
        "the vignette at the corner is {corner_vignette:.4}"
    );
}
