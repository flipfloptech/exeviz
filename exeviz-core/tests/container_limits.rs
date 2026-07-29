//! Caps and budgets: the bounds that stand between a small hostile file and a
//! large resource bill (§9.6, §12.1).
//!
//! Every input here is generated in memory by `exeviz-fixtures::stress` and
//! thrown away — they are megabytes of table with nothing to look at, and
//! committing them would put that in git for the sake of a few milliseconds of
//! test. What each one costs the parser is the point, and each test states the
//! measurement that motivated it.

// The container parser lives behind the `analysis` feature (§2.3), so this
// whole target compiles away in the types-only view `exeviz-render` sees.
#![cfg(feature = "analysis")]

use exeviz_core::container::{
    self, ContainerParse, ParseWarningCode, EXPORT_CAP, IMPORT_CAP, NAME_BYTES_BUDGET, RELOC_CAP,
};
use exeviz_fixtures::stress::{self, PeImportStress, VerneedStorm};

fn parse(data: &[u8]) -> ContainerParse {
    container::parse(data).expect("stress inputs are well-formed containers")
}

/// Total bytes of every name the parse retained.
fn name_bytes(p: &ContainerParse) -> usize {
    p.sections.iter().map(|s| s.name.len()).sum::<usize>()
        + p.imports.iter().map(|i| i.symbol.len()).sum::<usize>()
        + p.exports.iter().map(|e| e.name.len()).sum::<usize>()
        + p.needed_libraries.iter().map(String::len).sum::<usize>()
}

fn budget_warning(p: &ContainerParse, needle: &str) -> bool {
    p.warnings
        .iter()
        .any(|w| w.code == ParseWarningCode::BudgetExhausted && w.detail.contains(needle))
}

/// The import cap must bound entries **examined**, not entries kept.
///
/// This is the regression test for a Θ(n²) walk: 7,500 descriptors sharing one
/// 75,000-entry thunk list, every name unreadable. Because a failed lookup
/// pushed no import, an output-only cap never fired and the parser did
/// 5.6×10⁸ lookups — 733 KiB of input, 17.6 s of parse, and 16,385 formatted
/// warnings. The `BudgetExhausted` assertion below is what proves the walk
/// stopped: it can only appear if the cap bit, and the cap can only bite if
/// failed lookups pay for themselves.
#[test]
fn import_walk_stops_at_the_cap_when_every_name_is_unreadable() {
    let data = stress::pe64_imports(&PeImportStress {
        descriptors: 7_500,
        thunks: 75_000,
        name_len: 0, // every thunk points at an unmapped RVA
        dll_name_len: 8,
    });
    assert!(
        data.len() < 1024 * 1024,
        "the input is small: {} bytes",
        data.len()
    );

    let p = parse(&data);
    assert!(
        budget_warning(&p, "imports truncated"),
        "the examined-entry cap must fire: {:?}",
        p.warnings
    );
    assert!(
        p.imports.is_empty(),
        "no name resolved, so no import is recorded"
    );
    // One warning per failed lookup is its own amplification; they are counted.
    assert!(
        p.warnings.len() <= 8,
        "failures must aggregate, not accumulate: {:?}",
        p.warnings
    );
    assert!(
        p.warnings.iter().any(
            |w| w.code == ParseWarningCode::MalformedImports && w.detail.contains("unreadable")
        ),
        "the failures are still reported, once: {:?}",
        p.warnings
    );
}

/// The same shape with *readable* names: the cap bounds what is kept too.
#[test]
fn import_cap_bounds_retained_imports() {
    let data = stress::pe64_imports(&PeImportStress {
        descriptors: 4,
        thunks: 300_000,
        name_len: 8,
        dll_name_len: 12,
    });
    let p = parse(&data);
    assert!(p.imports.len() <= IMPORT_CAP);
    assert_eq!(
        p.imports.len(),
        IMPORT_CAP - 1,
        "one charge went to the descriptor"
    );
    assert!(budget_warning(&p, "imports truncated"));
}

