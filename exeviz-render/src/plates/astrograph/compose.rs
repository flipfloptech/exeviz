//! The photograph: **a march through the depth stack in linear light, the haze
//! and the glare over it, the marks in it, and one encode at the end.**
//!
//! # The order, and what each step is allowed to claim
//!
//! 1. **The volume integral.** Front to back over [`LAYERS`] slabs: each slab's
//!    emission is the measured field at that slab's source point, coloured by
//!    the ramp at that point's entropy, attenuated by the transmission of
//!    everything already integrated in front of it. The attenuation is the
//!    extinction §7.16.3 cut for want of a depth order — `exp(−k·(1−p)^e)` is a
//!    **product and not a sort** — and it acts on the low-entropy end of the
//!    same field, so a dust lane is low-entropy bytes and not an authored
//!    silhouette.
//! 2. **The marks**, slab by slab, each attenuated by the column in front of it,
//!    so a star sits *in* the volume rather than on top of it.
//! 3. **The haze**: two blurs of the composited gas, spreading light that has
//!    already been absorbed on its way out. They add no structure — a blur of
//!    the emission is measured light spread — and they are the reason
//!    §7.16.4's ordering figure is 0.9640 and not 1.0: a spatial average moves a
//!    pixel by an amount proportional to the difference between it and its
//!    neighbours, so no per-pixel monotonicity survives one.
//! 4. **The veiling glare**: a broad faint halo above a knee, from scatter in
//!    the optics. It is a property of the *instrument* and not of the binary,
//!    which is why §7.16.7 lists it as authored composition, and it was admitted
//!    on a measurement rather than on that argument: it costs 0.0114 of rank
//!    correlation where the haze already shipped costs 0.036.
//! 5. **The ground and the encode**: the black sky's grain and the vignette,
//!    then the filmic shoulder, then one pass through the sRGB encoder.
//!
//! # The shoulder is applied to luminance, and that is arithmetic rather than
//! taste
//!
//! `1 − exp(−x)` is concave, so applied **per channel** it compresses a large
//! channel harder than a small one and drives every bright coloured pixel toward
//! white by the tone curve itself: measured on the round-3 chain, the brightest
//! luminance decile had mean sRGB saturation 0.032 against 0.547 in the median
//! decile. [`shoulder`] applies the curve once, to Rec. 709 luminance, and puts
//! the chroma back by scaling the colour's own unit-luminance direction — so the
//! output luminance is exactly `shoulder(input luminance)` and therefore a
//! strictly monotone function of the composited light, whatever hue the pixel
//! has. Hue is preserved until the display cannot hold it, and then the
//! **minimum** concession is taken: a mix toward equal-energy white by exactly
//! the amount that brings the largest channel to 1.0, in closed form.
//!
//! # Nothing occludes anything, and the test is a byte-compare
//!
//! §7.16.4's last row is the one to keep: having cut extinction-by-depth-order
//! between *different* data, the plate must not look as though it has it. Every
//! mark is additive into its own plane and the glare is computed from the
//! finished frame, so no pixel's value depends on the order the marks were drawn
//! in — [`Draw::reverse`] renders the same sheet with every slab's mark list
//! reversed, and `no_pixel_depends_on_the_order_the_marks_were_drawn_in`
//! byte-compares the two and quotes what floating-point addition costs.

use tiny_skia::Pixmap;

use crate::field::light::{Rgb, SrgbEncoder};
use crate::field::noise::Noise;
use crate::plate::{RenderOpts, REFERENCE_SIZE};

use super::emission::{HueRamp, HUE_LUT_LEN};
use super::volume::{Volume, LAYERS, MARK_ADVECTION};
use super::{Sky, DISC_RADIUS};

/// Multiplier on the emission field's linear light.
///
/// The gain and [`super::tone::BRIGHT_EXPONENT`] are one decision: the exponent
/// says where the field's own distribution sits and the gain says how far into
/// the shoulder it is driven. 1.75 is what holds the median luminance where an
/// exponent of 5.00 would otherwise drop it.
pub(super) const EMISSION_GAIN: f64 = 1.75;

/// Weight of the un-blurred volume integral in the composite; the haze is added
/// on top of it.
///
/// An earlier round held this at 0.35 against haze weights of 0.62 and 0.38, so
/// two thirds of its sheet was blurred emission — and a blur mixes hue across
/// space, which is half of why that sheet read as two territories of paint with
/// a smooth boundary rather than as gas.
pub(super) const CORE_WEIGHT: f64 = 0.70;

/// Multiplier applied to both [`HAZE`] weights.
pub(super) const HAZE_WEIGHT: f64 = 0.60;

/// The two haze blurs, as `(sigma in reference pixels, weight)`.
///
/// The near one is the glow immediately around bright gas and the far one is the
/// atmosphere over a whole region. Both are blurs **of the emission itself**, so
/// they spread measured light rather than adding structure, which is what an
/// emission nebula does to the sky around it and what makes a dust lane readable
/// as a silhouette.
pub(super) const HAZE: [(f64, f64); 2] = [(4.0, 0.62), (26.0, 0.38)];

