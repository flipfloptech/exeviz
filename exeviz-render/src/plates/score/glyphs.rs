//! The music types: noteheads, stems, flags, rests, clefs, accidentals,
//! barlines, brackets, hairpins, slurs, and the time-signature numerals.
//!
//! Every measurement is in **staff spaces** (`sp`), the way an engraver's rule
//! is, and the proportions are §7.13's:
//!
//! | | staff spaces |
//! |---|---|
//! | staff line | [`STAFF_LINE`] 0.13 |
//! | stem | [`STEM`] 0.13 |
//! | beam, and the gap between beams | [`BEAM`] 0.5, [`BEAM_PITCH`] − [`BEAM`] = 0.25 |
//! | stem length | [`STEM_LEN`] 3.4 |
//! | notehead | [`HEAD_A`] 0.64 × [`HEAD_B`] 0.42 ellipse tilted [`HEAD_TILT_DEG`] 21° |
//! | ledger | [`LEDGER`] 0.16 |
//!
//! so the page keeps its proportions at any canvas size — the staff space is
//! the only length that moves ([`crate::score::page::staff_space`]).
//!
//! # The numerals are drawn, not set
//!
//! > the stroke font's digits are the one piece of type a musician looks
//! > straight at and a plotter's `4` reads as fake instantly, so the
//! > time-signature numerals are drawn (heavy stem, diagonal, crossbar).
//! > (§7.13)
//!
//! [`Pen::numeral`] is that: the four digits a `beats/4` signature can need,
//! each a table of ribbon anchors.

use tiny_skia::{Color, FillRule, Path, Shader, Transform};

use crate::canvas::{Canvas, Point, TAU};
use crate::font;
use crate::score::Accidental;

use super::geom;
use super::ledger::{Head, Notehead};

// --- §7.13's proportions, in staff spaces ----------------------------------

/// Staff-line thickness.
pub const STAFF_LINE: f64 = 0.13;
/// Stem thickness.
pub const STEM: f64 = 0.13;
/// Beam thickness.
pub const BEAM: f64 = 0.5;
/// Distance between the tops of adjacent beams — 0.5 of beam plus a 0.25 gap.
pub const BEAM_PITCH: f64 = 0.75;
/// Standard stem length, notehead centre to beam or flag end.
pub const STEM_LEN: f64 = 3.4;
/// Notehead semi-major axis.
pub const HEAD_A: f64 = 0.64;
/// Notehead semi-minor axis.
pub const HEAD_B: f64 = 0.42;
/// Notehead tilt, in degrees.
pub const HEAD_TILT_DEG: f64 = 21.0;
/// Half the width of a notehead: where the stem attaches.
pub const HEAD_HALF_W: f64 = 0.60;
/// Ledger-line thickness.
pub const LEDGER: f64 = 0.16;
/// Ledger-line half-length.
pub const LEDGER_HALF: f64 = 0.92;
/// A thin barline.
pub const BARLINE_THIN: f64 = 0.14;
/// A thick one.
pub const BARLINE_THICK: f64 = 0.52;

/// Barline shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Barline {
    /// An ordinary barline.
    Single,
    /// Two thin lines: a section ends.
    Double,
    /// Thin then thick: the piece ends.
    Final,
    /// Thick then thin, with dots: a repeat opens.
    RepeatStart,
    /// Thin then thick, with dots: a repeat closes.
    RepeatEnd,
}

/// A pen: the canvas, the ink, and the staff space everything is quoted in.
pub struct Pen<'a> {
    canvas: &'a mut Canvas,
    ink: Color,
    sp: f64,
    filled: usize,
}

impl core::fmt::Debug for Pen<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Pen")
            .field("sp", &self.sp)
            .field("filled", &self.filled)
            .finish()
    }
}

impl<'a> Pen<'a> {
    /// A pen over `canvas`, in `ink`, at a staff space of `sp` pixels.
    pub fn new(canvas: &'a mut Canvas, ink: Color, sp: f64) -> Self {
        Pen {
            canvas,
            ink,
            sp,
            filled: 0,
        }
    }

