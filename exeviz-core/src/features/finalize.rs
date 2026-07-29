//! `finalize()` — the single normative ordering point (design §3.9).
//!
//! `Features` construction ends here, exactly once. `finalize()`:
//!
//! 1. sorts every collection by its documented total-order key (§3.9's table,
//!    restated on each type's `canonical_cmp`);
//! 2. assigns `index` fields **after** sorting and rewrites every
//!    cross-reference — `CallEdge::from`, `CallEdge::to`, `Thunk::import`,
//!    `TextureRun::section` — to the post-sort indices, so no pre-sort index
//!    ever escapes;
//! 3. recomputes the aggregates that depend on final indices
//!    (`Import::call_count`, `Function::callers_in` / `callees_out`);
//! 4. verifies the structural invariants and panics on violation — such a
//!    panic is a bug, exit code 4 (§9.6).
//!
//! Every sort key here is **total**: no comparator can leave two distinct
//! elements ambiguously ordered, so the result does not depend on the sort
//! algorithm's stability or on producer insertion order (§10 mechanism 3).
//! Where the design's key could tie (two sections at the same VA and offset
//! with the same name, say), the element's provisional index breaks it — see
//! each `canonical_cmp`.

use std::collections::BTreeMap;

use crate::features::codec::{self, CodecError};
use crate::features::limits::{
    DIGRAM_CELLS, ENTROPY_Q_MAX, FINGERPRINT_HEX_LEN, MAX_CALL_EDGES, MAX_FUNCTIONS,
    MAX_FUNCTION_RANGES, MAX_SECTIONS, MAX_STRING_SAMPLE, NORM_HASH_HEX_LEN, TEXTURE_SPAN_BYTES,
};
use crate::features::{
    CallEdge, CallTarget, Export, Features, Function, Import, Section, Segment, StringRef,
    TextureRun, Thunk, Warning,
};

/// A structural invariant `finalize()` refuses to produce (§3.9 step 4).
///
/// Every variant means the same thing operationally: a producer bug. The CLI
/// turns the resulting panic into exit code 4 with a bug-report message
/// (§9.6). The fallible entry point [`Features::try_finalize`] exists so tests
/// can name the violation instead of matching panic text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FinalizeError {
    /// Two elements of one collection carried the same provisional index, so
    /// the cross-reference rewrite would be ambiguous.
    DuplicateProvisionalIndex {
        /// Collection name, e.g. `"container.sections"`.
        collection: &'static str,
        /// The repeated provisional index.
        index: u32,
    },
    /// A cross-reference named an element that does not exist.
    DanglingReference {
        /// Referencing field, e.g. `"code.call_edges[].from"`.
        reference: &'static str,
        /// The index that resolved to nothing.
        index: u32,
    },
    /// After `finalize()`, `collection[i].index` must be `i`.
    IndexNotPosition {
        /// Collection name.
        collection: &'static str,
        /// Position in the collection.
        position: usize,
        /// The index found there.
        index: u32,
    },
    /// A collection is not in its canonical order (§3.9).
    NotSorted {
        /// Collection name.
        collection: &'static str,
        /// Position of the first element out of order.
        position: usize,
    },
    /// A collection exceeds its cap; the producer's selection rule should have
    /// applied it (§10 mechanism 10).
    CapExceeded {
        /// Collection name.
        collection: &'static str,
        /// Elements found.
        len: usize,
        /// The cap.
        cap: usize,
    },
    /// The class map is not gap-free: Σ run lengths ≠ `file_size` (§3.4).
    ClassMapCoverage {
        /// Bytes the runs cover.
        covered: u64,
        /// Bytes the file has.
        file_size: u64,
    },
    /// Adjacent class-map records share a class without the preceding record
    /// being a full `u32::MAX` split (§3.4).
    ClassMapNotMaximal {
        /// Index of the offending record.
        record: usize,
    },
    /// A zero-length class-map record.
    ClassMapZeroRun {
        /// Index of the offending record.
        record: usize,
    },
    /// The digram grid is present but is not the dense 65,536-cell grid (§3.4).
    DigramLength {
        /// Cells found.
        found: usize,
    },
    /// A function's ranges are not sorted, overlap, or touch — they must be
    /// coalesced (§3.9, §4.4.5).
    RangesNotCoalesced {
        /// The function's index.
        function: u32,
        /// Position of the offending range.
        position: usize,
    },
    /// A zero-length or overflowing function range.
    RangeInvalid {
        /// The function's index.
        function: u32,
        /// Position of the offending range.
        position: usize,
    },
    /// `claimed_len` exceeds Σ range lengths, which is impossible: ranges may
    /// span coalesced gaps, never fewer bytes than were claimed (§3.5).
    ClaimedLenExceedsRanges {
        /// The function's index.
        function: u32,
        /// `claimed_len`.
        claimed: u64,
        /// Σ range lengths.
        ranges_total: u64,
    },
    /// `CodeTexture::span_bytes` is not 256 (§3.5).
    TextureSpanBytes {
        /// The value found.
        found: u32,
    },
    /// A quantized entropy value exceeds 4,096 (8 bits × 512) (§3.4).
    EntropyOutOfRange {
        /// Where it was found, e.g. `"bytes.entropy.values_q"`.
        field: &'static str,
        /// The offending value.
        value: u16,
    },
    /// A hash field is not the expected run of lower-case hex characters.
    MalformedHex {
        /// Field name, e.g. `"identity.fingerprint"`.
        field: &'static str,
        /// Characters the schema requires.
        expected_len: usize,
    },
    /// A packed field did not decode (§3.8).
    Codec(CodecError),
}

