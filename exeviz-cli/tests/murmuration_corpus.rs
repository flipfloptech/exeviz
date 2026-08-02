//! The murmuration plate over the committed corpus (design §7.15, §12.3,
//! §11.11.5; PR 18).
//!
//! # Why this file exists
//!
//! Four things this plate owes cannot be checked beside the plate, because
//! `exeviz-render`'s own tests resolve `exeviz-core` with `types-only` — the
//! B1 boundary working as intended (§2.3) — and all four need a real analysis:
//!
//! 1. **§12.3's size obligation is complete.** The plate's own tests show that
//!    its cap report is a function of `Features` alone on the subjects they
//!    build; this shows it on every fixture the golden plan renders, which is
//!    the population `CAP_SIZE_WITNESSES` has to be complete over. Murmuration
//!    declares no entry, and this is what makes that a measurement rather than
//!    an omission.
//! 2. **The caps' headroom over real material** (§11.8.1 rule 3): the two data
//!    caps cannot bind on anything committed, and the day one can is a red
//!    build.
//! 3. **§7.15's no-clip guard, over real flocks.** A synthetic subject's shape
//!    is whatever the test author gave it; a compiler's call graph is not, and
//!    the guard exists because the prototype's flock kept touching the frame.
//! 4. **§11.11.5's blank-ground control**, which compares this plate's frozen
//!    rows against its own ground — and needs the committed freeze, the real
//!    fixtures and the shared metric all at once.
//!
//! Plus §7.1's tier gate on the sixth `Tier::Code` plate: `--plate
//! murmuration` on an input with no decodable code is an input error (exit 3).
//!
//! None of these renders more than the fast set does: the guard rasterises
//! eleven 512² sheets and the ground control four more, and the size sweep
//! uses `describe`, which decides the whole flock and skips the flying.

mod support;

use exeviz_core::analysis;
use exeviz_render::flatness;
use exeviz_render::plate::{FurnitureMode, Plate, RenderOpts};
use exeviz_render::plates::murmuration::{self, Look, Murmuration, Params};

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

/// **The completeness half of §12.3's size obligation**, and the reason
/// murmuration declares no `CAP_SIZE_WITNESSES` entry.
///
/// > a plate whose report can differ between two canvas sizes must have
/// > provenance goldens at every size where the answer differs … what it
/// > cannot do is notice that the row proving the *other* answer was never
/// > committed
///
/// Every fixture the plan renders is described at 512² and 2048² — which
/// decides the whole flock and skips only the flying — and a fixture whose two
/// answers differ must be declared. None does: all three of this plate's caps
/// are functions of the function list, the edge list and the freeze clock, and
/// none of those reads `RenderOpts`.
///
/// Mutation: making any cap read `opts.size` — `trail_capped && opts.size >
/// 512` — fails here by name: **"elf/elf64-x86_64-dyn.elf reports `[]` at 512²
/// and `["murmuration_trail"]` at 2048²"**.
#[test]
fn no_fixture_reports_a_cap_that_varies_with_the_canvas_size() {
    let mut swept = 0;
    for name in PLAN_FIXTURES {
        let Some(features) = analyze(name) else {
            continue;
        };
        let small = murmuration::describe(&features, &RenderOpts::new(512, true), &Params::SHIPPED);
        let large =
            murmuration::describe(&features, &RenderOpts::new(2_048, true), &Params::SHIPPED);
        swept += 1;
        assert_eq!(
            small.caps(),
            large.caps(),
            "{name} reports `{:?}` at 512² and `{:?}` at 2048²",
            small.caps().names(),
            large.caps().names()
        );
        assert!(
            !CAP_SIZE_WITNESSES
                .iter()
                .any(|(plate, fixture)| *plate == "murmuration" && *fixture == name),
            "{name} is declared a murmuration size witness and its two answers agree (§12.3)"
        );
    }
    assert!(swept >= 10, "only {swept} fixtures were swept");
}

