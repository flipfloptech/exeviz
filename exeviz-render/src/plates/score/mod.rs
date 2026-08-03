//! Plate — **score** (design §7.13), `PLATE_VERSION` **1**.
//!
//! > A page of engraved orchestral music: black ink on cream, nothing else.
//!
//! `Tier::Code`, `FurnitureMode::Integral`, `CostClass::Medium`. Palette
//! provenance **authored**: [`PAPER`] and [`INK`], and there is no third
//! colour on the sheet.
//!
//! # This module draws; it does not compose
//!
//! Every note, duration, dynamic, instrument and tempo on the page was decided
//! by [`mod@crate::score::build`] and lives in the [`Score`] this plate is handed.
//! The engraver's decisions are typographic only — rastral size, bar spacing,
//! beam groups, stem directions, slur curvature, page layout. That separation
//! is why a page and a MIDI file made two days apart are the same piece: they
//! are two projections of one value, not two programs that agree (§13.1).
//!
//! **It is enforced in three ways, none of them a convention:**
//!
//! 1. **The engraver is handed a `&Score`.** No function in [`engrave`],
//!    [`glyphs`] or [`geom`] takes a `&mut Score`, so no musical value can be
//!    changed; the compiler owns that half.
//! 2. **The engraver never sees the `Features`.** [`engrave`] imports
//!    `crate::score` and `crate::canvas` and nothing else — there is no path
//!    from a byte of the sidecar to a decision about a note, because the
//!    sidecar is not in scope.
//! 3. **A notehead needs a permit, on the line the permit names, and every
//!    glyph is counted.** [`ledger::Notehead`] has private fields and no
//!    public constructor; [`ledger::Ledger::claim`] is the only source of one
//!    and it yields exactly one per pitch of one model event;
//!    [`glyphs::Pen::notehead`] is the only thing that consumes one, it takes
//!    the bar's `x` and the stave's middle line rather than a centre, and it
//!    computes the `y` from [`ledger::Notehead::position`] itself. *Drawing a
//!    pitch the model does not contain is not a defect this plate avoids; it
//!    is a program that does not compile — and neither is drawing a claimed
//!    pitch anywhere but on its own line.*
//!
//! **Two of those clauses are review's rather than mine, and the honest
//! version of this section says so.** The first form of this rule guarded the
//! *record* and not the *ink*: `Pen::notehead` took an arbitrary `Point`, so
//! `y_of(position + 2)` compiled and drew every notehead a third off its pitch
//! with all 37 tests green; and [`glyphs::Pen::metronome_note`] — the title
//! block's crotchet, which is furniture rather than music — did not increment
//! the pen's counter, so calling it beside every real note doubled the page
//! and moved nothing the suite reads. Both are closed: the pen owns the
//! vertical placement, and it counts **every** notehead glyph, reconciled
//! after drawing against `ledger.len()` plus the one glyph the title block is
//! allowed ([`Engraved::glyphs_filled`]).
//!
//! The remaining direction — a note the engraver **dropped** — is not
//! structural and is what
//! `the_engraver_drew_every_note_the_model_holds` measures (§11.12 item 2).
//!
//! **The rule is stated as what it stops, and each line was compiled and
//! run**, because a claim about a boundary is worth exactly the attacks it
//! survives. The first five are review's, in review's order:
//!
//! | attack | verdict |
//! |---|---|
//! | spell a `Notehead` literal | **does not compile** — `error[E0451]: fields position, dur and dotted of struct Notehead are private` |
//! | fabricate an `Event { pitches: vec![9, 11] }` and claim it | caught: `a textureless subject has no windows, so only the cadence sounds — left: 15` |
//! | `metronome_note` beside every notehead | caught: `a notehead glyph reached the page without a permit` |
//! | draw the permit at `y_of(position + 2)` | **does not compile** — `error[E0061]: this method takes 3 arguments but 2 arguments were supplied` |
//! | spend one `Copy` permit twice | caught: `a notehead glyph reached the page without a permit` |
//! | *(not review's)* pass a wrong `mid`, so a whole stave's notes sit 2 sp low | caught, by the ground comparison rather than by the permit: `the ruled sheet trips 1 rows and the blank leaf 4` |
//!
//! The sixth is the honest edge of the claim: `mid` is the **stave's** line
//! and the engraver chooses it, so a wrong one mis-places a stave rather than
//! a pitch. That is typography — the thing this plate is allowed to decide —
//! and it is caught by the pictures (a pixel golden, the ground control, the
//! print proof) rather than by the permit, which is where it belongs.
//!
//! # There is no music font
//!
//! Every glyph is a path built here, and one primitive draws most of them: the
//! variable-width ribbon of `geom::ribbon`, a Catmull-Rom centreline with a
//! width at each anchor offset along its normals into a filled outline. Clefs,
//! rests, flags, slurs, hairpins, brackets, accidental bowls and the
//! time-signature numerals are all tables of `(x, y, width)` anchors in staff
//! spaces (§7.13).
//!
//! # What is deliberately Phase C
//!
//! No MIDI, no audio, no `exeviz verify`, no producer mode, and **not**
//! §7.4.4's four extra `tEXt` keys: PR 25 lands "the six stamps in both
//! artifacts", and a page that carried four of them with nothing to compare
//! against would be a stamp about a file that does not exist yet. The page
//! must be provably a projection before there is a second projection.
//!
//! # Where this port and its prototype disagree
//!
//! Where §7.13 or §13 and `archive/proto-score-audio` disagree, the design
//! wins. Five do:
//!
//! | | prototype | here | why |
//! |---|---|---|---|
//! | the mottle | ±3.6 levels (2.4 coarse + 1.2 fine) | [`MOTTLE_COARSE`] + [`MOTTLE_FINE`] = **±2.0** | §7.13: "a faint two-octave mottle (**±2 levels out of 255**)", and §7.2.1 corollary 1 exempts it by that name |
//! | the ambient drone's octave | `StaveSpec::octave` −1 on the bottom stave | **0**, on every stave of every edition | §13.4: "all eight sound at written pitch (`octave: 0`) … asserted by a test" |
//! | the caption | title, key line, opus and plate number | those **plus** the format/arch/size line and the imprint | §7.4.5: an `Integral` caption covers at least what the shared band carries, and three of the five were missing |
//! | `PLATE_VERSION` | 2 | **1** | §7.13's heading, and §14.3: every plate but the tapestry is at 1 |
//! | the plate type's name | `Score_` | [`ScorePlate`] | `Score` is the model; a trailing underscore is not a name |
//!
//! And one where the prototype is *more* than the design asks for and is kept:
//! `Orchestration::Custom` is **dropped** here, because the flags that create
//! one are PR 27's.
//!
//! # What §7.13 and §13 claim, measured at the shipped constants
//!
//! §11.8.1 rule 4's tell — *a control that needs a parameter the plate does
//! not ship is measuring the note's regime rather than the plate's* — applied
//! to every claim of that shape in §7.13, §13.3 and §13.5. Each is asserted in
//! a named test so that it is re-measured rather than remembered:
//!
//! | claim | verdict | where |
//! |---|---|---|
//! | the rastral solve: "a six-stave score prints smaller than a quartet and both fill the plate" | **holds**, and the "fill" half has a domain: a page printed at [`crate::score::page::SP_CEIL`] deliberately does not fill | `the_rastral_prints_six_staves_smaller_than_four_and_fills_the_plate` |
//! | the spacing exponent: `2.35 · ticks^0.42`, "bars are all different widths" | **holds**: a semibreve gap is 3.204× a semiquaver's for 16× the duration | `the_spacing_law_is_sub_linear_and_that_is_what_the_exponent_buys` |
//! | the beam slope "damped to 0.38 … and clamped to 1.5 sp" | **holds**, and the clamp is reachable at this plate's own intervals — 8 diatonic steps, well inside the ±8..=7 the melody is clamped to | `the_beam_slope_is_damped_and_the_clamp_binds_on_this_plates_own_intervals` |
//! | §13.5's 84-second ceiling | **holds** on 40 pieces (10 fixtures × 4 treatments) | `every_piece_the_corpus_writes_fits_on_its_page_and_under_the_ceiling` |
//! | §13.3's rhythmic row, "0% harsh intervals" | **holds after a port correction** — see below | `the_rhythmic_reading_cannot_sound_a_semitone_or_a_tritone` |
//! | §13.3's chord "by lift, not by dominance" | **holds where it is measurable**; the committed corpus cannot see it | `the_chord_follows_the_lift_and_not_the_plurality` |
//! | §7.13's "a trill 3 sp above a notehead and a dynamic 4.5 sp below the middle line … **both clamp**" | **was false of the dynamic**: the trill's clamp shipped and the mark's did not, so dynamics sat on noteheads and beams (review, `ls` bar 30 and `bat` bar 16 at 2048²). Repaired, not re-worded: 11 of 49 marks over the corpus collided and now 0 do | `the_dynamic_clears_the_music_it_stands_over` |
//! | §7.13's "`kernel32`'s opening — three bars of basses alone" | **falsified twice**: four thinned bars, of which **two** are the basses alone (bar 2 both bass staves, bar 3 the contrabasses). §7.13 corrected in this PR, and the first correction — "no bar has the upper half silent" — was itself false and was caught by review, because `score_sweep` counted resting staves and could not name one | `examples/score_sweep`, which now prints stave identity |
//! | §13.3's "the first seven bars … collapses that to three" | **falsified**: six bars against four at the shipped constants. §13.3 corrected in this PR | measured with `examples/score_sweep` |
//!
//! **The port correction the rhythmic row needed.** §13.3 says pitch is
//! "snapped to the pentatonic — which contains no semitone and no tritone, so
//! whatever six staves happen to sound together cannot clash", and the
//! prototype's chord-thickening rule — the lower note added under a long value
//! on the bottom staves — bypassed the snap. Measured before the fix: **2
//! harsh pairs in 226 simultaneities, 0.9%**, against a stated 0%. The
//! design's mechanism wins over the prototype's code, so the thickening note
//! is snapped by the same rule; the measurement is now 0.00% on every fixture
//! and on all three dogfood subjects, and the test fails at 0.9% with the
//! correction removed.
//!
//! # Caps
//!
//! §12.3's row is "4–6 staves; bars bounded by the page and the 84 s ceiling
//! (§13.5)", selected at equal instruction mass. Both are decisions of the
//! **model** (§13.5 makes the length musical), so [`mod@crate::score::build`]
//! reports them and this plate copies them into its `CapReport` in §12.3's row
//! order:
//!
//! | cap | binds when | on the corpus |
//! |---|---|---|
//! | [`CAP_STAVES`] | the call graph offers more strata than [`crate::score::build::MAX_STAVES`] | **never** — every committed fixture is at most four strata deep, 50% of the limit. It binds on **two of the three** dogfood subjects (`ls` and `bat`; `kernel32.dll` reports `score_bars` and not this one), and `the_stave_cap_binds_at_seven_strata_and_not_at_six` drives the exact boundary |
//! | [`CAP_BARS`] | [`crate::score::build::TARGET_MAX_SECONDS`] refuses a layout the page had room for | **8 of 10**, silent on the two fastest — which is §11.8.1 rule 3's pair |
//!
//! Both answers are functions of `Features` alone — nothing on the cap path
//! reads [`RenderOpts`] — so the 512² and 2048² reports agree by construction
//! and this plate needs no `CAP_SIZE_WITNESSES` row.
//!
//! # The print proof, and its digests
//!
//! §7.2.5 asks for a 2048² proof signed off before the goldens are cut and
//! §11.3 asks for its digest: *"hash the proof, re-render it from the
//! committed tree, and quote both digests"*. `gallery/` is gitignored, so the
//! only place a digest can be an **artefact** rather than a reviewer's note is
//! here — and PR 20's failure is why it matters, a proof cut from a binary two
//! commits stale and caught only by comparing digests.
//!
//! | proof | sha256 |
//! |---|---|
//! | `gallery/v2/24-score-ls.png` | `dd21c4b9a465d6546168ee8c6e772d4be718c2daa88ce64020a6734a02ecef4d` |
//! | `gallery/v2/24-score-kernel32.png` | `e09f5521b801021a64bc625a8939e00ac6626868b9d2d3905a68e94890b483bf` |
//! | `gallery/v2/24-score-bat.png` | `c4095d17d05e3cdd5919fda1d44fe6ac3798f820242729be11c97465a41155c1` |
//!
//! Cut with `exeviz render <subject> --plate score --size 2048`, from
//! `/usr/bin/ls` (195,312 bytes),
//! `/usr/lib/wine/x86_64-windows/kernel32.dll` (449,993 bytes) and
//! `/usr/bin/bat` (6,072,728 bytes). All three reproduce byte-identically from
//! a `git archive HEAD` checkout built in a clean directory, which is the
//! check §11.3 actually asks for; a proof whose digest does not reproduce is a
//! proof of something that is not being merged.
//!
//! **These three lines go stale exactly when this plate's pixels move**, which
//! is a `PLATE_VERSION` event under §11.9 — the proofs are re-cut and re-signed
//! at the same time as the goldens.
//!
//! # Flatness, and §11.11.2's proximity clause
//!
//! §11.11.2's prototype row is **0.85 / 51.8**, **0.87 / 50.7** and
//! **0.89 / 50.3**. Measured on this port's shipped 2048² renders, §11.11.1's
//! metric throughout:
//!
//! | subject | shipped `M` / `F` | §11.11.2's prototype row | this plate's ground |
//! |---|---|---|---|
//! | `ls` | **0.509** / 51.57 | 0.85 / 51.8 | 0.474 / 100.00 |
//! | `kernel32` | **0.500** / 54.38 | 0.87 / 50.7 | 0.474 / 100.00 |
//! | `bat` | **0.511** / 51.33 | 0.89 / 50.3 | 0.474 / 100.00 |
//!
//! `F` is within −0.23, +3.68 and +1.03 points; **`M` is 40–43% below the
//! prototype row**, and the plate owes that an explanation (§11.11.6 names
//! this clause as the one nothing checks). It is one number, and it is
//! measured rather than reasoned: **`M` on this plate is the paper.** Two
//! thirds of a score page is blank stock, so the median 16-pixel block's σ is
//! the mottle's σ and nothing else — and this port's mottle is §7.13's ±2
//! levels where the prototype's was ±3.6. Restoring the prototype's amplitude
//! ([`MOTTLE_COARSE`] 2.4, [`MOTTLE_FINE`] 1.2) and changing nothing else
//! moves the same three renders to **0.857 / 51.57, 0.833 / 54.38 and
//! 0.859 / 51.33** — within 0.8%, 4.3% and 3.5% of the published row, with
//! `F` unmoved to the digit. The plate sits on its prototype row exactly when
//! the one departure that touches `M` is undone, and that departure is the
//! design's own sentence.
//!
//! This is specimen's finding on another plate (§11.11.5: *"`M` on that plate
//! is the paper"*), and it is why the ink pair rather than the flatness pair
//! carries this plate's grip.
//!
//! # Cost
//!
//! `CostClass::Medium` (§7.13, §7.1: ≤ 30 s at 2048²). The page is vector work
//! over a bounded population — at most 6 staves × 54 bars, and a notehead
//! count in the hundreds — and the only per-pixel pass is the paper pass.
//! Measured end to end at 2048² (analysis included, `opt-level = 3` for this
//! crate, which is what both the dev and test profiles build it at):
//! **1.26 s** for `ls`, **1.65 s** for `kernel32.dll` and **2.55 s** for
//! `bat`. That is inside `Fast`'s 15 s ceiling, and the class stays `Medium`
//! for the reason manuscript, sediment and interference give: this is not
//! §12.1's reference hardware, and §7.13 declares the class.
//!
//! # Seeds
//!
//! §7.13's two: `"voices"`, drawn in [`mod@crate::score::build`] where the note
//! ordering is decided, and [`LAYER_PAPER`], drawn here for the mottle. *The
//! split is the §13.1 invariant expressed in seed names.*

