//! The cartography plate over the committed corpus (design §7.10, §7.1,
//! PR 16).
//!
//! # Why this file exists
//!
//! Four things this plate owes cannot be checked beside the plate, because
//! `exeviz-render`'s own tests resolve `exeviz-core` with `types-only` — the
//! B1 boundary working as intended (§2.3) — and all four need a real analysis:
//!
//! 1. **§12.3's size obligation is complete.** A plate whose cap report varies
//!    with the canvas owes provenance goldens at every size where the answer
//!    differs, and the table "cannot notice that the row proving the *other*
//!    answer was never committed". This plate claims it is *not* in that case;
//!    the claim is checked here over the whole golden plan rather than
//!    asserted in a comment.
//! 2. **The country over real material**, including §7.2.3's sparse fixture
//!    and the corpus's smallest containers, where the question is whether a
//!    32 KiB input still produces a coastline rather than a puddle.
//! 3. **§7.1's tier gate from the other side.** This is a `Tier::Bytes` plate,
//!    so — unlike the orrery — a code-less input must *render*, at exit 0, and
//!    `--plate all` must not skip it. §9.2's degraded form is a country with
//!    no towns, and the inputs that produce it are in the corpus.
//! 4. **Invariant B1 through the CLI**: the same sheet from the binary and
//!    from its sidecar with the binary absent.

mod support;

use exeviz_core::analysis;
use exeviz_render::plate::{Plate, RenderOpts};
use exeviz_render::plates::{cartography, Cartography};

use support::{all_fixtures, assert_exit, fixture, fixtures_dir, scratch, CAP_SIZE_WITNESSES};

/// The fixtures this file surveys.
///
/// **Five rather than the golden plan's eleven, and the reason is honest
/// arithmetic rather than convenience**: this plate's field is a fixed 768²
/// whatever the canvas, and building it costs about ten seconds in a debug
/// build, so a sweep over eleven fixtures is two minutes on every PR for a
/// property that does not vary between two ELF64s. What is here is §11.3's
/// fast four — including §7.2.3's sparse fixture — plus the packed PE, which
/// is the one input whose *shape* differs (§9.3: a high pale plateau, and the
/// one subject where the unsurveyed mechanism fires).
const SURVEYED_FIXTURES: [&str; 5] = [
    "elf/elf64-x86_64-dyn.elf",
    "elf/elf64-x86_64-codegen.elf",
    "elf/elf64-x86_64-sparse.elf",
    "pe/pe64-x86_64.exe",
    "pe/pe64-x86_64-packed.exe",
];

fn analyze(relative: &str) -> Option<exeviz_core::features::Features> {
    let path = fixtures_dir().join(relative);
    let data = std::fs::read(&path).ok()?;
    analysis::analyze(&data, relative).ok()
}

/// One survey per fixture per test binary.
///
/// The terrain is a fixed 768² field whatever the canvas, and four tests here
/// want the same handful of subjects; without the memo this file surveys the
/// same country a dozen times.
fn survey_of(relative: &str) -> Option<cartography::SurveyStats> {
    type Cache = std::sync::Mutex<Vec<(String, Option<cartography::SurveyStats>)>>;
    static SURVEYS: std::sync::OnceLock<Cache> = std::sync::OnceLock::new();
    let cache = SURVEYS.get_or_init(|| std::sync::Mutex::new(Vec::new()));
    // A `Vec` and a linear scan rather than a map: five entries, and no hash
    // container anywhere in this tree (§10 mechanism 3, `clippy.toml`).
    if let Some((_, survey)) = cache
        .lock()
        .expect("the survey cache")
        .iter()
        .find(|(name, _)| name == relative)
    {
        return survey.clone();
    }
    let survey = analyze(relative).and_then(|features| cartography::describe(&features).ok());
    cache
        .lock()
        .expect("the survey cache")
        .push((relative.to_owned(), survey.clone()));
    survey
}

