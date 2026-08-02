//! Plate — **manuscript** (design §7.11), `PLATE_VERSION` **1**.
//!
//! > A leaf from a codex whose scripture is the binary's own string table.
//!
//! `Tier::Bytes`, `FurnitureMode::Integral`, `CostClass::Medium`. Palette
//! provenance **authored** — six pigments, and §7.2.5's five plus the lead
//! white §7.11's own element table requires ([`ink`]).
//!
//! # The one thing that makes this plate different from the other eleven
//!
//! **Its subject is text the binary actually contains.** Every other plate
//! draws a quantity; this one sets `container.strings.sample` verbatim, in
//! file order, and the schema's 512 records are the highest-fidelity
//! reproduction of anything in `Features` that any plate makes. Two
//! consequences run through the whole module:
//!
//! * **Typography is the plate.** The lettering is one technique — the stroke
//!   font swept by a broad nib at 34° ([`hand`]) — and everything else
//!   negotiates around a grid that is fixed and strict.
//! * **The text is untrusted.** `Features::verify` bounds the sample's
//!   *shape* and says nothing about its contents; [`scripture`]'s module
//!   documentation has the six hostile cases and what each one draws.
//!
//! # The five modules
//!
//! | module | what it owns |
//! |---|---|
//! | [`ink`] | the six pigments and their tints |
//! | [`vellum`] | the support, and §7.11's two normative global passes |
//! | [`hand`] | the book hand: condense, tracking, facets, feet, the nib |
//! | [`scripture`] | the text, its books, elision, versal thinning, the caps |
//! | [`ornament`] | the initials, the border, the vine, the medallions, the drollery |
//!
//! # What is different from the prototype, and why
//!
//! Where §7.11 and `archive/proto-manuscript` disagree, §7.11 wins. Eight do,
//! and every one of them is reachable as a control or as a measurement so the
//! comparison is re-measured on every run rather than remembered (§11.8.1
//! rule 4).
//!
//! | | prototype | here | why |
//! |---|---|---|---|
//! | the grid | 46 lines *by arithmetic* — `floor(height / 35 px)`, which happens to be 46 at 512² and 2048² and is 45 at 1024² and 47 at 4096² | **46 lines, fixed**, with the leading derived from them | §7.11: "**The grid is fixed and strict:** 2 columns, 46 ruled lines". A grid that changes with the canvas is not fixed, and `the_composition_does_not_depend_on_the_canvas_size` is what says so |
//! | body nib | `0.225 × cap`, an x-height of **2.83** nib widths | [`hand::NIB_RATIO`] = `0.1768`, an x-height of **3.6** | §7.11: "`x`-height ≈ 3.6 nib widths, a light textura". The prototype's is a third heavier |
//! | feet and heads | a hand-tuned offset in font units, 0.918 and 0.943 of the nib width | [`Nib::perpendicular`](crate::font::Nib::perpendicular), exactly 1.000 | §7.11: "drawn near-perpendicular to the nib … that is the diamond a textura stands on". [`hand::Hand::proto_feet`] keeps the other one as a control |
//! | the great initial's pen | `0.132 × fatten`, i.e. **thicker** as the letter widens | [`ornament::GREAT_NIB_RATIO`] `/ fatten`, i.e. thinner | §7.11: "the great initial's bowl fills solid at `nib = 0.165 × cap`; **widen the letter and thin the pen**" |
//! | the great initial's ground | diaper vs plaitwork by `cyclomatic` parity — the same number that already set the height | by **`instr_count`** parity | §7.11's element table. Under the prototype's rule `instr_count` reached this element nowhere |
//! | champ penwork | sprays counted off `cyclomatic` through `clamp(3, 14)`, which answers **exactly 3** on all four fast fixtures and **exactly 14** on all three dogfood subjects — and the same for either input, so the third quantity reached the page nowhere | **`branch_count`** through [`ornament::spray_count`] | §7.11's element table, third quantity of three |
//! | border compartments | `sections.len().clamp(5, 12)`, then a step that produces a different count again | **one run per `container.sections` entry**, exactly | §7.11's element table. [`ornament::Bar::EndpointBox`] keeps the corner defect §7.11 names as a live control |
//! | medallions | **8** | **24** | §12.3's row |
//! | vine handedness | the stalk's *rank* (`slot % 2`) | the **callee's index** | §7.11: "the callee's index seeds its archetype, handedness and foliage" |
//! | degradation | none: with no code tier the vine vanished and the champs were dropped | §7.11's clause, in full ([`ornament::stalks`], [`scripture::compile`]) | §7.11's "Degradation with no code tier" paragraph, which the prototype predates |
//! | `Plate::ground` | — | the ruled sheet ([`Manuscript::ground`]) | §11.11.5 |
//! | trait surface | `id`/`version`/`description`/`render → Pixmap` | plus `requires`/`furniture_mode`/`cost`, `render → RenderOutput`, `ground` | §7.1 as it stands after PRs 13–22 |
//!
//! ## What §7.11 says that measurement did not support
//!
//! §11.8.1 rule 4's tell — *a control that needs a parameter the plate does
//! not ship is measuring the note's regime rather than the plate's* — applied
//! to §7.11's claims at the shipped constants. One failed, and this PR
//! corrects §7.11:
//!
//! > **Elision:** … `bat`'s five hundred longest strings are all paths under
//! > one `.cargo/registry/src/index.crates.io-…/` stem …
//!
//! On the `bat` the gallery is cut from (6,072,728 bytes), **132 of the 512
//! sampled strings** — 25.8% — are paths under that stem, and the sample's
//! *longest* entries are regex alternations and Unicode property tables
//! rather than paths at all. The mechanism survives the measurement and the
//! illustration does not.
//!
//! **The replacement is a population, not a better subject** (§11.8.1 rule
//! 1's replacement-claim clause, and PR 22's mistake was to answer a
//! falsified claim with one subject's extremum). Elision fires on **0.0% of
//! set verses on every one of the thirteen committed inputs this plate
//! renders** — eleven x86 plus the aarch64, ppc64 and packed subjects a
//! `Tier::Bytes` plate does not decline — on **1.6% of `ls`**, **1.2% of
//! `kernel32.dll`** and **47.7% of `bat`**. Sixteen subjects, of which `bat`
//! is the extremum at **29.8×** the next highest at the rates as printed, and
//! 30.6× on the unrounded counts (244/511 against 8/512). That is the finding
//! rather than an embarrassment: the rule is for one subject class and
//! §7.11's own Sparse line already names it. §7.11 now carries the
//! distribution, and — since review — the part of `bat`'s weakness the
//! **rule** is responsible for rather than the strings: its longest unbroken
//! run of elided verses is **76 lines**, and 129 of its 244 elisions leave a
//! **four-character** stub. A floor on the tail is v2 work with a
//! `PLATE_VERSION` bump. `the_elision_rate_is_a_distribution_and_not_one_subject`
//! is the corpus measurement.
//!
//! The other four claims of that shape hold and are asserted rather than
//! quoted: the pen angle's three thicknesses
//! (`the_pen_angle_is_what_makes_the_stems_thick`), the corner compartment
//! (`the_corner_compartment_is_two_rectangles_and_not_one_square`), the
//! acanthus against the sausage (`a_leaf_is_lobed_and_a_ribbon_is_not`) and
//! versal thinning (`the_versal_rule_thins_a_litany_and_spares_a_page_of_prose`).
//! One of the four needed its *wording* corrected rather than its content:
//! §7.11 called `kernel32`'s page a "500-entry **export** litany", and only
//! **86** of its 512 sampled strings are export names while **419** are bare
//! single words. It is a litany of bare names, which is what the rule is
//! about, and §7.11 now says so.
//!
//! # Flatness, and §11.11.2's proximity clause
//!
//! §11.11.2's prototype row is **34.90 / 24.2**, **36.75 / 21.3** and
//! **33.80 / 21.4**. Measured on this port's shipped 2048² renders,
//! §11.11.1's metric throughout:
//!
//! | subject | shipped `M` / `F` | §11.11.2's prototype row | this plate's ground |
//! |---|---|---|---|
//! | `ls` | **33.661** / 24.23 | 34.90 / 24.2 | 1.468 / 66.84 |
//! | `kernel32` | **36.162** / 21.17 | 36.75 / 21.3 | 1.387 / 66.68 |
//! | `bat` | **32.441** / 19.91 | 33.80 / 21.4 | 1.458 / 66.75 |
//!
//! `M` within −3.6%, −1.6% and −4.0%; `F` within +0.03, −0.13 and −1.49
//! points. The plate sits on its prototype row and owes §11.11.2 no
//! explanation — which is worth stating because eight parameters changed
//! between the two, and the reason it holds anyway is that none of the eight
//! moves much ink: the heaviest of them, the body nib going from 0.225 to
//! 0.1768 of cap, thins a stroke that covers a few percent of the page.
//!
//! # `Plate::ground`, and the ground this plate rejected
//!
//! The ground is **the ruled sheet**: the vellum, its cockling, its
//! follicles, its stains, the plummet ruling, the prickings, the double
//! bounding lines and the patina — everything a scribe had before he wrote a
//! word — and nothing the binary decided. [`Manuscript::ground`] has the full
//! keep/suppress list.
//!
//! **The other candidate was measured and rejected**, which is what sediment
//! and interference did and for the same reason. The physically prior object
//! is the *unruled* skin ([`render_skin`]): a leaf before the scribe pricked
//! and ruled it. Measured at 2048² on the three dogfood subjects, it is the
//! **extremum of both statistics** —
//!
//! | | `M` | `F` |
//! |---|---|---|
//! | the ruled sheet (shipped) | 1.468 / 1.387 / 1.458 | 66.84 / 66.68 / 66.75 |
//! | the unruled skin (rejected) | 1.287 / 1.165 / 1.271 | **100.00 / 100.00 / 100.00** |
//!
//! — lower `M` on every subject and `F` at the ceiling, where no render can
//! rise above it. An emptier ground is an easier verdict and therefore a
//! weaker claim (§11.11.5's own point about cartography's furniture), and the
//! rejection is a number rather than a preference:
//! `the_ground_this_plate_rejected_is_the_weaker_control` re-measures it.
//!
//! **The verdict is 4 of 4**, and the ruling is what earns it: the ground
//! trips both halves of §11.11.4's rule on every frozen row (`manuscript`'s
//! rows in `tests/golden/flatness.txt`, and
//! `the_freeze_is_not_satisfied_by_this_plates_own_ground`).
//!
//! # Caps
//!
//! §12.3's row is three caps with three selection orders, and §7.11's Caps
//! line names the first of them. All three are reported, in §12.3's row
//! order (§7.4.4):
//!
//! | cap | value | selection order | binds on the corpus? |
//! |---|---|---|---|
//! | `manuscript_verses` | [`scripture::MAX_VERSES`] = 512 | schema order | **no** — the largest committed sample is 316 |
//! | `manuscript_stalks` | [`ornament::MAX_STALKS`] = 46 | `(count desc)` | **yes** — the sparse fixture offers 128 function-target edges |
//! | `manuscript_medallions` | [`ornament::MAX_MEDALLIONS`] = 24 | `(summed call_count desc)` | **no** — the largest committed import table has 3 libraries |
//!
//! So this plate owes §11.8.1 rule 3's *pair* on one cap and its *headroom*
//! test on the other two, and it ships both: see
//! `the_stalk_cap_is_reported_only_when_it_binds` and
//! `the_two_caps_no_fixture_can_reach_are_driven_to_their_edge`.
//!
//! All three answers are functions of `Features` alone — nothing on the cap
//! path reads [`RenderOpts`] — so the 512² and 2048² reports agree by
//! construction and this plate needs no `CAP_SIZE_WITNESSES` row
//! (`the_cap_report_does_not_depend_on_the_canvas_size`).
//!
//! # The print proof, and its digests
//!
//! §7.2.5 asks for a 2048² proof signed off before the goldens are cut and
//! §11.3 asks for its digest: *"hash the proof, re-render it from the
//! committed tree, and quote both digests"*. `gallery/` is gitignored, so the
//! only place a digest can be an **artefact** rather than a reviewer's note
//! is here — and PR 20's failure is why it matters, a proof cut from a binary
//! two commits stale and caught only by comparing digests.
//!
//! | proof | sha256 |
//! |---|---|
//! | `gallery/v2/23-manuscript-ls.png` | `70df331858e8aa6385cb75b10a8c2ac948cac3daedd0581bf082b8c8b7f2995f` |
//! | `gallery/v2/23-manuscript-kernel32.png` | `c3cdc4fdff155a494563abd1807afe333265a57c7eebd21127f61bad02a4171b` |
//! | `gallery/v2/23-manuscript-bat.png` | `b7ba700b3d07099e9511ccbd66d59d5e34e2fcd1c1a39f003d90dc990d665e5a` |
//!
//! Cut with `exeviz render <subject> --plate manuscript --size 2048`, from
//! `/usr/bin/ls`, `/usr/lib/wine/x86_64-windows/kernel32.dll` and
//! `/usr/bin/bat` (6,072,728 bytes). All three reproduce byte-identically
//! from a `git archive HEAD` checkout built in a clean directory, which is
//! the check §11.3 actually asks for; a proof whose digest does not reproduce
//! is a proof of something that is not being merged.
//!
//! **These three lines go stale exactly when this plate's pixels move**,
//! which is a `PLATE_VERSION` event under §11.9 — the proofs are re-cut and
//! re-signed at the same time as the goldens, and a bump that leaves them
//! alone is the same kind of lie §11.9 rule 3b already refuses.
//!
//! # Cost
//!
//! `CostClass::Medium` (§7.1: ≤ 30 s at 2048²). The page is vector work over
//! a bounded population — 92 lines of type, ≤ 46 stalks, ≤ 24 medallions —
//! and the two per-pixel passes ([`vellum::lay`] and [`vellum::patina`]) are
//! what set the cost: measured end to end at 2048², release,
//! `exeviz render --size 2048`: **3.80 s** for `ls`, **3.76 s** for
//! `kernel32.dll` and **3.81 s** for `bat` — three subjects whose string
//! tables differ by a factor of eighteen and whose render times differ by
//! 1.3%, because the cost is the sheet rather than the text.
//!
//! # Seeds
//!
//! §7.11's three: `"hand"` (the waver and the body ink's line-to-line
//! variation), `"illumination"` (the ornament's wobble and archetypes) and
//! `"vellum"` (the skin). Nothing else in this module draws randomness.

