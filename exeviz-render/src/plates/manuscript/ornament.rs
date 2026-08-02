//! Illumination: the great initial, the champs, the bar border, the marginal
//! vine, the gold medallions and the drollery (design §7.11).
//!
//! # §7.11's ornament rules, all normative, and where each one lives
//!
//! | rule | here |
//! |---|---|
//! | "A bar-border compartment is drawn by walking each edge separately, never as the axis-aligned box of its two endpoints — corner compartments become enormous squares that eat the text" | [`compartments`], and [`Bar::EndpointBox`] is the defect kept as a live control |
//! | "Acanthus is **not** a ribbon … a lobed, asymmetric profile, widest near the base, deeply notched, drawn to a point, with veins and a hard-edged lit sliver" | [`acanthus`], and [`Leafing::Ribbon`] is the sausage kept as a live control |
//! | "A diaper is a **coarse** lattice with a painted quatrefoil in every lozenge, not a fishnet" | `diaper`, private to this module |
//! | "The great initial's bowl fills solid at `nib = 0.165 × cap`; widen the letter and thin the pen" | [`GREAT_NIB_RATIO`] and [`fit_letter`] |
//! | "Vine tendrils are clamped to the room between the border and the page edge" | [`room_outward`] |
//! | "growth directions are clamped to the outward hemisphere so no leaf curls back over the writing" | [`outward_only`] |
//! | "every painted edge is walked in short steps and displaced by about a pixel" | [`hand_rect`], [`hand_circle`], [`wobble`] |
//!
//! The pigment grain — the other half of §7.11's last sentence — is
//! [`super::vellum::patina`], because it runs after everything here.

use exeviz_core::features::{CallTarget, Features};
use tiny_skia::{Color, FillRule, Path, PathBuilder, Rect, Transform};

use crate::canvas::{arc_points, polygon_path, polyline_path, radians, turns, Canvas, Point};
use crate::font::{self, Nib};
use crate::seed::LayerNoise;

use super::hand::Hand;
use super::ink;
use super::scripture::Champ;

/// §12.3's vine cap: "46 vine stalks", which is also §7.11's ruled-line count.
pub const MAX_STALKS: usize = 46;

/// §12.3's medallion cap: "24 medallions".
pub const MAX_MEDALLIONS: usize = 24;

/// The prototype's medallion count, kept as [`super::Port::proto_medallions`].
pub const PROTO_MEDALLIONS: usize = 8;

/// §7.11's great-initial pen: "the great initial's bowl fills solid at
/// `nib = 0.165 × cap`".
///
/// The prototype shipped `0.132 × fatten`, i.e. it *thickened* the pen as the
/// letter widened; §7.11's second clause is the opposite instruction — "widen
/// the letter and thin the pen" — so the shipped ratio is this constant
/// divided by the widening (see [`fit_letter`]). §7.11 wins, and the difference
/// is visible: at `fatten` 2.33 (a Lombardic `I`) the prototype's pen is
/// 0.308 × cap against this one's 0.071.
pub const GREAT_NIB_RATIO: f64 = 0.165;

/// The champ's pen, under the same rule at the champ's smaller cap.
pub const CHAMP_NIB_RATIO: f64 = 0.185;

/// How much of the great initial's field stays clear of the letter, per side.
///
/// The letter must not touch its own frame — see [`great_initial`].
pub const FIELD_MARGIN: f64 = 0.11;

/// The same margin on a champ's panel, per side.
pub const CHAMP_MARGIN: f64 = 0.15;

/// How far the great initial's letter may be widened to fill its field
/// (§7.11: "widen the letter and thin the pen"), as a multiple.
pub const GREAT_WIDEN_MAX: f64 = 2.6;

/// The same bound on a champ's letter and a medallion's.
pub const CHAMP_WIDEN_MAX: f64 = 2.2;

// ---------------------------------------------------------------------------
// The two live controls
// ---------------------------------------------------------------------------

/// How a bar-border compartment is laid out — §7.11's first ornament rule and
/// the defect it names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Bar {
    /// §7.11: each edge walked separately, so a compartment that straddles a
    /// corner is **two** rectangles.
    #[default]
    PerEdge,
    /// The defect: the axis-aligned box of the compartment's two endpoints.
    /// Never drawn by a shipped render; kept so
    /// `the_corner_compartment_is_two_rectangles_and_not_one_square`
    /// re-measures §7.11's claim instead of quoting it.
    EndpointBox,
}

/// How a leaf's profile is built — §7.11's second ornament rule and the
/// "sausage" it names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Leafing {
    /// §7.11: lobed, asymmetric, widest near the base, deeply notched.
    #[default]
    Acanthus,
    /// The defect: "a smooth envelope over a curved spine gives a sausage".
    /// A live control, never a shipped render.
    Ribbon,
}

// ---------------------------------------------------------------------------
// Primitives
// ---------------------------------------------------------------------------

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Option<Rect> {
    #[allow(clippy::cast_possible_truncation)]
    Rect::from_ltrb(x0 as f32, y0 as f32, x1 as f32, y1 as f32)
}

/// Nothing in a manuscript is straight. Displace a point list by a hair, so
/// every painted edge looks ruled by a hand rather than by a machine.
///
/// §7.11 puts this first among "two cheap global passes that carry more than
/// any of the above": the wobble is small enough to read as craft and large
/// enough to kill the mechanical look.
#[must_use]
pub fn wobble(points: &[Point], noise: LayerNoise, salt: u64, amount: f64) -> Vec<Point> {
    points
        .iter()
        .enumerate()
        .map(|(index, point)| {
            let key = salt.wrapping_mul(0x9E37_79B9).wrapping_add(index as u64);
            Point::new(
                point.x + noise.amplitude(key, amount),
                point.y + noise.amplitude(key.wrapping_add(0x5851_F42D), amount),
            )
        })
        .collect()
}

/// A rectangle whose edges are walked in short steps and then wobbled.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn hand_rect(
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    step: f64,
    noise: LayerNoise,
    salt: u64,
    amount: f64,
) -> Option<Path> {
    let step = step.max(4.0);
    let mut points = Vec::new();
    let walk = |ax: f64, ay: f64, bx: f64, by: f64, points: &mut Vec<Point>| {
        let length = ((bx - ax) * (bx - ax) + (by - ay) * (by - ay)).sqrt();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let count = (length / step).ceil().max(1.0) as usize;
        for index in 0..count {
            #[allow(clippy::cast_precision_loss)]
            let t = index as f64 / count as f64;
            points.push(Point::new(ax + (bx - ax) * t, ay + (by - ay) * t));
        }
    };
    walk(x0, y0, x1, y0, &mut points);
    walk(x1, y0, x1, y1, &mut points);
    walk(x1, y1, x0, y1, &mut points);
    walk(x0, y1, x0, y0, &mut points);
    polygon_path(&wobble(&points, noise, salt, amount))
}

/// A circle drawn as a wobbled polygon — a compass, but a wooden one.
#[must_use]
pub fn hand_circle(
    at: Point,
    radius: f64,
    noise: LayerNoise,
    salt: u64,
    amount: f64,
) -> Option<Path> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let steps = ((radius * 0.9) as usize).clamp(16, 96);
    let points: Vec<Point> = (0..steps)
        .map(|step| {
            #[allow(clippy::cast_precision_loss)]
            let angle = turns(step as f64 / steps as f64);
            Point::new(
                at.x + radius * libm::cos(angle),
                at.y + radius * libm::sin(angle),
            )
        })
        .collect();
    polygon_path(&wobble(&points, noise, salt, amount))
}

/// Fill a shape with leaf and outline it.
fn leaf_path(canvas: &mut Canvas, path: &Path, phase: f64, outline: f64) {
    let bounds = path.bounds();
    canvas.fill_path_shaded(
        path,
        ink::leaf(
            f64::from(bounds.left()),
            f64::from(bounds.top()),
            f64::from(bounds.right()),
            f64::from(bounds.bottom()),
            phase,
        ),
        FillRule::Winding,
        Transform::identity(),
    );
    if outline > 0.0 {
        canvas.stroke_path(path, ink::gold_edge(), outline);
    }
}

