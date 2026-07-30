//! PE backend (§4.1).
//!
//! Like the ELF side this uses `object`'s low-level reader — `ImageNtHeaders`,
//! `SectionTable`, `DataDirectories` — so that a broken import directory costs
//! the imports and nothing else.
//!
//! Two PE-specific conventions, both recorded here because they shape every
//! address in the output:
//!
//! * **Addresses are absolute.** PE tables store RVAs; everything this module
//!   emits is `image_base + rva` (saturating), so ELF and PE feed the same
//!   VA-space consumers without a per-format special case.
//! * **Segments are sections.** PE has no program header table, so each
//!   section also becomes a `Load` segment whose `raw_kind` is the section's
//!   `Characteristics` word — exactly what §3.3 specifies for the field.

use object::pe;
use object::read::pe::{
    optional_header_magic, DataDirectories, DelayLoadImportTable, ImageNtHeaders,
    ImageOptionalHeader, ImageThunkData, ImportTable, SectionTable,
};
use object::LittleEndian as LE;
use std::sync::Arc;

use super::{
    cap_count, clamp_file_range, clamp_vsize, detect_overlaps, name_at, ContainerArch,
    ContainerError, ContainerFormat, ContainerParse, FileRange, FormatHint, LibraryInterner,
    NameBudget, ParseWarningCode, ParsedExport, ParsedImport, ParsedReloc, ParsedSection,
    ParsedSegment, ParsedSymbol, SectionRole, SegmentRole, SymbolSource, VaRange, Warnings,
    EXPORT_CAP, IMPORT_CAP, PERM_R, PERM_W, PERM_X, RELOC_CAP, SECTION_COUNT_CAP, SYMBOL_CAP,
};

/// Parse a PE image, dispatching on the optional header magic.
///
/// `MZ` is a weaker claim than `\x7fELF`: DOS, NE, LE and LX executables all
/// start with it, and this host has 50 of them (Wine's 16-bit `.fon` fonts).
/// So the `PE\0\0` signature is checked first, and its absence is
/// [`ContainerError::Unrecognized`] — "not a PE" — rather than a malformed
/// header. Once the signature is there, the file is a PE and any later
/// failure is a header defect.
pub(super) fn parse(data: &[u8]) -> Result<ContainerParse, ContainerError> {
    if !has_nt_signature(data) {
        return Err(ContainerError::Unrecognized);
    }
    let magic = optional_header_magic(data).map_err(header_error)?;
    match magic {
        pe::IMAGE_NT_OPTIONAL_HDR64_MAGIC => {
            parse_pe::<pe::ImageNtHeaders64>(data, ContainerFormat::Pe32Plus)
        }
        pe::IMAGE_NT_OPTIONAL_HDR32_MAGIC => {
            parse_pe::<pe::ImageNtHeaders32>(data, ContainerFormat::Pe32)
        }
        other => Err(ContainerError::HeaderMalformed {
            format: FormatHint::Pe,
            reason: format!("unsupported optional header magic {other:#06x}"),
        }),
    }
}

fn header_error(e: object::read::Error) -> ContainerError {
    ContainerError::HeaderMalformed {
        format: FormatHint::Pe,
        reason: e.to_string(),
    }
}

/// Does `e_lfanew` point at `PE\0\0`?
fn has_nt_signature(data: &[u8]) -> bool {
    let Ok(dos) = pe::ImageDosHeader::parse(data) else {
        return false;
    };
    let offset = dos.nt_headers_offset() as usize;
    let Some(end) = offset.checked_add(4) else {
        return false;
    };
    data.get(offset..end) == Some(b"PE\0\0".as_slice())
}

fn parse_pe<Pe: ImageNtHeaders>(
    data: &[u8],
    format: ContainerFormat,
) -> Result<ContainerParse, ContainerError> {
    let dos = pe::ImageDosHeader::parse(data).map_err(header_error)?;
    let mut offset = u64::from(dos.nt_headers_offset());
    let (nt, dirs) = Pe::parse(data, &mut offset).map_err(header_error)?;
    let file_len = data.len() as u64;
    let mut warnings = Warnings::default();
    let mut names = NameBudget::default();
    let mut libraries = LibraryInterner::default();

    let optional = nt.optional_header();
    let image_base = optional.image_base();
    let entry_rva = optional.address_of_entry_point();
    // A zero entry RVA means "no entry point" (common for DLLs and resource
    // images); reporting the image base as the entry would be a lie.
    let entry_va = if entry_rva == 0 {
        0
    } else {
        image_base.saturating_add(u64::from(entry_rva))
    };

    let sections = match nt.sections(data, offset) {
        Ok(s) => s,
        Err(e) => {
            warnings.push(
                ParseWarningCode::MalformedSectionTable,
                format!("section table unreadable: {e}"),
            );
            warnings.truncated("section table extends past end of file");
            SectionTable::default()
        }
    };
    let strings = coff_strings::<Pe>(nt, data);

    let header_ranges = header_ranges(
        optional.size_of_headers(),
        offset,
        &sections,
        file_len,
        &mut warnings,
    );
    let (parsed_sections, segments) = parse_sections(
        &sections,
        strings,
        image_base,
        file_len,
        &dirs,
        &mut names,
        &mut warnings,
    );
    detect_overlaps(&parsed_sections, &mut warnings);

    let imports = parse_imports::<Pe>(
        data,
        &dirs,
        &sections,
        image_base,
        &mut names,
        &mut libraries,
        &mut warnings,
    );
    let exports = parse_exports(
        data,
        &dirs,
        &sections,
        image_base,
        &mut names,
        &mut warnings,
    );
    let relocs = parse_relocations(data, &dirs, &sections, image_base, &mut warnings);

    // MSVC keeps its symbols in an external PDB, but a COFF symbol table is
    // still legal in an image and mingw emits one, so it is read rather than
    // counted (§4.4.2 seed 3).
    let symbols =
        parse_coff_symbols::<Pe>(nt, data, &sections, image_base, &mut names, &mut warnings);
    let coff_symbols = nt.file_header().number_of_symbols.get(LE) > 0;
    let has_symbols = coff_symbols || !exports.is_empty();
    if !has_symbols {
        warnings.push(
            ParseWarningCode::NoSymbols,
            "no COFF symbols and no exports",
        );
    }

    Ok(ContainerParse {
        format,
        arch: machine_arch(nt.file_header().machine.get(LE)),
        // Every PE variant exeviz reads is little-endian; the format has no
        // big-endian encoding in practice.
        little_endian: true,
        entry_va,
        image_base,
        sections: parsed_sections,
        segments,
        imports,
        exports,
        symbols,
        relocs,
        exception_table: directory_range(&dirs, pe::IMAGE_DIRECTORY_ENTRY_EXCEPTION, image_base),
        tls_directory: directory_range(&dirs, pe::IMAGE_DIRECTORY_ENTRY_TLS, image_base),
        // A PE names its dependencies in the import table itself; there is no
        // separate `DT_NEEDED` list to report.
        needed_libraries: Vec::new(),
        header_ranges,
        has_symbols,
        warnings: warnings.into_vec(),
    })
}