pub mod engrave;
pub mod geom;
pub mod glyphs;
pub mod ledger;

#[cfg(test)]
mod tests;

use exeviz_core::features::Features;
use tiny_skia::Color;

use crate::canvas::{Canvas, Point};
use crate::plate::{
    CapReport, CostClass, FurnitureMode, Plate, RenderError, RenderOpts, RenderOutput, Tier,
};
use crate::png::transliterate_latin1;
use crate::score::{self, page as pagedef, Accidental, Orchestration, Score, Treatment};

use engrave::Page;
use glyphs::{Pen, TextStyle};
pub use ledger::{DrawnNote, Ledger, PlacedDynamic};

/// This plate's `PLATE_VERSION` (§2.5, §14.3).
pub const PLATE_VERSION: u32 = 1;

/// `Plate::id` — also the plate half of both score layer-seed contexts (§6.1),
/// which is why [`crate::score::SEED_PLATE`] is the same string.
pub const ID: &str = "score";

/// `Plate::description`, as `exeviz plates` prints it (§7.2.4: this plate is a
/// *summary* with one unusually literal dimension).
pub const DESCRIPTION: &str =
    "Engraved score: bar boundaries at equal instruction counts, note values from each function's \
     len_hist, call depth as staves, opcode classes as melodic motion, entropy as dynamics \
     (summary; the page is one projection of a Score, §13)";