/// A 2.4 MiB file must not cost gigabytes of names.
///
/// Measured before the budget existed: 300,000 thunks pointing at one
/// 4,000-byte name reached 1,032 MiB peak RSS, and 2,028 MiB once the DLL name
/// was long too (the library was cloned per import). §12.1 allows input + 400
/// MiB. Now the names are budgeted and the library is interned.
#[test]
fn name_budget_bounds_total_name_bytes() {
    let data = stress::pe64_imports(&PeImportStress {
        descriptors: 1,
        thunks: 300_000,
        name_len: 4_000,
        dll_name_len: 4_000,
    });
    let p = parse(&data);
    assert!(
        budget_warning(&p, "name storage exhausted"),
        "the name budget must fire: {:?}",
        p.warnings
    );
    assert!(
        name_bytes(&p) <= NAME_BYTES_BUDGET,
        "retained {} name bytes, budget is {NAME_BYTES_BUDGET}",
        name_bytes(&p)
    );
    // 16 MiB / 4,000 bytes per name — the budget, not the count cap, is what
    // stopped this one.
    assert!(
        p.imports.len() < IMPORT_CAP / 8,
        "kept {} imports",
        p.imports.len()
    );
    assert!(
        !p.imports.is_empty(),
        "the budget truncates, it does not empty"
    );
}

/// One DLL name costs one allocation however many imports come from it, and
/// however many descriptors name it.
///
/// Three descriptors, so the assertion spans descriptor boundaries: an
/// implementation that allocated per *descriptor* rather than interning would
/// pass a single-descriptor test and still cost a 4,000-byte DLL name once per
/// descriptor on a hostile file.
#[test]
fn library_names_are_interned() {
    let data = stress::pe64_imports(&PeImportStress {
        descriptors: 3,
        thunks: 5_000,
        name_len: 16,
        dll_name_len: 200,
    });
    let p = parse(&data);
    assert_eq!(p.imports.len(), 3 * 5_000);
    let first = &p.imports[0].library;
    assert_eq!(first.len(), 200);
    for import in &p.imports {
        assert!(
            std::sync::Arc::ptr_eq(first, &import.library),
            "every import from one DLL must share one allocation"
        );
    }
}

/// Tens of thousands of *distinct* libraries, arriving in the worst order for
/// an ordered container.
///
/// `IMPORT_CAP` charges one entry per descriptor, so a PE may name 262,144
/// distinct DLLs; interning them in a sorted `Vec` inserts every descending
/// name at index 0 and memmoves the whole table, which is quadratic (measured,
/// release: 4.3 s at the cap against 0.06 s for the `BTreeSet` that replaced
/// it). The asymptote itself is not asserted here — `Instant` is lint-banned
/// outside benches (§10), and PR 15 owns benchmarks — so what this pins is
/// that the interner still answers correctly at that scale, which is the part
/// a future rewrite could break silently.
#[test]
fn many_distinct_libraries_intern_correctly() {
    let count = 60_000;
    let p = parse(&stress::pe64_descending_libraries(count));
    assert_eq!(p.imports.len(), count, "one import per descriptor");
    assert!(
        !budget_warning(&p, "imports truncated"),
        "three charges per descriptor stays under the cap: {:?}",
        p.warnings
    );
    // Descriptors are in table order and the names descend, so import i names
    // library `count - 1 - i` — every one distinct, none confused with its
    // neighbours by the ordered lookup.
    for (i, import) in p.imports.iter().enumerate() {
        assert_eq!(&*import.library, &format!("l{:06}.dll", count - 1 - i));
        assert_eq!(import.symbol, "func");
    }
}

#[test]
fn export_cap_bounds_examined_entries() {
    let data = stress::pe64_exports(300_000, 8);
    let p = parse(&data);
    assert_eq!(p.exports.len(), EXPORT_CAP);
    assert!(budget_warning(&p, "exports truncated"));
    assert!(name_bytes(&p) <= NAME_BYTES_BUDGET);
}

