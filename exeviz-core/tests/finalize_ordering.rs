//! `finalize()` (design §3.9): normative sorts, post-sort index assignment,
//! cross-reference rewriting, aggregate recomputation, and the structural
//! invariants it refuses to violate (§11.8).

mod support;

use core::cmp::Ordering;

use exeviz_core::features::limits::{
    MAX_EXPORTS, MAX_FUNCTION_RANGES, MAX_IMPORTS, MAX_SEGMENTS, MAX_STRING_SAMPLE, MAX_THUNKS,
    MAX_WARNINGS, SYMBOL_NAME_MAX_BYTES,
};
use exeviz_core::features::truncate_middle;
use exeviz_core::features::{
    ByteClass, CallEdge, CallTarget, ClassMap, ClassMapBuilder, ClassRun, CodecError, EntropyCurve,
    Export, Features, FinalizeError, Function, Import, Section, SectionKind, Segment, SegmentKind,
    StringKind, StringRef, TextureRun, Thunk, ThunkKind, TrigramCloud, ValueCurve, Warning,
    WarningCode,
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

    // Every tie-break is a *value*, so `Equal` means "identical apart from
    // `index`" — which is exactly what makes a tie unable to change the
    // serialization, and what the canonical form being a function of the
    // content depends on.
    let mut left = features.container.sections[0].clone();
    let mut right = left.clone();
    right.index = 7;
    assert_eq!(left.canonical_cmp(&right), Ordering::Equal);
    left.index = right.index;
    assert_eq!(left, right);
    // A difference in any value field breaks the tie, including the ones past
    // the design's stated (va, file_off, name).
    for mutate in [
        (|s: &mut Section| s.perms ^= exeviz_core::features::PERM_W) as fn(&mut Section),
        |s: &mut Section| s.vsize += 1,
        |s: &mut Section| s.entropy_q += 1,
        |s: &mut Section| s.class_tally[3] += 1,
    ] {
        let mut mutated = right.clone();
        mutate(&mut mutated);
        assert_ne!(right.canonical_cmp(&mutated), Ordering::Equal);
    }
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
    // The rest of the value moves with `file_size`, because the entropy
    // curve's geometry and every section's `entropy_q` are derived from it
    // (§3.4, §3.3) and `verify()` checks both.
    let mut draft = rich_draft();
    let file_size = u64::from(u32::MAX) + 4_096;
    draft.input.file_size = file_size;
    let mut builder = ClassMapBuilder::new();
    builder.push(ByteClass::ZeroRun, file_size);
    draft.bytes.class_map = builder.finish();
    draft.bytes.entropy = EntropyCurve {
        window: EntropyCurve::window_size_for(file_size),
        values_q: vec![0; EntropyCurve::window_count_for(file_size) as usize],
    };
    draft.bytes.trigram = TrigramCloud::from_points(
        TrigramCloud::stride_for(file_size),
        &vec![[0, 0, 0]; TrigramCloud::point_count_for(file_size) as usize],
    );
    // Past 4 GiB the value curve is the *coarser* of the two curves (§3.4.1):
    // `W_v` is 131,072 here against the entropy curve's clamped 65,536.
    draft.bytes.value_curve = ValueCurve::from_pairs(
        ValueCurve::window_size_for(file_size),
        &vec![(0, 0); ValueCurve::window_count_for(file_size) as usize],
    );
    assert!(draft.bytes.value_curve.window > draft.bytes.entropy.window);
    for section in &mut draft.container.sections {
        section.entropy_q = 0;
    }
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

/// §3.3 caps every name the schema carries at 256 bytes, and `finalize()`
/// applies the cap itself with the one shared truncation — a producer that
/// hands over a 40 KiB mangled symbol gets a correct sidecar, not an exit-4
/// panic. `verify()` still enforces the cap, because a sidecar can arrive from
/// anywhere.
#[test]
fn names_are_capped_by_finalize_and_enforced_by_verify() {
    /// Where a name lands, and what `verify()` calls that field.
    type NameCase = (&'static str, fn(&mut Features, String));

    let long = "_ZN6exeviz".repeat(64); // 640 bytes
    let capped = truncate_middle(&long, SYMBOL_NAME_MAX_BYTES).into_owned();
    assert_eq!(capped.len(), SYMBOL_NAME_MAX_BYTES);

    // Every name §3.3 caps, all seven of them: two of these paths (an
    // over-cap `library` and an over-cap warning `detail`) are reached in
    // normal operation, because PR 2's parsing budget is 4,096 bytes and §4.1
    // quotes section names into `SectionClamped` details.
    let cases: [NameCase; 7] = [
        ("code.functions[].name", |f, name| {
            f.code.functions[0].name = Some(name);
        }),
        ("container.sections[].name", |f, name| {
            f.container.sections[0].name = name;
        }),
        ("container.imports[].symbol", |f, name| {
            f.container.imports[0].symbol = name;
        }),
        ("container.imports[].library", |f, name| {
            f.container.imports[0].library = name;
        }),
        ("container.exports[].name", |f, name| {
            f.container.exports[0].name = name;
        }),
        ("input.filename", |f, name| f.input.filename = name),
        ("warnings[].detail", |f, name| f.warnings[0].detail = name),
    ];

    for (field, apply) in cases {
        let mut draft = rich_draft();
        apply(&mut draft, long.clone());
        draft
            .try_finalize()
            .unwrap_or_else(|error| panic!("{field}: an over-long name must not fail: {error}"));

        // The capped form is what the sidecar carries, and the original is
        // nowhere in it.
        let json = draft.to_canonical_json();
        assert!(
            json.contains(&capped),
            "{field}: finalize() applies the cap"
        );
        assert!(!json.contains(&long), "{field}: the uncapped name escaped");
        draft.verify().expect("the canonicalized value verifies");

        // A sidecar that arrived with the cap already broken is still rejected:
        // the check is a post-condition, not dead code.
        let mut hand_edited = rich_features();
        apply(&mut hand_edited, long.clone());
        assert_eq!(
            hand_edited.verify(),
            Err(FinalizeError::NameTooLong {
                field,
                len: 640,
                cap: SYMBOL_NAME_MAX_BYTES
            })
        );
    }

    // `StringRef::text` keeps its own, tighter cap and its own producer rule
    // (§4.7 truncates it while escaping), so finalize() leaves it alone and
    // verify() rejects an over-long one.
    let mut draft = rich_draft();
    draft.container.strings.sample[0].text = "x".repeat(65);
    assert!(matches!(
        draft.try_finalize(),
        Err(FinalizeError::NameTooLong {
            field: "container.strings.sample[].text",
            cap: 64,
            ..
        })
    ));
}

/// Truncation is collision-resistant but not injective, and a malformed import
/// table can list one symbol twice. Either way two records can carry the same
/// `(library, symbol)` — indistinguishable in the sidecar, and therefore one
/// import. §9.1 says degrade, warn and continue, so they are merged and a
/// `WarningCode::ImportsMerged` records it, rather than exit 4 blaming the
/// user's binary for a truncation this tool performed.
///
/// Both edge shapes are covered, because they take different paths: two
/// callers reaching the merged pair stay two edges, while **one** caller
/// reaching both — the likely case, since two instantiations of a template are
/// usually called from the same function — becomes one edge whose count is the
/// sum (§4.5.3).
#[test]
fn indistinguishable_imports_are_merged_not_rejected() {
    let mut draft = rich_draft();
    // A second record for libc!puts (provisional index 0) …
    draft.container.imports.push(Import {
        index: 9,
        library: "libc.so.6".to_owned(),
        symbol: "puts".to_owned(),
        call_count: 0,
    });
    // … reached from the *same* caller as the original edge (main, provisional
    // 0, already calls Import(0) with count 7) …
    draft.code.call_edges.push(CallEdge {
        from: 0,
        to: CallTarget::Import(9),
        count: 5,
    });
    // … and from a different one.
    draft.code.call_edges.push(CallEdge {
        from: 1,
        to: CallTarget::Import(9),
        count: 2,
    });
    draft.code.thunks.push(Thunk {
        va: 0x1060,
        import: 9,
        kind: ThunkKind::Plt,
    });
    draft
        .try_finalize()
        .expect("a duplicate import degrades, it does not fail");

    // One record survives, and it is the one every call site points at.
    let puts: Vec<&Import> = draft
        .container
        .imports
        .iter()
        .filter(|import| import.symbol == "puts")
        .collect();
    assert_eq!(
        puts.len(),
        1,
        "the indistinguishable pair became one import"
    );
    let puts_index = puts[0].index;
    // call_count is recomputed from the edges, so the survivor carries every
    // call site: 7 + 5 from `main`, 2 from `_start`.
    assert_eq!(puts[0].call_count, 14);

    // The same-caller pair became one edge with the summed count; the
    // different-caller edge stayed its own record.
    let to_puts: Vec<&CallEdge> = draft
        .code
        .call_edges
        .iter()
        .filter(|edge| edge.to == CallTarget::Import(puts_index))
        .collect();
    assert_eq!(
        to_puts.len(),
        2,
        "one edge per caller, not per pre-merge import"
    );
    let main_index = draft.code.functions[2].index;
    let start_index = draft.code.functions[0].index;
    assert_eq!(
        to_puts
            .iter()
            .map(|edge| (edge.from, edge.count))
            .collect::<Vec<_>>(),
        [(start_index, 2), (main_index, 12)]
    );
    // …and the coalescing is visible in the degrees: `main` has two callees
    // (puts and cos), not the three a double-count would give.
    assert_eq!(draft.code.functions[2].callees_out, 2);

    assert!(draft
        .code
        .thunks
        .iter()
        .filter(|thunk| thunk.va == 0x1030 || thunk.va == 0x1060)
        .all(|thunk| thunk.import == puts_index));

    // The degradation is data, not silence (§3.7).
    let merged: Vec<&Warning> = draft
        .warnings
        .iter()
        .filter(|warning| warning.code == WarningCode::ImportsMerged)
        .collect();
    assert_eq!(merged.len(), 1);
    assert_eq!(
        merged[0].detail,
        "1 duplicate (library, symbol) import record merged"
    );
    draft.verify().expect("the merged value is canonical");
}

/// A three-way merge, with every edge shape at once: the survivor absorbs all
/// of them and the value stays canonical.
#[test]
fn a_three_way_import_merge_coalesces_every_edge() {
    let mut draft = rich_draft();
    for index in [9u32, 10] {
        draft.container.imports.push(Import {
            index,
            library: "libc.so.6".to_owned(),
            symbol: "puts".to_owned(),
            call_count: 0,
        });
        draft.code.call_edges.push(CallEdge {
            from: 0,
            to: CallTarget::Import(index),
            count: 3,
        });
    }
    draft
        .try_finalize()
        .expect("a three-way merge degrades too");

    let puts = draft
        .container
        .imports
        .iter()
        .find(|import| import.symbol == "puts")
        .expect("the survivor");
    assert_eq!(puts.call_count, 13, "7 + 3 + 3");
    assert_eq!(
        draft
            .code
            .call_edges
            .iter()
            .filter(|edge| edge.to == CallTarget::Import(puts.index))
            .count(),
        1
    );
    assert_eq!(
        draft
            .warnings
            .iter()
            .find(|warning| warning.code == WarningCode::ImportsMerged)
            .map(|warning| warning.detail.as_str()),
        Some("2 duplicate (library, symbol) import records merged")
    );
    draft.verify().expect("the merged value is canonical");
}

/// The case the merge exists for, end to end: two distinct imported symbols
/// over the cap that share a head and a tail. The digest in the truncation
/// keeps them apart, so nothing is merged and no identity is blurred — and had
/// they collided, the previous test's path would have caught them.
#[test]
fn long_similar_import_symbols_survive_truncation_distinctly() {
    let head = "_ZN4core3fmt".repeat(20);
    let tail = "17h9f1c2d3e4b5a6978E";
    let mut draft = rich_draft();
    draft.container.imports[0].symbol = format!("{head}LEFT{tail}");
    draft.container.imports[1].symbol = format!("{head}RIGHT{tail}");
    draft
        .try_finalize()
        .expect("two long symbols are two imports");

    assert_eq!(draft.container.imports.len(), 3);
    let capped: Vec<&String> = draft
        .container
        .imports
        .iter()
        .map(|import| &import.symbol)
        .collect();
    assert_eq!(capped[0].len(), SYMBOL_NAME_MAX_BYTES);
    assert_eq!(capped[1].len(), SYMBOL_NAME_MAX_BYTES);
    assert_ne!(capped[0], capped[1], "the digest separates them");
    assert!(!draft
        .warnings
        .iter()
        .any(|warning| warning.code == WarningCode::ImportsMerged));
}

/// Names are sort keys, so `finalize()` caps them at step 0 — *before* the
/// sorts. Truncation genuinely reorders: once two names share a head, the
/// digest decides their order, and it need not agree with the raw one. This
/// pins the placement rather than the comment: with the cap applied after the
/// sorts, the finalized collection comes out in raw order and fails here.
#[test]
fn names_are_capped_before_the_sorts_because_truncation_reorders() {
    let head = "_ZN9framework7library".repeat(14); // 294 bytes, over the cap
    let tail = "17hcafef00dbaadf00dE";

    // Find a pair whose raw and truncated orders disagree. The search is
    // deterministic, and it doubles as the evidence that truncation reorders
    // at all — if a future truncation rule were order-preserving, this fails
    // loudly rather than leaving the step-0 placement untested.
    let flipped = (0..64u32)
        .map(|index| {
            (
                format!("{head}AAA{index}{tail}"),
                format!("{head}BBB{index}{tail}"),
            )
        })
        .find(|(low, high)| {
            let low_capped = truncate_middle(low, SYMBOL_NAME_MAX_BYTES).into_owned();
            let high_capped = truncate_middle(high, SYMBOL_NAME_MAX_BYTES).into_owned();
            low < high && low_capped > high_capped
        });
    let (raw_low, raw_high) = flipped.expect("truncation reorders some pair of names");

    let mut draft = rich_draft();
    draft.container.imports[0].symbol = raw_low.clone();
    draft.container.imports[1].symbol = raw_high.clone();
    draft.container.imports[0].library = "libz.so.1".to_owned();
    draft.container.imports[1].library = "libz.so.1".to_owned();
    draft
        .try_finalize()
        .expect("two long symbols are two imports");

    let capped_low = truncate_middle(&raw_low, SYMBOL_NAME_MAX_BYTES).into_owned();
    let capped_high = truncate_middle(&raw_high, SYMBOL_NAME_MAX_BYTES).into_owned();
    let symbols: Vec<&str> = draft
        .container
        .imports
        .iter()
        .filter(|import| import.library == "libz.so.1")
        .map(|import| import.symbol.as_str())
        .collect();
    assert_eq!(
        symbols,
        [capped_high.as_str(), capped_low.as_str()],
        "the collection is ordered by the names it stores, not the ones it was given"
    );
}

/// §5.4 hashes the **canonical** import strings, and §4 runs the fingerprint
/// stage *before* `finalize()` canonicalizes anything. That is only coherent
/// because `Container::canonical_import_strings` gives the same bytes on both
/// sides of `finalize()` — this test is that guarantee, and PR 8 is entitled to
/// rely on it.
#[test]
fn canonical_import_strings_do_not_depend_on_the_pipeline_stage() {
    let long = "_ZN4core3fmt".repeat(40); // 480 bytes, over the cap

    // Both halves, because this is the third function to acquire an untested
    // library half: `finalize()` had one (Issue 21), `qualified_name` had one
    // (Issue 21), and `canonical_import_pairs` inherited it (Issue 32). An
    // uncapped half here means a different identity input before and after
    // `finalize()` for any binary with a long library name.
    for over_cap_half in ["symbol", "library"] {
        let mut draft = rich_draft();
        for (offset, import) in draft.container.imports.iter_mut().take(2).enumerate() {
            let name = format!("{long}{offset}");
            match over_cap_half {
                "symbol" => import.symbol = name,
                _ => import.library = name,
            }
        }
        let before = draft.container.canonical_import_strings();
        let blob_before = draft.container.canonical_import_blob();
        draft
            .try_finalize()
            .expect("over-cap names are capped, not rejected");
        assert_eq!(
            before,
            draft.container.canonical_import_strings(),
            "{over_cap_half}: identity input moved across finalize()"
        );
        assert_eq!(
            blob_before,
            draft.container.canonical_import_blob(),
            "{over_cap_half}: hashed bytes moved across finalize()"
        );
        assert!(
            before.iter().all(|name| !name.contains(&long)),
            "{over_cap_half}: the uncapped name reached the identity input"
        );
    }

    let mut draft = rich_draft();
    draft.container.imports[0].symbol = format!("{long}A");
    draft.container.imports[1].symbol = format!("{long}B");
    // A duplicate that only the cap makes indistinguishable would collapse in
    // `finalize()`; an exact duplicate does the same thing and is easier to
    // write down.
    draft.container.imports.push(Import {
        index: 9,
        library: draft.container.imports[0].library.clone(),
        symbol: draft.container.imports[0].symbol.clone(),
        call_count: 0,
    });

    // What the fingerprint stage would hash, before anything is canonicalized.
    let before = draft.container.canonical_import_strings();
    let blob_before = draft.container.canonical_import_blob();
    draft.try_finalize().expect("the duplicate merges");
    let after = draft.container.canonical_import_strings();

    assert_eq!(
        before, after,
        "identity input must not move across finalize()"
    );
    assert_eq!(
        draft.container.canonical_import_blob(),
        blob_before,
        "the hashed bytes must not move across finalize() either"
    );
    // And it really is the list the sidecar carries: same strings, same order.
    let stored: Vec<String> = draft
        .container
        .imports
        .iter()
        .map(Import::qualified_name)
        .collect();
    let mut sorted_stored = stored.clone();
    sorted_stored.sort();
    assert_eq!(after, sorted_stored);
    assert_eq!(after.len(), 3, "the duplicate collapsed on both sides");
    assert!(
        after.iter().all(|name| !name.contains(&long)),
        "identity hashes capped names, never raw ones"
    );

    // The count cap is part of the same pipeline, and the helper has to know
    // it: an import list past `MAX_IMPORTS` is truncated by `finalize()`, so a
    // cap-unaware helper would hash a list the sidecar does not carry — with
    // no error, and no way to tell after the fact.
    let mut draft = rich_draft();
    for index in 0..=MAX_IMPORTS {
        draft.container.imports.push(Import {
            index: 1_000 + index as u32,
            library: "zzz.so.1".to_owned(),
            symbol: format!("sym{index:06}"),
            call_count: 0,
        });
    }
    let before = draft.container.canonical_import_strings();
    let blob_before = draft.container.canonical_import_blob();
    assert_eq!(
        before.len(),
        MAX_IMPORTS,
        "the helper applies the cap itself"
    );
    draft.try_finalize().expect("the over-cap list degrades");
    assert_eq!(draft.container.imports.len(), MAX_IMPORTS);
    assert_eq!(
        before,
        draft.container.canonical_import_strings(),
        "identity input must not move across the count cap either"
    );
    assert_eq!(blob_before, draft.container.canonical_import_blob());
}

/// §10 mechanism 10 promises every unbounded dimension a cap, and the three
/// container lists scale with the input's own tables: without a cap the sidecar
/// is O(input), not O(1) (§3.3, §12.4). `finalize()` applies them in canonical
/// order — the safety net under the producers' selection, same shape as the
/// name cap — and records each with its own warning code.
#[test]
fn container_collections_are_capped_in_canonical_order() {
    // Exports: no cross-references, so the tail simply goes.
    let mut draft = rich_draft();
    let existing = draft.container.exports.len();
    for index in 0..=MAX_EXPORTS {
        draft.container.exports.push(Export {
            name: format!("zz_export_{index:06}"),
            va: 0x4000 + index as u64,
        });
    }
    draft
        .try_finalize()
        .expect("an over-long export table degrades");
    assert_eq!(draft.container.exports.len(), MAX_EXPORTS);
    assert_eq!(
        warning_detail(&draft, WarningCode::ExportCountCapReached),
        Some(format!(
            "{} exports past the cap of {MAX_EXPORTS} dropped",
            existing + 1
        ))
    );
    draft.verify().expect("the capped value is canonical");

    // Segments: `e_phnum`'s `u16` is not a bound — ELF's `PN_XNUM` escape puts
    // the count in a `u32`, and the pinned reader follows it — so the tail is
    // truncated rather than turned into an exit-4 panic.
    let mut draft = rich_draft();
    let existing = draft.container.segments.len();
    for index in 0..=MAX_SEGMENTS {
        draft.container.segments.push(Segment {
            index: 1_000 + index as u32,
            kind: SegmentKind::Note,
            raw_kind: 4,
            va: 0x100_0000 + index as u64,
            vsize: 16,
            file_off: 0,
            file_size: 0,
            perms: exeviz_core::features::PERM_R,
        });
    }
    draft
        .try_finalize()
        .expect("a crafted PN_XNUM program-header table degrades, it does not panic");
    assert_eq!(draft.container.segments.len(), MAX_SEGMENTS);
    assert_eq!(
        warning_detail(&draft, WarningCode::SegmentCountCapReached),
        Some(format!(
            "{} segments past the cap of {MAX_SEGMENTS} dropped",
            existing + 1
        ))
    );
    draft.verify().expect("the capped value is canonical");

    // Thunks: same shape, and they keep pointing at live imports.
    let mut draft = rich_draft();
    for index in 0..=MAX_THUNKS {
        draft.code.thunks.push(Thunk {
            va: 0x10_0000 + index as u64,
            import: 1,
            kind: ThunkKind::Iat,
        });
    }
    draft
        .try_finalize()
        .expect("an over-long thunk list degrades");
    assert_eq!(draft.code.thunks.len(), MAX_THUNKS);
    assert!(warning_detail(&draft, WarningCode::ThunkCountCapReached)
        .is_some_and(|detail| detail.contains("past the cap")));
    draft.verify().expect("the capped value is canonical");

    // Warnings cap themselves, marker included — the bound holds counting the
    // record that announces it.
    let mut draft = rich_draft();
    for index in 0..MAX_WARNINGS {
        draft.warnings.push(Warning::new(
            WarningCode::NoSymbols,
            format!("filler {index:06}"),
        ));
    }
    draft
        .try_finalize()
        .expect("an over-long warning list degrades");
    assert_eq!(draft.warnings.len(), MAX_WARNINGS);
    assert!(warning_detail(&draft, WarningCode::WarningCountCapReached)
        .is_some_and(|detail| detail.contains("past the cap")));
    draft.verify().expect("the capped value is canonical");
}

/// `finalize()` guarantees the four list caps, which makes `verify()`'s checks
/// unreachable from anything the other tests build — but `verify()` is public
/// so that a sidecar which arrived from somewhere else can be checked before it
/// is trusted (§8.2's `render --features`), and a hostile ten-million-import
/// sidecar is exactly what it is for.
#[test]
fn verify_rejects_a_sidecar_whose_lists_exceed_their_caps() {
    let template = rich_features();

    let mut features = template.clone();
    let import = features.container.imports[0].clone();
    features.container.imports.resize(MAX_IMPORTS + 1, import);
    assert!(matches!(
        features.verify(),
        Err(FinalizeError::CapExceeded {
            collection: "container.imports",
            ..
        })
    ));

    let mut features = template.clone();
    let export = features.container.exports[0].clone();
    features.container.exports.resize(MAX_EXPORTS + 1, export);
    assert!(matches!(
        features.verify(),
        Err(FinalizeError::CapExceeded {
            collection: "container.exports",
            ..
        })
    ));

    let mut features = template.clone();
    let existing = features.code.thunks[0];
    features.code.thunks.resize(MAX_THUNKS + 1, existing);
    assert!(matches!(
        features.verify(),
        Err(FinalizeError::CapExceeded {
            collection: "code.thunks",
            ..
        })
    ));

    // Segments are bounded by the format (`e_phnum` is `u16`), so this one has
    // no producer path at all — only a hand-edited sidecar can reach it.
    let mut features = template.clone();
    let segment = features.container.segments[0].clone();
    features
        .container
        .segments
        .resize(MAX_SEGMENTS + 1, segment);
    assert!(matches!(
        features.verify(),
        Err(FinalizeError::CapExceeded {
            collection: "container.segments",
            ..
        })
    ));

    let mut features = template;
    let warning = features.warnings[0].clone();
    features.warnings.resize(MAX_WARNINGS + 1, warning);
    assert!(matches!(
        features.verify(),
        Err(FinalizeError::CapExceeded {
            collection: "warnings",
            ..
        })
    ));
}

/// Dropping an import past the cap is the Issue-17 shape again: everything that
/// referenced it has to go somewhere. A thunk whose import vanished vanishes
/// with it, an edge to it becomes `Unknown` — and two such edges from one
/// caller coalesce, exactly as they do behind a merge.
#[test]
fn imports_past_the_cap_take_their_references_with_them() {
    let mut draft = rich_draft();
    // Fillers sort after the three real imports, so the tail that gets dropped
    // is the tail of *this* list and the real imports survive.
    let filler = MAX_IMPORTS - draft.container.imports.len() + 3;
    for index in 0..filler {
        draft.container.imports.push(Import {
            index: 100 + index as u32,
            library: "zzz.so.1".to_owned(),
            symbol: format!("sym{index:06}"),
            call_count: 0,
        });
    }
    let last = 100 + (filler - 1) as u32;
    let second_last = last - 1;
    // A thunk into the doomed tail, and two edges from *one* caller into it.
    draft.code.thunks.push(Thunk {
        va: 0x1070,
        import: last,
        kind: ThunkKind::Iat,
    });
    draft.code.call_edges.push(CallEdge {
        from: 0,
        to: CallTarget::Import(last),
        count: 9,
    });
    draft.code.call_edges.push(CallEdge {
        from: 0,
        to: CallTarget::Import(second_last),
        count: 5,
    });
    draft
        .try_finalize()
        .expect("an over-long import table degrades, it does not fail");

    assert_eq!(draft.container.imports.len(), MAX_IMPORTS);
    assert_eq!(
        warning_detail(&draft, WarningCode::ImportCountCapReached),
        Some(format!("3 imports past the cap of {MAX_IMPORTS} dropped"))
    );
    // The three real imports are the ones that survived.
    assert!(draft
        .container
        .imports
        .iter()
        .any(|import| import.symbol == "puts"));

    // The orphaned thunk is gone, and the warning says why.
    assert!(!draft.code.thunks.iter().any(|thunk| thunk.va == 0x1070));
    assert_eq!(
        warning_detail(&draft, WarningCode::ThunkCountCapReached),
        Some(format!(
            "1 thunks dropped: 0 past the cap of {MAX_THUNKS}, 1 whose import was capped"
        ))
    );

    // Both edges retargeted to `Unknown` and coalesced into one record — the
    // trap Issue 17 was about, one collection over.
    let main_index = draft.code.functions[2].index;
    let unknown_from_main: Vec<&CallEdge> = draft
        .code
        .call_edges
        .iter()
        .filter(|edge| edge.from == main_index && edge.to == CallTarget::Unknown)
        .collect();
    assert_eq!(
        unknown_from_main.len(),
        1,
        "one `(from, Unknown)` record, not two"
    );
    assert_eq!(unknown_from_main[0].count, 14, "9 + 5");
    draft.verify().expect("the capped value is canonical");
}

/// §3.3 clamps a segment's file range exactly like a section's.
#[test]
fn segment_file_ranges_must_lie_inside_the_file() {
    let mut draft = rich_draft();
    draft.container.segments[1].file_size = 4_096;
    assert!(matches!(
        draft.try_finalize(),
        Err(FinalizeError::SegmentFileRange { end: 4_160, .. })
    ));

    let mut draft = rich_draft();
    draft.container.segments[1].file_off = u64::MAX - 8;
    assert!(matches!(
        draft.try_finalize(),
        Err(FinalizeError::SegmentFileRange { end: u64::MAX, .. })
    ));
}

/// §4.5.1 gives `cyclomatic` a closed form, which puts it in the same class as
/// `Section::entropy_q` and `TextureRun::count`: derived, so checked.
#[test]
fn cyclomatic_must_be_the_closed_form() {
    let features = rich_features();
    for function in &features.code.functions {
        let expected =
            (i64::from(function.cfg_edges) - i64::from(function.basic_blocks) + 2).max(1);
        assert_eq!(i64::from(function.cyclomatic), expected);
    }

    let mut draft = rich_draft();
    draft.code.functions[0].cyclomatic = 999_999;
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::Cyclomatic {
            function: 2,
            found: 999_999,
            expected: 3
        })
    );

    // The floor is part of the formula: a single-block function with no edges
    // is cyclomatic 1, not −1 + 2 arithmetic gone wrong.
    let mut draft = rich_draft();
    draft.code.functions[1].basic_blocks = 40;
    draft.code.functions[1].cfg_edges = 0;
    draft.code.functions[1].cyclomatic = 1;
    draft.try_finalize().expect("max(1, …) is the formula");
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

    // A short digram grid is the schema's own invariant, so it reports as
    // `DigramLength` rather than a bare codec error; malformed base64 stays a
    // codec error.
    let mut draft = rich_draft();
    draft.bytes.digram.counts_b64 = exeviz_core::features::codec::encode_u32_le(&[1, 2, 3, 4]);
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::DigramLength { found: 4 })
    );

    let mut draft = rich_draft();
    draft.bytes.digram.counts_b64 = "not base64!!".to_owned();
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

