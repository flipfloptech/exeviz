//! The authored palette, the pens and the lettering (design §7.10, §7.2.5).
//!
//! Palette provenance is **authored** — §7.2.5's list names this plate — and
//! the authoring is §7.10's own paragraph, which is a *tonal plan* rather than
//! a set of swatches:
//!
//! > near-black coast and lettering, sepia contours with a heavier index line
//! > every fifth, a genuinely blue-grey sea, a three-stop hypsometric ramp,
//! > province colour as a band inside each border. Without that decision the
//! > plate is structurally correct and visually dead — cream land, cream
//! > contours, grey-cream sea.
//!
//! So the palette is asserted as an *ordering* and not only as values:
//! `the_tonal_hierarchy_is_the_one_the_design_fixes` reads the lightnesses and
//! hues back and holds the five clauses of that sentence. A future re-proof
//! may move a swatch; it may not put the coast above the contour or turn the
//! sea grey.
//!
//! Every colour goes through [`Oklch`] and therefore through §7.4.2's
//! normative gamut mapper (chroma reduced by fixed 12-step bisection, never a
//! channel clip), and both identity degrees of freedom a per-plate palette has
//! are used: lane 1's ±6° hue nudge on every ink together, and the `"paper"`
//! layer's bounded ±0.01 C perturbation on the sheet alone.
//! `the_authored_palette_stays_in_gamut_at_every_nudge` sweeps all 25 nudges
//! against both bounds of the perturbation.
//!
//! # One rule holds the sheet together
//!
//! **Hairlines everywhere, weight only for the coast and the frame.** The
//! engraver's other habits are here too: letters tracked wide and set small,
//! water names leaning, and nothing filled that a line can describe.

use tiny_skia::{Color, LineCap, LineJoin, Path, PathBuilder, Stroke, StrokeDash};

use crate::canvas::{polyline_path, Canvas, Point};
use crate::font;
use crate::palette::{Oklch, CHROMA_JITTER};
use crate::seed::{LayerNoise, SketchParams};

// ---------------------------------------------------------------------------
// The authored palette (§7.2.5, §7.10's tonal plan)
// ---------------------------------------------------------------------------

/// The paper: a warm rag ground.
pub(super) const PAPER: Oklch = Oklch::new(0.9295, 0.0295, 87.5);

/// The halo a label clears for itself — the paper, a shade lighter and a
/// shade less saturated, so a name reads as *lifted off* the sheet rather than
/// as a patch of it.
pub(super) const HALO: Oklch = Oklch::new(0.9352, 0.0266, 87.9);

/// Outline black — coast, frame, settlements, lettering. Iron-gall brown-black
/// rather than neutral: a copperplate impression is never a true black, and a
/// neutral over a warm paper reads as toner.
pub(super) const INK: Oklch = Oklch::new(0.2750, 0.0186, 66.9);

/// A lighter black for secondary line work.
pub(super) const INK_SOFT: Oklch = Oklch::new(0.4097, 0.0277, 71.2);

/// Ordinary contour: sepia (§7.10).
pub(super) const CONTOUR: Oklch = Oklch::new(0.4783, 0.0751, 65.7);

/// Every fifth contour — the index line, darker and heavier (§7.10).
pub(super) const CONTOUR_INDEX: Oklch = Oklch::new(0.3691, 0.0612, 63.8);

/// Rivers, lakes and the water lines offshore.
pub(super) const WATER: Oklch = Oklch::new(0.4997, 0.0470, 233.6);

/// Deep-water line work, for the outermost offshore echoes.
pub(super) const WATER_SOFT: Oklch = Oklch::new(0.6827, 0.0326, 223.1);

/// Roads.
pub(super) const ROAD: Oklch = Oklch::new(0.3786, 0.0515, 51.6);

/// The single accent: vermilion, and it appears at the capital and on the
/// compass rose's north point and nowhere else.
pub(super) const ACCENT: Oklch = Oklch::new(0.4836, 0.1395, 32.3);

/// Shallow sea (§7.10's "genuinely blue-grey sea").
pub(super) const SEA: Oklch = Oklch::new(0.7967, 0.0185, 214.4);

/// Deep sea, offshore.
pub(super) const SEA_DEEP: Oklch = Oklch::new(0.7021, 0.0321, 232.7);

