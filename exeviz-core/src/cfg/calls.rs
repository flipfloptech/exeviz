//! Call-edge aggregation and the 262,144-edge cap (design §4.5.3).
//!
//! # What a call site resolves to
//!
//! §3.5 gives a callee three shapes and this module decides between them from
//! facts the earlier stages already established — never from a guess:
//!
//! | call site | resolves to | from |
//! |---|---|---|
//! | `call rel32` to a discovered function's entry | `Function(index)` | §4.4's function set |
//! | `call rel32` to a thunk's address | `Import(index)` | §4.4.2 seed 4's verified stubs |
//! | `call [rip + disp]` where the slot is an import's | `Import(index)` | `ParsedImport::slot_va` |
//! | anything else, direct or indirect | `Unknown` | §3.5's third variant |
//!
//! The third row is worth naming because it is the one that is not simply
//! "look the address up". A PE compiled without `.plt`-style stubs, and any
//! ELF built with `-fno-plt`, calls straight through the GOT/IAT slot: there
//! is no thunk to find, and the *slot* is the only thing the instruction
//! names. The container already bound that slot to a symbol — it is the same
//! `slot_va` the thunk scan verifies its hits against — so this is a table
//! lookup rather than an inference, and without it every `-fno-plt` binary's
//! import call graph is a heap of `Unknown`.
//!
//! # What is *not* a call site
//!
//! **A tail call.** §4.5.3 says "call sites", `Flow::Jump` is not one, and the
//! §4.4.2 rule that recognizes a tail call ("the target is a known function")
//! is a discovery rule with a `NORMALIZATION_VERSION` on it. Counting jumps
//! here would put a second, differently-shaped copy of that rule in the call
//! graph. The cost is real and bounded: a PLT-tail-call thunk body
//! (`jmp [rip + disp]`) contributes no edge, and neither does a
//! `sibling-call`-optimized `jmp func`.
//!
//! **A syscall.** `syscall`, `sysenter`, `vmcall`, `vmmcall`, `tdcall` and
//! `seamcall` are `FlowControl::Call` to `iced-x86`, which is a statement
//! about the return address rather than about the callee: the callee is the
//! kernel, and the kernel is not a node in this graph. Folding them into
//! `(from, Unknown)` charged every function containing one a `callees_out`
//! (§3.9 step 3) for a callee that does not exist — 0.14% of instructions in
//! user code and far more in a static binary. They are filtered out in
//! [`super::blocks::Walk`], where the mnemonic is in hand; §14.2 already
//! counts them, in `opclass_mix[System]`.
//!
//! A *far* call (`call ptr16:32`) does stay, as `Unknown`: it is a real call
//! to a place this analysis cannot name, which is what `Unknown` means.
//!
//! # Aggregation and the cap
//!
//! Sites fold into one record per `(from, to)` with a saturating count, in a
//! `BTreeMap` so the fold is order-independent and the result comes out
//! sorted. The map itself is bounded before the cap is: a distinct pair needs
//! a distinct call instruction, and §4.4.2 bounds those at 1,048,576.
//!
//! Over 262,144 distinct edges, §4.5.3's selection applies — (count desc,
//! from asc, target rank/index asc), keep the first 262,144 — and
//! `Warning::EdgeCapReached` is emitted. That is the *analysis*-side cap; the
//! mandala's chord cap is a different number reported a different way
//! (§7.2.5), which is why the two have distinct names.

use std::collections::BTreeMap;

use crate::container::ContainerParse;
use crate::disasm::{Flow, Insn};
use crate::discovery::Discovered;
use crate::features::limits::MAX_CALL_EDGES;
use crate::features::{CallEdge, CallTarget};

/// Folds call sites into §3.5's `CallEdge` list.
#[derive(Debug)]
pub(super) struct Aggregator {
    /// Entry VA → provisional `Function::index` (its position in discovery's
    /// output, which is the index the analysis mapping assigns and
    /// `finalize()` rewrites, §3.9).
    functions: BTreeMap<u64, u32>,
    /// Thunk VA → provisional `Import::index`.
    thunks: BTreeMap<u64, u32>,
    /// Import slot VA → provisional `Import::index`.
    slots: BTreeMap<u64, u32>,
    /// `(from, to)` → aggregated call-site count.
    edges: BTreeMap<(u32, CallTarget), u32>,
}

