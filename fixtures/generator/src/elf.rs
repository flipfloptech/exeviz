//! Synthetic ELF images.
//!
//! The builder lays a realistic GNU-toolchain-shaped image out in two passes:
//! pass one fixes every section's size and therefore the whole file layout,
//! pass two writes the content now that offsets and addresses are known. The
//! mapping is the identity `addr = base + file_offset`, which real linkers are
//! free not to use but which keeps the fixtures readable and keeps segment
//! congruence (`p_offset ≡ p_vaddr mod p_align`) true by construction.
//!
//! Nothing here is executable: the code blobs are plausible instruction bytes,
//! not a working program. Fixtures are parser food (§11.1), and the tool never
//! runs its input (§1.5).

use crate::code::{self, Routine};
use crate::sparse;
use crate::writer::{Endian, StrTab, Writer};

// --- ELF constants (spec values; the generator deliberately shares no header
// --- definitions with the `object`-based parser it is used to test).
const ET_EXEC: u16 = 2;
const ET_DYN: u16 = 3;

pub(crate) const EM_386: u16 = 3;
pub(crate) const EM_PPC64: u16 = 21;
pub(crate) const EM_X86_64: u16 = 62;
pub(crate) const EM_AARCH64: u16 = 183;

const PT_LOAD: u32 = 1;
const PT_DYNAMIC: u32 = 2;
const PT_INTERP: u32 = 3;
const PT_NOTE: u32 = 4;
const PT_PHDR: u32 = 6;
const PT_TLS: u32 = 7;
const PT_GNU_EH_FRAME: u32 = 0x6474_e550;
const PT_GNU_STACK: u32 = 0x6474_e551;
const PT_GNU_RELRO: u32 = 0x6474_e552;

const PF_X: u32 = 1;
const PF_W: u32 = 2;
const PF_R: u32 = 4;

const SHT_PROGBITS: u32 = 1;
const SHT_SYMTAB: u32 = 2;
const SHT_STRTAB: u32 = 3;
const SHT_RELA: u32 = 4;
const SHT_NOTE: u32 = 7;
const SHT_NOBITS: u32 = 8;
const SHT_REL: u32 = 9;
const SHT_DYNSYM: u32 = 11;
const SHT_INIT_ARRAY: u32 = 14;
const SHT_FINI_ARRAY: u32 = 15;
const SHT_DYNAMIC: u32 = 6;
const SHT_RELR: u32 = 19;
const SHT_GNU_VERSYM: u32 = 0x6fff_ffff;
const SHT_GNU_VERNEED: u32 = 0x6fff_fffe;

const SHF_WRITE: u64 = 0x1;
const SHF_ALLOC: u64 = 0x2;
const SHF_EXECINSTR: u64 = 0x4;
const SHF_MERGE: u64 = 0x10;
const SHF_STRINGS: u64 = 0x20;
const SHF_INFO_LINK: u64 = 0x40;
const SHF_TLS: u64 = 0x400;

const STB_GLOBAL: u8 = 1;
const STT_OBJECT: u8 = 1;
const STT_FUNC: u8 = 2;
const STT_FILE: u8 = 4;

const DT_NULL: i64 = 0;
const DT_NEEDED: i64 = 1;
const DT_PLTRELSZ: i64 = 2;
const DT_PLTGOT: i64 = 3;
const DT_STRTAB: i64 = 5;
const DT_SYMTAB: i64 = 6;
const DT_RELA: i64 = 7;
const DT_RELASZ: i64 = 8;
const DT_RELAENT: i64 = 9;
const DT_STRSZ: i64 = 10;
const DT_SYMENT: i64 = 11;
const DT_INIT: i64 = 12;
const DT_FINI: i64 = 13;
const DT_SONAME: i64 = 14;
const DT_REL: i64 = 17;
const DT_RELSZ: i64 = 18;
const DT_RELENT: i64 = 19;
const DT_PLTREL: i64 = 20;
const DT_JMPREL: i64 = 23;
const DT_INIT_ARRAY: i64 = 25;
const DT_FINI_ARRAY: i64 = 26;
const DT_INIT_ARRAYSZ: i64 = 27;
const DT_FINI_ARRAYSZ: i64 = 28;
const DT_RELRSZ: i64 = 35;
const DT_RELR: i64 = 36;
const DT_RELRENT: i64 = 37;
const DT_VERSYM: i64 = 0x6fff_fff0;
const DT_VERNEED: i64 = 0x6fff_fffe;
const DT_VERNEEDNUM: i64 = 0x6fff_ffff;

/// Which shape of image to synthesize.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ElfKind {
    /// Dynamically linked executable: interpreter, imports, PLT, symbols.
    DynExec,
    /// Shared object: no interpreter, exports, `SHT_RELR` relative relocations.
    SharedObject,
    /// Statically linked and stripped: no dynamic tables, no symbol tables.
    StaticStripped,
    /// Position-independent executable, **unstripped and with debug info**:
    /// `ET_DYN` with a `PT_INTERP`, code at a low virtual address, and
    /// non-allocated sections (`.debug_info`, `.symtab`, `.strtab`) whose
    /// total size is far larger than the address its code starts at.
    ///
    /// That combination is what a locally built binary looks like, and it is
    /// the shape that broke discovery: a non-allocated section has
    /// `sh_addr == 0`, so treating it as part of the address space put a
    /// multi-kilobyte region at VA 0 that shadowed every real section of the
    /// image, and the code tier came back empty with no warning. No other
    /// fixture crosses that threshold — the rest are `ET_EXEC` at `0x400000`,
    /// or have shadows of a few hundred bytes against code at `0x1000`.
    PieUnstripped,
    /// A dynamically linked executable whose `.text` is **real, decodable
    /// x86-64** ([`crate::code`]): conditional branches, two loop nests, a
    /// four-entry jump table, `syscall`, `hlt` followed by padding, `int3` on
    /// a live path, a tail call, an indirect call, and the SIMD/crypto/system
    /// opcode lanes nothing else in the corpus reaches (§11.1).
    ///
    /// The rest of the corpus is parser food. PR 6's review measured it at 34
    /// functions, 34 basic blocks, **0 edges and 0 branches**, and showed by
    /// mutation that three of four injected §4.5 defects passed the goldens
    /// green. This kind and its two variants are what make the code tier's
    /// goldens able to move.
    CodeRich,
    /// [`ElfKind::CodeRich`] with the routines emitted in a different order —
    /// the "relinked (shuffled object order)" fixture §11.1 asks for, and what
    /// §11.6's link-order invariance property needs to be testable at all.
    CodeRichRelinked,
    /// [`ElfKind::CodeRich`] at a different image base — §11.1's "rebased"
    /// fixture. Every instruction byte is identical to `CodeRich`'s (the
    /// branches are relative and the jump table holds offsets), so a
    /// fingerprint that moves between the two moved because of an address.
    CodeRichRebased,
    /// The **sparse** fixture (§11.1): 250 small `codegen`-style function
    /// bodies and a synthetic `.dynsym`/PLT of 60 imported symbols across
    /// three libraries.
    ///
    /// It exists because §7.2.3's whole sparse-subject policy is calibrated on
    /// `/usr/bin/ls` — 327 canonical functions, 116 imports — while the
    /// corpus's largest code-bearing fixture has **34 functions across the
    /// whole corpus**. A gate frozen on a hello-world measures a regime no
    /// prototype ever rendered. §11.3's fast golden set names this fixture and
    /// §11.11's flatness gate takes it as its primary input, so it has to be
    /// in the corpus before either of them can mean anything.
    ///
    /// The envelope — ≥ 200 and ≤ 400 canonical functions, ≥ 50 imports,
    /// ≤ 300 KB — is asserted by `tests/sparse_envelope.rs` rather than
    /// promised here, because a fixture that drifts out of its regime is worse
    /// than no fixture: it looks like coverage.
    SparseCode,
    /// [`ElfKind::SharedObject`] with **`e_entry = 0`** — a shared object built
    /// with no entry point, which is the ordinary case for one.
    ///
    /// It exists because the corpus could not previously reach a rendering bug
    /// that real material hits immediately (PR 10 review, Issue 2). §7.3.7's
    /// entry marker is gated on the input *having* an entry, and zero is how
    /// both ELF and PE spell "it has none" — but the gate only bites when VA 0
    /// also **translates to a file offset** through §4.8's map, which needs a
    /// non-allocated (`sh_addr == 0`) section carrying file bytes.
    ///
    /// `pe32-i386.dll` already has `AddressOfEntryPoint == 0` and does *not*
    /// reproduce it: PE VA 0 maps nowhere. `SharedObject` already has four
    /// `sh_addr == 0` file-backed sections (`.comment`, `.symtab`, `.strtab`,
    /// `.shstrtab`) and does not reproduce it either, because its entry is
    /// real. Only the two together do, which is exactly one variant's worth of
    /// difference — and this is it. Every other byte is `SharedObject`'s, which
    /// `the_no_entry_shared_object_differs_only_in_e_entry` asserts.
    SharedObjectNoEntry,
}

