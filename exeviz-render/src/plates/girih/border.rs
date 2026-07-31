//! The running border: four straight interlace runs and a woven octagram
//! medallion at each corner (design §7.14).
//!
//! Each run is two zig-zag strands that cross on the band's centreline. The
//! runs start and end *on* a crossing, flush with the corner medallion's
//! square, which is how a real border turns a corner: the running motif stops
//! and a knot takes over. Both the runs and the medallions carry an **even**
//! number of crossings, so the alternation closes on itself, and the repeat is
//! pinned to the band's own width so the border motif is always finer than the
//! field's.
//!
//! (A single mitred interlace loop around the panel is geometrically defensible
//! and visually a mess; that is why this is four runs and four knots.)
//!
//! # The inscription band
//!
//! `FurnitureMode::Integral` (§7.4.5): "girih carries an inscription band in
//! the border". With furniture on, the **bottom run** is omitted here and the
//! caller sets the caption in the strip it leaves — the two corner medallions
//! still turn the corners, so the border reads as a band that changes register
//! rather than as a band with a piece missing.

use tiny_skia::{LineCap, LineJoin, Stroke};

use crate::canvas::{polygon_path, polyline_path, ring_path, Canvas, Point};

use super::scheme::Ink;

/// Index of the bottom run in [`draw`]'s side table — the one the inscription
/// replaces.
pub(super) const BOTTOM_RUN: usize = 2;

/// Fewest repeats a run may have; below this the motif is a knot, not a run.
const MIN_PERIODS: u32 = 2;

/// Distance from an octagram crossing to the nearer corner of **its own
/// square**, as a fraction of the circumradius.
///
/// Two squares of circumradius `R` at 45°: a side of one meets a side of the
/// other at `0.293 R` from the corner in each axis, so `√2 − 1` of `R` along
/// the strand.
const MEDALLION_CORNER_SPAN: f64 = core::f64::consts::SQRT_2 - 1.0;

/// Distance between the **two crossings on one side** of the octagram, as a
/// fraction of the circumradius: `2 − √2`.
const MEDALLION_CROSSING_SPAN: f64 = 2.0 - core::f64::consts::SQRT_2;

/// The angle at which the two squares cross — 45°, by construction.
const MEDALLION_CROSSING_ANGLE: f64 = core::f64::consts::FRAC_PI_4;

/// How far past its outline an over-pass's fill runs, in outline widths.
///
/// The outline is drawn first and wider; without the overshoot its butt end
/// leaves a tick across the band it is meant to pass over.
const LAP_EDGES: f64 = 1.8;

/// Most repeats a run may have.
///
/// A bound rather than a taste: the strand arrays are sized from it, and the
/// repeat is derived from an import count, so a hostile sidecar must not be
/// able to ask for four billion vertices (§9.6 reserves panics for our own
/// bugs, and an allocation failure is not one). At the band widths §7.14 uses
/// this is far past the point where the motif stops being legible anyway.
const MAX_PERIODS: u32 = 64;

fn band_stroke(width: f64) -> Stroke {
    Stroke {
        width: if width.is_finite() && width > 0.0 {
            #[allow(clippy::cast_possible_truncation)]
            let width = width as f32;
            width
        } else {
            0.0
        },
        line_cap: LineCap::Butt,
        line_join: LineJoin::Miter,
        miter_limit: 24.0,
        ..Stroke::default()
    }
}

fn unit(from: Point, to: Point) -> (f64, f64) {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let len = (dx * dx + dy * dy).sqrt().max(1e-9);
    (dx / len, dy / len)
}

fn intersect(a0: Point, a1: Point, b0: Point, b1: Point) -> Option<(Point, f64)> {
    let r = (a1.x - a0.x, a1.y - a0.y);
    let s = (b1.x - b0.x, b1.y - b0.y);
    let den = r.0 * s.1 - r.1 * s.0;
    if den.abs() < 1e-9 {
        return None;
    }
    let w = (b0.x - a0.x, b0.y - a0.y);
    let t = (w.0 * s.1 - w.1 * s.0) / den;
    let u = (w.0 * r.1 - w.1 * r.0) / den;
    if !(0.0..=1.0).contains(&t) || !(0.0..=1.0).contains(&u) {
        return None;
    }
    Some((Point::new(a0.x + r.0 * t, a0.y + r.1 * t), t))
}

/// One crossing of the octagram: which side of square A it sits on, how far
/// along that side, where it is, and the two strand directions through it.
type MedallionCrossing = (usize, f64, Point, (f64, f64), (f64, f64));

/// One run of the border, in its own frame: where it starts, the direction of
/// travel, and the direction away from the panel.
type Side = (Point, (f64, f64), (f64, f64));

/// The two strokes and the two overshoots every border mark is drawn with.
#[derive(Clone)]
struct Pen {
    outline: Stroke,
    fill: Stroke,
    lap: f64,
    reach: f64,
}

fn stroke_strand(canvas: &mut Canvas, pen: &Pen, points: &[Point], ink: &Ink) {
    if let Some(path) = polyline_path(points) {
        canvas.stroke_path_with_stroke(&path, ink.band_edge, &pen.outline);
    }
}

fn fill_strand(canvas: &mut Canvas, pen: &Pen, points: &[Point], ink: &Ink) {
    if let Some(path) = polyline_path(points) {
        canvas.stroke_path_with_stroke(&path, ink.border_band, &pen.fill);
    }
}

/// The same, for a strand that closes on itself — the octagram's squares.
///
/// Through the foundation's [`ring_path`], which mitres the join where the ring
/// meets its own start and carries the debug assertion that the caller really
/// handed over a closed ring.
fn stroke_ring(canvas: &mut Canvas, pen: &Pen, ring: &[Point], ink: &Ink) {
    if let Some(path) = ring_path(ring) {
        canvas.stroke_path_with_stroke(&path, ink.band_edge, &pen.outline);
    }
}

/// See [`stroke_ring`].
fn fill_ring(canvas: &mut Canvas, pen: &Pen, ring: &[Point], ink: &Ink) {
    if let Some(path) = ring_path(ring) {
        canvas.stroke_path_with_stroke(&path, ink.border_band, &pen.fill);
    }
}

