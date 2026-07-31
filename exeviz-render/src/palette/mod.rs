//! The eight Oklch palette families (design §7.4.2) and the entropy ramp
//! (§7.4.3).
//!
//! # Structure (normative) and values (not yet)
//!
//! §7.4.2 fixes the *structure*: eight families, each defining four near-black
//! background variants (lane 7), **13 byte-class anchors**, **13 `SectionKind`
//! anchors** — the two sets are independent; the counts coincide and the
//! meanings do not — a two-stop entropy ramp, a 16-entry opclass tint table,
//! and an accent. Family selection is sketch lane 0, the ±6° hue nudge is lane
//! 1, and the `"palette"` layer seed perturbs chroma by a bounded ±0.01 C.
//! All of that is implemented here and is final.
//!
//! **The anchor values themselves are placeholders** (Resolved Question 2).
//! They are a defensible first cut chosen on screen; the design schedules a
//! print proof of all eight families at 2048², user sign-off per family, and a
//! freeze **before PR 10 cuts its first golden images** — so replacing the
//! numbers in [`families`] costs no `PLATE_VERSION` churn. Every table in that
//! module carries the same warning, because that is where someone will look.
//!
//! # Determinism
//!
//! Oklch → sRGB goes through `palette` 0.7 built `default-features = false,
//! features = ["libm"]`, so the `cbrt`/`powf` in the Oklab and sRGB-encoding
//! transforms run on the pure-Rust `libm` crate rather than the host libc
//! (§2.3, §10.11) — the exact dependency form is asserted by a CI probe,
//! because clippy cannot see a dependency's internal `std` calls. Our own
//! math here is IEEE-exact (`+`, `−`, `×`, `÷`) apart from the ramp weight,
//! which calls `libm::pow` directly.

pub mod families;

mod convert;

use exeviz_core::features::{ByteClass, Features, OpClass, SectionKind};

use crate::seed::{LayerNoise, PlateSeeds, SketchParams, LAYER_PALETTE};

pub use convert::GAMUT_SEARCH_STEPS;
pub use families::{Family, FamilyData};

/// Number of byte-class anchors per family — §3.6's 13 classes.
pub const BYTE_CLASS_ANCHORS: usize = 13;

/// Number of `SectionKind` anchors per family — §3.3's 13 kinds (§7.4.2).
pub const SECTION_KIND_ANCHORS: usize = 13;

/// Number of opclass tint entries per family — §14.2's 16 classes.
pub const OPCLASS_TINTS: usize = 16;

/// Number of near-black background variants per family (sketch lane 7).
pub const BACKGROUND_VARIANTS: usize = 4;

/// Bound on the `"palette"` layer's chroma perturbation, in Oklch C (§7.4.2).
pub const CHROMA_JITTER: f64 = 0.01;

/// The entropy-ramp mix exponent (§7.4.3): `(e_q / 4096)^1.6`.
pub const ENTROPY_RAMP_EXPONENT: f64 = 1.6;

/// Full-scale quantized entropy — `ENTROPY_Q_MAX` from §3.4, as a float
/// divisor.
const ENTROPY_Q_FULL: f64 = 4096.0;

/// Every [`SectionKind`], in the order this module's anchor tables use.
///
/// `SectionKind` is a schema enum without an `ALL` of its own, and the anchor
/// tables are positional, so the order is pinned here and tested against the
/// enum's own ordering.
pub const SECTION_KINDS: [SectionKind; SECTION_KIND_ANCHORS] = [
    SectionKind::Code,
    SectionKind::Data,
    SectionKind::Rodata,
    SectionKind::Bss,
    SectionKind::ImportTable,
    SectionKind::ExportTable,
    SectionKind::Relocations,
    SectionKind::Resources,
    SectionKind::DebugInfo,
    SectionKind::Symbols,
    SectionKind::Strings,
    SectionKind::Header,
    SectionKind::Other,
];

/// Position of a [`SectionKind`] in [`SECTION_KINDS`] and in every family's
/// `section_kind` table.
#[must_use]
pub fn section_kind_index(kind: SectionKind) -> usize {
    match kind {
        SectionKind::Code => 0,
        SectionKind::Data => 1,
        SectionKind::Rodata => 2,
        SectionKind::Bss => 3,
        SectionKind::ImportTable => 4,
        SectionKind::ExportTable => 5,
        SectionKind::Relocations => 6,
        SectionKind::Resources => 7,
        SectionKind::DebugInfo => 8,
        SectionKind::Symbols => 9,
        SectionKind::Strings => 10,
        SectionKind::Header => 11,
        SectionKind::Other => 12,
    }
}

