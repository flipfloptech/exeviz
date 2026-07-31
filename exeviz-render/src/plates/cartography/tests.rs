//! The plate's own tests (design §7.10), under §11.8.1's six conventions.
//!
//! # §11.8.1 rule 5, stated for this plate
//!
//! The reachable parameter rectangle is *(entropy shape) × (function count) ×
//! (section count) × (canvas size)*, and the sweeps below cover it rather than
//! the point the three demo subjects land on: both §12.3 caps are driven
//! across their own boundaries at 4,096/4,097 towns and 8,192/8,193 roads (no
//! fixture is within an order of magnitude of either), the cap report is
//! driven at both golden sizes, the entropy curve is swept from flat to
//! saw-toothed, and the terrain is built with no functions, no sections and no
//! bytes.
//!
//! # §11.8.1 rule 4: what a parameter reconstruction means here
//!
//! Rule 4 asks a ported plate to hold *every* parameter at the prototype's
//! value and reproduce its published figures. This plate is the odd case,
//! because the prototype's own value noise **is** the foundation's — §7.2.6
//! named it as the base implementation and PR 11 ported it "with its constants
//! intact". So the reconstruction available is the strongest kind and also the
//! narrowest: `the_foundations_noise_is_the_prototypes_own_field` writes the
//! prototype's arithmetic out inline, from its own source, and asserts the two
//! agree **to the bit** over 4,096 samples of every generator the plate calls.
//! What that proves is that the re-proofing moved nothing it did not mean to;
//! §7.10's other constants are pinned by
//! `every_number_the_design_states_is_the_number_the_code_uses`.
//!
//! # §11.8.1 rule 6, and where this plate's confound is
//!
//! The statistic this plate could be fooled by is **coastline straightness**,
//! and its confound is named in §7.10 itself: the plate adds a *coast crinkle*
//! in a band around sea level, which is a process that puts structure at
//! exactly the scale a gradient statistic reads. A warp that merely covered
//! the fold's seams with crinkle would score well.
//! `the_warp_bends_the_folds_seams_rather_than_covering_them` therefore
//! measures every candidate map twice — with the crinkle and with it removed —
//! and the number it reports is the *pair*.
//!
//! # The lesson review C3 left, which is a rule for the next plate
//!
//! Three tables in this plate — the warp's `det J` rows, its seam rows and
//! `Curl::reversed`'s foundation doc — were quoted from runs taken *before*
//! `47b7cd9`, the last commit that moved the height field. Every figure in
//! them was wrong by the time it was read, and one of them (the rule-6 gap)
//! was wrong by a factor of seven, in the direction that flattered the
//! choice the plate had made.
//!
//! **A commit that moves the field invalidates every number measured before
//! it**, including the numbers in doc comments, which are measurements that
//! no test re-runs. The defence used here is to make the quoted figure the
//! test's own printed output and to re-read it at the moment of writing; the
//! figures that cannot be printed by a test — the corpus rows in
//! `field::OCEAN_FLOOR`, the flatness attribution in the plate's module doc —
//! name the commit they were taken at.

use exeviz_core::features::{
    Arch, BinaryFormat, ByteClass, ByteFeatures, CallEdge, CallTarget, ClassMapBuilder,
    CodeFeatures, CodeTexture, Container, DigramField, Discovery, DiscoveryProvenance,
    EntropyCurve, Features, FingerprintKind, Function, Identity, Import, InputInfo, RelocDensity,
    Section, SectionKind, StringSample, Thunk, ThunkKind, TrigramCloud, ValueCurve,
    ANALYSIS_VERSION, FEATURES_FORMAT_VERSION, NORMALIZATION_VERSION, PERM_R, PERM_W, PERM_X,
    TOOL_VERSION,
};

use crate::field::noise::Curl;
use crate::palette::is_in_gamut;
use crate::seed::HUE_NUDGE_MODULUS;

use super::field::{Terrain, Tuning, Warping};
use super::*;

// ---------------------------------------------------------------------------
// A synthetic sidecar with every field this plate reads
// ---------------------------------------------------------------------------

/// How large the synthetic file is. The class runs and the sections below
/// cover it exactly, which is §3.4's own invariant.
const FILE_SIZE: u64 = 32_768;

/// What one synthetic subject varies.
#[derive(Debug, Clone, Copy)]
struct Subject {
    functions: usize,
    edges_per_function: usize,
    imports: usize,
    thunks: usize,
    libraries: usize,
    sections: bool,
    entry: bool,
    /// A flat entropy curve — the featureless control (§11.8.1 rule 6's third
    /// bullet: "ask what a featureless input would produce").
    flat_entropy: bool,
    /// Leave a stretch of executable bytes unclaimed, which is §7.10's
    /// "unsurveyed" mechanism.
    unsurveyed: bool,
}

impl Default for Subject {
    fn default() -> Self {
        Subject {
            functions: 240,
            edges_per_function: 2,
            imports: 12,
            thunks: 12,
            libraries: 3,
            sections: true,
            entry: true,
            flat_entropy: false,
            unsurveyed: false,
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
    let windows = EntropyCurve::window_count_for(FILE_SIZE);
    let entropy = EntropyCurve {
        window: EntropyCurve::window_size_for(FILE_SIZE),
        values_q: (0..windows)
            .map(|window| {
                #[allow(clippy::cast_possible_truncation)]
                if subject.flat_entropy {
                    2_048_u16
                } else {
                    // Four regions of different character, so the fold has
                    // something to make a continent out of.
                    let position = window * 16 / windows.max(1);
                    let base = match position {
                        0..=3 => 900,
                        4..=8 => 3_100,
                        9..=11 => 1_500,
                        _ => 2_600,
                    };
                    (base + (window * 613) % 700) as u16
                }
            })
            .collect(),
    };

    let mut class_map = ClassMapBuilder::new();
    class_map.push(ByteClass::Header, 1_024);
    class_map.push(ByteClass::Code, 12_288);
    class_map.push(ByteClass::CodeUnclaimed, 2_048);
    class_map.push(ByteClass::ImportStub, 1_024);
    class_map.push(ByteClass::AsciiString, 4_096);
    class_map.push(ByteClass::Relocation, 4_096);
    class_map.push(ByteClass::Data, FILE_SIZE - 24_576);

    // `finalize()` re-derives every section's `entropy_q` from the curve and
    // panics on a disagreement (§3.3), so the sample computes it the same way
    // rather than carrying a plausible-looking constant.
    let entropy_over = |file_off: u64, size: u64| {
        entropy
            .mean_q(FILE_SIZE, file_off, (file_off + size).max(file_off + 1))
            .unwrap_or(0)
    };
    let sections = if subject.sections {
        vec![
            (
                0,
                ".text",
                SectionKind::Code,
                0x1000,
                1_024,
                14_336,
                PERM_R | PERM_X,
            ),
            (
                1,
                ".rodata",
                SectionKind::Rodata,
                0x5000,
                15_360,
                5_120,
                PERM_R,
            ),
            (
                2,
                ".data",
                SectionKind::Data,
                0x7000,
                20_480,
                4_096,
                PERM_R | PERM_W,
            ),
            (
                3,
                ".rela.dyn",
                SectionKind::Relocations,
                0x9000,
                24_576,
                4_096,
                PERM_R,
            ),
            (4, ".symtab", SectionKind::Symbols, 0, 28_672, 4_096, PERM_R),
        ]
        .into_iter()
        .map(|(index, name, kind, va, file_off, size, perms)| {
            section(
                index,
                name,
                kind,
                va,
                file_off,
                size,
                perms,
                entropy_over(file_off, size),
            )
        })
        .collect()
    } else {
        Vec::new()
    };

    let claimed_end = if subject.unsurveyed { 8_192 } else { 15_360 };
    let functions: Vec<Function> = (0..subject.functions)
        .map(|index| {
            #[allow(clippy::cast_possible_truncation)]
            let index32 = index as u32;
            let span = (claimed_end - 1_024) / subject.functions.max(1) as u64;
            let start = 0x1000 + (index as u64) * span;
            function(index32, start, span.max(1), index % 7 == 3)
        })
        .collect();

    let imports: Vec<Import> = (0..subject.imports)
        .map(|index| {
            #[allow(clippy::cast_possible_truncation)]
            Import {
                index: index as u32,
                library: format!("lib{}.so", index % subject.libraries.max(1)),
                symbol: format!("sym_{index:03}"),
                call_count: (7 * index as u32 + 1) % 23 + 1,
            }
        })
        .collect();

    let thunks: Vec<Thunk> = (0..subject.thunks)
        .map(|index| Thunk {
            va: 0x1000 + 64 * index as u64,
            #[allow(clippy::cast_possible_truncation)]
            import: (index % subject.imports.max(1)) as u32,
            kind: ThunkKind::Plt,
        })
        .collect();

    let mut call_edges: Vec<CallEdge> = Vec::new();
    for index in 0..subject.functions {
        for step in 1..=subject.edges_per_function {
            let to = (index + step * 3 + 1) % subject.functions.max(1);
            if to == index {
                continue;
            }
            #[allow(clippy::cast_possible_truncation)]
            call_edges.push(CallEdge {
                from: index as u32,
                to: CallTarget::Function(to as u32),
                count: ((index * 7 + step) % 19 + 1) as u32,
            });
        }
        if !imports.is_empty() && index % 5 == 0 {
            #[allow(clippy::cast_possible_truncation)]
            call_edges.push(CallEdge {
                from: index as u32,
                to: CallTarget::Import((index % imports.len()) as u32),
                count: ((index % 11) + 1) as u32,
            });
        }
    }

    let file: Vec<u8> = (0..FILE_SIZE)
        .map(|offset| {
            #[allow(clippy::cast_possible_truncation)]
            {
                (offset.wrapping_mul(31) ^ (offset >> 5)) as u8
            }
        })
        .collect();
    let mut counts = [0_u32; 65_536];
    for pair in file.windows(2) {
        counts[DigramField::cell_index(pair[0], pair[1])] += 1;
    }
    let stride = TrigramCloud::stride_for(FILE_SIZE);
    let points: Vec<[u8; 3]> = (0..FILE_SIZE.saturating_sub(2))
        .step_by(stride as usize)
        .map(|offset| {
            let index = offset as usize;
            [file[index], file[index + 1], file[index + 2]]
        })
        .collect();

    Features {
        format_version: FEATURES_FORMAT_VERSION,
        analysis_version: ANALYSIS_VERSION,
        tool_version: TOOL_VERSION.to_owned(),
        input: InputInfo {
            filename: "synthetic.elf".to_owned(),
            file_size: FILE_SIZE,
            file_blake3: "3b".repeat(32),
            format: BinaryFormat::Elf64,
            arch: Arch::X86_64,
            little_endian: true,
            entry_va: if subject.entry { 0x1240 } else { 0 },
        },
        identity: Identity {
            kind: FingerprintKind::Semantic,
            fingerprint: "9c41".repeat(16),
            normalization_version: NORMALIZATION_VERSION,
            sketch: [
                0x0123_4567_89ab_cdef,
                0xfedc_ba98_7654_3210,
                0x0f0f_0f0f_0f0f_0f0f,
                0x1357_9bdf_0246_8ace,
                0xdead_beef_cafe_f00d,
                0x5555_aaaa_5555_aaaa,
                0x0000_0000_0000_002a,
                0xffff_ffff_ffff_fffe,
            ],
            discovery: DiscoveryProvenance::none(),
        },
        container: Container {
            sections,
            segments: Vec::new(),
            imports,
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
            thunks,
            texture: CodeTexture::empty(),
            opclass_totals: [0; 16],
        },
        warnings: Vec::new(),
        finalized: false,
    }
}

#[allow(clippy::too_many_arguments)]
fn section(
    index: u32,
    name: &str,
    kind: SectionKind,
    va: u64,
    file_off: u64,
    size: u64,
    perms: u8,
    entropy_q: u16,
) -> Section {
    Section {
        index,
        name: name.to_owned(),
        kind,
        va,
        vsize: size,
        file_off,
        file_size: size,
        perms,
        entropy_q,
        // §3.3: the tally must sum to the section's file range. Which class
        // the bytes are called does not matter to this plate — it reads the
        // *kind*, not the tally — so they all go in one bucket.
        class_tally: {
            let mut tally = [0_u64; 13];
            tally[(index as usize) % 13] = size;
            tally
        },
    }
}

fn function(index: u32, entry_va: u64, len: u64, phase_two: bool) -> Function {
    Function {
        index,
        entry_va,
        ranges: vec![(entry_va, len)],
        claimed_len: len,
        name: (index % 3 == 0).then(|| format!("sym_{index:04}")),
        discovery: if phase_two {
            Discovery::PrologueScan
        } else {
            Discovery::Symbol
        },
        fingerprint_member: !phase_two,
        norm_hash: format!("{index:032x}"),
        instr_count: 12 + (index % 97) * 3,
        basic_blocks: 3 + index % 11,
        cfg_edges: 4 + index % 13,
        // §4.5.1's own definition, because `finalize()` re-derives it.
        cyclomatic: {
            let blocks = i64::from(3 + index % 11);
            let edges = i64::from(4 + index % 13);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            {
                (edges - blocks + 2).max(1) as u32
            }
        },
        loop_depth_max: (index % 3) as u16,
        branch_count: index % 17,
        opclass_mix_b64: Function::encode_opclass_mix(&[1; 16]),
        len_hist: [0; 15],
        callees_out: 2,
        callers_in: index % 23,
    }
}

/// One subject, built once — the terrain is the expensive part and eleven
/// tests want the same one.
fn sample() -> &'static Features {
    static SAMPLE: std::sync::OnceLock<Features> = std::sync::OnceLock::new();
    SAMPLE.get_or_init(|| features_for(Subject::default()))
}

/// That subject's survey, likewise.
fn stats() -> &'static SurveyStats {
    static STATS: std::sync::OnceLock<SurveyStats> = std::sync::OnceLock::new();
    STATS.get_or_init(|| describe(sample()).expect("the sample renders"))
}

/// The sample's survey at the shipped tuning, built once — eight tests want
/// the same one and it is the most expensive thing in the file.
fn survey() -> &'static Survey {
    static SURVEY: std::sync::OnceLock<Survey> = std::sync::OnceLock::new();
    SURVEY.get_or_init(|| Survey::build(sample()).expect("the sample surveys"))
}

/// The sample's terrain at the shipped tuning, built once.
fn shipped_terrain() -> &'static Terrain {
    &survey().terrain
}

/// The same field with the fine crinkle removed, built once: the reference
/// every "what does the fine term contribute" measurement is a difference
/// against.
fn bare_terrain() -> &'static Terrain {
    static BARE: std::sync::OnceLock<Terrain> = std::sync::OnceLock::new();
    BARE.get_or_init(|| {
        terrain_at(Tuning {
            crinkle: 0.0,
            ..Tuning::SHIPPED
        })
    })
}

/// The amplitude of `terrain − reference`, in contour intervals, over the
/// interior — optionally restricted to a cell mask.
///
/// The mask is a `Vec<bool>` over the interior cells in row-major order, built
/// **once, from one field**, so that a comparison between two treatments is
/// over the same ground. Selecting per field would be the mistake this
/// helper's first version made: an equalised field's histogram is uniform by
/// construction, so "the densest quartile" of it is not a place.
fn difference_amplitude(
    terrain: &Terrain,
    reference: &Terrain,
    mask: Option<&[bool]>,
) -> (f64, f64) {
    let grid = terrain.grid();
    #[allow(clippy::cast_precision_loss)]
    let interval = (1.0 - f64::from(terrain.sea)) / CONTOUR_LEVELS as f64;
    let margin = grid / 5;
    let mut values: Vec<f64> = Vec::new();
    let mut cursor = 0_usize;
    for gy in margin..grid - margin {
        for gx in margin..grid - margin {
            let index = gy * grid + gx;
            let keep = mask.is_none_or(|mask| mask.get(cursor).copied().unwrap_or(false));
            cursor += 1;
            if !keep {
                continue;
            }
            values.push(f64::from(terrain.h[index] - reference.h[index]).abs() / interval);
        }
    }
    values.sort_by(f64::total_cmp);
    #[allow(clippy::cast_precision_loss)]
    let rms = (values.iter().map(|v| v * v).sum::<f64>() / values.len().max(1) as f64).sqrt();
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let peak = values[((values.len() as f64 * 0.995) as usize).min(values.len().saturating_sub(1))];
    (rms, peak)
}

