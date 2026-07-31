//! §7.3.3's **driver record**: everything one cell knows about itself, from
//! the sidecar alone (invariant B1, §2.2).
//!
//! v1 coloured a cell by one thing — its majority byte class — so a 40 KB code
//! run became one flat pastel rectangle and the median 16×16 block of the
//! `kernel32` render had *zero* luminance variance (§7.2.1). This module
//! gathers every **continuous** quantity the sidecar already carries and hands
//! it to [`color`](super::color), which uses the class only to choose a *ramp*.
//!
//! > Per cell the sweep emits the **driver record**, not a colour […]
//! > Separating drivers from colour is what makes §7.3.6's resampling possible
//! > and what keeps the colour stack memoizable over a finite key space.
//!
//! # The signals, and the spatial scale each varies at
//!
//! Measured on `ls` / `kernel32.dll` / `bat` by the rescue prototype:
//!
//! | signal | source | scale |
//! |---|---|---|
//! | class-run length, mixture, boundary proximity | `ClassMap` | 26 – 600 bytes median; one boundary per 24 – 148 bytes |
//! | window entropy | `EntropyCurve` | 344 – 1,415 cells per window |
//! | **byte-value mean and deviation** | `ValueCurve` (§3.4.1) | 16 – 128 bytes: under one cell to a few |
//! | instruction density / length variance | `CodeTexture` | 338 – 1,282 cells per span |
//! | function extent and shape | `Function` | 57 – 601 bytes |
//! | reloc density | `RelocDensity` | 4 KiB buckets |
//!
//! # Two reading rules, deliberately different (§7.3.4)
//!
//! Cell **entropy** is the exact integer coverage-weighted mean
//! ([`EntropyCursor`](super::cells::EntropyCursor)), because
//! `Section::entropy_q` is defined that way and `finalize()` verifies the two
//! agree — a second reading would be a second answer to a question the schema
//! already answers. The **value curve** is read by piecewise-linear
//! interpolation between window centres ([`ValueField`]), because it has no
//! such consumer and because at 16 bytes a window a coverage-weighted mean
//! makes ~21 consecutive cells one piecewise-constant plateau — a 4×4-ish block
//! of identical drivers on the curve — where interpolation makes a ramp. The
//! +31%/+13% median-σ gain §3.4.1 quotes was measured with the interpolated
//! read.
//!
//! Nothing here reads the input file.

use exeviz_core::features::{
    ByteClass, ClassMap, ClassRun, CodecError, EntropyCurve, Features, ValueCurve,
};

use crate::address::AddressMap;
use crate::palette::Palette;
use crate::plate::RenderError;

use super::cells::CellRange;

/// Byte classes (§3.6) — the width of every per-cell tally here.
pub(super) const CLASS_COUNT: usize = 13;

/// Everything one cell knows about itself (§7.3.3).
///
/// Two fields of §7.3.3's record are filled by the *field*, not by this sweep,
/// because they are not per-cell quantities: the enclosing-class id (a majority
/// over ±90 cells of the curve) and the owning function's scalars (a table
/// indexed by [`Drivers::owner`]). Everything else is here.
#[derive(Debug, Clone, Copy)]
pub(super) struct Drivers {
    /// Majority byte class — now only selects a ramp (§7.3.5).
    pub(super) class: ByteClass,
    /// Share of the cell held by the majority class, counted against the
    /// runner-up: `1.0` for a pure cell, `0.5` for an even split. §7.3.3's
    /// "class mixture (share of the majority)".
    pub(super) class_share: f64,
    /// Window entropy (§7.3.4), stretched against this file's own distribution
    /// to `[0, 1]` — §7.4.3's caveat, applied ("the mapping was flatter than
    /// the data").
    pub(super) entropy: f64,
    /// `log2(run length) / 20`, so `1.0` is a 1 MiB run. Absolute rather than
    /// normalised by the file's longest run, because §7.3.5's size knee has to
    /// mean the same number of bytes on every input.
    pub(super) run_scale: f64,
    /// Proximity to the nearest class-run boundary, `1.0` at the boundary and
    /// falling off over ~2.2 cells.
    pub(super) boundary: f64,
    /// Byte-value mean of the covering value-curve window, `[0, 1]` (§3.4.1).
    pub(super) value_mean: f64,
    /// Twice the mean absolute deviation of that window, `[0, 1]` (§3.4.1).
    pub(super) value_deviation: f64,
    /// Instructions per byte in the covering 256-byte span, normalised against
    /// this file's own maximum.
    pub(super) instr_density: f64,
    /// Instruction-length variance in that span, likewise normalised.
    pub(super) len_variance: f64,
    /// Relocation density of the covering bucket, `[0, 1]`.
    pub(super) reloc: f64,
    /// Position of the cell in `Features.code.functions`, if a function owns it
    /// (§7.3.5's cell-ownership rule).
    pub(super) owner: Option<u32>,
    /// Position through the owning function's file extent, `[0, 1]`.
    pub(super) function_phase: f64,
}

