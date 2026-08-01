//! The growth process: call graph → a skeleton of segments in polar space
//! (§7.5, steps 1–4).
//!
//! The organism is **grown, not laid out**. A breadth-first walk from the entry
//! function defines the trunk-to-tip hierarchy; each node inherits an angular
//! wedge sized by the weight of the subtree below it, and its own direction
//! leans back toward its parent's, which is what turns a fan into a branching
//! habit. Radius accumulates along the chain, so tips end at wildly different
//! distances and the silhouette is ragged rather than circular.
//!
//! # The data is not a tree, and that is the whole design
//!
//! §7.5 measured it:
//!
//! | | functions | components | singletons |
//! |---|---|---|---|
//! | `ls` | 327 | 197 | 186 |
//! | `kernel32.dll` | 2,796 | 2,621 | 2,556 |
//! | `bat` | 4,265 | 2,110 | 1,861 |
//!
//! It is **one modest tree plus dust**, and for ELF the entry point calls
//! nothing resolvable at all. Two grafting rules were tried and failed before
//! the third worked, and §7.5 records both so they are not re-derived:
//!
//! 1. hanging the dust off a virtual centre makes **a sunburst of 200
//!    identical spokes** (and weight-proportional wedges give 186 singleton
//!    components 0.1° each and one 300°);
//! 2. grafting by nearest address makes **one bloated limb and ten bald
//!    threads**, because the biggest component covers most of the address
//!    space.
//!
//! The third — [`graft_orphans`] — cuts the orphans into **eleven equal-count
//! contiguous address slices**, one per limb, so every limb gets the same
//! encrustation budget and a limb *is* a region of the binary.
//!
//! # Order of the passes, and why
//!
//! ```text
//! forest → graft → prune to the §12.3 cap → de-comb → weights → wedges → spines
//! ```
//!
//! [`prune_to_cap`] sits **before** [`decomb`] deliberately: pruning contracts
//! dropped nodes and re-parents their kept children, which can push an axis
//! back over five laterals, so the de-comb bound has to be applied to what is
//! actually drawn. It sits **after** [`graft_orphans`] for the same kind of
//! reason: grafting is what decides which limb a component belongs to, and a
//! function dropped by the cap must contribute its mass to *that* limb.

use exeviz_core::features::{CallTarget, Features, Function};

use crate::canvas::Point;
use crate::seed::LayerNoise;

use super::ink;

/// §12.3's cap: **8,192 segments**, selected by (`instr_count` desc,
/// `entry_va` asc).
///
/// Functions past the cap do not vanish — [`prune_to_cap`] adds each one's
/// weight to the segment that would have carried it, "so mass is conserved
/// when detail is not" (§7.5).
pub(super) const MAX_SEGMENTS: usize = 8_192;

/// §7.5, §12.3: the name this cap reports under in `exeviz:caps` (§7.4.4).
pub(super) const CAP_SEGMENTS: &str = "specimen_segments";

/// §7.5: "The 11 largest components become primary limbs".
pub(super) const LIMBS: usize = 11;

/// §7.5: "No axis carries more than 5 laterals".
pub(super) const RAMIFY: usize = 5;

/// §7.5: per-depth segment-length decay.
pub(super) const DEPTH_DECAY: f64 = 0.905;

/// §7.5: girth is `subtree weight ^ 0.40`.
pub(super) const GIRTH_EXPONENT: f64 = 0.40;

/// §7.5: wedge share is `subtree weight ^ 0.55` …
pub(super) const WEDGE_EXPONENT: f64 = 0.55;

/// … "mixed 30% with an equal share".
///
/// The floor of equal shares is the answer to rejected rule 1: straight
/// proportionality gives the singletons 0.1° each.
pub(super) const WEDGE_EQUAL_MIX: f64 = 0.30;

/// Angular bins in [`Skeleton::rim`] — the resolution of the organism's own
/// measured outline, which is what the symbionts are seated on.
pub(super) const RIM_BINS: usize = 1024;

/// One grown segment.
#[derive(Debug, Clone)]
pub(super) struct Node {
    /// Index into `features.code.functions`, or `usize::MAX` for the virtual
    /// root at the capsule.
    pub(super) func: usize,
    /// Index into the node arena.
    pub(super) parent: usize,
    /// Call depth from the entry point.
    pub(super) depth: u32,
    /// Node-arena indices of the children, in draw order.
    pub(super) kids: Vec<usize>,
    /// Weight of the subtree rooted here, including the mass of any function
    /// the §12.3 cap dropped onto it.
    pub(super) weight: f64,
    /// Mass inherited from functions the cap dropped (§7.5's conservation
    /// rule). Zero on every node of an uncapped render.
    pub(super) carried: f64,
    /// Low edge of the angular wedge this subtree owns.
    pub(super) a0: f64,
    /// High edge of the angular wedge this subtree owns.
    pub(super) a1: f64,
    /// Growth direction (also the polar angle of `pos`).
    pub(super) angle: f64,
    /// Distance from the centre.
    pub(super) radius: f64,
    /// Canvas position of the tip.
    pub(super) pos: Point,
    /// Half-width where the segment leaves its parent.
    pub(super) h0: f64,
    /// Half-width at the tip.
    pub(super) h1: f64,
    /// Turns of the terminal crozier: recursion, from the strongly-connected
    /// component this function sits in.
    pub(super) coil: u32,
    /// True when nothing is grown beyond this point.
    pub(super) leaf: bool,
    /// Where along the parent's stem this branch is seated, in `[0, 1]`.
    pub(super) attach: f64,
    /// Radius of that seat.
    pub(super) start_radius: f64,
    /// The drawn spine, parent seat to tip.
    pub(super) spine: Vec<Point>,
}