/// The layer the paper mottle is drawn from (§6.1, §7.13).
pub const LAYER_PAPER: &str = "paper";

/// §12.3's first cap for this plate: "4–6 staves".
pub const CAP_STAVES: &str = "score_staves";
/// §12.3's second: "bars bounded by the page and the 84 s ceiling (§13.5)".
pub const CAP_BARS: &str = "score_bars";

/// The paper. Authored (§7.2.5), and one of exactly two colours.
pub const PAPER: [u8; 3] = [238, 231, 214];
/// The ink.
pub const INK: [u8; 3] = [26, 23, 20];

/// The coarse octave of the paper mottle, in sRGB code levels.
pub const MOTTLE_COARSE: f64 = 1.4;
/// The fine octave, per pixel.
pub const MOTTLE_FINE: f64 = 0.6;
/// Reference-canvas cells across the page for the mottle's coarse octave.
const MOTTLE_CELLS: usize = 44;

/// Baseline of the title, at the reference canvas.
const TITLE_BASELINE: f64 = 268.0;
/// Baseline of the key line.
const SUBTITLE_BASELINE: f64 = 312.0;
/// Baseline of the plate number and the imprint.
const PLATE_BASELINE: f64 = 1_962.0;

/// Which sheet a render is making — one builder, three products (§11.11.5).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sheet {
    /// The plate: everything the binary decided.
    #[default]
    Page,
    /// **The ground this plate rejected**, kept as a live control: the ruled
    /// sheet — printed music paper at this page's own rastral, before a note
    /// was written on it. Measured and refused, for a reason the three plates
    /// before it did not have; see [`ScorePlate::ground`] and
    /// `the_ground_this_plate_rejected_is_the_one_the_binary_ruled`.
    Ruled,
    /// §11.11.5's control, and what [`Plate::ground`] renders: **the blank
    /// leaf** — the cream stock and its two-octave mottle, and nothing else,
    /// because on this plate nothing else is a fixed population.
    Blank,
}

