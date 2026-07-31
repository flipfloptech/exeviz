//! Unit tests for the fused byte pass (design §11.8).
//!
//! The load-bearing one is [`serial_and_parallel_agree`]: §4.2's parallelism
//! is only allowed to exist because it is indistinguishable from the serial
//! pass, so the differential test sweeps shapes, chunk geometries and thread
//! counts rather than checking one happy path.

use super::reference::log2_q16;
use super::*;
use crate::features::limits::{ENTROPY_Q_MAX, HIGH_ENTROPY_Q, VALUE_CURVE_MAX_BASE64_BYTES};

/// A deterministic byte generator — no ambient entropy anywhere, including in
/// tests (§6.2). `splitmix64`, the same finalizer §6.3 uses.
fn pseudo_random(seed: u64, len: usize) -> Vec<u8> {
    let mut state = seed;
    (0..len)
        .map(|_| {
            state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            ((z ^ (z >> 31)) & 0xff) as u8
        })
        .collect()
}

/// A spread of shapes that between them hit every branch in the pass: empty,
/// sub-window, window-aligned, tail-merged, run-heavy, uniform, and a file
/// long enough that the trigram stride exceeds 1.
fn corpus() -> Vec<(&'static str, Vec<u8>)> {
    let mut cases: Vec<(&'static str, Vec<u8>)> = vec![
        ("empty", Vec::new()),
        ("one byte", vec![0x90]),
        ("two bytes", vec![0x00, 0xff]),
        ("three bytes", vec![1, 2, 3]),
        ("255 zeros", vec![0; 255]),
        ("256 zeros", vec![0; 256]),
        ("257 zeros", vec![0; 257]),
        ("uniform 0xcc, 100 KiB", vec![0xcc; 100 * 1024]),
        ("noise, 4 KiB", pseudo_random(1, 4 * 1024)),
        ("noise, 300 KiB", pseudo_random(2, 300 * 1024)),
        ("noise, tail-merged", pseudo_random(3, 4 * 1024 * 1024 + 17)),
        // 1 MiB + 8: the *coarse* curve's tail merges while the fine curve's
        // does not, so `n_c·C` lands inside the merged coarse window. That
        // coincidence is what a width-aligned chunk plan split (see
        // `chunk_boundaries_are_window_ends`), and no other shape here has it.
        ("noise, merged coarse tail", pseudo_random(8, 1_048_584)),
    ];

    // All 256 byte values once, twice over: exactly 8 bits of entropy.
    let alphabet: Vec<u8> = (0..=255u8).chain(0..=255u8).collect();
    cases.push(("full alphabet twice", alphabet));

    // Alternating 16-byte runs — the shape that maximizes the run list, and
    // the one where a chunk boundary is most likely to land mid-run.
    let mut alternating = Vec::with_capacity(64 * 1024);
    while alternating.len() < 64 * 1024 {
        alternating.extend(std::iter::repeat_n(0u8, 16));
        alternating.extend(std::iter::repeat_n(0xccu8, 16));
    }
    cases.push(("alternating 16-byte runs", alternating));

    // Structure: a header, a long zero region spanning several chunks, code
    // noise, and a pad sled.
    let mut mixed = Vec::new();
    mixed.extend_from_slice(b"\x7fELF\x02\x01\x01\x00");
    mixed.extend(pseudo_random(4, 1024));
    mixed.extend(std::iter::repeat_n(0u8, 3 * 1024 * 1024 + 7));
    mixed.extend(pseudo_random(5, 700 * 1024));
    mixed.extend(std::iter::repeat_n(0x90u8, 64 * 1024));
    mixed.extend(pseudo_random(6, 15));
    cases.push(("mixed regions", mixed));

    cases
}

// ---------------------------------------------------------------------------
// Window geometry (§3.4)
// ---------------------------------------------------------------------------

