//! Plate — **interference** (design §7.6), `PLATE_VERSION` **1**.
//!
//! > Functions as a coherent wave source; the summed field rendered as
//! > caustics.
//!
//! `Tier::Code`, `FurnitureMode::None`, `CostClass::Slow`. Palette provenance
//! **authored** — §7.2.5 listed this plate as *computed* and PR 22 corrects
//! it; see "Palette" below, where the correction is the same argument PR 18
//! made about murmuration's dusk sky.
//!
//! # The one decision the plate turns on
//!
//! **Emitters are address samples, not functions** ([`source`]). The virtual
//! address range is sampled uniformly at [`source::EMITTERS`] = 3,000 points,
//! each sample inherits the properties of the function owning that address,
//! and samples in the gaps are dropped.
//!
//! **The argument for it is stability, and the measurement is over the
//! population rather than over a subject.** One emitter per function makes the
//! array's density the *subject's*: across the ten committed fixtures the
//! per-function spacing runs **2.7891 to 134.2285 wavelengths, a factor of
//! 48.1**, and across the three dogfood binaries **0.2895 to 3.5987** — so
//! §7.6's "tens of wavelengths apart" is true of 9 of the 10 fixtures and of
//! none of the three subjects the plate is quoted on, and it is the *range*
//! that is the finding. Uniform address sampling is what removes it: the
//! plate's own spacing sits inside **0.2987–0.6927 λ** on every committed
//! fixture and **0.3366–0.4329** on the three dogfood subjects, keeping
//! 2,949 / 2,403 / 2,629 of the 3,000 on `ls`, `kernel32.dll` and `bat`. A
//! *continuous* source curve on every input, and only a continuous wavefront
//! can fold.
//!
//! # The three modules
//!
//! | module | what it owns |
//! |---|---|
//! | [`source`] | address sampling, the three low-passed signals, the placement law |
//! | [`field`] | the complex sum, the trig table, the tiling and the row bands |
//! | [`tone`] | the pivot, the compression chain, the three transfer curves, the nodal lines |
//!
//! # What is different from the prototype, and why
//!
//! Where §7.6 and `archive/proto-interference` disagree, §7.6 wins. All four
//! departures are reachable as [`Port`] switches, so the comparison is
//! re-measured on every run rather than remembered (§11.8.1 rule 4).
//!
//! | | prototype | here | why |
//! |---|---|---|---|
//! | curve shape | `bytes.entropy` at the owning **function's entry** offset — a staircase with a step per function | **at the sample's own offset**, continuous along the axis | §7.6's quantity table: "`bytes.entropy` at the **sample's** file offset". A staircase is a sequence of hard edges, and §7.2.1 corollary 2 calls a hard edge in a coherent process a defect |
//! | amplitude bound | the normalised signal clamped at ±2.5 RMS, i.e. **±87.5%** about unity | **±35%**, the signal clamped at ±1 | §7.6: "hard-bounded to ±35% about unity" |
//! | radial wobble | two terms — the 6% signal at 0.50 and a 0.15% signal at 0.02 | **one**, §7.6's `r = R·(1 + w·tanh(s(t)/1.6)·1.6)` | §7.6's placement law has one term, and its prototype-debt list keeps five knobs of which the fine wobble is not one |
//! | colour | the ramp interpolated in **sRGB-coded** values, the vignette multiplying the coded colour, the lace mixed toward white in coded values | **linear light throughout**, with one sRGB encode at the end through [`SrgbEncoder`](crate::field::light::SrgbEncoder); the vignette is an exposure falloff on `t` and the lace is a gain on `t` | §7.4.4 names this plate as one whose "shading is specified in linear light with one sRGB encode at the end", and §7.2.6 puts the encode LUT in the foundation |
//! | placement laws | seven (`Spiral`, `Ring`, `Radial`, `Phyllo`, `Lobes`, `Cloud`, `Circle`) | **one** | §7.6: "the six dead placement laws … are deleted rather than shipped as dead code" |
//! | tone knobs | `Tone::HistEq`, the local/glow pair and its box blur, `depth`/`zspread`, `focus`, `walk`, `spin`, `reference`, `phase_tint`, `lift`, `gamma`, `jitter`, `drift`, `turns` | **deleted** | same list; `lift`, `gamma`, `jitter`, `drift` and `turns` were at their identity values in the prototype's own defaults |
//! | chromatic dispersion | three detuned wavenumbers, implemented and off, at 3× the field buffer | **deleted** | §7.6 lists it with histogram equalisation and the local contrast as tried-and-off; keeping it would ship a 100 MiB buffer at 2048² to hold two channels of zeros |
//! | ~fifty `params.rs` knobs | public and settable from an example driver | **constants**, plus [`Port`] and [`Shape`] as named controls | §7.6's prototype-debt paragraph |
//! | trig table | 16,384 entries, private | the same, in [`field::Trig`], with its error measured against `libm` | — |
//! | pivot | a private 4,096-bin log histogram | [`crate::tone::pivot::LogHistogram`] | §7.2.6: this module is where §7.6's tone chain was "first solved", and PR 13 extracted it. **This plate is its first consumer** |
//! | compression | private `asinh`/`pow`/`1 − exp` | [`crate::tone`]'s `asinh`, `gamma` and `shoulder` | §7.2.6 again |
//! | threading | `std::thread::scope`, 6 hard-coded threads | the same, as [`field::BANDS`], with §11.8.1 rule 7's partition test | §7.6 says "rayon over index-partitioned bands"; `exeviz-render` has no rayon dependency (§2.3 gives it to `exeviz-core` alone) and marbling set the precedent with `std::thread::scope`. §7.6 is corrected in this PR |
//! | `Plate::ground` | — | the Bessel bullseye (§11.11.5) |
//! | trait surface | `id`/`version`/`description`/`render → Pixmap` | plus `requires`/`furniture_mode`/`cost`, `render → RenderOutput`, `ground` | §7.1 as it stands after PRs 13–21 |
//!
//! ## The reconstruction, and what it says (§11.8.1 rule 4)
//!
//! Hold all four at the prototype's values ([`Port::PROTOTYPE`]), run the
//! shipped geometry over them, and measure §11.11.2's published row:
//!
//! | subject | reconstruction, 2048² | §11.11.2's prototype row |
//! |---|---|---|
//! | `ls` | **26.205 / 2.69** | 25.82 / 2.9 |
//! | `kernel32` | **24.869 / 4.15** | 24.76 / 4.4 |
//! | `bat` | **23.900 / 3.59** | 25.66 / 2.3 |
//!
//! `M` within +1.5%, +0.4% and −6.9%; `F` within 0.25, 0.25 and 1.29 points.
//! The port is faithful, and the departures below are therefore departures
//! rather than drift. Reproduce with
//! `cargo run --release --example interference_sweep`.
//!
//! **`bat`'s residual is the largest on both statistics and in the same
//! direction — the reconstruction is slightly flatter than the published row —
//! and it is unexplained.** What can be said is what the switch set *cannot*
//! hold, since [`Port`] restores four **parameters** and not the foundation:
//! the pivot is `tone::pivot`'s `f64` histogram where the prototype's was
//! `f32`, the compression is `tone`'s shared `asinh`/`gamma`/`shoulder`, and
//! the encode is `field::light`'s 65,536-entry LUT where the prototype
//! quantised a coded value directly — three numerics that move every pixel a
//! little and none of which a switch can put back. §11.11.2's row is also a
//! single measurement of a render this tree cannot re-derive. One candidate
//! was checked and points the wrong way: the entropy departure might have been
//! expected to matter least on the subject with more functions than samples,
//! but at 512² it moves `bat`'s `M` by −10.1% against `ls`'s −1.3%, so
//! "the reconstruction is least prototype-like on `bat`" is not the
//! explanation.
//!
//! # Flatness, and §11.11.2's proximity clause
//!
//! §11.11.2's prototype row is **25.82 / 2.9**, **24.76 / 4.4** and **25.66 /
//! 2.3**. Measured on this port's shipped 2048² renders, §11.11.1's metric
//! throughout:
//!
//! | subject | shipped `M` / `F` | §11.11.2's prototype row | this plate's ground |
//! |---|---|---|---|
//! | `ls` | **29.462** / 14.85 | 25.82 / 2.9 | 6.817 / 31.30 |
//! | `kernel32` | **23.915** / 17.23 | 24.76 / 4.4 | 6.817 / 31.30 |
//! | `bat` | **28.631** / 17.67 | 25.66 / 2.3 | 6.817 / 31.30 |
//!
//! **`M` is within ±15% and `F` is up by 11.95 to 15.37 points**, so the
//! second half of §11.11.2's clause applies and this plate owes an
//! explanation. It is one departure, and it is measured: at 512² on `ls`
//! (shipped `M` 12.863 / `F` 29.41), restoring the prototype's value one at a
//! time gives
//!
//! | departure restored to the prototype's value | `M` | `F` |
//! |---|---|---|
//! | the **coded colour path** | 14.916 (**+16.0%**) | 21.46 (**−7.95**) |
//! | the second, finer wobble | 14.281 (+11.0%) | 28.80 (−0.61) |
//! | the amplitude bound at ±87.5% | 11.667 (−9.3%) | 31.47 (+2.06) |
//! | entropy at the function entry | 12.692 (−1.3%) | 27.78 (−1.63) |
//! | all four (the prototype) | 14.800 (+15.1%) | 20.22 (**−9.19**) |
//!
//! So the `F` gap is the **colour space**, and it is §7.4.4's and §7.2.6's
//! change rather than a re-tune: interpolating the transfer curves in linear
//! light lifts the midtones of a ramp whose anchors are display colours, so
//! fewer 16-pixel blocks come back under σ 4. The other three departures move
//! `F` by under two points each and cancel to −0.18. Nothing here is a knob
//! that was turned to make a picture look better; the whole of it is the
//! foundation's colour pipeline.
//!
//! # `Plate::ground`, and the ground this plate rejected
//!
//! The ground is the **Bessel bullseye** — 3,000 equal, in-phase emitters on a
//! perfect circle at [`source::K_GROUND`] — and it is a *constant image*: no
//! field it reads survives the suppression, which is the strongest form of
//! "the binary decided nothing" and is why the table above shows one pair for
//! all three subjects. See [`Interference::ground`] for the full keep/suppress
//! list.
//!
//! **The verdict is 1 of 4**, and the other three are reported rather than
//! hidden (`interference_corpus`'s
//! `the_freeze_is_not_satisfied_by_this_plates_own_ground`):
//!
//! | fixture | plate `M` / `F` | ground `M` / `F` | verdict |
//! |---|---|---|---|
//! | `elf64-x86_64-dyn.elf` | 1.555 / 66.54 | 4.049 / 49.79 | neither half |
//! | `elf64-x86_64-codegen.elf` | 1.921 / 59.99 | 4.049 / 49.79 | neither half |
//! | `elf64-x86_64-sparse.elf` | 15.495 / 29.32 | 4.049 / 49.79 | **both** (`M` −73.87%, `F` +20.47) |
//! | `pe64-x86_64.exe` | 4.427 / 48.32 | 4.049 / 49.79 | neither half |
//!
//! **Why**, measured rather than asserted — and the first version of this
//! paragraph got it wrong in three ways, so here are the numbers. The four
//! fixtures are a 3,584-byte **PE** and three ELFs of 4,200, 4,560 and 26,184
//! bytes, and what decides the picture is **how many 256-byte entropy windows
//! the sampled address span touches**, because that is the undulation count
//! `n` in §7.6's `R·e·n²`:
//!
//! | fixture | functions | windows touched | radius excursion | plate `M` |
//! |---|---|---|---|---|
//! | `pe64-x86_64.exe` | 4 | **1** | **0.0000** | 4.427 |
//! | `elf64-x86_64-dyn.elf` | 6 | 2 | 0.6161 | 1.555 |
//! | `elf64-x86_64-codegen.elf` | 11 | 2 | 0.6152 | 1.921 |
//! | `elf64-x86_64-sparse.elf` | 312 | **40** | 0.7113 | 15.495 |
//!
//! Only the **PE** has no shape signal at all: one window, a radius that never
//! leaves 0.6600 of the half-canvas, so the plate draws the ground's own
//! circle with holes in it and measures 4.427 against the ground's 4.049. The
//! two small ELFs *do* wobble — 0.62 of the half-canvas, comparable to the
//! sparse fixture's 0.71 — but over **one** undulation, which deforms the
//! bullseye's concentric rings without folding them into a web: the
//! caustic's spread goes as `n²` and `n` here is 1. That destroys structure
//! without replacing it, which is why those two rows sit *below* the ground.
//! The sparse fixture's 40 windows are what the plate is for. It is
//! cartography's position (§11.11.5) reached from the other direction, and the
//! one live row is also §11.3's stated primary input for this gate.
//!
//! **The ground this plate rejected** is the physically prior object: the
//! unexposed frame, no emitters at all ([`render_dark`]). It measures `M`
//! 0.000 / `F` 100.00 — the extremum of both statistics — so *every* render
//! trips it, including one that had stopped reading the binary and was drawing
//! the bullseye. An emptier ground is an easier verdict and therefore a weaker
//! claim (§11.11.5's own point about cartography's furniture), and the
//! rejection is a number rather than a preference:
//! `the_ground_this_plate_rejected_is_the_weaker_control` re-measures it.
//!
//! # The ink pair, and why sediment's third class does **not** apply here
//!
//! §11.11.5's third class of limitation is about the *instrument*: `ink%` and
//! `depth` are differences of Rec.709 luminance, and sediment's palette is
//! computed in chroma, so a colour-side regression is one the pair is built
//! not to see. **This plate is not in that class, and the reason is a
//! measurement rather than an assumption**: its three transfer curves are
//! monotone in luminance over the whole of `t`
//! (`the_transfer_curves_are_monotone_in_luminance`, which asserts it at
//! 1,001 points), so a change to this picture *is* a change to its luminance.
//!
//! What the pair catches, with the flatness gate beside it, is in
//! `interference_corpus`'s `the_ink_pair_has_grip_on_this_plate`: five of the
//! six regressions fail it 4 of 4 while the gate stays green on all but the PE
//! row.
//!
//! # Cost
//!
//! `CostClass::Slow` (§7.1: ≤ 120 s at 2048²). `O(pixels × emitters)` is the
//! only super-linear-in-pixels term in the twelve (§12.2): at 2048² on `ls` it
//! is 2,949 emitters × 4,194,304 pixels = **12.37 G inner iterations**, and
//! §7.6's "12.6 G" is the same figure at the full 3,000.
//!
//! Measured on this port, the field sum alone at 2048² on `ls`, release build:
//! **79.296 s in one band and 13.498 s in six — a 5.87× speedup, 98% parallel
//! efficiency**. §12.1 says this plate "parallelises over bands but is already
//! bandwidth-bound" and quotes 27.6 s against ~26.8 s extrapolated
//! single-threaded; that is not what the shipped loop does, and PR 22 corrects
//! it. The loop is compute-bound: 1,024 pixels of a 32×32 tile share one
//! emitter's registers and the whole tile accumulator is 8 KiB.
//!
//! # Palette
//!
//! **Authored**, and §7.2.5's list is corrected in this PR. What the plate
//! computes is the *tone* — a 99.9th-percentile pivot taken from the render's
//! own 4,096-bin log-magnitude histogram, so the exposure self-tunes per
//! binary with no per-binary constant. What decides a *colour* is seven
//! chosen anchors read as three piecewise-linear transfer curves, which is a
//! fixed gradient identical on every binary, and the only thing the binary
//! decides is where a pixel lands on it. That is word for word the argument
//! PR 18 applied to murmuration's dusk sky — "three chosen Oklch stops read
//! through a 512-entry LUT is a fixed gradient, identical on every binary, and
//! the only thing the fingerprint decides about it is where the glow sits" —
//! and it reaches the same answer here. Sediment is the plate §7.2.5's
//! *computed* is about: there is no colour constant in its module tree at all,
//! only a spectrum and the CIE observer.
//!
//! Reclassifying the palette puts it under §7.4.2's gamut sweep — "every
//! anchor of every family and every authored palette in `plates/*/` stays
//! inside sRGB at all 25 hue nudges lane 1 can produce and at the chroma
//! perturbation's bound" — and it is **satisfied by construction, which
//! `the_transfer_curves_are_monotone_in_luminance` now says rather than leaves
//! implied**: the anchors are display sRGB triples inside `[0, 1]`, asserted
//! at 1,001 points on both readings of them, and the 25 nudges cannot reach
//! them because [`tone::Ramp::new`] takes no arguments — this plate reads no
//! sketch lane, builds no `PlateSeeds` and draws no `LayerNoise`.
//!
//! # Seeds
//!
//! **None.** §7.6: "the shipped parameters use no RNG at all", and this module
//! constructs no [`LayerNoise`](crate::seed::LayerNoise) and no
//! [`PlateSeeds`](crate::seed::PlateSeeds) on any path. The consequence is
//! §11.8.1 rule 6's third question answered by construction:
//! `a_featureless_input_draws_the_grounds_own_circle` shows that a file whose
//! entropy curve is one value everywhere draws a perfect circle, so every
//! undulation in a real render is the bytes at those addresses and not the
//! plate's own noise (§7.2.1 corollary 1).