/// Redraw one strand across a crossing, so that it passes over the other.
///
/// The fill runs a hair further than its outline (`lap`), so the outline's butt
/// end cannot leave a tick across the band.
fn over_pass(canvas: &mut Canvas, pen: &Pen, at: Point, dir: (f64, f64), ink: &Ink) {
    let a = Point::new(at.x - dir.0 * pen.reach, at.y - dir.1 * pen.reach);
    let b = Point::new(at.x + dir.0 * pen.reach, at.y + dir.1 * pen.reach);
    let far = pen.reach + pen.lap;
    let c = Point::new(at.x - dir.0 * far, at.y - dir.1 * far);
    let d = Point::new(at.x + dir.0 * far, at.y + dir.1 * far);
    if let Some(path) = polyline_path(&[a, b]) {
        canvas.stroke_path_with_stroke(&path, ink.band_edge, &pen.outline);
    }
    if let Some(path) = polyline_path(&[c, d]) {
        canvas.stroke_path_with_stroke(&path, ink.border_band, &pen.fill);
    }
}

/// The pen the octagram is drawn with, derived from **its own geometry**
/// rather than from the straight runs'.
///
/// This is the repair for the defect review found at `547d195`: the runs' pen
/// is sized for crossings ~130 px apart at 2048², and the octagram's are 14 px
/// apart, so every over-pass overshot the corner it was heading for by ~29% and
/// — painting its dark outline before its fill — *erased* the neighbouring
/// strand's corner. Four corners of every panel came out as a pinwheel of eight
/// severed bars instead of two interlaced squares. At 512², the golden size, the
/// whole medallion is ~30 px across and reads as a blob, which is why no golden
/// and no gate row noticed: **the fast set cannot see a defect finer than a few
/// pixels at 512², and that is a property of the set, not of this plate.**
///
/// Two numbers fix it, and both are the octagram's, not taste:
///
/// * an over-pass reaches **half way to the next crossing along its own
///   strand** ([`MEDALLION_CROSSING_SPAN`]`/2 · R` = 0.293 R), so two
///   neighbouring over-passes meet exactly and neither reaches the corner at
///   [`MEDALLION_CORNER_SPAN`]` · R` = 0.414 R;
/// * the strap is narrowed, if it must be, until an over-pass of that length
///   **covers the strand it crosses** — the two squares meet at 45°, so a band
///   of total width `w` needs `w / (2·sin 45°)` of reach on either side. Solving
///   for `w` gives the cap below, and coverage then holds by construction
///   rather than by luck.
///
/// The lap is cut to the slack between the two spans, so even the fill's
/// overshoot stops short of the corner.
///
/// **The narrowing applies to the whole knot, squares included.** Review found
/// the first version of this repair narrowing only the over-passes: inside the
/// ~15% of the band/edge/radius rectangle where the cap binds, the squares were
/// still stroked at the full width and an over-pass sized for the narrow one no
/// longer covered them — seven components instead of one, which is the same
/// defect one step further in. No corpus or dogfood subject reaches that region
/// (`/bin/ls` at 2048² is the closest, with 0.39 px of headroom against the cap),
/// which is exactly why it is worth closing rather than leaving to the next
/// subject.
fn medallion_pen(band: f64, edge: f64, radius: f64) -> Option<Pen> {
    let reach = 0.5 * MEDALLION_CROSSING_SPAN * radius;
    let sin_cross = libm::sin(MEDALLION_CROSSING_ANGLE);
    // Widest strap this reach can carry across its own crossing.
    let cover_limit = 2.0 * reach * sin_cross - 2.0 * edge;
    if !cover_limit.is_finite() || cover_limit <= edge {
        // No room for a woven knot at this band width: the caller draws the two
        // squares plain rather than shredding them, which is what the defect
        // above looked like.
        return None;
    }
    let band = band.min(cover_limit);
    let slack = (MEDALLION_CORNER_SPAN - 0.5 * MEDALLION_CROSSING_SPAN) * radius;
    Some(Pen {
        outline: band_stroke(band + 2.0 * edge),
        fill: band_stroke(band),
        lap: (edge * LAP_EDGES).min(slack * 0.5),
        reach,
    })
}

/// A woven octagram: two squares at 45° to each other, interlaced. Eight
/// crossings, so the alternation closes.
///
/// Everything here is drawn with [`medallion_pen`]'s pen — squares and
/// over-passes alike — because the knot's crossings are an order of magnitude
/// closer together than the runs', and a strap the over-passes cannot cover is
/// a strap the knot may not be drawn at. Only when there is no room to weave at
/// all does the border's own width get used, for two plain squares.
fn medallion(
    canvas: &mut Canvas,
    band: f64,
    edge: f64,
    centre: Point,
    radius: f64,
    ink: &Ink,
    phase: bool,
) {
    let (square_a, square_b) = octagram(centre, radius);

    // **One pen for the whole knot.** The squares are stroked at whatever width
    // the over-passes can cover, because a strap they cannot cover is a strap
    // this knot may not be drawn at — that mismatch is the defect, not the
    // narrowing. Only where there is no room to weave at all does the border's
    // own width get used, for two plain squares.
    let knot = medallion_pen(band, edge, radius);
    let squares = knot.clone().unwrap_or_else(|| Pen {
        outline: band_stroke(band + 2.0 * edge),
        fill: band_stroke(band),
        lap: 0.0,
        reach: 0.0,
    });
    stroke_ring(canvas, &squares, &square_a, ink);
    stroke_ring(canvas, &squares, &square_b, ink);
    fill_ring(canvas, &squares, &square_a, ink);
    fill_ring(canvas, &squares, &square_b, ink);

    let Some(knot) = knot else {
        // No room to weave: two plain overlapping squares, which is a knot a
        // reader can still read. The defect this replaces was the opposite —
        // over-passes drawn anyway, at a length the knot has no room for.
        return;
    };
    weave(
        canvas,
        &knot,
        &octagram_crossings(&square_a, &square_b),
        ink,
        phase,
    );
}

