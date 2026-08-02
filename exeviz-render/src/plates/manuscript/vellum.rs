//! The support: a sheet of calfskin, and the two global passes §7.11 calls
//! normative.
//!
//! > Finally, two cheap global passes carry more than any of the above: every
//! > painted edge is walked in short steps and displaced by about a pixel, and
//! > a final pass adds **pigment grain in proportion to each pixel's
//! > saturation**, so ground lapis and cinnabar are mineral while the vellum
//! > stays smooth. Without them the page is flat vector art.
//!
//! The first of those lives in [`super::ornament`] (every painted edge is
//! built by [`super::ornament::hand_rect`] and friends); the second is
//! [`patina`], the last thing that touches the page.
//!
//! # The noise is the foundation's
//!
//! The prototype carried a private `Lattice`: a wrapping `n × n` value grid
//! with a smoothstep fade, allocated per octave. §7.2.6 puts value noise in
//! `field/` for exactly this reason — "six prototypes wrote their own value
//! noise … every duplicate is a place where two plates can disagree about a
//! transcendental" — so the mottle here is [`Noise::fbm`] and the grain is
//! [`Noise::at`], and this file allocates nothing.
//!
//! # Ground texture, and what §7.2.1 says about it
//!
//! Every mark in this module is **uniform ground texture**: the mottle, the
//! follicles, the stains, the cockling and the pigment grain are the same
//! everywhere on the sheet and carry no spatial claim. §7.2.1 corollary 1
//! exempts exactly that — "manuscript's pigment grain" is one of the six
//! things it names — and the exemption is why this is material rather than
//! the plate's finest structural band.

use tiny_skia::{Color, ColorU8, PathBuilder};

use crate::canvas::{polygon_path, turns, Canvas, Point};
use crate::field::noise::Noise;
use crate::seed::LayerNoise;

use super::ink;

/// Lattice frequency of the coarsest mottle, in cycles across the leaf.
const MOTTLE_FREQUENCY: f64 = 9.0;

/// Octaves in the mottle.
const MOTTLE_OCTAVES: u32 = 4;

/// Lattice frequency of the skin's finest grain, in cycles across the leaf.
const GRAIN_FREQUENCY: f64 = 509.0;

/// How far into the leaf the cockling reaches, as a fraction of the edge.
const COCKLE_FRACTION: f64 = 0.16;

/// Hair follicles on the sheet — a fixed population (§7.2.3), so it is quoted
/// as a count and not against any `Features` value.
pub const FOLLICLES: u32 = 900;

/// Handling stains on the sheet. Fixed population, same rule.
pub const STAINS: u32 = 7;

/// Peak pigment grain, in sRGB codes, at full saturation.
///
/// §7.11's "pigment grain in proportion to each pixel's saturation, so ground
/// lapis and cinnabar are mineral while the vellum stays smooth". The
/// proportion is `saturation²`, so the vellum — whose saturation is about
/// 0.24 — takes 6% of this and the lapis takes most of it.
pub const GRAIN_CODES: f64 = 20.0;

/// Lay the skin down over the whole canvas.
pub fn lay(canvas: &mut Canvas, noise: Noise, grain: Noise, warmth: f64) {
    let size = canvas.size();
    let base = ink::mix(ink::vellum(), ink::vellum_warm(), warmth);
    let shade = ink::vellum_shade();
    let (br, bg, bb) = (base.red(), base.green(), base.blue());
    let (sr, sg, sb) = (shade.red(), shade.green(), shade.blue());
    let edge = f64::from(size) * COCKLE_FRACTION;

    let pixels = canvas.pixmap_mut().pixels_mut();
    for y in 0..size {
        let fy = f64::from(y) / f64::from(size);
        for x in 0..size {
            let fx = f64::from(x) / f64::from(size);
            let mottle = 0.5 + 0.5 * noise.fbm(fx, fy, MOTTLE_FREQUENCY, MOTTLE_OCTAVES);
            let speck = grain.at(fx * GRAIN_FREQUENCY, fy * GRAIN_FREQUENCY) - 0.5;
            let mut t = 0.91 * mottle + 0.09 * speck;
            // Cockling: the edges of a leaf are darker and greasier.
            let near_x = f64::from(x).min(f64::from(size) - f64::from(x));
            let near_y = f64::from(y).min(f64::from(size) - f64::from(y));
            let near = near_x.min(near_y);
            if near < edge {
                let k = 1.0 - near / edge;
                t += 0.40 * k * k;
            }
            #[allow(clippy::cast_possible_truncation)]
            let k = (t.clamp(0.0, 1.0) * 0.52) as f32;
            let index = (y as usize) * (size as usize) + (x as usize);
            pixels[index] = Color::from_rgba(
                br + (sr - br) * k,
                bg + (sg - bg) * k,
                bb + (sb - bb) * k,
                1.0,
            )
            .unwrap_or(base)
            .premultiply()
            .to_color_u8();
        }
    }
}