/// §12.3: "a plate whose report can differ between two canvas sizes must have
/// provenance goldens at every size where the answer differs."
///
/// This plate's answer **cannot** differ — every cap is decided from
/// `Features` before a canvas exists — and this is the check that says so over
/// real analyses rather than over the synthetic subjects the plate's own tests
/// use. It is also what would catch the mistake in the other direction: a
/// declared witness that does not actually vary.
///
/// Mutation: scaling `MAX_SETTLEMENTS` by the canvas area — the shape of a
/// "budget on render cost" cap, which §12.3 explicitly permits — fails here
/// with the fixture that first disagrees, and the failure names the file to
/// add to `CAP_SIZE_WITNESSES`.
#[test]
fn no_fixtures_cap_report_varies_with_the_canvas_size() {
    let mut checked = 0;
    // Three subjects and two sizes rather than five and the golden pair: the
    // structural half of the claim is that `describe` has no `RenderOpts` in
    // scope, the rendered half needs two sizes and not two *particular* sizes,
    // and a 2048² render in a debug build is forty seconds. The golden pair
    // itself is driven by the plate's own
    // `the_cap_report_does_not_depend_on_the_canvas_size`.
    for relative in [
        "elf/elf64-x86_64-dyn.elf",
        "elf/elf64-x86_64-sparse.elf",
        "pe/pe64-x86_64-packed.exe",
    ] {
        let Some(features) = analyze(relative) else {
            continue;
        };
        let expected = survey_of(relative).expect("a survey").caps;
        for size in [512_u32, 1_024] {
            let output = Cartography
                .render(&features, &RenderOpts::new(size, true))
                .expect("a byte-tier plate renders every container");
            assert_eq!(
                output.caps, expected,
                "{relative}: the cap report differs at {size}², so this plate is in §12.3's \
                 both-dependent case and owes a CAP_SIZE_WITNESSES row"
            );
        }
        checked += 1;
    }
    assert!(checked >= 3, "only {checked} fixtures were analysable");
    assert!(
        !CAP_SIZE_WITNESSES
            .iter()
            .any(|(plate, _)| *plate == "cartography"),
        "cartography declares a size witness but its report does not vary with the canvas"
    );
}

/// Every container in the corpus produces a country: land, a coastline, the
/// full contour ladder and at least one province.
///
/// The floor is deliberately low and the *shape* of it is the point — a
/// 26 KiB fixture is two orders of magnitude smaller than `ls`, and what must
/// survive is the composition rather than the density.
#[test]
fn every_container_gets_a_coastline_and_a_full_contour_ladder() {
    let mut seen = 0;
    for relative in SURVEYED_FIXTURES {
        let Some(survey) = survey_of(relative) else {
            continue;
        };
        eprintln!(
            "{relative:<44} {:>3} provinces {:>4} loops {:>4} towns {:>4} roads {:>2} ports \
             {:>5.1}% water  interval {:.3} bits",
            survey.provinces,
            survey.closed_contours,
            survey.settlements,
            survey.roads,
            survey.ports,
            f64::from(survey.water_bp) / 100.0,
            survey.interval_bits
        );
        assert!(
            survey.closed_contours > 0,
            "{relative}: no closed contour at all, so there is no land"
        );
        assert!(
            survey.provinces > 0,
            "{relative}: no province — every container has sections"
        );
        assert!(
            survey.interval > 0.0 && survey.interval_bits > 0.0,
            "{relative}: the contour interval is not a positive quantity"
        );
        // Between a fifth and four fifths of the sheet is water: below that
        // the ocean has been drowned by the country and above it the country
        // has been drowned by the ocean, and both are pictures of nothing.
        let water = f64::from(survey.water_bp) / 100.0;
        assert!(
            (20.0..85.0).contains(&water),
            "{relative}: {water:.1}% of the sheet is water"
        );
        seen += 1;
    }
    assert!(seen >= 5, "only {seen} fixtures were analysable");
}

/// §7.2.3's sparse fixture, which is the regime the sparse-subject rule is
/// written about: it must still be *populated*, and its symbols must reach the
/// page as toponyms.
#[test]
fn the_sparse_fixture_is_a_populated_country() {
    let survey = survey_of("elf/elf64-x86_64-sparse.elf").expect("the sparse fixture analyses");
    eprintln!(
        "sparse fixture: {} settlements ({:?} by tier), {} roads, {} trade routes, {} ports, \
         {} rivers",
        survey.settlements,
        survey.by_tier,
        survey.roads,
        survey.trade_routes,
        survey.ports,
        survey.rivers
    );
    assert!(
        survey.settlements >= 200,
        "the sparse fixture's envelope is ≥ 200 canonical functions (§11.1) and only {} \
         became settlements",
        survey.settlements
    );
    // Every tier is represented, which is what makes the symbol ladder read as
    // a hierarchy rather than as one size of dot.
    assert!(
        survey.by_tier.iter().all(|count| *count > 0),
        "not every settlement tier is drawn: {:?}",
        survey.by_tier
    );
    assert!(survey.capital, "the sparse fixture has an entry point");
    assert!(survey.roads > 0, "no roads on a fixture with a call graph");
}