/// The flock every fixture flies, and the caps' headroom over real material
/// (§11.8.1 rule 3).
///
/// Every function becomes a bird on every committed input — the densest
/// fixture reaches **1.56%** of the 20,000 cap and the largest call graph
/// **0.20%** of the 65,536 springs — so `exeviz:caps` is absent from every
/// committed render, which is what §11.8.1 rule 3's first clause asks a plate
/// whose caps cannot bind to prove.
///
/// The trail is **not** in that arithmetic: it is a fixed count (§12.3, as
/// annotated by this PR), it truncates the flight on all 11 fixtures because
/// the freeze clock's floor of 24 steps is above the trail's 14 positions, and
/// it reports nothing. The fact is asserted here; the name is not.
#[test]
fn every_fixture_flies_a_flock_and_leaves_both_caps_clear() {
    let mut worst_birds = 0.0_f64;
    let mut worst_springs = 0.0_f64;
    let mut swept = 0;
    let mut trail_bound = 0;
    for name in PLAN_FIXTURES {
        let Some(features) = analyze(name) else {
            continue;
        };
        let census =
            murmuration::describe(&features, &RenderOpts::new(2_048, true), &Params::SHIPPED);
        swept += 1;
        assert_eq!(
            census.birds,
            features.code.functions.len(),
            "{name}: every function is a bird below the cap"
        );
        assert!(!census.birds_capped && !census.springs_capped, "{name}");
        if census.birds > 0 {
            assert!(
                census.steps >= 24,
                "{name}: {} steps is below the freeze clock's floor",
                census.steps
            );
            assert!(
                census.trail_truncated,
                "{name}: the flight must outrun the 14-position trail"
            );
            assert!(
                census.caps().is_empty(),
                "{name} reports {:?}, and no committed fixture binds a data cap",
                census.caps().names()
            );
            trail_bound += 1;
        }
        eprintln!(
            "{name:<40} {:>5} birds, {:>5} springs of {:>5} eligible, {:>4} steps",
            census.birds, census.springs, census.eligible_springs, census.steps
        );
        #[allow(clippy::cast_precision_loss)]
        {
            worst_birds = worst_birds.max(100.0 * census.birds as f64 / 20_000.0);
            worst_springs = worst_springs.max(100.0 * census.springs as f64 / 65_536.0);
        }
    }
    assert!(swept >= 10, "only {swept} fixtures were swept");
    assert_eq!(trail_bound, swept, "a fixture flew no birds");
    eprintln!(
        "murmuration caps over the corpus: birds reach {worst_birds:.2}% of 20,000 and \
         springs {worst_springs:.2}% of 65,536, so no render reports a cap; the trail \
         truncates the flight on {trail_bound} of {swept} fixtures"
    );
    assert!(
        worst_birds < 90.0 && worst_springs < 90.0,
        "a committed fixture is within 10% of a data cap — the day it binds, the provenance \
         table gains a key and this test is the notice"
    );
}

