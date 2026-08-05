//! The flow at a **time**, and the depth stack it carries the field through.
//!
//! # What this adds to `field::sky`, and why it is not a second projection
//!
//! §7.16.1's promotion put the axis, the Hilbert fold, the flow's construction
//! and the Shirley–Chiu disc in [`field::sky`](crate::field::sky), and this
//! plate calls all four. What it adds is the one thing the shared composer does
//! not have: a **flow time**. [`sky::Projection::warp_point`] runs the ladder
//! for one unit, which is §7.8's warp; the emission field here is carried much
//! further than the marks are — [`FRONT_DEPTH`] against [`MARK_ADVECTION`] —
//! and every layer of the stack is another [`LAYER_STEP`] behind the last.
//!
//! Running the ladder `n` times is `n` units of time **at the ladder's own step
//! size**, so the per-unit residual is the one §7.8 measured and it is not
//! being stretched by taking longer steps. That is the whole of the addition:
//! no stage is re-implemented, and [`Flow::place`] is `fold` → `advect × n` →
//! `to_disc` with the shared module owning the first and the last.
//!
//! # The inverse fold, and the constant that is deliberately absent
//!
//! [`Flow::axis_at`] inverts stages 2 and 4 — a pixel of the sheet asks which
//! file offset the medium under it came from — and `field::sky` is the forward
//! map only, so the inverse is this plate's. What it must not do is invent a
//! second answer to "how wide is the lattice": a `const FOLD_SIDE: u64 = 1 <<
//! FOLD_ORDER` beside the order is the pair §7.16.1's headline finding is
//! about, and the prototype re-created it in the very file the promotion
//! rewrote. [`sky::Projection::side`] and [`sky::Projection::order`] exist for
//! this caller, and this caller asks them.
//!
//! # The stack: one field at several depths, never two fields at one
//!
//! §7.16.3 cut extinction for want of a depth order and its round-3 amendment
//! restores both: the same measured field, carried by the same area-preserving
//! flow to eight stir times [`LAYER_STEP`] apart and integrated front to back,
//! is a depth order, and with it low-entropy material in a nearer slab
//! attenuates the light from the slabs behind it — a **product and not a sort**.
//! The rule that licences it is the limit as well: *one field at several depths,
//! never two fields at one*. Every layer is the same measurement, so a bright
//! filament is high-emission bytes at whatever depth it appears, and the one
//! ambiguity introduced is the ambiguity a telescope has.
//!
//! **The depth axis is stir time and is not a measurement.** A viewer may not
//! read "in front of" as any fact about the binary; the only depth on the sheet
//! that means anything is the marks', where a star's slab is its own axis
//! position and front-to-back among the stars is file order.
//!
//! # What the stack costs, and the one reduction that pays for it
//!
//! The transports are held at [`TRANSPORT_STEP`]-reduced resolution and
//! bilinearly interpolated. What is interpolated is the flow's **position** map,
//! which is a diffeomorphism and smooth at the pixel; interpolating the field it
//! carries would cost everything. Measured on the prototype: the same sheet at
//! full-resolution transports differs by a median of 0 sRGB codes and a p99 of 1.
//!
//! The march itself is why eight layers are affordable at all: the flow is
//! autonomous, so one reversed ladder applied repeatedly costs what the *depth*
//! costs rather than what the layer count costs.

use crate::field::noise::{Curl, Noise};
use crate::field::sky;

/// Layers in the depth stack.
///
/// Eight, chosen by measuring the consecutive-layer correlation rather than by
/// taste: at [`LAYER_STEP`] the layers are 0.983 correlated in brightness on
/// `kernel32` (0.955–0.983 over the four subjects), which is what makes eight
/// slabs read as one medium instead of as eight pictures averaged.
pub(super) const LAYERS: usize = 8;

