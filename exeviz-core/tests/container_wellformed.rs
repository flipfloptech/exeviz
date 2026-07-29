//! Well-formed corpus: what the parser must actually extract (§4.1).
//!
//! These assertions are written against the synthesized fixtures, whose exact
//! contents are defined by `fixtures/generator`. They are deliberately
//! specific — a parser that silently loses the second library, or reports RVAs
//! where absolute addresses belong, passes any test that only counts things.

// The container parser lives behind the `analysis` feature (§2.3), so this
// whole target compiles away in the types-only view `exeviz-render` sees.
#![cfg(feature = "analysis")]

mod common;

use common::fixture;
use exeviz_core::container::{
    self, ContainerArch, ContainerFormat, ParseWarningCode, SectionRole, SegmentRole, PERM_R,
    PERM_W, PERM_X,
};

fn parse(name: &str) -> container::ContainerParse {
    let data = fixture(name);
    container::parse(&data).unwrap_or_else(|e| panic!("{name} should parse: {e}"))
}

fn section<'a>(p: &'a container::ContainerParse, name: &str) -> &'a container::ParsedSection {
    p.sections
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("no section named {name}"))
}

#[test]
fn elf64_dynamic_executable() {
    let p = parse("elf/elf64-x86_64-dyn.elf");
    assert_eq!(p.format, ContainerFormat::Elf64);
    assert_eq!(p.arch, ContainerArch::X86_64);
    assert!(p.little_endian);
    assert_eq!(
        p.image_base, 0,
        "ELF section addresses are already absolute"
    );
    assert!(p.has_symbols);
    assert!(
        p.warnings.is_empty(),
        "a well-formed image warns about nothing: {:?}",
        p.warnings
    );

    // The entry point is `.text`.
    assert_eq!(p.entry_va, section(&p, ".text").va);

    let text = section(&p, ".text");
    assert_eq!(text.role, SectionRole::Code);
    assert_eq!(text.perms, PERM_R | PERM_X);
    assert!(text.file.len > 0);
    assert_eq!(text.vsize, text.file.len);

    assert_eq!(section(&p, ".rodata").role, SectionRole::Rodata);
    assert_eq!(section(&p, ".data").role, SectionRole::Data);
    assert_eq!(section(&p, ".data").perms, PERM_R | PERM_W);
    assert_eq!(section(&p, ".dynsym").role, SectionRole::Symbols);
    assert_eq!(section(&p, ".dynstr").role, SectionRole::Strings);
    assert_eq!(section(&p, ".rela.dyn").role, SectionRole::Relocations);
    assert_eq!(section(&p, ".dynamic").role, SectionRole::ImportTable);
    assert_eq!(section(&p, ".comment").role, SectionRole::Other);

    // `SHT_NOBITS` claims address space and no file bytes.
    let bss = section(&p, ".bss");
    assert_eq!(bss.role, SectionRole::Bss);
    assert_eq!(bss.file.len, 0);
    assert_eq!(bss.vsize, 0x40);

    // Segments carry `p_type` verbatim and are classified.
    let roles: Vec<SegmentRole> = p.segments.iter().map(|s| s.role).collect();
    for expected in [
        SegmentRole::Load,
        SegmentRole::Dynamic,
        SegmentRole::Interp,
        SegmentRole::Note,
        SegmentRole::Tls,
        SegmentRole::GnuStack,
        SegmentRole::GnuRelro,
    ] {
        assert!(
            roles.contains(&expected),
            "missing segment role {expected:?}"
        );
    }
    let load: Vec<_> = p
        .segments
        .iter()
        .filter(|s| s.role == SegmentRole::Load)
        .collect();
    assert_eq!(load.len(), 2);
    assert_eq!(load[0].perms, PERM_R | PERM_X);
    assert_eq!(load[1].perms, PERM_R | PERM_W);
    // The writable load's memory image runs past its file image: that is the
    // `.bss`.
    assert!(load[1].vsize > load[1].file.len);
    // `PT_PHDR` and `PT_GNU_EH_FRAME` have no schema variant.
    assert!(p
        .segments
        .iter()
        .any(|s| s.role == SegmentRole::Other && s.raw_kind == 6));

    // Imports carry the library from the symbol version table, lowercased.
    let imports: Vec<(&str, &str)> = p
        .imports
        .iter()
        .map(|i| (i.library.as_str(), i.symbol.as_str()))
        .collect();
    assert_eq!(
        imports,
        vec![
            ("libc.so.6", "puts"),
            ("libc.so.6", "malloc"),
            ("libm.so.6", "cos")
        ]
    );
    assert!(
        p.imports.iter().all(|i| i.iat_va.is_none()),
        "ELF imports have no IAT slot"
    );

    // Exports are the defined dynamic symbols, at absolute addresses.
    let exports: Vec<&str> = p.exports.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(exports, vec!["exeviz_hook", "exeviz_table"]);
    assert!(p.exports.iter().all(|e| !e.forwarded));
    assert_eq!(
        p.exports
            .iter()
            .find(|e| e.name == "exeviz_table")
            .unwrap()
            .va,
        section(&p, ".data").va
    );

    // `.rela.dyn` (3) + `.rela.plt` (2).
    assert_eq!(p.relocs.len(), 5);
    let got = section(&p, ".got").va;
    assert!(
        p.relocs.iter().any(|r| r.va == got && r.raw_type == 8),
        "R_X86_64_RELATIVE at .got"
    );
    assert!(
        p.relocs.iter().any(|r| r.raw_type == 7),
        "a JUMP_SLOT relocation"
    );

    // Header ranges: ELF header, program headers, section headers.
    assert_eq!(p.header_ranges.len(), 3);
    assert_eq!(p.header_ranges[0].start, 0);
    assert_eq!(p.header_ranges[0].len, 64);
}

