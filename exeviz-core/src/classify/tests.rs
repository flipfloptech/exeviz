//! Unit tests for §4.6's precedence, §3.3's tally and §4.9's heuristic.
//!
//! The images here are hand-built rather than parsed: a `ContainerParse` is an
//! internal representation (§4.1), so a test can state exactly the layout it
//! wants — a zero run inside a header, two sections claiming one byte, an
//! overlay past the last section — without needing a container generator to
//! produce it. The committed corpus covers the parsed path in
//! `tests/analysis_pipeline.rs`.

use super::packer::check;
use super::*;
use crate::bytepass;
use crate::container::{
    ContainerArch, ContainerFormat, FileRange, ParsedImport, ParsedSection, ParsedSegment,
    SegmentRole, PERM_R, PERM_W, PERM_X,
};
use crate::discovery;
use crate::features::limits::ENTROPY_WINDOW_MIN;
use crate::features::WarningCode;
use crate::strings;

/// Where the hand-built images put their first section.
const FILE_BASE: u64 = 0x40;
/// … and the address it is mapped at.
const TEXT_VA: u64 = 0x1000;

/// A hand-built image: bytes plus the tables a parser would have produced.
#[derive(Debug)]
struct Image {
    data: Vec<u8>,
    parse: ContainerParse,
}

impl Image {
    /// An image whose `.text` holds `code`, preceded by a 64-byte header.
    fn new(code: &[u8]) -> Self {
        let mut data = vec![0u8; usize::try_from(FILE_BASE).expect("fits")];
        data.extend_from_slice(code);
        let parse = ContainerParse {
            format: ContainerFormat::Elf64,
            arch: ContainerArch::X86_64,
            little_endian: true,
            entry_va: TEXT_VA,
            image_base: 0,
            sections: vec![ParsedSection {
                name: ".text".to_owned(),
                role: SectionRole::Code,
                va: TEXT_VA,
                vsize: code.len() as u64,
                file: FileRange {
                    start: FILE_BASE,
                    len: code.len() as u64,
                },
                perms: PERM_R | PERM_X,
                raw_type: 1,
                raw_flags: 0,
            }],
            segments: Vec::new(),
            imports: Vec::new(),
            exports: Vec::new(),
            symbols: Vec::new(),
            relocs: Vec::new(),
            exception_table: None,
            tls_directory: None,
            needed_libraries: Vec::new(),
            header_ranges: vec![FileRange {
                start: 0,
                len: FILE_BASE,
            }],
            has_symbols: false,
            warnings: Vec::new(),
        };
        Image { data, parse }
    }

    /// Append a section with the given role and permissions.
    fn with_section(mut self, name: &str, role: SectionRole, perms: u8, bytes: &[u8]) -> Self {
        let start = self.data.len() as u64;
        self.data.extend_from_slice(bytes);
        let va = 0x8000 + start;
        self.parse.sections.push(ParsedSection {
            name: name.to_owned(),
            role,
            va,
            vsize: bytes.len() as u64,
            file: FileRange {
                start,
                len: bytes.len() as u64,
            },
            perms,
            raw_type: 1,
            raw_flags: 0,
        });
        self
    }

    /// Append raw bytes no table maps — a PE-style overlay.
    fn with_overlay(mut self, bytes: &[u8]) -> Self {
        self.data.extend_from_slice(bytes);
        self
    }

    /// Pad the file to the next §3.4 entropy-window boundary, so that a
    /// section added afterwards starts at a window edge.
    fn aligned_to_a_window(mut self) -> Self {
        let window = usize::try_from(ENTROPY_WINDOW_MIN).expect("fits");
        while self.data.len() % window != 0 {
            self.data.push(0x5a);
        }
        self
    }

    /// Classify, running the real byte pass, discovery and string scan first.
    fn classify(&self) -> Classification {
        let bytes = bytepass::run(&self.data);
        let discovered = discovery::run(&self.parse, &self.data, discovery::Options::default());
        let scan = strings::scan(&self.data);
        run(
            &self.parse,
            &self.data,
            &bytes.entropy,
            &bytes.runs,
            &scan.spans,
            &discovered,
        )
    }
}

