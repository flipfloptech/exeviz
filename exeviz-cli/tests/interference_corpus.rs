//! The interference plate over the committed corpus (design §7.6, §12.3,
//! §11.11.5; PR 22).
//!
//! # Why this file exists
//!
//! Five things this plate owes cannot be checked beside the plate, because
//! `exeviz-render`'s own tests resolve `exeviz-core` with `types-only` — the
//! B1 boundary working as intended (§2.3) — and all five need a real analysis:
//!
//! 1. **§12.3's row on real material.** 3,000 emitters is "uniform VA sampling
//!    (fixed count, not a cap on data)", which is a stronger claim than "a cap
//!    that does not bind" and needs the stronger test: the count is the same
//!    number on every input, and no render writes an `exeviz:caps` key at any
//!    canvas size (§11.8.1 rule 3).
//! 2. **§7.6's speckle claim, measured at the shipped constants** rather than
//!    repeated (§11.8.1 rule 4). It does not survive, and
//!    [`one_emitter_per_function_is_not_the_speckle_the_note_describes`]
//!    is what re-measures the replacement on every run.
//! 3. **§11.11.5's blank-ground control**, which needs the committed freeze,
//!    the real fixtures and the shared metric at once — *and* the measurement
//!    that rejected the other candidate ground.
//! 4. **The evidence that the two frozen instruments have grip**, which is
//!    measured by rendering regressions and is therefore plate-specific.
//! 5. **§11.8.1 rule 4's parameter reconstruction**, which needs the shipped
//!    geometry run over `archive/proto-interference`'s parameter values on a
//!    subject a golden covers.
//!
//! # Cost is the constraint here, and it shapes every test below
//!
//! This is the one `O(pixels × emitters)` plate (§12.2). Every sweep that can
//! stop at [`interference::describe_at`] does — the census costs no pixel —
//! and every test that must rasterise does it at 512² and shares its renders.

mod support;

use exeviz_core::analysis;
use exeviz_core::features::Features;
use exeviz_render::flatness::{self, Flatness, Ink};
use exeviz_render::plate::{FurnitureMode, Plate, RenderOpts};
use exeviz_render::plates::interference::source::Shape;
use exeviz_render::plates::interference::{self, field, source, Interference, Port};

use support::{fixtures_dir, CAP_SIZE_WITNESSES, FAST_FIXTURES};

/// **Every fixture the golden plan renders this plate at**: the fast four plus
/// §11.3's six full-set fixtures.
///
/// The three the `Tier::Code` plates decline — the aarch64, ppc64 and packed
/// PE — are not here, and this is one of the six that declines them.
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
const MODE: FurnitureMode = FurnitureMode::None;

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

// ---------------------------------------------------------------------------
// §12.3: a fixed count, not a cap
// ---------------------------------------------------------------------------

