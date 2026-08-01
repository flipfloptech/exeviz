//! The photograph: motion-blurred streaks, three depth slabs, one additive
//! buffer per slab, Beer–Lambert (design §7.15).
//!
//! > Each bird's last 14 positions are projected, then walked back from the
//! > head by a **screen-space** length (`0.95 × on-screen mean spacing × speed
//! > ratio`) — quoting the streak against the flock's own spacing is what lets
//! > one rule photograph both flocks. The streak is rasterised as **one
//! > distance field over the whole polyline** with a compact quartic falloff,
//! > half-width tapering 0.30→1.0 head-ward and intensity as `f²`.
//!
//! # What the foundation now owns
//!
//! The prototype carried its own `ink.rs`: an additive f32 buffer, a
//! minimum-distance polyline rasteriser with a `(1 − u²)²` falloff, and a box
//! downsample. That is [`field::ink::Coverage`](crate::field::ink) verbatim —
//! §7.2.6 moved it into the foundation, naming this plate's own defect as the
//! reason ("drawing a motion-blur trail as a chain of overlapping capsules
//! *beads* it") — so the private copy is gone and this module calls the shared
//! one. The Beer–Lambert composite is likewise
//! [`tone::absorb::composite`](crate::tone::absorb), which is the same law in
//! `f64` where the prototype used `f32`.
//!
//! # Everything here is quoted against the flock's own spacing
//!
//! §7.2.3 tier 1: the streak, the stroke half-width and the minimum mark are
//! subject-gauged families, measured in **on-screen mean spacings**, so a
//! 327-bird flock is drawn with big calligraphic marks and a 4,265-bird flock
//! with small ones, and in both the streak is the same fraction of the gap to
//! the next bird. The only canvas-unit quantity is the half-pixel floor, which
//! is a fixed-population legibility bound and scales with the supersample.

use crate::field::ink::Coverage;
use crate::field::light::{linear_to_srgb, srgb_to_linear, Rgb};
use crate::palette::Oklch;
use crate::tone::absorb;

use super::flock::Flock;
use super::view::View;
use super::{Blend, Look};

/// Supersample factor of the ink buffer.
pub(super) const SS: usize = 2;

/// Depth slabs, far to near (§7.15).
pub(super) const SLABS: usize = 3;

/// Smallest half-width a stroke may have, in output pixels. A bird has to be
/// *a mark*; below half a pixel tiny-skia's own alpha coverage would be the
/// only thing drawing it.
const MIN_HALF_WIDTH: f64 = 0.30;

/// Speed ratio clamp, so one stationary or one bolting bird cannot draw a dot
/// or a rope.
const SPEED_RATIO: (f64, f64) = (0.35, 2.4);

/// Ink colour of one slab: `t` = 0 is the far slab, 1 the near one.
///
/// Far birds are pale and veiled by haze, near ones nearly black; the hue
/// walks 14° warmer and the chroma up with proximity, which is what
/// atmospheric depth does. Both endpoints are §7.15's ("L 0.66 for the far
/// slab, veiled by haze; L 0.13 for the near one").
pub(super) fn slab_ink(look: &Look, t: f64) -> Oklch {
    Oklch::new(
        look.ink_far_l + (look.ink_near_l - look.ink_far_l) * t,
        0.014 + 0.020 * t,
        252.0 + 14.0 * t,
    )
}

