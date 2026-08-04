//! The plate's own tests (design §7.8), under §11.8.1's six conventions.
//!
//! The pieces are tested where they live — [`field::sky`](crate::field::sky)
//! owns the four stages since §7.16.1's promotion and [`super::project`] owns
//! this plate's two weights and its fold order, [`super::tone`] the field,
//! [`super::sky`] the magnitude ladder,
//! [`super::figures`] the clustering, [`super::limb`] the rim, [`super::ink`]
//! the palette. What is tested *here* is the plate: the marks that reach the
//! page, the caps that reach `exeviz:caps`, the engraving technique §7.8 makes
//! normative, and the things a 512² pixel golden cannot see.
//!
//! # §11.8.1 rule 5, stated for this plate
//!
//! The reachable parameter rectangle here is *(class runs) × (function count) ×
//! (canvas size)*, and the sweeps below cover it rather than the point the
//! three demo subjects land on: the star cap is swept across its own boundary
//! at 65,536 and 65,537 (no fixture is within four orders of magnitude of it),
//! the label cap across ten and eleven figures, and the stipple cap across the
//! sixteen-fold band of class-run counts where the answer depends on the
//! canvas.
//!
//! # §11.8.1 rule 4, and what this plate can honestly offer
//!
//! Rule 4 asks a ported plate for a parameter-reconstruction check against the
//! prototype's *published figures*. §7.8 publishes no tally the way §7.14
//! publishes girih's `872 / 250 / 5`: what it publishes is a specification —
//! seven magnitudes, top 0.25% at magnitude I, 14 sweeps, 3–26 stars kept,
//! `0.14 R`, ten labels, 1.1 M candidates, 256 ticks, 512 teeth — plus
//! §11.11.2's `(M, F)` row. So the reconstruction offered is
//! `every_number_the_design_states_is_the_number_the_code_uses`, which pins
//! the specification against the code, and the `(M, F)` comparison is made in
//! the flatness freeze and reported in the PR rather than asserted here (the
//! design's own instruction: "Expect a merged plate to sit near its prototype
//! row and to say why when it does not").
//!
//! # §11.8.1 rule 6, which this plate is the source of
//!
//! Rule 6 — an image statistic can be satisfied by *covering* a defect rather
//! than removing it, so it must be measured against a control with the
//! suspected artefact taken out — was learned here, and it cost two review
//! rounds. `a_short_axis_aligned_edge_is_crinkled_and_not_merely_translated`
//! is the statistic; the control the rule asks for is
//! `the_warp_never_folds_the_square_over_itself`, which measures the warp's
//! own contribution to the density directly, and both of the maps that passed
//! the first test by covering the defect are live rows in it.

use std::sync::OnceLock;

use exeviz_core::features::{
    Arch, BinaryFormat, ByteClass, ByteFeatures, CallEdge, CallTarget, ClassMapBuilder,
    CodeFeatures, CodeTexture, Container, DigramField, Discovery, DiscoveryProvenance,
    EntropyCurve, Features, FingerprintKind, Function, Identity, Import, InputInfo, RelocDensity,
    Section, SectionKind, StringSample, Thunk, ThunkKind, TrigramCloud, ValueCurve,
    ANALYSIS_VERSION, FEATURES_FORMAT_VERSION, NORMALIZATION_VERSION, PERM_R, PERM_W, PERM_X,
    TOOL_VERSION,
};
use tiny_skia::Pixmap;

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
    /// Extra `Data`/`ZeroRun` run pairs spliced into the class map — the knob
    /// the stipple cap turns on.
    extra_runs: usize,
    /// Chain the functions into one call graph (one community) or leave them
    /// isolated.
    chained: bool,
    /// How many disjoint call-graph communities to build when `chained`.
    communities: usize,
    thunks: usize,
    imports: usize,
    entry: bool,
    ranges: bool,
}

impl Default for Subject {
    fn default() -> Self {
        Subject {
            functions: 48,
            extra_runs: 0,
            chained: true,
            communities: 1,
            thunks: 6,
            imports: 4,
            entry: true,
            ranges: true,
        }
    }
}

/// A finalized sidecar for one synthetic subject.
fn features_for(subject: Subject) -> Features {
    let mut features = raw_features(subject);
    features.finalize();
    features
}

/// The same sidecar without `finalize()` — for the cap sweeps, whose function
/// counts are large enough that the schema's own re-verification dominates the
/// test and proves nothing about this plate.
fn raw_features(subject: Subject) -> Features {
    let entropy = EntropyCurve {
        window: EntropyCurve::window_size_for(FILE_SIZE),
        values_q: (0..EntropyCurve::window_count_for(FILE_SIZE))
            .map(|window| {
                #[allow(clippy::cast_possible_truncation)]
                let value = (900 + (window * 613) % 3_100) as u16;
                value
            })
            .collect(),
    };

    let mut class_map = ClassMapBuilder::new();
    class_map.push(ByteClass::Header, 1_024);
    class_map.push(ByteClass::Code, 8_192);
    class_map.push(ByteClass::CodeUnclaimed, 1_024);
    class_map.push(ByteClass::ImportStub, 512);
    class_map.push(ByteClass::AsciiString, 2_048);
    class_map.push(ByteClass::Relocation, 2_048);
    // The tail is split into `extra_runs` alternating pairs, so a subject can
    // be given an arbitrary class-run count without changing its size.
    let tail = FILE_SIZE - (1_024 + 8_192 + 1_024 + 512 + 2_048 + 2_048);
    let pairs = subject.extra_runs.max(1);
    let each = (tail / (pairs as u64 * 2)).max(1);
    let mut written = 0_u64;
    for pair in 0..pairs {
        if written + 2 * each > tail {
            break;
        }
        class_map.push(
            if pair % 2 == 0 {
                ByteClass::Data
            } else {
                ByteClass::HighEntropy
            },
            each,
        );
        class_map.push(ByteClass::ZeroRun, each);
        written += 2 * each;
    }
    if written < tail {
        class_map.push(ByteClass::PadRun, tail - written);
    }

    #[allow(clippy::cast_possible_truncation)]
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
            #[allow(clippy::cast_possible_truncation)]
            let index = index as u32;
            let cfg_edges = 8 + index % 7;
            let basic_blocks = 6 + index % 4;
            let start = 0x1000 + u64::from(index) * 24;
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
    if subject.chained && subject.functions > 1 {
        let per = subject.functions / subject.communities.max(1);
        for index in 0..subject.functions - 1 {
            // A break between communities leaves the chain disconnected there.
            if per > 0 && (index + 1) % per == 0 {
                continue;
            }
            #[allow(clippy::cast_possible_truncation)]
            call_edges.push(CallEdge {
                from: index as u32,
                to: CallTarget::Function(index as u32 + 1),
                count: 3,
            });
        }
    }
    for index in 0..subject.functions.min(subject.imports * 3) {
        #[allow(clippy::cast_possible_truncation)]
        call_edges.push(CallEdge {
            from: index as u32,
            to: CallTarget::Import((index % subject.imports.max(1)) as u32),
            count: 7 - (index % 5) as u32,
        });
    }

    let texture = CodeTexture::empty();

    Features {
        format_version: FEATURES_FORMAT_VERSION,
        analysis_version: ANALYSIS_VERSION,
        tool_version: TOOL_VERSION.to_owned(),
        input: InputInfo {
            filename: "orrery-sample.elf".to_owned(),
            file_size: FILE_SIZE,
            file_blake3: "4d".repeat(32),
            format: BinaryFormat::Elf64,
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
                        // §3.3 requires a tally that sums to the section's own
                        // file range, which `finalize()` verifies.
                        let mut tally = [0_u64; 13];
                        tally[ByteClass::Data.index()] = 8_192;
                        tally
                    },
                },
            ],
            segments: Vec::new(),
            imports: (0..subject.imports)
                .map(|index| {
                    #[allow(clippy::cast_possible_truncation)]
                    Import {
                        index: index as u32,
                        library: "libc.so.6".to_owned(),
                        symbol: format!("sym_{index}"),
                        call_count: 3 + index as u32,
                    }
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
            texture,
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

/// One 512² render of the sample, kept once: the pixel-level tests below all
/// ask questions of the same sheet, and a render each would be five of them.
fn proof() -> &'static Pixmap {
    static PROOF: OnceLock<Pixmap> = OnceLock::new();
    PROOF.get_or_init(|| {
        Orrery
            .render(sample(), &RenderOpts::new(512, true))
            .expect("the sample renders")
            .pixmap
    })
}

fn stats_at(features: &Features, size: u32) -> SkyStats {
    describe(features, &RenderOpts::new(size, true)).expect("the sky describes")
}

// ---------------------------------------------------------------------------
// The plate's self-description
// ---------------------------------------------------------------------------

#[test]
fn the_plate_describes_itself_the_way_the_design_does() {
    let plate = Orrery;
    assert_eq!(plate.id(), "orrery");
    assert_eq!(plate.version(), PLATE_VERSION);
    assert_eq!(plate.version(), 1, "§7.8 ships orrery at PLATE_VERSION 1");
    assert_eq!(plate.requires(), Tier::Code);
    assert_eq!(plate.furniture_mode(), FurnitureMode::Integral);
    assert_eq!(plate.cost(), CostClass::Medium);
    // §7.2.4: the description says whether the plate is a map or a summary,
    // and §7.8's Bandwidth line calls it a map.
    assert!(plate.description().contains("map"));
    // §6.1: the five layer names are part of the plate's output definition,
    // "because a layer name is part of the plate's output definition —
    // renaming one moves every pixel it touches".
    assert_eq!(
        [
            LAYER_GRAIN,
            LAYER_STIPPLE,
            LAYER_CHURN,
            LAYER_WARP,
            LAYER_JITTER
        ],
        ["grain", "stipple", "churn", "warp", "jitter"]
    );
}

/// §11.8.1 rule 4, in the form this plate can honestly offer: every number
/// §7.8 states in prose is the number the code computes with.
///
/// The design's figures are a specification rather than a tally, so this is a
/// transcription check — the cheap failure it prevents is a constant drifting
/// during tuning and taking the document's claim with it, which is exactly the
/// "stale citation" §11.8.1 rule 1 grades one below a stale claim.
///
/// Mutation: any one of these constants moved fails on its own line; changing
/// [`sky::MAGNITUDE_FRACTIONS`]`[0]` from 0.0025 to 0.0050, for example, fails
/// with `left: 0.005, right: 0.0025` and would silently double the number of
/// first-magnitude stars on every plate in the gallery.
#[test]
fn every_number_the_design_states_is_the_number_the_code_uses() {
    // "A Hilbert fold, order 12 (4096² lattice)". The side is no longer a
    // constant beside the order — `field::sky::Projection` derives it from the
    // order it is handed (§7.16.1's promotion) — so the second half of that
    // sentence is read off the projection this plate builds.
    assert_eq!(project::FOLD_ORDER, 12);
    assert_eq!(
        project::projection(crate::field::noise::Noise::from_u64(0), WARP).side(),
        4_096
    );
    // "a byte of code is worth 1.0 of sky and a byte of table, string or
    // padding is worth 0.34".
    assert_eq!(project::WEIGHT_CODE.to_bits(), 1.0_f64.to_bits());
    assert_eq!(project::WEIGHT_OTHER.to_bits(), 0.34_f64.to_bits());
    // "star, 7 magnitudes … magnitude by rank (top 0.25% = mag I)".
    assert_eq!(sky::MAGNITUDES, 7);
    assert_eq!(sky::MAGNITUDE_FRACTIONS[0].to_bits(), 0.0025_f64.to_bits());
    // "brightness log2(1+instr_count) + 0.55·log2(1+callers_in)".
    assert_eq!(sky::CALLERS_WEIGHT.to_bits(), 0.55_f64.to_bits());
    // "4 spikes + outer ring | magnitudes I–II only".
    assert_eq!(sky::SPIKED_MAGNITUDES, 2);
    // "14 sweeps"; "3–26 stars"; "every edge longer than 0.14 R cut";
    // "fragments of fewer than three stars are dropped"; "ten labels maximum".
    assert_eq!(figures::SWEEPS, 14);
    assert_eq!(figures::KEEP_MIN, 3);
    assert_eq!(figures::KEEP_MAX, 26);
    assert_eq!(figures::EDGE_CUT.to_bits(), 0.14_f64.to_bits());
    assert_eq!(figures::FRAGMENT_MIN, 3);
    assert_eq!(figures::MAX_LABELS, 10);
    // "stars ≤ 65,536 (the function cap)"; "stipple points 1.1 M per 2048²".
    assert_eq!(sky::MAX_STARS, 65_536);
    assert_eq!(STIPPLE_AT_REFERENCE.to_bits(), 1_100_000.0_f64.to_bits());
    // "splatted with bilinear sub-pixel coverage at 26–66% ink".
    assert_eq!(STIPPLE_INK_LOW.to_bits(), 0.26_f64.to_bits());
    assert_eq!(STIPPLE_INK_HIGH.to_bits(), 0.66_f64.to_bits());
    // "256 ticks"; "resampled to 512 teeth".
    assert_eq!(limb::TICKS, 256);
    assert_eq!(limb::COMB_TEETH, 512);
    // "paper is two octaves of smoothstep-interpolated value noise".
    assert_eq!(ink::PAPER_OCTAVES, 2);
    // "every line is a hairline, 0.5–0.9 px at 2048² … nothing above 1.5 px".
    assert_eq!(HAIRLINE_BAND, (0.5, 0.9));
    assert_eq!(LINE_CEILING.to_bits(), 1.5_f64.to_bits());
    // "fingerprint in four groups".
    assert_eq!(cartouche_lines(sample())[2].split_whitespace().count(), 6);
}

// ---------------------------------------------------------------------------
// Determinism
// ---------------------------------------------------------------------------

/// Same bytes in, same bytes out — the project's central invariant (§10).
///
/// No mutation is named, because the defects this defends against are the ones
/// the lint wall makes unrepresentable (`clippy.toml` bans `SystemTime`,
/// `thread_rng` and the unordered containers) and the ones a mutation would
/// have to *introduce* rather than remove. What it adds over the lint wall is
/// end-to-end coverage of the paths those bans do not reach: iteration over a
/// `Vec` whose order came from a sort with an incomplete comparator, a
/// `partial_cmp` falling back to `Equal`, an `f32` accumulation whose order
/// changed. Two renders and a second `Features` value with the same content is
/// what catches those.
#[test]
fn the_render_is_reproducible() {
    let opts = RenderOpts::new(512, true);
    let first = Orrery.render(sample(), &opts).expect("renders");
    let second = Orrery.render(sample(), &opts).expect("renders");
    assert_eq!(first.pixmap.data(), second.pixmap.data());
    assert_eq!(first.caps, second.caps);
    // …and a second `Features` value with the same content draws the same
    // sheet, so nothing has captured an address or an allocation order.
    let clone = features_for(Subject::default());
    let third = Orrery.render(&clone, &opts).expect("renders");
    assert_eq!(first.pixmap.data(), third.pixmap.data());
}

/// A different fingerprint is a different sheet, and a different sketch lane 1
/// is a different ink — so neither the seeds nor the palette are dead wiring.
///
/// Mutation: making [`Ink::resolve`] ignore its `SketchParams` (nudge → 0)
/// fails the second assertion with `the hue nudge moves no pixel`, which is
/// what a plate that "takes lane 1" but does not would look like from outside.
#[test]
fn the_identity_reaches_the_sheet() {
    let opts = RenderOpts::new(512, true);
    let base = Orrery.render(sample(), &opts).expect("renders");

    let mut reseeded = features_for(Subject::default());
    reseeded.identity.fingerprint = "1f4c".repeat(16);
    let moved = Orrery.render(&reseeded, &opts).expect("renders");
    assert_ne!(
        base.pixmap.data(),
        moved.pixmap.data(),
        "the fingerprint does not reach the sheet"
    );

    let mut nudged = features_for(Subject::default());
    // Lane 1 = 24 gives +6°, lane 1 = 0 gives −6°: the two ends of §6.4's nudge.
    nudged.identity.sketch[1] = 24;
    let a = Orrery.render(&nudged, &opts).expect("renders");
    nudged.identity.sketch[1] = 0;
    let b = Orrery.render(&nudged, &opts).expect("renders");
    assert_ne!(
        a.pixmap.data(),
        b.pixmap.data(),
        "the hue nudge moves no pixel"
    );
}

// ---------------------------------------------------------------------------
// The engraving technique (§7.8, normative)
// ---------------------------------------------------------------------------

/// > every line is a **hairline**, 0.5–0.9 px at 2048², with nothing above
/// > 1.5 px but the border rule and the plate mark
///
/// Held on the table [`weight`] is the only reader of, so a mark cannot be
/// added with an inline width and escape it — and on the *type*, which is the
/// one thing on the sheet that is stroked and is not a "line".
///
/// Mutation: setting `("limb-ring", 1.20)` in [`HAIRLINES`] fails with
/// `limb-ring is 1.2 px, outside the 0.5–0.9 hairline band`; raising
/// [`TYPE_CEILING`] to 1.80 fails with `type may reach 1.80 px, over the 1.5 px
/// ceiling`. Both verified. And because `weight` clamps, the *drawn* width
/// stays legal even while the table is wrong — which is why this asserts on
/// the table and the clamp both.
#[test]
fn every_line_is_a_hairline() {
    for (name, width) in HAIRLINES {
        assert!(
            (HAIRLINE_BAND.0..=HAIRLINE_BAND.1).contains(&width),
            "{name} is {width} px, outside the {}–{} hairline band",
            HAIRLINE_BAND.0,
            HAIRLINE_BAND.1
        );
        assert_eq!(weight(name).to_bits(), width.to_bits());
    }
    for (name, width) in HEAVY_LINES {
        assert!(
            width <= LINE_CEILING,
            "{name} is {width} px, over the {LINE_CEILING} px ceiling"
        );
        assert!(
            width > HAIRLINE_BAND.1,
            "{name} is in the hairline band, so §7.8's exemption is doing nothing for it"
        );
    }
    let ceilings = [("type", TYPE_CEILING), ("line", LINE_CEILING)];
    let ceiling = |name: &str| {
        ceilings
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| *value)
            .expect("a named ceiling")
    };
    assert!(
        ceiling("type") <= ceiling("line"),
        "type may reach {:.2} px, over the {} px ceiling",
        ceiling("type"),
        ceiling("line")
    );
    // The clamp, so an out-of-band table entry still draws legally.
    assert_eq!(weight("nonesuch").to_bits(), 0.6_f64.to_bits());
    // Type across the whole cap range the plate sets: nothing escapes.
    let frame = Frame::new(2_048);
    for cap in [8.0, 12.5, 13.5, 14.0, 17.0, 25.0, 60.0] {
        let stroke = text_stroke(cap, frame);
        assert!(
            (HAIRLINE_BAND.0..=TYPE_CEILING).contains(&stroke),
            "type at cap {cap} strokes {stroke} px"
        );
    }
    // …and the two exempt marks really are the two heaviest things drawn.
    let heaviest_hairline = HAIRLINES
        .iter()
        .map(|(_, width)| *width)
        .fold(0.0_f64, f64::max);
    for (_, width) in HEAVY_LINES {
        assert!(width > heaviest_hairline);
    }
}

