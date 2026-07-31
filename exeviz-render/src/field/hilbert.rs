//! The Hilbert curve: index → grid coordinates (design §7.2.6, §7.3.1).
//!
//! # Why this is foundation
//!
//! Three plates fold an address or an offset onto the plane with this curve
//! and each of them needs the *same* fold: the tapestry (§7.3.1, file offsets
//! at orders 6–11), the orrery (§7.8 stage 2, its weighted offset axis at
//! order 12) and cartography (§7.10, four elevation lattices at orders 3–6).
//! §7.2.6 draws the line at "numerics that are *right*, not art that is
//! *tuned*", and a curve index is as right-or-wrong as a number gets: two
//! implementations that disagree about one bit paint two different pictures of
//! the same file, and the golden set would call that a plate change.
//!
//! It arrived here as a **pure move** from `plates::tapestry::hilbert`, which
//! is where PR 10 wrote it — §7.3.1's iterative form, transcribed rather than
//! re-derived, with its three property tests. Nothing about the arithmetic
//! changed and no pixel moved; the tapestry's pixel goldens are the proof, and
//! they were not regenerated.
//!
//! # What stayed in the tapestry, and why
//!
//! The **order rule** did: `k = clamp(⌈log2(max(file_size, 1)) / 2⌉, 6, 11)` is
//! a statement about how finely *that plate* resolves *its* subject, and
//! §12.3's `cells ≤ 4^11` cap is read off it. The orrery fixes order 12 and
//! cartography sums four lattices; none of the three shares a rule, so
//! promoting one would have made two plates quote a constant that means
//! nothing to them. The curve is shared; the sampling of it is the plate's.
//!
//! [`MAX_ORDER`] here is therefore *this function's* domain — the largest
//! order whose coordinates still fit a `u32` and whose cell count still fits a
//! `u64` — and not any plate's ceiling. The tapestry clamps to 11 before it
//! calls in, exactly as it did when it owned the file.
//!
//! Everything here is integer arithmetic: no float, no transcendental, so the
//! layout is bit-identical on all three pinned triples before a pixel is
//! touched (§10.11).

/// Largest order this module answers for: a `2^16 × 2^16` lattice.
///
/// The bound is the types, not a plate: at order 16 a coordinate is 65,535
/// (the largest `u32` a `1 << order` can name without the shift itself
/// overflowing at 32) and the cell count is `4^16 = 2^32`, which a `u64` index
/// holds exactly. A caller asking for more is clamped rather than wrapped —
/// `1 << 32` on a `u32` is a panic in debug and nonsense in release, and
/// neither is an answer.
pub const MAX_ORDER: u32 = 16;

/// Grid side `2^k` for an order, clamped to [`MAX_ORDER`].
#[must_use]
pub fn side(order: u32) -> u32 {
    1_u32 << order.min(MAX_ORDER).min(31)
}

/// Cell count `4^k` for an order, clamped to [`MAX_ORDER`].
#[must_use]
pub fn cell_count(order: u32) -> u64 {
    let side = u64::from(side(order));
    side * side
}

/// §7.3.1's `d2xy`: curve index → grid coordinates, standard iterative form.
///
/// ```text
/// (x, y, t) = (0, 0, d)
/// for s in [1, 2, 4, …, 2^(k−1)]:
///     rx = 1 & (t / 2)
///     ry = 1 & (t ^ rx)
///     if ry == 0:
///         if rx == 1: (x, y) = (s−1−x, s−1−y)
///         (x, y) = (y, x)
///     (x, y) = (x + s·rx, y + s·ry)
///     t = t / 4
/// ```
///
/// `d` is taken modulo `4^k`, so a caller that walks past the end of the curve
/// wraps rather than producing coordinates off the grid. No plate does that —
/// the tapestry's index comes from its own cell count, the orrery's from a
/// clamped axis position — and the guard is here so the function is total on
/// every `u64`, which is what lets a caller hand it a value derived from a
/// hand-edited sidecar without a bounds check of its own.
#[must_use]
pub fn d2xy(order: u32, d: u64) -> (u32, u32) {
    let order = order.min(MAX_ORDER);
    let n = u64::from(side(order));
    let mut t = d % (n * n);
    let (mut x, mut y) = (0_u64, 0_u64);
    let mut s = 1_u64;
    while s < n {
        let rx = 1 & (t / 2);
        let ry = 1 & (t ^ rx);
        if ry == 0 {
            if rx == 1 {
                x = s - 1 - x;
                y = s - 1 - y;
            }
            core::mem::swap(&mut x, &mut y);
        }
        x += s * rx;
        y += s * ry;
        t /= 4;
        s *= 2;
    }
    // Both coordinates are < n ≤ 2^16, so the casts are exact.
    #[allow(clippy::cast_possible_truncation)]
    (x as u32, y as u32)
}

