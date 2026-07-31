//! `finalize()` — the single normative ordering point (design §3.9).
//!
//! `Features` construction ends here, exactly once. `finalize()`:
//!
//! 1. canonicalizes every name to the §3.3 cap with the one shared truncation
//!    ([`truncate_middle`](crate::features::truncate_middle)) — before
//!    anything is sorted, because names are sort keys;
//! 2. sorts every collection by its documented total-order key (§3.9's table,
//!    restated on each type's `canonical_cmp`), merging imports that the
//!    truncation made indistinguishable;
//! 3. assigns `index` fields **after** sorting and rewrites every
//!    cross-reference — `CallEdge::from`, `CallEdge::to`, `Thunk::import`,
//!    `TextureRun::section` — to the post-sort indices, so no pre-sort index
//!    ever escapes;
//! 4. recomputes the aggregates that depend on final indices
//!    (`Import::call_count`, `Function::callers_in` / `callees_out`);
//! 5. verifies the structural invariants and panics on violation — such a
//!    panic is a bug, exit code 4 (§9.6).
//!
//! Every sort key here is **total**: no comparator can leave two distinct
//! elements ambiguously ordered, so the result does not depend on the sort
//! algorithm's stability or on producer insertion order (§10 mechanism 3).
//! Where the design's key could tie (two sections at the same VA and offset
//! with the same name, say), the element's remaining **value** fields break
//! it — never its index, which would make the canonical form a function of the
//! producer's labelling rather than of the content (§3.9). See each
//! `canonical_cmp`.

use std::collections::BTreeMap;