/// The interior cells where a field's height histogram is **densest** — the
/// quartile of the range an equal-area remap stretches hardest, because the
/// CDF's slope is the count in the bin.
fn dense_cells(terrain: &Terrain) -> Vec<bool> {
    let grid = terrain.grid();
    let margin = grid / 5;
    let bin = |value: f32| -> usize {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        {
            ((f64::from(value).clamp(0.0, 1.0)) * 255.0).round() as usize
        }
    };
    let mut histogram = [0_u32; 256];
    for gy in margin..grid - margin {
        for gx in margin..grid - margin {
            histogram[bin(terrain.h[gy * grid + gx])] += 1;
        }
    }
    let mut sorted = histogram;
    sorted.sort_unstable();
    let cut = sorted[192];
    let mut mask = Vec::with_capacity((grid - 2 * margin) * (grid - 2 * margin));
    for gy in margin..grid - margin {
        for gx in margin..grid - margin {
            mask.push(histogram[bin(terrain.h[gy * grid + gx])] >= cut);
        }
    }
    mask
}

/// A terrain at a chosen tuning, for the controls.
fn terrain_at(tuning: Tuning) -> Terrain {
    let seeds = crate::seed::PlateSeeds::from_features(ID, sample()).expect("a fingerprint");
    Terrain::build_with(
        sample(),
        &seeds.layer_seed(LAYER_WARP),
        &seeds.layer_seed(LAYER_RELIEF),
        tuning,
    )
}

/// The tuning a *comparison* is measured at: the shipped field at
/// [`Tuning::PROBE_GRID`], which is a quarter of the sheet's resolution on each
/// axis and therefore a sixteenth of the work. Every figure taken on it says
/// so.
fn probe(tuning: Tuning) -> Tuning {
    Tuning {
        grid: Tuning::PROBE_GRID,
        ..tuning
    }
}

fn render_at(features: &Features, size: u32, furniture: bool) -> tiny_skia::Pixmap {
    Cartography
        .render(features, &RenderOpts::new(size, furniture))
        .expect("the plate renders")
        .pixmap
}

// ---------------------------------------------------------------------------
// The design's own numbers
// ---------------------------------------------------------------------------

/// The five self-descriptions `exeviz plates` prints, against §7.10's own
/// first line.
#[test]
fn the_plate_describes_itself_the_way_the_design_does() {
    assert_eq!(Cartography.id(), "cartography");
    assert_eq!(Cartography.version(), 1);
    assert_eq!(Cartography.requires(), Tier::Bytes);
    assert_eq!(Cartography.furniture_mode(), FurnitureMode::Integral);
    assert_eq!(Cartography.cost(), CostClass::Fast);
    // §7.2.4: a description says whether the plate is a map or a summary, and
    // §7.10's Bandwidth line says this one is both.
    assert!(Cartography.description().contains("map for structure"));
    assert!(Cartography.description().contains("summary for bytes"));
    assert!(!Cartography.description().contains('\t'));
}

/// Every constant §7.10 states, against the constant the code uses.
///
/// These are the numbers a re-proof could quietly move — the design calls
/// `DOMAIN` and the level count "output-defining and therefore normative" —
/// and nothing else in the tree would notice.
///
/// Mutation: `CONTOUR_LEVELS` 13 → 12 fails here with `left: 12, right: 13`,
/// and would also change the meaning of the plate's own invariant, since the
/// interval is what the fine-detail bound is measured against.
#[test]
fn every_number_the_design_states_is_the_number_the_code_uses() {
    use super::field::{
        DOMAIN, EQUALIZE, LATTICE_ORDERS, LATTICE_WEIGHTS, SEA_QUANTILE, STRETCH, WARP_AMP,
    };
    use super::places::{
        MAX_PORTS, MAX_ROADS, MAX_SETTLEMENTS, MAX_TRADE_ROUTES, REACH_GAUGE, TRUNK_FRACTION,
    };

    // §7.10, the sheet and the field.
    assert!((DOMAIN - 0.84).abs() < 1e-12, "the fold is the middle 84%");
    assert_eq!(LATTICE_ORDERS, [3, 4, 5, 6]);
    // `float_cmp` is denied tree-wide (§10), so the weights are compared term
    // by term against an exact bound rather than as an array.
    for (weight, expected) in LATTICE_WEIGHTS.iter().zip([1.0, 0.68, 0.34, 0.13]) {
        assert!(
            (weight - expected).abs() < 1e-12,
            "lattice weight {weight} is not {expected}"
        );
    }
    assert!((STRETCH - 1.75).abs() < 1e-12);
    assert!((SEA_QUANTILE - 0.34).abs() < 1e-12);
    assert!(
        (EQUALIZE - 0.25).abs() < 1e-12,
        "§7.10: equalisation is applied at 0.25, not 1.0"
    );
    assert!(
        (WARP_AMP - 0.075).abs() < 1e-12,
        "§7.10: a domain warp of ±7.5%"
    );

    // §7.10, the contour ladder.
    assert_eq!(CONTOUR_LEVELS, 13);
    assert_eq!(INDEX_EVERY, 5);
    assert_eq!(WATER_LINES.len(), 5, "§7.10: five offshore water lines");

    // §12.3's row.
    assert_eq!(MAX_SETTLEMENTS, 4_096);
    assert_eq!(MAX_ROADS, 8_192);
    assert_eq!(MAX_TRADE_ROUTES, 12);
    assert_eq!(MAX_PORTS, 64);
    assert_eq!(places::CAP_TOWNS, "carto_towns");
    assert_eq!(places::CAP_ROADS, "carto_roads");
    assert_eq!(places::CAP_ROUTES, "carto_routes");
    assert_eq!(places::CAP_PORTS, "carto_ports");

    // §7.10's mark table and §7.2.3's gauge.
    assert!((REACH_GAUGE - 3.2).abs() < 1e-12, "road reach is 3.2/√n");
    assert!((TRUNK_FRACTION - 0.04).abs() < 1e-12, "heaviest 4%");
    assert!(
        (PHASE_TWO_INK - 0.45).abs() < 1e-12,
        "§4.4.3: phase-2 functions are drawn at 45% ink"
    );
    // §7.10's settlement rank. The weights are checked *as weights* by
    // `the_settlement_rank_weighs_complexity_and_callers_as_the_design_says`;
    // what is pinned here is their value.
    assert!((places::RANK_CYCLOMATIC - 0.75).abs() < 1e-12);
    assert!((places::RANK_CALLERS - 0.55).abs() < 1e-12);
}

/// The ladder is thirteen levels above sea level with an index line every
/// fifth, and the interval is `(1 − sea)/13`.
///
/// Mutation: drawing `1..CONTOUR_LEVELS` instead of `1..=CONTOUR_LEVELS` — the
/// prototype's own loop, which drew twelve — fails here with
/// `left: 12, right: 13`.
#[test]
fn the_contour_ladder_is_thirteen_levels_with_an_index_line_every_fifth() {
    let survey = survey();
    assert_eq!(survey.contours.len(), CONTOUR_LEVELS);
    let steps: Vec<usize> = survey.contours.iter().map(|(step, _)| *step).collect();
    assert_eq!(steps, (1..=CONTOUR_LEVELS).collect::<Vec<_>>());
    let index_lines: Vec<usize> = steps
        .iter()
        .copied()
        .filter(|step| step % INDEX_EVERY == 0)
        .collect();
    assert_eq!(index_lines, vec![5, 10]);

    let stats = stats();
    let expected = (1.0 - stats.sea_level) / 13.0;
    assert!(
        (stats.interval - expected).abs() < 1e-12,
        "interval {} is not (1 - {})/13",
        stats.interval,
        stats.sea_level
    );
    // …and the levels really are above sea level and inside the range.
    assert!(stats.sea_level > 0.0 && stats.sea_level < 1.0);
}

/// §7.10's rank — `log2(1+instr_count) + 0.75·log2(1+cyclomatic) +
/// 0.55·log2(1+callers_in)` — weighing what the design says it weighs, to
/// within ±0.05 on each weight.
///
/// The previous version of this claim was a **tautology**:
/// `assert!((0.75_f64 - 0.75).abs() < 1e-12)`, which is true of the literal
/// and says nothing about the plate (review C6). What replaces it is four
/// hand-solved pairs that **bracket** each weight from both sides, so a weight
/// that moves in either direction is caught rather than only one that falls:
///
/// | pair | flips at | so it asserts |
/// |---|---|---|
/// | `(444, 1, 0)` vs `(63, 31, 0)` | 0.699 | the cyclomatic weight is **above** 0.699 |
/// | `(587, 1, 0)` vs `(63, 31, 0)` | 0.800 | …and **below** 0.800 |
/// | `(255, 1, 0)` vs `(63, 1, 15)` | 0.500 | the callers weight is **above** 0.500 |
/// | `(337, 1, 0)` vs `(63, 1, 15)` | 0.600 | …and **below** 0.600 |
///
/// Mutations, all four verified: `RANK_CYCLOMATIC` → 0.65 fails the first row,
/// → 0.85 fails the second, `RANK_CALLERS` → 0.45 fails the third, → 0.65
/// fails the fourth. (An earlier version of this test used slacker pairs and
/// stayed green at 0.85 and at 0.05 — which is why the brackets are solved
/// rather than picked.) The *values* are pinned separately by
/// `every_number_the_design_states_is_the_number_the_code_uses`: two claims,
/// two tests.
#[test]
fn the_settlement_rank_weighs_complexity_and_callers_as_the_design_says() {
    let rank = places::rank_of;
    // Complexity, bracketed.
    assert!(
        rank(63, 31, 0) > rank(444, 1, 0),
        "the cyclomatic weight is at or below 0.699: {:.4} vs {:.4}",
        rank(63, 31, 0),
        rank(444, 1, 0)
    );
    assert!(
        rank(63, 31, 0) < rank(587, 1, 0),
        "the cyclomatic weight is at or above 0.800: {:.4} vs {:.4}",
        rank(63, 31, 0),
        rank(587, 1, 0)
    );
    // Callers, bracketed.
    assert!(
        rank(63, 1, 15) > rank(255, 1, 0),
        "the callers weight is at or below 0.500: {:.4} vs {:.4}",
        rank(63, 1, 15),
        rank(255, 1, 0)
    );
    assert!(
        rank(63, 1, 15) < rank(337, 1, 0),
        "the callers weight is at or above 0.600: {:.4} vs {:.4}",
        rank(63, 1, 15),
        rank(337, 1, 0)
    );
    eprintln!(
        "rank brackets: cyclomatic in (0.699, 0.800), callers in (0.500, 0.600); the design \
         says 0.75 and 0.55"
    );

    // …and the rank the plate actually sorts on is this function: two
    // functions differing only in `cyclomatic`, ordered by the settlement
    // list rather than by the formula.
    let mut features = raw_features(Subject {
        functions: 4,
        edges_per_function: 0,
        ..Subject::default()
    });
    features.code.functions[0].instr_count = 444;
    features.code.functions[0].cyclomatic = 1;
    features.code.functions[0].callers_in = 0;
    features.code.functions[1].instr_count = 63;
    features.code.functions[1].cyclomatic = 31;
    features.code.functions[1].callers_in = 0;
    let address = crate::address::AddressMap::from_sections(&features.container.sections);
    let (drawn, _) = places::settlements(&features, shipped_terrain(), &address);
    let order: Vec<usize> = drawn.iter().map(|settlement| settlement.function).collect();
    let plain = order
        .iter()
        .position(|index| *index == 0)
        .expect("the plain function is drawn");
    let tangled = order
        .iter()
        .position(|index| *index == 1)
        .expect("the tangled function is drawn");
    assert!(
        tangled < plain,
        "the settlement list does not sort on `rank_of`: order {order:?}"
    );
}

// ---------------------------------------------------------------------------
// The normative invariant
// ---------------------------------------------------------------------------

/// A box low pass over a square field, `radius` cells, three passes — the
/// near-Gaussian a band-pass needs, by prefix sums so the cost does not grow
/// with the radius.
///
/// Edges are handled by shortening the window rather than by clamping the
/// value, so a residual taken against this is zero on a constant field
/// everywhere including the border — which
/// `the_low_pass_is_flat_on_a_flat_field` checks, because a band-pass built on
/// a broken low pass measures the low pass.
fn lowpass(values: &[f32], side: usize, radius: usize) -> Vec<f32> {
    let mut current = values.to_vec();
    let mut scratch = vec![0.0_f32; values.len()];
    let mut prefix = vec![0.0_f64; side + 1];
    for _ in 0..3 {
        for y in 0..side {
            prefix[0] = 0.0;
            for x in 0..side {
                prefix[x + 1] = prefix[x] + f64::from(current[y * side + x]);
            }
            for x in 0..side {
                let low = x.saturating_sub(radius);
                let high = (x + radius + 1).min(side);
                #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
                {
                    scratch[y * side + x] =
                        ((prefix[high] - prefix[low]) / (high - low) as f64) as f32;
                }
            }
        }
        for x in 0..side {
            prefix[0] = 0.0;
            for y in 0..side {
                prefix[y + 1] = prefix[y] + f64::from(scratch[y * side + x]);
            }
            for y in 0..side {
                let low = y.saturating_sub(radius);
                let high = (y + radius + 1).min(side);
                #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
                {
                    current[y * side + x] =
                        ((prefix[high] - prefix[low]) / (high - low) as f64) as f32;
                }
            }
        }
    }
    current
}

/// The band-pass's own control: on a constant field the low pass returns the
/// constant, so the residual is zero — and on a linear ramp it returns the
/// ramp, so a residual is not just measuring the slope.
///
/// This exists because the first version of [`lowpass`] was wrong in exactly
/// that way: it shifted the field by the radius, and the "fine band" it
/// reported was 1.63 contour intervals of what was actually the local
/// gradient. Every number the invariant test prints depends on this being
/// right, so it is checked rather than assumed.
#[test]
fn the_low_pass_is_flat_on_a_flat_field() {
    let side = 64;
    let flat = vec![0.37_f32; side * side];
    for value in lowpass(&flat, side, 7) {
        assert!((value - 0.37).abs() < 1e-6, "the low pass moved a constant");
    }
    #[allow(clippy::cast_precision_loss)]
    let ramp: Vec<f32> = (0..side * side)
        .map(|index| (index % side) as f32 / side as f32)
        .collect();
    let smooth = lowpass(&ramp, side, 5);
    // Away from the two edges the ramp survives: a residual over the interior
    // is the field's own detail and not the low pass's edge behaviour.
    for y in 0..side {
        for x in 16..side - 16 {
            let index = y * side + x;
            assert!(
                (smooth[index] - ramp[index]).abs() < 1e-3,
                "the low pass bent a ramp at ({x}, {y}): {} vs {}",
                smooth[index],
                ramp[index]
            );
        }
    }
}

