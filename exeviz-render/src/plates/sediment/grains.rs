//! Nucleation and competitive growth — design §7.7 stage 3.
//!
//! > Nuclei are thrown at a jittered 4.5 px grid and kept with probability
//! > `(grid/spacing)²`, where `spacing = (100 − 52·entropy) × (1 + 1.5·u²) ×
//! > patchiness(x, y)`.
//!
//! Three things are happening in that one line, and §7.7 names all three:
//! **entropy sets nucleation density** (packed regions nucleate readily and
//! crystallise fine; padding nucleates rarely and grows coarse),
//! **`(1 + 1.5u²)` is geometric selection** (the grains that win the race to
//! the middle are the ones that get wide), and **patchiness** is a slow noise
//! field giving coarse and fine domains so the mosaic never reads as a tiling.
//!
//! Growth is an **anisotropic, multiplicatively weighted Voronoi partition
//! restricted to the nucleus's own zone**: `d² = ((Δ·n)/e)² + (Δ·t)²`, scaled
//! by `1/w²`. The zone restriction is what makes a section boundary a hard
//! unconformity that no crystal crosses; the anisotropy is the palisade fabric
//! of a botryoidal crust and the radial fans around each eye.
//!
//! # The clamp, the window and the early exit — three things, measured apart
//!
//! §7.7 used to rest the spacing clamp on a consequence that does not
//! reproduce: "without the clamp, whole grid cells go unclaimed and render as
//! flat dark rectangles at the frame edge". [`SpacingClamp::Unclamped`] is
//! that control, it is live, and it reads **0.000% of the frame unclaimed
//! either way**, which `the_spacing_clamp_fires_rarely_and_the_frame_is_
//! claimed_either_way` measures. What the clamp does do is clip the tail of
//! the spacing distribution — it fires on 13–40% of cells — and hold the
//! *intended* spacing inside the search window.
//!
//! **The window is where the approximation lives.** [`Grains::at`] searches
//! [`MAX_RING`] rings of [`GRID_CELL_PX`] cells, and a fraction of a percent
//! of in-cavity lookups come back with a same-zone grain that is not the
//! nearest same-zone grain. Neither the clamp nor the early exit causes that:
//! at 24 rings it nearly vanishes, and with the exit disabled it does not
//! move. Both are measured on every run by
//! `the_partition_is_approximate_at_the_window_and_not_at_the_exit`.

use crate::field::noise::Noise;
use crate::seed::LayerNoise;

use super::cavity::Cavity;
use super::column::Column;

/// Zone id for the host rock outside the cavity wall and inside every island.
pub const HOST_ZONE: u16 = u16::MAX;

/// Sentinel for "no nucleus within the search window".
pub const NO_GRAIN: u32 = u32::MAX;

/// §7.7's nucleation grid, in reference pixels: **4.5 px**.
///
/// A *fixed-population* family in §7.2.3's table ("sediment's 4.5 px
/// nucleation grid and 1.5 px Becke lines"), so it is quoted in canvas units
/// and scales with `size/2048`. What is subject-gauged is the *spacing* —
/// which is what decides how many of these candidates survive.
pub const NUCLEATION_GRID_PX: f64 = 4.5;

/// Least elongation any grain takes (§7.7: "the elongation 1.1–3.3 from the
/// band's fibrosity").
pub const MIN_ELONG: f64 = 1.1;

/// Most elongation any grain takes.
pub const MAX_ELONG: f64 = 3.3;

/// How much of the elongation range the band's fibrosity owns; the rest is the
/// per-grain draw. Together they reach exactly [`MIN_ELONG`]–[`MAX_ELONG`].
pub const ELONG_FIBROSITY: f64 = 1.55;

/// How much of the elongation range the per-grain draw owns.
pub const ELONG_DRAW: f64 = 0.65;

/// §7.7's geometric selection: `1 + 1.5·u²`.
pub const GEOMETRIC_SELECTION: f64 = 1.5;

/// Largest target spacing, in reference pixels — the clamp §7.7 records as a
/// repair.
///
/// Bounded by the ring search: [`GRID_CELL_PX`] × [`MAX_RING`] is 204 px, so a
/// nucleus at 150 px is comfortably inside the window and a cell cannot come
/// back empty.
pub const MAX_SPACING_PX: f64 = 150.0;

