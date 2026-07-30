//! Percentile pivots from a log-magnitude histogram (design §7.2.6).
//!
//! A physically accumulated field has six or seven decades of dynamic range:
//! near an emitter the sum blows up, and out in the dark it is a hair above
//! zero. Nothing about that is a colour choice, and every plate that
//! accumulates one meets it — so the *self-tuning* part, choosing the
//! exposure from the image's own histogram rather than from a constant, is
//! foundation.
//!
//! Two decisions make it work, and both were found the hard way:
//!
//! * **The bins are spread over log magnitude, not magnitude.** Linear bins
//!   put 99% of the pixels in bin 0 and resolve nothing; the interesting
//!   structure of a caustic field is *between* decades.
//! * **The pivot is a percentile, not a mean or a peak.** A peak is one
//!   pixel — one emitter's singularity decides the whole exposure — and a mean
//!   is dragged by the dark, which is most of the frame.
//!
//! Determinism: a fixed bin count, integer counting, and a first-crossing
//! scan. No sorting of floats, no accumulation order dependence, no
//! convergence loop (§10 mechanisms 3 and 4).

/// Histogram resolution. Fixed rather than adaptive: the bin count is part of
/// the pivot's value, so it is output-defining.
pub const BINS: usize = 4_096;

/// How many decades (in natural log units) below the peak the histogram
/// floor sits.
///
/// 14 nepers ≈ 6.1 decades, which is the measured range of a coherent
/// interference field. Anything below the floor lands in bin 0, which is
/// correct: it is unrepresentable in eight bits whatever the exposure.
pub const LOG_RANGE: f64 = 14.0;

/// Guard added inside every logarithm so a zero sample is representable
/// rather than `-inf`.
const EPSILON: f64 = 1e-12;

/// A log-magnitude histogram over one channel of a field.
#[derive(Debug, Clone)]
pub struct LogHistogram {
    counts: Vec<u32>,
    log_peak: f64,
    log_floor: f64,
    total: u64,
}

impl LogHistogram {
    /// Build a histogram of `values` against their own peak.
    ///
    /// Non-finite and negative samples are ignored rather than clamped: they
    /// are not magnitudes, and counting them would move the pivot.
    #[must_use]
    pub fn of(values: &[f32]) -> Self {
        let peak = values
            .iter()
            .copied()
            .filter(|value| value.is_finite())
            .fold(0.0_f32, f32::max);
        let mut histogram = LogHistogram::empty(f64::from(peak));
        for value in values {
            histogram.add(f64::from(*value));
        }
        histogram
    }

    /// An empty histogram whose top bin is `peak`.
    #[must_use]
    pub fn empty(peak: f64) -> Self {
        let peak = if peak.is_finite() && peak > 0.0 {
            peak
        } else {
            0.0
        };
        let log_peak = libm::log(peak + EPSILON);
        LogHistogram {
            counts: vec![0; BINS],
            log_peak,
            log_floor: log_peak - LOG_RANGE,
            total: 0,
        }
    }

    /// Count one sample.
    pub fn add(&mut self, value: f64) {
        if !value.is_finite() || value < 0.0 {
            return;
        }
        let bin = self.bin_of(value);
        self.counts[bin] += 1;
        self.total += 1;
    }

