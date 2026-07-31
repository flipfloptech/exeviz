//! Communities, their constellation figures, and their names (design §7.8).
//!
//! > **Clustering** is weighted **label propagation** on the undirected call
//! > graph (`CallTarget::Function` edges, weight `count`), and every part of it
//! > is fixed rather than converged: **14 sweeps**, nodes visited in ascending
//! > index order, neighbour-label tallies in a label-sorted `Vec` (never a hash
//! > map), argmax weight with ties to the **lower label**. Each community keeps
//! > its brighter half (3–26 stars — real charts join the visible stars, not
//! > every dwarf) and its figure is a Euclidean **minimum spanning tree** over
//! > those positions (Prim, `O(n²)`, strictly-less comparison so the lowest
//! > index wins a tie) with every edge longer than `0.14 R` cut.
//!
//! Every clause of that paragraph is a determinism decision and every one of
//! them is load-bearing:
//!
//! * **14 sweeps, not convergence.** §10 mechanism 4: a converged label
//!   propagation is a fixpoint search whose iteration count depends on the
//!   input, and two runs that agree on the answer can disagree on how they got
//!   there. Fourteen is enough for the communities to stop moving on every
//!   subject measured and it is the same fourteen on every input.
//! * **Ascending index order.** Label propagation is asynchronous — a node
//!   sees its neighbours' *current* labels — so the visit order is part of the
//!   answer. Ascending `Function::index` is a total order the schema already
//!   guarantees (§3.9).
//! * **A label-sorted `Vec`, never a hash map.** The tally is iterated to find
//!   an argmax, so its order escapes into the output; `clippy.toml` bans the
//!   containers that would make that order unspecified (§10 mechanism 3).
//! * **Ties to the lower label**, and **strictly-less** in Prim. Two edges of
//!   equal length is not a rare case on a lattice-derived point set — it is the
//!   common one — so the comparison decides the picture.

use exeviz_core::features::{CallTarget, Features};

/// §7.8: fourteen sweeps, fixed rather than converged.
pub(super) const SWEEPS: usize = 14;

/// §7.8: a community keeps its brighter half, at least this many stars.
pub(super) const KEEP_MIN: usize = 3;

/// §7.8: …and at most this many. "Real charts join the visible stars, not
/// every dwarf."
pub(super) const KEEP_MAX: usize = 26;

/// §7.8: a figure's edges are cut past `0.14 R`, `R` being the star field's
/// radius.
///
/// > Cutting is what turns a sprawling community into two or three compact
/// > figures instead of one spider.
pub(super) const EDGE_CUT: f64 = 0.14;

/// §7.8: fragments of fewer than three stars are dropped.
pub(super) const FRAGMENT_MIN: usize = 3;

/// §12.3's cap: `labels ≤ 10`, selected by (community weight desc, index asc).
///
/// **What the cap reports is "the plate wanted more than ten names", not "the
/// plate drew ten".** `orrery_labels` binds on the *figure* count, before
/// [`super::draw_labels`] drops a figure whose imports are all already used,
/// whose box collides with a placed label, or whose box crosses the limb — so
/// a render with eleven figures and three drawn names still reports it. That
/// is the right reading of a §12.3 cap (the cap is what was refused, not what
/// survived), and it is why [`SkyStats::labels`](super::SkyStats::labels) is
/// computed differently, as `min(figures, 10)`.
pub(super) const MAX_LABELS: usize = 10;

/// The cap's name in `exeviz:caps` (§7.4.4; §12.3's row order puts labels
/// second).
pub(super) const CAP_LABELS: &str = "orrery_labels";

/// Weighted label propagation over the undirected call graph.
///
/// Returns one label per function, in function-index order. A function with no
/// `CallTarget::Function` edge keeps its own index as its label and is
/// therefore a community of one, which the figure stage then drops — an
/// isolated function is a star, not a constellation.
pub(super) fn propagate(features: &Features) -> Vec<u32> {
    propagate_with(features, SWEEPS)
}