/// The export cap has to bite *before* the address table is materialized.
///
/// `object`'s `ExportTable::exports()` builds one ~48-byte record per
/// address-table entry, so a PE declaring 26 M addresses — 100 MiB of file,
/// 4 bytes each — cost 1,721 MiB of resident memory to produce at most
/// `EXPORT_CAP` exports (§12.1 allows input + 400 MiB). This input is the same
/// shape at 1/26th the size; what it pins is that the retained count is the
/// cap and the walk reports it, which is only possible if the parser consumes
/// the address table itself.
#[test]
fn export_addresses_are_capped_before_they_are_materialized() {
    let data = stress::pe64_export_addresses(1_000_000);
    let p = parse(&data);
    assert_eq!(p.exports.len(), EXPORT_CAP);
    assert!(budget_warning(&p, "exports truncated"), "{:?}", p.warnings);
    // No name table at all: every export is recorded by ordinal, from the
    // directory's ordinal base of 1.
    assert_eq!(p.exports[0].name, "#1");
    assert_eq!(p.exports[EXPORT_CAP - 1].name, format!("#{EXPORT_CAP}"));
    assert!(p.exports.iter().all(|e| !e.forwarded));
}

/// Export names are read within a bounded window rather than scanned to the
/// first NUL in the directory.
///
/// `name_from_pointer` scans as far as it must and nothing bounds that, which
/// costs twice. A name with no terminator at all makes it fail, and failing a
/// name fails the whole export table — 2,000 exports lost to one bad string,
/// where §4.1 asks for the name to be lost and the table kept. And with every
/// name pointer aimed at one long string the cost is `names × string length`:
/// quadratic in file size, measured at 4.4 s for 4.9 MiB and ≈ 31 min
/// extrapolated to 100 MiB. A name is truncated to `NAME_LEN_CAP` anyway, so
/// that is how far the read goes.
#[test]
fn export_names_are_read_within_a_bounded_window() {
    // 2,000 name pointers at one 1 MiB string that runs off the end of the
    // section without a NUL.
    let data = stress::pe64_exports_unterminated(2_000, 1024 * 1024);
    let p = parse(&data);
    assert_eq!(
        p.exports.len(),
        2_000,
        "an unterminated name costs the name, not the table: {:?}",
        p.warnings
    );
    assert!(
        p.exports.iter().all(|e| e.name.len() == 4_096),
        "every name is truncated at NAME_LEN_CAP"
    );

    assert!(p.exports.iter().all(|e| !e.forwarded));

    // More of the same shape: names are charged as they are read, so the name
    // budget — not the length of the string — is what ends the walk.
    let data = stress::pe64_exports_unterminated(20_000, 4 * 1024 * 1024);
    let p = parse(&data);
    assert!(
        budget_warning(&p, "name storage exhausted"),
        "{:?}",
        p.warnings
    );
    // The budget buys 4,096-byte names until it is spent, less the six bytes
    // the one section name took first.
    assert_eq!(
        p.exports.len(),
        (NAME_BYTES_BUDGET - ".rdata".len()) / 4_096
    );
}

#[test]
fn export_names_share_the_name_budget() {
    let data = stress::pe64_exports(300_000, 4_000);
    let p = parse(&data);
    assert!(
        budget_warning(&p, "name storage exhausted"),
        "{:?}",
        p.warnings
    );
    assert!(name_bytes(&p) <= NAME_BYTES_BUDGET);
    assert!(p.exports.len() < EXPORT_CAP);
}

/// `SHT_RELR` is the densest relocation encoding there is: one 8-byte bitmap
/// word describes 63 relocations, so 1.5 MiB of section reaches the cap.
#[test]
fn reloc_cap_bounds_retained_relocations() {
    let data = stress::elf64_relr(200_000);
    let p = parse(&data);
    assert_eq!(p.relocs.len(), RELOC_CAP);
    assert!(
        budget_warning(&p, "relocations truncated"),
        "{:?}",
        p.warnings
    );
}

