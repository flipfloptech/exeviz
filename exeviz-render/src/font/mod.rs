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

//! # Closed contours, and the two glyphs that are closed but not contours
//!
//! A contour that sweeps a full 360° on its own is a **ring**: it is snapped
//! shut to the bit ([`text_polylines`]) and stroked closed through
//! [`ring_path`], so the place where it meets its own start is a join and not
//! two caps. There are 83 of them over the 191 glyphs —
//! every bowl, every dot, every diaeresis — and before PR 14b every one was
//! stroked open (§2.5's `FOUNDATION_VERSION` 2).
//!
//! **`D` and `Ð` are closed and are not rings, and that is deliberate.** Their
//! outlines are circuits assembled from four and five separate strokes meeting
//! end to end, so no per-contour test can see the closure; welding them would
//! have to happen at the junctions. The reason not to is that junctions are how
//! this font joins *everything*: 45 of the 191 glyphs have one (74 junction
//! points in all), and at each of them two round caps overlap. Measured at
//! girih's own 512² inscription size (cap 5.495 px, stroke 0.500 px — inside
//! tiny-skia's hairline regime, where caps are drawn as ink):
//!
//! * The ink above the shared top-left corner of `D`, `B`, `P` and `R` — all
//!   four are a stem `(0,0)-(0,22)` meeting an arm that starts at `(0,22)` — is
//!   **the same in all four**: 3 pixels, reaching 1.00 px above the corner
//!   (0.48 px at cap 21.979). `D`'s corners are not a special construction.
//! * Welding every junction would move 10 px in `D`, 10 in `Ð`, and also 19 in
//!   `B`, 12 in `P`, 12 in `R`, 4 in `h`, 4 in `n` — 239 px over the 44 glyphs
//!   an experimental welder could join. Welding *only* the two that close would
//!   change 2 of the 45 and leave the other 43 capped.
//!
//! So the limitation is recorded rather than fixed, and it is a limitation of
//! the *detector* as much as of the drawing: `is_ring` and `is_full_turn`
//! answer per contour, and a multi-stroke circuit is not one. Should a later plate want welded skeletons, that is a font-wide change
//! to how junctions are drawn, not two glyph fixes.
//!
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

use crate::canvas::{arc_segments, is_ring, polyline_path, radians, ring_path, Point};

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
///
/// A contour that is a **full turn on its own** — one arc sweeping 360°, which
/// is every bowl, dot and diaeresis in the table — comes back with its first
/// point repeated exactly as its last, so a caller can recognise it with
/// [`is_ring`] and stroke it through [`ring_path`] rather than capping the seam
/// twice; it is snapped shut for exactly that reason, at every size. **A shape
/// that closes across several strokes does not**: `D` and `Ð` are closed
/// circuits of four and five strokes and arrive here as four and five separate
/// open contours, joined by their overlapping caps like every other junction in
/// the font (module docs).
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

/// Does this arc sweep a whole turn — i.e. is it a **closed** contour?
///
/// Integer degrees subtracted in `i32`, so this is exact and is a property of
/// the glyph table rather than of the size the glyph is drawn at. That matters:
/// the alternative — asking whether the flattened endpoints coincide — answers
/// differently at different cap heights, because `sin(2π)` is `-2.4e-16` rather
/// than zero and the residue survives the scaling by some amounts and not
/// others. Measured over the 191-glyph repertoire, the flattened endpoints
/// coincide for 59 to 82 of the 83 full-turn contours depending on the cap
/// height *and* on where the line is set — the sweep is 360° for all 83 at
/// every size and every origin.
/// `a_full_turn_is_a_ring_at_every_size_and_nothing_else_is` re-measures both
/// numbers on every run.
///
/// **Public since PR 23**, and additive: the manuscript plate flattens the
/// same [`Stroke::Arc`]s at its own facet count (§7.11: "arcs faceted at 7
/// segments per turn"), so it cannot use [`text_polylines`] and would
/// otherwise need a second copy of this predicate — which §7.2.6 calls a
/// second answer. Exposing it moves no pixel in any plate, so it is not a
/// [`FOUNDATION_VERSION`](crate::FOUNDATION_VERSION) event (§2.5: a shared
/// change "that **can move a pixel** in more than one plate"), and §11.9
/// rule 3b would fail a bump with every pixel golden untouched. PR 14c set
/// the precedent with `CapReport`.
#[must_use]
pub fn is_full_turn(start_deg: i16, end_deg: i16) -> bool {
    (i32::from(end_deg) - i32::from(start_deg)).abs() == 360
}