/// **The sampling count is 3,000 on every committed input, and no render
/// reports anything** (§12.3, §11.8.1 rule 3).
///
/// §12.3 calls this row "uniform VA sampling (fixed count, not a cap on
/// data)", which is a stronger claim than "a cap that does not bind": the test
/// that stands in for a reporting channel is one that shows the number is a
/// *constant* over the whole corpus rather than one that happens to sit below
/// a limit. The census is printed on every run, because "3,000 samples on
/// every input" is the sort of claim a reader should be able to re-read rather
/// than trust.
///
/// The pair matters and both halves are here: a channel that always reports
/// and one that never does are equally vacuous, so the plate's densest
/// committed subject and its sparsest are both rendered — at **two canvas
/// sizes**, because §12.3 permits a cap to depend on `RenderOpts` and the only
/// way to show this one does not is to ask at two.
///
/// Mutation: `caps.record_if(built.kept < source::EMITTERS, "interference_emitters")`
/// in the renderer — the shape a plate that mistook the count for a cap would
/// write, since every real subject has gaps — fails with
/// *"elf/elf64-x86_64-pie-unstripped.elf at 512² reported
/// ["interference_emitters"]"*.
#[test]
fn the_sampling_count_is_fixed_and_nothing_is_reported() {
    let mut swept = 0_usize;
    let mut widest = 0.0_f64;
    let mut narrowest = f64::INFINITY;
    for relative in PLAN_FIXTURES {
        let Some(features) = analyze(relative) else {
            continue;
        };
        let census = interference::describe(&features);
        eprintln!(
            "interference: {relative:<40} {:>5}/{:>5} kept ({:>6.2}%) of {:>4} functions · VA \
             span {:>8} · spacing {:>7.3} px = {:.4} λ · k [{:.4}, {:.4}]",
            census.kept,
            census.offered,
            100.0 * census.coverage(),
            census.functions,
            census.va_span,
            census.spacing_px,
            census.spacing_in_wavelengths,
            census.k_range.0,
            census.k_range.1,
        );
        assert_eq!(
            census.offered, 3_000,
            "{relative}: {} samples offered, and §12.3's row is 3,000",
            census.offered
        );
        // The count does not follow the subject: it is the plate's.
        assert!(
            census.kept <= census.offered,
            "{relative}: kept more than were offered"
        );
        // §7.6's continuity criterion, on every committed subject.
        assert!(
            census.spacing_in_wavelengths < 1.0,
            "{relative}: neighbours are {:.4} wavelengths apart, and a \
             continuous wavefront needs under one",
            census.spacing_in_wavelengths
        );
        widest = widest.max(census.spacing_in_wavelengths);
        narrowest = narrowest.min(census.spacing_in_wavelengths);
        // §7.6's band, on real material.
        assert!(
            census.k_range.0 >= source::K_MIN - 1e-6 && census.k_range.1 <= source::K_MAX + 1e-6,
            "{relative}: k left [{}, {}]",
            source::K_MIN,
            source::K_MAX
        );
        swept += 1;
    }
    assert!(swept >= 8, "only {swept} fixtures analysed");
    eprintln!(
        "interference: spacing over the corpus spans {narrowest:.4} to {widest:.4} wavelengths"
    );

    // Nothing is reported — on the densest committed subject and on the
    // sparsest, at two canvas sizes each.
    for relative in [
        "elf/elf64-x86_64-pie-unstripped.elf",
        "elf/elf64-x86_64-sparse.elf",
    ] {
        let features = analyze(relative).expect("it analyses");
        for size in [SIZE, 1_024] {
            let output = Interference
                .render(&features, &RenderOpts::new(size, true))
                .expect("it renders");
            assert!(
                output.caps.is_empty(),
                "{relative} at {size}² reported {:?}",
                output.caps.names()
            );
        }
    }
    assert!(
        !CAP_SIZE_WITNESSES
            .iter()
            .any(|(id, _)| *id == "interference"),
        "this plate's report is empty at every size, so it declares no size witness"
    );
}

// ---------------------------------------------------------------------------
// §11.8.1 rule 4: §7.6's speckle claim, measured
// ---------------------------------------------------------------------------

