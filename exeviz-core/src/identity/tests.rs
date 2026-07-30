//! Identity unit tests (design §5, §11.8).
//!
//! Hand-built images rather than fixtures, for the reason §4.4's tests give:
//! a rule like "a relocated displacement becomes `rel`" has to be checked on
//! the shape that exercises it, and the committed corpus contains a text
//! relocation exactly never. The corpus is exercised end to end by
//! `tests/fingerprint_properties.rs`, which is where §11.6's properties live.
//!
//! The instruction bytes below were assembled by the host toolchain and
//! verified against `objdump -d -M intel`; each carries its disassembly in a
//! comment, because an encoding typo would make a silent test.

use std::collections::BTreeSet;

use crate::container::{
    ContainerParse, FileRange, ParsedImport, ParsedReloc, ParsedSection, SectionRole, PERM_R,
    PERM_W, PERM_X,
};
use crate::discovery::{Discovered, DiscoveredFunction};
use crate::features::{
    ByteFeatures, Container, Discovery, DiscoveryProvenance, FingerprintKind, Thunk, ThunkKind,
    WarningCode,
};

use super::image::Image;
use super::tokens::Context;
use super::*;

/// Where a synthetic image's `.text` is mapped.
const TEXT_VA: u64 = 0x1000;
/// Where its bytes start in the file, past a nominal header.
const FILE_BASE: u64 = 0x200;
/// A canonical function that is *not* the one being normalized.
const OTHER_FUNCTION_VA: u64 = 0x2000;
/// A verified import thunk's stub address.
const THUNK_VA: u64 = 0x3000;
/// A loader-patched import slot.
const SLOT_VA: u64 = 0x4000;
/// An address nothing owns.
const UNKNOWN_VA: u64 = 0x5000;

/// A tiny encoder for the control-flow forms, so the displacements in the
/// tests are computed rather than hand-counted.
#[derive(Debug)]
struct Asm {
    bytes: Vec<u8>,
}

impl Asm {
    fn new() -> Self {
        Asm { bytes: Vec::new() }
    }

    /// The VA of the next instruction.
    fn va(&self) -> u64 {
        TEXT_VA + self.bytes.len() as u64
    }

    fn raw(&mut self, bytes: &[u8]) -> &mut Self {
        self.bytes.extend_from_slice(bytes);
        self
    }

    /// A `rel32`-relative form: `opcode ‖ LE i32 (target − next)`.
    fn relative(&mut self, opcode: &[u8], target: u64) -> &mut Self {
        let next = self.va() + opcode.len() as u64 + 4;
        let displacement = (target as i64 - next as i64) as i32;
        self.raw(opcode).raw(&displacement.to_le_bytes())
    }

    fn call(&mut self, target: u64) -> &mut Self {
        self.relative(&[0xe8], target)
    }

    fn jmp(&mut self, target: u64) -> &mut Self {
        self.relative(&[0xe9], target)
    }

    fn jne(&mut self, target: u64) -> &mut Self {
        self.relative(&[0x0f, 0x85], target)
    }

    /// `call [rip + disp]` / `jmp [rip + disp]` reaching `slot`.
    fn indirect(&mut self, opcode: &[u8], slot: u64) -> &mut Self {
        self.relative(opcode, slot)
    }
}

/// A synthetic single-section image plus the resolution tables §5.2 needs.
#[derive(Debug)]
struct Fixture {
    data: Vec<u8>,
    parse: ContainerParse,
    discovered: Discovered,
    len: u64,
}