impl ElfKind {
    /// Offset of the entry point inside `.text` — nonzero only where the
    /// routine order moved `_start` off the front (§11.6's relinked variant).
    fn entry_offset(self) -> u64 {
        // The sparse kind puts `_start` first by construction, so its entry is
        // `.text + 0` like every non-code kind's.
        self.routines()
            .map(|order| code::text_blob(order, None).offset_of("_start"))
            .unwrap_or(0)
    }

    /// Is this the sparse kind? A predicate rather than a repeated `==`, for
    /// the same reason [`ElfKind::shared_object`] is one.
    fn sparse(self) -> bool {
        matches!(self, ElfKind::SparseCode)
    }

    /// Is this one of the shared-object shapes? Both emit the same tables; they
    /// differ only in `e_entry` (see [`ElfKind::SharedObjectNoEntry`]).
    ///
    /// A predicate rather than a repeated `==` so that adding the second shape
    /// could not silently take the executable branch anywhere.
    fn shared_object(self) -> bool {
        matches!(self, ElfKind::SharedObject | ElfKind::SharedObjectNoEntry)
    }

    /// Does this kind carry an entry point at all?
    ///
    /// `false` writes `e_entry = 0`, which is what a shared object built
    /// without one looks like.
    fn has_entry(self) -> bool {
        !matches!(self, ElfKind::SharedObjectNoEntry)
    }

    /// The order this kind emits [`crate::code`]'s routines in, or `None` for
    /// the kinds whose `.text` is the old placeholder blob.
    fn routines(self) -> Option<&'static [Routine]> {
        match self {
            ElfKind::CodeRich | ElfKind::CodeRichRebased => Some(&code::LINKED),
            ElfKind::CodeRichRelinked => Some(&code::RELINKED),
            _ => None,
        }
    }
}

/// Everything that varies between the ELF fixtures.
#[derive(Debug, Clone, Copy)]
pub struct ElfSpec {
    /// ELFCLASS64 when true, ELFCLASS32 when false.
    pub class64: bool,
    /// Byte order recorded in `e_ident` and used for every field.
    pub endian: Endian,
    /// `e_machine`.
    pub machine: u16,
    /// Image shape.
    pub kind: ElfKind,
}

impl ElfSpec {
    fn wide(&self) -> bool {
        self.class64
    }

    fn base(&self) -> u64 {
        match self.kind {
            ElfKind::SharedObject | ElfKind::SharedObjectNoEntry | ElfKind::PieUnstripped => 0,
            // The rebased variant differs from `CodeRich` in exactly one
            // number, which is the point of it (§11.6).
            ElfKind::CodeRichRebased => 0x1_4000_0000,
            _ if self.class64 => 0x40_0000,
            _ => 0x0804_8000,
        }
    }

    fn etype(&self) -> u16 {
        match self.kind {
            ElfKind::SharedObject | ElfKind::SharedObjectNoEntry | ElfKind::PieUnstripped => ET_DYN,
            _ => ET_EXEC,
        }
    }

    fn dynamic(&self) -> bool {
        !matches!(self.kind, ElfKind::StaticStripped)
    }

    /// 64-bit ELF uses RELA, the 32-bit x86 ABI uses REL. Exercises both.
    fn rela(&self) -> bool {
        self.class64
    }

    fn sym_size(&self) -> u64 {
        if self.class64 {
            24
        } else {
            16
        }
    }

    fn reloc_size(&self) -> u64 {
        match (self.class64, self.rela()) {
            (true, true) => 24,
            (true, false) => 16,
            (false, true) => 12,
            (false, false) => 8,
        }
    }

    fn word_size(&self) -> u64 {
        if self.class64 {
            8
        } else {
            4
        }
    }

    fn ehsize(&self) -> u64 {
        if self.class64 {
            64
        } else {
            52
        }
    }

    fn phentsize(&self) -> u64 {
        if self.class64 {
            56
        } else {
            32
        }
    }

    fn shentsize(&self) -> u64 {
        if self.class64 {
            64
        } else {
            40
        }
    }
}

/// A dynamic-symbol-table entry to synthesize.
#[derive(Debug, Clone, Copy)]
struct DynSym {
    name: &'static str,
    /// `None` for an undefined (imported) symbol; otherwise the defining
    /// section and the offset within it.
    define: Option<(&'static str, u64)>,
    size: u64,
    stt: u8,
    /// Index into `.gnu.version`: 0 local, 1 global-unversioned, ≥ 2 verneed.
    version: u16,
}

/// One `Elf_Verneed` with a single `Elf_Vernaux`.
#[derive(Debug, Clone, Copy)]
struct Verneed {
    file: &'static str,
    version: &'static str,
    index: u16,
}

/// A planned section: size is fixed in pass one, content written in pass two.
#[derive(Debug, Clone)]
struct Sec {
    name: &'static str,
    sh_type: u32,
    flags: u64,
    align: u64,
    entsize: u64,
    link: &'static str,
    info: u32,
    size: u64,
    off: u64,
    addr: u64,
}

impl Sec {
    fn nobits(&self) -> bool {
        self.sh_type == SHT_NOBITS
    }
}

/// Resolved layout: sections in table order with offsets and addresses.
struct Layout {
    secs: Vec<Sec>,
}

impl Layout {
    fn index(&self, name: &str) -> u32 {
        self.secs
            .iter()
            .position(|s| s.name == name)
            .unwrap_or_else(|| panic!("no section named {name}")) as u32
    }

    fn get(&self, name: &str) -> &Sec {
        &self.secs[self.index(name) as usize]
    }

    fn addr(&self, name: &str) -> u64 {
        self.get(name).addr
    }

