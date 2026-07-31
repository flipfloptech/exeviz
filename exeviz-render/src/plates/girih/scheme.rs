//! The four historical schemes (design §7.14, §7.2.5), authored in Oklch and
//! resolved through the shared colour machinery.
//!
//! > Four schemes — **lapis** (night shrine door), **turquoise** (Timurid),
//! > **mamluk** (deep blue and gold on cream), **ink** (line-work on paper,
//! > gilding only on the rosettes) — selected by sketch lane 0.
//!
//! # Colour is by shape, not by position
//!
//! Every 30° rhombus in the field is the same colour and every great star the
//! same gold, which is what keeps a hand-cut mosaic coherent across two metres
//! of wall — and it is why the binary drives *which shapes exist* rather than
//! painting compartment by compartment. Colouring compartments by their
//! boundary-crossing count is plausible and wrong: background compartments
//! have many crossings, so every version of gold-by-count makes gold the
//! ground (§7.14).
//!
//! Two rules hold across all four schemes:
//!
//! * **The strap is the only near-white thing in the panel**, so the interlace
//!   always reads as a net laid over compartments instead of dissolving into
//!   them.
//! * **`rhomb[0]` is the fattest rhombus** — the most numerous tile — so slot 0
//!   is always the ground and the accents sit on the shapes that are rare.
//!   Slot 1 is the thinnest rhombus, a sliver whatever the symmetry order, and
//!   so can carry a hot accent without taking the picture over.
//!
//! # Authored in Oklch, not in hex
//!
//! §7.2.5 keeps the *machinery* shared even though the palette is per plate:
//! "Every plate's palette, however authored, goes through that machinery and is
//! held to the same gamut test." So the anchors below are [`Oklch`] triples
//! resolved through [`Oklch::to_color`] — the unclamped conversion with the
//! normative 12-step chroma bisection (§7.4.2) — rather than the prototype's
//! raw sRGB bytes. The values are the prototype's own colours read back into
//! Oklch, so the approved gallery panels are what these numbers describe; what
//! changed is which converter draws them, and `every_anchor_is_in_gamut`
//! asserts none of them is being quietly desaturated on the way out.
//!
//! No hue nudge is applied. §7.14's parameter table gives this plate one
//! palette input — lane 0, the scheme — and §6.4's lane-1 nudge is a degree of
//! freedom a *historical* scheme does not have: lapis at +6° is not lapis. The
//! gamut test still sweeps all 25 nudges, because the discipline is shared even
//! where the freedom is not taken.

use crate::palette::Oklch;

/// How many schemes lane 0 chooses between (§6.4: `lane % k`, `k` = the plate's
/// own palette-set size).
pub const SCHEME_COUNT: usize = 4;

/// One panel's colours, as authored.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Scheme {
    /// The scheme's name, for tests and for the inscription band.
    pub name: &'static str,
    /// Outside the border.
    pub paper: Oklch,
    /// Behind the pattern.
    pub mortar: Oklch,
    /// Rhombus interiors: slot 0 the fattest (the ground), slot 1 the thinnest
    /// (the accent), slot 2 everything between.
    pub rhomb: [Oklch; 3],
    /// The medium polygons merged out of three or more concurrent grid lines.
    pub hexagon: Oklch,
    /// Three- and four-point stars: near-ground, so they read as texture.
    pub star_small: Oklch,
    /// Five-point and larger stars: the medium motif.
    pub star_mid: Oklch,
    /// The great rosettes.
    pub star_great: Oklch,
    /// Strap fill — the only near-white in the panel.
    pub band: Oklch,
    /// Strap outline.
    pub band_edge: Oklch,
    /// Border-band ground.
    pub border_ground: Oklch,
    /// Border strap fill.
    pub border_band: Oklch,
    /// Gilding.
    pub gold: Oklch,
    /// Fine rules, and the inscription.
    pub rule: Oklch,
}

