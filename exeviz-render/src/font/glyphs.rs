//! The glyph table: printable ASCII (`U+0020..=U+007E`) and printable Latin-1
//! (`U+00A0..=U+00FF`), 191 glyphs.
//!
//! Single-stroke skeletons in the Hershey simplex idiom, authored for exeviz
//! (design §2.4.3 records the deviation; [`super`] explains it). Font units:
//! baseline at `y = 0`, `y` up, cap top at 22, x-height 14, descender −8,
//! ascender 28. A glyph's ink stays within `[0, advance]` horizontally and
//! `[-8, 28]` vertically; the tests in [`super`] assert both, because a glyph
//! that escapes its box breaks the label-collision rules of §7.2.7 and §7.3.7
//! rather than merely looking wrong.
//!
//! The Latin-1 half is mostly **composed**: an accented letter reuses its
//! ASCII base's stroke run and adds a diacritic run, so `Á`, `À`, `Â`, `Ã`,
//! `Ä` and `Å` are one `A` with six hats. Only the letters with no ASCII base
//! (`Æ Ð Þ ß æ ð þ ø Ø`), the symbols (`£ ¤ ¥ § © ® ° ± ¶ · × ÷ « » ¿ ¡`) and
//! the fractions carry their own skeletons.
//!
//! Arc angles are degrees, counter-clockwise in font space. `start > end`
//! sweeps clockwise, which is how the S-curves and the `f` hook are drawn.

use super::{Glyph, Stroke};

/// The glyph for `ch`, if the table has one.
pub(super) fn lookup(ch: char) -> Option<&'static Glyph> {
    let code = ch as u32;
    let ascii_first = super::ASCII_RANGE.0 as u32;
    let ascii_last = super::ASCII_RANGE.1 as u32;
    let latin1_first = super::LATIN1_RANGE.0 as u32;
    let latin1_last = super::LATIN1_RANGE.1 as u32;
    if (ascii_first..=ascii_last).contains(&code) {
        ASCII.get((code - ascii_first) as usize)
    } else if (latin1_first..=latin1_last).contains(&code) {
        LATIN1.get((code - latin1_first) as usize)
    } else {
        None
    }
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

/// A glyph with no diacritic.
const fn glyph(advance: i16, base: &'static [Stroke]) -> Glyph {
    Glyph {
        advance,
        base,
        accent: &[],
    }
}

/// A glyph composed from an ASCII base and a diacritic, keeping the base's
/// advance — the whole accented Latin-1 letter set is built with this.
const fn accented(advance: i16, base: &'static [Stroke], accent: &'static [Stroke]) -> Glyph {
    Glyph {
        advance,
        base,
        accent,
    }
}

// --- shared skeletons, referenced by both tables ---------------------------
// A base named here is one an accented Latin-1 letter reuses; the rest stay
// inline below. `I_DOTLESS` exists because `ì í î ï` take the accent in place
// of the dot, not on top of it.

static BASE_A: [Stroke; 2] = [line(&[(0, 0), (7, 22), (14, 0)]), line(&[(3, 7), (11, 7)])];
static BASE_C: [Stroke; 1] = [arc(7, 11, 7, 11, 40, 320)];
static BASE_E: [Stroke; 2] = [
    line(&[(14, 22), (0, 22), (0, 0), (14, 0)]),
    line(&[(0, 11), (10, 11)]),
];
static BASE_I: [Stroke; 3] = [
    line(&[(6, 0), (6, 22)]),
    line(&[(1, 22), (11, 22)]),
    line(&[(1, 0), (11, 0)]),
];
static BASE_N: [Stroke; 1] = [line(&[(0, 0), (0, 22), (14, 0), (14, 22)])];
static BASE_O: [Stroke; 1] = [arc(7, 11, 7, 11, 0, 360)];
static BASE_U: [Stroke; 3] = [
    line(&[(0, 22), (0, 6)]),
    arc(7, 6, 7, 6, 180, 360),
    line(&[(14, 6), (14, 22)]),
];
static BASE_Y: [Stroke; 2] = [
    line(&[(0, 22), (7, 11), (14, 22)]),
    line(&[(7, 11), (7, 0)]),
];