/// The same cap on the `SHT_RELA` path, reached the way a hostile file would:
/// many section headers pointing at one relocation blob. Overlapping section
/// file ranges are legal (§4.1), so this is amplification, not malformation —
/// 2,000 headers × 3,000 entries describes 6,000,000 relocations from a 72 KiB
/// blob, and the section-count cap alone would not have stopped it.
#[test]
fn reloc_cap_bounds_the_rela_path_too() {
    let data = stress::elf64_shared_rela(2_000, 3_000);
    assert!(data.len() < 1024 * 1024, "input is {} bytes", data.len());
    let p = parse(&data);
    assert_eq!(p.relocs.len(), RELOC_CAP);
    assert!(
        budget_warning(&p, "relocations truncated"),
        "{:?}",
        p.warnings
    );
}

/// The same amplification on the `SHT_RELR` path, with bitmaps that decode to
/// **nothing**.
///
/// `RELOC_CAP` used to be consulted only where a relocation was pushed, so a
/// bitmap word with no bits set bought 63 loop iterations for free. 4,096
/// section headers sharing one 100,000-word blob is 1.01 MiB of file and was
/// 8.4 s of parse — with no `BudgetExhausted`, because the cap never fired.
/// The assertion that matters is the warning: it can only appear if examined
/// words are charged.
#[test]
fn reloc_cap_bounds_the_relr_path_when_no_bitmap_yields_anything() {
    let data = stress::elf64_shared_relr(container::SECTION_COUNT_CAP, 100_000);
    assert!(
        data.len() < 2 * 1024 * 1024,
        "the input is small: {} bytes",
        data.len()
    );
    let p = parse(&data);
    assert!(
        budget_warning(&p, "relocations truncated"),
        "the examined-word cap must fire: {:?}",
        p.warnings
    );
    // One address word per section header, and nothing from the bitmaps.
    assert!(
        p.relocs.len() < 100,
        "zero-bit bitmaps produce no relocations: {}",
        p.relocs.len()
    );
    assert!(p.relocs.iter().all(|r| r.raw_type == 8));
}

/// Charging examined words must not cost a *dense* `SHT_RELR` section its
/// output: `libwireshark.so` walks 4,764,879 bit positions to emit 1,934,855
/// real relocations, so a cap that counted bit positions would truncate a real
/// file. Words are cheap (75,671 in that same file); relocations are what the
/// output cap is for.
#[test]
fn dense_relr_bitmaps_still_fill_the_output_cap() {
    let data = stress::elf64_relr(200_000);
    let p = parse(&data);
    assert_eq!(p.relocs.len(), RELOC_CAP);
    assert!(budget_warning(&p, "relocations truncated"));
}

/// Relocations may only come from sections the parse actually reports.
///
/// §4.6 attributes relocation bytes to sections, so a relocation from section
/// 9,000 of a file whose section list stops at 4,096 has nowhere to land.
#[test]
fn relocations_respect_the_section_count_cap() {
    let sections = container::SECTION_COUNT_CAP + 500;
    let data = stress::elf64_shared_rela(sections, 10);
    let p = parse(&data);
    assert_eq!(p.sections.len(), container::SECTION_COUNT_CAP);
    // The null section is section 0, so 4,095 of the retained headers carry
    // relocations, each with the same 10 entries.
    assert_eq!(p.relocs.len(), (container::SECTION_COUNT_CAP - 1) * 10);
    assert!(p.has_warning(ParseWarningCode::SectionCountCapReached));
}