/// The class of the byte at `offset`, decoded from the RLE.
fn class_at(map: &ClassMap, offset: u64) -> ByteClass {
    let mut cursor = 0u64;
    for run in map.runs().expect("decodes") {
        cursor += u64::from(run.len);
        if offset < cursor {
            return run.class;
        }
    }
    panic!("offset {offset} past the end of the class map");
}

/// `endbr64; xor eax,eax; ret` — seven bytes discovery claims from the entry.
fn leaf() -> Vec<u8> {
    vec![0xf3, 0x0f, 0x1e, 0xfa, 0x31, 0xc0, 0xc3]
}

/// §3.4's two invariants, on every shape this file builds: the map covers the
/// file exactly and its runs are maximal. `finalize()` checks the same thing
/// on the pipeline's output; this checks the classifier alone.
fn assert_gap_free(image: &Image, classified: &Classification) {
    let runs = classified.class_map.runs().expect("decodes");
    let covered: u64 = runs.iter().map(|run| u64::from(run.len)).sum();
    assert_eq!(
        covered,
        image.data.len() as u64,
        "the map must cover the file"
    );
    for pair in runs.windows(2) {
        assert!(
            pair[0].class != pair[1].class || pair[0].len == u32::MAX,
            "adjacent runs share a class: {pair:?}"
        );
    }
    assert!(runs.iter().all(|run| run.len > 0), "zero-length run");
    let total: u64 = classified.totals.iter().sum();
    assert_eq!(total, image.data.len() as u64, "totals must cover the file");
}

// ---------------------------------------------------------------------------
// §4.6 — precedence
// ---------------------------------------------------------------------------

/// The precedence rule, stated as the design states it: a byte that several
/// classifiers claim takes the class of the *first* one.
#[test]
fn header_beats_the_zero_run_inside_it() {
    // The 64-byte header is all zeros, so the byte pass reports a zero run
    // over it — and §4.6 rank 1 beats rank 6.
    let image = Image::new(&leaf());
    let classified = image.classify();
    assert_gap_free(&image, &classified);
    for offset in 0..FILE_BASE {
        assert_eq!(
            class_at(&classified.class_map, offset),
            ByteClass::Header,
            "offset {offset}"
        );
    }
}

/// Rank 4 beats ranks 5–9: the bytes discovery claimed are `Code`, and the
/// executable bytes it did not claim are `CodeUnclaimed`, not `Data`.
#[test]
fn claimed_bytes_are_code_and_the_rest_of_the_section_is_unclaimed() {
    let mut code = leaf();
    // 0xcc padding after the function: rank 6 would call it `PadRun`, but it
    // is not claimed, so rank 8 has it first… except that rank 6 comes first.
    code.extend_from_slice(&[0x90; 8]); // eight nops: no run (< 16 bytes)
    let image = Image::new(&code);
    let classified = image.classify();
    assert_gap_free(&image, &classified);

    for offset in FILE_BASE..FILE_BASE + 7 {
        assert_eq!(
            class_at(&classified.class_map, offset),
            ByteClass::Code,
            "offset {offset} is claimed by the function at the entry"
        );
    }
    for offset in FILE_BASE + 7..FILE_BASE + 15 {
        assert_eq!(
            class_at(&classified.class_map, offset),
            ByteClass::CodeUnclaimed,
            "offset {offset} is executable but unclaimed"
        );
    }
}

