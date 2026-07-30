//! `exeviz-fixtures` — the deterministic synthesizer behind `fixtures/`.
//!
//! docs/DESIGN.md §11.1 asks for a committed, reproducible, license-clean
//! corpus. This crate synthesizes every fixture byte-for-byte from Rust code
//! with no dependencies: no assembler, no linker, no mingw, no network, and
//! **no copies of system binaries** — nothing in `fixtures/` carries anyone
//! else's license, and regenerating on any host with any toolchain produces
//! identical bytes.
//!
//! # Regenerating
//!
//! ```text
//! cargo run -p exeviz-fixtures --bin exeviz-gen-fixtures
//! ```
//!
//! writes the whole corpus into `fixtures/` relative to this crate. Pass an
//! output directory to write elsewhere. `cargo test -p exeviz-fixtures` fails
//! if the committed files differ from a fresh generation, so a forgotten
//! regeneration cannot slip through review.
//!
//! # What is here
//!
//! * **Well-formed** — ELF32/ELF64, little- and big-endian, executable,
//!   shared object and static-stripped shapes across four machines, plus PE32
//!   and PE32+ with imports (by name and by ordinal), exports (including a
//!   forwarder), base relocations and a debug section.
//! * **Malformed** (§4.1 degrade paths) — truncated tables, file ranges that
//!   cross EOF, overlapping sections, absurd and zero virtual sizes, a section
//!   count over the 4,096 cap, unreadable import tables, data directories
//!   pointing at nothing, and inputs that are not containers at all.
//!
//! Nothing here is executable, and exeviz never executes its input (§1.5): the
//! code sections hold plausible instruction bytes, not working programs.
//!
//! [`stress`] builds a fourth kind of input that is deliberately **not**
//! committed: multi-megabyte resource-exhaustion shapes that the cap tests
//! generate in memory and throw away (§9.6, §12.1).

pub mod code;
pub mod elf;
pub mod malformed;
pub mod packed;
pub mod pe;
pub mod sparse;
pub mod stress;
pub mod writer;

use elf::{ElfKind, ElfSpec};
use pe::{PeKind, PeSpec};
use writer::Endian;

/// One generated file: repository-relative path under `fixtures/`, and bytes.
#[derive(Debug, Clone)]
pub struct Fixture {
    /// Path relative to the `fixtures/` directory, always with `/` separators.
    pub path: &'static str,
    /// The file's exact bytes.
    pub bytes: Vec<u8>,
}

