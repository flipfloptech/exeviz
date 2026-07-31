//! de Bruijn multigrid → an exact zonogon tiling (design §7.14).
//!
//! `m` families of parallel lines with normals at `π·j/m`, family `j` at
//! `x·e_j + γ_j ∈ Z`; the dual of the arrangement is a tiling, and each
//! crossing of two grid lines becomes one rhombus with edges `e_j` and `e_l`.
//!
//! > The important property is not the aperiodicity, it is the arithmetic: **a
//! > tile corner is an integer vector `K ∈ Z^m`** and its position is
//! > `Σ K_p·e_p`, so two tiles sharing a corner compute bit-identical
//! > coordinates for it. Nothing accumulates; the tiling does not *nearly*
//! > close; there is no tolerance anywhere in it.
//!
//! # Merging is where the great rosettes come from
//!
//! A pure rhombic tiling has only rhombi and no rosette — one scale of motif,
//! everywhere. The classical decagon is recovered from the *grid* side: when
//! `q > 2` grid lines pass close to one point, the `C(q,2)` rhombi they
//! generate are exactly the rhombic dissection of a **zonogon** with `q`
//! generators, a `2q`-gon; for `q = m` with equally spaced directions that is a
//! regular decagon (`m = 5`) or dodecagon (`m = 6`). So near-concurrent
//! crossings are clustered and the zonogon emitted instead of its pieces — and
//! the shape is *exactly* regular whether or not the concurrency is exact,
//! because the corners are still integer vectors. **The tolerance decides only
//! which rhombi merge, never where a corner lands.**
//!
//! §7.14 refuses the alternative the prototype took, and the refusal is
//! implemented here by omission: forcing exact concurrency by pinning `Σγ_j` to
//! an integer is over-determined, measure zero, and returns a tiling of nothing
//! but rhombi. The offsets arrive as they are drawn.
//!
//! # Two guards, both learned from visible holes
//!
//! A cluster merges only when
//!
//! 1. **all `C(q,2)` pairwise crossings are present** — otherwise the `q`
//!    rhombi do not actually tile the zonogon, and
//! 2. **no grid line from another family passes through the cluster** — the
//!    zonogon's base corner is read off the arrangement cell the cluster sits
//!    in, and a stray line puts different members in different cells, sliding
//!    the merged polygon one edge sideways and tearing a hole in the tiling.
//!
//! Both were found as holes in a rendered panel, which is why they are stated
//! as guards rather than as conditions — and they are tested differently,
//! because they fail differently:
//!
//! * **guard 1** is caught by its consequence: without it a cluster emits a
//!   zonogon *and* the rhombi it is made of, so two tiles land on one centroid
//!   (`the_completeness_guard_keeps_two_tiles_off_one_centroid`);
//! * **guard 2** is caught directly (`…refuses_a_cluster_whose_cell_is_ambiguous`,
//!   on a hand-built cluster with a foreign line through it) and by an A/B on
//!   the tiling it changes (`…changes_the_tiling_it_guards`). It gets a
//!   different treatment because review looked for its defect over 1,200 draws
//!   with the guard off — three orders × five tolerances × eighty offsets — and
//!   found **no** difference in edge sharing, coincident corners or covered
//!   area. The guard is §7.14 normative and it demonstrably changes which
//!   clusters merge; what is *not* demonstrated is a visible defect in the
//!   shipped parameter range, and saying so is better than a test named after a
//!   failure it does not reproduce.

use std::collections::BTreeMap;

use crate::canvas::Point;

/// Most line families this plate ever builds — 12-fold (§7.14).
///
/// `m = 7` (14-fold) is **not offered**: the rhombus set at 7 is varied enough
/// that the strapwork reads as crackle glaze rather than geometry, and the
/// tradition uses 8, 10 and 12 anyway.
pub const MAX_GRIDS: usize = 6;

/// Fewest line families — 8-fold.
pub const MIN_GRIDS: usize = 4;

/// §12.3's tile cap, in tiling order.
pub const MAX_TILES: usize = 8_192;

/// The name §12.3 gives the tile cap in `exeviz:caps` (§7.4.4).
pub(super) const CAP_TILES: &str = "girih_tiles";

/// Floor on the merge tolerance. Exact concurrency lands within about 1e-14 of
/// itself and nothing else comes near, so this is "merge only what is
/// arithmetically the same point".
const CONCURRENCY_EPS: f64 = 1e-7;

/// Ceiling on the merge tolerance: past a third of the grid spacing a cluster
/// is not a near-concurrency, it is two separate vertices being asked to be one.
const MERGE_TOLERANCE_MAX: f64 = 0.34;

/// Largest disc the tiling is ever built over, in tile edges.
///
/// The panel needs about 30; the bound exists so that a hostile parameter
/// cannot ask for a quadratic sweep over a billion grid lines before §12.3's
/// tile cap gets a chance to bind.
const MAX_RADIUS: f64 = 512.0;

