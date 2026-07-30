//! A UPX-shaped packed PE32+ (docs/DESIGN.md §11.1, §4.9).
//!
//! §11.1 asks for "a self-built UPX-style packed sample" and §4.9 defines the
//! heuristic that is supposed to notice it. Without a fixture that trips all
//! four signals, the heuristic is only unit-tested against hand-built
//! `ContainerParse` values — and the one thing a heuristic must not be is
//! untested against a whole file that a parser actually read.
//!
//! Nothing here is UPX's code, and nothing is copied from a packed binary:
//! this is a *shape*, synthesized like every other fixture (§11.1's
//! license-clean rule). What it reproduces is the shape's four tells, which
//! are exactly §4.9's signals:
//!
//! | §4.9 signal | how this fixture trips it |
//! |---|---|
//! | (a) ≥ 60% of mapped bytes in windows ≥ 7.0 bits | a 12 KiB xorshift payload, which is ~93% of the mapped bytes |
//! | (b) fewer than 5 imports | two: `LoadLibraryA` and `GetProcAddress`, which is what a real UPX stub needs |
//! | (c) any writable+executable section | `UPX0` and `UPX1`, both RWX |
//! | (d) known packer section names | `UPX0`, `UPX1`, `UPX2` |
//!
//! and the two structural tells a parser has to survive: `UPX0` is a section
//! with **no file bytes at all** (`SizeOfRawData = 0`) whose virtual size is
//! larger than the whole file — the destination the stub decompresses into —
//! and the entry point is in the middle of the high-entropy section, so
//! canonical discovery walks nonsense and comes back nearly empty, which is
//! what §5.6's ByteOnly fallback is for.

use crate::writer::{Endian, Writer};

const IMAGE_DOS_SIGNATURE: u16 = 0x5a4d;
const IMAGE_NT_SIGNATURE: u32 = 0x0000_4550;
const NT_HEADERS_OFFSET: usize = 0x80;
const IMAGE_FILE_MACHINE_AMD64: u16 = 0x8664;

const IMAGE_FILE_EXECUTABLE_IMAGE: u16 = 0x0002;
const IMAGE_FILE_LARGE_ADDRESS_AWARE: u16 = 0x0020;

const IMAGE_SCN_CNT_CODE: u32 = 0x0000_0020;
const IMAGE_SCN_CNT_INITIALIZED_DATA: u32 = 0x0000_0040;
const IMAGE_SCN_CNT_UNINITIALIZED_DATA: u32 = 0x0000_0080;
const IMAGE_SCN_MEM_EXECUTE: u32 = 0x2000_0000;
const IMAGE_SCN_MEM_READ: u32 = 0x4000_0000;
const IMAGE_SCN_MEM_WRITE: u32 = 0x8000_0000;

const FILE_ALIGNMENT: u32 = 0x200;
const SECTION_ALIGNMENT: u32 = 0x1000;
const IMAGE_BASE: u64 = 0x1_4000_0000;

/// Compressed-payload bytes in `UPX1`.
const PAYLOAD_BYTES: usize = 12 * 1024;

/// The image base's own destination section, in bytes: bigger than the file,
/// because that is what "unpacks into" means.
const UPX0_VSIZE: u32 = 0x8000;

fn align_up(value: u32, align: u32) -> u32 {
    value.div_ceil(align) * align
}

/// The unpacking stub: plausible, decodable x86-64 that ends in a jump into
/// the (nonexistent) unpacked image.
///
/// A real stub is a decompressor; this is 32 bytes with the same silhouette —
/// set up registers, loop over the payload, jump to the entry it produced —
/// so that discovery has something to decode at the entry point and comes back
/// with one tiny function rather than with nothing at all.
fn stub() -> Vec<u8> {
    vec![
        0x53, // push rbx
        0x56, // push rsi
        0x57, // push rdi
        0x48, 0x8d, 0x35, 0x00, 0x10, 0x00, 0x00, // lea rsi, [rip + 0x1000]
        0x48, 0x8d, 0x3d, 0x00, 0x00, 0xff, 0xff, // lea rdi, [rip - 0x10000]
        0xb9, 0x00, 0x30, 0x00, 0x00, // mov ecx, 0x3000
        0xf3, 0xa4, // rep movsb
        0x5f, // pop rdi
        0x5e, // pop rsi
        0x5b, // pop rbx
        0xff, 0xe7, // jmp rdi
        0xcc, 0xcc, 0xcc, 0xcc, // int3 padding
    ]
}

/// Deterministic high-entropy bytes: xorshift64*, fixed seed, no ambient
/// entropy of any kind (§10 mechanism 2).
fn payload(len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len + 8);
    let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
    while out.len() < len {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        out.extend_from_slice(&state.wrapping_mul(0x2545_f491_4f6c_dd1d).to_le_bytes());
    }
    out.truncate(len);
    out
}

