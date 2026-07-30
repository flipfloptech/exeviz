//! Instruction decoding — the `iced-x86` seam (design §4.4, Key Decision 10).
//!
//! Everything that turns bytes into instructions goes through this module, and
//! it exists to keep three properties in one place.
//!
//! * **Exact lengths.** x86 is variable-length and self-synchronizing only by
//!   luck; a decoder that desynchronizes silently corrupts every consumer
//!   downstream — `CodeTexture` spans (§3.5), CFG leaders (§4.5.1) and the
//!   normalized token stream identity is keyed to (§5.2). `iced-x86` gives the
//!   exact length and the flow-control class of every instruction, which is
//!   the whole reason it is the v1 decoder.
//! * **No panics on hostile input** (§9.6). A decode never allocates, never
//!   indexes unchecked, and never runs past the byte window it was given: an
//!   instruction that would cross the end of the window decodes as invalid
//!   rather than reading the next section's bytes.
//! * **One flow vocabulary.** [`Flow`] is the only classification of control
//!   flow in the crate. Discovery (§4.4) uses it to decide what ends a block;
//!   PR 6's CFG metrics use the same values for leaders and edges, so the two
//!   cannot disagree about what a `jmp` is.
//!
//! # What this module does not decide
//!
//! It reports what an instruction *is*; it does not decide what that means for
//! the function set. Whether a `jmp` is a tail call, whether a call target is
//! worth queueing, and what a decode error costs are §4.4.2's rules, and they
//! live in [`crate::discovery`] where `NORMALIZATION_VERSION` governs them.
//!
//! # Determinism
//!
//! Decoding is a pure function of (bytes, address, bitness): no options are
//! taken from the environment, no CPU feature detection is consulted, and
//! `iced-x86` is a table-driven pure-Rust decoder with no floating point. Two
//! runs on two machines decode the same bytes identically (§10).

use iced_x86::{
    ConstantOffsets, Decoder as IcedDecoder, DecoderOptions, FlowControl, Instruction, Mnemonic,
    Register,
};

use crate::container::ContainerArch;

/// Longest x86 instruction, in bytes (§3.5).
///
/// Also the size of the window a decode needs: `iced-x86` refuses to read past
/// the slice it was given, so a decoder whose window ends mid-instruction
/// reports an invalid instruction rather than a short one.
pub const MAX_INSTRUCTION_LEN: u32 = 15;

/// Decoder width. v1 is x86 and x86-64 only (§1.2); everything else degrades
/// to Tier 1 (§9.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Bitness {
    /// 32-bit x86.
    Bits32,
    /// 64-bit x86-64.
    Bits64,
}

impl Bitness {
    /// The decoder width for a parsed architecture, or `None` when Tier 2 does
    /// not apply (§9.2).
    ///
    /// `Other` covers x32 as well — x86-64 instructions in a 32-bit ELF —
    /// which needs the 64-bit decoder with 32-bit pointers and is out of scope
    /// for v1, so the container parser reports it as `Other` and it lands
    /// here as "no Tier 2".
    #[must_use]
    pub fn for_arch(arch: &ContainerArch) -> Option<Self> {
        match arch {
            ContainerArch::X86 => Some(Bitness::Bits32),
            ContainerArch::X86_64 => Some(Bitness::Bits64),
            ContainerArch::Other(_) => None,
        }
    }

    fn bits(self) -> u32 {
        match self {
            Bitness::Bits32 => 32,
            Bitness::Bits64 => 64,
        }
    }
}

