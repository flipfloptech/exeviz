//! Crossed-polars interference colour — design §7.7 stage 4, **computed**.
//!
//! > A birefringent grain of retardation Γ between crossed polars transmits
//! > `I(λ) = sin²(2θ)·sin²(πΓ/λ)`. Integrating that against the CIE 1931
//! > observer over 385–730 nm and converting to sRGB **is** the Michel-Lévy
//! > chart.
//!
//! This module is why §7.2.5 lists sediment's palette provenance as
//! *computed* and calls it "the plate that cannot be authored at all": there
//! is no colour anywhere in this file. There is a spectrum, an observer, a
//! matrix and a gamut rule, and the chart falls out — grey → white → straw →
//! orange → first-order red → violet → vivid second-order blues and greens →
//! progressively paler high orders.
//!
//! # The two normative rules, and why they are here rather than in a comment
//!
//! §7.7 states both as fixes to things that failed, and both are shipped as
//! *switchable* so the failure is a live control rather than a memory
//! (§11.8.1 rule 1):
//!
//! 1. **Out-of-gamut colours desaturate toward the white point, never clip.**
//!    [`Gamut::Desaturate`] is the shipped rule and [`Gamut::Clip`] is the
//!    defect. Clipping a negative channel *raises* saturation, because a
//!    negative channel is the one furthest from the white point and setting it
//!    to zero moves the colour *less* far back toward it than adding the same
//!    quantity to all three does. Measured on the **450 of 3,072** entries
//!    that leave the gamut, the chromaticity distance from the white point
//!    goes from **0.6035 desaturated to 0.6270 clipped — every one of the 450
//!    is raised**, not merely the mean
//!    (`clipping_a_negative_channel_raises_saturation`). **What that is worth
//!    in the finished picture is 3.4–11.8% of the frame at a mean of 6–10
//!    codes**, measured by rendering with the rule off; §7.7 used to call it
//!    "the difference between a mineral and an oil slick" and PR 21 replaced
//!    the epithet with the measurement.
//! 2. **Every retardation modulation is additive in nanometres, never a
//!    percentage.** Nothing in this module can enforce that — it is a property
//!    of the callers, and [`column`](super::column) and [`grains`](super::grains)
//!    are written that way — but the *reason* is here, in the table's shape:
//!    the hue cycle has a fixed period in Γ, so ±20% is ±80 nm at first order
//!    and ±320 nm at third. [`hue_path`] is what measures it (×3.54 against an
//!    additive nudge's ×1.27) and
//!    `a_percentage_modulation_is_a_rainbow_at_third_order` is the control;
//!    rendering with the rule off moves 29.6–32.7% of the frame at a mean of
//!    4.4–6.4 codes, which is less than the prototype's "tie-dye stage" and is
//!    the number §7.7 now carries.
//!
//! # Why the observer is a Gaussian fit rather than a table
//!
//! §7.7: "the observer uses the Wyman–Sloan–Shirley multi-lobe Gaussian fit so
//! the table is self-contained". A 471-row CIE table would be a committed
//! numeric artefact needing its own regeneration test (§10.11); seven
//! `libm::exp` calls per wavelength are a closed form that can be checked
//! against what it is *for* — the equal-energy white point, which
//! [`white_point`] returns and which
//! `the_observer_integrates_to_the_equal_energy_white_point` asserts lands at
//! CIE E to 0.0018 in x and 0.0009 in y.

use crate::field::light::Rgb;

/// Retardation ceiling of the lookup table, in nanometres (§7.7: ≈ fourth
/// order).
pub const MAX_GAMMA_NM: f64 = 3_400.0;

/// Entries in the retardation table (§7.7: "a 3,072-entry lookup covers
/// Γ ∈ [0, 3400] nm").
///
/// Output-defining: a different length is a different quantisation of the
/// chart and moves pixels. 3,072 entries over 3,400 nm is 1.107 nm per step,
/// which is finer than the narrowest feature of the chart by more than two
/// orders of magnitude — the first-order red band is ~90 nm wide.
pub const TABLE_LEN: usize = 3_072;

/// Shortest wavelength integrated, in nanometres (§7.7).
pub const LAMBDA_MIN: f64 = 385.0;

/// Wavelength step of the integration, in nanometres.
pub const LAMBDA_STEP: f64 = 5.0;