impl Sheet {
    /// Does this sheet carry anything the binary decided beyond its ruling?
    #[must_use]
    pub fn written(self) -> bool {
        matches!(self, Sheet::Page)
    }

    /// Does this sheet carry the ruling — the five lines, the bracket and the
    /// system's left barline?
    #[must_use]
    pub fn ruled(self) -> bool {
        !matches!(self, Sheet::Blank)
    }
}

/// One engraved sheet: the picture, the caps, and the ledger of every notehead
/// that reached it.
#[derive(Debug)]
pub struct Engraved {
    /// The page.
    pub pixmap: tiny_skia::Pixmap,
    /// §12.3's row, in that table's order.
    pub caps: CapReport,
    /// Every notehead the engraver claimed and filled, in value order.
    pub drawn: Vec<DrawnNote>,
    /// **Every notehead glyph the pen filled**, the title block's metronome
    /// crotchet included — reconciled against `drawn.len()` below, which is
    /// what closes the hole review found in the permit rule.
    pub glyphs_filled: usize,
    /// Notehead glyphs the *furniture* is allowed: one, the metronome mark's,
    /// and only when the title block is drawn.
    pub furniture_glyphs: usize,
    /// Every dynamic the engraver placed, and the ink it had to clear
    /// (§7.13's clamp).
    pub dynamics: Vec<ledger::PlacedDynamic>,
    /// The factor each system's bars were stretched by to fill it — §7.13's
    /// "bar widths are then scaled to fill the system", recorded so the
    /// clamp's reachability is a measurement rather than an assumption.
    pub justification: Vec<f64>,
    /// The piece that was engraved — the value the page is a projection of.
    pub score: Score,
}

