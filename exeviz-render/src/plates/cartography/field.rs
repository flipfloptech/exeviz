//! The height field: **entropy is elevation** (design §7.10).
//!
//! > Four Hilbert lattices at orders 3–6 (8² … 64² cells) each carry the exact
//! > coverage-weighted mean of `EntropyCurve` over the file interval their
//! > cell owns — the schema's own rule, so no byte is ever read — summed with
//! > weights `[1.0, 0.68, 0.34, 0.13]`.
//!
//! Everything here is a pure function of `Features` and the two layer seeds
//! (`"warp"` and `"relief"`), so a render from a sidecar with the binary
//! absent is byte-identical to one from the binary (invariant B1).
//!
//! # The order the terrain is built in, and why each step is where it is
//!
//! 1. **The pyramid.** Four lattices, quintic-sampled and weighted. A crude
//!    multi-resolution pyramid of one 1-D signal: big massifs from the coarse
//!    level, local ground from the fine one.
//! 2. **The stretch.** `× 1.75` about its own middle, because entropy inside
//!    one binary spans perhaps two bits and §7.4.3 records that the ramp is
//!    flatter than the data. Without it the relief is mostly noise and the map
//!    stops being about the file.
//! 3. **The detail**, all of it amplitude-modulated by the local entropy:
//!    an anisotropic ridged spine whose strike is the binary's own seed, two
//!    octaves of hills, and a crinkle **deliberately below one contour
//!    interval** (§7.10's normative invariant, and [`CRINKLE_AMP`]).
//! 4. **Normalisation on the interior only**, because the drowned rim must not
//!    decide the scale — §7.10's first recorded failure.
//! 5. **Histogram equalisation at [`EQUALIZE`] = 0.25**, not 1.0, and §7.10
//!    says why: equalisation amplifies noise by the local slope of the CDF,
//!    which is largest exactly where the field is flattest.
//! 6. **The fall into the ocean**, measured against a wobbled superellipse in
//!    *address-square* coordinates rather than against the sheet edge — the
//!    second recorded failure, where the picture's strongest line was an
//!    artefact of the page.
//! 7. **Sea level**, the 34th percentile of the **interior** height histogram.
//! 8. **The coast crinkle**, a bell-weighted band around sea level, so the
//!    shoreline is fractal while the inland contours stay clean.
//! 9. **The shore transform** ([`crate::field::distance`]), which remembers
//!    the nearest land *cell* — the third recorded failure, settlements
//!    stranding at sea.
//!
//! # The warp is a flow, and that is a change from the prototype
//!
//! §7.10 asks for "a **domain warp** (±7.5%) dissolving the fold's
//! axis-aligned structure" and does not say what kind. The prototype used a
//! one-shot displacement — [`Noise::warp`] at 0.075 — and this plate uses the
//! area-preserving flow PR 15 built ([`Curl`]). [`WARP`] carries the
//! measurements the choice was made on.

use exeviz_core::features::Features;

use crate::field::distance::Nearest;
use crate::field::hilbert;
use crate::field::noise::{smoothstep, Curl, Noise};

/// Field resolution, cells per side.
///
/// Fixed at every canvas size, so the same binary draws the same coastline at
/// 512² and 8192² and only the ink gets finer. A subject-independent constant
/// too: the terrain is the *survey*, and a survey is not redrawn because the
/// sheet was printed larger.
pub(super) const GRID: usize = 768;

/// §7.10: **four Hilbert lattices at orders 3–6** (8² … 64² cells).
pub(super) const LATTICE_ORDERS: [u32; 4] = [3, 4, 5, 6];

/// §7.10's weights, coarse first.
pub(super) const LATTICE_WEIGHTS: [f64; 4] = [1.0, 0.68, 0.34, 0.13];

/// Hilbert order that places one address on the sheet: a 1024² lattice.
///
/// Not §7.10's — the design fixes the *elevation* lattices and leaves the
/// placement fold to the plate. Order 10 puts 1,048,576 cells under the
/// address square, so at `bat`'s 4,265 functions two settlements share a cell
/// only when their entry points are within `file_size / 2^20` of each other,
/// and the cell is 1.6 px at 2048² — finer than any mark the plate draws.
pub(super) const PLACE_ORDER: u32 = 10;

/// §7.10: sea level is the **34th percentile of the interior height
/// histogram**. "About a third of the country is water, and *where* it is is
/// decided by the entropy curve."
pub(super) const SEA_QUANTILE: f64 = 0.34;

/// §7.10: histogram equalisation "is applied at 0.25, not 1.0".
///
/// 1.0 would be pure equal-area contours. The design settles this and the
/// reason is worth keeping next to the constant, because 1.0 is what a
/// cartography textbook would say: equalisation amplifies noise in flat
/// regions by the local slope of the CDF, and the flat regions are where this
/// field's noise is all there is.
pub(super) const EQUALIZE: f64 = 0.25;

/// §7.10: **a domain warp (±7.5%)**.
pub(super) const WARP_AMP: f64 = 0.075;

/// Detail-noise amplitude at full entropy — the ridged spine and the hills
/// together, before the roughness modulation.
pub(super) const DETAIL_AMP: f64 = 0.34;

/// Fine roughness amplitude — **under one contour interval, on purpose**.
///
/// §7.10's normative invariant: "the fine detail amplitude must be less than
/// one contour interval… every octave spawned its own closed loop and the land
/// turned to fur". One interval is `(1 − sea)/13` ≈ 0.050 of normalised
/// height, and this is 0.030 of it *before* the ±1 range of the noise is taken
/// into account, so the crinkle's own peak-to-peak is 0.060 and its RMS
/// contribution is far below the interval.
///
/// The invariant is measured on the **finished field** rather than argued from
/// this constant, because the warp and the hills contribute to the same band —
/// `fine_detail_stays_under_one_contour_interval`.
pub(super) const CRINKLE_AMP: f64 = 0.030;

/// Extra roughness in a bell-shaped band around sea level, where a coast earns
/// its character (§7.10's "extra **coast crinkle**").
pub(super) const COAST_CRINKLE: f64 = 0.055;

/// Half-width of that band, in normalised height. The weight is
/// `exp(−(Δh/band)²)`, so it is negligible three bands out and the loop is cut
/// there.
pub(super) const COAST_BAND: f64 = 0.035;

/// How deep the ocean beyond the survey is pushed — §7.10's "gentle fall",
/// left at the prototype's value because that is what the composition was
/// proofed at.
pub(super) const EDGE_DROP: f64 = 0.62;

