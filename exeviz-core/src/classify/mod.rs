//! Semantic classification (design §4.6), the per-section tally (§3.3) and the
//! packer heuristic (§4.9).
//!
//! This stage answers one question for every byte of the file — *what is this
//! byte?* — and answers it exactly once, with §4.6's precedence:
//!
//! | rank | class | source |
//! |---|---|---|
//! | 1 | `Header` | [`ContainerParse::header_ranges`] |
//! | 2 | `Relocation`, `SymbolTable` | section kind (see below) |
//! | 3 | `ImportStub` | [`Discovered::thunk_extents`] — the stub bytes §4.4.2's seed-4 scan measured |
//! | 4 | `Code` | every other discovered function's claimed bytes (§4.4) |
//! | 5 | `AsciiString`, `Utf16String` | [`crate::strings`] (§4.7) |
//! | 6 | `ZeroRun`, `PadRun` | [`crate::bytepass`]'s runs (§4.2) |
//! | 7 | `HighEntropy` | entropy windows ≥ [`HIGH_ENTROPY_Q`] |
//! | 8 | `CodeUnclaimed` | executable sections |
//! | 9 | `Data` | every section and segment |
//! | 10 | `Overlay` | the whole file |
//!
//! The result is the gap-free, maximal RLE of §3.4 plus §3.3's per-section
//! `class_tally`, both produced by one sweep.
//!
//! # How the precedence is applied
//!
//! Not by painting a byte array ten times: a 194 MiB input would pay ten
//! passes over 194 MiB of scratch, and the scratch alone is most of §12.1's
//! memory headroom. Instead every source contributes **candidate spans**
//! (`spans.rs`), the candidates are merged in ascending file order, and a
//! single sweep keeps the live candidates in a small binary heap ordered by
//! rank. The byte at the cursor takes the class of the lowest-ranked live
//! candidate; the segment runs to the next event (a candidate starting or the
//! winner ending). Work is `O(spans · log overlap)` and memory is the number
//! of *overlapping* candidates, not the file size.
//!
//! Two rules §4.6 leaves open are decided here, and both are pure functions of
//! the content so that the sidecar stays a function of the input alone:
//!
//! * **Ties within one rank** — possible where two overlapping sections have
//!   different kinds (§4.1 keeps overlapping claims; the malformed corpus has
//!   them) — resolve to the **lower §3.6 discriminant**. Not "first section in
//!   §3.9 order", because that makes the class map depend on a sort key that
//!   is not in the map, and not "last writer wins", which is not a rule at
//!   all.
//! * **Which section kinds are metadata** — `Relocations` is
//!   `Relocation`; `Symbols`, `Strings` and `DebugInfo` are `SymbolTable`,
//!   which §3.6 defines as "symbol/debug metadata bytes". Including string
//!   tables is deliberate: `.strtab`/`.dynstr`/`.shstrtab` exist only to name
//!   symbols and sections, and leaving them to the string scanner shreds one
//!   contiguous metadata blob into alternating `AsciiString` and `Data` runs:
//!   measured both ways, the class map grows from 10,702 to 14,612 runs on
//!   `/usr/bin/bash` (+37%) and from 3,281 to 3,582 on `/usr/bin/ls` (+9%),
//!   for no information a reader of `Section::class_tally` did not already
//!   have. The cost is that ELF's `.interp` (one path, 28 bytes, kind
//!   `Strings`) is tallied as metadata rather than as a string.
//!
//!   That cost is **accepted, not overlooked**. The three ways out are all
//!   worse than 28 bytes: a name-driven exception puts file names back into
//!   the classifier, which §4.6 is written to avoid; re-roling `.interp` as
//!   `Rodata` in the parser makes `Section::kind` — what ring 1 colours by
//!   (§3.3) — say "read-only data" about the loader path, which is a second
//!   wrong answer; and giving it a `SectionRole` of its own needs a new
//!   `SectionKind` variant, i.e. a §3.3 schema change and a
//!   `FEATURES_FORMAT_VERSION` bump. `container.strings` counts the path
//!   either way, so only the class map is affected.
//!
//!   The kinds §4.6 rank 2 deliberately does **not** claim are `ImportTable`,
//!   `ExportTable` and `Resources`: §3.6 gives them no class of their own, and
//!   what they hold is better described by what it *is* — a PE `.edata` full
//!   of mangled export names classifies as `AsciiString` (measured: 207 KiB of
//!   the 229 KiB `.edata` in wine's `msvcp120_app.dll`), its thunk arrays as
//!   `Data`, and PLT/IAT stubs get `ImportStub` from rank 3 rather than from a
//!   section kind.
//!
//! # Bounded work
//!
//! Every span source is bounded before it gets here: the schema caps
//! functions, ranges, sections and segments; the string scanner caps its span
//! list ([`MAX_STRING_SPANS`](crate::strings::MAX_STRING_SPANS)); the entropy
//! curve is ~4,096 windows by §3.4's rule. The byte pass's runs are the one
//! list bounded only by `file_size / 16`, which is also the bound on the class
//! map itself (§12.4's honest exception), and they are **borrowed** rather
//! than copied. The sweep itself performs one iteration per event, and every
//! iteration emits at least one byte, so it is bounded by both the span count
//! and the file size.