pub mod field;
pub mod source;
pub mod tone;

#[cfg(test)]
mod tests;

use exeviz_core::features::Features;
use tiny_skia::Pixmap;

use crate::plate::{
    CapReport, CostClass, FurnitureMode, Plate, RenderError, RenderOpts, RenderOutput, Tier,
};

use source::{Shape, Source};

/// This plate's `PLATE_VERSION` (§2.5, §14.3).
pub const PLATE_VERSION: u32 = 1;

/// `Plate::id` — also the plate half of every layer-seed context (§6.1),
/// though this plate draws no seed at all.
pub const ID: &str = "interference";

/// `Plate::description`, as `exeviz plates` prints it.
///
/// §7.2.4 asks whether the plate is a *map* or a *summary*; §7.6's Bandwidth
/// line says **a summary, and honestly a narrow one** — three signals, all
/// heavily low-passed before they reach the field — so the line says so in the
/// same words.
pub const DESCRIPTION: &str =
    "Interference: the address range sampled as a coherent wave source and its summed field \
     rendered as caustics (summary: three low-passed signals — entropy shape, modal instruction \
     length, call-graph in-degree)";

/// **Everything this port changed against `archive/proto-interference`, as a
/// switch** — §11.8.1 rule 4's parameter-reconstruction surface.
///
/// > Hold *every* parameter at the prototype's value — including the ones the
/// > design deliberately changed — run the shipped geometry over them, and
/// > assert the prototype's published figures.
///
/// [`Plate::render`] is always [`Port::SHIPPED`], so nothing about the shipped
/// picture depends on which binary is in front of it (§7.2.2). The four fields
/// are the four places §7.6 or §7.2.6 forced a change, kept as a render rather
/// than as a sentence so the comparison is re-measured on every run rather
/// than remembered.
///
/// **Two checks, and only one of them is in CI.**
/// `interference_corpus`'s `the_prototypes_parameters_reconstruct_a_different_plate`
/// runs on a committed fixture at 512² and asserts the *attribution* — that
/// the reconstruction is not the shipped plate, and which of the four
/// departures dominates. Asserting §11.11.2's **published figures** needs
/// `/usr/bin/ls`, `kernel32.dll` and `bat` at 2048², which the corpus does not
/// carry and §11.11.6 prices at three 2048² renders per plate per run; that
/// measurement is in this module's documentation, reproduced by
/// `cargo run --release --example interference_sweep`.
///
/// One thing the prototype did that is *not* a switch here: it renormalised
/// the emitter amplitudes so their mean was exactly 1. The exposure pivot is a
/// percentile of the render's own log-magnitude histogram, so a global scale
/// on every amplitude moves the pivot by the same factor and cancels — to
/// within one of 4,096 log bins, which is 0.34% of exposure.
/// `a_global_amplitude_scale_cancels_in_the_pivot` measures that rather than
/// assuming it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Port {
    /// Read the entropy curve at the **function's entry** offset rather than
    /// at the sample's own (§7.6's quantity table says the sample's).
    pub entropy_at_function_entry: bool,
    /// Clamp the normalised amplitude signal at ±[`source::PROTO_AMP_CLAMP`]
    /// rather than at ±1, i.e. bound the amplitude to ±87.5% rather than
    /// §7.6's ±35%.
    pub wide_amplitude: bool,
    /// Add the prototype's second, finer radial wobble; §7.6's placement law
    /// has one term.
    pub fine_wobble: bool,
    /// Interpolate the transfer curves and apply the vignette in **sRGB-coded**
    /// values, as the prototype did, rather than in linear light with one
    /// encode at the end (§7.4.4).
    pub coded_colour: bool,
}