/// Stir-time spacing between layers, in flow units.
///
/// **Small, and that is the measurement.** At 0.75 units consecutive layers are
/// 46.4 px apart at 2048² on `kernel32` — far wider than a filament, so eight of
/// them are eight independent pictures whose sum keeps the coarse structure,
/// loses the fine, and comes out pastel because the hue channel averages too. At
/// 0.10 they are 6.2 px apart and 0.983 correlated: neighbouring depths resemble
/// each other and distant ones less so, which is what a ray through a real
/// medium meets.
///
/// That correlation is also what makes a *converging* ray bundle useless to this
/// plate — summing eight near-identical layers at different magnifications is a
/// radial smear, and §7.16.3's round-6 amendment records the whole experiment
/// (§11.8.1 rule 1's row 23). The stack is parallel and there is no convergence
/// parameter here, because a rejected path kept as a parameter is a rejected
/// path that will drift.
pub(super) const LAYER_STEP: f64 = 0.10;

/// Stir time of the **front** layer, in flow units.
///
/// Reached in coarse hops before the fine layer steps begin, so the stack sits
/// in well-stirred material without paying for the whole depth at the layer
/// step. Every layer is filamentary; none of them is the Hilbert-blocked field
/// at zero.
pub(super) const FRONT_DEPTH: f64 = 4.5;

/// Coarse hop used to reach [`FRONT_DEPTH`], in flow units.
pub(super) const APPROACH_STEP: f64 = 0.75;

/// Resolution reduction for the transport maps (module docs).
pub(super) const TRANSPORT_STEP: u32 = 2;

/// Units of time the **marks** are advected: §7.8's warp, unchanged.
///
/// The stars are where the addresses are; the gas has moved. That is the one
/// place this plate departs from §7.8's "every mark passes through all four
/// stages" — the medium is at [`FRONT_DEPTH`] and the marks are at one unit —
/// and it is declared rather than hidden: a mark's position is the orrery's own
/// stage-3 output at this plate's own warp field, which is what makes
/// `the_marks_are_placed_at_the_warps_own_single_unit` checkable.
pub(super) const MARK_ADVECTION: u32 = 1;

/// **The frame → disc map: where a canvas pixel sits on the unit disc.**
///
/// One expression, called by [`Volume::build`] for every sample of its transport
/// grid and by `the_crop_keeps_the_boundary_fold_out_of_the_frame`, which is the
/// point of it being a function. §7.16.3 forbids drawing the boundary fold and
/// §7.16.7 chooses the crop so that the fold is off the frame; that claim is about
/// *this* arithmetic, and a test that recomputed it from the two constants would be
/// checking the constants against each other — which is what the first version of
/// that test did, and why the only mutation that could falsify it was one the
/// compile-time assertion beside [`super::DISC_RADIUS`] refuses (the review's
/// blocker 2).
///
/// The radius is normalised to the disc, so 1.0 is the rim and
/// [`super::FOLD_RIM`] is where the two-to-one boundary fold begins.
pub(super) fn disc_at(x: f64, y: f64, size: u32, disc: f64) -> (f64, f64) {
    let centre = 0.5 * f64::from(size);
    let radius_px = disc * f64::from(size);
    ((x - centre) / radius_px, (y - centre) / radius_px)
}

/// Stage 4 inverted: a point of the unit disc → its square coordinates.
///
/// Derived from [`sky::to_disc`]'s own four cases rather than lifted from a
/// paper: the published inverse assumes the opposite sign convention in the
/// third quadrant, which is the kind of detail that shows up as a reflected
/// quarter of the sky.
pub(super) fn from_disc(x: f64, y: f64) -> (f64, f64) {
    let radius = (x * x + y * y).sqrt();
    if radius <= 0.0 {
        return (0.5, 0.5);
    }
    let quarter = core::f64::consts::FRAC_PI_4;
    let theta = libm::atan2(y, x);
    let (a, b) = if theta.abs() <= quarter {
        (radius, radius * theta / quarter)
    } else if theta > quarter && theta <= 3.0 * quarter {
        (
            radius * (core::f64::consts::FRAC_PI_2 - theta) / quarter,
            radius,
        )
    } else if theta < -quarter && theta >= -3.0 * quarter {
        (
            radius * (theta + core::f64::consts::FRAC_PI_2) / quarter,
            -radius,
        )
    } else {
        let phi = if theta > 0.0 {
            theta - core::f64::consts::PI
        } else {
            theta + core::f64::consts::PI
        };
        (-radius, -radius * phi / quarter)
    };
    (0.5 * (a + 1.0), 0.5 * (b + 1.0))
}

