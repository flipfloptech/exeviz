//! The eight palette families (design §7.4.2) — **placeholder anchor values**.
//!
//! # Read this before changing a number
//!
//! The *structure* below is normative and final: eight families in this order
//! (sketch lane 0 selects by index), each with four near-black background
//! variants (lane 7), 13 byte-class anchors in §3.6's order, 13 `SectionKind`
//! anchors in §3.3's order, a two-stop entropy ramp (§7.4.3), a 16-entry
//! opclass tint table in §14.2's order, and an accent.
//!
//! The *values* are placeholders. Resolved Question 2 schedules the real ones:
//! all eight families proofed in print at the default 2048² size, signed off
//! per family by the user, and frozen **before PR 10 cuts its first golden
//! images** — screen-tuned ramps routinely fail on paper. Because the freeze
//! precedes the first goldens, replacing these numbers costs no
//! `PLATE_VERSION` bump; after that it costs one for every plate.
//!
//! What the first cut does guarantee, and what the tests in the parent module
//! pin, is that the values are *usable*: every anchor is inside Oklch's sane
//! ranges, backgrounds are near-black, each ramp brightens *and* saturates,
//! and no two families share a `Code` anchor.
//!
//! **Every anchor is inside sRGB, and stays inside it after the ±6° hue nudge
//! and the ±0.01 C perturbation** — `every_anchor_is_in_gamut_after_the_nudge_
//! and_the_jitter` asserts exactly that, at the same tolerance the converter
//! uses. This is not decoration. An out-of-gamut anchor still *draws* — the
//! converter reduces its chroma and holds the hue (§7.4.2) — so the failure is
//! silent: the number in this file is not the colour on the page. Twenty-one
//! anchors were in that state when this table was first written (seven at
//! their authored values, the rest only once nudged), the worst by 0.049 C,
//! and the print proof would have signed off numbers nobody would ever see.
//! The chroma ceilings here are therefore real constraints, not preferences:
//! `HighEntropy` and the ramp hot stops sit near the sRGB boundary for their
//! hue and lightness because that is where the boundary is.
//!
//! # For whoever runs the print proof (Resolved Question 2)
//!
//! Three things about *these* numbers that the proof should know before it
//! changes them, all measured rather than felt:
//!
//! * **`aurora::HighEntropy` is the anchor to look at first.** It is L 0.775
//!   C 0.119, and aurora's own `Code` anchor is C 0.130 — so in that one
//!   family the signal anchor is no longer the most chromatic thing on the
//!   plate. It still leads on lightness and it is still the only anchor at the
//!   signal hue, so packed regions do glow; but §7.4.3's intent is that the
//!   hot stop reads as the signal, and this is the one place the sRGB boundary
//!   cost that. (The margin per family, `HighEntropy` C − `Code` C: verdigris
//!   +0.046, oxide +0.004, aurora −0.011, mica +0.036, ember +0.034, tidal
//!   +0.031, gilt +0.033, nocturne +0.022. Oxide is thin for the same reason.)
//!   Buying the chroma back means moving lightness or hue, not chroma: at
//!   aurora's L 0.805 and h 302° the sRGB ceiling is C 0.111, which is why the
//!   anchor also dropped 0.03 in lightness.
//! * **Headroom is deliberately tight, and the guard is why that is safe.**
//!   The nine tightest anchors have between +0.0006 and +0.0010 C to spare
//!   over their worst reachable hue nudge — gilt's ramp hot stop, aurora's and
//!   tidal's and ember's and oxide's `HighEntropy`, three backgrounds, and
//!   tidal's `Code`. They sit where they sit because that is where the gamut
//!   ends, not because those digits were chosen.
//! * **A proof that raises chroma anywhere will meet
//!   `every_anchor_is_in_gamut_after_the_nudge_and_the_jitter`.** It is not
//!   advisory: the sign-off is not finished until it passes, because an anchor
//!   outside the gamut is drawn desaturated and the printed proof would then
//!   be of a colour the code does not contain.
//!
//! # How the first cut was chosen
//!
//! Each family has a base hue and a signal hue. Byte classes and section kinds
//! sit at fixed offsets from the base — structure cool, code on the family
//! hue, strings warm, padding and zeros collapsing toward the background — so
//! a family reads as one palette rather than 26 unrelated swatches. The signal
//! hue is reserved for the entropy ramp's hot stop and the `HighEntropy` byte
//! class, which is what makes packed regions glow (§7.4.3).

