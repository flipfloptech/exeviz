//! **The measurements behind the score plate's claims** (design §7.13, §13,
//! §11.11).
//!
//! Reads one sidecar and prints the numbers §7.13's and §13's own sentences
//! are made of, then writes the page, its [`Sheet::Ruled`] ground, the
//! [`Sheet::Blank`] ground it rejected, and the two rejected rules of §13.3 —
//! so each can be looked at as well as measured.
//!
//! ```text
//! cargo run --release --example score_sweep -- /tmp/ls.json /tmp/sweep 2048
//! ```
//!
//! The dogfood subjects (`/usr/bin/ls`, `kernel32.dll`, `/usr/bin/bat`) are
//! not committed and are not the same file on two machines, so the claims that
//! are *about* them are measured here and quoted in the plate's module
//! documentation; the claims that are about the **mechanism** are asserted in
//! `score_corpus` over the committed corpus instead (§11.8.1 rule 4).
//!
//! Writing files is the *example's* job, not the library's: nothing in
//! `exeviz-render` touches the filesystem (B1).

use exeviz_core::features::Features;
use exeviz_render::flatness;
use exeviz_render::plate::{FurnitureMode, Plate, RenderOpts};
use exeviz_render::plates::score::{self, engrave_sheet, ScorePlate, Sheet};
use exeviz_render::png;
use exeviz_render::score::build::{BuildPort, ChordRule, Clock};
use exeviz_render::score::model::midi_pitch;
use exeviz_render::score::{build, Orchestration, Score, Treatment};