/// A color in Oklch: perceptual lightness, chroma, hue in degrees.
///
/// Oklch is the palette's working space because ramps and hue nudges stay
/// perceptually even in it (Key Decision 14). Conversion to sRGB happens once,
/// at draw time, through [`Oklch::to_color`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Oklch {
    /// Perceptual lightness, `0.0` (black) to `1.0` (white).
    pub l: f64,
    /// Chroma; `0.0` is neutral grey. sRGB runs out somewhere near `0.33`.
    pub chroma: f64,
    /// Hue angle in degrees; wrapped into `[0, 360)` on construction of
    /// derived colors.
    pub hue_deg: f64,
}

impl Oklch {
    /// A color, as written in the family tables.
    #[must_use]
    pub const fn new(l: f64, chroma: f64, hue_deg: f64) -> Self {
        Oklch { l, chroma, hue_deg }
    }

    /// The same color with its hue rotated by `degrees` (§7.4.2's lane-1 nudge
    /// and §7.3.5's opclass tint both land here).
    #[must_use]
    pub fn rotate_hue(self, degrees: f64) -> Self {
        Oklch {
            hue_deg: wrap_degrees(self.hue_deg + degrees),
            ..self
        }
    }

    /// The same color with `delta` added to its chroma, floored at neutral.
    #[must_use]
    pub fn shift_chroma(self, delta: f64) -> Self {
        Oklch {
            chroma: (self.chroma + delta).max(0.0),
            ..self
        }
    }

    /// The same color with `delta` added to its lightness, clamped to `[0, 1]`.
    #[must_use]
    pub fn shift_lightness(self, delta: f64) -> Self {
        Oklch {
            l: (self.l + delta).clamp(0.0, 1.0),
            ..self
        }
    }

    /// The same color with its chroma scaled.
    #[must_use]
    pub fn scale_chroma(self, factor: f64) -> Self {
        Oklch {
            chroma: (self.chroma * factor).max(0.0),
            ..self
        }
    }

    /// Linear interpolation toward `other`, hue along the shorter arc.
    ///
    /// `t` is clamped to `[0, 1]`. All four operations are IEEE-exact basic
    /// arithmetic; the shorter-arc rule makes the result independent of how
    /// either hue happens to be spelled (10° vs 370°).
    #[must_use]
    pub fn mix(self, other: Oklch, t: f64) -> Self {
        let t = t.clamp(0.0, 1.0);
        let delta_hue = signed_hue_delta(self.hue_deg, other.hue_deg);
        Oklch {
            l: self.l + (other.l - self.l) * t,
            chroma: self.chroma + (other.chroma - self.chroma) * t,
            hue_deg: wrap_degrees(self.hue_deg + delta_hue * t),
        }
    }

    /// sRGB bytes for this color, gamut-mapped (§7.4.2).
    #[must_use]
    pub fn to_srgb8(self) -> [u8; 3] {
        convert::to_srgb8(self)
    }

    /// An opaque tiny-skia color.
    #[must_use]
    pub fn to_color(self) -> tiny_skia::Color {
        self.to_color_alpha(1.0)
    }

    /// A tiny-skia color at `alpha` (clamped to `[0, 1]`).
    #[must_use]
    pub fn to_color_alpha(self, alpha: f64) -> tiny_skia::Color {
        let [r, g, b] = self.to_srgb8();
        tiny_skia::Color::from_rgba8(r, g, b, convert::quantize_u8(alpha))
    }
}

/// Is this colour inside sRGB with no gamut mapping at all? (§7.4.2.)
///
/// Test-only, and `pub(crate)` so that a **plate's own authored palette** can be
/// held to the same guard as the eight families: "every anchor of every family
/// **and every authored palette in `plates/*/`** stays inside sRGB at all 25 hue
/// nudges lane 1 can produce and at the chroma perturbation's bound". An anchor
/// that needs mapping is drawn desaturated, so the value someone signs off in
/// print would not be the value drawn.
///
/// Adding it is not a [`FOUNDATION_VERSION`](crate::FOUNDATION_VERSION) event:
/// a `#[cfg(test)]` item is not compiled into a shipping build, so it provably
/// cannot move a pixel in any plate (PR plan, Phase A item 3).
#[cfg(test)]
pub(crate) fn is_in_gamut(color: Oklch) -> bool {
    convert::is_in_gamut(color)
}