/// A second, deeper fall that begins **outside the address square** and is not
/// gentle.
///
/// §7.10's slope is about the *transition*: "a slope of the same order as the
/// country's own relief, not a wall, so high ground still reaches the shore as
/// headlands and islands". That is the shore's business and [`EDGE_DROP`]
/// keeps it. Past the square there is a different sentence in the same
/// paragraph — "everything beyond it is ocean containing **no bytes at all**"
/// — and a hard floor out there is not an artefact of the page, because there
/// is no data out there for it to be an artefact *of*.
///
/// It exists because the warp reaches: the realised peak displacement is
/// 0.0781 of the sheet on one field and 0.1002 over the eight
/// `the_warp_never_folds_the_sheet_over_itself` sweeps, against the 0.08 of
/// ocean margin `DOMAIN` leaves, so a
/// plateau the warp carries over the boundary can survive the gentle fall and
/// land on the border rule. That is §7.10's "the coast must not be the frame"
/// arriving by a route the design does not describe — not the normalisation,
/// which is read off the interior exactly as §7.10 says, but the warp's own
/// reach. Measured on `kernel32`, the biggest of the three countries: **7.2%
/// of the sheet's top and bottom border band is land without this and 1.4%
/// with it**, while `ls` — the sparse subject, which has canvas to spare and
/// must not be shrunk (§7.2.3) — is unmoved at 0.7% and keeps its land, which
/// a deeper *gentle* fall would have taken from it (0.78 costs `ls` its
/// median block σ, 1.12 → 0.82, for no containment it needed).
pub(super) const OCEAN_FLOOR: f64 = 0.90;

/// Where that second fall begins and ends, in units of the address square's
/// half-width. It starts *at* the square's own edge, so nothing inside the
/// surveyed region is touched by it.
pub(super) const OCEAN_BAND: (f64, f64) = (1.00, 1.34);

/// Width of the drowned margin, in units of the address square.
pub(super) const EDGE_BAND: f64 = 0.10;

/// Where the wobbled superellipse sits, as a fraction of the address square's
/// half-width.
///
/// **Not 1.0, and the margin is the warp's.** §7.10's first recorded failure
/// is "the coast must not be the frame", and the way it comes back is not the
/// one the design describes: the fall is measured against the superellipse in
/// address-square coordinates, as it should be, but the *warp* then displaces
/// the sample by up to 0.0781 of the sheet on one field, and 0.1002 over the
/// eight `the_warp_never_folds_the_sheet_over_itself` sweeps — about the same
/// as, and on some fields more than, the 0.08 of sheet that separates the
/// address square from the paper's edge. A shore at 1.0 therefore puts
/// `kernel32`'s south-west headland on the border rule. 0.92 is that
/// displacement plus a little, so the country is bounded by its own coastline
/// at every subject rendered.
///
/// What this constant does, and what [`OCEAN_FLOOR`] does, are two mechanisms
/// at two radii, and `the_country_stays_inside_its_own_sheet` separates them:
/// this one governs the **shoulder**, the 8–12% ring just inside the square's
/// own edge (14.94% of it is land shipped, 23.56% with the shore at 1.0),
/// while the floor governs the outermost 4%.
pub(super) const EDGE_SHORE: f64 = 0.92;

/// Exponent of the superellipse the ocean is measured against.
///
/// 4.4 is between a circle (2) and a square (∞): a circle wastes the sheet's
/// corners and a square puts the coast on the frame, which is §7.10's first
/// recorded failure.
pub(super) const EDGE_EXPONENT: f64 = 4.4;

/// §7.10: the fold "occupies the middle **84%** of the sheet (`DOMAIN`,
/// output-defining and therefore normative); everything beyond it is ocean
/// containing no bytes at all".
pub(super) const DOMAIN: f64 = 0.84;

/// Cells per side of the shore transform.
///
/// A third of [`GRID`], because what it answers — "where is the nearest
/// land" — is used to move a mark a long way, not to place it precisely: the
/// mark then walks the height gradient for the last few cells. 256² also keeps
/// the transform's two pass pairs at half a millisecond.
pub(super) const SHORE_GRID: usize = 256;

/// §7.10's stretch: entropy "is stretched 1.75× about its own middle before
/// anything else is added", and the same 1.75 appears in the cartouche's
/// bits-per-unit conversion, which is why it is one constant.
pub(super) const STRETCH: f64 = 1.75;

/// The middle the stretch is taken about, in lattice units (mean entropy over
/// 4096).
///
/// 0.55 rather than 0.5: real binaries sit above the middle of the entropy
/// quantisation — `ls` runs p10 1114 → p90 2870 of 4096 (§7.4.3) — so a
/// stretch about 0.5 would push most of the country uphill and drown the rest.
pub(super) const STRETCH_PIVOT: f64 = 0.55;