impl Fixture {
    /// An image whose `.text` holds `code`, with one canonical function at
    /// [`TEXT_VA`] claiming all of it and a second at [`OTHER_FUNCTION_VA`].
    fn new(code: &[u8]) -> Self {
        let mut data = vec![0u8; usize::try_from(FILE_BASE).expect("small")];
        data.extend_from_slice(code);
        // The other function, the thunk and the slot live past `.text`'s
        // bytes in address space; only `.text` needs to decode.
        let mut parse = ContainerParse {
            sections: vec![ParsedSection {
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
            }],
            ..ContainerParse::default()
        };
        parse.imports.push(ParsedImport {
            library: "libc.so.6".into(),
            symbol: "puts".to_owned(),
            slot_va: Some(SLOT_VA),
        });
        let discovered = Discovered {
            functions: vec![
                function(TEXT_VA, code.len() as u64, true),
                function(OTHER_FUNCTION_VA, 0x10, true),
            ],
            thunks: vec![Thunk {
                va: THUNK_VA,
                import: 0,
                kind: ThunkKind::Plt,
            }],
            thunk_extents: vec![(THUNK_VA, 16)],
            texture: Vec::new(),
            provenance: DiscoveryProvenance::none(),
            warnings: Vec::new(),
        };
        Fixture {
            data,
            parse,
            discovered,
            len: code.len() as u64,
        }
    }

    /// Add a relocation at a virtual address.
    fn with_reloc(mut self, va: u64) -> Self {
        self.parse.relocs.push(ParsedReloc { va, raw_type: 1 });
        self
    }

    /// The §5.2 token of every instruction in `.text`, decoded linearly.
    fn tokens(&self) -> Vec<String> {
        let mut budget = Budget::default();
        let context = Context::build(&self.parse, &self.discovered, &mut budget);
        let mut image = Image::build(&self.parse, &self.data, Bitness::Bits64);
        let ranges = [(TEXT_VA, self.len)];
        let mut out = Vec::new();
        let mut va = TEXT_VA;
        while va < TEXT_VA + self.len {
            let decoded = image.decode(va).expect("mapped");
            let mut token = String::new();
            context.emit(&mut token, &decoded, &ranges);
            out.push(token);
            va = decoded.insn.end_va().expect("no overflow");
        }
        out
    }
}

fn function(entry_va: u64, len: u64, fingerprint_member: bool) -> DiscoveredFunction {
    DiscoveredFunction {
        entry_va,
        ranges: vec![(entry_va, len)],
        exact_ranges: None,
        claimed_len: len,
        name: None,
        instr_count: 0,
        discovery: Discovery::Symbol,
        fingerprint_member,
        table_targets: Vec::new(),
    }
}

