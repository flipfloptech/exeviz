//! `finalize()` (design §3.9): normative sorts, post-sort index assignment,
//! cross-reference rewriting, aggregate recomputation, and the structural
//! invariants it refuses to violate (§11.8).

mod support;

use core::cmp::Ordering;

use exeviz_core::features::limits::{MAX_FUNCTION_RANGES, MAX_STRING_SAMPLE};
use exeviz_core::features::{
    ByteClass, CallEdge, CallTarget, ClassMap, ClassMapBuilder, ClassRun, Export, Features,
    FinalizeError, Function, Import, Section, Segment, StringKind, StringRef, TextureRun, Thunk,
    ThunkKind, Warning, WarningCode,
};
use support::{minimal_features, rich_draft, rich_features};

// ---------------------------------------------------------------------------
// 1. Sorting
// ---------------------------------------------------------------------------

/// Every collection comes out in the order §3.9's table names — checked
/// against the deliberately scrambled draft, not against something already
/// sorted.
#[test]
fn every_collection_is_sorted_by_its_documented_key() {
    let features = rich_features();

    // sections: (va asc, file_off asc, name asc bytewise)
    assert_eq!(
        features
            .container
            .sections
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        [".text", ".rodata", ".data"]
    );
    // segments: (va asc, file_off asc, raw_kind asc)
    assert_eq!(
        features
            .container
            .segments
            .iter()
            .map(|s| s.va)
            .collect::<Vec<_>>(),
        [0x1000, 0x3000]
    );
    // imports: (library asc bytewise, symbol asc bytewise)
    assert_eq!(
        features
            .container
            .imports
            .iter()
            .map(Import::qualified_name)
            .collect::<Vec<_>>(),
        ["libc.so.6!abort", "libc.so.6!puts", "libm.so.6!cos"]
    );
    // exports: (va asc, name asc bytewise)
    assert_eq!(
        features
            .container
            .exports
            .iter()
            .map(|e| e.name.as_str())
            .collect::<Vec<_>>(),
        ["exeviz_alt", "exeviz_entry"]
    );
    // functions: (entry_va asc)
    assert_eq!(
        features
            .code
            .functions
            .iter()
            .map(|f| f.entry_va)
            .collect::<Vec<_>>(),
        [0x1000, 0x1080, 0x1100]
    );
    // functions[i].ranges: (start VA asc)
    assert_eq!(
        features.code.functions[2].ranges,
        [(0x1100, 96), (0x1200, 32)]
    );
    // thunks: (va asc)
    assert_eq!(
        features
            .code
            .thunks
            .iter()
            .map(|t| t.va)
            .collect::<Vec<_>>(),
        [0x1030, 0x1040, 0x1050]
    );
    // strings.sample: (len desc, file_off asc)
    assert_eq!(
        features
            .container
            .strings
            .sample
            .iter()
            .map(|s| (s.len, s.file_off))
            .collect::<Vec<_>>(),
        [(59, 576), (12, 640), (12, 700)]
    );
    // warnings: (code rank asc, detail asc bytewise)
    assert_eq!(
        features
            .warnings
            .iter()
            .map(|w| (w.code, w.detail.as_str()))
            .collect::<Vec<_>>(),
        [
            (WarningCode::SectionClamped, ".bss"),
            (WarningCode::SectionClamped, ".data"),
            (WarningCode::NoSymbols, "no .symtab"),
            (WarningCode::DecodeErrors, "3 blocks ended early"),
        ]
    );
    // discovery.seeds_used: (enum rank asc), deduplicated
    assert_eq!(
        features.identity.discovery.seeds_used,
        [
            exeviz_core::features::SeedKind::Entry,
            exeviz_core::features::SeedKind::Symbol,
            exeviz_core::features::SeedKind::PltThunk,
            exeviz_core::features::SeedKind::EhFrame,
        ]
    );
    // call_edges: (from asc, target-kind rank asc, target index asc)
    assert_eq!(
        features.code.call_edges,
        [
            CallEdge {
                from: 0,
                to: CallTarget::Function(1),
                count: 1
            },
            CallEdge {
                from: 0,
                to: CallTarget::Function(2),
                count: 3
            },
            CallEdge {
                from: 1,
                to: CallTarget::Unknown,
                count: 4
            },
            CallEdge {
                from: 2,
                to: CallTarget::Import(1),
                count: 7
            },
            CallEdge {
                from: 2,
                to: CallTarget::Import(2),
                count: 1
            },
        ]
    );
    // texture.runs: (section asc)
    assert_eq!(
        features
            .code
            .texture
            .runs
            .iter()
            .map(|r| r.section)
            .collect::<Vec<_>>(),
        [0]
    );
}

