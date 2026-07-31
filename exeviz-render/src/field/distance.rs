//! The chamfer distance transform, with **nearest-source memory** (design
//! §7.2.6, §7.10).
//!
//! Two passes over a mask — one down-and-right, one up-and-left — propagate
//! each cell's nearest source *coordinate* rather than its distance, and the
//! distance is then the exact Euclidean distance to whatever coordinate
//! arrived. That is Danielsson's vector transform rather than a weighted
//! chamfer, and the difference is the whole reason this is the version that
//! got promoted:
//!
//! * **A weighted chamfer accumulates a distance** (3-4, 5-7-11, …), so its
//!   error grows with the distance travelled and it can only ever answer *how
//!   far*. §7.10 needs the other question answered — "a chamfer distance
//!   transform that remembers the **nearest land cell**, not just the
//!   distance" — because a settlement that folds a long way offshore has to be
//!   walked *to* somewhere, and mid-ocean is flat, so a gradient walk finds
//!   nothing.
//! * **The propagated coordinate makes the distance nearly exact** rather than
//!   nearly proportional: every value here is `√(Δx² + Δy²)` to a real source
//!   cell, so the only error possible is having propagated the *wrong* source.
//!   That happens, it is rare, and it is bounded and measured rather than
//!   asserted away — see `the_two_pass_transform_is_within_a_measured_margin_
//!   of_brute_force`.
//!
//! # Why this is foundation and not plate
//!
//! §7.2.6's line is "numerics that are *right*, not art that is *tuned*", and
//! a nearest-neighbour field is as right-or-wrong as a number gets: it has one
//! correct answer (the brute-force one) and this module's job is to get close
//! to it cheaply. Nothing here decides what a picture looks like — a plate
//! chooses the mask, the resolution and what to do with the answer, and this
//! chooses none of them. The PR plan names it explicitly: PR 16 "adds marching
//! squares and the chamfer distance transform to `field/`".
//!
//! # Cost
//!
//! `O(side²)` with a constant of eight neighbour relaxations per cell and no
//! allocation beyond the two output planes. At cartography's 256² shore grid
//! that is 65,536 cells and 524,288 relaxations, which is under a millisecond
//! and is why the plate can afford to rebuild it per render.

/// Largest grid side this module answers for.
///
/// The bound is the source coordinate type: sources are remembered as a
/// `(u16, u16)` pair with [`u16::MAX`] reserved as "no source reached here",
/// so the last addressable coordinate is 65,534 and a side of 65,535 would
/// make a real cell indistinguishable from the sentinel.
pub const MAX_SIDE: usize = 65_535;

/// The `x` (or `y`) value that means "no source has reached this cell".
const NO_SOURCE: u16 = u16::MAX;

/// The neighbours relaxed on the forward (top-left → bottom-right) pass.
///
/// The causal half-neighbourhood: every offset points at a cell this pass has
/// already finalised, which is what makes one sweep enough to carry a source
/// arbitrarily far down and to the right. Output-defining, and pinned by
/// `the_passes_are_the_two_declared_half_neighbourhoods`.
pub const FORWARD_NEIGHBOURS: [(i32, i32); 4] = [(-1, 0), (0, -1), (-1, -1), (1, -1)];

/// The neighbours relaxed on the backward (bottom-right → top-left) pass —
/// the reflection of [`FORWARD_NEIGHBOURS`] through the origin.
pub const BACKWARD_NEIGHBOURS: [(i32, i32); 4] = [(1, 0), (0, 1), (1, 1), (-1, 1)];

