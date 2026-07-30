//! Synthetic `Features` values shared by the schema tests.
//!
//! No producer exists yet — PR 3 owns the whole §3 schema *before* anything
//! fills it in — so these samples are hand-built rather than analyzed. They
//! are shaped like real analysis output (a plausible little ELF64, byte-tier
//! fields genuinely derived from a synthetic 1 KiB "file") and every one of
//! them satisfies `Features::verify`, but nothing here claims to be the
//! output of §4's pipeline. When PR 4 lands real fixtures, its goldens join
//! these rather than replace them: these pin the *schema*, those pin the
//! *analysis*.
//!
//! The draft builders deliberately hand `finalize()` collections in
//! non-canonical order with scrambled provisional indices, so the ordering and
//! index-rewrite rules of §3.9 are exercised rather than trivially satisfied.

// Each integration-test binary uses a subset of these builders, and the
// module is private to whichever test root includes it — so `dead_code` and
// `unreachable_pub` both fire on a shared support module by construction.
#![allow(dead_code)]

use exeviz_core::features::limits::{
    DIGRAM_CELLS, INSTR_LEN_HIST_LEN, MAX_CALL_EDGES, MAX_FUNCTIONS, MAX_FUNCTION_RANGES,
    OPCLASS_COUNT, SYMBOL_NAME_MAX_BYTES,
};
use exeviz_core::features::{
    Arch, BinaryFormat, ByteClass, ByteFeatures, ClassMapBuilder, CodeFeatures, CodeTexture,
    Container, DigramField, Discovery, DiscoveryProvenance, EntropyCurve, Export, Features,
    FingerprintKind, Function, Identity, Import, InputInfo, RelocDensity, Section, SectionKind,
    SeedKind, Segment, SegmentKind, StringKind, StringRef, StringSample, TextureRun, Thunk,
    ThunkKind, TrigramCloud, ValueCurve, Warning, WarningCode, ANALYSIS_VERSION,
    FEATURES_FORMAT_VERSION, NORMALIZATION_VERSION, PERM_R, PERM_W, PERM_X, TOOL_VERSION,
};
use exeviz_core::features::{CallEdge, CallTarget};

/// The token that replaces `tool_version` before a golden comparison (§11.2),
/// so cutting a release does not churn every feature golden. The samples
/// themselves carry the real `TOOL_VERSION`; the harness normalizes.
pub(crate) const GOLDEN_TOOL_VERSION: &str = "0.0.0-golden";

/// Size of the synthetic "file" the rich sample's byte tier is derived from.
pub(crate) const SYNTHETIC_FILE_SIZE: u64 = 1_024;

// ---------------------------------------------------------------------------
// A synthetic input file
// ---------------------------------------------------------------------------

/// A deterministic 1 KiB byte string with the regional structure a real binary
/// has: a header, a code-like region, an ASCII pool, a zero run and a pad run.
///
/// Regions line up exactly with the class map the rich sample carries, so the
/// gap-free invariant of §3.4 is meaningful rather than decorative.
#[must_use]
pub(crate) fn synthetic_file() -> Vec<u8> {
    let mut bytes = Vec::with_capacity(SYNTHETIC_FILE_SIZE as usize);
    // 0..64 — header-ish.
    bytes.extend_from_slice(b"\x7fELF\x02\x01\x01\x00");
    while bytes.len() < 64 {
        let index = bytes.len() as u8;
        bytes.push(index.wrapping_mul(7));
    }
    // 64..576 — code-like: x86-64 prologues, mov/add churn, ret.
    let code_unit: [u8; 16] = [
        0xf3, 0x0f, 0x1e, 0xfa, 0x55, 0x48, 0x89, 0xe5, 0x48, 0x83, 0xec, 0x20, 0x8b, 0x45, 0xfc,
        0xc3,
    ];
    for step in 0..32u8 {
        for (offset, byte) in code_unit.iter().enumerate() {
            // A little variation so the digram is not 16 spikes.
            let jitter = u8::from(offset == 13) * step;
            bytes.push(byte.wrapping_add(jitter));
        }
    }
    // 576..768 — an ASCII string pool.
    let pool = b"exeviz: deterministic generative portraits of executables; ";
    while bytes.len() < 768 {
        let index = bytes.len() - 576;
        bytes.push(pool[index % pool.len()]);
    }
    // 768..1008 — zeros; 1008..1024 — 0xCC padding.
    bytes.resize(1_008, 0);
    bytes.resize(SYNTHETIC_FILE_SIZE as usize, 0xcc);
    bytes
}

