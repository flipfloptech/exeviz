//! Hand-assembled x86-64 for the code-bearing fixtures (docs/DESIGN.md §11.1).
//!
//! # Why this module exists
//!
//! PR 6's review measured the committed corpus and found what the code tier
//! could not reach: **34 functions, 34 basic blocks, 0 edges, 0 branches, loop
//! depth 0, cyclomatic 1 everywhere**, with 9 of the 16 §14.2 opcode lanes
//! structurally zero — not one conditional branch, `jmp`, `syscall` or `hlt`
//! anywhere. Four §4.5 defects injected into the analyzer on purpose (deleted
//! jump-table edges and leaders, `loop_depth_max` forced to zero, a dropped
//! conditional fall-through, a cyclomatic off-by-one) passed the goldens
//! **three times out of four**, because the corpus contains nothing that
//! exercises them.
//!
//! The generator takes no toolchain (§11.1: reproducible on every CI triple,
//! license-clean, no assembler), so the fix is a few hundred hand-assembled
//! bytes and the tiny two-pass assembler below. Every instruction is written
//! out with its encoding in a comment, and `objdump -d` agreement is checked
//! in the PR summary — an encoding typo would be a silent fixture, which is
//! worse than no fixture.
//!
//! # What the routines cover
//!
//! | routine | what it is there for |
//! |---|---|
//! | [`Routine::Start`] | call edges, an `int3` on a live path, `push`/`leave`/`ret` |
//! | [`Routine::SumLoop`] | a counted loop (back edge ⇒ `loop_depth_max` 1) and a second conditional |
//! | [`Routine::Dispatch`] | the §4.4.2 `lea`/`cmp`/`ja`/`movsxd`/`add`/`jmp` jump table, 4 entries |
//! | [`Routine::NestedLoops`] | two nested counted loops ⇒ `loop_depth_max` 2 |
//! | [`Routine::SyscallExit`] | `syscall`, then `hlt` followed by 16 bytes of `nop` padding |
//! | [`Routine::TailCall`] | a `jmp` tail call and an indirect `call [rip+…]` |
//! | [`Routine::IfElse`] | an **intra-function** `jmp` (§4.5.1's `Flow::Jump` edge) and an empty `if` body (a conditional whose target *is* its fall-through, which is the only shape that reaches `edges.dedup()`) |
//! | [`Routine::Mixed`] | the opcode lanes nothing else reaches: shifts, `imul`/`div`, SIMD int, SIMD float, AES, `cpuid`, a multi-byte `nop` |
//!
//! # Determinism
//!
//! The blob is a pure function of `(order, addresses)`: the assembler resolves
//! labels in one deterministic pass and every displacement is computed, never
//! measured. Two calls with the same arguments produce the same bytes, which
//! is what `cargo test -p exeviz-fixtures` asserts for the corpus as a whole.
//!
//! Nothing here is executed, by exeviz or by anything else (§1.5) — but it is
//! *decodable*, which the old blobs deliberately were not.

/// Where the code-bearing fixtures put their jump table, and what the
/// assembler needs to resolve absolute references.
#[derive(Debug, Clone, Copy)]
pub struct Addrs {
    /// Virtual address of the first byte of `.text`.
    pub text_va: u64,
    /// Virtual address of the 4-entry jump table (in `.rodata`).
    pub table_va: u64,
    /// Virtual address of the **first import's PLT stub** (`.plt + 16`), which
    /// `_start` calls. §5.2's `lib!symbol` call token is the only place
    /// attacker-controlled bytes enter identity, and before this the whole
    /// corpus reached it zero times.
    pub plt_va: u64,
}

/// One routine of the code-bearing `.text`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Routine {
    /// `_start`: calls two routines, and traps on one path.
    Start,
    /// A counted loop plus a second conditional.
    SumLoop,
    /// A four-entry jump table, in the shape §4.4.2 matches.
    Dispatch,
    /// Two nested counted loops.
    NestedLoops,
    /// `syscall`, `hlt`, and the padding after it.
    SyscallExit,
    /// A `jmp` tail call and an indirect call.
    TailCall,
    /// An `if`/`else` over an intra-function `jmp`, and an empty `if` body.
    IfElse,
    /// The opcode classes the rest of the corpus never reaches.
    Mixed,
}