/// **§7.15's no-clip guard, over real flocks.**
///
/// > a hard no-clip guard — padded by the longest a streak can be, not just by
/// > head positions — slides the frame so the full extent stays inside a 0.86
/// > box
///
/// The statistic is measured against the plate's **own ground** (§11.8.1 rule
/// 6): a pixel is ink when it is two or more codes of Rec.709 luminance from
/// the same pixel of [`murmuration::render_ground`], so the sky's gradient,
/// its glow and its ±0.5-code dither cancel exactly rather than being
/// estimated. A modal-background threshold would have to estimate all three.
///
/// Measured over the eleven plan fixtures: the closest any flock comes to an
/// edge is **2.7%** of the canvas, on `elf64-x86_64-dyn.elf`.
///
/// **What the guard does and does not promise**, because the difference is
/// measurable. It pads the full box of *head* positions by 1.4 on-screen
/// spacings — the prototype's constant, and what §7.15's rendered plate used —
/// and the longest a streak can actually be is `streak × speed ratio ×
/// perspective` = 0.95 × 2.4 × 1.54 = **3.5** spacings for a fast bird on the
/// near plane. So a streak *can* reach into the 7% margin the 0.86 box leaves,
/// and on the closest committed subject it reaches 4.3 points into it. What it
/// does not do on anything committed is reach the frame.
///
/// Mutation: `pad_streaks: false` — the prototype's eighth failure, a guard
/// measured on head positions alone — puts ink **0.0%** from an edge on the
/// same fixture, i.e. through it, and the control is in the suite as a `Look`
/// switch rather than described.
#[test]
fn no_fixture_flies_a_flock_through_the_frame_edge() {
    const SIZE: u32 = 512;
    let opts = RenderOpts::new(SIZE, true);
    let mut closest = 1.0_f64;
    let mut closest_name = String::new();
    let mut control_closest = 1.0_f64;
    let mut control_name = String::new();
    let mut swept = 0;
    for name in PLAN_FIXTURES {
        let Some(features) = analyze(name) else {
            continue;
        };
        let ground = murmuration::render_ground(&features, &opts).expect("the ground renders");
        let plate = Murmuration
            .render(&features, &opts)
            .expect("the plate renders");
        let bare = luma_plane(&ground);
        let margin = edge_margin(&luma_plane(&plate), &bare, SIZE);
        if margin < closest {
            closest = margin;
            closest_name = name.to_owned();
        }
        let unpadded = murmuration::render_tuned(
            &features,
            &opts,
            &Params::SHIPPED,
            &Look {
                pad_streaks: false,
                ..Look::SHIPPED
            },
        )
        .expect("the control renders");
        let control = edge_margin(&luma_plane(&unpadded), &bare, SIZE);
        if control < control_closest {
            control_closest = control;
            control_name = name.to_owned();
        }
        swept += 1;
    }
    assert!(swept >= 10, "only {swept} fixtures were swept");
    eprintln!(
        "no-clip: closest ink {:.1}% from an edge ({closest_name}); with the guard unpadded, \
         {:.1}% ({control_name})",
        100.0 * closest,
        100.0 * control_closest
    );
    assert!(
        closest > 0.02,
        "{closest_name}: ink at {:.1}% from an edge",
        100.0 * closest
    );
    assert!(
        control_closest < closest,
        "the unpadded control comes no closer to an edge than the shipped guard does \
         ({:.1}% against {:.1}%), so it is not a control on this corpus",
        100.0 * control_closest,
        100.0 * closest
    );
}

/// One render's Rec.709 luminance on 0–255 sRGB codes, row-major.
///
/// §11.11.1's convention, through the shared helper: the tree spells
/// `0.2126` in exactly two files and neither of them is a test
/// (`scripts/lint-wall.sh` checks it).
fn luma_plane(rendered: &exeviz_render::plate::RenderOutput) -> Vec<f64> {
    flatness::luma_plane(&rendered.pixmap)
}

/// The distance from the nearest inked pixel to the nearest frame edge, as a
/// fraction of the canvas, over two Rec.709 luminance planes.
fn edge_margin(plate: &[f64], ground: &[f64], size: u32) -> f64 {
    let mut closest = u32::MAX;
    for y in 0..size {
        for x in 0..size {
            let index = (y * size + x) as usize;
            if (plate[index] - ground[index]).abs() >= 2.0 {
                closest = closest.min(x.min(y).min(size - 1 - x).min(size - 1 - y));
            }
        }
    }
    if closest == u32::MAX {
        return 1.0;
    }
    f64::from(closest) / f64::from(size)
}