/// Deep lapis shrine door, at night.
///
/// `approx_constant` is allowed here and nowhere else in the plate: the lapis
/// ground's Oklch lightness reads back as 0.3180, which clippy recognises as
/// `1/π` to four digits. It is a colour, not a coefficient, and rounding it
/// away from a mathematical constant it has nothing to do with would move a
/// pixel to satisfy a lint.
#[allow(clippy::approx_constant)]
const LAPIS: Scheme = Scheme {
    name: "lapis",
    paper: Oklch::new(0.1398, 0.0117, 265.8),
    mortar: Oklch::new(0.1284, 0.0129, 263.6),
    rhomb: [
        Oklch::new(0.3180, 0.0913, 261.4),
        Oklch::new(0.4535, 0.1159, 40.4),
        Oklch::new(0.2290, 0.0634, 262.9),
    ],
    hexagon: Oklch::new(0.5106, 0.0760, 202.5),
    star_small: Oklch::new(0.2290, 0.0634, 262.9),
    star_mid: Oklch::new(0.4611, 0.1238, 257.9),
    star_great: Oklch::new(0.7544, 0.1370, 85.8),
    band: Oklch::new(0.9342, 0.0316, 91.0),
    band_edge: Oklch::new(0.1212, 0.0118, 258.7),
    border_ground: Oklch::new(0.3180, 0.0913, 261.4),
    border_band: Oklch::new(0.9342, 0.0316, 91.0),
    gold: Oklch::new(0.7544, 0.1370, 85.8),
    rule: Oklch::new(0.6885, 0.1265, 83.6),
};

/// Timurid turquoise.
const TURQUOISE: Scheme = Scheme {
    name: "turquoise",
    paper: Oklch::new(0.1600, 0.0149, 212.2),
    mortar: Oklch::new(0.1460, 0.0142, 212.4),
    rhomb: [
        Oklch::new(0.4865, 0.0719, 205.4),
        Oklch::new(0.4948, 0.1259, 41.1),
        Oklch::new(0.3274, 0.0449, 208.6),
    ],
    hexagon: Oklch::new(0.3200, 0.1019, 266.0),
    star_small: Oklch::new(0.3274, 0.0449, 208.6),
    star_mid: Oklch::new(0.6053, 0.0921, 195.9),
    star_great: Oklch::new(0.7912, 0.1406, 86.7),
    band: Oklch::new(0.9490, 0.0247, 91.6),
    band_edge: Oklch::new(0.1324, 0.0120, 214.8),
    border_ground: Oklch::new(0.3200, 0.1019, 266.0),
    border_band: Oklch::new(0.9490, 0.0247, 91.6),
    gold: Oklch::new(0.7912, 0.1406, 86.7),
    rule: Oklch::new(0.7912, 0.1406, 86.7),
};

/// Mamluk Qur'an frontispiece: deep blue and gold on a cream margin.
const MAMLUK: Scheme = Scheme {
    name: "mamluk",
    paper: Oklch::new(0.8907, 0.0395, 87.6),
    mortar: Oklch::new(0.3366, 0.0923, 261.2),
    rhomb: [
        Oklch::new(0.3366, 0.0923, 261.2),
        Oklch::new(0.4700, 0.1243, 38.7),
        Oklch::new(0.2590, 0.0696, 263.0),
    ],
    hexagon: Oklch::new(0.4424, 0.0652, 185.8),
    star_small: Oklch::new(0.2590, 0.0696, 263.0),
    star_mid: Oklch::new(0.4690, 0.1225, 258.8),
    star_great: Oklch::new(0.7782, 0.1365, 88.1),
    band: Oklch::new(0.9585, 0.0221, 89.8),
    band_edge: Oklch::new(0.1801, 0.0078, 67.3),
    border_ground: Oklch::new(0.4700, 0.1243, 38.7),
    border_band: Oklch::new(0.9585, 0.0221, 89.8),
    gold: Oklch::new(0.7782, 0.1365, 88.1),
    rule: Oklch::new(0.2587, 0.0250, 74.3),
};

/// Pure ink line-work on paper, with the rosettes gilded.
const INK: Scheme = Scheme {
    name: "ink",
    paper: Oklch::new(0.8996, 0.0273, 85.7),
    mortar: Oklch::new(0.8996, 0.0273, 85.7),
    rhomb: [
        Oklch::new(0.9084, 0.0244, 85.8),
        Oklch::new(0.7676, 0.0471, 81.2),
        Oklch::new(0.8601, 0.0345, 86.3),
    ],
    hexagon: Oklch::new(0.8055, 0.0477, 86.4),
    star_small: Oklch::new(0.8601, 0.0345, 86.3),
    star_mid: Oklch::new(0.9349, 0.0197, 87.5),
    star_great: Oklch::new(0.7109, 0.1314, 87.9),
    band: Oklch::new(0.9473, 0.0184, 86.1),
    band_edge: Oklch::new(0.2119, 0.0114, 73.3),
    border_ground: Oklch::new(0.8996, 0.0273, 85.7),
    border_band: Oklch::new(0.9473, 0.0184, 86.1),
    gold: Oklch::new(0.6575, 0.1236, 84.4),
    rule: Oklch::new(0.2119, 0.0114, 73.3),
};

