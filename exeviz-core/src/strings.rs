//! The string scanner (design §4.7) and its deterministic sample (§3.3).
//!
//! One forward pass over the file finds every ASCII and UTF-16LE run the
//! schema counts, and produces three things at once:
//!
//! * [`StringSample`] — the exact totals plus the ≤ 512-entry sample §3.3
//!   carries, selected by (len desc, file_off asc).
//! * [`Scan::spans`] — the same runs as file intervals, which is §4.6's
//!   precedence-5 input (`AsciiString` / `Utf16String`).
//! * the two warnings a bounded scan can owe (§9.5).
//!
//! # What counts as a string
//!
//! §4.7 gives the rule in one sentence: "ASCII runs (≥ 6 printable bytes, NUL-
//! or boundary-terminated) and UTF-16LE runs (≥ 6 units of printable ASCII low
//! bytes with zero high bytes)". Three details it leaves open are decided
//! here, each because the alternative reading is measurably worse:
//!
//! * **Printable is `0x20..=0x7e`** — space through tilde, the C-locale
//!   `isprint` set, which is what `strings(1)` reports without
//!   `--include-all-whitespace`. Tabs and newlines are *not* printable here,
//!   so a run containing one is two runs; that keeps `total_count` comparable
//!   with the ground truth a reviewer can run.
//! * **"NUL- or boundary-terminated" is read as "terminated by a NUL, by any
//!   other non-printable byte, or by the end of the file"**. The strict
//!   reading — only a NUL or EOF ends a run — would drop every string a linker
//!   padded rather than terminated (PE resource tables, `SHF_MERGE|SHF_STRINGS`
//!   tails, length-prefixed blobs), classify those bytes as `Data`, and make
//!   the totals incomparable with `strings -t x`. NUL is named in §4.7 because
//!   C strings are the common case, not because it is the only terminator.
//! * **Runs never overlap.** At one offset at most one kind can match — a
//!   UTF-16LE run needs a NUL at `off + 1`, which caps the ASCII run there at
//!   one byte — so the only ambiguity is a UTF-16LE run that starts on the
//!   last byte of an ASCII run. The scan is greedy left to right: the
//!   earlier-starting run wins and the later one is not re-detected inside it.
//!   Non-overlap is what makes `total_bytes` a count of distinct file bytes
//!   and what keeps §4.6's precedence-5 spans consistent.
//!
//! # Bounded work, not just bounded output (§9.5, §12.2)
//!
//! Two dimensions here scale with the input, and both are bounded at the point
//! they are produced rather than after the fact:
//!
//! * **The sample.** A 200 MiB file of `"aaaaaa\0"` holds ~27 million runs;
//!   collecting them to sort and keep 512 is 27 million `StringRef`s of peak
//!   memory for 512 of output. The sample selector instead keeps a bounded
//!   `BTreeSet` of ≤ [`MAX_STRING_SAMPLE`] keys and evicts the worst on every
//!   insert, materializing the text of the survivors at the end.
//! * **The spans.** §4.6 needs one interval per detected run, and that list is
//!   as long as the run count. It is capped at [`MAX_STRING_SPANS`] in file
//!   order, with `BudgetExhausted`; past the cap a run is still counted in the
//!   totals and still eligible for the sample, it simply no longer paints the
//!   class map (those bytes fall through to a lower precedence). That cap is
//!   the one place where the class map deliberately under-reports strings.
//! * **The scan itself** is charged per byte examined against
//!   a byte budget that is a fixed multiple of the file size. The state machine below
//!   examines each byte at most three times, so the budget cannot fire — the
//!   `scan_stays_linear_on_adversarial_input` test asserts exactly that — and
//!   it exists so that a future change which makes the scan super-linear
//!   degrades into a warning instead of hanging on a hostile file.
//!
//! # This module is §2.4.2: a second pass over the file
//!
//! §12.2 says "**nothing else in the pipeline is allowed to re-read the whole
//! file**" — the fused byte pass (§4.2) is the floor. This scan re-reads it,
//! once. That is a **documented deviation** under the §2.4 mechanism, recorded
//! there as §2.4.2, and the short version is:
//!
//! * §4.10 requires the scanner to be separable from the byte pass: under
//!   `--raw-salvage` the two run as independent stages, and §4's stage list
//!   names them separately.
//! * Fusing it would put UTF-16LE **parity-aware chunk stitching** into
//!   `bytepass` — a run's alignment depends on its absolute file offset, so a
//!   chunk boundary can split one in a way `ByteRun` stitching never has to
//!   handle — and `bytepass` is the one module whose determinism rests on a
//!   serial/parallel equality proof (§10 mechanism 5).
//! * It costs **~2.8–3.6 ns per byte**: +0.48 s on a 137 MiB input
//!   (0.96 s → 1.44 s end to end), measured with this scan stubbed out of the
//!   same build, and reproduced independently in review. §4.6's classifier and
//!   §3.3's tally, which work over intervals rather than bytes, cost nothing
//!   measurable. That is ~7% of §12.1's 20 s budget for a 100 MiB binary.
//!
//! Nothing *else* after §4.2 reads file content, so the deviation is exactly
//! one extra linear pass and no more. If it ever stops being worth it, the fix
//! is fusion under an `ANALYSIS_VERSION` bump, paying for the chunk-stitching
//! proof at that point.

