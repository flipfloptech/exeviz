//! Terminal heads: what a leaf function turns into, and where its filaments go
//! (§7.5).
//!
//! A leaf's form is read out of its `opclass_mix`. The sixteen class counts
//! fold into **eight harmonics of a polar radius profile**, so the outline of
//! the head *is* the instruction mixture: an arithmetic-heavy leaf grows a
//! different silhouette from a SIMD-heavy or a memory-heavy one, and two leaves
//! with the same mixture grow the same shape. The argmax picks a [`Form`] —
//! needle, droop, fork-of-forks, rosette, club — and the mixture entropy sets
//! how wide the head opens.
//!
//! # The collision constraint (§7.5), and why it is a distance
//!
//! Filaments are **placed**, not scattered:
//!
//! > a fixed-count dart-throwing sequence — 32 darts per tip, each rejected if
//! > it lands within 0.6 gauge units of an accepted dart …, accepted otherwise,
//! > with the sequence drawn from indexed noise so it cannot depend on
//! > iteration order.
//!
//! [`darts`] is that, and two properties of it are **not** negotiable: the
//! count is fixed and the rejection test is a distance. A convergence loop or
//! an adaptive count would break §10 mechanism 4, so there is neither — the
//! loop runs to [`Tuning::darts`](super::Tuning::darts), and dart `k`'s
//! position comes from `LayerNoise` indexed by `(tip id, k)` rather than from
//! a stream, so a re-ordering of the tips cannot move a filament.
//!
//! It has **one early exit, and it is not a convergence test**: the head's
//! share of §7.5's global ink budget. That is a count fixed before the first
//! dart is thrown, so the sequence is still a prefix of the same 32 draws and
//! nothing about it depends on what the darts did; but it does mean the loop
//! runs `min(darts, budget-limited)` times, so [`Placement::thrown`] reports
//! what was actually thrown rather than `flowering × darts`.
//!
//! **How far apart those two numbers actually are, measured** — because this
//! comment said 38% and that was not a measurement (review F5). On the tests'
//! 8,000-function subject the budget allots **21** filaments over 616
//! flowering tips, and the count is **19,635 thrown against a product of
//! 19,712: 0.4%**. On `ls` at shipped settings the difference is *nothing* —
//! 736 thrown against a product of 736. The 38% was `1 − 20/32`, the allotment
//! ratio on an allotment that measures 21, and it assumes every head fills its
//! allotment; at the shipped 0.60 gauges of separation almost no head does.
//! The gap opens where the rejection distance stops rejecting: the sweep's
//! `dart-64-sep-0.09` row on `ls` throws **1,059 against a product of 1,472**,
//! which is the honest example of this early exit doing anything at all.
//!
//! Without it, "hundreds of overlapping ivory filaments saturate into a
//! felt-like band and the plate reads soft where it should read engraved" —
//! the prototype's own verdict on its heads.

use exeviz_core::features::{Function, OpClass};
use tiny_skia::Color;

use crate::canvas::{Canvas, Point};
use crate::seed::LayerNoise;

use super::grow::hash2;
use super::ink;

/// A leaf's decoded terminal habit.
#[derive(Debug, Clone, Copy)]
pub(super) struct Bloom {
    /// Harmonic amplitudes for `k = 2..=9`, normalised to a peak of 1.
    pub(super) harm: [f64; 8],
    /// Phase of the profile.
    pub(super) phase: f64,
    /// Normalised mixture entropy: 0 = one class only, 1 = flat.
    pub(super) flatness: f64,
    /// The class that won the argmax.
    pub(super) dominant: OpClass,
    /// Share of the winning class.
    pub(super) purity: f64,
}

