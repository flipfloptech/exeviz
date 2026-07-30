//! §5.2's normalization tokenizer — one token string per decoded instruction.
//!
//! The token is what identity is made of, so what it keeps and what it throws
//! away *is* the design (§5.1): everything address-like is stripped or reduced
//! to structure, everything semantic survives. §5.2 fixes the rules; this
//! module fixes the **spelling**, which §5.2 leaves to the implementation and
//! `NORMALIZATION_VERSION` covers from PR 8 onward.
//!
//! # The grammar
//!
//! ```text
//! token    := control | mnemonic (' ' operand (',' operand)*)?
//! control  := "call>fn" | "call>?" | "call>" lib!symbol
//!           | mnemonic ('>' | '<')          -- intra-function branch, by direction
//!           | mnemonic ">fn" | mnemonic ">ext"
//!                                           -- conditional branch out of the function
//!           | "jmp>fn"                      -- tail call to a known local function
//!           | "j>ext"                       -- tail call to an import or external
//! operand  := regclass | memory | immediate | "br" | "farbr"
//! regclass := "gpr8" | "gpr16" | "gpr32" | "gpr64" | "xmm" | "ymm" | "zmm"
//!           | "mmx" | "st" | "seg" | "cr" | "dr" | "kreg" | "reg"
//! memory   := "mem" seg? (".rip" | ".str" | '(' base ',' index ',' disp ')')
//! seg      := ".fs" | ".gs"
//! base     := "-" | regclass          -- scale is omitted entirely (§5.2)
//! index    := "-" | regclass
//! disp     := "-" | "rel" | 'd' signed-decimal | "d9_16" | "d17_32" | "d33_64"
//! immediate:= 'i' signed-decimal | "i9_16" | "i17_32" | "i33_64"
//! ```
//!
//! Four spellings are worth their sentence:
//!
//! * **The `-` placeholders keep the memory body positional.** `mem(gpr64,-,d8)`
//!   and `mem(-,gpr64,d8)` are different addressing modes, and a
//!   comma-separated list of *present* components could not tell them apart.
//! * **Exact values carry their prefix, buckets carry theirs**: `d9` is a
//!   displacement of nine bytes, `d9_16` is the 9–16-bit bucket. The
//!   underscore is what separates the two languages, so no exact value can
//!   spell a bucket.
//! * **An import token always contains `!`**, and `fn`/`?` never do, so
//!   `call>` is unambiguous even for an import library named `fn`. The
//!   branch forms cannot alias either: `jne>` and `jne>fn` are different
//!   strings, and a token is delimited by §5.3's `'\n'`, not by a prefix
//!   match.
//! * **Names are escaped with
//!   [`escape_name_for_token`](crate::features::escape_name_for_token)**, which
//!   is injective *because* it escapes the escape (§5.2). §5.3 joins tokens
//!   with `'\n'` and `.dynstr` permits a newline inside a symbol, so without it
//!   two different token streams would hash alike.
//!
//! # What is deliberately not in a token
//!
//! §5.2 enumerates a token's content, and this implementation emits exactly
//! that list and no more. Three things a reader will look for are therefore
//! absent under `NORMALIZATION_VERSION` 1, each a candidate for version 2
//! rather than an oversight: instruction **prefixes** (`lock`, `rep`) beyond
//! what `iced-x86` folds into the mnemonic, EVEX **masking and broadcast**
//! decorators, and the index **scale**, which §5.2 removes on purpose.
//!
//! # Flag independence (§4.4.2, §5.6)
//!
//! [`Context`] resolves call and jump targets against the **canonical** entry
//! set — phase-1 functions only. Resolving against every discovered function
//! would make a call into a prologue-scan discovery read `call>fn` with phase 2
//! on and `call>?` with it off, which is exactly the coupling two-phase
//! discovery exists to prevent, and it would break §11.6's property test on a
//! binary nobody had thought to try.

use core::fmt::Write as _;
use std::collections::{BTreeMap, BTreeSet};

use iced_x86::{Instruction, Mnemonic, OpKind, Register};

use crate::container::ContainerParse;
use crate::disasm::Flow;
use crate::discovery::Discovered;
use crate::features::{escape_name_for_token, qualified_import_name};

use super::image::Decoded;
use super::Budget;

