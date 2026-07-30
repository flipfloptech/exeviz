//! ELF backend (§4.1).
//!
//! Built on `object`'s low-level ELF reader rather than the unified `File`
//! API, for one reason: the unified reader parses the header, program headers,
//! section table, symbol tables and relocation sections in one fallible step,
//! so a single malformed table costs the whole file. §4.1 requires the
//! opposite — every table degrades on its own, and the file keeps whatever the
//! other tables say.
//!
//! # Known limitation
//!
//! Symbols, imports, exports and relocations are read through the **section**
//! table. An image with no section table at all — legal, and what some packers
//! emit — keeps its segments, entry point and identification but reports no
//! imports and no relocations, because reconstructing them from `PT_DYNAMIC`
//! means walking `DT_SYMTAB` with a symbol count recovered from `DT_GNU_HASH`.
//! That is discovery-shaped work, and it belongs with the discovery PR rather
//! than here; nothing in the corpus or in ~18k system binaries needs it today.

use object::elf;
use object::read::elf::{
    Dyn, FileHeader, ProgramHeader, Rel, Rela, SectionHeader, SectionTable, Sym,
};
#[allow(clippy::disallowed_types)]
use object::StringTable;
use object::{Endianness, SectionIndex};
use std::collections::{BTreeMap, BTreeSet};

use super::{
    cap_count, clamp_file_range, clamp_vsize, detect_overlaps, fold_library, name_at,
    ContainerArch, ContainerError, ContainerFormat, ContainerParse, FileRange, FormatHint,
    LibraryInterner, NameBudget, ParseWarningCode, ParsedExport, ParsedImport, ParsedReloc,
    ParsedSection, ParsedSegment, ParsedSymbol, SectionRole, SegmentRole, SymbolSource, Warnings,
    EXPORT_CAP, IMPORT_CAP, PERM_R, PERM_W, PERM_X, RELOC_CAP, SECTION_COUNT_CAP,
    SEGMENT_COUNT_CAP, SYMBOL_CAP,
};

/// Parse an ELF image, dispatching on class. Endianness is handled at runtime
/// by `Endianness`, so only two instantiations exist.
pub(super) fn parse(data: &[u8]) -> Result<ContainerParse, ContainerError> {
    // `e_ident` is five bytes in before the class byte; the caller already
    // checked the magic, and a file too short to hold `e_ident` fails
    // `FileHeader::parse` below.
    match data.get(4) {
        Some(&elf::ELFCLASS64) => parse_elf::<elf::FileHeader64<Endianness>>(data),
        Some(&elf::ELFCLASS32) => parse_elf::<elf::FileHeader32<Endianness>>(data),
        _ => Err(ContainerError::HeaderMalformed {
            format: FormatHint::Elf,
            reason: "unsupported ELF class".to_owned(),
        }),
    }
}

fn header_error(e: object::read::Error) -> ContainerError {
    ContainerError::HeaderMalformed {
        format: FormatHint::Elf,
        reason: e.to_string(),
    }
}

fn parse_elf<Elf>(data: &[u8]) -> Result<ContainerParse, ContainerError>
where
    Elf: FileHeader<Endian = Endianness>,
{
    let header = Elf::parse(data).map_err(header_error)?;
    let endian = header.endian().map_err(header_error)?;
    let file_len = data.len() as u64;
    let mut warnings = Warnings::default();
    let mut names = NameBudget::default();
    let mut libraries = LibraryInterner::default();

    let format = if header.is_type_64() {
        ContainerFormat::Elf64
    } else {
        ContainerFormat::Elf32
    };
    let arch = machine_arch(header.e_machine(endian), header.is_type_64());
    let entry_va = header.e_entry(endian).into();

    let header_ranges = header_ranges::<Elf>(header, endian, data, file_len, &mut warnings);
    let segments = parse_segments::<Elf>(header, endian, data, file_len, &mut warnings);

    let sections = match header.sections(endian, data) {
        Ok(sections) => sections,
        // `sections()` reads the headers *and* the section-name string table,
        // and fails if either is bad. §4.1 wants finer degradation than that:
        // a broken `e_shstrndx` should cost the names, not the whole table.
        Err(e) => match header.section_headers(endian, data) {
            Ok(headers) if !headers.is_empty() => {
                warnings.push(
                    ParseWarningCode::MalformedSectionTable,
                    format!("section name table unreadable: {e}; names dropped"),
                );
                // The only `StringTable` in the module, and it is empty:
                // `SectionTable::new` demands one and nothing reads it, since
                // section names come from `name_at` over the name table's
                // bytes. The type is otherwise banned (`clippy.toml`) because
                // every `object` API that resolves a name takes one.
                #[allow(clippy::disallowed_types)]
                SectionTable::new(headers, StringTable::default())
            }
            _ => {
                warnings.push(
                    ParseWarningCode::MalformedSectionTable,
                    format!("section table unreadable: {e}"),
                );
                if header.e_shoff(endian).into() >= file_len && header.e_shnum(endian) != 0 {
                    warnings.truncated("section header table starts past end of file");
                } else {
                    warnings.truncated("section header table extends past end of file");
                }
                SectionTable::default()
            }
        },
    };

    let kept_sections = cap_count(sections.len(), SECTION_COUNT_CAP, "sections", &mut warnings);
    // `e_shstrndx`, with the `SHN_XINDEX` escape resolved; an unusable value
    // costs the names and nothing else (see the `sections()` fallback above).
    let shstrndx = SectionIndex(header.shstrndx(endian, data).unwrap_or(0) as usize);
    let parsed_sections = parse_sections::<Elf>(
        &sections,
        endian,
        data,
        file_len,
        kept_sections,
        shstrndx,
        &mut names,
        &mut warnings,
    );
    detect_overlaps(&parsed_sections, &mut warnings);

    let symbols = load_symbols::<Elf>(&sections, endian, data, elf::SHT_SYMTAB, &mut warnings);
    let dynamic = load_symbols::<Elf>(&sections, endian, data, elf::SHT_DYNSYM, &mut warnings);
    let has_symbols = !symbols.is_empty() || !dynamic.is_empty();
    if !has_symbols {
        warnings.push(
            ParseWarningCode::NoSymbols,
            "no .symtab and no .dynsym entries",
        );
    }

    let versions = parse_versions::<Elf>(&sections, endian, data, &mut warnings);

    let needed = needed_libraries::<Elf>(&sections, endian, data, &mut names);
    // The `DT_NEEDED` deduction applies to programs only — see
    // [`sole_unversioned_library`]. `PT_INTERP` is the file saying it is one.
    let is_program = segments.iter().any(|s| s.role == SegmentRole::Interp);
    let fallback = if is_program {
        sole_unversioned_library(&needed, &versions)
    } else {
        None
    };
    let (mut imports, exports, by_dynsym) = parse_dynamic_symbols::<Elf>(
        &dynamic,
        endian,
        &versions,
        fallback.as_deref(),
        &mut names,
        &mut libraries,
        &mut warnings,
    );
    let function_symbols = parse_function_symbols::<Elf>(
        &[
            (&symbols, SymbolSource::SymTab),
            (&dynamic, SymbolSource::DynSym),
        ],
        endian,
        &mut names,
        &mut warnings,
    );
    let dynsym_index = find_section::<Elf>(&sections, endian, elf::SHT_DYNSYM).map(|(i, _)| i);
    let relocs = parse_relocations::<Elf>(
        &sections,
        header,
        endian,
        data,
        kept_sections,
        dynsym_index,
        &by_dynsym,
        &mut imports,
        &mut warnings,
    );

    Ok(ContainerParse {
        format,
        arch,
        little_endian: header.is_little_endian(),
        entry_va,
        image_base: 0,
        sections: parsed_sections,
        segments,
        imports,
        exports,
        symbols: function_symbols,
        relocs,
        // Both are PE data directories; ELF has no equivalent header, and its
        // analogues (`.eh_frame`, `.init_array`) are ordinary sections that
        // discovery finds by name.
        exception_table: None,
        tls_directory: None,
        needed_libraries: needed,
        header_ranges,
        has_symbols,
        warnings: warnings.into_vec(),
    })
}

