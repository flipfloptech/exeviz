//! Cell geometry (design §7.3.1), the Features-only cell entropy (§7.3.4), and
//! the normative cell-ownership rule (§7.3.5).
//!
//! Cells in Hilbert-index order are cells in file-offset order, so everything a
//! cell needs is a coordinated sweep with **O(1) state per cell**. Nothing here
//! materializes a per-cell histogram, and nothing here reads a byte of the
//! input file: the class map, the entropy curve and the function ranges are all
//! sidecar fields (invariant B1, §2.2).
//!
//! Two cursors live here; the class-run field that used to be a third is
//! [`drivers::RunField`](super::drivers::RunField), because §7.3.3's driver
//! record wants far more from the class map than a majority.
//!
//! * [`EntropyCursor`] — §7.3.4's exact integer coverage-weighted mean over
//!   `EntropyCurve` windows, round-half-up, in `u128`. It is the streaming form
//!   of [`EntropyCurve::mean_q`] — the schema's is the definition
//!   (`Section::entropy_q` is the same function over a section's range, §3.3),
//!   this one is the fast walk, and
//!   `the_streaming_mean_agrees_with_the_schemas_own_over_real_cell_geometry`
//!   holds the two equal **over the cell geometry the plate really walks** —
//!   `CellGeometry::range`'s one-byte-different widths and its sub-grid regime,
//!   where consecutive cells repeat a byte — rather than over a uniform stride,
//!   which is what the first version of that test used and which exercises
//!   neither shape. §7.3.4 is explicit that this is the *mean* and that the
//!   value curve is read by interpolation instead: two rules for two jobs, and
//!   the entropy half is a mean because `finalize()` verifies it against
//!   `Section::entropy_q`.
//! * [`OwnerSweep`] — §7.3.5's cell-ownership rule, an interval sweep over
//!   every function's ranges translated VA→offset (§4.8).
//!
//! # The ownership rule, restated because it is normative
//!
//! For each cell the candidates are the functions covering at least one of its
//! bytes, **plus a synthetic no-owner candidate** accruing every byte covered
//! by no function. Most bytes wins; a tie *among functions* goes to the lower
//! function index; a tie *between a function and no-owner* goes to the
//! function. The last clause is load-bearing rather than decorative: at one
//! byte per cell — any file over ~4 MiB — a function ending mid-cell against
//! padding produces such a tie at roughly half of all function boundaries, and
//! resolving those to no-owner would erase half of every function seam
//! (§7.3.7).
//!
//! Ownership is a total partition, which is what gives every grid edge a
//! well-defined boundary status — the property the seams are extracted from.

use exeviz_core::features::quant::round_half_up_div;
use exeviz_core::features::EntropyCurve;

use crate::address::AddressMap;

/// Fixed step budget for [`CellGeometry::index_of`]'s walk.
///
/// **One step is what the walk has ever needed**, measured over 20.7 million
/// offsets across 8,888 file sizes — every offset of every file up to 20 KB,
/// every cell-boundary-adjacent offset of a sample of larger grids, and the
/// regime above 4 GiB — where the estimate was never more than one cell from the
/// first covering cell. Two is the bound the two floors can differ by; four is
/// the margin, and a *fixed* bound is what §10 mechanism 4 asks for in place of
/// a convergence test.
const OFFSET_LOOKUP_STEPS: u32 = 4;

/// Where one cell sits in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CellRange {
    /// First file offset the cell covers.
    pub(super) start: u64,
    /// One past the last, clipped to the file size.
    pub(super) end: u64,
}

impl CellRange {
    /// Bytes the cell actually covers; `0` for a cell past EOF, which §7.3.1
    /// renders as background.
    pub(super) fn len(self) -> u64 {
        self.end.saturating_sub(self.start)
    }

    /// Does this cell hold any file bytes at all?
    pub(super) fn is_empty(self) -> bool {
        self.end <= self.start
    }
}

/// The file geometry of one render's grid (§7.3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CellGeometry {
    /// Hilbert order `k`.
    pub(super) order: u32,
    /// Grid side `2^k`.
    pub(super) side: u32,
    /// Cell count `N = 4^k`.
    pub(super) count: u64,
    /// The file this grid addresses.
    pub(super) file_size: u64,
    /// Did §12.3's `cells ≤ 4^11` cap bind — did the order rule want a finer
    /// grid than this one? Reported as `tapestry_cells` in `exeviz:caps`
    /// (§7.4.4); see [`hilbert::order_is_capped`](super::hilbert::order_is_capped).
    pub(super) cells_capped: bool,
}

impl CellGeometry {
    /// The grid §7.3.1 selects for a file size.
    pub(super) fn for_file(file_size: u64) -> Self {
        let order = super::hilbert::order_for(file_size);
        CellGeometry {
            order,
            side: super::hilbert::side(order),
            count: super::hilbert::cell_count(order),
            file_size,
            cells_capped: super::hilbert::order_is_capped(file_size),
        }
    }

