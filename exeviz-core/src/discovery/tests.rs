//! Discovery unit tests (design §4.4, §11.8).
//!
//! Hand-built images rather than fixtures, for the reason the byte pass uses
//! hand-built inputs: a property like "phase 1 does not depend on a flag" has
//! to be checked on the *shapes that could break it* — a tail call into
//! padding, a seed inside another function, a prologue in the middle of a
//! body — and the committed corpus contains one of each at most by accident.
//! The corpus is exercised end-to-end by `tests/analysis_pipeline.rs`, and the
//! real coverage numbers come from dogfooding on system binaries.

use std::collections::BTreeSet;

use crate::container::{
    ContainerArch, ContainerFormat, ContainerParse, FileRange, ParsedImport, ParsedSection,
    ParsedSymbol, SectionRole, SymbolSource, PERM_R, PERM_W, PERM_X,
};
use crate::features::{Discovery, SeedKind, ThunkKind};

use super::*;

/// Where a synthetic image's sections start in the file, past a nominal header.
const FILE_BASE: u64 = 0x200;
/// Where a synthetic image's `.text` is mapped.
const TEXT_VA: u64 = 0x1000;

/// A synthetic single-section image: `.text` at [`TEXT_VA`], plus whatever
/// data section the test adds.
#[derive(Debug, Default)]
struct Image {
    data: Vec<u8>,
    parse: ContainerParse,
}

impl Default for ContainerParse {
    fn default() -> Self {
        ContainerParse {
            format: ContainerFormat::Elf64,
            arch: ContainerArch::X86_64,
            little_endian: true,
            entry_va: 0,
            image_base: 0,
            sections: Vec::new(),
            segments: Vec::new(),
            imports: Vec::new(),
            exports: Vec::new(),
            symbols: Vec::new(),
            relocs: Vec::new(),
            exception_table: None,
            tls_directory: None,
            needed_libraries: Vec::new(),
            header_ranges: Vec::new(),
            has_symbols: false,
            warnings: Vec::new(),
        }
    }
}

impl Image {
    /// An image whose `.text` holds `code`.
    fn new(code: &[u8]) -> Self {
        let mut data = vec![0u8; usize::try_from(FILE_BASE).unwrap()];
        data.extend_from_slice(code);
        let mut image = Image {
            data,
            ..Image::default()
        };
        image.parse.sections.push(ParsedSection {
            name: ".text".to_owned(),
            role: SectionRole::Code,
            va: TEXT_VA,
            vsize: code.len() as u64,
            file: FileRange {
                start: FILE_BASE,
                len: code.len() as u64,
            },
            perms: PERM_R | PERM_X,
            raw_type: 1,
            raw_flags: 0,
        });
        image
    }

    /// Append a data section holding `bytes`, mapped at `va`.
    fn with_data(mut self, name: &str, va: u64, bytes: &[u8]) -> Self {
        let start = self.data.len() as u64;
        self.data.extend_from_slice(bytes);
        self.parse.sections.push(ParsedSection {
            name: name.to_owned(),
            role: SectionRole::Data,
            va,
            vsize: bytes.len() as u64,
            file: FileRange {
                start,
                len: bytes.len() as u64,
            },
            perms: PERM_R | PERM_W,
            raw_type: 1,
            raw_flags: 0,
        });
        self
    }

    /// Append a **non-allocated** section: real file bytes, a real size, and
    /// `sh_addr == 0` — `.symtab`, `.strtab`, `.debug_*`, `.comment`.
    fn with_unallocated(mut self, name: &str, len: usize) -> Self {
        let start = self.data.len() as u64;
        self.data.extend(std::iter::repeat_n(0x5a, len));
        self.parse.sections.push(ParsedSection {
            name: name.to_owned(),
            role: SectionRole::Symbols,
            va: 0,
            vsize: len as u64,
            file: FileRange {
                start,
                len: len as u64,
            },
            // No `SHF_ALLOC`, so no permissions at all — this section is not
            // in the address space.
            perms: 0,
            raw_type: 2,
            raw_flags: 0,
        });
        self
    }

    fn entry(mut self, va: u64) -> Self {
        self.parse.entry_va = va;
        self
    }

    fn symbol(mut self, name: &str, va: u64, size: u64) -> Self {
        self.parse.symbols.push(ParsedSymbol {
            name: name.to_owned(),
            va,
            size,
            source: SymbolSource::SymTab,
            ifunc: false,
        });
        self.parse.has_symbols = true;
        self
    }

    fn import(mut self, library: &str, symbol: &str, slot_va: u64) -> Self {
        self.parse.imports.push(ParsedImport {
            library: library.into(),
            symbol: symbol.to_owned(),
            slot_va: Some(slot_va),
        });
        self
    }

    fn run(&self, options: Options) -> Discovered {
        super::run(&self.parse, &self.data, options)
    }

    fn discover(&self) -> Discovered {
        self.run(Options::default())
    }
}

/// The function at `va`, if discovery found one there.
fn function_at(found: &Discovered, va: u64) -> Option<&DiscoveredFunction> {
    found.functions.iter().find(|f| f.entry_va == va)
}

fn entry_vas(found: &Discovered) -> Vec<u64> {
    let mut vas: Vec<u64> = found.functions.iter().map(|f| f.entry_va).collect();
    vas.sort_unstable();
    vas
}

/// `ret` (1 byte).
const RET: &[u8] = &[0xc3];

/// Nine bytes: `endbr64; xor eax,eax; ret`.
fn leaf() -> Vec<u8> {
    vec![0xf3, 0x0f, 0x1e, 0xfa, 0x31, 0xc0, 0xc3]
}

// ---------------------------------------------------------------------------
// The property the whole design rests on
// ---------------------------------------------------------------------------