/// Optical depth at the dustiest point of the sky (`pub(super)` because
/// §7.16.7's round-5 amendment quotes it and rule 4 pins it).
///
/// Absorption, not occlusion: `exp(−k · dust)` over the stack is a product and
/// needs no depth order among *different* data, which is why it is not the
/// extinction §7.16.3 cut. It is the one lever on this plate that makes
/// brightness and hue **covary** the way they do in the reference photographs —
/// dense cold material dark and silhouetted against the hot gas behind it.
pub(super) const DUST_DEPTH: f64 = 7.5;

/// Exponent that decides how much of the low-entropy end counts as dust.
///
/// **Swept, and the steeper hypothesis is false in a way worth keeping.** The
/// transmission per slab is `exp(−k·(1−p)^e)`, so at the dusty end (`p → 0`) the
/// exponent does nothing at all — `1^e = 1` — and in the middle it does
/// everything. So all a steeper transfer can do is *remove* absorption from the
/// middle of the ramp, and the middle of the ramp is where the structure is:
/// flatness `C` goes 16.18 → 19.62 and the flat share of the brightest decile
/// 57.6% → 80.9% as `e` goes 2.4 → 7.0. **The absorption earns its place by
/// acting on the mid-entropy gas**, which is the opposite of what the silhouette
/// argument assumed.
pub(super) const DUST_EXPONENT: f64 = 2.4;

/// Ground grain amplitude, in linear light.
///
/// §7.2.1 corollary 1 **exempts uniform ground texture** by name — the
/// tapestry's ±3% pixel grain, the orrery's paper noise, manuscript's pigment
/// grain — and this is exactly that: one amplitude everywhere, additive in
/// linear light, a pure function of canvas position, drawn from the plate's own
/// `"grain"` layer. It is not the plate's finest *structural* band and it makes
/// no claim about the binary.
///
/// It earns being visible because a photograph has noise in it, and the smooth
/// flat interior of a bright region is one of the strongest remaining
/// "this was computed" cues on the sheet. **And it is exactly the case §11.8.1
/// rule 6 warns about**: grain adds local variation at the same scale as the
/// defect the flatness statistic looks for, so it improves that statistic
/// without removing anything. The honest figure is the one taken with the grain
/// suppressed, and both are reported (§7.16.7).
pub(super) const GRAIN_AMPLITUDE: f64 = 0.0075;

/// Grain frequency, in periods across the canvas.
///
/// 1,100 at 2048² is a lattice cell just under two pixels wide, with the second
/// fbm octave at one — a sensor grain rather than a nine-pixel mottle.
const GRAIN_FREQUENCY: f64 = 1_100.0;

/// Octaves of the ground grain.
const GRAIN_OCTAVES: u32 = 2;

/// Cubic vignette depth at the corner of the frame. Authored, and in §7.16.7's
/// list.
pub(super) const VIGNETTE_DEPTH: f64 = 0.34;

/// Star core sigma at the reference canvas, in pixels — a fixed-population
/// family (§7.2.3 tier 1): a star is a point and the halo carries the gauge.
///
/// A star in a real frame is a point source spread by the optics into a profile
/// two to three pixels across at half maximum, which is a sigma near 1.1 px; a
/// sigma of 0.72 px is a sub-pixel dot that survives a downscale as one aliased
/// speck. This is the width of the instrument's own point-spread function, which
/// is the same for every star.
pub(super) const CORE_RADIUS_PX: f64 = 1.15;

/// Peak linear luminance of the faintest and brightest star cores.
pub(super) const CORE_LIGHT_LOW: f64 = 0.10;
pub(super) const CORE_LIGHT_HIGH: f64 = 6.0;

/// Exponent on the star's rank in its core light.
///
/// **A real star field is overwhelmingly faint**: the magnitude distribution
/// puts most of its population near the noise floor and a handful of decades
/// above it. On a *rank*, which is uniform on `[0, 1]` by construction, an
/// exponent of 1.9 puts the median star at 27% of the range; 4.2 puts it at 5%,
/// which is a few dozen stars you would point at and a dust of them you would
/// not. 5.0 was swept and rejected: marginally cleaner, and it costs more of the
/// population its visibility, and the population is data.
pub(super) const CORE_EXPONENT: f64 = 4.2;

/// Halo radius as a fraction of the mean on-screen star separation — the
/// subject gauge (§7.2.3 tier 1, §7.16.7).
pub(super) const HALO_SPACING_LOW: f64 = 0.015;
pub(super) const HALO_SPACING_HIGH: f64 = 0.16;

/// Exponent on the star's level in the halo radius: a halo's area grows as the
/// square of its radius, so a ladder linear in a rank floods the sheet.
pub(super) const HALO_EXPONENT: f64 = 2.6;

/// Legibility floor and ceiling on the halo radius, in reference pixels.
pub(super) const HALO_MIN_PX: f64 = 1.2;
pub(super) const HALO_MAX_PX: f64 = 26.0;

/// Fraction of a star's light that goes into its halo.
const HALO_SHARE: f64 = 0.085;

/// Moffat exponent and reach of the halo (see [`splat_halo`]).
const HALO_BETA: f64 = 1.22;
const HALO_REACH: f64 = 4.2;

/// Vane length as a multiple of the star's own halo radius, and the vane's
/// half-width in reference pixels.
pub(super) const SPIKE_REACH: f64 = 4.2;
const SPIKE_WIDTH_PX: f64 = 0.80;

