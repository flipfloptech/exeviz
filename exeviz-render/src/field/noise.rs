//! Seeded value noise, its fractal and ridged sums, and the domain warp
//! (design §7.2.6).
//!
//! # Which of the six implementations this is, and why
//!
//! Six prototypes wrote their own value noise, and **they are not the same
//! function**: `value_noise(noise, x, y, salt)`, `fbm(x, y, frequency,
//! octaves)` with its own smoothstep, `ridged(…)`, `fbm2(x, y, salt, octaves)`,
//! `value_noise_grid(noise, n, salt)` — different lattice hashing, different
//! octave weights, different interpolation. Adopting one **moves every
//! consumer's field**, so the choice is a specification and not a refactor.
//!
//! The design names it: **cartography's**, as the most general — fbm plus
//! ridged plus warp, all seeded, all already `libm`-routed — and this module
//! is that implementation, ported with its constants intact. A plate whose
//! composition was tuned against its own noise (cartography's coast crinkle
//! below one contour interval, sediment's patchiness domains, orrery's paper)
//! re-proofs against *this* one and adjusts its own constants if the render
//! needs it; that is written into every Phase-B plate PR's acceptance.
//!
//! Two properties are worth stating because they are what make the noise
//! shareable at all:
//!
//! * **The lattice hash is §6.3's indexed noise**, not a second hash. A
//!   lattice cell `(ix, iy)` is folded into one `u64` index and drawn through
//!   [`LayerNoise`], so the crate has exactly one place where a seed becomes a
//!   number — the same place a per-element jitter comes from — and the fold is
//!   bit-identical to the prototype's own
//!   `splitmix64(seed ^ ix·K₁ ^ rotl₃₂(iy·K₂))`.
//! * **The interpolant is quintic**, `t³(t(6t − 15) + 10)`, which is the
//!   smoothstep family's C² member. §7.2.6 says "smoothstep-interpolated" and
//!   the prototype it names uses the quintic form; the quintic is kept,
//!   because the cubic would visibly crease the second derivative on a
//!   contoured field and because moving it would move cartography's coastline
//!   for no reason anyone measured. [`smoothstep`] — the cubic — is exported
//!   separately, as the soft-edge helper it is.
//!
//! Everything here is a pure function of `(seed, coordinates)`: no ambient
//! state, no tables, no allocation, and `libm` on every transcendental (there
//! are none in this file — value noise is arithmetic, which is exactly why it
//! belongs in the foundation).

use crate::seed::LayerNoise;

/// Multiplier applied to the lattice `x` before folding (the golden-ratio odd
/// constant). Output-defining.
const LATTICE_X: u64 = 0x9E37_79B9_7F4A_7C15;

/// Multiplier applied to the lattice `y` before folding. Output-defining.
const LATTICE_Y: u64 = 0xC2B2_AE3D_27D4_EB4F;

/// Per-octave coordinate shift of [`Noise::fbm`], so octaves do not share a
/// lattice alignment. Output-defining.
const FBM_SHIFT: f64 = 37.19;

/// Amplitude decay per fbm octave. Output-defining.
const FBM_GAIN: f64 = 0.5;

/// Per-octave coordinate shift of [`Noise::ridged`]. Output-defining.
const RIDGED_SHIFT: f64 = 11.7;

/// Amplitude decay per ridged octave — slower than fbm's, which is what keeps
/// a spine legible under its own detail. Output-defining.
const RIDGED_GAIN: f64 = 0.55;

/// Frequency ratio between octaves, both sums. Output-defining.
const LACUNARITY: f64 = 2.0;

/// Smooth lattice value noise (§7.2.6).
///
/// Cheap to copy and cheap to construct: the whole state is one `u64`, so a
/// plate holds one per layer and passes it by value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Noise {
    lattice: LayerNoise,
}

impl Noise {
    /// Noise from a layer seed (§6.1) — the form a plate uses.
    #[must_use]
    pub fn from_seed(seed: &[u8; 32]) -> Self {
        Noise {
            lattice: LayerNoise::from_seed(seed),
        }
    }