/// The dense digram grid of `bytes` (§3.4): row = `b[i]`, col = `b[i+1]`.
#[must_use]
pub(crate) fn digram_of(bytes: &[u8]) -> DigramField {
    let mut counts = vec![0u32; DIGRAM_CELLS];
    for pair in bytes.windows(2) {
        let cell = DigramField::cell_index(pair[0], pair[1]);
        counts[cell] = counts[cell].saturating_add(1);
    }
    let dense: &[u32; DIGRAM_CELLS] = counts.as_slice().try_into().expect("dense grid");
    DigramField::from_counts(dense)
}

/// The byte-value curve of `bytes` (§3.4.1): §3.4.1's window geometry over the
/// buffer, with each window's pair from the schema's own arithmetic.
///
/// Hand-built like everything else here, but *derived* rather than invented —
/// `Features::verify` holds the window and the count to §3.4.1's rule, and a
/// sample whose curve disagreed with its own bytes would pin nothing.
#[must_use]
pub(crate) fn value_curve_of(bytes: &[u8]) -> ValueCurve {
    let file_size = bytes.len() as u64;
    let window = ValueCurve::window_size_for(file_size);
    let count = ValueCurve::window_count_for(file_size);
    let pairs: Vec<(u8, u8)> = (0..count)
        .map(|index| {
            let start = index * u64::from(window);
            let end = if index + 1 == count {
                file_size
            } else {
                start + u64::from(window)
            };
            let mut histogram = [0u64; 256];
            for byte in &bytes[start as usize..end as usize] {
                histogram[usize::from(*byte)] += 1;
            }
            ValueCurve::window_values(&histogram).expect("windows are non-empty")
        })
        .collect();
    ValueCurve::from_pairs(window, &pairs)
}

/// The stride-sampled trigram cloud of `bytes` (§3.4).
#[must_use]
pub(crate) fn trigram_of(bytes: &[u8]) -> TrigramCloud {
    let stride = TrigramCloud::stride_for(bytes.len() as u64);
    let points: Vec<[u8; 3]> = (0..bytes.len().saturating_sub(2))
        .step_by(stride as usize)
        .map(|offset| [bytes[offset], bytes[offset + 1], bytes[offset + 2]])
        .collect();
    TrigramCloud::from_points(stride, &points)
}

// ---------------------------------------------------------------------------
// Minimal sample
// ---------------------------------------------------------------------------

