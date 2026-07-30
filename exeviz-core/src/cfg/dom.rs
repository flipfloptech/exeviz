//! Dominators and natural loops (design §4.5.2).
//!
//! Cooper–Harvey–Kennedy's iterative dominator algorithm over reverse
//! post-order, then natural loops from the back edges it exposes, then
//! `loop_depth_max`. Everything here is **iterative**: the depth-first walk
//! that produces the post-order carries its own stack, the dominator solver
//! is a fixpoint loop, and the loop-body flood is a worklist. A crafted CFG
//! with a hundred thousand blocks in one chain would blow a recursive
//! implementation's stack, and §9.6 says no panics on hostile input.
//!
//! # Bounds
//!
//! §4.5.2 fixes one cap — 64 dominator passes — and that cap alone does not
//! bound the work, because a pass is `O(edges × dominator-tree depth)` and
//! both terms are inputs. So every inner step is charged to
//! [`Budget::step`](super::Budget) as well: the post-order walk, each
//! predecessor visit, each hop of `intersect`, each dominance test and each
//! block popped by a loop flood. When the budget refuses, the partial result
//! stands and `BudgetExhausted` is reported (§9.5) — deterministically,
//! because functions are processed in a fixed order and every loop here
//! iterates over an index range or a sorted list.
//!
//! # What "no natural loops" means
//!
//! A back edge is `n → h` with `h` dominating `n`. Irreducible flow has none,
//! so it contributes no loops and `loop_depth_max` underestimates rather than
//! failing — §4.5.2 says exactly this. Blocks the entry cannot reach take no
//! part at all: they have no dominator, so no edge into them can be a back
//! edge.
//!
//! # Nesting depth
//!
//! §4.5.2 defines `loop_depth_max` as the deepest header-containment
//! nesting. It is computed as the largest number of loop bodies that contain
//! any one block. For the properly nested loops a reducible CFG produces —
//! two natural loops with different headers are disjoint or nested — those
//! two quantities are the same number, and this one costs `O(Σ body sizes)`
//! instead of `O(headers²)`.

use super::blocks::Cfg;
use super::Budget;

/// §4.5.2's fixed iteration cap. Convergence on a real CFG takes two or three
/// passes; sixty-four is far beyond any of them, and reaching it is a
/// `BudgetExhausted` event with the partial dominator tree standing.
const MAX_DOMINATOR_PASSES: u32 = 64;

/// No dominator (yet, or ever — an unreachable block).
const NONE: u32 = u32::MAX;

/// Compressed adjacency: `targets[offsets[b]..offsets[b + 1]]`.
#[derive(Debug, Default)]
struct Adjacency {
    offsets: Vec<u32>,
    targets: Vec<u32>,
}

impl Adjacency {
    /// Successors from the sorted edge list; predecessors from the same list
    /// by counting sort, which keeps both builds `O(blocks + edges)` and
    /// order-independent.
    fn build(blocks: usize, edges: &[(u32, u32)], reverse: bool) -> Self {
        let mut counts = vec![0u32; blocks + 1];
        for &(from, to) in edges {
            let key = if reverse { to } else { from } as usize;
            if let Some(slot) = counts.get_mut(key + 1) {
                *slot = slot.saturating_add(1);
            }
        }
        for index in 1..counts.len() {
            counts[index] = counts[index].saturating_add(counts[index - 1]);
        }
        let offsets = counts.clone();
        let mut cursor = counts;
        let mut targets = vec![0u32; edges.len()];
        for &(from, to) in edges {
            let (key, value) = if reverse { (to, from) } else { (from, to) };
            let Some(slot) = cursor.get_mut(key as usize) else {
                continue;
            };
            let position = *slot as usize;
            *slot = slot.saturating_add(1);
            if let Some(cell) = targets.get_mut(position) {
                *cell = value;
            }
        }
        Adjacency { offsets, targets }
    }

    fn of(&self, block: u32) -> &[u32] {
        let start = self.offsets.get(block as usize).copied().unwrap_or(0) as usize;
        let end = self
            .offsets
            .get(block as usize + 1)
            .copied()
            .unwrap_or(start as u32) as usize;
        self.targets.get(start..end).unwrap_or(&[])
    }
}