#[test]
fn elf64_shared_object_decodes_relr() {
    let p = parse("elf/elf64-x86_64-so.elf");
    assert_eq!(p.format, ContainerFormat::Elf64);
    assert_eq!(p.entry_va, section(&p, ".text").va);
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    // A shared object has no interpreter.
    assert!(!p.sections.iter().any(|s| s.name == ".interp"));

    // `.rela.dyn` (3) + `.rela.plt` (1) + `.relr.dyn` (1 address word plus a
    // bitmap with two bits set = 3 locations); binutils agrees on the RELR
    // arithmetic for the same bytes.
    assert_eq!(p.relocs.len(), 7);
    let data_va = section(&p, ".data").va;
    let word = 8;
    for i in 0..3u64 {
        assert!(
            p.relocs
                .iter()
                .any(|r| r.va == data_va + i * word && r.raw_type == 8),
            "RELR should relocate .data+{}",
            i * word
        );
    }
    assert_eq!(section(&p, ".relr.dyn").role, SectionRole::Relocations);

    let exports: Vec<&str> = p.exports.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(exports, vec!["exeviz_add", "exeviz_mul", "exeviz_table"]);
}

#[test]
fn elf64_static_stripped_has_no_symbols() {
    let p = parse("elf/elf64-x86_64-static-stripped.elf");
    assert!(!p.has_symbols);
    assert!(p.has_warning(ParseWarningCode::NoSymbols));
    assert!(p.imports.is_empty());
    assert!(p.exports.is_empty());
    assert!(p.relocs.is_empty());
    // Everything else still works: this is a Tier 1 + entry-point image.
    assert!(p.entry_va != 0);
    assert!(p.sections.iter().any(|s| s.role == SectionRole::Code));
    assert!(p.segments.iter().any(|s| s.role == SegmentRole::Load));
}

#[test]
fn elf32_uses_rel_not_rela() {
    let p = parse("elf/elf32-i386-dyn.elf");
    assert_eq!(p.format, ContainerFormat::Elf32);
    assert_eq!(p.arch, ContainerArch::X86);
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    assert!(p.sections.iter().any(|s| s.name == ".rel.dyn"));
    assert!(!p.sections.iter().any(|s| s.name == ".rela.dyn"));
    assert_eq!(p.relocs.len(), 5);
    assert_eq!(p.imports.len(), 3);
    // 32-bit addresses stay inside 32 bits.
    assert!(p.sections.iter().all(|s| s.va <= u64::from(u32::MAX)));
}

#[test]
fn unsupported_isa_still_parses_the_container() {
    let p = parse("elf/elf64-aarch64-dyn.elf");
    assert_eq!(p.arch, ContainerArch::Other("Aarch64".to_owned()));
    // §9.2: an unsupported ISA is a Tier 1 degrade, not a parse failure —
    // every container table is still read.
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    assert_eq!(p.imports.len(), 3);
    assert_eq!(p.exports.len(), 2);
    assert_eq!(p.relocs.len(), 5);
}

#[test]
fn big_endian_elf_is_read_in_its_own_byte_order() {
    let p = parse("elf/elf64be-ppc64-exec.elf");
    assert!(!p.little_endian);
    assert_eq!(p.arch, ContainerArch::Other("PowerPc64".to_owned()));
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    // If the endianness were mishandled, these would be nonsense: the entry
    // sits inside `.text`, and the section count is small.
    let text = section(&p, ".text");
    assert_eq!(p.entry_va, text.va);
    assert!(p.sections.len() < 64);
    assert_eq!(p.imports.len(), 3);
}

