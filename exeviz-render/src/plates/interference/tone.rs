//! Tone mapping, the three per-channel transfer curves, and the nodal lines
//! (design §7.6, §7.2.6, §7.4.4).
//!
//! The field has six or seven decades in it: near an emitter the sum blows up,
//! and out in the dark it is a hair above zero. Everything here is about
//! putting that into eight bits without either a white blob or a black page.
//!
//! # The chain, in §7.6's order
//!
//! 1. **Pivot** — the 99.9th percentile of a 4,096-bin **log**-magnitude
//!    histogram of the image itself ([`crate::tone::pivot`]), so the exposure
//!    self-tunes per binary with no per-binary constant. Linear bins put 99% of
//!    the pixels in bin 0; a peak is one pixel and a mean is dragged by the
//!    dark.
//! 2. **`asinh(a·v)/asinh(a)` at `a = 8`** ([`crate::tone::asinh`]).
//! 3. **A `t^2.4` shadow curve** ([`crate::tone::gamma`]), because a
//!    Rayleigh-distributed field has a *narrow* dynamic range and asinh alone
//!    leaves everything at mid-grey.
//! 4. **A `1 − exp(−t/0.8)` highlight rolloff** ([`crate::tone::shoulder`]),
//!    because a caustic cusp is orders of magnitude above its surroundings and
//!    a hard clip turns it into a flat white scab.
//! 5. **Three per-channel transfer curves** — near-black → indigo → teal →
//!    pale gold → white — evaluated in **linear light**, with one sRGB encode
//!    at the end through [`crate::field::light::SrgbEncoder`] (§7.4.4 names
//!    this plate as one that writes RGB bytes straight into the pixmap for
//!    exactly that reason).
//!
//! [`NODAL_GAIN`]'s lines are laid over the result, and [`VIGNETTE`] is
//! applied to the compressed value before the curves.
//!
//! Histogram equalisation and local-contrast normalisation were both tried in
//! the prototype and are both off, and are deleted here rather than shipped as
//! dead code (§7.6's prototype-debt list): the first is harsh and lifts empty
//! regions into noise, the second lifts the structureless radial fur outside
//! the form to the brightness of the subject and kills the black ground.

use crate::field::light::{Rgb, SrgbEncoder};
use crate::tone::{self, LogHistogram};

use super::field::FieldBuf;

/// Percentile the exposure pivot is taken at.
pub const PIVOT: f64 = 0.999;

/// Multiplier on the pivoted magnitude before compression — §7.6's one
/// surviving exposure knob.
pub const EXPOSURE: f64 = 2.0;

/// `asinh` compression strength.
pub const ASINH_A: f64 = 8.0;

/// Shadow curve exponent.
pub const SHADOW_GAMMA: f64 = 2.4;

/// Highlight rolloff softness: `1 − exp(−t/s)`.
pub const HIGHLIGHT_SOFT: f64 = 0.8;

/// How much white a nodal line adds at full strength.
///
/// §7.6: the nodal lines "are what turn the interior from woven fabric into
/// lace, and are the best single cosmetic change in the plate".
pub const NODAL_GAIN: f64 = 1.5;

/// Nodal-line width, in **reference** pixels — a fixed-population family in
/// §7.2.3's table, so it is quoted in canvas units and scales with
/// `size/2048` like everything else in this plate's faithful reduction.
pub const NODAL_WIDTH_PX: f64 = 0.6;

/// Corner falloff applied to the compressed value: `1 − v·min(ρ², 1.6)`.
///
/// Applied to `t` rather than to the ramp's output, so a dimmed pixel moves
/// *along* the transfer curves rather than off them — the curves stay the only
/// thing that decides a colour.
pub const VIGNETTE: f64 = 0.35;

/// Largest squared radius the vignette reaches, in half-canvas units.
const VIGNETTE_REACH: f64 = 1.6;