/// Acceleration-grid cell, in reference pixels.
pub const GRID_CELL_PX: f64 = 34.0;

/// Rings of cells the nearest-nucleus search may visit.
///
/// **This, and not the spacing clamp, is what makes the partition
/// approximate** — see the module documentation for the measurement.
pub const MAX_RING: i32 = 6;

/// The early exit's coefficient: everything beyond a ring edge of `e` scores
/// at least `e² × PRUNE`, so the search may stop once the running best is
/// below that.
///
/// `(1/MAX_ELONG)²`, and **it is 1.35× more permissive than the metric
/// strictly allows**: `score` divides the along-axis component by `elong`
/// *and* multiplies the whole thing by `inv_w2 = 1/w²` with `w` as large as
/// [`WEIGHT_MAX`], so the sound coefficient is [`SOUND_PRUNE`] = 0.0682
/// against this 0.0918.
///
/// It is kept rather than tightened, for one rule and two measurements:
/// tightening it can only make the search visit *more* cells, so it is a
/// change that may move a pixel and this round moves none; it changes no
/// answer at the shipped parameters
/// (`the_early_exit_is_winner_exact_and_the_prune_is_permissive`); and the
/// inexactness that does exist is the *window's*, which no prune can repair.
/// A future `PLATE_VERSION` bump that re-freezes the goldens should take
/// [`SOUND_PRUNE`].
pub const PRUNE: f64 = (1.0 / MAX_ELONG) * (1.0 / MAX_ELONG);

/// The early-exit coefficient the metric actually justifies:
/// `(1/(MAX_ELONG · WEIGHT_MAX))²`.
pub const SOUND_PRUNE: f64 = (1.0 / (MAX_ELONG * WEIGHT_MAX)) * (1.0 / (MAX_ELONG * WEIGHT_MAX));

/// Least per-grain weight the throw draws; it folds into the metric as `1/w²`.
pub const WEIGHT_MIN: f64 = 0.86;

/// Width of the weight draw.
///
/// The span rather than the top end is the constant, because the throw
/// computes `WEIGHT_MIN + WEIGHT_SPAN · u` and `1.16 − 0.86` is
/// **0.29999999999999993** in `f64`, not 0.3 — writing the subtraction into
/// the draw would have moved the weights, and therefore the partition, for a
/// tidier-looking pair of constants. (`WEIGHT_MIN + WEIGHT_SPAN` *is* exactly
/// 1.16, which is why [`WEIGHT_MAX`] can be derived and not the other way
/// round.)
pub const WEIGHT_SPAN: f64 = 0.30;

/// Largest per-grain weight, exclusive. A larger `w` *shrinks* a score, so
/// this is the end that decides [`SOUND_PRUNE`].
pub const WEIGHT_MAX: f64 = WEIGHT_MIN + WEIGHT_SPAN;

/// Target spacing of the host rock's own grains, in reference pixels — §7.7's
/// "fine-grained aggregate".
pub const HOST_SPACING_PX: f64 = 12.5;

/// Fraction of host grains that are an accessory species.
pub const HOST_ACCESSORY: f64 = 0.10;

/// The host rock's fibrosity: nearly granular, so its extinction scatters.
pub const HOST_FIBROSITY: f64 = 0.05;

/// §7.7's accessory-species multipliers on retardation: **×0.42 … ×4.3**.
///
/// A rock has an assemblage, not a paint box: each zone draws its accessories
/// from two of these six, so scattered grains rhyme with each other instead of
/// being six unrelated minerals.
pub const SPECIES: [f64; 6] = [0.42, 0.58, 2.05, 2.70, 3.45, 4.30];

/// Fraction of grains carrying oscillatory zoning (§7.7: "oscillatory zoning
/// on 7%").
pub const ZONING_FRACTION: f64 = 0.07;

/// Draws each nucleus takes, so one nucleus's identity is a contiguous run of
/// indices and adding one never re-rolls another (§6.3).
const DRAWS_PER_SEED: u64 = 16;

/// Where a zone's assemblage draws sit, past any possible nucleus run.
const ASSEMBLAGE_BASE: u64 = 1 << 56;

