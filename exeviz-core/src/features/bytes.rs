//! Tier 1, byte-level features (design §3.4) — entropy curve, digram field,
//! trigram cloud, and the gap-free class map.
//!
//! Everything here is ISA-independent and container-independent: the fused
//! byte pass (§4.2) fills it from the mapped file alone, which is why it is
//! also what the ByteOnly identity hashes (§5.6) and what raw-salvage mode
//! (§4.10) produces in full.
//!
//! Three rules in this module are normative arithmetic rather than plain data,
//! and all three are implemented here so that producer (PR 4, PR 12) and
//! consumer (the plates, §7.3.4) cannot disagree: the entropy **window
//! geometry** (§3.4, shared with §3.4.1's value curve down to the tail rule),
//! the exact integer **coverage-weighted mean** over windows (§3.3, §7.3.4),
//! and the value curve's **per-window mean and mad2** (§3.4.1).

use serde::{Deserialize, Serialize};

use crate::features::codec::{self, CodecError};
use crate::features::limits::{
    DIGRAM_CELLS, ENTROPY_WINDOW_MAX, ENTROPY_WINDOW_MIN, ENTROPY_WINDOW_TARGET_COUNT,
    MAX_TRIGRAM_POINTS, VALUE_PAIR_BYTES, VALUE_WINDOW_MAX, VALUE_WINDOW_MIN,
    VALUE_WINDOW_TARGET_COUNT,
};
use crate::features::quant;

/// Tier 1 features (§3.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ByteFeatures {
    /// Sliding-window Shannon entropy, quantized (§3.4).
    pub entropy: EntropyCurve,
    /// Per-window mean byte value and twice its mean absolute deviation
    /// (§3.4.1, `FEATURES_FORMAT_VERSION` 2).
    pub value_curve: ValueCurve,
    /// Dense 256×256 digram counter grid (§3.4).
    pub digram: DigramField,
    /// Stride-sampled trigram point cloud (§3.4).
    pub trigram: TrigramCloud,
    /// Gap-free RLE byte classification over the whole file (§3.4).
    pub class_map: ClassMap,
}