    /// File offsets cell `index` covers — §7.3.1's **proportional** map, and
    /// the single largest improvement in `PLATE_VERSION` 2.
    ///
    /// ```text
    /// start(c) = min(file_size − 1, ⌊c · file_size / N⌋)          // u128 intermediate
    /// end(c)   = max(start(c) + 1, ⌊(c+1) · file_size / N⌋)       // clamped to file_size
    /// ```
    ///
    /// v1 used `B = ⌈file_size / N⌉` and `[c·B, (c+1)·B)`. Because `4^k` is the
    /// next power of four *above* the file size, the file ran out partway along
    /// the curve and the tail rendered as background — and on a Hilbert curve a
    /// tail is not a margin, it is a solid L-shaped void with a staircase edge,
    /// measured at **25.5% of the canvas for `ls`, 27.6% for `bat` and 57.1%
    /// for `kernel32.dll`**. No colour model survives that.
    ///
    /// The proportional map is the same byteplot, nearest-neighbour resampled
    /// instead of truncated: still monotone, still gap-free, still exact, and
    /// every cell holds bytes on every input. The one input with empty cells is
    /// the empty file, which has no bytes to hold.
    pub(super) fn range(self, index: u64) -> CellRange {
        if self.file_size == 0 || self.count == 0 {
            return CellRange { start: 0, end: 0 };
        }
        let size = u128::from(self.file_size);
        let n = u128::from(self.count);
        // Both products are ≤ 4^11 · 2^64, which is why the intermediates are
        // `u128`; both quotients are < file_size, so both casts are exact.
        #[allow(clippy::cast_possible_truncation)]
        let start = ((u128::from(index) * size / n) as u64).min(self.file_size - 1);
        #[allow(clippy::cast_possible_truncation)]
        let end = ((u128::from(index) + 1) * size / n) as u64;
        CellRange {
            start,
            end: end.max(start + 1).min(self.file_size),
        }
    }

    /// The curve index of the first cell covering a file offset — the inverse
    /// of [`CellGeometry::range`], for the entry marker (§7.3.7).
    ///
    /// `⌊offset · N / file_size⌋` is the estimate and it is not always the
    /// answer: both maps are floors of the same monotone rational, so they
    /// disagree by at most one cell, and the one-byte widening that keeps every
    /// cell non-empty lets several cells share a byte when the file is smaller
    /// than the grid. So the estimate is **walked** onto the true cell, over a
    /// fixed step budget rather than to convergence (§10 mechanism 4) — two
    /// measured need is one step, and [`OFFSET_LOOKUP_STEPS`] is the budget.
    pub(super) fn index_of(self, offset: u64) -> Option<u64> {
        if self.file_size == 0 || self.count == 0 || offset >= self.file_size {
            return None;
        }
        #[allow(clippy::cast_possible_truncation)]
        let mut index = ((u128::from(offset) * u128::from(self.count) / u128::from(self.file_size))
            as u64)
            .min(self.count - 1);
        for _ in 0..OFFSET_LOOKUP_STEPS {
            let range = self.range(index);
            if range.end <= offset && index + 1 < self.count {
                index += 1;
            } else if range.start > offset && index > 0 {
                index -= 1;
            } else {
                break;
            }
        }
        Some(index)
    }

    /// Mean bytes per cell, `file_size / N` — the *nominal* cell width the
    /// driver sweep quotes its kernels in (§7.3.3).
    ///
    /// An empty file and an empty grid both answer `1.0` rather than `0.0`, so
    /// a caller may divide by this without a guard. An earlier version returned
    /// `f64::MIN_POSITIVE` for the empty file and called that "never zero, so
    /// safe as a divisor", which is the wrong safety: 5e-324 is not zero and
    /// dividing by it overflows to infinity for any numerator above ~1e-308.
    /// Nothing reached it — [`build_field`](super::build_field) returns before
    /// the field is walked on an empty file, and the one consumer floors its
    /// kernel anyway — but a divisor documented as safe should be safe.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn bytes_per_cell(self) -> f64 {
        if self.count == 0 || self.file_size == 0 {
            return 1.0;
        }
        self.file_size as f64 / self.count as f64
    }
}

// ---------------------------------------------------------------------------
// Cell entropy (§7.3.4)
// ---------------------------------------------------------------------------

/// A monotone cursor over the entropy curve's windows.
#[derive(Debug)]
pub(super) struct EntropyCursor<'a> {
    curve: &'a EntropyCurve,
    file_size: u64,
    index: usize,
}

impl<'a> EntropyCursor<'a> {
    /// A cursor over `curve` for a file of `file_size` bytes.
    pub(super) fn new(curve: &'a EntropyCurve, file_size: u64) -> Self {
        EntropyCursor {
            curve,
            file_size,
            index: 0,
        }
    }

    /// §7.3.4's exact integer coverage-weighted mean over `[start, end)`.
    ///
    /// ```text
    /// e_cell = round( Σ_w overlap_bytes(w, c) · values_q[w] / Σ_w overlap_bytes(w, c) )
    /// ```
    ///
    /// `u128` arithmetic, round-half-up — §4.3's rounding rule, through the
    /// schema's own [`round_half_up_div`] so there is one implementation of it
    /// in the tree. `None` for an empty range or an empty curve.
    pub(super) fn mean_q(&mut self, range: CellRange) -> Option<u16> {
        if range.is_empty() || self.curve.values_q.is_empty() {
            return None;
        }
        let last = self.curve.values_q.len() - 1;
        while self.index < last {
            let (_, end) = self.curve.window_range(self.index, self.file_size)?;
            if end > range.start {
                break;
            }
            self.index += 1;
        }

        let mut weighted = 0_u128;
        let mut total = 0_u128;
        let mut index = self.index;
        while index <= last {
            let (window_start, window_end) = self.curve.window_range(index, self.file_size)?;
            if window_start >= range.end {
                break;
            }
            let lo = window_start.max(range.start);
            let hi = window_end.min(range.end);
            if hi > lo {
                weighted += u128::from(hi - lo) * u128::from(self.curve.values_q[index]);
                total += u128::from(hi - lo);
            }
            if window_end >= range.end {
                break;
            }
            index += 1;
        }
        if total == 0 {
            return None;
        }
        u16::try_from(round_half_up_div(weighted, total)?).ok()
    }
}

