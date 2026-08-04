//! Drainage: where water would run on the entropy landscape (design §7.10).
//!
//! > rivers | D8 steepest descent + flow accumulation on the same field; width
//! > from catchment; a closed course ends in a tarn
//!
//! Steepest descent from every cell, accumulated downhill in height order —
//! the standard D8 flow model. Rivers are the channels whose catchment crosses
//! a threshold; a channel that never reaches the sea ends in a tarn, which is
//! honest about a basin the landscape genuinely closes.
//!
//! # Why this stayed in the plate
//!
//! §7.2.6's line is "numerics that are *right*, not art that is *tuned*", and
//! the transform this file's sibling promoted — the chamfer distance — is on
//! the first side of it. Drainage is on the second: what counts as a channel
//! (`KEEP`), how short a course may be and still be drawn, what happens to a
//! closed basin, and the meander laid over the staircase afterwards are
//! cartographic decisions with no second consumer among the twelve. §11.9
//! prices a shared one at 143 goldens against 11.
//!
//! # The staircase, recorded because it is re-inventable
//!
//! §7.10: "D8 rivers are staircases at 45° that no corner-cutting removes;
//! they become rivers only with a tapered, arclength-indexed perpendicular
//! meander on top." The meander lives in `mod.rs` with the other line work,
//! because it is drawing rather than hydrology, and the same function draws
//! the province borders' wander for the same reason.

use super::field::Terrain;

/// Fraction of land cells kept as channel.
///
/// The threshold is a **quantile of the accumulation** rather than an absolute
/// catchment, so a flat subject and a mountainous one carry the same length of
/// river: an absolute cut gives `kernel32` a bare sheet and `bat` a delta.
pub(super) const KEEP: f64 = 0.028;

/// Shortest course drawn, in grid cells.
///
/// Below this a channel is a scratch rather than a river, and at 768 cells
/// across it is 1.8% of the sheet — about 37 px at 2048².
pub(super) const MIN_COURSE: usize = 14;

/// One traced watercourse, in unit coordinates, from source to mouth.
#[derive(Debug, Clone)]
pub(super) struct River {
    /// Vertices, source first.
    pub(super) points: Vec<(f32, f32)>,
    /// Catchment at each vertex, normalised to `[0, 1]`.
    pub(super) flow: Vec<f32>,
    /// True when the course ends in a closed basin rather than at the sea.
    pub(super) tarn: bool,
}

/// Every watercourse above the [`KEEP`] threshold.
pub(super) fn rivers(terrain: &Terrain) -> Vec<River> {
    let grid = terrain.grid();
    let cells = grid * grid;
    let sea = terrain.sea;
    let height = &terrain.h;

    // D8 downstream links. Diagonal steps are longer, so the comparison is on
    // the *gradient* rather than on the raw drop; without it every course runs
    // diagonally, because a diagonal step is √2 times as likely to find a
    // lower cell.
    let mut downstream = vec![u32::MAX; cells];
    for y in 1..grid - 1 {
        for x in 1..grid - 1 {
            let index = y * grid + x;
            let here = height[index];
            let mut best = here;
            let mut best_index = u32::MAX;
            for dy in -1_i32..=1 {
                for dx in -1_i32..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    #[allow(clippy::cast_sign_loss)]
                    let nx = (x as i32 + dx) as usize;
                    #[allow(clippy::cast_sign_loss)]
                    let ny = (y as i32 + dy) as usize;
                    let neighbour = ny * grid + nx;
                    let scale = if dx != 0 && dy != 0 {
                        core::f32::consts::FRAC_1_SQRT_2
                    } else {
                        1.0
                    };
                    let candidate = here - (here - height[neighbour]) * scale;
                    if height[neighbour] < here && candidate < best {
                        best = candidate;
                        #[allow(clippy::cast_possible_truncation)]
                        {
                            best_index = neighbour as u32;
                        }
                    }
                }
            }
            downstream[index] = best_index;
        }
    }

    // Accumulate in descending height order — one pass, because water only
    // ever moves downhill and the order guarantees a cell's own catchment is
    // complete before it is spent. The tie-break on the index keeps the walk
    // total, so the accumulation is a function of the field alone (§10.10).
    #[allow(clippy::cast_possible_truncation)]
    let mut order: Vec<u32> = (0..cells as u32).collect();
    order.sort_unstable_by(|a, b| {
        height[*b as usize]
            .total_cmp(&height[*a as usize])
            .then_with(|| a.cmp(b))
    });
    let mut accumulation = vec![1.0_f32; cells];
    for index in &order {
        let down = downstream[*index as usize];
        if down != u32::MAX {
            accumulation[down as usize] += accumulation[*index as usize];
        }
    }

    // The threshold: the `KEEP` fraction of land cells with the largest
    // catchment.
    let mut land: Vec<f32> = (0..cells)
        .filter(|index| height[*index] > sea)
        .map(|index| accumulation[index])
        .collect();
    if land.is_empty() {
        return Vec::new();
    }
    land.sort_unstable_by(f32::total_cmp);
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let cut = ((land.len() as f64) * (1.0 - KEEP.clamp(0.0, 1.0))).round() as usize;
    let threshold = land[cut.min(land.len() - 1)].max(2.0);
    let peak = land.last().copied().unwrap_or(threshold).max(threshold);

    let is_channel: Vec<bool> = (0..cells)
        .map(|index| height[index] > sea && accumulation[index] >= threshold)
        .collect();
    // Sources: channel cells with no channel cell draining into them.
    let mut has_channel_upstream = vec![false; cells];
    for index in 0..cells {
        if is_channel[index] {
            let down = downstream[index];
            if down != u32::MAX {
                has_channel_upstream[down as usize] = true;
            }
        }
    }

    let mut visited = vec![false; cells];
    let mut out = Vec::new();
    for index in 0..cells {
        if !is_channel[index] || has_channel_upstream[index] {
            continue;
        }
        let mut points = Vec::new();
        let mut flow = Vec::new();
        let mut cursor = index;
        let mut tarn = false;
        for step in 0..(grid * 3) {
            points.push(cell_point(cursor, grid));
            flow.push((accumulation[cursor] / peak).clamp(0.0, 1.0));
            if step > 0 && visited[cursor] {
                break;
            }
            visited[cursor] = true;
            let down = downstream[cursor];
            if down == u32::MAX {
                tarn = height[cursor] > sea;
                break;
            }
            if height[down as usize] <= sea {
                // One step into the water, so the mouth meets the coast rather
                // than stopping a cell short of it.
                points.push(cell_point(down as usize, grid));
                flow.push(*flow.last().unwrap_or(&0.0));
                break;
            }
            cursor = down as usize;
        }
        if points.len() >= MIN_COURSE {
            out.push(River { points, flow, tarn });
        }
    }
    out
}

/// The unit-coordinate centre of a grid cell.
fn cell_point(index: usize, grid: usize) -> (f32, f32) {
    let x = index % grid;
    let y = index / grid;
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    (
        ((x as f64 + 0.5) / grid as f64) as f32,
        ((y as f64 + 0.5) / grid as f64) as f32,
    )
}
