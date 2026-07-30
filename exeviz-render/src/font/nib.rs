//! The broad-nib sweep (design §7.4.1) — a second way of putting the same
//! skeletons down.
//!
//! > a nib is a line segment of fixed length held at a fixed angle, and
//! > sweeping it along a polyline segment leaves a parallelogram, so the union
//! > of those parallelograms over a glyph's polyline is exactly the pen's
//! > track.
//!
//! The shipped font is a monoline engineer's hand. A medieval book hand is a
//! **broad nib held at a fixed angle**: the same skeleton, swept by a flat
//! edge, gives thick verticals, hairline diagonals and slab terminals for
//! free, and that single technique is most of the look.
//!
//! **It is a renderer, not a second font.** One text repertoire, one
//! transliteration (§2.4.3, §2.4.4), two ways of putting it down — which is
//! why it lives beside the glyph table rather than in the plate that wanted
//! it, and why the repertoire tests in [`super`] cover both.
//!
//! # Two rules are normative, and both were found the hard way
//!
//! 1. **A glyph's entry and exit serifs must be drawn near-perpendicular to
//!    the nib.** Parallel to it they are hairlines and invisible — the pen
//!    sweeping along its own edge leaves no width at all.
//!    [`Nib::perpendicular`] is the direction to draw them in, and
//!    [`Nib::thickness_along`] is the measurement that says why.
//! 2. **A nib-swept letter is filled twice** — once with a nib widened by
//!    twice the outline in the outline colour, once at true width in the fill
//!    — **never stroked**. Stroking a nib track outlines every internal
//!    parallelogram and corrugates the letter. [`layers`] returns the two
//!    paths, in the order they are filled.

use tiny_skia::{Path, PathBuilder};

use crate::canvas::{radians, Point};

/// The pen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nib {
    /// Full edge length in pixels.
    pub width: f64,
    /// Pen angle, degrees counter-clockwise from horizontal in screen space
    /// (`y` grows downward, so a positive angle tilts the edge up to the
    /// right — the direction a right-handed scribe holds it).
    pub angle_deg: f64,
}

impl Nib {
    /// A nib.
    #[must_use]
    pub const fn new(width: f64, angle_deg: f64) -> Self {
        Nib { width, angle_deg }
    }

    /// Half the nib edge as an offset vector in canvas coordinates.
    ///
    /// `libm::cos`/`libm::sin`, never the std methods (§10.11).
    #[must_use]
    pub fn half(self) -> (f64, f64) {
        let angle = radians(self.angle_deg);
        let half = if self.width.is_finite() {
            self.width * 0.5
        } else {
            0.0
        };
        (libm::cos(angle) * half, -libm::sin(angle) * half)
    }

    /// The unit vector **perpendicular** to the nib edge — the direction a
    /// serif or a foot must run in to have any width at all (rule 1).
    #[must_use]
    pub fn perpendicular(self) -> (f64, f64) {
        let angle = radians(self.angle_deg);
        (libm::sin(angle), libm::cos(angle))
    }

    /// How thick a stroke of unit direction `(dx, dy)` comes out, in pixels.
    ///
    /// `|d × edge|` — zero for a stroke parallel to the nib and `width` for
    /// one perpendicular to it. This is the measurement behind rule 1, and it
    /// is exposed so a plate can *check* a serif direction rather than
    /// eyeball it.
    #[must_use]
    pub fn thickness_along(self, dx: f64, dy: f64) -> f64 {
        let length = (dx * dx + dy * dy).sqrt();
        if length.is_nan() || length <= 0.0 {
            return 0.0;
        }
        let (hx, hy) = self.half();
        // |(d/|d|) × (2h)| = the projected width of the edge across the
        // stroke direction.
        ((dx / length) * (2.0 * hy) - (dy / length) * (2.0 * hx)).abs()
    }