/// `loop_depth_max` for one function's CFG (§4.5.2).
///
/// Returns 0 for a CFG with no natural loops, for an unreachable or absent
/// entry, and for a graph whose analysis the budget stopped — all of which
/// §4.5.2 treats the same way: depth underestimates, never errors.
pub(super) fn loop_depth_max(cfg: &Cfg, budget: &mut Budget) -> u16 {
    let blocks = cfg.block_count();
    let Some(entry) = cfg.entry() else {
        return 0;
    };
    if blocks == 0 || entry as usize >= blocks {
        return 0;
    }
    // Two counting-sort passes over the edge list plus two prefix sums; the
    // work happens inside `build` rather than in a loop here, so it is
    // charged here (§9.6 — a budget on the loops somebody instrumented is not
    // a budget on the work).
    budget.steps(2 * (blocks as u64 + 2 * cfg.edges().len() as u64));
    let successors = Adjacency::build(blocks, cfg.edges(), false);
    let predecessors = Adjacency::build(blocks, cfg.edges(), true);

    let order = reverse_post_order(blocks, entry, &successors, budget);
    let rank = ranks(blocks, &order);
    let idom = dominators(blocks, entry, &order, &rank, &predecessors, budget);
    let loops = back_edges(&order, &successors, &idom, &rank, budget);
    nesting_depth(blocks, &loops, &predecessors, &idom, budget)
}

/// Reverse post-order of the blocks the entry reaches, by an explicit-stack
/// depth-first walk (`rpo[i]` is the `i`-th block; a block absent from it is
/// unreachable).
fn reverse_post_order(
    blocks: usize,
    entry: u32,
    successors: &Adjacency,
    budget: &mut Budget,
) -> Vec<u32> {
    let mut visited = vec![false; blocks];
    let mut stack: Vec<(u32, usize)> = Vec::new();
    let mut post: Vec<u32> = Vec::with_capacity(blocks);
    visited[entry as usize] = true;
    stack.push((entry, 0));
    while let Some((block, cursor)) = stack.pop() {
        if !budget.step() {
            break;
        }
        let edges = successors.of(block);
        if cursor < edges.len() {
            stack.push((block, cursor + 1));
            let next = edges[cursor];
            if let Some(seen) = visited.get_mut(next as usize) {
                if !*seen {
                    *seen = true;
                    stack.push((next, 0));
                }
            }
        } else {
            post.push(block);
        }
    }
    post.reverse();
    post
}

/// Cooper–Harvey–Kennedy over the reverse post-order (§4.5.2).
///
/// `idom[b] == NONE` for every block the order does not contain, and for any
/// block a budget refusal left unprocessed.
fn dominators(
    blocks: usize,
    entry: u32,
    order: &[u32],
    rank: &[u32],
    predecessors: &Adjacency,
    budget: &mut Budget,
) -> Vec<u32> {
    let mut idom = vec![NONE; blocks];
    idom[entry as usize] = entry;

    let mut passes = 0;
    let mut changed = true;
    while changed && passes < MAX_DOMINATOR_PASSES {
        changed = false;
        passes += 1;
        for &block in order.iter().skip(1) {
            if !budget.step() {
                return idom;
            }
            let mut candidate = NONE;
            for &predecessor in predecessors.of(block) {
                if !budget.step() {
                    return idom;
                }
                // A predecessor the entry cannot reach has no opinion about
                // who dominates this block, and neither has one this pass has
                // not reached yet.
                if rank.get(predecessor as usize).copied().unwrap_or(NONE) == NONE
                    || idom.get(predecessor as usize).copied().unwrap_or(NONE) == NONE
                {
                    continue;
                }
                candidate = if candidate == NONE {
                    predecessor
                } else {
                    intersect(candidate, predecessor, &idom, rank, budget)
                };
            }
            if candidate != NONE && idom[block as usize] != candidate {
                idom[block as usize] = candidate;
                changed = true;
            }
        }
    }
    if changed {
        // §4.5.2: the cap bound the result, which stands as it is.
        budget.note_pass_cap();
    }
    idom
}

/// CHK's two-finger walk up the partially built dominator tree.
fn intersect(
    mut left: u32,
    mut right: u32,
    idom: &[u32],
    rank: &[u32],
    budget: &mut Budget,
) -> u32 {
    let rank_of = |block: u32| rank.get(block as usize).copied().unwrap_or(NONE);
    while left != right {
        if !budget.step() {
            return left;
        }
        while rank_of(left) > rank_of(right) {
            if !budget.step() {
                return left;
            }
            let next = idom.get(left as usize).copied().unwrap_or(NONE);
            if next == NONE || next == left {
                return right;
            }
            left = next;
        }
        while rank_of(right) > rank_of(left) {
            if !budget.step() {
                return left;
            }
            let next = idom.get(right as usize).copied().unwrap_or(NONE);
            if next == NONE || next == right {
                return left;
            }
            right = next;
        }
    }
    left
}