/// Wrap an angle into `[0, 360)`.
///
/// `rem_euclid` is exact remainder arithmetic, not a transcendental.
#[must_use]
pub fn wrap_degrees(degrees: f64) -> f64 {
    let wrapped = degrees.rem_euclid(360.0);
    // rem_euclid can return exactly 360.0 for tiny negative inputs.
    if wrapped < 360.0 {
        wrapped
    } else {
        0.0
    }
}

/// The shorter-arc difference `to − from`, in `(-180, 180]`.
#[must_use]
pub fn signed_hue_delta(from: f64, to: f64) -> f64 {
    let delta = wrap_degrees(to - from);
    if delta > 180.0 {
        delta - 360.0
    } else {
        delta
    }
}

/// The entropy ramp's mix weight for a quantized entropy value (§7.4.3).
///
/// `(e_q / 4096)^1.6`, the one transcendental on this path — through
/// `libm::pow`, never `f64::powf` (§10.11). The exponent biases emphasis
/// toward genuinely high-entropy regions instead of washing everything amber.
#[must_use]
pub fn entropy_weight(entropy_q: u16) -> f64 {
    let normalized = (f64::from(entropy_q) / ENTROPY_Q_FULL).clamp(0.0, 1.0);
    libm::pow(normalized, ENTROPY_RAMP_EXPONENT)
}

/// Where a resolved anchor's chroma perturbation comes from (§7.4.2).
///
/// Indices into the `"palette"` layer's noise are **slots, not positions**: a
/// byte-class anchor's jitter depends on which class it is, so adding an
/// anchor set later cannot re-roll the ones that exist (§6.3). The bases are
/// spaced so each set can grow without colliding.
mod slot {
    /// Background variants: `BACKGROUND + variant`.
    pub(super) const BACKGROUND: u64 = 0;
    /// Byte-class anchors: `BYTE_CLASS + class index`.
    pub(super) const BYTE_CLASS: u64 = 100;
    /// `SectionKind` anchors: `SECTION_KIND + kind index`.
    pub(super) const SECTION_KIND: u64 = 200;
    /// Entropy ramp: `RAMP + stop` (0 = low, 1 = high).
    pub(super) const RAMP: u64 = 300;
    /// The accent color.
    pub(super) const ACCENT: u64 = 400;

    /// Every base, for the test that holds them apart.
    ///
    /// The 100-slot spacing is load-bearing, not tidiness: if two sets
    /// overlapped, anchor *i* of each would draw the *same* chroma jitter from
    /// the same index — exactly the coupling §6.3's indexing exists to
    /// prevent, and invisible without a test, because each set on its own
    /// still looks perturbed.
    #[cfg(test)]
    pub(super) const ALL: [(&str, u64); 5] = [
        ("background", BACKGROUND),
        ("byte_class", BYTE_CLASS),
        ("section_kind", SECTION_KIND),
        ("ramp", RAMP),
        ("accent", ACCENT),
    ];
}

/// One family, resolved for one binary: hue-nudged, chroma-perturbed, with the
/// background variant already chosen (§7.4.2).
///
/// Everything a plate draws with comes from here. Resolution happens once per
/// render — the anchors are then plain data, so a plate that colors four
/// million tapestry cells does 26 conversions' worth of work, not four
/// million.
#[derive(Debug, Clone, PartialEq)]
pub struct Palette {
    family: Family,
    background_variant: usize,
    background: Oklch,
    byte_class: [Oklch; BYTE_CLASS_ANCHORS],
    section_kind: [Oklch; SECTION_KIND_ANCHORS],
    ramp_low: Oklch,
    ramp_high: Oklch,
    accent: Oklch,
    opclass_tint_deg: [f64; OPCLASS_TINTS],
}

