//! The score plate over the committed corpus (design §7.13, §13, §12.3,
//! §11.11.5, §11.12; PR 24).
//!
//! # Why this file exists
//!
//! Six things this plate owes cannot be checked beside the plate, because
//! `exeviz-render`'s own tests resolve `exeviz-core` with `types-only` — the
//! B1 boundary working as intended (§2.3) — and all six need a real analysis:
//!
//! 1. **§11.12 items 2 and 7 on real material**: the engraver drew every note
//!    the model holds, and the fixtures actually contain music, which is what
//!    stops item 2 from comparing two empty sets.
//! 2. **§13.3's two rejected rules, re-measured** (§11.8.1 rule 4): the chord
//!    by lift rather than by dominance, and the instruction clock rather than
//!    the address axis. Both ship as live controls, so the numbers this file
//!    quotes are re-measured on every run.
//! 3. **§12.3's caps on real material**, and §11.8.1 rule 3's *pair* for both
//!    of them, since both bind on a committed fixture.
//! 4. **§11.11.5's blank-ground control**, which needs the committed freeze,
//!    the real fixtures and the shared metric at once — and the measurement
//!    that rejected the *other* candidate.
//! 5. **The evidence that the ink pair has grip**, which is measured by
//!    rendering regressions and is therefore plate-specific.
//! 6. **The proof that `RenderOpts`' two new fields moved no other plate**,
//!    which is what makes PR 24's extension of a foundation struct not a
//!    `FOUNDATION_VERSION` event (PR plan, Phase A item 3).
//!
//! # What is *not* here
//!
//! The mechanisms. The rastral is arithmetic, the spacing law is a power, the
//! beam slope is a clamp and the permit rule is a type; all of those are
//! measured in `exeviz-render/src/plates/score/tests.rs`, against controls.

mod support;

use exeviz_core::analysis;
use exeviz_core::features::Features;
use exeviz_render::flatness::{self, Flatness, Ink};
use exeviz_render::plate::{FurnitureMode, Plate, RenderOpts};
use exeviz_render::plates::score::{
    engrave_sheet, ScorePlate, Sheet, CAP_BARS, CAP_STAVES, PLATE_VERSION,
};
use exeviz_render::plates::{self, score};
use exeviz_render::score::build::{self, BuildPort, ChordRule, Clock, TARGET_MAX_SECONDS};
use exeviz_render::score::model::midi_pitch;
use exeviz_render::score::{Orchestration, Score, Treatment};
use exeviz_render::Pixmap;

use support::{fixtures_dir, FAST_FIXTURES};

