//! The fused O(n) byte pass (design §4.2, §4.3).
//!
//! One traversal of the mapped file computes every Tier 1 feature at once:
//! the entropy curve (§3.4 geometry, §4.3 fixed-point arithmetic), the
//! byte-value curve (§3.4.1), the dense digram field, the stride-sampled
//! trigram cloud, and the zero/pad runs the classifier consumes at §4.6
//! precedence 6. This pass is the performance floor (§12.2) — the file is read
//! exactly once, for all of Tier 1 together, and nothing else in the pipeline
//! may re-read it.
//!
//! # Two curves, one histogram (§4.2)
//!
//! The value curve costs no extra traversal and no extra memory, because both
//! curves are read out of **one** 256-bin histogram. `W_e` (§3.4) and `W_v`
//! (§3.4.1) are both powers of two aligned to offset 0, so one always divides
//! the other: the rollup maintains the histogram at the finer of the two,
//! emits and resets it at each of that window's boundaries, and accumulates it
//! into a running histogram for the coarser window, emitted and reset at
//! *its* boundaries. Entropy needs the counts (§4.3); the value curve needs
//! `Σ_v v·c_v` and then `Σ_v c_v·|v − mean|`, both single sweeps over the bins
//! the window actually touched. The two curves' tail-merge rules are applied
//! independently, which is the only place the nesting is not exact and where
//! the coarse histogram simply keeps accumulating.
//!
//! Which curve is the finer one is **not** fixed: `W_v` overtakes `W_e` at
//! exactly 4 GiB (§3.4.1), so the pass asks rather than assumes, and
//! `value_curve_and_entropy_swap_roles_above_four_gibibytes` drives the
//! swapped ordering on a small buffer with fabricated geometry, since the real
//! input that produces it does not fit in a test.
//!
//! # Two implementations, deliberately
//!
//! [`run_serial`] is a plain single-threaded traversal and is the
//! specification: windows in file order, digrams over every adjacent pair,
//! trigrams at the stride offsets, runs coalesced across the whole file.
//! [`run`] is the chunked, rayon-parallel form of §4.2, and it must produce a
//! **bit-identical** [`BytePass`]. That equality is test-enforced
//! (§11.8) over a corpus of shapes, at several thread counts and several chunk
//! geometries, because it is the only thing standing between deterministic
//! output and a scheduler-dependent sidecar.
//!
//! # Why the parallel form can be identical at all
//!
//! * **Partition by index, merge in index order** (§10 mechanism 5). Chunk
//!   boundaries are a function of `file_size` alone — a whole number of
//!   entropy windows per chunk — so no scheduler decision reaches the output.
//!   Per-chunk results are collected in index order and merged on the calling
//!   thread; nothing is folded in completion order.
//! * **A fixed two-byte overlap, owned by the lower-indexed chunk.** A digram
//!   at the last byte of chunk `i` reads the first byte of chunk `i + 1`, and a
//!   trigram two of them; chunk `i` owns both, so every pair and triple is
//!   counted exactly once no matter how the chunks are scheduled.
//! * **Runs are stitched, not truncated.** A run of identical bytes may cross
//!   any number of chunk boundaries, so each chunk reports its leading and
//!   trailing fragments *unfiltered* and the merge joins them before applying
//!   the ≥ [`MIN_RUN_BYTES`] rule. A 4 MiB zero region is one run, not four.
//! * **Saturating addition is associative** on non-negative integers
//!   (`min(min(a+b, M) + c, M) == min(a+b+c, M)`), so merging digram partials
//!   cannot depend on grouping either — the index-ordered merge is belt to
//!   that brace rather than the only thing holding it up.
//!
//! # Invariant B2 (§2.2) in this module
//!
//! No float appears here, and none can: entropy comes from the committed
//! `log2q` table (a private module — it is data, not API) and the integer
//! quantizer in [`quant`]. The lint wall bans the std
//! transcendentals outright (§10 mechanism 11), and there is nothing in this
//! module for them to be called on.

use rayon::prelude::*;

use crate::features::limits::DIGRAM_CELLS;
use crate::features::quant;
use crate::features::{ByteClass, DigramField, EntropyCurve, TrigramCloud, ValueCurve};

mod log2q;
#[cfg(test)]
mod reference;
#[cfg(test)]
mod tests;

use log2q::{LOG2Q, LOG2Q_LEN};

/// Shortest run of identical bytes that becomes a `ZeroRun`/`PadRun` (§3.6).
pub const MIN_RUN_BYTES: u64 = 16;