/// A letter laid in gold with a fine dark boundary.
///
/// §7.4.1 rule 2, which the foundation states and [`font::nib::layers`]
/// implements: **filled twice, never stroked**. Stroking a nib track outlines
/// every internal parallelogram and corrugates the letter like roofing.
fn gilded_letter(
    canvas: &mut Canvas,
    polylines: &[Vec<Point>],
    nib: Nib,
    outline: f64,
    phase: f64,
) {
    let (edge, fill) = font::nib::layers(polylines, nib, outline);
    if let Some(path) = edge {
        canvas.fill_path(&path, ink::gold_edge());
    }
    if let Some(path) = fill {
        let bounds = path.bounds();
        canvas.fill_path_shaded(
            &path,
            ink::leaf(
                f64::from(bounds.left()),
                f64::from(bounds.top()),
                f64::from(bounds.right()),
                f64::from(bounds.bottom()),
                phase,
            ),
            FillRule::Winding,
            Transform::identity(),
        );
    }
}

/// A tapered ribbon through `points`, half-widths given per point.
#[must_use]
pub fn ribbon(points: &[Point], widths: &[f64]) -> Option<Path> {
    if points.len() < 2 || widths.len() != points.len() {
        return None;
    }
    let mut left = Vec::with_capacity(points.len());
    let mut right = Vec::with_capacity(points.len());
    for index in 0..points.len() {
        let previous = points[index.saturating_sub(1)];
        let next = points[(index + 1).min(points.len() - 1)];
        let (dx, dy) = (next.x - previous.x, next.y - previous.y);
        let length = (dx * dx + dy * dy).sqrt().max(1e-9);
        let (nx, ny) = (-dy / length, dx / length);
        let half = widths[index];
        left.push(Point::new(
            points[index].x + nx * half,
            points[index].y + ny * half,
        ));
        right.push(Point::new(
            points[index].x - nx * half,
            points[index].y - ny * half,
        ));
    }
    right.reverse();
    left.extend(right);
    polygon_path(&left)
}

/// A diapered ground: a **coarse** lattice of lozenges, each holding a painted
/// quatrefoil (§7.11). The classic filler behind a Gothic initial, and nothing
/// like a fishnet — the cells are large and the motif inside them is the
/// point.
#[allow(clippy::too_many_arguments)]
fn diaper(
    canvas: &mut Canvas,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    cell: f64,
    line: Color,
    dot: Color,
) {
    let cell = cell.max(canvas.px(16.0));
    let width = canvas.px(2.2);
    let Some(clip) = rect(x0, y0, x1, y1) else {
        return;
    };
    let span = (x1 - x0) + (y1 - y0);
    #[allow(clippy::cast_possible_truncation)]
    let steps = (span / cell).ceil() as i64 + 2;
    for step in -steps..=steps {
        #[allow(clippy::cast_precision_loss)]
        let offset = step as f64 * cell;
        for sign in [1.0_f64, -1.0] {
            let a = Point::new(x0 + offset, y0);
            let b = Point::new(x0 + offset + sign * (y1 - y0), y1);
            if let Some(path) = clipped_segment(a, b, clip) {
                canvas.stroke_path(&path, ink::fade(ink::iron_gall(), 0.35), width * 1.9);
                canvas.stroke_path(&path, line, width);
            }
        }
    }
    // A quatrefoil punched into every lozenge.
    let half = cell * 0.5;
    let mut row = 0_i64;
    let mut y = y0 + half;
    while y < y1 + half {
        let shift = if row % 2 == 0 { 0.0 } else { half };
        let mut x = x0 + shift;
        while x < x1 + half {
            let radius = cell * 0.115;
            for lobe in 0..4_u64 {
                #[allow(clippy::cast_precision_loss)]
                let angle = turns(lobe as f64 / 4.0 + 0.125);
                let cx = x + radius * 1.15 * libm::cos(angle);
                let cy = y + radius * 1.15 * libm::sin(angle);
                if cx > x0 + radius && cx < x1 - radius && cy > y0 + radius && cy < y1 - radius {
                    let mut builder = PathBuilder::new();
                    #[allow(clippy::cast_possible_truncation)]
                    builder.push_circle(cx as f32, cy as f32, radius as f32);
                    if let Some(path) = builder.finish() {
                        canvas.fill_path(&path, dot);
                    }
                }
            }
            x += cell;
        }
        y += half;
        row += 1;
    }
}

/// Liang–Barsky, just enough of it for the diaper and the plaitwork.
fn clipped_segment(a: Point, b: Point, clip: Rect) -> Option<Path> {
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let checks = [
        (-dx, a.x - f64::from(clip.left())),
        (dx, f64::from(clip.right()) - a.x),
        (-dy, a.y - f64::from(clip.top())),
        (dy, f64::from(clip.bottom()) - a.y),
    ];
    for (p, q) in checks {
        if p.abs() < 1e-12 {
            if q < 0.0 {
                return None;
            }
            continue;
        }
        let r = q / p;
        if p < 0.0 {
            if r > t1 {
                return None;
            }
            if r > t0 {
                t0 = r;
            }
        } else {
            if r < t0 {
                return None;
            }
            if r < t1 {
                t1 = r;
            }
        }
    }
    polyline_path(&[
        Point::new(a.x + dx * t0, a.y + dy * t0),
        Point::new(a.x + dx * t1, a.y + dy * t1),
    ])
}

/// Plaitwork: two families of diagonal bands passing alternately over and
/// under one another. The oldest ornament in the book, and §7.11's other
/// ground for the great initial.
fn plaitwork(canvas: &mut Canvas, x0: f64, y0: f64, x1: f64, y1: f64, cell: f64, band: Color) {
    let cell = cell.max(canvas.px(8.0));
    #[allow(clippy::cast_possible_truncation)]
    let cols = ((x1 - x0) / cell).ceil() as i64;
    #[allow(clippy::cast_possible_truncation)]
    let rows = ((y1 - y0) / cell).ceil() as i64;
    let band_w = cell * 0.30;
    let edge = canvas.px(1.3);
    let Some(clip) = rect(x0, y0, x1, y1) else {
        return;
    };
    for row in 0..rows {
        for col in 0..cols {
            #[allow(clippy::cast_precision_loss)]
            let cx = x0 + col as f64 * cell;
            #[allow(clippy::cast_precision_loss)]
            let cy = y0 + row as f64 * cell;
            let up = (
                Point::new(cx - cell * 0.1, cy + cell * 1.1),
                Point::new(cx + cell * 1.1, cy - cell * 0.1),
            );
            let down = (
                Point::new(cx - cell * 0.1, cy - cell * 0.1),
                Point::new(cx + cell * 1.1, cy + cell * 1.1),
            );
            let order = if (row + col) % 2 == 0 {
                [down, up]
            } else {
                [up, down]
            };
            for (a, b) in order {
                if let Some(path) = clipped_segment(a, b, clip) {
                    canvas.stroke_path(&path, ink::gold_edge(), band_w + edge * 2.0);
                    canvas.stroke_path(&path, band, band_w);
                }
            }
        }
    }
}