/// **Every fixture the golden plan renders this plate at**: the fast four plus
/// §11.3's six full-set fixtures. The three the `Tier::Code` plates decline
/// (`elf64-aarch64-dyn.elf`, `elf64be-ppc64-exec.elf`, `pe64-x86_64-packed.exe`)
/// are not here, because this plate declines them too (§7.1).
const PLAN_FIXTURES: [&str; 10] = [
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

/// Every fixture this plate can draw, with its `Features` — the population
/// every claim in this file is measured over.
fn code_bearing() -> Vec<(&'static str, Features)> {
    PLAN_FIXTURES
        .into_iter()
        .filter_map(|relative| {
            let features = analyze(relative)?;
            (!features.code.functions.is_empty()).then_some((relative, features))
        })
        .collect()
}

fn show(flat: Flatness) -> String {
    format!("M {:7.3} F {:6.2}", flat.median_sigma, flat.flat_percent)
}

fn show_ink(ink: Ink) -> String {
    format!("ink% {:8.4} depth {:8.3}", ink.coverage, ink.depth)
}

/// The model's own note list: what the page must contain, computed from the
/// `Score` rather than from the ledger.
fn notes_of(score: &Score) -> usize {
    score
        .bars
        .iter()
        .flat_map(|bar| bar.voices.iter())
        .flat_map(|voice| voice.events.iter())
        .map(|event| event.pitches.len())
        .sum()
}

// ---------------------------------------------------------------------------
// §11.12 items 2 and 7: the page is the model's notes, and there are some
// ---------------------------------------------------------------------------

/// **§11.12 item 2 over the corpus**, with item 7 as its anti-vacuity guard:
/// *"an early version of the suite compared two empty sets and was very
/// green."*
///
/// The counts are printed on every run, and the floor is stated against the
/// population it is over rather than against one subject (§11.8.1 rule 5):
/// §11.12 item 7 asks for more than 100 notes and its own fixtures are real
/// binaries, where this plate writes **518, 416 and 780** noteheads (`ls`,
/// `kernel32.dll`, `bat`, measured with `examples/score_sweep`). The committed
/// corpus is synthetic and much smaller — its two PE fixtures carry eight
/// functions each — so the floor here is **20**, and the anti-vacuity it buys
/// is the same: two empty sets cannot pass it.
///
/// Mutation: `draw_voice` skipping the last event of every voice fails on the
/// first fixture with `elf/elf64-x86_64-dyn.elf: the page and the model
/// disagree about how many noteheads there are — left: 119, right: 140`.
#[test]
fn the_engraver_drew_every_note_the_model_holds_on_every_committed_fixture() {
    let mut counts = Vec::new();
    for (relative, features) in code_bearing() {
        let page = engrave_sheet(&features, &opts(), Sheet::Page).expect("a page");
        let expected = notes_of(&page.score);
        assert_eq!(
            page.drawn.len(),
            expected,
            "{relative}: the page and the model disagree about how many noteheads there are"
        );
        assert!(
            expected >= 20,
            "{relative}: {expected} noteheads is not music, and every equality above it \
             would pass vacuously (§11.12 item 7)"
        );
        // Every drawn note is one of the model's, at the model's own position.
        for note in &page.drawn {
            let bar = page
                .score
                .bars
                .iter()
                .find(|bar| bar.number == note.bar)
                .unwrap_or_else(|| panic!("{relative}: a notehead in a bar the model has not"));
            let voice = &bar.voices[note.stave];
            assert!(
                voice.events.iter().any(|event| event.onset == note.onset
                    && event.dur == note.dur
                    && event.pitches.contains(&note.position)),
                "{relative}: bar {} stave {} has no such note",
                note.bar,
                note.stave
            );
        }
        counts.push(format!("{relative} {}", page.drawn.len()));
    }
    eprintln!("score noteheads at {SIZE}²: {}", counts.join(", "));
    assert_eq!(counts.len(), 10, "the plan's ten code-bearing fixtures");
}

/// §13.2's page-is-the-piece invariant and §13.5's ceiling, over the corpus
/// and all four treatments — 40 pieces.
///
/// Mutation: the planner's `systems * per_system <= max_bars` test made
/// unconditional — the ceiling stops refusing layouts — fails with
/// `elf/elf64-x86_64-dyn.elf ambient runs 85.7 s`. Raising
/// `TARGET_MAX_SECONDS` itself leaves this **green**, because the constant is
/// both the planner's bound and this assertion's, which is the shape of
/// mutation that proves nothing.
#[test]
fn every_piece_the_corpus_writes_fits_on_its_page_and_under_the_ceiling() {
    for (relative, features) in code_bearing() {
        for treatment in Treatment::ALL {
            let score = build::build(&features, treatment);
            assert_eq!(
                score.bars.len(),
                score.systems * score.bars_per_system,
                "{relative} {treatment}: §13.2"
            );
            assert!(
                score.seconds() <= TARGET_MAX_SECONDS,
                "{relative} {treatment} runs {:.1} s",
                score.seconds()
            );
            assert!((4..=6).contains(&score.staves.len()), "{relative}: §12.3");
        }
    }
}

// ---------------------------------------------------------------------------
// §13.3's two rejected rules (§11.8.1 rule 4)
// ---------------------------------------------------------------------------

/// **§13.3's most consequential rule, re-measured at the shipped constants**:
/// *"The chord is chosen by lift, not by dominance … under dominance one piece
/// spent 71% of its notes on three pitch classes … under lift it spends 54%,
/// spread over a progression."*
///
/// **The committed corpus cannot discriminate the two rules, and that is the
/// finding rather than a gap in the test.** The fixtures are generated
/// (§11.1), so their opcode mixtures are close to uniform; lift asks which
/// class is unusually present in *this* window compared with the binary as a
/// whole, and where nothing is unusual it answers what dominance answers. On
/// **4 of the 10** code-bearing fixtures the two rules pick the same chords
/// and the two concentrations are equal to the digit. On the other six the gap
/// is **+0.6 to −9.5 points and not consistently signed** — lift is lower on
/// five (−3.3, −4.2, −7.7, −9.5, −9.5) and *higher* on
/// `elf/elf64-x86_64-codegen.elf` (50.3% against 49.7%), which is what a rule
/// that reads an unusual class does on material where nothing is unusual.
/// Asserting a direction over this population would be asserting noise.
///
/// The rule is therefore measured twice more, in the two places where it is
/// valid (§11.8.1 rule 5: state the metric's domain, then cover the shipping
/// range with a measurement that holds in it):
///
/// * on a **synthetic subject with a deliberately skewed mixture**, in
///   `the_chord_follows_the_lift_and_not_the_plurality`, where the two rules
///   are constructed to differ and do;
/// * on the **three dogfood subjects**, with `examples/score_sweep`, quoted
///   rather than asserted because no test may read `/usr/bin/ls`:
///   `ls` **67.8% under dominance against 49.2% under lift**, `kernel32.dll`
///   70.4% against 52.6%, `bat` 70.8% against 50.3% — which reproduces
///   §13.3's 71/54 on the subject class it was measured on.
///
/// What this test asserts is the part that is valid over this population: the
/// two rules **are two rules** — they disagree on 6 of the 10 fixtures — and
/// neither the corpus's own numbers nor a direction is claimed from them.
///
/// Mutation: the two arms of [`ChordRule`] made the same expression fails with
/// `the two rules agree on all ten fixtures, so they are one rule`. (Run, and
/// red.)
#[test]
fn the_chord_rule_and_the_rule_it_replaced_are_two_rules() {
    let mut differing = 0_usize;
    for (relative, features) in code_bearing() {
        let lift = concentration(&features, BuildPort::SHIPPED);
        let dominance = concentration(
            &features,
            BuildPort {
                chord: ChordRule::Dominance,
                ..BuildPort::SHIPPED
            },
        );
        eprintln!(
            "score chord {relative:<40} lift {lift:5.1}%  dominance {dominance:5.1}%  \
             {:+5.1}",
            lift - dominance
        );
        differing += usize::from((dominance - lift).abs() > 1e-9);
    }
    assert!(
        differing > 0,
        "the two rules agree on all ten fixtures, so they are one rule"
    );
    eprintln!("score chord: the two rules differ on {differing} of 10 committed fixtures");
}

/// The share of a modal piece's notes on its three commonest pitch classes.
fn concentration(features: &Features, port: BuildPort) -> f64 {
    let built = build::build_ported(
        features,
        Treatment::Modal,
        Orchestration::default_for(Treatment::Modal),
        port,
    );
    let score = &built.score;
    let mut classes = [0_usize; 12];
    let mut total = 0_usize;
    for bar in &score.bars {
        for (stave, voice) in bar.voices.iter().enumerate() {
            let Some(spec) = score.staves.get(stave) else {
                continue;
            };
            for event in &voice.events {
                for &position in &event.pitches {
                    let accidental = match event.accidental {
                        Some((at, kind)) if at == position => Some(kind),
                        _ => None,
                    };
                    classes[usize::from(midi_pitch(spec, position, score.key, accidental) % 12)] +=
                        1;
                    total += 1;
                }
            }
        }
    }
    classes.sort_unstable();
    let top: usize = classes.iter().rev().take(3).sum();
    if total == 0 {
        0.0
    } else {
        100.0 * top as f64 / total as f64
    }
}

/// **§13.3's instruction clock, re-measured at the shipped constants**, and
/// the correction it forced.
///
/// > Using the address axis directly made one subject spend the first seven
/// > bars of the page nearly silent … Re-cutting bar boundaries at equal
/// > instruction counts collapses that to three bars.
///
/// The **mechanism** survives and the two numbers do not. Measured on
/// `/usr/lib/wine/x86_64-windows/kernel32.dll` at the shipped constants with
/// `examples/score_sweep`: the thin opening — leading bars in which at least
/// half the staves rest — is **six bars under the address axis and four under
/// the instruction clock** (silent staves per bar `3/6 4/6 5/6 4/6 4/6 3/6`
/// against `3/6 4/6 5/6 4/6 0/6 0/6`). §13.3 and §7.13 are corrected in this
/// PR; the direction, the subject and the reason are the design's and hold.
///
/// **The population, because a replacement claim is a claim** (§11.8.1 rule 1).
/// Thin openings are *common* — over the thirteen subjects this plate can
/// draw they run from **0 to 20 bars** (the ten fixtures print 1, 8, 3, 0, 0,
/// 0, 1, 1, 2 and 20; `ls` and `bat` print 0 and `kernel32.dll` 4) — and the
/// **clock changes one of them**: on the ten fixtures the two clocks give an
/// identical thin opening, and on `kernel32.dll` they give 4 against 6. So the
/// clock is not a general remedy for a thin opening; it is the difference
/// between a thin opening that ends and one that continues, on the subject
/// class §7.13 names, and it is quoted from that subject rather than asserted
/// from this corpus.
///
/// Over the corpus the two clocks cut the same windows on **8 of 10**
/// fixtures, because the generator lays down a uniform instruction density and
/// there is nothing for the clock to re-cut; on the two where the density is
/// not uniform the instruction clock is the **evener** one, 2 of 2, measured
/// as the coefficient of variation of the per-bar notehead count.
///
/// Mutation: [`Clock::Address`] made the shipped clock fails with `the two
/// clocks agree on all ten fixtures, so this test measures nothing` — both
/// arms then cut the same windows, which is the vacuous version of this
/// comparison.
#[test]
fn the_instruction_clock_is_the_evener_one_wherever_the_two_can_differ() {
    let (mut differing, mut evener, mut thin) = (0_usize, 0_usize, 0_usize);
    for (relative, features) in code_bearing() {
        let instructions = build::build_ported(
            &features,
            Treatment::Modal,
            Orchestration::Strings,
            BuildPort::SHIPPED,
        )
        .score;
        let address = build::build_ported(
            &features,
            Treatment::Modal,
            Orchestration::Strings,
            BuildPort {
                clock: Clock::Address,
                ..BuildPort::SHIPPED
            },
        )
        .score;
        let (one, two) = (unevenness(&instructions), unevenness(&address));
        let differs = instructions != address;
        eprintln!(
            "score clock {relative:<40} instructions cv {one:5.3} thin {}  address cv {two:5.3} \
             thin {}  {}",
            thin_opening(&instructions),
            thin_opening(&address),
            if differs { "different" } else { "same piece" }
        );
        if differs {
            differing += 1;
            evener += usize::from(one <= two);
        }
        assert_eq!(
            thin_opening(&instructions),
            thin_opening(&address),
            "{relative}: the two clocks give different thin openings, which no committed \
             fixture does — the claim about one is a dogfood measurement"
        );
        thin += thin_opening(&instructions);
    }
    assert!(
        differing >= 2,
        "the two clocks agree on all ten fixtures, so this test measures nothing"
    );
    assert_eq!(
        evener, differing,
        "the instruction clock is the evener one on {evener} of the {differing} fixtures \
         that can tell them apart"
    );
    assert!(
        thin > 0,
        "no committed fixture has a thin opening at all, so the population this claim is \
         measured over is empty"
    );
    eprintln!("score clock: {thin} thin opening bars over the ten committed fixtures");
}

/// Leading bars in which at least half the staves rest — the "blank band"
/// §7.13's sparse-subject line is about.
fn thin_opening(score: &Score) -> usize {
    score
        .bars
        .iter()
        .take_while(|bar| {
            let silent = bar
                .voices
                .iter()
                .filter(|voice| voice.events.iter().all(|event| event.is_rest()))
                .count();
            silent * 2 >= bar.voices.len()
        })
        .count()
}

/// Coefficient of variation of the per-bar notehead count — how unevenly the
/// piece's notes are spread over its bars.
fn unevenness(score: &Score) -> f64 {
    let counts: Vec<f64> = score
        .bars
        .iter()
        .map(|bar| {
            bar.voices
                .iter()
                .flat_map(|voice| voice.events.iter())
                .map(|event| event.pitches.len() as f64)
                .sum()
        })
        .collect();
    if counts.is_empty() {
        return 0.0;
    }
    let mean = counts.iter().sum::<f64>() / counts.len() as f64;
    if mean <= 0.0 {
        return 0.0;
    }
    let variance = counts
        .iter()
        .map(|count| {
            let error = count - mean;
            error * error
        })
        .sum::<f64>()
        / counts.len() as f64;
    variance.sqrt() / mean
}

// ---------------------------------------------------------------------------
// §12.3's caps, both halves of §11.8.1 rule 3
// ---------------------------------------------------------------------------

/// **§12.3's row on real material**, and §11.8.1 rule 3 for both halves of it.
///
/// The two caps are in different positions on this corpus, and the rule asks
/// for a different thing from each:
///
/// * **`score_bars` can bind and does** — on **8 of the 10** code-bearing
///   fixtures, whose tempi run from Adagio to Allegretto, and **not** on
///   `elf/elf64-x86_64-codegen.elf` or `elf/elf64-x86_64-sparse.elf`. That is
///   rule 3's *pair*: a render that binds reports it and a render that does
///   not is missing the key entirely, and only the pair distinguishes a
///   channel that always reports from one that never does.
/// * **`score_staves` cannot bind on this corpus** — every committed fixture's
///   call graph is at most four strata deep, so all ten print four staves and
///   none reaches §12.3's six. So it owes the other half of rule 3: the
///   headroom is asserted below (the deepest committed chain is **3** against
///   a limit of 6, 50%, failing at 90%), and the day a fixture can reach it is
///   a red build. It binds readily on real material — all three dogfood
///   subjects report it — and
///   `the_stave_cap_binds_at_seven_strata_and_not_at_six` drives the exact
///   boundary on a synthetic subject.
///
/// Mutation: `record_if` → `record` on both caps fails with
/// `elf/elf64-x86_64-dyn.elf: reported ["score_staves", "score_bars"] and
/// bound ["score_bars"]` — the channel that always reports, which §11.8.1
/// rule 3 calls as vacuous as the one that never does.
#[test]
fn the_bar_cap_binds_on_the_corpus_and_the_stave_cap_has_headroom() {
    let (mut bars, mut silent, mut deepest) = (0_usize, 0_usize, 0_usize);
    for (relative, features) in code_bearing() {
        let page = engrave_sheet(&features, &opts(), Sheet::Page).expect("a page");
        let built = build::build_ported(
            &features,
            Treatment::Modal,
            Orchestration::default_for(Treatment::Modal),
            BuildPort::SHIPPED,
        );
        // The plate reports exactly what the model bound, in §12.3's row order.
        let mut expected: Vec<&str> = Vec::new();
        if built.caps.staves {
            expected.push(CAP_STAVES);
        }
        if built.caps.bars {
            expected.push(CAP_BARS);
        }
        assert_eq!(
            page.caps.names(),
            expected.as_slice(),
            "{relative}: reported {:?} and bound {:?}",
            page.caps.names(),
            expected
        );
        assert!(
            !built.caps.staves,
            "{relative} reaches §12.3's stave cap, so this test's headroom half is stale"
        );
        bars += usize::from(built.caps.bars);
        silent += usize::from(!built.caps.bars);
        deepest = deepest.max(page.score.staves.len());
        eprintln!(
            "score caps {relative:<40} {:?} · {} staves · {} bars · {:.1} s",
            page.caps.names(),
            page.score.staves.len(),
            page.score.bars.len(),
            page.score.seconds()
        );
    }
    assert!(bars > 0, "score_bars binds on 0 of 10 fixtures");
    assert!(
        silent > 0,
        "every fixture binds the bar cap, so the silent half of rule 3 is untested"
    );
    // The headroom half, for the cap no fixture reaches. The stave count is
    // the clamped chain, so a corpus that printed six staves would be one
    // strata-deep enough to bind.
    assert!(
        deepest * 10 < 6 * 9,
        "the deepest committed call chain is {deepest} of 6 strata, which is past 90% \
         of §12.3's limit"
    );
    eprintln!("score caps: score_bars binds on {bars} of 10, silent on {silent}");
}

/// §12.3's size obligation: this plate's caps are functions of `Features`
/// alone, so its 512² and 2048² reports agree by construction and it owes no
/// `CAP_SIZE_WITNESSES` row.
///
/// Mutation: making the stave cap read `opts.size` fails with
/// `elf/elf64-x86_64-dyn.elf: 512² says ["score_bars"] and 2048² says
/// ["score_staves", "score_bars"]` — which is precisely the plate §12.3 says
/// owes a `CAP_SIZE_WITNESSES` row.
#[test]
fn the_cap_report_does_not_depend_on_the_canvas_size() {
    for (relative, features) in code_bearing() {
        let small = engrave_sheet(&features, &RenderOpts::new(512, true), Sheet::Page)
            .expect("a page")
            .caps;
        let large = engrave_sheet(&features, &RenderOpts::new(2_048, true), Sheet::Page)
            .expect("a page")
            .caps;
        assert_eq!(
            small.names(),
            large.names(),
            "{relative}: 512² says {:?} and 2048² says {:?}",
            small.names(),
            large.names()
        );
    }
}

/// **§7.13's clamp on the mark it was written for, measured over the corpus.**
///
/// > a trill 3 sp above a notehead and a dynamic 4.5 sp below the middle line
/// > are the same `y` at a 9 sp stave pitch, so **both clamp**.
///
/// The trill's clamp shipped and the dynamic's did not. Review found the
/// consequence on the merged proofs — dynamics sitting on noteheads and beams
/// at `ls` bar 30 and `bat` bar 16, 2048² — and this is the population the
/// repair is measured over, because the synthetic subject in the plate's own
/// tests barely shows it (1 of 17 marks either way).
///
/// The engraver records every placement it makes (`PlacedDynamic`, the same
/// mechanism as the notehead ledger), so this is a measurement of the page
/// rather than a re-implementation of the rule. The control is the placement
/// that was replaced: a bare `mid + DYNAMIC_DROP_SP · sp`.
///
/// Measured over the ten code-bearing fixtures: **49 printed dynamics, of
/// which the retracted placement collides on 11 and the shipped one on 0**;
/// 11 marks stepped to the right to find the room and **none** reached the
/// clamp.
///
/// Mutation: [`score::engrave::DYNAMIC_STEPS`] → 1, so the mark may not step,
/// fails with `the shipped placement collides on 11 of 49 marks` — the same
/// eleven the retracted rule collides on, which is the measurement that says
/// the stepping is doing all of the work here. The span in
/// [`score::engrave::voice_floor`] widened to the whole bar fails with
/// `… collides on 36 of 49 marks`, three times worse than the rule it
/// replaced, because a mark that clears the whole bar is a mark at the clamp.
/// [`score::engrave::DYNAMIC_CLEAR_SP`] → 0.0 leaves **this** test green — the
/// stepping finds a slot either way — and is defended by the arithmetic test
/// beside the plate (`the_dynamic_hangs_below_the_music_and_clamps_before_the_stave_below`,
/// red at `left: 234.4, right: 232`).
#[test]
fn the_dynamic_clears_the_music_it_stands_over() {
    let (mut marks, mut shipped_hits, mut retracted_hits) = (0_usize, 0_usize, 0_usize);
    let (mut clamped, mut stepped) = (0_usize, 0_usize);
    for (relative, features) in code_bearing() {
        let page =
            engrave_sheet(&features, &RenderOpts::new(2_048, true), Sheet::Page).expect("a page");
        let (mut here, mut hit) = (0_usize, 0_usize);
        for placed in &page.dynamics {
            // A dynamic's box is [baseline − cap, baseline]; it collides when
            // that box reaches the ink standing over it.
            let cap = 1.7 * placed.sp;
            let retracted = placed.mid + score::engrave::DYNAMIC_DROP_SP * placed.sp;
            here += 1;
            hit += usize::from(placed.baseline - cap < placed.floor);
            retracted_hits += usize::from(retracted - cap < placed.head_floor);
            stepped += usize::from(placed.steps > 0);
            clamped += usize::from(
                (placed.baseline - placed.mid - score::engrave::DYNAMIC_FLOOR_SP * placed.sp).abs()
                    < 1e-9,
            );
        }
        eprintln!("score dynamics {relative:<40} {here:3} marks, {hit} colliding");
        marks += here;
        shipped_hits += hit;
    }
    assert!(marks >= 40, "only {marks} printed dynamics over the corpus");
    assert!(
        retracted_hits > 0,
        "the retracted placement collides on none of {marks} marks, so this test has no \
         control"
    );
    assert_eq!(
        shipped_hits, 0,
        "the shipped placement collides on {shipped_hits} of {marks} marks"
    );
    eprintln!(
        "score dynamics: {retracted_hits} of {marks} collide at a fixed drop, {shipped_hits} \
         with the clearance; {stepped} stepped right, {clamped} reached the clamp"
    );
}

/// **Which justification clamp is reachable, measured** — §7.13's "bar widths
/// are then scaled to fill the system".
///
/// The engraver clamps the stretch factor to `[0.55, 1.45]`, and PR 24 first
/// recorded the wrong end as the dangerous one. A factor **above** 1 widens a
/// system towards the margin its available width was computed from, so it
/// cannot pass it — a system at the ceiling is *short* of the margin, which is
/// the "last system of a piece is short" case §7.13 describes. The **floor** is
/// the end that could overflow: a system whose natural width is more than 1.8×
/// what it has, with `.min(page.right)` truncating the staff lines while the
/// bars ran on underneath.
///
/// Measured over the ten code-bearing fixtures at 2048², every system of every
/// page — **35 systems, factors from 0.896 to 1.450, with 11 of them at the
/// ceiling**. The ceiling is reached readily, because a generated fixture puts
/// little music in a bar; the **floor is reached by nothing**, which is what
/// this asserts and is the half that matters for the guard.
///
/// Mutation: the floor raised to 1.2 fails with `justification 0.896 is at the
/// floor`; the ceiling removed entirely leaves it green, which is the
/// asymmetry this test records.
#[test]
fn the_justification_never_reaches_the_clamp_that_could_overflow() {
    let (mut low, mut high, mut at_ceiling) = (f64::MAX, 0.0_f64, 0_usize);
    let mut systems = 0_usize;
    for (relative, features) in code_bearing() {
        let page =
            engrave_sheet(&features, &RenderOpts::new(2_048, true), Sheet::Page).expect("a page");
        for factor in &page.justification {
            assert!(
                *factor > 0.56,
                "{relative}: justification {factor:.3} is at the floor"
            );
            at_ceiling += usize::from(*factor > 1.44);
            low = low.min(*factor);
            high = high.max(*factor);
            systems += 1;
        }
    }
    assert!(systems >= 30, "only {systems} systems to measure");
    eprintln!(
        "score justification: {low:.3} to {high:.3} over {systems} systems, {at_ceiling} at \
         the ceiling"
    );
}

// ---------------------------------------------------------------------------
// §11.11.5: the ground, the candidate it rejected, and the ink pair's grip
// ---------------------------------------------------------------------------

/// **§11.11.5's blank-ground control**: at least one frozen row must be
/// distinguished from the plate's own ground, under §11.11.4's rule.
///
/// This plate's verdict is **4 of 4**, on `F` alone — its ground is the blank
/// leaf, whose `F` is 100.00 by construction. The weakness that comes with
/// that is named in [`ScorePlate::ground`] and is the reason the ink pair
/// carries the grip on this plate.
///
/// Mutation: `Plate::ground` returning [`Sheet::Ruled`] — the candidate this
/// plate rejected — fails with `the ground trips 0 rows of four, and this
/// plate's verdict is 4 of 4`.
#[test]
fn the_freeze_is_not_satisfied_by_this_plates_own_ground() {
    let mut tripped = 0_usize;
    for relative in FAST_FIXTURES {
        let features = analyze(relative).expect("a fast fixture analyses");
        let drawn = ScorePlate
            .render(&features, &opts())
            .expect("a page")
            .pixmap;
        let bare = ScorePlate
            .ground(&features, &opts())
            .expect("a ground")
            .pixmap;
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
            "score ground: {relative:<40} plate {} · ground {} → M {:+7.2}%, F {:+6.2} · {}",
            show(plate),
            show(sheet),
            -100.0 * median_drop,
            flat_rise,
            show_ink(ink),
        );
        tripped += usize::from(median_drop > 0.25 || flat_rise > 10.0);
    }
    assert_eq!(
        tripped, 4,
        "the ground trips {tripped} rows of four, and this plate's verdict is 4 of 4"
    );
}