/// Reverse-post-order position of each block; `NONE` for a block the entry
/// does not reach.
fn ranks(blocks: usize, order: &[u32]) -> Vec<u32> {
    let mut rank = vec![NONE; blocks];
    for (position, &block) in order.iter().enumerate() {
        if let Some(slot) = rank.get_mut(block as usize) {
            *slot = position as u32;
        }
    }
    rank
}

/// Back edges `(header, tail)`, sorted — `h` dominates `n` for each `n → h`.
///
/// Sorted by header so the loop pass below can group them without a map, and
/// so two runs group them identically.
fn back_edges(
    order: &[u32],
    successors: &Adjacency,
    idom: &[u32],
    rank: &[u32],
    budget: &mut Budget,
) -> Vec<(u32, u32)> {
    let mut found = Vec::new();
    for &block in order {
        for &target in successors.of(block) {
            if !budget.step() {
                return finish(found);
            }
            if dominates(target, block, idom, rank, budget) {
                found.push((target, block));
            }
        }
    }
    finish(found)
}

fn finish(mut edges: Vec<(u32, u32)>) -> Vec<(u32, u32)> {
    edges.sort_unstable();
    edges.dedup();
    edges
}

/// Does `header` dominate `block`? Walks the immediate-dominator chain, which
/// terminates at the entry (whose `idom` is itself) or at an unset one.
///
/// The walk stops as soon as it rises **above** the header in reverse
/// post-order, and that early exit is what keeps this linear rather than
/// quadratic: `idom[b]` always has a strictly smaller RPO rank than `b`, so a
/// forward edge — the overwhelming majority — is refused after one
/// comparison. Without it, a 200,000-block chain costs 200,000 hops per edge
/// and 2 × 10¹⁰ steps for the graph, which the step budget then refuses; the
/// same graph costs 400,000 steps with it (both measured).
fn dominates(header: u32, block: u32, idom: &[u32], rank: &[u32], budget: &mut Budget) -> bool {
    let header_rank = rank.get(header as usize).copied().unwrap_or(NONE);
    let mut current = block;
    loop {
        if current == header {
            return true;
        }
        if !budget.step() {
            return false;
        }
        if rank.get(current as usize).copied().unwrap_or(NONE) <= header_rank {
            return false;
        }
        let next = idom.get(current as usize).copied().unwrap_or(NONE);
        if next == NONE || next == current {
            return false;
        }
        current = next;
    }
}

/// The deepest header containment (§4.5.2).
///
/// One reverse flood per header over the union of its back edges' tails —
/// two back edges to one header are one loop, which is what makes distinct
/// headers' loops nested or disjoint rather than merely overlapping.
fn nesting_depth(
    blocks: usize,
    loops: &[(u32, u32)],
    predecessors: &Adjacency,
    idom: &[u32],
    budget: &mut Budget,
) -> u16 {
    if loops.is_empty() {
        return 0;
    }
    // Generation stamps rather than a fresh bitmap per loop: clearing an
    // `n`-block map for each of `n` headers is the quadratic term this avoids.
    let mut stamp = vec![0u32; blocks];
    let mut depth = vec![0u16; blocks];
    let mut generation = 0u32;
    let mut position = 0usize;
    while position < loops.len() {
        let header = loops[position].0;
        generation += 1;
        let mut stack: Vec<u32> = Vec::new();
        while position < loops.len() && loops[position].0 == header {
            let tail = loops[position].1;
            if tail != header {
                stack.push(tail);
            }
            position += 1;
        }
        let mut body: Vec<u32> = vec![header];
        if let Some(slot) = stamp.get_mut(header as usize) {
            *slot = generation;
        }
        while let Some(block) = stack.pop() {
            if !budget.step() {
                break;
            }
            // Unreachable blocks take no part: they have no dominator, so no
            // edge out of one is a back edge, and counting them here would
            // give a block the entry never reaches a nesting depth.
            if idom.get(block as usize).copied().unwrap_or(NONE) == NONE {
                continue;
            }
            let Some(slot) = stamp.get_mut(block as usize) else {
                continue;
            };
            if *slot == generation {
                continue;
            }
            *slot = generation;
            body.push(block);
            stack.extend_from_slice(predecessors.of(block));
        }
        for block in body {
            if let Some(slot) = depth.get_mut(block as usize) {
                *slot = slot.saturating_add(1);
            }
        }
    }
    depth.into_iter().max().unwrap_or(0)
}
