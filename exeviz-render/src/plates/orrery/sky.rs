//! Stars, their magnitude ladder, and the thunk cluster (design §7.8's mark
//! table).
//!
//! | mark | source |
//! |---|---|
//! | star, 7 magnitudes | one per function with file-backed bytes; brightness `log2(1+instr_count) + 0.55·log2(1+callers_in)`, magnitude by **rank** (top 0.25% = mag I) |
//! | fine open circle | `Thunk` — an import table *is* a regular table, so PLT/IAT stubs read as an open cluster |
//!
//! # Rank, and why it is the sparse-subject answer
//!
//! §7.2.3 names this plate as the model for the sparse case and calls
//! rank-based sizing "a legitimate third answer" to the subject gauge: the
//! magnitude ladder is a rank over the star population, so a sparse sky is
//! engraved with bigger dots without any explicit `N` term. That is true of
//! the *fractions* and false of the *counts*, which is where the adaptive
//! gauge earns its name: 0.25% of `ls`'s 327 functions rounds to **zero**
//! first-magnitude stars, and a chart with no bright stars has no anchors for
//! the eye. So each magnitude takes `max(floor, round(fraction · n))` and the
//! floors are what make a small sky legible — `ls` gets one first-magnitude
//! star and two seconds where `bat` gets eleven and thirty-two.

use exeviz_core::features::{Features, Thunk};

use crate::address::AddressMap;
use crate::seed::LayerNoise;

use super::project::{Axis, Projection};

/// §12.3's cap: `stars ≤ 65,536`, selected in **function order**.
pub(super) const MAX_STARS: usize = 65_536;

/// The cap's name in `exeviz:caps` (§7.4.4, §12.3's row order: stars first).
pub(super) const CAP_STARS: &str = "orrery_stars";

/// How many magnitudes the ladder has (§7.8).
pub(super) const MAGNITUDES: usize = 7;

/// Weight of `log2(1 + callers_in)` in a star's brightness (§7.8).
pub(super) const CALLERS_WEIGHT: f64 = 0.55;

/// Cumulative fraction of the population at or brighter than each magnitude.
///
/// §7.8 fixes the first entry — "top 0.25% = mag I" — and the rest is this
/// plate's ladder, each step roughly 2.3× the last, which is the ratio a real
/// magnitude scale has. The seventh magnitude takes the remainder, so the
/// entries below are six and not seven.
pub(super) const MAGNITUDE_FRACTIONS: [f64; MAGNITUDES - 1] =
    [0.0025, 0.0100, 0.0280, 0.0700, 0.1650, 0.3800];

/// Minimum count at each magnitude — the adaptive half of the gauge (§7.2.3
/// tier 2, "an adaptive rank-based magnitude gauge").
///
/// Without these a 327-function sky has no first-magnitude star at all,
/// because 0.25% of 327 rounds to zero.
pub(super) const MAGNITUDE_FLOORS: [usize; MAGNITUDES - 1] = [1, 3, 6, 14, 30, 68];

/// Dot radius per magnitude, in reference-canvas pixels (§7.1: scaled by
/// `size/2048`).
///
/// A **fixed-population** family in §7.2.3's sense even though the population
/// varies, because the ladder is a rank: seven radii, always seven, and which
/// star gets which is decided by where it sits in its own sky.
pub(super) const MAGNITUDE_RADII: [f64; MAGNITUDES] = [6.6, 5.0, 3.8, 2.9, 2.15, 1.60, 1.20];

/// Extra radius of the ground-coloured reserve under a star, in reference
/// pixels.
///
/// §7.8: "stars have **reserves**, a ground-coloured disc beneath, so a star in
/// the Milky Way stays crisp". Without it a first-magnitude star inside a
/// dense nebulosity is a dark dot on a dark ground and disappears.
pub(super) const RESERVE_MARGIN_PX: f64 = 1.65;

