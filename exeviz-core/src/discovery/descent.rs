//! Recursive descent with first-claim byte ownership (design §4.4.2).
//!
//! One engine serves both phases. Phase 1 hands it the canonical seed worklist
//! and takes `fingerprint_member = true` functions; phase 2 hands it prologue
//! hits and takes `fingerprint_member = false` ones (§4.4.3). The rules below
//! are identical for both — what differs is only *which addresses* are offered
//! and what the results are labelled — which is what makes it true that phase 2
//! cannot move a phase-1 result: phase 1 runs first, to completion, over a seed
//! set no flag can change, and every byte it claims is closed to phase 2.
//!
//! # The rules, and where each comes from
//!
//! * **First-claim byte ownership.** Each byte belongs to at most one
//!   function. The worklist processes lower entry VAs first, and a descent
//!   that runs into claimed bytes stops there (§4.4.2). Ownership disputes are
//!   impossible by construction, and `Features::verify` rejects overlapping
//!   ranges, so a bug here is loud.
//! * **Direct `call` targets** inside executable regions are queued as new
//!   function seeds, with `Discovery::CallTarget` (§4.4.2).
//! * **Unconditional `jmp`** — see [`Descent::handle_jump`], which is the one
//!   rule §4.4.2 states loosely enough to need a decision, recorded there.
//! * **Indirect calls and jumps** end the block. Jump tables are followed only
//!   for the bounded `lea`-based pattern (§4.4.2) — [`jump_table`].
//! * **Decode errors** end the block and increment a per-run counter, reported
//!   once as `DecodeErrors` (§9.4).
//! * **Fixed budgets** — 1,048,576 decoded instructions and 65,536 functions —
//!   after which the partial set stands, deterministically, with
//!   `BudgetExhausted` and `decode_budget_hit` (§4.4.2, §9.5).

use std::collections::{BTreeMap, BTreeSet};

use iced_x86::{
    ConditionCode, InstructionInfoFactory, InstructionInfoOptions, Mnemonic, OpAccess, OpKind,
    Register,
};

use crate::disasm::{Bitness, Decoder, Flow, Insn};
use crate::features::limits::{MAX_DECODED_INSTRUCTIONS, MAX_FUNCTIONS, MAX_FUNCTION_RANGES};
use crate::features::Discovery;

use super::image::{ClaimSet, ImageView, Region};
use super::ranges::cap_ranges;
use super::texture::Texture;

/// Blocks queued inside one function.
///
/// A block is a branch target the descent has not decoded yet; the number of
/// them is bounded by the instructions that named them, which the decode
/// budget already bounds. The explicit cap is a second bound on *one*
/// function, so a single pathological body cannot consume the whole run's
/// budget before the worklist reaches anything else.
const MAX_BLOCKS_PER_FUNCTION: usize = 65_536;

/// Entries read from one jump table (§4.4.2).
const MAX_JUMP_TABLE_ENTRIES: usize = 4_096;

/// How far back a jump-table pattern match will look for the `lea`, the load,
/// the `add` and the guard, in instructions.
///
/// The classic sequence is five instructions long (`cmp` / branch / `lea` /
/// `movsxd` / `add` / `jmp`); compilers interleave a few unrelated
/// instructions into it, and sixteen is past every form observed while
/// dogfooding without being a licence to match anything.
///
/// **What bounds the loop is the byte window, not this count**: the walk
/// starts `MAX_INSTRUCTION_LEN × JUMP_TABLE_LOOKBACK = 240` bytes before the
/// jump (or at the start of the claimed range holding it, whichever is
/// nearer) and decodes forward one instruction at a time, keeping the last
/// `JUMP_TABLE_LOOKBACK + 1` steps. So a single indirect jump can cost up to
/// 240 decodes, not 16 — which is why they are charged to
/// [`Budget::lookback`] rather than being free.
const JUMP_TABLE_LOOKBACK: usize = 16;

/// One decoded instruction plus the operand facts [`Descent::find_table_base`]
/// matches on.
#[derive(Debug, Clone, Copy)]
struct Step {
    insn: Insn,
    mnemonic: Mnemonic,
    /// First operand's register, normalized to its full width, or
    /// `Register::None` when the operand is not a register.
    op0_register: Register,
    /// Second operand's register, likewise.
    op1_register: Register,
    /// Base register of a memory operand, likewise.
    memory_base: Register,
    /// Index register of a memory operand, likewise.
    memory_index: Register,
    /// Scale of a memory operand's index (1, 2, 4, 8).
    memory_scale: u32,
    /// Address a RIP-relative memory operand resolves to.
    ip_rel_target: Option<u64>,
    /// The second operand's immediate value, when it has one — the switch
    /// guard's `N`.
    immediate: Option<u64>,
    /// The branch condition, for the conditional jump that consumes a guard's
    /// flags (`ConditionCode::None` for everything that is not one).
    condition_code: ConditionCode,
    /// Does this instruction write any flag? Used to tell whether a `cmp`'s
    /// result is still live at the branch that follows it.
    modifies_flags: bool,
    /// Which general-purpose registers this instruction writes, as
    /// [`gpr_bit`] indices. `0` when the decode did not ask for write
    /// tracking.
    writes_gprs: u16,
}