static BASE_LOWER_A: [Stroke; 2] = [arc(6, 5, 5, 5, 0, 360), line(&[(11, 14), (11, 0)])];
static BASE_LOWER_C: [Stroke; 1] = [arc(6, 7, 6, 7, 40, 320)];
static BASE_LOWER_E: [Stroke; 2] = [line(&[(0, 7), (12, 7)]), arc(6, 7, 6, 7, 0, 320)];
static BASE_LOWER_I_DOTLESS: [Stroke; 1] = [line(&[(3, 14), (3, 0)])];
static BASE_LOWER_N: [Stroke; 3] = [
    line(&[(1, 14), (1, 0)]),
    arc(6, 9, 5, 5, 180, 0),
    line(&[(11, 9), (11, 0)]),
];
static BASE_LOWER_O: [Stroke; 1] = [arc(6, 7, 6, 7, 0, 360)];
static BASE_LOWER_U: [Stroke; 3] = [
    line(&[(1, 14), (1, 5)]),
    arc(6, 5, 5, 5, 180, 360),
    line(&[(11, 14), (11, 0)]),
];
static BASE_LOWER_Y: [Stroke; 2] = [line(&[(0, 14), (6, 0)]), line(&[(12, 14), (3, -8)])];

// --- diacritics ------------------------------------------------------------
// Three heights: over a capital (24..28), over an x-height letter (18..22),
// and a narrow pair for the 8-unit-wide dotless i. Cedillas hang below the
// baseline, inside the descender.

static DOT_LOWER: [Stroke; 1] = [arc(3, 19, 1, 1, 0, 360)];

static GRAVE_UPPER: [Stroke; 1] = [line(&[(4, 28), (8, 24)])];
static ACUTE_UPPER: [Stroke; 1] = [line(&[(10, 28), (6, 24)])];
static CIRCUMFLEX_UPPER: [Stroke; 1] = [line(&[(3, 24), (7, 28), (11, 24)])];
static TILDE_UPPER: [Stroke; 1] = [line(&[(2, 25), (4, 27), (8, 24), (11, 26)])];
static DIAERESIS_UPPER: [Stroke; 2] = [arc(4, 26, 1, 1, 0, 360), arc(10, 26, 1, 1, 0, 360)];
static RING_UPPER: [Stroke; 1] = [arc(7, 26, 2, 2, 0, 360)];
static CEDILLA_UPPER: [Stroke; 1] = [line(&[(7, 0), (7, -3), (4, -5)])];

static GRAVE_LOWER: [Stroke; 1] = [line(&[(2, 22), (6, 18)])];
static ACUTE_LOWER: [Stroke; 1] = [line(&[(9, 22), (5, 18)])];
static CIRCUMFLEX_LOWER: [Stroke; 1] = [line(&[(2, 18), (6, 22), (10, 18)])];
static TILDE_LOWER: [Stroke; 1] = [line(&[(1, 19), (3, 21), (7, 18), (10, 20)])];
static DIAERESIS_LOWER: [Stroke; 2] = [arc(3, 20, 1, 1, 0, 360), arc(9, 20, 1, 1, 0, 360)];
static RING_LOWER: [Stroke; 1] = [arc(6, 20, 2, 2, 0, 360)];
static CEDILLA_LOWER: [Stroke; 1] = [line(&[(6, 0), (6, -3), (3, -5)])];

static GRAVE_NARROW: [Stroke; 1] = [line(&[(0, 22), (4, 18)])];
static ACUTE_NARROW: [Stroke; 1] = [line(&[(6, 22), (2, 18)])];
static CIRCUMFLEX_NARROW: [Stroke; 1] = [line(&[(0, 18), (3, 22), (6, 18)])];
static DIAERESIS_NARROW: [Stroke; 2] = [arc(1, 20, 1, 1, 0, 360), arc(6, 20, 1, 1, 0, 360)];

static MACRON: [Stroke; 1] = [line(&[(1, 20), (11, 20)])];
static HYPHEN: [Stroke; 1] = [line(&[(0, 11), (13, 11)])];

