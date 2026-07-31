//! The limb, its graduation, the entropy comb, and type set on an arc
//! (design §7.8).
//!
//! > **limb** — the same axis as an angular coordinate, offset 0 at twelve
//! > o'clock running clockwise, 256 ticks, hex offsets at the quarters,
//! > section names at their own axis positions
//! >
//! > **entropy comb** — between limb and star field, resampled to 512 teeth on
//! > the plate's axis so the pitch is even on every binary
//!
//! The limb is what makes the disc a *chart* rather than a picture of stars:
//! it says out loud that the angular coordinate is the file, and it lets a
//! reader find where `.rodata` went. It is the fourth stage of the projection
//! read as a ruler — the same axis, on the rim instead of in the field, so a
//! star at 3 o'clock and the section name at 3 o'clock are the same offset.
//!
//! # Why 512 teeth and not one per window
//!
//! An entropy curve has ≈4,096 windows on every input by §3.4's own window
//! rule, but those windows are even in **file offset** and the limb is even in
//! **axis**, which the code weighting has stretched. Resampling to a fixed 512
//! teeth on the plate's own axis is what makes the comb's pitch even on the
//! rim; sampling per window would bunch the teeth wherever the axis is
//! compressed, and the comb would read as a density signal it is not.

use crate::canvas::{polar, Point, TAU};

/// §7.8: 256 ticks around the limb.
pub(super) const TICKS: usize = 256;

/// §7.8: 512 teeth on the entropy comb.
pub(super) const COMB_TEETH: usize = 512;

/// Every this-many-th tick is a long one; the quarters carry a hex offset.
pub(super) const TICK_MAJOR: usize = 16;

/// Length of a minor tick, as a fraction of the star field's radius.
pub(super) const TICK_MINOR_REACH: f64 = 0.0155;

/// Length of a major tick, as a fraction of the star field's radius.
pub(super) const TICK_MAJOR_REACH: f64 = 0.0290;

/// Length of a quarter tick, as a fraction of the star field's radius.
pub(super) const TICK_QUARTER_REACH: f64 = 0.0420;

/// Longest a comb tooth gets, as a fraction of the star field's radius.
pub(super) const COMB_REACH: f64 = 0.0340;

/// Shortest a comb tooth gets, as a fraction of the star field's radius.
///
/// Non-zero so the comb reads as a comb at low entropy rather than as a row of
/// gaps: a tooth that vanishes is a missing measurement, and every offset has
/// one.
pub(super) const COMB_FLOOR: f64 = 0.0045;

/// §7.8: **offset 0 at twelve o'clock running clockwise.**
///
/// Canvas `y` grows downward, so a clockwise sweep is a *positive* rotation in
/// canvas coordinates, and twelve o'clock is `−τ/4`. Both halves of that
/// sentence are output-defining: mirroring the sweep or starting at three
/// o'clock would put every mark on the plate somewhere else.
pub(super) fn angle_of(t: f64) -> f64 {
    -TAU / 4.0 + t * TAU
}

/// A point on the limb at an axis position and a radius.
pub(super) fn at(centre: Point, radius: f64, t: f64) -> Point {
    polar(centre, radius, angle_of(t))
}

/// A file offset as the hex label the quarters carry.
///
/// Upper case with a `0x`, grouped in the way a disassembler prints an
/// address, and never wider than the limb can hold: a 144 MB library's offsets
/// are eight hex digits, which is the width the spacing is designed against.
pub(super) fn hex_label(offset: u64) -> String {
    format!("0x{offset:06X}")
}

/// One glyph of type set on an arc.
#[derive(Debug, Clone, Copy)]
pub(super) struct ArcGlyph {
    /// Which character.
    pub(super) ch: char,
    /// Baseline origin in canvas coordinates.
    pub(super) origin: Point,
    /// Rotation about that origin, radians.
    pub(super) rotation: f64,
}