/// A sidecar carrying `window: 0` parses — it is just a JSON integer — so
/// `verify()` is the only thing standing between it and
/// `offset / self.window` on the §7.3.4 cell-entropy path both plates use. A
/// bad sidecar is an input error (§8.3 exit 3), never a panic (§9.6 exit 4).
#[test]
fn a_zero_entropy_window_is_rejected_and_never_divided_by() {
    let json = rich_features()
        .to_canonical_json()
        .replace("\"window\":256", "\"window\":0");
    let parsed = Features::from_json_str(&json).expect("it parses; that is the point");
    assert_eq!(parsed.bytes.entropy.window, 0);
    assert_eq!(
        parsed.verify(),
        Err(FinalizeError::EntropyWindow {
            found: 0,
            expected: 256
        })
    );
    // And the consumer helpers refuse rather than divide, in case a value ever
    // reaches them without passing through `verify()`.
    assert_eq!(parsed.bytes.entropy.window_index_of(0), None);
    assert_eq!(parsed.bytes.entropy.window_index_of(4_096), None);
    assert_eq!(
        parsed.bytes.entropy.mean_q(parsed.input.file_size, 0, 512),
        None
    );
}

/// §3.4 derives the entropy curve's geometry from `file_size`, and both
/// entropy consumers reconstruct window extents from it (§3.3, §7.3.4) — so a
/// curve that does not match the rule silently reattributes the file's tail.
#[test]
fn entropy_curve_geometry_must_match_the_file_size() {
    let mut draft = rich_draft();
    draft.bytes.entropy.window = 12_345;
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::EntropyWindow {
            found: 12_345,
            expected: 256
        })
    );

    let mut draft = rich_draft();
    draft.bytes.entropy.values_q = vec![1_000; 999];
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::EntropyWindowCount {
            found: 999,
            expected: 4
        })
    );

    // A short curve is the dangerous case: `window_range` stretches the last
    // window to `file_size`, so three windows for a four-window file would
    // attribute the whole tail to window 2 rather than fail.
    let mut draft = rich_draft();
    draft.bytes.entropy.values_q.pop();
    assert!(matches!(
        draft.try_finalize(),
        Err(FinalizeError::EntropyWindowCount {
            found: 3,
            expected: 4
        })
    ));
}

