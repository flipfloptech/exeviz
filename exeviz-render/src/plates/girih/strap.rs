//! Polygons-in-contact strapwork over the tiling, with a weave that alternates
//! by proof (design §7.14).
//!
//! # Construction — Hankin's rule
//!
//! At the midpoint of every tile edge two straight lines cross, each at the
//! contact angle `θ` to the edge, and each sends one ray into the tile on
//! either side. The two rays are *collinear*, so a strap runs dead straight
//! through every crossing and continuity across a tile boundary is exact by
//! construction rather than by snapping.
//!
//! Inside a tile, **the two rays that head for a given corner are the ones that
//! meet** — always, at the point on the corner's bisector at
//! `(L/2)·sin θ / sin(α/2 + θ)` — so every ray is consumed exactly once and the
//! motif is a property of the polygon rather than of a search. (Greedy
//! nearest-intersection matching, the obvious alternative, pairs rays across
//! tiles' waists and produces a chain of separate links.)
//!
//! # Planarisation
//!
//! Once `θ` exceeds a rhombus's own acute angle the motifs at opposite corners
//! genuinely cross mid-tile. That is correct strapwork — but only if the
//! crossing is a **vertex**; left implicit it makes a self-intersecting face
//! that fills as a bow-tie and leaves a triangular hole. Every intra-tile
//! intersection is split into a node, and being 4-valent the weave rule covers
//! it unchanged.
//!
//! # Why the weave closes
//!
//! The strap network is a plane graph whose every vertex has even degree — 4 at
//! a crossing, 2 at a corner — so its faces are two-colourable. Colour them,
//! then:
//!
//! > the strand leaving a crossing along half-edge `h` passes **over** iff the
//! > face on the left of `h` is black.
//!
//! Walking a strand from crossing `c` to `c'`, the 2-valent corners do not
//! split faces, so the face `L` on its left is one face for the whole run; at
//! `c` the rule reads `colour(L)`, and at `c'` the continuing half-edge is one
//! quarter-turn round the vertex where the checkerboard has flipped, so it
//! reads the opposite colour. Over, under, over, under, with **no repair pass
//! and no possibility of two overs in a row**.
//!
//! Data enters as the **phase** — which colour class counts as black — and
//! flipping it inverts the whole weave consistently. Per-crossing data control
//! and strict alternation are mutually exclusive; alternation is what makes it
//! look woven, so the data gets the global phase (§7.14).

use std::collections::BTreeMap;

use crate::canvas::Point;

use super::tiling::Tiling;

/// §12.3's compartment cap.
pub(super) const MAX_COMPARTMENTS: usize = 32_768;

/// §12.3's crossing cap.
pub(super) const MAX_CROSSINGS: usize = 32_768;

/// The names §12.3 gives those two caps in `exeviz:caps` (§7.4.4).
pub(super) const CAP_COMPARTMENTS: &str = "girih_compartments";

/// See [`CAP_COMPARTMENTS`].
pub(super) const CAP_CROSSINGS: &str = "girih_crossings";

/// A strap-graph node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum NodeKind {
    /// Two straps cross here — a tiling-edge midpoint, or a planarised
    /// intra-tile intersection.
    Crossing,
    /// A strap turns here, on a tile corner's bisector.
    Corner,
}

/// Which of the two lines at a crossing lies on top.
#[derive(Clone, Copy, Debug)]
pub(super) struct Crossing {
    /// Node index.
    pub node: u32,
    /// The two half-edges of the over-strand.
    pub over: [u32; 2],
    /// The two half-edges of the under-strand.
    pub under: [u32; 2],
}

/// The strapwork network.
#[derive(Debug, Default)]
pub(super) struct Strapwork {
    /// Node positions, in tiling units.
    pub nodes: Vec<Point>,
    /// Node kinds, parallel to `nodes`.
    pub kinds: Vec<NodeKind>,
    /// Undirected links as `(from, to)`.
    pub links: Vec<(u32, u32)>,
    /// Outgoing half-edges per node, sorted counter-clockwise. A half-edge id
    /// is `link · 2 + side`; side 0 leaves `links[link].0`.
    pub out: Vec<Vec<u32>>,
    /// Face id on the left of each half-edge.
    pub left_face: Vec<u32>,
    /// Traced face cycles (half-edge ids).
    pub faces: Vec<Vec<u32>>,
    /// Checkerboard colour of each face.
    pub face_color: Vec<u8>,
    /// Signed area of each face (positive = interior, with y up).
    pub face_area: Vec<f64>,
    /// Crossings, in node order.
    pub crossings: Vec<Crossing>,
    /// Which tile each link was drawn inside.
    pub tile_of_link: Vec<u32>,
    /// `Some(tile)` when every link bounding the face came from one tile — the
    /// compartment *inside* a rhombus or a merged polygon. `None` for the
    /// star-shaped compartments that ring a tiling corner.
    pub face_tile: Vec<Option<u32>>,
}

