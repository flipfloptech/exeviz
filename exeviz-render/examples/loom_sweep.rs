//! §7.9's parameter rectangle, as a program: **the rendered sweep behind the
//! loom plate's four named failures and its two instruments.**
//!
//! This is the driver. It takes a **sidecar**, not a binary — invariant B1
//! (§2.2) keeps this crate away from the input file — and renders one PNG per
//! point of the grid, printing the measurements each point is judged on:
//!
//! ```text
//! exeviz features /usr/bin/ls --out /tmp/ls.json
//! cargo run --release --example loom_sweep -- /tmp/ls.json /tmp/sweep 2048
//! ```
//!
//! A fourth argument filters the grid by name prefix, so one row can be
//! re-measured without paying for the others.
//!
//! # What is measured, and why these statistics
//!
//! * `float` — the mean length, in warp ends, of a run of ends bound the same
//!   way at a pattern pick. This is the **figure**: a block tie-up with pair
//!   threading lifts a whole block together, so the figure is long runs, and
//!   an unbalanced rise splits every pair and collapses it. It is measured on
//!   the *draft*, not on the picture, so no amount of shading can move it
//!   (§11.8.1 rule 6).
//! * `jump` — the largest ring distance between consecutive threading blocks.
//!   One is a staircase; anything more is tartan.
//! * `runs` — how many distinct threading blocks the warp uses, and `long` the
//!   longest run of one block: the pair that says whether the warp collapsed.
//! * `2cyc` — the fraction of the treadling that is a period-2 alternation.
//!   `1,2,1,2` reads 1.00.
//! * `ink%` / `depth` — §11.11.5's ink pair, against this plate's own
//!   `Plate::ground`, so the yarn shading, the vignette and the fibre noise
//!   cancel exactly rather than being estimated.
//! * `M` / `F%` — §11.11.1's flatness pair.
//!
//! Writing files is the *example's* job, not the library's: nothing in
//! `exeviz-render` touches the filesystem (B1).

use exeviz_core::features::Features;
use exeviz_render::flatness::{self, Flatness, Ink};
use exeviz_render::plate::{FurnitureMode, Plate, RenderOpts};
use exeviz_render::plates::loom::draft::{AdvanceRule, Cloth, Draft, PickKind, RiseRule, Rules};
use exeviz_render::plates::loom::{self, Loom};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(sidecar), Some(outdir)) = (args.first(), args.get(1)) else {
        eprintln!("usage: loom_sweep <sidecar.json> <outdir> [size] [name-prefix]");
        std::process::exit(2);
    };
    let size: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(2048);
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
    let census = loom::describe(&features, &opts, Rules::SHIPPED).expect("a draft");
    println!(
        "{stem}: {} ends, {} picks ({} pattern), zone {}, {} shafts rise {} advance {} — {} | lot: {} | {} functions, {} faults | caps: {:?}",
        census.ends,
        census.picks,
        census.pattern_picks,
        census.zone,
        census.tieup.shafts,
        census.tieup.rise,
        census.tieup.advance,
        census.structure,
        census.lot,
        census.functions,
        census.faults,
        census.caps().names(),
    );

    let ground = Loom
        .ground(&features, &opts)
        .expect("the ground renders")
        .pixmap;
    if only.is_empty() {
        write(outdir, &format!("{stem}-ground"), &ground, &features);
    }

    let bare = flatness::measure_plate(&ground, opts, FurnitureMode::None);
    println!(
        "ground: M {:.3} F {:.2} over {} blocks",
        bare.median_sigma, bare.flat_percent, bare.blocks
    );

    println!(
        "{:<22} {:>5} {:>6} {:>6} {:>6} {:>5} {:>5} {:>5} {:>5} {:>5} {:>9} {:>8} {:>8} {:>7}",
        "variant",
        "mnrty",
        "solid",
        "wpflt",
        "wfflt",
        "jump",
        "blks",
        "long",
        "trdl",
        "2cyc",
        "ink%",
        "depth",
        "M",
        "F%"
    );

    let grid: Vec<(&str, Rules)> = vec![
        ("shipped", Rules::SHIPPED),
        ("unbalanced-rise", Rules::UNBALANCED_RISE),
        (
            "rise-1",
            Rules {
                rise: RiseRule::Fixed(1),
                ..Rules::SHIPPED
            },
        ),
        ("advance-3", Rules::SHARED_FACTOR_ADVANCE),
        (
            "advance-2",
            Rules {
                advance: AdvanceRule::Fixed(2),
                ..Rules::SHIPPED
            },
        ),
        ("jumping-blocks", Rules::JUMPING_BLOCKS),
        ("merged-runs", Rules::MERGED_RUNS),
        ("argmax-treadling", Rules::ARGMAX_TREADLING),
        ("threshold-entropy", Rules::THRESHOLD_ENTROPY),
    ];

    for (name, rules) in grid {
        if !name.starts_with(&only) {
            continue;
        }
        let draft = loom::draft_of(&features, &opts, rules, Cloth::Figured).expect("a draft");
        let stats = DraftStats::of(&draft);
        let pixmap = loom::render_tuned(&features, &opts, rules)
            .expect("the plate renders")
            .pixmap;
        let ink = flatness::measure_ink_plate(&pixmap, &ground, opts, FurnitureMode::None);
        let flat = flatness::measure_plate(&pixmap, opts, FurnitureMode::None);
        report(name, &stats, ink, flat);
        write(outdir, &format!("{stem}-{name}"), &pixmap, &features);
    }
}