use std::collections::BTreeSet;

use crate::features::limits::{MAX_STRING_SAMPLE, STRING_MIN_CHARS, STRING_TEXT_MAX_BYTES};
use crate::features::{StringKind, StringRef, StringSample, Warning, WarningCode};

/// Most string runs the classifier is handed (§4.6 precedence 5).
///
/// Not a schema bound — `StringSample` has its own, much smaller cap — but a
/// bound on the intermediate list, which is otherwise as long as the run count
/// and so scales with the input. Selection is file order: keep the first
/// `MAX_STRING_SPANS`, emit `BudgetExhausted`, and let the rest fall through
/// §4.6's precedence to `ZeroRun`/`HighEntropy`/`Data`.
///
/// Sized from measurement, not from a round number. The largest string counts
/// on this developer workstation: **524,709** runs in the 137 MiB
/// `libLLVM.so.22.1`, 372,166 in the 194 MiB `libQt6WebEngineCore.so`, 295,296
/// in `libclang-cpp.so.22.1`, and 5,404 in `/usr/bin/bash`. 2,097,152 is 4×
/// the worst of those and costs 48 MiB of spans at the ceiling — inside
/// §12.1's "input size + 400 MiB" for any input that could reach it.
pub const MAX_STRING_SPANS: usize = 2_097_152;

/// Bytes the scan may examine, per byte of input.
///
/// The state machine reads each byte at most three times: once as a candidate
/// start, once while counting the run it belongs to, and once more when a
/// too-short ASCII run backs up one byte to re-test its last byte as a UTF-16LE
/// start. Four is that with a byte of headroom.
const SCAN_BYTES_PER_INPUT_BYTE: u64 = 4;

/// Everything the scanner produces (§4.7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scan {
    /// §3.3's `StringSample`: exact totals and the ≤ 512-entry sample.
    pub sample: StringSample,
    /// Every detected run as a file interval, in ascending file order, capped
    /// at [`MAX_STRING_SPANS`] — §4.6's precedence-5 input.
    pub spans: Vec<StringSpan>,
    /// `BudgetExhausted` (§9.5), when a cap bound the result.
    pub warnings: Vec<Warning>,
}

/// One detected string run as a file interval (§4.6 precedence 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StringSpan {
    /// File offset of the run's first byte.
    pub start: u64,
    /// Length in bytes — for UTF-16LE, two per unit.
    pub len: u64,
    /// Which encoding it was detected in.
    pub kind: StringKind,
}

impl StringSpan {
    /// One past the last byte.
    #[must_use]
    pub fn end(&self) -> u64 {
        self.start.saturating_add(self.len)
    }

    /// The §3.6 class these bytes carry when nothing of higher precedence
    /// claims them (§4.6 precedence 5).
    #[must_use]
    pub fn class(&self) -> crate::features::ByteClass {
        match self.kind {
            StringKind::Ascii => crate::features::ByteClass::AsciiString,
            StringKind::Utf16Le => crate::features::ByteClass::Utf16String,
        }
    }
}

/// Byte examinations the scan may spend on a file of this size.
#[must_use]
fn scan_budget(file_size: u64) -> u64 {
    file_size
        .saturating_mul(SCAN_BYTES_PER_INPUT_BYTE)
        .saturating_add(1_024)
}

/// Is this a printable ASCII byte (§4.7)?
#[must_use]
fn printable(byte: u8) -> bool {
    (0x20..=0x7e).contains(&byte)
}

