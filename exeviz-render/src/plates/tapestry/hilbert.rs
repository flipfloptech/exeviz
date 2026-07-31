//! Hilbert order, curve index → grid coordinates, and cell geometry
//! (design §7.3.1).
//!
//! The tapestry folds file offsets onto a square so that file locality becomes
//! 2-D locality. Three numbers define that fold, and all three are integer
//! arithmetic — no float, no transcendental, so the layout is bit-identical
//! everywhere before a single pixel is touched (§10.11).
//!
//! * **Order** `k = clamp(⌈log2(max(file_size, 1)) / 2⌉, 6, 11)`
//!   ([`order_for`]) — a `2^k × 2^k` grid of `4^k` cells, 4,096 … 4,194,304.
//! * **Cell ranges**, which are *not* here: §7.3.1's proportional map lives in
//!   [`CellGeometry::range`](super::cells::CellGeometry::range), because it is
//!   a property of the file rather than of the curve. v1's `B = ⌈file_size /
//!   4^k⌉` was a curve constant and is gone with the void it produced.
//! * **[`d2xy`]** — §7.3.1's iterative form, transcribed rather than
//!   re-derived, because two implementations that disagree draw different
//!   pictures.
//!
//! The ceiling is computed as `(ceil_log2(n) + 1) / 2` in integers. That is
//! the same number as `⌈log2(n)/2⌉` by the standard identity
//! `⌈x/m⌉ = ⌈⌈x⌉/m⌉` for a positive integer `m` — stated here because the
//! alternative reading, `⌈log2(n)⌉/2`, is a different function (it is not
//! even an integer) and the difference is a factor of two in cell count.

/// Smallest Hilbert order (§7.3.1): a 64×64 grid of 4,096 cells.
pub(super) const MIN_ORDER: u32 = 6;

/// Largest Hilbert order (§7.3.1, §12.3): a 2048×2048 grid of 4,194,304 cells.
pub(super) const MAX_ORDER: u32 = 11;

/// `⌈log2(n)⌉` for `n ≥ 1`, in integers — the bit length of `n − 1`.
fn ceil_log2(n: u64) -> u32 {
    if n <= 1 {
        0
    } else {
        u64::BITS - (n - 1).leading_zeros()
    }
}

/// §7.3.1's order rule *before* its clamp: `⌈log2(max(file_size, 1)) / 2⌉`.
///
/// Split out from [`order_for`] because the difference between the two is
/// exactly §12.3's cap binding, and one arithmetic in two places is how the
/// grid and the cap report come to disagree ([`order_is_capped`]).
#[must_use]
fn unclamped_order_for(file_size: u64) -> u32 {
    let bits = ceil_log2(file_size.max(1));
    // ⌈b/2⌉ for an integer b.
    bits.div_ceil(2)
}

/// §7.3.1's order rule: `k = clamp(⌈log2(max(file_size, 1)) / 2⌉, 6, 11)`.
#[must_use]
pub(super) fn order_for(file_size: u64) -> u32 {
    unclamped_order_for(file_size).clamp(MIN_ORDER, MAX_ORDER)
}

/// Did §12.3's `cells ≤ 4^11 = 4,194,304` cap bind for this file size?
///
/// **The *upper* clamp only, and stated as the clamp rather than as its
/// current bound.** §12.3's row is a ceiling, so the cap binds exactly when the
/// order rule asked for a finer grid than [`order_for`] returned — resolution
/// the picture would otherwise have had. Comparing the two functions rather
/// than comparing against [`MAX_ORDER`] is the same answer today and cannot
/// drift tomorrow: if §7.3.1's clamp ever moves, this moves with it, and a
/// plate cannot end up reporting a cap at a grid it did not get or missing one
/// it did. [`MIN_ORDER`] needs no special case for the same reason — the floor
/// raises the order, so `unclamped < order_for` there and the answer is `false`
/// without a second branch. A floor grants resolution rather than removing it,
/// and is not a §12.3 cap at all.
///
/// The boundary is `file_size > 2^22` = 4 MiB, exactly, and the arithmetic is
/// worth writing down because it is what the sweep below checks against:
/// `ceil_log2(n)` is the bit length of `n − 1`, so the cap binds iff
/// `⌈bits/2⌉ > 11` iff `bits ≥ 23` iff `n > 2^22`. At 4,194,304 bytes the rule
/// asks for `k = 11` and gets it, so the grid *equals* the cap's value with
/// nothing lost and nothing to report; at 4,194,305 it asks for `k = 12` and
/// the clamp takes 3 of every 4 cells away. Above the boundary a cell holds
/// more than one byte and the plate is resampling the file rather than
/// resolving it (§7.3.1's own "1 byte for files ~4 MiB"), which is the fact
/// `exeviz:caps` exists to record.
///
/// Depends on `Features` alone — the file size — and not on
/// [`RenderOpts`](crate::plate::RenderOpts), which §12.3's contract permits but
/// does not require (see [`CapReport`](crate::plate::CapReport)).
#[must_use]
pub(super) fn order_is_capped(file_size: u64) -> bool {
    unclamped_order_for(file_size) > order_for(file_size)
}