/// §7.6's three per-channel transfer curves, as seven anchors: near-black
/// indigo → teal → pale gold → white.
///
/// The anchors are **display** (sRGB-encoded) colours, because that is what a
/// tone curve's output is; [`Ramp::new`] converts them to linear light once,
/// and the interpolation and everything after it happen there.
const ANCHORS: [(f64, [f64; 3]); 7] = [
    (0.00, [0.012, 0.016, 0.030]),
    (0.18, [0.035, 0.055, 0.130]),
    (0.40, [0.050, 0.200, 0.320]),
    (0.62, [0.120, 0.450, 0.520]),
    (0.80, [0.620, 0.720, 0.660]),
    (0.92, [0.970, 0.880, 0.660]),
    (1.00, [1.000, 0.980, 0.930]),
];

/// The three transfer curves, in linear light.
#[derive(Debug, Clone)]
pub struct Ramp {
    stops: [(f64, Rgb); ANCHORS.len()],
}

impl Default for Ramp {
    fn default() -> Self {
        Ramp::new()
    }
}

impl Ramp {
    /// Convert the anchors to linear light, once.
    #[must_use]
    pub fn new() -> Self {
        let mut stops = [(0.0, Rgb::new(0.0, 0.0, 0.0)); ANCHORS.len()];
        for (slot, (at, rgb)) in ANCHORS.iter().enumerate() {
            stops[slot] = (*at, Rgb::new(rgb[0], rgb[1], rgb[2]).to_linear());
        }
        Ramp { stops }
    }

    /// The same anchors read as **coded** values — the prototype's ramp, kept
    /// as [`Port::coded_colour`](super::Port::coded_colour)'s half of the
    /// reconstruction.
    #[must_use]
    pub fn coded() -> Self {
        let mut stops = [(0.0, Rgb::new(0.0, 0.0, 0.0)); ANCHORS.len()];
        for (slot, (at, rgb)) in ANCHORS.iter().enumerate() {
            stops[slot] = (*at, Rgb::new(rgb[0], rgb[1], rgb[2]));
        }
        Ramp { stops }
    }

    /// The colour at `t ∈ [0, 1]`, in linear light.
    #[must_use]
    pub fn at(&self, t: f64) -> Rgb {
        let t = t.clamp(0.0, 1.0);
        let mut previous = self.stops[0];
        for &stop in &self.stops[1..] {
            if t <= stop.0 {
                let span = stop.0 - previous.0;
                let unit = if span > 0.0 {
                    (t - previous.0) / span
                } else {
                    0.0
                };
                return previous.1.mix(stop.1, unit);
            }
            previous = stop;
        }
        self.stops[self.stops.len() - 1].1
    }
}

/// The compression chain, without the colour: an already-pivoted magnitude to
/// a value in `[0, 1)`.
///
/// Public because the sweep and the tests read the curve itself rather than
/// inferring it from pixels.
#[must_use]
pub fn compress(pivoted: f64) -> f64 {
    let t = tone::asinh(pivoted * EXPOSURE, ASINH_A);
    let t = tone::gamma(t, SHADOW_GAMMA);
    tone::shoulder(t, HIGHLIGHT_SOFT)
}

/// One already-coded channel to a byte — the prototype's quantisation, used
/// only by [`Port::coded_colour`](super::Port::coded_colour).
fn quantize(coded: f64) -> u8 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let byte = (coded.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    byte
}

/// The nodal mask: `exp(−(d/w)²)` with `d = |Re ψ| / |∇ Re ψ|`, the standard
/// distance estimate for the zero set of a smooth function.
///
/// One value per pixel, in row-major order. `width` is in render pixels.
///
/// The estimate is exact to first order — near a simple zero `Re ψ ≈ ∇·(x−x₀)`
/// — which is what makes the line a *constant width* whatever the local
/// gradient, rather than a threshold on `|Re ψ|` that would be wide where the
/// field is flat and invisible where it is steep.
#[must_use]
pub fn nodal_mask(field: &FieldBuf, width: f64) -> Vec<f32> {
    let side = field.size as usize;
    let mut mask = vec![0.0_f32; side * side];
    if width <= 0.0 || side == 0 {
        return mask;
    }
    #[allow(clippy::cast_possible_truncation)]
    let inverse_width = (1.0 / width) as f32;
    for y in 0..side {
        for x in 0..side {
            #[allow(clippy::cast_possible_truncation)]
            let (xu, yu) = (x as u32, y as u32);
            let (re, _) = field.at(xu, yu);
            #[allow(clippy::cast_possible_truncation)]
            let left = field.at(if x > 0 { xu - 1 } else { xu }, yu).0;
            #[allow(clippy::cast_possible_truncation)]
            let right = field.at(if x + 1 < side { xu + 1 } else { xu }, yu).0;
            #[allow(clippy::cast_possible_truncation)]
            let up = field.at(xu, if y > 0 { yu - 1 } else { yu }).0;
            #[allow(clippy::cast_possible_truncation)]
            let down = field.at(xu, if y + 1 < side { yu + 1 } else { yu }).0;
            let gx = (right - left) * 0.5;
            let gy = (down - up) * 0.5;
            let gradient = (gx * gx + gy * gy).sqrt();
            let distance = if gradient > 1e-20 {
                re.abs() / gradient
            } else {
                f32::MAX
            };
            let unit = distance * inverse_width;
            mask[y * side + x] = if unit > 16.0 {
                0.0
            } else {
                libm::expf(-(unit * unit))
            };
        }
    }
    mask
}

