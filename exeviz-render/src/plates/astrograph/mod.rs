//! Plate — **astrograph** (design §7.16), `PLATE_VERSION` **1**.
//!
//! > The orrery's sky, photographed instead of engraved: the same weighted axis,
//! > fold and disc, the same star population, its own flow, on a black ground,
//! > in light.
//!
//! `Tier::Code`, `FurnitureMode::None`, `CostClass::Slow`.
//!
//! # What it shares, and what makes sharing legal
//!
//! Both plates need §7.8's projection entire — the weighted offset axis, the
//! Hilbert fold at order 12, the advected divergence-free flow, the
//! Shirley–Chiu concentric square→disc — and §7.2.6 forbids the second copy. PR
//! 33b promoted the mechanism into [`field::sky`](crate::field::sky) and left
//! two things plate-local, which is the load-bearing half of the plan: **the two
//! weights and the fold order are declared here** ([`WEIGHTS`],
//! [`FOLD_ORDER`]), because they are art that is tuned and §11.9 prices a shared
//! constant at 143 goldens against a plate's 11.
//!
//! What that leaves for a registration claim is a *coordinate* rather than a
//! constant, which is the stronger of the two:
//! `the_two_plates_place_one_offset_at_one_point` in
//! `exeviz-render/tests/sky_registration.rs` projects the same file offsets
//! through both plates' **unwarped** placement — stages 1, 2 and 4, which is
//! everything the promotion shares — and asserts the coordinates are
//! bit-identical. It fails for any divergence in the axis, the class predicate,
//! the fold order or the disc map, and not only for the two numbers a reader
//! would think to check.
//!
//! # What it does not claim, and this is the one to read first
//!
//! **The two plates are not registered mark for mark and this plate does not say
//! they are.** §6.1 keys a seed to `(plate, layer)`, so `astrograph`/`"warp"` is
//! not `orrery`/`"warp"`: the two plates draw *independent flows* from one
//! fingerprint. **Measured on the two shipped plates over 1,028 offsets: a median
//! of 5.4% of the disc radius, which is 82.3 px at 2048² at this plate's crop, with
//! 10.5% (161.4 px) at the 90th percentile and 18.2% (278.9 px) at the worst**
//! (`the_two_plates_draw_independent_warps`). §7.16.1's own 63.6 px was measured on
//! a *reimplemented* ladder — that subsection says so — against a pre-crop radius of
//! 881 px; §11.8.1 rule 1's row 35 records the correction, and the fraction falls
//! while the pixel count rises because the full-bleed crop draws the disc at
//! 1,536 px. The sheets are the same sky at the scale of a
//! region and are **not** comparable mark for mark: a reader may say "that
//! bright arc is the same arc" and may not say "that is the same star". A reader
//! who lines the two sheets up and finds a star moved has found the second
//! instrument, not a bug.
//!
//! # The construction, in order
//!
//! 1. **The two channels** (`tone`) — the orrery's tone field, and the raw
//!    window entropy the orrery's one ink has nowhere to put.
//! 2. **The stretch** (`tone::stretch_tone`) — an `asinh` knee, a
//!    log-histogram equalisation and an exponent, which is what turns an
//!    engraver's factor-of-ten tone range into light.
//! 3. **The ramp** (`emission`) — two authored colours, one straight Oklab
//!    stretch, fitted to the claimed-code region's own distribution.
//! 4. **The stack** (`volume`) — the same field carried by the same
//!    area-preserving flow to eight stir times, front to back, so that
//!    low-entropy material absorbs the light of what is behind it.
//! 5. **The marks** (`marks`) — one star per function with file-backed bytes,
//!    luminance continuous in §7.8's own statistic; one point per thunk; an
//!    eight-rayed accent at the entry.
//! 6. **The photograph** (`compose`) — the haze, the veiling glare, the ground
//!    grain, the vignette, the filmic shoulder, one encode.
//!
//! # Bandwidth (§7.2.4): a map of the part of the sky in frame
//!
//! The same map the orrery draws — one star per function with file-backed bytes,
//! one point per thunk — plus a **two-channel** field where the orrery has one.
//! Nothing is aggregated that the orrery does not aggregate, and one thing is
//! disaggregated: the seven-rank magnitude ladder becomes a continuous
//! luminance.
//!
//! **And about two fifths of every subject's functions are off the frame.**
//! [`DISC_RADIUS`] is 0.75, so the frame retains `4·(0.5/0.75)²/π` = **56.6%** of
//! the disc's area, and the marks outside it are not drawn. Measured on the four
//! dogfooding subjects, the share of stars *in frame* is 73.4% (`ls`), 57.1%
//! (`kernel32`), 57.4% (`bat`) and 64.1% (the sparse fixture) — and the plate
//! reports its own figure per render, in `SkyStats::stars_in_frame_bp`, so the
//! number a reader sees is measured on the subject in front of them rather than
//! quoted from this comment. A reader who wants every function wants the orrery,
//! which draws the whole disc inside its limb.
//!
//! # Authored (§7.2.2, §7.16.7)
//!
//! The black ground; the hue ramp's two ends; the glow and vane ladders; the
//! decision to photograph the disc broadside and full-bleed; the veiling glare;
//! the star tint's amplitude; the grain's amplitude; the vignette. **Not
//! authored:** every position (the orrery's, by construction), every luminance,
//! and the field the hue is stretched against.
//!
//! # Sparse subjects (§7.2.3)
//!
//! This plate inherits the orrery's answer and improves one part of it. Tier 1:
//! with luminance continuous, a sparse sky does not need a rank ladder to keep
//! its stars legible, so the gauge is the star's own glow radius, quoted in
//! units of the mean on-screen star separation (`Sky::spacing`) — and the
//! **vaned** population is gauged too, which §7.16.7's amendment corrects
//! §12.3's fixed 256 to. Tier 2: all three of the orrery's fixes are inherited —
//! the veil over unclaimed executable bytes, instruction-packing tone over the
//! code region, and a population-adaptive brightness gauge, here a rank rather
//! than a ladder. Tier 3: `ls` remains the thinnest subject, at 327 marks, and
//! §7.16.6 measures what that costs — 190 marks per megapixel against
//! 2,173–3,805 point sources per megapixel in the reference photographs, a
//! factor of 11 to 26 short. A small program has less in it.
//!
//! # Caps (§12.3): none reported, and the reason is the schema's
//!
//! `MAX_FUNCTIONS` is 65,536, so a star cap at 65,536 can never bind — §11.8.1
//! rule 3's vacuous channel approached from the other side, a cap that never
//! reports rather than one that always does. This plate therefore reports
//! nothing, and owes rule 3's other half:
//! `the_densest_reachable_subject_leaves_every_limit_clear` drives the densest
//! reachable parameters and asserts every limit stays clear.
//!
//! # Cost (§7.16.7, §12.1): `CostClass::Slow`, corrected by measurement
//!
//! §7.16 declared `Medium` on a priced estimate of ≈ 3.7 s a sheet, and three
//! prototype rounds measured **31–39 s** at 2048² (§11.8.1 rule 1's row 24
//! records the falsified estimate). The cost is the volume integral — eight
//! layers × 2.44 M disc pixels × a transport lookup, an inverse fold, two field
//! samples and a ramp read — and not the glow the estimate worried about. The
//! plate's own measurement is in `IMPL_SUMMARY.md`; the class is `Slow`.