impl Node {
    fn blank() -> Self {
        Node {
            func: usize::MAX,
            parent: usize::MAX,
            depth: 0,
            kids: Vec::new(),
            weight: 0.0,
            carried: 0.0,
            a0: 0.0,
            a1: crate::canvas::TAU,
            angle: 0.0,
            radius: 0.0,
            pos: Point::new(0.0, 0.0),
            h0: 0.0,
            h1: 0.0,
            coil: 0,
            leaf: true,
            attach: 1.0,
            start_radius: 0.0,
            spine: Vec::new(),
        }
    }
}

/// The grown skeleton.
#[derive(Debug, Clone)]
pub(super) struct Skeleton {
    /// Every node; index 0 is the virtual root at the centre.
    pub(super) nodes: Vec<Node>,
    /// Radius of the furthest point on any spine.
    pub(super) extent: f64,
    /// Furthest tip radius per angular bin — the organism's own measured
    /// outline, for seating the symbionts (§7.5).
    pub(super) rim: Vec<f64>,
    /// Did §12.3's segment cap bind?
    pub(super) segments_capped: bool,
    /// How many functions became segments.
    pub(super) segments: usize,
    /// Components in the call graph's spanning forest (§7.5's table).
    pub(super) components: usize,
    /// Components of exactly one function — the "dust".
    pub(super) singletons: usize,
}

/// The shape parameters of one body plan.
#[derive(Debug, Clone, Copy)]
pub(super) struct Habit {
    /// Radius the bulk of the tips is normalised to.
    pub(super) extent: f64,
    /// Fraction of a parent wedge the children share (the rest is gaps).
    pub(super) packing: f64,
    /// How strongly a child's direction leans back to its parent's.
    pub(super) lean: f64,
    /// Widest half-width, at the trunk.
    pub(super) trunk: f64,
    /// Thinnest half-width, at a tip.
    pub(super) tip: f64,
    /// Radius of the central capsule every limb is seated on.
    pub(super) capsule: f64,
    /// Body-plan harmonics: `(order, amplitude, phase)`, which make the
    /// silhouette lobed instead of circular. Taken from the fingerprint, so
    /// the body plan is the binary's and the organs are the functions'.
    pub(super) lobes: [(f64, f64, f64); 2],
    /// The angular wedge the organism is grown into. Half a plane, because the
    /// plate mirrors it ([`Skeleton::mirrored`]).
    pub(super) wedge: (f64, f64),
}

impl Habit {
    /// Radial reach multiplier at `angle`.
    pub(super) fn lobe(&self, angle: f64) -> f64 {
        let mut k = 1.0;
        for &(order, amp, phase) in &self.lobes {
            k += amp * libm::cos(order * angle + phase);
        }
        k.clamp(0.35, 1.9)
    }
}

/// Grow the skeleton (§7.5 steps 1–4, then the per-segment geometry).
pub(super) fn grow(
    features: &Features,
    centre: Point,
    habit: Habit,
    noise: LayerNoise,
) -> Skeleton {
    grow_with(features, centre, habit, noise, RAMIFY)
}

/// The same growth with §7.5's de-comb bound as a parameter, so the plate's
/// own tests can keep the **un-de-combed** body in the suite as a control
/// (§11.8.1 rule 1). Not reachable from a shipping render: [`grow`] is the
/// only caller outside `cfg(test)`, and it passes [`RAMIFY`].
#[cfg(test)]
pub(super) fn grow_for_test(
    features: &Features,
    centre: Point,
    habit: Habit,
    noise: LayerNoise,
    ramify: usize,
) -> Skeleton {
    grow_with(features, centre, habit, noise, ramify)
}

