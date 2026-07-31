//! The plate's own tests (design §7.8), under §11.8.1's five conventions.
//!
//! The pieces are tested where they live — [`super::project`] owns the four
//! stages, [`super::tone`] the field, [`super::sky`] the magnitude ladder,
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
    // "A Hilbert fold, order 12 (4096² lattice)".
    assert_eq!(project::FOLD_ORDER, 12);
    assert_eq!(project::FOLD_SIDE, 4_096);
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
        axis: project::Axis::build(&[], 1_024),
        projection: project::Projection::new(crate::field::noise::Noise::from_u64(1), 0.0),
        field: tone::ToneField::build(
            &project::Axis::build(&[], 1_024),
            &[],
            &EntropyCurve::empty(),
            &[],
        ),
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

/// **The re-proofing** (PR plan, Phase A item 1), measured on the quantity
/// §7.8 names: **±6% at the longest wavelength.**
///
/// The longest wavelength is the first octave of the foundation warp's own
/// `fbm(·, 2.3, 3)`, and `fbm` divides by its amplitude total, so that octave
/// carries `WARP_AMPLITUDE / 1.75` of the displacement. This measures that
/// octave directly rather than reasoning about it, and it measures the total
/// peak and RMS beside it so the relationship is on the record.
///
/// Every figure below is re-measured on every run and printed, so none of them
/// can go stale. At the shipped 0.105 the sweep reports a longest-wavelength
/// amplitude of 0.0600, a total peak of 0.1084 and an RMS of 0.0513; the
/// transcription — passing 0.06 straight through — gives a longest wavelength
/// of 0.0343, which is 57% of the design's figure.
///
/// Mutation: setting [`WARP_AMPLITUDE`] to 0.06 fails with
/// `the longest wavelength's amplitude is 0.0343, not the ±6% §7.8 quotes`.
#[test]
fn the_warp_displaces_by_the_documented_amount() {
    let noise = crate::field::noise::Noise::from_u64(0x4F52_5245_5259_0001);
    // `fbm`'s three-octave amplitude total, which is what the longest
    // wavelength is divided by. Stated once, and checked against the sum below.
    const FBM3_NORM: f64 = 1.0 + 0.5 + 0.25;

    let longest_of = |amplitude: f64| -> f64 {
        let mut peak = 0.0_f64;
        for row in 0..400 {
            for column in 0..400 {
                let (u, v) = (
                    (f64::from(column) + 0.5) / 400.0,
                    (f64::from(row) + 0.5) / 400.0,
                );
                // fbm's octave 0: `signed(x·f, y·f)`, weighted 1 and divided by
                // the amplitude total.
                let octave = noise.signed(u * 2.3, v * 2.3) / FBM3_NORM;
                peak = peak.max((amplitude * octave).abs());
            }
        }
        peak
    };

    let mut peak = 0.0_f64;
    let mut sum_squares = 0.0_f64;
    let mut count = 0.0_f64;
    for row in 0..400 {
        for column in 0..400 {
            let (u, v) = (
                (f64::from(column) + 0.5) / 400.0,
                (f64::from(row) + 0.5) / 400.0,
            );
            let (wx, wy) = noise.warp(u, v, WARP_AMPLITUDE);
            let distance = ((wx - u) * (wx - u) + (wy - v) * (wy - v)).sqrt();
            peak = peak.max(distance);
            sum_squares += distance * distance;
            count += 1.0;
        }
    }
    let rms = (sum_squares / count).sqrt();
    let longest = longest_of(WARP_AMPLITUDE);
    let transcribed = longest_of(0.06);
    eprintln!(
        "orrery warp at {WARP_AMPLITUDE}: longest-wavelength amplitude {:.4}, its realised peak \
         {longest:.4}, total peak {peak:.4}, rms {rms:.4}; at the transcribed 0.06 the amplitude \
         is {:.4} and its realised peak {transcribed:.4}",
        WARP_AMPLITUDE / FBM3_NORM,
        0.06 / FBM3_NORM
    );

    // **§7.8's own quantity**, exactly: the longest wavelength's amplitude.
    // Exact rather than banded, because it is an arithmetic identity of the
    // construction and not a measurement — `fbm`'s three octaves are weighted
    // 1, ½, ¼ and divided by their total.
    assert!(
        (WARP_AMPLITUDE / FBM3_NORM - 0.06).abs() < 1e-12,
        "the longest wavelength's amplitude is {:.4}, not the ±6% §7.8 quotes",
        WARP_AMPLITUDE / FBM3_NORM
    );
    // …and the *realised* peak of that octave over the sweep, which is lower
    // because value noise reaches its own bounds only where four lattice
    // corners agree. Reported and bounded, so a change to the lattice hash
    // that flattened the field would be caught here rather than in a golden.
    assert!(
        (0.045..=0.060).contains(&longest),
        "the longest wavelength's realised peak is {longest:.4}"
    );
    // The control, re-measured every run: the transcribed amplitude is 57% of
    // the design's figure, which is why the constant moved.
    assert!(
        transcribed < 0.045,
        "the transcribed amplitude reaches {transcribed:.4}, so it needed no adjustment and \
         this constant's justification is wrong"
    );
    // The total peak is the sum of both frequency bands and is bounded too, so
    // the warp cannot quietly grow into a smear.
    assert!(
        (0.09..=0.13).contains(&peak),
        "the warp's total peak displacement is {peak:.4}"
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
/// The threshold is set by the A/B this plate's constant was chosen from: at
/// the transcribed amplitude 0.058 the seam's σ is 0.0083 and `bat`'s nebula
/// still shows straight lattice edges; at the shipped 0.105 it is 0.0150 and
/// they are coastlines. 0.012 sits between the two, so the test fails on the
/// amplitude that was rejected by eye as well as on no warp at all.
///
/// Mutation: attenuating the warp to zero — the unwarped plate — fails with
/// `the seam's x-coordinate varies by 0.0000 of the square, wanted over 0.012`
/// and `the seam is 1.000 times as long as the straight line`.
#[test]
fn the_warp_turns_the_folds_straight_seam_into_a_coastline() {
    let noise = crate::field::noise::Noise::from_u64(0x4F52_5245_5259_0001);
    let projection = Projection::new(noise, WARP_AMPLITUDE);
    let flat = Projection::new(noise, 0.0);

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
        warped_sigma > 0.012,
        "the seam's x-coordinate varies by {warped_sigma:.4} of the square, wanted over 0.012"
    );
    assert!(
        warped_length / flat_length > 1.02,
        "the seam is {:.3} times as long as the straight line",
        warped_length / flat_length
    );
    assert_eq!(
        flat_sigma.to_bits(),
        0.0_f64.to_bits(),
        "the control is not flat"
    );
}

/// §7.8's fold: **not clamped, not attenuated** — and the rim it leaves,
/// re-measured, because the design's figure does not survive the foundation's
/// warp.
///
/// The band is a *consequence* of the warp amplitude rather than a parameter.
/// §7.8 reports it as 2% against the prototype's own noise; at the amplitude
/// that reproduces the design's longest wavelength under the foundation's, the
/// measurement is **8.9%** — 8.7% of the square's samples fold, reaching 0.089
/// inside the boundary. Both numbers are printed on every run.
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
    let projection = Projection::new(noise, WARP_AMPLITUDE);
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
         the prototype's noise and 8.9% is the re-measured one under the foundation's"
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
/// cell allows`. That mutation is also how [`project::FOLD_SIDE`] came to be
/// derived from the order rather than written beside it: with the two spelled
/// independently, changing the order alone left every relationship between
/// marks exactly right and this test green.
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
    let axis = project::Axis::build(&[], 4 << 20);
    let projection = Projection::new(crate::field::noise::Noise::from_u64(7), WARP_AMPLITUDE);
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
        axis: project::Axis::build(&[], 1_024),
        projection: Projection::new(crate::field::noise::Noise::from_u64(1), 0.0),
        field: tone::ToneField::build(
            &project::Axis::build(&[], 1_024),
            &[],
            &EntropyCurve::empty(),
            &[],
        ),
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
