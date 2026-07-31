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

    /// Signed value noise **and its analytic gradient**, from one lattice
    /// fetch: `(value, ∂/∂x, ∂/∂y)`.
    ///
    /// The quintic interpolant is a polynomial, so its derivative is one too —
    /// `q'(t) = 30t²(t−1)²`, peaking at 1.875 and doubled to
    /// [`SIGNED_GRADIENT_PEAK`] by the signed form. Differentiating in closed
    /// form rather than by finite differences is worth a function of its own
    /// for one reason: it reuses the **same four lattice values** the value
    /// itself needs, where a central-difference gradient would fetch sixteen.
    /// A caller that needs the gradient at every point of a hot loop — a
    /// stream-function flow is the case this arrived for — pays 4 hashes
    /// instead of 16.
    ///
    /// Exact, not approximate: this is the derivative of the interpolated
    /// field, not of a discretisation of it, so a field built from it is
    /// divergence-free to the bit rather than to `O(h²)`.
    #[must_use]
    pub fn signed_with_gradient(self, x: f64, y: f64) -> (f64, f64, f64) {
        let x0 = x.floor();
        let y0 = y.floor();
        let fx = x - x0;
        let fy = y - y0;
        let tx = quintic(fx);
        let ty = quintic(fy);
        let dtx = quintic_slope(fx);
        let dty = quintic_slope(fy);
        #[allow(clippy::cast_possible_truncation)]
        let (ix, iy) = (x0 as i64, y0 as i64);
        let v00 = self.lattice(ix, iy);
        let v10 = self.lattice(ix + 1, iy);
        let v01 = self.lattice(ix, iy + 1);
        let v11 = self.lattice(ix + 1, iy + 1);
        let a = v00 + (v10 - v00) * tx;
        let b = v01 + (v11 - v01) * tx;
        let da = (v10 - v00) * dtx;
        let db = (v11 - v01) * dtx;
        let value = a + (b - a) * ty;
        let dx = da + (db - da) * ty;
        let dy = (b - a) * dty;
        (2.0 * value - 1.0, 2.0 * dx, 2.0 * dy)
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

/// An **area-preserving** domain warp: advection along a divergence-free flow.
///
/// # The problem this exists for
///
/// [`Warp`] adds a displacement in one shot, and a displacement warp with
/// enough amplitude to bend a short edge also **folds**: its Jacobian
/// determinant goes negative where the field compresses hard enough, the map
/// stops being injective, and two source points land on the same place. Two
/// consequences, and both were measured on a shipping plate before this type
/// existed:
///
/// * **A caustic network.** The boundary of the folded set is a curve along
///   which `det J → 0` and the pushforward density diverges. A featureless
///   uniform source pushed through such a map acquires a filament network on
///   its own, and on the orrery's *displacement* ladder that network carried a
///   large share of the plate's finest structural band — so the band was
///   showing the warp seed rather than the bytes at that location, which
///   §7.2.1 corollary 1 forbids. Two independent measurements of the share at
///   33 px on `bat`, quoted with their methods because they disagree and the
///   disagreement is informative: **58.8%** from the review's variance
///   decomposition, and **34%** from `1 − var(compensated)/var(shipped)` on
///   the log density, which attributes to the Jacobian only what dividing the
///   mark density by `|det J|` removes. The second is the conservative one.
///   Both are floors, for the reason the review gave — the ink saturates, and
///   `sd` of the band-passed log pushforward density is 0.1414 against the
///   render's own 0.1042, so the render cannot show all of it.
/// * **"Position from address" stops holding**, which is a §7.8 premise rather
///   than a preference: if the map is not injective, a mark's place no longer
///   identifies its offset.
///
/// # The construction
///
/// A planar flow whose velocity is the *skew gradient* of a scalar stream
/// function is divergence-free identically, not approximately:
///
/// ```text
/// v = ∇⊥ψ = (∂ψ/∂y, −∂ψ/∂x)      ⇒   ∇·v = ψ_yx − ψ_xy ≡ 0
/// ```
///
/// and the flow of a divergence-free field preserves area exactly (Liouville).
/// So the warp is not `p + v(p)` — that is area-preserving only to first order,
/// and at the amplitudes a plate needs it folds nearly as much as a plain
/// displacement does. It is the **time-1 flow map**, integrated in [`Curl::steps`]
/// midpoint (RK2) steps:
///
/// ```text
/// h = 1/steps;   repeat steps times:
///     m = p + (h/2)·v(p)
///     p = p + h·v(m)
/// ```
///
/// The integrator is what bounds the residual: RK2 preserves area to `O(h³)`
/// per step, so `det J` approaches 1 as the step count rises and the folded
/// area goes to zero *by construction* rather than by tuning the amplitude
/// down. [`Curl::steps`] is a fixed count, never a convergence test (§10
/// mechanism 4).
///
/// # Why it still crinkles
///
/// An edge is bent by the *shear* of the map, and an incompressible flow has
/// shear in abundance — it is only the *divergence* it lacks. Separating the
/// two is the whole point: [`Warp`] cannot bend an edge without concentrating
/// density somewhere, and this can.
///
/// # Amplitude
///
/// [`Curl::displacement`] is the **velocity** amplitude of the longest
/// wavelength, and the flow runs for unit time, so it is also the displacement
/// that octave contributes — which is how a §7 subsection states such a
/// constant. The stream function's own amplitude is derived from it through
/// [`SIGNED_GRADIENT_PEAK`], and the frequency cancels: octave `k` contributes
/// a velocity of at most `displacement · persistence^k` whatever its
/// wavelength.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Curl {
    /// Velocity amplitude of the longest wavelength, in the caller's own
    /// coordinate units per unit time — and so, over the unit-time flow, that
    /// octave's displacement.
    pub displacement: f64,
    /// Frequency of the longest wavelength, in periods per unit of the
    /// caller's coordinates.
    pub frequency: f64,
    /// Frequency ratio between successive octaves.
    pub lacunarity: f64,
    /// Velocity-amplitude ratio between successive octaves.
    pub persistence: f64,
    /// How many octaves the stream function has.
    pub octaves: u32,
    /// Midpoint (RK2) steps over the unit-time flow. A fixed count.
    pub steps: u32,
}

