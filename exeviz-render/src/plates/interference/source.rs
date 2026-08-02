//! The coherent source: address samples, the three signals, and the
//! placement law (design §7.6).
//!
//! > **Emitters are address samples, not functions.** This is the single
//! > decision the plate turns on.
//!
//! The virtual address range is sampled uniformly at [`EMITTERS`] points; each
//! sample inherits the properties of the function owning that address, and
//! samples falling in gaps between functions are dropped. What that buys is
//! *continuity*: at 3,000 samples the spacing along the source curve is
//! ~1.4 reference pixels against a 5.2–7.0 px wavelength, so the array is a
//! coherent luminous filament rather than a scatter of lamps — and **only a
//! continuous wavefront can fold, which is what a caustic is**.
//!
//! Everything here is computed on the 2048² reference canvas and scaled at the
//! end, so a smaller canvas is a faithful *reduction* of the reference render:
//! positions scale by `s`, wavenumbers by `1/s`, and the phase `k·r` is
//! invariant (§7.1, §7.2.3 — this plate's fringe scale and nodal-line width
//! are fixed-population families quoted in canvas units).

use exeviz_core::features::Features;

use crate::address::AddressMap;

/// §12.3's row: **3,000 emitters**, "uniform VA sampling (fixed count, not a
/// cap on data)".
///
/// Fixed, so the count is the same on a 327-function utility and on a
/// 4,265-function Rust binary — which is this plate's whole answer to
/// §7.2.3's sparse-subject rule ("the emitter count is fixed, so a small
/// binary is not a sparse field"). What varies with the subject is how many of
/// the 3,000 land inside a function; the rest are the holes in the address
/// space, and they stay holes.
pub const EMITTERS: usize = 3_000;

/// §7.6's wavenumber floor, in radians per **reference** pixel.
pub const K_MIN: f64 = 0.90;

/// §7.6's wavenumber ceiling, in radians per reference pixel.
///
/// The band is a Nyquist decision and is only visible at 1:1: at
/// `k ≈ 0.5 rad/px` a 2048² render reads as knitting, and `[0.90, 1.20]` puts
/// the minimum two-source fringe at ~2.7 px, just inside Nyquist.
pub const K_MAX: f64 = 1.20;

/// The wavenumber [`Shape::Ground`] uses: the
/// midpoint of the band, which is the one value in it the binary did not
/// choose.
pub const K_GROUND: f64 = 0.5 * (K_MIN + K_MAX);

/// Modal instruction length that maps to [`K_MIN`]; 1 byte.
pub const LEN_MIN: f64 = 1.0;

/// Modal instruction length that maps to [`K_MAX`]; 9 bytes.
///
/// The `len_hist` axis runs 1..=15, but the mode of a real x86 histogram is
/// 2–7, so the top of the *useful* range is where the band should end; above
/// it the map saturates.
pub const LEN_SPAN: f64 = 8.0;

/// §7.6's placement radius: `R = 0.66` of the half-canvas.
pub const RADIUS_FRAC: f64 = 0.66;

/// §7.6's wobble depth `w`.
pub const WOBBLE: f64 = 0.50;

/// The soft limit inside §7.6's `tanh(s(t)/1.6)·1.6`.
///
/// The raw entropy signal's range differs from binary to binary and an
/// unbounded wobble can fold the curve through the origin; `tanh` puts every
/// input in the same bounded family, and the excursion is `±W·1.6·R`.
pub const BEND_LIMIT: f64 = 1.6;

/// §7.6's low-pass width for the curve's shape: **~6% of the address axis**.
///
/// Load-bearing, and the reason is geometric: the caustic of
/// `r = R(1 + e·cos(nθ))` spreads over roughly `R·e·n²`, so the undulation
/// count decides whether the caustic knots at the centre or webs across the
/// frame.
pub const SMOOTH_SHAPE: f64 = 0.06;