/// What an instruction does to control flow (§4.4.2, §4.5.1).
///
/// The variants are the distinctions the discovery and CFG rules actually
/// make, not `iced-x86`'s full taxonomy: `XBEGIN`/`XABORT`/`XEND` fall under
/// [`Flow::Sequential`] because their transactional targets are not static
/// control flow, and every trap-like instruction is [`Flow::Trap`] because all
/// of them end a block the same way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Flow {
    /// Falls through to the next instruction and nothing else.
    Sequential,
    /// `call rel32` — falls through, and names a callee.
    Call,
    /// `call [mem]` / `call reg` — falls through, callee unknown here.
    IndirectCall,
    /// `jmp rel` — does not fall through, and names a target.
    Jump,
    /// `jmp [mem]` / `jmp reg` — does not fall through, target unknown here.
    IndirectJump,
    /// `jcc rel` / `loop` / `jrcxz` — falls through *and* names a target.
    ConditionalJump,
    /// `ret`, `iret`, `retf`: does not fall through.
    Return,
    /// `int3`, `ud0`/`ud1`/`ud2`, `int1`, `hlt`, and anything else that leaves
    /// the block without naming a successor. Padding between functions is
    /// usually a run of these (§3.6 class 10).
    ///
    /// Two members of that list are decided here rather than read off
    /// `iced-x86`'s taxonomy, and both are recorded because the list above is
    /// otherwise a claim the code does not make:
    ///
    /// * **`int n` is not one of these** — see [`Flow::Sequential`]'s producer
    ///   in `Decoder::summarize`.
    /// * **`hlt` is**, although `iced-x86` reports it as `FlowControl::Next`.
    ///   `hlt` halts the processor; the bytes after it are reached only by an
    ///   interrupt, and in a user-space image they are alignment padding.
    ///   Treating it as sequential gave every `_start` a fall-through CFG edge
    ///   that does not exist and let descent claim the `nopw` after it —
    ///   10 bytes and one instruction per glibc binary. See
    ///   `Decoder::summarize` for the ownership note.
    Trap,
    /// The bytes are not an instruction (§9.4). Ends the block and counts.
    Invalid,
}

impl Flow {
    /// Does execution continue at the next instruction?
    #[must_use]
    pub fn falls_through(self) -> bool {
        matches!(
            self,
            Flow::Sequential | Flow::Call | Flow::IndirectCall | Flow::ConditionalJump
        )
    }

    /// Does this instruction end a basic block (§4.5.1)?
    #[must_use]
    pub fn ends_block(self) -> bool {
        !matches!(self, Flow::Sequential | Flow::Call | Flow::IndirectCall)
    }
}

/// One decoded instruction, reduced to what §4.4 and §4.5 need.
///
/// The full `iced-x86` instruction is still available to in-crate consumers
/// through `Decoder::last` — §4.5's opcode classification and §5.2's
/// normalization both need operand detail — but nothing outside this crate
/// sees an `iced-x86` type (§2.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Insn {
    /// Virtual address of the first byte.
    pub va: u64,
    /// Length in bytes, `1..=15`. An invalid instruction still has one: the
    /// decoder consumes at least one byte, which is what lets a caller move on
    /// deterministically instead of spinning.
    pub len: u32,
    /// Control-flow class.
    pub flow: Flow,
    /// Target of a direct branch or call (`Flow::Call`, `Flow::Jump`,
    /// `Flow::ConditionalJump`), absolute.
    pub target: Option<u64>,
    /// For an indirect branch or call through memory with a statically known
    /// address — `[rip + disp]` in 64-bit code, `[disp32]` in 32-bit code —
    /// the address of the **slot**, not of its contents.
    ///
    /// This is what resolves a PLT/IAT thunk to its import (§4.4.2 seed 4):
    /// the slot is the word the loader patches, and
    /// `ParsedImport::slot_va` names the same address from the other side.
    pub indirect_slot: Option<u64>,
}

impl Insn {
    /// One past the last byte, or `None` on overflow — reachable only from a
    /// hand-crafted section VA near `u64::MAX`.
    #[must_use]
    pub fn end_va(&self) -> Option<u64> {
        self.va.checked_add(u64::from(self.len))
    }
}

/// A decoder over one contiguous, file-backed byte window of the image.
///
/// The window is the unit of safety: `decode` never returns an instruction
/// whose bytes leave it, so a function that runs off the end of its section
/// stops rather than decoding whatever the next section holds. Discovery
/// builds one window per executable region (§4.8's VA→file mapping) and reuses
/// the decoder across every block in it, which is also what keeps the cost
/// linear — `iced-x86`'s decoder construction is not free, and a per-block
/// decoder was measurably slower on the same corpus.
pub struct Decoder<'data> {
    inner: IcedDecoder<'data>,
    instruction: Instruction,
    base_va: u64,
    len: u64,
}

/// `iced-x86`'s decoder is not `Debug`, and the workspace denies
/// `missing_debug_implementations`; the window is the part worth printing
/// anyway — the decoder's own state is a position this type resets on every
/// call.
impl core::fmt::Debug for Decoder<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Decoder")
            .field("base_va", &self.base_va)
            .field("len", &self.len)
            .finish_non_exhaustive()
    }
}