    fn has(&self, name: &str) -> bool {
        self.secs.iter().any(|s| s.name == name)
    }
}

fn dynsyms(spec: &ElfSpec) -> Vec<DynSym> {
    // The sparse kind's sixty undefined symbols, versioned against whichever
    // of the three verneed stanzas their library owns. Built rather than
    // written out because the pairing is `sparse::IMPORTS`' business and a
    // second copy here would be a second answer.
    if spec.kind.sparse() {
        return sparse::IMPORTS
            .iter()
            .map(|(library, symbol)| DynSym {
                name: symbol,
                define: None,
                size: 0,
                stt: STT_FUNC,
                // Index 0 is local and 1 is VER_NDX_GLOBAL, so the stanzas
                // start at 2 — the same numbering every other kind uses.
                version: 2 + sparse::LIBRARIES
                    .iter()
                    .position(|candidate| candidate == library)
                    .expect("every import's library is declared")
                    as u16,
            })
            .collect();
    }
    match spec.kind {
        // Handled above.
        ElfKind::SparseCode => Vec::new(),
        // The code-bearing kinds import the same two libraries as `DynExec`
        // (so the PLT, the versioned imports and the thunk scan are all still
        // exercised) and define no `.text` symbols dynamically: their function
        // names live in `.symtab`, which is where a real static-linked-style
        // executable puts them.
        ElfKind::CodeRich | ElfKind::CodeRichRelinked | ElfKind::CodeRichRebased => vec![
            DynSym {
                name: "puts",
                define: None,
                size: 0,
                stt: STT_FUNC,
                version: 2,
            },
            DynSym {
                name: "cos",
                define: None,
                size: 0,
                stt: STT_FUNC,
                version: 3,
            },
            DynSym {
                name: "helper_init",
                define: None,
                size: 0,
                stt: STT_FUNC,
                version: 1,
            },
        ],
        ElfKind::DynExec | ElfKind::PieUnstripped => vec![
            DynSym {
                name: "puts",
                define: None,
                size: 0,
                stt: STT_FUNC,
                version: 2,
            },
            DynSym {
                name: "malloc",
                define: None,
                size: 0,
                stt: STT_FUNC,
                version: 2,
            },
            DynSym {
                name: "cos",
                define: None,
                size: 0,
                stt: STT_FUNC,
                version: 3,
            },
            // Unversioned (index 1 = VER_NDX_GLOBAL): resolvable only
            // through the `DT_NEEDED` deduction.
            DynSym {
                name: "helper_init",
                define: None,
                size: 0,
                stt: STT_FUNC,
                version: 1,
            },
            DynSym {
                name: "exeviz_hook",
                define: Some((".text", 0x20)),
                size: 0x18,
                stt: STT_FUNC,
                version: 1,
            },
            DynSym {
                name: "exeviz_table",
                define: Some((".data", 0)),
                size: 0x10,
                stt: STT_OBJECT,
                version: 1,
            },
        ],
        ElfKind::SharedObject | ElfKind::SharedObjectNoEntry => vec![
            DynSym {
                name: "puts",
                define: None,
                size: 0,
                stt: STT_FUNC,
                version: 2,
            },
            DynSym {
                name: "memcpy",
                define: None,
                size: 0,
                stt: STT_FUNC,
                version: 2,
            },
            DynSym {
                name: "cos",
                define: None,
                size: 0,
                stt: STT_FUNC,
                version: 3,
            },
            DynSym {
                name: "helper_init",
                define: None,
                size: 0,
                stt: STT_FUNC,
                version: 1,
            },
            DynSym {
                name: "exeviz_add",
                define: Some((".text", 0)),
                size: 0x20,
                stt: STT_FUNC,
                version: 1,
            },
            DynSym {
                name: "exeviz_mul",
                define: Some((".text", 0x20)),
                size: 0x18,
                stt: STT_FUNC,
                version: 1,
            },
            DynSym {
                name: "exeviz_table",
                define: Some((".data", 0)),
                size: 0x10,
                stt: STT_OBJECT,
                version: 1,
            },
        ],
        ElfKind::StaticStripped => Vec::new(),
    }
}

/// Libraries named by `DT_NEEDED` that define no symbol versions — which is
/// most libraries outside glibc. Their imports are unversioned, so the only
/// way to attribute them is §3.3's `DT_NEEDED` match.
fn needed_only(spec: &ElfSpec) -> &'static [&'static str] {
    if spec.dynamic() {
        &["libexeviz-helper.so.1"]
    } else {
        &[]
    }
}

fn verneeds(spec: &ElfSpec) -> Vec<Verneed> {
    if spec.kind.sparse() {
        return vec![
            Verneed {
                file: "libc.so.6",
                version: "GLIBC_2.2.5",
                index: 2,
            },
            Verneed {
                file: "libm.so.6",
                version: "GLIBC_2.35",
                index: 3,
            },
            Verneed {
                file: "libz.so.1",
                version: "ZLIB_1.2.9",
                index: 4,
            },
        ];
    }
    if spec.dynamic() {
        vec![
            Verneed {
                file: "libc.so.6",
                version: "GLIBC_2.2.5",
                index: 2,
            },
            Verneed {
                file: "libm.so.6",
                version: "GLIBC_2.35",
                index: 3,
            },
        ]
    } else {
        Vec::new()
    }
}

/// Static symbols (`.symtab`) as (name, section, offset, size, binding, type).
///
/// The code-bearing kinds derive theirs from the assembler's own label table,
/// so a routine that moves takes its symbol with it: a fixture whose symbols
/// point at the wrong bytes would seed discovery with addresses that are not
/// function starts, which is a worse lie than having no symbols at all.
fn symtab_entries(spec: &ElfSpec) -> Vec<SymRow> {
    if spec.kind.sparse() {
        // Locals first, then globals: `sh_info` is the index of the first
        // global, and a table that interleaves them makes `readelf` warn.
        // `_start` and every eighth body are global, which is the mix a real
        // image has after the linker has hidden most of a translation unit.
        let blob = sparse::text_blob(None);
        let mut rows: Vec<SymRow> = vec![("sparse.S", None, 0, 0, 0, STT_FILE)];
        let mut globals: Vec<SymRow> = Vec::new();
        for (index, (name, offset, length)) in blob.functions.iter().enumerate() {
            let row: SymRow = (
                name,
                Some(".text"),
                *offset,
                *length,
                if index == 0 || index % 8 == 0 {
                    STB_GLOBAL
                } else {
                    0
                },
                STT_FUNC,
            );
            if row.4 == STB_GLOBAL {
                globals.push(row);
            } else {
                rows.push(row);
            }
        }
        rows.extend(globals);
        return rows;
    }
    if let Some(order) = spec.kind.routines() {
        let blob = code::text_blob(order, None);
        // ELF requires every local symbol before every global one (`sh_info`
        // is the index of the first global), so the rows are grouped rather
        // than emitted in address order — `readelf` warns about a table that
        // interleaves them, and a warning in a fixture is a bug in the
        // fixture.
        let mut rows: Vec<SymRow> = vec![("fixture.S", None, 0, 0, 0, STT_FILE)];
        let mut globals: Vec<SymRow> = Vec::new();
        rows.extend(blob.routines.iter().filter_map(|(name, offset, len)| {
            // `_start` and two entry points are global; the rest are local,
            // which is the mix a real object file has.
            let global = matches!(*name, "_start" | "dispatch" | "syscall_exit");
            let row: SymRow = (
                *name,
                Some(".text"),
                *offset,
                *len,
                if global { STB_GLOBAL } else { 0 },
                STT_FUNC,
            );
            if global {
                globals.push(row);
                None
            } else {
                Some(row)
            }
        }));
        rows.extend(globals);
        rows.push((
            "exeviz_jump_table",
            Some(".rodata"),
            0,
            (code::TABLE_ENTRIES * 4) as u64,
            STB_GLOBAL,
            STT_OBJECT,
        ));
        return rows;
    }
    match spec.kind {
        // Handled above.
        ElfKind::CodeRich
        | ElfKind::CodeRichRelinked
        | ElfKind::CodeRichRebased
        | ElfKind::SparseCode => Vec::new(),
        ElfKind::DynExec | ElfKind::PieUnstripped => vec![
            ("fixture.c", None, 0, 0, 0, STT_FILE),
            ("helper", Some(".text"), 0x38, 0x10, 0, STT_FUNC),
            ("_start", Some(".text"), 0, 0x20, STB_GLOBAL, STT_FUNC),
            (
                "exeviz_hook",
                Some(".text"),
                0x20,
                0x18,
                STB_GLOBAL,
                STT_FUNC,
            ),
            (
                "exeviz_table",
                Some(".data"),
                0,
                0x10,
                STB_GLOBAL,
                STT_OBJECT,
            ),
        ],
        ElfKind::SharedObject | ElfKind::SharedObjectNoEntry => vec![
            ("fixture.c", None, 0, 0, 0, STT_FILE),
            ("local_helper", Some(".text"), 0x38, 0x10, 0, STT_FUNC),
            ("exeviz_add", Some(".text"), 0, 0x20, STB_GLOBAL, STT_FUNC),
            (
                "exeviz_mul",
                Some(".text"),
                0x20,
                0x18,
                STB_GLOBAL,
                STT_FUNC,
            ),
            (
                "exeviz_table",
                Some(".data"),
                0,
                0x10,
                STB_GLOBAL,
                STT_OBJECT,
            ),
        ],
        ElfKind::StaticStripped => Vec::new(),
    }
}

/// PLT-relocated imports, in `.rela.plt` order.
fn plt_imports(spec: &ElfSpec) -> Vec<&'static str> {
    if spec.kind.sparse() {
        // Every import gets a stub, in `.dynsym` order, so the thunk scan and
        // §5.2's `call>lib!symbol` token see sixty real targets.
        return sparse::IMPORTS.iter().map(|(_, symbol)| *symbol).collect();
    }
    match spec.kind {
        // Handled above.
        ElfKind::SparseCode => Vec::new(),
        ElfKind::CodeRich | ElfKind::CodeRichRelinked | ElfKind::CodeRichRebased => {
            vec!["puts", "cos"]
        }
        ElfKind::DynExec | ElfKind::PieUnstripped => vec!["puts", "cos"],
        ElfKind::SharedObject | ElfKind::SharedObjectNoEntry => vec!["puts"],
        ElfKind::StaticStripped => Vec::new(),
    }
}