/// How many closed contour loops the whole ladder traces — the count that goes
/// to infinity when the land turns to fur.
fn loop_count(terrain: &Terrain) -> usize {
    let sea = f64::from(terrain.sea);
    #[allow(clippy::cast_precision_loss)]
    let interval = (1.0 - sea) / CONTOUR_LEVELS as f64;
    (1..=CONTOUR_LEVELS)
        .map(|step| {
            #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
            let level = (sea + interval * step as f64) as f32;
            crate::field::contour::trace(&terrain.h, terrain.grid(), level).len()
        })
        .sum()
}

/// **§7.10's normative invariant**: the fine detail amplitude is less than one
/// contour interval.
///
/// > With those levels over a field whose fine noise had roughly one interval
/// > of amplitude, every octave spawned its own closed loop and the land
/// > turned to fur.
///
/// # What is measured, and why it is a difference rather than a band-pass
///
/// The first attempt band-passed the finished field below 24 cells and read
/// **1.63 intervals rms**, which looks like a flat violation and is not one:
/// most of that band is the *ridged spine's creases*, and a ridge is a
/// landform. `1 − |noise|` is C⁰ at every zero crossing, so a low-frequency
/// ridged term puts real power at every scale — and contours V-ing over a
/// ridge line is what a contour map of mountains looks like, not fur.
///
/// So the amplitude of "the fine detail" is measured as the **difference the
/// fine term makes**: the shipped field minus the same field with the crinkle
/// removed, everything else held. That is exactly the quantity §7.10 bounds,
/// it is immune to how much power the landform terms happen to have at fine
/// scales, and it is measured *after* the blur, the normalisation and the
/// equalisation, so it is the amplitude that reaches the contour rather than
/// the constant in the source.
///
/// The consequence is measured too, and swept: the closed-loop count over all
/// thirteen levels at 1×, 4× and 8× the shipped crinkle. That curve is the
/// fur.
///
/// Mutation: `CRINKLE_AMP` 0.030 → 0.240 — the ×8 row, made permanent — fails
/// with `the crinkle reaches 3.5403 of a contour interval, so it can spawn a
/// loop of its own`, and the printed sweep says what that costs: 45 closed
/// loops become 196.
#[test]
fn fine_detail_stays_under_one_contour_interval() {
    let shipped = shipped_terrain();
    let bare = bare_terrain();
    let amplitude = |terrain: &Terrain| difference_amplitude(terrain, bare, None);

    let (rms, peak) = amplitude(shipped);
    let loops = loop_count(shipped);
    let bare_loops = loop_count(bare);

    // The octave count's own consequence, at the shipped resolution: the
    // fourth octave is 33 px at 2048², which is fine detail with a landform's
    // amplitude, and the question it was weighed on is whether it spawns
    // loops of its own.
    let four_octave = terrain_at(Tuning {
        warp: Warping::Flow(FOUR_OCTAVE_FLOW),
        ..Tuning::SHIPPED
    });
    let four_octave_loops = loop_count(&four_octave);

    // The fur, swept: the same field with the fine term multiplied.
    let mut sweep = Vec::new();
    for multiple in [4.0_f64, 8.0] {
        let furred = terrain_at(Tuning {
            crinkle: field::CRINKLE_AMP * multiple,
            ..Tuning::SHIPPED
        });
        sweep.push((multiple, amplitude(&furred), loop_count(&furred)));
    }

    eprintln!(
        "fine detail: no crinkle — {bare_loops} closed loops; shipped — rms {rms:.4}, peak \
         {peak:.4} intervals, {loops} loops; a four-octave warp — {four_octave_loops} loops"
    );
    for (multiple, (rms, peak), loops) in &sweep {
        eprintln!(
            "             ×{multiple:>3} crinkle — rms {rms:.4}, peak {peak:.4} intervals, \
             {loops} loops"
        );
    }

    assert!(
        peak < 1.0,
        "the crinkle reaches {peak:.4} of a contour interval, so it can spawn a loop of its own"
    );
    assert!(rms < 0.35, "the crinkle's rms is {rms:.4} of an interval");
    // …and the bound is not vacuous: at 8× it is violated, and the loop count
    // says what that costs.
    let (_, (_, worst_peak), worst_loops) = sweep[sweep.len() - 1];
    assert!(
        worst_peak > 1.0,
        "even at 8× the crinkle only reaches {worst_peak:.4} intervals, so the bound above is \
         not measuring anything reachable"
    );
    assert!(
        worst_loops > loops + loops / 4,
        "8× the crinkle traces {worst_loops} loops against the plate's {loops}, which is not the \
         fur §7.10 records"
    );
}

/// §7.10: "histogram equalisation… **is applied at 0.25, not 1.0**", because
/// "equalisation amplifies noise in flat regions by the local slope of the
/// CDF, which is exactly where the field is flattest".
///
/// The design's own reasoning, measured in its own terms: the amplification an
/// equal-area remap applies is the **slope of the CDF**, so the place to look
/// is where the height histogram is densest, and the thing to look at is the
/// *fine term's* amplitude rather than the field's — the same difference
/// measurement the invariant above uses, for the same reason.
///
/// Two rows, both printed: everywhere, and on the densest quartile of the
/// histogram. Whoever reads `EQUALIZE = 0.25` next and thinks it looks like a
/// half-finished job finds this.
///
/// Mutation: `EQUALIZE` 0.25 → 1.0 fails with `full equalisation lifts the
/// fine term from 0.2169 to 0.2169 intervals` — the degenerate form, because
/// the plate and the control are then the same field, and 0.2169 is the
/// amplitude 1.0 produces against the shipped 0.1868. Either way the pair is
/// the finding: ×1.16 everywhere and ×1.30 on the densest ground.
#[test]
fn histogram_equalisation_is_applied_at_a_quarter_because_one_would_amplify_the_flats() {
    let full = terrain_at(Tuning {
        equalize: 1.0,
        ..Tuning::SHIPPED
    });
    let full_bare = terrain_at(Tuning {
        equalize: 1.0,
        crinkle: 0.0,
        ..Tuning::SHIPPED
    });

    // One cell set for both treatments, chosen on the *shipped* field.
    let dense = dense_cells(shipped_terrain());
    let (rms, _) = difference_amplitude(shipped_terrain(), bare_terrain(), None);
    let (dense_rms, dense_peak) =
        difference_amplitude(shipped_terrain(), bare_terrain(), Some(&dense));
    let (full_rms, _) = difference_amplitude(&full, &full_bare, None);
    let (full_dense_rms, full_dense_peak) = difference_amplitude(&full, &full_bare, Some(&dense));
    eprintln!(
        "equalisation, the crinkle's amplitude in intervals: everywhere 0.25 -> {rms:.4}, \
         1.0 -> {full_rms:.4}; on the densest quartile of the shipped histogram 0.25 -> \
         {dense_rms:.4} (peak {dense_peak:.4}), 1.0 -> {full_dense_rms:.4} (peak \
         {full_dense_peak:.4})"
    );
    assert!(
        full_rms > rms * 1.10,
        "full equalisation lifts the fine term from {rms:.4} to {full_rms:.4} intervals, which \
         is not the amplification §7.10 rejects it for"
    );
    // …and it lifts it *hardest where the histogram is densest*, which is the
    // half of the design's sentence that makes 0.25 the answer rather than 0.
    let dense_ratio = full_dense_rms / dense_rms;
    let everywhere_ratio = full_rms / rms;
    assert!(
        dense_ratio > everywhere_ratio,
        "equalisation lifts the densest ground by ×{dense_ratio:.3} and the whole field by \
         ×{everywhere_ratio:.3}, so the damage is not where §7.10 says it is"
    );
}

// ---------------------------------------------------------------------------
// The warp
// ---------------------------------------------------------------------------