impl Default for Port {
    fn default() -> Self {
        Port::SHIPPED
    }
}

impl Port {
    /// What [`Plate::render`] draws: §7.6 and §7.2.6 throughout.
    pub const SHIPPED: Port = Port {
        entropy_at_function_entry: false,
        wide_amplitude: false,
        fine_wobble: false,
        coded_colour: false,
    };

    /// `archive/proto-interference`'s values for all four.
    pub const PROTOTYPE: Port = Port {
        entropy_at_function_entry: true,
        wide_amplitude: true,
        fine_wobble: true,
        coded_colour: true,
    };

    /// The clamp on the normalised amplitude signal this port applies.
    #[must_use]
    pub fn amp_limit(self) -> f64 {
        if self.wide_amplitude {
            source::PROTO_AMP_CLAMP
        } else {
            1.0
        }
    }

    /// The amplitude bound about unity this port produces, as a fraction.
    #[must_use]
    pub fn amplitude_bound(self) -> f64 {
        source::AMP_BOUND * self.amp_limit()
    }
}

/// Plate — interference (§7.6).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Interference;

impl Plate for Interference {
    fn id(&self) -> &'static str {
        ID
    }

    fn version(&self) -> u32 {
        PLATE_VERSION
    }

    fn description(&self) -> &'static str {
        DESCRIPTION
    }

    /// `Tier::Code` (§7.1): the source curve *is* the address range of the
    /// function set, and with `code.functions` empty there is no curve, no
    /// wavefront and no caustic — only an unexposed frame. §7.1 rules that
    /// declining is more honest than drawing one.
    fn requires(&self) -> Tier {
        Tier::Code
    }

    /// `FurnitureMode::None` (§7.4.5): a full-bleed object. `--no-furniture`
    /// is a documented no-op, which `exeviz plates` marks so the no-op is
    /// discoverable.
    fn furniture_mode(&self) -> FurnitureMode {
        FurnitureMode::None
    }

    /// `CostClass::Slow`: `O(pixels × emitters)` is the only
    /// super-linear-in-pixels term in the twelve (§12.2) — 12.37 G inner
    /// iterations at 2048² on `ls`, against §7.6's 12.6 G at the full 3,000.
    ///
    /// Measured end to end (`exeviz render --size 2048`, release, six bands):
    /// **22.9 s** for `ls`, **19.2 s** for `kernel32` and **20.9 s** for
    /// `bat`, at a peak RSS of **86.2–88.9 MiB** against §12.1's 457 MiB
    /// allowance. **The class stays `Slow` rather than moving to `Medium`**,
    /// for sediment's reason and one more: those numbers are on PR 22's
    /// machine rather than §12.1's documented reference hardware — the same
    /// field sum in *one* band is 79.3 s — the golden harness renders in
    /// `[profile.test]`, and §11.3's golden split already counts this plate as
    /// one of the three `Slow` ones.
    fn cost(&self) -> CostClass {
        CostClass::Slow
    }

    fn render(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        render_wavefront(features, opts, Shape::Subject, field::BANDS, Port::SHIPPED)
    }

    /// §11.11.5's ground: **the Bessel bullseye** — the same 3,000 emitters on
    /// a perfect circle, all at one wavenumber and one amplitude.
    ///
    /// **Suppressed**, because the binary decides it: the radial wobble (the
    /// entropy profile, which §7.6 calls "the shape of that loop"), the
    /// per-emitter wavenumber (modal instruction length), the per-emitter
    /// amplitude (call-graph in-degree), and the holes — the gaps between
    /// functions, which are the only thing that makes the ring anything but
    /// continuous.
    ///
    /// **Kept**, because it is the material rather than the drawing: the
    /// emitter count itself (fixed by the plate, §12.3), the placement radius
    /// and the closed-loop composition (§7.6's Authored list: "the centred
    /// form on black; one framing for every binary"), the cardioid
    /// directivity, the whole tone chain and the three transfer curves, the
    /// nodal lines and the vignette.
    ///
    /// So the ground is exactly what §7.6 says a circle gives: "for a perfect
    /// circle that envelope collapses to a Bessel bullseye, and for a wobbled
    /// circle it opens into a web of folds and cusps filling the interior".
    /// It is the plate with the *binary* taken out and none of the physics.
    ///
    /// The wavenumber it uses is [`source::K_GROUND`], the midpoint of §7.6's
    /// band — the one value in the range that no subject chose.
    ///
    /// **The other candidate was measured and rejected.** The physically prior
    /// object is the unexposed frame — no emitters at all
    /// ([`render_dark`], [`Shape::Dark`]) — and it is the *weaker* control for
    /// the reason §11.11.5 gives about cartography's furniture: an emptier
    /// ground is easier to distinguish, so a verdict against it claims less.
    /// The numbers are in `interference_corpus`'s
    /// `the_ground_this_plate_rejected_is_the_weaker_control`.
    ///
    /// `FurnitureMode::None`, so there is no furniture to keep or suppress.
    ///
    /// One builder — [`render_wavefront`] with [`Shape::Ground`] — so the
    /// control cannot drift from the thing it controls: the two renders differ
    /// by one argument, and that argument's whole effect is whether the source
    /// curve reads `Features`.
    fn ground(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        render_wavefront(features, opts, Shape::Ground, field::BANDS, Port::SHIPPED)
    }
}

