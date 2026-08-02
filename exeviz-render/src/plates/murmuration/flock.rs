//! The swarm: one bird per function, flocked by rules the call graph
//! parameterises (design §7.15).
//!
//! # Determinism, which is harder here than on any other plate
//!
//! This is a 3-D physics simulation — thousands of birds, tens of thousands of
//! springs, hundreds of steps, all in floating point — and **summation order
//! is the result**. Two flocks that add the same forces in a different order
//! are two different pictures, not two roundings of one. So every accumulation
//! in this file has a fixed, stated order:
//!
//! * **Birds** are a `Vec` in address order (`entry_va` ascending, which §3.9
//!   makes the sidecar's own function order) and every per-bird loop walks it
//!   by index.
//! * **Springs** are a `Vec` in the sidecar's canonical `(from, to)` order,
//!   accumulated one after another into a per-bird array. When the §12.3 cap
//!   binds, the kept subset is re-sorted back into that same order, so capping
//!   changes *which* springs are summed and never the order of the rest.
//! * **Neighbours** come from a uniform grid built by **counting sort**
//!   ([`Grid`]), so each bucket holds ascending bird indices and the 27-cell
//!   walk is a fixed sequence. No hash container is on any path here — the
//!   lint wall bans them tree-wide (§10 mechanism 3) — and there is no
//!   parallel reduction anywhere in the crate to reorder anything.
//! * **Randomness** is [`LayerNoise`] indexed by *bird index* and never by
//!   iteration position (§6.3), from disjoint index ranges so that two
//!   quantities cannot collide on one draw ([`draw`]).
//! * **Transcendentals** go through `libm` (§10.11): `cbrt`, `log`, `sin`,
//!   `cos`, `acos`. `sqrt` stays on hardware, being IEEE-exact.
//!
//! # The three §12.3 caps live here
//!
//! Birds ≤ 20,000 by (`instr_count` desc, `entry_va` asc), springs ≤ 65,536 by
//! (`count` desc, `from` asc, `to` asc), and the trail's 14 retained
//! positions. [`Plan`] is where all three are decided, and it is decided
//! **without simulating**, so the cap report costs a sort rather than a
//! render.

use exeviz_core::features::{CallTarget, Features, Function};

use crate::seed::LayerNoise;

use super::seeding::{signed, unit, Draw};
use super::vec3::{add, cross, dot, len, norm, scale, sub, turn_toward, V3};

// ---------------------------------------------------------------------------
// §12.3's caps
// ---------------------------------------------------------------------------

/// §12.3: **birds ≤ 20,000**, selected by (`instr_count` desc, `entry_va` asc).
pub const MAX_BIRDS: usize = 20_000;

/// §12.3: **springs ≤ 65,536**, selected by (`count` desc, `from` asc, `to`
/// asc).
pub const MAX_SPRINGS: usize = 65_536;

/// §12.3: **14 trail positions** retained per bird — the motion blur's whole
/// memory (§7.15's "each bird's last 14 positions are projected").
///
/// **A fixed count, and therefore not a reported cap.** §12.3's row is
/// annotated for it by this PR, the way interference's 3,000 emitters and
/// marbling's 2,000 drops already are, and §7.15's Caps line — which names
/// exactly two report strings — is right. The trail is 14 positions on every
/// render of every input: the freeze clock's floor is `MIN_STEPS` = 24, so a
/// flight always discards earlier positions, an empty code tier exits 3 before
/// a render happens, and a channel that fires on every PNG a user can produce
/// reports nothing. The *fact* is still measured — `Plan::trail_truncated` —
/// and asserted, because "the picture always shows a truncated trail" is a
/// property of the plate rather than of the subject.
pub const TRAIL: usize = 14;

/// `exeviz:caps` name for the bird cap (§7.4.4, §7.15).
pub const CAP_BIRDS: &str = "murmuration_birds";

/// `exeviz:caps` name for the spring cap (§7.4.4, §7.15).
pub const CAP_SPRINGS: &str = "murmuration_springs";

// ---------------------------------------------------------------------------
// Parameters
// ---------------------------------------------------------------------------

/// Fewest steps the freeze clock will fly, whatever the arithmetic says.
///
/// The prototype's floor, kept: a one-function sidecar has a mean spacing the
/// size of the whole cloud, and [`Params::steps_for`] resolves to 14 steps —
/// exactly the trail depth, so the picture would be the initial condition with
/// a streak drawn through it. 24 steps is the smallest flight in which the
/// rules have visibly acted.
pub(super) const MIN_STEPS: u32 = 24;

/// Most steps the freeze clock will fly. A bound rather than a tolerance
/// (§10 mechanism 4); no reachable subject comes near it — 20,000 birds fly
/// 390.
pub(super) const MAX_STEPS: u32 = 4_000;

/// The radius of the initial cloud, in world units. Everything else is quoted
/// against it or against the mean spacing derived from it, so its value is a
/// unit choice and not a parameter.
pub(super) const R0: f64 = 100.0;

/// **§7.15's separation law**, as a switch, so that the rejected form can be
/// *flown* rather than described (§11.8.1 rule 1: the control is in the suite).
///
/// > `w_sep · unit(sep)` has the same magnitude at every gap, so it holds no
/// > reserve: the equilibrium spacing is set by whatever compression happens to
/// > be applied rather than by the law, and in any regime where the compressive
/// > forces exceed `w_sep · max_acc` the gaps close with nothing to stop them.
///
/// That paragraph used to end "cohesion always wins **eventually** and the
/// flock collapses to a point", and PR 18's review round measured it false at
/// v1's constants. Flown to 18× the freeze (40 flock radii), the two laws'
/// median nearest-neighbour spacing differs by **1.2%** on this file's
/// 900-bird synthetic subject, with the *rejected* law looser (1.1348 against
/// 1.1212), and by **6.4%** on `/usr/bin/ls`, with the rejected law *tighter*
/// (1.089 against 1.163) — no trend in either, and the sign is not even stable
/// between two subjects, which is what "no runaway" looks like when it is
/// measured instead of asserted. The claim came from `PROTO-11`'s failure list,
/// whose neighbouring entries have the springs uncapped at 10× `max_acc` and
/// the agility at 5.5× what shipped
/// (`a_separation_that_is_a_direction_closes_the_gaps_cohesion_opens` carries
/// the synthetic measurement, §7.15 the `ls` one, and §11.8.1 rule 4 the
/// general hazard).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Separation {
    /// What ships: a **pressure**, `Σ −d̂/‖d‖²` scaled by the mean spacing into
    /// a dimensionless crowding number and capped at 6× `max_acc`.
    Pressure,
    /// The named failure: a **direction**, `w_sep · unit(sep)`, whose
    /// magnitude does not grow as the gap closes. Flown only by the tests.
    Direction,
}

/// **§7.2.3 tier 1's gauge**, as a switch, for the same reason.
///
/// > A mark family whose population scales with a `Features` count may not
/// > have its size quoted in canvas units. It is quoted against a gauge in
/// > that count — `N^(−1/2)` in the plane, `N^(−1/3)` in a volume.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Gauge {
    /// What ships: every radius in units of the flock's own mean spacing
    /// `(4/3·π·r₀³/n)^(1/3)`.
    Spacing,
    /// The ungauged control: the same rules with every radius quoted in
    /// absolute world units, fixed at this length. A flock of a different size
    /// then obeys *different* rules, which is what the gauge exists to stop.
    Absolute(f64),
}