impl Aggregator {
    /// Build the three lookup tables from the earlier stages' output.
    pub(super) fn new(parse: &ContainerParse, discovered: &Discovered) -> Self {
        let mut functions = BTreeMap::new();
        for (position, function) in discovered.functions.iter().enumerate() {
            let Ok(index) = u32::try_from(position) else {
                continue;
            };
            // First-claim ownership makes entry VAs unique (§4.4.2), and
            // `finalize()` rejects a repeat; `or_insert` keeps this total
            // rather than trusting that.
            functions.entry(function.entry_va).or_insert(index);
        }
        let mut thunks = BTreeMap::new();
        for thunk in &discovered.thunks {
            thunks.entry(thunk.va).or_insert(thunk.import);
        }
        let mut slots = BTreeMap::new();
        for (position, import) in parse.imports.iter().enumerate() {
            let Some(slot) = import.slot_va else { continue };
            let Ok(index) = u32::try_from(position) else {
                continue;
            };
            slots.entry(slot).or_insert(index);
        }
        Aggregator {
            functions,
            thunks,
            slots,
            edges: BTreeMap::new(),
        }
    }

    /// Record one function's call sites — [`super::blocks::Walk::calls`],
    /// which has already dropped the ones this stage does not count.
    pub(super) fn record(&mut self, from: u32, calls: &[Insn]) {
        for insn in calls {
            let target = match insn.flow {
                Flow::Call => self.direct(insn.target),
                Flow::IndirectCall => self.indirect(insn.indirect_slot),
                _ => continue,
            };
            let count = self.edges.entry((from, target)).or_insert(0);
            *count = count.saturating_add(1);
        }
    }

    /// A direct call's callee: a thunk first, because a thunk's address is
    /// also inside an executable section and could otherwise be mistaken for
    /// a function this analysis discovered (`.plt` entries are seeded as
    /// functions in some layouts).
    fn direct(&self, target: Option<u64>) -> CallTarget {
        let Some(target) = target else {
            return CallTarget::Unknown;
        };
        if let Some(import) = self.thunks.get(&target) {
            return CallTarget::Import(*import);
        }
        if let Some(function) = self.functions.get(&target) {
            return CallTarget::Function(*function);
        }
        CallTarget::Unknown
    }

    /// An indirect call's callee: known only when the instruction names a
    /// static slot the container bound to an import.
    fn indirect(&self, slot: Option<u64>) -> CallTarget {
        slot.and_then(|slot| self.slots.get(&slot))
            .map_or(CallTarget::Unknown, |import| CallTarget::Import(*import))
    }

    /// The finished edge list in canonical order, and whether §4.5.3's cap
    /// bound it.
    ///
    /// Below the cap this is already sorted by (from asc, target rank asc) —
    /// the `BTreeMap`'s own order, which is §3.9's key — so the common path
    /// does no work at all beyond the drain.
    pub(super) fn finish(self) -> (Vec<CallEdge>, bool) {
        let mut edges: Vec<CallEdge> = self
            .edges
            .into_iter()
            .map(|((from, to), count)| CallEdge { from, to, count })
            .collect();
        if edges.len() <= MAX_CALL_EDGES {
            return (edges, false);
        }
        // §4.5.3's selection: busiest first, then the canonical key, so the
        // survivors are a function of the values and not of the fold order.
        edges.sort_by(|left, right| {
            right
                .count
                .cmp(&left.count)
                .then_with(|| left.from.cmp(&right.from))
                .then_with(|| left.to.cmp(&right.to))
        });
        edges.truncate(MAX_CALL_EDGES);
        edges.sort_by(CallEdge::canonical_cmp);
        (edges, true)
    }
}