// ---------------------------------------------------------------------------
// Cell ownership (§7.3.5)
// ---------------------------------------------------------------------------

/// One function's claim on a run of file bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Claim {
    start: u64,
    end: u64,
    /// Position of the function in `Features.code.functions` — §7.3.5's
    /// "function index", and the tie-break among functions.
    function: u32,
}

/// §12.3's cap on how many claims may compete for one cell.
///
/// §12.3 is a property of the render stage, not advice: "no render dimension
/// scales unboundedly with input size". The sweep's cost is
/// `Σ_cells |active(cell)|`, and without a bound on `|active|` that term is not
/// bounded by anything — the schema permits 65,536 functions × 64 ranges
/// (§4.4.2, §4.4.5), and a sidecar in which they all cover the same bytes turns
/// a 0.04 s render into minutes. `render --features` is a shipped input path
/// (§8.2) taking user-supplied data, so that is reachable, not theoretical.
///
/// The cap is therefore a cap in the design's own sense (§10 mechanism 10:
/// "every unbounded dimension has a cap with a documented total-order selection
/// rule"), and it is modelled on v1's outline cap rather than on the mandala's
/// chord cap: a documented selection order, and **no new PNG `tEXt` key** —
/// §7.4.4 fixes that list, and `exeviz:caps` carries "the cap names from
/// §12.3", a vocabulary in which this bound has no entry. The tapestry's one
/// §12.3 row — `cells ≤ 4^11` — *is* reported, as `tapestry_cells`
/// ([`CellGeometry::cells_capped`], [`super::CAP_CELLS`]); this one is a
/// defence against a hand-edited sidecar's cost, and it names nothing for a
/// consumer to read.
///
/// **What is not claimed: that a render on which this bound binds looks the
/// same as one without it.** An earlier version of this comment said the plate
/// draws nothing differently, and that is untested and probably false — the
/// selection rule below holds a claim *out of the tally at that cell*, so the
/// cell's majority owner can differ, and a different owner is a different seam
/// (§7.3.7) and therefore different pixels. What the tests here do establish is
/// narrower and is the part the design needs: the candidate set stays bounded
/// and every cell still has an owner when it binds
/// (`the_candidate_set_is_bounded_however_many_claims_overlap`), it does not
/// bind at 64 claims or on disjoint real analysis output
/// (`the_cap_does_not_bind_below_its_own_threshold`), and reaching it at all
/// needs sections whose *file* ranges overlap or a hand-edited sidecar, since
/// §4.4.2's first-claim byte ownership stops distinct functions from
/// overlapping in VA space.
///
/// **Selection rule.** Claims are considered strictly in sweep order —
/// `(start asc, end asc, function asc)`, the total order [`OwnerSweep::new`]
/// sorts into. A claim becomes a candidate when the sweep reaches it *and* the
/// active set has room; it stops being one when it ends. A claim that finds the
/// set full stays at the head of the queue and is admitted at the first later
/// cell with room, or skipped once it has ended. Every step of that is a pure
/// function of the claim list, so the result is reproducible.
///
/// **Why 64.** It is §4.4.5's cap on ranges per function, which is the largest
/// number of claims one function can contribute anywhere: even a single
/// pathological function whose whole coalesced range set lands on one cell is
/// counted in full. Distinct functions cannot overlap in *VA* space at all
/// (§4.4.2's first-claim byte ownership), so reaching this cap needs sections
/// whose **file** ranges overlap (§4.1 permits them) or a hand-edited sidecar;
/// no well-formed input comes near it. The bound it buys is
/// `4^11 × 64 ≈ 2.7 × 10^8` tally steps — a constant, which is what §12.3 asks
/// for.
pub(super) const MAX_CELL_CANDIDATE_CLAIMS: usize = 64;

/// §7.3.5's cell-ownership rule as an interval sweep.
///
/// Two costs are bounded here, and they are separate problems:
///
/// * the **per-candidate tally** was a linear scan over the candidate list,
///   making the sweep `O(cells × active²)`. It is now a dense array indexed by
///   function position with a `touched` list for the reset, so accumulating one
///   claim is `O(1)` and the per-cell cost is `O(|active|)`;
/// * `|active|` itself is bounded by [`MAX_CELL_CANDIDATE_CLAIMS`].
///
/// Together those make the whole sweep `O(claims + cells × 64)`, both terms
/// bounded by schema constants. Neither changes the outcome for any input where
/// the cap does not bind, which is every input `exeviz-core` can produce.
#[derive(Debug, Default)]
pub(super) struct OwnerSweep {
    claims: Vec<Claim>,
    /// First claim the sweep has not yet considered.
    pending: usize,
    /// Claims that may still overlap the current cell; never longer than
    /// [`MAX_CELL_CANDIDATE_CLAIMS`].
    active: Vec<u32>,
    /// Per-cell byte tally, indexed by function position. Dense so that
    /// accumulating a claim is an array write rather than a search.
    tally: Vec<u64>,
    /// Which entries of `tally` the current cell touched, so the reset is
    /// `O(|active|)` and not `O(functions)`.
    touched: Vec<u32>,
    /// Did [`MAX_CELL_CANDIDATE_CLAIMS`] ever bind? Observable by tests, and
    /// read by nothing the plate draws — which is *not* the same as the
    /// picture being unchanged when it binds; see
    /// [`MAX_CELL_CANDIDATE_CLAIMS`] on what is and is not known there.
    capped: bool,
}