/// Every closed shape on the plate is **one contour, stroked closed**
/// (§11.3.1).
///
/// The `debug_assert!`s in `ring_path` and `polyline_path` make the class
/// unrepresentable in a test build, and [`proof`] renders the whole sheet in
/// one, so the rings, the limb, the cartouche and the open circles are all
/// exercised by the mere fact that this suite passes. What that does *not*
/// cover is the producer: `is_ring` compares exactly, so a circle whose last
/// point is `polar(c, r, τ)` rather than `polar(c, r, 0)` misses closure by an
/// ulp and would be routed to `polyline_path` instead. This checks the
/// producer.
///
/// Mutation: building [`circle_ring`] from
/// `canvas::arc_points(centre, radius, 0.0, TAU)` — the obvious spelling —
/// fails at the *first* radius, with `radius 0.5 flattened to 6 points`,
/// because that helper's segment count collapses on a sub-pixel circle; at the
/// radii where it does produce enough points the `is_ring` assertion is what
/// fires, on two points that print identically and differ in the last bit.
/// Either way every circle on the plate would be stroked open with two caps at
/// its seam.
#[test]
fn every_circle_the_plate_draws_is_an_exact_ring() {
    for radius in [0.5, 1.2, 1.85, 2.9, 6.6, 15.5, 40.0, 190.5, 762.0, 3_048.0] {
        let ring = circle_ring(Point::new(1_024.0, 950.0), radius);
        assert!(
            crate::canvas::is_ring(&ring),
            "a circle of radius {radius} is not a ring: first {:?}, last {:?}",
            ring.first(),
            ring.last()
        );
        assert!(
            ring.len() >= 9,
            "radius {radius} flattened to {} points",
            ring.len()
        );
        // …and it really is a circle: every vertex is on it.
        for point in &ring {
            let distance = Point::new(1_024.0, 950.0).distance(*point);
            assert!(
                (distance - radius).abs() < 1e-9,
                "radius {radius}: a vertex sits at {distance}"
            );
        }
        assert!(ring_path(&ring).is_some());
    }
}

/// §7.8's **entropy comb**: 512 teeth, driven by the entropy curve, with a
/// floor so a low-entropy stretch reads as a short tooth rather than a gap.
///
/// Review F4: three mutations — swapping the comb's signal for
/// `0.5·(1 + sin 17t)`, zeroing [`limb::COMB_FLOOR`], and deleting
/// [`draw_comb`] outright — each left the whole suite green. `COMB_TEETH` was
/// pinned; the comb's **data source**, its **floor** and its **existence**
/// were not, and the switch from the tone field to the entropy curve is this
/// plate's own headline change to the mark.
///
/// The data source is the one that matters. §7.8 calls it an *entropy* comb;
/// the tone field folds in the byte class and the instruction packing, so a
/// comb driven by it would report the plate's own art direction back to the
/// reader as a measurement. The two are distinguishable because they disagree:
/// over the sample the tone field and the normalised entropy differ at nearly
/// every tooth, and a comb reading the wrong one is a comb reading a different
/// signal.
///
/// **Review R2**: excluding the tone field excluded one wrong answer and not
/// the class of them. Round 1's `0.5·(1 + sin 17t)` mutation still passed —
/// an arbitrary function of `t` differs from the tone field too, and spends
/// the unit interval too. What the test was missing is that a *reading*
/// changes when the thing read changes, so the comb is now driven twice with
/// the same entropy distribution permuted, and has to follow it.
///
/// Mutations, all five verified: driving the comb from the tone field fails
/// with `the comb does not follow the entropy curve: 0.00 mean absolute
/// difference`; **`0.5·(1 + sin 17t)` fails with `252 teeth did not follow the
/// entropy curve when its high quarter moved — the comb is drawing a pattern,
/// not reading the file`**; reading the curve at a fixed offset
/// (`axis.offset_of(0.5)`) fails with the same message; zeroing
/// `limb::COMB_FLOOR` fails with `the shortest tooth is 0.0000 R, so a
/// low-entropy stretch is a gap in the comb rather than a short tooth`;
/// deleting `draw_comb` fails with `the comb annulus holds 0 pixels of ink`.
///
/// **An observation, not a defect** (review §4b): on a code-dominated subject
/// the comb is close to *saturated* — on `ls` the median tooth reaches 24.0 px
/// of a 25.9 px maximum — so it reads as a near-uniform hatch band rather than
/// as a comb. That follows from stretching entropy against its own p5/p95 and
/// then resampling on an axis that already gives code some 85% of its range,
/// and it is truthful; it is recorded under the plate's Bandwidth line.
#[test]
fn the_comb_reads_the_entropy_curve_and_reaches_the_sheet() {
    let features = sample();
    let sky = Sky::build(features, &RenderOpts::new(2_048, true)).expect("a sky");
    assert_eq!(sky.comb.len(), limb::COMB_TEETH);
    assert_eq!(limb::COMB_TEETH, 512, "§7.8 fixes the tooth count");

    // 1. The signal is the entropy curve and not the tone field. Both are
    //    read at the same axis positions, so any difference is the source.
    let tone: Vec<f64> = (0..limb::COMB_TEETH)
        .map(|index| {
            #[allow(clippy::cast_precision_loss)]
            let t = (index as f64 + 0.5) / (limb::COMB_TEETH as f64);
            sky.field.at(t)
        })
        .collect();
    #[allow(clippy::cast_precision_loss)]
    let difference = sky
        .comb
        .iter()
        .zip(&tone)
        .map(|(comb, tone)| (comb - tone).abs())
        .sum::<f64>()
        / (limb::COMB_TEETH as f64);
    eprintln!("orrery comb: {difference:.3} mean absolute difference from the tone field");
    assert!(
        difference > 0.10,
        "the comb does not follow the entropy curve: {difference:.2} mean absolute difference"
    );

    // 1b. **And it is this subject's entropy, not some other signal** —
    //     review R2. Excluding the tone field excludes one wrong answer; the
    //     round-1 mutation that replaced the comb with `0.5(1 + sin 17t)`
    //     still passed everything above, because an arbitrary function of `t`
    //     also differs from the tone field and also spends the unit interval.
    //
    //     What separates a *reading* from a *pattern* is that a reading
    //     changes when the thing read changes. So: one axis, and two entropy
    //     curves that are **the same multiset of windows in a different
    //     order** — the high quarter moved from the file's second quarter to
    //     its third. The comb must fall over the one and rise over the other
    //     and hold still in the first and last quarters.
    //
    //     Permuting rather than editing matters: the design stretches entropy
    //     against its own p5/p95 (§7.4.3), so raising one quarter rescales the
    //     whole comb and every tooth moves for a legitimate reason. A
    //     permutation leaves the distribution — and so the stretch —
    //     identical, and isolates *where* the curve is read.
    //
    //     No function of `t` alone can pass this, which is review R2's
    //     mutation; neither can a comb that reads the curve at the wrong
    //     offset, since the axis is weighted and `offset_of(t)` is not
    //     `t · file_size`.
    let file_size = 4_u64 << 20;
    let axis = project::axis(&[], file_size);
    let windows = 512_usize;
    #[allow(clippy::cast_possible_truncation)]
    let curve = |high: core::ops::Range<usize>| EntropyCurve {
        window: (file_size / windows as u64) as u32,
        values_q: (0..windows)
            .map(|w| if high.contains(&w) { 3_900 } else { 2_048 })
            .collect(),
    };
    let before = tone::entropy_comb(&axis, &curve(windows / 4..windows / 2), limb::COMB_TEETH);
    let after = tone::entropy_comb(
        &axis,
        &curve(windows / 2..windows * 3 / 4),
        limb::COMB_TEETH,
    );
    let quarter = |n: u64| file_size * n / 4;
    let (mut rose, mut fell, mut held, mut wrong) = (0_u32, 0_u32, 0_u32, Vec::new());
    for index in 0..limb::COMB_TEETH {
        #[allow(clippy::cast_precision_loss)]
        let t = (index as f64 + 0.5) / (limb::COMB_TEETH as f64);
        let offset = axis.offset_of(t);
        let delta = after[index] - before[index];
        // A tooth within one window of a quarter boundary may read either
        // side, so the claim is made over the interior of each quarter.
        let margin = file_size / windows as u64;
        if (quarter(1) + margin..quarter(2) - margin).contains(&offset) {
            fell += 1;
            if delta > -0.5 {
                wrong.push((index, offset, delta));
            }
        } else if (quarter(2) + margin..quarter(3) - margin).contains(&offset) {
            rose += 1;
            if delta < 0.5 {
                wrong.push((index, offset, delta));
            }
        } else if offset < quarter(1) - margin || offset > quarter(3) + margin {
            held += 1;
            if delta.abs() > 1e-12 {
                wrong.push((index, offset, delta));
            }
        }
    }
    eprintln!(
        "orrery comb responsiveness: {rose} teeth rose over the moved-to quarter, {fell} fell \
         over the moved-from one, {held} held elsewhere, {} disagreed",
        wrong.len()
    );
    assert!(
        rose > 100 && fell > 100 && held > 200,
        "the probe covers {rose} / {fell} / {held} teeth, which is not the whole comb"
    );
    assert!(
        wrong.is_empty(),
        "{} teeth did not follow the entropy curve when its high quarter moved — the comb is \
         drawing a pattern, not reading the file. First three: {:?}",
        wrong.len(),
        &wrong[..wrong.len().min(3)]
    );

    // …and it is normalised entropy, so it spends the unit interval.
    let peak = sky.comb.iter().copied().fold(0.0_f64, f64::max);
    let trough = sky.comb.iter().copied().fold(f64::MAX, f64::min);
    assert!(
        (0.0..=1.0).contains(&trough) && peak <= 1.0 && peak - trough > 0.25,
        "the comb spans {trough:.2}..{peak:.2}, which is not a curve"
    );

    // 2. The floor: no tooth is a gap.
    let shortest = sky
        .comb
        .iter()
        .map(|tooth| {
            limb::COMB_FLOOR + (limb::COMB_REACH - limb::COMB_FLOOR) * tooth.clamp(0.0, 1.0)
        })
        .fold(f64::MAX, f64::min);
    assert!(
        shortest >= limb::COMB_FLOOR - 1e-12 && limb::COMB_FLOOR > 0.0,
        "the shortest tooth is {shortest:.4} R, so a low-entropy stretch is a gap in the comb \
         rather than a short tooth"
    );

    // 3. It reaches the sheet: the annulus between the star field and the limb
    //    holds ink (857 px on this sample), and it holds it all the way round.
    let pixmap = proof();
    let size = 512_i32;
    let frame = Frame::new(512);
    let paper_red = pixmap.pixels()[3 * 512 + 3].demultiply().red();
    let mut inked = 0_u32;
    let mut sectors = [0_u32; 12];
    for y in 0..size {
        for x in 0..size {
            let pixel = pixmap.pixels()[(y * size + x) as usize].demultiply();
            if u32::from(pixel.red()) + 10 > u32::from(paper_red) {
                continue;
            }
            let (dx, dy) = (
                f64::from(x) + 0.5 - frame.centre.x,
                f64::from(y) + 0.5 - frame.centre.y,
            );
            let radius = (dx * dx + dy * dy).sqrt() / frame.radius;
            // Stop short of the limb's inner ring: at 512² that ring is a
            // 0.17 px hairline whose anti-aliasing spreads over ~2 px, which
            // is 642 pixels of ink in this band on its own — enough to make
            // the assertion below pass with no comb at all. Measured, not
            // assumed: deleting `draw_comb` left 642 px here before the band
            // was narrowed, against 1,499 with the comb.
            if !(COMB_INNER..LIMB_INNER - 0.012).contains(&radius) {
                continue;
            }
            inked += 1;
            let turn = (libm::atan2(dy, dx) / TAU + 0.25).rem_euclid(1.0);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let sector = ((turn * 12.0) as usize).min(11);
            sectors[sector] += 1;
        }
    }
    eprintln!("orrery comb: {inked} px of ink in the annulus, by twelfth {sectors:?}");
    assert!(inked > 500, "the comb annulus holds {inked} pixels of ink");
    assert!(
        sectors.iter().all(|count| *count > 0),
        "the comb leaves a bare arc: {sectors:?}"
    );
}

