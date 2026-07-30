//! Synthetic PE images (PE32 and PE32+).
//!
//! Same two-pass shape as the ELF builder: section sizes and therefore the
//! whole layout are fixed first, then the content is written with every RVA
//! known. Sections are `FileAlignment`-aligned on disk and
//! `SectionAlignment`-aligned in memory, exactly as a real linker emits them,
//! so file offsets and RVAs genuinely differ (the ELF fixtures use the
//! identity mapping, so between the two formats both cases are covered).

use crate::writer::{Endian, Writer};

const IMAGE_DOS_SIGNATURE: u16 = 0x5a4d; // "MZ"
const IMAGE_NT_SIGNATURE: u32 = 0x0000_4550; // "PE\0\0"
const NT_HEADERS_OFFSET: usize = 0x80;

pub(crate) const IMAGE_FILE_MACHINE_I386: u16 = 0x014c;
pub(crate) const IMAGE_FILE_MACHINE_AMD64: u16 = 0x8664;

const IMAGE_FILE_EXECUTABLE_IMAGE: u16 = 0x0002;
const IMAGE_FILE_LARGE_ADDRESS_AWARE: u16 = 0x0020;
const IMAGE_FILE_32BIT_MACHINE: u16 = 0x0100;
const IMAGE_FILE_DLL: u16 = 0x2000;

const IMAGE_SCN_CNT_CODE: u32 = 0x0000_0020;
const IMAGE_SCN_CNT_INITIALIZED_DATA: u32 = 0x0000_0040;
const IMAGE_SCN_CNT_UNINITIALIZED_DATA: u32 = 0x0000_0080;
const IMAGE_SCN_MEM_DISCARDABLE: u32 = 0x0200_0000;
const IMAGE_SCN_MEM_EXECUTE: u32 = 0x2000_0000;
const IMAGE_SCN_MEM_READ: u32 = 0x4000_0000;
const IMAGE_SCN_MEM_WRITE: u32 = 0x8000_0000;

const FILE_ALIGNMENT: u32 = 0x200;
const SECTION_ALIGNMENT: u32 = 0x1000;

/// Which shape of image to synthesize.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeKind {
    /// Console executable with imports, exports and base relocations.
    Exe,
    /// DLL: same tables plus the DLL characteristic and a forwarded export.
    Dll,
}

/// Everything that varies between the PE fixtures.
#[derive(Debug, Clone, Copy)]
pub struct PeSpec {
    /// PE32+ when true, PE32 when false.
    pub plus: bool,
    /// `Machine` field.
    pub machine: u16,
    /// Image shape.
    pub kind: PeKind,
}

impl PeSpec {
    fn image_base(&self) -> u64 {
        match (self.plus, self.kind) {
            (true, PeKind::Exe) => 0x1_4000_0000,
            (true, PeKind::Dll) => 0x1_8000_0000,
            (false, PeKind::Exe) => 0x0040_0000,
            (false, PeKind::Dll) => 0x1000_0000,
        }
    }

    fn optional_header_size(&self) -> u16 {
        // Standard + windows-specific fields, then 16 data directories.
        if self.plus {
            240
        } else {
            224
        }
    }
}

/// An import: one DLL and the names (or ordinals) taken from it.
#[derive(Debug, Clone, Copy)]
struct ImportDll {
    dll: &'static str,
    /// `(name, hint)` pairs imported by name.
    by_name: &'static [(&'static str, u16)],
    /// Ordinals imported without a name.
    by_ordinal: &'static [u16],
}

/// The delay-load import, in its own directory (data directory 13). Real
/// toolchains emit these for optional dependencies; exeviz counts them as
/// imports because a program that calls through a delay-load stub still
/// depends on the library.
const DELAY_IMPORT: ImportDll = ImportDll {
    dll: "DELAYED.dll",
    by_name: &[("DelayedFunc", 0x0011)],
    by_ordinal: &[0x002a],
};

const IMPORTS: &[ImportDll] = &[
    ImportDll {
        dll: "KERNEL32.dll",
        by_name: &[("ExitProcess", 0x0165), ("GetLastError", 0x0276)],
        by_ordinal: &[],
    },
    ImportDll {
        dll: "msvcrt.dll",
        by_name: &[("printf", 0x0421)],
        by_ordinal: &[0x0007],
    },
];