    /// The same pen, wider by `extra` pixels — rule 2's outline nib.
    #[must_use]
    pub fn widened(self, extra: f64) -> Self {
        Nib {
            width: (self.width + extra).max(0.0),
            angle_deg: self.angle_deg,
        }
    }
}

/// Sweep `nib` along every polyline and return the union as one fillable path.
///
/// Each parallelogram is emitted counter-clockwise so that
/// `FillRule::Winding` unions them instead of punching holes where two
/// overlap. Degenerate segments (a repeated point) contribute nothing.
///
/// Returns `None` when nothing was drawn, which is what a caller wants to
/// know: an empty path is not a fill.
#[must_use]
pub fn nib_path(polylines: &[Vec<Point>], nib: Nib) -> Option<Path> {
    if !nib.width.is_finite() || !nib.angle_deg.is_finite() || nib.width <= 0.0 {
        return None;
    }
    let (hx, hy) = nib.half();
    if !hx.is_finite() || !hy.is_finite() {
        return None;
    }
    let mut builder = PathBuilder::new();
    let mut drew = false;
    for line in polylines {
        for pair in line.windows(2) {
            let (p, q) = (pair[0], pair[1]);
            let (dx, dy) = (q.x - p.x, q.y - p.y);
            let length2 = dx * dx + dy * dy;
            if length2.is_nan() || length2 <= 1e-12 {
                continue;
            }
            // Signed area of the parallelogram spanned by (q − p) and (−2h);
            // emit the winding that makes it positive.
            let area = dx * (-2.0 * hy) - dy * (-2.0 * hx);
            let quad = if area >= 0.0 {
                [
                    (p.x + hx, p.y + hy),
                    (q.x + hx, q.y + hy),
                    (q.x - hx, q.y - hy),
                    (p.x - hx, p.y - hy),
                ]
            } else {
                [
                    (p.x - hx, p.y - hy),
                    (q.x - hx, q.y - hy),
                    (q.x + hx, q.y + hy),
                    (p.x + hx, p.y + hy),
                ]
            };
            #[allow(clippy::cast_possible_truncation)]
            {
                builder.move_to(quad[0].0 as f32, quad[0].1 as f32);
                for point in &quad[1..] {
                    builder.line_to(point.0 as f32, point.1 as f32);
                }
            }
            builder.close();
            drew = true;
        }
    }
    if drew {
        builder.finish()
    } else {
        None
    }
}

/// The two paths rule 2 requires, in fill order: `(outline, fill)`.
///
/// Fill the first in the outline colour and the second in the ink colour.
/// `outline_px` is the outline's visible width, so the outline nib is widened
/// by twice it. Never stroke either one.
#[must_use]
pub fn layers(polylines: &[Vec<Point>], nib: Nib, outline_px: f64) -> (Option<Path>, Option<Path>) {
    let outline = if outline_px > 0.0 {
        nib_path(polylines, nib.widened(2.0 * outline_px))
    } else {
        None
    };
    (outline, nib_path(polylines, nib))
}

/// The skeleton itself as an open path.
///
/// The hairline pass that keeps a nib's near-parallel strokes connected at
/// small sizes — the *documented* exception to "never stroke", because it
/// strokes the skeleton and not the track.
#[must_use]
pub fn skeleton_path(polylines: &[Vec<Point>]) -> Option<Path> {
    let mut builder = PathBuilder::new();
    let mut drew = false;
    for line in polylines {
        for (index, point) in line.iter().enumerate() {
            let (x, y) = point.to_f32();
            if index == 0 {
                builder.move_to(x, y);
            } else {
                builder.line_to(x, y);
                drew = true;
            }
        }
    }
    if drew {
        builder.finish()
    } else {
        None
    }
}