/// Read a leaf's habit out of its opcode mixture.
pub(super) fn decode(func: &Function) -> Bloom {
    let mix = func.opclass_mix().unwrap_or_default();
    let mut m = [0.0_f64; 16];
    let mut total = 0.0;
    for (i, slot) in m.iter_mut().enumerate() {
        let v = f64::from(mix.get(i).copied().unwrap_or(0));
        *slot = v;
        total += v;
    }
    if total <= 0.0 {
        return Bloom {
            harm: [0.0; 8],
            phase: 0.0,
            flatness: 0.5,
            dominant: OpClass::Other,
            purity: 1.0,
        };
    }
    for slot in &mut m {
        *slot /= total;
    }

    // Shannon entropy of the mixture, normalised by log(16).
    let mut h = 0.0;
    for &p in &m {
        if p > 0.0 {
            h -= p * libm::log(p);
        }
    }
    let flatness = (h / libm::log(16.0)).clamp(0.0, 1.0);

    // Eight harmonics: class k and class k+8 share a lobe count, which pairs
    // the integer classes with their SIMD/system counterparts.
    let mut harm = [0.0_f64; 8];
    let mut peak = 1e-9_f64;
    for (j, slot) in harm.iter_mut().enumerate() {
        *slot = m[j] + 0.75 * m[j + 8];
        if *slot > peak {
            peak = *slot;
        }
    }
    for slot in &mut harm {
        *slot /= peak;
    }

    let mut best = (0_usize, 0.0_f64);
    for (i, &p) in m.iter().enumerate() {
        if p > best.1 {
            best = (i, p);
        }
    }
    let dominant = OpClass::from_index(best.0).unwrap_or(OpClass::Other);
    let phase = crate::canvas::TAU * m[4].min(1.0);

    Bloom {
        harm,
        phase,
        flatness,
        dominant,
        purity: best.1,
    }
}

impl Bloom {
    /// Radius multiplier of the profile at `theta` (relative to the head axis),
    /// with the harmonic amplitude the plate is tuned to.
    ///
    /// §7.5's third head correction is **amplitude doubled**: the prototype's
    /// 0.44 made "an arithmetic-heavy leaf and a memory-heavy leaf … different
    /// shapes; you have to be at 200% zoom to see it".
    pub(super) fn profile(&self, theta: f64, amplitude: f64) -> f64 {
        let mut r = 1.0;
        for (j, &a) in self.harm.iter().enumerate() {
            let k = (j + 2) as f64;
            r += amplitude * a * libm::cos(k * (theta + self.phase));
        }
        r.clamp(0.12, 2.4)
    }
}

/// How the filaments of a head are arranged (§7.5's five habits).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Form {
    /// Straight radiating needles — arith, logic, shift, muldiv.
    Needle,
    /// Drooping hairs that curl back — mov, stack.
    Droop,
    /// Dichotomous forks — branch, jump, call.
    Fork,
    /// A rosette with spore tips — SIMD, crypto, system.
    Rosette,
    /// A short blunt club — ret, nop, other.
    Club,
}

/// Map a dominant class to a terminal habit (§7.5).
pub(super) fn form_of(class: OpClass) -> Form {
    match class {
        OpClass::Arith | OpClass::Logic | OpClass::Shift | OpClass::MulDiv => Form::Needle,
        OpClass::Mov | OpClass::Stack => Form::Droop,
        OpClass::CondBranch | OpClass::Jump | OpClass::Call => Form::Fork,
        OpClass::SimdInt | OpClass::SimdFp | OpClass::Crypto | OpClass::System => Form::Rosette,
        OpClass::Ret | OpClass::Nop | OpClass::Other => Form::Club,
    }
}

impl Form {
    /// How wide this habit opens, as a multiple of the mixture's own spread.
    fn spread(self) -> f64 {
        match self {
            Form::Needle => 0.85,
            Form::Droop => 1.15,
            Form::Fork => 0.70,
            Form::Rosette => 1.55,
            Form::Club => 0.55,
        }
    }

    /// How far a filament of this habit bends off its own bearing.
    fn bend(self) -> f64 {
        match self {
            Form::Needle => 0.03,
            Form::Droop => 0.55,
            Form::Fork => 0.14,
            Form::Rosette => 0.17,
            Form::Club => 0.30,
        }
    }

    /// Length variation `(floor, range)` — a real spore-head is ragged, and
    /// big variance in filament length is what stops a head reading as a fuzzy
    /// disc.
    fn vary(self) -> (f64, f64) {
        match self {
            Form::Needle => (0.30, 0.95),
            Form::Droop => (0.45, 0.80),
            Form::Fork => (0.55, 0.60),
            Form::Rosette => (0.62, 0.55),
            Form::Club => (0.35, 0.55),
        }
    }
}