    /// One staff space in pixels.
    pub fn sp(&self) -> f64 {
        self.sp
    }

    /// How many notehead glyphs this pen has filled — **every** one of them,
    /// the title block's metronome crotchet included.
    ///
    /// Counting the furniture glyph is the point rather than an oversight.
    /// Review found the hole: with [`Pen::metronome_note`] uncounted, calling
    /// it beside every real note put a second notehead on every pitch and left
    /// the ledger, the fill count and all 37 tests green. The engraver
    /// therefore reconciles this count against `ledger.len()` **plus the one
    /// glyph the title block is allowed**, so a second caller of either entry
    /// point is a failed assertion rather than a page nobody checked.
    pub fn noteheads_filled(&self) -> usize {
        self.filled
    }

    fn fill(&mut self, path: Option<Path>) {
        if let Some(path) = path {
            let ink = self.ink;
            self.canvas.fill_path(&path, ink);
        }
    }

    fn fill_even_odd(&mut self, path: Option<Path>) {
        if let Some(path) = path {
            let ink = self.ink;
            self.canvas.fill_path_shaded(
                &path,
                Shader::SolidColor(ink),
                FillRule::EvenOdd,
                Transform::identity(),
            );
        }
    }

    /// A ribbon whose anchors are given in staff spaces around `origin`, with
    /// `y` measured **upward** — the way an engraver reads a stave.
    fn ribbon_sp(&mut self, origin: Point, anchors: &[(f64, f64, f64)]) {
        let sp = self.sp;
        let nodes: Vec<(Point, f64)> = anchors
            .iter()
            .map(|&(x, y, w)| (Point::new(origin.x + x * sp, origin.y - y * sp), w * sp))
            .collect();
        let (points, widths) = geom::spline(&nodes);
        self.fill(geom::ribbon(&points, &widths));
    }

    // --- staves and rules --------------------------------------------------

    /// Five staff lines from `x0` to `x1`, centred on `mid`.
    pub fn stave(&mut self, x0: f64, x1: f64, mid: f64) {
        let sp = self.sp;
        for line in -2..=2 {
            let y = mid + f64::from(line) * sp;
            self.fill(geom::hrule(x0, x1, y, STAFF_LINE * sp));
        }
    }

    /// One ledger line, centred on a notehead at `x`.
    pub fn ledger(&mut self, x: f64, y: f64) {
        let sp = self.sp;
        self.fill(geom::hrule(
            x - LEDGER_HALF * sp,
            x + LEDGER_HALF * sp,
            y,
            LEDGER * sp,
        ));
    }

    /// A vertical rule, `width_sp` staff spaces wide.
    pub fn vrule(&mut self, x: f64, y0: f64, y1: f64, width_sp: f64) {
        let sp = self.sp;
        self.fill(geom::vrule(x, y0, y1, width_sp * sp));
    }

    /// A horizontal rule, `height_sp` staff spaces thick.
    pub fn hrule(&mut self, x0: f64, x1: f64, y: f64, height_sp: f64) {
        let sp = self.sp;
        self.fill(geom::hrule(x0, x1, y, height_sp * sp));
    }

    /// A filled disc of `radius_sp` staff spaces.
    pub fn disc(&mut self, center: Point, radius_sp: f64) {
        let sp = self.sp;
        self.fill(geom::disc(center, radius_sp * sp));
    }

    /// A beam. `thickness` is signed, so a down-stem group's beams grow upward
    /// from the line the caller quotes.
    pub fn beam(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, thickness: f64) {
        self.fill(geom::beam(x0, y0, x1, y1, thickness));
    }

    // --- noteheads, stems, flags -------------------------------------------

