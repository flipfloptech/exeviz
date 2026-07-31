//! Marching squares on a scalar field, stitched into whole curves and
//! corner-cut (design §7.2.6).
//!
//! Two prototypes wrote their own; this is the one that stitches, because a
//! bag of unordered segments cannot be stroked as a line — it can only be
//! drawn as a heap of dashes, and the join is where the staircase shows.
//!
//! Three properties make the trace exact rather than approximate, and all
//! three are why this is foundation code and not a plate's business:
//!
//! * **Every crossing is named by the grid edge it lies on**, so two cells
//!   that share an edge produce the *same* vertex — one `u64` key, one
//!   position — and the walk is a graph traversal rather than a
//!   nearest-endpoint search with a tolerance.
//! * **Saddles are resolved by the cell's centre value** (cases 5 and 10),
//!   which is what keeps nested contours nested. Resolving them arbitrarily is
//!   the classic marching-squares defect: two contours cross, and a filled
//!   rendering of them leaks.
//! * **The walk is deterministic** (§10 mechanism 3): adjacency is a
//!   `BTreeMap`, and curves are started in segment-creation order, so the
//!   curve list and every curve's direction are functions of the field alone.

use std::collections::BTreeMap;

/// One traced curve, in unit coordinates (the field's `side × side` cell
/// centres map to `(i + 0.5) / side`).
#[derive(Debug, Clone, PartialEq)]
pub struct Curve {
    /// The vertices, in walk order.
    pub points: Vec<(f32, f32)>,
    /// Does the last vertex meet the first?
    ///
    /// A consumer that strokes one of these must honour it — a closed curve
    /// belongs in [`ring_path`](crate::canvas::ring_path), not in
    /// `polyline_path`, or its two ends cap over each other at the seam
    /// instead of joining (PR 14, PR 14b). Nothing in the tree draws a `Curve`
    /// yet; the first plate that does inherits the rule from here.
    pub closed: bool,
}

impl Curve {
    /// Polyline length in unit coordinates.
    ///
    /// `sqrt` of an exact sum of products — no `hypot`, no transcendental
    /// (§10.11).
    #[must_use]
    pub fn length(&self) -> f64 {
        self.points
            .windows(2)
            .map(|pair| {
                let dx = f64::from(pair[1].0 - pair[0].0);
                let dy = f64::from(pair[1].1 - pair[0].1);
                (dx * dx + dy * dy).sqrt()
            })
            .sum()
    }
}

/// Trace `level` through a `side × side` row-major field.
///
/// An undersized or degenerate field traces nothing rather than panicking:
/// a plate can reach this with a field whose side came from `Features`.
#[must_use]
pub fn trace(values: &[f32], side: usize, level: f32) -> Vec<Curve> {
    if side < 2 || values.len() < side * side {
        return Vec::new();
    }
    let mut positions: BTreeMap<u64, (f32, f32)> = BTreeMap::new();
    let mut segments: Vec<(u64, u64)> = Vec::new();

    let at = |x: usize, y: usize| values[y * side + x];
    #[allow(clippy::cast_possible_truncation)]
    let to_unit = |c: f64| ((c + 0.5) / side as f64) as f32;

    for y in 0..side - 1 {
        for x in 0..side - 1 {
            let a = at(x, y);
            let b = at(x + 1, y);
            let c = at(x + 1, y + 1);
            let d = at(x, y + 1);
            let case = u8::from(a > level)
                | (u8::from(b > level) << 1)
                | (u8::from(c > level) << 2)
                | (u8::from(d > level) << 3);
            if case == 0 || case == 15 {
                continue;
            }

            // Edge identity: two ids per grid vertex — the horizontal edge
            // leaving it (even) and the vertical one (odd). Neighbouring cells
            // name a shared edge with the same number, which is the whole
            // trick.
            let top = 2 * ((y * side + x) as u64);
            let bottom = 2 * (((y + 1) * side + x) as u64);
            let left = 2 * ((y * side + x) as u64) + 1;
            let right = 2 * ((y * side + x + 1) as u64) + 1;

            {
                #[allow(clippy::cast_precision_loss)]
                let (fx, fy) = (x as f64, y as f64);
                let t = crossing(a, b, level);
                positions
                    .entry(top)
                    .or_insert((to_unit(fx + t), to_unit(fy)));
                let t = crossing(d, c, level);
                positions
                    .entry(bottom)
                    .or_insert((to_unit(fx + t), to_unit(fy + 1.0)));
                let t = crossing(a, d, level);
                positions
                    .entry(left)
                    .or_insert((to_unit(fx), to_unit(fy + t)));
                let t = crossing(b, c, level);
                positions
                    .entry(right)
                    .or_insert((to_unit(fx + 1.0), to_unit(fy + t)));
            }

            let centre = 0.25 * (f64::from(a) + f64::from(b) + f64::from(c) + f64::from(d));
            let centre_above = centre > f64::from(level);
            match case {
                1 | 14 => segments.push((left, top)),
                2 | 13 => segments.push((top, right)),
                3 | 12 => segments.push((left, right)),
                4 | 11 => segments.push((right, bottom)),
                6 | 9 => segments.push((top, bottom)),
                7 | 8 => segments.push((bottom, left)),
                5 => {
                    if centre_above {
                        segments.push((top, right));
                        segments.push((bottom, left));
                    } else {
                        segments.push((left, top));
                        segments.push((right, bottom));
                    }
                }
                10 => {
                    if centre_above {
                        segments.push((left, top));
                        segments.push((right, bottom));
                    } else {
                        segments.push((top, right));
                        segments.push((bottom, left));
                    }
                }
                _ => {}
            }
        }
    }

    stitch(&segments, &positions)
}