/// Nominal chunk size for the parallel pass (§4.2). The real chunk is the
/// smallest whole number of entropy windows at or above this.
pub const CHUNK_TARGET_BYTES: u64 = 1 << 20;

/// Most chunks one pass will split into.
///
/// Chunk geometry cannot change the result — that is what the serial-equality
/// test proves — so it is free to serve memory instead. Each in-flight chunk
/// holds a dense 256 KiB digram partial, and the merge wants them all at once
/// (in index order), so an unbounded chunk count would make peak memory scale
/// with the input: a 4 GiB file at 1 MiB chunks would be 1 TiB of partials.
/// Past this many chunks the pass grows the chunk instead, capping partials at
/// 64 MiB while keeping every core busy.
pub const MAX_CHUNKS: usize = 256;

/// One run of ≥ [`MIN_RUN_BYTES`] identical bytes (§3.6 classes 9 and 10).
///
/// Runs are the one product of this pass with no cap of its own: a file of
/// alternating 16-byte runs yields `file_size / 16` of them, which is bounded
/// by the input and by nothing else — the same honest exception §12.4 records
/// for the class map they feed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ByteRun {
    /// File offset of the first byte.
    pub start: u64,
    /// Length in bytes; always ≥ [`MIN_RUN_BYTES`].
    pub len: u64,
    /// The repeated byte.
    pub value: u8,
}

impl ByteRun {
    /// One past the last byte.
    #[must_use]
    pub fn end(&self) -> u64 {
        self.start.saturating_add(self.len)
    }

    /// The §3.6 class this run carries: `ZeroRun` for zero bytes, `PadRun` for
    /// any other repeated value (0xCC, 0x90, …).
    ///
    /// Which class a byte *ends up* with is §4.6's precedence question, not
    /// this one: a zero run inside a header is `Header`. This says only what
    /// the run itself is.
    #[must_use]
    pub fn class(&self) -> ByteClass {
        if self.value == 0 {
            ByteClass::ZeroRun
        } else {
            ByteClass::PadRun
        }
    }
}

/// Everything the fused pass produces (§4.2).
///
/// Four of the five fields are finished schema values; `runs` is the one
/// product with no schema field of its own — §4.6's classifier turns it into
/// class-map records, at the precedence the rest of the pipeline decides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BytePass {
    /// Quantized entropy per window, in file-offset order (§3.4).
    pub entropy: EntropyCurve,
    /// Per-window mean byte value and mad2, in file-offset order (§3.4.1).
    pub value_curve: ValueCurve,
    /// The dense 256×256 digram grid (§3.4).
    pub digram: DigramField,
    /// The stride-sampled trigram cloud (§3.4).
    pub trigram: TrigramCloud,
    /// Zero and pad runs, in file-offset order, each ≥ [`MIN_RUN_BYTES`]
    /// bytes and maximal (adjacent runs never share a value).
    pub runs: Vec<ByteRun>,
}

/// Run the fused pass, in parallel (§4.2).
///
/// Deterministic: the result is bit-identical to [`run_serial`] for every
/// input, at every thread count, and does not depend on how rayon schedules
/// the chunks.
#[must_use]
pub fn run(data: &[u8]) -> BytePass {
    run_chunked(data, CHUNK_TARGET_BYTES, true)
}

/// Run the fused pass on one thread — the specification [`run`] must match.
#[must_use]
pub fn run_serial(data: &[u8]) -> BytePass {
    run_serial_with(data, Curves::for_file(data.len() as u64))
}

/// [`run_serial`] with explicit geometry, so a test can put `W_v` above `W_e`
/// (the > 4 GiB regime of §3.4.1) without a > 4 GiB input.
fn run_serial_with(data: &[u8], curves: Curves) -> BytePass {
    let file_size = curves.file_size;
    let fine = curves.fine();
    let mut rollup = Rollup::new(curves, 0);
    let mut digram = vec![0u32; DIGRAM_CELLS];
    let mut runs = RunBuilder::default();

    for index in 0..fine.count {
        let (start, end) = fine.range(index, file_size);
        for (offset, byte, next) in bytes_of(data, start, end) {
            rollup.push_byte(byte);
            if let Some(next) = next {
                let cell = DigramField::cell_index(byte, next);
                digram[cell] = digram[cell].saturating_add(1);
            }
            runs.push_byte(offset, byte);
        }
        rollup.close_window(start, end);
    }
    runs.finish();
    let Emitted { entropy, value } = rollup.finish();

    BytePass {
        entropy: EntropyCurve {
            window: curves.entropy.width_u32(),
            values_q: entropy,
        },
        value_curve: ValueCurve::from_pairs(curves.value.width_u32(), &value),
        digram: pack_digram(&digram),
        trigram: sample_trigrams(data, 0, file_size),
        runs: runs.into_runs(),
    }
}

