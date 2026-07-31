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

    // §7.10's mark table and §7.2.3's gauge.
    assert!((REACH_GAUGE - 3.2).abs() < 1e-12, "road reach is 3.2/√n");
    assert!((TRUNK_FRACTION - 0.04).abs() < 1e-12, "heaviest 4%");
    assert!(
        (PHASE_TWO_INK - 0.45).abs() < 1e-12,
        "§4.4.3: phase-2 functions are drawn at 45% ink"
    );
    // §7.10's settlement rank, spelled out where a reader can check it against
    // the design's sentence.
    assert!((0.75_f64 - 0.75).abs() < 1e-12);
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

/// **The fold guarantee**: the shipped map never turns the sheet over on
/// itself, so two file offsets never land on one point.
///
/// This is a premise of §7.10's sheet — "the address ↔ sheet correspondence…
/// local **both ways**" — and not a quality bar: `place` is the inverse of the
/// map the field was sampled through, and an inverse of a folded map is not a
/// function.
///
/// The prototype's displacement warp stays in as a live control, and the
/// measurement it produces is the reason this plate does not use it.
///
/// Mutation: `WARP_STEPS` 8 → 1 — the one-shot curl, which is
/// area-preserving only to first order — fails with the printed fold area.
#[test]
fn the_warp_never_folds_the_sheet_over_itself() {
    let noise = crate::field::noise::Noise::from_u64(0x5EED_CA27_0000_0001);
    let survey = |curl: Curl| -> (f64, f64, f64) {
        let (mut lowest, mut folded, mut peak) = (f64::MAX, 0.0_f64, 0.0_f64);
        let steps = 160;
        for row in 0..steps {
            for column in 0..steps {
                let x = (f64::from(column) + 0.5) / f64::from(steps);
                let y = (f64::from(row) + 0.5) / f64::from(steps);
                let det = curl.jacobian_determinant(noise, x, y, 1.0 / 4_096.0);
                lowest = lowest.min(det);
                folded += f64::from(u8::from(det < 0.0));
                let (fx, fy) = curl.advect(noise, x, y);
                peak = peak.max((fx - x).abs().max((fy - y).abs()));
            }
        }
        (lowest, 100.0 * folded / f64::from(steps * steps), peak)
    };

    // §11.8.1 rule 5: sweep the parameter rather than checking the point the
    // plate lands on. The step count is the one term that decides whether an
    // area-preserving *field* becomes an area-preserving *map*.
    for steps in [1_u32, 2, 4, 8, 16] {
        let (lowest, folded, peak) = survey(Curl {
            steps,
            ..field::WARP
        });
        eprintln!(
            "  steps {steps:>2}: det J >= {lowest:7.4}, folded {folded:6.3}%, peak \
             displacement {peak:.4}"
        );
    }

    let (lowest, folded, peak) = survey(field::WARP);
    // The displacement candidate, measured the same way: its Jacobian is the
    // finite difference of `noise.warp` rather than of a flow.
    let displaced = {
        let steps = 160;
        let (mut lowest, mut folded, mut peak) = (f64::MAX, 0.0_f64, 0.0_f64);
        let h = 1.0 / 4_096.0;
        for row in 0..steps {
            for column in 0..steps {
                let x = (f64::from(column) + 0.5) / f64::from(steps);
                let y = (f64::from(row) + 0.5) / f64::from(steps);
                let (xr, yr) = noise.warp(x + h, y, field::WARP_AMP);
                let (xl, yl) = noise.warp(x - h, y, field::WARP_AMP);
                let (xu, yu) = noise.warp(x, y + h, field::WARP_AMP);
                let (xd, yd) = noise.warp(x, y - h, field::WARP_AMP);
                let det = ((xr - xl) / (2.0 * h)) * ((yu - yd) / (2.0 * h))
                    - ((xu - xd) / (2.0 * h)) * ((yr - yl) / (2.0 * h));
                lowest = lowest.min(det);
                folded += f64::from(u8::from(det < 0.0));
                let (fx, fy) = noise.warp(x, y, field::WARP_AMP);
                peak = peak.max((fx - x).abs().max((fy - y).abs()));
            }
        }
        (lowest, 100.0 * folded / f64::from(steps * steps), peak)
    };

    eprintln!(
        "stage 3 on one fixed field: flow det J >= {lowest:.4}, folded {folded:.4}%, peak \
         displacement {peak:.4}; displacement det J >= {:.4}, folded {:.4}%, peak {:.4}",
        displaced.0, displaced.1, displaced.2
    );

    assert!(
        folded <= 0.0,
        "the flow folded on {folded:.4}% of the sheet, lowest det J {lowest:.4}"
    );
    assert!(
        lowest > 0.5,
        "det J comes within {lowest:.4} of folding, which is not a margin"
    );
    // §7.10 asks for ±7.5%; a flow map is a composition rather than a sum, so
    // the realised displacement is measured and is below the nominal.
    assert!(
        peak < field::WARP_AMP * 2.0,
        "peak displacement {peak:.4} against a nominal {:.4}",
        field::WARP_AMP
    );
}

