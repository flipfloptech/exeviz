//! The girih plate over the committed corpus (design §7.14, PR 14).
//!
//! # Why this file exists
//!
//! §7.14 ships two rules that **did not exist in the prototype** and are on the
//! design's Unvalidated list with this PR named as their validator:
//!
//! * the symmetry order `m = 4 + (lane₂ mod 3)`, an identity draw from a
//!   MinHash lane rather than from a fingerprint byte;
//! * the mixed grid offsets, whose coarse half is `splitmix64(lane[4 + (j mod
//!   4)] ⊕ j)`.
//!
//! The PR plan states the acceptance exactly, and states that there is no
//! threshold to calibrate — the rule that needed one was measured degenerate
//! and deleted:
//!
//! > with the validation the Unvalidated table names: a render of all three
//! > demo subjects, plus **a check that the three symmetry orders are not all
//! > equal across the fixture corpus**.
//!
//! The render half is `gallery/v2/14-girih-*.png`. This file is the other half,
//! plus the sweeps that keep a geometry plate honest on inputs no analysis
//! would choose: every fixture, the sparse one, the packed one, the two
//! non-x86 ones whose code tier is empty, and the malformed ones §9.1 still
//! identifies.
//!
//! It lives in `exeviz-cli` rather than beside the plate because it needs the
//! *analysis* — `exeviz-render`'s own tests resolve `exeviz-core` with
//! `types-only`, which is the B1 boundary working as intended (§2.3).

mod support;

use std::collections::BTreeMap;

use exeviz_core::analysis;
use exeviz_render::plate::{Plate, RenderOpts};
use exeviz_render::plates::{girih, Girih};

use support::{all_fixtures, fixtures_dir};