/// §3.4.1 derives the value curve's geometry from the same `file_size`, and
/// §3.9 checks it for the same reason: a curve that does not match the rule
/// silently reattributes the file's tail, and the plates read window extents
/// off the pair (window size, window count) alone.
#[test]
fn value_curve_geometry_must_match_the_file_size() {
    // §3.4.1's rule for the rich sample's 1,024 bytes: W_v = 16, 64 windows.
    let features = rich_features();
    assert_eq!(features.bytes.value_curve.window, 16);
    assert_eq!(features.bytes.value_curve.len().unwrap(), 64);

    let mut draft = rich_draft();
    draft.bytes.value_curve.window = 12_345;
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::ValueCurveWindow {
            found: 12_345,
            expected: 16
        })
    );

    let mut draft = rich_draft();
    draft.bytes.value_curve = ValueCurve::from_pairs(16, &[(0, 0); 63]);
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::ValueCurveWindowCount {
            found: 63,
            expected: 64
        })
    );

    // "Its packed length is exactly twice its window count" (§3.9): an odd
    // packed length is a decode error rather than a silently dropped byte, and
    // it is reported as the codec error it is (§8.3 exit 3, not exit 4).
    let mut draft = rich_draft();
    draft.bytes.value_curve.values_b64 = exeviz_core::features::codec::encode_bytes(&[0; 127]);
    assert!(matches!(
        draft.try_finalize(),
        Err(FinalizeError::Codec(CodecError::Misaligned {
            unit: 2,
            bytes: 127,
            ..
        }))
    ));

    // A sidecar carrying `"window":0` parses, like the entropy curve's, and is
    // rejected here rather than dividing by zero in a consumer.
    let mut draft = rich_draft();
    draft.bytes.value_curve.window = 0;
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::ValueCurveWindow {
            found: 0,
            expected: 16
        })
    );
}

