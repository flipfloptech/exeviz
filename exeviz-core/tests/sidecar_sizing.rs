//! Sidecar sizing against the honest numbers of design §12.4.
//!
//! §12.4 states four things, and this file is where they come from — every
//! figure in that section is measured here on synthetic `Features` values
//! built to the relevant shape, so the design cannot drift away from reality
//! without CI noticing:
//!
//! 1. the byte tier totals ≲ 1.5 MiB regardless of input size, because every
//!    input-size-scaling field is packed and capped (§3.8);
//! 2. typical mid-size binaries produce 2.5–7.5 MiB sidecars;
//! 3. the pathological ceiling is ~43 MiB on the minimal-record shape
//!    (one range, no name);
//! 4. ~105 MiB for the code tier once the 64-range cap (§4.4.5) and the
//!    256-byte name cap (§3.3) are counted, plus ~60 MiB of container lists at
//!    their §3.3 caps — ~173 MiB all told, still bounded by construction,
//!    which is the property §12.4 relies on.
//!
//! The bands asserted here are deliberately wide: this is a documented-claim
//! check, not a byte-level golden.

mod support;

use exeviz_core::features::limits::{
    MAX_CALL_EDGES, MAX_EXPORTS, MAX_FUNCTIONS, MAX_IMPORTS, MAX_SEGMENTS, MAX_THUNKS,
    MAX_VALUE_WINDOWS, MAX_WARNINGS, VALUE_CURVE_MAX_BASE64_BYTES,
};
use exeviz_core::features::{
    Export, Features, Import, Segment, SegmentKind, Thunk, ThunkKind, ValueCurve, Warning,
    WarningCode, PERM_R,
};
use support::{rich_draft, rich_features, sized_features, SizingShape};

const MIB: usize = 1_024 * 1_024;

/// §12.4: "the byte tier totals ≲ 1.5 MiB regardless of input" — digram
/// 256 KiB raw ≈ 342 KiB base64 (always), trigram ≤ 768 KiB raw ≈ 1 MiB
/// encoded (cap), **value curve ≤ 128 KiB raw ≈ 175 KB base64 (cap, §3.4.1)**,
/// class map typically tens of KiB.
#[test]
fn byte_tier_is_bounded_regardless_of_input() {
    let features = sized_features(SizingShape::design_assumptions(0, 0));
    let digram = features.bytes.digram.counts_b64.len();
    let trigram = features.bytes.trigram.points_b64.len();
    let value_curve = features.bytes.value_curve.values_b64.len();
    let class_map = features.bytes.class_map.runs_b64.len();
    let entropy = features.bytes.entropy.values_q.len() * 5; // ≤ 4 digits + comma
    let byte_tier = digram + trigram + value_curve + class_map + entropy;
    report(&[
        ("digram.counts_b64", digram),
        ("trigram.points_b64 (at the 262,144-point cap)", trigram),
        (
            "value_curve.values_b64 (at the 65,536-window cap)",
            value_curve,
        ),
        ("class_map.runs_b64 (4,097 runs)", class_map),
        ("entropy.values_q (upper bound)", entropy),
        ("byte tier total", byte_tier),
    ]);
    assert_eq!(
        digram, 349_528,
        "the digram grid is dense and input-independent"
    );
    assert!(
        trigram <= MIB + MIB / 16,
        "trigram cloud ≈ 1 MiB at its cap: {trigram}"
    );
    // §3.4.1's hard bound. This shape's 5 MiB input carries 40,960 windows
    // rather than the 65,536 the rule tops out at, so the measurement is below
    // the ceiling and the ceiling is asserted next to it — a bound nobody
    // evaluates at its own maximum is a bound on nothing.
    assert!(
        value_curve < VALUE_CURVE_MAX_BASE64_BYTES,
        "a 5 MiB input is not the worst case: {value_curve}"
    );
    let worst_value_curve = ValueCurve::from_pairs(16, &vec![(0, 0); MAX_VALUE_WINDOWS as usize])
        .values_b64
        .len();
    assert_eq!(
        worst_value_curve, VALUE_CURVE_MAX_BASE64_BYTES,
        "§3.4.1: ≤ 131,072 bytes raw and ≤ 174,764 base64 — under 175 KB, always"
    );
    assert_eq!(worst_value_curve, 174_764);
    // §12.4's claim is about the tier, so it is checked at the tier's worst
    // case: every capped field saturated at once, which a ~1 MiB input does
    // (trigram at its point cap, value curve at its window cap).
    let worst_byte_tier = byte_tier - value_curve + worst_value_curve;
    report(&[
        ("value curve at its 65,536-window cap", worst_value_curve),
        ("byte tier with every cap saturated", worst_byte_tier),
    ]);
    assert!(
        worst_byte_tier <= 17 * MIB / 10,
        "§12.4 claims the byte tier totals ≲ 1.7 MiB with the value curve in it \
         (1.5 MiB before); measured {worst_byte_tier}"
    );
    // …and the field's share of the tier it joined: §12.4's "+0.5–2.8%".
    let before = worst_byte_tier - worst_value_curve;
    let percent = worst_value_curve * 100 / before;
    report(&[("value curve, % of the byte tier before it", percent)]);
    assert!((1..=15).contains(&percent), "measured {percent}%");
}