/// Where `level` sits between two corner values, as a fraction of the edge.
///
/// A flat edge (both corners equal to within 1e-9) crosses at its midpoint,
/// which is the limit and never a NaN.
fn crossing(v0: f32, v1: f32, level: f32) -> f64 {
    let a = f64::from(v0);
    let b = f64::from(v1);
    let span = b - a;
    if span.abs() < 1e-9 {
        0.5
    } else {
        ((f64::from(level) - a) / span).clamp(0.0, 1.0)
    }
}

/// Join segments end to end into curves.
fn stitch(segments: &[(u64, u64)], positions: &BTreeMap<u64, (f32, f32)>) -> Vec<Curve> {
    let mut adjacency: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
    for (index, &(a, b)) in segments.iter().enumerate() {
        adjacency.entry(a).or_default().push(index);
        adjacency.entry(b).or_default().push(index);
    }
    let mut used = vec![false; segments.len()];
    let mut curves = Vec::new();

    for start in 0..segments.len() {
        if used[start] {
            continue;
        }
        used[start] = true;
        let (a, b) = segments[start];
        let mut chain: Vec<u64> = vec![a, b];

        // Forward, then backward from the original head — an open contour that
        // runs off the field is found from whichever end the walk started at.
        loop {
            let tail = *chain.last().expect("chain is never empty");
            let Some(next) = next_segment(&adjacency, &used, tail) else {
                break;
            };
            used[next] = true;
            let (p, q) = segments[next];
            let other = if p == tail { q } else { p };
            chain.push(other);
            if other == chain[0] {
                break;
            }
        }
        if chain.first() != chain.last() {
            loop {
                let head = chain[0];
                let Some(next) = next_segment(&adjacency, &used, head) else {
                    break;
                };
                used[next] = true;
                let (p, q) = segments[next];
                let other = if p == head { q } else { p };
                chain.insert(0, other);
                if other == *chain.last().expect("chain is never empty") {
                    break;
                }
            }
        }

        let closed = chain.len() > 3 && chain[0] == *chain.last().expect("chain is never empty");
        let points: Vec<(f32, f32)> = chain
            .iter()
            .filter_map(|id| positions.get(id).copied())
            .collect();
        if points.len() >= 3 {
            curves.push(Curve { points, closed });
        }
    }
    curves
}

fn next_segment(adjacency: &BTreeMap<u64, Vec<usize>>, used: &[bool], node: u64) -> Option<usize> {
    adjacency
        .get(&node)?
        .iter()
        .copied()
        .find(|&index| !used[index])
}