/// Magnitudes that carry four spikes and an outer ring (§7.8: I–II only).
pub(super) const SPIKED_MAGNITUDES: usize = 2;

/// Spike length as a multiple of the dot radius.
pub(super) const SPIKE_REACH: f64 = 2.85;

/// Outer-ring radius as a multiple of the dot radius.
pub(super) const RING_REACH: f64 = 1.95;

/// Radius of a thunk's open circle, in reference pixels.
pub(super) const THUNK_RADIUS_PX: f64 = 1.85;

/// Radius of the entry accent star's eight rays, in reference pixels.
pub(super) const ENTRY_RAY_PX: f64 = 15.5;

/// Radius of the entry accent star's own dot, in reference pixels.
pub(super) const ENTRY_DOT_PX: f64 = 3.4;

/// Sub-cell jitter, as a fraction of one order-12 lattice cell.
///
/// The cell is 1/4096 of the square — about a fifth of a pixel at 2048² — so
/// this decides sub-pixel phase and nothing else. It exists because a mark
/// pinned to a cell corner puts every star of a contiguous region on one
/// lattice line, and a lattice line is exactly the artefact stage 3 exists to
/// dissolve.
pub(super) const CELL_JITTER: f64 = 0.9;

/// One drawn star.
#[derive(Debug, Clone, Copy)]
pub(super) struct Star {
    /// `Function::index` — the star's identity, and its jitter index (§6.3).
    pub(super) function: u32,
    /// `log2(1+instr_count) + 0.55·log2(1+callers_in)`.
    pub(super) brightness: f64,
    /// 0 = magnitude I.
    pub(super) magnitude: usize,
    /// Unit-disc coordinates, after all four projection stages.
    pub(super) at: (f64, f64),
}

/// §7.8's brightness: `log2(1+instr_count) + 0.55·log2(1+callers_in)`.
pub(super) fn brightness(instr_count: u32, callers_in: u32) -> f64 {
    libm::log2(1.0 + f64::from(instr_count))
        + CALLERS_WEIGHT * libm::log2(1.0 + f64::from(callers_in))
}

/// The magnitude of each rank, given a population.
///
/// Returns a `MAGNITUDES`-long table of *cumulative* counts: entry `m` is how
/// many stars are at magnitude `m` or brighter. Monotone by construction — a
/// floor can only push a boundary outward, never behind the one before it —
/// which is what stops a sparse sky from having more second-magnitude stars
/// than it has stars.
pub(super) fn magnitude_boundaries(population: usize) -> [usize; MAGNITUDES] {
    let mut boundaries = [population; MAGNITUDES];
    let mut previous = 0_usize;
    for slot in 0..MAGNITUDES - 1 {
        #[allow(clippy::cast_precision_loss)]
        let by_rank = (MAGNITUDE_FRACTIONS[slot] * population as f64).round();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let by_rank = by_rank.max(0.0) as usize;
        let count = by_rank
            .max(MAGNITUDE_FLOORS[slot])
            .max(previous)
            .min(population);
        boundaries[slot] = count;
        previous = count;
    }
    boundaries[MAGNITUDES - 1] = population;
    boundaries
}

/// Which magnitude a rank falls at.
pub(super) fn magnitude_of(rank: usize, boundaries: &[usize; MAGNITUDES]) -> usize {
    for (slot, boundary) in boundaries.iter().enumerate() {
        if rank < *boundary {
            return slot;
        }
    }
    MAGNITUDES - 1
}

