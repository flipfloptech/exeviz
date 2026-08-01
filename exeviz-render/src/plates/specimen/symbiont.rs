//! Imported libraries as symbiotic colonies, seated on the organism's own
//! measured outline (§7.5).
//!
//! Every library owns one arc of the rim; every imported symbol in it is one
//! small body rooted where the organism's outline actually reaches, so the
//! colony follows the body's contour rather than a bare circle. A library's
//! *form* is a function of its name, so `libc.so.6` grows the same kind of
//! colony in every plate it appears in, and two binaries that link the same
//! libraries wear the same fringe.
//!
//! # The cap, and what it is for
//!
//! §12.3 caps the colony at **210 symbionts** by (`call_count` desc, `library`
//! asc). Uncapped, "kernel32's 932 symbols fuse into a continuous contour and
//! the specimen looks bagged": a colony has to be countable. The rest are not
//! lost — they are present in the body's own shape, which is where they do
//! their work.

use exeviz_core::features::Features;
use tiny_skia::Color;

use crate::canvas::{Canvas, Point};
use crate::palette::Oklch;
use crate::seed::LayerNoise;

use super::grow::{bin_of, hash2, norm, Skeleton};
use super::ink;

/// §12.3's cap: the largest colony the rim will carry.
pub(super) const MAX_SYMBIONTS: usize = 210;

/// §7.5, §12.3: the name this cap reports under in `exeviz:caps` (§7.4.4).
pub(super) const CAP_SYMBIONTS: &str = "specimen_symbionts";

/// How far past its own stalk a colony's form can reach, as a multiple of the
/// stalk's height.
///
/// The stalk ends at `height`; the *body* does not. A polyp's cilia run
/// `2.5 ×` its bulb radius past the tip (`0.65 × height`), a crozier's spiral
/// hub sits `0.30 × height` off the tip and the curl reaches as far again, and
/// a ray's spines leave the **root** at up to `1.1 × height`. Clamping the
/// stalk alone left 376 pixels of colony past the bound on the test subject —
/// re-measured by setting this constant to 1.0 and running
/// `a_colony_is_clipped_to_the_sheets_own_bound`, which prints
/// *"tight 22 seated / 23895 px inked / 376 beyond"* before it fails. (Review
/// F6: this line said 782, a figure from an earlier draft of that test.)
const FORM_OVERSHOOT: f64 = 1.7;

/// The shapes a colony can take (§7.5: plume, polyp, ray, crozier).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Form {
    /// A feather: a rachis with paired pinnae.
    Plume,
    /// A stalked bulb ringed with cilia.
    Polyp,
    /// A sheaf of straight spines.
    Ray,
    /// A crozier — a stalk curling into a tight spiral.
    Crook,
}

/// A library's form is a hash of its name, so the same library grows the same
/// colony wherever it appears (§7.5).
pub(super) fn form_of(name: &str) -> Form {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in name.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    match h % 4 {
        0 => Form::Plume,
        1 => Form::Polyp,
        2 => Form::Ray,
        _ => Form::Crook,
    }
}

/// One library's colony.
#[derive(Debug, Clone)]
pub(super) struct Colony {
    /// Library name, or `(unbound)` for an unresolvable import.
    pub(super) library: String,
    /// This colony's form.
    pub(super) form: Form,
    /// Indices into `features.container.imports`, in canonical order.
    pub(super) members: Vec<usize>,
}

/// What the fringe is made of, before anything is drawn.
#[derive(Debug, Clone)]
pub(super) struct Fringe {
    /// One entry per library, heaviest colony first.
    pub(super) colonies: Vec<Colony>,
    /// How many symbionts survived the cap.
    pub(super) selected: usize,
    /// Did §12.3's 210-symbiont cap bind?
    pub(super) capped: bool,
}

