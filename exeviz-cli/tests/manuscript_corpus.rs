//! The manuscript plate over the committed corpus (design §7.11, §12.3,
//! §11.11.5; PR 23).
//!
//! # Why this file exists
//!
//! Six things this plate owes cannot be checked beside the plate, because
//! `exeviz-render`'s own tests resolve `exeviz-core` with `types-only` — the
//! B1 boundary working as intended (§2.3) — and all six need a real analysis:
//!
//! 1. **§12.3's three caps on real material**, and §11.8.1 rule 3's *pair* for
//!    the one of them a committed fixture binds.
//! 2. **§7.11's elision claim, measured at the shipped constants** rather than
//!    repeated (§11.8.1 rule 4). It does not survive as written, and
//!    [`the_elision_rate_is_a_distribution_and_not_one_subject`] is what
//!    re-measures the *replacement* on every run — which is the clause
//!    §11.8.1 rule 1 added after PR 22 answered a falsified claim with one
//!    subject's extremum.
//! 3. **§11.11.5's blank-ground control**, which needs the committed freeze,
//!    the real fixtures and the shared metric at once — and the measurement
//!    that rejected the other candidate ground.
//! 4. **The evidence that the two frozen instruments have grip**, which is
//!    measured by rendering regressions and is therefore plate-specific.
//! 5. **§11.8.1 rule 4's parameter reconstruction**, which needs the shipped
//!    geometry run over `archive/proto-manuscript`'s nine parameter values on
//!    subjects a golden covers.
//! 6. **The hostile-input treatment end to end**, because the interesting
//!    inputs are the ones a *real* binary produces — a string table of
//!    `.text` bytes that happen to be printable, a UTF-16 run, a name the
//!    font cannot draw.
//!
//! # What is *not* here
//!
//! The mechanisms. The pen is trigonometry, the grid is arithmetic and the
//! display rules are pure functions of a string; all of those are measured in
//! `exeviz-render/src/plates/manuscript/tests.rs`, against controls.

mod support;

use exeviz_core::analysis;
use exeviz_core::features::{Features, StringKind};
use exeviz_render::flatness::{self, Flatness, Ink};
use exeviz_render::plate::{FurnitureMode, Plate, RenderOpts};
use exeviz_render::plates::manuscript::ornament::{Bar, Leafing};
use exeviz_render::plates::manuscript::{
    self, ornament, scripture, Leaf, Manuscript, Port, CAP_MEDALLIONS, CAP_STALKS, CAP_VERSES,
};

use support::{fixtures_dir, FAST_FIXTURES};

/// **Every fixture the golden plan renders this plate at**: the fast four
/// plus §11.3's six full-set fixtures, plus the three the `Tier::Code` plates
/// decline and this `Tier::Bytes` plate does not.
const PLAN_FIXTURES: [&str; 13] = [
    "elf/elf64-x86_64-dyn.elf",
    "elf/elf64-x86_64-codegen.elf",
    "elf/elf64-x86_64-sparse.elf",
    "pe/pe64-x86_64.exe",
    "elf/elf64-x86_64-so.elf",
    "elf/elf64-x86_64-so-noentry.elf",
    "elf/elf64-x86_64-static-stripped.elf",
    "elf/elf64-x86_64-pie-unstripped.elf",
    "elf/elf32-i386-dyn.elf",
    "pe/pe32-i386.dll",
    "elf/elf64-aarch64-dyn.elf",
    "elf/elf64be-ppc64-exec.elf",
    "pe/pe64-x86_64-packed.exe",
];

/// The fast size, which is also what the freeze is measured at (§11.3).
const SIZE: u32 = 512;

/// This plate's `FurnitureMode`, which decides the content rectangle every
/// measurement here is taken over (§11.11.1).
const MODE: FurnitureMode = FurnitureMode::Integral;