/// §4.6 ranks `Code` (4) above the string classes (5), and the case where that
/// matters is real code whose bytes are printable: `53 56 57 5f 5e 5b` is
/// `push rbx; push rsi; push rdi; pop rdi; pop rsi; pop rbx` **and** the
/// six-character ASCII run `SVW_^[`, which is why prologues show up in
/// `strings(1)` output. Claimed code wins.
#[test]
fn printable_instruction_bytes_stay_code() {
    let mut code = vec![0xf3, 0x0f, 0x1e, 0xfa]; // endbr64
    code.extend_from_slice(&[0x53, 0x56, 0x57, 0x5f, 0x5e, 0x5b]); // "SVW_^["
    code.push(0xc3); // ret
    let image = Image::new(&code);
    let classified = image.classify();
    assert_gap_free(&image, &classified);
    // The scanner does detect the run …
    assert_eq!(
        strings::scan(&image.data).sample.total_count,
        1,
        "the six printable bytes are a §4.7 run"
    );
    // … and §4.6 gives those bytes to `Code` anyway.
    for offset in FILE_BASE + 4..FILE_BASE + 10 {
        assert_eq!(
            class_at(&classified.class_map, offset),
            ByteClass::Code,
            "offset {offset}"
        );
    }
    assert_eq!(classified.totals[ByteClass::AsciiString.index()], 0);
}

/// A ≥ 16-byte pad run inside an executable section outranks `CodeUnclaimed`
/// (rank 6 before rank 8) but not `Code` (rank 4).
#[test]
fn a_pad_run_outranks_code_unclaimed_and_loses_to_code() {
    let mut code = leaf();
    code.extend_from_slice(&[0xcc; 32]);
    let image = Image::new(&code);
    let classified = image.classify();
    assert_gap_free(&image, &classified);
    assert_eq!(class_at(&classified.class_map, FILE_BASE), ByteClass::Code);
    assert_eq!(
        class_at(&classified.class_map, FILE_BASE + 8),
        ByteClass::PadRun
    );
}

/// §4.6 ranks `ZeroRun`/`PadRun` (6) above `HighEntropy` (7), and this is the
/// only shape that tells them apart: a run of ≥ 16 identical bytes *inside* a
/// window that still clears §3.6's 7.2-bit threshold.
///
/// It needs a window that really is high-entropy, which at the 256-byte window
/// floor means a permutation of `0..=255` — 256 uniformly random bytes measure
/// ≈ 7.15 bits, below the threshold (the same small-sample artifact
/// `fixtures/generator/src/packed.rs` documents). The 32-byte run costs the
/// window ≈ 0.6 bits and it still clears 7.2.
///
/// The permutation interleaves `i` with `i + 128` so that no two printable
/// bytes are adjacent: the *sorted* permutation contains `0x20..=0x7e`
/// consecutively, which §4.7 detects as a 95-byte ASCII run and §4.6 rank 5
/// then takes before rank 7 is ever consulted — a real precedence, but not
/// the one under test.
#[test]
fn a_pad_run_inside_a_high_entropy_window_stays_a_pad_run() {
    let block: Vec<u8> = (0..128u8).flat_map(|value| [value, value + 128]).collect();
    let mut payload: Vec<u8> = block.iter().chain(block.iter()).copied().collect();
    payload[96..128].fill(0xcc);
    let image = Image::new(&leaf()).aligned_to_a_window().with_section(
        ".packed",
        SectionRole::Data,
        PERM_R,
        &payload,
    );
    let classified = image.classify();
    assert_gap_free(&image, &classified);

    let start = (image.data.len() - payload.len()) as u64;
    assert_eq!(
        class_at(&classified.class_map, start + 32),
        ByteClass::HighEntropy,
        "the payload's window must clear 7.2 bits for this test to mean anything"
    );
    for offset in start + 96..start + 128 {
        assert_eq!(
            class_at(&classified.class_map, offset),
            ByteClass::PadRun,
            "offset {offset}: rank 6 must beat rank 7"
        );
    }
    assert_eq!(classified.totals[ByteClass::PadRun.index()], 32);
}

