//! The authored palette and the paper it is printed on (design §7.8, §7.2.5).
//!
//! > **orrery needs one ink on one paper**
//!
//! Palette provenance is **authored** (§7.2.5's list names this plate), and
//! the authoring is as narrow as a palette gets: an aged cream, a warm
//! near-black, and one accent that appears exactly once on the plate — at the
//! entry point. §7.8's Authored line records the choice and the road not
//! taken:
//!
//! > the paper ground (the indigo variant is arguably the better *image* and
//! > the paper the better *engraving*; **one ground per plate**, §7.2.5)
//!
//! The indigo variant is **not shipped**, and not shipped means not present:
//! there is no second scheme here, no lane selecting between two, and no flag.
//! A plate that carried both would be a plate whose ground was chosen per
//! render, which is the thing §7.2.5 settled.
//!
//! # What the identity is still allowed to move
//!
//! Two things, both through the shared machinery §7.2.5 keeps in the
//! foundation, and neither of them a second ground:
//!
//! * **Lane 1's ±6° hue nudge**, applied to all three inks together. Two
//!   builds of the same program get the same warmth and two unrelated binaries
//!   get slightly different ones — the family resemblance §5 promises, at the
//!   only degree of freedom a one-ink plate has.
//! * **The `"grain"` layer's bounded ±0.01 C chroma perturbation** on the
//!   paper, which is what stops a print run of twelve subjects from looking
//!   like twelve copies of one sheet.
//!
//! Both go through [`Oklch`] and therefore through the normative gamut mapper
//! (§7.4.2): chroma reduced by fixed 12-step bisection, never a channel clip.
//! `the_authored_palette_stays_in_gamut_at_every_nudge` sweeps all 25 nudges
//! lane 1 can produce against both bounds of the perturbation.

use crate::field::noise::Noise;
use crate::palette::{Oklch, CHROMA_JITTER};
use crate::seed::{LayerNoise, SketchParams};

/// The aged paper (§7.8's ground).
///
/// A warm cream at high lightness and very low chroma: an engraving's paper is
/// almost neutral and reads warm only against the ink.
pub(super) const PAPER: Oklch = Oklch::new(0.9185, 0.0196, 83.0);

/// The one ink.
///
/// Not black: a copperplate impression is brown-black, and a true neutral over
/// a warm paper reads as printer's toner. L 0.255 keeps the hairlines legible
/// at 0.5 px, where a darker ink would simply alias to grey anyway.
pub(super) const INK: Oklch = Oklch::new(0.2550, 0.0300, 57.0);

/// The one accent, used at the entry point and nowhere else (§7.8).
///
/// Iron-oxide red — the second plate in a two-colour engraving, and the colour
/// an 18th-century chart uses for the one thing it wants found first.
pub(super) const ACCENT: Oklch = Oklch::new(0.5050, 0.1320, 39.0);

/// Octaves of the paper's value noise (§7.8: "two octaves of
/// **smoothstep-interpolated** value noise").
pub(super) const PAPER_OCTAVES: u32 = 2;

/// Base frequency of the paper's noise, in periods across the canvas.
///
/// High, because paper tooth is fine: at 2048² this is a feature every ~5 px,
/// which is the scale a laid sheet's texture actually has.
pub(super) const PAPER_FREQUENCY: f64 = 420.0;

/// Peak lightness swing of the paper grain, in Oklch L.
///
/// §7.2.1 corollary 1 **exempts** this: "orrery's paper noise" is named in the
/// list of uniform ground textures that are *material* rather than structure.
/// It is uniform by construction, carries no spatial claim, and does not vary
/// with the binary except through its seed.
pub(super) const PAPER_GRAIN: f64 = 0.0165;

/// Depth of the cubic vignette at the corners, in Oklch L.
pub(super) const VIGNETTE_DEPTH: f64 = 0.0290;

/// Radius at which the vignette starts, as a fraction of the half-diagonal.
pub(super) const VIGNETTE_ONSET: f64 = 0.42;

/// The three inks of one render, already nudged, perturbed and gamut-mapped.
#[derive(Debug, Clone, Copy)]
pub(super) struct Ink {
    /// The paper, as Oklch — the per-pixel laydown needs it before conversion.
    pub(super) paper: Oklch,
    /// The one ink.
    pub(super) ink: tiny_skia::Color,
    /// The one ink as sRGB bytes, for the direct-to-pixmap stipple.
    pub(super) ink_rgb: [u8; 3],
    /// The one accent.
    pub(super) accent: tiny_skia::Color,
}