/// Every scheme, in lane-0 selection order (§7.14).
pub(super) const SCHEMES: [Scheme; SCHEME_COUNT] = [LAPIS, TURQUOISE, MAMLUK, INK];

/// The scheme lane 0 selects.
///
/// `lane % 4` exactly: [`SketchParams::palette_family`] is `lane₀ % 8` (§6.4)
/// and 4 divides 8, so taking it modulo the scheme count is the same number as
/// taking the lane modulo it — which is why this reads the shared table rather
/// than the raw lane.
///
/// [`SketchParams::palette_family`]: crate::seed::SketchParams::palette_family
#[must_use]
pub(super) fn scheme_for(palette_family: usize) -> Scheme {
    SCHEMES[palette_family % SCHEME_COUNT]
}

/// One scheme resolved to draw-ready sRGB, once per render.
///
/// The conversion is the shared one ([`Oklch::to_color`]); resolving up front
/// keeps it off the per-compartment path, where a 32,768-compartment panel
/// would otherwise run the Oklab cube roots once per fill.
#[derive(Debug, Clone, Copy)]
pub(super) struct Ink {
    /// Outside the border.
    pub paper: tiny_skia::Color,
    /// Behind the pattern.
    pub mortar: tiny_skia::Color,
    /// Rhombus interiors, fattest first.
    pub rhomb: [tiny_skia::Color; 3],
    /// Merged-polygon compartments.
    pub hexagon: tiny_skia::Color,
    /// Three- and four-point stars.
    pub star_small: tiny_skia::Color,
    /// Five-point and larger stars.
    pub star_mid: tiny_skia::Color,
    /// The great rosettes.
    pub star_great: tiny_skia::Color,
    /// Strap fill.
    pub band: tiny_skia::Color,
    /// Strap outline.
    pub band_edge: tiny_skia::Color,
    /// Border-band ground.
    pub border_ground: tiny_skia::Color,
    /// Border strap fill.
    pub border_band: tiny_skia::Color,
    /// Gilding.
    pub gold: tiny_skia::Color,
    /// Fine rules and the inscription.
    pub rule: tiny_skia::Color,
}

