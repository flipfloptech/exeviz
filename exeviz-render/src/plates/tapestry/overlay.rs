//! The entry marker (design §7.3.7).
//!
//! One mark sits on top of the cell field, and it is an *address made visible*:
//! the cell every execution starts in, reached through §4.8's VA→offset
//! translation, which is what puts a VA-native fact onto a file-addressed plate
//! (§7.3.2).
//!
//! # The three marks that are not here any more
//!
//! `PLATE_VERSION` 2 turns the other overlays off (§7.3.7): function outlines
//! became a one-cell darkening *in* the field, and the import constellations
//! and their labels are gone — "twenty-four stroked labels and their glyphs
//! scattered over the field were the second-loudest piece of noise on the
//! plate, after the outlines". The four glyph sets and the boundary-run
//! extractor went with them; sketch lane 6, which chose between the glyph sets,
//! is no longer read by this plate.
//!
//! The marker's circle is flattened through [`arc_points`], the crate's one arc
//! flattening rule (`ARC_SAGITTA_PX`), rather than tiny-skia's `push_circle`:
//! the vertex count of an arc is part of the output's definition, and having
//! two rules for it would be two things to keep equal across the three golden
//! triples (§10.9).

use tiny_skia::{Path, PathBuilder};

use crate::canvas::{arc_points, Point, TAU};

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
    fn a_degenerate_radius_yields_no_path_rather_than_a_panic() {
        let center = Point::new(1.0, 2.0);
        for radius in [0.0, -3.0, f64::NAN, f64::INFINITY] {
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

    /// The marker scales with the canvas rather than with the pixels (§7.1).
    ///
    /// Its *extent* scales exactly; its vertex count does not, and must not —
    /// the rings are flattened by `ARC_SAGITTA_PX`, so a bigger ring is a
    /// smoother one rather than the same polygon enlarged (§7.4.1).
    #[test]
    fn the_marker_scales_with_the_canvas() {
        let center = Point::new(0.0, 0.0);
        let small = entry_marker_path(center, 4.0).expect("a marker");
        let large = entry_marker_path(center, 16.0).expect("a marker");
        let ratio = f64::from(large.bounds().width()) / f64::from(small.bounds().width());
        assert!((ratio - 4.0).abs() < 1e-3, "ratio {ratio}");
        assert!(
            large.len() > small.len(),
            "a bigger ring should be flattened more finely: {} vs {}",
            large.len(),
            small.len()
        );
    }
}
