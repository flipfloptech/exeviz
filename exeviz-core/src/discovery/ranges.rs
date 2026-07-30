//! Range coalescing and the 64-entry cap (design §4.4.5).
//!
//! A function's claimed bytes arrive from [`ClaimSet`](super::image::ClaimSet)
//! already sorted, disjoint and maximal — that is what "adjacent/overlapping
//! intervals coalesced" means, and merging happens as bytes are claimed rather
//! than in a pass afterwards. What is left is the cap: `Function::ranges`
//! carries at most [`MAX_FUNCTION_RANGES`] entries (§3.5), and a function with
//! more of them — a cold-split, ICF-folded or jump-table-islanded body — has
//! its narrowest gaps swallowed until it fits.

use crate::features::limits::MAX_FUNCTION_RANGES;

/// Apply §4.4.5's cap to one function's coalesced ranges.
///
/// Returns the capped ranges and whether the cap bound (the caller emits one
/// [`FunctionRangeCapReached`](crate::features::WarningCode::FunctionRangeCapReached)
/// per file, not per function).
///
/// §4.4.5 says "the two consecutive ranges with the smallest gap are merged
/// (ties: lower VA) repeatedly until 64 remain". That process is implemented
/// here as one selection rather than a loop, and the two are the same
/// function: merging ranges `i` and `i+1` replaces them with `[start_i,
/// end_{i+1})`, which leaves gaps `i-1` and `i+1` **unchanged** — no merge can
/// create or resize another gap — so repeatedly removing the smallest gap is
/// exactly "remove the `n − 64` smallest gaps", with ties resolved by taking
/// the lower-VA gap first. The loop would be O(n²) on a function with 100,000
/// islands, which the decode budget permits; this is O(n log n).
///
/// Merged ranges span their gaps, and `claimed_len` keeps the exact claimed
/// byte count — it is computed from the claim set, never from these ranges,
/// which is why §3.5 can say `claimed_len ≤ Σ range lengths`.
pub(crate) fn cap_ranges(ranges: Vec<(u64, u64)>) -> (Vec<(u64, u64)>, bool) {
    if ranges.len() <= MAX_FUNCTION_RANGES {
        return (ranges, false);
    }
    // Gap `i` sits between range `i` and range `i + 1`.
    let mut gaps: Vec<(u64, usize)> = ranges
        .windows(2)
        .enumerate()
        .map(|(index, pair)| {
            let end = pair[0].0.saturating_add(pair[0].1);
            (pair[1].0.saturating_sub(end), index)
        })
        .collect();
    // (gap asc, index asc) — the index is the "ties: lower VA" rule, since
    // ranges are sorted by start VA.
    gaps.sort_unstable();

    let to_merge = ranges.len() - MAX_FUNCTION_RANGES;
    let mut merged = vec![false; gaps.len()];
    for (_, index) in gaps.into_iter().take(to_merge) {
        merged[index] = true;
    }

    let mut out: Vec<(u64, u64)> = Vec::with_capacity(MAX_FUNCTION_RANGES);
    let mut start = ranges[0].0;
    for (index, range) in ranges.iter().enumerate() {
        let end = range.0.saturating_add(range.1);
        // `merged[index]` is the gap *after* this range; the last range has
        // no gap after it and always closes.
        if merged.get(index).copied().unwrap_or(false) {
            continue;
        }
        out.push((start, end.saturating_sub(start)));
        if let Some(next) = ranges.get(index + 1) {
            start = next.0;
        }
    }
    debug_assert_eq!(out.len(), MAX_FUNCTION_RANGES, "§4.4.5 leaves exactly 64");
    (out, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Below the cap, nothing moves.
    #[test]
    fn small_range_lists_pass_through() {
        let ranges = vec![(0x1000, 0x10), (0x2000, 0x20)];
        let (out, capped) = cap_ranges(ranges.clone());
        assert_eq!(out, ranges);
        assert!(!capped);
    }

    /// The smallest gaps go first, and the result is exactly 64 ranges that
    /// still cover every original byte.
    #[test]
    fn the_narrowest_gaps_are_swallowed_first() {
        // 100 ranges of 16 bytes; gap widths cycle 8, 4096, 8, 4096 … so the
        // 8-byte gaps must be the ones that go.
        let mut ranges = Vec::new();
        let mut va = 0x40_0000u64;
        for index in 0..100u64 {
            ranges.push((va, 16));
            va += 16 + if index % 2 == 0 { 8 } else { 4096 };
        }
        let (out, capped) = cap_ranges(ranges.clone());
        assert!(capped);
        assert_eq!(out.len(), MAX_FUNCTION_RANGES);
        // Coverage: the capped ranges span every original range.
        for (start, len) in &ranges {
            let end = start + len;
            assert!(
                out.iter()
                    .any(|(s, l)| *s <= *start && start + len <= s + l),
                "[{start:#x},{end:#x}) is not covered"
            );
        }
        // Still sorted, disjoint and non-adjacent — `finalize()` checks all
        // three (§3.9).
        for pair in out.windows(2) {
            assert!(pair[0].0 + pair[0].1 < pair[1].0);
        }
    }

    /// Equal gaps everywhere: the tie rule takes the lower VA first, so the
    /// merges land at the bottom of the range list.
    #[test]
    fn equal_gaps_merge_from_the_bottom() {
        let ranges: Vec<(u64, u64)> = (0..66u64).map(|index| (index * 32, 16)).collect();
        let (out, capped) = cap_ranges(ranges);
        assert!(capped);
        assert_eq!(out.len(), MAX_FUNCTION_RANGES);
        // Two merges, both at the bottom, so the first output range spans the
        // first three inputs — [0,16), [32,48), [64,80) — and the second is
        // the untouched fourth.
        assert_eq!(out[0], (0, 80));
        assert_eq!(out[1], (96, 16));
    }
}