impl From<CodecError> for FinalizeError {
    fn from(error: CodecError) -> Self {
        FinalizeError::Codec(error)
    }
}

impl core::fmt::Display for FinalizeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            FinalizeError::DuplicateProvisionalIndex { collection, index } => {
                write!(f, "{collection}: provisional index {index} appears twice")
            }
            FinalizeError::DanglingReference { reference, index } => {
                write!(f, "{reference}: reference to nonexistent index {index}")
            }
            FinalizeError::IndexNotPosition { collection, position, index } => {
                write!(f, "{collection}[{position}].index is {index}, expected {position}")
            }
            FinalizeError::NotSorted { collection, position } => {
                write!(f, "{collection}: element {position} is out of canonical order (§3.9)")
            }
            FinalizeError::CapExceeded { collection, len, cap } => {
                write!(f, "{collection}: {len} elements exceeds the cap of {cap}")
            }
            FinalizeError::ClassMapCoverage { covered, file_size } => write!(
                f,
                "bytes.class_map: runs cover {covered} bytes, file_size is {file_size} (§3.4)"
            ),
            FinalizeError::ClassMapNotMaximal { record } => write!(
                f,
                "bytes.class_map: record {record} repeats the previous class without a u32::MAX split (§3.4)"
            ),
            FinalizeError::ClassMapZeroRun { record } => {
                write!(f, "bytes.class_map: record {record} has zero length")
            }
            FinalizeError::DigramLength { found } => {
                write!(f, "bytes.digram: {found} cells, expected the dense {DIGRAM_CELLS} (§3.4)")
            }
            FinalizeError::RangesNotCoalesced { function, position } => write!(
                f,
                "code.functions[{function}].ranges[{position}] is unsorted, overlapping or adjacent (§4.4.5)"
            ),
            FinalizeError::RangeInvalid { function, position } => {
                write!(f, "code.functions[{function}].ranges[{position}] is empty or overflows u64")
            }
            FinalizeError::ClaimedLenExceedsRanges { function, claimed, ranges_total } => write!(
                f,
                "code.functions[{function}]: claimed_len {claimed} exceeds Σ range lengths {ranges_total}"
            ),
            FinalizeError::TextureSpanBytes { found } => {
                write!(f, "code.texture.span_bytes is {found}, expected {TEXTURE_SPAN_BYTES} (§3.5)")
            }
            FinalizeError::EntropyOutOfRange { field, value } => {
                write!(f, "{field}: {value} exceeds the {ENTROPY_Q_MAX} quantum ceiling (§3.4)")
            }
            FinalizeError::MalformedHex { field, expected_len } => {
                write!(f, "{field}: expected {expected_len} lower-case hex characters")
            }
            FinalizeError::Codec(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for FinalizeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            FinalizeError::Codec(error) => Some(error),
            _ => None,
        }
    }
}