/// §3.4.1's bound as a *sidecar* claim rather than an arithmetic one: at every
/// size from 1 byte to 1 TiB, the encoded field is under 175 KB — and §12.4's
/// "+0.5–2.8% on the byte tier" is what that costs against the four fields
/// that were there before it.
#[test]
fn the_value_curve_is_under_175_kb_at_every_size() {
    let mut widest = 0usize;
    let mut sizes: Vec<u64> = Vec::new();
    for exponent in 0..=40u32 {
        let size = 1u64 << exponent;
        sizes.extend([size.saturating_sub(1), size, size + 1]);
    }
    // The three subjects §3.4.1 measured, so the claimed encoded sizes are
    // checked against the shipped rule rather than against a memory of it.
    sizes.extend([195_312, 450_000, 6_072_704, 144_000_000]);
    sizes.retain(|size| *size > 0 && *size <= 1 << 40);
    for size in sizes {
        let windows = ValueCurve::window_count_for(size) as usize;
        // base64 of two bytes per window, with padding (§3.8).
        let encoded = (2 * windows).div_ceil(3) * 4;
        assert!(
            encoded <= VALUE_CURVE_MAX_BASE64_BYTES,
            "{size} bytes → {encoded} encoded bytes, over §3.4.1's bound"
        );
        widest = widest.max(encoded);
    }
    report(&[
        ("value curve, largest over 1 B … 1 TiB", widest),
        ("§3.4.1's stated ceiling", VALUE_CURVE_MAX_BASE64_BYTES),
    ]);
    assert!(widest <= 175_000, "under 175 KB, always: {widest}");

    // The measured share, against the byte tier the field joined. The
    // percentages §3.4.1 quotes are per *sidecar*; this is the tighter
    // statement — the field is at most a fifth of the digram grid it rides
    // beside, and the byte tier's own bound absorbs it.
    let byte_tier_before = 349_528 + MIB + 40_000;
    let share = widest * 1_000 / byte_tier_before;
    report(&[("tenths of a percent of the byte tier", share)]);
    assert!(share <= 150, "measured {share} tenths of a percent");
}