/// §7.8's **accent star**: eight rays at the entry point, the plate's only
/// accent, suppressed for `format == Raw` or `entry_va == 0`.
///
/// Review F5: cutting the ray count to four and deleting [`draw_entry`]
/// outright both left the whole suite green, and the suppression rule was
/// unasserted. It matters more than the other undefended marks for §11.3.1's
/// own reason — the accent is 31 px across at 2048² and 8 px at 512², inside
/// the band the goldens are blind to — and the tapestry has the equivalent
/// test while this plate did not.
///
/// Mutations, all three verified. `for eighth in 0..4` with `TAU/4.0` fails
/// with **`no accent ink on the sheet: 74 px`** — the presence assertion trips
/// before the lobe count does, because four rays are half the accent ink;
/// worth recording, since the obvious expectation is that the ray count is
/// what catches it. Deleting `draw_entry` fails with `no accent ink on the
/// sheet: 0 px`. Dropping the `entry_va != 0` clause fails with `no entry
/// point, and VA 0 is mapped: the sky still claims an entry point` — and only
/// on the third case below, because with sections at 0x1000 the address
/// translates to nothing and the accent is suppressed by accident.
#[test]
fn the_accent_star_has_eight_rays_and_appears_only_at_an_entry_point() {
    let accent = Ink::resolve(
        SketchParams::from_features(sample()),
        crate::seed::LayerNoise::from_u64(0),
    );
    // **Detected by chroma, not by colour distance.** The accent is the only
    // chromatic thing on the sheet — the paper and the ink are near-neutral
    // warms and the accent carries four times their chroma (`ink::ACCENT`) —
    // so `red − blue` separates it from both even where a ray covers a quarter
    // of a pixel. A nearest-colour test misses those, and a 0.85 px ray at
    // 2048² is almost entirely partial coverage: a nearest-colour test found
    // 35 pixels where this finds 111, and the ray count was unmeasurable.
    let accent_chroma = {
        let colour = accent.accent;
        #[allow(clippy::cast_possible_truncation)]
        let value = ((colour.red() - colour.blue()) * 255.0).round() as i32;
        value
    };
    let paper_chroma = {
        let colour = accent.paper.to_color();
        #[allow(clippy::cast_possible_truncation)]
        let value = ((colour.red() - colour.blue()) * 255.0).round() as i32;
        value
    };
    let cut = paper_chroma + (accent_chroma - paper_chroma) / 3;
    assert!(
        accent_chroma > paper_chroma + 30,
        "the accent is not chromatic enough to find: {accent_chroma} against the paper's \
         {paper_chroma}"
    );

    let is_accent = |pixmap: &Pixmap, x: u32, y: u32| -> bool {
        let pixel = pixmap.pixels()[(y * pixmap.width() + x) as usize].demultiply();
        i32::from(pixel.red()) - i32::from(pixel.blue()) > cut
    };

    // Accent-chroma pixels and their centroid.
    let accent_pixels = |pixmap: &Pixmap| -> (u32, (f64, f64)) {
        let size = pixmap.width();
        let (mut count, mut sx, mut sy) = (0_u32, 0.0_f64, 0.0_f64);
        for y in 0..size {
            for x in 0..size {
                if is_accent(pixmap, x, y) {
                    count += 1;
                    sx += f64::from(x);
                    sy += f64::from(y);
                }
            }
        }
        let centroid = if count == 0 {
            (0.0, 0.0)
        } else {
            (sx / f64::from(count), sy / f64::from(count))
        };
        (count, centroid)
    };

    // 1. The accent is on the sheet, at 2048² where the mark is 31 px across.
    let big = Orrery
        .render(sample(), &RenderOpts::new(2_048, true))
        .expect("renders")
        .pixmap;
    let (count, centroid) = accent_pixels(&big);
    eprintln!("orrery accent: {count} px of accent chroma, centred at {centroid:?}");
    assert!(count > 80, "no accent ink on the sheet: {count} px");

    // 2. Eight rays: count the angular lobes of accent ink around the mark, at
    //    a radius past the central dot.
    let mut lobes = 0_u32;
    let mut previous = false;
    let mut first = false;
    for step in 0..720 {
        let angle = f64::from(step) * TAU / 720.0;
        // Between the dot (3.4 px) and the short rays' tips (0.58 × 15.5 =
        // 9.0 px), so all eight rays are crossed and the dot is not.
        let radius = 6.5;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let x = (centroid.0 + radius * libm::cos(angle)).round() as u32;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let y = (centroid.1 + radius * libm::sin(angle)).round() as u32;
        let hit = is_accent(&big, x, y);
        if step == 0 {
            first = hit;
        }
        if hit && !previous {
            lobes += 1;
        }
        previous = hit;
    }
    // A lobe straddling angle 0 is counted once, not twice.
    if first && previous {
        lobes -= 1;
    }
    eprintln!("orrery accent: {lobes} rays at radius 6.5 px");
    assert_eq!(
        lobes, 8,
        "the accent star has {lobes} rays, not the eight §7.8 specifies"
    );

    // 3. Suppressed for `entry_va == 0` and for `Raw`, which is §7.8's rule and
    //    the tapestry's own `the_entry_marker_is_drawn_only_when_there_is_an_entry`.
    // The third case is the one §7.3.7 records for the tapestry's equivalent
    // marker: **`entry_va == 0` only matters when VA 0 is file-backed.** With
    // sections starting at 0x1000 the address translates to nothing and the
    // accent is suppressed by accident; a shared object whose first section
    // sits at VA 0 is the case that puts the mark 144 MB into the file, and it
    // is the only one where the guard is load-bearing.
    for (name, mutate) in [
        (
            "no entry point",
            Box::new(|f: &mut Features| f.input.entry_va = 0) as Box<dyn Fn(&mut Features)>,
        ),
        (
            "raw salvage",
            Box::new(|f: &mut Features| f.input.format = BinaryFormat::Raw),
        ),
        (
            "no entry point, and VA 0 is mapped",
            Box::new(|f: &mut Features| {
                f.input.entry_va = 0;
                for section in &mut f.container.sections {
                    section.va -= 0x1000;
                }
                for function in &mut f.code.functions {
                    function.entry_va -= 0x1000;
                    for range in &mut function.ranges {
                        range.0 -= 0x1000;
                    }
                }
                for thunk in &mut f.code.thunks {
                    thunk.va -= 0x1000;
                }
            }),
        ),
    ] {
        let mut features = features_for(Subject::default());
        mutate(&mut features);
        let stats = describe(&features, &RenderOpts::new(2_048, true)).expect("describes");
        assert!(!stats.entry, "{name}: the sky still claims an entry point");
        let pixmap = Orrery
            .render(&features, &RenderOpts::new(2_048, true))
            .expect("renders")
            .pixmap;
        let (count, _) = accent_pixels(&pixmap);
        assert!(
            count == 0,
            "{name}: a sidecar with no entry point drew an accent anyway ({count} px)"
        );
    }
}

/// **A 512² pixel golden cannot see this** (§11.3.1, §11.8.1's last rule), so
/// it is measured directly: a star sits in a ground-coloured **reserve**, and
/// the reserve is what keeps it crisp inside the Milky Way.
///
/// The measurement is on the ink itself rather than on the picture: a
/// magnitude-VII dot at 2048² is 2.4 px across and its reserve a 5.8 px disc,
/// and at 512² the whole thing is 1.5 px — invisible to the fast golden and
/// nearly invisible to the 2048² one, which is exactly the class of defect
/// §11.3.1 records the goldens missing twice.
///
/// So: draw one star into a deliberately *dark* field and check the annulus
/// between the dot and the reserve is lighter than the field around it.
///
/// Mutation: deleting the reserve fill from [`draw_stars`] fails with
/// `the reserve is not lighter than the field: 33 against 33` — the star and
/// the nebulosity become one blot.
#[test]
fn a_star_is_cut_into_a_reserve_of_ground() {
    let mut canvas = Canvas::new(128).expect("a canvas");
    let inkset = Ink::resolve(
        SketchParams::from_features(sample()),
        crate::seed::LayerNoise::from_u64(1),
    );
    // A dark field, so the reserve has something to be lighter than.
    canvas.fill(inkset.ink);
    let frame = Frame {
        size: 128.0,
        scale: 1.0,
        centre: Point::new(64.0, 64.0),
        radius: 64.0,
    };
    let star = Star {
        function: 0,
        brightness: 1.0,
        magnitude: sky::MAGNITUDES - 1,
        at: (0.0, 0.0),
    };
    let sky = Sky {
        axis: project::axis(&[], 1_024),
        projection: project::projection(
            crate::field::noise::Noise::from_u64(1),
            crate::field::noise::Curl {
                displacement: 0.0,
                ..WARP
            },
        ),
        field: tone::ToneField::build(&project::axis(&[], 1_024), &[], &EntropyCurve::empty(), &[]),
        stars: vec![star],
        stars_capped: false,
        thunks: Vec::new(),
        figures: Vec::new(),
        labels_capped: false,
        stipple: (0, 0, 0),
        entry: None,
        sections: Vec::new(),
        comb: Vec::new(),
    };
    draw_stars(&mut canvas, &sky, &inkset, frame);

    let luma = |x: u32, y: u32| -> u32 {
        let pixel = canvas.pixmap().pixels()[(y * 128 + x) as usize].demultiply();
        (u32::from(pixel.red()) * 2126
            + u32::from(pixel.green()) * 7152
            + u32::from(pixel.blue()) * 722)
            / 10_000
    };
    let dot = luma(64, 64);
    // The reserve's annulus: the dot is 1.2 px and the reserve 2.85, so 2 px
    // out is reserve and 8 px out is field.
    let reserve = luma(64 + 2, 64);
    let field = luma(64 + 8, 64);
    assert!(
        reserve > field + 40,
        "the reserve is not lighter than the field: {reserve} against {field}"
    );
    assert!(
        dot < reserve,
        "the star is not darker than its own reserve: {dot} against {reserve}"
    );
}