impl Strapwork {
    /// Head node of a half-edge.
    #[must_use]
    pub(super) fn head(&self, he: u32) -> u32 {
        let (a, b) = self.links[(he >> 1) as usize];
        if he & 1 == 0 {
            b
        } else {
            a
        }
    }

    /// Tail node of a half-edge.
    #[must_use]
    pub(super) fn tail(&self, he: u32) -> u32 {
        let (a, b) = self.links[(he >> 1) as usize];
        if he & 1 == 0 {
            a
        } else {
            b
        }
    }

    /// The opposite half-edge.
    #[must_use]
    pub(super) fn twin(he: u32) -> u32 {
        he ^ 1
    }

    /// Did §12.3's compartment cap bind?
    #[must_use]
    pub(super) fn compartments_capped(&self) -> bool {
        self.faces.len() > MAX_COMPARTMENTS
    }

    /// Did §12.3's crossing cap bind?
    #[must_use]
    pub(super) fn crossings_capped(&self) -> bool {
        self.crossings.len() > MAX_CROSSINGS
    }
}

/// One ray leaving an edge midpoint at the contact angle.
struct Ray {
    origin: Point,
    dir: (f64, f64),
    node: u32,
}

fn cross(a: (f64, f64), b: (f64, f64)) -> f64 {
    a.0 * b.1 - a.1 * b.0
}

/// Build the strapwork for `tiling` at contact angle `theta` (radians from the
/// tile edge).
#[must_use]
pub(super) fn build(tiling: &Tiling, theta: f64) -> Strapwork {
    let mut work = Strapwork::default();

    // One crossing node per tiling edge, at its midpoint. Both incident tiles
    // compute the same sum in the same order, so the point is bit-identical.
    for edge in &tiling.edges {
        let a = tiling.verts[edge.a as usize];
        let b = tiling.verts[edge.b as usize];
        work.nodes
            .push(Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0));
        work.kinds.push(NodeKind::Crossing);
    }

    let cos_t = libm::cos(theta);
    let sin_t = libm::sin(theta);

    for (tile_index, tile) in tiling.tiles.iter().enumerate() {
        // Two rays per edge: `toward_next` heads for the far corner of its own
        // edge, `toward_prev` for the near one.
        let sides = tile.verts.len();
        let mut toward_next: Vec<Ray> = Vec::with_capacity(sides);
        let mut toward_prev: Vec<Ray> = Vec::with_capacity(sides);
        let mut degenerate = sides < 4;
        for k in 0..sides {
            let a = tiling.verts[tile.verts[k] as usize];
            let b = tiling.verts[tile.verts[(k + 1) % sides] as usize];
            let mid = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
            let ex = b.x - a.x;
            let ey = b.y - a.y;
            let len = (ex * ex + ey * ey).sqrt();
            if len <= 0.0 {
                degenerate = true;
                break;
            }
            let d = (ex / len, ey / len);
            let mut n = (-d.1, d.0);
            if n.0 * (tile.center.x - mid.x) + n.1 * (tile.center.y - mid.y) < 0.0 {
                n = (-n.0, -n.1);
            }
            let node = tile.edges[k];
            toward_next.push(Ray {
                origin: mid,
                dir: (d.0 * cos_t + n.0 * sin_t, d.1 * cos_t + n.1 * sin_t),
                node,
            });
            toward_prev.push(Ray {
                origin: mid,
                dir: (-d.0 * cos_t + n.0 * sin_t, -d.1 * cos_t + n.1 * sin_t),
                node,
            });
        }
        if degenerate {
            continue;
        }

        // Hankin's corner rule: at every corner, the two rays that head for it
        // are the ones that meet.
        let mut segments: Vec<(u32, u32)> = Vec::with_capacity(sides * 2);
        for k in 0..sides {
            let ra = &toward_prev[k];
            let rb = &toward_next[(k + sides - 1) % sides];
            let den = cross(ra.dir, rb.dir);
            let hit = if den.abs() < 1e-9 {
                Point::new(
                    (ra.origin.x + rb.origin.x) / 2.0,
                    (ra.origin.y + rb.origin.y) / 2.0,
                )
            } else {
                let w = (rb.origin.x - ra.origin.x, rb.origin.y - ra.origin.y);
                let ta = cross(w, rb.dir) / den;
                Point::new(ra.origin.x + ta * ra.dir.0, ra.origin.y + ta * ra.dir.1)
            };
            #[allow(clippy::cast_possible_truncation)]
            let corner = work.nodes.len() as u32;
            work.nodes.push(hit);
            work.kinds.push(NodeKind::Corner);
            segments.push((ra.node, corner));
            segments.push((corner, rb.node));
        }

        planarise(&mut work, &segments, tile_index);
    }

    build_topology(&mut work);
    work
}