/// Build the packed PE32+.
pub fn pe64_upx() -> Vec<u8> {
    let stub = stub();
    let mut upx1 = stub.clone();
    upx1.extend_from_slice(&payload(PAYLOAD_BYTES));

    // `UPX2` holds what the loader must be able to read before the stub runs:
    // one import descriptor, its thunk arrays, and the two names.
    let imports = ImportBlob::new();

    let section_count = 3u32;
    let headers_size = align_up(
        (NT_HEADERS_OFFSET + 4 + 20 + 240 + 40 * section_count as usize) as u32,
        FILE_ALIGNMENT,
    );

    // Layout: UPX0 has no file bytes, so its RVA advances and its file offset
    // does not — the shape that catches a parser assuming the two move
    // together.
    let upx0_rva = align_up(headers_size, SECTION_ALIGNMENT);
    let upx1_rva = align_up(upx0_rva + UPX0_VSIZE, SECTION_ALIGNMENT);
    let upx2_rva = align_up(upx1_rva + upx1.len() as u32, SECTION_ALIGNMENT);
    let upx1_off = headers_size;
    let upx1_raw = align_up(upx1.len() as u32, FILE_ALIGNMENT);
    let upx2_off = upx1_off + upx1_raw;
    let upx2 = imports.bytes(upx2_rva);
    let upx2_raw = align_up(upx2.len() as u32, FILE_ALIGNMENT);
    let image_size = align_up(upx2_rva + upx2.len() as u32, SECTION_ALIGNMENT);
    let file_size = upx2_off + upx2_raw;
    // The entry point is inside the packed section, at the stub.
    let entry_rva = upx1_rva;

    let mut w = Writer::new(Endian::Little);
    w.u16(IMAGE_DOS_SIGNATURE);
    w.u16(0x0090);
    w.u16(0x0003);
    w.zeros(8);
    w.u16(0x0004);
    w.zeros(0x3c - w.len());
    w.u32(NT_HEADERS_OFFSET as u32);
    w.bytes(b"This program cannot be run in DOS mode.\r\r\n$");
    w.pad_to(NT_HEADERS_OFFSET);

    w.u32(IMAGE_NT_SIGNATURE);
    w.u16(IMAGE_FILE_MACHINE_AMD64);
    w.u16(section_count as u16);
    w.u32(0); // TimeDateStamp: a fixture with a clock in it is not a fixture
    w.u32(0);
    w.u32(0);
    w.u16(240); // SizeOfOptionalHeader
    w.u16(IMAGE_FILE_EXECUTABLE_IMAGE | IMAGE_FILE_LARGE_ADDRESS_AWARE);

    w.u16(0x20b); // PE32+
    w.u8(14);
    w.u8(0);
    w.u32(upx1_raw); // SizeOfCode
    w.u32(upx2_raw);
    w.u32(UPX0_VSIZE);
    w.u32(entry_rva);
    w.u32(upx1_rva); // BaseOfCode
    w.u64(IMAGE_BASE);
    w.u32(SECTION_ALIGNMENT);
    w.u32(FILE_ALIGNMENT);
    w.u16(6);
    w.u16(0);
    w.u16(0);
    w.u16(0);
    w.u16(6);
    w.u16(0);
    w.u32(0);
    w.u32(image_size);
    w.u32(headers_size);
    w.u32(0); // CheckSum
    w.u16(3); // console
    w.u16(0x0100); // NX compatible, but no dynamic base: packers rarely relocate
    w.u64(0x10_0000);
    w.u64(0x1000);
    w.u64(0x10_0000);
    w.u64(0x1000);
    w.u32(0);
    w.u32(16);
    let mut dirs = [(0u32, 0u32); 16];
    dirs[1] = (upx2_rva + imports.descriptor_off, imports.descriptor_size);
    dirs[12] = (upx2_rva + imports.iat_off, imports.iat_size);
    for (rva, size) in dirs {
        w.u32(rva);
        w.u32(size);
    }

    // Section table. `UPX0` is the destination: no raw data, RWX, and larger
    // than the file it lives in.
    write_section(
        &mut w,
        "UPX0",
        UPX0_VSIZE,
        upx0_rva,
        0,
        0,
        IMAGE_SCN_CNT_UNINITIALIZED_DATA
            | IMAGE_SCN_MEM_READ
            | IMAGE_SCN_MEM_WRITE
            | IMAGE_SCN_MEM_EXECUTE,
    );
    write_section(
        &mut w,
        "UPX1",
        upx1.len() as u32,
        upx1_rva,
        upx1_raw,
        upx1_off,
        IMAGE_SCN_CNT_CODE
            | IMAGE_SCN_CNT_INITIALIZED_DATA
            | IMAGE_SCN_MEM_READ
            | IMAGE_SCN_MEM_WRITE
            | IMAGE_SCN_MEM_EXECUTE,
    );
    write_section(
        &mut w,
        "UPX2",
        upx2.len() as u32,
        upx2_rva,
        upx2_raw,
        upx2_off,
        IMAGE_SCN_CNT_INITIALIZED_DATA | IMAGE_SCN_MEM_READ | IMAGE_SCN_MEM_WRITE,
    );

    w.pad_to(upx1_off as usize);
    w.bytes(&upx1);
    w.pad_to(upx2_off as usize);
    w.bytes(&upx2);
    w.pad_to(file_size as usize);
    w.finish()
}