fn interp(spec: &ElfSpec) -> &'static str {
    match spec.machine {
        EM_386 => "/lib/ld-linux.so.2",
        EM_AARCH64 => "/lib/ld-linux-aarch64.so.1",
        EM_PPC64 => "/lib64/ld64.so.2",
        _ => "/lib64/ld-linux-x86-64.so.2",
    }
}

/// `.rodata`: the fixture's two strings, preceded — for the code-bearing kinds
/// — by [`Routine::Dispatch`]'s four-entry jump table.
///
/// The table is **first** in the section so its address is `addr(".rodata")`,
/// which is what `.text`'s `lea` computes and what the entries are relative to
/// (§4.4.2). Like `.text` it is fixed-width in both passes.
fn rodata_blob(spec: &ElfSpec, addrs: Option<CodeAddrs>) -> Vec<u8> {
    let mut v = Vec::new();
    if let Some(order) = spec.kind.routines() {
        let blob = code::text_blob(order, None);
        v.extend_from_slice(&code::table_bytes(
            &blob,
            addrs.map(|a| code::Addrs {
                text_va: a.text_va,
                table_va: a.table_va,
                plt_va: a.plt_va,
            }),
        ));
        // `abc` followed by `d\0e\0f\0g\0h\0i\0`: the ASCII run is
        // `abcd` (four printables, terminated by the NUL after `d`), too short
        // to record — and its **last byte begins a six-unit UTF-16LE run**.
        // §4.7's scanner only finds that run because a too-short ASCII miss
        // backs up one byte, and PR 7's reviewer showed that deleting the
        // back-up moved no fixture: the shape lived only in a unit test in the
        // same module as the code.
        v.extend_from_slice(b"abc");
        for character in b"defghi" {
            v.push(*character);
            v.push(0);
        }
        v.push(0);
    }
    v.extend_from_slice(b"exeviz synthetic fixture\0");
    v.extend_from_slice(b"deterministic corpus, docs/DESIGN.md 11.1\0");
    v
}

/// Absolute addresses the code-bearing `.text` needs, once layout has fixed
/// them (§11.1). `None` during the sizing pass — displacements are
/// fixed-width, so the two passes agree on every length.
#[derive(Debug, Clone, Copy)]
struct CodeAddrs {
    text_va: u64,
    table_va: u64,
    plt_va: u64,
}

/// Instruction-ish bytes for a code section. Never executed (§1.5).
///
/// For the code-bearing kinds `.text` is [`crate::code`]'s assembled routines
/// — real, decodable x86-64 — and for every other kind it is the placeholder
/// blob the corpus has always had.
fn code_blob(spec: &ElfSpec, section: &str, addrs: Option<CodeAddrs>) -> Vec<u8> {
    if section == ".text" && spec.kind.sparse() {
        return sparse::text_blob(addrs.map(|a| sparse::Addrs {
            text_va: a.text_va,
            plt_va: a.plt_va,
        }))
        .bytes;
    }
    if section == ".text" {
        if let Some(order) = spec.kind.routines() {
            let addrs = addrs.map(|a| code::Addrs {
                text_va: a.text_va,
                table_va: a.table_va,
                plt_va: a.plt_va,
            });
            return code::text_blob(order, addrs).bytes;
        }
    }
    let x86 = spec.machine == EM_X86_64 || spec.machine == EM_386;
    let mut v = Vec::new();
    match section {
        ".init" | ".fini" => {
            if x86 {
                // endbr64; sub rsp,8; add rsp,8; ret; int3 padding
                v.extend_from_slice(&[0xf3, 0x0f, 0x1e, 0xfa, 0x48, 0x83, 0xec, 0x08]);
                v.extend_from_slice(&[0x48, 0x83, 0xc4, 0x08, 0xc3, 0xcc, 0xcc, 0xcc]);
            } else {
                v.extend_from_slice(&[0x1f, 0x20, 0x03, 0xd5, 0xc0, 0x03, 0x5f, 0xd6]);
                v.extend_from_slice(&[0x1f, 0x20, 0x03, 0xd5, 0x1f, 0x20, 0x03, 0xd5]);
            }
        }
        ".text" => {
            if x86 {
                // _start-ish: endbr64; push rbp; mov rbp,rsp; call rel32; xor eax,eax; leave; ret
                v.extend_from_slice(&[0xf3, 0x0f, 0x1e, 0xfa, 0x55, 0x48, 0x89, 0xe5]);
                v.extend_from_slice(&[0xe8, 0x27, 0x00, 0x00, 0x00, 0x31, 0xc0, 0xc9]);
                v.extend_from_slice(&[0xc3, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90]);
                v.extend_from_slice(&[0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90]);
                // exeviz_hook: endbr64; mov eax,edi; add eax,1; ret
                v.extend_from_slice(&[0xf3, 0x0f, 0x1e, 0xfa, 0x89, 0xf8, 0x83, 0xc0]);
                v.extend_from_slice(&[0x01, 0xc3, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc]);
                v.extend_from_slice(&[0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc]);
                // helper: endbr64; xor eax,eax; ret
                v.extend_from_slice(&[0xf3, 0x0f, 0x1e, 0xfa, 0x31, 0xc0, 0xc3, 0xcc]);
                v.extend_from_slice(&[0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc, 0xcc]);
            } else {
                // A64: nop / mov w0,#1 / ret, padded with nops.
                for i in 0..16u32 {
                    let insn: u32 = match i % 3 {
                        0 => 0xd503_201f, // nop
                        1 => 0x5280_0020, // mov w0, #1
                        _ => 0xd65f_03c0, // ret
                    };
                    v.extend_from_slice(&insn.to_le_bytes());
                }
            }
        }
        _ => {}
    }
    v
}