/// Whether the target spacing is clamped to the search radius — §7.7's repair,
/// and its counterfactual.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpacingClamp {
    /// **Shipped**: spacing is clamped to [`MAX_SPACING_PX`].
    Search,
    /// **The defect**, kept as a control: no clamp, so a low-entropy patch in
    /// a coarse domain deep in the cavity asks for a spacing the ring search
    /// cannot reach and the cell comes back [`NO_GRAIN`].
    Unclamped,
}

/// One nucleus, and everything the shading needs to know about the grain that
/// grew from it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seed {
    /// Nucleus x, in canvas pixels.
    pub x: f64,
    /// Nucleus y, in canvas pixels.
    pub y: f64,
    /// x of the unit growth direction — the fibre axis.
    pub nx: f64,
    /// y of the growth direction.
    pub ny: f64,
    /// Elongation along the fibre axis, [`MIN_ELONG`]–[`MAX_ELONG`].
    pub elong: f64,
    /// `1 / weight²`, folded into the squared distance — the multiplicative
    /// half of the weighted Voronoi partition.
    pub inv_w2: f64,
    /// Extinction azimuth in radians.
    pub theta: f64,
    /// Raw orientation draw in `[0, 1)`. The band's spread turns it into
    /// §7.7's `−(spread × 310)` nm shift, so a monomineralic band stays
    /// monomineralic.
    pub orient: f64,
    /// Species multiplier on retardation: 1 for the rock-forming mineral, one
    /// of [`SPECIES`] for an accessory grain.
    pub species: f64,
    /// Undulose extinction: radians of θ sweep per pixel along the fibre.
    pub undulose: f64,
    /// Polysynthetic twin lamella spacing in pixels; zero when untwinned.
    pub lamella: f64,
    /// Oscillatory zoning period in pixels; zero when unzoned.
    pub zoning: f64,
    /// The zone this nucleus belongs to — [`HOST_ZONE`] for country rock.
    pub zone: u16,
    /// This nucleus's own noise index, which the shading re-draws from.
    pub key: u64,
}

/// Every nucleus, in an acceleration grid (§7.7 stage 3).
#[derive(Debug, Clone)]
pub struct Grains {
    seeds: Vec<Seed>,
    cell: f64,
    cols: usize,
    rows: usize,
    starts: Vec<u32>,
    items: Vec<u32>,
    prune: f64,
    candidates: usize,
    clamped: usize,
}

impl Grains {
    /// Nucleate and grow, at the shipped clamp.
    #[allow(clippy::too_many_arguments)]
    #[must_use]
    pub fn grow(
        cavity: &Cavity,
        column: &Column,
        size: f64,
        scale: f64,
        depth_min: f64,
        depth_span: f64,
        draw: LayerNoise,
        field: Noise,
    ) -> Self {
        Grains::grow_with(
            cavity,
            column,
            size,
            scale,
            depth_min,
            depth_span,
            draw,
            field,
            SpacingClamp::Search,
        )
    }

