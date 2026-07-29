//! Integer quantization helpers (design §2.2 invariant B2, §4.3, §7.3.4).
//!
//! Invariant B2 says `Features` carries no floats, which makes *rounding* a
//! schema concern: every quantity that used to be real-valued is now an
//! integer produced by a stated rule, and two implementations of that rule
//! must agree to the last unit. The rule is **round half up**, and it appears
//! in three places — the fixed-point entropy of §4.3, the coverage-weighted
//! section entropy of §3.3, and the tapestry's per-cell entropy of §7.3.4 —
//! so it is written once, here.
//!
//! The `LOG2Q` table itself belongs to the fused byte pass (PR 4): it is a
//! generated, committed source file, because evaluating `log2` at build or run
//! time would put a float back into the analysis path (§4.3). What lives here
//! is the arithmetic that turns that table's output into a `u16`.

use crate::features::limits::{ENTROPY_Q_MAX, ENTROPY_Q_SCALE};

/// Fixed-point shift of the committed `LOG2Q` table: `LOG2Q[c] = round(log2(c)
/// · 2^16)` (§4.3).
pub const LOG2Q_SHIFT: u32 = 16;

/// `round(numerator / denominator)` with halves rounding **up** — the rounding
/// rule every quantized field in the schema uses.
///
/// Returns `None` for a zero denominator, which is always a caller bug (an
/// empty window, an empty coverage range).
#[must_use]
pub fn round_half_up_div(numerator: u128, denominator: u128) -> Option<u128> {
    if denominator == 0 {
        return None;
    }
    Some((2 * numerator + denominator) / (2 * denominator))
}

/// The quantization half of §4.3's integer entropy:
///
/// ```text
/// H_q = (512·num + (n·2^16)/2) / (n·2^16)
/// ```
///
/// where `num = n·LOG2Q[n] − Σ_b c_b·LOG2Q[c_b]` is computed by the byte pass
/// from the committed table, and `n` is the window's *actual* byte count
/// (§3.4's tail rule makes that not always `W`).
///
/// Returns `None` for an empty window. The result is clamped to
/// [`ENTROPY_Q_MAX`]: 8 bits × 512 is the ceiling for byte-alphabet entropy,
/// and rounding must not be able to step over it.
#[must_use]
pub fn entropy_q_from_log2_sum(num: u64, window_bytes: u64) -> Option<u16> {
    let denominator = u128::from(window_bytes) << LOG2Q_SHIFT;
    let scaled = u128::from(ENTROPY_Q_SCALE) * u128::from(num);
    let quantized = round_half_up_div(scaled, denominator)?;
    Some(
        u16::try_from(quantized)
            .unwrap_or(ENTROPY_Q_MAX)
            .min(ENTROPY_Q_MAX),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `LOG2Q[c] = round(log2(c) · 2^16)` for the handful of exact powers of
    /// two these tests need — no float evaluation, in tests or anywhere else.
    fn log2q_pow2(exponent: u64) -> u64 {
        exponent << LOG2Q_SHIFT
    }

    #[test]
    fn round_half_up_is_exact_at_the_boundary() {
        assert_eq!(round_half_up_div(0, 4), Some(0));
        assert_eq!(round_half_up_div(1, 4), Some(0));
        assert_eq!(round_half_up_div(2, 4), Some(1), "exactly .5 rounds up");
        assert_eq!(round_half_up_div(3, 4), Some(1));
        assert_eq!(round_half_up_div(4, 4), Some(1));
        assert_eq!(round_half_up_div(7, 2), Some(4));
        assert_eq!(round_half_up_div(1, 0), None);
        // No overflow at the top of the range.
        assert_eq!(
            round_half_up_div(u128::from(u64::MAX), 1),
            Some(u128::from(u64::MAX))
        );
    }

    #[test]
    fn entropy_quantization_hits_the_documented_extremes() {
        // A window of 256 identical bytes: c_b = n for one b, so
        // num = n·LOG2Q[n] − n·LOG2Q[n] = 0 → 0 bits.
        assert_eq!(entropy_q_from_log2_sum(0, 256), Some(0));
        // A window of 256 distinct bytes: LOG2Q[1] = 0, so
        // num = 256·LOG2Q[256] = 256·(8·2^16) → exactly 8 bits = 4096.
        let num = 256 * log2q_pow2(8);
        assert_eq!(entropy_q_from_log2_sum(num, 256), Some(ENTROPY_Q_MAX));
        // Half the alphabet, twice each: 7 bits = 3584.
        let num = 256 * log2q_pow2(8) - 256 * log2q_pow2(1);
        assert_eq!(entropy_q_from_log2_sum(num, 256), Some(7 * 512));
        // Empty windows have no entropy to report.
        assert_eq!(entropy_q_from_log2_sum(0, 0), None);
        // The clamp holds even if a caller hands in nonsense.
        assert_eq!(entropy_q_from_log2_sum(u64::MAX, 1), Some(ENTROPY_Q_MAX));
    }

    #[test]
    fn entropy_quantization_rounds_half_up() {
        // Construct num so that 512·num / (n·2^16) lands exactly on .5:
        // n = 2, num = 2^16 × 3 / 512 × … — easier stated directly:
        // H_q = round_half_up(512·num / (2·2^16)); pick num = 2^17/512 × 0.5.
        let denominator = 2u128 << LOG2Q_SHIFT; // n = 2
        let half_step = (denominator / u128::from(ENTROPY_Q_SCALE)) / 2;
        let num = u64::try_from(half_step).unwrap();
        assert_eq!(entropy_q_from_log2_sum(num, 2), Some(1));
    }
}