/// Largest integer coordinate a corner key holds. The keys are `i16` so that a
/// corner is a small `Copy` array; the clamp is a guard against a hostile
/// radius, not a geometry decision.
const KEY_LIMIT: i64 = 30_000;

/// One tile: a zonogon with `2q` sides.
#[derive(Clone, Debug)]
pub(super) struct Tile {
    /// Corner indices, in ring order.
    pub verts: Vec<u32>,
    /// Edge `k` joins `verts[k]` to `verts[k + 1]`.
    pub edges: Vec<u32>,
    /// How many grid lines met here: 2 for a rhombus, `q` for a `2q`-gon.
    pub order: usize,
    /// For a rhombus, `l − j`: fixes its acute angle at `π·gap/m`.
    pub gap: u8,
    /// Centroid, in tiling units.
    pub center: Point,
}

/// One undirected tiling edge.
#[derive(Clone, Copy, Debug)]
pub(super) struct TEdge {
    /// Lower corner index.
    pub a: u32,
    /// Higher corner index.
    pub b: u32,
}

/// A finished tiling.
#[derive(Debug)]
pub(super) struct Tiling {
    /// Number of line families.
    pub grids: usize,
    /// Corner positions, in tiling units (edge length 1).
    pub verts: Vec<Point>,
    /// Tiles, in tiling order.
    pub tiles: Vec<Tile>,
    /// Edges.
    pub edges: Vec<TEdge>,
    /// Whether §12.3's tile cap bound this tiling.
    pub tiles_capped: bool,
    /// How often each merge guard refused a cluster.
    pub rejections: Rejections,
}

/// How often each of the two merge guards refused a cluster (§7.14).
///
/// Counted rather than inferred, because a guard whose effect nothing observes
/// is a guard nobody can test. Review found the shipped centroid test catching
/// guard **1** and not guard 2 — these counters plus a direct unit test on
/// `no_stray_line` are the repair.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Rejections {
    /// Guard 1: the cluster was missing some of its `C(q,2)` pairwise
    /// crossings, so its `q` rhombi do not tile the zonogon.
    pub incomplete: usize,
    /// Guard 2: a grid line from another family passes through the cluster, so
    /// the arrangement cell its base corner is read from is ambiguous.
    pub stray: usize,
}

/// Which merge guards a build applies.
///
/// `Guards::BOTH` is the only value production uses; the tests build the same
/// tiling with one guard disabled, which is how the A/B in
/// `the_stray_line_guard_changes_the_tiling_it_guards` is honest about what the
/// guard is worth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Guards {
    /// Apply guard 1 (all `C(q,2)` crossings present).
    pub complete: bool,
    /// Apply guard 2 (no stray line through the cluster).
    pub stray: bool,
}

impl Guards {
    /// Both guards — what `build` uses.
    pub(super) const BOTH: Guards = Guards {
        complete: true,
        stray: true,
    };
}

impl Tiling {
    /// Twice the signed area of a tile — the shoelace sum, in tiling units.
    ///
    /// Twice, and unsigned at the call sites that only rank: the factor of two
    /// is a constant and taking it out would be one more division per tile for
    /// a number nothing prints.
    #[must_use]
    pub(super) fn double_area(&self, tile: &Tile) -> f64 {
        let n = tile.verts.len();
        let mut acc = 0.0;
        for k in 0..n {
            let u = self.verts[tile.verts[k] as usize];
            let v = self.verts[tile.verts[(k + 1) % n] as usize];
            acc += u.x * v.y - v.x * u.y;
        }
        acc
    }
}

/// Build the tiling covering a disc of `radius` tiling units.
///
/// Grid crossings within `merge_tolerance` of one another are dualised as a
/// single zonogon, subject to the two guards above.
#[must_use]
pub(super) fn build(grids: usize, offsets: &[f64], radius: f64, merge_tolerance: f64) -> Tiling {
    build_with(grids, offsets, radius, merge_tolerance, Guards::BOTH)
}

/// [`build`], with the guards selectable — the seam the guard tests use.
#[must_use]
fn build_with(
    grids: usize,
    offsets: &[f64],
    radius: f64,
    merge_tolerance: f64,
    guards: Guards,
) -> Tiling {
    let m = grids.clamp(MIN_GRIDS, MAX_GRIDS);
    // A radius that is negative, NaN or absurd reaches here from `Features`
    // arithmetic, and `radius²` would happily accept the first two (§9.6
    // reserves panics for our own bugs, and a tiling of nonsense is not one).
    let radius = if radius.is_finite() {
        radius.clamp(0.0, MAX_RADIUS)
    } else {
        0.0
    };
    let dir = directions(m);
    let gamma: Vec<f64> = (0..m)
        .map(|j| offsets.get(j).copied().unwrap_or(0.0))
        .collect();

    let hits = crossings(m, &dir, &gamma, radius);
    let tolerance = merge_tolerance.clamp(CONCURRENCY_EPS, MERGE_TOLERANCE_MAX);
    let (clusters, rejections) = cluster(&hits, m, &dir, &gamma, tolerance, guards);
    let mut tiling = dualise(m, &dir, &gamma, radius, &clusters);
    tiling.rejections = rejections;
    tiling
}

