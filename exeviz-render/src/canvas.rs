//! The drawing surface and the geometry both plates share (design §7.1,
//! §7.2.2, §7.3.1, §7.4.5).
//!
//! [`Canvas`] is a thin, opinionated wrapper over `tiny_skia::Pixmap`: it
//! owns the square canvas, the `size / 2048` scale every §7 coordinate is
//! quoted against, and paints that are configured the same way every time
//! (`SourceOver`, anti-aliased).
//!
//! # What this type does and does not enforce
//!
//! `BlendMode::ColorDodge` and `ColorBurn` are the two modes §2.3 puts
//! off-limits — they are tiny-skia's only callers of the approximate
//! `recip_fast`, whose SSE, NEON and scalar forms disagree, so either one
//! would split the aarch64 golden from the x86_64 ones (§10.9). **The
//! enforcement is `scripts/lint-wall.sh`'s source scan, not this type.** No
//! method here takes a caller-built `Paint` — the blend mode is not a
//! parameter of this API — but plates live in this same crate, `tiny_skia` is
//! a direct dependency, and [`Canvas::pixmap_mut`] hands out the surface.
//! Convention plus a grep, then; a reviewer of PR 10 or PR 11 should read it
//! that way and not assume the type system is holding the line. (Worth saying
//! precisely: an earlier draft of this comment claimed the barrier *was*
//! structural, and review defeated it in two lines.)
//!
//! [`Layout`] owns the furniture-band arithmetic. The `0.90 · size` split of
//! §7.4.5 is normative and the tapestry's content square (§7.3.1) is derived
//! from it, so it lives in one place rather than in every plate that must
//! agree with it. [`Layout::content_rect`] is the same arithmetic answered for
//! any [`FurnitureMode`], and it is what §11.11.1's flatness metric measures
//! over — "the harness reads it from there rather than re-deriving it".
//!
//! Every angle in this module is in radians, measured counter-clockwise from
//! the positive x axis, and every `y` grows *downward* (canvas convention).
//! Trigonometry goes through `libm` (§10.11); `sqrt`, being IEEE-exact, does
//! not have to.

use tiny_skia::{
    BlendMode, Color, FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Rect, Shader,
    Stroke, Transform,
};

use crate::plate::{FurnitureMode, RenderError, RenderOpts};

/// τ = 2π, to `f64` precision. A literal rather than a computation: it is a
/// constant, and constants do not need a rounding argument.
pub const TAU: f64 = core::f64::consts::TAU;

/// Fraction of the canvas the plate content occupies when furniture is on
/// (§7.4.5). Normative: both plates' geometry is derived from it.
pub const FURNITURE_CONTENT_FRACTION: f64 = 0.90;

/// Tapestry content-square side as a fraction of the canvas with furniture
/// **off** (§7.3.1).
pub const FULL_BLEED_CONTENT_FRACTION: f64 = 0.97;

/// Inset applied to each edge of a full-bleed plate's canvas before the
/// flatness metric measures it (§11.11.1).
///
/// `FurnitureMode::Band` plates measure over their content rectangle above the
/// band; `Integral` and `None` plates have no band, so the metric takes the
/// whole canvas less 1.5% on every edge — enough to exclude a border or a
/// bleed without excluding composition.
pub const FLATNESS_INSET_FRACTION: f64 = 0.015;

/// Largest number of segments an arc is ever flattened into.
///
/// A cap rather than a tolerance loop: §10 mechanism 4 forbids
/// converge-until-epsilon, and a hostile radius must not turn into a
/// gigabyte of points.
pub const MAX_ARC_SEGMENTS: u32 = 4_096;

/// Flattening tolerance in pixels: the largest deviation an arc's polyline is
/// allowed from the true arc.
///
/// Output-defining and therefore normative, not a tuning knob: it fixes the
/// vertex count of every arc in the crate ([`arc_segments`]), and a change
/// moves pixels. `arc_flattening_is_pinned_to_the_documented_tolerance` holds
/// it.
pub const ARC_SAGITTA_PX: f64 = 0.1;

/// The stroke width that means "thinnest visible line" to tiny-skia, and what
/// [`Canvas::stroke`] falls back to for a degenerate width.
pub const HAIRLINE_WIDTH: f32 = 0.0;

/// A point in canvas pixels; `y` grows downward.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    /// Horizontal coordinate in pixels.
    pub x: f64,
    /// Vertical coordinate in pixels, growing downward.
    pub y: f64,
}

impl Point {
    /// A point.
    #[must_use]
    pub const fn new(x: f64, y: f64) -> Self {
        Point { x, y }
    }

    /// This point translated by `(dx, dy)`.
    #[must_use]
    pub fn offset(self, dx: f64, dy: f64) -> Self {
        Point::new(self.x + dx, self.y + dy)
    }

    /// Distance to `other`. `sqrt` of an exact sum of products — IEEE-exact
    /// throughout, which is why `hypot` is banned and this is not (§10.11).
    #[must_use]
    pub fn distance(self, other: Point) -> f64 {
        let dx = other.x - self.x;
        let dy = other.y - self.y;
        (dx * dx + dy * dy).sqrt()
    }