/// The pass with an explicit chunk target, so tests can move the boundaries
/// into awkward places (the middle of a run, the middle of the merged tail
/// window) without waiting for a 1 MiB input.
fn run_chunked(data: &[u8], chunk_target: u64, parallel: bool) -> BytePass {
    run_chunked_with(
        data,
        Curves::for_file(data.len() as u64),
        chunk_target,
        parallel,
    )
}

fn run_chunked_with(data: &[u8], curves: Curves, chunk_target: u64, parallel: bool) -> BytePass {
    let file_size = curves.file_size;
    let plan = ChunkPlan::new(curves, chunk_target);
    if plan.chunks.len() <= 1 {
        // One chunk is the serial pass with extra bookkeeping; take the
        // specification directly rather than a copy of it.
        return run_serial_with(data, curves);
    }

    let partials: Vec<ChunkResult> = if parallel {
        plan.chunks
            .par_iter()
            .map(|chunk| chunk_pass(data, curves, chunk))
            .collect()
    } else {
        plan.chunks
            .iter()
            .map(|chunk| chunk_pass(data, curves, chunk))
            .collect()
    };

    // Merge on the calling thread, in index order (§4.2, §10 mechanism 5).
    let mut values_q = Vec::with_capacity(curves.entropy.count as usize);
    let mut pairs = Vec::with_capacity(curves.value.count as usize);
    let mut digram = vec![0u32; DIGRAM_CELLS];
    let mut points = Vec::new();
    let mut runs = RunMerger::default();
    for (chunk, partial) in plan.chunks.iter().zip(&partials) {
        values_q.extend_from_slice(&partial.emitted.entropy);
        pairs.extend_from_slice(&partial.emitted.value);
        for (cell, count) in digram.iter_mut().zip(&partial.digram) {
            *cell = cell.saturating_add(*count);
        }
        points.extend_from_slice(&partial.points);
        runs.absorb(chunk.start, &partial.runs);
    }
    runs.finish();

    BytePass {
        entropy: EntropyCurve {
            window: curves.entropy.width_u32(),
            values_q,
        },
        value_curve: ValueCurve::from_pairs(curves.value.width_u32(), &pairs),
        digram: pack_digram(&digram),
        trigram: TrigramCloud::from_points(TrigramCloud::stride_for(file_size), &points),
        runs: runs.into_runs(),
    }
}

// ---------------------------------------------------------------------------
// Window geometry (§3.4, §3.4.1)
// ---------------------------------------------------------------------------

/// One curve's window geometry: a power-of-two nominal width and the window
/// count the schema's rule gives for this file.
///
/// Both fields are read from the schema types rather than restated, so the
/// pass and `Features::verify` cannot disagree about the geometry: the last
/// window runs to `file_size`, which expresses the `W/4` tail merge and the
/// tiny-file rule without either being a special case here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Curve {
    width: u64,
    count: u64,
}

impl Curve {
    /// §3.4's entropy geometry for a file.
    fn entropy_for(file_size: u64) -> Self {
        Curve {
            width: u64::from(EntropyCurve::window_size_for(file_size)),
            count: EntropyCurve::window_count_for(file_size),
        }
    }

    /// §3.4.1's value geometry for the same file.
    fn value_for(file_size: u64) -> Self {
        Curve {
            width: u64::from(ValueCurve::window_size_for(file_size)),
            count: ValueCurve::window_count_for(file_size),
        }
    }

    /// The `[start, end)` file range of window `index`.
    fn range(&self, index: u64, file_size: u64) -> (u64, u64) {
        let start = index.saturating_mul(self.width);
        let end = if index + 1 >= self.count {
            file_size
        } else {
            start.saturating_add(self.width)
        };
        (start, end.max(start))
    }

    /// Every window's range, in file-offset order. The pass walks the fine
    /// curve by index; this is the shape the tests re-derive it in.
    #[cfg(test)]
    fn windows(self, file_size: u64) -> impl Iterator<Item = (u64, u64)> {
        (0..self.count).map(move |index| self.range(index, file_size))
    }

    /// The width as the schema carries it. Saturating rather than panicking:
    /// §3.4.1's rule already saturates at `VALUE_WINDOW_MAX`, and a fabricated
    /// geometry in a test must not be able to abort the pass (§9.6).
    fn width_u32(&self) -> u32 {
        u32::try_from(self.width).unwrap_or(u32::MAX)
    }
}