/// The two squares of the octagram, each as a closed ring of five points.
fn octagram(centre: Point, radius: f64) -> (Vec<Point>, Vec<Point>) {
    let corners = |offset: f64| -> Vec<Point> {
        let mut out: Vec<Point> = (0..4)
            .map(|k| {
                let angle = core::f64::consts::TAU * (f64::from(k) / 4.0) + offset;
                Point::new(
                    centre.x + radius * libm::cos(angle),
                    centre.y + radius * libm::sin(angle),
                )
            })
            .collect();
        out.push(out[0]);
        out
    };
    (corners(0.0), corners(core::f64::consts::TAU / 8.0))
}

/// The eight crossings, ordered along square A — an even number, so the
/// alternation closes on itself.
fn octagram_crossings(square_a: &[Point], square_b: &[Point]) -> Vec<MedallionCrossing> {
    let mut crossings: Vec<MedallionCrossing> = Vec::new();
    for i in 0..4 {
        for j in 0..4 {
            if let Some((point, t)) =
                intersect(square_a[i], square_a[i + 1], square_b[j], square_b[j + 1])
            {
                crossings.push((
                    i,
                    t,
                    point,
                    unit(square_a[i], square_a[i + 1]),
                    unit(square_b[j], square_b[j + 1]),
                ));
            }
        }
    }
    crossings.sort_by(|x, y| {
        x.0.cmp(&y.0)
            .then(x.1.partial_cmp(&y.1).unwrap_or(core::cmp::Ordering::Equal))
    });
    crossings
}

/// Redraw alternate strands over their crossings.
fn weave(canvas: &mut Canvas, knot: &Pen, crossings: &[MedallionCrossing], ink: &Ink, phase: bool) {
    for (index, (_, _, point, dir_a, dir_b)) in crossings.iter().enumerate() {
        let a_over = (index % 2 == 0) != phase;
        over_pass(
            canvas,
            knot,
            *point,
            if a_over { *dir_a } else { *dir_b },
            ink,
        );
    }
}

/// The medallion's circumradius: what the band has left after its own strap and
/// outline. Shared with `super::knot_geometry`, so the plate has one answer.
pub(super) fn medallion_radius(width: f64, band: f64, edge: f64) -> f64 {
    width / 2.0 - band / 2.0 - edge * 1.5
}

/// An eight-pointed gilded pip.
fn pip(canvas: &mut Canvas, at: Point, radius: f64, ink: &Ink) {
    let mut poly = Vec::with_capacity(8);
    for k in 0..8 {
        let angle = core::f64::consts::TAU * f64::from(k) / 8.0;
        let rad = if k % 2 == 0 { radius } else { radius * 0.40 };
        poly.push(Point::new(
            at.x + rad * libm::cos(angle),
            at.y + rad * libm::sin(angle),
        ));
    }
    if let Some(path) = polygon_path(&poly) {
        canvas.fill_path(&path, ink.gold);
    }
}

/// Everything one border draw needs that is not a colour.
#[derive(Debug, Clone, Copy)]
pub(super) struct Geometry {
    /// Canvas edge, in pixels.
    pub size: f64,
    /// Distance from the canvas edge to the outside of the band.
    pub outer: f64,
    /// Band width.
    pub width: f64,
    /// Repeats along one run — pinned to the band's own width by the caller.
    pub periods: u32,
    /// Strap width inside the band.
    pub band: f64,
    /// Outline width.
    pub edge: f64,
    /// The corner knot's circumradius — computed once, by
    /// `super::PanelGeometry`, so the plate has one answer to it.
    pub knot_radius: f64,
    /// Weave phase: `true` swaps which strand passes over.
    pub phase: bool,
    /// The run to omit, for the inscription band (§7.4.5).
    pub omit_run: Option<usize>,
}

