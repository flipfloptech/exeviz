//! The thread shader (§7.9's "Thread shading" paragraph).
//!
//! This is where the plate either becomes cloth or becomes a checkerboard.
//! **Nothing here fills a rectangle**: every pixel asks which yarn is on top
//! at that point and shades it as a lit cylinder, with the crimp of the weave
//! tilting its axis, a ply twist running along it, stray fibre at its edges,
//! and a shadow pocket underneath where the cloth is open.
//!
//! # The height field is the whole trick
//!
//! > For warp `i`, sample the binding at every pick centre and
//! > smoothstep-interpolate: the result `H_warp(y)` is the thread's **height**
//! > — 1 where it rides over a pick, 0 where it dives under, flat at 1 across
//! > a float because two consecutive overs interpolate to a constant.
//! > `H_weft(x)` is the same on the other axis. Then whichever height is
//! > greater is the yarn you can see (**a z-buffer, which is what a weave
//! > physically is**); the height's slope tilts the cylinder's axis so the
//! > over-and-under reads as relief rather than as colour; and low height
//! > means the yarn is descending into the cloth, so it takes the **contact
//! > shadow** of the yarn above it.
//!
//! Long floats come out glossy and unbroken, plain weave comes out beaded, and
//! **the twill diagonal appears without ever being drawn** — which is §7.2.1's
//! own example of a plate whose best part is computed rather than chosen.
//!
//! # Linear light, once
//!
//! All shading is in linear light and is encoded to sRGB exactly once, through
//! [`crate::field::light::SrgbEncoder`]'s 65,536-entry table. Doing Lambert on
//! gamma-encoded values is most of why CG cloth looks like plastic (§7.4.4
//! names this plate as one of the four that write RGB bytes straight into the
//! pixmap for exactly this reason).

use crate::field::light::{Rgb, SrgbEncoder};

use super::draft::Draft;

/// τ, for phase arithmetic.
const TAU: f64 = core::f64::consts::TAU;

/// Sine-table length.
///
/// Sampled with linear interpolation. Every caller modulates a lightness by a
/// few percent — a ply twist, a slub, a drape — so the table's error is
/// invisible, and the shader evaluates it of the order of 10⁸ times per 2048²
/// render, which `libm::sin` at that count is not. Like
/// [`crate::field::light::SrgbEncoder`]'s table this is a deterministic
/// function of `libm::sin` rebuilt on every render, so it is **not** a
/// committed numeric table under §10.11 — and `the_sine_table_is_libms_sine`
/// compares it against the closed form rather than against a committed dump.
const SIN_LUT: usize = 4_096;

/// Diffuse weight.
const KD: f64 = 0.80;

/// Ambient floor — the light that reaches the bottom of a shadow pocket.
const AMBIENT_MIN: f64 = 0.235;

/// Extra ambient a fully raised thread gets from the open sky above it.
const AMBIENT_RISE: f64 = 0.225;

/// How hard the crimp tilts a thread's axis. Too little and the weave reads
/// flat; too much and the threads look like corrugated iron.
const CRIMP_TILT: f64 = 2.3;

/// Overall exposure, chosen so that the crown of a raised thread facing the
/// light lands at roughly its own dye value and everything else falls below it
/// (§7.9). At 1.46 — where this sat while the ambient terms were being tuned —
/// the shading multiplied every dye *above* its own value, and deep indigo
/// came out as pale slate on a bleached ground: the whole cloth read high-key
/// and washed, whatever was in the dye pot.
const EXPOSURE: f64 = 1.05;

/// Cross-section flattening: a woven yarn is squashed by its neighbours, so it
/// is not a circular cylinder (§7.9's 0.82).
const FLATTEN: f64 = 0.82;

/// Samples per pixel per axis (§7.9: "3×3 supersampled").
pub const SUPERSAMPLE: u32 = 3;