    /// Nucleate and grow under an arbitrary clamp rule — the control surface,
    /// and the reason [`SpacingClamp`] is public.
    /// [`Plate::render`](crate::Plate::render) is always
    /// [`SpacingClamp::Search`].
    #[allow(clippy::too_many_arguments)]
    #[must_use]
    pub fn grow_with(
        cavity: &Cavity,
        column: &Column,
        size: f64,
        scale: f64,
        depth_min: f64,
        depth_span: f64,
        draw: LayerNoise,
        field: Noise,
        clamp: SpacingClamp,
    ) -> Self {
        let step = NUCLEATION_GRID_PX * scale;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let across = (size / step).ceil() as usize + 1;
        let levels = column.levels().len();
        let host_spacing = HOST_SPACING_PX * scale;
        let ceiling = MAX_SPACING_PX * scale;

        let mut seeds: Vec<Seed> = Vec::new();
        let mut candidates = 0_usize;
        let mut clamped = 0_usize;
        for gy in 0..across {
            for gx in 0..across {
                candidates += 1;
                let key = ((gy * across + gx) as u64) * DRAWS_PER_SEED;
                #[allow(clippy::cast_precision_loss)]
                let x = (gx as f64 + 0.12 + 0.76 * draw.unit(key)) * step;
                #[allow(clippy::cast_precision_loss)]
                let y = (gy as f64 + 0.12 + 0.76 * draw.unit(key + 1)) * step;
                if x >= size || y >= size {
                    continue;
                }
                let depth = cavity.depth(x, y);
                let host = depth.dist <= 0.0;
                let (zone, spacing, fibrosity, twin, accessory) = if host {
                    (HOST_ZONE, host_spacing, HOST_FIBROSITY, 0.0, HOST_ACCESSORY)
                } else {
                    let u = ((depth.dist - depth_min) / depth_span).clamp(0.0, 1.0);
                    #[allow(clippy::cast_precision_loss)]
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let level = ((u * (levels as f64 - 1.0)) as usize).min(levels - 1);
                    let band = column.band_at(level);
                    // Geometric selection: grains coarsen inward.
                    let coarsen = 1.0 + GEOMETRIC_SELECTION * u * u;
                    (
                        band.zone,
                        band.spacing * scale * coarsen * patchiness(field, x, y, scale),
                        band.fibrosity,
                        band.twin,
                        band.accessory,
                    )
                };
                if spacing > ceiling {
                    clamped += 1;
                }
                let spacing = match clamp {
                    SpacingClamp::Search => spacing.min(ceiling),
                    SpacingClamp::Unclamped => spacing,
                };
                let accept = (step / spacing) * (step / spacing);
                if draw.unit(key + 2) >= accept {
                    continue;
                }
                seeds.push(make_seed(
                    x, y, depth.nx, depth.ny, zone, fibrosity, twin, accessory, key, draw, scale,
                ));
            }
        }

        let cell = GRID_CELL_PX * scale;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let cols = (size / cell).ceil() as usize + 1;
        let rows = cols;
        let mut counts = vec![0_u32; cols * rows + 1];
        for seed in &seeds {
            counts[cell_index(seed.x, seed.y, cell, cols, rows) + 1] += 1;
        }
        for index in 1..counts.len() {
            counts[index] += counts[index - 1];
        }
        let starts = counts.clone();
        let mut cursor = counts;
        let mut items = vec![0_u32; seeds.len()];
        for (index, seed) in seeds.iter().enumerate() {
            let slot = cell_index(seed.x, seed.y, cell, cols, rows);
            #[allow(clippy::cast_possible_truncation)]
            let position = index as u32;
            items[cursor[slot] as usize] = position;
            cursor[slot] += 1;
        }

        Grains {
            seeds,
            cell,
            cols,
            rows,
            starts,
            items,
            prune: PRUNE,
            candidates,
            clamped,
        }
    }

    /// Every nucleus that survived the throw.
    #[must_use]
    pub fn seeds(&self) -> &[Seed] {
        &self.seeds
    }

    /// How many grid cells were offered — the population §12.3's "nuclei
    /// bounded by canvas area" is a bound on, and the denominator of the
    /// acceptance rate.
    #[must_use]
    pub fn candidates(&self) -> usize {
        self.candidates
    }

    /// How many of those cells asked for a spacing past [`MAX_SPACING_PX`]
    /// and had it clamped — **how often §7.7's repair actually fires**.
    ///
    /// Reported rather than asserted, because the honest answer turned out to
    /// be "rarely, and never enough to leave a cell unclaimed" (see
    /// `the_spacing_clamp_fires_rarely_and_the_frame_is_claimed_either_way`,
    /// and the correction this PR made to §7.7).
    #[must_use]
    pub fn clamped(&self) -> usize {
        self.clamped
    }

    /// The nearest nucleus **of one zone**, by exhaustive scan — the control
    /// the windowed search is measured against.
    ///
    /// `O(nuclei)` per query, and never on a rendering path.
    #[must_use]
    pub fn nearest_same_zone(&self, x: f64, y: f64, zone: u16) -> u32 {
        let mut best = f64::MAX;
        let mut winner = NO_GRAIN;
        for (index, seed) in self.seeds.iter().enumerate() {
            if seed.zone != zone {
                continue;
            }
            let ddx = x - seed.x;
            let ddy = y - seed.y;
            let along = ddx * seed.nx + ddy * seed.ny;
            let side = ddy * seed.nx - ddx * seed.ny;
            let stretched = along / seed.elong;
            let score = (stretched * stretched + side * side) * seed.inv_w2;
            if score < best {
                best = score;
                #[allow(clippy::cast_possible_truncation)]
                let position = index as u32;
                winner = position;
            }
        }
        winner
    }

