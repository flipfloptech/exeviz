//! The emission ramp: **two authored colours, one straight Oklab stretch, and
//! one monotone map of window entropy onto it** (§7.16.2, §7.16.5).
//!
//! # Palette provenance: authored
//!
//! §7.16.5 rules on it and the ruling is short: two chosen colours and a
//! stretch between them, identical on every binary, with the binary deciding
//! only where on the ramp a pixel lands, is **authored** — the same case
//! §7.2.5 has already decided twice (murmuration's dusk sky in PR 18,
//! interference's transfer curves in PR 22). The first draft of §7.16 argued
//! for *computed* on five real emission lines integrated against the CIE
//! observer and was ruled against on two measurements that generalise: the
//! emissible set of five lines covers 100% of the 5° hue bins around white, so
//! choosing five wavelengths *is* choosing the reachable colour set; and the
//! checkable form of the claim — "there is no colour constant in the plate's
//! module tree" — is false of the plate it cited as precedent. Until §7.7
//! restates that test, no plate may cite it, and this one does not.
//!
//! # The two colours, and why they do not share a chroma
//!
//! [`Palette::SHIPPED`] is a rust at Oklch chroma 0.132, hue 34° and a pale
//! cyan at chroma 0.045, hue 172°, both at lightness [`RAMP_LIGHTNESS`]. Three
//! things follow, and §7.16.5's amendment says all three:
//!
//! * **chroma was never constant on this plate.** The ramp is interpolated
//!   *straight through Oklab*, not around the hue circle, so a segment between
//!   two nearly opposite hues passes close to the neutral axis in the middle
//!   whatever its ends do: this one's closest approach is 0.024 and the
//!   equal-chroma version it replaced passed 0.010 from neutral.
//! * **the licence is narrow: chroma carries no measurement here.** Brightness
//!   is the tone field and hue is the entropy field; nothing on this sheet is
//!   chroma, and lightness is inert because [`HueRamp::new`] normalises every
//!   entry to unit luminance (measured: the same sheet at ramp lightness 0.50
//!   and 0.74 differs from 0.62 by a median of 0 sRGB codes).
//! * **the numbers came from photographs and that does not make them
//!   computed.** Three Hubble press images measured in Oklab run mean chroma
//!   0.041–0.110 with p95 0.069–0.129, and in every one the warm end is the
//!   colourful one and the cool end a pale gas at about a third of its chroma.
//!   A person still looked at photographs and chose two colours.
//!
//! # The stretch is fitted to the code region, and it clips
//!
//! [`CodeStretch`] fits the hue ramp to the **claimed-code** region's own
//! 2nd–98th percentiles, because that is where §7.16.2 measured the ramp to
//! have work to do: globally stretched, claimed code occupies 19.8–25.6% of the
//! ramp between its own 5th and 95th percentiles, and against the code region's
//! own percentiles it occupies 55.0–81.1%. **It does not stop clipping** — a
//! 2nd-to-98th stretch clips 4% of the region it is fitted to by construction,
//! and 12.1–23.6% of the whole sky falls outside the code range and clips to the
//! ends. That loss is in the places where hue was measured to add 0.1–0.3% and
//! where brightness already carries entropy at `r = +0.99`, which is why
//! §7.16.2 calls the two channels complementary rather than compromised.

use crate::field::light::{srgb_to_linear, Rgb};
use palette::convert::FromColorUnclamped;

use super::tone::Field;

/// Lightness of the emission ramp, in Oklch (§7.16.5).
///
/// Inert on this plate by construction: [`HueRamp::new`] divides every entry by
/// its own luminance so that the emission's brightness is the *field* and the
/// ramp contributes only a direction in colour. What it still decides is which
/// colours the gamut mapper can reach at a given chroma.
pub(super) const RAMP_LIGHTNESS: f64 = 0.62;

/// Entries in the hue lookup table.
///
/// A LUT rather than a conversion per pixel, and murmuration's 512-entry sky LUT
/// is the precedent (§7.16.7): it is what keeps the gamut mapper's twelve-step
/// bisection off the inner loop, where it would run 2.44 M times a slab.
pub(super) const HUE_LUT_LEN: usize = 512;

