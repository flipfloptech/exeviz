//! The stroke font (design §7.4.1, Key Decision 13).
//!
//! **All text in exeviz is paths.** There is no font stack, no rasterizer, no
//! hinting, and therefore no platform variance in any glyph — a label is
//! exactly as deterministic as an arc, and a poster scales as geometry rather
//! than as a bitmap. The glyphs are single-stroke polylines and circular arcs
//! on a small integer grid, stroked through tiny-skia like any other path;
//! §2.3 notes that this routes through the transcendental-free quad path,
//! unlike cubics.
//!
//! # What this font is, precisely
//!
//! §7.4.1 calls for "an embedded Hershey stroke font (public domain)". What is
//! embedded here is an **original single-stroke font authored in the Hershey
//! simplex idiom** — same construction (one-stroke skeletons on an integer
//! grid, no outlines, no fills), same properties, our own coordinates. The
//! deviation is recorded where the rule lives, in **design §2.4.3**; the
//! shapes are not glyph-for-glyph identical to Dr Hershey's Roman Simplex, so
//! (a) nobody should read a rendered label as evidence about the original
//! data, and (b) swapping in the original tables later would move every pixel
//! of every label. That swap is therefore a *pre-golden* decision, exactly
//! like the palette freeze (§7.4.2, Resolved Question 2): free before PR 10
//! cuts its first goldens, a `PLATE_VERSION` bump for both plates afterwards.
//!
//! # Coverage is exactly the transliteration's repertoire
//!
//! [`ASCII_RANGE`] (`U+0020..=U+007E`) **and** [`LATIN1_RANGE`]
//! (`U+00A0..=U+00FF`) — 191 glyphs, which is precisely the set
//! [`transliterate_latin1`](crate::png::transliterate_latin1) can emit
//! (§7.4.4, §2.4.4). That equality is the point, not a coincidence: §7.4.4
//! promises "the same transliteration feeds the furniture filename line, so
//! metadata and artwork always agree", and a font that stopped at ASCII would
//! make it false — `café.dll` would be `café.dll` in the `tEXt` chunk and
//! `caf?.dll` on the poster, and §7.4.5's own `ELF64 x86_64 · 5,242,880
//! bytes` line would draw its `·` as a `?`. A test asserts the two sets are
//! equal in both directions, so neither can drift.
//!
//! The accented Latin-1 letters are composed: an ASCII base plus a diacritic
//! stroke run ([`Glyph::accent`]), which is why `À` and `A` are the same
//! skeleton and cannot come apart. Anything outside the two ranges never
//! reaches the font at all — the transliteration turns it into `?` first — but
//! [`glyph`] is still total and answers [`FALLBACK`] for it.
//!
//! # Metrics
//!
//! Font units are integers on a grid with the baseline at `y = 0` and `y`
//! growing **upward** (the drawing side flips it). Cap height is
//! [`CAP_HEIGHT`], x-height [`X_HEIGHT`], descender [`DESCENDER`], and
//! [`ASCENDER`] clears the accents that sit above a capital. A glyph's
//! advance includes its right side bearing; there is no kerning and no
//! tracking, because a label's width must be computable by a plate before it
//! decides whether the label fits (§7.2.7's greedy collision rule).

//! # Two pens over one repertoire
//!
//! [`nib`] adds the **broad-nib sweep** of §7.4.1: the same skeletons swept by
//! a flat pen edge instead of stroked with a round one, which is what a
//! medieval book hand is. It is a *renderer*, not a second font — one text
//! repertoire, one transliteration, two ways of putting it down — and
//! `every_glyph_in_the_repertoire_sweeps` holds the two pens to the same
//! coverage.

mod glyphs;
pub mod nib;

pub use nib::Nib;

use tiny_skia::{Path, Rect, Transform};

use crate::canvas::{arc_segments, radians, Point};

/// Baseline-to-cap-top distance, in font units.
pub const CAP_HEIGHT: f64 = 22.0;

/// Baseline-to-x-height distance, in font units.
pub const X_HEIGHT: f64 = 14.0;