pub(crate) mod compose;
pub(crate) mod emission;
pub(crate) mod marks;
pub(crate) mod tone;
pub(crate) mod volume;

#[cfg(test)]
mod tests;

use exeviz_core::features::{BinaryFormat, Features};

use crate::address::AddressMap;
use crate::field::noise::{Curl, Noise};
use crate::field::sky::{self, Axis};
use crate::plate::{
    CapReport, CostClass, FurnitureMode, Plate, RenderError, RenderOpts, RenderOutput, Tier,
};
use crate::seed::PlateSeeds;

use compose::Draw;
use emission::{CodeStretch, HueRamp, Palette};
use marks::Star;
use tone::Field;
use volume::{Flow, Volume};

/// This plate's `PLATE_VERSION` (§2.5), stamped into `exeviz:plate_version`.
pub const PLATE_VERSION: u32 = 1;

/// The registry id (§7.1) and the first half of every layer-seed context (§6.1).
///
/// **`astrograph` rather than any of the four alternatives, and §7.16 gives the
/// reasons because the next person will propose them.** An orrery is a machine
/// that models the sky and an astrograph is a machine that *photographs* it, so
/// a reader who sees the two ids together learns the relationship before reading
/// either section. `plate` is the right word and is unusable, since every
/// renderer here is a plate; `nocturne` and `aurora` are both names of §7.4.2's
/// eight palette families; `emulsion` names the medium precisely and lost
/// because the medium is the half that is *new* and the sky is the half that is
/// *shared* — `exeviz plates` would print a line about an emulsion and not tell a
/// user it is a sky.
///
/// It is also **not** the prototype's id: `examples/astrograph_proto.rs` renders
/// under `astrograph-proto`, so every one of its seeded layers is a different
/// field from this plate's and no digest of it can be compared with a digest of
/// this one (§6.1).
pub const ID: &str = "astrograph";

