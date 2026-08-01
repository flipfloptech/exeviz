//! Plate — **loom** (design §7.9), `PLATE_VERSION` **1**.
//!
//! > The program as woven cloth: a real weaving draft, rendered as thread.
//!
//! `Tier::Code`, `FurnitureMode::None`, `CostClass::Fast`. Ground: undyed
//! plain-woven cloth off the same loom; palette provenance **authored**
//! (§7.2.5).
//!
//! # The construction, in order
//!
//! 1. **The draft** ([`draft::build`]): §7.9's four things — threading,
//!    treadling, tie-up and sett — each row of the table from its own
//!    `Features` field. This is also where the two §12.3 caps are decided.
//! 2. **The binding** ([`draft::Draft::over`]): warp end `i` is on top at pick
//!    `j` exactly when `tieup[threading[i]][treadling[j]]`.
//! 3. **The cloth** ([`weave::Weaver`]): a 3×3 supersampled per-pixel shader
//!    over a height field, in linear light, with one sRGB encode at the end.
//!    Nothing fills a rectangle.
//!
//! # What this plate is, structurally
//!
//! **Overshot**, the weave of American coverlets: every pattern pick is bound
//! by a plain-weave *tabby* pick in undyed ground yarn, which is why the cloth
//! has both a bold figure and a fine ground. The tie-up is a **block** tie-up —
//! each treadle lifts a contiguous run of half the shafts — and the threading
//! is heddled in pairs `b, b+1, b, b+1`, so a whole block of warp lifts
//! together and the pattern weft floats across it as one mark.
//!
//! The three normative numbers (`rise = shafts/2`, advance = ±1 and coprime,
//! blocks stepping one shaft at a time), the two load-bearing rows (the
//! treadling log-ratio, the entropy quantile) and the one trap (repairing short
//! runs is a fixpoint) all live in [`draft`], each with the wrong answer
//! reachable as a rendered control through [`draft::Rules`].
//!
//! # What is different from the prototype, and why
//!
//! Where §7.9 and `archive/proto-loom` disagree, §7.9 wins. Where the
//! *foundation* and the prototype disagree, the foundation wins — that is what
//! re-proofing is (§7.2.6).
//!
//! | | prototype | here | why |
//! |---|---|---|---|
//! | picks per block | `3·√(Σ√(instr+4) / mean)` — the **grouping** weight | `2.6·√(Σ instr_count / mean)` | §7.9's row is "Σ `instr_count` of the group's functions", and the prototype spent the grouping weight twice |
//! | motif span (weft) | **absent**: one treadle per group, no motif, `cyclomatic` never read | `walk_motif` over the group sequence, span from mean `cyclomatic` | §7.9's row. Held per group, not per pick — the prototype's own note says a motif walked per *pick* changes treadle every pick and collapses the figure to vertical stripes |
//! | stepping | only the entropy half of the threading is stepped; a structural zone could jump several shafts | the whole zone sequence is stepped, structural blocks included | §7.9: "**block sequences** step toward their data targets one shaft at a time" — the prototype let tartan in by the back door |
//! | caps | none: no `CapReport`, and the weft was unbounded (measured 542–560 entries where §12.3 permits 510) | `loom_ends`, `loom_picks`, both reported | §12.3, which PR 14c gave a channel |
//! | colour | a private `Rgb`, sRGB transfer and 65,536-entry LUT in `dye.rs` | [`crate::field::light`] | §7.2.6 moved them into the foundation and names loom as where they came from; this plate is `light`'s first consumer |
//! | luminance | `Rgb::luma` spelled `0.2126` in the plate | [`crate::field::light::Rgb::luma`] | `scripts/lint-wall.sh` check 7 (§11.11.1) |
//! | `Plate::ground` | — | undyed plain-woven cloth, same loom | §11.11.5 |
//! | trait surface | `id`/`version`/`description`/`render → Pixmap` | plus `requires`/`furniture_mode`/`cost`, `render → RenderOutput` | §7.1 as it stands after PRs 13–14c |
//!
//! Nothing else moved. Every constant §7.9 quotes — the 210–330 sett, the
//! 4/6/8 shaft ladder at 2.5%, the ±1 advance, `rise = shafts/2`, the 60/28/12
//! dye bands, the 3×3 supersample, the 0.82 flattening, the 20th-power
//! specular, the ±21% width, ≤ 1.2 px drift, 7–29% slub at 25–100 px, 6–15 px
//! ply twist, ±12% skein tone, 5% hue drift, one fault per warning — is
//! shipped at the value §7.9 gives it.
//!
//! # Flatness, and what `M` is reading here (§11.11.2's proximity clause)
//!
//! §11.11.2's prototype row is **40.56 / 0.0**, **50.67 / 0.0** and
//! **49.06 / 0.0** on `ls`, `kernel32` and `bat`. Measured on this port's
//! shipped 2048² renders, §11.11.1's metric throughout:
//!
//! | subject | shipped `M` / `F` | §11.11.2's prototype row | this plate's ground |
//! |---|---|---|---|
//! | `ls` | **40.737** / 0.00 | 40.56 / 0.0 | 31.994 / 0.00 |
//! | `kernel32` | **51.309** / 0.00 | 50.67 / 0.0 | 33.897 / 0.00 |
//! | `bat` | **48.605** / 0.00 | 49.06 / 0.0 | 33.314 / 0.00 |
//!
//! Within **+0.4%, +1.3% and −0.9%** of the prototype on `M`, and `F` is
//! exactly 0.0 on all three as it is in the published row. §11.11.2's clause
//! is "expect a merged plate to sit near its prototype row and to say why when
//! it does not"; this one sits on it, and the agreement is the strongest
//! evidence available that the port is faithful — the metric is a median over
//! 15,376 blocks of a picture built from a different codebase.
//!
//! **`F` is dead on this plate and `M` is what carries the gate**, which is
//! the mirror image of specimen and murmuration. Every 16-pixel block of woven
//! cloth has a thread edge in it, so `F` is 0.00 on the drawn cloth *and* on
//! the ground and cannot rise by the gate's 10 points under any render. What
//! separates the two is the third column: the ground — the same loom dressed
//! blank — reads 21–35% lower `M`, and that difference is the dye contrast and
//! the float relief, which is the layer the freeze should be watching. At 512²
//! on the frozen fixtures the blank-ground control is **3 of 4**
//! (`loom_corpus`'s `the_freeze_is_not_satisfied_by_this_plates_own_ground`),
//! the best of the three plates whose ground carries a texture.
//!
//! # Cost
//!
//! `CostClass::Fast` (≤ 15 s at 2048²), and §7.9 quotes 11 s single-threaded.
//! Measured on this port, `exeviz render --size 2048`, wall clock: **11.06 s**
//! for `ls`, **11.16 s** for `kernel32` and **11.36 s** for `bat`. The shader
//! is `size² × 9` samples and is linear in the pixel count, so 512² is ~1/16 of
//! it and the whole fast set is a few seconds.