const MODE: FurnitureMode = FurnitureMode::Integral;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(sidecar), Some(outdir)) = (args.first(), args.get(1)) else {
        eprintln!("usage: score_sweep <sidecar.json> <outdir> [size]");
        std::process::exit(2);
    };
    let size: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(512);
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
    let page = engrave_sheet(&features, &opts, Sheet::Page).expect("a page");
    let ruled = engrave_sheet(&features, &opts, Sheet::Ruled).expect("a ground");
    let blank = engrave_sheet(&features, &opts, Sheet::Blank).expect("a blank leaf");
    let model = &page.score;

    println!("== {stem} at {size}² ==");
    println!(
        "staves {}  systems {}  bars/system {}  bars {}  {}/4  key {}  {} = {}  {:.1} s",
        model.staves.len(),
        model.systems,
        model.bars_per_system,
        model.bars.len(),
        model.beats,
        model.key,
        model.tempo_name,
        model.bpm,
        model.seconds()
    );
    println!(
        "noteheads {}  caps {:?}",
        page.drawn.len(),
        page.caps.names()
    );
    for stave in &model.staves {
        print!(
            "  {} ({}) program {}{}",
            stave.name,
            stave.abbrev,
            stave.program,
            if stave.bass { " bass" } else { "" }
        );
    }
    println!();

    // §7.13's sparse claim: how many of the opening bars sound only in the
    // bottom staves, under the shipped instruction clock and under the address
    // axis §13.3 rejected.
    for (name, port) in [
        ("instructions", BuildPort::SHIPPED),
        (
            "address",
            BuildPort {
                clock: Clock::Address,
                ..BuildPort::SHIPPED
            },
        ),
    ] {
        let built = build::build_ported(
            &features,
            Treatment::Modal,
            Orchestration::default_for(Treatment::Modal),
            port,
        );
        println!(
            "clock {name:>12}: thin opening = {} bars  (of {} bars, \
             {} notes)  silent staves per bar {}",
            thin_opening(&built.score),
            built.score.bars.len(),
            note_count(&built.score),
            silence_profile(&built.score)
        );
        println!("    sounding {}", sounding_profile(&built.score));
    }

    // §13.3's "chosen by lift, not by dominance": the share of notes on the
    // three commonest pitch classes, and how many distinct triads the piece
    // visits.
    for (name, port) in [
        ("lift", BuildPort::SHIPPED),
        (
            "dominance",
            BuildPort {
                chord: ChordRule::Dominance,
                ..BuildPort::SHIPPED
            },
        ),
    ] {
        let built = build::build_ported(
            &features,
            Treatment::Modal,
            Orchestration::default_for(Treatment::Modal),
            port,
        );
        let (share, classes) = pitch_class_concentration(&built.score);
        println!(
            "chord {name:>10}: top three pitch classes hold {share:5.1}% of the notes, \
             {classes} classes used"
        );
    }

    // §13.3's treatment table, measured on this subject.
    for treatment in Treatment::ALL {
        let score = build::build(&features, treatment);
        let (harsh, total) = harsh_share(&score);
        #[allow(clippy::cast_precision_loss)]
        let percent = if total == 0 {
            0.0
        } else {
            100.0 * harsh as f64 / total as f64
        };
        println!(
            "{:>9}: {:5} notes  {:5.2} notes/s  {percent:5.2}% harsh of {total} simultaneities",
            treatment.name(),
            note_count(&score),
            density(&score)
        );
    }

    // §11.11's four frozen numbers, for the page against both candidate
    // grounds.
    let flat_page = flatness::measure_plate(&page.pixmap, opts, MODE);
    let flat_ruled = flatness::measure_plate(&ruled.pixmap, opts, MODE);
    let flat_blank = flatness::measure_plate(&blank.pixmap, opts, MODE);
    let ink_ruled = flatness::measure_ink_plate(&page.pixmap, &ruled.pixmap, opts, MODE);
    let ink_blank = flatness::measure_ink_plate(&page.pixmap, &blank.pixmap, opts, MODE);
    println!(
        "page      M {:8.3}  F {:6.2}",
        flat_page.median_sigma, flat_page.flat_percent
    );
    println!(
        "ruled     M {:8.3}  F {:6.2}   ink% {:8.4}  depth {:8.3}",
        flat_ruled.median_sigma, flat_ruled.flat_percent, ink_ruled.coverage, ink_ruled.depth
    );
    println!(
        "blank     M {:8.3}  F {:6.2}   ink% {:8.4}  depth {:8.3}",
        flat_blank.median_sigma, flat_blank.flat_percent, ink_blank.coverage, ink_blank.depth
    );

    for (name, pixmap) in [
        ("page", &page.pixmap),
        ("ground", &ruled.pixmap),
        ("blank", &blank.pixmap),
    ] {
        let metadata = png::PngMetadata::new(&features, &ScorePlate, &page.caps);
        let bytes = png::encode(pixmap, &metadata).expect("an encode");
        let path = format!("{outdir}/{stem}-{name}.png");
        std::fs::write(&path, bytes).expect("a write");
        println!("wrote {path}");
    }
    // The plate's own render path, for the gallery.
    let rendered = ScorePlate.render(&features, &opts).expect("a render");
    let metadata = png::PngMetadata::new(&features, &ScorePlate, &rendered.caps);
    let bytes = png::encode(&rendered.pixmap, &metadata).expect("an encode");
    let path = format!("{outdir}/{stem}-{}.png", score::ID);
    std::fs::write(&path, bytes).expect("a write");
    println!("wrote {path}");
}

#[allow(clippy::cast_precision_loss)]
fn density(score: &Score) -> f64 {
    note_count(score) as f64 / score.seconds().max(0.001)
}

fn note_count(score: &Score) -> usize {
    score
        .bars
        .iter()
        .flat_map(|bar| bar.voices.iter())
        .flat_map(|voice| voice.events.iter())
        .map(|event| event.pitches.len())
        .sum()
}