    /// As a tiny-skia coordinate pair.
    #[must_use]
    pub fn to_f32(self) -> (f32, f32) {
        (self.x as f32, self.y as f32)
    }
}

/// Degrees to radians — exact scaling by a constant, no libm needed.
#[must_use]
pub fn radians(degrees: f64) -> f64 {
    degrees * (TAU / 360.0)
}

/// Turns (as sketch lane 3 produces, §6.4) to radians.
#[must_use]
pub fn turns(turns: f64) -> f64 {
    turns * TAU
}

/// The point at `angle` and `radius` from `center` (§7.2's polar layout).
///
/// `libm::cos`/`libm::sin`, never the std methods: glibc has changed its
/// transcendental results between releases, and the golden set is shared
/// across three triples (§10.11).
#[must_use]
pub fn polar(center: Point, radius: f64, angle: f64) -> Point {
    Point::new(
        center.x + radius * libm::cos(angle),
        center.y + radius * libm::sin(angle),
    )
}

/// How many line segments an arc of this radius and sweep is flattened into.
///
/// A pure function of the two inputs with a hard cap: the segment count is
/// part of the output's definition, so two implementations that disagree here
/// draw different pixels. Derived from the sagitta of a chord —
/// `s ≈ r·θ²/8` — solved for the step that keeps `s ≤ 0.1 px`, then rounded
/// up. Only `sqrt`, `ceil` and exact arithmetic are involved.
#[must_use]
pub fn arc_segments(radius: f64, sweep: f64) -> u32 {
    let sweep = sweep.abs();
    if !(sweep.is_finite() && radius.is_finite()) || sweep <= 0.0 || radius <= 0.0 {
        return 1;
    }
    let step = (8.0 * ARC_SAGITTA_PX / radius).sqrt();
    if !step.is_finite() || step <= 0.0 {
        return MAX_ARC_SEGMENTS;
    }
    let count = (sweep / step).ceil();
    if count >= f64::from(MAX_ARC_SEGMENTS) {
        MAX_ARC_SEGMENTS
    } else if count < 1.0 {
        1
    } else {
        // 1 <= count < MAX_ARC_SEGMENTS, so the cast is exact.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        {
            count as u32
        }
    }
}

/// Points along an arc, inclusive of both ends (`segments + 1` points).
#[must_use]
pub fn arc_points(center: Point, radius: f64, start: f64, end: f64) -> Vec<Point> {
    arc_points_with(
        center,
        radius,
        start,
        end,
        arc_segments(radius, end - start),
    )
}

/// Points along an arc with an explicit segment count — for callers that need
/// two arcs to share vertices exactly.
#[must_use]
pub fn arc_points_with(
    center: Point,
    radius: f64,
    start: f64,
    end: f64,
    segments: u32,
) -> Vec<Point> {
    let segments = segments.clamp(1, MAX_ARC_SEGMENTS);
    let mut points = Vec::with_capacity(segments as usize + 1);
    let span = end - start;
    for step in 0..=segments {
        // Fraction first, then multiply: `start + span * (i / n)` has the
        // exact endpoints `start` and `start + span` at i = 0 and i = n.
        let fraction = f64::from(step) / f64::from(segments);
        points.push(polar(center, radius, start + span * fraction));
    }
    points
}

/// A path through `points`, open. `None` for fewer than two points, which is
/// what tiny-skia would reject anyway.
///
/// **Handing this a ring is the defect PR 14 and PR 14b were both about**, so
/// it is a `debug_assert!` here rather than a comment: the class is
/// unrepresentable in a test build, and the tree was already clean when the
/// assertion went in — 290 of 292 tests passed, and the two that did not were
/// the *tests' own* open-path controls, which now go through
/// `polyline_path_unchecked`, a `#[cfg(test)]` sibling of this function.
///
/// It is not a substitute for the structural knowledge `font::is_full_turn`
/// carries, and the two are complementary rather than redundant: this
/// assertion tests exact equality, so the stroke font's pre-PR-14b contours —
/// which missed closure by 1.4e-14 px at some sizes and hit it at others —
/// would have walked straight past it. A producer has to *mean* the closure;
/// this only catches the producer that meant it and then asked for the wrong
/// path.
#[must_use]
pub fn polyline_path(points: &[Point]) -> Option<tiny_skia::Path> {
    debug_assert!(
        !is_ring(points),
        "polyline_path was handed a closed ring — stroke it with ring_path, or its two ends \
         cap over each other where they meet"
    );
    open_path(points)
}

/// [`polyline_path`] without the ring check.
///
/// Exists for one purpose: a test that needs the *defective* rendering as a
/// control — "an open path through a ring" is what girih's border and the
/// stroke font used to draw, and a control that cannot be built is a control
/// that gets deleted. Not compiled into a shipping build.
#[cfg(test)]
#[must_use]
pub(crate) fn polyline_path_unchecked(points: &[Point]) -> Option<tiny_skia::Path> {
    open_path(points)
}

