//! The loom plate over the committed corpus (design §7.9, §12.3, §11.11.5;
//! PR 19).
//!
//! # Why this file exists
//!
//! Five things this plate owes cannot be checked beside the plate, because
//! `exeviz-render`'s own tests resolve `exeviz-core` with `types-only` — the
//! B1 boundary working as intended (§2.3) — and all five need a real analysis:
//!
//! 1. **§12.3's size obligation is complete.** The plate's own tests show that
//!    its cap report is a function of `Features` alone on the subjects they
//!    build; this shows it on every fixture the golden plan renders, which is
//!    the population `CAP_SIZE_WITNESSES` has to be complete over. Loom
//!    declares no entry, and this is what makes that a measurement rather than
//!    an omission.
//! 2. **The caps' headroom over real material** (§11.8.1 rule 3): neither data
//!    cap binds on anything committed, and the day one does is a red build —
//!    which matters here because both *can* bind, and one of them does on a
//!    dogfood subject (`/usr/bin/bat`, 583,485 instructions, reports
//!    `loom_picks` at exactly 510).
//! 3. **The geometry property test §11.3 prescribes for a plate whose ink is a
//!    field.** §11.11.5's last row is the limit this plate lives near:
//!    "cartography inks 90.2–91.1% of its content rectangle with terrain, so
//!    removing **every** road and town moves `ink%` by 0.12 points … A plate
//!    whose ink is a field owes a geometry test, not a third statistic on the
//!    picture." Loom inks 95.2–97.6%, so it owes one, and
//!    [`the_sparse_fixture_is_a_whole_cloth`] is it.
//! 4. **§11.11.5's blank-ground control**, which compares this plate's frozen
//!    rows against its own ground — and needs the committed freeze, the real
//!    fixtures and the shared metric all at once.
//! 5. **The evidence that the ink pair has grip**, which is measured by
//!    rendering regressions, and a regression here is §7.9's own named
//!    failure.
//!
//! Plus §7.1's tier gate on this `Tier::Code` plate: `--plate loom` on an
//! input with no decodable code is an input error (exit 3).
//!
//! None of these renders more than the fast set does: the ground control
//! rasterises four 512² pairs, the grip table six more, and the size sweep
//! uses `describe`, which builds the draft and stops before the shader.

mod support;

use exeviz_core::analysis;
use exeviz_render::flatness;
use exeviz_render::plate::{FurnitureMode, Plate, RenderOpts};
use exeviz_render::plates::loom::draft::{Cloth, PickKind, Rules, MAX_ENDS, MAX_PICKS, MIN_ENDS};
use exeviz_render::plates::loom::{self, Loom};

use support::{assert_exit, fixture, fixtures_dir, CAP_SIZE_WITNESSES, FAST_FIXTURES};

/// **Every fixture the golden plan renders this plate at** — the fast four,
/// §11.3's six full-set fixtures, and the packed PE the sweep reaches.
const PLAN_FIXTURES: [&str; 11] = [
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
];