/// Fraction of a vaned star's core light carried by its four vanes.
const SPIKE_SHARE: f64 = 0.10;

/// Radius of a thunk's point, in reference pixels, and its light.
const THUNK_RADIUS_PX: f64 = 1.0;
const THUNK_LIGHT: f64 = 0.22;

/// The entry accent: eight rays, on the orrery's own gate (§7.16.4, §7.3.7).
///
/// The count is a constant rather than a loop bound so that it is *pinnable*: the
/// review found `for ray in 0..3` in place of `0..8` left all 23 plate tests green
/// (its note 24). The ray count is composition — §7.16.4's entry row asks only for
/// the gate, which `the_entry_accent_is_suppressed_for_raw_and_for_a_zero_entry`
/// holds — so what it gets is a declaration
/// `every_number_the_design_states_is_the_number_the_code_uses` pins, rather than a
/// statistic about the picture.
pub(super) const ENTRY_RAYS: u32 = 8;

/// The angle of the entry accent's `ray`th ray, in radians.
///
/// **One spelling of the ray count, and the reason it is a function.** This was
/// `PI * ray / 4.0` written beside `ENTRY_RAYS = 8` — the same eight twice, since
/// `π/4` is `2π/8` — so either could move without the other. The review measured
/// exactly that (its finding 42): leaving the count at 8 and making the divisor
/// 3.0 spreads eight rays over 8π/3, overlapping each other and leaving a third of
/// the circle empty, and **all 26 tests stayed green**. It is the `FOLD_ORDER`
/// beside a hard-coded side that §7.16.1's headline finding is about, recreated by
/// the extraction that made the count pinnable in the first place.
///
/// `TAU / ENTRY_RAYS` cannot drift, and it moves no pixel: `TAU` is exactly `2·PI`
/// in `f64` — doubling only increments an exponent — and halving both sides of an
/// exact power-of-two division is exact, so `TAU · ray / 8` is bit-identical to
/// `PI · ray / 4`. The 163-row pixel golden set and nine re-rendered sheets are
/// what say so rather than this paragraph.
pub(super) fn entry_ray_angle(ray: u32) -> f64 {
    core::f64::consts::TAU * f64::from(ray) / f64::from(ENTRY_RAYS)
}
const ENTRY_RAY_PX: f64 = 17.0;
const ENTRY_LIGHT: f64 = 3.2;

/// Exposure of the filmic shoulder, `1 − exp(−exposure · x)`.
pub(super) const EXPOSURE: f64 = 1.0;

/// Weight of the veiling glare (module docs; authored, §7.16.7).
pub(super) const GLARE_WEIGHT: f64 = 0.085;

/// Sigma of the glare, in reference pixels — deliberately far wider than either
/// [`HAZE`] blur, because glare is the whole-frame veil and the haze is the
/// gas's own glow.
pub(super) const GLARE_SIGMA: f64 = 105.0;

/// Luminance above which light contributes to the glare, in linear light.
///
/// A knee rather than the whole frame: scatter is proportional to the light that
/// fell on the optics, and taking only the bright end keeps the glare from
/// becoming a uniform lift of the black ground.
pub(super) const GLARE_KNEE: f64 = 0.30;

/// How much of a star's colour comes from the ramp rather than from white.
///
/// **Measured in direction, authored in amplitude, and both halves are
/// declared.** A star's hue is the ramp read at the entropy of the star's own
/// file offset — the same monotone map of the same measured field that colours
/// the gas, so hue on this sheet means exactly one thing (§7.16.4). What is
/// authored is how far toward it a star is taken: 0.55, which is about the tint
/// spread of the reference frames' star fields, where most stars are near-white
/// with a salmon or pale-blue cast and none is a saturated dot.
///
/// It costs nothing in luminance and that is why it is available: the ramp LUT is
/// normalised to unit luminance, so a tinted star and a white star of the same
/// rank have **bit-identical** Rec. 709 luminance and the tint provably cannot
/// move a magnitude.
pub(super) const STAR_TINT: f64 = 0.55;

/// What to draw: the shipped sheet ([`Draw::SHEET`]), the volume integral alone
/// (`Draw::INTEGRAL`, which is the ladder test's reference — plain backticks
/// because that constant is `#[cfg(test)]` and therefore does not exist in a
/// documentation build, so an intra-doc link to it cannot resolve; a second limit
/// of the rustdoc gate, beside the private-item one, and the only unresolved link
/// this plate had left under `--document-private-items`), or either with every
/// slab's mark list reversed (§7.16.4's order-independence control). The plate's own
/// **ground** is not a `Draw`: it is the free function [`ground`], which draws no
/// field and no marks and so needs no configuration.
///
/// *(That opening line named a configuration `Draw` cannot express and omitted the
/// one it has, and the paragraph below it stood twice, ten lines apart, with the
/// first copy left dangling — one edit applied to the prose and not to the
/// inventory. The review's finding 17.)*
///
/// **Every one of these is a control the design names**, and that is the test
/// they have to pass to be here. §7.16.4's ordering row is admitted on "the
/// correlation does not fall when a term is added", which is a statement about
/// four renders and cannot be made without them; §11.8.1 rule 6's own
/// instruction is that a control which cannot be rendered is not one. What is
/// **not** here is every rejected variant — the converging bundle, the
/// supersampled field, the seeded noise, the per-channel shoulder, the emission
/// floor — because a plate that carries a parameter for every rejected path is a
/// plate whose controls drift (§11.8.1 rule 1's row 27). Those live in the
/// prototype and in §7.16's amendments, with the measurement and the reason.
#[derive(Debug, Clone, Copy)]
pub(super) struct Draw {
    /// Draw the emission field.
    pub(super) field: bool,
    /// Draw the marks.
    pub(super) marks: bool,
    /// Spread the emission through the two [`HAZE`] blurs.
    pub(super) haze: bool,
    /// Add the veiling glare.
    pub(super) glare: bool,
    /// Reverse every slab's mark list — §7.16.4's order-independence control.
    pub(super) reverse: bool,
}

