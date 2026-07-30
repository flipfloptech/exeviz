//! The pipeline end to end (design §4): parse → byte pass → schema →
//! `finalize()`.
//!
//! These tests are about the *join*. The parser has its own suite (PR 2), the
//! schema has its own (PR 3), and the byte pass is unit-tested in-crate; what
//! is only testable here is that a real container becomes a valid sidecar —
//! that the mapping preserves what §3.3 says it preserves, that the derived
//! geometry `Features::verify` checks is actually derivable, and that a
//! hostile file produces a sidecar or an input error rather than a panic
//! (§9.6).

// The pipeline lives behind the `analysis` feature (§2.3), so this whole
// target compiles away in the types-only view `exeviz-render` sees.
#![cfg(feature = "analysis")]

mod common;

use exeviz_core::analysis;
use exeviz_core::bytepass;
use exeviz_core::container::ContainerError;
use exeviz_core::discovery;
use exeviz_core::features::{
    Arch, BinaryFormat, CallTarget, Discovery, Features, FingerprintKind, Function, WarningCode,
    NORMALIZATION_VERSION,
};

/// Analyze a fixture by relative path.
fn analyze(relative: &str) -> Features {
    let data = common::fixture(relative);
    analysis::analyze(&data, relative).unwrap_or_else(|error| panic!("{relative}: {error}"))
}

/// Every committed fixture either analyzes into a sidecar that satisfies
/// `Features::verify`, or is refused at identification (§9.1) — nothing in
/// between, and nothing that panics.
#[test]
fn every_fixture_analyzes_or_is_an_input_error() {
    let mut analyzed = 0;
    let mut refused = 0;
    for (name, data) in common::all_fixtures() {
        match analysis::analyze(&data, &name) {
            Ok(features) => {
                analyzed += 1;
                features
                    .verify()
                    .unwrap_or_else(|error| panic!("{name}: {error}"));
                assert_eq!(features.input.file_size, data.len() as u64, "{name}");
                assert_eq!(
                    features.input.filename,
                    name.rsplit('/').next().unwrap(),
                    "{name}"
                );
                // §3.4's gap-free invariant, stated here as well as inside
                // `verify()` because it is the one the byte tier can break.
                assert_eq!(
                    features
                        .bytes
                        .class_map
                        .covered_len()
                        .unwrap_or_else(|error| panic!("{name}: {error}")),
                    data.len() as u64,
                    "{name}: the class map must cover the file"
                );
            }
            Err(error) => {
                refused += 1;
                assert!(
                    matches!(
                        error,
                        ContainerError::Empty
                            | ContainerError::Unrecognized
                            | ContainerError::HeaderMalformed { .. }
                    ),
                    "{name}: {error}"
                );
            }
        }
    }
    assert!(analyzed >= 8, "only {analyzed} fixtures analyzed");
    assert!(refused >= 3, "only {refused} fixtures were refused");
}

/// Determinism, in process: the same bytes twice (§10). The cross-process half
/// is `exeviz-cli/tests/features_cli.rs`.
#[test]
fn analysis_is_deterministic() {
    for (name, data) in common::all_fixtures() {
        let Ok(first) = analysis::analyze(&data, &name) else {
            continue;
        };
        let second = analysis::analyze(&data, &name).expect("the second run also parses");
        assert!(
            first.to_canonical_bytes() == second.to_canonical_bytes(),
            "{name}: two analyses of one input differ"
        );
    }
}

/// §11.5(a) on real analysis output rather than on a hand-built value: the
/// canonical form parses back and re-serializes to the same bytes.
#[test]
fn sidecars_round_trip() {
    for (name, data) in common::all_fixtures() {
        let Ok(features) = analysis::analyze(&data, &name) else {
            continue;
        };
        let text = features.to_canonical_json();
        let parsed = Features::from_json_str(&text)
            .unwrap_or_else(|error| panic!("{name}: sidecar does not parse: {error}"));
        assert_eq!(parsed.to_canonical_json(), text, "{name}");
        parsed
            .verify()
            .unwrap_or_else(|error| panic!("{name}: {error}"));
    }
}