/// Everything an address is resolved against while tokenizing (§5.2).
///
/// Built once per file. Every map here is a `BTreeMap`/`BTreeSet` or a sorted
/// `Vec`: identity may not depend on iteration order (§10 mechanism 3).
#[derive(Debug)]
pub(super) struct Context {
    /// Canonical (phase-1) function entry addresses — **not** every discovered
    /// function; see the module docs.
    canonical_entries: BTreeSet<u64>,
    /// Thunk stub VA → provisional import index (§4.4.2 seed 4).
    thunks: BTreeMap<u64, u32>,
    /// Import slot VA → provisional import index, for the `-fno-plt` and PE
    /// IAT forms that call straight through the slot.
    slots: BTreeMap<u64, u32>,
    /// Canonical `lib!symbol` per provisional import index, already escaped.
    import_tokens: Vec<String>,
    /// Relocation VAs, ascending — §5.2's displacement rule.
    relocs: Vec<u64>,
}

impl Context {
    /// Build the resolution tables from the container parse and discovery.
    ///
    /// Every loop is charged: the tables are bounded by the parse's own caps
    /// and by §4.4.2's function budget, but "bounded by somebody else's
    /// budget" is how §9.6's bugs get written.
    ///
    /// **The entry loop charges canonical functions only, and that is a
    /// correctness rule rather than a saving.** Charging the phase-2 tail too
    /// would let a run *with* the prologue scan arrive at normalization with
    /// less budget than a run without it, and a budget that binds differently
    /// is a fingerprint that moves with a flag (§4.4.2, §5.6). Everything else
    /// this function charges — thunks, imports, relocations — is phase-1
    /// machinery or container data, so its cost is the same either way. The
    /// uncharged part is the filter's walk over an already-materialized `Vec`
    /// bounded by §4.4.2's 65,536-function cap.
    pub(super) fn build(
        parse: &ContainerParse,
        discovered: &Discovered,
        budget: &mut Budget,
    ) -> Self {
        let mut canonical_entries = BTreeSet::new();
        for function in discovered
            .functions
            .iter()
            .filter(|function| function.fingerprint_member)
        {
            if !budget.step() {
                break;
            }
            canonical_entries.insert(function.entry_va);
        }

        let mut thunks = BTreeMap::new();
        for thunk in &discovered.thunks {
            if !budget.step() {
                break;
            }
            thunks.entry(thunk.va).or_insert(thunk.import);
        }

        let mut slots = BTreeMap::new();
        let mut import_tokens = Vec::with_capacity(parse.imports.len());
        for import in &parse.imports {
            if !budget.step() {
                break;
            }
            let index = u32::try_from(import_tokens.len()).unwrap_or(u32::MAX);
            if let Some(slot) = import.slot_va {
                slots.entry(slot).or_insert(index);
            }
            // §5.2: the *canonical* name — the §3.3 cap applied, exactly the
            // string the finished sidecar carries — escaped for the token
            // stream. One shared rule with `Import::qualified_name`, so the
            // token and the sidecar record cannot come apart.
            import_tokens.push(
                escape_name_for_token(&qualified_import_name(&import.library, &import.symbol))
                    .into_owned(),
            );
        }

        let mut relocs: Vec<u64> = Vec::with_capacity(parse.relocs.len());
        for reloc in &parse.relocs {
            if !budget.step() {
                break;
            }
            relocs.push(reloc.va);
        }
        budget.steps(relocs.len() as u64);
        relocs.sort_unstable();
        relocs.dedup();

        Context {
            canonical_entries,
            thunks,
            slots,
            import_tokens,
            relocs,
        }
    }

    /// Write the §5.2 token for one instruction into `out`, which the caller
    /// clears between instructions (one buffer per file, not one per token).
    ///
    /// `ranges` is the claimed-byte list of the function being normalized —
    /// what makes a branch intra-function.
    pub(super) fn emit(&self, out: &mut String, decoded: &Decoded, ranges: &[(u64, u64)]) {
        let insn = decoded.insn;
        let raw = &decoded.raw;
        let mnemonic = raw.mnemonic();
        match insn.flow {
            // A direct call whose target the earlier stages can name.
            Flow::Call if is_call(mnemonic) => {
                out.push_str("call>");
                match insn.target {
                    Some(target) => self.direct_call_target(out, target),
                    None => out.push('?'),
                }
            }
            // `call [rip + disp]` / `call [iat]`: the slot is the only thing
            // the instruction names, and the container bound it to a symbol.
            Flow::IndirectCall if is_call(mnemonic) => {
                out.push_str("call>");
                match insn
                    .indirect_slot
                    .and_then(|slot| self.import_of_slot(slot))
                {
                    Some(import) => out.push_str(import),
                    None => out.push('?'),
                }
            }
            // §5.2 scopes the direction rule to *intra*-function branches, so
            // a conditional that leaves the function takes the same
            // address-free form the unconditional arm below takes.
            Flow::ConditionalJump => match insn.target {
                Some(target) if claims(ranges, target) => {
                    write_mnemonic(out, mnemonic);
                    out.push(direction(insn.va, target));
                }
                Some(target) => self.conditional_tail(out, mnemonic, target),
                None => self.operands(out, decoded),
            },
            Flow::Jump => match insn.target {
                Some(target) => self.jump(out, decoded, ranges, target),
                None => self.operands(out, decoded),
            },
            // A stub body — `jmp [rip + disp]` is every PLT entry and every
            // PE import thunk — is a tail call to an import (§5.2).
            Flow::IndirectJump
                if insn
                    .indirect_slot
                    .is_some_and(|slot| self.import_of_slot(slot).is_some()) =>
            {
                out.push_str("j>ext");
            }
            _ => self.operands(out, decoded),
        }
    }

