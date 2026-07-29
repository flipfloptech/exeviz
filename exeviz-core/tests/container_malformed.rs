//! The degrade paths (§4.1, §9.1).
//!
//! One rule governs all of it: after the format is identified, nothing is
//! fatal. Each test names the lie the fixture tells, the warning it must
//! produce, and the clamped value the rest of the pipeline gets to work with.

// The container parser lives behind the `analysis` feature (§2.3), so this
// whole target compiles away in the types-only view `exeviz-render` sees.
#![cfg(feature = "analysis")]

mod common;

use common::fixture;
use exeviz_core::container::{
    self, ContainerError, ContainerParse, FormatHint, ParseWarningCode, VSIZE_CAP,
};

fn parse(name: &str) -> ContainerParse {
    let data = fixture(name);
    container::parse(&data).unwrap_or_else(|e| panic!("{name} must degrade rather than fail: {e}"))
}

/// Every invariant the rest of the pipeline is allowed to assume.
fn assert_clamped(p: &ContainerParse, file_len: u64) {
    for s in &p.sections {
        assert!(
            s.file.end() <= file_len,
            "section {:?} escapes the file",
            s.name
        );
        assert!(
            s.vsize <= VSIZE_CAP,
            "section {:?} vsize {} over cap",
            s.name,
            s.vsize
        );
    }
    for s in &p.segments {
        assert!(
            s.file.end() <= file_len,
            "segment {:?} escapes the file",
            s.role
        );
        assert!(s.vsize <= VSIZE_CAP);
    }
    for h in &p.header_ranges {
        assert!(h.end() <= file_len);
    }
    assert!(p.sections.len() <= container::SECTION_COUNT_CAP);
    assert!(p.segments.len() <= container::SEGMENT_COUNT_CAP);
    assert!(p.imports.len() <= container::IMPORT_CAP);
    assert!(p.exports.len() <= container::EXPORT_CAP);
    assert!(p.relocs.len() <= container::RELOC_CAP);
    assert!(p.warnings.len() <= container::WARNING_CAP + 1);
}

#[test]
fn empty_file_is_an_input_error() {
    let data = fixture("malformed/empty.bin");
    assert!(data.is_empty());
    assert_eq!(container::parse(&data), Err(ContainerError::Empty));
}

#[test]
fn a_file_that_is_not_a_container_is_an_input_error() {
    // §9.1: exeviz is a portrait tool for programs; the bag-of-bytes portrait
    // is opt-in through `--raw-salvage` (§4.10), not a silent fallback.
    let data = fixture("malformed/not-a-container.bin");
    assert_eq!(container::parse(&data), Err(ContainerError::Unrecognized));
}

#[test]
fn a_truncated_elf_header_is_an_input_error_naming_elf() {
    let data = fixture("malformed/elf64-header-truncated.elf");
    match container::parse(&data) {
        Err(ContainerError::HeaderMalformed {
            format: FormatHint::Elf,
            reason,
        }) => {
            assert!(!reason.is_empty());
        }
        other => panic!("expected an ELF header error, got {other:?}"),
    }
}

#[test]
fn truncated_section_header_table_degrades_to_no_sections() {
    let name = "malformed/elf64-truncated-shdr.elf";
    let p = parse(name);
    assert_clamped(&p, fixture(name).len() as u64);
    assert!(p.has_warning(ParseWarningCode::MalformedSectionTable));
    assert!(p.has_warning(ParseWarningCode::TruncatedFile));
    assert!(p.sections.is_empty());
    // The program header table is independent, and survives.
    assert!(
        !p.segments.is_empty(),
        "segments must not be lost with the section table"
    );
    assert!(p.entry_va != 0);
}

#[test]
fn ranges_crossing_eof_are_clamped_and_recorded() {
    let name = "malformed/elf64-section-past-eof.elf";
    let data = fixture(name);
    let p = parse(name);
    assert_clamped(&p, data.len() as u64);
    assert!(p.has_warning(ParseWarningCode::SectionClamped));
    assert!(p.has_warning(ParseWarningCode::TruncatedFile));

    // The section that starts past EOF keeps its identity and loses its bytes.
    let text = p
        .sections
        .iter()
        .find(|s| s.name == ".text")
        .expect(".text");
    assert_eq!(text.file.len, 0);
    assert_eq!(text.file.start, data.len() as u64);
    // The section that crosses EOF keeps the part that exists.
    let rodata = p
        .sections
        .iter()
        .find(|s| s.name == ".rodata")
        .expect(".rodata");
    assert!(rodata.file.len > 0);
    assert_eq!(rodata.file.end(), data.len() as u64);
    // A segment claiming more file bytes than exist is clamped too.
    assert!(p.segments.iter().any(|s| s.file.end() == data.len() as u64));

    // Exactly one `SectionClamped` per offending entry (§4.1: "records each").
    let clamped = p
        .warnings
        .iter()
        .filter(|w| w.code == ParseWarningCode::SectionClamped)
        .count();
    assert_eq!(
        clamped, 3,
        "one per clamped section and segment: {:?}",
        p.warnings
    );
}