/// The stage-3 candidates, as live rows: no warp, the prototype's
/// displacement, the shipped three-octave flow, and the four-octave flow the
/// octave count was chosen against.
fn warp_candidates() -> [(&'static str, Warping); 6] {
    [
        ("none", Warping::None),
        (
            "displacement 0.075 (the prototype)",
            Warping::Displacement(field::WARP_AMP),
        ),
        // Read out of `Tuning::SHIPPED` and not out of `field::WARP`, because
        // those are two different claims: this row has to be *the plate's*
        // warp, so that changing the plate's warp changes what is measured.
        // Measured — the first version of this row named `field::WARP`
        // directly and stayed green when `Tuning::SHIPPED` was set to
        // `Warping::None`, which is §11.8.1 rule 1's nearly-vacuous
        // assertion caught by doing the mutation.
        ("the shipped stage 3", Tuning::SHIPPED.warp),
        (
            "flow, four octaves",
            Warping::Flow(Curl {
                octaves: 4,
                ..field::WARP
            }),
        ),
        (
            "flow, persistence 0.5 (equal-gradient)",
            Warping::Flow(Curl {
                persistence: 0.5,
                ..field::WARP
            }),
        ),
        (
            "flow, four steps (26% cheaper)",
            Warping::Flow(Curl {
                steps: 4,
                ..field::WARP
            }),
        ),
    ]
}

/// The ladder [`field::WARP_OCTAVES`] was chosen against: the same flow one
/// octave longer, whose finest wavelength is 33 px at 2048² rather than 99.
const FOUR_OCTAVE_FLOW: Curl = Curl {
    octaves: 4,
    ..field::WARP
};

/// **The fold margin** — the property the choice of stage 3 actually rests
/// on, measured over eight fields against the prototype's displacement.
///
/// This is a premise of §7.10's sheet — "the address ↔ sheet correspondence…
/// local **both ways**" — and not a quality bar: `place` is the inverse of
/// the map the field was sampled through, and an inverse of a folded map is
/// not a function.
///
/// # What review C4 changed here
///
/// The first version of this test measured one field and reported the flow's
/// margin as an ornament to an inverse-accuracy argument that turned out to
/// be wrong (see [`field::WARP`]). The argument that survives is this one, so
/// it is now the sweep: **eight fields, both maps, the displacement's margin
/// asserted against the flow's** rather than merely printed.
///
/// Two measurement corrections came out of re-taking it, both of which change
/// numbers this plate had published:
///
/// * `det J` by central differences at `h` = 1/4096 — the width the first
///   version used — **is not resolved for a four-octave ladder**. That ladder
///   filaments, its third derivative is enormous, and the estimate reads
///   −5.99 at 1/4096 and +0.71 at 1e-5 on the same eight fields. The shipped
///   three-octave map reads 0.9687 and 0.9689 at those two widths, so it is
///   resolved at both; the sweep is taken at 1e-5 regardless, because a
///   measurement that moves by a factor of eight with its own step size is
///   not a measurement.
/// * The fourth octave therefore does **not** fold the flow, pointwise, and
///   the claim that it did is withdrawn. What it does do is turn the sheet
///   over at the resolution the plate samples it: the cell-quad rows below
///   use no finite differences at all — they advect a grid and take the
///   signed area of each cell's image — and at 1/384 the four-octave ladder
///   inverts 546 cells while the shipped one inverts none, with its smallest
///   cell still 0.82 of its own area.
///
/// Mutations, all four run and quoted: `WARP_STEPS` 8 → 1 fails with "the
/// flow folded on 2.9080% of a field, lowest det J -5.4753"; `WARP_STEPS`
/// 8 → 4 with "det J comes within 0.8275 of folding on one of the eight
/// fields"; `WARP_OCTAVES` 3 → 4 with the same assertion at 0.6653 (the
/// cell-quad row would have caught it too, but the margin row gets there
/// first); `WARP_AMP` 0.075 → 0.05 with "the flow's worst margin over eight
/// fields is 0.9895 against the displacement's best 0.5442", which is the
/// comparison this test exists to keep honest.
#[test]
fn the_warp_never_folds_the_sheet_over_itself() {
    use crate::field::noise::Noise;
    // The finite-difference width, chosen by the refinement above rather than
    // inherited: 1e-5 resolves every ladder in the table.
    const H: f64 = 1e-5;
    // Read out of the plate's own tuning, so that changing the plate's stage
    // 3 changes what is measured — and so that a plate that stopped warping
    // with a flow could not pass this test at all.
    let Warping::Flow(shipped) = Tuning::SHIPPED.warp else {
        panic!("this test measures the plate's stage 3, which is no longer a flow")
    };

    // `det J`, the peak displacement, and the peak `|∇d|` of one map over one
    // field. `|∇d|` is the spectral norm of the Jacobian of `d = f − I`, and
    // it is here because it is the contraction threshold: a one-shot map with
    // `|∇d| < 1` can be inverted by fixed-point iteration and one with
    // `|∇d| > 1` cannot, which is the other half of the margin story.
    let survey = |map: &dyn Fn(f64, f64) -> (f64, f64), cells: u32| -> FoldSurvey {
        let (mut lowest, mut folded, mut peak, mut gradient) =
            (f64::MAX, 0.0_f64, 0.0_f64, 0.0_f64);
        for row in 0..cells {
            for column in 0..cells {
                let x = (f64::from(column) + 0.5) / f64::from(cells);
                let y = (f64::from(row) + 0.5) / f64::from(cells);
                let (xr, yr) = map(x + H, y);
                let (xl, yl) = map(x - H, y);
                let (xu, yu) = map(x, y + H);
                let (xd, yd) = map(x, y - H);
                let (a, b) = ((xr - xl) / (2.0 * H), (xu - xd) / (2.0 * H));
                let (c, d) = ((yr - yl) / (2.0 * H), (yu - yd) / (2.0 * H));
                lowest = lowest.min(a * d - b * c);
                folded += f64::from(u8::from(a * d - b * c < 0.0));
                let (fx, fy) = map(x, y);
                peak = peak.max((fx - x).abs().max((fy - y).abs()));
                // Spectral norm of `[[a − 1, b], [c, d − 1]]`.
                let (a, d) = (a - 1.0, d - 1.0);
                let trace = a * a + b * b + c * c + d * d;
                let determinant = a * d - b * c;
                gradient = gradient.max(libm::sqrt(
                    0.5 * (trace
                        + libm::sqrt((trace * trace - 4.0 * determinant * determinant).max(0.0))),
                ));
            }
        }
        FoldSurvey {
            lowest,
            folded: 100.0 * folded / f64::from(cells * cells),
            peak,
            gradient,
        }
    };

    // ---- eight fields, the two constructions -----------------------------
    let (mut flow_worst, mut flow_folded, mut flow_peak) = (f64::MAX, 0.0_f64, 0.0_f64);
    let (mut disp_worst, mut disp_folded) = (f64::MIN, 0.0_f64);
    let (mut disp_best, mut disp_gradient) = (f64::MAX, 0.0_f64);
    for field_index in 1..=8_u64 {
        let noise = Noise::from_u64(0x5EED_CA27_0000_0000 + field_index);
        let flow = survey(&|x, y| shipped.advect(noise, x, y), 48);
        let displacement = survey(&|x, y| noise.warp(x, y, field::WARP_AMP), 48);
        eprintln!(
            "field {field_index}: the flow's det J >= {:7.4} (folded {:.3}%), the displacement's \
             >= {:7.4} (folded {:.3}%, |grad d| {:.4})",
            flow.lowest,
            flow.folded,
            displacement.lowest,
            displacement.folded,
            displacement.gradient
        );
        flow_worst = flow_worst.min(flow.lowest);
        flow_folded = flow_folded.max(flow.folded);
        flow_peak = flow_peak.max(flow.peak);
        disp_worst = disp_worst.max(displacement.lowest);
        disp_best = disp_best.min(displacement.lowest);
        disp_folded = disp_folded.max(displacement.folded);
        disp_gradient = disp_gradient.max(displacement.gradient);
    }
    eprintln!(
        "over eight fields: the flow's margin is {flow_worst:.4} at worst (realised displacement \
         {flow_peak:.4}), the displacement's {disp_best:.4}-{disp_worst:.4} with |grad d| peaking \
         at {disp_gradient:.4}"
    );

    // ---- and against the ladder this construction came from --------------
    // Review C4 asks whether this plate's step count is as safe as the
    // orrery's. Same eight fields, same statistic, both at eight steps.
    let mut published_worst = f64::MAX;
    for field_index in 1..=8_u64 {
        let noise = Noise::from_u64(0x5EED_CA27_0000_0000 + field_index);
        let published = survey(&|x, y| SECTION_7_8_LADDER.advect(noise, x, y), 32);
        published_worst = published_worst.min(published.lowest);
    }
    eprintln!(
        "§7.8's published ladder on the same eight fields: det J >= {published_worst:.4} against \
         this plate's {flow_worst:.4}"
    );

    // ---- the step count is what buys the margin --------------------------
    let noise = Noise::from_u64(0x5EED_CA27_0000_0001);
    for steps in [1_u32, 2, 4, 8, 16] {
        let step = survey(&|x, y| Curl { steps, ..shipped }.advect(noise, x, y), 48);
        eprintln!(
            "  steps {steps:>2}: det J >= {:7.4}, folded {:6.3}%, peak displacement {:.4}",
            step.lowest, step.folded, step.peak
        );
    }

    // ---- the artefact-free test: signed areas of advected cells ----------
    let turned_over = |curl: Curl, cells: usize| -> (usize, f64) {
        let mut grid = vec![(0.0_f64, 0.0_f64); (cells + 1) * (cells + 1)];
        for row in 0..=cells {
            for column in 0..=cells {
                #[allow(clippy::cast_precision_loss)]
                let (x, y) = (column as f64 / cells as f64, row as f64 / cells as f64);
                grid[row * (cells + 1) + column] = curl.advect(noise, x, y);
            }
        }
        let (mut inverted, mut smallest) = (0_usize, f64::MAX);
        for row in 0..cells {
            for column in 0..cells {
                let p00 = grid[row * (cells + 1) + column];
                let p10 = grid[row * (cells + 1) + column + 1];
                let p11 = grid[(row + 1) * (cells + 1) + column + 1];
                let p01 = grid[(row + 1) * (cells + 1) + column];
                let area = 0.5
                    * ((p00.0 * p10.1 - p10.0 * p00.1)
                        + (p10.0 * p11.1 - p11.0 * p10.1)
                        + (p11.0 * p01.1 - p01.0 * p11.1)
                        + (p01.0 * p00.1 - p00.0 * p01.1));
                #[allow(clippy::cast_precision_loss)]
                let unit = 1.0 / (cells as f64 * cells as f64);
                inverted += usize::from(area <= 0.0);
                smallest = smallest.min(area / unit);
            }
        }
        (inverted, smallest)
    };
    let cells = 384;
    let (shipped_inverted, shipped_smallest) = turned_over(shipped, cells);
    let (four_inverted, four_smallest) = turned_over(FOUR_OCTAVE_FLOW, cells);
    eprintln!(
        "advected cells at 1/{cells}: the shipped ladder turns over {shipped_inverted} \
         (smallest {shipped_smallest:.4} of its own area), four octaves turns over \
         {four_inverted} (smallest {four_smallest:.4})"
    );

    // ---- what all of that is asserting -----------------------------------
    assert!(
        flow_folded <= 0.0,
        "the flow folded on {flow_folded:.4}% of a field, lowest det J {flow_worst:.4}"
    );
    assert!(
        flow_worst > 0.9,
        "det J comes within {flow_worst:.4} of folding on one of the eight fields, which is not \
         the margin the plate's premise is made of"
    );
    // The comparison C4 asks for: the flow is invertible by construction, the
    // displacement is invertible on the fields we happened to look at. Three
    // times the margin is the measurable form of that difference.
    assert!(
        flow_worst > disp_worst * 3.0,
        "the flow's worst margin over eight fields is {flow_worst:.4} against the \
         displacement's best {disp_worst:.4}, so the two constructions are no longer \
         distinguishable by the property the choice rests on"
    );
    assert!(
        disp_worst < 0.35,
        "the displacement's margin is now {disp_worst:.4} at its best over eight fields; if the \
         ladder has changed, `field::WARP`'s table needs re-reading"
    );
    // §7.10 asks for ±7.5%; a flow map is a composition rather than a sum, so
    // the realised displacement is measured and is below the nominal.
    assert!(
        flow_peak < field::WARP_AMP * 2.0,
        "peak displacement {flow_peak:.4} against a nominal {:.4}",
        field::WARP_AMP
    );
    // The octave count is chosen against the resolution of the sheet, not
    // against a fold in the continuum: see this test's doc comment.
    assert_eq!(
        shipped_inverted, 0,
        "the shipped ladder turns over {shipped_inverted} of the sheet's own cells, smallest \
         area {shipped_smallest:.4}"
    );
    assert!(
        four_inverted > 100,
        "the four-octave ladder now turns over only {four_inverted} cells, so the octave count \
         is no longer decided by the sheet's resolution and `field::WARP` needs re-reading"
    );
    // The contraction threshold, which is why the displacement's inverse has
    // to be Newton's rather than the obvious iteration
    // (`the_warp_inverse_round_trips_to_a_fraction_of_a_pixel` measures the
    // consequence).
    assert!(
        disp_gradient > 1.0,
        "the displacement's |grad d| now peaks at {disp_gradient:.4}, below the contraction \
         threshold, so fixed-point iteration would invert it and both warp doc comments need \
         re-reading"
    );
    // C4's last question: this plate's steps against the ladder the flow came
    // from.
    assert!(
        flow_worst > published_worst,
        "this plate's margin {flow_worst:.4} is no longer at least §7.8's published ladder's \
         {published_worst:.4} at the same step count"
    );
}

/// §7.8's warp ladder as that section publishes it — velocity 0.06, four
/// octaves at lacunarity 3, persistence 0.62, eight midpoint steps.
///
/// **Written out rather than imported.** §7.2.6 forbids a plate reaching into
/// another plate's module and `scripts/lint-wall.sh` enforces it, which is
/// right: this is a comparison against a *published ladder*, not a live
/// dependency on the orrery's constants. If §7.8's ladder changes, this row
/// keeps measuring the ladder the comparison was made against and the
/// sentence in `field::WARP` that quotes it says which one that is.
const SECTION_7_8_LADDER: Curl = Curl {
    displacement: 0.06,
    frequency: 2.3,
    lacunarity: 3.0,
    persistence: 0.62,
    octaves: 4,
    steps: 8,
};

/// What one field's fold survey reports.
struct FoldSurvey {
    /// The smallest `det J` seen.
    lowest: f64,
    /// The share of samples where it was negative.
    folded: f64,
    /// The largest displacement, in units of the sheet.
    peak: f64,
    /// The largest `|∇d|`, the contraction threshold's statistic.
    gradient: f64,
}

/// The inverse round-trips: a settlement is placed through the reverse of the
/// map its own ground was sampled through, so the two agree to a fraction of
/// a pixel — **and the displacement's inverse is a live row, converged, so
/// that nobody re-publishes the claim review C4 took out.**
///
/// The claim that was here — "a displacement warp has no exact inverse" — is
/// false, and the 290× that followed from it compared an unconverged inverse
/// against a converged one. The three constructions are now measured side by
/// side on the same field and the same 80² grid:
///
/// | inverting the displacement | peak error | at 2048² |
/// |---|---|---|
/// | the prototype's reflected one-shot, `2p − f(p)` | 4.375e-2 | 89.59 px |
/// | fixed point, `p ← q − d(p)`, eight iterations | 1.054e-2 | 21.59 px |
/// | **Newton, six iterations** | **9.825e-14** | **0.0000 px** |
///
/// So an accurate inverse of the displacement exists and costs six fixed
/// iterations. Fixed point does not get there because `|∇d|` peaks at 1.0731
/// over the eight fields of `the_warp_never_folds_the_sheet_over_itself` —
/// above the contraction threshold, which is the same margin story from the
/// other side — and Newton does, because `det J` stays positive **on the
/// fields we have looked at**.
///
/// What the flow's row buys is therefore not accuracy that the displacement
/// cannot reach. It is that [`Curl::reversed`] is the *same ladder run
/// backwards*: the same code, the same fixed cost, no Jacobian, no
/// convergence to check (§10 mechanism 4), and an inverse that exists because
/// of how the map is built rather than because eight seeds happened to
/// behave.
///
/// Mutation: using `WARP.advect` instead of `WARP.reversed().advect` in
/// `Terrain::place` — the sign error a reader of the two calls would make —
/// is caught by `a_settlement_stands_on_the_ground_its_own_bytes_made`, which
/// is the test that drives the plate's own placement; this one measures the
/// map.
#[test]
fn the_warp_inverse_round_trips_to_a_fraction_of_a_pixel() {
    let noise = crate::field::noise::Noise::from_u64(0x5EED_CA27_0000_0002);
    let mut worst: Vec<(&str, f64)> = Vec::new();
    for (name, warping) in warp_candidates() {
        let mut peak = 0.0_f64;
        for row in 0..80 {
            for column in 0..80 {
                let x = (f64::from(column) + 0.5) / 80.0;
                let y = (f64::from(row) + 0.5) / 80.0;
                let (fx, fy) = warping.forward(noise, x, y);
                let (bx, by) = warping.inverse(noise, fx, fy);
                peak = peak.max((bx - x).abs().max((by - y).abs()));
            }
        }
        // A fold survey for the same candidate, so the two properties the
        // ladder is chosen on are printed side by side. At the width the
        // refinement in `the_warp_never_folds_the_sheet_over_itself` settled
        // on, because 1/4096 does not resolve the four-octave row.
        if let Warping::Flow(curl) = warping {
            let mut lowest = f64::MAX;
            let mut folded = 0.0_f64;
            for row in 0..96 {
                for column in 0..96 {
                    let x = (f64::from(column) + 0.5) / 96.0;
                    let y = (f64::from(row) + 0.5) / 96.0;
                    let det = curl.jacobian_determinant(noise, x, y, 1e-5);
                    lowest = lowest.min(det);
                    folded += f64::from(u8::from(det < 0.0));
                }
            }
            eprintln!(
                "   {name:>38}: det J >= {lowest:7.4}, folded {:.3}%",
                100.0 * folded / 9216.0
            );
        }
        worst.push((name, peak));
    }
    for (name, peak) in &worst {
        eprintln!(
            "inverse round trip: {name:>38} — {peak:.3e} of the sheet, {:.2} px at 2048²",
            peak * 2048.0
        );
    }

    // The displacement inverted properly, which is review C4's refutation
    // kept live: an iteration count fixed at eight (§10 mechanism 4 — a fixed
    // count, never a convergence test), reported rather than iterated
    // against.
    let displacement = |x: f64, y: f64| noise.warp(x, y, field::WARP_AMP);
    let (mut fixed_point, mut newton) = (0.0_f64, 0.0_f64);
    for row in 0..80 {
        for column in 0..80 {
            let x = (f64::from(column) + 0.5) / 80.0;
            let y = (f64::from(row) + 0.5) / 80.0;
            let (qx, qy) = displacement(x, y);
            let (mut px, mut py) = (qx, qy);
            for _ in 0..8 {
                let (fx, fy) = displacement(px, py);
                px = qx - (fx - px);
                py = qy - (fy - py);
            }
            fixed_point = fixed_point.max((px - x).abs().max((py - y).abs()));
            let (mut nx, mut ny) = (qx, qy);
            for _ in 0..6 {
                let (fx, fy) = displacement(nx, ny);
                let h = 1e-5;
                let (xr, yr) = displacement(nx + h, ny);
                let (xl, yl) = displacement(nx - h, ny);
                let (xu, yu) = displacement(nx, ny + h);
                let (xd, yd) = displacement(nx, ny - h);
                let (a, b) = ((xr - xl) / (2.0 * h), (xu - xd) / (2.0 * h));
                let (c, d) = ((yr - yl) / (2.0 * h), (yu - yd) / (2.0 * h));
                let det = a * d - b * c;
                if det.abs() < 1e-12 {
                    break;
                }
                let (rx, ry) = (fx - qx, fy - qy);
                nx -= (d * rx - b * ry) / det;
                ny -= (a * ry - c * rx) / det;
            }
            newton = newton.max((nx - x).abs().max((ny - y).abs()));
        }
    }
    eprintln!(
        "inverting the displacement: fixed point (8 iterations) {fixed_point:.3e} = {:.2} px, \
         Newton (6 iterations) {newton:.3e} = {:.4} px",
        fixed_point * 2048.0,
        newton * 2048.0
    );

    let flow = worst
        .iter()
        .find(|(name, _)| name.contains("shipped"))
        .expect("the shipped map is a candidate")
        .1;
    let reflected = worst
        .iter()
        .find(|(name, _)| name.contains("displacement"))
        .expect("the displacement control is a candidate")
        .1;
    assert!(
        flow * 2048.0 < 0.5,
        "the flow's inverse misses by {:.2} px at 2048²",
        flow * 2048.0
    );
    assert!(
        flow * 20.0 < reflected,
        "the flow's reverse ladder ({flow:.3e}) is no longer decisively better than the \
         prototype's reflected one-shot ({reflected:.3e}), which is the only inverse comparison \
         this plate ever claimed"
    );
    // C4, asserted rather than remembered: the displacement *can* be inverted
    // accurately, so the choice of stage 3 does not rest on this.
    assert!(
        newton * 2048.0 < 0.01,
        "six Newton steps invert the displacement to {:.4} px, so review C4's refutation no \
         longer reproduces and `field::WARP`'s argument needs re-reading",
        newton * 2048.0
    );
    assert!(
        fixed_point * 2048.0 > 10.0,
        "fixed-point iteration now inverts the displacement to {:.2} px, so |∇d| has dropped \
         below the contraction threshold and the margin table needs re-reading",
        fixed_point * 2048.0
    );
}

/// **The plate's own placement round-trips**: the sheet position `place` gives
/// a file offset reads back, through `address_at`, as that offset.
///
/// This is the assertion review C2 found missing, and it is the one the whole
/// warp argument rests on. `the_warp_inverse_round_trips_to_a_fraction_of_a_pixel`
/// drives `Warping::inverse` directly, so it proves a property of the *map*
/// and says nothing about whether the plate calls it: mutating
/// `Terrain::place` from `.inverse` to `.forward` left all 29 tests green.
/// This test goes through the plate's own two entry points and nothing else,
/// which is why the round trip is quoted in **fold cells** — the unit a
/// settlement's position actually resolves, `1/1024` of the address square at
/// `PLACE_ORDER` 10, or 1.68 px at 2048².
///
/// Mutation: `.inverse` → `.forward` in `Terrain::place` fails with
/// `the median settlement lands 57.00 fold cells from its own bytes` — 96 px
/// at 2048², the town on somebody else's hill. (The first version of this
/// line said 128, which was an expectation rather than a reading: 57.00 is
/// what the run prints.)
#[test]
fn a_settlement_stands_on_the_ground_its_own_bytes_made() {
    let terrain = shipped_terrain();
    let fold = terrain.fold();
    let file_size = sample().input.file_size;
    // The distance is measured on the **address square**, in fold cells, and
    // not in bytes: at `PLACE_ORDER` 10 a 32 KiB subject has 32 cells to the
    // byte, so a byte count would read zero however far the mark had moved.
    let side = f64::from(crate::field::hilbert::side(field::PLACE_ORDER));

    let mut errors: Vec<f64> = Vec::new();
    for step in 0..512_u64 {
        let offset = step * file_size / 512;
        let (u, v) = terrain.place(offset);
        let back = terrain.address_at(u, v);
        let (wanted_x, wanted_y) = fold.lattice_point(offset);
        let (got_x, got_y) = fold.lattice_point(back);
        let error = ((got_x - wanted_x).abs()).max((got_y - wanted_y).abs()) * side;
        errors.push(error);
    }
    errors.sort_by(f64::total_cmp);
    let median = errors[errors.len() / 2];
    let p95 = errors[errors.len() * 95 / 100];
    let worst = errors[errors.len() - 1];
    eprintln!(
        "placement round trip over 512 offsets: median {median:.2} fold cells, p95 {p95:.2}, \
         worst {worst:.2} (one cell is 1.68 px at 2048²)"
    );
    assert!(
        median < 2.0,
        "the median settlement lands {median:.2} fold cells from its own bytes"
    );
    assert!(
        p95 < 8.0,
        "the 95th-percentile settlement lands {p95:.2} fold cells from its own bytes"
    );
}

/// §7.10's first recorded failure, guarded: **the coast must not be the
/// frame** — and each of the two controls moves its own ring, not the
/// other's.
///
/// Review C5: the commit that added [`field::EDGE_SHORE`](super::field) and
/// `field::OCEAN_FLOOR` shipped with nothing measuring what they do —
/// `EDGE_SHORE` → 1.0 and `OCEAN_FLOOR` → 0 both left the suite green and no
/// test mentioned the border band. They are two mechanisms at two radii, and
/// a single band cannot tell them apart:
///
/// * `OCEAN_FLOOR` is a hard fall **outside the address square**, and `DOMAIN`
///   puts the square's edge 8% of the sheet in (`(1 − DOMAIN)/2` = 0.08). Its
///   ring is the sheet's outermost 4% — the **frame**, where the border rule
///   and the marginal index live.
/// * `EDGE_SHORE` pulls the wobbled superellipse *inside* the square, from
///   1.00 of its half-width to 0.92, so the warp's realised displacement —
///   0.0781 on one field and up to 0.1002 over the eight the fold test
///   sweeps — cannot carry a coastline out through that 0.08 of margin.
///   Its ring is the **shoulder**, 8–12% of the sheet in: the width of the
///   displacement, just inside the square's own edge.
///
/// So the measurement is two rings × two controls over two subjects — the
/// ordinary sample, and a uniformly high country (a flat entropy curve),
/// which is the shape `kernel32`'s north-west plateau has and the one that
/// pushes land at the boundary. Land is read off the height field, so no ink
/// is in it, and at [`Tuning::PROBE_GRID`] because this is a comparison
/// between tunings. The ordering is the same at the shipped
/// [`GRID`](super::field): the sample's frame ring reads 0.00% shipped
/// against 0.43% with the floor removed, and its shoulder ring 0.24% against
/// 4.91% with the shore at the square's edge.
///
/// Live at 192², printed on every run:
///
/// | subject | ring | shipped | no ocean floor | shore at the square's edge |
/// |---|---|---|---|---|
/// | the sample | frame, outer 4% | 0.00% | 5.82% | 0.00% |
/// | the sample | shoulder, 8–12% in | 1.26% | 1.36% | 9.70% |
/// | a high country | frame, outer 4% | 4.87% | 13.07% | 4.73% |
/// | a high country | shoulder, 8–12% in | 14.94% | 14.96% | 23.56% |
///
/// Each control moves its own ring by 5.82–8.62 points and the other's by at
/// most 0.14, which is the attribution as well as the guard.
///
/// Mutation: `OCEAN_FLOOR` → 0.0 makes the frame row's difference exactly
/// 0.00 and fails with "removing the ocean floor moves the frame ring by 0.00
/// points, so nothing is keeping the coast off the plate's edge";
/// `EDGE_SHORE` → 1.0 does the same to the shoulder row.
#[test]
fn the_country_stays_inside_its_own_sheet() {
    // The share of one ring of the sheet, in percent, that is above sea
    // level. Depth is measured from the nearest edge, so a ring is a frame of
    // constant width rather than a disc.
    let ring_land = |terrain: &Terrain, inner: f64, outer: f64| -> f64 {
        let grid = terrain.grid();
        #[allow(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss
        )]
        let depth_of = |fraction: f64| ((grid as f64 * fraction) as usize).max(1);
        let (lo, hi) = (depth_of(inner), depth_of(outer));
        let (mut land, mut total) = (0_usize, 0_usize);
        for gy in 0..grid {
            for gx in 0..grid {
                let depth = gx.min(gy).min(grid - 1 - gx).min(grid - 1 - gy);
                if depth < lo || depth >= hi {
                    continue;
                }
                total += 1;
                if terrain.h[gy * grid + gx] > terrain.sea {
                    land += 1;
                }
            }
        }
        #[allow(clippy::cast_precision_loss)]
        {
            100.0 * land as f64 / total.max(1) as f64
        }
    };
    // The frame is the outermost 4% of the sheet; the shoulder is the 8–12%
    // ring, which straddles the address square's own edge at 8%.
    let frame = |terrain: &Terrain| ring_land(terrain, 0.0, 0.04);
    let shoulder = |terrain: &Terrain| ring_land(terrain, 0.08, 0.12);

    for (label, features) in [
        ("the sample", sample().clone()),
        (
            "a uniformly high country",
            features_for(Subject {
                flat_entropy: true,
                ..Subject::default()
            }),
        ),
    ] {
        let seeds = crate::seed::PlateSeeds::from_features(ID, &features).expect("a fingerprint");
        let build = |tuning: Tuning| {
            Terrain::build_with(
                &features,
                &seeds.layer_seed(LAYER_WARP),
                &seeds.layer_seed(LAYER_RELIEF),
                probe(tuning),
            )
        };
        let shipped = build(Tuning::SHIPPED);
        let no_floor = build(Tuning {
            ocean_floor: 0.0,
            ..Tuning::SHIPPED
        });
        let wide_shore = build(Tuning {
            edge_shore: 1.0,
            ..Tuning::SHIPPED
        });

        let (frame_shipped, frame_no_floor, frame_wide) =
            (frame(&shipped), frame(&no_floor), frame(&wide_shore));
        let (shoulder_shipped, shoulder_no_floor, shoulder_wide) = (
            shoulder(&shipped),
            shoulder(&no_floor),
            shoulder(&wide_shore),
        );
        eprintln!(
            "{label} at 192², land in the frame ring (outer 4%): shipped {frame_shipped:.2}%, \
             without the ocean floor {frame_no_floor:.2}%, with the shore at the square's edge \
             {frame_wide:.2}%"
        );
        eprintln!(
            "{label} at 192², land in the shoulder ring (8–12% in): shipped \
             {shoulder_shipped:.2}%, without the ocean floor {shoulder_no_floor:.2}%, with the \
             shore at the square's edge {shoulder_wide:.2}%"
        );

        assert!(
            frame_no_floor > frame_shipped + 3.0,
            "{label}: removing the ocean floor moves the frame ring by {:.2} points, so nothing \
             is keeping the coast off the plate's edge",
            frame_no_floor - frame_shipped
        );
        assert!(
            shoulder_wide > shoulder_shipped + 3.0,
            "{label}: moving the shore out to the square's own edge moves the shoulder ring by \
             {:.2} points, so `EDGE_SHORE`'s 0.92 is not what holds the coastline inside the \
             square",
            shoulder_wide - shoulder_shipped
        );
        // The other half of the claim: each control acts at its own radius,
        // so the two rings are measuring two mechanisms rather than one
        // mechanism twice.
        assert!(
            (frame_wide - frame_shipped).abs() < 1.0,
            "{label}: the shore control moved the *frame* ring by {:.2} points, so the two rings \
             are not separating the two mechanisms",
            frame_wide - frame_shipped
        );
        assert!(
            (shoulder_no_floor - shoulder_shipped).abs() < 1.0,
            "{label}: the ocean floor moved the *shoulder* ring by {:.2} points, so the two \
             rings are not separating the two mechanisms",
            shoulder_no_floor - shoulder_shipped
        );
    }
}