/// Bit position of a general-purpose register in [`Step::writes_gprs`], or
/// `None` for everything else (a table base is always a GPR).
fn gpr_bit(register: Register) -> Option<u16> {
    const GPRS: [Register; 16] = [
        Register::RAX,
        Register::RCX,
        Register::RDX,
        Register::RBX,
        Register::RSP,
        Register::RBP,
        Register::RSI,
        Register::RDI,
        Register::R8,
        Register::R9,
        Register::R10,
        Register::R11,
        Register::R12,
        Register::R13,
        Register::R14,
        Register::R15,
    ];
    GPRS.iter()
        .position(|candidate| *candidate == register)
        .map(|position| 1u16 << position)
}

/// Does this step destroy whatever `register` held?
///
/// Either the instruction writes it, or it is a call and the register is
/// caller-saved — an ABI fact no encoding carries, and the reason a
/// hoisted table base has to be re-checked across calls.
fn clobbers(step: &Step, register: Register) -> bool {
    if let Some(bit) = gpr_bit(register) {
        if step.writes_gprs & bit != 0 {
            return true;
        }
    }
    matches!(step.insn.flow, Flow::Call | Flow::IndirectCall) && CALLER_SAVED.contains(&register)
}

/// The registers a call may clobber, under either x86-64 ABI.
///
/// System V passes in `rdi`/`rsi`/`rdx`/`rcx`/`r8`/`r9` and Win64 in
/// `rcx`/`rdx`/`r8`/`r9`; both clobber `rax`, `r10` and `r11`. The union is
/// cleared because the image does not say which ABI it follows, and the cost
/// of clearing one register too many is a table that is not followed.
const CALLER_SAVED: &[Register] = &[
    Register::RAX,
    Register::RCX,
    Register::RDX,
    Register::RSI,
    Register::RDI,
    Register::R8,
    Register::R9,
    Register::R10,
    Register::R11,
];

/// Queue an intra-function block, under the per-function bound.
fn queue(blocks: &mut BTreeSet<u64>, visited: &BTreeSet<u64>, target: u64) {
    if blocks.len() < MAX_BLOCKS_PER_FUNCTION && !visited.contains(&target) {
        blocks.insert(target);
    }
}

/// One discovered function, before the schema mapping (§3.5).
///
/// The fields are the ones discovery *establishes*; every other `Function`
/// field belongs to a later stage and is filled with its documented
/// placeholder by the analysis mapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredFunction {
    /// Entry virtual address.
    pub entry_va: u64,
    /// Coalesced, capped claimed ranges (§4.4.5).
    pub ranges: Vec<(u64, u64)>,
    /// The claimed intervals **before** §4.4.5's cap merged any of them, and
    /// `None` when the cap did not fire — which is every function in every
    /// real binary measured, so the common case costs nothing.
    ///
    /// PR 6 re-walks a function's bytes by decoding each claimed interval
    /// linearly (§4.5.1), which is exact only because an interval is tiled by
    /// the instructions that claimed it. A capped range spans a gap holding
    /// somebody else's bytes and breaks that, so the CFG stage reads
    /// [`DiscoveredFunction::claimed_ranges`] rather than `ranges`.
    pub exact_ranges: Option<Vec<(u64, u64)>>,
    /// Exact claimed bytes, which may exceed the ranges' span only downward
    /// (§3.5): a capped range spans gaps this does not count.
    pub claimed_len: u64,
    /// Symbol or export name at the entry address, if one names it (§3.5).
    /// Filled after descent, from the seed tables; `finalize()` caps it.
    pub name: Option<String>,
    /// Instructions decoded and claimed by this function.
    pub instr_count: u32,
    /// How it was found (§3.5).
    pub discovery: Discovery,
    /// True iff phase 1 found it (§4.4.2).
    pub fingerprint_member: bool,
    /// `(indirect jump VA, target VA)` for every entry of every jump table
    /// `Descent::jump_table` resolved inside this function, sorted and
    /// deduplicated.
    ///
    /// A jump table is the one intra-function control-flow edge the
    /// instruction does not name, and matching it is §4.4.2's bounded
    /// `lea`/`movsxd` pattern — a rule with a `NORMALIZATION_VERSION` on it
    /// (§5.5) and a history of inventing phantom code when it is written
    /// twice. So the CFG stage (§4.5.1) is handed the answer rather than
    /// deriving a second one: these are the edges out of an `IndirectJump`
    /// block. Every target the matcher validated is recorded, including ones
    /// the descent did not queue because the bytes were already this
    /// function's — those are edges too.
    pub table_targets: Vec<(u64, u64)>,
}

impl DiscoveredFunction {
    /// The exact claimed intervals: [`DiscoveredFunction::exact_ranges`] when
    /// §4.4.5's cap fired, and `ranges` — which is then the same list —
    /// otherwise.
    #[must_use]
    pub fn claimed_ranges(&self) -> &[(u64, u64)] {
        self.exact_ranges.as_deref().unwrap_or(&self.ranges)
    }
}