#[test]
fn overlapping_sections_are_kept_and_reported() {
    let name = "malformed/elf64-overlapping-sections.elf";
    let p = parse(name);
    assert_clamped(&p, fixture(name).len() as u64);
    assert!(p.has_warning(ParseWarningCode::OverlappingSections));
    // §4.1 permits overlaps: both sections keep their claims, and byte
    // attribution resolves them later, first-claim in §3.9 order.
    let text = p
        .sections
        .iter()
        .find(|s| s.name == ".text")
        .expect(".text");
    let rodata = p
        .sections
        .iter()
        .find(|s| s.name == ".rodata")
        .expect(".rodata");
    assert!(rodata.file.start < text.file.end());
    assert!(rodata.file.len > 0 && text.file.len > 0);
}

#[test]
fn absurd_virtual_sizes_are_clamped_to_one_gib() {
    let name = "malformed/elf64-huge-sizes.elf";
    let data = fixture(name);
    let p = parse(name);
    assert_clamped(&p, data.len() as u64);
    assert!(p.has_warning(ParseWarningCode::MalformedSectionTable));

    let bss = p.sections.iter().find(|s| s.name == ".bss").expect(".bss");
    assert_eq!(bss.vsize, VSIZE_CAP);
    assert_eq!(
        bss.file.len, 0,
        "SHT_NOBITS claims no file bytes however large it says it is"
    );

    let data_sec = p
        .sections
        .iter()
        .find(|s| s.name == ".data")
        .expect(".data");
    assert_eq!(data_sec.vsize, VSIZE_CAP);
    assert_eq!(data_sec.file.end(), data.len() as u64);
    assert!(p.has_warning(ParseWarningCode::SectionClamped));
    assert!(p.segments.iter().any(|s| s.vsize == VSIZE_CAP));
}

#[test]
fn zero_sizes_are_legal_and_quiet() {
    let name = "malformed/elf64-zero-vsize.elf";
    let p = parse(name);
    assert_clamped(&p, fixture(name).len() as u64);
    // Nothing here is a lie the parser has to correct, so nothing is reported;
    // the point of the fixture is that empty sections do not break anything
    // downstream (a zero-length range is still a valid range).
    for name in [".text", ".rodata", ".data", ".bss"] {
        let s = p.sections.iter().find(|s| s.name == name).expect(name);
        assert_eq!(s.vsize, 0);
        assert_eq!(s.file.len, 0);
    }
    assert!(p.segments.iter().any(|s| s.vsize == 0 && s.file.len == 0));
}

#[test]
fn an_unreadable_import_table_empties_imports_and_warns() {
    let name = "malformed/elf64-truncated-imports.elf";
    let p = parse(name);
    assert_clamped(&p, fixture(name).len() as u64);
    assert!(p.has_warning(ParseWarningCode::MalformedImports));
    assert!(p.imports.is_empty());
    assert!(p.exports.is_empty());
    // Everything not downstream of `.dynsym` survives.
    assert!(!p.sections.is_empty());
    assert!(!p.relocs.is_empty());
    assert!(p.has_symbols, ".symtab is still readable");
}

#[test]
fn an_unreadable_section_name_table_costs_only_the_names() {
    let name = "malformed/elf64-bad-shstrndx.elf";
    let p = parse(name);
    assert_clamped(&p, fixture(name).len() as u64);
    assert!(p.has_warning(ParseWarningCode::MalformedSectionTable));
    // `object`'s `sections()` reads the headers and the name table together
    // and fails on either; §4.1 wants finer degradation than that, so the
    // headers survive with empty names.
    assert_eq!(p.sections.len(), 28);
    assert!(p.sections.iter().all(|s| s.name.is_empty()));
    assert_eq!(
        p.warnings
            .iter()
            .filter(|w| w.code == ParseWarningCode::MalformedSectionTable)
            .count(),
        2,
        "one for the name table, one counting the sections it cost: {:?}",
        p.warnings
    );
    // Everything that does not depend on names still works.
    assert!(!p.segments.is_empty());
    assert!(!p.relocs.is_empty());
    assert!(!p.imports.is_empty());
    assert!(p.has_symbols);
    assert!(
        p.sections.iter().any(|s| s.perms & 0b001 != 0),
        "code is still code"
    );
}