/// Set `text` along an arc, glyph by glyph, flipping on the lower half so
/// names read upright from outside (§7.8).
///
/// `centre_t` is the axis position the string is centred on and `radius` the
/// arc it sits on; `tracking` is extra advance per glyph as a fraction of the
/// cap height, which is what "letter-tracked" means — engraved rim lettering
/// is tracked open because the arc pulls the tops of the letters apart and the
/// baselines together.
///
/// The flip is not cosmetic. Type set on the lower half of a rim with the
/// upper half's rule arrives upside down, so the engraver sets it on the
/// *inside* of the arc and reverses the sweep; the test below is that every
/// glyph's up-vector points away from the centre on both halves.
pub(super) fn arc_text(
    text: &str,
    centre: Point,
    radius: f64,
    centre_t: f64,
    cap_px: f64,
    tracking: f64,
) -> Vec<ArcGlyph> {
    if radius <= 0.0 || cap_px <= 0.0 || text.is_empty() {
        return Vec::new();
    }
    let scale = crate::font::scale_for(cap_px);
    let track = tracking * cap_px;
    let advances: Vec<f64> = text
        .chars()
        .map(|ch| crate::font::advance(ch) * scale + track)
        .collect();
    let width: f64 = advances.iter().sum();
    // The lower half of the rim: `sin` of the angle is positive in canvas
    // coordinates, i.e. below the centre.
    let flipped = libm::sin(angle_of(centre_t)) > 0.0;

    let mut out = Vec::with_capacity(advances.len());
    let mut pen = -width / 2.0;
    for (ch, advance) in text.chars().zip(&advances) {
        // Arc length to angle: the glyph's own centre, so a wide letter is
        // placed by its middle rather than by its left edge.
        let along = pen + advance / 2.0;
        let sweep = if flipped { -along } else { along } / radius;
        let angle = angle_of(centre_t) + sweep;
        let tangent = angle + if flipped { -TAU / 4.0 } else { TAU / 4.0 };
        // Baseline origin: back off half this glyph's own advance along the
        // tangent, and sit the baseline on the arc.
        let seat = polar(centre, radius, angle);
        let origin = Point::new(
            seat.x - libm::cos(tangent) * advance / 2.0,
            seat.y - libm::sin(tangent) * advance / 2.0,
        );
        out.push(ArcGlyph {
            ch,
            origin,
            rotation: tangent,
        });
        pen += advance;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// §7.8's angular convention, worked at the four quarters: **offset 0 at
    /// twelve o'clock running clockwise.**
    ///
    /// Mutation: dropping the sign on the sweep (`t * TAU` → `-t * TAU`) fails
    /// with `a quarter of the way through the file is at (-1.0, -0.0), wanted
    /// three o'clock` — the whole plate mirrors, and every star, section name
    /// and figure lands somewhere else.
    #[test]
    fn the_limb_starts_at_twelve_oclock_and_runs_clockwise() {
        let centre = Point::new(0.0, 0.0);
        let unit = |t: f64| {
            let point = at(centre, 1.0, t);
            (
                (point.x * 1_000.0).round() / 1_000.0,
                (point.y * 1_000.0).round() / 1_000.0,
            )
        };
        assert_eq!(unit(0.0), (0.0, -1.0), "offset 0 is not at twelve o'clock");
        assert_eq!(
            unit(0.25),
            (1.0, 0.0),
            "a quarter of the way through the file is at {:?}, wanted three o'clock",
            unit(0.25)
        );
        assert_eq!(unit(0.5), (0.0, 1.0));
        assert_eq!(unit(0.75), (-1.0, 0.0));
        assert_eq!(unit(1.0), unit(0.0));
    }

    /// Type on the rim reads **upright on the sheet** on both halves — the
    /// flip §7.8 asks for, and the property it exists to produce.
    ///
    /// The measurable form: a glyph's up-vector, which after the rotation is
    /// `(sin θ, −cos θ)`, must never point *down* the page. On the upper half
    /// that means the letters lean outward from the disc and on the lower half
    /// inward, which is the convention every ringed dial and hand-lettered
    /// medallion uses and the only one that reads without turning the sheet.
    /// The two halves are checked to disagree about the radial direction, so
    /// the flip is shown to be doing something rather than merely allowed.
    ///
    /// Mutation: dropping the flip (always taking the unflipped branch) fails
    /// with `glyph 0 of 'CASSIOPEIA' at t=0.30 hangs below the baseline:
    /// up.y = 0.139` — every name on the bottom half of the rim is upside
    /// down, which is exactly the defect the flip exists for.
    #[test]
    fn arc_type_reads_upright_on_both_halves_of_the_rim() {
        let centre = Point::new(500.0, 500.0);
        let radius = 400.0;
        let mut upper_radial = 0.0_f64;
        let mut lower_radial = 0.0_f64;
        for centre_t in [0.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 0.99] {
            let glyphs = arc_text("CASSIOPEIA", centre, radius, centre_t, 18.0, 0.09);
            assert_eq!(glyphs.len(), 10);
            for (index, glyph) in glyphs.iter().enumerate() {
                // The glyph's own "up" after `Transform::from_rotate_at`:
                // the local (0, −1) rotated by `rotation`.
                let up = (libm::sin(glyph.rotation), -libm::cos(glyph.rotation));
                assert!(
                    up.1 <= 1e-9,
                    "glyph {index} of 'CASSIOPEIA' at t={centre_t:.2} hangs below the baseline: \
                     up.y = {:.3}",
                    up.1
                );
                let outward = (glyph.origin.x - centre.x, glyph.origin.y - centre.y);
                let length = (outward.0 * outward.0 + outward.1 * outward.1).sqrt();
                let radial = (up.0 * outward.0 + up.1 * outward.1) / length;
                if !(0.2..=0.8).contains(&centre_t) {
                    upper_radial = upper_radial.max(radial);
                } else if (0.3..0.7).contains(&centre_t) {
                    lower_radial = lower_radial.min(radial);
                }
            }
        }
        assert!(
            upper_radial > 0.8,
            "type on the upper rim does not lean outward: {upper_radial:.3}"
        );
        assert!(
            lower_radial < -0.8,
            "type on the lower rim does not lean inward, so the flip did nothing: \
             {lower_radial:.3}"
        );
    }

    /// A string set on an arc is centred on its axis position and stays on the
    /// arc.
    ///
    /// Mutation: dropping the `-width / 2.0` starting pen fails with
    /// `'GAMMA' is centred at t=0.1697, wanted 0.1500` — every section name
    /// would start at its offset instead of straddling it, which at the rim is
    /// 12 px of drift at 2048².
    #[test]
    fn arc_type_is_centred_on_its_axis_position_and_stays_on_the_arc() {
        let centre = Point::new(0.0, 0.0);
        let radius = 300.0;
        let glyphs = arc_text("GAMMA", centre, radius, 0.15, 20.0, 0.08);
        // Every baseline origin is within a glyph's height of the arc.
        for glyph in &glyphs {
            let distance = centre.distance(glyph.origin);
            assert!(
                (distance - radius).abs() < 20.0,
                "a glyph left the arc by {:.2} px",
                (distance - radius).abs()
            );
        }
        // The mean angle of the run is the string's own axis position.
        let mean = glyphs
            .iter()
            .map(|glyph| libm::atan2(glyph.origin.y, glyph.origin.x))
            .sum::<f64>()
            / 5.0;
        let recovered = (mean + TAU / 4.0) / TAU;
        assert!(
            (recovered - 0.15).abs() < 0.006,
            "'GAMMA' is centred at t={recovered:.4}, wanted 0.1500"
        );
        // Degenerate requests draw nothing rather than panicking.
        assert!(arc_text("", centre, radius, 0.0, 12.0, 0.0).is_empty());
        assert!(arc_text("X", centre, 0.0, 0.0, 12.0, 0.0).is_empty());
        assert!(arc_text("X", centre, radius, 0.0, 0.0, 0.0).is_empty());
    }

    /// Hex labels are the width the limb's spacing was designed against.
    #[test]
    fn hex_labels_are_fixed_width_up_to_sixteen_mebibytes() {
        assert_eq!(hex_label(0), "0x000000");
        assert_eq!(hex_label(0x1_2345), "0x012345");
        assert_eq!(hex_label(0xFF_FFFF), "0xFFFFFF");
        // Past 16 MiB the label grows, which is correct and rare: the design's
        // own worked example is a 144 MB library, and eight digits still fit
        // the quarter's gap.
        assert_eq!(hex_label(0x1_000_000).len(), 9);
        assert_eq!(hex_label(u64::MAX).len(), 18);
    }
}