/// **The ground this plate rejected, and why the rejection is a number**
/// (§11.11.5).
///
/// Three plates before this one rejected the *physically prior* candidate for
/// being the extremum of both statistics. This plate rejects the **other**
/// one — the ruled sheet, which is what manuscript's ground keeps — and the
/// reason is that on this plate the ruling is not a fixed population: the
/// stave count is §12.3's 4–6 read off the call graph, and the rastral and the
/// justification follow from it (§7.2.3's own row calls the staff space
/// subject-gauged). A ground carrying it is a control carrying the thing it
/// controls.
///
/// The measurement is the second half, and it agrees: the ruled sheet moves
/// `M` by −0.00% to −10.70% and `F` by +5.10 to +7.99 points against the four
/// frozen rows — **0 of 4** under §11.11.4's rule — where the blank leaf moves
/// `F` by +28.06 to +46.11, **4 of 4**.
///
/// Mutation: the two candidates swapped in the loop below fails with `the
/// ruled sheet trips 4 rows and the blank leaf 0 — left: (4, 0),
/// right: (0, 4)`, which is the shape a reader should check rather than
/// trust.
#[test]
fn the_ground_this_plate_rejected_is_the_one_the_binary_ruled() {
    let (mut ruled_trips, mut blank_trips) = (0_usize, 0_usize);
    for relative in FAST_FIXTURES {
        let features = analyze(relative).expect("a fast fixture analyses");
        let page = engrave_sheet(&features, &opts(), Sheet::Page).expect("a page");
        let plate = flatness::measure_plate(&page.pixmap, opts(), MODE);
        for (name, sheet, trips) in [
            ("ruled ", Sheet::Ruled, &mut ruled_trips),
            ("blank ", Sheet::Blank, &mut blank_trips),
        ] {
            let bare = engrave_sheet(&features, &opts(), sheet).expect("a ground");
            let measured = flatness::measure_plate(&bare.pixmap, opts(), MODE);
            let ink = flatness::measure_ink_plate(&page.pixmap, &bare.pixmap, opts(), MODE);
            let median_drop = (plate.median_sigma - measured.median_sigma) / plate.median_sigma;
            let flat_rise = measured.flat_percent - plate.flat_percent;
            eprintln!(
                "score candidate {name} {relative:<36} {} → M {:+7.2}%, F {:+6.2} · {}",
                show(measured),
                -100.0 * median_drop,
                flat_rise,
                show_ink(ink)
            );
            *trips += usize::from(median_drop > 0.25 || flat_rise > 10.0);
        }
    }
    assert_eq!(
        (ruled_trips, blank_trips),
        (0, 4),
        "the ruled sheet trips {ruled_trips} rows and the blank leaf {blank_trips}"
    );
}