/// Rank 2 is section-kind driven, and rank 5's strings lose to it: a
/// `.strtab` full of names is `SymbolTable`, not a mosaic of `AsciiString`.
#[test]
fn string_tables_are_metadata_not_strings() {
    let image = Image::new(&leaf()).with_section(
        ".strtab",
        SectionRole::Strings,
        PERM_R,
        b"\0_ZN6exeviz4mainE\0another_symbol_name\0",
    );
    let classified = image.classify();
    assert_gap_free(&image, &classified);
    let start = FILE_BASE + leaf().len() as u64;
    assert_eq!(
        class_at(&classified.class_map, start + 4),
        ByteClass::SymbolTable
    );
    // And a `.rodata` holding the same bytes is not.
    let image = Image::new(&leaf()).with_section(
        ".rodata",
        SectionRole::Rodata,
        PERM_R,
        b"\0_ZN6exeviz4mainE\0another_symbol_name\0",
    );
    let classified = image.classify();
    assert_eq!(
        class_at(&classified.class_map, start + 4),
        ByteClass::AsciiString
    );
}

/// Relocation sections are rank 2 as well, with their own class.
#[test]
fn relocation_sections_are_relocation() {
    let image = Image::new(&leaf()).with_section(
        ".rela.dyn",
        SectionRole::Relocations,
        PERM_R,
        &[0x11u8; 64],
    );
    let classified = image.classify();
    assert_gap_free(&image, &classified);
    let start = FILE_BASE + leaf().len() as u64;
    assert_eq!(
        class_at(&classified.class_map, start + 3),
        ByteClass::Relocation,
        "a 64-byte run of 0x11 is a pad run, and rank 2 beats rank 6"
    );
}

/// Bytes no section and no segment maps are `Overlay` (§3.6 class 12) — the
/// PE overlay, and the rank-10 span that makes the map total.
#[test]
fn unmapped_tail_bytes_are_overlay() {
    // Bytes that trip no other classifier: not a string, not a ≥ 16-byte run,
    // not high entropy.
    let tail: Vec<u8> = (0..12u8).map(|index| 0xa0 + index).collect();
    let image = Image::new(&leaf()).with_overlay(&tail);
    let classified = image.classify();
    assert_gap_free(&image, &classified);
    let overlay_start = FILE_BASE + leaf().len() as u64;
    assert_eq!(
        class_at(&classified.class_map, overlay_start + 1),
        ByteClass::Overlay
    );
    assert_eq!(classified.totals[ByteClass::Overlay.index()], 12);
}

/// `Overlay` is the **last** entry of §4.6's list, so an overlay that is a
/// string, a run or high-entropy carries that class instead — this is the
/// design's order, and it is worth pinning because it is surprising: a
/// compressed PE overlay renders as `HighEntropy`, not as `Overlay`, and only
/// the featureless remainder of an overlay is `Overlay`.
#[test]
fn an_overlay_that_trips_a_higher_rank_takes_that_class() {
    let image = Image::new(&leaf()).with_overlay(b"an installer message in the overlay\0");
    let classified = image.classify();
    assert_gap_free(&image, &classified);
    let overlay_start = FILE_BASE + leaf().len() as u64;
    assert_eq!(
        class_at(&classified.class_map, overlay_start + 1),
        ByteClass::AsciiString,
        "rank 5 outranks rank 10"
    );
    let image = Image::new(&leaf()).with_overlay(&[0u8; 64]);
    assert_eq!(
        class_at(&image.classify().class_map, overlay_start + 1),
        ByteClass::ZeroRun,
        "rank 6 outranks rank 10"
    );
}

/// The documented tie-break at one rank: two overlapping sections of different
/// kinds resolve to the lower §3.6 discriminant, which is a function of the
/// content rather than of table order.
#[test]
fn a_tie_at_one_rank_resolves_to_the_lower_class_discriminant() {
    let mut image = Image::new(&leaf());
    let start = image.data.len() as u64;
    image.data.extend_from_slice(&[0x22u8; 32]);
    for (name, role) in [
        (".symtab", SectionRole::Symbols),
        (".rela.dyn", SectionRole::Relocations),
    ] {
        image.parse.sections.push(ParsedSection {
            name: name.to_owned(),
            role,
            va: 0x9000 + start,
            vsize: 32,
            file: FileRange { start, len: 32 },
            perms: PERM_R,
            raw_type: 1,
            raw_flags: 0,
        });
    }
    let classified = image.classify();
    assert_gap_free(&image, &classified);
    assert_eq!(
        class_at(&classified.class_map, start + 1),
        ByteClass::Relocation,
        "Relocation (4) outranks SymbolTable (5) on a tie"
    );
    // And the same two sections in the other table order give the same answer.
    image.parse.sections.swap(1, 2);
    assert_eq!(
        class_at(&image.classify().class_map, start + 1),
        ByteClass::Relocation
    );
}

