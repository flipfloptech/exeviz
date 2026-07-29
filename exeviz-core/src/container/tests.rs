//! Unit tests for the clamp/warn policy (§4.1) and the shared helpers.
//!
//! Container-level behavior is covered by the fixture-driven integration
//! tests; what is tested here is the arithmetic that must not overflow and the
//! bookkeeping that must not grow without bound.

use super::*;

fn section(name: &str, start: u64, len: u64) -> ParsedSection {
    ParsedSection {
        name: name.to_owned(),
        role: SectionRole::Other,
        va: 0,
        vsize: len,
        file: FileRange { start, len },
        perms: 0,
        raw_type: 0,
        raw_flags: 0,
    }
}

#[test]
fn clamp_keeps_ranges_inside_the_file() {
    let c = clamp_file_range(10, 20, 100);
    assert_eq!(c.range, FileRange { start: 10, len: 20 });
    assert!(!c.clamped);
    assert!(!c.past_eof);
}

#[test]
fn clamp_shortens_a_range_that_crosses_eof() {
    let c = clamp_file_range(90, 20, 100);
    assert_eq!(c.range, FileRange { start: 90, len: 10 });
    assert!(c.clamped);
    assert!(!c.past_eof);
}

#[test]
fn clamp_empties_a_range_that_starts_past_eof() {
    let c = clamp_file_range(200, 20, 100);
    assert_eq!(c.range, FileRange { start: 100, len: 0 });
    assert!(c.clamped);
    assert!(c.past_eof);
}

#[test]
fn clamp_is_total_over_the_whole_u64_range() {
    // Every combination of extremes, with overflow checks on in the test
    // profile: §9.6 says an overflow here would be a bug, not a bad picture.
    let interesting = [0u64, 1, 2, 4095, u64::MAX / 2, u64::MAX - 1, u64::MAX];
    for &offset in &interesting {
        for &size in &interesting {
            for &file_len in &interesting {
                let c = clamp_file_range(offset, size, file_len);
                assert!(c.range.start <= file_len);
                assert!(c.range.len <= file_len);
                assert!(c.range.end() <= file_len, "{offset} {size} {file_len}");
                assert!(c.range.len <= size);
            }
        }
    }
}

#[test]
fn zero_length_file_admits_no_ranges() {
    let c = clamp_file_range(0, 0, 0);
    assert!(c.range.is_empty());
    assert!(!c.clamped);
    let c = clamp_file_range(0, 1, 0);
    assert!(c.range.is_empty());
    assert!(c.clamped);
}

#[test]
fn vsize_clamp_matches_the_one_gib_rule() {
    assert_eq!(clamp_vsize(0), (0, false));
    assert_eq!(clamp_vsize(VSIZE_CAP), (VSIZE_CAP, false));
    assert_eq!(clamp_vsize(VSIZE_CAP + 1), (VSIZE_CAP, true));
    assert_eq!(clamp_vsize(u64::MAX), (VSIZE_CAP, true));
}

#[test]
fn names_are_truncated_and_never_panic_on_invalid_utf8() {
    let long = vec![b'a'; NAME_LEN_CAP * 3];
    assert_eq!(decode_name(&long).len(), NAME_LEN_CAP);
    // Invalid UTF-8 becomes replacement characters rather than an error.
    assert!(!decode_name(&[0xff, 0xfe, 0x80]).is_empty());
    assert_eq!(decode_name(b""), "");
    // A multi-byte sequence cut by the cap still yields a valid String.
    let mut mixed = vec![b'x'; NAME_LEN_CAP - 1];
    mixed.extend_from_slice("é".as_bytes());
    let decoded = decode_name(&mixed);
    assert!(decoded.len() <= NAME_LEN_CAP + 3);
}

#[test]
fn library_names_fold_to_ascii_lowercase() {
    assert_eq!(fold_library(b"KERNEL32.dll"), "kernel32.dll");
    assert_eq!(fold_library(b"libc.so.6"), "libc.so.6");
    // Non-ASCII bytes are left alone; case folding them is locale-adjacent.
    assert_eq!(fold_library("LIBÉ".as_bytes()), "libÉ");
}

#[test]
fn overlap_detection_ignores_empty_ranges() {
    let mut warnings = Warnings::default();
    let sections = vec![
        section(".text", 0x100, 0x100),
        // A `SHT_NOBITS` section shares its offset with the next section and
        // claims no bytes: not an overlap.
        section(".tbss", 0x200, 0),
        section(".data", 0x200, 0x100),
    ];
    detect_overlaps(&sections, &mut warnings);
    assert!(warnings.into_vec().is_empty());
}

#[test]
fn overlap_detection_reports_one_aggregate_warning() {
    let mut warnings = Warnings::default();
    let sections = vec![
        section(".a", 0x100, 0x100),
        section(".b", 0x180, 0x100),
        section(".c", 0x1c0, 0x100),
    ];
    detect_overlaps(&sections, &mut warnings);
    let list = warnings.into_vec();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].code, ParseWarningCode::OverlappingSections);
    assert!(
        list[0]
            .detail
            .starts_with("2 overlapping file-range pair(s)"),
        "{}",
        list[0].detail
    );
}