impl Drivers {
    /// The record for a cell holding no bytes — reachable only on an empty
    /// file, since §7.3.1's proportional map gives every other cell at least
    /// one byte.
    pub(super) fn blank() -> Self {
        Drivers {
            class: ByteClass::Data,
            class_share: 1.0,
            entropy: 0.0,
            run_scale: 1.0,
            boundary: 0.0,
            value_mean: ValueField::NEUTRAL_MEAN,
            value_deviation: ValueField::NEUTRAL_DEVIATION,
            instr_density: 0.0,
            len_variance: 0.0,
            reloc: 0.0,
            owner: None,
            function_phase: 0.0,
        }
    }
}

/// `log2` through `libm`, never `f64::log2` (§10.11, and the lint wall).
fn log2(x: f64) -> f64 {
    if x <= 1.0 {
        0.0
    } else {
        libm::log2(x)
    }
}

// ---------------------------------------------------------------------------
// Class runs: majority, mixture, run length, boundary proximity
// ---------------------------------------------------------------------------

/// Denominator of [`Drivers::run_scale`]: `log2` of a 1 MiB run.
const RUN_SCALE_LOG2: f64 = 20.0;

/// Width of the boundary kernel, in cells.
const BOUNDARY_CELLS: f64 = 2.2;

/// Floor on the kernel in *bytes*, for a grid finer than one byte per cell.
///
/// Without it, a 17-byte file at `k = 6` has a kernel of 0.009 bytes and every
/// cell reads as infinitely far from a boundary — the driver would be a
/// constant zero on exactly the inputs §7.3.8 exists for.
const BOUNDARY_FLOOR_BYTES: f64 = 0.75;

/// A monotone cursor over the class map that reports §7.3.3's whole class half.
///
/// This is v1's `ClassCursor` with four more answers. The majority rule is
/// unchanged and normative: argmax of the 13-counter byte tally, **ties to the
/// lower class index**, which falls out of scanning in class order with a
/// strict `>`.
#[derive(Debug)]
pub(super) struct RunField {
    runs: Vec<ClassRun>,
    /// `starts[i]` is the file offset run `i` begins at; one longer than
    /// `runs`, so `starts[i + 1]` is always the run's end.
    starts: Vec<u64>,
    /// First run that can still overlap the current cell.
    index: usize,
    /// Byte scale the boundary kernel decays over.
    kernel: f64,
}

impl RunField {
    /// Decode the class map once, up front.
    ///
    /// # Errors
    /// [`CodecError`] when `runs_b64` is not base64 of whole 5-byte records — a
    /// hand-edited sidecar, which is an input error (§8.3 exit 3), never a
    /// panic (§9.6).
    pub(super) fn new(map: &ClassMap, bytes_per_cell: f64) -> Result<Self, CodecError> {
        let runs = map.runs()?;
        let mut starts = Vec::with_capacity(runs.len() + 1);
        let mut at = 0_u64;
        for run in &runs {
            starts.push(at);
            at = at.saturating_add(u64::from(run.len));
        }
        starts.push(at);
        Ok(RunField {
            runs,
            starts,
            index: 0,
            kernel: (bytes_per_cell * BOUNDARY_CELLS).max(BOUNDARY_FLOOR_BYTES),
        })
    }