/// An image with no usable section table still classifies its executable
/// segment's bytes as code rather than data — the same fallback
/// `ImageView::build` applies in address space.
#[test]
fn segments_are_the_fallback_when_no_section_maps_anything() {
    let mut image = Image::new(&leaf());
    let code_len = leaf().len() as u64;
    image.parse.sections.clear();
    image.parse.segments.push(ParsedSegment {
        role: SegmentRole::Load,
        raw_kind: 1,
        va: TEXT_VA,
        vsize: code_len + 8,
        file: FileRange {
            start: FILE_BASE,
            len: code_len + 8,
        },
        perms: PERM_R | PERM_X,
    });
    image.data.extend_from_slice(&[0x90; 8]);
    let classified = image.classify();
    assert_gap_free(&image, &classified);
    assert_eq!(class_at(&classified.class_map, FILE_BASE), ByteClass::Code);
    assert_eq!(
        class_at(&classified.class_map, FILE_BASE + code_len + 1),
        ByteClass::CodeUnclaimed
    );
}

// ---------------------------------------------------------------------------
// §3.3 — the per-section tally
// ---------------------------------------------------------------------------

/// A section's tally counts every byte of its file range exactly once, so the
/// 13 lanes sum to `file_size`. Sections may overlap, so the tallies as a
/// whole may sum to more than the file — but no single one may.
#[test]
fn every_section_tally_sums_to_its_file_size() {
    let image = Image::new(&leaf())
        .with_section(
            ".rodata",
            SectionRole::Rodata,
            PERM_R,
            b"a string here\0\0\0",
        )
        .with_section(".data", SectionRole::Data, PERM_R | PERM_W, &[0u8; 64])
        .with_section(".symtab", SectionRole::Symbols, 0, &[0x33u8; 48]);
    let classified = image.classify();
    assert_gap_free(&image, &classified);
    assert_eq!(classified.tallies.len(), image.parse.sections.len());
    for (section, tally) in image.parse.sections.iter().zip(&classified.tallies) {
        let sum: u64 = tally.iter().sum();
        assert_eq!(
            sum, section.file.len,
            "{}: tally sums to {sum}, file range is {}",
            section.name, section.file.len
        );
    }
    // The `.symtab` is all metadata, and the `.data` is all zeros.
    let symtab = classified.tallies[3];
    assert_eq!(symtab[ByteClass::SymbolTable.index()], 48);
    let data = classified.tallies[2];
    assert_eq!(data[ByteClass::ZeroRun.index()], 64);
}

/// A section with no file bytes tallies nothing (`.bss` is `SHT_NOBITS`, so
/// every ELF has one).
#[test]
fn a_section_with_no_file_bytes_tallies_zero() {
    let mut image = Image::new(&leaf());
    image.parse.sections.push(ParsedSection {
        name: ".bss".to_owned(),
        role: SectionRole::Bss,
        va: 0x9000,
        vsize: 4_096,
        file: FileRange {
            start: image.data.len() as u64,
            len: 0,
        },
        perms: PERM_R | PERM_W,
        raw_type: 8,
        raw_flags: 0,
    });
    let classified = image.classify();
    assert_eq!(classified.tallies[1], [0; BYTE_CLASS_COUNT]);
}