#[allow(clippy::too_many_lines)]
fn grow_with(
    features: &Features,
    centre: Point,
    habit: Habit,
    noise: LayerNoise,
    ramify: usize,
) -> Skeleton {
    let funcs = &features.code.functions;
    let n = funcs.len();
    if n == 0 {
        return Skeleton {
            nodes: vec![Node::blank()],
            extent: 1.0,
            rim: vec![0.0; RIM_BINS],
            segments_capped: false,
            segments: 0,
            components: 0,
            singletons: 0,
        };
    }

    // --- adjacency, heaviest call first (§7.5 step 1) -----------------------
    let mut selfrec = vec![false; n];
    let mut pairs: Vec<Vec<(u32, u32)>> = vec![Vec::new(); n];
    for edge in &features.code.call_edges {
        let from = edge.from as usize;
        if from >= n {
            continue;
        }
        if let CallTarget::Function(to) = edge.to {
            let to = to as usize;
            if to >= n {
                continue;
            }
            if to == from {
                selfrec[from] = true;
            } else {
                pairs[from].push((edge.count, to as u32));
            }
        }
    }
    for row in &mut pairs {
        row.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    }

    // --- cycles: which functions sit in a non-trivial SCC -------------------
    let scc_size = strongly_connected(&pairs, n);

    // --- roots: the entry first, then unvisited by (in-degree 0, size) ------
    let entry = entry_index(features).unwrap_or(0);
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_unstable_by(|&a, &b| {
        let ka = (funcs[a].callers_in == 0, funcs[a].instr_count);
        let kb = (funcs[b].callers_in == 0, funcs[b].instr_count);
        kb.0.cmp(&ka.0).then(kb.1.cmp(&ka.1)).then(a.cmp(&b))
    });

    // --- breadth-first spanning forest (§7.5 step 1) ------------------------
    let mut nodes: Vec<Node> = vec![Node::blank()];
    let mut seen = vec![false; n];
    let mut components = 0_usize;
    let mut singletons = 0_usize;

    let seed_component = |start: usize, nodes: &mut Vec<Node>, seen: &mut Vec<bool>| {
        if seen[start] {
            return 0_usize;
        }
        seen[start] = true;
        let idx = nodes.len();
        nodes.push(Node {
            func: start,
            parent: 0,
            depth: 1,
            ..Node::blank()
        });
        nodes[0].kids.push(idx);
        let mut size = 1_usize;
        let mut queue = std::collections::VecDeque::from([idx]);
        while let Some(cur) = queue.pop_front() {
            let f = nodes[cur].func;
            let depth = nodes[cur].depth;
            for &(_, to) in &pairs[f] {
                let to = to as usize;
                if seen[to] {
                    continue;
                }
                seen[to] = true;
                size += 1;
                let kid = nodes.len();
                nodes.push(Node {
                    func: to,
                    parent: cur,
                    depth: depth + 1,
                    ..Node::blank()
                });
                nodes[cur].kids.push(kid);
                nodes[cur].leaf = false;
                queue.push_back(kid);
            }
        }
        size
    };

    components += 1;
    if seed_component(entry, &mut nodes, &mut seen) == 1 {
        singletons += 1;
    }
    for &start in &order {
        if !seen[start] {
            components += 1;
            if seed_component(start, &mut nodes, &mut seen) == 1 {
                singletons += 1;
            }
        }
    }

    // --- graft the orphans (§7.5 step 3) ------------------------------------
    graft_orphans(&mut nodes, funcs, LIMBS);

    // --- the §12.3 cap, with the mass conserved -----------------------------
    let segments_capped = prune_to_cap(&mut nodes, funcs, MAX_SEGMENTS);
    let segments = nodes.len() - 1;

    // --- de-comb (§7.5 step 4) ----------------------------------------------
    decomb(&mut nodes, funcs, ramify);

    // --- subtree weight, post-order ------------------------------------------
    let mut post: Vec<usize> = Vec::with_capacity(nodes.len());
    let mut walk = vec![0_usize];
    while let Some(cur) = walk.pop() {
        post.push(cur);
        walk.extend_from_slice(&nodes[cur].kids);
    }
    for &i in post.iter().rev() {
        if i == 0 {
            continue;
        }
        let f = nodes[i].func;
        nodes[i].weight += mass(&funcs[f]) + nodes[i].carried;
        let (p, w) = (nodes[i].parent, nodes[i].weight);
        nodes[p].weight += w;
    }
    // The capsule's own carried mass: a component the cap dropped **whole**
    // has no kept ancestor but the root, and "the segment that would have
    // carried them" is then the centre. Skipping this line loses 12,599.5 of
    // 192,165.8 mass units on a 12,000-function subject — which is what
    // `the_segment_cap_conserves_the_mass_it_stops_drawing` found.
    nodes[0].weight += nodes[0].carried;
    let total = nodes[0].weight.max(1.0);

    // --- angular wedges and polar placement, pre-order -----------------------
    let p95 = percentile_u32(funcs.iter().map(|f| f.instr_count), 0.95).max(1.0);
    let max_callers = percentile_u32(funcs.iter().map(|f| f.callers_in), 0.98).max(1.0);
    let base_len = habit.extent * (1.0 - DEPTH_DECAY) * 1.9;

    nodes[0].pos = centre;
    nodes[0].angle = 0.5 * (habit.wedge.0 + habit.wedge.1);
    nodes[0].a0 = habit.wedge.0;
    nodes[0].a1 = habit.wedge.1;
    nodes[0].radius = habit.capsule;
    nodes[0].start_radius = habit.capsule;

    let mut stack = vec![0_usize];
    while let Some(cur) = stack.pop() {
        let kids = nodes[cur].kids.clone();
        if kids.is_empty() {
            continue;
        }
        let (a0, a1) = (nodes[cur].a0, nodes[cur].a1);
        let span = a1 - a0;
        // §7.5: "wedge share | subtree weight ^0.55, mixed 30% with an equal
        // share". The equal-share floor is what stops rejected rule 1.
        let soften = |w: f64| libm::pow(w.max(1e-9), WEDGE_EXPONENT);
        let kid_total: f64 = kids
            .iter()
            .map(|&k| soften(nodes[k].weight))
            .sum::<f64>()
            .max(1e-9);
        let fair = 1.0 / (kids.len() as f64);

        let mut by_weight = kids.clone();
        by_weight.sort_unstable_by(|&a, &b| {
            nodes[b]
                .weight
                .partial_cmp(&nodes[a].weight)
                .unwrap_or(core::cmp::Ordering::Equal)
                .then(nodes[a].func.cmp(&nodes[b].func))
        });
        let arranged: Vec<usize> = if cur == 0 {
            // §7.5 step 2: limbs are laid out **heaviest-first from the low
            // edge** of the wedge, so the mass grades from a crown at the top
            // down to fine tendrils at the base. Organ-pipe ordering here puts
            // the heaviest limb at the wedge's centre — due east — and the
            // mirror makes a dumbbell.
            by_weight.clone()
        } else {
            // Below the root, organ-pipe: heaviest in the middle of the wedge,
            // light ones on the flanks, so a branch reads as balanced rather
            // than as a list sorted left to right.
            let mut q: std::collections::VecDeque<usize> = std::collections::VecDeque::new();
            for (rank, &k) in by_weight.iter().enumerate() {
                if rank % 2 == 0 {
                    q.push_back(k);
                } else {
                    q.push_front(k);
                }
            }
            q.into_iter().collect()
        };

        let packed = span * habit.packing;
        let gap = if arranged.len() > 1 {
            (span - packed) / (arranged.len() as f64)
        } else {
            0.0
        };

        // (a) wedges and directions.
        let mut a = a0 + gap * 0.5;
        for &k in &arranged {
            let share = packed
                * ((1.0 - WEDGE_EQUAL_MIX) * (soften(nodes[k].weight) / kid_total)
                    + WEDGE_EQUAL_MIX * fair);
            nodes[k].a0 = a;
            nodes[k].a1 = a + share;
            a += share + gap;

            let f = nodes[k].func;
            let fun = &funcs[f];
            let mid = 0.5 * (nodes[k].a0 + nodes[k].a1);
            let half = (nodes[k].a1 - nodes[k].a0) * 0.5;
            // Lean toward the parent's direction, but only *within* the wedge:
            // letting the raw difference through pins every child to the wedge
            // edge nearest its parent, which collapses a subtree into a broom.
            let pull = if cur == 0 {
                // Bias every limb toward the low edge of its wedge — the
                // mirror axis at twelve o'clock — so the two crown limbs meet
                // instead of leaving a notch there.
                -half * 0.42
            } else {
                wrap_pi(nodes[cur].angle - mid).clamp(-half, half) * habit.lean
            };
            // §7.5: lateral bow from `cyclomatic`. Every branch strays and a
            // complex one strays further; with the deviation proportional to
            // cyclomatic alone the many simple functions all take the wedge
            // centre and the limbs comb into parallel tracks.
            let cyc = norm(f64::from(fun.cyclomatic), 26.0);
            let sway = half * (0.30 + 0.50 * cyc) * noise.signed(hash2(f as u64, 0x51));
            nodes[k].angle = (mid + pull + sway).clamp(nodes[k].a0, nodes[k].a1);
        }

        // (b) seats along the parent's stem (§7.5 step 4: children seat
        // **along** the parent's stem, not at its tip; off-axis branches seat
        // low and on-axis branches seat high, which keeps them from crossing).
        let mut by_offset = arranged.clone();
        let axis = if cur == 0 { 0.0 } else { nodes[cur].angle };
        by_offset.sort_unstable_by(|&x, &y| {
            let dx = if cur == 0 {
                0.0
            } else {
                wrap_pi(nodes[x].angle - axis).abs()
            };
            let dy = if cur == 0 {
                0.0
            } else {
                wrap_pi(nodes[y].angle - axis).abs()
            };
            dy.partial_cmp(&dx)
                .unwrap_or(core::cmp::Ordering::Equal)
                .then(nodes[x].func.cmp(&nodes[y].func))
        });
        let m = by_offset.len();
        let lowest = if m > 6 { 0.16 } else { 0.42 };
        for (rank, &k) in by_offset.iter().enumerate() {
            nodes[k].attach = if cur == 0 {
                1.0
            } else if m == 1 {
                0.97
            } else {
                lowest + (0.99 - lowest) * ((rank as f64) / ((m - 1) as f64))
            };
        }

        // (c) reach and girth (§7.5's per-segment table).
        for &k in &arranged {
            let f = nodes[k].func;
            let fun = &funcs[f];
            let seat = if cur == 0 {
                habit.capsule
            } else {
                nodes[cur].start_radius
                    + (nodes[cur].radius - nodes[cur].start_radius) * nodes[k].attach
            };
            let depth = f64::from(nodes[k].depth);
            let decay = libm::pow(DEPTH_DECAY, depth - 1.0);
            // Lanceolate, not parallel-sided: a pinna seated low on the stem is
            // long, one seated near the tip is short. Without this every limb
            // is a bottlebrush sausage of constant width.
            let taper = 1.34 - 0.62 * nodes[k].attach;
            let len = base_len
                * decay
                * taper
                * habit.lobe(nodes[k].angle)
                * (0.30 + 1.55 * norm(f64::from(fun.instr_count), p95))
                * (0.62 + 0.85 * noise.unit(hash2(f as u64, 0x9e)));
            nodes[k].start_radius = seat;
            nodes[k].radius = seat + len.max(habit.extent * 0.005);

            let w = nodes[k].weight / total;
            let girth = libm::pow(w, GIRTH_EXPONENT);
            let callers = 0.72 + 0.42 * norm(f64::from(fun.callers_in), max_callers);
            let h1 = (habit.tip + (habit.trunk - habit.tip) * girth) * callers;
            let parent_h = if cur == 0 { habit.trunk } else { nodes[cur].h1 };
            // Every segment must visibly narrow along its own length, or the
            // organism is drawn in tubing.
            let h0 = (h1 * 2.35).min(parent_h * 0.92).max(h1 * 1.12);
            nodes[k].h1 = h1;
            nodes[k].h0 = h0;
            nodes[k].coil = coil_turns(scc_size[f], selfrec[f], fun.loop_depth_max);
            stack.push(k);
        }
    }

    // --- normalise the reach, then resolve positions -------------------------
    let radii: Vec<f64> = nodes[1..].iter().map(|nd| nd.radius).collect();
    // Normalise on the bulk of the tips, not the furthest: a couple of deep
    // chains would otherwise shrink the whole body to fit themselves in.
    let p82 = percentile_f64(&radii, 0.82).max(1e-6);
    let scale = habit.extent / p82;
    let ceiling = habit.extent * 1.20;
    for nd in &mut nodes[1..] {
        nd.radius = (nd.radius * scale).min(ceiling);
        nd.start_radius = (nd.start_radius * scale).min(ceiling);
        nd.pos = Point::new(
            centre.x + nd.radius * libm::cos(nd.angle),
            centre.y + nd.radius * libm::sin(nd.angle),
        );
    }

    // --- spines, pre-order (a seat must exist before its branch) -------------
    let mut extent: f64 = 0.0;
    let mut rim = vec![0.0_f64; RIM_BINS];
    let mut stack = vec![0_usize];
    while let Some(cur) = stack.pop() {
        for k in nodes[cur].kids.clone() {
            let (seat, tangent) = if cur == 0 {
                (
                    Point::new(
                        centre.x + nodes[k].start_radius * libm::cos(nodes[k].angle),
                        centre.y + nodes[k].start_radius * libm::sin(nodes[k].angle),
                    ),
                    nodes[k].angle,
                )
            } else {
                ink::seat_on(&nodes[cur].spine, nodes[k].attach, nodes[cur].angle)
            };
            let spine = build_spine(
                seat,
                tangent,
                nodes[k].pos,
                nodes[k].angle,
                &funcs[nodes[k].func],
                nodes[k].coil,
                habit,
                noise,
                nodes[k].func as u64,
            );
            for p in &spine {
                let dx = p.x - centre.x;
                let dy = p.y - centre.y;
                let r = (dx * dx + dy * dy).sqrt();
                if r > extent {
                    extent = r;
                }
                let bin = bin_of(libm::atan2(dy, dx));
                if r > rim[bin] {
                    rim[bin] = r;
                }
            }
            nodes[k].spine = spine;
            stack.push(k);
        }
    }
    // The plate mirrors the body about the vertical, so the rim has to know
    // about both halves before the symbionts are seated on it.
    for b in 0..RIM_BINS {
        let a = (b as f64 + 0.5) * crate::canvas::TAU / (RIM_BINS as f64);
        let m = bin_of(core::f64::consts::PI - a);
        rim[b] = rim[b].max(rim[m]);
    }
    smooth_rim(&mut rim);

    Skeleton {
        nodes,
        extent: extent.max(1.0),
        rim,
        segments_capped,
        segments,
        components,
        singletons,
    }
}