/// §3.3 defines `Section::entropy_q` as the coverage-weighted mean over the
/// section's file range — the same rule as §7.3.4, "no second entropy pass".
/// Checking it is what makes that one rule rather than two.
#[test]
fn section_entropy_must_be_the_window_mean() {
    let features = rich_features();
    let section = &features.container.sections[0];
    let expected = features
        .bytes
        .entropy
        .mean_q(
            features.input.file_size,
            section.file_off,
            section.file_off + section.file_size,
        )
        .unwrap();
    assert_eq!(section.entropy_q, expected);

    let mut draft = rich_draft();
    draft.container.sections[1].entropy_q = 1_234;
    assert!(matches!(
        draft.try_finalize(),
        Err(FinalizeError::SectionEntropy { found: 1_234, .. })
    ));

    // A section with no file bytes — `.bss`, which is on essentially every ELF
    // — carries 0, the value `mean_q` has no answer for. The rule is stated on
    // the field and in §3.3; this is what enforces it.
    let bss = Section {
        index: 9,
        name: ".bss".to_owned(),
        kind: SectionKind::Bss,
        va: 0x4000,
        vsize: 4_096,
        file_off: 1_024,
        file_size: 0,
        perms: exeviz_core::features::PERM_R | exeviz_core::features::PERM_W,
        entropy_q: 0,
        class_tally: [0; 13],
    };
    let mut draft = rich_draft();
    draft.container.sections.push(bss.clone());
    draft
        .try_finalize()
        .expect("a BSS section carries entropy_q 0");

    let mut draft = rich_draft();
    draft.container.sections.push(Section {
        entropy_q: 96,
        ..bss
    });
    assert!(matches!(
        draft.try_finalize(),
        Err(FinalizeError::SectionEntropy {
            found: 96,
            expected: 0,
            ..
        })
    ));
}