/// Scan `data` for ASCII and UTF-16LE runs (§4.7).
///
/// The result is a pure function of the bytes: no container tables are
/// consulted, which is why `--raw-salvage` (§4.10) runs this stage unchanged.
#[must_use]
pub fn scan(data: &[u8]) -> Scan {
    let mut budget = scan_budget(data.len() as u64);
    let mut found = Found::new();
    let mut scan_budget_hit = false;

    let mut offset = 0usize;
    while offset < data.len() {
        // Every iteration of every loop in this scan is charged, including the
        // ones that find nothing (§9.5, and the seven PR-2 bugs of this shape).
        if !charge(&mut budget, 1) {
            scan_budget_hit = true;
            break;
        }
        let byte = data[offset];
        if !printable(byte) {
            offset += 1;
            continue;
        }

        // A NUL immediately after a printable byte is the UTF-16LE shape; it
        // also caps the ASCII run at this offset to one byte, so the two cases
        // are exclusive and no ordering decision is needed between them.
        if data.get(offset + 1) == Some(&0) {
            let units = count_utf16_units(data, offset, &mut budget);
            let bytes = units.saturating_mul(2);
            if units >= STRING_MIN_CHARS {
                found.record(offset, bytes, StringKind::Utf16Le);
            }
            // Nothing shorter can start inside what this attempt covered: the
            // odd offsets are NULs and every later even offset starts a
            // strictly shorter unit run (and a one-byte ASCII run).
            offset += bytes.max(1);
            continue;
        }

        let len = count_ascii(data, offset, &mut budget);
        if len >= STRING_MIN_CHARS {
            found.record(offset, len, StringKind::Ascii);
            offset += len;
        } else {
            // A run too short to record still tells us every offset inside it
            // starts a shorter one — except the last byte, which may be the
            // first unit of a UTF-16LE run if what follows is a NUL. Backing
            // up one byte is what keeps `"abc\0d\0e\0f\0g\0h\0"` from hiding a
            // six-unit run behind a three-byte ASCII miss.
            offset += len.saturating_sub(1).max(1);
        }
    }

    let mut warnings = Vec::new();
    if found.spans_capped > 0 {
        warnings.push(Warning::new(
            WarningCode::BudgetExhausted,
            format!(
                "{} string run(s) past the {MAX_STRING_SPANS}-span classification cap are counted \
                 but not classified (§4.6, §4.7)",
                found.spans_capped
            ),
        ));
    }
    if scan_budget_hit {
        warnings.push(Warning::new(
            WarningCode::BudgetExhausted,
            "the string scan stopped at its byte budget; the partial totals stand (§4.7)"
                .to_owned(),
        ));
    }

    Scan {
        sample: StringSample {
            total_count: found.total_count,
            total_bytes: found.total_bytes,
            sample: found.sample.finish(data),
        },
        spans: found.spans,
        warnings,
    }
}

/// Charge `amount` byte examinations; false when the budget is spent.
fn charge(budget: &mut u64, amount: u64) -> bool {
    match budget.checked_sub(amount) {
        Some(left) => {
            *budget = left;
            true
        }
        None => false,
    }
}

/// Length in bytes of the maximal printable-ASCII run starting at `offset`.
fn count_ascii(data: &[u8], offset: usize, budget: &mut u64) -> usize {
    let mut len = 0usize;
    while let Some(byte) = data.get(offset + len) {
        if !charge(budget, 1) || !printable(*byte) {
            break;
        }
        len += 1;
    }
    len
}

/// Units in the maximal `(printable, 0x00)` run starting at `offset`.
fn count_utf16_units(data: &[u8], offset: usize, budget: &mut u64) -> usize {
    let mut units = 0usize;
    while let Some(pair) = data.get(offset + units * 2..offset + units * 2 + 2) {
        if !charge(budget, 2) || !printable(pair[0]) || pair[1] != 0 {
            break;
        }
        units += 1;
    }
    units
}

/// What the scan accumulates: the two exact totals, the capped span list, and
/// the bounded sample.
///
/// One struct rather than five locals because [`Found::record`] needs all of
/// them at once, and a five-argument free function was the alternative.
#[derive(Debug)]
struct Found {
    spans: Vec<StringSpan>,
    spans_capped: u64,
    sample: Sample,
    total_count: u64,
    total_bytes: u64,
}

impl Found {
    fn new() -> Self {
        Found {
            spans: Vec::new(),
            spans_capped: 0,
            sample: Sample::new(),
            total_count: 0,
            total_bytes: 0,
        }
    }

