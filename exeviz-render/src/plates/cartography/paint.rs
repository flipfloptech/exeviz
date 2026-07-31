//! The two per-pixel passes: the paper the sheet is printed on, and the wash
//! of sea, hypsometric tint, relief shading and province colour laid under all
//! the line work.
//!
//! Washes are deliberately weak — a hand-tinted engraving is ink first and
//! colour second — and everything that carries information is a line drawn on
//! top of this. §7.10 fixes the plan and [`super::ink`] fixes the swatches;
//! what lives here is how they are laid down.
//!
//! Both passes write RGB bytes straight into the pixmap, which §7.4.4 permits
//! and four other plates do. Nothing here uses a blend mode, so the two
//! off-limits ones (`ColorDodge`, `ColorBurn`, §2.3) cannot be reached from
//! this file at all.

use tiny_skia::PremultipliedColorU8;

use crate::canvas::{Canvas, Point};
use crate::field::noise::{smoothstep, Noise};

use super::field::Terrain;
use super::ink::Inks;

/// Where the unit square of the sheet lands on the canvas.
#[derive(Debug, Clone, Copy)]
pub(super) struct MapRect {
    /// Left edge in pixels.
    pub(super) x0: f64,
    /// Top edge in pixels.
    pub(super) y0: f64,
    /// Side in pixels.
    pub(super) side: f64,
}

impl MapRect {
    /// Canvas point for a unit coordinate.
    pub(super) fn at(self, u: f64, v: f64) -> Point {
        Point::new(self.x0 + u * self.side, self.y0 + v * self.side)
    }

    /// Unit coordinate for a canvas point.
    pub(super) fn unit(self, x: f64, y: f64) -> (f64, f64) {
        ((x - self.x0) / self.side, (y - self.y0) / self.side)
    }

    /// Pixels per unit of the sheet — the gauge every mark quoted in sheet
    /// units is drawn against.
    pub(super) fn scale(self) -> f64 {
        self.side
    }
}

/// A low-resolution colour field, blurred and sampled per pixel — how the
/// province washes get soft edges without a clip mask per section.
#[derive(Debug)]
pub(super) struct TintField {
    side: usize,
    rgb: Vec<[f32; 3]>,
    weight: Vec<f32>,
}

impl TintField {
    /// An empty field.
    pub(super) fn new(side: usize) -> Self {
        TintField {
            side,
            rgb: vec![[0.0; 3]; side * side],
            weight: vec![0.0; side * side],
        }
    }

    /// Set one cell's wash.
    pub(super) fn set(&mut self, x: usize, y: usize, colour: [f32; 3], weight: f32) {
        if x < self.side && y < self.side {
            self.rgb[y * self.side + x] = colour;
            self.weight[y * self.side + x] = weight;
        }
    }

    /// Soften the boundaries between provinces.
    pub(super) fn blur(&mut self, passes: u32) {
        let side = self.side;
        for channel in 0..3 {
            let mut plane: Vec<f32> = self.rgb.iter().map(|colour| colour[channel]).collect();
            super::field::blur(&mut plane, side, passes);
            for (index, value) in plane.into_iter().enumerate() {
                self.rgb[index][channel] = value;
            }
        }
        super::field::blur(&mut self.weight, side, passes);
    }

    /// Bilinear sample: `(colour, weight)`.
    pub(super) fn sample(&self, u: f64, v: f64) -> ([f64; 3], f64) {
        if self.side == 0 {
            return ([0.0; 3], 0.0);
        }
        #[allow(clippy::cast_precision_loss)]
        let side = self.side as f64;
        let fx = (u * side - 0.5).clamp(0.0, side - 1.0);
        let fy = (v * side - 0.5).clamp(0.0, side - 1.0);
        let x0 = fx.floor();
        let y0 = fy.floor();
        let tx = fx - x0;
        let ty = fy - y0;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (x0, y0) = (x0 as usize, y0 as usize);
        let x1 = (x0 + 1).min(self.side - 1);
        let y1 = (y0 + 1).min(self.side - 1);
        let mut colour = [0.0_f64; 3];
        for (channel, slot) in colour.iter_mut().enumerate() {
            let v00 = f64::from(self.rgb[y0 * self.side + x0][channel]);
            let v10 = f64::from(self.rgb[y0 * self.side + x1][channel]);
            let v01 = f64::from(self.rgb[y1 * self.side + x0][channel]);
            let v11 = f64::from(self.rgb[y1 * self.side + x1][channel]);
            let a = v00 + (v10 - v00) * tx;
            let b = v01 + (v11 - v01) * tx;
            *slot = a + (b - a) * ty;
        }
        let w00 = f64::from(self.weight[y0 * self.side + x0]);
        let w10 = f64::from(self.weight[y0 * self.side + x1]);
        let w01 = f64::from(self.weight[y1 * self.side + x0]);
        let w11 = f64::from(self.weight[y1 * self.side + x1]);
        let a = w00 + (w10 - w00) * tx;
        let b = w01 + (w11 - w01) * tx;
        (colour, a + (b - a) * ty)
    }
}