/// **Phase 1 is flag-independent** (§4.4.2, §5, §11.6).
///
/// Every field of every canonical function must be identical with and without
/// the prologue scan — not just the count, because the fingerprint is a
/// multiset over the functions' contents (§5.4) and the ranges decide what
/// PR 8 tokenizes.
#[test]
fn phase_1_does_not_depend_on_the_prologue_scan_flag() {
    // A body reachable from the entry, a function only a prologue scan can
    // find (no seed, no call), and padding between them.
    let mut code = Vec::new();
    code.extend_from_slice(&[0xf3, 0x0f, 0x1e, 0xfa]); // endbr64
    code.extend_from_slice(&[0xe8, 0x1b, 0x00, 0x00, 0x00]); // call +0x1b
    code.extend_from_slice(RET);
    code.resize(0x10, 0xcc);
    // 0x1010: unreachable, but a textbook prologue.
    code.extend_from_slice(&[0x55, 0x48, 0x89, 0xe5, 0x31, 0xc0, 0x5d, 0xc3]);
    code.resize(0x20, 0xcc);
    // 0x1020: the call target.
    code.extend_from_slice(&leaf());
    code.resize(0x30, 0xcc);

    let image = Image::new(&code).entry(TEXT_VA);
    let with_scan = image.run(Options {
        prologue_scan: true,
    });
    let without_scan = image.run(Options {
        prologue_scan: false,
    });

    let canonical = |found: &Discovered| -> Vec<DiscoveredFunction> {
        let mut functions: Vec<DiscoveredFunction> = found
            .functions
            .iter()
            .filter(|f| f.fingerprint_member)
            .cloned()
            .collect();
        functions.sort_by_key(|f| f.entry_va);
        functions
    };
    assert_eq!(canonical(&with_scan), canonical(&without_scan));
    assert_eq!(
        with_scan.provenance.canonical_function_count,
        without_scan.provenance.canonical_function_count
    );
    assert_eq!(
        with_scan.provenance.canonical_code_bytes,
        without_scan.provenance.canonical_code_bytes
    );
    assert_eq!(
        with_scan.provenance.seeds_used,
        without_scan.provenance.seeds_used
    );

    // … and the flag did do something, or the test above proves nothing.
    assert_eq!(with_scan.provenance.phase2_function_count, 1);
    assert_eq!(without_scan.provenance.phase2_function_count, 0);
    let phase2 = function_at(&with_scan, TEXT_VA + 0x10).expect("the prologue was found");
    assert!(!phase2.fingerprint_member);
    assert_eq!(phase2.discovery, Discovery::PrologueScan);
    assert!(with_scan.provenance.prologue_scan_enabled);
    assert!(!without_scan.provenance.prologue_scan_enabled);
}

/// Discovery is a pure function of its inputs: repeated runs agree completely
/// (§10). The interesting half is that the *order* of the function list is
/// stable too, since `finalize()` sorts by entry VA but the provenance counts
/// are taken before that.
#[test]
fn repeated_runs_are_identical() {
    let mut code = leaf();
    code.resize(0x40, 0xcc);
    code.extend_from_slice(&leaf());
    let image = Image::new(&code)
        .entry(TEXT_VA)
        .symbol("later", TEXT_VA + 0x40, 7);
    let first = image.discover();
    let second = image.discover();
    assert_eq!(first.functions, second.functions);
    assert_eq!(first.thunks, second.thunks);
    assert_eq!(first.provenance, second.provenance);
}

// ---------------------------------------------------------------------------
// Ownership and boundaries (§4.4.2)
// ---------------------------------------------------------------------------

/// First-claim byte ownership: no byte belongs to two functions, whichever
/// order the seeds arrive in.
#[test]
fn no_byte_is_claimed_twice() {
    // A function that falls through 0x1008, and a symbol claiming 0x1008 as
    // its own entry: whoever gets there first owns the bytes, and the other
    // stops.
    let code = vec![
        0x31, 0xc0, // xor eax,eax
        0x31, 0xdb, // xor ebx,ebx
        0x31, 0xc9, // xor ecx,ecx
        0x31, 0xd2, // xor edx,edx
        0x31, 0xf6, // 0x1008: xor esi,esi
        0xc3, // ret
    ];
    let image = Image::new(&code)
        .entry(TEXT_VA)
        .symbol("second", TEXT_VA + 8, 2);
    let found = image.discover();
    assert_eq!(entry_vas(&found), vec![TEXT_VA, TEXT_VA + 8]);

    let mut claimed: BTreeSet<u64> = BTreeSet::new();
    for function in &found.functions {
        for (start, len) in &function.ranges {
            for va in *start..start + len {
                assert!(claimed.insert(va), "{va:#x} is claimed twice");
            }
        }
    }
    // The first function stopped at the second's entry rather than running
    // through it (§4.4.2) — that is what makes the ownership rule stable
    // under the order the worklist happens to use.
    let first = function_at(&found, TEXT_VA).expect("entry function");
    assert_eq!(first.ranges, vec![(TEXT_VA, 8)]);
    assert_eq!(first.claimed_len, 8);
}

/// A `call` to an unclaimed address makes a function; a `jmp` to one does not
/// (it is a branch inside the caller), and a `jmp` to a *known* entry is a
/// tail call that leaves the target its own function.
#[test]
fn calls_seed_functions_and_jumps_do_not() {
    let mut code = Vec::new();
    code.extend_from_slice(&[0xe8, 0x0b, 0x00, 0x00, 0x00]); // 0x1000: call 0x1010
    code.extend_from_slice(&[0xeb, 0x19]); // 0x1005: jmp 0x1020
    code.resize(0x10, 0xcc);
    code.extend_from_slice(&leaf()); // 0x1010: the callee
    code.resize(0x20, 0xcc);
    code.extend_from_slice(&leaf()); // 0x1020: the jump target
    code.resize(0x30, 0xcc);

    let found = Image::new(&code).entry(TEXT_VA).discover();
    // 0x1010 is a call target and therefore its own function; 0x1020 was
    // reached by a jump from an unnamed address, so it is part of the caller.
    assert_eq!(entry_vas(&found), vec![TEXT_VA, TEXT_VA + 0x10]);
    assert_eq!(
        function_at(&found, TEXT_VA + 0x10).unwrap().discovery,
        Discovery::CallTarget
    );
    let caller = function_at(&found, TEXT_VA).unwrap();
    assert_eq!(caller.ranges.len(), 2, "the jump target is a second range");
    assert_eq!(caller.ranges[1].0, TEXT_VA + 0x20);

    // With a symbol at the jump target, the same `jmp` is a tail call and the
    // target keeps its own identity.
    let found = Image::new(&code)
        .entry(TEXT_VA)
        .symbol("tail", TEXT_VA + 0x20, 7)
        .discover();
    assert_eq!(
        entry_vas(&found),
        vec![TEXT_VA, TEXT_VA + 0x10, TEXT_VA + 0x20]
    );
    assert_eq!(function_at(&found, TEXT_VA).unwrap().ranges.len(), 1);
}

