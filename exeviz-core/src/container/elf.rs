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
    Dyn, FileHeader, ProgramHeader, Rel, Rela, SectionHeader, SectionTable, Sym, VersionIndex,
    VersionTable,
};
use object::{Endianness, SectionIndex, StringTable, SymbolIndex};

use super::{
    cap_count, clamp_file_range, clamp_vsize, detect_overlaps, fold_library, ContainerArch,
    ContainerError, ContainerFormat, ContainerParse, FileRange, FormatHint, LibraryInterner,
    NameBudget, ParseWarningCode, ParsedExport, ParsedImport, ParsedReloc, ParsedSection,
    ParsedSegment, SectionRole, SegmentRole, Warnings, EXPORT_CAP, IMPORT_CAP, PERM_R, PERM_W,
    PERM_X, RELOC_CAP, SECTION_COUNT_CAP, SEGMENT_COUNT_CAP,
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
    let parsed_sections = parse_sections::<Elf>(
        &sections,
        endian,
        file_len,
        kept_sections,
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

    let versions = match sections.versions(endian, data) {
        Ok(v) => v,
        Err(e) => {
            warnings.push(
                ParseWarningCode::MalformedImports,
                format!("symbol version table unreadable: {e}"),
            );
            None
        }
    };

    let needed = needed_libraries::<Elf>(&sections, endian, data, &mut names);
    // The `DT_NEEDED` deduction applies to programs only — see
    // [`sole_unversioned_library`]. `PT_INTERP` is the file saying it is one.
    let is_program = segments.iter().any(|s| s.role == SegmentRole::Interp);
    let fallback = if is_program {
        sole_unversioned_library::<Elf>(&needed, versions.as_ref())
    } else {
        None
    };
    let (imports, exports) = parse_dynamic_symbols::<Elf>(
        &dynamic,
        endian,
        versions.as_ref(),
        fallback.as_deref(),
        &mut names,
        &mut libraries,
        &mut warnings,
    );
    let relocs = parse_relocations::<Elf>(
        &sections,
        header,
        endian,
        data,
        kept_sections,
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
        relocs,
        needed_libraries: needed,
        header_ranges,
        has_symbols,
        warnings: warnings.into_vec(),
    })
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

fn parse_sections<Elf>(
    sections: &SectionTable<'_, Elf>,
    endian: Elf::Endian,
    file_len: u64,
    keep: usize,
    names: &mut NameBudget,
    warnings: &mut Warnings,
) -> Vec<ParsedSection>
where
    Elf: FileHeader<Endian = Endianness>,
{
    let mut out = Vec::with_capacity(keep.min(1024));
    let mut name_failures = 0u64;

    for (index, sec) in sections.iter().take(keep).enumerate() {
        let name = match sections.section_name(endian, sec) {
            // A name refused by the budget becomes empty rather than stopping
            // the walk: a section without a name is still a section.
            Ok(n) => names.take(n).unwrap_or_default(),
            Err(_) => {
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
/// how far that is — see [`string_at`].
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

/// Read a NUL-terminated name out of a string table's bytes, scanning at most
/// [`super::NAME_LEN_CAP`] + 1 of them.
///
/// `StringTable::get` scans to the first NUL in the whole table, and nothing
/// bounds how far that is: 300,000 `.dynsym` entries pointing into one
/// unterminated 4 MiB `.dynstr` is 10.9 MiB of file and was **13.1 s** of
/// parse — 27.8 s at 14.8 MiB, quadratic in file size, and ~20 minutes at the
/// 100 MiB §12.1 budgets 20 s for. The name is truncated to `NAME_LEN_CAP`
/// anyway, so that is how far the read goes; where `object` refuses a name
/// with no terminator this returns the truncation, which §4.1 prefers to
/// dropping the symbol.
fn string_at(strings: &[u8], offset: u64) -> Option<&[u8]> {
    let rest = strings.get(usize::try_from(offset).ok()?..)?;
    let window = &rest[..rest.len().min(super::NAME_LEN_CAP + 1)];
    let end = window.iter().position(|b| *b == 0).unwrap_or(window.len());
    Some(&window[..end])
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
#[allow(clippy::too_many_arguments)]
fn parse_dynamic_symbols<Elf>(
    dynamic: &Symbols<'_, Elf>,
    endian: Elf::Endian,
    versions: Option<&VersionTable<'_, Elf>>,
    fallback: Option<&[u8]>,
    names: &mut NameBudget,
    libraries: &mut LibraryInterner,
    warnings: &mut Warnings,
) -> (Vec<ParsedImport>, Vec<ParsedExport>)
where
    Elf: FileHeader<Endian = Endianness>,
{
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
        let raw_name = match string_at(dynamic.strings, u64::from(sym.st_name(endian))) {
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
        let index = SymbolIndex(i);

        if sym.is_undefined(endian) {
            examined_imports += 1;
            if examined_imports > IMPORT_CAP {
                import_capped = true;
                continue;
            }
            let versioned = versions.and_then(|v| {
                let vi = v.version_index(endian, index);
                v.version(vi).ok().flatten().and_then(|ver| ver.file())
            });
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
            imports.push(ParsedImport {
                library,
                symbol,
                iat_va: None,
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
    (imports, exports)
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
        if let Some(raw) = string_at(strings, entry.val(endian)) {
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
///    the global scope of whatever loads it. Applying the deduction to
///    libraries was wrong for **2.4%** of the attributions it produced;
///    applying it to modules was wrong for most of them.
/// 2. **The symbol is not weak.** A weak undefined symbol is by definition
///    permitted to remain unresolved — `__gmon_start__` and
///    `_ITM_(de)registerTMCloneTable` are emitted by every GNU toolchain and
///    deliberately resolved by nothing — so its existence implies nothing
///    about the needed libraries. It was 12,296 confidently wrong tokens on
///    this host.
/// 3. **Exactly one needed library is unaccounted for** by any `Verneed`
///    entry, which is what this function decides. With two or more there is
///    nothing to deduce and the symbols stay unattributed — deliberately, and
///    deterministically.
///
/// What remains is an *inference*, not a theorem, and the honest description
/// of the residue is a measurement rather than an argument: 43,245 fallback
/// attributions across this host's programs, of which **60 (0.14%)** name a
/// library that does not define the symbol — mostly because a library that
/// supplies some versioned symbols (so a `Verneed` accounts for it) may also
/// export unversioned ones. Before conditions 1 and 2 the same measurement was
/// 12,804 of 69,571 (18.4%). §5.2 turns these into `lib!symbol` fingerprint
/// tokens, so the trade is deliberate: an unattributed import is a true
/// statement, and no volume of attributions is worth a false one.
fn sole_unversioned_library<Elf>(
    needed: &[String],
    versions: Option<&VersionTable<'_, Elf>>,
) -> Option<Vec<u8>>
where
    Elf: FileHeader<Endian = Endianness>,
{
    let mut unaccounted: Option<&String> = None;
    for lib in needed {
        if version_files_contain::<Elf>(versions, lib) {
            continue;
        }
        if unaccounted.is_some() {
            return None; // more than one candidate: no deduction
        }
        unaccounted = Some(lib);
    }
    unaccounted.map(|s| s.as_bytes().to_vec())
}

/// Does any `Verneed` entry name this library?
///
/// `VersionTable` exposes versions by index, not the `Verneed` list, so the
/// walk goes over the version indices the table holds. The table is small (one
/// entry per version symbol, and 64 is a large number of versions).
fn version_files_contain<Elf>(versions: Option<&VersionTable<'_, Elf>>, library: &str) -> bool
where
    Elf: FileHeader<Endian = Endianness>,
{
    let Some(versions) = versions else {
        return false;
    };
    for index in 0..VERSION_INDEX_SCAN {
        let Ok(Some(version)) = versions.version(VersionIndex(index)) else {
            continue;
        };
        if let Some(file) = version.file() {
            if fold_library(file) == library {
                return true;
            }
        }
    }
    false
}

/// How many version indices to scan when matching `Verneed` files. Version
/// indices are assigned densely from 2 by every linker in use; 1,024 is far
/// past any real image and keeps the scan bounded on a hostile one.
const VERSION_INDEX_SCAN: u16 = 1_024;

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

/// Relocation targets from every `SHT_REL`/`SHT_RELA`/`SHT_RELR` section.
///
/// `keep` is the same section-count cap `parse_sections` applied, so the two
/// views describe the same set of sections — §4.6 attributes relocation bytes
/// to sections, and a relocation from a section that is not in
/// `ContainerParse.sections` would have nowhere to land.
fn parse_relocations<Elf>(
    sections: &SectionTable<'_, Elf>,
    header: &Elf,
    endian: Elf::Endian,
    data: &[u8],
    keep: usize,
    warnings: &mut Warnings,
) -> Vec<ParsedReloc>
where
    Elf: FileHeader<Endian = Endianness>,
{
    let is_mips64el = header.is_mips64el(endian);
    let mut walk = RelocWalk::default();
    let mut failures = 0u64;

    for sec in sections.iter().take(keep) {
        if walk.capped {
            break;
        }
        match sec.sh_type(endian) {
            elf::SHT_RELA => match sec.rela(endian, data) {
                Ok(Some((entries, _link))) => {
                    let take = walk.take_entries(entries.len());
                    walk.out
                        .extend(entries.iter().take(take).map(|rela| ParsedReloc {
                            va: rela.r_offset(endian).into(),
                            raw_type: rela.r_type(endian, is_mips64el),
                        }));
                }
                Ok(None) => {}
                Err(_) => failures += 1,
            },
            elf::SHT_REL => match sec.rel(endian, data) {
                Ok(Some((entries, _link))) => {
                    let take = walk.take_entries(entries.len());
                    walk.out
                        .extend(entries.iter().take(take).map(|rel| ParsedReloc {
                            va: rel.r_offset(endian).into(),
                            raw_type: rel.r_type(endian),
                        }));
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