    /// §5.2's direct-call resolution, in the order §4.5.3 resolves it: a thunk
    /// first (a stub's address is inside an executable section and could
    /// otherwise read as a local function), then a canonical function, then
    /// nothing.
    fn direct_call_target(&self, out: &mut String, target: u64) {
        if let Some(import) = self
            .thunks
            .get(&target)
            .and_then(|index| self.import(*index))
        {
            out.push_str(import);
        } else if self.canonical_entries.contains(&target) {
            out.push_str("fn");
        } else {
            out.push('?');
        }
    }

    /// A **conditional branch that leaves the function** — the same
    /// inter-function reduction [`Context::jump`] applies, with the condition
    /// kept.
    ///
    /// §5.2 says "*intra-function* conditional/unconditional branches reduce
    /// to mnemonic + direction" and gives inter-function control flow the
    /// address-free `jmp>fn` / `j>ext` forms. Applying the direction rule to a
    /// branch whose target is another function encodes `sign(target − va)` —
    /// the relative placement of two functions the linker orders
    /// independently — which is precisely the layout §5.1 says must not reach
    /// a token. It is not a corner case: `/usr/bin/bash` has 1,039 such
    /// branches and `/usr/bin/gcc` 660, and a relink of two object files in
    /// the other order moved a fingerprint while every instruction byte but
    /// one `rel32` stayed put.
    ///
    /// The mnemonic **stays**, unlike the unconditional `j>ext` form: a
    /// condition code is semantics, not layout, and two tail calls that differ
    /// only in whether they are taken on zero or on carry are two different
    /// programs. `jmp>fn`/`j>ext` are §5.2's literal spellings for the
    /// unconditional case and are left exactly as written.
    fn conditional_tail(&self, out: &mut String, mnemonic: Mnemonic, target: u64) {
        write_mnemonic(out, mnemonic);
        if self.canonical_entries.contains(&target) {
            out.push_str(">fn");
        } else {
            out.push_str(">ext");
        }
    }

    /// §5.2's unconditional-jump rules.
    ///
    /// An intra-function jump keeps its direction and nothing else; a jump out
    /// of the function is a tail call, and the token says only whether the
    /// callee is local or external. "Intra-function" is decided from the
    /// function's own claimed bytes — the same set §4.4.2's descent produced —
    /// rather than from a distance heuristic.
    fn jump(&self, out: &mut String, decoded: &Decoded, ranges: &[(u64, u64)], target: u64) {
        let insn = decoded.insn;
        if claims(ranges, target) {
            write_mnemonic(out, decoded.raw.mnemonic());
            out.push(direction(insn.va, target));
        } else if self.canonical_entries.contains(&target) {
            out.push_str("jmp>fn");
        } else {
            out.push_str("j>ext");
        }
    }

    /// The ordinary form: mnemonic, then one token per operand.
    fn operands(&self, out: &mut String, decoded: &Decoded) {
        let raw = &decoded.raw;
        write_mnemonic(out, raw.mnemonic());
        let count = raw.op_count().min(u32::from(MAX_OPERANDS));
        for index in 0..count {
            out.push(if index == 0 { ' ' } else { ',' });
            self.operand(out, decoded, index);
        }
    }