/// Wavelength samples: 385 nm to 730 nm inclusive (§7.7).
pub const LAMBDA_COUNT: usize = 70;

/// Entries in the `sin²(2θ)` extinction table.
///
/// Not output-defining in the same way the chart is — extinction is a smooth
/// function of θ with no fine structure — but pinned all the same, because a
/// different length is a different rounding and moves pixels.
pub const EXTINCTION_LEN: usize = 2_048;

/// One asymmetric Gaussian lobe of the Wyman–Sloan–Shirley fit.
///
/// `libm::exp` rather than `f64::exp`: §10 mechanism 11 routes every
/// transcendental through the pure-Rust implementation, because glibc's have
/// changed between releases and glibc and musl do not agree bit-for-bit.
fn lobe(x: f64, mu: f64, sigma_low: f64, sigma_high: f64) -> f64 {
    let sigma = if x < mu { sigma_low } else { sigma_high };
    let t = (x - mu) / sigma;
    libm::exp(-0.5 * t * t)
}

/// The CIE 1931 2° standard observer at one wavelength, as `[x̄, ȳ, z̄]`.
///
/// Wyman, Sloan and Shirley, *Simple Analytic Approximations to the CIE XYZ
/// Colour Matching Functions* (JCGT 2013), multi-lobe form. The fit is
/// accurate to about 1% of peak over the visible band, which is far inside the
/// tolerance of a picture: what the chart needs from the observer is the
/// *ordering* of the interference colours, and that is set by where the lobes
/// are, not by their third digit.
#[must_use]
pub fn observer(lambda_nm: f64) -> [f64; 3] {
    let x = 1.056 * lobe(lambda_nm, 599.8, 37.9, 31.0) + 0.362 * lobe(lambda_nm, 442.0, 16.0, 26.7)
        - 0.065 * lobe(lambda_nm, 501.1, 20.4, 26.2);
    let y = 0.821 * lobe(lambda_nm, 568.8, 46.9, 40.5) + 0.286 * lobe(lambda_nm, 530.9, 16.3, 31.1);
    let z = 1.217 * lobe(lambda_nm, 437.0, 11.8, 36.0) + 0.681 * lobe(lambda_nm, 459.0, 26.0, 13.8);
    [x, y, z]
}

/// The `LAMBDA_COUNT` wavelengths the integration samples, in nanometres.
#[must_use]
pub fn wavelengths() -> Vec<f64> {
    (0..LAMBDA_COUNT)
        .map(|index| {
            #[allow(clippy::cast_precision_loss)]
            let step = index as f64;
            LAMBDA_STEP.mul_add(step, LAMBDA_MIN)
        })
        .collect()
}

/// The observer's own white: `Σ [x̄, ȳ, z̄]` over the sampled band, which is
/// what an equal-energy illuminant through no retarder would give.
///
/// The normalisation divides by `ȳ`'s sum, so a fully transmitting grain has
/// luminance 1 — the physical statement that the chart's brightest possible
/// colour is the polariser's own output.
#[must_use]
pub fn white_point() -> [f64; 3] {
    let mut sum = [0.0_f64; 3];
    for lambda in wavelengths() {
        let obs = observer(lambda);
        sum[0] += obs[0];
        sum[1] += obs[1];
        sum[2] += obs[2];
    }
    sum
}

/// What to do with an interference colour outside the sRGB gamut — §7.7's
/// first normative optics rule, and its counterfactual.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gamut {
    /// **Shipped.** Add the negative floor to all three channels: the colour
    /// moves along the neutral axis toward the white point until it is
    /// representable, keeping its hue and losing only chroma.
    Desaturate,
    /// **The defect**, kept as a control. Clamp each channel at zero, which is
    /// what a naive `max(0.0)` does — and which *increases* chroma, since the
    /// channel being clamped is the one furthest below the white point.
    Clip,
}