pub mod hand;
pub mod ink;
pub mod ornament;
pub mod scripture;
pub mod vellum;

#[cfg(test)]
mod tests;

use std::collections::VecDeque;

use exeviz_core::features::{Arch, BinaryFormat, Features, FingerprintKind};
use tiny_skia::{Color, FillRule, PathBuilder, Transform};

use crate::canvas::{polyline_path, Canvas, Point};
use crate::field::noise::Noise;
use crate::plate::{
    CapReport, CostClass, FurnitureMode, Plate, RenderError, RenderOpts, RenderOutput, Tier,
};
use crate::png::transliterate_latin1;
use crate::seed::{LayerNoise, PlateSeeds};

use hand::Hand;
use ornament::{Bar, Leafing};
use scripture::{Block, Census, Champ, Voice, Word};

/// This plate's `PLATE_VERSION` (§2.5, §14.3).
pub const PLATE_VERSION: u32 = 1;

/// `Plate::id` — also the plate half of every layer-seed context (§6.1).
pub const ID: &str = "manuscript";

/// `Plate::description`, as `exeviz plates` prints it.
///
/// §7.2.4 asks whether the plate is a *map* or a *summary*; §7.11's Bandwidth
/// line says both, and says which half is which.
pub const DESCRIPTION: &str =
    "Manuscript: a leaf from a codex whose scripture is the binary's own string table (map: \
     up to 512 strings set verbatim; summary: 46 call edges, one initial per book, one \
     medallion per library)";