/// **§7.6's "one emitter per function is laser speckle" does not survive
/// measurement at the shipped constants, and neither did PR 22's first
/// replacement for it** (§11.8.1 rule 4, and rule 1's clause about
/// replacements).
///
/// The sentence said: "One emitter per function is a *sparse* array —
/// neighbours **tens of wavelengths** apart, phases scrambled, the sum a
/// Gaussian random field, which is to say laser speckle."
///
/// # What the population says, rather than what one subject says
///
/// **The per-function spacing is not a property of the arrangement at all; it
/// is a property of the subject, and it varies by a factor of 48.** Over the
/// ten committed fixtures it runs **2.7891 to 134.2285 wavelengths** (2 to 312
/// emitters), and over the three dogfood binaries **0.2895 to 3.5987** (4,265
/// to 327). So §7.6's "tens of wavelengths" is true of **9 of the 10
/// committed fixtures** and of **none of the three subjects §7.6 quotes its
/// other numbers on** — and PR 22's first replacement, which quoted only the
/// three dogfood figures, was as one-sided in the other direction. What is
/// invariant is the *plate*: its own spacing sits inside **0.2987–0.6927 λ**
/// on every committed fixture and 0.3366–0.4329 on the three dogfood
/// subjects, because the count is the plate's and the sampling is uniform in
/// address. **That stability is the argument for uniform address sampling**,
/// and it is a stronger one than either version of the sentence.
///
/// # The two speckle criteria disagree, and that is reported rather than
/// resolved
///
/// [`field::Speckle`] carries two statistics with exact predictions for
/// "fully developed speckle", and a criterion chosen after seeing which way
/// it points is not evidence, so both are asserted here:
///
/// * **the brightest 1% of pixels carry 5.605% of the light** — by this the
///   per-function field is *further* from speckle on every subject with a
///   real function population: 13.844% against the plate's 6.631% on the
///   sparse fixture, and 27.214% against 10.065% on `kernel32`, 12.542%
///   against 10.878% on `ls`, 9.806% against 8.373% on `bat`;
/// * **the block contrast `σ(I)/⟨I⟩` is 1** — by this it is *nearer* on the
///   sparse fixture (0.9320 against 0.9018) and on `ls` (0.9054 against
///   0.8487), and further on `kernel32` (0.8713 against 0.8962) and `bat`
///   (0.8871 against 0.8976).
///
/// Neither reaches the speckle limit on any subject. The honest reading is
/// that the per-function field is **not** a Gaussian random field and is not
/// approaching one; what it is, is *clumped* — the tail statistic is picking
/// up the individual rays and the one hot arc that a ring of unevenly spaced
/// sources throws, which is §7.6's *other* named failure and the one the
/// amplitude low-pass exists for.
///
/// # And the cost on the picture is subject-dependent too
///
/// `M` under the per-function arrangement moves by **−80.79% to +182.91%**
/// across seven subjects — `kernel32` −80.79%, `pe64-x86_64` −41.80%, `bat`
/// −9.96%, `ls` −6.77%, the sparse fixture **+31.48%**, `elf64-x86_64-dyn`
/// +84.94%, `elf64-x86_64-codegen` +182.91% (the last four are printed by
/// [`the_ink_pair_has_grip_on_this_plate`] on every run). **On the sparse
/// fixture — the only committed input whose function population is comparable
/// to `ls`'s, 312 against 327 — the sign reverses.** §7.6 quotes the range and
/// not `kernel32`'s figure, which is its extremum.
///
/// Rule 4's tell is satisfied: the control needs no parameter the plate does
/// not ship — only a different rule for *which* addresses carry an emitter —
/// so this is measuring the plate's regime and not the note's.
///
/// Mutation: pointing [`Shape::PerFunction`] at the uniform sampler (so the
/// "control" is the plate) fails with *"elf/elf64-x86_64-dyn.elf: the control
/// samples 1166 addresses and the plate samples 1166: this is not a
/// control"*. Pointing it at the uniform sampler at a *quarter* of the count
/// — so the control is still a control but its density is the plate's rather
/// than the subject's — fails the population half instead, with *"0 of 10
/// committed fixtures put neighbours ten or more wavelengths apart"*.
/// Compressing the per-function slot grid eightfold, so the function list
/// lands in an eighth of the ring, fails the criteria half with *"by block
/// contrast the control is 0.2450 from the speckle limit and the plate
/// 0.0982, so the two criteria no longer disagree and §7.6 says they do"*.
#[test]
fn one_emitter_per_function_is_not_the_speckle_the_note_describes() {
    let mut control_spacings: Vec<f64> = Vec::new();
    let mut plate_spacings: Vec<f64> = Vec::new();
    let mut counts: Vec<usize> = Vec::new();
    for relative in PLAN_FIXTURES {
        let Some(features) = analyze(relative) else {
            continue;
        };
        let plate = interference::describe_at(&features, SIZE, Shape::Subject);
        let control = interference::describe_at(&features, SIZE, Shape::PerFunction);
        eprintln!(
            "interference: {relative:<40} plate {:>5} emitters at {:.4} λ · per-function {:>5} \
             at {:>8.4} λ",
            plate.kept, plate.spacing_in_wavelengths, control.kept, control.spacing_in_wavelengths,
        );
        assert_ne!(
            control.kept, plate.kept,
            "{relative}: the control samples {} addresses and the plate samples \
             {}: this is not a control",
            control.kept, plate.kept
        );
        control_spacings.push(control.spacing_in_wavelengths);
        plate_spacings.push(plate.spacing_in_wavelengths);
        counts.push(control.kept);
    }
    let widest = control_spacings.iter().copied().fold(0.0_f64, f64::max);
    let narrowest = control_spacings
        .iter()
        .copied()
        .fold(f64::INFINITY, f64::min);
    let plate_widest = plate_spacings.iter().copied().fold(0.0_f64, f64::max);
    let plate_narrowest = plate_spacings.iter().copied().fold(f64::INFINITY, f64::min);
    let tens = control_spacings.iter().filter(|s| **s >= 10.0).count();
    eprintln!(
        "interference: one emitter per function puts neighbours {narrowest:.4} to {widest:.4} \
         wavelengths apart over {} committed subjects ({} to {} emitters), a factor of {:.1}, \
         and {tens} of them are the \"tens of wavelengths\" §7.6 claimed; the plate's own \
         sampling stays inside {plate_narrowest:.4}-{plate_widest:.4} on every one of them",
        control_spacings.len(),
        counts.iter().copied().min().unwrap_or(0),
        counts.iter().copied().max().unwrap_or(0),
        widest / narrowest,
    );
    // §7.6 quotes both halves of that, so both are pinned: "tens of
    // wavelengths" is true of most of this corpus and of none of the three
    // subjects the plate is quoted on, and the plate's own spacing is the
    // thing that does not move.
    assert_eq!(
        tens,
        9,
        "{tens} of {} committed fixtures put neighbours ten or more wavelengths apart",
        control_spacings.len()
    );
    // The invariant that *is* the argument: the plate's array is continuous on
    // every subject, and the per-function one is whatever the subject makes it.
    assert!(
        plate_widest < 1.0,
        "the plate's own spacing reached {plate_widest:.4} wavelengths"
    );
    assert!(
        widest / narrowest > 20.0,
        "the per-function spacing spans only {:.1}x across the corpus, so it \
         is not the subject's after all",
        widest / narrowest
    );

    // The picture statistic, on the two committed subjects with a real
    // function population — everything else in the corpus has 2 to 11
    // functions, which is a handful of lamps rather than an array.
    // The sparse fixture is the only committed subject with a function
    // *population*: 312, where every other fixture has 2 to 11 — a handful of
    // lamps rather than an array, and the PE's four of them make a
    // per-function field with a smaller tail than fully developed speckle,
    // which says nothing about the arrangement and everything about there
    // being four sources. The dogfood measurement is in the plate's module
    // documentation and is reproduced by `interference_sweep`.
    let mut shares = Vec::new();
    for relative in ["elf/elf64-x86_64-sparse.elf"] {
        let features = analyze(relative).expect("it analyses");
        let mut measured = Vec::new();
        for (label, shape) in [
            ("plate", Shape::Subject),
            ("per-function", Shape::PerFunction),
        ] {
            let built = source::build(&features, SIZE, shape);
            let field = field::sum(SIZE, &built.emitters, field::BANDS);
            let speckle = field::speckle(&field, &built.emitters);
            eprintln!(
                "interference: {relative:<30} {label:<13} block contrast {:.4} · top 1% carries \
                 {:.3}% · over {} blocks / {} px  (fully developed speckle: {:.3} and {:.3}%)",
                speckle.contrast,
                speckle.top_share,
                speckle.blocks,
                speckle.pixels,
                field::SPECKLE_CONTRAST,
                field::SPECKLE_TOP_SHARE,
            );
            assert!(speckle.blocks >= 30, "{label}: {} blocks", speckle.blocks);
            measured.push(speckle);
        }
        let (plate, control) = (measured[0], measured[1]);
        assert!(
            control.top_share > 2.0 * field::SPECKLE_TOP_SHARE,
            "{relative}: the per-function field's brightest 1% carries {:.3}%, \
             and fully developed speckle carries {:.3}%",
            control.top_share,
            field::SPECKLE_TOP_SHARE
        );
        assert!(
            control.top_share > plate.top_share,
            "{relative}: the per-function field concentrates {:.3}% of the \
             light in its top 1% and the plate concentrates {:.3}%, so the \
             control is not the more evenly spread of the two",
            control.top_share,
            plate.top_share
        );
        // **The second criterion, asserted rather than printed, and it points
        // the other way on this subject.** A criterion chosen after seeing
        // which way it points is not evidence, so the disagreement is pinned:
        // by block contrast the control is *nearer* the speckle limit here
        // (and on `ls`), while by the tail it is further (here and on all
        // three dogfood subjects). Neither reaches the limit.
        let plate_gap = (plate.contrast - field::SPECKLE_CONTRAST).abs();
        let control_gap = (control.contrast - field::SPECKLE_CONTRAST).abs();
        assert!(
            control_gap < plate_gap,
            "{relative}: by block contrast the control is {control_gap:.4} \
             from the speckle limit and the plate {plate_gap:.4}, so the two \
             criteria no longer disagree and §7.6 says they do"
        );
        assert!(
            plate_gap > 0.05 && control_gap > 0.05,
            "{relative}: a block contrast within 0.05 of 1.000 would be \
             speckle, and the two read {:.4} and {:.4}",
            plate.contrast,
            control.contrast
        );
        shares.push((plate.top_share, control.top_share));
    }
    eprintln!(
        "interference: the brightest 1% carries {:.2}% (plate) and {:.2}% (per-function) on the \
         sparse fixture, against {:.3}% for fully developed speckle — while by block contrast \
         the control is the NEARER of the two. The two criteria disagree; neither reaches the \
         limit; the per-function field is clumped rather than Gaussian.",
        shares[0].0,
        shares[0].1,
        field::SPECKLE_TOP_SHARE,
    );
}