impl Draw {
    /// The shipped sheet: every term on.
    pub(super) const SHEET: Draw = Draw {
        field: true,
        marks: true,
        haze: true,
        glare: true,
        reverse: false,
    };

    /// The volume integral alone — §7.16.4's first stage, where the ordering is
    /// exactly 1.00000 because nothing spatial has touched it yet.
    #[cfg(test)]
    pub(super) const INTEGRAL: Draw = Draw {
        field: true,
        marks: false,
        haze: false,
        glare: false,
        reverse: false,
    };
}

/// The render: compose in linear light, encode once.
pub(super) fn render(sky: &Sky, volume: Volume, opts: &RenderOpts, draw: Draw) -> Pixmap {
    let (light, size) = compose(sky, volume, opts, draw);
    encode(&light, sky, size)
}

/// §11.11.5's ground: the black sky, its grain and its vignette, and nothing
/// else.
///
/// No transport grid is marched, because nothing reads one: the ground draws no
/// field, and a stack built to be multiplied by zero is a second of arithmetic
/// for no pixel. That makes the ground the cheapest render this plate has, which
/// matters — the flatness gate renders one per fast-set row.
pub(super) fn ground(sky: &Sky, opts: &RenderOpts) -> Pixmap {
    let edge = opts.size as usize;
    let light = [
        vec![0.0_f32; edge * edge],
        vec![0.0_f32; edge * edge],
        vec![0.0_f32; edge * edge],
    ];
    encode(&light, sky, opts.size)
}