use super::{Oklch, BACKGROUND_VARIANTS, BYTE_CLASS_ANCHORS, OPCLASS_TINTS, SECTION_KIND_ANCHORS};

/// One family's complete anchor set (§7.4.2).
#[derive(Debug, Clone, PartialEq)]
pub struct FamilyData {
    /// Working name, as in §7.4.2.
    pub name: &'static str,
    /// Four near-black variants; sketch lane 7 chooses.
    pub backgrounds: [Oklch; BACKGROUND_VARIANTS],
    /// One anchor per §3.6 byte class, in discriminant order.
    pub byte_class: [Oklch; BYTE_CLASS_ANCHORS],
    /// One anchor per §3.3 `SectionKind`, in declaration order. Independent of
    /// `byte_class`: the counts coincide, the meanings do not.
    pub section_kind: [Oklch; SECTION_KIND_ANCHORS],
    /// `[low, high]` — the two-stop entropy ramp of §7.4.3.
    pub ramp: [Oklch; 2],
    /// Hue rotation in degrees per §14.2 opcode class (§7.3.5's cell tint).
    pub opclass_tint_deg: [f64; OPCLASS_TINTS],
    /// Outlines, furniture rules, hairlines (§7.3.6, §7.4.5).
    pub accent: Oklch,
}

/// The eight families of §7.4.2, in the order sketch lane 0 indexes them.
///
/// The order is part of the identity mapping: swapping two entries re-colors
/// every binary whose lane 0 lands on either, so it is a `PLATE_VERSION` event
/// for both plates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Family {
    /// Patinated copper: green-cyan base, chartreuse signal.
    Verdigris,
    /// Iron oxide: orange base, red-orange signal.
    Oxide,
    /// Night sky: green base, violet signal.
    Aurora,
    /// Cool mineral: blue-grey base, cyan signal.
    Mica,
    /// Banked coal: deep orange base, amber signal.
    Ember,
    /// Deep water: blue base, teal signal.
    Tidal,
    /// Gold leaf: olive-gold base, warm gold signal.
    Gilt,
    /// Indigo night: violet base, magenta signal.
    Nocturne,
}

impl Family {
    /// Every family, in lane-0 index order.
    pub const ALL: [Family; 8] = [
        Family::Verdigris,
        Family::Oxide,
        Family::Aurora,
        Family::Mica,
        Family::Ember,
        Family::Tidal,
        Family::Gilt,
        Family::Nocturne,
    ];

    /// The family at `index`, taken modulo the family count so a hostile
    /// sketch lane cannot index out of bounds.
    #[must_use]
    pub fn from_index(index: usize) -> Self {
        Family::ALL[index % Family::ALL.len()]
    }

    /// The family sketch lane 0 selects (§6.4): `lane % 8`.
    #[must_use]
    pub fn from_lane(lane: u64) -> Self {
        // The modulus is the array length, so the cast cannot truncate.
        #[allow(clippy::cast_possible_truncation)]
        Family::from_index((lane % Family::ALL.len() as u64) as usize)
    }

    /// Position in [`Family::ALL`].
    #[must_use]
    pub fn index(self) -> usize {
        self as usize
    }

    /// The working name from §7.4.2.
    #[must_use]
    pub fn name(self) -> &'static str {
        self.data().name
    }

    /// This family's anchors.
    #[must_use]
    pub fn data(self) -> &'static FamilyData {
        match self {
            Family::Verdigris => &VERDIGRIS,
            Family::Oxide => &OXIDE,
            Family::Aurora => &AURORA,
            Family::Mica => &MICA,
            Family::Ember => &EMBER,
            Family::Tidal => &TIDAL,
            Family::Gilt => &GILT,
            Family::Nocturne => &NOCTURNE,
        }
    }
}

/// Shorthand for the tables below: `l`, `chroma`, `hue`.
const fn c(l: f64, chroma: f64, hue_deg: f64) -> Oklch {
    Oklch::new(l, chroma, hue_deg)
}

// The byte-class rows are, in order (§3.6):
//   Header, Code, CodeUnclaimed, ImportStub, Relocation, SymbolTable,
//   AsciiString, Utf16String, HighEntropy, ZeroRun, PadRun, Data, Overlay
// The SectionKind rows are, in order (§3.3):
//   Code, Data, Rodata, Bss, ImportTable, ExportTable, Relocations,
//   Resources, DebugInfo, Symbols, Strings, Header, Other
// The opclass tints are, in order (§14.2):
//   Arith, Logic, Shift, MulDiv, Mov, Stack, CondBranch, Jump,
//   Call, Ret, SimdInt, SimdFp, Crypto, System, Nop, Other