/// Everything the simulation can be told (§7.15's force table).
///
/// Every weight is a multiple of one acceleration ceiling `max_acc`, so the
/// nine forces are directly comparable — which is the whole reason §7.15
/// tabulates them that way. [`Params::SHIPPED`] is what `Plate::render` flies;
/// the two switches above exist so the suite can fly the two named failures.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Params {
    /// The freeze moment, in **flock radii flown** rather than in ticks
    /// (§7.15's "the freeze moment").
    pub travel_radii: f64,
    /// Override the derived step count; `0` derives it from `travel_radii`.
    /// Only the tests set it.
    pub steps: u32,
    /// Positions retained per bird for the motion blur — §12.3's third cap.
    pub trail: usize,

    /// Separation radius, in mean-spacing units.
    pub r_sep: f64,
    /// Alignment radius, in mean-spacing units.
    pub r_ali: f64,
    /// Cohesion radius, in mean-spacing units.
    pub r_coh: f64,

    /// Separation weight.
    pub w_sep: f64,
    /// Alignment weight.
    pub w_ali: f64,
    /// Cohesion weight.
    pub w_coh: f64,

    /// Call-graph spring stiffness.
    pub w_edge: f64,
    /// Call-graph spring rest length, in mean-spacing units.
    pub edge_rest: f64,

    /// Wind amplitude.
    pub w_wind: f64,
    /// Wind wavelength as a fraction of the initial cloud radius.
    pub wind_scale: f64,
    /// Traceless linear shear rate.
    pub w_shear: f64,
    /// Global swirl rate.
    pub w_swirl: f64,

    /// Soft containment radius, in initial-cloud radii.
    pub bound_r: f64,
    /// Containment weight (reached 15.8% past `bound_r`; see `CONTAIN_RISE`).
    pub w_bound: f64,
    /// The roost: a weak quadratic pull toward the flock's own origin.
    pub w_home: f64,

    /// Cruise speed, in mean-spacing units per step.
    pub speed: f64,
    /// Spread of cruise speed across the `instr_count` rank.
    pub speed_spread: f64,
    /// Turn ceiling in radians per step at the agile end.
    pub agility: f64,
    /// Acceleration ceiling, in mean-spacing units per step².
    pub max_acc: f64,

    /// Which separation law (§7.15's "separation must be a pressure").
    pub separation: Separation,
    /// Which gauge (§7.2.3 tier 1).
    pub gauge: Gauge,
}

/// How steeply containment rises past `bound_r`.
///
/// The prototype's constant, carried and named. §7.15 quotes containment at
/// 0.50 `max_acc`, and with this factor the quadratic `w_bound · over² · 40`
/// reaches exactly that weight at `over` = 1/√40 = **15.8% past the bound**,
/// rising past it until the total-acceleration ceiling takes over. Without it
/// the "soft wall" is soft enough that a shear-stretched flock walks through
/// it, and the containment force is then a decoration.
pub(super) const CONTAIN_RISE: f64 = 40.0;

impl Params {
    /// §7.15's nine forces at their published weights — what ships.
    pub const SHIPPED: Params = Params {
        travel_radii: 2.20,
        steps: 0,
        trail: TRAIL,
        r_sep: 1.25,
        r_ali: 2.6,
        r_coh: 3.4,
        w_sep: 1.10,
        w_ali: 1.30,
        w_coh: 0.35,
        w_edge: 0.55,
        edge_rest: 1.2,
        w_wind: 0.25,
        wind_scale: 0.95,
        w_shear: 0.55,
        w_swirl: 0.55,
        bound_r: 1.6,
        w_bound: 0.50,
        w_home: 0.22,
        speed: 0.095,
        speed_spread: 0.85,
        agility: 0.055,
        max_acc: 0.030,
        separation: Separation::Pressure,
        gauge: Gauge::Spacing,
    };

    /// The mean spacing of an `n`-bird flock: `(4/3·π·r₀³/n)^(1/3)` — §7.2.3
    /// tier 1's gauge in a volume, and the unit every radius in this file is
    /// quoted in.
    #[must_use]
    pub fn spacing_for(n: usize) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let count = n.max(1) as f64;
        libm::cbrt(4.0 / 3.0 * core::f64::consts::PI * R0 * R0 * R0 / count)
    }

    /// The length one "spacing" means under this gauge.
    fn unit_length(self, spacing: f64) -> f64 {
        match self.gauge {
            Gauge::Spacing => spacing,
            Gauge::Absolute(length) => length,
        }
    }

    /// **The freeze moment** (§7.15): `steps = round(travel_radii · r₀ /
    /// (speed · spacing))`, bounded by `MIN_STEPS` and `MAX_STEPS`.
    ///
    /// A fixed tick count is the wrong clock. Boids are only stable if a bird
    /// moves a small fraction of its own spacing per step, and spacing shrinks
    /// as `n^(−1/3)`, so 350 ticks flies a 327-bird flock two and a half times
    /// further, in flock-diameter terms, than a 4,265-bird one — measured, `ls`
    /// at 350 was an over-condensed knot while `bat` at 350 was still opening.
    ///
    /// Resolves to **99 / 202 / 233** steps at 327 / 2,796 / 4,265 birds, which
    /// are §7.15's published figures and what
    /// `the_freeze_is_quoted_in_flock_radii_and_not_in_ticks` re-measures.
    #[must_use]
    pub fn steps_for(self, n: usize) -> u32 {
        if self.steps > 0 {
            return self.steps;
        }
        let spacing = self.unit_length(Params::spacing_for(n));
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let derived = (self.travel_radii * R0 / (self.speed * spacing)).round() as u32;
        derived.clamp(MIN_STEPS, MAX_STEPS)
    }
}

impl Default for Params {
    fn default() -> Self {
        Params::SHIPPED
    }
}

// ---------------------------------------------------------------------------
// Per-bird character (§7.15's trait table)
// ---------------------------------------------------------------------------

/// One bird's fixed character, all seven of it read off `Features`.
///
/// Every trait is a **rank** in `[0, 1]` over the drawn population, so the
/// mapping is scale-free: the fastest bird of a 327-function utility and the
/// fastest of a 20,000-function library both cruise at 1.43× base (§7.15).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Character {
    /// Preferred speed, world units per step, from the `instr_count` rank.
    /// Also sets the streak length — motion blur is a shutter.
    pub cruise: f64,
    /// Maximum heading change per step, radians: the `cyclomatic` rank over
    /// the `claimed_len` rank, so low-complexity heavies fly straight and
    /// twitchy small functions curl.
    pub agility: f64,
    /// 1/mass, from the `claimed_len` rank: big functions respond slowly.
    pub inv_mass: f64,
    /// How hard this bird weights alignment and cohesion — a much-called hub
    /// sits in the core.
    pub follow: f64,
    /// How hard it feels the wind — a dispatcher is out on the leading edge.
    pub lead: f64,
    /// Orbital bias about the swirl axis, from `loop_depth_max`.
    pub curl: f64,
    /// Stroke width, from the `claimed_len` rank: 0.45–1.60 × base.
    pub heft: f64,
}