/// Set `text` at `origin` with cap height `cap_px`, swept by `nib`.
///
/// The convenience form over [`super::text_polylines`]: same repertoire, same
/// metrics, same transliteration — a different pen.
#[must_use]
pub fn text_nib_path(text: &str, origin: Point, cap_px: f64, nib: Nib) -> Option<Path> {
    nib_path(&super::text_polylines(text, origin, cap_px), nib)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn horizontal(length: f64) -> Vec<Vec<Point>> {
        vec![vec![Point::new(0.0, 0.0), Point::new(length, 0.0)]]
    }

    /// **Rule 1, measured.** A stroke parallel to the nib is a hairline; one
    /// perpendicular to it is the full width. That is why a serif drawn
    /// parallel to the pen is invisible.
    #[test]
    fn a_stroke_parallel_to_the_nib_has_no_width() {
        let nib = Nib::new(10.0, 30.0);
        let (hx, hy) = nib.half();
        // Along the edge itself.
        assert!(
            nib.thickness_along(hx, hy) < 1e-12,
            "parallel thickness {}",
            nib.thickness_along(hx, hy)
        );
        // Across it.
        let (px, py) = nib.perpendicular();
        assert!(
            (nib.thickness_along(px, py) - 10.0).abs() < 1e-12,
            "perpendicular thickness {}",
            nib.thickness_along(px, py)
        );
        // The perpendicular really is perpendicular.
        assert!((px * hx + py * hy).abs() < 1e-12);
        assert!(((px * px + py * py) - 1.0).abs() < 1e-12);
        // A degenerate direction is zero, not a NaN.
        assert_eq!(nib.thickness_along(0.0, 0.0).to_bits(), 0.0_f64.to_bits());
    }

    /// Committed vector: a 30° pen at width 10 over a horizontal stroke.
    #[test]
    fn the_pen_geometry_matches_its_committed_vector() {
        let nib = Nib::new(10.0, 30.0);
        let (hx, hy) = nib.half();
        assert!((hx - 4.330_127_018_922_194).abs() < 1e-12, "hx {hx}");
        assert!((hy + 2.499_999_999_999_999_6).abs() < 1e-12, "hy {hy}");
        // A **horizontal** stroke under a 30° pen comes out at 10 × sin 30° =
        // exactly half the nib, and a **vertical** one at 10 × cos 30° =
        // 8.660… — which is the book hand's whole signature: thick stems,
        // thin cross-strokes, and the ratio fixed by the pen angle alone.
        let thickness = nib.thickness_along(1.0, 0.0);
        assert!((thickness - 5.0).abs() < 1e-9, "thickness {thickness}");
        let thickness = nib.thickness_along(0.0, 1.0);
        assert!(
            (thickness - 8.660_254_037_844_387).abs() < 1e-12,
            "thickness {thickness}"
        );
    }

    #[test]
    fn the_swept_track_is_a_filled_shape_of_the_right_size() {
        let nib = Nib::new(8.0, 0.0);
        let path = nib_path(&horizontal(20.0), nib).expect("a track");
        let bounds = path.bounds();
        // A 0° pen is a horizontal edge, so a horizontal stroke sweeps a
        // 20 + 8 wide, zero-tall parallelogram — exactly the "invisible
        // parallel stroke" of rule 1, in its extreme form.
        assert!((f64::from(bounds.width()) - 28.0).abs() < 1e-4);
        assert!(f64::from(bounds.height()) < 1e-4);

        // A 90° pen is vertical, so the same stroke comes out 8 tall.
        let nib = Nib::new(8.0, 90.0);
        let bounds = nib_path(&horizontal(20.0), nib).expect("a track").bounds();
        assert!((f64::from(bounds.height()) - 8.0).abs() < 1e-4);
        assert!((f64::from(bounds.width()) - 20.0).abs() < 1e-4);
    }

    /// **Rule 2.** The outline layer is the same track under a nib widened by
    /// twice the outline, so it surrounds the fill on every side.
    #[test]
    fn the_two_layers_are_the_same_track_at_two_widths() {
        let nib = Nib::new(6.0, 90.0);
        let (outline, fill) = layers(&horizontal(20.0), nib, 1.5);
        let outline = outline.expect("an outline layer");
        let fill = fill.expect("a fill layer");
        let (outer, inner) = (outline.bounds(), fill.bounds());
        assert!((f64::from(inner.height()) - 6.0).abs() < 1e-4);
        assert!((f64::from(outer.height()) - 9.0).abs() < 1e-4);
        assert!(f64::from(outer.top()) < f64::from(inner.top()));
        assert!(f64::from(outer.bottom()) > f64::from(inner.bottom()));
        // No outline requested, no outline path — a caller that fills `None`
        // draws nothing rather than a second copy of the letter.
        assert!(layers(&horizontal(20.0), nib, 0.0).0.is_none());
        assert_eq!(nib.widened(3.0).width.to_bits(), 9.0_f64.to_bits());
        assert_eq!(nib.widened(-100.0).width.to_bits(), 0.0_f64.to_bits());
    }

    #[test]
    fn setting_text_uses_the_fonts_own_metrics_and_repertoire() {
        let nib = Nib::new(4.0, 40.0);
        let path = text_nib_path("Ampersand & Co.", Point::new(10.0, 40.0), 20.0, nib)
            .expect("a set line");
        let bounds = path.bounds();
        let width = super::super::text_width_px("Ampersand & Co.", 20.0);
        // The track is the skeleton's width plus about a nib on each end.
        assert!(f64::from(bounds.width()) > width - 1.0);
        assert!(f64::from(bounds.width()) < width + 2.0 * nib.width + 1.0);
        // A blank string and a space set nothing.
        assert!(text_nib_path("", Point::new(0.0, 0.0), 20.0, nib).is_none());
        assert!(text_nib_path(" ", Point::new(0.0, 0.0), 20.0, nib).is_none());
    }

    #[test]
    fn degenerate_input_is_none_rather_than_a_panic() {
        let nib = Nib::new(5.0, 15.0);
        assert!(nib_path(&[], nib).is_none());
        assert!(nib_path(&[vec![]], nib).is_none());
        assert!(nib_path(&[vec![Point::new(1.0, 1.0)]], nib).is_none());
        // A zero-length segment sweeps nothing.
        let dot = vec![vec![Point::new(1.0, 1.0), Point::new(1.0, 1.0)]];
        assert!(nib_path(&dot, nib).is_none());
        // A non-finite nib is refused rather than emitting NaN coordinates.
        assert!(nib_path(&horizontal(10.0), Nib::new(f64::NAN, 15.0)).is_none());
        assert!(nib_path(&horizontal(10.0), Nib::new(5.0, f64::NAN)).is_none());
        assert!(skeleton_path(&[]).is_none());
        assert!(skeleton_path(&[vec![Point::new(0.0, 0.0)]]).is_none());
        assert!(skeleton_path(&horizontal(4.0)).is_some());
    }

    /// The whole repertoire sweeps: the nib is a renderer for *this* font, so
    /// a glyph it cannot draw would be a second repertoire (§7.4.1).
    #[test]
    fn every_glyph_in_the_repertoire_sweeps() {
        let nib = Nib::new(3.0, 35.0);
        let mut drawn = 0;
        for code in 0x20..=0xFF_u32 {
            let Some(ch) = char::from_u32(code) else {
                continue;
            };
            if !super::super::has_glyph(ch) {
                continue;
            }
            let text = ch.to_string();
            let swept = text_nib_path(&text, Point::new(0.0, 30.0), 22.0, nib);
            if super::super::glyph(ch).is_blank() {
                assert!(swept.is_none(), "{ch:?} is blank but swept something");
            } else {
                assert!(swept.is_some(), "{ch:?} has strokes but swept nothing");
                drawn += 1;
            }
        }
        assert!(drawn > 180, "only {drawn} glyphs swept");
    }
}
