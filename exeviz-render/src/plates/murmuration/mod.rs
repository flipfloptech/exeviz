//! Plate — **murmuration** (design §7.15), `PLATE_VERSION` **1**.
//!
//! > The program as a frozen swarm: one bird per function, simulated in 3-D,
//! > photographed.
//!
//! `Tier::Code`, `FurnitureMode::None`, `CostClass::Medium`. Ground: a
//! three-stop dusk sky; palette provenance **authored** (§7.2.5, corrected by
//! this PR — three chosen Oklch stops read through a LUT is a fixed gradient,
//! identical on every binary, and the only thing the fingerprint decides about
//! the sky is where the glow sits).
//!
//! # The construction, in order
//!
//! 1. **Who flies** (`flock::plan`): one bird per function up to §12.3's
//!    20,000, one spring per function→function call edge up to 65,536, and the
//!    freeze moment in steps. No simulation — this is also the cap report.
//! 2. **Character** (§7.15's trait table): seven per-bird traits, each a
//!    *rank* over the drawn population, so the mapping is scale-free.
//! 3. **The initial condition**: birds laid along one heading by their rank in
//!    **address order**, plus a bounded offset, with a common velocity — the
//!    flock starts as one coherent stream whose internal ordering *is* the
//!    address space.
//! 4. **The flight** (`flock::simulate`): nine forces per step, summed,
//!    capped, turned by the bird's agility, relaxed toward its cruise, stepped.
//! 5. **The camera** (`view::View::fit`): the flock's covariance is
//!    eigendecomposed and its two largest axes become the screen plane.
//! 6. **The photograph** (`photo::paint`): 14-position motion-blur streaks in
//!    three depth slabs, additive, Beer–Lambert, over the sky.
//!
//! # The freeze moment is the plate's one big number
//!
//! `steps = round(2.20 · r₀ / (speed · spacing))` — the freeze is quoted in
//! **flock radii flown** and the tick count derived, because a fixed tick count
//! flies a sparse flock further in flock-diameter terms than a dense one —
//! measured on these three subjects, 350 ticks is 7.780, 3.805 and 3.305 radii,
//! a **2.35× spread across one series**. It resolves to 99 / 202 / 233 steps at
//! 327 / 2,796 / 4,265 birds. **2.20 is the single most consequential artistic constant in the
//! plate** and the window is narrow: 0.9 radii is a soft round oval (the
//! featureless-blob failure), 5.0 has relaxed toward a fat lozenge, and past
//! about 8 everything is one blob again because roost and cohesion win.
//!
//! # What is different from the prototype, and why
//!
//! Where §7.15 and `archive/proto-murmuration` disagree, §7.15 wins. Where the
//! *foundation* and the prototype disagree, the foundation wins — that is what
//! re-proofing is (§7.2.6).
//!
//! | | prototype | here | why |
//! |---|---|---|---|
//! | ink buffer | a private `ink.rs` | [`field::ink::Coverage`](crate::field::ink) | §7.2.6 moved it into the foundation, naming this plate's beading defect as the reason |
//! | Beer–Lambert | private, `expf` (f32) | [`tone::absorb`](crate::tone::absorb), `libm::exp` (f64) | same |
//! | shading space | sRGB **code space** | **linear light**, one sRGB encode at the end | §7.4.4 names this plate: "the reason those plates' shading is specified in linear light with one sRGB encode at the end" |
//! | sky LUT | 512 entries, nearest, 8-bit | 512 entries, **interpolated**, linear light | against an integer LUT the ±0.5-code dither moves 3 sky pixels of 262,144; interpolated, 14,642 |
//! | absorption | 5.5 | **9.5** | the same tone costs more absorption in linear light (§ below) |
//! | noise indices | collided across birds and wind modes | disjoint ranges (`seeding`) | §6.3: an index is a name |
//! | depth sort key | `(t × 10⁹) as u32` | `t.to_bits()` | an exact total order on the value rather than a quantisation of it |
//! | grid axis bound | 512 cells | 128 | a `dim³` allocation on a hostile input; the measured maximum over four flock sizes is `[12, 11, 12]` |
//! | caps | none | 20,000 birds, 65,536 springs, 14 trail | §12.3's row, which PR 14c gave a channel |
//! | `Plate::ground` | — | the sky with no birds | §11.11.5 |
//!
//! **The wind stays seeded** (§7.15, PR plan): the derived form is written out
//! in the design as a v2 `PLATE_VERSION` event, and none of it is implemented
//! here. `flock`'s `Wind` carries the reasoning and
//! `the_air_is_seeded_and_reads_no_curve` is the guard.
//!
//! # What moved, exactly
//!
//! **One number §7.15 quotes changed value: the absorption, 5.5 → 9.5.** The
//! ledger in full, because "exactly one constant moved" is only worth saying if
//! the other two columns are complete:
//!
//! * **§7.15 quotes it and this plate ships it unchanged** — the nine force
//!   weights (1.10, 1.30, 0.35, 0.55, 0.25, 0.55, 0.55, 0.22, 0.50), the three
//!   radii (1.25, 2.6, 3.4), rest length 1.2, the saturating pull's
//!   `clamp(·, −0.6, 1.0)` over 3·rest, `1/√(1+degree)`, the 1.5× edge cap, the
//!   2× total cap, the 6× separation cap, the shear's 1.0/−0.55/−0.45,
//!   containment at 1.6 r₀, `travel_radii` 2.20, the 14-position trail, the
//!   0.95 streak, the 0.30→1.0 taper, ink L 0.66 and 0.13, the 0.86 no-clip
//!   box, the ±17° tilt span, the 512-entry LUT, the cubic glow and the
//!   ±0.5-code dither.
//! * **§7.15 quotes it and it changed: the absorption, and nothing else.**
//! * **§7.15 does not quote it** — so these are named here rather than
//!   inherited silently, and none of them is a change *from* anything: the
//!   stroke half-width 0.058 (§7.15 quotes only its 0.45–1.60 rank multiplier),
//!   the cruise base 0.095, the agility base 0.055 and `max_acc` 0.030 (same,
//!   for the 0.58–1.43 and 0.28–1.78 multipliers), `fill` 0.82, the frame
//!   centre (0.47, 0.50), the −14° tilt centre, `perspective` 0.70,
//!   `STREAK_PAD` 1.4, `MIN_HALF_WIDTH` 0.30, the speed-ratio clamp
//!   (0.35, 2.4), `GLOW_R2` 0.62, the three sky Oklch triples, `SPEED_RELAX`
//!   0.35, `MIN_STEPS` 24, `MAX_STEPS` 4,000, `CONTAIN_RISE` 40, the grid's
//!   `MAX_GRID_DIM` (128 here against the prototype's 512) and the
//!   measurement-only `DENSITY_RADIUS` 2.0.
//!
//! Three further things §7.15 does not fix numerically also changed and are in
//! the table above: the blend space (§7.4.4 fixes that one, the other way), the
//! LUT read, and the depth sort key.
//!
//! # Two of this plate's eleven pixel goldens are duplicates, on purpose
//!
//! `elf64-x86_64-dyn` and `elf64-x86_64-pie-unstripped` hash identically, and
//! so do `elf64-x86_64-so` and `elf64-x86_64-so-noentry` — **the only repeated
//! hashes in the six merged plates' pixel table**, the tapestry's two `error`
//! tokens on malformed inputs aside. It is §7.15's
//! declared bandwidth working exactly as specified: this plate reads
//! `code.functions`, `code.call_edges` and `identity`, and **nothing else** —
//! not one field of `bytes`, not the section table, not the entry point — so
//! two subjects that share a fingerprint and a function set are the same
//! picture. A future reader should know that those two rows carry no
//! independent information rather than discover it from a diff that moves four
//! rows when three subjects changed.
//!
//! The absorption moved because compositing moved from sRGB code space into
//! linear light, which §7.4.4 requires of this plate. That is the same α over
//! the same density blended in a different space, and it lands **lighter**:
//! measured as the mean |ΔY| over inked pixels, against the plate's own ground
//! so that the gradient, the glow and the dither cancel exactly rather than
//! being estimated (§11.8.1 rule 6), at 2048²:
//!
//! | | `ls` | `kernel32` | `bat` |
//! |---|---|---|---|
//! | prototype: absorption 5.5, sRGB codes | 83.71 | 91.85 | 101.51 |
//! | the same 5.5, in linear light | 65.35 | 70.28 | 79.62 |
//! | **shipped: absorption 9.5, linear light** | **83.99** | **90.91** | **100.96** |
//!
//! The space costs 21.9%, 23.5% and 21.6% of the ink's depth on the three
//! subjects, and **9.5** puts it back to within +0.3%, −1.0% and −0.5% **of the
//! mean** — the tone that was rendered and approved, in the space §7.4.4
//! requires. §7.15 now carries 9.5 and this measurement, so the deviation is
//! discharged rather than outstanding (§2.4, §7.3.7's precedent).
//!
//! *An equality of averages is not an equality of pixels*, and the difference
//! is worth stating because the two blends are not related by any constant.
//! Compared pixel for pixel on `ls` at 2048², the shipped render and the
//! prototype's differ on **3.67%** of the frame (153,959 of 4,194,304) by −13.1
//! to +17.3 codes, median −2.0, mean −0.49 — the ink redistributed slightly,
//! not scaled. The control says what a *mis*-matched constant looks like: 5.5
//! in linear light differs from the prototype by a mean of **+19.65** with a
//! 99th percentile of +60.3, every inked pixel uniformly lighter.
//!
//! Both alternatives are in the suite rather than in this paragraph:
//! [`Blend::SrgbCode`] and [`Look::PROTOTYPE_INK`], re-measured on every run by
//! `the_move_into_linear_light_cost_ink_and_the_absorption_pays_it_back`.
//!
//! # Flatness, and what `M` is reading here
//!
//! §11.11.2's prototype row is **0.09 / 90.9** on `ls` — the flattest row in
//! the table, and §7.2.3 calls that the *solution* to the sparse case: "a wisp
//! against an enormous sky". This plate is the reason §11.11.3 concluded that
//! no cross-plate bar exists. Measured on the shipped 2048² renders,
//! §11.11.1's metric throughout:
//!
//! | subject | shipped `M` / `F` | §11.11.2's prototype row | this plate's ground |
//! |---|---|---|---|
//! | `ls` | 0.094 / 88.11 | 0.09 / 90.9 | 0.081 / 100.00 |
//! | `kernel32` | 0.089 / 90.76 | 0.10 / 74.0 | 0.079 / 100.00 |
//! | `bat` | 0.095 / 87.51 | 0.10 / 81.5 | 0.079 / 100.00 |
//!
//! `M` is within 0.011 of the prototype on all three and `F` within 2.8 points
//! on `ls`; `kernel32` and `bat` are 16.8 and 6.0 points *flatter* than the
//! prototype row, which is the freeze doing what §7.15 says it does — a denser
//! flock at 2.20 radii is a tighter knot against more sky.
//!
//! **The third column is the number to read**, and it is why `M` on this plate
//! is not the ground: the sky measures 0.079–0.081 against a drawn 0.089–0.095,
//! so the flock is 10–20% of `M` at 2048² and *all* of `F`'s difference from
//! 100. The sky is smooth by construction — an interpolated LUT and a
//! ±0.5-code dither — and the dither is §7.2.1 corollary 1's exempt ground
//! texture, uniform and carrying no spatial claim.
//!
//! **The blank-ground control's verdict is 1 of 4** (§11.11.5), on the sparse
//! fixture, by `F` +11.70 — and that is a **weaker** position than specimen's
//! 1 of 4, not the same one. Specimen's live row has +34.51 points of headroom
//! and first reacts somewhere between two thirds and three quarters of the
//! organism undrawn; this plate's has +11.70, of which §11.11.4's threshold
//! consumes 10, leaving **1.70 points of grip on one row of four** — enough for
//! the flock disappearing and nothing else. Measured, on that row: no motion
//! blur passes, every mark at a tenth of its size passes, ink ten times paler
//! passes, springs off passes, and the featureless-blob freeze moves `F` the
//! wrong way. The other three rows cannot fire under *any* render, because a
//! dithered gradient is the extremum of both statistics. §11.11.5 carries the
//! ladder, and the plate carries a second instrument that does have grip —
//! `the_ink_freeze_catches_what_the_flatness_pair_sleeps_through`, which
//! catches all five.
//!
//! # Cost
//!
//! `CostClass::Medium` (≤ 30 s at 2048²), and the measured cost at 2048² is
//! **2.0 s** for `ls` (327 birds, 99 steps), **5.3 s** for `kernel32` (2,796
//! birds, 202 steps) and **10.6 s** for `bat` (4,265 birds, 233 steps),
//! dominated by `steps × birds × neighbours` exactly as §12.2 predicts.