/// The inverse of [`d2xy`]: grid coordinates → curve index, the standard
/// iterative form.
///
/// ```text
/// d = 0
/// for s in [n/2, n/4, …, 1]:
///     rx = (x & s) > 0
///     ry = (y & s) > 0
///     d += s·s·((3·rx) ^ ry)
///     rotate (x, y) by (rx, ry) about the whole grid
/// ```
///
/// # Why the foundation owns the inverse too
///
/// A plate that folds an address onto the sheet with [`d2xy`] and then has to
/// answer "**which** address is under this point" — cartography does, for its
/// provinces, its ground ornament and its unsurveyed blank (§7.10) — needs the
/// two directions to be the same curve to the bit. Two implementations of one
/// bijection is precisely the shape §7.2.6 moved `d2xy` here to avoid, and the
/// pair is checkable in a way neither half is alone: `xy2d ∘ d2xy` is the
/// identity on the whole grid, which
/// `xy2d_is_the_exact_inverse_of_d2xy` asserts exhaustively to order 11.
///
/// Coordinates are taken modulo the grid side, so a caller that computed one
/// from a clamped float gets an answer rather than a panic; the order is
/// clamped to [`MAX_ORDER`] exactly as [`d2xy`] clamps it.
#[must_use]
pub fn xy2d(order: u32, x: u32, y: u32) -> u64 {
    let order = order.min(MAX_ORDER);
    let n = u64::from(side(order));
    let (mut x, mut y) = (u64::from(x) % n, u64::from(y) % n);
    let mut d = 0_u64;
    let mut s = n / 2;
    while s > 0 {
        let rx = u64::from((x & s) > 0);
        let ry = u64::from((y & s) > 0);
        d += s * s * ((3 * rx) ^ ry);
        // The rotation is about the *whole* grid here, where `d2xy` rotates
        // about the sub-square it is descending into — the two are the same
        // transformation read in opposite directions.
        if ry == 0 {
            if rx == 1 {
                x = n - 1 - x;
                y = n - 1 - y;
            }
            core::mem::swap(&mut x, &mut y);
        }
        s /= 2;
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The orders any plate in the design can ask for: the tapestry's 6–11
    /// (§7.3.1), cartography's 3–6 (§7.10) and the orrery's 12 (§7.8).
    const PLATE_ORDERS: [u32; 3] = [6, 11, 12];

    /// §7.3.1's first property test: `d2xy` is a bijection onto the grid.
    ///
    /// Exhaustive up to order 11 — 4,194,304 indices at the top, the
    /// tapestry's own ceiling — and the curve is the addressing scheme, so a
    /// collision anywhere is two file regions painted on one cell. Orders 12
    /// and above are covered by the adjacency and quadrant tests below rather
    /// than exhaustively: order 12 alone is 16.7 M indices and order 16 is
    /// 4.3 G, which is a fuzzing budget and not a unit test's.
    ///
    /// Mutation: `t /= 4` → `t /= 2`, which reads two bits of the index where
    /// the construction reads one quadrant's worth, fails here at
    /// `k=2: d=8 collides at (0, 0)`. (Dropping the `core::mem::swap` in the
    /// `ry == 0` branch does **not** fail this test — it produces a different
    /// curve that is still a bijection, and is caught by the adjacency test
    /// below instead. Worth recording: the obvious mutation is not the one
    /// this assertion catches.)
    #[test]
    fn d2xy_is_a_bijection_at_every_order_a_plate_uses() {
        for order in 1..=11 {
            let count = cell_count(order);
            let side = u64::from(side(order));
            let mut seen = vec![0_u64; (count as usize).div_ceil(64)];
            for d in 0..count {
                let (x, y) = d2xy(order, d);
                assert!(
                    u64::from(x) < side && u64::from(y) < side,
                    "k={order} d={d}"
                );
                let cell = u64::from(y) * side + u64::from(x);
                let (word, bit) = ((cell / 64) as usize, cell % 64);
                assert_eq!(
                    seen[word] & (1 << bit),
                    0,
                    "k={order}: d={d} collides at ({x}, {y})"
                );
                seen[word] |= 1 << bit;
            }
        }
    }

    /// §7.3.1's second property test: consecutive indices are grid
    /// neighbours — swept over the orders the plates use, including the
    /// orrery's 12, where the walk is 16.7 M steps and is the strongest
    /// available statement about an order too large to enumerate as a set.
    ///
    /// Mutation: replacing `t / 2` with `t / 4` in `rx` fails at
    /// `k=6: d=4 jumped from (1, 0) to (1, 3)`. Dropping the
    /// `core::mem::swap` — the mutation the bijection test above cannot see —
    /// fails here too.
    #[test]
    fn consecutive_indices_differ_by_one_step() {
        for order in PLATE_ORDERS {
            let count = cell_count(order);
            let mut previous = d2xy(order, 0);
            for d in 1..count {
                let current = d2xy(order, d);
                let dx = current.0.abs_diff(previous.0);
                let dy = current.1.abs_diff(previous.1);
                assert!(
                    dx + dy == 1,
                    "k={order}: d={d} jumped from {previous:?} to {current:?}"
                );
                previous = current;
            }
        }
    }

    /// §7.3.1's third property test: quadrant locality.
    ///
    /// Indices in `[q·4^(k−1), (q+1)·4^(k−1))` stay inside one quadrant — the
    /// property that makes "near in the file" mean "near on the page", which
    /// is why three plates use this curve rather than a raster. Checked to
    /// order 11 exhaustively and at 12 by sampling the quadrant of every
    /// 4,096th index, which is enough to catch a quadrant that has moved.
    #[test]
    fn quadrants_are_contiguous_regions() {
        for order in 3..=11 {
            let half = u64::from(side(order)) / 2;
            let quarter = cell_count(order) / 4;
            for quadrant in 0..4 {
                let mut corners = std::collections::BTreeSet::new();
                for d in quadrant * quarter..(quadrant + 1) * quarter {
                    let (x, y) = d2xy(order, d);
                    corners.insert((u64::from(x) / half, u64::from(y) / half));
                }
                assert_eq!(
                    corners.len(),
                    1,
                    "k={order}: quadrant {quadrant} spans {corners:?}"
                );
            }
        }
        let half = u64::from(side(12)) / 2;
        let quarter = cell_count(12) / 4;
        for quadrant in 0..4 {
            let mut corners = std::collections::BTreeSet::new();
            for step in 0..quarter / 4_096 {
                let (x, y) = d2xy(12, quadrant * quarter + step * 4_096);
                corners.insert((u64::from(x) / half, u64::from(y) / half));
            }
            assert_eq!(
                corners.len(),
                1,
                "k=12: quadrant {quadrant} spans {corners:?}"
            );
        }
    }

    /// The curve starts and ends where the standard construction puts it, so a
    /// future refactor cannot quietly mirror or rotate three plates at once.
    #[test]
    fn the_curve_is_anchored_at_the_documented_corners() {
        for order in 1..=MAX_ORDER {
            let last = cell_count(order) - 1;
            assert_eq!(d2xy(order, 0), (0, 0), "k={order}");
            assert_eq!(d2xy(order, last), (side(order) - 1, 0), "k={order}");
        }
        // The k = 1 base case, spelled out: the U every larger order is built
        // from.
        assert_eq!(d2xy(1, 0), (0, 0));
        assert_eq!(d2xy(1, 1), (0, 1));
        assert_eq!(d2xy(1, 2), (1, 1));
        assert_eq!(d2xy(1, 3), (1, 0));
    }

    /// The domain is the types, and it is total: an order past [`MAX_ORDER`]
    /// clamps and an index past the end wraps, rather than shifting a `u32` by
    /// 32 or indexing off the grid.
    ///
    /// Mutation: dropping `order.min(MAX_ORDER)` from [`side`] fails here with
    /// `left: 131072, right: 65536` at `side(MAX_ORDER + 1)` — the shift runs
    /// past the lattice this module answers for, and at order 32 it would
    /// overflow the shift itself.
    #[test]
    fn the_domain_is_the_types_rather_than_a_plates_ceiling() {
        assert_eq!(side(MAX_ORDER), 65_536);
        assert_eq!(cell_count(MAX_ORDER), 1_u64 << 32);
        assert_eq!(side(MAX_ORDER + 1), side(MAX_ORDER));
        assert_eq!(side(u32::MAX), side(MAX_ORDER));
        assert_eq!(cell_count(u32::MAX), cell_count(MAX_ORDER));
        assert_eq!(d2xy(u32::MAX, 7), d2xy(MAX_ORDER, 7));

        let count = cell_count(6);
        assert_eq!(d2xy(6, count), d2xy(6, 0));
        assert_eq!(d2xy(6, count + 7), d2xy(6, 7));
        assert!(d2xy(6, u64::MAX).0 < side(6));
        // …and at the orrery's own order, where the index is a clamped axis
        // position and the wrap is what makes a clamp unnecessary.
        assert!(d2xy(12, u64::MAX).0 < side(12));
        assert_eq!(d2xy(12, cell_count(12)), (0, 0));
    }

    /// [`xy2d`] is the exact inverse of [`d2xy`], exhaustively to order 11 and
    /// by sampling at 12 — the property cartography's "which address is under
    /// this point" rests on (§7.10's provinces, ornament and unsurveyed
    /// blank).
    ///
    /// Both directions are checked, because they fail differently: `xy2d(d2xy)`
    /// catches an inverse that lost information and `d2xy(xy2d)` catches one
    /// that invented it.
    ///
    /// Mutation: rotating about `s` instead of `n` — writing `x = s - 1 - x`,
    /// which is what `d2xy`'s own body says and is the transcription error a
    /// reader of the two functions side by side would make — fails here with
    /// `attempt to subtract with overflow`, because `s` counts *down* here and
    /// *up* there. Dropping the `core::mem::swap` fails with
    /// `k=2: d=1 -> (1, 0), left: 3, right: 1`, which is why the sweep starts
    /// at order 1 rather than at a plate's own order: the two curves agree
    /// everywhere on the 2×2 grid and part company on the 4×4 one.
    #[test]
    fn xy2d_is_the_exact_inverse_of_d2xy() {
        for order in 1..=11 {
            for d in 0..cell_count(order) {
                let (x, y) = d2xy(order, d);
                assert_eq!(xy2d(order, x, y), d, "k={order}: d={d} -> ({x}, {y})");
            }
        }
        // Order 12 by sampling: 16.7 M round trips is a fuzzing budget, and
        // every 997th index is coprime with the curve's own periods.
        for step in 0..cell_count(12) / 997 {
            let d = step * 997;
            let (x, y) = d2xy(12, d);
            assert_eq!(xy2d(12, x, y), d, "k=12: d={d}");
        }
        // …and the other direction, on the grid rather than on the index.
        for order in 1..=8 {
            let n = side(order);
            for y in 0..n {
                for x in 0..n {
                    assert_eq!(
                        d2xy(order, xy2d(order, x, y)),
                        (x, y),
                        "k={order}: ({x}, {y})"
                    );
                }
            }
        }
    }

    /// [`xy2d`]'s domain matches [`d2xy`]'s: the order clamps and the
    /// coordinates wrap, so a coordinate derived from a clamped float is an
    /// answer rather than an index off the grid.
    #[test]
    fn xy2d_is_total_on_every_coordinate() {
        assert_eq!(xy2d(6, 0, 0), 0);
        assert_eq!(xy2d(6, side(6) - 1, 0), cell_count(6) - 1);
        // Wrapping, both coordinates and the order.
        assert_eq!(xy2d(6, side(6), 0), xy2d(6, 0, 0));
        assert_eq!(xy2d(6, side(6) + 3, 5), xy2d(6, 3, 5));
        assert_eq!(xy2d(u32::MAX, 7, 9), xy2d(MAX_ORDER, 7, 9));
        assert_eq!(xy2d(0, 0, 0), 0);
        assert!(xy2d(11, u32::MAX, u32::MAX) < cell_count(11));
    }
}