/// The smallest well-formed `Features`: empty container, empty-but-present
/// code tier, ByteOnly identity, one class-map run over the whole file.
///
/// This is the shape §4.10's raw-salvage mode produces, minus the byte-pass
/// products it would carry — it pins the *empty* shapes (`code` present but
/// empty, no sections, no warnings beyond the one) that consumers must handle
/// without branching.
#[must_use]
pub(crate) fn minimal_features() -> Features {
    // A real (if boring) 256-byte input: the byte tier is dense because the
    // fused byte pass runs for every input, container or not (§4.10), and
    // `Features::verify` holds it to that.
    let file: Vec<u8> = (0..256u32)
        .map(|byte| (byte as u8).wrapping_mul(31))
        .collect();
    let file_size = file.len() as u64;
    let mut class_map = ClassMapBuilder::new();
    class_map.push(ByteClass::Data, file_size);

    let mut features = Features {
        format_version: FEATURES_FORMAT_VERSION,
        analysis_version: ANALYSIS_VERSION,
        tool_version: TOOL_VERSION.to_owned(),
        input: InputInfo {
            filename: "blob.bin".to_owned(),
            file_size,
            file_blake3: "b3".repeat(32),
            format: BinaryFormat::Raw,
            arch: Arch::Other("unknown".to_owned()),
            little_endian: true,
            entry_va: 0,
        },
        identity: Identity {
            kind: FingerprintKind::ByteOnly,
            fingerprint: "0f".repeat(32),
            normalization_version: NORMALIZATION_VERSION,
            sketch: [0; 8],
            discovery: DiscoveryProvenance::none(),
        },
        container: Container::empty(),
        bytes: ByteFeatures {
            entropy: EntropyCurve {
                window: EntropyCurve::window_size_for(file_size),
                values_q: vec![2_048],
            },
            value_curve: value_curve_of(&file),
            digram: digram_of(&file),
            trigram: trigram_of(&file),
            class_map: class_map.finish(),
        },
        code: CodeFeatures::empty(),
        warnings: vec![Warning::new(
            WarningCode::RawSalvage,
            "container identification skipped",
        )],
        finalized: false,
    };
    features.finalize();
    features
}

// ---------------------------------------------------------------------------
// Rich sample
// ---------------------------------------------------------------------------