/// The canonical form does not depend on the order a producer happened to
/// build its collections in — the point of a *total* sort (§10 mechanism 3).
#[test]
fn canonical_output_is_independent_of_producer_order() {
    let canonical = rich_features().to_canonical_json();
    for permutation in 0..4usize {
        let mut draft = rich_draft();
        permute(&mut draft, permutation);
        draft.finalize();
        assert_eq!(
            draft.to_canonical_json(),
            canonical,
            "permutation {permutation} changed the canonical form"
        );
    }
}

/// Comparators are total orders: antisymmetric, transitive, and `Equal` only
/// for elements that are equal. A comparator that can tie two distinct
/// elements would leave the sort algorithm to decide, which is exactly the
/// non-determinism §3.9 exists to remove.
#[test]
fn canonical_comparators_are_total_orders() {
    let features = rich_features();
    assert_total_order(&features.container.sections, Section::canonical_cmp);
    assert_total_order(&features.container.segments, Segment::canonical_cmp);
    assert_total_order(&features.container.imports, Import::canonical_cmp);
    assert_total_order(&features.container.exports, Export::canonical_cmp);
    assert_total_order(&features.container.strings.sample, StringRef::canonical_cmp);
    assert_total_order(&features.code.functions, Function::canonical_cmp);
    assert_total_order(&features.code.call_edges, CallEdge::canonical_cmp);
    assert_total_order(&features.code.thunks, Thunk::canonical_cmp);
    assert_total_order(&features.code.texture.runs, TextureRun::canonical_cmp);
    assert_total_order(&features.warnings, Warning::canonical_cmp);

    // Elements that tie on the design's stated key are still totally ordered,
    // because each comparator ends in a unique tie-break (§3.9 notes).
    let mut twins = vec![
        thunk(0x2000, 1, ThunkKind::Iat),
        thunk(0x2000, 0, ThunkKind::Plt),
        thunk(0x2000, 0, ThunkKind::Iat),
    ];
    assert_total_order(&twins, Thunk::canonical_cmp);
    twins.sort_by(Thunk::canonical_cmp);
    assert_eq!(
        twins.iter().map(|t| (t.import, t.kind)).collect::<Vec<_>>(),
        [
            (0, ThunkKind::Plt),
            (0, ThunkKind::Iat),
            (1, ThunkKind::Iat)
        ]
    );

    let strings = [
        string_ref(100, 8, StringKind::Ascii, "aaaaaaaa"),
        string_ref(100, 8, StringKind::Utf16Le, "aaaaaaaa"),
        string_ref(100, 8, StringKind::Ascii, "bbbbbbbb"),
    ];
    assert_total_order(&strings, StringRef::canonical_cmp);
}

// ---------------------------------------------------------------------------
// 2. Index assignment and cross-reference rewriting
// ---------------------------------------------------------------------------

/// §3.9 step 2: indices are assigned *after* sorting, and every
/// cross-reference is rewritten to the post-sort index. No pre-sort index
/// escapes.
#[test]
fn indices_are_assigned_after_sorting_and_references_follow() {
    let features = rich_features();

    for (position, section) in features.container.sections.iter().enumerate() {
        assert_eq!(section.index as usize, position);
    }
    for (position, segment) in features.container.segments.iter().enumerate() {
        assert_eq!(segment.index as usize, position);
    }
    for (position, import) in features.container.imports.iter().enumerate() {
        assert_eq!(import.index as usize, position);
    }
    for (position, function) in features.code.functions.iter().enumerate() {
        assert_eq!(function.index as usize, position);
    }

    // The texture run named provisional section 1 (`.text`), which sorts to 0.
    assert_eq!(features.code.texture.runs[0].section, 0);
    assert_eq!(features.container.sections[0].name, ".text");

    // Thunks named provisional imports 0/1/2 (puts/abort/cos), which sort to
    // 1/0/2 by (library, symbol).
    assert_eq!(
        features
            .code
            .thunks
            .iter()
            .map(|t| (t.va, t.import))
            .collect::<Vec<_>>(),
        [(0x1030, 1), (0x1040, 0), (0x1050, 2)]
    );
    assert_eq!(features.container.imports[1].symbol, "puts");

    // `_start` (provisional 1) sorts to 0 and calls `main` (provisional 0),
    // which sorts to 2.
    let start = &features.code.functions[0];
    assert_eq!(start.name.as_deref(), Some("_start"));
    assert!(features.code.call_edges.contains(&CallEdge {
        from: 0,
        to: CallTarget::Function(2),
        count: 3
    }));
    assert_eq!(features.code.functions[2].name.as_deref(), Some("main"));
}