impl Routine {
    /// The symbol name this routine carries in `.symtab`/`.dynsym`.
    pub fn symbol(self) -> &'static str {
        match self {
            Routine::Start => "_start",
            Routine::SumLoop => "sum_loop",
            Routine::Dispatch => "dispatch",
            Routine::NestedLoops => "nested_loops",
            Routine::SyscallExit => "syscall_exit",
            Routine::TailCall => "tail_call",
            Routine::IfElse => "if_else",
            Routine::Mixed => "mixed_ops",
        }
    }
}

/// Link order: the order the routines appear in `.text`.
pub const LINKED: [Routine; 8] = [
    Routine::Start,
    Routine::SumLoop,
    Routine::Dispatch,
    Routine::NestedLoops,
    Routine::SyscallExit,
    Routine::TailCall,
    Routine::IfElse,
    Routine::Mixed,
];

/// The relinked variant's order — the same object files handed to the linker
/// in a different sequence, which is what §11.6's link-order invariance test
/// needs and what no fixture provided before.
pub const RELINKED: [Routine; 8] = [
    Routine::SyscallExit,
    Routine::Dispatch,
    Routine::Mixed,
    Routine::TailCall,
    Routine::Start,
    Routine::IfElse,
    Routine::SumLoop,
    Routine::NestedLoops,
];

/// Entries in [`Routine::Dispatch`]'s jump table.
pub const TABLE_ENTRIES: usize = 4;