#[test]
fn windows_tile_the_file_exactly() {
    for size in [
        0u64,
        1,
        255,
        256,
        257,
        1_023,
        1_024,
        1_087,
        4_096,
        5 * 1024 * 1024,
        5 * 1024 * 1024 + 17,
        100 * 1024 * 1024 + 1,
    ] {
        // Both curves tile the file: §3.4's geometry and §3.4.1's, which share
        // the tail and tiny-file rules and apply them independently.
        for (label, curve, bound) in [
            ("entropy", Curve::entropy_for(size), 81_919u64),
            ("value", Curve::value_for(size), u64::MAX),
        ] {
            let ranges: Vec<(u64, u64)> = curve.windows(size).collect();
            assert_eq!(ranges.len() as u64, curve.count, "{label}, {size} bytes");
            let mut cursor = 0u64;
            for (start, end) in &ranges {
                assert_eq!(*start, cursor, "{label} windows are contiguous ({size})");
                assert!(end > start, "no empty {label} windows ({size} bytes)");
                // §4.3's table is sized for exactly the entropy bound.
                assert!(
                    end - start <= bound,
                    "{label} window longer than LOG2Q covers"
                );
                cursor = *end;
            }
            assert_eq!(
                cursor, size,
                "{label} windows cover the file ({size} bytes)"
            );
        }
    }
}

/// Every chunk boundary is the **end of a window in both curves** — not merely
/// a multiple of a window width, which is the weaker property that let a chunk
/// begin inside a merged tail (see [`chunk_boundaries_are_window_ends`] for
/// the sweep, and `ChunkPlan::new` for why the two differ).
fn assert_partition_is_sound(curves: Curves, plan: &ChunkPlan, label: &str) {
    let size = curves.file_size;
    // Window `i` of a curve starts at `i·width` for `i < count`, and the last
    // one ends at `file_size` — so the boundary set is
    // `{i·width : i < count} ∪ {file_size}`, tested in O(1) rather than
    // materialised (65,536 value windows × tens of thousands of sizes is not a
    // unit test, it is a sweep).
    let is_boundary = |curve: Curve, offset: u64| {
        offset == size
            || (curve.width > 0 && offset % curve.width == 0 && offset / curve.width < curve.count)
    };

    let mut cursor = 0u64;
    let mut window = 0u64;
    for chunk in &plan.chunks {
        assert_eq!(chunk.start, cursor, "{label}: chunks must be contiguous");
        assert_eq!(chunk.first_window, window, "{label}");
        assert!(chunk.windows > 0, "{label}: an empty chunk");
        assert!(chunk.end > chunk.start, "{label}: an empty chunk");
        // The property that matters: a boundary that is not a window end
        // splits that window's histogram across two chunks.
        assert!(
            is_boundary(curves.entropy, chunk.start),
            "{label}: chunk start {} is not an entropy-window boundary",
            chunk.start
        );
        assert!(
            is_boundary(curves.value, chunk.start),
            "{label}: chunk start {} is not a value-window boundary",
            chunk.start
        );
        cursor = chunk.end;
        window += chunk.windows;
    }
    assert_eq!(window, plan.window_count, "{label}: fine windows must tile");
    assert_eq!(cursor, size, "{label}: the last chunk must end at EOF");
}

#[test]
fn the_chunk_plan_is_a_function_of_file_size_alone() {
    for size in [0u64, 1, 4_096, 1 << 20, (1 << 20) + 50, 300 << 20, 4 << 30] {
        let curves = Curves::for_file(size);
        let plan = ChunkPlan::new(curves, CHUNK_TARGET_BYTES);
        assert_eq!(plan, ChunkPlan::new(curves, CHUNK_TARGET_BYTES));
        assert!(plan.chunks.len() <= MAX_CHUNKS, "{size} bytes");
        assert_partition_is_sound(curves, &plan, &format!("{size} bytes"));
    }

    // Above 4 GiB the value curve is the coarser one (§3.4.1) and the
    // alignment duty swaps with it. No such file is analyzed here — this is
    // the plan alone, which is a function of `file_size` and nothing else.
    for size in [(4u64 << 30) + 1, 8 << 30, 64 << 30] {
        let curves = Curves::for_file(size);
        assert!(curves.value.width > curves.entropy.width, "{size} bytes");
        let plan = ChunkPlan::new(curves, CHUNK_TARGET_BYTES);
        assert_partition_is_sound(curves, &plan, &format!("{size} bytes, value coarser"));
    }
}