/// Defined, function-typed symbols from both tables, in table order
/// (§4.4.2 seeds 3–4).
///
/// Filtering is by the two facts the file states — the type field is
/// `STT_FUNC` or `STT_GNU_IFUNC`, and the symbol is defined — and stops there;
/// see [`ParsedSymbol`] for the line between this and discovery's rules.
///
/// Bounded twice, like every other table here: [`SYMBOL_CAP`] entries
/// **examined** across both tables (an entry whose name does not read still
/// cost the lookup that skipped it), and every retained name charged to the
/// shared [`NameBudget`]. A `.symtab` is the largest table in a debug build,
/// so the name budget is the binding one in practice.
fn parse_function_symbols<Elf>(
    tables: &[(&Symbols<'_, Elf>, SymbolSource)],
    endian: Elf::Endian,
    names: &mut NameBudget,
    warnings: &mut Warnings,
) -> Vec<ParsedSymbol>
where
    Elf: FileHeader<Endian = Endianness>,
{
    let mut out = Vec::new();
    let mut examined = 0usize;
    let mut capped = false;
    for (table, source) in tables {
        for sym in table.symbols {
            if examined >= SYMBOL_CAP {
                capped = true;
                break;
            }
            examined += 1;
            let stt = sym.st_type();
            if stt != elf::STT_FUNC && stt != elf::STT_GNU_IFUNC {
                continue;
            }
            // `SHN_UNDEF` is an import, not a definition; the import walk has
            // it already. Everything else — including `SHN_ABS`, whose value
            // is not an address in any section — is handed over as stated, and
            // discovery discards what does not land in executable bytes.
            if sym.is_undefined(endian) {
                continue;
            }
            // A name that the budget refuses becomes empty rather than
            // dropping the symbol: the *address* is the seed, and an unnamed
            // function is a function (§4.4.2 seeds on stripped images too).
            let name = match name_at(table.strings, u64::from(sym.st_name(endian))) {
                Some(raw) => names.take(raw).unwrap_or_default(),
                None => String::new(),
            };
            out.push(ParsedSymbol {
                name,
                va: sym.st_value(endian).into(),
                size: sym.st_size(endian).into(),
                source: *source,
                ifunc: stt == elf::STT_GNU_IFUNC,
            });
        }
        if capped {
            break;
        }
    }
    if capped {
        warnings.push(
            ParseWarningCode::BudgetExhausted,
            format!("symbols truncated at {SYMBOL_CAP} examined entries"),
        );
    }
    out
}

/// `e_machine` → schema arch.
///
/// The `Other` string is the `object` crate's `Architecture` name (§3.1) for
/// every machine that crate names, and `ElfMachine<n>` otherwise — recording
/// the number beats recording "unknown", since it is the only fact the file
/// offers.
fn machine_arch(machine: u16, is_64: bool) -> ContainerArch {
    let name = match machine {
        elf::EM_386 => return ContainerArch::X86,
        elf::EM_X86_64 if is_64 => return ContainerArch::X86_64,
        // x32: x86-64 instructions in a 32-bit ELF. Tier 2 would need the
        // 64-bit decoder with 32-bit pointers, which v1 does not do.
        elf::EM_X86_64 => "X86_64_X32",
        elf::EM_AARCH64 if is_64 => "Aarch64",
        elf::EM_AARCH64 => "Aarch64_Ilp32",
        elf::EM_ARM => "Arm",
        elf::EM_RISCV if is_64 => "Riscv64",
        elf::EM_RISCV => "Riscv32",
        elf::EM_PPC => "PowerPc",
        elf::EM_PPC64 => "PowerPc64",
        elf::EM_MIPS if is_64 => "Mips64",
        elf::EM_MIPS => "Mips",
        elf::EM_S390 => "S390x",
        elf::EM_SPARCV9 => "Sparc64",
        elf::EM_SPARC => "Sparc",
        elf::EM_SPARC32PLUS => "Sparc32Plus",
        elf::EM_LOONGARCH if is_64 => "LoongArch64",
        elf::EM_LOONGARCH => "LoongArch32",
        elf::EM_BPF => "Bpf",
        elf::EM_68K => "M68k",
        elf::EM_AVR => "Avr",
        elf::EM_MSP430 => "Msp430",
        elf::EM_SH => "SuperH",
        elf::EM_HEXAGON => "Hexagon",
        elf::EM_PARISC => "Hppa",
        elf::EM_ALPHA => "Alpha",
        elf::EM_CSKY => "Csky",
        elf::EM_XTENSA => "Xtensa",
        other => return ContainerArch::Other(format!("ElfMachine{other}")),
    };
    ContainerArch::Other(name.to_owned())
}

/// The ELF header and its two tables, clamped to the file (§4.6 class 0).
fn header_ranges<Elf>(
    header: &Elf,
    endian: Elf::Endian,
    data: &[u8],
    file_len: u64,
    warnings: &mut Warnings,
) -> Vec<FileRange>
where
    Elf: FileHeader<Endian = Endianness>,
{
    let mut out = Vec::new();
    let mut add = |offset: u64, size: u64, what: &str, warnings: &mut Warnings| {
        if size == 0 {
            return;
        }
        let c = clamp_file_range(offset, size, file_len);
        if c.clamped {
            warnings.truncated(format!("{what} extends past end of file"));
        }
        if !c.range.is_empty() {
            out.push(c.range);
        }
    };

    add(
        0,
        u64::from(header.e_ehsize(endian)),
        "ELF header",
        warnings,
    );

    // `phnum`/`shnum` follow the `PN_XNUM`/`SHN_LORESERVE` escapes; both read
    // section 0 and are fallible on a hostile file.
    let phnum = header.phnum(endian, data).unwrap_or(0) as u64;
    let phentsize = u64::from(header.e_phentsize(endian));
    add(
        header.e_phoff(endian).into(),
        phnum.saturating_mul(phentsize),
        "program header table",
        warnings,
    );

    let shnum = header.shnum(endian, data).unwrap_or(0) as u64;
    let shentsize = u64::from(header.e_shentsize(endian));
    add(
        header.e_shoff(endian).into(),
        shnum.saturating_mul(shentsize),
        "section header table",
        warnings,
    );
    out
}

fn parse_segments<Elf>(
    header: &Elf,
    endian: Elf::Endian,
    data: &[u8],
    file_len: u64,
    warnings: &mut Warnings,
) -> Vec<ParsedSegment>
where
    Elf: FileHeader<Endian = Endianness>,
{
    let headers = match header.program_headers(endian, data) {
        Ok(h) => h,
        Err(e) => {
            warnings.push(
                ParseWarningCode::MalformedSectionTable,
                format!("program header table unreadable: {e}"),
            );
            if header.e_phnum(endian) != 0 {
                warnings.truncated("program header table extends past end of file");
            }
            return Vec::new();
        }
    };

    let keep = cap_count(headers.len(), SEGMENT_COUNT_CAP, "segments", warnings);
    let mut out = Vec::with_capacity(keep);
    for (i, ph) in headers.iter().take(keep).enumerate() {
        let p_type = ph.p_type(endian);
        let flags = ph.p_flags(endian);
        let offset = ph.p_offset(endian).into();
        let filesz = ph.p_filesz(endian).into();
        let memsz = ph.p_memsz(endian).into();

        let c = clamp_file_range(offset, filesz, file_len);
        if c.clamped {
            warnings.push(
                ParseWarningCode::SectionClamped,
                format!(
                    "segment {i} (p_type {p_type:#x}) file range [{offset:#x},+{filesz:#x}) \
                     clamped to [{:#x},+{:#x})",
                    c.range.start, c.range.len
                ),
            );
            warnings.truncated(format!("segment {i} file range extends past end of file"));
        }
        let (vsize, vclamped) = clamp_vsize(memsz);
        if vclamped {
            warnings.vsize_clamped(format!(
                "segment {i} p_memsz {memsz:#x} clamped to {vsize:#x}"
            ));
        }

        out.push(ParsedSegment {
            role: segment_role(p_type),
            raw_kind: p_type,
            va: ph.p_vaddr(endian).into(),
            vsize,
            file: c.range,
            perms: elf_perms(flags),
        });
    }
    out
}

fn segment_role(p_type: u32) -> SegmentRole {
    match p_type {
        elf::PT_LOAD => SegmentRole::Load,
        elf::PT_DYNAMIC => SegmentRole::Dynamic,
        elf::PT_INTERP => SegmentRole::Interp,
        elf::PT_NOTE => SegmentRole::Note,
        elf::PT_TLS => SegmentRole::Tls,
        elf::PT_GNU_STACK => SegmentRole::GnuStack,
        elf::PT_GNU_RELRO => SegmentRole::GnuRelro,
        _ => SegmentRole::Other,
    }
}

fn elf_perms(p_flags: u32) -> u8 {
    let mut perms = 0;
    if p_flags & elf::PF_R != 0 {
        perms |= PERM_R;
    }
    if p_flags & elf::PF_W != 0 {
        perms |= PERM_W;
    }
    if p_flags & elf::PF_X != 0 {
        perms |= PERM_X;
    }
    perms
}

#[allow(clippy::too_many_arguments)]
fn parse_sections<'data, Elf>(
    sections: &SectionTable<'data, Elf>,
    endian: Elf::Endian,
    data: &'data [u8],
    file_len: u64,
    keep: usize,
    shstrtab: SectionIndex,
    names: &mut NameBudget,
    warnings: &mut Warnings,
) -> Vec<ParsedSection>
where
    Elf: FileHeader<Endian = Endianness>,
{
    let mut out = Vec::with_capacity(keep.min(1024));
    let mut name_failures = 0u64;
    // The name table's bytes, read once: resolving each of up to 4,096 names
    // through `SectionTable::section_name` is 4,096 scans of a table as long
    // as the file — 10.1 s on a 100 MiB input, half of §12.1's whole budget
    // for one.
    let shstrtab = section_bytes::<Elf>(sections, shstrtab, endian, data);

    for (index, sec) in sections.iter().take(keep).enumerate() {
        let name = match name_at(shstrtab, u64::from(sec.sh_name(endian))) {
            // A name refused by the budget becomes empty rather than stopping
            // the walk: a section without a name is still a section.
            Some(n) => names.take(n).unwrap_or_default(),
            None => {
                name_failures += 1;
                String::new()
            }
        };
        let sh_type = sec.sh_type(endian);
        let sh_flags: u64 = sec.sh_flags(endian).into();
        let sh_size: u64 = sec.sh_size(endian).into();
        let sh_offset: u64 = sec.sh_offset(endian).into();

        // `SHT_NOBITS` occupies address space but no file bytes; its
        // `sh_offset` is where it *would* start, which is why a `.tbss` shares
        // an offset with the section after it.
        let file = if sh_type == elf::SHT_NOBITS {
            FileRange {
                start: sh_offset.min(file_len),
                len: 0,
            }
        } else {
            let c = clamp_file_range(sh_offset, sh_size, file_len);
            if c.clamped {
                warnings.push(
                    ParseWarningCode::SectionClamped,
                    format!(
                        "section {index} {name:?} file range [{sh_offset:#x},+{sh_size:#x}) \
                         clamped to [{:#x},+{:#x})",
                        c.range.start, c.range.len
                    ),
                );
                warnings.truncated(format!(
                    "section {index} {name:?} file range extends past end of file"
                ));
            }
            c.range
        };

        let (vsize, vclamped) = clamp_vsize(sh_size);
        if vclamped {
            warnings.vsize_clamped(format!(
                "section {index} {name:?} sh_size {sh_size:#x} clamped to {vsize:#x}"
            ));
        }

        out.push(ParsedSection {
            role: section_role(&name, sh_type, sh_flags),
            name,
            va: sec.sh_addr(endian).into(),
            vsize,
            file,
            perms: section_perms(sh_flags),
            raw_type: sh_type,
            raw_flags: sh_flags,
        });
    }

    if name_failures > 0 {
        warnings.push(
            ParseWarningCode::MalformedSectionTable,
            format!("{name_failures} section name(s) unreadable; recorded as empty"),
        );
    }
    out
}

fn section_perms(sh_flags: u64) -> u8 {
    let mut perms = 0;
    // An allocated ELF section is readable once mapped; ELF has no separate
    // "read" section flag.
    if sh_flags & u64::from(elf::SHF_ALLOC) != 0 {
        perms |= PERM_R;
    }
    if sh_flags & u64::from(elf::SHF_WRITE) != 0 {
        perms |= PERM_W;
    }
    if sh_flags & u64::from(elf::SHF_EXECINSTR) != 0 {
        perms |= PERM_X;
    }
    perms
}

fn section_role(name: &str, sh_type: u32, sh_flags: u64) -> SectionRole {
    let alloc = sh_flags & u64::from(elf::SHF_ALLOC) != 0;
    let write = sh_flags & u64::from(elf::SHF_WRITE) != 0;
    let exec = sh_flags & u64::from(elf::SHF_EXECINSTR) != 0;

    match sh_type {
        elf::SHT_REL | elf::SHT_RELA | elf::SHT_RELR => return SectionRole::Relocations,
        elf::SHT_SYMTAB | elf::SHT_DYNSYM => return SectionRole::Symbols,
        elf::SHT_STRTAB => return SectionRole::Strings,
        elf::SHT_DYNAMIC => return SectionRole::ImportTable,
        _ => {}
    }
    if name.starts_with(".debug") || name.starts_with(".zdebug") || name == ".gdb_index" {
        return SectionRole::DebugInfo;
    }
    if exec {
        return SectionRole::Code;
    }
    match name {
        // Import machinery: the tables the dynamic loader reads and patches.
        ".dynamic" | ".got" | ".got.plt" | ".igot" | ".igot.plt" | ".gnu.version"
        | ".gnu.version_r" | ".gnu.version_d" | ".gnu.hash" | ".hash" => {
            return SectionRole::ImportTable
        }
        // `.interp` is one NUL-terminated string: the loader's path.
        ".interp" => return SectionRole::Strings,
        ".gnu_debuglink" | ".gnu_debugaltlink" | ".stab" | ".stabstr" | ".gdb_index" => {
            return SectionRole::DebugInfo
        }
        _ => {}
    }
    if sh_type == elf::SHT_NOBITS && alloc {
        return SectionRole::Bss;
    }
    if alloc && write {
        return SectionRole::Data;
    }
    if alloc {
        return SectionRole::Rodata;
    }
    SectionRole::Other
}

/// A symbol table plus its string table's bytes, or empty if unreadable.
///
/// The bytes rather than `object`'s `StringTable`, because a name lookup
/// through that scans to the first NUL in the whole table and nothing bounds
/// how far that is — see [`name_at`].
struct Symbols<'data, Elf: FileHeader> {
    symbols: &'data [Elf::Sym],
    strings: &'data [u8],
}