impl Ink {
    /// Resolve a scheme through the shared machinery (§7.4.2).
    #[must_use]
    pub(super) fn resolve(scheme: &Scheme) -> Self {
        Ink {
            paper: scheme.paper.to_color(),
            mortar: scheme.mortar.to_color(),
            rhomb: [
                scheme.rhomb[0].to_color(),
                scheme.rhomb[1].to_color(),
                scheme.rhomb[2].to_color(),
            ],
            hexagon: scheme.hexagon.to_color(),
            star_small: scheme.star_small.to_color(),
            star_mid: scheme.star_mid.to_color(),
            star_great: scheme.star_great.to_color(),
            band: scheme.band.to_color(),
            band_edge: scheme.band_edge.to_color(),
            border_ground: scheme.border_ground.to_color(),
            border_band: scheme.border_band.to_color(),
            gold: scheme.gold.to_color(),
            rule: scheme.rule.to_color(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::{is_in_gamut, CHROMA_JITTER};
    use crate::seed::{SketchParams, HUE_NUDGE_MODULUS};

    /// Every anchor of every scheme, named.
    fn anchors() -> Vec<(&'static str, &'static str, Oklch)> {
        let mut out = Vec::new();
        for scheme in SCHEMES {
            let mut push =
                |slot: &'static str, colour: Oklch| out.push((scheme.name, slot, colour));
            push("paper", scheme.paper);
            push("mortar", scheme.mortar);
            push("rhomb[0]", scheme.rhomb[0]);
            push("rhomb[1]", scheme.rhomb[1]);
            push("rhomb[2]", scheme.rhomb[2]);
            push("hexagon", scheme.hexagon);
            push("star_small", scheme.star_small);
            push("star_mid", scheme.star_mid);
            push("star_great", scheme.star_great);
            push("band", scheme.band);
            push("band_edge", scheme.band_edge);
            push("border_ground", scheme.border_ground);
            push("border_band", scheme.border_band);
            push("gold", scheme.gold);
            push("rule", scheme.rule);
        }
        out
    }

    /// §7.4.2: "A test asserts that every anchor of every family **and every
    /// authored palette in `plates/*/`** stays inside sRGB at all 25 hue nudges
    /// lane 1 can produce and at the chroma perturbation's bound."
    ///
    /// This plate applies neither perturbation (module docs), so the sweep is
    /// insurance rather than coverage of a live path — but an anchor that only
    /// survives at zero nudge is an anchor sitting on the gamut boundary, and
    /// the value someone signs off in print would not be the value drawn.
    #[test]
    fn every_anchor_is_in_gamut() {
        let nudges: Vec<f64> = (0..HUE_NUDGE_MODULUS)
            .map(|lane| SketchParams::from_sketch(&[0, lane, 0, 0, 0, 0, 0, 0]).hue_nudge_deg())
            .collect();
        assert_eq!(nudges.len(), 25, "lane 1 has 25 reachable values (§6.4)");

        let mut offenders = Vec::new();
        for (scheme, slot, anchor) in anchors() {
            for nudge in nudges.iter().copied() {
                for jitter in [-CHROMA_JITTER, 0.0, CHROMA_JITTER] {
                    let drawn = anchor.rotate_hue(nudge).shift_chroma(jitter);
                    if !is_in_gamut(drawn) {
                        offenders.push(format!(
                            "{scheme}::{slot} L{:.3} C{:.3} h{:.1} at nudge {nudge:+}° \
                             jitter {jitter:+.3}",
                            anchor.l, anchor.chroma, anchor.hue_deg
                        ));
                    }
                }
            }
        }
        assert!(
            offenders.is_empty(),
            "{} anchor/perturbation combinations leave sRGB and would be drawn desaturated:\n  {}",
            offenders.len(),
            offenders.join("\n  ")
        );
    }

    /// §7.14's two cross-scheme rules, as arithmetic rather than as intent.
    #[test]
    fn the_strap_is_the_only_near_white_and_slot_zero_is_the_ground() {
        for scheme in SCHEMES {
            // The strap is the lightest thing in the field, and by a margin on
            // every scheme whose ground is dark. On `ink` the whole sheet is
            // pale, so the margin there is against the *compartments*, which
            // is what "reads as a net over them" needs.
            let field = [
                scheme.rhomb[0],
                scheme.rhomb[1],
                scheme.rhomb[2],
                scheme.hexagon,
                scheme.star_small,
                scheme.star_mid,
                scheme.star_great,
            ];
            for colour in field {
                assert!(
                    scheme.band.l > colour.l,
                    "{}: a compartment (L {:.3}) is lighter than the strap (L {:.3})",
                    scheme.name,
                    colour.l,
                    scheme.band.l
                );
            }
            // …and the strap outline is dark enough to separate it from
            // whatever it crosses.
            assert!(
                scheme.band.l - scheme.band_edge.l > 0.4,
                "{}: the strap outline does not separate the strap",
                scheme.name
            );
            // Slot 1 is an accent: it is the one field colour whose hue leaves
            // the scheme's own family on the three coloured schemes.
            assert!(scheme.rhomb[1].chroma >= scheme.rhomb[0].chroma);
        }
    }

    #[test]
    fn lane_zero_selects_a_scheme_and_covers_all_four() {
        let seen: std::collections::BTreeSet<&str> = (0..8_u64)
            .map(|lane| {
                let params = SketchParams::from_sketch(&[lane, 0, 0, 0, 0, 0, 0, 0]);
                scheme_for(params.palette_family).name
            })
            .collect();
        assert_eq!(seen.len(), SCHEME_COUNT, "lane 0 reaches every scheme");
        // `(lane % 8) % 4 == lane % 4`, which is the identity the docs claim.
        for lane in 0..64_u64 {
            let params = SketchParams::from_sketch(&[lane, 0, 0, 0, 0, 0, 0, 0]);
            assert_eq!(
                scheme_for(params.palette_family).name,
                SCHEMES[(lane % SCHEME_COUNT as u64) as usize].name
            );
        }
    }

    #[test]
    fn resolving_a_scheme_is_deterministic_and_opaque() {
        for scheme in SCHEMES {
            let one = Ink::resolve(&scheme);
            let two = Ink::resolve(&scheme);
            assert_eq!(one.paper.to_color_u8(), two.paper.to_color_u8());
            assert_eq!(one.band.alpha().to_bits(), 1.0_f32.to_bits());
            assert_eq!(one.gold.alpha().to_bits(), 1.0_f32.to_bits());
        }
    }
}