/// §7.11's cap names, in §12.3's row order (§7.4.4).
pub const CAP_VERSES: &str = "manuscript_verses";
/// §12.3's second cap for this plate.
pub const CAP_STALKS: &str = "manuscript_stalks";
/// §12.3's third cap for this plate.
pub const CAP_MEDALLIONS: &str = "manuscript_medallions";

// --- the page grid, quoted for the 2048² reference canvas -------------------

/// Head margin.
pub const MARGIN_TOP: f64 = 146.0;
/// Inner (gutter-side) margin.
pub const MARGIN_IN: f64 = 136.0;
/// Outer margin — generous, and where the prickings live (§7.11).
pub const MARGIN_OUT: f64 = 250.0;
/// Lower margin — generous, and where the colophon and the drollery live.
pub const MARGIN_BOT: f64 = 286.0;
/// The gutter between the two columns.
pub const GUTTER: f64 = 128.0;

/// §7.11's grid: "2 columns, **46 ruled lines**".
///
/// Fixed, not derived from the canvas: the leading follows from the writing
/// height and this number, so a 512² leaf and a 4096² leaf are the same page
/// at two scales.
pub const RULED_LINES: usize = 46;

/// §7.11's grid: two columns.
pub const COLUMNS: usize = 2;

/// Body cap height at the reference canvas — [`hand::BODY_CAP_PX`].
pub const CAP_PX: f64 = hand::BODY_CAP_PX;

/// The prototype's leading, in reference pixels — [`Port::proto_leading`].
pub const PROTO_LEADING: f64 = 35.0;

/// Which sheet a render is making.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Leaf {
    /// The plate: everything the binary decided.
    #[default]
    Page,
    /// §11.11.5's control: the ruled sheet, before a word was written.
    Ground,
    /// The ground this plate rejected: the skin, before it was ruled.
    Skin,
}

impl Leaf {
    /// Does this sheet carry the plummet ruling and the prickings?
    #[must_use]
    pub fn ruled(self) -> bool {
        !matches!(self, Leaf::Skin)
    }

    /// Does this sheet carry anything the binary decided?
    #[must_use]
    pub fn written(self) -> bool {
        matches!(self, Leaf::Page)
    }
}

/// Where every line of type sits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    /// Left edge of the first column.
    pub x0: f64,
    /// Top of the writing block — the first rule.
    pub y0: f64,
    /// One column's measure.
    pub column_w: f64,
    /// The gutter between them.
    pub gutter: f64,
    /// Baseline-to-baseline distance.
    pub line_h: f64,
    /// Ruled lines per column — always [`RULED_LINES`].
    pub lines: usize,
    /// Lines of column one that the great initial pushes aside.
    pub initial_rows: usize,
    /// How far it pushes them.
    pub initial_w: f64,
}

impl Grid {
    /// The grid for a canvas, with the great initial's panel already sized.
    #[must_use]
    pub fn new(canvas: &Canvas, initial_rows: usize, initial_w: f64) -> Self {
        Grid::ported(canvas, initial_rows, initial_w, Port::SHIPPED)
    }

    /// The same, under an arbitrary [`Port`].
    #[must_use]
    pub fn ported(canvas: &Canvas, initial_rows: usize, initial_w: f64, port: Port) -> Self {
        let size = f64::from(canvas.size());
        let x0 = canvas.px(MARGIN_IN);
        let y0 = canvas.px(MARGIN_TOP);
        let width = size - x0 - canvas.px(MARGIN_OUT);
        let height = size - y0 - canvas.px(MARGIN_BOT);
        let gutter = canvas.px(GUTTER);
        #[allow(clippy::cast_precision_loss)]
        let line_h = if port.proto_leading {
            canvas.px(PROTO_LEADING)
        } else {
            height / RULED_LINES as f64
        };
        Grid {
            x0,
            y0,
            column_w: (width - gutter) * 0.5,
            gutter,
            line_h,
            lines: RULED_LINES,
            initial_rows,
            initial_w,
        }
    }

    /// Lines on the leaf: [`RULED_LINES`] × [`COLUMNS`].
    #[must_use]
    pub fn total_lines(&self) -> usize {
        self.lines * COLUMNS
    }

    /// Left edge of a column.
    #[must_use]
    pub fn column_x(&self, column: usize) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let offset = (self.column_w + self.gutter) * column as f64;
        self.x0 + offset
    }

    /// Baseline origin and measure for a line of the flow.
    #[must_use]
    pub fn line_box(&self, line: usize) -> (Point, f64) {
        let column = line / self.lines;
        let row = line % self.lines;
        let mut x = self.column_x(column);
        let mut measure = self.column_w;
        if column == 0 && row < self.initial_rows {
            x += self.initial_w;
            measure -= self.initial_w;
        }
        #[allow(clippy::cast_precision_loss)]
        let y = self.y0 + (row as f64 + 1.0) * self.line_h;
        (Point::new(x, y), measure)
    }

    /// Right edge of the writing block.
    #[must_use]
    pub fn block_right(&self) -> f64 {
        self.column_x(1) + self.column_w
    }

    /// Bottom of the writing block — the last rule.
    #[must_use]
    pub fn block_bottom(&self) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let height = self.lines as f64 * self.line_h;
        self.y0 + height
    }
}

/// What one subject's page is made of — the shape every sweep and most tests
/// use, because compiling the text is cheap and setting it is not.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    /// [`scripture::compile`]'s own accounting.
    pub census: Census,
    /// Stalks the vine will grow, after §12.3's cap.
    pub stalks: usize,
    /// Stalks the subject offered.
    pub stalks_offered: usize,
    /// Where the vine came from: `true` when §7.11's degradation clause fired
    /// and it grew from the import or section table rather than the call
    /// graph.
    pub vine_degraded: bool,
    /// Medallions, after §12.3's cap.
    pub medallions: usize,
    /// Distinct libraries the subject offered.
    pub medallions_offered: usize,
    /// Bar-border compartments: one per section (§7.11).
    pub compartments: usize,
    /// The great initial's letter.
    pub initial: char,
    /// Its panel height, in ruled lines.
    pub initial_rows: usize,
    /// The share of the file no function claimed — the drollery's size.
    pub unclaimed: f64,
    /// The §12.3 caps that bound.
    pub caps: CapReport,
}