#[allow(clippy::too_many_arguments)] // an IMAGE_SECTION_HEADER has eight fields
fn write_section(
    w: &mut Writer,
    name: &str,
    vsize: u32,
    rva: u32,
    raw_size: u32,
    raw_off: u32,
    characteristics: u32,
) {
    let mut bytes = [0u8; 8];
    let source = name.as_bytes();
    bytes[..source.len()].copy_from_slice(source);
    w.bytes(&bytes);
    w.u32(vsize);
    w.u32(rva);
    w.u32(raw_size);
    w.u32(raw_off);
    w.u32(0); // PointerToRelocations
    w.u32(0); // PointerToLinenumbers
    w.u16(0);
    w.u16(0);
    w.u32(characteristics);
}

/// The two-symbol import table a UPX stub carries, laid out inside `UPX2`.
struct ImportBlob {
    descriptor_off: u32,
    descriptor_size: u32,
    iat_off: u32,
    iat_size: u32,
    ilt_off: u32,
    hintname_off: u32,
    dllname_off: u32,
    size: u32,
}

/// `LoadLibraryA` and `GetProcAddress`: two imports, which is how a packed
/// binary resolves everything else at run time — and §4.9 signal (b).
const NAMES: [&str; 2] = ["LoadLibraryA", "GetProcAddress"];
const DLL: &str = "KERNEL32.DLL";

impl ImportBlob {
    fn new() -> Self {
        // Two descriptors (one real, one null terminator), then the two thunk
        // arrays, then the hint/name entries and the DLL name.
        let descriptor_size = 2 * 20;
        let thunk_size = ((NAMES.len() + 1) * 8) as u32;
        let descriptor_off = 0;
        let iat_off = descriptor_off + descriptor_size;
        let ilt_off = iat_off + thunk_size;
        let hintname_off = ilt_off + thunk_size;
        let hintname_size: u32 = NAMES
            .iter()
            .map(|name| align_up((2 + name.len() + 1) as u32, 2))
            .sum();
        let dllname_off = hintname_off + hintname_size;
        let size = dllname_off + DLL.len() as u32 + 1;
        ImportBlob {
            descriptor_off,
            descriptor_size,
            iat_off,
            iat_size: thunk_size,
            ilt_off,
            hintname_off,
            dllname_off,
            size,
        }
    }

    fn bytes(&self, base_rva: u32) -> Vec<u8> {
        let mut w = Writer::new(Endian::Little);
        w.u32(base_rva + self.ilt_off); // OriginalFirstThunk
        w.u32(0); // TimeDateStamp
        w.u32(0); // ForwarderChain
        w.u32(base_rva + self.dllname_off);
        w.u32(base_rva + self.iat_off); // FirstThunk
        w.zeros(20); // the null descriptor

        // Both thunk arrays name the same hint/name entries.
        let mut hint = self.hintname_off;
        let mut entries = Vec::new();
        for name in NAMES {
            entries.push(base_rva + hint);
            hint += align_up((2 + name.len() + 1) as u32, 2);
        }
        for _ in 0..2 {
            for entry in &entries {
                w.u64(u64::from(*entry));
            }
            w.u64(0);
        }
        for name in NAMES {
            let start = w.len();
            w.u16(0); // hint
            w.bytes(name.as_bytes());
            w.u8(0);
            while (w.len() - start) % 2 != 0 {
                w.u8(0);
            }
        }
        w.bytes(DLL.as_bytes());
        w.u8(0);
        let out = w.finish();
        assert_eq!(out.len() as u32, self.size, "import blob size disagrees");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_packed_image_is_deterministic_and_shaped_like_a_packer() {
        let image = pe64_upx();
        assert_eq!(image, pe64_upx());
        assert_eq!(&image[..2], b"MZ");
        // Three sections, all three named by §4.9's list.
        let names: Vec<&[u8]> = image
            .windows(4)
            .filter(|window| window.starts_with(b"UPX"))
            .map(|window| &window[..4])
            .collect();
        assert!(names.len() >= 3, "expected UPX0/UPX1/UPX2 in the table");
        // The payload really is high-entropy: 256 distinct bytes in the first
        // kilobyte of it is the cheap version of the entropy test the
        // heuristic performs properly.
        let payload = payload(1_024);
        let mut seen = [false; 256];
        for byte in &payload {
            seen[usize::from(*byte)] = true;
        }
        assert!(
            seen.iter().filter(|value| **value).count() > 200,
            "the payload is not high-entropy"
        );
    }
}