/// Everything up to the encode: the composited linear light of the whole sheet.
///
/// **The stack is taken by value and dropped the moment the last slab is
/// integrated**, and that is a §12.1 decision rather than a stylistic one. The
/// transports are the largest allocation this plate makes — `LAYERS × (size/2)²
/// × 2 f32` is 16 bytes per canvas pixel — and holding them through the haze and
/// the glare, which need three planes and a scratch of their own, puts the peak
/// at 64 bytes per pixel against §12.1's `256 MiB + 48 bytes × size²`. That is
/// inside the allowance at 2048² and **outside it at 4096²** by about 1%.
/// Freeing them here takes the peak to the field pass's own 44 bytes per pixel,
/// which fits at every size §7.1 permits, and the cost is that a second draw of
/// the same subject marches a second grid.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines
)]
pub(super) fn compose(
    sky: &Sky,
    volume: Volume,
    opts: &RenderOpts,
    draw: Draw,
) -> ([Vec<f32>; 3], u32) {
    let size = opts.size.min(volume.size());
    let edge = size as usize;
    let ramp = HueRamp::new(sky.palette);
    let radius_px = DISC_RADIUS * f64::from(size);
    let centre = 0.5 * f64::from(size);
    let scale = f64::from(size) / f64::from(REFERENCE_SIZE);
    let pixels = edge * edge;
    let layers = volume.layers().clamp(1, LAYERS);

    let mut light = [
        vec![0.0_f32; pixels],
        vec![0.0_f32; pixels],
        vec![0.0_f32; pixels],
    ];
    // Starlight is three planes rather than one, because a star carries the ramp
    // read at **its own** offset's entropy ([`STAR_TINT`]) — the same measured
    // field and the same monotone map as the gas, at an authored amplitude, and
    // at no cost in luminance.
    let mut starlight = [
        vec![0.0_f32; pixels],
        vec![0.0_f32; pixels],
        vec![0.0_f32; pixels],
    ];
    // Transmission of everything in front of the current layer: 1.0 is clear.
    let mut clear = vec![1.0_f32; pixels];

    // Which stars sit in which slab. A star's depth is its own axis position, so
    // front-to-back is file order and means that and nothing else.
    let mut by_layer: Vec<Vec<usize>> = vec![Vec::new(); layers];
    let vaned = if draw.marks {
        super::marks::vaned(&sky.stars)
    } else {
        Vec::new()
    };
    if draw.marks {
        for (index, star) in sky.stars.iter().enumerate() {
            let slab = ((star.depth * layers as f64) as usize).min(layers - 1);
            by_layer[slab].push(index);
        }
        if draw.reverse {
            for slab in &mut by_layer {
                slab.reverse();
            }
        }
    }

    let weight = 1.0 / layers as f64;
    let per_layer_dust = DUST_DEPTH / layers as f64;
    // One slab's transmission as a function of ramp position, tabulated at the
    // ramp's own resolution: `exp(−k·(1−p)^e)` is two transcendentals per pixel
    // per layer, which at eight layers over 2.44 M disc pixels is 39 M calls a
    // render and was a fifth of the frame.
    let transmission: Vec<f64> = (0..HUE_LUT_LEN)
        .map(|index| {
            let position = index as f64 / (HUE_LUT_LEN - 1) as f64;
            libm::exp(-per_layer_dust * libm::pow(1.0 - position, DUST_EXPONENT))
        })
        .collect();
    let spacing_px = sky.spacing() * radius_px;

    // The index is the depth, and it selects from three things — the volume's
    // transports, the slab's stars and the layer count — so it stays an index.
    #[allow(clippy::needless_range_loop)]
    for layer in 0..layers {
        if draw.field {
            for slot in 0..pixels {
                let (x, y) = (slot % edge, slot / edge);
                let (u, v) = volume.source(layer, x as f64 + 0.5, y as f64 + 0.5);
                let t = sky.flow.axis_at(u, v);
                let bright = sky.field.bright_at(t);
                let position = sky.stretch.position(sky.field.entropy_at_axis(t));
                // Two scales rather than one product, and the order is the
                // prototype's: the field's own value first, the composite's
                // weight and gain second. `(ramp · bright) · (w · g)` and
                // `ramp · (bright · w · g)` are the same number in arithmetic and
                // not in `f64`, and this is the expression the prototype's
                // sixty-six digests were taken over.
                let emit = ramp
                    .at(position)
                    .scale(bright)
                    .scale(weight * EMISSION_GAIN);
                let transmitted = f64::from(clear[slot]);
                light[0][slot] += (emit.r * transmitted) as f32;
                light[1][slot] += (emit.g * transmitted) as f32;
                light[2][slot] += (emit.b * transmitted) as f32;
                // Dust is the low-entropy end of the same field: cold, dense
                // material that absorbs rather than emits. With a depth order in
                // hand it attenuates what is *behind* it, which is the
                // extinction §7.16.3 cut for want of one.
                let index = ((position.clamp(0.0, 1.0) * (HUE_LUT_LEN - 1) as f64) as usize)
                    .min(HUE_LUT_LEN - 1);
                clear[slot] = (transmitted * transmission[index]) as f32;
            }
        }
        if draw.marks {
            // A mark's colour: white taken [`STAR_TINT`] of the way toward the
            // ramp at **its own** axis position's entropy. Unit luminance either
            // way, so this cannot move a magnitude (§7.16.4).
            let tint = |t: f64| -> Rgb {
                let position = sky.stretch.position(sky.field.entropy_at_axis(t));
                Rgb::new(1.0, 1.0, 1.0).mix(ramp.at(position), STAR_TINT)
            };
            // The thunk cluster and the entry accent sit in the volume too, at
            // their own axis positions — an import table is a regular table, and
            // it reads as an open cluster wherever the depth order puts it.
            for (t, point) in &sky.thunks {
                if ((t * layers as f64) as usize).min(layers - 1) != layer {
                    continue;
                }
                splat_core(
                    &mut starlight,
                    edge,
                    centre + point.0 * radius_px,
                    centre + point.1 * radius_px,
                    THUNK_RADIUS_PX * scale,
                    tint(*t).scale(THUNK_LIGHT),
                    &clear,
                );
            }
            if let Some(t) = sky.entry {
                if ((t * layers as f64) as usize).min(layers - 1) == layer {
                    let (x, y) = sky.flow.place(MARK_ADVECTION, t, (0.5, 0.5));
                    let (cx, cy) = (centre + x * radius_px, centre + y * radius_px);
                    let colour = tint(t);
                    splat_core(
                        &mut starlight,
                        edge,
                        cx,
                        cy,
                        CORE_RADIUS_PX * scale,
                        colour.scale(ENTRY_LIGHT),
                        &clear,
                    );
                    for ray in 0..ENTRY_RAYS {
                        let angle = entry_ray_angle(ray);
                        splat_ray(
                            &mut starlight,
                            edge,
                            cx,
                            cy,
                            angle,
                            ENTRY_RAY_PX * scale,
                            SPIKE_WIDTH_PX * scale,
                            colour.scale(ENTRY_LIGHT * 0.35),
                            &clear,
                        );
                    }
                }
            }
            for index in &by_layer[layer] {
                let star = sky.stars[*index];
                let cx = centre + star.at.0 * radius_px;
                let cy = centre + star.at.1 * radius_px;
                let colour = tint(star.depth);
                let core_light = core_light(star.level);
                let halo_px = halo_px(star.level, spacing_px, scale);
                splat_core(
                    &mut starlight,
                    edge,
                    cx,
                    cy,
                    CORE_RADIUS_PX * scale,
                    colour.scale(core_light),
                    &clear,
                );
                splat_halo(
                    &mut starlight,
                    edge,
                    cx,
                    cy,
                    halo_px,
                    colour.scale(core_light * HALO_SHARE),
                    &clear,
                );
                if vaned[*index] {
                    splat_vanes(
                        &mut starlight,
                        edge,
                        cx,
                        cy,
                        halo_px * SPIKE_REACH,
                        SPIKE_WIDTH_PX * scale,
                        colour.scale(core_light * SPIKE_SHARE),
                        &clear,
                    );
                }
            }
        }
    }

    // The transports have done their work: eight planes of `(size/2)²` source
    // coordinates, freed before the haze allocates anything (see this
    // function's own docs, and §12.1).
    drop(volume);

    // The haze: two blurs of the composited gas, spreading light that has
    // already been absorbed on its way out. Marks are added after it, so a star
    // stays a point.
    if draw.field && draw.haze {
        for lane in &mut light {
            let mut summed: Vec<f32> = lane.iter().map(|v| (CORE_WEIGHT as f32) * v).collect();
            for (sigma, weight) in HAZE {
                let mut blurred = lane.clone();
                blur(&mut blurred, edge, sigma * scale);
                let weight = (weight * HAZE_WEIGHT) as f32;
                for slot in 0..pixels {
                    summed[slot] += weight * blurred[slot];
                }
            }
            *lane = summed;
        }
    }

    if draw.marks {
        for (lane, plane) in light.iter_mut().zip(&starlight) {
            for slot in 0..pixels {
                lane[slot] += plane[slot];
            }
        }
    }

    // The glare is computed from the **finished frame**, which is what keeps
    // §7.16.4's reverse-order claim true.
    if draw.glare {
        add_glare(&mut light, edge, scale);
    }

    (light, size)
}