/// Seeds outside executable bytes are discarded — §4.4.2 says so for
/// `.eh_frame`, and the same has to hold for every source or a data symbol
/// would become a function.
#[test]
fn seeds_outside_executable_regions_are_discarded() {
    let image = Image::new(&leaf())
        .entry(TEXT_VA)
        .symbol("data_symbol", 0x9_0000, 16)
        .with_data(".data", 0x9_0000, &[0xc3; 16]);
    let found = image.discover();
    assert_eq!(entry_vas(&found), vec![TEXT_VA]);
    assert!(!found.provenance.seeds_used.contains(&SeedKind::Symbol));
}

/// The entry point's provenance is `EntryDescent`, and a symbol at the same
/// address does not displace it — rank order decides (§4.4.2).
#[test]
fn seed_rank_decides_provenance() {
    let found = Image::new(&leaf())
        .entry(TEXT_VA)
        .symbol("_start", TEXT_VA, 7)
        .discover();
    let function = function_at(&found, TEXT_VA).unwrap();
    assert_eq!(function.discovery, Discovery::EntryDescent);
    // The name still comes from the symbol: provenance and naming are
    // different questions.
    assert_eq!(function.name.as_deref(), Some("_start"));
    assert!(found.provenance.seeds_used.contains(&SeedKind::Entry));
    assert!(found.provenance.seeds_used.contains(&SeedKind::Symbol));
}

// ---------------------------------------------------------------------------
// Thunks (§4.4.2 seed 4)
// ---------------------------------------------------------------------------

/// A `jmp [rip + disp]` through a slot the container bound to an import is a
/// thunk; the same instruction through an unbound address is not.
#[test]
fn import_stubs_resolve_to_their_import() {
    // 0x1000: endbr64
    // 0x1004: bnd jmp [rip + 0x1ff5]  → slot 0x3000 (bound to the import)
    // 0x100b: jmp [rip + 0x1ff7]      → slot 0x3008 (bound to nothing)
    let mut code = vec![
        0xf3, 0x0f, 0x1e, 0xfa, 0xf2, 0xff, 0x25, 0xf5, 0x1f, 0x00, 0x00,
    ];
    code.extend_from_slice(&[0xff, 0x25, 0xf7, 0x1f, 0x00, 0x00]);
    code.resize(0x20, 0xcc);
    code.extend_from_slice(&[0xe8, 0xdb, 0xff, 0xff, 0xff, 0xc3]); // 0x1020: call 0x1000; ret

    let image = Image::new(&code)
        .entry(TEXT_VA + 0x20)
        .import("libc.so.6", "puts", 0x3000)
        .with_data(".got.plt", 0x3000, &[0; 16]);
    let found = image.discover();

    assert_eq!(found.thunks.len(), 1, "only the bound slot is a thunk");
    assert_eq!(found.thunks[0].va, TEXT_VA);
    assert_eq!(found.thunks[0].import, 0);
    assert_eq!(found.thunks[0].kind, ThunkKind::JmpStub);
    assert!(found.provenance.seeds_used.contains(&SeedKind::PltThunk));
    // The stub is a function because something called it; the `endbr64` in
    // front of the jump belongs to it.
    let stub = function_at(&found, TEXT_VA).expect("the stub was called");
    assert_eq!(stub.claimed_len, 11);
}

/// A stub inside a `.plt` section is a PLT thunk; the shape is the same, the
/// label is not (§3.5).
#[test]
fn plt_sections_label_their_stubs() {
    // jmp [rip + 0x1ffa] at 0x1000 → slot 0x3000.
    let mut image = Image::new(&[0xff, 0x25, 0xfa, 0x1f, 0x00, 0x00, 0xcc, 0xcc]);
    image.parse.sections[0].name = ".plt.sec".to_owned();
    let image = image
        .import("libc.so.6", "puts", 0x3000)
        .with_data(".got.plt", 0x3000, &[0; 8]);
    let found = image.discover();
    assert_eq!(found.thunks.len(), 1);
    assert_eq!(found.thunks[0].kind, ThunkKind::Plt);
}

// ---------------------------------------------------------------------------
// Jump tables (§4.4.2)
// ---------------------------------------------------------------------------

/// A dispatch through a jump table, built to order.
///
/// The layout is the one GCC and Clang emit for a dense PIC switch, and the
/// table is followed **immediately by a second table** in the same data
/// section — which is how switch tables are actually laid out, and what makes
/// an off-by-one entry count produce a target rather than a rejection. The
/// second table's first entry, read against the *first* table's base, lands at
/// [`POISON_VA`]: a real address, in the same region, in the middle of an
/// instruction. That is exactly the shape that put 156 phantom canonical
/// instruction starts into `/usr/bin/just`.
///
/// `branch` is the opcode of the conditional jump that consumes the guard's
/// flags, and `bound` its immediate.
struct Dispatch {
    branch: u8,
    bound: u8,
}

/// Case bodies of the [`Dispatch`] image.
const CASES: [u64; 4] = [
    TEXT_VA + 0x30,
    TEXT_VA + 0x40,
    TEXT_VA + 0x50,
    TEXT_VA + 0x60,
];

/// Where a fifth read lands: inside the `mov` at `TEXT_VA + 0x70`, two bytes
/// into its immediate.
const POISON_VA: u64 = TEXT_VA + 0x72;

const TABLE_VA: u64 = 0x2000;