/// How many forward/backward sweep **pairs** the transform runs.
///
/// **Two, and it is a fixed count rather than a convergence** (§10 mechanism
/// 4): the second sweep is run unconditionally and nothing tests whether the
/// field stopped moving. Two rather than one because one is measurably wrong
/// and two measurably is not — over the twenty masks of
/// `the_two_pass_transform_is_exact_on_the_masks_measured`, one pair leaves
/// **373 of 280,200 cells** carrying the wrong source, peaking at **1.6036
/// cells** of error, and two pairs leave **none**. A single pair is the
/// textbook 8SED transform and its residual error is the textbook's too; the
/// second pair costs one more `O(side²)` walk, which at cartography's 256²
/// shore grid is half a millisecond.
///
/// **Measured at the resolution a plate ships**, which it was not at first:
/// the masks are 24², 41² and **256²**, the last being cartography's own
/// `SHORE_GRID`, because a sufficiency established at 41² is a claim about a
/// different transform (a reviewer's minor finding, and a fair one).
///
/// The same review asked for the **sparse** 256² mask as well as the dense
/// one, on the grounds that long distances are where a wrong source has room
/// to propagate. It was right, and by a wide margin: adding it took the
/// one-pair error from 12 cells at a 0.5084 peak to the 373 at 1.6036 quoted
/// above — more than three cells of the shore grid, on the transform the
/// plate actually ships.
///
/// A third pair moves **no cell on any of the twenty masks** — the plateau
/// row, and it is a live comparison in that test rather than a remembered
/// one, for the same reason.
pub const SWEEPS: u32 = 2;

/// What the transform found: for every cell, the nearest source cell and the
/// distance to it, in **cells**.
///
/// A cell that is itself a source has distance `0.0` and is its own source. On
/// a mask with no source at all, every distance is [`f32::INFINITY`] and every
/// source is `None` — the degenerate case a plate can reach with a
/// `Features`-derived mask (a sheet with no land on it), so it answers rather
/// than panicking.
#[derive(Debug, Clone, PartialEq)]
pub struct Nearest {
    side: usize,
    distance: Vec<f32>,
    source: Vec<(u16, u16)>,
}

impl Nearest {
    /// Transform a `side × side` row-major mask whose `true` cells are the
    /// sources.
    ///
    /// An undersized, oversized or degenerate input yields an empty transform
    /// rather than a panic: a plate can reach this with a side derived from
    /// `Features`.
    #[must_use]
    pub fn from_mask(mask: &[bool], side: usize) -> Self {
        Nearest::with_sweeps(mask, side, SWEEPS)
    }

    /// [`Nearest::from_mask`] at a chosen sweep count.
    ///
    /// Not public: [`SWEEPS`] is the answer, and a caller choosing its own
    /// would be choosing its own accuracy. It exists so the one-pair transform
    /// stays in the suite as a **live control** (§11.8.1 rule 1) rather than
    /// as a remembered number — the figures in [`SWEEPS`]'s documentation are
    /// re-measured against it on every run.
    fn with_sweeps(mask: &[bool], side: usize, sweeps: u32) -> Self {
        if side == 0 || side > MAX_SIDE || mask.len() < side * side {
            return Nearest {
                side: 0,
                distance: Vec::new(),
                source: Vec::new(),
            };
        }
        let mut distance = vec![f32::INFINITY; side * side];
        let mut source = vec![(NO_SOURCE, NO_SOURCE); side * side];
        for y in 0..side {
            for x in 0..side {
                if mask[y * side + x] {
                    distance[y * side + x] = 0.0;
                    // In range because `side ≤ MAX_SIDE`.
                    #[allow(clippy::cast_possible_truncation)]
                    {
                        source[y * side + x] = (x as u16, y as u16);
                    }
                }
            }
        }

        let mut field = Nearest {
            side,
            distance,
            source,
        };
        field.sweep(sweeps);
        field
    }

    /// `sweeps` forward/backward pass pairs.
    fn sweep(&mut self, sweeps: u32) {
        let side = self.side;
        for _ in 0..sweeps {
            for y in 0..side {
                for x in 0..side {
                    self.relax(x, y, &FORWARD_NEIGHBOURS);
                }
            }
            for y in (0..side).rev() {
                for x in (0..side).rev() {
                    self.relax(x, y, &BACKWARD_NEIGHBOURS);
                }
            }
        }
    }