/// **§11.8.1 rule 6, this plate's instance — and the control changed the
/// answer.**
///
/// The warp's job is to bend the fold's axis-aligned seams into coastline; the
/// statistic that reads it is straightness, and the confound is named in
/// §7.10 itself: the plate adds a *coast crinkle* in a band around sea level,
/// which puts structure at exactly the scale a direction statistic reads. So
/// every candidate is measured **twice** — as the plate draws it, and with
/// both crinkles removed — and the number reported is the pair.
///
/// The statistic: over the sea-level contour of a finished field, the total
/// length of runs of three or more consecutive segments whose direction is
/// within 6° of an axis, as a share of the coastline's own length. Measured on
/// the **field** at [`Tuning::PROBE_GRID`], not on a rendered image, so no ink
/// and no anti-aliasing are in it; the crinkle still is, which is why the
/// control exists.
///
/// # What the control did
///
/// **Every row below was re-measured after `47b7cd9`**, the commit that added
/// the border band and therefore moved the field. The first cut of this table
/// was taken before it and every figure in it was wrong by the time it was
/// read — review C3. A late commit that moves the field invalidates every
/// number measured before it, including the ones in doc comments that nobody
/// thought of as measurements.
///
/// | candidate | crinkle on | crinkle off |
/// |---|---|---|
/// | no warp | 36.92% | 38.82% |
/// | displacement 0.075 (the prototype) | 16.14% | **16.10%** |
/// | flow, three octaves — shipped | **14.12%** | 16.62% |
/// | flow, four octaves | 11.97% | 14.08% |
/// | flow, persistence 0.5 | 20.05% | 22.19% |
/// | flow, four steps | 14.61% | 16.23% |
///
/// **The ordering between the two warps flips.** With the crinkle the flow
/// looks better than the displacement; without it the displacement is better
/// by 0.5 points. The flow's score moves 2.50 points under the control and
/// the displacement's moves 0.04, so on *this* statistic the flow is partly
/// being flattered by cover — which is the finding rule 6 exists to produce,
/// and it contradicts what this test was written expecting.
///
/// What survives the control is the claim the warp is *for*: against no warp
/// at all, the flow more than halves the axis-aligned share in **both**
/// states (14.12 against 36.92, and 16.62 against 38.82). That is what is
/// asserted here.
/// The choice *between* the two warps is not made on this statistic at all —
/// it is made on `the_warp_inverse_round_trips_to_a_fraction_of_a_pixel` and
/// `the_warp_never_folds_the_sheet_over_itself`, which measure the **map**
/// rather than a picture and are therefore not confoundable by anything the
/// plate draws.
///
/// Mutation: `Warping::Flow` → `Warping::None` in `Tuning::SHIPPED` fails both
/// assertions below with the unwarped figures.
#[test]
fn the_warp_bends_the_folds_seams_rather_than_covering_them() {
    let axis_share = |terrain: &Terrain| -> f64 {
        let coast = crate::field::contour::trace(&terrain.h, terrain.grid(), terrain.sea);
        let mut straight = 0.0_f64;
        let mut total = 0.0_f64;
        for curve in &coast {
            let mut run = 0.0_f64;
            let mut run_axis: Option<bool> = None;
            for pair in curve.points.windows(2) {
                let dx = f64::from(pair[1].0 - pair[0].0);
                let dy = f64::from(pair[1].1 - pair[0].1);
                let length = (dx * dx + dy * dy).sqrt();
                if length < 1e-12 {
                    continue;
                }
                total += length;
                // Within 6° of an axis.
                let axis = dy.abs() / length < 0.1045 || dx.abs() / length < 0.1045;
                if Some(axis) == run_axis {
                    run += length;
                } else {
                    if run_axis == Some(true) {
                        straight += run;
                    }
                    run = length;
                    run_axis = Some(axis);
                }
            }
            if run_axis == Some(true) {
                straight += run;
            }
        }
        100.0 * straight / total.max(1e-12)
    };

    // Measured at `Tuning::PROBE_GRID` (192² rather than the sheet's 768²):
    // six terrains is the cost of the comparison, and what a comparison needs
    // is one field for all six rather than the finest one. The absolute
    // percentages move with the grid; the ordering is what is asserted.
    let mut rows = Vec::new();
    for (name, warping) in warp_candidates() {
        let with = terrain_at(probe(Tuning {
            warp: warping,
            ..Tuning::SHIPPED
        }));
        let without = terrain_at(probe(Tuning {
            warp: warping,
            crinkle: 0.0,
            coast_crinkle: 0.0,
            ..Tuning::SHIPPED
        }));
        rows.push((name, axis_share(&with), axis_share(&without)));
    }
    for (name, with, without) in &rows {
        eprintln!(
            "axis-aligned coastline: {name:>34} — crinkle on {with:5.2}%, off {without:5.2}%"
        );
    }

    let (_, unwarped_on, unwarped_off) = rows[0];
    let (_, displacement_on, displacement_off) = rows[1];
    let (_, flow_on, flow_off) = rows[2];
    // The warp does something, on the honest measurement rather than the
    // covered one.
    // The claim the warp exists for, in **both** states — this is the part
    // that does not move under the control.
    assert!(
        flow_off * 1.7 < unwarped_off,
        "with the crinkle removed the flow leaves {flow_off:.2}% of the coast axis-aligned \
         against the unwarped {unwarped_off:.2}%, which is not the seam-bending the warp is for"
    );
    assert!(
        flow_on * 1.7 < unwarped_on,
        "with the crinkle on the flow leaves {flow_on:.2}% against the unwarped \
         {unwarped_on:.2}%"
    );
    // …and the number it is judged on does not move when the confound is
    // taken out. That equality is the finding, not the value (§11.8.1 rule 6:
    // "a statistic that does not move under the control is worth far more
    // than a good one that does").
    // And the finding: the ordering between the two warps does **not** survive
    // the control, so it is not what the choice rests on. Asserted in the
    // direction it was measured, so that a future change which makes the flow
    // robust here is a red build and a re-reading rather than a silent
    // improvement to a claim nobody re-checked.
    let flow_swing = (flow_on - flow_off).abs();
    let displacement_swing = (displacement_on - displacement_off).abs();
    eprintln!(
        "under the crinkle control the flow moves {flow_swing:.2} points and the displacement \
         {displacement_swing:.2}; the ordering between them flips"
    );
    assert!(
        flow_swing > displacement_swing,
        "the flow now moves {flow_swing:.2} points under the control against the displacement's \
         {displacement_swing:.2} — the documented finding was the other way round, and the \
         table in this test's doc comment needs re-reading"
    );
}