/// §7.1 and §9.2 from the byte-tier side: an input with no decodable code
/// **renders**, at exit 0, and the sheet it renders is a country with no
/// towns.
///
/// The orrery's own corpus test asserts the mirror image of this — that a
/// `Tier::Code` plate refuses the same input with exit 3 — so between them the
/// gate is checked in both directions on one file.
#[test]
fn a_code_less_input_still_renders_a_country() {
    // The first code-less *container* in the corpus, surveyed once: the
    // sweep is over the corpus and the survey is not, for the cost reason
    // `SURVEYED_FIXTURES` states.
    let mut found = 0;
    let mut code_less = 0;
    for relative in all_fixtures() {
        let Some(features) = analyze(&relative) else {
            continue;
        };
        if !features.code.functions.is_empty() || features.container.sections.is_empty() {
            continue;
        }
        code_less += 1;
        if found > 0 {
            continue;
        }
        let survey = survey_of(&relative).expect("a survey");
        eprintln!(
            "{relative}: {} provinces, {} contour loops, {} settlements",
            survey.provinces, survey.closed_contours, survey.settlements
        );
        assert_eq!(survey.settlements, 0, "{relative}: towns without functions");
        assert_eq!(survey.roads, 0, "{relative}: roads without a call graph");
        assert!(
            survey.closed_contours > 0,
            "{relative}: §9.2 promises contours, coast and provinces on the byte tier"
        );
        found += 1;
    }
    assert!(
        found > 0,
        "no code-less container in the corpus ({code_less} candidates), so the degraded form \
         is untested here"
    );
    // …and through the CLI, which is where §7.1's tier gate actually lives.
    assert_exit(
        &[
            "render",
            fixture("elf/elf64-aarch64-dyn.elf")
                .to_str()
                .expect("utf-8"),
            "--plate",
            "cartography",
            "--size",
            "512",
            "--out",
            scratch("carto-aarch64")
                .join("out.png")
                .to_str()
                .expect("utf-8"),
        ],
        0,
    );
}

/// Invariant B1 through the CLI: the sheet rendered from a binary and the
/// sheet rendered from its sidecar **with the binary absent** are the same
/// bytes.
///
/// §11.5 checks this for the registry head; this checks it for the plate that
/// reads the most different corners of the schema — the entropy curve, the
/// section table, the function list, the call graph, the thunks and the
/// imports all reach this sheet.
#[test]
fn the_sheet_is_the_same_from_the_sidecar_with_the_binary_absent() {
    let directory = scratch("carto-b1");
    let source = fixture("elf/elf64-x86_64-pie-unstripped.elf");
    let copied = directory.join("subject.elf");
    std::fs::copy(&source, &copied).expect("copying the fixture");
    let sidecar = directory.join("subject.json");
    let from_binary = directory.join("binary.png");
    let from_sidecar = directory.join("sidecar.png");

    assert_exit(
        &[
            "render",
            copied.to_str().expect("utf-8"),
            "--plate",
            "cartography",
            "--size",
            "512",
            "--emit-features",
            sidecar.to_str().expect("utf-8"),
            "--out",
            from_binary.to_str().expect("utf-8"),
        ],
        0,
    );
    // The binary goes away, which is the whole point.
    std::fs::remove_file(&copied).expect("removing the binary");
    assert_exit(
        &[
            "render",
            "--features",
            sidecar.to_str().expect("utf-8"),
            "--plate",
            "cartography",
            "--size",
            "512",
            "--out",
            from_sidecar.to_str().expect("utf-8"),
        ],
        0,
    );
    let first = std::fs::read(&from_binary).expect("the first render");
    let second = std::fs::read(&from_sidecar).expect("the second render");
    assert_eq!(
        first, second,
        "the sheet from the sidecar is not the sheet from the binary (B1)"
    );
}