/// What a draft measures, before anything is shaded.
struct DraftStats {
    minority: f64,
    solid: f64,
    warp_float: f64,
    weft_float: f64,
    jump: u8,
    blocks: usize,
    longest: usize,
    treadles: usize,
    two_cycle: f64,
}

impl DraftStats {
    fn of(draft: &Draft) -> Self {
        let (solid, warp_float, weft_float, minority) = figure_stats(draft);
        DraftStats {
            minority,
            solid,
            warp_float,
            weft_float,
            jump: largest_jump(&draft.zone_blocks, draft.tieup.shafts),
            blocks: distinct_blocks(&draft.zone_blocks),
            longest: longest_run(&draft.zone_blocks),
            treadles: distinct_blocks(&draft.group_treadles),
            two_cycle: two_cycle_fraction(&draft.group_treadles),
        }
    }
}

fn report(name: &str, stats: &DraftStats, ink: Ink, flat: Flatness) {
    println!(
        "{:<22} {:>5.3} {:>6.3} {:>6.2} {:>6.2} {:>5} {:>5} {:>5} {:>5} {:>5.2} {:>9.4} {:>8.3} {:>8.3} {:>7.2}",
        name,
        stats.minority,
        stats.solid,
        stats.warp_float,
        stats.weft_float,
        stats.jump,
        stats.blocks,
        stats.longest,
        stats.treadles,
        stats.two_cycle,
        ink.coverage,
        ink.depth,
        flat.median_sigma,
        flat.flat_percent
    );
}

/// **The figure**, measured on the binding matrix over pattern picks and
/// non-selvedge ends: the fraction of interior cells whose four neighbours are
/// all bound the same way, and the mean run length down each axis.
///
/// `solid` is the one that sees an unbalanced rise: a block tie-up with pair
/// threading lifts a whole block over a whole treadled run, so the figure is
/// solid areas, and a rise that splits the pairs turns it into an even tweed
/// whose per-row run length is barely changed.
fn figure_stats(draft: &Draft) -> (f64, f64, f64, f64) {
    let ends: Vec<usize> = (0..draft.warp.len())
        .filter(|&i| !draft.warp[i].selvedge)
        .collect();
    let picks: Vec<usize> = (0..draft.weft.len())
        .filter(|&j| matches!(draft.weft[j].kind, PickKind::Pattern(_)))
        .collect();
    if ends.len() < 3 || picks.len() < 3 {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let grid: Vec<Vec<bool>> = picks
        .iter()
        .map(|&j| ends.iter().map(|&i| draft.over(i, j)).collect())
        .collect();

    let mut solid = 0_u64;
    let mut cells = 0_u64;
    for row in 1..grid.len() - 1 {
        for column in 1..ends.len() - 1 {
            let here = grid[row][column];
            cells += 1;
            if grid[row][column - 1] == here
                && grid[row][column + 1] == here
                && grid[row - 1][column] == here
                && grid[row + 1][column] == here
            {
                solid += 1;
            }
        }
    }

    let mut weft_runs = 0_u64;
    for row in &grid {
        let mut previous = None;
        for &value in row {
            if previous != Some(value) {
                weft_runs += 1;
            }
            previous = Some(value);
        }
    }
    let mut warp_runs = 0_u64;
    for column in 0..ends.len() {
        let mut previous = None;
        for row in &grid {
            if previous != Some(row[column]) {
                warp_runs += 1;
            }
            previous = Some(row[column]);
        }
    }
    let total = (grid.len() * ends.len()) as f64;
    let over = grid
        .iter()
        .map(|row| row.iter().filter(|&&value| value).count() as f64)
        .sum::<f64>();
    (
        solid as f64 / cells.max(1) as f64,
        total / warp_runs.max(1) as f64,
        total / weft_runs.max(1) as f64,
        (over / total).min(1.0 - over / total),
    )
}

fn largest_jump(blocks: &[u8], shafts: u8) -> u8 {
    let ring = i32::from(shafts.max(1));
    let mut worst = 0_i32;
    for pair in blocks.windows(2) {
        let delta = (i32::from(pair[1]) - i32::from(pair[0]) + ring) % ring;
        worst = worst.max(delta.min(ring - delta));
    }
    worst as u8
}

fn distinct_blocks(blocks: &[u8]) -> usize {
    let mut seen: Vec<u8> = Vec::new();
    for &block in blocks {
        if !seen.contains(&block) {
            seen.push(block);
        }
    }
    seen.len()
}

fn longest_run(blocks: &[u8]) -> usize {
    let mut best = 0;
    let mut run = 0;
    let mut previous = None;
    for &block in blocks {
        if previous == Some(block) {
            run += 1;
        } else {
            run = 1;
        }
        previous = Some(block);
        best = best.max(run);
    }
    best
}

/// The fraction of a treadling that is a period-2 alternation: `t[i] ==
/// t[i+2] != t[i+1]`. The first version of this plate read 1.00.
fn two_cycle_fraction(treadling: &[u8]) -> f64 {
    if treadling.len() < 3 {
        return 0.0;
    }
    let hits = treadling
        .windows(3)
        .filter(|w| w[0] == w[2] && w[0] != w[1])
        .count();
    hits as f64 / (treadling.len() - 2) as f64
}

fn write(dir: &str, name: &str, pixmap: &exeviz_render::Pixmap, features: &Features) {
    let path = std::path::Path::new(dir).join(format!("{name}.png"));
    let metadata = exeviz_render::png::PngMetadata::new(features, &Loom, &Default::default());
    let encoded = exeviz_render::png::encode(pixmap, &metadata).expect("encodes");
    std::fs::write(&path, encoded).expect("writing a PNG");
}
