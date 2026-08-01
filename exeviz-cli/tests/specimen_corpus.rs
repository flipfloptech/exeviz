//! The specimen plate over the committed corpus (design §7.5, §12.3, PR 17).
//!
//! # Why this file exists
//!
//! Three things this plate owes cannot be checked beside the plate, because
//! `exeviz-render`'s own tests resolve `exeviz-core` with `types-only` — the
//! B1 boundary working as intended (§2.3) — and all three need a real
//! analysis:
//!
//! 1. **§7.5's fit rule, over real bodies.** "The drawn extent — spines plus
//!    the space each head will claim — is measured, and the whole organism
//!    scaled and re-centred into the plate window. Without it one deep chain
//!    walks the crown off the top edge." A synthetic subject's chain depth is
//!    whatever the test author gave it; the corpus's is whatever the compiler
//!    emitted, and that is the input the rule exists for.
//! 2. **§12.3's size obligation is complete.** The plate's own tests show that
//!    its cap report is a function of `Features` alone on the subjects they
//!    build; this shows it on every fixture the golden plan renders, which is
//!    the population `CAP_SIZE_WITNESSES` has to be complete over. Specimen
//!    declares no entry, and this is what makes that a measurement rather than
//!    an omission.
//! 3. **§7.1's tier gate on a second `Tier::Code` plate**: `--plate specimen`
//!    on an input with no decodable code is an input error (exit 3), and
//!    `--plate all` skips it with a reason on stderr rather than drawing an
//!    empty frame.
//!
//! None of these renders more than the fast set does: the fit check
//! rasterises ten 512² sheets, and the size sweep uses `describe`, which grows
//! the whole organism and skips only the drawing.

mod support;

use exeviz_core::analysis;
use exeviz_render::flatness;
use exeviz_render::plate::{FurnitureMode, Plate, RenderOpts};
use exeviz_render::plates::specimen::{self, Specimen, Tuning};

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

/// §7.5's **Fit**: the organism is measured and scaled into the plate window,
/// so no body walks off the sheet.
///
/// The statistic is the one the rule is about: **no inked pixel in the outer
/// 2% of the canvas**, on every fixture the plan renders. The margin is the
/// plate's own — the caption's rule sits at `0.898 · size` and its two legend
/// lines at `0.963` and `0.981`, so the *bottom* strip carries furniture by
/// design and is excluded; what is measured is the left, right and top edges,
/// which nothing but the organism can reach.
///
/// Measured over the eleven plan fixtures: the closest any body comes to an
/// edge is **3.3% of the canvas**, so there is 1.3 points of headroom against
/// the bound.
///
/// **This test found two defects and a third fix came with them**, which is
/// why it is here rather than in the plate's own suite where the subjects are
/// synthetic:
///
/// * the fit padded each head by its jitter alone, when a head also claims its
///   profile's peak and its habit's length variation — three or four times the
///   radius on a spiky mixture. On `pe64-x86_64-packed.exe`, whose code tier is
///   one function, the two filaments walked off the top of the sheet;
/// * a body with no spines to measure made the fit ratio arbitrarily large,
///   and the capsule alone was scaled to the size of the canvas;
/// * the colonies are seated on the body's outline and grow outward from it,
///   which §7.5's fit rule does not measure at all, so the body window is now
///   0.448 and the sheet's own bound 0.480.
///
/// Mutations, each on the shipped tree: forcing the fit factor to 1.0 fails
/// with **"elf/elf64-x86_64-sparse.elf: ink at 1.6% from an edge"**; padding a
/// head by its jitter alone fails with **"pe/pe64-x86_64-packed.exe: ink at
/// 0.0% from an edge"**. The last assertion is the vacuity guard: a fit that
/// scaled every body to a dot would satisfy the margin, so the closest body
/// must also come *within* 20% of an edge.
#[test]
fn the_fit_keeps_every_organism_inside_its_own_sheet() {
    const SIZE: u32 = 512;
    // 2% of the canvas on the three edges the organism can reach.
    let margin = (f64::from(SIZE) * 0.02).round() as u32;
    let mut closest = f64::INFINITY;
    let mut swept = 0;
    for name in PLAN_FIXTURES {
        let Some(features) = analyze(name) else {
            continue;
        };
        let rendered = Specimen
            .render(&features, &RenderOpts::new(SIZE, true))
            .expect("the plate renders");
        let pixmap = rendered.pixmap;
        let pixels = pixmap.pixels();
        // The paper's own luminance, as the modal value of the four corners'
        // neighbourhoods — the vignette darkens them, so a fixed threshold
        // would read the corner shading as ink.
        let luma = |x: u32, y: u32| -> f64 {
            let p = pixels[(y * SIZE + x) as usize].demultiply();
            0.2126 * f64::from(p.red())
                + 0.7152 * f64::from(p.green())
                + 0.0722 * f64::from(p.blue())
        };
        let mut nearest = f64::INFINITY;
        for y in 0..SIZE {
            for x in 0..SIZE {
                // The caption band is furniture, not the organism.
                if f64::from(y) > 0.88 * f64::from(SIZE) {
                    continue;
                }
                // Ink is 30+ codes below the paper; the grain is ±4 and the
                // vignette reaches 37 only in the corners, which this margin
                // does not measure past.
                if luma(x, y) < 170.0 {
                    let edge = x.min(y).min(SIZE - 1 - x);
                    nearest = nearest.min(f64::from(edge) / f64::from(SIZE));
                }
            }
        }
        swept += 1;
        closest = closest.min(nearest);
        assert!(
            nearest * f64::from(SIZE) >= f64::from(margin),
            "{name}: ink at {:.1}% from an edge, inside the {}px margin",
            100.0 * nearest,
            margin
        );
    }
    assert!(swept >= 10, "only {swept} fixtures were swept");
    eprintln!(
        "specimen: {swept} fixtures fitted; the closest body comes {:.1}% from an edge",
        100.0 * closest
    );
    assert!(
        closest < 0.20,
        "every body sits {:.1}% inside the sheet — the fit is scaling them to nothing rather \
         than fitting them, and this test would pass on a blank plate",
        100.0 * closest
    );
}