/// One accepted filament.
#[derive(Debug, Clone, Copy)]
pub(super) struct Dart {
    /// Bearing in canvas space.
    pub(super) theta: f64,
    /// Length in canvas pixels.
    pub(super) len: f64,
    /// The `[0, 1)` draw that varies this filament's weight and hook.
    pub(super) wob: f64,
    /// Where the filament ends — the point the rejection test measures.
    pub(super) tip: Point,
}

/// What one head's filament placement was asked for.
#[derive(Debug, Clone, Copy)]
pub(super) struct Throw {
    /// Where the head is rooted.
    pub(super) at: Point,
    /// The branch's growth direction.
    pub(super) axis: f64,
    /// The head's radius.
    pub(super) reach: f64,
    /// §7.2.3's subject gauge: the unit the separation is quoted in.
    pub(super) gauge: f64,
    /// Darts thrown — fixed, never adaptive (§10 mechanism 4).
    pub(super) darts: usize,
    /// Rejection distance, in gauge units.
    pub(super) separation: f64,
    /// The head's share of the global ink budget: at most this many filaments
    /// are kept however many darts land clear.
    pub(super) budget: usize,
    /// Harmonic amplitude of the profile.
    pub(super) amplitude: f64,
}

/// One head's placed filaments, and what it cost to place them.
#[derive(Debug, Clone, Default)]
pub(super) struct Placement {
    /// The accepted darts, in throw order.
    pub(super) placed: Vec<Dart>,
    /// Darts actually thrown — [`Throw::darts`], unless the head's share of
    /// the global ink budget ran out first.
    pub(super) thrown: usize,
}

/// §7.5's dart-throwing sequence: a fixed count, a distance rejection, and an
/// order-independent draw.
///
/// Returns the accepted darts in throw order, and the number thrown. Pure —
/// no canvas, no state — so the constraint can be measured directly rather
/// than inferred from a picture (§11.8.1 rule 1).
pub(super) fn darts(
    bloom: &Bloom,
    form: Form,
    throw: Throw,
    id: u64,
    noise: LayerNoise,
) -> Placement {
    let spread = core::f64::consts::PI * (0.20 + 0.70 * bloom.flatness) * form.spread();
    let (floor, range) = form.vary();
    let reject = throw.separation * throw.gauge;
    let mut accepted: Vec<Dart> = Vec::with_capacity(throw.darts.min(throw.budget));
    let mut thrown = 0_usize;
    for k in 0..throw.darts {
        if accepted.len() >= throw.budget {
            break;
        }
        thrown += 1;
        // §6.3: indexed by the dart's identity, never by its position in an
        // iteration, so the sequence is the same however the tips are walked.
        let u = noise.unit(hash2(id, 0x1000 + k as u64));
        let wob = noise.unit(hash2(id, 0x2000 + k as u64));
        let theta = throw.axis + spread * (2.0 * u - 1.0);
        let len = throw.reach
            * bloom.profile(theta - throw.axis, throw.amplitude)
            * (floor + range * wob);
        let tip = Point::new(
            throw.at.x + len * libm::cos(theta),
            throw.at.y + len * libm::sin(theta),
        );
        if accepted.iter().any(|d| d.tip.distance(tip) < reject) {
            continue;
        }
        accepted.push(Dart {
            theta,
            len,
            wob,
            tip,
        });
    }
    Placement {
        placed: accepted,
        thrown,
    }
}