/// Low-pass width for amplitude and wavenumber, as a fraction of the sample
/// count.
///
/// §7.6 requires the amplitude smoothing and does not make it optional:
/// `callers_in` spans two orders of magnitude, and an unsmoothed hot arc on a
/// coherent source radiates a hard bright streak straight across the plate.
/// The wavenumber shares it because §7.6's Bandwidth line says all three
/// signals are low-passed before they reach the field.
pub const SMOOTH_SIGNAL: f64 = 0.02;

/// §7.6's amplitude bound: **±35% about unity**, hard.
pub const AMP_BOUND: f64 = 0.35;

/// Softening length in the spherical spreading term, in reference pixels:
/// `1/(|x − p| + r₀)`.
pub const R0_PX: f64 = 6.0;

/// `archive/proto-interference`'s second, finer radial wobble — deleted here,
/// kept as a reconstruction switch (§11.8.1 rule 4). Its depth, as a fraction
/// of the radius.
pub const PROTO_WOBBLE_FINE: f64 = 0.02;

/// The low-pass width that finer wobble used.
pub const PROTO_SMOOTH_FINE: f64 = 0.0015;

/// The prototype's amplitude clamp, in units of the normalised signal's RMS —
/// so its bound was `±0.35 × 2.5` = **±87.5%** about unity, where §7.6 says
/// ±35%.
pub const PROTO_AMP_CLAMP: f64 = 2.5;

/// One point emitter, in **render** pixels.
///
/// No phase field: §7.6 fixes `φ_i` at **zero** for every emitter, and a
/// per-emitter phase that is always zero is not a datum, it is the absence of
/// one. Per-emitter phase from `norm_hash` is exactly the definition of a
/// speckle field; the information it would carry enters through `len_hist`
/// (which sets `k`), `callers_in` (amplitude) and the entropy curve (shape).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Emitter {
    /// Canvas x, in render pixels.
    pub x: f32,
    /// Canvas y, in render pixels.
    pub y: f32,
    /// Wavenumber, in radians per **render** pixel.
    pub k: f32,
    /// Amplitude, about unity and bounded to ±[`AMP_BOUND`].
    pub amp: f32,
    /// x of the unit vector from this emitter toward the canvas centre — the
    /// axis of §7.6's cardioid directivity `G_i`.
    pub nx: f32,
    /// y of the same unit vector.
    pub ny: f32,
}

/// One sample of the virtual address range.
///
/// `slot` rather than a rank is what makes a hole a hole: `θ = 2π·t` is
/// computed from the slot, so a dropped neighbour leaves a break in the source
/// curve instead of the ring closing up around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sample {
    /// Index of the function that owns this address.
    pub func: usize,
    /// The sampled virtual address.
    pub va: u64,
    /// Which of the [`EMITTERS`] slots of the address axis this sample sits
    /// in.
    pub slot: usize,
}

impl Sample {
    /// This sample's position along the address axis, in `[0, 1)`.
    #[must_use]
    pub fn t(self) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let t = (self.slot as f64) / (EMITTERS as f64);
        t
    }
}

/// The whole coherent source, plus the census §12.3 and §11.8.1 rule 3 ask
/// about.
///
/// Held as a value so the geometry can be measured without rasterising a
/// pixel — which matters on a `CostClass::Slow` plate, where every test that
/// can stop before the per-pixel sum does.
#[derive(Debug, Clone)]
pub struct Source {
    /// The emitters, in canonical (address-ascending) order — which is also
    /// the order every pixel's sum runs in.
    pub emitters: Vec<Emitter>,
    /// How many of the [`EMITTERS`] samples landed inside a function.
    pub kept: usize,
    /// The virtual address range that was sampled.
    pub va_span: u64,
    /// Mean spacing between consecutive emitters along the source curve, in
    /// **reference** pixels.
    pub spacing_px: f64,
    /// Mean wavelength `2π/k` over the emitters, in reference pixels.
    pub wavelength_px: f64,
}

impl Source {
    /// §7.6's continuity criterion as one number: the mean spacing between
    /// neighbours, in wavelengths.
    ///
    /// Below ~1 the array is a continuous filament; at tens of wavelengths it
    /// is a scatter of independent lamps, which is the speckle regime.
    #[must_use]
    pub fn spacing_in_wavelengths(&self) -> f64 {
        if self.wavelength_px <= 0.0 {
            return 0.0;
        }
        self.spacing_px / self.wavelength_px
    }
}