    /// Adopt a neighbour's source when it is nearer than the one this cell
    /// already holds.
    ///
    /// The comparison is on the **true** distance to the candidate source, not
    /// on the neighbour's distance plus a step weight, which is what keeps the
    /// answer Euclidean.
    fn relax(&mut self, x: usize, y: usize, neighbours: &[(i32, i32); 4]) {
        let side = self.side;
        for (dx, dy) in neighbours {
            let (nx, ny) = (x as i64 + i64::from(*dx), y as i64 + i64::from(*dy));
            if nx < 0 || ny < 0 || nx >= side as i64 || ny >= side as i64 {
                continue;
            }
            #[allow(clippy::cast_sign_loss)]
            let (source_x, source_y) = self.source[ny as usize * side + nx as usize];
            if source_x == NO_SOURCE {
                continue;
            }
            let ddx = f64::from(source_x) - x as f64;
            let ddy = f64::from(source_y) - y as f64;
            // `sqrt` of an exact sum of products: IEEE-exact, no transcendental
            // (§10.11).
            #[allow(clippy::cast_possible_truncation)]
            let candidate = (ddx * ddx + ddy * ddy).sqrt() as f32;
            if candidate < self.distance[y * side + x] {
                self.distance[y * side + x] = candidate;
                self.source[y * side + x] = (source_x, source_y);
            }
        }
    }

    /// Grid side in cells; `0` for a degenerate input.
    #[must_use]
    pub fn side(&self) -> usize {
        self.side
    }