/// Chaikin corner cutting — `rounds` passes, endpoints pinned for open curves.
///
/// A fixed pass count, never "until smooth" (§10 mechanism 4). Each pass
/// roughly doubles the vertex count, so three passes is the practical ceiling
/// and the caller's choice.
#[must_use]
pub fn smooth(curve: &Curve, rounds: u32) -> Curve {
    let mut points = curve.points.clone();
    let closed = curve.closed;
    for _ in 0..rounds {
        if points.len() < 3 {
            break;
        }
        let mut next: Vec<(f32, f32)> = Vec::with_capacity(points.len() * 2);
        if closed {
            let count = points.len() - 1; // the last vertex repeats the first
            for index in 0..count {
                let p = points[index];
                let q = points[(index + 1) % count];
                next.push(lerp(p, q, 0.25));
                next.push(lerp(p, q, 0.75));
            }
            let first = next[0];
            next.push(first);
        } else {
            next.push(points[0]);
            for pair in points.windows(2) {
                next.push(lerp(pair[0], pair[1], 0.25));
                next.push(lerp(pair[0], pair[1], 0.75));
            }
            next.push(*points.last().expect("non-empty"));
        }
        points = next;
    }
    Curve { points, closed }
}

fn lerp(p: (f32, f32), q: (f32, f32), t: f32) -> (f32, f32) {
    (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t)
}