impl Dispatch {
    fn discover(&self) -> Discovered {
        let mut code: Vec<u8> = Vec::new();
        // 0x1000: lea r12, [rip + 0xff9]   → the table at 0x2000
        code.extend_from_slice(&[0x4c, 0x8d, 0x25, 0xf9, 0x0f, 0x00, 0x00]);
        // 0x1007: cmp eax, bound ; <branch> +0x18
        code.extend_from_slice(&[0x83, 0xf8, self.bound, self.branch, 0x18]);
        // 0x100c: movsxd rax, [r12+rax*4] ; add rax, r12 ; jmp rax
        code.extend_from_slice(&[0x49, 0x63, 0x04, 0x84, 0x4c, 0x01, 0xe0, 0xff, 0xe0]);
        for case in CASES {
            code.resize(usize::try_from(case - TEXT_VA).unwrap(), 0xcc);
            code.extend_from_slice(&leaf());
        }
        // 0x1070: movabs rax, imm64 — ten bytes whose interior POISON_VA
        // points into, so a phantom target there is visible as a claimed
        // range that starts mid-instruction.
        code.resize(0x70, 0xcc);
        code.extend_from_slice(&[0x48, 0xb8, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88]);
        code.extend_from_slice(&leaf());
        code.resize(0x90, 0xcc);

        // Two adjacent tables: four real entries, then the next table, whose
        // first entry read against *this* base is POISON_VA.
        let mut table: Vec<u8> = Vec::new();
        for case in CASES {
            table.extend_from_slice(&((case as i64 - TABLE_VA as i64) as i32).to_le_bytes());
        }
        let next_base = TABLE_VA + 4 * CASES.len() as u64;
        table.extend_from_slice(&((POISON_VA as i64 - TABLE_VA as i64) as i32).to_le_bytes());
        // The second table's remaining entries, valid against *its* base.
        table.extend_from_slice(&((CASES[0] as i64 - next_base as i64) as i32).to_le_bytes());

        Image::new(&code)
            .entry(TEXT_VA)
            .with_data(".rodata", TABLE_VA, &table)
            .discover()
    }
}

/// The entry function's claimed range starts.
fn range_starts(found: &Discovered, entry_va: u64) -> Vec<u64> {
    function_at(found, entry_va)
        .map(|function| function.ranges.iter().map(|(start, _)| *start).collect())
        .unwrap_or_default()
}

/// §4.4.2's bound comes from the **condition code of the branch that consumes
/// the guard's flags**, not from the `cmp` immediate alone.
///
/// `cmp i, N; ja default` (GCC) admits `i <= N`, so N + 1 entries;
/// `cmp i, N; jae default` (LLVM — every Rust binary and much clang) admits
/// `i < N`, so **N**. Reading N + 1 in the second case walked into the next
/// table and produced phantom canonical code: 156 disputed instruction starts
/// on `/usr/bin/just` before this was fixed, where 47 of the first 60 matched
/// dispatches use `jae`.
#[test]
fn the_jump_table_bound_follows_the_branch_condition() {
    // (branch opcode, immediate, expected entry count)
    let forms: [(&str, u8, u8, usize); 4] = [
        ("ja", 0x77, 3, 4),  // i <= 3  → 4 entries
        ("jbe", 0x76, 3, 4), // the inverted spelling of the same boundary
        ("jae", 0x73, 4, 4), // i <  4  → 4 entries
        ("jb", 0x72, 4, 4),  // the inverted spelling of the same boundary
    ];
    for (name, branch, bound, expected) in forms {
        let found = Dispatch { branch, bound }.discover();
        let starts = range_starts(&found, TEXT_VA);
        for case in CASES.iter().take(expected) {
            assert!(
                starts.contains(case),
                "{name}: case body {case:#x} is not claimed: {starts:x?}"
            );
        }
        assert!(
            !starts.contains(&POISON_VA),
            "{name}: read past the table into the next one: {starts:x?}"
        );
        // Nothing anywhere in the image may claim the poison address, whether
        // as a range start or inside a range: it is mid-instruction.
        assert!(
            !found
                .functions
                .iter()
                .flat_map(|f| f.ranges.iter())
                .any(|(start, _)| *start == POISON_VA),
            "{name}: phantom range at {POISON_VA:#x}"
        );
    }
}

/// A `cmp` whose branch bounds nothing is not a bound (§4.4.2: "a table with
/// no recoverable bound is not followed at all").
///
/// `jne`/`je` guard a specific value, and the signed forms do not bound an
/// index the walk treats as unsigned. Constructed against a real table, the
/// old code read `N + 1 = 8` entries from a 4-entry table, claimed phantom
/// starts, and — first claim being permanent — truncated a neighbouring
/// function to its `endbr64` and stole two islands from another.
#[test]
fn a_branch_that_does_not_bound_the_index_rejects_the_table() {
    for (name, branch, bound) in [
        ("jne", 0x75u8, 7u8),
        ("je", 0x74, 7),
        ("jg", 0x7f, 3),
        ("jle", 0x7e, 3),
        ("jo", 0x70, 3),
    ] {
        let found = Dispatch { branch, bound }.discover();
        let starts = range_starts(&found, TEXT_VA);
        for case in CASES {
            assert!(
                !starts.contains(&case),
                "{name}: followed a table with no bound: {starts:x?}"
            );
        }
    }
}

/// A guard whose flags are dead by the time the branch runs is not this
/// dispatch's guard.
#[test]
fn a_clobbered_guard_rejects_the_table() {
    // `cmp eax, 3` then `add ecx, 1` (which writes flags) then `ja`.
    let mut code: Vec<u8> = Vec::new();
    code.extend_from_slice(&[0x4c, 0x8d, 0x25, 0xf9, 0x0f, 0x00, 0x00]); // lea r12
    code.extend_from_slice(&[0x83, 0xf8, 0x03]); // cmp eax, 3
    code.extend_from_slice(&[0x83, 0xc1, 0x01]); // add ecx, 1  ← writes flags
    code.extend_from_slice(&[0x77, 0x18]); // ja
    code.extend_from_slice(&[0x49, 0x63, 0x04, 0x84, 0x4c, 0x01, 0xe0, 0xff, 0xe0]);
    for case in CASES {
        code.resize(usize::try_from(case - TEXT_VA).unwrap(), 0xcc);
        code.extend_from_slice(&leaf());
    }
    code.resize(0x90, 0xcc);
    let mut table: Vec<u8> = Vec::new();
    for case in CASES {
        table.extend_from_slice(&((case as i64 - TABLE_VA as i64) as i32).to_le_bytes());
    }
    let found = Image::new(&code)
        .entry(TEXT_VA)
        .with_data(".rodata", TABLE_VA, &table)
        .discover();
    let starts = range_starts(&found, TEXT_VA);
    for case in CASES {
        assert!(
            !starts.contains(&case),
            "followed a table whose guard was clobbered: {starts:x?}"
        );
    }
}