impl<Elf: FileHeader> Symbols<'_, Elf> {
    fn is_empty(&self) -> bool {
        self.symbols.is_empty()
    }
}

fn load_symbols<'data, Elf>(
    sections: &SectionTable<'data, Elf>,
    endian: Elf::Endian,
    data: &'data [u8],
    sh_type: u32,
    warnings: &mut Warnings,
) -> Symbols<'data, Elf>
where
    Elf: FileHeader<Endian = Endianness>,
{
    match sections.symbols(endian, data, sh_type) {
        Ok(table) => Symbols {
            symbols: table.symbols(),
            strings: section_bytes::<Elf>(sections, table.string_section(), endian, data),
        },
        Err(e) => {
            // `.dynsym` is what imports and exports are made of, so its loss
            // is `MalformedImports`; `.symtab` is just another section table
            // entry that did not read.
            let (what, code) = if sh_type == elf::SHT_DYNSYM {
                (".dynsym", ParseWarningCode::MalformedImports)
            } else {
                (".symtab", ParseWarningCode::MalformedSectionTable)
            };
            warnings.push(code, format!("{what} unreadable: {e}"));
            Symbols {
                symbols: &[],
                strings: &[],
            }
        }
    }
}

/// One section's file bytes, clamped to the file (§4.1) and empty when the
/// header describes none.
///
/// Clamped rather than `SectionHeader::data`, which refuses a range crossing
/// EOF outright: a string table whose `sh_size` overruns a truncated file
/// still holds the names that are actually there, and dropping all of them
/// would be a degradation the rest of this module does not make.
fn section_bytes<'data, Elf>(
    sections: &SectionTable<'data, Elf>,
    index: SectionIndex,
    endian: Elf::Endian,
    data: &'data [u8],
) -> &'data [u8]
where
    Elf: FileHeader<Endian = Endianness>,
{
    let Ok(section) = sections.section(index) else {
        return &[];
    };
    let Some((offset, size)) = section.file_range(endian) else {
        return &[]; // SHT_NOBITS: no bytes in the file at all
    };
    let c = clamp_file_range(offset, size, data.len() as u64);
    data.get(c.range.start as usize..c.range.end() as usize)
        .unwrap_or(&[])
}