fn machine_arch(machine: u16) -> ContainerArch {
    match machine {
        pe::IMAGE_FILE_MACHINE_I386 => ContainerArch::X86,
        pe::IMAGE_FILE_MACHINE_AMD64 => ContainerArch::X86_64,
        pe::IMAGE_FILE_MACHINE_ARM64 | pe::IMAGE_FILE_MACHINE_ARM64EC => {
            ContainerArch::Other("Aarch64".to_owned())
        }
        pe::IMAGE_FILE_MACHINE_ARMNT | pe::IMAGE_FILE_MACHINE_ARM => {
            ContainerArch::Other("Arm".to_owned())
        }
        pe::IMAGE_FILE_MACHINE_RISCV32 => ContainerArch::Other("Riscv32".to_owned()),
        pe::IMAGE_FILE_MACHINE_RISCV64 => ContainerArch::Other("Riscv64".to_owned()),
        other => ContainerArch::Other(format!("PeMachine{other:#06x}")),
    }
}

/// The DOS header, NT headers and section table (§4.6 class 0).
///
/// `SizeOfHeaders` is the loader's answer, and it is wrong in both directions
/// on hostile input. Too small (zero, say) and the section table falls outside
/// the header range, so the range is widened to the end of the table that was
/// actually read. Too large — `0xffffffff` on a 1.5 KiB file — and every byte
/// in the image becomes a header byte, which matters because §4.6 gives
/// `Header` top classification precedence: the whole tapestry would render as
/// header. So the range is also *narrowed* to the first section's raw data,
/// which is where headers demonstrably end, and any correction is reported
/// (`TruncatedFile` when the file is simply shorter than the declared
/// headers, `MalformedSectionTable` when a section starts inside them).
fn header_ranges(
    size_of_headers: u32,
    section_table_offset: u64,
    sections: &SectionTable<'_>,
    file_len: u64,
    warnings: &mut Warnings,
) -> Vec<FileRange> {
    let table_end = section_table_offset.saturating_add((sections.len() as u64).saturating_mul(40));
    let declared = u64::from(size_of_headers).max(table_end);

    // The lowest non-zero `PointerToRawData`: headers cannot extend into it.
    let first_raw = sections
        .iter()
        .map(|s| s.pointer_to_raw_data.get(LE))
        .filter(|p| *p != 0)
        .map(u64::from)
        .min();
    let bounded = match first_raw {
        Some(first) if first < declared && first >= table_end => {
            warnings.push(
                ParseWarningCode::MalformedSectionTable,
                format!(
                    "SizeOfHeaders {declared:#x} overlaps section data at {first:#x}; \
                     header range truncated"
                ),
            );
            first
        }
        _ => declared,
    };

    let c = clamp_file_range(0, bounded, file_len);
    if c.clamped {
        warnings.truncated(format!(
            "header range [0,+{bounded:#x}) extends past end of file"
        ));
    }
    if c.range.is_empty() {
        Vec::new()
    } else {
        vec![c.range]
    }
}