/// The ELF side has the same caps and shares the same budget.
#[test]
fn elf_import_cap_and_name_budget() {
    let capped = stress::elf64_dynsym_imports(300_000, 8);
    let p = parse(&capped);
    assert_eq!(p.imports.len(), IMPORT_CAP);
    assert!(budget_warning(&p, "imports truncated"));

    let budgeted = stress::elf64_dynsym_imports(300_000, 4_000);
    let p = parse(&budgeted);
    assert!(
        budget_warning(&p, "name storage exhausted"),
        "{:?}",
        p.warnings
    );
    assert!(name_bytes(&p) <= NAME_BYTES_BUDGET);
    assert!(p.imports.len() < IMPORT_CAP / 8);
}

/// Every cap saturated at once, which is the shape §12.1's RSS budget has to
/// survive. Measured peak RSS for this input: 131 MiB, against a budget of
/// input + 400 MiB.
#[test]
fn all_caps_together_stay_bounded() {
    let data = stress::elf64_worst_case(200_000, 600_000, 32);
    let p = parse(&data);
    assert_eq!(p.relocs.len(), RELOC_CAP);
    assert_eq!(p.imports.len(), IMPORT_CAP);
    assert!(p.exports.len() <= EXPORT_CAP);
    assert!(name_bytes(&p) <= NAME_BYTES_BUDGET);
    assert!(p.warnings.len() <= container::WARNING_CAP + 1);
    // Parsing twice must still agree: caps are consumed in table order, so
    // which entries survive is a function of the bytes alone (§10).
    assert_eq!(p, parse(&data));
}

/// The symbol-version table is the densest amplifier in the format, and it
/// used to be walked by `object` with no bound in any of three directions.
///
/// This is the shape that took **18 s to parse 72 KiB** silently: 256
/// `Verneed` records claiming 65,535 auxiliary entries each, every `vn_file`
/// and `vna_name` pointing at offset 0 of a `.dynstr` with no terminator at
/// all. Two things must now be true of it — the parse keeps the version
/// attribution (a name with no terminator costs the name, not the table, and
/// `object` lost the whole table), and the name it keeps is bounded.
#[test]
fn version_table_names_are_read_within_a_bounded_window() {
    let data = stress::elf64_verneed_storm(&VerneedStorm {
        verneeds: 256,
        aux: 65_535,
        dynstr_len: 64 * 1024,
        terminated: false,
        symbol_index: 2, // defined by the first record
    });
    assert!(data.len() < 128 * 1024, "input is {} bytes", data.len());

    let p = parse(&data);
    // The versioned symbol is still attributed: `object` refused every name in
    // the table and lost the whole thing with them.
    let attributed = p
        .imports
        .iter()
        .find(|i| !i.library.is_empty())
        .unwrap_or_else(|| panic!("no import kept its version: {:?}", p.warnings));
    assert!(attributed.library.len() <= container::LIBRARY_NAME_CAP);
    assert!(p
        .imports
        .iter()
        .all(|i| i.symbol.len() <= container::NAME_LEN_CAP));
}

/// …and the records themselves are charged, so a chain of them cannot buy
/// unbounded work either.
///
/// Every record in this chain redefines the same version index, and the last
/// one names a different library — so the library the symbol ends up with says
/// whether the walk stopped at its cap or ran the whole 8,192-record chain.
#[test]
fn version_table_records_are_capped() {
    // Each of the 8,192 records charges two entries (itself and its one
    // auxiliary record), so the cap stops the walk around record 2,048. The
    // symbol references an index only record 3,000 defines: whether it comes
    // back attributed is whether the walk ran past the cap.
    let data = stress::elf64_verneed_storm(&VerneedStorm {
        verneeds: 8_192,
        aux: 1,
        dynstr_len: 4_096,
        terminated: true,
        symbol_index: 3_002,
    });
    let p = parse(&data);
    assert!(
        budget_warning(&p, "symbol version table truncated"),
        "the version-record cap must fire: {:?}",
        p.warnings
    );
    assert!(
        p.imports.iter().all(|i| i.library.is_empty()),
        "a version index past the cap is not resolvable: {:?}",
        p.imports
    );

    // The same chain, with the symbol referencing an index the walk does
    // reach, still resolves — the cap truncates, it does not disable.
    let data = stress::elf64_verneed_storm(&VerneedStorm {
        verneeds: 8_192,
        aux: 1,
        dynstr_len: 4_096,
        terminated: true,
        symbol_index: 2,
    });
    let p = parse(&data);
    let attributed = p
        .imports
        .iter()
        .find(|i| !i.library.is_empty())
        .unwrap_or_else(|| panic!("index 2 is inside the cap: {:?}", p.imports));
    assert!(attributed.library.len() <= container::LIBRARY_NAME_CAP);
}