/// Bisection steps for gamut mapping — `palette::convert`'s, which is the
/// normative mapper (§7.4.2): reduce chroma, never clip a channel.
const GAMUT_SEARCH_STEPS: u32 = 12;

/// Slack allowed on a channel before a colour counts as out of gamut.
const GAMUT_EPSILON: f64 = 1e-9;

/// The low and high percentiles the hue is stretched against (§7.16.2).
const STRETCH_LOW: f64 = 0.02;
const STRETCH_HIGH: f64 = 0.98;

/// One end of the emission ramp: an authored Oklch colour (§7.16.5).
#[derive(Debug, Clone, Copy)]
pub(super) struct RampEnd {
    pub(super) lightness: f64,
    /// Read by the tests as well as by the ramp, because §7.16.5 declares it and
    /// §11.8.1 rule 4 pins a declaration against the code that uses it.
    pub(super) chroma: f64,
    pub(super) hue: f64,
}

/// The two authored colours the ramp runs between.
#[derive(Debug, Clone, Copy)]
pub(super) struct Palette {
    /// The warm end — a rust, and the colourful one, as every reference
    /// photograph's warm end is.
    pub(super) low: RampEnd,
    /// The cool end — a pale gas at about a third of the warm end's chroma.
    pub(super) high: RampEnd,
}

impl Palette {
    /// The shipped ramp: a deep rust at the cold end, a pale cyan at the hot
    /// one (§7.16.5).
    ///
    /// The cool end is **172°** rather than the 197° of an earlier round, and
    /// the reason is the *middle* of the ramp rather than this end of it. This
    /// plate's chroma distribution is sharply peaked near neutral with a thin
    /// tail — `kernel32` reads p25/p50/p95 of 0.019/0.028/0.081 where the
    /// Pillars read 0.030/0.043/0.077 — and the *maximum* was 0.092 against the
    /// references' 0.154–0.171, so the top end never overshot and the middle
    /// undershot. At 163° apart the straight Oklab segment passes 0.010 from
    /// neutral; at 138° it passes 0.024, and the sheet's median chroma rises by
    /// a fifth to a half. It is still exactly two authored colours and one
    /// straight stretch, so §7.16.5 needs nothing new.
    pub(super) const SHIPPED: Palette = Palette {
        low: RampEnd {
            lightness: RAMP_LIGHTNESS,
            chroma: 0.132,
            hue: 34.0,
        },
        high: RampEnd {
            lightness: RAMP_LIGHTNESS,
            chroma: 0.045,
            hue: 172.0,
        },
    };
}

/// The hue stretch, fitted to the claimed-code region (§7.16.2).
#[derive(Debug, Clone, Copy)]
pub(super) struct CodeStretch {
    low: f64,
    high: f64,
    /// Share of the code region that clips — 4% by construction *while the ramp
    /// is fitted to that region*, and a share of the region either way.
    pub(super) code_clipped: f64,
    /// Share of the whole sky that clips, which is the cost §7.16.2 states.
    pub(super) sky_clipped: f64,
    /// How much of the ramp the code region occupies between its own 5th and
    /// 95th percentiles — the number the fit exists to raise. **The region's
    /// percentiles against the fit's endpoints**, so that it is §7.16.2's
    /// quantity at either fit rather than only at the one that ships; see
    /// [`CodeStretch::fit`].
    pub(super) code_occupancy: f64,
}