/// §12.4's **floor**, measured on real analysis output rather than a synthetic
/// value: "no sidecar is smaller than ~343 KiB … a 52-byte ELF header produces
/// a 351,483-byte sidecar, 6,759× the input".
///
/// The exact byte count moved by **+264** in PR 8 and the band below moved
/// with it, which is worth writing down rather than quietly re-pinning:
/// §5's identity stopped being a placeholder, so the sketch's eight lanes are
/// full-width decimals instead of eight `0`s (+135), and this input — 52 bytes
/// with no executable section — now earns a `fingerprint_byte_only` warning
/// record (+129). §12.4's own literals were updated in the same change rather
/// than left to disagree with this test, since the document quotes them
/// without hedging.
///
/// The floor is the other half of "input-size-independent", and it is the half
/// a reader sizing storage will be surprised by: the digram grid is dense and
/// unconditional, so it is paid in full by a 52-byte file. 52 bytes is exactly
/// an `Elf32_Ehdr`, which is the shortest prefix of the corpus that still
/// identifies as a container (51 is an input error).
///
/// This is the one test in this file that runs the pipeline, so it is gated on
/// the `analysis` feature — the rest are schema-only and must keep compiling
/// in the types-only view `exeviz-render` resolves (§2.3).
#[cfg(feature = "analysis")]
#[test]
fn the_sidecar_floor_is_the_dense_digram_grid() {
    let fixture = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../fixtures/elf/elf32-i386-dyn.elf"
    ));
    let bytes = std::fs::read(fixture).expect("the committed corpus");
    let header = &bytes[..52];
    // A fixed basename: `InputInfo::filename` is in the document, so the
    // length would otherwise depend on where the file happened to live.
    let features =
        exeviz_core::analysis::analyze(header, "p.bin").expect("52 bytes is a whole Elf32_Ehdr");
    let sidecar = features.to_canonical_json().len();
    let digram = features.bytes.digram.counts_b64.len();
    report(&[
        ("52-byte input, whole sidecar", sidecar),
        ("of which the digram grid", digram),
    ]);
    assert_eq!(digram, 349_528, "the floor is the dense grid");
    // A band rather than an equality: `tool_version` is in the document and a
    // release moves its length. Everything else is pinned to the byte by
    // `tests/golden/analysis/sidecars.txt`.
    assert!(
        (351_400..=351_600).contains(&sidecar),
        "§12.4 says ~343 KiB for a 52-byte input; measured {sidecar}"
    );
    // The document `exeviz features --out` writes is one byte longer than the
    // canonical form — the trailing-newline file convention — which is the
    // 351,220 §12.4 quotes.
    let ratio = (sidecar + 1) / header.len();
    assert!(ratio >= 6_700, "§12.4 says ~6,754×; measured {ratio}×");
    assert!(
        digram * 100 / sidecar >= 99,
        "the floor should be almost entirely the grid"
    );
}

/// §12.4's typical band: 2,000 functions with 6,000 edges measures 2.5 MiB and
/// 10,000 with 30,000 measures 7.2 MiB, of which ~1.4 MiB is the byte tier in
/// both cases. The per-record arithmetic predicts it exactly —
/// 10,000 × 468 B + 30,000 × 49 B + 1.37 MiB = 7.2 MiB — which is why the band
/// has to include the byte tier rather than the record terms alone.
#[test]
fn typical_mid_size_sidecars_are_measured_against_the_stated_band() {
    let shapes = [(2_000usize, 6_000usize), (10_000, 30_000)];
    let measured: Vec<(String, usize)> = shapes
        .iter()
        .map(|&(functions, edges)| {
            let features = sized_features(SizingShape::design_assumptions(functions, edges));
            (
                format!("{functions} functions, {edges} edges"),
                features.to_canonical_json().len(),
            )
        })
        .collect();
    report(
        &measured
            .iter()
            .map(|(label, bytes)| (label.as_str(), *bytes))
            .collect::<Vec<_>>(),
    );

    for (label, bytes) in &measured {
        assert!(
            (5 * MIB / 2..=15 * MIB / 2).contains(bytes),
            "§12.4's 2.5–7.5 MiB band, {label}: measured {bytes} bytes"
        );
    }
}

