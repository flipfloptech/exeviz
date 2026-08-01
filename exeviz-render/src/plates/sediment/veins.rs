//! Post-crystallisation structure — design §7.7 stage 5: fractures and veins.
//!
//! > both post-dating crystallisation and so cutting straight across grains.
//!
//! That is the whole of why they are drawn *onto* the finished surface rather
//! than grown into it: a fracture that respected a grain boundary would read as
//! more banding. They are the only marks on this plate that are drawn at all —
//! everything else is a field evaluated at a pixel.
//!
//! * **Fractures** come from `RelocDensity`: count ≈ `1.7·√total`, start
//!   depths drawn from the bucket profile, propagating roughly along the
//!   growth direction, because shrinkage cracks in a radial crust open
//!   perpendicular to the bands.
//! * **Veins** come from `StringSample`: count ≈ `0.26·√total_count`,
//!   nucleating at the depths where sampled strings sit, crossing the bands,
//!   filled with pale cross-fibre chalcedony.

use crate::field::light::Rgb;
use crate::seed::LayerNoise;

/// A linear-light RGB accumulation surface at output resolution.
///
/// `f32` rather than `f64`: this is 3 planes of `size²`, which is 50 MB at
/// 2048², and the values it holds are already the average of `SSAA²`
/// supersamples. The narrowing conversion is correctly rounded by IEEE-754 and
/// so is exactly as reproducible as the rest (§10.11).
#[derive(Debug, Clone)]
pub struct Surface {
    size: usize,
    data: Vec<f32>,
}

impl Surface {
    /// A black surface of `size²` pixels.
    #[must_use]
    pub fn new(size: usize) -> Self {
        Surface {
            size,
            data: vec![0.0; size * size * 3],
        }
    }

    /// The canvas edge, in pixels.
    #[must_use]
    pub fn size(&self) -> usize {
        self.size
    }

    /// Write one pixel's linear-light colour.
    pub fn put(&mut self, x: usize, y: usize, colour: Rgb) {
        let base = (y * self.size + x) * 3;
        #[allow(clippy::cast_possible_truncation)]
        {
            self.data[base] = colour.r as f32;
            self.data[base + 1] = colour.g as f32;
            self.data[base + 2] = colour.b as f32;
        }
    }

    /// Read one pixel's linear-light colour.
    #[must_use]
    pub fn get(&self, x: usize, y: usize) -> Rgb {
        let base = (y * self.size + x) * 3;
        Rgb::new(
            f64::from(self.data[base]),
            f64::from(self.data[base + 1]),
            f64::from(self.data[base + 2]),
        )
    }

    /// `new = old·multiply + add`, mixed in at `coverage`.
    fn blend(&mut self, x: usize, y: usize, coverage: f64, multiply: Rgb, add: Rgb) {
        let old = self.get(x, y);
        let new = Rgb::new(
            old.r * multiply.r + add.r,
            old.g * multiply.g + add.g,
            old.b * multiply.b + add.b,
        );
        self.put(x, y, old.mix(new, coverage));
    }

    /// A round, anti-aliased dab.
    fn dab(&mut self, x: f64, y: f64, radius: f64, strength: f64, multiply: Rgb, add: Rgb) {
        let r = radius.max(0.35);
        #[allow(clippy::cast_precision_loss)]
        let edge = self.size as f64 - 1.0;
        let x0 = (x - r - 1.0).floor().max(0.0);
        let y0 = (y - r - 1.0).floor().max(0.0);
        let x1 = (x + r + 1.0).ceil().min(edge);
        let y1 = (y + r + 1.0).ceil().min(edge);
        if x1 < x0 || y1 < y0 {
            return;
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (x0, y0, x1, y1) = (x0 as usize, y0 as usize, x1 as usize, y1 as usize);
        for py in y0..=y1 {
            for px in x0..=x1 {
                #[allow(clippy::cast_precision_loss)]
                let dx = px as f64 + 0.5 - x;
                #[allow(clippy::cast_precision_loss)]
                let dy = py as f64 + 0.5 - y;
                let distance = (dx * dx + dy * dy).sqrt();
                let coverage = ((r + 0.5 - distance) / (r + 0.5)).clamp(0.0, 1.0);
                if coverage > 0.0 {
                    self.blend(px, py, coverage * strength, multiply, add);
                }
            }
        }
    }
}

/// One propagating crack or seam.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stroke {
    /// Where it starts, in output pixels.
    pub start: (f64, f64),
    /// Which way it opens, as a unit vector.
    pub direction: (f64, f64),
    /// How many steps it propagates for.
    pub steps: u32,
    /// How far one step travels, in output pixels.
    pub step_len: f64,
    /// Half-width at the head, in output pixels.
    pub width: f64,
    /// Radians of direction change per step.
    pub wander: f64,
    /// Coverage at the head.
    pub strength: f64,
    /// What the crack does to the rock it crosses.
    pub multiply: Rgb,
    /// What the infill adds to it.
    pub add: Rgb,
    /// The noise index the wander is drawn from.
    pub key: u64,
}

/// Propagate one stroke across the surface, stopping at the wall.
///
/// `inside` is the cavity test in **output** coordinates: a fracture is a
/// property of the crystallised deposit, so it stops where the deposit does
/// rather than running out over the country rock.
pub fn trace(
    surface: &mut Surface,
    stroke: &Stroke,
    draw: LayerNoise,
    inside: &dyn Fn(f64, f64) -> bool,
) {
    let (mut x, mut y) = stroke.start;
    let mut angle = libm::atan2(stroke.direction.1, stroke.direction.0);
    #[allow(clippy::cast_precision_loss)]
    let edge = surface.size as f64;
    for step in 0..stroke.steps {
        angle += stroke.wander * draw.signed(stroke.key ^ (u64::from(step) << 17));
        #[allow(clippy::cast_precision_loss)]
        let taper = 1.0 - f64::from(step) / f64::from(stroke.steps.max(1));
        let width = stroke.width * (0.35 + 0.65 * taper);
        surface.dab(
            x,
            y,
            width,
            stroke.strength * (0.45 + 0.55 * taper),
            stroke.multiply,
            stroke.add,
        );
        x += stroke.step_len * libm::cos(angle);
        y += stroke.step_len * libm::sin(angle);
        if x < -8.0 || y < -8.0 || x > edge + 8.0 || y > edge + 8.0 {
            return;
        }
        if !inside(x, y) {
            return;
        }
    }
}