/// Rank `values` into `[0, 1]` by position in ascending order, ties broken by
/// index so the result is a deterministic total order.
fn rank01(values: &[u64]) -> Vec<f64> {
    let n = values.len();
    let mut indexed: Vec<(u64, usize)> = values.iter().copied().zip(0..n).collect();
    indexed.sort_unstable();
    let mut out = vec![0.0; n];
    if n <= 1 {
        return out;
    }
    #[allow(clippy::cast_precision_loss)]
    let denominator = (n - 1) as f64;
    for (rank, (_, index)) in indexed.into_iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let position = rank as f64;
        out[index] = position / denominator;
    }
    out
}

// ---------------------------------------------------------------------------
// The plan: who flies, what pulls on them, and for how long
// ---------------------------------------------------------------------------

/// One call-graph spring: two birds and the edge weight `1 + ln(count)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Spring {
    /// Bird index of the caller.
    pub from: u32,
    /// Bird index of the callee.
    pub to: u32,
    /// `1 + ln(count)`.
    pub weight: f64,
}

/// Which §12.3 caps bound (§7.4.4's `exeviz:caps`, in that table's row order).
///
/// Two members and not three: the trail is a fixed count and reports nothing
/// ([`TRAIL`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Bound {
    /// More functions than [`MAX_BIRDS`].
    pub birds: bool,
    /// More eligible call edges than [`MAX_SPRINGS`].
    pub springs: bool,
}

/// Everything decided before a single step is flown — **and therefore
/// everything the cap report depends on**.
///
/// Separating this from [`simulate`] is what lets `describe` answer §12.3's
/// question at the cost of two sorts instead of a render, which is what makes
/// the size-independence and corpus cap tests affordable.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Plan {
    /// Function index per bird, in **address order** — the initial condition's
    /// own ordering (§7.15: "position proportional to their rank in address
    /// order").
    pub birds: Vec<u32>,
    /// The springs, in the sidecar's canonical `(from, to)` order over bird
    /// indices.
    pub springs: Vec<Spring>,
    /// The flock's mean spacing.
    pub spacing: f64,
    /// The derived freeze moment, in steps.
    pub steps: u32,
    /// Which caps bound.
    pub bound: Bound,
    /// How many function→function edges were eligible before the cap.
    pub eligible_springs: usize,
    /// Did the flight discard trail positions — `steps > trail`, with birds to
    /// discard them for? Not a cap report ([`TRAIL`]); a fact the tests hold,
    /// because the streak's whole construction assumes it.
    pub trail_truncated: bool,
}

impl Plan {
    /// How many birds fly.
    pub(super) fn n(&self) -> usize {
        self.birds.len()
    }
}

/// §12.3's bird selection: **20,000 by (`instr_count` desc, `entry_va` asc)**,
/// returned in address order.
///
/// Two orders, and both are load-bearing. The *selection* order decides which
/// functions fly when a binary has more than the cap — the heaviest, ties to
/// the lower address, a total order so a cap binding is a deterministic event
/// (§10.10). The *returned* order is address order, because the initial
/// condition lays birds along the heading by their rank in address order and
/// file neighbours must begin as flight neighbours whether or not the cap bound.
pub(super) fn select_birds(functions: &[Function]) -> (Vec<u32>, bool) {
    let count = functions.len();
    #[allow(clippy::cast_possible_truncation)]
    if count <= MAX_BIRDS {
        return ((0..count as u32).collect(), false);
    }
    let mut order: Vec<u32> = (0..count as u32).collect();
    order.sort_unstable_by(|&a, &b| {
        let (fa, fb) = (&functions[a as usize], &functions[b as usize]);
        fb.instr_count
            .cmp(&fa.instr_count)
            .then(fa.entry_va.cmp(&fb.entry_va))
            .then(a.cmp(&b))
    });
    order.truncate(MAX_BIRDS);
    order.sort_unstable();
    (order, true)
}

/// §12.3's spring selection: **65,536 by (`count` desc, `from` asc, `to`
/// asc)**, returned in the sidecar's canonical `(from, to)` order.
///
/// Eligible edges are function→function, both endpoints birds, no self-loop:
/// an edge to an import has no second bird to pull on, and a self-call would
/// be a spring from a bird to itself.
///
/// As with the birds, the selection order and the accumulation order are
/// different questions. Sorting the kept subset back into canonical order is
/// what makes capping change *which* springs are summed and never the order of
/// the ones that survive — the difference between a cap and a reshuffle of
/// every floating-point addition in the run.
pub(super) fn select_springs(features: &Features, bird_of: &[u32]) -> (Vec<Spring>, usize, bool) {
    // (count, from VA, to VA, edge position, from bird, to bird) in canonical
    // order, which the sidecar already carries (§3.9).
    let mut eligible: Vec<(u32, u64, u64, usize, u32, u32)> = Vec::new();
    for (position, edge) in features.code.call_edges.iter().enumerate() {
        let CallTarget::Function(to) = edge.to else {
            continue;
        };
        let (from_index, to_index) = (edge.from as usize, to as usize);
        if from_index >= bird_of.len() || to_index >= bird_of.len() || edge.from == to {
            continue;
        }
        let (from_bird, to_bird) = (bird_of[from_index], bird_of[to_index]);
        if from_bird == NOT_A_BIRD || to_bird == NOT_A_BIRD {
            continue;
        }
        let from_va = features.code.functions[from_index].entry_va;
        let to_va = features.code.functions[to_index].entry_va;
        eligible.push((edge.count, from_va, to_va, position, from_bird, to_bird));
    }
    let total = eligible.len();
    let capped = total > MAX_SPRINGS;
    if capped {
        // §12.3's order, **made total**. `from`/`to` are addresses rather than
        // indices so the tie-break is a property of the *edge* and not of where
        // the schema happened to put its endpoints (§3.9 makes the two agree on
        // a canonical sidecar and not on a hand-edited one), and the edge's
        // position in the sidecar is the final key.
        //
        // On a canonical sidecar that final key never decides anything: §3.9
        // rejects a repeated `(from, to)` and a repeated `entry_va`, so
        // `(count, from VA, to VA)` is already unique — but that is a property
        // of `Features::verify`, and **the CLI's sidecar path does not call
        // it**: `--features x.json` parses with `from_json_str` and hands the
        // value straight to the plate, so a hand-edited sidecar with duplicate
        // edges or two functions at one address reaches here with the first
        // three keys tied. `sort_unstable_by` is documented as not preserving
        // the order of equal elements, so without this key §12.3's "every cap
        // above has a total order" would hold as a property of the *input*
        // rather than of the plate, and `select_birds` — which has its
        // tie-break — and this function would disagree about whether that is
        // good enough.
        eligible.sort_unstable_by(|a, b| {
            b.0.cmp(&a.0)
                .then(a.1.cmp(&b.1))
                .then(a.2.cmp(&b.2))
                .then(a.3.cmp(&b.3))
        });
        eligible.truncate(MAX_SPRINGS);
        // …and back into the sidecar's own order, which the edge position *is*.
        eligible.sort_unstable_by_key(|edge| edge.3);
    }
    let springs = eligible
        .into_iter()
        .map(|(count, _, _, _, from, to)| Spring {
            from,
            to,
            weight: 1.0 + libm::log(f64::from(count.max(1))),
        })
        .collect();
    (springs, total, capped)
}

/// Sentinel in the function → bird table for a function the cap dropped.
const NOT_A_BIRD: u32 = u32::MAX;