mod flock;
mod photo;
mod seeding;
mod sky;
mod vec3;
mod view;

#[cfg(test)]
mod tests;

use exeviz_core::features::Features;
use tiny_skia::Pixmap;

use crate::plate::{
    CapReport, CostClass, FurnitureMode, Plate, RenderError, RenderOpts, RenderOutput, Tier,
};
use crate::seed::{LayerNoise, PlateSeeds, SketchParams};

pub use flock::{
    Gauge, Params, Separation, Shape, CAP_BIRDS, CAP_SPRINGS, MAX_BIRDS, MAX_SPRINGS, TRAIL,
};
pub use sky::SkyLook;

use view::Framing;

/// This plate's `PLATE_VERSION` (§2.5, §14.3).
pub const PLATE_VERSION: u32 = 1;

/// `Plate::id` — also the plate half of every layer-seed context (§6.1).
pub const ID: &str = "murmuration";

/// `Plate::description`, as `exeviz plates` prints it.
///
/// §7.2.4 asks whether the plate is a *map* or a *summary*; §7.15's Bandwidth
/// line says **a map**, and the highest-bandwidth of the process plates: one
/// bird per function, one spring per call edge, seven per-bird traits each from
/// a distinct `Features` field.
pub const DESCRIPTION: &str =
    "Murmuration: one bird per function flocking with call-graph springs, frozen mid-flight as \
     motion-blurred strokes at dusk (map: functions and call edges)";