/// Slab index per bird, far (0) to near (`SLABS - 1`), by **rank** so the
/// slabs hold equal counts however the flock is distributed.
///
/// The sort key is `(depth bits, bird index)`: `to_bits` is monotone over the
/// non-negative depth fraction, so this is an exact total order on the value
/// rather than the prototype's `(t × 10⁹) as u32` quantisation, and the
/// tie-break by index makes it total even for two birds at one depth.
pub(super) fn depth_slabs(flock: &Flock, view: &View) -> Vec<usize> {
    let mut ranked: Vec<(u64, u32)> = Vec::with_capacity(flock.n);
    for (index, p) in flock.pos.iter().enumerate() {
        let (_, _, depth, _) = view.project(*p);
        #[allow(clippy::cast_possible_truncation)]
        ranked.push((depth.to_bits(), index as u32));
    }
    ranked.sort_unstable();
    let mut slab_of = vec![0usize; flock.n];
    for (rank, (_, index)) in ranked.iter().enumerate() {
        // Rank 0 is nearest (depth 0 is the near plane), so the painting order
        // below runs from the back.
        let slab = rank * SLABS / flock.n.max(1);
        slab_of[*index as usize] = SLABS - 1 - slab.min(SLABS - 1);
    }
    slab_of
}

/// One bird's streak, in supersampled pixels: `(points, radii, intensities)`
/// from tail to head.
///
/// The walk back from the head is by **screen-space length**, not by trail
/// samples: motion blur is a shutter, so the streak is as long as the bird is
/// fast. The prototype's fourth failure is the other reading — with the trail
/// length quoted in samples, strokes ran four spacings long and overlapped a
/// dozen neighbours each.
#[allow(clippy::type_complexity)]
pub(super) fn streak_of(
    flock: &Flock,
    view: &View,
    look: &Look,
    bird: usize,
    spacing_px: f64,
    mean_speed: f64,
) -> Option<(Vec<(f64, f64)>, Vec<f64>, Vec<f32>)> {
    let trail = flock.trail;
    #[allow(clippy::cast_precision_loss)]
    let ss = SS as f64;

    let mut polyline: Vec<(f64, f64)> = Vec::with_capacity(trail);
    let mut head_depth = 0.0;
    let mut head_scale = 1.0;
    for k in 0..trail {
        let (x, y, depth, perspective) = view.project(flock.trail_pos[bird * trail + k]);
        polyline.push((x * ss, y * ss));
        if k + 1 == trail {
            head_depth = depth;
            head_scale = perspective;
        }
    }

    let speed = super::vec3::len(flock.vel[bird]);
    let speed_ratio = (speed / mean_speed).clamp(SPEED_RATIO.0, SPEED_RATIO.1);
    let want = look.streak_frac * spacing_px * speed_ratio * head_scale;
    let half_width = (look.width_frac * spacing_px * flock.character[bird].heft * head_scale)
        .max(MIN_HALF_WIDTH * ss);
    // Near birds are sharp and dark; far ones are veiled.
    #[allow(clippy::cast_possible_truncation)]
    let intensity = (0.55 + 0.45 * (1.0 - head_depth)) as f32;

    // Walk back from the head, collecting head-first.
    let mut back: Vec<(f64, f64)> = vec![polyline[trail - 1]];
    let mut walked_at: Vec<f64> = vec![0.0];
    let mut budget = want;
    let mut cursor = polyline[trail - 1];
    let mut walked = 0.0;
    for k in (1..trail).rev() {
        if budget <= 1e-6 {
            break;
        }
        let a = polyline[k - 1];
        let b = cursor;
        let segment = ((b.0 - a.0) * (b.0 - a.0) + (b.1 - a.1) * (b.1 - a.1)).sqrt();
        if segment < 1e-9 {
            cursor = a;
            continue;
        }
        if segment <= budget {
            walked += segment;
            back.push(a);
            walked_at.push(walked);
            budget -= segment;
            cursor = a;
        } else {
            let f = budget / segment;
            back.push((b.0 + (a.0 - b.0) * f, b.1 + (a.1 - b.1) * f));
            walked += budget;
            walked_at.push(walked);
            break;
        }
    }
    if back.len() < 2 {
        // A bird that has barely moved still gets a mark.
        let head = polyline[trail - 1];
        back.push((head.0 - want.max(0.6), head.1));
        walked_at.push(want.max(0.6));
    }

    // Reverse into tail → head order and build the taper.
    let total = walked_at[walked_at.len() - 1].max(1e-6);
    let count = back.len();
    let mut points = Vec::with_capacity(count);
    let mut radii = Vec::with_capacity(count);
    let mut intensities = Vec::with_capacity(count);
    for q in (0..count).rev() {
        // `f` is 1 at the head, 0 at the tail.
        let f = 1.0 - (walked_at[q] / total).min(1.0);
        points.push(back[q]);
        radii.push(half_width * (0.30 + 0.70 * f));
        #[allow(clippy::cast_possible_truncation)]
        intensities.push((f64::from(intensity) * (0.05 + 0.95 * f * f)) as f32);
    }
    Some((points, radii, intensities))
}