    /// The nearest nucleus of **any** zone — the unrestricted partition, and
    /// the control for the zone restriction.
    ///
    /// Not on any rendering path: [`Grains::at`] is what the plate calls, and
    /// this is what says the restriction is doing work rather than being
    /// satisfied by the geometry anyway.
    #[must_use]
    pub fn at_any(&self, x: f64, y: f64) -> u32 {
        let mut best = f64::MAX;
        let mut winner = NO_GRAIN;
        for (index, seed) in self.seeds.iter().enumerate() {
            let ddx = x - seed.x;
            let ddy = y - seed.y;
            let along = ddx * seed.nx + ddy * seed.ny;
            let side = ddy * seed.nx - ddx * seed.ny;
            let stretched = along / seed.elong;
            let score = (stretched * stretched + side * side) * seed.inv_w2;
            if score < best {
                best = score;
                #[allow(clippy::cast_possible_truncation)]
                let position = index as u32;
                winner = position;
            }
        }
        winner
    }

    /// The grain owning a point, and how far inside it the point lies.
    ///
    /// The second value is the gap to the runner-up — half the difference of
    /// the two metric distances, which is the distance to the shared face —
    /// and it is what draws the Becke line. `zone` restricts the search: a
    /// crystal never crosses a zone boundary (§7.7), so a point in one zone
    /// can only be claimed by a nucleus of that zone. A point with no
    /// same-zone nucleus in the window falls back to the nearest of any zone
    /// rather than to a hole.
    ///
    /// **This is an approximate nearest-neighbour query, and the module
    /// documentation says by how much**: the window bounds it, the metric does
    /// not.
    #[must_use]
    pub fn at(&self, x: f64, y: f64, zone: u16) -> (u32, f64) {
        self.at_with(x, y, zone, MAX_RING, self.prune, true)
    }

    /// [`Grains::at`] with its three search parameters exposed — **the control
    /// surface for the window, the prune and the early exit**, and never a
    /// rendering path: [`Grains::at`] passes the shipped three.
    ///
    /// One implementation rather than two, so a control cannot drift from the
    /// thing it controls.
    #[must_use]
    pub fn at_with(
        &self,
        x: f64,
        y: f64,
        zone: u16,
        rings: i32,
        prune: f64,
        early_exit: bool,
    ) -> (u32, f64) {
        #[allow(clippy::cast_possible_truncation)]
        let cx = (x / self.cell) as i64;
        #[allow(clippy::cast_possible_truncation)]
        let cy = (y / self.cell) as i64;
        let mut best = f64::MAX;
        let mut second = f64::MAX;
        let mut best_index = NO_GRAIN;
        let mut fallback = f64::MAX;
        let mut fallback_index = NO_GRAIN;
        for ring in 0..=rings {
            // Everything beyond this ring is at least `edge` away, and the
            // metric shrinks a distance by at most `elong` *and* by at most
            // `w` — see `PRUNE`, which accounts for the first and not the
            // second.
            if early_exit && ring > 0 && best < f64::MAX {
                let edge = f64::from(ring - 1) * self.cell;
                if edge > 0.0 && edge * edge * prune > best {
                    break;
                }
            }
            for dy in -ring..=ring {
                for dx in -ring..=ring {
                    if ring > 0 && dx.abs() != ring && dy.abs() != ring {
                        continue;
                    }
                    let gx = cx + i64::from(dx);
                    let gy = cy + i64::from(dy);
                    if gx < 0 || gy < 0 || gx >= self.cols as i64 || gy >= self.rows as i64 {
                        continue;
                    }
                    #[allow(clippy::cast_sign_loss)]
                    let slot = gy as usize * self.cols + gx as usize;
                    let low = self.starts[slot] as usize;
                    let high = self.starts[slot + 1] as usize;
                    for item in low..high {
                        let index = self.items[item] as usize;
                        let seed = &self.seeds[index];
                        let ddx = x - seed.x;
                        let ddy = y - seed.y;
                        let along = ddx * seed.nx + ddy * seed.ny;
                        let side = ddy * seed.nx - ddx * seed.ny;
                        let stretched = along / seed.elong;
                        let score = (stretched * stretched + side * side) * seed.inv_w2;
                        #[allow(clippy::cast_possible_truncation)]
                        let position = index as u32;
                        if seed.zone == zone {
                            if score < best {
                                second = best;
                                best = score;
                                best_index = position;
                            } else if score < second {
                                second = score;
                            }
                        } else if score < fallback {
                            fallback = score;
                            fallback_index = position;
                        }
                    }
                }
            }
        }
        if best_index == NO_GRAIN {
            return (fallback_index, 1.0);
        }
        // Grains meet along the shared face, so both sides darken and the
        // boundary is one continuous line rather than two half-lines.
        let gap = if second < f64::MAX {
            (second.sqrt() - best.sqrt()) * 0.5
        } else {
            f64::MAX
        };
        (best_index, gap)
    }
}