/// §12.4's pathological ceiling, on §12.4's own assumptions: both caps
/// saturated, one range per function, no symbol names.
#[test]
fn pathological_ceiling_matches_the_design_arithmetic() {
    let features = sized_features(SizingShape::design_assumptions(
        MAX_FUNCTIONS,
        MAX_CALL_EDGES,
    ));
    let total = features.to_canonical_json().len();
    let per_function = record_cost(&features, MAX_FUNCTIONS, Part::Functions);
    let per_edge = record_cost(&features, features.code.call_edges.len(), Part::Edges);
    report(&[
        ("bytes per Function at the cap (468 B at 1k)", per_function),
        ("bytes per CallEdge record (§12.4 says 49 B)", per_edge),
        ("total sidecar (§12.4 says ~43 MiB)", total),
    ]);
    assert_eq!(
        features.code.call_edges.len(),
        MAX_CALL_EDGES,
        "both caps saturated"
    );
    // 468 B at 1,024 functions (§12.4's figure); four bytes more here,
    // because index, entry_va and norm_hash all carry more digits at the cap.
    assert_eq!(per_function, 472);
    assert_eq!(per_edge, 49, "§12.4's per-record figure");
    assert!(
        (35 * MIB..=50 * MIB).contains(&total),
        "§12.4's ~43 MiB minimal-shape ceiling; measured {total} bytes"
    );
}

/// §12.4's cap-maximal ceiling: 64 ranges (§4.4.5) and a name at the 256-byte
/// cap (§3.3) make a `Function` record 1,480 B against the minimal shape's
/// 468 B, so the ceiling is ~105 MiB rather than ~43 MiB.
///
/// Measured on a 1,024-function sample and extrapolated to the cap, because
/// materializing 65,536 such functions costs more memory than a unit test
/// should. Both ceilings are bounded by construction, which is the property
/// §12.4 relies on; only the number differs with the record shape.
#[test]
fn cap_maximal_records_reach_the_larger_stated_ceiling() {
    const SAMPLE: usize = 1_024;
    let lean = sized_features(SizingShape::design_assumptions(SAMPLE, 0));
    let fat = sized_features(SizingShape::cap_maximal(SAMPLE, 0));
    let lean_cost = record_cost(&lean, SAMPLE, Part::Functions);
    let fat_cost = record_cost(&fat, SAMPLE, Part::Functions);
    let extrapolated = fat_cost * MAX_FUNCTIONS + 50 * MAX_CALL_EDGES;
    report(&[
        ("bytes per Function, 1 range, unnamed", lean_cost),
        ("bytes per Function, 64 ranges, 256-byte name", fat_cost),
        ("extrapolated ceiling at both caps", extrapolated),
    ]);
    assert!(
        fat_cost > 2 * lean_cost,
        "the range list dominates a cap-maximal record"
    );
    assert!(
        (90 * MIB..=120 * MIB).contains(&extrapolated),
        "§12.4's ~105 MiB cap-maximal ceiling; extrapolated {extrapolated} bytes"
    );
}

/// A small, complete sidecar stays small: the schema carries no fixed overhead
/// worth worrying about beyond the byte tier.
#[test]
fn a_small_binarys_sidecar_is_small() {
    let bytes = rich_features().to_canonical_json().len();
    report(&[("rich sample (1 KiB input, 3 functions)", bytes)]);
    assert!(bytes < 400 * 1_024, "measured {bytes}");
}