/// A pre-`finalize()` draft touching every field of §3.
///
/// Collections arrive out of canonical order with scrambled provisional
/// indices and cross-references stated in terms of them, so `finalize()` has
/// real sorting and real rewriting to do. `Import::call_count`,
/// `Function::callees_out` and `Function::callers_in` are deliberately wrong
/// here: §3.9 step 3 recomputes them.
#[must_use]
pub(crate) fn rich_draft() -> Features {
    let file = synthetic_file();
    let file_size = file.len() as u64;

    let entropy = EntropyCurve {
        window: EntropyCurve::window_size_for(file_size),
        // Four 256-byte windows: header+code, code, text, zeros+padding.
        values_q: vec![3_204, 2_871, 2_260, 96],
    };

    // Sections are given in a deliberately non-canonical order (§3.9 sorts by
    // va, then file_off, then name) with provisional indices 0..2.
    let mut sections = vec![
        section(
            0,
            ".data",
            SectionKind::Data,
            0x3000,
            512,
            768,
            256,
            PERM_R | PERM_W,
            &entropy,
            file_size,
        ),
        section(
            1,
            ".text",
            SectionKind::Code,
            0x1000,
            512,
            64,
            512,
            PERM_R | PERM_X,
            &entropy,
            file_size,
        ),
        section(
            2,
            ".rodata",
            SectionKind::Rodata,
            0x2000,
            192,
            576,
            192,
            PERM_R,
            &entropy,
            file_size,
        ),
    ];
    sections[0].class_tally[ByteClass::ZeroRun.index()] = 240;
    sections[0].class_tally[ByteClass::PadRun.index()] = 16;
    sections[1].class_tally[ByteClass::Code.index()] = 496;
    sections[1].class_tally[ByteClass::CodeUnclaimed.index()] = 16;
    sections[2].class_tally[ByteClass::AsciiString.index()] = 192;

    let segments = vec![
        Segment {
            index: 0,
            kind: SegmentKind::GnuRelro,
            raw_kind: 0x6474_e552,
            va: 0x3000,
            vsize: 512,
            file_off: 768,
            file_size: 256,
            perms: PERM_R,
        },
        Segment {
            index: 1,
            kind: SegmentKind::Load,
            raw_kind: 1,
            va: 0x1000,
            vsize: 704,
            file_off: 64,
            file_size: 704,
            perms: PERM_R | PERM_X,
        },
    ];

    // Provisional import indices are scrambled relative to (library, symbol).
    let imports = vec![
        import(0, "libc.so.6", "puts", 999),
        import(1, "libc.so.6", "abort", 999),
        import(2, "libm.so.6", "cos", 999),
    ];

    let exports = vec![
        Export {
            name: "exeviz_entry".to_owned(),
            va: 0x1100,
        },
        Export {
            name: "exeviz_alt".to_owned(),
            va: 0x1000,
        },
    ];

    let strings = StringSample {
        total_count: 3,
        total_bytes: 192,
        sample: vec![
            StringRef {
                file_off: 700,
                len: 12,
                kind: StringKind::Ascii,
                text: "executables;".to_owned(),
            },
            StringRef {
                file_off: 576,
                len: 59,
                kind: StringKind::Ascii,
                text: "exeviz: deterministic generative portraits of executables; ".to_owned(),
            },
            StringRef {
                file_off: 640,
                len: 12,
                kind: StringKind::Utf16Le,
                text: "portraits".to_owned(),
            },
        ],
    };

    let mut class_map = ClassMapBuilder::new();
    class_map.push(ByteClass::Header, 64);
    class_map.push(ByteClass::Code, 496);
    class_map.push(ByteClass::CodeUnclaimed, 16);
    class_map.push(ByteClass::AsciiString, 192);
    class_map.push(ByteClass::ZeroRun, 240);
    class_map.push(ByteClass::PadRun, 16);
    assert_eq!(
        class_map.covered_len(),
        file_size,
        "the class map must cover the file (§3.4)"
    );

    // Functions in non-canonical entry-VA order, provisional indices 0..2.
    let functions = vec![
        function(
            0,
            0x1100,
            &[(0x1100, 96), (0x1200, 32)],
            128,
            Some("main"),
            Discovery::Symbol,
            true,
        ),
        function(
            1,
            0x1000,
            &[(0x1000, 128)],
            128,
            Some("_start"),
            Discovery::EntryDescent,
            true,
        ),
        function(
            2,
            0x1080,
            &[(0x1080, 96)],
            90,
            None,
            Discovery::PrologueScan,
            false,
        ),
    ];

    // Cross-references speak the *provisional* indices above; finalize()
    // rewrites them (§3.9 step 2).
    let call_edges = vec![
        CallEdge {
            from: 1,
            to: CallTarget::Function(0),
            count: 3,
        },
        CallEdge {
            from: 0,
            to: CallTarget::Import(0),
            count: 7,
        },
        CallEdge {
            from: 0,
            to: CallTarget::Import(2),
            count: 1,
        },
        CallEdge {
            from: 2,
            to: CallTarget::Unknown,
            count: 4,
        },
        CallEdge {
            from: 1,
            to: CallTarget::Function(2),
            count: 1,
        },
    ];

    let thunks = vec![
        Thunk {
            va: 0x1050,
            import: 2,
            kind: ThunkKind::Plt,
        },
        Thunk {
            va: 0x1030,
            import: 0,
            kind: ThunkKind::Plt,
        },
        Thunk {
            va: 0x1040,
            import: 1,
            kind: ThunkKind::JmpStub,
        },
    ];

    // One texture run for the one executable section, addressed by its
    // provisional index (1 = .text).
    let texture = CodeTexture {
        span_bytes: 256,
        runs: vec![TextureRun::from_spans(
            1,
            0x1000,
            &[74, 68],
            &[248, 231],
            &[1_042, 963],
        )],
    };

    let mut opclass_totals = [0u64; OPCLASS_COUNT];
    opclass_totals[0] = 51;
    opclass_totals[4] = 44;
    opclass_totals[5] = 19;
    opclass_totals[8] = 12;
    opclass_totals[9] = 9;
    opclass_totals[14] = 7;

    Features {
        format_version: FEATURES_FORMAT_VERSION,
        analysis_version: ANALYSIS_VERSION,
        tool_version: TOOL_VERSION.to_owned(),
        input: InputInfo {
            filename: "hello".to_owned(),
            file_size,
            file_blake3: "9a1c".repeat(16),
            format: BinaryFormat::Elf64,
            arch: Arch::X86_64,
            little_endian: true,
            entry_va: 0x1000,
        },
        identity: Identity {
            kind: FingerprintKind::Semantic,
            fingerprint: "5e11".repeat(16),
            normalization_version: NORMALIZATION_VERSION,
            sketch: [
                0x0123_4567_89ab_cdef,
                0xfedc_ba98_7654_3210,
                1,
                u64::MAX,
                0x00ff_00ff_00ff_00ff,
                42,
                0x8000_0000_0000_0000,
                7,
            ],
            discovery: DiscoveryProvenance {
                canonical_function_count: 2,
                canonical_code_bytes: 256,
                phase2_function_count: 1,
                // Unsorted, with a duplicate: finalize() sorts by rank and
                // deduplicates (§3.9).
                seeds_used: vec![
                    SeedKind::EhFrame,
                    SeedKind::Entry,
                    SeedKind::PltThunk,
                    SeedKind::Entry,
                    SeedKind::Symbol,
                ],
                prologue_scan_enabled: true,
                decode_budget_hit: false,
            },
        },
        container: Container {
            sections,
            segments,
            imports,
            exports,
            relocs: RelocDensity::from_counts(4_096, 0x1000, &[3, 0, 11], 14),
            strings,
        },
        bytes: ByteFeatures {
            entropy,
            value_curve: value_curve_of(&file),
            digram: digram_of(&file),
            trigram: trigram_of(&file),
            class_map: class_map.finish(),
        },
        code: CodeFeatures {
            functions,
            call_edges,
            thunks,
            texture,
            opclass_totals,
        },
        // Unsorted: finalize() orders by (code rank, detail) (§3.9).
        warnings: vec![
            Warning::new(WarningCode::NoSymbols, "no .symtab"),
            Warning::new(WarningCode::DecodeErrors, "3 blocks ended early"),
            Warning::new(WarningCode::SectionClamped, ".data"),
            Warning::new(WarningCode::SectionClamped, ".bss"),
        ],
        finalized: false,
    }
}