/// Two sections claiming the same bytes each tally all of them: the tally is
/// per section, and the map underneath is still gap-free.
#[test]
fn overlapping_sections_each_tally_the_shared_bytes() {
    let mut image = Image::new(&leaf());
    let start = image.data.len() as u64;
    image.data.extend_from_slice(&[0x44u8; 32]);
    for name in [".first", ".second"] {
        image.parse.sections.push(ParsedSection {
            name: name.to_owned(),
            role: SectionRole::Data,
            va: 0x9000 + start,
            vsize: 32,
            file: FileRange { start, len: 32 },
            perms: PERM_R,
            raw_type: 1,
            raw_flags: 0,
        });
    }
    let classified = image.classify();
    assert_gap_free(&image, &classified);
    assert_eq!(classified.tallies[1], classified.tallies[2]);
    assert_eq!(classified.tallies[1].iter().sum::<u64>(), 32);
}

// ---------------------------------------------------------------------------
// §4.9 — the packer heuristic
// ---------------------------------------------------------------------------

/// One signal is not enough (§4.9 needs two), and a plain image with a normal
/// import table trips none of them.
#[test]
fn one_signal_does_not_flag_a_packer() {
    let mut image = Image::new(&leaf());
    for symbol in ["puts", "memcpy", "malloc", "free", "abort"] {
        image.parse.imports.push(ParsedImport {
            library: "libc.so.6".into(),
            symbol: symbol.to_owned(),
            slot_va: None,
        });
    }
    let bytes = bytepass::run(&image.data);
    assert_eq!(
        check(&image.parse, &bytes.entropy, image.data.len() as u64),
        None,
        "five imports, no W+X section, no packer name, low entropy"
    );

    // Drop to four imports: signal (b) alone still is not two.
    image.parse.imports.pop();
    let flagged = check(&image.parse, &bytes.entropy, image.data.len() as u64);
    assert_eq!(flagged, None, "one signal must not flag: {flagged:?}");
}

/// §4.9's normative boundary is "at least **two** of" four signals, and this
/// is the case that pins it: exactly two fire.
///
/// Signals (b) "fewer than 5 imports" and (c) "any writable+executable
/// section", with an ordinary section name and low entropy so (a) and (d) stay
/// silent. PR 7's reviewer showed that changing `PACKER_SIGNALS_REQUIRED` from
/// 2 to 3 moved no fixture and failed no test, because the suite bracketed the
/// threshold at {0,1} → no and {3,4} → yes and never touched 2.
#[test]
fn exactly_two_signals_flag() {
    let mut image = Image::new(&leaf()).with_section(
        ".text2",
        SectionRole::Code,
        PERM_R | PERM_W | PERM_X,
        &[0u8; 64],
    );
    for symbol in ["puts", "memcpy", "malloc", "free"] {
        image.parse.imports.push(ParsedImport {
            library: "libc.so.6".into(),
            symbol: symbol.to_owned(),
            slot_va: None,
        });
    }
    let bytes = bytepass::run(&image.data);
    let warning = check(&image.parse, &bytes.entropy, image.data.len() as u64)
        .expect("four imports and a W+X section are two of §4.9's four signals");
    assert!(warning.detail.starts_with("2 of 4"), "{}", warning.detail);
    assert!(warning.detail.contains("4 import(s)"), "{}", warning.detail);
    assert!(
        warning
            .detail
            .contains("writable+executable section \".text2\""),
        "{}",
        warning.detail
    );
    assert!(
        !warning.detail.contains("packer section name"),
        "signal (d) must not fire on an ordinary name: {}",
        warning.detail
    );
    assert!(
        !warning.detail.contains("mapped bytes"),
        "signal (a) must not fire on low-entropy content: {}",
        warning.detail
    );

    // …and one signal short of the boundary is silent: give the image a fifth
    // import and only (c) remains.
    image.parse.imports.push(ParsedImport {
        library: "libc.so.6".into(),
        symbol: "abort".to_owned(),
        slot_va: None,
    });
    assert_eq!(
        check(&image.parse, &bytes.entropy, image.data.len() as u64),
        None,
        "one signal must not flag"
    );
}