/// The byte tier in the sidecar is exactly what the fused pass produced —
/// the mapping copies it, it does not recompute it.
#[test]
fn the_byte_tier_is_the_byte_pass() {
    for relative in ["elf/elf64-x86_64-dyn.elf", "pe/pe64-x86_64.exe"] {
        let data = common::fixture(relative);
        let pass = bytepass::run(&data);
        let features = analyze(relative);
        assert_eq!(features.bytes.entropy, pass.entropy, "{relative}");
        assert_eq!(features.bytes.digram, pass.digram, "{relative}");
        assert_eq!(features.bytes.trigram, pass.trigram, "{relative}");
    }
}

/// §3.1's identity fields, now that every one of them is produced: the file
/// hash, §5.4's fingerprint, §5.5's lanes, and §3.2's provenance.
#[test]
fn input_and_identity_carry_what_this_stage_knows() {
    let data = common::fixture("elf/elf64-x86_64-dyn.elf");
    let features = analyze("elf/elf64-x86_64-dyn.elf");
    assert_eq!(features.input.format, BinaryFormat::Elf64);
    assert_eq!(features.input.arch, Arch::X86_64);
    assert!(features.input.little_endian);
    assert_ne!(features.input.entry_va, 0);
    assert_eq!(
        features.input.file_blake3,
        blake3::hash(&data).to_hex().to_string()
    );
    // §5 is produced, not placeheld: this image has code, so identity is
    // Semantic and its fingerprint is a real digest.
    assert_eq!(features.identity.kind, FingerprintKind::Semantic);
    assert_ne!(features.identity.fingerprint, "0".repeat(64));
    assert!(features.identity.fingerprint_bytes().is_some());
    assert_ne!(features.identity.sketch, [0; 8]);
    assert_eq!(
        features.identity.normalization_version,
        NORMALIZATION_VERSION
    );

    // §3.2's provenance is not a placeholder: discovery (§4.4) produces it,
    // and it must describe the function set the same sidecar carries.
    let provenance = &features.identity.discovery;
    let canonical = features
        .code
        .functions
        .iter()
        .filter(|f| f.fingerprint_member)
        .count();
    assert_eq!(provenance.canonical_function_count as usize, canonical);
    assert_eq!(
        provenance.canonical_code_bytes,
        features
            .code
            .functions
            .iter()
            .filter(|f| f.fingerprint_member)
            .map(|f| f.claimed_len)
            .sum::<u64>()
    );
    assert_eq!(
        provenance.phase2_function_count as usize,
        features.code.functions.len() - canonical
    );
    assert!(provenance.prologue_scan_enabled);
    assert!(!provenance.decode_budget_hit);
    assert!(!provenance.seeds_used.is_empty());
}

