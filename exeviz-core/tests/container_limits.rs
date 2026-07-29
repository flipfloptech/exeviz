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
use exeviz_fixtures::stress::{self, PeImportStress};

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

#[test]
fn export_cap_bounds_examined_entries() {
    let data = stress::pe64_exports(300_000, 8);
    let p = parse(&data);
    assert_eq!(p.exports.len(), EXPORT_CAP);
    assert!(budget_warning(&p, "exports truncated"));
    assert!(name_bytes(&p) <= NAME_BYTES_BUDGET);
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