/// The `m` grid normals, at `π·j/m`.
fn directions(m: usize) -> [(f64, f64); MAX_GRIDS] {
    let mut dir = [(0.0_f64, 0.0_f64); MAX_GRIDS];
    for (j, slot) in dir.iter_mut().enumerate().take(m) {
        #[allow(clippy::cast_precision_loss)]
        let angle = core::f64::consts::PI * (j as f64) / (m as f64);
        *slot = (libm::cos(angle), libm::sin(angle));
    }
    dir
}

/// One grid-line crossing: its position and the two `(family, line)` pairs
/// that made it.
type Hit = (f64, f64, u8, i64, u8, i64);

/// Every crossing inside the disc, in a total order (position, then the two
/// line identities) so that clustering is a deterministic sweep.
fn crossings(m: usize, dir: &[(f64, f64); MAX_GRIDS], gamma: &[f64], radius: f64) -> Vec<Hit> {
    #[allow(clippy::cast_possible_truncation)]
    let kmax = {
        #[allow(clippy::cast_precision_loss)]
        let span = 2.0 * radius / (m as f64);
        span.ceil() as i64 + 3
    };
    let keep = (radius + 2.0) * (radius + 2.0);

    let mut hits: Vec<Hit> = Vec::new();
    for j in 0..m {
        for l in (j + 1)..m {
            let det = dir[j].0 * dir[l].1 - dir[j].1 * dir[l].0;
            if det.abs() < 1e-9 {
                continue;
            }
            for kj in -kmax..=kmax {
                #[allow(clippy::cast_precision_loss)]
                let cj = kj as f64 - gamma[j];
                for kl in -kmax..=kmax {
                    #[allow(clippy::cast_precision_loss)]
                    let cl = kl as f64 - gamma[l];
                    let px = (cj * dir[l].1 - cl * dir[j].1) / det;
                    let py = (dir[j].0 * cl - dir[l].0 * cj) / det;
                    // The dual position scales by m/2 against the arrangement,
                    // so the disc test is applied there rather than here.
                    #[allow(clippy::cast_precision_loss)]
                    let scale = (m as f64) / 2.0;
                    let (ax, ay) = (px * scale, py * scale);
                    if ax * ax + ay * ay > keep {
                        continue;
                    }
                    #[allow(clippy::cast_possible_truncation)]
                    hits.push((px, py, j as u8, kj, l as u8, kl));
                }
            }
        }
    }
    hits.sort_by(|a, b| {
        a.0.partial_cmp(&b.0)
            .unwrap_or(core::cmp::Ordering::Equal)
            .then(a.1.partial_cmp(&b.1).unwrap_or(core::cmp::Ordering::Equal))
            .then((a.2, a.3, a.4, a.5).cmp(&(b.2, b.3, b.4, b.5)))
    });
    hits
}

/// A cluster of near-concurrent crossings: its centre and the `(family, line)`
/// map of the lines that meet there.
type Cluster = (f64, f64, BTreeMap<u8, i64>);