fn open_path(points: &[Point]) -> Option<tiny_skia::Path> {
    if points.len() < 2 {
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
    builder.finish()
}

/// A closed polygon through `points`.
#[must_use]
pub fn polygon_path(points: &[Point]) -> Option<tiny_skia::Path> {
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

/// Is this point run a **ring** — at least three distinct points, with the
/// first repeated exactly as the last?
///
/// The one definition of "closed" the crate strokes against, so a shape cannot
/// be a ring for [`ring_path`] and an open polyline for whatever decides to
/// call it. Exact equality rather than a tolerance: a producer that means to
/// close a contour can say so to the bit (the stroke font's full-turn arcs do,
/// [`font::text_polylines`](crate::font::text_polylines)), and a tolerance
/// would make closure a function of the size the shape happens to be drawn at.
#[must_use]
pub fn is_ring(points: &[Point]) -> bool {
    points.len() >= 4 && points[0] == points[points.len() - 1]
}

/// A **closed** path through a ring whose last point repeats its first.
///
/// Every closed shape the crate draws as *one contour* goes through here —
/// see the limitation below for the shapes that are not one contour — because
/// stroking a ring as an open polyline is a defect with a long tail: the two
/// ends meet at the ring's start point with caps instead of a join, which
/// leaves a half-covered pixel at exactly one corner. It was found in girih's border
/// octagram — the corner read rgb(154,153,147) against the band's
/// rgb(241,233,210) — and the same shape was in three more places in that
/// plate (the frame rules, the rosette rings, the strapwork's closed loops)
/// and in the stroke font, whose 83 full-turn contours were all stroked open
/// (§7.4.1). It was a plate-private helper until the font needed it, which is
/// §7.2.6's rule working as intended: shared code moves to the foundation with
/// a `FOUNDATION_VERSION` bump.
///
/// The `debug_assert` is the part that keeps it a class fix rather than five
/// instance fixes: a caller that hands over an *open* polyline is asking for
/// the wrong thing, and in a test build it hears about it. [`polyline_path`]
/// carries the mirror assertion, so neither mistake is representable.
///
/// # What this does not cover
///
/// A ring is **one contour**. A closed shape assembled from *several* strokes
/// meeting end to end is not one, and neither [`is_ring`] nor this helper can
/// see it: in the stroke font, `D` and `Ð` are closed circuits built from four
/// and five strokes. They stay that way deliberately — 45 of the 191 glyphs
/// join stroke to stroke at a junction and *every* one of them relies on two
/// round caps overlapping there, so welding the two that happen to close would
/// make those two the odd ones out. The measurement is in
/// [`font`](crate::font)'s module docs.
#[must_use]
pub fn ring_path(ring: &[Point]) -> Option<tiny_skia::Path> {
    debug_assert!(
        is_ring(ring),
        "ring_path wants a closed ring — first point repeated as the last"
    );
    if !is_ring(ring) {
        // A caller that got it wrong in a release build gets the open path it
        // asked for rather than a panic (§9.6).
        return polyline_path(ring);
    }
    polygon_path(&ring[..ring.len() - 1])
}

/// A closed annular sector — the shape every mandala ring band is made of
/// (§7.2.2).
///
/// Outer edge counter-clockwise from `start` to `end`, inner edge back again,
/// both flattened with [`arc_segments`].
#[must_use]
pub fn annular_sector_path(
    center: Point,
    inner_radius: f64,
    outer_radius: f64,
    start: f64,
    end: f64,
) -> Option<tiny_skia::Path> {
    let (inner, outer) = if inner_radius <= outer_radius {
        (inner_radius.max(0.0), outer_radius.max(0.0))
    } else {
        (outer_radius.max(0.0), inner_radius.max(0.0))
    };
    let segments = arc_segments(outer, end - start);
    let mut points = arc_points_with(center, outer, start, end, segments);
    if inner > 0.0 {
        points.extend(arc_points_with(center, inner, end, start, segments));
    } else {
        points.push(center);
    }
    polygon_path(&points)
}

/// Where the plate's content lives on the canvas, given the furniture band
/// (§7.4.5).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    size: f64,
    furniture: bool,
}

impl Layout {
    /// The layout for a render.
    #[must_use]
    pub fn new(opts: RenderOpts) -> Self {
        Layout {
            size: f64::from(opts.size),
            furniture: opts.furniture,
        }
    }

    /// Canvas edge in pixels.
    #[must_use]
    pub fn size(self) -> f64 {
        self.size
    }

    /// Is the furniture band drawn?
    #[must_use]
    pub fn has_furniture(self) -> bool {
        self.furniture
    }

    /// Height of the content region: `0.90 · size` with furniture, the whole
    /// canvas without (§7.4.5).
    #[must_use]
    pub fn content_height(self) -> f64 {
        if self.furniture {
            self.size * FURNITURE_CONTENT_FRACTION
        } else {
            self.size
        }
    }

    /// Top edge of the furniture band, or `None` when it is off (§7.4.5).
    #[must_use]
    pub fn band_top(self) -> Option<f64> {
        if self.furniture {
            Some(self.size * FURNITURE_CONTENT_FRACTION)
        } else {
            None
        }
    }

    /// The furniture band rectangle, or `None` when it is off.
    #[must_use]
    pub fn band_rect(self) -> Option<Rect> {
        let top = self.band_top()?;
        Rect::from_ltrb(0.0, top as f32, self.size as f32, self.size as f32)
    }

    /// The tapestry's content square as `(origin, side)` (§7.3.1).
    ///
    /// With furniture: side `0.90 · size`, horizontally centered, flush
    /// against the top of the band. Without: side `0.97 · size`, canvas
    /// centered.
    #[must_use]
    pub fn content_square(self) -> (Point, f64) {
        let side = if self.furniture {
            self.size * FURNITURE_CONTENT_FRACTION
        } else {
            self.size * FULL_BLEED_CONTENT_FRACTION
        };
        let x = (self.size - side) / 2.0;
        let y = if self.furniture {
            0.0
        } else {
            (self.size - side) / 2.0
        };
        (Point::new(x, y), side)
    }

    /// The rectangle §11.11.1's flatness metric measures over, for a plate
    /// with this [`FurnitureMode`].
    ///
    /// * `Band` — the plate's content rectangle above the band. That is the
    ///   content square of [`Layout::content_square`], which is what the one
    ///   `Band` plate actually fills; measuring the full width would count the
    ///   two background gutters §7.3.1 leaves beside it.
    /// * `Integral` and `None` — the whole canvas inset by
    ///   [`FLATNESS_INSET_FRACTION`] on each edge.
    ///
    /// The metric lives in one place because an unstated convention flips the
    /// verdict: measured on one tapestry render, the same plate gives 10.16
    /// under the 1.5% inset and 10.24 under its own `Band` square (§11.11.2).
    #[must_use]
    pub fn content_rect(self, mode: FurnitureMode) -> ContentRect {
        match mode {
            FurnitureMode::Band => {
                let (origin, side) = self.content_square();
                ContentRect {
                    x: origin.x,
                    y: origin.y,
                    width: side,
                    height: side,
                }
            }
            FurnitureMode::Integral | FurnitureMode::None => {
                let inset = self.size * FLATNESS_INSET_FRACTION;
                ContentRect {
                    x: inset,
                    y: inset,
                    width: (self.size - 2.0 * inset).max(0.0),
                    height: (self.size - 2.0 * inset).max(0.0),
                }
            }
        }
    }
}

/// An axis-aligned region of the canvas in pixels, `y` growing downward.
///
/// Returned by [`Layout::content_rect`]; the flatness harness (§11.11) walks
/// its whole-pixel interior.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContentRect {
    /// Left edge in canvas pixels.
    pub x: f64,
    /// Top edge in canvas pixels.
    pub y: f64,
    /// Width in canvas pixels.
    pub width: f64,
    /// Height in canvas pixels.
    pub height: f64,
}