    /// One operand (§5.2).
    fn operand(&self, out: &mut String, decoded: &Decoded, index: u32) {
        let raw = &decoded.raw;
        match raw.op_kind(index) {
            OpKind::Register => out.push_str(register_class(raw.op_register(index))),
            OpKind::Memory => self.memory(out, decoded),
            // The implicit string-instruction operands (`movs`, `stos`,
            // `scas`, …). Their registers are fixed by the opcode, so the only
            // thing a token can add is the segment override §5.2 preserves.
            OpKind::MemorySegSI
            | OpKind::MemorySegESI
            | OpKind::MemorySegRSI
            | OpKind::MemorySegDI
            | OpKind::MemorySegEDI
            | OpKind::MemorySegRDI
            | OpKind::MemoryESDI
            | OpKind::MemoryESEDI
            | OpKind::MemoryESRDI => {
                out.push_str("mem");
                segment(out, raw);
                out.push_str(".str");
            }
            // Reachable only for a branch this module's control-flow arms did
            // not claim — a far call, or a `Flow` the decoder reports without
            // a target. The address itself never appears (§5.1).
            OpKind::NearBranch16 | OpKind::NearBranch32 | OpKind::NearBranch64 => {
                out.push_str("br");
            }
            OpKind::FarBranch16 | OpKind::FarBranch32 => out.push_str("farbr"),
            _ => immediate(out, raw, index),
        }
    }

    /// A memory operand (§5.2): RIP-relative displacements dropped, `fs:`/`gs:`
    /// preserved, every other segment prefix dropped, scale omitted,
    /// relocation-overlapping displacements replaced.
    fn memory(&self, out: &mut String, decoded: &Decoded) {
        let raw = &decoded.raw;
        out.push_str("mem");
        segment(out, raw);
        if raw.is_ip_rel_memory_operand() {
            // Pure layout: the same instruction in a relinked image names a
            // different displacement and does the same thing.
            out.push_str(".rip");
            return;
        }
        out.push('(');
        out.push_str(base_or_index(raw.memory_base()));
        out.push(',');
        out.push_str(base_or_index(raw.memory_index()));
        out.push(',');
        if self.displacement_is_relocated(decoded) {
            out.push_str("rel");
        } else if raw.memory_displ_size() == 0 {
            out.push('-');
        } else {
            magnitude(out, 'd', displacement_value(raw));
        }
        out.push(')');
    }

    /// Does a relocation patch the bytes of this instruction's displacement
    /// field?
    ///
    /// If it does, the value there is whatever *this* link produced and the
    /// loader will overwrite it, so §5.2 replaces it with `rel`: that is what
    /// makes a token stream invariant under a relocation base change (§5.1).
    ///
    /// A relocation is taken to cover the byte it names. Container tables
    /// record the first byte a fixup patches and that byte is the
    /// displacement field's first, so a wider notion would change no real
    /// answer while inventing a width the parse does not carry.
    ///
    /// **How rare this is, and what covers it.** Fully linked ELF images have
    /// no text relocations: instrumented over the five system binaries in the
    /// dogfooding sweep and every committed fixture, this rule fired **zero**
    /// times in 1,579,963 tokens. A rule frozen with no production evidence is
    /// worth nothing, so the corpus now carries the shape deliberately —
    /// `mixed_ops` in the code-bearing fixtures holds a `movabs rax, [abs64]`
    /// with an `R_X86_64_64` over its displacement, the `-Wl,-z,notext` form.
    /// Three tests fail if the rule stops firing, each checked by disabling it
    /// and watching them go red:
    ///
    /// * `identity::tests::relocated_displacements_are_replaced` — the field
    ///   boundaries, on a hand-built image;
    /// * `golden_analysis` — the per-fixture sidecar hashes and the
    ///   byte-for-byte codegen sidecar, which carry the `norm_hash` the token
    ///   feeds. (`golden_classification` does **not**: it records byte
    ///   classes, string totals and warning codes, none of which a token
    ///   touches. It was checked, and it stays green.)
    /// * §11.6's `rebasing_does_not_move_identity` — and *only* because the
    ///   displacement is **64 bits wide**, so `.rodata` at `0x4005d0` and
    ///   `0x1400005d0` fall in different §5.2 buckets (`d17_32` / `d33_64`).
    ///   At 32 bits the rebased address truncates into the same bucket and the
    ///   property holds whether the rule fires or not, which is exactly what
    ///   it did until PR 8's reviewer measured it.
    ///
    /// `corpus_coverage.rs` asserts the relocation is still in `.text`.
    ///
    /// Scope, since the freeze fixes it: §5.2 states the rule for
    /// *displacements* only, so a relocated **immediate** — the
    /// `mov edi, OFFSET` shape that carries absolute addresses in 32-bit code
    /// — keeps its bucketed value, which is layout-stable at bucket
    /// granularity and moves if a rebase crosses `i9_16` ↔ `i17_32` ↔
    /// `i33_64`. That matches the specification exactly; widening it is a
    /// `NORMALIZATION_VERSION` 2 question.
    fn displacement_is_relocated(&self, decoded: &Decoded) -> bool {
        let Some((start, end)) = decoded.displacement_field else {
            return false;
        };
        let from = self.relocs.partition_point(|va| *va < start);
        self.relocs.get(from).is_some_and(|va| *va < end)
    }

