//! Malformed fixtures.
//!
//! Every entry here is a well-formed image with a specific lie patched into
//! it, or a deliberately truncated one. They exist so the §4.1 clamp/warn
//! policy is exercised by the test suite from the day the parser lands
//! (§11.1), and so a regression that turns a clamp into a panic is caught by
//! `cargo test` rather than by a user.
//!
//! Patches are expressed against the *structure* (find `.rodata`, widen its
//! `sh_size`) rather than against hard-coded file offsets, so the corpus
//! survives changes to the builders.

use crate::elf::{self, ElfKind, ElfSpec, EM_386, EM_X86_64};
use crate::pe::{self, PeKind, PeSpec, IMAGE_FILE_MACHINE_AMD64};
use crate::writer::{Endian, Writer};

/// Minimal read/write view over a little-endian ELF64 image.
///
/// Deliberately hand-rolled: a malformed-fixture generator that reused the
/// parser under test could only ever produce files that parser already likes.
struct Elf64Patch {
    data: Vec<u8>,
}

impl Elf64Patch {
    fn new(data: Vec<u8>) -> Self {
        assert_eq!(&data[..4], b"\x7fELF");
        assert_eq!(data[4], 2, "ELFCLASS64 expected");
        assert_eq!(data[5], 1, "ELFDATA2LSB expected");
        Elf64Patch { data }
    }

    fn u16_at(&self, off: usize) -> u16 {
        u16::from_le_bytes([self.data[off], self.data[off + 1]])
    }

    fn u32_at(&self, off: usize) -> u32 {
        let mut b = [0u8; 4];
        b.copy_from_slice(&self.data[off..off + 4]);
        u32::from_le_bytes(b)
    }

    fn u64_at(&self, off: usize) -> u64 {
        let mut b = [0u8; 8];
        b.copy_from_slice(&self.data[off..off + 8]);
        u64::from_le_bytes(b)
    }

    fn set_u16(&mut self, off: usize, v: u16) {
        self.data[off..off + 2].copy_from_slice(&v.to_le_bytes());
    }

    fn set_u64(&mut self, off: usize, v: u64) {
        self.data[off..off + 8].copy_from_slice(&v.to_le_bytes());
    }

    fn phoff(&self) -> usize {
        self.u64_at(0x20) as usize
    }

    fn phentsize(&self) -> usize {
        usize::from(self.u16_at(0x36))
    }

    fn phnum(&self) -> usize {
        usize::from(self.u16_at(0x38))
    }

    fn shoff(&self) -> usize {
        self.u64_at(0x28) as usize
    }

    fn shentsize(&self) -> usize {
        usize::from(self.u16_at(0x3a))
    }

    fn shnum(&self) -> usize {
        usize::from(self.u16_at(0x3c))
    }

    fn shstrndx(&self) -> usize {
        usize::from(self.u16_at(0x3e))
    }

    fn shdr(&self, i: usize) -> usize {
        self.shoff() + i * self.shentsize()
    }

    fn section_name(&self, i: usize) -> String {
        let strtab = self.u64_at(self.shdr(self.shstrndx()) + 0x18) as usize;
        let name_off = strtab + self.u32_at(self.shdr(i)) as usize;
        let end = self.data[name_off..]
            .iter()
            .position(|b| *b == 0)
            .map_or(self.data.len(), |p| name_off + p);
        String::from_utf8_lossy(&self.data[name_off..end]).into_owned()
    }

    fn find(&self, name: &str) -> usize {
        (0..self.shnum())
            .find(|i| self.section_name(*i) == name)
            .unwrap_or_else(|| panic!("no section named {name}"))
    }

    /// Set `sh_offset` of section `name`.
    fn set_sh_offset(&mut self, name: &str, v: u64) {
        let at = self.shdr(self.find(name)) + 0x18;
        self.set_u64(at, v);
    }

    /// Read `sh_offset` of section `name`.
    fn sh_offset(&self, name: &str) -> u64 {
        self.u64_at(self.shdr(self.find(name)) + 0x18)
    }