/// [`rich_draft`] after `finalize()` — the canonical value the golden pins.
#[must_use]
pub(crate) fn rich_features() -> Features {
    let mut features = rich_draft();
    features.finalize();
    features
}

// ---------------------------------------------------------------------------
// Sizing samples (§12.4)
// ---------------------------------------------------------------------------

/// Shape knobs for [`sized_features`], so the sizing test can measure §12.4's
/// stated assumptions and the true cap-maximal worst case separately.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SizingShape {
    /// Number of functions.
    pub(crate) functions: usize,
    /// Number of call edges.
    pub(crate) call_edges: usize,
    /// Ranges per function (§4.4.5 caps this at 64).
    pub(crate) ranges_per_function: usize,
    /// Length of each function's symbol name, or `None` for a stripped build.
    pub(crate) name_len: Option<usize>,
}

impl SizingShape {
    /// §12.4's stated assumptions: "~15 named fields including a 32-char
    /// norm_hash, an ~88-char opclass_mix_b64, and a 15-entry len_hist".
    #[must_use]
    pub(crate) fn design_assumptions(functions: usize, call_edges: usize) -> Self {
        SizingShape {
            functions,
            call_edges,
            ranges_per_function: 1,
            name_len: None,
        }
    }

    /// The worst case the caps actually permit: every function at the 64-range
    /// cap (§4.4.5) carrying a name at the 256-byte cap (§3.3).
    #[must_use]
    pub(crate) fn cap_maximal(functions: usize, call_edges: usize) -> Self {
        SizingShape {
            functions,
            call_edges,
            ranges_per_function: MAX_FUNCTION_RANGES,
            name_len: Some(SYMBOL_NAME_MAX_BYTES),
        }
    }
}