impl Palette {
    /// Resolve a family for a binary (§7.4.2).
    ///
    /// * `background_variant` — sketch lane 7, taken modulo 4.
    /// * `hue_nudge_deg` — sketch lane 1, ±6°, applied to every anchor so the
    ///   family stays internally consistent.
    /// * `noise` — the `"palette"` layer's indexed noise; supplies each
    ///   anchor's bounded ±0.01 C chroma perturbation.
    #[must_use]
    pub fn resolve(
        family: Family,
        background_variant: usize,
        hue_nudge_deg: f64,
        noise: LayerNoise,
    ) -> Self {
        let data = family.data();
        let variant = background_variant % BACKGROUND_VARIANTS;
        let nudge = |color: Oklch, slot: u64| {
            color
                .rotate_hue(hue_nudge_deg)
                .shift_chroma(noise.amplitude(slot, CHROMA_JITTER))
        };

        let mut byte_class = data.byte_class;
        for (index, anchor) in byte_class.iter_mut().enumerate() {
            *anchor = nudge(*anchor, slot::BYTE_CLASS + index as u64);
        }
        let mut section_kind = data.section_kind;
        for (index, anchor) in section_kind.iter_mut().enumerate() {
            *anchor = nudge(*anchor, slot::SECTION_KIND + index as u64);
        }

        Palette {
            family,
            background_variant: variant,
            background: nudge(data.backgrounds[variant], slot::BACKGROUND + variant as u64),
            byte_class,
            section_kind,
            ramp_low: nudge(data.ramp[0], slot::RAMP),
            ramp_high: nudge(data.ramp[1], slot::RAMP + 1),
            accent: nudge(data.accent, slot::ACCENT),
            opclass_tint_deg: data.opclass_tint_deg,
        }
    }

    /// Resolve the palette §6.4's lane table selects, with `noise` from the
    /// `"palette"` layer.
    #[must_use]
    pub fn from_sketch(params: SketchParams, noise: LayerNoise) -> Self {
        Palette::resolve(
            Family::from_index(params.palette_family),
            params.background_variant,
            params.hue_nudge_deg(),
            noise,
        )
    }

    /// The palette for one render: lanes from `features`, chroma perturbation
    /// from this plate's `"palette"` layer seed.
    #[must_use]
    pub fn for_plate(features: &Features, seeds: &PlateSeeds) -> Self {
        Palette::from_sketch(
            SketchParams::from_features(features),
            seeds.noise(LAYER_PALETTE),
        )
    }

    /// Which family this is.
    #[must_use]
    pub fn family(&self) -> Family {
        self.family
    }

    /// Which of the four near-black variants was selected (lane 7).
    #[must_use]
    pub fn background_variant(&self) -> usize {
        self.background_variant
    }

    /// The flat near-black field the whole plate sits on (§7.4.2).
    #[must_use]
    pub fn background(&self) -> Oklch {
        self.background
    }

    /// The accent used for outlines and furniture rules (§7.3.6, §7.4.5).
    #[must_use]
    pub fn accent(&self) -> Oklch {
        self.accent
    }

    /// The anchor for one of §3.6's byte classes (tapestry cell coloring).
    #[must_use]
    pub fn byte_class(&self, class: ByteClass) -> Oklch {
        self.byte_class[class.index()]
    }

    /// The anchor for one of §3.3's section kinds (mandala ring 1, furniture
    /// kind glyphs). Independent of the byte-class set (§7.4.2).
    #[must_use]
    pub fn section_kind(&self, kind: SectionKind) -> Oklch {
        self.section_kind[section_kind_index(kind)]
    }

    /// The ramp's muted low stop (§7.4.3).
    #[must_use]
    pub fn ramp_low(&self) -> Oklch {
        self.ramp_low
    }

    /// The ramp's hot high stop (§7.4.3).
    #[must_use]
    pub fn ramp_high(&self) -> Oklch {
        self.ramp_high
    }

    /// The ramp color for a quantized entropy value (§7.4.3).
    #[must_use]
    pub fn entropy_color(&self, entropy_q: u16) -> Oklch {
        self.ramp_low.mix(self.ramp_high, entropy_weight(entropy_q))
    }

    /// A base color pulled `weight` of the way toward the ramp's hot stop —
    /// the tapestry's entropy modulation (§7.3.5) and the mandala's ring-2
    /// intensity (§7.2.2).
    #[must_use]
    pub fn toward_hot(&self, base: Oklch, entropy_q: u16) -> Oklch {
        base.mix(self.ramp_high, entropy_weight(entropy_q))
    }