/// Both curves' geometry for one file (§4.2).
///
/// Which of the two is finer is a property of the input size, not a constant:
/// below 4 GiB the value curve is finer by roughly an order of magnitude, at
/// 4 GiB they are equal, and above it `W_e`'s 64 KiB clamp makes the value
/// curve the coarser one (§3.4.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Curves {
    entropy: Curve,
    value: Curve,
    file_size: u64,
}

impl Curves {
    fn for_file(file_size: u64) -> Self {
        Curves {
            entropy: Curve::entropy_for(file_size),
            value: Curve::value_for(file_size),
            file_size,
        }
    }

    /// Is the value curve the finer of the two? Ties go to the value curve,
    /// which costs nothing: at `W_v == W_e` the two geometries are identical.
    fn value_is_fine(&self) -> bool {
        self.value.width <= self.entropy.width
    }

    /// The curve the histogram is maintained at (§4.2).
    fn fine(&self) -> Curve {
        if self.value_is_fine() {
            self.value
        } else {
            self.entropy
        }
    }

    /// The curve the fine histogram is accumulated into.
    fn coarse(&self) -> Curve {
        if self.value_is_fine() {
            self.entropy
        } else {
            self.value
        }
    }
}

// ---------------------------------------------------------------------------
// The histogram rollup (§4.2)
// ---------------------------------------------------------------------------

/// What one traversal emitted: entropy per §3.4 window, `(mean, mad2)` per
/// §3.4.1 window, both in file-offset order.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
struct Emitted {
    entropy: Vec<u16>,
    value: Vec<(u8, u8)>,
}

/// Reads both curves out of one 256-bin histogram (§4.2).
///
/// The finer window's histogram is kept **sparse** — `present` lists the bins
/// it has touched — for a measured reason rather than a stylistic one: `W_v`
/// is 16 bytes for every input up to 1 MiB, and sweeping all 256 bins three
/// times per window (mean, deviation, roll-up) would cost 48 bin operations
/// per input byte. Over the touched bins it costs at most three, and a 16-byte
/// window can touch no more than sixteen. The dense sweeps that remain are the
/// coarse window's, which are bounded by the coarse window count.
#[derive(Debug)]
struct Rollup {
    curves: Curves,
    value_is_fine: bool,
    /// The finer window's histogram, reset at each of its boundaries.
    fine: [u64; 256],
    /// The bins `fine` currently holds, in first-touch order. Order does not
    /// reach the output: every sum over it is exact integer addition.
    present: Vec<u8>,
    /// The coarser window's histogram, reset at each of *its* boundaries.
    coarse: [u64; 256],
    /// Bytes accumulated into `coarse` so far — §4.3 wants the window's
    /// *actual* byte count, which the tail rule makes not always `W`.
    coarse_bytes: u64,
    /// The coarse window currently accumulating, and where it ends.
    coarse_index: u64,
    coarse_end: u64,
    emitted: Emitted,
}

impl Rollup {
    /// A rollup positioned at `first_fine_window`, which a chunk's first
    /// window is and the serial pass's is 0.
    fn new(curves: Curves, first_fine_window: u64) -> Self {
        let fine = curves.fine();
        let coarse = curves.coarse();
        let start = first_fine_window.saturating_mul(fine.width);
        // Chunk boundaries are whole *coarse* windows (`ChunkPlan`), so this
        // division is exact and the chunk owns the whole coarse window.
        let coarse_index = start.checked_div(coarse.width).unwrap_or(0);
        let coarse_end = coarse.range(coarse_index, curves.file_size).1;
        Rollup {
            curves,
            value_is_fine: curves.value_is_fine(),
            fine: [0; 256],
            present: Vec::with_capacity(256),
            coarse: [0; 256],
            coarse_bytes: 0,
            coarse_index,
            coarse_end,
            emitted: Emitted::default(),
        }
    }

    fn push_byte(&mut self, byte: u8) {
        let bin = &mut self.fine[usize::from(byte)];
        if *bin == 0 {
            self.present.push(byte);
        }
        *bin += 1;
    }