/// Peak lightness swing of the paper's mottle.
///
/// §7.2.1 corollary 1 **exempts** this: it is ground grain, uniform by
/// construction, carrying no spatial claim — the same exemption the tapestry's
/// ±3% pixel grain and the orrery's paper noise have.
const PAPER_MOTTLE: f64 = 0.030;

/// Peak swing of the laid fibre, which runs at two aspect ratios so the sheet
/// has a grain direction.
const PAPER_FIBRE: (f64, f64) = (0.014, 0.010);

/// How dark a fleck of pulp is, and how rare.
const PAPER_SPECK: (f64, f64) = (-0.16, 0.9965);

/// Depth of the vignette at the sheet's edge.
const VIGNETTE: f64 = 0.055;

/// How far in from the edge the vignette reaches.
const VIGNETTE_REACH: f64 = 0.30;

/// Paper: a warm rag ground with fibre, mottle, the odd fleck of pulp and a
/// breath of vignette.
pub(super) fn paper(canvas: &mut Canvas, grain: Noise, inks: &Inks) {
    let size = f64::from(canvas.size());
    let width = canvas.size() as usize;
    let base = inks.paper_rgb;
    let pixmap = canvas.pixmap_mut();
    for (index, pixel) in pixmap.pixels_mut().iter_mut().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let x = (index % width) as f64;
        #[allow(clippy::cast_precision_loss)]
        let y = (index / width) as f64;
        let u = x / size;
        let v = y / size;
        let mottle = grain.fbm(u, v, 6.0, 4) * PAPER_MOTTLE;
        let fibre = grain.signed(u * 900.0, v * 240.0) * PAPER_FIBRE.0
            + grain.signed(u * 240.0, v * 900.0) * PAPER_FIBRE.1;
        let speck = if grain.at(u * 512.0 + 17.0, v * 512.0 - 9.0) > PAPER_SPECK.1 {
            PAPER_SPECK.0
        } else {
            0.0
        };
        let edge = (u.min(v).min(1.0 - u).min(1.0 - v)).max(0.0);
        let vignette = -VIGNETTE * (1.0 - smoothstep(0.0, VIGNETTE_REACH, edge));
        let shade = 1.0 + mottle + fibre + vignette;
        *pixel = pack([
            (base[0] * shade + speck).clamp(0.0, 1.0),
            (base[1] * shade + speck).clamp(0.0, 1.0),
            (base[2] * shade + speck * 0.9).clamp(0.0, 1.0),
        ]);
    }
}

/// Strength of the province wash where a border is nearest (§7.10: "the owning
/// section washed as a band **inside** its own border").
pub(super) const TINT_STRENGTH: f64 = 0.46;