// ---------------------------------------------------------------------------
// The three layers (§6.1, §7.15's Seeds line)
// ---------------------------------------------------------------------------

/// The flock's own randomness: the initial condition, and nothing else.
pub const LAYER_FLOCK: &str = "flock";

/// The final dither (§7.2.1 corollary 1's exempt ground texture).
pub const LAYER_GRAIN: &str = "grain";

/// **The air**: wind, shear, swirl and the glow, all from one seed, because
/// §7.15 says they are one seeded air and not three.
pub const LAYER_SKY: &str = "sky";

// ---------------------------------------------------------------------------
// Look
// ---------------------------------------------------------------------------

/// How the photograph is taken. Fixed in the shipped plate; the tests and
/// `examples/murmuration_sweep.rs` vary it.
///
/// Everything here is a property of the *camera and the ink*, never of the
/// flock: what the binary decides is in [`Params`] and in `Features`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// Fraction of the frame the flock's robust extent fills.
    pub fill: f64,
    /// Preferred flock centre, in frame fractions.
    pub centre: (f64, f64),
    /// On-screen tilt of the flock's major axis, in degrees — the centre of the
    /// ±17° span sketch lane 3 (§6.4's global-rotation lane) picks within, so
    /// two binaries are not photographed from the identical angle.
    pub tilt_deg: f64,
    /// Streak length as a fraction of the flock's on-screen mean spacing
    /// (§7.2.3 tier 1).
    pub streak_frac: f64,
    /// Stroke half-width as a fraction of the on-screen mean spacing.
    pub width_frac: f64,
    /// Beer–Lambert absorption per unit ink.
    pub absorb: f64,
    /// Perspective strength (0 = orthographic).
    pub perspective: f64,
    /// Ink lightness of the near slab.
    pub ink_near_l: f64,
    /// Ink lightness of the far slab, veiled by haze.
    pub ink_far_l: f64,
    /// Which space the Beer–Lambert slabs are mixed in.
    pub blend: Blend,
    /// The sky.
    pub sky: SkyLook,
    /// Sign the camera's screen axes from the flock's skew (§7.15's authored
    /// rule). `false` is a control.
    pub skew_signed: bool,
    /// Pad the no-clip guard by the streak length. `false` is a control.
    pub pad_streaks: bool,
}