    /// Fill the class-derived half of a cell's record.
    ///
    /// A cell the class map does not reach leaves `out` untouched, so it keeps
    /// [`Drivers::blank`]'s `Data` — "the default for mapped, unclassified
    /// bytes" (§3.6), and the truthful fallback for a sidecar `Features::verify`
    /// would reject.
    pub(super) fn sample(&mut self, range: CellRange, out: &mut Drivers) {
        if self.runs.is_empty() || range.is_empty() {
            return;
        }
        while self.index + 1 < self.runs.len() && self.starts[self.index + 1] <= range.start {
            self.index += 1;
        }

        let midpoint = range.start + range.len() / 2;
        let mut tally = [0_u64; CLASS_COUNT];
        let mut covering = self.index;
        let mut index = self.index;
        while index < self.runs.len() && self.starts[index] < range.end {
            let lo = self.starts[index].max(range.start);
            let hi = self.starts[index + 1].min(range.end);
            if hi > lo {
                tally[self.runs[index].class.index()] += hi - lo;
            }
            if self.starts[index] <= midpoint && midpoint < self.starts[index + 1] {
                covering = index;
            }
            index += 1;
        }

        // Argmax with a strict `>` in class order: the lower class index keeps
        // a tie (§7.3.3). The runner-up rides along for the mixture.
        let (mut best, mut best_bytes) = (0_usize, 0_u64);
        let mut second_bytes = 0_u64;
        for (class, bytes) in tally.iter().copied().enumerate() {
            if bytes > best_bytes {
                second_bytes = best_bytes;
                best = class;
                best_bytes = bytes;
            } else if bytes > second_bytes {
                second_bytes = bytes;
            }
        }
        if best_bytes == 0 {
            return;
        }
        out.class = ByteClass::ALL[best];
        #[allow(clippy::cast_precision_loss)]
        {
            out.class_share =
                (best_bytes as f64 / (best_bytes + second_bytes) as f64).clamp(0.0, 1.0);
        }

        let run_start = self.starts[covering];
        let run_end = self.starts[covering + 1];
        let run_len = run_end.saturating_sub(run_start).max(1);
        #[allow(clippy::cast_precision_loss)]
        {
            out.run_scale = (log2(run_len as f64) / RUN_SCALE_LOG2).clamp(0.0, 1.0);
            let distance = midpoint
                .saturating_sub(run_start)
                .min(run_end.saturating_sub(midpoint)) as f64
                / self.kernel;
            out.boundary = 1.0 / (1.0 + distance * distance);
        }
    }
}

// ---------------------------------------------------------------------------
// Entropy, stretched against the file's own distribution
// ---------------------------------------------------------------------------

/// Smallest span the entropy stretch may use, in `e_q` units.
const ENTROPY_SPAN_FLOOR: f64 = 256.0;

/// How many standard deviations the stretch spans: mean ± 2σ.
const ENTROPY_SIGMA: f64 = 2.0;

/// The per-file entropy stretch (§7.4.3's caveat, applied).
///
/// > `(e_q/4096)^1.6` on real material uses the middle third of the ramp —
/// > `ls` runs p10 1114 → p90 2870 out of 4096 — so a plate that wants the
/// > ramp's full range must *stretch entropy against its own distribution
/// > first*.
///
/// **Mean ± 2σ, not a percentile pair.** The window distribution of a real
/// binary is strongly left-skewed — a long thin tail of zero padding against a
/// dense mass of code around 6.5 bits — so a p2/p98 stretch parks the mean at
/// 0.81 and the whole code region saturates at the top of the ramp: flat again,
/// just brighter. (The same finding, one level up, is why §7.3.5's per-class
/// tone standardisation is mean/σ rather than percentile;
/// [`tone::standardize`](crate::tone::standardize) carries it.)
///
/// The moments come from `EntropyCurve::values_q`, so this is a pure function
/// of the sidecar, accumulated in window order.
#[derive(Debug, Clone, Copy)]
pub(super) struct EntropyStretch {
    low: f64,
    span: f64,
}

impl EntropyStretch {
    /// The stretch for one file's curve.
    pub(super) fn new(curve: &EntropyCurve) -> Self {
        if curve.values_q.is_empty() {
            return EntropyStretch {
                low: 0.0,
                span: 4_096.0,
            };
        }
        #[allow(clippy::cast_precision_loss)]
        let count = curve.values_q.len() as f64;
        let mean = curve.values_q.iter().map(|v| f64::from(*v)).sum::<f64>() / count;
        let variance = curve
            .values_q
            .iter()
            .map(|v| (f64::from(*v) - mean) * (f64::from(*v) - mean))
            .sum::<f64>()
            / count;
        let span = (2.0 * ENTROPY_SIGMA * variance.max(1.0).sqrt()).max(ENTROPY_SPAN_FLOOR);
        EntropyStretch {
            low: mean - span * 0.5,
            span,
        }
    }