/// The veiling glare: a broad, faint halo around everything bright, from scatter
/// in the optics (module docs).
#[allow(clippy::cast_possible_truncation)]
fn add_glare(light: &mut [Vec<f32>; 3], edge: usize, scale: f64) {
    let pixels = edge * edge;
    let mut excess = [
        vec![0.0_f32; pixels],
        vec![0.0_f32; pixels],
        vec![0.0_f32; pixels],
    ];
    // The knee is taken on **luminance** and applied as a scale to the colour, so
    // the glare of a rust-coloured region is rust-coloured and the knee itself
    // introduces no hue shift.
    for slot in 0..pixels {
        let colour = Rgb::new(
            f64::from(light[0][slot]),
            f64::from(light[1][slot]),
            f64::from(light[2][slot]),
        );
        let luma = colour.luma();
        if luma <= GLARE_KNEE {
            continue;
        }
        let share = (luma - GLARE_KNEE) / luma;
        excess[0][slot] = (colour.r * share) as f32;
        excess[1][slot] = (colour.g * share) as f32;
        excess[2][slot] = (colour.b * share) as f32;
    }
    for (lane, plane) in light.iter_mut().zip(&mut excess) {
        blur(plane, edge, GLARE_SIGMA * scale);
        for slot in 0..pixels {
            lane[slot] += (GLARE_WEIGHT as f32) * plane[slot];
        }
    }
}

/// Three box passes per axis, which is a Gaussian to within a percent and is
/// `O(1)` per pixel whatever the radius — the wide haze is 26 px at the
/// reference canvas and a direct kernel there is 157 taps.
///
/// **This is not [`tone::curve::box_blur`](crate::tone::curve::box_blur), and
/// the difference is deliberate and is debt against that module rather than a
/// licence for this one.** The foundation's blur accumulates in `f32` through a
/// running add-and-subtract and handles the frame by *shrinking* the window;
/// this one accumulates through an `f64` prefix sum per row and per column, so
/// the result does not depend on how far along the row the window has travelled
/// (§10 mechanism 3), and it *extends* the edge, which is the right answer for a
/// full-bleed sheet whose frame edge falls in the middle of the gas rather than
/// on a border. Two blurs in one tree is a place where two plates can disagree
/// about a transcendental (§7.2.6), and the repair belongs to `tone::curve`: it
/// is the module that owns the numerics, and changing its accumulator would move
/// every pixel of the two plates that already call it.
fn blur(plane: &mut [f32], edge: usize, sigma: f64) {
    if sigma <= 0.0 || !sigma.is_finite() || edge == 0 {
        return;
    }
    // Radius of the three box passes whose composition has this sigma.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let radius = (((4.0 * sigma * sigma + 1.0).sqrt() - 1.0) * 0.5)
        .round()
        .max(1.0) as usize;
    let mut scratch = vec![0.0_f32; plane.len()];
    for _ in 0..3 {
        box_pass_rows(plane, &mut scratch, edge, radius);
        transpose(&scratch, plane, edge);
        box_pass_rows(plane, &mut scratch, edge, radius);
        transpose(&scratch, plane, edge);
    }
}

/// One box pass along the rows, edges extended.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
fn box_pass_rows(source: &[f32], target: &mut [f32], edge: usize, radius: usize) {
    let mut prefix = vec![0.0_f64; edge + 1];
    for y in 0..edge {
        let row = &source[y * edge..(y + 1) * edge];
        prefix[0] = 0.0;
        for x in 0..edge {
            prefix[x + 1] = prefix[x] + f64::from(row[x]);
        }
        for x in 0..edge {
            let lo = x.saturating_sub(radius);
            let hi = (x + radius + 1).min(edge);
            // Edge extension: the samples off each end repeat the end value.
            let left = (radius - (x - lo)) as f64 * f64::from(row[0]);
            let right = ((x + radius + 1) - hi) as f64 * f64::from(row[edge - 1]);
            let inside = prefix[hi] - prefix[lo];
            target[y * edge + x] = ((left + inside + right) / (2 * radius + 1) as f64) as f32;
        }
    }
}