/// One function's own mass: `1 + √instr_count`.
///
/// The unit the subtree weights are summed in, and therefore the unit §7.5's
/// conservation rule is stated in.
pub(super) fn mass(func: &Function) -> f64 {
    1.0 + (f64::from(func.instr_count)).sqrt()
}

impl Skeleton {
    /// Scale the whole body about `centre` and then shift it by `dy`.
    ///
    /// Every coordinate the plate draws is polar about `centre`, so a uniform
    /// radial scale plus a translation is exact: no angle moves, and the mirror
    /// axis stays the mirror axis.
    pub(super) fn fit(&mut self, centre: Point, scale: f64, dy: f64) {
        let map = |p: Point| {
            Point::new(
                centre.x + (p.x - centre.x) * scale,
                centre.y + (p.y - centre.y) * scale + dy,
            )
        };
        for nd in &mut self.nodes {
            nd.pos = map(nd.pos);
            nd.radius *= scale;
            nd.start_radius *= scale;
            nd.h0 *= scale;
            nd.h1 *= scale;
            for p in &mut nd.spine {
                *p = map(*p);
            }
        }
        self.extent *= scale;
        for r in &mut self.rim {
            *r *= scale;
        }
    }

    /// The same body reflected about the vertical line `x = cx` (§7.5's
    /// **Authored** bilateral symmetry).
    ///
    /// Haeckel's plates are idealised: he drew the symmetry a real specimen
    /// only approximates. Every function is still grown exactly once — the
    /// *fine* detail (filaments, barbs, blossom jitter) is redrawn from a
    /// different noise salt on the far side, so the two halves answer each
    /// other without being a photocopy.
    pub(super) fn mirrored(&self, cx: f64) -> Skeleton {
        let flip = |p: Point| Point::new(2.0 * cx - p.x, p.y);
        Skeleton {
            nodes: self
                .nodes
                .iter()
                .map(|nd| Node {
                    angle: core::f64::consts::PI - nd.angle,
                    a0: core::f64::consts::PI - nd.a1,
                    a1: core::f64::consts::PI - nd.a0,
                    pos: flip(nd.pos),
                    spine: nd.spine.iter().copied().map(flip).collect(),
                    kids: nd.kids.clone(),
                    ..*nd
                })
                .collect(),
            extent: self.extent,
            rim: self.rim.clone(),
            segments_capped: self.segments_capped,
            segments: self.segments,
            components: self.components,
            singletons: self.singletons,
        }
    }