    /// The hue rotation this family applies for an opcode class (§7.3.5).
    #[must_use]
    pub fn opclass_tint_deg(&self, class: OpClass) -> f64 {
        self.opclass_tint_deg[class.index()]
    }

    /// `base`, tinted by an opcode class (§7.3.5's cell tint).
    #[must_use]
    pub fn tint(&self, base: Oklch, class: OpClass) -> Oklch {
        base.rotate_hue(self.opclass_tint_deg(class))
    }
}

#[cfg(test)]
mod tests {
    use crate::seed::HUE_NUDGE_MODULUS;

    use super::*;

    fn noise() -> LayerNoise {
        LayerNoise::from_u64(0x5eed_0000_0000_0001)
    }

    #[test]
    fn every_family_defines_every_anchor_set() {
        // §7.4.2 is explicit that both 13-anchor sets exist and are
        // independent; a family that forgot one would draw silently wrong.
        for family in Family::ALL {
            let data = family.data();
            assert_eq!(data.backgrounds.len(), BACKGROUND_VARIANTS);
            assert_eq!(data.byte_class.len(), BYTE_CLASS_ANCHORS);
            assert_eq!(data.section_kind.len(), SECTION_KIND_ANCHORS);
            assert_eq!(data.opclass_tint_deg.len(), OPCLASS_TINTS);
            assert_eq!(data.ramp.len(), 2);
            assert_eq!(data.name, family.name());
        }
    }

    #[test]
    fn anchor_values_are_inside_oklch_bounds() {
        for family in Family::ALL {
            let data = family.data();
            let all = data
                .backgrounds
                .iter()
                .chain(data.byte_class.iter())
                .chain(data.section_kind.iter())
                .chain(data.ramp.iter())
                .chain(core::iter::once(&data.accent));
            for anchor in all {
                assert!(
                    (0.0..=1.0).contains(&anchor.l),
                    "{}: lightness {} out of range",
                    data.name,
                    anchor.l
                );
                assert!(
                    (0.0..=0.37).contains(&anchor.chroma),
                    "{}: chroma {} beyond anything sRGB can hold",
                    data.name,
                    anchor.chroma
                );
                assert!(
                    (0.0..360.0).contains(&anchor.hue_deg),
                    "{}: hue {} not wrapped",
                    data.name,
                    anchor.hue_deg
                );
            }
            for rotation in data.opclass_tint_deg {
                assert!(
                    (-90.0..=90.0).contains(&rotation),
                    "{}: opclass tint {rotation}° is not a *small* rotation",
                    data.name
                );
            }
        }
    }

    /// Every anchor of every family, named for the failure message.
    fn all_anchors() -> Vec<(&'static str, String, Oklch)> {
        let mut anchors = Vec::new();
        for family in Family::ALL {
            let data = family.data();
            for (index, anchor) in data.backgrounds.iter().enumerate() {
                anchors.push((data.name, format!("background[{index}]"), *anchor));
            }
            for (index, anchor) in data.byte_class.iter().enumerate() {
                anchors.push((
                    data.name,
                    format!("byte_class[{index}] {:?}", ByteClass::ALL[index]),
                    *anchor,
                ));
            }
            for (index, anchor) in data.section_kind.iter().enumerate() {
                anchors.push((
                    data.name,
                    format!("section_kind[{index}] {:?}", SECTION_KINDS[index]),
                    *anchor,
                ));
            }
            anchors.push((data.name, "ramp[0]".to_owned(), data.ramp[0]));
            anchors.push((data.name, "ramp[1]".to_owned(), data.ramp[1]));
            anchors.push((data.name, "accent".to_owned(), data.accent));
        }
        anchors
    }