/// **The completeness half of §12.3's size obligation**, and the reason
/// specimen declares no `CAP_SIZE_WITNESSES` entry.
///
/// > a plate whose report can differ between two canvas sizes must have
/// > provenance goldens at every size where the answer differs … what it
/// > cannot do is notice that the row proving the *other* answer was never
/// > committed
///
/// Every fixture the golden plan renders is described at 512² and 2048² —
/// which grows the whole organism and skips only the rasterising — and a
/// fixture whose two answers differ must be declared. None does, which is what
/// the plate's own `the_cap_report_does_not_depend_on_the_canvas_size` says
/// from the other side: both caps are functions of `Features` alone.
///
/// Mutation: making either cap read `opts.size` fails here by name, with the
/// two reports printed.
#[test]
fn no_fixture_reports_a_cap_that_varies_with_the_canvas_size() {
    let mut swept = 0;
    for name in PLAN_FIXTURES {
        let Some(features) = analyze(name) else {
            continue;
        };
        let small = specimen::describe(&features, &RenderOpts::new(512, true), Tuning::SHIPPED);
        let large = specimen::describe(&features, &RenderOpts::new(2_048, true), Tuning::SHIPPED);
        swept += 1;
        assert_eq!(
            (small.segments_capped, small.symbionts_capped),
            (large.segments_capped, large.symbionts_capped),
            "{name} reports a different cap set at the two sizes"
        );
        assert!(
            !CAP_SIZE_WITNESSES
                .iter()
                .any(|(plate, fixture)| *plate == "specimen" && *fixture == name),
            "{name} is declared a specimen size witness and its two answers agree (§12.3)"
        );
    }
    assert!(swept >= 10, "only {swept} fixtures were swept");
}

/// The body every fixture grows, and the caps' headroom over real material
/// (§11.8.1 rule 3).
///
/// Every function becomes a segment on every committed input — no fixture is
/// within two orders of magnitude of the 8,192 cap — and the corpus's largest
/// import table is a fraction of the 210.
#[test]
fn every_fixture_grows_a_body_and_leaves_both_caps_clear() {
    let mut worst_segments = 0.0_f64;
    let mut worst_symbionts = 0.0_f64;
    let mut swept = 0;
    for name in PLAN_FIXTURES {
        let Some(features) = analyze(name) else {
            continue;
        };
        let census = specimen::describe(&features, &RenderOpts::new(2_048, true), Tuning::SHIPPED);
        swept += 1;
        assert_eq!(
            census.segments,
            features.code.functions.len(),
            "{name}: every function is a segment below the cap"
        );
        assert!(
            !census.segments_capped && !census.symbionts_capped,
            "{name}"
        );
        if !features.code.functions.is_empty() {
            assert!(census.tips >= 1, "{name}: a body with no tips");
            assert!(census.flowering >= 1, "{name}: a body with no heads");
            assert_eq!(
                census.limbs.min(11),
                census.limbs,
                "{name}: over eleven limbs"
            );
        }
        worst_segments = worst_segments.max(100.0 * (census.segments as f64) / 8_192.0);
        worst_symbionts = worst_symbionts.max(100.0 * (census.symbionts as f64) / 210.0);
    }
    assert!(swept >= 10, "only {swept} fixtures were swept");
    eprintln!(
        "specimen caps over the corpus: segments reach {worst_segments:.1}% and symbionts \
         {worst_symbionts:.1}% of their §12.3 limits"
    );
    assert!(
        worst_segments < 90.0 && worst_symbionts < 90.0,
        "a committed fixture is within 10% of a cap — the day it binds, the provenance table \
         gains a key and this test is the notice"
    );
}