/// The code tier as the pipeline produces it (§3.5): discovery's extents
/// (§4.4), the CFG metrics over them (§4.5), and — since PR 8 — §5.3's
/// `norm_hash`, which was the last placeholder in the tier.
#[test]
fn the_code_tier_is_fully_measured() {
    let features = analyze("elf/elf64-x86_64-dyn.elf");
    let code = &features.code;
    assert!(!code.functions.is_empty(), "an x86-64 image decodes");

    let entry = code
        .functions
        .iter()
        .find(|f| f.entry_va == features.input.entry_va)
        .expect("the entry point is a function");
    assert_eq!(entry.discovery, Discovery::EntryDescent);
    assert!(entry.fingerprint_member);
    assert!(entry.instr_count > 0);
    assert!(!entry.ranges.is_empty());
    assert!(entry.claimed_len > 0);
    assert!(code.functions.iter().any(|f| f.name.is_some()));

    // Nothing in the code tier is a placeholder any more: §4.4 owns the
    // extents, §4.5 the metrics, §5.3 the hash.
    let mut mix_total = vec![0u64; 16];
    let mut distinct_hashes = std::collections::BTreeSet::new();
    for function in &code.functions {
        assert_ne!(function.norm_hash, "0".repeat(32), "§5.3 is measured");
        assert_eq!(function.norm_hash.len(), 32);
        distinct_hashes.insert(function.norm_hash.clone());
        assert!(
            function.basic_blocks >= 1,
            "a function with claimed bytes has at least one block (§4.5.1)"
        );
        assert_eq!(
            function.cyclomatic,
            Function::cyclomatic_for(function.cfg_edges, function.basic_blocks),
            "§4.5.1's closed form"
        );
        // Every claimed instruction is classified once and measured once
        // (§3.5, §14.2).
        let mix = function.opclass_mix().unwrap();
        let classified: u64 = mix.iter().map(|count| u64::from(*count)).sum();
        let lengths: u64 = function
            .len_hist
            .iter()
            .map(|count| u64::from(*count))
            .sum();
        assert_eq!(classified, u64::from(function.instr_count));
        assert_eq!(lengths, u64::from(function.instr_count));
        for (slot, count) in mix_total.iter_mut().zip(mix.iter()) {
            *slot += u64::from(*count);
        }
    }
    assert_eq!(
        code.opclass_totals.to_vec(),
        mix_total,
        "§3.5's totals are the sum of the per-function mixtures"
    );
    // Distinct bodies get distinct hashes: a `norm_hash` that was a constant
    // would satisfy every assertion above and make the fingerprint useless.
    assert!(
        distinct_hashes.len() > 1,
        "{} functions share one norm_hash",
        code.functions.len()
    );
    // The committed corpus is hand-assembled straight-line code (§11.1), so
    // the branching, looping and jump-table shapes are covered by the unit
    // tests in `cfg/tests.rs` rather than here. What this fixture does prove
    // end to end is that §4.5.3's call graph reaches the schema: `_start`
    // calls `helper`, and that edge survives `finalize()`'s reindexing.
    assert!(!code.call_edges.is_empty(), "§4.5.3's call graph");
    for edge in &code.call_edges {
        assert!(edge.count > 0);
        if let CallTarget::Function(index) = edge.to {
            assert!((index as usize) < code.functions.len());
        }
    }
    assert!(
        code.functions.iter().any(|f| f.callees_out > 0),
        "§3.9 step 3 recomputes the out-degree from the edge list"
    );

    // §3.5's texture: one run per executable section, geometry checked by
    // `verify()`, and the instructions actually landed in it.
    let executable: Vec<u32> = features
        .container
        .sections
        .iter()
        .filter(|s| s.is_executable())
        .map(|s| s.index)
        .collect();
    let covered: Vec<u32> = code.texture.runs.iter().map(|r| r.section).collect();
    assert_eq!(covered, executable);
    let counted: u64 = code
        .texture
        .runs
        .iter()
        .flat_map(|run| run.instr_counts().unwrap())
        .map(u64::from)
        .sum();
    assert_eq!(
        counted,
        code.functions
            .iter()
            .map(|f| u64::from(f.instr_count))
            .sum::<u64>(),
        "every claimed instruction is attributed to exactly one span"
    );
}

/// `--no-prologue-scan` (§8.2) changes phase 2 and nothing else — the
/// property §5 rests on, checked here through the public pipeline rather than
/// through discovery's internals.
#[test]
fn the_prologue_scan_flag_moves_no_canonical_function() {
    for (name, data) in common::all_fixtures() {
        let with = analysis::analyze_with(&data, &name, analysis::Options::default());
        let without = analysis::analyze_with(
            &data,
            &name,
            analysis::Options {
                discovery: discovery::Options {
                    prologue_scan: false,
                },
            },
        );
        let (Ok(with), Ok(without)) = (with, without) else {
            continue;
        };
        /// (entry VA, ranges, claimed bytes, instructions) — everything about
        /// a canonical function that discovery decides.
        type Canonical = (u64, Vec<(u64, u64)>, u64, u32);
        let canonical = |features: &Features| -> Vec<Canonical> {
            features
                .code
                .functions
                .iter()
                .filter(|f| f.fingerprint_member)
                .map(|f| (f.entry_va, f.ranges.clone(), f.claimed_len, f.instr_count))
                .collect()
        };
        assert_eq!(canonical(&with), canonical(&without), "{name}");
        assert_eq!(
            with.identity.discovery.canonical_function_count,
            without.identity.discovery.canonical_function_count,
            "{name}"
        );
        assert_eq!(
            with.identity.discovery.canonical_code_bytes,
            without.identity.discovery.canonical_code_bytes,
            "{name}"
        );
        assert_eq!(
            with.identity.discovery.seeds_used, without.identity.discovery.seeds_used,
            "{name}"
        );
        assert!(!without.identity.discovery.prologue_scan_enabled);
        assert_eq!(
            without.identity.discovery.phase2_function_count, 0,
            "{name}"
        );
    }
}