    /// Every node that ends the body — a drawn tip, and therefore a candidate
    /// for a terminal head — in arena order.
    pub(super) fn tips(&self) -> Vec<usize> {
        (1..self.nodes.len())
            .filter(|&i| self.nodes[i].leaf && self.nodes[i].func != usize::MAX)
            .collect()
    }
}

/// One branch's drawn path: a cubic bowed by cyclomatic complexity, rippled by
/// loop nesting, and finished with a crozier where the function recurses.
#[allow(clippy::too_many_arguments)]
fn build_spine(
    seat: Point,
    tangent: f64,
    tip: Point,
    axis: f64,
    fun: &Function,
    coil: u32,
    habit: Habit,
    noise: LayerNoise,
    id: u64,
) -> Vec<Point> {
    let d = seat.distance(tip);
    if !(d.is_finite() && d > 1e-6) {
        return vec![seat, tip];
    }
    // Leave the seat between the parent's direction and the branch's own.
    let out = tangent + wrap_pi(axis - tangent) * 0.62;
    let cyc = norm(f64::from(fun.cyclomatic), 26.0);
    let bow = d * 0.26 * cyc * noise.signed(hash2(id, 0xb0));
    let c1 = Point::new(
        seat.x + 0.42 * d * libm::cos(out) - bow * libm::sin(out),
        seat.y + 0.42 * d * libm::sin(out) + bow * libm::cos(out),
    );
    let c2 = Point::new(
        tip.x - 0.42 * d * libm::cos(axis) - bow * libm::sin(axis),
        tip.y - 0.42 * d * libm::sin(axis) + bow * libm::cos(axis),
    );

    let unit = habit.extent * 0.0016;
    let base = ((d / (unit * 3.0)) as usize).clamp(10, 110);
    let n = if coil > 0 {
        base.max(30).max(coil as usize * 30).min(360)
    } else {
        base
    };
    let mut pts = ink::sample_cubic(seat, c1, c2, tip, n);

    // Every stroke wanders. A dead-straight line is the loudest tell that a
    // picture was plotted rather than drawn.
    let w1 = noise.signed(hash2(id, 0xd1));
    let w2 = noise.signed(hash2(id, 0xd2));
    let w3 = noise.signed(hash2(id, 0xd3));
    let wander = d * 0.090;
    ink::displace(&mut pts, |u| {
        let e = libm::sin(core::f64::consts::PI * u);
        wander
            * e
            * (w1 * libm::sin(core::f64::consts::PI * u)
                + 0.55 * w2 * libm::sin(2.0 * core::f64::consts::PI * u)
                + 0.30 * w3 * libm::sin(3.4 * core::f64::consts::PI * u))
    });

    // §7.5: ripple along the spine from `loop_depth_max` (amplitude and
    // frequency).
    let loops = f64::from(fun.loop_depth_max);
    if loops > 0.0 {
        let amp = unit * 0.85 * loops * (0.5 + 0.5 * noise.unit(hash2(id, 0xc1)));
        let freq = 1.4 + loops * 0.9;
        ink::displace(&mut pts, |u| {
            amp * libm::sin(crate::canvas::TAU * freq * u) * libm::sin(core::f64::consts::PI * u)
        });
    }

    // §7.5: terminal crozier from SCC size and self-recursion, **gated on
    // segment length**. A helix along the whole segment fills a plate with
    // thousands of cyclic functions with tangled wire (rejected, §7.5); a
    // fiddlehead is one clean gesture, and it can only happen on a branch long
    // enough to carry it.
    if coil > 0 && d > habit.extent * 0.055 {
        let cut = (pts.len() * 3) / 5;
        if cut >= 2 {
            let base = pts[cut];
            let prev = pts[cut - 1];
            let a0 = libm::atan2(base.y - prev.y, base.x - prev.x);
            let side = if noise.unit(hash2(id, 0xf0)) > 0.5 {
                1.0
            } else {
                -1.0
            };
            let turns = f64::from(coil).min(2.6);
            let r0 = d * 0.155;
            let hub = Point::new(
                base.x + r0 * libm::cos(a0 + side * core::f64::consts::FRAC_PI_2),
                base.y + r0 * libm::sin(a0 + side * core::f64::consts::FRAC_PI_2),
            );
            let steps = (30.0 * turns) as usize + 6;
            pts.truncate(cut + 1);
            for k in 1..=steps {
                let t = (k as f64) / (steps as f64);
                let ang = a0 - side * core::f64::consts::FRAC_PI_2
                    + side * crate::canvas::TAU * turns * t;
                let rr = r0 * libm::exp(-1.45 * t);
                pts.push(Point::new(
                    hub.x + rr * libm::cos(ang),
                    hub.y + rr * libm::sin(ang),
                ));
            }
        }
    }
    pts
}