/// Which acceleration cell a point falls in.
fn cell_index(x: f64, y: f64, cell: f64, cols: usize, rows: usize) -> usize {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let cx = ((x / cell) as usize).min(cols - 1);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let cy = ((y / cell) as usize).min(rows - 1);
    cy * cols + cx
}

/// §7.7's patchiness: a slow noise field giving coarse and fine domains, as a
/// multiplier on the target spacing.
///
/// `2.6^(1.35·n)` for `n ∈ [-1, 1]`, so the multiplier runs 0.28×–3.6× over a
/// wavelength of 290 reference pixels. Without it every band is one grain size
/// and the mosaic reads as a tiling.
#[must_use]
pub fn patchiness(field: Noise, x: f64, y: f64, scale: f64) -> f64 {
    let frequency = 1.0 / (290.0 * scale);
    libm::pow(2.6, field.fbm(x, y, frequency, 3) * 1.35)
}

#[allow(clippy::too_many_arguments)]
fn make_seed(
    x: f64,
    y: f64,
    nx: f64,
    ny: f64,
    zone: u16,
    fibrosity: f64,
    twin: f64,
    accessory: f64,
    key: u64,
    draw: LayerNoise,
    scale: f64,
) -> Seed {
    let assemblage = ASSEMBLAGE_BASE + u64::from(zone) * 4;
    let first = species_slot(draw.unit(assemblage));
    let second = species_slot(draw.unit(assemblage + 1));
    let fibre = libm::atan2(ny, nx);
    let scattered = draw.unit(key + 3) * core::f64::consts::PI;
    // A fibrous band locks the extinction azimuth to the growth direction —
    // which is what draws the sweeping dark cross through a spherulite; a
    // granular one scatters it.
    let theta = fibre + (1.0 - fibrosity) * (scattered - fibre);
    let elong = MIN_ELONG + ELONG_FIBROSITY * fibrosity + ELONG_DRAW * draw.unit(key + 4);
    let weight = WEIGHT_MIN + WEIGHT_SPAN * draw.unit(key + 5);
    let twinned = draw.unit(key + 6) < twin;
    let zoned = draw.unit(key + 7) < ZONING_FRACTION;
    Seed {
        x,
        y,
        nx,
        ny,
        elong: elong.clamp(MIN_ELONG, MAX_ELONG),
        inv_w2: 1.0 / (weight * weight),
        theta,
        orient: draw.unit(key + 8),
        species: if draw.unit(key + 9) < accessory {
            SPECIES[if draw.unit(key + 10) < 0.62 {
                first
            } else {
                second
            }]
        } else {
            1.0
        },
        undulose: 0.0016 * draw.signed(key + 11) / scale,
        lamella: if twinned {
            (3.4 + 7.0 * draw.unit(key + 12)) * scale
        } else {
            0.0
        },
        zoning: if zoned {
            (14.0 + 34.0 * draw.unit(key + 13)) * scale
        } else {
            0.0
        },
        zone,
        key,
    }
}

/// One of the six accessory species, from a unit draw.
fn species_slot(draw: f64) -> usize {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let slot = (draw * SPECIES.len() as f64) as usize;
    slot.min(SPECIES.len() - 1)
}