/// §5.2's operand rules, on one assembled blob.
///
/// ```text
///  0: 48 89 d8              mov    rax,rbx
///  3: 48 89 d1              mov    rcx,rdx
///  6: 8b 05 34 12 00 00     mov    eax,DWORD PTR [rip+0x1234]
///  c: 64 48 8b 04 25 28 ..  mov    rax,QWORD PTR fs:0x28
/// 15: 48 8b 44 cb 10        mov    rax,QWORD PTR [rbx+rcx*8+0x10]
/// 1a: 48 8b 84 cb 00 20 ..  mov    rax,QWORD PTR [rbx+rcx*8+0x2000]
/// 22: 48 8b 45 f8           mov    rax,QWORD PTR [rbp-0x8]
/// 26: 8a 04 25 50 40 40 00  mov    al,BYTE PTR ds:0x404050
/// 2d: 48 83 c0 05           add    rax,0x5
/// 31: 48 05 2c 01 00 00     add    rax,0x12c
/// 37: 3d 00 00 01 00        cmp    eax,0x10000
/// 3c: 48 ba bc 9a 78 56 ..  movabs rdx,0x123456789abc
/// 46: 55                    push   rbp
/// 47: 66 0f fe c1           paddd  xmm0,xmm1
/// 4b: c5 f4 58 c2           vaddps ymm0,ymm1,ymm2
/// 4f: a4                    movs   BYTE PTR [rdi],BYTE PTR [rsi]
/// 50: f3 a4                 rep movs BYTE PTR [rdi],BYTE PTR [rsi]
/// 52: f0 83 03 01           lock add DWORD PTR [rbx],0x1
/// 56: cd 80                 int    0x80
/// 58: cc                    int3
/// 59: 0f 05                 syscall
/// 5b: f4                    hlt
/// 5c: 90                    nop
/// 5d: c3                    ret
/// ```
const OPERAND_BLOB: &[u8] = &[
    0x48, 0x89, 0xd8, // mov rax, rbx
    0x48, 0x89, 0xd1, // mov rcx, rdx
    0x8b, 0x05, 0x34, 0x12, 0x00, 0x00, // mov eax, [rip+0x1234]
    0x64, 0x48, 0x8b, 0x04, 0x25, 0x28, 0x00, 0x00, 0x00, // mov rax, fs:[0x28]
    0x48, 0x8b, 0x44, 0xcb, 0x10, // mov rax, [rbx+rcx*8+0x10]
    0x48, 0x8b, 0x84, 0xcb, 0x00, 0x20, 0x00, 0x00, // mov rax, [rbx+rcx*8+0x2000]
    0x48, 0x8b, 0x45, 0xf8, // mov rax, [rbp-8]
    0x8a, 0x04, 0x25, 0x50, 0x40, 0x40, 0x00, // mov al, [0x404050]
    0x48, 0x83, 0xc0, 0x05, // add rax, 5
    0x48, 0x05, 0x2c, 0x01, 0x00, 0x00, // add rax, 300
    0x3d, 0x00, 0x00, 0x01, 0x00, // cmp eax, 0x10000
    0x48, 0xba, 0xbc, 0x9a, 0x78, 0x56, 0x34, 0x12, 0x00, 0x00, // movabs rdx, 0x123456789abc
    0x55, // push rbp
    0x66, 0x0f, 0xfe, 0xc1, // paddd xmm0, xmm1
    0xc5, 0xf4, 0x58, 0xc2, // vaddps ymm0, ymm1, ymm2
    0xa4, // movsb
    0xf3, 0xa4, // rep movsb
    0xf0, 0x83, 0x03, 0x01, // lock add dword [rbx], 1
    0xcd, 0x80, // int 0x80
    0xcc, // int3
    0x0f, 0x05, // syscall
    0xf4, // hlt
    0x90, // nop
    0xc3, // ret
];

#[test]
fn operand_tokens_follow_the_token_rules() {
    let tokens = Fixture::new(OPERAND_BLOB).tokens();
    assert_eq!(
        tokens,
        [
            // Register *class*, not identity: the first two are one token.
            "mov gpr64,gpr64",
            "mov gpr64,gpr64",
            // RIP-relative displacement dropped — pure layout.
            "mov gpr32,mem.rip",
            // `fs:` preserved; the TLS offset is small and exact.
            "mov gpr64,mem.fs(-,-,d40)",
            // Scale omitted, displacement exact within ±256 …
            "mov gpr64,mem(gpr64,gpr64,d16)",
            // … and bucketed above it.
            "mov gpr64,mem(gpr64,gpr64,d9_16)",
            "mov gpr64,mem(gpr64,-,d-8)",
            "mov gpr8,mem(-,-,d17_32)",
            "add gpr64,i5",
            "add gpr64,i9_16",
            "cmp gpr32,i17_32",
            "mov gpr64,i33_64",
            "push gpr64",
            "paddd xmm,xmm",
            "vaddps ymm,ymm,ymm",
            "movsb mem.str,mem.str",
            // `rep` is not part of the `iced-x86` mnemonic, so it is not part
            // of the token under NORMALIZATION_VERSION 1 (see the module docs).
            "movsb mem.str,mem.str",
            "add mem(gpr64,-,-),i1",
            "int i-128",
            "int3",
            // A `syscall` is `FlowControl::Call` to iced and is not a call:
            // its callee is the kernel (§4.5.3 makes the same exclusion).
            "syscall",
            "hlt",
            "nop",
            "ret",
        ]
    );
}