/// Decide the flock without flying it.
pub(super) fn plan(features: &Features, params: &Params) -> Plan {
    let functions = &features.code.functions;
    let (birds, birds_capped) = select_birds(functions);
    let mut bird_of = vec![NOT_A_BIRD; functions.len()];
    for (bird, &function) in birds.iter().enumerate() {
        #[allow(clippy::cast_possible_truncation)]
        {
            bird_of[function as usize] = bird as u32;
        }
    }
    let (springs, eligible_springs, springs_capped) = select_springs(features, &bird_of);
    let n = birds.len();
    let spacing = Params::spacing_for(n);
    let steps = params.steps_for(n);
    let trail = params.trail.max(2);
    Plan {
        birds,
        springs,
        spacing,
        steps,
        bound: Bound {
            birds: birds_capped,
            springs: springs_capped,
        },
        eligible_springs,
        trail_truncated: n > 0 && steps as usize > trail,
    }
}

// ---------------------------------------------------------------------------
// The frozen swarm
// ---------------------------------------------------------------------------

/// The flock at the freeze moment.
pub(super) struct Flock {
    /// How many birds.
    pub n: usize,
    /// Positions at the freeze.
    pub pos: Vec<V3>,
    /// Velocities at the freeze.
    pub vel: Vec<V3>,
    /// Per-bird character.
    pub character: Vec<Character>,
    /// `trail × n` positions, oldest first per bird:
    /// `trail_pos[bird * trail + k]`.
    pub trail_pos: Vec<V3>,
    /// Retained positions per bird (§12.3's third cap).
    pub trail: usize,
    /// The mean spacing every radius was quoted against.
    pub spacing: f64,
    /// The plan this flock was flown from — the caps included.
    pub plan: Plan,
}

impl Flock {
    /// An empty flock, for a sidecar with no functions in it. Not an error:
    /// §7.1 says degenerate-but-valid inputs render (the CLI declines the
    /// input earlier, on the tier gate).
    fn empty(plan: Plan, trail: usize) -> Self {
        Flock {
            n: 0,
            pos: Vec::new(),
            vel: Vec::new(),
            character: Vec::new(),
            trail_pos: Vec::new(),
            trail,
            spacing: plan.spacing,
            plan,
        }
    }

    /// Mean speed over the flock — the denominator of the streak's speed ratio.
    pub(super) fn mean_speed(&self) -> f64 {
        if self.n == 0 {
            return 1.0;
        }
        let mut total = 0.0;
        for velocity in &self.vel {
            total += len(*velocity);
        }
        #[allow(clippy::cast_precision_loss)]
        let n = self.n as f64;
        (total / n).max(1e-9)
    }
}

// ---------------------------------------------------------------------------
// The air: five seeded shear waves
// ---------------------------------------------------------------------------

/// **The wind is seeded in v1, and the derivation is specified as v2** (§7.15).
///
/// Five low-frequency shear-wave modes whose directions, wavelengths, phases
/// and amplitudes all come from the `"sky"` layer seed — deterministic and
/// binary-specific through the fingerprint, but not *meaningful*: nothing about
/// the entropy curve or the section table is in them, and §7.15 names that the
/// largest piece of unexploited `Features` in the plate.
///
/// The derived form — resample `values_q` to 512, detrend, real DFT to 256
/// bins, five largest `|X_k|`, `L(k) = clamp(2·r₀/k, 0.4·r₀, 4·r₀)` — is
/// written out in §7.15 and is **deliberately not implemented here**. The
/// reason is about process rather than about the idea: v1 ships what has been
/// rendered, a derived wind changes every pixel of a plate whose current form
/// was reviewed and approved, and the first draft of that derivation was
/// missing seven things (the transform, the bin count, the resampling rule, the
/// bin→wavelength map, the detrending, the amplitude scale, and the flat-curve
/// case). It is a `PLATE_VERSION` event for a later PR.
///
/// `the_air_is_seeded_and_reads_no_curve` is the guard: two sidecars that
/// differ only in `bytes.entropy_curve` must produce the identical wind, which
/// fails the moment anyone starts wiring the derivation in without bumping the
/// version.
struct Wind {
    /// `(wave vector, displacement × amplitude, phase)` per mode.
    modes: Vec<(V3, V3, f64)>,
}

/// How many shear-wave modes the seeded wind has (§7.15).
pub(super) const WIND_MODES: u64 = 5;

impl Wind {
    fn new(noise: LayerNoise, scale_len: f64, amplitude: f64) -> Self {
        let mut modes = Vec::with_capacity(WIND_MODES as usize);
        for mode in 0..WIND_MODES {
            let draw = |slot| signed(noise, Draw::Wind { mode, slot });
            let direction = norm([draw(0), draw(1), draw(2)]);
            let wave_dir = norm([draw(3), draw(4), draw(5)]);
            // The perpendicular component only: a shear wave, not a
            // compression — a compressive mode would pump the flock's density
            // and read as breathing.
            let displacement = norm(cross(wave_dir, direction));
            let wavelength = scale_len * (0.55 + 0.9 * unit(noise, Draw::Wind { mode, slot: 6 }));
            let wave = scale(wave_dir, core::f64::consts::TAU / wavelength.max(1e-6));
            let phase = unit(noise, Draw::Wind { mode, slot: 7 }) * core::f64::consts::TAU;
            let scaled = amplitude * (0.5 + 0.9 * unit(noise, Draw::Wind { mode, slot: 8 }));
            modes.push((wave, scale(displacement, scaled), phase));
        }
        Wind { modes }
    }

    fn at(&self, p: V3) -> V3 {
        let mut out = [0.0; 3];
        for (wave, displacement, phase) in &self.modes {
            let s = libm::sin(dot(*wave, p) + phase);
            out = add(out, scale(*displacement, s));
        }
        out
    }
}

// ---------------------------------------------------------------------------
// The simulation
// ---------------------------------------------------------------------------

/// Build the birds and fly them to the freeze moment (§7.15).
pub(super) fn simulate(features: &Features, noise: LayerNoise, params: &Params) -> Flock {
    let start = start(features, noise, params);
    let trail = params.trail.max(2);
    if start.plan.n() == 0 {
        return Flock::empty(start.plan, trail);
    }
    fly(start, noise, params)
}

/// The flock before the first step: who flies, what character each bird has,
/// and where it starts.
///
/// Separated from [`fly`] so that the initial condition can be *measured* —
/// `the_initial_condition_is_the_address_space` reads the stream's ordering off
/// this, and `the_spring_pull_saturates_normalises_and_is_capped` reads one
/// step's acceleration as the difference between here and there.
pub(super) struct Start {
    /// Who flies (the caps included).
    pub plan: Plan,
    /// Per-bird character.
    pub character: Vec<Character>,
    /// Initial positions, in address order.
    pub pos: Vec<V3>,
    /// Initial velocities.
    pub vel: Vec<V3>,
}