mod packer;
mod spans;

#[cfg(test)]
mod tests;

use std::cmp::Reverse;
use std::collections::BinaryHeap;

pub use packer::check as packer_check;

use crate::bytepass::ByteRun;
use crate::container::{ContainerParse, SectionRole, PERM_X};
use crate::discovery::image::ImageView;
use crate::discovery::Discovered;
use crate::features::limits::{BYTE_CLASS_COUNT, HIGH_ENTROPY_Q};
use crate::features::{ByteClass, ClassMap, ClassMapBuilder, EntropyCurve};
use crate::strings::StringSpan;

use spans::{rank, Span, SpanStream};

/// Everything §4.6 produces.
///
/// No warnings: every dimension this stage touches is bounded by a cap its
/// *producer* already applied and reported (the string-span cap in §4.7, the
/// schema's section, function and range caps), so there is nothing left for
/// the classifier itself to refuse. §4.9's warning is
/// [`packer_check`]'s, and the analysis stage collects it separately.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Classification {
    /// §3.4's gap-free, maximal RLE over the whole file.
    pub class_map: ClassMap,
    /// §3.3's `class_tally`, one entry per section **in parse order** — the
    /// provisional order the analysis stage maps into the schema, which
    /// `finalize()` then sorts (§3.9).
    pub tallies: Vec<[u64; BYTE_CLASS_COUNT]>,
    /// The whole-file histogram: bytes per class, summing to `file_size`.
    ///
    /// Not a schema field, and not what §4.9 reads — that heuristic measures
    /// mapped bytes and entropy windows directly, for the reason its own docs
    /// give. This is here because the sweep has the numbers anyway: the unit
    /// tests assert against it, and recomputing it would mean decoding the RLE
    /// that was just encoded.
    pub totals: [u64; BYTE_CLASS_COUNT],
}

/// Classify every byte of `data` (§4.6).
///
/// The inputs are the four stages before it: the container parse (§4.1),
/// the byte pass's entropy curve and runs (§4.2), the discovered functions and
/// thunks (§4.4), and the string scan (§4.7). Nothing here re-reads the file
/// for content — the sweep is over intervals — so §12.2's "the fused byte pass
/// is the floor" survives this stage.
#[must_use]
pub fn run(
    parse: &ContainerParse,
    data: &[u8],
    entropy: &EntropyCurve,
    runs: &[ByteRun],
    strings: &[StringSpan],
    discovered: &Discovered,
) -> Classification {
    let file_size = data.len() as u64;
    let bounded = bounded_spans(parse, data, entropy, discovered, file_size);
    let queries = tally_queries(parse, file_size);
    let sweep = sweep(
        SpanStream::new(bounded, runs, strings, file_size),
        file_size,
        &queries,
    );
    Classification {
        class_map: sweep.class_map,
        tallies: tallies(parse, file_size, &queries, &sweep.snapshots),
        totals: sweep.totals,
    }
}