/// Analyse one fixture, or `None` for an input §9.1 refuses to identify.
fn analyze(relative: &str) -> Option<exeviz_core::features::Features> {
    let path = fixtures_dir().join(relative);
    let data = std::fs::read(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
    analysis::analyze(&data, relative).ok()
}

/// **The completeness half of §12.3's size obligation**, and the reason loom
/// declares no `CAP_SIZE_WITNESSES` entry.
///
/// > a plate whose report can differ between two canvas sizes must have
/// > provenance goldens at every size where the answer differs … what it
/// > cannot do is notice that the row proving the *other* answer was never
/// > committed
///
/// Every fixture the plan renders is described at 512² and 2048² — which
/// builds the whole draft and skips only the shading — and a fixture whose two
/// answers differ must be declared. None does: the sett comes from the class
/// map's grist and the pick target from the instruction count, and neither
/// reads `RenderOpts`.
///
/// Mutation: making either cap read the canvas — `ends_capped || opts.size >
/// 512` — fails here by name, *"elf/elf64-x86_64-dyn.elf reports [] at 512²
/// and [\"loom_ends\"] at 2048²"*.
#[test]
fn no_fixture_reports_a_cap_that_varies_with_the_canvas_size() {
    let mut checked = 0;
    for relative in PLAN_FIXTURES {
        let Some(features) = analyze(relative) else {
            continue;
        };
        let small = loom::describe(&features, &RenderOpts::new(512, true), Rules::SHIPPED)
            .expect("a census");
        let large = loom::describe(&features, &RenderOpts::new(2048, true), Rules::SHIPPED)
            .expect("a census");
        assert_eq!(
            small.caps().names(),
            large.caps().names(),
            "{relative} reports {:?} at 512² and {:?} at 2048²",
            small.caps().names(),
            large.caps().names()
        );
        assert_eq!(small.ends, large.ends, "{relative}: the sett moved");
        assert_eq!(small.picks, large.picks, "{relative}: the pick count moved");
        checked += 1;
    }
    assert_eq!(checked, PLAN_FIXTURES.len(), "every plan fixture analyses");
    assert!(
        !CAP_SIZE_WITNESSES.iter().any(|(id, _)| *id == "loom"),
        "loom declares no size witness because its caps do not read the canvas"
    );
}

/// **§11.8.1 rule 3's headroom half**, over real material: neither §12.3 cap
/// binds on anything committed, and the day one does is a red build.
///
/// The two caps are 330 ends and 510 picks. Measured over the eleven plan
/// fixtures: the sett reaches **93.3%** of its ceiling (308 of 330 on the
/// sparse fixture) and the weft **85.5%** (436 of 510). The sett is a clamp on
/// a log-scaled continuous quantity and sits close to its ceiling on every
/// real input — that is what a log scale over a 210–330 range does, not
/// headroom running out — so the assertion is that neither *binds*, with the
/// fractions reported.
///
/// **Both caps can bind**, which is what makes the pair in the plate's own
/// `the_pick_ceiling_is_a_cap_that_reports_when_it_binds_and_not_when_it_does_not`
/// worth having: `/usr/bin/bat` (4,265 functions, 583,485 instructions) weaves
/// exactly 510 picks and reports `loom_picks`, and a class map whose runs
/// average under 8 bytes reaches 330 ends. Neither is in the corpus, which is
/// why no provenance row carries the key.
///
/// Mutation: `MAX_PICKS` lowered to 400 fails with *"elf/elf64-x86_64-sparse.elf
/// bound loom_picks"*; `MIN_HALF_PICKS` raised to 130 does the same on every
/// fixture at once.
#[test]
fn every_fixture_weaves_a_cloth_and_leaves_both_caps_clear() {
    let mut worst_ends = 0.0_f64;
    let mut worst_picks = 0.0_f64;
    let mut checked = 0;
    for relative in PLAN_FIXTURES {
        let Some(features) = analyze(relative) else {
            continue;
        };
        let census = loom::describe(&features, &RenderOpts::new(512, true), Rules::SHIPPED)
            .expect("a census");
        assert!(
            census.ends >= MIN_ENDS && census.ends <= MAX_ENDS,
            "{relative}: {} ends",
            census.ends
        );
        assert!(
            census.picks <= MAX_PICKS,
            "{relative}: {} picks",
            census.picks
        );
        assert!(
            !census.ends_capped,
            "{relative} bound loom_ends at {} ends",
            census.ends
        );
        assert!(
            !census.picks_capped,
            "{relative} bound loom_picks at {} picks",
            census.picks
        );
        assert!(
            census.caps().is_empty(),
            "{relative} reported {:?}",
            census.caps().names()
        );
        #[allow(clippy::cast_precision_loss)]
        {
            worst_ends = worst_ends.max(census.ends as f64 / MAX_ENDS as f64);
            worst_picks = worst_picks.max(census.picks as f64 / MAX_PICKS as f64);
        }
        checked += 1;
    }
    assert_eq!(checked, PLAN_FIXTURES.len());
    eprintln!(
        "cap headroom over {checked} fixtures: ends {:.1}% of 330, picks {:.1}% of 510",
        100.0 * worst_ends,
        100.0 * worst_picks
    );
    assert!(worst_picks < 0.95, "picks at {:.1}%", 100.0 * worst_picks);
}

/// **The geometry property test §11.3 prescribes for a plate whose ink is a
/// field** (§11.11.5's last paragraph), and the answer to §7.9's sparse rule:
/// "sett and pick counts are set by the cloth, not by the function count".
///
/// The sparse fixture is the one in §7.2.3's regime. What this asserts is that
/// it is a **whole cloth** and not a thin one: a full sett, a full weft, every
/// pattern pick bound by a tabby, a threading that uses most of its shafts, a
/// treadling that presses more than one treadle, and a figure that covers a
/// real fraction of the field. Those are properties of the draft, not of the
/// picture, so no amount of shading drawn on top can satisfy them — which is
/// the whole point of §11.3's "a property test on the geometry rather than on
/// the picture".
///
/// Mutation: `MIN_HALF_PICKS` at 0 — the prototype's behaviour, and what
/// §7.9's sparse rule forbids — fails with *"pe/pe64-x86_64.exe wove 20
/// pattern picks"*, because a four-function binary then earns four picks per
/// half. `Rules::MERGED_RUNS` fails the distinct-block assertion with *"…wove
/// its warp in 1 blocks"*, and `Rules::ARGMAX_TREADLING` fails the treadle
/// assertion on the sparse fixture.
#[test]
fn the_sparse_fixture_is_a_whole_cloth() {
    for relative in [
        "elf/elf64-x86_64-sparse.elf",
        "pe/pe64-x86_64.exe",
        "elf/elf64-x86_64-static-stripped.elf",
    ] {
        let features = analyze(relative).expect("the fixture analyses");
        let opts = RenderOpts::new(512, true);
        let draft =
            loom::draft_of(&features, &opts, Rules::SHIPPED, Cloth::Figured).expect("a draft");

        assert!(
            draft.warp.len() >= MIN_ENDS,
            "{relative} wove {} ends",
            draft.warp.len()
        );
        assert!(
            draft.pattern_picks() >= 100,
            "{relative} wove {} pattern picks",
            draft.pattern_picks()
        );
        let tabby = draft.weft.len() - draft.pattern_picks();
        assert!(
            tabby > draft.pattern_picks(),
            "{relative}: overshot binds every pattern pick — {tabby} tabby, {} pattern",
            draft.pattern_picks()
        );

        let threading = draft.threading();
        let blocks = distinct(&draft.zone_blocks);
        assert!(blocks >= 4, "{relative} wove its warp in {blocks} blocks",);
        assert!(
            distinct(&threading) >= usize::from(draft.tieup.shafts) - 1,
            "{relative} left {} of {} shafts unused",
            usize::from(draft.tieup.shafts) - distinct(&threading),
            draft.tieup.shafts
        );
        let treadles = distinct(&draft.group_treadles);
        assert!(treadles >= 2, "{relative} pressed {treadles} treadle",);

        // The figure covers a real fraction of the field: neither a blank
        // cloth (no pattern showing) nor a solid one (no ground showing).
        let minority = minority_fraction(&draft);
        assert!(
            minority > 0.20,
            "{relative}: the figure covers {:.1}% of the field",
            100.0 * minority
        );
    }
}

/// §7.1's tier gate on this `Tier::Code` plate: an input whose executable
/// sections did not decode is an input error (exit 3), not an empty cloth.
#[test]
fn a_code_tier_plate_declines_an_input_with_no_code() {
    let out = assert_exit(
        &[
            "render",
            fixture("elf/elf64be-ppc64-exec.elf")
                .to_str()
                .expect("utf-8"),
            "--plate",
            "loom",
            "--size",
            "512",
            "--out",
            "/dev/null",
        ],
        3,
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("loom"),
        "the message must name the plate: {stderr}"
    );
}

/// **§11.11's blank-ground control** (§11.11.5), for this plate.
///
/// The flatness freeze is a per-plate regression value, and on its own it
/// cannot say whether the value describes the *drawing* or the ground it sits
/// on. This is §11.8.1 rule 6 applied to the gate rather than to the plate: *a
/// statistic that is satisfied by the ground is not measuring the ink.*
///
/// **Measured, and it is 3 of 4** — the best score of the three plates whose
/// ground carries a texture (specimen 1 of 4, murmuration 1 of 4), and the
/// reason is that this ground is *dressed at the plate's own gauge* rather
/// than at the subject's: §7.2.3 names "sett and pick pitch" as this plate's
/// subject-gauged families, so a ground that kept them would be keeping
/// something the binary decided. The frozen rows and the ground at 512²:
///
/// | fixture | frozen `M` / `F` | ground `M` / `F` | verdict |
/// |---|---|---|---|
/// | `elf64-x86_64-dyn` | 33.313 / 0.00 | 27.800 / 0.00 | `M` −16.5% — no |
/// | `elf64-x86_64-codegen` | 39.474 / 0.00 | 27.823 / 0.00 | **`M` −29.5%** — yes |
/// | `elf64-x86_64-sparse` | 21.171 / 0.01 | 13.561 / 0.01 | **`M` −35.9%** — yes |
/// | `pe64-x86_64` | 31.850 / 0.00 | 13.749 / 0.03 | **`M` −56.8%** — yes |
///
/// **`F` is dead on this plate and `M` is what carries it**, which is the
/// mirror image of specimen and murmuration. Every 4-pixel block of woven
/// cloth has a thread edge in it, so `F` is 0.00–0.03 on the drawn cloth *and*
/// on the ground and cannot rise; what distinguishes the two is the dye
/// contrast and the float relief the figure adds, which is exactly the layer
/// the freeze should be watching. The row that is not distinguished is the
/// one whose lot (kasuri indigo, a pale cotton ground) makes the ground's own
/// σ nearly as large as the figure's.
///
/// **The gauge choice is §7.2.3's and not the verdict's, and the measurement
/// says so.** Keeping the *subject's* sett and pick pitch in the ground — this
/// ground's first version, and the reading a reviewer would reasonably suspect
/// of being chosen to pass — gives −17.5%, −31.0%, −40.3% and −59.7%: the same
/// **3 of 4**, marginally stronger. So the two readings are not distinguished
/// by this control, and what settles it is §7.2.3's own table, which names
/// sett and pick pitch as this plate's subject-gauged families. Recorded here
/// because the opposite would have been the interesting finding and it is not
/// what happened.
///
/// Mutation: pointing the control at `Loom::render` instead of
/// `render_ground` — a control that is the thing it controls — fails with
/// *"elf/elf64-x86_64-dyn.elf: the control is the render it is a control
/// for"*. Re-freezing this plate on its own ground's numbers fails the count
/// with *"§11.11.5: at least one frozen row must be distinguished … and this
/// plate distinguishes 3 of 4"*, which is the second assertion
/// `every_plate_is_distinguished_from_its_own_ground` makes for every plate.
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
        let plate = Loom.render(&features, &opts).expect("the plate renders");
        let ground = Loom.ground(&features, &opts).expect("the ground renders");
        assert_ne!(
            plate.pixmap.data(),
            ground.pixmap.data(),
            "{relative}: the control is the render it is a control for"
        );
        let bare = flatness::measure_plate(&ground.pixmap, opts, FurnitureMode::None);
        let (_, frozen_m, frozen_f) = frozen
            .iter()
            .find(|(name, _, _)| name == relative)
            .unwrap_or_else(|| panic!("no frozen loom row for {relative}"));
        let dropped = 100.0 * (bare.median_sigma - frozen_m) / frozen_m;
        let risen = bare.flat_percent - frozen_f;
        let trips = dropped < -25.0 || risen > 10.0;
        eprintln!(
            "loom ground: {relative:<40} frozen {frozen_m:>7.3}/{frozen_f:>6.2}  ground \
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
        distinguished, 3,
        "§11.11.5: at least one frozen row must be distinguished from the plate's own \
         ground, and this plate distinguishes 3 of 4"
    );
}