pub mod draft;
pub mod dye;
pub mod weave;

#[cfg(test)]
mod tests;

use exeviz_core::features::Features;
use tiny_skia::Pixmap;

use crate::plate::{
    CapReport, CostClass, FurnitureMode, Plate, RenderError, RenderOpts, RenderOutput, Tier,
};
use crate::seed::PlateSeeds;

use crate::field::light::SrgbEncoder;
use draft::{Cloth, Draft, Rules};

/// This plate's `PLATE_VERSION` (§2.5, §14.3).
pub const PLATE_VERSION: u32 = 1;

/// `Plate::id` — also the plate half of every layer-seed context (§6.1).
pub const ID: &str = "loom";

/// §7.9's Seeds line: this plate has exactly one layer, and it is the yarn.
///
/// Every per-thread irregularity — width, drift, slub, ply twist, skein tone,
/// the hue drift toward a neighbouring dye, and where a misthreaded heddle
/// lands — is drawn from it by index (§6.3), so the two mirrored halves of the
/// point draft share a *draft* but not a *hand*.
pub const YARN: &str = "yarn";

/// `Plate::description`, as `exeviz plates` prints it.
///
/// §7.2.4 asks whether the plate is a *map* or a *summary*; §7.9's Bandwidth
/// line says **a summary** — 210 pattern picks over 4,265 functions is ~20
/// functions per pick — and says so in the same words.
pub const DESCRIPTION: &str =
    "Loom: the binary woven as cloth — the address space as warp, a depth-first walk of the call \
     graph as weft, opcode classes as the weaving draft (summary: ~20 functions per pick)";

/// §12.3's first cap: **330 ends**. A finer class-map grist would have set
/// more.
pub const CAP_ENDS: &str = "loom_ends";

/// §12.3's second cap: **510 picks**, counted over every weft entry.
pub const CAP_PICKS: &str = "loom_picks";

/// Plate — loom (§7.9).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Loom;