/// §3.9 step 3: the aggregates that depend on final indices are recomputed —
/// the draft's deliberately wrong values do not survive.
#[test]
fn aggregates_are_recomputed_from_the_final_edge_list() {
    let features = rich_features();
    // Import::call_count is the sum of CallEdge::count over edges targeting
    // the import: abort 0, puts 7, cos 1.
    assert_eq!(
        features
            .container
            .imports
            .iter()
            .map(|i| (i.symbol.as_str(), i.call_count))
            .collect::<Vec<_>>(),
        [("abort", 0), ("puts", 7), ("cos", 1)]
    );
    // callees_out / callers_in count distinct edges (graph degree).
    assert_eq!(
        features
            .code
            .functions
            .iter()
            .map(|f| (f.callees_out, f.callers_in))
            .collect::<Vec<_>>(),
        [(2, 0), (1, 1), (2, 1)]
    );
    // Nothing kept the draft's placeholder value.
    assert!(features
        .code
        .functions
        .iter()
        .all(|f| f.callees_out != 999 && f.callers_in != 999));
    assert!(features
        .container
        .imports
        .iter()
        .all(|i| i.call_count != 999));
}

/// A cross-reference naming an element that does not exist is a producer bug,
/// reported rather than silently clamped.
#[test]
fn dangling_cross_references_are_rejected() {
    let mut draft = rich_draft();
    draft.code.call_edges.push(CallEdge {
        from: 42,
        to: CallTarget::Unknown,
        count: 1,
    });
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::DanglingReference {
            reference: "code.call_edges[].from",
            index: 42
        })
    );

    let mut draft = rich_draft();
    draft.code.thunks.push(Thunk {
        va: 0x9999,
        import: 7,
        kind: ThunkKind::Iat,
    });
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::DanglingReference {
            reference: "code.thunks[].import",
            index: 7
        })
    );
}

/// Two elements sharing a provisional index would make the rewrite ambiguous.
#[test]
fn duplicate_provisional_indices_are_rejected() {
    let mut draft = rich_draft();
    draft.container.imports[2].index = 0;
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::DuplicateProvisionalIndex {
            collection: "container.imports",
            index: 0
        })
    );
}

// ---------------------------------------------------------------------------
// 3. Structural invariants
// ---------------------------------------------------------------------------

/// The gap-free class-map invariant of §3.4: Σ run lengths == `file_size`.
#[test]
fn class_map_must_cover_the_file_exactly() {
    let mut draft = rich_draft();
    let mut short = ClassMapBuilder::new();
    short.push(ByteClass::Data, draft.input.file_size - 1);
    draft.bytes.class_map = short.finish();
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::ClassMapCoverage {
            covered: 1_023,
            file_size: 1_024
        })
    );

    let mut draft = rich_draft();
    let mut long = ClassMapBuilder::new();
    long.push(ByteClass::Data, draft.input.file_size + 16);
    draft.bytes.class_map = long.finish();
    assert!(matches!(
        draft.try_finalize(),
        Err(FinalizeError::ClassMapCoverage { .. })
    ));
}

/// Maximality (§3.4): adjacent records may not share a class, except across a
/// `u32::MAX` split.
#[test]
fn class_map_runs_must_be_maximal() {
    let mut draft = rich_draft();
    draft.bytes.class_map = ClassMap::from_runs(&[
        ClassRun {
            len: 512,
            class: ByteClass::Data,
        },
        ClassRun {
            len: 512,
            class: ByteClass::Data,
        },
    ]);
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::ClassMapNotMaximal { record: 1 })
    );

    // Zero-length records are never canonical either.
    let mut draft = rich_draft();
    draft.bytes.class_map = ClassMap::from_runs(&[
        ClassRun {
            len: 0,
            class: ByteClass::Header,
        },
        ClassRun {
            len: 1_024,
            class: ByteClass::Data,
        },
    ]);
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::ClassMapZeroRun { record: 0 })
    );

    // The one permitted same-class adjacency: a run longer than u32::MAX.
    let mut draft = rich_draft();
    let file_size = u64::from(u32::MAX) + 4_096;
    draft.input.file_size = file_size;
    let mut builder = ClassMapBuilder::new();
    builder.push(ByteClass::ZeroRun, file_size);
    draft.bytes.class_map = builder.finish();
    draft.bytes.entropy.values_q = vec![0; 4_096];
    draft.bytes.entropy.window = 1_048_576;
    draft
        .try_finalize()
        .expect("a u32::MAX split is canonical (§3.4)");
}