/// The regression sweep for the partition bug: **a chunk may never begin
/// inside a window of either curve.**
///
/// The defect this pins was a boundary at a multiple of the coarse *width*
/// rather than at a coarse window *end*: when the final coarse window's tail
/// merged, `n_c·C` lay inside it, and a chunk starting there split it — the
/// previous chunk emitting a partial window and the last chunk a spurious
/// extra one. It produced a curve one window too long, which `finalize()`
/// rejects with exit 4, on roughly **one file size in a hundred between 8 MiB
/// and 512 MiB**, and at a comparable rate above 4 GiB with the value curve as
/// the victim.
///
/// The sweep is over the *plan*, not over data, so it costs arithmetic rather
/// than traversals and can afford to be wide: the six sizes measured on the
/// defect, every rule boundary, and a deterministic sample across nine decades
/// including the > 4 GiB regime no real test can allocate.
#[test]
fn chunk_boundaries_are_window_ends() {
    let mut sizes: Vec<u64> = vec![
        // The sizes the defect was measured on.
        1_048_584,
        1_048_696,
        2_097_168,
        3_145_983,
        4_194_336,
        113_250_973,
        // Their controls, one byte short of the shape.
        1_048_583,
        4_194_321,
    ];
    // Every power of two ±1 to 64 GiB, and every entropy/value rule boundary.
    for exponent in 0..=36u32 {
        let size = 1u64 << exponent;
        sizes.extend([size.saturating_sub(1), size, size + 1]);
        sizes.extend([size * 256, size * 4_096, size * 65_536]);
    }
    // …and a deterministic sample, since the failing shape is a coincidence
    // between three rules and hand-picked sizes are exactly what missed it.
    let mut state = 0x1234_9876_abcd_1234u64;
    let mut next = move || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    };
    for _ in 0..3_000 {
        sizes.push(next() % (512 << 20)); // ≤ 512 MiB, where the rate is ~1%
        sizes.push((4u64 << 30) + next() % (60 << 30)); // the swapped regime
    }
    sizes.retain(|size| *size > 0 && *size < (1 << 40));
    sizes.sort_unstable();
    sizes.dedup();

    // The sweep runs at the shipped chunk target; the sizes the defect was
    // measured on run at three, since chunk geometry is the other half of the
    // coincidence. Charged deliberately: the wide list is ~6,000 sizes and the
    // narrow one eight.
    for size in &sizes {
        let curves = Curves::for_file(*size);
        let plan = ChunkPlan::new(curves, CHUNK_TARGET_BYTES);
        assert!(plan.chunks.len() <= MAX_CHUNKS, "{size} bytes");
        assert_partition_is_sound(curves, &plan, &format!("{size} bytes"));
    }
    for size in &sizes[..8] {
        let curves = Curves::for_file(*size);
        for target in [1u64 << 16, 1 << 20, 1 << 24] {
            let plan = ChunkPlan::new(curves, target);
            assert_partition_is_sound(curves, &plan, &format!("{size} bytes at target {target}"));
        }
    }
}

/// The same defect, end to end on real data at the two smallest sizes that
/// trigger it: the parallel pass must equal the serial one, and the curves
/// must have the count §3.4/§3.4.1's geometry gives — which is what
/// `finalize()` checks and what exited 4 before the fix.
#[test]
fn merged_coarse_tails_survive_the_parallel_pass() {
    for size in [1_048_584usize, 2_097_168, 3_145_983] {
        let data = pseudo_random(51, size);
        let serial = run_serial(&data);
        let parallel = run(&data);
        assert!(
            serial == parallel,
            "{size} bytes: the parallel pass split a merged tail window"
        );
        let file_size = size as u64;
        // …at the shipped geometry and at three others, since which boundary
        // lands inside the merged window depends on the chunk target too.
        let mut split_somewhere = ChunkPlan::new(Curves::for_file(file_size), CHUNK_TARGET_BYTES)
            .chunks
            .len()
            > 1;
        for target in [1u64 << 16, 1 << 18, 1 << 22] {
            let chunked = run_chunked(&data, target, true);
            assert!(
                chunked == serial,
                "{size} bytes at chunk target {target}: the chunked pass differs"
            );
            split_somewhere |= ChunkPlan::new(Curves::for_file(file_size), target)
                .chunks
                .len()
                > 1;
        }
        assert_eq!(
            serial.entropy.values_q.len() as u64,
            EntropyCurve::window_count_for(file_size),
            "{size} bytes: entropy window count"
        );
        assert_eq!(
            parallel.entropy.values_q.len() as u64,
            EntropyCurve::window_count_for(file_size),
            "{size} bytes: entropy window count, parallel"
        );
        assert_eq!(
            parallel.value_curve.len().expect("decodes") as u64,
            ValueCurve::window_count_for(file_size),
            "{size} bytes: value window count, parallel"
        );
        // …and the work really was split somewhere, or this proves nothing.
        assert!(split_somewhere, "{size} bytes: every plan was one chunk");
    }
}

// ---------------------------------------------------------------------------
// Entropy (§4.3)
// ---------------------------------------------------------------------------

