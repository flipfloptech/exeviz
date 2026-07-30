//! The streaming per-cell merge (design §7.3.3), the Features-only cell
//! entropy (§7.3.4), and the normative cell-ownership rule (§7.3.5).
//!
//! Cells in Hilbert-index order are cells in file-offset order, so the three
//! things a cell needs — its majority byte class, its entropy, and which
//! function owns it — are each one coordinated sweep with **O(1) state per
//! cell**. Nothing here materializes a per-cell histogram, and nothing here
//! reads a byte of the input file: the class map, the entropy curve and the
//! function ranges are all sidecar fields (invariant B1, §2.2).
//!
//! Three cursors, one per sweep, each `pub(super)` and each advanced by the
//! same monotone cell walk:
//!
//! * [`ClassCursor`] — a 13-counter tally over the [`ClassMap`] runs; majority
//!   is argmax, ties to the **lower class index** (§7.3.3).
//! * [`EntropyCursor`] — §7.3.4's exact integer coverage-weighted mean over
//!   `EntropyCurve` windows, round-half-up, in `u128`. It is the streaming form
//!   of [`EntropyCurve::mean_q`], and
//!   `the_streaming_mean_agrees_with_the_schemas_own` holds the two equal on
//!   random geometry — the schema's is the definition (`Section::entropy_q` is
//!   the same function over a section's range, §3.3), this one is the fast
//!   walk.
//! * [`OwnerSweep`] — §7.3.5's cell-ownership rule, an interval sweep over
//!   every function's ranges translated VA→offset (§4.8).
//!
//! # The ownership rule, restated because it is normative
//!
//! For each cell the candidates are the functions covering at least one of its
//! bytes, **plus a synthetic no-owner candidate** accruing every byte covered
//! by no function. Most bytes wins; a tie *among functions* goes to the lower
//! function index; a tie *between a function and no-owner* goes to the
//! function. The last clause is load-bearing rather than decorative: at `B = 2`
//! — any file around 5 MiB — a function ending mid-cell against padding
//! produces a 1-vs-1 split at roughly half of all function boundaries, and
//! resolving those to no-owner would erase half of every outline.
//!
//! Ownership is a total partition, which is what lets §7.3.6 talk about a grid
//! edge having a well-defined boundary status.

use exeviz_core::features::quant::round_half_up_div;
use exeviz_core::features::{ByteClass, ClassMap, ClassRun, CodecError, EntropyCurve};

use crate::address::AddressMap;

/// Number of byte classes (§3.6) — the width of the per-cell tally.
const CLASS_COUNT: usize = 13;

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
    /// Cell count `4^k`.
    pub(super) count: u64,
    /// Bytes per cell `B`.
    pub(super) bytes_per_cell: u64,
    /// The file this grid addresses.
    pub(super) file_size: u64,
}

impl CellGeometry {
    /// The grid §7.3.1 selects for a file size.
    pub(super) fn for_file(file_size: u64) -> Self {
        let order = super::hilbert::order_for(file_size);
        CellGeometry {
            order,
            side: super::hilbert::side(order),
            count: super::hilbert::cell_count(order),
            bytes_per_cell: super::hilbert::bytes_per_cell(file_size, order),
            file_size,
        }
    }

    /// File offsets cell `index` covers, clipped to the file (§7.3.1).
    pub(super) fn range(self, index: u64) -> CellRange {
        let start = index.saturating_mul(self.bytes_per_cell);
        if start >= self.file_size {
            return CellRange {
                start: self.file_size,
                end: self.file_size,
            };
        }
        let end = start
            .saturating_add(self.bytes_per_cell)
            .min(self.file_size);
        CellRange { start, end }
    }
}

// ---------------------------------------------------------------------------
// Majority class (§7.3.3)
// ---------------------------------------------------------------------------

/// A monotone cursor over the class map's runs.
#[derive(Debug)]
pub(super) struct ClassCursor {
    runs: Vec<ClassRun>,
    /// Index of the first run that may still overlap the current cell.
    index: usize,
    /// File offset that run starts at.
    offset: u64,
}

impl ClassCursor {
    /// Decode the class map once, up front.
    ///
    /// # Errors
    /// [`CodecError`] when `runs_b64` is not base64 of whole 5-byte records —
    /// a hand-edited sidecar, which is an input error (§8.3 exit 3), never a
    /// panic (§9.6).
    pub(super) fn new(map: &ClassMap) -> Result<Self, CodecError> {
        Ok(ClassCursor {
            runs: map.runs()?,
            index: 0,
            offset: 0,
        })
    }