/// Analyse one fixture, or `None` for an input §9.1 refuses to identify.
fn analyze(relative: &str) -> Option<exeviz_core::features::Features> {
    let path = fixtures_dir().join(relative);
    let data = std::fs::read(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
    analysis::analyze(&data, relative).ok()
}

/// **PR 14's stated acceptance check.**
///
/// The corpus must not collapse onto one symmetry order. It is deliberately a
/// weak check and the design says why: `m` is an *identity draw*, not a
/// measurement, so there is no distribution to calibrate against and no
/// threshold to pass — an earlier revision's "measured" rule was evaluated over
/// 22 real binaries, found degenerate in three separate ways, and deleted
/// (§7.14). What is worth asserting is that the draw is not stuck: that a
/// corpus of real containers reaches more than one of the three orders, and
/// that every order it reaches is one of the three the tradition uses.
#[test]
fn the_symmetry_orders_are_not_all_equal_across_the_corpus() {
    let mut orders: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for name in all_fixtures() {
        let Some(features) = analyze(&name) else {
            continue;
        };
        let order = girih::symmetry_order(&features.identity.sketch);
        orders.entry(order).or_default().push(name);
    }

    for (order, names) in &orders {
        eprintln!("girih: m = {order} ({}): {}", names.len(), names.join(", "));
        assert!(
            (girih::MIN_GRIDS..=girih::MAX_GRIDS).contains(order),
            "m = {order} is not 8-, 10- or 12-fold; §7.14 offers no other"
        );
    }
    assert!(
        orders.len() > 1,
        "every fixture drew the same symmetry order ({:?}) — lane 2 is stuck, \
         or the corpus is not varied enough to show that it is not (§7.14)",
        orders.keys().collect::<Vec<_>>()
    );
}

/// The other half of the same rule: the order is a *function of lane 2 alone*,
/// so two inputs agree exactly when their lane 2 agrees modulo 3.
#[test]
fn the_symmetry_order_is_a_function_of_lane_two_and_nothing_else() {
    for name in all_fixtures() {
        let Some(features) = analyze(&name) else {
            continue;
        };
        let sketch = features.identity.sketch;
        let expected =
            girih::MIN_GRIDS + usize::try_from(sketch[2] % 3).expect("a value below three");
        assert_eq!(
            girih::symmetry_order(&sketch),
            expected,
            "{name}: m is not 4 + (lane₂ mod 3)"
        );
    }
}

/// Every fixture the analysis identifies renders, and renders to a panel with
/// tiles in it — including the sparse fixture and the two whose code tier is
/// empty because their ISA has no Tier 2 (§9.2).
#[test]
fn every_fixture_renders_a_panel() {
    let opts = RenderOpts::new(512, true);
    let mut drawn = 0;
    let mut salvaged = 0;
    for name in all_fixtures() {
        let Some(features) = analyze(&name) else {
            continue;
        };
        let stats = girih::describe(&features)
            .unwrap_or_else(|error| panic!("{name}: describe failed: {error}"));
        assert!(
            stats.tiles() > 50,
            "{name}: {} tiles is not a panel",
            stats.tiles()
        );
        assert!(
            stats.tiles() <= girih::MAX_TILES,
            "{name}: §12.3's tile cap"
        );
        assert!(
            stats.compartments > stats.tiles(),
            "{name}: fewer compartments than tiles"
        );
        assert!(stats.crossings > 0, "{name}: an unwoven panel");
        if !stats.code_tier {
            salvaged += 1;
        }
        let rendered = Girih
            .render(&features, &opts)
            .unwrap_or_else(|error| panic!("{name}: render failed: {error}"));
        assert_eq!(rendered.pixmap.width(), 512);
        drawn += 1;
        // The reporting channel's negative half, over the whole corpus: girih
        // reports nothing because nothing bound, and the plate's own probe
        // agrees with what the render would have written into `exeviz:caps`
        // (§7.4.4). A channel that reported unconditionally would fail here on
        // every fixture.
        assert_eq!(
            rendered.caps.names(),
            stats.caps.names(),
            "{name}: the render and the probe disagree about §12.3's caps"
        );
        assert!(
            rendered.caps.is_empty(),
            "{name}: a §12.3 cap bound: {:?}",
            rendered.caps.names()
        );
        eprintln!(
            "girih: {name} m={} {} tiles={} merged={} comps={} crossings={} rosettes={} code={}",
            stats.symmetry_order,
            stats.scheme,
            stats.tiles(),
            stats.merged(),
            stats.compartments,
            stats.crossings,
            stats.rosettes,
            stats.code_tier
        );
    }
    assert!(drawn >= 20, "only {drawn} fixtures rendered");
    assert!(
        salvaged >= 2,
        "the corpus exercised the degraded form {salvaged} times; the two non-x86 fixtures \
         should reach it (§9.2)"
    );
}

/// §7.2.3 tier 1, over the corpus's whole population range.
///
/// §11.1's `elf64-x86_64-sparse.elf` is the fixture that *reaches* the regime
/// the sparse-subject policy is about — 200–400 canonical functions, where the
/// rest of the corpus has six to thirty-four — so between it and the small
/// fixtures the corpus spans a fifty-fold population. Girih answers that with
/// a **gauge**, not with more marks: tiles-across is a slow function of the
/// population, so the small subjects get a coarser panel and the large ones a
/// finer one, and neither gets an empty sheet or confetti (§7.14's
/// Sparse-subjects line).
#[test]
fn density_tracks_the_population_slowly_and_bounded() {
    let sparse = analyze("elf/elf64-x86_64-sparse.elf").expect("the sparse fixture analyzes");
    let small = analyze("elf/elf64-x86_64-dyn.elf").expect("the dyn fixture analyzes");
    assert!(
        sparse.code.functions.len() > small.code.functions.len() * 20,
        "the corpus does not span a population range worth measuring"
    );

    let sparse_stats = girih::describe(&sparse).expect("it describes");
    let small_stats = girih::describe(&small).expect("it describes");
    let across = |stats: &girih::PanelStats| f64::from(stats.tiles_across_hundredths) / 100.0;

    assert!(
        across(&sparse_stats) > across(&small_stats),
        "a fifty-fold population moved the panel not at all: {} vs {}",
        across(&sparse_stats),
        across(&small_stats)
    );
    assert!(
        across(&sparse_stats) / across(&small_stats) < 1.5,
        "…and it moved it too much: {} vs {}",
        across(&sparse_stats),
        across(&small_stats)
    );

    // Every fixture, whatever its population, gets a panel inside the same
    // band — which is what makes the set a series (§7.2.3 tier 3's "a plate
    // must not change format per subject").
    for name in all_fixtures() {
        let Some(features) = analyze(&name) else {
            continue;
        };
        let stats = girih::describe(&features).expect("it describes");
        assert!(
            (1_100..=1_650).contains(&stats.tiles_across_hundredths),
            "{name}: {} tiles across is outside the panel's own band",
            across(&stats)
        );
        assert!(stats.crossings > 100, "{name}: an unwoven panel");
    }
}

/// The degraded form on a real input (§9.2): an ISA with no Tier 2 support
/// renders a real panel, and the same input's `m` does not move.
///
/// `--raw-salvage` reaches the same path — an empty code tier — and lands in a
/// later PR (§4.10); this fixture exercises the path today, and it is the same
/// six substitutions either way.
#[test]
fn a_code_less_input_renders_a_real_panel() {
    let salvaged = analyze("elf/elf64-aarch64-dyn.elf").expect("the aarch64 fixture analyzes");
    assert!(
        salvaged.code.functions.is_empty(),
        "the aarch64 fixture is supposed to have no Tier 2 (§9.2)"
    );

    let stats = girih::describe(&salvaged).expect("a salvaged panel describes");
    assert!(!stats.code_tier);
    assert!(stats.tiles() > 200, "{} tiles", stats.tiles());
    assert!(stats.merged() > 0, "no merged polygons");
    let pixmap = Girih
        .render(&salvaged, &RenderOpts::new(512, true))
        .expect("it renders")
        .pixmap;
    // Not a flat sheet: the panel really was drawn.
    let colours: std::collections::BTreeSet<[u8; 4]> = pixmap
        .data()
        .chunks_exact(4)
        .map(|chunk| [chunk[0], chunk[1], chunk[2], chunk[3]])
        .collect();
    assert!(colours.len() > 32, "only {} colours", colours.len());

    // §5.6: lane 2 exists for both identity kinds, so the plate's most
    // structural parameter needs nothing from the code tier — which is what
    // lets a salvaged panel be a *panel* rather than a fallback.
    assert_eq!(
        stats.symmetry_order,
        girih::symmetry_order(&salvaged.identity.sketch)
    );
}