impl OwnerSweep {
    /// Translate every function's ranges through §4.8 and sort the result.
    ///
    /// The **position** in `functions` is the identity used for the tie-break,
    /// not `Function::index`: after `finalize()` the two agree (§3.9 assigns
    /// `index = position`), and a hand-edited sidecar that disagrees still gets
    /// a total, well-defined rule rather than an out-of-bounds lookup.
    pub(super) fn new(
        functions: &[exeviz_core::features::Function],
        map: &AddressMap,
        file_size: u64,
    ) -> Self {
        let mut claims: Vec<Claim> = Vec::new();
        let mut scratch: Vec<(u64, u64)> = Vec::new();
        for (position, function) in functions.iter().enumerate() {
            // More functions than a u32 can index is impossible: §4.4.2 caps
            // discovery at 65,536 and `finalize()` re-checks it.
            let Ok(index) = u32::try_from(position) else {
                break;
            };
            for &(start_va, len) in &function.ranges {
                scratch.clear();
                map.map_range(start_va, len, &mut scratch);
                for &(start, end) in &scratch {
                    let end = end.min(file_size);
                    if end > start {
                        claims.push(Claim {
                            start,
                            end,
                            function: index,
                        });
                    }
                }
            }
        }
        // (start asc, end asc, function asc) — the sweep needs start order, the
        // rest keeps the sort total (hence reproducible) on equal starts, and
        // it is the selection order MAX_CELL_CANDIDATE_CLAIMS documents.
        claims.sort_unstable();
        OwnerSweep {
            claims,
            pending: 0,
            active: Vec::with_capacity(MAX_CELL_CANDIDATE_CLAIMS),
            tally: vec![0; functions.len()],
            touched: Vec::with_capacity(MAX_CELL_CANDIDATE_CLAIMS),
            capped: false,
        }
    }

    /// True when no function claims a single file byte — an empty code tier
    /// (§7.3.8), an unsupported ISA (§9.2), or raw salvage (§4.10).
    pub(super) fn is_empty(&self) -> bool {
        self.claims.is_empty()
    }

    /// Did [`MAX_CELL_CANDIDATE_CLAIMS`] bind anywhere in this sweep?
    ///
    /// Test-only: nothing the plate draws depends on it.
    #[cfg(test)]
    pub(super) fn capped(&self) -> bool {
        self.capped
    }

    /// How many claims are candidates for the cell just resolved. Test-only:
    /// the bound this reports is [`MAX_CELL_CANDIDATE_CLAIMS`]'s whole purpose.
    #[cfg(test)]
    pub(super) fn active_len(&self) -> usize {
        self.active.len()
    }

    /// The function owning `range`, or `None` when no-owner wins (§7.3.5).
    pub(super) fn owner(&mut self, range: CellRange) -> Option<u32> {
        if range.is_empty() || self.claims.is_empty() {
            return None;
        }
        // Retire first, so a claim that ended frees room for the next one. Each
        // claim leaves at most once, and `active` is capped, so this is O(64).
        let claims = &self.claims;
        self.active
            .retain(|&index| claims[index as usize].end > range.start);

        // Then admit, strictly in sweep order. Three outcomes per head claim:
        // it starts past this cell (stop — nothing later can be live either),
        // it already ended (skip it permanently), or it is live (admit it, if
        // there is room). Everything that advances `pending` does so once for
        // the whole sweep, and the "no room" case is O(1) and retried at the
        // next cell — so the loop costs O(claims) in total plus O(1) per cell.
        while let Some(claim) = self.claims.get(self.pending) {
            if claim.start >= range.end {
                break;
            }
            if claim.end <= range.start {
                self.pending += 1;
                continue;
            }
            if self.active.len() >= MAX_CELL_CANDIDATE_CLAIMS {
                // §12.3's bound binding. The claim keeps its place at the head
                // of the queue rather than being dropped, so it is still a
                // candidate at the first later cell with room.
                self.capped = true;
                break;
            }
            // The claim count is bounded by 65,536 functions × 64 ranges
            // (§4.4.2, §4.4.5), so the index fits.
            if let Ok(index) = u32::try_from(self.pending) {
                self.active.push(index);
            }
            self.pending += 1;
        }

        // Tally into the dense array. One indexed write per candidate; the
        // `touched` list is what keeps the reset proportional to the candidates
        // rather than to the function count.
        self.touched.clear();
        let claims = &self.claims;
        let mut owned = 0_u64;
        for &index in &self.active {
            let claim = claims[index as usize];
            let lo = claim.start.max(range.start);
            let hi = claim.end.min(range.end);
            if hi <= lo {
                continue;
            }
            let bytes = hi - lo;
            owned = owned.saturating_add(bytes);
            let Some(slot) = self.tally.get_mut(claim.function as usize) else {
                continue;
            };
            // A zero slot is an untouched one: `bytes` is never zero here, so
            // the two cannot be confused.
            if *slot == 0 {
                self.touched.push(claim.function);
            }
            *slot = slot.saturating_add(bytes);
        }

        let mut best: Option<(u32, u64)> = None;
        for &function in &self.touched {
            let bytes = self.tally[function as usize];
            // A tie among functions resolves to the lower index (§7.3.5).
            let better = match best {
                None => true,
                Some((best_function, most)) => {
                    bytes > most || (bytes == most && function < best_function)
                }
            };
            if better {
                best = Some((function, bytes));
            }
        }
        for &function in &self.touched {
            self.tally[function as usize] = 0;
        }

        let (function, bytes) = best?;
        // Overlapping claims (only reachable through overlapping sections) can
        // over-count `owned`; saturating leaves no-owner at zero, which is the
        // truthful answer for a cell every byte of which some function claims.
        let unowned = range.len().saturating_sub(owned);
        // A tie between a function and no-owner resolves to the function.
        (bytes >= unowned).then_some(function)
    }
}