/// One acanthus leaf, springing from `base` in direction `angle`.
///
/// §7.11: **not a ribbon**. A lobed, asymmetric blade, widest near its base,
/// deeply notched between three lobes, drawn to a point at a tip that curls.
/// Veins run from the midrib into every lobe, and the whole thing is modelled
/// dark-to-light across the curl, which is how a fifteenth-century painter
/// would have laid it in.
#[allow(clippy::too_many_arguments)]
pub fn acanthus(
    canvas: &mut Canvas,
    base: Point,
    angle: f64,
    length: f64,
    width: f64,
    curl: f64,
    lobes: f64,
    body: Color,
    tip: Color,
    leafing: Leafing,
) {
    let steps = 44_usize;
    let mut spine = Vec::with_capacity(steps + 1);
    let mut upper = Vec::with_capacity(steps + 1);
    let mut lower = Vec::with_capacity(steps + 1);
    for step in 0..=steps {
        #[allow(clippy::cast_precision_loss)]
        let t = step as f64 / steps as f64;
        let bend = angle + curl * t * t * 1.35;
        let distance = length * t;
        let point = Point::new(
            base.x + distance * libm::cos(bend),
            base.y + distance * libm::sin(bend),
        );
        spine.push(point);
        let (nx, ny) = (-libm::sin(bend), libm::cos(bend));
        let envelope = envelope(t);
        let (lobe_up, lobe_down) = lobing(leafing, lobes, t);
        let up = width * 1.55 * envelope * lobe_up;
        let down = width * 1.12 * envelope * lobe_down;
        upper.push(Point::new(point.x + nx * up, point.y + ny * up));
        lower.push(Point::new(point.x - nx * down, point.y - ny * down));
    }
    let mut outline = upper.clone();
    let mut back = lower.clone();
    back.reverse();
    outline.extend(back);
    let Some(path) = polygon_path(&outline) else {
        return;
    };
    let bounds = path.bounds();
    canvas.fill_path_shaded(
        &path,
        ink::ramp(
            f64::from(bounds.left()),
            f64::from(bounds.top()),
            f64::from(bounds.right()),
            f64::from(bounds.bottom()),
            tip,
            body,
        ),
        FillRule::Winding,
        Transform::identity(),
    );
    canvas.stroke_path(&path, ink::iron_gall(), canvas.px(1.2));
    // The lit side, laid in as a hard-edged sliver the way a painter does it
    // rather than as a smooth ramp the way a machine does.
    let inner: Vec<Point> = upper
        .iter()
        .zip(spine.iter())
        .map(|(edge, mid)| {
            Point::new(
                mid.x + (edge.x - mid.x) * 0.42,
                mid.y + (edge.y - mid.y) * 0.42,
            )
        })
        .collect();
    let mut sliver = upper.clone();
    let mut back = inner;
    back.reverse();
    sliver.extend(back);
    if let Some(lit) = polygon_path(&sliver) {
        canvas.fill_path(&lit, ink::fade(ink::mix(tip, ink::white(), 0.55), 0.62));
    }
    // Midrib and veins.
    if let Some(rib) = polyline_path(&spine) {
        canvas.stroke_path(&rib, ink::fade(ink::iron_gall(), 0.55), canvas.px(0.9));
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let veins = (lobes.round() as usize).clamp(2, 5);
    for lobe in 1..veins {
        #[allow(clippy::cast_precision_loss)]
        let t = lobe as f64 / veins as f64;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let index = ((t * steps as f64) as usize).min(steps);
        for edge in [&upper, &lower] {
            if let Some(vein) = polyline_path(&[spine[index], edge[index]]) {
                canvas.stroke_path(&vein, ink::fade(ink::white(), 0.42), canvas.px(0.8));
            }
        }
    }
}

/// The lobe profile of a leaf at `t` along its spine: `(upper, lower)`
/// multipliers on the envelope.
///
/// **This is where §7.11's "acanthus is not a ribbon" lives**, and it is a
/// function rather than a block inside [`acanthus`] because
/// `a_leaf_is_lobed_and_a_ribbon_is_not` measures it: a test that recomputed
/// the profile beside the drawing would pass with the drawing reverted, which
/// is the failure mode §11.8.1 rule 1 exists for (and which the first version
/// of that test had — the mutation came back green).
///
/// Two lobe counts that differ by a half-turn and two phases that differ by
/// 1.35 radians are what make the two sides disagree; §7.11 calls the result
/// "a lobed, asymmetric profile … deeply notched".
#[must_use]
pub fn lobing(leafing: Leafing, lobes: f64, t: f64) -> (f64, f64) {
    match leafing {
        Leafing::Acanthus => (
            0.30 + 0.70
                * libm::pow(
                    libm::fabs(libm::sin(lobes * core::f64::consts::PI * t + 0.35)),
                    0.65,
                ),
            0.30 + 0.70
                * libm::pow(
                    libm::fabs(libm::sin((lobes - 0.5) * core::f64::consts::PI * t + 1.7)),
                    0.65,
                ),
        ),
        // The control: one smooth envelope, no notches, symmetric — which is
        // exactly the sausage §7.11 says a leaf is not.
        Leafing::Ribbon => (1.0, 1.0),
    }
}

/// The envelope of a leaf at `t`: pinched at the stalk, widest at a third,
/// drawn to a point (§7.11: "widest near the base … drawn to a point").
#[must_use]
pub fn envelope(t: f64) -> f64 {
    libm::pow(libm::sin(core::f64::consts::PI * (0.06 + 0.90 * t)), 0.55) * libm::pow(1.0 - t, 0.40)
}

/// A gold bud on a hairline stalk.
fn bud(canvas: &mut Canvas, at: Point, radius: f64, phase: f64, noise: LayerNoise, salt: u64) {
    if let Some(path) = hand_circle(at, radius, noise, salt, radius * 0.09) {
        leaf_path(canvas, &path, phase, canvas.px(1.1));
    }
}

/// Keep a growth direction pointing away from the text block (§7.11). A leaf
/// that curls back over the writing is not marginalia, it is a mistake.
#[must_use]
pub fn outward_only(angle: f64, outward: f64, max_dev: f64) -> f64 {
    let mut delta = angle - outward;
    while delta > core::f64::consts::PI {
        delta -= core::f64::consts::TAU;
    }
    while delta < -core::f64::consts::PI {
        delta += core::f64::consts::TAU;
    }
    outward + delta.clamp(-max_dev, max_dev)
}

/// A hairline sprig ending in a gold ball — the *rinceaux* that fill the
/// spaces a leaf cannot reach, and half of what makes a border look French.
fn sprig(canvas: &mut Canvas, base: Point, angle: f64, length: f64, noise: LayerNoise, salt: u64) {
    let bend = 0.9 * noise.signed(salt);
    let steps = 10_usize;
    let points: Vec<Point> = (0..=steps)
        .map(|step| {
            #[allow(clippy::cast_precision_loss)]
            let t = step as f64 / steps as f64;
            let a = angle + bend * t * t;
            Point::new(
                base.x + length * t * libm::cos(a),
                base.y + length * t * libm::sin(a),
            )
        })
        .collect();
    if let Some(path) = polyline_path(&points) {
        canvas.stroke_path(&path, ink::iron_gall(), canvas.px(0.9));
    }
    let tip = points[steps];
    let radius = canvas.px(2.4 + 2.2 * noise.unit(salt + 3));
    // Three hairline rays out of the ball.
    for ray in 0..3_u64 {
        #[allow(clippy::cast_precision_loss)]
        let a = angle + (ray as f64 - 1.0) * 0.7;
        if let Some(path) = polyline_path(&[
            tip,
            Point::new(
                tip.x + radius * 2.4 * libm::cos(a),
                tip.y + radius * 2.4 * libm::sin(a),
            ),
        ]) {
            canvas.stroke_path(&path, ink::iron_gall(), canvas.px(0.7));
        }
    }
    bud(canvas, tip, radius, noise.unit(salt + 5), noise, salt + 7);
}

/// A tendril: a stalk carrying acanthus and sprigs. **One call edge.**
///
/// Three archetypes, because a border in which every stalk is the same stalk
/// reads as wallpaper: a *spray* (one long stem and one great leaf), a
/// *scroll* (a tight volute crowded with sprigs) and a *branch* (a straight
/// run with leaves alternating down it). §7.11 puts the choice on the callee:
/// "the callee's index seeds its archetype, handedness and foliage".
#[allow(clippy::too_many_arguments)]
pub fn tendril(
    canvas: &mut Canvas,
    base: Point,
    angle: f64,
    length: f64,
    weight: f64,
    handed: f64,
    noise: LayerNoise,
    salt: u64,
    leafing: Leafing,
) {
    let outward = angle;
    let archetype = noise.below(salt * 5 + 13, 3);
    let scale = 0.68 + 0.85 * noise.unit(salt * 9 + 4);
    let length = length * scale;
    let weight = weight * (0.7 + 0.6 * scale);
    let (sweep, leaves, sprigs, leaf_size, leaf_girth) = match archetype {
        0 => (
            0.30 + 0.35 * noise.unit(salt * 7 + 1),
            1_usize,
            5_usize,
            0.78,
            4.4,
        ),
        1 => (1.35 + 0.85 * noise.unit(salt * 7 + 1), 4, 6, 0.30, 2.0),
        _ => (0.55 + 0.55 * noise.unit(salt * 7 + 1), 3, 3, 0.46, 2.8),
    };
    let sweep = sweep * handed;

    let steps = 30_usize;
    let mut spine = Vec::with_capacity(steps + 1);
    let mut halves = Vec::with_capacity(steps + 1);
    for step in 0..=steps {
        #[allow(clippy::cast_precision_loss)]
        let t = step as f64 / steps as f64;
        let bend = outward_only(angle + sweep * t * t * 1.5, outward, radians(88.0));
        let distance = length * (1.0 - libm::exp(-2.2 * t)) / (1.0 - libm::exp(-2.2));
        spine.push(Point::new(
            base.x + distance * libm::cos(bend),
            base.y + distance * libm::sin(bend),
        ));
        halves.push(weight * (1.0 - 0.80 * t) + canvas.px(0.6));
    }
    if let Some(path) = ribbon(&spine, &halves) {
        let bounds = path.bounds();
        canvas.fill_path_shaded(
            &path,
            ink::ramp(
                f64::from(bounds.left()),
                f64::from(bounds.top()),
                f64::from(bounds.right()),
                f64::from(bounds.bottom()),
                ink::gold(),
                ink::gold_dark(),
            ),
            FillRule::Winding,
            Transform::identity(),
        );
        canvas.stroke_path(&path, ink::iron_gall(), canvas.px(1.0));
    }
    for index in 0..sprigs {
        #[allow(clippy::cast_precision_loss)]
        let t = 0.14 + 0.80 * ((index as f64 + 0.4) / sprigs.max(1) as f64);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let at = spine[((t * steps as f64) as usize).min(steps)];
        let along = angle + sweep * t * t * 1.5;
        let side = if index % 2 == 0 { 1.0 } else { -1.0 };
        sprig(
            canvas,
            at,
            outward_only(
                along + side * (0.55 + 0.9 * noise.unit(salt * 23 + index as u64)),
                outward,
                radians(80.0),
            ),
            length * (0.22 + 0.36 * noise.unit(salt * 29 + index as u64)),
            noise,
            salt * 41 + index as u64,
        );
    }
    for leaf_index in 0..leaves {
        #[allow(clippy::cast_precision_loss)]
        let t = 0.16 + 0.74 * ((leaf_index as f64 + 0.4) / leaves.max(1) as f64);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let at = spine[((t * steps as f64) as usize).min(steps)];
        let along = angle + sweep * t * t * 1.5;
        let side = if leaf_index % 2 == 0 { 1.0 } else { -1.0 };
        let draw = noise.unit(salt * 31 + leaf_index as u64);
        let colour = if draw < 0.48 {
            (ink::lapis_deep(), ink::lapis_pale())
        } else if draw < 0.94 {
            (ink::vermilion_deep(), ink::vermilion())
        } else {
            (ink::gold_dark(), ink::gold_lit())
        };
        let splay = 0.55 + 1.15 * noise.unit(salt * 37 + leaf_index as u64);
        #[allow(clippy::cast_precision_loss)]
        let lobes = 2.0 + noise.below(salt * 53 + leaf_index as u64, 3) as f64;
        acanthus(
            canvas,
            at,
            outward_only(along + side * splay, outward, radians(74.0)),
            length * leaf_size * (0.72 + 0.62 * noise.unit(salt * 17 + leaf_index as u64)),
            weight * leaf_girth * (0.72 + 0.7 * noise.unit(salt * 19 + leaf_index as u64)),
            side * handed * (0.7 + 0.9 * noise.unit(salt * 43 + leaf_index as u64)),
            lobes,
            colour.0,
            colour.1,
            leafing,
        );
    }
    bud(
        canvas,
        spine[steps],
        (weight * 1.35).max(canvas.px(2.6)),
        noise.unit(salt * 11 + 5),
        noise,
        salt * 61 + 3,
    );
}

// ---------------------------------------------------------------------------
// The border
// ---------------------------------------------------------------------------

/// The rectangle the bar border runs along.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Border {
    /// Left edge.
    pub x0: f64,
    /// Top edge.
    pub y0: f64,
    /// Right edge.
    pub x1: f64,
    /// Bottom edge.
    pub y1: f64,
    /// Bar width.
    pub bar: f64,
}