/// Which source curve is being built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// The plate: the address range sampled, wobbled by the binary's own
    /// entropy profile, with `k` and amplitude from the subject.
    Subject,
    /// [`Plate::ground`](crate::plate::Plate::ground): a perfect circle of
    /// [`EMITTERS`] equal, in-phase emitters at [`K_GROUND`].
    ///
    /// §7.6: "for a perfect circle that envelope collapses to a Bessel
    /// bullseye, and for a wobbled circle it opens into a web of folds and
    /// cusps filling the interior". The bullseye is therefore the sheet this
    /// plate prints when the binary decides nothing.
    Ground,
    /// **The ground this plate rejected**: no emitters at all, i.e. the
    /// unexposed frame. Kept so the rejection stays a measurement.
    Dark,
    /// **§7.6's named failure, as a render rather than a sentence**: one
    /// emitter per *function*, at that function's own entry address, with
    /// every other constant of the plate held.
    ///
    /// This is the arrangement §7.6 says gives "neighbours tens of wavelengths
    /// apart … the sum a Gaussian random field, which is to say laser
    /// speckle". §11.8.1 rule 1 wants that measured at the shipped constants
    /// rather than repeated, and rule 4's tell is satisfied — the control
    /// needs no parameter the plate does not ship, only a different rule for
    /// *which* addresses are sampled. `interference_corpus`'s
    /// `one_emitter_per_function_is_not_the_speckle_the_note_describes`
    /// re-measures it on every run, over the whole committed corpus, because
    /// the answer is **subject-dependent by a factor of 48** and any single
    /// subject's figure is a number about that subject.
    PerFunction,
}

/// Build the source for one subject, at the shipped constants.
#[must_use]
pub fn build(features: &Features, size: u32, shape: Shape) -> Source {
    build_with(features, size, shape, super::Port::SHIPPED)
}