    /// Close the fine window `[start, end)`: emit its own curve's value, roll
    /// its histogram into the coarse one, and close the coarse window too if
    /// this offset is one of its boundaries.
    fn close_window(&mut self, start: u64, end: u64) {
        let bytes = end.saturating_sub(start);
        if self.value_is_fine {
            if let Some(pair) = self.value_pair_sparse() {
                self.emitted.value.push(pair);
            }
        } else {
            self.emitted.entropy.push(entropy_q(&self.fine, bytes));
        }
        for &value in &self.present {
            let index = usize::from(value);
            self.coarse[index] += self.fine[index];
            self.fine[index] = 0;
        }
        self.present.clear();
        self.coarse_bytes += bytes;
        // §3.4 and §3.4.1 apply their tail rules independently, so the coarse
        // window may run past a fine boundary — that is the one place the
        // nesting is not exact, and the accumulation simply continues. The
        // reverse cannot happen: every interior coarse boundary is a multiple
        // of the coarse width, hence of the fine width, and the only interior
        // multiple a merged fine tail could swallow is one the coarse curve's
        // own tail rule merges as well.
        if end >= self.coarse_end {
            debug_assert_eq!(end, self.coarse_end, "a coarse boundary was skipped");
            self.close_coarse();
        }
    }

    fn close_coarse(&mut self) {
        if self.value_is_fine {
            self.emitted
                .entropy
                .push(entropy_q(&self.coarse, self.coarse_bytes));
        } else if let Some(pair) = ValueCurve::window_values(&self.coarse) {
            self.emitted.value.push(pair);
        }
        self.coarse.fill(0);
        self.coarse_bytes = 0;
        self.coarse_index += 1;
        self.coarse_end = self
            .curves
            .coarse()
            .range(self.coarse_index, self.curves.file_size)
            .1;
    }

    /// §3.4.1's pair over the bins this fine window touched.
    fn value_pair_sparse(&self) -> Option<(u8, u8)> {
        ValueCurve::window_values_over(
            self.present
                .iter()
                .map(|&value| (value, self.fine[usize::from(value)])),
        )
    }

    fn finish(mut self) -> Emitted {
        // Unreachable for a whole file or a whole chunk — both end on a coarse
        // boundary — but dropping a half-accumulated window would show up as a
        // window-count mismatch in `Features::verify` rather than here, so it
        // is closed instead (§9.6: diagnosable, never a panic).
        if self.coarse_bytes > 0 {
            debug_assert!(false, "a chunk ended inside a coarse window");
            self.close_coarse();
        }
        self.emitted
    }
}

/// The bytes of `[start, end)` as `(offset, byte, next byte)`.
///
/// `next` is the byte at `offset + 1` **from the whole file**, not from the
/// range: that is §4.2's two-byte overlap, and it is what lets a chunk own the
/// digram straddling its own end. It is `None` only at the last byte of the
/// file.
///
/// Out-of-range inputs yield nothing rather than panicking (§9.6): the ranges
/// come from the window geometry and are always inside the file, but a slice
/// index is the shape that turns "always" into an abort when it is wrong.
fn bytes_of(data: &[u8], start: u64, end: u64) -> impl Iterator<Item = (u64, u8, Option<u8>)> + '_ {
    let first = usize::try_from(start).unwrap_or(usize::MAX);
    let last = usize::try_from(end).unwrap_or(usize::MAX);
    let slice = data.get(first..last).unwrap_or(&[]);
    slice.iter().enumerate().map(move |(position, &byte)| {
        let next = data.get(first + position + 1).copied();
        (start + position as u64, byte, next)
    })
}

/// One chunk: a contiguous group of whole **coarse** windows — and therefore
/// of whole fine ones too, since one width divides the other — so that neither
/// curve is ever split across chunks. Boundaries are coarse window *ends*, not
/// multiples of the coarse width; see [`ChunkPlan::new`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Chunk {
    /// First byte (also the first byte of its first window).
    start: u64,
    /// One past the last byte (the end of its last window; `file_size` for the
    /// final chunk, which therefore owns both merged tail windows).
    end: u64,
    /// First fine-window index.
    first_window: u64,
    /// Fine windows in this chunk.
    windows: u64,
}

/// The deterministic partition of §4.2: whole windows, fixed by `file_size`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ChunkPlan {
    chunks: Vec<Chunk>,
    window_count: u64,
}

