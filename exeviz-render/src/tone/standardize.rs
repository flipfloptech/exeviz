//! Per-class σ-standardisation (design §7.2.6, §7.4.3).
//!
//! §7.4.3 states the problem and names this as the answer:
//!
//! > **the mapping was flatter than the data.** `(e_q/4096)^1.6` on real
//! > material uses the middle third of the ramp — `ls` runs p10 1114 → p90
//! > 2870 out of 4096 — so a plate that wants the ramp's full range must
//! > *stretch entropy against its own distribution first*.
//!
//! # Why mean/σ and not a percentile stretch
//!
//! A percentile stretch was the first thing tried on the plate this comes
//! from, and it is wrong here: the per-class distributions are **bimodal**
//! (owned versus unowned code, inside versus outside a texture span), so
//! clipping at p1.5/p98.5 slams both modes into the ends of the ramp and the
//! plate shatters into black rubble. Mapping the mean to a fixed point and
//! ±σ·`sigma` to the ends keeps the *shape* of the distribution and still
//! spends the whole ramp.
//!
//! # The span floor is load-bearing
//!
//! A class whose tone barely varies — few members, one texture regime — has a
//! tiny σ, and standardising it blows that noise up to the full ramp. That is
//! exactly where the white and black specks peppering a code field come from.
//! [`Standardization::span_floor`] caps the amplification, and a class quieter
//! than the floor stays quiet.
//!
//! # Why a histogram and not the samples
//!
//! The mean and variance are computed from a fixed-width histogram, not from
//! the samples in arrival order. Summing four million floats in a
//! scheduler-dependent order is a determinism hole (§10 mechanism 3); binning
//! them first makes the accumulation order a function of the bin index alone.
//! The bin count is therefore output-defining.

/// Histogram bins per class. Output-defining: the mean and σ are computed from
/// bin centres, so a different count is a different stretch.
pub const BINS: usize = 256;

/// How a distribution is mapped onto `[0, 1]`.
///
/// The constants are the *plate's*, not the foundation's — §7.2.6 gives
/// `tone/` the mechanism and leaves the tuning where it can be adjusted for
/// eleven goldens instead of a hundred and thirty-two. The values quoted in
/// each field's docs are the ones the plate this came from shipped, and they
/// are a starting point rather than a default anyone should inherit
/// unexamined.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Standardization {
    /// How many standard deviations reach the ends of the ramp. The plate this
    /// came from uses 1.85.
    pub sigma: f64,
    /// Smallest span the stretch may use, in input units. The plate this came
    /// from uses 0.34 on a `[0, 1]` input — "no class may be stretched to more
    /// than roughly 3× its natural contrast".
    pub span_floor: f64,
    /// Where the mean lands in the output, in `[0, 1]`. The plate this came
    /// from uses 0.39, which puts a typical class slightly below mid-tone.
    pub midpoint: f64,
    /// Fewest samples a class needs before it is stretched at all. Below it,
    /// the class passes through unchanged: a stretch fitted to a handful of
    /// samples is fitting noise. The plate this came from uses 512.
    pub minimum_population: u32,
}

impl Standardization {
    /// The parameters as the tapestry's rescue shipped them (§7.3.5).
    ///
    /// Named after where they were measured rather than called `default()`,
    /// because they are one plate's tuning and inheriting them silently is the
    /// mistake this naming exists to prevent.
    #[must_use]
    pub const fn tapestry() -> Self {
        Standardization {
            sigma: 1.85,
            span_floor: 0.34,
            midpoint: 0.39,
            minimum_population: 512,
        }
    }
}

/// One class's accumulated distribution.
#[derive(Debug, Clone)]
pub struct Distribution {
    counts: [u32; BINS],
    total: u32,
}

impl Default for Distribution {
    fn default() -> Self {
        Distribution::new()
    }
}

impl Distribution {
    /// An empty distribution.
    #[must_use]
    pub fn new() -> Self {
        Distribution {
            counts: [0; BINS],
            total: 0,
        }
    }