/// Build the source under an arbitrary [`Port`](super::Port) — the
/// reconstruction surface §11.8.1 rule 4 asks for.
///
/// `size` is the render canvas edge; everything is derived at 2048² and scaled
/// into it.
#[must_use]
pub fn build_with(features: &Features, size: u32, shape: Shape, port: super::Port) -> Source {
    let scale = f64::from(size) / f64::from(crate::plate::REFERENCE_SIZE);
    let half = f64::from(crate::plate::REFERENCE_SIZE) / 2.0;
    let radius = half * RADIUS_FRAC;

    if shape == Shape::Dark {
        return Source {
            emitters: Vec::new(),
            kept: 0,
            va_span: 0,
            spacing_px: 0.0,
            wavelength_px: 0.0,
        };
    }

    let functions = &features.code.functions;
    let samples = match shape {
        // The ground samples the same axis at the same count and drops
        // nothing: the holes are the binary's, so the ground has none.
        Shape::Ground => (0..EMITTERS)
            .map(|slot| Sample {
                func: 0,
                va: 0,
                slot,
            })
            .collect(),
        Shape::PerFunction => function_samples(functions),
        Shape::Subject | Shape::Dark => address_samples(functions, EMITTERS),
    };
    if samples.is_empty() {
        return Source {
            emitters: Vec::new(),
            kept: 0,
            va_span: va_span_of(functions),
            spacing_px: 0.0,
            wavelength_px: 0.0,
        };
    }

    // --- the three signals, along the address axis -------------------------
    let count = samples.len();
    let (shape_signal, amp_curve, k_curve) = if shape == Shape::Ground {
        (vec![0.0; count], vec![1.0; count], vec![K_GROUND; count])
    } else {
        let entropy = entropy_along(features, &samples, port);
        let smoothed = circular_smooth(&entropy, SMOOTH_SHAPE);
        let mut shape_signal = normalize_closed(&smoothed);
        if port.fine_wobble {
            // The prototype's second, much narrower wobble. §7.6's placement
            // law has one term, so the port has one; this is the other.
            let fine = normalize_closed(&circular_smooth(&entropy, PROTO_SMOOTH_FINE));
            for (coarse, fine) in shape_signal.iter_mut().zip(fine) {
                *coarse += (PROTO_WOBBLE_FINE / WOBBLE) * fine;
            }
        }

        let amp_raw: Vec<f64> = samples
            .iter()
            .map(|sample| libm::log(f64::from(functions[sample.func].callers_in) + 1.0))
            .collect();
        let limit = port.amp_limit();
        let amp_curve: Vec<f64> = normalize_closed(&circular_smooth(&amp_raw, SMOOTH_SIGNAL))
            .iter()
            .map(|unit| (1.0 + AMP_BOUND * unit.clamp(-limit, limit)).max(0.02))
            .collect();

        let k_raw: Vec<f64> = samples
            .iter()
            .map(|sample| wavenumber_of(&functions[sample.func].len_hist))
            .collect();
        let k_curve = circular_smooth(&k_raw, SMOOTH_SIGNAL);
        (shape_signal, amp_curve, k_curve)
    };

    // --- the placement law -------------------------------------------------
    let mut emitters = Vec::with_capacity(count);
    let mut previous: Option<(f64, f64)> = None;
    let mut first: Option<(f64, f64)> = None;
    let mut path = 0.0_f64;
    let mut k_total = 0.0_f64;
    for (rank, sample) in samples.iter().enumerate() {
        let theta = core::f64::consts::TAU * sample.t();
        let bend = BEND_LIMIT * libm::tanh(shape_signal[rank] / BEND_LIMIT);
        let r = radius * (1.0 + WOBBLE * bend);
        let x = half + r * libm::cos(theta);
        let y = half + r * libm::sin(theta);

        if let Some((px, py)) = previous {
            path += libm::sqrt((x - px) * (x - px) + (y - py) * (y - py));
        }
        previous = Some((x, y));
        first.get_or_insert((x, y));

        // The cardioid's axis: the unit vector from the emitter toward the
        // canvas centre. A ring of isotropic sources throws as much light
        // outward as inward, and the outward half is structureless radial fur.
        let (dx, dy) = (half - x, half - y);
        let reach = libm::sqrt(dx * dx + dy * dy).max(1e-6);
        let k = k_curve[rank];
        k_total += k;

        #[allow(clippy::cast_possible_truncation)]
        emitters.push(Emitter {
            x: (x * scale) as f32,
            y: (y * scale) as f32,
            k: (k / scale) as f32,
            amp: amp_curve[rank] as f32,
            nx: (dx / reach) as f32,
            ny: (dy / reach) as f32,
        });
    }

    // The curve is closed, so the last-to-first step is a step like any other.
    if let (Some((fx, fy)), Some((px, py))) = (first, previous) {
        path += libm::sqrt((fx - px) * (fx - px) + (fy - py) * (fy - py));
    }
    #[allow(clippy::cast_precision_loss)]
    let countf = count as f64;
    let mean_k = k_total / countf;

    Source {
        emitters,
        kept: count,
        va_span: va_span_of(functions),
        spacing_px: path / countf,
        wavelength_px: if mean_k > 0.0 {
            core::f64::consts::TAU / mean_k
        } else {
            0.0
        },
    }
}

/// The virtual address range the sampler covers, or 0 for an empty code tier.
#[must_use]
pub fn va_span_of(functions: &[exeviz_core::features::Function]) -> u64 {
    let Some(first) = functions.first() else {
        return 0;
    };
    let last = function_end(
        functions
            .iter()
            .max_by_key(|f| function_end(f))
            .unwrap_or(first),
    );
    last.saturating_sub(first.entry_va).max(1)
}

/// One past the last virtual address a function claims.
fn function_end(function: &exeviz_core::features::Function) -> u64 {
    function
        .ranges
        .iter()
        .map(|&(start, len)| start.saturating_add(len))
        .max()
        .unwrap_or(function.entry_va.saturating_add(1))
        .max(function.entry_va.saturating_add(1))
}

