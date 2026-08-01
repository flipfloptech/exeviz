//! §7.12's four named failures, as a program: **the rendered sweep behind the
//! marbling plate's quality rules and its two instruments.**
//!
//! This is the driver. It takes a **sidecar**, not a binary — invariant B1
//! (§2.2) keeps this crate away from the input file — and renders one PNG per
//! point of the grid, printing the measurements each point is judged on:
//!
//! ```text
//! exeviz features /usr/bin/ls --out /tmp/ls.json
//! cargo run --release --example marbling_sweep -- /tmp/ls.json /tmp/sweep 512
//! ```
//!
//! A fourth argument filters the grid by name prefix, so one row can be
//! re-measured without paying for the others.
//!
//! # What is measured, and why these statistics
//!
//! * `elong` — the median principal-axis ratio of a pigment region, measured
//!   on the **drop-id field** rather than on the picture
//!   ([`veins`](exeviz_render::plates::marbling::veins)). A round drop reads
//!   1; a vein reads several. This is §7.12's "confetti, not marbling" as a
//!   number, and no amount of colour, grain or antialiasing can move it.
//! * `edges` — the fraction of adjacent pixel pairs whose *dyes* differ: how
//!   interleaved the throw is, which is what decides whether the comb has
//!   anything to comb through.
//! * `bare` — the fraction of the sheet no drop reached.
//! * `M` / `F%` — §11.11.1's flatness pair.
//! * `ink%` / `depth` — §11.11.5's ink pair, against this plate's own
//!   `Plate::ground`, so the size's colour and the ±1.6% grain cancel exactly
//!   rather than being estimated.
//!
//! Writing files is the *example's* job, not the library's: nothing in
//! `exeviz-render` touches the filesystem (B1).

use exeviz_core::features::{ByteClass, Features};
use exeviz_render::flatness::{self, Flatness, Ink};
use exeviz_render::plate::{FurnitureMode, Plate, RenderOpts};
use exeviz_render::plates::marbling::score::{self, Rules};
use exeviz_render::plates::marbling::veins::Veins;
use exeviz_render::plates::marbling::{self, Marbling, Sheet};
use exeviz_render::png;

/// Grid the geometry statistics are measured on.
const GRID: usize = 192;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(sidecar), Some(outdir)) = (args.first(), args.get(1)) else {
        eprintln!("usage: marbling_sweep <sidecar.json> <outdir> [size] [name-prefix]");
        std::process::exit(2);
    };
    let size: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(512);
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

    let census = marbling::describe(&features, Rules::SHIPPED).expect("a bath");
    println!(
        "{stem}: {} drops ({} ground over {} regions) · {} gestures · {} nodes ({}) | box {} (mean entropy {}) converging on {} | comb pitch {:.5} λ {:.5} vs median radius {:.5} | gel-git {:?}",
        census.drops,
        census.ground_drops,
        census.regions,
        census.gestures,
        census.walk_nodes,
        census.tier.name(),
        census.dye_box,
        census.mean_entropy,
        census.dominant_dye,
        census.comb_pitch,
        census.comb_lambda,
        census.median_radius,
        census
            .gel_git
            .iter()
            .map(|a| format!("{a:.3}"))
            .collect::<Vec<_>>(),
    );

    // The class shares the shuffle is supposed to restore (§7.12 rule 2).
    let bytes = score::class_bytes(&features);
    let total: u64 = bytes.iter().sum::<u64>().max(1);

    let opts = RenderOpts::new(size, true);
    let ground = Marbling.ground(&features, &opts).expect("a ground").pixmap;

    println!(
        "{:<14} {:>7} {:>7} {:>6} {:>8} {:>7} {:>9} {:>8}  png",
        "variant", "elong", "edges", "bare", "M", "F%", "ink%", "depth"
    );
    for (name, rules) in variants() {
        if !name.starts_with(&only) {
            continue;
        }
        let bath = marbling::bath_of(&features, rules, Sheet::Marbled).expect("a bath");
        let veins = Veins::measure(&bath, GRID);
        let drawn = marbling::render_tuned(&features, &opts, rules)
            .expect("a render")
            .pixmap;
        let flat: Flatness = flatness::measure_plate(&drawn, opts, FurnitureMode::None);
        let ink: Ink = flatness::measure_ink_plate(&drawn, &ground, opts, FurnitureMode::None);
        let file = format!("{outdir}/{stem}-{name}.png");
        let metadata = png::PngMetadata::new(&features, &Marbling, &Default::default());
        std::fs::write(&file, png::encode(&drawn, &metadata).expect("encode")).expect("write");
        println!(
            "{name:<14} {:>7.3} {:>7.4} {:>6.3} {:>8.3} {:>7.2} {:>9.4} {:>8.3}  {file}",
            veins.elongation,
            veins.dye_edges,
            veins.bare,
            flat.median_sigma,
            flat.flat_percent,
            ink.coverage,
            ink.depth,
        );
        // §7.12 rule 2: "shuffling the throw order restores every class to its
        // byte share of the visible area" — every class with more than 2% of
        // the bytes, seen against its share of them.
        #[allow(clippy::cast_precision_loss)]
        let table: Vec<String> = ByteClass::ALL
            .iter()
            .filter_map(|class| {
                let share = bytes[class.index()] as f64 / total as f64;
                (share > 0.02).then(|| {
                    format!(
                        "{} {:.3}/{:.3}",
                        class.name(),
                        veins.share_of(*class),
                        share
                    )
                })
            })
            .collect();
        let largest = veins
            .class_share
            .iter()
            .copied()
            .fold(0.0_f64, f64::max)
            .max(veins.dye_share.iter().copied().fold(0.0_f64, f64::max));
        println!(
            "    seen/bytes: {}  | largest share {largest:.3}",
            table.join("  ")
        );
    }

    // The ground itself, for the eye.
    let file = format!("{outdir}/{stem}-ground.png");
    let metadata = png::PngMetadata::new(&features, &Marbling, &Default::default());
    std::fs::write(&file, png::encode(&ground, &metadata).expect("encode")).expect("write");
    let flat = flatness::measure_plate(&ground, opts, FurnitureMode::None);
    println!(
        "{:<14} {:>7} {:>7} {:>6} {:>8.3} {:>7.2} {:>9} {:>8}  {file}",
        "ground", "-", "-", "1.000", flat.median_sigma, flat.flat_percent, "-", "-"
    );
}

/// The grid: the shipped sheet, §7.12's four named failures, and the two
/// truncations "nineteen gestures, always" is a claim against.
fn variants() -> Vec<(&'static str, Rules)> {
    vec![
        ("shipped", Rules::SHIPPED),
        ("territories", Rules::TERRITORIES),
        ("file-order", Rules::FILE_ORDER),
        ("weak-rake", Rules::WEAK_RAKE),
        ("coarse-comb", Rules::COARSE_COMB),
        ("no-gestures", Rules::NO_GESTURES),
        (
            "five-gestures",
            Rules {
                gesture_budget: 5,
                ..Rules::SHIPPED
            },
        ),
        (
            "ten-gestures",
            Rules {
                gesture_budget: 10,
                ..Rules::SHIPPED
            },
        ),
        (
            "two-passes",
            Rules {
                gesture_budget: 31,
                combing_passes: 2,
                ..Rules::SHIPPED
            },
        ),
        (
            "four-passes",
            Rules {
                gesture_budget: 55,
                combing_passes: 4,
                ..Rules::SHIPPED
            },
        ),
    ]
}