    /// Count one sample, expected in `[0, 1]` and clamped if it is not.
    pub fn add(&mut self, value: f64) {
        if !value.is_finite() {
            return;
        }
        #[allow(clippy::cast_precision_loss)]
        let scaled = value.clamp(0.0, 1.0) * (BINS as f64 - 1.0) + 0.5;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let bin = (scaled as usize).min(BINS - 1);
        self.counts[bin] = self.counts[bin].saturating_add(1);
        self.total = self.total.saturating_add(1);
    }

    /// How many samples were counted.
    #[must_use]
    pub fn total(&self) -> u32 {
        self.total
    }

    /// Mean and population standard deviation over the bin centres.
    ///
    /// `None` for an empty distribution. The variance is computed as
    /// `E[x²] − E[x]²` over bins, which is exact enough here because the bin
    /// centres are small exactly-representable rationals and the counts are
    /// integers — and, unlike a running update, it does not depend on the
    /// order the samples arrived in.
    #[must_use]
    pub fn mean_sd(&self) -> Option<(f64, f64)> {
        if self.total == 0 {
            return None;
        }
        let n = f64::from(self.total);
        let mut sum = 0.0;
        let mut sum_squares = 0.0;
        for (bin, count) in self.counts.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let value = bin as f64 / (BINS as f64 - 1.0);
            let weight = f64::from(*count);
            sum += value * weight;
            sum_squares += value * value * weight;
        }
        let mean = sum / n;
        let variance = (sum_squares / n - mean * mean).max(0.0);
        Some((mean, variance.sqrt()))
    }

    /// The affine map this distribution asks for, under `parameters`.
    ///
    /// [`Stretch::identity`] for a class below the population floor, so an
    /// under-populated class is left alone rather than fitted to noise.
    #[must_use]
    pub fn stretch(&self, parameters: Standardization) -> Stretch {
        if self.total < parameters.minimum_population {
            return Stretch::identity();
        }
        let Some((mean, sd)) = self.mean_sd() else {
            return Stretch::identity();
        };
        let span = (2.0 * parameters.sigma * sd).max(parameters.span_floor);
        if span.is_nan() || span <= 0.0 {
            return Stretch::identity();
        }
        Stretch {
            low: mean - span * parameters.midpoint,
            span,
        }
    }
}

/// An affine map from an input distribution onto `[0, 1]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stretch {
    /// The input value that maps to 0.
    pub low: f64,
    /// The input width that maps to 1.
    pub span: f64,
}

impl Stretch {
    /// The map that changes nothing.
    #[must_use]
    pub const fn identity() -> Self {
        Stretch {
            low: 0.0,
            span: 1.0,
        }
    }

    /// Apply the map, clamped to `[0, 1]`.
    #[must_use]
    pub fn apply(self, value: f64) -> f64 {
        if !value.is_finite() {
            return 0.0;
        }
        if self.span.is_nan() || self.span <= 0.0 {
            return value.clamp(0.0, 1.0);
        }
        ((value - self.low) / self.span).clamp(0.0, 1.0)
    }