#[cfg(test)]
mod tests {
    use exeviz_core::features::{Discovery, Function, SectionKind, PERM_R, PERM_X};

    use super::*;

    /// §3.4's window count for an explicit width — the tail rule and the
    /// tiny-file rule, transcribed from the design so the test can build a
    /// curve at widths the schema's own `window_size_for` would not choose.
    ///
    /// (`EntropyCurve::window_count_for` applies §3.4's *width* rule as well,
    /// which is exactly what this sweep wants to vary.)
    fn window_count(file_size: u64, width: u64) -> u64 {
        if file_size == 0 || width == 0 {
            return 0;
        }
        let full = file_size / width;
        let remainder = file_size % width;
        if remainder == 0 || (full >= 1 && remainder < width / 4) {
            full
        } else {
            full + 1
        }
    }

    fn curve(window: u32, values: &[u16]) -> EntropyCurve {
        EntropyCurve {
            window,
            values_q: values.to_vec(),
        }
    }

    fn function(entry_va: u64, ranges: &[(u64, u64)]) -> Function {
        Function {
            index: 0,
            entry_va,
            ranges: ranges.to_vec(),
            claimed_len: ranges.iter().map(|&(_, len)| len).sum(),
            name: None,
            discovery: Discovery::Symbol,
            fingerprint_member: true,
            norm_hash: "0".repeat(32),
            instr_count: 1,
            basic_blocks: 1,
            cfg_edges: 0,
            cyclomatic: 1,
            loop_depth_max: 0,
            branch_count: 0,
            opclass_mix_b64: Function::encode_opclass_mix(&[0; 16]),
            len_hist: [0; 15],
            callees_out: 0,
            callers_in: 0,
        }
    }

    /// A one-to-one VA↔offset map, so the ownership tests are about ownership.
    fn identity_map(len: u64) -> AddressMap {
        AddressMap::from_sections(&[exeviz_core::features::Section {
            index: 0,
            name: ".all".to_owned(),
            kind: SectionKind::Code,
            va: 0,
            vsize: len,
            file_off: 0,
            file_size: len,
            perms: PERM_R | PERM_X,
            entropy_q: 0,
            class_tally: [0; 13],
        }])
    }

    /// §7.3.1's proportional map: the whole file, spread over the whole
    /// curve, with no tail of empty cells.
    #[test]
    fn cell_ranges_are_proportional_and_cover_the_file_exactly() {
        for file_size in [1_u64, 2, 17, 4_095, 4_100, 9_000, 195_888, 5 << 20] {
            let geometry = CellGeometry::for_file(file_size);
            let mut previous_end = 0_u64;
            let mut covered = 0_u64;
            for index in 0..geometry.count {
                let range = geometry.range(index);
                assert!(!range.is_empty(), "{file_size}: cell {index} is empty");
                assert!(
                    range.start >= previous_end.saturating_sub(1),
                    "{file_size}: cell {index} went backwards"
                );
                assert!(range.end <= file_size, "{file_size}: cell {index} past EOF");
                // Gap-free: consecutive cells abut, except where a cell was
                // widened to its one-byte floor and repeats its predecessor's
                // last byte (a file smaller than the grid).
                if index > 0 && file_size >= geometry.count {
                    assert_eq!(range.start, previous_end, "{file_size}: cell {index}");
                }
                covered += range.len();
                previous_end = range.end;
            }
            assert_eq!(previous_end, file_size, "{file_size}: the last cell");
            if file_size >= geometry.count {
                assert_eq!(covered, file_size, "{file_size}: coverage is exact");
            }
        }
    }

    /// The void, gone: v1 left `1 − file_size/(B·4^k)` of the grid empty, which
    /// was 25.5% of `ls` and 57.1% of `kernel32.dll` (§7.3.1).
    #[test]
    fn no_cell_falls_past_the_end_of_the_file() {
        // `ls`-shaped: 195,888 bytes at k = 9 is 262,144 cells, so v1's
        // `B = 1` left 25.3% of the curve past EOF.
        let geometry = CellGeometry::for_file(195_888);
        assert_eq!(geometry.count, 262_144);
        let empty = (0..geometry.count)
            .filter(|index| geometry.range(*index).is_empty())
            .count();
        assert_eq!(empty, 0, "{empty} cells still render as void");
        assert_eq!(geometry.range(geometry.count - 1).end, 195_888);
    }