/// Stages 2–4 at a declared number of flow units, forward and backward.
#[derive(Debug, Clone, Copy)]
pub(super) struct Flow {
    /// The shared composer at this plate's fold order (§7.16.1).
    sky: sky::Projection,
    noise: Noise,
    warp: Curl,
}

impl Flow {
    /// The flow for one render: the plate's fold order, and the `Noise` and
    /// `Curl` of its own `"warp"` layer (§6.1).
    pub(super) fn new(order: u32, noise: Noise, warp: Curl) -> Self {
        Flow {
            sky: sky::Projection::new(order, noise, warp),
            noise,
            warp,
        }
    }

    /// The shared composer, for the tests that compare it against the orrery's.
    pub(super) fn projection(&self) -> sky::Projection {
        self.sky
    }

    /// The `Curl` this flow integrates — the ladder §7.8 declares and this plate
    /// inherits.
    pub(super) fn curl(&self) -> Curl {
        self.warp
    }

    /// The `Noise` the flow is drawn from: this plate's `"warp"` layer, which is
    /// **not** the orrery's field (§6.1 keys a seed to `(plate, layer)`).
    pub(super) fn noise(&self) -> Noise {
        self.noise
    }

    /// Stage 2: axis position → unit square, before the flow.
    pub(super) fn fold(&self, t: f64, jitter: (f64, f64)) -> (f64, f64) {
        self.sky.fold(t, jitter)
    }

    /// Stages 2 and 4 **inverted**: the axis position under a point of the unit
    /// square (module docs).
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    pub(super) fn axis_at(&self, u: f64, v: f64) -> f64 {
        let side = self.sky.side();
        let cells = side * side;
        let edge = side as f64;
        let ix = ((crate::field::noise::fold_unit(u) * edge) as u64).min(side - 1) as u32;
        let iy = ((crate::field::noise::fold_unit(v) * edge) as u64).min(side - 1) as u32;
        let index = crate::field::hilbert::xy2d(self.sky.order(), ix, iy);
        (index as f64 + 0.5) / (cells as f64)
    }

    /// The flow, run forward for `units` units of time.
    pub(super) fn forward(&self, units: u32, x: f64, y: f64) -> (f64, f64) {
        let (mut px, mut py) = (x, y);
        for _ in 0..units {
            let (nx, ny) = self.warp.advect(self.noise, px, py);
            px = nx;
            py = ny;
        }
        (px, py)
    }

    /// All four stages at `units` units of flow: axis position → unit disc.
    pub(super) fn place(&self, units: u32, t: f64, jitter: (f64, f64)) -> (f64, f64) {
        let (u, v) = self.fold(t, jitter);
        let (wx, wy) = self.forward(units, u, v);
        sky::to_disc(
            crate::field::noise::fold_unit(wx),
            crate::field::noise::fold_unit(wy),
        )
    }
}

/// The depth stack: the measured emission field's **source coordinates** at
/// several stir times, front to back.
///
/// What is stored is not the field — it is where each pixel's material came
/// from, per layer, at reduced resolution. The field is read through it, so the
/// eight layers cost eight lookups and one march rather than eight fields.
#[derive(Debug)]
pub(super) struct Volume {
    /// The canvas this stack was built for.
    size: u32,
    /// Reduced-resolution edge.
    edge: usize,
    /// Per layer, the source `(u, v)` in the unit square, interleaved.
    layers: Vec<Vec<f32>>,
    /// The stir time of each layer, front to back — reported, never drawn.
    depths: Vec<f64>,
}

impl Volume {
    /// March the transport grid to every layer's stir time.
    ///
    /// Built once per subject and canvas, because it depends only on the
    /// fingerprint's `"warp"` field and the geometry — never on the entropy
    /// curve or the tone. That is what lets one stack serve a render and its
    /// controls.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    pub(super) fn build(flow: &Flow, size: u32, disc: f64) -> Self {
        let edge = ((f64::from(size) / f64::from(TRANSPORT_STEP)).ceil() as usize).max(2);
        let stride = f64::from(TRANSPORT_STEP);