/// **§7.9's four named failures, put through both instruments** — the evidence
/// that this plate's ink pair has grip, which is the half §11.11.5 leaves per
/// plate because "grip is measured by rendering regressions and a regression
/// is a plate-specific object".
///
/// Every regression here is one rule of the draft reverted and nothing else
/// ([`Rules`]), so the comparison is compensated by construction (§11.8.1 rule
/// 6): the two renders differ by the named mechanism, and everything the two
/// images share — the yarn shading, the fibre noise, the vignette, the drape,
/// the dye lot, the sett — cancels in the difference against the same ground.
///
/// Measured on the sparse fixture at 512², against the committed freeze
/// (95.2068% / 30.893) and the ±1% band ([`flatness::INK_BAND`]):
///
/// | regression | `ink%` | `depth` | the ink pair | the flatness pair |
/// |---|---|---|---|---|
/// | shipped (the freeze) | 95.2068 | 30.893 | — | — |
/// | rise 1 of 8 (§7.9's even tweed) | 95.4698 (+0.3%) | 33.569 (**+8.7%**) | **fails** | passes (`M` +5.2%) |
/// | advance 3 (no diagonal) | 95.6767 (+0.5%) | 34.085 (**+10.3%**) | **fails** | passes (+10.8%) |
/// | jumping blocks (tartan) | 95.1479 (−0.1%) | 30.549 (**−1.1%**) | **fails** | passes (+0.2%) |
/// | merged runs (one block) | 94.3280 (−0.9%) | 26.077 (**−15.6%**) | **fails** | passes (−11.0%) |
/// | argmax treadling (`1,2,1,2`) | 95.5405 (+0.4%) | 32.858 (**+6.4%**) | **fails** | passes (+5.9%) |
/// | thresholded entropy (one band) | 94.4930 (−0.7%) | 26.414 (**−14.5%**) | **fails** | passes (−9.3%) |
///
/// **Six of six, against the flatness gate's zero.** `depth` is the half that
/// carries every one of them and `ink%` carries none — it moves by under 1% on
/// all six, because a woven field is 95% inked whatever the draft says, which
/// is §11.11.5's cartography limit showing up in the *coverage* half of the
/// instrument and not in the contrast half. The narrowest catch is the tartan
/// at `depth` −1.1%, one tenth of a point outside the ±1% band; the widest is
/// the collapsed warp at −15.6%.
///
/// The numbers are printed by the test on every run and the verdicts are
/// pinned individually, so a regression that stops being caught fails by name
/// rather than by count.
///
/// **This plate is half in cartography's class, measured rather than assumed.**
/// §11.11.5's limit is a full-bleed field whose linework is under a percent of
/// the contrast budget: with every road and town removed cartography moves
/// `ink%` by 0.12 and `depth` by 0.71 and passes both instruments. Loom inks
/// 95.2–97.6% of its sheet, so its **coverage** half is in that class exactly —
/// none of the six regressions moves `ink%` by 1% — but its figure is not
/// linework drawn *on* the field, it *is* the field, so a change to the draft
/// changes the contrast everywhere at once and `depth` sees all six. Which is
/// §11.11.5's own finding restated with a sixth plate's numbers: "`depth` is
/// the half that travels best … because it is a contrast measurement against a
/// control image rather than a count."
///
/// The geometry test §11.3 prescribes for the field class is shipped anyway
/// ([`the_sparse_fixture_is_a_whole_cloth`]), because the coverage half really
/// is blind and the two failures it would miss — a cloth that stopped being
/// woven at all, and a sparse subject weaving a thin one — are geometry.
#[test]
fn the_ink_pair_catches_every_one_of_the_drafts_named_failures() {
    const SIZE: u32 = 512;
    const FIXTURE: &str = "elf/elf64-x86_64-sparse.elf";

    let opts = RenderOpts::new(SIZE, true);
    let features = analyze(FIXTURE).expect("the sparse fixture analyses");
    let ground = loom::render_ground(&features, &opts).expect("the ground renders");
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
        let rendered = loom::render_tuned(&features, &opts, rules).expect("it renders");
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

    let (base_ink, base_depth, base_m, base_f) = measure(Rules::SHIPPED);
    eprintln!(
        "ink grip: {:<26} ink {base_ink:>8.4}% depth {base_depth:>7.3}  M {base_m:>7.3} F \
         {base_f:>5.2}  (frozen {frozen_ink:.4}% / {frozen_depth:.3} / {frozen_m:.3} / \
         {frozen_f:.2})",
        "shipped"
    );

    let mut caught = 0;
    let mut gate_caught = 0;
    for (name, rules, expected) in regressions() {
        let (ink, depth, median, flat) = measure(rules);
        let moved = (ink - frozen_ink).abs() > flatness::INK_BAND * frozen_ink
            || (depth - frozen_depth).abs() > flatness::INK_BAND * frozen_depth;
        let gate = (median - frozen_m) / frozen_m < -0.25 || flat - frozen_f > 10.0;
        eprintln!(
            "ink grip: {name:<26} ink {ink:>8.4}% ({:+6.1}%)  depth {depth:>7.3} ({:+6.1}%)  \
             M {median:>7.3} ({:+6.1}%)  F {flat:>5.2}  ink pair {}  gate {}",
            100.0 * (ink - frozen_ink) / frozen_ink,
            100.0 * (depth - frozen_depth) / frozen_depth,
            100.0 * (median - frozen_m) / frozen_m,
            if moved { "CAUGHT" } else { "missed" },
            if gate { "CAUGHT" } else { "missed" }
        );
        assert_eq!(
            moved, expected,
            "{name}: the freeze's grip on this regression changed, which is the thing this \
             table is for"
        );
        caught += usize::from(moved);
        gate_caught += usize::from(gate);
    }
    eprintln!("ink grip: the ink pair caught {caught} of 6, the flatness gate {gate_caught} of 6");
    assert_eq!(caught, 6, "the ink pair caught {caught} of 6");
}