/// Plate — score (§7.13).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScorePlate;

impl Plate for ScorePlate {
    fn id(&self) -> &'static str {
        ID
    }

    fn version(&self) -> u32 {
        PLATE_VERSION
    }

    fn description(&self) -> &'static str {
        DESCRIPTION
    }

    /// `Tier::Code` (§7.1): with `code.functions` empty there is no music,
    /// only an empty frame with a caption.
    fn requires(&self) -> Tier {
        Tier::Code
    }

    /// `FurnitureMode::Integral` (§7.4.5): the plate "sets a title block, opus
    /// line and plate number where an engraver puts them". `--no-furniture`
    /// suppresses them and leaves the music.
    fn furniture_mode(&self) -> FurnitureMode {
        FurnitureMode::Integral
    }

    /// `CostClass::Medium` (§7.13, §7.1: ≤ 30 s at 2048²).
    fn cost(&self) -> CostClass {
        CostClass::Medium
    }

    fn render(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        let engraved = engrave_sheet(features, opts, Sheet::Page)?;
        Ok(RenderOutput::new(engraved.pixmap).with_caps(engraved.caps))
    }

    /// §11.11.5's ground: **the blank leaf** — the cream stock and its
    /// two-octave mottle at the same seed, and nothing else.
    ///
    /// **Kept**, because it is the material: the paper colour and
    /// the paper pass's mottle, which is §7.2.1 corollary 1's exempt ground
    /// texture and is applied to both sheets from the same `"paper"` seed, so
    /// it cancels *exactly* in [`crate::flatness::measure_ink`] rather than
    /// being estimated (§11.8.1 rule 6).
    ///
    /// **Suppressed**, because the binary decided it: everything else. Not
    /// only the noteheads, stems, beams, flags, rests, dots, accidentals,
    /// slurs, hairpins, dynamics, trills, accents, clefs, key and time
    /// signatures, instrument names, bar numbers, rehearsal letters, barlines,
    /// tempo headings and title block — **the staves themselves**.
    ///
    /// # The other candidate, and why this plate rejects the *other* one
    ///
    /// Three plates before this one measured two candidate grounds and
    /// rejected the physically prior, emptier one for being the extremum of
    /// both statistics. This plate measured the same pair and rejected the
    /// **other** one, and the reason is a fact about this plate rather than a
    /// disagreement with them.
    ///
    /// The candidate was the **ruled sheet** ([`Sheet::Ruled`]): music paper
    /// at this page's own rastral — five lines per stave, the bracket and the
    /// system's left barline — which is what a printer sold and what
    /// manuscript's ground keeps. It is wrong here for two reasons, and only
    /// the second needed measuring:
    ///
    /// 1. **This plate's ruling is not a fixed population.** §7.2.3's own row
    ///    for the score says the staff space is *subject-gauged*, by the
    ///    rastral solve; the stave count is §12.3's 4–6 read off the call
    ///    graph, the system count follows from it, and the justification
    ///    follows from the bar count. Every line of the ruling is therefore
    ///    geometry the binary decided, which is cartography's cartouche rather
    ///    than girih's rules (§11.11.5), and a ground that carries it is a
    ///    control that carries the thing it controls.
    /// 2. **It distinguishes no frozen row.** Measured at 512² on the four
    ///    fast fixtures, against §11.11.4's rule (`M` down 25% relative or `F`
    ///    up 10 absolute points), the ruled sheet moves `M` by −0.00% to −10.70%
    ///    and `F` by +5.10 to +7.99 points: **0 of 4**. The blank leaf moves
    ///    `F` by +28.08 to +46.14 and `M` by −6.5% to −16.6%: **4 of 4**, all
    ///    of it on `F`. §11.11.5 records that limit in the same terms it uses
    ///    for murmuration: the blank leaf is the most that can vanish from
    ///    this page and it moves `M` by 16.6% against a 25% rule, so no render
    ///    of this plate can fail the `M` half at all.
    ///    `the_ground_this_plate_rejected_is_the_one_the_binary_ruled`
    ///    re-measures both columns on every run.
    ///
    /// **And the blank leaf's own weakness is named rather than hidden**, in
    /// exactly murmuration's terms: its `F` is **100.00** on every fixture,
    /// which is the ceiling, so the `F` half of the gate can be tripped by
    /// this ground and by nothing weaker. What the frozen pair therefore
    /// catches on this plate is a page that stopped printing; the instrument
    /// with grip on the *music* is §11.11.5's ink pair, and
    /// `score_corpus`'s `the_ink_this_plate_lays_down_has_grip_on_the_music`
    /// is the evidence for it.
    ///
    /// One builder — [`engrave_sheet`] with [`Sheet::Blank`] — so the control
    /// cannot drift from the thing it controls.
    fn ground(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        let engraved = engrave_sheet(features, opts, Sheet::Blank)?;
        Ok(RenderOutput::new(engraved.pixmap).with_caps(engraved.caps))
    }
}