/// Function ranges must arrive coalesced: sorted, disjoint, and non-adjacent
/// (§3.9, §4.4.5). `finalize()` sorts them; it does not merge them, because
/// merging is the producer's cap policy.
#[test]
fn function_ranges_must_be_coalesced() {
    let mut draft = rich_draft();
    draft.code.functions[0].ranges = vec![(0x1200, 32), (0x1100, 96)];
    let mut sorted = draft.clone();
    sorted.finalize();
    assert_eq!(
        sorted.code.functions[2].ranges,
        [(0x1100, 96), (0x1200, 32)]
    );

    // Overlapping ranges are not coalesced.
    let mut draft = rich_draft();
    draft.code.functions[0].ranges = vec![(0x1100, 96), (0x1140, 32)];
    draft.code.functions[0].claimed_len = 96;
    assert!(matches!(
        draft.try_finalize(),
        Err(FinalizeError::RangesNotCoalesced {
            function: 2,
            position: 1
        })
    ));

    // Neither are merely adjacent ones: [0x1100,0x1160) then [0x1160,…).
    let mut draft = rich_draft();
    draft.code.functions[0].ranges = vec![(0x1100, 96), (0x1160, 32)];
    assert!(matches!(
        draft.try_finalize(),
        Err(FinalizeError::RangesNotCoalesced { .. })
    ));

    // A zero-length range is meaningless.
    let mut draft = rich_draft();
    draft.code.functions[0].ranges = vec![(0x1100, 0)];
    draft.code.functions[0].claimed_len = 0;
    assert!(matches!(
        draft.try_finalize(),
        Err(FinalizeError::RangeInvalid { .. })
    ));

    // claimed_len may be smaller than Σ range lengths (a capped range spans a
    // gap) but never larger.
    let mut draft = rich_draft();
    draft.code.functions[1].claimed_len = 129;
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::ClaimedLenExceedsRanges {
            function: 0,
            claimed: 129,
            ranges_total: 128
        })
    );
}

/// Caps are structural: the producer applies the selection rule, `finalize()`
/// refuses to emit a value that broke it (§10 mechanism 10).
#[test]
fn caps_are_enforced() {
    let mut draft = rich_draft();
    draft.code.functions[1].ranges = (0..=MAX_FUNCTION_RANGES as u64)
        .map(|index| (0x1000 + index * 8, 4))
        .collect();
    draft.code.functions[1].claimed_len = 4;
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::CapExceeded {
            collection: "code.functions[].ranges",
            len: MAX_FUNCTION_RANGES + 1,
            cap: MAX_FUNCTION_RANGES
        })
    );

    let mut draft = rich_draft();
    let sample = &mut draft.container.strings.sample;
    while sample.len() <= MAX_STRING_SAMPLE {
        let next = sample.len() as u64;
        sample.push(string_ref(next * 8, 7, StringKind::Ascii, "padpadp"));
    }
    assert!(matches!(
        draft.try_finalize(),
        Err(FinalizeError::CapExceeded {
            collection: "container.strings.sample",
            ..
        })
    ));
}

/// Hash fields are lower-case hex of a fixed width; `exeviz diff` and the PNG
/// `tEXt` chunks compare them bytewise (§8.2, §7.4.4).
#[test]
fn hash_fields_must_be_canonical_lower_case_hex() {
    let mut draft = rich_draft();
    draft.identity.fingerprint = draft.identity.fingerprint.to_uppercase();
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::MalformedHex {
            field: "identity.fingerprint",
            expected_len: 64
        })
    );

    let mut draft = rich_draft();
    draft.code.functions[0].norm_hash = "abc".to_owned();
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::MalformedHex {
            field: "code.functions[].norm_hash",
            expected_len: 32
        })
    );

    let mut draft = rich_draft();
    draft.input.file_blake3 = "z".repeat(64);
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::MalformedHex {
            field: "input.file_blake3",
            expected_len: 64
        })
    );
}

/// Quantized entropy cannot exceed 8 bits × 512 (§3.4), and the texture span
/// width is fixed at 256 (§3.5).
#[test]
fn quantization_bounds_are_enforced() {
    let mut draft = rich_draft();
    draft.bytes.entropy.values_q[1] = 4_097;
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::EntropyOutOfRange {
            field: "bytes.entropy.values_q",
            value: 4_097
        })
    );

    let mut draft = rich_draft();
    draft.container.sections[0].entropy_q = 5_000;
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::EntropyOutOfRange {
            field: "container.sections[].entropy_q",
            value: 5_000
        })
    );

    let mut draft = rich_draft();
    draft.code.texture.span_bytes = 128;
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::TextureSpanBytes { found: 128 })
    );
}