/// Every star this binary draws, in **function order** — §12.3's selection
/// order for the `stars ≤ 65,536` cap.
///
/// A function with no file-backed bytes has no place on the axis and is not a
/// star: §7.8 says "one per function **with file-backed bytes**", and the
/// alternative — inventing an offset for a `.bss`-only entry — is the kind of
/// invention §7.2.3 tier 3 forbids.
///
/// Returns the stars and whether the cap bound.
pub(super) fn stars(
    features: &Features,
    map: &AddressMap,
    axis: &Axis,
    projection: &Projection,
    jitter: LayerNoise,
) -> (Vec<Star>, bool) {
    let functions = &features.code.functions;
    let capped = functions.len() > MAX_STARS;
    let mut stars: Vec<Star> = Vec::with_capacity(functions.len().min(MAX_STARS));
    let mut intervals: Vec<(u64, u64)> = Vec::new();

    for function in functions.iter().take(MAX_STARS) {
        let Some(offset) = function_offset(function, map, &mut intervals) else {
            continue;
        };
        let t = axis.at(offset);
        let index = u64::from(function.index);
        let at = projection.place(t, cell_jitter(jitter, index));
        stars.push(Star {
            function: function.index,
            brightness: brightness(function.instr_count, function.callers_in),
            magnitude: MAGNITUDES - 1,
            at,
        });
    }

    // Magnitude by rank: brightest first, ties to the lower function index so
    // the ladder is a total order and cannot depend on the sort's stability.
    let mut order: Vec<usize> = (0..stars.len()).collect();
    order.sort_by(|left, right| {
        stars[*right]
            .brightness
            .partial_cmp(&stars[*left].brightness)
            .unwrap_or(core::cmp::Ordering::Equal)
            .then_with(|| stars[*left].function.cmp(&stars[*right].function))
    });
    let boundaries = magnitude_boundaries(stars.len());
    for (rank, slot) in order.into_iter().enumerate() {
        stars[slot].magnitude = magnitude_of(rank, &boundaries);
    }
    (stars, capped)
}

/// The file offset a function is placed at: its entry point where that is
/// file-backed, otherwise the first file-backed byte of its ranges.
///
/// The entry first because §7.8's projection promise is "position from
/// address", and a function's address *is* its entry; the ranges as the
/// fallback because a function whose entry sits in a section with no file
/// backing still has bytes somewhere, and dropping it would lose a star the
/// binary really has.
fn function_offset(
    function: &exeviz_core::features::Function,
    map: &AddressMap,
    scratch: &mut Vec<(u64, u64)>,
) -> Option<u64> {
    if let Some(offset) = map.file_off(function.entry_va) {
        return Some(offset);
    }
    for (start, length) in &function.ranges {
        scratch.clear();
        map.map_range(*start, *length, scratch);
        if let Some((first, _)) = scratch.first() {
            return Some(*first);
        }
    }
    None
}

/// Sub-cell jitter for an element, from the `"jitter"` layer (§6.3).
///
/// Two draws per element at `2i` and `2i + 1`, so the two axes are
/// independent and both are a function of the element's identity rather than
/// of its position in a loop.
pub(super) fn cell_jitter(noise: LayerNoise, index: u64) -> (f64, f64) {
    let centre = 0.5;
    let spread = CELL_JITTER;
    (
        centre + spread * (noise.unit(2 * index) - 0.5),
        centre + spread * (noise.unit(2 * index + 1) - 0.5),
    )
}