/// Draw the border into the annulus between `outer` and `outer + width`.
pub(super) fn draw(canvas: &mut Canvas, geometry: Geometry, ink: &Ink) {
    let Geometry {
        size,
        outer,
        width,
        periods,
        band,
        edge,
        knot_radius,
        phase,
        omit_run,
    } = geometry;

    let mid = outer + width / 2.0;
    let amplitude = (width / 2.0 - band / 2.0 - edge * 1.8).max(width * 0.10);
    let pen = Pen {
        outline: band_stroke(band + 2.0 * edge),
        fill: band_stroke(band),
        lap: edge * LAP_EDGES,
        reach: band * 1.5 + edge * 2.0,
    };

    let lo = outer + width;
    let hi = size - outer - width;
    let run_length = hi - lo;
    if run_length <= width {
        return;
    }
    let periods = periods.clamp(MIN_PERIODS, MAX_PERIODS);
    let step = run_length / f64::from(periods);

    // The four straight runs. Each is described in its own frame: `along` is
    // the direction of travel and `out` points away from the panel.
    let sides: [Side; 4] = [
        (Point::new(lo, mid), (1.0, 0.0), (0.0, -1.0)),
        (Point::new(size - mid, lo), (0.0, 1.0), (1.0, 0.0)),
        (Point::new(hi, size - mid), (-1.0, 0.0), (0.0, 1.0)),
        (Point::new(mid, hi), (0.0, -1.0), (-1.0, 0.0)),
    ];

    for (index, (start, along, out)) in sides.into_iter().enumerate() {
        if omit_run == Some(index) {
            continue;
        }
        let mut strand_a = Vec::with_capacity(periods as usize * 2 + 1);
        let mut strand_b = Vec::with_capacity(periods as usize * 2 + 1);
        for n in 0..=(periods * 2) {
            let s = step * f64::from(n) / 2.0;
            let swing = if n % 2 == 0 {
                0.0
            } else if n % 4 == 1 {
                amplitude
            } else {
                -amplitude
            };
            let base = Point::new(start.x + along.0 * s, start.y + along.1 * s);
            strand_a.push(Point::new(base.x + out.0 * swing, base.y + out.1 * swing));
            strand_b.push(Point::new(base.x - out.0 * swing, base.y - out.1 * swing));
        }
        stroke_strand(canvas, &pen, &strand_a, ink);
        stroke_strand(canvas, &pen, &strand_b, ink);
        fill_strand(canvas, &pen, &strand_a, ink);
        fill_strand(canvas, &pen, &strand_b, ink);

        // Crossings sit where the two strands are both on the centreline.
        for n in 0..=periods {
            let slot = n as usize * 2;
            let at = Point::new(
                start.x + along.0 * step * f64::from(n),
                start.y + along.1 * step * f64::from(n),
            );
            let a_over = (n % 2 == 0) != phase;
            let strand = if a_over { &strand_a } else { &strand_b };
            let from = strand[slot.saturating_sub(1).min(strand.len() - 1)];
            let to = strand[(slot + 1).min(strand.len() - 1)];
            if from.distance(to) < 1e-9 {
                continue;
            }
            over_pass(canvas, &pen, at, unit(from, to), ink);
        }

        // A gilded pip in each eye of the interlace.
        for n in 0..periods {
            let at = Point::new(
                start.x + along.0 * step * (f64::from(n) + 0.5),
                start.y + along.1 * step * (f64::from(n) + 0.5),
            );
            pip(canvas, at, amplitude * 0.40, ink);
        }
    }

    // Corner medallions: the knot that turns the corner.
    //
    // `knot_radius` is derived from the three fields above it, and a derived
    // field sitting beside its own inputs is a field that can drift — so the
    // caller's arithmetic is checked against this module's once per render.
    // Bit comparison, which is the house idiom for an exact float check
    // (`clippy::float_cmp` is denied workspace-wide, and rightly): the two
    // sides are the *same expression*, so anything but equality is drift.
    debug_assert_eq!(
        knot_radius.to_bits(),
        medallion_radius(width, band, edge).to_bits(),
        "Geometry::knot_radius is {knot_radius}, but the width, band and edge beside it give {}",
        medallion_radius(width, band, edge)
    );
    let radius = knot_radius;
    for (cx, cy) in [
        (mid, mid),
        (size - mid, mid),
        (size - mid, size - mid),
        (mid, size - mid),
    ] {
        medallion(canvas, band, edge, Point::new(cx, cy), radius, ink, phase);
        pip(canvas, Point::new(cx, cy), amplitude * 0.55, ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plates::girih::scheme::{Ink, SCHEMES};

    fn geometry(omit_run: Option<usize>) -> Geometry {
        Geometry {
            size: 512.0,
            outer: 16.0,
            width: 30.0,
            periods: 12,
            band: 5.0,
            edge: 1.2,
            knot_radius: medallion_radius(30.0, 5.0, 1.2),
            phase: false,
            omit_run,
        }
    }

    fn drawn(geometry: Geometry) -> Canvas {
        let mut canvas = Canvas::new(512).expect("a canvas");
        canvas.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 255));
        draw(&mut canvas, geometry, &Ink::resolve(&SCHEMES[0]));
        canvas
    }

    /// How much ink a horizontal strip of the canvas carries.
    fn marked_in_rows(canvas: &Canvas, rows: core::ops::Range<u32>) -> usize {
        let width = canvas.size() as usize;
        canvas
            .pixmap()
            .pixels()
            .iter()
            .enumerate()
            .filter(|(index, pixel)| {
                let y = (index / width) as u32;
                rows.contains(&y) && (pixel.red(), pixel.green(), pixel.blue()) != (0, 0, 0)
            })
            .count()
    }

    #[test]
    fn the_border_draws_on_all_four_sides() {
        let canvas = drawn(geometry(None));
        assert!(marked_in_rows(&canvas, 16..46) > 500, "no top run");
        assert!(marked_in_rows(&canvas, 466..496) > 500, "no bottom run");
    }

    #[test]
    fn omitting_a_run_clears_the_strip_the_inscription_uses() {
        // §7.4.5's inscription band: the bottom run is omitted and the corner
        // medallions stay, so the strip is empty *between* the corners.
        let full = drawn(geometry(None));
        let omitted = drawn(geometry(Some(BOTTOM_RUN)));
        let middle = 466..496;
        assert!(
            marked_in_rows(&omitted, middle.clone()) < marked_in_rows(&full, middle),
            "omitting the bottom run did not remove any ink"
        );
        // The other three runs are untouched.
        assert!(marked_in_rows(&omitted, 16..46) > 500, "the top run moved");
    }

    /// The proportions the shipped plate draws a corner knot at, taken from
    /// `/bin/ls` at 2048²: band 12.15 px, edge 3.65 px, circumradius 47.85 px.
    ///
    /// Quoted rather than derived so the test is a statement about a *real*
    /// panel; `the_medallion_proportions_are_the_ones_the_plate_draws` holds
    /// them against the plate's own arithmetic.
    const KNOT: (f64, f64, f64) = (12.15, 3.65, 47.85);

    /// Connected components of strand-coloured pixels, 4-connected.
    ///
    /// A woven octagram is **one** component: the two squares overlap at every
    /// crossing, so their strands are one piece of ink. A shredded one — an
    /// over-pass that erases the corner it overshoots — is eight.
    fn strand_components(canvas: &Canvas) -> usize {
        let size = canvas.size() as usize;
        let pixels = canvas.pixmap().pixels();
        let strand: Vec<bool> = pixels
            .iter()
            .map(|pixel| {
                let colour = pixel.demultiply();
                colour.red() > 150 && colour.green() > 150 && colour.blue() > 150
            })
            .collect();
        let mut seen = vec![false; strand.len()];
        let mut components = 0;
        for start in 0..strand.len() {
            if !strand[start] || seen[start] {
                continue;
            }
            components += 1;
            let mut stack = vec![start];
            seen[start] = true;
            while let Some(index) = stack.pop() {
                let (x, y) = (index % size, index / size);
                let push = |nx: usize, ny: usize, stack: &mut Vec<usize>, seen: &mut Vec<bool>| {
                    let next = ny * size + nx;
                    if strand[next] && !seen[next] {
                        seen[next] = true;
                        stack.push(next);
                    }
                };
                if x > 0 {
                    push(x - 1, y, &mut stack, &mut seen);
                }
                if x + 1 < size {
                    push(x + 1, y, &mut stack, &mut seen);
                }
                if y > 0 {
                    push(x, y - 1, &mut stack, &mut seen);
                }
                if y + 1 < size {
                    push(x, y + 1, &mut stack, &mut seen);
                }
            }
        }
        components
    }

    /// Maximal runs of non-strand pixels along a ring's own centreline.
    ///
    /// A correctly woven octagram gives **exactly 8** per square, and the count
    /// is a property of the weave rather than of the proportions: each square
    /// passes *under* at four of the eight crossings, and each of those shows
    /// the over-strand's two outline edges crossing it. Anything that severs a
    /// corner adds a run; anything that stops a strand going under removes one.
    fn dark_runs(canvas: &Canvas, ring: &[Point], samples: usize) -> usize {
        let size = canvas.size() as usize;
        let pixels = canvas.pixmap().pixels();
        let perimeter: f64 = ring.windows(2).map(|pair| pair[0].distance(pair[1])).sum();
        let mut runs = 0;
        let mut previous_dark = false;
        let mut first_dark = false;
        for step in 0..samples {
            #[allow(clippy::cast_precision_loss)]
            let target = perimeter * step as f64 / samples as f64;
            let mut walked = 0.0;
            let mut point = ring[0];
            for pair in ring.windows(2) {
                let span = pair[0].distance(pair[1]);
                if walked + span >= target {
                    let t = if span > 0.0 {
                        (target - walked) / span
                    } else {
                        0.0
                    };
                    point = Point::new(
                        pair[0].x + (pair[1].x - pair[0].x) * t,
                        pair[0].y + (pair[1].y - pair[0].y) * t,
                    );
                    break;
                }
                walked += span;
            }
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let (x, y) = (
                point.x.round().clamp(0.0, (size - 1) as f64) as usize,
                point.y.round().clamp(0.0, (size - 1) as f64) as usize,
            );
            let colour = pixels[y * size + x].demultiply();
            let dark = !(colour.red() > 150 && colour.green() > 150 && colour.blue() > 150);
            if step == 0 {
                first_dark = dark;
            }
            if dark && !previous_dark {
                runs += 1;
            }
            previous_dark = dark;
        }
        if first_dark && previous_dark {
            runs -= 1; // one run wrapped the ring's start
        }
        runs
    }

    /// Both squares' dark-run counts, for one drawn knot.
    fn weave_counts(canvas: &Canvas, centre: Point, radius: f64) -> (usize, usize) {
        let (square_a, square_b) = octagram(centre, radius);
        (
            dark_runs(canvas, &square_a, 1_500),
            dark_runs(canvas, &square_b, 1_500),
        )
    }

    /// Draw a knot the way the defect did: `pen` for everything.
    fn draw_with_one_pen(canvas: &mut Canvas, pen: &Pen, centre: Point, radius: f64, ink: &Ink) {
        let (square_a, square_b) = octagram(centre, radius);
        stroke_ring(canvas, pen, &square_a, ink);
        stroke_ring(canvas, pen, &square_b, ink);
        fill_ring(canvas, pen, &square_a, ink);
        fill_ring(canvas, pen, &square_b, ink);
        weave(
            canvas,
            pen,
            &octagram_crossings(&square_a, &square_b),
            ink,
            false,
        );
    }

    fn knot_canvas() -> (Canvas, Ink) {
        let mut canvas = Canvas::new(160).expect("a canvas");
        let ink = Ink::resolve(&SCHEMES[0]);
        canvas.fill(ink.border_ground);
        (canvas, ink)
    }

    /// **The corner medallion is a woven octagram, not a pinwheel of severed
    /// bars** (review round 1, Issue 1) **at every proportion the plate can
    /// reach** (round 2, nit 1).
    ///
    /// Two measurements, because they see different failures, and each is
    /// stated with the mutation it catches:
    ///
    /// * **dark runs along each square's centreline == 8.** Four under-crossings
    ///   × the over-strand's two outline edges. Proportion-independent, and it
    ///   is what catches a *severed corner*: the runs' pen — the original defect
    ///   — gives 9 and 7.
    /// * **connected components of strand ink == 1** at proportions where the
    ///   two squares' bands overlap. It is what catches the *narrowing* defect,
    ///   where the over-passes were cut back for coverage and the squares were
    ///   not: 7 components against 1. (At thin bands a correct knot is
    ///   legitimately 8 pieces — one arc per under-crossing per square — so this
    ///   one is asserted only where a whole knot is one piece, and the sweep
    ///   below uses the dark runs instead.)
    #[test]
    fn the_corner_medallion_is_one_woven_knot_and_not_eight_bars() {
        let (band, edge, radius) = KNOT;
        let centre = Point::new(80.0, 80.0);

        let (mut canvas, ink) = knot_canvas();
        medallion(&mut canvas, band, edge, centre, radius, &ink, false);
        assert_eq!(
            strand_components(&canvas),
            1,
            "the knot's ink is in pieces — an over-pass is erasing a corner"
        );
        assert_eq!(weave_counts(&canvas, centre, radius), (8, 8));

        // The original defect: the straight runs' pen weaving the knot.
        let (mut severed, ink) = knot_canvas();
        draw_with_one_pen(
            &mut severed,
            &Pen {
                outline: band_stroke(band + 2.0 * edge),
                fill: band_stroke(band),
                lap: edge * LAP_EDGES,
                reach: band * 1.5 + edge * 2.0,
            },
            centre,
            radius,
            &ink,
        );
        assert!(
            strand_components(&severed) > 1 && weave_counts(&severed, centre, radius) != (8, 8),
            "the severed-corner mutation did not break the knot, so the assertions above prove \
             nothing"
        );

        // Inside the narrowing region — where the coverage cap cuts the strap
        // back — the knot still weaves four-over-four.
        let (fat, fat_edge, fat_radius) = (14.0, 4.2, 42.0);
        let capped = medallion_pen(fat, fat_edge, fat_radius).expect("still a knot");
        assert!(
            f64::from(capped.fill.width) < fat,
            "this parameter point is not inside the narrowing region"
        );
        let (mut narrowed, ink) = knot_canvas();
        medallion(&mut narrowed, fat, fat_edge, centre, fat_radius, &ink, true);
        assert_eq!(weave_counts(&narrowed, centre, fat_radius), (8, 8));
        assert_eq!(strand_components(&narrowed), 1);
    }

    /// The pre-fix wiring, kept as a **mutation control**: squares at the
    /// requested band, over-passes at the knot's narrowed one.
    ///
    /// It lives in the suite rather than in a scratch file because every
    /// assertion below is quoted against it (§11.8.1 rule 1), and a mutation
    /// nobody can re-run is a claim rather than a check.
    fn draw_two_pen(
        canvas: &mut Canvas,
        band: f64,
        edge: f64,
        centre: Point,
        radius: f64,
        ink: &Ink,
        phase: bool,
    ) {
        let (square_a, square_b) = octagram(centre, radius);
        let squares = Pen {
            outline: band_stroke(band + 2.0 * edge),
            fill: band_stroke(band),
            lap: 0.0,
            reach: 0.0,
        };
        stroke_ring(canvas, &squares, &square_a, ink);
        stroke_ring(canvas, &squares, &square_b, ink);
        fill_ring(canvas, &squares, &square_a, ink);
        fill_ring(canvas, &squares, &square_b, ink);
        let Some(knot) = medallion_pen(band, edge, radius) else {
            return;
        };
        weave(
            canvas,
            &knot,
            &octagram_crossings(&square_a, &square_b),
            ink,
            phase,
        );
    }

    /// The band × radius lattice the sweep walks — 12 bands × 8 radii, with the
    /// outline derived the way the plate derives it.
    ///
    /// One definition, iterated by both the sweep and the containment test, so
    /// that "the swept set" means the same thing in both.
    fn sweep_grid() -> impl Iterator<Item = (f64, f64, f64)> {
        (0..12).flat_map(|band_step| {
            (0..8).map(move |radius_step| {
                let band = 4.0 + f64::from(band_step) * 2.0;
                let radius = 24.0 + f64::from(radius_step) * 8.0;
                (band, (band * 0.30).max(2.1), radius)
            })
        })
    }

    /// A canvas big enough that the knot cannot touch its edge.
    fn knot_on(band: f64, edge: f64, radius: f64, two_pen: bool) -> Canvas {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let side = (radius * 2.0 + band * 3.0 + 20.0) as u32;
        let mut canvas = Canvas::new(side).expect("a canvas");
        let ink = Ink::resolve(&SCHEMES[0]);
        canvas.fill(ink.border_ground);
        let centre = Point::new(f64::from(side) / 2.0, f64::from(side) / 2.0);
        if two_pen {
            draw_two_pen(&mut canvas, band, edge, centre, radius, &ink, false);
        } else {
            medallion(&mut canvas, band, edge, centre, radius, &ink, false);
        }
        canvas
    }

    /// **The invariant that catches the two-pen wiring, over the grid.**
    ///
    /// Review measured what the previous version of this test could not: over a
    /// band × radius grid, the shipped two-pen wiring produced **more than
    /// eight** ink components — 49 at the worst point of the grid this test
    /// sweeps, and 76 on the finer grid review swept — while one pen never
    /// exceeds eight. (Only the first of those two figures is re-measured on
    /// every run; the second is attributed because it is not.) Eight
    /// is the ceiling because a correct interlace is at most one arc per
    /// under-crossing per square — four and four — and anything that hacks a
    /// strand apart adds pieces.
    ///
    /// Both assertions are quoted against that control, which this test draws:
    ///
    /// * `components <= 8` — over the 75 grid points a knot exists at: one pen
    ///   reaches 8, the two-pen control reaches 49 and breaks the bound at 2 of
    ///   them. Those three figures are the ones this test prints on every run,
    ///   so a reader can check the sentence against the output below it;
    /// * `dark runs == (8, 8)` — the corner check, which the *severed*-corner
    ///   mutation breaks (9 and 7) and which the two-pen wiring does **not**,
    ///   so neither assertion subsumes the other.
    ///
    /// **Domain.** The grid starts at radius 24 because below it the metric
    /// itself breaks down, not the plate: at radius 20 the outline is thinner
    /// than a pixel in places, anti-aliasing merges it into the band, and a
    /// correct knot reads 11 components. `the_shipped_sizes_land_inside_the_swept_ratios`
    /// is what covers the small end.
    #[test]
    fn every_reachable_knot_weaves_four_over_four() {
        let mut narrowed = 0;
        let mut total = 0;
        let mut worst_one_pen = 0;
        let mut worst_two_pen = 0;
        let mut two_pen_failures = 0;
        for (band, edge, radius) in sweep_grid() {
            {
                let Some(knot) = medallion_pen(band, edge, radius) else {
                    // No room to weave at all: two plain squares, which is a
                    // knot a reader can still read.
                    continue;
                };
                total += 1;
                if f64::from(knot.fill.width) < band {
                    narrowed += 1;
                }

                let canvas = knot_on(band, edge, radius, false);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let centre = {
                    let side = f64::from(canvas.size());
                    Point::new(side / 2.0, side / 2.0)
                };
                let components = strand_components(&canvas);
                worst_one_pen = worst_one_pen.max(components);
                assert!(
                    components <= 8,
                    "band {band}, radius {radius}: {components} ink components — a correct \
                     interlace is at most one arc per under-crossing per square"
                );
                assert_eq!(
                    weave_counts(&canvas, centre, radius),
                    (8, 8),
                    "band {band}, edge {edge:.2}, radius {radius}: the knot does not weave \
                     four-over-four"
                );

                // …and the same point drawn the pre-fix way.
                let broken = knot_on(band, edge, radius, true);
                let broken_components = strand_components(&broken);
                worst_two_pen = worst_two_pen.max(broken_components);
                if broken_components > 8 {
                    two_pen_failures += 1;
                }
            }
        }
        assert!(total >= 40, "only {total} reachable points were tried");
        assert!(
            narrowed > 0,
            "no point in the sweep exercised the narrowing branch, so it is untested"
        );
        assert!(
            two_pen_failures > 0,
            "the two-pen wiring passed the component check everywhere, so the check does not \
             catch the defect it was added for"
        );
        eprintln!(
            "girih knot grid: {total} points, {narrowed} narrow; components one-pen \
             {worst_one_pen} max, two-pen {worst_two_pen} max over {two_pen_failures} failing \
             points"
        );
    }

    /// **The proportions the plate actually ships, covered by a measurement
    /// that is valid at them** (review round 3, F5).
    ///
    /// The grid above starts at radius 24 and every 512² render draws the knot
    /// at radius **12.1–13.0**, so "proportion-independent" was not true of the
    /// sizes that matter. Widening the grid downwards would have been the wrong
    /// repair: the metric, not the plate, is what fails there. Measured at the
    /// real 512² pixel sizes the dark runs read (13, 7), (19, 7), (14, 8) and
    /// (8, 9) — the outline is under a pixel wide, anti-aliasing merges it into
    /// the band, and the count stops meaning anything. Review rendered the three
    /// subjects at 2048² and confirmed 12 of 12 corners are clean, so the
    /// readings are the metric breaking down, not the plate misdrawing.
    ///
    /// What makes a valid measurement possible is that **the knot's shape is
    /// scale-invariant**: `band/radius` and `edge/band` come out identical at
    /// 512² and 2048² to the last bit, because both are ratios of terms linear
    /// in `size` (the one non-linear term, the outline's floor at
    /// `size/2048 × 2.1 px`, does not bind in this range). So this test takes
    /// the ratios the plate can reach — derived from its own constants through
    /// `PanelGeometry`, not from a copy of the arithmetic — and draws each of
    /// them at the resolution where the metric holds.
    #[test]
    fn the_shipped_sizes_land_inside_the_swept_ratios() {
        use super::super::{
            PanelGeometry, STRAP_CEIL, STRAP_FLOOR, TILES_ACROSS_FLOOR, TILES_ACROSS_MAX,
        };

        let mut ratios: Vec<(f64, f64)> = Vec::new();
        let mut narrowing_shapes = 0;
        for across in [TILES_ACROSS_FLOOR, 13.05, TILES_ACROSS_MAX] {
            for band_frac in [STRAP_FLOOR, STRAP_CEIL] {
                let small = PanelGeometry::new(512.0, across, band_frac);
                let large = PanelGeometry::new(2048.0, across, band_frac);

                // Scale invariance, to the last bit — the licence for testing
                // the shape at a resolution the metric can read.
                let ratio =
                    |g: &PanelGeometry| (g.knot_band / g.knot_radius, g.knot_edge / g.knot_band);
                assert_eq!(
                    ratio(&small),
                    ratio(&large),
                    "across {across}, band_frac {band_frac}: the knot's shape is not the same at \
                     512² and 2048², so a measurement at one says nothing about the other"
                );
                // …and 512² really is the small end: radius 12-ish, well under
                // the grid's 24.
                assert!(
                    (11.0..14.0).contains(&small.knot_radius),
                    "512² knot radius {} is not the size this test is about",
                    small.knot_radius
                );
                ratios.push(ratio(&large));

                // The shape, drawn where the metric is valid.
                let (band, edge, radius) = (large.knot_band, large.knot_edge, large.knot_radius);
                let canvas = knot_on(band, edge, radius, false);
                let centre = {
                    let side = f64::from(canvas.size());
                    Point::new(side / 2.0, side / 2.0)
                };
                assert_eq!(
                    weave_counts(&canvas, centre, radius),
                    (8, 8),
                    "across {across}, band_frac {band_frac} (band {band:.2}, radius {radius:.2}): \
                     the shipped shape does not weave four-over-four"
                );
                let components = strand_components(&canvas);
                assert!(
                    components <= 8,
                    "{components} ink components at a shipped shape"
                );

                // Where the pen narrows at a shipped shape, the fix must
                // change the picture — and it does, at two of these six. What
                // it does *not* do is show up in either metric there: both
                // wirings read (8, 8) and 7 components, because at shipped
                // proportions the mismatch is 3 px of strap rather than the 5+
                // that hacks a strand apart. The grid above is what catches the
                // defect (2 of 75 points, worst 49 components); this is what
                // says the shipped range is drawn by the fixed path at all.
                let broken = knot_on(band, edge, radius, true);
                let drawn = f64::from(
                    medallion_pen(band, edge, radius)
                        .expect("a knot")
                        .fill
                        .width,
                );
                // "Narrows" has to mean *materially*: at across 16.5 the cap
                // binds by 4e-4 px, which no rasteriser can show.
                if drawn < band - 0.05 {
                    narrowing_shapes += 1;
                    assert!(
                        canvas.pixmap().data() != broken.pixmap().data(),
                        "across {across}, band_frac {band_frac}: the pen narrows by \
                         {:.2} px here and the two wirings still draw the same pixels",
                        band - drawn
                    );
                }
            }
        }

        // **Containment, which is what this test is named for.** Every shape the
        // plate can ship must sit inside the set the grid above sweeps —
        // otherwise the sweep tests geometry nobody draws while the shipped
        // geometry goes unswept, which is the defect review found in this
        // test's first version. Both sides come from one `sweep_grid`, so this
        // compares the swept set rather than a re-derivation of it.
        let swept: Vec<(f64, f64)> = sweep_grid()
            .filter(|(band, edge, radius)| medallion_pen(*band, *edge, *radius).is_some())
            .map(|(band, edge, radius)| (band / radius, edge / band))
            .collect();
        let swept_lo = swept
            .iter()
            .map(|pair| pair.0)
            .fold(f64::INFINITY, f64::min);
        let swept_hi = swept.iter().map(|pair| pair.0).fold(0.0_f64, f64::max);
        for (band_ratio, edge_ratio) in &ratios {
            assert!(
                (swept_lo..=swept_hi).contains(band_ratio),
                "a shipped band/radius of {band_ratio:.4} is outside the swept \
                 {swept_lo:.4}..={swept_hi:.4}"
            );
            assert!(
                swept
                    .iter()
                    .any(|(_, swept_edge)| (swept_edge - edge_ratio).abs() < 1e-9),
                "no swept point uses the shipped edge/band of {edge_ratio:.4}"
            );
        }
        // …and the grid brackets the shipping range rather than merely touching
        // it: points exist beyond the widest shape the plate can draw.
        let lo = ratios
            .iter()
            .map(|pair| pair.0)
            .fold(f64::INFINITY, f64::min);
        let hi = ratios.iter().map(|pair| pair.0).fold(0.0_f64, f64::max);
        assert!(
            swept.iter().filter(|pair| pair.0 > hi).count() >= 5,
            "the grid barely reaches the widest shipped shape"
        );
        assert!(
            narrowing_shapes >= 2,
            "only {narrowing_shapes} shipped shapes narrow, so the branch is barely reachable \
             from real parameters after all"
        );
        eprintln!(
            "girih shipped knot ratios: band/radius {lo:.4}–{hi:.4} inside the swept \
             {swept_lo:.4}–{swept_hi:.4}; {narrowing_shapes} of {} shapes narrow",
            ratios.len()
        );
    }

    /// **The pen covers the band it draws, over the whole reachable
    /// rectangle** — the invariant review's second nit was about.
    ///
    /// The defect was a *wiring* one rather than an arithmetic one:
    /// `medallion_pen` solved its coverage inequality for a narrowed strap and
    /// the squares were still stroked at the full width, so inside the ~half of
    /// this grid where the cap binds the over-passes were too short for the
    /// strand they crossed. It is unrepresentable now — `medallion` derives the
    /// squares' strokes and the over-passes' from **one** `Pen` — and what is
    /// asserted here is the arithmetic that pen must satisfy at every point:
    /// it narrows exactly when it must, and its reach covers whatever width it
    /// settled on.
    ///
    /// The pixel side of the same property is
    /// `every_reachable_knot_weaves_four_over_four`, which draws every one of
    /// these points; eight of the sixteen narrow.
    #[test]
    fn the_knot_pen_covers_the_band_it_draws() {
        let sin_cross = libm::sin(MEDALLION_CROSSING_ANGLE);
        let mut narrowed = 0;
        for band_step in 0..5 {
            for radius_step in 0..4 {
                let band = 6.0 + f64::from(band_step) * 4.0;
                let radius = 30.0 + f64::from(radius_step) * 12.0;
                let edge = (band * 0.30).max(2.1);
                let Some(pen) = medallion_pen(band, edge, radius) else {
                    continue;
                };
                // The pen stores its width as `f32`, and where the cap binds
                // the inequality below is exactly tight, so both comparisons
                // carry one f32 ulp of slack (~1e-6 at these magnitudes).
                const ULP: f64 = 1e-5;
                let drawn = f64::from(pen.fill.width);
                let cover_limit = 2.0 * pen.reach * sin_cross - 2.0 * edge;
                assert!(
                    (drawn - band.min(cover_limit)).abs() < ULP,
                    "band {band}, radius {radius}: the pen settled on {drawn}, not on \
                     min(band, {cover_limit})"
                );
                assert!(
                    pen.reach >= (drawn + 2.0 * edge) / (2.0 * sin_cross) - ULP,
                    "band {band}, radius {radius}: reach {} does not cover the {drawn}-wide \
                     strand it redraws",
                    pen.reach
                );
                assert!(
                    pen.reach + pen.lap < MEDALLION_CORNER_SPAN * radius,
                    "band {band}, radius {radius}: the over-pass reaches the corner"
                );
                if drawn < band {
                    narrowed += 1;
                }
            }
        }
        assert!(
            narrowed > 0,
            "the narrowing branch is not exercised by this grid"
        );
    }

    /// The over-pass length is bounded by the octagram's own two spans, so it
    /// covers the strand it crosses and stops short of the corner.
    #[test]
    fn the_knot_pen_covers_its_crossing_and_stops_short_of_the_corner() {
        let (band, edge, radius) = KNOT;
        let pen = medallion_pen(band, edge, radius).expect("a knot fits at these proportions");

        let corner = MEDALLION_CORNER_SPAN * radius;
        let half_span = 0.5 * MEDALLION_CROSSING_SPAN * radius;
        assert!(
            pen.reach + pen.lap < corner,
            "the over-pass reaches {} past a corner at {corner}",
            pen.reach + pen.lap
        );
        assert!(
            (pen.reach - half_span).abs() < 1e-9,
            "the over-pass does not stop half way to the next crossing"
        );
        // Coverage: the two squares meet at 45°, so crossing a band of total
        // width `w` costs `w / (2 sin 45°)` of reach on either side.
        let needed = (band + 2.0 * edge) / (2.0 * libm::sin(MEDALLION_CROSSING_ANGLE));
        assert!(
            pen.reach >= needed,
            "reach {} does not cover the {needed} the crossing needs",
            pen.reach
        );

        // A band too fat for its knot is narrowed until it does fit, rather
        // than drawn at a length that shreds the corners…
        let fat = medallion_pen(band * 3.0, edge, radius).expect("still a knot");
        let cover = 2.0 * fat.reach * libm::sin(MEDALLION_CROSSING_ANGLE) - 2.0 * edge;
        assert!(
            cover > 0.0 && cover < band * 3.0,
            "the fat band was not narrowed"
        );
        // …and a knot with no room at all declines to weave rather than
        // shredding itself.
        assert!(medallion_pen(band, edge, edge * 2.0).is_none());
    }

    /// The proportions `KNOT` quotes are the ones `draw` computes at 2048²
    /// for a panel like `/bin/ls`, so the test above is about a real panel.
    #[test]
    fn the_medallion_proportions_are_the_ones_the_plate_draws() {
        // From `mod.rs::render`: margin 0.030·size, border 0.058·size, the
        // border band 0.17 of the border width or 0.85 of the field's strap,
        // whichever is smaller, and the medallion radius what is left.
        let size = 2048.0_f64;
        let border_w = size * 0.058;
        let field_strap = 12.15 / 0.85;
        let band = (border_w * 0.17).min(field_strap * 0.85);
        let edge = 4.29 * 0.85;
        let radius = border_w / 2.0 - band / 2.0 - edge * 1.5;
        assert!((band - KNOT.0).abs() < 0.05, "band {band}");
        assert!((edge - KNOT.1).abs() < 0.05, "edge {edge}");
        assert!((radius - KNOT.2).abs() < 0.2, "radius {radius}");
    }

    #[test]
    fn a_degenerate_band_draws_nothing_rather_than_panicking() {
        let mut canvas = Canvas::new(512).expect("a canvas");
        let ink = Ink::resolve(&SCHEMES[0]);
        for (outer, width, periods) in [(0.0, 0.0, 0), (250.0, 200.0, 3), (10.0, 4.0, u32::MAX)] {
            draw(
                &mut canvas,
                Geometry {
                    size: 512.0,
                    outer,
                    width,
                    periods,
                    band: 2.0,
                    edge: 0.5,
                    knot_radius: medallion_radius(width, 2.0, 0.5),
                    phase: true,
                    omit_run: None,
                },
                &ink,
            );
        }
    }
}