/// Select the colony (§12.3's order), without drawing anything.
pub(super) fn select(features: &Features) -> Fringe {
    let imports = &features.container.imports;
    if imports.is_empty() {
        return Fringe {
            colonies: Vec::new(),
            selected: 0,
            capped: false,
        };
    }
    // §12.3: (`call_count` desc, library asc). The symbol breaks the remaining
    // tie so the order is total on values — `Features::verify` makes
    // `(library, symbol)` unique, so nothing after it can decide.
    let mut ranked: Vec<usize> = (0..imports.len()).collect();
    ranked.sort_unstable_by(|&a, &b| {
        imports[b]
            .call_count
            .cmp(&imports[a].call_count)
            .then_with(|| imports[a].library.cmp(&imports[b].library))
            .then_with(|| imports[a].symbol.cmp(&imports[b].symbol))
    });
    let capped = ranked.len() > MAX_SYMBIONTS;
    ranked.truncate(MAX_SYMBIONTS);
    let selected = ranked.len();
    ranked.sort_unstable();

    let mut colonies: Vec<Colony> = Vec::new();
    for i in ranked {
        let imp = &imports[i];
        let key = if imp.library.is_empty() {
            "(unbound)"
        } else {
            imp.library.as_str()
        };
        match colonies.iter_mut().find(|colony| colony.library == key) {
            Some(colony) => colony.members.push(i),
            None => colonies.push(Colony {
                library: key.to_owned(),
                form: form_of(key),
                members: vec![i],
            }),
        }
    }
    colonies.sort_by(|a, b| {
        b.members
            .len()
            .cmp(&a.members.len())
            .then_with(|| a.library.cmp(&b.library))
    });

    Fringe {
        colonies,
        selected,
        capped,
    }
}

/// Draw the whole fringe on one half of the body; returns how many symbionts
/// found an outline to sit on.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    canvas: &mut Canvas,
    features: &Features,
    fringe: &Fringe,
    skel: &Skeleton,
    centre: Point,
    extent: f64,
    // `bound`: furthest from `centre` a colony may reach — the sheet's own
    // bound, so the fringe cannot walk off the plate the way §7.5's fit rule
    // stops the body from doing.
    bound: f64,
    px: f64,
    noise: LayerNoise,
    accent: Oklch,
    accent2: Oklch,
    tether: Color,
    flip: bool,
) -> usize {
    let imports = &features.container.imports;
    if fringe.colonies.is_empty() {
        return 0;
    }
    let total_members: f64 = fringe
        .colonies
        .iter()
        .map(|colony| colony.members.len() as f64)
        .sum::<f64>()
        .max(1.0);
    // Libraries share the half-circle by member count, with a gap between
    // colonies.
    let count = fringe.colonies.len() as f64;
    let gap = (core::f64::consts::PI * 0.014).min(core::f64::consts::PI / (4.0 * count));
    let usable = core::f64::consts::PI - gap * count;

    let mut a = -core::f64::consts::FRAC_PI_2 + gap * 0.5;
    let max_calls = imports
        .iter()
        .map(|i| i.call_count)
        .max()
        .unwrap_or(1)
        .max(1);
    let mut seated = 0_usize;

    for (li, colony) in fringe.colonies.iter().enumerate() {
        let share = usable * ((colony.members.len() as f64) / total_members);
        let tint = if li % 3 == 2 { accent2 } else { accent };
        let members = colony.members.len();
        for (k, &mi) in colony.members.iter().enumerate() {
            let imp = &imports[mi];
            let u = if members == 1 {
                0.5
            } else {
                (k as f64) / ((members - 1) as f64)
            };
            // Warp the parameter so members gather into tufts: even spacing
            // over a whole library's arc reads as a machined comb, and a colony
            // grows in patches.
            let tufts = 4.0 + (li % 3) as f64;
            let u = (u + 0.115 * libm::sin(crate::canvas::TAU * tufts * u + (li as f64)))
                .clamp(0.0, 1.0);
            let jitter = noise.signed(hash2(mi as u64, 0x77)) * (share / (members as f64)) * 0.55;
            let raw = a + share * (0.05 + 0.90 * u) + jitter;
            let theta = if flip {
                core::f64::consts::PI - raw
            } else {
                raw
            };

            let Some(rim) = rim_at(skel, theta, extent) else {
                // No body under this bearing — the open mouth of the bell. A
                // symbiont there would be a detached speck (§7.5: "suppressed
                // wherever the body has no outline, so nothing floats
                // detached").
                continue;
            };
            seated += 1;
            // Seated *on* the body, slightly inside its outline, so the colony
            // reads as living on the organism rather than as a border drawn
            // around it.
            let seat = rim - px * 6.0 + px * 20.0 * noise.unit(hash2(mi as u64, 0x88));
            let root = Point::new(
                centre.x + seat * libm::cos(theta),
                centre.y + seat * libm::sin(theta),
            );

            let vigour = norm(f64::from(imp.call_count), f64::from(max_calls));
            // Wide size variance: a comb of equal teeth reads as a decorative
            // border, a colony of unequal polyps reads as alive.
            let height = (px
                * (10.0 + 74.0 * vigour * vigour)
                * (0.55 + 0.90 * noise.unit(hash2(mi as u64, 0x99))))
            .min((bound - seat).max(0.0) / FORM_OVERSHOOT);
            if height < px * 4.0 {
                continue;
            }
            let stem = px * (0.60 + 1.35 * vigour);

            // A hair tethering the colony to the body.
            let hold = rim - px * 26.0;
            let anchor = Point::new(
                centre.x + hold * libm::cos(theta),
                centre.y + hold * libm::sin(theta),
            );
            ink::fill_taper(canvas, &[anchor, root], stem * 0.55, stem * 0.30, tether);

            body(
                canvas,
                colony.form,
                root,
                theta,
                height,
                stem,
                tint.to_color_alpha(0.92),
                mi as u64,
                noise,
                px,
            );
        }
        a += share + gap;
    }
    seated
}