#[test]
fn overlap_detection_is_order_independent() {
    let a = vec![section(".a", 0x100, 0x100), section(".b", 0x180, 0x100)];
    let b = vec![section(".b", 0x180, 0x100), section(".a", 0x100, 0x100)];
    let mut wa = Warnings::default();
    let mut wb = Warnings::default();
    detect_overlaps(&a, &mut wa);
    detect_overlaps(&b, &mut wb);
    assert_eq!(wa.into_vec(), wb.into_vec());
}

#[test]
fn count_cap_warns_only_when_it_bites() {
    let mut warnings = Warnings::default();
    assert_eq!(
        cap_count(10, SECTION_COUNT_CAP, "sections", &mut warnings),
        10
    );
    assert!(warnings.into_vec().is_empty());

    let mut warnings = Warnings::default();
    assert_eq!(
        cap_count(
            SECTION_COUNT_CAP + 1,
            SECTION_COUNT_CAP,
            "sections",
            &mut warnings
        ),
        SECTION_COUNT_CAP
    );
    let list = warnings.into_vec();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].code, ParseWarningCode::SectionCountCapReached);
}

#[test]
fn warning_list_is_bounded() {
    let mut warnings = Warnings::default();
    for i in 0..WARNING_CAP * 2 {
        warnings.push(ParseWarningCode::SectionClamped, format!("clamp {i}"));
    }
    let list = warnings.into_vec();
    assert_eq!(list.len(), WARNING_CAP + 1);
    assert_eq!(list.last().unwrap().code, ParseWarningCode::BudgetExhausted);
}

#[test]
fn once_only_warnings_fire_once() {
    let mut warnings = Warnings::default();
    warnings.truncated("first");
    warnings.truncated("second");
    warnings.vsize_clamped("first");
    warnings.vsize_clamped("second");
    let list = warnings.into_vec();
    assert_eq!(list.len(), 2);
    assert_eq!(
        list[0],
        ParseWarning::new(ParseWarningCode::TruncatedFile, "first")
    );
    assert_eq!(
        list[1],
        ParseWarning::new(ParseWarningCode::MalformedSectionTable, "first")
    );
}

#[test]
fn warning_codes_rank_in_schema_order() {
    // §3.9 sorts warnings by "code rank asc", and §3.7 fixes the ranks; the
    // subset declared here must keep that relative order so the mapping in the
    // pipeline PR is a rename and not a reshuffle.
    let ordered = [
        ParseWarningCode::TruncatedFile,
        ParseWarningCode::MalformedSectionTable,
        ParseWarningCode::SectionClamped,
        ParseWarningCode::OverlappingSections,
        ParseWarningCode::MalformedImports,
        ParseWarningCode::MalformedRelocs,
        ParseWarningCode::NoSymbols,
        ParseWarningCode::BudgetExhausted,
        ParseWarningCode::SectionCountCapReached,
    ];
    let mut sorted = ordered;
    sorted.sort();
    assert_eq!(ordered, sorted);
}

#[test]
fn empty_and_unrecognized_inputs_are_typed_errors() {
    assert_eq!(parse(&[]), Err(ContainerError::Empty));
    assert_eq!(parse(b"hello, world"), Err(ContainerError::Unrecognized));
    assert_eq!(parse(&[0u8; 4096]), Err(ContainerError::Unrecognized));
}

#[test]
fn bare_elf_magic_is_a_malformed_elf_header() {
    // `\x7fELF` is a claim no other format makes, so a file carrying it is an
    // ELF whose header did not read — not an unrecognized file.
    match parse(b"\x7fELF") {
        Err(ContainerError::HeaderMalformed {
            format: FormatHint::Elf,
            ..
        }) => {}
        other => panic!("expected an ELF header error, got {other:?}"),
    }
}

#[test]
fn mz_without_a_pe_signature_is_not_a_pe() {
    // DOS, NE, LE and LX executables all start with `MZ`; only the `PE\0\0`
    // signature makes a file a PE (§9.1: "cannot be identified").
    assert_eq!(parse(b"MZ"), Err(ContainerError::Unrecognized));

    let mut ne = vec![0u8; 0x100];
    ne[..2].copy_from_slice(b"MZ");
    ne[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
    ne[0x80..0x82].copy_from_slice(b"NE"); // a 16-bit New Executable
    assert_eq!(parse(&ne), Err(ContainerError::Unrecognized));

    // The same file with a PE signature is a PE with a broken header.
    let mut pe = ne;
    pe[0x80..0x84].copy_from_slice(b"PE\0\0");
    match parse(&pe) {
        Err(ContainerError::HeaderMalformed {
            format: FormatHint::Pe,
            ..
        }) => {}
        other => panic!("expected a PE header error, got {other:?}"),
    }
}

#[test]
fn errors_display_without_panicking() {
    for e in [
        ContainerError::Empty,
        ContainerError::Unrecognized,
        ContainerError::HeaderMalformed {
            format: FormatHint::Elf,
            reason: "test".to_owned(),
        },
        ContainerError::HeaderMalformed {
            format: FormatHint::Pe,
            reason: "test".to_owned(),
        },
    ] {
        assert!(!e.to_string().is_empty());
    }
}

#[test]
fn file_range_end_saturates() {
    let r = FileRange {
        start: u64::MAX,
        len: u64::MAX,
    };
    assert_eq!(r.end(), u64::MAX);
}