/// §5.1's register-renaming invariance, stated as the property rather than as
/// two token strings that happen to match.
#[test]
fn register_renaming_does_not_move_a_token() {
    // mov rax, rbx / add rax, rcx  vs  mov rcx, rdx / add rcx, rsi
    let left = Fixture::new(&[0x48, 0x89, 0xd8, 0x48, 0x01, 0xc8]).tokens();
    let right = Fixture::new(&[0x48, 0x89, 0xd1, 0x48, 0x01, 0xf1]).tokens();
    assert_eq!(left, right);
    assert_eq!(left, ["mov gpr64,gpr64", "add gpr64,gpr64"]);
    // Width is *not* renaming: a 32-bit move is a different token.
    let narrow = Fixture::new(&[0x89, 0xd8, 0x01, 0xc8]).tokens();
    assert_ne!(narrow, left);
}

/// §5.2: a displacement whose encoded bytes a relocation patches is `rel`.
#[test]
fn relocated_displacements_are_replaced() {
    // `mov al, [0x404050]`: the disp32 field starts three bytes in.
    let code = &[0x8a, 0x04, 0x25, 0x50, 0x40, 0x40, 0x00];
    assert_eq!(
        Fixture::new(code).tokens(),
        ["mov gpr8,mem(-,-,d17_32)"],
        "no relocation: the value stands"
    );
    for offset in 3..7 {
        assert_eq!(
            Fixture::new(code).with_reloc(TEXT_VA + offset).tokens(),
            ["mov gpr8,mem(-,-,rel)"],
            "a relocation inside the displacement field, at +{offset}"
        );
    }
    // A relocation that lands on the opcode or past the field is not this
    // displacement's relocation.
    for offset in [0, 1, 2, 7] {
        assert_eq!(
            Fixture::new(code).with_reloc(TEXT_VA + offset).tokens(),
            ["mov gpr8,mem(-,-,d17_32)"],
            "a relocation outside the displacement field, at +{offset}"
        );
    }
}

/// §5.2's call and branch rules, on a blob whose targets are known by
/// construction.
#[test]
fn control_flow_tokens_resolve_their_targets() {
    let mut asm = Asm::new();
    let start = asm.va();
    asm.call(OTHER_FUNCTION_VA) // a known local function
        .call(THUNK_VA) // a verified import thunk
        .call(UNKNOWN_VA) // nothing owns it
        .indirect(&[0xff, 0x15], SLOT_VA) // call [rip + disp] → the IAT/GOT slot
        .raw(&[0xff, 0xd0]) // call rax
        .jne(start) // backward, inside the function
        .raw(&[0x90]) // nop, so the forward target is a real boundary
        .jmp(OTHER_FUNCTION_VA) // tail call to a known function
        .jmp(UNKNOWN_VA) // tail call to nowhere
        .indirect(&[0xff, 0x25], SLOT_VA) // jmp [rip + disp] → a PLT stub body
        .raw(&[0xff, 0xe0]); // jmp rax
    let forward = asm.va() + 6;
    asm.jne(forward).raw(&[0x90, 0xc3]);

    assert_eq!(
        Fixture::new(&asm.bytes).tokens(),
        [
            "call>fn",
            "call>libc.so.6!puts",
            "call>?",
            "call>libc.so.6!puts",
            "call>?",
            "jne<",
            "nop",
            "jmp>fn",
            "j>ext",
            "j>ext",
            // An indirect jump that resolves to nothing keeps its operand
            // form: it is a dispatch, not a tail call.
            "jmp gpr64",
            "jne>",
            "nop",
            "ret",
        ]
    );
}