/// The ±17° span lane 3 swings the camera through, in degrees, end to end.
pub const TILT_SPAN_DEG: f64 = 34.0;

/// Which space the depth slabs are mixed in.
///
/// A switch rather than a sentence, because the choice moved a shipped constant
/// and §11.8.1 rule 1 wants the alternative *rendered* rather than described:
/// "revert the mechanism the test defends, watch the test fail, and record the
/// failing numbers where the next reader will see them".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blend {
    /// What ships, and what §7.4.4 specifies for this plate: absorption in
    /// **linear light**, one sRGB encode at the end.
    LinearLight,
    /// The prototype's space: the same α mixed on 0–255 sRGB codes. Rendered
    /// only by the tests and the sweep.
    SrgbCode,
}

impl Look {
    /// What ships (§7.15).
    pub const SHIPPED: Look = Look {
        fill: 0.82,
        centre: (0.47, 0.50),
        tilt_deg: -14.0,
        streak_frac: 0.95,
        width_frac: 0.058,
        absorb: 9.5,
        perspective: 0.70,
        ink_near_l: 0.13,
        ink_far_l: 0.66,
        blend: Blend::LinearLight,
        sky: SkyLook::SHIPPED,
        skew_signed: true,
        pad_streaks: true,
    };

    /// **The prototype's ink**, for the control that measures what the move
    /// into linear light cost and what the raised absorption bought back
    /// (module docs): its two constants *and* its blend space, which is the
    /// combination that was rendered and approved.
    pub const PROTOTYPE_INK: Look = Look {
        absorb: 5.5,
        blend: Blend::SrgbCode,
        ..Look::SHIPPED
    };

