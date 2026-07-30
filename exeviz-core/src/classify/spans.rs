//! The candidate spans §4.6's precedence resolves, and the merge that feeds
//! them to the sweep in ascending file order.
//!
//! Each of §4.6's ten precedence levels contributes zero or more **candidate
//! spans**: a file interval that would carry a given class if nothing of
//! higher precedence covered it. The sweep in the parent module then walks
//! file offsets once and emits, for every byte, the candidate of lowest rank
//! covering it.
//!
//! # Why the sources are merged rather than concatenated
//!
//! Two of the ten scale with the input: the zero/pad runs (one per ≥ 16-byte
//! repeat, so up to `file_size / 16`) and the string runs (up to
//! `file_size / 7`). Copying either into one `Vec<Span>` would double the
//! memory the byte pass already spends holding the runs — 288 MiB for a
//! 194 MiB file of alternating 16-byte runs — for no reason: both lists are
//! *already* sorted by file offset, non-overlapping, and owned by an earlier
//! stage. [`SpanStream`] borrows them and merges on the fly, so the only span
//! list this module materializes is the bounded one (headers, sections,
//! functions, thunks and entropy windows — all capped by the schema).

use crate::bytepass::ByteRun;
use crate::features::ByteClass;
use crate::strings::StringSpan;

/// §4.6's precedence, as a rank: **lower wins**.
///
/// The numbers are the numbered list in §4.6, so a reader can check them
/// against the design line by line. They never reach the sidecar — the class
/// discriminants of §3.6 do — so this is an implementation order, not a wire
/// format.
pub(super) mod rank {
    /// 1. Container header and table ranges reported by the parser.
    pub(in super::super) const HEADER: u8 = 1;
    /// 2. `Relocation` / `SymbolTable`, section-kind driven.
    pub(in super::super) const SECTION_META: u8 = 2;
    /// 3. `ImportStub` — thunk byte ranges.
    pub(in super::super) const IMPORT_STUB: u8 = 3;
    /// 4. `Code` — bytes claimed by a discovered function.
    pub(in super::super) const CODE: u8 = 4;
    /// 5. `AsciiString` / `Utf16String` (§4.7).
    pub(in super::super) const STRING: u8 = 5;
    /// 6. `ZeroRun` / `PadRun` — runs ≥ 16 identical bytes.
    pub(in super::super) const RUN: u8 = 6;
    /// 7. `HighEntropy` — windows at or above 7.2 bits.
    pub(in super::super) const HIGH_ENTROPY: u8 = 7;
    /// 8. `CodeUnclaimed` — remaining bytes of executable sections.
    pub(in super::super) const CODE_UNCLAIMED: u8 = 8;
    /// 9. `Data` — remaining mapped bytes.
    pub(in super::super) const DATA: u8 = 9;
    /// 10. `Overlay` — bytes mapped by no section or segment.
    pub(in super::super) const OVERLAY: u8 = 10;
}

/// One candidate: `[start, end)` would be `class` at precedence `rank`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Span {
    /// First file offset covered.
    pub(super) start: u64,
    /// One past the last file offset covered.
    pub(super) end: u64,
    /// §4.6's precedence — lower wins.
    pub(super) rank: u8,
    /// The class these bytes take if this candidate wins.
    pub(super) class: ByteClass,
}

impl Span {
    /// A candidate clamped to `[0, file_size)`; `None` when nothing is left.
    ///
    /// Every producer's ranges are already inside the file — §4.1 clamps
    /// section and segment ranges, and the image view slices real bytes — so
    /// this is the belt to that brace, and the one place a hostile table
    /// cannot turn into a class map that over-covers the file (§3.4).
    pub(super) fn new(
        start: u64,
        len: u64,
        rank: u8,
        class: ByteClass,
        file_size: u64,
    ) -> Option<Span> {
        let start = start.min(file_size);
        let end = start.saturating_add(len).min(file_size);
        (end > start).then_some(Span {
            start,
            end,
            rank,
            class,
        })
    }
}

/// The three sorted span sources, merged in ascending `start` order.
///
/// `bounded` is drained in order (the caller sorts it); `runs` and `strings`
/// are borrowed from the byte pass and the string scanner, both of which
/// produce ascending, non-overlapping intervals by construction.
#[derive(Debug)]
pub(super) struct SpanStream<'a> {
    bounded: core::iter::Peekable<std::vec::IntoIter<Span>>,
    runs: core::slice::Iter<'a, ByteRun>,
    next_run: Option<Span>,
    strings: core::slice::Iter<'a, StringSpan>,
    next_string: Option<Span>,
    file_size: u64,
}

impl<'a> SpanStream<'a> {
    /// Merge the three sources. `bounded` must already be sorted by `start`.
    pub(super) fn new(
        bounded: Vec<Span>,
        runs: &'a [ByteRun],
        strings: &'a [StringSpan],
        file_size: u64,
    ) -> Self {
        let mut stream = SpanStream {
            bounded: bounded.into_iter().peekable(),
            runs: runs.iter(),
            next_run: None,
            strings: strings.iter(),
            next_string: None,
            file_size,
        };
        stream.next_run = stream.pull_run();
        stream.next_string = stream.pull_string();
        stream
    }

    fn pull_run(&mut self) -> Option<Span> {
        loop {
            let run = self.runs.next()?;
            if let Some(span) =
                Span::new(run.start, run.len, rank::RUN, run.class(), self.file_size)
            {
                return Some(span);
            }
        }
    }

    fn pull_string(&mut self) -> Option<Span> {
        loop {
            let string = self.strings.next()?;
            if let Some(span) = Span::new(
                string.start,
                string.len,
                rank::STRING,
                string.class(),
                self.file_size,
            ) {
                return Some(span);
            }
        }
    }
}

impl Iterator for SpanStream<'_> {
    type Item = Span;

    fn next(&mut self) -> Option<Span> {
        // Which source holds the earliest start? Ties go to the bounded list,
        // then runs, then strings — an arbitrary but fixed order, and one the
        // sweep cannot see: it admits every span starting at or before the
        // cursor before it decides anything.
        let bounded_start = self.bounded.peek().map(|span| span.start);
        let run_start = self.next_run.map(|span| span.start);
        let string_start = self.next_string.map(|span| span.start);
        let earliest = [bounded_start, run_start, string_start]
            .into_iter()
            .flatten()
            .min()?;
        if bounded_start == Some(earliest) {
            return self.bounded.next();
        }
        if run_start == Some(earliest) {
            let span = self.next_run.take();
            self.next_run = self.pull_run();
            return span;
        }
        let span = self.next_string.take();
        self.next_string = self.pull_string();
        span
    }
}