/// The §3.6 class a section's kind gives its bytes at §4.6 precedence 2, if
/// any.
///
/// See the module docs for why string tables are metadata here.
fn meta_class(role: SectionRole) -> Option<ByteClass> {
    match role {
        SectionRole::Relocations => Some(ByteClass::Relocation),
        SectionRole::Symbols | SectionRole::Strings | SectionRole::DebugInfo => {
            Some(ByteClass::SymbolTable)
        }
        _ => None,
    }
}

/// Collects candidate spans, in file space or in address space.
///
/// Two of §4.6's sources are address ranges — thunk stubs and claimed function
/// bytes — and turning those into file bytes is §4.8's inverse rule, which
/// [`ImageView`] owns. Holding the view, the scratch buffer and the output in
/// one place is what keeps that translation to a single call site.
struct SpanSink<'data> {
    out: Vec<Span>,
    view: ImageView<'data>,
    scratch: Vec<(u64, u64)>,
    file_size: u64,
}

impl<'data> SpanSink<'data> {
    fn new(parse: &ContainerParse, data: &'data [u8], file_size: u64) -> Self {
        SpanSink {
            out: Vec::new(),
            view: ImageView::build(parse, data),
            scratch: Vec::new(),
            file_size,
        }
    }

    /// A candidate over a file range.
    fn file(&mut self, start: u64, len: u64, rank: u8, class: ByteClass) {
        if let Some(span) = Span::new(start, len, rank, class, self.file_size) {
            self.out.push(span);
        }
    }

    /// A candidate over an address range, mapped through §4.8's inverse rule.
    fn address(&mut self, start_va: u64, len: u64, rank: u8, class: ByteClass) {
        self.scratch.clear();
        self.view
            .file_ranges_of(start_va, start_va.saturating_add(len), &mut self.scratch);
        for index in 0..self.scratch.len() {
            let (offset, len) = self.scratch[index];
            if let Some(span) = Span::new(offset, len, rank, class, self.file_size) {
                self.out.push(span);
            }
        }
    }

    /// The candidates, sorted by start — [`SpanStream`]'s precondition.
    fn finish(mut self) -> Vec<Span> {
        self.out.sort_unstable();
        self.out
    }
}