    /// A file smaller than the grid repeats bytes rather than leaving holes
    /// (§7.3.8): every cell still has one, and the map is still monotone.
    #[test]
    fn a_file_smaller_than_the_grid_repeats_bytes() {
        let geometry = CellGeometry::for_file(17);
        assert_eq!(geometry.count, 4_096);
        assert_eq!(geometry.range(0), CellRange { start: 0, end: 1 });
        assert_eq!(
            geometry.range(geometry.count - 1),
            CellRange { start: 16, end: 17 }
        );
        for index in 0..geometry.count {
            assert_eq!(geometry.range(index).len(), 1);
        }
    }

    #[test]
    fn empty_file_has_no_cells_with_bytes() {
        let geometry = CellGeometry::for_file(0);
        for index in [0, 1, geometry.count - 1] {
            assert!(geometry.range(index).is_empty());
        }
        assert_eq!(geometry.index_of(0), None);
    }

    /// The entry marker's lookup is the inverse of the cell map, so the marker
    /// lands on the cell that actually holds its byte (§7.3.7).
    #[test]
    fn the_offset_lookup_inverts_the_cell_map() {
        for file_size in [1_u64, 4_100, 195_888, 6_070_000] {
            let geometry = CellGeometry::for_file(file_size);
            for offset in [0, file_size / 3, file_size / 2, file_size - 1] {
                let index = geometry.index_of(offset).expect("inside the file");
                let range = geometry.range(index);
                assert!(
                    range.start <= offset && offset < range.end,
                    "{file_size}: offset {offset} is not in cell {index} ({range:?})"
                );
            }
            assert_eq!(geometry.index_of(file_size), None);
        }
    }

    /// §7.3.4 is defined as the same function `Section::entropy_q` is (§3.3),
    /// so the streaming walk has to agree with the schema's own to the unit —
    /// **over the cell geometry the plate actually walks**, not over a uniform
    /// stride.
    ///
    /// The distinction is the whole value of the test. §7.3.1's proportional
    /// map produces widths that differ by a byte between neighbours, and below
    /// `file_size == 4^k` — every input under 4 KiB at `k = 6`, and every one
    /// under 4 MiB once `k` has grown — consecutive cells **repeat the same
    /// byte**, so `range.start` stops advancing while the cursor is expected to
    /// stay put. A uniform stride exercises neither shape, and the shipped
    /// cursor is only ever asked the questions `CellGeometry::range` asks.
    #[test]
    fn the_streaming_mean_agrees_with_the_schemas_own_over_real_cell_geometry() {
        // Sizes that straddle `4^k` in both directions, plus the two regimes
        // either side of it and the §3.4 merged tail.
        let sizes = [
            1_u64, 2, 17, 255, 4_095, 4_096, 4_097, 5_000, 9_000, 16_383, 16_384, 16_385, 20_000,
            65_536, 65_537, 100_000, 195_312, 262_144, 262_145, 449_993, 1_048_576, 1_048_577,
            4_194_304, 4_194_305, 6_072_728,
        ];
        let windows = [16_u32, 256, 1_024, 4_096, 65_536];
        let mut checked = 0_u64;
        let mut sub_grid = 0_u64;
        let mut repeated = 0_u64;
        for file_size in sizes {
            let geometry = CellGeometry::for_file(file_size);
            for window in windows {
                let count =
                    usize::try_from(window_count(file_size, u64::from(window))).expect("a count");
                if count == 0 {
                    continue;
                }
                // Values that are neither constant nor monotone, so a cursor
                // that lost its place would be caught rather than lucky.
                let values: Vec<u16> = (0..count)
                    .map(|index| ((index as u64 * 2_741 + 977) % 4_097) as u16)
                    .collect();
                let curve = curve(window, &values);
                let mut cursor = EntropyCursor::new(&curve, file_size);
                // The whole curve for small grids, a stride for the large ones,
                // always including the first and last cell.
                let step = (geometry.count / 4_096).max(1);
                let mut index = 0_u64;
                let mut previous_start = None;
                while index < geometry.count {
                    let range = geometry.range(index);
                    if previous_start == Some(range.start) {
                        repeated += 1;
                    }
                    previous_start = Some(range.start);
                    assert_eq!(
                        cursor.mean_q(range),
                        curve.mean_q(file_size, range.start, range.end),
                        "size={file_size} window={window} cell={index} {range:?}"
                    );
                    checked += 1;
                    // The cursor is monotone, so a strided walk is still a walk;
                    // the last cell is visited explicitly below.
                    index += step;
                }
                let last = geometry.range(geometry.count - 1);
                assert_eq!(
                    cursor.mean_q(last),
                    curve.mean_q(file_size, last.start, last.end),
                    "size={file_size} window={window}: the last cell"
                );
                if file_size < geometry.count {
                    sub_grid += 1;
                }
            }
        }
        assert!(checked > 200_000, "the sweep is too small: {checked} cells");
        assert!(sub_grid > 20, "the sub-grid regime was not reached");
        assert!(
            repeated > 1_000,
            "no cell repeated its predecessor's byte, so the regime that motivates \
             this test was never entered: {repeated}"
        );
    }

