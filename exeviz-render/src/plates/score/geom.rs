//! The geometry the notation is built out of — **the variable-width ribbon**
//! and the four shapes that are not one.
//!
//! > **There is no music font.** Every glyph is a path built in the plate, and
//! > one primitive draws most of them: a **variable-width ribbon** — a
//! > Catmull-Rom centreline with a width at each anchor, offset along its
//! > normals into a filled outline. Clefs, rests, flags, slurs, hairpins,
//! > brackets, accidental bowls and the time-signature numerals are all tables
//! > of `(x, y, width)` anchors in staff spaces, which is what makes them
//! > tunable by eye. (§7.13)
//!
//! Engraved music is *filled shapes*, not strokes, and that is the reason the
//! primitive is an outline rather than a stroked polyline: a stroke has one
//! width, and a clef that has one width is a plotter's clef.
//!
//! Everything here is sampled at a **fixed** rate — `SPLINE_SAMPLES`,
//! `ELLIPSE_SAMPLES` — never adaptively (§10 mechanism 4), and every
//! transcendental goes through `libm` (§10.11).

use tiny_skia::{Path, PathBuilder};

use crate::canvas::Point;

/// Samples per Catmull-Rom segment.
pub(super) const SPLINE_SAMPLES: u32 = 14;

/// Samples per full ellipse.
pub(super) const ELLIPSE_SAMPLES: u32 = 64;

/// An axis-aligned rectangle as a path — every straight rule on the page
/// (staff lines, stems, barlines) because a **filled** rect has crisp butt
/// ends where a stroke would round them.
pub(super) fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Option<Path> {
    let (x0, x1) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };
    let (y0, y1) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
    polygon(&[
        Point::new(x0, y0),
        Point::new(x1, y0),
        Point::new(x1, y1),
        Point::new(x0, y1),
    ])
}

/// A vertical rule of `width` centred on `x`.
pub(super) fn vrule(x: f64, y0: f64, y1: f64, width: f64) -> Option<Path> {
    rect(x - width / 2.0, y0, x + width / 2.0, y1)
}

/// A horizontal rule of `height` centred on `y`.
pub(super) fn hrule(x0: f64, x1: f64, y: f64, height: f64) -> Option<Path> {
    rect(x0, y - height / 2.0, x1, y + height / 2.0)
}

/// A beam: a parallelogram with **vertical** sides, which is what a beam is —
/// the sides follow the stems, not the slope's normal.
pub(super) fn beam(x0: f64, y0: f64, x1: f64, y1: f64, thickness: f64) -> Option<Path> {
    polygon(&[
        Point::new(x0, y0),
        Point::new(x1, y1),
        Point::new(x1, y1 + thickness),
        Point::new(x0, y0 + thickness),
    ])
}

/// A closed polygon.
pub(super) fn polygon(points: &[Point]) -> Option<Path> {
    if points.len() < 3 {
        return None;
    }
    let mut builder = PathBuilder::new();
    for (index, point) in points.iter().enumerate() {
        let (x, y) = point.to_f32();
        if index == 0 {
            builder.move_to(x, y);
        } else {
            builder.line_to(x, y);
        }
    }
    builder.close();
    builder.finish()
}

/// Two contours in one path — filled even-odd for a ring (a minim's counter).
pub(super) fn ring(outer: &[Point], inner: &[Point]) -> Option<Path> {
    if outer.len() < 3 || inner.len() < 3 {
        return polygon(outer);
    }
    let mut builder = PathBuilder::new();
    for contour in [outer, inner] {
        for (index, point) in contour.iter().enumerate() {
            let (x, y) = point.to_f32();
            if index == 0 {
                builder.move_to(x, y);
            } else {
                builder.line_to(x, y);
            }
        }
        builder.close();
    }
    builder.finish()
}

/// Points of an ellipse with semi-axes `(a, b)` rotated `theta` radians
/// counter-clockwise *as seen on the page* (canvas y grows down).
pub(super) fn ellipse(center: Point, a: f64, b: f64, theta: f64) -> Vec<Point> {
    let (ct, st) = (libm::cos(theta), libm::sin(theta));
    (0..ELLIPSE_SAMPLES)
        .map(|step| {
            let angle = crate::canvas::TAU * f64::from(step) / f64::from(ELLIPSE_SAMPLES);
            let (x, y) = (a * libm::cos(angle), b * libm::sin(angle));
            let (xr, yr) = (x * ct - y * st, x * st + y * ct);
            Point::new(center.x + xr, center.y - yr)
        })
        .collect()
}