impl Plate for Loom {
    fn id(&self) -> &'static str {
        ID
    }

    fn version(&self) -> u32 {
        PLATE_VERSION
    }

    fn description(&self) -> &'static str {
        DESCRIPTION
    }

    /// `Tier::Code` (§7.1): the weft *is* a walk of the call graph, and with
    /// `code.functions` empty there is no treadling and no figure.
    fn requires(&self) -> Tier {
        Tier::Code
    }

    /// `FurnitureMode::None` (§7.4.5): a coverlet is a full-bleed object and a
    /// poster band under one is a receipt printed on the cloth.
    /// `--no-furniture` is a documented no-op, which `exeviz plates` marks so
    /// the no-op is discoverable.
    fn furniture_mode(&self) -> FurnitureMode {
        FurnitureMode::None
    }

    /// `CostClass::Fast` (§7.9: 11 s at 2048², single-threaded).
    fn cost(&self) -> CostClass {
        CostClass::Fast
    }

    fn render(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        render_with(features, opts, Rules::SHIPPED, Cloth::Figured)
    }

    /// §11.11.5's ground: **the same loom, dressed with the same yarn at the
    /// same sett and the same pitch, woven plain in the undyed ground yarn.**
    ///
    /// §7.9 names this object itself: overshot is "every pattern pick bound by
    /// a plain-weave *tabby* pick in undyed ground yarn, which is why the
    /// cloth has both a bold figure and a fine ground". The ground of an
    /// overshot coverlet is a real, weavable thing, and it is what this
    /// renders.
    ///
    /// **Kept**, because §7.2.3's table calls them this plate's
    /// fixed-population families and because they are the *material* rather
    /// than the drawing: the yarn shading (every term of [`weave`]), the
    /// selvedge and border, the heading, the vignette and drape, the dye lot's
    /// own **undyed** ground and shade — the paper's colour, the way
    /// murmuration's ground keeps its seeded glow — and the interstice shadow.
    /// The **gauge** is kept too: the sett, the pick pitch and every
    /// per-thread irregularity (width, drift, slub, ply twist, skein tone).
    /// That is a deliberate choice and it makes the control *harder* to pass,
    /// because the two renders are then aligned pixel for pixel and their
    /// difference is exactly the figure.
    ///
    /// **Suppressed**, because it is what the binary decides *and draws*:
    /// every threading block (every end plain-woven on the alternating pair),
    /// every treadle (every pattern pick becomes a plain-weave pick), every
    /// pattern dye, the warp's section tint, the ikat feathering at section
    /// boundaries, the per-end drift toward a neighbouring dye, and every
    /// misthreaded heddle.
    ///
    /// `FurnitureMode::None`, so there is no furniture to keep or suppress and
    /// `--no-furniture` changes nothing here either.
    ///
    /// One helper — [`draft::build`] with [`Cloth::Ground`] and the same
    /// [`weave::Weaver`] — so the control cannot drift from the thing it
    /// controls; the two renders differ by one argument.
    fn ground(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        render_with(features, opts, Rules::SHIPPED, Cloth::Ground)
    }
}

/// Render the plate under arbitrary [`draft::Rules`] — **the control surface**,
/// and the reason `Rules` is public.
///
/// §7.9's four named failures are controls this plate ships rather than
/// describes (§11.8.1 rule 1): [`Rules::UNBALANCED_RISE`] is "an even tweed
/// with no figure at all", [`Rules::SHARED_FACTOR_ADVANCE`] is "two thirds of
/// the loom does nothing", [`Rules::JUMPING_BLOCKS`] is tartan and
/// [`Rules::ARGMAX_TREADLING`] is `1,2,1,2`. [`Plate::render`] is always
/// [`Rules::SHIPPED`], so nothing about the shipped picture depends on which
/// binary is in front of it (§7.2.2).
///
/// # Errors
/// As [`Plate::render`].
pub fn render_tuned(
    features: &Features,
    opts: &RenderOpts,
    rules: Rules,
) -> Result<RenderOutput, RenderError> {
    render_with(features, opts, rules, Cloth::Figured)
}

/// **§11.11.5's blank-ground control**, as a free function: the cloth with
/// everything the binary decides suppressed.
///
/// Not a plate a user can ask for. See [`Loom::ground`] for exactly what it
/// keeps.
///
/// # Errors
/// As [`Plate::render`].
pub fn render_ground(features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
    render_with(features, opts, Rules::SHIPPED, Cloth::Ground)
}

/// The draft one subject makes, without rendering it — the cheap half, for the
/// tests, the census and the sweep.
///
/// # Errors
/// [`RenderError::MalformedFeatures`] when the fingerprint is unusable, which
/// is the only thing a draft needs beyond `Features` itself.
pub fn draft_of(
    features: &Features,
    opts: &RenderOpts,
    rules: Rules,
    cloth: Cloth,
) -> Result<Draft, RenderError> {
    let seeds = PlateSeeds::from_features(ID, features)?;
    let fingerprint = *seeds.fingerprint();
    let lot = dye::lot_for(features.identity.sketch[0]);
    Ok(draft::build(
        features,
        lot,
        f64::from(opts.size),
        &fingerprint,
        rules,
        cloth,
    ))
}