/// One line, for `exeviz plates` (§7.2.4: a *map*, not a summary).
pub const DESCRIPTION: &str =
    "the orrery's sky photographed rather than engraved: a map of functions as \
     stars in light, over a two-channel emission field";

/// The `"warp"` layer: this plate's own flow (§6.1, §7.16.1).
///
/// The **same name** as the orrery's layer and deliberately **not** the same
/// field. §6.1 keys a seed to `(plate, layer)`, so the two plates draw
/// independent flows and their sheets are not registered; the name is kept
/// because the layer does the same job, and §6.1's inventory says the two are
/// different fields so that nobody re-derives the retracted claim that they are
/// one (§11.8.1 rule 1's row 17).
pub const LAYER_WARP: &str = "warp";

/// The `"grain"` layer: the ground's uniform sensor grain (§7.2.1 corollary 1's
/// named exemption).
pub const LAYER_GRAIN: &str = "grain";

/// The `"jitter"` layer: a mark's sub-cell offset inside its lattice cell (§6.3).
pub const LAYER_JITTER: &str = "jitter";

/// The `"dither"` layer: a half-quantum centred dither on the entropy read
/// (§6.3, `tone::HUE_DITHER_QUANTA`).
///
/// **The fourth layer, where §7.16's seed list named three**, and it needs its
/// own index space rather than the `"jitter"` layer's: §6.3's noise is a pure
/// function of an index, `"jitter"` is indexed by *mark* (twice per function
/// index) and this is indexed by *tone bin* — 262,144 of them — so sharing one
/// layer would make a bin's dither and a mark's sub-cell offset the same number
/// wherever the two index spaces overlap. §7.16's seed list is amended with it.
pub const LAYER_DITHER: &str = "dither";

/// Hilbert order of the fold (§7.8 stage 2): a 4096² lattice.
///
/// Declared here rather than imported, because §7.16.1 makes the order a
/// **parameter** of the shared composer for the same reason the weights are
/// parameters. It is passed to [`sky::Projection::new`] once and read back
/// through `order()` and `side()` everywhere else, including by the inverse fold,
/// so this plate spells the lattice exactly once — the `(order, side)` pair kept
/// in step by hand is the hazard §7.16.1's headline finding is about.
pub const FOLD_ORDER: u32 = 12;

/// Weight of one byte of **code** on the offset axis (§7.8 stage 1).
pub const WEIGHT_CODE: f64 = 1.0;

/// Weight of one byte of table, string or padding (§7.8 stage 1).
///
/// **This plate declares it and `field::sky` does not know it**, which is
/// §7.16.1's load-bearing half. The astrograph *inherits* the orrery's value
/// rather than choosing its own, and that is a choice this file is making rather
/// than a constraint it is under: the two plates are the same sky because they
/// declare the same two numbers, and the cross-plate registration test is what
/// turns that from a coincidence into a checked property.
pub const WEIGHT_OTHER: f64 = 0.34;

/// The pair, as [`sky::Axis::build`] takes them.
pub const WEIGHTS: sky::Weights = sky::Weights {
    code: WEIGHT_CODE,
    other: WEIGHT_OTHER,
};