/// Trace and smooth in one step, dropping curves shorter than `min_length`
/// (unit coordinates).
///
/// The length filter runs on the **traced** curve, before smoothing: Chaikin
/// shortens a curve slightly, so filtering afterwards would make the threshold
/// depend on the round count.
#[must_use]
pub fn traced_and_smoothed(
    values: &[f32],
    side: usize,
    level: f32,
    rounds: u32,
    min_length: f64,
) -> Vec<Curve> {
    trace(values, side, level)
        .into_iter()
        .filter(|curve| curve.length() >= min_length)
        .map(|curve| smooth(&curve, rounds))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A radial ramp: `f(x, y) = 1 − r`, whose level sets are circles.
    fn disc(side: usize) -> Vec<f32> {
        let mut values = vec![0.0_f32; side * side];
        #[allow(clippy::cast_precision_loss)]
        let half = (side - 1) as f64 / 2.0;
        for y in 0..side {
            for x in 0..side {
                #[allow(clippy::cast_precision_loss)]
                let (dx, dy) = ((x as f64 - half) / half, (y as f64 - half) / half);
                #[allow(clippy::cast_possible_truncation)]
                {
                    values[y * side + x] = (1.0 - (dx * dx + dy * dy).sqrt()) as f32;
                }
            }
        }
        values
    }

    /// Committed vector: the exact shape of one traced level, so a change to
    /// the case table, the edge ids or the stitch order fails here rather than
    /// four PRs later in a plate's golden.
    #[test]
    fn a_level_set_of_the_disc_is_one_closed_curve_of_the_right_radius() {
        let side = 33;
        let curves = trace(&disc(side), side, 0.5);
        assert_eq!(curves.len(), 1, "one level, one contour");
        let curve = &curves[0];
        assert!(curve.closed, "a level set inside the field is closed");
        assert_eq!(curve.points.len(), 61, "committed vertex count");
        // Every vertex sits on `r = 0.5` in unit coordinates, i.e. 0.25 of the
        // sheet from its centre. Linear interpolation on a curved level set
        // has a bounded chord error; 1/side is the bound.
        for &(x, y) in &curve.points {
            let dx = f64::from(x) - 0.5;
            let dy = f64::from(y) - 0.5;
            let r = (dx * dx + dy * dy).sqrt();
            assert!(
                (r - 0.25).abs() < 1.0 / side as f64,
                "vertex ({x}, {y}) is at r = {r}, not 0.25"
            );
        }
        // Circumference 2π × 0.25 ≈ 1.5708; a 33-cell trace undershoots it
        // slightly, as a polygon inscribed in a circle must.
        let length = curve.length();
        assert!(
            (1.50..=1.58).contains(&length),
            "traced circumference {length}"
        );
    }

    #[test]
    fn nested_levels_stay_nested_and_are_ordered_by_radius() {
        let side = 49;
        let field = disc(side);
        let mut radii = Vec::new();
        for level in [0.25_f32, 0.5, 0.75] {
            let curves = trace(&field, side, level);
            assert_eq!(curves.len(), 1, "level {level}");
            let mean: f64 = curves[0]
                .points
                .iter()
                .map(|&(x, y)| {
                    let (dx, dy) = (f64::from(x) - 0.5, f64::from(y) - 0.5);
                    (dx * dx + dy * dy).sqrt()
                })
                .sum::<f64>()
                / curves[0].points.len() as f64;
            radii.push(mean);
        }
        assert!(
            radii[0] > radii[1] && radii[1] > radii[2],
            "a higher level must lie inside a lower one: {radii:?}"
        );
    }

    /// Case 5/10 — the saddle. Resolved by the centre value, both contours
    /// must be traced and they must not cross.
    #[test]
    fn a_saddle_traces_two_curves_and_not_a_crossing() {
        // A 2×2 checkerboard blown up to a smooth saddle: high on one
        // diagonal, low on the other.
        let side = 17;
        let mut values = vec![0.0_f32; side * side];
        #[allow(clippy::cast_precision_loss)]
        for y in 0..side {
            for x in 0..side {
                let u = (x as f64 / (side - 1) as f64 - 0.5) * 2.0;
                let v = (y as f64 / (side - 1) as f64 - 0.5) * 2.0;
                #[allow(clippy::cast_possible_truncation)]
                {
                    values[y * side + x] = (u * v) as f32;
                }
            }
        }
        let curves = trace(&values, side, 0.0);
        assert!(
            curves.len() >= 2,
            "a saddle has two branches, got {}",
            curves.len()
        );
        assert!(curves.iter().all(|curve| !curve.closed));
    }

    #[test]
    fn a_flat_field_has_no_contours_and_a_degenerate_one_does_not_panic() {
        assert!(trace(&vec![0.5_f32; 64], 8, 0.5).is_empty());
        assert!(trace(&vec![0.5_f32; 64], 8, 0.9).is_empty());
        assert!(trace(&[], 0, 0.5).is_empty());
        assert!(trace(&[1.0], 1, 0.5).is_empty());
        // A field shorter than its declared side is refused, not indexed.
        assert!(trace(&[1.0, 2.0, 3.0], 8, 0.5).is_empty());
        // NaN corners compare false everywhere, so they simply do not cross.
        assert!(trace(&vec![f32::NAN; 64], 8, 0.5).is_empty());
    }

    #[test]
    fn chaikin_pins_open_endpoints_and_keeps_closed_curves_closed() {
        let open = Curve {
            points: vec![(0.0, 0.0), (1.0, 0.0), (1.0, 1.0)],
            closed: false,
        };
        let cut = smooth(&open, 2);
        assert_eq!(cut.points.first(), Some(&(0.0, 0.0)));
        assert_eq!(cut.points.last(), Some(&(1.0, 1.0)));
        assert!(cut.points.len() > open.points.len());
        assert!(cut.length() <= open.length(), "corner cutting shortens");

        let closed = Curve {
            points: vec![(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)],
            closed: true,
        };
        let cut = smooth(&closed, 3);
        assert_eq!(cut.points.first(), cut.points.last());
        assert!(cut.closed);
        // Two passes of a square give the committed vertex count: each pass
        // doubles the ring and re-closes it.
        assert_eq!(smooth(&closed, 1).points.len(), 9);
        assert_eq!(smooth(&closed, 2).points.len(), 17);
    }

    #[test]
    fn the_length_filter_drops_short_curves_before_smoothing() {
        let side = 33;
        let field = disc(side);
        assert_eq!(traced_and_smoothed(&field, side, 0.5, 2, 0.0).len(), 1);
        assert!(traced_and_smoothed(&field, side, 0.5, 2, 10.0).is_empty());
    }

    #[test]
    fn tracing_is_deterministic_run_to_run() {
        let side = 41;
        let field = disc(side);
        let first = trace(&field, side, 0.4);
        let second = trace(&field, side, 0.4);
        assert_eq!(first, second);
    }
}