/// Build one ELF image.
pub fn build(spec: &ElfSpec) -> Vec<u8> {
    let wide = spec.wide();
    let syms = dynsyms(spec);
    let vneeds = verneeds(spec);
    let stab = symtab_entries(spec);
    let plt = plt_imports(spec);

    // --- pass one: names, sizes, and the section table ----------------------
    let mut dynstr = StrTab::new();
    for s in &syms {
        dynstr.add(s.name);
    }
    for v in &vneeds {
        dynstr.add(v.file);
        dynstr.add(v.version);
    }
    for lib in needed_only(spec) {
        dynstr.add(lib);
    }
    if spec.kind.shared_object() {
        dynstr.add("libexeviz.so.1");
    }

    let mut strtab = StrTab::new();
    for (name, ..) in &stab {
        strtab.add(name);
    }

    let interp_bytes = {
        let mut b = interp(spec).as_bytes().to_vec();
        b.push(0);
        b
    };
    let note_size = 4 + 4 + 4 + 4 + 20; // namesz, descsz, type, "GNU\0", 20-byte id
    let rodata = rodata_blob(spec, None);
    let eh_frame = eh_frame_blob(spec.endian, wide);

    let dyn_count = dynamic_entry_count(spec, &vneeds);
    let word = spec.word_size();
    let reloc_size = spec.reloc_size();
    // Three in every dynamic variant, plus — for the code-bearing kinds — the
    // **text relocation** over `mixed_ops`'s absolute displacement, which is
    // the corpus's only reach into §5.2's `rel` rule.
    let dyn_reloc_count: u64 = match (spec.dynamic(), spec.kind.routines().is_some()) {
        (true, true) => 4,
        (true, false) => 3,
        (false, _) => 0,
    };
    let relr_count: u64 = if spec.kind.shared_object() { 2 } else { 0 };
    let plt_count = plt.len() as u64;
    let text_len = code_blob(spec, ".text", None).len() as u64;
    let init_len = code_blob(spec, ".init", None).len() as u64;

    let mut secs: Vec<Sec> = Vec::new();
    let mut push = |name, sh_type, flags, align, entsize, link, info, size| {
        secs.push(Sec {
            name,
            sh_type,
            flags,
            align,
            entsize,
            link,
            info,
            size,
            off: 0,
            addr: 0,
        });
    };
    push("", 0, 0, 0, 0, "", 0, 0);
    if matches!(
        spec.kind,
        ElfKind::DynExec
            | ElfKind::PieUnstripped
            | ElfKind::CodeRich
            | ElfKind::CodeRichRelinked
            | ElfKind::CodeRichRebased
            | ElfKind::SparseCode
    ) {
        push(
            ".interp",
            SHT_PROGBITS,
            SHF_ALLOC,
            1,
            0,
            "",
            0,
            interp_bytes.len() as u64,
        );
    }
    push(
        ".note.gnu.build-id",
        SHT_NOTE,
        SHF_ALLOC,
        4,
        0,
        "",
        0,
        note_size,
    );
    if spec.dynamic() {
        let nsym = 1 + syms.len() as u64;
        push(
            ".dynsym",
            SHT_DYNSYM,
            SHF_ALLOC,
            word,
            spec.sym_size(),
            ".dynstr",
            1,
            nsym * spec.sym_size(),
        );
        push(
            ".dynstr",
            SHT_STRTAB,
            SHF_ALLOC,
            1,
            0,
            "",
            0,
            dynstr.len() as u64,
        );
        push(
            ".gnu.version",
            SHT_GNU_VERSYM,
            SHF_ALLOC,
            2,
            2,
            ".dynsym",
            0,
            nsym * 2,
        );
        push(
            ".gnu.version_r",
            SHT_GNU_VERNEED,
            SHF_ALLOC,
            word,
            0,
            ".dynstr",
            vneeds.len() as u32,
            vneeds.len() as u64 * 32,
        );
        let rel_name = if spec.rela() { ".rela.dyn" } else { ".rel.dyn" };
        let relplt_name = if spec.rela() { ".rela.plt" } else { ".rel.plt" };
        let rel_type = if spec.rela() { SHT_RELA } else { SHT_REL };
        push(
            rel_name,
            rel_type,
            SHF_ALLOC,
            word,
            reloc_size,
            ".dynsym",
            0,
            dyn_reloc_count * reloc_size,
        );
        if relr_count > 0 {
            push(
                ".relr.dyn",
                SHT_RELR,
                SHF_ALLOC,
                word,
                word,
                "",
                0,
                relr_count * word,
            );
        }
        push(
            relplt_name,
            rel_type,
            SHF_ALLOC | SHF_INFO_LINK,
            word,
            reloc_size,
            ".dynsym",
            0,
            plt_count * reloc_size,
        );
    }
    push(
        ".init",
        SHT_PROGBITS,
        SHF_ALLOC | SHF_EXECINSTR,
        4,
        0,
        "",
        0,
        init_len,
    );
    if spec.dynamic() {
        push(
            ".plt",
            SHT_PROGBITS,
            SHF_ALLOC | SHF_EXECINSTR,
            16,
            16,
            "",
            0,
            16 * (1 + plt_count),
        );
    }
    push(
        ".text",
        SHT_PROGBITS,
        SHF_ALLOC | SHF_EXECINSTR,
        16,
        0,
        "",
        0,
        text_len,
    );
    push(
        ".fini",
        SHT_PROGBITS,
        SHF_ALLOC | SHF_EXECINSTR,
        4,
        0,
        "",
        0,
        init_len,
    );
    push(
        ".rodata",
        SHT_PROGBITS,
        SHF_ALLOC,
        8,
        0,
        "",
        0,
        rodata.len() as u64,
    );
    push(
        ".eh_frame",
        SHT_PROGBITS,
        SHF_ALLOC,
        word,
        0,
        "",
        0,
        eh_frame.len() as u64,
    );
    push(
        ".tdata",
        SHT_PROGBITS,
        SHF_ALLOC | SHF_WRITE | SHF_TLS,
        word,
        0,
        "",
        0,
        word,
    );
    push(
        ".tbss",
        SHT_NOBITS,
        SHF_ALLOC | SHF_WRITE | SHF_TLS,
        word,
        0,
        "",
        0,
        word,
    );
    push(
        ".init_array",
        SHT_INIT_ARRAY,
        SHF_ALLOC | SHF_WRITE,
        word,
        word,
        "",
        0,
        word,
    );
    push(
        ".fini_array",
        SHT_FINI_ARRAY,
        SHF_ALLOC | SHF_WRITE,
        word,
        word,
        "",
        0,
        word,
    );
    if spec.dynamic() {
        push(
            ".dynamic",
            SHT_DYNAMIC,
            SHF_ALLOC | SHF_WRITE,
            word,
            2 * word,
            ".dynstr",
            0,
            dyn_count * 2 * word,
        );
        push(
            ".got",
            SHT_PROGBITS,
            SHF_ALLOC | SHF_WRITE,
            word,
            word,
            "",
            0,
            2 * word,
        );
        push(
            ".got.plt",
            SHT_PROGBITS,
            SHF_ALLOC | SHF_WRITE,
            word,
            word,
            "",
            0,
            (3 + plt_count) * word,
        );
    }
    push(
        ".data",
        SHT_PROGBITS,
        SHF_ALLOC | SHF_WRITE,
        word,
        0,
        "",
        0,
        4 * word,
    );
    push(
        ".bss",
        SHT_NOBITS,
        SHF_ALLOC | SHF_WRITE,
        word,
        0,
        "",
        0,
        0x40,
    );
    push(
        ".comment",
        SHT_PROGBITS,
        SHF_MERGE | SHF_STRINGS,
        1,
        1,
        "",
        0,
        COMMENT.len() as u64,
    );
    // A non-allocated debug section, large enough that a consumer treating
    // `sh_addr == 0` as an address would shadow the whole image (§4.8).
    if spec.kind == ElfKind::PieUnstripped {
        push(
            ".debug_info",
            SHT_PROGBITS,
            0,
            1,
            0,
            "",
            0,
            DEBUG_INFO_LEN as u64,
        );
    }
    if !stab.is_empty() {
        let nsym = 1 + stab.len() as u64;
        let first_global = 1 + stab.iter().take_while(|e| e.4 == 0).count() as u32;
        push(
            ".symtab",
            SHT_SYMTAB,
            0,
            word,
            spec.sym_size(),
            ".strtab",
            first_global,
            nsym * spec.sym_size(),
        );
        push(".strtab", SHT_STRTAB, 0, 1, 0, "", 0, strtab.len() as u64);
    }
    push(".shstrtab", SHT_STRTAB, 0, 1, 0, "", 0, 0);

    // `SHF_INFO_LINK`: the PLT relocation section points at the table it
    // patches, which is only known once the section list is complete.
    if let Some(i) = secs
        .iter()
        .position(|s| s.name == ".rela.plt" || s.name == ".rel.plt")
    {
        let gotplt = secs
            .iter()
            .position(|s| s.name == ".got.plt")
            .expect("no .got.plt") as u32;
        secs[i].info = gotplt;
    }

    // Section-name string table: built once every name is known, which is why
    // `.shstrtab` is sized last.
    let mut shstrtab = StrTab::new();
    let name_offsets: Vec<u32> = secs.iter().map(|s| shstrtab.add(s.name)).collect();
    let shstrtab_index = secs.len() - 1;
    secs[shstrtab_index].size = shstrtab.len() as u64;

    // --- layout -------------------------------------------------------------
    let phnum = program_header_count(spec) as u64;
    let base = spec.base();
    let mut off = spec.ehsize() + phnum * spec.phentsize();
    for s in secs.iter_mut().skip(1) {
        let align = s.align.max(1);
        off = off.div_ceil(align) * align;
        s.off = off;
        s.addr = if s.flags & SHF_ALLOC != 0 {
            base + off
        } else {
            0
        };
        if !s.nobits() {
            off += s.size;
        }
    }
    // NOBITS sections consume address space but no file space; `.bss` sits at
    // the end of the writable image, so the memory image runs past the file.
    let shoff = off.div_ceil(spec.word_size()) * spec.word_size();
    let layout = Layout { secs };
    // Now that layout is fixed, the code-bearing kinds can resolve their two
    // absolute references: `.text`'s own address and the jump table's, which
    // sits at the head of `.rodata`.
    let code_addrs = CodeAddrs {
        text_va: layout.addr(".text"),
        table_va: layout.addr(".rodata"),
        // Entry 0 is `PLT0`; the first import's stub is the one after it, and
        // `.rela.plt` binds it to `plt_imports()[0]`. Zero for the kinds with
        // no PLT at all — they are also the kinds with no code-bearing
        // `.text`, so nothing reads it.
        plt_va: if layout.has(".plt") {
            layout.addr(".plt") + 16
        } else {
            0
        },
    };

    // --- pass two: content ---------------------------------------------------
    let mut w = Writer::new(spec.endian);
    write_ehdr(&mut w, spec, &layout, phnum, shoff, shstrtab_index as u16);
    write_phdrs(&mut w, spec, &layout, phnum);

    for sec in layout.secs.iter().skip(1) {
        if sec.nobits() {
            continue;
        }
        w.pad_to(sec.off as usize);
        let start = w.len();
        match sec.name {
            ".interp" => w.bytes(&interp_bytes),
            ".note.gnu.build-id" => write_note(&mut w),
            ".dynsym" => write_symbols(&mut w, spec, &layout, &dynsym_rows(&syms), &dynstr),
            ".dynstr" => w.bytes(dynstr.bytes()),
            ".gnu.version" => write_versym(&mut w, &syms),
            ".gnu.version_r" => write_verneed(&mut w, &vneeds, &dynstr),
            ".rela.dyn" | ".rel.dyn" => write_dyn_relocs(&mut w, spec, &layout, &syms),
            ".relr.dyn" => write_relr(&mut w, spec, &layout),
            ".rela.plt" | ".rel.plt" => write_plt_relocs(&mut w, spec, &layout, &syms, &plt),
            ".init" | ".fini" => w.bytes(&code_blob(spec, ".init", None)),
            ".plt" => write_plt(&mut w, spec, &layout, plt.len()),
            ".text" => w.bytes(&code_blob(spec, ".text", Some(code_addrs))),
            ".rodata" => w.bytes(&rodata_blob(spec, Some(code_addrs))),
            ".eh_frame" => w.bytes(&eh_frame),
            ".tdata" => w.word(wide, 0x1234_5678),
            ".init_array" => w.word(wide, layout.addr(".init")),
            ".fini_array" => w.word(wide, layout.addr(".fini")),
            ".dynamic" => write_dynamic(&mut w, spec, &layout, &vneeds, &dynstr),
            ".got" => {
                w.word(wide, layout.addr(".text"));
                w.word(wide, 0);
            }
            ".got.plt" => {
                w.word(wide, layout.addr(".dynamic"));
                w.word(wide, 0);
                w.word(wide, 0);
                for _ in 0..plt.len() {
                    w.word(wide, layout.addr(".plt") + 6);
                }
            }
            ".data" => {
                w.word(wide, layout.addr(".text"));
                w.word(wide, layout.addr(".rodata"));
                w.word(wide, 0);
                w.word(wide, 0);
            }
            ".comment" => w.bytes(COMMENT),
            ".debug_info" => w.bytes(&debug_info_blob()),
            ".symtab" => write_symbols(&mut w, spec, &layout, &stab, &strtab),
            ".strtab" => w.bytes(strtab.bytes()),
            ".shstrtab" => w.bytes(shstrtab.bytes()),
            other => panic!("no content writer for section {other}"),
        }
        assert_eq!(
            (w.len() - start) as u64,
            sec.size,
            "section {} content size disagrees with its plan",
            sec.name
        );
    }

    // --- section header table ------------------------------------------------
    w.pad_to(shoff as usize);
    for (i, sec) in layout.secs.iter().enumerate() {
        let link = if sec.link.is_empty() {
            0
        } else {
            layout.index(sec.link)
        };
        w.u32(name_offsets[i]);
        w.u32(sec.sh_type);
        w.word(wide, sec.flags);
        w.word(wide, sec.addr);
        w.word(wide, sec.off);
        w.word(wide, sec.size);
        w.u32(link);
        w.u32(sec.info);
        w.word(wide, sec.align);
        w.word(wide, sec.entsize);
    }
    w.finish()
}

