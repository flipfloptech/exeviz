//! The dye box (design §7.12, §7.2.5) — palette provenance **authored**.
//!
//! > Four boxes of six dyes each — ink, indigo, crimson, saffron, verdigris,
//! > shell — with the thirteen byte classes folding onto them with a small
//! > per-class shade offset, so two classes sharing a dye stay siblings rather
//! > than becoming a seventh hue. Traditional marbling uses a handful of
//! > deeply saturated dyes with hard value contrast; **thirteen equal pastels
//! > is precisely the failure the first tapestry was rejected for.**
//!
//! That last clause is why this file exists at all rather than the plate
//! taking one of §7.4.2's eight families: the families are thirteen anchors of
//! comparable lightness and chroma, and a marbled sheet made of thirteen of
//! anything is mud. §7.2.5 records the decision — *palette is per plate* —
//! and lists marbling under **authored**.
//!
//! # Three colour decisions, in the order they apply
//!
//! 1. **Which box** ([`dye_set_for`]) — the binary's own disorder, the mean of
//!    the entropy curve, rather than a sketch lane. An orderly file of tables
//!    and padding gets the austere sumi-and-indigo box; a dense high-entropy
//!    one gets full Turkish colour. §7.12 also records *why* it is not a lane:
//!    it is the only mapping that gave the three demo subjects three different
//!    boxes.
//! 2. **Which dye** ([`class_dye`]) — the byte class picks one of the six and
//!    shifts it by that class's own small offset, so `AsciiString` and
//!    `Utf16String` are two shades of one crimson and not two hues.
//! 3. **The hue convergence** ([`class_dye`] again, with `toward` from
//!    [`dominant_hue`]) — six independent hues at full chroma is a carnival,
//!    and a sixth of a turn toward the majority colour is what makes a sheet
//!    look like it came out of one bath. A genuinely complementary accent
//!    (beyond 100°) is a marbling virtue and is left where it is, quieted.
//!
//! Every colour still goes through the foundation's Oklch machinery (§7.2.5:
//! "What stays shared is the *machinery*"): [`Oklch`] and its gamut-mapped
//! `to_srgb8` are `palette/`'s, not this file's.

use exeviz_core::features::ByteClass;

use crate::palette::{signed_hue_delta, Oklch};

/// One historical dye box: a size, and six dyes to float on it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DyeSet {
    /// The box's name, as the census and the sweep print it.
    pub name: &'static str,
    /// The size itself — the colour of a sheet no pigment reached.
    pub bath: Oklch,
    /// ink, indigo, crimson, saffron, verdigris, shell — in that order, which
    /// is the order [`CLASS_SHADE`] indexes.
    pub dyes: [Oklch; 6],
}

/// The six roles every box fills, for a census and for a test that wants to
/// name one.
pub const DYE_NAMES: [&str; 6] = ["ink", "indigo", "crimson", "saffron", "verdigris", "shell"];

/// Turkish ebru: lamp black, indigo, cochineal crimson, saffron, burnt
/// sienna, shell white, floated on a warm ivory size.
const EBRU: DyeSet = DyeSet {
    name: "ebru",
    bath: Oklch::new(0.90, 0.030, 82.0),
    dyes: [
        Oklch::new(0.150, 0.042, 272.0),
        Oklch::new(0.305, 0.104, 270.0),
        Oklch::new(0.430, 0.165, 27.0),
        Oklch::new(0.700, 0.120, 74.0),
        Oklch::new(0.425, 0.070, 54.0),
        Oklch::new(0.930, 0.024, 84.0),
    ],
};

/// Suminagashi: sumi ink and indigo alone, on unsized paper. Almost
/// monochrome — the rings carry the picture.
const SUMINAGASHI: DyeSet = DyeSet {
    name: "suminagashi",
    bath: Oklch::new(0.945, 0.008, 92.0),
    dyes: [
        Oklch::new(0.135, 0.022, 264.0),
        Oklch::new(0.360, 0.088, 254.0),
        Oklch::new(0.435, 0.115, 22.0),
        Oklch::new(0.845, 0.040, 74.0),
        Oklch::new(0.600, 0.048, 238.0),
        Oklch::new(0.960, 0.008, 92.0),
    ],
};

/// An 18th-century Dutch endpaper: iron-gall black, Prussian blue, madder,
/// yellow ochre, olive, on buff.
const DUTCH: DyeSet = DyeSet {
    name: "dutch",
    bath: Oklch::new(0.865, 0.036, 74.0),
    dyes: [
        Oklch::new(0.145, 0.032, 56.0),
        Oklch::new(0.320, 0.110, 252.0),
        Oklch::new(0.440, 0.180, 30.0),
        Oklch::new(0.805, 0.155, 76.0),
        Oklch::new(0.570, 0.078, 122.0),
        Oklch::new(0.945, 0.028, 80.0),
    ],
};

/// Stormont / Spanish: verdigris and gall green against vermilion and a hard
/// black, on stone grey.
const STORMONT: DyeSet = DyeSet {
    name: "stormont",
    bath: Oklch::new(0.845, 0.018, 118.0),
    dyes: [
        Oklch::new(0.140, 0.028, 158.0),
        Oklch::new(0.470, 0.118, 156.0),
        Oklch::new(0.470, 0.200, 32.0),
        Oklch::new(0.815, 0.150, 94.0),
        Oklch::new(0.290, 0.090, 272.0),
        Oklch::new(0.945, 0.018, 120.0),
    ],
};