/// Render one field to RGBA8 at the shipped constants.
#[must_use]
pub fn shade(field: &FieldBuf) -> Vec<u8> {
    shade_with(field, super::Port::SHIPPED)
}

/// Render one field to RGBA8 under an arbitrary [`Port`](super::Port).
///
/// `port.coded_colour` is the one field this reads: with it the transfer
/// curves are interpolated in sRGB-coded values and the vignette multiplies
/// the coded colour, which is what the prototype did; without it — the
/// shipped path — the curves are evaluated in linear light with one encode at
/// the end (§7.4.4) and the vignette is an exposure falloff on `t`, so a
/// dimmed pixel moves *along* the curves rather than off them.
#[must_use]
pub fn shade_with(field: &FieldBuf, port: super::Port) -> Vec<u8> {
    let side = field.size as usize;
    let pixels = side * side;
    let mut out = vec![0_u8; pixels * 4];
    let encoder = SrgbEncoder::new();
    let ramp = if port.coded_colour {
        Ramp::coded()
    } else {
        Ramp::new()
    };

    let magnitude = field.magnitude();
    let histogram = LogHistogram::of(&magnitude);
    let pivot = histogram.pivot(PIVOT);

    let scale = f64::from(field.size) / f64::from(crate::plate::REFERENCE_SIZE);
    let mask = nodal_mask(field, NODAL_WIDTH_PX * scale);

    #[allow(clippy::cast_precision_loss)]
    let half = (side as f64) * 0.5;
    for y in 0..side {
        for x in 0..side {
            let index = y * side + x;
            #[allow(clippy::cast_precision_loss)]
            let dx = ((x as f64) + 0.5 - half) / half;
            #[allow(clippy::cast_precision_loss)]
            let dy = ((y as f64) + 0.5 - half) / half;
            let vignette = 1.0 - VIGNETTE * (dx * dx + dy * dy).min(VIGNETTE_REACH);

            let raw = compress(f64::from(magnitude[index]) / pivot);
            let t = if port.coded_colour {
                raw
            } else {
                raw * vignette
            };
            // The lines are modulated by the local amplitude, so they draw
            // lace across the lit interior and nothing at all in the dark.
            // On the shipped path they are a gain on `t`, so a line runs up
            // the transfer curves to white and the curves stay the only thing
            // that decides a colour; the prototype mixed toward white in coded
            // values instead, and [`Port::coded_colour`] is that path.
            let line = f64::from(mask[index]);
            let t = if port.coded_colour {
                t
            } else {
                (t * (1.0 + NODAL_GAIN * line)).min(1.0)
            };
            let mut colour = ramp.at(t);
            if port.coded_colour {
                colour = colour.mix(Rgb::new(1.0, 1.0, 1.0), (NODAL_GAIN * line * t).min(1.0));
            }

            let bytes = if port.coded_colour {
                let coded = colour.scale(vignette);
                [quantize(coded.r), quantize(coded.g), quantize(coded.b)]
            } else {
                encoder.encode_rgb(colour)
            };
            out[index * 4] = bytes[0];
            out[index * 4 + 1] = bytes[1];
            out[index * 4 + 2] = bytes[2];
            out[index * 4 + 3] = 255;
        }
    }
    out
}