    /// Noise from a folded 64-bit seed, for tests and for callers that already
    /// hold one.
    #[must_use]
    pub fn from_u64(seed64: u64) -> Self {
        Noise {
            lattice: LayerNoise::from_u64(seed64),
        }
    }

    /// The lattice value at integer cell `(ix, iy)`, in `[0, 1)`.
    ///
    /// The fold is `ix·K₁ ^ rotl₃₂(iy·K₂)`, drawn through §6.3's indexed
    /// noise. `rotl₃₂` on the `y` term is what stops the diagonal `ix == iy`
    /// from cancelling to a constant.
    #[must_use]
    pub fn lattice(self, ix: i64, iy: i64) -> f64 {
        let a = (ix as u64).wrapping_mul(LATTICE_X);
        let b = (iy as u64).wrapping_mul(LATTICE_Y);
        self.lattice.unit(a ^ b.rotate_left(32))
    }

    /// Value noise in `[0, 1]`, quintic-smoothed so the field is C².
    #[must_use]
    pub fn at(self, x: f64, y: f64) -> f64 {
        let x0 = x.floor();
        let y0 = y.floor();
        let tx = quintic(x - x0);
        let ty = quintic(y - y0);
        // Saturating in Rust, and a coordinate beyond ±2^63 is a caller bug
        // rather than a render condition — but it must not be UB or a panic.
        #[allow(clippy::cast_possible_truncation)]
        let (ix, iy) = (x0 as i64, y0 as i64);
        let v00 = self.lattice(ix, iy);
        let v10 = self.lattice(ix + 1, iy);
        let v01 = self.lattice(ix, iy + 1);
        let v11 = self.lattice(ix + 1, iy + 1);
        let a = v00 + (v10 - v00) * tx;
        let b = v01 + (v11 - v01) * tx;
        a + (b - a) * ty
    }

    /// Signed value noise in `[-1, 1]`.
    #[must_use]
    pub fn signed(self, x: f64, y: f64) -> f64 {
        2.0 * self.at(x, y) - 1.0
    }

    /// Fractal sum of `octaves` signed octaves; result in about `[-1, 1]`.
    ///
    /// Amplitude halves and frequency doubles per octave, and the sum is
    /// divided by the amplitude total so the range does not depend on the
    /// octave count — which is what lets a plate change its detail budget
    /// without re-tuning its amplitude.
    ///
    /// The octave count is a **fixed** loop bound, never a convergence test
    /// (§10 mechanism 4).
    #[must_use]
    pub fn fbm(self, x: f64, y: f64, frequency: f64, octaves: u32) -> f64 {
        let mut sum = 0.0;
        let mut amplitude = 1.0;
        let mut norm = 0.0;
        let mut f = frequency;
        for octave in 0..octaves {
            let shift = f64::from(octave) * FBM_SHIFT;
            sum += amplitude * self.signed(x * f + shift, y * f - shift);
            norm += amplitude;
            amplitude *= FBM_GAIN;
            f *= LACUNARITY;
        }
        if norm > 0.0 {
            sum / norm
        } else {
            0.0
        }
    }

    /// Ridged fractal noise in `[0, 1]` — mountain spines rather than blobs.
    ///
    /// `(1 − |signed|)²` per octave: the absolute value creases the field at
    /// every zero crossing and the square sharpens the crease into a ridge.
    #[must_use]
    pub fn ridged(self, x: f64, y: f64, frequency: f64, octaves: u32) -> f64 {
        let mut sum = 0.0;
        let mut amplitude = 1.0;
        let mut norm = 0.0;
        let mut f = frequency;
        for octave in 0..octaves {
            let shift = f64::from(octave) * RIDGED_SHIFT;
            let ridge = 1.0 - self.signed(x * f + shift, y * f + shift).abs();
            sum += amplitude * ridge * ridge;
            norm += amplitude;
            amplitude *= RIDGED_GAIN;
            f *= LACUNARITY;
        }
        if norm > 0.0 {
            sum / norm
        } else {
            0.0
        }
    }