/// Grid side `2^k` for an order.
#[must_use]
pub(super) fn side(order: u32) -> u32 {
    1_u32 << order.min(MAX_ORDER)
}

/// Cell count `4^k` for an order.
#[must_use]
pub(super) fn cell_count(order: u32) -> u64 {
    let side = u64::from(side(order));
    side * side
}

/// §7.3.1's `d2xy`: curve index → grid coordinates, standard iterative form.
///
/// `d` is taken modulo `4^k`, so a caller that walks past the end of the curve
/// wraps rather than producing coordinates off the grid. Nothing in the plate
/// does that; a hand-edited sidecar cannot reach this at all (the index is
/// derived from the grid, never from `Features`), and the guard is here so the
/// function is total.
#[must_use]
pub(super) fn d2xy(order: u32, d: u64) -> (u32, u32) {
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
    // Both coordinates are < n ≤ 2^11, so the casts are exact.
    #[allow(clippy::cast_possible_truncation)]
    (x as u32, y as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// §7.3.1's order rule, worked by hand at the boundaries that matter.
    #[test]
    fn order_rule_is_the_documented_one() {
        // The floor binds for everything up to 4 KiB: ⌈log2(4096)/2⌉ = 6.
        assert_eq!(order_for(0), MIN_ORDER);
        assert_eq!(order_for(1), MIN_ORDER);
        assert_eq!(order_for(4_096), 6);
        // 4 KiB + 1 byte needs 13 bits, ⌈13/2⌉ = 7.
        assert_eq!(order_for(4_097), 7);
        assert_eq!(order_for(16_384), 7);
        assert_eq!(order_for(16_385), 8);
        assert_eq!(order_for(1 << 20), 10);
        assert_eq!(order_for((1 << 20) + 1), 11);
        // The ceiling binds from 4 MiB up.
        assert_eq!(order_for(5 << 20), MAX_ORDER);
        assert_eq!(order_for(u64::MAX), MAX_ORDER);
    }

    /// The reading matters: `⌈log2(n)/2⌉`, not `⌈log2(n)⌉/2`.
    ///
    /// At 5 MiB the two differ by a factor of two in cells per axis, and the
    /// design fixes the first: §7.3.5 quotes "one byte per cell — any file over
    /// ~4 MiB", which is only true at `k = 11`.
    #[test]
    fn the_order_rule_reproduces_the_designs_own_worked_example() {
        let five_mib = 5 * 1_024 * 1_024;
        assert_eq!(order_for(five_mib), 11);
        // 5 MiB over 4^11 cells is 1.25 bytes each — §7.3's "1 byte for files
        // under 4 MiB, 35 for a 144 MB library", by the proportional map.
        assert_eq!(cell_count(order_for(five_mib)), 4_194_304);
    }

    /// §12.3's `cells ≤ 4^11` cap binds **exactly** above 4 MiB, swept over
    /// the whole range a file size can take rather than at today's fixtures.
    ///
    /// The sweep is every power of two and its two neighbours from 0 bytes to
    /// `u64::MAX`, plus the 4 MiB boundary itself: **190 sizes, 125 of them
    /// above the boundary and 65 at or below it**, each checked against an
    /// independent statement of the rule (`size > 2^22`). The largest committed
    /// fixture is 26,184 bytes and §7.3's own worked examples run to a 144 MB
    /// library, so the boundary sits *inside* the shipping range while no
    /// fixture is near it — which is why a sweep, and not the point today's
    /// corpus lands on.
    ///
    /// Mutation: `order_is_capped` comparing `>=` instead of `>` reports a cap
    /// wherever the rule got the order it asked for — which, now that the
    /// comparison is against [`order_for`] rather than [`MAX_ORDER`], is every
    /// size the clamp leaves alone; the sweep fails at the first of them, with
    /// `1025: reported true, wanted false`. Against the old
    /// `> MAX_ORDER` form the same mutation failed at 1048577, the first size
    /// asking for `k = 11` — one mutation, two failure points, because the two
    /// formulations are equivalent only on the answer and not on the way it is
    /// wrong.
    #[test]
    fn the_cell_cap_binds_exactly_above_four_mebibytes() {
        let mut sizes = vec![0_u64, 1, 2, 3, (1 << 22) - 1, 1 << 22, (1 << 22) + 1];
        for bit in 0..64 {
            let power = 1_u64 << bit;
            sizes.push(power.saturating_sub(1));
            sizes.push(power);
            sizes.push(power.saturating_add(1));
        }
        sizes.push(u64::MAX);
        sizes.sort_unstable();
        sizes.dedup();
        assert_eq!(sizes.len(), 190, "the sweep changed size");

        let mut capped = 0;
        for size in sizes {
            // Independent of the implementation: the cap bound iff the file
            // needs more cells than 4^11 to hold one byte each.
            let wanted = size > (1 << 22);
            assert_eq!(
                order_is_capped(size),
                wanted,
                "{size}: reported {}, wanted {wanted}",
                order_is_capped(size)
            );
            // …and whenever it bound, the grid really is the cap's own value.
            if wanted {
                assert_eq!(order_for(size), MAX_ORDER, "{size}");
                assert_eq!(cell_count(order_for(size)), 4_194_304, "{size}");
                capped += 1;
            } else {
                assert!(cell_count(order_for(size)) <= 4_194_304, "{size}");
            }
            // The floor is not a cap: a 1-byte file is at MIN_ORDER and
            // reports nothing.
            if size <= 4_096 {
                assert_eq!(order_for(size), MIN_ORDER, "{size}");
                assert!(!order_is_capped(size), "{size}");
            }
        }
        assert_eq!(
            capped, 125,
            "the sweep must cover both halves: 125 sizes above the boundary, 65 at or below"
        );
    }

    /// §7.3.1's first property test: `d2xy` is a bijection onto the grid.
    ///
    /// Exhaustive for every order the plate can select, `4^11` inclusive —
    /// 4,194,304 indices at the top, which is the whole point: the curve is
    /// the addressing scheme, so a collision anywhere is two file regions
    /// painted on one cell.
    #[test]
    fn d2xy_is_a_bijection_at_every_order() {
        for order in MIN_ORDER..=MAX_ORDER {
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

    /// §7.3.1's second property test: consecutive indices are grid neighbours.
    #[test]
    fn consecutive_indices_differ_by_one_step() {
        for order in MIN_ORDER..=MAX_ORDER {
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
    /// is the whole reason the tapestry uses this curve rather than a raster.
    #[test]
    fn quadrants_are_contiguous_regions() {
        for order in MIN_ORDER..=MAX_ORDER {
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
    }

    /// The curve starts and ends where the standard construction puts it, so a
    /// future refactor cannot quietly mirror or rotate the whole picture.
    #[test]
    fn the_curve_is_anchored_at_the_documented_corners() {
        for order in MIN_ORDER..=MAX_ORDER {
            let last = cell_count(order) - 1;
            assert_eq!(d2xy(order, 0), (0, 0), "k={order}");
            assert_eq!(d2xy(order, last), (side(order) - 1, 0), "k={order}");
        }
        // The k = 1 base case, spelled out: the U that every larger order is
        // built from.
        assert_eq!(d2xy(1, 0), (0, 0));
        assert_eq!(d2xy(1, 1), (0, 1));
        assert_eq!(d2xy(1, 2), (1, 1));
        assert_eq!(d2xy(1, 3), (1, 0));
    }

    #[test]
    fn out_of_range_indices_wrap_instead_of_escaping_the_grid() {
        let order = MIN_ORDER;
        let count = cell_count(order);
        assert_eq!(d2xy(order, count), d2xy(order, 0));
        assert_eq!(d2xy(order, count + 7), d2xy(order, 7));
        assert!(d2xy(order, u64::MAX).0 < side(order));
    }
}