/// Hair follicles: the fine speckle that says "skin" rather than "paper".
pub fn follicles(canvas: &mut Canvas, noise: LayerNoise, count: u32) {
    let size = f64::from(canvas.size());
    for index in 0..u64::from(count) {
        let x = noise.unit(index * 7 + 11) * size;
        let y = noise.unit(index * 7 + 12) * size;
        let radius = canvas.px(0.7 + 1.7 * noise.unit(index * 7 + 13));
        let alpha = 0.25 + 0.55 * noise.unit(index * 7 + 14);
        let mut builder = PathBuilder::new();
        #[allow(clippy::cast_possible_truncation)]
        builder.push_circle(x as f32, y as f32, radius as f32);
        if let Some(path) = builder.finish() {
            canvas.fill_path(&path, ink::fade(ink::vellum_follicle(), alpha));
        }
    }
}

/// A few translucent stains and a scuff or two.
pub fn stains(canvas: &mut Canvas, noise: LayerNoise, count: u32) {
    let size = f64::from(canvas.size());
    for index in 0..u64::from(count) {
        let cx = noise.unit(index * 13 + 101) * size;
        let cy = noise.unit(index * 13 + 102) * size;
        let radius = size * (0.05 + 0.14 * noise.unit(index * 13 + 103));
        let alpha = 0.05 + 0.07 * noise.unit(index * 13 + 104);
        let lobes = 24_u64;
        let mut points = Vec::with_capacity(lobes as usize);
        for lobe in 0..lobes {
            #[allow(clippy::cast_precision_loss)]
            let angle = turns(lobe as f64 / lobes as f64);
            let wobble = 0.62 + 0.55 * noise.unit(index * 13 + 200 + lobe);
            points.push(Point::new(
                cx + radius * wobble * libm::cos(angle),
                cy + radius * wobble * 0.8 * libm::sin(angle),
            ));
        }
        if let Some(path) = polygon_path(&points) {
            canvas.fill_path(&path, ink::fade(ink::vellum_shade(), alpha));
        }
    }
}

/// The final pass: everything painted is sunk back into the skin.
///
/// A mottle, a vignette, the shadow of the gutter where the leaf turns into
/// the binding, and the pigment grain of §7.11. Drawn **after** the
/// illumination so the gold and the lapis sit *in* the page rather than on top
/// of it — which is most of the difference between a photograph of a
/// manuscript and a diagram of one.
pub fn patina(canvas: &mut Canvas, noise: Noise, grain: LayerNoise) {
    let size = canvas.size();
    let edge = f64::from(size);
    let shade = ink::vellum_shade();
    let (sr, sg, sb) = (
        f64::from(shade.red()),
        f64::from(shade.green()),
        f64::from(shade.blue()),
    );

    let pixels = canvas.pixmap_mut().pixels_mut();
    for y in 0..size {
        let fy = f64::from(y) / edge;
        for x in 0..size {
            let fx = f64::from(x) / edge;
            let mottle = 0.5 + 0.5 * noise.fbm(fx, fy, 13.0, 3);
            let mut k = 0.15 * mottle;
            // The gutter: this leaf is bound on its left.
            k += 0.26 * libm::exp(-fx / 0.042);
            // Handling, and the fore-edge.
            k += 0.13 * libm::exp(-(1.0 - fx) / 0.030);
            k += 0.09 * libm::exp(-fy / 0.032);
            k += 0.11 * libm::exp(-(1.0 - fy) / 0.034);
            // A soft vignette.
            let dx = fx - 0.5;
            let dy = fy - 0.48;
            k += 0.11 * (dx * dx + dy * dy) * 2.4;
            let k = k.clamp(0.0, 0.50);

            let index = (y as usize) * (size as usize) + (x as usize);
            let pixel = pixels[index];
            let (r, g, b) = (
                f64::from(pixel.red()),
                f64::from(pixel.green()),
                f64::from(pixel.blue()),
            );
            // Pigment grain. Ground lapis and ground cinnabar are *mineral*;
            // a flat digital fill is the one thing that never happens on a
            // page. In proportion to saturation, so the vellum stays smooth
            // and the paint does not.
            let high = r.max(g).max(b);
            let low = r.min(g).min(b);
            let saturation = if high > 1.0 { (high - low) / high } else { 0.0 };
            let speck = grain.signed((u64::from(y) << 20) ^ u64::from(x) ^ 0x51_9A_2B_11)
                * GRAIN_CODES
                * saturation
                * saturation;
            let (r, g, b) = (
                (r + speck).clamp(0.0, 255.0),
                (g + speck * 0.92).clamp(0.0, 255.0),
                (b + speck * 0.78).clamp(0.0, 255.0),
            );
            // Toward the shade colour, scaled by the pixel's own value so that
            // ink stays ink and gold merely dims.
            let blend = |channel: f64, target: f64| {
                let toward = channel * (1.0 - k) + (channel * target / 255.0) * k;
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let code = toward.clamp(0.0, 255.0) as u8;
                code
            };
            pixels[index] =
                ColorU8::from_rgba(blend(r, sr), blend(g, sg), blend(b, sb), 255).premultiply();
        }
    }
}