    /// Displace a point by the noise field — the **domain warp** (§7.2.6).
    ///
    /// Two fbm octave-sets per axis at two frequencies, the second at 0.42 of
    /// the first, with fixed decorrelating offsets so the four sums are
    /// independent draws of one seed rather than four views of one sum. What
    /// it buys, in the plate that motivated it: the axis-aligned structure of
    /// a Hilbert fold dissolves, and a lattice stops reading as a lattice.
    ///
    /// `amplitude` is in the caller's own coordinate units.
    #[must_use]
    pub fn warp(self, x: f64, y: f64, amplitude: f64) -> (f64, f64) {
        let dx = amplitude * self.fbm(x, y, 2.3, 3)
            + 0.42 * amplitude * self.fbm(x + 9.1, y + 3.7, 6.1, 2);
        let dy = amplitude * self.fbm(x + 5.5, y - 2.2, 2.3, 3)
            + 0.42 * amplitude * self.fbm(x - 3.3, y + 8.8, 6.1, 2);
        (x + dx, y + dy)
    }

    /// The one-step reflected inverse of [`Noise::warp`].
    ///
    /// `2p − warp(p)`: a first-order inverse, exact only where the warp is
    /// locally affine, and good to well under a pixel at the amplitudes a
    /// plate uses (≲ 0.08 of the sheet). It is what a plate needs to place a
    /// mark *on the terrain its own data made* after the terrain was sampled
    /// through the warp.
    ///
    /// **The domain clamp is the caller's.** The prototype clamped to the unit
    /// square because its sheet is the unit square; a shared function has no
    /// domain to clamp to, and a caller that needs one applies it where the
    /// meaning of the coordinates is known.
    #[must_use]
    pub fn unwarp(self, x: f64, y: f64, amplitude: f64) -> (f64, f64) {
        let (fx, fy) = self.warp(x, y, amplitude);
        (2.0 * x - fx, 2.0 * y - fy)
    }
}

/// A domain warp with a **declared octave ladder** — the general form of
/// [`Noise::warp`], and the one a plate uses when §7 names an octave count.
///
/// [`Noise::warp`] is one fixed spectrum: `a·fbm(2.3, 3) + 0.42a·fbm(6.1, 2)`,
/// which is five octave draws per axis at frequencies 2.3, 4.6, 6.1, 9.2 and
/// 12.2, with `fbm`'s own normalisation folded in. That is a fine warp and it
/// stays, because cartography's §7.10 domain warp is specified as one number
/// ("±7.5%") and has no octave count to honour. It is the wrong shape for a
/// plate whose §7 subsection specifies the ladder, for three reasons that only
/// became visible under review:
///
/// * **the octave count is not a parameter**, so a design that says "four
///   octaves" cannot be implemented;
/// * **`fbm`'s normalisation makes the amplitude mean something else** — the
///   longest wavelength carries `a / 1.75`, not `a`, so "±6% at the longest
///   wavelength" is not `a = 0.06`;
/// * **the finest wavelength is fixed** at `frequency × 2` of the second
///   bundle, and the finest wavelength is what decides whether a straight edge
///   in the source is left straight.
///
/// The last one is the substantive one. A displacement field is *locally
/// affine* well below its own finest wavelength, and an affine map takes a
/// straight line to a straight line: a warp whose finest octave is 168 px at
/// 2048² translates and gently bows a 100 px edge, and does not crinkle it.
/// So a plate that needs a fold's lattice boundaries to read as coastlines has
/// to reach octaves at the scale a viewer reads the boundary, and that is a
/// choice about the *spectrum*, not about the amplitude.
///
/// # The ladder
///
/// ```text
/// dx = Σ_k  A_k · signed(f_k·x + k·S,      f_k·y − k·S)
/// dy = Σ_k  A_k · signed(f_k·x + k·S + Y0, f_k·y − k·S + Y1)
/// A_k = amplitude · persistence^k          f_k = frequency · lacunarity^k
/// ```
///
/// **Unnormalised, deliberately**: `amplitude` is the displacement amplitude of
/// the *longest wavelength*, which is how §7 states it, so a plate's constant
/// and the design's sentence are the same number. The total is up to
/// `amplitude · Σ persistence^k`, which [`Warp::total_amplitude`] reports.
///
/// **`persistence = 1 / lacunarity` gives every octave the same displacement
/// *gradient*** — and the gradient, not the amplitude, is what tilts an edge.
/// That is the standard fbm relationship (½ and 2) generalised, and it is what
/// lets a plate add fine octaves that bend boundaries without moving anything
/// at the scale of the composition.
///
/// Everything here is arithmetic over [`Noise::signed`]; no transcendental, no
/// allocation, and a fixed octave count rather than a convergence (§10
/// mechanism 4).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Warp {
    /// Displacement amplitude of the longest wavelength, in the caller's own
    /// coordinate units.
    pub amplitude: f64,
    /// Frequency of the longest wavelength, in periods per unit of the
    /// caller's coordinates.
    pub frequency: f64,
    /// Frequency ratio between successive octaves.
    pub lacunarity: f64,
    /// Amplitude ratio between successive octaves.
    pub persistence: f64,
    /// How many octaves. A fixed count, never a convergence.
    pub octaves: u32,
}