impl Curl {
    /// The flow velocity at a point: `∇⊥ψ` for the octave ladder's stream
    /// function.
    ///
    /// One `signed_with_gradient` per octave — four lattice hashes — because
    /// the skew gradient is what is wanted and the value itself is not.
    #[must_use]
    pub fn velocity(self, noise: Noise, x: f64, y: f64) -> (f64, f64) {
        let (mut vx, mut vy) = (0.0, 0.0);
        let mut amplitude = self.displacement;
        let mut frequency = self.frequency;
        for octave in 0..self.octaves {
            let shift = f64::from(octave) * WARP_SHIFT;
            let (_, gx, gy) =
                noise.signed_with_gradient(x * frequency + shift, y * frequency - shift);
            // ψ's octave amplitude is `amplitude / (PEAK · frequency)`, chosen
            // so this octave's velocity peaks at `amplitude`; the `frequency`
            // from the chain rule cancels it exactly.
            let scale = amplitude / SIGNED_GRADIENT_PEAK;
            vx += scale * gy;
            vy -= scale * gx;
            amplitude *= self.persistence;
            frequency *= self.lacunarity;
        }
        (vx, vy)
    }

    /// The time-1 flow map: advect `(x, y)` along [`Curl::velocity`].
    #[must_use]
    pub fn advect(self, noise: Noise, x: f64, y: f64) -> (f64, f64) {
        if self.steps == 0 {
            return (x, y);
        }
        let h = 1.0 / f64::from(self.steps);
        let (mut px, mut py) = (x, y);
        for _ in 0..self.steps {
            let (vx, vy) = self.velocity(noise, px, py);
            let (mx, my) = (px + 0.5 * h * vx, py + 0.5 * h * vy);
            let (mvx, mvy) = self.velocity(noise, mx, my);
            px += h * mvx;
            py += h * mvy;
        }
        (px, py)
    }