    /// The prototype's two ink constants in **this** plate's blend space — the
    /// middle row of the module's table, and the one that says the space
    /// change is what moved the tone rather than the constants.
    pub const PROTOTYPE_INK_IN_LINEAR_LIGHT: Look = Look {
        absorb: 5.5,
        blend: Blend::LinearLight,
        ..Look::SHIPPED
    };

    fn framing(self) -> Framing {
        Framing {
            fill: self.fill,
            centre: self.centre,
            streak: self.streak_frac,
            perspective: self.perspective,
            skew_signed: self.skew_signed,
            pad_streaks: self.pad_streaks,
        }
    }
}

impl Default for Look {
    fn default() -> Self {
        Look::SHIPPED
    }
}

// ---------------------------------------------------------------------------
// The plate
// ---------------------------------------------------------------------------

/// Plate — murmuration (§7.15).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Murmuration;

impl Plate for Murmuration {
    fn id(&self) -> &'static str {
        ID
    }

    fn version(&self) -> u32 {
        PLATE_VERSION
    }

    fn description(&self) -> &'static str {
        DESCRIPTION
    }

    /// `Tier::Code` (§7.1): the plate *is* a construction over functions and
    /// call edges, and with `code.functions` empty there is no flock.
    fn requires(&self) -> Tier {
        Tier::Code
    }

    /// `FurnitureMode::None` (§7.4.5): "a starling photograph does not have a
    /// caption band". `--no-furniture` is a documented no-op, which
    /// `exeviz plates` marks so the no-op is discoverable.
    fn furniture_mode(&self) -> FurnitureMode {
        FurnitureMode::None
    }

    /// `CostClass::Medium` (§7.15).
    fn cost(&self) -> CostClass {
        CostClass::Medium
    }

    fn render(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        render_with(
            features,
            opts,
            &Params::SHIPPED,
            &Look::SHIPPED,
            Draw::Flock,
        )
    }

    /// §11.11.5's ground: **the sky with no birds in it**.
    ///
    /// **Furniture kept**: none, because this plate has none —
    /// `FurnitureMode::None` (§7.4.5), so there is nothing fixed-population to
    /// keep and nothing the flag could suppress. What is left is the whole of
    /// the plate's ground: the three-stop dusk LUT, the seeded glow and the
    /// ±0.5-code dither, all of which are the plate's own paper under §7.2.1
    /// corollary 1's exemption. What is suppressed is every bird, every streak
    /// and therefore every depth slab.
    ///
    /// It shares `sky::Sky::paint` and `sky::Sky::encode` with
    /// [`Plate::render`] — one implementation, so the control cannot drift from
    /// the thing it controls — and differs from it by one argument
    /// (`Draw::Ground`).
    fn ground(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        render_ground(features, opts)
    }
}

