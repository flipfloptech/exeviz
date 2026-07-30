//! Basic blocks and intra-function CFG edges (design §4.5.1).
//!
//! # The instruction stream is recovered, not re-derived
//!
//! §4.5.1 builds the CFG "within each function's claimed ranges", and this
//! module takes that literally: it decodes each claimed interval **linearly**,
//! from its first byte, stepping by the decoded length. That reproduces
//! discovery's own instruction stream exactly rather than approximately, and
//! the reason is a property of §4.4.2's claim set rather than a hope:
//!
//! * an interval is claimed one instruction at a time as `[va, va + len)`,
//! * two claims never overlap (`ClaimSet::first_claim_in` refuses), and
//! * intervals are maximal — adjacent claims merge.
//!
//! So a claimed interval is *exactly tiled* by the instructions that claimed
//! it, its first byte is one of their first bytes, and decoding forward from
//! there cannot desynchronize. The alternative — re-running descent's
//! control-flow walk — would duplicate §4.4.2's tail-call, jump-table and
//! ownership rules in a second place, where the two could disagree about what
//! a function contains and only one of them would be the one identity is
//! computed over.
//!
//! The intervals used are [`DiscoveredFunction::claimed_ranges`], which is
//! the *pre-cap* list: §4.4.5's 64-range cap merges narrow gaps, and a merged
//! range spans bytes this function does not own, which is the one thing that
//! would break the tiling argument above.
//!
//! # Leaders (§4.5.1)
//!
//! §4.5.1 names three: the function entry, branch targets, and the
//! instruction following a branch / no-return call / `ret`. Two more fall out
//! of the shape of a real function and are included for the same reason the
//! three are:
//!
//! * **the first instruction of every claimed interval**, because nothing
//!   inside the function falls through into it — the bytes before it belong
//!   to somebody else;
//! * **every jump-table target discovery resolved** ([§4.4.2's bounded
//!   pattern](crate::discovery)), which is a branch target the instruction
//!   itself does not name. Those come across from discovery rather than being
//!   re-derived, again so that the matcher exists once.
//!
//! "Calls-noreturn" is not a distinction this stage can make — no-return is a
//! property of the callee, and the callee is frequently an import — so a call
//! ends no block, which is exactly [`Flow::ends_block`]'s rule and therefore
//! the same rule discovery used.
//!
//! # Edges are a simple digraph
//!
//! `cfg_edges` counts **distinct** `(block, successor)` pairs. The
//! alternative (a multigraph) inflates the cyclomatic number of every
//! `switch` whose cases share a body: a 256-entry jump table with four
//! distinct destinations is four edges here and would be 256 there, which
//! would say a five-block function has a complexity of 252.

use crate::disasm::{Flow, Insn};
use crate::discovery::DiscoveredFunction;
use crate::features::limits::{INSTR_LEN_HIST_LEN, INSTR_LEN_MAX, OPCLASS_COUNT};
use crate::features::OpClass;

use super::image::Image;
use super::opclass;
use super::Budget;

/// One function's decoded instruction stream, plus the tallies §3.5 asks for
/// over it.
#[derive(Debug, Default)]
pub(super) struct Walk {
    /// Every claimed instruction, ascending by address (the claim set is
    /// sorted and each interval is walked forward).
    pub(super) insns: Vec<Insn>,
    /// `opclass_mix_b64`'s pre-encoding form (§3.5, §14.2).
    pub(super) mix: [u32; OPCLASS_COUNT],
    /// `len_hist`: index `i` counts instructions of length `i + 1` (§3.5).
    pub(super) len_hist: [u32; INSTR_LEN_HIST_LEN],
    /// Conditional branches (§3.5's `branch_count`).
    pub(super) branch_count: u32,
    /// The instructions §4.5.3 counts as call sites, in address order.
    ///
    /// A subset of `insns`: the `Flow::Call`/`Flow::IndirectCall` ones **minus
    /// the syscall family**. `syscall`, `sysenter`, `vmcall`, `vmmcall`,
    /// `tdcall` and `seamcall` are `FlowControl::Call` to `iced-x86` — a
    /// statement about the return address — but their callee is the kernel,
    /// which is not a node in the call graph. Left in, each one became a
    /// `(from, Unknown)` edge and cost the function a spurious `callees_out`
    /// (§3.9 step 3); nothing is lost by dropping them, because §14.2 already
    /// counts them in `opclass_mix[System]`. The distinction is made here
    /// rather than in `calls.rs` because this is where the mnemonic is.
    pub(super) calls: Vec<Insn>,
}