/// Patinated copper — base hue 176°, signal 96°. **Placeholder** (RQ 2).
pub static VERDIGRIS: FamilyData = FamilyData {
    name: "verdigris",
    backgrounds: [
        c(0.130, 0.012, 176.0),
        c(0.116, 0.009, 194.0),
        c(0.146, 0.009, 152.0),
        c(0.122, 0.010, 216.0),
    ],
    byte_class: [
        c(0.610, 0.048, 204.0),
        c(0.740, 0.102, 176.0),
        c(0.545, 0.044, 182.0),
        c(0.745, 0.104, 326.0),
        c(0.580, 0.070, 272.0),
        c(0.505, 0.050, 248.0),
        c(0.770, 0.088, 6.0),
        c(0.700, 0.080, 31.0),
        c(0.800, 0.148, 96.0),
        c(0.235, 0.012, 176.0),
        c(0.360, 0.022, 188.0),
        c(0.470, 0.038, 216.0),
        c(0.550, 0.094, 71.0),
    ],
    section_kind: [
        c(0.745, 0.118, 176.0),
        c(0.580, 0.060, 216.0),
        c(0.660, 0.075, 196.0),
        c(0.400, 0.030, 226.0),
        c(0.720, 0.104, 326.0),
        c(0.700, 0.094, 346.0),
        c(0.560, 0.070, 272.0),
        c(0.680, 0.100, 46.0),
        c(0.480, 0.045, 248.0),
        c(0.520, 0.055, 238.0),
        c(0.760, 0.084, 6.0),
        c(0.620, 0.050, 204.0),
        c(0.450, 0.025, 116.0),
    ],
    ramp: [c(0.550, 0.040, 176.0), c(0.750, 0.140, 96.0)],
    opclass_tint_deg: [
        0.0, 12.0, 24.0, 36.0, -10.0, -20.0, 48.0, -34.0, 60.0, -46.0, 72.0, -58.0, 84.0, -70.0,
        -6.0, 0.0,
    ],
    accent: c(0.860, 0.042, 186.0),
};

/// Iron oxide — base hue 42°, signal 25°. **Placeholder** (RQ 2).
pub static OXIDE: FamilyData = FamilyData {
    name: "oxide",
    backgrounds: [
        c(0.128, 0.014, 42.0),
        c(0.112, 0.020, 28.0),
        c(0.144, 0.010, 62.0),
        c(0.120, 0.017, 12.0),
    ],
    byte_class: [
        c(0.600, 0.046, 70.0),
        c(0.680, 0.128, 42.0),
        c(0.525, 0.048, 48.0),
        c(0.735, 0.100, 192.0),
        c(0.570, 0.068, 138.0),
        c(0.495, 0.048, 114.0),
        c(0.760, 0.086, 232.0),
        c(0.690, 0.078, 257.0),
        c(0.760, 0.132, 25.0),
        c(0.230, 0.013, 42.0),
        c(0.350, 0.024, 54.0),
        c(0.460, 0.040, 82.0),
        c(0.540, 0.092, 297.0),
    ],
    section_kind: [
        c(0.700, 0.126, 42.0),
        c(0.570, 0.062, 82.0),
        c(0.650, 0.078, 62.0),
        c(0.395, 0.032, 92.0),
        c(0.710, 0.106, 192.0),
        c(0.690, 0.096, 212.0),
        c(0.550, 0.072, 138.0),
        c(0.670, 0.102, 272.0),
        c(0.470, 0.046, 114.0),
        c(0.510, 0.056, 104.0),
        c(0.750, 0.086, 232.0),
        c(0.610, 0.052, 70.0),
        c(0.440, 0.026, 342.0),
    ],
    ramp: [c(0.545, 0.042, 42.0), c(0.745, 0.143, 25.0)],
    opclass_tint_deg: [
        0.0, 14.0, 26.0, 38.0, -12.0, -22.0, 50.0, -36.0, 62.0, -48.0, 74.0, -60.0, 86.0, -72.0,
        -8.0, 0.0,
    ],
    accent: c(0.870, 0.040, 52.0),
};