    /// Did any cell of the mask carry a source?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.side == 0 || self.source.iter().all(|(x, _)| *x == NO_SOURCE)
    }

    /// Every distance, row-major, in cells.
    #[must_use]
    pub fn distances(&self) -> &[f32] {
        &self.distance
    }

    /// Distance from one cell to its nearest source, in cells.
    ///
    /// [`f32::INFINITY`] where nothing reached, and for an out-of-range cell —
    /// "infinitely far from land" is the honest answer to "how far is this
    /// place that is not on the sheet".
    #[must_use]
    pub fn distance_at(&self, x: usize, y: usize) -> f32 {
        if x >= self.side || y >= self.side {
            return f32::INFINITY;
        }
        self.distance[y * self.side + x]
    }

    /// The nearest source cell, or `None` where nothing reached.
    #[must_use]
    pub fn source_at(&self, x: usize, y: usize) -> Option<(usize, usize)> {
        if x >= self.side || y >= self.side {
            return None;
        }
        let (source_x, source_y) = self.source[y * self.side + x];
        if source_x == NO_SOURCE {
            return None;
        }
        Some((source_x as usize, source_y as usize))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Brute force: the exact answer, `O(n⁴)`, for small grids only.
    fn brute_force(mask: &[bool], side: usize) -> Vec<f32> {
        let mut out = vec![f32::INFINITY; side * side];
        for y in 0..side {
            for x in 0..side {
                let mut best = f64::INFINITY;
                for sy in 0..side {
                    for sx in 0..side {
                        if !mask[sy * side + sx] {
                            continue;
                        }
                        let dx = sx as f64 - x as f64;
                        let dy = sy as f64 - y as f64;
                        best = best.min((dx * dx + dy * dy).sqrt());
                    }
                }
                #[allow(clippy::cast_possible_truncation)]
                {
                    out[y * side + x] = best as f32;
                }
            }
        }
        out
    }

    /// A deterministic pseudo-random mask, so the sweep below is a sweep and
    /// not one hand-drawn picture.
    fn scattered(side: usize, density: u64, salt: u64) -> Vec<bool> {
        let mut state = 0x2545_f491_4f6c_dd1d ^ salt;
        (0..side * side)
            .map(|_| {
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                (state >> 33) % 1_000 < density
            })
            .collect()
    }

    /// A single source: the distance field is exactly the Euclidean distance
    /// to it, everywhere, because there is no wrong source to propagate.
    ///
    /// Mutation: dropping the backward pass (deleting the second loop in
    /// [`Nearest::sweep`]) fails here with `(0, 0): left: inf, right:
    /// 2.828427` — every cell above or to the left of the source keeps
    /// `f32::INFINITY`, which is the defect the two-pass structure exists to
    /// prevent and the one a plate would see as a quadrant of the sheet with
    /// no coast in it. (It also fails the accuracy test, at `9336 of 18056
    /// cells wrong, peaking at inf`.)
    #[test]
    fn one_source_gives_the_exact_euclidean_distance_to_it() {
        let side = 5;
        let mut mask = vec![false; side * side];
        mask[2 * side + 2] = true;
        let field = Nearest::from_mask(&mask, side);
        for y in 0..side {
            for x in 0..side {
                let dx = x as f64 - 2.0;
                let dy = y as f64 - 2.0;
                #[allow(clippy::cast_possible_truncation)]
                let expect = (dx * dx + dy * dy).sqrt() as f32;
                assert!(
                    (field.distance_at(x, y) - expect).abs() < 1e-6,
                    "({x}, {y}): left: {}, right: {expect}",
                    field.distance_at(x, y)
                );
                assert_eq!(field.source_at(x, y), Some((2, 2)));
            }
        }
        assert!(!field.is_empty());
    }

    /// **Two sweep pairs are enough and three change nothing — measured at
    /// the resolution the plate ships, not only at a toy one.**
    ///
    /// Review's minor finding: this was measured at 24² and 41² while
    /// cartography's shore transform runs at 256², and the "three pairs
    /// change nothing" row in [`SWEEPS`]'s doc was remembered rather than
    /// run. Both are fixed here: 256² is in the sweep (with the sparse
    /// densities, because brute force over a dense 256² mask is 2·10⁹
    /// comparisons and this is a PR-time test), and the third pair is a live
    /// row compared cell by cell against the shipped two.
    ///
    /// Mutation: `SWEEPS` 2 → 1 fails the exactness assertion with the
    /// printed count; a third pair that changed anything would fail the
    /// plateau assertion instead, which is the claim `SWEEPS`'s doc makes.
    #[test]
    fn the_two_pass_transform_is_exact_on_the_masks_measured() {
        let mut worst = [0.0_f32; 3];
        let mut wrong = [0_usize; 3];
        let mut total = 0_usize;
        let mut plateau_checked = 0_usize;
        let mut plateau_moved = 0_usize;
        // The shipping grid is in the list: `plates::cartography`'s
        // `SHORE_GRID` is 256, and a sufficiency measured only at 41² would
        // be a claim about a different transform.
        //
        // 256² carries two of the four densities rather than all four, and
        // the reason is the *reference*, not the transform: `brute_force` is
        // `O(side⁴)` with a `continue` on non-sources, so one 256² mask is
        // 4.3·10⁹ iterations whatever its density and four of them is not a
        // PR-time measurement. The two kept are the extremes — 2 per mille
        // (131 sources on a 65,536-cell grid) and 200 per mille — because
        // the **sparse** mask is the harder case for a vector transform:
        // long distances are where a wrong source has room to propagate,
        // which is exactly what the second pass pair exists to repair.
        // (An earlier version of this comment said 256² kept "the sparse
        // ones" and called a density-2 mask 32,768 sources; both were wrong,
        // and the row it justified was the densest of the four.)
        for (side, densities) in [
            (24_usize, &[2_u64, 8, 40, 200][..]),
            (41, &[2, 8, 40, 200][..]),
            (256, &[2, 200][..]),
        ] {
            for &density in densities {
                for salt in [0_u64, 7] {
                    let mask = scattered(side, density, salt);
                    if !mask.iter().any(|cell| *cell) {
                        continue;
                    }
                    let exact = brute_force(&mask, side);
                    let one = Nearest::with_sweeps(&mask, side, 1);
                    let shipped = Nearest::from_mask(&mask, side);
                    let three = Nearest::with_sweeps(&mask, side, SWEEPS + 1);
                    // The plateau row, live: a third pair moves no distance
                    // and no source anywhere on this mask. Recorded here and
                    // asserted after the exactness rows, so that a `SWEEPS`
                    // mutation fails on accuracy rather than on this.
                    plateau_checked += 1;
                    plateau_moved += usize::from(three != shipped);
                    for (index, truth) in exact.iter().enumerate() {
                        for (slot, field) in [&one, &shipped, &three].into_iter().enumerate() {
                            let error = field.distances()[index] - truth;
                            assert!(
                                error >= -1e-6,
                                "the transform under-reports at {index}, which would be a \
                                 distance to no source at all"
                            );
                            worst[slot] = worst[slot].max(error);
                            if error > 1e-6 {
                                wrong[slot] += 1;
                            }
                        }
                        total += 1;
                    }
                }
            }
        }
        eprintln!(
            "chamfer vs brute force over {total} cells (sides 24, 41 and the shipped 256): one \
             pair {} wrong (peak {:.4}), {SWEEPS} pairs {} wrong (peak {:.4}), three pairs {} \
             wrong; the plateau was checked on {plateau_checked} masks",
            wrong[0], worst[0], wrong[1], worst[1], wrong[2]
        );
        assert!(
            wrong[0] > 0,
            "one pass pair is already exact here, so the second is buying nothing and \
             SWEEPS should be 1"
        );
        assert_eq!(
            wrong[1], 0,
            "two pass pairs left {} of {total} cells wrong, peaking at {:.4}",
            wrong[1], worst[1]
        );
        assert_eq!(
            plateau_moved, 0,
            "a further sweep pair moved the field on {plateau_moved} of {plateau_checked} \
             masks, so `SWEEPS` is not at a plateau and its doc comment needs re-reading"
        );
    }

    /// The source memory is the point, so it is asserted directly: every cell
    /// names a source that **is** a source, and the distance it reports is the
    /// distance to that named cell.
    ///
    /// Mutation: updating `distance` without updating `source` in
    /// [`Nearest::relax`] fails with `a source reached every cell` — the
    /// propagation stops dead, every non-source cell keeps the `None` it was
    /// initialised with, and the field is left knowing how far the shore is
    /// and not where it is. That is exactly the failure §7.10 records
    /// ("climbing the height gradient does nothing in mid-ocean because
    /// mid-ocean is flat"), and note which assertion caught it: the distances
    /// stay *finite and correct* under this mutation, so the accuracy test
    /// above is blind to it.
    #[test]
    fn every_cell_names_a_real_source_at_the_distance_it_reports() {
        let side = 32;
        let mask = scattered(side, 30, 3);
        let field = Nearest::from_mask(&mask, side);
        for y in 0..side {
            for x in 0..side {
                let (sx, sy) = field.source_at(x, y).expect("a source reached every cell");
                assert!(mask[sy * side + sx], "({x}, {y}) names a non-source");
                let dx = sx as f64 - x as f64;
                let dy = sy as f64 - y as f64;
                #[allow(clippy::cast_possible_truncation)]
                let to_named = (dx * dx + dy * dy).sqrt() as f32;
                assert!(
                    (field.distance_at(x, y) - to_named).abs() < 1e-6,
                    "({x}, {y}) reports {:.4} to ({sx}, {sy}) which is {to_named:.4} away",
                    field.distance_at(x, y)
                );
            }
        }
    }

    /// Every parameter of the promotion, pinned: the two half-neighbourhoods,
    /// their reflection relationship, the sentinel, and the side bound.
    ///
    /// §11.8.1: "a promotion gets a check pinning every parameter". These are
    /// output-defining — a different neighbourhood is a different (and, for a
    /// non-causal one, a *wrong*) field — and nothing else in the tree would
    /// notice one changing.
    ///
    /// Mutation: replacing `(1, -1)` in [`FORWARD_NEIGHBOURS`] — the
    /// anti-diagonal, the one that looks redundant — with a duplicate of
    /// `(-1, 0)` fails here with `left: [(-1, 0), (0, -1), (-1, -1), (-1, 0)]`.
    /// **And it fails nothing else**, which is why this test exists: measured,
    /// `the_two_pass_transform_is_exact_on_the_masks_measured` stays green
    /// under it, because the second pass pair recovers what the crippled first
    /// one lost. A parameter that only one test can see is a parameter that
    /// needs its own test (§11.8.1 rule 2).
    #[test]
    fn the_passes_are_the_two_declared_half_neighbourhoods() {
        assert_eq!(FORWARD_NEIGHBOURS, [(-1, 0), (0, -1), (-1, -1), (1, -1)]);
        assert_eq!(BACKWARD_NEIGHBOURS, [(1, 0), (0, 1), (1, 1), (-1, 1)]);
        for (index, (dx, dy)) in FORWARD_NEIGHBOURS.iter().enumerate() {
            assert_eq!(
                BACKWARD_NEIGHBOURS[index],
                (-dx, -dy),
                "the backward pass is the forward pass reflected"
            );
        }
        // Causality: the forward pass may only read cells it has already
        // written, which is `y < 0`, or `y == 0` and `x < 0`.
        for (dx, dy) in FORWARD_NEIGHBOURS {
            assert!(dy < 0 || (dy == 0 && dx < 0), "({dx}, {dy}) is not causal");
        }
        assert_eq!(NO_SOURCE, u16::MAX);
        assert_eq!(MAX_SIDE, 65_535);
    }

    /// The degenerate inputs a `Features`-derived mask can produce: no
    /// sources, a zero side, a short slice, a side past the coordinate type.
    ///
    /// Mutation: removing the `mask.len() < side * side` guard turns the
    /// "short slice" case into `index out of bounds: the len is 3 but the
    /// index is 3`, a panic where §9.6 reserves panics for internal invariant
    /// violations and a hand-edited sidecar is not one.
    #[test]
    fn a_degenerate_mask_answers_rather_than_panicking() {
        let empty = Nearest::from_mask(&[false; 16], 4);
        assert!(empty.is_empty());
        assert_eq!(empty.side(), 4);
        assert!(empty.distance_at(1, 1).is_infinite());
        assert_eq!(empty.source_at(1, 1), None);

        assert_eq!(Nearest::from_mask(&[], 0).side(), 0);
        assert!(Nearest::from_mask(&[], 0).is_empty());
        assert_eq!(Nearest::from_mask(&[true; 3], 4).side(), 0);
        assert_eq!(Nearest::from_mask(&[true; 4], MAX_SIDE + 1).side(), 0);

        // Out of range is "infinitely far", not a panic.
        let one = Nearest::from_mask(&[true, false, false, false], 2);
        assert!(one.distance_at(9, 9).is_infinite());
        assert_eq!(one.source_at(0, 9), None);
    }

    /// A solid mask is its own zero field, and a half-and-half mask gives the
    /// distance to the straight boundary — the shape a coastline has locally,
    /// and the one an offshore water line is drawn from.
    #[test]
    fn a_straight_boundary_gives_a_ramp_perpendicular_to_it() {
        let side = 16;
        let solid = vec![true; side * side];
        let field = Nearest::from_mask(&solid, side);
        assert!(field.distances().iter().all(|d| *d == 0.0));

        let half: Vec<bool> = (0..side * side).map(|index| index % side < 8).collect();
        let field = Nearest::from_mask(&half, side);
        for y in 0..side {
            for x in 0..side {
                let expect = if x < 8 { 0.0 } else { (x - 7) as f32 };
                assert!(
                    (field.distance_at(x, y) - expect).abs() < 1e-6,
                    "({x}, {y}): {} != {expect}",
                    field.distance_at(x, y)
                );
            }
        }
    }
}
