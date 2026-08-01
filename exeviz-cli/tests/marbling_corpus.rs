//! The marbling plate over the committed corpus (design §7.12, §12.3,
//! §11.11.5; PR 20).
//!
//! # Why this file exists
//!
//! Five things this plate owes cannot be checked beside the plate, because
//! `exeviz-render`'s own tests resolve `exeviz-core` with `types-only` — the
//! B1 boundary working as intended (§2.3) — and all five need a real analysis:
//!
//! 1. **§12.3's counts are fixed on real material**, not just on the synthetic
//!    subjects the plate's own tests build. §12.3 calls 2,000 drops, 19
//!    gestures and 64 walk nodes *fixed counts rather than data caps*, which
//!    is a claim about every input there is; this is the half of it the corpus
//!    can answer, and it is also §11.8.1 rule 3's "drive the densest reachable
//!    parameters" for a plate whose report is always empty.
//! 2. **The byte-tier half of §7.12 runs on real inputs that have no code**:
//!    this is a `Tier::Bytes` plate, so the aarch64, ppc64 and packed fixtures
//!    — which every `Tier::Code` plate declines — are sheets it must draw, and
//!    they are the only committed inputs that exercise §7.12's degradation
//!    rule end to end.
//! 3. **§11.11.5's blank-ground control**, which needs the committed freeze,
//!    the real fixtures and the shared metric at once.
//! 4. **The evidence that the two frozen instruments have grip**, which is
//!    measured by rendering regressions — and on this plate the answer is the
//!    opposite of every plate before it, for a reason that is the plate's
//!    central invariant. See
//!    [`the_flatness_gate_is_this_plates_instrument_and_the_ink_pair_is_not`].
//! 5. **The geometry test §11.3 prescribes** for a plate whose ink is a field
//!    ([`the_sparse_fixture_is_a_full_sheet`]).
//!
//! Cost is the reason the sweeps here are `describe`-shaped wherever they can
//! be: this is the slowest plate in the set (§7.12: ~85 s at 2048², measured
//! 5.4 s at 512²), and `describe` composes the bath and stops before the
//! per-pixel walk.

mod support;

use exeviz_core::analysis;
use exeviz_render::flatness;
use exeviz_render::plate::{FurnitureMode, Plate, RenderOpts};
use exeviz_render::plates::marbling::score::{
    HandTier, Rules, DROP_BUDGET, FLOWERS, GESTURES, MAX_WALK, PETALS,
};
use exeviz_render::plates::marbling::veins::Veins;
use exeviz_render::plates::marbling::{self, Marbling, Sheet};

use support::{fixtures_dir, CAP_SIZE_WITNESSES, FAST_FIXTURES};

/// **Every fixture the golden plan renders this plate at** — the fast four,
/// §11.3's six full-set fixtures, and the three the `Tier::Code` plates
/// decline and this one does not.
const PLAN_FIXTURES: [&str; 14] = [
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
    "pe/pe64-x86_64-packed.exe",
    "elf/elf64-aarch64-dyn.elf",
    "elf/elf64be-ppc64-exec.elf",
    "malformed/elf64-zero-vsize.elf",
];

/// The grid the geometry statistics are measured on — the same one the plate's
/// own tests use.
const GRID: usize = 128;

