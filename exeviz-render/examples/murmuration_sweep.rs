//! §7.15's parameter rectangle, as a program: **the rendered sweep behind the
//! murmuration plate's two changed constants and its two named controls.**
//!
//! This is the driver. It takes a **sidecar**, not a binary — invariant B1
//! (§2.2) keeps this crate away from the input file — and renders one PNG per
//! point of the grid, printing the measurements each point is judged on:
//!
//! ```text
//! exeviz features /usr/bin/bat --out /tmp/bat.json
//! cargo run --release --example murmuration_sweep -- /tmp/bat.json /tmp/sweep 2048
//! ```
//!
//! A fourth argument filters the grid by name prefix, so one row can be
//! re-measured without paying for the other fourteen simulations.
//!
//! # What is measured, and why these statistics
//!
//! * `depth` and `ink%` — how dark the flock is against the sky, and how much
//!   of the sheet it covers, both measured **against the plate's own ground**
//!   ([`murmuration::render_ground`]) rather than against a modal estimate of
//!   the background. That is §11.8.1 rule 6's compensated control in its
//!   cheapest possible form: the ground carries the identical gradient, the
//!   identical glow and the identical ±0.5-code dither, indexed identically, so
//!   every one of those cancels in the difference and what is left is the ink.
//!   It is what "the same tone in the other space" is measured with.
//! * `core` — the flock's own **density contrast**: the 95th percentile of the
//!   per-bird neighbour count over its median. Geometric, in 3-D, on the frozen
//!   positions, so no amount of ink drawn on top of it can move the number.
//!   This is the statistic §7.15's springs-off control is read on ("a smooth
//!   sausage of almost uniform density" against "a dense vortex core").
//! * `rms/r0` — the flock's RMS radius in initial radii, which is what the
//!   separation-as-a-direction control collapses.
//! * `M` / `F%` — §11.11.1's flatness pair, so a variant that trades the flock
//!   for sky is visible rather than argued about.
//!
//! Writing files is the *example's* job, not the library's: nothing in
//! `exeviz-render` touches the filesystem (B1).