impl ContentRect {
    /// The whole pixels this rectangle covers, as `(x0, y0, width, height)`
    /// clamped into a `size × size` canvas.
    ///
    /// Truncating rather than rounding on both edges, so the region can never
    /// include a pixel the rectangle only partly covers — a partly-covered
    /// pixel on the band's edge is the band's, and §11.11.1's metric may not
    /// measure furniture.
    #[must_use]
    pub fn pixels(self, size: u32) -> (u32, u32, u32, u32) {
        let clamp = |value: f64| -> f64 {
            if value.is_finite() {
                value.clamp(0.0, f64::from(size))
            } else {
                0.0
            }
        };
        let left = clamp(self.x).ceil();
        let top = clamp(self.y).ceil();
        let right = clamp(self.x + self.width).floor();
        let bottom = clamp(self.y + self.height).floor();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        {
            let x0 = left as u32;
            let y0 = top as u32;
            let width = (right - left).max(0.0) as u32;
            let height = (bottom - top).max(0.0) as u32;
            (x0, y0, width, height)
        }
    }
}

/// The drawing surface (§7.1).
#[derive(Debug)]
pub struct Canvas {
    pixmap: Pixmap,
    size: u32,
    scale: f64,
}

impl Canvas {
    /// A square canvas of `size` pixels.
    ///
    /// # Errors
    /// [`RenderError::Canvas`] if tiny-skia refuses the allocation. `size` is
    /// expected to have come through [`RenderOpts`], which clamps it to
    /// `[512, 8192]`.
    pub fn new(size: u32) -> Result<Self, RenderError> {
        let pixmap = Pixmap::new(size, size).ok_or(RenderError::Canvas {
            width: size,
            height: size,
        })?;
        Ok(Canvas {
            pixmap,
            size,
            scale: f64::from(size) / f64::from(crate::plate::REFERENCE_SIZE),
        })
    }