/// The hypsometric ramp's three stops (§7.10): sage in the wet lowlands, buff
/// on the uplands, bare paper on the tops.
pub(super) const HYPSO: [Oklch; 3] = [
    Oklch::new(0.8300, 0.0555, 114.4),
    Oklch::new(0.8649, 0.0665, 92.1),
    Oklch::new(0.9547, 0.0259, 92.4),
];

/// Every authored colour on the sheet, by name — what the gamut sweep and the
/// tonal-hierarchy test read, so a colour added without a name escapes
/// neither.
#[cfg(test)]
pub(super) const SWATCHES: [(&str, Oklch); 13] = [
    ("paper", PAPER),
    ("halo", HALO),
    ("ink", INK),
    ("ink_soft", INK_SOFT),
    ("contour", CONTOUR),
    ("contour_index", CONTOUR_INDEX),
    ("water", WATER),
    ("water_soft", WATER_SOFT),
    ("road", ROAD),
    ("accent", ACCENT),
    ("sea", SEA),
    ("sea_deep", SEA_DEEP),
    ("hypso_low", HYPSO[0]),
];

/// The sheet's resolved inks: the authored palette after lane 1's hue nudge
/// and the paper's chroma perturbation.
#[derive(Debug, Clone, Copy)]
pub(super) struct Inks {
    /// Outline black.
    pub(super) ink: Color,
    /// A lighter black.
    pub(super) ink_soft: Color,
    /// Ordinary contour.
    pub(super) contour: Color,
    /// Index contour.
    pub(super) contour_index: Color,
    /// Water line work.
    pub(super) water: Color,
    /// Deep-water line work.
    pub(super) water_soft: Color,
    /// Roads.
    pub(super) road: Color,
    /// The accent.
    pub(super) accent: Color,
    /// The label halo.
    pub(super) halo: Color,
    /// Shallow and deep sea, in linear sRGB fractions for the per-pixel pass.
    pub(super) sea: [f64; 3],
    /// Deep sea.
    pub(super) sea_deep: [f64; 3],
    /// The three hypsometric stops, likewise.
    pub(super) hypso: [[f64; 3]; 3],
    /// The paper as an sRGB fraction, for the washes that fade back to it.
    pub(super) paper_rgb: [f64; 3],
}

impl Inks {
    /// Resolve the palette for one render (§7.2.5's machinery).
    pub(super) fn resolve(params: SketchParams, noise: LayerNoise) -> Self {
        let nudge = params.hue_nudge_deg();
        // One draw, on the paper alone: two prints of one binary should differ
        // in the colour of the sheet, not in the colour of the lines.
        let jitter = noise.amplitude(0, CHROMA_JITTER);
        let paper = PAPER.rotate_hue(nudge).shift_chroma(jitter);
        let turn = |colour: Oklch| colour.rotate_hue(nudge);
        Inks {
            ink: turn(INK).to_color(),
            ink_soft: turn(INK_SOFT).to_color(),
            contour: turn(CONTOUR).to_color(),
            contour_index: turn(CONTOUR_INDEX).to_color(),
            water: turn(WATER).to_color(),
            water_soft: turn(WATER_SOFT).to_color(),
            road: turn(ROAD).to_color(),
            accent: turn(ACCENT).to_color(),
            halo: turn(HALO).to_color(),
            sea: fraction(turn(SEA)),
            sea_deep: fraction(turn(SEA_DEEP)),
            hypso: [
                fraction(turn(HYPSO[0])),
                fraction(turn(HYPSO[1])),
                fraction(turn(HYPSO[2])),
            ],
            paper_rgb: fraction(paper),
        }
    }

    /// An ink at partial coverage.
    pub(super) fn at(colour: Color, alpha: f64) -> Color {
        let mut out = colour;
        #[allow(clippy::cast_possible_truncation)]
        out.set_alpha(alpha.clamp(0.0, 1.0) as f32);
        out
    }
}

/// An Oklch colour as sRGB fractions in `[0, 1]`, through the normative gamut
/// mapper.
fn fraction(colour: Oklch) -> [f64; 3] {
    let rgb = colour.to_srgb8();
    [
        f64::from(rgb[0]) / 255.0,
        f64::from(rgb[1]) / 255.0,
        f64::from(rgb[2]) / 255.0,
    ]
}

// ---------------------------------------------------------------------------
// Pens
// ---------------------------------------------------------------------------