/// **§11.11.5's blank-ground control**, as a free function.
///
/// See [`Interference::ground`] for exactly what it keeps.
///
/// # Errors
/// As [`Plate::render`].
pub fn render_ground(features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
    render_wavefront(features, opts, Shape::Ground, field::BANDS, Port::SHIPPED)
}

/// **The ground this plate rejected**: the unexposed frame, no emitters at
/// all.
///
/// Kept because rejecting it was a measurement — see [`Interference::ground`]
/// — and a measurement that cannot be re-run is a stale citation (§11.8.1
/// rule 1).
///
/// # Errors
/// As [`Plate::render`].
pub fn render_dark(features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
    render_wavefront(features, opts, Shape::Dark, field::BANDS, Port::SHIPPED)
}

/// Render at an arbitrary row-band count — §11.8.1 rule 7's control surface.
///
/// `bands` is a scheduling parameter and cannot change a pixel; [`field`]'s
/// module documentation says why and
/// `the_split_across_row_bands_cannot_change_a_pixel` proves it.
///
/// # Errors
/// As [`Plate::render`].
pub fn render_with_bands(
    features: &Features,
    opts: &RenderOpts,
    bands: usize,
) -> Result<RenderOutput, RenderError> {
    render_wavefront(features, opts, Shape::Subject, bands, Port::SHIPPED)
}