/// The stipple is written to the pixmap with **bilinear sub-pixel coverage**,
/// not stroked and not written 1×1 (§7.8).
///
/// > a stroked 0.5 px circle is a grey smudge and a 1×1 write aliases into rows
///
/// The property that distinguishes the three: a splat at a sub-pixel position
/// deposits its ink across the four pixels it touches, in the four bilinear
/// weights, and moving the point by a tenth of a pixel moves the ink. A 1×1
/// write does not move at all until the point crosses a pixel boundary.
///
/// Mutation: replacing [`splat_pixmap`] with a rounded 1×1 write fails the
/// *straddling* assertion first — `a straddling splat lit [44] / left: 1,
/// right: 2` — and would then have failed the tenth-of-a-pixel one too.
#[test]
fn the_stipple_lands_with_sub_pixel_coverage() {
    let inkset = Ink::resolve(
        SketchParams::from_features(sample()),
        crate::seed::LayerNoise::from_u64(1),
    );
    let ink_rgb = inkset.ink_rgb;
    let deposit = |x: f64| -> Vec<u32> {
        let mut pixmap = Pixmap::new(8, 8).expect("a pixmap");
        pixmap.fill(tiny_skia::Color::WHITE);
        splat_pixmap(&mut pixmap, x, 4.5, ink_rgb, 1.0);
        pixmap
            .pixels()
            .iter()
            .map(|pixel| 255 - u32::from(pixel.demultiply().red()))
            .collect()
    };
    // On a sample centre, one pixel takes all of it.
    let centred = deposit(4.5);
    assert_eq!(centred.iter().filter(|value| **value > 0).count(), 1);
    // Half a pixel over, two pixels share it evenly.
    let straddling = deposit(4.0);
    let lit: Vec<usize> = straddling
        .iter()
        .enumerate()
        .filter(|(_, value)| **value > 0)
        .map(|(index, _)| index)
        .collect();
    assert_eq!(lit.len(), 2, "a straddling splat lit {lit:?}");
    assert!(straddling[lit[0]].abs_diff(straddling[lit[1]]) <= 1);
    // …and a tenth of a pixel really moves ink, which a 1×1 write does not.
    let a = deposit(4.50);
    let b = deposit(4.60);
    let moved: u32 = a
        .iter()
        .zip(&b)
        .map(|(left, right)| left.abs_diff(*right))
        .sum();
    assert!(moved > 0, "a tenth of a pixel moved {moved} of the ink");
}

// ---------------------------------------------------------------------------
// The projection, re-proofed against the foundation's noise
// ---------------------------------------------------------------------------

/// **§7.8 stage 3's three figures, all three of them** — review F3.
///
/// > four octaves of smooth value noise displacing the square before
/// > projection, ±6% at the longest wavelength, folded (not clamped, not
/// > attenuated) at the boundary.
///
/// The first cut reconciled the amplitude explicitly and dropped the octave
/// count silently: it called `Noise::warp`, which is
/// `a·fbm(2.3, 3) + 0.42a·fbm(6.1, 2)` — five octave draws per axis at 2.3,
/// 4.6, 6.1, 9.2 and 12.2 — and solved `a` so that the longest wavelength
/// measured ±6%. The arithmetic was right and described only the first bundle.
///
/// Now both are constants and both are pinned here. The amplitude is exact,
/// because [`Warp`](crate::field::noise::Warp) is unnormalised precisely so
/// that a plate's constant and the design's sentence are the same number; the
/// realised peaks are measured and printed, because value noise reaches its
/// own bounds only where four lattice corners agree.
///
/// **§7.8's fourth figure — "folding with a 2% window" — is measured here too,
/// and it has come back into range on its own.** The plate reads that phrase
/// as an *outcome* (see `fold_unit` for why), so the outcome is measurable:
/// how far outside the unit square the map carries a point is exactly the
/// width of the band that receives the reflected material. On the fixed field,
/// over the same 300² sweep:
///
/// | stage 3 | fold window | at 2048² |
/// |---|---|---|
/// | `Noise::warp` at 0.105 (first cut) | 0.0884 | 181.1 px |
/// | displacement ladder (round 2) | 0.0457 | 93.6 px |
/// | **the flow (shipped)** | **0.0337** | **69.0 px** |
///
/// The first cut realised 4.4× the design's figure, which is why it recorded
/// the 2% as unreachable; the flow realises 1.7× it. The bound asserted is
/// twice §7.8's 2%, which is a statement that the reading is honest rather
/// than a separator fitted between two measurements — though it does separate
/// them, since both rejected maps exceed it.
///
/// Mutations: setting [`WARP_OCTAVES`] to 5 fails with `the ladder has 5
/// octaves, not the four §7.8 specifies`; setting [`WARP_AMPLITUDE`] to 0.105
/// — the first cut's number, which is right for `Noise::warp` and wrong here —
/// fails with `the longest wavelength's amplitude is 0.1050, not the ±6% §7.8
/// quotes`; and running the flow for **two** units of time instead of one
/// (`h = 2.0 / steps` in `Curl::advect`) is caught by the fold window and by
/// nothing else in this test — peak displacement passes at 0.0988, under the
/// 0.1491 bound, while the window fails with `the fold window is 0.0727 of the
/// square, over twice §7.8's 2%`. That is the mutation the window assertion
/// exists for: a change to the *mechanism* that leaves every declared constant
/// untouched.
#[test]
fn the_warp_ladder_is_the_one_the_design_specifies() {
    // §7.8's two figures, exactly.
    assert_eq!(
        WARP.octaves, 4,
        "the ladder has {} octaves, not the four §7.8 specifies",
        WARP.octaves
    );
    assert!(
        (WARP.displacement - 0.06).abs() < 1e-12,
        "the longest wavelength's amplitude is {:.4}, not the ±6% §7.8 quotes",
        WARP.displacement
    );

    let noise = crate::field::noise::Noise::from_u64(0x4F52_5245_5259_0001);
    let reference = f64::from(REFERENCE_SIZE);
    let frequencies = WARP.frequencies();
    let amplitudes = WARP.amplitudes();
    assert_eq!(frequencies.len(), 4);

    // Every octave's realised peak over a 300 × 300 sweep, beside its nominal
    // amplitude — so a change to the lattice hash that flattened the field
    // would be caught here rather than in a golden.
    let mut report = String::new();
    for (octave, (frequency, amplitude)) in frequencies.iter().zip(&amplitudes).enumerate() {
        let mut peak = 0.0_f64;
        for row in 0..300 {
            for column in 0..300 {
                let (u, v) = (
                    (f64::from(column) + 0.5) / 300.0,
                    (f64::from(row) + 0.5) / 300.0,
                );
                peak = peak.max((amplitude * noise.signed(u * frequency, v * frequency)).abs());
            }
        }
        use core::fmt::Write as _;
        let _ = write!(
            report,
            " [{octave}: f {frequency:.2}, lambda {:.0} px, amp {amplitude:.4} = {:.0} px, \
             realised {:.4}]",
            reference / frequency,
            amplitude * reference,
            peak
        );
        assert!(
            peak > 0.5 * amplitude && peak <= *amplitude,
            "octave {octave} realises {peak:.4} of a nominal {amplitude:.4}"
        );
    }
    eprintln!("orrery warp ladder:{report}");

    // The ladder's shape, so lacunarity and persistence cannot drift apart
    // from the table in `WARP`'s doc comment.
    assert!((WARP.lacunarity - 3.0).abs() < 1e-12);
    assert!((WARP.persistence - 0.62).abs() < 1e-12);
    // Read through a binding so the comparison is evaluated at run time: an
    // assertion the compiler can const-fold is one that can only fail on a
    // recompile, and clippy refuses it outright under `-D warnings`.
    let ladder = WARP;
    assert!(
        ladder.persistence > 1.0 / ladder.lacunarity,
        "persistence {:.3} is at or below equal gradient ({:.3}), which measures as no crinkle \
         at all",
        ladder.persistence,
        1.0 / ladder.lacunarity
    );
    let finest = WARP.finest_wavelength() * reference;
    // The total displacement is **measured**, not summed: the flow map is a
    // composition, not a sum, so the ladder's amplitudes bound the speed and
    // not the distance travelled.
    //
    // The same sweep measures §7.8's **fold window**: how far outside the unit
    // square the flow carries a point is exactly the width of the boundary
    // band that receives the reflected material.
    let mut peak = 0.0_f64;
    let mut window = 0.0_f64;
    for row in 0..300 {
        for column in 0..300 {
            let (u, v) = (
                (f64::from(column) + 0.5) / 300.0,
                (f64::from(row) + 0.5) / 300.0,
            );
            let (wx, wy) = WARP.advect(noise, u, v);
            peak = peak.max(((wx - u) * (wx - u) + (wy - v) * (wy - v)).sqrt());
            window = window
                .max(-wx)
                .max(wx - 1.0)
                .max(-wy)
                .max(wy - 1.0)
                .max(0.0);
        }
    }
    eprintln!(
        "orrery warp: finest wavelength {finest:.0} px, peak displacement {peak:.4} = {:.0} px \
         (Noise::warp at the first cut's 0.105 was 168 px and a nominal total of 0.1491), fold \
         window {:.4} = {:.1} px",
        peak * reference,
        window,
        window * reference
    );
    assert!(
        finest < 60.0,
        "the finest wavelength is {finest:.0} px, so the field is locally affine over an edge a \
         viewer reads as straight"
    );
    // The plate warps *less* in total than the first cut did, which is the
    // half that keeps the composition where it was proofed.
    assert!(peak < 0.1491, "the flow's peak displacement is {peak:.4}");

    // §7.8's **"folding with a 2% window"**, which the plate reads as an
    // outcome rather than as a parameter of the operator (see `fold_unit`).
    // The bound is twice the design's figure — not a separator fitted between
    // two measurements, but the statement that the reading is honest — and it
    // discriminates: on this field the first cut realises 0.0884 and the
    // displacement ladder 0.0457, so both fail it, while the flow realises
    // 0.0337 and §7.8's own number comes back within reach.
    assert!(
        window < 2.0 * 0.02,
        "the fold window is {window:.4} of the square, over twice §7.8's 2% — the sentence is \
         being read as an outcome, so the outcome has to stay near it"
    );

    // §7.8 stage 3's fourth figure, which the flow adds: the **step count**.
    // A fixed count, and above one — one step is the one-shot curl
    // displacement, which is area-preserving only to first order and folds.
    assert_eq!(
        WARP.steps, 8,
        "the flow is integrated in {} steps, not the eight the plate declares",
        WARP.steps
    );
    let integrated = WARP;
    assert!(
        integrated.steps > 1,
        "a single step is a one-shot displacement, not an integrated flow"
    );
}

/// **§7.8's most important single element**, and the acceptance for it:
///
/// > Unwarped, `bat` came out as a dead-straight vertical seam down the middle
/// > of the disc with the top-level Hilbert quadrant edges visible as
/// > rectangles … the **placement** must warp, so stars and stipple move
/// > together and the seam becomes a coastline.
///
/// The seam is a measurable object: at any even Hilbert order the first half
/// of the curve occupies the left half of the square, so the boundary between
/// the file's two halves is the line `x = 0.5`. Under the warp, that line's
/// image is a curve, and "became a coastline" is the statement that its
/// x-coordinate now varies and its arclength exceeds the straight line.
///
/// **This is the *global* half, and it is not the acceptance.** Review F2
/// showed why: σ and an arclength ratio are dominated by the longest
/// wavelength, which translates and bows rather than crinkling, so one long
/// smooth arc satisfies both — and that is exactly what the plate's first cut
/// drew. The acceptance is
/// `a_short_axis_aligned_edge_is_crinkled_and_not_merely_translated`, which
/// measures the bow over 60 px windows. This test stays because the two say
/// different things: the seam has to move *and* it has to crinkle, and a
/// ladder that only crinkled would leave the fold's boundary running down the
/// middle of the disc in a straight line with a fuzzy edge.
///
/// **The two halves moved in opposite directions when the warp became a flow,
/// and that is the F2 point restated as a measurement.** The displacement
/// ladder measured σ 0.0122 and an arclength ratio of 1.049; the flow measures
/// **σ 0.0084 and a ratio of 1.161** (both printed every run, against the
/// unwarped 0.0000 and 1.000). So the flow *translates* the seam less in bulk
/// and *lengthens* it half again as much — which is what bending rather than
/// sliding looks like, and it is why the arclength ratio is the half of this
/// test worth reading.
///
/// σ 0.0084 clears its 0.008 threshold by 5%, and that is left standing rather
/// than re-based: the seed is fixed, so the figure cannot flake, and widening
/// a threshold because the mechanism improved on the axis that matters is how
/// a test stops discriminating. The threshold that does the work here is the
/// ratio's, at 1.03 against a measured 1.161.
///
/// Mutation: attenuating the warp to zero — the unwarped plate — fails with
/// `the seam's x-coordinate varies by 0.0000 of the square, wanted over 0.008`
/// and `the seam is 0.999 times as long as the straight line`.
#[test]
fn the_warp_turns_the_folds_straight_seam_into_a_coastline() {
    let noise = crate::field::noise::Noise::from_u64(0x4F52_5245_5259_0001);
    let projection = project::projection(noise, WARP);
    let flat = project::projection(
        noise,
        crate::field::noise::Curl {
            displacement: 0.0,
            ..WARP
        },
    );

    let seam = |projection: &Projection| -> (f64, f64) {
        let mut xs = Vec::with_capacity(1_024);
        for step in 0..1_024 {
            let v = (f64::from(step) + 0.5) / 1_024.0;
            xs.push(projection.warp_point(0.5, v));
        }
        let mean: f64 = xs.iter().map(|point| point.0).sum::<f64>() / 1_024.0;
        let variance: f64 = xs
            .iter()
            .map(|point| (point.0 - mean) * (point.0 - mean))
            .sum::<f64>()
            / 1_024.0;
        let length: f64 = xs
            .windows(2)
            .map(|pair| {
                let (dx, dy) = (pair[1].0 - pair[0].0, pair[1].1 - pair[0].1);
                (dx * dx + dy * dy).sqrt()
            })
            .sum();
        (variance.sqrt(), length)
    };

    let (warped_sigma, warped_length) = seam(&projection);
    let (flat_sigma, flat_length) = seam(&flat);
    eprintln!(
        "orrery seam: sigma {warped_sigma:.4} (flat {flat_sigma:.4}), length ratio {:.3}",
        warped_length / flat_length
    );
    assert!(
        warped_sigma > 0.008,
        "the seam's x-coordinate varies by {warped_sigma:.4} of the square, wanted over 0.008"
    );
    assert!(
        warped_length / flat_length > 1.03,
        "the seam is {:.3} times as long as the straight line",
        warped_length / flat_length
    );
    assert_eq!(
        flat_sigma.to_bits(),
        0.0_f64.to_bits(),
        "the control is not flat"
    );
}