/// A finalized `Features` of the requested shape, with a full byte tier.
///
/// Used to measure sidecar size against §12.4's claims. Everything is
/// synthetic but structurally valid: `finalize()` runs, so the value obeys
/// every invariant a real sidecar does.
#[must_use]
pub(crate) fn sized_features(shape: SizingShape) -> Features {
    assert!(
        shape.functions <= MAX_FUNCTIONS,
        "§4.4.2 caps functions at {MAX_FUNCTIONS}"
    );
    assert!(
        shape.call_edges <= MAX_CALL_EDGES,
        "§4.5.3 caps edges at {MAX_CALL_EDGES}"
    );
    let mut features = rich_draft();

    // A 5 MiB input: the byte tier's size does not depend on this (§12.4), but
    // the class map and entropy curve do.
    let file_size = 5 * 1_024 * 1_024u64;
    features.input.file_size = file_size;
    let window = EntropyCurve::window_size_for(file_size);
    let windows = EntropyCurve::window_count_for(file_size) as usize;
    features.bytes.entropy = EntropyCurve {
        window,
        values_q: (0..windows)
            .map(|index| ((index * 977) % 4_097) as u16)
            .collect(),
    };
    // §3.4.1's curve at the same size — 65,536 windows here, which is the
    // count the rule holds every input to and therefore the field's worst
    // case (§12.4).
    let value_window = ValueCurve::window_size_for(file_size);
    let value_windows = ValueCurve::window_count_for(file_size) as usize;
    features.bytes.value_curve = ValueCurve::from_pairs(
        value_window,
        &(0..value_windows)
            .map(|index| (((index * 31) % 256) as u8, ((index * 17) % 256) as u8))
            .collect::<Vec<_>>(),
    );
    // A pathological class map: 4,096 alternating runs, then the remainder.
    let mut class_map = ClassMapBuilder::new();
    let mut covered = 0u64;
    for index in 0..4_096u64 {
        let class = if index % 2 == 0 {
            ByteClass::Code
        } else {
            ByteClass::Data
        };
        class_map.push(class, 64);
        covered += 64;
    }
    class_map.push(ByteClass::HighEntropy, file_size - covered);
    features.bytes.class_map = class_map.finish();
    // §3.3 ties `Section::entropy_q` to the curve, so replacing the curve
    // means recomputing it — `verify()` checks that the two agree.
    for section in &mut features.container.sections {
        let end = section.file_off + section.file_size;
        section.entropy_q = features
            .bytes
            .entropy
            .mean_q(file_size, section.file_off, end)
            .unwrap_or(0);
    }
    // The trigram cloud at its cap: 262,144 points ≈ 1 MiB encoded.
    let points: Vec<[u8; 3]> = (0..262_144u32)
        .map(|index| [(index >> 16) as u8, (index >> 8) as u8, index as u8])
        .collect();
    features.bytes.trigram = TrigramCloud::from_points(20, &points);

    let mut opclass_mix = [0u32; OPCLASS_COUNT];
    for (index, slot) in opclass_mix.iter_mut().enumerate() {
        *slot = (index as u32 + 1) * 37;
    }
    let mix_b64 = Function::encode_opclass_mix(&opclass_mix);

    features.code.functions = (0..shape.functions)
        .map(|index| {
            let entry_va = 0x40_0000u64 + (index as u64) * 0x400;
            let ranges: Vec<(u64, u64)> = (0..shape.ranges_per_function as u64)
                .map(|range| (entry_va + range * 6, 4))
                .collect();
            Function {
                index: index as u32,
                entry_va,
                claimed_len: ranges.iter().map(|&(_, len)| len).sum(),
                ranges,
                name: shape.name_len.map(|len| {
                    let mut name = format!("_ZN6exeviz8function{index}17h");
                    name.truncate(len.min(name.len()));
                    while name.len() < len {
                        name.push('a');
                    }
                    name
                }),
                discovery: Discovery::Symbol,
                fingerprint_member: true,
                norm_hash: format!("{:032x}", index as u128 * 0x9e37_79b9_7f4a_7c15),
                instr_count: 137,
                basic_blocks: 21,
                cfg_edges: 29,
                cyclomatic: 10,
                loop_depth_max: 2,
                branch_count: 13,
                opclass_mix_b64: mix_b64.clone(),
                len_hist: [11, 22, 33, 14, 5, 6, 7, 8, 9, 1, 2, 3, 4, 5, 6],
                callees_out: 0,
                callers_in: 0,
            }
        })
        .collect();

    let function_count = shape.functions.max(1) as u32;
    features.code.call_edges = (0..shape.call_edges)
        .map(|index| {
            let index = index as u32;
            // `lap` keeps the pairs distinct once the edge count exceeds the
            // function count, so aggregation (one record per (from, to)) is
            // not silently deduplicating the sample away.
            let lap = index / function_count;
            CallEdge {
                from: index % function_count,
                to: CallTarget::Function(
                    (index.wrapping_mul(7).wrapping_add(lap + 1)) % function_count,
                ),
                count: (index % 97) + 1,
            }
        })
        .collect();
    // Aggregation makes (from, to) pairs unique; drop the duplicates the
    // formula above can produce so the value stays canonical.
    features.code.call_edges.sort_by(CallEdge::canonical_cmp);
    features
        .code
        .call_edges
        .dedup_by(|a, b| a.from == b.from && a.to == b.to);
    features.code.thunks.clear();
    features.code.texture.runs.clear();

    features.finalize();
    features
}