/// `U+0020..=U+007E`, in code-point order.
static ASCII: [Glyph; 95] = [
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
    glyph(15, &HYPHEN),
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
    glyph(18, &BASE_A),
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
    glyph(18, &BASE_C),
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
    glyph(18, &BASE_E),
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
    glyph(14, &BASE_I),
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
    glyph(19, &BASE_N),
    // 'O'
    glyph(19, &BASE_O),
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
    glyph(18, &BASE_U),
    // 'V'
    glyph(18, &[line(&[(0, 22), (7, 0), (14, 22)])]),
    // 'W'
    glyph(22, &[line(&[(0, 22), (4, 0), (9, 15), (14, 0), (18, 22)])]),
    // 'X'
    glyph(18, &[line(&[(0, 0), (14, 22)]), line(&[(0, 22), (14, 0)])]),
    // 'Y'
    glyph(18, &BASE_Y),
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
    glyph(16, &BASE_LOWER_A),
    // 'b'
    glyph(16, &[line(&[(1, 22), (1, 0)]), arc(6, 5, 5, 5, 0, 360)]),
    // 'c'
    glyph(15, &BASE_LOWER_C),
    // 'd'
    glyph(16, &[line(&[(11, 22), (11, 0)]), arc(6, 5, 5, 5, 0, 360)]),
    // 'e'
    glyph(15, &BASE_LOWER_E),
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
    accented(8, &BASE_LOWER_I_DOTLESS, &DOT_LOWER),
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
    glyph(16, &BASE_LOWER_N),
    // 'o'
    glyph(15, &BASE_LOWER_O),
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
    glyph(16, &BASE_LOWER_U),
    // 'v'
    glyph(15, &[line(&[(0, 14), (6, 0), (12, 14)])]),
    // 'w'
    glyph(19, &[line(&[(0, 14), (4, 0), (8, 11), (12, 0), (16, 14)])]),
    // 'x'
    glyph(15, &[line(&[(0, 0), (12, 14)]), line(&[(0, 14), (12, 0)])]),
    // 'y'
    glyph(15, &BASE_LOWER_Y),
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

/// `U+00A0..=U+00FF`, in code-point order — printable Latin-1, which is
/// exactly the upper half of what §7.4.4's transliteration emits.
static LATIN1: [Glyph; 96] = [
    // U+00A0 no-break space — a space that is not a space, and draws like one
    glyph(14, &[]),
    // '¡'
    glyph(8, &[arc(3, 14, 1, 1, 0, 360), line(&[(3, 10), (3, -5)])]),
    // '¢'
    glyph(15, &[arc(6, 7, 6, 7, 40, 320), line(&[(6, 17), (6, -3)])]),
    // '£'
    glyph(
        16,
        &[
            arc(9, 17, 5, 5, 0, 200),
            line(&[(4, 15), (4, 2)]),
            line(&[(1, 8), (9, 8)]),
            line(&[(1, 0), (13, 0)]),
        ],
    ),
    // '¤'
    glyph(
        16,
        &[
            arc(7, 11, 4, 4, 0, 360),
            line(&[(2, 16), (4, 14)]),
            line(&[(12, 16), (10, 14)]),
            line(&[(2, 6), (4, 8)]),
            line(&[(12, 6), (10, 8)]),
        ],
    ),
    // '¥'
    glyph(
        18,
        &[
            line(&[(0, 22), (7, 11), (14, 22)]),
            line(&[(7, 11), (7, 0)]),
            line(&[(2, 8), (12, 8)]),
            line(&[(2, 4), (12, 4)]),
        ],
    ),
    // '¦'
    glyph(8, &[line(&[(3, 24), (3, 13)]), line(&[(3, 7), (3, -4)])]),
    // '§'
    glyph(
        14,
        &[
            arc(6, 16, 4, 4, -20, 200),
            line(&[(2, 15), (10, 11)]),
            arc(6, 10, 4, 4, 20, -160),
            line(&[(2, 9), (10, 5)]),
            arc(6, 5, 4, 4, -20, 200),
        ],
    ),
    // '¨'
    glyph(12, &DIAERESIS_LOWER),
    // '©'
    glyph(20, &[arc(9, 11, 9, 9, 0, 360), arc(9, 11, 4, 4, 40, 320)]),
    // 'ª'
    glyph(
        12,
        &[
            arc(4, 17, 3, 3, 0, 360),
            line(&[(7, 20), (7, 14)]),
            line(&[(0, 12), (9, 12)]),
        ],
    ),
    // '«'
    glyph(
        14,
        &[
            line(&[(6, 16), (1, 10), (6, 4)]),
            line(&[(11, 16), (6, 10), (11, 4)]),
        ],
    ),
    // '¬'
    glyph(15, &[line(&[(0, 11), (12, 11), (12, 6)])]),
    // U+00AD soft hyphen — a hyphen that may or may not be shown; when it is
    // in a name exeviz is drawing, it is shown
    glyph(15, &HYPHEN),
    // '®'
    glyph(
        20,
        &[
            arc(9, 11, 9, 9, 0, 360),
            line(&[(6, 16), (6, 6)]),
            line(&[(6, 16), (10, 16)]),
            arc(10, 14, 2, 2, 90, -90),
            line(&[(10, 12), (6, 12)]),
            line(&[(9, 12), (12, 6)]),
        ],
    ),
    // '¯'
    glyph(13, &MACRON),
    // '°'
    glyph(11, &[arc(5, 18, 3, 3, 0, 360)]),
    // '±'
    glyph(
        16,
        &[
            line(&[(7, 18), (7, 6)]),
            line(&[(1, 12), (13, 12)]),
            line(&[(1, 2), (13, 2)]),
        ],
    ),
    // '²'
    glyph(
        11,
        &[
            arc(5, 18, 4, 4, 180, -30),
            line(&[(8, 15), (1, 11)]),
            line(&[(1, 11), (9, 11)]),
        ],
    ),
    // '³'
    glyph(
        11,
        &[arc(5, 18, 4, 4, 180, -70), arc(5, 13, 4, 3, 70, -180)],
    ),
    // '´'
    glyph(10, &[line(&[(3, 18), (7, 22)])]),
    // 'µ'
    glyph(
        16,
        &[
            line(&[(1, 14), (1, -8)]),
            arc(6, 5, 5, 5, 180, 360),
            line(&[(11, 14), (11, 0)]),
        ],
    ),
    // '¶'
    glyph(
        16,
        &[
            arc(8, 16, 4, 6, 90, 270),
            line(&[(8, 22), (8, -2)]),
            line(&[(12, 22), (12, -2)]),
            line(&[(4, 22), (13, 22)]),
        ],
    ),
    // '·' — §7.4.5's separator, which is why the Latin-1 half exists at all
    glyph(9, &[arc(4, 10, 1, 1, 0, 360)]),
    // '¸'
    glyph(12, &CEDILLA_LOWER),
    // '¹'
    glyph(
        11,
        &[
            line(&[(2, 19), (5, 22), (5, 11)]),
            line(&[(2, 11), (8, 11)]),
        ],
    ),
    // 'º'
    glyph(11, &[arc(4, 17, 3, 3, 0, 360), line(&[(0, 12), (8, 12)])]),
    // '»'
    glyph(
        14,
        &[
            line(&[(1, 16), (6, 10), (1, 4)]),
            line(&[(6, 16), (11, 10), (6, 4)]),
        ],
    ),
    // '¼'
    glyph(
        22,
        &[
            line(&[(1, 19), (3, 22), (3, 13)]),
            line(&[(12, 22), (4, 0)]),
            line(&[(15, 9), (15, 0)]),
            line(&[(15, 9), (11, 3)]),
            line(&[(11, 3), (18, 3)]),
        ],
    ),
    // '½'
    glyph(
        22,
        &[
            line(&[(1, 19), (3, 22), (3, 13)]),
            line(&[(12, 22), (4, 0)]),
            arc(14, 6, 3, 3, 180, -30),
            line(&[(16, 4), (11, 0)]),
            line(&[(11, 0), (18, 0)]),
        ],
    ),
    // '¾'
    glyph(
        22,
        &[
            arc(3, 19, 3, 3, 180, -70),
            arc(3, 15, 3, 3, 70, -180),
            line(&[(12, 22), (4, 0)]),
            line(&[(15, 9), (15, 0)]),
            line(&[(15, 9), (11, 3)]),
            line(&[(11, 3), (18, 3)]),
        ],
    ),
    // '¿'
    glyph(
        14,
        &[
            arc(6, 5, 5, 5, 0, -180),
            line(&[(1, 5), (6, 13)]),
            line(&[(6, 13), (6, 16)]),
            arc(6, 21, 1, 1, 0, 360),
        ],
    ),
    // 'À'
    accented(18, &BASE_A, &GRAVE_UPPER),
    // 'Á'
    accented(18, &BASE_A, &ACUTE_UPPER),
    // 'Â'
    accented(18, &BASE_A, &CIRCUMFLEX_UPPER),
    // 'Ã'
    accented(18, &BASE_A, &TILDE_UPPER),
    // 'Ä'
    accented(18, &BASE_A, &DIAERESIS_UPPER),
    // 'Å'
    accented(18, &BASE_A, &RING_UPPER),
    // 'Æ'
    glyph(
        23,
        &[
            line(&[(0, 0), (9, 22)]),
            line(&[(9, 22), (19, 22)]),
            line(&[(9, 22), (9, 0)]),
            line(&[(9, 0), (19, 0)]),
            line(&[(9, 11), (16, 11)]),
            line(&[(4, 8), (9, 8)]),
        ],
    ),
    // 'Ç'
    accented(18, &BASE_C, &CEDILLA_UPPER),
    // 'È'
    accented(18, &BASE_E, &GRAVE_UPPER),
    // 'É'
    accented(18, &BASE_E, &ACUTE_UPPER),
    // 'Ê'
    accented(18, &BASE_E, &CIRCUMFLEX_UPPER),
    // 'Ë'
    accented(18, &BASE_E, &DIAERESIS_UPPER),
    // 'Ì'
    accented(14, &BASE_I, &GRAVE_UPPER),
    // 'Í'
    accented(14, &BASE_I, &ACUTE_UPPER),
    // 'Î'
    accented(14, &BASE_I, &CIRCUMFLEX_UPPER),
    // 'Ï'
    accented(14, &BASE_I, &DIAERESIS_UPPER),
    // 'Ð'
    glyph(
        18,
        &[
            line(&[(0, 0), (0, 22)]),
            line(&[(0, 22), (6, 22)]),
            arc(6, 11, 8, 11, 90, -90),
            line(&[(6, 0), (0, 0)]),
            line(&[(-1, 11), (5, 11)]),
        ],
    ),
    // 'Ñ'
    accented(19, &BASE_N, &TILDE_UPPER),
    // 'Ò'
    accented(19, &BASE_O, &GRAVE_UPPER),
    // 'Ó'
    accented(19, &BASE_O, &ACUTE_UPPER),
    // 'Ô'
    accented(19, &BASE_O, &CIRCUMFLEX_UPPER),
    // 'Õ'
    accented(19, &BASE_O, &TILDE_UPPER),
    // 'Ö'
    accented(19, &BASE_O, &DIAERESIS_UPPER),
    // '×'
    glyph(16, &[line(&[(3, 17), (13, 7)]), line(&[(3, 7), (13, 17)])]),
    // 'Ø'
    glyph(19, &[arc(7, 11, 7, 11, 0, 360), line(&[(0, -1), (14, 23)])]),
    // 'Ù'
    accented(18, &BASE_U, &GRAVE_UPPER),
    // 'Ú'
    accented(18, &BASE_U, &ACUTE_UPPER),
    // 'Û'
    accented(18, &BASE_U, &CIRCUMFLEX_UPPER),
    // 'Ü'
    accented(18, &BASE_U, &DIAERESIS_UPPER),
    // 'Ý'
    accented(18, &BASE_Y, &ACUTE_UPPER),
    // 'Þ'
    glyph(
        18,
        &[
            line(&[(0, -2), (0, 22)]),
            line(&[(0, 18), (8, 18)]),
            arc(8, 12, 5, 6, 90, -90),
            line(&[(8, 6), (0, 6)]),
        ],
    ),
    // 'ß'
    glyph(
        16,
        &[
            line(&[(1, 0), (1, 17)]),
            arc(6, 17, 5, 5, 180, -10),
            line(&[(10, 16), (8, 11)]),
            arc(7, 7, 5, 5, 60, -150),
        ],
    ),
    // 'à'
    accented(16, &BASE_LOWER_A, &GRAVE_LOWER),
    // 'á'
    accented(16, &BASE_LOWER_A, &ACUTE_LOWER),
    // 'â'
    accented(16, &BASE_LOWER_A, &CIRCUMFLEX_LOWER),
    // 'ã'
    accented(16, &BASE_LOWER_A, &TILDE_LOWER),
    // 'ä'
    accented(16, &BASE_LOWER_A, &DIAERESIS_LOWER),
    // 'å'
    accented(16, &BASE_LOWER_A, &RING_LOWER),
    // 'æ'
    glyph(
        21,
        &[
            arc(5, 7, 5, 7, 0, 360),
            line(&[(10, 7), (19, 7)]),
            arc(14, 7, 5, 7, 0, 320),
        ],
    ),
    // 'ç'
    accented(15, &BASE_LOWER_C, &CEDILLA_LOWER),
    // 'è'
    accented(15, &BASE_LOWER_E, &GRAVE_LOWER),
    // 'é'
    accented(15, &BASE_LOWER_E, &ACUTE_LOWER),
    // 'ê'
    accented(15, &BASE_LOWER_E, &CIRCUMFLEX_LOWER),
    // 'ë'
    accented(15, &BASE_LOWER_E, &DIAERESIS_LOWER),
    // 'ì'
    accented(8, &BASE_LOWER_I_DOTLESS, &GRAVE_NARROW),
    // 'í'
    accented(8, &BASE_LOWER_I_DOTLESS, &ACUTE_NARROW),
    // 'î'
    accented(8, &BASE_LOWER_I_DOTLESS, &CIRCUMFLEX_NARROW),
    // 'ï'
    accented(8, &BASE_LOWER_I_DOTLESS, &DIAERESIS_NARROW),
    // 'ð'
    glyph(
        15,
        &[
            arc(6, 7, 6, 7, 0, 360),
            line(&[(5, 22), (11, 15)]),
            line(&[(3, 19), (10, 19)]),
        ],
    ),
    // 'ñ'
    accented(16, &BASE_LOWER_N, &TILDE_LOWER),
    // 'ò'
    accented(15, &BASE_LOWER_O, &GRAVE_LOWER),
    // 'ó'
    accented(15, &BASE_LOWER_O, &ACUTE_LOWER),
    // 'ô'
    accented(15, &BASE_LOWER_O, &CIRCUMFLEX_LOWER),
    // 'õ'
    accented(15, &BASE_LOWER_O, &TILDE_LOWER),
    // 'ö'
    accented(15, &BASE_LOWER_O, &DIAERESIS_LOWER),
    // '÷'
    glyph(
        16,
        &[
            line(&[(1, 11), (13, 11)]),
            arc(7, 16, 1, 1, 0, 360),
            arc(7, 6, 1, 1, 0, 360),
        ],
    ),
    // 'ø'
    glyph(15, &[arc(6, 7, 6, 7, 0, 360), line(&[(0, -1), (12, 15)])]),
    // 'ù'
    accented(16, &BASE_LOWER_U, &GRAVE_LOWER),
    // 'ú'
    accented(16, &BASE_LOWER_U, &ACUTE_LOWER),
    // 'û'
    accented(16, &BASE_LOWER_U, &CIRCUMFLEX_LOWER),
    // 'ü'
    accented(16, &BASE_LOWER_U, &DIAERESIS_LOWER),
    // 'ý'
    accented(15, &BASE_LOWER_Y, &ACUTE_LOWER),
    // 'þ'
    glyph(16, &[line(&[(1, -8), (1, 22)]), arc(6, 7, 5, 7, 0, 360)]),
    // 'ÿ'
    accented(15, &BASE_LOWER_Y, &DIAERESIS_LOWER),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_tables_are_indexed_by_code_point() {
        assert_eq!(ASCII.len(), 95);
        assert_eq!(LATIN1.len(), 96);
        assert!(lookup(' ').unwrap().is_blank());
        assert_eq!(lookup('A').unwrap().advance, 18);
        assert_eq!(lookup('~').unwrap().advance, 14);
        assert_eq!(lookup('\u{a0}').unwrap().advance, 14);
        assert_eq!(lookup('·').unwrap().advance, 9);
        assert_eq!(lookup('ÿ').unwrap().accent, &DIAERESIS_LOWER);
        assert!(lookup('\u{1F}').is_none());
        assert!(lookup('\u{7F}').is_none());
        assert!(lookup('\u{9F}').is_none());
        assert!(lookup('\u{100}').is_none());
    }

    #[test]
    fn no_glyph_is_accidentally_empty() {
        // A missing skeleton draws a blank where a character should be, which
        // is the failure mode a table this size invites. The two spaces are
        // the only blanks.
        let ascii_first = super::super::ASCII_RANGE.0 as u32;
        for (index, glyph) in ASCII.iter().enumerate() {
            let ch = char::from_u32(ascii_first + index as u32).unwrap();
            if ch == ' ' {
                continue;
            }
            assert!(!glyph.is_blank(), "{ch:?} has no strokes");
        }
        let latin1_first = super::super::LATIN1_RANGE.0 as u32;
        for (index, glyph) in LATIN1.iter().enumerate() {
            let ch = char::from_u32(latin1_first + index as u32).unwrap();
            if ch == '\u{a0}' {
                continue;
            }
            assert!(
                !glyph.is_blank(),
                "{ch:?} (U+{:04X}) has no strokes",
                ch as u32
            );
        }
    }
}