#[test]
fn pe64_executable() {
    let p = parse("pe/pe64-x86_64.exe");
    assert_eq!(p.format, ContainerFormat::Pe32Plus);
    assert_eq!(p.arch, ContainerArch::X86_64);
    assert!(p.little_endian);
    assert_eq!(p.image_base, 0x1_4000_0000);
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);

    // Addresses are absolute: image base plus RVA (§4.1 convention).
    let text = section(&p, ".text");
    assert_eq!(text.va, p.image_base + 0x1000);
    assert_eq!(text.role, SectionRole::Code);
    assert_eq!(text.perms, PERM_R | PERM_X);
    assert_eq!(p.entry_va, text.va + 0x10);
    // File offsets and RVAs genuinely differ in a PE.
    assert_ne!(text.file.start, text.va - p.image_base);

    assert_eq!(section(&p, ".rdata").role, SectionRole::Rodata);
    assert_eq!(section(&p, ".data").perms, PERM_R | PERM_W);
    assert_eq!(section(&p, ".reloc").role, SectionRole::Relocations);
    assert_eq!(section(&p, ".debug$S").role, SectionRole::DebugInfo);

    // PE has no program headers: every section is also a Load segment whose
    // raw_kind is the Characteristics word (§3.3).
    assert_eq!(p.segments.len(), p.sections.len());
    assert!(p.segments.iter().all(|s| s.role == SegmentRole::Load));
    assert_eq!(u64::from(p.segments[0].raw_kind), p.sections[0].raw_flags);

    // Imports: two DLLs, one of them imported by ordinal, all with IAT slots.
    let imports: Vec<(&str, &str)> = p
        .imports
        .iter()
        .map(|i| (i.library.as_str(), i.symbol.as_str()))
        .collect();
    assert_eq!(
        imports,
        vec![
            ("kernel32.dll", "ExitProcess"),
            ("kernel32.dll", "GetLastError"),
            ("msvcrt.dll", "printf"),
            ("msvcrt.dll", "#7"),
        ]
    );
    let slots: Vec<u64> = p
        .imports
        .iter()
        .map(|i| i.iat_va.expect("PE IAT slot"))
        .collect();
    assert_eq!(
        slots[1] - slots[0],
        8,
        "PE32+ IAT slots are eight bytes apart"
    );
    assert!(slots.iter().all(|va| *va > p.image_base));

    // Exports, including a forwarder with no address in this image.
    let exports: Vec<(&str, bool)> = p
        .exports
        .iter()
        .map(|e| (e.name.as_str(), e.forwarded))
        .collect();
    assert_eq!(
        exports,
        vec![
            ("exeviz_add", false),
            ("exeviz_forwarded", true),
            ("exeviz_mul", false)
        ]
    );
    assert_eq!(p.exports[1].va, 0);
    assert_eq!(p.exports[0].va, text.va);

    // Base relocations, with the ABSOLUTE padding entry dropped.
    assert_eq!(p.relocs.len(), 3);
    assert!(p.relocs.iter().all(|r| r.raw_type == 10)); // IMAGE_REL_BASED_DIR64
    assert_eq!(p.relocs[0].va, section(&p, ".data").va);

    // The header range covers the DOS header, NT headers and section table.
    assert_eq!(p.header_ranges.len(), 1);
    assert_eq!(p.header_ranges[0].start, 0);
    assert!(p.header_ranges[0].len >= 0x200);
}

#[test]
fn pe32_dll() {
    let p = parse("pe/pe32-i386.dll");
    assert_eq!(p.format, ContainerFormat::Pe32);
    assert_eq!(p.arch, ContainerArch::X86);
    assert_eq!(p.image_base, 0x1000_0000);
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    assert_eq!(p.exports.len(), 3);
    assert_eq!(p.relocs.len(), 3);
    assert!(p.relocs.iter().all(|r| r.raw_type == 3)); // IMAGE_REL_BASED_HIGHLOW
    let slots: Vec<u64> = p
        .imports
        .iter()
        .map(|i| i.iat_va.expect("PE IAT slot"))
        .collect();
    assert_eq!(
        slots[1] - slots[0],
        4,
        "PE32 IAT slots are four bytes apart"
    );
}

#[test]
fn parsing_is_deterministic() {
    // Same bytes, same value — no map iteration order, no addresses, no clock
    // (§10 mechanisms 2 and 3).
    for name in [
        "elf/elf64-x86_64-dyn.elf",
        "pe/pe64-x86_64.exe",
        "elf/elf32-i386-dyn.elf",
    ] {
        let data = fixture(name);
        let a = container::parse(&data).expect("parses");
        let b = container::parse(&data).expect("parses");
        assert_eq!(a, b, "{name} parsed differently twice");
    }
}