/// §7.1's tier gate, on the plate's own id: an input with no decodable code is
/// an input error (exit 3), not an empty sky.
#[test]
fn a_code_tier_plate_declines_an_input_with_no_code() {
    let out = assert_exit(
        &[
            "render",
            fixture("elf/elf64be-ppc64-exec.elf")
                .to_str()
                .expect("utf-8"),
            "--plate",
            "murmuration",
            "--size",
            "512",
            "--out",
            "/dev/null",
        ],
        3,
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("murmuration"),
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
/// **Measured, and it is 1 of 4** — the same *score* specimen shipped and a
/// **weaker position**, which is the part worth writing down: specimen's live
/// row has +34.51 points of headroom against §11.11.4's 10, and this one has
/// +11.70, so 1.70 points of grip on one row of four. The frozen rows and this
/// plate's own ground at 512²:
///
/// | fixture | frozen `M` / `F` | ground `M` / `F` | verdict |
/// |---|---|---|---|
/// | `elf64-x86_64-dyn` | 0.070 / 97.82 | 0.070 / 100.00 | `M` +0.4%, `F` +2.18 — no |
/// | `elf64-x86_64-codegen` | 0.070 / 97.90 | 0.070 / 100.00 | `M` +0.4%, `F` +2.10 — no |
/// | **`elf64-x86_64-sparse`** | 0.083 / 88.30 | 0.070 / 100.00 | `M` −15.3%, **`F` +11.70** — **yes** |
/// | `pe64-x86_64` | 0.070 / 98.65 | 0.070 / 100.00 | `M` +0.4%, `F` +1.35 — no |
///
/// The three that fail are a property of the **corpus** rather than of the
/// plate: those fixtures carry a few dozen functions each, so at 512² the
/// flock is a few dozen marks on a quarter of a million pixels, the median
/// 4-pixel block is sky on both renders, and the frozen `F` is already at 98 —
/// where §11.11.4's +10 points cannot fire at all, since `F` is capped at 100.
/// The sparse fixture is the one in §7.2.3's own regime, at 312 functions, and
/// it is the row with the grip.
///
/// §11.11.2 predicted exactly this: "two of the twelve are already known to be
/// heading there — §11.11.2 measures murmuration at `F` 74–91 and the score at
/// 50–52".
///
/// The second half of this test measures **how much** grip the live row has,
/// by putting five plausible regressions through the gate's own rule, and the
/// answer is none: all five pass. That table is the evidence behind
/// §11.11.5's new paragraph and behind this plate shipping a second frozen
/// instrument ([`the_ink_freeze_catches_what_the_flatness_pair_sleeps_through`])
/// that catches them.
///
/// Mutation: pointing the control at `Murmuration.render` instead of
/// `render_ground` — a control that is the thing it controls — fails with
/// **"elf/elf64-x86_64-dyn.elf: the control is the render it is a control
/// for"**.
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
        let plate = Murmuration
            .render(&features, &opts)
            .expect("the plate renders");
        let ground = murmuration::render_ground(&features, &opts).expect("the ground renders");
        assert!(
            plate.pixmap.data() != ground.pixmap.data(),
            "{fixture}: the control is the render it is a control for"
        );

        let drawn = flatness::measure_plate(&plate.pixmap, opts, FurnitureMode::None);
        let bare = flatness::measure_plate(&ground.pixmap, opts, FurnitureMode::None);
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
    eprintln!(
        "blank ground: {distinguished} of {swept} frozen rows are distinguished from this \
         plate's own sky"
    );

    // **How much grip the one live row has**, measured rather than assumed —
    // and this is the half that decided §11.11.5's new paragraph. The gate's
    // own rule is applied to five regressions on the sparse fixture, the only
    // row a ground can trip at all.
    let features = analyze("elf/elf64-x86_64-sparse.elf").expect("the sparse fixture");
    let opts = RenderOpts::new(SIZE, true);
    let (frozen_m, frozen_f) = frozen
        .iter()
        .find(|(name, _, _)| name == "elf/elf64-x86_64-sparse.elf")
        .map(|(_, m, f)| (*m, *f))
        .expect("a frozen row for the sparse fixture");
    let mut caught = 0;
    for (name, params, look) in regressions() {
        let rendered =
            murmuration::render_tuned(&features, &opts, &params, &look).expect("it renders");
        let measured = flatness::measure_plate(&rendered.pixmap, opts, FurnitureMode::None);
        let median_drop = (frozen_m - measured.median_sigma) / frozen_m;
        let flat_rise = measured.flat_percent - frozen_f;
        let fires = median_drop > 0.25 || flat_rise > 10.0;
        caught += usize::from(fires);
        eprintln!(
            "gate grip: {name:<28} M {:.3} ({:+5.1}%)  F {:.2} ({:+6.2})  {}",
            measured.median_sigma,
            -100.0 * median_drop,
            measured.flat_percent,
            flat_rise,
            if fires { "FAILS the gate" } else { "passes" }
        );
    }
    // Total erasure — the plate's own ground — is the one that fails, which is
    // what "the freeze catches near-total erasure and nothing else" means.
    assert_eq!(
        caught, 0,
        "a plausible regression now fails this plate's flatness gate, which is more grip than \
         §11.11.5 records for it — re-measure that section rather than deleting this line"
    );
    assert!(
        distinguished >= 1,
        "no frozen row for this plate distinguishes it from a blank sheet of its own sky: \
         the freeze is a measurement of the ground (§11.11.5)"
    );
}

/// The five regressions §11.11.5 measures this plate's frozen pair against.
///
/// One list, used by the gate-grip half of
/// [`the_freeze_is_not_satisfied_by_this_plates_own_ground`] and by
/// [`the_ink_freeze_catches_what_the_flatness_pair_sleeps_through`], so the two
/// instruments are compared on the same defects rather than on two lists that
/// can drift.
fn regressions() -> Vec<(&'static str, Params, Look)> {
    vec![
        (
            "no motion blur",
            Params::SHIPPED,
            Look {
                streak_frac: 0.0,
                ..Look::SHIPPED
            },
        ),
        (
            "every mark at a tenth",
            Params::SHIPPED,
            Look {
                streak_frac: 0.095,
                width_frac: 0.0058,
                ..Look::SHIPPED
            },
        ),
        (
            "ink ten times paler",
            Params::SHIPPED,
            Look {
                absorb: 0.95,
                ..Look::SHIPPED
            },
        ),
        (
            "the featureless-blob freeze",
            Params {
                travel_radii: 0.9,
                ..Params::SHIPPED
            },
            Look::SHIPPED,
        ),
        (
            "springs off",
            Params {
                w_edge: 0.0,
                ..Params::SHIPPED
            },
            Look::SHIPPED,
        ),
    ]
}

/// The frozen `(M, F)` pairs this plate committed, read from the same table
/// the gate reads.
fn frozen_rows() -> Vec<(String, f64, f64)> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/flatness.txt");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()));
    let rows: Vec<(String, f64, f64)> = text
        .lines()
        .filter(|line| line.starts_with("murmuration "))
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

/// **The five regressions §11.11's frozen pair sleeps through, and the ink
/// pair catching all five** — this plate's contribution to the instrument, now
/// that the instrument itself is everyone's.
///
/// # What moved to the harness, and what stayed here
///
/// PR 18 shipped `ink%`/`depth` as *murmuration's* second frozen instrument,
/// with its own four-row table in this file and its own copy of the
/// measurement. PR 18b moved both into the shared metric
/// ([`flatness::measure_ink_plate`]) and the registry walk: every plate now
/// freezes the pair in two more columns of `flatness.txt`, and
/// `golden_images`'s `no_plate_changed_the_ink_it_lays_down` is what fails
/// when one moves. A plate-local freeze would now be a second copy of a
/// committed number, which is the shape §11.11.5 was written against.
///
/// What cannot move to the harness is **the evidence that the pair has grip**,
/// because grip is measured by rendering *regressions*, and a regression is a
/// plate-specific object: [`regressions`] is five `(Params, Look)` pairs only
/// this plate can fly. So this test is what it always was underneath — the
/// A/B between two instruments on one list of defects — and it now reads the
/// frozen numbers out of the shared table rather than carrying its own.
///
/// # The measurement
///
/// Both numbers are differences against the plate's **own ground** (§11.8.1
/// rule 6 — the gradient, the glow and the ±0.5-code dither are identical in
/// both images at every pixel and cancel exactly), over the plate's content
/// rectangle at 512²:
///
/// * `ink%` — content pixels at least two codes of Rec.709 luminance from the
///   ground, as a percentage;
/// * `depth` — the mean |ΔY| over those pixels.
///
/// Measured on the sparse fixture (312 birds, the one in §7.2.3's regime),
/// against the ±1% band ([`flatness::INK_BAND`]) and beside the flatness
/// pair's verdict on the same five:
///
/// | regression | `ink%` | `depth` | the ink pair | the flatness pair |
/// |---|---|---|---|---|
/// | shipped (the freeze) | 5.3875 | 78.166 | — | — |
/// | no motion blur | 0.8056 (**−85.0%**) | 78.889 (+0.9%) | **fails** | passes (`F` +8.19) |
/// | every mark at a tenth | 0.3313 (**−93.9%**) | 56.133 (−28.2%) | **fails** | passes (+9.08) |
/// | ink ten times paler | 4.2607 (−20.9%) | 17.155 (**−78.1%**) | **fails** | passes (+4.52) |
/// | the featureless-blob freeze | 9.0238 (**+67.5%**) | 82.629 (+5.7%) | **fails** | passes (−5.97, the wrong way) |
/// | springs off | 4.0908 (**−24.1%**) | 68.831 (−11.9%) | **fails** | passes (+1.72) |
///
/// **Five of five, against the pair's zero.** Springs off is the one worth a
/// sentence, because an ink statistic has no business seeing a *composition*
/// change: it sees this one at second hand, through the fit — a flock the
/// springs are not pulling together is 1.5× larger in RMS radius, so the fit
/// zooms out, the marks are smaller on screen and a quarter of the ink goes.
/// The thing that catches it *directly* is geometry, in the plate's own
/// `springs_on_grow_a_core_that_springs_off_does_not`, which reads the flock's
/// concentration in 3-D: 0.537 against 0.722.
///
/// # Two numbers changed when the instrument moved, and only one of them
///
/// The shared helper measures over the plate's **content rectangle** (the 1.5%
/// inset for `FurnitureMode::None`), where this file's own version measured
/// the whole canvas. So `ink%` is up by exactly the area ratio —
/// 262,144/246,016 = 1.0656, and 1.5778 × 1.0656 = 1.6812, which is the
/// committed row — and `depth` is **unchanged to the last digit** on all four
/// fixtures (86.580, 88.386, 78.166, 80.956). That equality is the useful
/// half: it says every inked pixel this plate draws is already inside the
/// content rectangle, which is §7.15's no-clip guard measured a second way
/// (`no_fixture_flies_a_flock_through_the_frame_edge` puts the closest ink
/// 2.7% from an edge, and the inset is 1.5%).
///
/// # Mutations
///
/// The five rows are flown here on every run rather than remembered, and
/// `expected_catch` pins each verdict individually, so a regression that stops
/// being caught fails by name rather than by count. Two further mutations,
/// against the band itself: widening [`flatness::INK_BAND`] to 0.25 — the
/// flatness gate's own tolerance — leaves *"springs off: the freeze's grip on
/// this regression changed"*, because that one moves `ink%` by 24.1% and
/// nothing else moves by 25%; and a 26% cut in the absorption (9.5 → 7.0)
/// fails the shared freeze on **all four** of this plate's rows, the first
/// being **"murmuration on elf/elf64-x86_64-dyn.elf: ink depth 75.170 against
/// a frozen 86.580 (−13.2%)"**.
#[test]
fn the_ink_freeze_catches_what_the_flatness_pair_sleeps_through() {
    const SIZE: u32 = 512;
    const FIXTURE: &str = "elf/elf64-x86_64-sparse.elf";

    let opts = RenderOpts::new(SIZE, true);
    let features = analyze(FIXTURE).expect("the sparse fixture analyses");
    let ground = murmuration::render_ground(&features, &opts).expect("the ground renders");

    // The reference is the **committed** freeze, not a fresh render of the
    // shipped plate: this test asks "does the instrument that is frozen catch
    // these five", and a self-measured baseline would answer a weaker question
    // (it would still pass if every number had drifted together). That the
    // shipped render still matches the freeze is
    // `no_plate_changed_the_ink_it_lays_down`'s assertion, over every plate.
    let (frozen_ink, frozen_depth) = frozen_ink_pair(FIXTURE);

    let measure = |params: &Params, look: &Look| -> (f64, f64) {
        let rendered =
            murmuration::render_tuned(&features, &opts, params, look).expect("it renders");
        let ink = flatness::measure_ink_plate(
            &rendered.pixmap,
            &ground.pixmap,
            opts,
            FurnitureMode::None,
        );
        (ink.coverage, ink.depth)
    };

    // The shipped render, printed rather than asserted on, so the table above
    // can be re-cut from this test's own output.
    let (base_ink, base_depth) = measure(&Params::SHIPPED, &Look::SHIPPED);
    eprintln!(
        "ink grip: {:<28} ink {base_ink:>7.4}% depth {base_depth:>7.3}  (frozen \
         {frozen_ink:.4}% / {frozen_depth:.3})",
        "shipped"
    );

    // The same five defects the flatness pair is measured against, so the two
    // instruments are compared on one list rather than on two that can drift.
    let expected_catch = [true, true, true, true, true];
    let mut caught = 0;
    for ((name, params, look), expected) in regressions().into_iter().zip(expected_catch) {
        let (ink, depth) = measure(&params, &look);
        let moved = (ink - frozen_ink).abs() > flatness::INK_BAND * frozen_ink
            || (depth - frozen_depth).abs() > flatness::INK_BAND * frozen_depth;
        eprintln!(
            "ink grip: {name:<28} ink {ink:>7.4}% ({:+6.1}%)  depth {depth:>7.3} ({:+6.1}%)  {}",
            100.0 * (ink - frozen_ink) / frozen_ink,
            100.0 * (depth - frozen_depth) / frozen_depth,
            if moved { "CAUGHT" } else { "missed" }
        );
        assert_eq!(
            moved, expected,
            "{name}: the freeze's grip on this regression changed, which is the thing this \
             table is for"
        );
        caught += usize::from(moved);
    }
    assert_eq!(caught, 5, "the freeze caught {caught} of 5 regressions");
}

/// This plate's frozen ink pair for one fixture, read out of the shared table
/// (§11.11.5's columns 5 and 6).
fn frozen_ink_pair(fixture: &str) -> (f64, f64) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/flatness.txt");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()));
    let row = text
        .lines()
        .filter(|line| line.starts_with("murmuration "))
        .map(|line| line.split_whitespace().collect::<Vec<&str>>())
        .find(|fields| fields.get(1) == Some(&fixture))
        .unwrap_or_else(|| panic!("no frozen murmuration row for {fixture}"));
    let parse = |index: usize| -> f64 {
        row.get(index)
            .and_then(|field| field.parse().ok())
            .unwrap_or_else(|| {
                panic!(
                    "column {index} of the frozen row for {fixture} is not a number: {row:?} — \
                     the ink pair is columns 5 and 6 (§11.11.5)"
                )
            })
    };
    (parse(4), parse(5))
}