/// Budgets shared by both phases (§4.4.2).
///
/// Phase 1 spends first and phase 2 gets what is left, which is the only order
/// that keeps phase 1 flag-independent: a run with `--no-prologue-scan` and a
/// run without it decode the same phase-1 instructions in the same order, and
/// the budget cannot be reached differently because nothing before phase 1
/// spends it.
#[derive(Debug)]
pub(crate) struct Budget {
    instructions: u64,
    functions: usize,
    /// Jump-table entries read, across the whole run.
    ///
    /// A third counter, because table reads are neither instructions nor
    /// functions and a cap on the other two does not bound them: matching the
    /// pattern costs five instructions and buys up to 4,096 reads, so a file
    /// of nothing but dispatch sequences would trade its instruction budget
    /// for 800× as much table walking. §9.6's rule is that the budget bounds
    /// *work*, and this is work.
    table_reads: u64,
    /// Instructions re-decoded by the jump-table lookback, across the run.
    ///
    /// A fourth counter for the same reason as the third: a `jmp reg` costs
    /// one charged instruction and buys up to `JUMP_TABLE_LOOKBACK` decodes of
    /// the instructions in front of it, so the instruction cap does not bound
    /// this work either.
    lookback_decodes: u64,
    /// A budget bound the result (§3.2's `decode_budget_hit`).
    pub(crate) hit: bool,
}

impl Default for Budget {
    fn default() -> Self {
        Budget {
            instructions: MAX_DECODED_INSTRUCTIONS,
            functions: MAX_FUNCTIONS,
            // The same allowance as instructions: a table read is one bounded
            // image read plus a range test, which is comparable work to a
            // decode, and no real image comes near either.
            table_reads: MAX_DECODED_INSTRUCTIONS,
            lookback_decodes: MAX_DECODED_INSTRUCTIONS,
            hit: false,
        }
    }
}

impl Budget {
    /// Charge one decoded instruction. False once the budget is spent —
    /// **every** decode is charged, including the ones whose bytes turn out to
    /// be claimed or invalid, because those cost the same work.
    fn instruction(&mut self) -> bool {
        if self.instructions == 0 {
            self.hit = true;
            return false;
        }
        self.instructions -= 1;
        true
    }

    /// Charge one jump-table entry read. False once the budget is spent.
    fn table_read(&mut self) -> bool {
        if self.table_reads == 0 {
            self.hit = true;
            return false;
        }
        self.table_reads -= 1;
        true
    }

    /// Charge one lookback decode — the re-decode of the instructions leading
    /// up to an indirect jump (`Descent::trailing_steps`). False once spent.
    ///
    /// These are real decodes and were previously free, which is the shape
    /// §9.6 exists to refuse. Measured before this counter: two 64 MiB inputs
    /// consuming the *same* 1,048,576 charged instructions took 0.28 s (a
    /// stream of `call`s) and 4.28 s (a stream of `jmp reg`) — a 15×
    /// amplification bounded by nothing but the input's shape.
    fn lookback(&mut self) -> bool {
        if self.lookback_decodes == 0 {
            self.hit = true;
            return false;
        }
        self.lookback_decodes -= 1;
        true
    }

    /// Record that a budget stopped work that was still available.
    ///
    /// Refusals set `hit` themselves; this is for the callers that *check*
    /// before asking — phase 2's scan abandons the remaining bytes when the
    /// budget is spent, and §4.4.2 requires that to be reported (§9.5).
    pub(crate) fn note_hit(&mut self) {
        self.hit = true;
    }

    /// Is there room for another function?
    fn function(&mut self) -> bool {
        if self.functions == 0 {
            self.hit = true;
            return false;
        }
        self.functions -= 1;
        true
    }

    fn exhausted(&self) -> bool {
        self.instructions == 0 || self.functions == 0
    }
}

/// The descent engine: the image, what is claimed, and what has been found.
#[derive(Debug)]
pub(crate) struct Descent<'data, 'view> {
    image: &'view ImageView<'data>,
    bitness: Bitness,
    /// Canonical function starts (§4.4.2 seeds). A descent stops when it
    /// reaches one that is not its own entry — that address is where another
    /// function begins, whether or not anything has claimed its bytes yet.
    entries: &'view BTreeSet<u64>,
    /// Every byte any function has claimed.
    claims: ClaimSet,
    /// Functions in discovery order (`finalize()` sorts by entry VA, §3.9).
    pub(crate) functions: Vec<DiscoveredFunction>,
    /// Per-256-byte-span instruction statistics (§3.5).
    pub(crate) texture: Texture,
    /// Budgets (§4.4.2).
    pub(crate) budget: Budget,
    /// Blocks that ended on undecodable bytes (§9.4).
    pub(crate) decode_errors: u64,
    /// Any function needed §4.4.5's range cap.
    pub(crate) range_cap_hit: bool,
    /// One decoder per region, reused across blocks.
    decoders: Vec<Option<Decoder<'data>>>,
    /// `iced-x86`'s register-usage analyser, reused across instructions (it
    /// owns the vectors it fills, so constructing it once is the whole point).
    info: InstructionInfoFactory,
}

impl<'data, 'view> Descent<'data, 'view> {
    pub(crate) fn new(
        image: &'view ImageView<'data>,
        bitness: Bitness,
        entries: &'view BTreeSet<u64>,
        texture: Texture,
    ) -> Self {
        Descent {
            image,
            bitness,
            entries,
            claims: ClaimSet::default(),
            functions: Vec::new(),
            texture,
            budget: Budget::default(),
            decode_errors: 0,
            range_cap_hit: false,
            decoders: (0..image.regions().len()).map(|_| None).collect(),
            info: InstructionInfoFactory::new(),
        }
    }

