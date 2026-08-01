//! The ground: a three-stop dusk sky through a 512-entry LUT, a broad cubic
//! glow, and the ±0.5-code dither that keeps the gradient off the bands
//! (design §7.15).
//!
//! **This module is the whole of [`Plate::ground`](crate::plate::Plate)**
//! (§11.11.5). The plate's ground is its sky with no birds in it, and both the
//! real render and the control call [`Sky::paint`] and [`Sky::encode`] — one
//! implementation, so a control that drifts from the thing it controls is not
//! available as a mistake.
//!
//! # Palette provenance: **authored** (§7.2.5)
//!
//! > *authored* (marbling, girih, manuscript, orrery, score, loom, specimen,
//! > cartography, murmuration)
//!
//! Three **chosen** Oklch stops, identical on every binary, interpolated in
//! Oklch, converted once each into sRGB through the shared machinery (§7.4.2's
//! gamut mapper included), and read back per pixel. What the LUT computes is
//! the *conversion*, which every plate's palette does through that same
//! machinery; the gradient itself is authored, and the only thing the
//! fingerprint decides about this sky is where the glow sits. §7.2.5 listed
//! this sky under *computed* until PR 18's review round corrected it.
//!
//! The middle stop is near-neutral and that is not a taste: a straight Oklch
//! mix from a blue zenith to a warm horizon runs its short hue arc **through
//! green**, and a green sky reads as a fault. Passing through low chroma is
//! what a real dusk does.
//!
//! # Linear light, and one sRGB encode at the end (§7.4.4)
//!
//! > Several plates sidestep the question entirely by writing RGB bytes
//! > straight into the pixmap (loom, marbling, murmuration, interference),
//! > which is permitted and is the reason those plates' shading is specified in
//! > linear light with one sRGB encode at the end.
//!
//! So the LUT holds **linear** light, the flock's Beer–Lambert slabs composite
//! in linear light ([`crate::tone::absorb`]), and [`Sky::encode`] is the single
//! encode. The prototype composited in sRGB code space, which is the same
//! picture only where α is 0 or 1.
//!
//! # Why the LUT is interpolated, and what that fixed
//!
//! The LUT is 512 entries of 8-bit sRGB — the only form
//! [`Oklch::to_srgb8`](crate::palette::Oklch::to_srgb8) offers — and the
//! prototype indexed it with a truncated index and wrote the byte. That makes
//! every sky pixel an **integer** code, and `round(code + d)` for
//! `d ∈ [−0.5, 0.5)` is `code`: the ±0.5 dither the plate carries against
//! banding moved **3** sky pixels of 262,144 — the three whose fractional code
//! lands exactly on a rounding boundary — when the whole gradient is what it
//! exists for.
//!
//! Reading the LUT with linear interpolation between entries restores a
//! continuous gradient, and the dither then does what it is for: **14,642** of
//! the same 262,144.
//! `the_dither_moves_the_sky_a_quantised_lut_would_not` measures both, with the
//! prototype's quantised form kept in the suite as the control.

use tiny_skia::Pixmap;

use crate::field::light::{linear_to_srgb, Rgb};
use crate::palette::Oklch;
use crate::seed::LayerNoise;

use super::seeding::{unit, Draw};

/// Entries in the sky LUT (§7.15, §10.11's table list).
///
/// Output-defining: a different length is a different gradient. 512 is enough
/// that adjacent entries differ by at most **one** 8-bit code over the whole
/// ramp — measured by `every_colour_this_plate_can_draw_is_inside_srgb`, which
/// also measures 2 codes at 64 entries — and that is what makes the
/// interpolation below a smooth ramp rather than a staircase with rounded
/// corners.
pub(super) const LUT_LEN: usize = 512;

/// How the sky is coloured. Fixed in the shipped plate; the tests and the dev
/// harness vary it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkyLook {
    /// Oklch lightness at the zenith.
    pub top_l: f64,
    /// Oklch lightness at the horizon.
    pub bottom_l: f64,
    /// How much of the gradient the glow displaces.
    pub glow: f64,
    /// Read the LUT with nearest-neighbour indexing instead of interpolating —
    /// **the prototype's form**, kept so the dither's control can be rendered
    /// rather than described (§11.8.1 rule 1).
    pub quantised_lut: bool,
    /// Apply the ±0.5-code dither. Off is the other control.
    pub dither: bool,
    /// Mix zenith straight to horizon, **dropping the near-neutral middle
    /// stop** — §7.15's own named failure, kept renderable rather than
    /// described: "a straight Oklch blue→gold sky runs its short hue arc
    /// through green and reads as a fault".
    pub straight_mix: bool,
}

impl SkyLook {
    /// What ships (§7.15).
    pub const SHIPPED: SkyLook = SkyLook {
        top_l: 0.845,
        bottom_l: 0.955,
        glow: 0.16,
        quantised_lut: false,
        dither: true,
        straight_mix: false,
    };
}

/// The sky's three Oklch stops: zenith, middle, horizon.
///
/// **One definition**, called by [`Sky::new`] and by
/// `every_colour_this_plate_can_draw_is_inside_srgb`. The first version of that
/// test built its own copy of these three colours, which meant it was
/// enumerating a palette nothing drew: review put the zenith 10× out of gamut,
/// turned the middle stop green and deleted the middle stop outright, and the
/// suite stayed green through all three.
#[must_use]
pub(super) fn stops(look: SkyLook) -> [Oklch; 3] {
    [
        Oklch::new(look.top_l, 0.026, 252.0),
        Oklch::new((look.top_l + look.bottom_l) * 0.5 + 0.010, 0.006, 292.0),
        Oklch::new(look.bottom_l, 0.030, 82.0),
    ]
}

