//! Tier 1, byte-level features (design §3.4) — entropy curve, digram field,
//! trigram cloud, and the gap-free class map.
//!
//! Everything here is ISA-independent and container-independent: the fused
//! byte pass (§4.2) fills it from the mapped file alone, which is why it is
//! also what the ByteOnly identity hashes (§5.6) and what raw-salvage mode
//! (§4.10) produces in full.
//!
//! Two rules in this module are normative arithmetic rather than plain data,
//! and both are implemented here so that producer (PR 4) and consumer (the
//! plates, §7.3.4) cannot disagree: the entropy **window geometry** (§3.4) and
//! the exact integer **coverage-weighted mean** over windows (§3.3, §7.3.4).

use serde::{Deserialize, Serialize};

use crate::features::codec::{self, CodecError};
use crate::features::limits::{
    DIGRAM_CELLS, ENTROPY_WINDOW_MAX, ENTROPY_WINDOW_MIN, ENTROPY_WINDOW_TARGET_COUNT,
    MAX_TRIGRAM_POINTS,
};
use crate::features::quant;

/// Tier 1 features (§3.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ByteFeatures {
    /// Sliding-window Shannon entropy, quantized (§3.4).
    pub entropy: EntropyCurve,
    /// Dense 256×256 digram counter grid (§3.4).
    pub digram: DigramField,
    /// Stride-sampled trigram point cloud (§3.4).
    pub trigram: TrigramCloud,
    /// Gap-free RLE byte classification over the whole file (§3.4).
    pub class_map: ClassMap,
}

impl ByteFeatures {
    /// The pre-byte-pass placeholder: an empty curve, no digram, no points, no
    /// runs.
    ///
    /// Every real run fills all four fields — the byte pass needs no container
    /// and runs even under `--raw-salvage` (§4.10) — so this is a starting
    /// point for construction, not a shipping state:
    /// [`Features::verify`](crate::features::Features::verify) rejects the
    /// absent digram grid and the class map that covers nothing.
    #[must_use]
    pub fn empty() -> Self {
        ByteFeatures {
            entropy: EntropyCurve::empty(),
            digram: DigramField::empty(),
            trigram: TrigramCloud::empty(),
            class_map: ClassMap::empty(),
        }
    }
}

// ---------------------------------------------------------------------------
// Entropy curve
// ---------------------------------------------------------------------------

/// Sliding-window Shannon entropy in file-offset order (§3.4).
///
/// Windows are **file-offset based**, never VA-based; VA-space consumers map
/// them through the §4.8 rule. Values are `bits × 512` as `u16` (0..=4096) —
/// the quantization that keeps invariant B2 (§2.2) true of the whole tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EntropyCurve {
    /// Nominal window size `W` in bytes; see [`EntropyCurve::window_size_for`].
    pub window: u32,
    /// Entropy × 512 per window, in file-offset order (§3.4).
    pub values_q: Vec<u16>,
}

impl EntropyCurve {
    /// An empty curve carrying the smallest legal window size.
    #[must_use]
    pub fn empty() -> Self {
        EntropyCurve {
            window: ENTROPY_WINDOW_MIN,
            values_q: Vec::new(),
        }
    }

    /// The §3.4 window-size rule:
    /// `W = clamp(next_pow2(ceil(file_size / 4096)), 256, 65536)`.
    ///
    /// Targets ≈4096 windows; the clamp keeps tiny files from being sliced
    /// into 1-byte windows and huge files from producing millions of them.
    #[must_use]
    pub fn window_size_for(file_size: u64) -> u32 {
        let target = file_size
            .div_ceil(ENTROPY_WINDOW_TARGET_COUNT)
            .next_power_of_two();
        let clamped = target.clamp(u64::from(ENTROPY_WINDOW_MIN), u64::from(ENTROPY_WINDOW_MAX));
        // The clamp bounds this to ENTROPY_WINDOW_MAX, which is a u32.
        clamped as u32
    }

