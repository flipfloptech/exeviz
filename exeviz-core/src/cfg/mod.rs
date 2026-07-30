//! CFG metrics (design §4.5) — the stage between discovery and
//! classification.
//!
//! Discovery (§4.4) says *which* bytes are code and who owns them. This stage
//! says what that code **is**: how many basic blocks each function has, how
//! they are wired, how deeply its loops nest, what mixture of opcode classes
//! it is made of, and who it calls. Those are the numbers both plates read —
//! ring 4's arc color and the tapestry's tint are the dominant opcode class
//! (§7.2.4, §7.3.5), the hub's chords are the call graph (§7.2.5) — and the
//! numbers §5.5's sketch summarizes.
//!
//! | field (§3.5) | produced by |
//! |---|---|
//! | `basic_blocks`, `cfg_edges`, `cyclomatic` | `blocks` (§4.5.1) |
//! | `loop_depth_max` | `dom` (§4.5.2) |
//! | `branch_count`, `opclass_mix_b64`, `len_hist` | `blocks` + `opclass` (§14.2) |
//! | `code.call_edges`, `code.opclass_totals` | `calls` (§4.5.3) |
//!
//! # Determinism
//!
//! Functions are processed in discovery order, which is phase 1 to
//! completion, then phase 2 (§4.4.2) — so a run with `--no-prologue-scan`
//! spends this stage's budgets on exactly the same phase-1 functions in
//! exactly the same order as a run without it, and a flag cannot move a
//! canonical function's metrics. Inside a function, every collection is a
//! `Vec` indexed by position, a `BTreeMap`, or a sorted list with a total
//! order; there is no `HashMap` and no parallelism (§10 mechanism 3).
//!
//! # Budgets bound work, not output
//!
//! Two counters, both global across the file, both charged for work that
//! produces nothing:
//!
//! * **instructions** — one per decode, capped at
//!   [`MAX_DECODED_INSTRUCTIONS`]. It cannot bind on a well-formed run and
//!   that is deliberate: this stage re-decodes exactly the instructions
//!   §4.4.2 already charged for, so its total is bounded by discovery's own.
//!   The counter exists so a future producer that walks something else has to
//!   pay for it.
//! * **steps** — one per unit of graph work: a leader test, an edge, a
//!   post-order visit, a predecessor examined, a hop of CHK's `intersect`, a
//!   dominance test, a block popped by a loop flood. §4.5.2's 64-pass cap
//!   alone does not bound the dominator solver, because one pass costs
//!   `O(edges × dominator-tree depth)` and a crafted CFG controls both. A
//!   complete graph on 4,096 blocks is 16.7 million edges and would run for
//!   minutes under the pass cap alone; under `MAX_CFG_STEPS` it stops and
//!   warns.
//!
//! Either refusal sets `BudgetExhausted` (§9.5) and leaves the partial result
//! standing, which is deterministic because the traversal order is fixed.
//!
//! # What §5's identity inherits
//!
//! Per function: `basic_blocks`, `cfg_edges`, `cyclomatic`, `loop_depth_max`,
//! `branch_count`, the 16-lane `opclass_mix_b64` and the 15-bin `len_hist`,
//! plus the whole-binary `opclass_totals` and the aggregated `call_edges`
//! (from which `finalize()` derives `callees_out`, `callers_in` and
//! `Import::call_count`). §5.5's sketch lanes and §5.3's per-function hash
//! are the two things this stage deliberately does **not** touch:
//! `norm_hash` is still the placeholder discovery left.

mod blocks;
mod calls;
mod dom;
mod image;
mod opclass;
mod opclass_table;

#[cfg(test)]
mod tests;

use crate::container::ContainerParse;
use crate::disasm::Bitness;
use crate::discovery::Discovered;
use crate::features::limits::{
    INSTR_LEN_HIST_LEN, MAX_CALL_EDGES, MAX_DECODED_INSTRUCTIONS, OPCLASS_COUNT,
};
use crate::features::{CallEdge, Function, Warning, WarningCode};