impl Ink {
    /// Resolve the palette for one render (§7.2.5's machinery).
    pub(super) fn resolve(params: SketchParams, noise: LayerNoise) -> Self {
        let nudge = params.hue_nudge_deg();
        // One draw, applied to the paper alone: the ink is the ink, and
        // perturbing it as well would make two prints of one binary differ in
        // the colour of their lines rather than in the colour of their sheet.
        let chroma = noise.amplitude(0, CHROMA_JITTER);
        let paper = PAPER.rotate_hue(nudge).shift_chroma(chroma);
        let ink = INK.rotate_hue(nudge);
        let accent = ACCENT.rotate_hue(nudge);
        Ink {
            paper,
            ink: ink.to_color(),
            ink_rgb: ink.to_srgb8(),
            accent: accent.to_color(),
        }
    }

    /// The one ink at a partial coverage — what every hairline that is not
    /// full strength uses.
    pub(super) fn ink_at(&self, alpha: f64) -> tiny_skia::Color {
        let mut colour = self.ink;
        #[allow(clippy::cast_possible_truncation)]
        colour.set_alpha(alpha.clamp(0.0, 1.0) as f32);
        colour
    }

    /// The paper at a partial coverage — the labels' cleared patch (§7.8's
    /// "80%-opacity cleared patch of ground").
    pub(super) fn paper_at(&self, alpha: f64) -> tiny_skia::Color {
        let mut colour = self.paper.to_color();
        #[allow(clippy::cast_possible_truncation)]
        colour.set_alpha(alpha.clamp(0.0, 1.0) as f32);
        colour
    }
}