/// The organism's outline radius at `theta`, or `None` where it has no body.
fn rim_at(skel: &Skeleton, theta: f64, extent: f64) -> Option<f64> {
    let r = skel.rim.get(bin_of(theta)).copied().unwrap_or(0.0);
    (r >= extent * 0.34).then(|| r.min(extent * 1.16))
}

#[allow(clippy::too_many_arguments)]
fn body(
    canvas: &mut Canvas,
    form: Form,
    root: Point,
    axis: f64,
    height: f64,
    stem: f64,
    colour: Color,
    id: u64,
    noise: LayerNoise,
    px: f64,
) {
    let lean = noise.signed(hash2(id, 0xaa)) * 0.30;
    let dir = axis + lean;
    let tip = Point::new(
        root.x + height * libm::cos(dir),
        root.y + height * libm::sin(dir),
    );
    let curve = noise.signed(hash2(id, 0xbb)) * 0.5;
    let c1 = Point::new(
        root.x + height * 0.45 * libm::cos(axis),
        root.y + height * 0.45 * libm::sin(axis),
    );
    let c2 = Point::new(
        tip.x - height * 0.35 * libm::cos(dir + curve),
        tip.y - height * 0.35 * libm::sin(dir + curve),
    );
    let spine = ink::sample_cubic(root, c1, c2, tip, 20);

    match form {
        Form::Plume => {
            ink::fill_taper(canvas, &spine, stem, stem * 0.15, colour);
            let pinnae = 7 + (noise.below(hash2(id, 0xcc), 6) as usize);
            for k in 0..pinnae {
                let u = 0.16 + 0.78 * ((k as f64) / (pinnae as f64));
                let idx = ((u * ((spine.len() - 1) as f64)) as usize).min(spine.len() - 2);
                let at = spine[idx];
                let a = libm::atan2(spine[idx + 1].y - at.y, spine[idx + 1].x - at.x);
                let len = height * 0.34 * (1.0 - u * 0.55);
                for side in [-1.0_f64, 1.0] {
                    let t2 = a + side * 1.12;
                    let mid = Point::new(
                        at.x + len * 0.5 * libm::cos(a + side * 0.6),
                        at.y + len * 0.5 * libm::sin(a + side * 0.6),
                    );
                    let end = Point::new(at.x + len * libm::cos(t2), at.y + len * libm::sin(t2));
                    let barb = ink::sample_cubic(at, mid, mid, end, 6);
                    ink::fill_taper(canvas, &barb, stem * 0.62, 0.0, colour);
                }
            }
        }
        Form::Polyp => {
            ink::fill_taper(canvas, &spine, stem * 1.2, stem * 0.8, colour);
            let r = height * 0.26 + px * 1.4;
            let bulb = ink::blob(tip, 28, |t| r * (0.88 + 0.16 * libm::cos(5.0 * (t - axis))));
            ink::fill_polygon(canvas, &bulb, colour);
            let cilia = 10 + (noise.below(hash2(id, 0xdd), 8) as usize);
            for k in 0..cilia {
                let t = axis - 1.5 + 3.0 * ((k as f64) / (cilia as f64));
                let l = r * (1.4 + 1.1 * noise.unit(hash2(id, 0x100 + k as u64)));
                let end = Point::new(tip.x + l * libm::cos(t), tip.y + l * libm::sin(t));
                let mid = Point::new(
                    tip.x + l * 0.55 * libm::cos(t + 0.35),
                    tip.y + l * 0.55 * libm::sin(t + 0.35),
                );
                let hair = ink::sample_cubic(tip, mid, mid, end, 6);
                ink::fill_taper(canvas, &hair, stem * 0.5, 0.0, colour);
            }
        }
        Form::Ray => {
            let rays = 3 + (noise.below(hash2(id, 0xee), 5) as usize);
            for k in 0..rays {
                let spread = 0.95;
                let t = axis - spread + 2.0 * spread * ((k as f64) / ((rays - 1).max(1) as f64));
                let l = height * (0.65 + 0.45 * noise.unit(hash2(id, 0x200 + k as u64)));
                let end = Point::new(root.x + l * libm::cos(t), root.y + l * libm::sin(t));
                let mid = Point::new(
                    root.x + l * 0.5 * libm::cos(t + 0.06),
                    root.y + l * 0.5 * libm::sin(t + 0.06),
                );
                let ray = ink::sample_cubic(root, mid, mid, end, 8);
                ink::fill_taper(canvas, &ray, stem * 0.95, 0.0, colour);
            }
        }
        Form::Crook => {
            ink::fill_taper(canvas, &spine, stem, stem * 0.55, colour);
            // The crozier: a logarithmic spiral off the tip.
            let turns = 1.6;
            let steps = 46;
            let r0 = height * 0.30;
            let mut curl: Vec<Point> = Vec::with_capacity(steps + 1);
            let start = dir + core::f64::consts::FRAC_PI_2;
            let hub = Point::new(tip.x + r0 * libm::cos(start), tip.y + r0 * libm::sin(start));
            for k in 0..=steps {
                let s = (k as f64) / (steps as f64);
                let ang = start + core::f64::consts::PI + crate::canvas::TAU * turns * s;
                let rr = r0 * libm::exp(-1.55 * s);
                curl.push(Point::new(
                    hub.x + rr * libm::cos(ang),
                    hub.y + rr * libm::sin(ang),
                ));
            }
            let n = curl.len();
            let half: Vec<f64> = (0..n)
                .map(|k| stem * 0.62 * (1.0 - (k as f64) / (n as f64)).max(0.06))
                .collect();
            ink::fill_ribbon(canvas, &curl, &half, colour);
        }
    }
}