impl Border {
    /// Perimeter length, clockwise from the top-left corner.
    #[must_use]
    pub fn perimeter(self) -> f64 {
        2.0 * ((self.x1 - self.x0) + (self.y1 - self.y0))
    }

    /// The point at `distance` clockwise along the perimeter from the
    /// top-left corner.
    #[must_use]
    pub fn at(self, distance: f64) -> Point {
        let w = self.x1 - self.x0;
        let h = self.y1 - self.y0;
        let mut d = distance.rem_euclid(self.perimeter().max(1e-9));
        if d < w {
            return Point::new(self.x0 + d, self.y0);
        }
        d -= w;
        if d < h {
            return Point::new(self.x1, self.y0 + d);
        }
        d -= h;
        if d < w {
            return Point::new(self.x1 - d, self.y1);
        }
        d -= w;
        Point::new(self.x0, self.y1 - d)
    }

    /// Which way is "out of the page" at a point on the border.
    ///
    /// The nearest edge wins, and a tie goes to the earlier one — left, then
    /// right, then top, then bottom — which is what puts a corner's stalks on
    /// the vertical edge. Written as a strict `<` scan rather than as
    /// `least == to_left`, because an equality on floats is a
    /// `clippy::float_cmp` deny tree-wide (§10.11) and the scan says the same
    /// thing without one.
    #[must_use]
    pub fn outward_at(self, at: Point) -> f64 {
        let candidates = [
            ((at.x - self.x0).abs(), radians(180.0)),
            ((at.x - self.x1).abs(), 0.0),
            ((at.y - self.y0).abs(), radians(270.0)),
            ((at.y - self.y1).abs(), radians(90.0)),
        ];
        let mut best = candidates[0];
        for candidate in &candidates[1..] {
            if candidate.0 < best.0 {
                best = *candidate;
            }
        }
        best.1
    }

    /// The four edges as intervals of the perimeter parameter.
    fn edges(self) -> [(f64, f64); 4] {
        let w = self.x1 - self.x0;
        let h = self.y1 - self.y0;
        [
            (0.0, w),
            (w, w + h),
            (w + h, 2.0 * w + h),
            (2.0 * w + h, 2.0 * (w + h)),
        ]
    }
}

/// One compartment of the bar border, as the rectangles it is painted from.
///
/// §7.11's first ornament rule: a compartment that straddles a corner is
/// **two** rectangles, one per edge, and never the axis-aligned box of its two
/// endpoints.
pub fn compartments(border: Border, count: usize, mode: Bar) -> Vec<Vec<(f64, f64, f64, f64)>> {
    let count = count.max(1);
    let perimeter = border.perimeter();
    #[allow(clippy::cast_precision_loss)]
    let step = perimeter / count as f64;
    let half = border.bar * 0.5;
    let mut out = Vec::with_capacity(count);
    for index in 0..count {
        #[allow(clippy::cast_precision_loss)]
        let start = step * index as f64;
        let end = start + step;
        let mut pieces = Vec::new();
        match mode {
            Bar::PerEdge => {
                for (edge_start, edge_end) in border.edges() {
                    let a = start.max(edge_start);
                    let b = end.min(edge_end);
                    if b <= a {
                        continue;
                    }
                    let (pa, pb) = (border.at(a), border.at(b - 1e-9));
                    pieces.push((
                        pa.x.min(pb.x) - half,
                        pa.y.min(pb.y) - half,
                        pa.x.max(pb.x) + half,
                        pa.y.max(pb.y) + half,
                    ));
                }
            }
            Bar::EndpointBox => {
                // The defect: one box spanning the two endpoints, whatever lies
                // between them.
                let (pa, pb) = (border.at(start), border.at(end - 1e-9));
                pieces.push((
                    pa.x.min(pb.x) - half,
                    pa.y.min(pb.y) - half,
                    pa.x.max(pb.x) + half,
                    pa.y.max(pb.y) + half,
                ));
            }
        }
        out.push(pieces);
    }
    out
}

/// An illuminated bar frame in compartments — gold, lapis and vermilion,
/// **one run per `container.sections` entry** (§7.11).
pub fn bar_border(
    canvas: &mut Canvas,
    sections: usize,
    border: Border,
    noise: LayerNoise,
    mode: Bar,
) {
    let bar = border.bar;
    for (index, pieces) in compartments(border, sections, mode).into_iter().enumerate() {
        let index = index as u64;
        let colour = match (index + noise.below(index * 7, 2)) % 4 {
            1 => Some(ink::lapis()),
            3 => Some(ink::vermilion()),
            _ => None,
        };
        for (x0, y0, x1, y1) in pieces {
            let long = (x1 - x0).max(y1 - y0);
            match colour {
                Some(solid) => {
                    if let Some(path) = hand_rect(
                        x0,
                        y0,
                        x1,
                        y1,
                        canvas.px(9.0),
                        noise,
                        index * 3 + 1,
                        canvas.px(0.9),
                    ) {
                        canvas.fill_path_shaded(
                            &path,
                            ink::ramp(x0, y0, x1, y1, ink::mix(solid, ink::white(), 0.32), solid),
                            FillRule::Winding,
                            Transform::identity(),
                        );
                        canvas.stroke_path(&path, ink::iron_gall(), canvas.px(1.6));
                    }
                    lozenges(canvas, x0, y0, x1, y1, long, bar * 2.6, bar * 0.23, true);
                }
                None => {
                    if let Some(path) = hand_rect(
                        x0,
                        y0,
                        x1,
                        y1,
                        canvas.px(9.0),
                        noise,
                        index * 3 + 2,
                        canvas.px(0.9),
                    ) {
                        leaf_path(canvas, &path, noise.unit(index * 5 + 3), canvas.px(1.5));
                    }
                    lozenges(canvas, x0, y0, x1, y1, long, bar * 1.7, bar * 0.20, false);
                }
            }
        }
    }
}