/// Build the birds and place them (§7.15's initial condition).
pub(super) fn start(features: &Features, noise: LayerNoise, params: &Params) -> Start {
    let plan = plan(features, params);
    let n = plan.n();
    if n == 0 {
        return Start {
            plan,
            character: Vec::new(),
            pos: Vec::new(),
            vel: Vec::new(),
        };
    }

    let functions = &features.code.functions;
    let spacing = plan.spacing;
    let unit_length = params.unit_length(spacing);

    // ---- per-bird character (§7.15's trait table) -------------------------
    // Ranked over the **drawn** population, which is every function up to the
    // cap: a trait is this bird's standing among the birds in the picture.
    let of = |pick: fn(&Function) -> u64| -> Vec<f64> {
        rank01(
            &plan
                .birds
                .iter()
                .map(|&index| pick(&functions[index as usize]))
                .collect::<Vec<u64>>(),
        )
    };
    let rank_instr = of(|f| u64::from(f.instr_count));
    let rank_cyclomatic = of(|f| u64::from(f.cyclomatic));
    let rank_size = of(|f| f.claimed_len);

    let mut character = Vec::with_capacity(n);
    for (bird, &index) in plan.birds.iter().enumerate() {
        let function = &functions[index as usize];
        let callers = f64::from(function.callers_in);
        let callees = f64::from(function.callees_out);
        // −1 dispatcher … +1 hub. The `+ 2` keeps a leaf with no edges at the
        // neutral middle rather than at a division by zero.
        let bias = (callers - callees) / (callers + callees + 2.0);
        character.push(Character {
            cruise: unit_length
                * params.speed
                * (1.0 - params.speed_spread * 0.5 + params.speed_spread * rank_instr[bird]),
            agility: params.agility * (0.28 + 1.5 * rank_cyclomatic[bird])
                / (0.6 + 1.1 * rank_size[bird]),
            inv_mass: 1.0 / (0.55 + 1.8 * rank_size[bird]),
            follow: 0.45 + 0.55 * (0.5 + 0.5 * bias),
            lead: 0.35 + 0.85 * (0.5 - 0.5 * bias),
            curl: f64::from(function.loop_depth_max).min(6.0) / 6.0,
            heft: 0.45 + 1.15 * rank_size[bird],
        });
    }

    // ---- initial condition: the address space, as a loose stream ----------
    // Position along the flock's long axis is the bird's rank in address
    // order, so file neighbours start as flight neighbours and everything
    // after this is the rules.
    let heading = norm(INITIAL_HEADING);
    let mut pos = Vec::with_capacity(n);
    let mut vel = Vec::with_capacity(n);
    #[allow(clippy::needless_range_loop)]
    for bird in 0..n {
        #[allow(clippy::cast_precision_loss)]
        let t = if n > 1 {
            bird as f64 / (n - 1) as f64
        } else {
            0.5
        };
        let along = (t - 0.5) * 2.0 * R0 * 0.95;
        let index = bird as u64;
        let draw = |slot| signed(noise, Draw::Bird { bird: index, slot });
        let jitter = norm([draw(0), draw(1), draw(2)]);
        let radial = R0
            * 0.42
            * libm::cbrt(unit(
                noise,
                Draw::Bird {
                    bird: index,
                    slot: 3,
                },
            ));
        pos.push(add(scale(heading, along), scale(jitter, radial)));
        let direction = norm(add(heading, scale([draw(4), draw(5), draw(6)], 0.45)));
        vel.push(scale(direction, character[bird].cruise));
    }

    Start {
        plan,
        character,
        pos,
        vel,
    }
}

/// Fly a placed flock to its freeze moment.
fn fly(start: Start, noise: LayerNoise, params: &Params) -> Flock {
    let Start {
        plan,
        character,
        mut pos,
        mut vel,
    } = start;
    let n = plan.n();
    let trail = params.trail.max(2);
    let spacing = plan.spacing;
    let unit_length = params.unit_length(spacing);

    // ---- the seeded air (§7.15: one air, three fields, all from "sky") ----
    let max_acc = unit_length * params.max_acc;
    let wind = Wind::new(noise, R0 * params.wind_scale, max_acc * params.w_wind);
    let swirl_axis = norm([
        signed(noise, Draw::Swirl { slot: 0 }),
        signed(noise, Draw::Swirl { slot: 1 }) + 0.6,
        signed(noise, Draw::Swirl { slot: 2 }),
    ]);
    let shear_frame = {
        let draw = |slot| signed(noise, Draw::Shear { slot });
        let a = norm([draw(0) + 0.7, draw(1), draw(2)]);
        let tmp = norm([draw(3), draw(4) + 0.7, draw(5)]);
        let b = norm(sub(tmp, scale(a, dot(tmp, a))));
        [a, b, cross(a, b)]
    };

    let steps = plan.steps;
    let r_sep = unit_length * params.r_sep;
    let r_ali = unit_length * params.r_ali;
    let r_coh = unit_length * params.r_coh;
    let r_max = r_sep.max(r_ali).max(r_coh);
    let bound_r = R0 * params.bound_r;

    let mut trail_pos = vec![[0.0; 3]; n * trail];
    let mut acc = vec![[0.0_f64; 3]; n];
    let mut grid = Grid::new(r_max);

    for step in 0..steps {
        grid.rebuild(&pos);
        acc.fill([0.0; 3]);

        // --- call-graph springs, in the sidecar's canonical edge order ------
        spring_accelerations(&plan, &pos, params, unit_length, max_acc, &mut acc);

        // --- the generic rules ----------------------------------------------
        for i in 0..n {
            let p = pos[i];
            let me = character[i];
            let mut separation = [0.0_f64; 3];
            let mut alignment = [0.0_f64; 3];
            let mut cohesion = [0.0_f64; 3];
            let mut n_alignment = 0.0_f64;
            let mut n_cohesion = 0.0_f64;
            grid.for_neighbours(p, |j| {
                if j == i {
                    return;
                }
                let d = sub(pos[j], p);
                let d2 = dot(d, d);
                if d2 > r_max * r_max || d2 < 1e-12 {
                    return;
                }
                if d2 < r_sep * r_sep {
                    separation = sub(separation, scale(d, 1.0 / d2));
                }
                if d2 < r_ali * r_ali {
                    alignment = add(alignment, vel[j]);
                    n_alignment += 1.0;
                }
                if d2 < r_coh * r_coh {
                    cohesion = add(cohesion, pos[j]);
                    n_cohesion += 1.0;
                }
            });

            let mut a = [0.0_f64; 3];
            // **Separation is a pressure, not a direction.** `sep` has units of
            // 1/length, so × the spacing makes it a dimensionless crowding
            // number: one neighbour at exactly the mean spacing contributes 1.
            // The cap at 6× is numerical safety and nothing else — the force
            // must be unbounded as the gap closes, or nothing holds the gaps
            // open once cohesion is the stronger term.
            let crowd = len(separation) * unit_length;
            if crowd > 0.0 {
                a = add(
                    a,
                    scale(
                        norm(separation),
                        separation_magnitude(params.separation, crowd, params.w_sep, max_acc),
                    ),
                );
            }
            if n_alignment > 0.0 {
                let mean = scale(alignment, 1.0 / n_alignment);
                let want = sub(norm(mean), norm(vel[i]));
                a = add(a, scale(want, params.w_ali * max_acc * me.follow));
            }
            if n_cohesion > 0.0 {
                let centre = scale(cohesion, 1.0 / n_cohesion);
                let d = sub(centre, p);
                a = add(a, scale(d, params.w_coh * max_acc * me.follow / r_coh));
            }

            // Wind: dispatchers feel it most, so they lead the streams.
            a = add(a, scale(wind.at(p), me.lead));

            // Global swirl, biased per bird by its loop depth.
            let tangent = cross(swirl_axis, p);
            if len(tangent) > 1e-9 {
                let k = params.w_swirl * (0.4 + me.curl);
                a = add(a, scale(norm(tangent), k * max_acc));
            }

            // Traceless shear in the seeded frame: stretch ×1.0, squeeze
            // ×−0.55/−0.45.
            let s = [
                dot(p, shear_frame[0]),
                dot(p, shear_frame[1]),
                dot(p, shear_frame[2]),
            ];
            let stretched = add(
                add(
                    scale(shear_frame[0], s[0] * SHEAR_STRETCH[0]),
                    scale(shear_frame[1], s[1] * SHEAR_STRETCH[1]),
                ),
                scale(shear_frame[2], s[2] * SHEAR_STRETCH[2]),
            );
            a = add(a, scale(stretched, params.w_shear * max_acc / R0));

            // The roost: weak, quadratic in radius, always on. Without it the
            // flock sheds satellites that read as separate pictures.
            let radius = len(p);
            if radius > 1e-9 {
                let q = radius / R0;
                a = sub(a, scale(norm(p), params.w_home * max_acc * q * q));
                // Soft containment, engaged only outside `bound_r`.
                if radius > bound_r {
                    let over = (radius - bound_r) / bound_r;
                    a = sub(
                        a,
                        scale(
                            norm(p),
                            params.w_bound * max_acc * over * over * CONTAIN_RISE,
                        ),
                    );
                }
            }

            let a = scale(a, me.inv_mass);
            let magnitude = len(a);
            let a = if magnitude > max_acc {
                scale(a, max_acc / magnitude)
            } else {
                a
            };
            acc[i] = add(acc[i], a);
        }

        // --- integrate: cap, turn, relax, step ------------------------------
        for i in 0..n {
            let me = character[i];
            // A bird is a bird, whatever is pulling on it.
            let magnitude = len(acc[i]);
            let a = if magnitude > max_acc * TOTAL_ACC_CAP {
                scale(acc[i], max_acc * TOTAL_ACC_CAP / magnitude)
            } else {
                acc[i]
            };
            let old = norm(vel[i]);
            let proposed = add(vel[i], a);
            let mut speed = len(proposed);
            if speed < 1e-9 {
                continue;
            }
            let direction = turn_toward(old, scale(proposed, 1.0 / speed), me.agility);
            speed += (me.cruise - speed) * SPEED_RELAX;
            speed = speed.clamp(me.cruise * 0.45, me.cruise * 1.7);
            vel[i] = scale(direction, speed);
            pos[i] = add(pos[i], vel[i]);
        }

        // --- the trail ring: §12.3's 14 retained positions ------------------
        let back = steps.saturating_sub(step + 1) as usize;
        if back < trail {
            let slot = trail - 1 - back;
            for (i, p) in pos.iter().enumerate() {
                trail_pos[i * trail + slot] = *p;
            }
        }
    }

    Flock {
        n,
        pos,
        vel,
        character,
        trail_pos,
        trail,
        spacing,
        plan,
    }
}