#[allow(clippy::too_many_arguments)]
fn parse_sections(
    sections: &SectionTable<'_>,
    strings: &[u8],
    image_base: u64,
    file_len: u64,
    dirs: &DataDirectories<'_>,
    names: &mut NameBudget,
    warnings: &mut Warnings,
) -> (Vec<ParsedSection>, Vec<ParsedSegment>) {
    let keep = cap_count(sections.len(), SECTION_COUNT_CAP, "sections", warnings);
    let mut parsed = Vec::with_capacity(keep);
    let mut segments = Vec::with_capacity(keep);
    let mut name_failures = 0u64;

    for (index, sec) in sections.iter().take(keep).enumerate() {
        let name = match section_name(sec, strings) {
            Some(n) => names.take(n).unwrap_or_default(),
            None => {
                // The `/N` lookup failed: fall back to the eight header bytes
                // *as a name*, which means stopping at the first NUL — the raw
                // field is NUL-padded, and `"/4\0\0\0\0\0\0"` would carry
                // six of them into the fingerprint.
                name_failures += 1;
                names.take(raw_section_name(sec)).unwrap_or_default()
            }
        };
        let characteristics = sec.characteristics.get(LE);
        let rva = sec.virtual_address.get(LE);
        let raw_ptr = sec.pointer_to_raw_data.get(LE);
        let raw_size = sec.size_of_raw_data.get(LE);
        let virtual_size = sec.virtual_size.get(LE);

        // `PointerToRawData == 0` means the section has no file bytes; some
        // linkers leave `SizeOfRawData` non-zero anyway, and following it
        // would attribute the file header to a `.bss`.
        let file = if raw_ptr == 0 {
            FileRange::default()
        } else {
            let c = clamp_file_range(u64::from(raw_ptr), u64::from(raw_size), file_len);
            if c.clamped {
                warnings.push(
                    ParseWarningCode::SectionClamped,
                    format!(
                        "section {index} {name:?} file range [{raw_ptr:#x},+{raw_size:#x}) \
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

        // A zero `VirtualSize` means "same as the raw size" to the loader.
        let declared_vsize = if virtual_size == 0 {
            u64::from(raw_size)
        } else {
            u64::from(virtual_size)
        };
        let (vsize, vclamped) = clamp_vsize(declared_vsize);
        if vclamped {
            warnings.vsize_clamped(format!(
                "section {index} {name:?} virtual size {declared_vsize:#x} clamped to {vsize:#x}"
            ));
        }

        let va = image_base.saturating_add(u64::from(rva));
        let perms = pe_perms(characteristics);
        let role = section_role(
            &name,
            characteristics,
            rva,
            virtual_size.max(raw_size),
            dirs,
        );

        segments.push(ParsedSegment {
            role: SegmentRole::Load,
            raw_kind: characteristics,
            va,
            vsize,
            file,
            perms,
        });
        parsed.push(ParsedSection {
            name,
            role,
            va,
            vsize,
            file,
            perms,
            raw_type: 0,
            raw_flags: u64::from(characteristics),
        });
    }
    // The ELF backend reports this; the PE one used to drop it silently.
    if name_failures > 0 {
        warnings.push(
            ParseWarningCode::MalformedSectionTable,
            format!("{name_failures} section name(s) unreadable; recorded from the header"),
        );
    }
    (parsed, segments)
}

/// One data directory as an absolute VA range, or `None` when the image
/// declares none (§4.4.2 seeds 5 and 8).
///
/// A directory with a zero address or a zero size declares nothing; both
/// spellings are common in real images and neither points at a table.
fn directory_range(dirs: &DataDirectories<'_>, index: usize, image_base: u64) -> Option<VaRange> {
    let dir = dirs.get(index)?;
    let rva = dir.virtual_address.get(LE);
    let len = u64::from(dir.size.get(LE));
    if rva == 0 || len == 0 {
        return None;
    }
    Some(VaRange {
        va: image_base.saturating_add(u64::from(rva)),
        len,
    })
}

/// Defined, function-typed COFF symbols, in table order (§4.4.2 seed 3).
///
/// A PE image usually has none — MSVC puts its symbols in a PDB — but the
/// table is legal in an image and mingw emits one, and it is the only symbolic
/// seed a PE without exports can offer.
///
/// Hand-decoded from the 18-byte records for the reason every other table in
/// this module is: `object`'s COFF symbol reader resolves each long name
/// through `StringTable::get`, an unbounded scan per entry (§4.1). Auxiliary
/// records are skipped by the count the record itself declares, which is also
/// what keeps the walk linear: a record that declares a huge auxiliary count
/// simply ends the walk early rather than being re-read.
fn parse_coff_symbols<Pe: ImageNtHeaders>(
    nt: &Pe,
    data: &[u8],
    sections: &SectionTable<'_>,
    image_base: u64,
    names: &mut NameBudget,
    warnings: &mut Warnings,
) -> Vec<ParsedSymbol> {
    /// `IMAGE_SYM_DTYPE_FUNCTION`, in the derived-type nibble of `Type`.
    const DTYPE_FUNCTION: u16 = 2;
    /// `IMAGE_SYM_CLASS_EXTERNAL` and `IMAGE_SYM_CLASS_STATIC`: the two
    /// storage classes that carry a defined address. `IMAGE_SYM_CLASS_FUNCTION`
    /// (101) is the `.bf`/`.ef` bracketing pair, which names no function.
    const CLASS_EXTERNAL: u8 = 2;
    const CLASS_STATIC: u8 = 3;
    const RECORD_LEN: usize = 18;

    let header = nt.file_header();
    let declared = header.number_of_symbols.get(LE) as usize;
    let offset = header.pointer_to_symbol_table.get(LE) as usize;
    if declared == 0 || offset == 0 {
        return Vec::new();
    }
    let strings = coff_strings::<Pe>(nt, data);
    let Some(table) = data.get(offset..) else {
        warnings.push(
            ParseWarningCode::MalformedSectionTable,
            "COFF symbol table starts past end of file",
        );
        return Vec::new();
    };
    let available = table.len() / RECORD_LEN;
    let examined = declared.min(available).min(SYMBOL_CAP);
    if declared > examined {
        warnings.push(
            ParseWarningCode::BudgetExhausted,
            format!("COFF symbols truncated at {examined} of {declared} declared entries"),
        );
    }

    let mut out = Vec::new();
    let mut index = 0usize;
    while index < examined {
        let record = &table[index * RECORD_LEN..index * RECORD_LEN + RECORD_LEN];
        let aux = usize::from(record[17]);
        // The record's own auxiliary count is the stride; `+ 1` keeps it
        // advancing even when the count is zero, which is what bounds the walk.
        index += 1 + aux;

        let symbol_type = u16::from_le_bytes([record[14], record[15]]);
        let storage_class = record[16];
        if (symbol_type >> 4) & 0xf != DTYPE_FUNCTION
            || (storage_class != CLASS_EXTERNAL && storage_class != CLASS_STATIC)
        {
            continue;
        }
        // 1-based, with 0 = undefined and the negatives = absolute/debug:
        // none of those has an address in this image.
        let section_number = i16::from_le_bytes([record[12], record[13]]);
        let Ok(section_index) = usize::try_from(i32::from(section_number) - 1) else {
            continue;
        };
        let Some(section) = sections.iter().nth(section_index) else {
            continue;
        };
        let value = u32::from_le_bytes([record[8], record[9], record[10], record[11]]);
        let va = image_base
            .saturating_add(u64::from(section.virtual_address.get(LE)))
            .saturating_add(u64::from(value));

        // A short name is the eight bytes themselves, NUL-padded; a long one
        // is a zero word followed by an offset into the COFF string table.
        let raw = if record[..4] == [0, 0, 0, 0] {
            let string_offset = u32::from_le_bytes([record[4], record[5], record[6], record[7]]);
            name_at(strings, u64::from(string_offset)).unwrap_or(&[])
        } else {
            let end = record[..8].iter().position(|b| *b == 0).unwrap_or(8);
            &record[..end]
        };
        out.push(ParsedSymbol {
            name: names.take(raw).unwrap_or_default(),
            va,
            // COFF records no size; the auxiliary function-definition record
            // carries one, and reading it would be a second walk for a field
            // discovery does not use (see `ParsedSymbol::size`).
            size: 0,
            source: SymbolSource::SymTab,
            ifunc: false,
        });
    }
    out
}

/// The eight-byte name field, stopping at the first NUL.
fn raw_section_name(sec: &pe::ImageSectionHeader) -> &[u8] {
    let end = sec
        .name
        .iter()
        .position(|b| *b == 0)
        .unwrap_or(sec.name.len());
    &sec.name[..end]
}

/// A PE section name: the header field, or the COFF string table for the
/// `/offset` and `//base64-offset` long-name forms.
///
/// Hand-decoded for the reason every other name in this module is: the
/// library's version resolves the long form through `StringTable::get`, which
/// scans to the next NUL in a table as long as the file — 4,096 sections is
/// 4,096 such scans, 10.1 s on a 100 MiB input. The offset decoding below is
/// `object`'s, byte for byte; only the read at the end is bounded.
fn section_name<'data>(
    sec: &'data pe::ImageSectionHeader,
    strings: &'data [u8],
) -> Option<&'data [u8]> {
    let bytes = &sec.name;
    if bytes[0] != b'/' {
        return Some(raw_section_name(sec));
    }
    let offset = if bytes[1] == b'/' {
        let mut offset = 0u64;
        for byte in bytes[2..].iter() {
            let digit = match byte {
                b'A'..=b'Z' => byte - b'A',
                b'a'..=b'z' => byte - b'a' + 26,
                b'0'..=b'9' => byte - b'0' + 52,
                b'+' => 62,
                b'/' => 63,
                _ => return None,
            };
            offset = offset.checked_mul(64)?.checked_add(u64::from(digit))?;
        }
        offset
    } else {
        let mut offset = 0u64;
        for byte in bytes[1..].iter() {
            let digit = match byte {
                b'0'..=b'9' => byte - b'0',
                0 => break,
                _ => return None,
            };
            offset = offset.checked_mul(10)?.checked_add(u64::from(digit))?;
        }
        offset
    };
    name_at(strings, offset)
}

/// The COFF string table's bytes: it follows the symbol table, and its first
/// four bytes are its own length (so offset 4 is the first string).
fn coff_strings<'data, Pe: ImageNtHeaders>(nt: &Pe, data: &'data [u8]) -> &'data [u8] {
    let header = nt.file_header();
    let symbols = u64::from(header.pointer_to_symbol_table.get(LE));
    if symbols == 0 {
        return &[];
    }
    let start =
        symbols.saturating_add(u64::from(header.number_of_symbols.get(LE)).saturating_mul(18));
    let file_len = data.len() as u64;
    let Ok(start_usize) = usize::try_from(start) else {
        return &[];
    };
    let Some(prefix) = data.get(start_usize..).and_then(|d| d.get(..4)) else {
        return &[];
    };
    let length = u64::from(u32::from_le_bytes([
        prefix[0], prefix[1], prefix[2], prefix[3],
    ]));
    let c = clamp_file_range(start, length, file_len);
    data.get(c.range.start as usize..c.range.end() as usize)
        .unwrap_or(&[])
}