fn transpose(source: &[f32], target: &mut [f32], edge: usize) {
    for y in 0..edge {
        for x in 0..edge {
            target[x * edge + y] = source[y * edge + x];
        }
    }
}

/// A star core: an analytic Gaussian, written into the additive plane and
/// **attenuated by the column of dust in front of it** — which is what makes a
/// star sit *in* the volume rather than on top of it.
#[allow(clippy::cast_possible_truncation)]
fn splat_core(
    plane: &mut [Vec<f32>; 3],
    edge: usize,
    cx: f64,
    cy: f64,
    radius: f64,
    light: Rgb,
    clear: &[f32],
) {
    let reach = (radius * 3.0).max(1.0);
    let sigma = radius.max(0.35);
    for_box(edge, cx, cy, reach, |x, y, dx, dy| {
        let square = dx * dx + dy * dy;
        if square > reach * reach {
            return;
        }
        let slot = y * edge + x;
        let gain = libm::exp(-square / (2.0 * sigma * sigma)) * f64::from(clear[slot]);
        plane[0][slot] += (light.r * gain) as f32;
        plane[1][slot] += (light.g * gain) as f32;
        plane[2][slot] += (light.b * gain) as f32;
    });
}

/// A halo: the point-spread function's wings, as a **Moffat** profile
/// `(1 + r²/σ²)^−β`, clipped to a circle and tapered to zero at its own reach.
///
/// The taper is not cosmetic: an untapered cut stops at 1.2% of the peak, which
/// several hundred overlapping halos turn into a visible rectangular tiling.
///
/// **The exponent is what makes a star look photographed.** A Gaussian core
/// alone is a dot; what the eye reads as a star is the broad power-law skirt
/// around it, and the reason astronomers fit Moffat rather than Gaussian is that
/// a real point-spread function has far more light in the wings than a Gaussian
/// allows. The profile is a function of the star's own statistic and of nothing
/// else, which is §7.16.4's glow row.
#[allow(clippy::cast_possible_truncation)]
fn splat_halo(
    plane: &mut [Vec<f32>; 3],
    edge: usize,
    cx: f64,
    cy: f64,
    radius: f64,
    light: Rgb,
    clear: &[f32],
) {
    let reach = radius * HALO_REACH;
    let sigma = radius.max(0.5);
    let floor = libm::pow(1.0 + (reach * reach) / (sigma * sigma), -HALO_BETA);
    let scale = 1.0 / (1.0 - floor);
    for_box(edge, cx, cy, reach, |x, y, dx, dy| {
        let square = dx * dx + dy * dy;
        if square > reach * reach {
            return;
        }
        let slot = y * edge + x;
        let falloff = libm::pow(1.0 + square / (sigma * sigma), -HALO_BETA);
        let gain = scale * (falloff - floor) * f64::from(clear[slot]);
        plane[0][slot] += (light.r * gain) as f32;
        plane[1][slot] += (light.g * gain) as f32;
        plane[2][slot] += (light.b * gain) as f32;
    });
}

/// Four diffraction vanes — a cross, as a four-vane spider throws it.
#[allow(clippy::too_many_arguments)]
fn splat_vanes(
    plane: &mut [Vec<f32>; 3],
    edge: usize,
    cx: f64,
    cy: f64,
    reach: f64,
    width: f64,
    light: Rgb,
    clear: &[f32],
) {
    for vane in 0..4 {
        let angle = core::f64::consts::FRAC_PI_2 * f64::from(vane);
        splat_ray(plane, edge, cx, cy, angle, reach, width, light, clear);
    }
}

/// One ray: a line of light that fades along its length and across its width.
#[allow(clippy::too_many_arguments, clippy::cast_possible_truncation)]
fn splat_ray(
    plane: &mut [Vec<f32>; 3],
    edge: usize,
    cx: f64,
    cy: f64,
    angle: f64,
    reach: f64,
    width: f64,
    light: Rgb,
    clear: &[f32],
) {
    let (ux, uy) = (libm::cos(angle), libm::sin(angle));
    let sigma = width.max(0.4);
    for_box(edge, cx, cy, reach, |x, y, dx, dy| {
        let along = dx * ux + dy * uy;
        if along < 0.0 || along > reach {
            return;
        }
        let across = dx * -uy + dy * ux;
        let slot = y * edge + x;
        let taper = 1.0 - along / reach;
        let falloff = libm::exp(-(across * across) / (2.0 * sigma * sigma));
        let gain = falloff * taper * taper * f64::from(clear[slot]);
        plane[0][slot] += (light.r * gain) as f32;
        plane[1][slot] += (light.g * gain) as f32;
        plane[2][slot] += (light.b * gain) as f32;
    });
}

/// Walk the pixels of a box around a centre, handing each its offset.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn for_box(
    edge: usize,
    cx: f64,
    cy: f64,
    reach: f64,
    mut visit: impl FnMut(usize, usize, f64, f64),
) {
    if !cx.is_finite() || !cy.is_finite() || !reach.is_finite() {
        return;
    }
    let low_x = (cx - reach).floor().max(0.0) as usize;
    let low_y = (cy - reach).floor().max(0.0) as usize;
    let high_x = ((cx + reach).ceil().max(0.0) as usize).min(edge.saturating_sub(1));
    let high_y = ((cy + reach).ceil().max(0.0) as usize).min(edge.saturating_sub(1));
    for y in low_y..=high_y.max(low_y) {
        if y >= edge {
            break;
        }
        for x in low_x..=high_x.max(low_x) {
            if x >= edge {
                break;
            }
            let dx = x as f64 + 0.5 - cx;
            let dy = y as f64 + 0.5 - cy;
            visit(x, y, dx, dy);
        }
    }
}

