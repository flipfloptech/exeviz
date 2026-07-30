//! Beer–Lambert accumulation (design §7.2.6).
//!
//! An additive density buffer ([`field::ink::Coverage`](crate::field::ink))
//! answers "how much ink is here"; this answers "how dark does that look".
//!
//! `α = 1 − e^(−k·d)`, the transmittance of an absorbing medium of thickness
//! `d`. It is the right law rather than a chosen one, and it earns its place
//! by what it does at the two ends: the core **saturates** — doubling the ink
//! in an already-black region changes nothing, as it must — while the fringe
//! stays linear, so individual marks remain resolvable where they are sparse.
//! A plain `min(1, d)` gets neither end right: it clips the core to a flat
//! silhouette and it makes the fringe too dark.
//!
//! Depth ordering is the caller's: a plate that composites front-to-back
//! passes each slab in turn, and the accumulated alpha is correct because
//! absorption composes multiplicatively — which is the other reason to use the
//! physical law.

/// Absorbed opacity for a density: `1 − e^(−k·d)`.
///
/// `k` is the absorption per unit density, the plate's own constant. A
/// non-positive or non-finite density is fully transparent, never a NaN
/// propagated into a pixel.
#[must_use]
pub fn opacity(density: f64, absorption: f64) -> f64 {
    if !density.is_finite() || density <= 0.0 || !absorption.is_finite() || absorption <= 0.0 {
        return 0.0;
    }
    1.0 - libm::exp(-absorption * density)
}

/// Lay one absorbing slab of `ink` over `background`, in whatever colour space
/// the caller is working in.
///
/// Linear light is the space to do it in — see
/// [`field::light`](crate::field::light) — because absorption is a physical
/// process and physics happens in linear light.
#[must_use]
pub fn over(background: [f32; 3], ink: [f32; 3], density: f64, absorption: f64) -> [f32; 3] {
    #[allow(clippy::cast_possible_truncation)]
    let alpha = opacity(density, absorption) as f32;
    if alpha <= 0.0 {
        return background;
    }
    [
        background[0] * (1.0 - alpha) + ink[0] * alpha,
        background[1] * (1.0 - alpha) + ink[1] * alpha,
        background[2] * (1.0 - alpha) + ink[2] * alpha,
    ]
}

/// Composite a whole density buffer of one ink colour over a row-major
/// linear-light image.
///
/// The slab form: a plate with depth slabs calls this once per slab, far to
/// near. Zero-density samples are skipped, which is most of them in the plate
/// this came from — a flock is mostly sky.
pub fn composite(image: &mut [[f32; 3]], density: &[f32], ink: [f32; 3], absorption: f64) {
    for (pixel, sample) in image.iter_mut().zip(density.iter()) {
        if *sample <= 0.0 || !sample.is_finite() {
            continue;
        }
        *pixel = over(*pixel, ink, f64::from(*sample), absorption);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_law_saturates_at_the_core_and_stays_linear_at_the_fringe() {
        let k = 2.0;
        // Fringe: α ≈ k·d for small d, so doubling the ink doubles the mark.
        let thin = opacity(0.001, k);
        assert!((thin - 0.002).abs() < 1e-5, "fringe α {thin}");
        assert!((opacity(0.002, k) / thin - 2.0).abs() < 1e-2);
        // Core: doubling a saturated density changes nothing visible.
        let core = opacity(8.0, k);
        let twice = opacity(16.0, k);
        assert!(core > 0.999_999);
        assert!(twice - core < 1e-6, "the core is not saturated");
        // …and it never reaches or exceeds 1, so a core keeps its gradient.
        assert!(opacity(1e6, k) <= 1.0);
    }

    /// Committed vectors.
    #[test]
    fn opacity_matches_its_committed_vector() {
        for (density, absorption, want) in [
            (0.5_f64, 1.0_f64, 0.393_469_340_287_366_6),
            (1.0, 1.0, 0.632_120_558_828_557_7),
            (0.25, 3.2, 0.550_671_035_882_778_4),
            (2.0, 0.35, 0.503_414_696_208_590_5),
        ] {
            let got = opacity(density, absorption);
            assert!(
                (got - want).abs() < 1e-15,
                "opacity({density}, {absorption}) = {got:?}, committed {want:?}"
            );
        }
    }

    #[test]
    fn slabs_compose_multiplicatively() {
        // Two slabs of density d over the same pixel must equal one slab of
        // 2d: that is what makes a depth-ordered composite correct.
        let k = 1.7;
        let background = [1.0_f32, 1.0, 1.0];
        let ink = [0.0_f32, 0.0, 0.0];
        let twice = over(over(background, ink, 0.6, k), ink, 0.6, k);
        let once = over(background, ink, 1.2, k);
        assert!(
            (twice[0] - once[0]).abs() < 1e-6,
            "two slabs {twice:?} against one {once:?}"
        );
    }

    #[test]
    fn compositing_skips_empty_samples_and_refuses_hostile_ones() {
        let mut image = vec![[1.0_f32, 1.0, 1.0]; 4];
        let density = [0.0_f32, f32::NAN, -1.0, 1.0];
        composite(&mut image, &density, [0.0, 0.0, 0.0], 2.0);
        let untouched = |pixel: [f32; 3]| pixel.iter().all(|c| c.to_bits() == 1.0_f32.to_bits());
        assert!(untouched(image[0]));
        assert!(untouched(image[1]));
        assert!(untouched(image[2]));
        assert!(image[3][0] < 0.2, "the real sample did darken");

        assert_eq!(opacity(f64::NAN, 1.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(opacity(1.0, f64::NAN).to_bits(), 0.0_f64.to_bits());
        assert_eq!(opacity(1.0, 0.0).to_bits(), 0.0_f64.to_bits());
        assert!(over([0.5; 3], [0.0; 3], 0.0, 1.0)
            .iter()
            .all(|c| c.to_bits() == 0.5_f32.to_bits()));
        // A shorter density buffer composites what it has rather than panicking.
        let mut short = vec![[1.0_f32; 3]; 8];
        composite(&mut short, &[1.0], [0.0; 3], 1.0);
        assert!(short[0][0] < 1.0 && short[1][0].to_bits() == 1.0_f32.to_bits());
    }
}