    /// A cell's exact entropy mean (§7.3.4), on `[0, 1]`.
    pub(super) fn normalize(self, entropy_q: Option<u16>) -> f64 {
        let Some(entropy_q) = entropy_q else {
            return 0.0;
        };
        ((f64::from(entropy_q) - self.low) / self.span).clamp(0.0, 1.0)
    }
}

// ---------------------------------------------------------------------------
// The byte-value curve (§3.4.1), read by interpolation (§7.3.4)
// ---------------------------------------------------------------------------

/// `bytes.value_curve` as a per-offset reader.
///
/// This is the field PR 12 landed and the band it was landed for: §7.3.6 states
/// that the prototype's two-scale cosine ripple on file offset "is **removed**:
/// it is real structure (binaries are aligned data) but it is not a
/// measurement, and `bytes.value_curve` now occupies that band with one." That
/// is §7.2.1 corollary 1 applied to the plate that motivated it.
#[derive(Debug, Default)]
pub(super) struct ValueField {
    /// `(mean, mad2)` per window, in file order.
    values: Vec<(u8, u8)>,
    /// `W_v`, the nominal window width.
    window: f64,
}

impl ValueField {
    /// What an absent curve reads as: the mid byte value…
    pub(super) const NEUTRAL_MEAN: f64 = 0.5;

    /// …and the deviation §7.3.5's recipe measures against, so a sidecar with
    /// no curve contributes exactly zero to the tone rather than a constant
    /// offset. (A sidecar at `FEATURES_FORMAT_VERSION` 2 always has one; a
    /// hand-built one may not.)
    pub(super) const NEUTRAL_DEVIATION: f64 = 0.18;

    /// Decode the curve once.
    ///
    /// # Errors
    /// [`CodecError`] when `values_b64` is not base64 of whole 2-byte pairs.
    pub(super) fn new(curve: &ValueCurve) -> Result<Self, CodecError> {
        Ok(ValueField {
            values: curve.values()?,
            window: f64::from(curve.window.max(1)),
        })
    }

    /// §7.3.4's interpolated read at a file offset.
    ///
    /// ```text
    /// v(o) = lerp(values[i], values[i+1], (o − c_i)/(c_{i+1} − c_i))
    /// c_i  = (i + 0.5)·W_v
    /// ```
    ///
    /// with `i` the window whose centre is the greatest not exceeding `o`, and
    /// the first and last window's values held outside their centres. `f64` on
    /// integers, no transcendental.
    pub(super) fn at(&self, offset: u64) -> (f64, f64) {
        let Some(last) = self.values.len().checked_sub(1) else {
            return (Self::NEUTRAL_MEAN, Self::NEUTRAL_DEVIATION);
        };
        let scale = |pair: (u8, u8)| (f64::from(pair.0) / 255.0, f64::from(pair.1) / 255.0);
        // Position in "centre space": 0 at the first window's centre, `last` at
        // the last one's.
        #[allow(clippy::cast_precision_loss)]
        let position = offset as f64 / self.window - 0.5;
        if position <= 0.0 {
            return scale(self.values[0]);
        }
        #[allow(clippy::cast_precision_loss)]
        if position >= last as f64 {
            return scale(self.values[last]);
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let index = (position as usize).min(last.saturating_sub(1));
        #[allow(clippy::cast_precision_loss)]
        let fraction = position - index as f64;
        let (mean_lo, deviation_lo) = scale(self.values[index]);
        let (mean_hi, deviation_hi) = scale(self.values[index + 1]);
        (
            mean_lo + (mean_hi - mean_lo) * fraction,
            deviation_lo + (deviation_hi - deviation_lo) * fraction,
        )
    }
}

// ---------------------------------------------------------------------------
// Code texture, re-indexed by file offset
// ---------------------------------------------------------------------------

/// One texture span, projected onto file offsets.
#[derive(Debug, Clone, Copy)]
struct Span {
    start: u64,
    end: u64,
    density: f32,
    variance: f32,
}

/// `CodeTexture` as a monotone offset-ordered cursor (§7.3.3).
#[derive(Debug, Default)]
pub(super) struct TextureField {
    spans: Vec<Span>,
    index: usize,
}

impl TextureField {
    /// Project every executable section's spans through §4.8's map and
    /// normalise both drivers against this file's own maxima.
    pub(super) fn new(features: &Features, map: &AddressMap) -> Self {
        let texture = &features.code.texture;
        let width = u64::from(texture.span_bytes.max(1));
        let mut spans = Vec::new();
        let mut peak_density = f32::MIN_POSITIVE;
        let mut peak_variance = f32::MIN_POSITIVE;
        for run in &texture.runs {
            let (Ok(counts), Ok(sums), Ok(squares)) =
                (run.instr_counts(), run.len_sums(), run.len_sq_sums())
            else {
                // A packed array that does not decode contributes no span. It
                // is not fatal: the texture is one driver of several, and
                // §9.6 reserves errors for what cannot be drawn at all.
                continue;
            };
            for span in 0..run.count as usize {
                let (Some(count), Some(sum), Some(squares)) =
                    (counts.get(span), sums.get(span), squares.get(span))
                else {
                    break;
                };
                if *count == 0 {
                    continue;
                }
                let va = run.start_va.saturating_add(width * span as u64);
                let Some(offset) = map.file_off(va) else {
                    continue;
                };
                let instructions = f32::from(*count);
                let mean = f32::from(*sum) / instructions;
                let variance = (f32::from(*squares) / instructions - mean * mean).max(0.0);
                #[allow(clippy::cast_precision_loss)]
                let density = instructions / width as f32;
                peak_density = peak_density.max(density);
                peak_variance = peak_variance.max(variance);
                spans.push(Span {
                    start: offset,
                    end: offset.saturating_add(width),
                    density,
                    variance,
                });
            }
        }
        // A stable sort on a total key: two sections whose *file* ranges
        // overlap (§4.1 permits it) can project two spans onto one offset, and
        // the order they end in must not depend on the sort's internals.
        spans.sort_by_key(|span| (span.start, span.end));
        for span in &mut spans {
            span.density /= peak_density;
            span.variance /= peak_variance;
        }
        TextureField { spans, index: 0 }
    }

