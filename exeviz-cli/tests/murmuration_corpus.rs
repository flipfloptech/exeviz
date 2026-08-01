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
/// **0.20%** of the 65,536 springs. The **trail** cap is
/// the one that binds, on every fixture with a bird in it, because the freeze
/// clock's floor of 24 steps is above the trail's 14 positions; that is
/// reported here rather than asserted away.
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
            assert!(census.trail_capped, "{name}: the trail cap must bind");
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
         springs {worst_springs:.2}% of 65,536; the trail cap binds on {trail_bound} of \
         {swept} fixtures"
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

/// One render's Rec.709 luminance on 0–255 sRGB codes, row-major — §11.11.1's
/// convention, which this crate has one of.
fn luma_plane(rendered: &exeviz_render::plate::RenderOutput) -> Vec<f64> {
    rendered
        .pixmap
        .pixels()
        .iter()
        .map(|pixel| {
            let pixel = pixel.demultiply();
            0.2126 * f64::from(pixel.red())
                + 0.7152 * f64::from(pixel.green())
                + 0.0722 * f64::from(pixel.blue())
        })
        .collect()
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
/// **Measured, and it is 1 of 4** — the same score specimen shipped, for a
/// different reason. The frozen rows and this plate's own ground at 512²:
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
    assert!(
        distinguished >= 1,
        "no frozen row for this plate distinguishes it from a blank sheet of its own sky: \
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