/// Measure one subject's page.
#[must_use]
pub fn describe(features: &Features) -> Page {
    let (blocks, census) = scripture::compile(features);
    let (stalks, stalks_capped) = ornament::stalks(features);
    let (medallions, medallions_capped) = ornament::medallions_of(features);
    let stalks_offered = offered_stalks(features);
    let medallions_offered = offered_libraries(features);
    let mut caps = CapReport::none();
    caps.record_if(census.verses_capped(), CAP_VERSES);
    caps.record_if(stalks_capped, CAP_STALKS);
    caps.record_if(medallions_capped, CAP_MEDALLIONS);
    Page {
        census,
        stalks: stalks.len(),
        stalks_offered,
        vine_degraded: features
            .code
            .call_edges
            .iter()
            .all(|edge| !matches!(edge.to, exeviz_core::features::CallTarget::Function(_))),
        medallions: medallions.len(),
        medallions_offered,
        compartments: features.container.sections.len().max(1),
        initial: great_letter(&blocks),
        initial_rows: initial_rows(features, &census),
        unclaimed: unclaimed_share(features),
        caps,
    }
}

fn offered_stalks(features: &Features) -> usize {
    let edges = features
        .code
        .call_edges
        .iter()
        .filter(|edge| matches!(edge.to, exeviz_core::features::CallTarget::Function(_)))
        .count();
    if edges > 0 {
        return edges;
    }
    if !features.container.imports.is_empty() {
        return features.container.imports.len();
    }
    features.container.sections.len()
}

fn offered_libraries(features: &Features) -> usize {
    let mut names: Vec<&str> = features
        .container
        .imports
        .iter()
        .map(|import| {
            if import.library.is_empty() {
                "?"
            } else {
                import.library.as_str()
            }
        })
        .collect();
    names.sort_unstable();
    names.dedup();
    names.len()
}

/// The share of the file no function claimed — §7.11's drollery.
#[must_use]
pub fn unclaimed_share(features: &Features) -> f64 {
    let claimed: u64 = features
        .code
        .functions
        .iter()
        .map(|function| function.claimed_len)
        .sum();
    let size = features.input.file_size;
    if size == 0 {
        return 0.0;
    }
    #[allow(clippy::cast_precision_loss)]
    let share = (size.saturating_sub(claimed) as f64) / (size as f64);
    share
}

/// The great initial's panel height, in ruled lines.
///
/// §7.11: "complexity sets the panel's height in lines". With no code tier
/// the degradation clause puts the first book's line count there instead.
#[must_use]
pub fn initial_rows(features: &Features, census: &Census) -> usize {
    let complexity = features
        .code
        .functions
        .iter()
        .map(|function| function.cyclomatic)
        .max();
    let rows = match complexity {
        Some(complexity) => 5.0 + f64::from(complexity.min(400)) / 42.0,
        #[allow(clippy::cast_precision_loss)]
        None => 5.0 + (census.verses.min(400) as f64) / 42.0,
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let rows = rows as usize;
    rows.clamp(5, 9)
}

/// The great initial's letter: the first drawable letter of the first book's
/// first verse (§7.11's degradation clause names the same source).
fn great_letter(blocks: &[Block]) -> char {
    blocks
        .iter()
        .filter_map(|block| match block {
            Block::Body(words, _) => Some(words),
            Block::Rubric(_) => None,
        })
        .flat_map(|words| words.iter())
        .flat_map(|word| word.text.chars())
        .find(char::is_ascii_alphabetic)
        .unwrap_or('I')
        .to_ascii_uppercase()
}

/// **Every parameter this port changed against `archive/proto-manuscript`, as
/// a switch** — §11.8.1 rule 4's reconstruction surface.
///
/// > Hold *every* parameter at the prototype's value — including the ones the
/// > design deliberately changed, reconstructed from a pinned identity — run
/// > the shipped geometry over them, and assert the prototype's published
/// > figures.
///
/// [`Plate::render`] is always [`Port::SHIPPED`], so nothing about the shipped
/// picture depends on which binary is in front of it (§7.2.2). The nine
/// fields are the nine places §7.11 forced a change, kept as a render rather
/// than as a sentence so the comparison is re-measured on every run.
///
/// The two *defects* §7.11 names — the corner compartment and the sausage —
/// are not here: they are [`Bar`] and [`Leafing`], because they are controls
/// for a rule rather than parameters of a port.
///
/// **Rule 4's warning applies to this plate**, and it is why the switch set
/// exists at all: comparing the *shipped* render against §11.11.2's published
/// prototype row is the check that does **not** discriminate. It happens to
/// agree to within 4% (this module's Flatness section), and that agreement is
/// evidence about parameters neither the prototype nor this port changed. The
/// discriminating measurement is `manuscript_corpus`'s
/// `the_prototypes_parameters_reconstruct_a_different_plate`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Port {
    /// Body nib at [`Hand::PROTO_NIB_RATIO`] (0.225) rather than
    /// [`hand::NIB_RATIO`] — an x-height of 2.83 nib widths against §7.11's
    /// 3.6.
    pub heavy_nib: bool,
    /// Feet and heads at the prototype's hand-tuned offsets rather than along
    /// [`Nib::perpendicular`](crate::font::Nib::perpendicular).
    pub proto_feet: bool,
    /// The great initial's pen **thickened** by the widening rather than
    /// thinned, and the widening taken from the advance rather than the ink
    /// (§7.11: "widen the letter and thin the pen").
    pub proto_great_pen: bool,
    /// Diaper vs plaitwork chosen by `cyclomatic` parity rather than by
    /// `instr_count` parity (§7.11's element table).
    pub proto_initial_ground: bool,
    /// Champ penwork sprays counted off `cyclomatic` rather than
    /// `branch_count`.
    pub proto_champ_sprays: bool,
    /// Bar-border compartments from `sections.clamp(5, 12)` and the
    /// prototype's step rule rather than one per section.
    pub proto_compartments: bool,
    /// Eight medallions at the prototype's eight anchors rather than
    /// §12.3's twenty-four on the van der Corput sequence.
    pub proto_medallions: bool,
    /// Vine handedness from the stalk's rank rather than from the callee's
    /// index (§7.11).
    pub proto_handedness: bool,
    /// The leading fixed at 35 reference pixels with the remainder left at
    /// the foot of the block, rather than derived from [`RULED_LINES`].
    pub proto_leading: bool,
}

impl Default for Port {
    fn default() -> Self {
        Port::SHIPPED
    }
}

impl Port {
    /// What [`Plate::render`] draws: §7.11 throughout.
    pub const SHIPPED: Port = Port {
        heavy_nib: false,
        proto_feet: false,
        proto_great_pen: false,
        proto_initial_ground: false,
        proto_champ_sprays: false,
        proto_compartments: false,
        proto_medallions: false,
        proto_handedness: false,
        proto_leading: false,
    };

    /// `archive/proto-manuscript`'s values for all nine.
    pub const PROTOTYPE: Port = Port {
        heavy_nib: true,
        proto_feet: true,
        proto_great_pen: true,
        proto_initial_ground: true,
        proto_champ_sprays: true,
        proto_compartments: true,
        proto_medallions: true,
        proto_handedness: true,
        proto_leading: true,
    };

