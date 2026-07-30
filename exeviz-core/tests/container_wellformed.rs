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
    self, ContainerArch, ContainerFormat, ParseWarningCode, SectionRole, SegmentRole, SymbolSource,
    PERM_R, PERM_W, PERM_X,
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

    // Imports carry the library from the symbol version table, lowercased —
    // and the unversioned one from the `DT_NEEDED` deduction (§3.3).
    let imports: Vec<(&str, &str)> = p
        .imports
        .iter()
        .map(|i| (&*i.library, i.symbol.as_str()))
        .collect();
    assert_eq!(
        imports,
        vec![
            ("libc.so.6", "puts"),
            ("libc.so.6", "malloc"),
            ("libm.so.6", "cos"),
            // `helper_init` carries no symbol version, and exactly one
            // `DT_NEEDED` entry is named by no `Verneed`, so that entry is the
            // only library it can have come from.
            ("libexeviz-helper.so.1", "helper_init"),
        ]
    );
    assert_eq!(
        p.needed_libraries,
        vec!["libc.so.6", "libm.so.6", "libexeviz-helper.so.1"],
        "the DT_NEEDED list is reported in table order"
    );
    // Every import a relocation binds carries the slot that relocation names
    // — the word the loader patches, and the address §4.4.2's thunk
    // resolution jumps through. `puts` and `cos` are PLT-relocated, so theirs
    // are `.got.plt` entries; `malloc` is bound by a `GLOB_DAT` into `.got`,
    // the `-fno-plt` shape; `helper_init` is named by no relocation at all and
    // has no slot. The relocation *type* is deliberately not consulted — it is
    // per-architecture — so this is a statement about which imports the file
    // binds, not about which opcodes it used to say so.
    let slot_section = |va: Option<u64>| -> Option<&str> {
        let va = va?;
        p.sections
            .iter()
            .find(|s| va >= s.va && va < s.va + s.vsize)
            .map(|s| s.name.as_str())
    };
    let bound: Vec<(&str, Option<&str>)> = p
        .imports
        .iter()
        .map(|i| (i.symbol.as_str(), slot_section(i.slot_va)))
        .collect();
    assert_eq!(
        bound,
        vec![
            ("puts", Some(".got.plt")),
            ("malloc", Some(".got")),
            ("cos", Some(".got.plt")),
            ("helper_init", None),
        ]
    );
    // One library, one allocation (§9.6: cloning it per import is how a
    // 2.4 MiB file reached 2 GiB of resident memory).
    let libc: Vec<&std::sync::Arc<str>> = p
        .imports
        .iter()
        .filter(|i| &*i.library == "libc.so.6")
        .map(|i| &i.library)
        .collect();
    assert_eq!(libc.len(), 2);
    assert!(std::sync::Arc::ptr_eq(libc[0], libc[1]));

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
fn unversioned_imports_need_an_unambiguous_dt_needed() {
    use exeviz_fixtures::stress::{self, NeededStress};

    // A program with one needed library and no version table: a non-weak
    // unversioned import must have come from it, and §3.3's "DT_NEEDED match"
    // says to record that.
    let one = stress::elf64_needed(&NeededStress {
        libs: &["libonly.so.1"],
        symbols: &[("alpha", false), ("beta", false)],
        program: true,
    });
    let p = container::parse(&one).expect("parses");
    assert_eq!(p.needed_libraries, vec!["libonly.so.1"]);
    assert!(
        p.imports.iter().all(|i| &*i.library == "libonly.so.1"),
        "{:?}",
        p.imports
    );

    // Two candidates: there is nothing to deduce, so the imports stay
    // unattributed rather than being guessed at.
    let two = stress::elf64_needed(&NeededStress {
        libs: &["liba.so.1", "libb.so.2"],
        symbols: &[("alpha", false), ("beta", false)],
        program: true,
    });
    let p = container::parse(&two).expect("parses");
    assert_eq!(p.needed_libraries, vec!["liba.so.1", "libb.so.2"]);
    assert!(
        p.imports.iter().all(|i| i.library.is_empty()),
        "{:?}",
        p.imports
    );

    // No `DT_NEEDED` at all is the same non-answer.
    let none = stress::elf64_needed(&NeededStress {
        libs: &[],
        symbols: &[("alpha", false)],
        program: true,
    });
    let p = container::parse(&none).expect("parses");
    assert!(p.needed_libraries.is_empty());
    assert!(p.imports.iter().all(|i| i.library.is_empty()));
}