    /// …and a fresh cursor gives the same answers as a walked one, so the
    /// cursor state is an optimisation rather than part of the definition.
    #[test]
    fn the_entropy_cursor_never_needs_to_rewind() {
        for file_size in [4_097_u64, 9_000, 195_312] {
            let geometry = CellGeometry::for_file(file_size);
            let count = usize::try_from(window_count(file_size, 256)).expect("a count");
            let values: Vec<u16> = (0..count)
                .map(|index| ((index as u64 * 613 + 41) % 4_097) as u16)
                .collect();
            let curve = curve(256, &values);
            let mut walked = EntropyCursor::new(&curve, file_size);
            let step = (geometry.count / 512).max(1);
            let mut index = 0_u64;
            while index < geometry.count {
                let range = geometry.range(index);
                let mut fresh = EntropyCursor::new(&curve, file_size);
                assert_eq!(
                    walked.mean_q(range),
                    fresh.mean_q(range),
                    "size={file_size} cell={index}"
                );
                index += step;
            }
        }
    }

    #[test]
    fn cell_entropy_inherits_a_window_when_the_cell_is_inside_one() {
        let curve = curve(256, &[100, 200, 300, 400]);
        let mut cursor = EntropyCursor::new(&curve, 1_024);
        assert_eq!(
            cursor.mean_q(CellRange { start: 0, end: 2 }),
            Some(100),
            "B < W: the cell inherits its window (§7.3.4)"
        );
        // And averages genuinely when B > W.
        let mut cursor = EntropyCursor::new(&curve, 1_024);
        assert_eq!(
            cursor.mean_q(CellRange {
                start: 0,
                end: 1_024
            }),
            Some(250)
        );
    }

    #[test]
    fn an_empty_curve_or_range_has_no_entropy_rather_than_zero() {
        let empty = EntropyCurve::empty();
        let mut cursor = EntropyCursor::new(&empty, 0);
        assert_eq!(cursor.mean_q(CellRange { start: 0, end: 16 }), None);
        let curve = curve(256, &[100]);
        let mut cursor = EntropyCursor::new(&curve, 256);
        assert_eq!(cursor.mean_q(CellRange { start: 8, end: 8 }), None);
    }

    #[test]
    fn ownership_is_most_bytes_wins() {
        let map = identity_map(4_096);
        let functions = [function(0, &[(0, 6)]), function(16, &[(6, 10)])];
        let mut sweep = OwnerSweep::new(&functions, &map, 4_096);
        // 6 bytes of function 0 against 10 of function 1.
        assert_eq!(sweep.owner(CellRange { start: 0, end: 16 }), Some(1));
    }

    #[test]
    fn a_function_ties_with_another_to_the_lower_index() {
        let map = identity_map(4_096);
        let functions = [function(0, &[(0, 8)]), function(8, &[(8, 8)])];
        let mut sweep = OwnerSweep::new(&functions, &map, 4_096);
        assert_eq!(sweep.owner(CellRange { start: 0, end: 16 }), Some(0));
    }

    /// The clause §7.3.5 calls load-bearing: at one byte per cell, a function
    /// ending mid-cell against padding is a 1-vs-1 split, and the function must
    /// keep the cell or half of every seam disappears.
    #[test]
    fn a_function_ties_with_no_owner_to_the_function() {
        let map = identity_map(4_096);
        let functions = [function(0, &[(0, 5)])];
        let mut sweep = OwnerSweep::new(&functions, &map, 4_096);
        assert_eq!(sweep.owner(CellRange { start: 4, end: 6 }), Some(0));
        // One byte against three of no-owner: no-owner takes it.
        let mut sweep = OwnerSweep::new(&functions, &map, 4_096);
        assert_eq!(sweep.owner(CellRange { start: 4, end: 8 }), None);
    }

    #[test]
    fn a_cell_with_no_function_bytes_is_unowned() {
        let map = identity_map(4_096);
        let functions = [function(0, &[(0, 16)])];
        let mut sweep = OwnerSweep::new(&functions, &map, 4_096);
        assert_eq!(sweep.owner(CellRange { start: 64, end: 80 }), None);
        assert!(!sweep.is_empty());

        let mut sweep = OwnerSweep::new(&[], &map, 4_096);
        assert!(sweep.is_empty());
        assert_eq!(sweep.owner(CellRange { start: 0, end: 16 }), None);
    }

    #[test]
    fn the_sweep_walks_cells_without_rewinding() {
        let map = identity_map(4_096);
        let functions: Vec<Function> = (0..32_u64)
            .map(|i| function(i * 128, &[(i * 128, 96)]))
            .collect();
        let mut sweep = OwnerSweep::new(&functions, &map, 4_096);
        let mut owners = Vec::new();
        for cell in 0..256_u64 {
            owners.push(sweep.owner(CellRange {
                start: cell * 16,
                end: cell * 16 + 16,
            }));
        }
        // A fresh sweep per cell must agree — the cursor is an optimization.
        for cell in 0..256_u64 {
            let mut fresh = OwnerSweep::new(&functions, &map, 4_096);
            assert_eq!(
                fresh.owner(CellRange {
                    start: cell * 16,
                    end: cell * 16 + 16
                }),
                owners[cell as usize],
                "cell {cell}"
            );
        }
        // …and every function claimed at least one cell.
        let claimed: std::collections::BTreeSet<u32> = owners.iter().flatten().copied().collect();
        assert_eq!(claimed.len(), 32);
    }