    /// Fill the texture half of a cell's record, interpolated between span
    /// centres.
    ///
    /// Interpolated for the reason the value curve is: a 256-byte span is
    /// 338–1,282 cells, and a step function at that scale is a visible lattice.
    /// Only *adjacent* spans blend — a section end has to stay crisp, and two
    /// spans that are neighbours in the list but not in the file are two
    /// different regions.
    pub(super) fn sample(&mut self, range: CellRange, out: &mut Drivers) {
        if self.spans.is_empty() || range.is_empty() {
            return;
        }
        while self.index + 1 < self.spans.len() && self.spans[self.index].end <= range.start {
            self.index += 1;
        }
        let span = self.spans[self.index];
        if range.start >= span.end || span.start >= range.end {
            return;
        }
        let midpoint = range.start + range.len() / 2;
        #[allow(clippy::cast_precision_loss)]
        let width = (span.end.saturating_sub(span.start)).max(1) as f64;
        #[allow(clippy::cast_precision_loss)]
        let offset = (midpoint.saturating_sub(span.start) as f64 / width) - 0.5;
        let (neighbour, weight) = if offset >= 0.0 {
            (self.spans.get(self.index + 1), offset)
        } else {
            (
                self.index.checked_sub(1).and_then(|i| self.spans.get(i)),
                -offset,
            )
        };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let adjacent = (width as u64).saturating_mul(2);
        let (density, variance) = match neighbour {
            Some(other) if other.start.abs_diff(span.start) <= adjacent => (
                f64::from(span.density) * (1.0 - weight) + f64::from(other.density) * weight,
                f64::from(span.variance) * (1.0 - weight) + f64::from(other.variance) * weight,
            ),
            _ => (f64::from(span.density), f64::from(span.variance)),
        };
        out.instr_density = density.clamp(0.0, 1.0);
        out.len_variance = variance.clamp(0.0, 1.0);
    }
}

// ---------------------------------------------------------------------------
// Relocation density, re-indexed by file offset
// ---------------------------------------------------------------------------

/// `RelocDensity` buckets projected onto file offsets (§7.3.3).
#[derive(Debug, Default)]
pub(super) struct RelocField {
    /// `(start, end, density)`, offset-ordered.
    buckets: Vec<(u64, u64, f32)>,
    index: usize,
}

impl RelocField {
    /// Project every non-empty bucket through §4.8's map.
    pub(super) fn new(features: &Features, map: &AddressMap) -> Self {
        let density = &features.container.relocs;
        let Ok(counts) = density.counts() else {
            return RelocField::default();
        };
        let width = density.bucket_bytes.max(1);
        let peak = f32::from(counts.iter().copied().max().unwrap_or(0)).max(1.0);
        let mut buckets = Vec::new();
        for (index, count) in counts.iter().copied().enumerate() {
            if count == 0 {
                continue;
            }
            let va = density.base_va.saturating_add(width * index as u64);
            if let Some(offset) = map.file_off(va) {
                buckets.push((
                    offset,
                    offset.saturating_add(width),
                    f32::from(count) / peak,
                ));
            }
        }
        buckets.sort_by_key(|bucket| (bucket.0, bucket.1));
        RelocField { buckets, index: 0 }
    }