    /// The claim set, for the phase-2 scan (which only visits unclaimed bytes).
    pub(crate) fn claims(&self) -> &ClaimSet {
        &self.claims
    }

    /// The image's regions, for the phase-2 scan.
    pub(crate) fn regions(&self) -> &'view [Region<'data>] {
        self.image.regions()
    }

    /// Is a §4.4.2 budget spent? Phase 2 stops scanning when it is.
    pub(crate) fn budget_exhausted(&self) -> bool {
        self.budget.exhausted()
    }

    /// Record that a budget stopped work that was still available (§9.5).
    pub(crate) fn note_budget_hit(&mut self) {
        self.budget.note_hit();
    }

    /// Drain a worklist, creating one function per unclaimed seed address.
    ///
    /// The worklist is a `BTreeMap` keyed by address, so it is drained lowest
    /// address first (§4.4.2) — including addresses added *during* the drain
    /// by call targets, which is why a call to a lower address is processed
    /// before the rest of the queue. Every iteration is charged: a pop that
    /// finds its address already claimed still costs a function slot's worth
    /// of bookkeeping, and the pops themselves are bounded because a seed
    /// address is only ever inserted once.
    pub(crate) fn run(
        &mut self,
        worklist: &mut BTreeMap<u64, Discovery>,
        fingerprint_member: bool,
    ) {
        while let Some((entry_va, discovery)) = worklist.pop_first() {
            if self.budget.exhausted() {
                self.budget.hit = true;
                return;
            }
            self.descend(entry_va, discovery, fingerprint_member, worklist);
        }
    }

    /// Descend from one entry address, claiming what it reaches.
    ///
    /// Returns without producing a function when the entry is already claimed
    /// (first-claim ownership, §4.4.2), when the address is not executable, or
    /// when the function budget is spent.
    pub(crate) fn descend(
        &mut self,
        entry_va: u64,
        discovery: Discovery,
        fingerprint_member: bool,
        worklist: &mut BTreeMap<u64, Discovery>,
    ) {
        if self.claims.contains(entry_va) || !self.image.is_executable(entry_va) {
            return;
        }
        if !self.budget.function() {
            return;
        }
        // §4.4.3: every phase-2 result is a prologue-scan result, whatever
        // reached it — a call from a phase-2 function is not more certain than
        // the guess that found the caller.
        let discovery = if fingerprint_member {
            discovery
        } else {
            Discovery::PrologueScan
        };

        let mut mine = ClaimSet::default();
        let mut blocks: BTreeSet<u64> = BTreeSet::new();
        let mut visited: BTreeSet<u64> = BTreeSet::new();
        let mut instr_count = 0u32;
        // The most recent `lea REG, [rip + disp]` per register, for the whole
        // function: compilers hoist a jump table's base out of the loop that
        // uses it, so the `lea` is regularly hundreds of instructions before
        // the `jmp` that needs it. See `jump_table` for why a stale entry
        // here cannot produce a phantom target.
        let mut lea_targets: BTreeMap<Register, u64> = BTreeMap::new();
        // Jump-table edges for §4.5.1; see `DiscoveredFunction::table_targets`.
        let mut table_targets: Vec<(u64, u64)> = Vec::new();
        blocks.insert(entry_va);

        while let Some(block) = blocks.pop_first() {
            if !visited.insert(block) {
                continue;
            }
            let mut va = block;
            loop {
                // A block runs into the next function's entry: stop before it.
                // Symbols, FDEs, `.pdata` records and thunk stubs all say
                // "a function starts here", and decoding through one would let
                // whichever function happened to be reached first swallow its
                // neighbour — which first-claim ownership would then make
                // permanent.
                if va != entry_va && self.entries.contains(&va) {
                    break;
                }
                if self.claims.contains(va) {
                    break;
                }
                if !self.budget.instruction() {
                    break;
                }
                let Some(step) = self.decode_step(va, !lea_targets.is_empty()) else {
                    break;
                };
                let insn = step.insn;
                let Some(end) = insn.end_va() else { break };
                // An instruction that would overlap another function's bytes
                // is not this function's instruction.
                if self.claims.first_claim_in(va, end).is_some() {
                    break;
                }
                if insn.flow == Flow::Invalid {
                    self.decode_errors += 1;
                    break;
                }

                self.claims.insert(va, end);
                mine.insert(va, end);
                instr_count = instr_count.saturating_add(1);
                self.texture.record(self.image, va, insn.len);
                // Keep the hoisted-base map honest. A stale entry is the one
                // way it can mislead — the whole-table validation is then the
                // only thing between a wrong base and phantom code — so every
                // write to a register drops what was recorded for it, not
                // just another `lea`:
                //
                //  * registers `iced-x86` reports the instruction writing
                //    (`mov r12, [rsp]`, `pop r12`, `xor r12, r12`), which is
                //    only computed when the map has something to lose;
                //  * the caller-saved set at every call, which no
                //    instruction-level analysis can know because it is an ABI
                //    fact rather than an encoding one. Both SysV and Win64
                //    sets are cleared, since the image does not say which it
                //    follows.
                if !lea_targets.is_empty() {
                    lea_targets.retain(|register, _| !clobbers(&step, *register));
                }
                if step.mnemonic == Mnemonic::Lea && step.op0_register != Register::None {
                    match step.ip_rel_target {
                        Some(target) => {
                            lea_targets.insert(step.op0_register, target);
                        }
                        None => {
                            lea_targets.remove(&step.op0_register);
                        }
                    }
                }

                match insn.flow {
                    Flow::Sequential => {}
                    Flow::Call => {
                        if let Some(target) = insn.target {
                            if self.image.is_executable(target) && !self.claims.contains(target) {
                                worklist.entry(target).or_insert(Discovery::CallTarget);
                            }
                        }
                    }
                    Flow::IndirectCall => {}
                    Flow::ConditionalJump => {
                        if let Some(target) = insn.target {
                            if self.is_own_block(target, entry_va) {
                                queue(&mut blocks, &visited, target);
                            }
                        }
                    }
                    Flow::Jump => {
                        if let Some(target) = self.handle_jump(insn, entry_va) {
                            queue(&mut blocks, &visited, target);
                        }
                        break;
                    }
                    Flow::IndirectJump => {
                        for target in self.jump_table(&mine, &lea_targets, &step) {
                            table_targets.push((insn.va, target));
                            if self.is_own_block(target, entry_va) {
                                queue(&mut blocks, &visited, target);
                            }
                        }
                        break;
                    }
                    Flow::Return | Flow::Trap => break,
                    Flow::Invalid => break,
                }

                if !insn.flow.falls_through() {
                    break;
                }
                va = end;
            }
        }

        let claimed_len = mine.claimed_len();
        if claimed_len == 0 {
            // Nothing was claimed — the entry's first byte was taken between
            // the check above and the decode, or the region ended there. No
            // function, and the budget slot is not returned: the work was done.
            return;
        }
        let exact = mine.ranges();
        // Kept only when §4.4.5's cap is about to merge gaps away, so the
        // second copy exists for the functions that need it and no others.
        let exact_ranges = (exact.len() > MAX_FUNCTION_RANGES).then(|| exact.clone());
        let (ranges, capped) = cap_ranges(exact);
        self.range_cap_hit |= capped;
        table_targets.sort_unstable();
        table_targets.dedup();
        self.functions.push(DiscoveredFunction {
            entry_va,
            ranges,
            exact_ranges,
            claimed_len,
            name: None,
            instr_count,
            discovery,
            fingerprint_member,
            table_targets,
        });
    }

    /// May `target` be a block of the function that starts at `entry_va`?
    ///
    /// Executable, unclaimed, and not the start of some other function.
    fn is_own_block(&self, target: u64, entry_va: u64) -> bool {
        target != entry_va
            && self.image.is_executable(target)
            && !self.claims.contains(target)
            && !self.entries.contains(&target)
    }

    /// Decide what an unconditional `jmp` means, and return an intra-function
    /// block to queue if that is what it is.
    ///
    /// **This is the one §4.4.2 rule that had to be decided rather than
    /// transcribed.** The design says an unconditional `jmp` "to an unclaimed
    /// executable VA outside the current function's ranges is treated as a
    /// tail call and queued", and it also says (§5.2) that *intra-function*
    /// unconditional branches exist and tokenize as `jmp>`/`jmp<`. Both are
    /// true of real code, and "outside the current function's ranges" cannot
    /// be evaluated while the ranges are still being discovered: at the moment
    /// a forward `jmp .L5` is decoded, `.L5` is always outside them.
    ///
    /// Taken literally, every forward jump would end its function and start a
    /// new one — a switch statement's break edges would each become a
    /// "function", and §4.4.1's stability argument (a padding byte must not
    /// reshuffle the function set) would be lost, because which of those
    /// fragments got claimed first would depend on layout.
    ///
    /// The rule implemented is therefore the one the design's *two* statements
    /// are jointly consistent with, and it is decided from facts the container
    /// already established rather than from a distance heuristic:
    ///
    /// | target | meaning | action |
    /// |---|---|---|
    /// | not executable | data or unmapped | end the block |
    /// | claimed by another function | tail call to something already found | end the block |
    /// | a canonical seed address | tail call to a known function | end the block; it is its own function |
    /// | otherwise (unclaimed, unnamed) | intra-function branch | queue it as a block of this function |
    ///
    /// So a tail call is recognized by its *target being a known function*,
    /// which is what a tail call is, and every other jump stays inside the
    /// function that made it. With `.eh_frame`/`.pdata`/symbol seeding, real
    /// function entries are known before descent starts, so the common tail
    /// call is recognized; an unseeded tail-call target is absorbed into the
    /// caller, which costs one function record and no bytes.
    ///
    /// This is canonical-phase behavior, so it is `NORMALIZATION_VERSION`
    /// territory (§5.5): changing it changes fingerprints.
    fn handle_jump(&self, insn: Insn, entry_va: u64) -> Option<u64> {
        let target = insn.target?;
        if !self.image.is_executable(target) {
            return None;
        }
        if self.claims.contains(target) || self.entries.contains(&target) || target == entry_va {
            return None;
        }
        Some(target)
    }

    /// Follow the classic bounded jump table (§4.4.2).
    ///
    /// The only pattern followed is the one x86-64 compilers emit for a dense
    /// PIC `switch`, and it is matched **by register dataflow**, not by
    /// proximity:
    ///
    /// ```text
    /// cmp    i, N                            ; the bound
    /// ja     default
    /// lea    BASE, [rip + disp]              ; the table's address
    /// …
    /// movsxd IDX, dword ptr [BASE + i*4]     ; a 4-byte relative entry
    /// add    IDX, BASE                       ; entry + base = case label
    /// jmp    IDX
    /// ```
    ///
    /// Each entry is the *offset from the table's base* to a case label, so a
    /// target is `base + i32::from(entry)`.
    ///
    /// **The register chain is the load-bearing part**, and it was learned the
    /// expensive way. An earlier version took the last RIP-relative `lea`
    /// within a short window, which is what a dozen tutorials do; measured
    /// against `objdump -d` on `/bin/ls` it invented 121 instruction starts
    /// that are not instructions — code that spilled out of an unrelated
    /// `lea` (a string constant, say) being read as a table of offsets. That
    /// is precisely §4.4.1's failure mode, phantom functions from data, and it
    /// would have gone into the canonical set and therefore into identity.
    /// With the chain matched, a switch whose `BASE` register was loaded
    /// outside the window is simply not followed — the bytes stay
    /// `CodeUnclaimed`, which is a true statement.
    ///
    /// **The bound is the other load-bearing part**, and it is what §4.4.2
    /// means by "the classic lea/movsxd-**bounded** pattern": the `cmp i, N`
    /// that guards the switch is the only statement in the program of how long
    /// the table is. Without it the walk runs off the end of the table into
    /// whatever follows, and entries that happen to decode to in-region
    /// offsets become case labels that are not case labels — measured on
    /// `/bin/ls`, 121 instruction starts `objdump -d` does not agree with,
    /// all of them inside inter-case padding past a table's true end. A table
    /// with no recoverable bound is therefore not followed at all.
    ///
    /// Bounded four ways:
    ///
    /// * at most [`JUMP_TABLE_LOOKBACK`] instructions before the jump are
    ///   examined, decoded forward from inside this function's claimed bytes
    ///   (x86 cannot be decoded backwards);
    /// * the entry count comes from the guard's immediate, `N + 1`;
    /// * at most [`MAX_JUMP_TABLE_ENTRIES`] entries are read (§4.4.2's 4,096),
    ///   whatever the guard says;
    /// * the walk stops at the first entry that does not land in the *same
    ///   executable region* as the jump.
    ///
    /// The absolute forms (`jmp [table + reg*8]`, and the 32-bit tables of
    /// absolute addresses) are not followed: they have no self-bounding
    /// element like the `lea`, so the only thing distinguishing a table from a
    /// pointer array is a guess, and a guess does not belong in phase 1.
    fn jump_table(
        &mut self,
        mine: &ClaimSet,
        lea_targets: &BTreeMap<Register, u64>,
        jump: &Step,
    ) -> Vec<u64> {
        // `jmp [mem]` — every PLT stub, every IAT thunk — cannot be the
        // register-dispatch form, so it never pays for the lookback. Checked
        // from the instruction already decoded rather than after re-decoding
        // sixteen more.
        if jump.op0_register == Register::None {
            return Vec::new();
        }
        let jump_va = jump.insn.va;
        let Some(region) = self.image.region_containing(jump_va) else {
            return Vec::new();
        };
        let (region_va, region_end) = (region.va, region.end_va());
        let Some((bases, entries)) = self.find_table(mine, lea_targets, jump_va) else {
            return Vec::new();
        };
        // Whole-table validation, and it is what makes a candidate base safe
        // to *guess* at: every one of the `N` entries the guard promised must
        // resolve into the same executable region, or the table is not a
        // table and none of it is used. A stale `lea` (a string constant, a
        // vtable) fails this on its first entry — the bytes there are text or
        // pointers, and `base + i32::from(text)` is nowhere near the code.
        for base in bases {
            let mut targets = Vec::with_capacity(entries);
            let mut valid = true;
            for index in 0..entries {
                if !self.budget.table_read() {
                    valid = false;
                    break;
                }
                let at = base.saturating_add(index as u64 * 4);
                let Some(raw) = self.image.read_u32(at) else {
                    valid = false;
                    break;
                };
                let target = base.wrapping_add(i64::from(raw as i32) as u64);
                if target < region_va || target >= region_end {
                    valid = false;
                    break;
                }
                targets.push(target);
            }
            if valid {
                return targets;
            }
        }
        Vec::new()
    }

    /// Match the `cmp`/`lea`/`movsxd`/`add`/`jmp` chain behind an indirect
    /// jump and return `(candidate table bases, entry count)`, or `None` when
    /// a link other than the `lea` is missing.
    ///
    /// Candidates, in the order they are tried: the `lea` inside the window,
    /// then the function's most recent `lea` into the same register. The
    /// second is what covers hoisted bases — `/bin/ls` loads `r12` once at
    /// function entry and dispatches through it hundreds of instructions later
    /// — and it is a *candidate* rather than an answer precisely because
    /// nothing here models register liveness: the whole-table validation in
    /// [`Descent::jump_table`] is what decides.
    fn find_table(
        &mut self,
        mine: &ClaimSet,
        lea_targets: &BTreeMap<Register, u64>,
        jump_va: u64,
    ) -> Option<(Vec<u64>, usize)> {
        let steps = self.trailing_steps(mine, jump_va);
        let (jump, before) = steps.split_last()?;
        // `jmp reg`. A memory-operand jump is one of the forms above that this
        // deliberately does not follow.
        let target_register = jump.op0_register;
        if target_register == Register::None {
            return None;
        }
        // … preceded by `add target, base` …
        let (add_position, add) = before.iter().enumerate().rev().find(|(_, step)| {
            step.mnemonic == Mnemonic::Add
                && step.op0_register == target_register
                && step.op1_register != Register::None
        })?;
        let base_register = add.op1_register;
        // … preceded by a 4-byte-scaled load through that base …
        let (load_position, load) =
            before[..add_position]
                .iter()
                .enumerate()
                .rev()
                .find(|(_, step)| {
                    matches!(step.mnemonic, Mnemonic::Movsxd | Mnemonic::Mov)
                        && step.op0_register == target_register
                        && step.memory_base == base_register
                        && step.memory_scale == 4
                })?;
        // … preceded by the `lea` that materialized it, in the window or
        // hoisted out of it …
        let mut bases: Vec<u64> = Vec::new();
        let mut windowed = None;
        for step in before[..load_position].iter().rev() {
            if step.mnemonic == Mnemonic::Lea && step.op0_register == base_register {
                windowed = step.ip_rel_target;
                break;
            }
            // Something else wrote the base after the `lea` that set it, so
            // whatever that `lea` computed is not what the dispatch reads.
            if clobbers(step, base_register) {
                break;
            }
        }
        bases.extend(windowed);
        if let Some(hoisted) = lea_targets.get(&base_register) {
            if Some(*hoisted) != windowed {
                bases.push(*hoisted);
            }
        }
        if bases.is_empty() {
            return None;
        }
        // … and by the guard that says how many entries the table has.
        //
        // The guard compares the *index*, which the compiler may have widened
        // into the register the load uses (`cmp %dil, N` then `movzbl %dil,
        // %eax` then `movslq (%base,%rax,4)`), so the accepted registers are
        // the index and whatever the window shows being moved into it.
        let index_register = load.memory_index;
        let mut guarded: Vec<Register> = vec![index_register];
        for step in &before[..load_position] {
            if matches!(
                step.mnemonic,
                Mnemonic::Mov | Mnemonic::Movzx | Mnemonic::Movsx | Mnemonic::Movsxd
            ) && step.op0_register == index_register
                && step.op1_register != Register::None
            {
                guarded.push(step.op1_register);
            }
        }
        let (cmp_position, cmp) =
            before[..load_position]
                .iter()
                .enumerate()
                .rev()
                .find(|(_, step)| {
                    step.mnemonic == Mnemonic::Cmp && guarded.contains(&step.op0_register)
                })?;
        let entries = self.table_entry_count(cmp, &before[cmp_position + 1..])?;
        Some((bases, entries))
    }

    /// How many entries the guard promises, read from the **branch that
    /// consumes the `cmp`'s flags** rather than from the `cmp` alone.
    ///
    /// This is the second half of §4.4.2's "bounded", and getting it wrong put
    /// phantom code in the canonical set. The two forms in the wild differ by
    /// one entry and by one letter:
    ///
    /// ```text
    /// cmp  i, N ; ja  default   ; GCC:  falls through for i <= N  ⇒ N + 1 entries
    /// cmp  i, N ; jae default   ; LLVM: falls through for i <  N  ⇒ N     entries
    /// ```
    ///
    /// Measured before the fix: on `/usr/bin/just` (Rust, so LLVM) 47 of the
    /// first 60 matched dispatches use `jae`, and reading one entry too many
    /// picked up the *next* table's first entry against this table's base —
    /// 156 canonical instruction starts `objdump -d` disputes, one of them
    /// 16 bytes off a real label and two bytes into an immediate.
    ///
    /// The inverted spellings (`jbe`/`jb` jumping *to* the dispatch rather
    /// than away from it) carry the same two boundaries, so the rule is about
    /// the boundary and not about the branch's direction: `a`/`be` include
    /// `N`, `ae`/`b` exclude it.
    ///
    /// Everything else is refused. A signed form (`jg`, `jle`) does not bound
    /// an index the table walk treats as unsigned, and `jne`/`je` bound
    /// nothing at all — the PR's own rule is that a table with no recoverable
    /// bound is not followed, and a `cmp` whose branch guards something else
    /// entirely is exactly that case. (Constructed: `cmp $7,%rbp; jne skip`
    /// in front of a real 2-entry table read 8 entries, claimed 3 phantom
    /// starts, and — first claim being permanent — truncated one neighbouring
    /// function to 4 bytes and stole two islands from another.)
    ///
    /// `after` is the window between the `cmp` and the jump. Anything in it
    /// that writes flags kills the comparison, so the branch that follows is
    /// consuming something else and the bound is not recoverable.
    fn table_entry_count(&self, cmp: &Step, after: &[Step]) -> Option<usize> {
        let bound = cmp.immediate?;
        let mut branch = None;
        for step in after {
            if step.insn.flow == Flow::ConditionalJump {
                branch = Some(step);
                break;
            }
            if step.modifies_flags {
                return None;
            }
        }
        let entries = match branch?.condition_code {
            // `i <= N` is in range.
            ConditionCode::a | ConditionCode::be => bound.checked_add(1)?,
            // `i < N` is in range.
            ConditionCode::ae | ConditionCode::b => bound,
            _ => return None,
        };
        let entries = usize::try_from(entries)
            .unwrap_or(MAX_JUMP_TABLE_ENTRIES)
            .min(MAX_JUMP_TABLE_ENTRIES);
        (entries > 0).then_some(entries)
    }

    /// Decode the last [`JUMP_TABLE_LOOKBACK`] instructions ending at
    /// `jump_va`, inclusive, with the operand facts the pattern match needs.
    ///
    /// Decoded forward from a bounded floor — x86 has no backwards decode —
    /// starting at the beginning of the claimed range holding the jump, so the
    /// window never begins in the middle of an instruction.
    fn trailing_steps(&mut self, mine: &ClaimSet, jump_va: u64) -> Vec<Step> {
        let window = u64::from(crate::disasm::MAX_INSTRUCTION_LEN)
            .saturating_mul(JUMP_TABLE_LOOKBACK as u64);
        let floor = jump_va.saturating_sub(window);
        let start = mine
            .range_containing(jump_va)
            .map_or(floor, |(range_start, _)| range_start)
            .max(floor);

        let mut steps: Vec<Step> = Vec::with_capacity(JUMP_TABLE_LOOKBACK + 1);
        let mut va = start;
        while va <= jump_va {
            if !self.budget.lookback() {
                return Vec::new();
            }
            // Write tracking on: the windowed table-base candidate is only
            // valid if nothing between the `lea` and the load overwrote the
            // register, which is the same liveness question the hoisted map
            // answers with `clobbers`.
            let Some(step) = self.decode_step(va, true) else {
                return Vec::new();
            };
            let Some(end) = step.insn.end_va() else {
                return Vec::new();
            };
            if step.insn.flow == Flow::Invalid {
                return Vec::new();
            }
            if steps.len() > JUMP_TABLE_LOOKBACK {
                steps.remove(0);
            }
            let reached_jump = va == jump_va;
            steps.push(step);
            if reached_jump {
                return steps;
            }
            va = end;
        }
        // The window started mid-instruction and stepped over the jump: no
        // pattern, rather than a pattern read from the wrong boundaries.
        Vec::new()
    }

    /// Decode one instruction and the operand facts the jump-table pattern
    /// match needs.
    ///
    /// One call rather than a decode followed by a re-decode: the operand
    /// detail lives on the raw `iced-x86` instruction, which is only valid
    /// until the next decode through the same decoder.
    fn decode_step(&mut self, va: u64, track_writes: bool) -> Option<Step> {
        let index = self.region_index(va)?;
        // Copied out of the decoder (`Instruction` is `Copy`) so the borrow
        // ends here and the info factory — another field of `self` — can run.
        let (insn, raw) = {
            let decoder = self.decoder(index)?;
            let insn = decoder.decode(va)?;
            (insn, *decoder.last())
        };
        let mut writes_gprs = 0u16;
        if track_writes {
            for used in self
                .info
                .info_options(&raw, InstructionInfoOptions::NO_MEMORY_USAGE)
                .used_registers()
            {
                if matches!(
                    used.access(),
                    OpAccess::Write
                        | OpAccess::CondWrite
                        | OpAccess::ReadWrite
                        | OpAccess::ReadCondWrite
                ) {
                    if let Some(bit) = gpr_bit(used.register().full_register()) {
                        writes_gprs |= bit;
                    }
                }
            }
        }
        let raw = &raw;
        // Full registers throughout, so `eax` and `rax` compare equal: the
        // chain mixes widths (`movsxd rax, dword ptr [...]`) and comparing the
        // sub-register names would break the match on exactly the form the
        // pattern is written for.
        Some(Step {
            insn,
            mnemonic: raw.mnemonic(),
            op0_register: raw.op0_register().full_register(),
            op1_register: raw.op1_register().full_register(),
            memory_base: raw.memory_base().full_register(),
            memory_index: raw.memory_index().full_register(),
            memory_scale: raw.memory_index_scale(),
            ip_rel_target: raw
                .is_ip_rel_memory_operand()
                .then(|| raw.ip_rel_memory_address()),
            immediate: matches!(
                raw.op1_kind(),
                OpKind::Immediate8
                    | OpKind::Immediate8to16
                    | OpKind::Immediate8to32
                    | OpKind::Immediate8to64
                    | OpKind::Immediate16
                    | OpKind::Immediate32
                    | OpKind::Immediate32to64
            )
            .then(|| raw.immediate(1)),
            condition_code: raw.condition_code(),
            modifies_flags: raw.rflags_modified() != 0,
            writes_gprs,
        })
    }

    /// The cached decoder for a region, created on first use.
    fn decoder(&mut self, index: usize) -> Option<&mut Decoder<'data>> {
        let region = *self.image.regions().get(index)?;
        let slot = self.decoders.get_mut(index)?;
        Some(slot.get_or_insert_with(|| Decoder::new(self.bitness, region.bytes, region.va)))
    }

    /// Index of the region containing `va`, for the decoder cache.
    fn region_index(&self, va: u64) -> Option<usize> {
        let regions = self.image.regions();
        let position = match regions.binary_search_by_key(&va, |region| region.va) {
            Ok(position) => position,
            Err(0) => return None,
            Err(position) => position - 1,
        };
        let region = regions.get(position)?;
        (va >= region.va && va < region.end_va() && region.executable).then_some(position)
    }
}