    /// Window count for a file, applying the §3.4 tail and tiny-file rules.
    ///
    /// A final partial window holding fewer than `W/4` bytes is merged into
    /// the previous window (which then covers up to `W + W/4 − 1` bytes); a
    /// file smaller than `W` is exactly one window, which is the tiny-file
    /// rule restated (there is no previous window to merge into).
    #[must_use]
    pub fn window_count_for(file_size: u64) -> u64 {
        if file_size == 0 {
            return 0;
        }
        let w = u64::from(Self::window_size_for(file_size));
        let full = file_size / w;
        let rem = file_size % w;
        if rem == 0 || (full >= 1 && rem < w / 4) {
            full
        } else {
            full + 1
        }
    }

    /// File-offset range `[start, end)` covered by window `index`.
    ///
    /// Derived from the curve itself plus `file_size`: window `i` starts at
    /// `i·W`, and the *last* window runs to `file_size` — which expresses both
    /// the merged tail (longer than `W`) and a plain short tail without
    /// storing either case in the schema.
    ///
    /// Returns `None` when `index` is past the end of the curve.
    #[must_use]
    pub fn window_range(&self, index: usize, file_size: u64) -> Option<(u64, u64)> {
        let last = self.values_q.len().checked_sub(1)?;
        if index > last {
            return None;
        }
        let w = u64::from(self.window);
        let start = (index as u64).saturating_mul(w);
        let end = if index == last {
            file_size
        } else {
            start.saturating_add(w)
        };
        Some((start, end.max(start)))
    }

    /// Index of the window covering `offset`, saturating into the last window
    /// (which is the one the §3.4 tail rule may have extended past `W`).
    ///
    /// `None` for an empty curve, and — belt-and-braces against a hostile
    /// sidecar that reached a consumer without passing
    /// [`Features::verify`](crate::features::Features::verify) — for
    /// `window == 0`, which the §3.4 window-size rule can never produce but a
    /// hand-edited JSON file can. Dividing by it would panic on the §7.3.4
    /// cell-entropy path, and a bad sidecar is an input error (§8.3 exit 3),
    /// never an internal one (§9.6 exit 4).
    #[must_use]
    pub fn window_index_of(&self, offset: u64) -> Option<usize> {
        let last = self.values_q.len().checked_sub(1)?;
        let raw = offset.checked_div(u64::from(self.window))?;
        Some(usize::try_from(raw).unwrap_or(usize::MAX).min(last))
    }

    /// Exact integer coverage-weighted mean of `values_q` over the file range
    /// `[start, end)`, rounded half-up (§3.3 for sections, §7.3.4 for cells).
    ///
    /// This is *the* entropy-aggregation rule: `Section::entropy_q` is defined
    /// as this mean over the section's file range, and the tapestry's per-cell
    /// entropy is the same function over the cell's file range — which is how
    /// invariant B1 (§2.2) survives, since a renderer needs no raw bytes to
    /// compute it. Arithmetic is `u128`, so no input size can overflow it.
    ///
    /// Returns `None` when the range is empty or covers no window.
    #[must_use]
    pub fn mean_q(&self, file_size: u64, start: u64, end: u64) -> Option<u16> {
        if end <= start || self.values_q.is_empty() {
            return None;
        }
        let first = self.window_index_of(start)?;
        let last = self.window_index_of(end - 1)?;
        let mut weighted = 0u128;
        let mut total = 0u128;
        for index in first..=last {
            let (w_start, w_end) = self.window_range(index, file_size)?;
            let lo = w_start.max(start);
            let hi = w_end.min(end);
            if hi <= lo {
                continue;
            }
            let overlap = u128::from(hi - lo);
            weighted += overlap * u128::from(self.values_q[index]);
            total += overlap;
        }
        if total == 0 {
            return None;
        }
        // Round half up, exactly as §4.3 rounds the entropy itself.
        let mean = quant::round_half_up_div(weighted, total)?;
        u16::try_from(mean).ok()
    }
}

// ---------------------------------------------------------------------------
// Digram field
// ---------------------------------------------------------------------------

/// Dense 256×256 digram counter grid, row-major (`row = b[i]`, `col = b[i+1]`),
/// saturating `u32` counts (§3.4).
///
/// 65,536 × LE u32 = 256 KiB raw ≈ 342 KiB base64, independent of input size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DigramField {
    /// base64(65,536 × LE u32), row-major.
    pub counts_b64: String,
}

