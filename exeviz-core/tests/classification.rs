//! §4.6, §4.7 and §4.9 against whole files (design §11.8).
//!
//! The classifier's unit tests build a `ContainerParse` by hand, which is the
//! only way to state "two sections claim one byte" precisely. What they cannot
//! check is the join: that the class map agrees with what *discovery* claimed,
//! that `class_tally` agrees with the map, and that the string scanner agrees
//! with a scan written independently of it. Those are this file's business,
//! and they run over the whole committed corpus.

#![cfg(feature = "analysis")]

mod common;

use std::collections::BTreeMap;

use exeviz_core::analysis;
use exeviz_core::features::{ByteClass, Features, WarningCode};

/// Analyze a fixture by relative path.
fn analyze(relative: &str) -> Features {
    let data = common::fixture(relative);
    analysis::analyze(&data, relative).unwrap_or_else(|error| panic!("{relative}: {error}"))
}

/// Every fixture that analyzes, with its bytes.
fn corpus() -> Vec<(String, Vec<u8>, Features)> {
    common::all_fixtures()
        .into_iter()
        .filter_map(|(name, data)| {
            let features = analysis::analyze(&data, &name).ok()?;
            Some((name, data, features))
        })
        .collect()
}

/// The class of every byte, as an offset → class map — only used on the small
/// fixtures, where a per-byte view is the clearest thing to assert against.
fn per_byte(features: &Features) -> Vec<ByteClass> {
    let mut out = Vec::with_capacity(features.input.file_size as usize);
    for run in features.bytes.class_map.runs().expect("decodes") {
        for _ in 0..run.len {
            out.push(run.class);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// §3.4 / §4.6 — the map itself
// ---------------------------------------------------------------------------

/// The two §3.4 invariants over the whole corpus. `finalize()` checks them
/// too; this states them where a failure names the fixture.
#[test]
fn the_class_map_is_gap_free_and_maximal_for_every_fixture() {
    for (name, data, features) in corpus() {
        let runs = features.bytes.class_map.runs().expect("decodes");
        let covered: u64 = runs.iter().map(|run| u64::from(run.len)).sum();
        assert_eq!(covered, data.len() as u64, "{name}");
        for (index, pair) in runs.windows(2).enumerate() {
            assert!(
                pair[0].class != pair[1].class || pair[0].len == u32::MAX,
                "{name}: records {index}/{} share a class",
                index + 1
            );
        }
        assert!(
            runs.iter().all(|run| run.len > 0),
            "{name}: zero-length run"
        );
    }
}

/// §3.3's tally is a partition of the section's file range: the thirteen lanes
/// sum to `file_size`, exactly, for every section of every fixture.
#[test]
fn every_section_tally_partitions_its_file_range() {
    for (name, _, features) in corpus() {
        for section in &features.container.sections {
            let sum: u64 = section.class_tally.iter().sum();
            assert_eq!(
                sum, section.file_size,
                "{name}: section {:?} tallies {sum} over a {}-byte range",
                section.name, section.file_size
            );
        }
    }
}

/// The tally is not an independent opinion: recomputed from the class map, it
/// must equal what the sidecar carries. (Overlapping sections each count the
/// shared bytes, which is why this is per section rather than a global sum.)
#[test]
fn the_tally_agrees_with_the_class_map() {
    for (name, _, features) in corpus() {
        let bytes = per_byte(&features);
        for section in &features.container.sections {
            let start = section.file_off as usize;
            let end = (section.file_off + section.file_size) as usize;
            let mut expected = [0u64; 13];
            for class in &bytes[start.min(bytes.len())..end.min(bytes.len())] {
                expected[class.index()] += 1;
            }
            assert_eq!(
                section.class_tally, expected,
                "{name}: section {:?}",
                section.name
            );
        }
    }
}

/// The image's file-backed regions in §4.8 order, as `(va, file_off, len)`.
///
/// The `SHF_ALLOC` filter is not optional and not cosmetic: an ELF's
/// non-allocated sections (`.debug_info`, `.symtab`, `.strtab`) carry
/// `sh_addr == 0`, so a mapping that admits them puts a multi-kilobyte region
/// at VA 0 that shadows every real section of a PIE — the exact defect
/// `discovery::image::is_mapped` documents, and one this test walked into
/// before it filtered.
fn file_regions(features: &Features) -> Vec<(u64, u64, u64)> {
    use exeviz_core::features::{BinaryFormat, PERM_R};
    let elf = matches!(
        features.input.format,
        BinaryFormat::Elf32 | BinaryFormat::Elf64
    );
    let mut regions: Vec<(u64, u64, u64)> = features
        .container
        .sections
        .iter()
        .filter(|section| !elf || section.perms & PERM_R != 0)
        .filter(|section| section.vsize.min(section.file_size) > 0)
        .map(|section| {
            (
                section.va,
                section.file_off,
                section.vsize.min(section.file_size),
            )
        })
        .collect();
    regions.sort_unstable();
    // First claim wins, exactly as §4.8 and `ImageView::build` resolve it.
    let mut covered_to = 0u64;
    regions.retain_mut(|(va, off, len)| {
        let start = (*va).max(covered_to);
        if start >= *va + *len {
            return false;
        }
        let skip = start - *va;
        *va = start;
        *off += skip;
        *len -= skip;
        covered_to = start + *len;
        true
    });
    regions
}

/// The file offset backing `va`, if any.
fn file_offset_of(regions: &[(u64, u64, u64)], va: u64) -> Option<u64> {
    regions
        .iter()
        .find(|(region_va, _, len)| va >= *region_va && va < region_va + len)
        .map(|(region_va, off, _)| off + (va - region_va))
}

/// §4.6 precedence 3 and 4 against §4.4's own output: every byte a function
/// claimed carries `Code` or `ImportStub`, never `Data`, `CodeUnclaimed` or a
/// string class. This is the check that would catch a VA→offset translation
/// that drifted from the one discovery used.
#[test]
fn every_claimed_byte_is_code_or_an_import_stub() {
    let mut checked = 0usize;
    for (name, _, features) in corpus() {
        if features.code.functions.is_empty() {
            continue;
        }
        let bytes = per_byte(&features);
        let regions = file_regions(&features);
        for function in &features.code.functions {
            for (start_va, length) in &function.ranges {
                for va in *start_va..start_va + length {
                    let Some(offset) = file_offset_of(&regions, va) else {
                        continue;
                    };
                    let Some(class) = bytes.get(offset as usize) else {
                        continue;
                    };
                    assert!(
                        matches!(class, ByteClass::Code | ByteClass::ImportStub),
                        "{name}: claimed VA {va:#x} (offset {offset:#x}) is {}",
                        class.name()
                    );
                    checked += 1;
                }
            }
        }
    }
    assert!(checked > 1_000, "only {checked} claimed bytes checked");
}

/// Every thunk's first byte is `ImportStub` (§4.6 precedence 3 beats 4), and
/// the corpus has thunks at all — which it did not before PR 7 fixed the
/// generator's PLT displacements and gave the PE fixtures an IAT stub.
#[test]
fn thunk_addresses_carry_the_import_stub_class() {
    let mut thunks = 0usize;
    for (name, _, features) in corpus() {
        let bytes = per_byte(&features);
        let regions = file_regions(&features);
        for thunk in &features.code.thunks {
            let Some(offset) = file_offset_of(&regions, thunk.va) else {
                continue;
            };
            assert_eq!(
                bytes.get(offset as usize),
                Some(&ByteClass::ImportStub),
                "{name}: thunk at {:#x}",
                thunk.va
            );
            thunks += 1;
        }
    }
    assert!(thunks >= 5, "only {thunks} thunks in the whole corpus");
}

// ---------------------------------------------------------------------------
// §4.7 — strings
// ---------------------------------------------------------------------------

/// An independent scanner, written from §4.7's sentence rather than from the
/// implementation: maximal runs of printable ASCII of at least six bytes, and
/// maximal runs of at least six `(printable, 0x00)` pairs, greedy left to
/// right and non-overlapping.
///
/// **It advances one byte on every failure and never skips**, which is the
/// whole point of it. The earlier version of this function reproduced the
/// producer's two skip expressions — `offset += (units * 2).max(1)` and
/// `offset += len.saturating_sub(1).max(1)` — character for character, and
/// those two lines are the entire non-obvious part of the algorithm: they are
/// why the scan is linear and why a UTF-16LE run hiding behind a short ASCII
/// run is still found. A reference that copies them cannot disagree with them,
/// which PR 7's reviewer demonstrated by mutating the back-up branch and
/// watching this test stay green.
///
/// Skipping is not needed for correctness here, only for speed, and it is not
/// even needed for that: a failed ASCII count examines at most six bytes (a
/// longer run would have succeeded) and a failed UTF-16 count at most twelve,
/// so the naive form is linear anyway, with a constant of ~12.
fn reference_scan(data: &[u8]) -> (u64, u64) {
    let printable = |byte: u8| (0x20..=0x7e).contains(&byte);
    let (mut count, mut bytes) = (0u64, 0u64);
    let mut offset = 0usize;
    while offset < data.len() {
        if printable(data[offset]) {
            // A UTF-16LE run: at least six `(printable, 0x00)` units.
            let mut units = 0usize;
            while offset + units * 2 + 1 < data.len()
                && printable(data[offset + units * 2])
                && data[offset + units * 2 + 1] == 0
            {
                units += 1;
            }
            if units >= 6 {
                count += 1;
                bytes += (units * 2) as u64;
                offset += units * 2;
                continue;
            }
            // An ASCII run: at least six printable bytes.
            let mut len = 0usize;
            while offset + len < data.len() && printable(data[offset + len]) {
                len += 1;
            }
            if len >= 6 {
                count += 1;
                bytes += len as u64;
                offset += len;
                continue;
            }
        }
        offset += 1;
    }
    (count, bytes)
}

#[test]
fn the_string_totals_match_an_independent_scan() {
    for (name, data, features) in corpus() {
        let (count, bytes) = reference_scan(&data);
        assert_eq!(
            (
                features.container.strings.total_count,
                features.container.strings.total_bytes
            ),
            (count, bytes),
            "{name}"
        );
    }
}

/// The sample is the §3.3 selection of the whole set: at most 512, longest
/// first, and every entry is a run the file really contains at that offset.
#[test]
fn the_string_sample_points_at_real_bytes() {
    for (name, data, features) in corpus() {
        let sample = &features.container.strings.sample;
        assert!(sample.len() <= 512, "{name}");
        assert!(
            sample.len() as u64 <= features.container.strings.total_count,
            "{name}"
        );
        for string in sample {
            let start = string.file_off as usize;
            let end = start + string.len as usize;
            assert!(end <= data.len(), "{name}: sample runs past EOF");
            let run = &data[start..end];
            let printable = |byte: u8| (0x20..=0x7e).contains(&byte);
            match string.kind {
                exeviz_core::features::StringKind::Ascii => {
                    assert!(run.iter().all(|byte| printable(*byte)), "{name}");
                    assert!(run.len() >= 6, "{name}");
                }
                exeviz_core::features::StringKind::Utf16Le => {
                    assert_eq!(run.len() % 2, 0, "{name}");
                    assert!(
                        run.chunks_exact(2)
                            .all(|unit| printable(unit[0]) && unit[1] == 0),
                        "{name}"
                    );
                }
            }
            // The text is the run's own prefix, escaped and truncated (§4.7).
            assert!(string.text.len() <= 64, "{name}");
            assert!(
                run.starts_with(string.text.as_bytes())
                    || string.kind == exeviz_core::features::StringKind::Utf16Le,
                "{name}: {:?} is not a prefix of the run",
                string.text
            );
        }
    }
}

/// The scanner sees the bytes, not the container: a string in an unmapped
/// overlay is counted like any other, and §4.6 ranks it above `Overlay`.
#[test]
fn strings_in_the_packed_fixture_include_the_dos_stub() {
    let features = analyze("pe/pe64-x86_64-packed.exe");
    assert!(features.container.strings.sample.iter().any(|string| string
        .text
        .contains("This program cannot be run in DOS mode.")));
}

// ---------------------------------------------------------------------------
// §4.9 — the packer heuristic
// ---------------------------------------------------------------------------

/// Exactly one fixture is flagged, it is the packed one, and the detail says
/// which signals fired. A heuristic that fires on ordinary binaries is worse
/// than none, so the negative half is the important half.
#[test]
fn only_the_packed_fixture_is_suspected_of_packing() {
    let mut flagged: Vec<String> = Vec::new();
    for (name, _, features) in corpus() {
        if features
            .warnings
            .iter()
            .any(|warning| warning.code == WarningCode::SuspectedPacker)
        {
            flagged.push(name);
        }
    }
    assert_eq!(flagged, ["pe/pe64-x86_64-packed.exe"]);

    let features = analyze("pe/pe64-x86_64-packed.exe");
    let warning = features
        .warnings
        .iter()
        .find(|warning| warning.code == WarningCode::SuspectedPacker)
        .expect("flagged");
    for expected in [
        "4 of 4",
        "of mapped bytes in windows at or above 7.0 bits",
        "2 import(s)",
        "writable+executable section",
        "packer section name",
    ] {
        assert!(
            warning.detail.contains(expected),
            "detail is missing {expected:?}: {}",
            warning.detail
        );
    }
    // §4.9 and §9.3: a warning, never a failure — the rest of the sidecar is
    // complete.
    assert!(!features.bytes.class_map.is_empty());
    assert!(features.container.strings.total_count > 0);
}

// ---------------------------------------------------------------------------
// Determinism (§10)
// ---------------------------------------------------------------------------

/// Two analyses of one input agree byte for byte, including the class map and
/// the string sample — the properties this PR added.
#[test]
fn classification_and_strings_are_deterministic() {
    for (name, data, features) in corpus() {
        let again = analysis::analyze(&data, &name).expect("parses twice");
        assert_eq!(features.bytes.class_map, again.bytes.class_map, "{name}");
        assert_eq!(
            features.container.strings, again.container.strings,
            "{name}"
        );
        let tallies: BTreeMap<&str, [u64; 13]> = features
            .container
            .sections
            .iter()
            .map(|section| (section.name.as_str(), section.class_tally))
            .collect();
        let tallies_again: BTreeMap<&str, [u64; 13]> = again
            .container
            .sections
            .iter()
            .map(|section| (section.name.as_str(), section.class_tally))
            .collect();
        assert_eq!(tallies, tallies_again, "{name}");
    }
}