    /// Majority class of `[range.start, range.end)`: argmax of the byte tally,
    /// ties to the lower class index (§7.3.3).
    ///
    /// `None` when the range holds no classified bytes — a cell past EOF, or
    /// one the class map does not reach (which `Features::verify` forbids and
    /// a hand-edited sidecar can still produce).
    pub(super) fn majority(&mut self, range: CellRange) -> Option<ByteClass> {
        if range.is_empty() {
            return None;
        }
        while let Some(run) = self.runs.get(self.index) {
            let end = self.offset.saturating_add(u64::from(run.len));
            if end > range.start {
                break;
            }
            self.offset = end;
            self.index += 1;
        }

        let mut tally = [0_u64; CLASS_COUNT];
        let mut index = self.index;
        let mut offset = self.offset;
        while let Some(run) = self.runs.get(index) {
            if offset >= range.end {
                break;
            }
            let end = offset.saturating_add(u64::from(run.len));
            let lo = offset.max(range.start);
            let hi = end.min(range.end);
            if hi > lo {
                tally[run.class.index()] += hi - lo;
            }
            offset = end;
            index += 1;
        }

        let mut best: Option<(usize, u64)> = None;
        for (class, bytes) in tally.iter().copied().enumerate() {
            // Strict `>` scanning in index order is the tie rule: the lower
            // class index keeps the cell (§7.3.3).
            if bytes > 0 && best.is_none_or(|(_, most)| bytes > most) {
                best = Some((class, bytes));
            }
        }
        best.and_then(|(class, _)| ByteClass::ALL.get(class).copied())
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

/// §7.3.5's cell-ownership rule as an interval sweep.
#[derive(Debug, Default)]
pub(super) struct OwnerSweep {
    claims: Vec<Claim>,
    /// First claim not yet admitted to `active`.
    pending: usize,
    /// Claims that may still overlap the current cell.
    active: Vec<u32>,
    /// Per-cell scratch: bytes each candidate function accrued.
    tally: Vec<(u32, u64)>,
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
        // (start asc, end asc, function asc) — the sweep needs start order and
        // the rest keeps the sort total, hence reproducible, on equal starts.
        claims.sort_unstable();
        OwnerSweep {
            claims,
            pending: 0,
            active: Vec::new(),
            tally: Vec::new(),
        }
    }

    /// True when no function claims a single file byte — an empty code tier
    /// (§7.3.8), an unsupported ISA (§9.2), or raw salvage (§4.10).
    pub(super) fn is_empty(&self) -> bool {
        self.claims.is_empty()
    }

    /// The function owning `range`, or `None` when no-owner wins (§7.3.5).
    pub(super) fn owner(&mut self, range: CellRange) -> Option<u32> {
        if range.is_empty() || self.claims.is_empty() {
            return None;
        }
        // Admit every claim that starts before the cell ends …
        while let Some(claim) = self.claims.get(self.pending) {
            if claim.start >= range.end {
                break;
            }
            // The claim count is bounded by 65,536 functions × 64 ranges
            // (§4.4.2, §4.4.5), so the index fits.
            if let Ok(index) = u32::try_from(self.pending) {
                self.active.push(index);
            }
            self.pending += 1;
        }
        // … and retire every claim that ended before it began. Each claim
        // enters and leaves once, so the sweep stays linear in the number of
        // (claim, cell) overlaps.
        let claims = &self.claims;
        self.active
            .retain(|&index| claims[index as usize].end > range.start);

        self.tally.clear();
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
            match self.tally.iter_mut().find(|(f, _)| *f == claim.function) {
                Some((_, total)) => *total += bytes,
                None => self.tally.push((claim.function, bytes)),
            }
        }

        let mut best: Option<(u32, u64)> = None;
        for &(function, bytes) in &self.tally {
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
    use exeviz_core::features::{
        ClassMapBuilder, Discovery, Function, SectionKind, PERM_R, PERM_X,
    };

    use super::*;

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

    #[test]
    fn cell_geometry_clips_the_last_cell_and_empties_the_rest() {
        let geometry = CellGeometry::for_file(4_100);
        assert_eq!(geometry.order, 7);
        assert_eq!(geometry.side, 128);
        assert_eq!(geometry.count, 16_384);
        assert_eq!(geometry.bytes_per_cell, 1);
        assert_eq!(geometry.range(0), CellRange { start: 0, end: 1 });
        assert_eq!(
            geometry.range(4_099),
            CellRange {
                start: 4_099,
                end: 4_100
            }
        );
        assert!(geometry.range(4_100).is_empty(), "past EOF is background");

        // A file whose last cell is partial.
        let geometry = CellGeometry::for_file(4_097);
        assert_eq!(geometry.bytes_per_cell, 1);
        let geometry = CellGeometry::for_file(9_000);
        assert_eq!(geometry.order, 7);
        assert_eq!(geometry.bytes_per_cell, 1);
        assert_eq!(geometry.range(8_999).len(), 1);
    }

    #[test]
    fn empty_file_has_no_cells_with_bytes() {
        let geometry = CellGeometry::for_file(0);
        assert_eq!(geometry.bytes_per_cell, 1);
        for index in [0, 1, geometry.count - 1] {
            assert!(geometry.range(index).is_empty());
        }
    }

    #[test]
    fn majority_class_breaks_ties_to_the_lower_index() {
        let mut builder = ClassMapBuilder::new();
        builder.push(ByteClass::Code, 8);
        builder.push(ByteClass::Data, 8);
        let map = builder.finish();
        let mut cursor = ClassCursor::new(&map).unwrap();
        // 8 vs 8: Code (1) beats Data (11).
        assert_eq!(
            cursor.majority(CellRange { start: 0, end: 16 }),
            Some(ByteClass::Code)
        );

        let mut builder = ClassMapBuilder::new();
        builder.push(ByteClass::Code, 4);
        builder.push(ByteClass::Data, 12);
        let map = builder.finish();
        let mut cursor = ClassCursor::new(&map).unwrap();
        assert_eq!(
            cursor.majority(CellRange { start: 0, end: 16 }),
            Some(ByteClass::Data)
        );
    }

    #[test]
    fn the_class_cursor_walks_cells_without_rewinding() {
        let mut builder = ClassMapBuilder::new();
        for _ in 0..64 {
            builder.push(ByteClass::Header, 3);
            builder.push(ByteClass::Code, 5);
        }
        let map = builder.finish();
        let mut cursor = ClassCursor::new(&map).unwrap();
        let mut seen = Vec::new();
        for cell in 0..64_u64 {
            seen.push(cursor.majority(CellRange {
                start: cell * 8,
                end: cell * 8 + 8,
            }));
        }
        assert!(seen.iter().all(|c| *c == Some(ByteClass::Code)));

        // A fresh cursor asked the same questions gives the same answers, so
        // the cursor state is an optimization and not part of the definition.
        for cell in 0..64_u64 {
            let mut fresh = ClassCursor::new(&map).unwrap();
            assert_eq!(
                fresh.majority(CellRange {
                    start: cell * 8,
                    end: cell * 8 + 8
                }),
                seen[cell as usize]
            );
        }
    }

    #[test]
    fn class_map_that_does_not_reach_a_cell_yields_no_majority() {
        let mut builder = ClassMapBuilder::new();
        builder.push(ByteClass::Data, 16);
        let map = builder.finish();
        let mut cursor = ClassCursor::new(&map).unwrap();
        assert_eq!(cursor.majority(CellRange { start: 32, end: 48 }), None);
    }

    /// §7.3.4 is defined as the same function `Section::entropy_q` is (§3.3),
    /// so the streaming walk has to agree with the schema's own to the unit.
    #[test]
    fn the_streaming_mean_agrees_with_the_schemas_own() {
        for (window, window_count, file_size, cell_bytes) in [
            (256_u32, 4_usize, 1_024_u64, 1_u64),
            (256, 4, 1_024, 64),
            (256, 4, 1_024, 256),
            (256, 4, 1_024, 1_000),
            (256, 4, 1_087, 300), // merged tail (§3.4)
            (256, 1, 200, 8),     // tiny-file rule
            (65_536, 3, 200_000, 70_000),
            (1_024, 7, 7_000, 3),
        ] {
            let values: Vec<u16> = (0..window_count)
                .map(|i| ((i as u64 * 977 + 13) % 4_097) as u16)
                .collect();
            let curve = curve(window, &values);
            let mut cursor = EntropyCursor::new(&curve, file_size);
            let mut start = 0_u64;
            while start < file_size {
                let end = (start + cell_bytes).min(file_size);
                let range = CellRange { start, end };
                assert_eq!(
                    cursor.mean_q(range),
                    curve.mean_q(file_size, start, end),
                    "window={window} file={file_size} cell=[{start},{end})"
                );
                start = end;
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

    /// The clause §7.3.5 calls load-bearing: at `B = 2`, a function ending
    /// mid-cell against padding is a 1-vs-1 split, and the function must keep
    /// the cell or half of every outline disappears.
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