impl DigramField {
    /// The pre-byte-pass placeholder: no grid at all.
    ///
    /// **Not a shippable state.** The grid is dense by definition and the
    /// fused byte pass fills it for every input, `--raw-salvage` included
    /// (§4.10), so [`Features::verify`](crate::features::Features::verify)
    /// rejects an empty grid. Use [`DigramField::zeros`] for an input that
    /// genuinely contains no digram pairs.
    #[must_use]
    pub fn empty() -> Self {
        DigramField {
            counts_b64: String::new(),
        }
    }

    /// A dense grid of zeros — the byte pass's result for a file shorter than
    /// two bytes, which contains no digram pairs to count.
    #[must_use]
    pub fn zeros() -> Self {
        DigramField::from_counts(&[0; DIGRAM_CELLS])
    }

    /// Pack a dense grid.
    #[must_use]
    pub fn from_counts(counts: &[u32; DIGRAM_CELLS]) -> Self {
        DigramField {
            counts_b64: codec::encode_u32_le(counts),
        }
    }

    /// True when no grid has been packed (`counts_b64` is empty).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.counts_b64.is_empty()
    }

    /// Unpack the dense grid, row-major.
    ///
    /// # Errors
    /// [`CodecError`] if the field is not base64 of exactly 65,536 LE `u32`s.
    pub fn counts(&self) -> Result<Vec<u32>, CodecError> {
        codec::decode_u32_le_exact("bytes.digram.counts_b64", &self.counts_b64, DIGRAM_CELLS)
    }

    /// Row-major index of digram `(first, second)`.
    #[must_use]
    pub fn cell_index(first: u8, second: u8) -> usize {
        usize::from(first) * 256 + usize::from(second)
    }
}

// ---------------------------------------------------------------------------
// Trigram cloud
// ---------------------------------------------------------------------------

/// Stride-sampled trigram point cloud (§3.4).
///
/// Points are `(b[o], b[o+1], b[o+2])` at offsets `o = 0, stride, 2·stride, …`;
/// the stride rule caps the cloud at 262,144 points regardless of input size.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrigramCloud {
    /// Sampling stride; see [`TrigramCloud::stride_for`].
    pub stride: u32,
    /// base64(3 bytes per point), offsets `0, stride, 2·stride, …`.
    pub points_b64: String,
}

impl TrigramCloud {
    /// The pre-byte-pass state: stride 1, no points.
    #[must_use]
    pub fn empty() -> Self {
        TrigramCloud {
            stride: 1,
            points_b64: String::new(),
        }
    }

    /// The §3.4 stride rule: `max(1, ceil((file_size − 2) / 262_144))`.
    #[must_use]
    pub fn stride_for(file_size: u64) -> u32 {
        let sampleable = file_size.saturating_sub(2);
        let stride = sampleable.div_ceil(MAX_TRIGRAM_POINTS).max(1);
        u32::try_from(stride).unwrap_or(u32::MAX)
    }

    /// Points the §3.4 sampling rule yields for a file: offsets
    /// `0, stride, 2·stride, …` while `o + 2 < file_size`, so
    /// `ceil((file_size − 2) / stride)`, and none at all below three bytes.
    #[must_use]
    pub fn point_count_for(file_size: u64) -> u64 {
        let sampleable = file_size.saturating_sub(2);
        if sampleable == 0 {
            return 0;
        }
        sampleable.div_ceil(u64::from(Self::stride_for(file_size)))
    }

    /// Pack a point list.
    #[must_use]
    pub fn from_points(stride: u32, points: &[[u8; 3]]) -> Self {
        let mut raw = Vec::with_capacity(points.len() * 3);
        for point in points {
            raw.extend_from_slice(point);
        }
        TrigramCloud {
            stride,
            points_b64: codec::encode_bytes(&raw),
        }
    }

    /// Unpack the point list.
    ///
    /// # Errors
    /// [`CodecError`] if the field is not base64 of a whole number of 3-byte
    /// points.
    pub fn points(&self) -> Result<Vec<[u8; 3]>, CodecError> {
        const FIELD: &str = "bytes.trigram.points_b64";
        let raw = codec::decode_bytes(FIELD, &self.points_b64)?;
        if raw.len() % 3 != 0 {
            return Err(CodecError::Misaligned {
                field: FIELD,
                unit: 3,
                bytes: raw.len(),
            });
        }
        Ok(raw.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect())
    }
}

