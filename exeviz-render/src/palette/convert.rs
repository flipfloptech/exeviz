//! Oklch → sRGB, through `palette` 0.7 on pure-Rust `libm` (design §7.4.2,
//! §10.11).
//!
//! Two things happen here and both are determinism-relevant.
//!
//! **The conversion itself.** `palette` is built `default-features = false,
//! features = ["libm"]`, which is the only form in which its `cbrt`/`powf`
//! implementations compile (they are gated `#[cfg(all(not(feature = "std"),
//! feature = "libm"))]`). With that form, the Oklab cube roots and the sRGB
//! transfer function run on the same pure-Rust libm exeviz calls directly, so
//! a glibc update — or the musl runner — cannot move a pixel. A CI probe
//! asserts the resolved feature set, because clippy cannot see inside a
//! dependency.
//!
//! **Gamut mapping.** An Oklch anchor plus a ±6° hue nudge plus a ±0.01 C
//! perturbation can land outside sRGB. Clamping the channels there would shift
//! the hue unpredictably, so out-of-gamut colors instead have their *chroma*
//! reduced, by a **fixed-step** bisection (§10 mechanism 4: no
//! converge-until-epsilon loop). In-gamut colors — which every anchor in
//! [`super::families`] is — take a single conversion and skip the search
//! entirely, so the common path costs one conversion per color.

use palette::convert::FromColorUnclamped;
use palette::Srgb;

use super::Oklch;

/// Bisection steps used to pull an out-of-gamut color back into sRGB.
///
/// Fixed, not adaptive: 12 halvings resolve the chroma scale to 1/4096, which
/// is far below one 8-bit code, and the count is part of the output's
/// definition rather than a tuning knob.
pub const GAMUT_SEARCH_STEPS: u32 = 12;

/// Slack allowed on a channel before a color counts as out of gamut.
///
/// The transforms are floating point; a color that lands on 1.0 + 3e-16 is in
/// gamut and quantizes to 255 either way. The tolerance keeps the bisection
/// for colors that are genuinely outside.
const GAMUT_EPSILON: f64 = 1e-9;

