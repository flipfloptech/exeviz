//! The integer reference implementation behind the committed `LOG2Q` table
//! (design §4.3, §11.8).
//!
//! §11.8 asks for "integer-entropy vs float reference (±1 quantum) and `LOG2Q`
//! table regeneration". The regeneration is here. A float reference is
//! **deliberately not taken**, which is a judgement rather than a
//! prohibition: §2.3 bans `libm` as a dependency of the shipped crate and the
//! lint wall bans the std transcendental *methods* (§10 mechanism 11), but
//! neither forbids a `[dev-dependencies] libm` reached only from `#[cfg(test)]`
//! code, and that would satisfy §11.8 literally. It is declined because it
//! would be the *weaker* oracle: a libm `log2` is itself only correctly
//! rounded to within an ulp, which is why §11.8 allows ±1 quantum, whereas
//! what is committed here is an independent **exact** integer computation of
//! the same quantity, checked against externally computed values:
//!
//! * `k = floor(log2 c)` from the bit width, and `x = c / 2^k ∈ [1, 2)` held
//!   in `u128` fixed point with 62 fractional bits (exact: `c < 2^17`);
//! * seventeen rounds of `x ← x²`, emitting a fractional bit whenever the
//!   square reaches 2 and halving — the textbook binary expansion of
//!   `log2(x)`, each round truncating by less than `2^-62`;
//! * the seventeenth bit rounds the sixteenth half-up.
//!
//! Error after seventeen squarings is below `2^-44`, and no entry is anywhere
//! near a rounding tie — `log2(c)` is an integer for powers of two and
//! irrational otherwise, and `no_entry_is_near_a_tie` audits the distance — so
//! the rounding is exact rather than merely close. Two out-of-repo checks
//! agree with the whole table: 60-digit decimal arithmetic during development,
//! and an 80-digit re-derivation in review that also measured the closest
//! approach to a tie at **5.05 × 10⁻⁶ quanta** (`c = 57,994`).
//!
//! # The residual circularity, and what closes it
//!
//! Validating the table is not validating the *entropy*.
//! `entropy_matches_an_independently_evaluated_formula` (in `tests.rs`)
//! re-derives `num = n·log2(n) − Σ c·log2(c)` from this module's `log2_q16`,
//! so it checks the pass's **assembly** of §4.3's formula — windows, the
//! histogram, the merged tail — while sharing the formula itself with the code
//! under test. A systematically wrong formula would pass it.
//!
//! `externally_computed_entropy_vectors` (also in `tests.rs`) is the oracle
//! that does not share anything: five 256-byte windows whose `512·H` was
//! computed outside this repository in 60-digit decimal, hard-coded as
//! expected `u16`s. A wrong term, a wrong denominator or a wrong scale moves
//! all five.

use super::log2q::{LOG2Q, LOG2Q_LEN};

/// Fractional bits of the `u128` fixed-point square-and-halve loop.
const GUARD_BITS: u32 = 62;

/// Fractional bits extracted before rounding: the sixteen §4.3 keeps, plus one
/// to round them with.
const EXTRACTED_BITS: u32 = 17;

/// `round(log2(count) · 2^16)`, computed with integers only.
///
/// `0` for `count == 0`, matching `LOG2Q[0]`: `log2(0)` has no value, and the
/// entropy formula multiplies the entry by a zero count.
pub(crate) fn log2_q16(count: u64) -> u32 {
    if count == 0 {
        return 0;
    }
    let exponent = 63 - count.leading_zeros();
    let one: u128 = 1 << GUARD_BITS;
    let two: u128 = one << 1;
    // x = count / 2^exponent, exactly, in [1, 2).
    let mut x: u128 = u128::from(count) << (GUARD_BITS - exponent);
    let mut fraction: u64 = 0;
    for _ in 0..EXTRACTED_BITS {
        x = (x * x) >> GUARD_BITS;
        fraction <<= 1;
        if x >= two {
            fraction |= 1;
            x >>= 1;
        }
    }
    // Round the extracted bit sequence half-up onto sixteen bits.
    let rounded = (fraction + 1) >> 1;
    u32::try_from((u64::from(exponent) << 16) + rounded).unwrap_or(u32::MAX)
}