/// Whether a render draws the flock or only its ground (§11.11.5).
///
/// One enum rather than two render functions, because two functions is how a
/// control drifts from the thing it controls: the ground is *this* render with
/// the birds suppressed, and the compiler will not let it be anything else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Draw {
    /// The plate.
    Flock,
    /// The ground alone (§11.11.5's blank-ground control).
    Ground,
}

/// Render the plate at arbitrary [`Params`] and [`Look`] — **the sweep
/// surface**, and the reason both types are public.
///
/// §7.15's two named failures are controls this plate ships rather than
/// describes (§11.8.1 rule 1): `w_edge = 0` is "springs off … a smooth sausage
/// of almost uniform density" and [`Separation::Direction`] is "collapses to a
/// point". `Plate::render` is always [`Params::SHIPPED`] and [`Look::SHIPPED`],
/// so nothing about the shipped picture depends on which binary is in front of
/// it (§7.2.2).
///
/// # Errors
/// As [`Plate::render`].
pub fn render_tuned(
    features: &Features,
    opts: &RenderOpts,
    params: &Params,
    look: &Look,
) -> Result<RenderOutput, RenderError> {
    render_with(features, opts, params, look, Draw::Flock)
}

/// **§11.11's blank-ground control**: this plate's sky, with everything the
/// binary decides suppressed.
///
/// The flatness freeze is a per-plate regression value, and on its own it
/// cannot say whether the value describes the *drawing* or the ground it sits
/// on. This is the render that answers it, and the answer is **1 of 4**:
/// measured at 512² on the fast set, this plate's ground reads `M` **0.070**
/// and `F` **100.00** against frozen rows of 0.070/97.82, 0.070/97.90,
/// 0.083/88.30 and 0.070/98.65, so only the sparse fixture's row is
/// distinguished (`F` +11.70) and the other three are satisfied by a sheet with
/// no birds on it.
///
/// **And the row that is distinguished has almost no grip**, which is a worse
/// finding than the score. The ground is the *extremum* of both statistics —
/// nothing can be smoother than a dithered gradient — so on the three
/// undistinguished rows the gate cannot fire under any render at all. On the
/// one live row, measured on every run by the corpus test's `gate grip` table:
/// no motion blur passes (`F` +8.19), every mark at a tenth of its size passes
/// (+9.08), ink ten times paler passes (+4.52), springs off passes (+1.72), and
/// the featureless-blob freeze moves `F` the *wrong* way (−5.97). Only total
/// erasure — this render — fails, at +11.70.
///
/// So the frozen pair on this plate catches near-total erasure and nothing
/// else, §11.11.5 now says so with these numbers, and the plate carries its own
/// instrument instead: `the_ink_freeze_catches_what_the_flatness_pair_sleeps_through`
/// in `murmuration_corpus.rs` freezes **ink coverage and ink depth against this
/// ground**, to ±1% ([`flatness::INK_BAND`](crate::flatness::INK_BAND)), and
/// catches all five.
///
/// Not a plate a user can ask for: it takes the same `Features` and produces
/// the sheet the plate would have printed if the binary had decided nothing.
/// The sky's *glow position* is still seeded from the fingerprint, because the
/// glow is ground: §11.11.5 asks for "everything the binary decides
/// suppressed", and what the binary decides on this plate is the flock.
///
/// # Errors
/// As [`Plate::render`].
pub fn render_ground(features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
    render_with(
        features,
        opts,
        &Params::SHIPPED,
        &Look::SHIPPED,
        Draw::Ground,
    )
}