/// [`propagate`] with an explicit sweep count.
///
/// Exists so `fourteen_sweeps_is_a_fixed_count_and_not_a_converged_one` can
/// show that the count is load-bearing: a test that could only call the
/// shipped constant could assert that 14 sweeps produce *an* answer and never
/// that they produce a *different* answer from 13, which is the whole content
/// of §10 mechanism 4 here.
pub(super) fn propagate_with(features: &Features, sweeps: usize) -> Vec<u32> {
    let count = features.code.functions.len();
    let mut labels: Vec<u32> = (0..count)
        .map(|index| u32::try_from(index).unwrap_or(u32::MAX))
        .collect();
    if count == 0 {
        return labels;
    }

    // The undirected adjacency, as a CSR built by counting sort — no hash
    // container anywhere, and the neighbour list of each node is in ascending
    // neighbour order, which is what makes the tally's own order fixed.
    let mut degree = vec![0_u32; count];
    let mut edges: Vec<(u32, u32, u32)> = Vec::new();
    for edge in &features.code.call_edges {
        let CallTarget::Function(to) = edge.to else {
            continue;
        };
        let (from, to) = (edge.from as usize, to as usize);
        if from >= count || to >= count || from == to {
            continue;
        }
        degree[from] += 1;
        degree[to] += 1;
        #[allow(clippy::cast_possible_truncation)]
        edges.push((from as u32, to as u32, edge.count.max(1)));
    }
    let mut offsets = vec![0_usize; count + 1];
    for index in 0..count {
        offsets[index + 1] = offsets[index] + degree[index] as usize;
    }
    let mut cursor = offsets.clone();
    let mut neighbours = vec![(0_u32, 0_u32); offsets[count]];
    for (from, to, weight) in edges {
        neighbours[cursor[from as usize]] = (to, weight);
        cursor[from as usize] += 1;
        neighbours[cursor[to as usize]] = (from, weight);
        cursor[to as usize] += 1;
    }

    // §7.8: fourteen sweeps, ascending index order, label-sorted tally,
    // argmax with ties to the lower label.
    let mut tally: Vec<(u32, u64)> = Vec::new();
    for _ in 0..sweeps {
        for node in 0..count {
            let span = &neighbours[offsets[node]..offsets[node + 1]];
            if span.is_empty() {
                continue;
            }
            tally.clear();
            for (other, weight) in span {
                tally.push((labels[*other as usize], u64::from(*weight)));
            }
            labels[node] = dominant_label(&mut tally);
        }
    }
    labels
}

/// §7.8's argmax: **the heaviest neighbour label, ties to the lower label.**
///
/// `tally` is a scratch `Vec` of `(label, weight)` pairs in whatever order the
/// neighbour list produced; this sorts it by label, sums each label's weight,
/// and takes the argmax with a **strictly greater** comparison — so on a tie
/// the first label to reach the winning weight keeps it, and on a label-sorted
/// tally the first is the lowest.
///
/// A separate function rather than an inline loop for the reason §11.8.1 rule 2
/// gives: the tie rule is a mechanism, and a test that could only reach it
/// through a whole propagation sweep cannot construct a tie at all — label
/// propagation is asynchronous, so by the time a node is visited its
/// neighbours have usually already agreed.
///
/// An empty tally leaves the node's own label alone, which the caller
/// guarantees by never calling with one.
pub(super) fn dominant_label(tally: &mut [(u32, u64)]) -> u32 {
    debug_assert!(!tally.is_empty(), "an isolated node has no tally to take");
    if tally.is_empty() {
        return 0;
    }
    // Sorted by label, so the accumulation below and the argmax after it both
    // walk in one fixed order (§10 mechanism 3).
    tally.sort_unstable_by_key(|(label, _)| *label);
    let mut best_label = tally[0].0;
    let mut best_weight = 0_u64;
    let mut current_label = tally[0].0;
    let mut current_weight = 0_u64;
    for (label, weight) in tally.iter() {
        if *label == current_label {
            current_weight += weight;
        } else {
            if current_weight > best_weight {
                best_weight = current_weight;
                best_label = current_label;
            }
            current_label = *label;
            current_weight = *weight;
        }
    }
    if current_weight > best_weight {
        best_label = current_label;
    }
    best_label
}

/// One community: its label, its member function indices in ascending order,
/// and its weight.
#[derive(Debug, Clone)]
pub(super) struct Community {
    pub(super) label: u32,
    pub(super) members: Vec<u32>,
    /// Σ of the members' brightnesses — §12.3's "community weight desc"
    /// selection order for the label cap.
    pub(super) weight: f64,
}