/// Render the plate under an arbitrary [`Port`] — §11.8.1 rule 4's
/// reconstruction surface.
///
/// # Errors
/// As [`Plate::render`].
pub fn render_ported(
    features: &Features,
    opts: &RenderOpts,
    port: Port,
) -> Result<RenderOutput, RenderError> {
    render_wavefront(features, opts, Shape::Subject, field::BANDS, port)
}

/// The one builder every render in this plate goes through.
///
/// # Errors
/// [`RenderError::Canvas`] when the pixmap cannot be allocated.
pub fn render_wavefront(
    features: &Features,
    opts: &RenderOpts,
    shape: Shape,
    bands: usize,
    port: Port,
) -> Result<RenderOutput, RenderError> {
    let size = opts.size;
    let mut pixmap = Pixmap::new(size, size).ok_or(RenderError::Canvas {
        width: size,
        height: size,
    })?;
    let built = source::build_with(features, size, shape, port);
    let field = field::sum(size, &built.emitters, bands);
    let rgba = tone::shade_with(&field, port);
    // Alpha is 255 everywhere, so premultiplied and straight agree and the
    // buffer moves across wholesale (§7.4.4 permits writing RGB bytes straight
    // into the pixmap, and names this plate).
    pixmap.data_mut().copy_from_slice(&rgba);
    // §12.3: 3,000 emitters is "uniform VA sampling (fixed count, not a cap on
    // data)", so there is no cap to bind and nothing to report — on any input,
    // at any canvas size. `interference_corpus`'s
    // `the_sampling_count_is_fixed_and_nothing_is_reported` is what makes that
    // a measurement rather than an assertion (§11.8.1 rule 3).
    Ok(RenderOutput::new(pixmap).with_caps(CapReport::none()))
}