/// The plate's stage-3 domain warp: **the area-preserving flow, not a
/// displacement** — and the reason is the fold margin, not the inverse.
///
/// # What §7.10 fixes and what it leaves open
///
/// §7.10 gives one number — "a **domain warp** (±7.5%) dissolving the fold's
/// axis-aligned structure" — and no ladder, no octave count and no
/// construction. The prototype answered it with [`Noise::warp`] at 0.075, a
/// one-shot displacement; PR 15 then replaced the orrery's displacement warp
/// with the time-1 flow of a divergence-free field ([`Curl`]), and the
/// question this plate had to answer is whether that carries over.
///
/// # The asymmetry, and why it still lands on the flow
///
/// The orrery's case is about **density**: a folding map throws caustics, its
/// stipple's density is drawn through the map, and the caustics then become
/// the plate's finest structural band, which §7.2.1 corollary 1 forbids.
/// Warping a *scalar height field* has no such problem — a height field has
/// no density to concentrate, and a fold in the sample map merely resamples
/// the same terrain twice.
///
/// This plate does both. The field is sampled through the forward map and
/// **every settlement, port, road end, province and spot height is placed or
/// read through the inverse**, so the map has to be invertible for §7.10's own
/// premise to hold — "the sheet is the address space… so locality survives
/// both ways" — and the two directions have to be the *same* map, or a town
/// stands on ground its bytes did not make.
///
/// # The argument, in the form review C4 left it
///
/// The first version of this comment argued the inverse: "a displacement warp
/// has no exact inverse", 89.59 px against 0.31 px, 290×. **That is
/// withdrawn.** The displacement's inverse is not exact in closed form, but
/// six Newton steps reach 9.825e-14 of the sheet — 0.0000 px at 2048² — so
/// the 290× compared an unconverged inverse against a converged one and does
/// not survive. The rows are kept live in
/// `the_warp_inverse_round_trips_to_a_fraction_of_a_pixel` so that the
/// refutation cannot quietly stop reproducing.
///
/// What decides it is the **fold margin**, measured over eight fields rather
/// than the one the first version used
/// (`the_warp_never_folds_the_sheet_over_itself`, `det J` by central
/// differences at 1e-5, 48² samples per field):
///
/// | stage 3 | `det J` over eight fields | folded | peak `\|∇d\|` |
/// |---|---|---|---|
/// | displacement 0.075 — the prototype | 0.0983 … 0.3148 | 0.000% | **1.0675** |
/// | **the flow — shipped** | **0.9687 … 0.9826** | **0.000%** | — |
/// | §7.8's published ladder, same fields | 0.9470 | 0.000% | — |
///
/// Neither map folds on eight fields. The difference is what that fact rests
/// on. **The flow's velocity is exactly divergence-free** — `∇⊥ψ` of a scalar
/// ladder, measured `max |div v|` = 0.0000 — so its time-1 map is
/// area-preserving *by construction*, and the 0.03 it is away from `det J` = 1
/// is the RK2 residual, which the step count controls and which is reported
/// rather than iterated against (§10 mechanism 4). **The displacement's 0.10
/// is not a construction; it is the eight fields we looked at.** Its `|∇d|`
/// already peaks at 1.0675 — above 1, the threshold at which the inverse
/// stops being the unique fixed point of `p ← q − d(p)`, which is exactly why
/// its cheap inverses miss and Newton is needed — and nothing about the
/// ladder says the next binary's seed keeps `det J` positive.
///
/// The same asymmetry answers the inverse question without any accuracy
/// claim: [`Curl::reversed`] is *the same ladder run backwards*, so the
/// inverse costs what the forward map costs, needs no Jacobian, and exists
/// because of how the map is built. Newton on the displacement needs four
/// evaluations per iteration for the Jacobian, six iterations, and a `det J`
/// that stays away from zero — a guarantee it does not have.
///
/// # It is the step count that buys the guarantee, not the octave count
///
/// Same test, one field, sweeping [`WARP_STEPS`] with everything else held:
///
/// | steps | `det J` | folded |
/// |---|---|---|
/// | 1 (the one-shot curl) | −3.3143 | 1.910% |
/// | 2 | −0.0303 | 0.043% |
/// | 4 | 0.8863 | 0.000% |
/// | **8 — shipped** | **0.9776** | **0.000%** |
/// | 16 | 0.9947 | 0.000% |
///
/// An exactly divergence-free velocity gives an area-preserving flow for any
/// ladder; what a *fixed* step count gives is an approximation of it, and the
/// error grows with the ladder's velocity gradient. So a taller ladder does
/// not lose the guarantee — it raises the price of it. Eight steps put this
/// plate at 0.9687 over eight fields against 0.9470 for §7.8's published
/// ladder (0.06, four octaves, persistence 0.62, eight steps) at the same
/// count, so **this plate's flow is integrated at least as finely as the one
/// this construction came from**, which is the check review C4 asked for.
/// That ladder is written out in the test rather than imported, because
/// §7.2.6 forbids a plate reaching into another plate's module.
///
/// # Three octaves, and a measurement correction
///
/// The first version of this comment said a fourth octave reaches `det J`
/// −5.06 and "folds on 0.022% of the sheet". **That was a finite-difference
/// artefact**: at `h` = 1/4096 the four-octave map's third derivative is too
/// large for a central difference, and the same map reads +0.71 at `h` = 1e-5
/// while the shipped three-octave map reads 0.9687 at both. The fourth octave
/// does not fold the continuum.
///
/// What it does do is fold the sheet **at the resolution the plate samples
/// it**, which is the property that actually matters here, and the test
/// measures it with no finite differences at all — advect a grid, take the
/// signed area of each cell's image:
///
/// | ladder | cells turned over at 1/384 | smallest cell |
/// |---|---|---|
/// | **three octaves — shipped** | **0** | 0.8213 of its own area |
/// | four octaves | 546 | −13.5334 |
///
/// The four-octave flow filaments below the field's own grid: the sheet
/// cannot resolve it, so as this plate samples it, it turns over. Three
/// octaves reach a 99 px finest wavelength at 2048², which is where the
/// finest elevation lattice's own cell sits (order 6 over the 84% domain is
/// 27 px at 2048²), so the ladder covers the structure it exists to dissolve
/// and stops.
///
/// | octave | frequency | wavelength @2048² | velocity | @2048² |
/// |---|---|---|---|---|
/// | 0 | 2.30 | 890 px | 0.0750 | 154 px |
/// | 1 | 6.90 | 297 px | 0.0525 | 108 px |
/// | 2 | 20.70 | 99 px | 0.0368 | 75 px |
///
/// [`WARP_LACUNARITY`], [`WARP_PERSISTENCE`], [`WARP_OCTAVES`] and
/// [`WARP_STEPS`] are the plate's own, declared with the sweep they came from
/// rather than inherited silently from §7.8's.
///
/// **Persistence 0.70**, well above the equal-gradient `1/lacunarity` = 0.333
/// and above the orrery's 0.62, for the reason §7.8 records — value noise
/// does not saturate, so the textbook ladder leaves the fine octaves too
/// small to bend anything. Measured on this plate at 192²: 0.5 leaves 22.19%
/// of the coast axis-aligned and 0.70 leaves 16.62%, at a `det J` cost of
/// 0.9931 → 0.9780 on one field.
///
/// # What the seam measurement says, which is not what it said before
///
/// `the_warp_bends_the_folds_seams_rather_than_covering_them` is §11.8.1 rule
/// 6 applied: every candidate is measured with the plate's coast crinkle and
/// with it removed, because the crinkle puts structure at exactly the scale a
/// direction statistic reads. Live at 192², axis-aligned share of the
/// coastline:
///
/// | stage 3 | crinkle on | crinkle off |
/// |---|---|---|
/// | none | 36.92% | 38.82% |
/// | displacement 0.075 | 16.14% | 16.10% |
/// | the flow — shipped | 14.12% | 16.62% |
/// | flow, four octaves | 11.97% | 14.08% |
/// | flow, persistence 0.5 | 20.05% | 22.19% |
/// | flow, four steps | 14.61% | 16.23% |
///
/// Both maps more than halve the unwarped share, which is the claim that
/// survives the control. The ordering between them does not: the flow moves
/// **2.50** points when the crinkle is taken away and the displacement moves
/// **0.04**, so with the confound removed the displacement is ahead by 0.5
/// points. That is a real finding and it is why the seam table is not what
/// the choice rests on.
///
/// **A fourth thing the ladder had to leave room for**, and it is why
/// [`EDGE_SHORE`] is 0.92 rather than 1.0: the realised peak displacement is
/// 0.1002 of the sheet over the same eight fields (0.0781 on the one the
/// first version measured), and the ocean margin outside the address square
/// is only `(1 − DOMAIN)/2` = 0.08. A warp this wide will carry a coastline
/// onto the border rule unless the country is drawn inside it —
/// `the_country_stays_inside_its_own_sheet` measures what happens when it is
/// not.
pub(super) const WARP: Curl = Curl {
    displacement: WARP_AMP,
    frequency: WARP_FREQUENCY,
    lacunarity: WARP_LACUNARITY,
    persistence: WARP_PERSISTENCE,
    octaves: WARP_OCTAVES,
    steps: WARP_STEPS,
};