    /// **The one way to draw a notehead**: with a permit from the ledger, and
    /// **on the line the permit names**.
    ///
    /// The caller supplies the bar's `x` and the stave's middle line `mid`.
    /// Everything vertical is the permit's: the shape is its duration and the
    /// `y` is computed **here**, from [`Notehead::position`], so a caller
    /// cannot offer a centre at all. Review found that hole too — with a
    /// `Point` argument, `y_of(position + 2)` compiled and ran with every
    /// notehead a third off its pitch and all 37 tests green, because the
    /// permit fixed the *record* and not the *ink*. It now fixes both.
    ///
    /// The returned point is where the head went, for the ledger lines and the
    /// augmentation dot that hang off it — derived, not chosen.
    pub fn notehead(&mut self, x: f64, mid: f64, head: &Notehead) -> Point {
        let center = Point::new(x, self.staff_y(mid, head.position()));
        self.note_glyph(center, head.shape());
        center
    }

    /// The y of a staff position on a stave whose middle line is `mid` — the
    /// one place a `Pos` becomes a coordinate, and the reason
    /// [`Pen::notehead`] takes no centre.
    pub fn staff_y(&self, mid: f64, position: crate::score::Pos) -> f64 {
        mid - f64::from(position) * 0.5 * self.sp
    }

    /// The crotchet of a metronome mark — **furniture, not music**.
    ///
    /// A real metronome mark starts with a drawn crotchet rather than the
    /// letter `q`, and that note is the title block's rather than the model's,
    /// so it is a second named entry point instead of a hole in the permit
    /// rule — and it **counts**, in the same counter, so that the engraver's
    /// reconciliation sees it (see [`Pen::noteheads_filled`]).
    pub fn metronome_note(&mut self, center: Point) {
        self.note_glyph(center, Head::Black);
    }

    fn note_glyph(&mut self, center: Point, head: Head) {
        self.filled += 1;
        let sp = self.sp;
        let theta = HEAD_TILT_DEG * TAU / 360.0;
        match head {
            Head::Black => {
                let outer = geom::ellipse(center, HEAD_A * sp, HEAD_B * sp, theta);
                self.fill(geom::polygon(&outer));
            }
            Head::Half => {
                let outer = geom::ellipse(center, HEAD_A * sp, HEAD_B * sp, theta);
                let inner = geom::ellipse(center, 0.42 * sp, 0.155 * sp, theta * 0.75);
                self.fill_even_odd(geom::ring(&outer, &inner));
            }
            Head::Whole => {
                let outer = geom::ellipse(center, 0.86 * sp, 0.45 * sp, 0.0);
                let inner = geom::ellipse(center, 0.44 * sp, 0.19 * sp, 1.02);
                self.fill_even_odd(geom::ring(&outer, &inner));
            }
        }
    }

    /// A stem from the notehead centre `head_y` to `tip_y`, on the correct
    /// side of the head.
    pub fn stem(&mut self, head_x: f64, head_y: f64, tip_y: f64, up: bool) {
        let sp = self.sp;
        let dx = if up {
            HEAD_HALF_W * sp - STEM * sp / 2.0
        } else {
            -(HEAD_HALF_W * sp - STEM * sp / 2.0)
        };
        // A stem meets the head a hair inside its centre line, never at the
        // extreme tip of the ellipse — otherwise it looks detached.
        let attach = head_y - if up { 0.16 * sp } else { -0.16 * sp };
        self.fill(geom::vrule(head_x + dx, attach, tip_y, STEM * sp));
    }

    /// Flags at a stem tip: one per beam count.
    pub fn flag(&mut self, x: f64, tip_y: f64, up: bool, count: u32) {
        let sp = self.sp;
        let dir = if up { 1.0 } else { -1.0 };
        for index in 0..count {
            let offset = f64::from(index) * 0.86 * sp * dir;
            let origin = Point::new(x, tip_y + offset);
            // Anchors in sp, y up, flipped for down-stems.
            let anchors: Vec<(f64, f64, f64)> = [
                (0.0, 0.0, 0.20),
                (0.42, -0.62, 0.30),
                (0.70, -1.42, 0.26),
                (0.60, -2.20, 0.12),
            ]
            .iter()
            .map(|&(ax, ay, aw)| (ax, ay * dir, aw))
            .collect();
            self.ribbon_sp(origin, &anchors);
        }
    }