/// Imports are undefined dynamic symbols; exports are defined ones (§3.3).
///
/// The library of an import comes from the symbol version table first: a
/// versioned undefined symbol names the `Verneed` entry it came from, and that
/// entry's file *is* a `DT_NEEDED` string — a fact read out of the file, so it
/// applies to every symbol including weak ones. `fallback` supplies the other
/// half of §3.3's "`DT_NEEDED` match" for unversioned symbols, and it is an
/// inference rather than a fact, so it is withheld from weak undefined symbols
/// here and from non-programs by the caller; see [`sole_unversioned_library`].
/// What neither resolves stays empty, as §3.3 requires.
///
/// Both caps count symbols **examined**, so a table of unreadable names cannot
/// walk past them.
///
/// The third return value maps a `.dynsym` index to the position of the import
/// it produced. It exists for one consumer: [`parse_relocations`], which turns
/// a `JUMP_SLOT`-shaped relocation into `ParsedImport::slot_va` — the address
/// §4.4.2's PLT thunk resolution jumps through. Nothing else may depend on
/// pre-`finalize()` positions.
#[allow(clippy::too_many_arguments)]
fn parse_dynamic_symbols<Elf>(
    dynamic: &Symbols<'_, Elf>,
    endian: Elf::Endian,
    versions: &Versions<'_>,
    fallback: Option<&[u8]>,
    names: &mut NameBudget,
    libraries: &mut LibraryInterner,
    warnings: &mut Warnings,
) -> (Vec<ParsedImport>, Vec<ParsedExport>, BTreeMap<u32, u32>)
where
    Elf: FileHeader<Endian = Endianness>,
{
    let mut by_dynsym: BTreeMap<u32, u32> = BTreeMap::new();
    let little_endian = matches!(endian, Endianness::Little);
    let mut imports = Vec::new();
    let mut exports = Vec::new();
    let mut name_failures = 0u64;
    let mut examined_imports = 0usize;
    let mut examined_exports = 0usize;
    let mut import_capped = false;
    let mut export_capped = false;
    let mut names_exhausted = false;

    for (i, sym) in dynamic.symbols.iter().enumerate() {
        if import_capped && export_capped {
            break;
        }
        let raw_name = match name_at(dynamic.strings, u64::from(sym.st_name(endian))) {
            Some(n) => n,
            None => {
                name_failures += 1;
                // An unreadable name still cost a lookup: charge it to
                // whichever cap this symbol would have landed under, so a
                // table of broken names cannot buy unbounded work.
                if sym.is_undefined(endian) {
                    examined_imports += 1;
                    import_capped |= examined_imports >= IMPORT_CAP;
                } else {
                    examined_exports += 1;
                    export_capped |= examined_exports >= EXPORT_CAP;
                }
                continue;
            }
        };
        if raw_name.is_empty() {
            continue;
        }
        if sym.is_undefined(endian) {
            examined_imports += 1;
            if examined_imports > IMPORT_CAP {
                import_capped = true;
                continue;
            }
            let versioned = versions.file_for(i, little_endian);
            // A weak undefined symbol is *defined* to be allowed to stay
            // unresolved (`__gmon_start__`, `_ITM_*`), so nothing about the
            // needed libraries follows from its existence. Its `Verneed` entry
            // is still a fact, so only the deduction is withheld.
            let deduced = if sym.st_bind() == elf::STB_WEAK {
                None
            } else {
                fallback
            };
            let library = match versioned.or(deduced) {
                Some(raw) => libraries.intern(raw, names),
                None => libraries.intern(b"", names),
            };
            let Some(symbol) = names.take(raw_name) else {
                names_exhausted = true;
                break;
            };
            if let Ok(position) = u32::try_from(imports.len()) {
                if let Ok(index) = u32::try_from(i) {
                    by_dynsym.insert(index, position);
                }
            }
            imports.push(ParsedImport {
                library,
                symbol,
                slot_va: None,
            });
        } else if sym.st_bind() != elf::STB_LOCAL {
            examined_exports += 1;
            if examined_exports > EXPORT_CAP {
                export_capped = true;
                continue;
            }
            let Some(name) = names.take(raw_name) else {
                names_exhausted = true;
                break;
            };
            exports.push(ParsedExport {
                name,
                va: sym.st_value(endian).into(),
                forwarded: false,
            });
        }
    }

    if name_failures > 0 {
        warnings.push(
            ParseWarningCode::MalformedImports,
            format!("{name_failures} dynamic symbol name(s) unreadable; skipped"),
        );
    }
    if import_capped {
        warnings.push(
            ParseWarningCode::BudgetExhausted,
            format!("imports truncated at {IMPORT_CAP} examined entries"),
        );
    }
    if export_capped {
        warnings.push(
            ParseWarningCode::BudgetExhausted,
            format!("exports truncated at {EXPORT_CAP} examined entries"),
        );
    }
    if names_exhausted || names.is_exhausted() {
        warnings.push(
            ParseWarningCode::BudgetExhausted,
            format!(
                "name storage exhausted at {} bytes",
                super::NAME_BYTES_BUDGET
            ),
        );
    }
    (imports, exports, by_dynsym)
}