/// A stroke with round caps and joins — an engraver's line, which is a
/// burin's track and has no square ends.
pub(super) fn pen(width: f64) -> Stroke {
    Stroke {
        #[allow(clippy::cast_possible_truncation)]
        width: if width.is_finite() && width > 0.0 {
            width as f32
        } else {
            0.0
        },
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        miter_limit: 4.0,
        ..Stroke::default()
    }
}

/// A pecked (dashed) pen — ferry tracks, trade routes, sea lanes.
pub(super) fn pecked(width: f64, on: f64, off: f64) -> Stroke {
    let mut stroke = pen(width);
    #[allow(clippy::cast_possible_truncation)]
    {
        stroke.dash = StrokeDash::new(vec![on as f32, off as f32], 0.0);
    }
    stroke
}

/// A dot-dash pen — the classic administrative boundary (§7.10's province
/// borders).
pub(super) fn dot_dash(width: f64, unit: f64) -> Stroke {
    let mut stroke = pen(width);
    #[allow(clippy::cast_possible_truncation)]
    {
        stroke.dash = StrokeDash::new(
            vec![
                (unit * 3.4) as f32,
                (unit * 1.5) as f32,
                (unit * 0.35) as f32,
                (unit * 1.5) as f32,
            ],
            0.0,
        );
    }
    stroke
}

/// Stroke an **open** polyline in canvas coordinates.
///
/// §11.3.1: a shape that closes is stroked closed, and this one refuses a ring
/// through [`polyline_path`]'s own `debug_assert!`. The plate's closed shapes
/// go through [`stroke_ring`].
pub(super) fn stroke_points(canvas: &mut Canvas, points: &[Point], colour: Color, stroke: &Stroke) {
    if let Some(path) = polyline_path(points) {
        canvas.stroke_path_with_stroke(&path, colour, stroke);
    }
}

/// Stroke a **closed** ring in canvas coordinates (§11.3.1).
///
/// The ring's first point must be repeated as its last, which is what
/// [`crate::canvas::ring_path`] asserts; a contour that comes back from
/// marching squares closed is exactly that shape.
pub(super) fn stroke_ring(canvas: &mut Canvas, ring: &[Point], colour: Color, stroke: &Stroke) {
    if let Some(path) = crate::canvas::ring_path(ring) {
        canvas.stroke_path_with_stroke(&path, colour, stroke);
    }
}

/// A filled disc.
pub(super) fn disc(canvas: &mut Canvas, at: Point, radius: f64, colour: Color) {
    if let Some(path) = circle(at, radius) {
        canvas.fill_path(&path, colour);
    }
}

/// A stroked circle.
pub(super) fn ring(canvas: &mut Canvas, at: Point, radius: f64, colour: Color, width: f64) {
    if let Some(path) = circle(at, radius) {
        canvas.stroke_path_with_stroke(&path, colour, &pen(width));
    }
}

/// The path of a circle — tiny-skia's own, which is four conics and therefore
/// closed by construction.
pub(super) fn circle(at: Point, radius: f64) -> Option<Path> {
    if !(radius.is_finite() && radius > 0.0) {
        return None;
    }
    let mut builder = PathBuilder::new();
    #[allow(clippy::cast_possible_truncation)]
    builder.push_circle(at.x as f32, at.y as f32, radius as f32);
    builder.finish()
}

/// The two rails of a double line (a trunk road), offset by `gap / 2` on each
/// side of the centre line.
pub(super) fn rails(points: &[Point], gap: f64) -> (Vec<Point>, Vec<Point>) {
    let mut left = Vec::with_capacity(points.len());
    let mut right = Vec::with_capacity(points.len());
    for index in 0..points.len() {
        let previous = points[index.saturating_sub(1)];
        let next = points[(index + 1).min(points.len() - 1)];
        let dx = next.x - previous.x;
        let dy = next.y - previous.y;
        let norm = (dx * dx + dy * dy).sqrt();
        let (nx, ny) = if norm < 1e-9 {
            (0.0, 0.0)
        } else {
            (-dy / norm, dx / norm)
        };
        let point = points[index];
        left.push(Point::new(
            point.x + nx * gap * 0.5,
            point.y + ny * gap * 0.5,
        ));
        right.push(Point::new(
            point.x - nx * gap * 0.5,
            point.y - ny * gap * 0.5,
        ));
    }
    (left, right)
}

// ---------------------------------------------------------------------------
// Lettering
// ---------------------------------------------------------------------------

