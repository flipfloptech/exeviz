//! The glyph table: printable ASCII, `U+0020..=U+007E`, 95 glyphs.
//!
//! Single-stroke skeletons in the Hershey simplex idiom, authored for exeviz
//! (see the module docs on [`super`] for why that distinction is recorded).
//! Font units: baseline at `y = 0`, `y` up, cap top at 22, x-height 14,
//! descender −8, ascender 24. A glyph's ink stays within `[0, advance]`
//! horizontally and `[-8, 24]` vertically; the tests in [`super`] assert both,
//! because a glyph that escapes its box breaks the label-collision rules of
//! §7.2.7 and §7.3.7 rather than merely looking wrong.
//!
//! Arc angles are degrees, counter-clockwise in font space. `start > end`
//! sweeps clockwise, which is how the S-curves and the `f` hook are drawn.

use super::{Glyph, Stroke};

/// The glyph for `ch`, if the table has one.
pub(super) fn lookup(ch: char) -> Option<&'static Glyph> {
    let code = ch as u32;
    let first = super::FIRST_CHAR as u32;
    let last = super::LAST_CHAR as u32;
    if code < first || code > last {
        return None;
    }
    GLYPHS.get((code - first) as usize)
}

const fn line(points: &'static [(i8, i8)]) -> Stroke {
    Stroke::Polyline(points)
}

const fn arc(cx: i8, cy: i8, rx: i8, ry: i8, start_deg: i16, end_deg: i16) -> Stroke {
    Stroke::Arc {
        cx,
        cy,
        rx,
        ry,
        start_deg,
        end_deg,
    }
}

const fn glyph(advance: i16, strokes: &'static [Stroke]) -> Glyph {
    Glyph { advance, strokes }
}