fn render_with(
    features: &Features,
    opts: &RenderOpts,
    params: &Params,
    look: &Look,
    draw: Draw,
) -> Result<RenderOutput, RenderError> {
    let seeds = PlateSeeds::from_features(ID, features)?;
    let size = opts.size;
    let mut pixmap = Pixmap::new(size, size).ok_or(RenderError::Canvas {
        width: size,
        height: size,
    })?;

    let (width, height) = (size as usize, size as usize);
    let mut image = vec![[0.0f32; 3]; width * height];
    let sky = sky::Sky::new(look.sky, seeds.noise(LAYER_SKY));
    sky.paint(&mut image, width, height);

    let mut caps = CapReport::none();
    if draw == Draw::Flock {
        let swarm = flock::simulate(features, seeds.noise(LAYER_FLOCK), params);
        record_caps(&mut caps, swarm.plan.bound);
        if swarm.n > 0 {
            let view = view::View::fit(&swarm, look.framing(), size, tilt_deg(features, look));
            photo::paint(&mut image, width, height, &swarm, &view, look);
        }
    }

    sky.encode(&image, &mut pixmap, seeds.noise(LAYER_GRAIN));
    Ok(RenderOutput::new(pixmap).with_caps(caps))
}

/// The camera tilt: §7.15's authored ±17° span, centred on the look's own
/// angle and picked within by **sketch lane 3** (§6.4's global-rotation lane),
/// so two binaries are not photographed from the identical angle.
fn tilt_deg(features: &Features, look: &Look) -> f64 {
    look.tilt_deg + TILT_SPAN_DEG * (SketchParams::from_features(features).rotation_turns() - 0.5)
}

/// §7.4.4's `exeviz:caps`, in §12.3's **row order**: birds, then springs.
///
/// Two names and not three. §12.3's third row entry — 14 trail positions — is a
/// **fixed count** rather than a data cap, annotated as such by this PR beside
/// interference's 3,000 emitters and marbling's 2,000 drops, and §7.15's Caps
/// line names exactly these two. A trail report would fire on every render a
/// user can produce ([`TRAIL`] carries the arithmetic), which is the channel
/// §11.8.1 rule 3 calls vacuous from the other direction.
fn record_caps(caps: &mut CapReport, bound: flock::Bound) {
    caps.record_if(bound.birds, CAP_BIRDS);
    caps.record_if(bound.springs, CAP_SPRINGS);
}

