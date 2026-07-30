//! Import constellations and the entry marker (design §7.3.7).
//!
//! Two marks sit on top of the cell field, and both are *addresses made
//! visible*: an import's glyph lands on the cell holding its thunk's file
//! offset, and the entry marker lands on the cell every execution starts in.
//! Both go through §4.8's VA→offset translation, which is what puts a VA-native
//! fact onto a file-addressed plate (§7.3.2).
//!
//! # The four glyph sets
//!
//! Sketch lane 6 selects one of four (§6.4), and the design names them:
//! diamond/dot, circle/dot, 4-point star, triangle/tick. They are stroked
//! polylines like everything else the plate draws, built at a unit radius and
//! scaled — so a glyph at 512² and the same glyph at 8192² are the same shape,
//! not the same pixels enlarged.
//!
//! The circle is flattened through [`arc_points`], the crate's one arc
//! flattening rule (`ARC_SAGITTA_PX`), rather than tiny-skia's `push_circle`:
//! the vertex count of an arc is part of the output's definition, and having
//! two rules for it would be two things to keep equal across the three golden
//! triples (§10.9).

use tiny_skia::{Path, PathBuilder};

use crate::canvas::{arc_points, Point, TAU};

/// Number of glyph sets lane 6 chooses between (§6.4, §7.3.7).
pub(super) const GLYPH_SETS: usize = 4;

/// Append an open polyline to a builder.
fn polyline(builder: &mut PathBuilder, points: &[Point]) {
    let Some(first) = points.first() else {
        return;
    };
    let (x, y) = first.to_f32();
    builder.move_to(x, y);
    for point in &points[1..] {
        let (x, y) = point.to_f32();
        builder.line_to(x, y);
    }
}

/// Append a closed polygon to a builder.
fn polygon(builder: &mut PathBuilder, points: &[Point]) {
    if points.len() < 3 {
        return;
    }
    polyline(builder, points);
    builder.close();
}

/// A regular `n`-gon of `radius` about `center`, first vertex at the top.
fn regular(center: Point, radius: f64, sides: u32) -> Vec<Point> {
    (0..sides)
        .map(|vertex| {
            let angle = -TAU / 4.0 + TAU * f64::from(vertex) / f64::from(sides);
            crate::canvas::polar(center, radius, angle)
        })
        .collect()
}

/// A star polygon alternating `radius` and `inner` over `points` spikes.
fn star(center: Point, radius: f64, inner: f64, points: u32) -> Vec<Point> {
    (0..points * 2)
        .map(|vertex| {
            let angle = -TAU / 4.0 + TAU * f64::from(vertex) / f64::from(points * 2);
            let r = if vertex % 2 == 0 { radius } else { inner };
            crate::canvas::polar(center, r, angle)
        })
        .collect()
}

/// One constellation glyph from set `set % 4`, centred at `center` with the
/// given outer radius (§7.3.7).
///
/// `None` for a degenerate radius, which a hostile `--size` cannot produce
/// (the clamp is `[512, 8192]`) but a future caller might.
#[must_use]
pub(super) fn glyph_path(set: usize, center: Point, radius: f64) -> Option<Path> {
    if !radius.is_finite() || radius <= 0.0 {
        return None;
    }
    let mut builder = PathBuilder::new();
    match set % GLYPH_SETS {
        // 0 — diamond / dot.
        0 => {
            polygon(&mut builder, &regular(center, radius, 4));
            polygon(&mut builder, &regular(center, radius * 0.22, 4));
        }
        // 1 — circle / dot.
        1 => {
            polygon(&mut builder, &arc_points(center, radius, 0.0, TAU));
            polygon(&mut builder, &regular(center, radius * 0.22, 4));
        }
        // 2 — four-point star.
        2 => {
            polygon(&mut builder, &star(center, radius, radius * 0.34, 4));
        }
        // 3 — triangle / tick.
        _ => {
            polygon(&mut builder, &regular(center, radius, 3));
            polyline(
                &mut builder,
                &[
                    center.offset(0.0, radius * 0.55),
                    center.offset(0.0, radius * 1.35),
                ],
            );
        }
    }
    builder.finish()
}