    /// The same ladder run **backwards in time** — the inverse map.
    ///
    /// [`Curl::velocity`] is linear in [`Curl::displacement`], so negating it
    /// negates the velocity field exactly, and advecting along `−v` for unit
    /// time is the inverse of advecting along `v` for unit time. That is the
    /// property a plate needs when it has to place a mark *on the terrain its
    /// own data made*: the field was sampled through the forward map, so the
    /// mark has to be placed through the backward one, and the two have to be
    /// the same map or the mark and the ground it stands on come from
    /// different addresses.
    ///
    /// **This is not exact arithmetic, and the residual is the integrator's,
    /// not the field's.** Explicit RK2 is not time-symmetric, so
    /// `advect(reversed(advect(p)))` returns to `p` with an `O(h³)` error per
    /// step rather than to the bit. Measured by
    /// `a_reversed_flow_is_the_inverse_of_the_forward_one` below — a
    /// foundation ladder at [`Curl::steps`] = 8, three octaves, persistence
    /// 0.5, over a **64² grid** of the unit square: **peak round-trip error
    /// 2.594e-5 of the square**, which is 0.053 px at 2048². The same grid
    /// through [`Noise::unwarp`], the reflected one-shot inverse of a
    /// displacement warp at the same amplitude, measures **3.150e-2** — 64.5
    /// px at 2048², a difference of **1,214×**.
    ///
    /// **What that comparison is and is not.** It compares this construction
    /// against the *cheap* inverse of a displacement warp, which is the
    /// construction it replaces. It is not a claim that a displacement warp
    /// cannot be inverted accurately: six Newton steps invert one to 1e-13,
    /// and `plates::cartography`'s `field::WARP` records the correction and
    /// the argument that survives it — a reversed flow is the same ladder run
    /// backwards, so it costs what the forward map costs, needs no Jacobian,
    /// and is an inverse by construction rather than by convergence.
    ///
    /// Every figure above is this test's own output, and it was re-read after
    /// the last commit that moved a field. A ladder's numbers do not survive
    /// a change to the ladder: quote them from the run, not from memory.
    #[must_use]
    pub fn reversed(self) -> Curl {
        Curl {
            displacement: -self.displacement,
            ..self
        }
    }