/// Tabulated sine, indexed in turns.
#[derive(Debug)]
struct SinTable {
    values: Vec<f64>,
}

impl SinTable {
    fn new() -> Self {
        let mut values = Vec::with_capacity(SIN_LUT + 1);
        for index in 0..=SIN_LUT {
            values.push(libm::sin(TAU * index as f64 / SIN_LUT as f64));
        }
        SinTable { values }
    }

    /// `sin(2π · turns)`.
    fn at(&self, turns: f64) -> f64 {
        if !turns.is_finite() {
            return 0.0;
        }
        let wrapped = turns - libm::floor(turns);
        let scaled = wrapped * SIN_LUT as f64;
        let index = scaled as usize;
        let frac = scaled - index as f64;
        let a = self.values[index.min(SIN_LUT)];
        let b = self.values[(index + 1).min(SIN_LUT)];
        a + (b - a) * frac
    }
}

fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn smoothstep_range(edge0: f64, edge1: f64, value: f64) -> f64 {
    if (edge1 - edge0).abs() < f64::EPSILON {
        return f64::from(u8::from(value >= edge1));
    }
    smoothstep((value - edge0) / (edge1 - edge0))
}

/// A cheap deterministic hash of two integers, for fibre noise.
///
/// §6.3's indexed-noise discipline in its smallest form: a pure function of
/// the sample's own integer coordinates, so the grain is a property of the
/// place and not of the order the pixels were visited in.
fn hash2(x: i64, y: i64) -> f64 {
    let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 32;
    ((h >> 11) as f64) / 9_007_199_254_740_992.0
}

/// A vector in shading space.
#[derive(Clone, Copy, Debug)]
struct Vec3 {
    x: f64,
    y: f64,
    z: f64,
}

impl Vec3 {
    fn normalized(self) -> Vec3 {
        let length = (self.x * self.x + self.y * self.y + self.z * self.z).sqrt();
        if length <= f64::MIN_POSITIVE {
            return Vec3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            };
        }
        Vec3 {
            x: self.x / length,
            y: self.y / length,
            z: self.z / length,
        }
    }

    fn dot(self, other: Vec3) -> f64 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }
}

/// What the shader found at one sample point.
#[derive(Debug)]
struct Sample {
    /// Distance from the thread centre, normalised to `[-1, 1]` at the edges.
    across: f64,
    /// Height of the thread at this point, `[0, 1]`.
    height: f64,
    /// d(height)/d(axis), in units of height per pixel.
    slope: f64,
    /// Position along the thread's own axis, in pixels.
    along: f64,
}

/// Everything the pixel loop needs, precomputed once.
#[derive(Debug)]
pub struct Weaver<'a> {
    draft: &'a Draft,
    sin: SinTable,
    /// For each integer column, the nearest warp index.
    warp_at: Vec<u32>,
    /// For each integer row, the nearest weft index.
    weft_at: Vec<u32>,
    side: f64,
    light: Vec3,
    half_vector: Vec3,
    /// Warm highlight colour, linear light.
    specular: Rgb,
}

impl<'a> Weaver<'a> {
    /// Prepare the shader for a draft on a `side`-pixel square.
    #[must_use]
    pub fn new(draft: &'a Draft, side: f64) -> Self {
        let columns = side.ceil() as usize + 2;
        let mut warp_at = vec![0_u32; columns];
        let mut cursor = 0_usize;
        for (column, slot) in warp_at.iter_mut().enumerate() {
            let x = column as f64 + 0.5;
            while cursor + 1 < draft.warp.len()
                && (draft.warp[cursor + 1].center - x).abs() < (draft.warp[cursor].center - x).abs()
            {
                cursor += 1;
            }
            *slot = cursor as u32;
        }
        let mut weft_at = vec![0_u32; columns];
        let mut cursor = 0_usize;
        for (row, slot) in weft_at.iter_mut().enumerate() {
            let y = row as f64 + 0.5;
            while cursor + 1 < draft.weft.len()
                && (draft.weft[cursor + 1].center - y).abs() < (draft.weft[cursor].center - y).abs()
            {
                cursor += 1;
            }
            *slot = cursor as u32;
        }

        let light = Vec3 {
            x: -0.42,
            y: -0.55,
            z: 0.72,
        }
        .normalized();
        let half_vector = Vec3 {
            x: light.x,
            y: light.y,
            z: light.z + 1.0,
        }
        .normalized();

        Weaver {
            draft,
            sin: SinTable::new(),
            warp_at,
            weft_at,
            side,
            light,
            half_vector,
            specular: Rgb::new(1.0, 0.955, 0.880),
        }
    }