/// Per-octave coordinate shift, so two octaves never share a lattice
/// alignment. The same constant [`Noise::fbm`] uses, for the same reason.
const WARP_SHIFT: f64 = 37.19;

/// Fixed offsets that decorrelate the `y` displacement from the `x` one.
const WARP_DECORRELATE: (f64, f64) = (5.5, -2.2);

impl Warp {
    /// The displaced point `(x + dx, y + dy)`.
    #[must_use]
    pub fn displace(self, noise: Noise, x: f64, y: f64) -> (f64, f64) {
        let (mut dx, mut dy) = (0.0, 0.0);
        let mut amplitude = self.amplitude;
        let mut frequency = self.frequency;
        for octave in 0..self.octaves {
            let shift = f64::from(octave) * WARP_SHIFT;
            let (sx, sy) = (x * frequency + shift, y * frequency - shift);
            dx += amplitude * noise.signed(sx, sy);
            dy += amplitude * noise.signed(sx + WARP_DECORRELATE.0, sy + WARP_DECORRELATE.1);
            amplitude *= self.persistence;
            frequency *= self.lacunarity;
        }
        (x + dx, y + dy)
    }

    /// The `octaves` amplitudes, longest wavelength first.
    #[must_use]
    pub fn amplitudes(self) -> Vec<f64> {
        let mut out = Vec::with_capacity(self.octaves as usize);
        let mut amplitude = self.amplitude;
        for _ in 0..self.octaves {
            out.push(amplitude);
            amplitude *= self.persistence;
        }
        out
    }

    /// The `octaves` frequencies, longest wavelength first.
    #[must_use]
    pub fn frequencies(self) -> Vec<f64> {
        let mut out = Vec::with_capacity(self.octaves as usize);
        let mut frequency = self.frequency;
        for _ in 0..self.octaves {
            out.push(frequency);
            frequency *= self.lacunarity;
        }
        out
    }

    /// Largest displacement the ladder can produce on one axis, if every
    /// octave saturated and agreed — `amplitude · Σ persistence^k`.
    #[must_use]
    pub fn total_amplitude(self) -> f64 {
        self.amplitudes().iter().sum()
    }

    /// The finest wavelength in the ladder, in the caller's coordinate units.
    ///
    /// The number that decides whether a straight edge stays straight: the
    /// field is locally affine well below half of it.
    #[must_use]
    pub fn finest_wavelength(self) -> f64 {
        self.frequencies().last().map_or(f64::INFINITY, |f| {
            if *f > 0.0 {
                1.0 / f
            } else {
                f64::INFINITY
            }
        })
    }
}