/// The `I(λ) = sin²(πΓ/λ)` transmission of a birefringent grain at normal
/// incidence, integrated against the observer — the chart's XYZ, before any
/// colour space.
///
/// The `sin²(2θ)` half of §7.7's transmission is *not* here: it is a scalar in
/// θ that multiplies the whole spectrum, so it factors out of the integral and
/// is applied per pixel by [`Extinction`]. Keeping them apart is what lets one
/// 3,072-entry table serve every orientation.
#[must_use]
pub fn interference_xyz(gamma_nm: f64) -> [f64; 3] {
    let white = white_point();
    let inv_white = if white[1] > 0.0 { 1.0 / white[1] } else { 0.0 };
    let mut xyz = [0.0_f64; 3];
    for lambda in wavelengths() {
        let s = libm::sin(core::f64::consts::PI * gamma_nm / lambda);
        let intensity = s * s;
        let obs = observer(lambda);
        xyz[0] += intensity * obs[0];
        xyz[1] += intensity * obs[1];
        xyz[2] += intensity * obs[2];
    }
    [xyz[0] * inv_white, xyz[1] * inv_white, xyz[2] * inv_white]
}

/// CIE XYZ → **linear** sRGB, unclamped, so the caller can see how far out of
/// gamut it landed.
///
/// The sRGB primaries' matrix, D65. Interference colours are spectrally narrow
/// and routinely leave the gamut — which is the whole reason [`Gamut`] exists.
#[must_use]
pub fn xyz_to_linear_srgb(xyz: [f64; 3]) -> Rgb {
    let [x, y, z] = xyz;
    Rgb::new(
        3.240_6 * x - 1.537_2 * y - 0.498_6 * z,
        -0.968_9 * x + 1.875_8 * y + 0.041_5 * z,
        0.055_7 * x - 0.204_0 * y + 1.057_0 * z,
    )
}

/// Bring a possibly out-of-gamut linear colour into range under one of the two
/// rules — **§7.7's first normative optics rule**.
#[must_use]
pub fn map_gamut(colour: Rgb, rule: Gamut) -> Rgb {
    match rule {
        Gamut::Desaturate => {
            let floor = colour.r.min(colour.g).min(colour.b);
            if floor < 0.0 {
                // Adding the same quantity to all three channels is a move
                // along the neutral axis: the hue and the channel *differences*
                // survive, the chroma shrinks, and nothing is invented.
                Rgb::new(colour.r - floor, colour.g - floor, colour.b - floor)
            } else {
                colour
            }
        }
        Gamut::Clip => Rgb::new(colour.r.max(0.0), colour.g.max(0.0), colour.b.max(0.0)),
    }
}

/// How a retardation modulation is applied — **§7.7's second normative optics
/// rule, and its counterfactual.**
///
/// > every retardation modulation is additive in nanometres, never a
/// > percentage (the hue cycle has a fixed period in Γ, so a ±20% swing that
/// > is a gentle shade at first order is a full rainbow at third — the
/// > prototype's tie-dye stage)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modulation {
    /// **Shipped**: every modulation is a number of nanometres.
    Additive,
    /// **The defect**, kept as a control: the same modulation expressed as the
    /// fraction it would be at [`PERCENTAGE_PIVOT_NM`], so the two rules agree
    /// exactly at first order and diverge with the order. This is the
    /// prototype's tie-dye stage, and [`Optics::TIE_DYE`](super::Optics::TIE_DYE)
    /// renders it.
    Percentage,
}

/// The retardation the two [`Modulation`] rules agree at, in nanometres.
///
/// [`crate::plates::sediment::column::NEUTRAL_GAMMA_NM`], deliberately: it is
/// the middle of the first order and the retardation the class driver is
/// already measured against, so the percentage control is the *same* nudge as
/// the shipped one on a first-order grain and a different one on a
/// third-order grain. A control that differed everywhere would not isolate the
/// rule.
pub const PERCENTAGE_PIVOT_NM: f64 = 520.0;

/// Apply one modulation of `delta_nm` to a retardation, under a rule.
#[must_use]
pub fn modulate(gamma_nm: f64, delta_nm: f64, rule: Modulation) -> f64 {
    match rule {
        Modulation::Additive => gamma_nm + delta_nm,
        Modulation::Percentage => gamma_nm * (1.0 + delta_nm / PERCENTAGE_PIVOT_NM),
    }
}