/// §3.3's `class_tally` counts bytes *within the section's file range*, so its
/// thirteen lanes partition that range: they sum to `file_size`, exactly. The
/// classifier (§4.6) computes the tally in the same sweep as the class map, so
/// this check is what keeps the two from drifting — a producer that
/// double-counts a byte, or drops the last one, fails here rather than drawing
/// a wrong ring-1 histogram.
#[test]
fn section_class_tallies_must_partition_the_section() {
    let features = rich_features();
    for section in &features.container.sections {
        let sum: u64 = section.class_tally.iter().sum();
        assert_eq!(sum, section.file_size, "{}", section.name);
    }

    // One byte moved out of the range …
    let mut draft = rich_draft();
    let section = &mut draft.container.sections[0];
    let lane = section
        .class_tally
        .iter()
        .position(|count| *count > 0)
        .expect("the sample tallies something");
    section.class_tally[lane] -= 1;
    assert!(matches!(
        draft.try_finalize(),
        Err(FinalizeError::SectionClassTally { .. })
    ));

    // … and one too many, counted in a different lane.
    let mut draft = rich_draft();
    draft.container.sections[0].class_tally[ByteClass::Code.index()] += 1;
    assert!(matches!(
        draft.try_finalize(),
        Err(FinalizeError::SectionClassTally { .. })
    ));
}