/// Reflect a coordinate into `[0, 1]` — the [`Noise::warp`] companion §7.8
/// asks for by name.
///
/// [`Noise::warp`] leaves the domain to its caller on purpose ("a shared
/// function has no domain to clamp to"), and for a caller whose domain is the
/// unit square there are three ways to answer. §7.8 measured all three and
/// only one of them is a picture:
///
/// > Attenuating the warp near the square's edge to stop points piling on the
/// > limb brings the straight seams back in the outermost 11%, which is the
/// > most conspicuous band on the plate; folding with a 2% window leaves a
/// > soft textured edge that reads as the rim of a Milky Way.
///
/// So: not **clamped**, which piles every displaced point onto one line and
/// makes a hard rim of exactly the kind §7.2.1 corollary 2 calls a defect; not
/// **attenuated**, which un-warps the band a viewer's eye reaches first and
/// restores the lattice seams the warp exists to dissolve; **folded** — the
/// displaced coordinate is reflected back across the boundary, so the material
/// that would have left the square lands on top of the material already there
/// and the edge gains density instead of losing structure.
///
/// The fold is a triangle wave of period 2, so it is total on every finite
/// coordinate however far outside the domain it started, and it is
/// measure-preserving: no interval is compressed, so a uniform density stays
/// uniform except where two preimages overlap, which is the rim.
///
/// **This function has no window parameter, and that is a choice a caller
/// inherits rather than a fact about §7.8.** The design's phrase — "folding
/// with a 2% window" — reads two ways, and both are live:
///
/// * as an **outcome**: the width of the band that ends up receiving folded
///   material, set by the caller's warp amplitude and spectrum. On that
///   reading the sentence sits in the same grammatical slot as "the outermost
///   11%" two clauses earlier, which is plainly a measured band.
/// * as a **parameter of the fold operator**: a 2%-wide transition over which
///   the reflection is blended rather than creased. That is a real technique
///   and would also produce "a soft textured edge".
///
/// This function implements the first reading — a hard reflection — and the
/// orrery, the only caller today, records *why it read the sentence that way*
/// and re-measures the resulting band (§7.8's stage 3 in
/// `plates::orrery`). The interpretation belongs to the plate; what lives here
/// is the operator. A caller that wants the second reading needs a different
/// function, and this one does not pretend to be it.
///
/// A non-finite coordinate comes back as `0.5` rather than propagating a NaN
/// into a lattice index.
#[must_use]
pub fn fold_unit(t: f64) -> f64 {
    if t > 0.0 && t < 1.0 {
        // The identity, **to the bit**. The reflection below is the identity
        // here mathematically and not in IEEE — `(0.01 · ½ mod 1) · 2 − 1` then
        // `1 − |·|` returns 0.010000000000000009 — and the coordinate this
        // folds is a lattice index's, so a caller is entitled to `fold` being
        // a no-op on the 94% of points the warp never pushed out.
        return t;
    }
    if !t.is_finite() {
        return 0.5;
    }
    // `t` and `−t` fold to the same place, and so do `t` and `2k ± t`.
    let phase = (t * 0.5).rem_euclid(1.0) * 2.0 - 1.0;
    (1.0 - phase.abs()).clamp(0.0, 1.0)
}