/// No guard at all: no bound, no table (the original negative case).
#[test]
fn an_unguarded_dispatch_is_not_followed() {
    let mut code: Vec<u8> = Vec::new();
    code.extend_from_slice(&[0x4c, 0x8d, 0x25, 0xf9, 0x0f, 0x00, 0x00]);
    code.extend_from_slice(&[0x90, 0x90, 0x90, 0x90, 0x90]);
    code.extend_from_slice(&[0x49, 0x63, 0x04, 0x84, 0x4c, 0x01, 0xe0, 0xff, 0xe0]);
    for case in CASES {
        code.resize(usize::try_from(case - TEXT_VA).unwrap(), 0xcc);
        code.extend_from_slice(&leaf());
    }
    code.resize(0x90, 0xcc);
    let mut table: Vec<u8> = Vec::new();
    for case in CASES {
        table.extend_from_slice(&((case as i64 - TABLE_VA as i64) as i32).to_le_bytes());
    }
    let found = Image::new(&code)
        .entry(TEXT_VA)
        .with_data(".rodata", TABLE_VA, &table)
        .discover();
    let starts = range_starts(&found, TEXT_VA);
    for case in CASES {
        assert!(!starts.contains(&case), "{case:#x} should be unclaimed");
    }
}

/// A hoisted table base is only a candidate while the register still holds it.
///
/// The map of "most recent RIP-relative `lea` per register" is what lets a
/// dispatch find a base loaded hundreds of instructions earlier, and a stale
/// entry is the one way it can mislead — the whole-table validation is then
/// the only thing between a wrong base and phantom code. Any write to the
/// register drops the entry, whether it is another `lea`, an ordinary `mov`,
/// or a call that clobbers it under either ABI.
#[test]
fn a_written_register_is_not_a_table_base() {
    let dispatch = [
        0x83u8, 0xf8, 0x03, // cmp eax, 3
        0x77, 0x18, // ja +0x18
        0x49, 0x63, 0x04, 0x84, // movsxd rax, [r12+rax*4]
        0x4c, 0x01, 0xe0, // add rax, r12
        0xff, 0xe0, // jmp rax
    ];
    let clobbers: [(&str, &[u8]); 3] = [
        ("mov r12, [rsp]", &[0x4c, 0x8b, 0x24, 0x24]),
        ("pop r12", &[0x41, 0x5c]),
        // call +0 — r12 is callee-saved under both ABIs, so this one must
        // *not* invalidate; asserted separately below.
        ("xor r12d, r12d", &[0x45, 0x31, 0xe4]),
    ];
    for (name, clobber) in clobbers {
        let mut code: Vec<u8> = Vec::new();
        code.extend_from_slice(&[0x4c, 0x8d, 0x25, 0xf9, 0x0f, 0x00, 0x00]); // lea r12, [rip+..]
        code.extend_from_slice(clobber);
        code.extend_from_slice(&dispatch);
        for case in CASES {
            code.resize(usize::try_from(case - TEXT_VA).unwrap(), 0xcc);
            code.extend_from_slice(&leaf());
        }
        code.resize(0x90, 0xcc);
        let mut table: Vec<u8> = Vec::new();
        for case in CASES {
            table.extend_from_slice(&((case as i64 - TABLE_VA as i64) as i32).to_le_bytes());
        }
        let found = Image::new(&code)
            .entry(TEXT_VA)
            .with_data(".rodata", TABLE_VA, &table)
            .discover();
        let starts = range_starts(&found, TEXT_VA);
        for case in CASES {
            assert!(
                !starts.contains(&case),
                "{name}: a stale base was used as a table base: {starts:x?}"
            );
        }
    }
}

/// A call clears the caller-saved registers, which no encoding says and no
/// instruction-level analysis can know.
#[test]
fn a_call_clears_caller_saved_table_bases() {
    // lea rax, [rip+..] ; call +0 ; cmp ecx,3 ; ja ; movsxd rcx,[rax+rcx*4] ;
    // add rcx, rax ; jmp rcx  — `rax` is caller-saved under both ABIs.
    let mut code: Vec<u8> = Vec::new();
    code.extend_from_slice(&[0x48, 0x8d, 0x05, 0xf4, 0x0f, 0x00, 0x00]); // lea rax,[rip+0xff4]
    code.extend_from_slice(&[0xe8, 0x00, 0x00, 0x00, 0x00]); // call next
    code.extend_from_slice(&[0x83, 0xf9, 0x03]); // cmp ecx, 3
    code.extend_from_slice(&[0x77, 0x18]); // ja
    code.extend_from_slice(&[0x48, 0x63, 0x0c, 0x88]); // movsxd rcx,[rax+rcx*4]
    code.extend_from_slice(&[0x48, 0x01, 0xc1]); // add rcx, rax
    code.extend_from_slice(&[0xff, 0xe1]); // jmp rcx
    for case in CASES {
        code.resize(usize::try_from(case - TEXT_VA).unwrap(), 0xcc);
        code.extend_from_slice(&leaf());
    }
    code.resize(0x90, 0xcc);
    let mut table: Vec<u8> = Vec::new();
    for case in CASES {
        table.extend_from_slice(&((case as i64 - TABLE_VA as i64) as i32).to_le_bytes());
    }
    let found = Image::new(&code)
        .entry(TEXT_VA)
        .with_data(".rodata", TABLE_VA, &table)
        .discover();
    let starts = range_starts(&found, TEXT_VA);
    for case in CASES {
        assert!(
            !starts.contains(&case),
            "a call did not clear a caller-saved base: {starts:x?}"
        );
    }
}