/// **The evidence that this plate's ink pair has grip** (§11.11.5's per-plate
/// obligation).
///
/// The flatness pair on this plate is the paper: `M` is 0.496–0.556 on the
/// four frozen rows, and the mottle's own σ is almost exactly 0.5, so block
/// variance reads the stock rather than the music. The ink pair is a
/// difference against the ground, so it does not.
///
/// Every regression below is a **live control the plate ships**, so the
/// numbers are re-measured on every run rather than remembered — which is what
/// §11.8.1 rule 1 asks of a quoted figure. Measured at 512² on
/// `elf/elf64-x86_64-sparse.elf`, against the shipped page's
/// `ink% 22.6697 / depth 69.770`:
///
/// | regression | how it is reached | ink pair, at ±1% |
/// |---|---|---|
/// | the music erased entirely | [`Sheet::Ruled`] — the page's own ruling with nothing on it | **fails**: `ink%` −28.20%, `depth` −23.78% |
/// | §13.3's ambient reading, a third of the notes | `--treatment ambient` | **fails**: `ink%` −17.97%, `depth` −1.92% |
/// | §13.3's rejected chord rule | [`ChordRule::Dominance`] | passes: `ink%` +0.24%, `depth` −0.16% |
/// | §13.3's rejected clock | [`Clock::Address`] | passes: `ink%` −0.31%, `depth` +0.16% |
///
/// **The mottle cancels exactly rather than being estimated**, which is
/// §11.8.1 rule 6's compensated control and the reason a coverage statistic is
/// usable on a mottled sheet at all. It is asserted rather than measured by
/// mutation: the ground carries the same two-octave paper at the same
/// `"paper"` seed as the page, so an undrawn corner of the two renders is
/// **bit-identical**, pixel for pixel
/// (`the_ground_is_the_blank_leaf_and_not_the_render`). A difference that is
/// exactly zero needs no tolerance.
///
/// **And the limit this pair does have**, measured rather than assumed:
/// §13.3's two rejected rules move it by **+0.24% / −0.16%** (the chord by
/// dominance) and **+0.19% / −0.07%** (the address clock) — inside the band,
/// on both numbers. Both write *different notes in the same quantity*, and
/// `ink%` is a count and `depth` a mean contrast: neither can see a note that
/// moved a step. That is the class of regression this instrument is blind to
/// on this plate, it is named here rather than discovered later, and the
/// answer §11.3 prescribes for it is the one this plate has — a property test
/// on the geometry rather than on the picture
/// (`the_engraver_drew_every_note_the_model_holds_on_every_committed_fixture`,
/// which fails on a single dropped note).
///
/// Mutation: the ruled sheet drawing the music too (`draw_system`'s
/// `if !sheet.written() { return; }` removed, so no sheet is bare) fails with
/// `the rejected chord rule moves ink% by 19.73%, which is not the limit this
/// row records` — every measurement here is against a ground, and a ground
/// that carries the drawing makes all four numbers nonsense.
#[test]
fn the_ink_this_plate_lays_down_has_grip_on_the_music() {
    let features = analyze("elf/elf64-x86_64-sparse.elf").expect("the sparse fixture");
    let ground = ScorePlate
        .ground(&features, &opts())
        .expect("a ground")
        .pixmap;
    let shipped = ScorePlate
        .render(&features, &opts())
        .expect("a page")
        .pixmap;
    let base = flatness::measure_ink_plate(&shipped, &ground, opts(), MODE);
    eprintln!("score ink shipped: {}", show_ink(base));

    let against = |page: &Pixmap| -> (f64, f64) {
        let ink = flatness::measure_ink_plate(page, &ground, opts(), MODE);
        (
            100.0 * (ink.coverage - base.coverage) / base.coverage,
            100.0 * (ink.depth - base.depth) / base.depth,
        )
    };

    // The whole of it: the page with no music on it, which is this plate's own
    // rejected ground candidate.
    let ruled = engrave_sheet(&features, &opts(), Sheet::Ruled).expect("a ruled sheet");
    let (coverage, depth) = against(&ruled.pixmap);
    eprintln!("score ink no music at all:      {coverage:+7.2}% / {depth:+7.2}%");
    assert!(
        coverage.abs() > 1.0,
        "erasing the music moves ink% by {coverage:.2}%"
    );

    // A treatment that writes a third of the notes.
    let ambient = engrave_sheet(
        &features,
        &opts().with_treatment(Treatment::Ambient),
        Sheet::Page,
    )
    .expect("a page");
    let (coverage, depth) = against(&ambient.pixmap);
    eprintln!("score ink the ambient reading:  {coverage:+7.2}% / {depth:+7.2}%");
    assert!(
        coverage.abs() > 1.0 || depth.abs() > 1.0,
        "a third of the notes moves ink% by {coverage:.2}% and depth by {depth:.2}%"
    );

    // …and the limit, reported rather than asserted: two rules that move notes
    // without changing how many.
    for (name, port) in [
        (
            "the rejected chord rule",
            BuildPort {
                chord: ChordRule::Dominance,
                ..BuildPort::SHIPPED
            },
        ),
        (
            "the rejected clock     ",
            BuildPort {
                clock: Clock::Address,
                ..BuildPort::SHIPPED
            },
        ),
    ] {
        let regressed = render_under(&features, port);
        let (coverage, depth) = against(&regressed);
        eprintln!("score ink {name}: {coverage:+7.2}% / {depth:+7.2}%");
        assert!(
            coverage.abs() < 5.0,
            "{name} moves ink% by {coverage:.2}%, which is not the limit this row records"
        );
    }
}