fn pe_perms(characteristics: u32) -> u8 {
    let mut perms = 0;
    if characteristics & pe::IMAGE_SCN_MEM_READ != 0 {
        perms |= PERM_R;
    }
    if characteristics & pe::IMAGE_SCN_MEM_WRITE != 0 {
        perms |= PERM_W;
    }
    if characteristics & pe::IMAGE_SCN_MEM_EXECUTE != 0 {
        perms |= PERM_X;
    }
    perms
}

/// Classify a PE section.
///
/// Conventional names win over data-directory containment, and the reason is
/// proportion rather than pedantry: mingw puts a 60-byte import directory
/// inside a 200 KiB `.rdata`, and calling that whole section an import table
/// would be a lie the picture would repeat. Directory containment is the
/// fallback for sections whose name says nothing — which is exactly the
/// packer/obfuscator case it is there for.
fn section_role(
    name: &str,
    characteristics: u32,
    rva: u32,
    size: u32,
    dirs: &DataDirectories<'_>,
) -> SectionRole {
    if characteristics & (pe::IMAGE_SCN_CNT_CODE | pe::IMAGE_SCN_MEM_EXECUTE) != 0 {
        return SectionRole::Code;
    }
    match name {
        ".idata" => return SectionRole::ImportTable,
        ".edata" => return SectionRole::ExportTable,
        ".reloc" => return SectionRole::Relocations,
        ".rsrc" => return SectionRole::Resources,
        ".rdata" | ".pdata" | ".xdata" | ".eh_frame" | ".buildid" => return SectionRole::Rodata,
        ".data" | ".tls" => return SectionRole::Data,
        ".bss" => return SectionRole::Bss,
        ".gnu_debuglink" | ".stab" | ".stabstr" => return SectionRole::DebugInfo,
        _ => {}
    }
    if name.starts_with(".debug") || name.starts_with('/') {
        // `/N` names are long names in the COFF string table; MSVC uses them
        // for `.debug$S`-style sections in objects, and linkers keep them for
        // debug data in images.
        return SectionRole::DebugInfo;
    }
    let contains = |index: usize| -> bool {
        dirs.get(index).is_some_and(|d| {
            let dir_rva = d.virtual_address.get(LE);
            let dir_size = d.size.get(LE);
            dir_size != 0
                && dir_rva >= rva
                && u64::from(dir_rva) < u64::from(rva).saturating_add(u64::from(size))
        })
    };
    if contains(pe::IMAGE_DIRECTORY_ENTRY_IMPORT) || contains(pe::IMAGE_DIRECTORY_ENTRY_IAT) {
        return SectionRole::ImportTable;
    }
    if contains(pe::IMAGE_DIRECTORY_ENTRY_EXPORT) {
        return SectionRole::ExportTable;
    }
    if contains(pe::IMAGE_DIRECTORY_ENTRY_BASERELOC) {
        return SectionRole::Relocations;
    }
    if contains(pe::IMAGE_DIRECTORY_ENTRY_RESOURCE) {
        return SectionRole::Resources;
    }
    if characteristics & pe::IMAGE_SCN_CNT_UNINITIALIZED_DATA != 0
        && characteristics & pe::IMAGE_SCN_CNT_INITIALIZED_DATA == 0
    {
        return SectionRole::Bss;
    }
    if characteristics & pe::IMAGE_SCN_MEM_WRITE != 0 {
        return SectionRole::Data;
    }
    if characteristics & pe::IMAGE_SCN_CNT_INITIALIZED_DATA != 0 {
        return SectionRole::Rodata;
    }
    SectionRole::Other
}

