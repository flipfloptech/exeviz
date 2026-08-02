//! The hand: the stroke font's skeletons driven by a broad nib (§7.4.1,
//! §7.11).
//!
//! > **The lettering** is the part that decides whether the thing works, and
//! > it is one technique: the stroke font swept by a **broad nib** at 34°
//! > instead of stroked by a round one.
//!
//! # What is the foundation's and what is this plate's
//!
//! The *sweep* is the foundation's ([`crate::font::nib`], §7.2.6: "the nib
//! sweep — §7.11 needs a broad-nib variant of the same skeletons"), and so is
//! the closed-contour rule (§11.3.1). What is this plate's is the **book
//! hand**: §7.11's four modifications to the skeletons before the pen ever
//! touches them —
//!
//! | | value | §7.11 |
//! |---|---|---|
//! | condense | [`CONDENSE`] | "condensed to **0.70** and lightly tracked (book hands are narrow)" |
//! | tracking | [`TRACKING`] font units | the same sentence |
//! | facets per turn | [`FACETS`] | "arcs faceted at **7 segments per turn** so bowls break into the angular lozenges of a textura" |
//! | feet and heads | [`Hand::foot`], drawn along [`Nib::perpendicular`] | "**feet and heads** drawn near-perpendicular to the nib (parallel to the pen they are hairlines and invisible — that is the diamond a textura stands on)" |
//!
//! The prototype spelled the foot as a hand-tuned offset in font units,
//! `(+foot, −0.45·foot)` at the baseline and `(−0.95·foot, +0.42·foot)` at the
//! top. Those are *near* perpendicular to a 34° pen and not perpendicular:
//! measured at [`Hand::body`]'s nib, the prototype's baseline foot comes out
//! at **0.918** of the nib width against **1.000** for the perpendicular one,
//! and the head at 0.943 (`the_feet_are_drawn_along_the_nibs_perpendicular`
//! measures both). Since §7.4.1 put [`Nib::perpendicular`] in the foundation
//! precisely so a plate can ask instead of guess, the foot here is the
//! perpendicular itself and the prototype's offsets are kept as a control.
//!
//! # The pen angle and what it buys, as arithmetic
//!
//! §7.11: "Verticals come out at `cos 34° ≈ 0.83` of the nib width,
//! horizontals at `sin 34° ≈ 0.56`, diagonals parallel to the nib as
//! hairlines, and every terminal as a slanted slab — most of the medieval
//! look, free." That is [`Nib::thickness_along`] and nothing else, and
//! `the_pen_angle_is_what_makes_the_stems_thick` asserts all three numbers on
//! the shipped pen rather than quoting them.

use tiny_skia::Path;

use crate::canvas::{radians, Point};
use crate::font::{self, Nib, Stroke};

/// §7.11's horizontal squeeze: "condensed to **0.70**".
pub const CONDENSE: f64 = 0.70;

/// §7.11's "lightly tracked", in font units of extra advance per glyph.
pub const TRACKING: f64 = 0.9;

/// §7.11's "arcs faceted at **7 segments per turn**".
pub const FACETS: u32 = 7;

/// §7.11's pen angle, degrees counter-clockwise from horizontal.
pub const PEN_DEG: f64 = 34.0;

/// The body hand's nib width as a fraction of cap height.
///
/// **Derived, not chosen.** §7.11 fixes the *proportion* — "`x`-height ≈ 3.6
/// nib widths, a light textura" — and the x-height is the font's
/// ([`font::X_HEIGHT`] / [`font::CAP_HEIGHT`]), so the ratio follows:
/// `(14/22) / 3.6 = 0.1768`. The prototype shipped **0.225**, which is an
/// x-height of 2.83 nib widths — a heavier, blacker textura than §7.11 asks
/// for. §7.11 wins; [`Hand::PROTO_NIB_RATIO`] keeps the other value as a
/// control so the difference is re-measured rather than remembered.
pub const NIB_RATIO: f64 = (font::X_HEIGHT / font::CAP_HEIGHT) / X_HEIGHTS_PER_NIB;

/// §7.11's "`x`-height ≈ 3.6 nib widths".
pub const X_HEIGHTS_PER_NIB: f64 = 3.6;

/// Body cap height at the 2048² reference canvas, in pixels.
pub const BODY_CAP_PX: f64 = 21.0;

/// The length of the entry and exit feet, in font units.
pub const FOOT: f64 = 3.0;