#[test]
fn a_section_count_over_the_cap_is_truncated_in_table_order() {
    let name = "malformed/elf32-absurd-shnum.elf";
    let data = fixture(name);
    let p = parse(name);
    assert_clamped(&p, data.len() as u64);
    assert!(p.has_warning(ParseWarningCode::SectionCountCapReached));
    assert_eq!(p.sections.len(), container::SECTION_COUNT_CAP);
    // "in table order" — the retained sections are the first ones, so the
    // null section (index 0) is still first.
    assert!(p.sections[0].name.is_empty());
    assert_eq!(p.sections[1].name, ".filler");
}

#[test]
fn pe_ranges_crossing_eof_are_clamped() {
    let name = "malformed/pe64-section-past-eof.exe";
    let data = fixture(name);
    let p = parse(name);
    assert_clamped(&p, data.len() as u64);
    assert!(p.has_warning(ParseWarningCode::SectionClamped));
    assert!(p.has_warning(ParseWarningCode::TruncatedFile));
    let rdata = p
        .sections
        .iter()
        .find(|s| s.name == ".rdata")
        .expect(".rdata");
    assert_eq!(rdata.file.len, 0);
    // The import directory lives in the section that just lost its bytes, so
    // imports degrade with it — and say so.
    assert!(p.imports.is_empty());
    assert!(p.has_warning(ParseWarningCode::MalformedImports));
    // Relocations live elsewhere and survive.
    assert!(!p.relocs.is_empty());
}

#[test]
fn pe_absurd_virtual_sizes_are_clamped() {
    let name = "malformed/pe64-huge-sizes.exe";
    let p = parse(name);
    assert_clamped(&p, fixture(name).len() as u64);
    assert!(p.has_warning(ParseWarningCode::MalformedSectionTable));
    assert!(p.sections.iter().any(|s| s.vsize == VSIZE_CAP));
    // The `.text` RVA plus its virtual size overflows 32 bits; the VA is
    // still a sane absolute address and nothing overflowed on the way.
    let text = p
        .sections
        .iter()
        .find(|s| s.name == ".text")
        .expect(".text");
    assert!(text.va >= p.image_base);
}

#[test]
fn pe_overlapping_sections_are_reported() {
    let name = "malformed/pe64-overlapping-sections.exe";
    let p = parse(name);
    assert_clamped(&p, fixture(name).len() as u64);
    assert!(p.has_warning(ParseWarningCode::OverlappingSections));
}

#[test]
fn pe_data_directories_pointing_nowhere_empty_their_tables() {
    let name = "malformed/pe64-bad-datadirs.exe";
    let p = parse(name);
    assert_clamped(&p, fixture(name).len() as u64);
    assert!(p.imports.is_empty());
    assert!(p.exports.is_empty());
    assert!(p.relocs.is_empty());
    assert!(p.has_warning(ParseWarningCode::MalformedImports));
    assert!(p.has_warning(ParseWarningCode::MalformedRelocs));
    // Each directory is reported separately — import, delay-load import,
    // export and relocation — rather than one table's failure hiding the rest.
    let details: Vec<&str> = p.warnings.iter().map(|w| w.detail.as_str()).collect();
    for what in [
        "import directory",
        "delay-load import directory",
        "export directory",
        "base relocation directory",
    ] {
        assert!(
            details.iter().any(|d| d.starts_with(what)),
            "{what} should be reported: {details:?}"
        );
    }
    // The sections themselves are fine, so the picture still has structure.
    assert_eq!(p.sections.len(), 5);
}

#[test]
fn a_pe_truncated_inside_its_section_table_still_identifies() {
    let name = "malformed/pe64-truncated.exe";
    let p = parse(name);
    assert_clamped(&p, fixture(name).len() as u64);
    assert!(p.has_warning(ParseWarningCode::MalformedSectionTable));
    assert!(p.has_warning(ParseWarningCode::TruncatedFile));
    assert!(p.sections.is_empty());
    assert!(p.segments.is_empty());
    // Identification survived: format, arch, image base and entry all came
    // from the headers that *were* readable.
    assert_eq!(p.image_base, 0x1_4000_0000);
    assert!(p.entry_va > p.image_base);
}

#[test]
fn every_malformed_fixture_either_degrades_or_fails_cleanly() {
    for (name, data) in common::all_fixtures() {
        match container::parse(&data) {
            Ok(p) => assert_clamped(&p, data.len() as u64),
            Err(e) => {
                // Only identification may fail, and only for the three
                // fixtures that are not containers.
                assert!(
                    matches!(
                        e,
                        ContainerError::Empty
                            | ContainerError::Unrecognized
                            | ContainerError::HeaderMalformed { .. }
                    ),
                    "{name}: {e}"
                );
                assert!(
                    name.starts_with("malformed/"),
                    "{name} should have parsed: {e}"
                );
            }
        }
    }
}