/// The quintic interpolant `t³(t(6t − 15) + 10)`, clamped to `[0, 1]`.
///
/// C² at both ends, which is why the value noise uses it: a C¹ interpolant
/// leaves a visible crease along every lattice line once the field is
/// contoured or shaded.
#[must_use]
pub fn quintic(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// Hermite step `3t² − 2t³` between two edges — the shape every soft edge
/// uses.
///
/// Degenerate edges are answered rather than diagnosed: `edge1 <= edge0` is a
/// hard step at `edge0`, which is the limit of the function as the interval
/// closes.
#[must_use]
pub fn smoothstep(edge0: f64, edge1: f64, x: f64) -> f64 {
    if edge0.is_nan() || edge1.is_nan() || edge1 <= edge0 {
        return if x < edge0 { 0.0 } else { 1.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use exeviz_core::features::splitmix64;

    /// The seed every committed vector in this module is drawn against.
    const SEED: u64 = 0x0123_4567_89AB_CDEF;

    /// **The extraction is a re-tuning event**, so the fold has to be the
    /// prototype's own arithmetic and not merely something like it.
    #[test]
    fn the_lattice_hash_is_the_prototypes_own_fold() {
        let noise = Noise::from_u64(SEED);
        for (ix, iy) in [(0, 0), (1, 0), (0, 1), (-3, 7), (i64::MIN, i64::MAX)] {
            let a = (ix as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            let b = (iy as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
            let raw = splitmix64(SEED ^ a ^ b.rotate_left(32));
            let expected = ((raw >> 11) as f64) / 9_007_199_254_740_992.0;
            assert_eq!(
                noise.lattice(ix, iy).to_bits(),
                expected.to_bits(),
                "lattice({ix}, {iy})"
            );
        }
    }

    /// Committed vectors. These are the numbers the six prototypes' consumers
    /// are being moved onto, so they are asserted **bit-exactly**: every
    /// operation above is IEEE arithmetic on exactly representable constants,
    /// which is bit-reproducible on all three pinned triples (§10.9, §10.11).
    #[test]
    fn value_noise_matches_its_committed_vector() {
        let noise = Noise::from_u64(SEED);
        let vector: [(f64, f64, f64); 5] = [
            (0.0, 0.0, 0.083_896_161_905_214_43),
            (0.5, 0.5, 0.314_949_435_056_848_4),
            (1.25, -3.75, 0.083_965_993_729_825_16),
            (12.5, 7.25, 0.329_583_588_945_078_05),
            (-0.125, 0.875, 0.606_207_883_731_047_4),
        ];
        for (x, y, want) in vector {
            assert_eq!(noise.at(x, y).to_bits(), want.to_bits(), "at({x}, {y})");
        }
    }

    #[test]
    fn fbm_and_ridged_match_their_committed_vectors() {
        let noise = Noise::from_u64(SEED);
        let fbm: [(f64, f64, f64, u32, f64); 3] = [
            (0.0, 0.0, 1.0, 1, -0.832_207_676_189_571_1),
            (0.25, 0.75, 2.3, 3, -0.346_434_076_219_172_05),
            (3.5, -1.5, 5.0, 4, 0.238_365_163_912_516_94),
        ];
        for (x, y, frequency, octaves, want) in fbm {
            assert_eq!(
                noise.fbm(x, y, frequency, octaves).to_bits(),
                want.to_bits(),
                "fbm({x}, {y}, {frequency}, {octaves})"
            );
        }
        let ridged: [(f64, f64, f64, u32, f64); 3] = [
            (0.0, 0.0, 1.0, 1, 0.028_154_263_929_703_81),
            (0.25, 0.75, 2.4, 3, 0.308_651_638_311_626_84),
            (3.5, -1.5, 5.0, 4, 0.444_366_706_164_306_57),
        ];
        for (x, y, frequency, octaves, want) in ridged {
            assert_eq!(
                noise.ridged(x, y, frequency, octaves).to_bits(),
                want.to_bits(),
                "ridged({x}, {y}, {frequency}, {octaves})"
            );
        }
    }

    #[test]
    fn the_warp_matches_its_committed_vector_and_inverts_to_first_order() {
        let noise = Noise::from_u64(SEED);
        let (wx, wy) = noise.warp(0.375, 0.625, 0.075);
        assert_eq!(wx.to_bits(), 0.362_552_277_439_796_7_f64.to_bits());
        assert_eq!(wy.to_bits(), 0.647_764_201_700_818_5_f64.to_bits());

        // The reflected inverse is first-order: at the amplitude plates use,
        // the residual is a fraction of the displacement itself, which is the
        // property a plate relies on when it places a mark. Measured worst
        // over these three points: 0.41 of the displacement, i.e. the
        // reflection more than halves the error a plate would make by not
        // inverting at all. It is not exact and is not meant to be — the warp
        // has high-frequency octaves in it, and an exact inverse would be an
        // iteration, which §10 mechanism 4 forbids.
        for (x, y) in [(0.2, 0.3), (0.5, 0.5), (0.81, 0.17)] {
            let (ux, uy) = noise.unwarp(x, y, 0.075);
            let (rx, ry) = noise.warp(ux, uy, 0.075);
            let displacement = {
                let (fx, fy) = noise.warp(x, y, 0.075);
                ((fx - x) * (fx - x) + (fy - y) * (fy - y)).sqrt()
            };
            let residual = ((rx - x) * (rx - x) + (ry - y) * (ry - y)).sqrt();
            assert!(
                residual < 0.5 * displacement.max(1e-9),
                "unwarp residual {residual} against displacement {displacement}"
            );
        }
    }

    #[test]
    fn the_interpolants_are_the_documented_polynomials() {
        // Both are pinned by value at the ends and the middle, and by the
        // property that makes the quintic worth its extra multiply: its first
        // *and* second derivatives vanish at both ends.
        assert_eq!(quintic(0.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(quintic(1.0).to_bits(), 1.0_f64.to_bits());
        assert_eq!(quintic(0.5).to_bits(), 0.5_f64.to_bits());
        assert_eq!(quintic(-4.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(quintic(4.0).to_bits(), 1.0_f64.to_bits());
        // C² at the ends: the second difference at 0 vanishes *with* the step
        // (it is ≈ 60h), where the cubic's does not (it is ≈ 6 for any h).
        // That is the whole reason the value noise pays for two extra
        // multiplies.
        let second = |f: &dyn Fn(f64) -> f64, h: f64| (f(2.0 * h) - 2.0 * f(h) + f(0.0)) / (h * h);
        let cubic = |t: f64| smoothstep(0.0, 1.0, t);
        let coarse = second(&quintic, 1e-4).abs();
        let fine = second(&quintic, 1e-5).abs();
        assert!(coarse < 1e-2 && fine < 1e-3, "{coarse} then {fine}");
        assert!(
            fine < 0.2 * coarse,
            "the quintic's curvature does not vanish"
        );
        assert!(
            second(&cubic, 1e-5).abs() > 5.0,
            "the cubic is only C¹, which is the contrast this test draws"
        );

        assert_eq!(smoothstep(0.0, 1.0, 0.5).to_bits(), 0.5_f64.to_bits());
        assert_eq!(smoothstep(0.0, 1.0, -1.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(smoothstep(0.0, 1.0, 2.0).to_bits(), 1.0_f64.to_bits());
        assert_eq!(smoothstep(2.0, 4.0, 3.0).to_bits(), 0.5_f64.to_bits());
        // A closed or inverted interval is a hard step, not a NaN.
        assert_eq!(smoothstep(1.0, 1.0, 0.5).to_bits(), 0.0_f64.to_bits());
        assert_eq!(smoothstep(1.0, 1.0, 1.5).to_bits(), 1.0_f64.to_bits());
        // An inverted interval degenerates to a step at `edge0`, so 3 < 4
        // reads as "before the step". That is the prototype's own answer and
        // it is the one a caller with a collapsed range should get: no NaN,
        // no silent reordering of the caller's arguments.
        assert_eq!(smoothstep(4.0, 2.0, 3.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(smoothstep(4.0, 2.0, 5.0).to_bits(), 1.0_f64.to_bits());
        assert!(smoothstep(f64::NAN, 1.0, 0.5).is_finite());
    }

    #[test]
    fn the_field_is_bounded_and_continuous() {
        let noise = Noise::from_u64(SEED);
        let mut previous = noise.at(0.0, 0.0);
        for step in 0..2_000 {
            let x = f64::from(step) / 97.0;
            let value = noise.at(x, x * 0.61);
            assert!((0.0..=1.0).contains(&value), "at({x}) = {value}");
            // Lipschitz along the walk: the lattice is unit-spaced and the
            // quintic's derivative peaks at 1.875, so a step of 1/97 of a cell
            // cannot move the field far. A discontinuity — the classic symptom
            // of a broken floor/cast pair — fails here.
            assert!(
                (value - previous).abs() < 0.15,
                "discontinuity at x = {x}: {previous} -> {value}"
            );
            previous = value;
            let f = noise.fbm(x, -x, 3.0, 4);
            assert!((-1.0..=1.0).contains(&f), "fbm({x}) = {f}");
            let r = noise.ridged(x, x, 3.0, 4);
            assert!((0.0..=1.0).contains(&r), "ridged({x}) = {r}");
        }
        // Zero octaves is a legal (if pointless) request, not a division by
        // zero: hostile `Features` can reach an octave count.
        assert_eq!(noise.fbm(1.0, 1.0, 1.0, 0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(noise.ridged(1.0, 1.0, 1.0, 0).to_bits(), 0.0_f64.to_bits());
    }

    /// The fold is a reflection, not a clamp: it is total, it is idempotent on
    /// the domain, and it moves no measure onto the boundary.
    ///
    /// Mutation: replacing the body with `t.clamp(0.0, 1.0)` — the answer
    /// §7.8 rejected — fails with
    /// `assertion failed: (fold_unit(1.1) - 0.9).abs() < 1e-12`, and would have
    /// failed the pile-up count below too: every out-of-range draw lands on 0.0
    /// or 1.0 instead of folding back inside.
    #[test]
    fn the_fold_reflects_rather_than_clamping() {
        // Identity on the domain, to the bit.
        for step in 0..=100 {
            let t = f64::from(step) / 100.0;
            assert_eq!(fold_unit(t).to_bits(), t.to_bits(), "fold_unit({t})");
        }
        // Reflection about each boundary, worked by hand.
        assert!((fold_unit(1.1) - 0.9).abs() < 1e-12);
        assert!((fold_unit(-0.1) - 0.1).abs() < 1e-12);
        assert!((fold_unit(1.97) - 0.03).abs() < 1e-12);
        assert!((fold_unit(-1.25) - 0.75).abs() < 1e-12);
        // Period 2, so a coordinate arbitrarily far out still lands inside.
        for t in [-97.3, 512.5, 1e9 + 0.25, -1e9 - 0.25] {
            let folded = fold_unit(t);
            assert!((0.0..=1.0).contains(&folded), "fold_unit({t}) = {folded}");
        }
        assert!(fold_unit(f64::NAN).is_finite());
        assert!(fold_unit(f64::INFINITY).is_finite());

        // The property a clamp does not have: displaced points spread back
        // into the domain instead of accumulating on its edge.
        let mut on_the_boundary = 0;
        for step in 0..1_000 {
            // Every sample is outside [0, 1] by up to 6% — the warp amplitude
            // §7.8 quotes.
            let t = if step % 2 == 0 {
                1.0 + 0.06 * f64::from(step) / 1_000.0
            } else {
                -0.06 * f64::from(step) / 1_000.0
            };
            let folded = fold_unit(t);
            if folded <= 0.0 || folded >= 1.0 {
                on_the_boundary += 1;
            }
        }
        assert!(
            on_the_boundary <= 2,
            "{on_the_boundary} of 1000 samples landed on the boundary"
        );
    }

    #[test]
    fn two_seeds_are_two_fields() {
        let a = Noise::from_u64(SEED);
        let b = Noise::from_u64(SEED ^ 1);
        let differing = (0..64)
            .filter(|i| {
                let t = f64::from(*i) / 8.0;
                a.at(t, t * 0.5).to_bits() != b.at(t, t * 0.5).to_bits()
            })
            .count();
        assert_eq!(differing, 64, "a one-bit seed change must move every cell");
        // …and a layer seed produces the same field as its folded `u64`, so a
        // plate and a test are talking about the same noise (§6.3).
        let seed = [0x5A_u8; 32];
        assert_eq!(
            Noise::from_seed(&seed).at(0.3, 0.7).to_bits(),
            Noise::from_u64(crate::seed::layer_seed64(&seed))
                .at(0.3, 0.7)
                .to_bits()
        );
    }
}