/// How a run of type is set.
///
/// Three properties on top of [`font`]'s own metrics, and each is an engraving
/// convention rather than a preference: **tracking**, because a map's names
/// are letter-spaced so they can be read across a field of contours;
/// **slant**, because water features lean; **weight**, because a name is cut
/// with a finer burin than a coastline.
///
/// This is the plate's typography and not the foundation's. The orrery sets
/// type straight through [`font::text_path`] and bends it glyph by glyph on an
/// arc; nothing is shared between the two but the glyph skeletons, which
/// already are. If a third plate wants tracking, §7.2.6's rule applies and it
/// moves to `font/` with a `FOUNDATION_VERSION` bump.
#[derive(Debug, Clone, Copy)]
pub(super) struct Type {
    /// Cap height in canvas pixels.
    pub(super) cap: f64,
    /// Extra space between characters, in pixels.
    pub(super) tracking: f64,
    /// Italic shear: `x += slant · height above baseline`.
    pub(super) slant: f64,
    /// Stroke width in pixels.
    pub(super) weight: f64,
}

impl Type {
    /// Roman, at a cap height.
    pub(super) fn roman(cap: f64) -> Self {
        Type {
            cap,
            tracking: cap * 0.10,
            slant: 0.0,
            weight: (cap * 0.085).max(0.5),
        }
    }

    /// Wide-tracked caps — provinces, the ocean note, the cartouche.
    pub(super) fn tracked(cap: f64, tracking: f64) -> Self {
        Type {
            tracking,
            ..Type::roman(cap)
        }
    }

    /// The same face, heavier.
    pub(super) fn with_weight(self, weight: f64) -> Self {
        Type { weight, ..self }
    }

    /// The same face, leaning — water names (§7.10's "italic,
    /// water-coloured").
    pub(super) fn with_slant(self, slant: f64) -> Self {
        Type { slant, ..self }
    }

    /// Width of `text` set in this face.
    pub(super) fn width(self, text: &str) -> f64 {
        let scale = font::scale_for(self.cap);
        let glyphs = text.chars().count();
        let advances: f64 = text.chars().map(|ch| font::advance(ch) * scale).sum();
        #[allow(clippy::cast_precision_loss)]
        {
            advances + self.tracking * (glyphs.saturating_sub(1)) as f64
        }
    }
}

/// Where `at` sits relative to the run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Align {
    /// `at` is the left end of the baseline.
    Left,
    /// `at` is the baseline's midpoint.
    Center,
    /// `at` is the right end of the baseline.
    Right,
}

/// The polylines of a run of type, baseline at `at`.
pub(super) fn text_polylines(text: &str, at: Point, style: Type, align: Align) -> Vec<Vec<Point>> {
    let width = style.width(text);
    let start_x = match align {
        Align::Left => at.x,
        Align::Center => at.x - width * 0.5,
        Align::Right => at.x - width,
    };
    let scale = font::scale_for(style.cap);
    let mut pen_x = start_x;
    let mut out = Vec::new();
    let mut buffer = [0_u8; 4];
    for ch in text.chars() {
        let glyph = ch.encode_utf8(&mut buffer);
        for polyline in font::text_polylines(glyph, Point::new(pen_x, at.y), style.cap) {
            let sheared: Vec<Point> = polyline
                .into_iter()
                .map(|point| Point::new(point.x + style.slant * (at.y - point.y), point.y))
                .collect();
            if sheared.len() >= 2 {
                out.push(sheared);
            }
        }
        pen_x += font::advance(ch) * scale + style.tracking;
    }
    out
}

/// Draw a run of type.
///
/// Glyph contours that close come back from [`font::text_polylines`] as rings
/// and are stroked as rings (§11.3.1, §7.4.1's 83 full-turn contours); the
/// rest are open runs.
pub(super) fn draw_text(
    canvas: &mut Canvas,
    text: &str,
    at: Point,
    style: Type,
    align: Align,
    colour: Color,
) {
    let stroke = pen(style.weight);
    for polyline in text_polylines(text, at, style, align) {
        stroke_run(canvas, &polyline, colour, &stroke);
    }
}

/// The paper a haloed name clears for itself: the colour, and how far outside
/// the glyph's own stroke it reaches.
#[derive(Debug, Clone, Copy)]
pub(super) struct Halo {
    /// The cleared ground's colour, usually the paper at some opacity.
    pub(super) colour: Color,
    /// Added to the type's stroke width, in canvas pixels.
    pub(super) width: f64,
}