    /// Fill the reloc half of a cell's record.
    pub(super) fn sample(&mut self, range: CellRange, out: &mut Drivers) {
        if self.buckets.is_empty() || range.is_empty() {
            return;
        }
        while self.index + 1 < self.buckets.len() && self.buckets[self.index].1 <= range.start {
            self.index += 1;
        }
        let (start, end, density) = self.buckets[self.index];
        if range.start < end && start < range.end {
            out.reloc = f64::from(density);
        }
    }
}

// ---------------------------------------------------------------------------
// Per-function scalars (§7.3.5)
// ---------------------------------------------------------------------------

/// Normalisation constant for `log2(instr_count)`: 4,096 instructions is a
/// large function.
const FUNCTION_SIZE_LOG2: f64 = 12.0;

/// Branches per instruction that reads as fully branchy.
const BRANCH_DENSITY_FULL: f64 = 0.25;

/// Cyclomatic complexity per instruction that reads as fully complex.
const COMPLEXITY_FULL: f64 = 0.125;

/// Loop nesting depth that reads as fully nested.
const LOOP_DEPTH_FULL: f64 = 4.0;

/// Everything a function contributes to the cells it owns.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct FunctionTone {
    /// File-offset extent, for the phase gradient.
    pub(super) start: u64,
    /// One past the last file offset any of the function's ranges reaches.
    pub(super) end: u64,
    /// `log2(instr_count)` normalised — big functions read brighter.
    pub(super) size: f64,
    /// Branch density, `[0, 1]` — straight-line code reads calmer.
    pub(super) branchy: f64,
    /// Cyclomatic complexity per instruction, `[0, 1]`.
    pub(super) complexity: f64,
    /// Loop nesting, `[0, 1]`.
    pub(super) loopiness: f64,
    /// Hue rotation from the dominant opclass (§7.4.2's 16-entry table), in
    /// degrees, before §7.3.5's gain.
    pub(super) hue_deg: f64,
}

/// The per-function table, indexed by position in `Features.code.functions`.
///
/// # Errors
/// [`RenderError::malformed`] when a function's `opclass_mix_b64` does not
/// decode — a hand-edited sidecar (§8.3 exit 3).
pub(super) fn function_tones(
    features: &Features,
    map: &AddressMap,
    palette: &Palette,
) -> Result<Vec<FunctionTone>, RenderError> {
    let mut scratch: Vec<(u64, u64)> = Vec::new();
    let mut tones = Vec::with_capacity(features.code.functions.len());
    for function in &features.code.functions {
        let mut start = u64::MAX;
        let mut end = 0_u64;
        for &(va, len) in &function.ranges {
            scratch.clear();
            map.map_range(va, len, &mut scratch);
            for &(low, high) in &scratch {
                start = start.min(low);
                end = end.max(high);
            }
        }
        let dominant = function.dominant_opclass().map_err(|error| {
            RenderError::malformed("code.functions[].opclass_mix_b64", format!("{error}"))
        })?;
        let instructions = f64::from(function.instr_count).max(1.0);
        tones.push(FunctionTone {
            start: if start == u64::MAX { 0 } else { start },
            end,
            size: (log2(instructions) / FUNCTION_SIZE_LOG2).clamp(0.0, 1.0),
            branchy: (f64::from(function.branch_count) / instructions / BRANCH_DENSITY_FULL)
                .clamp(0.0, 1.0),
            complexity: (f64::from(function.cyclomatic) / instructions / COMPLEXITY_FULL)
                .clamp(0.0, 1.0),
            loopiness: (f64::from(function.loop_depth_max) / LOOP_DEPTH_FULL).clamp(0.0, 1.0),
            hue_deg: dominant.map_or(0.0, |op| palette.opclass_tint_deg(op)),
        });
    }
    Ok(tones)
}