/// A packed field whose payload disagrees with its declared length is a decode
/// error, surfaced through `finalize()` rather than at draw time.
#[test]
fn packed_field_shapes_are_checked() {
    let mut draft = rich_draft();
    draft.code.texture.runs[0].count = 9;
    assert!(matches!(draft.try_finalize(), Err(FinalizeError::Codec(_))));

    let mut draft = rich_draft();
    draft.bytes.digram.counts_b64 = exeviz_core::features::codec::encode_u32_le(&[1, 2, 3, 4]);
    assert!(matches!(draft.try_finalize(), Err(FinalizeError::Codec(_))));
}

/// `verify()` is also a checker for values that did not come from this
/// process: a canonical sidecar passes, a hand-edited one does not.
#[test]
fn verify_rejects_a_de_canonicalized_value() {
    let mut features = rich_features();
    features.verify().expect("the canonical value verifies");

    features.container.sections.swap(0, 1);
    assert!(matches!(
        features.verify(),
        Err(FinalizeError::NotSorted {
            collection: "container.sections",
            ..
        })
    ));

    let mut features = rich_features();
    features.code.functions[1].index = 7;
    assert_eq!(
        features.verify(),
        Err(FinalizeError::IndexNotPosition {
            collection: "code.functions",
            position: 1,
            index: 7
        })
    );
}

/// The minimal sample is a complete, verifiable `Features` too: empty
/// collections are a supported shape, not a degenerate one.
#[test]
fn the_empty_shape_finalizes_and_verifies() {
    let features = minimal_features();
    features.verify().expect("the empty shape verifies");
    assert!(features.code.functions.is_empty());
    assert_eq!(features.code.texture.span_bytes, 256);
    assert_eq!(
        features.bytes.class_map.covered_len().unwrap(),
        features.input.file_size
    );
}

/// §9.6: an invariant violation panics with a bug-report message, which the
/// CLI turns into exit code 4.
#[test]
#[should_panic(expected = "internal invariant violation in finalize()")]
fn finalize_panics_on_violation() {
    let mut draft = rich_draft();
    draft.input.file_size += 1;
    draft.finalize();
}

/// §3.9: `finalize()` runs exactly once, debug-asserted.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "finalize() runs exactly once")]
fn finalize_runs_exactly_once() {
    let mut features = rich_features();
    features.finalize();
}

// ---------------------------------------------------------------------------
// helpers
// ---------------------------------------------------------------------------

fn permute(features: &mut Features, permutation: usize) {
    match permutation {
        0 => {
            features.container.sections.reverse();
            features.container.imports.reverse();
            features.code.functions.reverse();
            features.code.call_edges.reverse();
        }
        1 => {
            features.container.sections.rotate_left(1);
            features.container.segments.reverse();
            features.code.thunks.rotate_left(2);
            features.warnings.reverse();
        }
        2 => {
            features.container.exports.reverse();
            features.container.strings.sample.rotate_left(1);
            features.identity.discovery.seeds_used.reverse();
            features.code.functions.rotate_left(2);
        }
        _ => {
            features
                .container
                .sections
                .sort_by_key(|section| core::cmp::Reverse(section.index));
            features
                .container
                .imports
                .sort_by(|a, b| b.symbol.cmp(&a.symbol));
            features.code.call_edges.rotate_left(3);
            features.code.functions[0].ranges.reverse();
        }
    }
}

fn assert_total_order<T: PartialEq + core::fmt::Debug>(
    items: &[T],
    compare: impl Fn(&T, &T) -> Ordering,
) {
    for left in items {
        assert_eq!(compare(left, left), Ordering::Equal, "reflexivity");
        for right in items {
            let forward = compare(left, right);
            assert_eq!(forward, compare(right, left).reverse(), "antisymmetry");
            if forward == Ordering::Equal {
                assert_eq!(
                    left, right,
                    "distinct elements must not compare Equal (§3.9)"
                );
            }
            for third in items {
                if compare(left, right) != Ordering::Greater
                    && compare(right, third) != Ordering::Greater
                {
                    assert_ne!(compare(left, third), Ordering::Greater, "transitivity");
                }
            }
        }
    }
}

fn thunk(va: u64, import: u32, kind: ThunkKind) -> Thunk {
    Thunk { va, import, kind }
}

fn string_ref(file_off: u64, len: u32, kind: StringKind, text: &str) -> StringRef {
    StringRef {
        file_off,
        len,
        kind,
        text: text.to_owned(),
    }
}