    fn warp_center(&self, index: usize, y: f64) -> f64 {
        let thread = &self.draft.warp[index];
        thread.center + thread.drift * self.sin.at(y * thread.drift_freq + thread.drift_phase)
    }

    fn warp_half(&self, index: usize, y: f64) -> f64 {
        let thread = &self.draft.warp[index];
        thread.half * (1.0 + thread.slub * self.sin.at(y * thread.slub_freq + thread.slub_phase))
    }

    fn weft_center(&self, index: usize, x: f64) -> f64 {
        let pick = &self.draft.weft[index];
        pick.center + pick.drift * self.sin.at(x * pick.drift_freq + pick.drift_phase)
    }

    fn weft_half(&self, index: usize, x: f64) -> f64 {
        let pick = &self.draft.weft[index];
        pick.half * (1.0 + pick.slub * self.sin.at(x * pick.slub_freq + pick.slub_phase))
    }

    /// Height of warp `i` at `y`, interpolating the binding sampled at the
    /// pick centres, plus its slope.
    fn warp_height(&self, i: usize, y: f64, j: usize) -> (f64, f64) {
        let weft = &self.draft.weft;
        if weft.is_empty() {
            return (1.0, 0.0);
        }
        let center = weft[j].center;
        let (lo, hi) = if y >= center {
            (j, (j + 1).min(weft.len() - 1))
        } else {
            (j.saturating_sub(1), j)
        };
        let a = f64::from(u8::from(self.draft.over(i, lo)));
        let b = f64::from(u8::from(self.draft.over(i, hi)));
        if lo == hi {
            return (a, 0.0);
        }
        let span = weft[hi].center - weft[lo].center;
        if span.abs() <= f64::MIN_POSITIVE {
            return (a, 0.0);
        }
        let t = ((y - weft[lo].center) / span).clamp(0.0, 1.0);
        let height = a + (b - a) * smoothstep(t);
        // d/dt of smoothstep is 6t(1−t).
        let slope = (b - a) * 6.0 * t * (1.0 - t) / span;
        (height, slope)
    }

    /// Height of weft `j` at `x`, and its slope.
    fn weft_height(&self, j: usize, x: f64, i: usize) -> (f64, f64) {
        let warp = &self.draft.warp;
        if warp.is_empty() {
            return (1.0, 0.0);
        }
        let center = warp[i].center;
        let (lo, hi) = if x >= center {
            (i, (i + 1).min(warp.len() - 1))
        } else {
            (i.saturating_sub(1), i)
        };
        let a = f64::from(u8::from(!self.draft.over(lo, j)));
        let b = f64::from(u8::from(!self.draft.over(hi, j)));
        if lo == hi {
            return (a, 0.0);
        }
        let span = warp[hi].center - warp[lo].center;
        if span.abs() <= f64::MIN_POSITIVE {
            return (a, 0.0);
        }
        let t = ((x - warp[lo].center) / span).clamp(0.0, 1.0);
        let height = a + (b - a) * smoothstep(t);
        let slope = (b - a) * 6.0 * t * (1.0 - t) / span;
        (height, slope)
    }