// ---------------------------------------------------------------------------
// Byte classes and the class map
// ---------------------------------------------------------------------------

/// The 13 byte classes of §3.6, `u8`-encoded in [`ClassMap`] and indexed in
/// `Section::class_tally`.
///
/// Discriminants are normative: they appear on the wire inside the packed
/// class map and as array positions in `class_tally`, so reordering this enum
/// is a `FEATURES_FORMAT_VERSION` event. Assignment precedence — which class a
/// byte gets when several apply — is §4.6's, not this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum ByteClass {
    /// Container headers, section/segment tables.
    Header = 0,
    /// Bytes claimed by a discovered function.
    Code = 1,
    /// Executable-section bytes claimed by no function.
    CodeUnclaimed = 2,
    /// PLT/IAT thunk bytes.
    ImportStub = 3,
    /// Relocation table bytes.
    Relocation = 4,
    /// Symbol/debug metadata bytes.
    SymbolTable = 5,
    /// Detected ASCII string run.
    AsciiString = 6,
    /// Detected UTF-16LE string run.
    Utf16String = 7,
    /// Window entropy ≥ 7.2 bits (q ≥ 3686), not otherwise classified.
    HighEntropy = 8,
    /// Run of ≥ 16 zero bytes.
    ZeroRun = 9,
    /// Run of ≥ 16 identical non-zero bytes (0xCC, 0x90, …).
    PadRun = 10,
    /// Default for mapped, unclassified bytes.
    Data = 11,
    /// File bytes mapped by no section/segment (e.g. a PE overlay).
    Overlay = 12,
}

impl ByteClass {
    /// Every class, in discriminant order — the order of `class_tally`.
    pub const ALL: [ByteClass; 13] = [
        ByteClass::Header,
        ByteClass::Code,
        ByteClass::CodeUnclaimed,
        ByteClass::ImportStub,
        ByteClass::Relocation,
        ByteClass::SymbolTable,
        ByteClass::AsciiString,
        ByteClass::Utf16String,
        ByteClass::HighEntropy,
        ByteClass::ZeroRun,
        ByteClass::PadRun,
        ByteClass::Data,
        ByteClass::Overlay,
    ];

    /// The wire discriminant (§3.6).
    #[must_use]
    pub fn as_u8(self) -> u8 {
        self as u8
    }

    /// Position in `class_tally` and in [`ByteClass::ALL`].
    #[must_use]
    pub fn index(self) -> usize {
        self as usize
    }

    /// Decode a wire discriminant; `None` outside 0..=12.
    #[must_use]
    pub fn from_u8(value: u8) -> Option<Self> {
        ByteClass::ALL.get(usize::from(value)).copied()
    }

    /// Stable lower-case name, for diagnostics and (later) furniture text.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            ByteClass::Header => "header",
            ByteClass::Code => "code",
            ByteClass::CodeUnclaimed => "code_unclaimed",
            ByteClass::ImportStub => "import_stub",
            ByteClass::Relocation => "relocation",
            ByteClass::SymbolTable => "symbol_table",
            ByteClass::AsciiString => "ascii_string",
            ByteClass::Utf16String => "utf16_string",
            ByteClass::HighEntropy => "high_entropy",
            ByteClass::ZeroRun => "zero_run",
            ByteClass::PadRun => "pad_run",
            ByteClass::Data => "data",
            ByteClass::Overlay => "overlay",
        }
    }
}

/// One record of the run-length-encoded class map: `len` consecutive file
/// bytes of `class` (§3.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClassRun {
    /// Run length in bytes; never zero in a canonical map.
    pub len: u32,
    /// The class those bytes carry.
    pub class: ByteClass,
}

/// Gap-free run-length encoding of the byte classification over the whole file
/// (§3.4).
///
/// Two invariants, both test-enforced and both checked by
/// [`Features::verify`](crate::features::Features::verify):
///
/// * **Gap-free** — Σ run lengths == `InputInfo::file_size`.
/// * **Maximal** — adjacent records never share a class, with exactly one
///   exception: a run longer than `u32::MAX` is split into `u32::MAX`-length
///   records plus a remainder (reachable only on > 4 GiB inputs, which
///   analysis does not exclude).
///
/// Build one with [`ClassMapBuilder`], which enforces both by construction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClassMap {
    /// base64(concatenated records: LE u32 length ‖ u8 class).
    pub runs_b64: String,
}

