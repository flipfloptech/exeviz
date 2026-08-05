//! The marks: **one star per function with file-backed bytes, one point per
//! thunk, one accent at the entry**, and the ladders their glow and vanes are
//! quoted against.
//!
//! # The star statistic is the orrery's, unquantised
//!
//! §7.8's brightness statistic is `log2(1 + instr_count) + 0.55 ·
//! log2(1 + callers_in)`, and the orrery spends it on a **seven-rank magnitude
//! ladder** because an engraver cuts seven dot sizes. §7.16.2's third
//! measurement is what that ladder loses: 26.9% (`ls`), 14.2% (`kernel32`) and
//! 21.8% (`bat`) of the statistic's variance survives *inside* a magnitude bin,
//! invisible, and 180 of 327, 1,538 of 2,796 and 2,346 of 4,265 stars are
//! magnitude VII — one indistinguishable dot. So this plate carries the
//! statistic continuously. It is a refinement of a mark the orrery already draws
//! rather than a new channel, and §7.16.2 states it at that weight.
//!
//! **The luminance is a rank, not a stretch**, and that is §7.2.3 tier 1's
//! answer read carefully: on a subject whose functions are all much of a size
//! the statistic spans 1.58–4.19 (the sparse fixture, against `ls`'s
//! 1.00–13.25), so a min–max stretch puts the median star at level 0.85 and the
//! sky goes flat. A rank over the plate's own population is strictly monotone in
//! the statistic and adapts to the subject, which is the property the orrery's
//! ladder has and the reason §7.2.3 records rank-based sizing as a legitimate
//! third answer to the sparse case.
//!
//! # What is gauged and what is fixed (§7.2.3, §7.16.7)
//!
//! Subject-gauged, by the mean on-screen star separation `2/√N`: the glow radius
//! and the vane length. Fixed-population, in canvas units scaled by
//! `size/2048`: the core's own width — a point source spread by the optics, the
//! same for every star — the ground grain, and the vignette.
//!
//! The **vaned** population is gauged too, and §7.16.7's amendment records why:
//! the design's fixed 256 is 6% of `bat` and **78% of `ls`**, which on a
//! 327-star sky is a lattice of crosses rather than a few bright foreground
//! stars. [`SPIKED_FRACTION`] with [`SPIKED_MIN`] and [`SPIKED_MAX`] is a
//! genuine handful, and §12.3's row is corrected with it.
//!
//! # Caps: none, and the reason is the schema's
//!
//! §12.3 gives this plate no reportable cap and §7.16.7 says why: `MAX_FUNCTIONS`
//! is 65,536, so a `functions.len() > 65_536` guard is unreachable — the
//! orrery's identical `MAX_STARS` is dead code in the same way, which is
//! §11.8.1 rule 3's vacuous channel approached from the other side. This plate
//! therefore truncates nothing and reports nothing, and owes rule 3's other
//! half instead: `the_densest_reachable_subject_leaves_every_limit_clear` drives
//! the schema's own maximum through the marks and asserts the headroom.

use exeviz_core::features::limits::MAX_FUNCTIONS;
use exeviz_core::features::{Function, Thunk};

use crate::address::AddressMap;
use crate::field::sky::Axis;
use crate::seed::LayerNoise;

use super::volume::{Flow, MARK_ADVECTION};

/// Weight of `log2(1 + callers_in)` in a star's brightness (§7.8).
pub(super) const CALLERS_WEIGHT: f64 = 0.55;

/// Sub-cell jitter, as a fraction of one order-12 lattice cell (§7.8).
pub(super) const CELL_JITTER: f64 = 0.9;

/// Share of the star population that carries diffraction vanes (§7.2.3 tier 1).
pub(super) const SPIKED_FRACTION: f64 = 0.004;

/// Floor and ceiling on the vaned population.
pub(super) const SPIKED_MIN: usize = 6;
pub(super) const SPIKED_MAX: usize = 64;

/// Where thunk jitter indices start, so that a thunk and a star cannot draw the
/// same sub-cell offset from §6.3's indexed noise.
///
/// `MAX_FUNCTIONS` is the schema's own cap on `code.functions`, so a function
/// index is below it and the two families are disjoint by construction. That is
/// a *use* of the schema's bound rather than a cap of this plate's — §12.3 gives
/// this plate none — and a hand-edited sidecar carrying a larger index costs a
/// shared sub-cell offset, which moves a mark by under a pixel and breaks no
/// invariant.
const THUNK_JITTER_BASE: u64 = MAX_FUNCTIONS as u64;

/// §7.8's brightness statistic, unquantised (§7.16.2's third measurement).
pub(super) fn brightness(instr_count: u32, callers_in: u32) -> f64 {
    libm::log2(1.0 + f64::from(instr_count))
        + CALLERS_WEIGHT * libm::log2(1.0 + f64::from(callers_in))
}

/// Sub-cell jitter for one element, from the `"jitter"` layer (§6.3).
fn cell_jitter(noise: LayerNoise, index: u64) -> (f64, f64) {
    (
        0.5 + CELL_JITTER * (noise.unit(2 * index) - 0.5),
        0.5 + CELL_JITTER * (noise.unit(2 * index + 1) - 0.5),
    )
}