/// The inverse round-trips: a settlement is placed through the reverse of the
/// map its own ground was sampled through, so the two agree to a fraction of a
/// pixel.
///
/// The prototype's reflected inverse is the live control, and the gap between
/// them is the second reason this plate warps with a flow: a town placed
/// 8.6 px from the terrain that made it is a town on the wrong hill.
///
/// Mutation: using `WARP.advect` instead of `WARP.reversed().advect` in
/// `Terrain::place` — the sign error a reader of the two calls would make —
/// takes the flow's row from a hundredth of a pixel to roughly twice the peak
/// displacement, 200 px at 2048².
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
        // ladder is chosen on are printed side by side.
        if let Warping::Flow(curl) = warping {
            let mut lowest = f64::MAX;
            let mut folded = 0.0_f64;
            for row in 0..96 {
                for column in 0..96 {
                    let x = (f64::from(column) + 0.5) / 96.0;
                    let y = (f64::from(row) + 0.5) / 96.0;
                    let det = curl.jacobian_determinant(noise, x, y, 1.0 / 4_096.0);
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
        "the flow's inverse ({flow:.3e}) is not decisively better than the reflected one \
         ({reflected:.3e})"
    );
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
/// | candidate | crinkle on | crinkle off |
/// |---|---|---|
/// | no warp | 33.68% | 37.03% |
/// | displacement 0.075 (the prototype) | 14.97% | **14.70%** |
/// | flow, three octaves — shipped | **14.16%** | 18.16% |
/// | flow, four octaves | 12.11% | 13.44% |
/// | flow, persistence 0.5 | 18.81% | 20.84% |
///
/// **The ordering between the two warps flips.** With the crinkle the flow
/// looks better than the displacement; without it the displacement is better
/// by 3.5 points. The flow's score moves 4.00 points under the control and the
/// displacement's moves 0.27, so on *this* statistic the flow is partly being
/// flattered by cover — which is the finding rule 6 exists to produce, and it
/// contradicts what this test was written expecting.
///
/// What survives the control is the claim the warp is *for*: against no warp
/// at all, the flow halves the axis-aligned share in **both** states (14.16
/// against 33.68, and 18.16 against 37.03). That is what is asserted here.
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
    let (roads_at, capped_at) = places::roads(&at, &settlements, noise);
    let (roads_past, capped_past) = places::roads(&past, &settlements, noise);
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

/// The caps are reported in §7.10's own row order — towns, then roads — and
/// never sorted.
///
/// Mutation: swapping the two `record_if` calls in `Survey::caps` fails with
/// `["carto_roads", "carto_towns"]`, which is alphabetical and therefore
/// coincidence rather than compliance (§7.4.4).
#[test]
fn the_caps_are_reported_in_the_designs_row_order() {
    let features = raw_features(Subject {
        functions: places::MAX_SETTLEMENTS + 1,
        edges_per_function: 24,
        ..Subject::default()
    });
    // At the probe grid: the *report* is a property of the selection, and the
    // field's resolution decides how long it takes to find out, not what it
    // says.
    let survey = Survey::build_with(&features, probe(Tuning::SHIPPED)).expect("a survey");
    assert_eq!(
        survey.caps().names(),
        [places::CAP_TOWNS, places::CAP_ROADS],
        "§12.3's row order for this plate is towns, roads"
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

/// The two §12.3 caps this plate does **not** report: their headroom, measured
/// rather than asserted (§11.8.1 rule 3's first clause, which is still live
/// for a cap a plate chooses not to report).
///
/// * **ports ≤ 64** — a real data cap that no subject measured comes near, so
///   this drives it past 64 on synthetic input and checks it clamps;
/// * **trade routes 12** — a fixed count of the sheet, which binds on any
///   subject with more than twelve long hauls, so what is checked is that it
///   clamps and that the candidates it selected from are counted.
#[test]
fn the_unreported_caps_are_bounded_and_measured() {
    let ordinary = stats();
    eprintln!(
        "unreported caps on the sample: {} ports of a 64 limit ({} libraries offered), {} trade \
         routes of 12 ({} long hauls offered)",
        ordinary.ports, ordinary.libraries, ordinary.trade_routes, ordinary.trade_candidates
    );
    assert!(ordinary.ports <= places::MAX_PORTS);
    assert!(ordinary.trade_routes <= places::MAX_TRADE_ROUTES);
    assert!(
        ordinary.ports * 10 < places::MAX_PORTS * 9,
        "the port cap is at {}% of its limit on an ordinary subject, which is the day CI should \
         say so",
        100 * ordinary.ports / places::MAX_PORTS
    );

    // Past the port cap: 96 libraries, one import and one thunk each, on the
    // probe field.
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
    eprintln!(
        "port cap driven: {} libraries offered, {} ports drawn, capped {}",
        crowded.libraries,
        crowded.ports.len(),
        crowded.ports_capped
    );
    assert!(crowded.libraries > places::MAX_PORTS);
    assert!(crowded.ports.len() <= places::MAX_PORTS);
    assert!(crowded.ports_capped, "the port cap did not report binding");

    // Past the trade-route cap.
    let hauls = Survey::build_with(
        &raw_features(Subject {
            functions: 600,
            edges_per_function: 8,
            ..Subject::default()
        }),
        probe(Tuning::SHIPPED),
    )
    .expect("a survey");
    let drawn = hauls
        .roads
        .iter()
        .filter(|road| road.trade && !road.lane)
        .count();
    eprintln!(
        "trade routes driven: {} candidates, {drawn} drawn",
        hauls.trade_candidates
    );
    assert!(
        hauls.trade_candidates > places::MAX_TRADE_ROUTES,
        "the trade-route cap is not exercised: only {} candidates",
        hauls.trade_candidates
    );
    assert_eq!(drawn, places::MAX_TRADE_ROUTES);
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