/// **Every §12.3 cap that binds on a corpus fixture is reported** — review C1,
/// checked over §11.3's fast set, which is the set whose provenance rows are
/// rendered on every PR.
///
/// The finding this test exists for: `elf/elf64-x86_64-sparse.elf` offers 43
/// long hauls and draws twelve, so §12.3's trade-route cap binds on a
/// **fast-set** fixture — a golden row rendered on every PR — and the plate
/// reported `caps=[]` for it, because the first cut of `Survey::caps`
/// reported only §7.10's two named counts. All four are reported now, and
/// this is the check from the *corpus* rather than from a synthetic subject:
/// it asks the question from the data, so a cap that starts binding on a
/// fixture nobody was thinking about is caught here rather than in a golden
/// diff.
///
/// The chain each row asserts is data → flag → report: more long hauls
/// offered than drawn ⇔ `routes_capped` ⇔ `carto_routes` in `exeviz:caps`.
/// The ports row is the same shape at 96 → 64 and binds on no corpus fixture
/// today, so it is asserted in both directions for whichever one ever does.
///
/// Mutation: dropping the `carto_routes` line from `Survey::caps` fails with
/// "elf/elf64-x86_64-sparse.elf has routes_capped=true and reports []".
#[test]
fn every_cap_that_binds_on_a_fast_set_fixture_is_reported() {
    // §11.3's fast set: the four fixtures whose rows are rendered on every PR.
    const FAST_FIXTURES: [&str; 4] = [
        "elf/elf64-x86_64-dyn.elf",
        "elf/elf64-x86_64-codegen.elf",
        "elf/elf64-x86_64-sparse.elf",
        "pe/pe64-x86_64.exe",
    ];
    let mut bound: Vec<&str> = Vec::new();
    for relative in FAST_FIXTURES {
        let Some(survey) = survey_of(relative) else {
            panic!("{relative} does not analyse")
        };
        let names = survey.caps.names();
        eprintln!(
            "{relative}: {} of {} long hauls, {} ports from {} libraries, caps {names:?}",
            survey.trade_routes, survey.trade_candidates, survey.ports, survey.libraries
        );
        // Data → flag.
        assert_eq!(
            survey.trade_candidates > survey.trade_routes,
            survey.routes_capped,
            "{relative} draws {} of {} long hauls but reports routes_capped={}",
            survey.trade_routes,
            survey.trade_candidates,
            survey.routes_capped
        );
        // Flag → report, which is the half review C1 found missing.
        assert_eq!(
            survey.routes_capped,
            names.contains(&"carto_routes"),
            "{relative} has routes_capped={} and reports {names:?}",
            survey.routes_capped
        );
        assert_eq!(
            survey.ports_capped,
            names.contains(&"carto_ports"),
            "{relative} has ports_capped={} and reports {names:?}",
            survey.ports_capped
        );
        if survey.routes_capped || survey.ports_capped {
            bound.push(relative);
        }
    }
    eprintln!("fast-set fixtures binding a §12.3 cap: {bound:?}");
    // Non-vacuous, and specific: the fixture review C1 named must be one of
    // them, or this test has stopped defending the row it was written for.
    assert!(
        bound.contains(&"elf/elf64-x86_64-sparse.elf"),
        "no §12.3 cap binds on the sparse fixture any more, so its provenance row carries no \
         `exeviz:caps` key and this test proves nothing; the fixtures that bind are {bound:?}"
    );
}

/// **How often the two legibility bounds actually bind**, over every
/// analysable fixture — the reviewer's minor finding that `MAX_TERRITORIES`
/// = 14 "appears in no table" and that its binding rate was a remembered
/// number.
///
/// It is not a §12.3 cap (§7.2.3: a legibility floor on a fixed-population
/// family, so `exeviz:caps` does not carry it), which is exactly why it needs
/// a table of its own: nothing else in the pipeline would report it.
///
/// Ignored by default and run with the full leg, for review C7's reason —
/// this surveys the whole corpus and each survey builds a 768² field. The
/// fast-set half of the same question is live in
/// `every_cap_that_binds_on_a_fast_set_fixture_is_reported`.
#[test]
#[ignore = "full corpus sweep: nightly, and whenever a legibility bound moves"]
fn the_legibility_bounds_binding_rate_over_the_corpus() {
    let mut analysed = 0_usize;
    let mut territories_bound = 0_usize;
    let mut lanes_bound = 0_usize;
    let mut worst_provinces = 0_usize;
    for relative in all_fixtures() {
        let Some(features) = analyze(&relative) else {
            continue;
        };
        let Ok(survey) = cartography::describe(&features) else {
            continue;
        };
        analysed += 1;
        worst_provinces = worst_provinces.max(survey.provinces);
        // 14 provinces drawn means the sheet stopped naming them, since the
        // schema allows 4,096 sections.
        let territories = survey.provinces >= 14;
        let lanes = survey.sea_lanes >= 38;
        territories_bound += usize::from(territories);
        lanes_bound += usize::from(lanes);
        eprintln!(
            "{relative:<44} {:>3} provinces{}  {:>3} sea lanes{}",
            survey.provinces,
            if territories { " (bound)" } else { "        " },
            survey.sea_lanes,
            if lanes { " (bound)" } else { "" }
        );
    }
    eprintln!(
        "MAX_TERRITORIES = 14 binds on {territories_bound} of {analysed} analysable fixtures; \
         MAX_SEA_LANES = 38 on {lanes_bound}; the most provinces any fixture drew is \
         {worst_provinces}"
    );
    assert!(
        analysed >= 20,
        "only {analysed} fixtures analysed, so this rate is not over the corpus"
    );
    assert!(
        worst_provinces <= 14,
        "a fixture drew {worst_provinces} provinces, past the bound"
    );
    // The bound has to *bind* somewhere, or the number in the plate's table is
    // describing something that never happens.
    assert!(
        territories_bound > 0,
        "MAX_TERRITORIES never binds on the corpus, so the plate's table is quoting a bound \
         that has no effect"
    );
}