    /// Set `sh_size` of section `name`.
    fn set_sh_size(&mut self, name: &str, v: u64) {
        let at = self.shdr(self.find(name)) + 0x20;
        self.set_u64(at, v);
    }

    /// Set `sh_link` of section `name`.
    fn set_sh_link(&mut self, name: &str, v: u32) {
        let at = self.shdr(self.find(name)) + 0x28;
        self.data[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }

    /// Rewrite one field of the `i`th program header.
    fn set_phdr_u64(&mut self, i: usize, field_off: usize, v: u64) {
        let at = self.phoff() + i * self.phentsize() + field_off;
        self.set_u64(at, v);
    }

    fn p_type(&self, i: usize) -> u32 {
        self.u32_at(self.phoff() + i * self.phentsize())
    }

    fn truncate(mut self, len: usize) -> Vec<u8> {
        self.data.truncate(len);
        self.data
    }

    fn finish(self) -> Vec<u8> {
        self.data
    }
}

fn elf64_dyn() -> Vec<u8> {
    elf::build(&ElfSpec {
        class64: true,
        endian: Endian::Little,
        machine: EM_X86_64,
        kind: ElfKind::DynExec,
    })
}

fn pe64_exe() -> Vec<u8> {
    pe::build(&PeSpec {
        plus: true,
        machine: IMAGE_FILE_MACHINE_AMD64,
        kind: PeKind::Exe,
    })
}

/// Section header table runs past EOF: the file stops in the middle of an entry.
pub fn elf64_truncated_shdr() -> Vec<u8> {
    let e = Elf64Patch::new(elf64_dyn());
    let cut = e.shoff() + 3 * e.shentsize() + 7;
    e.truncate(cut)
}

/// A section starting past EOF and another whose range crosses it.
pub fn elf64_section_past_eof() -> Vec<u8> {
    let mut e = Elf64Patch::new(elf64_dyn());
    let len = e.data.len() as u64;
    e.set_sh_offset(".text", len + 0x1000);
    e.set_sh_size(".rodata", 0x9000);
    // …and a segment that claims more file bytes than exist.
    for i in 0..e.phnum() {
        if e.p_type(i) == 1 {
            e.set_phdr_u64(i, 0x20, len * 4); // p_filesz
            break;
        }
    }
    e.finish()
}

/// Two sections claiming the same file bytes.
pub fn elf64_overlapping_sections() -> Vec<u8> {
    let mut e = Elf64Patch::new(elf64_dyn());
    let text = e.sh_offset(".text");
    e.set_sh_offset(".rodata", text + 4);
    e.finish()
}

/// Absurd virtual sizes: the 1 GiB `vsize` clamp and the file-range clamp.
pub fn elf64_huge_sizes() -> Vec<u8> {
    let mut e = Elf64Patch::new(elf64_dyn());
    e.set_sh_size(".bss", u64::MAX - 0xffff); // SHT_NOBITS: vsize only
    e.set_sh_size(".data", u64::MAX); // file range *and* vsize
    for i in 0..e.phnum() {
        if e.p_type(i) == 1 {
            e.set_phdr_u64(i, 0x28, u64::MAX); // p_memsz
        }
    }
    e.finish()
}

/// Zero-length sections and a zero-length load segment.
pub fn elf64_zero_vsize() -> Vec<u8> {
    let mut e = Elf64Patch::new(elf64_dyn());
    for name in [".text", ".rodata", ".data", ".bss"] {
        e.set_sh_size(name, 0);
    }
    for i in 0..e.phnum() {
        if e.p_type(i) == 1 {
            e.set_phdr_u64(i, 0x20, 0); // p_filesz
            e.set_phdr_u64(i, 0x28, 0); // p_memsz
        }
    }
    e.finish()
}

/// Dynamic symbol table pointing at a string table that does not exist, and a
/// truncated `.dynstr`: the import table is unreadable but the file is not.
pub fn elf64_truncated_imports() -> Vec<u8> {
    let mut e = Elf64Patch::new(elf64_dyn());
    e.set_sh_link(".dynsym", 0xffff);
    e.set_sh_size(".dynstr", 3);
    e.finish()
}

/// More section headers than the §4.1 cap of 4,096.
///
/// Built from scratch rather than patched: the point is a genuinely huge but
/// otherwise valid section table, which no realistic image has.
pub fn elf32_absurd_shnum() -> Vec<u8> {
    const SHNUM: usize = 4_200;
    const EHSIZE: usize = 52;
    const SHENTSIZE: usize = 40;

    let mut w = Writer::new(Endian::Little);
    // A tiny body (one 16-byte "code" blob every section header points at),
    // then the oversized section table.
    let body_off = EHSIZE;
    let body: &[u8] = &[
        0xf3, 0x0f, 0x1e, 0xfb, 0x31, 0xc0, 0xc3, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc,
        0xcc,
    ];
    let shoff = body_off + body.len();
    let shstrtab_off = shoff + SHNUM * SHENTSIZE;
    let shstrtab: &[u8] = b"\0.filler\0";

    w.bytes(&[0x7f, b'E', b'L', b'F', 1, 1, 1, 0, 0]);
    w.zeros(7);
    w.u16(2); // ET_EXEC
    w.u16(EM_386);
    w.u32(1);
    w.u32(0x0804_8000);
    w.u32(0); // e_phoff: no program headers
    w.u32(shoff as u32);
    w.u32(0);
    w.u16(EHSIZE as u16);
    w.u16(32);
    w.u16(0);
    w.u16(SHENTSIZE as u16);
    w.u16(SHNUM as u16);
    w.u16(SHNUM as u16 - 1); // e_shstrndx: the last entry
    w.pad_to(body_off);
    w.bytes(body);
    w.pad_to(shoff);
    for i in 0..SHNUM {
        let last = i + 1 == SHNUM;
        w.u32(if i == 0 { 0 } else { 1 }); // sh_name: "" or ".filler"
        w.u32(if i == 0 {
            0
        } else if last {
            3
        } else {
            1
        }); // SHT_NULL / PROGBITS / STRTAB
        w.u32(0); // sh_flags
        w.u32(0); // sh_addr
        w.u32(if last {
            shstrtab_off as u32
        } else {
            body_off as u32
        });
        w.u32(if last { shstrtab.len() as u32 } else { 16 });
        w.u32(0); // sh_link
        w.u32(0); // sh_info
        w.u32(1); // sh_addralign
        w.u32(0); // sh_entsize
    }
    w.pad_to(shstrtab_off);
    w.bytes(shstrtab);
    w.finish()
}

/// `e_shstrndx` points at a section that does not exist, so every section
/// name is unreadable while every other field is fine.
pub fn elf64_bad_shstrndx() -> Vec<u8> {
    let mut e = Elf64Patch::new(elf64_dyn());
    e.set_u16(0x3e, 0xfeed); // e_shstrndx: out of range
    e.finish()
}

/// The first 24 bytes of a valid ELF: identified as ELF, unusable as one.
pub fn elf64_header_truncated() -> Vec<u8> {
    let mut v = elf64_dyn();
    v.truncate(24);
    v
}

/// Not a container at all: deterministic pseudo-random bytes with a little
/// ASCII in them. Also the seed of the raw-salvage fixture (§4.10, PR 17).
pub fn not_a_container() -> Vec<u8> {
    let mut v = Vec::with_capacity(4096);
    // xorshift64*, fixed seed: reproducible without any ambient entropy (§10).
    let mut state: u64 = 0x2545_F491_4F6C_DD1D;
    while v.len() < 4096 {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        let x = state.wrapping_mul(0x2545_F491_4F6C_DD1D);
        v.extend_from_slice(&x.to_le_bytes());
    }
    v.truncate(4096);
    let msg: &[u8] = b"exeviz not-a-container sample";
    v[0x100..0x100 + msg.len()].copy_from_slice(msg);
    v
}

// --- PE ---------------------------------------------------------------------

/// Minimal read/write view over a PE image's section table and data directories.
struct PePatch {
    data: Vec<u8>,
}

impl PePatch {
    fn new(data: Vec<u8>) -> Self {
        assert_eq!(&data[..2], b"MZ");
        PePatch { data }
    }