/// §3.3's container mapping on a fixture whose tables are known.
#[test]
fn the_container_mapping_preserves_the_tables() {
    let features = analyze("elf/elf64-x86_64-dyn.elf");
    let container = &features.container;
    assert!(!container.sections.is_empty());
    assert!(!container.segments.is_empty());

    // Imports are (library lowercased, symbol case-preserved) pairs, in
    // canonical order with contiguous indices (§3.3, §3.9).
    let imports: Vec<(&str, &str)> = container
        .imports
        .iter()
        .map(|import| (import.library.as_str(), import.symbol.as_str()))
        .collect();
    assert!(imports.contains(&("libc.so.6", "puts")), "{imports:?}");
    assert!(imports.contains(&("libm.so.6", "cos")), "{imports:?}");
    for (position, import) in container.imports.iter().enumerate() {
        assert_eq!(import.index as usize, position);
        // PR 6 fills this from the call graph; there is no call graph yet.
        assert_eq!(import.call_count, 0);
    }
    assert!(container.exports.iter().any(|export| export.va != 0));

    // §3.3's `entropy_q` is the coverage-weighted window mean — `verify()`
    // enforces it, so this only has to show the values are real rather than
    // zero, and that a section with no file bytes carries the documented 0.
    assert!(container
        .sections
        .iter()
        .any(|section| section.entropy_q > 0));
    for section in &container.sections {
        if section.file_size == 0 {
            assert_eq!(section.entropy_q, 0, "{}", section.name);
        }
    }

    // Relocations are bucketed over the loaded VA span.
    assert!(container.relocs.total > 0);
    assert_eq!(container.relocs.base_va, 0x40_0000);
    assert!(container.relocs.bucket_bytes.is_power_of_two());
    let counts = container.relocs.counts().expect("decodes");
    assert_eq!(
        counts.iter().copied().map(u64::from).sum::<u64>(),
        container.relocs.total,
        "every relocation of this fixture lands inside the loaded span"
    );

    // §4.7's scanner ran: this fixture's `.dynstr`, `.shstrtab` and `.comment`
    // hold real names, so both totals are non-zero and the sample is under its
    // cap and in canonical order (`finalize()` checks the order; this checks
    // that there is something in it).
    assert!(container.strings.total_count > 0);
    assert!(container.strings.total_bytes >= container.strings.total_count * 6);
    assert!(!container.strings.sample.is_empty());
    assert!(container.strings.sample.len() <= 512);
    assert!(container
        .strings
        .sample
        .iter()
        .any(|string| string.text.contains("libexeviz")));
}

/// §3.7's codes are §4.1's codes renamed, and the rename must survive a
/// fixture built to trigger them.
#[test]
fn parser_warnings_reach_the_sidecar() {
    let features = analyze("malformed/elf64-section-past-eof.elf");
    let codes: Vec<WarningCode> = features.warnings.iter().map(|w| w.code).collect();
    assert!(
        codes.contains(&WarningCode::SectionClamped),
        "expected a clamp warning, got {codes:?}"
    );
    assert!(
        codes.contains(&WarningCode::TruncatedFile),
        "expected a truncation warning, got {codes:?}"
    );
    // Warnings are sorted by (code rank, detail) and each detail is bounded by
    // the §3.3 name cap that `finalize()` applies.
    assert!(features
        .warnings
        .windows(2)
        .all(|pair| pair[0].canonical_cmp(&pair[1]) != std::cmp::Ordering::Greater));
    for warning in &features.warnings {
        assert!(warning.detail.len() <= 256);
    }
}

/// §9.2: an ISA v1 cannot decode says so in the sidecar. An x86 image does
/// not — its empty `code` tier is a missing producer, not a fact about the
/// input.
#[test]
fn unsupported_architectures_are_recorded() {
    for relative in ["elf/elf64-aarch64-dyn.elf", "elf/elf64be-ppc64-exec.elf"] {
        let features = analyze(relative);
        assert!(matches!(features.input.arch, Arch::Other(_)), "{relative}");
        assert!(
            features
                .warnings
                .iter()
                .any(|warning| warning.code == WarningCode::UnsupportedIsaTier2),
            "{relative}: expected UnsupportedIsaTier2"
        );
    }
    for relative in ["elf/elf32-i386-dyn.elf", "pe/pe64-x86_64.exe"] {
        let features = analyze(relative);
        assert!(
            !features
                .warnings
                .iter()
                .any(|warning| warning.code == WarningCode::UnsupportedIsaTier2),
            "{relative}: x86 is Tier 2, whatever this PR has implemented"
        );
    }
}