/// Night sky — base hue 148°, signal 302°. **Placeholder** (RQ 2).
pub static AURORA: FamilyData = FamilyData {
    name: "aurora",
    backgrounds: [
        c(0.132, 0.013, 148.0),
        c(0.118, 0.012, 166.0),
        c(0.150, 0.010, 124.0),
        c(0.124, 0.016, 302.0),
    ],
    byte_class: [
        c(0.625, 0.050, 176.0),
        c(0.660, 0.130, 148.0),
        c(0.540, 0.042, 154.0),
        c(0.750, 0.108, 298.0),
        c(0.585, 0.072, 244.0),
        c(0.500, 0.052, 220.0),
        c(0.780, 0.090, 338.0),
        c(0.705, 0.082, 3.0),
        c(0.775, 0.119, 302.0),
        c(0.240, 0.012, 148.0),
        c(0.365, 0.021, 160.0),
        c(0.475, 0.037, 188.0),
        c(0.555, 0.096, 43.0),
    ],
    section_kind: [
        c(0.735, 0.120, 148.0),
        c(0.585, 0.058, 188.0),
        c(0.665, 0.076, 168.0),
        c(0.405, 0.029, 198.0),
        c(0.725, 0.106, 298.0),
        c(0.705, 0.096, 318.0),
        c(0.565, 0.070, 244.0),
        c(0.685, 0.100, 18.0),
        c(0.485, 0.044, 220.0),
        c(0.525, 0.054, 210.0),
        c(0.765, 0.086, 338.0),
        c(0.625, 0.050, 176.0),
        c(0.455, 0.024, 88.0),
    ],
    ramp: [c(0.555, 0.038, 148.0), c(0.755, 0.131, 302.0)],
    opclass_tint_deg: [
        0.0, 10.0, 22.0, 34.0, -9.0, -18.0, 46.0, -32.0, 58.0, -44.0, 70.0, -56.0, 82.0, -68.0,
        -5.0, 0.0,
    ],
    accent: c(0.855, 0.044, 158.0),
};

/// Cool mineral — base hue 250°, signal 208°. **Placeholder** (RQ 2).
pub static MICA: FamilyData = FamilyData {
    name: "mica",
    backgrounds: [
        c(0.134, 0.011, 250.0),
        c(0.120, 0.016, 268.0),
        c(0.152, 0.008, 226.0),
        c(0.126, 0.014, 290.0),
    ],
    byte_class: [
        c(0.615, 0.042, 278.0),
        c(0.720, 0.088, 250.0),
        c(0.550, 0.036, 256.0),
        c(0.740, 0.096, 40.0),
        c(0.575, 0.062, 346.0),
        c(0.500, 0.044, 322.0),
        c(0.775, 0.080, 80.0),
        c(0.700, 0.072, 105.0),
        c(0.795, 0.124, 208.0),
        c(0.238, 0.010, 250.0),
        c(0.358, 0.019, 262.0),
        c(0.468, 0.032, 290.0),
        c(0.548, 0.086, 145.0),
    ],
    section_kind: [
        c(0.730, 0.098, 250.0),
        c(0.575, 0.054, 290.0),
        c(0.655, 0.068, 270.0),
        c(0.398, 0.026, 300.0),
        c(0.715, 0.094, 40.0),
        c(0.695, 0.086, 60.0),
        c(0.555, 0.062, 346.0),
        c(0.675, 0.090, 120.0),
        c(0.475, 0.040, 322.0),
        c(0.515, 0.048, 312.0),
        c(0.755, 0.078, 80.0),
        c(0.615, 0.044, 278.0),
        c(0.445, 0.022, 190.0),
    ],
    ramp: [c(0.560, 0.036, 250.0), c(0.760, 0.118, 208.0)],
    opclass_tint_deg: [
        0.0, 11.0, 21.0, 32.0, -9.0, -19.0, 44.0, -30.0, 56.0, -42.0, 66.0, -54.0, 78.0, -64.0,
        -5.0, 0.0,
    ],
    accent: c(0.880, 0.030, 258.0),
};