/// Everything §12.3 and §7.6 ask about one subject's source, without
/// rasterising a pixel.
///
/// This is the shape every sweep and most tests use, because the per-pixel sum
/// is `O(pixels × emitters)` and the geometry is not.
#[derive(Debug, Clone)]
pub struct Census {
    /// Samples offered — always [`source::EMITTERS`].
    pub offered: usize,
    /// Samples that landed inside a function.
    pub kept: usize,
    /// Functions in the code tier.
    pub functions: usize,
    /// The virtual address span that was sampled, in bytes.
    pub va_span: u64,
    /// Mean spacing between neighbouring emitters, in reference pixels.
    pub spacing_px: f64,
    /// Mean wavelength, in reference pixels.
    pub wavelength_px: f64,
    /// Spacing in wavelengths — §7.6's continuity criterion.
    pub spacing_in_wavelengths: f64,
    /// Least and greatest emitter amplitude.
    pub amp_range: (f64, f64),
    /// Least and greatest wavenumber, in radians per reference pixel.
    pub k_range: (f64, f64),
    /// Least and greatest emitter radius, as a fraction of the half-canvas.
    pub radius_range: (f64, f64),
}

impl Census {
    /// The fraction of the offered samples that survived the gap test.
    #[must_use]
    pub fn coverage(&self) -> f64 {
        if self.offered == 0 {
            return 0.0;
        }
        #[allow(clippy::cast_precision_loss)]
        let fraction = (self.kept as f64) / (self.offered as f64);
        fraction
    }
}