/// Frequency of the warp's longest wavelength, in periods across the sheet.
///
/// 2.3, inherited from [`Noise::warp`]'s own primary bundle — the frequency
/// the prototype's composition was proofed at, so the large-scale shape of the
/// country is the one that was drawn.
pub(super) const WARP_FREQUENCY: f64 = 2.3;

/// Frequency ratio between warp octaves. Not §7.10's; see [`WARP`].
pub(super) const WARP_LACUNARITY: f64 = 3.0;

/// Velocity ratio between warp octaves. Not §7.10's; see [`WARP`] for the
/// sweep — with the crinkle control applied, 0.5 leaves 22.19% of the coast
/// axis-aligned against 0.70's 16.62%, and 0.70 pays 0.015 of `det J` margin
/// for that (0.9931 → 0.9780 on one field).
pub(super) const WARP_PERSISTENCE: f64 = 0.70;

/// Octaves in the warp ladder. Not §7.10's; see [`WARP`] for why three rather
/// than the orrery's four: the fourth octave does not fold the continuum —
/// that claim was a finite-difference artefact and is withdrawn — but it
/// filaments below the field's own grid, turning over 546 of 384² advected
/// cells where the shipped ladder turns over none.
pub(super) const WARP_OCTAVES: u32 = 3;

/// Midpoint (RK2) steps the unit-time flow is integrated in — a **fixed**
/// count, never a convergence (§10 mechanism 4).
///
/// Eight, swept: on the plate's own ladder and one fixed field, `det J`
/// bottoms out at −3.3143 with **1.910% of the sheet folded** at one step,
/// −0.0303 and 0.043% at two, 0.8863 and nothing at four, **0.9776** at eight
/// and 0.9947 at sixteen. (Measured at a finite-difference width of 1e-5;
/// the first cut of these rows used 1/4096, which does not resolve a folding
/// ladder — see [`WARP`].)
///
/// **Four already folds nowhere, and is not taken, because the *inverse* rides
/// on the same residual.** The backward flow is this integrator run the other
/// way, so its round-trip error is the integrator's error twice: measured,
/// 0.31 px at 2048² at eight steps and **2.69 px at four** — about the width
/// of a village symbol, and the difference between a town standing on its own
/// ground and a town standing next to it. Four steps is a live row in
/// `the_warp_inverse_round_trips_to_a_fraction_of_a_pixel`, labelled with what
/// it would save: **26% of the render**, since the flow is about half of a
/// 2.2 s 512² sheet and half of that is the step count. The plate spends it,
/// at 4.9 s for a 2048² render against `CostClass::Fast`'s 15 s ceiling.
pub(super) const WARP_STEPS: u32 = 8;

/// The strike of the ranges: how many discrete angles the ridge direction can
/// take.
///
/// A quantised draw rather than a continuous one so the angle is a small
/// structural choice that survives a rebuild, in the spirit of §6.4's lane 2.
const STRIKE_STEPS: u64 = 512;

/// Which map stage 3 uses — the shipped flow, and the two candidates it was
/// chosen over, kept as **live controls** rather than as remembered numbers
/// (§11.8.1 rule 1).
///
/// A plate does not need three warps; a plate that *chose* one needs the other
/// two to still be measurable, because every figure in [`WARP`]'s
/// documentation is a comparison and a comparison whose other side has been
/// deleted is a claim.
///
/// The two controls are `#[cfg(test)]`, which is the strongest available
/// statement that the plate has **one** warp: a shipping build cannot
/// construct the other two, so "the displacement is still in there somewhere"
/// is not a thing a reader has to check.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Warping {
    /// The shipped map: the time-1 flow of a divergence-free field.
    Flow(Curl),
    /// The prototype's map: a one-shot displacement, inverted by reflection.
    #[cfg(test)]
    Displacement(f64),
    /// No warp at all — the control that says what the fold's own seams look
    /// like.
    #[cfg(test)]
    None,
}

impl Warping {
    /// Sheet coordinate → warped sheet coordinate.
    pub(super) fn forward(self, noise: Noise, x: f64, y: f64) -> (f64, f64) {
        match self {
            Warping::Flow(curl) => curl.advect(noise, x, y),
            #[cfg(test)]
            Warping::Displacement(amplitude) => noise.warp(x, y, amplitude),
            #[cfg(test)]
            Warping::None => (x, y),
        }
    }

    /// The inverse of [`Warping::forward`].
    ///
    /// Exact to the integrator's residual for the flow — the same ladder run
    /// backwards. For the displacement it is [`Noise::unwarp`], the single
    /// reflection the prototype used, which is the *cheap* inverse and not
    /// the accurate one: see [`WARP`] for the correction review C4 forced,
    /// and `the_warp_inverse_round_trips_to_a_fraction_of_a_pixel` for the
    /// converged Newton row measured beside it.
    pub(super) fn inverse(self, noise: Noise, x: f64, y: f64) -> (f64, f64) {
        match self {
            Warping::Flow(curl) => curl.reversed().advect(noise, x, y),
            #[cfg(test)]
            Warping::Displacement(amplitude) => {
                let (ux, uy) = noise.unwarp(x, y, amplitude);
                (ux.clamp(0.0, 1.0), uy.clamp(0.0, 1.0))
            }
            #[cfg(test)]
            Warping::None => (x, y),
        }
    }
}

/// Everything about the terrain a control may vary.
///
/// [`Tuning::SHIPPED`] is the plate; every other value is a control that some
/// test drives, and they are constructed by `..Tuning::SHIPPED` so a control
/// differs from the sheet in exactly the term it names.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Tuning {
    /// The fine crinkle's amplitude ([`CRINKLE_AMP`]).
    pub(super) crinkle: f64,
    /// The coast crinkle's amplitude ([`COAST_CRINKLE`]).
    pub(super) coast_crinkle: f64,
    /// The ridged spine and hills together ([`DETAIL_AMP`]).
    pub(super) detail: f64,
    /// Histogram equalisation ([`EQUALIZE`]).
    pub(super) equalize: f64,
    /// Stage 3.
    pub(super) warp: Warping,
    /// Where the wobbled superellipse sits ([`EDGE_SHORE`]).
    pub(super) edge_shore: f64,
    /// The hard fall outside the address square ([`OCEAN_FLOOR`]).
    pub(super) ocean_floor: f64,
    /// Cells per side of the height field.
    ///
    /// [`GRID`] on the sheet. A **comparison** between two tunings does not
    /// need the shipped resolution — what it needs is one resolution for both
    /// sides — so the tests that measure three warps against each other build
    /// at [`Tuning::PROBE_GRID`] and say so, and the tests that measure the
    /// *shipped field* (the fine-detail invariant, sea level) build at
    /// [`GRID`]. Every figure quoted from a probe-grid measurement names the
    /// grid it was taken on, because the absolute values move with it and only
    /// the ordering is portable.
    pub(super) grid: usize,
}