/// Group the *nearly* concurrent crossings, applying both guards.
fn cluster(
    hits: &[Hit],
    m: usize,
    dir: &[(f64, f64); MAX_GRIDS],
    gamma: &[f64],
    tolerance: f64,
    guards: Guards,
) -> (Vec<Cluster>, Rejections) {
    #[allow(clippy::cast_possible_truncation)]
    let bucket_of = |x: f64, y: f64| -> (i64, i64) {
        (
            (x / tolerance).floor() as i64,
            (y / tolerance).floor() as i64,
        )
    };

    let mut buckets: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
    for (index, hit) in hits.iter().enumerate() {
        buckets
            .entry(bucket_of(hit.0, hit.1))
            .or_default()
            .push(index);
    }

    let mut assigned = vec![false; hits.len()];
    let mut clusters: Vec<Cluster> = Vec::new();
    let mut rejections = Rejections::default();
    for seed in 0..hits.len() {
        if assigned[seed] {
            continue;
        }
        let (x0, y0, ..) = hits[seed];
        let key = bucket_of(x0, y0);
        let mut members = Vec::new();
        for dx in -1..=1 {
            for dy in -1..=1 {
                let Some(list) = buckets.get(&(key.0 + dx, key.1 + dy)) else {
                    continue;
                };
                for &candidate in list {
                    if assigned[candidate] {
                        continue;
                    }
                    let (x, y, ..) = hits[candidate];
                    if (x - x0) * (x - x0) + (y - y0) * (y - y0) <= tolerance * tolerance {
                        members.push(candidate);
                    }
                }
            }
        }
        members.sort_unstable();

        let mut lines: BTreeMap<u8, i64> = BTreeMap::new();
        for &member in &members {
            let (_, _, j, kj, l, kl) = hits[member];
            lines.insert(j, kj);
            lines.insert(l, kl);
        }
        let q = lines.len();
        // Guard 1: all C(q,2) pairwise crossings present, each on the lines
        // the cluster claims.
        let complete = members.len() == q * (q - 1) / 2
            && q <= m
            && members.iter().all(|&member| {
                let (_, _, j, kj, l, kl) = hits[member];
                lines.get(&j) == Some(&kj) && lines.get(&l) == Some(&kl)
            });
        if !complete && members.len() > 1 {
            rejections.incomplete += 1;
        }
        let mut valid = !guards.complete || complete;
        // Guard 2: the cluster sits in one arrangement cell.
        if valid && members.len() > 1 && !no_stray_line(hits, &members, &lines, m, dir, gamma) {
            rejections.stray += 1;
            valid = !guards.stray;
        }
        if !valid {
            // Not a zonogon: keep the seed's own rhombus and let the rest be
            // picked up on their own turns.
            let (x, y, j, kj, l, kl) = hits[seed];
            assigned[seed] = true;
            let mut pair = BTreeMap::new();
            pair.insert(j, kj);
            pair.insert(l, kl);
            clusters.push((x, y, pair));
            continue;
        }

        let mut sx = 0.0;
        let mut sy = 0.0;
        for &member in &members {
            assigned[member] = true;
            sx += hits[member].0;
            sy += hits[member].1;
        }
        #[allow(clippy::cast_precision_loss)]
        let count = members.len() as f64;
        clusters.push((sx / count, sy / count, lines));
    }
    (clusters, rejections)
}

/// Guard 2: no grid line from a family the cluster does not contain passes
/// through it.
fn no_stray_line(
    hits: &[Hit],
    members: &[usize],
    lines: &BTreeMap<u8, i64>,
    m: usize,
    dir: &[(f64, f64); MAX_GRIDS],
    gamma: &[f64],
) -> bool {
    #[allow(clippy::cast_precision_loss)]
    let count = members.len() as f64;
    let cx = members.iter().map(|&i| hits[i].0).sum::<f64>() / count;
    let cy = members.iter().map(|&i| hits[i].1).sum::<f64>() / count;
    let spread = members
        .iter()
        .map(|&i| {
            let dx = hits[i].0 - cx;
            let dy = hits[i].1 - cy;
            (dx * dx + dy * dy).sqrt()
        })
        .fold(0.0_f64, f64::max);
    for p in 0..m {
        #[allow(clippy::cast_possible_truncation)]
        let family = p as u8;
        if lines.contains_key(&family) {
            continue;
        }
        let t = cx * dir[p].0 + cy * dir[p].1 + gamma[p];
        if (t - t.round()).abs() < spread + 1e-9 {
            return false;
        }
    }
    true
}

