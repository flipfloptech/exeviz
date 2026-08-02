//! The scriptorium's palette (design §7.2.5, §7.11).
//!
//! **Palette provenance: authored.** §7.2.5 names this plate's palette
//! precisely — "manuscript needs lapis, vermilion, gold, iron gall and vellum
//! and nothing else" — and §7.11's Authored list repeats it. Six pigments
//! ship, not five, and the sixth is not a liberty: §7.11's own element table
//! puts `branch_count` on "the number of **white** penwork sprays", so the
//! plate cannot draw what that row specifies out of the five. §7.17's row for
//! this plate already says **6 pigments**; this PR corrects §7.2.5 and
//! §7.11's Authored line to agree with the table above them. [`PIGMENTS`] is
//! the list and `the_palette_is_six_pigments_and_their_tints` is the test.
//!
//! # What a pigment is here, and what a tint is
//!
//! A pigment is a *material* — a thing that was ground in a pot. A tint is
//! the same material laid thinner, mixed with lead white, or ground finer:
//! lapis has a pale and a deep, gold has a lit face and a shadowed one, the
//! vellum has a shade. Those are not extra pigments and they are not a
//! thirteen-anchor family; they are what a painter gets out of one pot, and
//! they are enumerated here so a reviewer can count them.
//!
//! **The plummet and the prickings are iron gall at low opacity**, not a
//! seventh pigment. A scribe ruled in lead point and this palette has no lead
//! point in it, so the rules are drawn as the palest thing the palette can
//! make: iron gall at [`RULE_ALPHA`] over vellum, which lands within a code
//! or two of the prototype's dedicated grey and costs no pigment.
//!
//! # Gamut
//!
//! Every colour here is an authored **sRGB** triple written as a
//! `0xRRGGBB` literal, so §7.4.2's gamut question is answered by
//! construction: the palette is defined in the output space and has no Oklch
//! anchor for the ±6° hue nudge or the chroma perturbation to move. That is
//! interference's position (§7.6) rather than girih's, and the test that says
//! so rather than leaving it implied is
//! `every_pigment_is_an_srgb_triple_and_no_lane_can_move_it`.

use tiny_skia::{
    Color, GradientStop, LinearGradient, Point as SkPoint, Shader, SpreadMode, Transform,
};

/// The six pigments, in the order §7.11 and §7.2.5 name them.
///
/// The strings are what the sweep and the tests print; the colours are each
/// pigment's *body* tone, the one a reader would point at and name.
pub const PIGMENTS: [(&str, u32); 6] = [
    ("lapis", 0x0024_3F8E),
    ("vermilion", 0x00B8_331E),
    ("gold", 0x00C9_9C2A),
    ("iron gall", 0x0027_1C11),
    ("vellum", 0x00E3_D2AC),
    ("lead white", 0x00F4_EEDD),
];

/// How opaque the plummet ruling is, as a fraction of iron gall.
pub const RULE_ALPHA: f64 = 0.22;

/// How opaque a pricking is — a pin hole shows the desk through the skin, so
/// it is darker than the rule it lines up with.
pub const PRICK_ALPHA: f64 = 0.40;

fn rgb(value: u32) -> Color {
    #[allow(clippy::cast_possible_truncation)]
    Color::from_rgba8(
        ((value >> 16) & 0xFF) as u8,
        ((value >> 8) & 0xFF) as u8,
        (value & 0xFF) as u8,
        255,
    )
}

// --- vellum: the support ----------------------------------------------------

/// The skin.
#[must_use]
pub fn vellum() -> Color {
    rgb(PIGMENTS[4].1)
}

/// The warm side of the same skin — a leaf is never one colour.
#[must_use]
pub fn vellum_warm() -> Color {
    rgb(0x00D6_BE8E)
}

/// Where the leaf cockles, is handled, and turns into the binding.
#[must_use]
pub fn vellum_shade() -> Color {
    rgb(0x00AE_9363)
}

/// A hair follicle: the freckle that says skin rather than paper.
#[must_use]
pub fn vellum_follicle() -> Color {
    fade(vellum_shade(), 0.19)
}

// --- iron gall: the body hand ----------------------------------------------

/// Iron gall, oxidised to a warm brown-black.
#[must_use]
pub fn iron_gall() -> Color {
    rgb(PIGMENTS[3].1)
}

/// The same ink after it has browned — a pen runs dark from the dip and dries
/// rusty before the next one, which is §7.11's "body ink varying line to line".
#[must_use]
pub fn rusty() -> Color {
    rgb(0x004E_341B)
}

/// The plummet ruling: iron gall at [`RULE_ALPHA`], not a seventh pigment.
#[must_use]
pub fn rule() -> Color {
    fade(iron_gall(), RULE_ALPHA)
}