impl Features {
    /// Run the normative finalization of §3.9.
    ///
    /// # Panics
    /// On any structural invariant violation — that is a producer bug, and the
    /// CLI maps the panic to exit code 4 (§9.6). In debug builds, also if
    /// `finalize()` has already run on this value: §3.9 says it runs exactly
    /// once.
    pub fn finalize(&mut self) {
        debug_assert!(!self.finalized, "finalize() runs exactly once (§3.9)");
        if let Err(error) = self.try_finalize() {
            panic!(
                "exeviz: internal invariant violation in finalize(): {error}\n\
                 This is a bug in exeviz, not in the input. Please report it \
                 with the binary that triggered it (docs/DESIGN.md §9.6)."
            );
        }
    }

    /// [`Features::finalize`]'s fallible form, for callers that want to name
    /// the violation — the invariant tests, and any future validator.
    ///
    /// On error the value is left partially finalized; the only sanctioned
    /// recovery is to abort the run (§9.6).
    ///
    /// # Errors
    /// [`FinalizeError`] for any violation of §3.9's ordering, indexing, or
    /// structural invariants.
    pub fn try_finalize(&mut self) -> Result<(), FinalizeError> {
        // 1. Sort the indexed collections and assign post-sort indices, keeping
        //    the provisional → final maps for the cross-reference rewrite.
        self.container.sections.sort_by(Section::canonical_cmp);
        let sections = reindex(
            &mut self.container.sections,
            "container.sections",
            |section| section.index,
            |section, index| section.index = index,
        )?;

        self.container.segments.sort_by(Segment::canonical_cmp);
        reindex(
            &mut self.container.segments,
            "container.segments",
            |segment| segment.index,
            |segment, index| segment.index = index,
        )?;

        self.container.imports.sort_by(Import::canonical_cmp);
        let imports = reindex(
            &mut self.container.imports,
            "container.imports",
            |import| import.index,
            |import, index| import.index = index,
        )?;

        self.code.functions.sort_by(Function::canonical_cmp);
        let functions = reindex(
            &mut self.code.functions,
            "code.functions",
            |function| function.index,
            |function, index| function.index = index,
        )?;

        // 2. Rewrite every cross-reference to post-sort indices. This must
        //    happen before the dependent collections are sorted, because their
        //    sort keys are the rewritten indices (§3.9).
        for run in &mut self.code.texture.runs {
            run.section = remap(&sections, run.section, "code.texture.runs[].section")?;
        }
        for thunk in &mut self.code.thunks {
            thunk.import = remap(&imports, thunk.import, "code.thunks[].import")?;
        }
        for edge in &mut self.code.call_edges {
            edge.from = remap(&functions, edge.from, "code.call_edges[].from")?;
            edge.to = match edge.to {
                CallTarget::Function(old) => {
                    CallTarget::Function(remap(&functions, old, "code.call_edges[].to")?)
                }
                CallTarget::Import(old) => {
                    CallTarget::Import(remap(&imports, old, "code.call_edges[].to")?)
                }
                CallTarget::Unknown => CallTarget::Unknown,
            };
        }

        // 3. Sort everything that is ordered by value or by a rewritten index.
        self.container.exports.sort_by(Export::canonical_cmp);
        self.container
            .strings
            .sample
            .sort_by(StringRef::canonical_cmp);
        for function in &mut self.code.functions {
            function.ranges.sort_by(Function::range_cmp);
        }
        self.code.call_edges.sort_by(CallEdge::canonical_cmp);
        self.code.thunks.sort_by(Thunk::canonical_cmp);
        self.code.texture.runs.sort_by(TextureRun::canonical_cmp);
        self.warnings.sort_by(Warning::canonical_cmp);
        // `seeds_used` is a set of the seed sources that fired: sorting by
        // enum rank (§3.9) and deduplicating is what makes it canonical.
        let seeds = &mut self.identity.discovery.seeds_used;
        seeds.sort_unstable();
        seeds.dedup();

        // 4. Recompute the aggregates that depend on final indices.
        self.recompute_aggregates()?;

        self.finalized = true;
        self.verify()
    }

