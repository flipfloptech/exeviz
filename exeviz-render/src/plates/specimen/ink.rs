//! The pen: filled ribbons, hairlines and closed contours (§7.5).
//!
//! Everything here draws a *filled* shape rather than a uniform stroke,
//! because that is the whole difference between "drawn" and "plotted": a
//! stroked path has one weight, a ribbon has a weight per millimetre of its
//! length. A tapering ribbon is a polygon whose two flanks are offset from a
//! spine by a per-sample half-width, so a stem can leave its parent as a flare
//! and end at a true point the way a nib does.
//!
//! # Closed contours go through the foundation (§11.3.1)
//!
//! A shape that closes is stroked closed, through [`crate::canvas::ring_path`],
//! whose `debug_assert!` refuses an open run; [`crate::canvas::polyline_path`]
//! carries the mirror assertion and refuses a ring. The specimen has three
//! closed families — the capsule's shells, the rosette head's shell, and the
//! club and spore tips — and every one of them is stroked through
//! [`stroke_ring`] here rather than through a polyline that happens to come
//! back to its start. The prototype stroked all three as open polylines
//! through its own `PathBuilder`, which is exactly the defect PR 14 and PR 14b
//! were about: tiny-skia caps both ends where a path meets its own start, so
//! instead of one join there are two caps and the seam is a half-covered
//! pixel.
//!
//! [`blob`] therefore returns the `n` *distinct* points of a profile and never
//! the repeated closing point; [`ring`] is what adds it, and it is the only
//! way a closed contour is spelled in this plate.

use tiny_skia::Color;

use crate::canvas::{polygon_path, polyline_path, ring_path, Canvas, Point};

/// A cubic Bézier evaluated at `t`.
pub(super) fn cubic(p0: Point, p1: Point, p2: Point, p3: Point, t: f64) -> Point {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    Point::new(
        a * p0.x + b * p1.x + c * p2.x + d * p3.x,
        a * p0.y + b * p1.y + c * p2.y + d * p3.y,
    )
}

/// A cubic flattened into `n + 1` samples.
///
/// A fixed sample count rather than an adaptive subdivision: §10 mechanism 4
/// forbids converge-until-epsilon, and the count is part of the output's
/// definition.
pub(super) fn sample_cubic(p0: Point, p1: Point, p2: Point, p3: Point, n: usize) -> Vec<Point> {
    let n = n.max(2);
    let inv = 1.0 / (n as f64);
    (0..=n)
        .map(|i| cubic(p0, p1, p2, p3, (i as f64) * inv))
        .collect()
}

/// Unit tangents at every sample of a polyline (central differences).
fn tangents(pts: &[Point]) -> Vec<(f64, f64)> {
    let n = pts.len();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let a = pts[i.saturating_sub(1)];
        let b = pts[(i + 1).min(n - 1)];
        let (mut dx, mut dy) = (b.x - a.x, b.y - a.y);
        let len = (dx * dx + dy * dy).sqrt();
        if len > 1e-12 {
            dx /= len;
            dy /= len;
        } else {
            dx = 1.0;
            dy = 0.0;
        }
        out.push((dx, dy));
    }
    out
}

/// Fill a tapering ribbon: a spine plus a half-width per sample.
///
/// The two flanks are offset along the spine normal and joined into one closed
/// polygon. Where `half` reaches zero the ribbon comes to a true point.
pub(super) fn fill_ribbon(canvas: &mut Canvas, pts: &[Point], half: &[f64], color: Color) {
    if pts.len() < 2 || half.len() != pts.len() {
        return;
    }
    let tan = tangents(pts);
    let mut outline: Vec<Point> = Vec::with_capacity(pts.len() * 2);
    for i in 0..pts.len() {
        let (nx, ny) = (-tan[i].1, tan[i].0);
        outline.push(Point::new(pts[i].x + nx * half[i], pts[i].y + ny * half[i]));
    }
    for i in (0..pts.len()).rev() {
        let (nx, ny) = (-tan[i].1, tan[i].0);
        outline.push(Point::new(pts[i].x - nx * half[i], pts[i].y - ny * half[i]));
    }
    fill_polygon(canvas, &outline, color);
}