/// The assembled `.text` and the offsets of everything named in it.
#[derive(Debug, Clone, Default)]
pub struct Blob {
    /// The bytes.
    pub bytes: Vec<u8>,
    /// `(symbol, offset, length)` for each routine, in emission order.
    pub routines: Vec<(&'static str, u64, u64)>,
    /// Offsets of the jump table's four case labels, in index order — the
    /// values the `.rodata` table holds, relative to the table's own address.
    pub cases: Vec<u64>,
    /// Offset of the **absolute `disp32` field** in [`Routine::Mixed`], which
    /// the ELF builder puts a text relocation over (§5.2's `rel` rule).
    ///
    /// `None` only if the routine that emits it is absent from `order`.
    pub abs_disp: Option<u64>,
}

impl Blob {
    /// Offset of a routine's first byte, or 0 if it is not in this blob.
    #[must_use]
    pub fn offset_of(&self, symbol: &str) -> u64 {
        self.routines
            .iter()
            .find(|(name, _, _)| *name == symbol)
            .map_or(0, |(_, offset, _)| *offset)
    }
}

/// Assemble the code-bearing `.text`.
///
/// `addrs` is `None` during the generator's sizing pass, when no address is
/// known yet: every displacement is then written as zero. Displacements are
/// fixed-width (`rel8`, `rel32`, `disp32`), so the two passes produce
/// identical *lengths* — which is what the sizing pass needs, and what the
/// ELF builder's per-section size assertion checks.
#[must_use]
pub fn text_blob(order: &[Routine], addrs: Option<Addrs>) -> Blob {
    let mut asm = Asm::new(addrs);
    let mut routines = Vec::new();
    for routine in order {
        let start = asm.here();
        // A routine's symbol is also its label, so `call sum_loop` resolves
        // like any other branch whatever order the routines are emitted in.
        asm.label(routine.symbol());
        emit(&mut asm, *routine);
        asm.pad_to_multiple(16, 0xcc); // int3 padding, as a linker leaves it
        routines.push((routine.symbol(), start, asm.here() - start));
    }
    let cases = asm.cases.clone();
    let abs_disp = asm.abs_disp;
    let bytes = asm.finish();
    assert_eq!(cases.len(), TABLE_ENTRIES, "the dispatch table lost a case");
    Blob {
        bytes,
        routines,
        cases,
        abs_disp,
    }
}

fn emit(asm: &mut Asm, routine: Routine) {
    match routine {
        Routine::Start => emit_start(asm),
        Routine::SumLoop => emit_sum_loop(asm),
        Routine::Dispatch => emit_dispatch(asm),
        Routine::NestedLoops => emit_nested_loops(asm),
        Routine::SyscallExit => emit_syscall_exit(asm),
        Routine::TailCall => emit_tail_call(asm),
        Routine::IfElse => emit_if_else(asm),
        Routine::Mixed => emit_mixed(asm),
    }
}

/// ```text
/// _start:
///   endbr64
///   push rbp
///   mov  rbp, rsp
///   mov  eax, 7
///   call sum_loop
///   mov  edi, eax
///   mov  eax, 2
///   call dispatch
///   call puts@plt         ; §5.2's `call>lib!symbol`, through a verified thunk
///   test eax, eax
///   jne  .ok
///   int3                  ; a trap on a live path, not padding
/// .ok:
///   xor  eax, eax
///   leave
///   ret
/// ```
fn emit_start(asm: &mut Asm) {
    asm.db(&[0xf3, 0x0f, 0x1e, 0xfa]); // endbr64
    asm.db(&[0x55]); // push rbp
    asm.db(&[0x48, 0x89, 0xe5]); // mov rbp, rsp
    asm.db(&[0xb8, 0x07, 0x00, 0x00, 0x00]); // mov eax, 7
    asm.call32("sum_loop");
    asm.db(&[0x89, 0xc7]); // mov edi, eax
    asm.db(&[0xb8, 0x02, 0x00, 0x00, 0x00]); // mov eax, 2
    asm.call32("dispatch");
    // A direct call to `puts`'s PLT stub. §4.4.2 seed 4 verifies the stub
    // against `ParsedImport::slot_va`, so §5.2 resolves this to
    // `call>libc.so.6!puts` — the token that carries input bytes into
    // identity, and the one no fixture reached until now.
    asm.call_plt();
    asm.db(&[0x85, 0xc0]); // test eax, eax
    asm.jcc8(0x75, "start.ok"); // jne .ok
    asm.db(&[0xcc]); // int3
    asm.label("start.ok");
    asm.db(&[0x31, 0xc0]); // xor eax, eax
    asm.db(&[0xc9]); // leave
    asm.db(&[0xc3]); // ret
}

/// ```text
/// sum_loop:
///   endbr64
///   xor eax, eax
///   xor ecx, ecx
/// .loop:
///   add eax, ecx
///   inc ecx
///   cmp ecx, 16
///   jb  .loop            ; the back edge: one natural loop, depth 1
///   test eax, eax
///   je  .zero
///   ret
/// .zero:
///   mov eax, 1
///   ret
/// ```
fn emit_sum_loop(asm: &mut Asm) {
    asm.db(&[0xf3, 0x0f, 0x1e, 0xfa]); // endbr64
    asm.db(&[0x31, 0xc0]); // xor eax, eax
    asm.db(&[0x31, 0xc9]); // xor ecx, ecx
    asm.label("sum_loop.loop");
    asm.db(&[0x01, 0xc8]); // add eax, ecx
    asm.db(&[0xff, 0xc1]); // inc ecx
    asm.db(&[0x83, 0xf9, 0x10]); // cmp ecx, 16
    asm.jcc8(0x72, "sum_loop.loop"); // jb .loop
    asm.db(&[0x85, 0xc0]); // test eax, eax
    asm.jcc8(0x74, "sum_loop.zero"); // je .zero
    asm.db(&[0xc3]); // ret
    asm.label("sum_loop.zero");
    asm.db(&[0xb8, 0x01, 0x00, 0x00, 0x00]); // mov eax, 1
    asm.db(&[0xc3]); // ret
}

/// ```text
/// dispatch:
///   endbr64
///   lea    r12, [rip + table]
///   cmp    eax, 3
///   ja     .default
///   movsxd rax, dword ptr [r12 + rax*4]
///   add    rax, r12
///   jmp    rax
/// .case0:  mov eax, 10        ; falls through
/// .case1:  add eax, 20        ; falls through   ← table entries 1 *and* 2
/// .case3:  add eax, 30
///          ret
/// .default: xor eax, eax ; ret
/// ```
///
/// The shape is §4.4.2's, exactly: `ja` (not `jae`), so the guard's immediate
/// is `N` and the table holds `N + 1 = 4` entries, each a 32-bit offset from
/// the table's own address to a case label.
///
/// **The cases fall through into each other on purpose.** A `switch` whose
/// cases each end in `ret` gives every case body a leader for free — the
/// instruction after a `ret` is a leader by §4.5.1's third rule — and then
/// deleting §4.5.1's jump-table leader rule changes nothing, which is exactly
/// what happened when this fixture was first written and the mutation test
/// caught it. A C `switch` without `break`s is ordinary code, and it is the
/// shape in which a case label is a leader *only* because the table says so.
///
/// **Two of the four entries share a body**, which is §4.5.1's own example of
/// why `cfg_edges` counts *distinct* `(block, successor)` pairs: four table
/// entries, three destinations, three edges. `Descent` deduplicates
/// `table_targets` before the CFG stage ever sees them, so this shape pins the
/// property one stage earlier than `edges.dedup()` does — `if_else` pins that
/// one.
fn emit_dispatch(asm: &mut Asm) {
    asm.db(&[0xf3, 0x0f, 0x1e, 0xfa]); // endbr64
    asm.lea_rip_table(&[0x4c, 0x8d, 0x25]); // lea r12, [rip + table]
    asm.db(&[0x83, 0xf8, 0x03]); // cmp eax, 3
    asm.jcc8(0x77, "dispatch.default"); // ja .default
    asm.db(&[0x49, 0x63, 0x04, 0x84]); // movsxd rax, [r12 + rax*4]
    asm.db(&[0x4c, 0x01, 0xe0]); // add rax, r12
    asm.db(&[0xff, 0xe0]); // jmp rax
    asm.case(); // .case0
    asm.db(&[0xb8, 0x0a, 0x00, 0x00, 0x00]); // mov eax, 10
    asm.case(); // .case1 …
    asm.case(); // … and .case2, the same body: two entries, one destination
    asm.db(&[0x83, 0xc0, 0x14]); // add eax, 20
    asm.case(); // .case3
    asm.db(&[0x83, 0xc0, 0x1e]); // add eax, 30
    asm.db(&[0xc3]); // ret
    asm.label("dispatch.default");
    asm.db(&[0x31, 0xc0]); // xor eax, eax
    asm.db(&[0xc3]); // ret
}

/// ```text
/// nested_loops:
///   endbr64
///   xor ecx, ecx
/// .outer:
///   xor edx, edx
/// .inner:
///   inc edx
///   cmp edx, 4
///   jb  .inner
///   inc ecx
///   cmp ecx, 8
///   jb  .outer
///   mov eax, ecx
///   ret
/// ```
fn emit_nested_loops(asm: &mut Asm) {
    asm.db(&[0xf3, 0x0f, 0x1e, 0xfa]); // endbr64
    asm.db(&[0x31, 0xc9]); // xor ecx, ecx
    asm.label("nested.outer");
    asm.db(&[0x31, 0xd2]); // xor edx, edx
    asm.label("nested.inner");
    asm.db(&[0xff, 0xc2]); // inc edx
    asm.db(&[0x83, 0xfa, 0x04]); // cmp edx, 4
    asm.jcc8(0x72, "nested.inner"); // jb .inner
    asm.db(&[0xff, 0xc1]); // inc ecx
    asm.db(&[0x83, 0xf9, 0x08]); // cmp ecx, 8
    asm.jcc8(0x72, "nested.outer"); // jb .outer
    asm.db(&[0x89, 0xc8]); // mov eax, ecx
    asm.db(&[0xc3]); // ret
}

/// ```text
/// syscall_exit:
///   endbr64
///   mov  eax, 60          ; __NR_exit
///   xor  edi, edi
///   syscall
///   hlt                   ; §4.5's `Flow::Trap`: descent stops here …
///   nop ×16               ; … and these are alignment padding, not code
/// ```
///
/// The 16 `nop`s are deliberate on both counts: they are what a linker leaves
/// after a no-return sequence, and 16 identical bytes is exactly §3.6's
/// `PadRun` threshold, so this routine also exercises §4.6 precedence 6 over
/// `CodeUnclaimed`.
fn emit_syscall_exit(asm: &mut Asm) {
    asm.db(&[0xf3, 0x0f, 0x1e, 0xfa]); // endbr64
    asm.db(&[0xb8, 0x3c, 0x00, 0x00, 0x00]); // mov eax, 60
    asm.db(&[0x31, 0xff]); // xor edi, edi
    asm.db(&[0x0f, 0x05]); // syscall
    asm.db(&[0xf4]); // hlt
    asm.db(&[0x90; 16]); // nop padding
}

/// ```text
/// tail_call:
///   endbr64
///   test esi, esi
///   jne  sum_loop              ; a *conditional* branch out of the function
///   test edi, edi
///   je   .indirect
///   jmp  sum_loop              ; a tail call: `jmp` to another function
/// .indirect:
///   call qword ptr [rip + 0]   ; an indirect call through a slot
///   ret
/// ```
///
/// **The `jne sum_loop` is the shape that hid a bug.** §5.2 reduces
/// *intra*-function branches to a direction and inter-function ones to
/// `>fn`/`>ext`; a tokenizer that applies the direction rule to this branch
/// encodes where the linker put `sum_loop` relative to `tail_call`. The whole
/// corpus contained zero conditional branches leaving their function, so the
/// §11.6 link-order property could not see it — while `/usr/bin/bash` has
/// 1,039 of them. This one flips direction between [`LINKED`] (backward:
/// `sum_loop` is at index 1, `tail_call` at 5) and [`RELINKED`] (forward: 6
/// and 3), so the link-order test fails without the fix and passes with it.
fn emit_tail_call(asm: &mut Asm) {
    asm.db(&[0xf3, 0x0f, 0x1e, 0xfa]); // endbr64
    asm.db(&[0x85, 0xf6]); // test esi, esi
    asm.jcc32(0x85, "sum_loop"); // jne sum_loop — out of this function
    asm.db(&[0x85, 0xff]); // test edi, edi
    asm.jcc8(0x74, "tail.indirect"); // je .indirect
    asm.jmp32("sum_loop"); // jmp sum_loop
    asm.label("tail.indirect");
    asm.db(&[0xff, 0x15, 0x00, 0x00, 0x00, 0x00]); // call [rip + 0]
    asm.db(&[0xc3]); // ret
}

/// ```text
/// if_else:
///   endbr64
///   test edi, edi
///   je   .else
///   mov  eax, 1
///   jmp  .end            ; an *intra-function* unconditional jump
/// .else:
///   mov  eax, 2
/// .end:
///   test esi, esi
///   jne  .done           ; …whose target is the next instruction
/// .done:
///   ret
/// ```
///
/// Two §4.5.1 properties that nothing else in the corpus reaches, and that
/// PR 7's reviewer showed could be deleted from the analyzer without moving a
/// single fixture:
///
/// * **`Flow::Jump` inside a function.** `tail_call`'s `jmp` targets *another*
///   function, so it correctly produces no intra-function edge, and
///   `dispatch`'s `jmp rax` is `Flow::IndirectJump` — a different arm. An
///   `if`/`else` where one arm jumps over the other is the commonest CFG shape
///   in compiled code, and the corpus had none.
/// * **Duplicate `(block, successor)` pairs.** §4.5.1 spends a paragraph on
///   `cfg_edges` counting *distinct* pairs, and `blocks.rs` calls
///   `edges.dedup()` to make it so. The only way to produce the same pair
///   twice is a conditional branch whose target is its own fall-through —
///   `if (x) { }` at `-O0`, encoded here as `75 00` — because a jump table's
///   duplicate targets are already deduplicated one stage earlier
///   (`DiscoveredFunction::table_targets`). Without this, removing
///   `edges.dedup()` (making the CFG a multigraph, which §4.5.1 forbids)
///   changes nothing anywhere.
fn emit_if_else(asm: &mut Asm) {
    asm.db(&[0xf3, 0x0f, 0x1e, 0xfa]); // endbr64
    asm.db(&[0x85, 0xff]); // test edi, edi
    asm.jcc8(0x74, "ifelse.else"); // je .else
    asm.db(&[0xb8, 0x01, 0x00, 0x00, 0x00]); // mov eax, 1
    asm.jmp8("ifelse.end"); // jmp .end
    asm.label("ifelse.else");
    asm.db(&[0xb8, 0x02, 0x00, 0x00, 0x00]); // mov eax, 2
    asm.label("ifelse.end");
    asm.db(&[0x85, 0xf6]); // test esi, esi
    asm.jcc8(0x75, "ifelse.done"); // jne .done — the fall-through
    asm.label("ifelse.done");
    asm.db(&[0xc3]); // ret
}

/// The §14.2 lanes nothing else in the corpus reaches.
///
/// ```text
/// mixed_ops:
///   endbr64
///   shl  eax, 3            ; Shift
///   ror  edx, 5            ; Shift
///   imul eax, ecx          ; MulDiv
///   xor  edx, edx
///   div  ecx               ; MulDiv
///   pxor   xmm0, xmm0      ; SimdInt
///   paddd  xmm0, xmm1      ; SimdInt
///   addps  xmm2, xmm3      ; SimdFp
///   mulsd  xmm4, xmm5      ; SimdFp
///   aesenc xmm0, xmm1      ; Crypto
///   cpuid                  ; System
///   emms                   ; Other — the sixteenth lane, and the only one
///                          ;         no ordinary instruction reaches
///   movabs rax, [abs64]    ; an absolute displacement a text relocation
///                          ;   patches — §5.2's `rel` rule, which no other
///                          ;   fixture reaches
///   nop dword ptr [rax]    ; Nop (multi-byte)
///   push rbx ; push rsi ; push rdi ; pop rdi ; pop rsi ; pop rbx
///                          ; Stack — and six *printable* bytes, `SVW_^[`,
///                          ;         which is a §4.7 ASCII run sitting inside
///                          ;         claimed code. §4.6 ranks `Code` (4)
///                          ;         above strings (5); without a fixture
///                          ;         where the two overlap, inverting that
///                          ;         order changes no golden — measured.
///   ret
/// ```
fn emit_mixed(asm: &mut Asm) {
    asm.db(&[0xf3, 0x0f, 0x1e, 0xfa]); // endbr64
    asm.db(&[0xc1, 0xe0, 0x03]); // shl eax, 3
    asm.db(&[0xc1, 0xca, 0x05]); // ror edx, 5
    asm.db(&[0x0f, 0xaf, 0xc1]); // imul eax, ecx
    asm.db(&[0x31, 0xd2]); // xor edx, edx
    asm.db(&[0xf7, 0xf1]); // div ecx
    asm.db(&[0x66, 0x0f, 0xef, 0xc0]); // pxor xmm0, xmm0
    asm.db(&[0x66, 0x0f, 0xfe, 0xc1]); // paddd xmm0, xmm1
    asm.db(&[0x0f, 0x58, 0xd3]); // addps xmm2, xmm3
    asm.db(&[0xf2, 0x0f, 0x59, 0xe5]); // mulsd xmm4, xmm5
    asm.db(&[0x66, 0x0f, 0x38, 0xdc, 0xc1]); // aesenc xmm0, xmm1
    asm.db(&[0x0f, 0xa2]); // cpuid
    asm.db(&[0x0f, 0x77]); // emms — §14.2 lane 15, `Other`
    asm.mov_abs64(); // movabs rax, [rodata] — relocated, see `Asm::mov_abs64`
    asm.db(&[0x0f, 0x1f, 0x00]); // nop dword ptr [rax]
                                 // `SVW_^[` — six printable bytes that are also six instructions.
    asm.db(&[0x53, 0x56, 0x57, 0x5f, 0x5e, 0x5b]);
    asm.db(&[0xc3]); // ret
}

// ---------------------------------------------------------------------------
// The assembler
// ---------------------------------------------------------------------------

/// What a fixup needs patched once the labels are known.
#[derive(Debug, Clone, Copy)]
enum Fix {
    /// One signed byte at `at`, relative to `at + 1`.
    Rel8,
    /// Four signed bytes at `at`, relative to `at + 4`.
    Rel32,
}

#[derive(Debug)]
struct Patch {
    at: usize,
    fix: Fix,
    target: &'static str,
}

/// A two-pass assembler: emit with zero displacements, then resolve labels.
#[derive(Debug)]
struct Asm {
    bytes: Vec<u8>,
    labels: Vec<(&'static str, usize)>,
    patches: Vec<Patch>,
    /// Offsets of the jump table's case labels, in table order.
    cases: Vec<u64>,
    /// Offset of the absolute `disp32` field, once one has been emitted.
    abs_disp: Option<u64>,
    addrs: Option<Addrs>,
}

impl Asm {
    fn new(addrs: Option<Addrs>) -> Self {
        Asm {
            bytes: Vec::new(),
            labels: Vec::new(),
            patches: Vec::new(),
            cases: Vec::new(),
            abs_disp: None,
            addrs,
        }
    }