/// **The warp is applied to the placement**, which is the variant §7.8
/// specifies and the one review F1 found unguarded.
///
/// > Warping only the density *sample* does not fix it (stars stay put and the
/// > seam survives); the **placement** must warp, so stars and stipple move
/// > together and the seam becomes a coastline.
///
/// Deleting `self.warp_point(u, v)` from `Projection::place` — the only line
/// that makes the plate obey that sentence, and the only path any mark takes —
/// left **46 + 7 tests green** before this test existed. The two warp tests
/// call `Noise::warp`/`warp_point` directly and never go through `place`, and
/// `every_mark_passes_through_the_same_four_stages` compares `place` against
/// itself, so it is self-consistent under the mutation.
///
/// The guard is `Projection::place_unwarped`, which exists only to be the
/// control: the warped placement must differ from the unwarped one by a
/// measurable amount, everywhere, and the marks the plate actually draws must
/// have moved.
///
/// Mutation: deleting the `warp_point` call from `place` fails with
/// `the placement is not warped: median displacement 0.0000 of the disc
/// radius`.
#[test]
fn the_warp_moves_the_placement_and_not_only_the_density() {
    let noise = crate::field::noise::Noise::from_u64(0x4F52_5245_5259_0001);
    let projection = project::projection(noise, WARP);

    let mut displacements = Vec::with_capacity(4_000);
    for step in 0..4_000_u64 {
        let t = (step as f64 + 0.5) / 4_000.0;
        // The same axis position and the same sub-cell jitter through both,
        // so the only difference between them is stage 3.
        let jitter = sky::cell_jitter(crate::seed::LayerNoise::from_u64(3), step);
        let warped = projection.place(t, jitter);
        let plain = projection.place_unwarped(t, jitter);
        let (dx, dy) = (warped.0 - plain.0, warped.1 - plain.1);
        displacements.push((dx * dx + dy * dy).sqrt());
    }
    displacements.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    let median = displacements[displacements.len() / 2];
    let smallest = displacements[0];
    eprintln!(
        "orrery placement warp: median {median:.4} of the disc radius, smallest {smallest:.4}, \
         largest {:.4}",
        displacements[displacements.len() - 1]
    );
    assert!(
        median > 0.02,
        "the placement is not warped: median displacement {median:.4} of the disc radius"
    );
    // …and no mark is left where the unwarped fold would have put it, which is
    // the half a median cannot see.
    assert!(
        smallest > 1e-6,
        "some marks are placed unwarped: smallest displacement {smallest:.6}"
    );

    // The marks the plate really draws moved too, not just a synthetic sweep.
    let sky = Sky::build(sample(), &RenderOpts::new(2_048, true)).expect("a sky");
    assert!(!sky.stars.is_empty());
    let frame = Frame::new(2_048);
    let moved: Vec<f64> = sky
        .stars
        .iter()
        .map(|star| {
            let jitter = sky::cell_jitter(
                crate::seed::LayerNoise::from_u64(0),
                u64::from(star.function),
            );
            let plain = sky
                .projection
                .place_unwarped(axis_position(star, &sky), jitter);
            frame.map(star.at).distance(frame.map(plain))
        })
        .collect();
    let far = moved.iter().filter(|d| **d > 4.0).count();
    assert!(
        far * 10 > moved.len() * 9,
        "only {far} of {} stars moved more than 4 px at 2048²",
        moved.len()
    );
}

/// The axis position a star was placed from, recovered for the control above.
fn axis_position(star: &Star, sky: &Sky) -> f64 {
    // `Sky` does not keep it, so recompute from the same source `sky::stars`
    // used: the star's own function, through the same address map and axis.
    let features = sample();
    let map = crate::address::AddressMap::from_sections(&features.container.sections);
    let function = &features.code.functions[star.function as usize];
    let offset = map
        .file_off(function.entry_va)
        .expect("the sample's functions are file-backed");
    sky.axis.at(offset)
}

/// **§7.8's acceptance for the warp, measured locally** — review F2.
///
/// > the **placement** must warp, so stars and stipple move together and the
/// > seam becomes a coastline
///
/// The plate's first cut asserted this with two *global* statistics of the
/// seam — `σ(x) > 0.012` and an arclength ratio `> 1.02` — and both are
/// satisfied by one long smooth arc, which is what the render was. A warp
/// whose finest octave is 168 px is locally affine below ~84 px, and an affine
/// map takes a straight line to a straight line, so the order-12 fold's
/// axis-aligned boundaries survived as visibly straight edges in the
/// nebulosity.
///
/// So the acceptance is local: the **bow** of a short axis-aligned segment,
/// measured in disc space where it is drawn. Sixty pixels at 2048² is under
/// half the shortest straight run the review counted, so a warp that bows a
/// 60 px edge cannot leave a 40 px run straight.
///
/// **Every rejected map is kept in the suite as a control** (§11.8.1 rule 1),
/// so the four numbers this test quotes are re-measured on every run rather
/// than remembered:
///
/// * **no warp at all** — the floor, which is not zero because Shirley–Chiu
///   bows a straight line on its own;
/// * **`Noise::warp` at 0.105** — the first cut, the render the review found
///   rectangles in;
/// * **the displacement ladder** — round 2's `Warp` at lacunarity 3,
///   persistence 0.48. It bows a 60 px edge four times as far as the first cut
///   and was rejected anyway, because a displacement warp buys that bend by
///   **folding**: `det J < 0` on 6.27% of the square. See
///   `the_warp_never_folds_the_square_over_itself`, which is the guard, and
///   note that the flow bows *further* than it did with no folding at all.
///
/// Mutation: reverting the plate to `Noise::warp` at 0.105 fails with the
/// first-cut row's own number, and reverting to the displacement ladder fails
/// with its own. All three are printed beside the shipped figure every run.
#[test]
fn a_short_axis_aligned_edge_is_crinkled_and_not_merely_translated() {
    use crate::field::noise::{fold_unit, Noise};

    let noise = Noise::from_u64(0x4F52_5245_5259_0001);
    let radius_px = f64::from(REFERENCE_SIZE) * STAR_FIELD;
    let length = 60.0 / f64::from(REFERENCE_SIZE);

    // Median bow and share-under-2px for whichever ladder is under test.
    let measure = |warp: &dyn Fn(f64, f64) -> (f64, f64)| -> (f64, f64) {
        let mut bows = Vec::with_capacity(1_600);
        for row in 0..40 {
            for column in 0..40 {
                let x = 0.06 + 0.88 * (f64::from(column) + 0.5) / 40.0;
                let y = 0.06 + 0.85 * (f64::from(row) + 0.5) / 40.0;
                // A vertical segment in the fold's own coordinates, which is
                // what a lattice boundary is.
                let points: Vec<(f64, f64)> = (0..=16)
                    .map(|step| {
                        let along = f64::from(step) / 16.0;
                        let (u, v) = warp(x, y + length * along);
                        crate::field::sky::to_disc(u, v)
                    })
                    .collect();
                let (ax, ay) = points[0];
                let (bx, by) = points[16];
                let (dx, dy) = (bx - ax, by - ay);
                let chord = (dx * dx + dy * dy).sqrt();
                if chord < 1e-9 {
                    continue;
                }
                let worst = points[1..16]
                    .iter()
                    .map(|p| ((p.0 - ax) * dy - (p.1 - ay) * dx).abs() / chord)
                    .fold(0.0_f64, f64::max);
                bows.push(worst * radius_px);
            }
        }
        bows.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
        #[allow(clippy::cast_precision_loss)]
        let under_two = bows.iter().filter(|b| **b < 2.0).count() as f64 / bows.len() as f64;
        (bows[bows.len() / 2], under_two * 100.0)
    };

    let none = measure(&|x, y| (x, y));
    let first_cut = measure(&|x, y| {
        let (wx, wy) = noise.warp(x, y, 0.105);
        (fold_unit(wx), fold_unit(wy))
    });
    let displacement_ladder = measure(&|x, y| {
        let (wx, wy) = ROUND_TWO_LADDER.displace(noise, x, y);
        (fold_unit(wx), fold_unit(wy))
    });
    let shipped = measure(&|x, y| project::projection(noise, WARP).warp_point(x, y));

    eprintln!(
        "orrery straightness, median bow of a 60 px axis-aligned edge / share under 2 px: \
         none {:.2} px / {:.1}%, first cut (Noise::warp 0.105) {:.2} px / {:.1}%, displacement \
         ladder {:.2} px / {:.1}%, shipped flow {:.2} px / {:.1}%",
        none.0,
        none.1,
        first_cut.0,
        first_cut.1,
        displacement_ladder.0,
        displacement_ladder.1,
        shipped.0,
        shipped.1
    );

    assert!(
        shipped.0 > 2.5 && shipped.1 < 25.0,
        "a 60 px edge bows {:.2} px, and {:.1}% of them bow under 2 px — the warp is translating \
         the fold's boundaries rather than crinkling them",
        shipped.0,
        shipped.1
    );
    // The controls, so the threshold above is known to discriminate rather
    // than hoped to.
    assert!(
        shipped.0 > 3.0 * first_cut.0,
        "the flow bows {:.2} px against the first cut's {:.2} px, which is not the improvement \
         this test is here to hold",
        shipped.0,
        first_cut.0
    );
    // …and the flow crinkles *harder* than the folding map it replaced, which
    // is the claim that made replacing it worth doing rather than a retreat.
    assert!(
        shipped.0 > displacement_ladder.0,
        "the flow bows {:.2} px against the displacement ladder's {:.2} px, so the \
         area-preserving map bought its injectivity by giving up the crinkle",
        shipped.0,
        displacement_ladder.0
    );
    assert!(none.0 < 0.5, "the no-warp control bows {:.2} px", none.0);
}

/// Round 2's displacement ladder, kept as a live control.
///
/// It is not dead code and it is not history: two tests measure the shipped
/// flow against it — this one for the bow and
/// `the_warp_never_folds_the_square_over_itself` for `det J` — and both are
/// reasons the flow replaced it.
const ROUND_TWO_LADDER: crate::field::noise::Warp = crate::field::noise::Warp {
    amplitude: WARP_AMPLITUDE,
    frequency: WARP_FREQUENCY,
    lacunarity: WARP_LACUNARITY,
    persistence: 0.48,
    octaves: WARP_OCTAVES,
};