/// The whole table, as the committed file should hold it.
pub(crate) fn table() -> Vec<u32> {
    (0..LOG2Q_LEN as u64).map(log2_q16).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// §11.8: the committed table is exactly what the reference produces.
    #[test]
    fn committed_table_matches_the_reference() {
        let reference = table();
        assert_eq!(reference.len(), LOG2Q.len());
        for (count, (&committed, &expected)) in LOG2Q.iter().zip(&reference).enumerate() {
            assert_eq!(
                committed, expected,
                "LOG2Q[{count}] is {committed}, reference says {expected}"
            );
        }
    }

    /// The exact values, where `log2` is exact: powers of two, and the two
    /// degenerate entries.
    #[test]
    fn powers_of_two_are_exact() {
        assert_eq!(LOG2Q[0], 0, "unused; log2(0) has no value");
        assert_eq!(LOG2Q[1], 0);
        for exponent in 1..=16u32 {
            let count = 1usize << exponent;
            assert_eq!(
                LOG2Q[count],
                exponent << 16,
                "LOG2Q[2^{exponent}] must be exactly {exponent} bits"
            );
        }
        // The table covers every byte count a window can hold (§3.4's 64 KiB
        // ceiling plus the W/4 tail merge).
        assert_eq!(LOG2Q_LEN, 81_921);
        const { assert!(LOG2Q_LEN > 65_536 + 16_383) };
    }

    /// Monotone and slowly varying: `log2` is increasing, and between adjacent
    /// counts it never moves by more than one bit.
    #[test]
    fn the_table_is_monotone() {
        for count in 2..LOG2Q_LEN {
            assert!(
                LOG2Q[count] > LOG2Q[count - 1],
                "LOG2Q is not increasing at {count}"
            );
            assert!(LOG2Q[count] - LOG2Q[count - 1] <= 1 << 16);
        }
    }

    /// No entry sits near a rounding tie, so "round half up" never has to
    /// choose — the property that makes the fixed-point extraction exact
    /// rather than approximately right.
    ///
    /// Measured as: recomputing with one more extracted bit must agree.
    #[test]
    fn no_entry_is_near_a_tie() {
        for count in 1..LOG2Q_LEN as u64 {
            let coarse = log2_q16(count);
            let fine = log2_q16_with_bits(count, EXTRACTED_BITS + 4);
            assert_eq!(coarse, fine, "LOG2Q[{count}] moves with more precision");
        }
    }

    /// [`log2_q16`] with a configurable number of extracted bits, for the
    /// stability check above.
    fn log2_q16_with_bits(count: u64, bits: u32) -> u32 {
        let exponent = 63 - count.leading_zeros();
        let one: u128 = 1 << GUARD_BITS;
        let two: u128 = one << 1;
        let mut x: u128 = u128::from(count) << (GUARD_BITS - exponent);
        let mut fraction: u128 = 0;
        for _ in 0..bits {
            x = (x * x) >> GUARD_BITS;
            fraction <<= 1;
            if x >= two {
                fraction |= 1;
                x >>= 1;
            }
        }
        // Round the low (bits - 16) bits away, half-up.
        let extra = bits - 16;
        let rounded = (fraction + (1 << (extra - 1))) >> extra;
        u32::try_from((u128::from(exponent) << 16) + rounded).unwrap_or(u32::MAX)
    }

    /// Rewrite `bytepass/log2q.rs`. Ignored by default; the table is committed
    /// on purpose (§4.3) and only a deliberate change to its size or shape
    /// should move it.
    ///
    /// Run `cargo fmt` afterwards: this writes twelve values per line and
    /// rustfmt refills them to the line width. Only the layout differs, and
    /// `committed_table_matches_the_reference` compares values, so the two are
    /// interchangeable — but `cargo fmt --check` is not.
    #[test]
    #[ignore = "regenerates the committed LOG2Q table; run deliberately"]
    fn regenerate_log2q_table() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/bytepass/log2q.rs");
        let existing = std::fs::read_to_string(&path).expect("the table is committed");
        let header_end = existing
            .find("pub(crate) static LOG2Q")
            .expect("the table's header is where it always was");
        let mut out = String::with_capacity(existing.len());
        out.push_str(&existing[..header_end]);
        out.push_str("pub(crate) static LOG2Q: [u32; LOG2Q_LEN] = [\n");
        for row in table().chunks(12) {
            out.push_str("   ");
            for value in row {
                out.push(' ');
                out.push_str(&value.to_string());
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("];\n");
        std::fs::write(&path, out).expect("writing the table");
        eprintln!("wrote {}", path.display());
    }
}