/// **Distance from the white point**, in chromaticity, normalised so a pure
/// primary reads 1.
///
/// This is the measurement §7.7's first normative rule is stated in — "out of
/// gamut colours desaturate toward the white point, never clip … clipping a
/// negative channel *raises* saturation" — and it has to be *this* measurement
/// rather than the obvious one. `(max − min) / max` cannot see the difference
/// at all: both rules leave the smallest channel at exactly zero, so both read
/// 1 on every out-of-gamut entry, and the two tables measure identically to
/// four decimal places (measured, on the first attempt at this function).
/// What the rules differ in is *where the colour sits relative to the neutral
/// axis*, which is a chromaticity, so the metric is the chromaticity distance:
/// project onto `r + g + b = 1`, measure from `(⅓, ⅓, ⅓)`, divide by the
/// `√(2/3)` a primary reaches.
#[must_use]
pub fn saturation(colour: Rgb) -> f64 {
    let sum = colour.r + colour.g + colour.b;
    if sum <= 0.0 {
        return 0.0;
    }
    let third = 1.0 / 3.0;
    let dr = colour.r / sum - third;
    let dg = colour.g / sum - third;
    let db = colour.b / sum - third;
    let primary = (2.0 / 3.0_f64).sqrt();
    (dr * dr + dg * dg + db * db).sqrt() / primary
}

/// **How much colour a retardation interval traverses**: the arc length of the
/// chart's path between two Γ, in unit-luminance linear RGB.
///
/// The instrument §7.7's second normative rule is stated in, and it has to be
/// an arc length rather than a distance between the endpoints for the reason
/// the rule is about: the chart's path is a *cycle* in Γ, so a swing of one
/// whole order returns almost to where it started and the endpoint distance
/// reads nearly zero — which would score a full rainbow as a gentle shade.
/// Arc length is monotone in the interval and is exactly "how much colour did
/// you cross".
///
/// Unit luminance first, so this measures hue and chroma rather than
/// brightness: the fourth order is dimmer than the first and a raw path would
/// report that instead.
#[must_use]
pub fn hue_path(chart: &MichelLevy, from_nm: f64, to_nm: f64) -> f64 {
    let unit = |gamma: f64| -> Rgb {
        let colour = chart.lookup(gamma);
        let luma = colour.luma();
        if luma > 1e-9 {
            colour.scale(1.0 / luma)
        } else {
            colour
        }
    };
    // One sample per table entry over the interval, so the walk resolves the
    // chart exactly as finely as the chart is stored.
    let span = to_nm - from_nm;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let steps = ((span.abs() / MAX_GAMMA_NM) * (TABLE_LEN as f64))
        .ceil()
        .max(1.0) as usize;
    let mut total = 0.0;
    let mut previous = unit(from_nm);
    for step in 1..=steps {
        #[allow(clippy::cast_precision_loss)]
        let at = from_nm + span * (step as f64) / (steps as f64);
        let here = unit(at);
        let dr = here.r - previous.r;
        let dg = here.g - previous.g;
        let db = here.b - previous.b;
        total += (dr * dr + dg * dg + db * db).sqrt();
        previous = here;
    }
    total
}

/// The Michel-Lévy chart as a table of linear-sRGB colours indexed by
/// retardation (§7.7 stage 4).
#[derive(Debug, Clone)]
pub struct MichelLevy {
    table: Vec<Rgb>,
    rule: Gamut,
}

impl Default for MichelLevy {
    fn default() -> Self {
        MichelLevy::new()
    }
}

impl MichelLevy {
    /// The shipped chart: [`Gamut::Desaturate`].
    #[must_use]
    pub fn new() -> Self {
        MichelLevy::with_gamut(Gamut::Desaturate)
    }

    /// The chart under an arbitrary gamut rule — the control surface, and the
    /// reason [`Gamut`] is public. [`Plate::render`](crate::Plate::render) is
    /// always [`Gamut::Desaturate`].
    #[must_use]
    pub fn with_gamut(rule: Gamut) -> Self {
        // The observer is evaluated once per wavelength rather than once per
        // (wavelength, entry): 70 evaluations instead of 215,040, and the
        // accumulation order over λ is unchanged, so the table is bit-identical
        // to the naive form.
        let lambdas = wavelengths();
        let observers: Vec<[f64; 3]> = lambdas.iter().copied().map(observer).collect();
        let mut white_y = 0.0;
        for obs in &observers {
            white_y += obs[1];
        }
        let inv_white = if white_y > 0.0 { 1.0 / white_y } else { 0.0 };

        let mut table = Vec::with_capacity(TABLE_LEN);
        for entry in 0..TABLE_LEN {
            #[allow(clippy::cast_precision_loss)]
            let gamma = MAX_GAMMA_NM * (entry as f64) / ((TABLE_LEN - 1) as f64);
            let mut xyz = [0.0_f64; 3];
            for (lambda, obs) in lambdas.iter().zip(&observers) {
                let s = libm::sin(core::f64::consts::PI * gamma / lambda);
                let intensity = s * s;
                xyz[0] += intensity * obs[0];
                xyz[1] += intensity * obs[1];
                xyz[2] += intensity * obs[2];
            }
            let scaled = [xyz[0] * inv_white, xyz[1] * inv_white, xyz[2] * inv_white];
            let linear = map_gamut(xyz_to_linear_srgb(scaled), rule);
            // Non-negative after either rule; the `max` is the arithmetic
            // guard on the last unit in the last place, not a second clip.
            table.push(Rgb::new(
                linear.r.max(0.0),
                linear.g.max(0.0),
                linear.b.max(0.0),
            ));
        }
        MichelLevy { table, rule }
    }