/// The white lozenges or gold outlines punched down a compartment.
#[allow(clippy::too_many_arguments)]
fn lozenges(
    canvas: &mut Canvas,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    long: f64,
    pitch: f64,
    radius: f64,
    filled: bool,
) {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let dots = (long / pitch).floor().max(1.0) as u64;
    let horizontal = (x1 - x0) >= (y1 - y0);
    for dot in 0..dots {
        #[allow(clippy::cast_precision_loss)]
        let t = (dot as f64 + 0.5) / dots as f64;
        let (cx, cy) = if horizontal {
            (x0 + (x1 - x0) * t, (y0 + y1) * 0.5)
        } else {
            ((x0 + x1) * 0.5, y0 + (y1 - y0) * t)
        };
        let wide = if filled { 1.0 } else { 0.8 };
        if let Some(path) = polygon_path(&[
            Point::new(cx, cy - radius),
            Point::new(cx + radius * wide, cy),
            Point::new(cx, cy + radius),
            Point::new(cx - radius * wide, cy),
        ]) {
            if filled {
                canvas.fill_path(&path, ink::fade(ink::white(), 0.92));
            } else {
                canvas.stroke_path(&path, ink::gold_edge(), canvas.px(1.0));
            }
        }
    }
}

/// How far a stalk may travel before it runs off the leaf (§7.11).
#[must_use]
pub fn room_outward(canvas: &Canvas, at: Point, angle: f64) -> f64 {
    let size = f64::from(canvas.size());
    let (dx, dy) = (libm::cos(angle), libm::sin(angle));
    let mut room = size;
    if dx > 0.01 {
        room = room.min((size - at.x) / dx);
    } else if dx < -0.01 {
        room = room.min(at.x / -dx);
    }
    if dy > 0.01 {
        room = room.min((size - at.y) / dy);
    } else if dy < -0.01 {
        room = room.min(at.y / -dy);
    }
    room.max(canvas.px(30.0))
}

/// One stalk of the marginal vine: what the binary decided about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stalk {
    /// §7.11: "the callee's index seeds its archetype, handedness and
    /// foliage". Under the degradation clause this is the import's or the
    /// section's index instead.
    pub seed_index: u32,
    /// The edge's call-site count, the section's bytes, or the import's
    /// call volume — whatever `log2(1 + count)` is taken of.
    pub count: u64,
}

/// The 46 heaviest call edges, in §12.3's order — or, with no code tier,
/// §7.11's degradation: "the marginal vine grows from the import table if
/// there is one and from the section table otherwise".
#[must_use]
pub fn stalks(features: &Features) -> (Vec<Stalk>, bool) {
    let mut edges: Vec<Stalk> = features
        .code
        .call_edges
        .iter()
        .filter_map(|edge| match edge.to {
            CallTarget::Function(to) => Some(Stalk {
                seed_index: to,
                count: u64::from(edge.count),
            }),
            _ => None,
        })
        .collect();
    if edges.is_empty() {
        edges = features
            .container
            .imports
            .iter()
            .map(|import| Stalk {
                seed_index: import.index,
                count: u64::from(import.call_count),
            })
            .collect();
    }
    if edges.is_empty() {
        edges = features
            .container
            .sections
            .iter()
            .map(|section| Stalk {
                seed_index: section.index,
                count: section.file_size,
            })
            .collect();
    }
    // §12.3's selection order: `(count desc)`, with the seeding index as the
    // tie-break that makes it total.
    edges.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.seed_index.cmp(&b.seed_index))
    });
    let capped = edges.len() > MAX_STALKS;
    edges.truncate(MAX_STALKS);
    (edges, capped)
}

/// The call graph, grown outward from the border as acanthus scrollwork.
///
/// Drawn *before* the bar so the stalks appear to spring from beneath it.
pub fn vine(
    canvas: &mut Canvas,
    stalks: &[Stalk],
    border: Border,
    noise: LayerNoise,
    leafing: Leafing,
    proto_handedness: bool,
) {
    if stalks.is_empty() {
        return;
    }
    #[allow(clippy::cast_precision_loss)]
    let heaviest = (stalks[0].count as f64).max(1.0);
    let take = stalks.len();
    let perimeter = border.perimeter();

    for (slot, stalk) in stalks.iter().enumerate() {
        // §7.11: the callee's index seeds the stalk. The *place* is the rank,
        // spread evenly around the frame, because a call index is not a
        // position on a page (§7.2.2: a fixed rule, identical on every input).
        let salt = u64::from(stalk.seed_index) * 977 + 31;
        #[allow(clippy::cast_precision_loss)]
        let along = perimeter * ((slot as f64 + 0.5) / take as f64 + noise.amplitude(salt, 0.012));
        let at = border.at(along);
        let outward = border.outward_at(at);
        #[allow(clippy::cast_precision_loss)]
        let weight = libm::log2(1.0 + stalk.count as f64) / libm::log2(1.0 + heaviest);
        let room = room_outward(canvas, at, outward);
        let length = canvas.px(62.0 + 132.0 * weight * weight).min(room * 0.55);
        let thickness = canvas.px(2.0 + 4.6 * weight);
        // §7.11: "the callee's index seeds its archetype, handedness and
        // foliage". The prototype used the stalk's *rank* instead, which is a
        // property of the sort rather than of the call.
        let parity = if proto_handedness {
            slot as u64
        } else {
            u64::from(stalk.seed_index)
        };
        let handed = if parity % 2 == 0 { 1.0 } else { -1.0 };
        tendril(
            canvas, at, outward, length, thickness, handed, noise, salt, leafing,
        );
    }

    // Corner sprays: the four places a bar border always breaks into foliage.
    let corners = [
        (Point::new(border.x0, border.y0), 225.0_f64),
        (Point::new(border.x1, border.y0), 315.0),
        (Point::new(border.x1, border.y1), 45.0),
        (Point::new(border.x0, border.y1), 135.0),
    ];
    for (index, (at, degrees)) in corners.iter().enumerate() {
        let salt = 7919 + index as u64 * 101;
        let room = room_outward(canvas, *at, radians(*degrees));
        for arm in 0..3_u64 {
            #[allow(clippy::cast_precision_loss)]
            let offset = (arm as f64 - 1.0) * 38.0;
            #[allow(clippy::cast_precision_loss)]
            let peak = 1.0 - (arm as f64 - 1.0).abs();
            tendril(
                canvas,
                *at,
                radians(degrees + offset),
                canvas.px(96.0 + 52.0 * peak).min(room * 0.60),
                canvas.px(4.0 + 2.6 * peak),
                if (index as u64 + arm) % 2 == 0 {
                    1.0
                } else {
                    -1.0
                },
                noise,
                salt + arm * 13,
                leafing,
            );
        }
    }
}

/// One imported library, as the medallion it earns.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Medallion {
    /// The library's name, lower-cased by the schema.
    pub library: String,
    /// §7.11: "radius from summed `call_count`".
    pub weight: u64,
}

/// The imported libraries, largest first — §12.3's `(summed call_count desc)`.
#[must_use]
pub fn medallions_of(features: &Features) -> (Vec<Medallion>, bool) {
    let mut libraries: Vec<Medallion> = Vec::new();
    for import in &features.container.imports {
        let name = if import.library.is_empty() {
            "?".to_owned()
        } else {
            import.library.clone()
        };
        match libraries.iter_mut().find(|entry| entry.library == name) {
            Some(entry) => entry.weight += u64::from(import.call_count) + 1,
            None => libraries.push(Medallion {
                library: name,
                weight: u64::from(import.call_count) + 1,
            }),
        }
    }
    libraries.sort_by(|a, b| {
        b.weight
            .cmp(&a.weight)
            .then_with(|| a.library.cmp(&b.library))
    });
    let capped = libraries.len() > MAX_MEDALLIONS;
    libraries.truncate(MAX_MEDALLIONS);
    (libraries, capped)
}

/// Where the `index`-th medallion sits on the perimeter, as a fraction of it.
///
/// The **van der Corput** sequence in base 2 — 0, ½, ¼, ¾, ⅛, ⅝, … — so the
/// first medallion is at the top-left corner, the second at the diagonally
/// opposite one, and any prefix of any length is evenly spread. A fixed rule,
/// identical on every binary (§7.2.2): the binary decides which library is
/// first and how big it is, not where the sequence puts it.
#[must_use]
pub fn medallion_position(index: usize) -> f64 {
    let mut value = 0.0;
    let mut denominator = 0.5;
    let mut remaining = index;
    while remaining > 0 {
        if remaining & 1 == 1 {
            value += denominator;
        }
        remaining >>= 1;
        denominator *= 0.5;
    }
    value
}