/// Analyse one fixture, or `None` for an input §9.1 refuses to identify.
fn analyze(relative: &str) -> Option<exeviz_core::features::Features> {
    let path = fixtures_dir().join(relative);
    let data = std::fs::read(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
    analysis::analyze(&data, relative).ok()
}

/// **§12.3's counts are fixed on every committed input** — 2,000 drops, 19
/// gestures, at most 64 walk nodes — and no render reports anything.
///
/// This is §11.8.1 rule 3 for a plate whose caps "cannot bind" in the strong
/// sense: they are not caps at all, so the test that stands in for a
/// reporting channel is one that shows the counts are *constants* over the
/// whole corpus rather than numbers that happen to sit below a limit. It is
/// also where the byte-tier half of the plate meets real material: three of
/// these fixtures carry no decodable code and are marbled from their sections.
///
/// The census is printed on every run, because "2,000 drops on every input" is
/// the sort of claim a reader should be able to re-read rather than trust.
///
/// Mutation: capping the ground throw at the *sections* rather than
/// apportioning the budget over them — `counts[region] = 1` for every region,
/// which is what a plate that treated 2,000 as a ceiling would do — fails at
/// the first fixture with *"elf/elf64-x86_64-dyn.elf: 25 ground drops over
/// 1751 bytes of section"*.
#[test]
fn every_fixture_marbles_a_full_sheet_and_reports_nothing() {
    let mut swept = 0_usize;
    let mut byte_tier = 0_usize;
    let mut spent_in_full = 0_usize;
    for relative in PLAN_FIXTURES {
        let Some(features) = analyze(relative) else {
            continue;
        };
        let census = marbling::describe(&features, Rules::SHIPPED).expect("a census");
        eprintln!(
            "marbling: {relative:<40} {:>5} drops ({:>4} ground / {:>3} regions) · {:>2} gestures \
             · {:>2} nodes ({:<8}) · {:<11} e{:<5} · comb {:.5} vs radius {:.5}",
            census.drops,
            census.ground_drops,
            census.regions,
            census.gestures,
            census.walk_nodes,
            census.tier.name(),
            census.dye_box,
            census.mean_entropy,
            census.comb_pitch,
            census.median_radius,
        );
        // The budget is fixed at 2,000 and is spent exactly — **as far as the
        // file can carry it**. A drop is a slice of the file, so a region of
        // `n` bytes holds at most `n` drops, and the committed corpus is
        // synthetic ELFs of a few kilobytes: `elf64-x86_64-dyn.elf` is 4,200
        // bytes with 1,751 of them inside a section, so 1,751 drops is one per
        // byte and the budget cannot be spent. Every real subject spends it
        // exactly (`/usr/bin/ls`, `kernel32.dll` and `/usr/bin/bat`: 2,000).
        let carried = section_bytes(&features);
        let expected = DROP_BUDGET.min(carried);
        assert_eq!(
            census.ground_drops, expected,
            "{relative}: {} ground drops over {carried} bytes of section",
            census.ground_drops
        );
        assert_eq!(census.drops, expected + FLOWERS * PETALS, "{relative}");
        spent_in_full += usize::from(expected == DROP_BUDGET);
        assert_eq!(census.gestures, GESTURES, "{relative}");
        assert!(census.walk_nodes <= MAX_WALK, "{relative}");
        assert!(census.counts_are_fixed(), "{relative}");
        // §7.12's fourth quality rule, on every committed subject.
        assert!(
            census.comb_pitch < census.median_radius,
            "{relative}: the comb ({:.5}) is coarser than the drops ({:.5})",
            census.comb_pitch,
            census.median_radius
        );
        for amplitude in &census.gel_git {
            assert!(
                (0.15..0.34).contains(amplitude),
                "{relative}: a rake pulls {amplitude} sheets"
            );
        }
        if census.tier != HandTier::Walk {
            byte_tier += 1;
        }
        swept += 1;
    }
    assert!(swept >= 12, "only {swept} fixtures analysed");
    assert!(
        byte_tier >= 2,
        "only {byte_tier} fixtures exercised §7.12's byte-tier rule"
    );
    assert!(
        spent_in_full >= 4,
        "only {spent_in_full} fixtures are large enough to spend the whole budget"
    );
    // Nothing is reported, on the plate's own densest committed subject and on
    // one with no code at all — the pair, since a channel that never reports
    // and one that always does are equally vacuous (§11.8.1 rule 3).
    for relative in [
        "elf/elf64-x86_64-pie-unstripped.elf",
        "elf/elf64-aarch64-dyn.elf",
    ] {
        let features = analyze(relative).expect("it analyses");
        let output = Marbling
            .render(&features, &RenderOpts::new(512, true))
            .expect("it renders");
        assert!(
            output.caps.is_empty(),
            "{relative} reported {:?}",
            output.caps.names()
        );
    }
    assert!(
        !CAP_SIZE_WITNESSES.iter().any(|(id, _)| *id == "marbling"),
        "this plate's report is a constant, so it declares no size witness"
    );
}

/// The three fixtures every `Tier::Code` plate declines are **full sheets**
/// here, marbled from their sections by §7.12's degradation rule.
///
/// > The byte-tier analogue walks the same shapes over the same file … The
/// > sheet is still nineteen gestures over 2,000 drops; what changes is which
/// > measurements aim them.
///
/// The prototype could not do this: with an empty call graph its score
/// returned the bare throw and the sheet was 2,000 round drops.
///
/// Mutation: restoring that early return leaves the aarch64 sheet with no
/// gestures at all and fails with *"elf/elf64-aarch64-dyn.elf: 0 gestures"*;
/// measured on the picture, the same mutation takes the median region
/// elongation from 3.31 to 1.53.
#[test]
fn a_file_with_no_decodable_code_is_still_a_marbled_sheet() {
    let mut swept = 0_usize;
    for relative in PLAN_FIXTURES {
        let Some(features) = analyze(relative) else {
            continue;
        };
        // Chosen by measurement rather than by name: the corpus's no-code
        // inputs are the ISAs with no Tier 2 support, and which fixtures those
        // are is `analysis`'s business, not this test's. (`pe64-x86_64-packed`
        // looks like one and is not: it decodes six functions.)
        if !features.code.functions.is_empty() {
            continue;
        }
        swept += 1;
        let census = marbling::describe(&features, Rules::SHIPPED).expect("a census");
        assert_eq!(
            census.gestures, GESTURES,
            "{relative}: {} gestures",
            census.gestures
        );
        assert_ne!(census.tier, HandTier::Walk, "{relative}");
        let bath = marbling::bath_of(&features, Rules::SHIPPED, Sheet::Marbled).expect("a bath");
        let veins = Veins::measure(&bath, GRID);
        eprintln!(
            "marbling: {relative:<40} {:<8} elongation {:.2}  dye edges {:.4}  bare {:.3}",
            census.tier.name(),
            veins.elongation,
            veins.dye_edges,
            veins.bare
        );
        assert!(
            veins.elongation > 2.0,
            "{relative}: the sheet is blobs, not veins ({:.2})",
            veins.elongation
        );
        assert!(
            veins.bare < 0.06,
            "{relative}: {:.3} of the sheet is bare",
            veins.bare
        );
    }
    assert!(
        swept >= 2,
        "only {swept} committed fixtures have no decodable code"
    );
}

/// **§11.11.5's blank-ground control.** A bath before the first drop is the
/// plate's ground, and the frozen rows are checked against it under the gate's
/// own rule (`M` down 25% relative, or `F` up 10 absolute points).
///
/// This plate trips **4 of 4** on both halves, which is unusual and is a
/// property of what its ground is: bare size plus the ±1.6% grain reads
/// `M` ≈ 1.9–2.1 and `F` = 100.00 on every fixture, against a drawn sheet's
/// 5.9–11.9 and 24–43. Nothing about the freeze here is satisfied by the
/// paper.
///
/// Mutation: pointing `Plate::ground` at `Plate::render` — a control that is
/// the thing it controls — fails with *"elf/elf64-x86_64-dyn.elf: the control
/// is the render it is a control for"*.
#[test]
fn the_freeze_is_not_satisfied_by_this_plates_own_ground() {
    const SIZE: u32 = 512;
    let frozen = frozen_rows();
    let mut distinguished = 0_usize;
    let mut swept = 0_usize;
    for relative in FAST_FIXTURES {
        let Some(features) = analyze(relative) else {
            continue;
        };
        let opts = RenderOpts::new(SIZE, true);
        let plate = Marbling
            .render(&features, &opts)
            .expect("the plate renders");
        let ground = Marbling
            .ground(&features, &opts)
            .expect("the ground renders");
        assert_ne!(
            plate.pixmap.data(),
            ground.pixmap.data(),
            "{relative}: the control is the render it is a control for"
        );
        let bare = flatness::measure_plate(&ground.pixmap, opts, FurnitureMode::None);
        let (_, frozen_m, frozen_f) = frozen
            .iter()
            .find(|(name, _, _)| name == relative)
            .unwrap_or_else(|| panic!("no frozen marbling row for {relative}"));
        let dropped = 100.0 * (bare.median_sigma - frozen_m) / frozen_m;
        let risen = bare.flat_percent - frozen_f;
        let trips = dropped < -25.0 || risen > 10.0;
        eprintln!(
            "marbling ground: {relative:<40} frozen {frozen_m:>7.3}/{frozen_f:>6.2}  ground \
             {:>7.3}/{:>6.2}  M {dropped:>+7.1}%  F {risen:>+6.2}  {}",
            bare.median_sigma,
            bare.flat_percent,
            if trips {
                "DISTINGUISHED"
            } else {
                "not distinguished"
            }
        );
        distinguished += usize::from(trips);
        swept += 1;
    }
    assert_eq!(swept, 4, "the fast set is four fixtures");
    assert_eq!(
        distinguished, 4,
        "§11.11.5: at least one frozen row must be distinguished from the plate's own \
         ground, and this plate distinguishes 4 of 4"
    );
}

/// **Which instrument has grip here, measured both ways — and the answer is
/// the opposite of every plate before this one.**
///
/// §11.11.5's table has five plates whose flatness pair catches nothing and
/// whose ink pair catches four of six. This plate is the mirror image, and the
/// reason is its central invariant: **every gesture is exactly area
/// preserving**, so no gesture can change how much pigment is on the sheet or
/// how far that pigment is from bare size. `ink%` and `depth` are a coverage
/// count and a mean contrast *against the plate's own ground*, so both are
/// invariants of the entire nineteen-gesture working order. The flatness pair,
/// which measures block-level variance, is what sees a comb.
///
/// Measured on the sparse fixture at 512², against the committed freeze
/// (`M` 7.676, `F` 35.71, `ink%` 99.4090, `depth` 175.723) and the ±1% band
/// ([`flatness::INK_BAND`]):
///
/// | regression | `M` | `F` | `ink%` | `depth` | flatness gate | ink pair |
/// |---|---|---|---|---|---|---|
/// | no gestures at all | **−80.4%** | **+24.16** | −0.22% | +0.38% | **fails** | passes |
/// | the gel-git at 0.05 sheets | **−60.1%** | **+17.38** | −0.23% | +0.34% | **fails** | passes |
/// | the territory map | +0.2% | +0.78 | **−3.98%** | **−8.44%** | passes | **fails** |
/// | throwing in file order | **−31.7%** | +6.20 | +0.24% | **+6.88%** | **fails** | **fails** |
/// | the comb at twice the pitch | +3.1% | −1.46 | +0.02% | −0.02% | passes | passes |
///
/// **The flatness gate catches three of five and the ink pair two, and the
/// two they each miss are the two the other catches.** The pattern is not
/// luck: the two the ink pair misses are *gestures*, which are exactly area
/// preserving, so they cannot change how much pigment is on the sheet or how
/// far it is from bare size — `ink%` moves by 0.2% and `depth` by 0.4% when
/// **every gesture is removed**. The two it catches are *throws*, which change
/// what pigment is on the sheet and where. The flatness gate is the mirror: it
/// reads block variance, which is what a comb makes and what a re-ordered
/// throw disturbs, and it is blind to the territory map because moving pigment
/// around at the scale of the whole sheet leaves the 4-pixel blocks as varied
/// as they were.
///
/// The one neither catches is the coarse comb, and §11.3's prescription for
/// that is a property test on the geometry rather than a third statistic on
/// the picture: it is `the_comb_is_finer_than_the_drops_on_every_subject`
/// beside the plate, and the same arithmetic runs over every committed fixture
/// in [`every_fixture_marbles_a_full_sheet_and_reports_nothing`] above.
///
/// The numbers print on every run and each verdict is pinned individually, so
/// a regression that stops being caught fails by name rather than by count.
#[test]
fn the_flatness_gate_is_this_plates_instrument_and_the_ink_pair_is_not() {
    const SIZE: u32 = 512;
    const FIXTURE: &str = "elf/elf64-x86_64-sparse.elf";

    let opts = RenderOpts::new(SIZE, true);
    let features = analyze(FIXTURE).expect("the sparse fixture analyses");
    let ground = marbling::render_ground(&features, &opts).expect("the ground renders");
    let (frozen_ink, frozen_depth) = frozen_ink_pair(FIXTURE);
    let (frozen_m, frozen_f) = {
        let rows = frozen_rows();
        let row = rows
            .iter()
            .find(|(name, _, _)| name == FIXTURE)
            .expect("a frozen row");
        (row.1, row.2)
    };

    let measure = |rules: Rules| -> (f64, f64, f64, f64) {
        let rendered = marbling::render_tuned(&features, &opts, rules).expect("it renders");
        let ink = flatness::measure_ink_plate(
            &rendered.pixmap,
            &ground.pixmap,
            opts,
            FurnitureMode::None,
        );
        let flat = flatness::measure_plate(&rendered.pixmap, opts, FurnitureMode::None);
        (
            ink.coverage,
            ink.depth,
            flat.median_sigma,
            flat.flat_percent,
        )
    };

    // The shipped render reproduces the freeze exactly: the four frozen
    // numbers are deterministic functions of two renders (§11.11.5).
    let (ink, depth, median, flat) = measure(Rules::SHIPPED);
    // The table commits four decimals of coverage and three of depth, so the
    // agreement is asserted at the precision the file carries — which is also
    // the precision §11.11.5's ±1% band is read at.
    assert!(
        (ink - frozen_ink).abs() < 5e-5 && (depth - frozen_depth).abs() < 5e-4,
        "the shipped ink pair is {ink:.4}/{depth:.3} against the frozen \
         {frozen_ink:.4}/{frozen_depth:.3}"
    );
    assert!(
        (median - frozen_m).abs() < 5e-4 && (flat - frozen_f).abs() < 5e-3,
        "the shipped flatness pair is {median:.3}/{flat:.2} against the frozen \
         {frozen_m:.3}/{frozen_f:.2}"
    );

    let mut ink_caught = 0_usize;
    let mut gate_caught = 0_usize;
    for (name, rules, ink_should, gate_should) in regressions() {
        let (ink, depth, median, flat) = measure(rules);
        let ink_moved = 100.0 * (ink - frozen_ink) / frozen_ink;
        let depth_moved = 100.0 * (depth - frozen_depth) / frozen_depth;
        let median_moved = 100.0 * (median - frozen_m) / frozen_m;
        let flat_moved = flat - frozen_f;
        let band = 100.0 * flatness::INK_BAND;
        let ink_fails = ink_moved.abs() > band || depth_moved.abs() > band;
        let gate_fails = median_moved < -25.0 || flat_moved > 10.0;
        eprintln!(
            "marbling grip: {name:<28} M {median_moved:>+7.1}%  F {flat_moved:>+6.2}  \
             ink% {ink_moved:>+7.2}%  depth {depth_moved:>+7.2}%  gate {}  ink pair {}",
            if gate_fails { "FAILS" } else { "passes" },
            if ink_fails { "FAILS" } else { "passes" },
        );
        assert_eq!(
            ink_fails,
            ink_should,
            "{name}: the ink pair {} it (ink% {ink_moved:+.2}%, depth {depth_moved:+.2}%)",
            if ink_fails { "caught" } else { "missed" }
        );
        assert_eq!(
            gate_fails,
            gate_should,
            "{name}: the flatness gate {} it (M {median_moved:+.1}%, F {flat_moved:+.2})",
            if gate_fails { "caught" } else { "missed" }
        );
        ink_caught += usize::from(ink_fails);
        gate_caught += usize::from(gate_fails);
    }
    eprintln!(
        "marbling grip: the flatness gate caught {gate_caught} of 5, the ink pair {ink_caught} of 5"
    );
    assert_eq!(
        gate_caught, 3,
        "the flatness gate caught {gate_caught} of 5"
    );
    assert_eq!(ink_caught, 2, "the ink pair caught {ink_caught} of 5");
}

/// §7.12's named failures as renderable [`Rules`], with each instrument's
/// verdict: `(name, rules, the ink pair catches it, the flatness gate does)`.
fn regressions() -> Vec<(&'static str, Rules, bool, bool)> {
    vec![
        ("no gestures at all", Rules::NO_GESTURES, false, true),
        ("gel-git at 0.05 sheets", Rules::WEAK_RAKE, false, true),
        ("the territory map", Rules::TERRITORIES, true, false),
        ("throwing in file order", Rules::FILE_ORDER, true, true),
        (
            "the comb at twice the pitch",
            Rules::COARSE_COMB,
            false,
            false,
        ),
    ]
}

/// **The geometry test §11.3 prescribes for a plate whose ink is a field**
/// (§11.11.5's last paragraph), on the subject §7.2.3 is about.
///
/// > A plate whose ink is a field owes a geometry test, not a third statistic
/// > on the picture.
///
/// §7.12's sparse-subject line is "unaffected — the drop budget and gesture
/// count are constants, so a 195 KB utility gets a full sheet", and this is
/// that sentence as a measurement: the sparse fixture gets the whole budget,
/// every dye in its box, veins rather than lozenges, and no bare bath.
///
/// Mutation: making the drop count proportional to the *function* count — the
/// shape a sparse-subject bug takes on the eleven plates that have one — gives
/// the sparse fixture 216 drops, and this fails with *"the sparse fixture
/// threw 216 drops"*; at 216 drops the sheet also reads 0.219 bare, which is
/// the second assertion.
#[test]
fn the_sparse_fixture_is_a_full_sheet() {
    let features = analyze("elf/elf64-x86_64-sparse.elf").expect("it analyses");
    let census = marbling::describe(&features, Rules::SHIPPED).expect("a census");
    assert_eq!(
        census.ground_drops, DROP_BUDGET,
        "the sparse fixture threw {} drops",
        census.ground_drops
    );
    let bath = marbling::bath_of(&features, Rules::SHIPPED, Sheet::Marbled).expect("a bath");
    let veins = Veins::measure(&bath, GRID);
    eprintln!(
        "marbling sparse: {} drops, {} visible, elongation {:.2}, bare {:.4}, dyes {:?}",
        census.drops,
        veins.visible,
        veins.elongation,
        veins.bare,
        veins
            .dye_share
            .iter()
            .map(|share| format!("{share:.3}"))
            .collect::<Vec<_>>()
    );
    assert!(
        veins.bare < 0.05,
        "{:.4} of the sparse sheet is bare size",
        veins.bare
    );
    assert!(
        veins.elongation > 2.0,
        "the sparse sheet reads {:.2}: lozenges, not veins",
        veins.elongation
    );
    // 535 of 2,036 at this grid, and the shortfall is the technique rather
    // than the subject: 2.2 sheets of pigment are thrown in a shuffled order,
    // so two thirds of the drops are buried under later ones or pushed past
    // the overscan — which is exactly what §7.12's second quality rule is
    // about, and why the throw order is shuffled rather than sorted.
    assert!(
        veins.visible > 300,
        "only {} of {} drops are visible",
        veins.visible,
        census.drops
    );
    // Every byte class the *file* has reaches the sheet — a sparse subject is
    // not a monochrome one. Not every *dye*: this fixture's class map has no
    // header or padding runs at all, so the ink dye has nothing to carry and
    // reads 0.000, which is the file being honest rather than the plate
    // dropping a colour.
    let bytes = exeviz_render::plates::marbling::score::class_bytes(&features);
    let total: u64 = bytes.iter().sum::<u64>().max(1);
    for class in exeviz_core::features::ByteClass::ALL {
        if bytes[class.index()] * 50 < total {
            continue;
        }
        assert!(
            veins.share_of(class) > 0.0,
            "{} is 2% of the bytes and none of the sheet",
            class.name()
        );
    }
}

/// How many bytes of this subject sit inside a section — the ceiling on the
/// ground throw, since a drop is a slice of the file and a slice is at least
/// one byte.
fn section_bytes(features: &exeviz_core::features::Features) -> usize {
    let file_size = features.input.file_size.max(1);
    let total: u64 = features
        .container
        .sections
        .iter()
        .filter(|section| section.file_size > 0 && section.file_off < file_size)
        .map(|section| section.file_size.min(file_size - section.file_off))
        .sum();
    usize::try_from(if total == 0 { file_size } else { total }).unwrap_or(usize::MAX)
}

/// The frozen `(M, F)` pairs this plate committed, read from the same table
/// the gate reads.
fn frozen_rows() -> Vec<(String, f64, f64)> {
    let rows: Vec<(String, f64, f64)> = table()
        .lines()
        .filter(|line| line.starts_with("marbling "))
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            Some((
                (*fields.get(1)?).to_owned(),
                fields.get(2)?.parse().ok()?,
                fields.get(3)?.parse().ok()?,
            ))
        })
        .collect();
    assert_eq!(rows.len(), 4, "this plate freezes four rows");
    rows
}

/// This plate's frozen ink pair for one fixture, read out of the shared table
/// (§11.11.5's columns 5 and 6).
fn frozen_ink_pair(fixture: &str) -> (f64, f64) {
    let text = table();
    let row = text
        .lines()
        .filter(|line| line.starts_with("marbling "))
        .map(|line| line.split_whitespace().collect::<Vec<&str>>())
        .find(|fields| fields.get(1) == Some(&fixture))
        .unwrap_or_else(|| panic!("no frozen marbling row for {fixture}"));
    let parse = |index: usize| -> f64 {
        row.get(index)
            .and_then(|field| field.parse().ok())
            .unwrap_or_else(|| panic!("frozen marbling row is malformed: {row:?}"))
    };
    (parse(4), parse(5))
}

fn table() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/flatness.txt");
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()))
}