/// A planned section.
#[derive(Debug, Clone)]
struct Sec {
    name: &'static str,
    characteristics: u32,
    /// Size of the content in memory (before alignment).
    vsize: u32,
    /// Content bytes, filled in pass two; empty for `.bss`-style sections.
    data: Vec<u8>,
    rva: u32,
    file_off: u32,
    raw_size: u32,
}

fn align_up(v: u32, a: u32) -> u32 {
    v.div_ceil(a) * a
}

/// Build one PE image.
pub fn build(spec: &PeSpec) -> Vec<u8> {
    let text = code_blob(spec);
    let rdata_plan = RdataPlan::new(spec);
    let data: Vec<u8> = {
        let mut v = b"exeviz synthetic fixture\0".to_vec();
        v.resize(0x40, 0);
        // A UTF-16LE run, which is what a Windows binary's strings actually
        // look like and what §3.6's `Utf16String` class exists for. No fixture
        // had one, so class 7 was unreachable from the committed corpus.
        for character in "exeviz wide-character fixture".chars() {
            let mut units = [0u16; 2];
            for unit in character.encode_utf16(&mut units) {
                v.extend_from_slice(&unit.to_le_bytes());
            }
        }
        v.extend_from_slice(&[0, 0]);
        v.resize(0xc0, 0);
        v
    };

    // --- pass one: sizes and layout -----------------------------------------
    let section_count = 5u32; // .text .rdata .data .reloc .debug$S
    let headers_size = NT_HEADERS_OFFSET
        + 4
        + 20
        + usize::from(spec.optional_header_size())
        + 40 * section_count as usize;
    let headers_size = align_up(headers_size as u32, FILE_ALIGNMENT);

    let mut secs = vec![
        Sec {
            name: ".text",
            characteristics: IMAGE_SCN_CNT_CODE | IMAGE_SCN_MEM_EXECUTE | IMAGE_SCN_MEM_READ,
            vsize: text.len() as u32,
            data: text,
            rva: 0,
            file_off: 0,
            raw_size: 0,
        },
        Sec {
            name: ".rdata",
            characteristics: IMAGE_SCN_CNT_INITIALIZED_DATA | IMAGE_SCN_MEM_READ,
            vsize: rdata_plan.size,
            data: Vec::new(),
            rva: 0,
            file_off: 0,
            raw_size: 0,
        },
        Sec {
            name: ".data",
            characteristics: IMAGE_SCN_CNT_INITIALIZED_DATA
                | IMAGE_SCN_CNT_UNINITIALIZED_DATA
                | IMAGE_SCN_MEM_READ
                | IMAGE_SCN_MEM_WRITE,
            vsize: data.len() as u32 + 0x80, // trailing uninitialized bytes
            data,
            rva: 0,
            file_off: 0,
            raw_size: 0,
        },
        Sec {
            name: ".reloc",
            characteristics: IMAGE_SCN_CNT_INITIALIZED_DATA
                | IMAGE_SCN_MEM_DISCARDABLE
                | IMAGE_SCN_MEM_READ,
            vsize: RELOC_BLOCK_SIZE,
            data: Vec::new(),
            rva: 0,
            file_off: 0,
            raw_size: 0,
        },
        Sec {
            name: ".debug$S",
            characteristics: IMAGE_SCN_CNT_INITIALIZED_DATA
                | IMAGE_SCN_MEM_DISCARDABLE
                | IMAGE_SCN_MEM_READ,
            vsize: 0x20,
            data: {
                let mut v = b"exeviz fixture debug\0".to_vec();
                v.resize(0x20, 0);
                v
            },
            rva: 0,
            file_off: 0,
            raw_size: 0,
        },
    ];
    assert_eq!(secs.len() as u32, section_count);

    let mut rva = align_up(headers_size, SECTION_ALIGNMENT);
    let mut off = headers_size;
    for s in &mut secs {
        s.rva = rva;
        s.file_off = off;
        s.raw_size = align_up(s.vsize, FILE_ALIGNMENT);
        rva = align_up(rva + s.vsize, SECTION_ALIGNMENT);
        off += s.raw_size;
    }
    let image_size = rva;
    let file_size = off;

    // The import thunk's displacement, now that both ends are placed. PE32 has
    // no RIP-relative addressing, so its `jmp [disp32]` carries the absolute
    // address — the other form §4.4.2's scan resolves.
    if spec.machine == IMAGE_FILE_MACHINE_AMD64 || spec.machine == IMAGE_FILE_MACHINE_I386 {
        let text_rva = secs
            .iter()
            .find(|s| s.name == ".text")
            .expect("no .text section")
            .rva;
        let iat_rva = secs
            .iter()
            .find(|s| s.name == ".rdata")
            .expect("no .rdata section")
            .rva
            + rdata_plan.iat_off;
        let slot = u64::from(iat_rva) + spec.image_base();
        let next = u64::from(text_rva + THUNK_OFFSET + 6) + spec.image_base();
        let disp = if spec.plus {
            (slot as i64 - next as i64) as u32
        } else {
            slot as u32
        };
        let text = secs
            .iter_mut()
            .find(|s| s.name == ".text")
            .expect("no .text section");
        text.data[THUNK_DISP_OFFSET..THUNK_DISP_OFFSET + 4].copy_from_slice(&disp.to_le_bytes());
    }

    let find = |name: &str| {
        secs.iter()
            .find(|s| s.name == name)
            .expect("no such section")
    };
    let text_rva = find(".text").rva;
    let rdata_rva = find(".rdata").rva;
    let data_rva = find(".data").rva;
    let reloc_rva = find(".reloc").rva;

    // --- pass two: content ---------------------------------------------------
    let rdata = rdata_plan.write(spec, rdata_rva, text_rva);
    assert_eq!(
        rdata.len() as u32,
        rdata_plan.size,
        ".rdata content disagrees with its plan"
    );
    let reloc = reloc_block(data_rva, spec.plus);
    assert_eq!(
        reloc.len() as u32,
        RELOC_BLOCK_SIZE,
        ".reloc content disagrees with its plan"
    );

    let mut w = Writer::new(Endian::Little);
    // DOS header: the real 64-byte struct, with a stub that prints the usual
    // message. Only `e_magic` and `e_lfanew` matter to a parser.
    w.u16(IMAGE_DOS_SIGNATURE);
    w.u16(0x0090); // e_cblp
    w.u16(0x0003); // e_cp
    w.zeros(8);
    w.u16(0x0004); // e_ss ... arbitrary but fixed
    w.zeros(0x3c - w.len());
    w.u32(NT_HEADERS_OFFSET as u32); // e_lfanew
    w.bytes(DOS_STUB);
    w.pad_to(NT_HEADERS_OFFSET);

    w.u32(IMAGE_NT_SIGNATURE);
    // COFF file header
    w.u16(spec.machine);
    w.u16(section_count as u16);
    w.u32(0); // TimeDateStamp: zero, because a fixture with a clock in it is
              // not a fixture (§10 mechanism 2)
    w.u32(0); // PointerToSymbolTable
    w.u32(0); // NumberOfSymbols
    w.u16(spec.optional_header_size());
    let mut characteristics = IMAGE_FILE_EXECUTABLE_IMAGE;
    characteristics |= if spec.plus {
        IMAGE_FILE_LARGE_ADDRESS_AWARE
    } else {
        IMAGE_FILE_32BIT_MACHINE
    };
    if spec.kind == PeKind::Dll {
        characteristics |= IMAGE_FILE_DLL;
    }
    w.u16(characteristics);

    // Optional header
    let text_sec = find(".text");
    let data_sec = find(".data");
    w.u16(if spec.plus { 0x20b } else { 0x10b });
    w.u8(14); // MajorLinkerVersion
    w.u8(0); // MinorLinkerVersion
    w.u32(text_sec.raw_size);
    w.u32(find(".rdata").raw_size + data_sec.raw_size);
    w.u32(0x80); // SizeOfUninitializedData
                 // A DLL with no entry point is ordinary (`AddressOfEntryPoint = 0` means
                 // "no DllMain"), and it is the only way to reach the `entry_va = 0` rule.
    w.u32(if spec.kind == PeKind::Dll {
        0
    } else {
        text_rva + ENTRY_OFFSET
    }); // AddressOfEntryPoint
    w.u32(text_rva); // BaseOfCode
    if !spec.plus {
        w.u32(rdata_rva); // BaseOfData (PE32 only)
    }
    w.word(spec.plus, spec.image_base());
    w.u32(SECTION_ALIGNMENT);
    w.u32(FILE_ALIGNMENT);
    w.u16(6); // MajorOperatingSystemVersion
    w.u16(0);
    w.u16(0); // MajorImageVersion
    w.u16(0);
    w.u16(6); // MajorSubsystemVersion
    w.u16(0);
    w.u32(0); // Win32VersionValue
    w.u32(image_size);
    w.u32(headers_size);
    w.u32(0); // CheckSum
    w.u16(3); // Subsystem: console
    w.u16(0x0140); // DllCharacteristics: dynamic base, NX compatible
    w.word(spec.plus, 0x10_0000); // SizeOfStackReserve
    w.word(spec.plus, 0x1000); // SizeOfStackCommit
    w.word(spec.plus, 0x10_0000); // SizeOfHeapReserve
    w.word(spec.plus, 0x1000); // SizeOfHeapCommit
    w.u32(0); // LoaderFlags
    w.u32(16); // NumberOfRvaAndSizes

    let dirs: [(u32, u32); 16] = {
        let mut d = [(0u32, 0u32); 16];
        d[0] = (rdata_rva + rdata_plan.export_off, rdata_plan.export_size); // export
        d[1] = (rdata_rva + rdata_plan.import_off, rdata_plan.import_size); // import
        d[5] = (reloc_rva, RELOC_BLOCK_SIZE); // base relocations
        d[12] = (rdata_rva + rdata_plan.iat_off, rdata_plan.iat_size); // IAT
        d[13] = (rdata_rva + rdata_plan.delay_off, rdata_plan.delay_size); // delay-load
        d
    };
    for (addr, size) in dirs {
        w.u32(addr);
        w.u32(size);
    }

    // Section table
    for s in &secs {
        let mut name = [0u8; 8];
        let bytes = s.name.as_bytes();
        assert!(bytes.len() <= 8, "section name too long for a PE header");
        name[..bytes.len()].copy_from_slice(bytes);
        w.bytes(&name);
        w.u32(s.vsize);
        w.u32(s.rva);
        w.u32(s.raw_size);
        w.u32(s.file_off);
        w.u32(0); // PointerToRelocations
        w.u32(0); // PointerToLinenumbers
        w.u16(0); // NumberOfRelocations
        w.u16(0); // NumberOfLinenumbers
        w.u32(s.characteristics);
    }

    // Section content
    for s in &secs {
        w.pad_to(s.file_off as usize);
        match s.name {
            ".rdata" => w.bytes(&rdata),
            ".reloc" => w.bytes(&reloc),
            _ => w.bytes(&s.data),
        }
        w.pad_to((s.file_off + s.raw_size) as usize);
    }
    w.pad_to(file_size as usize);
    w.finish()
}