/// The `DT_NEEDED` list, in table order.
///
/// Read from the `.dynamic` section because §3.3 defines an import's library
/// as "`DT_NEEDED` match or `""` if unresolvable", and the version table alone
/// resolves only *versioned* symbols — on real binaries that leaves a third of
/// the imports unattributed (measured: `bash` 101/317, `gdb` 289/859,
/// `node` 779/1762), and §7.2.7 labels the mandala's ring 5 by library.
fn needed_libraries<Elf>(
    sections: &SectionTable<'_, Elf>,
    endian: Elf::Endian,
    data: &[u8],
    names: &mut NameBudget,
) -> Vec<String>
where
    Elf: FileHeader<Endian = Endianness>,
{
    let Ok(Some((entries, index))) = sections.dynamic(endian, data) else {
        return Vec::new();
    };
    let strings = section_bytes::<Elf>(sections, index, endian, data);
    let mut out = Vec::new();
    let mut examined = 0usize;
    for entry in entries {
        if entry.tag(endian) != elf::DT_NEEDED {
            continue;
        }
        // Entries **examined**, not kept: a `DT_NEEDED` whose string does not
        // read still costs a lookup, and a `.dynamic` section is as long as a
        // hostile file says it is.
        examined += 1;
        if examined > NEEDED_CAP {
            break;
        }
        if let Some(raw) = name_at(strings, entry.val(endian)) {
            match names.take_library(raw) {
                Some(name) => out.push(name),
                None => break,
            }
        }
    }
    out
}

/// `DT_NEEDED` entries a table this size cannot plausibly be describing.
const NEEDED_CAP: usize = 4_096;