    // --- rests -------------------------------------------------------------

    /// A rest centred on `x`, on a stave whose middle line is `mid`. `value`
    /// selects the shape: 0 whole, 1 half, 2 crotchet, 3 quaver, 4 semiquaver.
    pub fn rest(&mut self, x: f64, mid: f64, value: u32) {
        let sp = self.sp;
        match value {
            0 => {
                // Semibreve rest: hangs under the second line from the top.
                self.fill(geom::rect(
                    x - 0.62 * sp,
                    mid - sp,
                    x + 0.62 * sp,
                    mid - sp + 0.52 * sp,
                ));
            }
            1 => {
                // Minim rest: sits on the middle line.
                self.fill(geom::rect(
                    x - 0.62 * sp,
                    mid - 0.52 * sp,
                    x + 0.62 * sp,
                    mid,
                ));
            }
            2 => {
                // The crotchet rest: a heavy zigzag closing in a hook. Thin
                // strokes read as a scribble, so the diagonals are as thick as
                // a beam.
                let origin = Point::new(x, mid);
                self.ribbon_sp(
                    origin,
                    &[
                        (-0.46, 1.34, 0.12),
                        (0.24, 0.62, 0.40),
                        (-0.34, 0.02, 0.17),
                        (0.34, -0.62, 0.40),
                        (-0.20, -0.98, 0.24),
                    ],
                );
                self.ribbon_sp(
                    origin,
                    &[
                        (-0.22, -0.98, 0.23),
                        (0.22, -1.10, 0.28),
                        (0.44, -1.44, 0.18),
                        (0.20, -1.60, 0.09),
                    ],
                );
            }
            _ => {
                // Quaver family: a slanted stem with one hook per beam.
                let hooks = (value - 2).max(1);
                let top = 1.02 + 0.86 * f64::from(hooks - 1);
                let origin = Point::new(x, mid);
                self.ribbon_sp(
                    origin,
                    &[
                        (0.30, top, 0.13),
                        (0.10, top - 0.9, 0.13),
                        (-0.20, -0.92 + 0.10 * f64::from(hooks - 1), 0.12),
                    ],
                );
                for hook in 0..hooks {
                    let hy = top - 0.86 * f64::from(hook);
                    self.disc(Point::new(x - 0.28 * sp, mid - hy * sp + 0.04 * sp), 0.21);
                    self.ribbon_sp(
                        Point::new(x, mid),
                        &[
                            (-0.30, hy + 0.06, 0.16),
                            (0.02, hy + 0.16, 0.13),
                            (0.28, hy - 0.02, 0.11),
                        ],
                    );
                }
            }
        }
    }

    // --- clefs -------------------------------------------------------------

    /// Treble clef; `g_line_y` is the y of the second line from the bottom.
    ///
    /// §7.13: "the treble clef took three attempts, because it is the glyph
    /// that decides whether the page is believed." Twenty-five ribbon anchors,
    /// and nothing else on the page has as many.
    pub fn clef_treble(&mut self, x: f64, g_line_y: f64) {
        let origin = Point::new(x, g_line_y);
        self.ribbon_sp(
            origin,
            &[
                (-0.66, -3.04, 0.11),
                (-1.10, -2.62, 0.26),
                (-0.66, -2.22, 0.36),
                (0.02, -2.02, 0.38),
                (0.30, -1.14, 0.34),
                (0.44, -0.02, 0.31),
                (0.38, 1.52, 0.29),
                (0.16, 2.84, 0.27),
                (-0.06, 3.70, 0.25),
                (-0.54, 4.02, 0.23),
                (-1.06, 3.62, 0.27),
                (-1.10, 2.86, 0.32),
                (-0.70, 2.06, 0.37),
                (0.04, 1.32, 0.42),
                (0.90, 0.84, 0.47),
                (1.30, 0.02, 0.49),
                (1.10, -0.84, 0.47),
                (0.36, -1.28, 0.43),
                (-0.48, -1.00, 0.37),
                (-0.86, -0.30, 0.29),
                (-0.56, 0.40, 0.21),
                (0.04, 0.60, 0.15),
                (0.44, 0.34, 0.10),
                (0.46, 0.02, 0.06),
            ],
        );
    }