const ENTRY_OFFSET: u32 = 0x10;

/// Offset in `.text` of the IAT jump stub, and of its displacement field.
///
/// A PE import thunk is ordinary `.text` — `jmp [rip + iat_slot]` — and
/// §4.4.2's seed-4 scan finds it by that shape and then *verifies* the slot
/// against the import table. No PE fixture had one, so `ThunkKind::Iat`,
/// §3.6's `ImportStub` class and the `IatThunk` seed were all unreachable from
/// the committed corpus.
const THUNK_OFFSET: u32 = 0x30;
const THUNK_DISP_OFFSET: usize = (THUNK_OFFSET + 2) as usize;
/// Header (8) plus six `u16` entries: three real fixups, one
/// `IMAGE_REL_BASED_ABSOLUTE` with a **non-zero** offset, and two zero words.
/// The non-zero ABSOLUTE entry is deliberate: `object` filters the all-zero
/// padding words itself, so without it exeviz's own "drop type 0" rule would
/// never run on this fixture.
const RELOC_BLOCK_SIZE: u32 = 20;

const DOS_STUB: &[u8] = &[
    0x0e, 0x1f, 0xba, 0x0e, 0x00, 0xb4, 0x09, 0xcd, 0x21, 0xb8, 0x01, 0x4c, 0xcd, 0x21, b'T', b'h',
    b'i', b's', b' ', b'p', b'r', b'o', b'g', b'r', b'a', b'm', b' ', b'c', b'a', b'n', b'n', b'o',
    b't', b' ', b'b', b'e', b' ', b'r', b'u', b'n', b' ', b'i', b'n', b' ', b'D', b'O', b'S', b' ',
    b'm', b'o', b'd', b'e', b'.', 0x0d, 0x0d, 0x0a, b'$', 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
];

