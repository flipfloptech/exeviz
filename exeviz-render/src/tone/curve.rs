//! Compression and shadow/highlight curves (design §7.2.6).
//!
//! Everything here maps an already-pivoted value (§[`pivot`](super::pivot) —
//! divide by the percentile first) into `[0, 1]`. They are monotone by
//! construction, which is the property that makes them honest: **a brighter
//! sample is never drawn darker**, so a tone curve rearranges emphasis and
//! never rearranges the data.
//!
//! Three prototypes solved the same problem; the third solution was the good
//! one, and this is it. The families:
//!
//! * [`asinh`] — linear near zero, logarithmic far from it, and the standard
//!   answer for a field with a physical zero in it. Unlike a log it needs no
//!   epsilon and unlike a power it does not crush the toe.
//! * [`log1p`] — the same shape with a harder shoulder, where a plate wants
//!   the highlights flatter.
//! * [`gamma`] — a plain power, for a plate whose field has no decades in it
//!   and wants only emphasis. §7.4.3's entropy ramp weight is this curve at
//!   exponent 1.6.
//! * [`shoulder`] — `1 − e^(−t/s)`, the highlight roll-off. Nothing ever
//!   reaches exactly 1, which is what stops a saturated core from clipping to
//!   a flat white disc.
//! * [`lift`] — the shadow half: a fixed floor blended in, so the darkest
//!   region is paper or sky rather than a hole.
//! * [`local_contrast`] — the per-pixel pivot from a blurred copy of the
//!   field, which is what turns one global exposure into a local one. This is
//!   the "two-radius blur" shape the tapestry's own recombination has;
//!   [`box_blur`] is its separable kernel.
//!
//! Every transcendental goes through `libm` (§10.11).

/// `asinh(a·v) / asinh(a)` — compression about a unit pivot.
///
/// `a` is the compression strength: 1 is nearly linear, 100 is nearly
/// logarithmic. `a <= 0` is the identity rather than a division by zero.
#[must_use]
pub fn asinh(value: f64, strength: f64) -> f64 {
    let denominator = libm::asinh(strength);
    if !denominator.is_finite() || denominator == 0.0 {
        return value;
    }
    libm::asinh(strength * value) / denominator
}

/// `log1p(a·v) / log1p(a)` — the same shape with a harder shoulder.
#[must_use]
pub fn log1p(value: f64, strength: f64) -> f64 {
    let denominator = libm::log1p(strength);
    if !denominator.is_finite() || denominator == 0.0 {
        return value;
    }
    libm::log1p(strength * value.max(-0.999_999)) / denominator
}

/// `v^γ` on a non-negative value — emphasis without compression.
///
/// §7.4.3's entropy ramp weight is `gamma(e_q / 4096, 1.6)`, and the caveat
/// that section records applies to every consumer: on real material the
/// unstretched input uses the middle third of the curve, so a plate that wants
/// the full range standardises against its own distribution first
/// (§[`standardize`](super::standardize)).
#[must_use]
pub fn gamma(value: f64, exponent: f64) -> f64 {
    libm::pow(value.max(0.0), exponent)
}

/// `1 − e^(−t/s)` — the highlight shoulder.
///
/// Asymptotic to 1, so a saturated core keeps its gradient instead of clipping
/// to a flat disc. `s <= 0` is the identity.
#[must_use]
pub fn shoulder(value: f64, softness: f64) -> f64 {
    if softness.is_nan() || softness <= 0.0 {
        return value;
    }
    1.0 - libm::exp(-value / softness)
}

/// Blend a floor into the shadows: `floor + (1 − floor)·t`.
///
/// The darkest region of a plate is paper, sky or unexposed ground — a
/// *material*, not the absence of one — and a plate that lets its shadows go
/// to zero has drawn a hole in the page.
#[must_use]
pub fn lift(value: f64, floor: f64) -> f64 {
    let floor = if floor.is_finite() {
        floor.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let value = if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    };
    floor + (1.0 - floor) * value
}

/// A per-pixel pivot from a blurred copy of the field.
///
/// `pivot · (envelope/pivot)^strength`: at `strength = 0` this is the global
/// pivot and at 1 it is fully local (each region exposed for itself). The
/// intermediate values are what let a dark region resolve without the bright
/// one blowing out — and unlike a straight division by the envelope it cannot
/// invert the image, because the exponent is bounded.
#[must_use]
pub fn local_contrast(pivot: f64, envelope: f64, strength: f64) -> f64 {
    if strength <= 0.0 || pivot <= 0.0 {
        return pivot;
    }
    let ratio = (envelope / pivot).max(1e-6);
    pivot * libm::pow(ratio, strength)
}