/// Group the propagated labels into communities, in ascending label order.
///
/// A `Vec` sorted by `(label, member)` rather than a map, for the reason the
/// module docs give: the grouping order reaches the page through the label
/// cap's selection order.
pub(super) fn communities(labels: &[u32], brightness: &[f64]) -> Vec<Community> {
    let mut pairs: Vec<(u32, u32)> = labels
        .iter()
        .enumerate()
        .map(|(index, label)| (*label, u32::try_from(index).unwrap_or(u32::MAX)))
        .collect();
    pairs.sort_unstable();
    let mut out: Vec<Community> = Vec::new();
    for (label, member) in pairs {
        let brightness = brightness.get(member as usize).copied().unwrap_or(0.0);
        match out.last_mut() {
            Some(last) if last.label == label => {
                last.members.push(member);
                last.weight += brightness;
            }
            _ => out.push(Community {
                label,
                members: vec![member],
                weight: brightness,
            }),
        }
    }
    out
}

/// How many of a community's stars a figure joins (§7.8: "its brighter half
/// (3–26 stars)").
pub(super) fn keep_count(size: usize) -> usize {
    size.div_ceil(2).clamp(KEEP_MIN, KEEP_MAX).min(size)
}

/// A Euclidean minimum spanning tree over `points`, by Prim in `O(n²)`.
///
/// Returns the `n − 1` tree edges as index pairs, parent first.
///
/// **Strictly-less, so the lowest index wins a tie** (§7.8). The points are
/// derived from a lattice through an area-preserving map, so equal distances
/// are common rather than exotic, and a `<=` here would make the figure depend
/// on the order the scan happens to reach two equidistant candidates in.
pub(super) fn minimum_spanning_tree(points: &[(f64, f64)]) -> Vec<(usize, usize)> {
    let count = points.len();
    if count < 2 {
        return Vec::new();
    }
    let mut in_tree = vec![false; count];
    let mut best = vec![f64::INFINITY; count];
    let mut parent = vec![0_usize; count];
    let mut edges = Vec::with_capacity(count - 1);
    in_tree[0] = true;
    for index in 1..count {
        best[index] = squared_distance(points[0], points[index]);
        parent[index] = 0;
    }
    for _ in 1..count {
        let mut chosen = usize::MAX;
        let mut chosen_distance = f64::INFINITY;
        for index in 0..count {
            // Strictly less: the first index to reach a distance keeps it.
            if !in_tree[index] && best[index] < chosen_distance {
                chosen_distance = best[index];
                chosen = index;
            }
        }
        if chosen == usize::MAX {
            break;
        }
        in_tree[chosen] = true;
        edges.push((parent[chosen], chosen));
        for index in 0..count {
            if in_tree[index] {
                continue;
            }
            let distance = squared_distance(points[chosen], points[index]);
            if distance < best[index] {
                best[index] = distance;
                parent[index] = chosen;
            }
        }
    }
    edges
}

fn squared_distance(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    dx * dx + dy * dy
}

/// One surviving figure: the member positions it joins and the edges between
/// them, both indexed into the community's own point list.
pub(super) type Fragment = (Vec<usize>, Vec<(usize, usize)>);

/// Split a tree into connected fragments after cutting every edge longer than
/// `limit`, dropping fragments of fewer than [`FRAGMENT_MIN`] stars.
///
/// Returns each surviving fragment as `(member positions, edges)` in ascending
/// order of the fragment's lowest member index — a total order, so two runs
/// draw the figures in the same sequence.
pub(super) fn fragments(
    count: usize,
    edges: &[(usize, usize)],
    points: &[(f64, f64)],
    limit: f64,
) -> Vec<Fragment> {
    let kept: Vec<(usize, usize)> = edges
        .iter()
        .copied()
        .filter(|(a, b)| squared_distance(points[*a], points[*b]) <= limit * limit)
        .collect();

    // Union-find over a `Vec`, walked in index order.
    let mut root: Vec<usize> = (0..count).collect();
    fn find(root: &mut [usize], mut node: usize) -> usize {
        while root[node] != node {
            root[node] = root[root[node]];
            node = root[node];
        }
        node
    }
    for (a, b) in &kept {
        let (ra, rb) = (find(&mut root, *a), find(&mut root, *b));
        if ra != rb {
            // The lower index becomes the root, so the naming below is fixed.
            let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
            root[hi] = lo;
        }
    }

    let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
    for node in 0..count {
        let representative = find(&mut root, node);
        match groups.iter_mut().find(|(key, _)| *key == representative) {
            Some((_, members)) => members.push(node),
            None => groups.push((representative, vec![node])),
        }
    }
    groups.sort_by_key(|(representative, _)| *representative);

    groups
        .into_iter()
        .filter(|(_, members)| members.len() >= FRAGMENT_MIN)
        .map(|(_, members)| {
            let edges: Vec<(usize, usize)> = kept
                .iter()
                .copied()
                .filter(|(a, _)| members.contains(a))
                .collect();
            (members, edges)
        })
        .collect()
}