/// The single `DT_NEEDED` entry no `Verneed` accounts for, if there is exactly
/// one.
///
/// This is §3.3's "`DT_NEEDED` match" for unversioned symbols. Three
/// conditions have to hold before it is applied, and the first two are the
/// caller's ([`parse_elf`], [`parse_dynamic_symbols`]) because they are
/// properties of the *image* and the *symbol*, not of the needed list:
///
/// 1. **The image is a program** (`PT_INTERP`). The inference is "this symbol
///    has to come from one of my needed libraries", and only an executable is
///    obliged to satisfy its undefined symbols out of its own dependency
///    closure. A shared object need not: a `dlopen`ed module resolves against
///    the host process (a PHP extension's `zend_*` symbols come from the PHP
///    binary, which appears in no `DT_NEEDED`), and any library may rely on
///    the global scope of whatever loads it.
/// 2. **The symbol is not weak.** A weak undefined symbol is by definition
///    permitted to remain unresolved — `__gmon_start__` and
///    `_ITM_(de)registerTMCloneTable` are emitted by every GNU toolchain and
///    deliberately resolved by nothing — so its existence implies nothing
///    about the needed libraries.
/// 3. **Exactly one needed library is unaccounted for** by any `Verneed`
///    entry, which is what this function decides. With two or more there is
///    nothing to deduce and the symbols stay unattributed — deliberately, and
///    deterministically.
///
/// What remains is an *inference*, not a theorem, so the residue is a
/// measurement rather than an argument. Audited against the libraries this
/// host actually resolves (`DT_RPATH`/`DT_RUNPATH` with `$ORIGIN`, then the
/// file's own directory, then `ldconfig -p`), over 4,095 files where the
/// deduction fires:
///
/// | slice | attributions | wrong |
/// |---|---|---|
/// | **kept**: non-weak, in a program | 48,349 | **202 (0.42%)**, and only 14 (0.03%) are undefined in the whole declared closure |
/// | withheld: weak, in a program | 7,670 | 7,668 (99.97%) |
/// | withheld: weak, in a non-program | 4,897 | 4,806 (98.14%) |
/// | withheld: non-weak, non-program with `DT_SONAME` | 35,002 | 2,112 (6.03%) |
/// | withheld: non-weak, non-program without one | 20,773 | 6,401 (30.81%) |
///
/// The 202 are one cause: a library that supplies *some* versioned symbols is
/// accounted for by a `Verneed` and may still export unversioned ones, so the
/// sole leftover gets them (LLVM binaries attributing zlib's `crc32` and
/// `uncompress` to `libzstd.so.1`).
///
/// **The `PT_INTERP` condition is a deliberate over-correction, and these are
/// its real numbers.** 69.3% of what the three conditions withhold would have
/// been *correct* — the `DT_SONAME` slice especially, at 6% wrong. Admitting
/// it would buy 32,890 true attributions for 2,112 false ones and take the
/// false rate from 0.42% to 2.8%. §5.2 turns each of these into a `lib!symbol`
/// fingerprint token, an unattributed import is a true statement, and a wrong
/// one is not: the trade stands. A later PR that wants ring-5 coverage more
/// than precision can flip condition 1 to `has_soname || is_program` and
/// should do it on this table rather than on an argument.
fn sole_unversioned_library(needed: &[String], versions: &Versions<'_>) -> Option<Vec<u8>> {
    let mut unaccounted: Option<&String> = None;
    for lib in needed {
        if versions.files.contains(lib) {
            continue;
        }
        if unaccounted.is_some() {
            return None; // more than one candidate: no deduction
        }
        unaccounted = Some(lib);
    }
    unaccounted.map(|s| s.as_bytes().to_vec())
}

/// Accounting for the relocation walk, in both directions: what is kept and
/// what is looked at.
///
/// Two counters against one cap, because the two are not the same number here.
/// A `SHT_RELA` entry examined is an entry recorded, but one `SHT_RELR` bitmap
/// word describes up to 63 relocations — or **none**, and a decoder that
/// charges only what it emits gives those 63 bit positions away for free. That
/// is the `ImportWalk` lesson (pe.rs) one path over: section file ranges may
/// overlap (§4.1), so many `SHT_RELR` headers can share one blob, and 4,096
/// headers over a 100,000-word blob of
/// zero bitmaps was 1.01 MiB of file and 8.4 s of parse with no warning,
/// because the output cap never fired.
///
/// So `RELOC_CAP` now bounds *both*: relocations retained, and table entries
/// or bitmap words examined. Charging per bitmap *bit position* instead was
/// measured and rejected — `libwireshark.so` walks 4,764,879 bit positions to
/// emit 1,934,855 real relocations, so that rule would truncate a real file.
#[derive(Debug, Default)]
struct RelocWalk {
    out: Vec<ParsedReloc>,
    /// Table entries and bitmap words looked at, whatever came of them.
    examined: usize,
    /// A cap stopped the walk.
    capped: bool,
}

impl RelocWalk {
    /// Charge one examined entry or word. False once the budget is spent.
    fn examine(&mut self) -> bool {
        if self.examined >= RELOC_CAP {
            self.capped = true;
            return false;
        }
        self.examined += 1;
        true
    }

    /// Record one relocation. False once the output cap is reached.
    fn push(&mut self, reloc: ParsedReloc) -> bool {
        if self.out.len() >= RELOC_CAP {
            self.capped = true;
            return false;
        }
        self.out.push(reloc);
        true
    }

    /// Charge a run of `available` entries that will each be recorded, and
    /// return how many of them both budgets cover.
    fn take_entries(&mut self, available: usize) -> usize {
        let room = RELOC_CAP
            .saturating_sub(self.examined)
            .min(RELOC_CAP.saturating_sub(self.out.len()));
        let take = available.min(room);
        self.examined += take;
        if take < available {
            self.capped = true;
        }
        take
    }
}

/// The symbol version table, decoded here rather than by `object`.
///
/// Only the `Verneed` half is decoded, because only it answers the question
/// §3.3 asks: which needed library does this undefined symbol come from. A
/// `Verdef` index describes a version this image *defines*, whose `file()` is
/// `None` — so an index that only a `Verdef` names is unattributed either way.
#[derive(Debug, Default)]
struct Versions<'data> {
    /// `.gnu.version`: one `u16` per dynamic symbol, in symbol order.
    versym: &'data [u8],
    /// Version index → the `Verneed` file that supplies it. Bounded by
    /// [`VERSION_ENTRY_CAP`], and the raw bytes, so no name is copied here.
    by_index: BTreeMap<u16, &'data [u8]>,
    /// The same files, folded, for [`sole_unversioned_library`]: one lookup
    /// per needed library rather than a scan of every index.
    files: BTreeSet<String>,
    /// True if the image has a version table at all.
    present: bool,
}

impl<'data> Versions<'data> {
    /// The `Verneed` file for a symbol, or `None` when the symbol is
    /// unversioned, locally versioned, or versioned by a `Verdef`.
    fn file_for(&self, symbol: usize, little: bool) -> Option<&'data [u8]> {
        let entry = self.versym.get(symbol.checked_mul(2)?..)?.get(..2)?;
        let raw = if little {
            u16::from_le_bytes([entry[0], entry[1]])
        } else {
            u16::from_be_bytes([entry[0], entry[1]])
        };
        // `VERSYM_HIDDEN` (0x8000) is a flag, not part of the index.
        let index = raw & 0x7fff;
        if index <= elf::VER_NDX_GLOBAL {
            return None;
        }
        self.by_index.get(&index).copied()
    }
}

/// `Verneed` and `Vernaux` records examined per parse.
///
/// The version table is the densest amplifier in the format: a `Verneed`
/// record is 16 bytes and declares up to 65,535 auxiliary records, whose
/// `vna_next` may be 0 (re-reading the same record) and whose `vn_next` may be
/// 1 (overlapping the previous record). `object` walks all of it and resolves
/// two unbounded strings per aux entry, which is 72 KiB of file for 18 s of
/// parse. Nothing above [`VERSION_INDEX_SCAN`] is ever consulted, so the cap
/// is four times that — far past any real image, where the largest count on
/// this host is 137 records.
const VERSION_ENTRY_CAP: usize = 4_096;