/// Accounting shared by the classic and delay-load import phases.
///
/// The counters are the point. `IMPORT_CAP` used to bound only the imports
/// *pushed*, and a thunk whose hint/name lookup failed pushed nothing — so a
/// file with `D` descriptors all pointing at one `T`-entry thunk list of
/// unreadable names bought `D × T` work for `20·D + 8·T` bytes. Measured
/// before the fix: 733 KiB of input, 17.6 s of parse. Counting *examined*
/// thunks against the same cap makes the walk linear in the cap.
#[derive(Debug, Default)]
struct ImportWalk {
    /// Thunks and descriptors examined, whatever came of them.
    examined: usize,
    /// The cap stopped the walk.
    capped: bool,
    /// Hint/name lookups that failed, counted rather than formatted: one
    /// message per failure is itself an amplification (16,385 formatted
    /// strings, all discarded by the warning cap).
    name_failures: u64,
    /// Thunk-list reads that failed.
    thunk_failures: u64,
}

impl ImportWalk {
    /// Charge one examined entry. Returns false once the budget is spent.
    fn charge(&mut self) -> bool {
        self.examined += 1;
        if self.examined > IMPORT_CAP {
            self.capped = true;
            return false;
        }
        true
    }

    fn stopped(&self) -> bool {
        self.capped
    }

    fn report(&self, warnings: &mut Warnings) {
        if self.name_failures > 0 {
            warnings.push(
                ParseWarningCode::MalformedImports,
                format!("{} import name(s) unreadable; skipped", self.name_failures),
            );
        }
        if self.thunk_failures > 0 {
            warnings.push(
                ParseWarningCode::MalformedImports,
                format!(
                    "{} import thunk list(s) unreadable; skipped",
                    self.thunk_failures
                ),
            );
        }
        if self.capped {
            warnings.push(
                ParseWarningCode::BudgetExhausted,
                format!("imports truncated at {IMPORT_CAP} examined entries"),
            );
        }
    }
}