use crate::features::codec::{self, CodecError};
use crate::features::limits::{
    DIGRAM_CELLS, ENTROPY_Q_MAX, FINGERPRINT_HEX_LEN, MAX_CALL_EDGES, MAX_EXPORTS, MAX_FUNCTIONS,
    MAX_FUNCTION_RANGES, MAX_IMPORTS, MAX_RELOC_BUCKETS, MAX_SECTIONS, MAX_SEGMENTS,
    MAX_STRING_SAMPLE, MAX_THUNKS, MAX_WARNINGS, NORM_HASH_HEX_LEN, RELOC_BUCKET_MIN_BYTES,
    STRING_TEXT_MAX_BYTES, SYMBOL_NAME_MAX_BYTES, TEXTURE_SPAN_BYTES,
};
use crate::features::{
    truncate_middle, CallEdge, CallTarget, EntropyCurve, Export, Features, Function, Import,
    Section, Segment, StringRef, TextureRun, Thunk, TrigramCloud, ValueCurve, Warning, WarningCode,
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
    /// Two elements share a key the schema requires to identify exactly one
    /// record — a producer that failed to aggregate or deduplicate.
    Duplicate {
        /// Collection name.
        collection: &'static str,
        /// The key that repeated, e.g. `"(library, symbol)"`.
        key: &'static str,
        /// Position of the repeat.
        position: usize,
    },
    /// A name exceeds its byte cap; the producer should have middle-truncated
    /// it with [`truncate_middle`](crate::features::truncate_middle) (§3.3).
    NameTooLong {
        /// Field name, e.g. `"code.functions[].name"`.
        field: &'static str,
        /// Bytes found.
        len: usize,
        /// The cap.
        cap: usize,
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
    /// A section's `class_tally` does not partition its file range: the 13
    /// lanes must sum to `Section::file_size` (§3.3, §4.6).
    SectionClassTally {
        /// Which section.
        section: u32,
        /// What the lanes sum to.
        found: u64,
        /// What the section's file range is.
        expected: u64,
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
    /// The digram grid is not the dense 65,536-cell grid (§3.4). An absent
    /// grid is this error too: the fused byte pass fills it for every input,
    /// `--raw-salvage` included (§4.10), so "" is not a producible value.
    DigramLength {
        /// Cells found.
        found: usize,
    },
    /// `bytes.entropy.window` is not the size §3.4's rule gives for this file.
    EntropyWindow {
        /// The value found.
        found: u32,
        /// `EntropyCurve::window_size_for(input.file_size)`.
        expected: u32,
    },
    /// `bytes.entropy.values_q` does not hold one value per window of §3.4's
    /// geometry, including the `W/4` tail-merge rule.
    EntropyWindowCount {
        /// Values found.
        found: usize,
        /// `EntropyCurve::window_count_for(input.file_size)`.
        expected: u64,
    },
    /// `bytes.value_curve.window` is not the size §3.4.1's rule gives for this
    /// file.
    ValueCurveWindow {
        /// The value found.
        found: u32,
        /// `ValueCurve::window_size_for(input.file_size)`.
        expected: u32,
    },
    /// `bytes.value_curve.values_b64` does not hold one `(mean, mad2)` pair per
    /// window of §3.4.1's geometry — equivalently, its packed length is not
    /// exactly twice the window count.
    ValueCurveWindowCount {
        /// Windows found (packed bytes / 2).
        found: usize,
        /// `ValueCurve::window_count_for(input.file_size)`.
        expected: u64,
    },
    /// `bytes.trigram.stride` is not the stride §3.4's rule gives for this file.
    TrigramStride {
        /// The value found.
        found: u32,
        /// `TrigramCloud::stride_for(input.file_size)`.
        expected: u32,
    },
    /// `bytes.trigram` does not hold the number of points §3.4's sampling rule
    /// yields for this file.
    TrigramPointCount {
        /// Points found.
        found: usize,
        /// `TrigramCloud::point_count_for(input.file_size)`.
        expected: u64,
    },
    /// `container.relocs.bucket_bytes` is not a power of two at or above the
    /// 4,096-byte floor §3.3's doubling rule starts from.
    RelocBucketBytes {
        /// The value found.
        found: u64,
    },
    /// `container.relocs` carries more buckets than §3.3's doubling rule
    /// permits.
    RelocBucketCount {
        /// Buckets found.
        found: usize,
        /// `MAX_RELOC_BUCKETS`.
        cap: u64,
    },
    /// A segment's file range runs past the end of the file; §3.3 clamps it
    /// exactly like a section's.
    SegmentFileRange {
        /// The segment's index.
        segment: u32,
        /// `file_off + file_size`, or `u64::MAX` when that overflowed.
        end: u64,
    },
    /// `Function::cyclomatic` is not §4.5.1's closed form
    /// `max(1, cfg_edges − basic_blocks + 2)`.
    Cyclomatic {
        /// The function's index.
        function: u32,
        /// The value found.
        found: u32,
        /// What §4.5.1's formula gives.
        expected: u32,
    },
    /// A section's file range runs past the end of the file, which §4.1's
    /// clamp policy forbids.
    SectionFileRange {
        /// The section's index.
        section: u32,
        /// `file_off + file_size`, or `u64::MAX` when that overflowed.
        end: u64,
    },
    /// `Section::entropy_q` is not the coverage-weighted mean of the
    /// `EntropyCurve` windows over the section's file range (§3.3) — there is
    /// exactly one entropy rule, and §7.3.4 shares it.
    SectionEntropy {
        /// The section's index.
        section: u32,
        /// The value found.
        found: u16,
        /// `EntropyCurve::mean_q` over the section's file range.
        expected: u16,
    },
    /// A `TextureRun` covers a section that is not executable (§3.5).
    TextureNotExecutable {
        /// The section's index.
        section: u32,
    },
    /// A `TextureRun`'s `start_va` is not its section's VA (§3.5).
    TextureStartVa {
        /// The section's index.
        section: u32,
        /// The value found.
        found: u64,
        /// The section's `va`.
        expected: u64,
    },
    /// A `TextureRun`'s span count is not `ceil(min(vsize, file_size) / 256)`
    /// (§3.5).
    TextureSpanCount {
        /// The section's index.
        section: u32,
        /// The value found.
        found: u32,
        /// `TextureRun::span_count_for(section.mapped_len())`.
        expected: u32,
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
            FinalizeError::Duplicate { collection, key, position } => write!(
                f,
                "{collection}: element {position} repeats the {key} of element {} — \
                 the schema carries exactly one record per key",
                position.saturating_sub(1)
            ),
            FinalizeError::NameTooLong { field, len, cap } => write!(
                f,
                "{field}: {len} bytes exceeds the {cap}-byte name cap (§3.3); middle-truncate it"
            ),
            FinalizeError::CapExceeded { collection, len, cap } => {
                write!(f, "{collection}: {len} elements exceeds the cap of {cap}")
            }
            FinalizeError::SectionClassTally {
                section,
                found,
                expected,
            } => write!(
                f,
                "container.sections[{section}].class_tally sums to {found}, but the section's \
                 file range is {expected} bytes (§3.3)"
            ),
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
            FinalizeError::EntropyWindow { found, expected } => write!(
                f,
                "bytes.entropy.window is {found}, but §3.4's rule gives {expected} for this file"
            ),
            FinalizeError::EntropyWindowCount { found, expected } => write!(
                f,
                "bytes.entropy.values_q holds {found} windows, but §3.4's geometry gives {expected}"
            ),
            FinalizeError::ValueCurveWindow { found, expected } => write!(
                f,
                "bytes.value_curve.window is {found}, but §3.4.1's rule gives {expected} for this file"
            ),
            FinalizeError::ValueCurveWindowCount { found, expected } => write!(
                f,
                "bytes.value_curve holds {found} windows, but §3.4.1's geometry gives {expected} \
                 (the packed field is exactly two bytes per window)"
            ),
            FinalizeError::TrigramStride { found, expected } => write!(
                f,
                "bytes.trigram.stride is {found}, but §3.4's rule gives {expected} for this file"
            ),
            FinalizeError::TrigramPointCount { found, expected } => write!(
                f,
                "bytes.trigram holds {found} points, but §3.4's sampling rule yields {expected}"
            ),
            FinalizeError::RelocBucketBytes { found } => write!(
                f,
                "container.relocs.bucket_bytes is {found}; §3.3 doubles a power of two from {RELOC_BUCKET_MIN_BYTES}"
            ),
            FinalizeError::RelocBucketCount { found, cap } => write!(
                f,
                "container.relocs: {found} buckets exceeds the {cap} §3.3's doubling rule holds to"
            ),
            FinalizeError::SegmentFileRange { segment, end } => write!(
                f,
                "container.segments[{segment}]: file range ends at {end}, past the file (§3.3 clamps it)"
            ),
            FinalizeError::Cyclomatic {
                function,
                found,
                expected,
            } => write!(
                f,
                "code.functions[{function}].cyclomatic is {found}, but §4.5.1's \
                 max(1, cfg_edges − basic_blocks + 2) gives {expected}"
            ),
            FinalizeError::SectionFileRange { section, end } => write!(
                f,
                "container.sections[{section}]: file range ends at {end}, past the file (§4.1 clamps it)"
            ),
            FinalizeError::SectionEntropy { section, found, expected } => write!(
                f,
                "container.sections[{section}].entropy_q is {found}, but the coverage-weighted \
                 mean over its file range is {expected} (§3.3)"
            ),
            FinalizeError::TextureNotExecutable { section } => write!(
                f,
                "code.texture: a run covers container.sections[{section}], which is not executable (§3.5)"
            ),
            FinalizeError::TextureStartVa { section, found, expected } => write!(
                f,
                "code.texture: the run for section {section} starts at {found}, expected the section VA {expected} (§3.5)"
            ),
            FinalizeError::TextureSpanCount { section, found, expected } => write!(
                f,
                "code.texture: the run for section {section} has {found} spans, expected {expected} (§3.5)"
            ),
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
        // 0. Canonicalize names first: §3.3 caps them, and they are sort keys,
        //    so a name truncated after the sort would order by a string the
        //    sidecar does not contain. Applying the cap here rather than in
        //    each producer keeps one truncation in the tree (§3.3) and means a
        //    producer that hands over a 40 KiB mangled symbol gets a correct
        //    sidecar rather than an exit-4 panic.
        self.canonicalize_names();

        // 1. Sort the indexed collections and assign post-sort indices, keeping
        //    the provisional → final maps for the cross-reference rewrite.
        self.container.sections.sort_by(Section::canonical_cmp);
        let sections = reindex(
            &mut self.container.sections,
            "container.sections",
            |section| section.index,
            |section, index| section.index = index,
        )?;

        // Segments are capped like every other list, and for the same reason:
        // a cap without a truncation turns a parseable input into exit 4. The
        // `u16` `e_phnum` is not the bound it looks like — ELF's `PN_XNUM`
        // escape moves the count into section 0's `sh_info`, a `u32`, and the
        // pinned `object` reader follows it, so 65,537 program headers fit in
        // a 3.5 MB file. Nothing cross-references a segment, so the tail can
        // simply go; truncating before `reindex` keeps the indices contiguous.
        self.container.segments.sort_by(Segment::canonical_cmp);
        if let Some(dropped) = truncate_to(&mut self.container.segments, MAX_SEGMENTS) {
            self.warnings.push(Warning::new(
                WarningCode::SegmentCountCapReached,
                format!("{dropped} segments past the cap of {MAX_SEGMENTS} dropped"),
            ));
        }
        reindex(
            &mut self.container.segments,
            "container.segments",
            |segment| segment.index,
            |segment, index| segment.index = index,
        )?;

        // Imports are one record per symbol (§3.3). Truncation is
        // collision-resistant but not injective, and a malformed import table
        // can list one symbol twice, so two records can arrive carrying the
        // same (library, symbol) — indistinguishable in the sidecar, and
        // therefore one import. They are merged rather than rejected: §9.1
        // says degrade, warn and continue, and blaming the user's binary for a
        // truncation this tool performed would be exit 4 for an input error.
        // `call_count` is recomputed from the edge list below, so the survivor
        // ends up with the merged call sites by construction.
        self.container.imports.sort_by(Import::canonical_cmp);
        let ImportMerge {
            map: imports,
            merged: merged_imports,
            dropped: dropped_imports,
        } = merge_imports(&mut self.container.imports)?;
        if merged_imports > 0 {
            let plural = if merged_imports == 1 { "" } else { "s" };
            self.warnings.push(Warning::new(
                WarningCode::ImportsMerged,
                format!(
                    "{merged_imports} duplicate (library, symbol) import record{plural} merged"
                ),
            ));
        }
        if dropped_imports > 0 {
            self.warnings.push(Warning::new(
                WarningCode::ImportCountCapReached,
                format!("{dropped_imports} imports past the cap of {MAX_IMPORTS} dropped"),
            ));
        }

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
        // A thunk whose import the cap dropped has nothing left to point at,
        // so it goes with it; an edge to a dropped import becomes `Unknown`,
        // which is the variant for a callee this analysis cannot name.
        let mut orphaned_thunks = 0usize;
        let mut kept_thunks = Vec::with_capacity(self.code.thunks.len());
        for mut thunk in core::mem::take(&mut self.code.thunks) {
            match remap_optional(&imports, thunk.import, "code.thunks[].import")? {
                Some(index) => {
                    thunk.import = index;
                    kept_thunks.push(thunk);
                }
                None => orphaned_thunks += 1,
            }
        }
        self.code.thunks = kept_thunks;
        for edge in &mut self.code.call_edges {
            edge.from = remap(&functions, edge.from, "code.call_edges[].from")?;
            edge.to = match edge.to {
                CallTarget::Function(old) => {
                    CallTarget::Function(remap(&functions, old, "code.call_edges[].to")?)
                }
                CallTarget::Import(old) => {
                    match remap_optional(&imports, old, "code.call_edges[].to")? {
                        Some(index) => CallTarget::Import(index),
                        None => CallTarget::Unknown,
                    }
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
        // Merging two imports remaps both onto one survivor, so two edges that
        // named them separately — typically from *one* caller, since two
        // instantiations of a template are usually called from the same
        // function — become one `(from, to)` pair. Coalescing them by summing
        // is not a patch over the merge: §4.5.3 defines a `CallEdge` as call
        // sites already aggregated into a `(from, to)` pair with a count, so
        // the sum is what that pair means. Dropping an import past the cap has
        // the same effect one step later — every edge to a dropped import
        // becomes `(from, Unknown)`, and one caller can reach several — so it
        // takes the same treatment. This runs only when the tool itself
        // collapsed targets, so a producer that ships genuinely duplicated
        // edges is still a producer bug and `verify()` still says so.
        if merged_imports > 0 || dropped_imports > 0 {
            coalesce_call_edges(&mut self.code.call_edges);
        }
        self.code.thunks.sort_by(Thunk::canonical_cmp);
        self.code.texture.runs.sort_by(TextureRun::canonical_cmp);

        // The container's own tables scale with the input, so the three lists
        // that mirror them are capped in canonical order (§3.3, §3.5) — the
        // safety net under the producers' own selection, the same shape as the
        // name cap at step 0.
        if let Some(dropped) = truncate_to(&mut self.container.exports, MAX_EXPORTS) {
            self.warnings.push(Warning::new(
                WarningCode::ExportCountCapReached,
                format!("{dropped} exports past the cap of {MAX_EXPORTS} dropped"),
            ));
        }
        let capped_thunks = truncate_to(&mut self.code.thunks, MAX_THUNKS).unwrap_or(0);
        let lost_thunks = capped_thunks + orphaned_thunks;
        if lost_thunks > 0 {
            self.warnings.push(Warning::new(
                WarningCode::ThunkCountCapReached,
                format!(
                    "{lost_thunks} thunks dropped: {capped_thunks} past the cap of {MAX_THUNKS}, \
                     {orphaned_thunks} whose import was capped"
                ),
            ));
        }

        self.warnings.sort_by(Warning::canonical_cmp);
        // Warnings are capped last, since every other step can add one. The
        // marker replaces the last surviving record rather than being appended
        // past the cap, so the bound holds including itself.
        if self.warnings.len() > MAX_WARNINGS {
            let dropped = self.warnings.len() - MAX_WARNINGS + 1;
            self.warnings.truncate(MAX_WARNINGS - 1);
            self.warnings.push(Warning::new(
                WarningCode::WarningCountCapReached,
                format!("{dropped} warnings past the cap of {MAX_WARNINGS} dropped"),
            ));
            self.warnings.sort_by(Warning::canonical_cmp);
        }
        // `seeds_used` is a set of the seed sources that fired: sorting by
        // enum rank (§3.9) and deduplicating is what makes it canonical.
        let seeds = &mut self.identity.discovery.seeds_used;
        seeds.sort_unstable();
        seeds.dedup();

        // 4. Recompute the aggregates that depend on final indices.
        self.recompute_aggregates()?;

        // Verify *before* marking the value finalized (§3.9): a value that
        // failed verification has not been finalized, and a caller who fixes
        // the violation and calls `finalize()` must get the real panic rather
        // than the "runs exactly once" debug assert.
        self.verify()?;
        self.finalized = true;
        Ok(())
    }

    /// §3.9 step 1 — apply the §3.3 name cap with the one shared truncation.
    ///
    /// Producers may hand over whatever the container gave them; the schema
    /// bounds what it stores. `StringRef::text` is deliberately not touched
    /// here: §4.7 truncates it as part of escaping, at its own 64-byte cap,
    /// and re-truncating an escape sequence would cut `\xNN` in half.
    fn canonicalize_names(&mut self) {
        cap_name(&mut self.input.filename);
        for section in &mut self.container.sections {
            cap_name(&mut section.name);
        }
        for import in &mut self.container.imports {
            cap_name(&mut import.library);
            cap_name(&mut import.symbol);
        }
        for export in &mut self.container.exports {
            cap_name(&mut export.name);
        }
        for function in &mut self.code.functions {
            if let Some(name) = &mut function.name {
                cap_name(name);
            }
        }
        for warning in &mut self.warnings {
            cap_name(&mut warning.detail);
        }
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
        self.verify_container()?;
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
        cap(
            "container.segments",
            self.container.segments.len(),
            MAX_SEGMENTS,
        )?;
        cap(
            "container.imports",
            self.container.imports.len(),
            MAX_IMPORTS,
        )?;
        cap(
            "container.exports",
            self.container.exports.len(),
            MAX_EXPORTS,
        )?;
        cap("code.thunks", self.code.thunks.len(), MAX_THUNKS)?;
        cap("warnings", self.warnings.len(), MAX_WARNINGS)?;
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

        // Names are the one dimension that does not scale with a counted
        // collection, so §3.3 caps them too — an uncapped name would make
        // "bounded by construction" (§12.4) false all by itself.
        name("input.filename", &self.input.filename)?;
        for section in &self.container.sections {
            name("container.sections[].name", &section.name)?;
        }
        for import in &self.container.imports {
            name("container.imports[].library", &import.library)?;
            name("container.imports[].symbol", &import.symbol)?;
        }
        for export in &self.container.exports {
            name("container.exports[].name", &export.name)?;
        }
        for string in &self.container.strings.sample {
            if string.text.len() > STRING_TEXT_MAX_BYTES {
                return Err(FinalizeError::NameTooLong {
                    field: "container.strings.sample[].text",
                    len: string.text.len(),
                    cap: STRING_TEXT_MAX_BYTES,
                });
            }
        }
        for function in &self.code.functions {
            if let Some(symbol) = &function.name {
                name("code.functions[].name", symbol)?;
            }
        }
        for warning in &self.warnings {
            name("warnings[].detail", &warning.detail)?;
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

        // Keys the schema requires to identify exactly one record. Everywhere
        // else, two elements that tie under `canonical_cmp` are byte-identical
        // and therefore interchangeable — a hostile container really can
        // declare the same section twice, and §9.1 says degrade, warn,
        // continue. These four are different: a repeat is arithmetically
        // wrong, not merely redundant.
        //
        //   imports      — one record per imported symbol carrying that
        //                  symbol's aggregated in-degree (§3.3); `finalize()`
        //                  merges duplicates rather than rejecting them, so
        //                  this is that merge's post-condition and the guard
        //                  for a sidecar that arrived from somewhere else
        //   functions    — first-claim byte ownership gives one function per
        //                  entry VA (§4.4.2)
        //   call_edges   — §4.5.3 aggregates call sites into one record per
        //                  (from, to); a repeat double-counts in §3.9 step 3
        //   texture.runs — "one per executable section" (§3.5)
        check_unique(
            "container.imports",
            "(library, symbol)",
            &self.container.imports,
            |a, b| a.library == b.library && a.symbol == b.symbol,
        )?;
        check_unique(
            "code.functions",
            "entry_va",
            &self.code.functions,
            |a, b| a.entry_va == b.entry_va,
        )?;
        check_unique(
            "code.call_edges",
            "(from, to)",
            &self.code.call_edges,
            |a, b| a.from == b.from && a.to == b.to,
        )?;
        check_unique(
            "code.texture.runs",
            "section",
            &self.code.texture.runs,
            |a, b| a.section == b.section,
        )?;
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
            covered = covered.saturating_add(u64::from(run.len));
        }
        if covered != self.input.file_size {
            return Err(FinalizeError::ClassMapCoverage {
                covered,
                file_size: self.input.file_size,
            });
        }

        // The digram grid is dense, always. The fused byte pass fills it for
        // every input — it needs no container, so even `--raw-salvage` (§4.10)
        // produces one — which makes an absent grid a producer bug rather than
        // a degraded state, and keeps §7.2.6's digram-rose fallback total.
        if let Err(error) = self.bytes.digram.counts() {
            // A length mismatch is the schema's own invariant, so it gets the
            // schema's own error; bad base64 stays a codec error.
            return Err(match error {
                CodecError::Length { found, .. } => FinalizeError::DigramLength { found },
                other => FinalizeError::Codec(other),
            });
        }
        // The trigram cloud's sampling geometry is derived the same way, and
        // a stride of zero (which §3.4's `max(1, …)` cannot produce) would
        // collapse every point onto offset 0 for a consumer reconstructing
        // offsets from it.
        let points = self.bytes.trigram.points()?;
        let expected_stride = TrigramCloud::stride_for(self.input.file_size);
        if self.bytes.trigram.stride != expected_stride {
            return Err(FinalizeError::TrigramStride {
                found: self.bytes.trigram.stride,
                expected: expected_stride,
            });
        }
        let expected_points = TrigramCloud::point_count_for(self.input.file_size);
        if points.len() as u64 != expected_points {
            return Err(FinalizeError::TrigramPointCount {
                found: points.len(),
                expected: expected_points,
            });
        }

        // The entropy curve's geometry is derived from `file_size` by §3.4's
        // rule, and both entropy consumers reconstruct window extents from it
        // (§3.3, §7.3.4). A curve that does not match the rule silently
        // reattributes the file's tail to one window, so it is checked rather
        // than trusted.
        let expected_window = EntropyCurve::window_size_for(self.input.file_size);
        if self.bytes.entropy.window != expected_window {
            return Err(FinalizeError::EntropyWindow {
                found: self.bytes.entropy.window,
                expected: expected_window,
            });
        }
        let expected_windows = EntropyCurve::window_count_for(self.input.file_size);
        if self.bytes.entropy.values_q.len() as u64 != expected_windows {
            return Err(FinalizeError::EntropyWindowCount {
                found: self.bytes.entropy.values_q.len(),
                expected: expected_windows,
            });
        }

        for &value in &self.bytes.entropy.values_q {
            if value > ENTROPY_Q_MAX {
                return Err(FinalizeError::EntropyOutOfRange {
                    field: "bytes.entropy.values_q",
                    value,
                });
            }
        }

        // The value curve's geometry is checked for the same reason and in the
        // same shape (§3.4.1, §3.9): the window rule is `file_size`'s, the
        // packed field is exactly two bytes per window, and both plates and
        // `ValueCurve::window_range` reconstruct window extents from the pair.
        let expected_value_window = ValueCurve::window_size_for(self.input.file_size);
        if self.bytes.value_curve.window != expected_value_window {
            return Err(FinalizeError::ValueCurveWindow {
                found: self.bytes.value_curve.window,
                expected: expected_value_window,
            });
        }
        // The pairs are decoded here rather than counted through
        // `ValueCurve::len`, which is O(1) on the encoded length and by design
        // does not validate the payload (§3.8's alphabet). This is the one
        // place that must: a sidecar that arrived from somewhere else is
        // rejected before a consumer sees it, and the decode fails outright on
        // an odd length — so comparing the pair count against the window count
        // is §3.9's "packed length is exactly twice its window count", stated
        // once.
        let value_windows = self.bytes.value_curve.values()?.len();
        let expected_value_windows = ValueCurve::window_count_for(self.input.file_size);
        if value_windows as u64 != expected_value_windows {
            return Err(FinalizeError::ValueCurveWindowCount {
                found: value_windows,
                expected: expected_value_windows,
            });
        }
        // §3.9 also asks for "no `mad2` exceeds 255". That check is **not**
        // written here, and its absence is the correction rather than an
        // omission: the codec decodes `mad2` as a `u8`, so the bound is
        // structural — there is no value a sidecar could carry that the check
        // would reject, and a runtime comparison against 255 would be a branch
        // that can never be taken pretending to be an invariant. The bound
        // itself is real and proved where a proof belongs, in
        // `ValueCurve::window_values`'s own tests: the maximum over every
        // window that can exist is exactly 255, reached by `n = 2, {0, 255}`,
        // and §3.4.1's `min(255, …)` never binds. The producer keeps that
        // clamp; nothing asserts 256.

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

    /// Container invariants that depend on the byte tier or on `file_size`
    /// (§3.3, §4.1).
    fn verify_container(&self) -> Result<(), FinalizeError> {
        // §3.3's bucket width is 4,096 doubled until the span fits, so it is a
        // power of two at or above that floor — and never zero, which a
        // consumer bucketing a VA would divide by.
        let bucket_bytes = self.container.relocs.bucket_bytes;
        if bucket_bytes < RELOC_BUCKET_MIN_BYTES || !bucket_bytes.is_power_of_two() {
            return Err(FinalizeError::RelocBucketBytes {
                found: bucket_bytes,
            });
        }
        let buckets = self.container.relocs.counts()?.len();
        if buckets as u64 > MAX_RELOC_BUCKETS {
            return Err(FinalizeError::RelocBucketCount {
                found: buckets,
                cap: MAX_RELOC_BUCKETS,
            });
        }

        for section in &self.container.sections {
            // §4.1 clamps section file ranges to the file, so a range past EOF
            // is a producer that skipped the clamp — and it is what makes the
            // §4.8 translation helpers safe to use on a verified value.
            let end = section
                .file_range_end()
                .ok_or(FinalizeError::SectionFileRange {
                    section: section.index,
                    end: u64::MAX,
                })?;
            if end > self.input.file_size {
                return Err(FinalizeError::SectionFileRange {
                    section: section.index,
                    end,
                });
            }
            // §3.3 defines `entropy_q` as the coverage-weighted mean over the
            // windows overlapping this range — the same rule as §7.3.4, "no
            // second entropy pass". Checking it here is what makes that one
            // rule, rather than two that happen to agree today.
            let expected = self
                .bytes
                .entropy
                .mean_q(self.input.file_size, section.file_off, end)
                .unwrap_or(0);
            if section.entropy_q != expected {
                return Err(FinalizeError::SectionEntropy {
                    section: section.index,
                    found: section.entropy_q,
                    expected,
                });
            }
            // §3.3's `class_tally` is "bytes per ByteClass within this
            // section's file range", so the thirteen lanes partition that
            // range and sum to exactly its length. Checked for the same reason
            // `entropy_q` is: a producer that gets it wrong draws a wrong
            // ring-1 histogram rather than failing, and §4.6 computes the
            // tally in the same sweep as the class map — one sweep, one
            // invariant, checked here rather than trusted.
            let tally: u64 = section
                .class_tally
                .iter()
                .fold(0u64, |sum, lane| sum.saturating_add(*lane));
            if tally != section.file_size {
                return Err(FinalizeError::SectionClassTally {
                    section: section.index,
                    found: tally,
                    expected: section.file_size,
                });
            }
        }

        // §3.3 clamps `Segment::file_size` "like Section.file_size", so the
        // same bound applies — the one member of this family that the previous
        // round left unchecked.
        for segment in &self.container.segments {
            let end = segment
                .file_range_end()
                .ok_or(FinalizeError::SegmentFileRange {
                    segment: segment.index,
                    end: u64::MAX,
                })?;
            if end > self.input.file_size {
                return Err(FinalizeError::SegmentFileRange {
                    segment: segment.index,
                    end,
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
                total = total.saturating_add(len);
            }
            // §4.5.1's closed form, through the one implementation of it the
            // producer also calls (`Function::cyclomatic_for`).
            let expected = Function::cyclomatic_for(function.cfg_edges, function.basic_blocks);
            if function.cyclomatic != expected {
                return Err(FinalizeError::Cyclomatic {
                    function: function.index,
                    found: function.cyclomatic,
                    expected,
                });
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
            // §3.5 derives a run's whole geometry from its section: one run
            // per executable section, starting at the section VA, with
            // `ceil(min(vsize, file_size) / 256)` spans. Ring 3 places every
            // hatch from those three numbers (§7.2.3), so a run that disagrees
            // with its section draws code texture over the wrong addresses.
            let section = self.container.sections.get(run.section as usize).ok_or(
                FinalizeError::DanglingReference {
                    reference: "code.texture.runs[].section",
                    index: run.section,
                },
            )?;
            if !section.is_executable() {
                return Err(FinalizeError::TextureNotExecutable {
                    section: run.section,
                });
            }
            if run.start_va != section.va {
                return Err(FinalizeError::TextureStartVa {
                    section: run.section,
                    found: run.start_va,
                    expected: section.va,
                });
            }
            let expected = TextureRun::span_count_for(section.mapped_len());
            if run.count != expected {
                return Err(FinalizeError::TextureSpanCount {
                    section: run.section,
                    found: run.count,
                    expected,
                });
            }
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

/// Fold adjacent call edges that share a `(from, to)` into one record, summing
/// their counts (§4.5.3).
///
/// The input must already be in canonical order, so equal keys are adjacent.
/// The result stays sorted: the surviving keys are strictly increasing, so
/// `CallEdge::canonical_cmp`'s `count` tie-break never decides.
fn coalesce_call_edges(edges: &mut Vec<CallEdge>) {
    let mut coalesced: Vec<CallEdge> = Vec::with_capacity(edges.len());
    for edge in core::mem::take(edges) {
        match coalesced.last_mut() {
            Some(last) if last.from == edge.from && last.to == edge.to => {
                last.count = last.count.saturating_add(edge.count);
            }
            _ => coalesced.push(edge),
        }
    }
    *edges = coalesced;
}

/// Truncate one name to the §3.3 cap, in place and only when it is over.
fn cap_name(name: &mut String) {
    if name.len() > SYMBOL_NAME_MAX_BYTES {
        *name = truncate_middle(name, SYMBOL_NAME_MAX_BYTES).into_owned();
    }
}

/// What [`merge_imports`] did to the import list.
#[derive(Debug)]
struct ImportMerge {
    /// Provisional → final index; `None` where the record did not survive the
    /// §3.3 count cap, so its references have to go somewhere else.
    map: BTreeMap<u32, Option<u32>>,
    /// Records folded into an earlier one because they were indistinguishable.
    merged: usize,
    /// Records dropped past [`MAX_IMPORTS`].
    dropped: usize,
}

/// Collapse imports that share a `(library, symbol)` into one record, drop
/// everything past [`MAX_IMPORTS`], and assign post-merge indices.
///
/// The returned map is many-to-one across a merge — a `Thunk` or `CallEdge`
/// naming either provisional index lands on the survivor — and maps a dropped
/// import to `None`, which is how the caller knows to drop its thunks and
/// retarget its edges to `CallTarget::Unknown`. The two counts are what
/// `finalize()` warns about (§3.3).
fn merge_imports(imports: &mut Vec<Import>) -> Result<ImportMerge, FinalizeError> {
    let mut map: BTreeMap<u32, Option<u32>> = BTreeMap::new();
    let mut kept: Vec<Import> = Vec::with_capacity(imports.len());
    let mut merged = 0usize;
    let mut dropped = 0usize;

    for import in core::mem::take(imports) {
        let provisional = import.index;
        let position = match kept.last() {
            Some(last) if last.library == import.library && last.symbol == import.symbol => {
                merged += 1;
                Some(kept.len() - 1)
            }
            // Past the cap the record does not survive, and neither do the
            // references to it (§3.3): the canonical order *is* the selection
            // rule, so this keeps the first `MAX_IMPORTS` of it.
            _ if kept.len() >= MAX_IMPORTS => {
                dropped += 1;
                None
            }
            _ => {
                kept.push(import);
                Some(kept.len() - 1)
            }
        };
        let final_index = position.map(|position| u32::try_from(position).unwrap_or(u32::MAX));
        if map.insert(provisional, final_index).is_some() {
            return Err(FinalizeError::DuplicateProvisionalIndex {
                collection: "container.imports",
                index: provisional,
            });
        }
    }

    for (position, import) in kept.iter_mut().enumerate() {
        import.index = u32::try_from(position).unwrap_or(u32::MAX);
    }
    *imports = kept;
    Ok(ImportMerge {
        map,
        merged,
        dropped,
    })
}

/// Truncate `items` to `cap`, reporting how many were dropped — `None` when the
/// cap did not bind, so the caller only warns when something was lost.
fn truncate_to<T>(items: &mut Vec<T>, cap: usize) -> Option<usize> {
    let dropped = items
        .len()
        .checked_sub(cap)
        .filter(|dropped| *dropped > 0)?;
    items.truncate(cap);
    Some(dropped)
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

/// [`remap`] against a map whose entries may be `None` — the target existed but
/// did not survive a cap. A missing *key* is still a dangling reference.
fn remap_optional(
    map: &BTreeMap<u32, Option<u32>>,
    provisional: u32,
    reference: &'static str,
) -> Result<Option<u32>, FinalizeError> {
    map.get(&provisional)
        .copied()
        .ok_or(FinalizeError::DanglingReference {
            reference,
            index: provisional,
        })
}

fn name(field: &'static str, value: &str) -> Result<(), FinalizeError> {
    if value.len() > SYMBOL_NAME_MAX_BYTES {
        return Err(FinalizeError::NameTooLong {
            field,
            len: value.len(),
            cap: SYMBOL_NAME_MAX_BYTES,
        });
    }
    Ok(())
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

/// Reject two adjacent elements sharing a key the schema requires to identify
/// exactly one record. Runs after the canonical sort, so adjacency is enough.
fn check_unique<T, F>(
    collection: &'static str,
    key: &'static str,
    items: &[T],
    same_key: F,
) -> Result<(), FinalizeError>
where
    F: Fn(&T, &T) -> bool,
{
    if let Some(position) = items
        .windows(2)
        .position(|pair| same_key(&pair[0], &pair[1]))
    {
        return Err(FinalizeError::Duplicate {
            collection,
            key,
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