/// **The map must not fold over itself**, because §7.8's premise is that a
/// mark's position comes from its address:
///
/// > file offset → axis position → Hilbert fold → warp → disc
///
/// A map that is not injective breaks that chain — two offsets land on the
/// same point and the picture stops being a reading of the file. Nothing
/// guarded it until this test: the plate shipped a displacement warp whose
/// Jacobian determinant was **negative on 6.27% of the square**, 37 times the
/// first cut's 0.17%, and 51 + 7 tests were green.
///
/// The second consequence is visible rather than semantic. Where `det J → 0`
/// the pushforward density diverges, so a *featureless* uniform source
/// acquires a filament network of its own — measured on the displacement
/// ladder at **58.8% of the structural variance at 33 px** on `bat`, i.e. the
/// plate's finest band was drawing the warp seed rather than the bytes
/// (§7.2.1 corollary 1, the rule the tapestry's byte-alignment ripple was
/// retired under). `sd(ln|det J|)` below is that modulation's amplitude: the
/// pushforward density is exactly `1/|det J|` times the source's.
///
/// **What is measured is stage 3 before the boundary reflection.**
/// [`fold_unit`](crate::field::noise::fold_unit) is a deliberate two-to-one
/// map at the rim — that is what makes the edge read as the rim of a Milky Way
/// rather than a cut — so a `det J` taken through it would report the plate's
/// own intent as a defect. `Projection::unfolded` is the map that must be
/// injective.
///
/// Two controls, both live, and both fold:
///
/// * **round 2's displacement ladder** — the map this replaced;
/// * **the one-shot curl**, `Curl { steps: 1 }`. This is the important one. A
///   curl velocity *added* rather than integrated is area-preserving only to
///   first order, and at the amplitude a plate needs that is nowhere near
///   enough: it folds on **5.91%** of the square against the displacement
///   ladder's 6.16%, and reaches `det J` −12.94 against the ladder's −1.77.
///   Being divergence-free buys essentially nothing on its own —
///   **integrating the flow is what fixes this**, and this control is what
///   says so. (The two rows swap order on other seeds: on `bat`'s the one-shot
///   curl folds 6.59% against 6.27%. They are the same size, which is the
///   point; the assertion is written to that and not to which is larger.)
///
/// Mutation: `WARP_STEPS` at 2 fails with `the warp folds on 0.12% of the
/// square under the fixed seed`; at 1 with 5.91%. The displacement ladder is
/// not reachable as a mutation — `Projection` holds a `Curl` and would not
/// compile — so it is measured live as a control row instead, at 6.16%.
#[test]
fn the_warp_never_folds_the_square_over_itself() {
    use crate::field::noise::{Curl, Noise};

    // The review's own method: `det J` by central differences on a grid of the
    // unit square. `h` is the review's 1/4096 so the numbers are comparable —
    // it is fine enough here, though a coarser one has error of its own and
    // will report folding for a map that has none.
    let survey = |name: &str, map: &dyn Fn(f64, f64) -> (f64, f64)| -> (f64, f64, f64) {
        let h = 1.0 / 4096.0;
        let (mut folded, mut lowest, mut logs) = (0_u32, f64::MAX, Vec::with_capacity(25_600));
        for row in 0..160 {
            for column in 0..160 {
                let x = (f64::from(column) + 0.5) / 160.0;
                let y = (f64::from(row) + 0.5) / 160.0;
                let (xr, yr) = map(x + h, y);
                let (xl, yl) = map(x - h, y);
                let (xu, yu) = map(x, y + h);
                let (xd, yd) = map(x, y - h);
                let two = 2.0 * h;
                let det =
                    ((xr - xl) / two) * ((yu - yd) / two) - ((xu - xd) / two) * ((yr - yl) / two);
                folded += u32::from(det < 0.0);
                lowest = lowest.min(det);
                if det > 0.0 {
                    logs.push(libm::log(det));
                }
            }
        }
        let mean = logs.iter().sum::<f64>() / logs.len() as f64;
        let spread =
            (logs.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / logs.len() as f64).sqrt();
        let percent = f64::from(folded) / 256.0;
        eprintln!(
            "orrery fold check, {name}: det J < 0 on {percent:.2}% of the square, lowest \
             {lowest:.4}, sd(ln|det J|) {spread:.4}"
        );
        (percent, lowest, spread)
    };

    // Two fields: the fixed test seed, and the seed a real render would use
    // for `"warp"` on the sample — a map is only injective if it is injective
    // on the field it is actually run with.
    let fixed = Noise::from_u64(0x4F52_5245_5259_0001);
    let features = sample();
    let seeds = PlateSeeds::from_features(ID, features).expect("seeds");
    let subject = Noise::from_seed(&seeds.layer_seed(LAYER_WARP));

    let shipped_fixed = survey("shipped flow, fixed seed", &|x, y| {
        project::projection(fixed, WARP).unfolded(x, y)
    });
    let shipped_subject = survey("shipped flow, the sample's own seed", &|x, y| {
        project::projection(subject, WARP).unfolded(x, y)
    });
    let ladder = survey("round 2's displacement ladder", &|x, y| {
        ROUND_TWO_LADDER.displace(fixed, x, y)
    });
    let one_shot = survey("one-shot curl (steps 1, not integrated)", &|x, y| {
        Curl { steps: 1, ..WARP }.advect(fixed, x, y)
    });

    for (label, measured) in [
        ("the fixed seed", shipped_fixed),
        ("the sample's seed", shipped_subject),
    ] {
        assert!(
            measured.0 <= 0.0,
            "the warp folds on {:.2}% of the square under {label}, so two file offsets land on \
             one point and §7.8's chain from address to position is broken",
            measured.0
        );
        // Zero on a 160² grid is a sample, not a proof; the margin is what
        // makes it a statement about the map. `det J` never comes near zero.
        assert!(
            measured.1 > 0.5,
            "det J falls to {:.4} under {label}, which is within reach of folding",
            measured.1
        );
        // …and the density modulation the Jacobian imposes is small in
        // absolute terms, not merely positive.
        assert!(
            measured.2 < 0.06,
            "the Jacobian modulates the pushforward density by sd(ln) {:.4} under {label}",
            measured.2
        );
    }

    // The controls, so the survey is known to see folding rather than assumed
    // to. Both fold, and the one-shot curl folds *worse* than the displacement
    // ladder it was supposed to improve on.
    assert!(
        ladder.0 > 5.0,
        "the displacement ladder folds on {:.2}% of the square, so this survey is not measuring \
         what it did when the review ran it",
        ladder.0
    );
    assert!(
        one_shot.0 > 0.5 * ladder.0,
        "the one-shot curl folds on {:.2}% against the displacement ladder's {:.2}% — if a curl \
         displacement folded materially less on its own, the integration this plate pays for \
         would not be the thing that fixes it",
        one_shot.0,
        ladder.0
    );
    // And the caustic amplitude, which is the visible half of the same fact.
    assert!(
        shipped_fixed.2 * 4.0 < ladder.2,
        "the flow modulates density by sd(ln|det J|) {:.4} against the ladder's {:.4}",
        shipped_fixed.2,
        ladder.2
    );
}

/// The other half of F2's trade-off: **the warp must not scatter the
/// constellations.**
///
/// The fine octaves that crinkle a boundary also displace marks differentially,
/// and the locality of a call-graph community is what makes a figure a figure
/// rather than a web (§7.8: "a compiler emits a translation unit contiguously,
/// so a call-graph community lands as a compact patch of sky and its figure
/// looks like a figure rather than a web"). So the spectrum is chosen against
/// both, and both are asserted.
///
/// **The measurement corrected an expectation twice, which is why it is
/// here.** First on the displacement ladder: a synthetic 30 px cluster spread
/// by 13% under it against 10% under the first cut's, which looked like a real
/// cost, and on the actual subjects it was not. Then again when the warp
/// became a flow, and this time in the plate's favour — an area-preserving map
/// cannot compress a community, so it cannot crowd one either:
///
/// | subject | first cut | displacement ladder | the flow |
/// |---|---|---|---|
/// | `ls` | — | 4 figures, 2,155 bp | **5, 1,605 bp** |
/// | `kernel32` | 11 | 10, 2,047 bp | **11, 1,540 bp** |
/// | `bat` | 98 | 95, 1,113 bp | **91, 1,096 bp** |
///
/// A community spans 84–156 px, and the octaves that crinkle a 60 px edge
/// average out over that distance while the 890 px and 297 px octaves — which
/// decide the differential at community scale — are unchanged.
///
/// Measured on the twelve-community subject this test uses, and re-measured
/// every run: the flow leaves **12 figures spanning 1206 bp** against the
/// unwarped control's **12 figures spanning 1235 bp**. No merging at all, and
/// the span *contracts* by 2.3%. The displacement ladder it replaced left 8
/// figures spanning 1376 bp on the same subject — an 11% spread and four
/// communities lost — so the bounds below were sized for a cost this map does
/// not impose, and they are left where they are because a bound that only just
/// fits the current map is a bound that will be re-based rather than believed.
///
/// Mutation: `WARP_PERSISTENCE` at 0.95 — a ladder whose fine octaves carry
/// almost the full amplitude — fails with `only 5 figures survive on a
/// twelve-community subject — the warp has dissolved the constellations into
/// fragments the 0.14 R cut then drops`.
#[test]
fn the_warp_does_not_scatter_the_constellations() {
    // A subject with *many* communities, not the default sample: the default
    // makes one figure, and one figure's span is too noisy to hold a ratio
    // against. Twelve chains of six is the same shape the label-cap sweep
    // uses, and it is the population the property is about.
    let crowded = features_for(Subject {
        functions: 72,
        chained: true,
        communities: 12,
        thunks: 0,
        imports: 5,
        ..Subject::default()
    });
    let stats = stats_at(&crowded, 2_048);
    assert!(
        stats.figures >= 6,
        "only {} figures survive on a twelve-community subject — the warp has dissolved the \
         constellations into fragments the 0.14 R cut then drops",
        stats.figures
    );

    // The same sky with no warp at all, as the control.
    let plain = {
        let features = &crowded;
        let seeds = PlateSeeds::from_features(ID, features).expect("seeds");
        let runs = features.bytes.class_map.runs().expect("runs");
        let map = crate::address::AddressMap::from_sections(&features.container.sections);
        let axis = project::axis(&runs, features.input.file_size);
        let flat = project::projection(
            crate::field::noise::Noise::from_seed(&seeds.layer_seed(LAYER_WARP)),
            crate::field::noise::Curl {
                displacement: 0.0,
                ..WARP
            },
        );
        let jitter = seeds.noise(LAYER_JITTER);
        let (stars, _) = sky::stars(features, &map, &axis, &flat, jitter);
        let (figures, _) = build_figures(features, &stars);
        #[allow(clippy::cast_precision_loss)]
        let mean = figures.iter().map(Figure::span).sum::<f64>() / figures.len().max(1) as f64;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let bp = (mean * 10_000.0).round().max(0.0) as u32;
        (figures.len(), bp)
    };

    eprintln!(
        "orrery figures: {} figures spanning {} bp warped, {} figures spanning {} bp unwarped",
        stats.figures, stats.mean_figure_span_bp, plain.0, plain.1
    );
    assert!(
        f64::from(stats.mean_figure_span_bp) < 1.35 * f64::from(plain.1),
        "the warp scattered the figures: mean span {} bp against the unwarped {} bp",
        stats.mean_figure_span_bp,
        plain.1
    );
    // …and it did not dissolve them into fragments either.
    assert!(
        stats.figures <= plain.0 + plain.0 / 2,
        "the warp fragmented the figures: {} against the unwarped {}",
        stats.figures,
        plain.0
    );
}

/// §7.8's fold: **not clamped, not attenuated** — and the rim it leaves,
/// re-measured, because the design's figure does not survive the foundation's
/// warp.
///
/// The band is a *consequence* of the warp amplitude rather than a parameter.
/// **Which reading of "folding with a 2% window" this plate took, and why.**
/// The phrase admits two: an *outcome* (the width of the band that ends up
/// receiving folded material) or a *parameter* (a 2%-wide transition over
/// which the reflection is blended instead of creased). This plate reads it as
/// an outcome, because it sits in the same grammatical slot as "the outermost
/// 11%" two clauses earlier — which is unambiguously a measured band — and
/// because §7.8's *definitional* clause for stage 3 gives the octave count and
/// the amplitude and nothing else. The other reading is a real technique and
/// is not implemented: `field::noise::fold_unit` is a hard reflection.
///
/// The consequence was checked rather than assumed: the radial ink density is
/// flat from `0.60 R` to the limb, so the fold leaves no rim pile-up, and the
/// crease a hard reflection makes is invisible under a stipple.
///
/// §7.8 reports the band as 2% against the prototype's own noise; under this
/// plate's four-octave ladder the measurement is **9.0%** — 5.2% of the
/// square's samples fold, reaching 0.090 inside the boundary. Both numbers are
/// printed on every run.
///
/// The band is asserted rather than merely reported because it is the rim a
/// viewer sees: too shallow and the fold does nothing, too deep and the
/// outer sky is a second copy of the inner one.
///
/// Mutation: replacing [`fold_unit`](crate::field::noise::fold_unit) with a
/// clamp fails with `folded material lands over 0.0000 of the square, so the
/// rim is a pile-up rather than a band` — every displaced point ends on the
/// boundary line itself, which is the hard rim §7.8 rejected.
#[test]
fn the_fold_is_a_textured_band_and_not_a_pile_up() {
    let noise = crate::field::noise::Noise::from_u64(0x4F52_5245_5259_0001);
    let projection = project::projection(noise, WARP);
    let mut deepest = 0.0_f64;
    let mut folded = 0_u32;
    let mut on_the_line = 0_u32;
    let mut total = 0_u32;
    for row in 0..600 {
        for column in 0..600 {
            let (u, v) = (
                (f64::from(column) + 0.5) / 600.0,
                (f64::from(row) + 0.5) / 600.0,
            );
            let (raw_x, raw_y) = noise.warp(u, v, WARP_AMPLITUDE);
            total += 1;
            if !(0.0..=1.0).contains(&raw_x) || !(0.0..=1.0).contains(&raw_y) {
                folded += 1;
                let (fx, fy) = projection.warp_point(u, v);
                // How far inside the boundary the folded material landed.
                let depth = fx.min(fy).min(1.0 - fx).min(1.0 - fy);
                deepest = deepest.max(depth);
                if depth <= 0.0 {
                    on_the_line += 1;
                }
            }
        }
    }
    let share = f64::from(folded) / f64::from(total);
    eprintln!(
        "orrery fold: {folded} of {total} samples fold ({:.2}% of the square), reaching \
         {deepest:.4} inside the boundary",
        share * 100.0
    );
    assert!(
        deepest > 0.0,
        "folded material lands over {deepest:.4} of the square, so the rim is a pile-up rather \
         than a band"
    );
    assert!(
        (0.06..=0.12).contains(&deepest),
        "the folded rim reaches {deepest:.4} into the square; §7.8's own figure is 2% against \
         the prototype's noise and 9.0% is the re-measured one under this plate's ladder"
    );
    assert_eq!(
        on_the_line, 0,
        "{on_the_line} samples piled onto the boundary"
    );
}