impl CodeStretch {
    /// Fit the stretch to this subject's own claimed-code entropy distribution.
    ///
    /// With no claimed code at all — a stripped subject whose functions are all
    /// prologue-scanned, or a sidecar whose class map has no `Code` run — the
    /// region, and with it the fit, falls back to the whole sky rather than to a
    /// constant (so the three statistics are then about the sky), because a
    /// degenerate fit is answered rather than diagnosed (§9.6) and the sky is
    /// the population the ramp would otherwise be fitted to nothing at all.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    pub(super) fn fit(field: &Field) -> Self {
        let order = |left: &f32, right: &f32| {
            left.partial_cmp(right)
                .unwrap_or(core::cmp::Ordering::Equal)
        };
        // §7.16.2's **region**: every window the class map calls `Code`, sorted.
        // All three of this struct's statistics are about *this* population, and
        // which population the ramp is **fitted** to is a second question, four
        // lines down.
        let mut region: Vec<f32> = field
            .entropy
            .iter()
            .zip(&field.claimed_code)
            .filter(|(_, is_code)| **is_code)
            .map(|(value, _)| *value)
            .collect();
        if region.is_empty() {
            region = field.entropy.clone();
        }
        region.sort_by(order);
        let percentile = |values: &[f32], share: f64| -> f64 {
            let position = share * (values.len() - 1) as f64;
            let index = (position.round() as usize).min(values.len() - 1);
            f64::from(values[index])
        };
        // **The two questions were one expression, and that is why the statistic
        // could not see its own claim.** `pick` read whichever population had
        // been *fitted*, so `code_occupancy` was that population's own 5th-to-95th
        // spread over its own 2nd-to-98th endpoints — a shape ratio of one
        // distribution, and therefore very nearly the same number at every fit.
        // §7.16.2 states this quantity at two fits — claimed code occupies
        // 20.1 / 25.6 / 19.8% of a globally stretched ramp and 69.4 / 55.0 / 81.1%
        // of one fitted to the region — and a statistic that moves its own
        // denominator with its numerator cannot tell those apart. Measured: with
        // the fit widened to the whole sky, `the_hue_stretch_is_fitted_to_the_\
        // claimed_code_region` stayed green on both its subjects (`E4`,
        // `PASSED (bad)` twice, the second time against a fixture built for it),
        // which is §11.8.1 rule 1's instrument clause. The endpoints are the
        // fit's; the percentiles are the region's; on every input this plate can
        // be handed the two populations are the same vector, so nothing this
        // reports moves — the difference is only visible when the fit is changed,
        // which is exactly when it should be.
        let (mut low, mut high) = (
            percentile(&region, STRETCH_LOW),
            percentile(&region, STRETCH_HIGH),
        );
        if high - low < 1.0 {
            low = 0.0;
            high = 4_096.0;
        }
        let clipped = |values: &[f32]| -> f64 {
            let outside = values
                .iter()
                .filter(|value| f64::from(**value) < low || f64::from(**value) > high)
                .count();
            outside as f64 / values.len().max(1) as f64
        };
        let occupancy = ((percentile(&region, 0.95) - percentile(&region, 0.05)) / (high - low))
            .clamp(0.0, 1.0);
        CodeStretch {
            low,
            high,
            code_clipped: clipped(&region),
            sky_clipped: clipped(&field.entropy),
            code_occupancy: occupancy,
        }
    }

    /// Where a window entropy lands on the ramp, in `[0, 1]`.
    pub(super) fn position(&self, quantum: f64) -> f64 {
        ((quantum - self.low) / (self.high - self.low)).clamp(0.0, 1.0)
    }
}

/// The ramp as linear-light RGB, gamut-mapped by chroma reduction exactly as
/// `palette::convert` maps a colour — never a channel clamp, because clamping
/// shifts the hue and hue is the channel this plate is about.
#[derive(Debug, Clone)]
pub(super) struct HueRamp {
    lut: Vec<Rgb>,
    realised: Vec<f64>,
}