/// Draw a run of type over a soft paper halo — the trick that lets a name sit
/// on top of contours and still be read.
pub(super) fn draw_text_haloed(
    canvas: &mut Canvas,
    text: &str,
    at: Point,
    style: Type,
    align: Align,
    colour: Color,
    halo: Halo,
) {
    let polylines = text_polylines(text, at, style, align);
    let wide = pen(style.weight + halo.width);
    for polyline in &polylines {
        stroke_run(canvas, polyline, halo.colour, &wide);
    }
    let stroke = pen(style.weight);
    for polyline in &polylines {
        stroke_run(canvas, polyline, colour, &stroke);
    }
}

/// The circle a run of type is bent along.
#[derive(Debug, Clone, Copy)]
pub(super) struct Arc {
    /// Centre of the circle, in canvas pixels.
    pub(super) centre: Point,
    /// Its radius.
    pub(super) radius: f64,
    /// Where the middle of the run sits, in radians.
    pub(super) mid_angle: f64,
    /// Do the letters stand off the circle outward or inward?
    pub(super) outward: bool,
}

/// Type bent along a circular arc: the baseline follows the circle, the
/// letters stand off it.
pub(super) fn text_arc_polylines(text: &str, arc: Arc, style: Type) -> Vec<Vec<Point>> {
    let Arc {
        centre,
        radius,
        mid_angle,
        outward,
    } = arc;
    if radius.abs() < 1.0 {
        return Vec::new();
    }
    let width = style.width(text);
    let scale = font::scale_for(style.cap);
    let mut pen_arc = -width * 0.5;
    let mut out = Vec::new();
    let mut buffer = [0_u8; 4];
    let lift = if outward { 1.0 } else { -1.0 };
    for ch in text.chars() {
        let glyph = ch.encode_utf8(&mut buffer);
        for polyline in font::text_polylines(glyph, Point::new(pen_arc, 0.0), style.cap) {
            let bent: Vec<Point> = polyline
                .into_iter()
                .map(|point| {
                    let above = -point.y;
                    let along = point.x + style.slant * above;
                    let angle = mid_angle + along / radius;
                    let r = radius + lift * above;
                    Point::new(
                        centre.x + r * libm::cos(angle),
                        centre.y + r * libm::sin(angle),
                    )
                })
                .collect();
            if bent.len() >= 2 {
                out.push(bent);
            }
        }
        pen_arc += font::advance(ch) * scale + style.tracking;
    }
    out
}

/// Draw type bent along an arc.
pub(super) fn draw_text_arc(canvas: &mut Canvas, text: &str, arc: Arc, style: Type, colour: Color) {
    let stroke = pen(style.weight);
    for polyline in text_arc_polylines(text, arc, style) {
        stroke_run(canvas, &polyline, colour, &stroke);
    }
}

/// Stroke one glyph run, closed or open as the run itself says (§11.3.1).
fn stroke_run(canvas: &mut Canvas, points: &[Point], colour: Color, stroke: &Stroke) {
    if crate::canvas::is_ring(points) {
        stroke_ring(canvas, points, colour, stroke);
    } else {
        stroke_points(canvas, points, colour, stroke);
    }
}

/// Upper-case an ASCII label without touching anything the font cannot draw.
pub(super) fn caps(text: &str) -> String {
    text.chars()
        .map(|ch| {
            if ch.is_ascii_lowercase() {
                ch.to_ascii_uppercase()
            } else {
                ch
            }
        })
        .collect()
}

/// `12,345` — grouped decimals, the way a cartouche sets a number.
pub(super) fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// A byte count as a map scale reads it: `512 B`, `64 KIB`, `2.0 MIB`.
pub(super) fn bytes_label(bytes: u64) -> String {
    #[allow(clippy::cast_precision_loss)]
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        let kib = bytes as f64 / 1024.0;
        if kib < 10.0 {
            format!("{kib:.1} KIB")
        } else {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            {
                format!("{} KIB", kib.round() as u64)
            }
        }
    } else {
        let mib = bytes as f64 / (1024.0 * 1024.0);
        if mib < 10.0 {
            format!("{mib:.1} MIB")
        } else {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            {
                format!("{} MIB", mib.round() as u64)
            }
        }
    }
}