/// Graph-work steps this stage may spend across a whole file.
///
/// Sized from measurement against the worst case a *real* input can reach.
/// §4.4.2 caps discovery at 1,048,576 decoded instructions, so no binary can
/// present more blocks than that, and real code costs **7–10 steps per
/// instruction** — which puts the real ceiling near 10 million. Measured on
/// this stage as it stands (instrumenting `run_bounded`; every figure is the
/// counter, not an estimate):
///
/// | input | instructions | steps |
/// |---|---:|---:|
/// | `libclang-cpp.so.22.1` | 1,048,576 | 9,813,546 |
/// | `libwebkit2gtk-4.1.so` | 1,048,576 | 9,794,133 |
/// | `php` | 1,048,564 | 9,333,606 |
/// | `libLLVM.so.22.1` | 1,048,573 | 9,219,067 |
/// | `node` | 1,048,576 | 8,831,529 |
/// | `libcrypto.so.3` | 994,526 | 6,723,324 |
/// | `libstdc++.so.6` | 396,759 | 3,349,533 |
/// | `/usr/bin/ls` | 28,836 | 269,288 |
///
/// So 2²⁶ is **6.8×** the worst input measured, and it costs about 0.17 s of
/// array indexing when a hostile CFG actually reaches it (a 100,000-way join
/// does, in 0.19 s end to end). It is a bound that stops a quadratic
/// dominator input, not a limit real code approaches.
///
/// Re-derive it after changing what this stage charges for — the first
/// version of this comment quoted 6.3M, which was measured before the
/// adjacency-build, block-assignment and edge-sort charges were added, and
/// was 35% low as a result.
const MAX_CFG_STEPS: u64 = 67_108_864;

/// Everything §4.5 produces.
#[derive(Debug)]
pub struct CfgMetrics {
    /// One entry per discovered function, in discovery order.
    pub functions: Vec<FunctionMetrics>,
    /// §4.5.3's aggregated call graph, capped and in canonical order.
    pub call_edges: Vec<CallEdge>,
    /// §3.5's whole-binary opcode-class totals.
    pub opclass_totals: [u64; OPCLASS_COUNT],
    /// `BudgetExhausted` and `EdgeCapReached` (§3.7).
    pub warnings: Vec<Warning>,
}

/// The §3.5 fields this stage owns, for one function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionMetrics {
    /// Basic blocks (§4.5.1). At least 1 for a function with claimed bytes.
    pub basic_blocks: u32,
    /// Distinct intra-function edges (§4.5.1).
    pub cfg_edges: u32,
    /// §4.5.1's closed form over the two above.
    pub cyclomatic: u32,
    /// Natural-loop nesting depth (§4.5.2).
    pub loop_depth_max: u16,
    /// Conditional branches.
    pub branch_count: u32,
    /// Opcode-class mixture, indexed by `OpClass` (§14.2).
    pub opclass_mix: [u32; OPCLASS_COUNT],
    /// Instruction lengths 1..=15.
    pub len_hist: [u32; INSTR_LEN_HIST_LEN],
}

impl FunctionMetrics {
    /// The values a function with no decoded instructions has.
    ///
    /// One block and no edges — **not** zero blocks. A function exists
    /// because it claimed bytes (§4.4.2 discards a descent that claimed
    /// none), so it has at least one block whatever this stage managed to
    /// decode, and `0 − 0 + 2 = 2` is the false cyclomatic number §3.9's
    /// verification would otherwise force into the sidecar. Reachable only
    /// through a budget refusal, which cannot happen on a well-formed run
    /// (see the module docs on the instruction counter).
    #[must_use]
    fn minimal() -> Self {
        FunctionMetrics {
            basic_blocks: 1,
            cfg_edges: 0,
            cyclomatic: 1,
            loop_depth_max: 0,
            branch_count: 0,
            opclass_mix: [0; OPCLASS_COUNT],
            len_hist: [0; INSTR_LEN_HIST_LEN],
        }
    }
}

impl CfgMetrics {
    /// No Tier 2: an unsupported ISA (§9.2), no discovered functions, or
    /// `--raw-salvage` (§4.10).
    #[must_use]
    pub fn none(functions: usize) -> Self {
        CfgMetrics {
            functions: vec![FunctionMetrics::minimal(); functions],
            call_edges: Vec::new(),
            opclass_totals: [0; OPCLASS_COUNT],
            warnings: Vec::new(),
        }
    }
}

/// Run §4.5 over one container's discovery output.
///
/// `data` is the whole input file; the address-space view is rebuilt from the
/// container's tables through the same §4.8 rule discovery used, so this
/// stage reads no file offset of its own.
#[must_use]
pub fn run(parse: &ContainerParse, data: &[u8], discovered: &Discovered) -> CfgMetrics {
    run_bounded(parse, data, discovered, Budget::default())
}