    /// Which warp index, if any, covers `x` at row `y`, and how far across.
    fn sample_warp(&self, x: f64, y: f64, j: usize) -> Option<(usize, Sample)> {
        let column = (x as usize).min(self.warp_at.len() - 1);
        let guess = self.warp_at[column] as usize;
        let lo = guess.saturating_sub(1);
        let hi = (guess + 1).min(self.draft.warp.len().saturating_sub(1));
        let mut best: Option<(usize, f64)> = None;
        for index in lo..=hi {
            if index >= self.draft.warp.len() {
                break;
            }
            let center = self.warp_center(index, y);
            let half = self.warp_half(index, y);
            if half <= 0.0 {
                continue;
            }
            let across = (x - center) / half;
            if across.abs() < 1.0 && best.is_none_or(|(_, prev)| across.abs() < prev.abs()) {
                best = Some((index, across));
            }
        }
        let (index, across) = best?;
        let (height, slope) = self.warp_height(index, y, j);
        Some((
            index,
            Sample {
                across,
                height,
                slope,
                along: y,
            },
        ))
    }

    /// Which weft index, if any, covers `y` at column `x`.
    fn sample_weft(&self, x: f64, y: f64, i: usize) -> Option<(usize, Sample)> {
        let row = (y as usize).min(self.weft_at.len() - 1);
        let guess = self.weft_at[row] as usize;
        let lo = guess.saturating_sub(1);
        let hi = (guess + 1).min(self.draft.weft.len().saturating_sub(1));
        let mut best: Option<(usize, f64)> = None;
        for index in lo..=hi {
            if index >= self.draft.weft.len() {
                break;
            }
            let center = self.weft_center(index, x);
            let half = self.weft_half(index, x);
            if half <= 0.0 {
                continue;
            }
            let across = (y - center) / half;
            if across.abs() < 1.0 && best.is_none_or(|(_, prev)| across.abs() < prev.abs()) {
                best = Some((index, across));
            }
        }
        let (index, across) = best?;
        let (height, slope) = self.weft_height(index, x, i);
        Some((
            index,
            Sample {
                across,
                height,
                slope,
                along: x,
            },
        ))
    }