/// **One coordinate system, four stages, and every mark passes through all
/// four.**
///
/// The sentence is the plate's own claim of internal consistency, and it is
/// checkable: a star, a thunk circle and a stipple candidate that share an
/// axis position must land in the same place, up to their own sub-cell jitter.
///
/// Mutation: changing [`project::FOLD_ORDER`] to 6 fails with `a star and a
/// stipple dot at t = 0 land 14.6 px apart at 2048², over the 0.7 px a lattice
/// cell allows`. That mutation is also how `project::FOLD_SIDE` came to be
/// derived from the order rather than written beside it: with the two spelled
/// independently, changing the order alone left every relationship between
/// marks exactly right and this test green. That constant no longer exists —
/// `field::sky::Projection::new` derives the side — and this citation was a
/// rustdoc *link* to it until review, which is a stale citation neither of the
/// tree's two guards can see: the lint wall's citation check needs three
/// underscores and rustdoc never compiles `#[cfg(test)]`.
///
/// What the test does **not** check, stated so nobody reads more into it: that
/// the stipple loop reads the *same* `Projection` object as the stars. That is
/// structural — [`Sky`] holds one, and every draw takes `&Sky` — rather than
/// asserted, because a unit test that does not rasterise cannot see which
/// object a draw function reached for.
#[test]
fn every_mark_passes_through_the_same_four_stages() {
    let sky = Sky::build(sample(), &RenderOpts::new(2_048, true)).expect("a sky");
    let frame = Frame::new(2_048);
    for t in [0.0, 0.13, 0.37, 0.5, 0.61, 0.87, 1.0] {
        // The same axis position, placed three times with three different
        // jitters: the marks differ by at most one lattice cell, which at
        // order 12 is 1/4096 of the square.
        let centre = sky.projection.place(t, (0.5, 0.5));
        let low = sky.projection.place(t, (0.0, 0.0));
        let high = sky.projection.place(t, (1.0, 1.0));
        let cell = frame.radius * 2.0 / 4_096.0;
        for other in [low, high] {
            let apart = frame.map(centre).distance(frame.map(other));
            assert!(
                apart <= cell * 2.0,
                "a star and a stipple dot at t = {t} land {apart:.1} px apart at 2048², over the \
                 {:.1} px a lattice cell allows",
                cell * 2.0
            );
        }
        // And every one of them is inside the disc, which stage 4 guarantees.
        for point in [centre, low, high] {
            assert!(
                point.0 * point.0 + point.1 * point.1 <= 1.0 + 1e-12,
                "a mark at t = {t} escaped the disc"
            );
        }
    }
}

/// Every mark the plate draws stays inside the disc, over the whole axis.
///
/// Mutation: dropping stage 4 from [`Projection::place`] (returning the warped
/// square coordinate scaled to `[-1, 1]`) fails here — a square's corner is
/// 1.41 from its centre, so a mark at the corner of the fold lands 41% outside
/// the star field and over the limb.
#[test]
fn no_mark_escapes_the_star_field() {
    let sky = Sky::build(sample(), &RenderOpts::new(2_048, true)).expect("a sky");
    for star in &sky.stars {
        assert!(star.at.0 * star.at.0 + star.at.1 * star.at.1 <= 1.0 + 1e-12);
    }
    for at in &sky.thunks {
        assert!(at.0 * at.0 + at.1 * at.1 <= 1.0 + 1e-12);
    }
    for figure in &sky.figures {
        for point in &figure.points {
            assert!(point.0 * point.0 + point.1 * point.1 <= 1.0 + 1e-12);
        }
    }
}

// ---------------------------------------------------------------------------
// Clustering
// ---------------------------------------------------------------------------

/// §7.8's fourteen sweeps are **fixed rather than converged** (§10 mechanism
/// 4), and the count is load-bearing rather than decorative.
///
/// Finding a graph that shows it took some care, and the care is the point: an
/// *unweighted* chain collapses in one sweep, because the visit order is
/// ascending and every node has already seen its left neighbour take the
/// lowest label. The graph that separates the counts is a chain whose edge
/// weights **increase along it**: every node then prefers its right
/// neighbour's current label, so a label moves exactly one step per sweep and
/// a 40-node chain needs 39 sweeps to settle. That is the shape §10 mechanism
/// 4 is about — the plate takes the answer 14 sweeps give, on every input,
/// rather than however many that input happens to need.
///
/// Mutation: replacing the loop with a converge-until-stable one (64 sweeps)
/// fails the *first* assertion, `the thirteenth sweep changes nothing`, with
/// both vectors reading `[39; 40]` — the chain has collapsed to one label and
/// the sweep count no longer means anything. The shipped rule leaves it in 26.
#[test]
fn fourteen_sweeps_is_a_fixed_count_and_not_a_converged_one() {
    let mut chain = features_for(Subject {
        functions: 40,
        chained: false,
        thunks: 0,
        imports: 2,
        ..Subject::default()
    });
    chain.code.call_edges = (0..39_u32)
        .map(|index| CallEdge {
            from: index,
            to: CallTarget::Function(index + 1),
            count: index + 1,
        })
        .collect();

    let at13 = figures::propagate_with(&chain, 13);
    let at14 = figures::propagate_with(&chain, 14);
    let at64 = figures::propagate_with(&chain, 64);
    assert_ne!(at13, at14, "the thirteenth sweep changes nothing");
    assert_ne!(
        at14, at64,
        "this chain has converged by sweep 14, so it cannot show the rule"
    );
    assert_eq!(figures::propagate(&chain), at14, "the shipped count is 14");

    let distinct = |labels: &[u32]| {
        let mut sorted = labels.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        sorted.len()
    };
    eprintln!(
        "orrery: a weighted 40-chain settles into {} labels at 14 sweeps and {} at 64",
        distinct(&at14),
        distinct(&at64)
    );
    assert!(distinct(&at14) > distinct(&at64));
}

// ---------------------------------------------------------------------------
// §12.3's caps — the positive case and the negative case, for all three
// ---------------------------------------------------------------------------

/// §12.3's `stars ≤ 65,536`, swept **across its own boundary**.
///
/// No committed fixture and no dogfood subject is within four orders of
/// magnitude of this cap (the largest is `bat` at 4,265 functions), so the only
/// way to know it works is to drive it: 65,536 functions report nothing and
/// 65,537 report `orrery_stars`, and the sky really is truncated to the cap.
///
/// Mutation: writing `>=` in `sky::stars`'s `capped` fails with
/// `65536 functions reported ["orrery_stars"] / left: true, right: false` — a
/// cap reported at the count that fits, which §12.3's tapestry precedent calls
/// out as the sharp control.
#[test]
fn the_star_cap_binds_at_one_function_past_it_and_not_at_it() {
    let map = crate::address::AddressMap::from_sections(&[Section {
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
    }]);
    let axis = project::axis(&[], 4 << 20);
    let projection = project::projection(crate::field::noise::Noise::from_u64(7), WARP);
    let jitter = crate::seed::LayerNoise::from_u64(11);

    for (count, wanted) in [(sky::MAX_STARS, false), (sky::MAX_STARS + 1, true)] {
        let mut features = raw_features(Subject {
            functions: 0,
            ..Subject::default()
        });
        features.code.functions = (0..count)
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
        let (stars, capped) = sky::stars(&features, &map, &axis, &projection, jitter);
        assert_eq!(
            capped,
            wanted,
            "{count} functions reported {:?}",
            if capped { vec![sky::CAP_STARS] } else { vec![] }
        );
        assert_eq!(stars.len(), count.min(sky::MAX_STARS));
    }
}

/// §12.3's `labels ≤ 10`, at ten figures and at eleven.
///
/// Mutation: reporting the cap from `figures.len() >= MAX_LABELS` fails with
/// `11 communities and 10 figures reported the label cap as true`, which is
/// the always-on channel §11.8.1 rule 3 calls vacuous.
#[test]
fn the_label_cap_binds_at_eleven_figures_and_not_at_ten() {
    // A sweep rather than two points, because how many *figures* a given
    // number of communities produces is decided by the `0.14 R` cut and the
    // brighter-half rule — not by the test — and a two-point test would be
    // asserting the plate's own arithmetic back at itself. What is asserted is
    // the predicate: the cap binds exactly when there are more figures than
    // labels.
    let mut seen_below = false;
    let mut seen_above = false;
    for communities in 4..=22_usize {
        let features = features_for(Subject {
            functions: communities * 6,
            chained: true,
            communities,
            thunks: 0,
            imports: 3,
            ..Subject::default()
        });
        let stats = stats_at(&features, 2_048);
        assert_eq!(
            stats.caps.contains(figures::CAP_LABELS),
            stats.figures > figures::MAX_LABELS,
            "{communities} communities and {} figures reported the label cap as {}",
            stats.figures,
            stats.caps.contains(figures::CAP_LABELS)
        );
        assert!(stats.labels <= figures::MAX_LABELS);
        assert_eq!(stats.labels, stats.figures.min(figures::MAX_LABELS));
        seen_below |= stats.figures <= figures::MAX_LABELS;
        seen_above |= stats.figures > figures::MAX_LABELS;
    }
    assert!(
        seen_below && seen_above,
        "the sweep never crossed the cap, so it says nothing about it"
    );
}

/// §12.3's stipple budget, and **the size obligation it carries**.
///
/// > A cap may bind as a function of `Features`, of `RenderOpts`, or of
/// > **both**. … a plate whose report can differ between two canvas sizes must
/// > have provenance goldens at every size where the answer differs.
///
/// This is the plate that takes the third case, so both halves are driven: a
/// subject whose class-run count sits in the crossover band reports
/// `orrery_stipple` at 512² and reports nothing at 2048², and the same
/// subject's answer is stable under everything except the canvas.
///
/// Mutation: making the wanted count area-scaled as well (moving
/// [`STIPPLE_PER_RUN`] behind the `(size/2048)²` factor) fails with
/// `the report is the same at both sizes, so the §12.3 obligation is vacuous /
/// left: [], right: []` — the cap would then be a function of `Features` alone
/// and the provenance witness would be witnessing nothing.
#[test]
fn the_stipple_cap_answers_differently_at_two_canvas_sizes() {
    // The crossover band, computed from the constants rather than guessed:
    // the cap binds when `PER_RUN · runs` passes `(budget − base)·area`.
    let headroom = STIPPLE_AT_REFERENCE - STIPPLE_BASE_AT_REFERENCE;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let at_512 = (headroom / 16.0 / STIPPLE_PER_RUN) as usize;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let at_2048 = (headroom / STIPPLE_PER_RUN) as usize;
    assert!(
        at_2048 > at_512 * 8,
        "the crossover band is {at_512}..{at_2048} runs, which is not sixteen-fold"
    );

    // A subject inside the band: more runs than 512² can afford, fewer than
    // 2048² can.
    let inside = features_for(Subject {
        extra_runs: (at_512 + at_2048) / 4,
        ..Subject::default()
    });
    let small = stats_at(&inside, 512);
    let large = stats_at(&inside, 2_048);
    eprintln!(
        "orrery stipple: {} runs wants {} at 512² (budget {}) and {} at 2048² (budget {})",
        inside.bytes.class_map.run_count().unwrap_or(0),
        small.stipple_wanted,
        small.stipple_budget,
        large.stipple_wanted,
        large.stipple_budget
    );
    assert_ne!(
        small.caps.names(),
        large.caps.names(),
        "the report is the same at both sizes, so the §12.3 obligation is vacuous"
    );
    assert!(small.caps.contains(CAP_STIPPLE));
    assert!(!large.caps.contains(CAP_STIPPLE));
    // Below the band, neither size binds; above it, both do.
    let below = features_for(Subject {
        extra_runs: 1,
        ..Subject::default()
    });
    assert!(!stats_at(&below, 512).caps.contains(CAP_STIPPLE));
    assert!(!stats_at(&below, 2_048).caps.contains(CAP_STIPPLE));
    let above = features_for(Subject {
        extra_runs: at_2048 * 2,
        ..Subject::default()
    });
    assert!(stats_at(&above, 512).caps.contains(CAP_STIPPLE));
    assert!(stats_at(&above, 2_048).caps.contains(CAP_STIPPLE));
    // The budget is §12.3's own arithmetic at every size the plate renders.
    for (size, budget) in [
        (512_u32, 68_750_u64),
        (2_048, 1_100_000),
        (8_192, 17_600_000),
    ] {
        assert_eq!(stipple_plan(0, size).1, budget, "budget at {size}²");
    }
}

/// The three caps appear in `exeviz:caps` in **§12.3's row order** — stars,
/// labels, stipple — and never in another.
///
/// §7.4.4: "a comma-separated list of the cap names from §12.3, in that
/// table's order". A plate that recorded them in the order it happened to
/// discover them would pass every other test here.
///
/// Mutation: reversing the three `record_if` lines fails with
/// `left: ["orrery_stipple", "orrery_labels", "orrery_stars"], right:
/// ["orrery_stars", "orrery_labels", "orrery_stipple"]`.
#[test]
fn the_caps_are_reported_in_the_designs_row_order() {
    let sky = Sky {
        axis: project::axis(&[], 1_024),
        projection: project::projection(
            crate::field::noise::Noise::from_u64(1),
            crate::field::noise::Curl {
                displacement: 0.0,
                ..WARP
            },
        ),
        field: tone::ToneField::build(&project::axis(&[], 1_024), &[], &EntropyCurve::empty(), &[]),
        stars: Vec::new(),
        stars_capped: true,
        thunks: Vec::new(),
        figures: Vec::new(),
        labels_capped: true,
        // wanted > budget, so the stipple cap binds too.
        stipple: (10, 10, 11),
        entry: None,
        sections: Vec::new(),
        comb: Vec::new(),
    };
    assert_eq!(
        sky.caps().names(),
        [sky::CAP_STARS, figures::CAP_LABELS, CAP_STIPPLE]
    );
    assert_eq!(
        sky.caps().names(),
        ["orrery_stars", "orrery_labels", "orrery_stipple"]
    );
}