/// The entry point's ring-and-crosshair marker (§7.3.7).
///
/// Deliberately unlike every glyph set: it is the one mark on the plate that
/// means "here is where the program starts", so it must not be mistakable for
/// an import.
#[must_use]
pub(super) fn entry_marker_path(center: Point, radius: f64) -> Option<Path> {
    if !radius.is_finite() || radius <= 0.0 {
        return None;
    }
    let mut builder = PathBuilder::new();
    polygon(&mut builder, &arc_points(center, radius, 0.0, TAU));
    polygon(&mut builder, &arc_points(center, radius * 0.42, 0.0, TAU));
    for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        polyline(
            &mut builder,
            &[
                center.offset(dx * radius * 0.62, dy * radius * 0.62),
                center.offset(dx * radius * 1.55, dy * radius * 1.55),
            ],
        );
    }
    builder.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glyph_set_draws_something_distinct() {
        let center = Point::new(100.0, 100.0);
        let mut bounds = Vec::new();
        for set in 0..GLYPH_SETS {
            let path = glyph_path(set, center, 8.0).expect("a glyph");
            let rect = path.bounds();
            assert!(rect.width() > 0.0 && rect.height() > 0.0, "set {set}");
            bounds.push((
                path.len(),
                rect.left().to_bits(),
                rect.top().to_bits(),
                rect.right().to_bits(),
                rect.bottom().to_bits(),
            ));
        }
        bounds.sort_unstable();
        bounds.dedup();
        assert_eq!(
            bounds.len(),
            GLYPH_SETS,
            "two glyph sets are the same shape"
        );
    }

    #[test]
    fn the_set_index_wraps_rather_than_panicking() {
        // Lane 6 is taken modulo 4 by `SketchParams`, but a caller that passed
        // the raw lane must still get a glyph rather than an index panic.
        let center = Point::new(0.0, 0.0);
        for set in [0, 4, 17, usize::MAX] {
            assert!(glyph_path(set, center, 4.0).is_some(), "set {set}");
        }
    }

    #[test]
    fn a_degenerate_radius_yields_no_path_rather_than_a_panic() {
        let center = Point::new(1.0, 2.0);
        for radius in [0.0, -3.0, f64::NAN, f64::INFINITY] {
            assert!(glyph_path(0, center, radius).is_none());
            assert!(entry_marker_path(center, radius).is_none());
        }
    }

    #[test]
    fn the_entry_marker_is_bigger_than_its_ring_and_centred() {
        let center = Point::new(50.0, 60.0);
        let path = entry_marker_path(center, 10.0).expect("a marker");
        let bounds = path.bounds();
        // The crosshair arms reach 1.55 r, so the marker is wider than the ring.
        assert!(f64::from(bounds.width()) > 2.0 * 10.0);
        let mid_x = f64::from(bounds.left() + bounds.right()) / 2.0;
        let mid_y = f64::from(bounds.top() + bounds.bottom()) / 2.0;
        assert!((mid_x - center.x).abs() < 1e-3, "off centre: {mid_x}");
        assert!((mid_y - center.y).abs() < 1e-3, "off centre: {mid_y}");
    }

    #[test]
    fn glyphs_are_scale_invariant_shapes() {
        // The same glyph at two radii must be similar, not merely both present:
        // the plate scales marks with `size / 2048` (§7.1).
        let center = Point::new(0.0, 0.0);
        let small = glyph_path(2, center, 4.0).expect("a glyph");
        let large = glyph_path(2, center, 16.0).expect("a glyph");
        assert_eq!(small.len(), large.len());
        let ratio = f64::from(large.bounds().width()) / f64::from(small.bounds().width());
        assert!((ratio - 4.0).abs() < 1e-3, "ratio {ratio}");
    }
}