/// **§7.15's saturating spring pull**, as one function.
///
/// `clamp((‖d‖ − rest) / (3·rest), −0.6, 1.0)`: zero at the rest length,
/// **+1.0 from four rest lengths outward** and −0.6 however close the two birds
/// get. Without the saturation a 517-caller hub is a black hole rather than a
/// knot — the prototype's first render was "two black balls and a few birds
/// flung across the frame on 800-pixel arcs".
pub(super) fn spring_pull(distance: f64, rest: f64) -> f64 {
    ((distance - rest) / (rest * SPRING_REACH)).clamp(SPRING_PULL_IN, SPRING_PULL_OUT)
}

/// The distance over which the spring's pull saturates, in rest lengths.
pub(super) const SPRING_REACH: f64 = 3.0;

/// The most a spring may push two birds together, as a fraction of full pull.
pub(super) const SPRING_PULL_IN: f64 = -0.6;

/// The most a spring may pull two birds together.
pub(super) const SPRING_PULL_OUT: f64 = 1.0;

/// **The whole call-graph contribution to one step**, accumulated into `acc`.
///
/// The three things §7.15 says make the graph a sculpting force rather than a
/// collapse, in the order they apply: the pull **saturates**
/// ([`spring_pull`]), each bird's sum is normalised by `1/√(1 + degree)`, and
/// the total is capped at [`EDGE_CAP`] × `max_acc` **before the generic rules
/// are added**. Extracted so that all three can be measured rather than read:
/// `the_spring_pull_saturates_normalises_and_is_capped` reads this array
/// directly, which the per-bird ceiling downstream would otherwise hide.
pub(super) fn spring_accelerations(
    plan: &Plan,
    pos: &[V3],
    params: &Params,
    unit_length: f64,
    max_acc: f64,
    acc: &mut [V3],
) {
    let n = plan.n();
    let rest = unit_length * params.edge_rest;
    let mut degree = vec![0.0_f64; n];
    for spring in &plan.springs {
        degree[spring.from as usize] += spring.weight;
        degree[spring.to as usize] += spring.weight;
    }
    let degree_norm: Vec<f64> = degree.iter().map(|d| 1.0 / (1.0 + d).sqrt()).collect();

    for spring in &plan.springs {
        let (u, v) = (spring.from as usize, spring.to as usize);
        let d = sub(pos[v], pos[u]);
        let l = len(d);
        if l < 1e-9 {
            continue;
        }
        let magnitude = params.w_edge * max_acc * spring.weight * spring_pull(l, rest);
        let f = scale(d, magnitude / l);
        acc[u] = add(acc[u], scale(f, degree_norm[u]));
        acc[v] = sub(acc[v], scale(f, degree_norm[v]));
    }
    let edge_cap = max_acc * EDGE_CAP;
    for a in acc.iter_mut() {
        let magnitude = len(*a);
        if magnitude > edge_cap {
            *a = scale(*a, edge_cap / magnitude);
        }
    }
}

/// **§7.15's separation law**, as one function, so that "unbounded as the gap
/// closes, capped only for numerical safety" is a thing a test can read rather
/// than a sentence about a loop body.
///
/// `crowd` is the dimensionless crowding number — `‖Σ −d̂/‖d‖²‖ × spacing`, so
/// one neighbour at exactly the mean spacing contributes 1, one at half a
/// spacing contributes 4, and one at a quarter contributes 16.
pub(super) fn separation_magnitude(law: Separation, crowd: f64, w_sep: f64, max_acc: f64) -> f64 {
    match law {
        Separation::Pressure => (w_sep * max_acc * crowd).min(max_acc * SEPARATION_CAP),
        Separation::Direction => w_sep * max_acc,
    }
}

/// §7.15's "capped at 6×": numerical safety and nothing else. The force must
/// keep growing as the gap closes right up to it, which is what makes it a
/// pressure.
pub(super) const SEPARATION_CAP: f64 = 6.0;

/// The heading the initial stream is laid along. Fixed, not seeded: the camera
/// is measured from the flock's own covariance afterwards (§7.15's framing), so
/// a seeded heading would rotate a picture that is then rotated back.
const INITIAL_HEADING: V3 = [0.86, 0.16, 0.48];

/// The traceless shear: stretch along the frame's first axis, squeeze the other
/// two. Traceless to within `1.0 − 0.55 − 0.45 = 0`, exactly — the shear moves
/// the flock's *shape* and not its volume.
const SHEAR_STRETCH: [f64; 3] = [1.0, -0.55, -0.45];

/// §7.15: the graph contribution is capped at 1.5× `max_acc` before the
/// generic rules are added.
const EDGE_CAP: f64 = 1.5;