const COMMENT: &[u8] = b"exeviz-fixtures synthetic\0";

/// Size of the synthetic `.debug_info` in [`ElfKind::PieUnstripped`].
///
/// 16 KiB: comfortably past the image's own code addresses (its `.text` sits
/// near `0x1000`), which is the whole point of the fixture, while keeping the
/// committed file small.
const DEBUG_INFO_LEN: usize = 16 * 1024;

/// Deterministic filler for that section — DWARF-shaped enough to be
/// plausible, and byte-stable, which is all a fixture needs.
fn debug_info_blob() -> Vec<u8> {
    let mut out = Vec::with_capacity(DEBUG_INFO_LEN);
    while out.len() < DEBUG_INFO_LEN {
        let index = out.len() as u32;
        out.extend_from_slice(&index.to_le_bytes());
    }
    out.truncate(DEBUG_INFO_LEN);
    out
}

fn program_header_count(spec: &ElfSpec) -> usize {
    match spec.kind {
        // PHDR, INTERP, LOAD×2, DYNAMIC, NOTE, TLS, GNU_EH_FRAME, GNU_RELRO, GNU_STACK
        ElfKind::DynExec
        | ElfKind::PieUnstripped
        | ElfKind::CodeRich
        | ElfKind::CodeRichRelinked
        | ElfKind::CodeRichRebased
        | ElfKind::SparseCode => 10,
        ElfKind::SharedObject | ElfKind::SharedObjectNoEntry => 9,
        // PHDR, LOAD×2, NOTE, GNU_EH_FRAME, GNU_STACK
        ElfKind::StaticStripped => 6,
    }
}

fn dynamic_entry_count(spec: &ElfSpec, vneeds: &[Verneed]) -> u64 {
    if !spec.dynamic() {
        return 0;
    }
    let mut n = 0u64;
    n += vneeds.len() as u64 + needed_only(spec).len() as u64; // DT_NEEDED
    if spec.kind.shared_object() {
        n += 1; // DT_SONAME
    }
    n += 2; // INIT, FINI
    n += 4; // INIT_ARRAY(+SZ), FINI_ARRAY(+SZ)
    n += 4; // STRTAB, SYMTAB, STRSZ, SYMENT
    n += 3; // REL(A), REL(A)SZ, REL(A)ENT
    if spec.kind.shared_object() {
        n += 3; // RELR, RELRSZ, RELRENT
    }
    n += 4; // JMPREL, PLTRELSZ, PLTREL, PLTGOT
    n += 3; // VERSYM, VERNEED, VERNEEDNUM
    n += 1; // NULL
    n
}

fn write_ehdr(
    w: &mut Writer,
    spec: &ElfSpec,
    layout: &Layout,
    phnum: u64,
    shoff: u64,
    shstrndx: u16,
) {
    let wide = spec.wide();
    w.bytes(&[0x7f, b'E', b'L', b'F']);
    w.u8(if spec.class64 { 2 } else { 1 });
    w.u8(if spec.endian == Endian::Little { 1 } else { 2 });
    w.u8(1); // EV_CURRENT
    w.u8(0); // ELFOSABI_NONE
    w.u8(0); // ABI version
    w.zeros(7);
    w.u16(spec.etype());
    w.u16(spec.machine);
    w.u32(1);
    // `_start` is `.text + 0` for every kind but the relinked one, where the
    // whole point is that it moved — and the no-entry shared object, which has
    // none at all (`e_entry = 0`, §7.3.7's gate).
    let entry = if spec.kind.has_entry() {
        layout.addr(".text") + spec.kind.entry_offset()
    } else {
        0
    };
    w.word(wide, entry);
    w.word(wide, spec.ehsize()); // e_phoff: program headers follow the header
    w.word(wide, shoff);
    w.u32(0); // e_flags
    w.u16(spec.ehsize() as u16);
    w.u16(spec.phentsize() as u16);
    w.u16(phnum as u16);
    w.u16(spec.shentsize() as u16);
    w.u16(layout.secs.len() as u16);
    w.u16(shstrndx);
}