fn code_blob(spec: &PeSpec) -> Vec<u8> {
    let mut v = Vec::new();
    if spec.machine == IMAGE_FILE_MACHINE_AMD64 || spec.machine == IMAGE_FILE_MACHINE_I386 {
        // 0x00: a small helper — mov eax, 1; ret
        v.extend_from_slice(&[0xb8, 0x01, 0x00, 0x00, 0x00, 0xc3, 0xcc, 0xcc]);
        v.extend_from_slice(&[0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc]);
        // 0x10: entry — sub rsp,0x28; call [rip+iat]; xor ecx,ecx; call [rip+iat]; int3
        v.extend_from_slice(&[0x48, 0x83, 0xec, 0x28, 0xe8, 0xf3, 0xff, 0xff]);
        v.extend_from_slice(&[0xff, 0x31, 0xc9, 0x48, 0x83, 0xc4, 0x28, 0xc3]);
        v.extend_from_slice(&[0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc]);
        v.extend_from_slice(&[0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc]);
        // 0x20: an import thunk — `jmp [rip + iat]`, displacement patched
        // once layout knows where the IAT is.
        debug_assert_eq!(v.len(), THUNK_OFFSET as usize);
        v.extend_from_slice(&[0xff, 0x25, 0x00, 0x00, 0x00, 0x00]);
        v.extend_from_slice(&[0xcc, 0xcc]);
        v.extend_from_slice(&[0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc]);
    } else {
        for _ in 0..16 {
            v.extend_from_slice(&0xd503_201fu32.to_le_bytes());
        }
    }
    v
}