/// Build the model this render engraves, with §12.3's caps.
///
/// The only place a render decides which piece it is printing, and it decides
/// it by *asking* — the treatment and the orchestration are `RenderOpts`, and
/// everything else is the sidecar's.
fn model_for(features: &Features, opts: &RenderOpts) -> score::build::Built {
    let orchestration = opts
        .orchestration
        .unwrap_or_else(|| Orchestration::default_for(opts.treatment));
    score::build::build_ported(
        features,
        opts.treatment,
        orchestration,
        score::BuildPort::SHIPPED,
    )
}

/// Build a model from a sidecar and engrave it — the builder
/// [`Plate::render`] and [`Plate::ground`] share (§11.11.5).
///
/// This is the *only* function in this module that sees a `Features`, and it
/// does two things in order: it asks [`mod@crate::score::build`] for the piece,
/// and it hands that piece to [`engrave_score`]. Everything below the seam
/// takes a `&Score`.
///
/// # Errors
/// As [`engrave_score`].
pub fn engrave_sheet(
    features: &Features,
    opts: &RenderOpts,
    sheet: Sheet,
) -> Result<Engraved, RenderError> {
    let built = model_for(features, opts);
    let mut engraved = engrave_score(&built.score, opts, sheet)?;
    engraved.caps.record_if(built.caps.staves, CAP_STAVES);
    engraved.caps.record_if(built.caps.bars, CAP_BARS);
    Ok(engraved)
}

/// **Engrave a finished piece.** The engraver, entire.
///
/// It takes a `&Score` and a [`RenderOpts`] and **cannot see a `Features`**:
/// the paper's seed comes from the model's own `fingerprint`, so there is no
/// argument through which a byte of the sidecar could reach a typographic
/// decision, let alone a musical one. That is §7.13's division stated as a
/// signature (module documentation, point 2), and it is what lets a test
/// engrave a hand-built piece — or a piece built under one of §13.3's
/// rejected rules — without going near the analysis.
///
/// # Errors
/// [`RenderError::Canvas`] when the pixmap cannot be allocated, and
/// [`RenderError::MalformedFeatures`] when the model's `fingerprint` is not
/// 64 lower-case hex characters, which is what seeds the paper. `Features`
/// carrying such a value is refused by `verify()` (§3.9); a hand-edited
/// sidecar can still reach here, and that is an input error, not a panic.
pub fn engrave_score(
    score: &Score,
    opts: &RenderOpts,
    sheet: Sheet,
) -> Result<Engraved, RenderError> {
    let fingerprint = exeviz_core::features::codec::decode_lower_hex::<32>(&score.fingerprint)
        .ok_or_else(|| {
            RenderError::malformed(
                "identity.fingerprint",
                "expected 64 lower-case hex characters (§3.2)",
            )
        })?;
    let seeds = crate::seed::PlateSeeds::new(ID, fingerprint);
    let score = score.clone();

    let mut canvas = Canvas::for_opts(*opts)?;
    canvas.fill(Color::from_rgba8(PAPER[0], PAPER[1], PAPER[2], 255));

    let scale = canvas.scale();
    let staves = score.staves.len().max(1);
    let systems = score.systems.max(1);
    // The rastral the planner assumed — recomputed, never re-decided.
    let sp = pagedef::staff_space(systems, staves).unwrap_or(pagedef::SP_FLOOR) * scale;
    let stave_pitch = pagedef::STAVE_PITCH_SP * sp;
    #[allow(clippy::cast_precision_loss)]
    let system_height = (staves - 1) as f64 * stave_pitch + 4.0 * sp;
    let system_gap = pagedef::SYSTEM_GAP_SP * sp;
    let available = pagedef::available_height() * scale;
    #[allow(clippy::cast_precision_loss)]
    let used = systems as f64 * system_height + (systems - 1) as f64 * system_gap;
    let top = pagedef::MUSIC_TOP * scale + (available - used) / 2.0 + 2.0 * sp;

    let page = Page {
        sp,
        left: pagedef::MARGIN_LEFT * scale,
        right: f64::from(canvas.size()) - pagedef::MARGIN_RIGHT * scale,
        top,
        stave_pitch,
        system_gap,
    };

    let laid_out = engrave::layout(&score, &page, systems, score.bars_per_system);

    let ink = Color::from_rgba8(INK[0], INK[1], INK[2], 255);
    let mut ledger = Ledger::new();
    let title_block = sheet.written() && opts.furniture;
    let furniture_glyphs = usize::from(title_block);
    let glyphs_filled = {
        let mut pen = Pen::new(&mut canvas, ink, sp);
        engrave::draw(&mut pen, &score, &page, &laid_out, sheet, &mut ledger);
        if title_block {
            draw_head(&mut pen, &score, &page, scale);
            draw_foot(&mut pen, &score, &page, scale);
        }
        pen.noteheads_filled()
    };
    // **The reconciliation** (§7.13's division, third mechanism). Every
    // notehead glyph on the sheet is either a claimed permit or the title
    // block's single metronome crotchet; a second caller of either entry point
    // is a failed assertion rather than an extra note nobody counted.
    debug_assert_eq!(
        glyphs_filled,
        ledger.len() + furniture_glyphs,
        "a notehead glyph reached the page without a permit"
    );

    lay_paper(&mut canvas, seeds.noise(LAYER_PAPER));

    let justification = laid_out.iter().map(|system| system.justification).collect();
    let (drawn, dynamics) = ledger.finish();
    Ok(Engraved {
        pixmap: canvas.into_pixmap(),
        caps: CapReport::none(),
        drawn,
        glyphs_filled,
        furniture_glyphs,
        dynamics,
        justification,
        score,
    })
}