    /// Check every structural invariant `finalize()` guarantees (§3.9 step 4).
    ///
    /// Runs as the last step of [`Features::try_finalize`], and is public so a
    /// parsed sidecar can be checked before it is trusted.
    ///
    /// # Errors
    /// [`FinalizeError`] naming the first violation found.
    pub fn verify(&self) -> Result<(), FinalizeError> {
        self.verify_caps()?;
        self.verify_indices_and_order()?;
        self.verify_hashes()?;
        self.verify_byte_tier()?;
        self.verify_code_tier()?;
        Ok(())
    }

    fn verify_caps(&self) -> Result<(), FinalizeError> {
        cap(
            "container.sections",
            self.container.sections.len(),
            MAX_SECTIONS,
        )?;
        cap(
            "container.strings.sample",
            self.container.strings.sample.len(),
            MAX_STRING_SAMPLE,
        )?;
        cap("code.functions", self.code.functions.len(), MAX_FUNCTIONS)?;
        cap(
            "code.call_edges",
            self.code.call_edges.len(),
            MAX_CALL_EDGES,
        )?;
        for function in &self.code.functions {
            cap(
                "code.functions[].ranges",
                function.ranges.len(),
                MAX_FUNCTION_RANGES,
            )?;
        }
        Ok(())
    }

    fn verify_indices_and_order(&self) -> Result<(), FinalizeError> {
        check_indexed(
            "container.sections",
            &self.container.sections,
            |s| s.index,
            Section::canonical_cmp,
        )?;
        check_indexed(
            "container.segments",
            &self.container.segments,
            |s| s.index,
            Segment::canonical_cmp,
        )?;
        check_indexed(
            "container.imports",
            &self.container.imports,
            |i| i.index,
            Import::canonical_cmp,
        )?;
        check_indexed(
            "code.functions",
            &self.code.functions,
            |f| f.index,
            Function::canonical_cmp,
        )?;
        check_sorted(
            "container.exports",
            &self.container.exports,
            Export::canonical_cmp,
        )?;
        check_sorted(
            "container.strings.sample",
            &self.container.strings.sample,
            StringRef::canonical_cmp,
        )?;
        check_sorted(
            "code.call_edges",
            &self.code.call_edges,
            CallEdge::canonical_cmp,
        )?;
        check_sorted("code.thunks", &self.code.thunks, Thunk::canonical_cmp)?;
        check_sorted(
            "code.texture.runs",
            &self.code.texture.runs,
            TextureRun::canonical_cmp,
        )?;
        check_sorted("warnings", &self.warnings, Warning::canonical_cmp)?;
        // A set: strictly increasing, so `<` rather than `<=`.
        let seeds = &self.identity.discovery.seeds_used;
        if let Some(position) = seeds.windows(2).position(|pair| pair[0] >= pair[1]) {
            return Err(FinalizeError::NotSorted {
                collection: "identity.discovery.seeds_used",
                position: position + 1,
            });
        }

        // Cross-references resolve inside the final collections.
        let sections = self.container.sections.len();
        let imports = self.container.imports.len();
        let functions = self.code.functions.len();
        for run in &self.code.texture.runs {
            bounded("code.texture.runs[].section", run.section, sections)?;
        }
        for thunk in &self.code.thunks {
            bounded("code.thunks[].import", thunk.import, imports)?;
        }
        for edge in &self.code.call_edges {
            bounded("code.call_edges[].from", edge.from, functions)?;
            match edge.to {
                CallTarget::Function(index) => {
                    bounded("code.call_edges[].to", index, functions)?;
                }
                CallTarget::Import(index) => bounded("code.call_edges[].to", index, imports)?,
                CallTarget::Unknown => {}
            }
        }
        Ok(())
    }

    fn verify_hashes(&self) -> Result<(), FinalizeError> {
        // Lower-case hex is normative: these strings are compared bytewise by
        // `exeviz diff` (§8.2) and stamped into PNG tEXt (§7.4.4).
        hex(
            "input.file_blake3",
            &self.input.file_blake3,
            FINGERPRINT_HEX_LEN,
        )?;
        hex(
            "identity.fingerprint",
            &self.identity.fingerprint,
            FINGERPRINT_HEX_LEN,
        )?;
        for function in &self.code.functions {
            hex(
                "code.functions[].norm_hash",
                &function.norm_hash,
                NORM_HASH_HEX_LEN,
            )?;
        }
        Ok(())
    }