/// Wrap an angle difference into `(-π, π]`.
pub(super) fn wrap_pi(a: f64) -> f64 {
    let tau = crate::canvas::TAU;
    let mut x = a - tau * libm::floor(a / tau);
    if x > core::f64::consts::PI {
        x -= tau;
    }
    x
}

/// §7.5 step 3: fold every component that is not a primary limb onto the
/// armature, in **eleven equal-count contiguous address slices**.
///
/// > Proportional grafting is the honest mapping and it makes a bad picture:
/// > the two big components own nine tenths of the armature, so they collect
/// > nine tenths of the dust and the remaining limbs stay bald threads.
fn graft_orphans(nodes: &mut [Node], funcs: &[Function], limbs: usize) {
    let mut top = nodes[0].kids.clone();
    if top.len() <= limbs {
        return;
    }
    // Primary limbs: the heaviest components by node count, ties by address.
    let sizes: Vec<usize> = top.iter().map(|&k| subtree_len(nodes, k)).collect();
    let mut rank: Vec<usize> = (0..top.len()).collect();
    rank.sort_unstable_by(|&a, &b| {
        sizes[b].cmp(&sizes[a]).then(
            funcs[nodes[top[a]].func]
                .entry_va
                .cmp(&funcs[nodes[top[b]].func].entry_va),
        )
    });
    let keep: std::collections::BTreeSet<usize> =
        rank.iter().take(limbs).map(|&i| top[i]).collect();
    let mut orphans: Vec<usize> = top.iter().copied().filter(|k| !keep.contains(k)).collect();
    orphans.sort_unstable_by_key(|&k| funcs[nodes[k].func].entry_va);
    top.retain(|k| keep.contains(k));
    nodes[0].kids = top;

    let mut limbs: Vec<usize> = nodes[0].kids.clone();
    limbs.sort_unstable_by_key(|&k| funcs[nodes[k].func].entry_va);
    let l = limbs.len();
    if l == 0 || orphans.is_empty() {
        for o in orphans {
            nodes[0].kids.push(o);
        }
        return;
    }
    let per_limb: Vec<Vec<(u64, usize)>> = limbs
        .iter()
        .map(|&root| {
            let mut hosts: Vec<(u64, usize)> = Vec::new();
            let mut walk = vec![root];
            while let Some(cur) = walk.pop() {
                hosts.push((funcs[nodes[cur].func].entry_va, cur));
                walk.extend_from_slice(&nodes[cur].kids);
            }
            hosts.sort_unstable();
            hosts
        })
        .collect();

    let total = orphans.len();
    for (rank, &orphan) in orphans.iter().enumerate() {
        let slice = ((rank * l) / total).min(l - 1);
        let hosts = &per_limb[slice];
        if hosts.is_empty() {
            continue;
        }
        // Position inside the slice maps monotonically along the limb, so file
        // order still runs from a limb's base to its tip.
        let lo = (slice * total) / l;
        let hi = (((slice + 1) * total) / l).max(lo + 1);
        let within = (rank - lo) as f64 / ((hi - lo) as f64);
        let idx = ((within * (hosts.len() as f64)) as usize).min(hosts.len() - 1);
        let host = hosts[idx].1;
        nodes[orphan].parent = host;
        nodes[host].kids.push(orphan);
        nodes[host].leaf = false;
        let base = nodes[host].depth + 1;
        let old = nodes[orphan].depth;
        let mut sub = vec![orphan];
        while let Some(cur) = sub.pop() {
            nodes[cur].depth = nodes[cur].depth - old + base;
            sub.extend_from_slice(&nodes[cur].kids);
        }
    }
}