    /// The import a slot address is bound to, if any.
    fn import_of_slot(&self, slot: u64) -> Option<&str> {
        self.slots.get(&slot).and_then(|index| self.import(*index))
    }

    /// The escaped `lib!symbol` token for a provisional import index.
    fn import(&self, index: u32) -> Option<&str> {
        self.import_tokens
            .get(usize::try_from(index).ok()?)
            .map(String::as_str)
    }
}

/// `iced-x86`'s maximum operand count; the loop is bounded by it rather than
/// by trusting `op_count`, which is a table lookup on a decoded `Code`.
const MAX_OPERANDS: u8 = 5;

/// Is this the call family §5.2's call rules are about?
///
/// `syscall`, `sysenter`, `vmcall` and friends are `FlowControl::Call` to
/// `iced-x86` — a statement about the return address, not about a callee this
/// analysis could name — and §4.5.3 already excludes them from the call graph
/// for the same reason. Their token is the ordinary mnemonic form, so `syscall`
/// stays `syscall` instead of collapsing into `call>?`.
///
/// One mnemonic covers the family: `iced-x86` spells the near and far forms
/// alike and distinguishes them by operand kind, so a far call lands here too
/// and resolves to `call>?` — a real call to a place this analysis cannot name.
fn is_call(mnemonic: Mnemonic) -> bool {
    mnemonic == Mnemonic::Call
}

/// `>` forward, `<` backward — §5.2's branch direction, and the only thing an
/// **intra-function** branch token keeps.
///
/// A branch to its own address is backward: it is a one-instruction loop, not
/// a step forward.
///
/// Every caller must have established that the target is inside the emitting
/// function's claimed bytes; direction across a function boundary is layout,
/// not structure (see [`Context::conditional_tail`]).
///
/// One residue is inherent to §5.2's rule rather than to this implementation,
/// and is recorded so a reader does not mistake it for an oversight: a
/// function split across sections — `.text` and `.text.unlikely`, which
/// `/usr/bin/bash` does — has genuinely *intra*-function branches whose
/// direction depends on which section the linker placed first. Removing that
/// would mean not implementing §5.2's direction rule; it is a design-scope
/// note, and a candidate for `NORMALIZATION_VERSION` 2.
fn direction(va: u64, target: u64) -> char {
    if target > va {
        '>'
    } else {
        '<'
    }
}

/// Does the function own the byte at `va`?
fn claims(ranges: &[(u64, u64)], va: u64) -> bool {
    // Ranges are sorted and disjoint (§4.4.5), so the candidate is the last
    // one starting at or below `va`.
    let position = ranges.partition_point(|(start, _)| *start <= va);
    position
        .checked_sub(1)
        .and_then(|index| ranges.get(index))
        .is_some_and(|(start, len)| va >= *start && va - *start < *len)
}

/// The lower-cased `iced-x86` mnemonic (§5.2), written without allocating.
fn write_mnemonic(out: &mut String, mnemonic: Mnemonic) {
    let _ = write!(LowerAscii(out), "{mnemonic:?}");
}

/// A `fmt::Write` adapter that lower-cases ASCII on the way through.
///
/// `Mnemonic`'s `Debug` is the generated name table — `Mov`, `Jne`, `Vpaddd` —
/// so lower-casing it is §5.2's "lowercase iced-x86 mnemonic" with no
/// intermediate `String`. A `to_lowercase()` per instruction is an allocation
/// per instruction, and there are up to 1,048,576 of them (§4.4.2).
struct LowerAscii<'a>(&'a mut String);

impl core::fmt::Write for LowerAscii<'_> {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        for character in text.chars() {
            self.0.push(character.to_ascii_lowercase());
        }
        Ok(())
    }
}