    /// Bass clef; `f_line_y` is the y of the second line from the top.
    pub fn clef_bass(&mut self, x: f64, f_line_y: f64) {
        let origin = Point::new(x, f_line_y);
        self.ribbon_sp(
            origin,
            &[
                (-0.62, 0.24, 0.14),
                (-0.36, 0.78, 0.46),
                (0.28, 0.94, 0.56),
                (0.88, 0.46, 0.50),
                (0.98, -0.38, 0.41),
                (0.58, -1.30, 0.34),
                (-0.18, -2.12, 0.25),
                (-1.14, -2.70, 0.10),
            ],
        );
        let sp = self.sp;
        self.disc(Point::new(x + 1.42 * sp, f_line_y - 0.5 * sp), 0.18);
        self.disc(Point::new(x + 1.42 * sp, f_line_y + 0.5 * sp), 0.18);
    }

    // --- accidentals -------------------------------------------------------

    /// An accidental at an arbitrary size — for the key name in the title,
    /// where the glyph has to match the type around it rather than the stave.
    pub fn accidental_at(&mut self, x: f64, y: f64, kind: Accidental, size: f64) {
        let saved = self.sp;
        self.sp = size;
        self.accidental(x, y, kind);
        self.sp = saved;
    }

    /// An accidental centred on `(x, y)`.
    pub fn accidental(&mut self, x: f64, y: f64, kind: Accidental) {
        let sp = self.sp;
        match kind {
            Accidental::Sharp => {
                for side in [-1.0, 1.0_f64] {
                    let cx = x + side * 0.26 * sp;
                    self.fill(geom::vrule(
                        cx,
                        y - 1.08 * sp - side * 0.10 * sp,
                        y + 1.02 * sp - side * 0.10 * sp,
                        0.11 * sp,
                    ));
                }
                for row in [-1.0, 1.0_f64] {
                    let cy = y + row * 0.44 * sp;
                    self.fill(geom::polygon(&[
                        Point::new(x - 0.52 * sp, cy + 0.13 * sp),
                        Point::new(x + 0.52 * sp, cy - 0.13 * sp),
                        Point::new(x + 0.52 * sp, cy + 0.15 * sp),
                        Point::new(x - 0.52 * sp, cy + 0.41 * sp),
                    ]));
                }
            }
            Accidental::Flat => {
                self.fill(geom::vrule(
                    x - 0.26 * sp,
                    y - 1.92 * sp,
                    y + 0.62 * sp,
                    0.115 * sp,
                ));
                self.ribbon_sp(
                    Point::new(x, y),
                    &[
                        (-0.26, 0.42, 0.10),
                        (0.16, 0.34, 0.22),
                        (0.34, -0.06, 0.25),
                        (0.02, -0.44, 0.19),
                        (-0.26, -0.58, 0.10),
                    ],
                );
            }
            Accidental::Natural => {
                self.fill(geom::vrule(
                    x - 0.24 * sp,
                    y - 1.12 * sp,
                    y + 0.60 * sp,
                    0.11 * sp,
                ));
                self.fill(geom::vrule(
                    x + 0.24 * sp,
                    y - 0.60 * sp,
                    y + 1.12 * sp,
                    0.11 * sp,
                ));
                for row in [-1.0, 1.0_f64] {
                    let cy = y + row * 0.36 * sp;
                    self.fill(geom::polygon(&[
                        Point::new(x - 0.245 * sp, cy + 0.10 * sp),
                        Point::new(x + 0.245 * sp, cy - 0.06 * sp),
                        Point::new(x + 0.245 * sp, cy + 0.17 * sp),
                        Point::new(x - 0.245 * sp, cy + 0.33 * sp),
                    ]));
                }
            }
        }
    }

    // --- barlines, brackets ------------------------------------------------