/// §12.3's segment cap, applied so that **mass is conserved when detail is
/// not** (§7.5).
///
/// The kept set is the top `cap` functions by (`instr_count` desc, `entry_va`
/// asc) — §12.3's selection order, a total order, so a cap binding is a
/// deterministic event. Everything else is *contracted* rather than deleted:
/// a dropped node's own mass is added to its nearest kept ancestor, which is
/// "the segment that would have carried them", and a kept node under a dropped
/// one is re-parented onto that same ancestor so the selection order is
/// honoured exactly.
///
/// Returns whether the cap bound.
fn prune_to_cap(nodes: &mut Vec<Node>, funcs: &[Function], cap: usize) -> bool {
    if nodes.len() <= cap + 1 {
        return false;
    }
    let mut rank: Vec<usize> = (1..nodes.len()).collect();
    rank.sort_unstable_by(|&a, &b| {
        let (fa, fb) = (&funcs[nodes[a].func], &funcs[nodes[b].func]);
        fb.instr_count
            .cmp(&fa.instr_count)
            .then(fa.entry_va.cmp(&fb.entry_va))
    });
    let mut keep = vec![false; nodes.len()];
    keep[0] = true;
    for &i in rank.iter().take(cap) {
        keep[i] = true;
    }

    // Pre-order, so a node's host is resolved before its children ask for it.
    let mut host = vec![0_usize; nodes.len()];
    let mut carried = vec![0.0_f64; nodes.len()];
    let mut kept_kids: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    let mut walk = vec![0_usize];
    let mut visit: Vec<usize> = Vec::with_capacity(nodes.len());
    while let Some(cur) = walk.pop() {
        visit.push(cur);
        for &k in nodes[cur].kids.iter().rev() {
            walk.push(k);
        }
    }
    for &i in &visit {
        if i == 0 {
            continue;
        }
        let anchor = host[nodes[i].parent];
        if keep[i] {
            host[i] = i;
            kept_kids[anchor].push(i);
        } else {
            host[i] = anchor;
            carried[anchor] += mass(&funcs[nodes[i].func]);
        }
    }

    // Compact the arena in pre-order over the kept nodes.
    let mut mapping = vec![usize::MAX; nodes.len()];
    let mut out: Vec<Node> = Vec::with_capacity(cap + 1);
    let mut order = vec![0_usize];
    while let Some(cur) = order.pop() {
        mapping[cur] = out.len();
        let mut node = nodes[cur].clone();
        node.carried = carried[cur];
        node.kids = kept_kids[cur].clone();
        node.leaf = node.kids.is_empty();
        out.push(node);
        for &k in kept_kids[cur].iter().rev() {
            order.push(k);
        }
    }
    for node in &mut out {
        node.kids = node.kids.iter().map(|&k| mapping[k]).collect();
    }
    // Parents and depths, from the compacted child lists.
    out[0].parent = usize::MAX;
    out[0].depth = 0;
    let mut walk = vec![0_usize];
    while let Some(cur) = walk.pop() {
        let depth = out[cur].depth;
        for k in out[cur].kids.clone() {
            out[k].parent = cur;
            out[k].depth = depth + 1;
            walk.push(k);
        }
    }
    *nodes = out;
    true
}

/// §7.5 step 4: cap the number of laterals on any one axis at `k`.
///
/// > A call graph node with sixty callees is a comb, and a comb drawn as a
/// > frond is a bottlebrush.
///
/// Surplus children are redistributed onto their own heaviest siblings in
/// address order, which turns each comb into a tree without inventing or
/// dropping a single function. The capsule is not an axis: the root carries
/// [`LIMBS`] limbs by §7.5 step 2, and this bound is about a *stem*.
fn decomb(nodes: &mut [Node], funcs: &[Function], k: usize) {
    let k = k.max(2);
    let mut queue: std::collections::VecDeque<usize> = std::collections::VecDeque::from([0_usize]);
    while let Some(v) = queue.pop_front() {
        let kids = nodes[v].kids.clone();
        if kids.len() > k && v != 0 {
            // Primaries: the heaviest laterals, measured by subtree size so the
            // choice does not depend on a weight that has not been recomputed.
            let mut by_size: Vec<(usize, usize)> =
                kids.iter().map(|&c| (subtree_len(nodes, c), c)).collect();
            by_size.sort_unstable_by(|a, b| {
                b.0.cmp(&a.0).then(
                    funcs[nodes[a.1].func]
                        .entry_va
                        .cmp(&funcs[nodes[b.1].func].entry_va),
                )
            });
            let primaries: Vec<usize> = by_size.iter().take(k).map(|&(_, c)| c).collect();
            let mut rest: Vec<usize> = by_size.iter().skip(k).map(|&(_, c)| c).collect();
            // Address order, so file neighbours stay neighbours on the branch.
            rest.sort_unstable_by_key(|&c| funcs[nodes[c].func].entry_va);
            let n = rest.len();
            for (rank, &c) in rest.iter().enumerate() {
                let host = primaries[(rank * primaries.len()) / n.max(1)];
                nodes[c].parent = host;
                nodes[host].kids.push(c);
                nodes[host].leaf = false;
            }
            nodes[v].kids = primaries;
        }
        for c in nodes[v].kids.clone() {
            queue.push_back(c);
        }
    }
    // Depths are wrong everywhere below a redistribution; recompute.
    let mut walk = vec![0_usize];
    while let Some(v) = walk.pop() {
        let d = nodes[v].depth;
        for c in nodes[v].kids.clone() {
            nodes[c].depth = d + 1;
            walk.push(c);
        }
    }
}