/// Decode one function's claimed bytes.
///
/// Stops early only on a budget refusal or on bytes the image no longer maps;
/// both leave a shorter stream, never a desynchronized one, because every
/// interval restarts from its own first byte.
pub(super) fn walk(
    image: &mut Image<'_>,
    budget: &mut Budget,
    function: &DiscoveredFunction,
) -> Walk {
    let mut out = Walk::default();
    for &(start, len) in function.claimed_ranges() {
        let Some(end) = start.checked_add(len) else {
            continue;
        };
        let mut va = start;
        while va < end {
            if !budget.instruction() {
                return out;
            }
            let Some((insn, mnemonic)) = image.decode(va) else {
                break;
            };
            let Some(next) = insn.end_va() else { break };
            // An instruction that leaves the interval is not one of the
            // instructions that claimed it — §4.4.2 never claims a partial
            // one — so the tiling has ended and so has this interval.
            if next > end {
                break;
            }
            let class = opclass::class_of(mnemonic);
            out.mix[class.index()] = out.mix[class.index()].saturating_add(1);
            if let Some(slot) = out
                .len_hist
                .get_mut((insn.len.clamp(1, INSTR_LEN_MAX) - 1) as usize)
            {
                *slot = slot.saturating_add(1);
            }
            if insn.flow == Flow::ConditionalJump {
                out.branch_count = out.branch_count.saturating_add(1);
            }
            // §4.5.3's call sites; see `Walk::calls` for what the second test
            // excludes and why.
            if matches!(insn.flow, Flow::Call | Flow::IndirectCall) && class != OpClass::System {
                out.calls.push(insn);
            }
            out.insns.push(insn);
            va = next;
        }
    }
    out
}

/// A function's control-flow graph over its basic blocks (§4.5.1).
#[derive(Debug, Default)]
pub(super) struct Cfg {
    /// Instruction index each block starts at, ascending.
    first_insn: Vec<u32>,
    /// Distinct `(from, to)` block pairs, sorted.
    edges: Vec<(u32, u32)>,
    /// Block holding the function's entry instruction. `None` only when the
    /// entry address decoded to nothing, which a budget refusal can cause.
    entry: Option<u32>,
}

impl Cfg {
    /// Blocks (§3.5's `basic_blocks`).
    pub(super) fn block_count(&self) -> usize {
        self.first_insn.len()
    }

    /// Distinct intra-function edges (§3.5's `cfg_edges`).
    pub(super) fn edge_count(&self) -> usize {
        self.edges.len()
    }

    /// The sorted edge list, for [`super::dom`].
    pub(super) fn edges(&self) -> &[(u32, u32)] {
        &self.edges
    }

    /// The entry block, when the entry instruction decoded.
    pub(super) fn entry(&self) -> Option<u32> {
        self.entry
    }

    /// A CFG stated directly as a block count and an edge list.
    ///
    /// Test-only, and it exists so that [`super::dom`]'s properties —
    /// nesting, irreducibility, unreachable blocks, a complete graph — can be
    /// checked on the graphs that exhibit them rather than on whatever x86
    /// happens to assemble into. The block bodies are irrelevant to
    /// dominators, so this leaves them empty.
    #[cfg(test)]
    pub(super) fn from_edges(blocks: usize, edges: &[(u32, u32)], entry: u32) -> Self {
        let mut edges = edges.to_vec();
        edges.sort_unstable();
        edges.dedup();
        Cfg {
            first_insn: (0..blocks as u32).collect(),
            edges,
            entry: Some(entry),
        }
    }