/// Analyse one fixture, or `None` for an input §9.1 refuses to identify.
fn analyze(relative: &str) -> Option<Features> {
    let path = fixtures_dir().join(relative);
    let data = std::fs::read(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
    analysis::analyze(&data, relative).ok()
}

fn opts() -> RenderOpts {
    RenderOpts::new(SIZE, true)
}

fn show(measured: Flatness) -> String {
    format!(
        "M {:7.3} / F {:6.2}%",
        measured.median_sigma, measured.flat_percent
    )
}

fn show_ink(measured: Ink) -> String {
    format!(
        "ink {:7.4}% / depth {:7.3}",
        measured.coverage, measured.depth
    )
}

fn render(features: &Features) -> exeviz_render::Pixmap {
    Manuscript
        .render(features, &opts())
        .expect("a render")
        .pixmap
}

fn ground(features: &Features) -> exeviz_render::Pixmap {
    Manuscript
        .ground(features, &opts())
        .expect("a ground")
        .pixmap
}

// ---------------------------------------------------------------------------
// §7.11's census, over real material
// ---------------------------------------------------------------------------

/// **What each committed subject actually sets**, printed so a reader can
/// re-read the numbers this plate's documentation quotes rather than trust
/// them.
///
/// The assertions are the invariants §7.11 states: a verse per drawable
/// record, a champ per book, one compartment per section, and a page that
/// never sets more than the schema carries.
///
/// Mutation: dropping the `.max(1)` from the compartment count fails with
/// *"malformed/empty.bin sets 0 compartments; §7.11's Sparse line makes the
/// border one of the three things that hold the composition"* — on an input
/// with no section table at all, the border would vanish and the leaf would
/// be a blank sheet with a colophon.
#[test]
fn the_census_over_the_corpus_is_what_the_design_says() {
    let mut seen = 0_usize;
    for relative in PLAN_FIXTURES {
        let Some(features) = analyze(relative) else {
            continue;
        };
        seen += 1;
        let page = manuscript::describe(&features);
        eprintln!(
            "manuscript census: {relative:<40} verses {:>3}/{:<3} mute {:>2} books {:>2} \
             champs {:>2} elided {:>3} versals {:>3} (gilt {:>3}) stalks {:>2}/{:<4} \
             medallions {:>2} compartments {:>2} initial {:?}",
            page.census.verses,
            page.census.offered,
            page.census.mute,
            page.census.books,
            page.census.champs,
            page.census.elided,
            page.census.versals,
            page.census.gilt,
            page.stalks,
            page.stalks_offered,
            page.medallions,
            page.compartments,
            page.initial,
        );
        assert!(
            page.census.verses + page.census.mute == page.census.kept,
            "{relative}: {} verses + {} mute is not {} records",
            page.census.verses,
            page.census.mute,
            page.census.kept
        );
        assert_eq!(
            page.census.champs, page.census.books,
            "{relative}: {} books but {} champs",
            page.census.books, page.census.champs
        );
        assert_eq!(
            page.census.overlong, 0,
            "{relative}: a `verify()`-clean sidecar cannot reach the verse clamp"
        );
        assert!(
            page.compartments >= 1,
            "{relative} sets {} compartments; §7.11's Sparse line makes the border one of the \
             three things that hold the composition",
            page.compartments
        );
        assert_eq!(
            page.compartments,
            features.container.sections.len().max(1),
            "{relative}: §7.11 asks for one run per section"
        );
    }
    assert!(seen >= 10, "only {seen} fixtures analysed");
}

/// **§7.11's Elision claim, re-measured — and the replacement it needed**
/// (§11.8.1 rule 1's replacement-claim clause, rule 4's tell).
///
/// §7.11 said, before this PR amended it: *"a binary's string table is
/// hundreds of near-duplicates — bat's five hundred longest strings are all
/// paths under one .cargo/registry/src/index.crates.io-…/ stem"*. Measured on
/// the `bat` the gallery is cut from, **132 of the 512 sampled strings**
/// (25.8%) are paths under that stem and the longest entries are regex
/// alternations, not paths. The illustration is false; the mechanism is not.
///
/// **The replacement is a population.** Elision fires on **0.0% of set verses
/// on every one of the thirteen committed inputs this plate renders** — the
/// ten x86 fixtures of §11.3's plan plus the aarch64, ppc64 and packed
/// subjects a `Tier::Bytes` plate does not decline — on **1.6%** of `ls`, on
/// **1.2%** of `kernel32.dll` and on **47.7%** of `bat`. Sixteen subjects, of
/// which `bat` is the extremum: **29.8× the next highest at the rates as
/// printed**, 30.6× on the unrounded counts (244/511 against 8/512). That is
/// the finding rather than an embarrassment: the rule is for one subject
/// class, and §7.11's own Sparse line already names it. PR 22 replaced a
/// falsified claim with one subject's extremum one commit after writing the
/// rule against it; this is the same shape of claim, stated as the
/// distribution.
///
/// The corpus half is what CI can re-measure — the three dogfood figures need
/// binaries the corpus does not carry (§11.11.6 prices that at three 2048²
/// renders per plate per run) and are reproduced with
/// `cargo run --release --example manuscript_sweep`.
///
/// Mutation: lowering [`scripture::ELIDE_MIN`] from 14 to 4 fails with
/// *"elf/elf64-x86_64-sparse.elf elides 231 of 316 verses; the committed
/// corpus is the population where this rule is inert"*.
#[test]
fn the_elision_rate_is_a_distribution_and_not_one_subject() {
    let mut worst = 0.0_f64;
    for relative in PLAN_FIXTURES {
        let Some(features) = analyze(relative) else {
            continue;
        };
        let page = manuscript::describe(&features);
        if page.census.verses == 0 {
            continue;
        }
        #[allow(clippy::cast_precision_loss)]
        let rate = 100.0 * page.census.elided as f64 / page.census.verses as f64;
        eprintln!(
            "manuscript elision: {relative:<40} {:>3} of {:<3} verses ({rate:.1}%)",
            page.census.elided, page.census.verses,
        );
        assert!(
            page.census.elided == 0,
            "{relative} elides {} of {} verses; the committed corpus is the population where \
             this rule is inert",
            page.census.elided,
            page.census.verses
        );
        worst = worst.max(rate);
    }
    assert!(
        worst < 1e-9,
        "the committed corpus's elision rate is {worst:.2}%, not 0"
    );
    assert_eq!(
        PLAN_FIXTURES.len(),
        13,
        "the population this test measures is the thirteen inputs the plan renders"
    );
    // …and the mechanism is live, which a rate of zero on its own does not
    // say: the same rule on a `bat`-shaped table elides nearly half of it.
    let stem = "/build/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/";
    let mut previous = String::new();
    let mut elided = 0_usize;
    for crate_name in [
        "aho-corasick-1.1.3",
        "clap-4.5.4",
        "regex-1.10.4",
        "syn-2.0.60",
    ] {
        let full = format!("{stem}{crate_name}");
        let (_, cut) = scripture::abbreviate(&previous, &full);
        elided += usize::from(cut);
        previous = full;
    }
    assert_eq!(elided, 3, "three of four crate paths share the stem");
}

/// **The prototype's champ sprays were two of §7.11's three quantities, and
/// this is the measurement that says so** (review F4).
///
/// §7.11 puts `cyclomatic` on the champ's *height*, `instr_count` on its
/// *ground* and `branch_count` on its *sprays*. The prototype counted the
/// sprays with `clamp(3, 14)` on the raw count, and over every champ this
/// corpus and the three dogfood subjects have, that clamp answers the **same
/// number** for `cyclomatic` and for `branch_count` — so the third quantity
/// reached the page nowhere.
///
/// The first round of this PR cited the wrong evidence for a right
/// diagnosis: it quoted the `proto_champ_sprays` switch at "0.00% of pixels
/// on every subject", which measures the *shipped* map against the
/// prototype's (0.05–0.10%, printed by this file's own grip test) and was
/// 0.00% only on `bat`, which has one book and therefore no champ at all.
/// This is the quantity the claim is about, re-measured every run.
///
/// Mutation: restoring `clamp(3, 14)` in [`ornament::spray_count`] fails with
/// *"elf/elf64-x86_64-codegen.elf draws 1 distinct spray counts under the
/// shipped map"* — one, where §7.11 wants `branch_count` to decide.
#[test]
fn the_prototypes_champ_sprays_were_two_quantities_in_one() {
    let mut agreed = 0_usize;
    let mut champs = 0_usize;
    for relative in PLAN_FIXTURES {
        let Some(features) = analyze(relative) else {
            continue;
        };
        let mut ranked: Vec<&exeviz_core::features::Function> =
            features.code.functions.iter().collect();
        ranked.sort_by(|a, b| {
            b.cyclomatic
                .cmp(&a.cyclomatic)
                .then_with(|| b.instr_count.cmp(&a.instr_count))
                .then_with(|| a.index.cmp(&b.index))
        });
        // The champs are the functions after the great initial's, one per book.
        let books = manuscript::describe(&features).census.books;
        let taken: Vec<&exeviz_core::features::Function> =
            ranked.iter().skip(1).take(books).copied().collect();
        if taken.is_empty() {
            continue;
        }
        let proto = |count: u32| usize::try_from(count.min(14)).unwrap_or(14).max(3);
        let mut shipped: Vec<usize> = taken
            .iter()
            .map(|function| ornament::spray_count(function.branch_count))
            .collect();
        let mut proto_branch: Vec<usize> = taken.iter().map(|f| proto(f.branch_count)).collect();
        let proto_cyclomatic: Vec<usize> = taken.iter().map(|f| proto(f.cyclomatic)).collect();
        champs += taken.len();
        if proto_branch == proto_cyclomatic {
            agreed += taken.len();
        }
        shipped.sort_unstable();
        shipped.dedup();
        proto_branch.sort_unstable();
        proto_branch.dedup();
        eprintln!(
            "manuscript sprays: {relative:<40} shipped {shipped:?} · prototype {proto_branch:?} \
             (identical to its `cyclomatic` answer: {})",
            proto_branch == {
                let mut other = proto_cyclomatic.clone();
                other.sort_unstable();
                other.dedup();
                other
            }
        );
        assert_eq!(
            proto_branch.len(),
            1,
            "{relative}: the prototype's clamp gave {} distinct answers, not one",
            proto_branch.len()
        );
        assert!(
            proto_branch[0] == 3 || proto_branch[0] == 14,
            "{relative}: the prototype's clamp answered {}, which is neither of its two ends",
            proto_branch[0]
        );
        // The shipped map is what makes `branch_count` decide: on a subject
        // whose champs differ in branches, the answers differ too.
        let spread = taken
            .iter()
            .map(|f| f.branch_count)
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        if spread > 1 {
            assert!(
                shipped.len() > 1,
                "{relative} draws {} distinct spray counts under the shipped map",
                shipped.len()
            );
        }
    }
    assert_eq!(
        agreed,
        champs,
        "the prototype's clamp answered differently for `cyclomatic` and `branch_count` on \
         {} of {champs} champs",
        champs - agreed
    );
    assert!(champs >= 40, "only {champs} champs measured");
}

// ---------------------------------------------------------------------------
// §12.3's caps on real material (§11.8.1 rule 3)
// ---------------------------------------------------------------------------

/// **§11.8.1 rule 3's pair, on the one cap the corpus binds.**
///
/// > a render that binds one reports it, and a render that does not is
/// > missing the key entirely — a channel that always reports and a channel
/// > that never does are both vacuous, and only the pair distinguishes them.
///
/// The sparse fixture offers **128** function-target call edges against
/// §12.3's 46 and is the only committed input that does; every other fixture
/// offers between 0 and 4. So the corpus itself is the pair.
///
/// Mutation: `edges.len() > MAX_STALKS` → `>=` in [`ornament::stalks`] fails
/// with *"pe/pe64-x86_64.exe offers 1 stalks and must report nothing"* once
/// a fixture reaches exactly 46; at the corpus's own counts the sharper
/// control is beside the plate
/// (`the_stalk_cap_is_reported_only_when_it_binds`, at 46 and 47).
#[test]
fn the_stalk_cap_binds_on_one_committed_fixture_and_not_the_others() {
    let mut bound = Vec::new();
    for relative in PLAN_FIXTURES {
        let Some(features) = analyze(relative) else {
            continue;
        };
        let page = manuscript::describe(&features);
        let caps = Manuscript
            .render(&features, &opts())
            .expect("a render")
            .caps;
        eprintln!(
            "manuscript caps: {relative:<40} stalks {:>2}/{:<4} → {:?}",
            page.stalks,
            page.stalks_offered,
            caps.names()
        );
        assert_eq!(
            caps.names(),
            page.caps.names(),
            "{relative}: the render and the census disagree about the caps"
        );
        if caps.contains(CAP_STALKS) {
            bound.push(relative);
            assert!(
                page.stalks_offered > ornament::MAX_STALKS,
                "{relative} reports the stalk cap with only {} offered",
                page.stalks_offered
            );
            assert_eq!(page.stalks, ornament::MAX_STALKS);
        } else {
            assert!(
                page.stalks_offered <= ornament::MAX_STALKS,
                "{relative} offers {} stalks and must report the cap",
                page.stalks_offered
            );
        }
    }
    assert_eq!(
        bound,
        ["elf/elf64-x86_64-sparse.elf"],
        "exactly one committed fixture binds a cap on this plate"
    );
}

/// **§11.8.1 rule 3's headroom half**, for the two caps no committed fixture
/// can reach.
///
/// > a plate whose caps cannot bind still ships the test that drives its
/// > densest reachable parameters and asserts the caps stay clear … and the
/// > day a plate can hit a cap is the day CI says so.
///
/// The densest committed subject reaches **62%** of the verse cap (316 of
/// 512, the sparse fixture) and **13%** of the medallion cap (3 of 24). Both
/// fail at 90%, which is girih's threshold and the one this rule fixed.
///
/// Mutation: dropping §12.3's verse cap to 256 fails with *"the verse cap is
/// 123.4% spent on elf/elf64-x86_64-sparse.elf"*.
#[test]
fn the_two_caps_no_committed_fixture_can_reach_have_headroom() {
    let mut worst_verses = 0.0_f64;
    let mut worst_medallions = 0.0_f64;
    for relative in PLAN_FIXTURES {
        let Some(features) = analyze(relative) else {
            continue;
        };
        let page = manuscript::describe(&features);
        #[allow(clippy::cast_precision_loss)]
        let verses = 100.0 * page.census.offered as f64 / scripture::MAX_VERSES as f64;
        #[allow(clippy::cast_precision_loss)]
        let medallions = 100.0 * page.medallions_offered as f64 / ornament::MAX_MEDALLIONS as f64;
        assert!(
            !page.caps.contains(CAP_VERSES),
            "the verse cap is {verses:.1}% spent on {relative}"
        );
        assert!(
            !page.caps.contains(CAP_MEDALLIONS),
            "the medallion cap is {medallions:.1}% spent on {relative}"
        );
        worst_verses = worst_verses.max(verses);
        worst_medallions = worst_medallions.max(medallions);
    }
    eprintln!(
        "manuscript headroom: verses {worst_verses:.1}% of 512, medallions \
         {worst_medallions:.1}% of 24 (stalks bind, see the test above)"
    );
    assert!(
        worst_verses < 90.0,
        "the verse cap is {worst_verses:.1}% spent"
    );
    assert!(
        worst_medallions < 90.0,
        "the medallion cap is {worst_medallions:.1}% spent"
    );
    assert!(worst_verses > 50.0, "the sparse fixture reaches 62% of it");
}

// ---------------------------------------------------------------------------
// §11.11.5's ground
// ---------------------------------------------------------------------------

/// **§11.11.5's blank-ground control: the ruled sheet, against the freeze.**
///
/// The ground is everything a scribe had before he wrote a word — the vellum,
/// its cockling, its follicles and stains, the plummet ruling, the prickings,
/// the double bounding lines and the patina. The verdict is **4 of 4**, and
/// the ruling is what earns it: a page of writing is a page of writing, and
/// an empty ruled sheet has neither the block variance nor the block coverage
/// of one.
///
/// Mutation: pointing [`Manuscript::ground`] at [`Manuscript::render`] fails
/// the first assertion (*"a control that is the thing it controls proves
/// nothing"*), and `every_plate_is_distinguished_from_its_own_ground` in the
/// golden harness fails with it.
#[test]
fn the_freeze_is_not_satisfied_by_this_plates_own_ground() {
    let mut tripped = 0_usize;
    for relative in FAST_FIXTURES {
        let features = analyze(relative).expect("a fast fixture analyses");
        let drawn = render(&features);
        let bare = ground(&features);
        assert_ne!(
            drawn.data(),
            bare.data(),
            "{relative}: a control that is the thing it controls proves nothing"
        );
        let plate = flatness::measure_plate(&drawn, opts(), MODE);
        let sheet = flatness::measure_plate(&bare, opts(), MODE);
        let ink = flatness::measure_ink_plate(&drawn, &bare, opts(), MODE);
        let median_drop = (plate.median_sigma - sheet.median_sigma) / plate.median_sigma;
        let flat_rise = sheet.flat_percent - plate.flat_percent;
        eprintln!(
            "manuscript ground: {relative:<40} plate {} · ground {} → M {:+7.2}%, F {:+6.2} · {}",
            show(plate),
            show(sheet),
            -100.0 * median_drop,
            flat_rise,
            show_ink(ink),
        );
        let trips = median_drop > 0.25 || flat_rise > 10.0;
        tripped += usize::from(trips);
    }
    assert_eq!(
        tripped, 4,
        "the ground trips {tripped} rows of four, and this plate's verdict is 4 of 4"
    );
}

/// **The ground this plate rejected, and why the rejection is a number**
/// (§11.11.5).
///
/// The physically prior object is the *unruled skin*: a leaf before the
/// scribe pricked and ruled it ([`manuscript::render_skin`]). It is the
/// weaker control for the reason §11.11.5 gives about cartography's
/// furniture — an emptier ground is easier to distinguish, so a verdict
/// against it claims less — and here that is measurable rather than a
/// preference: the skin is the **extremum of both statistics**, with a lower
/// `M` than the ruled sheet on every fixture and `F` at the 100.00 ceiling,
/// where no render can rise above it.
///
/// Sediment and interference chose their grounds the same way, and this is
/// the third time the physically prior candidate lost.
///
/// Mutation: pointing [`Manuscript::ground`] at the skin makes the last
/// assertion fail with *"the ground this plate rejected has F 100.00, which
/// is the ceiling: no render of the plate can rise above it"* — and the
/// freeze's `F` half would then be satisfied by a sheet the plate can
/// actually print.
#[test]
fn the_ground_this_plate_rejected_is_the_weaker_control() {
    for relative in FAST_FIXTURES {
        let features = analyze(relative).expect("a fast fixture analyses");
        let ruled = ground(&features);
        let skin = manuscript::render_skin(&features, &opts())
            .expect("a skin")
            .pixmap;
        let sheet = flatness::measure_plate(&ruled, opts(), MODE);
        let bare = flatness::measure_plate(&skin, opts(), MODE);
        eprintln!(
            "manuscript rejected: {relative:<40} ruled {} · skin {}",
            show(sheet),
            show(bare),
        );
        assert!(
            bare.median_sigma < sheet.median_sigma,
            "{relative}: the skin's M {:.3} is not below the ruled sheet's {:.3}",
            bare.median_sigma,
            sheet.median_sigma
        );
        assert!(
            (bare.flat_percent - 100.0).abs() < 1e-9,
            "the ground this plate rejected has F {:.2}, which is the ceiling: no render of \
             the plate can rise above it",
            bare.flat_percent
        );
    }
}

/// One switchable regression: a name and the render it produces.
type Regression<'a> = Box<dyn Fn() -> exeviz_render::Pixmap + 'a>;

/// **The evidence that the ink pair has grip on this plate** (§11.11.5).
///
/// Six regressions, each of them a switch the plate ships, measured against
/// the frozen instruments at their real bands: the flatness gate at §11.11.4's
/// 25% relative on `M` and 10 absolute on `F`, and the ink pair at
/// [`flatness::INK_BAND`].
///
/// The measured row, on the sparse fixture at 512²:
///
/// | regression | flatness gate | ink pair, at ±1% |
/// |---|---|---|
/// | the body nib at the prototype's 0.225 | passes (`M` +6.12%) | **fails**: `depth` +8.68% |
/// | feet off the nib's perpendicular | passes (`M` −6.99%) | **fails**: `ink%` −1.21% |
/// | the leading fixed at 35 px | passes (`M` +1.47%) | **fails**: `ink%` +23.56%, `depth` −17.13% |
/// | vine handedness by rank | passes | passes: `ink%` +0.82%, `depth` −0.85% |
/// | corner compartments as endpoint boxes | passes | passes: `ink%` +0.55%, `depth` −0.05% |
/// | every acanthus a sausage | passes | **fails**: `ink%` +1.46%, `depth` +1.06% |
///
/// **Four of six, and the flatness gate catches none of them** — which is
/// where this plate sits in §11.11.5's table: `(M, F)` is a live pair on a
/// page that is 35% ink over a ruled sheet, but every regression here is a
/// change to *how* the ink is laid rather than to how much, and block
/// variance cannot see that. The ink pair can.
///
/// **The two that escape are the two the pair is built not to see**, and
/// naming them is the point of measuring rather than asserting. Vine
/// handedness *re-arranges* marks without adding or removing any, so a
/// coverage count and a mean contrast are near-invariants of it by
/// construction. The corner compartment is confined to four corners of a
/// border that is 3% of the sheet, which is cartography's limit reached from
/// the other side — and §11.3 prescribes the answer for that class: "a
/// property test on the geometry rather than on the picture", which is
/// `the_corner_compartment_is_two_rectangles_and_not_one_square`, and it
/// fails that mutation directly.
///
/// Mutation: widening [`flatness::INK_BAND`] to ±100% turns the whole row
/// green, which is §11.11.5's own load-bearing check on the band.
#[test]
fn the_ink_pair_has_grip_on_this_plate() {
    let relative = "elf/elf64-x86_64-sparse.elf";
    let features = analyze(relative).expect("it analyses");
    let drawn = render(&features);
    let bare = ground(&features);
    let base = flatness::measure_plate(&drawn, opts(), MODE);
    let base_ink = flatness::measure_ink_plate(&drawn, &bare, opts(), MODE);

    let regressions: [(&str, Regression<'_>); 6] = [
        (
            "the body nib at the prototype's 0.225",
            Box::new(|| {
                ported(
                    &features,
                    Port {
                        heavy_nib: true,
                        ..Port::SHIPPED
                    },
                )
            }),
        ),
        (
            "feet off the nib's perpendicular",
            Box::new(|| {
                ported(
                    &features,
                    Port {
                        proto_feet: true,
                        ..Port::SHIPPED
                    },
                )
            }),
        ),
        (
            "the leading fixed at 35 px",
            Box::new(|| {
                ported(
                    &features,
                    Port {
                        proto_leading: true,
                        ..Port::SHIPPED
                    },
                )
            }),
        ),
        (
            "vine handedness by rank",
            Box::new(|| {
                ported(
                    &features,
                    Port {
                        proto_handedness: true,
                        ..Port::SHIPPED
                    },
                )
            }),
        ),
        (
            "corner compartments as endpoint boxes",
            Box::new(|| {
                manuscript::render_leaf(
                    &features,
                    &opts(),
                    Leaf::Page,
                    Bar::EndpointBox,
                    Leafing::Acanthus,
                )
                .expect("a render")
                .pixmap
            }),
        ),
        (
            "every acanthus a sausage",
            Box::new(|| {
                manuscript::render_leaf(
                    &features,
                    &opts(),
                    Leaf::Page,
                    Bar::PerEdge,
                    Leafing::Ribbon,
                )
                .expect("a render")
                .pixmap
            }),
        ),
    ];

    let mut caught_by_ink = 0_usize;
    let mut caught_by_gate = 0_usize;
    for (name, make) in regressions {
        let other = make();
        let flat = flatness::measure_plate(&other, opts(), MODE);
        let ink = flatness::measure_ink_plate(&other, &bare, opts(), MODE);
        let median_move = (flat.median_sigma - base.median_sigma) / base.median_sigma;
        let flat_move = flat.flat_percent - base.flat_percent;
        let coverage_move = (ink.coverage - base_ink.coverage) / base_ink.coverage;
        let depth_move = (ink.depth - base_ink.depth) / base_ink.depth;
        let gate = median_move < -0.25 || flat_move > 10.0;
        let pair =
            coverage_move.abs() > flatness::INK_BAND || depth_move.abs() > flatness::INK_BAND;
        eprintln!(
            "manuscript grip: {name:<40} M {:+7.2}% F {:+6.2} · ink% {:+7.2}% depth {:+7.2}% \
             → gate {} · pair {}",
            100.0 * median_move,
            flat_move,
            100.0 * coverage_move,
            100.0 * depth_move,
            if gate { "FAILS" } else { "passes" },
            if pair { "FAILS" } else { "passes" },
        );
        caught_by_ink += usize::from(pair);
        caught_by_gate += usize::from(gate);
    }
    assert_eq!(
        caught_by_ink, 4,
        "the ink pair catches {caught_by_ink} of six regressions, not four"
    );
    assert_eq!(
        caught_by_gate, 0,
        "the flatness gate catches {caught_by_gate} of six, and this plate's grip is the pair's"
    );
}

// ---------------------------------------------------------------------------
// §11.8.1 rule 4: the parameter reconstruction
// ---------------------------------------------------------------------------

fn ported(features: &Features, port: Port) -> exeviz_render::Pixmap {
    manuscript::render_ported(
        features,
        &opts(),
        Leaf::Page,
        Bar::PerEdge,
        Leafing::Acanthus,
        port,
    )
    .expect("a render")
    .pixmap
}

/// **§11.8.1 rule 4's parameter reconstruction.**
///
/// > Hold *every* parameter at the prototype's value — including the ones the
/// > design deliberately changed — run the shipped geometry over them, and
/// > assert the prototype's published figures.
///
/// The check that does **not** discriminate is comparing the shipped plate
/// against §11.11.2's published row, and this plate would pass that by
/// accident: its shipped 2048² numbers are within 4% of the prototype's on
/// all three subjects. So the reconstruction is the measurement, and it is
/// closer still — at 2048², `M` **35.223 / 37.341 / 33.996** against
/// §11.11.2's **34.90 / 36.75 / 33.80**, i.e. +0.93%, +1.61% and +0.58%, with
/// `F` within 0.75 points on all three. Those three need `/usr/bin/ls`,
/// `kernel32.dll` and `bat` at 2048², which the corpus does not carry
/// (§11.11.6 prices it); reproduce them with
/// `cargo run --release --example manuscript_sweep`.
///
/// What CI can re-measure is the *attribution*: that the reconstruction is
/// not the shipped plate, and which of the nine departures dominates. On the
/// sparse fixture at 512² the prototype's page differs from the shipped one
/// in **40.5%** of its pixels, and the two switches that carry it are the
/// leading and the body nib — the two that move type rather than ornament,
/// which is what §7.11's own "the lettering is the part that decides whether
/// the thing works" predicts.
///
/// Mutation: making [`Plate::render`] use [`Port::PROTOTYPE`] fails with
/// *"the reconstruction is the shipped plate"*.
#[test]
fn the_prototypes_parameters_reconstruct_a_different_plate() {
    let relative = "elf/elf64-x86_64-sparse.elf";
    let features = analyze(relative).expect("it analyses");
    let shipped = render(&features);
    let prototype = ported(&features, Port::PROTOTYPE);
    let moved = |a: &exeviz_render::Pixmap, b: &exeviz_render::Pixmap| {
        let here = flatness::luma_plane(a);
        let there = flatness::luma_plane(b);
        #[allow(clippy::cast_precision_loss)]
        let fraction = here
            .iter()
            .zip(&there)
            .filter(|(a, b)| (*a - *b).abs() >= flatness::INK_CODES)
            .count() as f64
            / here.len() as f64;
        fraction
    };
    let whole = moved(&shipped, &prototype);
    eprintln!(
        "manuscript reconstruction: {relative} moves {:.2}%",
        100.0 * whole
    );
    assert!(
        whole > 0.30,
        "the reconstruction is the shipped plate: {:.2}% of pixels move",
        100.0 * whole
    );

    let mut attributed: Vec<(&str, f64)> = Vec::new();
    for (name, port) in [
        (
            "heavy_nib",
            Port {
                heavy_nib: true,
                ..Port::SHIPPED
            },
        ),
        (
            "proto_feet",
            Port {
                proto_feet: true,
                ..Port::SHIPPED
            },
        ),
        (
            "proto_great_pen",
            Port {
                proto_great_pen: true,
                ..Port::SHIPPED
            },
        ),
        (
            "proto_initial_ground",
            Port {
                proto_initial_ground: true,
                ..Port::SHIPPED
            },
        ),
        (
            "proto_champ_sprays",
            Port {
                proto_champ_sprays: true,
                ..Port::SHIPPED
            },
        ),
        (
            "proto_compartments",
            Port {
                proto_compartments: true,
                ..Port::SHIPPED
            },
        ),
        (
            "proto_medallions",
            Port {
                proto_medallions: true,
                ..Port::SHIPPED
            },
        ),
        (
            "proto_handedness",
            Port {
                proto_handedness: true,
                ..Port::SHIPPED
            },
        ),
        (
            "proto_leading",
            Port {
                proto_leading: true,
                ..Port::SHIPPED
            },
        ),
    ] {
        let share = moved(&shipped, &ported(&features, port));
        eprintln!(
            "manuscript departure: {name:<22} moves {:>6.2}%",
            100.0 * share
        );
        attributed.push((name, share));
    }
    attributed.sort_by(|a, b| b.1.partial_cmp(&a.1).expect("finite"));
    assert_eq!(
        attributed[0].0, "proto_leading",
        "the departure that dominates is {}",
        attributed[0].0
    );
    assert_eq!(attributed[1].0, "heavy_nib");
    assert!(
        attributed[0].1 > 0.2,
        "the leading moves only {:.2}%",
        100.0 * attributed[0].1
    );
}

// ---------------------------------------------------------------------------
// The text is untrusted, on real material
// ---------------------------------------------------------------------------

/// **Every committed input sets a page**, including the malformed set, the
/// non-x86 pair and the packed PE — and every character it sets is one the
/// font can draw.
///
/// This is the `Tier::Bytes` half of §7.11 on real material: the string
/// scanner runs regardless, so this plate never declines. What it also
/// measures is the transliteration's end of §7.4.4's equality, on text that
/// came out of a real binary rather than out of a test: a `.text` section
/// whose bytes happen to be printable, a UTF-16 run, a symbol with a
/// high-bit byte in it.
///
/// Mutation: dropping the [`font::has_glyph`](exeviz_render::font::has_glyph)
/// arm of [`scripture::sanitize`] fails with *"malformed/elf64-huge-sizes.elf
/// sets '\u{81}', which the font cannot draw"*.
#[test]
fn every_committed_input_sets_a_page_the_font_can_draw() {
    let mut inputs = 0_usize;
    let mut utf16 = 0_usize;
    let mut transliterated = 0_usize;
    for relative in support::all_fixtures() {
        let Some(features) = analyze(&relative) else {
            continue;
        };
        inputs += 1;
        for entry in &features.container.strings.sample {
            if entry.kind == StringKind::Utf16Le {
                utf16 += 1;
            }
            let (shown, overlong) = scripture::sanitize_verse(&entry.text);
            assert!(
                !overlong,
                "{relative}: a real sidecar reached the verse clamp"
            );
            for ch in shown.chars() {
                assert!(
                    exeviz_render::font::has_glyph(ch),
                    "{relative} sets {ch:?}, which the font cannot draw"
                );
            }
            if shown != entry.text {
                transliterated += 1;
            }
        }
        // …and it renders, at the size the goldens are cut at.
        let output = Manuscript.render(&features, &opts()).expect("a render");
        assert_eq!(output.pixmap.width(), SIZE);
    }
    eprintln!(
        "manuscript text: {inputs} inputs · {utf16} UTF-16 runs · {transliterated} records \
         transliterated"
    );
    assert!(inputs >= 20, "only {inputs} inputs analysed");
}

/// **The severity bound on the seventh hostile case, measured** (review F1).
///
/// [`scripture::abbreviate`] panicked on a shared stem that ended inside a
/// multi-byte character, on a sidecar `Features::verify` accepts. The repair
/// is a character-boundary floor; this is the other half of the honest
/// account of it — **no scanned binary could reach the defect**, because §4.7
/// escapes non-ASCII as `\xNN` before the text reaches the schema.
///
/// That is a bound and not an excuse: the hand-edited sidecar is exactly what
/// this module's untrusted-text section is about, and
/// `a_hostile_string_table_still_sets_a_page` feeds CJK and emoji through
/// `verify()` on purpose. What the bound buys is the pixel argument — every
/// record the analyser can produce is ASCII, [`scripture::floor_char_boundary`]
/// is the identity on ASCII, so the fix moves no pixel of any render this
/// tree can make and no golden was re-cut for it.
///
/// Mutation: dropping §4.7's escaping would make this fail on the first
/// binary with a UTF-8 string table in it; as the analyser stands, the
/// assertion is a standing check that the escape is still there.
#[test]
fn no_scanned_record_can_reach_the_multi_byte_case() {
    let mut records = 0_usize;
    let mut inputs = 0_usize;
    let mut worst: Option<(String, String)> = None;
    for relative in support::all_fixtures() {
        let Some(features) = analyze(&relative) else {
            continue;
        };
        inputs += 1;
        for entry in &features.container.strings.sample {
            records += 1;
            if !entry.text.is_ascii() && worst.is_none() {
                worst = Some((relative.clone(), entry.text.clone()));
            }
        }
    }
    eprintln!("manuscript ascii: {records} records over {inputs} committed inputs, all ASCII");
    assert!(
        worst.is_none(),
        "a scanned record carries non-ASCII: {worst:?}"
    );
    assert!(records >= 500, "only {records} records seen");

    // And the panic is gone where it was: the reported pair, through the
    // front door — a sidecar `verify()` accepts, then `describe` and a render.
    let previous = "/aaaaaaaaaaaaaaaaaaaaaaaa/\u{e9}";
    let current = "/aaaaaaaaaaaaaaaaaaaaaaaa/\u{e8}";
    let mut features = analyze("elf/elf64-x86_64-dyn.elf").expect("it analyses");
    let mut sample: Vec<exeviz_core::features::StringRef> = [previous, current]
        .iter()
        .enumerate()
        .map(|(index, text)| exeviz_core::features::StringRef {
            file_off: index as u64 * 97,
            #[allow(clippy::cast_possible_truncation)]
            len: text.len() as u32,
            kind: StringKind::Ascii,
            text: (*text).to_owned(),
        })
        .collect();
    sample.sort_by(exeviz_core::features::StringRef::canonical_cmp);
    features.container.strings.total_count = 2;
    features.container.strings.sample = sample;
    features
        .verify()
        .expect("the pair is a sidecar `verify()` accepts");
    let page = manuscript::describe(&features);
    assert_eq!(page.census.verses, 2);
    let output = Manuscript.render(&features, &opts()).expect("a render");
    assert_eq!(output.pixmap.width(), SIZE);
}

/// **A hostile sidecar renders**, and the seven cases [`scripture`]'s module
/// documentation enumerates are the ones it is hostile in.
///
/// The CLI calls `Features::verify` (§9.1) and this value passes it: every
/// text is ≤ 64 bytes, the sample is ≤ 512 records and it is in §3.9's
/// canonical order. What `verify()` says nothing about is what is *in* the
/// text, and this puts NULs, an empty string, CJK, emoji, Latin-1, a
/// 64-character run and four identical paths in it.
///
/// Mutation: any of the seven treatments removed panics or draws a `?` where
/// a letter should be. Two are sharp: the empty record, which without
/// [`scripture::compile`]'s emptiness guard panics in `verse_words` with
/// *"index out of bounds: the len is 0 but the index is 0"*; and the
/// multi-byte stem, which without [`scripture::floor_char_boundary`] panics
/// with *"end byte index 27 is not a char boundary"*.
#[test]
fn a_hostile_string_table_still_sets_a_page() {
    let mut features = analyze("elf/elf64-x86_64-dyn.elf").expect("it analyses");
    let texts = [
        "\u{0}\u{1}\u{2}\u{3}\u{4}\u{5}",
        "",
        "   \t  ",
        "\u{4f60}\u{597d}\u{4e16}\u{754c}",
        "caf\u{e9} na\u{ef}ve \u{c5}ngstr\u{f6}m",
        "\u{1F600}\u{1F601}",
        &"A".repeat(64),
        "/a/very/long/shared/prefix/that/repeats/x",
        "/a/very/long/shared/prefix/that/repeats/x",
        "/a/very/long/shared/prefix/that/repeats/y",
        // Row 7: the shared stem ends inside a character. This pair is what
        // panicked before F1's fix.
        "/aaaaaaaaaaaaaaaaaaaaaaaa/\u{e9}",
        "/aaaaaaaaaaaaaaaaaaaaaaaa/\u{e8}",
    ];
    let mut sample: Vec<exeviz_core::features::StringRef> = texts
        .iter()
        .enumerate()
        .map(|(index, text)| exeviz_core::features::StringRef {
            file_off: index as u64 * 97,
            #[allow(clippy::cast_possible_truncation)]
            len: text.len() as u32,
            kind: if index % 3 == 0 {
                StringKind::Utf16Le
            } else {
                StringKind::Ascii
            },
            text: (*text).to_owned(),
        })
        .collect();
    sample.sort_by(exeviz_core::features::StringRef::canonical_cmp);
    features.container.strings.total_count = sample.len() as u64;
    features.container.strings.sample = sample;
    features
        .verify()
        .expect("the hostile sidecar is one `verify()` accepts");

    let page = manuscript::describe(&features);
    eprintln!(
        "manuscript hostile: verses {} · mute {} · elided {} · overlong {}",
        page.census.verses, page.census.mute, page.census.elided, page.census.overlong
    );
    assert_eq!(page.census.offered, 12);
    assert_eq!(
        page.census.mute, 2,
        "the empty and the all-whitespace record"
    );
    assert_eq!(page.census.verses, 10);
    assert!(page.census.elided >= 2, "the three repeated paths");
    assert_eq!(page.census.overlong, 0, "64 bytes is not over the clamp");
    let output = Manuscript.render(&features, &opts()).expect("a render");
    assert_eq!(output.pixmap.width(), SIZE);
}
