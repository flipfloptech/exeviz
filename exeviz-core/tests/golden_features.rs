//! The golden-features harness (design §11.2).
//!
//! For each sample: byte-comparison of the canonical compact sidecar against a
//! committed golden, with `tool_version` **normalized** (replaced by a fixed
//! token before comparison) and `analysis_version` asserted to equal
//! `ANALYSIS_VERSION` — so releases do not churn feature goldens, and analysis
//! changes cannot hide without a version bump.
//!
//! PR 3 had no fixtures to analyze — the parser lands in PR 2 and the byte
//! pass in PR 4 — so the samples here are the synthetic ones in
//! `tests/support`. They pin the *schema*: field order, enum spellings, packed
//! encodings, and the output of `finalize()`.
//!
//! The *analysis* is pinned next door, in `golden_analysis.rs`: one BLAKE3 per
//! fixture over the canonical sidecar the pipeline produces, with the same
//! `tool_version` normalization. PR 4 took that form rather than committing
//! the sidecars themselves — each is ≥ 343 KiB, almost all of it the dense
//! digram grid — and §11.3 already blesses hashes as the golden form for
//! artifacts of that size. The byte-for-byte fixture goldens this file will
//! grow are owed at **PR 7**, when the classifier replaces the provisional
//! class map and the zeroed `Section::class_tally` that PR 4 emits; until
//! then a byte golden would pin two fields that are known to be temporary.
//!
//! Both harnesses live under the same §11.9 CI rule, which lets a feature
//! golden move only alongside an `ANALYSIS_VERSION` or
//! `FEATURES_FORMAT_VERSION` bump — and `golden_analysis.rs` is what gives
//! that rule something to bite on for analysis output.
//!
//! Regenerating (after a deliberate, version-bumped schema change):
//!
//! ```text
//! cargo test -p exeviz-core --test golden_features -- --ignored regenerate
//! ```

mod support;

use std::path::PathBuf;

use exeviz_core::features::{Features, ANALYSIS_VERSION, FEATURES_FORMAT_VERSION, TOOL_VERSION};
use support::{minimal_features, rich_features, GOLDEN_TOOL_VERSION};

/// Every committed golden, with the sample that must reproduce it.
fn goldens() -> Vec<(&'static str, Features)> {
    vec![
        ("minimal.json", minimal_features()),
        ("rich.json", rich_features()),
    ]
}

#[test]
fn goldens_match_byte_for_byte() {
    for (name, features) in goldens() {
        let produced = normalized_sidecar(&features);
        let golden = read_golden(name);
        assert_eq!(
            produced.len(),
            golden.len(),
            "{name}: canonical sidecar is {} bytes, golden is {} bytes",
            produced.len(),
            golden.len()
        );
        assert!(
            produced == golden,
            "{name}: canonical sidecar differs from the committed golden"
        );
    }
}

/// §11.2's second half: the golden's own `analysis_version` must equal the
/// constant. A stale golden cut before an analysis change therefore fails
/// here, not silently later.
#[test]
fn goldens_carry_the_current_versions() {
    for (name, _) in goldens() {
        let golden = read_golden(name);
        let parsed = Features::from_json_str(&golden).unwrap_or_else(|error| {
            panic!("{name}: committed golden does not parse as Features: {error}")
        });
        assert_eq!(
            parsed.analysis_version, ANALYSIS_VERSION,
            "{name}: stale analysis_version"
        );
        assert_eq!(
            parsed.format_version, FEATURES_FORMAT_VERSION,
            "{name}: stale format_version"
        );
        assert_eq!(
            parsed.tool_version, GOLDEN_TOOL_VERSION,
            "{name}: golden must carry the normalized tool version, not a real release"
        );
    }
}

/// A golden is a canonical sidecar, so it must round-trip byte-identically and
/// verify — §11.5(a) applied to the committed bytes rather than to a value
/// that never left memory.
#[test]
fn goldens_round_trip_and_verify() {
    for (name, _) in goldens() {
        let golden = read_golden(name);
        let parsed = Features::from_json_str(&golden).expect("golden parses");
        parsed
            .verify()
            .unwrap_or_else(|error| panic!("{name}: golden violates {error}"));
        assert_eq!(
            parsed.to_canonical_json(),
            golden.trim_end_matches('\n'),
            "{name}"
        );
    }
}

/// The normalization has to be doing something: the samples carry the real
/// tool version, and it is not the golden token.
#[test]
fn tool_version_normalization_is_not_a_no_op() {
    let features = minimal_features();
    assert_eq!(features.tool_version, TOOL_VERSION);
    assert_ne!(TOOL_VERSION, GOLDEN_TOOL_VERSION);
    assert!(features.to_canonical_json().contains(TOOL_VERSION));
    assert!(normalized_sidecar(&features).contains(GOLDEN_TOOL_VERSION));
}

/// Rewrite the committed goldens. Ignored by default; run deliberately, and
/// only alongside the version bump that §11.9 requires.
#[test]
#[ignore = "regenerates committed goldens; run deliberately"]
fn regenerate() {
    for (name, features) in goldens() {
        let path = golden_path(name);
        std::fs::write(&path, normalized_sidecar(&features))
            .unwrap_or_else(|error| panic!("writing {}: {error}", path.display()));
        eprintln!("wrote {}", path.display());
    }
}

/// The canonical sidecar with `tool_version` replaced by the fixed token
/// (§11.2), plus the trailing newline the committed files carry — a file
/// convention, not part of the canonical form.
fn normalized_sidecar(features: &Features) -> String {
    let mut normalized = features.clone();
    normalized.tool_version = GOLDEN_TOOL_VERSION.to_owned();
    let mut text = normalized.to_canonical_json();
    text.push('\n');
    text
}

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/features")
        .join(name)
}

fn read_golden(name: &str) -> String {
    let path = golden_path(name);
    std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "reading {}: {error}\nRegenerate with: cargo test -p exeviz-core \
             --test golden_features -- --ignored regenerate",
            path.display()
        )
    })
}