// ---------------------------------------------------------------------------
// §11.11.5: the blank-ground control and the ink pair's grip
// ---------------------------------------------------------------------------

/// **The frozen rows are not satisfied by this plate's own ground** (§11.11.5).
///
/// The ground is the Bessel bullseye: the same 3,000 emitters on a perfect
/// circle, one wavenumber, one amplitude. It keeps the composition, the
/// cardioid, the whole tone chain, the transfer curves, the lace and the
/// vignette, and it drops everything the binary decided.
///
/// `golden_images`'s `every_plate_is_distinguished_from_its_own_ground` asks
/// the same question for every registered plate off the shared table; this is
/// the plate-specific half §11.11.5 asks for — the numbers, printed, so the
/// gate's real grip on *this* plate is visible rather than inferred.
///
/// **The verdict is 1 of 4**, and the other three are reported rather than
/// hidden — the same class as specimen's and murmuration's, and for a reason
/// this plate shares with cartography: on the three small fixtures the
/// **ground's `M` is higher than the plate's**, because a clean bullseye is
/// the sharpest thing this plate can draw and a 4 KB synthetic ELF whose whole
/// function set fits inside one entropy window has no wobble to give the loop.
/// The `M` half therefore cannot be tripped by a blank sheet on those rows at
/// all, and the row that is live is the **sparse fixture** — 312 functions,
/// which is the only one in the corpus with a function population — where the
/// ground moves `M` −73.87% and `F` +20.47.
///
/// That is what §11.11.5's second instrument is for, and the ink pair is
/// wide awake here: 66.90–94.12% coverage at a depth of 31.78–40.61 codes.
/// [`the_ink_pair_has_grip_on_this_plate`] is the evidence.
///
/// Mutation: pointing [`Interference::ground`] at [`Plate::render`] — the
/// §11.11.5 mutation the trait's own documentation names — fails with
/// *"elf/elf64-x86_64-dyn.elf: a control that is the thing it controls proves
/// nothing"*.
#[test]
fn the_freeze_is_not_satisfied_by_this_plates_own_ground() {
    let mut tripped = 0_usize;
    for relative in FAST_FIXTURES {
        let features = analyze(relative).expect("a fast fixture analyses");
        let drawn = Interference
            .render(&features, &opts())
            .expect("a render")
            .pixmap;
        let bare = Interference
            .ground(&features, &opts())
            .expect("a ground")
            .pixmap;
        assert_ne!(
            drawn.data(),
            bare.data(),
            "{relative}: a control that is the thing it controls proves nothing"
        );
        let plate = flatness::measure_plate(&drawn, opts(), MODE);
        let ground = flatness::measure_plate(&bare, opts(), MODE);
        let ink = flatness::measure_ink_plate(&drawn, &bare, opts(), MODE);
        // §11.11.4's rule, applied to the ground against the freeze.
        let median_drop = (plate.median_sigma - ground.median_sigma) / plate.median_sigma;
        let flat_rise = ground.flat_percent - plate.flat_percent;
        eprintln!(
            "interference ground: {relative:<40} plate {} · ground {} → M {:+7.2}%, F {:+6.2} · \
             {}",
            show(plate),
            show(ground),
            -100.0 * median_drop,
            flat_rise,
            show_ink(ink),
        );
        let trips = median_drop > 0.25 || flat_rise > 10.0;
        tripped += usize::from(trips);
    }
    assert!(tripped >= 1, "the ground trips {tripped} rows of four");
}