/// §5.2's register *classes* — identity, not identities: `mov rax, rbx` and
/// `mov rcx, rdx` are the same token, which is what makes normalization
/// invariant under non-semantic register renaming (§5.1).
///
/// `reg` is the total fallback for the register kinds outside §5.2's list
/// (bound, tile and test registers). Naming them individually would be adding
/// classes to a frozen list; collapsing them loses a distinction no x86-64
/// compiler output we have measured makes.
fn register_class(register: Register) -> &'static str {
    if register.is_gpr8() {
        "gpr8"
    } else if register.is_gpr16() {
        "gpr16"
    } else if register.is_gpr32() {
        "gpr32"
    } else if register.is_gpr64() {
        "gpr64"
    } else if register.is_xmm() {
        "xmm"
    } else if register.is_ymm() {
        "ymm"
    } else if register.is_zmm() {
        "zmm"
    } else if register.is_mm() {
        "mmx"
    } else if register.is_st() {
        "st"
    } else if register.is_segment_register() {
        "seg"
    } else if register.is_cr() {
        "cr"
    } else if register.is_dr() {
        "dr"
    } else if register.is_k() {
        "kreg"
    } else {
        "reg"
    }
}

/// A memory operand's base or index slot: its register class, or `-` when the
/// addressing mode has none.
fn base_or_index(register: Register) -> &'static str {
    if register == Register::None {
        "-"
    } else {
        register_class(register)
    }
}

/// §5.2's segment rule: `fs:`/`gs:` are semantics (TLS, syscall structures) and
/// survive; every other override is dropped.
fn segment(out: &mut String, raw: &Instruction) {
    match raw.segment_prefix() {
        Register::FS => out.push_str(".fs"),
        Register::GS => out.push_str(".gs"),
        _ => {}
    }
}

/// The displacement as the signed value the address computation adds.
///
/// Sign-extended from the **encoded** width rather than from the decoder's
/// bitness: `iced-x86` widens a `disp8` to 64 bits in 64-bit code but leaves a
/// 32-bit addressing mode's displacement zero-extended, so `[ebp-8]` in a
/// 32-bit image reads as `4294967288` unless the width is honored — which
/// would bucket every negative stack offset in every 32-bit binary as
/// `d33_64`.
fn displacement_value(raw: &Instruction) -> i64 {
    let displacement = raw.memory_displacement64();
    match raw.memory_displ_size() {
        1 => i64::from(displacement as u8 as i8),
        2 => i64::from(displacement as u16 as i16),
        4 => i64::from(displacement as u32 as i32),
        _ => displacement as i64,
    }
}

/// An immediate operand (§5.2), signed as the instruction reads it.
fn immediate(out: &mut String, raw: &Instruction, index: u32) {
    let value = match raw.op_kind(index) {
        OpKind::Immediate8 => i64::from(raw.immediate8() as i8),
        OpKind::Immediate8_2nd => i64::from(raw.immediate8_2nd() as i8),
        OpKind::Immediate16 => i64::from(raw.immediate16() as i16),
        OpKind::Immediate32 => i64::from(raw.immediate32() as i32),
        OpKind::Immediate64 => raw.immediate64() as i64,
        OpKind::Immediate8to16 => i64::from(raw.immediate8to16()),
        OpKind::Immediate8to32 => i64::from(raw.immediate8to32()),
        OpKind::Immediate8to64 => raw.immediate8to64(),
        OpKind::Immediate32to64 => raw.immediate32to64(),
        // Not reachable: every `OpKind` this arm can see is an immediate, and
        // the branch and memory kinds are handled by the caller. Emitting the
        // kind's own name keeps the function total without inventing a value.
        other => {
            let _ = write!(LowerAscii(out), "{other:?}");
            return;
        }
    };
    magnitude(out, 'i', value);
}

/// §5.2's magnitude rule, shared by displacements and immediates: exact within
/// ±256, bucketed by bit width above it.
///
/// Small values carry real semantics — indices, flags, syscall numbers, struct
/// offsets — and large ones are usually addresses or sizes that churn between
/// builds. The bucket drops the sign along with the value, because §5.2's
/// threshold is on the magnitude.
fn magnitude(out: &mut String, prefix: char, value: i64) {
    let magnitude = value.unsigned_abs();
    out.push(prefix);
    if magnitude <= 256 {
        let _ = write!(out, "{value}");
        return;
    }
    // > 256, so at least 9 significant bits.
    let bits = u64::BITS - magnitude.leading_zeros();
    out.push_str(if bits <= 16 {
        "9_16"
    } else if bits <= 32 {
        "17_32"
    } else {
        "33_64"
    });
}