/// **A conditional branch that leaves the function carries no direction.**
///
/// §5.2 scopes the direction rule to intra-function branches; applying it to a
/// `jcc` whose target is another function encodes `sign(target − va)`, which
/// is where the linker happened to put that function. The regression is
/// asserted the only way that means anything: the *same* branch, to the same
/// callee, with the callee placed above and below the emitting function, must
/// produce the same token.
#[test]
fn a_conditional_branch_out_of_the_function_keeps_no_direction() {
    // `jne` to a canonical function, then `ret`. `OTHER_FUNCTION_VA` is above
    // `.text`; `BELOW_VA` is below it. Neither is inside `ranges`.
    let token_for = |target: u64| {
        let mut asm = Asm::new();
        asm.jne(target).raw(&[0xc3]);
        let mut fixture = Fixture::new(&asm.bytes);
        // Make the target a canonical entry wherever it is.
        fixture.discovered.functions[1] = function(target, 0x10, true);
        fixture.tokens()
    };
    const BELOW_VA: u64 = 0x400;

    assert_eq!(token_for(OTHER_FUNCTION_VA), ["jne>fn", "ret"]);
    assert_eq!(
        token_for(BELOW_VA),
        ["jne>fn", "ret"],
        "the direction of an inter-function branch is the linker's, not the program's"
    );

    // A target no canonical function owns is external, and equally
    // direction-free.
    let external = |target: u64| {
        let mut asm = Asm::new();
        asm.jne(target).raw(&[0xc3]);
        Fixture::new(&asm.bytes).tokens()
    };
    assert_eq!(external(UNKNOWN_VA), ["jne>ext", "ret"]);
    assert_eq!(external(BELOW_VA), ["jne>ext", "ret"]);

    // The condition code survives — it is semantics, not layout — so two
    // branches that differ only in their condition are two tokens.
    let mut asm = Asm::new();
    asm.relative(&[0x0f, 0x84], OTHER_FUNCTION_VA).raw(&[0xc3]); // je
    assert_eq!(Fixture::new(&asm.bytes).tokens(), ["je>fn", "ret"]);

    // …and an *intra*-function conditional still keeps its direction (§5.2),
    // which is what makes the two rules distinguishable at all.
    let mut asm = Asm::new();
    let start = asm.va();
    asm.raw(&[0x90]).jne(start).raw(&[0xc3]);
    assert_eq!(Fixture::new(&asm.bytes).tokens(), ["nop", "jne<", "ret"]);
}

/// The `lib!symbol` token is the **canonical** name — §3.3-capped and escaped
/// — because that is the string the finished sidecar carries (§5.2).
#[test]
fn import_tokens_are_canonical_and_escaped() {
    let mut asm = Asm::new();
    asm.call(THUNK_VA).raw(&[0xc3]);
    let mut fixture = Fixture::new(&asm.bytes);
    // A symbol with a newline in it — legal in `.dynstr`, and the reason
    // §5.2's escape has to be injective — and one past the §3.3 cap.
    fixture.parse.imports[0].symbol = format!("we{}ird", '\n');
    let token = &fixture.tokens()[0];
    assert_eq!(token, "call>libc.so.6!we\\x0aird");
    assert!(!token.contains('\n'), "§5.3 joins tokens with newlines");

    fixture.parse.imports[0].symbol = "z".repeat(400);
    let token = fixture.tokens()[0].clone();
    assert!(token.starts_with("call>libc.so.6!zzz"), "{token}");
    assert!(token.contains("..."), "the §3.3 cap applies: {token}");
    assert!(token.len() < 300, "capped: {token}");
}

