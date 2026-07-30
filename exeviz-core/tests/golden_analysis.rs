//! Analysis-output goldens (design §11.2, §11.3, §11.9).
//!
//! `golden_features.rs` pins the *schema* against hand-built values. This file
//! pins the *analysis*: for every committed fixture, the BLAKE3 of the
//! canonical sidecar the pipeline actually produces, with `tool_version`
//! normalized exactly as §11.2 requires so that cutting a release does not
//! churn a golden.
//!
//! # Three layers, because one is not enough
//!
//! §11.2 asks for a byte comparison of the canonical sidecar per fixture.
//! Taken literally for this corpus that is ~10 MiB of single-line JSON — each
//! sidecar is ≥ 343 KiB, almost all of it the dense digram grid (§12.4) — and
//! a diff of it says only "line 1 changed". So the guarantee is split into
//! three, and each layer is complete in what it claims:
//!
//! 1. **This table** — one BLAKE3 per fixture over the normalized canonical
//!    sidecar. *Detection* is complete: any byte of any fixture's output that
//!    moves, moves a hash here.
//! 2. **`golden_classification.rs`** — the class histogram, the per-section
//!    `class_tally`, the string totals and the warning codes, in text.
//!    *Explanation* is complete for what PR 7 produces: a diff says which
//!    class gained which bytes in which section of which fixture.
//! 3. **[`BYTE_GOLDENS`]** — three fixtures whose canonical sidecar is
//!    committed verbatim, so the repository carries the literal bytes of real
//!    pipeline output (the hand-built samples in `golden_features.rs` pin the
//!    schema, not the pipeline). They span the three shapes that differ most:
//!    an ELF with real code, a PE with imports and relocations, and the packed
//!    PE, whose sidecar is the degenerate one.
//!
//! Layer 3 is PR 7 discharging the debt PR 4 recorded here; it is deliberately
//! not all 25 fixtures, because layers 1 and 2 already cover every fixture and
//! 10 MiB of unreadable JSON would buy nothing that layer 1 does not.
//!
//! # What this buys §11.9
//!
//! §11.9's rule — feature goldens may move only alongside an
//! `ANALYSIS_VERSION` or `FEATURES_FORMAT_VERSION` bump — needs a golden that
//! actually depends on analysis output, or an entropy tweak, a stride-rule
//! change or a reworded warning can land with every test green and no version
//! bump forced. This table is that golden, and it carries the two version
//! constants in its header so the coupling is visible in the diff: changing
//! what the pipeline emits changes the hashes, and changing either constant
//! changes the header.
//!
//! Regenerating (after a deliberate, version-bumped analysis change):
//!
//! ```text
//! cargo test -p exeviz-core --test golden_analysis -- --ignored regenerate
//! ```

// The pipeline lives behind the `analysis` feature (§2.3).
#![cfg(feature = "analysis")]

mod common;
mod support;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use exeviz_core::analysis;
use exeviz_core::features::{Features, ANALYSIS_VERSION, FEATURES_FORMAT_VERSION};
use support::GOLDEN_TOOL_VERSION;

const REGENERATE: &str = "regenerate with: cargo test -p exeviz-core --test golden_analysis \
                          -- --ignored regenerate";

/// The fixtures whose canonical sidecar is committed byte for byte (§11.2).
///
/// Three, chosen to span the shapes: `codegen` is the only fixture with real
/// control flow and every §14.2 lane, `pe64-x86_64.exe` carries imports,
/// exports, relocations and a UTF-16 string, and the packed PE is the
/// degenerate case — one function, an unreadable payload, and §4.9's warning.
const BYTE_GOLDENS: [&str; 3] = [
    "elf/elf64-x86_64-codegen.elf",
    "pe/pe64-x86_64-packed.exe",
    "pe/pe64-x86_64.exe",
];

/// Path of one byte-for-byte golden: the fixture path with `/` flattened.
fn byte_golden_path(fixture: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/features/pipeline")
        .join(format!("{}.json", fixture.replace('/', "_")))
}

/// What a fixture analyzed to.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    /// A sidecar: its byte length and the BLAKE3 of its normalized bytes.
    Sidecar { bytes: usize, hash: String },
    /// §9.1's only fatal class, pinned by its message so that a change in what
    /// exeviz refuses — or in how it says so — also moves a golden.
    InputError(String),
}