/// §7.8's stage-3 ladder, declared here rather than imported: this plate draws
/// the same *construction* on its own field (§7.16.1).
///
/// **Do not redesign the flow.** §7.8's stage 3 took three attempts and two
/// review rounds, and its guarantee — `det J < 0` on 0.00% of the square — is
/// the reason "position from address" is true. The construction, the ladder, the
/// integrator and the guarantee are inherited unchanged; the *field* is this
/// plate's, from its own `"warp"` layer.
pub const WARP: Curl = Curl {
    displacement: 0.06,
    frequency: 2.30,
    lacunarity: 3.0,
    persistence: 0.62,
    octaves: 4,
    steps: 8,
};

/// Radius of the star field, as a fraction of the canvas edge — **the crop**.
///
/// §7.16.7's *Authored* list has said "photograph the disc broadside and
/// full-bleed" since §7.16 was written, and no prototype round obeyed it until
/// round 4: the disc sat inside the frame at 0.43 of the canvas edge with a black
/// margin all the way round and a soft circular edge, which reads as a specimen
/// in a dish rather than as a photograph.
///
/// **0.75 is chosen by a sweep and pinned by an argument that is not
/// aesthetic**: 0.7071 is where the frame's corner first reaches the rim, and
/// §7.16.3's boundary fold occupies the outer 4.5% of the radius, so 0.75 is the
/// smallest crop that both fills the frame and keeps the fold out of the picture
/// (`0.5·√2 / 0.955 = 0.7405`). Drawing the fold would be drawing the
/// projection, which §7.16.3 forbids in as many words.
///
/// The [`FOLD_RIM`] assertion below is that argument, in the build.
pub const DISC_RADIUS: f64 = 0.75;

/// Radius, as a fraction of the disc's, at which §7.16.3's boundary fold begins:
/// the outer 4.5% the projection makes two-to-one on purpose.
pub const FOLD_RIM: f64 = 0.955;

/// **The crop keeps the boundary fold off the picture, asserted at compile
/// time.**
///
/// The frame's corner sits at `0.5·√2 / DISC_RADIUS` of the disc radius, and it
/// must be inside [`FOLD_RIM`]. This is a constant of the composition rather
/// than of the canvas — the crop is a fraction of the edge, so the same corner
/// radius holds at every size §7.1 permits — which is why it can be a `const`
/// assertion and why `the_crop_keeps_the_boundary_fold_out_of_the_frame`
/// measures the same quantity at four sizes rather than trusting this line.
const _: () = assert!(
    0.5 * core::f64::consts::SQRT_2 / DISC_RADIUS < FOLD_RIM,
    "the crop draws §7.16.3's boundary fold"
);

/// Everything the binary decides, before it is drawn at any size.
///
/// Built once and asked twice — `render` draws it and [`describe`] reports it
/// — so the probe and the picture cannot disagree, which is the rule the
/// orrery's own sky and girih's panel follow.
#[derive(Debug)]
pub(crate) struct Sky {
    /// The offset axis this plate's weights built (stage 1).
    axis: Axis,
    /// The two measured channels, plus the photographic stretch.
    field: Field,
    /// The hue stretch, fitted to the claimed-code region.
    stretch: CodeStretch,
    /// Stages 2–4 at this plate's fold order, on its own `"warp"` field.
    flow: Flow,
    /// One per function with file-backed bytes, ranked.
    stars: Vec<Star>,
    /// One per file-backed thunk: `(axis position, disc point)`.
    thunks: Vec<(f64, (f64, f64))>,
    /// The entry point's axis position, when there is one to accent.
    entry: Option<f64>,
    /// The ground's own noise field (§7.2.1 corollary 1).
    grain: Noise,
    /// The two authored colours (§7.16.5).
    palette: Palette,
}