/// **The ground this plate rejected, and why the rejection is a number**
/// (§11.11.5).
///
/// The physically prior object is the *unexposed frame* — no emitters at all,
/// which is what the plate would print before any light — and it is the weaker
/// control for the reason §11.11.5 gives about cartography's furniture: an
/// emptier ground is easier to distinguish, so a verdict against it claims
/// less. Measured, it is the extremum of both statistics (`M` 0.000,
/// `F` 100.00), so *every* render of the plate trips it, including one that
/// drew nothing but the ground's own bullseye — which is exactly the case the
/// control exists to catch.
///
/// The bullseye is the stronger choice on the same numbers: it also trips
/// 4 of 4, and it does it while being a picture the plate can actually draw.
///
/// Mutation: pointing [`Interference::ground`] at the unexposed frame makes
/// the last assertion fail with *"the ground the plate rejected cannot tell
/// the bullseye from a render, and that is the whole point of rejecting it"*.
#[test]
fn the_ground_this_plate_rejected_is_the_weaker_control() {
    let relative = "elf/elf64-x86_64-dyn.elf";
    let features = analyze(relative).expect("it analyses");
    let drawn = Interference
        .render(&features, &opts())
        .expect("a render")
        .pixmap;
    let bullseye = Interference
        .ground(&features, &opts())
        .expect("a ground")
        .pixmap;
    let unexposed = interference::render_dark(&features, &opts())
        .expect("the rejected ground")
        .pixmap;

    let plate = flatness::measure_plate(&drawn, opts(), MODE);
    let a = flatness::measure_plate(&bullseye, opts(), MODE);
    let b = flatness::measure_plate(&unexposed, opts(), MODE);
    eprintln!(
        "interference grounds: plate {} · bullseye {} · unexposed {}",
        show(plate),
        show(a),
        show(b)
    );
    // The unexposed frame is the extremum: nothing is flatter than nothing.
    assert!(
        b.median_sigma < 1e-9 && b.flat_percent > 99.99,
        "the unexposed frame measures {}",
        show(b)
    );
    // Which is why it is the weaker control: the bullseye — a picture with
    // 3,000 emitters and a full tone chain in it — is itself distinguished
    // from the frame, so a freeze against the frame could not notice a plate
    // that had stopped reading the binary at all.
    let ground_against_frame = (a.median_sigma - b.median_sigma) / a.median_sigma;
    assert!(
        ground_against_frame > 0.25,
        "the ground the plate rejected cannot tell the bullseye from a render, \
         and that is the whole point of rejecting it"
    );
    eprintln!(
        "interference grounds: the bullseye is itself {:.1}% of M above the unexposed frame, so a \
         freeze against the frame would pass a plate that had stopped reading the binary",
        100.0 * ground_against_frame
    );
}