impl Outcome {
    /// The two columns after the path.
    ///
    /// The error message is whitespace-normalized because it is free text and
    /// the table is column-aligned: the reader collapses runs of spaces, so
    /// the writer has to agree with it.
    fn columns(&self) -> (String, String) {
        match self {
            Outcome::Sidecar { bytes, hash } => (bytes.to_string(), hash.clone()),
            Outcome::InputError(message) => (
                "error".to_owned(),
                message.split_whitespace().collect::<Vec<_>>().join(" "),
            ),
        }
    }
}

/// Analyze one fixture the way the golden records it.
fn outcome(name: &str, data: &[u8]) -> Outcome {
    match analysis::analyze(data, name) {
        Ok(features) => {
            let normalized = normalized_sidecar(&features);
            Outcome::Sidecar {
                bytes: normalized.len(),
                hash: blake3::hash(normalized.as_bytes()).to_hex().to_string(),
            }
        }
        Err(error) => Outcome::InputError(error.to_string()),
    }
}

/// The canonical sidecar (§3.10) with `tool_version` replaced by §11.2's fixed
/// token — the same normalization `golden_features.rs` applies, so a release
/// moves neither harness.
fn normalized_sidecar(features: &Features) -> String {
    let mut normalized = features.clone();
    normalized.tool_version = GOLDEN_TOOL_VERSION.to_owned();
    normalized.to_canonical_json()
}

/// Every fixture, in the corpus's own sorted order.
fn outcomes() -> Vec<(String, Outcome)> {
    common::all_fixtures()
        .into_iter()
        .map(|(name, data)| {
            let outcome = outcome(&name, &data);
            (name, outcome)
        })
        .collect()
}

/// Every row, not just the first: a change that moves one fixture and a change
/// that moves twenty look identical when the harness stops at the first
/// mismatch, and *which* fixtures moved is the whole diagnosis — it is what
/// says whether a defect was caught by the corpus as a whole or by one fixture
/// that happens to exercise it (the measurement PR 7's fixture work rests on).
#[test]
fn analysis_goldens_match() {
    let committed = read_golden();
    let mut moved: Vec<String> = Vec::new();
    for (name, outcome) in outcomes() {
        let Some(expected) = committed.get(&name) else {
            moved.push(format!("{name}: no golden row — the corpus grew"));
            continue;
        };
        let (bytes, hash) = outcome.columns();
        if (&bytes, &hash) != (&expected.0, &expected.1) {
            moved.push(format!(
                "{name}: {} {} → {bytes} {hash}",
                expected.0, expected.1
            ));
        }
    }
    assert!(
        moved.is_empty(),
        "{} of {} fixtures moved. If that was deliberate it is an ANALYSIS_VERSION \
         event (§2.5, §11.9); {REGENERATE}\n  {}",
        moved.len(),
        committed.len(),
        moved.join("\n  ")
    );
}

/// The table and the corpus must be the same set: a fixture added without its
/// row, or a row left behind, both mean the golden stopped covering what it
/// claims to.
#[test]
fn the_golden_table_covers_the_corpus() {
    let committed = read_golden();
    let produced = outcomes();
    let mut names: Vec<&str> = produced.iter().map(|(name, _)| name.as_str()).collect();
    names.sort_unstable();
    let rows: Vec<&str> = committed.keys().map(String::as_str).collect();
    assert_eq!(
        names, rows,
        "corpus and golden table disagree; {REGENERATE}"
    );
    assert!(names.len() >= 20, "only {} rows", names.len());
    // The corpus is a mix of both outcomes; a table of nothing but input
    // errors would satisfy every other assertion here while pinning nothing.
    let sidecars = produced
        .iter()
        .filter(|(_, outcome)| matches!(outcome, Outcome::Sidecar { .. }))
        .count();
    assert!(
        sidecars >= 15,
        "only {sidecars} fixtures produced a sidecar"
    );
}