/// One section's bytes and virtual address, for bounded name reads.
///
/// The import tables address their strings by RVA into the section that holds
/// them, and `ImportTable::name`/`hint_name` resolve those with a scan to the
/// next NUL — bounded by the section, of which there may be `IMPORT_CAP`
/// lookups. Same defect as the export path, one table over; same fix.
#[derive(Debug, Clone, Copy, Default)]
struct NameSection<'data> {
    data: &'data [u8],
    address: u32,
}

impl<'data> NameSection<'data> {
    fn of(data: &'data [u8], sections: &SectionTable<'data>, rva: u32) -> Self {
        match sections.pe_data_containing(data, rva) {
            Some((section, address)) => NameSection {
                data: section,
                address,
            },
            None => NameSection::default(),
        }
    }

    /// A NUL-terminated string at an RVA.
    fn at(&self, rva: u32) -> Option<&'data [u8]> {
        name_at(self.data, u64::from(rva.wrapping_sub(self.address)))
    }

    /// A thunk's hint/name entry: a `u16` hint, then the name. Empty names
    /// are no name at all, which is how `object` treats them.
    fn thunk_name(&self, rva: u32) -> Option<&'data [u8]> {
        let offset = u64::from(rva.wrapping_sub(self.address)).checked_add(2)?;
        name_at(self.data, offset).filter(|n| !n.is_empty())
    }
}