/// The deduction's premise is "this symbol *must* resolve out of one of my
/// needed libraries". Two classes of import make that false, and the parser
/// used to state it about them anyway (18.4% of its fallback attributions were
/// wrong; measured against the libraries on the host).
#[test]
fn the_dt_needed_deduction_is_withheld_where_its_premise_fails() {
    use exeviz_fixtures::stress::{self, NeededStress};

    // (a) A weak undefined symbol is *permitted* to stay unresolved — nothing
    // has to define `__gmon_start__`, and nothing does. The global symbol
    // beside it in the same table is still attributed, so this pins the
    // distinction rather than the feature being off.
    let weak = stress::elf64_needed(&NeededStress {
        libs: &["libonly.so.1"],
        symbols: &[("__gmon_start__", true), ("alpha", false)],
        program: true,
    });
    let p = container::parse(&weak).expect("parses");
    let attributed: Vec<(&str, &str)> = p
        .imports
        .iter()
        .map(|i| (i.symbol.as_str(), &*i.library))
        .collect();
    assert_eq!(
        attributed,
        vec![("__gmon_start__", ""), ("alpha", "libonly.so.1")],
        "a weak undefined symbol carries no claim about the needed list"
    );

    // (b) A shared object need not resolve its undefined symbols out of its
    // own `DT_NEEDED`: `dlopen`ed modules resolve against the host process
    // (a PHP extension's `zend_*` symbols come from the PHP binary, which is
    // in no `DT_NEEDED`). Same bytes as the attributed case above, minus the
    // `PT_INTERP` that would make it a program.
    let module = stress::elf64_needed(&NeededStress {
        libs: &["libonly.so.1"],
        symbols: &[("alpha", false), ("beta", false)],
        program: false,
    });
    let p = container::parse(&module).expect("parses");
    assert_eq!(p.needed_libraries, vec!["libonly.so.1"]);
    assert!(
        p.imports.iter().all(|i| i.library.is_empty()),
        "a non-program cannot deduce its imports' libraries: {:?}",
        p.imports
    );
    assert_eq!(p.imports.len(), 2, "the imports themselves are still there");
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
    assert_eq!(p.imports.len(), 4);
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
    assert_eq!(p.imports.len(), 4);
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
    assert_eq!(p.imports.len(), 4);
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

    // Imports: two DLLs, one of them imported by ordinal, plus a third from
    // the delay-load directory — all with IAT slots.
    let imports: Vec<(&str, &str)> = p
        .imports
        .iter()
        .map(|i| (&*i.library, i.symbol.as_str()))
        .collect();
    assert_eq!(
        imports,
        vec![
            ("kernel32.dll", "ExitProcess"),
            ("kernel32.dll", "GetLastError"),
            ("msvcrt.dll", "printf"),
            ("msvcrt.dll", "#7"),
            ("delayed.dll", "DelayedFunc"),
            ("delayed.dll", "#42"),
        ]
    );
    assert!(
        p.needed_libraries.is_empty(),
        "a PE names its dependencies in the import table itself"
    );
    let slots: Vec<u64> = p
        .imports
        .iter()
        .map(|i| i.slot_va.expect("PE IAT slot"))
        .collect();
    assert_eq!(
        slots[1] - slots[0],
        8,
        "PE32+ IAT slots are eight bytes apart"
    );
    assert_eq!(
        slots[5] - slots[4],
        8,
        "the delay-load IAT is addressed the same way"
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

    // Base relocations. The fixture's block holds three `DIR64` fixups, an
    // `IMAGE_REL_BASED_ABSOLUTE` entry at a *non-zero* offset, and two
    // all-zero padding words: `object` drops the zero words itself, so the
    // non-zero ABSOLUTE is the only thing that exercises exeviz's own rule.
    assert_eq!(p.relocs.len(), 3);
    assert!(p.relocs.iter().all(|r| r.raw_type == 10)); // IMAGE_REL_BASED_DIR64
    assert!(
        !p.relocs
            .iter()
            .any(|r| r.va == section(&p, ".data").va + 0x40),
        "the ABSOLUTE entry at offset 0x40 is padding, not a relocation"
    );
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
    // A DLL with no `DllMain` declares `AddressOfEntryPoint = 0`, and "no
    // entry point" must read as 0 rather than as the image base.
    assert_eq!(p.entry_va, 0);
    assert_eq!(p.exports.len(), 3);
    assert_eq!(p.relocs.len(), 3);
    assert!(p.relocs.iter().all(|r| r.raw_type == 3)); // IMAGE_REL_BASED_HIGHLOW
    let slots: Vec<u64> = p
        .imports
        .iter()
        .map(|i| i.slot_va.expect("PE IAT slot"))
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

/// PE COFF function symbols (§4.4.2 seed 3).
///
/// No PE in the corpus carries a symbol table — MSVC puts its symbols in a
/// PDB and the fixture generator writes none — so this test builds one onto
/// the committed PE: two 18-byte records with the shapes that matter (a
/// function with a short name, a function with a long name in the COFF string
/// table, a data symbol, and an auxiliary record that must be skipped rather
/// than decoded), then parses the result.
///
/// What it pins is the filter, which is the part §4.4.2 depends on: a symbol
/// is a seed when the file says it is a *function* in a *real section*, and
/// nothing else is.
#[test]
fn pe_coff_function_symbols_are_read() {
    let mut data = fixture("pe/pe64-x86_64.exe");
    let base = parse("pe/pe64-x86_64.exe");
    let text = base
        .sections
        .iter()
        .find(|s| s.perms & PERM_X != 0)
        .expect("an executable section");

    /// One 18-byte COFF symbol record.
    fn record(name: &[u8; 8], value: u32, section: i16, kind: u16, class: u8, aux: u8) -> Vec<u8> {
        let mut out = Vec::with_capacity(18);
        out.extend_from_slice(name);
        out.extend_from_slice(&value.to_le_bytes());
        out.extend_from_slice(&section.to_le_bytes());
        out.extend_from_slice(&kind.to_le_bytes());
        out.push(class);
        out.push(aux);
        out
    }

    const DTYPE_FUNCTION: u16 = 0x20;
    let mut table = Vec::new();
    // A function with a short name, carrying an auxiliary record.
    table.extend_from_slice(&record(b"short_fn", 0x10, 1, DTYPE_FUNCTION, 2, 1));
    // The auxiliary record that first one declares: skipped, never decoded.
    table.extend_from_slice(&[0xaa; 18]);
    // A function whose name lives in the string table (`/4`-style zero word).
    table.extend_from_slice(&record(
        &[0, 0, 0, 0, 4, 0, 0, 0],
        0x20,
        1,
        DTYPE_FUNCTION,
        3,
        0,
    ));
    // A data symbol in the same section: not a function, not a seed.
    table.extend_from_slice(&record(b"a_datum\0", 0x30, 1, 0, 2, 0));
    // A function in no section (`SectionNumber = 0`): undefined, no address.
    table.extend_from_slice(&record(b"external", 0, 0, DTYPE_FUNCTION, 2, 0));
    let symbol_count = 5u32; // four records plus the auxiliary one

    let string_table_len = 4u32 + b"long_function_name\0".len() as u32;
    let symbol_offset = u32::try_from(data.len()).expect("a small fixture");
    data.extend_from_slice(&table);
    data.extend_from_slice(&string_table_len.to_le_bytes());
    data.extend_from_slice(b"long_function_name\0");

    // Point the file header at it: `PE\0\0`, then the COFF header, whose
    // `PointerToSymbolTable` and `NumberOfSymbols` are at offsets 8 and 12.
    let nt = u32::from_le_bytes(data[0x3c..0x40].try_into().unwrap()) as usize;
    let coff = nt + 4;
    data[coff + 8..coff + 12].copy_from_slice(&symbol_offset.to_le_bytes());
    data[coff + 12..coff + 16].copy_from_slice(&symbol_count.to_le_bytes());

    let p = container::parse(&data).expect("still a PE");
    let symbols: Vec<(&str, u64)> = p.symbols.iter().map(|s| (s.name.as_str(), s.va)).collect();
    assert_eq!(
        symbols,
        vec![
            ("short_fn", text.va + 0x10),
            ("long_function_name", text.va + 0x20)
        ],
        "only defined function symbols, with the auxiliary record skipped"
    );
    assert!(p.symbols.iter().all(|s| s.source == SymbolSource::SymTab));
    assert!(p.has_symbols);
}