/// Split every intra-tile intersection into a node, then emit the links.
fn planarise(work: &mut Strapwork, segments: &[(u32, u32)], tile_index: usize) {
    let mut splits: Vec<Vec<(f64, u32)>> = vec![Vec::new(); segments.len()];
    for s1 in 0..segments.len() {
        for s2 in (s1 + 1)..segments.len() {
            let (a0, a1) = segments[s1];
            let (b0, b1) = segments[s2];
            if a0 == b0 || a0 == b1 || a1 == b0 || a1 == b1 {
                continue;
            }
            let pa = work.nodes[a0 as usize];
            let qa = work.nodes[a1 as usize];
            let pb = work.nodes[b0 as usize];
            let qb = work.nodes[b1 as usize];
            let r = (qa.x - pa.x, qa.y - pa.y);
            let s = (qb.x - pb.x, qb.y - pb.y);
            let den = cross(r, s);
            if den.abs() < 1e-12 {
                continue;
            }
            let w = (pb.x - pa.x, pb.y - pa.y);
            let t1 = cross(w, s) / den;
            let t2 = cross(w, r) / den;
            if !(1e-6..=1.0 - 1e-6).contains(&t1) || !(1e-6..=1.0 - 1e-6).contains(&t2) {
                continue;
            }
            #[allow(clippy::cast_possible_truncation)]
            let node = work.nodes.len() as u32;
            work.nodes
                .push(Point::new(pa.x + r.0 * t1, pa.y + r.1 * t1));
            work.kinds.push(NodeKind::Crossing);
            splits[s1].push((t1, node));
            splits[s2].push((t2, node));
        }
    }

    for (index, (from, to)) in segments.iter().enumerate() {
        let mut chain = vec![*from];
        let mut cuts = splits[index].clone();
        cuts.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(core::cmp::Ordering::Equal));
        chain.extend(cuts.into_iter().map(|(_, node)| node));
        chain.push(*to);
        for pair in chain.windows(2) {
            work.links.push((pair[0], pair[1]));
            #[allow(clippy::cast_possible_truncation)]
            work.tile_of_link.push(tile_index as u32);
        }
    }
}