/// Banked coal — base hue 28°, signal 66°. **Placeholder** (RQ 2).
pub static EMBER: FamilyData = FamilyData {
    name: "ember",
    backgrounds: [
        c(0.126, 0.016, 28.0),
        c(0.112, 0.022, 14.0),
        c(0.142, 0.012, 48.0),
        c(0.118, 0.019, 358.0),
    ],
    byte_class: [
        c(0.590, 0.052, 56.0),
        c(0.780, 0.108, 28.0),
        c(0.520, 0.046, 34.0),
        c(0.730, 0.098, 178.0),
        c(0.565, 0.066, 124.0),
        c(0.490, 0.046, 100.0),
        c(0.755, 0.084, 218.0),
        c(0.685, 0.076, 243.0),
        c(0.785, 0.142, 66.0),
        c(0.228, 0.014, 28.0),
        c(0.348, 0.025, 40.0),
        c(0.455, 0.041, 68.0),
        c(0.535, 0.090, 283.0),
    ],
    section_kind: [
        c(0.760, 0.116, 28.0),
        c(0.565, 0.064, 68.0),
        c(0.645, 0.080, 48.0),
        c(0.390, 0.033, 78.0),
        c(0.705, 0.108, 178.0),
        c(0.685, 0.098, 198.0),
        c(0.545, 0.074, 124.0),
        c(0.665, 0.104, 258.0),
        c(0.465, 0.047, 100.0),
        c(0.505, 0.057, 90.0),
        c(0.745, 0.088, 218.0),
        c(0.600, 0.054, 56.0),
        c(0.435, 0.027, 328.0),
    ],
    ramp: [c(0.540, 0.044, 28.0), c(0.780, 0.146, 66.0)],
    opclass_tint_deg: [
        0.0, 13.0, 25.0, 37.0, -11.0, -21.0, 49.0, -35.0, 61.0, -47.0, 73.0, -59.0, 85.0, -71.0,
        -7.0, 0.0,
    ],
    accent: c(0.865, 0.046, 38.0),
};

/// Deep water — base hue 214°, signal 176°. **Placeholder** (RQ 2).
pub static TIDAL: FamilyData = FamilyData {
    name: "tidal",
    backgrounds: [
        c(0.129, 0.011, 214.0),
        c(0.115, 0.011, 232.0),
        c(0.147, 0.009, 190.0),
        c(0.121, 0.016, 254.0),
    ],
    byte_class: [
        c(0.605, 0.046, 242.0),
        c(0.640, 0.099, 214.0),
        c(0.535, 0.040, 220.0),
        c(0.735, 0.100, 4.0),
        c(0.570, 0.068, 310.0),
        c(0.495, 0.048, 286.0),
        c(0.765, 0.086, 44.0),
        c(0.695, 0.078, 69.0),
        c(0.785, 0.130, 176.0),
        c(0.232, 0.011, 214.0),
        c(0.352, 0.020, 226.0),
        c(0.462, 0.035, 254.0),
        c(0.542, 0.090, 109.0),
    ],
    section_kind: [
        c(0.700, 0.109, 214.0),
        c(0.570, 0.056, 254.0),
        c(0.650, 0.072, 234.0),
        c(0.392, 0.028, 264.0),
        c(0.710, 0.102, 4.0),
        c(0.690, 0.092, 24.0),
        c(0.550, 0.068, 310.0),
        c(0.670, 0.098, 84.0),
        c(0.470, 0.042, 286.0),
        c(0.510, 0.052, 276.0),
        c(0.750, 0.082, 44.0),
        c(0.605, 0.048, 242.0),
        c(0.440, 0.023, 154.0),
    ],
    ramp: [c(0.550, 0.038, 214.0), c(0.750, 0.123, 176.0)],
    opclass_tint_deg: [
        0.0, 12.0, 23.0, 35.0, -10.0, -20.0, 47.0, -33.0, 59.0, -45.0, 71.0, -57.0, 83.0, -69.0,
        -6.0, 0.0,
    ],
    accent: c(0.875, 0.036, 200.0),
};