impl ChunkPlan {
    /// The partition, in **coarse-window index space**.
    ///
    /// Counting in coarse windows rather than in bytes or in fine windows is
    /// what makes the boundaries right, and the reason is §3.4's tail rule.
    /// A boundary at a multiple of the coarse *width* is not the same thing as
    /// a boundary at the end of a coarse *window*: the final coarse window
    /// runs from `(n_c − 1)·C` to `file_size`, which is past `n_c·C` whenever
    /// its tail merged. A partition that only kept boundaries at multiples of
    /// `C` could therefore start a chunk at `n_c·C` — *inside* the merged
    /// window — which splits it across two chunks, and split windows are
    /// exactly what this partition exists to prevent. Chunking by index cannot
    /// express that boundary at all: the last chunk owns coarse window
    /// `n_c − 1` and ends at `file_size`, absorbing the merged coarse tail the
    /// same way it already absorbs the merged fine one.
    fn new(curves: Curves, chunk_target: u64) -> Self {
        let file_size = curves.file_size;
        let fine = curves.fine();
        let coarse = curves.coarse();
        if fine.count == 0 || fine.width == 0 || coarse.count == 0 || coarse.width == 0 {
            return ChunkPlan {
                chunks: Vec::new(),
                window_count: 0,
            };
        }
        // Whole coarse windows per chunk: enough to reach the byte target,
        // then enough to stay under MAX_CHUNKS. Both are functions of
        // `file_size` alone, which is what keeps the partition invisible in
        // the output.
        let mut per_chunk = chunk_target.div_ceil(coarse.width).max(1);
        let cap = u64::try_from(MAX_CHUNKS).unwrap_or(u64::MAX);
        per_chunk = per_chunk.max(coarse.count.div_ceil(cap));

        let chunk_count = coarse.count.div_ceil(per_chunk);
        let mut chunks = Vec::with_capacity(usize::try_from(chunk_count).unwrap_or(0));
        let mut first_coarse = 0u64;
        while first_coarse < coarse.count {
            let coarse_windows = per_chunk.min(coarse.count - first_coarse);
            let last_coarse = first_coarse + coarse_windows - 1;
            let start = coarse.range(first_coarse, file_size).0;
            let end = coarse.range(last_coarse, file_size).1;
            // Fine windows in `[start, end)`. Interior boundaries are ends of
            // coarse windows below the last, so they are multiples of `C` and
            // hence of `F`, and every fine window before one is full width —
            // the merged fine tail lives in the final chunk, whose fine range
            // therefore runs to `fine.count`.
            let first_window = start / fine.width;
            let fine_end = if last_coarse + 1 == coarse.count {
                fine.count
            } else {
                end / fine.width
            };
            debug_assert_eq!(start % fine.width, 0, "a chunk began inside a fine window");
            debug_assert!(fine_end > first_window, "an empty chunk");
            chunks.push(Chunk {
                start,
                end,
                first_window,
                windows: fine_end - first_window,
            });
            first_coarse += coarse_windows;
        }
        ChunkPlan {
            chunks,
            window_count: fine.count,
        }
    }
}

// ---------------------------------------------------------------------------
// Per-chunk work
// ---------------------------------------------------------------------------

/// One chunk's partial results, merged by index order on the calling thread.
#[derive(Debug)]
struct ChunkResult {
    emitted: Emitted,
    digram: Vec<u32>,
    points: Vec<[u8; 3]>,
    runs: RunFragments,
}

/// The fused traversal of one chunk: histogram rollup, digram and run state in
/// a single loop over the bytes, trigrams by direct stride indexing.
fn chunk_pass(data: &[u8], curves: Curves, chunk: &Chunk) -> ChunkResult {
    let fine = curves.fine();
    let mut rollup = Rollup::new(curves, chunk.first_window);
    let mut digram = vec![0u32; DIGRAM_CELLS];
    let mut fragments = FragmentBuilder::new(chunk.start);

    for window in chunk.first_window..chunk.first_window + chunk.windows {
        let (start, end) = fine.range(window, curves.file_size);
        for (offset, byte, next) in bytes_of(data, start, end) {
            rollup.push_byte(byte);
            // The two-byte overlap of §4.2: the lower-indexed chunk owns the
            // pair that straddles its end, so this reads one byte past the
            // chunk (never past the file).
            if let Some(next) = next {
                let cell = DigramField::cell_index(byte, next);
                digram[cell] = digram[cell].saturating_add(1);
            }
            fragments.push_byte(offset, byte);
        }
        rollup.close_window(start, end);
    }

    ChunkResult {
        emitted: rollup.finish(),
        digram,
        points: sample_trigram_points(data, chunk.start, chunk.end),
        runs: fragments.finish(chunk.end),
    }
}

// ---------------------------------------------------------------------------
// Entropy (§4.3)
// ---------------------------------------------------------------------------

/// `LOG2Q[count]`, clamped to the table.
///
/// The clamp is unreachable by construction — a window holds at most
/// `65,536 + 16,383` bytes (§3.4's ceiling plus the tail-merge rule), and
/// `LOG2Q` runs to 81,920 — but §9.6 forbids a panic on any input, and an
/// index into a static is exactly the shape that would produce one.
fn log2q(count: u64) -> u64 {
    let index = usize::try_from(count).unwrap_or(LOG2Q_LEN - 1);
    debug_assert!(index < LOG2Q_LEN, "window byte count {count} exceeds LOG2Q");
    u64::from(LOG2Q[index.min(LOG2Q_LEN - 1)])
}