/// sRGB bytes for an Oklch color, gamut-mapped by chroma reduction.
pub(super) fn to_srgb8(color: Oklch) -> [u8; 3] {
    let rgb = srgb_of(color);
    if in_gamut(rgb) {
        return quantize(rgb);
    }

    // Largest chroma scale in [0, 1] that stays inside sRGB. `lo` is always
    // in gamut (chroma 0 is a grey, and greys are in gamut for L in [0, 1]),
    // `hi` never is.
    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    for _ in 0..GAMUT_SEARCH_STEPS {
        let mid = 0.5 * (lo + hi);
        if in_gamut(srgb_of(color.scale_chroma(mid))) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    quantize(srgb_of(color.scale_chroma(lo)))
}

/// One conversion, with the inputs sanitized so a hand-edited or arithmetic
/// extreme cannot produce a NaN.
///
/// **Unclamped on purpose.** `palette`'s `FromColor` is defined as
/// `from_color_unclamped(..).clamp()`, so it would hand back an already
/// per-channel-clipped color and the gamut test below could never fail — the
/// chroma reduction would be dead code and every out-of-gamut anchor would
/// silently take the hue shift clipping gives it. `FromColorUnclamped` is what
/// lets this module *see* that a color left sRGB.
fn srgb_of(color: Oklch) -> Srgb<f64> {
    let oklch = palette::Oklch::new(
        clamp_finite(color.l, 0.0, 1.0),
        clamp_finite(color.chroma, 0.0, 1.0),
        super::wrap_degrees(if color.hue_deg.is_finite() {
            color.hue_deg
        } else {
            0.0
        }),
    );
    Srgb::from_color_unclamped(oklch)
}

fn clamp_finite(value: f64, low: f64, high: f64) -> f64 {
    if value.is_finite() {
        value.clamp(low, high)
    } else {
        low
    }
}

/// Does this color fit inside sRGB with no gamut mapping at all?
///
/// The same conversion and the same tolerance [`to_srgb8`] uses, exposed so
/// the family tables can be *held* to it (§7.4.2): an anchor that needs
/// mapping is drawn desaturated, and the print proof that signs the numbers
/// off (Resolved Question 2) would be signing numbers nobody will see.
#[cfg(test)]
pub(crate) fn is_in_gamut(color: Oklch) -> bool {
    in_gamut(srgb_of(color))
}

fn in_gamut(rgb: Srgb<f64>) -> bool {
    let range = -GAMUT_EPSILON..=(1.0 + GAMUT_EPSILON);
    range.contains(&rgb.red) && range.contains(&rgb.green) && range.contains(&rgb.blue)
}

fn quantize(rgb: Srgb<f64>) -> [u8; 3] {
    [
        quantize_u8(rgb.red),
        quantize_u8(rgb.green),
        quantize_u8(rgb.blue),
    ]
}

/// A `[0, 1]` component as a byte: `round(x × 255)`, done with exact
/// arithmetic and a saturating cast rather than `round()`.
#[must_use]
pub(super) fn quantize_u8(value: f64) -> u8 {
    if !value.is_finite() {
        return 0;
    }
    let scaled = value.clamp(0.0, 1.0) * 255.0 + 0.5;
    // `as` on a float is a saturating cast in Rust, and the value is already
    // clamped to [0.5, 255.5], so this truncation is exactly round-half-up.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    {
        scaled as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutrals_convert_to_greys() {
        let black = Oklch::new(0.0, 0.0, 0.0).to_srgb8();
        assert_eq!(black, [0, 0, 0]);
        let white = Oklch::new(1.0, 0.0, 0.0).to_srgb8();
        assert_eq!(white, [255, 255, 255]);
        let mid = Oklch::new(0.5, 0.0, 210.0).to_srgb8();
        assert_eq!(mid[0], mid[1]);
        assert_eq!(mid[1], mid[2]);
    }

    #[test]
    fn conversion_is_reproducible() {
        let color = Oklch::new(0.71, 0.13, 168.0);
        assert_eq!(color.to_srgb8(), color.to_srgb8());
    }

    #[test]
    fn known_colors_land_where_oklch_says_they_should() {
        // sRGB red is Oklch(0.6280, 0.2577, 29.23°) — the canonical worked
        // example from the Oklab write-up. A round trip through our converter
        // must land back on pure red within a code or two.
        let red = Oklch::new(0.6280, 0.2577, 29.23).to_srgb8();
        assert!(red[0] > 250, "expected saturated red, got {red:?}");
        assert!(
            red[1] < 8 && red[2] < 8,
            "expected saturated red, got {red:?}"
        );
    }

    /// The Oklch hue and lightness an sRGB triple reads back as.
    fn read_back(rgb: [u8; 3]) -> (f64, f64) {
        use palette::FromColor;
        let srgb = Srgb::new(rgb[0], rgb[1], rgb[2]).into_format::<f64>();
        let oklch = palette::Oklch::<f64>::from_color(srgb);
        (
            oklch.l,
            super::super::wrap_degrees(oklch.hue.into_degrees()),
        )
    }

    #[test]
    fn out_of_gamut_chroma_is_reduced_not_clipped() {
        // Per-channel clipping trades hue for saturation — an over-saturated
        // magenta clips to something visibly bluer. Chroma reduction spends
        // saturation and keeps the hue and lightness, which is what an
        // art-directed palette needs when a ±6° nudge pushes an anchor out.
        for (lightness, hue) in [(0.75_f64, 150.0_f64), (0.55, 330.0), (0.62, 30.0)] {
            let absurd = Oklch::new(lightness, 0.9, hue);
            let mapped = absurd.to_srgb8();
            let (read_l, read_hue) = read_back(mapped);
            let hue_error = super::super::signed_hue_delta(hue, read_hue).abs();
            assert!(
                hue_error < 4.0,
                "hue moved {hue_error}° mapping Oklch({lightness}, 0.9, {hue}) -> {mapped:?}"
            );
            assert!(
                (read_l - lightness).abs() < 0.02,
                "lightness moved {} mapping to {mapped:?}",
                read_l - lightness
            );
            // And the result is stable, which is what determinism needs.
            assert_eq!(mapped, absurd.to_srgb8());
        }
    }

    #[test]
    fn the_gamut_search_is_actually_reachable() {
        // If `FromColor` (which clamps) were used instead of
        // `FromColorUnclamped`, `in_gamut` would always be true and the
        // reduction below would be dead code that no test could catch.
        let absurd = palette::Oklch::new(0.75_f64, 0.9, 150.0);
        let raw: Srgb<f64> = Srgb::from_color_unclamped(absurd);
        assert!(
            !in_gamut(raw),
            "expected an out-of-gamut conversion, got {raw:?}"
        );
        // Reducing chroma alone brings it back.
        let tame: Srgb<f64> =
            Srgb::from_color_unclamped(palette::Oklch::new(0.75_f64, 0.05, 150.0));
        assert!(in_gamut(tame));
    }

    #[test]
    fn hostile_values_do_not_panic() {
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -5.0, 12.0] {
            let _ = Oklch::new(value, value, value).to_srgb8();
            let _ = Oklch::new(0.5, 0.1, value).to_color_alpha(value);
        }
    }

    #[test]
    fn quantization_rounds_half_up_and_saturates() {
        assert_eq!(quantize_u8(0.0), 0);
        assert_eq!(quantize_u8(1.0), 255);
        assert_eq!(quantize_u8(-3.0), 0);
        assert_eq!(quantize_u8(7.0), 255);
        assert_eq!(quantize_u8(f64::NAN), 0);
        assert_eq!(quantize_u8(0.5), 128);
        assert_eq!(quantize_u8(1.0 / 255.0), 1);
    }
}