    /// How much this map amplifies contrast: `1 / span`.
    ///
    /// The number the span floor bounds, and the one to look at when a class
    /// comes out speckled.
    #[must_use]
    pub fn gain(self) -> f64 {
        if self.span > 0.0 {
            1.0 / self.span
        } else {
            1.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn distribution_of(values: impl IntoIterator<Item = f64>) -> Distribution {
        let mut distribution = Distribution::new();
        for value in values {
            distribution.add(value);
        }
        distribution
    }

    /// The four constants, pinned by value — the way `plate.rs` pins
    /// `MIN_SIZE`/`MAX_SIZE`.
    ///
    /// Two of them were not pinned by anything until a reviewer mutated them:
    /// `span_floor` 0.34 → 0.35 and `minimum_population` 512 → 4 both passed
    /// the whole suite. The reason is that the behavioural tests compare each
    /// against *itself* — `the_span_floor_caps_the_amplification` asserts
    /// `stretch.span == parameters.span_floor`, which is true for any floor —
    /// and the population tests use 3 and 4,000 samples, which pin the floor
    /// only to the open band `[4, ~4000]`.
    ///
    /// That matters more here than it would elsewhere: these are the values
    /// PR 13 adopts as the tapestry's tuning, and the whole point of a **named**
    /// constructor rather than a `Default` is that they are the prototype's
    /// measured numbers rather than something that can drift. Transcribed from
    /// the tapestry rescue's pass 2 (`EXEVIZ_SIGMA`, `EXEVIZ_SPANFLOOR`,
    /// `EXEVIZ_MID_T`, and the `total < 512` guard).
    #[test]
    fn the_tapestry_constants_are_the_prototypes() {
        let parameters = Standardization::tapestry();
        assert_eq!(parameters.sigma.to_bits(), 1.85_f64.to_bits());
        assert_eq!(parameters.span_floor.to_bits(), 0.34_f64.to_bits());
        assert_eq!(parameters.midpoint.to_bits(), 0.39_f64.to_bits());
        assert_eq!(parameters.minimum_population, 512);
        // …and the histogram resolution they were measured against, which is
        // output-defining because the mean and σ come from bin centres.
        assert_eq!(BINS, 256);
    }

    /// The population floor is a *threshold*, so pin it as one: 511 samples
    /// pass through and 512 are stretched.
    ///
    /// A value test alone would let the constant stay 512 while the comparison
    /// drifted to `>`; this pins the behaviour at the boundary, which is the
    /// half a value test cannot reach.
    #[test]
    fn the_population_floor_bites_at_exactly_its_own_value() {
        let parameters = Standardization::tapestry();
        let narrow = |count: u32| {
            distribution_of((0..count).map(|i| 0.30 + 0.25 * f64::from(i % 71) / 71.0))
        };
        assert_eq!(
            narrow(parameters.minimum_population - 1).stretch(parameters),
            Stretch::identity(),
            "one sample short of the floor must pass through unchanged"
        );
        assert_ne!(
            narrow(parameters.minimum_population).stretch(parameters),
            Stretch::identity(),
            "exactly the floor must be stretched"
        );
    }

    #[test]
    fn a_narrow_distribution_is_spread_and_a_broad_one_is_left_alone() {
        // §7.4.3's own numbers: `ls` runs p10 1114 → p90 2870 of 4096, i.e.
        // roughly 0.27 → 0.70, which is the middle third of the ramp.
        let narrow = distribution_of((0..4_000).map(|i| 0.27 + 0.43 * f64::from(i) / 4_000.0));
        let stretch = narrow.stretch(Standardization::tapestry());
        assert!(stretch.gain() > 1.5, "gain {}", stretch.gain());
        assert!(stretch.apply(0.27) < 0.05, "the low end reaches the floor");
        assert!(
            stretch.apply(0.70) > 0.8,
            "the high end reaches {} rather than the ceiling",
            stretch.apply(0.70)
        );

        // A distribution that already spans the range is barely touched — in
        // fact very slightly *compressed*, because ±1.85σ of a uniform
        // distribution is 1.07 of its own range. Measured gain 0.936, which is
        // the right direction: a class that already spends the ramp is not
        // given more of it.
        let broad = distribution_of((0..4_000).map(|i| f64::from(i) / 4_000.0));
        let stretch = broad.stretch(Standardization::tapestry());
        assert!(
            (stretch.gain() - 1.0).abs() < 0.1 && stretch.gain() < 1.0,
            "a full-range class should not be re-stretched: gain {}",
            stretch.gain()
        );
    }

    /// **The span floor is the load-bearing part.** A class with almost no
    /// variance must not have its noise amplified to the full ramp.
    #[test]
    fn the_span_floor_caps_the_amplification() {
        // Two adjacent bins' worth of spread — the "few members, one texture
        // regime" case. Anything narrower collapses into a single bin and has
        // no variance to amplify at all, which is its own (correct) answer.
        let flat = distribution_of((0..4_000).map(|i| 0.5 + 0.004 * f64::from(i % 2)));
        let parameters = Standardization::tapestry();
        let stretch = flat.stretch(parameters);
        assert!(
            (stretch.span - parameters.span_floor).abs() < 1e-12,
            "span {} should be the floor {}",
            stretch.span,
            parameters.span_floor
        );
        assert!(
            stretch.gain() <= 1.0 / parameters.span_floor + 1e-9,
            "gain {} exceeds the floor's bound",
            stretch.gain()
        );
        // Without the floor the same class would be amplified ~700×, which is
        // where the specks came from.
        let unfloored = Standardization {
            span_floor: 0.0,
            ..parameters
        };
        let unfloored_gain = flat.stretch(unfloored).gain();
        assert!(
            unfloored_gain > 30.0,
            "without the floor this class is amplified {unfloored_gain}×"
        );
        assert!(unfloored_gain > 8.0 * stretch.gain());
    }

    #[test]
    fn an_under_populated_class_passes_through_unchanged() {
        let sparse = distribution_of([0.4, 0.41, 0.42]);
        assert_eq!(
            sparse.stretch(Standardization::tapestry()),
            Stretch::identity()
        );
        assert_eq!(Distribution::new().mean_sd(), None);
        assert_eq!(
            Distribution::new().stretch(Standardization::tapestry()),
            Stretch::identity()
        );
        assert_eq!(
            Stretch::identity().apply(0.37).to_bits(),
            0.37_f64.to_bits()
        );
    }

    /// Committed vectors.
    #[test]
    fn mean_and_sigma_match_their_committed_vector() {
        // A uniform distribution over [0, 1] has mean 1/2 and σ = 1/√12 ≈
        // 0.2887; binning at 256 levels perturbs it in the sixth decimal.
        let uniform = distribution_of((0..=255).map(|i| f64::from(i) / 255.0));
        let (mean, sd) = uniform.mean_sd().expect("populated");
        assert!((mean - 0.5).abs() < 1e-12, "mean {mean}");
        assert!((sd - 0.289_804_982_884_310_84).abs() < 1e-12, "sd {sd}");

        let stretch = uniform.stretch(Standardization {
            minimum_population: 1,
            ..Standardization::tapestry()
        });
        assert!((stretch.span - 1.072_278_436_671_950_2).abs() < 1e-12);
        assert!((stretch.low - 0.081_811_409_697_938_82).abs() < 1e-12);
        assert!(
            (stretch.apply(0.5) - 0.39).abs() < 1e-12,
            "the mean lands at the midpoint"
        );
    }

    #[test]
    fn the_map_is_monotone_bounded_and_hostile_input_safe() {
        let distribution =
            distribution_of((0..2_000).map(|i| 0.2 + 0.5 * f64::from(i % 97) / 97.0));
        let stretch = distribution.stretch(Standardization::tapestry());
        let mut previous = -1.0;
        for step in 0..=1_000 {
            let value = f64::from(step) / 1_000.0;
            let mapped = stretch.apply(value);
            assert!((0.0..=1.0).contains(&mapped));
            assert!(mapped >= previous, "not monotone at {value}");
            previous = mapped;
        }
        // Hostile samples are refused rather than counted.
        let mut hostile = Distribution::new();
        hostile.add(f64::NAN);
        hostile.add(f64::INFINITY);
        assert_eq!(hostile.total(), 0);
        hostile.add(-5.0);
        hostile.add(5.0);
        assert_eq!(hostile.total(), 2, "out-of-range samples are clamped in");
        assert!(stretch.apply(f64::NAN).is_finite());
        assert_eq!(
            Stretch {
                low: 0.0,
                span: 0.0
            }
            .gain()
            .to_bits(),
            1.0_f64.to_bits()
        );
    }
}