/// Paint the flock over a linear-light image.
///
/// Three equal-count depth slabs, painted **back to front**, each accumulated
/// into its own additive buffer, tone-mapped `α = 1 − exp(−absorb·density)` and
/// composited with its own ink. Beer–Lambert is what gives the hard core and
/// the wispy edge from one buffer: the core saturates, so doubling the ink in
/// an already-black region changes nothing, while the fringe stays linear and
/// individual birds remain resolvable.
pub(super) fn paint(
    image: &mut [[f32; 3]],
    width: usize,
    height: usize,
    flock: &Flock,
    view: &View,
    look: &Look,
) {
    if flock.n == 0 {
        return;
    }
    #[allow(clippy::cast_precision_loss)]
    let ss = SS as f64;
    // The flock's mean spacing, measured **on the page**. Everything about the
    // stroke is quoted against it (§7.2.3 tier 1).
    let spacing_px = flock.spacing * view.scale() * ss;
    let mean_speed = flock.mean_speed();
    let slab_of = depth_slabs(flock, view);

    let mut buffer = Coverage::new(width * SS, height * SS);
    for slab in 0..SLABS {
        buffer.clear();
        for (bird, &of) in slab_of.iter().enumerate() {
            if of != slab {
                continue;
            }
            if let Some((points, radii, intensities)) =
                streak_of(flock, view, look, bird, spacing_px, mean_speed)
            {
                buffer.streak(&points, &radii, &intensities);
            }
        }
        let density = buffer.downsample(SS);
        #[allow(clippy::cast_precision_loss)]
        let t = slab as f64 / (SLABS - 1) as f64;
        let [r, g, b] = slab_ink(look, t).to_srgb8();
        match look.blend {
            Blend::LinearLight => {
                let linear = Rgb::new(
                    f64::from(r) / 255.0,
                    f64::from(g) / 255.0,
                    f64::from(b) / 255.0,
                )
                .to_linear();
                #[allow(clippy::cast_possible_truncation)]
                let ink = [linear.r as f32, linear.g as f32, linear.b as f32];
                absorb::composite(image, density.values(), ink, look.absorb);
            }
            Blend::SrgbCode => composite_in_code_space(
                image,
                density.values(),
                [f64::from(r), f64::from(g), f64::from(b)],
                look.absorb,
            ),
        }
    }
}

/// **The prototype's blend, kept as a live control** (§11.8.1 rule 1).
///
/// The same Beer–Lambert α over the same density, mixed in **sRGB code space**
/// instead of in linear light — which is what the prototype did and what
/// §7.4.4 does not permit this plate. The image stays in linear light on either
/// side of the call, so the only difference measured between the two is the
/// space the mix happens in.
fn composite_in_code_space(image: &mut [[f32; 3]], density: &[f32], ink: [f64; 3], absorb: f64) {
    for (pixel, sample) in image.iter_mut().zip(density.iter()) {
        if *sample <= 0.0 || !sample.is_finite() {
            continue;
        }
        let alpha = absorb::opacity(f64::from(*sample), absorb);
        for channel in 0..3 {
            let code = linear_to_srgb(f64::from(pixel[channel])) * 255.0;
            let mixed = code * (1.0 - alpha) + ink[channel] * alpha;
            #[allow(clippy::cast_possible_truncation)]
            {
                pixel[channel] = srgb_to_linear(mixed / 255.0) as f32;
            }
        }
    }
}