    /// §12.3: the candidate set is bounded, whatever the sidecar says.
    ///
    /// Asserted structurally rather than on a wall clock. A timing assertion
    /// would be flaky on a loaded machine and, more to the point,
    /// `std::time::Instant::now` is banned by the lint wall (§10 mechanism 2) —
    /// so the thing to check is the bound itself, which is what makes the time
    /// finite.
    #[test]
    fn the_candidate_set_is_bounded_however_many_claims_overlap() {
        let map = identity_map(4_096);
        // 2,000 functions all covering the same 4,096 bytes: the shape the
        // review measured at 62.5 s, and the one a hand-edited sidecar can
        // carry (§8.2's `render --features` takes user data).
        let functions: Vec<Function> = (0..2_000_u64).map(|i| function(i, &[(0, 4_096)])).collect();
        let mut sweep = OwnerSweep::new(&functions, &map, 4_096);
        for cell in 0..4_096_u64 {
            let owner = sweep.owner(CellRange {
                start: cell,
                end: cell + 1,
            });
            assert!(
                sweep.active_len() <= MAX_CELL_CANDIDATE_CLAIMS,
                "cell {cell}: {} candidates escaped the §12.3 cap",
                sweep.active_len()
            );
            // The cell is entirely covered, so somebody owns it.
            assert!(owner.is_some(), "cell {cell}");
        }
        assert!(sweep.capped(), "this shape must reach the cap");
    }

    /// …and the cap does not bind on anything below it, so the semantics the
    /// review verified end to end are untouched wherever it matters.
    #[test]
    fn the_cap_does_not_bind_below_its_own_threshold() {
        let map = identity_map(4_096);
        let functions: Vec<Function> = (0..MAX_CELL_CANDIDATE_CLAIMS as u64)
            .map(|i| function(i, &[(0, 4_096)]))
            .collect();
        let mut sweep = OwnerSweep::new(&functions, &map, 4_096);
        for cell in 0..64_u64 {
            // Every function covers every cell equally, so §7.3.5's
            // function-vs-function tie rule hands each cell to position 0.
            assert_eq!(
                sweep.owner(CellRange {
                    start: cell,
                    end: cell + 1
                }),
                Some(0)
            );
        }
        assert!(!sweep.capped(), "exactly at the cap must not trip it");

        // Disjoint claims — real analysis output — never approach it.
        let functions: Vec<Function> = (0..1_000_u64)
            .map(|i| function(i * 4, &[(i * 4, 4)]))
            .collect();
        let mut sweep = OwnerSweep::new(&functions, &map, 4_096);
        for cell in 0..1_000_u64 {
            let _ = sweep.owner(CellRange {
                start: cell * 4,
                end: cell * 4 + 4,
            });
            assert!(sweep.active_len() <= 2, "disjoint claims must not pile up");
        }
        assert!(!sweep.capped());
    }

    /// The dense tally is an optimisation, not a second rule: with the cap out
    /// of the way it must agree with a straightforward recomputation.
    #[test]
    fn the_dense_tally_agrees_with_a_direct_computation() {
        let map = identity_map(4_096);
        // A deliberately awkward overlap pattern well under the cap: nested,
        // staggered and repeated claims for the same function.
        let functions = [
            function(0, &[(0, 100), (40, 30)]),
            function(1, &[(20, 200)]),
            function(2, &[(90, 10)]),
        ];
        let mut sweep = OwnerSweep::new(&functions, &map, 4_096);
        for cell in 0..32_u64 {
            let range = CellRange {
                start: cell * 8,
                end: cell * 8 + 8,
            };
            // Recompute by hand, with no cursor and no dense array.
            let mut totals: Vec<(u32, u64)> = Vec::new();
            let mut owned = 0_u64;
            for (position, f) in functions.iter().enumerate() {
                for &(start, len) in &f.ranges {
                    let (lo, hi) = (start.max(range.start), (start + len).min(range.end));
                    if hi <= lo {
                        continue;
                    }
                    owned += hi - lo;
                    let position = position as u32;
                    match totals.iter_mut().find(|(p, _)| *p == position) {
                        Some((_, bytes)) => *bytes += hi - lo,
                        None => totals.push((position, hi - lo)),
                    }
                }
            }
            totals.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            let expected = totals
                .first()
                .filter(|(_, bytes)| *bytes >= range.len().saturating_sub(owned))
                .map(|(position, _)| *position);
            assert_eq!(sweep.owner(range), expected, "cell {cell}");
        }
    }

    #[test]
    fn a_function_with_no_file_backed_bytes_claims_nothing() {
        // A BSS-only range translates to nothing (§4.8, §7.3.2).
        let map = AddressMap::from_sections(&[exeviz_core::features::Section {
            index: 0,
            name: ".bss".to_owned(),
            kind: SectionKind::Bss,
            va: 0x4000,
            vsize: 0x1000,
            file_off: 0x100,
            file_size: 0,
            perms: PERM_R,
            entropy_q: 0,
            class_tally: [0; 13],
        }]);
        let functions = [function(0x4000, &[(0x4000, 0x100)])];
        let sweep = OwnerSweep::new(&functions, &map, 4_096);
        assert!(sweep.is_empty());
    }
}