/// The prototype's eight anchors — corners first, then edge midpoints — kept
/// as [`super::Port::proto_medallions`].
///
/// A list of eight rather than a sequence, so a ninth library had nowhere to
/// go: the prototype capped at eight for that reason and §12.3 asks for
/// twenty-four.
#[must_use]
pub fn proto_medallion_position(border: Border, slot: usize) -> f64 {
    let w = border.x1 - border.x0;
    let h = border.y1 - border.y0;
    let anchors = [
        0.0,
        w + h + w * 0.5,
        w + h * 0.5,
        w * 0.5,
        w + h,
        2.0 * w + h + h * 0.5,
        w + h + w,
        w + h * 0.25,
    ];
    anchors[slot % anchors.len()]
}

/// The prototype's compartment count: `sections.clamp(5, 12)` fed through a
/// step rule that produced a different number again.
///
/// Kept as [`super::Port::proto_compartments`], because §7.11's element table
/// asks for **one run per section** and this is what it replaced.
#[must_use]
pub fn proto_compartment_count(border: Border, sections: usize) -> usize {
    let sections = sections.clamp(5, 12);
    let w = border.x1 - border.x0;
    let h = border.y1 - border.y0;
    #[allow(clippy::cast_precision_loss)]
    let step = (w + h) / (sections as f64 * 1.3).max(6.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let count = ((w / step).round().max(2.0) * 2.0 + (h / step).round().max(2.0) * 2.0) as usize;
    count.max(1)
}

/// The imported libraries, as gold medallions set into the bar border.
pub fn medallions(
    canvas: &mut Canvas,
    libraries: &[Medallion],
    border: Border,
    noise: LayerNoise,
    proto_anchors: bool,
) {
    let Some(first) = libraries.first() else {
        return;
    };
    #[allow(clippy::cast_precision_loss)]
    let heaviest = (first.weight as f64).max(1.0);
    let perimeter = border.perimeter();
    for (slot, entry) in libraries.iter().enumerate() {
        let along = if proto_anchors {
            proto_medallion_position(border, slot).rem_euclid(perimeter)
        } else {
            (medallion_position(slot) * perimeter).rem_euclid(perimeter)
        };
        let at = border.at(along);
        #[allow(clippy::cast_precision_loss)]
        let share = (entry.weight as f64) / heaviest;
        let radius = canvas.px(24.0 + 15.0 * libm::sqrt(share));
        let salt = slot as u64 * 91;
        if let Some(path) = hand_circle(at, radius, noise, salt + 5, canvas.px(1.0)) {
            canvas.stroke_path(&path, ink::iron_gall(), canvas.px(3.0));
            leaf_path(canvas, &path, noise.unit(slot as u64 * 13), canvas.px(1.6));
        }
        if let Some(path) = hand_circle(at, radius * 0.72, noise, salt + 6, canvas.px(0.8)) {
            canvas.fill_path_shaded(
                &path,
                ink::ramp(
                    at.x - radius,
                    at.y - radius,
                    at.x + radius,
                    at.y + radius,
                    ink::lapis(),
                    ink::lapis_deep(),
                ),
                FillRule::Winding,
                Transform::identity(),
            );
            canvas.stroke_path(&path, ink::iron_gall(), canvas.px(1.2));
        }
        let letter = entry
            .library
            .chars()
            .find(char::is_ascii_alphabetic)
            .unwrap_or('?')
            .to_ascii_uppercase();
        // The medallion's boss is a disc of radius `0.72 · radius`; a letter
        // inscribed in it clears the rim at `0.72 / sqrt(2)`.
        let half = radius * 0.72 * core::f64::consts::FRAC_1_SQRT_2;
        let (pen, origin) = fit_letter(
            Hand {
                cap_px: radius,
                condense: 1.0,
                tracking: 0.0,
                facets: 8,
                nib_ratio: CHAMP_NIB_RATIO,
                pen_deg: 28.0,
                foot: 3.0,
                proto_feet: false,
            },
            letter,
            (at.x - half, at.y - half, at.x + half, at.y + half),
            CHAMP_WIDEN_MAX,
        );
        let polylines = pen.polylines(&letter.to_string(), origin);
        gilded_letter(canvas, &polylines, pen.nib(), canvas.px(1.4), 0.62);
    }
}

/// Fit one letter into a field: **widen it, thin the pen, and say where to
/// set it** (§7.11).
///
/// Three things happen here and each of them is §7.11's.
///
/// **The measurement is the nib's track, not the advance width.** A letter
/// drawn by a broad pen is wider and taller than its skeleton by about a nib
/// on every side, plus its feet; on the great initial that is `0.165 × cap`
/// of overhang against a field margin of 11%, so fitting by advance width
/// leaves the letter touching its own frame on three sides — which is what
/// the first render of this port did
/// (`the_great_initial_does_not_touch_its_own_frame` is the test, and the
/// advance-width fit fails it).
///
/// **A letter narrower than its field is widened, and the pen is thinned by
/// the same factor** — §7.11's "widen the letter and thin the pen", which the
/// prototype had backwards (it *thickened* the pen as the letter widened).
/// The widening is measured from the ink rather than from the advance,
/// because the advance is what the prototype used and at this repertoire it
/// never fires: the narrowest uppercase letter is `I` at 14 font units, which
/// is exactly the threshold the prototype compared against, so its whole
/// widening mechanism was inert for every letter this plate can choose
/// (`the_great_initials_pen_thins_as_the_letter_widens` measures both).
///
/// **Everything about the hand is linear in `cap_px`** — the advances, the
/// tracking, the nib, the feet — so a trial draw measures the shape and one
/// multiplication fits it exactly. `field` is `(x0, y0, x1, y1)`, `widen_to`
/// bounds the widening, and the returned origin is the *baseline left* that
/// centres the ink.
#[must_use]
pub fn fit_letter(
    pen: Hand,
    letter: char,
    field: (f64, f64, f64, f64),
    widen_to: f64,
) -> (Hand, Point) {
    let (x0, y0, x1, y1) = field;
    let text = letter.to_string();
    let origin = Point::new(0.0, 0.0);
    let mut pen = pen;
    let centre = Point::new((x0 + x1) * 0.5, (y0 + y1) * 0.5);
    let measure = |pen: Hand| -> Option<(f64, f64, f64, f64)> {
        let polylines = pen.polylines(&text, origin);
        let path = font::nib::nib_path(&polylines, pen.nib())?;
        let bounds = path.bounds();
        Some((
            f64::from(bounds.left()),
            f64::from(bounds.top()),
            f64::from(bounds.right()),
            f64::from(bounds.bottom()),
        ))
    };
    let Some((left, top, right, bottom)) = measure(pen) else {
        return (pen, centre);
    };
    let (width, height) = (right - left, bottom - top);
    if width <= 0.0 || height <= 0.0 || (y1 - y0) <= 0.0 {
        return (pen, centre);
    }
    // How much narrower than its field the letter is, as drawn.
    let widen = (((x1 - x0) / (y1 - y0)) / (width / height)).clamp(1.0, widen_to.max(1.0));
    if widen > 1.0 {
        pen.condense *= widen;
        pen.nib_ratio /= widen;
    }
    let Some((left, top, right, bottom)) = measure(pen) else {
        return (pen, centre);
    };
    let (width, height) = (right - left, bottom - top);
    if width > 0.0 && height > 0.0 {
        pen.cap_px *= ((x1 - x0) / width).min((y1 - y0) / height);
    }
    let Some((left, top, right, bottom)) = measure(pen) else {
        return (pen, centre);
    };
    (
        pen,
        Point::new(
            centre.x - (left + right) * 0.5,
            centre.y - (top + bottom) * 0.5,
        ),
    )
}

/// The prototype's widening rule, kept as the control this module's own
/// claim rests on (see [`fit_letter`]).
///
/// It compares the letter's **advance** against 14 font units. The narrowest
/// uppercase letter in the repertoire is `I`, whose advance is exactly 14, so
/// this returns 1.0 for every letter the great initial, a champ or a
/// medallion can be given — the mechanism never fired.
#[must_use]
pub fn proto_fatten(letter: char, ceiling: f64) -> f64 {
    let natural = font::advance(letter).max(6.0);
    (14.0 / natural).clamp(1.0, ceiling)
}

/// How many white penwork sprays a champ carries, from its function's
/// `branch_count` (§7.11).
///
/// **The prototype's mapping was `clamp(3, 14)` on the raw count, and at the
/// shipped repertoire of subjects that is inert.** Measured over the four
/// fast fixtures and the three dogfood binaries, every champ function's
/// `branch_count` is either 0–2 or 47–475, so `clamp(3, 14)` answered
/// **exactly 3 on all four fixtures and exactly 14 on all three dogfood
/// subjects** and nothing else anywhere; and it answered the *same* number
/// for `cyclomatic` on all seven, so the two of §7.11's three champ
/// quantities were one.
///
/// That equality is the evidence, and it is what
/// `the_prototypes_champ_sprays_were_two_quantities_in_one` re-measures. The
/// [`super::Port::proto_champ_sprays`] switch is **not** — it compares the
/// shipped map against the prototype's and therefore moves pixels (0.10% on
/// the sparse fixture, 0.07% on `ls`, 0.05% on `kernel32.dll`), which is a
/// different quantity and was miscited as 0.00% in this PR's first round.
///
/// So the count is logarithmic, which is the same `log2(1 + n)` §7.11 puts on
/// the vine's stalks and for the same reason: a call graph's counts span
/// three orders of magnitude and a panel has room for about fifteen sprays.
/// Measured at the champs the corpus actually has: **3** on the two small
/// ELFs and the PE, **3–5** on the codegen fixture, **5** on the sparse one,
/// **12–15** on `ls`, **11–14** on `kernel32.dll` and **16** on `bat`.
#[must_use]
pub fn spray_count(branches: u32) -> usize {
    let spread = libm::round(1.5 * libm::log2(1.0 + f64::from(branches)));
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let spread = spread as usize;
    (3 + spread).clamp(MIN_SPRAYS, MAX_SPRAYS)
}

/// Fewest white penwork sprays a champ carries.
pub const MIN_SPRAYS: usize = 3;

/// Most it carries — a champ panel is two or three ruled lines tall.
pub const MAX_SPRAYS: usize = 18;

/// A champ initial: a small painted panel with a gold letter, one per book.
#[allow(clippy::too_many_arguments)]
pub fn champ_initial(
    canvas: &mut Canvas,
    at: Point,
    side: f64,
    champ: Champ,
    noise: LayerNoise,
    salt: u64,
    proto_sprays: bool,
) {
    let (x0, y0, x1, y1) = (at.x, at.y, at.x + side, at.y + side);
    // §7.11: "`instr_count` the ground colour".
    let ground = if champ.instructions % 2 == 0 {
        (ink::lapis(), ink::lapis_deep())
    } else {
        (ink::vermilion(), ink::vermilion_deep())
    };
    if let Some(path) = hand_rect(
        x0,
        y0,
        x1,
        y1,
        canvas.px(7.0),
        noise,
        salt * 71 + 9,
        canvas.px(0.9),
    ) {
        canvas.fill_path_shaded(
            &path,
            ink::ramp(x0, y0, x1, y1, ground.0, ground.1),
            FillRule::Winding,
            Transform::identity(),
        );
        canvas.stroke_path(&path, ink::iron_gall(), canvas.px(1.6));
    }
    // §7.11: "`branch_count` the number of white penwork sprays" — the sprays
    // a rubricator throws around a champ. The prototype counted them off
    // `cyclomatic`, which is the same quantity that already sets the height.
    let counted = if proto_sprays {
        champ.complexity
    } else {
        champ.branches
    };
    let sprays = if proto_sprays {
        (counted.min(14) as usize).max(3)
    } else {
        spray_count(counted)
    };
    for index in 0..sprays {
        #[allow(clippy::cast_precision_loss)]
        let t = (index as f64 + 0.5) / sprays as f64;
        let angle = turns(t) + noise.amplitude(salt * 13 + index as u64, 0.2);
        let inner = side * 0.30;
        let outer = side * (0.40 + 0.08 * noise.unit(salt * 17 + index as u64));
        let centre = Point::new((x0 + x1) * 0.5, (y0 + y1) * 0.5);
        let a = Point::new(
            centre.x + inner * libm::cos(angle),
            centre.y + inner * libm::sin(angle),
        );
        let b = Point::new(
            centre.x + outer * libm::cos(angle + 0.4),
            centre.y + outer * libm::sin(angle + 0.4),
        );
        if let Some(path) = polyline_path(&[a, b]) {
            canvas.stroke_path(&path, ink::fade(ink::white(), 0.55), canvas.px(1.0));
        }
    }
    let inset = side * CHAMP_MARGIN;
    let (pen, origin) = fit_letter(
        Hand {
            cap_px: side * 0.5,
            condense: 1.0,
            tracking: 0.0,
            facets: 20,
            nib_ratio: CHAMP_NIB_RATIO,
            pen_deg: 24.0,
            foot: 3.2,
            proto_feet: false,
        },
        champ.letter,
        (x0 + inset, y0 + inset, x1 - inset, y1 - inset),
        CHAMP_WIDEN_MAX,
    );
    let polylines = pen.polylines(&champ.letter.to_string(), origin);
    gilded_letter(
        canvas,
        &polylines,
        pen.nib(),
        canvas.px(1.8),
        noise.unit(salt * 19),
    );
}

/// The great initial: the most complex function in the binary given a whole
/// panel to itself.
///
/// §7.11: "complexity sets the panel's height in lines and the diaper's cell
/// size; **`instr_count` parity chooses diaper vs plaitwork**". The prototype
/// chose the ground by `cyclomatic` parity, i.e. by the same number that set
/// the height, so `instr_count` reached the page nowhere on this element.
#[allow(clippy::too_many_arguments)]
pub fn great_initial(
    canvas: &mut Canvas,
    letter: char,
    complexity: u32,
    instructions: u32,
    panel: (f64, f64, f64, f64),
    noise: LayerNoise,
    proto_pen: bool,
) {
    let (x0, y0, x1, y1) = panel;
    if x1 <= x0 || y1 <= y0 {
        return;
    }

    // A vermilion ground under everything, showing as a hairline reveal.
    if let Some(path) = hand_rect(
        x0 - canvas.px(4.0),
        y0 - canvas.px(4.0),
        x1 + canvas.px(4.0),
        y1 + canvas.px(4.0),
        canvas.px(10.0),
        noise,
        401,
        canvas.px(1.1),
    ) {
        canvas.fill_path(&path, ink::vermilion_deep());
        canvas.stroke_path(&path, ink::iron_gall(), canvas.px(1.6));
    }
    // Frame: gold band, dark fillets.
    if let Some(path) = hand_rect(x0, y0, x1, y1, canvas.px(10.0), noise, 402, canvas.px(1.0)) {
        leaf_path(canvas, &path, 0.42, canvas.px(1.8));
    }
    let band = canvas.px(16.0);
    let (ix0, iy0, ix1, iy1) = (x0 + band, y0 + band, x1 - band, y1 - band);
    if ix1 <= ix0 || iy1 <= iy0 {
        return;
    }
    if let Some(path) = hand_rect(
        ix0,
        iy0,
        ix1,
        iy1,
        canvas.px(10.0),
        noise,
        403,
        canvas.px(1.0),
    ) {
        canvas.fill_path_shaded(
            &path,
            ink::ramp(ix0, iy0, ix1, iy1, ink::lapis(), ink::lapis_deep()),
            FillRule::Winding,
            Transform::identity(),
        );
        canvas.stroke_path(&path, ink::iron_gall(), canvas.px(2.0));
    }

    // The field behind the letter: complexity sets the cell, `instr_count`
    // parity chooses the ornament.
    let cell = canvas.px(34.0 + 46.0 / (1.0 + f64::from(complexity) / 22.0));
    if instructions % 2 == 0 {
        diaper(
            canvas,
            ix0,
            iy0,
            ix1,
            iy1,
            cell,
            ink::mix(ink::gold(), ink::gold_lit(), 0.45),
            ink::mix(ink::gold_lit(), ink::gold(), 0.32),
        );
    } else {
        plaitwork(canvas, ix0, iy0, ix1, iy1, cell * 1.6, ink::gold());
    }

    // The letter itself, in gold, on the field.
    //
    // **The letter is fitted to the field, not to the panel.** A Lombardic
    // capital sits *in* its ground with the diaper showing round it; drawn at
    // the panel's own height it meets the gold frame on three sides and the
    // two read as one shape — which is what the first render of this port did
    // (the `L` on `/usr/bin/ls` merged into the frame at every corner). So the
    // cap is the largest that leaves [`FIELD_MARGIN`] of the field clear on
    // every side, in *both* axes, and the letter's own width decides it as
    // often as its height does.
    let inset_x = (ix1 - ix0) * FIELD_MARGIN;
    let inset_y = (iy1 - iy0) * FIELD_MARGIN;
    // The prototype's pen: widened by the *advance* rule and thickened rather
    // than thinned by it, which is §7.11's instruction reversed.
    let proto_widen = proto_fatten(letter, GREAT_WIDEN_MAX);
    let (pen, origin) = fit_letter(
        Hand {
            cap_px: (iy1 - iy0) * 0.5,
            condense: if proto_pen {
                (1.18 * proto_widen).min(1.7)
            } else {
                1.0
            },
            tracking: 0.0,
            facets: 34,
            nib_ratio: if proto_pen {
                0.132 * proto_widen
            } else {
                GREAT_NIB_RATIO
            },
            pen_deg: 22.0,
            foot: 3.4,
            proto_feet: false,
        },
        letter,
        (ix0 + inset_x, iy0 + inset_y, ix1 - inset_x, iy1 - inset_y),
        if proto_pen { 1.0 } else { GREAT_WIDEN_MAX },
    );
    let polylines = pen.polylines(&letter.to_string(), origin);
    gilded_letter(canvas, &polylines, pen.nib(), canvas.px(3.4), 0.5);
}

/// The lower margin: a grotesque, sized by the stretch of the file no function
/// ever claimed (§7.11's drollery).
pub fn drollery(canvas: &mut Canvas, share: f64, base_y: f64, leafing: Leafing) {
    let size = f64::from(canvas.size());
    let share = share.clamp(0.0, 1.0);
    let length = canvas.px(300.0 + 520.0 * share).min(size * 0.62);
    let start_x = size * 0.5 - length * 0.44;

    let steps = 72_usize;
    let mut spine = Vec::with_capacity(steps + 1);
    let mut halves = Vec::with_capacity(steps + 1);
    let amplitude = canvas.px(30.0);
    let girth = canvas.px(12.0 + 9.0 * share);
    for step in 0..=steps {
        #[allow(clippy::cast_precision_loss)]
        let t = step as f64 / steps as f64;
        let x = start_x + length * t;
        let y = base_y + amplitude * libm::sin(turns(t * 1.35) + 0.35) * (1.0 - 0.35 * t);
        spine.push(Point::new(x, y));
        halves.push(girth * (0.16 + 0.95 * libm::sin(core::f64::consts::PI * (0.06 + 0.92 * t))));
    }
    if let Some(path) = ribbon(&spine, &halves) {
        let bounds = path.bounds();
        canvas.fill_path_shaded(
            &path,
            ink::ramp(
                f64::from(bounds.left()),
                f64::from(bounds.top()),
                f64::from(bounds.right()),
                f64::from(bounds.bottom()),
                ink::lapis_pale(),
                ink::lapis_deep(),
            ),
            FillRule::Winding,
            Transform::identity(),
        );
        canvas.stroke_path(&path, ink::iron_gall(), canvas.px(1.8));
    }
    // Scales: overlapping gold arcs down the back.
    for step in (5..steps - 8).step_by(3) {
        let at = spine[step];
        let radius = halves[step] * 0.78;
        let arc = arc_points(at, radius, radians(200.0), radians(340.0));
        if let Some(path) = polyline_path(&arc) {
            canvas.stroke_path(&path, ink::fade(ink::gold_lit(), 0.62), canvas.px(1.1));
        }
    }
    // The head: a skull, jaws apart, drawn in local units and set on the end
    // of the neck.
    let head = spine[steps];
    let jaw = canvas.px(30.0);
    let facing = {
        let previous = spine[steps - 3];
        libm::atan2(head.y - previous.y, head.x - previous.x)
    };
    let (fc, fs) = (libm::cos(facing), libm::sin(facing));
    let put = |lx: f64, ly: f64| {
        Point::new(
            head.x + (lx * fc - ly * fs) * jaw,
            head.y + (lx * fs + ly * fc) * jaw,
        )
    };
    let upper_jaw = [
        (-1.05, -0.42),
        (-0.72, -0.86),
        (-0.10, -1.00),
        (0.55, -0.82),
        (1.28, -0.44),
        (1.44, -0.20),
        (0.72, -0.14),
        (0.05, -0.16),
        (-0.85, -0.06),
    ];
    let lower_jaw = [
        (-0.80, 0.06),
        (0.06, 0.10),
        (0.86, 0.40),
        (1.22, 0.62),
        (0.30, 0.62),
        (-0.60, 0.52),
    ];
    for (shape, light) in [(&upper_jaw[..], 0.0_f64), (&lower_jaw[..], 0.18)] {
        let points: Vec<Point> = shape.iter().map(|(lx, ly)| put(*lx, *ly)).collect();
        if let Some(path) = polygon_path(&points) {
            let bounds = path.bounds();
            canvas.fill_path_shaded(
                &path,
                ink::ramp(
                    f64::from(bounds.left()),
                    f64::from(bounds.top()),
                    f64::from(bounds.right()),
                    f64::from(bounds.bottom()),
                    ink::mix(ink::vermilion(), ink::white(), 0.18 + light),
                    ink::vermilion_deep(),
                ),
                FillRule::Winding,
                Transform::identity(),
            );
            canvas.stroke_path(&path, ink::iron_gall(), canvas.px(1.8));
        }
    }
    // Teeth.
    for tooth in 0..4_u64 {
        #[allow(clippy::cast_precision_loss)]
        let x = 0.20 + 0.28 * tooth as f64;
        if let Some(path) =
            polygon_path(&[put(x, -0.15), put(x + 0.11, -0.15), put(x + 0.055, 0.06)])
        {
            canvas.fill_path(&path, ink::white());
            canvas.stroke_path(&path, ink::iron_gall(), canvas.px(0.8));
        }
    }
    // Eye, with a brow.
    if let Some(path) = polygon_path(&[
        put(-0.42, -0.66),
        put(-0.18, -0.74),
        put(-0.06, -0.58),
        put(-0.30, -0.48),
    ]) {
        canvas.fill_path(&path, ink::gold_lit());
        canvas.stroke_path(&path, ink::iron_gall(), canvas.px(1.2));
    }
    if let Some(path) = polygon_path(&[
        put(-0.30, -0.62),
        put(-0.18, -0.66),
        put(-0.16, -0.56),
        put(-0.28, -0.53),
    ]) {
        canvas.fill_path(&path, ink::iron_gall());
    }
    // A crest of gold spines swept back over the skull.
    for spine_index in 0..4_u64 {
        #[allow(clippy::cast_precision_loss)]
        let t = spine_index as f64;
        if let Some(path) = polyline_path(&[
            put(-0.30 - 0.22 * t, -0.86),
            put(-0.55 - 0.26 * t, -1.42 + 0.13 * t),
        ]) {
            canvas.stroke_path(&path, ink::iron_gall(), canvas.px(4.2));
            canvas.stroke_path(&path, ink::gold(), canvas.px(2.4));
        }
    }
    // A tongue, curling out between the jaws.
    let tongue: Vec<Point> = (0..16_u64)
        .map(|step| {
            #[allow(clippy::cast_precision_loss)]
            let t = step as f64 / 15.0;
            let angle = radians(30.0 + 320.0 * t);
            let radius = 0.42 - 0.26 * t;
            put(
                1.05 + 0.55 * t + radius * libm::cos(angle),
                0.10 + radius * libm::sin(angle),
            )
        })
        .collect();
    if let Some(path) = polyline_path(&tongue) {
        canvas.stroke_path(&path, ink::iron_gall(), canvas.px(3.4));
        canvas.stroke_path(&path, ink::vermilion(), canvas.px(2.0));
    }

    // Foliate tail, running back toward the border.
    let tail = spine[0];
    for (degrees, length, girth, curl, lobes, body, tip) in [
        (
            198.0,
            96.0,
            19.0,
            -0.9,
            3.0,
            ink::vermilion_deep(),
            ink::vermilion(),
        ),
        (
            148.0,
            76.0,
            15.0,
            1.0,
            2.0,
            ink::gold_dark(),
            ink::gold_lit(),
        ),
        (
            232.0,
            70.0,
            13.0,
            -1.1,
            4.0,
            ink::lapis_deep(),
            ink::lapis_pale(),
        ),
    ] {
        acanthus(
            canvas,
            tail,
            radians(degrees),
            canvas.px(length),
            canvas.px(girth),
            curl,
            lobes,
            body,
            tip,
            leafing,
        );
    }
}