/// Measure one subject's source curve at the reference canvas.
#[must_use]
pub fn describe(features: &Features) -> Census {
    describe_at(features, crate::plate::REFERENCE_SIZE, Shape::Subject)
}

/// Measure one subject's source curve at a given canvas and shape.
#[must_use]
pub fn describe_at(features: &Features, size: u32, shape: Shape) -> Census {
    let built = source::build(features, size, shape);
    census_of(&built, features.code.functions.len(), size)
}

/// The census of an already-built source.
#[must_use]
pub fn census_of(built: &Source, functions: usize, size: u32) -> Census {
    let scale = f64::from(size) / f64::from(crate::plate::REFERENCE_SIZE);
    let half = f64::from(size) / 2.0;
    let mut amp = (f64::INFINITY, f64::NEG_INFINITY);
    let mut k = (f64::INFINITY, f64::NEG_INFINITY);
    let mut radius = (f64::INFINITY, f64::NEG_INFINITY);
    for emitter in &built.emitters {
        amp.0 = amp.0.min(f64::from(emitter.amp));
        amp.1 = amp.1.max(f64::from(emitter.amp));
        // Back to reference units, which is how §7.6 quotes the band.
        k.0 = k.0.min(f64::from(emitter.k) * scale);
        k.1 = k.1.max(f64::from(emitter.k) * scale);
        let (dx, dy) = (f64::from(emitter.x) - half, f64::from(emitter.y) - half);
        let r = libm::sqrt(dx * dx + dy * dy) / half;
        radius.0 = radius.0.min(r);
        radius.1 = radius.1.max(r);
    }
    let empty = built.emitters.is_empty();
    Census {
        offered: source::EMITTERS,
        kept: built.kept,
        functions,
        va_span: built.va_span,
        spacing_px: built.spacing_px,
        wavelength_px: built.wavelength_px,
        spacing_in_wavelengths: built.spacing_in_wavelengths(),
        amp_range: if empty { (0.0, 0.0) } else { amp },
        k_range: if empty { (0.0, 0.0) } else { k },
        radius_range: if empty { (0.0, 0.0) } else { radius },
    }
}