/// How many version indices a symbol may name. Version indices are assigned
/// densely from 2 by every linker in use; 1,024 is far past any real image.
const VERSION_INDEX_SCAN: u16 = 1_024;

/// Decode `.gnu.version` + `.gnu.version_r` (§4.1).
///
/// Hand-decoded rather than `SectionTable::versions`, for the reason
/// [`collect_relr`] is hand-decoded: the library's walk is unbounded in three
/// factors at once — `Verneed` records (`vn_next` may be 1), auxiliary records
/// per `Verneed` (`vn_cnt` up to 65,535, `vna_next` may be 0), and the scan
/// each of their two names costs (`StringTable::get`, bounded only by
/// `.dynstr`). 256 × 65,535 aux entries over a 64 KiB unterminated `.dynstr`
/// is **72 KiB of input and was 18.1 s of parse**, with no warning, and it
/// scales linearly in all three.
///
/// Here every record is charged to [`VERSION_ENTRY_CAP`], every chain must
/// advance, and both names go through [`name_at`]. Records that do not read
/// cost their own entry rather than the table (§4.1).
fn parse_versions<'data, Elf>(
    sections: &SectionTable<'data, Elf>,
    endian: Elf::Endian,
    data: &'data [u8],
    warnings: &mut Warnings,
) -> Versions<'data>
where
    Elf: FileHeader<Endian = Endianness>,
{
    let mut out = Versions::default();
    let Some(versym) = find_section::<Elf>(sections, endian, elf::SHT_GNU_VERSYM) else {
        return out;
    };
    out.present = true;
    out.versym = section_bytes::<Elf>(sections, SectionIndex(versym.0), endian, data);

    // `object` resolves version names through the string table of the symbol
    // table `.gnu.version` links to; same table, so the answers match.
    let strings = sections
        .section(SectionIndex(versym.1 as usize))
        .ok()
        .map(|symtab| {
            section_bytes::<Elf>(
                sections,
                SectionIndex(symtab.sh_link(endian) as usize),
                endian,
                data,
            )
        })
        .unwrap_or_default();

    let Some(verneed) = find_section::<Elf>(sections, endian, elf::SHT_GNU_VERNEED) else {
        return out;
    };
    let need = section_bytes::<Elf>(sections, SectionIndex(verneed.0), endian, data);
    let little = matches!(endian, Endianness::Little);

    let mut examined = 0usize;
    let mut unreadable = 0u64;
    let mut offset = 0usize;
    loop {
        if examined >= VERSION_ENTRY_CAP {
            break;
        }
        examined += 1;
        let Some(record) = need.get(offset..).and_then(|r| r.get(..16)) else {
            unreadable += 1;
            break;
        };
        let count = read_u16(record, 2, little);
        let file = name_at(strings, u64::from(read_u32(record, 4, little)));
        let aux = read_u32(record, 8, little) as usize;
        let next = read_u32(record, 12, little) as usize;

        let mut aux_offset = offset.checked_add(aux);
        for _ in 0..count {
            if examined >= VERSION_ENTRY_CAP {
                break;
            }
            examined += 1;
            let Some(entry) = aux_offset
                .and_then(|o| need.get(o..))
                .and_then(|r| r.get(..16))
            else {
                unreadable += 1;
                break;
            };
            let index = read_u16(entry, 6, little) & 0x7fff;
            if index > elf::VER_NDX_GLOBAL {
                if let Some(file) = file {
                    out.by_index.insert(index, file);
                }
            }
            let aux_next = read_u32(entry, 12, little) as usize;
            // A zero `vna_next` re-reads the same record in `object`'s walk,
            // `vn_cnt` times over, to no effect but the scanning; the chain
            // has to advance to mean anything.
            if aux_next == 0 {
                break;
            }
            aux_offset = aux_offset.and_then(|o| o.checked_add(aux_next));
        }

        if next == 0 {
            break;
        }
        offset = match offset.checked_add(next) {
            Some(o) => o,
            None => break,
        };
    }

    // `sole_unversioned_library` only ever consulted indices below
    // `VERSION_INDEX_SCAN`, and that stays true: an index a real linker never
    // emits should not silently account for a needed library.
    for (index, file) in &out.by_index {
        if *index < VERSION_INDEX_SCAN {
            out.files.insert(fold_library(file));
        }
    }
    if unreadable > 0 {
        warnings.push(
            ParseWarningCode::MalformedImports,
            format!("{unreadable} symbol version record(s) unreadable; skipped"),
        );
    }
    if examined >= VERSION_ENTRY_CAP {
        warnings.push(
            ParseWarningCode::BudgetExhausted,
            format!("symbol version table truncated at {VERSION_ENTRY_CAP} records examined"),
        );
    }
    out
}

/// The first section of a type, as `(index, sh_link)`.
fn find_section<Elf>(
    sections: &SectionTable<'_, Elf>,
    endian: Elf::Endian,
    sh_type: u32,
) -> Option<(usize, u32)>
where
    Elf: FileHeader<Endian = Endianness>,
{
    sections
        .iter()
        .enumerate()
        .find(|(_, s)| s.sh_type(endian) == sh_type)
        .map(|(i, s)| (i, s.sh_link(endian)))
}

fn read_u16(bytes: &[u8], at: usize, little: bool) -> u16 {
    let b = [bytes[at], bytes[at + 1]];
    if little {
        u16::from_le_bytes(b)
    } else {
        u16::from_be_bytes(b)
    }
}

fn read_u32(bytes: &[u8], at: usize, little: bool) -> u32 {
    let b = [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]];
    if little {
        u32::from_le_bytes(b)
    } else {
        u32::from_be_bytes(b)
    }
}

