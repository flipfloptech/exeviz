//! The §4.6/§4.7/§4.9 golden, in a form a reviewer can read (§11.2, §11.9).
//!
//! `golden_analysis.rs` pins the whole sidecar by BLAKE3, which detects every
//! change and explains none: a 380 KiB single-line JSON document whose hash
//! moved tells a reviewer that *something* moved. This file pins the same
//! output in the shape the classifier actually produces — the per-class byte
//! totals, the per-section `class_tally`, the string totals and the packer
//! verdict — so that a diff in the analysis says **what** changed, in bytes,
//! per section, per class.
//!
//! The two goldens are complementary and deliberately overlapping: this one is
//! readable but partial (it does not carry the digram grid or the code tier),
//! the hash table is complete but opaque. A change that moves one and not the
//! other is a bug in one of the harnesses.
//!
//! Regenerating (after a deliberate, version-bumped analysis change):
//!
//! ```text
//! cargo test -p exeviz-core --test golden_classification -- --ignored regenerate
//! ```

// The pipeline lives behind the `analysis` feature (§2.3).
#![cfg(feature = "analysis")]

mod common;

use std::fmt::Write as _;
use std::path::PathBuf;

use exeviz_core::analysis;
use exeviz_core::features::{ByteClass, Features, ANALYSIS_VERSION, FEATURES_FORMAT_VERSION};

const REGENERATE: &str = "regenerate with: cargo test -p exeviz-core --test golden_classification \
                          -- --ignored regenerate";

/// The whole report, built from the corpus in its own sorted order.
fn report() -> String {
    let mut text = String::new();
    text.push_str(
        "# exeviz classification goldens (§3.3, §3.6, §4.6, §4.7, §4.9)\n\
         #\n\
         # One block per committed fixture that analyzes: the whole-file class\n\
         # histogram in §3.6 discriminant order, the string totals and the longest\n\
         # sampled string, the warning codes, and one line per section carrying its\n\
         # `class_tally` (non-zero lanes only). Byte counts, not hashes: a diff here\n\
         # says which class gained which bytes in which section.\n\
         #\n\
         # Fixtures §9.1 refuses at identification have no sidecar and no block.\n\
         #\n\
         # Regenerate: cargo test -p exeviz-core --test golden_classification -- --ignored regenerate\n\
         #\n",
    );
    let _ = writeln!(text, "# analysis_version {ANALYSIS_VERSION}");
    let _ = writeln!(text, "# features_format_version {FEATURES_FORMAT_VERSION}");
    for (name, data) in common::all_fixtures() {
        let Ok(features) = analysis::analyze(&data, &name) else {
            continue;
        };
        text.push('\n');
        block(&mut text, &name, &features);
    }
    text
}

fn block(text: &mut String, name: &str, features: &Features) {
    let runs = features
        .bytes
        .class_map
        .run_count()
        .unwrap_or_else(|error| panic!("{name}: {error}"));
    let _ = writeln!(
        text,
        "## {name} size={} runs={runs}",
        features.input.file_size
    );

    // Whole-file histogram, decoded from the map itself rather than from a
    // producer-side total: this golden must be able to disagree with the
    // producer.
    let mut totals = [0u64; 13];
    for run in features
        .bytes
        .class_map
        .runs()
        .unwrap_or_else(|error| panic!("{name}: {error}"))
    {
        totals[run.class.index()] += u64::from(run.len);
    }
    let _ = writeln!(text, "   classes  {}", lanes(&totals));

    let strings = &features.container.strings;
    let longest = strings
        .sample
        .first()
        .map_or_else(String::new, |string| format!(" longest={:?}", string.text));
    let _ = writeln!(
        text,
        "   strings  count={} bytes={} sample={}{longest}",
        strings.total_count,
        strings.total_bytes,
        strings.sample.len()
    );

    let codes: Vec<&str> = features
        .warnings
        .iter()
        .map(|warning| warning.code.as_str())
        .collect();
    if !codes.is_empty() {
        let _ = writeln!(text, "   warnings {}", codes.join(" "));
    }

    for section in &features.container.sections {
        let _ = writeln!(
            text,
            "   section  {:<20} off={:<8} size={:<8} {}",
            section.name,
            section.file_off,
            section.file_size,
            lanes(&section.class_tally)
        );
    }
}

/// Non-zero lanes as `name=count`, in §3.6 discriminant order.
fn lanes(tally: &[u64; 13]) -> String {
    let mut out = Vec::new();
    for class in ByteClass::ALL {
        let count = tally[class.index()];
        if count > 0 {
            out.push(format!("{}={count}", class.name()));
        }
    }
    if out.is_empty() {
        "-".to_owned()
    } else {
        out.join(" ")
    }
}

#[test]
fn classification_goldens_match() {
    let committed = read_golden();
    let produced = report();
    if committed == produced {
        return;
    }
    // A whole-file diff of a 1,000-line golden is unreadable; the first
    // differing line is what a reviewer needs.
    let mismatch = committed
        .lines()
        .zip(produced.lines())
        .enumerate()
        .find(|(_, (left, right))| left != right);
    match mismatch {
        Some((line, (left, right))) => panic!(
            "classification golden differs at line {}:\n  committed: {left}\n  produced:  {right}\n\
             If that was deliberate it is an ANALYSIS_VERSION event (§2.5, §11.9); {REGENERATE}",
            line + 1
        ),
        None => panic!(
            "classification golden has {} lines, the run produced {}; {REGENERATE}",
            committed.lines().count(),
            produced.lines().count()
        ),
    }
}

/// §11.9's coupling: the header carries the constants that own this file.
#[test]
fn the_golden_records_the_current_versions() {
    let text = read_golden();
    for (key, value) in [
        ("analysis_version", ANALYSIS_VERSION),
        ("features_format_version", FEATURES_FORMAT_VERSION),
    ] {
        let expected = format!("# {key} {value}");
        assert!(
            text.lines().any(|line| line == expected),
            "the golden header must carry `{expected}`; {REGENERATE}"
        );
    }
}

/// The golden is only worth having if it covers the classes it exists for.
/// Every one of §3.6's thirteen appears somewhere in the corpus — which is a
/// statement about the *fixtures*, and the reason PR 7 widened them.
#[test]
fn every_byte_class_appears_somewhere_in_the_corpus() {
    let text = read_golden();
    for class in ByteClass::ALL {
        let needle = format!("{}=", class.name());
        assert!(
            text.contains(&needle),
            "no fixture produces {}; the corpus does not cover §3.6",
            class.name()
        );
    }
}

#[test]
#[ignore = "regenerates the committed classification golden; run deliberately"]
fn regenerate() {
    let path = golden_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("creating the golden directory");
    }
    std::fs::write(&path, report()).expect("writing the golden");
    eprintln!("wrote {}", path.display());
}

fn golden_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/analysis/classification.txt")
}

fn read_golden() -> String {
    let path = golden_path();
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("reading {}: {error}\n{REGENERATE}", path.display()))
}