/// §4.1 clamps section file ranges to the file; a range past EOF is a producer
/// that skipped the clamp, and it is what makes the §4.8 translation helpers
/// safe on a verified value.
#[test]
fn section_file_ranges_must_lie_inside_the_file() {
    let mut draft = rich_draft();
    draft.container.sections[1].file_size = 4_096;
    assert!(matches!(
        draft.try_finalize(),
        Err(FinalizeError::SectionFileRange { end: 4_160, .. })
    ));

    let mut draft = rich_draft();
    draft.container.sections[1].file_off = u64::MAX - 4;
    assert!(matches!(
        draft.try_finalize(),
        Err(FinalizeError::SectionFileRange { end: u64::MAX, .. })
    ));
}

/// §3.5 derives a `TextureRun`'s whole geometry from its section: one run per
/// executable section, starting at the section VA, with
/// `ceil(min(vsize, file_size) / 256)` spans. Ring 3 places every hatch from
/// those three numbers (§7.2.3).
#[test]
fn texture_runs_must_match_their_section() {
    // `.data` (final index 2) is not executable.
    let mut draft = rich_draft();
    draft.code.texture.runs[0] = TextureRun::from_spans(0, 0x3000, &[1, 1], &[4, 4], &[16, 16]);
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::TextureNotExecutable { section: 2 })
    );

    let mut draft = rich_draft();
    draft.code.texture.runs[0].start_va = 0xdead_0000;
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::TextureStartVa {
            section: 0,
            found: 0xdead_0000,
            expected: 0x1000
        })
    );

    let mut draft = rich_draft();
    draft.code.texture.runs[0] = TextureRun::from_spans(1, 0x1000, &[1], &[4], &[16]);
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::TextureSpanCount {
            section: 0,
            found: 1,
            expected: 2
        })
    );
}