/// The paper: a faint **two-octave** mottle of ±[`MOTTLE_COARSE`] +
/// ±[`MOTTLE_FINE`] levels, so the sheet reads as printed stock rather than as
/// a screen fill (§7.13).
///
/// Ground texture in §7.2.1 corollary 1's sense — uniform by construction,
/// carrying no spatial claim — and it is applied to the ruled sheet and the
/// engraved page identically, at the same seed, so that §11.11.5's ink pair
/// cancels it exactly.
fn lay_paper(canvas: &mut Canvas, noise: crate::seed::LayerNoise) {
    let size = canvas.size() as usize;
    let cell = (size / MOTTLE_CELLS).max(2);
    let grid = size / cell + 2;
    let coarse: Vec<f64> = (0..grid * grid)
        .map(|index| noise.signed(index as u64))
        .collect();
    let sample = |x: usize, y: usize| -> f64 {
        let (gx, gy) = (x / cell, y / cell);
        #[allow(clippy::cast_precision_loss)]
        let (fx, fy) = (
            (x % cell) as f64 / cell as f64,
            (y % cell) as f64 / cell as f64,
        );
        let at = |ix: usize, iy: usize| coarse[(iy.min(grid - 1)) * grid + ix.min(grid - 1)];
        let top = at(gx, gy) * (1.0 - fx) + at(gx + 1, gy) * fx;
        let bottom = at(gx, gy + 1) * (1.0 - fx) + at(gx + 1, gy + 1) * fx;
        top * (1.0 - fy) + bottom * fy
    };
    let pixmap = canvas.pixmap_mut();
    let width = pixmap.width() as usize;
    for (index, pixel) in pixmap.pixels_mut().iter_mut().enumerate() {
        let (x, y) = (index % width, index / width);
        let shade =
            sample(x, y) * MOTTLE_COARSE + noise.signed(0x5EED_0000 + index as u64) * MOTTLE_FINE;
        let adjust = |channel: u8| -> u8 {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let level = (f64::from(channel) + shade).clamp(0.0, 255.0) as u8;
            level
        };
        *pixel = tiny_skia::PremultipliedColorU8::from_rgba(
            adjust(pixel.red()),
            adjust(pixel.green()),
            adjust(pixel.blue()),
            255,
        )
        .unwrap_or(*pixel);
    }
}

/// The five fields §7.4.5 requires of an `Integral` caption, as this plate
/// prints them — the strings, so a test can read them without a raster.
///
/// | field | where it goes |
/// |---|---|
/// | filename | the title |
/// | format, arch and size | the line under the key |
/// | fingerprint prefix | the plate number, bottom centre, where an engraver puts it |
/// | plate id and version, tool version | the imprint, bottom right |
#[must_use]
pub fn caption_lines(score: &Score) -> Vec<String> {
    vec![
        transliterate_latin1(&score.title),
        transliterate_latin1(&score.subtitle),
        transliterate_latin1(&score.plate),
        imprint(score),
    ]
}

/// The engraver's imprint: which plate cut the page, and with what.
fn imprint(score: &Score) -> String {
    format!(
        "{ID} v{PLATE_VERSION} · exeviz {}",
        transliterate_latin1(&score.tool_version)
    )
}