    /// Shade one yarn fragment, in linear light.
    #[allow(clippy::too_many_arguments)]
    fn shade(
        &self,
        base: Rgb,
        sample: &Sample,
        vertical: bool,
        twist: f64,
        twist_phase: f64,
        sheen: f64,
        x: f64,
        y: f64,
    ) -> Rgb {
        let u = sample.across.clamp(-1.0, 1.0);
        let nz = (1.0 - u * u).max(0.0).sqrt();
        let tilt = -sample.slope * CRIMP_TILT;
        let normal = if vertical {
            Vec3 {
                x: u * FLATTEN,
                y: tilt,
                z: nz,
            }
        } else {
            Vec3 {
                x: tilt,
                y: u * FLATTEN,
                z: nz,
            }
        }
        .normalized();

        let diffuse = normal.dot(self.light).max(0.0);
        let spec_cos = normal.dot(self.half_vector).max(0.0);
        // A 20th-power specular, by squaring: s² · s⁴ · s⁸ · s⁴ … written as
        // repeated squaring so no `powf` is involved (§10.11).
        let s2 = spec_cos * spec_cos;
        let s4 = s2 * s2;
        let s8 = s4 * s4;
        let s16 = s8 * s8;
        let specular = s16 * s4;

        // Ply twist: a spun yarn is a helix, so the highlight breaks into
        // bands that lean across the thread. This is the detail that stops a
        // thread looking like extruded plastic.
        let turns = sample.along / twist.max(0.5) + twist_phase / TAU + u * 0.20;
        let twist_wave = self.sin.at(turns);
        let twist_light = 1.0 + 0.085 * twist_wave;
        let twist_spec = 0.45 + 0.55 * (0.5 + 0.5 * twist_wave);

        // The thread's own edges are occluded by its neighbours. This used to
        // be 0.34, which — on top of the gap between threads — made every yarn
        // read as a string of separate beads rather than one continuous thread
        // diving under the next.
        let edge_ao = 1.0 - 0.21 * smoothstep_range(0.55, 1.0, u.abs());
        // Descending into the cloth means walking into the shadow of the yarn
        // crossing above.
        let height = sample.height.clamp(0.0, 1.0);
        let contact = 0.46 + 0.54 * smoothstep_range(0.0, 0.72, height);
        let ambient = AMBIENT_MIN + AMBIENT_RISE * height;

        // Loose fibre. Sampled on a grid stretched *along* the yarn, so the
        // noise comes out as streaks lying the way the fibres do rather than
        // as isotropic television snow — which is the difference between wool
        // and moulded rubber.
        let (fx, fy) = if vertical {
            ((x * 2.6) as i64, (y * 0.75) as i64)
        } else {
            ((x * 0.75) as i64, (y * 2.6) as i64)
        };
        let grain = hash2(fx, fy) - 0.5;
        let speck = hash2(x as i64 * 3 + 5, y as i64 * 3 + 9) - 0.5;
        let fibre =
            1.0 + grain * (0.10 + 0.24 * smoothstep_range(0.45, 1.0, u.abs())) + speck * 0.045;

        // Dye unevenness: a skein dyed in a pot is darker where it was packed
        // tight, and that variation runs *along* the yarn, not across it.
        // Without it every thread of one colour is literally the same colour
        // and the cloth looks printed.
        let uneven = 1.0 + 0.10 * self.sin.at(sample.along * 0.0055 + twist_phase / TAU);

        let lit = (ambient + KD * diffuse) * edge_ao * contact * twist_light * fibre * uneven;
        let gloss = specular * sheen * twist_spec * contact * 0.88;
        base.scale(lit.max(0.0)) + self.specular.scale(gloss)
    }

    /// The colour of one sample point, in linear light.
    fn sample_point(&self, x: f64, y: f64) -> Rgb {
        let column = (x as usize).min(self.warp_at.len() - 1);
        let row = (y as usize).min(self.weft_at.len() - 1);
        let near_warp = self.warp_at[column] as usize;
        let near_weft = self.weft_at[row] as usize;

        let warp_hit = self.sample_warp(x, y, near_weft);
        let weft_hit = self.sample_weft(x, y, near_warp);

        let choose_warp = match (&warp_hit, &weft_hit) {
            (Some(_), None) => true,
            (None, Some(_)) => false,
            (None, None) => {
                // Open cloth: the shadow pocket. Depth comes from how far the
                // point is from any yarn, and a few stray fibres cross it.
                let grain = hash2(x as i64 * 3 + 7, y as i64 * 3 + 11);
                let depth = 0.55 + 0.45 * grain;
                return self.draft.interstice.scale(depth);
            }
            (Some((_, warp)), Some((_, weft))) => {
                // **The z-buffer**, which is what a weave physically is. The
                // small coverage term breaks ties in favour of whichever yarn
                // the point is deeper inside, which is what keeps the corners
                // of a crossing from shimmering.
                let warp_score = warp.height + 0.10 * (1.0 - warp.across.abs());
                let weft_score = weft.height + 0.10 * (1.0 - weft.across.abs());
                warp_score >= weft_score
            }
        };

        if choose_warp {
            let (index, sample) = warp_hit.expect("the z-buffer chose a warp it found");
            let thread = &self.draft.warp[index];
            self.shade(
                thread.color,
                &sample,
                true,
                thread.twist,
                thread.twist_phase,
                thread.sheen,
                x,
                y,
            )
        } else {
            let (index, sample) = weft_hit.expect("the z-buffer chose a weft it found");
            let pick = &self.draft.weft[index];
            self.shade(
                pick.color,
                &sample,
                false,
                pick.twist,
                pick.twist_phase,
                pick.sheen,
                x,
                y,
            )
        }
    }