/// The `.rdata` layout: import descriptors, thunks, hint/name entries, DLL
/// names, and the export directory with its three parallel arrays.
struct RdataPlan {
    size: u32,
    import_off: u32,
    import_size: u32,
    iat_off: u32,
    iat_size: u32,
    ilt_off: u32,
    hintname_off: u32,
    dllname_off: u32,
    export_off: u32,
    export_size: u32,
    delay_off: u32,
    delay_size: u32,
    delay_int_off: u32,
    delay_iat_off: u32,
    delay_hintname_off: u32,
    delay_dllname_off: u32,
}

fn import_entry_count(dll: &ImportDll) -> u32 {
    dll.by_name.len() as u32 + dll.by_ordinal.len() as u32
}

/// Named exports, in the order the name pointer table requires (ASCII sorted).
const EXPORT_NAMES: &[&str] = &["exeviz_add", "exeviz_forwarded", "exeviz_mul"];
/// Which export is a forwarder, and where it forwards to.
const FORWARD_INDEX: usize = 1;
const FORWARD_TARGET: &str = "msvcrt.printf";

impl RdataPlan {
    fn new(spec: &PeSpec) -> Self {
        let ptr = if spec.plus { 8u32 } else { 4 };
        let import_off = 0;
        let import_size = (IMPORTS.len() as u32 + 1) * 20;
        let mut off = import_off + import_size;

        off = align_up(off, ptr);
        let ilt_off = off;
        let thunk_words: u32 = IMPORTS.iter().map(|d| import_entry_count(d) + 1).sum();
        off += thunk_words * ptr;

        let iat_off = off;
        let iat_size = thunk_words * ptr;
        off += iat_size;

        let hintname_off = off;
        for d in IMPORTS {
            for (name, _) in d.by_name {
                off += align_up(2 + name.len() as u32 + 1, 2);
            }
        }

        let dllname_off = off;
        for d in IMPORTS {
            off += d.dll.len() as u32 + 1;
        }

        off = align_up(off, 4);
        let export_off = off;
        let export_size = 40 // IMAGE_EXPORT_DIRECTORY
            + EXPORT_NAMES.len() as u32 * 4  // address table
            + EXPORT_NAMES.len() as u32 * 4  // name pointer table
            + EXPORT_NAMES.len() as u32 * 2  // ordinal table
            + EXPORT_NAMES.iter().map(|n| n.len() as u32 + 1).sum::<u32>()
            + FORWARD_TARGET.len() as u32 + 1
            + EXPORT_DLL_NAME.len() as u32 + 1;
        off += export_size;

        // Delay-load block: descriptor + null descriptor, name table, address
        // table, hint/name entries, DLL name.
        off = align_up(off, ptr);
        let delay_off = off;
        let delay_size = 2 * 32;
        off += delay_size;
        let delay_int_off = off;
        let delay_words = import_entry_count(&DELAY_IMPORT) + 1;
        off += delay_words * ptr;
        let delay_iat_off = off;
        off += delay_words * ptr;
        let delay_hintname_off = off;
        for (name, _) in DELAY_IMPORT.by_name {
            off += align_up(2 + name.len() as u32 + 1, 2);
        }
        let delay_dllname_off = off;
        off += DELAY_IMPORT.dll.len() as u32 + 1;

        RdataPlan {
            size: off,
            import_off,
            import_size,
            iat_off,
            iat_size,
            ilt_off,
            hintname_off,
            dllname_off,
            export_off,
            export_size,
            delay_off,
            delay_size,
            delay_int_off,
            delay_iat_off,
            delay_hintname_off,
            delay_dllname_off,
        }
    }