    /// Build the CFG of one walked function.
    ///
    /// Every loop here is bounded by the instruction count, the edge count or
    /// the resolved jump-table target count, all of which the discovery
    /// budgets already bound (§4.4.2) — but the sort and dedup at the end are
    /// charged anyway, because "bounded by something else's budget" is how
    /// §9.6's bugs get written.
    pub(super) fn build(walk: &Walk, function: &DiscoveredFunction, budget: &mut Budget) -> Self {
        let insns = &walk.insns;
        if insns.is_empty() {
            return Cfg::default();
        }
        let count = insns.len();
        let mut leader = vec![false; count];
        leader[0] = true;

        // Leader 1 — the first instruction of every claimed interval. The
        // walk emits intervals back to back, so a gap between consecutive
        // instructions is exactly an interval boundary.
        for index in 1..count {
            if !budget.step() {
                break;
            }
            let previous = &insns[index - 1];
            if previous.end_va() != Some(insns[index].va) {
                leader[index] = true;
            }
        }

        // Leader 2 — the entry, which need not be an interval start: a
        // function may claim a branch target below its own entry address, and
        // that claim merges with the entry's interval.
        let entry_index = index_of(insns, function.entry_va);
        if let Some(index) = entry_index {
            leader[index] = true;
        }

        // Leader 3 — the instruction after anything that ends a block, and
        // leader 4 — every named branch target.
        for index in 0..count {
            if !budget.step() {
                break;
            }
            let insn = &insns[index];
            if insn.flow.ends_block()
                && index + 1 < count
                && insn.end_va() == Some(insns[index + 1].va)
            {
                leader[index + 1] = true;
            }
            if matches!(insn.flow, Flow::Jump | Flow::ConditionalJump) {
                if let Some(target) = insn.target.and_then(|va| index_of(insns, va)) {
                    leader[target] = true;
                }
            }
        }

        // Leader 5 — jump-table targets discovery resolved (§4.4.2).
        for &(_, target) in &function.table_targets {
            if !budget.step() {
                break;
            }
            if let Some(index) = index_of(insns, target) {
                leader[index] = true;
            }
        }

        let mut first_insn: Vec<u32> = Vec::new();
        let mut block_of: Vec<u32> = vec![0; count];
        budget.steps(count as u64);
        for index in 0..count {
            if leader[index] {
                first_insn.push(index as u32);
            }
            block_of[index] = (first_insn.len().saturating_sub(1)) as u32;
        }

        let mut edges: Vec<(u32, u32)> = Vec::new();
        for (block, &start) in first_insn.iter().enumerate() {
            if !budget.step() {
                break;
            }
            let block = block as u32;
            let terminator = terminator_of(&first_insn, count, block);
            let insn = &insns[terminator];
            let fall_through = || -> Option<u32> {
                let next = terminator + 1;
                if next < count && insns[next].va == insn.end_va()? {
                    Some(block_of[next])
                } else {
                    None
                }
            };
            let named = |va: Option<u64>| -> Option<u32> {
                index_of(insns, va?).map(|index| block_of[index])
            };
            match insn.flow {
                Flow::ConditionalJump => {
                    edges.extend(named(insn.target).map(|to| (block, to)));
                    edges.extend(fall_through().map(|to| (block, to)));
                }
                Flow::Jump => edges.extend(named(insn.target).map(|to| (block, to))),
                Flow::IndirectJump => {
                    // `table_targets` is sorted by (site, target), so the
                    // entries for this jump are one contiguous run. Found by
                    // binary search rather than by scanning the list per
                    // indirect jump: a function with a hundred dispatches and
                    // four thousand table entries each would otherwise cost
                    // 400,000 comparisons, and the ones that skip are exactly
                    // the work a "charge only what you keep" budget misses
                    // (§9.6).
                    let jump_va = insn.va;
                    let from = function
                        .table_targets
                        .partition_point(|&(site, _)| site < jump_va);
                    for &(site, target) in &function.table_targets[from..] {
                        if site != jump_va || !budget.step() {
                            break;
                        }
                        edges.extend(named(Some(target)).map(|to| (block, to)));
                    }
                }
                Flow::Return | Flow::Trap | Flow::Invalid => {}
                Flow::Sequential | Flow::Call | Flow::IndirectCall => {
                    edges.extend(fall_through().map(|to| (block, to)));
                }
            }
            debug_assert_eq!(block_of[start as usize], block);
        }
        // The sort and dedup are the one piece of work here that is not a
        // loop this module writes, so they are charged explicitly.
        budget.steps(edges.len() as u64);
        edges.sort_unstable();
        edges.dedup();

        Cfg {
            entry: entry_index.map(|index| block_of[index]),
            first_insn,
            edges,
        }
    }
}

/// The index of the last instruction of `block`.
fn terminator_of(first_insn: &[u32], count: usize, block: u32) -> usize {
    let next = first_insn
        .get(block as usize + 1)
        .map_or(count, |start| *start as usize);
    next.saturating_sub(1)
}

/// Index of the instruction that starts at `va`, if one does.
///
/// Binary search over an ascending list: a branch into the middle of an
/// instruction resolves to nothing, which is the honest answer (§9.4).
fn index_of(insns: &[Insn], va: u64) -> Option<usize> {
    insns.binary_search_by_key(&va, |insn| insn.va).ok()
}