impl<'data> Decoder<'data> {
    /// A decoder over `bytes`, which are the image's contents starting at
    /// `base_va`.
    ///
    /// # Panics
    /// Never. `iced-x86`'s constructor is fallible only for an unsupported
    /// bitness, and [`Bitness`] has no such value.
    #[must_use]
    pub fn new(bitness: Bitness, bytes: &'data [u8], base_va: u64) -> Self {
        Decoder {
            inner: IcedDecoder::with_ip(bitness.bits(), bytes, base_va, DecoderOptions::NONE),
            instruction: Instruction::default(),
            base_va,
            len: bytes.len() as u64,
        }
    }

    /// First address in the window.
    #[must_use]
    pub fn base_va(&self) -> u64 {
        self.base_va
    }

    /// One past the last address in the window.
    #[must_use]
    pub fn end_va(&self) -> u64 {
        self.base_va.saturating_add(self.len)
    }

    /// Is `va` inside the window?
    #[must_use]
    pub fn contains(&self, va: u64) -> bool {
        va >= self.base_va && va < self.end_va()
    }

    /// Decode the instruction at `va`, or `None` when `va` is outside the
    /// window.
    ///
    /// An instruction whose bytes would leave the window comes back with
    /// [`Flow::Invalid`] — the same treatment as undecodable bytes, and the
    /// right one: what is there is not a whole instruction, and reading past
    /// the window to find out would be reading a section that is not this one.
    pub fn decode(&mut self, va: u64) -> Option<Insn> {
        if !self.contains(va) {
            return None;
        }
        // `contains` bounds the difference by the window length, which is a
        // slice length and therefore a `usize`.
        let position = usize::try_from(va - self.base_va).ok()?;
        self.inner.set_position(position).ok()?;
        self.inner.set_ip(va);
        self.inner.decode_out(&mut self.instruction);
        Some(self.summarize(va))
    }

    /// The raw `iced-x86` instruction from the last [`Decoder::decode`].
    ///
    /// In-crate only: §4.5 classifies opcodes from it and §5.2 normalizes
    /// operands from it, and neither wants a second decode. `exeviz-render`
    /// cannot reach it — this crate resolves without `iced-x86` at all under
    /// `types-only` (§2.3).
    pub(crate) fn last(&self) -> &Instruction {
        &self.instruction
    }

    /// Where the last [`Decoder::decode`]'s displacement and immediate fields
    /// sit **inside the encoding**, as byte offsets from the instruction's
    /// first byte.
    ///
    /// In-crate only, and §5.2's relocation rule is the reason it exists: a
    /// displacement whose encoded bytes a relocation patches carries a value
    /// that moves with the image's base, so identity replaces it with `rel`
    /// rather than hashing whatever this build's linker left there. The
    /// instruction alone cannot answer where that field is — the answer
    /// depends on the prefixes, the ModRM/SIB shape and the address size, all
    /// of which only the decoder that produced it knows — so this is read from
    /// the decoder, and only while the instruction is still its last.
    pub(crate) fn constant_offsets(&self) -> ConstantOffsets {
        self.inner.get_constant_offsets(&self.instruction)
    }