    /// How many switches are at the prototype's value.
    #[must_use]
    pub fn departures(self) -> usize {
        usize::from(self.heavy_nib)
            + usize::from(self.proto_feet)
            + usize::from(self.proto_great_pen)
            + usize::from(self.proto_initial_ground)
            + usize::from(self.proto_champ_sprays)
            + usize::from(self.proto_compartments)
            + usize::from(self.proto_medallions)
            + usize::from(self.proto_handedness)
            + usize::from(self.proto_leading)
    }
}

/// Plate — manuscript (§7.11).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Manuscript;

impl Plate for Manuscript {
    fn id(&self) -> &'static str {
        ID
    }

    fn version(&self) -> u32 {
        PLATE_VERSION
    }

    fn description(&self) -> &'static str {
        DESCRIPTION
    }

    /// `Tier::Bytes` (§7.11): "this is a `Tier::Bytes` plate because the
    /// string scanner runs regardless". The code tier decides the initials,
    /// the vine and the drollery, and §7.11's degradation clause says what
    /// each of them does without one.
    fn requires(&self) -> Tier {
        Tier::Bytes
    }

    /// `FurnitureMode::Integral` (§7.4.5): the plate "sets a colophon in the
    /// lower margin". `--no-furniture` suppresses it.
    fn furniture_mode(&self) -> FurnitureMode {
        FurnitureMode::Integral
    }

    /// `CostClass::Medium` (§7.11, §7.1: ≤ 30 s at 2048²).
    ///
    /// Measured end to end at 2048², release: 3.80 s / 3.76 s / 3.81 s on
    /// `ls`, `kernel32.dll` and `bat`. That is inside `Fast`'s 15 s ceiling, and the
    /// class stays `Medium` for the reason sediment and interference give:
    /// those are this PR's machine rather than §12.1's reference hardware, the
    /// golden harness renders in `[profile.test]`, and §7.11 declares the
    /// class.
    fn cost(&self) -> CostClass {
        CostClass::Medium
    }

    fn render(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        render_leaf(features, opts, Leaf::Page, Bar::PerEdge, Leafing::Acanthus)
    }

    /// §11.11.5's ground: **the ruled sheet** — everything a scribe had on the
    /// desk before he wrote a word.
    ///
    /// **Kept**, because it is the material and the fixed-population
    /// furniture (§7.2.3's own row for this plate names two of them, "the
    /// ruling" and "the nib"): the vellum and its warmth, the cockling, the
    /// [`vellum::FOLLICLES`] follicles, the [`vellum::STAINS`] stains, the
    /// plummet ruling of all 46 lines, the prickings in the outer margin, the
    /// double bounding lines running off the leaf, and the patina. Every one
    /// of those is a fixed population drawn at a fixed inset, identical on
    /// every binary but for the seed the skin is mottled with — which is
    /// exactly what has to be kept, because [`crate::flatness::measure_ink`]
    /// differences the two renders pixel for pixel and a paper that did not
    /// cancel would be estimated instead (§11.8.1 rule 6).
    ///
    /// **Suppressed**, because the binary decided it: every verse, every
    /// rubric, every versal and punctus, the great initial and its panel, all
    /// the champs, the bar border (its compartment count is
    /// `container.sections`), the marginal vine, the medallions, the drollery
    /// — **and the colophon**, which is furniture but not a fixed population:
    /// it reads the filename, the format, the size and the fingerprint, so it
    /// is cartography's cartouche rather than girih's rules (§11.11.5).
    ///
    /// One builder — [`render_leaf`] with [`Leaf::Ground`] — so the control
    /// cannot drift from the thing it controls.
    fn ground(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        render_leaf(
            features,
            opts,
            Leaf::Ground,
            Bar::PerEdge,
            Leafing::Acanthus,
        )
    }
}

/// §11.11.5's blank-ground control, as a free function.
///
/// # Errors
/// As [`Plate::render`].
pub fn render_ground(features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
    render_leaf(
        features,
        opts,
        Leaf::Ground,
        Bar::PerEdge,
        Leafing::Acanthus,
    )
}

/// **The ground this plate rejected**: the skin, before it was ruled.
///
/// Kept because rejecting it was a measurement, and a measurement that cannot
/// be re-run is a stale citation (§11.8.1 rule 1).
///
/// # Errors
/// As [`Plate::render`].
pub fn render_skin(features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
    render_leaf(features, opts, Leaf::Skin, Bar::PerEdge, Leafing::Acanthus)
}

/// Render the leaf under an arbitrary control — §11.8.1 rule 1's surface.
///
/// # Errors
/// [`RenderError::Canvas`] when the pixmap cannot be allocated, and
/// [`RenderError::MalformedFeatures`] when `identity.fingerprint` is not 64
/// hex characters (via [`PlateSeeds::from_features`]).
pub fn render_leaf(
    features: &Features,
    opts: &RenderOpts,
    leaf: Leaf,
    bar: Bar,
    leafing: Leafing,
) -> Result<RenderOutput, RenderError> {
    render_ported(features, opts, leaf, bar, leafing, Port::SHIPPED)
}

/// Render the leaf under an arbitrary [`Port`] — §11.8.1 rule 4's
/// reconstruction surface.
///
/// # Errors
/// As [`render_leaf`].
pub fn render_ported(
    features: &Features,
    opts: &RenderOpts,
    leaf: Leaf,
    bar: Bar,
    leafing: Leafing,
    port: Port,
) -> Result<RenderOutput, RenderError> {
    let seeds = PlateSeeds::from_features(ID, features)?;
    let mut canvas = Canvas::for_opts(*opts)?;

    let skin = seeds.noise("vellum");
    let mottle = Noise::from_seed(&seeds.layer_seed("vellum"));
    let grain = Noise::from_u64(mottle.lattice(7, 11).to_bits());
    vellum::lay(&mut canvas, mottle, grain, skin.unit(0));
    vellum::stains(&mut canvas, skin, vellum::STAINS);

    let (blocks, census) = scripture::compile(features);
    let initial_rows = initial_rows(features, &census);
    let grid = {
        let probe = Grid::ported(&canvas, initial_rows, 0.0, port);
        #[allow(clippy::cast_precision_loss)]
        let initial_w = (initial_rows as f64) * probe.line_h * 0.94;
        Grid::ported(&canvas, initial_rows, initial_w, port)
    };

    if leaf.ruled() {
        ruling(&mut canvas, &grid);
    }

    let body = if port.heavy_nib {
        Hand {
            nib_ratio: Hand::PROTO_NIB_RATIO,
            proto_feet: port.proto_feet,
            ..Hand::body(canvas.px(CAP_PX))
        }
    } else {
        Hand {
            proto_feet: port.proto_feet,
            ..Hand::body(canvas.px(CAP_PX))
        }
    };
    let mut caps = CapReport::none();

    if leaf.written() {
        let letter = great_letter(&blocks);
        set_text(
            &mut canvas,
            &grid,
            &blocks,
            body,
            &seeds,
            port.proto_champ_sprays,
        );
        caps = illuminate(
            &mut canvas,
            features,
            &seeds,
            &grid,
            &census,
            letter,
            bar,
            leafing,
            port,
        );
        if opts.furniture {
            colophon(&mut canvas, features, body);
        }
    }

    vellum::follicles(&mut canvas, skin, vellum::FOLLICLES);
    vellum::patina(&mut canvas, mottle, skin);

    Ok(RenderOutput::new(canvas.into_pixmap()).with_caps(caps))
}