/// Title block: the title, the key, the format line, the reading, the opus and
/// the tempo mark over the first system.
fn draw_head(pen: &mut Pen<'_>, score: &Score, page: &Page, scale: f64) {
    let centre = (page.left + page.right) / 2.0;
    pen.text_centered(
        &transliterate_latin1(&score.title),
        centre,
        TITLE_BASELINE * scale,
        46.0 * scale,
        TextStyle::tracked(1.25, 0.30),
    );

    // "Sinfonia in E flat minor" — with the flat drawn, not spelled.
    let cap = 19.0 * scale;
    let style = TextStyle::italic(1.15);
    let (head, accidental, tail) = key_name(score);
    let head_width = pen.text_width(head, cap, style);
    let tail_width = pen.text_width(tail, cap, style);
    let accidental_width = if accidental.is_some() { cap * 0.9 } else { 0.0 };
    let total = head_width + accidental_width + tail_width;
    let baseline = (SUBTITLE_BASELINE - 4.0) * scale;
    let left = centre - total / 2.0;
    pen.text(head, Point::new(left, baseline), cap, style);
    if let Some(kind) = accidental {
        pen.accidental_at(
            left + head_width + accidental_width * 0.45,
            baseline - cap * 0.35,
            kind,
            cap * 0.42,
        );
    }
    pen.text(
        tail,
        Point::new(left + head_width + accidental_width, baseline),
        cap,
        style,
    );

    // §7.4.5's format/arch/size line, set as a title page sets it.
    pen.text_centered(
        &transliterate_latin1(&score.subtitle),
        centre,
        (SUBTITLE_BASELINE + 32.0) * scale,
        13.0 * scale,
        TextStyle::tracked(1.0, 0.18),
    );
    pen.text_right(
        &transliterate_latin1(&score.opus),
        page.right,
        (SUBTITLE_BASELINE + 32.0) * scale,
        15.0 * scale,
        TextStyle::tracked(1.0, 0.10),
    );
    // Which reading of the binary this page is — the page and (from PR 25) its
    // audio always carry the same two words.
    pen.text(
        &format!(
            "{} · {}",
            score.treatment.subtitle(),
            score.orchestration.subtitle()
        ),
        Point::new(page.left, (SUBTITLE_BASELINE + 32.0) * scale),
        13.0 * scale,
        TextStyle::italic(1.0),
    );

    // Tempo and metronome mark, over the first system.
    let sp = page.sp;
    let baseline = page.top - 5.6 * sp;
    pen.text(
        &transliterate_latin1(&score.tempo_name),
        Point::new(page.left, baseline),
        2.4 * sp,
        TextStyle::italic(1.4),
    );
    let after = page.left + pen.text_width(&score.tempo_name, 2.4 * sp, TextStyle::italic(1.4));
    let note_x = after + 1.8 * sp;
    let note_y = baseline - 0.2 * sp;
    pen.metronome_note(Point::new(note_x, note_y));
    pen.vrule(
        note_x + 0.54 * sp,
        note_y - 3.1 * sp,
        note_y,
        glyphs::STEM * 1.1,
    );
    pen.text(
        &format!("= {}", score.bpm),
        Point::new(note_x + 1.2 * sp, baseline),
        2.0 * sp,
        TextStyle::plain(1.4),
    );
}

/// The foot: the plate number where an engraver puts it, and the imprint.
fn draw_foot(pen: &mut Pen<'_>, score: &Score, page: &Page, scale: f64) {
    let centre = (page.left + page.right) / 2.0;
    pen.text_centered(
        &transliterate_latin1(&score.plate),
        centre,
        PLATE_BASELINE * scale,
        13.0 * scale,
        TextStyle::tracked(1.0, 0.22),
    );
    pen.text_right(
        &imprint(score),
        page.right,
        PLATE_BASELINE * scale,
        11.0 * scale,
        TextStyle::tracked(1.0, 0.10),
    );
}

/// The key as a title reads it: the words, the accidental to draw, and the
/// mode.
fn key_name(score: &Score) -> (&'static str, Option<Accidental>, &'static str) {
    const SHARP_KEYS: [&str; 6] = [
        "Sinfonia in C",
        "Sinfonia in G",
        "Sinfonia in D",
        "Sinfonia in A",
        "Sinfonia in E",
        "Sinfonia in B",
    ];
    const FLAT_KEYS: [(&str, bool); 6] = [
        ("Sinfonia in A", false),
        ("Sinfonia in D", false),
        ("Sinfonia in G", false),
        ("Sinfonia in C", false),
        ("Sinfonia in F", false),
        ("Sinfonia in B", true),
    ];
    let count = score.key.unsigned_abs().min(5) as usize;
    if score.key >= 0 {
        (SHARP_KEYS[count], None, " major")
    } else {
        let (name, flat) = FLAT_KEYS[count];
        (
            name,
            if flat { Some(Accidental::Flat) } else { None },
            " minor",
        )
    }
}

/// Every treatment of one sidecar — what the gallery tooling and §11.12 item 8
/// read.
#[must_use]
pub fn all_treatments(features: &Features) -> Vec<Score> {
    Treatment::ALL
        .into_iter()
        .map(|treatment| score::build(features, treatment))
        .collect()
}