impl ByteFeatures {
    /// The pre-byte-pass placeholder: two empty curves, no digram, no points,
    /// no runs.
    ///
    /// Every real run fills all five fields — the byte pass needs no container
    /// and runs even under `--raw-salvage` (§4.10) — so this is a starting
    /// point for construction, not a shipping state:
    /// [`Features::verify`](crate::features::Features::verify) rejects the
    /// absent digram grid and the class map that covers nothing.
    #[must_use]
    pub fn empty() -> Self {
        ByteFeatures {
            entropy: EntropyCurve::empty(),
            value_curve: ValueCurve::empty(),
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
        window_count_for_width(file_size, u64::from(Self::window_size_for(file_size)))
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

/// §3.4's window count for a file at a nominal window width, with the tail and
/// tiny-file rules applied.
///
/// Shared by both curves because §3.4.1 says so in as many words — "the tail
/// rule and the tiny-file rule are §3.4's, applied with `W_v`" — and a second
/// copy of a rule stated once is how the two curves would come apart.
///
/// A final partial window holding fewer than `width/4` bytes merges into the
/// previous window; a file shorter than `width` is exactly one window, which
/// is the tiny-file rule restated (there is no previous window to merge into).
fn window_count_for_width(file_size: u64, width: u64) -> u64 {
    if file_size == 0 || width == 0 {
        return 0;
    }
    let full = file_size / width;
    let rem = file_size % width;
    if rem == 0 || (full >= 1 && rem < width / 4) {
        full
    } else {
        full + 1
    }
}

// ---------------------------------------------------------------------------
// Byte-value curve (§3.4.1)
// ---------------------------------------------------------------------------

/// Per-window mean byte value and twice its mean absolute deviation, in
/// file-offset order (§3.4.1, `FEATURES_FORMAT_VERSION` 2).
///
/// The same shape as [`EntropyCurve`], an order of magnitude finer for every
/// input below 4 GiB, and carrying what the entropy curve cannot: *where in
/// byte-value space* a window sits, and how tightly. Both come out of one
/// histogram in one traversal (§4.2), so the finer curve costs no second pass.
///
/// Each window packs two bytes: `mean` (0..=255) and `mad2` (0..=255), the
/// arithmetic of [`ValueCurve::window_values`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValueCurve {
    /// Nominal window size `W_v` in bytes; see [`ValueCurve::window_size_for`].
    pub window: u32,
    /// base64(count × 2 bytes: `u8` mean, `u8` mad2), in file-offset order.
    pub values_b64: String,
}

impl ValueCurve {
    /// The pre-byte-pass state: the smallest legal window, no values.
    #[must_use]
    pub fn empty() -> Self {
        ValueCurve {
            window: VALUE_WINDOW_MIN,
            values_b64: String::new(),
        }
    }

    /// The §3.4.1 window-size rule:
    /// `W_v = max(16, next_pow2(ceil(file_size / 65_536)))`.
    ///
    /// Targets ≈65,536 windows, minimum 16 bytes, **no upper clamp** — which
    /// is the one place this rule departs from the prototype that measured it,
    /// and it is deliberate. With `W_v` capped, the window *count* grows
    /// without bound above the size at which the cap binds (a 1 GiB file would
    /// carry 262,144 windows at a 4,096-byte cap), and the field's whole
    /// justification is that it is bounded. Uncapped, the count is
    /// [`MAX_VALUE_WINDOWS`](crate::features::limits::MAX_VALUE_WINDOWS) for
    /// every input that exists, at the cost of a coarser window above a
    /// quarter of a gigabyte, where the plates that read it are drawing many
    /// kilobytes per pixel anyway.
    ///
    /// One consequence is worth stating where it can be missed: `W_v`
    /// overtakes `W_e` at exactly 4 GiB, since [`EntropyCurve`]'s window is
    /// clamped at 65,536 and this one is not. Below 4 GiB the value curve is
    /// the finer of the two; at 4 GiB they are equal; above it the value curve
    /// is the *coarser*. §4.2's rollup is phrased in terms of "the finer of
    /// the two" precisely so the ordering may swap.
    ///
    /// The only ceiling here is representational: `window` is a `u32`, so the
    /// rule saturates at
    /// [`VALUE_WINDOW_MAX`](crate::features::limits::VALUE_WINDOW_MAX) above
    /// 128 TiB. That is not the prototype's clamp — it binds four hundred
    /// times past the 1 TiB §3.4.1's arithmetic was verified to, and the
    /// window-count bound survives it.
    #[must_use]
    pub fn window_size_for(file_size: u64) -> u32 {
        let target = file_size
            .div_ceil(VALUE_WINDOW_TARGET_COUNT)
            .next_power_of_two()
            .max(u64::from(VALUE_WINDOW_MIN));
        u32::try_from(target).unwrap_or(VALUE_WINDOW_MAX)
    }

    /// Window count for a file, applying §3.4's tail and tiny-file rules with
    /// `W_v` (§3.4.1).
    #[must_use]
    pub fn window_count_for(file_size: u64) -> u64 {
        window_count_for_width(file_size, u64::from(Self::window_size_for(file_size)))
    }

    /// File-offset range `[start, end)` covered by window `index`, derived
    /// exactly as [`EntropyCurve::window_range`] derives its own: window `i`
    /// starts at `i·W_v`, and the last window runs to `file_size`, which
    /// expresses the merged tail without storing it.
    ///
    /// Returns `None` when `index` is past the end of the curve, or when the
    /// packed field does not decode.
    ///
    /// **Cost:** O(1) — it reads the window count off the *encoded* length
    /// (see [`ValueCurve::len`]) and never decodes. That matters because the
    /// obvious consumer loop is per rendered cell: §7.3.4's interpolated read
    /// evaluates this at every cell midpoint, which is 262,144 calls at 512²
    /// and 4.2 million at 2048². A consumer that also needs the *values*
    /// should call [`ValueCurve::values`] **once** and index the result rather
    /// than decoding 128 KiB per cell.
    ///
    /// # Errors
    /// [`CodecError`] if `values_b64` is not base64 of whole 2-byte pairs.
    pub fn window_range(
        &self,
        index: usize,
        file_size: u64,
    ) -> Result<Option<(u64, u64)>, CodecError> {
        let Some(last) = self.len()?.checked_sub(1) else {
            return Ok(None);
        };
        if index > last {
            return Ok(None);
        }
        let width = u64::from(self.window);
        let start = (index as u64).saturating_mul(width);
        let end = if index == last {
            file_size
        } else {
            start.saturating_add(width)
        };
        Ok(Some((start, end.max(start))))
    }

    /// §3.4.1's per-window pair, from the window's byte histogram:
    ///
    /// ```text
    /// mean = (Σ_b b + n/2) / n                                 // 0..=255
    /// mad2 = min(255, (2·Σ_b |b − mean| + n/2) / n)            // 0..=255
    /// ```
    ///
    /// Both are exact integers, rounded half up through the one rounding rule
    /// in the tree ([`quant::round_half_up_div`]) — invariant B2 (§2.2) leaves
    /// no room for a float here, and none is needed. The deviation is measured
    /// against the **rounded integer mean**, not the exact rational one, which
    /// is what makes the pair computable from a histogram alone with no second
    /// pass over the bytes (§4.2).
    ///
    /// `mad2` fits its `u8` for every window that can exist: the mean absolute
    /// deviation about the mean of a byte window cannot exceed 127.5, so twice
    /// it cannot exceed 255. **The `min(255, …)` is a bound proof made
    /// executable, not a reachable case** (§3.4.1). The extremal window is
    /// `n = 2` with bytes `{0, 255}`, and it lands exactly on the boundary
    /// rather than over it: `mean = 128`, `Σ|b − mean| = 255`, `mad2 = 255`.
    /// The clamp stays because clamping a `u8` field costs nothing and an
    /// implementation measuring deviation against the *exact* rational mean
    /// could round differently; nothing here should be read as a wrap hazard,
    /// and no test asserts 256.
    ///
    /// `None` for an empty window, which the window geometry never produces.
    #[must_use]
    pub fn window_values(histogram: &[u64; 256]) -> Option<(u8, u8)> {
        Self::window_values_over(
            histogram
                .iter()
                .enumerate()
                .map(|(value, count)| (value as u8, *count)),
        )
    }

    /// [`ValueCurve::window_values`] over a listing of the histogram's bins.
    ///
    /// The fused pass (§4.2) keeps the finer window's histogram sparse — a
    /// 16-byte window touches at most 16 of the 256 bins, and sweeping all 256
    /// three times per window would multiply the pass's per-byte cost by
    /// nearly fifty on small inputs. This is that sweep, over whichever bins a
    /// caller can prove hold the whole window: the arithmetic is one
    /// implementation, so the sparse producer and the dense reference cannot
    /// disagree. Bins may be listed in any order and zero counts are
    /// permitted; integer sums are exact, so neither changes the result.
    pub(crate) fn window_values_over<I>(bins: I) -> Option<(u8, u8)>
    where
        I: Iterator<Item = (u8, u64)> + Clone,
    {
        let mut total = 0u128;
        let mut weighted = 0u128;
        for (value, count) in bins.clone() {
            let count = u128::from(count);
            total += count;
            weighted += count * u128::from(value);
        }
        if total == 0 {
            return None;
        }
        let mean = quant::round_half_up_div(weighted, total)?;
        // `weighted ≤ 255·total`, so the rounded mean is at most 255 and the
        // cast is exact; `unwrap_or` keeps §9.6's no-panic rule true of a
        // caller that hands in a histogram no window could produce.
        let mean = u8::try_from(mean).unwrap_or(u8::MAX);
        let mut deviation = 0u128;
        for (value, count) in bins {
            deviation += u128::from(count) * u128::from(value.abs_diff(mean));
        }
        let mad2 = quant::round_half_up_div(2 * deviation, total)?;
        Some((mean, u8::try_from(mad2).unwrap_or(u8::MAX)))
    }

    /// §3.4.1's curve over a whole buffer: the window rule applied to
    /// `bytes.len()`, each window's pair from [`ValueCurve::window_values`].
    ///
    /// **Test support only.** The shipping producer is the fused pass (§4.2),
    /// which never materializes a window's bytes and computes this
    /// incrementally; this is for hand-built `Features` samples, which need a
    /// curve that satisfies §3.9's geometry check and were otherwise
    /// re-implementing the window walk once per test tree. One implementation,
    /// for the reason §3.4.1 gives about the window-count rule: two copies is
    /// how they drift apart.
    ///
    /// Behind the `test-support` feature rather than public, because invariant
    /// B1 (§2.2) says a renderer consumes `Features` and never bytes — no
    /// shipped render build resolves this function.
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn for_bytes(bytes: &[u8]) -> Self {
        let file_size = bytes.len() as u64;
        let window = Self::window_size_for(file_size);
        let count = Self::window_count_for(file_size);
        let width = u64::from(window);
        let pairs: Vec<(u8, u8)> = (0..count)
            .map(|index| {
                let start = index * width;
                let end = if index + 1 == count {
                    file_size
                } else {
                    start + width
                };
                let mut histogram = [0u64; 256];
                for byte in &bytes[start as usize..end as usize] {
                    histogram[usize::from(*byte)] += 1;
                }
                Self::window_values(&histogram).expect("a window is never empty")
            })
            .collect();
        Self::from_pairs(window, &pairs)
    }

    /// Pack a pair list.
    #[must_use]
    pub fn from_pairs(window: u32, pairs: &[(u8, u8)]) -> Self {
        let mut raw = Vec::with_capacity(pairs.len() * VALUE_PAIR_BYTES);
        for (mean, mad2) in pairs {
            raw.push(*mean);
            raw.push(*mad2);
        }
        ValueCurve {
            window,
            values_b64: codec::encode_bytes(&raw),
        }
    }

    /// Unpack the pair list, in file-offset order.
    ///
    /// # Errors
    /// [`CodecError`] if the field is not base64 of a whole number of 2-byte
    /// `(mean, mad2)` pairs.
    pub fn values(&self) -> Result<Vec<(u8, u8)>, CodecError> {
        let raw = self.raw()?;
        Ok(raw
            .chunks_exact(VALUE_PAIR_BYTES)
            .map(|c| (c[0], c[1]))
            .collect())
    }

    /// Number of packed windows, in O(1): base64 length → byte length is exact
    /// arithmetic (§3.8 pins the standard alphabet *with* padding, so the
    /// encoded length is `4·ceil(bytes/3)` and the padding says which of the
    /// three residues it is).
    ///
    /// **This does not validate the payload.** A field of the right length
    /// carrying characters outside the alphabet reports a count here and fails
    /// in [`ValueCurve::values`], which is what
    /// [`Features::verify`](crate::features::Features::verify) calls — so a
    /// hostile sidecar is still rejected before any consumer sees it, and the
    /// per-cell accessors stay free. Any shape the arithmetic cannot account
    /// for falls back to the decoder, so the error a caller gets is the exact
    /// one the codec would have produced.
    ///
    /// # Errors
    /// As [`ValueCurve::values`], for a field the arithmetic rejects.
    pub fn len(&self) -> Result<usize, CodecError> {
        match self.encoded_pair_count() {
            Some(count) => Ok(count),
            None => Ok(self.raw()?.len() / VALUE_PAIR_BYTES),
        }
    }

    /// The window count implied by the *encoded* length, or `None` when the
    /// text is not canonical padded base64 of an even number of bytes.
    fn encoded_pair_count(&self) -> Option<usize> {
        let encoded = self.values_b64.len();
        if encoded % 4 != 0 {
            return None;
        }
        let padding = self
            .values_b64
            .as_bytes()
            .iter()
            .rev()
            .take(2)
            .take_while(|byte| **byte == b'=')
            .count();
        let bytes = (encoded / 4) * 3 - padding;
        (bytes % VALUE_PAIR_BYTES == 0).then_some(bytes / VALUE_PAIR_BYTES)
    }

    /// True when no window is packed — the state [`ValueCurve::empty`] carries
    /// and the correct value for a zero-length file.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values_b64.is_empty()
    }

    /// The decoded bytes, checked for the 2-byte record alignment §3.4.1 fixes.
    fn raw(&self) -> Result<Vec<u8>, CodecError> {
        const FIELD: &str = "bytes.value_curve.values_b64";
        let raw = codec::decode_bytes(FIELD, &self.values_b64)?;
        if raw.len() % VALUE_PAIR_BYTES != 0 {
            return Err(CodecError::Misaligned {
                field: FIELD,
                unit: VALUE_PAIR_BYTES,
                bytes: raw.len(),
            });
        }
        Ok(raw)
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
    use crate::features::limits::{
        MAX_VALUE_WINDOWS, VALUE_CURVE_MAX_BASE64_BYTES, VALUE_CURVE_MAX_RAW_BYTES,
    };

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

    // -----------------------------------------------------------------------
    // Byte-value curve (§3.4.1)
    // -----------------------------------------------------------------------

    #[test]
    fn value_window_rule_has_no_upper_clamp() {
        // The 16-byte floor, and the sizes at which it stops binding.
        assert_eq!(ValueCurve::window_size_for(0), 16);
        assert_eq!(ValueCurve::window_size_for(1), 16);
        assert_eq!(ValueCurve::window_size_for(1_048_576), 16);
        assert_eq!(ValueCurve::window_size_for(1_048_577), 32);
        // …then next_pow2(ceil(size / 65,536)) takes over, unbounded.
        assert_eq!(ValueCurve::window_size_for(1 << 22), 64);
        assert_eq!(ValueCurve::window_size_for(1 << 24), 256);
        // The prototype clamped at 4,096, which binds at 256 MiB. §3.4.1 does
        // not: past that size the window keeps doubling and the *count* stays
        // bounded, which is the whole justification for the field.
        assert_eq!(ValueCurve::window_size_for(256 * 1_024 * 1_024), 4_096);
        assert_eq!(ValueCurve::window_size_for(1 << 30), 16_384);
        assert_eq!(ValueCurve::window_size_for(1 << 40), 16_777_216);
        // Only the `u32` field itself is a ceiling, and it binds at 128 TiB —
        // four hundred times past the largest size §3.4.1 evaluated.
        assert_eq!(ValueCurve::window_size_for(1 << 47), 1 << 31);
        assert_eq!(ValueCurve::window_size_for(u64::MAX), 1 << 31);
    }

    /// §3.4.1's bound, evaluated the way §3.4.1 says it was: at every size
    /// from 1 byte to 1 TiB. Every power of two and every power of two ± 1,
    /// plus the exact rule boundaries, which is where an off-by-one would sit.
    #[test]
    fn value_curve_is_bounded_from_one_byte_to_a_tebibyte() {
        let mut sizes: Vec<u64> = Vec::new();
        for exponent in 0..=40u32 {
            let size = 1u64 << exponent;
            sizes.extend([size.saturating_sub(1), size, size + 1]);
            // The rule's own boundaries: where next_pow2 steps.
            sizes.push(size.saturating_mul(VALUE_WINDOW_TARGET_COUNT));
            sizes.push(size.saturating_mul(VALUE_WINDOW_TARGET_COUNT) + 1);
        }
        sizes.retain(|size| *size > 0 && *size <= 1 << 40);
        sizes.sort_unstable();
        sizes.dedup();

        let mut widest = 0u64;
        for size in sizes {
            let windows = ValueCurve::window_count_for(size);
            assert!(
                windows <= MAX_VALUE_WINDOWS,
                "{size} bytes → {windows} windows, over the {MAX_VALUE_WINDOWS} bound (§3.4.1)"
            );
            let raw = windows as usize * VALUE_PAIR_BYTES;
            assert!(raw <= VALUE_CURVE_MAX_RAW_BYTES, "{size} bytes → {raw} raw");
            widest = widest.max(windows);
        }
        // The bound is tight, not merely true: some size in the sweep reaches
        // it, or the constant would be describing nothing.
        assert_eq!(widest, MAX_VALUE_WINDOWS);
        // …and §3.4.1's encoded ceiling is what base64 of the raw ceiling is.
        assert_eq!(VALUE_CURVE_MAX_RAW_BYTES, 131_072);
        assert_eq!(VALUE_CURVE_MAX_BASE64_BYTES, 174_764);
        assert_eq!(
            codec::encode_bytes(&vec![0u8; VALUE_CURVE_MAX_RAW_BYTES]).len(),
            VALUE_CURVE_MAX_BASE64_BYTES,
            "under 175 KB, always (§3.4.1, §12.4)"
        );
    }

    /// §3.4.1's measured cost table, reproduced from the rule alone: three
    /// real sidecars whose window size, window count and encoded length the
    /// design states to the byte, and a fourth to the kilobyte.
    ///
    /// This is the cheapest available check that the *implemented* rule is the
    /// *measured* rule: the prototype's clamped version agrees on the first
    /// three and disagrees on nothing here, but a floor, a target count or a
    /// rounding direction off by one moves every row.
    #[test]
    fn the_measured_cost_table_of_the_design_falls_out_of_the_rule() {
        // (subject, file size, W_v, windows, encoded bytes) — §3.4.1.
        let rows = [
            ("ls, 195 KB", 195_312u64, 16u32, 12_207u64, 32_552usize),
            ("kernel32.dll, 450 KB", 450_000, 16, 28_125, 75_000),
            ("bat, 6.07 MB", 6_072_704, 128, 47_443, 126_516),
        ];
        for (subject, size, window, windows, encoded) in rows {
            assert_eq!(ValueCurve::window_size_for(size), window, "{subject}: W_v");
            assert_eq!(
                ValueCurve::window_count_for(size),
                windows,
                "{subject}: window count"
            );
            let packed = ValueCurve::from_pairs(window, &vec![(0, 0); windows as usize]);
            assert_eq!(
                packed.values_b64.len(),
                encoded,
                "{subject}: encoded length"
            );
        }
        // libLLVM.so, 144 MB → "~94 KB" — the row the design quotes rounded.
        let big = ValueCurve::window_count_for(144_000_000) as usize;
        let encoded = ValueCurve::from_pairs(4_096, &vec![(0, 0); big])
            .values_b64
            .len();
        assert_eq!(ValueCurve::window_size_for(144_000_000), 4_096);
        assert!(
            (93_000..=95_000).contains(&encoded),
            "libLLVM.so: {encoded} encoded bytes, §3.4.1 says ~94 KB"
        );
    }

    /// §3.4.1's "one consequence worth stating where it can be missed":
    /// `W_v` overtakes `W_e` at exactly 4 GiB.
    #[test]
    fn the_value_curve_is_the_finer_one_below_four_gibibytes() {
        const FOUR_GIB: u64 = 4 * 1_024 * 1_024 * 1_024;
        for size in [1u64, 4_096, 195 << 10, 6 << 20, 144 << 20, 1 << 30] {
            assert!(
                ValueCurve::window_size_for(size) < EntropyCurve::window_size_for(size),
                "{size} bytes: the value curve should be the finer of the two"
            );
        }
        assert_eq!(
            ValueCurve::window_size_for(FOUR_GIB),
            EntropyCurve::window_size_for(FOUR_GIB),
            "the two are equal at exactly 4 GiB"
        );
        for size in [FOUR_GIB + 1, 8 << 30, 1 << 40] {
            assert!(
                ValueCurve::window_size_for(size) > EntropyCurve::window_size_for(size),
                "{size} bytes: above 4 GiB the value curve is the coarser one"
            );
        }
    }

    #[test]
    fn value_window_count_applies_the_tail_and_tiny_file_rules() {
        // Tiny-file rule: one window for the whole file (W_v = 16).
        assert_eq!(ValueCurve::window_count_for(0), 0);
        assert_eq!(ValueCurve::window_count_for(1), 1);
        assert_eq!(ValueCurve::window_count_for(15), 1);
        assert_eq!(ValueCurve::window_count_for(16), 1);
        assert_eq!(ValueCurve::window_count_for(64), 4);
        // Tail ≥ W_v/4 (4 bytes) survives as its own window …
        assert_eq!(ValueCurve::window_count_for(64 + 4), 5);
        // … a shorter tail merges into the previous window.
        assert_eq!(ValueCurve::window_count_for(64 + 3), 4);
        assert_eq!(ValueCurve::window_count_for(64 + 1), 4);
        // The geometry the curve reports back agrees with the rule, merged
        // tail included: the last window runs to EOF.
        let file_size = 64 + 3;
        let curve = ValueCurve::from_pairs(ValueCurve::window_size_for(file_size), &[(0, 0); 4]);
        assert_eq!(curve.window_range(0, file_size).unwrap(), Some((0, 16)));
        assert_eq!(curve.window_range(2, file_size).unwrap(), Some((32, 48)));
        assert_eq!(curve.window_range(3, file_size).unwrap(), Some((48, 67)));
        assert_eq!(curve.window_range(4, file_size).unwrap(), None);
    }

    /// §11.8: the per-window pair against a **rational** reference — exact
    /// fractions, no floats, no shared arithmetic with the code under test.
    ///
    /// The reference evaluates §3.4.1's two formulas as rationals and rounds
    /// half up by comparing `2·numerator` against `denominator`, which is a
    /// different computation from `round_half_up_div`'s single division. It
    /// includes the extremal window §3.4.1 calls out, `n = 2, {0, 255}`, which
    /// must produce exactly 255 — and which is asserted as a *maximum*, never
    /// as a saturation: nothing here expects 256.
    #[test]
    fn value_pairs_match_a_rational_reference() {
        for (name, bytes) in rational_reference_windows() {
            let expected = rational_pair(&bytes).expect("windows are non-empty");
            let produced =
                ValueCurve::window_values(&histogram_of(&bytes)).expect("windows are non-empty");
            assert_eq!(produced, expected, "{name}: §3.4.1's pair");
        }

        // The extremal window, stated as its own case with its arithmetic
        // written out (§3.4.1): mean = (255 + 1)/2 = 128,
        // Σ|b − mean| = 128 + 127 = 255, mad2 = (2·255 + 1)/2 = 255.
        let extremal =
            ValueCurve::window_values(&histogram_of(&[0, 255])).expect("two bytes are a window");
        assert_eq!(extremal, (128, 255));
        assert_eq!(rational_pair(&[0, 255]), Some((128, 255)));
    }

    /// The bound behind §3.4.1's `min(255, …)`, brute-forced: over every
    /// two-value multiset for `n ∈ [2, 8]` and 200,000 pseudo-random
    /// multisets, the maximum `mad2` is **exactly 255** and the clamp never
    /// binds.
    ///
    /// The two-value sweep is exhaustive in the parameter that matters and
    /// argued down from the parameter that does not: `mad2` is invariant under
    /// translating a window's bytes (the integer mean translates exactly with
    /// them), so the space of two-value multisets is covered by every
    /// *difference* `d = b − a` at every split, plus the translation
    /// invariance itself, which is checked here rather than assumed. `n = 2`
    /// is swept over all 65,536 ordered pairs regardless, because that is
    /// where the maximum lives.
    #[test]
    fn mad2_never_exceeds_255_and_the_clamp_never_binds() {
        let mut maximum = 0u8;
        let mut check = |bytes: &[u8]| {
            let (_, mad2) =
                ValueCurve::window_values(&histogram_of(bytes)).expect("non-empty window");
            // Unclamped, in u128, exactly as §3.4.1 writes it before the min.
            let n = bytes.len() as u128;
            let sum: u128 = bytes.iter().map(|b| u128::from(*b)).sum();
            let mean = quant::round_half_up_div(sum, n).expect("n > 0");
            let deviation: u128 = bytes.iter().map(|b| u128::from(*b).abs_diff(mean)).sum();
            let unclamped = quant::round_half_up_div(2 * deviation, n).expect("n > 0");
            assert!(
                unclamped <= 255,
                "the clamp bound at {unclamped} for {bytes:?} — §3.4.1 says it cannot"
            );
            assert_eq!(u128::from(mad2), unclamped, "the clamp altered {bytes:?}");
            maximum = maximum.max(mad2);
        };

        // Every ordered pair at n = 2.
        for low in 0..=255u8 {
            for high in 0..=255u8 {
                check(&[low, high]);
            }
        }
        // Every difference at every split for n ∈ [3, 8] …
        for n in 3..=8usize {
            for split in 1..n {
                for difference in 0..=255u8 {
                    let mut window = vec![0u8; split];
                    window.resize(n, difference);
                    check(&window);
                }
            }
        }
        // … and the translation invariance that argument rests on.
        for base in [1u8, 7, 64, 127, 200] {
            for difference in 0..=(255 - base) {
                for split in 1..5usize {
                    let mut low = vec![0u8; split];
                    low.resize(5, difference);
                    let mut shifted = vec![base; split];
                    shifted.resize(5, base + difference);
                    let plain = ValueCurve::window_values(&histogram_of(&low)).expect("n > 0");
                    let moved = ValueCurve::window_values(&histogram_of(&shifted)).expect("n > 0");
                    assert_eq!(plain.1, moved.1, "mad2 moved under translation");
                    assert_eq!(plain.0 + base, moved.0, "the mean did not translate");
                }
            }
        }
        // 200,000 pseudo-random multisets, deterministic (§6.2: no ambient
        // entropy, in tests either).
        let mut state = 0x5eed_1234_9abc_def0u64;
        let mut next = move || {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        };
        let sizes = [2usize, 3, 5, 8, 13, 16, 64, 255, 256];
        for index in 0..200_000usize {
            let n = sizes[index % sizes.len()];
            let window: Vec<u8> = (0..n).map(|_| (next() & 0xff) as u8).collect();
            check(&window);
        }
        assert_eq!(
            maximum, 255,
            "the maximum mad2 over every window swept is exactly 255 (§3.4.1)"
        );
    }

    #[test]
    fn value_curve_round_trip_and_bad_packing() {
        let pairs = [(0u8, 0u8), (128, 255), (255, 1)];
        let curve = ValueCurve::from_pairs(64, &pairs);
        assert_eq!(curve.window, 64);
        assert_eq!(curve.values().unwrap(), pairs.to_vec());
        assert_eq!(curve.len().unwrap(), 3);
        assert!(!curve.is_empty());
        assert!(ValueCurve::empty().is_empty());
        assert_eq!(ValueCurve::empty().len().unwrap(), 0);
        assert_eq!(ValueCurve::empty().window, 16);
        // Two bytes per window, exactly (§3.4.1): an odd length is a decode
        // error rather than a silently dropped byte.
        let ragged = ValueCurve {
            window: 16,
            values_b64: codec::encode_bytes(&[1, 2, 3]),
        };
        assert!(matches!(
            ragged.values(),
            Err(CodecError::Misaligned {
                unit: 2,
                bytes: 3,
                ..
            })
        ));
        assert!(matches!(
            ragged.len(),
            Err(CodecError::Misaligned { unit: 2, .. })
        ));
        let bogus = ValueCurve {
            window: 16,
            values_b64: "not base64!!".to_owned(),
        };
        assert!(matches!(bogus.values(), Err(CodecError::Base64 { .. })));
    }

    /// [`ValueCurve::len`] reads the window count off the *encoded* length, so
    /// it must agree with the decoder for every base64 padding residue — and
    /// must fall back to the decoder for a shape the arithmetic cannot account
    /// for.
    ///
    /// The cost is the point: §7.3.4's interpolated read evaluates
    /// `window_range` per rendered cell, which is 262,144 calls at 512², so a
    /// whole-field decode per call would be 32 GiB of base64 work per render.
    #[test]
    fn the_window_count_is_read_off_the_encoded_length() {
        for windows in [0usize, 1, 2, 3, 4, 5, 6, 7, 100, 4_095, 65_536] {
            let curve = ValueCurve::from_pairs(16, &vec![(7, 9); windows]);
            assert_eq!(curve.len().unwrap(), windows, "{windows} windows");
            assert_eq!(
                curve.len().unwrap(),
                codec::decode_bytes("t", &curve.values_b64).unwrap().len() / 2,
                "{windows} windows: the O(1) count disagrees with the decode"
            );
        }
        // An odd packed length has no whole pair count, so the arithmetic
        // declines and the decoder names the failure.
        let ragged = ValueCurve {
            window: 16,
            values_b64: codec::encode_bytes(&[1, 2, 3]),
        };
        assert!(matches!(
            ragged.len(),
            Err(CodecError::Misaligned {
                unit: 2,
                bytes: 3,
                ..
            })
        ));
        // A field whose *length* is right but whose payload is not base64
        // counts here and fails in `values()` — the documented split, and the
        // reason `Features::verify` decodes rather than counting.
        let shaped = ValueCurve {
            window: 16,
            values_b64: "!!!!!!!!".to_owned(), // 8 chars → 6 bytes → 3 pairs
        };
        assert_eq!(shaped.len().unwrap(), 3);
        assert!(matches!(shaped.values(), Err(CodecError::Base64 { .. })));
        assert_eq!(shaped.window_range(0, 40).unwrap(), Some((0, 16)));
        assert_eq!(shaped.window_range(2, 40).unwrap(), Some((32, 40)));
        assert_eq!(shaped.window_range(3, 40).unwrap(), None);
    }

    /// A histogram of a window's bytes, for the arithmetic tests.
    fn histogram_of(bytes: &[u8]) -> [u64; 256] {
        let mut histogram = [0u64; 256];
        for byte in bytes {
            histogram[usize::from(*byte)] += 1;
        }
        histogram
    }

    /// §3.4.1's pair, evaluated in exact rational arithmetic.
    ///
    /// Deliberately *not* routed through `quant::round_half_up_div`: this is
    /// the oracle, so it rounds by comparing twice the remainder against the
    /// denominator, which is a different computation from a single division.
    fn rational_pair(bytes: &[u8]) -> Option<(u8, u8)> {
        let n = u128::try_from(bytes.len()).ok()?;
        if n == 0 {
            return None;
        }
        // mean = round_half_up(Σ b / n), as a rational.
        let sum: u128 = bytes.iter().map(|byte| u128::from(*byte)).sum();
        let mean = round_half_up_rational(sum, n);
        let mean_u8 = u8::try_from(mean).ok()?;
        // mad2 = round_half_up(2 · Σ |b − mean| / n), as a rational.
        let deviation: u128 = bytes
            .iter()
            .map(|byte| u128::from(*byte).abs_diff(mean))
            .sum();
        let mad2 = round_half_up_rational(2 * deviation, n).min(255);
        Some((mean_u8, u8::try_from(mad2).ok()?))
    }

    /// `round_half_up(numerator / denominator)` by remainder comparison.
    fn round_half_up_rational(numerator: u128, denominator: u128) -> u128 {
        let quotient = numerator / denominator;
        let remainder = numerator % denominator;
        if 2 * remainder >= denominator {
            quotient + 1
        } else {
            quotient
        }
    }

    /// The windows the rational reference is run over: the shapes where a
    /// rounding rule, a clamp or a mean/deviation mix-up would show.
    fn rational_reference_windows() -> Vec<(&'static str, Vec<u8>)> {
        let mut cases: Vec<(&'static str, Vec<u8>)> = vec![
            ("one byte", vec![7]),
            ("two extremes", vec![0, 255]),
            ("all zeros", vec![0; 16]),
            ("all 255", vec![255; 16]),
            ("mean rounds up at .5", vec![0, 1]),
            ("mean rounds up at .5, higher", vec![200, 201]),
            ("mad2 rounds up at .5", vec![0, 0, 1, 2]),
            ("three values, odd n", vec![3, 200, 17]),
            ("odd n, no tie", vec![1, 2, 4, 8, 16]),
            ("two clusters", vec![10, 10, 10, 250, 250, 250]),
        ];
        // A full window of every byte value, and a lopsided one.
        cases.push(("full alphabet", (0..=255u8).collect()));
        let mut lopsided: Vec<u8> = vec![0; 250];
        lopsided.extend([255; 6]);
        cases.push(("250 zeros, 6 × 255", lopsided));
        // Deterministic pseudo-random windows of several lengths.
        let mut state = 0x1234_5678_9abc_def0u64;
        let mut next = move || {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            ((z ^ (z >> 31)) & 0xff) as u8
        };
        for (name, len) in [
            ("noise, 16", 16usize),
            ("noise, 17", 17),
            ("noise, 19", 19),
            ("noise, 256", 256),
            ("noise, 4096", 4_096),
        ] {
            cases.push((name, (0..len).map(|_| next()).collect()));
        }
        cases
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