/// Bytes per packed class-map record: LE u32 length ‖ u8 class.
const CLASS_RUN_BYTES: usize = 5;
const CLASS_MAP_FIELD: &str = "bytes.class_map.runs_b64";

impl ClassMap {
    /// The pre-classification state: no runs.
    #[must_use]
    pub fn empty() -> Self {
        ClassMap {
            runs_b64: String::new(),
        }
    }

    /// Pack a run list verbatim, without checking maximality — the checked
    /// path is [`ClassMapBuilder`].
    #[must_use]
    pub fn from_runs(runs: &[ClassRun]) -> Self {
        let mut raw = Vec::with_capacity(runs.len() * CLASS_RUN_BYTES);
        for run in runs {
            raw.extend_from_slice(&run.len.to_le_bytes());
            raw.push(run.class.as_u8());
        }
        ClassMap {
            runs_b64: codec::encode_bytes(&raw),
        }
    }

    /// Unpack the run list.
    ///
    /// # Errors
    /// [`CodecError`] if the field is not base64 of whole 5-byte records, or
    /// if a record carries a class outside 0..=12.
    pub fn runs(&self) -> Result<Vec<ClassRun>, CodecError> {
        let raw = codec::decode_bytes(CLASS_MAP_FIELD, &self.runs_b64)?;
        if raw.len() % CLASS_RUN_BYTES != 0 {
            return Err(CodecError::Misaligned {
                field: CLASS_MAP_FIELD,
                unit: CLASS_RUN_BYTES,
                bytes: raw.len(),
            });
        }
        raw.chunks_exact(CLASS_RUN_BYTES)
            .map(|record| {
                let len = u32::from_le_bytes([record[0], record[1], record[2], record[3]]);
                let value = record[4];
                let class = ByteClass::from_u8(value).ok_or(CodecError::ByteClass {
                    field: CLASS_MAP_FIELD,
                    value,
                })?;
                Ok(ClassRun { len, class })
            })
            .collect()
    }

    /// Number of packed records, without decoding them.
    ///
    /// # Errors
    /// [`CodecError`] if the field is not base64 of whole 5-byte records.
    pub fn run_count(&self) -> Result<usize, CodecError> {
        let raw = codec::decode_bytes(CLASS_MAP_FIELD, &self.runs_b64)?;
        if raw.len() % CLASS_RUN_BYTES != 0 {
            return Err(CodecError::Misaligned {
                field: CLASS_MAP_FIELD,
                unit: CLASS_RUN_BYTES,
                bytes: raw.len(),
            });
        }
        Ok(raw.len() / CLASS_RUN_BYTES)
    }

    /// Total bytes covered — the quantity the gap-free invariant compares
    /// against `file_size`.
    ///
    /// Saturating, so a hostile sidecar packing enough records to overflow
    /// `u64` reports a wrong total that fails the coverage check, rather than
    /// panicking on an arithmetic overflow (§8.3 exit 3, not §9.6 exit 4).
    ///
    /// # Errors
    /// [`CodecError`] if the runs do not decode.
    pub fn covered_len(&self) -> Result<u64, CodecError> {
        Ok(self
            .runs()?
            .iter()
            .map(|run| u64::from(run.len))
            .fold(0u64, u64::saturating_add))
    }

    /// True when no runs are packed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.runs_b64.is_empty()
    }
}

/// Builds a canonical [`ClassMap`]: maximal runs, `u32::MAX` splitting, no
/// zero-length records (§3.4).
///
/// The classifier (§4.6, PR 7) pushes per-byte or per-span classes in file
/// order; coalescing happens here so the maximality rule has exactly one
/// implementation.
#[derive(Debug, Clone, Default)]
pub struct ClassMapBuilder {
    runs: Vec<ClassRun>,
    covered: u64,
}

impl ClassMapBuilder {
    /// A builder covering nothing.
    #[must_use]
    pub fn new() -> Self {
        ClassMapBuilder::default()
    }