    fn u16_at(&self, off: usize) -> u16 {
        u16::from_le_bytes([self.data[off], self.data[off + 1]])
    }

    fn u32_at(&self, off: usize) -> u32 {
        let mut b = [0u8; 4];
        b.copy_from_slice(&self.data[off..off + 4]);
        u32::from_le_bytes(b)
    }

    fn set_u32(&mut self, off: usize, v: u32) {
        self.data[off..off + 4].copy_from_slice(&v.to_le_bytes());
    }

    fn nt(&self) -> usize {
        self.u32_at(0x3c) as usize
    }

    fn section_count(&self) -> usize {
        usize::from(self.u16_at(self.nt() + 6))
    }

    fn optional_size(&self) -> usize {
        usize::from(self.u16_at(self.nt() + 20))
    }

    fn section_table(&self) -> usize {
        self.nt() + 24 + self.optional_size()
    }

    fn section(&self, name: &str) -> usize {
        let table = self.section_table();
        (0..self.section_count())
            .map(|i| table + i * 40)
            .find(|off| {
                let raw = &self.data[*off..*off + 8];
                let end = raw.iter().position(|b| *b == 0).unwrap_or(8);
                &raw[..end] == name.as_bytes()
            })
            .unwrap_or_else(|| panic!("no section named {name}"))
    }