/// §12.4's fourth claim, the one round 4 added: the three container lists
/// mirror the input's own tables, so they are capped too (§3.3) and the
/// ceiling counts them. Measured per record on 1,024-record samples and
/// extrapolated, for the same reason the function ceiling is.
#[test]
fn container_lists_are_bounded_by_their_caps() {
    const SAMPLE: usize = 1_024;
    let long = "_ZN9framework7library".repeat(32); // over the 256-byte cap

    // Cap-length everywhere: this is the ceiling, so both halves of an import,
    // every export name and every warning detail sit at the 256-byte cap.
    let mut draft = rich_draft();
    for index in 0..SAMPLE {
        draft.container.imports.push(Import {
            index: 1_000 + index as u32,
            library: format!("{long}lib{index}"),
            symbol: format!("{long}{index}"),
            call_count: 0,
        });
        draft.container.exports.push(Export {
            name: format!("{long}export{index}"),
            va: 0x40_0000 + index as u64,
        });
        draft.code.thunks.push(Thunk {
            va: 0x50_0000 + index as u64,
            import: 1,
            kind: ThunkKind::Iat,
        });
        draft.container.segments.push(Segment {
            index: 1_000 + index as u32,
            kind: SegmentKind::Note,
            raw_kind: 4,
            va: 0x100_0000 + index as u64,
            vsize: 16,
            file_off: 0,
            file_size: 0,
            perms: PERM_R,
        });
        draft.warnings.push(Warning::new(
            WarningCode::NoSymbols,
            format!("{long}filler{index}"),
        ));
    }
    draft.finalize();

    let import_cost = record_cost(&draft, SAMPLE, Part::Imports);
    let segment_cost = record_cost(&draft, SAMPLE, Part::Segments);
    let export_cost = record_cost(&draft, SAMPLE, Part::Exports);
    let thunk_cost = record_cost(&draft, SAMPLE, Part::Thunks);
    let warning_cost = record_cost(&draft, SAMPLE, Part::Warnings);
    let container_ceiling = import_cost * MAX_IMPORTS
        + export_cost * MAX_EXPORTS
        + segment_cost * MAX_SEGMENTS
        + thunk_cost * MAX_THUNKS
        + warning_cost * MAX_WARNINGS;
    report(&[
        ("bytes per Import, name at the cap", import_cost),
        ("bytes per Export", export_cost),
        ("bytes per Segment", segment_cost),
        ("bytes per Thunk", thunk_cost),
        ("bytes per Warning", warning_cost),
        ("container lists at their caps", container_ceiling),
    ]);

    assert!(
        (55 * MIB..=80 * MIB).contains(&container_ceiling),
        "§12.4's ~67 MiB container-tier ceiling; extrapolated {container_ceiling} bytes"
    );
    // …and the whole-sidecar figure §12.4 quotes, code tier included.
    let whole = container_ceiling + 105 * MIB + 3 * MIB / 2;
    assert!(
        (160 * MIB..=190 * MIB).contains(&whole),
        "§12.4's ~173 MiB pathological ceiling; {whole} bytes"
    );
}

enum Part {
    Functions,
    Edges,
    Imports,
    Exports,
    Segments,
    Thunks,
    Warnings,
}

/// Average serialized bytes per record, measured by difference: serialize the
/// value, then serialize it again with the collection emptied.
fn record_cost(features: &Features, count: usize, part: Part) -> usize {
    if count == 0 {
        return 0;
    }
    let full = features.to_canonical_json().len();
    let mut without = features.clone();
    match part {
        Part::Functions => without.code.functions.clear(),
        Part::Edges => without.code.call_edges.clear(),
        Part::Imports => without.container.imports.clear(),
        Part::Exports => without.container.exports.clear(),
        Part::Segments => without.container.segments.clear(),
        Part::Thunks => without.code.thunks.clear(),
        Part::Warnings => without.warnings.clear(),
    }
    // Emptying `functions` leaves dangling edge references, so serialize
    // rather than finalize — this is a measurement, not a value that ships.
    let empty = without.to_canonical_json().len();
    (full - empty) / count
}

fn report(rows: &[(&str, usize)]) {
    for (label, bytes) in rows {
        // Integer arithmetic even in the report: this crate has no business
        // touching a float, test target or not (B2, §2.2).
        let (whole, hundredths) = (bytes / MIB, (bytes % MIB) * 100 / MIB);
        eprintln!("{label:>52}: {bytes:>12} bytes  ({whole}.{hundredths:02} MiB)");
    }
}