/// §11.9's coupling, made visible: the header records the two constants that
/// own this file, so a bump has to touch it and a silent analysis change
/// cannot leave it alone.
#[test]
fn the_golden_table_records_the_current_versions() {
    let text = read_golden_text();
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

/// §11.2's byte comparison, on real pipeline output rather than on a
/// hand-built value: three fixtures' canonical sidecars, committed verbatim.
#[test]
fn byte_for_byte_goldens_match() {
    for fixture in BYTE_GOLDENS {
        let data = common::fixture(fixture);
        let features =
            analysis::analyze(&data, fixture).unwrap_or_else(|error| panic!("{fixture}: {error}"));
        let produced = normalized_sidecar(&features);
        let path = byte_golden_path(fixture);
        let golden = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("reading {}: {error}\n{REGENERATE}", path.display()));
        let golden = golden.trim_end_matches('\n');
        assert_eq!(
            produced.len(),
            golden.len(),
            "{fixture}: sidecar is {} bytes, golden is {} bytes; {REGENERATE}",
            produced.len(),
            golden.len()
        );
        assert!(
            produced == golden,
            "{fixture}: canonical sidecar differs from the committed golden; {REGENERATE}"
        );
        // A committed golden is a sidecar: it parses, verifies, and its
        // `analysis_version` is the current one (§11.2, §11.9).
        let parsed = Features::from_json_str(golden)
            .unwrap_or_else(|error| panic!("{fixture}: golden does not parse: {error}"));
        parsed
            .verify()
            .unwrap_or_else(|error| panic!("{fixture}: golden violates {error}"));
        assert_eq!(parsed.analysis_version, ANALYSIS_VERSION, "{fixture}");
        assert_eq!(parsed.format_version, FEATURES_FORMAT_VERSION, "{fixture}");
    }
}

/// Rewrite the table. Ignored by default; run deliberately, and only alongside
/// the version bump §11.9 requires.
#[test]
#[ignore = "regenerates the committed analysis goldens; run deliberately"]
fn regenerate() {
    let mut text = String::new();
    text.push_str(
        "# exeviz analysis goldens (§11.2, §11.3, §11.9)\n\
         #\n\
         # One row per committed fixture: path, then either the byte length of the\n\
         # canonical sidecar and the BLAKE3 of it, or `error` and the input error\n\
         # §9.1 refused it with. `tool_version` is normalized to the §11.2 token\n\
         # before hashing, so releases do not churn this file; anything else that\n\
         # moves an analysis output does.\n\
         #\n\
         # Regenerate: cargo test -p exeviz-core --test golden_analysis -- --ignored regenerate\n\
         #\n",
    );
    let _ = writeln!(text, "# analysis_version {ANALYSIS_VERSION}");
    let _ = writeln!(text, "# features_format_version {FEATURES_FORMAT_VERSION}");
    for (name, outcome) in outcomes() {
        let (second, third) = outcome.columns();
        let _ = writeln!(text, "{name:<40} {second:>8}  {third}");
    }
    let path = golden_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("creating the golden directory");
    }
    std::fs::write(&path, text).expect("writing the golden table");
    eprintln!("wrote {}", path.display());

    for fixture in BYTE_GOLDENS {
        let data = common::fixture(fixture);
        let features =
            analysis::analyze(&data, fixture).unwrap_or_else(|error| panic!("{fixture}: {error}"));
        let path = byte_golden_path(fixture);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("creating the golden directory");
        }
        let mut text = normalized_sidecar(&features);
        text.push('\n');
        std::fs::write(&path, text).expect("writing a byte golden");
        eprintln!("wrote {}", path.display());
    }
}

fn golden_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/analysis/sidecars.txt")
}

fn read_golden_text() -> String {
    let path = golden_path();
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("reading {}: {error}\n{REGENERATE}", path.display()))
}

/// The committed rows, as `path → (second column, third column)`.
///
/// Columns are whitespace-separated and the third runs to the end of the line,
/// because an input-error message contains spaces.
fn read_golden() -> BTreeMap<String, (String, String)> {
    let mut rows = BTreeMap::new();
    for line in read_golden_text().lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split_whitespace();
        let name = fields.next().expect("a non-empty row has a path");
        let second = fields.next().unwrap_or_default().to_owned();
        let third = fields.collect::<Vec<_>>().join(" ");
        rows.insert(name.to_owned(), (second, third));
    }
    rows
}