    /// Count one detected run into the totals, the span list and the sample.
    fn record(&mut self, offset: usize, len: usize, kind: StringKind) {
        self.total_count = self.total_count.saturating_add(1);
        self.total_bytes = self.total_bytes.saturating_add(len as u64);
        let span = StringSpan {
            start: offset as u64,
            len: len as u64,
            kind,
        };
        if self.spans.len() < MAX_STRING_SPANS {
            self.spans.push(span);
        } else {
            self.spans_capped = self.spans_capped.saturating_add(1);
        }
        self.sample.offer(span);
    }
}

/// The bounded (len desc, file_off asc) selection of §3.3.
///
/// A `BTreeSet` of at most [`MAX_STRING_SAMPLE`] keys, ordered by the schema's
/// own comparison, with the worst evicted on overflow. `(len, file_off)` is
/// unique — the scan starts at most one run at any offset — so no candidate is
/// ever lost to a key collision, and the text is materialized only for the
/// survivors.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Sample {
    keys: BTreeSet<SampleKey>,
}

/// A sample candidate, ordered by §3.3's canonical key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SampleKey {
    len: u64,
    start: u64,
    kind: StringKind,
}

impl Ord for SampleKey {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        // (len desc, file_off asc, kind) — `StringRef::canonical_cmp` without
        // the text, which is a function of the other three.
        other
            .len
            .cmp(&self.len)
            .then_with(|| self.start.cmp(&other.start))
            .then_with(|| self.kind.cmp(&other.kind))
    }
}

impl PartialOrd for SampleKey {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Sample {
    fn new() -> Self {
        Sample {
            keys: BTreeSet::new(),
        }
    }

    /// Offer one run to the sample, keeping the best [`MAX_STRING_SAMPLE`].
    fn offer(&mut self, span: StringSpan) {
        let key = SampleKey {
            len: span.len,
            start: span.start,
            kind: span.kind,
        };
        if self.keys.len() >= MAX_STRING_SAMPLE {
            // `last` is the worst survivor under the canonical order.
            let Some(worst) = self.keys.last().copied() else {
                return;
            };
            if key >= worst {
                return;
            }
            self.keys.remove(&worst);
        }
        self.keys.insert(key);
    }