        // Every sample of the reduced grid, including the ones outside the disc:
        // the interpolation at the rim needs its neighbours, so a point beyond
        // the limb is answered with the disc point it projects onto.
        let mut position: Vec<(f64, f64)> = Vec::with_capacity(edge * edge);
        for y in 0..edge {
            for x in 0..edge {
                // The frame → disc map, in the one place it is written
                // ([`disc_at`]): this grid's samples and the crop test measure the
                // same expression.
                let (px, py) = disc_at(
                    (x as f64 + 0.5) * stride,
                    (y as f64 + 0.5) * stride,
                    size,
                    disc,
                );
                let radius = (px * px + py * py).sqrt();
                let (px, py) = if radius > 1.0 {
                    (px / radius, py / radius)
                } else {
                    (px, py)
                };
                position.push(from_disc(px, py));
            }
        }

        // One reversed ladder, applied repeatedly: the flow is autonomous, so
        // marching the whole stack costs what the depth costs and not what the
        // layer count costs. Reversed because the question a pixel asks is
        // "where did the material *here* come from", which is the inverse map.
        let reversed = |units: f64| Curl {
            displacement: -flow.curl().displacement * units,
            ..flow.curl()
        };
        let approach = reversed(APPROACH_STEP);
        let back = reversed(LAYER_STEP);
        let mut layers = Vec::with_capacity(LAYERS);
        let mut depths = Vec::with_capacity(LAYERS);
        let mut travelled = 0.0_f64;
        let approach_hops = (FRONT_DEPTH / APPROACH_STEP).round().max(0.0) as usize;
        for layer in 0..LAYERS {
            let (hops, curl, units) = if layer == 0 {
                (approach_hops, approach, APPROACH_STEP)
            } else {
                (1, back, LAYER_STEP)
            };
            for _ in 0..hops {
                for slot in &mut position {
                    *slot = curl.advect(flow.noise(), slot.0, slot.1);
                }
                travelled += units;
            }
            let mut plane = Vec::with_capacity(edge * edge * 2);
            for (u, v) in &position {
                plane.push(*u as f32);
                plane.push(*v as f32);
            }
            layers.push(plane);
            depths.push(travelled);
        }
        let volume = Volume {
            size,
            edge,
            layers,
            depths,
        };
        // §9.6's internal invariant, checked where it is cheap and where a
        // reader meets the schedule: the stack marches **forward in stir time**,
        // front slab first, and every hop is a hop. Eight comparisons a render
        // against a defect — a reversed ladder, a zero hop count, an approach
        // that overshoots — that would otherwise arrive as a picture with eight
        // copies of one slab in it.
        assert!(
            volume
                .depths()
                .windows(2)
                .all(|pair| pair[1] > pair[0] && pair[1] - pair[0] < 1.0),
            "the depth stack does not march forward: {:?}",
            volume.depths()
        );
        volume
    }

    /// The canvas this stack was built for.
    pub(super) fn size(&self) -> u32 {
        self.size
    }

    /// How many layers the stack holds.
    pub(super) fn layers(&self) -> usize {
        self.layers.len()
    }

    /// The stir time of each layer, front to back.
    pub(super) fn depths(&self) -> &[f64] {
        &self.depths
    }

    /// The source point under a full-resolution pixel, bilinear in the reduced
    /// grid.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    pub(super) fn source(&self, layer: usize, x: f64, y: f64) -> (f64, f64) {
        let stride = f64::from(TRANSPORT_STEP);
        let gx = (x / stride - 0.5).clamp(0.0, self.edge as f64 - 1.0);
        let gy = (y / stride - 0.5).clamp(0.0, self.edge as f64 - 1.0);
        let (x0, y0) = (gx.floor() as usize, gy.floor() as usize);
        let (fx, fy) = (gx - x0 as f64, gy - y0 as f64);
        let x1 = (x0 + 1).min(self.edge - 1);
        let y1 = (y0 + 1).min(self.edge - 1);
        let plane = &self.layers[layer];
        let at = |x: usize, y: usize| -> (f64, f64) {
            let base = 2 * (y * self.edge + x);
            (f64::from(plane[base]), f64::from(plane[base + 1]))
        };
        let (a, b, c, d) = (at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1));
        let top = (a.0 + (b.0 - a.0) * fx, a.1 + (b.1 - a.1) * fx);
        let bottom = (c.0 + (d.0 - c.0) * fx, c.1 + (d.1 - c.1) * fx);
        (
            top.0 + (bottom.0 - top.0) * fy,
            top.1 + (bottom.1 - top.1) * fy,
        )
    }
}