    /// Which gamut rule built this chart.
    #[must_use]
    pub fn gamut(&self) -> Gamut {
        self.rule
    }

    /// Entry `index` of the table, unclamped in Γ — for tests and for the
    /// sweep.
    ///
    /// # Panics
    /// Never for `index < TABLE_LEN`; out of range is a caller bug.
    #[must_use]
    pub fn entry(&self, index: usize) -> Rgb {
        self.table[index.min(TABLE_LEN - 1)]
    }

    /// The retardation entry `index` stands for, in nanometres.
    #[must_use]
    pub fn gamma_of(index: usize) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let position = index.min(TABLE_LEN - 1) as f64;
        #[allow(clippy::cast_precision_loss)]
        let last = (TABLE_LEN - 1) as f64;
        MAX_GAMMA_NM * position / last
    }

    /// The interference colour at a retardation in nanometres, linearly
    /// interpolated between table entries.
    ///
    /// Γ below zero reads as zero (a grain with no retardation is black
    /// between crossed polars) and Γ above [`MAX_GAMMA_NM`] saturates at the
    /// last entry, which is the pale near-white of the fourth order — the
    /// physically right thing for a thick grain, and the reason the table
    /// needs no wrap.
    #[must_use]
    pub fn lookup(&self, gamma_nm: f64) -> Rgb {
        #[allow(clippy::cast_precision_loss)]
        let scale = (TABLE_LEN - 1) as f64 / MAX_GAMMA_NM;
        #[allow(clippy::cast_precision_loss)]
        let last = (TABLE_LEN - 1) as f64;
        let t = (gamma_nm.max(0.0) * scale).min(last);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let low = t as usize;
        let high = (low + 1).min(TABLE_LEN - 1);
        #[allow(clippy::cast_precision_loss)]
        let fraction = t - low as f64;
        let a = self.table[low];
        let b = self.table[high];
        a.mix(b, fraction)
    }
}

/// `sin²(2θ)` — the extinction factor — tabulated over `θ ∈ [0, π)`.
///
/// §7.7: "**Extinction** is the other half: `sin²(2θ)` makes grains at 0° and
/// 90° to the polariser go nearly black and grains at 45° blaze". Tabulated
/// rather than called, because it is evaluated once per sample and
/// `libm::sin` is the most expensive thing on that path.
#[derive(Debug, Clone)]
pub struct Extinction {
    table: Vec<f64>,
}

impl Default for Extinction {
    fn default() -> Self {
        Extinction::new()
    }
}

impl Extinction {
    /// Build the table.
    #[must_use]
    pub fn new() -> Self {
        let mut table = Vec::with_capacity(EXTINCTION_LEN);
        for entry in 0..EXTINCTION_LEN {
            #[allow(clippy::cast_precision_loss)]
            let theta = core::f64::consts::PI * (entry as f64) / (EXTINCTION_LEN as f64);
            let s = libm::sin(2.0 * theta);
            table.push(s * s);
        }
        Extinction { table }
    }

    /// `sin²(2θ)` for any real θ in radians, folded into `[0, π)`.
    #[must_use]
    pub fn at(&self, theta: f64) -> f64 {
        let pi = core::f64::consts::PI;
        let wrapped = theta - (theta / pi).floor() * pi;
        #[allow(clippy::cast_precision_loss)]
        let t = wrapped / pi * (EXTINCTION_LEN as f64);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let index = (t.max(0.0) as usize).min(EXTINCTION_LEN - 1);
        self.table[index]
    }
}