    /// Append `len` bytes of `class` at the current file offset.
    ///
    /// Zero-length pushes are ignored; a push of the same class as the
    /// previous run extends it, splitting at `u32::MAX` (the only permitted
    /// same-class adjacency, §3.4).
    pub fn push(&mut self, class: ByteClass, len: u64) {
        let mut remaining = len;
        self.covered = self.covered.saturating_add(len);
        while remaining > 0 {
            match self.runs.last_mut() {
                Some(last) if last.class == class && last.len < u32::MAX => {
                    let headroom = u64::from(u32::MAX - last.len);
                    let take = headroom.min(remaining);
                    // `take` ≤ headroom, so this cannot overflow.
                    last.len += take as u32;
                    remaining -= take;
                }
                _ => {
                    let take = remaining.min(u64::from(u32::MAX));
                    self.runs.push(ClassRun {
                        len: take as u32,
                        class,
                    });
                    remaining -= take;
                }
            }
        }
    }

    /// Bytes pushed so far.
    #[must_use]
    pub fn covered_len(&self) -> u64 {
        self.covered
    }

    /// Records accumulated so far.
    #[must_use]
    pub fn len(&self) -> usize {
        self.runs.len()
    }

    /// True when nothing has been pushed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }

    /// The accumulated runs, in file order.
    #[must_use]
    pub fn runs(&self) -> &[ClassRun] {
        &self.runs
    }