/// `U+0020..=U+007E`, in code-point order.
static GLYPHS: [Glyph; 95] = [
    // ' '
    glyph(14, &[]),
    // '!'
    glyph(8, &[line(&[(3, 22), (3, 6)]), arc(3, 1, 1, 1, 0, 360)]),
    // '"'
    glyph(12, &[line(&[(3, 22), (3, 15)]), line(&[(8, 22), (8, 15)])]),
    // '#'
    glyph(
        19,
        &[
            line(&[(4, 0), (6, 22)]),
            line(&[(11, 0), (13, 22)]),
            line(&[(1, 7), (16, 7)]),
            line(&[(2, 15), (17, 15)]),
        ],
    ),
    // '$'
    glyph(
        16,
        &[
            arc(7, 15, 5, 5, -20, 200),
            line(&[(2, 13), (12, 8)]),
            arc(7, 5, 5, 5, 20, -160),
            line(&[(7, 24), (7, -2)]),
        ],
    ),
    // '%'
    glyph(
        20,
        &[
            arc(4, 17, 4, 4, 0, 360),
            arc(14, 4, 4, 4, 0, 360),
            line(&[(16, 22), (2, 0)]),
        ],
    ),
    // '&' — loop, left connector, bottom bowl, crossing diagonal. The one
    // glyph in the table that is a genuine approximation rather than a
    // skeleton of the letter; it is also the one that never appears in a
    // filename and rarely in a symbol.
    glyph(
        20,
        &[
            arc(6, 17, 5, 5, -60, 200),
            line(&[(2, 15), (0, 7)]),
            arc(6, 6, 6, 6, 180, 340),
            line(&[(3, 14), (15, 0)]),
        ],
    ),
    // '\''
    glyph(7, &[line(&[(3, 22), (3, 15)])]),
    // '('
    glyph(10, &[arc(9, 10, 9, 13, 140, 220)]),
    // ')'
    glyph(10, &[arc(-1, 10, 9, 13, -40, 40)]),
    // '*'
    glyph(
        13,
        &[
            line(&[(6, 20), (6, 10)]),
            line(&[(1, 18), (11, 12)]),
            line(&[(11, 18), (1, 12)]),
        ],
    ),
    // '+'
    glyph(16, &[line(&[(7, 18), (7, 4)]), line(&[(0, 11), (14, 11)])]),
    // ','
    glyph(8, &[line(&[(4, 2), (1, -5)])]),
    // '-'
    glyph(15, &[line(&[(0, 11), (13, 11)])]),
    // '.'
    glyph(8, &[arc(3, 1, 1, 1, 0, 360)]),
    // '/'
    glyph(14, &[line(&[(0, -2), (13, 24)])]),
    // '0'
    glyph(16, &[arc(6, 11, 6, 11, 0, 360)]),
    // '1'
    glyph(
        16,
        &[line(&[(1, 17), (6, 22), (6, 0)]), line(&[(1, 0), (11, 0)])],
    ),
    // '2'
    glyph(
        16,
        &[
            arc(6, 16, 6, 6, 180, -30),
            line(&[(11, 13), (0, 0)]),
            line(&[(0, 0), (12, 0)]),
        ],
    ),
    // '3'
    glyph(16, &[arc(6, 16, 6, 6, 180, -70), arc(6, 5, 6, 5, 70, -180)]),
    // '4'
    glyph(
        16,
        &[
            line(&[(9, 0), (9, 22)]),
            line(&[(9, 22), (0, 7)]),
            line(&[(0, 7), (12, 7)]),
        ],
    ),
    // '5'
    glyph(
        16,
        &[
            line(&[(12, 22), (2, 22)]),
            line(&[(2, 22), (2, 12)]),
            arc(6, 6, 6, 6, 100, -150),
        ],
    ),
    // '6' — bowl plus a shoulder that reaches the bowl's left, not a
    // detached hook floating above it.
    glyph(16, &[arc(6, 6, 6, 6, 0, 360), arc(6, 7, 6, 13, 180, 70)]),
    // '7'
    glyph(16, &[line(&[(0, 22), (12, 22), (4, 0)])]),
    // '8'
    glyph(16, &[arc(6, 16, 5, 5, 0, 360), arc(6, 5, 6, 5, 0, 360)]),
    // '9' — the mirror of '6': bowl plus a tail that leaves the bowl's
    // right and lands on the baseline.
    glyph(16, &[arc(6, 16, 6, 6, 0, 360), arc(6, 15, 6, 15, 0, -110)]),
    // ':'
    glyph(8, &[arc(3, 1, 1, 1, 0, 360), arc(3, 12, 1, 1, 0, 360)]),
    // ';'
    glyph(8, &[arc(3, 12, 1, 1, 0, 360), line(&[(4, 2), (1, -5)])]),
    // '<'
    glyph(16, &[line(&[(12, 20), (0, 11), (12, 2)])]),
    // '='
    glyph(16, &[line(&[(0, 15), (13, 15)]), line(&[(0, 8), (13, 8)])]),
    // '>'
    glyph(16, &[line(&[(0, 20), (12, 11), (0, 2)])]),
    // '?'
    glyph(
        14,
        &[
            arc(6, 17, 5, 5, 180, 0),
            line(&[(11, 17), (6, 9)]),
            line(&[(6, 9), (6, 6)]),
            arc(6, 1, 1, 1, 0, 360),
        ],
    ),
    // '@'
    glyph(
        22,
        &[
            arc(9, 11, 9, 11, -20, 300),
            arc(9, 10, 4, 4, 0, 360),
            line(&[(13, 10), (15, 6)]),
        ],
    ),
    // 'A'
    glyph(
        18,
        &[line(&[(0, 0), (7, 22), (14, 0)]), line(&[(3, 7), (11, 7)])],
    ),
    // 'B'
    glyph(
        18,
        &[
            line(&[(0, 0), (0, 22)]),
            line(&[(0, 22), (8, 22)]),
            arc(8, 17, 5, 5, 90, -90),
            line(&[(8, 12), (0, 12)]),
            arc(8, 6, 6, 6, 90, -90),
            line(&[(8, 0), (0, 0)]),
        ],
    ),
    // 'C'
    glyph(18, &[arc(7, 11, 7, 11, 40, 320)]),
    // 'D'
    glyph(
        18,
        &[
            line(&[(0, 0), (0, 22)]),
            line(&[(0, 22), (6, 22)]),
            arc(6, 11, 8, 11, 90, -90),
            line(&[(6, 0), (0, 0)]),
        ],
    ),
    // 'E'
    glyph(
        18,
        &[
            line(&[(14, 22), (0, 22), (0, 0), (14, 0)]),
            line(&[(0, 11), (10, 11)]),
        ],
    ),
    // 'F'
    glyph(
        17,
        &[
            line(&[(14, 22), (0, 22), (0, 0)]),
            line(&[(0, 11), (9, 11)]),
        ],
    ),
    // 'G'
    glyph(
        19,
        &[
            arc(7, 11, 7, 11, 40, 330),
            line(&[(14, 5), (14, 11)]),
            line(&[(14, 11), (9, 11)]),
        ],
    ),
    // 'H'
    glyph(
        18,
        &[
            line(&[(0, 0), (0, 22)]),
            line(&[(14, 0), (14, 22)]),
            line(&[(0, 11), (14, 11)]),
        ],
    ),
    // 'I'
    glyph(
        14,
        &[
            line(&[(6, 0), (6, 22)]),
            line(&[(1, 22), (11, 22)]),
            line(&[(1, 0), (11, 0)]),
        ],
    ),
    // 'J'
    glyph(16, &[line(&[(11, 22), (11, 6)]), arc(6, 6, 5, 6, 0, -180)]),
    // 'K'
    glyph(
        17,
        &[
            line(&[(0, 0), (0, 22)]),
            line(&[(0, 8), (12, 22)]),
            line(&[(4, 12), (13, 0)]),
        ],
    ),
    // 'L'
    glyph(16, &[line(&[(0, 22), (0, 0), (12, 0)])]),
    // 'M'
    glyph(19, &[line(&[(0, 0), (0, 22), (7, 8), (14, 22), (14, 0)])]),
    // 'N'
    glyph(19, &[line(&[(0, 0), (0, 22), (14, 0), (14, 22)])]),
    // 'O'
    glyph(19, &[arc(7, 11, 7, 11, 0, 360)]),
    // 'P'
    glyph(
        18,
        &[
            line(&[(0, 0), (0, 22)]),
            line(&[(0, 22), (8, 22)]),
            arc(8, 16, 5, 6, 90, -90),
            line(&[(8, 10), (0, 10)]),
        ],
    ),
    // 'Q'
    glyph(19, &[arc(7, 11, 7, 11, 0, 360), line(&[(9, 6), (15, -2)])]),
    // 'R'
    glyph(
        18,
        &[
            line(&[(0, 0), (0, 22)]),
            line(&[(0, 22), (8, 22)]),
            arc(8, 16, 5, 6, 90, -90),
            line(&[(8, 10), (0, 10)]),
            line(&[(7, 10), (14, 0)]),
        ],
    ),
    // 'S'
    glyph(
        17,
        &[
            arc(7, 16, 6, 6, -20, 200),
            line(&[(1, 14), (13, 8)]),
            arc(7, 6, 6, 6, 20, -160),
        ],
    ),
    // 'T'
    glyph(17, &[line(&[(0, 22), (14, 22)]), line(&[(7, 22), (7, 0)])]),
    // 'U'
    glyph(
        18,
        &[
            line(&[(0, 22), (0, 6)]),
            arc(7, 6, 7, 6, 180, 360),
            line(&[(14, 6), (14, 22)]),
        ],
    ),
    // 'V'
    glyph(18, &[line(&[(0, 22), (7, 0), (14, 22)])]),
    // 'W'
    glyph(22, &[line(&[(0, 22), (4, 0), (9, 15), (14, 0), (18, 22)])]),
    // 'X'
    glyph(18, &[line(&[(0, 0), (14, 22)]), line(&[(0, 22), (14, 0)])]),
    // 'Y'
    glyph(
        18,
        &[
            line(&[(0, 22), (7, 11), (14, 22)]),
            line(&[(7, 11), (7, 0)]),
        ],
    ),
    // 'Z'
    glyph(18, &[line(&[(0, 22), (14, 22), (0, 0), (14, 0)])]),
    // '['
    glyph(10, &[line(&[(8, 22), (3, 22), (3, -3), (8, -3)])]),
    // '\\'
    glyph(14, &[line(&[(0, 24), (13, -2)])]),
    // ']'
    glyph(10, &[line(&[(2, 22), (7, 22), (7, -3), (2, -3)])]),
    // '^'
    glyph(14, &[line(&[(0, 14), (6, 22), (12, 14)])]),
    // '_'
    glyph(15, &[line(&[(0, -4), (14, -4)])]),
    // '`'
    glyph(8, &[line(&[(2, 22), (6, 17)])]),
    // 'a'
    glyph(16, &[arc(6, 5, 5, 5, 0, 360), line(&[(11, 14), (11, 0)])]),
    // 'b'
    glyph(16, &[line(&[(1, 22), (1, 0)]), arc(6, 5, 5, 5, 0, 360)]),
    // 'c'
    glyph(15, &[arc(6, 7, 6, 7, 40, 320)]),
    // 'd'
    glyph(16, &[line(&[(11, 22), (11, 0)]), arc(6, 5, 5, 5, 0, 360)]),
    // 'e'
    glyph(15, &[line(&[(0, 7), (12, 7)]), arc(6, 7, 6, 7, 0, 320)]),
    // 'f'
    glyph(
        11,
        &[
            line(&[(4, 0), (4, 18)]),
            arc(9, 18, 5, 4, 180, 90),
            line(&[(0, 14), (9, 14)]),
        ],
    ),
    // 'g'
    glyph(
        16,
        &[
            arc(6, 9, 5, 5, 0, 360),
            line(&[(11, 14), (11, -3)]),
            arc(6, -3, 5, 5, 0, -160),
        ],
    ),
    // 'h'
    glyph(
        16,
        &[
            line(&[(1, 22), (1, 0)]),
            arc(6, 9, 5, 5, 180, 0),
            line(&[(11, 9), (11, 0)]),
        ],
    ),
    // 'i'
    glyph(8, &[line(&[(3, 14), (3, 0)]), arc(3, 19, 1, 1, 0, 360)]),
    // 'j'
    glyph(
        9,
        &[
            line(&[(6, 14), (6, -3)]),
            arc(3, -3, 3, 5, 0, -180),
            arc(6, 19, 1, 1, 0, 360),
        ],
    ),
    // 'k'
    glyph(
        14,
        &[
            line(&[(1, 22), (1, 0)]),
            line(&[(1, 6), (10, 14)]),
            line(&[(4, 9), (11, 0)]),
        ],
    ),
    // 'l'
    glyph(8, &[line(&[(3, 22), (3, 0)])]),
    // 'm'
    glyph(
        21,
        &[
            line(&[(1, 14), (1, 0)]),
            arc(5, 10, 4, 4, 180, 0),
            line(&[(9, 10), (9, 0)]),
            arc(13, 10, 4, 4, 180, 0),
            line(&[(17, 10), (17, 0)]),
        ],
    ),
    // 'n'
    glyph(
        16,
        &[
            line(&[(1, 14), (1, 0)]),
            arc(6, 9, 5, 5, 180, 0),
            line(&[(11, 9), (11, 0)]),
        ],
    ),
    // 'o'
    glyph(15, &[arc(6, 7, 6, 7, 0, 360)]),
    // 'p'
    glyph(16, &[line(&[(1, -8), (1, 14)]), arc(6, 7, 5, 7, 0, 360)]),
    // 'q'
    glyph(16, &[line(&[(11, -8), (11, 14)]), arc(6, 7, 5, 7, 0, 360)]),
    // 'r'
    glyph(11, &[line(&[(1, 14), (1, 0)]), arc(6, 9, 5, 5, 180, 60)]),
    // 's'
    glyph(
        13,
        &[
            arc(6, 10, 4, 4, -20, 200),
            line(&[(2, 9), (10, 5)]),
            arc(6, 4, 4, 4, 20, -160),
        ],
    ),
    // 't'
    glyph(
        12,
        &[
            line(&[(4, 20), (4, 3)]),
            arc(8, 3, 4, 3, 180, 270),
            line(&[(0, 14), (9, 14)]),
        ],
    ),
    // 'u'
    glyph(
        16,
        &[
            line(&[(1, 14), (1, 5)]),
            arc(6, 5, 5, 5, 180, 360),
            line(&[(11, 14), (11, 0)]),
        ],
    ),
    // 'v'
    glyph(15, &[line(&[(0, 14), (6, 0), (12, 14)])]),
    // 'w'
    glyph(19, &[line(&[(0, 14), (4, 0), (8, 11), (12, 0), (16, 14)])]),
    // 'x'
    glyph(15, &[line(&[(0, 0), (12, 14)]), line(&[(0, 14), (12, 0)])]),
    // 'y'
    glyph(15, &[line(&[(0, 14), (6, 0)]), line(&[(12, 14), (3, -8)])]),
    // 'z'
    glyph(15, &[line(&[(0, 14), (12, 14), (0, 0), (12, 0)])]),
    // '{'
    glyph(
        11,
        &[line(&[
            (9, 22),
            (6, 20),
            (6, 13),
            (3, 11),
            (6, 9),
            (6, 2),
            (9, 0),
        ])],
    ),
    // '|'
    glyph(8, &[line(&[(3, 24), (3, -4)])]),
    // '}'
    glyph(
        11,
        &[line(&[
            (1, 22),
            (4, 20),
            (4, 13),
            (7, 11),
            (4, 9),
            (4, 2),
            (1, 0),
        ])],
    ),
    // '~'
    glyph(14, &[line(&[(0, 11), (3, 14), (8, 8), (11, 11)])]),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_indexed_by_code_point() {
        assert_eq!(GLYPHS.len(), 95);
        assert!(lookup(' ').unwrap().strokes.is_empty());
        assert_eq!(lookup('A').unwrap().advance, 18);
        assert_eq!(lookup('~').unwrap().advance, 14);
        assert!(lookup('\u{1F}').is_none());
        assert!(lookup('\u{7F}').is_none());
    }

    #[test]
    fn no_glyph_is_accidentally_empty() {
        // A missing skeleton draws a blank where a character should be, which
        // is the failure mode a table this size invites.
        for (index, glyph) in GLYPHS.iter().enumerate() {
            let ch = char::from_u32(super::super::FIRST_CHAR as u32 + index as u32).unwrap();
            if ch == ' ' {
                continue;
            }
            assert!(!glyph.strokes.is_empty(), "{ch:?} has no strokes");
        }
    }
}