/// Three passes of a separable box blur — close enough to a Gaussian, and
/// linear in the pixel count.
///
/// Three passes rather than a real Gaussian because the error is invisible at
/// the radii a tone envelope uses and the cost is a constant per pixel. Edges
/// are handled by shrinking the window rather than by clamping or wrapping:
/// clamping brightens a dark border and wrapping is a lie about the frame.
///
/// A radius of 0 is the identity. Returns a new buffer; the caller keeps the
/// original because a tone chain needs both.
#[must_use]
pub fn box_blur(source: &[f32], width: usize, height: usize, radius: usize) -> Vec<f32> {
    let mut buffer = source.to_vec();
    if radius == 0 || width == 0 || height == 0 || source.len() < width * height {
        return buffer;
    }
    let mut scratch = vec![0.0_f32; width * height];
    for _ in 0..3 {
        for y in 0..height {
            let row = y * width;
            let mut accumulator = 0.0_f32;
            let mut count = 0.0_f32;
            for x in 0..radius.min(width) {
                accumulator += buffer[row + x];
                count += 1.0;
            }
            for x in 0..width {
                if x + radius < width {
                    accumulator += buffer[row + x + radius];
                    count += 1.0;
                }
                if x > radius {
                    accumulator -= buffer[row + x - radius - 1];
                    count -= 1.0;
                }
                scratch[row + x] = accumulator / count.max(1.0);
            }
        }
        for x in 0..width {
            let mut accumulator = 0.0_f32;
            let mut count = 0.0_f32;
            for y in 0..radius.min(height) {
                accumulator += scratch[y * width + x];
                count += 1.0;
            }
            for y in 0..height {
                if y + radius < height {
                    accumulator += scratch[(y + radius) * width + x];
                    count += 1.0;
                }
                if y > radius {
                    accumulator -= scratch[(y - radius - 1) * width + x];
                    count -= 1.0;
                }
                buffer[y * width + x] = accumulator / count.max(1.0);
            }
        }
    }
    buffer
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_curve_is_monotone_and_fixes_its_ends() {
        // The property that makes a tone curve honest: a brighter sample is
        // never drawn darker.
        for &(name, curve) in &[
            ("asinh", &(|v: f64| asinh(v, 12.0)) as &dyn Fn(f64) -> f64),
            ("log1p", &(|v: f64| log1p(v, 12.0))),
            ("gamma", &(|v: f64| gamma(v, 1.6))),
            ("shoulder", &(|v: f64| shoulder(v, 0.4))),
            ("lift", &(|v: f64| lift(v, 0.08))),
        ] {
            let mut previous = f64::MIN;
            for step in 0..=1_000 {
                let value = f64::from(step) / 1_000.0;
                let mapped = curve(value);
                assert!(mapped >= previous, "{name} dips at {value}");
                assert!(mapped.is_finite(), "{name} is not finite at {value}");
                previous = mapped;
            }
        }
        assert_eq!(asinh(0.0, 12.0).to_bits(), 0.0_f64.to_bits());
        assert!((asinh(1.0, 12.0) - 1.0).abs() < 1e-12);
        assert_eq!(log1p(0.0, 12.0).to_bits(), 0.0_f64.to_bits());
        assert!((log1p(1.0, 12.0) - 1.0).abs() < 1e-12);
        assert_eq!(gamma(0.0, 1.6).to_bits(), 0.0_f64.to_bits());
        assert!((gamma(1.0, 1.6) - 1.0).abs() < 1e-15);
        assert_eq!(shoulder(0.0, 0.4).to_bits(), 0.0_f64.to_bits());
        assert_eq!(lift(0.0, 0.08).to_bits(), 0.08_f64.to_bits());
        assert!((lift(1.0, 0.08) - 1.0).abs() < 1e-15);
    }

    /// Committed vectors — the numbers three plates' tone chains will be
    /// moved onto.
    #[test]
    fn the_curves_match_their_committed_vectors() {
        let vectors: [(&str, f64, f64); 9] = [
            ("asinh(0.1, 12)", asinh(0.1, 12.0), 0.319_509_965_085_758_7),
            ("asinh(0.5, 12)", asinh(0.5, 12.0), 0.783_631_443_525_120_2),
            ("log1p(0.1, 12)", log1p(0.1, 12.0), 0.307_396_852_912_755_3),
            ("gamma(0.5, 1.6)", gamma(0.5, 1.6), 0.329_876_977_693_223_55),
            (
                "gamma(0.25, 1.6)",
                gamma(0.25, 1.6),
                0.108_818_820_412_015_5,
            ),
            (
                "shoulder(0.5, 0.4)",
                shoulder(0.5, 0.4),
                0.713_495_203_139_809_9,
            ),
            ("lift(0.5, 0.08)", lift(0.5, 0.08), 0.54),
            (
                "local_contrast(1, 4, 0.5)",
                local_contrast(1.0, 4.0, 0.5),
                2.0,
            ),
            (
                // 2 × (0.25)^0.25 = √2, exactly — the curve's own arithmetic,
                // named by the constant rather than by a decimal expansion.
                "local_contrast(2, 0.5, 0.25)",
                local_contrast(2.0, 0.5, 0.25),
                core::f64::consts::SQRT_2,
            ),
        ];
        for (name, got, want) in vectors {
            assert!(
                (got - want).abs() < 1e-15,
                "{name}: got {got:?}, committed {want:?}"
            );
        }
    }

    #[test]
    fn asinh_is_linear_near_zero_and_logarithmic_far_from_it() {
        // The property that makes it the right curve for a field with a
        // physical zero: the toe is a straight line.
        let a = 4_000.0;
        let small = asinh(1e-6, a) / 1e-6;
        let smaller = asinh(1e-7, a) / 1e-7;
        assert!(
            (small - smaller).abs() / smaller < 1e-3,
            "the toe is not linear: {small} vs {smaller}"
        );
        // …and a decade at the top costs a fixed additive step, as a log does.
        let top = asinh(1.0, a) - asinh(0.1, a);
        let next = asinh(0.1, a) - asinh(0.01, a);
        assert!(
            (top - next).abs() < 0.02,
            "the shoulder is not logarithmic: {top} vs {next}"
        );
    }

    #[test]
    fn degenerate_parameters_are_the_identity_rather_than_a_nan() {
        let same = |got: f64, want: f64| assert_eq!(got.to_bits(), want.to_bits());
        same(asinh(0.5, 0.0), 0.5);
        same(log1p(0.5, 0.0), 0.5);
        same(shoulder(0.5, 0.0), 0.5);
        same(shoulder(0.5, -1.0), 0.5);
        same(local_contrast(1.5, 3.0, 0.0), 1.5);
        same(local_contrast(0.0, 3.0, 0.5), 0.0);
        same(gamma(-1.0, 1.6), 0.0);
        assert!(lift(f64::NAN, 0.1).is_finite());
        assert!(
            asinh(0.5, f64::NAN).is_finite() || asinh(0.5, f64::NAN).to_bits() == 0.5_f64.to_bits()
        );
    }

    #[test]
    fn the_blur_conserves_mean_and_flattens_an_impulse() {
        let (width, height) = (33, 33);
        let mut field = vec![0.0_f32; width * height];
        field[16 * width + 16] = 100.0;
        let blurred = box_blur(&field, width, height, 4);
        // The impulse spreads: the peak drops and the neighbourhood rises.
        assert!(blurred[16 * width + 16] < 10.0);
        assert!(blurred[16 * width + 18] > 0.0);
        // The sliding window is an f32 running sum, so a zero region can end
        // a hair below zero after three passes; the drift is bounded by the
        // impulse's own magnitude times f32 epsilon and is not a sign change
        // anything can see.
        assert!(
            blurred.iter().all(|value| *value >= -1e-4),
            "blur drifted negative: {:?}",
            blurred.iter().copied().fold(f32::MAX, f32::min)
        );
        // A flat field is unchanged, edges included — which is the property
        // the shrinking window buys and a clamped one does not.
        let flat = vec![7.5_f32; width * height];
        for value in box_blur(&flat, width, height, 5) {
            assert!((value - 7.5).abs() < 1e-3, "the edge moved: {value}");
        }
        // Radius zero and degenerate shapes are the identity.
        assert_eq!(box_blur(&field, width, height, 0), field);
        assert_eq!(box_blur(&field, 0, 0, 3), field);
        assert_eq!(box_blur(&[1.0, 2.0], 8, 8, 3), vec![1.0, 2.0]);
    }

    #[test]
    fn a_two_radius_recombination_sharpens_without_restoring_the_noise() {
        // The tapestry's own shape: an unsharp mask taken between two blur
        // radii rather than against the raw signal, so local acutance comes
        // back and salt-and-pepper does not.
        let (width, height) = (64, 64);
        let mut field = vec![0.0_f32; width * height];
        for y in 0..height {
            for x in 0..width {
                // A soft ramp plus one-pixel noise.
                #[allow(clippy::cast_precision_loss)]
                let ramp = x as f32 / width as f32;
                let speck = if (x * 7 + y * 13) % 11 == 0 { 0.4 } else { 0.0 };
                field[y * width + x] = ramp + speck;
            }
        }
        let soft = box_blur(&field, width, height, 2);
        let mid = box_blur(&field, width, height, 7);
        let recombined: Vec<f32> = (0..field.len())
            .map(|index| soft[index] + 0.55 * (soft[index] - mid[index]))
            .collect();
        let speck_energy = |values: &[f32]| -> f64 {
            values
                .windows(2)
                .map(|pair| f64::from((pair[1] - pair[0]).abs()))
                .sum()
        };
        assert!(
            speck_energy(&recombined) < 0.5 * speck_energy(&field),
            "the recombination did not suppress the one-pixel band"
        );
        assert!(
            speck_energy(&recombined) > speck_energy(&soft),
            "…and it did not restore any acutance either"
        );
    }
}