/// The big-endian fixture: `little_endian` is a container fact and the byte
/// tier is endianness-independent (LE packing is normative, §3.8).
#[test]
fn big_endian_images_analyze() {
    let features = analyze("elf/elf64be-ppc64-exec.elf");
    assert!(!features.input.little_endian);
    features.verify().expect("a valid sidecar");
}

/// §9.6, at the pipeline level: the mapping layer must not be the weak link.
///
/// The parser has its own exhaustive sweeps and they stay the front line;
/// this one is deliberately coarse, because each iteration here costs a byte
/// pass, a `finalize()` and a base64 round-trip of the dense 256 KiB digram
/// grid — three orders of magnitude more than a parse. Coarse is defensible
/// precisely because the mapping reads the parser's *output*, not the file:
/// what it can break is arithmetic on numbers the parser already bounded (the
/// reloc bucketing, the entropy-window geometry, the name caps), and those
/// break on classes of input rather than on individual bytes.
#[test]
fn hostile_inputs_never_panic_or_fail_verification() {
    for (name, data) in common::all_fixtures() {
        // Truncations: the boundaries, and eight points across the file.
        let stride = (data.len() / 8).max(1);
        let mut lengths: Vec<usize> = (0..data.len()).step_by(stride).collect();
        lengths.extend(
            [0, 1, 2, 3, 4, 64, data.len()]
                .iter()
                .filter(|len| **len <= data.len()),
        );
        lengths.sort_unstable();
        lengths.dedup();
        for len in lengths {
            check_hostile(&format!("{name}[..{len}]"), &data[..len]);
        }

        // Single-byte mutations over the header and table region, where the
        // numbers that drive the mapping live.
        let region = data.len().min(1_024);
        let stride = (region / 8).max(1);
        for offset in (0..region).step_by(stride) {
            for value in [0x00u8, 0xff] {
                let mut mutated = data.clone();
                mutated[offset] = value;
                check_hostile(&format!("{name}@{offset}={value:#04x}"), &mutated);
            }
        }
    }
}

/// One hostile input: analyze it, and hold the result to the invariants a
/// well-formed one meets.
///
/// `analyze` ends in `finalize()`, which verifies and panics on violation
/// (§9.6) — so reaching the end of this function *is* the assertion, and
/// re-running `verify()` here would only pay for the digram decode twice.
fn check_hostile(label: &str, data: &[u8]) {
    let Ok(features) = analysis::analyze(data, label) else {
        return;
    };
    assert!(features.finalized, "{label}");
    assert_eq!(features.input.file_size, data.len() as u64, "{label}");
    assert_eq!(
        features.bytes.entropy.values_q.len() as u64,
        exeviz_core::features::EntropyCurve::window_count_for(data.len() as u64),
        "{label}"
    );
}

/// An unstripped PIE keeps its code tier (§4.8).
///
/// The fixture is `ET_DYN` at base 0 with its `.text` at `0x4e0` and 16 KiB of
/// non-allocated `.debug_info` at `sh_addr == 0`. Treating a section with no
/// address as part of the address space put that 16 KiB at VA 0, where
/// first-claim trimming deleted every real section behind it — and the result
/// was a valid, warning-free sidecar with an empty code tier, which is
/// indistinguishable from a genuinely codeless input. Measured on the fixture:
/// 6 canonical functions with the rule, 0 without it.
#[test]
fn an_unstripped_pie_keeps_its_code_tier() {
    let features = analyze("elf/elf64-x86_64-pie-unstripped.elf");
    assert!(
        !features.code.functions.is_empty(),
        "the shadow ate the code tier"
    );
    assert!(features.identity.discovery.canonical_function_count > 0);
    assert!(features
        .code
        .functions
        .iter()
        .any(|f| f.entry_va == features.input.entry_va));
    // The non-allocated sections are still *sections* — they just are not
    // addresses. They carry no texture run, because they are not executable.
    let debug = features
        .container
        .sections
        .iter()
        .find(|s| s.name == ".debug_info")
        .expect("the fixture has one");
    assert_eq!(debug.va, 0);
    assert_eq!(debug.perms, 0);
    assert!(!features
        .code
        .texture
        .runs
        .iter()
        .any(|run| run.section == debug.index));
}