    fn write(&self, spec: &PeSpec, rdata_rva: u32, text_rva: u32) -> Vec<u8> {
        let ptr = if spec.plus { 8u32 } else { 4 };
        let wide = spec.plus;
        let mut w = Writer::new(Endian::Little);

        // Hint/name and DLL-name offsets are needed by the thunk arrays, so
        // walk them first and record where each entry will land.
        let mut hintname_rvas: Vec<Vec<u32>> = Vec::new();
        let mut cursor = self.hintname_off;
        for d in IMPORTS {
            let mut per_dll = Vec::new();
            for (name, _) in d.by_name {
                per_dll.push(rdata_rva + cursor);
                cursor += align_up(2 + name.len() as u32 + 1, 2);
            }
            hintname_rvas.push(per_dll);
        }
        let mut dllname_rvas = Vec::new();
        let mut cursor = self.dllname_off;
        for d in IMPORTS {
            dllname_rvas.push(rdata_rva + cursor);
            cursor += d.dll.len() as u32 + 1;
        }

        // Import descriptors.
        let mut ilt_cursor = self.ilt_off;
        let mut iat_cursor = self.iat_off;
        for (i, d) in IMPORTS.iter().enumerate() {
            w.u32(rdata_rva + ilt_cursor); // OriginalFirstThunk
            w.u32(0); // TimeDateStamp
            w.u32(0); // ForwarderChain
            w.u32(dllname_rvas[i]); // Name
            w.u32(rdata_rva + iat_cursor); // FirstThunk
            let words = import_entry_count(d) + 1;
            ilt_cursor += words * ptr;
            iat_cursor += words * ptr;
        }
        w.zeros(20); // null terminator descriptor

        // Import lookup table and import address table hold the same thunks.
        for table in 0..2 {
            w.pad_to(
                (if table == 0 {
                    self.ilt_off
                } else {
                    self.iat_off
                }) as usize,
            );
            for (i, d) in IMPORTS.iter().enumerate() {
                for (j, _) in d.by_name.iter().enumerate() {
                    w.word(wide, u64::from(hintname_rvas[i][j]));
                }
                for ord in d.by_ordinal {
                    // The high bit marks an ordinal import.
                    let flag = if wide { 1u64 << 63 } else { 1u64 << 31 };
                    w.word(wide, flag | u64::from(*ord));
                }
                w.word(wide, 0); // terminator
            }
        }

        // Hint/name table.
        w.pad_to(self.hintname_off as usize);
        for d in IMPORTS {
            for (name, hint) in d.by_name {
                let start = w.len();
                w.u16(*hint);
                w.bytes(name.as_bytes());
                w.u8(0);
                let written = (w.len() - start) as u32;
                w.zeros((align_up(written, 2) - written) as usize);
            }
        }

        // DLL name strings.
        w.pad_to(self.dllname_off as usize);
        for d in IMPORTS {
            w.bytes(d.dll.as_bytes());
            w.u8(0);
        }

        // Export directory.
        w.pad_to(self.export_off as usize);
        let n = EXPORT_NAMES.len() as u32;
        let addr_table_off = self.export_off + 40;
        let name_ptr_off = addr_table_off + n * 4;
        let ordinal_off = name_ptr_off + n * 4;
        let strings_off = ordinal_off + n * 2;
        let mut name_rvas = Vec::new();
        let mut cursor = strings_off;
        for name in EXPORT_NAMES {
            name_rvas.push(rdata_rva + cursor);
            cursor += name.len() as u32 + 1;
        }
        let forward_rva = rdata_rva + cursor;
        cursor += FORWARD_TARGET.len() as u32 + 1;
        let dll_name_rva = rdata_rva + cursor;

        w.u32(0); // Characteristics
        w.u32(0); // TimeDateStamp — never a clock (§10 mechanism 2)
        w.u16(0); // MajorVersion
        w.u16(0); // MinorVersion
        w.u32(dll_name_rva);
        w.u32(1); // Base ordinal
        w.u32(n); // NumberOfFunctions
        w.u32(n); // NumberOfNames
        w.u32(rdata_rva + addr_table_off);
        w.u32(rdata_rva + name_ptr_off);
        w.u32(rdata_rva + ordinal_off);
        for (i, _) in EXPORT_NAMES.iter().enumerate() {
            if i == FORWARD_INDEX {
                // A forwarder's "address" points inside the export directory.
                w.u32(forward_rva);
            } else {
                w.u32(text_rva + (i as u32) * 0x10);
            }
        }
        for rva in &name_rvas {
            w.u32(*rva);
        }
        for i in 0..n {
            w.u16(i as u16);
        }
        for name in EXPORT_NAMES {
            w.bytes(name.as_bytes());
            w.u8(0);
        }
        w.bytes(FORWARD_TARGET.as_bytes());
        w.u8(0);
        w.bytes(EXPORT_DLL_NAME.as_bytes());
        w.u8(0);

        // Delay-load descriptor, then the null descriptor that ends the list.
        w.pad_to(self.delay_off as usize);
        w.u32(1); // Attributes: RVA-based (every toolchain since VC7)
        w.u32(rdata_rva + self.delay_dllname_off);
        w.u32(0); // ModuleHandleRVA
        w.u32(rdata_rva + self.delay_iat_off);
        w.u32(rdata_rva + self.delay_int_off);
        w.u32(0); // BoundImportAddressTableRVA
        w.u32(0); // UnloadInformationTableRVA
        w.u32(0); // TimeDateStamp
        w.zeros(32);

        let mut delay_hintname_rvas = Vec::new();
        let mut cursor = self.delay_hintname_off;
        for (name, _) in DELAY_IMPORT.by_name {
            delay_hintname_rvas.push(rdata_rva + cursor);
            cursor += align_up(2 + name.len() as u32 + 1, 2);
        }
        for table in 0..2 {
            let at = if table == 0 {
                self.delay_int_off
            } else {
                self.delay_iat_off
            };
            w.pad_to(at as usize);
            for rva in &delay_hintname_rvas {
                w.word(wide, u64::from(*rva));
            }
            for ord in DELAY_IMPORT.by_ordinal {
                let flag = if wide { 1u64 << 63 } else { 1u64 << 31 };
                w.word(wide, flag | u64::from(*ord));
            }
            w.word(wide, 0);
        }
        w.pad_to(self.delay_hintname_off as usize);
        for (name, hint) in DELAY_IMPORT.by_name {
            let start = w.len();
            w.u16(*hint);
            w.bytes(name.as_bytes());
            w.u8(0);
            let written = (w.len() - start) as u32;
            w.zeros((align_up(written, 2) - written) as usize);
        }
        w.pad_to(self.delay_dllname_off as usize);
        w.bytes(DELAY_IMPORT.dll.as_bytes());
        w.u8(0);

        w.pad_to(self.size as usize);
        w.finish()
    }
}

const EXPORT_DLL_NAME: &str = "exeviz-fixture.dll";

/// One base-relocation block covering the first page of `.data`.
fn reloc_block(data_rva: u32, plus: bool) -> Vec<u8> {
    let mut w = Writer::new(Endian::Little);
    w.u32(data_rva & !0xfff);
    w.u32(RELOC_BLOCK_SIZE);
    let kind: u16 = if plus { 10 } else { 3 }; // DIR64 / HIGHLOW
    for i in 0..3u16 {
        w.u16((kind << 12) | ((data_rva & 0xfff) as u16 + i * 8));
    }
    w.u16(0x0040); // IMAGE_REL_BASED_ABSOLUTE at a non-zero offset: skipped
    w.u16(0); // all-zero padding word: `object` skips this one
    w.u16(0);
    w.finish()
}