/// Sea, land tint, relief shading and province wash, in one sweep.
pub(super) fn ground(
    canvas: &mut Canvas,
    map: MapRect,
    terrain: &Terrain,
    tint: &TintField,
    grain: Noise,
    inks: &Inks,
) {
    let width = canvas.size() as usize;
    let sea = f64::from(terrain.sea);
    // Upper-left, which is where an engraved relief is always lit: a map lit
    // from the lower right reads as a hole rather than as a hill.
    let light = normalize3(-0.62, -0.68, 0.39);
    let pixmap = canvas.pixmap_mut();
    for (index, pixel) in pixmap.pixels_mut().iter_mut().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let x = (index % width) as f64 + 0.5;
        #[allow(clippy::cast_precision_loss)]
        let y = (index / width) as f64 + 0.5;
        let (u, v) = map.unit(x, y);
        if !(-0.02..1.02).contains(&u) || !(-0.02..1.02).contains(&v) {
            continue;
        }
        let u = u.clamp(0.0, 1.0);
        let v = v.clamp(0.0, 1.0);
        let relief = terrain.height(u, v) - sea;

        let ground = unpack(*pixel);
        let mut colour;

        if relief <= 0.0 {
            // Water: a pale slate wash deepening offshore, with the faintest
            // mottle so it is not a flat plate of colour.
            let depth = smoothstep(0.0, 0.22, -relief);
            let mottle = grain.fbm(u * 1.7 + 4.0, v * 1.7 - 2.0, 9.0, 3) * 0.008;
            let alpha = 0.78 + 0.10 * depth + mottle;
            let target = mix3(inks.sea, inks.sea_deep, depth);
            colour = mix3(ground, target, alpha.clamp(0.0, 0.85));
        } else {
            // Land: the three-stop hypsometric ramp, plus relief shading.
            let band = smoothstep(0.0, 0.62, relief);
            let target = if band < 0.5 {
                mix3(inks.hypso[0], inks.hypso[1], band * 2.0)
            } else {
                mix3(inks.hypso[1], inks.hypso[2], (band - 0.5) * 2.0)
            };
            let alpha = 0.62 - 0.14 * band;
            colour = mix3(ground, target, alpha);

            let (gx, gy) = terrain.gradient(u, v);
            let normal = normalize3(-gx * 0.10, -gy * 0.10, 1.0);
            let lambert = (normal[0] * light[0] + normal[1] * light[1] + normal[2] * light[2])
                .clamp(0.0, 1.0);
            let shade = 0.938 + 0.125 * lambert;
            colour = [colour[0] * shade, colour[1] * shade, colour[2] * shade];
        }

        // Province wash, on land only: on water it would compete with the sea.
        let (province, weight) = tint.sample(u, v);
        if weight > 0.001 && relief > 0.0 {
            let alpha = (weight * TINT_STRENGTH).clamp(0.0, 0.5);
            colour = mix3(colour, province, alpha);
        }

        *pixel = pack([
            colour[0].clamp(0.0, 1.0),
            colour[1].clamp(0.0, 1.0),
            colour[2].clamp(0.0, 1.0),
        ]);
    }
}

/// Wash the unsurveyed ground back towards blank paper (§7.10: "the wash fades
/// to bare paper and the contours are **cut** where they cross it").
pub(super) fn fade_unsurveyed(
    canvas: &mut Canvas,
    map: MapRect,
    unsurveyed: &super::field::ScalarField,
    terrain: &Terrain,
    inks: &Inks,
) {
    let width = canvas.size() as usize;
    let paper = inks.paper_rgb;
    let pixmap = canvas.pixmap_mut();
    for (index, pixel) in pixmap.pixels_mut().iter_mut().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let x = (index % width) as f64 + 0.5;
        #[allow(clippy::cast_precision_loss)]
        let y = (index / width) as f64 + 0.5;
        let (u, v) = map.unit(x, y);
        if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
            continue;
        }
        let blank = unsurveyed.sample(u, v);
        if blank < 0.02 || !terrain.is_land(u, v) {
            continue;
        }
        let alpha = (blank * 0.82).clamp(0.0, 0.9);
        let ground = unpack(*pixel);
        *pixel = pack([
            ground[0] * (1.0 - alpha) + paper[0] * alpha,
            ground[1] * (1.0 - alpha) + paper[1] * alpha,
            ground[2] * (1.0 - alpha) + paper[2] * alpha,
        ]);
    }
}

fn pack(colour: [f64; 3]) -> PremultipliedColorU8 {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let to_byte = |value: f64| (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    PremultipliedColorU8::from_rgba(
        to_byte(colour[0]),
        to_byte(colour[1]),
        to_byte(colour[2]),
        255,
    )
    .unwrap_or_else(|| PremultipliedColorU8::from_rgba(0, 0, 0, 255).expect("opaque black"))
}

fn unpack(pixel: PremultipliedColorU8) -> [f64; 3] {
    [
        f64::from(pixel.red()) / 255.0,
        f64::from(pixel.green()) / 255.0,
        f64::from(pixel.blue()) / 255.0,
    ]
}

fn mix3(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn normalize3(x: f64, y: f64, z: f64) -> [f64; 3] {
    let norm = (x * x + y * y + z * z).sqrt();
    if norm < 1e-12 {
        [0.0, 0.0, 1.0]
    } else {
        [x / norm, y / norm, z / norm]
    }
}