/// **The mnemonic spelling is `iced-x86`'s, and it is a frozen token rule.**
///
/// §5.2 says "lowercase iced-x86 mnemonic", so the decoder's generated name
/// table is part of `NORMALIZATION_VERSION` 1 — a dependency upgrade that
/// renames one entry moves fingerprints with no constant in this tree moving.
/// The lockfile pins the version and this pins what the version says, so the
/// upgrade is loud. Twenty-four opcodes across the shapes tokens are built
/// from: plain, prefixed, SSE/AVX, x87, system, and the one whose iced name is
/// not its objdump name.
#[test]
fn mnemonic_spelling_is_pinned() {
    let blob: &[(&[u8], &str)] = &[
        (&[0x48, 0x89, 0xd8], "mov gpr64,gpr64"),
        (&[0x48, 0x01, 0xd8], "add gpr64,gpr64"),
        (&[0x48, 0x29, 0xd8], "sub gpr64,gpr64"),
        (&[0x48, 0x39, 0xd8], "cmp gpr64,gpr64"),
        (&[0x48, 0x85, 0xd8], "test gpr64,gpr64"),
        (&[0x48, 0x31, 0xd8], "xor gpr64,gpr64"),
        (&[0x48, 0x0f, 0xaf, 0xc3], "imul gpr64,gpr64"),
        (&[0x48, 0xf7, 0xf3], "div gpr64"),
        (&[0x48, 0xc1, 0xe0, 0x03], "shl gpr64,i3"),
        (&[0x48, 0x8d, 0x04, 0x1b], "lea gpr64,mem(gpr64,gpr64,-)"),
        (&[0x0f, 0xb6, 0xc3], "movzx gpr32,gpr8"),
        (&[0x48, 0x63, 0xc3], "movsxd gpr64,gpr32"),
        (&[0x55], "push gpr64"),
        (&[0x5d], "pop gpr64"),
        (&[0xc3], "ret"),
        (&[0xc9], "leave"),
        (&[0x90], "nop"),
        (&[0xcc], "int3"),
        (&[0xf4], "hlt"),
        (&[0x0f, 0x05], "syscall"),
        (&[0x0f, 0xa2], "cpuid"),
        (&[0xf3, 0x0f, 0x1e, 0xfa], "endbr64"),
        (&[0x66, 0x0f, 0xfe, 0xc1], "paddd xmm,xmm"),
        (&[0xc5, 0xf4, 0x58, 0xc2], "vaddps ymm,ymm,ymm"),
        (&[0x66, 0x0f, 0x38, 0xdc, 0xc1], "aesenc xmm,xmm"),
        // `emms` is the §14.2 `Other` lane, and objdump agrees on the name.
        (&[0x0f, 0x77], "emms"),
        // iced calls the 32-bit form `movsxd`; a rename here would be silent.
        (&[0xf2, 0x0f, 0x59, 0xe5], "mulsd xmm,xmm"),
    ];
    for (bytes, expected) in blob {
        let tokens = Fixture::new(bytes).tokens();
        assert_eq!(tokens, [*expected], "{bytes:02x?}");
    }
}

/// §5.5's lane salts, pinned. They are derived from a context string, so this
/// is what makes a change to either the string or the derivation loud.
#[test]
fn lane_salts_are_pinned() {
    let salts: Vec<u64> = (0..crate::features::limits::SKETCH_LANES)
        .map(fingerprint::lane_salt)
        .collect();
    assert_eq!(
        salts,
        [
            0x6303_ba99_e899_586c,
            0x5404_48cc_57fe_deda,
            0xb972_de73_4bc7_f972,
            0xb9f0_1aa4_456e_3d41,
            0x5afd_bc39_47b4_d8b0,
            0x5c7f_47f9_d812_181f,
            0x6e4d_faf2_dcfa_1a8f,
            0x346c_e31a_fd49_ef0f,
        ]
    );
    // Distinct lanes, or the eight draws would not be independent.
    let distinct: BTreeSet<u64> = salts.iter().copied().collect();
    assert_eq!(distinct.len(), salts.len());
}

/// The empty canonical set cannot reach the Semantic construction, and the
/// lanes it would produce are the documented `min`-over-nothing value.
#[test]
fn empty_lane_is_the_identity_of_min() {
    assert_eq!(fingerprint::semantic_sketch(&[]), [u64::MAX; 8]);
}