    /// Which bin a magnitude falls in.
    #[must_use]
    pub fn bin_of(&self, value: f64) -> usize {
        let span = self.log_peak - self.log_floor;
        if span <= 0.0 {
            return 0;
        }
        let log = libm::log(value.max(0.0) + EPSILON);
        #[allow(clippy::cast_precision_loss)]
        let scaled = ((log - self.log_floor) / span) * (BINS as f64 - 1.0);
        if !scaled.is_finite() || scaled <= 0.0 {
            return 0;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let index = scaled as usize;
        index.min(BINS - 1)
    }

    /// How many samples were counted.
    #[must_use]
    pub fn total(&self) -> u64 {
        self.total
    }

    /// The magnitude at the bottom of bin `index`.
    #[must_use]
    pub fn magnitude_of(&self, index: usize) -> f64 {
        let span = self.log_peak - self.log_floor;
        #[allow(clippy::cast_precision_loss)]
        let position = (index.min(BINS - 1) as f64) / (BINS as f64 - 1.0);
        libm::exp(self.log_floor + span * position)
    }

    /// The magnitude below which `fraction` of the samples fall.
    ///
    /// This is the exposure pivot: dividing the field by it puts that
    /// percentile at 1.0, which is where the tone curve's knee is. Returns a
    /// small positive number rather than zero for an empty or degenerate
    /// histogram, so a caller may divide by it unconditionally.
    #[must_use]
    pub fn pivot(&self, fraction: f64) -> f64 {
        if self.total == 0 {
            return 1e-9;
        }
        #[allow(clippy::cast_precision_loss, clippy::cast_sign_loss)]
        #[allow(clippy::cast_possible_truncation)]
        let target = ((self.total as f64) * fraction.clamp(0.0, 1.0)) as u64;
        let mut accumulated = 0_u64;
        let mut bin = BINS - 1;
        for (index, count) in self.counts.iter().enumerate() {
            accumulated += u64::from(*count);
            if accumulated >= target {
                bin = index;
                break;
            }
        }
        self.magnitude_of(bin).max(1e-9)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A synthetic field with six decades in it, which is what the prototype
    /// measured on real material.
    fn six_decades() -> Vec<f32> {
        (0..6_000)
            .map(|index| {
                #[allow(clippy::cast_precision_loss)]
                let decade = (index / 1_000) as f64;
                #[allow(clippy::cast_possible_truncation)]
                {
                    libm::pow(10.0, -decade) as f32
                }
            })
            .collect()
    }

    #[test]
    fn the_pivot_lands_where_the_percentile_is() {
        let field = six_decades();
        let histogram = LogHistogram::of(&field);
        assert_eq!(histogram.total(), 6_000);

        // A thousand samples in each of six decades, 1e0 … 1e-5. Counting
        // upward from the floor, the p16.7 crossing is the top of the 1e-5
        // band — i.e. the next decade up — and p50 is three decades in.
        // Committed to within one bin's width, which is 14/4095 nepers, or
        // 0.34% of a value.
        let low = histogram.pivot(0.167);
        assert!(
            (low / 1e-4 - 1.0).abs() < 0.005,
            "p16.7 pivot {low} should sit one decade above the floor"
        );
        let mid = histogram.pivot(0.5);
        assert!(
            (mid / 1e-3 - 1.0).abs() < 0.005,
            "p50 pivot {mid} should sit three decades down"
        );
        let high = histogram.pivot(0.99);
        assert!((high - 1.0).abs() < 0.01, "p99 pivot {high}");
    }

    #[test]
    fn a_percentile_beats_a_peak_and_a_mean_on_a_singular_field() {
        // One pixel a million times brighter than the rest: a peak-normalised
        // exposure would make the whole frame black, and a mean-normalised one
        // would blow out. The percentile ignores it.
        let mut field = vec![1.0_f32; 10_000];
        field[0] = 1e6;
        let histogram = LogHistogram::of(&field);
        let pivot = histogram.pivot(0.5);
        assert!(
            (0.5..=2.0).contains(&pivot),
            "one hot pixel moved the pivot to {pivot}"
        );
        #[allow(clippy::cast_precision_loss)]
        let mean = f64::from(field.iter().sum::<f32>()) / field.len() as f64;
        assert!(mean > 100.0, "the mean really is dragged: {mean}");
    }

    #[test]
    fn bins_are_logarithmic_and_monotone() {
        let histogram = LogHistogram::empty(1.0);
        // Descending magnitudes give descending bins, strictly, until the
        // floor at 14 nepers below the peak.
        let mut previous = usize::MAX;
        for exponent in 0..14 {
            let value = libm::exp(-f64::from(exponent));
            let bin = histogram.bin_of(value);
            assert!(bin < previous, "bins are not monotone at e^-{exponent}");
            previous = bin;
        }
        assert_eq!(histogram.bin_of(1.0), BINS - 1);
        assert_eq!(histogram.bin_of(0.0), 0);
        // One neper is 4095/14 bins, so the spacing is uniform in log space.
        let a = histogram.bin_of(libm::exp(-1.0));
        let b = histogram.bin_of(libm::exp(-2.0));
        let c = histogram.bin_of(libm::exp(-3.0));
        assert!(((a - b) as i64 - (b - c) as i64).abs() <= 1);
    }

    #[test]
    fn degenerate_fields_answer_rather_than_panic() {
        assert!(LogHistogram::of(&[]).pivot(0.5) > 0.0);
        assert!(LogHistogram::of(&[0.0; 16]).pivot(0.5) > 0.0);
        let hostile = [f32::NAN, f32::INFINITY, -1.0, 0.0, 1.0];
        let histogram = LogHistogram::of(&hostile);
        assert_eq!(histogram.total(), 2, "NaN, inf and negatives are not data");
        assert!(histogram.pivot(0.5).is_finite());
        assert!(histogram.pivot(-9.0).is_finite());
        assert!(histogram.pivot(9.0).is_finite());
    }
}