fn write_phdrs(w: &mut Writer, spec: &ElfSpec, layout: &Layout, phnum: u64) {
    let base = spec.base();
    let phoff = spec.ehsize();
    let phsize = phnum * spec.phentsize();

    // The read-only/executable load covers everything up to the first writable
    // section; the writable load runs from `.tdata` to the end of `.data`, with
    // `.bss` extending its memory size past its file size.
    let rw_start = layout.get(".tdata").off;
    let data = layout.get(".data");
    let bss = layout.get(".bss");
    let rw_file_end = data.off + data.size;
    let rw_mem_end = bss.off + bss.size;

    let mut phdrs: Vec<(u32, u32, u64, u64, u64, u64, u64)> = Vec::new();
    // (p_type, p_flags, p_offset, p_vaddr, p_filesz, p_memsz, p_align)
    phdrs.push((
        PT_PHDR,
        PF_R,
        phoff,
        base + phoff,
        phsize,
        phsize,
        spec.word_size(),
    ));
    if layout.has(".interp") {
        let s = layout.get(".interp");
        phdrs.push((PT_INTERP, PF_R, s.off, s.addr, s.size, s.size, 1));
    }
    phdrs.push((PT_LOAD, PF_R | PF_X, 0, base, rw_start, rw_start, 0x1000));
    phdrs.push((
        PT_LOAD,
        PF_R | PF_W,
        rw_start,
        base + rw_start,
        rw_file_end - rw_start,
        rw_mem_end - rw_start,
        0x1000,
    ));
    if layout.has(".dynamic") {
        let s = layout.get(".dynamic");
        phdrs.push((
            PT_DYNAMIC,
            PF_R | PF_W,
            s.off,
            s.addr,
            s.size,
            s.size,
            spec.word_size(),
        ));
    }
    let note = layout.get(".note.gnu.build-id");
    phdrs.push((PT_NOTE, PF_R, note.off, note.addr, note.size, note.size, 4));
    if spec.dynamic() {
        let tdata = layout.get(".tdata");
        let tbss = layout.get(".tbss");
        phdrs.push((
            PT_TLS,
            PF_R,
            tdata.off,
            tdata.addr,
            tdata.size,
            tdata.size + tbss.size,
            spec.word_size(),
        ));
    }
    let eh = layout.get(".eh_frame");
    phdrs.push((PT_GNU_EH_FRAME, PF_R, eh.off, eh.addr, eh.size, eh.size, 4));
    if spec.dynamic() {
        let relro_start = layout.get(".init_array").off;
        let got = layout.get(".got.plt");
        let relro_end = got.off + got.size;
        phdrs.push((
            PT_GNU_RELRO,
            PF_R,
            relro_start,
            base + relro_start,
            relro_end - relro_start,
            relro_end - relro_start,
            1,
        ));
    }
    phdrs.push((PT_GNU_STACK, PF_R | PF_W, 0, 0, 0, 0, 0x10));
    assert_eq!(
        phdrs.len() as u64,
        phnum,
        "program header count disagrees with the plan"
    );

    for (ty, flags, off, vaddr, filesz, memsz, align) in phdrs {
        w.u32(ty);
        if spec.class64 {
            w.u32(flags);
            w.u64(off);
            w.u64(vaddr);
            w.u64(vaddr); // p_paddr
            w.u64(filesz);
            w.u64(memsz);
            w.u64(align);
        } else {
            w.u32(off as u32);
            w.u32(vaddr as u32);
            w.u32(vaddr as u32);
            w.u32(filesz as u32);
            w.u32(memsz as u32);
            w.u32(flags);
            w.u32(align as u32);
        }
    }
}

fn write_note(w: &mut Writer) {
    w.u32(4);
    w.u32(20);
    w.u32(3); // NT_GNU_BUILD_ID
    w.bytes(b"GNU\0");
    // A fixed "build id": the corpus must be byte-stable (§11.1).
    for i in 0..20u8 {
        w.u8(0x40u8.wrapping_add(i.wrapping_mul(7)));
    }
}

/// (name, defining section, offset, size, binding, type, shndx-override)
type SymRow = (&'static str, Option<&'static str>, u64, u64, u8, u8);

fn dynsym_rows(syms: &[DynSym]) -> Vec<SymRow> {
    syms.iter()
        .map(|s| match s.define {
            Some((sec, off)) => (s.name, Some(sec), off, s.size, STB_GLOBAL, s.stt),
            None => (s.name, None, 0, 0, STB_GLOBAL, s.stt),
        })
        .collect()
}

fn write_symbols(
    w: &mut Writer,
    spec: &ElfSpec,
    layout: &Layout,
    rows: &[SymRow],
    strings: &StrTab,
) {
    let wide = spec.wide();
    let write_one =
        |w: &mut Writer, name: u32, value: u64, size: u64, info: u8, other: u8, shndx: u16| {
            if wide {
                w.u32(name);
                w.u8(info);
                w.u8(other);
                w.u16(shndx);
                w.u64(value);
                w.u64(size);
            } else {
                w.u32(name);
                w.u32(value as u32);
                w.u32(size as u32);
                w.u8(info);
                w.u8(other);
                w.u16(shndx);
            }
        };
    write_one(w, 0, 0, 0, 0, 0, 0);
    for row in rows {
        let (name, sec, off, size, bind, stt) = *row;
        let name_off = strings.offset(name);
        let (value, shndx) = match sec {
            Some(sec) => (layout.addr(sec) + off, layout.index(sec) as u16),
            None if stt == STT_FILE => (0, 0xfff1), // SHN_ABS
            None => (0, 0),                         // SHN_UNDEF
        };
        write_one(w, name_off, value, size, (bind << 4) | stt, 0, shndx);
    }
}

fn write_versym(w: &mut Writer, syms: &[DynSym]) {
    w.u16(0);
    for s in syms {
        w.u16(s.version);
    }
}

fn write_verneed(w: &mut Writer, vneeds: &[Verneed], strings: &StrTab) {
    for (i, v) in vneeds.iter().enumerate() {
        let file = strings.offset(v.file);
        let name = strings.offset(v.version);
        let last = i + 1 == vneeds.len();
        // Elf_Verneed
        w.u16(1); // vn_version
        w.u16(1); // vn_cnt
        w.u32(file);
        w.u32(16); // vn_aux: the single Vernaux follows immediately
        w.u32(if last { 0 } else { 32 });
        // Elf_Vernaux
        w.u32(elf_hash(v.version));
        w.u16(0); // vna_flags
        w.u16(v.index);
        w.u32(name);
        w.u32(0); // vna_next
    }
}

/// The SysV ELF hash, as used for `vna_hash`.
fn elf_hash(name: &str) -> u32 {
    let mut h: u32 = 0;
    for b in name.bytes() {
        h = (h << 4).wrapping_add(u32::from(b));
        let g = h & 0xf000_0000;
        if g != 0 {
            h ^= g >> 24;
        }
        h &= !g;
    }
    h
}

fn sym_index(syms: &[DynSym], name: &str) -> u32 {
    1 + syms
        .iter()
        .position(|s| s.name == name)
        .expect("unknown dynamic symbol") as u32
}

fn write_reloc(w: &mut Writer, spec: &ElfSpec, offset: u64, sym: u32, ty: u32, addend: u64) {
    if spec.class64 {
        w.u64(offset);
        w.u64((u64::from(sym) << 32) | u64::from(ty));
        if spec.rela() {
            w.u64(addend);
        }
    } else {
        w.u32(offset as u32);
        w.u32((sym << 8) | (ty & 0xff));
        if spec.rela() {
            w.u32(addend as u32);
        }
    }
}

/// `R_X86_64_64`: an eight-byte absolute address the loader patches — the type
/// a text relocation over a `movabs` displacement carries.
const R_X86_64_64: u32 = 1;

fn write_dyn_relocs(w: &mut Writer, spec: &ElfSpec, layout: &Layout, syms: &[DynSym]) {
    // Relative, GLOB_DAT and a data-relative entry — three in every variant.
    // R_X86_64_RELATIVE, R_386_RELATIVE and R_AARCH64_RELATIVE are all 8;
    // the GLOB_DAT forms are all 6.
    let (relative, glob_dat) = (8, 6);
    let got = layout.addr(".got");
    let data = layout.addr(".data");
    // The GLOB_DAT entry binds the second imported symbol, whichever variant
    // this is; the first one is reserved for the PLT relocation below.
    let glob_sym = syms
        .iter()
        .filter(|s| s.define.is_none())
        .nth(1)
        .expect("a variant with dynamic relocations has at least two imports");
    write_reloc(w, spec, got, 0, relative, layout.addr(".text"));
    write_reloc(
        w,
        spec,
        got + spec.word_size(),
        sym_index(syms, glob_sym.name),
        glob_dat,
        0,
    );
    write_reloc(w, spec, data, 0, relative, layout.addr(".rodata"));

    // The **text relocation**: eight bytes inside `mixed_ops`'s
    // `movabs rax, [abs64]`, which is what a `-Wl,-z,notext` link leaves
    // behind and the only shape in the corpus that reaches §5.2's `rel` rule.
    // The offset comes from the assembler's own record rather than from a
    // counted constant, so moving the instruction moves the relocation with
    // it. The width matters: at 8 bytes the base and rebased images differ by
    // a §5.2 bucket, which is what makes `rebasing_does_not_move_identity`
    // depend on the rule (see `Asm::mov_abs64`).
    if let Some(order) = spec.kind.routines() {
        let blob = code::text_blob(order, None);
        let at = blob
            .abs_disp
            .expect("the code-bearing blob records its absolute displacement");
        write_reloc(
            w,
            spec,
            layout.addr(".text") + at,
            0,
            R_X86_64_64,
            layout.addr(".rodata"),
        );
    }
}

