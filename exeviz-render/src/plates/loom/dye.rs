//! The dye lots: the yarns on one loom (§7.9's `dye lot` row, §7.2.5).
//!
//! **Palette provenance: authored** (§7.2.5's list names this plate). Every
//! dye here is a real one — indigo, madder, weld, cochineal, walnut, iron,
//! saffron — and the undyed wool, linen and cotton grounds they were woven
//! against. The point is that the image reads as *cloth* before it reads as
//! data, and an undyed ground is exactly why the pattern colours read as
//! strongly as they do in a coverlet.
//!
//! # What is *not* here any more
//!
//! The prototype carried its own `Rgb`, its own sRGB transfer and its own
//! 65,536-entry encode LUT in this file. §7.2.6 moved all three into
//! [`crate::field::light`] — that module's own docs name loom as where they
//! came from — so this file is the palette and nothing else. The `luma`
//! spelling went with them: `scripts/lint-wall.sh` check 7 permits the Rec.709
//! coefficients in two files and this is not one of them.

use crate::field::light::Rgb;

/// A dye lot: the yarns on one loom.
///
/// `ground` is the warp and tabby yarn — undyed wool, linen or cotton in
/// almost every historical weave — and `pattern` are the dyed pattern wefts.
/// The four pattern dyes are *not* assumed to be ordered light → dark: which
/// one a pick is thrown in comes from §7.9's `pattern dye` row (depth below
/// the entry point, weighted-quantile banded 60/28/12), and the fourth is the
/// accent the border pinstripe uses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DyeLot {
    /// Human name, for the census and the writeup.
    pub name: &'static str,
    /// Undyed warp / tabby yarn.
    pub ground: Rgb,
    /// A second, darker ground for tonal warp stripes and the selvedge.
    pub ground_shade: Rgb,
    /// Four dyed pattern yarns.
    pub pattern: [Rgb; 4],
    /// Colour of the shadow between the threads.
    pub interstice: Rgb,
}

/// The dye lots, in registry order.
///
/// Six, and the count is load-bearing only in that [`lot_for`] takes a
/// fingerprint-derived value modulo it; the *contents* are authored and are
/// held to §7.2.5's print-proof discipline like every other authored palette.
// The green channel of woad-and-weld is 0.318, which clippy reads as an
// approximation of 1/π. It is a dye, measured off a swatch; the coincidence is
// four digits deep and means nothing.
#[allow(clippy::approx_constant)]
pub const LOTS: [DyeLot; 6] = [
    DyeLot {
        // New England overshot coverlet: indigo and madder on undyed linen.
        name: "indigo & madder",
        ground: Rgb::new(0.878, 0.824, 0.714),
        ground_shade: Rgb::new(0.635, 0.565, 0.451),
        pattern: [
            Rgb::new(0.129, 0.220, 0.361), // indigo
            Rgb::new(0.549, 0.176, 0.114), // madder
            Rgb::new(0.075, 0.129, 0.216), // indigo, second dip
            Rgb::new(0.345, 0.263, 0.180), // walnut
        ],
        interstice: Rgb::new(0.086, 0.075, 0.063),
    },
    DyeLot {
        // Andean: cochineal and gold on a dark alpaca ground.
        name: "cochineal & alpaca",
        ground: Rgb::new(0.192, 0.161, 0.145),
        ground_shade: Rgb::new(0.106, 0.090, 0.082),
        pattern: [
            Rgb::new(0.620, 0.141, 0.239), // cochineal
            Rgb::new(0.788, 0.612, 0.180), // gold / q'olle
            Rgb::new(0.169, 0.290, 0.447), // indigo
            Rgb::new(0.847, 0.788, 0.667), // undyed cream
        ],
        interstice: Rgb::new(0.047, 0.039, 0.035),
    },
    DyeLot {
        // Japanese kasuri: four dips of indigo on undyed cotton.
        name: "kasuri indigo",
        ground: Rgb::new(0.910, 0.878, 0.808),
        ground_shade: Rgb::new(0.702, 0.678, 0.624),
        pattern: [
            Rgb::new(0.106, 0.173, 0.271), // kon — deep indigo
            Rgb::new(0.200, 0.329, 0.478), // hanada
            Rgb::new(0.431, 0.549, 0.663), // asagi
            Rgb::new(0.129, 0.125, 0.118), // sumi
        ],
        interstice: Rgb::new(0.098, 0.098, 0.098),
    },
    DyeLot {
        // Diné (Navajo) chief-blanket palette: rust, cream, charcoal.
        name: "rust & cream",
        ground: Rgb::new(0.808, 0.741, 0.612),
        ground_shade: Rgb::new(0.573, 0.510, 0.416),
        pattern: [
            Rgb::new(0.612, 0.259, 0.145), // rust
            Rgb::new(0.161, 0.149, 0.137), // charcoal
            Rgb::new(0.918, 0.878, 0.808), // bleached cream
            Rgb::new(0.400, 0.129, 0.098), // deep madder
        ],
        interstice: Rgb::new(0.078, 0.071, 0.063),
    },
    DyeLot {
        // Dyer's garden: weld yellow, woad green, madder rose.
        name: "weld & woad",
        ground: Rgb::new(0.894, 0.859, 0.749),
        ground_shade: Rgb::new(0.596, 0.549, 0.435),
        pattern: [
            Rgb::new(0.157, 0.318, 0.235), // woad + weld, deep green
            Rgb::new(0.769, 0.596, 0.145), // weld
            Rgb::new(0.541, 0.220, 0.169), // madder
            Rgb::new(0.125, 0.125, 0.110), // iron
        ],
        interstice: Rgb::new(0.078, 0.078, 0.067),
    },
    DyeLot {
        // A low-key lot: saffron and cochineal on tea-dyed wool.
        name: "saffron & iron",
        ground: Rgb::new(0.549, 0.478, 0.376),
        ground_shade: Rgb::new(0.361, 0.302, 0.235),
        pattern: [
            Rgb::new(0.557, 0.126, 0.220), // cochineal
            Rgb::new(0.784, 0.541, 0.165), // saffron
            Rgb::new(0.290, 0.212, 0.161), // walnut
            Rgb::new(0.110, 0.094, 0.082), // iron black
        ],
        interstice: Rgb::new(0.055, 0.047, 0.043),
    },
];

/// The dye lot a binary puts on the loom — §7.9's `dye lot` row.
///
/// **Sketch lane 0**, which §6.4 already reserves for palette-family
/// selection. That is the right input rather than the raw fingerprint: the
/// sketch is built so that *related binaries stay related*, so two builds of
/// the same program come off the loom in the same yarns while an unrelated one
/// usually does not. An earlier prototype version folded fingerprint bytes and
/// put two of the three dogfood subjects in one lot by luck.
#[must_use]
pub fn lot_for(sketch_lane0: u64) -> DyeLot {
    LOTS[(sketch_lane0 % LOTS.len() as u64) as usize]
}

/// Which lot index a sketch lane selects — the census's spelling of
/// [`lot_for`], so a test can name the lot without comparing six colours.
#[must_use]
pub fn lot_index(sketch_lane0: u64) -> usize {
    (sketch_lane0 % LOTS.len() as u64) as usize
}