    fn here(&self) -> u64 {
        self.bytes.len() as u64
    }

    fn db(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    fn label(&mut self, name: &'static str) {
        self.labels.push((name, self.bytes.len()));
    }

    /// Mark the next byte as jump-table case `n`, in table order.
    fn case(&mut self) {
        self.cases.push(self.bytes.len() as u64);
    }

    /// `jcc rel8` with the given opcode.
    fn jcc8(&mut self, opcode: u8, target: &'static str) {
        self.db(&[opcode]);
        self.patches.push(Patch {
            at: self.bytes.len(),
            fix: Fix::Rel8,
            target,
        });
        self.db(&[0x00]);
    }

    /// `call rel32` to a routine's symbol.
    fn call32(&mut self, target: &'static str) {
        self.db(&[0xe8]);
        self.rel32(target);
    }

    /// `jcc rel32` to a routine's symbol — a conditional branch **out of** the
    /// emitting routine.
    ///
    /// `rel32` rather than [`Asm::jcc8`] because the target is another
    /// routine, which is hundreds of bytes away; the width is also what keeps
    /// the sizing and content passes the same length.
    fn jcc32(&mut self, condition: u8, target: &'static str) {
        self.db(&[0x0f, condition]);
        self.rel32(target);
    }

    /// `call rel32` to the first import's PLT stub.
    ///
    /// Resolved against an absolute address rather than a label — the stub is
    /// outside `.text` — exactly like [`Asm::lea_rip_table`], and against zero
    /// during the sizing pass.
    fn call_plt(&mut self) {
        self.db(&[0xe8]);
        let at = self.bytes.len();
        let disp = match self.addrs {
            Some(addrs) => {
                let next = addrs.text_va + at as u64 + 4;
                (addrs.plt_va as i64 - next as i64) as i32
            }
            None => 0,
        };
        self.db(&disp.to_le_bytes());
    }

    /// `movabs rax, [disp64]` — an **absolute** displacement naming `.rodata`,
    /// whose eight encoded bytes the ELF builder covers with a text
    /// relocation.
    ///
    /// This is the corpus's only reach into §5.2's relocation rule
    /// ("displacement values that overlap any relocation → `rel`"), and the
    /// pairing with the rebased fixture is what makes it a *property* rather
    /// than a spelling: `.rodata` sits at `0x4005d0` in the base image and
    /// `0x1400005d0` in the rebased one, so the same instruction's
    /// displacement is 23 bits in one and 33 in the other. §5.2 buckets those
    /// as `d17_32` and `d33_64` — **different tokens** — unless the rule
    /// replaces both with `rel`. So `rebasing_does_not_move_identity` fails
    /// without the rule and passes with it.
    ///
    /// **The 64-bit form is deliberate**, and the 32-bit one it replaced is
    /// why: `mov eax, [disp32]` truncates `0x1400005d0` to `0x400005d0`, which
    /// is still 31 bits and still `d17_32`, so both sides bucketed alike and
    /// the property held whether the rule fired or not. PR 8's reviewer caught
    /// the claim; the fixture is what makes it true. An assembler picks this
    /// encoding on its own once an absolute address exceeds 32 bits, so the
    /// shape is a real one, not a contrivance.
    ///
    /// The offset recorded here is the displacement field's, not the
    /// instruction's: `48 a1 <disp64>` puts it two bytes in.
    fn mov_abs64(&mut self) {
        self.db(&[0x48, 0xa1]); // movabs rax, qword ptr [disp64]
        assert!(self.abs_disp.is_none(), "one relocated displacement, once");
        self.abs_disp = Some(self.bytes.len() as u64);
        let address = self.addrs.map_or(0, |addrs| addrs.table_va);
        self.db(&address.to_le_bytes());
    }

    /// `jmp rel8` to a label inside the current routine.
    fn jmp8(&mut self, target: &'static str) {
        self.db(&[0xeb]);
        self.patches.push(Patch {
            at: self.bytes.len(),
            fix: Fix::Rel8,
            target,
        });
        self.db(&[0x00]);
    }

    /// `jmp rel32` to a routine's symbol.
    fn jmp32(&mut self, target: &'static str) {
        self.db(&[0xe9]);
        self.rel32(target);
    }

    fn rel32(&mut self, target: &'static str) {
        self.patches.push(Patch {
            at: self.bytes.len(),
            fix: Fix::Rel32,
            target,
        });
        self.db(&[0x00, 0x00, 0x00, 0x00]);
    }

    /// `lea reg, [rip + disp32]` pointing at the jump table.
    ///
    /// The table is outside `.text`, so this one is resolved against absolute
    /// addresses rather than against a label — and against zero during the
    /// sizing pass, which is why the displacement is fixed-width.
    fn lea_rip_table(&mut self, opcode: &[u8]) {
        self.db(opcode);
        let at = self.bytes.len();
        let disp = match self.addrs {
            Some(addrs) => {
                let next = addrs.text_va + at as u64 + 4;
                (addrs.table_va as i64 - next as i64) as i32
            }
            None => 0,
        };
        self.db(&disp.to_le_bytes());
    }

    /// Pad with `fill` until the length is a multiple of `align`.
    fn pad_to_multiple(&mut self, align: usize, fill: u8) {
        while self.bytes.len() % align != 0 {
            self.bytes.push(fill);
        }
    }

    /// Resolve every fixup. A reference to a label this blob does not define
    /// is a bug in the fixture, not a runtime condition: the generator panics
    /// rather than emitting a wrong branch, which would be a fixture that
    /// silently tests nothing.
    fn finish(mut self) -> Vec<u8> {
        for patch in &self.patches {
            let target = self
                .labels
                .iter()
                .find(|(name, _)| *name == patch.target)
                .map(|(_, offset)| *offset)
                .unwrap_or_else(|| panic!("undefined label {}", patch.target));
            match patch.fix {
                Fix::Rel8 => {
                    let delta = target as i64 - (patch.at as i64 + 1);
                    let byte = i8::try_from(delta)
                        .unwrap_or_else(|_| panic!("{} is out of rel8 range", patch.target));
                    self.bytes[patch.at] = byte as u8;
                }
                Fix::Rel32 => {
                    let delta = target as i64 - (patch.at as i64 + 4);
                    let word = i32::try_from(delta)
                        .unwrap_or_else(|_| panic!("{} is out of rel32 range", patch.target));
                    self.bytes[patch.at..patch.at + 4].copy_from_slice(&word.to_le_bytes());
                }
            }
        }
        self.bytes
    }
}

/// The `.rodata` jump table: `TABLE_ENTRIES` little-endian `i32`s, each the
/// offset from the table's own address to a case label (§4.4.2).
#[must_use]
pub fn table_bytes(blob: &Blob, addrs: Option<Addrs>) -> Vec<u8> {
    let mut out = Vec::with_capacity(TABLE_ENTRIES * 4);
    for case in &blob.cases {
        let entry = match addrs {
            Some(addrs) => {
                let case_va = addrs.text_va + case;
                (case_va as i64 - addrs.table_va as i64) as i32
            }
            None => 0,
        };
        out.extend_from_slice(&entry.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addrs() -> Addrs {
        Addrs {
            text_va: 0x40_1000,
            table_va: 0x40_3000,
            plt_va: 0x40_0450,
        }
    }

    #[test]
    fn the_blob_is_deterministic_and_size_stable_across_passes() {
        let sized = text_blob(&LINKED, None);
        let written = text_blob(&LINKED, Some(addrs()));
        assert_eq!(
            sized.bytes.len(),
            written.bytes.len(),
            "the sizing pass and the content pass must agree on the length"
        );
        assert_eq!(sized.routines, written.routines);
        assert_eq!(written.bytes, text_blob(&LINKED, Some(addrs())).bytes);
    }

    #[test]
    fn every_routine_is_present_and_aligned() {
        let blob = text_blob(&LINKED, Some(addrs()));
        assert_eq!(blob.routines.len(), LINKED.len());
        for (name, offset, len) in &blob.routines {
            assert_eq!(offset % 16, 0, "{name} is not 16-byte aligned");
            assert!(*len > 0, "{name} is empty");
        }
        assert_eq!(blob.bytes.len() % 16, 0);
    }

    /// The relinked variant holds the same routines at different offsets —
    /// which is the whole point of it (§11.6).
    #[test]
    fn the_relinked_order_moves_every_routine_but_one_set() {
        let linked = text_blob(&LINKED, Some(addrs()));
        let relinked = text_blob(&RELINKED, Some(addrs()));
        assert_eq!(linked.bytes.len(), relinked.bytes.len());
        let mut names: Vec<&str> = linked.routines.iter().map(|(n, _, _)| *n).collect();
        let mut other: Vec<&str> = relinked.routines.iter().map(|(n, _, _)| *n).collect();
        names.sort_unstable();
        other.sort_unstable();
        assert_eq!(names, other, "the same routines, in a different order");
        assert_ne!(linked.bytes, relinked.bytes, "the layout must differ");
    }

    #[test]
    fn the_table_has_four_entries_pointing_into_the_dispatch_routine() {
        let blob = text_blob(&LINKED, Some(addrs()));
        let table = table_bytes(&blob, Some(addrs()));
        assert_eq!(table.len(), TABLE_ENTRIES * 4);
        let (dispatch, len) = blob
            .routines
            .iter()
            .find(|(name, _, _)| *name == "dispatch")
            .map(|(_, offset, len)| (*offset, *len))
            .expect("dispatch is emitted");
        for (index, chunk) in table.chunks_exact(4).enumerate() {
            let entry = i32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
            let target = (addrs().table_va as i64 + i64::from(entry)) as u64;
            let expected = addrs().text_va + blob.cases[index];
            assert_eq!(target, expected, "entry {index}");
            // … and every case is inside the routine that dispatches to it.
            assert!(
                blob.cases[index] >= dispatch && blob.cases[index] < dispatch + len,
                "case {index} is outside `dispatch`"
            );
        }
        // The cases fall through into each other, so they are *not* evenly
        // spaced — the property that makes the leader rule load-bearing.
        let strides: Vec<u64> = blob
            .cases
            .windows(2)
            .map(|pair| pair[1] - pair[0])
            .collect();
        assert!(
            strides.windows(2).any(|pair| pair[0] != pair[1]),
            "the case bodies look uniform: {strides:?}"
        );
    }
}
