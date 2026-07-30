//! Function outlines by boundary-segment extraction (design §7.3.6).
//!
//! > A grid edge is a boundary segment iff exactly one of its two adjacent
//! > cells belongs to the function; segments merge into polylines
//! > (collinear-run merging), stroked at 1 px (× size/2048) in the palette
//! > accent color.
//!
//! Cell membership is §7.3.5's cell-ownership rule, already resolved into the
//! `owner` grid this module reads — so outlines and the opclass tint cannot
//! disagree about who owns a cell, which is the reason the design states the
//! rule once and points both features at it.
//!
//! # Why the extraction is two scans and not 512
//!
//! §7.3.6 caps outlined functions at 512, and the naive shape — one pass over
//! the grid per function — is 512 × 4,194,304 cell reads at `k = 11`. Instead
//! both edge directions are extracted in a **single pass each**, with the open
//! runs of every function tracked simultaneously: a grid edge is adjacent to at
//! most two cells, so at most two functions can have a run open at one
//! position, whatever the cap is.
//!
//! Both passes read the owner grid in row-major order. That is not incidental:
//! the vertical-edge pass merges runs *along* `y` while reading *along* `x`, so
//! it carries one open-run slot per grid column rather than transposing a
//! 4-million-entry array.
//!
//! A grid edge on the outer border counts as a boundary for the cell inside it:
//! the cell outside the grid belongs to no function, so "exactly one of the two
//! adjacent cells belongs" is satisfied. A function whose cells reach the edge
//! of the tapestry is therefore outlined against it rather than left open.

/// `owner` grid sentinel: this cell belongs to no *outlined* function.
///
/// A cell owned by a function outside the 512-outline cap carries this too —
/// which is correct, because §7.3.6's predicate is per function, and a
/// non-outlined neighbour is "not this function" exactly like padding is.
pub(super) const NO_SLOT: u16 = u16::MAX;

/// One merged collinear run of boundary edges, in grid coordinates.
///
/// For a vertical run, `axis` is the grid `x` the line sits on and `[from, to)`
/// is its `y` extent; for a horizontal run the roles swap. Both are grid
/// *edge* coordinates, so they range over `0..=side`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Run {
    /// Grid coordinate the line sits on.
    pub(super) axis: u32,
    /// First grid coordinate along the line.
    pub(super) from: u32,
    /// One past the last.
    pub(super) to: u32,
}

/// Every outlined function's boundary, merged.
#[derive(Debug, Default)]
pub(super) struct Outlines {
    /// Runs of vertical edges, indexed by outline slot.
    pub(super) vertical: Vec<Vec<Run>>,
    /// Runs of horizontal edges, indexed by outline slot.
    pub(super) horizontal: Vec<Vec<Run>>,
}

impl Outlines {
    /// Total merged runs — what the unit tests count. The drawing path walks
    /// the two vectors directly, so this exists for the tests alone.
    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        let count = |runs: &Vec<Vec<Run>>| runs.iter().map(Vec::len).sum::<usize>();
        count(&self.vertical) + count(&self.horizontal)
    }
}

/// One open run at one position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Open {
    slot: u16,
    from: u32,
}

const CLOSED: Open = Open {
    slot: NO_SLOT,
    from: 0,
};

/// The (at most two) functions a grid edge is a boundary for.
///
/// Exactly §7.3.6's predicate: the edge is a boundary for a function iff one
/// adjacent cell belongs to it and the other does not. Two adjacent outlined
/// functions therefore share the edge, and both outline it — the segment is
/// drawn twice, which is what "iff exactly one of its two adjacent cells
/// belongs to *the function*" says for each of them in turn.
fn boundary_slots(a: u16, b: u16) -> [u16; 2] {
    if a == b {
        [NO_SLOT, NO_SLOT]
    } else {
        [a, b]
    }
}

/// Advance the open runs at one position to the boundary set at `along`.
fn advance(open: &mut [Open; 2], axis: u32, along: u32, slots: [u16; 2], runs: &mut [Vec<Run>]) {
    for entry in open.iter_mut() {
        if entry.slot != NO_SLOT && !slots.contains(&entry.slot) {
            runs[entry.slot as usize].push(Run {
                axis,
                from: entry.from,
                to: along,
            });
            *entry = CLOSED;
        }
    }
    for slot in slots {
        if slot == NO_SLOT || open.iter().any(|entry| entry.slot == slot) {
            continue;
        }
        if let Some(free) = open.iter_mut().find(|entry| entry.slot == NO_SLOT) {
            *free = Open { slot, from: along };
        }
    }
}