/// **The ribbon**: the outline of a stroke of varying width along `centre`.
///
/// `widths` is the *full* width at each centreline point; normals come from
/// centred differences, so a doubled point is a corner. Ends are butt caps,
/// which is invisible wherever the width tapers to nothing — and every glyph
/// table here tapers.
pub(super) fn ribbon(centre: &[Point], widths: &[f64]) -> Option<Path> {
    let n = centre.len();
    if n < 2 || widths.len() != n {
        return None;
    }
    let mut left = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(n);
    for index in 0..n {
        let prev = centre[index.saturating_sub(1)];
        let next = centre[(index + 1).min(n - 1)];
        let (dx, dy) = (next.x - prev.x, next.y - prev.y);
        let len = (dx * dx + dy * dy).sqrt();
        let (nx, ny) = if len > 1e-9 {
            (-dy / len, dx / len)
        } else {
            (0.0, 0.0)
        };
        let half = widths[index] / 2.0;
        left.push(Point::new(
            centre[index].x + nx * half,
            centre[index].y + ny * half,
        ));
        right.push(Point::new(
            centre[index].x - nx * half,
            centre[index].y - ny * half,
        ));
    }
    right.reverse();
    left.extend(right);
    polygon(&left)
}

/// Catmull-Rom through `anchors` (uniform parameterisation), with the width
/// interpolated along with the position — which is what makes a glyph a table
/// of `(x, y, width)` rather than a path a person has to close by hand.
pub(super) fn spline(anchors: &[(Point, f64)]) -> (Vec<Point>, Vec<f64>) {
    let n = anchors.len();
    if n < 2 {
        return (
            anchors.iter().map(|(p, _)| *p).collect(),
            anchors.iter().map(|(_, w)| *w).collect(),
        );
    }
    let at = |index: isize| -> (Point, f64) {
        #[allow(clippy::cast_possible_wrap)]
        let last = n as isize - 1;
        let clamped = index.clamp(0, last) as usize;
        anchors[clamped]
    };
    let mut points = Vec::new();
    let mut widths = Vec::new();
    for segment in 0..n - 1 {
        #[allow(clippy::cast_possible_wrap)]
        let here = segment as isize;
        let (p0, w0) = at(here - 1);
        let (p1, w1) = at(here);
        let (p2, w2) = at(here + 1);
        let (p3, w3) = at(here + 2);
        for step in 0..SPLINE_SAMPLES {
            let t = f64::from(step) / f64::from(SPLINE_SAMPLES);
            let (t2, t3) = (t * t, t * t * t);
            let c0 = -0.5 * t3 + t2 - 0.5 * t;
            let c1 = 1.5 * t3 - 2.5 * t2 + 1.0;
            let c2 = -1.5 * t3 + 2.0 * t2 + 0.5 * t;
            let c3 = 0.5 * t3 - 0.5 * t2;
            points.push(Point::new(
                c0 * p0.x + c1 * p1.x + c2 * p2.x + c3 * p3.x,
                c0 * p0.y + c1 * p1.y + c2 * p2.y + c3 * p3.y,
            ));
            widths.push(c0 * w0 + c1 * w1 + c2 * w2 + c3 * w3);
        }
    }
    let (last, last_w) = anchors[n - 1];
    points.push(last);
    widths.push(last_w);
    (points, widths)
}

/// A quadratic Bézier, sampled at a fixed rate — the spine of slurs and ties.
pub(super) fn quad(p0: Point, p1: Point, p2: Point, samples: u32) -> Vec<Point> {
    (0..=samples)
        .map(|step| {
            let t = f64::from(step) / f64::from(samples.max(1));
            let u = 1.0 - t;
            Point::new(
                u * u * p0.x + 2.0 * u * t * p1.x + t * t * p2.x,
                u * u * p0.y + 2.0 * u * t * p1.y + t * t * p2.y,
            )
        })
        .collect()
}

/// A filled disc — augmentation dots, repeat dots, the F clef's pair.
pub(super) fn disc(center: Point, radius: f64) -> Option<Path> {
    polygon(&ellipse(center, radius, radius, 0.0))
}