/// **Elevation is entropy** — the plate's first sentence, measured as a
/// correlation between the height at a point and the entropy of the bytes
/// that point addresses.
///
/// This is §11.8.1 rule 6's third bullet ("ask what a featureless input would
/// produce") and §7.2.1 corollary 1 in one: the featureless subject is a flat
/// entropy curve pushed through the same pipeline with the same seeds, and it
/// must produce **no** correlation, because there is nothing to correlate
/// with. The confound is the relief noise, which is present in both rows and
/// is exactly what a variance comparison would have been fooled by — measured,
/// the coarse relief only falls 7% when the entropy is removed, because the
/// ridged spine is most of the sheet's variance. The correlation is not
/// fooled: it is the mechanism itself.
///
/// Mutation: sampling the lattices at a fixed coordinate — "the terrain is
/// really the noise" — takes the real subject's `r` to the flat subject's.
#[test]
fn the_height_field_is_the_entropy_it_claims_to_be() {
    let flat = features_for(Subject {
        flat_entropy: true,
        ..Subject::default()
    });
    let seeds = crate::seed::PlateSeeds::from_features(ID, sample()).expect("a fingerprint");
    let featureless = Terrain::build_with(
        &flat,
        &seeds.layer_seed(LAYER_WARP),
        &seeds.layer_seed(LAYER_RELIEF),
        Tuning::SHIPPED,
    );

    // Pearson `r` between the height at a sheet point and the entropy of the
    // file interval that point addresses, over the interior.
    let correlate = |terrain: &Terrain, features: &Features| -> f64 {
        let curve = &features.bytes.entropy;
        let file_size = features.input.file_size.max(1);
        let mut heights = Vec::new();
        let mut entropies = Vec::new();
        for row in 0..96 {
            for column in 0..96 {
                let u = 0.18 + 0.64 * (f64::from(column) + 0.5) / 96.0;
                let v = 0.18 + 0.64 * (f64::from(row) + 0.5) / 96.0;
                if !terrain.in_domain(u, v) {
                    continue;
                }
                let offset = terrain.address_at(u, v);
                // The window is the coarsest lattice's own cell, which is what
                // "big massifs from the coarse level" means in file terms.
                let window = (file_size / 64).max(1);
                let start = offset.saturating_sub(window / 2);
                let end = (start + window).min(file_size);
                let Some(mean) = curve.mean_q(file_size, start, end.max(start + 1)) else {
                    continue;
                };
                heights.push(terrain.height(u, v));
                entropies.push(f64::from(mean));
            }
        }
        let n = heights.len() as f64;
        if n < 16.0 {
            return 0.0;
        }
        let mean_h = heights.iter().sum::<f64>() / n;
        let mean_e = entropies.iter().sum::<f64>() / n;
        let mut cov = 0.0;
        let mut var_h = 0.0;
        let mut var_e = 0.0;
        for (h, e) in heights.iter().zip(&entropies) {
            cov += (h - mean_h) * (e - mean_e);
            var_h += (h - mean_h) * (h - mean_h);
            var_e += (e - mean_e) * (e - mean_e);
        }
        if var_h <= 0.0 || var_e <= 0.0 {
            return 0.0;
        }
        cov / (var_h * var_e).sqrt()
    };

    let real = correlate(shipped_terrain(), sample());
    let none = correlate(&featureless, &flat);
    eprintln!(
        "elevation vs entropy: r = {real:+.4} on the real subject, {none:+.4} on a flat curve"
    );
    assert!(
        real > 0.45,
        "the height field correlates with the entropy under it at only r = {real:+.4}, so \
         elevation is not entropy"
    );
    assert!(
        none.abs() < 0.15,
        "a flat entropy curve still correlates at r = {none:+.4}, which can only be the seed"
    );
}

// ---------------------------------------------------------------------------
// Rule 4: the noise the plate was tuned against
// ---------------------------------------------------------------------------