/// Gold leaf — base hue 92°, signal 66°. **Placeholder** (RQ 2).
pub static GILT: FamilyData = FamilyData {
    name: "gilt",
    backgrounds: [
        c(0.131, 0.014, 92.0),
        c(0.117, 0.013, 76.0),
        c(0.149, 0.010, 110.0),
        c(0.123, 0.017, 56.0),
    ],
    byte_class: [
        c(0.620, 0.050, 120.0),
        c(0.820, 0.096, 92.0),
        c(0.560, 0.044, 98.0),
        c(0.745, 0.102, 242.0),
        c(0.580, 0.070, 188.0),
        c(0.505, 0.050, 164.0),
        c(0.775, 0.088, 282.0),
        c(0.705, 0.080, 307.0),
        c(0.800, 0.129, 66.0),
        c(0.242, 0.013, 92.0),
        c(0.362, 0.023, 104.0),
        c(0.472, 0.039, 132.0),
        c(0.552, 0.094, 347.0),
    ],
    section_kind: [
        c(0.800, 0.104, 92.0),
        c(0.580, 0.062, 132.0),
        c(0.660, 0.078, 112.0),
        c(0.402, 0.031, 142.0),
        c(0.720, 0.104, 242.0),
        c(0.700, 0.094, 262.0),
        c(0.560, 0.072, 188.0),
        c(0.680, 0.100, 322.0),
        c(0.478, 0.045, 164.0),
        c(0.518, 0.055, 154.0),
        c(0.758, 0.086, 282.0),
        c(0.620, 0.052, 120.0),
        c(0.448, 0.025, 22.0),
    ],
    ramp: [c(0.565, 0.040, 92.0), c(0.790, 0.138, 66.0)],
    opclass_tint_deg: [
        0.0, 9.0, 20.0, 30.0, -8.0, -17.0, 42.0, -29.0, 54.0, -40.0, 64.0, -52.0, 76.0, -62.0,
        -4.0, 0.0,
    ],
    accent: c(0.890, 0.038, 84.0),
};

/// Indigo night — base hue 292°, signal 324°. **Placeholder** (RQ 2).
pub static NOCTURNE: FamilyData = FamilyData {
    name: "nocturne",
    backgrounds: [
        c(0.127, 0.015, 292.0),
        c(0.113, 0.021, 308.0),
        c(0.143, 0.011, 272.0),
        c(0.119, 0.018, 330.0),
    ],
    byte_class: [
        c(0.598, 0.048, 320.0),
        c(0.700, 0.124, 292.0),
        c(0.528, 0.042, 298.0),
        c(0.738, 0.100, 82.0),
        c(0.572, 0.066, 28.0),
        c(0.498, 0.048, 4.0),
        c(0.768, 0.084, 122.0),
        c(0.698, 0.076, 147.0),
        c(0.798, 0.146, 324.0),
        c(0.234, 0.012, 292.0),
        c(0.354, 0.022, 304.0),
        c(0.464, 0.036, 332.0),
        c(0.544, 0.082, 187.0),
    ],
    section_kind: [
        c(0.715, 0.114, 292.0),
        c(0.572, 0.058, 332.0),
        c(0.652, 0.074, 312.0),
        c(0.394, 0.030, 342.0),
        c(0.712, 0.104, 82.0),
        c(0.692, 0.094, 102.0),
        c(0.552, 0.070, 28.0),
        c(0.672, 0.098, 162.0),
        c(0.472, 0.043, 4.0),
        c(0.512, 0.053, 354.0),
        c(0.752, 0.084, 122.0),
        c(0.598, 0.050, 320.0),
        c(0.442, 0.024, 232.0),
    ],
    ramp: [c(0.548, 0.040, 292.0), c(0.752, 0.144, 324.0)],
    opclass_tint_deg: [
        0.0, 10.0, 20.0, 31.0, -9.0, -18.0, 43.0, -31.0, 55.0, -41.0, 67.0, -53.0, 79.0, -65.0,
        -5.0, 0.0,
    ],
    accent: c(0.858, 0.040, 300.0),
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lane_zero_selects_by_modulo_eight() {
        // §6.4: family = lane % 8, and nothing about a hostile lane value may
        // panic.
        assert_eq!(Family::from_lane(0), Family::Verdigris);
        assert_eq!(Family::from_lane(7), Family::Nocturne);
        assert_eq!(Family::from_lane(8), Family::Verdigris);
        assert_eq!(Family::from_lane(u64::MAX), Family::from_index(7));
        assert_eq!(Family::from_index(usize::MAX % 8), Family::from_lane(7));
    }

    #[test]
    fn index_matches_position_in_all() {
        for (index, family) in Family::ALL.into_iter().enumerate() {
            assert_eq!(family.index(), index);
            assert_eq!(Family::from_index(index), family);
        }
    }

    #[test]
    fn names_are_the_working_names_from_the_design() {
        let names: Vec<&str> = Family::ALL.iter().map(|f| f.name()).collect();
        assert_eq!(
            names,
            [
                "verdigris",
                "oxide",
                "aurora",
                "mica",
                "ember",
                "tidal",
                "gilt",
                "nocturne"
            ]
        );
    }
}