fn parse_imports<Pe: ImageNtHeaders>(
    data: &[u8],
    dirs: &DataDirectories<'_>,
    sections: &SectionTable<'_>,
    image_base: u64,
    names: &mut NameBudget,
    libraries: &mut LibraryInterner,
    warnings: &mut Warnings,
) -> Vec<ParsedImport> {
    let mut out = Vec::new();
    let mut walk = ImportWalk::default();

    match dirs.import_table(data, sections) {
        Ok(Some(table)) => {
            // Descriptors, thunks and names are usually in one section, but
            // need not be: `object` decides by the first descriptor's name
            // RVA, and so does this.
            let dir_rva = dirs
                .get(pe::IMAGE_DIRECTORY_ENTRY_IMPORT)
                .map(|d| d.virtual_address.get(LE))
                .unwrap_or(0);
            let mut strings = NameSection::of(data, sections, dir_rva);
            if let Ok(mut descriptors) = table.descriptors() {
                if let Ok(Some(first)) = descriptors.next() {
                    let named = NameSection::of(data, sections, first.name.get(LE));
                    if !named.data.is_empty() {
                        strings = named;
                    }
                }
            }
            collect_imports::<Pe>(
                &table, strings, image_base, &mut out, &mut walk, names, libraries, warnings,
            );
        }
        Ok(None) => {}
        Err(e) => warnings.push(
            ParseWarningCode::MalformedImports,
            format!("import directory unreadable: {e}"),
        ),
    }

    // Delay-load imports are imports: a program that calls `printf` through a
    // delay-load stub still depends on `msvcrt`. They share the walk budget,
    // because a hostile file can put its amplification in either table.
    match dirs.delay_load_import_table(data, sections) {
        Ok(Some(table)) => {
            let dir_rva = dirs
                .get(pe::IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT)
                .map(|d| d.virtual_address.get(LE))
                .unwrap_or(0);
            let strings = NameSection::of(data, sections, dir_rva);
            collect_delay_load_imports::<Pe>(
                &table, strings, image_base, &mut out, &mut walk, names, libraries, warnings,
            );
        }
        Ok(None) => {}
        Err(e) => warnings.push(
            ParseWarningCode::MalformedImports,
            format!("delay-load import directory unreadable: {e}"),
        ),
    }

    walk.report(warnings);
    if names.is_exhausted() {
        warnings.push(
            ParseWarningCode::BudgetExhausted,
            format!(
                "name storage exhausted at {} bytes",
                super::NAME_BYTES_BUDGET
            ),
        );
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn collect_imports<'data, Pe: ImageNtHeaders>(
    table: &ImportTable<'data>,
    strings: NameSection<'data>,
    image_base: u64,
    out: &mut Vec<ParsedImport>,
    walk: &mut ImportWalk,
    names: &mut NameBudget,
    libraries: &mut LibraryInterner,
    warnings: &mut Warnings,
) {
    let mut descriptors = match table.descriptors() {
        Ok(d) => d,
        Err(e) => {
            warnings.push(
                ParseWarningCode::MalformedImports,
                format!("import descriptors unreadable: {e}"),
            );
            return;
        }
    };
    loop {
        // A descriptor is 20 bytes of work whether or not its thunks resolve.
        if !walk.charge() {
            return;
        }
        let descriptor = match descriptors.next() {
            Ok(Some(d)) => d,
            Ok(None) => return,
            Err(e) => {
                warnings.push(
                    ParseWarningCode::MalformedImports,
                    format!("import descriptor unreadable: {e}"),
                );
                return;
            }
        };
        let library = match strings.at(descriptor.name.get(LE)) {
            Some(n) => libraries.intern(n, names),
            None => libraries.intern(b"", names),
        };
        // The lookup table holds the names; the address table holds the slots
        // the loader patches. Both have the same shape, and a bound image has
        // only the address table left, so fall back to it.
        let name_rva = descriptor.original_first_thunk.get(LE);
        let iat_rva = descriptor.first_thunk.get(LE);
        let thunk_rva = if name_rva == 0 { iat_rva } else { name_rva };
        let thunks = match table.thunks(thunk_rva) {
            Ok(t) => t,
            Err(_) => {
                walk.thunk_failures += 1;
                continue;
            }
        };
        collect_thunks::<Pe>(
            &library, thunks, iat_rva, image_base, strings, out, walk, names,
        );
        if walk.stopped() || names.is_exhausted() {
            return;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_delay_load_imports<'data, Pe: ImageNtHeaders>(
    table: &DelayLoadImportTable<'data>,
    strings: NameSection<'data>,
    image_base: u64,
    out: &mut Vec<ParsedImport>,
    walk: &mut ImportWalk,
    names: &mut NameBudget,
    libraries: &mut LibraryInterner,
    warnings: &mut Warnings,
) {
    let mut descriptors = match table.descriptors() {
        Ok(d) => d,
        Err(e) => {
            warnings.push(
                ParseWarningCode::MalformedImports,
                format!("delay-load descriptors unreadable: {e}"),
            );
            return;
        }
    };
    loop {
        if !walk.charge() {
            return;
        }
        let descriptor = match descriptors.next() {
            Ok(Some(d)) => d,
            Ok(None) => return,
            Err(e) => {
                warnings.push(
                    ParseWarningCode::MalformedImports,
                    format!("delay-load descriptor unreadable: {e}"),
                );
                return;
            }
        };
        let library = match strings.at(descriptor.dll_name_rva.get(LE)) {
            Some(n) => libraries.intern(n, names),
            None => libraries.intern(b"", names),
        };
        let thunks = match table.thunks(descriptor.import_name_table_rva.get(LE)) {
            Ok(t) => t,
            Err(_) => {
                walk.thunk_failures += 1;
                continue;
            }
        };
        collect_thunks::<Pe>(
            &library,
            thunks,
            descriptor.import_address_table_rva.get(LE),
            image_base,
            strings,
            out,
            walk,
            names,
        );
        if walk.stopped() || names.is_exhausted() {
            return;
        }
    }
}

/// Walk one DLL's thunk list, recording a name (or `#ordinal`) per slot.
///
/// Every thunk examined is charged to the shared walk budget — including the
/// ones whose name lookup fails, which is the whole point (see [`ImportWalk`]).
#[allow(clippy::too_many_arguments)]
fn collect_thunks<'data, Pe: ImageNtHeaders>(
    library: &Arc<str>,
    mut thunks: object::read::pe::ImportThunkList<'data>,
    iat_rva: u32,
    image_base: u64,
    strings: NameSection<'data>,
    out: &mut Vec<ParsedImport>,
    walk: &mut ImportWalk,
    names: &mut NameBudget,
) {
    // One IAT slot is one thunk: 4 bytes in PE32, 8 in PE32+.
    let slot_size = core::mem::size_of::<Pe::ImageThunkData>() as u64;
    let mut slot = 0u64;
    loop {
        if !walk.charge() {
            return;
        }
        let thunk = match thunks.next::<Pe>() {
            Ok(Some(t)) => t,
            Ok(None) => return,
            Err(_) => {
                walk.thunk_failures += 1;
                return;
            }
        };
        let symbol = if thunk.is_ordinal() {
            format!("#{}", thunk.ordinal())
        } else {
            match strings.thunk_name(thunk.address()) {
                Some(name) => match names.take(name) {
                    Some(symbol) => symbol,
                    // Name storage is spent: stop, rather than record a
                    // library with no symbol.
                    None => return,
                },
                None => {
                    walk.name_failures += 1;
                    slot = slot.saturating_add(1);
                    continue;
                }
            }
        };
        let iat_va = if iat_rva == 0 {
            None
        } else {
            Some(
                image_base
                    .saturating_add(u64::from(iat_rva))
                    .saturating_add(slot.saturating_mul(slot_size)),
            )
        };
        out.push(ParsedImport {
            library: Arc::clone(library),
            symbol,
            slot_va: iat_va,
        });
        slot = slot.saturating_add(1);
    }
}

fn parse_exports(
    data: &[u8],
    dirs: &DataDirectories<'_>,
    sections: &SectionTable<'_>,
    image_base: u64,
    names: &mut NameBudget,
    warnings: &mut Warnings,
) -> Vec<ParsedExport> {
    let table = match dirs.export_table(data, sections) {
        Ok(Some(t)) => t,
        Ok(None) => return Vec::new(),
        Err(e) => {
            // §3.7 has no `MalformedExports`; the export table is import-table
            // machinery from the schema's point of view.
            warnings.push(
                ParseWarningCode::MalformedImports,
                format!("export directory unreadable: {e}"),
            );
            return Vec::new();
        }
    };
    // The directory's own bytes and address, for bounded name reads.
    let (export_data, export_va) = match dirs.get(pe::IMAGE_DIRECTORY_ENTRY_EXPORT) {
        Some(d) => (
            d.data(data, sections).unwrap_or(&[]),
            d.virtual_address.get(LE),
        ),
        None => (&[][..], 0),
    };

    // The address table is a borrowed slice of the file — 4 bytes per export,
    // no allocation. `ExportTable::exports()` is not used because it
    // materializes one ~48-byte `Export` record for *every* entry before any
    // cap can look at it: a 100 MiB PE whose directory declares 26 M
    // addresses cost 1,721 MiB of resident memory (§12.1 allows input + 400
    // MiB) to produce at most `EXPORT_CAP` exports. It also resolves every
    // name and every forwarder string with an unbounded scan-to-NUL, which is
    // quadratic in file size (measured: 4.9 MiB of export table with one
    // unterminated name string took 4.4 s, ~31 min extrapolated to 100 MiB).
    let addresses = table.addresses();
    let kept = addresses.len().min(EXPORT_CAP);
    let mut capped = addresses.len() > kept;
    let mut name_failures = 0u64;

    // Name pointers, indexed by address-table index, for the retained prefix
    // only: 8 bytes per retained export, and the walk stops at the cap.
    let mut name_pointers: Vec<Option<u32>> = vec![None; kept];
    for (examined, (pointer, ordinal_index)) in table.name_iter().enumerate() {
        if examined >= EXPORT_CAP {
            capped = true;
            break;
        }
        match name_pointers.get_mut(usize::from(ordinal_index)) {
            Some(slot) => *slot = Some(pointer),
            // An ordinal index past the address table is what `object` calls
            // "Invalid PE export ordinal"; past the *cap* is just an export
            // this parse is not keeping.
            None => {
                if usize::from(ordinal_index) >= addresses.len() {
                    name_failures += 1;
                }
            }
        }
    }
    if capped {
        warnings.push(
            ParseWarningCode::BudgetExhausted,
            format!("exports truncated at {EXPORT_CAP} examined entries"),
        );
    }

    let ordinal_base = table.ordinal_base();
    let mut out = Vec::with_capacity(kept.min(4096));
    for (index, address) in addresses.iter().take(kept).enumerate() {
        let rva = address.get(LE);
        let ordinal = ordinal_base.wrapping_add(index as u32);
        let name = match name_pointers[index].and_then(|p| export_name(export_data, export_va, p)) {
            Some(raw) => match names.take(raw) {
                Some(name) => name,
                None => break,
            },
            None => {
                if name_pointers[index].is_some() {
                    name_failures += 1;
                }
                format!("#{ordinal}")
            }
        };
        // A forwarder's "address" points inside the export directory, at the
        // `library.symbol` string the loader chases. It resolves in another
        // image, so it has no address here; §3.3's `Export.va` gets 0 and the
        // flag says why. Which of the two it is comes from the same range test
        // `object` uses — but without reading the string, whose length no
        // table bounds.
        if table.is_forward(rva) {
            out.push(ParsedExport {
                name,
                va: 0,
                forwarded: true,
            });
        } else {
            out.push(ParsedExport {
                name,
                va: image_base.saturating_add(u64::from(rva)),
                forwarded: false,
            });
        }
    }
    if name_failures > 0 {
        warnings.push(
            ParseWarningCode::MalformedImports,
            format!("{name_failures} export name(s) unreadable; recorded by ordinal"),
        );
    }
    if names.is_exhausted() {
        warnings.push(
            ParseWarningCode::BudgetExhausted,
            format!(
                "name storage exhausted at {} bytes",
                super::NAME_BYTES_BUDGET
            ),
        );
    }
    out
}

/// Read one export name out of the export directory's bytes.
///
/// `ExportTable::name_from_pointer` scans to the first NUL in the whole
/// directory, and nothing bounds how far that is: a hostile PE points every
/// name pointer at one unterminated megabyte and pays `names × megabytes`.
/// The name is truncated to [`super::NAME_LEN_CAP`] regardless, so the window
/// is one byte longer than that — every name `object` can read, this reads
/// identically; where `object` fails the whole table for a missing
/// terminator, this truncates one name and keeps the table (§4.1).
fn export_name(export_data: &[u8], export_va: u32, pointer: u32) -> Option<&[u8]> {
    let offset = pointer.wrapping_sub(export_va) as usize;
    let rest = export_data.get(offset..)?;
    let window = &rest[..rest.len().min(super::NAME_LEN_CAP + 1)];
    let end = window.iter().position(|b| *b == 0).unwrap_or(window.len());
    Some(&window[..end])
}

fn parse_relocations(
    data: &[u8],
    dirs: &DataDirectories<'_>,
    sections: &SectionTable<'_>,
    image_base: u64,
    warnings: &mut Warnings,
) -> Vec<ParsedReloc> {
    let mut blocks = match dirs.relocation_blocks(data, sections) {
        Ok(Some(b)) => b,
        Ok(None) => return Vec::new(),
        Err(e) => {
            warnings.push(
                ParseWarningCode::MalformedRelocs,
                format!("base relocation directory unreadable: {e}"),
            );
            return Vec::new();
        }
    };
    let mut out = Vec::new();
    let mut capped = false;
    loop {
        match blocks.next() {
            Ok(Some(block)) => {
                for reloc in block {
                    if out.len() >= RELOC_CAP {
                        capped = true;
                        break;
                    }
                    // `IMAGE_REL_BASED_ABSOLUTE` is block padding, not a
                    // relocation; counting it would inflate the density map.
                    if reloc.typ == pe::IMAGE_REL_BASED_ABSOLUTE {
                        continue;
                    }
                    out.push(ParsedReloc {
                        va: image_base.saturating_add(u64::from(reloc.virtual_address)),
                        raw_type: u32::from(reloc.typ),
                    });
                }
                if capped {
                    break;
                }
            }
            Ok(None) => break,
            Err(e) => {
                warnings.push(
                    ParseWarningCode::MalformedRelocs,
                    format!("base relocation block unreadable: {e}"),
                );
                break;
            }
        }
    }
    if capped {
        warnings.push(
            ParseWarningCode::BudgetExhausted,
            format!("relocations truncated at {RELOC_CAP}"),
        );
    }
    out
}