#[test]
fn entropy_hits_the_documented_extremes() {
    // 256 identical bytes: one symbol, zero bits.
    let zeros = run_serial(&[0u8; 256]);
    assert_eq!(zeros.entropy.values_q, vec![0]);

    // Every byte value once: exactly 8 bits.
    let alphabet: Vec<u8> = (0..=255u8).collect();
    let full = run_serial(&alphabet);
    assert_eq!(full.entropy.values_q, vec![ENTROPY_Q_MAX]);

    // Two symbols, equally often: exactly 1 bit.
    let alternating: Vec<u8> = (0..256)
        .map(|i| if i % 2 == 0 { 0u8 } else { 0xff })
        .collect();
    assert_eq!(run_serial(&alternating).entropy.values_q, vec![512]);

    // Sixteen symbols, equally often: exactly 4 bits.
    let nibbles: Vec<u8> = (0..256u32).map(|i| (i % 16) as u8).collect();
    assert_eq!(run_serial(&nibbles).entropy.values_q, vec![4 * 512]);

    // Pseudo-random bytes land near the top of the range — but *how* near
    // depends on the window size, and the difference straddles §3.6's
    // high-entropy threshold. A 256-byte window holds 256 samples over a
    // 256-symbol alphabet, so its empirical distribution is nowhere near
    // uniform (coupon collector): measured 3,605..=3,731 (7.04..7.29 bits),
    // with only 5 of 16 windows clearing the 3,686 `HighEntropy` cut. The same
    // generator in 1 KiB windows measures 3,963..=4,029 (7.74..7.87 bits) and
    // clears it everywhere. Both are pinned here because the classifier that
    // consumes the threshold (§4.6 item 7, PR 7) inherits the interaction: on
    // files under 1 MiB, where §3.4's rule pins W to its 256-byte floor,
    // incompressible data only sometimes reaches `HighEntropy`.
    let noise = run_serial(&pseudo_random(7, 4_096));
    assert_eq!(noise.entropy.window, 256);
    assert_eq!(noise.entropy.values_q.iter().min(), Some(&3_605));
    assert_eq!(noise.entropy.values_q.iter().max(), Some(&3_731));
    assert_eq!(
        noise
            .entropy
            .values_q
            .iter()
            .filter(|value| **value >= HIGH_ENTROPY_Q)
            .count(),
        5
    );
    let wide = run_serial(&pseudo_random(7, 4 * 1024 * 1024));
    assert_eq!(wide.entropy.window, 1_024);
    for value in &wide.entropy.values_q {
        assert!(
            *value > HIGH_ENTROPY_Q,
            "wide noise window measured {value}"
        );
        assert!(*value <= ENTROPY_Q_MAX);
    }
}

/// The external oracle for §4.3's *formula* (§11.8).
///
/// Every other entropy test in the tree shares something with the code under
/// test: the table test shares the quantity, and
/// `entropy_matches_an_independently_evaluated_formula` below shares the
/// formula and the table. These five windows share nothing. Each `512·H` was
/// computed outside this repository in 60-digit decimal arithmetic, where
/// floats are allowed and none were used, and only the rounded result is
/// carried here — so a wrong term, a wrong denominator or a wrong scale in
/// §4.3's evaluation moves every one of them.
///
/// | window (256 bytes) | 512·H, 60-digit decimal | expected `q` |
/// |---|---|---|
/// | 200×`a` + 56×`b` | 388.033772819658461670243892878… | 388 |
/// | 128×`a` + 128×`b` | 512 (exact) | 512 |
/// | 100×`a` + 100×`b` + 56×`c` | 788.033772819658461670243892878… | 788 |
/// | counts 1..=16 over 16 values + 120 of a 17th | 1533.626786274720636173737191296… | 1534 |
/// | 255 distinct values, one of them twice | 4092 (exact) | 4092 |
///
/// Two of the five are exact halves of nothing — 512 and 4,092 are reachable
/// in closed form (`H = 1` bit, `H = 8 − 2/256` bits) — and two more sit
/// 0.0338 above an integer, which is where a scale error would show first.
#[test]
fn externally_computed_entropy_vectors() {
    /// A 256-byte window built from `(byte value, count)` pairs.
    fn window(spec: &[(u8, usize)]) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(256);
        for (value, count) in spec {
            bytes.extend(std::iter::repeat_n(*value, *count));
        }
        assert_eq!(bytes.len(), 256, "the vectors are one 256-byte window each");
        bytes
    }

    // counts 1..=16 over byte values 0..=15, plus 120 of value 200.
    let mut graded: Vec<(u8, usize)> = (0..16u8)
        .map(|value| (value, usize::from(value) + 1))
        .collect();
    graded.push((200, 120));
    // 255 distinct values, one of them twice.
    let mut nearly_uniform: Vec<(u8, usize)> = vec![(0, 2)];
    nearly_uniform.extend((1..=254u8).map(|value| (value, 1)));

    /// One vector: a name, the window's `(byte value, count)` shape, and the
    /// `q` an outside computation says it has.
    struct Vector {
        name: &'static str,
        spec: Vec<(u8, usize)>,
        expected: u16,
    }
    let vector = |name, spec, expected| Vector {
        name,
        spec,
        expected,
    };

    let vectors = [
        vector("200a+56b", vec![(b'a', 200), (b'b', 56)], 388),
        vector("128a+128b", vec![(b'a', 128), (b'b', 128)], 512),
        vector(
            "100a+100b+56c",
            vec![(b'a', 100), (b'b', 100), (b'c', 56)],
            788,
        ),
        vector("counts 1..=16 + 120", graded, 1_534),
        vector("255 distinct, one twice", nearly_uniform, 4_092),
    ];

    for Vector {
        name,
        spec,
        expected,
    } in vectors
    {
        let data = window(&spec);
        let pass = run_serial(&data);
        assert_eq!(
            pass.entropy.values_q,
            vec![expected],
            "{name}: §4.3's evaluation disagrees with the external oracle"
        );
        // The parallel path is the same number by construction, but this is
        // the one test where the number itself is externally known.
        assert_eq!(run(&data).entropy.values_q, vec![expected], "{name}");
    }
}