/// §7.9's four named failures plus the two rules that are load-bearing beyond
/// their row, as [`Rules`] this plate can actually render, with the ink pair's
/// verdict on each.
fn regressions() -> Vec<(&'static str, Rules, bool)> {
    use exeviz_render::plates::loom::draft::RiseRule;
    vec![
        (
            "rise 1 of 8",
            Rules {
                rise: RiseRule::Fixed(1),
                ..Rules::SHIPPED
            },
            true,
        ),
        (
            "advance 3 (no diagonal)",
            Rules::SHARED_FACTOR_ADVANCE,
            true,
        ),
        ("jumping blocks (tartan)", Rules::JUMPING_BLOCKS, true),
        ("merged runs (one block)", Rules::MERGED_RUNS, true),
        ("argmax treadling", Rules::ARGMAX_TREADLING, true),
        ("thresholded entropy", Rules::THRESHOLD_ENTROPY, true),
    ]
}

/// The frozen `(M, F)` pairs this plate committed, read from the same table
/// the gate reads.
fn frozen_rows() -> Vec<(String, f64, f64)> {
    let rows: Vec<(String, f64, f64)> = table()
        .lines()
        .filter(|line| line.starts_with("loom "))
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
        .filter(|line| line.starts_with("loom "))
        .map(|line| line.split_whitespace().collect::<Vec<&str>>())
        .find(|fields| fields.get(1) == Some(&fixture))
        .unwrap_or_else(|| panic!("no frozen loom row for {fixture}"));
    let parse = |index: usize| -> f64 {
        row.get(index)
            .and_then(|field| field.parse().ok())
            .unwrap_or_else(|| panic!("frozen loom row is malformed: {row:?}"))
    };
    (parse(4), parse(5))
}

fn table() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/flatness.txt");
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()))
}

fn distinct(values: &[u8]) -> usize {
    let mut seen: Vec<u8> = Vec::new();
    for &value in values {
        if !seen.contains(&value) {
            seen.push(value);
        }
    }
    seen.len()
}

/// The area fraction of the *less common* binding state over pattern picks and
/// non-selvedge ends — the figure, measured on the draft.
fn minority_fraction(draft: &exeviz_render::plates::loom::draft::Draft) -> f64 {
    let ends: Vec<usize> = (0..draft.warp.len())
        .filter(|&i| !draft.warp[i].selvedge)
        .collect();
    let picks: Vec<usize> = (0..draft.weft.len())
        .filter(|&j| matches!(draft.weft[j].kind, PickKind::Pattern(_)))
        .collect();
    if ends.is_empty() || picks.is_empty() {
        return 0.0;
    }
    let mut over = 0_u64;
    for &j in &picks {
        for &i in &ends {
            over += u64::from(draft.over(i, j));
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let fraction = over as f64 / (ends.len() * picks.len()) as f64;
    fraction.min(1.0 - fraction)
}