impl HueRamp {
    /// Build the LUT: interpolate **straight through Oklab** between the two
    /// authored ends, gamut-map, and normalise every entry to unit luminance.
    ///
    /// The straight segment rather than the constant-chroma hue arc is round 2's
    /// repair and it is not cosmetic: an arc between two nearly opposite hues
    /// runs through a saturated yellow and a saturated green, so the middle of
    /// the ramp is as colourful as its ends and the render reads as an oil slick
    /// rather than as a sky. §7.16.5's own words are "two chosen colours and a
    /// stretch between them", and a straight Oklab segment is exactly that.
    ///
    /// The unit-luminance normalisation is what makes §7.16.4's star row
    /// provable: a tinted star and a white star of the same rank have
    /// bit-identical luminance, so the tint cannot move a magnitude.
    #[allow(clippy::cast_precision_loss)]
    pub(super) fn new(palette: Palette) -> Self {
        let radians = core::f64::consts::PI / 180.0;
        let (a_low, b_low) = (
            palette.low.chroma * libm::cos(palette.low.hue * radians),
            palette.low.chroma * libm::sin(palette.low.hue * radians),
        );
        let (a_high, b_high) = (
            palette.high.chroma * libm::cos(palette.high.hue * radians),
            palette.high.chroma * libm::sin(palette.high.hue * radians),
        );
        let mut lut = Vec::with_capacity(HUE_LUT_LEN);
        let mut realised = Vec::with_capacity(HUE_LUT_LEN);
        for index in 0..HUE_LUT_LEN {
            let position = index as f64 / (HUE_LUT_LEN - 1) as f64;
            let lightness =
                palette.low.lightness + (palette.high.lightness - palette.low.lightness) * position;
            let a = a_low + (a_high - a_low) * position;
            let b = b_low + (b_high - b_low) * position;
            let chroma = (a * a + b * b).sqrt();
            let hue = libm::atan2(b, a) / radians;
            let (rgb, scale) = gamut_mapped(lightness, chroma, hue);
            let luma = rgb.luma().max(1e-6);
            lut.push(rgb.scale(1.0 / luma));
            realised.push(chroma * scale);
        }
        HueRamp { lut, realised }
    }

    /// The ramp at a position in `[0, 1]`.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    pub(super) fn at(&self, position: f64) -> Rgb {
        let scaled = position.clamp(0.0, 1.0) * (HUE_LUT_LEN - 1) as f64;
        let index = (scaled as usize).min(HUE_LUT_LEN - 1);
        self.lut[index]
    }

    /// The chroma actually realised at the warm end, at the ramp's **thinnest**
    /// point, and at the cool end.
    ///
    /// The minimum rather than the midpoint, because with two ends of different
    /// chroma the straight Oklab segment no longer passes closest to neutral at
    /// the middle, and the number this reports is meant to be the one that says
    /// how near-neutral the ramp's crossing is.
    pub(super) fn realised_chroma(&self) -> (f64, f64, f64) {
        let least = self
            .realised
            .iter()
            .copied()
            .fold(f64::MAX, |best, value| best.min(value));
        (self.realised[0], least, self.realised[HUE_LUT_LEN - 1])
    }
}

/// One Oklch colour as linear-light sRGB, with the chroma scale the gamut
/// mapper had to apply to get it there (§7.4.2's normative mapper).
fn gamut_mapped(lightness: f64, chroma: f64, hue: f64) -> (Rgb, f64) {
    let srgb_of = |scale: f64| -> palette::Srgb<f64> {
        palette::Srgb::from_color_unclamped(palette::Oklch::new(lightness, chroma * scale, hue))
    };
    let in_gamut = |rgb: &palette::Srgb<f64>| -> bool {
        let range = -GAMUT_EPSILON..=(1.0 + GAMUT_EPSILON);
        range.contains(&rgb.red) && range.contains(&rgb.green) && range.contains(&rgb.blue)
    };
    let direct = srgb_of(1.0);
    let (rgb, scale) = if in_gamut(&direct) {
        (direct, 1.0)
    } else {
        let mut lo = 0.0_f64;
        let mut hi = 1.0_f64;
        for _ in 0..GAMUT_SEARCH_STEPS {
            let mid = 0.5 * (lo + hi);
            if in_gamut(&srgb_of(mid)) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        (srgb_of(lo), lo)
    };
    (
        Rgb::new(
            srgb_to_linear(rgb.red),
            srgb_to_linear(rgb.green),
            srgb_to_linear(rgb.blue),
        ),
        scale,
    )
}