/// The ramp colour at `t ∈ [0, 1]`, zenith to horizon — the LUT's own recipe,
/// before the 8-bit conversion.
///
/// With [`SkyLook::straight_mix`] the middle stop is skipped, which is the
/// control: §7.15's "a straight Oklch blue→gold sky runs its short hue arc
/// through green and reads as a fault."
#[must_use]
pub(super) fn ramp(look: SkyLook, t: f64) -> Oklch {
    let [top, middle, bottom] = stops(look);
    if look.straight_mix {
        return top.mix(bottom, t.clamp(0.0, 1.0));
    }
    if t < 0.5 {
        top.mix(middle, t * 2.0)
    } else {
        middle.mix(bottom, (t - 0.5) * 2.0)
    }
}

impl Default for SkyLook {
    fn default() -> Self {
        SkyLook::SHIPPED
    }
}

/// The sky's three Oklch stops, and where the glow sits.
pub(super) struct Sky {
    /// Linear-light RGB, `LUT_LEN` entries, zenith first.
    lut: Vec<[f32; 3]>,
    /// Glow centre in frame fractions.
    centre: (f64, f64),
    look: SkyLook,
}

/// Falloff radius² of the glow, in frame fractions.
const GLOW_R2: f64 = 0.62;

impl Sky {
    /// Build the LUT and place the glow.
    ///
    /// `noise` is the `"sky"` layer (§7.15: "the wind, shear and swirl fields
    /// are all drawn from `"sky"`; they are one seeded air, not three" — and
    /// the glow is part of that air).
    pub(super) fn new(look: SkyLook, noise: LayerNoise) -> Self {
        #[allow(clippy::cast_precision_loss)]
        let last = (LUT_LEN - 1) as f64;
        let lut = (0..LUT_LEN)
            .map(|index| {
                #[allow(clippy::cast_precision_loss)]
                let t = index as f64 / last;
                let [r, g, b] = ramp(look, t).to_srgb8();
                let linear = Rgb::new(
                    f64::from(r) / 255.0,
                    f64::from(g) / 255.0,
                    f64::from(b) / 255.0,
                )
                .to_linear();
                #[allow(clippy::cast_possible_truncation)]
                [linear.r as f32, linear.g as f32, linear.b as f32]
            })
            .collect();
        Sky {
            lut,
            centre: (
                0.34 + 0.32 * unit(noise, Draw::Glow { slot: 0 }),
                0.62 + 0.16 * unit(noise, Draw::Glow { slot: 1 }),
            ),
            look,
        }
    }

    /// The LUT entry at `t ∈ [0, 1]`, in linear light.
    fn at(&self, t: f64) -> [f32; 3] {
        #[allow(clippy::cast_precision_loss)]
        let x = t.clamp(0.0, 1.0) * (LUT_LEN - 1) as f64;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let index = (x as usize).min(LUT_LEN - 1);
        if self.look.quantised_lut {
            return self.lut[index];
        }
        let next = (index + 1).min(LUT_LEN - 1);
        #[allow(clippy::cast_precision_loss)]
        let fraction = x - index as f64;
        #[allow(clippy::cast_possible_truncation)]
        let f = fraction as f32;
        let (a, b) = (self.lut[index], self.lut[next]);
        [
            a[0] + (b[0] - a[0]) * f,
            a[1] + (b[1] - a[1]) * f,
            a[2] + (b[2] - a[2]) * f,
        ]
    }

    /// Fill a linear-light image with the sky.
    ///
    /// The gradient runs top to bottom and the glow displaces it upward by
    /// `look.glow` where it is brightest. The falloff is **cubic**: a quadratic
    /// one is C⁰ at the rim and leaves a faint visible ring, which the
    /// prototype found and named.
    pub(super) fn paint(&self, image: &mut [[f32; 3]], width: usize, height: usize) {
        #[allow(clippy::cast_precision_loss)]
        let (w, h) = (width as f64, height as f64);
        for y in 0..height {
            #[allow(clippy::cast_precision_loss)]
            let v = (y as f64 + 0.5) / h;
            for x in 0..width {
                #[allow(clippy::cast_precision_loss)]
                let u = (x as f64 + 0.5) / w;
                let dx = u - self.centre.0;
                let dy = v - self.centre.1;
                let q = 1.0 - ((dx * dx + dy * dy) / GLOW_R2).min(1.0);
                let glow = q * q * q;
                let t = v * (1.0 - self.look.glow) + glow * self.look.glow;
                image[y * width + x] = self.at(t);
            }
        }
    }

    /// **The one sRGB encode** (§7.4.4): linear light → 8-bit codes, with the
    /// ±0.5-code indexed dither against banding.
    ///
    /// The dither is §7.2.1 corollary 1's exempt *ground texture* — "uniform by
    /// construction, carries no spatial claim" — and it is indexed by pixel
    /// (§6.3), never by iteration position, so it is the same noise however the
    /// loop is walked.
    pub(super) fn encode(&self, image: &[[f32; 3]], pixmap: &mut Pixmap, grain: LayerNoise) {
        let pixels = pixmap.pixels_mut();
        for (index, (linear, out)) in image.iter().zip(pixels.iter_mut()).enumerate() {
            let dither = if self.look.dither {
                grain.signed(index as u64) * 0.5
            } else {
                0.0
            };
            let code = |channel: f32| -> u8 {
                let value = linear_to_srgb(f64::from(channel)) * 255.0 + dither;
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let quantised = (value + 0.5).clamp(0.0, 255.0) as u8;
                quantised
            };
            *out = tiny_skia::ColorU8::from_rgba(
                code(linear[0]),
                code(linear[1]),
                code(linear[2]),
                255,
            )
            .premultiply();
        }
    }
}