impl Sky {
    /// Read the sidecar and decide everything that is not a pixel.
    ///
    /// # Errors
    /// A sidecar field that is present but unusable — an undecodable class map
    /// or `CodeTexture` payload — which §9.1 makes a malformed-input error
    /// rather than a panic.
    pub(crate) fn build(features: &Features) -> Result<Self, RenderError> {
        let seeds = PlateSeeds::from_features(ID, features)?;
        let runs = features.bytes.class_map.runs().map_err(|error| {
            RenderError::malformed("bytes.class_map.runs_b64", format!("{error}"))
        })?;
        let map = AddressMap::from_sections(&features.container.sections);
        let axis = Axis::build(&runs, features.input.file_size, WEIGHTS);
        // §7.16.1: the astrograph draws its own warp, from its own `"warp"`
        // layer of its own plate id. The name is the orrery's; the field is not.
        let flow = Flow::new(
            FOLD_ORDER,
            Noise::from_seed(&seeds.layer_seed(LAYER_WARP)),
            WARP,
        );
        let packing = tone::packing_spans(features, &map)?;
        let field = Field::build(
            &axis,
            &runs,
            &features.bytes.entropy,
            &packing,
            seeds.noise(LAYER_DITHER),
        );
        let stretch = CodeStretch::fit(&field);
        let jitter = seeds.noise(LAYER_JITTER);
        let stars = marks::stars(&features.code.functions, &map, &axis, &flow, jitter);
        let thunks = marks::thunk_positions(&features.code.thunks, &map, &axis, &flow, jitter);
        // The orrery's own gate (§7.3.7, §7.16.4): no accent on a raw-salvage bag
        // of bytes and none on a container that declares no entry point.
        let entry = (!matches!(features.input.format, BinaryFormat::Raw)
            && features.input.entry_va != 0)
            .then(|| {
                map.file_off(features.input.entry_va)
                    .map(|off| axis.at(off))
            })
            .flatten();
        Ok(Sky {
            axis,
            field,
            stretch,
            flow,
            stars,
            thunks,
            entry,
            grain: Noise::from_seed(&seeds.layer_seed(LAYER_GRAIN)),
            palette: Palette::SHIPPED,
        })
    }

    /// Mean on-screen star separation, in unit-disc units — §7.16.7's gauge, and
    /// `N^(−1/2)` in the plane exactly as §7.2.3 tier 1 requires.
    #[allow(clippy::cast_precision_loss)]
    pub(crate) fn spacing(&self) -> f64 {
        let count = self.stars.len().max(1) as f64;
        2.0 / count.sqrt()
    }

    /// Share of the star population inside a square crop of half-width `half` in
    /// disc units — the crop's price in **marks**, which is the unit §7.2.4's
    /// bandwidth line has to be stated in.
    #[allow(clippy::cast_precision_loss)]
    pub(crate) fn stars_in_frame(&self, half: f64) -> f64 {
        if self.stars.is_empty() {
            return 1.0;
        }
        let inside = self
            .stars
            .iter()
            .filter(|star| star.at.0.abs() <= half && star.at.1.abs() <= half)
            .count();
        inside as f64 / self.stars.len() as f64
    }
}

/// What one render came out as, without rasterising it (§11.8.1 rule 1: a probe
/// and a picture that cannot disagree).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkyStats {
    /// Stars drawn — one per function with file-backed bytes, uncapped.
    pub stars: usize,
    /// How many of them carry diffraction vanes (§7.2.3 tier 1's gauge).
    pub vaned: usize,
    /// Thunk points drawn.
    pub thunks: usize,
    /// Did this binary have an entry point to accent?
    pub entry: bool,
    /// Share of the stars **in frame** after the crop, in ten-thousandths —
    /// §7.2.4's bandwidth cost in this plate's own units.
    pub stars_in_frame_bp: u32,
    /// Share of the axis the code classes earned, in ten-thousandths. The same
    /// quantity the orrery reports, from the same shared axis, which is what the
    /// cross-plate test compares.
    pub code_share_bp: u32,
    /// Mean **engraved** tone over the axis, in ten-thousandths — the orrery's
    /// field, before this plate's photographic stretch.
    pub mean_tone_bp: u32,
    /// Share of the axis that is *claimed* code, in ten-thousandths: the region
    /// the hue ramp is fitted to (§7.16.2).
    pub claimed_code_bp: u32,
    /// Share of the **code region** the hue stretch clips, in ten-thousandths —
    /// 4% by construction, and §7.16.2 says so rather than claiming otherwise.
    pub code_clipped_bp: u32,
    /// Share of the **whole sky** the hue stretch clips, in ten-thousandths.
    pub sky_clipped_bp: u32,
    /// How much of the ramp the code region occupies between its own 5th and
    /// 95th percentiles, in ten-thousandths — the number the code-region fit
    /// exists to raise (§7.16.2: 19.8–25.6% globally, 55.0–81.1% fitted).
    pub ramp_occupancy_bp: u32,
    /// The §12.3 caps that bound. **Always empty** (§7.16.7), and reported so
    /// that "none" is an observation rather than an omission.
    pub caps: CapReport,
}