// ---------------------------------------------------------------------------
// §11.8.1 rule 4: the parameter reconstruction
// ---------------------------------------------------------------------------

/// **The prototype's four parameters, run through the shipped geometry**
/// (§11.8.1 rule 4).
///
/// > Hold *every* parameter at the prototype's value — including the ones the
/// > design deliberately changed — run the shipped geometry over them, and
/// > assert the prototype's published figures.
///
/// The published figure this reconstructs is §11.11.2's `interference` row,
/// **25.82 / 2.9** on `/usr/bin/ls` at 2048². Measured here on the committed
/// corpus at 512², where the absolute values are a different subject at a
/// different size, the check is the *attribution*: each of the four departures
/// separately, so a reader can see which one moves the plate and by how much.
/// The dogfood measurement that closes the loop is in the plate's own module
/// documentation, and the numbers there are reproduced by
/// `cargo run --release --example interference_sweep`.
///
/// What it finds, printed on every run: **three of the four departures are
/// worth about a percent of `M` and the fourth is worth a third of it.** The
/// colour space — §7.2.6 and §7.4.4's linear-light shading with one sRGB
/// encode, against the prototype's coded ramp — is the whole of the gap.
///
/// Mutation: making [`Port::PROTOTYPE`] equal [`Port::SHIPPED`] — the vacuous
/// reconstruction, which is the failure mode this test is most at risk of —
/// fails with *"the reconstruction is the shipped plate: M moved 0.00%"*.
#[test]
fn the_prototypes_parameters_reconstruct_a_different_plate() {
    let relative = "elf/elf64-x86_64-codegen.elf";
    let features = analyze(relative).expect("it analyses");
    let shipped = Interference
        .render(&features, &opts())
        .expect("a render")
        .pixmap;
    let base = flatness::measure_plate(&shipped, opts(), MODE);
    eprintln!("interference port: {relative} shipped {}", show(base));

    let mut biggest = 0.0_f64;
    let mut biggest_name = "";
    for (label, port) in [
        (
            "entropy at the function entry",
            Port {
                entropy_at_function_entry: true,
                ..Port::SHIPPED
            },
        ),
        (
            "amplitude bounded to +-87.5%",
            Port {
                wide_amplitude: true,
                ..Port::SHIPPED
            },
        ),
        (
            "the second, finer wobble",
            Port {
                fine_wobble: true,
                ..Port::SHIPPED
            },
        ),
        (
            "the coded colour path",
            Port {
                coded_colour: true,
                ..Port::SHIPPED
            },
        ),
        ("all four (the prototype)", Port::PROTOTYPE),
    ] {
        let rendered = interference::render_ported(&features, &opts(), port).expect("a render");
        let measured = flatness::measure_plate(&rendered.pixmap, opts(), MODE);
        let moved = (measured.median_sigma - base.median_sigma) / base.median_sigma;
        eprintln!(
            "interference port: {label:<30} {} → M {:+7.2}%, F {:+6.2}",
            show(measured),
            100.0 * moved,
            measured.flat_percent - base.flat_percent,
        );
        if moved.abs() > biggest {
            biggest = moved.abs();
            biggest_name = label;
        }
        if port == Port::PROTOTYPE {
            assert!(
                moved.abs() > 0.01,
                "the reconstruction is the shipped plate: M moved {:.2}%",
                100.0 * moved
            );
            // Every pixel of it: a reconstruction that moved four numbers and
            // no pixels would be a reconstruction of nothing.
            assert_ne!(rendered.pixmap.data(), shipped.data());
        }
    }
    assert_eq!(
        biggest_name,
        "the coded colour path",
        "the largest single departure is {biggest_name}, at {:.2}% of M",
        100.0 * biggest
    );
}