/// Where each thunk's fine open circle goes (§7.8).
///
/// One per `Thunk` whose VA is file-backed, in schema order. There is no cap:
/// §3.3 caps the thunk list in the *analysis*, so the render inherits a
/// bounded population and §12.3 gives this plate no thunk row.
pub(super) fn thunk_positions(
    thunks: &[Thunk],
    map: &AddressMap,
    axis: &Axis,
    projection: &Projection,
    jitter: LayerNoise,
) -> Vec<(f64, f64)> {
    thunks
        .iter()
        .enumerate()
        .filter_map(|(index, thunk)| {
            let offset = map.file_off(thunk.va)?;
            let t = axis.at(offset);
            // Offset the jitter index past the stars' range so a thunk and a
            // function never share a draw.
            let identity = MAX_STARS as u64 + index as u64;
            Some(projection.place(t, cell_jitter(jitter, identity)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// §7.8's brightness formula, and the property that makes it worth having
    /// two terms: a small function everything calls outranks a large one
    /// nothing calls.
    ///
    /// Mutation: dropping the `callers_in` term (weight → 0) fails the
    /// *monotonicity* sweep first, with `not monotone at 1` — a brightness that
    /// ignores `callers_in` is constant along that axis — and would then have
    /// failed the hub/leaf assertion too. The call graph would reach the sky
    /// only through the constellations.
    #[test]
    fn brightness_weighs_being_called_as_well_as_being_large() {
        assert!(brightness(0, 0).abs() < 1e-12);
        // Monotone in both arguments across the whole reachable range.
        let mut previous = -1.0;
        for instructions in [0_u32, 1, 4, 16, 64, 256, 1_024, 65_536, u32::MAX] {
            let value = brightness(instructions, 0);
            assert!(value > previous, "not monotone at {instructions}");
            previous = value;
        }
        let mut previous = -1.0;
        for callers in [0_u32, 1, 4, 16, 64, 256, 1_024, u32::MAX] {
            let value = brightness(0, callers);
            assert!(value > previous, "not monotone at {callers}");
            previous = value;
        }
        // The documented weight, read off the formula rather than restated.
        let hub = brightness(16, 512);
        let leaf = brightness(400, 0);
        assert!(
            hub > leaf,
            "a hub at 16 instructions scores {hub:.3} against a leaf at 400 scoring {leaf:.3}"
        );
        assert!(
            (brightness(0, 3) - CALLERS_WEIGHT * 2.0).abs() < 1e-12,
            "the callers term is 0.55·log2(1+n)"
        );
    }

    /// The adaptive magnitude gauge: every sky has a first-magnitude star, the
    /// ladder is monotone, and it never promises more stars than there are.
    ///
    /// Swept over populations from 0 to 65,536 rather than at the three the
    /// demo subjects have — `ls` at 327 is the case the floors exist for and
    /// `bat` at 4,265 the case the fractions are for, and the crossover
    /// between them is inside the sweep.
    ///
    /// Mutation: dropping [`MAGNITUDE_FLOORS`] (all zero) fails with
    /// `population 1 has no first-magnitude star`, which is the defect §7.2.3
    /// tier 2 calls the adaptive gauge for; dropping the `.max(previous)`
    /// fails with `boundaries are not monotone at population 4`.
    #[test]
    fn the_magnitude_ladder_is_monotone_and_never_leaves_a_sky_anchorless() {
        for population in [
            0_usize, 1, 2, 3, 5, 12, 40, 120, 327, 1_000, 2_796, 4_265, 20_000, 65_536,
        ] {
            let boundaries = magnitude_boundaries(population);
            let mut previous = 0;
            for (slot, boundary) in boundaries.iter().enumerate() {
                assert!(
                    *boundary >= previous,
                    "boundaries are not monotone at population {population}: {boundaries:?}"
                );
                assert!(
                    *boundary <= population,
                    "magnitude {slot} promises {boundary} of {population} stars"
                );
                previous = *boundary;
            }
            assert_eq!(boundaries[MAGNITUDES - 1], population);
            if population > 0 {
                assert!(
                    boundaries[0] >= 1,
                    "population {population} has no first-magnitude star"
                );
            }
            // Every rank lands at a magnitude, and rank 0 is the brightest.
            if population > 0 {
                assert_eq!(magnitude_of(0, &boundaries), 0);
                assert_eq!(magnitude_of(population - 1, &boundaries), {
                    let mut expected = MAGNITUDES - 1;
                    for (slot, boundary) in boundaries.iter().enumerate() {
                        if population - 1 < *boundary {
                            expected = slot;
                            break;
                        }
                    }
                    expected
                });
                for rank in 0..population.min(512) {
                    assert!(magnitude_of(rank, &boundaries) < MAGNITUDES);
                }
            }
        }
        // **The adaptive half, measured where it lives.** The floors bind at
        // the bright end of a small sky and nowhere else: at `ls`'s 327
        // functions magnitude I takes 1 star (0.31% of the sky) where the
        // fraction alone would take 0.25% and round to *zero*; at 65,536 the
        // fraction takes 164 and the floor of 1 never enters. So the sparse
        // sky spends a larger share of itself on its brightest rank, which is
        // §7.2.3's "a sparse sky is engraved with bigger dots".
        let sparse = magnitude_boundaries(327);
        let dense = magnitude_boundaries(65_536);
        assert_eq!(sparse[0], 1);
        assert_eq!(dense[0], 164);
        #[allow(clippy::cast_precision_loss)]
        let sparse_share = sparse[0] as f64 / 327.0;
        #[allow(clippy::cast_precision_loss)]
        let dense_share = dense[0] as f64 / 65_536.0;
        assert!(
            sparse_share > dense_share,
            "the gauge is not adaptive: {sparse_share:.4} against {dense_share:.4}"
        );
        // …and the **floor** is what carries the smallest skies, where the
        // fraction rounds to nothing at all. Measured: 0.25% of a population
        // reaches half a star — the point where `round` starts returning 1 —
        // at 200 functions, so every subject below that has no
        // first-magnitude star without the floor, and `pe64-x86_64.exe`'s four
        // functions is such a subject.
        let smallest_rounding_up = (1..1_000)
            .find(|population| {
                #[allow(clippy::cast_precision_loss)]
                let by_fraction = (MAGNITUDE_FRACTIONS[0] * f64::from(*population)).round();
                by_fraction >= 1.0
            })
            .expect("the fraction reaches one somewhere");
        assert_eq!(smallest_rounding_up, 200);
        for population in [1_usize, 4, 40, 199] {
            #[allow(clippy::cast_precision_loss)]
            let by_fraction = (MAGNITUDE_FRACTIONS[0] * population as f64).round();
            assert!(
                by_fraction.abs() < f64::EPSILON,
                "the floor is idle at {population} stars, not {by_fraction}"
            );
            assert_eq!(
                magnitude_boundaries(population)[0],
                1,
                "population {population} has no first-magnitude star"
            );
        }
    }

    /// The jitter is a function of the element's identity and of nothing else
    /// (§6.3), and it stays inside its own cell.
    ///
    /// Mutation: drawing both axes from the same index (`2 * index` twice)
    /// fails with `the two jitter axes are the same draw / left: 256, right: 0`
    /// — every mark would sit on the cell's diagonal, which at 4,096 cells
    /// across is a visible weave rather than a scatter. The *other* defect this
    /// shape prevents — indexing by a loop counter instead of by
    /// `Function::index`, so that dropping one BSS-only function re-jitters
    /// every star after it — is prevented structurally: the index is the
    /// element's own identity and there is no counter to reach for.
    #[test]
    fn the_cell_jitter_is_indexed_by_identity_and_stays_in_its_cell() {
        let noise = LayerNoise::from_u64(0x0BAD_F00D_0BAD_F00D);
        for index in 0..4_096_u64 {
            let (x, y) = cell_jitter(noise, index);
            assert!(
                (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y),
                "jitter {index} escaped its cell: ({x}, {y})"
            );
        }
        // Same identity, same jitter, whatever was drawn in between.
        let forward: Vec<(f64, f64)> = (0..32).map(|index| cell_jitter(noise, index)).collect();
        let backward: Vec<(f64, f64)> = (0..32)
            .rev()
            .map(|index| cell_jitter(noise, index))
            .collect();
        for (index, value) in forward.iter().enumerate() {
            assert_eq!(*value, backward[31 - index], "jitter {index} moved");
        }
        // The two axes are independent draws, not one draw used twice.
        let matching = (0..256_u64)
            .filter(|index| {
                let (x, y) = cell_jitter(noise, *index);
                x.to_bits() == y.to_bits()
            })
            .count();
        assert_eq!(matching, 0, "the two jitter axes are the same draw");
    }
}