/// One stroke's points in canvas space. Font `y` is up, canvas `y` is down.
///
/// A full-turn arc's last point is snapped to its first, bit for bit, so the
/// contour is a ring by [`is_ring`](crate::canvas::is_ring)'s definition and
/// [`build_path`] strokes it closed at every size.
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
            if is_full_turn(start_deg, end_deg) {
                // The arc closes on itself by construction, and the caller may
                // only see that if the two ends are the *same* point: the
                // computed last point misses the first by up to 1.4e-14 px
                // because `libm::sin(2π)` is `-2.4e-16`.
                let first = points.first().copied();
                if let (Some(first), Some(last)) = (first, points.last_mut()) {
                    *last = first;
                }
            }
            points
        }
    }
}

/// The glyph polylines as one path, each **closed** contour closed.
///
/// A ring stroked as an open polyline meets itself at its start point with two
/// caps instead of a join, which is the defect PR 14 found in girih's border
/// and PR 14b found here: 83 of the repertoire's contours are full-turn arcs —
/// every bowl, every dot, every diaeresis — and all of them were drawn open.
/// The test `closed_contours_are_stroked_closed_and_it_shows_in_the_pixels`
/// measures what that cost.
///
/// Shared with [`nib::skeleton_path`], which puts the same skeletons down as a
/// hairline pass and had the same defect.
pub(super) fn build_path(polylines: &[Vec<Point>]) -> Option<Path> {
    let mut builder = tiny_skia::PathBuilder::new();
    let mut drew = false;
    for polyline in polylines {
        let contour = if is_ring(polyline) {
            ring_path(polyline)
        } else {
            polyline_path(polyline)
        };
        if let Some(contour) = contour {
            builder.push_path(&contour);
            drew = true;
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

    // -----------------------------------------------------------------------
    // PR 14b: closed contours
    //
    // The renderer as it stood before the fix, kept in the suite as the
    // control (§11.8.1 rule 1) so every number quoted below is re-measured on
    // every run rather than remembered. It is `stroke_points` without the
    // full-turn snap, and `build_path` with every contour open — the two lines
    // the fix changed.
    // -----------------------------------------------------------------------

    fn unsnapped_stroke_points(
        stroke: Stroke,
        pen_x: f64,
        baseline_y: f64,
        scale: f64,
    ) -> Vec<Point> {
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
                let segments = arc_segments(rx.max(ry) * scale, end - start);
                (0..=segments)
                    .map(|step| {
                        let fraction = f64::from(step) / f64::from(segments);
                        let angle = start + (end - start) * fraction;
                        place(cx + rx * libm::cos(angle), cy + ry * libm::sin(angle))
                    })
                    .collect()
            }
        }
    }

    fn unsnapped_polylines(text: &str, origin: Point, cap_px: f64) -> Vec<Vec<Point>> {
        let scale = scale_for(cap_px);
        let mut polylines = Vec::new();
        let mut pen_x = origin.x;
        for ch in text.chars() {
            let glyph = glyph(ch);
            for stroke in glyph.strokes() {
                let points = unsnapped_stroke_points(stroke, pen_x, origin.y, scale);
                if points.len() >= 2 {
                    polylines.push(points);
                }
            }
            pen_x += f64::from(glyph.advance) * scale;
        }
        polylines
    }

    /// The pre-fix `build_path`: every contour open, whatever it is.
    fn open_of(polylines: &[Vec<Point>]) -> Option<Path> {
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

    /// The whole pre-fix renderer: unsnapped points, every contour open.
    fn open_text_path(text: &str, origin: Point, cap_px: f64) -> Option<Path> {
        open_of(&unsnapped_polylines(text, origin, cap_px))
    }

    /// Full-turn arcs in a glyph, straight off the table.
    fn full_turns(ch: char) -> usize {
        glyph(ch)
            .strokes()
            .filter(|stroke| match stroke {
                Stroke::Arc {
                    start_deg, end_deg, ..
                } => is_full_turn(*start_deg, *end_deg),
                Stroke::Polyline(_) => false,
            })
            .count()
    }

    fn closes(path: &Path) -> usize {
        path.segments()
            .filter(|segment| matches!(segment, tiny_skia::PathSegment::Close))
            .count()
    }

    /// **Closure is a property of the glyph, not of the size it is set at.**
    ///
    /// Every full-turn arc in the table — 83 contours over the 191-glyph
    /// repertoire, every bowl, dot, diaeresis and degree sign — comes back
    /// from [`text_polylines`] as a ring by [`is_ring`]'s definition, and
    /// nothing else does.
    ///
    /// The control is the pre-fix `stroke_points`, and it is the mutation:
    /// without the snap, `libm::sin(2π) = -2.4e-16` leaves the last point up to
    /// 1.4e-14 px off the first, and whether that residue survives the scaling
    /// and the subtraction from the baseline depends on the cap height *and* on
    /// where the line is set. Over this sweep the control closes 59 to 82 of
    /// the 83 — 59 at cap 30 px on the pixel grid, 82 at cap 40 px off it, 71
    /// at girih's own 5.495 px — so a per-size check would have called the fix
    /// complete at one size and broken at the next. The run prints its worst,
    /// re-measured rather than remembered.
    ///
    /// Domain: cap ≥ 2 px. Below that a 1-unit dot flattens to two segments
    /// (`ARC_SAGITTA_PX`), and three points cannot enclose anything.
    #[test]
    fn a_full_turn_is_a_ring_at_every_size_and_nothing_else_is() {
        let expected: usize = covered().map(full_turns).sum();
        assert_eq!(expected, 83, "the table's full-turn contour count moved");

        let mut control_worst = usize::MAX;
        let mut control_best = 0;
        let mut control_at = 0.0_f64;
        for cap in [
            2.0_f64, 4.0, 5.495, 8.0, 12.0, 16.0, 21.979, 30.0, 40.0, 96.0, 240.0,
        ] {
            // Two origins: one on the pixel grid, one off it. The snap makes
            // the answer independent of both.
            for origin in [
                Point::new(0.0, cap * 2.0),
                Point::new(13.37, cap * 3.1 + 0.5),
            ] {
                let mut rings = 0;
                for ch in covered() {
                    let contours = text_polylines(&ch.to_string(), origin, cap);
                    let here = contours.iter().filter(|points| is_ring(points)).count();
                    assert_eq!(
                        here,
                        full_turns(ch),
                        "{ch:?} at cap {cap} from {origin:?}: {here} ring contours for \
                         {} full-turn arcs",
                        full_turns(ch)
                    );
                    rings += here;
                }
                assert_eq!(rings, expected, "cap {cap} from {origin:?}");

                let control: usize = covered()
                    .map(|ch| {
                        unsnapped_polylines(&ch.to_string(), origin, cap)
                            .iter()
                            .filter(|points| is_ring(points))
                            .count()
                    })
                    .sum();
                control_best = control_best.max(control);
                if control < control_worst {
                    control_worst = control;
                    control_at = cap;
                }
            }
        }
        eprintln!(
            "font closure: {expected} rings at every swept cap height and origin; the pre-fix \
             control manages {control_worst}\u{2013}{control_best} of {expected}, worst at cap \
             {control_at} px"
        );
        assert!(
            control_worst < expected,
            "the control closed all {expected} contours too, so this test is measuring nothing"
        );
    }

    /// **The defect, in pixels.** A ring stroked open meets itself at its
    /// start point with two caps where a join belongs.
    ///
    /// The metric is a direct measurement rather than a golden: a glyph dot is
    /// a handful of pixels, and a 512² plate golden cannot tell "the seam
    /// moved" from "the plate moved". Three things are asserted — that the path
    /// carries one `Close` verb per ring and the control carries none, that
    /// closing a contour *changes pixels* wherever the metric has signal, and
    /// that the pixels which change belong to the closed contours and to
    /// nothing else on the line.
    ///
    /// Size decides how visible the defect is, which is worth stating because
    /// it is why the shipping range is swept rather than sampled: tiny-skia
    /// renders an anti-aliased stroke of one device pixel or less as an
    /// alpha-modulated hairline (`treat_as_hairline` in its `painter.rs`), and
    /// a hairline puts its caps down as ink. Below that threshold the seam is a
    /// blot and the whole ring re-rasterises around it — over this sweep, 940
    /// pixels move and the farthest sits 4.27 px from the seam it belongs to,
    /// on a ring 7 px across. Above it, the two renderings differ by 7 pixels
    /// in total. Both numbers are printed on every run.
    ///
    /// So the localisation asserted is the one that is true at both ends and
    /// still says something: every pixel that moves is within half a stroke
    /// (never less than the hairline's one pixel) plus 2 px **of the closed
    /// contour's own ink** — measured worst case 1.73 px. Nothing else on the
    /// line moves, which is the claim a fix that closed *every* contour, ring
    /// or not, would fail.
    ///
    /// The shipping range is inside the sweep: girih's inscription sets its
    /// 109-character line at cap 5.495 px (stroke 0.500 px) at 512² and cap
    /// 21.979 px (stroke 1.998 px) at 2048² — one either side of the hairline
    /// threshold. In a whole render the fix moves 235 of 262,144 pixels at 512²
    /// and 1 of 4,194,304 at 2048² (`elf64-x86_64-pie-unstripped`, girih), all
    /// of them in the inscription band.
    ///
    /// Mutation, re-run against this tree rather than remembered. Revert
    /// [`build_path`] to the open form kept here as `open_text_path` and
    /// `polyline_path`'s own assertion fires before the test does — "polyline
    /// path was handed a closed ring"; route the revert through
    /// `polyline_path_unchecked` to get past it and the `Close`-verb assertion
    /// fails with "0 closed contours for 10 rings" on the girih line at cap
    /// 5.495 px. Close *every* contour instead of only the rings and the same
    /// assertion fails the other way, at **33 for 10**; silence it and the
    /// localisation assertion is what catches that one, at 8.02 px from the
    /// nearest ring — the open strokes it wrongly shut. Both halves of this
    /// test therefore have teeth, which is the thing that had to be checked
    /// rather than assumed.
    #[test]
    fn closed_contours_are_stroked_closed_and_it_shows_in_the_pixels() {
        // A line of the shape girih inscribes, plus the glyphs whose whole ink
        // is a ring or nearly so.
        let samples = [
            "\u{b7} girih v1 \u{b7} exeviz 0.1.0",
            "o",
            "8",
            ":",
            "i",
            "%",
            "\u{d6}",
        ];
        let mut hairline_total = 0;
        let mut thick_total = 0;
        let (mut worst_seam, mut worst_ink) = (0.0_f64, 0.0_f64);
        for cap in [5.495_f64, 8.0, 11.0, 16.0, 21.979, 40.0] {
            let width = stroke_width_px(cap);
            for phase in [0.0_f64, 0.37, 0.71] {
                let origin = Point::new(6.0 + phase, cap * 2.0 + phase);
                for text in samples {
                    let rings: Vec<Vec<Point>> = text_polylines(text, origin, cap)
                        .into_iter()
                        .filter(|points| is_ring(points))
                        .collect();
                    assert!(!rings.is_empty(), "{text:?} has no ring to close");
                    let fixed = text_path(text, origin, cap).expect("a path");
                    let control = open_text_path(text, origin, cap).expect("a path");
                    assert_eq!(
                        closes(&fixed),
                        rings.len(),
                        "{text:?} at cap {cap}: {} closed contours for {} rings",
                        closes(&fixed),
                        rings.len()
                    );
                    assert_eq!(
                        closes(&control),
                        0,
                        "the control is not the open renderer, so the assertion above says nothing"
                    );

                    let size = (cap * 3.0 + text_width_px(text, cap)) as u32 + 12;
                    let moved = differing_pixels(&fixed, &control, size, width);
                    if width <= 1.0 {
                        assert!(
                            !moved.is_empty(),
                            "{text:?} at cap {cap} (stroke {width:.3} px, a tiny-skia hairline): \
                             closing {} contour(s) changed no pixel",
                            rings.len()
                        );
                        hairline_total += moved.len();
                    } else {
                        thick_total += moved.len();
                    }
                    // Half a stroke — never less than the one-pixel hairline
                    // tiny-skia falls back to — plus 2 px of anti-aliasing
                    // skirt, measured from the ring's own vertices.
                    let allowed = width.max(1.0) / 2.0 + 2.0;
                    for (x, y) in moved {
                        let centre = Point::new(f64::from(x) + 0.5, f64::from(y) + 0.5);
                        let to_ink = rings
                            .iter()
                            .flat_map(|ring| ring.iter())
                            .map(|vertex| vertex.distance(centre))
                            .fold(f64::INFINITY, f64::min);
                        let to_seam = rings
                            .iter()
                            .map(|ring| ring[0].distance(centre))
                            .fold(f64::INFINITY, f64::min);
                        worst_ink = worst_ink.max(to_ink);
                        worst_seam = worst_seam.max(to_seam);
                        assert!(
                            to_ink <= allowed,
                            "{text:?} at cap {cap}: pixel ({x}, {y}) moved {to_ink:.2} px from the \
                             nearest closed contour, further than half a stroke plus 2 px \
                             ({allowed:.2}) — the fix is touching ink that is not a ring"
                        );
                    }
                }
            }
        }
        eprintln!(
            "font seams: {hairline_total} pixels move where the stroke is a tiny-skia hairline \
             (\u{2264} 1 px), {thick_total} where it is not; the farthest sits {worst_ink:.2} px \
             from the closed contour it belongs to and {worst_seam:.2} px from its seam"
        );
        assert!(
            hairline_total > 100,
            "only {hairline_total} pixels moved in the hairline regime"
        );
    }

    /// **Which half of the fix moves the pixels.** Snapping a full turn shut
    /// moves none; closing the contour moves all of them.
    ///
    /// Worth its own test because the two changes are easy to confuse and the
    /// snap is the one that looks alarming — it edits a rendered coordinate.
    /// It does not edit it by anything: `libm::sin(2π)` is `-2.4e-16`, so the
    /// last point misses the first by at most 1.4e-14 px, which is 12 orders of
    /// magnitude below an `f32` coordinate's resolution at these sizes. Over
    /// the sweep below — 126 renders — the snapped-but-open path and the
    /// pre-fix path are byte-identical pixmaps.
    ///
    /// Mutation: snap the *first* point to the last rather than the last to the
    /// first and this still passes, correctly (it is the same 1.4e-14); snap to
    /// a visibly different point — `Point::new(first.x + 0.5, first.y)` — and
    /// it fails with a pixmap difference on the first sample.
    #[test]
    fn snapping_a_full_turn_shut_moves_no_pixel_by_itself() {
        let samples = [
            "\u{b7} girih v1 \u{b7} exeviz 0.1.0",
            "o",
            "8",
            ":",
            "i",
            "%",
            "\u{d6}",
        ];
        let mut compared = 0;
        for cap in [5.495_f64, 8.0, 11.0, 16.0, 21.979, 40.0] {
            let width = stroke_width_px(cap);
            for phase in [0.0_f64, 0.37, 0.71] {
                let origin = Point::new(6.0 + phase, cap * 2.0 + phase);
                for text in samples {
                    let size = (cap * 3.0 + text_width_px(text, cap)) as u32 + 12;
                    // Same topology as the pre-fix path — every contour open —
                    // over the *snapped* points. The only difference from
                    // `open_text_path` is the snap itself.
                    let snapped_open = open_of(&text_polylines(text, origin, cap)).expect("a path");
                    let control = open_text_path(text, origin, cap).expect("a path");
                    assert!(
                        differing_pixels(&snapped_open, &control, size, width).is_empty(),
                        "{text:?} at cap {cap}, phase {phase}: the snap alone moved a pixel"
                    );
                    compared += 1;
                }
            }
        }
        assert_eq!(compared, 126, "the sweep did not run");
    }

    /// Stroke both paths onto a white canvas and return the pixels that differ.
    fn differing_pixels(fixed: &Path, control: &Path, size: u32, width: f64) -> Vec<(u32, u32)> {
        let ink = |path: &Path| {
            let mut canvas = crate::canvas::Canvas::new(size).expect("a canvas");
            canvas.fill(tiny_skia::Color::from_rgba8(255, 255, 255, 255));
            canvas.stroke_path(path, tiny_skia::Color::from_rgba8(0, 0, 0, 255), width);
            canvas.pixmap().data().to_vec()
        };
        let (a, b) = (ink(fixed), ink(control));
        let mut moved = Vec::new();
        for y in 0..size {
            for x in 0..size {
                let at = ((y * size + x) * 4) as usize;
                if a[at..at + 4] != b[at..at + 4] {
                    moved.push((x, y));
                }
            }
        }
        moved
    }
}