fn render_with(
    features: &Features,
    opts: &RenderOpts,
    rules: Rules,
    cloth: Cloth,
) -> Result<RenderOutput, RenderError> {
    let built = draft_of(features, opts, rules, cloth)?;
    let mut pixmap = Pixmap::new(opts.size, opts.size).ok_or(RenderError::Canvas {
        width: opts.size,
        height: opts.size,
    })?;
    let weaver = weave::Weaver::new(&built, f64::from(opts.size));
    let pixels = weaver.render(opts.size, weave::SUPERSAMPLE, &SrgbEncoder::new());
    // Alpha is 255 everywhere, so premultiplied and straight agree and the
    // buffer can be moved across wholesale (§7.4.4 permits writing RGB bytes
    // straight into the pixmap, and names this plate).
    pixmap.data_mut().copy_from_slice(&pixels);
    Ok(RenderOutput::new(pixmap).with_caps(caps_of(built.bound)))
}

/// §7.4.4's `exeviz:caps`, in §12.3's **row order**: ends, then picks.
///
/// Two names for a three-entry row, and the third is deliberate. §12.3 gives
/// this plate "330 ends, 510 picks, DFS bounded by function count"; the third
/// is a *structural* bound rather than a data cap — [`draft::call_order`]
/// emits every function exactly once, so it can neither discard one nor
/// revisit one, and it cannot bind on any input. §11.8.1 rule 3 says a cap
/// that cannot bind is proved rather than reported (a channel that reports on
/// every render is as vacuous as one that never does), and
/// `the_walk_is_bounded_by_the_function_count` is the proof. This is the same
/// reading PR 18b settled murmuration's 14-position trail with, and **§7.9's
/// Caps line and §12.3's row now say so**: PR 19 found §7.9 naming one report
/// string for a three-entry row and corrected it to name these two, in this
/// order, with the third annotated as structural.
fn caps_of(bound: draft::Bound) -> CapReport {
    let mut caps = CapReport::none();
    caps.record_if(bound.ends, CAP_ENDS);
    caps.record_if(bound.picks, CAP_PICKS);
    caps
}

/// What one subject makes of this plate, without shading a pixel.
///
/// Everything §12.3 asks about — which caps bind, over what population — plus
/// the draft itself, which is the plate's own most consequential derived
/// object. Cheap: it builds the draft and stops before the shader, so a corpus
/// sweep over every fixture at two canvas sizes costs milliseconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Census {
    /// Warp ends.
    pub ends: usize,
    /// Weft picks of every kind — what §12.3's 510 bounds.
    pub picks: usize,
    /// Pattern picks, both halves.
    pub pattern_picks: usize,
    /// Threading block width in ends.
    pub zone: usize,
    /// The binding.
    pub tieup: draft::Tieup,
    /// The weave structure's name.
    pub structure: String,
    /// The dye lot's name.
    pub lot: &'static str,
    /// Functions the sidecar carries — the DFS's own bound.
    pub functions: usize,
    /// Analysis warnings, and therefore misthreaded heddles (capped at
    /// [`draft::MAX_FAULTS`]).
    pub faults: usize,
    /// The 330-end cap bound.
    pub ends_capped: bool,
    /// The 510-pick cap bound.
    pub picks_capped: bool,
}

impl Census {
    /// The §12.3 caps this subject binds, in §7.4.4's order.
    #[must_use]
    pub fn caps(&self) -> CapReport {
        caps_of(draft::Bound {
            ends: self.ends_capped,
            picks: self.picks_capped,
        })
    }
}

/// Describe what this plate would weave for a subject (§12.3's cap report,
/// answered without a shaded pixel).
///
/// `opts` is taken and **not read** on the cap path, which is the point: §12.3
/// permits a cap to depend on `RenderOpts`, and this plate's two do not — both
/// come out of `Features` alone — so its 512² and 2048² provenance rows agree
/// by construction and it declares no `CAP_SIZE_WITNESSES` entry.
/// `the_cap_report_does_not_depend_on_the_canvas_size` is the half that says
/// so; the corpus's own sweep is the other.
///
/// # Errors
/// As [`Plate::render`].
pub fn describe(
    features: &Features,
    opts: &RenderOpts,
    rules: Rules,
) -> Result<Census, RenderError> {
    let built = draft_of(features, opts, rules, Cloth::Figured)?;
    Ok(Census {
        ends: built.warp.len(),
        picks: built.weft.len(),
        pattern_picks: built.pattern_picks(),
        zone: built.zone,
        tieup: built.tieup,
        structure: built.tieup.name(),
        lot: built.lot_name,
        functions: features.code.functions.len(),
        faults: built.faults,
        ends_capped: built.bound.ends,
        picks_capped: built.bound.picks,
    })
}