/// **Uniformly sample the virtual address range**, keeping only the samples
/// that land inside a function (§7.6).
///
/// One emitter per *function* would place emitters wherever the functions
/// happen to be, which is a count the subject chooses and a spacing that
/// clusters; sampling the axis instead fixes the count at [`EMITTERS`] and
/// makes the spacing uniform in address. The gaps are not filled in: a sample
/// that lands between two functions is dropped, and the hole it leaves is
/// visible as a break in the source curve, because `θ` comes from the sample's
/// slot rather than from its rank.
#[must_use]
pub fn address_samples(functions: &[exeviz_core::features::Function], count: usize) -> Vec<Sample> {
    if functions.is_empty() || count == 0 {
        return Vec::new();
    }
    let ends: Vec<u64> = functions.iter().map(function_end).collect();
    let va_min = functions[0].entry_va;
    let span = va_span_of(functions);

    let mut out = Vec::with_capacity(count);
    let mut cursor = 0_usize;
    for slot in 0..count {
        #[allow(clippy::cast_precision_loss)]
        let t = (slot as f64) / (count as f64);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        #[allow(clippy::cast_precision_loss)]
        let offset = ((t * (span as f64)) as u64).min(span - 1);
        let va = va_min + offset;
        // Functions are in canonical (entry_va asc) order, and `va` only
        // increases, so the cursor is a single forward scan over the whole
        // sweep rather than a search per sample.
        while cursor + 1 < functions.len() && functions[cursor + 1].entry_va <= va {
            cursor += 1;
        }
        if va >= functions[cursor].entry_va && va < ends[cursor] {
            out.push(Sample {
                func: cursor,
                va,
                slot,
            });
        }
    }
    out
}

/// **One emitter per function**, at its own entry address — [`Shape::PerFunction`].
///
/// The same placement law reads the same slot grid, so the *only* difference
/// from [`address_samples`] is which addresses carry an emitter: here it is
/// the function list, there it is a uniform sweep of the axis. Two functions
/// close enough to land in one slot both keep their emitter; they are two
/// sources at nearly one place, which is what the arrangement does.
#[must_use]
pub fn function_samples(functions: &[exeviz_core::features::Function]) -> Vec<Sample> {
    if functions.is_empty() {
        return Vec::new();
    }
    let va_min = functions[0].entry_va;
    let span = va_span_of(functions);
    functions
        .iter()
        .enumerate()
        .map(|(index, function)| {
            let offset = function.entry_va.saturating_sub(va_min);
            #[allow(clippy::cast_precision_loss)]
            let t = (offset as f64) / (span as f64);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            #[allow(clippy::cast_precision_loss)]
            let slot = ((t * (EMITTERS as f64)) as usize).min(EMITTERS - 1);
            Sample {
                func: index,
                va: function.entry_va,
                slot,
            }
        })
        .collect()
}

/// §7.6's "curve shape": `bytes.entropy` **at the sample's file offset**, via
/// [`AddressMap`].
///
/// At the *sample's* offset and not at its function's entry, which is the one
/// place the prototype and §7.6 differ on this signal: reading the function's
/// entry gives every sample inside one function the same value, so the shape
/// signal is a staircase with a step per function — and a staircase is a
/// sequence of hard edges, which on a coherent source is §7.2.1 corollary 2's
/// defect rather than detail. Reading the sample's own address makes the
/// signal continuous along the axis, which is what the low-pass then shapes.
fn entropy_along(features: &Features, samples: &[Sample], port: super::Port) -> Vec<f64> {
    let functions = &features.code.functions;
    let address = AddressMap::from_sections(&features.container.sections);
    let curve = &features.bytes.entropy.values_q;
    let window = u64::from(features.bytes.entropy.window.max(1));
    samples
        .iter()
        .map(|sample| {
            if curve.is_empty() {
                return 0.0;
            }
            let va = if port.entropy_at_function_entry {
                functions
                    .get(sample.func)
                    .map_or(sample.va, |function| function.entry_va)
            } else {
                sample.va
            };
            address.file_off(va).map_or(0.0, |offset| {
                #[allow(clippy::cast_possible_truncation)]
                let index = (offset / window) as usize;
                f64::from(curve[index.min(curve.len() - 1)])
            })
        })
        .collect()
}