/// Three keys identify exactly one record each, and a repeat is arithmetically
/// wrong rather than merely redundant — a duplicate call edge is counted twice
/// by §3.9 step 3's aggregates. (Imports are the fourth such key, but a repeat
/// there is *merged* rather than rejected; see
/// `indistinguishable_imports_are_merged_not_rejected`.)
#[test]
fn duplicate_records_are_rejected_where_a_key_identifies_one_record() {
    let mut draft = rich_draft();
    draft.code.call_edges.push(CallEdge {
        from: 1,
        to: CallTarget::Function(0),
        count: 9,
    });
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::Duplicate {
            collection: "code.call_edges",
            key: "(from, to)",
            position: 2
        })
    );

    let mut draft = rich_draft();
    let mut twin = draft.code.functions[1].clone();
    twin.index = 9;
    twin.name = Some("_start_twin".to_owned());
    draft.code.functions.push(twin);
    assert!(matches!(
        draft.try_finalize(),
        Err(FinalizeError::Duplicate {
            collection: "code.functions",
            key: "entry_va",
            ..
        })
    ));

    let mut draft = rich_draft();
    let twin = draft.code.texture.runs[0].clone();
    draft.code.texture.runs.push(twin);
    assert!(matches!(
        draft.try_finalize(),
        Err(FinalizeError::Duplicate {
            collection: "code.texture.runs",
            ..
        })
    ));
}