impl Tuning {
    /// The plate, as it ships.
    pub(super) const SHIPPED: Tuning = Tuning {
        crinkle: CRINKLE_AMP,
        coast_crinkle: COAST_CRINKLE,
        detail: DETAIL_AMP,
        equalize: EQUALIZE,
        warp: Warping::Flow(WARP),
        edge_shore: EDGE_SHORE,
        ocean_floor: OCEAN_FLOOR,
        grid: GRID,
    };

    /// The resolution a *comparison* is measured at: a quarter of the sheet's
    /// on each axis, so a candidate sweep costs a sixteenth of a render.
    #[cfg(test)]
    pub(super) const PROBE_GRID: usize = 192;
}

/// One elevation lattice: the mean entropy of the file interval each Hilbert
/// cell owns.
#[derive(Debug)]
struct Lattice {
    side: usize,
    values: Vec<f32>,
}

impl Lattice {
    /// §7.10: "each carry the **exact coverage-weighted mean** of
    /// `EntropyCurve` over the file interval their cell owns — the schema's
    /// own rule, so no byte is ever read".
    fn build(features: &Features, order: u32) -> Self {
        let side = 1_usize << order;
        let cells = side * side;
        let mut values = vec![0.0_f32; cells];
        let file_size = features.input.file_size.max(1);
        let curve = &features.bytes.entropy;
        for index in 0..cells {
            // `u128` intermediates: §7.3.1's proportional cell range, which is
            // exact for a file of any size and never divides by the cell count
            // twice.
            #[allow(clippy::cast_possible_truncation)]
            let start = (index as u128 * u128::from(file_size) / cells as u128) as u64;
            #[allow(clippy::cast_possible_truncation)]
            let end = ((index + 1) as u128 * u128::from(file_size) / cells as u128) as u64;
            let mean = curve
                .mean_q(file_size, start, end.max(start + 1))
                .unwrap_or(0);
            let (x, y) = hilbert::d2xy(order, index as u64);
            values[y as usize * side + x as usize] = f32::from(mean) / 4096.0;
        }
        Lattice { side, values }
    }

    /// Quintic-smoothed bilinear sample at unit coordinates.
    ///
    /// Quintic rather than linear because the lattice is the *landform*: a
    /// linear tent leaves a crease along every cell edge, and a crease in a
    /// height field is a contour that runs dead straight along a lattice line
    /// — which is the structure the warp exists to dissolve, put back by the
    /// interpolant.
    fn sample(&self, u: f64, v: f64) -> f64 {
        sample_grid(&self.values, self.side, u, v, true)
    }
}

