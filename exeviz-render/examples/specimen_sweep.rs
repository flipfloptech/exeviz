//! §7.5's acceptance condition, as a program: **the rendered sweep that
//! settled the specimen plate's four provisional constants.**
//!
//! > The PR's acceptance is a rendered sweep of three head fractions (20%,
//! > 12%, 8%) at matched ink, the middle one chosen unless a render says
//! > otherwise, and whatever it lands on is what freezes.
//!
//! The sweep ran, §7.5 now carries what it found, and this is the program that
//! reproduces it — **including the rejected head-size reading**, which is a
//! `Tuning` field precisely so that the rows §7.5 quotes for it can be
//! re-rendered rather than believed (review C3).
//!
//! This is the driver. It takes a **sidecar**, not a binary — invariant B1
//! (§2.2) keeps this crate away from the input file, and a sidecar is what
//! `exeviz features <binary> --out x.json` writes — and renders one PNG per
//! point of the grid, printing the measurements each point is judged on:
//!
//! ```text
//! exeviz features /usr/bin/ls --out /tmp/ls.json
//! cargo run --example specimen_sweep -- /tmp/ls.json /tmp/sweep 2048
//! ```
//!
//! # What is measured, and why these statistics
//!
//! * `ink%` — the fraction of content-region pixels at least two sRGB codes
//!   from the paper's modal colour. This is what "**at matched ink**" means,
//!   and it is the number the head-size rule is *derived* to hold constant, so
//!   a fraction sweep that moves it is a sweep that changed two things.
//! * `M` / `F%` — §11.11.1's flatness pair, so a variant that trades detail
//!   for ground is visible rather than argued about.
//! * `darts` / `kept` / `min sep` — the collision constraint's own geometry.
//!   §11.8.1 rule 6 is why these are here rather than an image statistic on the
//!   heads: a rendered saturation number is a statistic of *everything* in the
//!   head disc — neighbouring stems, barbs, the mirror half — and any process
//!   that adds structure at the filament's scale improves it without opening a
//!   single head. The separation is a distance between placed marks and does
//!   not move under anything drawn on top of it.
//!
//! Writing files is the *example's* job, not the library's: nothing in
//! `exeviz-render` touches the filesystem (B1).

use exeviz_core::features::Features;
use exeviz_render::flatness::{self, Flatness};
use exeviz_render::plate::{FurnitureMode, RenderOpts};
use exeviz_render::plates::specimen::{self, HeadSize, Tuning};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(sidecar), Some(outdir)) = (args.first(), args.get(1)) else {
        eprintln!("usage: specimen_sweep <sidecar.json> <outdir> [size]");
        std::process::exit(2);
    };
    let size: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(2048);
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
    println!(
        "{:<26} {:>6} {:>7} {:>7} {:>7} {:>8} {:>8} {:>7} {:>7}",
        "variant", "flower", "kept", "thrown", "gauge", "ink%", "M", "F%", "minsep"
    );

    let mut points: Vec<(String, Tuning)> = Vec::new();
    // §7.5's own sweep: three head fractions at matched ink.
    for fraction in [0.20, 0.12, 0.08] {
        points.push((
            format!("head-{:.0}pc", fraction * 100.0),
            Tuning {
                head_fraction: fraction,
                ..Tuning::SHIPPED
            },
        ));
    }
    // The harmonic amplitude: the prototype's, §7.5's doubling, and one past it.
    for harmonic in [0.44, 0.88, 1.32] {
        points.push((
            format!("harm-{harmonic:.2}"),
            Tuning {
                harmonic,
                ..Tuning::SHIPPED
            },
        ));
    }
    // The collision constraint: the count and the rejection distance.
    for darts in [16, 32, 64] {
        for separation in [0.60, 0.30, 0.18, 0.09] {
            points.push((
                format!("dart-{darts}-sep-{separation:.2}"),
                Tuning {
                    darts,
                    separation,
                    ..Tuning::SHIPPED
                },
            ));
        }
    }
    // The head-size reading, over the same three fractions: §7.5's "up in
    // proportion" has two readings and only the rendered ink separates them.
    for fraction in [0.20, 0.12, 0.08] {
        points.push((
            format!("length-{:.0}pc", fraction * 100.0),
            Tuning {
                head_fraction: fraction,
                head_size: HeadSize::Length,
                ..Tuning::SHIPPED
            },
        ));
    }
    // …and the prototype, which is the control every row is read against.
    points.push(("prototype".to_owned(), Tuning::PROTOTYPE));

    for (name, tuning) in points {
        let census = specimen::describe(&features, &opts, tuning);
        let rendered = specimen::render_tuned(&features, &opts, tuning).expect("it renders");
        let measured = flatness::measure_plate(&rendered.pixmap, opts, FurnitureMode::Integral);
        let ink = ink_fraction(&rendered.pixmap, opts);
        let path = format!("{outdir}/{stem}-{name}.png");
        let metadata =
            exeviz_render::png::PngMetadata::new(&features, &specimen::Specimen, &rendered.caps);
        let encoded = exeviz_render::png::encode(&rendered.pixmap, &metadata).expect("encodes");
        std::fs::write(&path, encoded).expect("writing the render");
        let Flatness {
            median_sigma,
            flat_percent,
            ..
        } = measured;
        println!(
            "{name:<26} {:>6} {:>7} {:>7} {:>7.1} {ink:>8.3} {median_sigma:>8.3} \
             {flat_percent:>7.2} {:>7.2}",
            census.flowering,
            census.filaments,
            census.thrown,
            census.gauge,
            min_separation_gauges(&features, &opts, tuning),
        );
    }
}