/// Relocation targets from every `SHT_REL`/`SHT_RELA`/`SHT_RELR` section.
///
/// `keep` is the same section-count cap `parse_sections` applied, so the two
/// views describe the same set of sections — §4.6 attributes relocation bytes
/// to sections, and a relocation from a section that is not in
/// `ContainerParse.sections` would have nowhere to land.
///
/// The walk has a second job, done here because it is the only pass that reads
/// relocation symbol indices: binding `ParsedImport::slot_va`. A relocation
/// against an undefined dynamic symbol names the word the loader patches with
/// that symbol's address — a `.got.plt` entry for `JUMP_SLOT`, a `.got` entry
/// for `GLOB_DAT` — and that word is what §4.4.2's PLT stubs jump through, so
/// resolving a thunk to an import is a lookup on it. Which relocation *types*
/// do this is per-architecture (`R_386_JMP_SLOT` and `R_X86_64_JUMP_SLOT` are
/// both 7, `R_AARCH64_JUMP_SLOT` is 1026), so the type is not consulted at
/// all: any relocation whose symbol is an import binds that import's slot, and
/// the first binding wins. A relocation type that patches something other than
/// a pointer would bind a slot no stub jumps through, which costs nothing —
/// the thunk scan matches an address it finds in the code, not the other way
/// round.
///
/// Only relocation sections whose `sh_link` is the `.dynsym` participate:
/// indices in a `.symtab`-linked table mean something else entirely.
#[allow(clippy::too_many_arguments)]
fn parse_relocations<Elf>(
    sections: &SectionTable<'_, Elf>,
    header: &Elf,
    endian: Elf::Endian,
    data: &[u8],
    keep: usize,
    dynsym_section: Option<usize>,
    by_dynsym: &BTreeMap<u32, u32>,
    imports: &mut [ParsedImport],
    warnings: &mut Warnings,
) -> Vec<ParsedReloc>
where
    Elf: FileHeader<Endian = Endianness>,
{
    let is_mips64el = header.is_mips64el(endian);
    let mut walk = RelocWalk::default();
    let mut failures = 0u64;
    let mut bind = |section_link: u32, symbol: u32, va: u64| {
        if by_dynsym.is_empty()
            || dynsym_section.is_none_or(|index| u64::from(section_link) != index as u64)
        {
            return;
        }
        let Some(position) = by_dynsym.get(&symbol) else {
            return;
        };
        if let Some(import) = imports.get_mut(*position as usize) {
            if import.slot_va.is_none() {
                import.slot_va = Some(va);
            }
        }
    };

    for sec in sections.iter().take(keep) {
        if walk.capped {
            break;
        }
        let link = sec.sh_link(endian);
        match sec.sh_type(endian) {
            elf::SHT_RELA => match sec.rela(endian, data) {
                Ok(Some((entries, _link))) => {
                    let take = walk.take_entries(entries.len());
                    for rela in entries.iter().take(take) {
                        let va = rela.r_offset(endian).into();
                        bind(link, rela.r_sym(endian, is_mips64el), va);
                        walk.out.push(ParsedReloc {
                            va,
                            raw_type: rela.r_type(endian, is_mips64el),
                        });
                    }
                }
                Ok(None) => {}
                Err(_) => failures += 1,
            },
            elf::SHT_REL => match sec.rel(endian, data) {
                Ok(Some((entries, _link))) => {
                    let take = walk.take_entries(entries.len());
                    for rel in entries.iter().take(take) {
                        let va = rel.r_offset(endian).into();
                        bind(link, rel.r_sym(endian), va);
                        walk.out.push(ParsedReloc {
                            va,
                            raw_type: rel.r_type(endian),
                        });
                    }
                }
                Ok(None) => {}
                Err(_) => failures += 1,
            },
            elf::SHT_RELR => match sec.data(endian, data) {
                Ok(bytes) => collect_relr::<Elf>(bytes, endian, &mut walk),
                Err(_) => failures += 1,
            },
            _ => {}
        }
    }

    if failures > 0 {
        warnings.push(
            ParseWarningCode::MalformedRelocs,
            format!("{failures} relocation section(s) unreadable; skipped"),
        );
    }
    if walk.capped {
        warnings.push(
            ParseWarningCode::BudgetExhausted,
            format!("relocations truncated at {RELOC_CAP} entries examined"),
        );
    }
    walk.out
}

/// Decode a `SHT_RELR` section: a stream of words where an even word is an
/// address and an odd word is a bitmap relocating the words that follow it.
///
/// Hand-decoded rather than using `object::read::elf::RelrIterator`, whose
/// `offset += wordsize` step is an unchecked add: a hostile bitmap with a base
/// address near `u64::MAX` panics it in a debug build, and §9.6 says panics
/// are bugs. Here the walk stops at the first address that would overflow.
///
/// Every iteration of every loop below is charged to `walk`: one unit per word
/// examined, one per relocation recorded. The bit walk visits **set bits
/// only** (`trailing_zeros`), so a bitmap word that describes nothing costs
/// one charge and nothing else — it used to cost 63 uncharged iterations,
/// which is what made 1.01 MiB of shared `SHT_RELR` headers an 8.4 s parse.
fn collect_relr<Elf>(bytes: &[u8], endian: Elf::Endian, walk: &mut RelocWalk)
where
    Elf: FileHeader<Endian = Endianness>,
{
    let wide = Elf::is_type_64_sized();
    let word = if wide { 8usize } else { 4 };
    let stride = word as u64;
    // `R_*_RELATIVE` is 8 on x86, x86-64, AArch64 and RISC-V; RELR entries are
    // relative relocations by definition, so record that type.
    const R_RELATIVE: u32 = 8;
    let bit_count = if wide { 63u64 } else { 31 };

    let mut base: Option<u64> = None;
    for chunk in bytes.chunks_exact(word) {
        if !walk.examine() {
            return;
        }
        let value = read_word(chunk, wide, endian);
        if value & 1 == 0 {
            if !walk.push(ParsedReloc {
                va: value,
                raw_type: R_RELATIVE,
            }) {
                return;
            }
            base = Some(value);
            continue;
        }
        let Some(start) = base else { continue };
        // How many steps fit before the address would overflow. Stepping one
        // word at a time and stopping at the first `checked_add` failure
        // reaches exactly this many, so the stopping point is unchanged.
        let steps = bit_count.min((u64::MAX - start) / stride);
        let mut bits = value >> 1;
        while bits != 0 {
            let bit = u64::from(bits.trailing_zeros());
            if bit >= steps {
                break;
            }
            // `(bit + 1) * stride <= steps * stride <= u64::MAX - start`.
            if !walk.push(ParsedReloc {
                va: start + (bit + 1) * stride,
                raw_type: R_RELATIVE,
            }) {
                return;
            }
            bits &= bits - 1;
        }
        // The next bitmap continues from where this one ended.
        base = Some(start + steps * stride);
    }
}

fn read_word(chunk: &[u8], wide: bool, endian: Endianness) -> u64 {
    let little = matches!(endian, Endianness::Little);
    if wide {
        let mut b = [0u8; 8];
        b.copy_from_slice(&chunk[..8]);
        if little {
            u64::from_le_bytes(b)
        } else {
            u64::from_be_bytes(b)
        }
    } else {
        let mut b = [0u8; 4];
        b.copy_from_slice(&chunk[..4]);
        u64::from(if little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        })
    }
}