/// How the hand is set.
///
/// Every field is a *pen* property; what it writes is
/// [`super::scripture`]'s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hand {
    /// Cap height in pixels.
    pub cap_px: f64,
    /// Horizontal squeeze. `1.0` is the font as drawn.
    pub condense: f64,
    /// Extra advance between glyphs, in font units.
    pub tracking: f64,
    /// Facets in a full turn when an arc is flattened. Low numbers break the
    /// bowls into the angular lozenges of a textura.
    pub facets: u32,
    /// Nib width as a fraction of cap height.
    pub nib_ratio: f64,
    /// Pen angle in degrees.
    pub pen_deg: f64,
    /// Length of the entry/exit feet, in font units. Zero for no feet.
    pub foot: f64,
    /// Draw the feet the prototype's way — a hand-tuned offset in font units
    /// rather than along [`Nib::perpendicular`]. The control behind this
    /// module's own claim; never set by a shipped render.
    pub proto_feet: bool,
}

impl Hand {
    /// The prototype's nib ratio, kept as a control (see [`NIB_RATIO`]).
    pub const PROTO_NIB_RATIO: f64 = 0.225;

    /// The body hand: §7.11's textura at a given cap height.
    #[must_use]
    pub fn body(cap_px: f64) -> Self {
        Hand {
            cap_px,
            condense: CONDENSE,
            tracking: TRACKING,
            facets: FACETS,
            nib_ratio: NIB_RATIO,
            pen_deg: PEN_DEG,
            foot: FOOT,
            proto_feet: false,
        }
    }

    /// Font units per pixel.
    #[must_use]
    pub fn scale(self) -> f64 {
        self.cap_px / font::CAP_HEIGHT
    }

    /// The pen.
    #[must_use]
    pub fn nib(self) -> Nib {
        Nib::new(self.cap_px * self.nib_ratio, self.pen_deg)
    }

    /// The x-height of this hand in nib widths — §7.11's "≈ 3.6".
    #[must_use]
    pub fn x_heights_per_nib(self) -> f64 {
        let nib = self.cap_px * self.nib_ratio;
        if nib <= 0.0 {
            return 0.0;
        }
        (font::X_HEIGHT / font::CAP_HEIGHT) * self.cap_px / nib
    }

    /// Advance of one character in pixels.
    #[must_use]
    pub fn advance(self, ch: char) -> f64 {
        (font::advance(ch) * self.condense + self.tracking) * self.scale()
    }

    /// Advance of a whole run in pixels.
    ///
    /// Folded from `0.0` rather than `Iterator::sum`, whose float identity is
    /// `-0.0` — the reason [`font::text_width`] does the same.
    #[must_use]
    pub fn width_of(self, text: &str) -> f64 {
        text.chars().fold(0.0, |sum, ch| sum + self.advance(ch))
    }

    /// The pen tracks for one character, baseline origin at `origin`.
    ///
    /// A contour that sweeps a **full turn** — every bowl, dot and diaeresis
    /// in the repertoire, 83 of them — comes back with its last point snapped
    /// to its first, bit for bit, exactly as [`font::text_polylines`] does it,
    /// so [`crate::font::nib::skeleton_path`] strokes it closed through
    /// `ring_path` instead of capping the seam twice (§11.3.1). The predicate
    /// is the foundation's [`font::is_full_turn`], not a second copy of it.
    #[must_use]
    pub fn glyph_polylines(self, ch: char, origin: Point) -> Vec<Vec<Point>> {
        let scale = self.scale();
        let glyph = font::glyph(ch);
        let place =
            |x: f64, y: f64| Point::new(origin.x + x * self.condense * scale, origin.y - y * scale);
        let mut out: Vec<Vec<Point>> = Vec::new();
        for stroke in glyph.strokes() {
            let (points, ring) = self.flatten(stroke);
            if points.len() < 2 {
                continue;
            }
            let mut line: Vec<Point> = points.iter().map(|(x, y)| place(*x, *y)).collect();
            if ring {
                // Snapped in *canvas* space, which is where `is_ring` asks the
                // question: `place` is affine, so the two ends are equal to
                // the bit only if they were equal before it.
                let first = line[0];
                if let Some(last) = line.last_mut() {
                    *last = first;
                }
            } else if self.foot > 0.0 {
                self.add_feet(&points, &mut line, &place);
            }
            out.push(line);
        }
        out
    }