fn write_plt_relocs(
    w: &mut Writer,
    spec: &ElfSpec,
    layout: &Layout,
    syms: &[DynSym],
    plt: &[&'static str],
) {
    let jump_slot = 7; // R_X86_64_JUMP_SLOT / R_386_JMP_SLOT / R_AARCH64_JUMP_SLOT
    let gotplt = layout.addr(".got.plt");
    for (i, name) in plt.iter().enumerate() {
        let slot = gotplt + (3 + i as u64) * spec.word_size();
        write_reloc(w, spec, slot, sym_index(syms, name), jump_slot, 0);
    }
}

/// `SHT_RELR`: one address word followed by one bitmap word (bit *i* of the
/// bitmap relocates the word at `addr + i·wordsize`). Real linkers emit this
/// on modern glibc systems, so the parser must decode it.
fn write_relr(w: &mut Writer, spec: &ElfSpec, layout: &Layout) {
    let wide = spec.wide();
    let data = layout.addr(".data");
    w.word(wide, data); // even: relocate this word
    w.word(wide, 0b111); // odd: bitmap — data+1·word and data+2·word
}

/// The PLT: one 16-byte entry per relocated import, behind `PLT0`.
///
/// **The displacements are real**, and they did not used to be: every stub
/// jumped through `[rip + 0]`, an address no import owns, so §4.4.2's thunk
/// scan — which verifies a candidate stub against `ParsedImport::slot_va`
/// before believing it — rejected all of them. The whole committed corpus
/// produced **zero** `Thunk` records, and §3.6's `ImportStub` byte class was
/// unreachable, which no test could see because nothing asserted the corpus
/// covered the class. It does now (`golden_classification.rs`).
fn write_plt(w: &mut Writer, spec: &ElfSpec, layout: &Layout, entries: usize) {
    let x86 = spec.machine == EM_X86_64 || spec.machine == EM_386;
    if !x86 {
        for _ in 0..=entries {
            for _ in 0..4 {
                w.u32(0xd503_201f);
            }
        }
        return;
    }
    let plt = layout.addr(".plt");
    let gotplt = layout.addr(".got.plt");
    let word = spec.word_size();
    for index in 0..=entries {
        let entry_va = plt + index as u64 * 16;
        // PLT0 pushes the link-map word and jumps through the resolver slot;
        // entry `i` jumps through `.got.plt[3 + i - 1]`, which is the slot
        // `.rela.plt` binds to import `i - 1`.
        let slot = if index == 0 {
            gotplt + 2 * word
        } else {
            gotplt + (3 + index as u64 - 1) * word
        };
        if index == 0 {
            // push [rip + gotplt+word]; jmp [rip + gotplt+2*word]; nop
            w.bytes(&[0xff, 0x35]);
            w.u32(rip_disp(spec, gotplt + word, entry_va + 6));
            w.bytes(&[0xff, 0x25]);
            w.u32(rip_disp(spec, slot, entry_va + 12));
            w.bytes(&[0x0f, 0x1f, 0x40, 0x00]);
        } else {
            // endbr64; bnd jmp [rip + slot]; nop padding
            w.bytes(&[0xf3, 0x0f, 0x1e, 0xfa]);
            w.bytes(&[0xf2, 0xff, 0x25]);
            w.u32(rip_disp(spec, slot, entry_va + 11));
            w.bytes(&[0x0f, 0x1f, 0x44, 0x00, 0x00]);
        }
    }
}

/// The 32-bit displacement field of an indirect jump: RIP-relative in 64-bit
/// code, an absolute address in 32-bit code — the two forms §4.4.2's stub scan
/// resolves.
fn rip_disp(spec: &ElfSpec, slot: u64, next_insn_va: u64) -> u32 {
    if spec.class64 {
        (slot as i64 - next_insn_va as i64) as u32
    } else {
        slot as u32
    }
}

fn write_dynamic(
    w: &mut Writer,
    spec: &ElfSpec,
    layout: &Layout,
    vneeds: &[Verneed],
    strings: &StrTab,
) {
    let wide = spec.wide();
    let ent = |tag: i64, val: u64, w: &mut Writer| {
        if wide {
            w.u64(tag as u64);
            w.u64(val);
        } else {
            w.u32(tag as u32);
            w.u32(val as u32);
        }
    };
    for v in vneeds {
        let off = strings.offset(v.file);
        ent(DT_NEEDED, u64::from(off), w);
    }
    for lib in needed_only(spec) {
        let off = strings.offset(lib);
        ent(DT_NEEDED, u64::from(off), w);
    }
    if spec.kind.shared_object() {
        let off = strings.offset("libexeviz.so.1");
        ent(DT_SONAME, u64::from(off), w);
    }
    ent(DT_INIT, layout.addr(".init"), w);
    ent(DT_FINI, layout.addr(".fini"), w);
    ent(DT_INIT_ARRAY, layout.addr(".init_array"), w);
    ent(DT_INIT_ARRAYSZ, layout.get(".init_array").size, w);
    ent(DT_FINI_ARRAY, layout.addr(".fini_array"), w);
    ent(DT_FINI_ARRAYSZ, layout.get(".fini_array").size, w);
    ent(DT_STRTAB, layout.addr(".dynstr"), w);
    ent(DT_SYMTAB, layout.addr(".dynsym"), w);
    ent(DT_STRSZ, layout.get(".dynstr").size, w);
    ent(DT_SYMENT, spec.sym_size(), w);
    let (rel_name, plt_name) = if spec.rela() {
        (".rela.dyn", ".rela.plt")
    } else {
        (".rel.dyn", ".rel.plt")
    };
    let rel = layout.get(rel_name);
    if spec.rela() {
        ent(DT_RELA, rel.addr, w);
        ent(DT_RELASZ, rel.size, w);
        ent(DT_RELAENT, spec.reloc_size(), w);
    } else {
        ent(DT_REL, rel.addr, w);
        ent(DT_RELSZ, rel.size, w);
        ent(DT_RELENT, spec.reloc_size(), w);
    }
    if layout.has(".relr.dyn") {
        let relr = layout.get(".relr.dyn");
        ent(DT_RELR, relr.addr, w);
        ent(DT_RELRSZ, relr.size, w);
        ent(DT_RELRENT, spec.word_size(), w);
    }
    let pltrel = layout.get(plt_name);
    ent(DT_JMPREL, pltrel.addr, w);
    ent(DT_PLTRELSZ, pltrel.size, w);
    ent(
        DT_PLTREL,
        if spec.rela() {
            DT_RELA as u64
        } else {
            DT_REL as u64
        },
        w,
    );
    ent(DT_PLTGOT, layout.addr(".got.plt"), w);
    ent(DT_VERSYM, layout.addr(".gnu.version"), w);
    ent(DT_VERNEED, layout.addr(".gnu.version_r"), w);
    ent(DT_VERNEEDNUM, vneeds.len() as u64, w);
    ent(DT_NULL, 0, w);
}

/// A minimal but well-formed `.eh_frame`: one CIE and the zero terminator.
fn eh_frame_blob(endian: Endian, wide: bool) -> Vec<u8> {
    let mut cie = Vec::new();
    cie.push(1); // version
    cie.extend_from_slice(b"zR\0");
    cie.push(1); // code alignment factor (ULEB)
    cie.push(0x78); // data alignment factor (-8, SLEB)
    cie.push(16); // return address register
    cie.push(1); // augmentation data length
    cie.push(0x1b); // DW_EH_PE_pcrel | sdata4
    cie.push(0x0c); // DW_CFA_def_cfa
    cie.push(7); // register 7
    cie.push(8); // offset 8
    while (cie.len() + 8) % if wide { 8 } else { 4 } != 0 {
        cie.push(0); // DW_CFA_nop padding
    }
    let mut out = Writer::new(endian);
    out.u32(cie.len() as u32 + 4);
    out.u32(0); // CIE id
    out.bytes(&cie);
    out.u32(0); // terminator
    out.finish()
}