/// A pricking: the same ink at [`PRICK_ALPHA`].
#[must_use]
pub fn prick() -> Color {
    fade(iron_gall(), PRICK_ALPHA)
}

// --- vermilion --------------------------------------------------------------

/// Vermilion — rubrics, versals, the punctus.
#[must_use]
pub fn vermilion() -> Color {
    rgb(PIGMENTS[1].1)
}

/// Vermilion ground thicker, for a modelled panel's dark side.
#[must_use]
pub fn vermilion_deep() -> Color {
    rgb(0x008C_2416)
}

// --- lapis ------------------------------------------------------------------

/// Ultramarine, ground lapis.
#[must_use]
pub fn lapis() -> Color {
    rgb(PIGMENTS[0].1)
}

/// The same stone ground coarser: darker, for a panel's shadowed side.
#[must_use]
pub fn lapis_deep() -> Color {
    rgb(0x0015_2760)
}

/// Lapis lightened with lead white, which is how a painter gets a lit face.
#[must_use]
pub fn lapis_pale() -> Color {
    rgb(0x005B_76B8)
}

// --- lead white -------------------------------------------------------------

/// Lead white — filigree, penwork sprays, the lit sliver on a leaf.
#[must_use]
pub fn white() -> Color {
    rgb(PIGMENTS[5].1)
}

// --- gold -------------------------------------------------------------------

/// Shell gold / burnished leaf.
#[must_use]
pub fn gold() -> Color {
    rgb(PIGMENTS[2].1)
}

/// The lit face of a burnished leaf.
#[must_use]
pub fn gold_lit() -> Color {
    rgb(0x00F6_E4A4)
}

/// Its shadowed face.
#[must_use]
pub fn gold_dark() -> Color {
    rgb(0x008A_6314)
}

/// The fine dark line every leafed area is bounded by — iron gall thinned
/// with the gold's own shadow, which is how a gilder stops the leaf bleeding.
#[must_use]
pub fn gold_edge() -> Color {
    rgb(0x004A_330D)
}

/// Burnished leaf: a warm metallic ramp across the given box, with the
/// highlight offset by `phase` so neighbouring leaves do not read as one
/// sheet.
#[must_use]
pub fn leaf(x0: f64, y0: f64, x1: f64, y1: f64, phase: f64) -> Shader<'static> {
    let lit = 0.22 + 0.5 * phase.clamp(0.0, 1.0);
    #[allow(clippy::cast_possible_truncation)]
    let stops = vec![
        GradientStop::new(0.0, gold_dark()),
        GradientStop::new((lit - 0.2).clamp(0.02, 0.9) as f32, gold()),
        GradientStop::new(lit.clamp(0.05, 0.95) as f32, gold_lit()),
        GradientStop::new((lit + 0.22).clamp(0.1, 0.98) as f32, gold()),
        GradientStop::new(1.0, gold_dark()),
    ];
    linear(x0, y0, x1, y1, stops).unwrap_or(Shader::SolidColor(gold()))
}

/// A two-stop ramp between two tints — the modelled lapis and vermilion
/// grounds and the acanthus, which are always laid in light-to-dark.
#[must_use]
pub fn ramp(x0: f64, y0: f64, x1: f64, y1: f64, from: Color, to: Color) -> Shader<'static> {
    let stops = vec![GradientStop::new(0.0, from), GradientStop::new(1.0, to)];
    linear(x0, y0, x1, y1, stops).unwrap_or(Shader::SolidColor(from))
}

fn linear(x0: f64, y0: f64, x1: f64, y1: f64, stops: Vec<GradientStop>) -> Option<Shader<'static>> {
    #[allow(clippy::cast_possible_truncation)]
    LinearGradient::new(
        SkPoint::from_xy(x0 as f32, y0 as f32),
        SkPoint::from_xy(x1 as f32, y1 as f32),
        stops,
        SpreadMode::Pad,
        Transform::identity(),
    )
}

/// Mix two tints; `t = 0` is `a`.
#[must_use]
pub fn mix(a: Color, b: Color, t: f64) -> Color {
    #[allow(clippy::cast_possible_truncation)]
    let t = t.clamp(0.0, 1.0) as f32;
    Color::from_rgba(
        a.red() + (b.red() - a.red()) * t,
        a.green() + (b.green() - a.green()) * t,
        a.blue() + (b.blue() - a.blue()) * t,
        a.alpha() + (b.alpha() - a.alpha()) * t,
    )
    .unwrap_or(a)
}

/// The same colour laid thinner.
#[must_use]
pub fn fade(color: Color, alpha: f64) -> Color {
    let mut out = color;
    #[allow(clippy::cast_possible_truncation)]
    out.set_alpha((alpha.clamp(0.0, 1.0) as f32) * color.alpha());
    out
}