    /// Large-scale illumination: cloth is never lit flat, and the falloff is
    /// most of what makes an image read as a photograph of an object rather
    /// than as a texture swatch.
    ///
    /// Fixed-population under §7.2.3 tier 1 — one vignette and one drape wave
    /// per render, identical on every subject — and part of the plate's ground
    /// (§11.11.5).
    fn illumination(&self, x: f64, y: f64) -> f64 {
        let half = self.side / 2.0;
        let dx = (x - half) / half;
        let dy = (y - half) / half;
        let r2 = dx * dx + dy * dy;
        let vignette = 1.0 - 0.17 * r2 * (0.55 + 0.45 * r2);
        let drape = 1.0
            + 0.055 * self.sin.at(x / (self.side * 1.7) + 0.31)
            + 0.045 * self.sin.at(y / (self.side * 2.3) + 0.67)
            + 0.030 * self.sin.at((x + y * 0.6) / (self.side * 0.9) + 0.13);
        vignette * drape
    }

    /// Render the cloth into an RGBA byte buffer, `supersample²` samples per
    /// pixel.
    #[must_use]
    pub fn render(&self, size: u32, supersample: u32, encoder: &SrgbEncoder) -> Vec<u8> {
        let size_usize = size as usize;
        let mut out = vec![0_u8; size_usize * size_usize * 4];
        let steps = supersample.max(1);
        let step = 1.0 / f64::from(steps);
        let weight = 1.0 / f64::from(steps * steps);

        for row in 0..size_usize {
            for column in 0..size_usize {
                let mut accumulated = Rgb::new(0.0, 0.0, 0.0);
                for sy in 0..steps {
                    let y = row as f64 + (f64::from(sy) + 0.5) * step;
                    for sx in 0..steps {
                        let x = column as f64 + (f64::from(sx) + 0.5) * step;
                        accumulated = accumulated + self.sample_point(x, y);
                    }
                }
                let lit = accumulated.scale(
                    weight * EXPOSURE * self.illumination(column as f64 + 0.5, row as f64 + 0.5),
                );
                let [r, g, b] = encoder.encode_rgb(lit);
                let offset = (row * size_usize + column) * 4;
                out[offset] = r;
                out[offset + 1] = g;
                out[offset + 2] = b;
                out[offset + 3] = 255;
            }
        }
        out
    }
}

#[cfg(test)]
mod table_tests {
    use super::*;

    /// The sine table is `libm::sin`, sampled and interpolated — asserted
    /// against the closed form rather than against a committed dump, exactly
    /// as `field::light`'s encode LUT is (§10.11: a deterministic function of
    /// a transfer is not a committed table).
    ///
    /// Mutation: `SIN_LUT` at 64 fails with *"worst sine-table error
    /// 0.0012030913360014939"*; dropping the linear interpolation leaves the
    /// nearest-sample error, which is 7.7e-4 even at the shipped length.
    #[test]
    fn the_sine_table_is_libms_sine() {
        let table = SinTable::new();
        let mut worst = 0.0_f64;
        for step in 0..10_000 {
            let turns = -3.0 + 7.0 * f64::from(step) / 10_000.0;
            let exact = libm::sin(TAU * turns);
            worst = worst.max((table.at(turns) - exact).abs());
        }
        assert!(worst < 1e-6, "worst sine-table error {worst}");
        // The anchors, and the wrap: `at` is periodic in turns by
        // construction, so a phase of 1.25 and one of −2.75 are one value.
        assert!((table.at(0.0)).abs() < 1e-12);
        assert!((table.at(0.25) - 1.0).abs() < 1e-6);
        assert!((table.at(1.25) - table.at(-2.75)).abs() < 1e-12);
        // A non-finite phase must not index out of bounds.
        assert!(table.at(f64::NAN).abs() < 1e-12);
        assert!(table.at(f64::INFINITY).abs() < 1e-12);
    }
}