/// Everything that is not body text, and the caps it bound.
#[allow(clippy::too_many_arguments)]
fn illuminate(
    canvas: &mut Canvas,
    features: &Features,
    seeds: &PlateSeeds,
    grid: &Grid,
    census: &Census,
    letter: char,
    bar: Bar,
    leafing: Leafing,
    port: Port,
) -> CapReport {
    let noise = seeds.noise("illumination");
    let border = border_of(canvas, grid);
    let (stalks, stalks_capped) = ornament::stalks(features);
    let (medallions, medallions_capped) = ornament::medallions_of(features);

    ornament::vine(
        canvas,
        &stalks,
        border,
        noise,
        leafing,
        port.proto_handedness,
    );
    // §7.11: "one run per `container.sections` entry". A subject with no
    // section table at all still gets a frame, because §7.11's Sparse line
    // makes the border one of the three things that hold the composition.
    let sections = features.container.sections.len().max(1);
    let compartments = if port.proto_compartments {
        ornament::proto_compartment_count(border, sections)
    } else {
        sections
    };
    ornament::bar_border(canvas, compartments, border, noise, bar);
    let shown = if port.proto_medallions {
        medallions.len().min(ornament::PROTO_MEDALLIONS)
    } else {
        medallions.len()
    };
    ornament::medallions(
        canvas,
        &medallions[..shown],
        border,
        noise,
        port.proto_medallions,
    );
    great_initial(canvas, features, grid, census, letter, noise, port);
    ornament::drollery(
        canvas,
        unclaimed_share(features),
        border.y1 + canvas.px(86.0),
        leafing,
    );

    let mut caps = CapReport::none();
    caps.record_if(census.verses_capped(), CAP_VERSES);
    caps.record_if(stalks_capped, CAP_STALKS);
    caps.record_if(medallions_capped, CAP_MEDALLIONS);
    caps
}

/// The great initial's panel, and the function that decides it.
#[allow(clippy::too_many_arguments)]
fn great_initial(
    canvas: &mut Canvas,
    features: &Features,
    grid: &Grid,
    census: &Census,
    letter: char,
    noise: LayerNoise,
    port: Port,
) {
    let pad = canvas.px(7.0);
    let x0 = grid.x0;
    let y0 = grid.y0 + canvas.px(2.0);
    let x1 = x0 + grid.initial_w - pad * 2.0;
    #[allow(clippy::cast_precision_loss)]
    let y1 = y0 + grid.initial_rows as f64 * grid.line_h - pad;

    let top = features
        .code
        .functions
        .iter()
        .max_by_key(|function| (function.cyclomatic, function.instr_count, function.index));
    // §7.11's degradation clause: with no code tier the panel is the first
    // book's, so the two quantities come from the book's own line count.
    #[allow(clippy::cast_possible_truncation)]
    let book_lines = census.verses.min(u32::MAX as usize) as u32;
    let complexity = top.map_or(book_lines.max(1), |function| function.cyclomatic);
    let instructions = top.map_or(book_lines, |function| function.instr_count);

    ornament::great_initial(
        canvas,
        letter,
        complexity,
        if port.proto_initial_ground {
            complexity
        } else {
            instructions
        },
        (x0, y0, x1, y1),
        noise,
        port.proto_great_pen,
    );
}

/// The rectangle the bar border runs along.
fn border_of(canvas: &Canvas, grid: &Grid) -> ornament::Border {
    let inset = canvas.px(27.0);
    ornament::Border {
        x0: grid.x0 - inset,
        y0: grid.y0 - inset,
        x1: grid.block_right() + inset,
        y1: grid.block_bottom() + inset,
        bar: canvas.px(17.0),
    }
}

/// The explicit: what the scribe writes at the foot of the leaf (§7.4.5's
/// `Integral` contents, in this plate's own typography).
fn colophon(canvas: &mut Canvas, features: &Features, body: Hand) {
    let size = f64::from(canvas.size());
    let pen = Hand {
        cap_px: body.cap_px * 1.02,
        ..body
    };
    let text = colophon_text(features);
    let width = pen.width_of(&text);
    let origin = Point::new((size - width) * 0.5, size - canvas.px(44.0));
    draw_run(canvas, &text, origin, pen, ink::vermilion());
}

/// The colophon's text — the same string the plate draws, so a test can read
/// it without rasterising (§7.4.5's five required contents).
#[must_use]
pub fn colophon_text(features: &Features) -> String {
    let kind = match features.identity.kind {
        FingerprintKind::Semantic => 'S',
        FingerprintKind::ByteOnly => 'B',
    };
    let fingerprint: String = features
        .identity
        .fingerprint
        .chars()
        .take(COLOPHON_FINGERPRINT_CHARS)
        .collect();
    scripture::sanitize(&format!(
        "Explicit \u{b7} {} \u{b7} {} \u{b7} {fingerprint} {kind} \u{b7} {ID} v{PLATE_VERSION} \
         \u{b7} exeviz {}",
        transliterate_latin1(&features.input.filename),
        subject_line(features),
        transliterate_latin1(&features.tool_version),
    ))
}

/// §7.11's "twelve hex of the fingerprint".
pub const COLOPHON_FINGERPRINT_CHARS: usize = 12;

/// `ELF64 x86_64 · 5,242,880 bytes`, or §7.4.5's raw-salvage form.
fn subject_line(features: &Features) -> String {
    let bytes = grouped(features.input.file_size);
    match features.input.format {
        BinaryFormat::Raw => format!("RAW \u{b7} {bytes} bytes"),
        format => format!(
            "{} {} \u{b7} {bytes} bytes",
            format_name(format),
            arch_name(&features.input.arch)
        ),
    }
}

fn format_name(format: BinaryFormat) -> &'static str {
    match format {
        BinaryFormat::Elf32 => "ELF32",
        BinaryFormat::Elf64 => "ELF64",
        BinaryFormat::Pe32 => "PE32",
        BinaryFormat::Pe32Plus => "PE32+",
        BinaryFormat::Raw => "RAW",
    }
}

fn arch_name(arch: &Arch) -> String {
    match arch {
        Arch::X86 => "x86".to_owned(),
        Arch::X86_64 => "x86_64".to_owned(),
        Arch::Other(name) => transliterate_latin1(name),
    }
}