    /// The canvas a set of options asks for.
    ///
    /// # Errors
    /// As [`Canvas::new`].
    pub fn for_opts(opts: RenderOpts) -> Result<Self, RenderError> {
        Canvas::new(opts.size)
    }

    /// Canvas edge in pixels.
    #[must_use]
    pub fn size(&self) -> u32 {
        self.size
    }

    /// `size / 2048` (§7.1).
    #[must_use]
    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// A length quoted for the 2048² reference canvas, in this canvas's
    /// pixels.
    #[must_use]
    pub fn px(&self, at_reference_size: f64) -> f64 {
        at_reference_size * self.scale
    }

    /// Flood the whole canvas (§7.2.10 step 1, §7.3.9 step 1).
    pub fn fill(&mut self, color: Color) {
        self.pixmap.fill(color);
    }

    /// An anti-aliased `SourceOver` paint for `color`.
    ///
    /// Every drawing method here goes through this or
    /// [`Canvas::shaded_paint`], so `SourceOver` is what a plate gets unless
    /// it deliberately builds its own `Paint` and reaches past this type —
    /// which the lint wall, not the compiler, is what stops (module docs,
    /// §2.3).
    #[must_use]
    pub fn paint(color: Color) -> Paint<'static> {
        Canvas::shaded_paint(Shader::SolidColor(color))
    }

    /// An anti-aliased `SourceOver` paint for an arbitrary shader — a
    /// gradient, a pattern.
    ///
    /// The shader is the caller's; the blend mode is not, which is the point:
    /// this is how a plate gets a gradient without the API ever taking a
    /// `BlendMode` (§2.3).
    #[must_use]
    pub fn shaded_paint(shader: Shader<'_>) -> Paint<'_> {
        Paint {
            shader,
            blend_mode: BlendMode::SourceOver,
            anti_alias: true,
            ..Paint::default()
        }
    }

    /// A stroke of `width` pixels with round caps and joins — what stroked
    /// glyphs (§7.4.1) and hairline outlines (§7.3.6) want.
    ///
    /// A width that is not a positive finite number becomes
    /// [`HAIRLINE_WIDTH`], which is tiny-skia's own spelling of "thinnest
    /// visible line". That is a decision rather than a guard: a degenerate
    /// width can only come from degenerate `Features` arithmetic (a zero-size
    /// section, a NaN'd ratio), and drawing the mark thin is more truthful
    /// than dropping it silently — which is what an infinite width would
    /// otherwise do. The previous spelling,
    /// `width.max(f64::MIN_POSITIVE) as f32`, was a no-op: `2.2e-308`
    /// underflows to `0.0f32` anyway, and NaN passed straight through
    /// `f64::max`.
    #[must_use]
    pub fn stroke(width: f64) -> Stroke {
        let width = if width.is_finite() && width > 0.0 {
            width as f32
        } else {
            HAIRLINE_WIDTH
        };
        Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        }
    }

    /// Fill a path (non-zero winding).
    pub fn fill_path(&mut self, path: &tiny_skia::Path, color: Color) {
        let paint = Canvas::paint(color);
        self.pixmap
            .fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
    }

    /// Fill a path with an explicit shader, fill rule and transform.
    ///
    /// Takes a `Shader` rather than a `Paint` on purpose: the blend mode stays
    /// out of the caller's hands (§2.3).
    pub fn fill_path_shaded(
        &mut self,
        path: &tiny_skia::Path,
        shader: Shader<'_>,
        fill_rule: FillRule,
        transform: Transform,
    ) {
        let paint = Canvas::shaded_paint(shader);
        self.pixmap
            .fill_path(path, &paint, fill_rule, transform, None);
    }

    /// Stroke a path at `width` pixels.
    pub fn stroke_path(&mut self, path: &tiny_skia::Path, color: Color, width: f64) {
        let paint = Canvas::paint(color);
        let stroke = Canvas::stroke(width);
        self.pixmap
            .stroke_path(path, &paint, &stroke, Transform::identity(), None);
    }

    /// Stroke a path with a prepared [`Stroke`] — the form a caller that has
    /// already chosen caps, joins or a dash pattern wants.
    pub fn stroke_path_with_stroke(
        &mut self,
        path: &tiny_skia::Path,
        color: Color,
        stroke: &Stroke,
    ) {
        let paint = Canvas::paint(color);
        self.pixmap
            .stroke_path(path, &paint, stroke, Transform::identity(), None);
    }

    /// Stroke a path with an explicit shader, stroke and transform.
    ///
    /// As [`Canvas::fill_path_shaded`]: shader yes, blend mode no.
    pub fn stroke_path_shaded(
        &mut self,
        path: &tiny_skia::Path,
        shader: Shader<'_>,
        stroke: &Stroke,
        transform: Transform,
    ) {
        let paint = Canvas::shaded_paint(shader);
        self.pixmap
            .stroke_path(path, &paint, stroke, transform, None);
    }

    /// Fill an axis-aligned rectangle.
    pub fn fill_rect(&mut self, rect: Rect, color: Color) {
        let paint = Canvas::paint(color);
        self.pixmap
            .fill_rect(rect, &paint, Transform::identity(), None);
    }

    /// The pixmap, for encoding (§7.4.4).
    #[must_use]
    pub fn pixmap(&self) -> &Pixmap {
        &self.pixmap
    }

    /// The pixmap, for a plate that needs an operation this wrapper does not
    /// expose (`draw_pixmap`, a clip mask, …).
    ///
    /// **This is the escape hatch, and it is a real one**: everything §2.3
    /// forbids is reachable through it. Nothing in the type system prevents
    /// that; `scripts/lint-wall.sh` scanning crate sources for
    /// `ColorDodge`/`ColorBurn` is what does (module docs).
    pub fn pixmap_mut(&mut self) -> &mut Pixmap {
        &mut self.pixmap
    }

    /// Consume the canvas, yielding the pixmap a [`Plate`](crate::Plate)
    /// returns.
    #[must_use]
    pub fn into_pixmap(self) -> Pixmap {
        self.pixmap
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plate::RenderOpts;

    fn opts(size: u32, furniture: bool) -> RenderOpts {
        RenderOpts::new(size, furniture)
    }

    #[test]
    fn polar_places_the_cardinal_directions_where_expected() {
        let center = Point::new(100.0, 100.0);
        let east = polar(center, 10.0, 0.0);
        assert!((east.x - 110.0).abs() < 1e-12 && (east.y - 100.0).abs() < 1e-12);
        let south = polar(center, 10.0, TAU / 4.0);
        assert!((south.x - 100.0).abs() < 1e-9 && (south.y - 110.0).abs() < 1e-12);
        let west = polar(center, 10.0, TAU / 2.0);
        assert!((west.x - 90.0).abs() < 1e-12 && (west.y - 100.0).abs() < 1e-9);
    }

    #[test]
    fn arc_flattening_is_a_bounded_pure_function() {
        assert_eq!(arc_segments(100.0, TAU), arc_segments(100.0, -TAU));
        assert!(arc_segments(4000.0, TAU) > arc_segments(50.0, TAU));
        assert!(arc_segments(f64::MAX, TAU) <= MAX_ARC_SEGMENTS);
        // Degenerate inputs return a usable count instead of panicking.
        for radius in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!((1..=MAX_ARC_SEGMENTS).contains(&arc_segments(radius, TAU)));
        }
        for sweep in [0.0, f64::NAN, f64::INFINITY] {
            assert!((1..=MAX_ARC_SEGMENTS).contains(&arc_segments(10.0, sweep)));
        }
    }

    #[test]
    fn arc_points_hit_their_endpoints_exactly() {
        let center = Point::new(0.0, 0.0);
        let points = arc_points_with(center, 50.0, 0.25, 1.75, 8);
        assert_eq!(points.len(), 9);
        assert_eq!(points[0], polar(center, 50.0, 0.25));
        assert_eq!(points[8], polar(center, 50.0, 1.75));
    }

    #[test]
    fn tiny_paths_are_none_rather_than_a_panic() {
        assert!(polyline_path(&[]).is_none());
        assert!(polyline_path(&[Point::new(1.0, 1.0)]).is_none());
        assert!(polygon_path(&[Point::new(1.0, 1.0), Point::new(2.0, 2.0)]).is_none());
        assert!(polyline_path(&[Point::new(1.0, 1.0), Point::new(2.0, 2.0)]).is_some());
    }

    /// The promoted helper's own contract (PR 14b): a ring is stroked closed,
    /// an open run is not, and `is_ring` is the single predicate both answers
    /// come from.
    ///
    /// Mutated by replacing `ring_path`'s body with `open_path(ring)` — which
    /// is what girih's border, the rosette rings and the stroke font all did
    /// before the fix: the `closes(&ring)` assertion then fails with "the ring
    /// is not a closed path", because a `Close` verb is exactly what an open
    /// polyline does not have. (`polyline_path(ring)` is no longer a way to
    /// write that mutation — it trips its own assertion first, which is the
    /// point of having it.)
    #[test]
    fn a_ring_is_stroked_closed_and_an_open_run_is_not() {
        let square = [
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(10.0, 10.0),
            Point::new(0.0, 10.0),
            Point::new(0.0, 0.0),
        ];
        assert!(is_ring(&square));
        let ring = ring_path(&square).expect("a ring path");
        // The control is deliberately the defective rendering, so it goes
        // through the unchecked builder — `polyline_path` itself now refuses a
        // ring (`polyline_path_refuses_a_closed_ring`).
        let open = polyline_path_unchecked(&square).expect("an open path");
        let closes = |path: &tiny_skia::Path| {
            path.segments()
                .any(|segment| matches!(segment, tiny_skia::PathSegment::Close))
        };
        assert!(closes(&ring), "the ring is not a closed path");
        assert!(
            !closes(&open),
            "the control is not an open path, so the assertion above says nothing"
        );
        // The closure drops the repeated point rather than drawing a
        // zero-length final segment: four corners in, four corners out.
        assert_eq!(ring.len(), 5, "four points and a close");

        // …and `is_ring` is not satisfied by a run that merely comes back near
        // its start, or by one too short to enclose anything.
        assert!(!is_ring(&square[..4]));
        assert!(!is_ring(&[
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(0.0, 1e-18),
        ]));
        assert!(!is_ring(&[Point::new(0.0, 0.0), Point::new(0.0, 0.0)]));
    }

    /// `ring_path`'s contract is enforced by its `debug_assert!`, not merely
    /// documented — handing it an *open* polyline is a bug in the caller.
    ///
    /// A separate `#[should_panic]` test rather than a `catch_unwind` inside
    /// the test above, because that version swapped the **process-global**
    /// panic hook to silence the expected panic while seven other test threads
    /// were running, and a global hook swap can swallow or misattribute an
    /// unrelated test's panic. The harness already observes panics per test,
    /// thread-safely, so the right answer is to let it: no global state is
    /// touched here.
    ///
    /// `#[cfg(debug_assertions)]` because that is exactly when the assertion
    /// exists; a release build takes `ring_path`'s polyline fallback instead of
    /// aborting a render (§9.6), and this test correctly does not exist there.
    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "ring_path wants a closed ring")]
    fn ring_path_refuses_an_open_polyline() {
        let open = [
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(10.0, 10.0),
            Point::new(0.0, 10.0),
        ];
        let _ = ring_path(&open);
    }

    /// The mirror of [`ring_path`]'s assertion, and the reason the class is now
    /// unrepresentable rather than merely documented: a ring handed to
    /// `polyline_path` is the defect itself.
    ///
    /// Mutated by deleting the `debug_assert!` — this test then passes silently
    /// with an open path through a closed ring, which is exactly what girih's
    /// border drew before PR 14 and what the stroke font drew before PR 14b.
    /// Added to a tree that was already clean: with the assertion in and no
    /// other change, 290 of 292 unit tests passed and the two failures were the
    /// open-path controls above, not production paths.
    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "polyline_path was handed a closed ring")]
    fn polyline_path_refuses_a_closed_ring() {
        let square = [
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(10.0, 10.0),
            Point::new(0.0, 10.0),
            Point::new(0.0, 0.0),
        ];
        let _ = polyline_path(&square);
    }

    #[test]
    fn annular_sector_tolerates_swapped_radii_and_a_zero_hole() {
        let center = Point::new(10.0, 10.0);
        assert!(annular_sector_path(center, 8.0, 4.0, 0.0, 1.0).is_some());
        assert!(annular_sector_path(center, 0.0, 4.0, 0.0, 1.0).is_some());
        assert!(annular_sector_path(center, -3.0, 4.0, 0.0, 1.0).is_some());
    }

    #[test]
    fn furniture_layout_matches_the_normative_fractions() {
        let with = Layout::new(opts(2048, true));
        assert_eq!(
            with.content_height().to_bits(),
            (2048.0_f64 * 0.9).to_bits()
        );
        assert_eq!(with.band_top(), Some(2048.0 * 0.9));
        // §7.3.1: square of side 0.90·size, horizontally centered, flush top.
        let (origin, side) = with.content_square();
        assert_eq!(side.to_bits(), (2048.0_f64 * 0.9).to_bits());
        assert_eq!(origin.y.to_bits(), 0.0_f64.to_bits());
        assert_eq!(
            origin.x.to_bits(),
            ((2048.0_f64 - 2048.0 * 0.9) / 2.0).to_bits()
        );
    }

    #[test]
    fn full_bleed_layout_centers_on_the_canvas() {
        let without = Layout::new(opts(2048, false));
        assert_eq!(without.band_top(), None);
        assert!(without.band_rect().is_none());
        assert_eq!(without.content_height().to_bits(), 2048.0_f64.to_bits());
        let (origin, side) = without.content_square();
        assert_eq!(side.to_bits(), (2048.0_f64 * 0.97).to_bits());
        assert_eq!(origin.x.to_bits(), origin.y.to_bits());
    }

    #[test]
    fn the_flatness_regions_are_the_two_the_metric_defines() {
        // §11.11.1. `Band` measures the content square above the band;
        // `Integral`/`None` measure the canvas less 1.5% on each edge. Both
        // are exact fractions of the canvas, so these are bit comparisons.
        let banded = Layout::new(opts(2048, true)).content_rect(FurnitureMode::Band);
        let (origin, side) = Layout::new(opts(2048, true)).content_square();
        assert_eq!(banded.x.to_bits(), origin.x.to_bits());
        assert_eq!(banded.y.to_bits(), origin.y.to_bits());
        assert_eq!(banded.width.to_bits(), side.to_bits());
        assert_eq!(banded.height.to_bits(), side.to_bits());
        assert!(
            banded.y + banded.height <= Layout::new(opts(2048, true)).band_top().unwrap(),
            "the metric may not measure furniture"
        );

        for mode in [FurnitureMode::Integral, FurnitureMode::None] {
            let full = Layout::new(opts(2048, false)).content_rect(mode);
            assert_eq!(full.x.to_bits(), (2048.0_f64 * 0.015).to_bits());
            assert_eq!(full.width.to_bits(), (2048.0_f64 * 0.97).to_bits());
            assert_eq!(full.x.to_bits(), full.y.to_bits());
        }
        assert_eq!(FLATNESS_INSET_FRACTION.to_bits(), 0.015_f64.to_bits());
    }

    #[test]
    fn the_pixel_region_never_leaves_the_canvas() {
        let rect = Layout::new(opts(512, true)).content_rect(FurnitureMode::Band);
        let (x0, y0, w, h) = rect.pixels(512);
        assert!(x0 + w <= 512 && y0 + h <= 512);
        // 0.90 × 512 = 460.8, so the square is 460 whole pixels starting at
        // ceil(25.6) = 26 — and it stops short of the band at y = 460.8.
        assert_eq!((x0, y0), (26, 0));
        assert_eq!((w, h), (460, 460));

        // Degenerate rectangles answer with an empty region rather than
        // panicking or wrapping: hostile `Features` reach the layout.
        let empty = ContentRect {
            x: f64::NAN,
            y: -10.0,
            width: f64::INFINITY,
            height: -1.0,
        };
        let (_, _, w, h) = empty.pixels(512);
        assert_eq!(h, 0);
        assert!(w <= 512);
    }

    #[test]
    fn arc_flattening_is_pinned_to_the_documented_tolerance() {
        // ARC_SAGITTA_PX fixes the vertex count of every arc in the crate, so
        // it changes rendered bytes and belongs in a test rather than only in
        // a comment. At r = 1000 the 0.1 px bound gives a step of
        // sqrt(0.8/1000) rad, hence ceil(2π / 0.0282843) = 223 segments; at
        // 1.0 px it would be 71.
        assert_eq!(ARC_SAGITTA_PX.to_bits(), 0.1_f64.to_bits());
        assert_eq!(arc_segments(1000.0, TAU), 223);
        assert_eq!(arc_segments(10.0, TAU), 23);
        assert_eq!(MAX_ARC_SEGMENTS, 4_096);
    }

    #[test]
    fn degenerate_stroke_widths_become_a_hairline() {
        for width in [0.0, -5.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                Canvas::stroke(width).width.to_bits(),
                HAIRLINE_WIDTH.to_bits(),
                "width {width} should draw a hairline"
            );
        }
        assert_eq!(Canvas::stroke(2.5).width.to_bits(), 2.5_f32.to_bits());

        // And a hairline is a mark, not a dropped stroke — the reason an
        // infinite width is mapped rather than passed through.
        let mut canvas = Canvas::new(512).unwrap();
        canvas.fill(Color::from_rgba8(0, 0, 0, 255));
        let before = canvas.pixmap().data().to_vec();
        let path = polyline_path(&[Point::new(10.0, 10.0), Point::new(400.0, 300.0)]).unwrap();
        let stroke = Canvas::stroke(f64::INFINITY);
        canvas.stroke_path_with_stroke(&path, Color::from_rgba8(255, 255, 255, 255), &stroke);
        assert_ne!(before, canvas.pixmap().data());
    }

    #[test]
    fn paints_are_source_over_whichever_constructor_made_them() {
        // §2.3: the two banned blend modes are not reachable *through this
        // API*. The type system does not prevent a plate from building its own
        // Paint — the lint wall does (module docs).
        assert_eq!(
            Canvas::paint(Color::from_rgba8(1, 2, 3, 4)).blend_mode,
            BlendMode::SourceOver
        );
        assert_eq!(
            Canvas::shaded_paint(Shader::SolidColor(Color::from_rgba8(1, 2, 3, 4))).blend_mode,
            BlendMode::SourceOver
        );
    }

    #[test]
    fn canvas_scales_linearly_from_the_reference_size() {
        let canvas = Canvas::new(512).expect("512 is in range");
        assert_eq!(canvas.size(), 512);
        assert_eq!(canvas.scale().to_bits(), 0.25_f64.to_bits());
        assert_eq!(canvas.px(8.0).to_bits(), 2.0_f64.to_bits());
    }

    #[test]
    fn drawing_actually_marks_the_surface() {
        let mut canvas = Canvas::new(512).unwrap();
        canvas.fill(Color::from_rgba8(0, 0, 0, 255));
        let before = canvas.pixmap().data().to_vec();
        let path = polyline_path(&[Point::new(10.0, 10.0), Point::new(400.0, 300.0)]).unwrap();
        canvas.stroke_path(&path, Color::from_rgba8(255, 255, 255, 255), 3.0);
        assert_ne!(before, canvas.pixmap().data());
    }

    #[test]
    fn a_canvas_bigger_than_tiny_skia_allows_is_an_error_not_a_panic() {
        // tiny-skia caps pixmap dimensions; RenderOpts clamps long before
        // this, but the error path must exist rather than unwrap.
        let err = Canvas::new(u32::MAX).unwrap_err();
        assert!(matches!(err, RenderError::Canvas { .. }));
    }
}