/// Every candidate span whose count is bounded by a schema cap, sorted by
/// start.
///
/// The two unbounded sources — zero/pad runs and string runs — are *not* here:
/// [`SpanStream`] merges them from the slices their producers already own.
fn bounded_spans(
    parse: &ContainerParse,
    data: &[u8],
    entropy: &EntropyCurve,
    discovered: &Discovered,
    file_size: u64,
) -> Vec<Span> {
    let mut sink = SpanSink::new(parse, data, file_size);

    // 1 — headers and their tables, as the parser reported them.
    for range in &parse.header_ranges {
        sink.file(range.start, range.len, rank::HEADER, ByteClass::Header);
    }

    // 2 — relocation and symbol/debug metadata, by section kind.
    for section in &parse.sections {
        if let Some(class) = meta_class(section.role) {
            sink.file(
                section.file.start,
                section.file.len,
                rank::SECTION_META,
                class,
            );
        }
    }

    // 3 — thunk stubs, whose extents §4.4.2's seed-4 scan established when it
    // decoded the jump (`Discovered::thunk_extents`). Not derived from "the
    // function starting at the stub address": a stub nothing calls never
    // becomes a function, only a descent barrier, and that is 96 of
    // `/usr/bin/ls`'s 98 `-fno-plt` jump stubs.
    for (va, len) in &discovered.thunk_extents {
        sink.address(*va, *len, rank::IMPORT_STUB, ByteClass::ImportStub);
    }

    // 4 — every byte discovery claimed for a function, phase 1 or phase 2
    // (§4.6 makes no distinction; §7.2.4's alpha does). The *exact* claimed
    // intervals, not the §4.4.5-capped `ranges`, which span gaps this function
    // does not own.
    for function in &discovered.functions {
        for (start_va, len) in function.claimed_ranges() {
            sink.address(*start_va, *len, rank::CODE, ByteClass::Code);
        }
    }

    // 7 — high-entropy windows (§3.6 class 8).
    for (index, value) in entropy.values_q.iter().enumerate() {
        if *value < HIGH_ENTROPY_Q {
            continue;
        }
        if let Some((start, end)) = entropy.window_range(index, file_size) {
            sink.file(
                start,
                end.saturating_sub(start),
                rank::HIGH_ENTROPY,
                ByteClass::HighEntropy,
            );
        }
    }

    // 8 and 9 — the executable and mapped baselines. Sections are the mapped
    // view where the container has a usable table and segments are the
    // fallback, which is the rule `ImageView::build` applies in address space;
    // applying a different one here would classify bytes discovery decoded as
    // `Data`.
    let sectioned = parse
        .sections
        .iter()
        .any(|section| section.vsize.min(section.file.len) > 0);
    for section in &parse.sections {
        if section.perms & PERM_X != 0 {
            sink.file(
                section.file.start,
                section.file.len,
                rank::CODE_UNCLAIMED,
                ByteClass::CodeUnclaimed,
            );
        }
        sink.file(
            section.file.start,
            section.file.len,
            rank::DATA,
            ByteClass::Data,
        );
    }
    for segment in &parse.segments {
        if !sectioned && segment.perms & PERM_X != 0 {
            sink.file(
                segment.file.start,
                segment.file.len,
                rank::CODE_UNCLAIMED,
                ByteClass::CodeUnclaimed,
            );
        }
        sink.file(
            segment.file.start,
            segment.file.len,
            rank::DATA,
            ByteClass::Data,
        );
    }

    // 10 — everything else is overlay, which is what makes the map total.
    sink.file(0, file_size, rank::OVERLAY, ByteClass::Overlay);

    sink.finish()
}

/// One live candidate in the sweep's heap.
///
/// Ordered so that the *best* candidate is the smallest: lowest rank first
/// (§4.6), then lowest §3.6 discriminant (the documented tie-break), then the
/// furthest end — which changes no output, since two live candidates with the
/// same rank and class produce the same class either way, but ends the segment
/// as late as possible and so costs fewer iterations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Active {
    rank: u8,
    class: u8,
    end: Reverse<u64>,
}

/// What the sweep produces.
#[derive(Debug)]
struct Sweep {
    class_map: ClassMap,
    totals: [u64; BYTE_CLASS_COUNT],
    /// The running per-class histogram at each query offset, in query order.
    snapshots: Vec<[u64; BYTE_CLASS_COUNT]>,
}