/// The canonical form is a function of the *values*, not of how the producer
/// labelled them. Every tie-break is a value field, so two producers that
/// build the same multiset with different provisional indices — and in
/// different orders — emit the same bytes.
#[test]
fn canonical_form_does_not_depend_on_provisional_labelling() {
    let baseline = finalized(tied_sections_draft(false, (3, 4))).to_canonical_json();
    for (swapped, labels) in [
        (true, (3, 4)),
        (false, (4, 3)),
        (true, (4, 3)),
        (false, (900, 17)),
        (true, (17, 900)),
    ] {
        let produced = finalized(tied_sections_draft(swapped, labels)).to_canonical_json();
        assert_eq!(
            produced, baseline,
            "labelling {labels:?}, swapped {swapped}"
        );
    }

    // Fully identical records are interchangeable: they tie under
    // `canonical_cmp` and serialize identically, so their relative order
    // cannot reach the output either.
    let mut draft = rich_draft();
    let mut twin = draft.container.sections[2].clone();
    twin.index = 5;
    draft.container.sections.push(twin);
    let one_way = finalized(draft.clone()).to_canonical_json();
    draft.container.sections.swap(2, 3);
    assert_eq!(finalized(draft).to_canonical_json(), one_way);
}

/// Because the tie-breaks are values, `verify()` can still tell a shuffled
/// sidecar from a canonical one even among elements that tie on the design's
/// stated key — reindexing no longer makes any order self-consistent.
#[test]
fn verify_rejects_a_shuffle_among_elements_that_tie_on_the_stated_key() {
    let mut features = finalized(tied_sections_draft(false, (3, 4)));
    let first = features
        .container
        .sections
        .iter()
        .position(|section| section.name == "tied")
        .expect("the tied pair is present");
    // The pair ties on (va, file_off, name) and is ordered by `perms`.
    assert_eq!(
        features.container.sections[first].name,
        features.container.sections[first + 1].name
    );
    features.container.sections.swap(first, first + 1);
    features.container.sections[first].index = first as u32;
    features.container.sections[first + 1].index = (first + 1) as u32;
    assert!(matches!(
        features.verify(),
        Err(FinalizeError::NotSorted {
            collection: "container.sections",
            ..
        })
    ));
}

/// §3.4's digram grid is dense by definition and the fused byte pass fills it
/// for every input, `--raw-salvage` included (§4.10) — so an absent grid is a
/// producer bug, not a degraded state, and §7.2.6's digram-rose fallback stays
/// total.
#[test]
fn the_digram_grid_must_be_dense() {
    let mut draft = rich_draft();
    draft.bytes.digram = exeviz_core::features::DigramField::empty();
    assert_eq!(
        draft.try_finalize(),
        Err(FinalizeError::DigramLength { found: 0 })
    );

    // A file with no digram pairs still carries the grid, all zeros.
    let mut draft = rich_draft();
    draft.bytes.digram = exeviz_core::features::DigramField::zeros();
    draft.try_finalize().expect("an all-zero grid is dense");
}

/// A value that failed verification has not been finalized, so the caller who
/// fixes the violation gets the real panic rather than the "runs exactly once"
/// debug assert.
#[test]
fn a_failed_finalization_leaves_the_value_unfinalized() {
    let mut draft = rich_draft();
    draft.input.file_size += 1;
    assert!(draft.try_finalize().is_err());
    assert!(!draft.finalized);
    // And fixing it up finalizes normally, with no double-finalize assert.
    draft.input.file_size -= 1;
    draft.try_finalize().expect("the repaired value finalizes");
    assert!(draft.finalized);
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

fn warning_detail(features: &Features, code: WarningCode) -> Option<String> {
    features
        .warnings
        .iter()
        .find(|warning| warning.code == code)
        .map(|warning| warning.detail.clone())
}

fn thunk(va: u64, import: u32, kind: ThunkKind) -> Thunk {
    Thunk { va, import, kind }
}

fn finalized(mut features: Features) -> Features {
    features.finalize();
    features
}

/// A draft carrying two extra sections that tie on the design's stated key
/// (va, file_off, name) and differ only in `perms` — the shape §11.1's
/// malformed corpus produces, and the case the tie-break has to decide.
fn tied_sections_draft(swapped: bool, labels: (u32, u32)) -> Features {
    let mut draft = rich_draft();
    let template = draft.container.sections[2].clone();
    let mut writable = template.clone();
    writable.index = labels.0;
    writable.name = "tied".to_owned();
    writable.perms = exeviz_core::features::PERM_R | exeviz_core::features::PERM_W;
    let mut readable = template;
    readable.index = labels.1;
    readable.name = "tied".to_owned();
    readable.perms = exeviz_core::features::PERM_R;
    let mut extra = vec![writable, readable];
    if swapped {
        extra.reverse();
    }
    draft.container.sections.append(&mut extra);
    draft
}

fn string_ref(file_off: u64, len: u32, kind: StringKind, text: &str) -> StringRef {
    StringRef {
        file_off,
        len,
        kind,
        text: text.to_owned(),
    }
}