    fn verify_byte_tier(&self) -> Result<(), FinalizeError> {
        // The gap-free RLE invariant: Σ run lengths == file_size (§3.4).
        let runs = self.bytes.class_map.runs()?;
        let mut covered = 0u64;
        for (record, run) in runs.iter().enumerate() {
            if run.len == 0 {
                return Err(FinalizeError::ClassMapZeroRun { record });
            }
            if record > 0 {
                let previous = runs[record - 1];
                // Maximality, with §3.4's single exception: a > u32::MAX run is
                // split into full records plus a remainder.
                if previous.class == run.class && previous.len != u32::MAX {
                    return Err(FinalizeError::ClassMapNotMaximal { record });
                }
            }
            covered += u64::from(run.len);
        }
        if covered != self.input.file_size {
            return Err(FinalizeError::ClassMapCoverage {
                covered,
                file_size: self.input.file_size,
            });
        }

        // The digram grid is dense or absent; a partial grid is a bug.
        if !self.bytes.digram.is_empty() {
            let counts = self.bytes.digram.counts()?;
            if counts.len() != DIGRAM_CELLS {
                return Err(FinalizeError::DigramLength {
                    found: counts.len(),
                });
            }
        }
        self.bytes.trigram.points()?;

        for &value in &self.bytes.entropy.values_q {
            if value > ENTROPY_Q_MAX {
                return Err(FinalizeError::EntropyOutOfRange {
                    field: "bytes.entropy.values_q",
                    value,
                });
            }
        }
        for section in &self.container.sections {
            if section.entropy_q > ENTROPY_Q_MAX {
                return Err(FinalizeError::EntropyOutOfRange {
                    field: "container.sections[].entropy_q",
                    value: section.entropy_q,
                });
            }
        }
        Ok(())
    }

    fn verify_code_tier(&self) -> Result<(), FinalizeError> {
        for function in &self.code.functions {
            let mut total = 0u64;
            let mut previous_end: Option<u64> = None;
            for (position, &(start, len)) in function.ranges.iter().enumerate() {
                let end = match len.checked_add(start) {
                    Some(end) if len > 0 => end,
                    _ => {
                        return Err(FinalizeError::RangeInvalid {
                            function: function.index,
                            position,
                        })
                    }
                };
                // Coalesced means strictly disjoint *and* non-adjacent: an
                // adjacent pair would have been merged (§4.4.5).
                if previous_end.is_some_and(|previous| start <= previous) {
                    return Err(FinalizeError::RangesNotCoalesced {
                        function: function.index,
                        position,
                    });
                }
                previous_end = Some(end);
                total += len;
            }
            if function.claimed_len > total {
                return Err(FinalizeError::ClaimedLenExceedsRanges {
                    function: function.index,
                    claimed: function.claimed_len,
                    ranges_total: total,
                });
            }
            function.opclass_mix()?;
        }

        if self.code.texture.span_bytes != TEXTURE_SPAN_BYTES {
            return Err(FinalizeError::TextureSpanBytes {
                found: self.code.texture.span_bytes,
            });
        }
        for run in &self.code.texture.runs {
            run.instr_counts()?;
            run.len_sums()?;
            run.len_sq_sums()?;
        }
        Ok(())
    }