/// §5.4's inputs are a *sorted multiset* and a *canonical import blob*, which
/// is what makes the fingerprint link-order invariant and import-sensitive.
#[test]
fn the_fingerprint_reads_the_multiset_and_the_imports() {
    let container = Container::empty();
    let a = [1u8; 16];
    let b = [2u8; 16];
    let mut budget = Budget::default();
    let mut hash = |members: &[NormHash], container: &Container| {
        fingerprint::semantic_fingerprint(members, container, &mut budget)
    };
    let base = hash(&[a, b], &container);
    // Duplicates are kept: two functions with identical bodies are two
    // functions, and a set would erase the difference.
    assert_ne!(base, hash(&[a, a, b], &container));
    assert_ne!(base, hash(&[a], &container));

    // The import half moves it, through the length-framed blob.
    let mut with_import = Container::empty();
    with_import.imports.push(crate::features::Import {
        index: 0,
        library: "libc.so.6".to_owned(),
        symbol: "puts".to_owned(),
        call_count: 0,
    });
    assert_ne!(base, hash(&[a, b], &with_import));
}

/// §5.6's triggers, each on the shape that fires it.
#[test]
fn byte_only_triggers_are_canonical_only() {
    let code = [0x90u8; 512];
    let fixture = Fixture::new(&code);
    let bytes = crate::bytepass::run(&fixture.data);
    let byte_features = ByteFeatures {
        entropy: bytes.entropy,
        value_curve: bytes.value_curve,
        digram: bytes.digram,
        trigram: bytes.trigram,
        class_map: crate::features::ClassMap::from_runs(&[]),
    };
    let container = Container::empty();

    let identify = |discovered: &Discovered| {
        run(Input {
            parse: &fixture.parse,
            data: &fixture.data,
            discovered,
            container: &container,
            bytes: &byte_features,
        })
    };

    // Trigger 1 — too few canonical functions. The two the fixture carries
    // are below the four §5.6 asks for.
    let mut discovered = Discovered {
        provenance: DiscoveryProvenance {
            canonical_function_count: 2,
            canonical_code_bytes: 512,
            ..DiscoveryProvenance::none()
        },
        ..thin_discovery()
    };
    let thin = identify(&discovered);
    assert_eq!(thin.identity.kind, FingerprintKind::ByteOnly);
    assert!(thin
        .warnings
        .iter()
        .any(|warning| warning.code == WarningCode::FingerprintByteOnly));

    // Trigger 2 — enough functions, but they claim under 2% of the
    // executable bytes.
    discovered.provenance.canonical_function_count = 40;
    discovered.provenance.canonical_code_bytes = 4; // 4 of 512 = 0.78%
    assert_eq!(
        identify(&discovered).identity.kind,
        FingerprintKind::ByteOnly
    );
    discovered.provenance.canonical_code_bytes = 11; // 11 of 512 = 2.1%
    let semantic = identify(&discovered);
    assert_eq!(semantic.identity.kind, FingerprintKind::Semantic);
    assert!(semantic.warnings.is_empty());

    // Trigger 3 — no executable bytes at all: Tier 2 is unavailable, and
    // §4.10 notes the case falls out of the trigger list rather than being
    // special-cased.
    let mut headers_only = Fixture::new(&code);
    headers_only.parse.sections[0].perms = PERM_R | PERM_W;
    let identity = run(Input {
        parse: &headers_only.parse,
        data: &headers_only.data,
        discovered: &discovered,
        container: &container,
        bytes: &byte_features,
    });
    assert_eq!(identity.identity.kind, FingerprintKind::ByteOnly);
}

/// A `Discovered` with no functions, for the trigger tests.
fn thin_discovery() -> Discovered {
    Discovered {
        functions: Vec::new(),
        thunks: Vec::new(),
        thunk_extents: Vec::new(),
        texture: Vec::new(),
        provenance: DiscoveryProvenance::none(),
        warnings: Vec::new(),
    }
}