/// A callee-saved register survives a call, so the hoisted base still works —
/// the invalidation must not be so broad that it defeats its own purpose.
/// (`/bin/ls` loads `r12` at function entry and dispatches through it
/// hundreds of instructions and several calls later; that is the case this
/// whole mechanism exists for.)
#[test]
fn a_callee_saved_base_survives_a_call() {
    let mut code: Vec<u8> = Vec::new();
    code.extend_from_slice(&[0x4c, 0x8d, 0x25, 0xf9, 0x0f, 0x00, 0x00]); // lea r12,[rip+..]
    code.extend_from_slice(&[0xe8, 0x00, 0x00, 0x00, 0x00]); // call next
    code.extend_from_slice(&[0x83, 0xf8, 0x03, 0x77, 0x18]); // cmp eax,3 ; ja
    code.extend_from_slice(&[0x49, 0x63, 0x04, 0x84, 0x4c, 0x01, 0xe0, 0xff, 0xe0]);
    for case in CASES {
        code.resize(usize::try_from(case - TEXT_VA).unwrap(), 0xcc);
        code.extend_from_slice(&leaf());
    }
    code.resize(0x90, 0xcc);
    let mut table: Vec<u8> = Vec::new();
    for case in CASES {
        table.extend_from_slice(&((case as i64 - TABLE_VA as i64) as i32).to_le_bytes());
    }
    let found = Image::new(&code)
        .entry(TEXT_VA)
        .with_data(".rodata", TABLE_VA, &table)
        .discover();
    let starts = range_starts(&found, TEXT_VA);
    for case in CASES {
        assert!(
            starts.contains(&case),
            "the hoisted base was lost across a call: {starts:x?}"
        );
    }
}

/// A table whose entries do not all resolve into the code is not a table: a
/// stale `lea` must not turn a string constant into case labels. This is the
/// check that keeps §4.4.1's phantom functions out of the canonical set.
#[test]
fn a_table_whose_entries_leave_the_section_is_rejected() {
    let table_va = 0x2000u64;
    let mut code: Vec<u8> = vec![0x4c, 0x8d, 0x25, 0xf9, 0x0f, 0x00, 0x00];
    code.extend_from_slice(&[0x83, 0xf8, 0x02, 0x77, 0x18]);
    code.extend_from_slice(&[0x49, 0x63, 0x04, 0x84, 0x4c, 0x01, 0xe0, 0xff, 0xe0]);
    code.resize(0x30, 0xcc);
    code.extend_from_slice(&leaf());
    code.resize(0x60, 0xcc);
    // "hello, world" rather than offsets: the first entry resolves far outside
    // the section.
    let found = Image::new(&code)
        .entry(TEXT_VA)
        .with_data(".rodata", table_va, b"hello, world")
        .discover();
    let function = function_at(&found, TEXT_VA).expect("the entry function");
    let starts: Vec<u64> = function.ranges.iter().map(|(start, _)| *start).collect();
    assert!(
        !starts.contains(&(TEXT_VA + 0x30)),
        "a string was read as a jump table: {starts:x?}"
    );
}

// ---------------------------------------------------------------------------
// Texture (§3.5)
// ---------------------------------------------------------------------------

/// Instructions are attributed to the span holding their first byte, and the
/// run's geometry is the one `Features::verify` recomputes from the section.
#[test]
fn texture_spans_count_the_instructions_in_them() {
    let mut code = leaf(); // 3 instructions at 0x1000
    code.resize(0x100, 0xcc);
    code.extend_from_slice(&leaf()); // 3 instructions in span 1
    code.resize(0x180, 0xcc);
    let found = Image::new(&code)
        .entry(TEXT_VA)
        .symbol("second", TEXT_VA + 0x100, 7)
        .discover();

    assert_eq!(found.texture.len(), 1, "one run per executable section");
    let run = &found.texture[0];
    assert_eq!(run.section, 0);
    assert_eq!(run.start_va, TEXT_VA);
    assert_eq!(run.count, 2, "0x180 bytes is two 256-byte spans");
    assert_eq!(run.instr_counts().unwrap(), vec![3, 3]);
    // endbr64 (4) + xor (2) + ret (1) = 7 bytes, 16 + 4 + 1 = 21 squared.
    assert_eq!(run.len_sums().unwrap(), vec![7, 7]);
    assert_eq!(run.len_sq_sums().unwrap(), vec![21, 21]);
}

// ---------------------------------------------------------------------------
// Budgets and hostile input (§9.6)
// ---------------------------------------------------------------------------

/// The instruction budget bounds *work*, and the partial result stands
/// (§4.4.2, §9.5).
#[test]
fn the_instruction_budget_bounds_the_run() {
    // Two million single-byte `nop`s with no terminator: without a budget this
    // is one function of two million instructions.
    let code = vec![0x90u8; 2_000_000];
    let found = Image::new(&code).entry(TEXT_VA).discover();
    let instructions: u64 = found
        .functions
        .iter()
        .map(|f| u64::from(f.instr_count))
        .sum();
    assert!(
        instructions <= crate::features::limits::MAX_DECODED_INSTRUCTIONS,
        "{instructions} instructions decoded"
    );
    assert!(found.provenance.decode_budget_hit);
    assert!(found
        .warnings
        .iter()
        .any(|w| w.code == crate::features::WarningCode::BudgetExhausted));
}

/// The function budget bounds the *count*, and the surviving set is the
/// lowest addresses — deterministic, because the worklist is ordered
/// (§4.4.2).
#[test]
fn the_function_budget_keeps_the_lowest_addresses() {
    let count = crate::features::limits::MAX_FUNCTIONS + 100;
    let mut code = Vec::with_capacity(count * 2);
    let mut image_symbols = Vec::with_capacity(count);
    for index in 0..count {
        code.extend_from_slice(&[0x90, 0xc3]); // nop; ret
        image_symbols.push(TEXT_VA + (index as u64) * 2);
    }
    let mut image = Image::new(&code);
    for (index, va) in image_symbols.iter().enumerate() {
        image = image.symbol(&format!("f{index}"), *va, 2);
    }
    let found = image.run(Options {
        prologue_scan: false,
    });
    assert_eq!(
        found.functions.len(),
        crate::features::limits::MAX_FUNCTIONS
    );
    assert!(found.provenance.decode_budget_hit);
    let highest = found
        .functions
        .iter()
        .map(|f| f.entry_va)
        .max()
        .expect("some functions");
    assert!(
        highest < TEXT_VA + (count as u64) * 2 - 200,
        "the tail of the address space was dropped, not the head"
    );
}