/// The four boxes, **coolest first** — which is also the order
/// [`BOX_THRESHOLDS`] walks them in.
pub const DYE_SETS: [DyeSet; 4] = [SUMINAGASHI, DUTCH, EBRU, STORMONT];

/// Entropy-curve means (quantised, `bits × 512`) at which the box changes
/// (§7.12): `< 2150` suminagashi, `< 2600` dutch, `< 3000` ebru, else
/// stormont.
pub const BOX_THRESHOLDS: [u16; 3] = [2_150, 2_600, 3_000];

/// The dye box for a whole-file mean entropy (§7.12).
///
/// The one palette decision in the plate that is about the *binary* rather
/// than about its fingerprint.
#[must_use]
pub fn dye_set_for(mean_entropy_q: u16) -> &'static DyeSet {
    let mut index = 0;
    while index < BOX_THRESHOLDS.len() && mean_entropy_q >= BOX_THRESHOLDS[index] {
        index += 1;
    }
    &DYE_SETS[index]
}

/// How far a dye is rotated onto the sheet's dominant hue (§7.12): **17%**.
pub const CONVERGE: f64 = 0.17;

/// Beyond this hue distance a dye is a complementary accent and is left alone
/// (§7.12): **100°**.
///
/// Past a right angle the "shorter arc" is arbitrary and converging on it
/// turns a saffron into a salmon; a complementary accent is a marbling virtue.
pub const OPPOSED: f64 = 100.0;

/// What an opposed dye is scaled to instead of being rotated: **quieted 12%**
/// (§7.12).
pub const QUIET: f64 = 0.88;

/// `(dye slot, lightness offset, hue offset, chroma factor)` per byte class,
/// indexed by [`ByteClass::index`] (§3.6's thirteen).
///
/// Two classes on one dye stay siblings: the offsets are small enough that the
/// picture still reads as six dyes and not as thirteen.
pub const CLASS_SHADE: [(usize, f64, f64, f64); 13] = [
    // Header — the darkest ink.
    (0, -0.02, -6.0, 0.9),
    // Code — indigo, the workhorse.
    (1, 0.00, 0.0, 1.0),
    // CodeUnclaimed — indigo, muddied.
    (1, -0.07, 12.0, 0.65),
    // ImportStub — saffron, hot.
    (3, -0.04, -12.0, 1.10),
    // Relocation — verdigris.
    (4, 0.00, 0.0, 1.0),
    // SymbolTable — crimson, darkened to maroon.
    (2, -0.10, -10.0, 0.80),
    // AsciiString — crimson.
    (2, 0.03, 6.0, 1.05),
    // Utf16String — crimson, lifted to rose.
    (2, 0.14, 14.0, 0.85),
    // HighEntropy — saffron, deepened rather than brightened.
    (3, -0.05, -4.0, 1.00),
    // ZeroRun — shell white.
    (5, 0.00, 0.0, 1.0),
    // PadRun — ink, lifted to slate.
    (0, 0.14, 8.0, 0.6),
    // Data — verdigris, dropped to a muted sage.
    (4, -0.09, -16.0, 0.58),
    // Overlay — saffron, dulled.
    (3, -0.14, 24.0, 0.7),
];

/// Which of the six dyes a byte class is mixed from.
#[must_use]
pub fn class_slot(class: ByteClass) -> usize {
    CLASS_SHADE[class.index()].0
}

/// The dye a byte class is mixed from, converged onto the sheet's dominant hue
/// (§7.12).
///
/// `toward` is [`dominant_hue`]. Everything within [`OPPOSED`] of it is
/// rotated [`CONVERGE`] of the way onto it; everything beyond is left where it
/// is and quieted to [`QUIET`] of its chroma.
#[must_use]
pub fn class_dye(set: &DyeSet, class: ByteClass, toward: f64) -> Oklch {
    let (slot, dl, dh, cf) = CLASS_SHADE[class.index()];
    let mixed = set.dyes[slot]
        .shift_lightness(dl)
        .rotate_hue(dh)
        .scale_chroma(cf);
    let delta = signed_hue_delta(mixed.hue_deg, toward);
    if delta.abs() <= OPPOSED {
        mixed.rotate_hue(delta * CONVERGE)
    } else {
        mixed.scale_chroma(QUIET)
    }
}

/// The hue every dye on this sheet is pulled toward: the dye carrying the most
/// bytes (§7.12).
///
/// `class_bytes` is summed over the section table, so the order it was
/// accumulated in is the schema's (§3.9) rather than an iteration's, and the
/// argmax below is a total function of it.
#[must_use]
pub fn dominant_hue(set: &DyeSet, class_bytes: &[u64; 13]) -> f64 {
    set.dyes[dominant_slot(class_bytes)].hue_deg
}

/// Which dye slot carries the most bytes — [`dominant_hue`]'s argmax, exposed
/// because a test asserting the convergence has to name the target.
///
/// **Indigo is the incumbent** and only a strictly larger tally displaces it,
/// so a file whose class tally is empty converges on the dye `Code` folds onto
/// rather than on the darkest ink; among slots that do displace it, the first
/// in scan order wins, which makes ties deterministic without a sort.
#[must_use]
pub fn dominant_slot(class_bytes: &[u64; 13]) -> usize {
    let mut per_slot = [0_u64; 6];
    for class in ByteClass::ALL {
        per_slot[class_slot(class)] += class_bytes[class.index()];
    }
    let mut best = 1;
    for slot in 0..per_slot.len() {
        if per_slot[slot] > per_slot[best] {
            best = slot;
        }
    }
    best
}