    /// A barline of the given shape, from `top` to `bottom`.
    pub fn barline(&mut self, x: f64, top: f64, bottom: f64, kind: Barline) {
        let sp = self.sp;
        match kind {
            Barline::Single => self.fill(geom::vrule(x, top, bottom, BARLINE_THIN * sp)),
            Barline::Double => {
                self.fill(geom::vrule(x - 0.34 * sp, top, bottom, BARLINE_THIN * sp));
                self.fill(geom::vrule(x, top, bottom, BARLINE_THIN * sp));
            }
            Barline::Final => {
                self.fill(geom::vrule(x - 0.58 * sp, top, bottom, BARLINE_THIN * sp));
                self.fill(geom::vrule(x, top, bottom, BARLINE_THICK * sp));
            }
            Barline::RepeatStart => {
                self.fill(geom::vrule(x, top, bottom, BARLINE_THICK * sp));
                self.fill(geom::vrule(x + 0.58 * sp, top, bottom, BARLINE_THIN * sp));
            }
            Barline::RepeatEnd => {
                self.fill(geom::vrule(x - 0.58 * sp, top, bottom, BARLINE_THIN * sp));
                self.fill(geom::vrule(x, top, bottom, BARLINE_THICK * sp));
            }
        }
    }

    /// The two dots of a repeat sign, straddling the middle line of a stave.
    pub fn repeat_dots(&mut self, x: f64, mid: f64) {
        let sp = self.sp;
        self.disc(Point::new(x, mid - 0.5 * sp), 0.19);
        self.disc(Point::new(x, mid + 0.5 * sp), 0.19);
    }

    /// The orchestral bracket down the left edge of a system.
    pub fn bracket(&mut self, x: f64, top: f64, bottom: f64) {
        let sp = self.sp;
        self.fill(geom::vrule(x, top, bottom, 0.5 * sp));
        for (y, dir) in [(top, 1.0_f64), (bottom, -1.0)] {
            self.ribbon_sp(
                Point::new(x, y),
                &[
                    (-0.24, 0.0, 0.50),
                    (0.30, 0.42 * dir, 0.44),
                    (0.92, 0.72 * dir, 0.26),
                    (1.46, 0.80 * dir, 0.10),
                ],
            );
        }
    }

    // --- expression --------------------------------------------------------

    /// A hairpin between `x0` and `x1`, opening to the right when `crescendo`.
    pub fn hairpin(&mut self, x0: f64, x1: f64, y: f64, crescendo: bool) {
        let sp = self.sp;
        let gap = 0.78 * sp;
        let (tip_x, mouth_x) = if crescendo { (x0, x1) } else { (x1, x0) };
        for side in [-1.0, 1.0_f64] {
            self.fill(geom::ribbon(
                &[Point::new(tip_x, y), Point::new(mouth_x, y + side * gap)],
                &[0.10 * sp, 0.13 * sp],
            ));
        }
    }

    /// A slur between two points, bulging `up` or down.
    pub fn slur(&mut self, from: Point, to: Point, up: bool) {
        let sp = self.sp;
        let dx = to.x - from.x;
        if dx.abs() < 0.4 * sp {
            return;
        }
        let rise = (0.75 * sp + 0.16 * dx.abs()).min(2.4 * sp);
        let dir = if up { -1.0 } else { 1.0 };
        let control = Point::new(
            (from.x + to.x) / 2.0,
            (from.y + to.y) / 2.0 + dir * rise * 1.5,
        );
        let points = geom::quad(from, control, to, 24);
        #[allow(clippy::cast_possible_truncation)]
        let last = (points.len() - 1) as u32;
        let widths: Vec<f64> = (0..points.len())
            .map(|index| {
                #[allow(clippy::cast_possible_truncation)]
                let step = index as u32;
                let t = f64::from(step) / f64::from(last);
                let bulge = 4.0 * t * (1.0 - t);
                (0.05 + 0.17 * bulge) * sp
            })
            .collect();
        self.fill(geom::ribbon(&points, &widths));
    }