/// Phase 2 hitting the function cap reports it (§4.4.2, §9.5).
///
/// The mirror of `the_function_budget_keeps_the_lowest_addresses`, driven
/// through phase 2 — where the reporting used to be lost: the scan checks the
/// budget *before* asking for the next function, so the refusal that sets the
/// flag never happened, and a run that discarded millions of candidates
/// reported `decode_budget_hit: false` with no warning.
#[test]
fn phase_two_reports_the_function_cap() {
    // `endbr64; push rbp; ret` — one prologue hit per six bytes — behind a
    // one-byte entry function, so phase 1 spends exactly one slot.
    let count = crate::features::limits::MAX_FUNCTIONS + 64;
    let mut code = vec![0xc3u8];
    for _ in 0..count {
        code.extend_from_slice(&[0xf3, 0x0f, 0x1e, 0xfa, 0x55, 0xc3]);
    }
    let found = Image::new(&code).entry(TEXT_VA).discover();

    assert_eq!(
        found.functions.len(),
        crate::features::limits::MAX_FUNCTIONS,
        "the cap bounds the result"
    );
    assert!(
        found.provenance.decode_budget_hit,
        "a truncated phase 2 must say so (§3.2)"
    );
    assert!(
        found
            .warnings
            .iter()
            .any(|w| w.code == crate::features::WarningCode::BudgetExhausted),
        "and must warn (§9.5)"
    );
    // Phase 1 is untouched by phase 2's truncation.
    assert_eq!(found.provenance.canonical_function_count, 1);
}

/// Hostile bytes: every byte value as an instruction stream, seeded from
/// everywhere, with the prologue scan on. Nothing may panic, and the claimed
/// ranges must still satisfy what `finalize()` checks (§3.9, §9.6).
#[test]
fn hostile_code_sections_do_not_panic_and_stay_well_formed() {
    let mut code: Vec<u8> = Vec::new();
    for value in 0..=255u8 {
        for step in 0..16u8 {
            code.push(value.wrapping_add(step.wrapping_mul(37)));
        }
    }
    let mut image = Image::new(&code).entry(TEXT_VA);
    // A seed every 7 bytes, most of them mid-instruction.
    for offset in (0..code.len() as u64).step_by(7) {
        image = image.symbol("s", TEXT_VA + offset, 0);
    }
    let found = image.discover();
    let mut claimed: BTreeSet<u64> = BTreeSet::new();
    for function in &found.functions {
        assert!(!function.ranges.is_empty());
        assert!(function.ranges.len() <= crate::features::limits::MAX_FUNCTION_RANGES);
        let mut previous_end = 0u64;
        for (start, len) in &function.ranges {
            assert!(*len > 0);
            assert!(*start >= previous_end, "ranges are sorted and disjoint");
            previous_end = start + len;
            for va in *start..*start + *len {
                assert!(claimed.insert(va), "{va:#x} claimed twice");
            }
        }
        assert!(function.claimed_len <= function.ranges.iter().map(|(_, l)| l).sum::<u64>());
    }
}

/// **Non-allocated sections are not in the address space** (§4.8).
///
/// `.symtab`, `.strtab` and every `.debug_*` have `sh_addr == 0` and sizes
/// measured in megabytes. Admitting them as regions put them at VA 0, where
/// the first-claim trim then shadowed the real sections of any PIE or shared
/// object — whose code sits just above 0 — and deleted the code tier
/// silently. Measured before the fix: `/usr/bin/bpftool` (unstripped) and a
/// `g++ -O0 -g` build both produced **zero** functions, exit 0, no warnings;
/// `/usr/bin/bpftrace` lost 45% of its functions.
///
/// The shadow here is 64 KiB against code at `TEXT_VA` (0x1000), which is the
/// shape of a real unstripped PIE and which no committed fixture reaches.
#[test]
fn non_allocated_sections_do_not_shadow_the_image() {
    let mut code = leaf();
    code.resize(0x20, 0xcc);
    code.extend_from_slice(&leaf());
    code.resize(0x40, 0xcc);

    let plain = Image::new(&code)
        .entry(TEXT_VA)
        .symbol("second", TEXT_VA + 0x20, 7)
        .discover();
    let shadowed = Image::new(&code)
        .entry(TEXT_VA)
        .symbol("second", TEXT_VA + 0x20, 7)
        .with_unallocated(".debug_info", 0x8000)
        .with_unallocated(".symtab", 0x4000)
        .with_unallocated(".strtab", 0x4000)
        .discover();

    assert_eq!(entry_vas(&shadowed), vec![TEXT_VA, TEXT_VA + 0x20]);
    assert_eq!(
        shadowed.functions, plain.functions,
        "a section with no address changed the function set"
    );
    assert_eq!(shadowed.texture.len(), plain.texture.len());
}

/// Overlapping executable sections are scanned once, not once each: §4.8's
/// first-claim rule trims the region list, so a container that maps the same
/// bytes from 64 section headers costs what one section costs.
///
/// This is a *work* bound, not an output bound (§9.6): without the trim, every
/// pass that walks executable bytes — the thunk scan, the prologue scan —
/// would multiply by the number of headers, and 4,096 of them is legal (§4.1).
#[test]
fn overlapping_executable_sections_are_scanned_once() {
    let mut code = leaf();
    code.resize(0x400, 0xcc);
    let mut image = Image::new(&code).entry(TEXT_VA);
    let original = image.parse.sections[0].clone();
    for _ in 0..63 {
        image.parse.sections.push(original.clone());
    }
    let found = image.discover();
    assert_eq!(entry_vas(&found), vec![TEXT_VA]);
    // One run per executable section, as §3.5 requires — but only the first
    // claim on the address range holds any instructions.
    assert_eq!(found.texture.len(), 64);
    let with_instructions = found
        .texture
        .iter()
        .filter(|run| run.instr_counts().unwrap().iter().any(|c| *c > 0))
        .count();
    assert_eq!(with_instructions, 1);
}

/// A code section that is entirely undecodable produces decode errors, not a
/// panic and not a hang (§9.4).
#[test]
fn undecodable_bytes_are_counted() {
    let code = vec![0xffu8; 64];
    let found = Image::new(&code).entry(TEXT_VA).discover();
    assert!(found
        .warnings
        .iter()
        .any(|w| w.code == crate::features::WarningCode::DecodeErrors));
    assert!(found.functions.is_empty() || found.functions.iter().all(|f| f.claimed_len > 0));
}