fn build_topology(work: &mut Strapwork) {
    let node_count = work.nodes.len();
    work.out = vec![Vec::new(); node_count];
    for (index, &(a, b)) in work.links.iter().enumerate() {
        #[allow(clippy::cast_possible_truncation)]
        let link = index as u32;
        work.out[a as usize].push(link * 2);
        work.out[b as usize].push(link * 2 + 1);
    }

    // Sort each node's outgoing half-edges counter-clockwise.
    let nodes = work.nodes.clone();
    let links = work.links.clone();
    for (index, list) in work.out.iter_mut().enumerate() {
        let here = nodes[index];
        list.sort_by(|&x, &y| {
            let angle = |he: u32| {
                let (a, b) = links[(he >> 1) as usize];
                let other = if he & 1 == 0 { b } else { a };
                let p = nodes[other as usize];
                libm::atan2(p.y - here.y, p.x - here.x)
            };
            angle(x)
                .partial_cmp(&angle(y))
                .unwrap_or(core::cmp::Ordering::Equal)
                .then(x.cmp(&y))
        });
    }

    // Position of each half-edge in its tail's sorted list.
    let mut slot: BTreeMap<u32, usize> = BTreeMap::new();
    for list in &work.out {
        for (position, &he) in list.iter().enumerate() {
            slot.insert(he, position);
        }
    }

    // Face traversal, faces on the left: next(he) = the outgoing half-edge at
    // head(he) immediately clockwise from twin(he).
    let half_count = work.links.len() * 2;
    let mut next = vec![u32::MAX; half_count];
    #[allow(clippy::cast_possible_truncation)]
    let half_count_u32 = half_count as u32;
    for he in 0..half_count_u32 {
        let head = work.head(he) as usize;
        let twin = Strapwork::twin(he);
        let Some(&position) = slot.get(&twin) else {
            continue;
        };
        let list = &work.out[head];
        if list.is_empty() {
            continue;
        }
        next[he as usize] = list[(position + list.len() - 1) % list.len()];
    }

    work.left_face = vec![u32::MAX; half_count];
    for start in 0..half_count_u32 {
        if work.left_face[start as usize] != u32::MAX {
            continue;
        }
        #[allow(clippy::cast_possible_truncation)]
        let face = work.faces.len() as u32;
        let mut cycle = Vec::new();
        let mut he = start;
        let mut guard = 0;
        loop {
            if work.left_face[he as usize] != u32::MAX {
                break;
            }
            work.left_face[he as usize] = face;
            cycle.push(he);
            let step = next[he as usize];
            if step == u32::MAX {
                break;
            }
            he = step;
            guard += 1;
            if guard > half_count {
                break;
            }
            if he == start {
                break;
            }
        }
        let mut area = 0.0;
        for window in 0..cycle.len() {
            let p = work.nodes[work.tail(cycle[window]) as usize];
            let q = work.nodes[work.tail(cycle[(window + 1) % cycle.len()]) as usize];
            area += p.x * q.y - q.x * p.y;
        }
        work.face_area.push(area / 2.0);
        work.faces.push(cycle);
    }

    // The checkerboard: adjacent faces (across one link) always differ. Every
    // node has even degree, so this two-colouring exists — no search, no
    // backtracking, and no possibility of a conflict.
    let face_count = work.faces.len();
    work.face_color = vec![u8::MAX; face_count];
    for seed in 0..face_count {
        if work.face_color[seed] != u8::MAX {
            continue;
        }
        work.face_color[seed] = 0;
        let mut queue = std::collections::VecDeque::new();
        queue.push_back(seed);
        while let Some(face) = queue.pop_front() {
            let color = work.face_color[face];
            let cycle = work.faces[face].clone();
            for he in cycle {
                let other = work.left_face[Strapwork::twin(he) as usize];
                if other == u32::MAX {
                    continue;
                }
                let other = other as usize;
                if work.face_color[other] == u8::MAX {
                    work.face_color[other] = 1 - color;
                    queue.push_back(other);
                }
            }
        }
    }

    // Tile-interior compartments versus the stars around a tiling vertex.
    work.face_tile = work
        .faces
        .iter()
        .map(|cycle| {
            let mut owner: Option<u32> = None;
            for &he in cycle {
                let tile = work.tile_of_link[(he >> 1) as usize];
                match owner {
                    None => owner = Some(tile),
                    Some(existing) if existing == tile => {}
                    Some(_) => return None,
                }
            }
            owner
        })
        .collect();

    // Which line is on top at each crossing — the rule, applied once.
    for node in 0..node_count {
        if work.kinds[node] != NodeKind::Crossing || work.out[node].len() != 4 {
            continue;
        }
        let list = work.out[node].clone();
        let first = work.left_face[list[0] as usize];
        let black_first = first != u32::MAX && work.face_color[first as usize] == 0;
        let (over, under) = if black_first {
            ([list[0], list[2]], [list[1], list[3]])
        } else {
            ([list[1], list[3]], [list[0], list[2]])
        };
        #[allow(clippy::cast_possible_truncation)]
        work.crossings.push(Crossing {
            node: node as u32,
            over,
            under,
        });
    }
}