/// Render the plate with the model built under a non-shipped rule.
fn render_under(features: &Features, port: BuildPort) -> Pixmap {
    // The engraver is handed a `Score`; which rules built it is the model's
    // business, which is exactly the separation being exercised here.
    let built = build::build_ported(
        features,
        Treatment::Modal,
        Orchestration::default_for(Treatment::Modal),
        port,
    );
    score::engrave_score(&built.score, &opts(), Sheet::Page)
        .expect("a page")
        .pixmap
}

// ---------------------------------------------------------------------------
// The two fields PR 24 added to a foundation struct
// ---------------------------------------------------------------------------

/// **The proof that extending `RenderOpts` was not a `FOUNDATION_VERSION`
/// event** (PR plan, Phase A item 3): *"adding a defaulted field that one
/// plate reads moves no pixel in the other eleven … and 'provably' means the
/// golden set says so."*
///
/// The golden set says so once, at merge; this says so on every run, which is
/// what keeps it true when the thirteenth plate reads `treatment` by accident.
///
/// Mutation: any other plate reading `opts.treatment` fails here by name.
/// Measured, by giving the tapestry's background fill a dependence on it:
/// `exactly one plate may read the musical options: ["tapestry: --treatment
/// moved 50544 pixel(s)", "score: --treatment moved 48421 pixel(s)"]`. A
/// *silent* read (`let _ = opts.treatment;`) leaves this green, which is the
/// honest scope of the test: it catches a read that reaches a pixel.
#[test]
fn the_musical_options_reach_exactly_one_plate() {
    let features = analyze("elf/elf64-x86_64-dyn.elf").expect("a fixture");
    let modal = RenderOpts::new(SIZE, true).with_treatment(Treatment::Modal);
    let ambient = RenderOpts::new(SIZE, true)
        .with_treatment(Treatment::Ambient)
        .with_orchestration(Some(Orchestration::Brass));
    let mut moved_plates: Vec<String> = Vec::new();
    let mut score_moved = 0_usize;
    for plate in plates::all() {
        let one = plate.render(&features, &modal).expect("a render").pixmap;
        let two = plate.render(&features, &ambient).expect("a render").pixmap;
        let moved = one
            .pixels()
            .iter()
            .zip(two.pixels())
            .filter(|(a, b)| a != b)
            .count();
        if moved > 0 {
            moved_plates.push(format!(
                "{}: --treatment moved {moved} pixel(s)",
                plate.id()
            ));
        }
        if plate.id() == "score" {
            score_moved = moved;
        }
    }
    let names: Vec<&str> = moved_plates
        .iter()
        .map(|line| line.split(':').next().unwrap_or(line))
        .collect();
    assert_eq!(
        names,
        ["score"],
        "exactly one plate may read the musical options: {moved_plates:?}"
    );
    assert!(
        score_moved > 1_000,
        "a different treatment must be a different page, and only {score_moved} pixels moved"
    );
}

/// The plate's own version and id, as the CLI and the goldens see them — the
/// citation §11.9's coupling rule is keyed off.
#[test]
fn the_registered_plate_is_the_one_this_file_measures() {
    let registered = plates::find("score").expect("the score plate is registered");
    assert_eq!(registered.version(), PLATE_VERSION);
    assert_eq!(registered.version(), 1);
    assert_eq!(
        plates::all()
            .iter()
            .position(|plate| plate.id() == "score")
            .expect("registered"),
        9,
        "§7.1's declared order puts the score tenth"
    );
}