/// Dualise the clusters: each becomes one zonogon, its corners integer vectors
/// over the grid directions.
fn dualise(
    m: usize,
    dir: &[(f64, f64); MAX_GRIDS],
    gamma: &[f64],
    radius: f64,
    clusters: &[Cluster],
) -> Tiling {
    let mut vert_key: BTreeMap<[i16; MAX_GRIDS], u32> = BTreeMap::new();
    let mut verts: Vec<Point> = Vec::new();
    let mut tiles: Vec<Tile> = Vec::new();
    let mut edge_key: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    let mut edges: Vec<TEdge> = Vec::new();
    let mut tiles_capped = false;

    for (px, py, lines) in clusters {
        let order = lines.len();
        if order < 2 {
            continue;
        }
        if tiles.len() >= MAX_TILES {
            // §12.3's cap, in tiling order — which is a total order (the
            // crossings were sorted before clustering), so a cap binding is a
            // deterministic event and not a scheduler-dependent one (§10.10).
            tiles_capped = true;
            break;
        }

        // The base corner: the arrangement cell this cluster sits in. Guard 2
        // is what makes reading it here unambiguous.
        let mut base = [0_i16; MAX_GRIDS];
        for (p, slot) in base.iter_mut().enumerate().take(m) {
            #[allow(clippy::cast_possible_truncation)]
            let family = p as u8;
            let raw = match lines.get(&family) {
                Some(&k) => k,
                None => {
                    #[allow(clippy::cast_possible_truncation)]
                    let cell = (px * dir[p].0 + py * dir[p].1 + gamma[p]).ceil() as i64;
                    cell
                }
            };
            #[allow(clippy::cast_possible_truncation)]
            let clamped = raw.clamp(-KEY_LIMIT, KEY_LIMIT) as i16;
            *slot = clamped;
        }

        // The zonogon: walk the edge vectors in angular order, then their
        // negatives. For order 2 this is exactly the rhombus.
        let families: Vec<usize> = lines.keys().map(|&j| usize::from(j)).collect();
        let mut key = base;
        let mut ring: Vec<[i16; MAX_GRIDS]> = Vec::with_capacity(order * 2);
        ring.push(key);
        for &j in &families {
            key[j] += 1;
            ring.push(key);
        }
        for &j in &families {
            key[j] -= 1;
            ring.push(key);
        }
        ring.pop();

        let mut corners: Vec<u32> = Vec::with_capacity(ring.len());
        for k in ring {
            let id = match vert_key.get(&k) {
                Some(&id) => id,
                None => {
                    // `Σ K_p·e_p`, summed over the families in index order —
                    // the same order for every tile that touches this corner,
                    // so the coordinates are bit-identical (§7.14).
                    let mut x = 0.0;
                    let mut y = 0.0;
                    for p in 0..m {
                        x += f64::from(k[p]) * dir[p].0;
                        y += f64::from(k[p]) * dir[p].1;
                    }
                    #[allow(clippy::cast_possible_truncation)]
                    let id = verts.len() as u32;
                    verts.push(Point::new(x, y));
                    vert_key.insert(k, id);
                    id
                }
            };
            corners.push(id);
        }
        if corners.len() < 4 {
            continue;
        }

        #[allow(clippy::cast_precision_loss)]
        let n = corners.len() as f64;
        let cx = corners.iter().map(|&v| verts[v as usize].x).sum::<f64>() / n;
        let cy = corners.iter().map(|&v| verts[v as usize].y).sum::<f64>() / n;
        if cx * cx + cy * cy > radius * radius {
            continue;
        }

        let mut tile_edges = Vec::with_capacity(corners.len());
        for k in 0..corners.len() {
            let a = corners[k];
            let b = corners[(k + 1) % corners.len()];
            let lookup = (a.min(b), a.max(b));
            let id = *edge_key.entry(lookup).or_insert_with(|| {
                #[allow(clippy::cast_possible_truncation)]
                let id = edges.len() as u32;
                edges.push(TEdge {
                    a: lookup.0,
                    b: lookup.1,
                });
                id
            });
            tile_edges.push(id);
        }

        #[allow(clippy::cast_possible_truncation)]
        let gap = if order == 2 {
            (families[1] - families[0]) as u8
        } else {
            0
        };
        tiles.push(Tile {
            verts: corners,
            edges: tile_edges,
            order,
            gap,
            center: Point::new(cx, cy),
        });
    }

    Tiling {
        grids: m,
        verts,
        tiles,
        edges,
        tiles_capped,
        rejections: Rejections::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::TAU;

    /// A tiling with the shape a panel actually uses.
    fn sample(grids: usize) -> Tiling {
        let offsets: Vec<f64> = (0..grids)
            .map(|j| {
                #[allow(clippy::cast_precision_loss)]
                let j = j as f64;
                0.137 + 0.2113 * j - (0.137 + 0.2113 * j).floor()
            })
            .collect();
        build(grids, &offsets, 9.0, 0.14)
    }

    #[test]
    fn every_edge_is_exactly_unit_length() {
        // The arithmetic claim §7.14 rests on: a corner is `Σ K_p·e_p`, so a
        // tile edge is one grid direction and nothing accumulates. Not "close
        // to 1" — 1 to within the error of one `cos`/`sin` pair.
        for grids in MIN_GRIDS..=MAX_GRIDS {
            let tiling = sample(grids);
            assert!(!tiling.tiles.is_empty(), "m = {grids} produced no tiles");
            for tile in &tiling.tiles {
                for k in 0..tile.verts.len() {
                    let a = tiling.verts[tile.verts[k] as usize];
                    let b = tiling.verts[tile.verts[(k + 1) % tile.verts.len()] as usize];
                    let length = a.distance(b);
                    assert!(
                        (length - 1.0).abs() < 1e-12,
                        "m = {grids}: edge length {length}"
                    );
                }
            }
        }
    }

    #[test]
    fn tiles_sharing_a_corner_share_its_index_and_therefore_its_bits() {
        // Two tiles that meet at a corner must not each compute their own
        // copy: the corner is looked up by its integer key, so the *index* is
        // shared and the coordinates are bit-identical by construction.
        let tiling = sample(5);
        let mut seen: BTreeMap<(u64, u64), u32> = BTreeMap::new();
        for tile in &tiling.tiles {
            for &v in &tile.verts {
                let point = tiling.verts[v as usize];
                let key = (point.x.to_bits(), point.y.to_bits());
                match seen.get(&key) {
                    Some(&other) => assert_eq!(other, v, "one position, two corner indices"),
                    None => {
                        seen.insert(key, v);
                    }
                }
            }
        }
    }

    #[test]
    fn a_merged_polygon_is_a_zonogon_and_a_regular_2m_gon_when_q_is_m() {
        // The zonogon claim: `q` near-concurrent lines dualise to a `2q`-gon
        // whose opposite sides are equal and anti-parallel — and for `q = m`,
        // where the generators are equally spaced, to a *regular* `2m`-gon,
        // which is the decagon (m = 5) or dodecagon (m = 6) that carries a
        // great rosette. Both hold whether or not the concurrency was exact,
        // because the corners are still integer vectors (§7.14).
        let mut saw_full = false;
        for grids in MIN_GRIDS..=MAX_GRIDS {
            let tiling = sample(grids);
            let merged: Vec<&Tile> = tiling.tiles.iter().filter(|t| t.order > 2).collect();
            assert!(
                !merged.is_empty(),
                "m = {grids}: no merges at this tolerance"
            );
            for tile in merged {
                let n = tile.verts.len();
                assert_eq!(n, tile.order * 2, "a 2q-gon has 2q sides");
                let edge = |k: usize| {
                    let a = tiling.verts[tile.verts[k] as usize];
                    let b = tiling.verts[tile.verts[(k + 1) % n] as usize];
                    (b.x - a.x, b.y - a.y)
                };
                // Opposite sides are anti-parallel: that is what makes it a
                // zonogon rather than merely an equilateral polygon.
                for k in 0..tile.order {
                    let (ux, uy) = edge(k);
                    let (vx, vy) = edge(k + tile.order);
                    assert!(
                        (ux + vx).abs() < 1e-12 && (uy + vy).abs() < 1e-12,
                        "m = {grids}: sides {k} and {} are not opposite",
                        k + tile.order
                    );
                }
                if tile.order == grids {
                    saw_full = true;
                    let turn = |k: usize| {
                        let (ux, uy) = edge((k + n - 1) % n);
                        let (vx, vy) = edge(k);
                        libm::atan2(ux * vy - uy * vx, ux * vx + uy * vy)
                    };
                    let first = turn(0);
                    for k in 1..n {
                        assert!(
                            (turn(k) - first).abs() < 1e-9,
                            "m = {grids}: a q = m polygon is not regular ({} vs {first})",
                            turn(k)
                        );
                    }
                    // …and regular means every exterior turn is 2π/2m.
                    #[allow(clippy::cast_precision_loss)]
                    let sides = n as f64;
                    assert!((first.abs() - TAU / sides).abs() < 1e-9);
                }
            }
        }
        assert!(
            saw_full,
            "no q = m polygon in any sample — the great rosette"
        );
    }

    #[test]
    fn the_tolerance_decides_what_merges_and_nothing_else() {
        // §7.14: "The tolerance decides only which rhombi merge, never where a
        // corner lands." Two tilings at different tolerances, compared on the
        // corners they share.
        let offsets = [0.11, 0.37, 0.58, 0.79, 0.06];
        let tight = build(5, &offsets, 7.0, 0.02);
        let loose = build(5, &offsets, 7.0, 0.20);
        let merged = |t: &Tiling| t.tiles.iter().filter(|tile| tile.order > 2).count();
        assert!(
            merged(&loose) > merged(&tight),
            "a looser tolerance must merge more: {} vs {}",
            merged(&loose),
            merged(&tight)
        );
        let corners = |t: &Tiling| -> std::collections::BTreeSet<(u64, u64)> {
            t.verts
                .iter()
                .map(|p| (p.x.to_bits(), p.y.to_bits()))
                .collect()
        };
        let shared: Vec<(u64, u64)> = corners(&tight)
            .intersection(&corners(&loose))
            .copied()
            .collect();
        assert!(
            shared.len() > corners(&tight).len() / 2,
            "the two tilings share {} of {} corners — the tolerance moved them",
            shared.len(),
            corners(&tight).len()
        );
    }

    /// **Guard 1**, and named for what it actually catches.
    ///
    /// Review measured that this assertion — no two tiles at one centroid —
    /// fires when the `C(q,2)` completeness check is removed and *not* when the
    /// stray-line check is, so the previous name ("the stray-line guard…") was
    /// wrong about which guard it defends. A cluster missing some of its
    /// pairwise crossings emits a zonogon whose pieces are also emitted as
    /// rhombi, and those land on top of each other; a *slid* zonogon does not,
    /// which is why the two guards need two different tests.
    #[test]
    fn the_completeness_guard_keeps_two_tiles_off_one_centroid() {
        for grids in MIN_GRIDS..=MAX_GRIDS {
            let tiling = sample(grids);
            let mut centres: BTreeMap<(i64, i64), usize> = BTreeMap::new();
            for (index, tile) in tiling.tiles.iter().enumerate() {
                #[allow(clippy::cast_possible_truncation)]
                let key = (
                    (tile.center.x * 4096.0).round() as i64,
                    (tile.center.y * 4096.0).round() as i64,
                );
                assert!(
                    centres.insert(key, index).is_none(),
                    "m = {grids}: two tiles at one centroid — a merged polygon overlaps its \
                     own pieces"
                );
            }
        }
    }

    /// **Guard 2**, tested directly, because the geometry it prevents is not
    /// reproducible through the tiling's own output.
    ///
    /// Review looked for the defect with the guard off over 1,200 draws — three
    /// orders × five tolerances × eighty offsets — and found *no* difference in
    /// edge sharing, coincident corners or covered area. So the honest test is
    /// not "find the hole" but "the predicate says what §7.14 says it says":
    /// a cluster with a foreign grid line through it is refused, and the same
    /// cluster without one is admitted.
    ///
    /// The hit list is hand-built, so the ambiguity is exact rather than hoped
    /// for: three lines meeting at the origin, and a fourth family whose line
    /// `k = 0` passes through it when `γ = 0` and misses it when `γ = 0.5`.
    #[test]
    fn the_stray_line_guard_refuses_a_cluster_whose_cell_is_ambiguous() {
        let m = 5;
        let dir = directions(m);
        // Three crossings of families 0, 1, 2, all at the origin.
        let hits: Vec<Hit> = vec![
            (0.0, 0.0, 0, 0, 1, 0),
            (0.0, 0.0, 0, 0, 2, 0),
            (0.0, 0.0, 1, 0, 2, 0),
        ];
        let members = vec![0_usize, 1, 2];
        let mut lines: BTreeMap<u8, i64> = BTreeMap::new();
        lines.insert(0, 0);
        lines.insert(1, 0);
        lines.insert(2, 0);

        // Family 3's line k = 0 is `x·e_3 = −γ_3`; at γ_3 = 0 it runs through
        // the origin, which is exactly the cell ambiguity guard 2 exists for.
        let through = [0.31, 0.47, 0.62, 0.0, 0.29];
        assert!(
            !no_stray_line(&hits, &members, &lines, m, &dir, &through),
            "a family-3 line through the cluster was not refused"
        );

        // Move it half a spacing away and the same cluster is admitted.
        let clear = [0.31, 0.47, 0.62, 0.5, 0.29];
        assert!(
            no_stray_line(&hits, &members, &lines, m, &dir, &clear),
            "a cluster with no foreign line through it was refused"
        );

        // …and the guard reads *every* other family, not just the next one.
        for family in 3..m {
            let mut gamma = [0.31, 0.47, 0.62, 0.5, 0.29];
            gamma[family] = 0.0;
            assert!(
                !no_stray_line(&hits, &members, &lines, m, &dir, &gamma),
                "a family-{family} line through the cluster was not refused"
            );
        }
    }

    /// …and it fires on real parameters, and changes the tiling when it does.
    ///
    /// The counters make the guard observable; the A/B makes it *matter*. Both
    /// halves are needed: a guard that never fires is dead code, and a guard
    /// that fires without changing the output is a no-op.
    #[test]
    fn the_stray_line_guard_changes_the_tiling_it_guards() {
        let offsets = [0.137, 0.348, 0.559, 0.771, 0.982];
        let guarded = build(5, &offsets, 9.0, 0.14);
        let unguarded = build_with(
            5,
            &offsets,
            9.0,
            0.14,
            Guards {
                complete: true,
                stray: false,
            },
        );

        assert!(
            guarded.rejections.stray > 0,
            "the stray-line guard never fired on a real tiling"
        );
        let tally = |tiling: &Tiling| -> BTreeMap<usize, usize> {
            let mut out = BTreeMap::new();
            for tile in &tiling.tiles {
                *out.entry(tile.order).or_insert(0) += 1;
            }
            out
        };
        assert_ne!(
            tally(&guarded),
            tally(&unguarded),
            "turning the guard off changed nothing — it is not doing what §7.14 says"
        );
        // The unguarded build merges *more*, which is the direction the guard
        // claims: it refuses merges whose base corner would be ambiguous.
        let merged = |tiling: &Tiling| tiling.tiles.iter().filter(|t| t.order > 2).count();
        assert!(merged(&unguarded) > merged(&guarded));
    }

    #[test]
    fn the_tiling_covers_its_disc_up_to_its_ragged_rim() {
        // Area is the cheap global check that no *large* hole was torn, and it
        // is deliberately loose because the boundary is ragged by construction:
        // a tile is kept when its centroid is inside the radius, so the rim
        // frays for the last tile edge or two and the disc is never fully
        // covered. What the looseness costs is stated rather than hidden — this
        // cannot tell a rim from a hole, which is why
        // `the_visible_window_is_fully_tiled_at_every_symmetry_order` (in
        // `mod.rs`, over the window a viewer actually sees) exists.
        //
        // Widened from m = 5 to every order review asked for, and the coverage
        // rises with the radius exactly as a perimeter effect must.
        for grids in MIN_GRIDS..=MAX_GRIDS {
            let offsets: Vec<f64> = (0..grids)
                .map(|j| {
                    #[allow(clippy::cast_precision_loss)]
                    let j = j as f64;
                    let raw = 0.137 + 0.2113 * j;
                    raw - raw.floor()
                })
                .collect();
            let mut previous = 0.0;
            for radius in [9.0_f64, 18.0] {
                let tiling = build(grids, &offsets, radius, 0.14);
                let area: f64 = tiling
                    .tiles
                    .iter()
                    .map(|tile| tiling.double_area(tile).abs() / 2.0)
                    .sum();
                let disc = core::f64::consts::PI * radius * radius;
                let covered = area / disc;
                assert!(
                    covered > 0.80,
                    "m = {grids} at radius {radius}: the tiling covers {area:.1} of a \
                     {disc:.1} disc"
                );
                assert!(covered < 1.02, "m = {grids}: more area than disc");
                assert!(
                    covered > previous,
                    "m = {grids}: coverage did not improve with radius, so the shortfall is \
                     not the rim"
                );
                previous = covered;
            }
        }
    }

    #[test]
    fn degenerate_inputs_produce_a_tiling_rather_than_a_panic() {
        // Hostile parameters reach here through `Features`, and §9.6 reserves
        // panics for our own bugs.
        for grids in [0, 1, 3, 7, 99] {
            let offsets = vec![0.25; 8];
            let tiling = build(grids, &offsets, 4.0, 0.1);
            assert!((MIN_GRIDS..=MAX_GRIDS).contains(&tiling.grids));
        }
        // No offsets at all: every γ is zero, which is the most degenerate
        // arrangement there is (all families concurrent at the origin).
        let tiling = build(5, &[], 4.0, 0.1);
        assert!(tiling.grids == 5);
        // A zero and a negative radius.
        assert!(build(5, &[0.1, 0.2, 0.3, 0.4, 0.5], 0.0, 0.1)
            .tiles
            .is_empty());
        assert!(build(5, &[0.1, 0.2, 0.3, 0.4, 0.5], -3.0, 0.1)
            .tiles
            .is_empty());
        // Tolerances outside the clamp.
        for tolerance in [-1.0, 0.0, 1.0, f64::INFINITY] {
            let tiling = build(5, &[0.11, 0.37, 0.58, 0.79, 0.06], 5.0, tolerance);
            assert!(!tiling.tiles.is_empty());
        }
    }

    #[test]
    fn the_tile_cap_binds_in_tiling_order() {
        // §12.3: 8,192 tiles, selected in tiling order. A radius no panel uses,
        // so the cap is proved rather than assumed — and the truncation is a
        // prefix of the same total order, not a sample.
        let offsets = [0.11, 0.37, 0.58, 0.79, 0.06];
        let big = build(5, &offsets, 70.0, 0.12);
        assert!(big.tiles_capped, "the cap did not bind at radius 70");
        assert_eq!(big.tiles.len(), MAX_TILES);
        let small = build(5, &offsets, 9.0, 0.12);
        assert!(!small.tiles_capped);
        assert!(small.tiles.len() < MAX_TILES);
        // Truncation in a *total* order, so a cap binding is a deterministic
        // event and not a scheduler-dependent one (§10.10): the same
        // parameters give the same prefix, every time.
        let again = build(5, &offsets, 70.0, 0.12);
        assert_eq!(again.tiles.len(), big.tiles.len());
        for (a, b) in again.tiles.iter().zip(big.tiles.iter()) {
            assert_eq!(a.order, b.order);
            assert_eq!(a.center.x.to_bits(), b.center.x.to_bits());
            assert_eq!(a.center.y.to_bits(), b.center.y.to_bits());
        }
    }

    #[test]
    fn rhombus_gaps_span_the_symmetry_order() {
        // Every rhombus type an `m`-grid can make should actually occur, or
        // the colour slots in §7.14's table would be describing shapes that
        // are not on the page.
        for grids in MIN_GRIDS..=MAX_GRIDS {
            let tiling = sample(grids);
            let gaps: std::collections::BTreeSet<u8> = tiling
                .tiles
                .iter()
                .filter(|tile| tile.order == 2)
                .map(|tile| tile.gap)
                .collect();
            assert_eq!(
                gaps.len(),
                grids - 1,
                "m = {grids} produced gaps {gaps:?}, not all of 1..{grids}"
            );
        }
    }
}