/// Deepest descender, in font units (negative: below the baseline).
pub const DESCENDER: f64 = -8.0;

/// Tallest ascender, in font units — above the caps, clearing `/`, `|`, `{`
/// and the diacritics that sit over a capital (`Å`, `Ê`, `Ñ`).
pub const ASCENDER: f64 = 28.0;

/// Baseline-to-baseline distance for stacked lines, in font units.
pub const LINE_HEIGHT: f64 = 38.0;

/// What a character outside [`ASCII_RANGE`] and [`LATIN1_RANGE`] draws.
///
/// Reachable only by a caller that skips
/// [`transliterate_latin1`](crate::png::transliterate_latin1), which maps
/// everything outside those ranges to this character anyway (§7.4.4).
pub const FALLBACK: char = '?';

/// Printable ASCII, inclusive — the first half of the font's coverage.
pub const ASCII_RANGE: (char, char) = (' ', '~');

/// Printable Latin-1, inclusive — the second half (§2.4.4, §7.4.4).
pub const LATIN1_RANGE: (char, char) = ('\u{a0}', '\u{ff}');

/// Stroke width as a fraction of cap height — the weight the glyph skeletons
/// were drawn for.
pub const STROKE_WIDTH_RATIO: f64 = 1.0 / 11.0;

/// One pen movement of a glyph.
///
/// Arcs are stored rather than pre-flattened so that a glyph drawn at 8192²
/// is smooth and a glyph drawn at 512² is cheap, with the segment count a
/// documented pure function of radius and sweep ([`arc_segments`]) rather
/// than a property of the data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stroke {
    /// A connected run of line segments, in font units.
    Polyline(&'static [(i8, i8)]),
    /// An elliptical arc, angles in degrees, counter-clockwise in font space
    /// (`y` up). `start > end` draws clockwise.
    Arc {
        /// Center x, font units.
        cx: i8,
        /// Center y, font units.
        cy: i8,
        /// Horizontal radius, font units.
        rx: i8,
        /// Vertical radius, font units.
        ry: i8,
        /// Start angle, degrees.
        start_deg: i16,
        /// End angle, degrees.
        end_deg: i16,
    },
}

/// One character's skeleton and metrics.
///
/// Two stroke runs rather than one so the accented Latin-1 letters can be
/// *composed*: `À` is `A`'s [`base`](Glyph::base) with a grave in
/// [`accent`](Glyph::accent), sharing one skeleton, so the two can never drift
/// apart and the table stays a table rather than 40 near-copies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Glyph {
    /// Pen advance in font units, right side bearing included.
    pub advance: i16,
    /// The letter itself. Empty for the space and the no-break space.
    pub base: &'static [Stroke],
    /// The diacritic, if any — drawn after the base, in the same pen.
    pub accent: &'static [Stroke],
}

impl Glyph {
    /// Every pen movement, base first.
    pub fn strokes(&self) -> impl Iterator<Item = Stroke> + '_ {
        self.base.iter().copied().chain(self.accent.iter().copied())
    }

    /// Does this glyph draw anything at all?
    #[must_use]
    pub fn is_blank(&self) -> bool {
        self.base.is_empty() && self.accent.is_empty()
    }
}

/// The glyph for `ch`, or [`FALLBACK`]'s glyph when the font has none.
#[must_use]
pub fn glyph(ch: char) -> &'static Glyph {
    glyphs::lookup(ch)
        .unwrap_or_else(|| glyphs::lookup(FALLBACK).expect("the fallback glyph is always present"))
}

/// Does the font have a glyph for `ch`? (`false` ⇒ it draws [`FALLBACK`].)
#[must_use]
pub fn has_glyph(ch: char) -> bool {
    glyphs::lookup(ch).is_some()
}

/// Pen advance for `ch`, in font units.
#[must_use]
pub fn advance(ch: char) -> f64 {
    f64::from(glyph(ch).advance)
}