/// §4.3's integer Shannon entropy for one window:
///
/// ```text
/// num = n·LOG2Q[n] − Σ_b c_b·LOG2Q[c_b]
/// H_q = (512·num + (n·2^16)/2) / (n·2^16)
/// ```
///
/// `num` is a `u64`: the largest term is `81,920 × 1,069,674`, eleven bits
/// short of overflow. The subtraction saturates rather than wrapping — it is
/// non-negative mathematically (the sum is maximized when one byte value holds
/// the whole window, where the two sides are equal *exactly*, both being
/// `n·LOG2Q[n]`), and saturating says so without trusting the table's rounding
/// to have preserved it.
fn entropy_q(histogram: &[u64; 256], window_bytes: u64) -> u16 {
    if window_bytes == 0 {
        return 0;
    }
    let mut sum = 0u64;
    for &count in histogram {
        // LOG2Q[0] and LOG2Q[1] are both 0, so only counts above 1 contribute.
        if count > 1 {
            sum = sum.saturating_add(count.saturating_mul(log2q(count)));
        }
    }
    let total = window_bytes.saturating_mul(log2q(window_bytes));
    quant::entropy_q_from_log2_sum(total.saturating_sub(sum), window_bytes).unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Digram and trigram packing (§3.4)
// ---------------------------------------------------------------------------

fn pack_digram(counts: &[u32]) -> DigramField {
    match <&[u32; DIGRAM_CELLS]>::try_from(counts) {
        Ok(dense) => DigramField::from_counts(dense),
        // Unreachable: the grid is allocated at DIGRAM_CELLS and never resized.
        // A dense grid of zeros is the honest fallback, and it keeps §7.2.6's
        // digram-rose fallback total (§9.6: no panics).
        Err(_) => DigramField::zeros(),
    }
}

/// The §3.4 sampling rule over a whole file.
fn sample_trigrams(data: &[u8], start: u64, end: u64) -> TrigramCloud {
    let stride = TrigramCloud::stride_for(data.len() as u64);
    TrigramCloud::from_points(stride, &sample_trigram_points(data, start, end))
}

/// Points at the §3.4 offsets `0, stride, 2·stride, …` that fall in
/// `[start, end)`.
///
/// Sampling by *global* offset rather than per chunk is what makes the
/// partition invisible: chunk `i` emits exactly the points a serial pass would
/// emit in its range, so concatenating the chunks in index order reproduces
/// the serial cloud. The trailing two bytes of the file carry no point, and a
/// point near the chunk end reads into the next chunk — the same two-byte
/// overlap the digrams use.
fn sample_trigram_points(data: &[u8], start: u64, end: u64) -> Vec<[u8; 3]> {
    let file_size = data.len() as u64;
    let stride = u64::from(TrigramCloud::stride_for(file_size));
    let sampleable = file_size.saturating_sub(2);
    let limit = end.min(sampleable);
    if stride == 0 || start >= limit {
        return Vec::new();
    }
    let first = start.div_ceil(stride) * stride;
    let mut points = Vec::with_capacity(usize::try_from((limit - start) / stride + 1).unwrap_or(0));
    let mut offset = first;
    while offset < limit {
        // Bounds-checked for the reason `bytes_of` gives: the bound here is
        // provable (`offset < limit ≤ file_size − 2`) but it is assembled from
        // three places — the stride rule, this clamp, and the caller's chunk
        // range — and §9.6 does not accept an abort from any of them being
        // wrong. Stopping early would show up as a point-count mismatch in
        // `Features::verify`, which is a diagnosable failure rather than a
        // crash.
        let Some(index) = usize::try_from(offset).ok() else {
            break;
        };
        let Some(triple) = data.get(index..index + 3) else {
            break;
        };
        points.push([triple[0], triple[1], triple[2]]);
        offset += stride;
    }
    points
}

// ---------------------------------------------------------------------------
// Run detection (§3.6 classes 9 and 10)
// ---------------------------------------------------------------------------

/// Accumulates maximal runs during a whole-file traversal.
#[derive(Debug, Default)]
struct RunBuilder {
    runs: Vec<ByteRun>,
    current: Option<ByteRun>,
}

impl RunBuilder {
    fn push_byte(&mut self, offset: u64, byte: u8) {
        match &mut self.current {
            Some(run) if run.value == byte => run.len += 1,
            _ => {
                self.flush();
                self.current = Some(ByteRun {
                    start: offset,
                    len: 1,
                    value: byte,
                });
            }
        }
    }

    fn flush(&mut self) {
        if let Some(run) = self.current.take() {
            if run.len >= MIN_RUN_BYTES {
                self.runs.push(run);
            }
        }
    }

    fn finish(&mut self) {
        self.flush();
    }

    fn into_runs(self) -> Vec<ByteRun> {
        self.runs
    }
}

/// One chunk's runs: the interior ones are final, the two boundary fragments
/// are not (§4.2 — a run may span any number of chunks).
#[derive(Debug, Default, PartialEq, Eq)]
struct RunFragments {
    /// Runs that touch neither the first nor the last byte of the chunk, so no
    /// neighbour can extend them; already filtered to ≥ [`MIN_RUN_BYTES`].
    interior: Vec<ByteRun>,
    /// The run beginning at the chunk's first byte: `(value, len)`. Reported
    /// whatever its length, because the previous chunk may extend it.
    head: Option<(u8, u64)>,
    /// The run ending at the chunk's last byte, likewise unfiltered. `None`
    /// when the chunk is one single run — then `head` covers it and there is
    /// nothing else to carry.
    tail: Option<ByteRun>,
}

/// Builds a chunk's [`RunFragments`] during its traversal.
#[derive(Debug)]
struct FragmentBuilder {
    chunk_start: u64,
    interior: Vec<ByteRun>,
    head: Option<(u8, u64)>,
    current: Option<ByteRun>,
}

impl FragmentBuilder {
    fn new(chunk_start: u64) -> Self {
        FragmentBuilder {
            chunk_start,
            interior: Vec::new(),
            head: None,
            current: None,
        }
    }

    fn push_byte(&mut self, offset: u64, byte: u8) {
        match &mut self.current {
            Some(run) if run.value == byte => run.len += 1,
            _ => {
                self.close_current();
                self.current = Some(ByteRun {
                    start: offset,
                    len: 1,
                    value: byte,
                });
            }
        }
    }

    /// A run that ended before the chunk's last byte is either the head
    /// fragment (kept whole, unfiltered) or an interior run (filtered here).
    fn close_current(&mut self) {
        if let Some(run) = self.current.take() {
            if run.start == self.chunk_start {
                self.head = Some((run.value, run.len));
            } else if run.len >= MIN_RUN_BYTES {
                self.interior.push(run);
            }
        }
    }

    fn finish(mut self, chunk_end: u64) -> RunFragments {
        let trailing = self.current.take();
        let tail = match trailing {
            // The chunk is one single run: it is the head, and there is no
            // separate tail to carry — recording both would double-count it.
            Some(run) if run.start == self.chunk_start => {
                self.head = Some((run.value, run.len));
                None
            }
            Some(run) => {
                debug_assert_eq!(run.end(), chunk_end);
                Some(run)
            }
            None => None,
        };
        RunFragments {
            interior: self.interior,
            head: self.head,
            tail,
        }
    }
}

/// Stitches per-chunk [`RunFragments`] into the whole-file run list, in index
/// order.
#[derive(Debug, Default)]
struct RunMerger {
    runs: Vec<ByteRun>,
    /// The run still open at the end of the last chunk absorbed: the next
    /// chunk's head fragment may extend it.
    carry: Option<ByteRun>,
}

impl RunMerger {
    fn absorb(&mut self, chunk_start: u64, fragments: &RunFragments) {
        let Some((value, len)) = fragments.head else {
            // An empty chunk cannot occur (every chunk holds ≥ 1 window of
            // ≥ 1 byte), but an empty fragment set carries nothing either way.
            debug_assert!(fragments.interior.is_empty() && fragments.tail.is_none());
            return;
        };
        match &mut self.carry {
            Some(run) if run.value == value && run.end() == chunk_start => run.len += len,
            _ => {
                self.flush();
                self.carry = Some(ByteRun {
                    start: chunk_start,
                    len,
                    value,
                });
            }
        }
        if fragments.tail.is_none() {
            // Uniform chunk — the head run covers all of it, so nothing else
            // can be here — and the carry now spans it and may still grow.
            debug_assert!(fragments.interior.is_empty());
            return;
        }
        // The head run ended inside this chunk, so it is final; then the
        // interior runs, already in offset order; then the new carry.
        self.flush();
        self.runs.extend_from_slice(&fragments.interior);
        self.carry = fragments.tail;
    }

    fn flush(&mut self) {
        if let Some(run) = self.carry.take() {
            if run.len >= MIN_RUN_BYTES {
                self.runs.push(run);
            }
        }
    }

    fn finish(&mut self) {
        self.flush();
    }

    fn into_runs(self) -> Vec<ByteRun> {
        self.runs
    }
}