/// The import a community's members call most, as a constellation name.
///
/// > A figure is named after the import its members call most, first name not
/// > already used on the plate (otherwise every constellation is called
/// > `MALLOC`).
///
/// The tally is a label-sorted `Vec` for the same reason the propagation's is,
/// and the argmax breaks ties toward the lower import index.
pub(super) fn import_ranking(features: &Features, members: &[u32]) -> Vec<u32> {
    let mut tally: Vec<(u32, u64)> = Vec::new();
    for edge in &features.code.call_edges {
        let CallTarget::Import(import) = edge.to else {
            continue;
        };
        if !members.contains(&edge.from) {
            continue;
        }
        match tally.iter_mut().find(|(index, _)| *index == import) {
            Some((_, count)) => *count += u64::from(edge.count.max(1)),
            None => tally.push((import, u64::from(edge.count.max(1)))),
        }
    }
    tally.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(&right.0)));
    tally.into_iter().map(|(import, _)| import).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The MST is a tree, it is minimal, and its tie-breaking is the
    /// documented one.
    ///
    /// The tie case is built on purpose because it is the common one: four
    /// points on a unit square have four edges of length 1 and two of length
    /// √2, so which three the tree takes is decided entirely by the comparison
    /// §7.8 fixes.
    ///
    /// Mutation: relaxing Prim's scan to `<=` fails the tie assertion with
    /// `left: [(0, 2), (2, 3), (0, 1)], right: [(0, 1), (0, 2), (1, 3)]` — the
    /// last equidistant candidate wins instead of the first, so the figure
    /// drawn over a lattice-derived point set changes shape.
    #[test]
    fn the_tree_is_minimal_and_ties_go_to_the_lowest_index() {
        assert!(minimum_spanning_tree(&[]).is_empty());
        assert!(minimum_spanning_tree(&[(0.0, 0.0)]).is_empty());

        let square = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)];
        let tree = minimum_spanning_tree(&square);
        assert_eq!(tree.len(), 3, "a 4-point tree has 3 edges");
        assert_eq!(tree, vec![(0, 1), (0, 2), (1, 3)]);
        // Minimal: the total length is 3 unit edges and no diagonal.
        let total: f64 = tree
            .iter()
            .map(|(a, b)| squared_distance(square[*a], square[*b]).sqrt())
            .sum();
        assert!((total - 3.0).abs() < 1e-12, "total length {total}");

        // A chain: the tree is the chain, in order.
        let chain: Vec<(f64, f64)> = (0..8).map(|index| (f64::from(index), 0.0)).collect();
        let tree = minimum_spanning_tree(&chain);
        assert_eq!(
            tree,
            (1..8).map(|index| (index - 1, index)).collect::<Vec<_>>()
        );

        // Every node is reachable — a tree, not a forest.
        let scattered: Vec<(f64, f64)> = (0..40)
            .map(|index| {
                let angle = f64::from(index) * 0.71;
                (
                    libm::cos(angle) * f64::from(index % 7),
                    libm::sin(angle) * 3.0,
                )
            })
            .collect();
        let tree = minimum_spanning_tree(&scattered);
        assert_eq!(tree.len(), 39);
        let mut seen = [false; 40];
        seen[0] = true;
        for (parent, child) in &tree {
            assert!(
                seen[*parent],
                "edge ({parent}, {child}) precedes its parent"
            );
            seen[*child] = true;
        }
        assert!(seen.iter().all(|value| *value));
    }

    /// Cutting long edges turns one spider into compact figures, and fragments
    /// under three stars are dropped (§7.8).
    ///
    /// Mutation: removing the cut (the length filter always true) fails with
    /// `the cut must split the two clusters / left: 1, right: 2` — the two
    /// clusters and the outlier become one sprawling figure joined by two long
    /// edges, which is the "spider" §7.8 names.
    #[test]
    fn long_edges_are_cut_and_short_fragments_dropped() {
        // Two tight clusters of four, plus one far outlier.
        let mut points: Vec<(f64, f64)> = Vec::new();
        for index in 0..4 {
            points.push((f64::from(index) * 0.01, 0.0));
        }
        for index in 0..4 {
            points.push((1.0 + f64::from(index) * 0.01, 0.0));
        }
        points.push((5.0, 5.0));
        let tree = minimum_spanning_tree(&points);
        let uncut = fragments(points.len(), &tree, &points, f64::INFINITY);
        assert_eq!(
            uncut.len(),
            1,
            "{} figure of {} stars, wanted 2",
            uncut.len(),
            uncut[0].0.len()
        );
        let cut = fragments(points.len(), &tree, &points, 0.14);
        assert_eq!(cut.len(), 2, "the cut must split the two clusters");
        assert!(cut.iter().all(|(members, _)| members.len() == 4));
        // The outlier's fragment is one star and is dropped.
        assert!(cut.iter().all(|(members, _)| !members.contains(&8)));
        // Fragments come back in ascending order of their lowest member.
        assert_eq!(cut[0].0[0], 0);
        assert_eq!(cut[1].0[0], 4);
        // Every kept edge really is short.
        for (_, edges) in &cut {
            for (a, b) in edges {
                assert!(squared_distance(points[*a], points[*b]) <= 0.14 * 0.14);
            }
        }
    }

    /// §7.8's argmax: **ties to the lower label**, and the tally is summed
    /// per label rather than taken pair by pair.
    ///
    /// The tie case is built directly because a propagation sweep cannot
    /// reliably construct one — the updates are asynchronous, so a node's
    /// neighbours have usually already agreed by the time it is visited, which
    /// is what makes the whole-graph version of this test vacuous.
    ///
    /// Mutation: changing the **final** `current_weight > best_weight` to
    /// `>=` fails the first assertion with `left: 9, right: 4` — the last
    /// label to reach the winning weight wins, which on a label-sorted tally is
    /// the higher one. Dropping the `sort_unstable_by_key` fails with the same
    /// numbers on the *split-runs* case, because the two runs of label 4 are
    /// then never summed. Relaxing only the in-loop comparison does **not**
    /// fail: the final one is the tie-breaker, and knowing which of the two
    /// carries the rule is the point of testing it directly.
    #[test]
    fn the_heaviest_label_wins_and_a_tie_goes_to_the_lower() {
        // A clean tie: 4 and 9 both at weight 5.
        assert_eq!(dominant_label(&mut [(9, 5), (4, 5)]), 4);
        // …and it is a tie rather than an accident of order.
        assert_eq!(dominant_label(&mut [(4, 5), (9, 5)]), 4);
        // Split runs of one label are summed, not compared individually.
        assert_eq!(dominant_label(&mut [(4, 3), (9, 5), (4, 3)]), 4);
        // A clear winner wins whatever the order.
        assert_eq!(dominant_label(&mut [(4, 5), (9, 6)]), 9);
        assert_eq!(dominant_label(&mut [(9, 6), (4, 5)]), 9);
        // One neighbour is its own argmax; zero weight is still a label.
        assert_eq!(dominant_label(&mut [(7, 1)]), 7);
        assert_eq!(dominant_label(&mut [(7, 0), (3, 0)]), 3);
    }

    /// A community keeps its brighter half, floored at 3 and capped at 26.
    ///
    /// Mutation: dropping the `.min(size)` returns 3 for a community smaller
    /// than three, which then indexes past the member list; this fails with
    /// `keep 3 of 0 stars`.
    #[test]
    fn a_community_keeps_its_brighter_half_within_the_documented_bounds() {
        for size in 0..200_usize {
            let keep = keep_count(size);
            assert!(keep <= size, "keep {keep} of {size} stars");
            if size >= KEEP_MIN {
                assert!(keep >= KEEP_MIN, "keep {keep} of {size}");
            }
            assert!(keep <= KEEP_MAX);
        }
        assert_eq!(keep_count(6), 3);
        assert_eq!(keep_count(7), 4);
        assert_eq!(keep_count(52), 26);
        assert_eq!(keep_count(1_000), 26);
    }
}