    /// Materialize the survivors' text (§3.3, §4.7).
    fn finish(self, data: &[u8]) -> Vec<StringRef> {
        self.keys
            .into_iter()
            .map(|key| StringRef {
                file_off: key.start,
                // §3.3's `len` is a `u32`; a single run longer than 4 GiB is
                // possible in principle on a >4 GiB input of printable bytes,
                // and saturating is the honest record of "at least this long".
                len: u32::try_from(key.len).unwrap_or(u32::MAX),
                kind: key.kind,
                text: text_of(data, key.start, key.len, key.kind),
            })
            .collect()
    }
}

/// The sampled text of a run: at most [`STRING_TEXT_MAX_BYTES`] bytes, with
/// anything outside printable ASCII escaped `\xNN` (§3.3, §4.7).
///
/// Escaping cannot fire for a run this scanner detected — every byte it keeps
/// is printable by construction — and is applied anyway, because the rule
/// belongs to the field rather than to the producer: a future scanner that
/// admits UTF-8 or `\t` must not silently write raw control bytes into a JSON
/// string that §7.4.5's furniture will later transliterate. Truncation never
/// splits an escape.
fn text_of(data: &[u8], start: u64, len: u64, kind: StringKind) -> String {
    let Ok(start) = usize::try_from(start) else {
        return String::new();
    };
    let Ok(len) = usize::try_from(len) else {
        return String::new();
    };
    let stride = match kind {
        StringKind::Ascii => 1,
        StringKind::Utf16Le => 2,
    };
    let mut text = String::with_capacity(STRING_TEXT_MAX_BYTES);
    let mut cursor = 0usize;
    while cursor < len {
        let Some(byte) = data.get(start + cursor) else {
            break;
        };
        let unit = if printable(*byte) {
            let mut buffer = [0u8; 4];
            char::from(*byte).encode_utf8(&mut buffer).to_owned()
        } else {
            format!("\\x{byte:02x}")
        };
        if text.len() + unit.len() > STRING_TEXT_MAX_BYTES {
            break;
        }
        text.push_str(&unit);
        cursor += stride;
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every offset a run covers, for the overlap assertions.
    fn covered(found: &Scan) -> Vec<u64> {
        let mut out = Vec::new();
        for span in &found.spans {
            for offset in span.start..span.end() {
                out.push(offset);
            }
        }
        out
    }

    #[test]
    fn ascii_runs_need_six_printable_bytes() {
        let found = scan(b"abcde\0abcdef\0");
        assert_eq!(found.sample.total_count, 1, "five printables is not a run");
        assert_eq!(found.sample.total_bytes, 6);
        assert_eq!(
            found.spans,
            [StringSpan {
                start: 6,
                len: 6,
                kind: StringKind::Ascii
            }]
        );
        assert_eq!(found.sample.sample[0].text, "abcdef");
        assert_eq!(found.sample.sample[0].file_off, 6);
        assert_eq!(found.sample.sample[0].len, 6);
    }

    /// §4.7's "NUL- or boundary-terminated", as this module reads it: the end
    /// of the file terminates a run, and so does any other non-printable byte.
    #[test]
    fn runs_end_at_a_nul_at_eof_and_at_any_other_non_printable() {
        assert_eq!(scan(b"abcdef").sample.total_count, 1, "EOF terminates");
        assert_eq!(scan(b"abcdef\0").sample.total_count, 1, "NUL terminates");
        assert_eq!(scan(b"abcdef\xff").sample.total_count, 1, "0xff terminates");
        assert_eq!(scan(b"abc\tdefghi").sample.total_count, 1, "tab splits");
        let split = scan(b"abcdef\tghijkl");
        assert_eq!(split.sample.total_count, 2);
        assert_eq!(split.sample.total_bytes, 12);
    }

    #[test]
    fn utf16le_runs_need_six_units_of_printable_low_bytes() {
        let mut data = Vec::new();
        for character in b"hello!" {
            data.push(*character);
            data.push(0);
        }
        let found = scan(&data);
        assert_eq!(found.sample.total_count, 1);
        assert_eq!(found.sample.total_bytes, 12, "len is bytes, not units");
        assert_eq!(found.spans[0].kind, StringKind::Utf16Le);
        assert_eq!(found.sample.sample[0].text, "hello!");

        // Five units is not a run, and neither is a non-zero high byte.
        let mut short = Vec::new();
        for character in b"hello" {
            short.push(*character);
            short.push(0);
        }
        assert_eq!(scan(&short).sample.total_count, 0);
        let mut wide = Vec::new();
        for character in b"hello!" {
            wide.push(*character);
            wide.push(1);
        }
        assert_eq!(scan(&wide).sample.total_count, 0);
    }

    /// The one place the two encodings can both claim a byte: a UTF-16LE run
    /// starting on the last character of an ASCII run. Runs never overlap, and
    /// the earlier start wins.
    #[test]
    fn runs_never_overlap() {
        let mut data = b"abcdef".to_vec();
        for character in b"ghijkl" {
            data.push(*character);
            data.push(0);
        }
        let found = scan(&data);
        let offsets = covered(&found);
        let mut unique = offsets.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(
            offsets.len(),
            unique.len(),
            "spans overlap: {:?}",
            found.spans
        );
        assert_eq!(
            found.sample.total_bytes,
            offsets.len() as u64,
            "total_bytes counts distinct file bytes"
        );
    }

    /// A short ASCII run must not hide the UTF-16LE run that starts on its
    /// last byte — the reason the miss branch backs up one byte.
    #[test]
    fn a_short_ascii_run_does_not_hide_a_utf16_run_starting_in_it() {
        let mut data = b"abc".to_vec();
        for character in b"defghi" {
            data.push(*character);
            data.push(0);
        }
        let found = scan(&data);
        assert_eq!(found.sample.total_count, 1, "{:?}", found.spans);
        assert_eq!(found.spans[0].kind, StringKind::Utf16Le);
        // `"abcd"` is the ASCII run (four printables, then the NUL after `d`);
        // it is too short to record, and backing up one byte finds the
        // six-unit run that starts on its last character.
        assert_eq!(found.spans[0].start, 3, "the run starts at `d`");
        assert_eq!(found.spans[0].len, 12);
    }

    #[test]
    fn the_sample_is_bounded_and_canonically_selected() {
        // 4,096 runs of increasing length: only the 512 longest survive, in
        // (len desc, file_off asc) order.
        let mut data = Vec::new();
        let mut expected_longest = 0u64;
        for index in 0..4_096usize {
            let len = 6 + index % 64;
            if len as u64 > expected_longest {
                expected_longest = len as u64;
            }
            data.extend(std::iter::repeat_n(b'a', len));
            data.push(0);
        }
        let found = scan(&data);
        assert_eq!(found.sample.total_count, 4_096);
        assert_eq!(found.sample.sample.len(), MAX_STRING_SAMPLE);
        assert_eq!(u64::from(found.sample.sample[0].len), expected_longest);
        for pair in found.sample.sample.windows(2) {
            assert!(
                pair[0].canonical_cmp(&pair[1]) == core::cmp::Ordering::Less,
                "sample is not in canonical order: {pair:?}"
            );
        }
        // Selection is by value, not by arrival: the whole sample is at the
        // longest lengths present.
        let shortest_kept = u64::from(found.sample.sample.last().expect("non-empty").len);
        assert!(shortest_kept > 6, "kept a short run over a long one");
    }

    #[test]
    fn text_is_escaped_and_truncated_without_splitting_an_escape() {
        // A run at the truncation boundary keeps whole characters.
        let long = "x".repeat(200);
        let found = scan(long.as_bytes());
        assert_eq!(found.sample.sample[0].text.len(), STRING_TEXT_MAX_BYTES);
        assert_eq!(found.sample.sample[0].len, 200);

        // The escape rule itself, applied to bytes this scanner cannot
        // produce — the field's rule, not the producer's.
        assert_eq!(text_of(b"ab\x01cd", 0, 5, StringKind::Ascii), "ab\\x01cd");
        // A truncation that would split `\x01` drops it whole.
        let escaped = text_of(&[b'\x01'; 64], 0, 64, StringKind::Ascii);
        assert_eq!(escaped.len() % 4, 0);
        assert!(escaped.len() <= STRING_TEXT_MAX_BYTES);
    }

    /// Determinism (§10): the scan is a pure function of the bytes.
    #[test]
    fn the_scan_is_a_pure_function_of_the_bytes() {
        let data: Vec<u8> = (0..4_096u32)
            .map(|i| (i.wrapping_mul(31) >> 3) as u8)
            .collect();
        assert_eq!(scan(&data), scan(&data));
    }

    /// The budget is a linearity guarantee, and this is the assertion behind
    /// it: over shapes built to make a naive scanner quadratic, the scan never
    /// spends its budget, so `BudgetExhausted` never appears.
    #[test]
    fn scan_stays_linear_on_adversarial_input() {
        let shapes: Vec<Vec<u8>> = vec![
            // Five-unit UTF-16 candidates, back to back: every one is a miss.
            b"a\0b\0c\0d\0e\0\xff".repeat(4_096),
            // Five-byte ASCII candidates, back to back.
            b"abcde\xff".repeat(4_096),
            // Alternating printable/NUL for the whole file: one long UTF-16 run.
            b"a\0".repeat(65_536),
            // Printable everywhere: one enormous ASCII run.
            vec![b'q'; 131_072],
            // NULs everywhere: no candidate at all.
            vec![0u8; 131_072],
            // A short ASCII run before a UTF-16 run, repeated — the back-up
            // branch, taken 4,096 times.
            b"abc\0d\0e\0f\0g\0h\0i\0".repeat(4_096),
            // Two-byte runs: the shape that makes the back-up branch advance
            // one byte per iteration, which is the closest this state machine
            // comes to a quadratic scan.
            b"ab\x01".repeat(65_536),
            // Five printables then a NUL: an ASCII miss and a UTF-16 miss on
            // alternate iterations, forever.
            b"aaaaa\0".repeat(65_536),
        ];
        for shape in shapes {
            let result = scan(&shape);
            assert!(
                result
                    .warnings
                    .iter()
                    .all(|warning| warning.code != WarningCode::BudgetExhausted),
                "the scan spent its budget on a {}-byte shape",
                shape.len()
            );
        }
    }

    /// An empty and a one-byte file are both legal inputs (§9.1 refuses the
    /// empty *container*, but the scanner is also §4.10's raw-salvage path).
    #[test]
    fn degenerate_inputs_produce_nothing() {
        for data in [b"".as_slice(), b"a", b"\0", b"abcde"] {
            let found = scan(data);
            assert_eq!(found.sample.total_count, 0, "{data:?}");
            assert!(found.spans.is_empty(), "{data:?}");
            assert!(found.warnings.is_empty(), "{data:?}");
        }
    }
}