/// Build this binary's sky and report what it came out as (§11.8.1 rule 1).
///
/// Unlike the orrery's, this takes no [`RenderOpts`]: none of this plate's
/// limits depends on the canvas, so "what did this subject come out as" is a
/// question about the sidecar alone — which is also why this plate is not a
/// §12.3 cap-size witness and needs no second provenance row.
///
/// # Errors
/// As [`Plate::render`]: a sidecar field that is present but unusable.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn describe(features: &Features) -> Result<SkyStats, RenderError> {
    let sky = Sky::build(features)?;
    let bp = |share: f64| -> u32 { (share.clamp(0.0, 1.0) * 10_000.0).round() as u32 };
    Ok(SkyStats {
        stars: sky.stars.len(),
        vaned: marks::spiked(sky.stars.len()),
        thunks: sky.thunks.len(),
        entry: sky.entry.is_some(),
        stars_in_frame_bp: bp(sky.stars_in_frame(0.5 / DISC_RADIUS)),
        code_share_bp: bp(sky.axis.code_share()),
        mean_tone_bp: bp(sky.field.mean_tone),
        claimed_code_bp: bp(sky.field.claimed_code_share()),
        code_clipped_bp: bp(sky.stretch.code_clipped),
        sky_clipped_bp: bp(sky.stretch.sky_clipped),
        ramp_occupancy_bp: bp(sky.stretch.code_occupancy),
        caps: CapReport::none(),
    })
}

/// §7.16.1's **cross-plate registration surface**: where this plate's stages 1,
/// 2 and 4 put a set of file offsets, before any warp.
///
/// This is the map §7.16.1's registration test compares between two plates, and
/// it is public for the reason that section gives: `place_unwarped` "is the map
/// this section's own cross-plate registration test compares between two plates,
/// so it is API and not scaffolding". A plate may not reach into another plate's
/// module (§7.2.6, `scripts/lint-wall.sh` check 6), so the comparison has to be
/// made from outside both — which means both have to offer it. The orrery's is
/// `orrery::unwarped_placements`, and `exeviz-render/tests/sky_registration.rs`
/// asserts the two agree **bit for bit**.
///
/// **The flow's field is deliberately not an argument, and that is the whole
/// point of comparing here.** Stages 1, 2 and 4 do not read it, so this is
/// exactly the part of the projection the two plates *can* agree about while
/// their sheets are not registered: §6.1 keys a seed to `(plate, layer)`, so the
/// warps are independent draws and the same function lands a median of **5.4% of
/// the disc radius — 82.3 px at 2048²** at this plate's crop, measured on the two
/// shipped plates (§7.16.1's PR 33c amendment, §7.16.7's fourth non-claim,
/// §11.8.1 rule 1's row 35).
///
/// `probes` is `(file offset, sub-cell jitter)`, because a placement that ignored
/// the jitter would agree between two plates for the wrong reason.
#[must_use]
pub fn unwarped_placements(
    runs: &[exeviz_core::features::ClassRun],
    file_size: u64,
    probes: &[(u64, (f64, f64))],
) -> Vec<(f64, f64)> {
    let axis = Axis::build(runs, file_size, WEIGHTS);
    // The noise is inert on this path — `place_unwarped` never reads it — and it
    // is passed rather than made optional so that this function is the plate's
    // own composer and not a second assembly of one.
    let flow = Flow::new(FOLD_ORDER, Noise::from_u64(0), WARP);
    probes
        .iter()
        .map(|(offset, jitter)| flow.projection().place_unwarped(axis.at(*offset), *jitter))
        .collect()
}