    #[test]
    fn every_anchor_is_in_gamut_after_the_nudge_and_the_jitter() {
        // The guard on Resolved Question 2's freeze. An out-of-gamut anchor is
        // not a crash and not even a visible defect — the converter reduces
        // its chroma and keeps the hue — which is exactly why it needs a test:
        // the value someone signs off in print would not be the value drawn.
        //
        // The space is covered rather than sampled, which matters because the
        // sRGB boundary is not monotone in hue and a future edit (the print
        // proof) is precisely what this has to survive:
        //
        // * **Hue: exhaustive.** §6.4 quantizes lane 1's nudge to half-degree
        //   steps in `[-6, +6]`, so there are exactly 25 reachable values and
        //   all 25 are tried.
        // * **Chroma: covered by its bound.** For a fixed lightness and hue
        //   the in-gamut chromas are an interval `[0, C_max]`, so an anchor
        //   that survives `+CHROMA_JITTER` survives every smaller
        //   perturbation. `LayerNoise::signed` is half-open on `[-1, 1)`, so
        //   `+CHROMA_JITTER` is a strict upper bound on what can be drawn.
        //   The other two values are kept as cheap insurance against that
        //   argument being wrong.
        let hue_nudges: Vec<f64> = (0..HUE_NUDGE_MODULUS)
            .map(|lane| SketchParams::from_sketch(&[0, lane, 0, 0, 0, 0, 0, 0]).hue_nudge_deg())
            .collect();
        assert_eq!(
            hue_nudges.len(),
            25,
            "lane 1 has 25 reachable values (§6.4)"
        );

        let mut offenders = Vec::new();
        for (family, name, anchor) in all_anchors() {
            for hue_nudge in hue_nudges.iter().copied() {
                for chroma_jitter in [-CHROMA_JITTER, 0.0, CHROMA_JITTER] {
                    let drawn = anchor.rotate_hue(hue_nudge).shift_chroma(chroma_jitter);
                    if !convert::is_in_gamut(drawn) {
                        offenders.push(format!(
                            "{family}::{name} L{:.3} C{:.3} h{:.1} at nudge {hue_nudge:+}° \
                             jitter {chroma_jitter:+.3}",
                            anchor.l, anchor.chroma, anchor.hue_deg
                        ));
                    }
                }
            }
        }
        assert!(
            offenders.is_empty(),
            "{} anchor/perturbation combinations leave sRGB and would be drawn \
             desaturated:\n  {}",
            offenders.len(),
            offenders.join("\n  ")
        );
    }

    #[test]
    fn the_hue_axis_of_the_gamut_guard_is_the_whole_lane() {
        // If lane 1 ever gains a value the guard does not try, the guard has
        // quietly become a sample again.
        let reachable: std::collections::BTreeSet<i64> = (0..HUE_NUDGE_MODULUS)
            .map(|lane| {
                i64::from(
                    SketchParams::from_sketch(&[0, lane, 0, 0, 0, 0, 0, 0]).hue_nudge_half_deg,
                )
            })
            .collect();
        assert_eq!(reachable.len(), 25);
        assert_eq!(reachable.iter().next(), Some(&-12));
        assert_eq!(reachable.iter().next_back(), Some(&12));
    }

    #[test]
    fn the_gamut_test_would_notice_an_out_of_gamut_anchor() {
        // …and the test above is not vacuous: this is what it is looking for.
        assert!(!convert::is_in_gamut(Oklch::new(0.75, 0.30, 150.0)));
        assert!(convert::is_in_gamut(Oklch::new(0.75, 0.05, 150.0)));
    }

    #[test]
    fn backgrounds_are_near_black() {
        // §7.4.2: "flat near-black warm charcoal fill (… Oklch L ≈ 0.13)".
        for family in Family::ALL {
            for background in family.data().backgrounds {
                assert!(
                    (0.05..=0.20).contains(&background.l),
                    "{}: background L {} is not near-black",
                    family.name(),
                    background.l
                );
                assert!(background.chroma <= 0.05);
            }
        }
    }

    #[test]
    fn ramp_runs_muted_to_hot() {
        // §7.4.3: low stop L ≈ 0.55 C ≈ 0.04, high stop L ≈ 0.75 C ≈ 0.14.
        for family in Family::ALL {
            let [low, high] = family.data().ramp;
            assert!(low.l < high.l, "{}: ramp must brighten", family.name());
            assert!(
                low.chroma < high.chroma,
                "{}: ramp must saturate",
                family.name()
            );
        }
    }

    #[test]
    fn families_are_visually_distinct() {
        // A family whose Code anchor lands on another's is not a family. This
        // is the one property the placeholder values must already have.
        let codes: Vec<[u8; 3]> = Family::ALL
            .iter()
            .map(|family| family.data().byte_class[ByteClass::Code.index()].to_srgb8())
            .collect();
        for (i, left) in codes.iter().enumerate() {
            for (j, right) in codes.iter().enumerate().skip(i + 1) {
                let distance: i32 = left
                    .iter()
                    .zip(right.iter())
                    .map(|(a, b)| (i32::from(*a) - i32::from(*b)).abs())
                    .sum();
                assert!(
                    distance > 24,
                    "families {} and {} share a Code anchor (L1 distance {distance})",
                    Family::ALL[i].name(),
                    Family::ALL[j].name()
                );
            }
        }
    }