/// **What the two frozen instruments catch on this plate, and what they do
/// not** (§11.11.5's "the *evidence* that it has grip").
///
/// Grip is measured by rendering regressions, and a regression is a
/// plate-specific object. Three of the five here are **live controls** — the
/// reconstruction and the per-function arrangement, both reachable through the
/// plate's own public surface — so their numbers are re-measured on every run
/// rather than remembered. The other two were run by mutation and are recorded
/// here:
///
/// | regression | flatness gate | ink pair, at ±1% |
/// |---|---|---|
/// | the prototype's four parameters ([`Port::PROTOTYPE`]) | passes 4 of 4 | **fails 4 of 4**: `ink%` +2.37% to +35.67%, `depth` −0.27% to −23.05% |
/// | one emitter per function ([`Shape::PerFunction`]) | fails 1 of 4 (`M` −41.80%, `F` +11.09 on the PE) | **fails 4 of 4**: `ink%` −11.42% to +25.47%, `depth` +3.85% to +19.50% |
/// | the amplitude bound widened to ±87.5% | fails 1 of 4 (`M` −43.26% on the PE) | **fails 2 of 4**: `ink%` +1.06% and +2.31%; ±0.43% on the other two |
/// | the vignette off (`VIGNETTE` 0.35 → 0.0), by mutation | passes 4 of 4 (three "large moves in the good direction") | **fails 4 of 4**: `ink%` +1.75% to +6.66%, `depth` +12.07% to +23.23% |
/// | the nodal lace off (`NODAL_GAIN` 1.5 → 0.0), by mutation | fails 1 of 4 (`M` −60.7%, `F` +14.04 on the PE) | **fails 4 of 4**: `depth` −12.22% to −16.17% |
/// | the cardioid off (isotropic emitters), by mutation | passes 4 of 4 | **fails 4 of 4**: `ink%` +2.76% to +33.12%, `depth` +12.76% to +38.89% |
///
/// So the pair is the instrument with grip here — 4 of 4 on five of the six —
/// and the flatness gate is nearly inert, catching only the PE row and only
/// when the source itself changes. That is the same position specimen,
/// orrery, murmuration, tapestry and sediment are in, and it is why §11.11.5
/// made the second instrument unconditional.
///
/// The one row that is not 4 of 4 is worth its own line, because it is the
/// honest bottom of the instrument's range on this plate: widening the
/// amplitude bound to the prototype's ±87.5% moves `ink%` by only 0.02–0.43%
/// on the two fixtures whose whole function set fits inside one entropy
/// window, since an amplitude signal read off six functions has almost
/// nothing in it to widen.
///
/// **This plate is *not* in sediment's third class.** Its palette is computed
/// in the sense §7.2.5 means, but the three transfer curves are **monotone in
/// luminance** by construction ([`the_transfer_curves_are_monotone_in_luminance`]
/// in the plate's own tests), so a change to the picture is a change to its
/// luminance and the pair is built to see exactly that. Sediment's limit is
/// that the Michel-Lévy locus moves across constant luminance; nothing here
/// does.
///
/// Mutation: measuring each regression against *its own* ground rather than
/// against the plate's — the confound §11.8.1 rule 6 is about, since a
/// control that moves with the treatment is not a control — fails with *"the
/// ink pair caught the amplitude bound at +-87.5% on 4 rows of four"*. Every
/// row reports a different number, which is the tell: the statistic is then a
/// difference between two things that both moved.
#[test]
fn the_ink_pair_has_grip_on_this_plate() {
    let mut fired = [0_usize; 3];
    for relative in FAST_FIXTURES {
        let features = analyze(relative).expect("a fast fixture analyses");
        let ground = Interference
            .ground(&features, &opts())
            .expect("a ground")
            .pixmap;
        let plate = Interference
            .render(&features, &opts())
            .expect("a render")
            .pixmap;
        let base_ink = flatness::measure_ink_plate(&plate, &ground, opts(), MODE);
        let base_flat = flatness::measure_plate(&plate, opts(), MODE);

        let regressions = [
            (
                "the prototype's four parameters",
                interference::render_ported(&features, &opts(), Port::PROTOTYPE)
                    .expect("a render")
                    .pixmap,
            ),
            (
                "one emitter per function",
                interference::render_wavefront(
                    &features,
                    &opts(),
                    Shape::PerFunction,
                    field::BANDS,
                    Port::SHIPPED,
                )
                .expect("a render")
                .pixmap,
            ),
            (
                "the amplitude bound at +-87.5%",
                interference::render_ported(
                    &features,
                    &opts(),
                    Port {
                        wide_amplitude: true,
                        ..Port::SHIPPED
                    },
                )
                .expect("a render")
                .pixmap,
            ),
        ];
        for (slot, (label, regressed)) in regressions.into_iter().enumerate() {
            // Against the **plate's own** ground, not the regression's: the
            // pair is a difference against a control image, and moving the
            // control with the treatment is exactly the confound §11.8.1
            // rule 6 is about.
            let ink = flatness::measure_ink_plate(&regressed, &ground, opts(), MODE);
            let flat = flatness::measure_plate(&regressed, opts(), MODE);
            let coverage = (ink.coverage - base_ink.coverage) / base_ink.coverage;
            let depth = (ink.depth - base_ink.depth) / base_ink.depth;
            let median = (flat.median_sigma - base_flat.median_sigma) / base_flat.median_sigma;
            let flat_rise = flat.flat_percent - base_flat.flat_percent;
            let ink_fires = coverage.abs() > flatness::INK_BAND || depth.abs() > flatness::INK_BAND;
            let gate_fires = median < -0.25 || flat_rise > 10.0;
            eprintln!(
                "interference grip: {relative:<40} {label:<32} ink% {:+7.2}% depth {:+7.2}% \
                 [{}] · M {:+7.2}% F {:+6.2} [{}]",
                100.0 * coverage,
                100.0 * depth,
                if ink_fires { "FAILS" } else { "passes" },
                100.0 * median,
                flat_rise,
                if gate_fires { "FAILS" } else { "passes" },
            );
            fired[slot] += usize::from(ink_fires);
        }
    }
    for (slot, label, expected) in [
        ("the prototype's four parameters", 4),
        ("one emitter per function", 4),
        // Two, and the doc comment says why: on the two fixtures whose whole
        // function set fits inside one entropy window there is almost no
        // amplitude signal to widen.
        ("the amplitude bound at +-87.5%", 2),
    ]
    .into_iter()
    .enumerate()
    .map(|(slot, (label, expected))| (slot, label, expected))
    {
        assert_eq!(
            fired[slot], expected,
            "the ink pair caught {label} on {} rows of four",
            fired[slot]
        );
    }
}