    /// Pack the accumulated runs.
    #[must_use]
    pub fn finish(self) -> ClassMap {
        ClassMap::from_runs(&self.runs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_size_rule_matches_the_design_table() {
        // Small files clamp to the 256-byte floor …
        assert_eq!(EntropyCurve::window_size_for(0), 256);
        assert_eq!(EntropyCurve::window_size_for(1), 256);
        assert_eq!(EntropyCurve::window_size_for(255), 256);
        assert_eq!(EntropyCurve::window_size_for(1024 * 1024), 256);
        // … then next_pow2(ceil(size/4096)) takes over …
        assert_eq!(EntropyCurve::window_size_for(4 * 1024 * 1024), 1_024);
        assert_eq!(EntropyCurve::window_size_for(5 * 1024 * 1024), 2_048);
        assert_eq!(EntropyCurve::window_size_for(100 * 1024 * 1024), 32_768);
        // … up to the 64 KiB ceiling.
        assert_eq!(EntropyCurve::window_size_for(1 << 40), 65_536);
        assert_eq!(EntropyCurve::window_size_for(u64::MAX), 65_536);
        // The rule targets ≈4096 windows between the two clamps (1 MiB, where
        // the 256-byte floor stops binding, and 256 MiB, where the 64 KiB
        // ceiling starts).
        for file_size in [5u64 << 20, 8 << 20, 64 << 20, 100 << 20, 256 << 20] {
            let windows = EntropyCurve::window_count_for(file_size);
            assert!(
                (2_048..=4_096).contains(&windows),
                "{file_size} → {windows} windows"
            );
        }
    }

    #[test]
    fn window_count_applies_the_tail_and_tiny_file_rules() {
        // Tiny-file rule: one window for the whole file.
        assert_eq!(EntropyCurve::window_count_for(0), 0);
        assert_eq!(EntropyCurve::window_count_for(1), 1);
        assert_eq!(EntropyCurve::window_count_for(255), 1);
        // Exact multiples of W = 256.
        assert_eq!(EntropyCurve::window_count_for(256), 1);
        assert_eq!(EntropyCurve::window_count_for(1024), 4);
        // Tail ≥ W/4 (64) survives as its own window …
        assert_eq!(EntropyCurve::window_count_for(1024 + 64), 5);
        // … a shorter tail is merged into the previous window.
        assert_eq!(EntropyCurve::window_count_for(1024 + 63), 4);
        assert_eq!(EntropyCurve::window_count_for(1024 + 1), 4);
    }

    #[test]
    fn window_ranges_absorb_the_merged_tail() {
        let file_size = 1024 + 63; // tail merged: 4 windows, last covers 319 bytes
        let curve = EntropyCurve {
            window: EntropyCurve::window_size_for(file_size),
            values_q: vec![0; 4],
        };
        assert_eq!(curve.window_range(0, file_size), Some((0, 256)));
        assert_eq!(curve.window_range(2, file_size), Some((512, 768)));
        assert_eq!(curve.window_range(3, file_size), Some((768, 1087)));
        assert_eq!(curve.window_range(4, file_size), None);
        // Offsets inside the extended tail resolve to the last window.
        assert_eq!(curve.window_index_of(1086), Some(3));
    }

    #[test]
    fn coverage_weighted_mean_is_exact_and_rounds_half_up() {
        let file_size = 1024;
        let curve = EntropyCurve {
            window: 256,
            values_q: vec![100, 200, 300, 401],
        };
        // A range inside one window inherits that window's value.
        assert_eq!(curve.mean_q(file_size, 0, 10), Some(100));
        assert_eq!(curve.mean_q(file_size, 700, 768), Some(300));
        // Two windows, equal coverage: (100 + 200) / 2.
        assert_eq!(curve.mean_q(file_size, 128, 384), Some(150));
        // Unequal coverage: (64·200 + 192·300) / 256 = 275.
        assert_eq!(curve.mean_q(file_size, 448, 704), Some(275));
        // Exact .5 rounds up: (100 + 401) / 2 = 250.5 → 251.
        let split = EntropyCurve {
            window: 256,
            values_q: vec![100, 401],
        };
        assert_eq!(split.mean_q(512, 0, 512), Some(251));
        // Empty ranges and empty curves yield nothing rather than zero.
        assert_eq!(curve.mean_q(file_size, 10, 10), None);
        assert_eq!(EntropyCurve::empty().mean_q(0, 0, 16), None);
    }

    #[test]
    fn trigram_stride_rule_caps_the_cloud() {
        assert_eq!(TrigramCloud::stride_for(0), 1);
        assert_eq!(TrigramCloud::stride_for(2), 1);
        assert_eq!(TrigramCloud::stride_for(262_146), 1);
        assert_eq!(TrigramCloud::stride_for(262_147), 2);
        assert_eq!(TrigramCloud::stride_for(5 * 1024 * 1024), 20);
        // The cap holds: sampled points never exceed 262,144.
        for file_size in [3u64, 1_000, 262_147, 5 << 20, 1 << 32] {
            let stride = u64::from(TrigramCloud::stride_for(file_size));
            let points = (file_size - 2).div_ceil(stride);
            assert!(
                points <= MAX_TRIGRAM_POINTS,
                "{file_size} → {points} points"
            );
        }
    }

    #[test]
    fn digram_round_trip_is_dense_and_row_major() {
        let mut counts = [0u32; DIGRAM_CELLS];
        counts[DigramField::cell_index(0x48, 0x89)] = 4_242;
        counts[DigramField::cell_index(0xff, 0xff)] = u32::MAX;
        let field = DigramField::from_counts(&counts);
        assert_eq!(field.counts().unwrap(), counts.to_vec());
        // 256 KiB raw ≈ 342 KiB encoded, independent of input (§3.4, §12.4).
        assert_eq!(field.counts_b64.len(), 349_528);
        // A short grid is rejected rather than silently padded.
        let short = DigramField {
            counts_b64: codec::encode_u32_le(&[1, 2, 3]),
        };
        assert!(matches!(
            short.counts(),
            Err(CodecError::Length { found: 3, .. })
        ));
    }

    #[test]
    fn trigram_point_count_follows_the_stride_rule() {
        assert_eq!(TrigramCloud::point_count_for(0), 0);
        assert_eq!(TrigramCloud::point_count_for(2), 0);
        assert_eq!(TrigramCloud::point_count_for(3), 1);
        assert_eq!(TrigramCloud::point_count_for(1_024), 1_022);
        // At and past the cap the stride rule keeps the count bounded.
        assert_eq!(TrigramCloud::point_count_for(262_146), 262_144);
        assert_eq!(TrigramCloud::point_count_for(5 * 1_024 * 1_024), 262_144);
        for file_size in [3u64, 1_000, 262_147, 5 << 20, 1 << 32] {
            assert!(TrigramCloud::point_count_for(file_size) <= MAX_TRIGRAM_POINTS);
        }
    }

    #[test]
    fn trigram_round_trip() {
        let points = [[0u8, 1, 2], [255, 0, 128], [7, 7, 7]];
        let cloud = TrigramCloud::from_points(4, &points);
        assert_eq!(cloud.stride, 4);
        assert_eq!(cloud.points().unwrap(), points.to_vec());
        let ragged = TrigramCloud {
            stride: 1,
            points_b64: codec::encode_bytes(&[1, 2, 3, 4]),
        };
        assert!(matches!(
            ragged.points(),
            Err(CodecError::Misaligned { unit: 3, .. })
        ));
    }

    #[test]
    fn class_map_round_trip_and_bad_discriminant() {
        let runs = [
            ClassRun {
                len: 64,
                class: ByteClass::Header,
            },
            ClassRun {
                len: 9,
                class: ByteClass::Code,
            },
        ];
        let map = ClassMap::from_runs(&runs);
        assert_eq!(map.runs().unwrap(), runs.to_vec());
        assert_eq!(map.covered_len().unwrap(), 73);
        assert_eq!(map.run_count().unwrap(), 2);

        let bogus = ClassMap {
            runs_b64: codec::encode_bytes(&[1, 0, 0, 0, 13]),
        };
        assert_eq!(
            bogus.runs(),
            Err(CodecError::ByteClass {
                field: CLASS_MAP_FIELD,
                value: 13
            })
        );
        let ragged = ClassMap {
            runs_b64: codec::encode_bytes(&[1, 0, 0, 0]),
        };
        assert!(matches!(
            ragged.runs(),
            Err(CodecError::Misaligned { unit: 5, .. })
        ));
    }

    #[test]
    fn builder_coalesces_into_maximal_runs() {
        let mut builder = ClassMapBuilder::new();
        builder.push(ByteClass::Header, 64);
        builder.push(ByteClass::Data, 0); // zero-length pushes vanish
        builder.push(ByteClass::Header, 64);
        builder.push(ByteClass::Code, 16);
        builder.push(ByteClass::Code, 16);
        builder.push(ByteClass::Data, 1);
        assert_eq!(builder.covered_len(), 161);
        assert_eq!(
            builder.runs(),
            [
                ClassRun {
                    len: 128,
                    class: ByteClass::Header
                },
                ClassRun {
                    len: 32,
                    class: ByteClass::Code
                },
                ClassRun {
                    len: 1,
                    class: ByteClass::Data
                },
            ]
        );
    }

    #[test]
    fn builder_splits_runs_longer_than_u32_max() {
        let mut builder = ClassMapBuilder::new();
        let len = u64::from(u32::MAX) + 4_096;
        builder.push(ByteClass::ZeroRun, len);
        let runs = builder.runs();
        assert_eq!(
            runs.len(),
            2,
            "the only permitted same-class adjacency (§3.4)"
        );
        assert_eq!(
            runs[0],
            ClassRun {
                len: u32::MAX,
                class: ByteClass::ZeroRun
            }
        );
        assert_eq!(
            runs[1],
            ClassRun {
                len: 4_096,
                class: ByteClass::ZeroRun
            }
        );
        assert_eq!(builder.covered_len(), len);
        // And a second push of the same class fills the remainder record.
        let mut builder = ClassMapBuilder::new();
        builder.push(ByteClass::ZeroRun, u64::from(u32::MAX) - 1);
        builder.push(ByteClass::ZeroRun, 2);
        assert_eq!(builder.runs().len(), 2);
        assert_eq!(builder.runs()[0].len, u32::MAX);
        assert_eq!(builder.runs()[1].len, 1);
    }

    #[test]
    fn byte_class_discriminants_are_wire_stable() {
        // These numbers are on the wire inside `runs_b64` and are array
        // positions in `class_tally`; §3.6 fixes them.
        assert_eq!(ByteClass::ALL.len(), 13);
        for (index, class) in ByteClass::ALL.iter().enumerate() {
            assert_eq!(class.index(), index);
            assert_eq!(ByteClass::from_u8(class.as_u8()), Some(*class));
        }
        assert_eq!(ByteClass::Header.as_u8(), 0);
        assert_eq!(ByteClass::Code.as_u8(), 1);
        assert_eq!(ByteClass::Overlay.as_u8(), 12);
        assert_eq!(ByteClass::from_u8(13), None);
    }
}