    #[test]
    fn section_kind_table_covers_the_enum_in_order() {
        for (index, kind) in SECTION_KINDS.into_iter().enumerate() {
            assert_eq!(section_kind_index(kind), index);
        }
        // Declaration order of the schema enum is the table's order.
        let mut sorted = SECTION_KINDS;
        sorted.sort_unstable();
        assert_eq!(sorted, SECTION_KINDS);
    }

    #[test]
    fn resolution_is_a_pure_function_of_its_inputs() {
        let a = Palette::resolve(Family::Ember, 2, 3.5, noise());
        let b = Palette::resolve(Family::Ember, 2, 3.5, noise());
        assert_eq!(a, b);
        let different_seed = Palette::resolve(Family::Ember, 2, 3.5, LayerNoise::from_u64(9));
        assert_ne!(a, different_seed, "the palette layer seed must matter");
    }

    #[test]
    fn chroma_perturbation_stays_inside_its_bound() {
        for family in Family::ALL {
            let resolved = Palette::resolve(family, 0, 0.0, noise());
            let data = family.data();
            for (index, anchor) in data.byte_class.iter().enumerate() {
                let delta = resolved.byte_class[index].chroma - anchor.chroma;
                assert!(
                    delta.abs() <= CHROMA_JITTER + f64::EPSILON,
                    "{}: chroma moved by {delta}, bound is ±{CHROMA_JITTER}",
                    data.name
                );
            }
        }
    }

    #[test]
    fn slot_bases_cannot_collide() {
        // Structural: every base is at least as far from its neighbour as the
        // largest set is long, so no set can ever reach into the next.
        let largest = BYTE_CLASS_ANCHORS
            .max(SECTION_KIND_ANCHORS)
            .max(BACKGROUND_VARIANTS) as u64;
        for (name_a, base_a) in slot::ALL {
            for (name_b, base_b) in slot::ALL {
                if name_a == name_b {
                    continue;
                }
                let gap = base_a.abs_diff(base_b);
                assert!(
                    gap >= largest,
                    "slot bases {name_a} ({base_a}) and {name_b} ({base_b}) are {gap} apart, \
                     which is less than the largest anchor set ({largest})"
                );
            }
        }
    }

    #[test]
    fn the_two_anchor_sets_draw_independent_jitter() {
        // Behavioural companion to the test above, and the one that fails if
        // a slot base is moved onto another: byte class *i* and section kind
        // *i* must not share a perturbation.
        let palette = Palette::resolve(Family::Verdigris, 0, 0.0, noise());
        let data = Family::Verdigris.data();
        let mut shared = 0;
        for index in 0..BYTE_CLASS_ANCHORS {
            let byte_delta = palette.byte_class[index].chroma - data.byte_class[index].chroma;
            let kind_delta = palette.section_kind[index].chroma - data.section_kind[index].chroma;
            if byte_delta.to_bits() == kind_delta.to_bits() {
                shared += 1;
            }
        }
        assert_eq!(
            shared, 0,
            "{shared} of {BYTE_CLASS_ANCHORS} anchor pairs share a jitter draw — the byte-class \
             and SectionKind slot ranges have collided (§6.3)"
        );
    }

    #[test]
    fn the_entropy_denominator_is_the_full_scale_quantum() {
        // ENTROPY_Q_FULL is §3.4's ENTROPY_Q_MAX as a divisor; off by one and
        // every ramp colour in every plate shifts. The behavioural pin is that
        // 4095 is *not* full scale.
        assert_eq!(ENTROPY_Q_FULL.to_bits(), 4096.0_f64.to_bits());
        assert_eq!(entropy_weight(4096).to_bits(), 1.0_f64.to_bits());
        assert!(
            entropy_weight(4095) < 1.0,
            "q = 4095 must not saturate the ramp"
        );
    }

    #[test]
    fn the_gamut_search_depth_is_the_documented_one() {
        // §7.4.2's fixed-step bisection (§10 mechanism 4). 12 halvings resolve
        // the chroma scale to 1/4096, well under one 8-bit code.
        assert_eq!(GAMUT_SEARCH_STEPS, 12);
    }