    /// One stroke in font units, and whether it closes on itself.
    fn flatten(self, stroke: Stroke) -> (Vec<(f64, f64)>, bool) {
        match stroke {
            Stroke::Polyline(points) => (
                points
                    .iter()
                    .map(|(x, y)| (f64::from(*x), f64::from(*y)))
                    .collect(),
                false,
            ),
            Stroke::Arc {
                cx,
                cy,
                rx,
                ry,
                start_deg,
                end_deg,
            } => {
                let (cx, cy) = (f64::from(cx), f64::from(cy));
                let (rx, ry) = (f64::from(rx), f64::from(ry));
                let start = radians(f64::from(start_deg));
                let end = radians(f64::from(end_deg));
                // §7.11's facet count is per *full turn*, so a quarter arc
                // gets a quarter of them — the rule that keeps a small bowl
                // and a great initial's bowl equally angular.
                let sweep = (end - start).abs();
                let facets = f64::from(self.facets.max(3));
                let steps = ((sweep / core::f64::consts::TAU) * facets).ceil().max(2.0);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let steps = steps as u32;
                let points = (0..=steps)
                    .map(|step| {
                        let t = f64::from(step) / f64::from(steps);
                        let angle = start + (end - start) * t;
                        (cx + rx * libm::cos(angle), cy + ry * libm::sin(angle))
                    })
                    .collect();
                (points, font::is_full_turn(start_deg, end_deg))
            }
        }
    }

    /// Diamond feet at the baseline ends of near-vertical stems, and diamond
    /// heads at their tops.
    ///
    /// **The direction is the nib's own perpendicular** (§7.4.1 rule 1, §7.11):
    /// a flick drawn *along* the pen leaves no width at all, so the foot
    /// leaves the stem down-and-right and the head enters up-and-left, both
    /// exactly across the edge, and both come out as the solid lozenge a
    /// textura stands on.
    fn add_feet(
        self,
        points: &[(f64, f64)],
        line: &mut Vec<Point>,
        place: &impl Fn(f64, f64) -> Point,
    ) {
        let steep = |a: (f64, f64), b: (f64, f64)| {
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            dy.abs() > 3.0 && dx.abs() < dy.abs() * 0.36
        };
        let at_baseline = |y: f64| y.abs() < 1.6;
        let at_top = |y: f64| {
            (y - font::X_HEIGHT).abs() < 1.6
                || (y - font::CAP_HEIGHT).abs() < 1.6
                || (y - font::ASCENDER).abs() < 2.5
        };
        let foot_px = self.foot * self.scale();
        let (px, py) = self.nib().perpendicular();

        let last = points[points.len() - 1];
        let previous = points[points.len() - 2];
        if steep(previous, last) {
            let at = place(last.0, last.1);
            if at_baseline(last.1) {
                line.push(self.foot_point(at, (px, py), foot_px, true));
            } else if at_top(last.1) {
                line.push(self.foot_point(at, (px, py), foot_px, false));
            }
        }
        let first = points[0];
        let second = points[1];
        if steep(first, second) {
            let at = place(first.0, first.1);
            if at_baseline(first.1) {
                line.insert(0, self.foot_point(at, (px, py), foot_px, true));
            } else if at_top(first.1) {
                line.insert(0, self.foot_point(at, (px, py), foot_px, false));
            }
        }
    }

    /// Where one foot or head lands, under the shipped rule or the
    /// prototype's.
    fn foot_point(
        self,
        at: Point,
        perpendicular: (f64, f64),
        foot_px: f64,
        baseline: bool,
    ) -> Point {
        if self.proto_feet {
            // The prototype's hand-tuned offsets, in font units.
            let scale = self.scale();
            let (dx, dy) = if baseline {
                (self.foot, -self.foot * 0.45)
            } else {
                (-self.foot * 0.95, self.foot * 0.42)
            };
            return Point::new(at.x + dx * self.condense * scale, at.y - dy * scale);
        }
        let sign = if baseline { 1.0 } else { -1.0 };
        Point::new(
            at.x + perpendicular.0 * foot_px * sign,
            at.y + perpendicular.1 * foot_px * sign,
        )
    }

    /// The pen tracks for a run of text laid left to right from `origin`.
    #[must_use]
    pub fn polylines(self, text: &str, origin: Point) -> Vec<Vec<Point>> {
        let mut out = Vec::new();
        let mut pen = origin;
        for ch in text.chars() {
            out.extend(self.glyph_polylines(ch, pen));
            pen = Point::new(pen.x + self.advance(ch), pen.y);
        }
        out
    }
}

/// The nib track for a set of polylines — the foundation's sweep.
#[must_use]
pub fn nib_path(polylines: &[Vec<Point>], nib: Nib) -> Option<Path> {
    font::nib::nib_path(polylines, nib)
}

/// The skeleton as a stroked path, closed contours closed (§11.3.1).
///
/// The *documented* exception to "never stroke a nib track" (§7.4.1 rule 2):
/// this strokes the skeleton, not the track, and it is what keeps a stroke
/// running parallel to the pen — a hairline, by construction — from vanishing
/// at body size.
#[must_use]
pub fn skeleton_path(polylines: &[Vec<Point>]) -> Option<Path> {
    font::nib::skeleton_path(polylines)
}