// ---------------------------------------------------------------------------
// What the binary decides, without drawing it
// ---------------------------------------------------------------------------

/// What one subject makes of this plate, without rendering it.
///
/// Everything §12.3 asks about — which caps bind, over what population — plus
/// the freeze clock, which is the plate's own most consequential derived
/// number. Cheap: two sorts and no simulation, so a corpus sweep over every
/// fixture at two canvas sizes costs milliseconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Census {
    /// Birds drawn.
    pub birds: usize,
    /// Functions the sidecar carries.
    pub functions: usize,
    /// Springs drawn.
    pub springs: usize,
    /// Function→function edges eligible before the cap.
    pub eligible_springs: usize,
    /// The derived freeze moment, in steps.
    pub steps: u32,
    /// The flock's mean spacing, in world units.
    pub spacing: f64,
    /// Trail positions retained per bird.
    pub trail: usize,
    /// The bird cap bound.
    pub birds_capped: bool,
    /// The spring cap bound.
    pub springs_capped: bool,
    /// Did the flight discard trail positions? **Not a cap report** — the
    /// trail is a fixed count ([`TRAIL`]) — but a fact about the picture: the
    /// streak is drawn from a truncated history on every subject.
    pub trail_truncated: bool,
}

impl Census {
    /// The §12.3 caps this subject binds, in §7.4.4's order.
    #[must_use]
    pub fn caps(&self) -> CapReport {
        let mut caps = CapReport::none();
        record_caps(
            &mut caps,
            flock::Bound {
                birds: self.birds_capped,
                springs: self.springs_capped,
            },
        );
        caps
    }
}

/// Fly a subject and measure the **shape** of the frozen flock, without
/// drawing it (§11.8's spacing invariance, §7.15's two named controls).
///
/// The statistics are geometric and dimensionless — see [`Shape`] — which is
/// §11.8.1 rule 6 taken seriously: the two things this plate is most likely to
/// be wrong about are whether the springs sculpt anything and whether
/// separation holds the flock open, and both are properties of *where the birds
/// are*, not of how they were photographed.
///
/// A hand-edited sidecar whose fingerprint is not 64 hex characters has no
/// layer seed (§6.1); rather than a second error type on a measurement
/// function, it falls back to an unseeded flock, which is the same rules with
/// a different initial condition. `Plate::render` still refuses that input
/// with [`RenderError::MalformedFeatures`], which is where the refusal belongs.
#[must_use]
pub fn shape_of(features: &Features, params: &Params) -> Shape {
    let noise = PlateSeeds::from_features(ID, features).map_or_else(
        |_| LayerNoise::from_u64(0),
        |seeds| seeds.noise(LAYER_FLOCK),
    );
    flock::measure_shape(&flock::simulate(features, noise, params), params)
}

/// Describe what this plate would draw for a subject (§12.3's cap report,
/// answered without a render).
///
/// `opts` is taken and **not read**, which is the point: §12.3 permits a cap to
/// depend on `RenderOpts`, and this plate's does not, so its 512² and 2048²
/// provenance rows agree by construction and it declares no
/// `CAP_SIZE_WITNESSES` entry. `the_cap_report_does_not_depend_on_the_canvas_size`
/// and the corpus's `no_fixture_reports_a_cap_that_varies_with_the_canvas_size`
/// are the two halves that say so.
#[must_use]
pub fn describe(features: &Features, opts: &RenderOpts, params: &Params) -> Census {
    let _ = opts;
    let plan = flock::plan(features, params);
    Census {
        birds: plan.n(),
        functions: features.code.functions.len(),
        springs: plan.springs.len(),
        eligible_springs: plan.eligible_springs,
        steps: plan.steps,
        spacing: plan.spacing,
        trail: params.trail.max(2),
        birds_capped: plan.bound.birds,
        springs_capped: plan.bound.springs,
        trail_truncated: plan.trail_truncated,
    }
}