/// Build the entire corpus, in a fixed order.
pub fn corpus() -> Vec<Fixture> {
    let mut out = Vec::new();
    let mut add = |path: &'static str, bytes: Vec<u8>| out.push(Fixture { path, bytes });

    // --- well-formed --------------------------------------------------------
    add(
        "elf/elf64-x86_64-dyn.elf",
        elf::build(&ElfSpec {
            class64: true,
            endian: Endian::Little,
            machine: elf::EM_X86_64,
            kind: ElfKind::DynExec,
        }),
    );
    add(
        "elf/elf64-x86_64-so.elf",
        elf::build(&ElfSpec {
            class64: true,
            endian: Endian::Little,
            machine: elf::EM_X86_64,
            kind: ElfKind::SharedObject,
        }),
    );
    // A shared object with no entry point — `e_entry = 0`, the ordinary shape
    // for one. Byte-for-byte `elf64-x86_64-so.elf` apart from that field, which
    // is what makes it a *controlled* addition: it isolates the one condition
    // §7.3.7's entry-marker gate turns on, and nothing else (PR 10 review,
    // Issue 2). Its four `sh_addr == 0` file-backed sections are what let VA 0
    // translate to a real file offset through §4.8's map, which is the half
    // `pe32-i386.dll` (also `entry_va = 0`) cannot supply.
    add(
        "elf/elf64-x86_64-so-noentry.elf",
        elf::build(&ElfSpec {
            class64: true,
            endian: Endian::Little,
            machine: elf::EM_X86_64,
            kind: ElfKind::SharedObjectNoEntry,
        }),
    );
    add(
        "elf/elf64-x86_64-static-stripped.elf",
        elf::build(&ElfSpec {
            class64: true,
            endian: Endian::Little,
            machine: elf::EM_X86_64,
            kind: ElfKind::StaticStripped,
        }),
    );
    // An unstripped PIE with debug info: `ET_DYN` at base 0, code near
    // `0x1000`, and 16 KiB of non-allocated `.debug_info` plus its symbol
    // tables — the shape of a locally built binary, and the one that makes a
    // consumer treating `sh_addr == 0` as an address shadow the whole image
    // (docs/DESIGN.md §4.8).
    add(
        "elf/elf64-x86_64-pie-unstripped.elf",
        elf::build(&ElfSpec {
            class64: true,
            endian: Endian::Little,
            machine: elf::EM_X86_64,
            kind: ElfKind::PieUnstripped,
        }),
    );
    // The code-bearing trio (§11.1): a `.text` that is real x86-64, plus the
    // relinked and rebased variants §11.6's invariance properties need. PR 6's
    // review measured the rest of the corpus at 0 CFG edges and 0 branches;
    // these are what let a code-tier golden move at all.
    add(
        "elf/elf64-x86_64-codegen.elf",
        elf::build(&ElfSpec {
            class64: true,
            endian: Endian::Little,
            machine: elf::EM_X86_64,
            kind: ElfKind::CodeRich,
        }),
    );
    add(
        "elf/elf64-x86_64-codegen-relinked.elf",
        elf::build(&ElfSpec {
            class64: true,
            endian: Endian::Little,
            machine: elf::EM_X86_64,
            kind: ElfKind::CodeRichRelinked,
        }),
    );
    add(
        "elf/elf64-x86_64-codegen-rebased.elf",
        elf::build(&ElfSpec {
            class64: true,
            endian: Endian::Little,
            machine: elf::EM_X86_64,
            kind: ElfKind::CodeRichRebased,
        }),
    );
    // §11.1's sparse fixture: the regime §7.2.3 is about — 250 small
    // functions and 60 imports, one to two orders of magnitude denser than
    // anything else in the corpus and inside the stated envelope. §11.3's fast
    // golden set and §11.11's flatness gate both key off it.
    add(
        "elf/elf64-x86_64-sparse.elf",
        elf::build(&ElfSpec {
            class64: true,
            endian: Endian::Little,
            machine: elf::EM_X86_64,
            kind: ElfKind::SparseCode,
        }),
    );
    add(
        "elf/elf32-i386-dyn.elf",
        elf::build(&ElfSpec {
            class64: false,
            endian: Endian::Little,
            machine: elf::EM_386,
            kind: ElfKind::DynExec,
        }),
    );
    add(
        "elf/elf64-aarch64-dyn.elf",
        elf::build(&ElfSpec {
            class64: true,
            endian: Endian::Little,
            machine: elf::EM_AARCH64,
            kind: ElfKind::DynExec,
        }),
    );
    add(
        "elf/elf64be-ppc64-exec.elf",
        elf::build(&ElfSpec {
            class64: true,
            endian: Endian::Big,
            machine: elf::EM_PPC64,
            kind: ElfKind::DynExec,
        }),
    );
    add(
        "pe/pe64-x86_64.exe",
        pe::build(&PeSpec {
            plus: true,
            machine: pe::IMAGE_FILE_MACHINE_AMD64,
            kind: PeKind::Exe,
        }),
    );
    // §11.1's "self-built UPX-style packed sample", and the only fixture that
    // trips all four of §4.9's signals.
    add("pe/pe64-x86_64-packed.exe", packed::pe64_upx());
    add(
        "pe/pe32-i386.dll",
        pe::build(&PeSpec {
            plus: false,
            machine: pe::IMAGE_FILE_MACHINE_I386,
            kind: PeKind::Dll,
        }),
    );

    // --- malformed ----------------------------------------------------------
    add("malformed/empty.bin", Vec::new());
    add(
        "malformed/not-a-container.bin",
        malformed::not_a_container(),
    );
    add(
        "malformed/elf64-header-truncated.elf",
        malformed::elf64_header_truncated(),
    );
    add(
        "malformed/elf64-truncated-shdr.elf",
        malformed::elf64_truncated_shdr(),
    );
    add(
        "malformed/elf64-section-past-eof.elf",
        malformed::elf64_section_past_eof(),
    );
    add(
        "malformed/elf64-overlapping-sections.elf",
        malformed::elf64_overlapping_sections(),
    );
    add(
        "malformed/elf64-huge-sizes.elf",
        malformed::elf64_huge_sizes(),
    );
    add(
        "malformed/elf64-zero-vsize.elf",
        malformed::elf64_zero_vsize(),
    );
    add(
        "malformed/elf64-truncated-imports.elf",
        malformed::elf64_truncated_imports(),
    );
    add(
        "malformed/elf64-bad-shstrndx.elf",
        malformed::elf64_bad_shstrndx(),
    );
    add(
        "malformed/elf32-absurd-shnum.elf",
        malformed::elf32_absurd_shnum(),
    );
    add(
        "malformed/pe64-section-past-eof.exe",
        malformed::pe64_section_past_eof(),
    );
    add(
        "malformed/pe64-huge-sizes.exe",
        malformed::pe64_huge_sizes(),
    );
    add(
        "malformed/pe64-overlapping-sections.exe",
        malformed::pe64_overlapping_sections(),
    );
    add(
        "malformed/pe64-bad-datadirs.exe",
        malformed::pe64_bad_datadirs(),
    );
    add("malformed/pe64-truncated.exe", malformed::pe64_truncated());

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corpus_is_deterministic() {
        let a = corpus();
        let b = corpus();
        assert_eq!(a.len(), b.len());
        for (x, y) in a.iter().zip(b.iter()) {
            assert_eq!(x.path, y.path);
            assert_eq!(x.bytes, y.bytes, "{} is not reproducible", x.path);
        }
    }

    /// The no-entry shared object differs from the shared object in **`e_entry`
    /// and nothing else**.
    ///
    /// This is the whole reason the variant is safe. `ElfKind` is consulted in a
    /// dozen places — section lists, dynamic-tag counts, symbol tables, the
    /// `SHT_RELR` decision — and a new variant that took the wrong branch in any
    /// one of them would be a second, uncontrolled difference, so the fixture
    /// would no longer isolate the condition it exists to isolate. Comparing the
    /// two images byte for byte is the check that no such branch was missed;
    /// the compiler covers only the exhaustive matches, not the `if` on the
    /// kind.
    ///
    /// `e_entry` is an `Elf64_Addr` at offset 24 of a 64-bit ELF header.
    #[test]
    fn the_no_entry_shared_object_differs_only_in_e_entry() {
        let corpus = corpus();
        let find = |path: &str| {
            corpus
                .iter()
                .find(|f| f.path == path)
                .unwrap_or_else(|| panic!("{path} is not in the corpus"))
        };
        let with = &find("elf/elf64-x86_64-so.elf").bytes;
        let without = &find("elf/elf64-x86_64-so-noentry.elf").bytes;

        assert_eq!(
            with.len(),
            without.len(),
            "the images must be the same size"
        );
        let differing: Vec<usize> = (0..with.len()).filter(|&i| with[i] != without[i]).collect();
        const E_ENTRY: std::ops::Range<usize> = 24..32;
        assert!(
            differing.iter().all(|i| E_ENTRY.contains(i)),
            "differences outside e_entry at {:?}",
            differing
                .iter()
                .filter(|i| !E_ENTRY.contains(i))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            u64::from_le_bytes(without[E_ENTRY].try_into().expect("eight bytes")),
            0,
            "the no-entry variant must carry e_entry = 0"
        );
        assert_ne!(
            u64::from_le_bytes(with[E_ENTRY].try_into().expect("eight bytes")),
            0,
            "…and the control must not, or the pair proves nothing"
        );
    }

    #[test]
    fn paths_are_unique_and_relative() {
        let mut paths: Vec<&str> = corpus().iter().map(|f| f.path).collect();
        let count = paths.len();
        paths.sort_unstable();
        paths.dedup();
        assert_eq!(paths.len(), count, "duplicate fixture path");
        for p in paths {
            assert!(!p.starts_with('/'), "{p} is absolute");
            assert!(!p.contains(".."), "{p} escapes the fixtures directory");
        }
    }

    #[test]
    fn well_formed_fixtures_carry_their_magic() {
        for f in corpus() {
            if f.path.starts_with("elf/") {
                assert_eq!(&f.bytes[..4], b"\x7fELF", "{}", f.path);
            } else if f.path.starts_with("pe/") {
                assert_eq!(&f.bytes[..2], b"MZ", "{}", f.path);
            }
        }
    }
}