/// The §4.3 formula, evaluated independently of the pass: histogram by hand,
/// `log2_q16` from the reference implementation, quantization through the
/// shared helper. Catches an error in how the pass assembles the sum over
/// windows — but not an error in the formula itself, which is what
/// [`externally_computed_entropy_vectors`] is for.
#[test]
fn entropy_matches_an_independently_evaluated_formula() {
    for (name, data) in corpus() {
        let pass = run_serial(&data);
        let entropy_windows = Curve::entropy_for(data.len() as u64).windows(data.len() as u64);
        for (index, (start, end)) in entropy_windows.enumerate() {
            let mut histogram = [0u64; 256];
            for byte in &data[start as usize..end as usize] {
                histogram[usize::from(*byte)] += 1;
            }
            let n = end - start;
            let mut sum = 0u64;
            for count in histogram {
                sum += count * u64::from(log2_q16(count));
            }
            let num = n * u64::from(log2_q16(n)) - sum;
            let expected = crate::features::quant::entropy_q_from_log2_sum(num, n).expect("n > 0");
            assert_eq!(
                pass.entropy.values_q[index], expected,
                "{name}: window {index} ({start}..{end})"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// The byte-value curve (§3.4.1) and the rollup that produces it (§4.2)
// ---------------------------------------------------------------------------

/// The rollup's output against a per-window recomputation from the file's own
/// bytes: for every shape in the corpus, every window's `(mean, mad2)` is what
/// §3.4.1's arithmetic gives for exactly the bytes that window covers.
///
/// This is the assembly check — windows, the merged tail, the roll-up into the
/// coarser histogram. The *arithmetic* is checked against a rational reference
/// in `features::bytes`, and the two share nothing but the schema type.
#[test]
fn the_value_curve_is_its_windows_recomputed() {
    for (name, data) in corpus() {
        let size = data.len() as u64;
        let pass = run_serial(&data);
        let pairs = pass.value_curve.values().expect("decodes");
        let curve = Curve::value_for(size);
        assert_eq!(pairs.len() as u64, curve.count, "{name}");
        for (index, (start, end)) in curve.windows(size).enumerate() {
            let mut histogram = [0u64; 256];
            for byte in &data[start as usize..end as usize] {
                histogram[usize::from(*byte)] += 1;
            }
            let expected = ValueCurve::window_values(&histogram).expect("non-empty window");
            assert_eq!(
                pairs[index], expected,
                "{name}: value window {index} ({start}..{end})"
            );
        }
    }
}

/// The values themselves, on windows whose answer can be read off by hand —
/// so that a rollup that silently emitted the *coarse* histogram's pair, or
/// reset at the wrong boundary, is caught by a number rather than by a
/// tautology.
#[test]
fn value_windows_hit_the_documented_values() {
    // 16 bytes of zeros, then 16 of 0xff: W_v = 16, so two windows that carry
    // no deviation at all, at the two ends of the value range.
    let mut data = vec![0u8; 16];
    data.extend([0xffu8; 16]);
    let pass = run_serial(&data);
    assert_eq!(pass.value_curve.window, 16);
    assert_eq!(pass.value_curve.values().unwrap(), vec![(0, 0), (255, 0)]);

    // One window split evenly between the extremes: mean 128 (round half up),
    // mad2 = 2 × 127.5 rounded = 255 — the extremal pair of §3.4.1, reached
    // here through the pass rather than through the arithmetic directly.
    let mut split = vec![0u8; 8];
    split.extend([0xffu8; 8]);
    let pass = run_serial(&split);
    assert_eq!(pass.value_curve.values().unwrap(), vec![(128, 255)]);

    // A file shorter than one window is one window (the tiny-file rule), and
    // an empty file has no windows at all. Here mean = 60/3 = 20 exactly and
    // mad2 = round_half_up(2 · 20 / 3) = round_half_up(13.33) = 13.
    let pass = run_serial(&[10u8, 20, 30]);
    assert_eq!(pass.value_curve.window, 16);
    assert_eq!(pass.value_curve.values().unwrap(), vec![(20, 13)]);
    let empty = run_serial(&[]);
    assert!(empty.value_curve.is_empty());
    assert_eq!(empty.value_curve.window, 16);
}

/// §3.4.1's ordering swap, driven rather than argued: above 4 GiB the value
/// curve is the *coarser* of the two, so the rollup maintains the histogram at
/// the entropy window and accumulates into the value window. The input that
/// produces that geometry is 4 GiB, which no test may allocate, so the
/// geometry is fabricated over a small buffer and both curves are compared
/// against a per-window recomputation.
#[test]
fn value_curve_and_entropy_swap_roles_above_four_gibibytes() {
    let data = pseudo_random(41, 1_024 + 37);
    let size = data.len() as u64;

    // Both orderings of the same file, plus the equal-width case at which the
    // two rules cross (§3.4.1: exactly 4 GiB).
    let geometries = [
        ("value finer", 64u64, 16u64),
        ("equal widths", 32, 32),
        ("value coarser", 16, 128),
    ];
    for (label, entropy_width, value_width) in geometries {
        let curves = Curves {
            entropy: fabricate(entropy_width, size),
            value: fabricate(value_width, size),
            file_size: size,
        };
        let pass = run_serial_with(&data, curves);
        assert_eq!(pass.entropy.window, entropy_width as u32, "{label}");
        assert_eq!(pass.value_curve.window, value_width as u32, "{label}");

        // Entropy, window by window.
        assert_eq!(
            pass.entropy.values_q.len() as u64,
            curves.entropy.count,
            "{label}"
        );
        for (index, (start, end)) in curves.entropy.windows(size).enumerate() {
            let mut histogram = [0u64; 256];
            for byte in &data[start as usize..end as usize] {
                histogram[usize::from(*byte)] += 1;
            }
            assert_eq!(
                pass.entropy.values_q[index],
                entropy_q(&histogram, end - start),
                "{label}: entropy window {index}"
            );
        }
        // …and the value curve, window by window.
        let pairs = pass.value_curve.values().expect("decodes");
        assert_eq!(pairs.len() as u64, curves.value.count, "{label}");
        for (index, (start, end)) in curves.value.windows(size).enumerate() {
            let mut histogram = [0u64; 256];
            for byte in &data[start as usize..end as usize] {
                histogram[usize::from(*byte)] += 1;
            }
            assert_eq!(
                pairs[index],
                ValueCurve::window_values(&histogram).expect("non-empty"),
                "{label}: value window {index}"
            );
        }
        // The chunked pass agrees with the serial one under the swapped
        // ordering too — which is where a chunk boundary landing inside a
        // coarse window would show.
        for target in [16u64, 64, 256, 1_024] {
            assert!(
                run_chunked_with(&data, curves, target, false) == pass,
                "{label}: chunking at {target} changed the result"
            );
            assert!(
                run_chunked_with(&data, curves, target, true) == pass,
                "{label}: the parallel pass differs at chunk target {target}"
            );
        }
    }
}

/// A curve of an arbitrary width over a file, with §3.4's tail and tiny-file
/// rules — the geometry a real `file_size` would have produced.
fn fabricate(width: u64, file_size: u64) -> Curve {
    let full = file_size / width;
    let rem = file_size % width;
    let count = if rem == 0 || (full >= 1 && rem < width / 4) {
        full
    } else {
        full + 1
    };
    Curve { width, count }
}

#[test]
fn the_curve_matches_the_schema_geometry() {
    for (name, data) in corpus() {
        let size = data.len() as u64;
        let pass = run_serial(&data);
        assert_eq!(
            pass.entropy.window,
            EntropyCurve::window_size_for(size),
            "{name}"
        );
        assert_eq!(
            pass.entropy.values_q.len() as u64,
            EntropyCurve::window_count_for(size),
            "{name}"
        );
        assert_eq!(
            pass.value_curve.window,
            ValueCurve::window_size_for(size),
            "{name}"
        );
        assert_eq!(
            pass.value_curve.len().expect("decodes") as u64,
            ValueCurve::window_count_for(size),
            "{name}"
        );
        // §3.4.1's bound, on real pass output rather than on the rule alone.
        assert!(
            pass.value_curve.values_b64.len() <= VALUE_CURVE_MAX_BASE64_BYTES,
            "{name}: {} encoded bytes",
            pass.value_curve.values_b64.len()
        );
        assert_eq!(
            pass.trigram.stride,
            TrigramCloud::stride_for(size),
            "{name}"
        );
        assert_eq!(
            pass.trigram.points().expect("decodes").len() as u64,
            TrigramCloud::point_count_for(size),
            "{name}"
        );
        assert_eq!(
            pass.digram.counts().expect("decodes").len(),
            DIGRAM_CELLS,
            "{name}"
        );
    }
}

// ---------------------------------------------------------------------------
// Digram and trigram content
// ---------------------------------------------------------------------------

#[test]
fn digram_counts_every_adjacent_pair_once() {
    let data = b"aabbaab".to_vec();
    let counts = run_serial(&data).digram.counts().expect("decodes");
    let mut expected = vec![0u32; DIGRAM_CELLS];
    for pair in data.windows(2) {
        expected[DigramField::cell_index(pair[0], pair[1])] += 1;
    }
    assert_eq!(counts, expected);
    assert_eq!(counts.iter().map(|c| u64::from(*c)).sum::<u64>(), 6);
    assert_eq!(counts[DigramField::cell_index(b'a', b'a')], 2);
    assert_eq!(counts[DigramField::cell_index(b'a', b'b')], 2);
    assert_eq!(counts[DigramField::cell_index(b'b', b'a')], 1);
    assert_eq!(counts[DigramField::cell_index(b'b', b'b')], 1);

    // A file shorter than two bytes has no pairs, and still carries the dense
    // grid `Features::verify` requires.
    for short in [Vec::new(), vec![7u8]] {
        let counts = run_serial(&short).digram.counts().expect("decodes");
        assert_eq!(counts.len(), DIGRAM_CELLS);
        assert!(counts.iter().all(|c| *c == 0));
    }
}

#[test]
fn trigram_points_are_the_stride_offsets() {
    let data = pseudo_random(11, 1_000);
    let cloud = run_serial(&data).trigram;
    assert_eq!(cloud.stride, 1);
    let points = cloud.points().expect("decodes");
    assert_eq!(points.len(), 998);
    for (index, point) in points.iter().enumerate() {
        assert_eq!(*point, [data[index], data[index + 1], data[index + 2]]);
    }

    // Past the cap the stride grows and the offsets step by it.
    let data = pseudo_random(12, 600_000);
    let cloud = run_serial(&data).trigram;
    assert_eq!(cloud.stride, 3);
    let points = cloud.points().expect("decodes");
    assert_eq!(points.len() as u64, TrigramCloud::point_count_for(600_000));
    for (index, point) in points.iter().enumerate() {
        let offset = index * 3;
        assert_eq!(*point, [data[offset], data[offset + 1], data[offset + 2]]);
    }
}

// ---------------------------------------------------------------------------
// Runs (§3.6 classes 9 and 10)
// ---------------------------------------------------------------------------

#[test]
fn runs_are_maximal_and_meet_the_minimum_length() {
    let mut data = Vec::new();
    data.extend_from_slice(&[1u8; 15]); // one short of the minimum: not a run
    data.extend_from_slice(&[0u8; 16]); // exactly the minimum: a zero run
    data.extend_from_slice(&[0xccu8; 40]); // a pad run
    data.extend_from_slice(&[0xcdu8; 3]);
    data.extend_from_slice(&[0u8; 100]); // another zero run
    let runs = run_serial(&data).runs;
    assert_eq!(
        runs,
        vec![
            ByteRun {
                start: 15,
                len: 16,
                value: 0
            },
            ByteRun {
                start: 31,
                len: 40,
                value: 0xcc
            },
            ByteRun {
                start: 74,
                len: 100,
                value: 0
            },
        ]
    );
    assert_eq!(runs[0].class(), ByteClass::ZeroRun);
    assert_eq!(runs[1].class(), ByteClass::PadRun);
    assert_eq!(runs[2].end(), 174);

    // A run reaching EOF is closed, and a uniform file is exactly one run.
    let uniform = run_serial(&[0x90u8; 4_096]).runs;
    assert_eq!(
        uniform,
        vec![ByteRun {
            start: 0,
            len: 4_096,
            value: 0x90
        }]
    );
    assert!(run_serial(&[]).runs.is_empty());
    assert!(run_serial(&[0u8; 15]).runs.is_empty());
}

/// A run longer than a chunk, a run straddling one boundary, and a run that is
/// only long enough *because* it straddles one — the three cases the merge's
/// head/tail stitching exists for.
#[test]
fn runs_are_stitched_across_chunk_boundaries() {
    // Chunk target of 4 KiB over a 256-byte window: 16 windows per chunk.
    let target = 4 * 1024;
    let mut data = pseudo_random(21, 4 * 1024 - 8);
    data.extend(std::iter::repeat_n(0u8, 16)); // 8 bytes either side of the boundary
    data.extend(pseudo_random(22, 4 * 1024 - 8));
    data.extend(std::iter::repeat_n(0xffu8, 12 * 1024)); // spans three chunks
    data.extend(pseudo_random(23, 1_000));

    let chunked = run_chunked(&data, target, true);
    let serial = run_serial(&data);
    assert_eq!(chunked.runs, serial.runs);
    assert!(chunked.runs.contains(&ByteRun {
        start: 4 * 1024 - 8,
        len: 16,
        value: 0,
    }));
    assert!(chunked.runs.contains(&ByteRun {
        start: 8 * 1024,
        len: 12 * 1024,
        value: 0xff,
    }));
    // More than one chunk actually ran, or the test proves nothing.
    assert!(
        ChunkPlan::new(Curves::for_file(data.len() as u64), target)
            .chunks
            .len()
            >= 4
    );
}

// ---------------------------------------------------------------------------
// The determinism property (§4.2, §10 mechanism 5)
// ---------------------------------------------------------------------------

/// The parallel pass must equal the serial pass **exactly**, for every shape,
/// at every chunk geometry, at every thread count. Not "up to rounding" — the
/// same bytes.
#[test]
fn serial_and_parallel_agree() {
    // Chunk targets deliberately smaller than the 1 MiB default so the corpus
    // is genuinely split; 1 MiB itself is included for the real geometry.
    let targets = [256u64, 1_024, 4_096, 65_536, CHUNK_TARGET_BYTES];
    for (name, data) in corpus() {
        let expected = run_serial(&data);
        for target in targets {
            let chunked_serially = run_chunked(&data, target, false);
            assert!(
                chunked_serially == expected,
                "{name}: chunking at {target} changed the result"
            );
            let parallel = run_chunked(&data, target, true);
            assert!(
                parallel == expected,
                "{name}: the parallel pass differs at chunk target {target}"
            );
        }
    }
}

/// The same, across thread counts: a scheduler that merges in completion order
/// would show up here and nowhere in a single-threaded test run.
#[test]
fn thread_count_does_not_change_the_result() {
    let cases = [
        (
            "mixed regions",
            corpus().pop().expect("corpus is not empty").1,
        ),
        ("noise, 300 KiB", pseudo_random(31, 300 * 1024)),
    ];
    for (name, data) in cases {
        let expected = run_serial(&data);
        for threads in [1usize, 2, 3, 8] {
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(threads)
                .build()
                .expect("building a rayon pool");
            let produced = pool.install(|| run_chunked(&data, 4_096, true));
            assert!(
                produced == expected,
                "{name}: {threads} threads changed the result"
            );
        }
    }
}

/// Two runs in one process, byte for byte — the cheap half of the determinism
/// promise (§10). The cross-process half is the CLI's, in
/// `exeviz-cli/tests/features_cli.rs`.
#[test]
fn repeated_runs_are_identical() {
    for (name, data) in corpus() {
        let first = run(&data);
        let second = run(&data);
        assert!(first == second, "{name}: two runs differ");
    }
}