    /// The `octaves` velocity amplitudes, longest wavelength first.
    #[must_use]
    pub fn amplitudes(self) -> Vec<f64> {
        let mut out = Vec::with_capacity(self.octaves as usize);
        let mut amplitude = self.displacement;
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

    /// The finest wavelength in the ladder, in the caller's coordinate units.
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

    /// `det J` of the flow map at a point, by central differences at `h`.
    ///
    /// The measurement a caller needs to know whether the map folded: `det J`
    /// is 1 for an exactly area-preserving map, and **negative where the map
    /// has turned itself inside out**. Exposed rather than left to a test
    /// because a plate that draws marks through a map owes its reader the
    /// guarantee that the map is injective, and this is how that is checked.
    #[must_use]
    pub fn jacobian_determinant(self, noise: Noise, x: f64, y: f64, h: f64) -> f64 {
        let (xr, yr) = self.advect(noise, x + h, y);
        let (xl, yl) = self.advect(noise, x - h, y);
        let (xu, yu) = self.advect(noise, x, y + h);
        let (xd, yd) = self.advect(noise, x, y - h);
        let two = 2.0 * h;
        let (dxdu, dydu) = ((xr - xl) / two, (yr - yl) / two);
        let (dxdv, dydv) = ((xu - xd) / two, (yu - yd) / two);
        dxdu * dydv - dxdv * dydu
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
/// and re-measures the resulting band on every test run (§7.8's stage 3 in
/// `plates::orrery`; the shipped map realises 0.0337 of the square against
/// §7.8's 2%, where the plate's first stage 3 realised 0.0884 and concluded
/// the figure was unreachable). The interpretation belongs to the plate; what lives here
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

/// Derivative of [`quintic`]: `30t²(t − 1)²`, zero outside `[0, 1]`.
///
/// Peaks at `t = ½` with the value 1.875, which is where
/// [`SIGNED_GRADIENT_PEAK`] comes from.
#[must_use]
pub fn quintic_slope(t: f64) -> f64 {
    if !(0.0..=1.0).contains(&t) {
        return 0.0;
    }
    let u = t - 1.0;
    30.0 * t * t * u * u
}

/// Largest `|∂/∂t|` a unit-frequency [`Noise::signed`] field can have:
/// `2 × 1.875`.
///
/// The signed field is `2v − 1` over a quintic interpolation of lattice values
/// in `[0, 1)`, so the steepest it can be is twice the interpolant's own peak
/// slope. Used to calibrate a velocity amplitude against a displacement
/// amplitude, so that a plate's constant means what its §7 subsection says.
pub const SIGNED_GRADIENT_PEAK: f64 = 3.75;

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

    /// [`Noise::signed_with_gradient`] returns the **exact** derivative of the
    /// field [`Noise::signed`] returns, not an approximation of it.
    ///
    /// Checked two ways, because the two failures are different: the value it
    /// returns must be `signed`'s own to the bit (a second interpolation would
    /// be a second field), and the gradient must agree with a central
    /// difference of that field to the precision the difference itself has.
    ///
    /// Mutation: dropping the `2.0 *` from the returned gradient — the easy
    /// slip, since the value carries `2v − 1` and the constant is invisible in
    /// the chain rule — fails with `gradient at (0.31, 0.72): analytic
    /// (-0.1971, 0.5994) against numeric (-0.3942, 1.1988)`.
    #[test]
    fn the_analytic_gradient_is_the_derivative_of_the_field_itself() {
        let noise = Noise::from_u64(SEED);
        let h = 1e-6;
        for (x, y) in [
            (0.31, 0.72),
            (0.5, 0.5),
            (12.25, -3.75),
            (-0.125, 0.875),
            (2.999_999, 7.000_001),
        ] {
            let (value, gx, gy) = noise.signed_with_gradient(x, y);
            assert_eq!(
                value.to_bits(),
                noise.signed(x, y).to_bits(),
                "the gradient form returns a different field at ({x}, {y})"
            );
            let nx = (noise.signed(x + h, y) - noise.signed(x - h, y)) / (2.0 * h);
            let ny = (noise.signed(x, y + h) - noise.signed(x, y - h)) / (2.0 * h);
            assert!(
                (gx - nx).abs() < 2e-4 && (gy - ny).abs() < 2e-4,
                "gradient at ({x}, {y}): analytic ({gx:.4}, {gy:.4}) against numeric \
                 ({nx:.4}, {ny:.4})"
            );
        }
        // The interpolant's slope, and the bound the velocity calibration
        // rests on: `q'(t) = 30t²(t−1)²` peaks at 1.875, doubled by `signed`.
        assert_eq!(quintic_slope(0.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(quintic_slope(1.0).to_bits(), 0.0_f64.to_bits());
        assert!((quintic_slope(0.5) - 1.875).abs() < 1e-12);
        assert_eq!(quintic_slope(-1.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(quintic_slope(2.0).to_bits(), 0.0_f64.to_bits());
        assert!((SIGNED_GRADIENT_PEAK - 2.0 * 1.875).abs() < 1e-12);
        // …and it really is the peak: no sample of the field exceeds it.
        let mut steepest = 0.0_f64;
        for step in 0..20_000 {
            let t = f64::from(step) / 977.0;
            let (_, gx, gy) = noise.signed_with_gradient(t, t * 0.37);
            steepest = steepest.max(gx.abs()).max(gy.abs());
        }
        assert!(
            steepest <= SIGNED_GRADIENT_PEAK,
            "the field reaches {steepest}, over the stated peak"
        );
    }

    /// [`Warp`]'s committed vector, and the two decorrelations that make it a
    /// warp rather than a diagonal slide.
    ///
    /// Review R1: this type shipped as public foundation code with no test and
    /// no vector, unlike every sibling in this module, and cartography
    /// inherits it next.
    ///
    /// Mutations: setting `WARP_DECORRELATE` to `(0, 0)` makes `dy ≡ dx`, so
    /// every point slides along the 45° diagonal and the map has rank 1 — it
    /// fails with `the two axes are the same displacement at (0.05, 0.05)`.
    /// Dropping the per-octave `WARP_SHIFT` fails with `the displacement's
    /// x-derivative vanishes on 20 of 20 lattice lines of the coarsest
    /// octave`.
    ///
    /// The **properties are asserted before the committed vector** on purpose.
    /// A vector catches every mutation and explains none of them; a mutant
    /// that stops at `left: 4599712804512425627` has been detected but not
    /// diagnosed, and §11.8.1 asks for the message to name the mechanism.
    #[test]
    fn the_displacement_warp_matches_its_vector_and_decorrelates_both_ways() {
        let noise = Noise::from_u64(SEED);
        let warp = Warp {
            amplitude: 0.06,
            frequency: 2.3,
            lacunarity: 3.0,
            persistence: 0.48,
            octaves: 4,
        };

        // The ladder is the one the parameters describe.
        assert_eq!(
            warp.frequencies(),
            vec![2.3, 6.899_999_999_999_999_5, 20.7, 62.099_999_999_999_994]
        );
        assert!((warp.amplitudes()[3] - 0.06 * 0.48 * 0.48 * 0.48).abs() < 1e-15);
        assert!((warp.total_amplitude() - warp.amplitudes().iter().sum::<f64>()).abs() < 1e-15);
        assert!((warp.finest_wavelength() - 1.0 / 62.099_999_999_999_994).abs() < 1e-15);
        assert!(Warp { octaves: 0, ..warp }
            .finest_wavelength()
            .is_infinite());

        // **Decorrelation 1: the two axes.** Without `WARP_DECORRELATE` the
        // `y` displacement is the `x` one, every point slides along the 45°
        // diagonal, and the map has rank 1 — which is not a warp.
        for step in 0..400 {
            let (u, v) = (
                0.05 + 0.9 * f64::from(step % 20) / 20.0,
                0.05 + 0.9 * f64::from(step / 20) / 20.0,
            );
            let (wx, wy) = warp.displace(noise, u, v);
            let (dx, dy) = (wx - u, wy - v);
            assert!(
                (dx - dy).abs() > 1e-12,
                "the two axes are the same displacement at ({u}, {v})"
            );
        }

        // **Decorrelation 2: the octaves.** This one needs the right probe,
        // and the obvious one is vacuous. Comparing a one-octave ladder with a
        // two-octave one at a point detects nothing, because the second octave
        // has a different frequency and moves the sum whether or not it is
        // shifted.
        //
        // What `WARP_SHIFT` actually prevents is **lattice coincidence**. The
        // lacunarity is 3, an integer, so `x·6.9 = 3·(x·2.3)`: unshifted,
        // every octave's lattice lines fall exactly on the coarsest octave's.
        // The quintic's slope is zero at a lattice line, so on those lines the
        // *whole ladder's* derivative vanishes at once — a grid of stationary
        // lines 1/2.3 of the square apart, which is a visible artefact of
        // precisely the kind a warp exists to dissolve.
        let slope_at = |x: f64| {
            let h = 1e-7;
            let (right, _) = warp.displace(noise, x + h, 0.5);
            let (left, _) = warp.displace(noise, x - h, 0.5);
            (right - left) / (2.0 * h) - 1.0
        };
        let stationary = (1..=20)
            .filter(|k| slope_at(f64::from(*k) / warp.frequency).abs() < 1e-6)
            .count();
        assert_eq!(
            stationary, 0,
            "the displacement's x-derivative vanishes on {stationary} of 20 lattice lines of the \
             coarsest octave, so every octave shares one grid"
        );

        // Committed vector, last: bit-exact, because every operation is IEEE
        // arithmetic on exactly representable constants (§10.9, §10.11).
        let (x, y) = warp.displace(noise, 0.375, 0.625);
        assert_eq!(x.to_bits(), 0.335_353_111_642_328_45_f64.to_bits(), "{x:?}");
        assert_eq!(y.to_bits(), 0.622_755_919_255_648_2_f64.to_bits(), "{y:?}");
    }

    /// [`Curl`] is **area-preserving**, which is the property it exists for,
    /// and its committed vector.
    ///
    /// Three things are asserted and each has its own failure. The flow's
    /// Jacobian determinant stays at 1 — that is Liouville plus the
    /// integrator, and it is what makes the map injective. The velocity really
    /// is a *skew* gradient, so the field is divergence-free rather than
    /// merely small. And the step count is what buys the first: one step is a
    /// one-shot curl displacement, which is area-preserving only to first
    /// order.
    ///
    /// Mutations, each named by its own message:
    ///
    /// * making the velocity a **plain gradient** (`vx = gx, vy = gy`) — the
    ///   whole construction, one sign and one swap away — fails with `det J
    ///   comes within 0.0069 of folding, which is not a margin`. It is worth
    ///   knowing what that mutant does: eight steps of a *compressible* flow
    ///   still fold nowhere on this grid, but `sd(ln|det J|)` goes from 0.0056
    ///   to 1.0788 — the density modulation is **193×** — and the plate would
    ///   be back to drawing caustics. A test that only counted folds would
    ///   have passed it.
    /// * dropping the per-octave `WARP_SHIFT` fails with `the flow's
    ///   y-velocity vanishes on 20 of 20 lattice lines of the coarsest
    ///   octave`.
    /// * `steps: 1` — the one-shot curl — fails with `one step folds nowhere,
    ///   so the integration is buying nothing` if it is *stopped* from
    ///   folding, and the shipped path's own guard
    ///   `the_warp_never_folds_the_square_over_itself` fails with `the warp
    ///   folds on 5.91% of the square` when the plate is set to it.
    #[test]
    fn the_curl_flow_preserves_area_and_matches_its_vector() {
        let noise = Noise::from_u64(SEED);
        let curl = Curl {
            displacement: 0.06,
            frequency: 2.3,
            lacunarity: 3.0,
            persistence: 0.62,
            octaves: 4,
            steps: 4,
        };
        // **Area preservation, and the integrator's order.** `det J` over a
        // grid of the unit square, at four step counts. Three separate claims:
        // the residual **converges** like an RK2 flow map (so it is the
        // integrator's, not the field's); at the shipped count nothing is
        // negative, so the map has folded nowhere; and **one step folds**,
        // which is what makes the integration load-bearing rather than
        // decorative — a one-shot `p + v(p)` curl displacement is
        // area-preserving only to first order.
        //
        // `h` is 1/16384 rather than something coarser because the central
        // difference has its own error: measured at 1/256 this grid reports
        // `det J` down to −0.60 for a map that never folds.
        let survey = |flow: Curl| -> (f64, f64, u32, f64) {
            let (mut lo, mut hi, mut negative, mut square) = (f64::MAX, f64::MIN, 0_u32, 0.0_f64);
            for row in 0..160 {
                for column in 0..160 {
                    let x = (f64::from(column) + 0.5) / 160.0;
                    let y = (f64::from(row) + 0.5) / 160.0;
                    let det = flow.jacobian_determinant(noise, x, y, 1.0 / 16_384.0);
                    lo = lo.min(det);
                    hi = hi.max(det);
                    negative += u32::from(det < 0.0);
                    square += (det - 1.0) * (det - 1.0);
                }
            }
            (lo, hi, negative, (square / (160.0 * 160.0)).sqrt())
        };

        let mut report = String::new();
        let mut residuals = Vec::new();
        for steps in [1_u32, 2, 4, 8] {
            let (lo, hi, negative, rms) = survey(Curl { steps, ..curl });
            use core::fmt::Write as _;
            let _ = write!(
                report,
                "\n  steps {steps:>2}: det J {lo:>8.4}..{hi:>7.4}, rms|det-1| {rms:.5}, \
                 {negative:>5} of 25600 folded"
            );
            residuals.push((steps, lo, negative, rms));
        }
        eprintln!("curl area preservation:{report}");

        let one = residuals[0];
        let two = residuals[1];
        let four = residuals[2];
        let eight = residuals[3];
        // One step folds — the reviewer's one-shot curl, and the reason this
        // type integrates rather than displaces.
        assert!(
            one.2 > 0,
            "one step folds nowhere, so the integration is buying nothing"
        );
        // …and the shipped count does not, anywhere, with margin: the closest
        // approach to zero is printed above.
        assert_eq!(
            eight.2, 0,
            "the flow folded at {} of 25600 points at {} steps",
            eight.2, eight.0
        );
        assert!(
            eight.1 > 0.5,
            "det J comes within {:.4} of folding, which is not a margin",
            eight.1
        );
        // Second order: halving the step doubles the accuracy squared. The
        // bound is 3× rather than 4× because the field is only sampled here.
        assert!(
            four.3 < two.3 / 3.0,
            "the residual went {:.5} -> {:.5} from 2 to 4 steps, which is not second order",
            two.3,
            four.3
        );
        assert!(
            eight.3 < four.3 / 3.0,
            "the residual went {:.5} -> {:.5} from 4 to 8 steps, which is not second order",
            four.3,
            eight.3
        );

        // The velocity is a *skew* gradient: `v · ∇ψ = 0` by construction, so
        // the flow runs along the stream function's level sets.
        let single = Curl { octaves: 1, ..curl };
        for step in 0..200 {
            let (u, v) = (
                0.05 + 0.9 * f64::from(step % 20) / 20.0,
                0.05 + 0.9 * f64::from(step / 20) / 20.0,
            );
            let (_, gx, gy) = noise.signed_with_gradient(u * curl.frequency, v * curl.frequency);
            let (vx, vy) = single.velocity(noise, u, v);
            let dot = vx * gx + vy * gy;
            assert!(
                dot.abs() < 1e-12,
                "the velocity is not perpendicular to the stream function's gradient at \
                 ({u}, {v}): {dot}"
            );
        }
        // …and the octaves do not share a lattice. The lacunarity is 3, so
        // unshifted every octave's lattice lines fall on the coarsest
        // octave's, and the quintic's slope is zero on a lattice line: `vy`,
        // which is `−∂ψ/∂x`, would vanish on a grid of stationary lines and
        // the flow would be unable to cross them. See the same probe on
        // [`Warp`] for why comparing octave counts at a point does not see
        // this.
        let stationary = (1..=20)
            .filter(|k| {
                let x = f64::from(*k) / curl.frequency;
                curl.velocity(noise, x, 0.5).1.abs() < 1e-12
            })
            .count();
        assert_eq!(
            stationary, 0,
            "the flow's y-velocity vanishes on {stationary} of 20 lattice lines of the coarsest \
             octave, so every octave shares one grid"
        );

        // A degenerate ladder is the identity, not a panic.
        assert_eq!(
            Curl { steps: 0, ..curl }.advect(noise, 0.4, 0.6),
            (0.4, 0.6)
        );
        assert_eq!(
            Curl { octaves: 0, ..curl }.advect(noise, 0.4, 0.6),
            (0.4, 0.6)
        );

        // Committed vector, last, for the reason the sibling test gives.
        let (x, y) = curl.advect(noise, 0.375, 0.625);
        assert_eq!(x.to_bits(), 0.360_397_683_144_619_f64.to_bits(), "{x:?}");
        assert_eq!(y.to_bits(), 0.633_657_377_912_242_7_f64.to_bits(), "{y:?}");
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

    /// [`Curl::reversed`] is the inverse map: negating the velocity amplitude
    /// negates the field exactly, and the backward flow undoes the forward one
    /// to the integrator's residual rather than to the amplitude's.
    ///
    /// The comparison that matters is against the construction it replaces —
    /// the reflected one-shot inverse `2p − f(p)` of [`Noise::unwarp`], which
    /// is what a displacement warp has to use — so both are measured on one
    /// grid and the pair is printed.
    ///
    /// Mutation: `reversed` negating `frequency` instead of `displacement` —
    /// the plausible typo, and one that still produces a *plausible* map —
    /// fails on the exact negation at `(0.03, 0.61)`, before the round trip is
    /// even reached: `left: 13811587354383280205, right: 4586413302030686690`.
    /// The bit comparison is deliberate. A tolerance would let a map that is
    /// *nearly* the reverse field pass, and "nearly" is exactly what the
    /// reflected inverse this replaces already is.
    #[test]
    fn a_reversed_flow_is_the_inverse_of_the_forward_one() {
        let noise = Noise::from_u64(SEED);
        let curl = Curl {
            displacement: 0.075,
            frequency: 2.3,
            lacunarity: 3.0,
            persistence: 0.5,
            octaves: 3,
            steps: 8,
        };
        // Every field negates, exactly, at every point: this is the property
        // the inverse rests on, and it is arithmetic rather than statistics.
        for step in 0..16 {
            let x = f64::from(step) / 16.0 + 0.03;
            let y = 0.61 - f64::from(step) / 32.0;
            let (vx, vy) = curl.velocity(noise, x, y);
            let (rx, ry) = curl.reversed().velocity(noise, x, y);
            assert_eq!(rx.to_bits(), (-vx).to_bits(), "at ({x}, {y})");
            assert_eq!(ry.to_bits(), (-vy).to_bits(), "at ({x}, {y})");
        }
        // Everything else is untouched, so the two maps are one ladder.
        assert_eq!(curl.reversed().frequencies(), curl.frequencies());
        assert_eq!(curl.reversed().steps, curl.steps);
        assert_eq!(curl.reversed().reversed(), curl);

        let mut flow_worst = 0.0_f64;
        let mut reflected_worst = 0.0_f64;
        for row in 0..64 {
            for column in 0..64 {
                let x = (f64::from(column) + 0.5) / 64.0;
                let y = (f64::from(row) + 0.5) / 64.0;
                let (fx, fy) = curl.advect(noise, x, y);
                let (bx, by) = curl.reversed().advect(noise, fx, fy);
                flow_worst = flow_worst.max((bx - x).abs().max((by - y).abs()));
                // The displacement warp's own inverse, on the same grid: one
                // reflection through the forward map.
                let (wx, wy) = noise.warp(x, y, 0.075);
                let (ux, uy) = noise.unwarp(wx, wy, 0.075);
                reflected_worst = reflected_worst.max((ux - x).abs().max((uy - y).abs()));
            }
        }
        eprintln!(
            "inverse round trip: flow {flow_worst:.3e}, reflected displacement \
             {reflected_worst:.3e}"
        );
        assert!(
            flow_worst < 1e-4,
            "flow round trip {flow_worst:.3e}, reflected {reflected_worst:.3e}"
        );
        assert!(
            flow_worst * 50.0 < reflected_worst,
            "the flow's inverse ({flow_worst:.3e}) is not decisively better than the \
             reflected one ({reflected_worst:.3e})"
        );
    }
}