/// §7.6's wavenumber driver: the **modal** instruction length, mapped onto
/// `[K_MIN, K_MAX]`.
///
/// Modal rather than mean: few distinct values give coherent fringes, and a
/// mean over a mixed histogram lands between them.
#[must_use]
pub fn wavenumber_of(hist: &[u32; 15]) -> f64 {
    let unit = ((modal_length(hist) - LEN_MIN) / LEN_SPAN).clamp(0.0, 1.0);
    K_MIN + (K_MAX - K_MIN) * unit
}

/// The modal instruction length in `1..=15`, or 0 when nothing decoded.
///
/// Ties go to the shorter length, because the scan keeps the first strict
/// maximum — a total order over a histogram that can tie (§10 mechanism 3).
#[must_use]
pub fn modal_length(hist: &[u32; 15]) -> f64 {
    let mut best = 0_u32;
    let mut at = 0_usize;
    for (index, &count) in hist.iter().enumerate() {
        if count > best {
            best = count;
            at = index + 1;
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let value = at as f64;
    value
}

/// Circular boxcar low-pass, applied **twice** so the kernel is triangular
/// rather than a box (a box is a sinc in frequency and rings).
///
/// `width` is a fraction of the series length. Prefix sums over a tripled
/// series make the wrap-around exact rather than approximate at the seam.
#[must_use]
pub fn circular_smooth(values: &[f64], width: f64) -> Vec<f64> {
    let n = values.len();
    if n < 3 || width <= 0.0 {
        return values.to_vec();
    }
    #[allow(clippy::cast_precision_loss)]
    let span = libm::round(width * (n as f64));
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let asked = (span as usize) / 2;
    let ceiling = (n / 2).saturating_sub(1).max(1);
    let half = asked.clamp(1, ceiling);
    let mut current = values.to_vec();
    let mut prefix = vec![0.0_f64; 3 * n + 1];
    for _ in 0..2 {
        for index in 0..3 * n {
            prefix[index + 1] = prefix[index] + current[index % n];
        }
        #[allow(clippy::cast_precision_loss)]
        let denominator = 2.0 * (half as f64) + 1.0;
        let mut next = Vec::with_capacity(n);
        for index in 0..n {
            let lo = index + n - half;
            let hi = lo + 2 * half + 1;
            next.push((prefix[hi] - prefix[lo]) / denominator);
        }
        current = next;
    }
    current
}

/// Mean-zero, unit-RMS, **and with the seam closed**.
///
/// §7.6 makes this the second of two required smoothings: the address space is
/// a closed loop, a closed loop whose signal does not close is a
/// discontinuity, a discontinuity in a coherent source is an edge, and an edge
/// diffracts. Removing the linear ramp between the last sample and the first
/// is what closes it — and it is the same argument that kills a cumulative-sum
/// aberration term, since a linear phase ramp across an aperture is *tilt*,
/// which slides the focus sideways and adds nothing.
#[must_use]
pub fn normalize_closed(values: &[f64]) -> Vec<f64> {
    let n = values.len();
    if n == 0 {
        return Vec::new();
    }
    let mut out = values.to_vec();
    if n > 1 {
        let drop = out[n - 1] - out[0];
        #[allow(clippy::cast_precision_loss)]
        let last = (n - 1) as f64;
        for (index, value) in out.iter_mut().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let t = (index as f64) / last;
            *value -= drop * t;
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let countf = n as f64;
    let mean: f64 = out.iter().sum::<f64>() / countf;
    for value in &mut out {
        *value -= mean;
    }
    let rms = libm::sqrt(out.iter().map(|value| value * value).sum::<f64>() / countf);
    if rms > 0.0 {
        for value in &mut out {
            *value /= rms;
        }
    }
    out
}