    /// A time-signature numeral, centred on `(x, y)`.
    ///
    /// Drawn rather than set (§7.13): these are the heavy, closed forms an
    /// engraver cuts — two spaces tall, filled, with the thick stem the
    /// numeral hangs on.
    pub fn numeral(&mut self, x: f64, y: f64, digit: u32) {
        let origin = Point::new(x, y);
        match digit {
            2 => {
                self.ribbon_sp(
                    origin,
                    &[
                        (-0.52, 0.52, 0.14),
                        (-0.20, 0.98, 0.30),
                        (0.34, 0.84, 0.34),
                        (0.36, 0.30, 0.26),
                        (-0.10, -0.28, 0.24),
                        (-0.56, -0.86, 0.30),
                    ],
                );
                self.ribbon_sp(
                    origin,
                    &[
                        (-0.62, -0.88, 0.30),
                        (0.20, -0.90, 0.30),
                        (0.62, -0.86, 0.24),
                    ],
                );
            }
            3 => {
                self.ribbon_sp(
                    origin,
                    &[
                        (-0.50, 0.58, 0.16),
                        (-0.06, 1.00, 0.32),
                        (0.46, 0.62, 0.34),
                        (0.02, 0.18, 0.26),
                    ],
                );
                self.ribbon_sp(
                    origin,
                    &[
                        (-0.06, 0.20, 0.26),
                        (0.52, -0.18, 0.36),
                        (0.14, -0.96, 0.34),
                        (-0.52, -0.70, 0.17),
                    ],
                );
            }
            6 => {
                self.ribbon_sp(
                    origin,
                    &[
                        (0.40, 0.86, 0.16),
                        (-0.14, 0.96, 0.28),
                        (-0.46, 0.20, 0.30),
                        (-0.40, -0.52, 0.30),
                        (0.14, -0.92, 0.30),
                        (0.48, -0.40, 0.28),
                        (0.02, -0.06, 0.24),
                        (-0.42, -0.24, 0.20),
                    ],
                );
            }
            8 => {
                self.ribbon_sp(
                    origin,
                    &[
                        (0.00, 0.24, 0.24),
                        (0.42, 0.58, 0.26),
                        (0.02, 0.98, 0.28),
                        (-0.40, 0.58, 0.26),
                        (0.00, 0.24, 0.24),
                        (-0.46, -0.20, 0.28),
                        (0.02, -0.92, 0.30),
                        (0.48, -0.24, 0.28),
                        (0.00, 0.24, 0.24),
                    ],
                );
            }
            _ => {
                // 4 — the stem, the diagonal, the crossbar.
                let sp = self.sp;
                self.fill(geom::vrule(
                    x + 0.28 * sp,
                    y - 1.02 * sp,
                    y + 0.98 * sp,
                    0.34 * sp,
                ));
                self.ribbon_sp(origin, &[(0.28, 1.0, 0.22), (-0.62, -0.24, 0.26)]);
                self.ribbon_sp(origin, &[(-0.76, -0.26, 0.26), (0.70, -0.26, 0.26)]);
            }
        }
    }

    /// A staccato dot above or below a notehead.
    pub fn staccato(&mut self, x: f64, y: f64) {
        self.disc(Point::new(x, y), 0.15);
    }

    /// A horizontal accent wedge.
    pub fn accent(&mut self, x: f64, y: f64) {
        let sp = self.sp;
        self.fill(geom::ribbon(
            &[
                Point::new(x - 0.62 * sp, y - 0.36 * sp),
                Point::new(x + 0.58 * sp, y),
                Point::new(x - 0.62 * sp, y + 0.36 * sp),
            ],
            &[0.08 * sp, 0.20 * sp, 0.08 * sp],
        ));
    }

    /// A trill: the letters plus a wavy extension.
    pub fn trill(&mut self, x: f64, y: f64, length: f64) {
        let sp = self.sp;
        self.text("tr", Point::new(x, y), 1.5 * sp, TextStyle::italic(1.35));
        let start = x + 1.5 * sp;
        if length > start - x + sp {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let waves = ((length - (start - x)) / (0.9 * sp)).max(1.0) as u32;
            let mut points = Vec::new();
            for step in 0..=waves * 6 {
                let t = f64::from(step) / 6.0;
                points.push(Point::new(
                    start + t * 0.9 * sp,
                    y - 0.42 * sp + 0.20 * sp * libm::sin(t * TAU),
                ));
            }
            let widths = vec![0.11 * sp; points.len()];
            self.fill(geom::ribbon(&points, &widths));
        }
    }