fn subtree_len(nodes: &[Node], root: usize) -> usize {
    let mut n = 0;
    let mut walk = vec![root];
    while let Some(cur) = walk.pop() {
        n += 1;
        walk.extend_from_slice(&nodes[cur].kids);
    }
    n
}

/// Angular bin for a direction.
pub(super) fn bin_of(angle: f64) -> usize {
    let tau = crate::canvas::TAU;
    let a = angle - tau * libm::floor(angle / tau);
    let i = (a / tau) * (RIM_BINS as f64);
    (i as usize).min(RIM_BINS - 1)
}

/// Circular max-then-mean smoothing, so symbionts sit on a rim that hugs the
/// body instead of on a bare circle.
fn smooth_rim(rim: &mut Vec<f64>) {
    let n = rim.len();
    let reach = 12_usize;
    let spread: Vec<f64> = (0..n)
        .map(|i| (0..=(2 * reach)).fold(0.0_f64, |best, d| best.max(rim[(i + n + d - reach) % n])))
        .collect();
    let win = 26_usize;
    let soft: Vec<f64> = (0..n)
        .map(|i| {
            let sum: f64 = (0..=(2 * win)).map(|d| spread[(i + n + d - win) % n]).sum();
            sum / ((2 * win + 1) as f64)
        })
        .collect();
    *rim = soft;
}

/// Turns of the terminal crozier, from recursion depth.
fn coil_turns(scc: u32, selfrec: bool, loop_depth: u16) -> u32 {
    if scc <= 1 && !selfrec {
        return 0;
    }
    let mut turns = 1;
    if scc > 2 {
        turns += 1;
    }
    if loop_depth >= 3 {
        turns += 1;
    }
    turns.min(3)
}

/// The function that owns the entry VA.
fn entry_index(features: &Features) -> Option<usize> {
    let va = features.input.entry_va;
    let funcs = &features.code.functions;
    funcs
        .iter()
        .position(|f| f.entry_va == va)
        .or_else(|| funcs.iter().position(|f| contains(f, va)))
}

fn contains(f: &Function, va: u64) -> bool {
    f.ranges
        .iter()
        .any(|&(start, len)| va >= start && va < start.saturating_add(len))
}

/// Tarjan, iteratively — SCC size per vertex.
fn strongly_connected(pairs: &[Vec<(u32, u32)>], n: usize) -> Vec<u32> {
    let mut index = vec![u32::MAX; n];
    let mut low = vec![0_u32; n];
    let mut on = vec![false; n];
    let mut stack: Vec<usize> = Vec::new();
    let mut size = vec![1_u32; n];
    let mut counter: u32 = 0;

    for start in 0..n {
        if index[start] != u32::MAX {
            continue;
        }
        let mut work: Vec<(usize, usize)> = vec![(start, 0)];
        while let Some(&mut (v, ref mut pi)) = work.last_mut() {
            if *pi == 0 {
                index[v] = counter;
                low[v] = counter;
                counter += 1;
                stack.push(v);
                on[v] = true;
            }
            let mut recursed = false;
            while *pi < pairs[v].len() {
                let w = pairs[v][*pi].1 as usize;
                *pi += 1;
                if index[w] == u32::MAX {
                    work.push((w, 0));
                    recursed = true;
                    break;
                } else if on[w] {
                    low[v] = low[v].min(index[w]);
                }
            }
            if recursed {
                continue;
            }
            if low[v] == index[v] {
                let mut members: Vec<usize> = Vec::new();
                while let Some(w) = stack.pop() {
                    on[w] = false;
                    members.push(w);
                    if w == v {
                        break;
                    }
                }
                let count = members.len() as u32;
                for w in members {
                    size[w] = count;
                }
            }
            work.pop();
            if let Some(&mut (p, _)) = work.last_mut() {
                low[p] = low[p].min(low[v]);
            }
        }
    }
    size
}

/// `x / cap` softened by a square root, clamped to `[0, 1]`.
pub(super) fn norm(x: f64, cap: f64) -> f64 {
    if cap <= 0.0 {
        return 0.0;
    }
    (x / cap).clamp(0.0, 1.0).sqrt()
}

fn percentile_u32(values: impl Iterator<Item = u32>, q: f64) -> f64 {
    let mut v: Vec<f64> = values.map(f64::from).collect();
    v.sort_unstable_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    pick(&v, q)
}

fn percentile_f64(values: &[f64], q: f64) -> f64 {
    let mut v = values.to_vec();
    v.sort_unstable_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    pick(&v, q)
}

fn pick(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let i = ((sorted.len() - 1) as f64) * q.clamp(0.0, 1.0);
    sorted[i as usize]
}

/// Two indices folded into one noise index (§6.3: the index is the element's
/// identity, never its position in an iteration).
pub(super) fn hash2(a: u64, b: u64) -> u64 {
    a.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ b.wrapping_mul(0xbf58_476d_1ce4_e5b9)
}