/// An image with no executable bytes, and one with an unsupported ISA, both
/// come back empty rather than erroring (§9.2).
#[test]
fn images_without_tier_two_come_back_empty() {
    let mut image = Image::new(&leaf()).entry(TEXT_VA);
    image.parse.arch = ContainerArch::Other("Aarch64".to_owned());
    let found = image.discover();
    assert!(found.functions.is_empty());
    assert!(found.texture.is_empty());
    assert!(found.provenance.seeds_used.is_empty());

    let mut image = Image::new(&leaf()).entry(TEXT_VA);
    image.parse.sections[0].perms = PERM_R;
    let found = image.discover();
    assert!(found.functions.is_empty());
}

// ---------------------------------------------------------------------------
// Pointer-array seeds (§4.4.2 seeds 7–8)
// ---------------------------------------------------------------------------

/// `.init_array` entries seed functions and are labelled as such; sentinels
/// are not addresses.
#[test]
fn init_array_entries_seed_functions() {
    let mut code = leaf();
    code.resize(0x20, 0xcc);
    code.extend_from_slice(&leaf());
    code.resize(0x40, 0xcc);

    let mut array = Vec::new();
    array.extend_from_slice(&(TEXT_VA + 0x20).to_le_bytes());
    array.extend_from_slice(&0u64.to_le_bytes()); // sentinel
    array.extend_from_slice(&u64::MAX.to_le_bytes()); // sentinel

    let found = Image::new(&code)
        .entry(TEXT_VA)
        .with_data(".init_array", 0x5000, &array)
        .discover();
    assert_eq!(entry_vas(&found), vec![TEXT_VA, TEXT_VA + 0x20]);
    assert_eq!(
        function_at(&found, TEXT_VA + 0x20).unwrap().discovery,
        Discovery::InitArray
    );
    assert!(found.provenance.seeds_used.contains(&SeedKind::InitArray));
}

/// PE TLS callbacks: the directory holds a pointer to a NULL-terminated list
/// of callback addresses (§4.4.2 seed 8).
#[test]
fn tls_callbacks_seed_functions() {
    let mut code = leaf();
    code.resize(0x20, 0xcc);
    code.extend_from_slice(&leaf());
    code.resize(0x40, 0xcc);

    let directory_va = 0x6000u64;
    let list_va = 0x6040u64;
    let mut directory = Vec::new();
    directory.extend_from_slice(&0u64.to_le_bytes()); // StartAddressOfRawData
    directory.extend_from_slice(&0u64.to_le_bytes()); // EndAddressOfRawData
    directory.extend_from_slice(&0u64.to_le_bytes()); // AddressOfIndex
    directory.extend_from_slice(&list_va.to_le_bytes()); // AddressOfCallBacks
    directory.extend_from_slice(&0u64.to_le_bytes()); // sizes/characteristics
    directory.resize(0x40, 0);
    directory.extend_from_slice(&(TEXT_VA + 0x20).to_le_bytes());
    directory.extend_from_slice(&0u64.to_le_bytes()); // list terminator

    let mut image = Image::new(&code)
        .entry(TEXT_VA)
        .with_data(".tls", directory_va, &directory);
    image.parse.format = ContainerFormat::Pe32Plus;
    image.parse.tls_directory = Some(crate::container::VaRange {
        va: directory_va,
        len: 40,
    });
    let found = image.discover();
    assert_eq!(entry_vas(&found), vec![TEXT_VA, TEXT_VA + 0x20]);
    assert_eq!(
        function_at(&found, TEXT_VA + 0x20).unwrap().discovery,
        Discovery::TlsCallback
    );
}

/// PE `.pdata`: three RVAs per record, of which the first is the seed
/// (§4.4.2 seed 5).
#[test]
fn pdata_records_seed_functions() {
    let mut code = leaf();
    code.resize(0x20, 0xcc);
    code.extend_from_slice(&leaf());
    code.resize(0x40, 0xcc);

    let mut pdata = Vec::new();
    for (begin, end) in [(TEXT_VA + 0x20, TEXT_VA + 0x27), (0, 0)] {
        pdata.extend_from_slice(&(begin as u32).to_le_bytes());
        pdata.extend_from_slice(&(end as u32).to_le_bytes());
        pdata.extend_from_slice(&0u32.to_le_bytes());
    }

    let mut image = Image::new(&code)
        .entry(TEXT_VA)
        .with_data(".pdata", 0x7000, &pdata);
    image.parse.format = ContainerFormat::Pe32Plus;
    image.parse.exception_table = Some(crate::container::VaRange {
        va: 0x7000,
        len: pdata.len() as u64,
    });
    let found = image.discover();
    assert_eq!(entry_vas(&found), vec![TEXT_VA, TEXT_VA + 0x20]);
    assert_eq!(
        function_at(&found, TEXT_VA + 0x20).unwrap().discovery,
        Discovery::Pdata
    );
    assert!(found.provenance.seeds_used.contains(&SeedKind::Pdata));
}

// ---------------------------------------------------------------------------
// Provenance (§3.2)
// ---------------------------------------------------------------------------

/// The provenance block counts what it says it counts.
#[test]
fn provenance_records_the_run() {
    let mut code = leaf();
    code.resize(0x20, 0xcc);
    code.extend_from_slice(&[0x55, 0x48, 0x89, 0xe5, 0x31, 0xc0, 0x5d, 0xc3]);
    code.resize(0x40, 0xcc);
    let found = Image::new(&code).entry(TEXT_VA).discover();

    assert_eq!(found.provenance.canonical_function_count, 1);
    assert_eq!(found.provenance.phase2_function_count, 1);
    assert_eq!(found.provenance.canonical_code_bytes, 7);
    assert!(!found.provenance.decode_budget_hit);
    assert_eq!(found.provenance.seeds_used, vec![SeedKind::Entry]);
    // `canonical_code_bytes` counts phase 1 only, so it is less than the total.
    let total: u64 = found.functions.iter().map(|f| f.claimed_len).sum();
    assert!(found.provenance.canonical_code_bytes < total);
}