/// How many staves are silent in each of the first ten bars — the profile
/// §7.13's "three bars of basses alone" is a claim about.
fn silence_profile(score: &Score) -> String {
    score
        .bars
        .iter()
        .take(10)
        .map(|bar| {
            let silent = bar
                .voices
                .iter()
                .filter(|voice| voice.events.iter().all(|event| event.is_rest()))
                .count();
            format!("{silent}/{}", bar.voices.len())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// **Which** staves rest in each of the first ten bars, by index and name.
///
/// A count cannot answer "the basses alone" and this is why the instrument
/// exists: PR 24 wrote a claim about stave *identity* and measured it with a
/// tool that could only count, so the claim could not have been falsified by
/// the thing that was supposed to check it. Review falsified it by eye on the
/// proof (§11.8.1 rule 1's instrument clause).
fn sounding_profile(score: &Score) -> String {
    score
        .bars
        .iter()
        .take(10)
        .enumerate()
        .map(|(index, bar)| {
            let sounding: Vec<String> = bar
                .voices
                .iter()
                .enumerate()
                .filter(|(_, voice)| voice.events.iter().any(|event| !event.is_rest()))
                .map(|(stave, _)| {
                    score
                        .staves
                        .get(stave)
                        .map_or_else(|| stave.to_string(), |spec| spec.abbrev.clone())
                })
                .collect();
            format!("b{}: {}", index + 1, sounding.join("+"))
        })
        .collect::<Vec<_>>()
        .join("  |  ")
}

/// Leading bars in which at least half the staves rest — the "blank band"
/// §7.13's sparse-subject line and §13.3's instruction clock are both about.
fn thin_opening(score: &Score) -> usize {
    score
        .bars
        .iter()
        .take_while(|bar| {
            let silent = bar
                .voices
                .iter()
                .filter(|voice| voice.events.iter().all(|event| event.is_rest()))
                .count();
            silent * 2 >= bar.voices.len()
        })
        .count()
}

/// The share of notes on the three commonest pitch classes, and how many
/// classes the piece uses at all.
fn pitch_class_concentration(score: &Score) -> (f64, usize) {
    let mut classes = [0_usize; 12];
    let mut total = 0_usize;
    for bar in &score.bars {
        for (stave, voice) in bar.voices.iter().enumerate() {
            let Some(spec) = score.staves.get(stave) else {
                continue;
            };
            for event in &voice.events {
                for &position in &event.pitches {
                    let accidental = match event.accidental {
                        Some((at, kind)) if at == position => Some(kind),
                        _ => None,
                    };
                    let pitch = midi_pitch(spec, position, score.key, accidental);
                    classes[usize::from(pitch % 12)] += 1;
                    total += 1;
                }
            }
        }
    }
    let used = classes.iter().filter(|&&count| count > 0).count();
    classes.sort_unstable();
    let top: usize = classes.iter().rev().take(3).sum();
    #[allow(clippy::cast_precision_loss)]
    let share = if total == 0 {
        0.0
    } else {
        100.0 * top as f64 / total as f64
    };
    (share, used)
}

/// Simultaneous pairs a semitone or a tritone apart, and the total.
fn harsh_share(score: &Score) -> (usize, usize) {
    let mut harsh = 0;
    let mut total = 0;
    for bar in &score.bars {
        for tick in 0..score.bar_ticks() {
            let mut sounding: Vec<u8> = Vec::new();
            for (stave, voice) in bar.voices.iter().enumerate() {
                let Some(spec) = score.staves.get(stave) else {
                    continue;
                };
                for event in &voice.events {
                    if event.onset != tick {
                        continue;
                    }
                    for &position in &event.pitches {
                        let accidental = match event.accidental {
                            Some((at, kind)) if at == position => Some(kind),
                            _ => None,
                        };
                        sounding.push(midi_pitch(spec, position, score.key, accidental));
                    }
                }
            }
            for (index, &one) in sounding.iter().enumerate() {
                for &other in sounding.iter().skip(index + 1) {
                    total += 1;
                    let gap = one.abs_diff(other) % 12;
                    if gap == 1 || gap == 6 || gap == 11 {
                        harsh += 1;
                    }
                }
            }
        }
    }
    (harsh, total)
}