// ---------------------------------------------------------------------------
// Furniture (§7.4.5's `Integral`)
// ---------------------------------------------------------------------------

/// §7.4.5: an `Integral` caption's "contents must cover at least what the
/// shared band carries — filename, format/arch/size, fingerprint prefix, plate
/// id and version, tool version — in the plate's own typography", and §7.8
/// adds the function and import counts and "fingerprint in four groups".
///
/// Mutation: dropping the fourth fingerprint group (`.take(3)`) fails with
/// `the fingerprint is set in 3 groups, not four / left: 3, right: 4`;
/// dropping the tool version from the imprint fails with `the cartouche does
/// not carry the tool version`.
#[test]
fn the_cartouche_carries_everything_the_band_would() {
    let features = sample();
    let lines = cartouche_lines(features);
    let all = lines.join(" | ");

    assert!(all.contains("ORRERY-SAMPLE.ELF"), "{all}");
    assert!(all.contains("ELF64"), "{all}");
    assert!(all.contains("X86_64"), "{all}");
    assert!(all.contains("24,576 BYTES"), "{all}");
    assert!(all.contains("48 FUNCTIONS"), "{all}");
    assert!(all.contains("4 IMPORTS"), "{all}");
    assert!(all.contains(&format!("ORRERY V{PLATE_VERSION}")), "{all}");
    assert!(
        all.contains(&TOOL_VERSION.to_uppercase()),
        "the cartouche does not carry the tool version: {all}"
    );
    // The fingerprint, in four groups of eight, plus the kind and the
    // normalization version.
    let groups: Vec<&str> = lines[2].split(" \u{b7} ").collect();
    assert_eq!(groups.len(), 2, "{:?}", lines[2]);
    let hex: Vec<&str> = groups[0].split(' ').collect();
    assert_eq!(
        hex.len(),
        4,
        "the fingerprint is set in {} groups, not four",
        hex.len()
    );
    assert!(hex.iter().all(|group| group.len() == 8), "{hex:?}");
    assert!(
        features
            .identity
            .fingerprint
            .to_uppercase()
            .starts_with(hex[0]),
        "the groups are not the fingerprint's own prefix"
    );
    assert_eq!(groups[1], "S1");
    // A raw-salvage subject takes §7.4.5's other form.
    let mut raw = features_for(Subject::default());
    raw.input.format = BinaryFormat::Raw;
    assert!(cartouche_lines(&raw)[1].starts_with("RAW \u{b7} "));
}

/// `--no-furniture` suppresses the cartouche **and nothing else** (§7.4.5).
///
/// Mutation: gating the border rule on `opts.furniture` as well fails the last
/// assertion with `7498 pixels changed outside the cartouche` —
/// `--no-furniture` is the caption switch, not a full-bleed switch, and on an
/// `Integral` plate the sheet's own edges are not furniture.
#[test]
fn no_furniture_suppresses_the_cartouche_and_nothing_else() {
    let with = Orrery
        .render(sample(), &RenderOpts::new(512, true))
        .expect("renders");
    let without = Orrery
        .render(sample(), &RenderOpts::new(512, false))
        .expect("renders");
    assert_ne!(with.pixmap.data(), without.pixmap.data());

    // Every differing pixel is inside the cartouche's own band.
    let top = (512.0 * CARTOUCHE_TOP) as u32 - 2;
    let bottom = (512.0 * CARTOUCHE_BOTTOM) as u32 + 2;
    let mut outside = 0_u32;
    let mut inside = 0_u32;
    for y in 0..512_u32 {
        for x in 0..512_u32 {
            let index = (y * 512 + x) as usize;
            if with.pixmap.pixels()[index] == without.pixmap.pixels()[index] {
                continue;
            }
            if (top..=bottom).contains(&y) {
                inside += 1;
            } else {
                outside += 1;
            }
        }
    }
    assert!(inside > 100, "the cartouche barely moved: {inside} pixels");
    assert_eq!(outside, 0, "{outside} pixels changed outside the cartouche");
}

// ---------------------------------------------------------------------------
// Degenerate inputs (§9.6)
// ---------------------------------------------------------------------------

/// Hostile and degenerate sidecars render rather than panicking, and every
/// one of them still produces a **plate** rather than a blank sheet — which
/// here means the two things that are drawn whatever the code tier holds: ink
/// inside the disc, and the limb around it.
///
/// `Tier::Code` means the *CLI* declines an empty code tier (§7.1); the plate
/// itself is still a total function, because the golden harness, `--plate all`
/// and a library caller all reach it directly.
///
/// Mutation: skipping [`draw_limb`] fails with `no functions: the limb is not
/// drawn`. An earlier version of this test counted *distinct colours* instead
/// and passed under that mutation with room to spare — the paper grain alone
/// supplies hundreds — which is the "exists, passes, verifies nothing" shape
/// this project keeps finding.
#[test]
fn degenerate_sidecars_render() {
    let cases = [
        (
            "no functions",
            Subject {
                functions: 0,
                thunks: 0,
                imports: 0,
                ..Subject::default()
            },
        ),
        (
            "no entry point",
            Subject {
                entry: false,
                ..Subject::default()
            },
        ),
        (
            "no file-backed function bytes",
            Subject {
                ranges: false,
                ..Subject::default()
            },
        ),
        (
            "one function, no edges",
            Subject {
                functions: 1,
                chained: false,
                thunks: 0,
                imports: 1,
                ..Subject::default()
            },
        ),
    ];
    for (name, subject) in cases {
        let features = features_for(subject);
        let output = Orrery
            .render(&features, &RenderOpts::new(512, true))
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(output.pixmap.width(), 512, "{name}");
        // Two regions, two claims: the disc holds ink, and the annulus between
        // the star field and the limb's outer ring holds the graduation.
        let frame = Frame::new(512);
        // The sheet's own paper value, read from a corner the plate never
        // draws on.
        let paper_red = output.pixmap.pixels()[3 * 512 + 3].demultiply().red();
        let mut disc_ink = 0_u32;
        let mut limb_ink = 0_u32;
        for y in 0..512_u32 {
            for x in 0..512_u32 {
                let pixel = output.pixmap.pixels()[(y * 512 + x) as usize].demultiply();
                // "Inked" against the paper rather than against an absolute:
                // at 512² a 0.68 px limb ring is a sixth of a pixel wide and
                // lands as a faint tint, so a hard `< 200` threshold would
                // count it as bare paper and this test would pass on a sheet
                // with no limb at all.
                if u32::from(pixel.red()) + 12 > u32::from(paper_red) {
                    continue;
                }
                let (dx, dy) = (
                    f64::from(x) + 0.5 - frame.centre.x,
                    f64::from(y) + 0.5 - frame.centre.y,
                );
                let radius = (dx * dx + dy * dy).sqrt() / frame.radius;
                if radius < 0.95 {
                    disc_ink += 1;
                } else if (LIMB_INNER..=LIMB_OUTER).contains(&radius) {
                    limb_ink += 1;
                }
            }
        }
        assert!(
            disc_ink > 200,
            "{name}: the disc holds {disc_ink} pixels of ink"
        );
        assert!(limb_ink > 200, "{name}: the limb is not drawn");
    }
    // A hand-edited fingerprint is an input error, not a panic (§9.6).
    let mut bad = features_for(Subject::default());
    bad.identity.fingerprint = "not hex".to_owned();
    assert!(matches!(
        Orrery.render(&bad, &RenderOpts::default()),
        Err(RenderError::MalformedFeatures { .. })
    ));
}

/// The sheet is a picture rather than a blank: the disc holds ink, the paper
/// outside it does not, and the plate mark is where the copper's edge would
/// be.
///
/// The anti-vacuity check §11.12 item 7 asks of the score, applied here for the
/// same reason: every other test in this file would pass on a sheet that drew
/// only its own furniture.
///
/// Mutation: skipping [`draw_stipple`] fails with `the disc is 0.100% inked,
/// which is a blank sheet` — 0.100% being the stars, the figures and the thunk
/// circles alone, which is what a plate with no tone field looks like.
#[test]
fn the_disc_holds_ink_and_the_margin_does_not() {
    let pixmap = proof();
    let size = 512_i32;
    let frame = Frame::new(512);
    let mut inside_dark = 0_u32;
    let mut inside_total = 0_u32;
    let mut margin_dark = 0_u32;
    for y in 0..size {
        for x in 0..size {
            let pixel = pixmap.pixels()[(y * size + x) as usize].demultiply();
            let dark = pixel.red() < 200;
            let (dx, dy) = (
                f64::from(x) + 0.5 - frame.centre.x,
                f64::from(y) + 0.5 - frame.centre.y,
            );
            let radius = (dx * dx + dy * dy).sqrt();
            if radius < frame.radius * 0.9 {
                inside_total += 1;
                inside_dark += u32::from(dark);
            } else if f64::from(x) < 512.0 * PLATE_MARK * 0.5
                || f64::from(y) < 512.0 * PLATE_MARK * 0.5
            {
                margin_dark += u32::from(dark);
            }
        }
    }
    let coverage = f64::from(inside_dark) / f64::from(inside_total);
    eprintln!("orrery: the disc is {:.2}% inked at 512²", coverage * 100.0);
    assert!(
        coverage > 0.005,
        "the disc is {:.3}% inked, which is a blank sheet",
        coverage * 100.0
    );
    assert_eq!(
        margin_dark, 0,
        "the margin outside the plate mark is not bare paper"
    );
}

/// §7.8's label halo — **the two bounds that make it one**, review R3.
///
/// > each with an 80%-opacity cleared patch of ground and a ground-coloured
/// > stroke under the glyph skeleton — the engraver left that patch of the
/// > plate uncut
///
/// [`LABEL_HALO_MULTIPLE`] went from 3.2 to 9.0 with the whole board green.
/// The reason no pixel test caught it is worth writing down, because it is
/// also the reason this test is arithmetic on measured widths rather than a
/// pixel count: **the halo at 9× barely changes the picture**. Three
/// measurements, all on the twelve-community subject at 2048²:
///
/// * pixels inside the disc at paper brightness or above: 1,068,484 at 3.2
///   against 1,068,740 at 9.0 — 256 in a million, 0.02%, under any threshold a
///   stable assertion could carry;
/// * the halo's own colour is `ink.paper`, and that exact triple already
///   occupies 216,874 pixels of the disc as bare ground, so it is no signature;
/// * inside the label boxes the halo is paper laid on a patch that is already
///   80% paper.
///
/// The halo only *shows* where it leaves the patch and lands on stipple, and
/// that is a few hundred pixels. So the honest guard is the contract, not the
/// picture.
///
/// And *that* is the defect. `draw_labels` reserves the patch: a label is
/// rejected if the patch crosses the limb or collides with a placed one. The
/// halo is stroked afterwards. A halo whose half-width exceeds [`LABEL_PAD`]
/// puts ground-coloured ink outside the box the collision test cleared, so two
/// labels can be found not to collide and then overwrite each other's
/// surroundings, and a label can be found to clear the limb and then paint
/// over it. The bound is a contract between two constants, and it is asserted
/// as one.
///
/// The other side of the sweep is the halo's purpose: it exists to clear
/// stipple out from under the letter, so it has to be visibly wider than the
/// ink stroke it sits under, or it is not a halo.
///
/// Both bounds are checked at **every canvas size the plate renders**, because
/// `text_stroke` clamps into the hairline band and a relation that holds at
/// 2048² and not at 512² is not a relation. Measured, the clamp does not
/// currently bind at any of them — the reference stroke is 1.06 px at all five
/// sizes, printed every run — so the sweep is a guard on `text_stroke` rather
/// than a discriminator today, and it is here for the next change to it.
///
/// Mutations, all three verified: 9.0 — the review's own — fails with `at 256²
/// the halo reaches 4.78 reference px past the glyph, outside the 4.00 px
/// patch pad`; 1.5 fails with `at 256² the halo shows 0.27 reference px of
/// ground beside a 1.06 px ink stroke, which is not a halo`; and shrinking
/// [`LABEL_PAD`] to 1.0 fails the first bound from the other side, which is
/// what makes this a relation between the two rather than a bound on one.
#[test]
fn the_label_halo_clears_the_stipple_and_stays_in_its_patch() {
    for size in [256_u32, 512, 1_024, 2_048, 4_096] {
        let frame = Frame::new(size);
        let cap = frame.px(17.0);
        // Both widths in *reference* pixels, which is the unit `LABEL_PAD` and
        // the hairline band are quoted in.
        let unit = frame.px(1.0);
        let stroke = text_stroke(cap, frame) / unit;
        let reach = stroke * LABEL_HALO_MULTIPLE / 2.0;
        let clearance = reach - stroke / 2.0;
        eprintln!(
            "orrery label halo at {size}²: ink {stroke:.2} px, halo reaches {reach:.2} px, \
             clears {clearance:.2} px, pad {LABEL_PAD:.2} px"
        );
        assert!(
            reach < LABEL_PAD,
            "at {size}² the halo reaches {reach:.2} reference px past the glyph, outside the \
             {LABEL_PAD:.2} px patch pad — so it paints outside the box `draw_labels` reserved \
             against the limb and against every other label"
        );
        assert!(
            clearance >= 1.0,
            "at {size}² the halo shows {clearance:.2} reference px of ground beside a \
             {stroke:.2} px ink stroke, which is not a halo"
        );
    }
}