/// Draw one terminal head: the placed filaments plus whatever its habit hangs
/// on them.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    canvas: &mut Canvas,
    bloom: &Bloom,
    form: Form,
    throw: Throw,
    placed: &[Dart],
    weight: f64,
    ink_color: Color,
    veil: Color,
) {
    let at = throw.at;
    // The shell: a fine closed outline over the profile, the way a radiolarian
    // is drawn. Only on rosettes, and only when it is big enough to resolve —
    // a 3 px circle is a blot, not a shell. One contour through `ring_path`
    // (§11.3.1).
    if form == Form::Rosette && throw.reach > 6.0 {
        let profile = ink::blob(at, 96, |a| {
            throw.reach * 0.94 * bloom.profile(a - throw.axis, throw.amplitude)
        });
        ink::fill_polygon(canvas, &profile, veil);
        ink::stroke_ring(canvas, &profile, ink_color, weight * 0.55);
    }

    for (i, dart) in placed.iter().enumerate() {
        let bend = form.bend() * (if dart.wob > 0.5 { 1.0 } else { -1.0 });
        let c1 = Point::new(
            at.x + dart.len * 0.40 * libm::cos(dart.theta + bend * 0.6),
            at.y + dart.len * 0.40 * libm::sin(dart.theta + bend * 0.6),
        );
        let c2 = Point::new(
            at.x + dart.len * 0.75 * libm::cos(dart.theta + bend),
            at.y + dart.len * 0.75 * libm::sin(dart.theta + bend),
        );
        let pts = ink::sample_cubic(at, c1, c2, dart.tip, 14);
        // Filaments are hairs, not twigs.
        let base = weight * (0.62 + 0.55 * dart.wob);
        ink::fill_taper(canvas, &pts, base, base * 0.04, ink_color);

        match form {
            Form::Rosette => {
                let r = base * (2.2 + 1.8 * bloom.purity);
                let head = ink::blob(dart.tip, 14, |a| {
                    r * (0.82 + 0.34 * libm::cos(3.0 * a + (i as f64)))
                });
                ink::fill_polygon(canvas, &head, ink_color);
            }
            Form::Fork => {
                for side in [-1.0_f64, 1.0] {
                    let t2 = dart.theta + side * 0.40;
                    let l2 = dart.len * 0.46;
                    let tip = Point::new(
                        dart.tip.x + l2 * libm::cos(t2),
                        dart.tip.y + l2 * libm::sin(t2),
                    );
                    let cm = Point::new(
                        dart.tip.x + l2 * 0.5 * libm::cos(dart.theta + side * 0.14),
                        dart.tip.y + l2 * 0.5 * libm::sin(dart.theta + side * 0.14),
                    );
                    let sub = ink::sample_cubic(dart.tip, cm, cm, tip, 7);
                    ink::fill_taper(canvas, &sub, base * 0.6, 0.0, ink_color);
                    // …and once more, so a control-flow leaf is visibly a fork
                    // *of forks* rather than a Y.
                    for s2 in [-1.0_f64, 1.0] {
                        let t3 = t2 + s2 * 0.30;
                        let l3 = l2 * 0.44;
                        let end3 =
                            Point::new(tip.x + l3 * libm::cos(t3), tip.y + l3 * libm::sin(t3));
                        ink::fill_taper(canvas, &[tip, end3], base * 0.34, 0.0, ink_color);
                    }
                }
            }
            Form::Needle => {
                if i % 2 == 0 {
                    let m = ink::cubic(at, c1, c2, dart.tip, 0.58);
                    for side in [-1.0_f64, 1.0] {
                        let t2 = dart.theta + side * 1.05;
                        let l2 = dart.len * 0.17;
                        let tip = Point::new(m.x + l2 * libm::cos(t2), m.y + l2 * libm::sin(t2));
                        ink::fill_taper(canvas, &[m, tip], base * 0.45, 0.0, ink_color);
                    }
                }
            }
            Form::Droop => {
                // A hook at the end of each hanging hair.
                let t2 = dart.theta + bend * 2.4;
                let l2 = dart.len * 0.16;
                let hook = Point::new(
                    dart.tip.x + l2 * libm::cos(t2 + 1.1),
                    dart.tip.y + l2 * libm::sin(t2 + 1.1),
                );
                ink::fill_taper(canvas, &[dart.tip, hook], base * 0.4, 0.0, ink_color);
            }
            Form::Club => {
                let r = base * 1.7;
                let head = ink::blob(dart.tip, 10, |a| r * (0.9 + 0.2 * libm::cos(2.0 * a)));
                ink::fill_polygon(canvas, &head, ink_color);
            }
        }
    }
}