/// §7.16.1's **other** cross-plate surface: where this plate's marks actually
/// land, warp and all.
///
/// [`unwarped_placements`] is the map the two plates must agree about; this is the
/// map they must **not**, and it is here because the cheaper way of stating that
/// limit does not control. The first version of
/// `the_two_plates_draw_independent_warps` derived both plates' `"warp"` seeds
/// from their two public ids and asserted the seeds differ — which is a statement
/// about [`PlateSeeds`] and not about either plate, and
/// PR 33c's mutation harness proved it: seeding this plate's whole `Sky` from the
/// **orrery's** id left that test green. Reading the placement off the plate's own
/// `Sky` — the same object `render` draws from — is what makes the limit an
/// observation of this plate rather than of the foundation.
///
/// # Errors
/// As [`Plate::render`]: a sidecar field that is present but unusable.
pub fn warped_placements(
    features: &Features,
    probes: &[(u64, (f64, f64))],
) -> Result<Vec<(f64, f64)>, RenderError> {
    let sky = Sky::build(features)?;
    Ok(probes
        .iter()
        .map(|(offset, jitter)| {
            sky.flow
                .place(volume::MARK_ADVECTION, sky.axis.at(*offset), *jitter)
        })
        .collect())
}

/// The realised chroma of the shipped ramp at its warm end, its thinnest point
/// and its cool end (§7.16.5).
///
/// Public because it is the palette claim a print proof and §7.16.6's join
/// condition are both stated against, and because a number a document prints and
/// a number a program produces are two artefacts unless something names both
/// (§11.8.1 rule 1's row 27).
#[must_use]
pub fn ramp_chroma() -> (f64, f64, f64) {
    HueRamp::new(Palette::SHIPPED).realised_chroma()
}

/// The plate.
#[derive(Debug, Clone, Copy, Default)]
pub struct Astrograph;

impl Plate for Astrograph {
    fn id(&self) -> &'static str {
        ID
    }

    fn version(&self) -> u32 {
        PLATE_VERSION
    }

    fn description(&self) -> &'static str {
        DESCRIPTION
    }

    /// `Tier::Code` (§7.1, §7.16.7): the plate *is* a construction over
    /// functions. With `code.functions` empty there is no sky — an emission field
    /// with no stars in it — and §7.1 rules that refusing is more honest than
    /// drawing one. It declines exactly the inputs the orrery declines, which is
    /// §7.16.7's fifth non-claim: this plate does not widen the portfolio.
    fn requires(&self) -> Tier {
        Tier::Code
    }

    /// `FurnitureMode::None` (§7.16.3): the limb, the graduation, the entropy
    /// comb and the cartouche are all cut, and with them the ability to answer
    /// "where in the file is this". A photograph of the sky has no scale bar on
    /// it; provenance lives in the PNG `tEXt` chunks.
    fn furniture_mode(&self) -> FurnitureMode {
        FurnitureMode::None
    }

    /// `CostClass::Slow` (§7.16.7, §11.8.1 rule 1's row 24).
    ///
    /// §7.16 declared `Medium` as a budget and priced it at ≈ 3.7 s a sheet;
    /// three prototype rounds measured 31–39 s at 2048², an order of magnitude
    /// out, and the class is corrected here rather than deferred again. The
    /// dominant term is the volume integral and not the glow the estimate
    /// worried about.
    fn cost(&self) -> CostClass {
        CostClass::Slow
    }

    fn render(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        render(features, opts)
    }

    /// §11.11.5's ground: the black sky, its grain and its vignette, with the
    /// whole emission field and every mark suppressed.
    ///
    /// **Furniture kept: none, because there is none** — `FurnitureMode::None`,
    /// so this plate's ground is exactly its unexposed plate. That makes it the
    /// extreme case §11.11.5 exists for, and the ink pair in `flatness.txt` is
    /// what says the plate laid something down over it.
    fn ground(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        let sky = Sky::build(features)?;
        Ok(RenderOutput::new(compose::ground(&sky, opts)))
    }
}

/// One sheet.
///
/// # Errors
/// As [`Plate::render`].
fn render(features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
    let sky = Sky::build(features)?;
    let volume = Volume::build(&sky.flow, opts.size, DISC_RADIUS);
    Ok(RenderOutput {
        pixmap: compose::render(&sky, volume, opts, Draw::SHEET),
        // §12.3, §7.16.7: this plate has no reportable cap, so the report is empty
        // and **no `exeviz:caps` key is written at all** — which is what §12.3 and
        // §11.8.1 rule 3 both say an empty report means ("a render that does not is
        // missing the key entirely"). This comment used to claim the empty list
        // writes the key and called that a measurement; it does not, none of this
        // plate's provenance rows carries one, and the review's note 22 measured it.
        caps: CapReport::none(),
    })
}