/// A ribbon whose half-width runs from `h0` to `h1` on a smoothstep, so the
/// join at the parent is a flare and the tip is a point.
pub(super) fn fill_taper(canvas: &mut Canvas, pts: &[Point], h0: f64, h1: f64, color: Color) {
    let n = pts.len();
    if n < 2 {
        return;
    }
    let inv = 1.0 / ((n - 1) as f64);
    let half: Vec<f64> = (0..n)
        .map(|i| {
            let t = (i as f64) * inv;
            let s = t * t * (3.0 - 2.0 * t);
            h0 + (h1 - h0) * s
        })
        .collect();
    fill_ribbon(canvas, pts, &half, color);
}

/// A closed polygon fill.
pub(super) fn fill_polygon(canvas: &mut Canvas, pts: &[Point], color: Color) {
    if let Some(path) = polygon_path(pts) {
        canvas.fill_path(&path, color);
    }
}

/// A hairline **open** run — engraved striation, tethers, the finest filaments.
///
/// Refuses a ring by construction: [`polyline_path`]'s `debug_assert!` fires on
/// one, and the caller wanted [`stroke_ring`].
pub(super) fn hairline(canvas: &mut Canvas, pts: &[Point], color: Color, width: f64) {
    if pts.len() < 2 {
        return;
    }
    if let Some(path) = polyline_path(pts) {
        canvas.stroke_path(&path, color, width);
    }
}

/// A hairline **closed** contour: one contour, one join, no seam (§11.3.1).
///
/// Takes the profile's distinct points and closes them here, so a caller
/// cannot accidentally hand a ring to [`hairline`].
pub(super) fn stroke_ring(canvas: &mut Canvas, profile: &[Point], color: Color, width: f64) {
    if profile.len() < 3 {
        return;
    }
    let closed = ring(profile);
    if let Some(path) = ring_path(&closed) {
        canvas.stroke_path(&path, color, width);
    }
}

/// The ring form of a profile: its points with the first repeated as the last,
/// which is [`crate::canvas::is_ring`]'s definition of closed.
pub(super) fn ring(profile: &[Point]) -> Vec<Point> {
    let mut closed = profile.to_vec();
    if let Some(&first) = profile.first() {
        closed.push(first);
    }
    closed
}

/// Offset a spine sideways by `f(t)`, in place.
pub(super) fn displace(pts: &mut [Point], f: impl Fn(f64) -> f64) {
    let n = pts.len();
    if n < 2 {
        return;
    }
    let tan = tangents(pts);
    let inv = 1.0 / ((n - 1) as f64);
    for i in 0..n {
        let t = (i as f64) * inv;
        let d = f(t);
        pts[i] = Point::new(pts[i].x - tan[i].1 * d, pts[i].y + tan[i].0 * d);
    }
}

/// A closed profile: a radius function sampled at `n` angles about `center`,
/// returned as `n` **distinct** points (no repeated closing point).
pub(super) fn blob(center: Point, n: usize, radius: impl Fn(f64) -> f64) -> Vec<Point> {
    let n = n.max(8);
    let step = crate::canvas::TAU / (n as f64);
    (0..n)
        .map(|i| {
            let a = (i as f64) * step;
            let r = radius(a);
            Point::new(center.x + r * libm::cos(a), center.y + r * libm::sin(a))
        })
        .collect()
}

/// The point on a polyline at parameter `t`, plus the local tangent direction.
pub(super) fn seat_on(spine: &[Point], t: f64, fallback: f64) -> (Point, f64) {
    if spine.len() < 2 {
        return (
            spine.first().copied().unwrap_or(Point::new(0.0, 0.0)),
            fallback,
        );
    }
    let last = spine.len() - 1;
    let f = t.clamp(0.0, 1.0) * (last as f64);
    let i = (f as usize).min(last - 1);
    let frac = f - (i as f64);
    let a = spine[i];
    let b = spine[i + 1];
    let p = Point::new(a.x + (b.x - a.x) * frac, a.y + (b.y - a.y) * frac);
    (p, libm::atan2(b.y - a.y, b.x - a.x))
}