/// Extract every outlined function's boundary from the owner grid (§7.3.6).
///
/// `owner` is `side × side`, row-major, carrying an outline slot or
/// [`NO_SLOT`]; `slots` is the number of outlined functions.
pub(super) fn extract(owner: &[u16], side: u32, slots: usize) -> Outlines {
    let n = side as usize;
    debug_assert_eq!(owner.len(), n * n, "the owner grid must be side × side");
    let mut outlines = Outlines {
        vertical: vec![Vec::new(); slots],
        horizontal: vec![Vec::new(); slots],
    };
    if slots == 0 || n == 0 {
        return outlines;
    }
    // A slot outside the cap reads as "not this function", exactly like an
    // unowned cell. `build_field` cannot produce one — it writes NO_SLOT for
    // every function past the 512 cap — so this is a guard rather than a rule:
    // an out-of-range slot in a grid built some other way must not index past
    // the run vectors.
    let normalize = |slot: u16| -> u16 {
        if (slot as usize) < slots {
            slot
        } else {
            NO_SLOT
        }
    };

    // Vertical edges: runs merge along y, so one open slot per grid column.
    let mut columns = vec![[CLOSED; 2]; n + 1];
    for y in 0..n {
        let row = &owner[y * n..(y + 1) * n];
        for x in 0..=n {
            let left = if x == 0 {
                NO_SLOT
            } else {
                normalize(row[x - 1])
            };
            let right = if x == n { NO_SLOT } else { normalize(row[x]) };
            // x ≤ side ≤ 2048, y < side: both fit u32.
            #[allow(clippy::cast_possible_truncation)]
            advance(
                &mut columns[x],
                x as u32,
                y as u32,
                boundary_slots(left, right),
                &mut outlines.vertical,
            );
        }
    }
    for (x, column) in columns.iter_mut().enumerate() {
        #[allow(clippy::cast_possible_truncation)]
        advance(column, x as u32, side, [NO_SLOT; 2], &mut outlines.vertical);
    }

    // Horizontal edges: runs merge along x, so one open slot per grid line,
    // closed before moving to the next.
    for y in 0..=n {
        let mut open = [CLOSED; 2];
        for x in 0..n {
            let top = if y == 0 {
                NO_SLOT
            } else {
                normalize(owner[(y - 1) * n + x])
            };
            let bottom = if y == n {
                NO_SLOT
            } else {
                normalize(owner[y * n + x])
            };
            #[allow(clippy::cast_possible_truncation)]
            advance(
                &mut open,
                y as u32,
                x as u32,
                boundary_slots(top, bottom),
                &mut outlines.horizontal,
            );
        }
        #[allow(clippy::cast_possible_truncation)]
        advance(
            &mut open,
            y as u32,
            side,
            [NO_SLOT; 2],
            &mut outlines.horizontal,
        );
    }

    outlines
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `side × side` owner grid from a picture: `.` is unowned, digits are
    /// slots.
    fn grid(rows: &[&str]) -> (Vec<u16>, u32) {
        let side = rows.len() as u32;
        let mut owner = Vec::with_capacity(rows.len() * rows.len());
        for row in rows {
            assert_eq!(row.chars().count(), rows.len(), "the grid must be square");
            for ch in row.chars() {
                owner.push(match ch {
                    '.' => NO_SLOT,
                    digit => digit.to_digit(10).expect("a slot digit") as u16,
                });
            }
        }
        (owner, side)
    }

    #[test]
    fn a_single_cell_is_outlined_on_all_four_sides() {
        let (owner, side) = grid(&["...", ".0.", "..."]);
        let outlines = extract(&owner, side, 1);
        assert_eq!(
            outlines.vertical[0],
            vec![
                Run {
                    axis: 1,
                    from: 1,
                    to: 2
                },
                Run {
                    axis: 2,
                    from: 1,
                    to: 2
                }
            ]
        );
        assert_eq!(
            outlines.horizontal[0],
            vec![
                Run {
                    axis: 1,
                    from: 1,
                    to: 2
                },
                Run {
                    axis: 2,
                    from: 1,
                    to: 2
                }
            ]
        );
        assert_eq!(outlines.len(), 4);
    }

    #[test]
    fn collinear_edges_merge_into_one_run() {
        // A 3×3 block: four runs, not twelve edges.
        let (owner, side) = grid(&["00000", "00000", "00000", "00000", "00000"]);
        let outlines = extract(&owner, side, 1);
        assert_eq!(
            outlines.len(),
            4,
            "a solid square is four merged runs: {outlines:?}"
        );
        assert_eq!(
            outlines.vertical[0],
            vec![
                Run {
                    axis: 0,
                    from: 0,
                    to: 5
                },
                Run {
                    axis: 5,
                    from: 0,
                    to: 5
                }
            ],
            "the grid border is a boundary (nothing outside belongs)"
        );
    }

    #[test]
    fn a_hole_is_outlined_too() {
        let (owner, side) = grid(&["000", "0.0", "000"]);
        let outlines = extract(&owner, side, 1);
        // Outer square: 4 runs. Inner hole: 2 vertical + 2 horizontal.
        assert_eq!(outlines.len(), 8);
    }

    #[test]
    fn two_adjacent_functions_each_outline_the_shared_edge() {
        let (owner, side) = grid(&["01", "01"]);
        let outlines = extract(&owner, side, 2);
        let shared = Run {
            axis: 1,
            from: 0,
            to: 2,
        };
        assert!(outlines.vertical[0].contains(&shared));
        assert!(outlines.vertical[1].contains(&shared));
    }

    #[test]
    fn a_diagonal_staircase_merges_at_its_corners() {
        let (owner, side) = grid(&["0...", ".0..", "..0.", "...0"]);
        let outlines = extract(&owner, side, 1);
        // Four diagonally-touching cells would be sixteen edges, but the
        // right edge of one cell and the left edge of the next are collinear
        // *and* adjacent, so each pair merges: five vertical runs and five
        // horizontal ones. This is the collinear-run merging of §7.3.6 doing
        // the one thing it is for — a run of edges is one polyline.
        assert_eq!(outlines.len(), 10);
        assert_eq!(
            outlines.vertical[0],
            vec![
                Run {
                    axis: 0,
                    from: 0,
                    to: 1
                },
                Run {
                    axis: 1,
                    from: 0,
                    to: 2
                },
                Run {
                    axis: 2,
                    from: 1,
                    to: 3
                },
                Run {
                    axis: 3,
                    from: 2,
                    to: 4
                },
                Run {
                    axis: 4,
                    from: 3,
                    to: 4
                },
            ]
        );
    }

    #[test]
    fn a_non_outlined_owner_is_not_a_boundary_of_the_outlined_one() {
        // What `build_field` produces for a function past the 512 cap: NO_SLOT,
        // which reads exactly like unowned padding.
        let (unowned, side) = grid(&["0.", "0."]);
        let (both, _) = grid(&["01", "01"]);
        let capped = extract(&unowned, side, 1);
        let uncapped = extract(&both, side, 2);
        assert_eq!(capped.vertical[0], uncapped.vertical[0]);
        assert_eq!(capped.horizontal[0], uncapped.horizontal[0]);

        // …and a grid that carries a slot past the cap anyway is treated the
        // same way rather than indexing past the run vectors.
        let guarded = extract(&both, side, 1);
        assert_eq!(guarded.vertical[0], capped.vertical[0]);
        assert_eq!(guarded.horizontal[0], capped.horizontal[0]);
    }

    #[test]
    fn an_empty_grid_or_no_slots_extracts_nothing() {
        let (owner, side) = grid(&["..", ".."]);
        assert_eq!(extract(&owner, side, 1).len(), 0);
        assert_eq!(extract(&owner, side, 0).len(), 0);
        assert_eq!(extract(&[], 0, 4).len(), 0);
    }

    /// Every emitted run must be non-empty and inside the grid, whatever the
    /// ownership pattern — the invariant the drawing code relies on.
    #[test]
    fn runs_are_well_formed_for_an_arbitrary_pattern() {
        let side = 32_u32;
        let mut owner = vec![NO_SLOT; (side * side) as usize];
        for (index, slot) in owner.iter_mut().enumerate() {
            // A deterministic scatter of three slots plus unowned cells.
            let value = (index as u64 * 2_654_435_761) % 7;
            *slot = match value {
                0..=2 => NO_SLOT,
                other => (other - 3) as u16,
            };
        }
        let outlines = extract(&owner, side, 4);
        assert_ne!(outlines.len(), 0);
        for runs in outlines.vertical.iter().chain(outlines.horizontal.iter()) {
            for run in runs {
                assert!(run.from < run.to, "empty run {run:?}");
                assert!(run.axis <= side && run.to <= side, "run escaped: {run:?}");
            }
        }
    }
}