/// `12,345` — grouped decimals, the way a scribe would not have written them
/// and a modern colophon does.
fn grouped(value: u64) -> String {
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

/// Plummet ruling and pricking — the scribe's scaffolding, left visible as it
/// always is (§7.11).
fn ruling(canvas: &mut Canvas, grid: &Grid) {
    let size = f64::from(canvas.size());
    let hair = canvas.px(0.9);
    // Horizontal writing lines, drawn across both columns.
    for row in 0..=grid.lines {
        #[allow(clippy::cast_precision_loss)]
        let y = grid.y0 + row as f64 * grid.line_h;
        for column in 0..COLUMNS {
            let x = grid.column_x(column);
            if let Some(path) = polyline_path(&[Point::new(x, y), Point::new(x + grid.column_w, y)])
            {
                canvas.stroke_path(&path, ink::rule(), hair);
            }
        }
    }
    // Double bounding lines, running the height of the leaf (§7.11: "running
    // off the leaf").
    let mut bounds = Vec::new();
    for column in 0..COLUMNS {
        let x = grid.column_x(column);
        bounds.push(x - canvas.px(7.0));
        bounds.push(x);
        bounds.push(x + grid.column_w);
        bounds.push(x + grid.column_w + canvas.px(7.0));
    }
    for x in bounds {
        if let Some(path) = polyline_path(&[Point::new(x, 0.0), Point::new(x, size)]) {
            canvas.stroke_path(&path, ink::rule(), hair);
        }
    }
    // Horizontal bounding lines above and below the block.
    for y in [
        grid.y0 - canvas.px(7.0),
        grid.y0,
        grid.block_bottom(),
        grid.block_bottom() + canvas.px(7.0),
    ] {
        if let Some(path) = polyline_path(&[Point::new(0.0, y), Point::new(size, y)]) {
            canvas.stroke_path(&path, ink::rule(), hair);
        }
    }
    // Prickings in the outer margin.
    let prick_x = size - canvas.px(MARGIN_OUT * 0.34);
    for row in 0..=grid.lines {
        #[allow(clippy::cast_precision_loss)]
        let y = grid.y0 + row as f64 * grid.line_h;
        let mut builder = PathBuilder::new();
        #[allow(clippy::cast_possible_truncation)]
        builder.push_circle(prick_x as f32, y as f32, canvas.px(1.6) as f32);
        if let Some(path) = builder.finish() {
            canvas.fill_path(&path, ink::prick());
        }
    }
}

/// One word placed on a line.
struct Placed {
    word: Word,
    x: f64,
}

/// Break the blocks into lines and write them.
fn set_text(
    canvas: &mut Canvas,
    grid: &Grid,
    blocks: &[Block],
    body: Hand,
    seeds: &PlateSeeds,
    proto_sprays: bool,
) {
    let jitter = seeds.noise("hand");
    let space = body.advance(' ') * 0.66;
    let total = grid.total_lines();
    let mut line = 0_usize;
    let mut first_body = true;

    for block in blocks {
        if line >= total {
            break;
        }
        match block {
            Block::Rubric(words) => {
                let (origin, measure) = grid.line_box(line);
                #[allow(clippy::cast_precision_loss)]
                let natural: f64 = words.iter().map(|word| word_width(word, body)).sum::<f64>()
                    + space * 1.7 * (words.len().saturating_sub(1)) as f64;
                let mut x = origin.x + (measure - natural).max(0.0) * 0.5;
                let placed: Vec<Placed> = words
                    .iter()
                    .map(|word| {
                        let at = Placed {
                            word: word.clone(),
                            x,
                        };
                        x += word_width(word, body) + space * 1.7;
                        at
                    })
                    .collect();
                write_line(canvas, &placed, origin.y, body, jitter, line as u64, true);
                line += 1;
            }
            Block::Body(words, champ) => {
                let mut queue: VecDeque<Word> = words.iter().cloned().collect();
                let mut champ_lines = 0_usize;
                let mut champ_indent = 0.0;
                let champ_start = line;
                // The head of the page already has the great initial; a champ
                // there would only crowd it.
                if let (Some(champ), false) = (champ, first_body) {
                    let rows = champ_rows(*champ);
                    if line + rows <= total {
                        let (origin, _) = grid.line_box(line);
                        #[allow(clippy::cast_precision_loss)]
                        let side = grid.line_h * rows as f64 * 0.95;
                        champ_indent = side + canvas.px(8.0);
                        champ_lines = rows;
                        ornament::champ_initial(
                            canvas,
                            Point::new(origin.x, origin.y - grid.line_h * 0.74),
                            side,
                            *champ,
                            jitter,
                            line as u64,
                            proto_sprays,
                        );
                    }
                }
                first_body = false;
                while !queue.is_empty() && line < total {
                    let (origin, measure) = grid.line_box(line);
                    let (origin, measure) = if champ_lines > 0 {
                        champ_lines -= 1;
                        (
                            Point::new(origin.x + champ_indent, origin.y),
                            measure - champ_indent,
                        )
                    } else {
                        (origin, measure)
                    };
                    let mut run: Vec<Word> = Vec::new();
                    let mut natural = 0.0;
                    while let Some(word) = queue.front() {
                        let width = word_width(word, body);
                        let with_space = if run.is_empty() {
                            width
                        } else {
                            natural + space + width
                        };
                        if !run.is_empty() && with_space > measure {
                            break;
                        }
                        if run.is_empty() && width > measure {
                            // Longer than the whole measure: break it with a
                            // hyphen, as a scribe does.
                            let word = queue.pop_front().expect("front exists");
                            let (head, tail) = split_word(&word, body, measure);
                            if let Some(tail) = tail {
                                queue.push_front(tail);
                            }
                            natural = word_width(&head, body);
                            run.push(head);
                            break;
                        }
                        natural = with_space;
                        run.push(queue.pop_front().expect("front exists"));
                    }
                    if run.is_empty() {
                        break;
                    }
                    let last_of_block = queue.is_empty();
                    let gaps = run.len().saturating_sub(1);
                    let slack = measure - natural;
                    #[allow(clippy::cast_precision_loss)]
                    let stretch =
                        if gaps > 0 && !last_of_block && slack < space * 1.15 * gaps as f64 {
                            slack / gaps as f64
                        } else {
                            0.0
                        };
                    let mut x = origin.x;
                    let placed: Vec<Placed> = run
                        .into_iter()
                        .map(|word| {
                            let width = word_width(&word, body);
                            let at = Placed { word, x };
                            x += width + space + stretch;
                            at
                        })
                        .collect();
                    write_line(canvas, &placed, origin.y, body, jitter, line as u64, false);
                    if queue.is_empty() {
                        // The scribe reaches the end of his book part-way
                        // along a line and fills the rest, as he must, or the
                        // ruling shows.
                        let end = placed
                            .last()
                            .map_or(origin.x, |last| last.x + word_width(&last.word, body));
                        line_filler(
                            canvas,
                            end,
                            origin.x + measure,
                            origin.y,
                            body,
                            jitter,
                            line as u64,
                        );
                    }
                    line += 1;
                }
                // A short book must not let the next champ land on this one.
                if champ_indent > 0.0 {
                    let reserved = champ_start + champ_lines_reserved(champ_indent, grid);
                    while line < reserved && line < total {
                        let (origin, measure) = grid.line_box(line);
                        line_filler(
                            canvas,
                            origin.x + champ_indent,
                            origin.x + measure,
                            origin.y,
                            body,
                            jitter,
                            line as u64,
                        );
                        line += 1;
                    }
                }
            }
        }
    }
}

/// How many lines a champ stands: §7.11's "complexity sets height".
#[must_use]
pub fn champ_rows(champ: Champ) -> usize {
    (2 + usize::from(champ.complexity > 26)).min(3)
}

/// A line filler: a chain of alternating lozenges closing a short line, the
/// way a rubricator does so the ruling does not show through.
fn line_filler(
    canvas: &mut Canvas,
    from: f64,
    to: f64,
    baseline: f64,
    body: Hand,
    jitter: LayerNoise,
    salt: u64,
) {
    let start = from + body.advance(' ') * 1.4;
    if to - start < body.cap_px * 2.2 {
        return;
    }
    let y = baseline - body.cap_px * 0.36;
    let pitch = body.cap_px * 0.62;
    let radius = pitch * 0.34;
    if let Some(path) = polyline_path(&[Point::new(start, y), Point::new(to, y)]) {
        canvas.stroke_path(&path, ink::fade(ink::vermilion(), 0.7), canvas.px(1.2));
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let count = ((to - start) / pitch).floor() as u64;
    for slot in 0..count {
        #[allow(clippy::cast_precision_loss)]
        let cx = start + pitch * (slot as f64 + 0.5);
        let colour = if (slot + jitter.below(salt, 2)) % 2 == 0 {
            ink::vermilion()
        } else {
            ink::lapis()
        };
        let wobble = jitter.amplitude(salt * 37 + slot, radius * 0.16);
        if let Some(path) = crate::canvas::polygon_path(&[
            Point::new(cx, y - radius + wobble),
            Point::new(cx + radius * 0.72, y),
            Point::new(cx, y + radius + wobble),
            Point::new(cx - radius * 0.72, y),
        ]) {
            canvas.fill_path(&path, colour);
        }
    }
}

/// How many lines a champ of this indent occupies.
fn champ_lines_reserved(indent: f64, grid: &Grid) -> usize {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let lines = (indent / grid.line_h).round() as usize;
    lines.max(2)
}

/// Where the enlarged letter of a versal falls: the first character worth
/// enlarging.
///
/// Leading punctuation — and `__underscore_prefixes` are nothing but leading
/// punctuation — is coloured but left at body size.
#[must_use]
pub fn versal_split(text: &str) -> (usize, Option<char>) {
    for (index, ch) in text.chars().enumerate() {
        if ch.is_ascii_alphanumeric() {
            return (index, Some(ch));
        }
    }
    (0, None)
}

fn word_width(word: &Word, body: Hand) -> f64 {
    let mut width = 0.0;
    if word.versal.is_some() {
        let (at, letter) = versal_split(&word.text);
        for (index, ch) in word.text.chars().enumerate() {
            width += if index == at && letter.is_some() {
                versal_hand(body).advance(ch) + body.advance(' ') * 0.14
            } else {
                body.advance(ch)
            };
        }
    } else {
        for ch in word.text.chars() {
            width += body.advance(ch);
        }
    }
    if word.punctus.is_some() {
        width += body.advance('\u{b7}');
    }
    width
}

/// The versal's pen: the same hand, larger, and a shade wider.
#[must_use]
pub fn versal_hand(body: Hand) -> Hand {
    Hand {
        cap_px: body.cap_px * 1.46,
        nib_ratio: body.nib_ratio * 1.02,
        condense: body.condense * 1.05,
        foot: body.foot * 1.15,
        ..body
    }
}

fn voice_color(voice: Voice) -> Color {
    match voice {
        Voice::Text => ink::iron_gall(),
        Voice::Red => ink::vermilion(),
        Voice::Blue => ink::lapis(),
        Voice::Gold => ink::gold(),
    }
}

/// The same voice, with the body ink varying line by line the way a pen
/// varies as it is dipped and run dry (§7.11's waver).
fn voice_color_at(voice: Voice, jitter: LayerNoise, line: u64) -> Color {
    match voice {
        Voice::Text => ink::mix(
            ink::iron_gall(),
            ink::rusty(),
            0.05 + 0.26 * jitter.unit(line * 5 + 3),
        ),
        other => voice_color(other),
    }
}

/// Write one already-measured line.
fn write_line(
    canvas: &mut Canvas,
    placed: &[Placed],
    baseline: f64,
    body: Hand,
    jitter: LayerNoise,
    line_index: u64,
    rubric: bool,
) {
    // §7.11's waver: "each line riding a little above or below its rule, each
    // word a little more".
    let drift = jitter.amplitude(line_index, 0.9) * body.cap_px * 0.035;
    for (slot, entry) in placed.iter().enumerate() {
        let word = &entry.word;
        let mut x = entry.x;
        let y = baseline
            + drift
            + jitter.amplitude(line_index * 97 + slot as u64, 1.0) * body.cap_px * 0.018;
        let voice = if rubric { Voice::Red } else { word.voice };
        match word.versal {
            Some(versal) => {
                let (at, letter) = versal_split(&word.text);
                for (index, ch) in word.text.chars().enumerate() {
                    let notabilior = index == at && letter.is_some();
                    let pen = if notabilior { versal_hand(body) } else { body };
                    let colour = if index <= at {
                        voice_color(versal)
                    } else {
                        voice_color_at(voice, jitter, line_index)
                    };
                    if index <= at && versal == Voice::Gold {
                        draw_gilt(canvas, ch, Point::new(x, y), pen);
                    } else {
                        draw_run(canvas, &ch.to_string(), Point::new(x, y), pen, colour);
                    }
                    x += pen.advance(ch);
                    if notabilior {
                        x += body.advance(' ') * 0.14;
                    }
                }
            }
            None => {
                draw_run(
                    canvas,
                    &word.text,
                    Point::new(x, y),
                    body,
                    voice_color_at(voice, jitter, line_index),
                );
                x += body.width_of(&word.text);
            }
        }
        if let Some(punctus) = word.punctus {
            draw_run(
                canvas,
                "\u{b7}",
                Point::new(x, y),
                body,
                voice_color(punctus),
            );
        }
    }
}

/// Ink a run: the nib track, plus a hairline over the skeleton so that strokes
/// running parallel to the nib do not vanish.
fn draw_run(canvas: &mut Canvas, text: &str, origin: Point, pen: Hand, color: Color) {
    let polylines = pen.polylines(text, origin);
    if let Some(path) = hand::skeleton_path(&polylines) {
        canvas.stroke_path(&path, color, (pen.nib().width * 0.20).max(canvas.px(0.85)));
    }
    if let Some(path) = hand::nib_path(&polylines, pen.nib()) {
        canvas.fill_path_shaded(
            &path,
            tiny_skia::Shader::SolidColor(color),
            FillRule::Winding,
            Transform::identity(),
        );
    }
}

/// A gilded letter: leaf, bounded by the fine dark line leaf always needs.
///
/// §7.4.1 rule 2 — filled twice, never stroked.
fn draw_gilt(canvas: &mut Canvas, ch: char, origin: Point, pen: Hand) {
    let text = ch.to_string();
    let polylines = pen.polylines(&text, origin);
    let (edge, fill) = crate::font::nib::layers(&polylines, pen.nib(), canvas.px(0.75));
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
                0.5,
            ),
            FillRule::Winding,
            Transform::identity(),
        );
    }
}

/// Split a word too long for the measure, hyphenating.
fn split_word(word: &Word, body: Hand, measure: f64) -> (Word, Option<Word>) {
    let chars: Vec<char> = word.text.chars().collect();
    let mut width = 0.0;
    let hyphen = body.advance('-');
    let mut cut = 0_usize;
    for (index, ch) in chars.iter().enumerate() {
        let step = if index == 0 && word.versal.is_some() {
            versal_hand(body).advance(*ch)
        } else {
            body.advance(*ch)
        };
        if width + step + hyphen > measure && index > 0 {
            break;
        }
        width += step;
        cut = index + 1;
    }
    if cut == 0 || cut >= chars.len() {
        return (word.clone(), None);
    }
    let head = Word {
        text: chars[..cut].iter().collect::<String>() + "-",
        voice: word.voice,
        versal: word.versal,
        punctus: None,
    };
    let tail = Word {
        text: chars[cut..].iter().collect(),
        voice: word.voice,
        versal: None,
        punctus: word.punctus,
    };
    (head, Some(tail))
}