/// §7.1's tier gate, on the plate's own id: an input with no decodable code is
/// an input error (exit 3), not an empty frame.
#[test]
fn a_code_tier_plate_declines_an_input_with_no_code() {
    let out = assert_exit(
        &[
            "render",
            fixture("elf/elf64be-ppc64-exec.elf")
                .to_str()
                .expect("utf-8"),
            "--plate",
            "specimen",
            "--size",
            "512",
            "--out",
            "/dev/null",
        ],
        3,
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("specimen"),
        "the message must name the plate: {stderr}"
    );
}

/// **§11.11's blank-ground control** — the finding this plate was sent back
/// for, and the reason it now ships with one.
///
/// The flatness freeze is a per-plate regression value, and on its own it
/// cannot say whether the value describes the *drawing* or the paper the
/// drawing sits on. On this plate the honest answer is mostly the paper: `M`
/// is 77–97% ground grain at the frozen size, and a sheet with no organism on
/// it at all — [`specimen::render_ground`] — passes three of the four frozen
/// rows. Review F1 measured what that costs: dropping a limb, thinning every
/// filament below the prototype's pen, and deleting every terminal head all
/// pass the gate, and deleting the *whole organism* fails on one row of four.
///
/// So this is the control §11.8.1 rule 6 asks for, applied to the gate itself:
/// **a statistic a blank sheet satisfies is not measuring the drawing.** It
/// asserts what the gate can honestly promise — that at least one frozen row
/// distinguishes this plate from its own ground — and prints the verdict for
/// every row, so the two that cannot are visible rather than implied.
///
/// The cross-plate measurement is in §11.11.5: on the four plates that shipped
/// before this one, the ground fails **every** frozen row (tapestry and girih
/// by 100% of `M`, orrery by 25–71%, cartography by +33 points of `F`), so
/// this is the first plate to need the control and the reason §11.11 now asks
/// every plate for one.
///
/// Mutation: pointing the control at `Specimen.render` instead of
/// `render_ground` — a control that is the thing it controls — fails the
/// `differs` assertion, because the two renders are then identical.
#[test]
fn the_freeze_is_not_satisfied_by_this_plates_own_ground() {
    const SIZE: u32 = 512;
    let frozen = frozen_rows();
    let mut distinguished = 0_usize;
    let mut swept = 0_usize;
    for fixture in FAST_FIXTURES {
        let Some(features) = analyze(fixture) else {
            continue;
        };
        let opts = RenderOpts::new(SIZE, true);
        let plate = Specimen
            .render(&features, &opts)
            .expect("the plate renders");
        let ground = specimen::render_ground(&features, &opts).expect("the ground renders");
        assert!(
            plate.pixmap.data() != ground.pixmap.data(),
            "{fixture}: the control is the render it is a control for"
        );

        let drawn = flatness::measure_plate(&plate.pixmap, opts, FurnitureMode::Integral);
        let bare = flatness::measure_plate(&ground.pixmap, opts, FurnitureMode::Integral);
        let (frozen_m, frozen_f) = frozen
            .iter()
            .find(|(name, _, _)| name == fixture)
            .map(|(_, m, f)| (*m, *f))
            .unwrap_or_else(|| panic!("no frozen row for {fixture}"));
        // The gate's own rule (§11.11.4), applied to the ground.
        let median_drop = (frozen_m - bare.median_sigma) / frozen_m;
        let flat_rise = bare.flat_percent - frozen_f;
        let fires = median_drop > 0.25 || flat_rise > 10.0;
        distinguished += usize::from(fires);
        swept += 1;
        eprintln!(
            "blank ground: {fixture:<40} frozen {frozen_m:.3}/{frozen_f:.2}  \
             drawn {:.3}/{:.2}  ground {:.3}/{:.2}  M {:+.1}%  F {:+.2}  {}",
            drawn.median_sigma,
            drawn.flat_percent,
            bare.median_sigma,
            bare.flat_percent,
            -100.0 * median_drop,
            flat_rise,
            if fires {
                "DISTINGUISHED"
            } else {
                "not distinguished"
            }
        );
    }
    assert_eq!(
        swept,
        FAST_FIXTURES.len(),
        "not every fast fixture rendered"
    );
    assert!(
        distinguished >= 1,
        "no frozen row for this plate distinguishes it from a blank sheet of its own paper: \
         the freeze is a measurement of the ground (§11.11.5)"
    );
}

/// The frozen `(M, F)` pairs this plate committed, read from the same table
/// the gate reads.
fn frozen_rows() -> Vec<(String, f64, f64)> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/flatness.txt");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()));
    let rows: Vec<(String, f64, f64)> = text
        .lines()
        .filter(|line| line.starts_with("specimen "))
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