/// §11.8.1 rule 4, in the form this plate can honestly offer: the foundation's
/// value noise **is** the prototype's, to the bit.
///
/// §7.2.6 named cartography's implementation as the base — "the most general
/// (fbm plus ridged plus warp, all seeded, all already `libm`-routed)" — and
/// PR 11 ported it "with its constants intact". This test is what makes that
/// checkable rather than asserted: the prototype's arithmetic is written out
/// below from its own source, and every generator the plate calls is compared
/// against it over a grid.
///
/// Mutation: any change to the foundation's lattice hash, interpolant, octave
/// shift or gain fails here — `FBM_GAIN` 0.5 → 0.55 gives
/// `fbm disagrees at (0.05, 0.05)`.
#[test]
fn the_foundations_noise_is_the_prototypes_own_field() {
    // The prototype's own code, transcribed from
    // `archive/proto-06-cartography:exeviz-render/src/plates/cartography/field.rs`.
    const TWO_POW_53: f64 = 9_007_199_254_740_992.0;
    fn splitmix64(state: u64) -> u64 {
        let mut z = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn lattice(seed: u64, ix: i64, iy: i64) -> f64 {
        let a = (ix as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let b = (iy as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
        let raw = splitmix64(seed ^ a ^ b.rotate_left(32));
        ((raw >> 11) as f64) / TWO_POW_53
    }
    fn quintic(t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
    }
    fn at(seed: u64, x: f64, y: f64) -> f64 {
        let x0 = x.floor();
        let y0 = y.floor();
        let tx = quintic(x - x0);
        let ty = quintic(y - y0);
        let (ix, iy) = (x0 as i64, y0 as i64);
        let v00 = lattice(seed, ix, iy);
        let v10 = lattice(seed, ix + 1, iy);
        let v01 = lattice(seed, ix, iy + 1);
        let v11 = lattice(seed, ix + 1, iy + 1);
        let a = v00 + (v10 - v00) * tx;
        let b = v01 + (v11 - v01) * tx;
        a + (b - a) * ty
    }
    fn signed(seed: u64, x: f64, y: f64) -> f64 {
        2.0 * at(seed, x, y) - 1.0
    }
    fn fbm(seed: u64, x: f64, y: f64, frequency: f64, octaves: u32) -> f64 {
        let (mut sum, mut amp, mut norm, mut f) = (0.0, 1.0, 0.0, frequency);
        for octave in 0..octaves {
            let shift = f64::from(octave) * 37.19;
            sum += amp * signed(seed, x * f + shift, y * f - shift);
            norm += amp;
            amp *= 0.5;
            f *= 2.0;
        }
        if norm > 0.0 {
            sum / norm
        } else {
            0.0
        }
    }
    fn ridged(seed: u64, x: f64, y: f64, frequency: f64, octaves: u32) -> f64 {
        let (mut sum, mut amp, mut norm, mut f) = (0.0, 1.0, 0.0, frequency);
        for octave in 0..octaves {
            let shift = f64::from(octave) * 11.7;
            let n = 1.0 - signed(seed, x * f + shift, y * f + shift).abs();
            sum += amp * n * n;
            norm += amp;
            amp *= 0.55;
            f *= 2.0;
        }
        if norm > 0.0 {
            sum / norm
        } else {
            0.0
        }
    }
    fn warp(seed: u64, x: f64, y: f64, amp: f64) -> (f64, f64) {
        let dx = amp * fbm(seed, x, y, 2.3, 3) + 0.42 * amp * fbm(seed, x + 9.1, y + 3.7, 6.1, 2);
        let dy = amp * fbm(seed, x + 5.5, y - 2.2, 2.3, 3)
            + 0.42 * amp * fbm(seed, x - 3.3, y + 8.8, 6.1, 2);
        (x + dx, y + dy)
    }

    let seed64 = 0x0BAD_C0DE_1234_5678_u64;
    let shipped = crate::field::noise::Noise::from_u64(seed64);
    let mut checked = 0_u32;
    for row in 0..64 {
        for column in 0..64 {
            let x = (f64::from(column) + 0.5) / 8.0;
            let y = (f64::from(row) + 0.5) / 8.0 - 3.0;
            assert_eq!(
                shipped.at(x, y).to_bits(),
                at(seed64, x, y).to_bits(),
                "value noise disagrees at ({x}, {y})"
            );
            assert_eq!(
                shipped.fbm(x, y, 2.4, 3).to_bits(),
                fbm(seed64, x, y, 2.4, 3).to_bits(),
                "fbm disagrees at ({x}, {y})"
            );
            assert_eq!(
                shipped.ridged(x, y, 2.4, 3).to_bits(),
                ridged(seed64, x, y, 2.4, 3).to_bits(),
                "ridged disagrees at ({x}, {y})"
            );
            let (wx, wy) = shipped.warp(x, y, 0.075);
            let (px, py) = warp(seed64, x, y, 0.075);
            assert_eq!(wx.to_bits(), px.to_bits(), "warp x disagrees at ({x}, {y})");
            assert_eq!(wy.to_bits(), py.to_bits(), "warp y disagrees at ({x}, {y})");
            checked += 1;
        }
    }
    assert_eq!(checked, 4_096);
}

// ---------------------------------------------------------------------------
// Places
// ---------------------------------------------------------------------------

/// §7.10's second recorded failure: "**Settlements must not strand at sea** —
/// with the address space filling the whole sheet, ~40% of functions folded
/// onto water".
///
/// The fix is `DOMAIN` plus the chamfer transform's nearest-*land* memory, and
/// the control here is the walk removed: the same subject, the same terrain,
/// the same fold, with the settlement left where its address put it.
///
/// Mutation: dropping the `ashore` call in `places::settlements` fails with
/// `166 settlements stand in the sea`, which is the control row exactly —
/// 69.2% of this subject's addresses fold onto water, against §7.10's "~40%"
/// on real material.
#[test]
fn no_settlement_stands_in_the_sea() {
    let survey = survey();
    let stranded = survey
        .settlements
        .iter()
        .filter(|settlement| !survey.terrain.is_land(settlement.at.0, settlement.at.1))
        .count();

    // The control: where the addresses actually land, before the walk.
    let address = crate::address::AddressMap::from_sections(&sample().container.sections);
    let terrain = shipped_terrain();
    let mut placed = 0;
    let mut wet = 0;
    for function in &sample().code.functions {
        let Some(offset) = address.file_off(function.entry_va) else {
            continue;
        };
        let (u, v) = terrain.place(offset);
        placed += 1;
        if !terrain.is_land(u, v) {
            wet += 1;
        }
    }
    eprintln!(
        "settlements: {} drawn, {stranded} at sea; without the walk ashore, {wet} of {placed} \
         ({:.1}%) fold onto water",
        survey.settlements.len(),
        100.0 * f64::from(wet) / f64::from(placed.max(1))
    );
    assert_eq!(stranded, 0, "{stranded} settlements stand in the sea");
    assert!(
        wet > 0,
        "no address folds onto water on this subject, so the walk is untested here"
    );
}

/// §11.3.1's rule, on the plate it is aimed at: "a shape that closes is
/// stroked closed". Marching squares produces **both** kinds, and the plate
/// must route each to the path that will take it.
///
/// Two halves, because they fail differently: the field really does produce
/// both kinds (or the routing is untested), and the routing really does refuse
/// the wrong one — which is `ring_path`/`polyline_path`'s own `debug_assert!`,
/// so a *test build* of the whole render is the assertion. This test renders,
/// which is what arms it.
///
/// Mutation: routing every curve through `stroke_points` — the prototype's own
/// code, which never looked at `Curve::closed` — panics in this test build
/// with `polyline_path was handed a closed ring`, which is where the province
/// borders' real defect was caught during the corpus sweep. (Note the
/// mutation that does *not* fail it: forcing only the first arm of
/// `draw_run_with` false still closes the ring through the second, which is
/// the arm that exists for a producer whose ends do not meet to the bit.)
#[test]
fn a_closed_contour_is_stroked_closed_and_an_open_arc_is_not() {
    let stats = stats();
    assert!(
        stats.closed_contours > 0,
        "the field traced no closed contour at all, so the ring path is untested"
    );

    // The open arcs come from the **cut**, not from the sheet's edge: with the
    // fall into the ocean at its shipped depth nothing reaches the boundary of
    // the grid, so every traced curve closes. A contour that crosses
    // unsurveyed ground is cut into open runs (§7.10), and that is the subject
    // this half needs — which is also the honest version of the claim, since
    // cutting is the mechanism rather than the grid's edge.
    let blank = features_for(Subject {
        unsurveyed: true,
        ..Subject::default()
    });
    let cut = Survey::build_with(&blank, probe(Tuning::SHIPPED)).expect("a survey");
    let mut open = 0;
    let mut closed = 0;
    for curve in cut.contours.iter().flat_map(|(_, curves)| curves) {
        for (_, is_closed) in surveyed_runs(curve, &cut.unsurveyed) {
            if is_closed {
                closed += 1;
            } else {
                open += 1;
            }
        }
    }
    eprintln!(
        "contours: {} closed loops on the sample; on a subject with unsurveyed ground, the cut \
         leaves {open} open runs and {closed} whole rings",
        stats.closed_contours
    );
    assert!(
        open > 0,
        "nothing was cut, so the open path is untested — the unsurveyed subject produced no \
         blank ground"
    );
    assert!(closed > 0, "the cut swallowed every ring");
    // The render is the assertion: every `debug_assert!` in `canvas` fires
    // during it, in a test build.
    let pixmap = render_at(sample(), 512, true);
    assert_eq!(pixmap.width(), 512);

    // …and the closed curves really are rings to the bit, which is what
    // `ring_path` requires rather than merely prefers.
    for curve in survey().contours.iter().flat_map(|(_, curves)| curves) {
        if curve.closed {
            assert_eq!(
                curve.points.first(),
                curve.points.last(),
                "a closed curve whose ends do not meet"
            );
            assert!(curve.points.len() >= 4);
        }
    }
}

/// §7.2.3's subject gauge: road reach is `3.2/√n`, "so a parish lane means the
/// same thing on a 327-function sheet and a 4,265-function one".
///
/// Swept over the whole population range a real subject can produce, not the
/// one the fixtures land on.
///
/// Mutation: quoting the reach in canvas units instead — a constant
/// `REACH_BOUNDS.0` — fails with `assertion failed: (reaches[0].1 -
/// places::REACH_BOUNDS.1).abs() < 1e-12`, because a gauge that does not move
/// with the population never reaches its own ceiling.
#[test]
fn the_road_reach_is_the_subject_gauge_and_not_a_canvas_length() {
    let reaches: Vec<(usize, f64)> = [4_usize, 40, 327, 1_000, 4_265, 65_536]
        .into_iter()
        .map(|count| (count, places::reach_for(count)))
        .collect();
    for (count, reach) in &reaches {
        eprintln!("reach at {count:>6} settlements: {reach:.4} of the sheet");
    }
    // Monotone down in the population, and clamped at both ends.
    for pair in reaches.windows(2) {
        assert!(
            pair[1].1 <= pair[0].1,
            "reach rose from {} to {} settlements",
            pair[0].0,
            pair[1].0
        );
    }
    assert!((reaches[0].1 - places::REACH_BOUNDS.1).abs() < 1e-12);
    assert!((reaches[5].1 - places::REACH_BOUNDS.0).abs() < 1e-12);
    // §7.2.3's own two subjects, at the gauge rather than at a clamp.
    let sparse = places::reach_for(327);
    let dense = places::reach_for(4_265);
    assert!(
        sparse > dense,
        "a sparse sheet's parish lane ({sparse:.4}) must be longer than a dense one's \
         ({dense:.4})"
    );
}

/// §12.3's port selection order — **(`call_count` desc, library asc)** — and
/// §7.10's rule that a harbour sits "at the nearest point of the **open**
/// coast to the mean of its `Thunk` positions".
///
/// The order is what the cap selects against, so it has to be total: two
/// libraries with equal traffic are separated by name, and nothing on this
/// path is a hash map (§10 mechanism 3).
///
/// Mutation: dropping the `.then_with(|| library asc)` tie-break leaves the
/// order dependent on the import table's own order, which is stable for a
/// given binary and therefore *looks* fine. Measured: on the ordinary sample
/// it fails nothing at all — its three libraries carry 103, 95 and 89 call
/// sites and no tie arises — so the sweep below drives the crowded subject
/// too, whose 96 libraries share their counts by construction, and **that**
/// is the row the mutation fails on. A tie-break tested only on a subject
/// with no ties is a tie-break not tested.
#[test]
fn ports_are_chosen_by_traffic_and_named_by_their_library() {
    let survey = survey();
    assert!(!survey.ports.is_empty(), "the sample has no harbours");
    for pair in survey.ports.windows(2) {
        assert!(
            pair[0].traffic > pair[1].traffic
                || (pair[0].traffic == pair[1].traffic && pair[0].name < pair[1].name),
            "ports are out of §12.3's order: {} ({}) before {} ({})",
            pair[0].name,
            pair[0].traffic,
            pair[1].name,
            pair[1].traffic
        );
    }
    // Every harbour is on the coast: within a cell of the shore, and not
    // inland.
    for port in &survey.ports {
        let relief = survey.terrain.relief(port.at.0, port.at.1).abs();
        assert!(
            relief < 0.02,
            "{} sits {relief:.4} of the height range from the water",
            port.name
        );
    }
    eprintln!(
        "ports: {}",
        survey
            .ports
            .iter()
            .map(|port| format!("{} ({})", port.name, port.traffic))
            .collect::<Vec<_>>()
            .join(", ")
    );

    // The crowded subject, where the traffic counts repeat and the name is
    // what decides — the only place the tie-break is exercised at all.
    let crowded = Survey::build_with(
        &raw_features(Subject {
            imports: 96,
            thunks: 96,
            libraries: 96,
            ..Subject::default()
        }),
        probe(Tuning::SHIPPED),
    )
    .expect("a survey");
    let ties = crowded
        .ports
        .windows(2)
        .filter(|pair| pair[0].traffic == pair[1].traffic)
        .count();
    assert!(
        ties > 0,
        "the crowded subject produced no equal-traffic pair, so the tie-break is untested"
    );
    for pair in crowded.ports.windows(2) {
        assert!(
            pair[0].traffic > pair[1].traffic
                || (pair[0].traffic == pair[1].traffic && pair[0].name < pair[1].name),
            "a tie is not broken by name: {} ({}) before {} ({})",
            pair[0].name,
            pair[0].traffic,
            pair[1].name,
            pair[1].traffic
        );
    }
    eprintln!(
        "crowded subject: {} ports, {ties} of them tied on traffic",
        crowded.ports.len()
    );
}

// ---------------------------------------------------------------------------
// Caps (§12.3, §11.8.1 rule 3)
// ---------------------------------------------------------------------------

/// The town cap binds at one function past it and not at it.
///
/// The sharpest control available, and the one §11.8.1 rule 3 asks for: "a
/// render that binds one reports it, and a render that does not is missing the
/// key entirely — a channel that always reports and a channel that never does
/// are both vacuous, and only the pair distinguishes them".
///
/// No committed fixture is within an order of magnitude of 4,096: measured by
/// `cartography_corpus`, the densest one is the sparse fixture at **312
/// settlements** and the next is `codegen` at 11, so this is the only place
/// the cap is exercised at all. The selection is driven directly
/// rather than through a render, because the cap is a property of the ranking
/// and a 4,097-town *picture* costs a terrain to say the same thing.
///
/// Mutation: `scored.len() > MAX_SETTLEMENTS` → `>=` fails with `the cap
/// bound at 4,096`. Note which mutation does **not** fail it, because it is
/// the one a reader expects: moving `MAX_SETTLEMENTS` to 4,097 leaves this
/// green, since the subject is built from the constant and the boundary moves
/// with it. This test defends the *comparison*; the **value** 4,096 is §12.3's
/// and is pinned by `every_number_the_design_states_is_the_number_the_code_uses`,
/// which fails on that mutation instead. Two claims, two tests (rule 2).
#[test]
fn the_town_cap_binds_at_one_past_it_and_not_at_it() {
    let terrain = shipped_terrain();
    let at = raw_features(Subject {
        functions: places::MAX_SETTLEMENTS,
        edges_per_function: 0,
        ..Subject::default()
    });
    let past = raw_features(Subject {
        functions: places::MAX_SETTLEMENTS + 1,
        edges_per_function: 0,
        ..Subject::default()
    });
    let survey = |features: &Features| {
        let address = crate::address::AddressMap::from_sections(&features.container.sections);
        places::settlements(features, terrain, &address)
    };
    let (drawn_at, capped_at) = survey(&at);
    let (drawn_past, capped_past) = survey(&past);

    assert!(!capped_at, "the cap bound at 4,096");
    assert!(capped_past, "the cap did not bind at 4,097");
    assert_eq!(drawn_at.len(), places::MAX_SETTLEMENTS);
    assert_eq!(drawn_past.len(), places::MAX_SETTLEMENTS);
    // …and the two reports differ in exactly the key §7.10 names.
    let mut report = CapReport::none();
    report.record_if(capped_past, places::CAP_TOWNS);
    assert_eq!(report.names(), [places::CAP_TOWNS]);
}

/// …and the road cap likewise, at 8,192 and 8,193 — driven directly on the
/// selection for the same reason.
///
/// The settlements here are a hand-built rank: every one a village or better
/// (the tier floor drops hamlet-to-hamlet edges) on a short spiral, so every
/// edge is inside the reach and becomes a road.
///
/// Mutation: `local.len() > MAX_ROADS` → `>=` fails with `the cap bound at
/// 8,192 candidate roads`. As with the towns, moving `MAX_ROADS` itself leaves
/// this green and fails
/// `every_number_the_design_states_is_the_number_the_code_uses` instead.
#[test]
fn the_road_cap_binds_at_one_past_it_and_not_at_it() {
    let noise = crate::field::noise::Noise::from_u64(0x0CAB_1E17);
    // A 64 × 64 grid of villages at 0.0025 of the sheet apart: every
    // neighbour pair is over the 0.0015 "same place" floor and well under the
    // 0.055 reach, so every edge below becomes exactly one road.
    let side = 64_usize;
    let towns = side * side;
    let settlements: Vec<places::Settlement> = (0..towns)
        .map(|index| {
            #[allow(clippy::cast_precision_loss)]
            let (x, y) = ((index % side) as f64, (index / side) as f64);
            places::Settlement {
                at: (0.40 + 0.0025 * x, 0.40 + 0.0025 * y),
                function: index,
                tier: 1,
                name: None,
                certain: true,
            }
        })
        .collect();
    // Neighbour pairs, right then down then diagonal, until there are enough.
    let pairs: Vec<(usize, usize)> = {
        let mut out = Vec::new();
        for (dx, dy) in [(1_usize, 0_usize), (0, 1), (1, 1), (2, 0), (0, 2)] {
            for y in 0..side - dy {
                for x in 0..side - dx {
                    out.push((y * side + x, (y + dy) * side + x + dx));
                }
            }
        }
        out
    };
    assert!(pairs.len() > places::MAX_ROADS + 1);
    let with_edges = |count: usize| {
        let mut features = raw_features(Subject {
            functions: towns,
            edges_per_function: 0,
            ..Subject::default()
        });
        features.code.call_edges = pairs
            .iter()
            .take(count)
            .enumerate()
            .map(|(index, (from, to))| {
                #[allow(clippy::cast_possible_truncation)]
                CallEdge {
                    from: *from as u32,
                    to: CallTarget::Function(*to as u32),
                    count: ((index % 31) + 1) as u32,
                }
            })
            .collect();
        features
    };

    let at = with_edges(places::MAX_ROADS);
    let past = with_edges(places::MAX_ROADS + 1);
    let at_report = places::roads(&at, &settlements, noise);
    let past_report = places::roads(&past, &settlements, noise);
    let (roads_at, capped_at) = (&at_report.courses, at_report.roads_capped);
    let (roads_past, capped_past) = (&past_report.courses, past_report.roads_capped);
    eprintln!(
        "road cap: {} edges -> {} roads (capped {capped_at}); {} edges -> {} roads (capped \
         {capped_past})",
        at.code.call_edges.len(),
        roads_at.len(),
        past.code.call_edges.len(),
        roads_past.len()
    );
    assert_eq!(at.code.call_edges.len(), places::MAX_ROADS);
    assert!(!capped_at, "the cap bound at 8,192 candidate roads");
    assert!(capped_past, "the cap did not bind at 8,193 candidate roads");
    // The trade routes are the *other* twelve, so the road count is the cap
    // itself and not the cap plus a haul.
    assert_eq!(
        roads_past.iter().filter(|road| !road.trade).count(),
        places::MAX_ROADS
    );
}

/// The caps are reported in **§12.3's row order** — settlements, roads, trade
/// routes, ports — and never sorted.
///
/// All four, not §7.10's two. §12.3's sentence is unconditional and its table
/// marks a *fixed count* explicitly where it means one (interference's 3,000
/// emitters, marbling's 2,000 drops); cartography's row marks nothing, and the
/// paired plate reads it the same way — §7.8's Caps line names only
/// `orrery_labels` and the orrery reports all three (review C1).
///
/// Mutation: swapping any adjacent pair of `record_if` calls in `Survey::caps`
/// fails here — reversing towns and roads gives `["carto_roads",
/// "carto_towns", …]`, which is alphabetical and therefore coincidence rather
/// than compliance (§7.4.4). Dropping the `carto_routes` line gives a
/// three-element report and fails the same assertion.
#[test]
fn the_caps_are_reported_in_the_designs_row_order() {
    // A subject that binds all four at once: past the town cap, dense enough
    // to pass the road cap, more than twelve long hauls, more than 64
    // libraries.
    let features = raw_features(Subject {
        functions: places::MAX_SETTLEMENTS + 1,
        edges_per_function: 24,
        imports: 96,
        thunks: 96,
        libraries: 96,
        ..Subject::default()
    });
    // At the probe grid: the *report* is a property of the selection, and the
    // field's resolution decides how long it takes to find out, not what it
    // says.
    let survey = Survey::build_with(&features, probe(Tuning::SHIPPED)).expect("a survey");
    assert_eq!(
        survey.caps().names(),
        [
            places::CAP_TOWNS,
            places::CAP_ROADS,
            places::CAP_ROUTES,
            places::CAP_PORTS
        ],
        "§12.3's row order for this plate is settlements, roads, trade routes, ports"
    );
}

/// **A cap that binds on a fast-set fixture is reported on that fixture.**
///
/// Review C1's concrete case, kept as a test rather than as a paragraph:
/// `elf/elf64-x86_64-sparse.elf` is one of §11.3's four fast-set fixtures, it
/// offers far more than twelve long hauls, and under the plate's first cut its
/// golden row carried no `exeviz:caps` key at all. This is the plate-side half
/// (the CLI half, over the real fixture, is
/// `cartography_corpus::every_cap_that_binds_on_a_fast_set_fixture_is_reported`):
/// a subject with more than twelve long hauls reports `carto_routes` and one
/// with twelve or fewer does not.
///
/// Mutation: dropping `caps.record_if(self.routes_capped, CAP_ROUTES)` fails
/// with `left: [], right: ["carto_routes"]`.
#[test]
fn the_trade_route_cap_is_reported_when_it_binds() {
    let hauls = |edges: usize| {
        Survey::build_with(
            &raw_features(Subject {
                functions: 600,
                edges_per_function: edges,
                ..Subject::default()
            }),
            probe(Tuning::SHIPPED),
        )
        .expect("a survey")
    };
    let many = hauls(8);
    let drawn = many
        .roads
        .iter()
        .filter(|road| road.trade && !road.lane)
        .count();
    eprintln!(
        "trade routes: {} candidates, {drawn} drawn, caps {:?}",
        many.trade_candidates,
        many.caps().names()
    );
    assert!(many.trade_candidates > places::MAX_TRADE_ROUTES);
    assert_eq!(drawn, places::MAX_TRADE_ROUTES);
    assert_eq!(many.caps().names(), [places::CAP_ROUTES]);

    // …and a subject whose long hauls fit says nothing.
    let few = hauls(1);
    assert!(
        few.trade_candidates <= places::MAX_TRADE_ROUTES,
        "the sparse-edge subject offers {} long hauls, so it is not the other half of the pair",
        few.trade_candidates
    );
    assert!(
        !few.caps().contains(places::CAP_ROUTES),
        "the route cap reported without binding"
    );
}

/// §12.3's size obligation, discharged by *not* being in the case that carries
/// it: this plate's report is a function of `Features` alone, so its 512² and
/// 2048² answers agree and no `CAP_SIZE_WITNESSES` row is owed.
///
/// Stated as a check rather than as a comment, because the obligation falls on
/// the plate author and nothing else can see it. The structural half is that
/// `Survey::build` — which is where every cap is decided — takes no
/// `RenderOpts` at all; the measured half is below.
///
/// Mutation, and it is a different shape from the others in this file: this
/// claim cannot be broken by moving a constant, because there is no canvas in
/// scope to move it against — `Survey::build` takes `&Features` and a `Tuning`
/// and nothing else. Making a cap size-dependent means giving that function a
/// `RenderOpts`, which is a compile error at every call site until it is
/// threaded through, and *that* is the check. The loop adds the other half: a
/// plate that decided a cap while rasterising rather than while surveying
/// fails with `the cap report moved between the probe and a N² render`.
#[test]
fn the_cap_report_does_not_depend_on_the_canvas_size() {
    let features = sample();
    let expected = &stats().caps;
    for size in [512_u32, 2048] {
        let output = Cartography
            .render(features, &RenderOpts::new(size, true))
            .expect("the plate renders");
        assert_eq!(
            &output.caps, expected,
            "the cap report moved between the probe and a {size}² render"
        );
        assert_eq!(output.pixmap.width(), size);
    }
    // The survey behind those two renders is one survey: the terrain is a
    // fixed `field::GRID` at every canvas size, so a 512² sheet is a small
    // print of the 2048² one rather than a different country.
    assert_eq!(describe(features).expect("a survey"), *stats());
    // …and a subject that *does* bind reports the same at both sizes, on the
    // probe field, which is the same code path.
    let capped = raw_features(Subject {
        functions: places::MAX_SETTLEMENTS + 1,
        edges_per_function: 24,
        ..Subject::default()
    });
    let survey = Survey::build_with(&capped, probe(Tuning::SHIPPED)).expect("a survey");
    assert!(!survey.caps().is_empty());
}

/// The bounds that are **not** §12.3 caps: their headroom, measured rather
/// than asserted (§11.8.1 rule 3's first clause, which is still live for a
/// bound nothing reports).
///
/// Every §12.3 cap is reported now (review C1), so what is left are two
/// legibility bounds on *fixed-population* families (§7.2.3), which §12.3 does
/// not list and `exeviz:caps` therefore does not carry:
///
/// | bound | value | what it clamps | binds on the corpus | reported |
/// |---|---|---|---|---|
/// | `MAX_TERRITORIES` | 14 | provinces with an inked border and a name | **13 of 28** | no |
/// | `MAX_SEA_LANES` | 38 | lines drawn across open water | 1 of 28 | no |
///
/// `MAX_TERRITORIES` binding on nearly half the corpus is the reviewer's
/// minor finding and it is not a defect: the schema allows 4,096 sections,
/// fourteen names is what the sheet can set without them collapsing into a
/// hedge, and the sections past the fourteenth are **still washed and still
/// surveyed** — they lose a border and a name, not their ground. It is
/// tabled here because nothing else in the pipeline would ever mention it:
/// §12.3 does not list it, so `exeviz:caps` cannot carry it.
///
/// The corpus column is live in
/// `cartography_corpus::the_legibility_bounds_binding_rate_over_the_corpus`,
/// which prints the per-fixture rows; the most provinces any fixture draws is
/// 14 and the sparse fixture is the one that reaches 38 lanes. Both bounds
/// are also driven past their limits here, on synthetic subjects, and both
/// clamp.
#[test]
fn the_legibility_bounds_are_bounded_and_measured() {
    let ordinary = stats();
    eprintln!(
        "legibility bounds on the sample: {} provinces of a {} limit, {} sea lanes of {}",
        ordinary.provinces,
        places::MAX_TERRITORIES,
        ordinary.sea_lanes,
        places::MAX_SEA_LANES
    );
    assert!(ordinary.provinces <= places::MAX_TERRITORIES);
    assert!(ordinary.sea_lanes <= places::MAX_SEA_LANES);

    // A subject with more sections than the sheet will name.
    let crowded = Survey::build_with(
        &raw_features(Subject {
            imports: 96,
            thunks: 96,
            libraries: 96,
            ..Subject::default()
        }),
        probe(Tuning::SHIPPED),
    )
    .expect("a survey");
    assert!(crowded.territories.len() <= places::MAX_TERRITORIES);
    assert!(crowded.lanes.len() <= places::MAX_SEA_LANES);
    eprintln!(
        "driven: {} provinces, {} sea lanes, {} ports of 96 libraries",
        crowded.territories.len(),
        crowded.lanes.len(),
        crowded.ports.len()
    );
    assert!(crowded.ports_capped, "the port cap did not report binding");
    assert!(
        crowded.caps().contains(places::CAP_PORTS),
        "the port cap bound and was not reported"
    );
}

// ---------------------------------------------------------------------------
// Furniture
// ---------------------------------------------------------------------------

/// §7.4.5: an `Integral` cartouche "must cover at least what the shared band
/// carries — filename, format/arch/size, fingerprint prefix, plate id and
/// version, tool version".
///
/// The prototype carried three of the five: the plate line and the tool
/// version were missing, and this is the test that says so rather than a
/// comment.
///
/// Mutation: dropping the `CARTOGRAPHY V1 · EXEVIZ …` line fails with
/// `the cartouche does not name the plate`.
#[test]
fn the_cartouche_carries_everything_the_band_would() {
    let features = sample();
    let survey = survey();
    let lines = furniture::cartouche_lines(
        features,
        survey.interval_bits(),
        survey.libraries as u64,
        PLATE_VERSION,
    );
    let text = lines.join(" | ").to_uppercase();

    assert!(text.contains("SYNTHETIC.ELF"), "no filename: {text}");

    assert!(text.contains("ELF64"), "no format: {text}");
    assert!(text.contains("X86-64"), "no arch: {text}");
    assert!(text.contains("32,768 BYTES"), "no size: {text}");
    assert!(
        text.contains(&features.identity.fingerprint[..16].to_uppercase()),
        "no fingerprint prefix: {text}"
    );
    assert!(
        text.contains("CARTOGRAPHY V1"),
        "the cartouche does not name the plate: {text}"
    );
    assert!(
        text.contains(&TOOL_VERSION.to_uppercase()),
        "no tool version: {text}"
    );
    assert!(
        text.contains("BITS OF ENTROPY"),
        "no contour interval: {text}"
    );
}

/// The interval the cartouche prints is a **conversion of a measurement**, not
/// a formatted constant: `interval × 8·span/1.75`, where `span` is the
/// subject's own entropy range.
///
/// Two subjects with different entropy ranges must print different numbers,
/// and the number must be the arithmetic §7.10 states — recomputed here from
/// the parts rather than read back from the same expression.
///
/// Mutation: printing a constant (the prototype's field carried the right
/// arithmetic, but a plate that "fixed" the label to `0.21 BITS` would look
/// identical on `kernel32`) fails the inequality below with the two subjects
/// printing the same string.
#[test]
fn the_cartouche_interval_is_a_measurement_not_a_constant() {
    let flat = features_for(Subject {
        flat_entropy: true,
        ..Subject::default()
    });
    let real = describe(sample()).expect("a survey");
    let flat_stats = describe(&flat).expect("a survey");

    // §7.10's own arithmetic, from the parts.
    let expected = real.interval * 8.0 * real.span / 1.75;
    assert!(
        (real.interval_bits - expected).abs() < 1e-9,
        "the printed interval {} is not interval × 8·span/1.75 = {expected}",
        real.interval_bits
    );
    eprintln!(
        "contour interval: real subject {:.4} bits (span {:.4}), flat subject {:.4} bits \
         (span {:.4})",
        real.interval_bits, real.span, flat_stats.interval_bits, flat_stats.span
    );
    assert!(
        (real.interval_bits - flat_stats.interval_bits).abs() > 1e-3,
        "two subjects with different entropy ranges print the same interval, so the label is \
         not a measurement"
    );
    assert!(real.interval_bits > 0.0 && real.interval_bits < 8.0);
}

/// `--no-furniture` suppresses the plate's own caption and **nothing else**
/// (§7.4.5's `Integral`).
///
/// Mutation: gating the frame on `opts.furniture` as well fails with `the
/// border rule is gone with --no-furniture` — the sheet's edge is the plate
/// mark, not the caption, and a full-bleed engraving still has one.
#[test]
fn no_furniture_suppresses_the_cartouche_and_nothing_else() {
    let with = render_at(sample(), 512, true);
    let without = render_at(sample(), 512, false);
    assert_ne!(with.data(), without.data(), "--no-furniture did nothing");

    // The frame stays: sample a pixel on the border rule, which is at 2.65% of
    // the canvas, and compare it against the paper.
    let edge = (512.0 * 0.0265) as u32;
    let at = |pixmap: &tiny_skia::Pixmap, x: u32, y: u32| {
        let pixel = pixmap.pixel(x, y).expect("in range");
        f64::from(pixel.red()) + f64::from(pixel.green()) + f64::from(pixel.blue())
    };
    assert!(
        at(&without, edge, 256) < 400.0,
        "the border rule is gone with --no-furniture"
    );
    // …and the cartouche's opaque panel is not: count how many pixels changed.
    let changed = with
        .data()
        .chunks_exact(4)
        .zip(without.data().chunks_exact(4))
        .filter(|(a, b)| a != b)
        .count();
    let total = (512 * 512) as f64;
    eprintln!(
        "--no-furniture changes {changed} of {total} pixels ({:.1}%)",
        100.0 * changed as f64 / total
    );
    assert!(
        changed as f64 > total * 0.02,
        "only {changed} pixels changed, which is too few for three pieces of furniture"
    );
}

// ---------------------------------------------------------------------------
// Palette
// ---------------------------------------------------------------------------

/// §7.4.2: "**Every palette, authored or computed, is held to the gamut.**"
///
/// Swept over all 25 hue nudges lane 1 can produce and both bounds of the
/// `"paper"` layer's chroma perturbation: 13 swatches × 25 nudges × 3 chroma
/// bounds = **975** colours, against the ten the plate draws.
///
/// Mutation: raising [`ink::ACCENT`]'s chroma from 0.1395 to 0.20 — the
/// plausible "make the capital pop" edit — fails with `accent at nudge -6,
/// chroma +0 needs gamut mapping: Oklch { l: 0.4836, chroma: 0.2, hue_deg:
/// 26.3 }`. The one saturated mark on the sheet would be silently
/// desaturated, and the print proof would not be the picture anyone signed
/// off.
#[test]
fn the_authored_palette_stays_in_gamut_at_every_nudge() {
    let nudges: Vec<f64> = (0..HUE_NUDGE_MODULUS)
        .map(|step| {
            #[allow(clippy::cast_precision_loss)]
            let raw = step as f64 - 12.0;
            raw * 6.0 / 12.0
        })
        .collect();
    let mut checked = 0_u32;
    for (name, swatch) in ink::SWATCHES {
        for nudge in &nudges {
            for jitter in [
                -crate::palette::CHROMA_JITTER,
                0.0,
                crate::palette::CHROMA_JITTER,
            ] {
                let drawn = swatch.rotate_hue(*nudge).shift_chroma(jitter);
                assert!(
                    is_in_gamut(drawn),
                    "{name} at nudge {nudge}, chroma {jitter:+} needs gamut mapping: {drawn:?}"
                );
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 13 * 25 * 3);
}

/// §7.10's tonal plan, as an ordering rather than a set of swatches:
///
/// > near-black coast and lettering, sepia contours with a heavier index line
/// > every fifth, a genuinely blue-grey sea, a three-stop hypsometric ramp,
/// > province colour as a band inside each border.
///
/// A future re-proof may move a swatch; it may not put the coast above the
/// contour or turn the sea grey. Without this decision "the plate is
/// structurally correct and visually dead — cream land, cream contours,
/// grey-cream sea", which is a sentence no pixel golden can check.
///
/// Mutation: giving the sea `chroma = 0.004` — a "neutral, more like paper"
/// edit — fails with `the sea is grey, not blue: sea`.
#[test]
fn the_tonal_hierarchy_is_the_one_the_design_fixes() {
    // Read out of [`ink::SWATCHES`] by name rather than off the constants, so
    // this test and the gamut sweep are looking at one table — and so that a
    // swatch added without a name is a swatch neither of them can see.
    let swatch = |name: &str| {
        ink::SWATCHES
            .iter()
            .find(|(key, _)| *key == name)
            .unwrap_or_else(|| panic!("{name} is not in the swatch table"))
            .1
    };
    let (ink, contour, contour_index) = (swatch("ink"), swatch("contour"), swatch("contour_index"));
    let (sea, sea_deep) = (swatch("sea"), swatch("sea_deep"));
    let accent = swatch("accent");

    // Near-black coast and lettering, against the sepia contour.
    assert!(
        ink.l < contour.l - 0.15,
        "the coast ({}) is not decisively darker than the contour ({})",
        ink.l,
        contour.l
    );
    // The index contour is darker *and* heavier than the ordinary one.
    assert!(contour_index.l < contour.l);
    assert!(weight("contour-index") > weight("contour"));
    assert!(weight("coast") > weight("contour-index"));
    // A genuinely blue-grey sea: blue hue, and chroma the eye can find.
    for (name, water) in [("sea", sea), ("sea_deep", sea_deep)] {
        assert!(
            (200.0..260.0).contains(&water.hue_deg),
            "{name} is at hue {}, which is not blue",
            water.hue_deg
        );
        assert!(water.chroma > 0.012, "the sea is grey, not blue: {name}");
    }
    // Deep water is darker than shallow, or the sea reads as a flat plate.
    assert!(sea_deep.l < sea.l);
    // A three-stop ramp that rises: sage, buff, bare paper.
    let hypso: Vec<f64> = ink::HYPSO.iter().map(|stop| stop.l).collect();
    assert!(hypso[0] < hypso[1] && hypso[1] < hypso[2]);
    assert!(hypso[2] > 0.94, "the tops are not bare paper: {}", hypso[2]);
    // The accent is the only saturated colour on the sheet.
    let hottest = ink::SWATCHES
        .iter()
        .filter(|(name, _)| *name != "accent")
        .map(|(_, swatch)| swatch.chroma)
        .fold(0.0_f64, f64::max);
    assert!(
        accent.chroma > hottest * 1.5,
        "the accent ({}) is not decisively the one saturated ink (next is {hottest})",
        accent.chroma
    );
}

// ---------------------------------------------------------------------------
// Degradation and determinism
// ---------------------------------------------------------------------------

/// Same bytes in, same bytes out (§10).
#[test]
fn the_render_is_reproducible() {
    let first = render_at(sample(), 512, true);
    let second = render_at(sample(), 512, true);
    assert_eq!(first.data(), second.data());
}

/// §9.2: with an empty code tier "cartography draws a country with contours,
/// coast and provinces but no towns or roads".
///
/// Mutation: placing a port at the sheet's centre when its library has no
/// thunks — the prototype's `(0.5, 0.5)` fallback — fails with `a port with no
/// thunk has no position: left: 3, right: 0`, and would put every library's
/// harbour on one spot in the middle of the country.
#[test]
fn an_empty_code_tier_is_still_a_country() {
    let features = features_for(Subject {
        functions: 0,
        edges_per_function: 0,
        thunks: 0,
        ..Subject::default()
    });
    let stats = describe(&features).expect("a survey");
    eprintln!(
        "byte tier only: {} provinces, {} contour loops, {} rivers, {} settlements, {} roads, \
         {} ports",
        stats.provinces,
        stats.closed_contours,
        stats.rivers,
        stats.settlements,
        stats.roads,
        stats.ports
    );
    assert!(stats.provinces > 0, "no provinces on a byte-tier sheet");
    assert!(
        stats.closed_contours > 0,
        "no contours on a byte-tier sheet"
    );
    assert_eq!(stats.settlements, 0);
    assert_eq!(stats.roads, 0);
    assert_eq!(stats.ports, 0, "a port with no thunk has no position");
    assert!(stats.caps.is_empty());
    // The capital **is** drawn: `input.entry_va` is byte-tier information and
    // §7.10 takes the capital from it rather than from a function, so a
    // container with an entry point still has a capital when the code tier is
    // empty. §9.2's "no towns or roads" is about the settlements.
    assert!(
        stats.capital,
        "the entry point is byte-tier information and should still be starred"
    );
}

/// The degenerate sidecars a hand-edited file can produce: no sections, no
/// entry, a flat curve, a shared object with `entry_va == 0`.
///
/// §9.6 reserves panics for internal invariant violations, and none of these
/// is one.
#[test]
fn degenerate_sidecars_render() {
    // Surveyed at the probe grid — what is being checked is that every stage
    // has an answer for the degenerate case, and the resolution decides how
    // long that takes rather than whether it is true. One of them is then
    // rendered whole, because "renders" is the claim.
    for subject in [
        Subject {
            sections: false,
            ..Subject::default()
        },
        Subject {
            entry: false,
            ..Subject::default()
        },
        Subject {
            flat_entropy: true,
            imports: 0,
            thunks: 0,
            ..Subject::default()
        },
        Subject {
            functions: 1,
            edges_per_function: 0,
            imports: 1,
            thunks: 1,
            libraries: 1,
            ..Subject::default()
        },
    ] {
        let features = features_for(subject);
        let survey = Survey::build_with(&features, probe(Tuning::SHIPPED)).expect("a survey");
        assert!(survey.interval > 0.0);
    }
    let pixmap = render_at(
        &features_for(Subject {
            sections: false,
            ..Subject::default()
        }),
        512,
        true,
    );
    assert_eq!(pixmap.width(), 512);
    // …and the entry-point gate is §7.3.7's, both halves: `Raw` **or**
    // `entry_va == 0`. The prototype checked only the first, which put the
    // capital 144 MB into a shared object.
    let no_entry = describe(&features_for(Subject {
        entry: false,
        ..Subject::default()
    }))
    .expect("a survey");
    assert!(!no_entry.capital, "entry_va == 0 must suppress the capital");
    let mut raw = raw_features(Subject::default());
    raw.input.format = BinaryFormat::Raw;
    raw.finalize();
    assert!(
        !describe(&raw).expect("a survey").capital,
        "a raw-salvage render must suppress the capital"
    );
    assert!(stats().capital, "…but an ordinary subject has one");
}

/// Sea level is the 34th percentile of the **interior** histogram, so about a
/// third of the *country* is water — measured over the interior, which is what
/// §7.10 says the percentile is read off.
///
/// Mutation: reading the percentile over the whole sheet instead — the first
/// recorded failure, where "the picture's strongest line was an artefact of
/// the page" — fails with `the interior is 0.3% water`. The drowned rim is
/// more than a third of the sheet on its own, so sea level lands inside the
/// fall, the interior never floods, and the only coastline left is the
/// superellipse.
#[test]
fn sea_level_is_the_thirty_fourth_percentile_of_the_interior() {
    let terrain = shipped_terrain();
    let grid = terrain.grid();
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let margin = (grid as f64 * super::field::INTERIOR_MARGIN) as usize;
    let mut below = 0_usize;
    let mut total = 0_usize;
    for gy in margin..grid - margin {
        for gx in margin..grid - margin {
            total += 1;
            if terrain.h[gy * grid + gx] <= terrain.sea {
                below += 1;
            }
        }
    }
    let share = 100.0 * below as f64 / total as f64;
    let whole = stats().water_bp;
    eprintln!(
        "sea level: {share:.1}% of the interior is water; {:.1}% of the whole sheet is",
        f64::from(whole) / 100.0
    );
    assert!(
        (share - 34.0).abs() < 6.0,
        "the interior is {share:.1}% water, which is not the 34th percentile"
    );
    // The whole sheet is much wetter, because everything past `DOMAIN` is
    // ocean by construction — which is the reason the percentile is read off
    // the interior in the first place.
    assert!(
        f64::from(whole) / 100.0 > share + 5.0,
        "the whole sheet ({:.1}%) is not wetter than the interior ({share:.1}%), so `DOMAIN` is \
         not drowning its margin",
        f64::from(whole) / 100.0
    );
}