    // --- text --------------------------------------------------------------

    /// Set `text` at `origin` (baseline left) in the stroke font, one glyph at
    /// a time so that tracking and slant apply per character.
    pub fn text(&mut self, text: &str, origin: Point, cap_px: f64, style: TextStyle) {
        let scale = cap_px / font::CAP_HEIGHT;
        let mut builder = tiny_skia::PathBuilder::new();
        let mut drew = false;
        let mut pen_x = 0.0;
        let mut buffer = [0_u8; 4];
        for ch in text.chars() {
            let glyph_text: &str = ch.encode_utf8(&mut buffer);
            for polyline in font::text_polylines(glyph_text, Point::new(pen_x, 0.0), cap_px) {
                for (index, point) in polyline.iter().enumerate() {
                    // Above the baseline y is negative, so subtracting the
                    // slant term leans the glyph to the right.
                    let x = origin.x + point.x - style.slant * point.y;
                    let y = origin.y + point.y;
                    #[allow(clippy::cast_possible_truncation)]
                    let (x, y) = (x as f32, y as f32);
                    if index == 0 {
                        builder.move_to(x, y);
                    } else {
                        builder.line_to(x, y);
                        drew = true;
                    }
                }
            }
            pen_x += font::advance(ch) * scale + style.tracking * cap_px;
        }
        if !drew {
            return;
        }
        if let Some(path) = builder.finish() {
            let ink = self.ink;
            let width = font::stroke_width_px(cap_px) * style.weight;
            self.canvas.stroke_path(&path, ink, width);
        }
    }

    /// Width of `text` as [`Pen::text`] will set it.
    pub fn text_width(&self, text: &str, cap_px: f64, style: TextStyle) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let count = text.chars().count() as f64;
        font::text_width_px(text, cap_px) + style.tracking * cap_px * count
    }

    /// Set `text` centred on `center_x`.
    pub fn text_centered(
        &mut self,
        text: &str,
        center_x: f64,
        baseline_y: f64,
        cap_px: f64,
        style: TextStyle,
    ) {
        let width = self.text_width(text, cap_px, style);
        self.text(
            text,
            Point::new(center_x - width / 2.0, baseline_y),
            cap_px,
            style,
        );
    }

    /// Set `text` ending at `right_x`.
    pub fn text_right(
        &mut self,
        text: &str,
        right_x: f64,
        baseline_y: f64,
        cap_px: f64,
        style: TextStyle,
    ) {
        let width = self.text_width(text, cap_px, style);
        self.text(text, Point::new(right_x - width, baseline_y), cap_px, style);
    }
}

/// How a run of text is set: slant for italic, weight for bold, tracking for
/// the letterspaced capitals a title page wants.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    /// Shear, as a fraction of the height.
    pub slant: f64,
    /// Multiplier on the stroke width.
    pub weight: f64,
    /// Extra advance per glyph, as a fraction of the cap height.
    pub tracking: f64,
}

impl TextStyle {
    /// Upright, untracked.
    #[must_use]
    pub fn plain(weight: f64) -> Self {
        TextStyle {
            slant: 0.0,
            weight,
            tracking: 0.0,
        }
    }

    /// The sloped face a tempo word and a dynamic are set in.
    #[must_use]
    pub fn italic(weight: f64) -> Self {
        TextStyle {
            slant: 0.20,
            weight,
            tracking: 0.05,
        }
    }

    /// Upright and letterspaced — a title page's capitals.
    #[must_use]
    pub fn tracked(weight: f64, tracking: f64) -> Self {
        TextStyle {
            slant: 0.0,
            weight,
            tracking,
        }
    }
}