/// Walk the merged candidates once, emitting the winning class per byte.
fn sweep(mut stream: SpanStream<'_>, file_size: u64, queries: &[u64]) -> Sweep {
    let mut builder = ClassMapBuilder::new();
    let mut totals = [0u64; BYTE_CLASS_COUNT];
    let mut snapshots: Vec<[u64; BYTE_CLASS_COUNT]> = Vec::with_capacity(queries.len());
    let mut live: BinaryHeap<Reverse<Active>> = BinaryHeap::new();
    let mut pending = stream.next();
    let mut cursor = 0u64;

    while cursor < file_size {
        // Admit every candidate that has started; drop the ones that ended.
        while let Some(span) = pending {
            if span.start > cursor {
                break;
            }
            if span.end > cursor {
                live.push(Reverse(Active {
                    rank: span.rank,
                    class: span.class.as_u8(),
                    end: Reverse(span.end),
                }));
            }
            pending = stream.next();
        }
        while live
            .peek()
            .is_some_and(|Reverse(active)| active.end.0 <= cursor)
        {
            live.pop();
        }

        // The winner, and how far it holds. `Overlay` is the fallback the
        // §4.6 list ends with and the span at rank 10 always supplies it; the
        // `unwrap_or` is what keeps a future producer's arithmetic slip a
        // wrong class rather than a gap in a map §3.4 says has none.
        let (class, mut end) = match live.peek() {
            Some(Reverse(active)) => (
                ByteClass::from_u8(active.class).unwrap_or(ByteClass::Overlay),
                active.end.0.min(file_size),
            ),
            None => (ByteClass::Overlay, file_size),
        };
        if let Some(span) = pending {
            end = end.min(span.start);
        }
        // Every candidate starting at or before the cursor has been admitted
        // and every live one ends after it, so this holds; clamping makes the
        // loop terminate even if it ever stops holding.
        end = end.max(cursor.saturating_add(1)).min(file_size);

        // Snapshot the tally at every query offset this segment reaches, then
        // account for the segment itself.
        let index = class.index();
        while let Some(query) = queries.get(snapshots.len()).copied() {
            if query <= cursor {
                snapshots.push(totals);
            } else if query < end {
                let mut at = totals;
                at[index] = at[index].saturating_add(query - cursor);
                snapshots.push(at);
            } else {
                break;
            }
        }
        totals[index] = totals[index].saturating_add(end - cursor);
        builder.push(class, end - cursor);
        cursor = end;
    }

    // Queries at or past the end of the file see the whole histogram.
    while snapshots.len() < queries.len() {
        snapshots.push(totals);
    }

    Sweep {
        class_map: builder.finish(),
        totals,
        snapshots,
    }
}

/// The sorted, deduplicated file offsets the per-section tallies need: each
/// section's first and last-plus-one byte.
///
/// At most `2 × MAX_SECTIONS` offsets, so the snapshot table is ≤ 852 KiB
/// whatever the input — which is the point of taking snapshots at query
/// offsets instead of a prefix sum per run.
fn tally_queries(parse: &ContainerParse, file_size: u64) -> Vec<u64> {
    let mut queries: Vec<u64> = Vec::with_capacity(parse.sections.len() * 2);
    for section in &parse.sections {
        let (start, end) = section_range(section.file.start, section.file.len, file_size);
        queries.push(start);
        queries.push(end);
    }
    queries.sort_unstable();
    queries.dedup();
    queries
}

/// A section's file range, clamped into the file.
fn section_range(start: u64, len: u64, file_size: u64) -> (u64, u64) {
    let start = start.min(file_size);
    (start, start.saturating_add(len).min(file_size))
}

/// §3.3's `class_tally` per section: the histogram difference between the
/// section's two query offsets.
fn tallies(
    parse: &ContainerParse,
    file_size: u64,
    queries: &[u64],
    snapshots: &[[u64; BYTE_CLASS_COUNT]],
) -> Vec<[u64; BYTE_CLASS_COUNT]> {
    let zero = [0u64; BYTE_CLASS_COUNT];
    parse
        .sections
        .iter()
        .map(|section| {
            let (start, end) = section_range(section.file.start, section.file.len, file_size);
            let (Ok(first), Ok(last)) =
                (queries.binary_search(&start), queries.binary_search(&end))
            else {
                return zero;
            };
            let (Some(low), Some(high)) = (snapshots.get(first), snapshots.get(last)) else {
                return zero;
            };
            let mut tally = zero;
            for (index, slot) in tally.iter_mut().enumerate() {
                *slot = high[index].saturating_sub(low[index]);
            }
            tally
        })
        .collect()
}