/// §7.15: the total acceleration is capped at 2× `max_acc`.
const TOTAL_ACC_CAP: f64 = 2.0;

/// How fast a bird's speed relaxes toward its cruise each step.
const SPEED_RELAX: f64 = 0.35;

// ---------------------------------------------------------------------------
// What the flock *is*, in dimensionless numbers
// ---------------------------------------------------------------------------

/// The frozen flock's shape, in numbers that do not depend on how big it is.
///
/// **Geometric, in 3-D, on the frozen positions** — deliberately not measured
/// on the rendered image. §11.8.1 rule 6: "a statistic computed on a *rendered
/// image* is a statistic of everything in the image, so **any** process that
/// adds structure at the same scale as the defect will improve it". A density
/// contrast read off the picture would move under the streak length, the
/// absorption, the supersample and the dither; this one moves only when the
/// birds move.
///
/// Every field is dimensionless, which is what makes them the statistics
/// §11.8's "murmuration's spacing invariance" asks for: "the same rules at two
/// flock sizes produce the same dimensionless statistics".
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shape {
    /// How many birds it is over.
    pub birds: usize,
    /// Mean neighbours within `DENSITY_RADIUS` — the local density, in birds
    /// per sphere.
    pub mean_neighbours: f64,
    /// The 95th-percentile neighbour count over the median.
    ///
    /// **Reported and not asserted on**, because measuring it settled that it
    /// is the wrong statistic for the springs control: on the 900-bird subject
    /// it reads 2.73 with the springs on and **3.09 with them off**, the wrong
    /// way round. A springs-off flock is larger and its outskirts thinner, so
    /// the ratio of its densest tenth to its median rises even though its mass
    /// is less concentrated. [`Shape::concentration`] is the one that answers
    /// the question §7.15 asks.
    pub core_contrast: f64,
    /// Median distance to the **nearest** other bird, in mean spacings — how
    /// close the flock lets its birds get. This is what a separation law that
    /// is a direction rather than a pressure destroys, and it is deliberately
    /// not the same question as [`Shape::mean_neighbours`]: a crowd can pack
    /// into touching pairs without changing how many birds are within two
    /// spacings of each other.
    pub nearest_spacings: f64,
    /// **The concentration**: the radius holding half the birds over the
    /// radius holding nine tenths of them, about the centroid. A uniformly
    /// filled body is `(0.5/0.9)^(1/3)` = 0.822 whatever its size or shape; a
    /// dense core with a shoal peeling off it is far below that. This is the
    /// number §7.15's springs-off control is read on.
    pub concentration: f64,
    /// RMS radius about the centroid, in initial cloud radii.
    pub rms_radii: f64,
    /// Extent along the principal axis, in initial cloud radii — the 1%-trimmed
    /// span the camera also uses.
    pub span_radii: f64,
}

/// Radius the local density is counted in, in mean spacings.
///
/// Two spacings, not the separation radius: a sphere of 1.25 spacings holds
/// about eight birds at uniform density, and a p95-over-median of an
/// eight-valued integer count is quantised to steps of 12% — measured on the
/// 327-bird subject it returned exactly 3.00 for four different variants,
/// including both halves of the springs control. At two spacings the sphere
/// holds about 33 and the statistic resolves to 3%.
pub(super) const DENSITY_RADIUS: f64 = 2.0;

/// Measure a frozen flock (§11.8's dimensionless statistics).
pub(super) fn measure_shape(flock: &Flock, params: &Params) -> Shape {
    let n = flock.n;
    if n == 0 {
        return Shape {
            birds: 0,
            mean_neighbours: 0.0,
            nearest_spacings: 0.0,
            core_contrast: 1.0,
            concentration: UNIFORM_CONCENTRATION,
            rms_radii: 0.0,
            span_radii: 0.0,
        };
    }
    #[allow(clippy::cast_precision_loss)]
    let count = n as f64;
    let radius = params.unit_length(flock.spacing) * DENSITY_RADIUS;
    let mut grid = Grid::new(radius);
    grid.rebuild(&flock.pos);
    let mut neighbours = vec![0u32; n];
    for (i, p) in flock.pos.iter().enumerate() {
        let mut seen = 0u32;
        grid.for_neighbours(*p, |j| {
            if j == i {
                return;
            }
            let d = sub(flock.pos[j], *p);
            if dot(d, d) <= radius * radius {
                seen += 1;
            }
        });
        neighbours[i] = seen;
    }
    // The nearest-neighbour distance, over a grid whose cell is the separation
    // radius: a bird with no neighbour inside the 27-cell walk is genuinely
    // alone at this scale and is left out of the median rather than clamped
    // into it.
    let nearest_radius = params.unit_length(flock.spacing) * params.r_sep;
    let mut nearest_grid = Grid::new(nearest_radius);
    nearest_grid.rebuild(&flock.pos);
    let mut nearest: Vec<f64> = Vec::with_capacity(n);
    for (i, p) in flock.pos.iter().enumerate() {
        let mut best = f64::INFINITY;
        nearest_grid.for_neighbours(*p, |j| {
            if j == i {
                return;
            }
            let d = sub(flock.pos[j], *p);
            let d2 = dot(d, d);
            if d2 < best {
                best = d2;
            }
        });
        if best.is_finite() {
            nearest.push(best.sqrt() / flock.spacing);
        }
    }
    nearest.sort_unstable_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    let nearest_spacings = if nearest.is_empty() {
        0.0
    } else {
        nearest[nearest.len() / 2]
    };

    let total: u64 = neighbours.iter().map(|&c| u64::from(c)).sum();
    #[allow(clippy::cast_precision_loss)]
    let mean_neighbours = total as f64 / count;
    neighbours.sort_unstable();
    let median = f64::from(neighbours[n / 2]);
    let p95 = f64::from(neighbours[(n * 95) / 100]);
    let core_contrast = p95 / median.max(1.0);

    let mut centroid = [0.0; 3];
    for p in &flock.pos {
        centroid = add(centroid, *p);
    }
    centroid = scale(centroid, 1.0 / count);
    let mut sum2 = 0.0;
    let mut radii: Vec<f64> = Vec::with_capacity(n);
    for p in &flock.pos {
        let d = sub(*p, centroid);
        sum2 += dot(d, d);
        radii.push(len(d));
    }
    let rms_radii = (sum2 / count).sqrt() / R0;
    radii.sort_unstable_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    let concentration = radii[(n * 50) / 100] / radii[((n * 90) / 100).min(n - 1)].max(1e-9);

    // The principal-axis span, 1%-trimmed at each end — the same robust span
    // the camera scales by, so the two cannot disagree about how long the
    // flock is.
    // The axis is computed **once**: it was inside the map, which made this
    // whole function O(n²) — 18 M covariance terms on a 4,265-bird flock, for
    // one 3×3 matrix that does not depend on the bird.
    let axis = principal_axis(&flock.pos, centroid);
    let mut along: Vec<f64> = flock
        .pos
        .iter()
        .map(|p| dot(sub(*p, centroid), axis))
        .collect();
    along.sort_unstable_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    let cut = n / 100;
    let span_radii = (along[n - 1 - cut] - along[cut]) / R0;

    Shape {
        birds: n,
        mean_neighbours,
        nearest_spacings,
        core_contrast,
        concentration,
        rms_radii,
        span_radii,
    }
}

/// What [`Shape::concentration`] reads for a uniformly filled body of any size
/// or shape: `(0.5/0.9)^(1/3)`.
pub(super) const UNIFORM_CONCENTRATION: f64 = 0.822_070_691_443_490_1;