use exeviz_core::features::Features;
use exeviz_render::flatness::{self, Flatness};
use exeviz_render::plate::{FurnitureMode, RenderOpts};
use exeviz_render::plates::murmuration::{self, Look, Murmuration, Params, Separation, SkyLook};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(sidecar), Some(outdir)) = (args.first(), args.get(1)) else {
        eprintln!("usage: murmuration_sweep <sidecar.json> <outdir> [size]");
        std::process::exit(2);
    };
    let size: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(2048);
    // An optional name prefix, so one row of the grid can be re-measured
    // without paying for the other fourteen simulations.
    let only = args.get(3).cloned().unwrap_or_default();
    let text = std::fs::read_to_string(sidecar).unwrap_or_else(|error| {
        eprintln!("reading {sidecar}: {error}");
        std::process::exit(2);
    });
    let features = Features::from_json_str(&text).unwrap_or_else(|error| {
        eprintln!("parsing {sidecar}: {error}");
        std::process::exit(2);
    });
    std::fs::create_dir_all(outdir).expect("output directory");
    let stem = std::path::Path::new(sidecar).file_stem().map_or_else(
        || "subject".to_owned(),
        |s| s.to_string_lossy().into_owned(),
    );

    let opts = RenderOpts::new(size, true);
    let ground = murmuration::render_ground(&features, &opts).expect("the ground renders");

    let census = murmuration::describe(&features, &opts, &Params::SHIPPED);
    println!(
        "{stem}: {} birds, {} springs of {} eligible, {} steps, spacing {:.3}",
        census.birds, census.springs, census.eligible_springs, census.steps, census.spacing
    );
    println!(
        "{:<24} {:>8} {:>8} {:>7} {:>7} {:>7} {:>8} {:>8} {:>8} {:>7}",
        "variant", "depth", "ink%", "core", "conc", "near", "dens", "rms/r0", "M", "F%"
    );

    let mut points: Vec<(String, Params, Look)> = Vec::new();
    // §7.15's freeze window: the blob, the shipped moment, and the lozenge.
    for travel in [0.9, 2.2, 5.0] {
        points.push((
            format!("travel-{travel:.1}"),
            Params {
                travel_radii: travel,
                ..Params::SHIPPED
            },
            Look::SHIPPED,
        ));
    }
    // The "eventually" axis: §7.15's separation sentence was a claim about
    // *time*, and these are the rows that measure it — the shipped freeze
    // against 9× and 18× further, both laws.
    for travel in [20.0, 40.0] {
        for (suffix, separation) in [
            ("", Separation::Pressure),
            ("-direction", Separation::Direction),
        ] {
            points.push((
                format!("long-{travel:.0}{suffix}"),
                Params {
                    travel_radii: travel,
                    separation,
                    ..Params::SHIPPED
                },
                Look::SHIPPED,
            ));
        }
    }
    // …and the axis §7.15's separation paragraph is really about: a regime
    // where the compressive forces exceed `w_sep · max_acc`, which is where the
    // direction law's missing reserve shows.
    for (suffix, separation) in [
        ("", Separation::Pressure),
        ("-direction", Separation::Direction),
    ] {
        points.push((
            format!("driven{suffix}"),
            Params {
                w_coh: 4.0,
                separation,
                ..Params::SHIPPED
            },
            Look::SHIPPED,
        ));
    }
    // §7.15's two named failures, which are this plate's live controls.
    points.push((
        "springs-off".to_owned(),
        Params {
            w_edge: 0.0,
            ..Params::SHIPPED
        },
        Look::SHIPPED,
    ));
    points.push((
        "separation-as-direction".to_owned(),
        Params {
            separation: Separation::Direction,
            ..Params::SHIPPED
        },
        Look::SHIPPED,
    ));
    // The blend space and the absorption it cost, which is where the two
    // changed constants come from.
    points.push((
        "proto-ink-srgb".to_owned(),
        Params::SHIPPED,
        Look::PROTOTYPE_INK,
    ));
    points.push((
        "proto-ink-linear".to_owned(),
        Params::SHIPPED,
        Look::PROTOTYPE_INK_IN_LINEAR_LIGHT,
    ));
    for absorb in [5.5, 8.0, 8.5, 9.0, 9.5, 10.0] {
        points.push((
            format!("absorb-{absorb:.1}"),
            Params::SHIPPED,
            Look {
                absorb,
                ..Look::SHIPPED
            },
        ));
    }
    // The ground's own two switches.
    points.push((
        "lut-quantised".to_owned(),
        Params::SHIPPED,
        Look {
            sky: SkyLook {
                quantised_lut: true,
                ..SkyLook::SHIPPED
            },
            ..Look::SHIPPED
        },
    ));
    points.push((
        "dither-off".to_owned(),
        Params::SHIPPED,
        Look {
            sky: SkyLook {
                dither: false,
                ..SkyLook::SHIPPED
            },
            ..Look::SHIPPED
        },
    ));

    points.retain(|(name, _, _)| name.starts_with(&only));
    for (name, params, look) in points {
        let rendered =
            murmuration::render_tuned(&features, &opts, &params, &look).expect("the plate renders");
        let measured = flatness::measure_plate(&rendered.pixmap, opts, FurnitureMode::None);
        let (depth, ink) = ink_against_ground(&rendered.pixmap, &ground.pixmap, opts);
        let shape = murmuration::shape_of(&features, &params);
        let path = format!("{outdir}/{stem}-{name}.png");
        let metadata =
            exeviz_render::png::PngMetadata::new(&features, &Murmuration, &rendered.caps);
        let encoded = exeviz_render::png::encode(&rendered.pixmap, &metadata).expect("encodes");
        std::fs::write(&path, encoded).expect("writing the render");
        let Flatness {
            median_sigma,
            flat_percent,
            ..
        } = measured;
        println!(
            "{name:<24} {depth:>8.3} {ink:>8.3} {:>7.2} {:>7.3} {:>7.3} {:>8.2} {:>8.3} \
             {median_sigma:>8.3} {flat_percent:>7.2}",
            shape.core_contrast,
            shape.concentration,
            shape.nearest_spacings,
            shape.mean_neighbours,
            shape.rms_radii,
        );
    }
    // The ground itself, so the reader sees what the difference is taken
    // against — and that a sheet with no birds on it measures no ink at all.
    let bare = flatness::measure_plate(&ground.pixmap, opts, FurnitureMode::None);
    let (depth, ink) = ink_against_ground(&ground.pixmap, &ground.pixmap, opts);
    println!(
        "{:<24} {depth:>8.3} {ink:>8.3} {:>7} {:>7} {:>7} {:>8} {:>8} {:>8.3} {:>7.2}",
        "ground", "-", "-", "-", "-", "-", bare.median_sigma, bare.flat_percent
    );
}

/// Ink depth and coverage **against the plate's own ground** (§11.8.1 rule 6).
///
/// Returns `(mean |ΔY| over inked pixels, inked pixels as a percentage of the
/// content region)`, where a pixel is inked when it is at least two sRGB codes
/// of Rec.709 luminance from the same pixel of the ground render.
///
/// Every confound a modal-background estimate would carry — the gradient, the
/// glow, the dither — is present in *both* images at the same pixel, so it
/// cancels exactly rather than approximately.
fn ink_against_ground(
    plate: &tiny_skia::Pixmap,
    ground: &tiny_skia::Pixmap,
    opts: RenderOpts,
) -> (f64, f64) {
    let rect = exeviz_render::canvas::Layout::new(opts).content_rect(FurnitureMode::None);
    let (x0, y0, width, height) = rect.pixels(opts.size);
    let luma = |pixmap: &tiny_skia::Pixmap, x: u32, y: u32| -> f64 {
        let pixel = pixmap.pixels()[(y * opts.size + x) as usize].demultiply();
        0.2126 * f64::from(pixel.red())
            + 0.7152 * f64::from(pixel.green())
            + 0.0722 * f64::from(pixel.blue())
    };
    let mut sum = 0.0;
    let mut inked = 0_u64;
    let mut counted = 0_u64;
    for y in y0..y0 + height {
        for x in x0..x0 + width {
            let delta = (luma(plate, x, y) - luma(ground, x, y)).abs();
            counted += 1;
            if delta >= 2.0 {
                inked += 1;
                sum += delta;
            }
        }
    }
    if inked == 0 {
        #[allow(clippy::cast_precision_loss)]
        return (0.0, 0.0);
    }
    #[allow(clippy::cast_precision_loss)]
    (sum / inked as f64, 100.0 * inked as f64 / counted as f64)
}