#[cfg(test)]
mod tests {
    use exeviz_core::features::ClassMapBuilder;

    use super::*;

    fn range(start: u64, end: u64) -> CellRange {
        CellRange { start, end }
    }

    /// §7.3.3's majority rule, unchanged from v1 and still normative.
    #[test]
    fn majority_class_breaks_ties_to_the_lower_index() {
        let mut builder = ClassMapBuilder::new();
        builder.push(ByteClass::Code, 8);
        builder.push(ByteClass::Data, 8);
        let map = builder.finish();
        let mut field = RunField::new(&map, 1.0).expect("a class map");
        let mut drivers = Drivers::blank();
        field.sample(range(0, 16), &mut drivers);
        // 8 vs 8: Code (1) beats Data (11).
        assert_eq!(drivers.class, ByteClass::Code);
        assert!(
            (drivers.class_share - 0.5).abs() < 1e-12,
            "an even split is a share of 0.5, not {}",
            drivers.class_share
        );

        let mut builder = ClassMapBuilder::new();
        builder.push(ByteClass::Code, 4);
        builder.push(ByteClass::Data, 12);
        let map = builder.finish();
        let mut field = RunField::new(&map, 1.0).expect("a class map");
        let mut drivers = Drivers::blank();
        field.sample(range(0, 16), &mut drivers);
        assert_eq!(drivers.class, ByteClass::Data);
        assert!((drivers.class_share - 0.75).abs() < 1e-12);
    }

    /// The cursor is an optimisation, not a definition: a fresh field asked the
    /// same question gives the same answer.
    #[test]
    fn the_run_cursor_walks_cells_without_rewinding() {
        let mut builder = ClassMapBuilder::new();
        for _ in 0..64 {
            builder.push(ByteClass::Header, 3);
            builder.push(ByteClass::Code, 5);
        }
        let map = builder.finish();
        let mut field = RunField::new(&map, 8.0).expect("a class map");
        let walked: Vec<ByteClass> = (0..64_u64)
            .map(|cell| {
                let mut drivers = Drivers::blank();
                field.sample(range(cell * 8, cell * 8 + 8), &mut drivers);
                drivers.class
            })
            .collect();
        assert!(walked.iter().all(|class| *class == ByteClass::Code));

        for cell in 0..64_u64 {
            let mut fresh = RunField::new(&map, 8.0).expect("a class map");
            let mut drivers = Drivers::blank();
            fresh.sample(range(cell * 8, cell * 8 + 8), &mut drivers);
            assert_eq!(drivers.class, walked[cell as usize], "cell {cell}");
        }
    }

    /// Run length and boundary proximity are the two drivers that carry the
    /// class map's *shape* rather than its labels.
    #[test]
    fn run_length_and_boundary_proximity_track_the_runs() {
        let mut builder = ClassMapBuilder::new();
        builder.push(ByteClass::ZeroRun, 16);
        builder.push(ByteClass::Code, 1 << 16);
        let map = builder.finish();
        let mut field = RunField::new(&map, 1.0).expect("a class map");

        let mut short = Drivers::blank();
        field.sample(range(0, 1), &mut short);
        let mut long = Drivers::blank();
        field.sample(range(30_000, 30_001), &mut long);
        assert!(
            long.run_scale > short.run_scale,
            "a 64 KiB run must out-scale a 16-byte one: {} vs {}",
            long.run_scale,
            short.run_scale
        );
        // log2(65536)/20 = 0.8.
        assert!((long.run_scale - 0.8).abs() < 1e-12);
        assert!(
            long.boundary < 0.001,
            "the middle of a 64 KiB run is far from any boundary: {}",
            long.boundary
        );

        let mut edge = Drivers::blank();
        let mut field = RunField::new(&map, 1.0).expect("a class map");
        field.sample(range(16, 17), &mut edge);
        assert!(
            edge.boundary > 0.5,
            "the first cell of a run is on a boundary: {}",
            edge.boundary
        );
    }

    /// A class map that stops short leaves the fallback in place rather than
    /// inventing a class.
    #[test]
    fn a_class_map_that_does_not_reach_a_cell_leaves_the_fallback() {
        let mut builder = ClassMapBuilder::new();
        builder.push(ByteClass::Utf16String, 16);
        let map = builder.finish();
        let mut field = RunField::new(&map, 1.0).expect("a class map");
        let mut drivers = Drivers::blank();
        field.sample(range(32, 48), &mut drivers);
        assert_eq!(drivers.class, ByteClass::Data);
    }