/// The flock's own longest axis — the first eigenvector of its covariance.
fn principal_axis(pos: &[V3], centroid: V3) -> V3 {
    #[allow(clippy::cast_precision_loss)]
    let count = pos.len().max(1) as f64;
    let mut covariance = [[0.0f64; 3]; 3];
    for p in pos {
        let d = sub(*p, centroid);
        for a in 0..3 {
            for b in 0..3 {
                covariance[a][b] += d[a] * d[b];
            }
        }
    }
    for row in &mut covariance {
        for value in row.iter_mut() {
            *value /= count;
        }
    }
    super::vec3::eigen_sym3(covariance)[0]
}

// ---------------------------------------------------------------------------
// The neighbour grid
// ---------------------------------------------------------------------------

/// A uniform 3-D grid built by **counting sort** (§7.15).
///
/// The counting sort is not an optimisation, it is the determinism: inserting
/// in ascending bird index leaves every bucket sorted by bird index, so the
/// 27-cell neighbour walk visits birds in one fixed order on every run, on
/// every machine. A hashed spatial map — the obvious alternative, and what most
/// boid code does — would visit them in an order the allocator chooses, and
/// float addition is not associative.
struct Grid {
    cell: f64,
    min: V3,
    dim: [i64; 3],
    /// `starts[k] .. starts[k+1]` indexes `items` for cell `k`.
    starts: Vec<u32>,
    items: Vec<u32>,
}

/// Most cells the grid may have on one axis.
///
/// A bound, not a tuning knob (§10 mechanism 4), and it is about memory: the
/// count array is `dim³` `u32`s, so an unbounded axis is an unbounded
/// allocation on a hostile input. At 128 the ceiling is 8.4 MB and the flock
/// would have to span 128 neighbour radii — 435 mean spacings, more than 20×
/// what containment allows — to reach it.
/// `the_neighbour_grid_never_clamps_on_a_flock_containment_allows` measures the
/// real dimensions.
pub(super) const MAX_GRID_DIM: i64 = 128;

impl Grid {
    fn new(cell: f64) -> Self {
        Grid {
            cell: cell.max(1e-6),
            min: [0.0; 3],
            dim: [1, 1, 1],
            starts: Vec::new(),
            items: Vec::new(),
        }
    }

    /// The grid's dimensions, for the test that says it never clamps.
    #[cfg(test)]
    fn dimensions(&self) -> [i64; 3] {
        self.dim
    }

    fn rebuild(&mut self, pos: &[V3]) {
        let mut lo = [f64::MAX; 3];
        let mut hi = [f64::MIN; 3];
        for p in pos {
            for k in 0..3 {
                if p[k] < lo[k] {
                    lo[k] = p[k];
                }
                if p[k] > hi[k] {
                    hi[k] = p[k];
                }
            }
        }
        self.min = [lo[0] - self.cell, lo[1] - self.cell, lo[2] - self.cell];
        for k in 0..3 {
            let span = (hi[k] - lo[k]) / self.cell;
            #[allow(clippy::cast_possible_truncation)]
            let d = (span as i64) + 3;
            self.dim[k] = d.clamp(1, MAX_GRID_DIM);
        }
        let cells = (self.dim[0] * self.dim[1] * self.dim[2]) as usize;
        let mut counts = vec![0u32; cells + 1];
        let keys: Vec<usize> = pos.iter().map(|p| self.key(*p)).collect();
        for &k in &keys {
            counts[k + 1] += 1;
        }
        for i in 0..cells {
            counts[i + 1] += counts[i];
        }
        let mut items = vec![0u32; pos.len()];
        let mut cursor = counts.clone();
        for (i, &k) in keys.iter().enumerate() {
            // Insertion in ascending bird index keeps each bucket sorted, which
            // is the property the whole simulation's reproducibility rests on.
            #[allow(clippy::cast_possible_truncation)]
            {
                items[cursor[k] as usize] = i as u32;
            }
            cursor[k] += 1;
        }
        self.starts = counts;
        self.items = items;
    }

    #[inline]
    fn coord(&self, p: V3) -> [i64; 3] {
        let mut c = [0i64; 3];
        for k in 0..3 {
            #[allow(clippy::cast_possible_truncation)]
            let v = ((p[k] - self.min[k]) / self.cell) as i64;
            c[k] = v.clamp(0, self.dim[k] - 1);
        }
        c
    }

    #[inline]
    fn key(&self, p: V3) -> usize {
        let c = self.coord(p);
        ((c[2] * self.dim[1] + c[1]) * self.dim[0] + c[0]) as usize
    }

    #[inline]
    fn for_neighbours<F: FnMut(usize)>(&self, p: V3, mut f: F) {
        let c = self.coord(p);
        for dz in -1..=1 {
            let z = c[2] + dz;
            if z < 0 || z >= self.dim[2] {
                continue;
            }
            for dy in -1..=1 {
                let y = c[1] + dy;
                if y < 0 || y >= self.dim[1] {
                    continue;
                }
                for dx in -1..=1 {
                    let x = c[0] + dx;
                    if x < 0 || x >= self.dim[0] {
                        continue;
                    }
                    let k = ((z * self.dim[1] + y) * self.dim[0] + x) as usize;
                    let (start, end) = (self.starts[k] as usize, self.starts[k + 1] as usize);
                    for &item in &self.items[start..end] {
                        f(item as usize);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
pub(super) mod grid_probe {
    //! The grid's own surface, for the tests that check the counting sort's
    //! order and its dimensions. `pub(super)` and `#[cfg(test)]`, so it cannot
    //! be reached from a shipping build.

    use super::{Grid, V3};

    /// Bird indices the 27-cell walk visits from `p`, in the order it visits
    /// them.
    pub(in crate::plates::murmuration) fn neighbours(cell: f64, pos: &[V3], p: V3) -> Vec<usize> {
        let mut grid = Grid::new(cell);
        grid.rebuild(pos);
        let mut seen = Vec::new();
        grid.for_neighbours(p, |j| seen.push(j));
        seen
    }

    /// Every non-empty bucket of the grid, in cell order, each holding the bird
    /// indices the counting sort put in it.
    ///
    /// The counting sort's promise is *per bucket* — "buckets are in ascending
    /// bird index" (§7.15) — and a test over the flattened 27-cell walk can
    /// only check it by proxy (counting descending runs and bounding them by
    /// 27). This is the direct form.
    pub(in crate::plates::murmuration) fn buckets(cell: f64, pos: &[V3]) -> Vec<Vec<usize>> {
        let mut grid = Grid::new(cell);
        grid.rebuild(pos);
        let cells = (grid.dim[0] * grid.dim[1] * grid.dim[2]) as usize;
        (0..cells)
            .map(|k| {
                let (start, end) = (grid.starts[k] as usize, grid.starts[k + 1] as usize);
                grid.items[start..end]
                    .iter()
                    .map(|&item| item as usize)
                    .collect()
            })
            .filter(|bucket: &Vec<usize>| !bucket.is_empty())
            .collect()
    }

    /// The grid's dimensions over a set of positions.
    pub(in crate::plates::murmuration) fn dimensions(cell: f64, pos: &[V3]) -> [i64; 3] {
        let mut grid = Grid::new(cell);
        grid.rebuild(pos);
        grid.dimensions()
    }
}