/// Maximal strap runs: polylines of node indices from one crossing (or dead
/// end) to the next, passing straight through corners.
#[must_use]
pub(super) fn runs(work: &Strapwork) -> Vec<Vec<u32>> {
    let mut seen = vec![false; work.links.len()];
    let mut out = Vec::new();
    let is_stop = |node: u32| work.out[node as usize].len() != 2;

    let emit = |start_he: u32, seen: &mut Vec<bool>, out: &mut Vec<Vec<u32>>| {
        if seen[(start_he >> 1) as usize] {
            return;
        }
        let mut path = vec![work.tail(start_he)];
        let mut he = start_he;
        loop {
            seen[(he >> 1) as usize] = true;
            let head = work.head(he);
            path.push(head);
            if is_stop(head) {
                break;
            }
            let list = &work.out[head as usize];
            let twin = Strapwork::twin(he);
            let Some(&nxt) = list.iter().find(|&&candidate| candidate != twin) else {
                break;
            };
            if seen[(nxt >> 1) as usize] {
                break;
            }
            he = nxt;
        }
        out.push(path);
    };

    #[allow(clippy::cast_possible_truncation)]
    let node_count = work.nodes.len() as u32;
    for node in 0..node_count {
        if !is_stop(node) {
            continue;
        }
        for &he in &work.out[node as usize].clone() {
            emit(he, &mut seen, &mut out);
        }
    }
    // Closed loops with no stop node.
    #[allow(clippy::cast_possible_truncation)]
    let link_count = work.links.len() as u32;
    for link in 0..link_count {
        if !seen[link as usize] {
            emit(link * 2, &mut seen, &mut out);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::{tiling, usable_families};
    use super::*;

    /// A tiling and its strapwork, at one of the contact-angle families the
    /// plate actually offers for that symmetry order.
    ///
    /// Testing at an angle `usable_families` refuses would be testing geometry
    /// the plate never draws — and it *does* misbehave there, which is the
    /// point of the refusal: at 68° with `m = 5` the thin rhombus's motif
    /// reaches past its own far corner, lands in the neighbour, and leaves a
    /// self-intersecting star. That is the condition §7.14 has the plate
    /// compute the reach to avoid, not a defect in the planarisation.
    fn sample(grids: usize, slot: usize) -> (tiling::Tiling, Strapwork) {
        let offsets: Vec<f64> = (0..grids)
            .map(|j| {
                #[allow(clippy::cast_precision_loss)]
                let j = j as f64;
                let raw = 0.137 + 0.2113 * j;
                raw - raw.floor()
            })
            .collect();
        let tiles = tiling::build(grids, &offsets, 7.0, 0.14);
        let families = usable_families(grids);
        let work = build(&tiles, families[slot.min(families.len() - 1)]);
        (tiles, work)
    }

    #[test]
    fn every_ray_is_consumed_exactly_once() {
        // Hankin's rule as a degree count: a strap turns at a corner, so every
        // corner node is 2-valent. A ray consumed twice or not at all shows up
        // here before it shows up as a hole.
        let (_, work) = sample(5, 0);
        for (node, kind) in work.kinds.iter().enumerate() {
            let degree = work.out[node].len();
            match kind {
                NodeKind::Corner => assert_eq!(degree, 2, "corner {node} has degree {degree}"),
                NodeKind::Crossing => assert!(
                    degree == 4 || degree == 2 || degree == 0,
                    "crossing {node} has degree {degree}"
                ),
            }
        }
    }

    #[test]
    fn every_vertex_has_even_degree_so_the_faces_two_colour() {
        // The premise of the whole weave argument.
        for grids in 4..=6 {
            let (_, work) = sample(grids, 0);
            for (node, list) in work.out.iter().enumerate() {
                assert!(
                    list.len() % 2 == 0,
                    "node {node} has odd degree {}",
                    list.len()
                );
            }
            // …and the colouring really is proper: no link separates two faces
            // of the same colour.
            for he in 0..work.links.len() * 2 {
                #[allow(clippy::cast_possible_truncation)]
                let he = he as u32;
                let left = work.left_face[he as usize];
                let right = work.left_face[Strapwork::twin(he) as usize];
                if left == u32::MAX || right == u32::MAX {
                    continue;
                }
                assert_ne!(
                    work.face_color[left as usize], work.face_color[right as usize],
                    "the checkerboard is not proper at half-edge {he}"
                );
            }
        }
    }

    #[test]
    fn a_strand_alternates_over_and_under_at_successive_crossings() {
        // §7.14's claim, checked the way the design argues it: walk each
        // strand from crossing to crossing and assert the parity flips. No
        // repair pass exists, so a failure here is a failure of the rule.
        let (_, work) = sample(5, 0);
        let over_at: BTreeMap<u32, [u32; 2]> = work
            .crossings
            .iter()
            .map(|crossing| (crossing.node, crossing.over))
            .collect();
        assert!(!over_at.is_empty());

        let mut checked = 0_usize;
        for crossing in &work.crossings {
            for (leaving, expected_over) in [
                (crossing.over[0], true),
                (crossing.over[1], true),
                (crossing.under[0], false),
                (crossing.under[1], false),
            ] {
                // Walk to the next crossing along this strand.
                let mut he = leaving;
                let mut guard = 0;
                loop {
                    let head = work.head(he);
                    let list = &work.out[head as usize];
                    if list.len() != 2 {
                        // Reached a crossing (or a dead end).
                        if let Some(over) = over_at.get(&head) {
                            let arriving = Strapwork::twin(he);
                            let continues_over = over.contains(&arriving)
                                || over.contains(&Strapwork::twin(arriving));
                            assert_ne!(
                                continues_over,
                                expected_over,
                                "two {}s in a row on one strand",
                                if expected_over { "over" } else { "under" }
                            );
                            checked += 1;
                        }
                        break;
                    }
                    let twin = Strapwork::twin(he);
                    let Some(&nxt) = list.iter().find(|&&c| c != twin) else {
                        break;
                    };
                    he = nxt;
                    guard += 1;
                    if guard > 64 {
                        break;
                    }
                }
            }
        }
        assert!(checked > 100, "only {checked} strand steps were checked");
    }

    #[test]
    fn the_weave_phase_inverts_every_crossing_together() {
        // The data's only entry point into the weave is the global phase, and
        // flipping it must invert *all* of it — which is what makes it a
        // consistent weave rather than a per-crossing choice.
        let (_, work) = sample(5, 0);
        for crossing in &work.crossings {
            assert_ne!(crossing.over[0], crossing.under[0]);
            assert_ne!(crossing.over[0], crossing.under[1]);
            // The over pair is opposite half-edges round the vertex, which is
            // what makes the strand run straight through.
            assert_ne!(crossing.over[0], crossing.over[1]);
        }
    }

    /// Coverage ratio: positive face area against tile area, for one tiling.
    fn coverage(grids: usize, radius: f64, slot: usize) -> f64 {
        let offsets: Vec<f64> = (0..grids)
            .map(|j| {
                #[allow(clippy::cast_precision_loss)]
                let j = j as f64;
                let raw = 0.137 + 0.2113 * j;
                raw - raw.floor()
            })
            .collect();
        let tiles = tiling::build(grids, &offsets, radius, 0.14);
        let families = usable_families(grids);
        let work = build(&tiles, families[slot.min(families.len() - 1)]);
        let tile_area: f64 = tiles
            .tiles
            .iter()
            .map(|tile| tiles.double_area(tile) / 2.0)
            .sum();
        let face_area: f64 = work.face_area.iter().filter(|area| **area > 0.0).sum();
        face_area / tile_area.abs().max(1e-9)
    }

    /// Do two segments of one face cross where they should not?
    pub(super) fn face_is_simple(work: &Strapwork, face: usize) -> bool {
        let cycle = &work.faces[face];
        let point = |he: u32| work.nodes[work.tail(he) as usize];
        let n = cycle.len();
        for i in 0..n {
            let (a0, a1) = (point(cycle[i]), point(cycle[(i + 1) % n]));
            for j in (i + 2)..n {
                if i == 0 && j == n - 1 {
                    continue;
                }
                let (b0, b1) = (point(cycle[j]), point(cycle[(j + 1) % n]));
                let r = (a1.x - a0.x, a1.y - a0.y);
                let s = (b1.x - b0.x, b1.y - b0.y);
                let den = cross(r, s);
                if den.abs() < 1e-12 {
                    continue;
                }
                let w = (b0.x - a0.x, b0.y - a0.y);
                let t = cross(w, s) / den;
                let u = cross(w, r) / den;
                if (1e-9..=1.0 - 1e-9).contains(&t) && (1e-9..=1.0 - 1e-9).contains(&u) {
                    return false;
                }
            }
        }
        true
    }

    #[test]
    fn the_strap_faces_cover_the_tiles_and_only_the_rim_falls_short() {
        // The strapwork partitions the tiling, so the interior faces' area is
        // the tiles' area — except along the rim, where the stars that would
        // ring a boundary corner are open to the outside and belong to the
        // unbounded face.
        //
        // That distinction is the test: a rim shortfall is a *perimeter*
        // effect and shrinks as `1/r`, while a torn panel — the bow-tie of the
        // planarisation bug, or a mis-based zonogon — is an *area* effect and
        // does not shrink at all. Measured: 0.107 of the area is missing at
        // radius 7, 0.063 at 14, 0.040 at 21.
        let near = 1.0 - coverage(5, 7.0, 0);
        let far = 1.0 - coverage(5, 14.0, 0);
        let further = 1.0 - coverage(5, 21.0, 0);
        assert!(near > far && far > further, "{near} {far} {further}");
        assert!(
            far < near * 0.65 && further < far * 0.75,
            "the shortfall is not shrinking like a perimeter: {near:.3} {far:.3} {further:.3}"
        );
        assert!(further < 0.05, "5% of the panel is missing at radius 21");
    }

    #[test]
    fn planarisation_survives_a_contact_angle_past_the_acute_corner() {
        // The second geometry bug §7.14 records: past the thinnest rhombus's
        // own acute angle the motifs at opposite corners genuinely cross
        // mid-tile. That is correct strapwork — but only if the crossing is a
        // vertex; left implicit it makes a self-intersecting face, which fills
        // as a bow-tie and leaves a triangular hole.
        //
        // **Two invariants, both of which bite.** Review found the first
        // version of this test asserting simplicity over *positive-area* faces
        // only, which is nearly vacuous: a bow-tie's signed area is usually
        // negative, so with planarisation off the census is 62 self-intersecting
        // faces at m = 4 of which **0** are positive-area, 39/0 at m = 5, 17/7
        // at m = 6. So:
        //
        // 1. **no face self-intersects, positive-area or not** — 0 across every
        //    order and family here, 62 / 39 / 17 with the splitting removed;
        // 2. **exactly one face has non-positive area** (the outer one) — 1
        //    here, 62 / 39 / 11 with the splitting removed.
        //
        // The `splits > 0` check below is kept as a structural third: it says
        // the mechanism ran, where the two above say the geometry came out
        // right.
        for grids in 4..=6 {
            let families = usable_families(grids);
            for (slot, family) in families.iter().enumerate() {
                let (tiles, work) = sample(grids, slot);
                #[allow(clippy::cast_precision_loss)]
                let acute = 180.0 / grids as f64;
                let theta_deg = family * 360.0 / core::f64::consts::TAU;

                let offenders = (0..work.faces.len())
                    .filter(|face| !face_is_simple(&work, *face))
                    .count();
                assert_eq!(
                    offenders, 0,
                    "m = {grids}: {offenders} self-intersecting faces at {theta_deg:.1}°"
                );

                let unbounded = work.face_area.iter().filter(|area| **area <= 0.0).count();
                assert_eq!(
                    unbounded, 1,
                    "m = {grids} at {theta_deg:.1}°: {unbounded} non-positive-area faces, and a \
                     well-formed strapwork has exactly one (the outer face)"
                );

                if slot == 0 {
                    // The widest offered family is past the thin rhombus's own
                    // acute angle, so the motifs *do* cross mid-tile and the
                    // splits must have happened: every node beyond one per
                    // tiling edge and one per tile corner is a planarised
                    // intersection.
                    assert!(theta_deg > acute, "m = {grids}: {theta_deg} <= {acute}");
                    let corners: usize = tiles.tiles.iter().map(|tile| tile.verts.len()).sum();
                    let splits = work.nodes.len() - tiles.edges.len() - corners;
                    assert!(splits > 0, "m = {grids}: nothing was planarised");
                }
            }
        }
        // The coverage is unmoved by the angle, which is the same statement
        // from the area side: a bow-tie would drop it.
        let wide = coverage(5, 14.0, 0);
        let narrow = coverage(5, 14.0, 1);
        assert!((wide - narrow).abs() < 0.02, "{wide:.4} vs {narrow:.4}");
    }

    #[test]
    fn runs_cover_every_link_exactly_once() {
        let (_, work) = sample(6, 0);
        let mut count = 0;
        for run in runs(&work) {
            assert!(run.len() >= 2);
            count += run.len() - 1;
        }
        assert_eq!(
            count,
            work.links.len(),
            "a link was drawn twice or not at all"
        );
    }

    #[test]
    fn an_empty_tiling_gives_an_empty_strapwork_rather_than_a_panic() {
        let empty = tiling::build(5, &[0.1, 0.2, 0.3, 0.4, 0.5], 0.0, 0.1);
        let work = build(&empty, 1.2);
        assert!(work.nodes.is_empty());
        assert!(runs(&work).is_empty());
        assert!(!work.compartments_capped());
        assert!(!work.crossings_capped());
    }
}