// ---------------------------------------------------------------------------
// Small builders
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn section(
    index: u32,
    name: &str,
    kind: SectionKind,
    va: u64,
    vsize: u64,
    file_off: u64,
    file_size: u64,
    perms: u8,
    entropy: &EntropyCurve,
    total_file_size: u64,
) -> Section {
    Section {
        index,
        name: name.to_owned(),
        kind,
        va,
        vsize,
        file_off,
        file_size,
        perms,
        // §3.3: the coverage-weighted mean of the windows overlapping this
        // section's file range — the same rule as §7.3.4, no second pass.
        entropy_q: entropy
            .mean_q(total_file_size, file_off, file_off + file_size)
            .unwrap_or(0),
        class_tally: [0; 13],
    }
}

fn import(index: u32, library: &str, symbol: &str, call_count: u32) -> Import {
    Import {
        index,
        library: library.to_owned(),
        symbol: symbol.to_owned(),
        call_count,
    }
}

fn function(
    index: u32,
    entry_va: u64,
    ranges: &[(u64, u64)],
    claimed_len: u64,
    name: Option<&str>,
    discovery: Discovery,
    fingerprint_member: bool,
) -> Function {
    let mut opclass_mix = [0u32; OPCLASS_COUNT];
    opclass_mix[0] = 17 + index;
    opclass_mix[4] = 21;
    opclass_mix[8] = 4;
    opclass_mix[9] = 1;
    let mut len_hist = [0u32; INSTR_LEN_HIST_LEN];
    len_hist[0] = 9;
    len_hist[2] = 14;
    len_hist[4] = 6;
    Function {
        index,
        entry_va,
        ranges: ranges.to_vec(),
        claimed_len,
        name: name.map(str::to_owned),
        discovery,
        fingerprint_member,
        norm_hash: format!("{:032x}", 0xdead_beefu64 + u64::from(index)),
        instr_count: 29 + index,
        basic_blocks: 5,
        cfg_edges: 6,
        cyclomatic: 3,
        loop_depth_max: 1,
        branch_count: 2,
        opclass_mix_b64: Function::encode_opclass_mix(&opclass_mix),
        len_hist,
        // Deliberately wrong: §3.9 step 3 recomputes both.
        callees_out: 999,
        callers_in: 999,
    }
}