/// A star's core light, as a function of its **level and nothing else**.
///
/// §7.16.4's glow row asks for exactly this to be checkable — "the halo radius is
/// a function of luminance alone, so it cannot smuggle in a second variable" —
/// and a function with one argument is the cheapest form of that claim.
/// `the_glow_and_the_vanes_are_functions_of_the_stars_own_level` drives both.
pub(super) fn core_light(level: f64) -> f64 {
    CORE_LIGHT_LOW + (CORE_LIGHT_HIGH - CORE_LIGHT_LOW) * libm::pow(level, CORE_EXPONENT)
}

/// A star's halo radius in pixels, from its level, the subject's mean on-screen
/// star separation and the canvas scale.
///
/// The gauge is §7.2.3 tier 1's: a family whose population scales with a
/// `Features` count is quoted against that count, here through `spacing_px`, and
/// clamped to this plate's own legibility floor and ceiling in canvas units.
pub(super) fn halo_px(level: f64, spacing_px: f64, scale: f64) -> f64 {
    (spacing_px
        * (HALO_SPACING_LOW
            + (HALO_SPACING_HIGH - HALO_SPACING_LOW) * libm::pow(level, HALO_EXPONENT)))
    .clamp(HALO_MIN_PX * scale, HALO_MAX_PX * scale)
}

/// The filmic shoulder, `1 − exp(−exposure · x)`, applied to luminance with the
/// chroma put back (module docs).
pub(super) fn shoulder(colour: Rgb) -> Rgb {
    let luma = colour.luma();
    if !luma.is_finite() || luma <= 1e-9 {
        return Rgb::new(0.0, 0.0, 0.0);
    }
    let exposed = 1.0 - libm::exp(-EXPOSURE * luma);
    let unit = colour.scale(1.0 / luma);
    let peak = unit.r.max(unit.g).max(unit.b);
    let keep = if peak > 1.0 + 1e-12 {
        ((1.0 / exposed - 1.0) / (peak - 1.0)).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let mix = |channel: f64| exposed * (1.0 - keep + keep * channel);
    Rgb::new(mix(unit.r), mix(unit.g), mix(unit.b))
}

/// Add the ground, apply the shoulder, encode once (§7.4.4).
///
/// The ground is the same for the sheet and for [`ground`] — a black sky, its
/// grain and its vignette — which is what makes §11.11.5's ink pair a comparison
/// against *this plate's own* ground rather than against a blank canvas.
///
/// *(This named `Draw::GROUND` and there is no such constant: the ground is the
/// free function beside this one, which takes no [`Draw`] at all. The review's
/// finding 9 — and it measured what the rustdoc gate can see, which is that a
/// broken link inside a **private** item is not reported by `cargo doc --no-deps`
/// in either direction, so this one was invisible to the board leg quoted as
/// covering it.)*
#[allow(clippy::cast_precision_loss)]
fn encode(light: &[Vec<f32>; 3], sky: &Sky, size: u32) -> Pixmap {
    let edge = size as usize;
    let encoder = SrgbEncoder::new();
    let mut pixmap = Pixmap::new(size, size).expect("a square canvas");
    let pixels = pixmap.pixels_mut();
    let centre = 0.5 * f64::from(size);
    let half = 0.5 * f64::from(size);
    for y in 0..edge {
        let py = (y as f64 + 0.5 - centre) / half;
        for x in 0..edge {
            let px = (x as f64 + 0.5 - centre) / half;
            let grain = GRAIN_AMPLITUDE * (0.5 + 0.5 * grain_at(sky.grain, x, y, size));
            let vignette = vignette_at(px, py);
            let slot = y * edge + x;
            let ground = grain * vignette;
            let lit = Rgb::new(
                f64::from(light[0][slot]).max(0.0) * vignette + ground,
                f64::from(light[1][slot]).max(0.0) * vignette + ground,
                f64::from(light[2][slot]).max(0.0) * vignette + ground,
            );
            let [r, g, b] = encoder.encode_rgb(shoulder(lit));
            pixels[slot] = tiny_skia::ColorU8::from_rgba(r, g, b, 255).premultiply();
        }
    }
    pixmap
}

/// The ground grain at one pixel, in `[-1, 1]` before the lift.
#[allow(clippy::cast_precision_loss)]
fn grain_at(noise: Noise, x: usize, y: usize, size: u32) -> f64 {
    noise.fbm(
        (x as f64) / f64::from(size),
        (y as f64) / f64::from(size),
        GRAIN_FREQUENCY,
        GRAIN_OCTAVES,
    )
}

/// The cubic vignette, in canvas coordinates where 1.0 is half the edge.
pub(super) fn vignette_at(x: f64, y: f64) -> f64 {
    let radius = ((x * x + y * y) / 2.0).sqrt().clamp(0.0, 1.0);
    1.0 - VIGNETTE_DEPTH * radius * radius * radius
}