/// [`run`] with the budget supplied, so a test can watch a refusal happen
/// instead of asserting that a 16-million-step ceiling exists.
fn run_bounded(
    parse: &ContainerParse,
    data: &[u8],
    discovered: &Discovered,
    mut budget: Budget,
) -> CfgMetrics {
    let mut metrics = CfgMetrics::none(discovered.functions.len());
    let Some(bitness) = Bitness::for_arch(&parse.arch) else {
        return metrics;
    };
    if discovered.functions.is_empty() {
        return metrics;
    }

    let mut image = image::Image::build(parse, data, bitness);
    let mut aggregator = calls::Aggregator::new(parse, discovered);

    for (position, function) in discovered.functions.iter().enumerate() {
        let walk = blocks::walk(&mut image, &mut budget, function);
        let graph = blocks::Cfg::build(&walk, function, &mut budget);
        let loop_depth_max = dom::loop_depth_max(&graph, &mut budget);

        // A function that claimed bytes has at least one block; see
        // `FunctionMetrics::minimal`.
        let basic_blocks = u32::try_from(graph.block_count())
            .unwrap_or(u32::MAX)
            .max(1);
        let cfg_edges = u32::try_from(graph.edge_count()).unwrap_or(u32::MAX);
        for (total, count) in metrics.opclass_totals.iter_mut().zip(walk.mix.iter()) {
            *total = total.saturating_add(u64::from(*count));
        }
        if let Ok(from) = u32::try_from(position) {
            aggregator.record(from, &walk.calls);
        }
        if let Some(slot) = metrics.functions.get_mut(position) {
            *slot = FunctionMetrics {
                basic_blocks,
                cfg_edges,
                cyclomatic: Function::cyclomatic_for(cfg_edges, basic_blocks),
                loop_depth_max,
                branch_count: walk.branch_count,
                opclass_mix: walk.mix,
                len_hist: walk.len_hist,
            };
        }
    }

    let (call_edges, capped) = aggregator.finish();
    metrics.call_edges = call_edges;
    if capped {
        metrics.warnings.push(Warning::new(
            WarningCode::EdgeCapReached,
            format!(
                "the call graph was reduced to the {MAX_CALL_EDGES} busiest edges (§4.5.3); \
                 the render-side chord cap is separate (§7.2.5)"
            ),
        ));
    }
    if budget.hit {
        metrics.warnings.push(Warning::new(
            WarningCode::BudgetExhausted,
            format!(
                "CFG metrics stopped at {MAX_DECODED_INSTRUCTIONS} decoded instructions or \
                 {MAX_CFG_STEPS} graph steps (§4.5.2); the partial metrics stand"
            ),
        ));
    }
    metrics
}

/// The two counters of §4.5, shared by every function in one run.
///
/// Global rather than per-function on purpose: a per-function allowance
/// multiplied by §4.4.2's 65,536-function cap is not a bound on anything, and
/// the deterministic order functions are processed in makes a shared counter
/// reproducible.
#[derive(Debug)]
pub(crate) struct Budget {
    instructions: u64,
    steps: u64,
    /// A budget bound the result (§9.5).
    pub(crate) hit: bool,
}

impl Default for Budget {
    fn default() -> Self {
        Budget {
            instructions: MAX_DECODED_INSTRUCTIONS,
            steps: MAX_CFG_STEPS,
            hit: false,
        }
    }
}

impl Budget {
    /// A budget with the ceilings given, for the refusal tests.
    #[cfg(test)]
    fn with_limits(instructions: u64, steps: u64) -> Self {
        Budget {
            instructions,
            steps,
            hit: false,
        }
    }

    /// Charge one decode. False once the budget is spent.
    fn instruction(&mut self) -> bool {
        if self.instructions == 0 {
            self.hit = true;
            return false;
        }
        self.instructions -= 1;
        true
    }

    /// Charge one unit of graph work. False once the budget is spent.
    fn step(&mut self) -> bool {
        if self.steps == 0 {
            self.hit = true;
            return false;
        }
        self.steps -= 1;
        true
    }

    /// Charge `count` units at once, for the work that happens in one library
    /// call rather than in a loop this module writes — a sort, a dedup, an
    /// adjacency build. Charging them is the difference between a budget on
    /// work and a budget on the loops somebody remembered to instrument.
    fn steps(&mut self, count: u64) -> bool {
        if self.steps < count {
            self.steps = 0;
            self.hit = true;
            return false;
        }
        self.steps -= count;
        true
    }

    /// §4.5.2's 64-pass dominator cap bound a result that had not converged.
    fn note_pass_cap(&mut self) {
        self.hit = true;
    }
}