/// Section names are read from the name table's bytes, not scanned to the
/// next NUL in it: 4,096 sections against a 100 MiB `.shstrtab` was 10.3 s,
/// half of §12.1's whole budget for a 100 MiB file.
///
/// The table here has no terminator anywhere, which is also the behavioural
/// difference: every name used to be *unreadable* and the section list came
/// back nameless, where §4.1 asks for the truncation to be kept.
#[test]
fn section_names_are_read_within_a_bounded_window() {
    let elf = stress::elf64_section_name_storm(4_096, 4 << 20);
    let p = parse(&elf);
    assert_eq!(p.sections.len(), container::SECTION_COUNT_CAP);
    let named = p.sections.iter().filter(|s| !s.name.is_empty()).count();
    assert!(named > 4_000, "only {named} sections kept a name");
    assert!(p
        .sections
        .iter()
        .all(|s| s.name.len() <= container::NAME_LEN_CAP));

    // The PE side reads its long names out of the COFF string table and had
    // the same defect.
    let pe = stress::pe64_section_name_storm(4_096, 4 << 20);
    let p = parse(&pe);
    assert_eq!(p.sections.len(), container::SECTION_COUNT_CAP);
    let named = p.sections.iter().filter(|s| !s.name.is_empty()).count();
    assert!(named > 4_000, "only {named} PE sections kept a name");
    assert!(p
        .sections
        .iter()
        .all(|s| s.name.len() <= container::NAME_LEN_CAP));
}

/// A PE `/N` long name whose lookup fails falls back to the header field —
/// which is NUL-padded, and a name with an embedded NUL would flow into the
/// sidecar and the fingerprint. The failure is also reported, as the ELF side
/// has always reported its own.
#[test]
fn unresolvable_long_section_names_are_trimmed_and_reported() {
    let data = stress::pe64_unresolvable_long_names(4);
    let p = parse(&data);
    assert_eq!(p.sections.len(), 4);
    for section in &p.sections {
        assert_eq!(section.name, "/999999");
        assert!(!section.name.contains('\0'), "{:?}", section.name);
    }
    assert!(
        p.warnings.iter().any(|w| w.code
            == exeviz_core::container::ParseWarningCode::MalformedSectionTable
            && w.detail.contains("4 section name(s) unreadable")),
        "{:?}",
        p.warnings
    );
}

/// PE import names are the same story one table further along: `hint_name`
/// scans to the next NUL in the section, once per thunk, so 131,072 thunks
/// over a 16 MiB section was 23.8 s — and every name failed, so the file
/// reported no imports at all.
#[test]
fn import_names_are_read_within_a_bounded_window() {
    let data = stress::pe64_import_names_unterminated(262_143, 1 << 20);
    let p = parse(&data);
    assert!(
        !p.imports.is_empty(),
        "an unterminated name costs the name, not the import table: {:?}",
        p.warnings
    );
    assert!(p
        .imports
        .iter()
        .all(|i| i.symbol.len() <= container::NAME_LEN_CAP));
    // Each name is `NAME_LEN_CAP` bytes of the unterminated run, so the name
    // budget is what ends the walk.
    assert!(
        budget_warning(&p, "name storage exhausted"),
        "{:?}",
        p.warnings
    );
}