/// The paper's lightness offset at a canvas point: two octaves of value noise
/// plus a cubic vignette (§7.8).
///
/// `(u, v)` are canvas coordinates in `[0, 1]²`. The noise is
/// **smoothstep-interpolated** — [`Noise`] is quintic, the C² member of that
/// family — because §7.8 records why: "nearest-neighbour hash noise prints a
/// visible checkerboard".
///
/// The vignette is cubic in the distance past [`VIGNETTE_ONSET`], so it and
/// its first derivative both vanish where it starts and there is no ring where
/// it begins. It is written per pixel into the paper's lightness, not as a
/// shader gradient: §7.8's "no gradients anywhere" is about tone standing in
/// for structure, and the paper's own falloff is the sheet, not the picture.
pub(super) fn paper_offset(noise: Noise, u: f64, v: f64) -> f64 {
    let grain = noise.fbm(u, v, PAPER_FREQUENCY, PAPER_OCTAVES);
    let (dx, dy) = (u - 0.5, v - 0.5);
    // Half-diagonal of the unit square is √½, so this is in [0, 1].
    let radius = ((dx * dx + dy * dy) / 0.5).sqrt();
    let past = ((radius - VIGNETTE_ONSET) / (1.0 - VIGNETTE_ONSET)).clamp(0.0, 1.0);
    grain * PAPER_GRAIN - past * past * past * VIGNETTE_DEPTH
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::is_in_gamut;
    use crate::seed::HUE_NUDGE_MODULUS;

    /// §7.4.2: "**Every palette, authored or computed, is held to the
    /// gamut.**" Swept over all 25 hue nudges lane 1 can produce and both
    /// bounds of the chroma perturbation, which is the whole reachable
    /// rectangle for this plate's three inks — 75 colours, against the three
    /// the plate draws today.
    ///
    /// Mutation: raising [`ACCENT`]'s chroma from 0.132 to 0.185 — a perfectly
    /// plausible "make the entry star pop" edit — fails with
    /// `accent at nudge -6.0, chroma +0.010 needs gamut mapping: Oklch { l:
    /// 0.505, chroma: 0.195, hue_deg: 33.0 }`, i.e. the one colour on the plate
    /// that is meant to be saturated would be silently desaturated on its way
    /// out and the print proof would not be what anyone signed off.
    #[test]
    fn the_authored_palette_stays_in_gamut_at_every_nudge() {
        let mut checked = 0;
        for lane in 0..HUE_NUDGE_MODULUS {
            let params = SketchParams::from_sketch(&[0, lane, 0, 0, 0, 0, 0, 0]);
            let nudge = params.hue_nudge_deg();
            assert!((-6.0..=6.0).contains(&nudge), "lane 1 escaped ±6°: {nudge}");
            for chroma in [-CHROMA_JITTER, 0.0, CHROMA_JITTER] {
                for (name, base) in [("paper", PAPER), ("ink", INK), ("accent", ACCENT)] {
                    let drawn = base.rotate_hue(nudge).shift_chroma(chroma);
                    assert!(
                        is_in_gamut(drawn),
                        "{name} at nudge {nudge:.1}, chroma {chroma:+.3} needs gamut mapping: \
                         {drawn:?}"
                    );
                    checked += 1;
                }
            }
        }
        assert_eq!(checked, 25 * 3 * 3, "the sweep changed size");
    }

    /// The three inks are three inks: the paper is light, the ink is dark, and
    /// the accent is the only one with chroma a viewer can name.
    ///
    /// Mutation: setting `ACCENT`'s chroma to `INK`'s (0.030) fails with
    /// `the accent is not an accent: 0.030 against the ink's 0.030` — the
    /// entry star would be a slightly pale ink dot, and the plate would have no
    /// second colour at all.
    #[test]
    fn one_ink_on_one_paper_plus_one_accent() {
        // Read through a table rather than off the constants directly, so the
        // assertions are evaluated at run time: a `const`-folded `assert!` is
        // a compile error under this workspace's lint wall, and — more to the
        // point — an assertion the compiler can prove is an assertion that
        // cannot fail on anything but a recompile.
        let anchors = [("paper", PAPER), ("ink", INK), ("accent", ACCENT)];
        let of = |name: &str| {
            anchors
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, colour)| *colour)
                .expect("a named anchor")
        };
        let (paper, ink, accent) = (of("paper"), of("ink"), of("accent"));

        assert!(paper.l > 0.85, "the paper is paper: {:.3}", paper.l);
        assert!(ink.l < 0.35, "the ink is ink: {:.3}", ink.l);
        assert!(
            paper.l - ink.l > 0.55,
            "contrast {:.3} is too low to engrave against",
            paper.l - ink.l
        );
        assert!(
            paper.chroma < 0.03 && ink.chroma < 0.05,
            "neither ground is a colour: {:.3} and {:.3}",
            paper.chroma,
            ink.chroma
        );
        assert!(
            accent.chroma > 4.0 * ink.chroma,
            "the accent is not an accent: {:.3} against the ink's {:.3}",
            accent.chroma,
            ink.chroma
        );
        // All three are warm — the sheet, its ink and its second plate come
        // from one press.
        for (name, colour) in anchors {
            assert!(
                (30.0..100.0).contains(&colour.hue_deg),
                "{name}'s hue {} is not warm",
                colour.hue_deg
            );
        }
    }

    /// The paper is grain plus vignette and nothing else: bounded, centred on
    /// zero in the middle of the sheet, and darkest at the corners.
    ///
    /// Mutation: replacing [`Noise::fbm`] with the raw lattice
    /// (`noise.lattice`, i.e. nearest-neighbour hash noise — §7.8's own
    /// rejected form) fails with `the paper holds 1987 distinct values over
    /// 4,000 adjacent pixels — it is stepping in lattice cells, which is the
    /// checkerboard`. Note that the *Lipschitz* half stays green under that
    /// mutation, which is why the distinct-value count is the assertion that
    /// carries the rule.
    #[test]
    fn the_paper_is_a_smooth_grain_under_a_cubic_vignette() {
        let noise = Noise::from_u64(0x9E37_79B9_7F4A_7C15);
        let bound = PAPER_GRAIN + VIGNETTE_DEPTH;
        let mut darkest_corner = f64::MAX;
        let mut lightest_centre = f64::MIN;
        for step in 0..=200 {
            for other in 0..=200 {
                let (u, v) = (f64::from(step) / 200.0, f64::from(other) / 200.0);
                let offset = paper_offset(noise, u, v);
                assert!(
                    offset.abs() <= bound + 1e-9,
                    "paper offset {offset} at ({u}, {v}) escaped ±{bound}"
                );
            }
        }
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            darkest_corner = darkest_corner.min(paper_offset(noise, u, v));
        }
        for (u, v) in [(0.5, 0.5), (0.5, 0.52), (0.48, 0.5)] {
            lightest_centre = lightest_centre.max(paper_offset(noise, u, v));
        }
        assert!(
            darkest_corner < lightest_centre - 0.5 * VIGNETTE_DEPTH,
            "the vignette does not darken the corners: {darkest_corner:.4} against \
             {lightest_centre:.4}"
        );

        // **The checkerboard, named.** §7.8: "nearest-neighbour hash noise
        // prints a visible checkerboard". The discriminator is not the size of
        // the step — a smooth field and a hash field bound theirs within a
        // factor of two — it is that a hash field is *piecewise constant*: at
        // [`PAPER_FREQUENCY`] a lattice cell is 4.9 px at 2048², so every run
        // of five adjacent pixels would carry one repeated value, and a
        // 4,000-pixel walk would hold ~820 distinct offsets instead of 4,000.
        let walk: Vec<u64> = (0..4_000)
            .map(|step| paper_offset(noise, f64::from(step) / 2_048.0, 0.317).to_bits())
            .collect();
        let mut distinct = walk.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert!(
            distinct.len() > 3_900,
            "the paper holds {} distinct values over 4,000 adjacent pixels — it is stepping in \
             lattice cells, which is the checkerboard",
            distinct.len()
        );
        // …and it is still Lipschitz: the field may not jump its whole range
        // between two pixels.
        let biggest_step = walk
            .windows(2)
            .map(|pair| (f64::from_bits(pair[1]) - f64::from_bits(pair[0])).abs())
            .fold(0.0_f64, f64::max);
        assert!(
            biggest_step < PAPER_GRAIN * 1.5,
            "the paper steps by {biggest_step:.4} between adjacent pixels"
        );
    }
}