    fn summarize(&self, va: u64) -> Insn {
        let instruction = &self.instruction;
        let len = instruction.len() as u32;
        if instruction.is_invalid() || len == 0 {
            // `iced-x86` reports invalid instructions with a length of 1, but
            // the schema's histograms and the texture's `u16` proof both need
            // a positive length whatever the decoder says (§3.5).
            return Insn {
                va,
                len: 1,
                flow: Flow::Invalid,
                target: None,
                indirect_slot: None,
            };
        }
        let flow = match instruction.flow_control() {
            // `hlt` halts the processor, so it names no successor — but
            // `iced-x86` classifies it `FlowControl::Next`, which would give
            // it a fall-through. Corrected here rather than in each consumer,
            // because [`Flow`] is meant to be the one flow vocabulary in the
            // crate and a consumer-side patch would make that false.
            //
            // **This is canonical-phase behavior and it is now frozen.** It
            // changes which bytes descent claims, so it is
            // `NORMALIZATION_VERSION` territory (§2.5, §5.5). It landed in
            // PR 6, *before* version 1 froze and while every `norm_hash` was
            // still 32 zeros — the same trade §4.4.4 records for `.eh_frame`
            // seeding ("promoted before `NORMALIZATION_VERSION` 1 ever
            // freezes, so it costs no identity break"). Measured on the
            // dogfooding corpus: `_start` in a glibc binary claims 38 bytes /
            // 13 instructions instead of 48 / 14, and a `hlt`-terminated
            // block loses one false CFG edge. From PR 8 onward that licence is
            // spent: changing this line moves fingerprints, and costs a
            // `NORMALIZATION_VERSION` bump with every golden regenerated.
            FlowControl::Next if instruction.mnemonic() == Mnemonic::Hlt => Flow::Trap,
            FlowControl::Next => Flow::Sequential,
            FlowControl::Call => Flow::Call,
            FlowControl::IndirectCall => Flow::IndirectCall,
            FlowControl::UnconditionalBranch => Flow::Jump,
            FlowControl::IndirectBranch => Flow::IndirectJump,
            FlowControl::ConditionalBranch => Flow::ConditionalJump,
            FlowControl::Return => Flow::Return,
            // `int n` returns to the instruction after it — it is the syscall
            // mechanism of every 32-bit Linux binary, one of the two ISAs
            // Tier 2 covers, and treating it as a block end truncated every
            // function at its first `int $0x80`. Its siblings genuinely do
            // not name a successor: `int3` is a breakpoint (and the byte
            // functions are padded with), `int1` is ICEBP, `into` traps only
            // on overflow but is a one-byte relic no compiler emits, and
            // `ud2` is `FlowControl::Exception`.
            //
            // The cost of the other direction is bounded and small: the
            // Windows fail-fast forms (`int 0x29`, `int 0x2c`) do not return,
            // so descent decodes whatever follows them — in practice the
            // padding that ends the function, which traps immediately.
            FlowControl::Interrupt if instruction.mnemonic() == Mnemonic::Int => Flow::Sequential,
            FlowControl::Interrupt | FlowControl::Exception => Flow::Trap,
            // A transaction's abort target is not static control flow, and
            // `xend`/`xabort` fall through like any other instruction.
            FlowControl::XbeginXabortXend => Flow::Sequential,
        };
        Insn {
            va,
            len,
            flow,
            target: direct_target(instruction, flow),
            indirect_slot: indirect_slot(instruction, flow),
        }
    }
}

/// The absolute target of a direct branch or call.
///
/// Only *near* branches: a far branch names a segment as well, and no
/// flat-model program uses one — treating its offset as an address would
/// invent a function at a nonsense VA.
fn direct_target(instruction: &Instruction, flow: Flow) -> Option<u64> {
    use iced_x86::OpKind;
    if !matches!(flow, Flow::Call | Flow::Jump | Flow::ConditionalJump) {
        return None;
    }
    match instruction.op0_kind() {
        OpKind::NearBranch16 | OpKind::NearBranch32 | OpKind::NearBranch64 => {
            Some(instruction.near_branch_target())
        }
        _ => None,
    }
}

/// The statically known address an indirect branch or call reads its target
/// from — a PLT/IAT slot, when there is one (§4.4.2 seed 4).
///
/// Two forms qualify, and both are "the code names an address, not a register
/// the analysis cannot know":
///
/// * `[rip + disp]`, the 64-bit form every PLT stub and every modern PE import
///   thunk uses;
/// * `[disp32]` with no base and no index, the 32-bit absolute form.
///
/// `[reg]`, `[reg + reg*n]` and `[ebx + disp]` (32-bit PIC PLT stubs, whose
/// GOT pointer lives in a register) name no static address and yield `None`.
fn indirect_slot(instruction: &Instruction, flow: Flow) -> Option<u64> {
    use iced_x86::OpKind;
    if !matches!(flow, Flow::IndirectCall | Flow::IndirectJump) {
        return None;
    }
    if instruction.op0_kind() != OpKind::Memory {
        return None;
    }
    if instruction.is_ip_rel_memory_operand() {
        return Some(instruction.ip_rel_memory_address());
    }
    if instruction.memory_base() == Register::None && instruction.memory_index() == Register::None {
        return Some(instruction.memory_displacement64());
    }
    None
}

#[cfg(test)]
mod tests;