    #[test]
    fn perturbing_one_anchor_does_not_move_another() {
        // The point of slot-indexed noise (§6.3): anchors are addressed by
        // identity, so the byte-class set and the SectionKind set cannot
        // shuffle each other, whatever order they are resolved in.
        let palette = Palette::resolve(Family::Tidal, 1, 0.0, noise());
        let expected_code = Family::Tidal.data().byte_class[ByteClass::Code.index()].shift_chroma(
            noise().amplitude(
                slot::BYTE_CLASS + ByteClass::Code.index() as u64,
                CHROMA_JITTER,
            ),
        );
        assert_eq!(palette.byte_class(ByteClass::Code), expected_code);
    }

    #[test]
    fn hue_nudge_moves_every_anchor_by_the_same_amount() {
        let base = Palette::resolve(Family::Gilt, 0, 0.0, noise());
        let nudged = Palette::resolve(Family::Gilt, 0, 6.0, noise());
        for class in ByteClass::ALL {
            let delta = signed_hue_delta(
                base.byte_class(class).hue_deg,
                nudged.byte_class(class).hue_deg,
            );
            assert!(
                (delta - 6.0).abs() < 1e-9,
                "anchor {class:?} moved {delta}° instead of 6°"
            );
        }
    }

    #[test]
    fn entropy_weight_is_monotone_and_bounded() {
        assert_eq!(entropy_weight(0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(entropy_weight(4096).to_bits(), 1.0_f64.to_bits());
        // Out-of-range values are clamped, not extrapolated: a hand-edited
        // sidecar can carry entropy_q > 4096 (§3.4 caps it at 4096).
        assert_eq!(entropy_weight(u16::MAX).to_bits(), 1.0_f64.to_bits());
        let mut previous = -1.0;
        for q in (0..=4096).step_by(64) {
            let weight = entropy_weight(q);
            assert!(weight > previous, "ramp weight must be monotone at q={q}");
            previous = weight;
        }
        // The exponent bites: half entropy is well under half weight.
        assert!(entropy_weight(2048) < 0.34);
    }

    #[test]
    fn mixing_takes_the_short_way_round_the_hue_circle() {
        let from = Oklch::new(0.5, 0.1, 350.0);
        let to = Oklch::new(0.5, 0.1, 10.0);
        let middle = from.mix(to, 0.5);
        assert!(
            (middle.hue_deg - 0.0).abs() < 1e-9 || (middle.hue_deg - 360.0).abs() < 1e-9,
            "expected the 20° arc, got hue {}",
            middle.hue_deg
        );
        // Endpoints are exact.
        assert_eq!(from.mix(to, 0.0).hue_deg.to_bits(), 350.0_f64.to_bits());
        assert_eq!(from.mix(to, 1.0).hue_deg.to_bits(), 10.0_f64.to_bits());
    }

    #[test]
    fn mixing_clamps_its_weight() {
        let from = Oklch::new(0.2, 0.02, 100.0);
        let to = Oklch::new(0.8, 0.12, 120.0);
        assert_eq!(from.mix(to, -5.0), from.mix(to, 0.0));
        assert_eq!(from.mix(to, 5.0), from.mix(to, 1.0));
    }

    #[test]
    fn tinting_rotates_by_the_family_table() {
        let palette = Palette::resolve(Family::Aurora, 0, 0.0, noise());
        let base = palette.byte_class(ByteClass::Code);
        let tinted = palette.tint(base, OpClass::Crypto);
        let expected = wrap_degrees(base.hue_deg + palette.opclass_tint_deg(OpClass::Crypto));
        assert_eq!(tinted.hue_deg.to_bits(), expected.to_bits());
    }

    #[test]
    fn degenerate_inputs_do_not_panic() {
        // A hand-edited sidecar can carry any lane values at all; resolution
        // takes them modulo the table sizes rather than indexing with them.
        let params = SketchParams::from_sketch(&[u64::MAX; 8]);
        let palette = Palette::from_sketch(params, noise());
        let _ = palette.background().to_color();
        let _ = palette.entropy_color(u16::MAX).to_color();
        // An out-of-range variant index cannot escape the four backgrounds.
        let wrapped = Palette::resolve(Family::Mica, 4_000, 0.0, noise());
        assert_eq!(wrapped.background_variant(), 0);
    }
}