    /// §7.4.3's caveat, as a test: a distribution using the middle third of the
    /// range comes out using all of it.
    #[test]
    fn the_entropy_stretch_spends_the_whole_range() {
        // §7.4.3's own numbers for `ls`: p10 1114, p90 2870 of 4096.
        let values: Vec<u16> = (0..1_000)
            .map(|i| 1_114 + ((i * 1_756) / 1_000) as u16)
            .collect();
        let stretch = EntropyStretch::new(&EntropyCurve {
            window: 256,
            values_q: values.clone(),
        });
        let low = stretch.normalize(Some(values[0]));
        let high = stretch.normalize(Some(*values.last().expect("values")));
        assert!(low < 0.1, "the low end reaches {low}");
        assert!(high > 0.9, "the high end reaches {high}");
        // Monotone, bounded, and total on a missing measurement.
        assert!(stretch.normalize(Some(0)) <= stretch.normalize(Some(4_096)));
        assert_eq!(stretch.normalize(None).to_bits(), 0.0_f64.to_bits());

        // A flat curve has no variance to spread, and the span floor is what
        // stops that from being a division by nothing.
        let flat = EntropyStretch::new(&EntropyCurve {
            window: 256,
            values_q: vec![2_048; 64],
        });
        assert!((0.0..=1.0).contains(&flat.normalize(Some(2_048))));
        let empty = EntropyStretch::new(&EntropyCurve::empty());
        assert!((0.0..=1.0).contains(&empty.normalize(Some(2_048))));
    }

    /// §7.3.4's interpolated read of the value curve, worked by hand.
    #[test]
    fn the_value_curve_interpolates_between_window_centres() {
        // Three 16-byte windows with centres at 8, 24 and 40.
        let curve = ValueCurve {
            window: 16,
            values_b64: exeviz_core::features::codec::encode_bytes(&[0, 0, 255, 128, 0, 255]),
        };
        let field = ValueField::new(&curve).expect("a value curve");

        let at = |offset: u64| field.at(offset);
        // Exactly on a centre: the window's own value.
        assert!((at(8).0 - 0.0).abs() < 1e-12);
        assert!((at(24).0 - 1.0).abs() < 1e-12);
        assert!((at(40).0 - 0.0).abs() < 1e-12);
        // Halfway between two centres: the mean of the two.
        assert!((at(16).0 - 0.5).abs() < 1e-12);
        assert!((at(32).0 - 0.5).abs() < 1e-12);
        // Outside the first and last centres: held, never extrapolated.
        assert!((at(0).0 - 0.0).abs() < 1e-12);
        assert!((at(4).0 - 0.0).abs() < 1e-12);
        assert!((at(1_000).0 - 0.0).abs() < 1e-12);
        assert!((at(1_000).1 - 1.0).abs() < 1e-12);
        // …and the deviation rides the same interpolation.
        assert!((at(8).1 - 0.0).abs() < 1e-12);
        assert!((at(24).1 - 128.0 / 255.0).abs() < 1e-12);

        // A plateau is what the mean would have given; the ramp is what this
        // gives, and §7.3.4 says the difference is the point.
        let ramped: Vec<f64> = (0..48).map(|offset| at(offset).0).collect();
        let distinct = ramped
            .iter()
            .map(|value| (value * 1e9) as i64)
            .collect::<std::collections::BTreeSet<_>>();
        assert!(
            distinct.len() > 12,
            "the read is a step function, not a ramp: {} distinct values over three windows, \
             where a coverage-weighted mean would give 3",
            distinct.len()
        );
    }

    /// An absent curve contributes nothing rather than a constant offset.
    #[test]
    fn an_empty_value_curve_reads_as_the_neutral_pair() {
        let field = ValueField::new(&ValueCurve::empty()).expect("an empty curve");
        let (mean, deviation) = field.at(1_234);
        assert_eq!(mean.to_bits(), ValueField::NEUTRAL_MEAN.to_bits());
        assert_eq!(deviation.to_bits(), ValueField::NEUTRAL_DEVIATION.to_bits());
        assert_eq!(ValueField::default().at(0).0.to_bits(), 0.5_f64.to_bits());

        // A curve that does not decode is an input error, not a panic.
        assert!(ValueField::new(&ValueCurve {
            window: 16,
            values_b64: "!!!".to_owned(),
        })
        .is_err());
    }
}