    /// §3.9 step 3 — the aggregates that only make sense once indices are final.
    ///
    /// Two definitions the design leaves implicit, fixed here:
    /// `Import::call_count` is the **sum of `CallEdge::count`** over edges
    /// targeting the import (call sites, matching "aggregated call-graph
    /// in-degree" and the `log2(1 + call_count)` tick scaling of §7.2.7),
    /// while `Function::callees_out` / `callers_in` count **distinct edges**
    /// (graph degree — volume already lives in `CallEdge::count`).
    fn recompute_aggregates(&mut self) -> Result<(), FinalizeError> {
        let functions = self.code.functions.len();
        let imports = self.container.imports.len();
        let mut import_calls = vec![0u64; imports];
        let mut callees_out = vec![0u32; functions];
        let mut callers_in = vec![0u32; functions];

        for edge in &self.code.call_edges {
            let from = index_of("code.call_edges[].from", edge.from, functions)?;
            callees_out[from] = callees_out[from].saturating_add(1);
            match edge.to {
                CallTarget::Function(target) => {
                    let to = index_of("code.call_edges[].to", target, functions)?;
                    callers_in[to] = callers_in[to].saturating_add(1);
                }
                CallTarget::Import(target) => {
                    let to = index_of("code.call_edges[].to", target, imports)?;
                    import_calls[to] = import_calls[to].saturating_add(u64::from(edge.count));
                }
                CallTarget::Unknown => {}
            }
        }

        for (import, calls) in self.container.imports.iter_mut().zip(&import_calls) {
            import.call_count = u32::try_from(*calls).unwrap_or(u32::MAX);
        }
        for (position, function) in self.code.functions.iter_mut().enumerate() {
            function.callees_out = callees_out[position];
            function.callers_in = callers_in[position];
        }
        Ok(())
    }
}

/// Assign post-sort indices and return the provisional → final map.
fn reindex<T, G, S>(
    items: &mut [T],
    collection: &'static str,
    get: G,
    mut set: S,
) -> Result<BTreeMap<u32, u32>, FinalizeError>
where
    G: Fn(&T) -> u32,
    S: FnMut(&mut T, u32),
{
    let mut map = BTreeMap::new();
    for (position, item) in items.iter_mut().enumerate() {
        let provisional = get(item);
        // Positions are bounded by the collection caps, all far below u32::MAX.
        let final_index = u32::try_from(position).unwrap_or(u32::MAX);
        if map.insert(provisional, final_index).is_some() {
            return Err(FinalizeError::DuplicateProvisionalIndex {
                collection,
                index: provisional,
            });
        }
        set(item, final_index);
    }
    Ok(map)
}

fn remap(
    map: &BTreeMap<u32, u32>,
    provisional: u32,
    reference: &'static str,
) -> Result<u32, FinalizeError> {
    map.get(&provisional)
        .copied()
        .ok_or(FinalizeError::DanglingReference {
            reference,
            index: provisional,
        })
}

fn cap(collection: &'static str, len: usize, cap: usize) -> Result<(), FinalizeError> {
    if len > cap {
        return Err(FinalizeError::CapExceeded {
            collection,
            len,
            cap,
        });
    }
    Ok(())
}

fn bounded(reference: &'static str, index: u32, len: usize) -> Result<(), FinalizeError> {
    index_of(reference, index, len).map(|_| ())
}

fn index_of(reference: &'static str, index: u32, len: usize) -> Result<usize, FinalizeError> {
    let position = index as usize;
    if position >= len {
        return Err(FinalizeError::DanglingReference { reference, index });
    }
    Ok(position)
}

fn check_sorted<T, C>(
    collection: &'static str,
    items: &[T],
    compare: C,
) -> Result<(), FinalizeError>
where
    C: Fn(&T, &T) -> core::cmp::Ordering,
{
    if let Some(position) = items
        .windows(2)
        .position(|pair| compare(&pair[0], &pair[1]) == core::cmp::Ordering::Greater)
    {
        return Err(FinalizeError::NotSorted {
            collection,
            position: position + 1,
        });
    }
    Ok(())
}

fn check_indexed<T, G, C>(
    collection: &'static str,
    items: &[T],
    get: G,
    compare: C,
) -> Result<(), FinalizeError>
where
    G: Fn(&T) -> u32,
    C: Fn(&T, &T) -> core::cmp::Ordering,
{
    check_sorted(collection, items, compare)?;
    for (position, item) in items.iter().enumerate() {
        let index = get(item);
        if usize::try_from(index).unwrap_or(usize::MAX) != position {
            return Err(FinalizeError::IndexNotPosition {
                collection,
                position,
                index,
            });
        }
    }
    Ok(())
}

fn hex(field: &'static str, value: &str, expected_len: usize) -> Result<(), FinalizeError> {
    if codec::is_canonical_lower_hex(value, expected_len) {
        Ok(())
    } else {
        Err(FinalizeError::MalformedHex {
            field,
            expected_len,
        })
    }
}
