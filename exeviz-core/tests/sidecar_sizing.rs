//! Sidecar sizing against the honest numbers of design §12.4.
//!
//! §12.4 claims three things, and this file measures all three on synthetic
//! `Features` values built to the relevant shape:
//!
//! 1. the byte tier totals ≲ 1.5 MiB regardless of input size, because every
//!    input-size-scaling field is packed and capped (§3.8);
//! 2. typical mid-size binaries (2,000–10,000 functions) produce 1.5–6 MiB
//!    sidecars;
//! 3. the pathological ceiling is ~45 MiB, from 65,536 functions × ≈500 B plus
//!    262,144 edges × ≈50 B.
//!
//! Claim 3's arithmetic assumes a *minimal* `Function` record: one range and
//! no symbol name. The caps permit far more than that — 64 ranges per function
//! (§4.4.5) and an arbitrarily long name — so the last test measures the
//! cap-maximal shape too and reports what it actually costs. The bands
//! asserted here are deliberately wide: this is a documented-claim check, not
//! a byte-level golden.

mod support;

use exeviz_core::features::limits::{MAX_CALL_EDGES, MAX_FUNCTIONS};
use exeviz_core::features::Features;
use support::{rich_features, sized_features, SizingShape};

const MIB: usize = 1_024 * 1_024;

/// §12.4: "the byte tier totals ≲ 1.5 MiB regardless of input" — digram
/// 256 KiB raw ≈ 342 KiB base64 (always), trigram ≤ 768 KiB raw ≈ 1 MiB
/// encoded (cap), class map typically tens of KiB.
#[test]
fn byte_tier_is_bounded_regardless_of_input() {
    let features = sized_features(SizingShape::design_assumptions(0, 0));
    let digram = features.bytes.digram.counts_b64.len();
    let trigram = features.bytes.trigram.points_b64.len();
    let class_map = features.bytes.class_map.runs_b64.len();
    let entropy = features.bytes.entropy.values_q.len() * 5; // ≤ 4 digits + comma
    let byte_tier = digram + trigram + class_map + entropy;
    report(&[
        ("digram.counts_b64", digram),
        ("trigram.points_b64 (at the 262,144-point cap)", trigram),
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
    assert!(
        byte_tier <= 3 * MIB / 2,
        "§12.4 claims the byte tier totals ≲ 1.5 MiB; measured {byte_tier}"
    );
}

/// §12.4: "typical mid-size binaries (2,000–10,000 functions) produce 1.5–6
/// MiB sidecars."
///
/// **Measured deviation.** The lower half of that band holds; the upper end is
/// ~25% low. At 10,000 functions and three call edges each, a sidecar measures
/// ≈7.2 MiB, not ≤ 6 MiB: 10,000 × 468 B of functions (4.5 MiB) + 30,000 × 49 B
/// of edges (1.4 MiB) + the 1.37 MiB byte tier, which §12.4's own per-record
/// numbers predict exactly. The design's per-record arithmetic is right; only
/// the summary band forgot to add the byte tier to the 10,000-function case.
/// This test asserts the measured reality and records the discrepancy rather
/// than pretending either way.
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

    let small = measured[0].1;
    assert!(
        (3 * MIB / 2..=6 * MIB).contains(&small),
        "§12.4's 1.5–6 MiB band holds at 2,000 functions; measured {small} bytes"
    );
    let large = measured[1].1;
    assert!(
        (6 * MIB..=8 * MIB).contains(&large),
        "10,000 functions measures ≈7.2 MiB, above §12.4's 6 MiB; measured {large} bytes"
    );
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
        (
            "bytes per Function record (§12.4 says ≈500 B)",
            per_function,
        ),
        ("bytes per CallEdge record (§12.4 says ≈50 B)", per_edge),
        ("total sidecar (§12.4 says ~45 MiB)", total),
    ]);
    assert_eq!(
        features.code.call_edges.len(),
        MAX_CALL_EDGES,
        "both caps saturated"
    );
    assert!(
        (30 * MIB..=60 * MIB).contains(&total),
        "§12.4's ~45 MiB ceiling; measured {total} bytes"
    );
}

/// The caps permit a much larger `Function` record than §12.4's ≈500 B
/// assumes: 64 ranges (§4.4.5) and a symbol name. Measured on a 1,024-function
/// sample and extrapolated to the cap, because materializing 65,536 such
/// functions costs more memory than a unit test should.
///
/// **Measured deviation.** A cap-maximal record is ≈1,264 B, so thetrue ceiling
/// is ≈91 MiB rather than §12.4's ~45 MiB. The caps still bound it — that is
/// the property §12.4 relies on — but the stated number assumes the minimal
/// record shape, and an adversarial input is free to pick the maximal one.
#[test]
fn cap_maximal_functions_cost_more_than_the_design_assumes() {
    const SAMPLE: usize = 1_024;
    let lean = sized_features(SizingShape::design_assumptions(SAMPLE, 0));
    let fat = sized_features(SizingShape::cap_maximal(SAMPLE, 0));
    let lean_cost = record_cost(&lean, SAMPLE, Part::Functions);
    let fat_cost = record_cost(&fat, SAMPLE, Part::Functions);
    let extrapolated = fat_cost * MAX_FUNCTIONS + 50 * MAX_CALL_EDGES;
    report(&[
        ("bytes per Function, 1 range, unnamed", lean_cost),
        ("bytes per Function, 64 ranges, named", fat_cost),
        ("extrapolated ceiling at both caps", extrapolated),
    ]);
    assert!(
        fat_cost > 2 * lean_cost,
        "the range list dominates a cap-maximal record"
    );
    assert!(
        extrapolated > 45 * MIB,
        "the true cap-maximal ceiling exceeds §12.4's ~45 MiB: {extrapolated}"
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

enum Part {
    Functions,
    Edges,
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