/// Three signals flag, and the detail names all three — in a fixed order,
/// because it is a sort key (§3.9).
#[test]
fn three_signals_flag_with_a_deterministic_detail() {
    let mut image =
        Image::new(&leaf()).with_section("UPX1", SectionRole::Code, PERM_R | PERM_W, &[0u8; 16]);
    image.parse.sections[1].perms = PERM_R | PERM_W | PERM_X;
    let bytes = bytepass::run(&image.data);
    let warning = check(&image.parse, &bytes.entropy, image.data.len() as u64)
        .expect("three signals: no imports, W+X, and a packer name");
    assert_eq!(warning.code, WarningCode::SuspectedPacker);
    assert!(warning.detail.starts_with("3 of 4"), "{}", warning.detail);
    assert!(warning.detail.contains("0 import(s)"), "{}", warning.detail);
    assert!(
        warning
            .detail
            .contains("writable+executable section \"UPX1\""),
        "{}",
        warning.detail
    );
    assert!(
        warning.detail.contains("packer section name \"UPX1\""),
        "{}",
        warning.detail
    );
    // Determinism: same input, same string.
    assert_eq!(
        check(&image.parse, &bytes.entropy, image.data.len() as u64),
        Some(warning)
    );
}

/// Signal (a) is measured over *mapped* bytes and over windows, not over the
/// class map: a high-entropy payload that discovery walked still counts.
#[test]
fn the_entropy_signal_measures_mapped_bytes_in_high_windows() {
    // 4 KiB of near-uniform bytes: entropy ≈ 8 bits, well over 7.0.
    let payload: Vec<u8> = (0..4_096u32).map(|index| (index % 256) as u8).collect();
    let image = Image::new(&leaf()).with_section("UPX0", SectionRole::Data, PERM_R, &payload);
    let bytes = bytepass::run(&image.data);
    let warning = check(&image.parse, &bytes.entropy, image.data.len() as u64)
        .expect("high entropy, no imports and a packer name");
    assert!(
        warning
            .detail
            .contains("% of mapped bytes in windows at or above 7.0 bits"),
        "{}",
        warning.detail
    );

    // The same payload as an *overlay* — mapped by nothing — is not counted,
    // so only the name and import signals remain.
    let mut plain = Image::new(&leaf()).with_overlay(&payload);
    for symbol in ["puts", "memcpy", "malloc", "free", "abort"] {
        plain.parse.imports.push(ParsedImport {
            library: "libc.so.6".into(),
            symbol: symbol.to_owned(),
            slot_va: None,
        });
    }
    let bytes = bytepass::run(&plain.data);
    assert_eq!(
        check(&plain.parse, &bytes.entropy, plain.data.len() as u64),
        None,
        "an unmapped overlay is not a mapped byte"
    );
}

// ---------------------------------------------------------------------------
// Determinism and degenerate shapes
// ---------------------------------------------------------------------------

/// The classifier is a pure function of its inputs (§10).
#[test]
fn classification_is_deterministic() {
    let image = Image::new(&leaf())
        .with_section(".rodata", SectionRole::Rodata, PERM_R, b"hello world\0")
        .with_overlay(&[0xff; 64]);
    assert_eq!(image.classify(), image.classify());
}

/// An image with nothing in it still produces a map that covers it.
#[test]
fn degenerate_images_still_produce_a_gap_free_map() {
    let mut image = Image::new(&[]);
    image.parse.sections.clear();
    image.parse.header_ranges.clear();
    let classified = image.classify();
    assert_gap_free(&image, &classified);
    // 64 unmapped zero bytes: rank 6 beats rank 10, so they are a zero run.
    assert_eq!(classified.totals[ByteClass::ZeroRun.index()], FILE_BASE);

    // A header range longer than the file is clamped, not trusted.
    let mut image = Image::new(&[]);
    image.parse.header_ranges = vec![FileRange {
        start: 0,
        len: u64::MAX,
    }];
    let classified = image.classify();
    assert_gap_free(&image, &classified);
    assert_eq!(classified.totals[ByteClass::Header.index()], FILE_BASE);
}