/// Width of `text` in font units — the sum of its advances.
///
/// Folded from `0.0` rather than summed with `Iterator::sum`, whose identity
/// for floats is `-0.0`: an empty label's width is `+0.0`, and a plate that
/// compares it against zero should not have to know that.
#[must_use]
pub fn text_width(text: &str) -> f64 {
    text.chars().fold(0.0, |width, ch| width + advance(ch))
}

/// Font units per pixel for a given cap height in pixels.
#[must_use]
pub fn scale_for(cap_px: f64) -> f64 {
    cap_px / CAP_HEIGHT
}

/// Width of `text` in pixels at a given cap height.
#[must_use]
pub fn text_width_px(text: &str, cap_px: f64) -> f64 {
    text_width(text) * scale_for(cap_px)
}

/// The stroke width glyphs at this cap height are drawn with (§7.4.1).
#[must_use]
pub fn stroke_width_px(cap_px: f64) -> f64 {
    cap_px * STROKE_WIDTH_RATIO
}

/// The box `text` occupies when set at `origin` (baseline left) — ascender to
/// descender, advance width.
///
/// This is the extent §7.2.7 and §7.3.7 test for overlap before placing a
/// label, so it is the *metric* box rather than the tight ink box: a label
/// that fits by ink but not by metrics would still collide with its neighbor's
/// side bearing.
#[must_use]
pub fn text_bounds(text: &str, origin: Point, cap_px: f64) -> Option<Rect> {
    let scale = scale_for(cap_px);
    let width = text_width(text) * scale;
    if !(width.is_finite() && width > 0.0) {
        return None;
    }
    let top = origin.y - ASCENDER * scale;
    let bottom = origin.y - DESCENDER * scale;
    Rect::from_ltrb(
        origin.x as f32,
        top as f32,
        (origin.x + width) as f32,
        bottom as f32,
    )
}

/// The polylines of `text` set at `origin` (baseline left), in canvas
/// coordinates.
///
/// Exposed alongside [`text_path`] because a plate may want to transform,
/// measure or bend the polylines itself — the mandala's rotated ring-5 labels
/// do (§7.2.7).
#[must_use]
pub fn text_polylines(text: &str, origin: Point, cap_px: f64) -> Vec<Vec<Point>> {
    let scale = scale_for(cap_px);
    let mut polylines = Vec::new();
    let mut pen_x = origin.x;
    for ch in text.chars() {
        let glyph = glyph(ch);
        for stroke in glyph.strokes() {
            let points = stroke_points(stroke, pen_x, origin.y, scale);
            if points.len() >= 2 {
                polylines.push(points);
            }
        }
        pen_x += f64::from(glyph.advance) * scale;
    }
    polylines
}

/// `text` as a single path, set at `origin` (baseline left).
///
/// `None` when nothing would be drawn — an empty string, or one made only of
/// spaces. Stroke it with [`Canvas::stroke`](crate::canvas::Canvas::stroke) at
/// [`stroke_width_px`].
#[must_use]
pub fn text_path(text: &str, origin: Point, cap_px: f64) -> Option<Path> {
    build_path(&text_polylines(text, origin, cap_px))
}

/// `text` as a path, then transformed — for rotated labels (§7.2.7).
///
/// The transform is applied to the finished path, so the glyph geometry is
/// identical to [`text_path`]'s before rotation.
#[must_use]
pub fn text_path_transformed(
    text: &str,
    origin: Point,
    cap_px: f64,
    transform: Transform,
) -> Option<Path> {
    text_path(text, origin, cap_px)?.transform(transform)
}

/// §7.2.7's label shape: middle-truncate `text` to `max_chars` characters with
/// an ellipsis.
///
/// Distinct from the schema's own name cap (§3.3), which is applied by
/// `exeviz-core` in bytes and carries a BLAKE3 digest because it must stay
/// injective. This one is a *display* truncation of an already-capped string:
/// it is allowed to be lossy, it counts characters rather than bytes because
/// the font advances per character, and it is a pure function of its input.
#[must_use]
pub fn middle_truncate(text: &str, max_chars: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_chars {
        return text.to_owned();
    }
    if max_chars <= 3 {
        return ".".repeat(max_chars);
    }
    let keep = max_chars - 3;
    let head = keep.div_ceil(2);
    let tail = keep - head;
    let mut out: String = chars[..head].iter().collect();
    out.push_str("...");
    out.extend(&chars[chars.len() - tail..]);
    out
}