/// Bilinear (or quintic-bilinear) sample of a row-major square grid at unit
/// coordinates, clamped at the edges.
fn sample_grid(values: &[f32], side: usize, u: f64, v: f64, quintic: bool) -> f64 {
    if side == 0 || values.len() < side * side {
        return 0.0;
    }
    #[allow(clippy::cast_precision_loss)]
    let edge = side as f64;
    let fx = (u * edge - 0.5).clamp(0.0, edge - 1.0);
    let fy = (v * edge - 0.5).clamp(0.0, edge - 1.0);
    let x0 = fx.floor();
    let y0 = fy.floor();
    let (tx, ty) = if quintic {
        (
            crate::field::noise::quintic(fx - x0),
            crate::field::noise::quintic(fy - y0),
        )
    } else {
        (fx - x0, fy - y0)
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (x0, y0) = (x0 as usize, y0 as usize);
    let x1 = (x0 + 1).min(side - 1);
    let y1 = (y0 + 1).min(side - 1);
    let v00 = f64::from(values[y0 * side + x0]);
    let v10 = f64::from(values[y0 * side + x1]);
    let v01 = f64::from(values[y1 * side + x0]);
    let v11 = f64::from(values[y1 * side + x1]);
    let a = v00 + (v10 - v00) * tx;
    let b = v01 + (v11 - v01) * tx;
    a + (b - a) * ty
}

/// The address ↔ sheet correspondence: file offsets folded onto the address
/// square, monotone in the Hilbert index and therefore local both ways.
#[derive(Debug, Clone, Copy)]
pub(super) struct Fold {
    order: u32,
    file_size: u64,
}

impl Fold {
    pub(super) fn new(file_size: u64) -> Self {
        Fold {
            order: PLACE_ORDER,
            file_size: file_size.max(1),
        }
    }

    /// Address-square position of a file offset, unwarped.
    pub(super) fn lattice_point(self, offset: u64) -> (f64, f64) {
        let side = u64::from(hilbert::side(self.order));
        let cells = u128::from(side) * u128::from(side);
        #[allow(clippy::cast_possible_truncation)]
        let index = ((u128::from(offset.min(self.file_size - 1)) * cells
            / u128::from(self.file_size))
        .min(cells - 1)) as u64;
        let (x, y) = hilbert::d2xy(self.order, index);
        #[allow(clippy::cast_precision_loss)]
        let edge = side as f64;
        ((f64::from(x) + 0.5) / edge, (f64::from(y) + 0.5) / edge)
    }

    /// The file offset under an address-square position — the inverse of
    /// [`Fold::lattice_point`] through [`hilbert::xy2d`], which is the same
    /// curve rather than a second one.
    pub(super) fn offset_at(self, u: f64, v: f64) -> u64 {
        let side = u64::from(hilbert::side(self.order));
        #[allow(clippy::cast_precision_loss)]
        let edge = side as f64;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let x = (u * edge).floor().clamp(0.0, edge - 1.0) as u32;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let y = (v * edge).floor().clamp(0.0, edge - 1.0) as u32;
        let index = hilbert::xy2d(self.order, x, y);
        let cells = u128::from(side) * u128::from(side);
        // Round to the middle of the cell's own interval, so an offset taken
        // out and put back lands in the same cell.
        #[allow(clippy::cast_possible_truncation)]
        {
            ((u128::from(index) * u128::from(self.file_size) + cells / 2) / cells) as u64
        }
    }
}

/// A low-resolution scalar field with bilinear sampling — masks, coverage,
/// anything that wants soft edges without a clip path.
#[derive(Debug, Clone)]
pub(super) struct ScalarField {
    /// Cells per side.
    pub(super) side: usize,
    /// Row-major values.
    pub(super) values: Vec<f32>,
}

impl ScalarField {
    /// A field of zeros.
    pub(super) fn new(side: usize) -> Self {
        ScalarField {
            side,
            values: vec![0.0; side * side],
        }
    }

    /// Set one cell.
    pub(super) fn set(&mut self, x: usize, y: usize, value: f32) {
        if x < self.side && y < self.side {
            self.values[y * self.side + x] = value;
        }
    }

    /// Soften.
    pub(super) fn blur(&mut self, passes: u32) {
        blur(&mut self.values, self.side, passes);
    }

    /// Bilinear sample at unit coordinates.
    pub(super) fn sample(&self, u: f64, v: f64) -> f64 {
        sample_grid(&self.values, self.side, u, v, false)
    }
}

/// The finished landscape.
#[derive(Debug)]
pub(super) struct Terrain {
    /// `grid × grid` normalised heights, row-major.
    pub(super) h: Vec<f32>,
    /// Sea level in the same units.
    pub(super) sea: f32,
    /// Entropy bits per unit of normalised height — what the cartouche quotes.
    pub(super) bits_per_unit: f64,
    /// The measured entropy span the conversion came from, in `EntropyCurve`
    /// quanta over 4096 (so `1.0` is the whole 8-bit range).
    pub(super) span: f64,
    shore: Nearest,
    fold: Fold,
    warp: Noise,
    tuning: Tuning,
    grid: usize,
}

impl Terrain {
    /// The same, at a chosen [`Tuning`] — the controls' entry point.
    pub(super) fn build_with(
        features: &Features,
        warp_seed: &[u8; 32],
        detail_seed: &[u8; 32],
        tuning: Tuning,
    ) -> Self {
        let lattices: Vec<Lattice> = LATTICE_ORDERS
            .iter()
            .map(|&order| Lattice::build(features, order))
            .collect();
        let weight_sum: f64 = LATTICE_WEIGHTS.iter().sum();
        let warp = Noise::from_seed(warp_seed);
        let detail = Noise::from_seed(detail_seed);
        let strike = crate::seed::LayerNoise::from_seed(detail_seed);
        // The strike of the ranges: one angle per binary, from its own seed.
        // §7.10 asks for exactly this — "an **anisotropic ridged noise**
        // (strike angle from the binary's own seed)" — so it is an identity
        // draw and is labelled as one.
        #[allow(clippy::cast_precision_loss)]
        let grain_angle =
            (strike.below(0, STRIKE_STEPS) as f64) / (STRIKE_STEPS as f64) * core::f64::consts::PI;
        let grain_cos = libm::cos(grain_angle);
        let grain_sin = libm::sin(grain_angle);

        // The warped sample coordinate of every grid cell, computed once: the
        // flow is eight midpoint steps over three octaves, so it is the most
        // expensive thing on the sheet and it is needed twice (the pyramid and
        // the fall into the ocean).
        let grid = tuning.grid.max(8);
        let mut warped = vec![(0.0_f32, 0.0_f32); grid * grid];
        for gy in 0..grid {
            for gx in 0..grid {
                let (px, py) = cell_centre(gx, gy, grid);
                let (wx, wy) = tuning.warp.forward(warp, px, py);
                let (qx, qy) = to_domain(wx, wy);
                #[allow(clippy::cast_possible_truncation)]
                {
                    warped[gy * grid + gx] = (qx as f32, qy as f32);
                }
            }
        }

        let mut raw = vec![0.0_f32; grid * grid];
        for gy in 0..grid {
            for gx in 0..grid {
                let (px, py) = cell_centre(gx, gy, grid);
                let (qx, qy) = warped[gy * grid + gx];
                let (qx, qy) = (f64::from(qx), f64::from(qy));

                let mut elevation = 0.0;
                for (lattice, weight) in lattices.iter().zip(LATTICE_WEIGHTS) {
                    elevation += weight * lattice.sample(qx.clamp(0.0, 1.0), qy.clamp(0.0, 1.0));
                }
                elevation /= weight_sum;
                // §7.10's 1.75× stretch about the middle.
                elevation = (0.5 + (elevation - STRETCH_PIVOT) * STRETCH).clamp(-0.3, 1.4);

                // Rough where the bytes are dense, smooth where they are not —
                // §7.10's "both amplitude-modulated by local entropy so dense
                // bytes make rugged ground and sparse bytes make plains".
                let rough = 0.68 + 0.32 * elevation.clamp(0.0, 1.0);
                // Ridges run in one direction, as ranges do.
                let rx = px * grain_cos + py * grain_sin;
                let ry = -px * grain_sin + py * grain_cos;
                let spine = detail.ridged(rx + 4.3, ry * 0.42 - 1.7, 2.4, 3) - 0.5;
                let hills = detail.fbm(px, py, 5.0, 2);
                let crinkle = detail.fbm(px + 31.0, py - 17.0, 26.0, 3);
                let relief = elevation
                    + tuning.detail * rough * (1.55 * spine + 0.55 * hills)
                    + tuning.crinkle * crinkle;

                #[allow(clippy::cast_possible_truncation)]
                {
                    raw[gy * grid + gx] = relief as f32;
                }
            }
        }

        blur(&mut raw, grid, 1);

        // Normalise on the **interior**: the drowned rim must not decide the
        // scale, or the whole country flattens into one contour band.
        let (min, max) = interior_extent(&raw, grid, 0.012);
        let span = f64::from(max - min).max(1e-6);
        for value in &mut raw {
            #[allow(clippy::cast_possible_truncation)]
            {
                *value = ((f64::from(*value) - f64::from(min)) / span).clamp(-0.4, 1.5) as f32;
            }
        }

        // Equalise the vertical scale against the country's own histogram, at
        // §7.10's 0.25. The remap is monotone — higher entropy is still higher
        // ground — but it spreads the contours over the sheet instead of
        // packing them onto the few steep places.
        let mut ladder = interior_sample(&raw, grid);
        ladder.sort_unstable_by(f32::total_cmp);
        let steps = ladder.len().max(2);
        for value in &mut raw {
            #[allow(clippy::cast_precision_loss)]
            let rank = ladder.partition_point(|probe| *probe < *value) as f64 / steps as f64;
            #[allow(clippy::cast_possible_truncation)]
            {
                *value =
                    (tuning.equalize * rank + (1.0 - tuning.equalize) * f64::from(*value)) as f32;
            }
        }
        blur(&mut raw, grid, 1);

        // Then let the sheet fall away into unmapped water — a slope of the
        // same order as the country's own relief, not a wall, so high ground
        // still reaches the shore as headlands and islands.
        for gy in 0..grid {
            for gx in 0..grid {
                let (qx, qy) = warped[gy * grid + gx];
                #[allow(clippy::cast_possible_truncation)]
                {
                    raw[gy * grid + gx] -=
                        edge_drop(warp, f64::from(qx), f64::from(qy), tuning) as f32;
                }
            }
        }
        blur(&mut raw, grid, 1);

        // Sea level is read off the interior too, for the same reason.
        let sea = quantile(&interior_sample(&raw, grid), SEA_QUANTILE);

        // One unit of normalised height is `span` of raw relief; the entropy
        // term contributes 8 bits per unit before the 1.75× stretch (§7.10's
        // `8·span/1.75`).
        let bits_per_unit = 8.0 * span / STRETCH;

        // A coast wants fractal detail; an inland contour does not.
        for gy in 0..grid {
            for gx in 0..grid {
                let index = gy * grid + gx;
                let offset = (f64::from(raw[index]) - f64::from(sea)) / COAST_BAND;
                if offset.abs() > 3.0 {
                    continue;
                }
                let (px, py) = cell_centre(gx, gy, grid);
                let weight = libm::exp(-offset * offset);
                let crinkle = detail.fbm(px * 1.7 + 61.0, py * 1.7 - 43.0, 34.0, 3);
                #[allow(clippy::cast_possible_truncation)]
                {
                    raw[index] += (tuning.coast_crinkle * weight * crinkle) as f32;
                }
            }
        }
        blur(&mut raw, grid, 1);

        let shore = build_shore(&raw, grid, sea);

        Terrain {
            h: raw,
            sea,
            bits_per_unit,
            span,
            shore,
            fold: Fold::new(features.input.file_size),
            warp,
            tuning,
            grid,
        }
    }

    /// Distance to the nearest land, in sheet units — the field §7.10's
    /// offshore water lines are contoured from, "so they echo the coast rather
    /// than the sea floor".
    pub(super) fn shore_distance(&self) -> ScalarField {
        let side = self.shore.side().max(1);
        let mut field = ScalarField::new(side);
        #[allow(clippy::cast_precision_loss)]
        let edge = side as f32;
        for (index, value) in self.shore.distances().iter().enumerate() {
            field.values[index] = if value.is_finite() { value / edge } else { 1.0 };
        }
        field.blur(2);
        field
    }

    /// The address fold, for the test that measures a placement in fold cells
    /// rather than in bytes — a sub-byte cell (any file under 1 MiB at
    /// [`PLACE_ORDER`]) makes a byte count useless as a distance.
    #[cfg(test)]
    pub(super) fn fold(&self) -> Fold {
        self.fold
    }

    /// Cells per side of this field — [`GRID`] on the sheet.
    pub(super) fn grid(&self) -> usize {
        self.grid
    }

    /// Bilinear height at unit coordinates.
    pub(super) fn height(&self, u: f64, v: f64) -> f64 {
        sample_grid(&self.h, self.grid, u, v, false)
    }

    /// Height above sea level; negative at sea.
    pub(super) fn relief(&self, u: f64, v: f64) -> f64 {
        self.height(u, v) - f64::from(self.sea)
    }

    /// Is this point dry land?
    pub(super) fn is_land(&self, u: f64, v: f64) -> bool {
        self.relief(u, v) > 0.0
    }

    /// Central-difference gradient in unit coordinates.
    pub(super) fn gradient(&self, u: f64, v: f64) -> (f64, f64) {
        #[allow(clippy::cast_precision_loss)]
        let step = 1.0 / self.grid as f64;
        let dx = self.height(u + step, v) - self.height(u - step, v);
        let dy = self.height(u, v + step) - self.height(u, v - step);
        (dx / (2.0 * step), dy / (2.0 * step))
    }

    /// The sheet position of a file offset: the fold, then the **inverse of
    /// the same flow the field was sampled through**, so a settlement lands on
    /// the terrain its own bytes made.
    pub(super) fn place(&self, offset: u64) -> (f64, f64) {
        let (ax, ay) = self.fold.lattice_point(offset);
        let (qx, qy) = from_domain(ax, ay);
        self.tuning.warp.inverse(self.warp, qx, qy)
    }

    /// The file offset under a sheet position — the forward map, and the
    /// answer to "what is under this point" for provinces, ground ornament and
    /// the unsurveyed blank.
    pub(super) fn address_at(&self, u: f64, v: f64) -> u64 {
        let (qx, qy) = self.domain_at(u, v);
        self.fold.offset_at(qx.clamp(0.0, 1.0), qy.clamp(0.0, 1.0))
    }

    /// The file offset under an **address-square** coordinate — the second
    /// half of [`Terrain::address_at`], for a caller that already has the
    /// domain coordinate and should not pay for the warp twice.
    pub(super) fn offset_in_domain(&self, qx: f64, qy: f64) -> u64 {
        self.fold.offset_at(qx.clamp(0.0, 1.0), qy.clamp(0.0, 1.0))
    }

    /// Address-square coordinates of a sheet point.
    pub(super) fn domain_at(&self, u: f64, v: f64) -> (f64, f64) {
        let (wx, wy) = self.tuning.warp.forward(self.warp, u, v);
        to_domain(wx, wy)
    }

    /// Is this point inside the address square at all? Outside it there are no
    /// bytes, which is what keeps a settlement off the open ocean.
    ///
    /// The render answers this through [`places::Addresses`](super::places::Addresses),
    /// which walks the grid once; this is the direct form, and the correlation
    /// test uses it to ask the question at an arbitrary point.
    #[cfg(test)]
    pub(super) fn in_domain(&self, u: f64, v: f64) -> bool {
        let (qx, qy) = self.domain_at(u, v);
        (0.0..1.0).contains(&qx) && (0.0..1.0).contains(&qy)
    }

    /// Walk a point to dry land: to the nearest land cell the chamfer
    /// transform remembers, then a few steps up the height gradient so the
    /// mark clears its own coastline.
    ///
    /// §7.10: "climbing the height gradient does nothing in mid-ocean because
    /// mid-ocean is flat — hence `DOMAIN` plus a chamfer distance transform
    /// that remembers the *nearest land cell*, not just the distance."
    pub(super) fn ashore(&self, u: f64, v: f64, steps: u32) -> (f64, f64) {
        if self.relief(u, v) > 0.0 {
            return (u, v);
        }
        let Some((lu, lv)) = self.nearest_land(u, v) else {
            return (u, v);
        };
        let (mut x, mut y) = (lu, lv);
        #[allow(clippy::cast_precision_loss)]
        let step = 1.5 / self.grid as f64;
        for _ in 0..steps.min(8) {
            if self.relief(x, y) > 0.006 {
                break;
            }
            let (gx, gy) = self.gradient(x, y);
            let norm = (gx * gx + gy * gy).sqrt();
            if norm < 1e-9 {
                break;
            }
            x = (x + step * gx / norm).clamp(0.002, 0.998);
            y = (y + step * gy / norm).clamp(0.002, 0.998);
        }
        (x, y)
    }

    /// The nearest land point to a sheet coordinate, or `None` when the sheet
    /// has no land at all.
    pub(super) fn nearest_land(&self, u: f64, v: f64) -> Option<(f64, f64)> {
        let side = self.shore.side();
        if side == 0 {
            return None;
        }
        #[allow(clippy::cast_precision_loss)]
        let edge = side as f64;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let x = (u * edge).floor().clamp(0.0, edge - 1.0) as usize;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let y = (v * edge).floor().clamp(0.0, edge - 1.0) as usize;
        let (lx, ly) = self.shore.source_at(x, y)?;
        #[allow(clippy::cast_precision_loss)]
        Some(((lx as f64 + 0.5) / edge, (ly as f64 + 0.5) / edge))
    }
}

/// The centre of one grid cell, in sheet coordinates.
fn cell_centre(gx: usize, gy: usize, grid: usize) -> (f64, f64) {
    #[allow(clippy::cast_precision_loss)]
    let edge = grid as f64;
    #[allow(clippy::cast_precision_loss)]
    ((gx as f64 + 0.5) / edge, (gy as f64 + 0.5) / edge)
}

/// The land mask at [`SHORE_GRID`], through the chamfer transform.
fn build_shore(height: &[f32], grid: usize, sea: f32) -> Nearest {
    let side = SHORE_GRID.min(grid);
    let step = (grid / side.max(1)).max(1);
    let mut mask = vec![false; side * side];
    for y in 0..side {
        for x in 0..side {
            let sx = (x * step + step / 2).min(grid - 1);
            let sy = (y * step + step / 2).min(grid - 1);
            mask[y * side + x] = height[sy * grid + sx] > sea;
        }
    }
    Nearest::from_mask(&mask, side)
}

/// Sheet coordinate → address-square coordinate (§7.10's `DOMAIN`).
pub(super) fn to_domain(x: f64, y: f64) -> (f64, f64) {
    ((x - 0.5) / DOMAIN + 0.5, (y - 0.5) / DOMAIN + 0.5)
}

/// Address-square coordinate → sheet coordinate.
pub(super) fn from_domain(x: f64, y: f64) -> (f64, f64) {
    (0.5 + (x - 0.5) * DOMAIN, 0.5 + (y - 0.5) * DOMAIN)
}

/// How far below the surveyed land the ocean sits: nothing in the middle of
/// the sheet, [`EDGE_DROP`] beyond a wandering superelliptical shore.
///
/// A superellipse in **address-square** coordinates rather than the distance
/// to the nearest sheet edge, because the latter drowns the sheet in straight
/// lines and the coast then reads as the frame instead of as the data — §7.10:
/// "the picture's strongest line was an artefact of the page".
pub(super) fn edge_drop(noise: Noise, x: f64, y: f64, tuning: Tuning) -> f64 {
    let dx = ((x - 0.5) / 0.5).abs();
    let dy = ((y - 0.5) / 0.5).abs();
    let radius = libm::pow(
        libm::pow(dx, EDGE_EXPONENT) + libm::pow(dy, EDGE_EXPONENT),
        1.0 / EDGE_EXPONENT,
    );
    let wobble =
        0.15 * noise.fbm(x + 21.0, y - 13.0, 2.2, 3) + 0.07 * noise.fbm(x - 4.0, y + 7.0, 5.3, 2);
    let shore = tuning.edge_shore * (1.0 + wobble);
    EDGE_DROP * smoothstep(shore - 0.30, shore + EDGE_BAND, radius)
        + tuning.ocean_floor * smoothstep(OCEAN_BAND.0 + wobble, OCEAN_BAND.1 + wobble, radius)
}

/// Separable 3-tap binomial blur, `passes` times.
pub(super) fn blur(values: &mut [f32], side: usize, passes: u32) {
    if side == 0 || values.len() < side * side {
        return;
    }
    let mut scratch = vec![0.0_f32; values.len()];
    for _ in 0..passes {
        for y in 0..side {
            for x in 0..side {
                let left = values[y * side + x.saturating_sub(1)];
                let right = values[y * side + (x + 1).min(side - 1)];
                scratch[y * side + x] = 0.25 * left + 0.5 * values[y * side + x] + 0.25 * right;
            }
        }
        for y in 0..side {
            let up = y.saturating_sub(1);
            let down = (y + 1).min(side - 1);
            for x in 0..side {
                values[y * side + x] = 0.25 * scratch[up * side + x]
                    + 0.5 * scratch[y * side + x]
                    + 0.25 * scratch[down * side + x];
            }
        }
    }
}

/// Percentile extent over the middle of the sheet, ignoring the outliers a
/// single noisy cell would otherwise impose on the whole scale.
fn interior_extent(values: &[f32], grid: usize, tail: f64) -> (f32, f32) {
    let sample = interior_sample(values, grid);
    if sample.is_empty() {
        return (0.0, 1.0);
    }
    let mut sorted = sample;
    sorted.sort_unstable_by(f32::total_cmp);
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let low = ((sorted.len() - 1) as f64 * tail).round() as usize;
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let high = ((sorted.len() - 1) as f64 * (1.0 - tail)).round() as usize;
    let min = sorted[low.min(sorted.len() - 1)];
    let max = sorted[high.min(sorted.len() - 1)];
    if min >= max {
        (min, min + 1.0)
    } else {
        (min, max)
    }
}

/// Every third cell of the middle 54% of the sheet.
///
/// The margin is [`INTERIOR_MARGIN`] on each side, which keeps the sample
/// inside the address square (the domain is 84% of the sheet, so the ocean
/// beyond it starts at 8% from each edge and the fall begins before that).
fn interior_sample(values: &[f32], grid: usize) -> Vec<f32> {
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let margin = (grid as f64 * INTERIOR_MARGIN) as usize;
    let mut sample = Vec::with_capacity(grid * grid / 6);
    for gy in margin..grid - margin {
        for gx in (margin..grid - margin).step_by(3) {
            sample.push(values[gy * grid + gx]);
        }
    }
    sample
}

/// How much of each edge the interior statistics ignore.
///
/// 0.23, so the sampled square is the middle 54% of the sheet: inside the
/// address square (which starts 8% in) with room for the fall into the ocean,
/// which begins before the domain boundary and would otherwise pull both the
/// normalisation and sea level down with it.
pub(super) const INTERIOR_MARGIN: f64 = 0.23;

/// Quantile of a field, by sorting every 7th sample — deterministic, and cheap
/// enough to run once per render.
fn quantile(values: &[f32], q: f64) -> f32 {
    let mut sample: Vec<f32> = values.iter().copied().step_by(7).collect();
    if sample.is_empty() {
        return 0.5;
    }
    sample.sort_unstable_by(f32::total_cmp);
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let index = ((sample.len() - 1) as f64 * q.clamp(0.0, 1.0)).round() as usize;
    sample[index.min(sample.len() - 1)]
}