/// The percentage of content-region pixels carrying ink — "matched ink",
/// measured, and measured **against a local ground**.
///
/// The first form of this statistic compared every pixel against the region's
/// *modal* luminance and read 72–77% on every variant, which is not the ink:
/// it is the paper. Both of this plate's uniform ground textures move a pixel
/// by more than two codes — the ±2% grain by about four, and the vignette by
/// up to thirty-seven at the corners — so a global threshold counts the whole
/// sheet. That is §11.8.1 rule 6 from the other side: a statistic on a
/// rendered image is a statistic of everything in it, and here the confound
/// was not covering the signal but *drowning* it.
///
/// The repair is a **per-block ground**: the 95th percentile of each 32-pixel
/// block, which tracks the vignette and the mottle exactly because they are
/// smooth at that scale, with a threshold well outside the grain. A block that
/// is entirely ink reports its own ink as ground and under-counts, which is
/// the honest failure direction for a "how much ink" question and is why the
/// heads' own saturation is judged by the geometric statistic instead.
fn ink_fraction(pixmap: &tiny_skia::Pixmap, opts: RenderOpts) -> f64 {
    let rect = exeviz_render::canvas::Layout::new(opts).content_rect(FurnitureMode::Integral);
    let (x0, y0, width, height) = rect.pixels(opts.size);
    let pixels = pixmap.pixels();
    let luma = |x: u32, y: u32| -> f64 {
        let p = pixels[(y * opts.size + x) as usize].demultiply();
        0.2126 * f64::from(p.red()) + 0.7152 * f64::from(p.green()) + 0.0722 * f64::from(p.blue())
    };
    const BLOCK: u32 = 32;
    const MARGIN: f64 = 18.0;
    let mut inked = 0_u64;
    let mut counted = 0_u64;
    let mut by = y0;
    while by + BLOCK <= y0 + height {
        let mut bx = x0;
        while bx + BLOCK <= x0 + width {
            let mut block: Vec<f64> = Vec::with_capacity((BLOCK * BLOCK) as usize);
            for y in by..by + BLOCK {
                for x in bx..bx + BLOCK {
                    block.push(luma(x, y));
                }
            }
            block.sort_by(|a, b| a.partial_cmp(b).expect("finite luminance"));
            let ground = block[(block.len() * 95) / 100];
            inked += block
                .iter()
                .filter(|value| **value < ground - MARGIN)
                .count() as u64;
            counted += block.len() as u64;
            bx += BLOCK;
        }
        by += BLOCK;
    }
    100.0 * (inked as f64) / (counted.max(1) as f64)
}

/// The smallest distance between two accepted darts on any head, in gauge
/// units — the collision constraint's own geometry, which no amount of ink
/// drawn on top of it can improve (§11.8.1 rule 6).
fn min_separation_gauges(features: &Features, opts: &RenderOpts, tuning: Tuning) -> f64 {
    specimen::min_dart_separation(features, opts, tuning)
}