/// The file offset a function is placed at (§7.8: entry first, ranges after).
///
/// This is the half of "function → point" that §7.16.1's promotion deliberately
/// does **not** cover: `field::sky` owns offset → disc, and which functions a
/// plate places and where in their range it places them stays plate-private. A
/// plate that wanted the orrery's star *selection* as well as its coordinates
/// would be asking for something the promotion does not give.
fn function_offset(
    function: &Function,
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

/// One star: the statistic, its rank, its depth and where the projection put it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Star {
    /// The function's own index, which is also the tie-break in every ordering
    /// this plate takes (§10 mechanism 3).
    pub(super) function: u32,
    /// §7.8's brightness statistic, unquantised.
    pub(super) statistic: f64,
    /// That statistic as a **rank** in `[0, 1]` over this sky's own population,
    /// brightest at 1.0 — continuous where the orrery's ladder has seven steps,
    /// and strictly monotone in the statistic (module docs).
    pub(super) level: f64,
    /// The star's own axis position, which is its depth in the stack: front to
    /// back among the stars is **file order**, and the alternative — depth by
    /// brightness — would assert that bright is near, which is not a fact about
    /// a binary.
    pub(super) depth: f64,
    /// Where the shared projection put it, in unit-disc coordinates.
    pub(super) at: (f64, f64),
}

/// Every function with file-backed bytes, placed and ranked.
///
/// No cap and no truncation (module docs): the population is `code.functions`,
/// which the schema bounds at `MAX_FUNCTIONS`.
pub(super) fn stars(
    functions: &[Function],
    map: &AddressMap,
    axis: &Axis,
    flow: &Flow,
    jitter: LayerNoise,
) -> Vec<Star> {
    let mut stars: Vec<Star> = Vec::with_capacity(functions.len());
    let mut intervals: Vec<(u64, u64)> = Vec::new();
    for function in functions {
        let Some(offset) = function_offset(function, map, &mut intervals) else {
            continue;
        };
        let t = axis.at(offset);
        let at = flow.place(
            MARK_ADVECTION,
            t,
            cell_jitter(jitter, u64::from(function.index)),
        );
        stars.push(Star {
            function: function.index,
            statistic: brightness(function.instr_count, function.callers_in),
            level: 0.0,
            depth: t,
            at,
        });
    }
    rank(&mut stars);
    stars
}

/// Assign every star its rank in `[0, 1]`, brightest at 1.0.
///
/// Ordered by `(statistic asc, function index asc)`, so the ranking is a total
/// order and two functions with identical statistics rank in file order rather
/// than in whatever order the sort happened to leave them (§10 mechanism 3).
#[allow(clippy::cast_precision_loss)]
fn rank(stars: &mut [Star]) {
    let mut order: Vec<usize> = (0..stars.len()).collect();
    order.sort_by(|left, right| {
        stars[*left]
            .statistic
            .partial_cmp(&stars[*right].statistic)
            .unwrap_or(core::cmp::Ordering::Equal)
            .then_with(|| stars[*left].function.cmp(&stars[*right].function))
    });
    let last = (stars.len().max(2) - 1) as f64;
    for (rank, slot) in order.into_iter().enumerate() {
        stars[slot].level = (rank as f64 / last).clamp(0.0, 1.0);
    }
}

/// Thunk points, as the orrery draws them — one per file-backed `Thunk`.
///
/// The population is `code.thunks` and nothing else, which is §7.16.4's thunk
/// row: they are not functions, and none is drawn where a function is because
/// the two families are placed from disjoint jitter indices at their own offsets.
pub(super) fn thunk_positions(
    thunks: &[Thunk],
    map: &AddressMap,
    axis: &Axis,
    flow: &Flow,
    jitter: LayerNoise,
) -> Vec<(f64, (f64, f64))> {
    thunks
        .iter()
        .enumerate()
        .filter_map(|(index, thunk)| {
            let offset = map.file_off(thunk.va)?;
            let t = axis.at(offset);
            let identity = THUNK_JITTER_BASE + index as u64;
            Some((
                t,
                flow.place(MARK_ADVECTION, t, cell_jitter(jitter, identity)),
            ))
        })
        .collect()
}

/// How many stars carry vanes on this subject (§7.2.3 tier 1).
///
/// **The floor vanes every star on a population of five or fewer, and that is
/// declared rather than discovered**: `SPIKED_MIN.min(population)` is what keeps a
/// tiny sky from having no bright star at all, and at three stars it makes all three
/// bright — the lattice of crosses §7.16.7's amendment corrected 256 down to avoid,
/// arriving at the other end of the range (the review's note 31). No fixture and no
/// dogfooding subject is within two orders of magnitude of it — the thinnest is `ls`
/// at 327 marks — the clamp cannot panic, and
/// `the_glow_and_the_vanes_are_functions_of_the_stars_own_level` pins both ends of
/// the ladder, so the behaviour is bounded and stated rather than left for whoever
/// first renders a five-function binary.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub(super) fn spiked(population: usize) -> usize {
    let gauged = (SPIKED_FRACTION * population as f64).round() as usize;
    gauged.clamp(SPIKED_MIN.min(population), SPIKED_MAX)
}

/// The indices of the vaned stars: the brightest [`spiked`] of them, by
/// `(level desc, function index asc)`.
pub(super) fn vaned(stars: &[Star]) -> Vec<bool> {
    let mut order: Vec<usize> = (0..stars.len()).collect();
    order.sort_by(|left, right| {
        stars[*right]
            .level
            .partial_cmp(&stars[*left].level)
            .unwrap_or(core::cmp::Ordering::Equal)
            .then_with(|| stars[*left].function.cmp(&stars[*right].function))
    });
    let mut flags = vec![false; stars.len()];
    for slot in order.into_iter().take(spiked(stars.len())) {
        flags[slot] = true;
    }
    flags
}