    /// Data directory `i`: (RVA, size) at a fixed offset in the optional header.
    fn set_data_dir(&mut self, i: usize, rva: u32, size: u32) {
        let plus = self.u16_at(self.nt() + 24) == 0x20b;
        let dirs = self.nt() + 24 + if plus { 112 } else { 96 };
        self.set_u32(dirs + i * 8, rva);
        self.set_u32(dirs + i * 8 + 4, size);
    }

    fn truncate(mut self, len: usize) -> Vec<u8> {
        self.data.truncate(len);
        self.data
    }

    fn finish(self) -> Vec<u8> {
        self.data
    }
}

/// `PointerToRawData` past EOF on one section, an EOF-crossing range on another.
pub fn pe64_section_past_eof() -> Vec<u8> {
    let mut p = PePatch::new(pe64_exe());
    let len = p.data.len() as u32;
    let rdata = p.section(".rdata");
    p.set_u32(rdata + 20, len + 0x1000); // PointerToRawData
    let data = p.section(".data");
    p.set_u32(data + 16, len); // SizeOfRawData crosses EOF
    p.finish()
}

/// Absurd `VirtualSize`: the 1 GiB clamp on the PE side.
pub fn pe64_huge_sizes() -> Vec<u8> {
    let mut p = PePatch::new(pe64_exe());
    let data = p.section(".data");
    p.set_u32(data + 8, 0xffff_fff0); // VirtualSize
    let text = p.section(".text");
    p.set_u32(text + 8, 0xffff_ffff);
    p.set_u32(text + 12, 0xffff_f000); // VirtualAddress: RVA + size wraps u32
    p.finish()
}

/// Two sections claiming the same file bytes.
pub fn pe64_overlapping_sections() -> Vec<u8> {
    let mut p = PePatch::new(pe64_exe());
    let text = p.section(".text");
    let text_ptr = p.u32_at(text + 20);
    let data = p.section(".data");
    p.set_u32(data + 20, text_ptr);
    p.finish()
}

/// Every table directory pointing outside every section.
pub fn pe64_bad_datadirs() -> Vec<u8> {
    let mut p = PePatch::new(pe64_exe());
    p.set_data_dir(0, 0x7fff_0000, 0x1000); // export
    p.set_data_dir(1, 0x7fff_2000, 0x1000); // import
    p.set_data_dir(5, 0x7fff_4000, 0x1000); // base relocations
    p.set_data_dir(13, 0x7fff_6000, 0x1000); // delay-load imports
    p.finish()
}

/// The file ends in the middle of the section table.
pub fn pe64_truncated() -> Vec<u8> {
    let p = PePatch::new(pe64_exe());
    let cut = p.section_table() + 2 * 40 + 13;
    p.truncate(cut)
}