/// §5.3's hash is over the token stream and nothing else — same tokens, same
/// hash, whatever produced them — and the `'\n'` join separates streams that
/// differ only in where their token boundaries fall.
#[test]
fn the_norm_hash_is_a_function_of_the_token_stream() {
    let hash_of = |tokens: &[&str]| {
        let mut hasher = NormHasher::new();
        for token in tokens {
            hasher.token(token);
        }
        hasher.finish()
    };

    let (bytes, hex) = hash_of(&["mov gpr64,gpr64", "ret"]);
    assert_eq!(hash_of(&["mov gpr64,gpr64", "ret"]), (bytes, hex.clone()));
    // Two tokens are not one token of their concatenation.
    assert_ne!(hash_of(&["mov gpr64,gpr64ret"]).0, bytes);
    assert_ne!(hash_of(&["mov", "gpr64,gpr64", "ret"]).0, bytes);
    // Order is content: this is a *stream*, not a set.
    assert_ne!(hash_of(&["ret", "mov gpr64,gpr64"]).0, bytes);
    // The empty function is not the one-empty-token function.
    assert_ne!(hash_of(&[]).0, hash_of(&[""]).0);
    // **The join is injective only because no token contains a newline**, and
    // that is what `escape_name_for_token` buys (§5.2): the one token that
    // quotes input bytes is the import name, and it is escaped. A token that
    // *did* carry a raw newline would forge a boundary — the property is
    // stated here as the thing that must never be produced, next to the proof
    // in `import_tokens_are_canonical_and_escaped` that it is not.
    assert_eq!(hash_of(&["mov gpr64,gpr64\nret"]).0, bytes);

    assert_eq!(hex.len(), crate::features::limits::NORM_HASH_HEX_LEN);
    assert!(hex.bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert_eq!(
        &bytes[..],
        &crate::features::codec::decode_lower_hex::<16>(&hex).expect("hex")[..]
    );
}

/// Identity is computed over the canonical set, so a phase-2 function moves
/// neither the fingerprint nor the sketch — and neither does the call *into*
/// one, which is the part a resolver that trusted every discovered function
/// would get wrong (§4.4.2, §5.6).
#[test]
fn phase_two_functions_reach_no_identity_input() {
    let mut asm = Asm::new();
    asm.call(UNKNOWN_VA).raw(&[0xc3]);
    let fixture = Fixture::new(&asm.bytes);
    let bytes = crate::bytepass::run(&fixture.data);
    let byte_features = ByteFeatures {
        entropy: bytes.entropy,
        value_curve: bytes.value_curve,
        digram: bytes.digram,
        trigram: bytes.trigram,
        class_map: crate::features::ClassMap::from_runs(&[]),
    };
    let container = Container::empty();
    let provenance = DiscoveryProvenance {
        canonical_function_count: 4,
        canonical_code_bytes: 512,
        ..DiscoveryProvenance::none()
    };

    let without = Discovered {
        functions: vec![function(TEXT_VA, fixture.len, true)],
        provenance: provenance.clone(),
        ..thin_discovery()
    };
    // The same run with phase 2 on: a prologue-scan function at exactly the
    // address the call above names.
    let with = Discovered {
        functions: vec![
            function(TEXT_VA, fixture.len, true),
            function(UNKNOWN_VA, 0x10, false),
        ],
        provenance: DiscoveryProvenance {
            phase2_function_count: 1,
            prologue_scan_enabled: true,
            ..provenance
        },
        ..thin_discovery()
    };

    let identify = |discovered: &Discovered| {
        run(Input {
            parse: &fixture.parse,
            data: &fixture.data,
            discovered,
            container: &container,
            bytes: &byte_features,
        })
    };
    let a = identify(&without);
    let b = identify(&with);
    assert_eq!(a.identity.fingerprint, b.identity.fingerprint);
    assert_eq!(a.identity.sketch, b.identity.sketch);
    // The canonical function's own hash is unmoved: its call still reads
    // `call>?`, because the phase-2 discovery is not a canonical entry.
    assert_eq!(a.norm_hashes[0], b.norm_hashes[0]);
    assert_eq!(b.norm_hashes.len(), 2, "phase 2 still gets a norm_hash");
}