/// One stroke's points in canvas space. Font `y` is up, canvas `y` is down.
fn stroke_points(stroke: Stroke, pen_x: f64, baseline_y: f64, scale: f64) -> Vec<Point> {
    let place = |x: f64, y: f64| Point::new(pen_x + x * scale, baseline_y - y * scale);
    match stroke {
        Stroke::Polyline(points) => points
            .iter()
            .map(|(x, y)| place(f64::from(*x), f64::from(*y)))
            .collect(),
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
            // Flattened by the same rule as every other arc in the crate, at
            // the radius it will actually be drawn at.
            let radius_px = rx.max(ry) * scale;
            let segments = arc_segments(radius_px, end - start);
            let mut points = Vec::with_capacity(segments as usize + 1);
            for step in 0..=segments {
                let fraction = f64::from(step) / f64::from(segments);
                let angle = start + (end - start) * fraction;
                points.push(place(
                    cx + rx * libm::cos(angle),
                    cy + ry * libm::sin(angle),
                ));
            }
            points
        }
    }
}

fn build_path(polylines: &[Vec<Point>]) -> Option<Path> {
    let mut builder = tiny_skia::PathBuilder::new();
    let mut drew = false;
    for polyline in polylines {
        for (index, point) in polyline.iter().enumerate() {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn covered() -> impl Iterator<Item = char> {
        (ASCII_RANGE.0 as u32..=ASCII_RANGE.1 as u32)
            .chain(LATIN1_RANGE.0 as u32..=LATIN1_RANGE.1 as u32)
            .filter_map(char::from_u32)
    }

    #[test]
    fn coverage_is_printable_ascii_plus_printable_latin1() {
        for ch in covered() {
            assert!(has_glyph(ch), "no glyph for {ch:?} (U+{:04X})", ch as u32);
        }
        assert_eq!(covered().count(), 191);
        // The boundaries, named: DEL and the C1 controls are *not* covered,
        // and the transliteration does not emit them (§2.4.4).
        assert!(has_glyph('~') && has_glyph('\u{a0}') && has_glyph('ÿ'));
        assert!(!has_glyph('\u{7f}') && !has_glyph('\u{9f}') && !has_glyph('\u{100}'));
    }

    #[test]
    fn the_latin1_letters_are_composed_from_their_ascii_bases() {
        // `À` is `A` plus a hat, structurally — so the two cannot drift and a
        // fix to `A` fixes six more letters.
        for (accented, base) in [
            ('À', 'A'),
            ('Á', 'A'),
            ('Â', 'A'),
            ('Ã', 'A'),
            ('Ä', 'A'),
            ('Å', 'A'),
            ('Ç', 'C'),
            ('È', 'E'),
            ('Ë', 'E'),
            ('Ñ', 'N'),
            ('Ö', 'O'),
            ('Ü', 'U'),
            ('Ý', 'Y'),
            ('á', 'a'),
            ('ç', 'c'),
            ('é', 'e'),
            ('ñ', 'n'),
            ('ö', 'o'),
            ('ü', 'u'),
            ('ÿ', 'y'),
        ] {
            assert_eq!(
                glyph(accented).base,
                glyph(base).base,
                "{accented:?} should reuse {base:?}'s skeleton"
            );
            assert!(
                !glyph(accented).accent.is_empty(),
                "{accented:?} lost its accent"
            );
            assert_eq!(
                glyph(accented).advance,
                glyph(base).advance,
                "an accent must not change the advance"
            );
        }
        // The dotted `i` is composed too — which is why `ì` can replace the
        // dot with a grave instead of stacking one on top of it.
        assert_eq!(glyph('ì').base, glyph('i').base);
        assert_ne!(glyph('ì').accent, glyph('i').accent);
    }

    #[test]
    fn unmapped_characters_fall_back_rather_than_panic() {
        for ch in [
            '\n',
            '\t',
            '\u{0}',
            '\u{7f}',
            '\u{85}',
            'Ā',
            '日',
            '\u{10FFFF}',
        ] {
            assert!(!has_glyph(ch), "{ch:?} should not be mapped");
            assert_eq!(glyph(ch), glyph(FALLBACK));
        }
    }

    #[test]
    fn glyph_geometry_stays_inside_its_declared_box() {
        // A glyph that draws outside its advance collides with its neighbor,
        // and a glyph that draws above the ascender or below the descender
        // escapes `text_bounds` — which is what the label collision rules of
        // §7.2.7 and §7.3.7 test against.
        for ch in covered() {
            let glyph = glyph(ch);
            assert!(glyph.advance > 0, "{ch:?} has no advance");
            for stroke in glyph.strokes() {
                let (min_x, max_x, min_y, max_y) = stroke_extent(stroke);
                assert!(
                    min_x >= -1.0 && max_x <= f64::from(glyph.advance) + 1.0,
                    "{ch:?} draws outside its advance: x in [{min_x}, {max_x}], advance {}",
                    glyph.advance
                );
                assert!(
                    min_y >= DESCENDER && max_y <= ASCENDER,
                    "{ch:?} draws outside the vertical box: y in [{min_y}, {max_y}]"
                );
            }
        }
    }

    fn stroke_extent(stroke: Stroke) -> (f64, f64, f64, f64) {
        match stroke {
            Stroke::Polyline(points) => points.iter().fold(
                (f64::MAX, f64::MIN, f64::MAX, f64::MIN),
                |(min_x, max_x, min_y, max_y), (x, y)| {
                    let (x, y) = (f64::from(*x), f64::from(*y));
                    (min_x.min(x), max_x.max(x), min_y.min(y), max_y.max(y))
                },
            ),
            Stroke::Arc {
                cx,
                cy,
                rx,
                ry,
                start_deg,
                end_deg,
            } => {
                // Sampled rather than taken from the full ellipse's box: half
                // the punctuation is a partial arc whose ink is nowhere near
                // its ellipse, and an over-estimate would make this check
                // vacuous where it matters.
                let (cx, cy) = (f64::from(cx), f64::from(cy));
                let (rx, ry) = (f64::from(rx), f64::from(ry));
                let start = radians(f64::from(start_deg));
                let end = radians(f64::from(end_deg));
                (0..=512).fold(
                    (f64::MAX, f64::MIN, f64::MAX, f64::MIN),
                    |(min_x, max_x, min_y, max_y), step| {
                        let angle = start + (end - start) * (f64::from(step) / 512.0);
                        let x = cx + rx * libm::cos(angle);
                        let y = cy + ry * libm::sin(angle);
                        (min_x.min(x), max_x.max(x), min_y.min(y), max_y.max(y))
                    },
                )
            }
        }
    }

    #[test]
    fn text_width_is_the_sum_of_advances() {
        assert_eq!(text_width("").to_bits(), 0.0_f64.to_bits());
        let expected = advance('A') + advance('b') + advance('1');
        assert_eq!(text_width("Ab1").to_bits(), expected.to_bits());
        // Width scales linearly and exactly with cap height.
        let at_22 = text_width_px("exeviz", 22.0);
        assert_eq!(at_22.to_bits(), text_width("exeviz").to_bits());
        assert_eq!(
            text_width_px("exeviz", 11.0).to_bits(),
            (at_22 / 2.0).to_bits()
        );
    }

    #[test]
    fn a_space_draws_nothing_but_advances() {
        assert!(glyph(' ').is_blank());
        assert!(
            glyph('\u{a0}').is_blank(),
            "no-break space draws nothing either"
        );
        assert!(advance(' ') > 0.0);
        assert_eq!(advance('\u{a0}').to_bits(), advance(' ').to_bits());
        assert!(text_path("   ", Point::new(0.0, 0.0), 20.0).is_none());
        assert!(text_path("", Point::new(0.0, 0.0), 20.0).is_none());
        assert!(text_path(" a ", Point::new(0.0, 0.0), 20.0).is_some());
    }

    #[test]
    fn text_paths_are_reproducible_and_scale_with_cap_height() {
        let origin = Point::new(12.0, 40.0);
        let first = text_path("exeviz 0.1.0", origin, 18.0).unwrap();
        let second = text_path("exeviz 0.1.0", origin, 18.0).unwrap();
        assert_eq!(first.len(), second.len());
        assert_eq!(first.bounds(), second.bounds());
        let bigger = text_path("exeviz 0.1.0", origin, 36.0).unwrap();
        assert!(bigger.bounds().width() > first.bounds().width());
    }

    #[test]
    fn glyphs_are_placed_left_to_right_from_the_baseline_origin() {
        let origin = Point::new(100.0, 200.0);
        let bounds = text_path("HH", origin, 22.0).unwrap().bounds();
        assert!(bounds.left() >= 99.0, "left edge at {}", bounds.left());
        assert!(
            f64::from(bounds.right()) <= 100.0 + text_width_px("HH", 22.0) + 1.0,
            "right edge at {}",
            bounds.right()
        );
        // Cap top is one cap height above the baseline, y growing downward.
        assert!((f64::from(bounds.top()) - (200.0 - 22.0)).abs() < 1.0);
        assert!((f64::from(bounds.bottom()) - 200.0).abs() < 1.0);
    }

    #[test]
    fn bounds_cover_the_metric_box() {
        let origin = Point::new(10.0, 100.0);
        let bounds = text_bounds("gjpqy", origin, 22.0).unwrap();
        assert_eq!(bounds.left().to_bits(), 10.0_f32.to_bits());
        assert!(f64::from(bounds.bottom()) >= 100.0 - DESCENDER - 0.01);
        assert!(f64::from(bounds.top()) <= 100.0 - ASCENDER + 0.01);
        assert!(text_bounds("", origin, 22.0).is_none());
    }

    #[test]
    fn rotation_moves_the_path_without_changing_its_shape() {
        let origin = Point::new(50.0, 50.0);
        let upright = text_path("lib!sym", origin, 16.0).unwrap();
        let rotated = text_path_transformed(
            "lib!sym",
            origin,
            16.0,
            Transform::from_rotate_at(90.0, 50.0, 50.0),
        )
        .unwrap();
        assert_eq!(upright.len(), rotated.len());
        assert_ne!(
            upright.bounds().left().to_bits(),
            rotated.bounds().left().to_bits()
        );
    }

    #[test]
    fn middle_truncation_is_the_label_shape() {
        assert_eq!(middle_truncate("short", 18), "short");
        // Head takes the odd character, matching `exeviz-core`'s own
        // middle truncation (§3.3) so the two read alike.
        assert_eq!(
            middle_truncate("libc.so.6!__libc_start_main", 18),
            "libc.so....rt_main"
        );
        assert_eq!(
            middle_truncate("libc.so.6!__libc_start_main", 18)
                .chars()
                .count(),
            18
        );
        assert_eq!(middle_truncate("abcdef", 6), "abcdef");
        assert_eq!(middle_truncate("abcdef", 5).chars().count(), 5);
        assert_eq!(middle_truncate("abcdef", 3), "...");
        assert_eq!(middle_truncate("abcdef", 0), "");
        // Character-counted, not byte-counted: a Latin-1 name must not be cut
        // mid-scalar (the font draws per character, §7.4.4 transliterates per
        // scalar).
        assert_eq!(middle_truncate("ééééééé", 5).chars().count(), 5);
    }

    #[test]
    fn hostile_sizes_do_not_panic() {
        let origin = Point::new(0.0, 0.0);
        for cap in [0.0, -4.0, f64::NAN, f64::INFINITY, 1e12] {
            let _ = text_path("exeviz", origin, cap);
            let _ = text_bounds("exeviz", origin, cap);
            let _ = text_width_px("exeviz", cap);
        }
    }
}
