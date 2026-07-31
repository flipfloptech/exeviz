//! §7.3.5's cell colour: **class chooses a ramp, measurement chooses the
//! position on it** — the per-class ramp table, the per-class recipes, and the
//! lookup table that makes four million cells cost a few hundred Oklch
//! conversions rather than four million.
//!
//! v1 gave each class one flat anchor (Oklch L 0.47–0.80, C 0.04–0.15 — one
//! mid-tone, thirteen times) and modulated it by entropy. That is the
//! flat-picture failure in one sentence: the dominant term was the anchor, so a
//! 17 KB `Data` run painted 17,144 cells the identical pastel and the dynamic
//! range of the whole plate was about 0.35 L.
//!
//! v2, per §7.3.5:
//!
//! 1. **Each of the 13 classes owns a two-stop Oklch ramp** spanning up to
//!    0.89 L. Chroma rides a second driver and falls off as `√(4L(1−L))`, so it
//!    survives into the shadows instead of being eaten by the gamut mapper.
//! 2. **Position on the ramp comes from a per-class recipe** over §7.3.3's
//!    driver record — including, new at `FEATURES_FORMAT_VERSION` 2, the
//!    value-curve band that retires the alignment ripple (§7.3.6).
//! 3. **Tone is σ-standardised per class** — not here; that is
//!    [`tone::standardize`](crate::tone::standardize), applied to this module's
//!    output before it is coloured.
//! 4. **Class identity is earned by feature size** ([`identity`]).
//!
//! # The recipes are the plate's art direction
//!
//! > The recipes are normative per class and live in one table; they are the
//! > plate's art direction and its `PLATE_VERSION`.
//!
//! Five recipes cover the thirteen classes, because the classes fall into five
//! kinds of material and a per-class recipe would be twelve opportunities to
//! overfit. Every coefficient in [`RAMPS`] and in [`drive`] is a
//! `PLATE_VERSION`-priced constant, transcribed from the rescue prototype whose
//! measurements calibrate §11.11 — they are not tuning knobs, and they were
//! environment variables in the prototype precisely so that they would not have
//! to be knobs here.
//!
//! # Cost
//!
//! At `k = 11` there are 4,194,304 cells and every rendered pixel asks for two
//! colours (its own class's and its enclosing class's, blended by [`identity`]).
//! An Oklch → sRGB conversion is three cube roots, three transfer-function
//! `pow`s and a gamut test (§7.4.2), so the stack is evaluated over a
//! **quantized key space** and memoized: 13 classes × 256 tone steps × 12
//! chroma steps × 25 hue steps. One tone step is 1/256 of a ramp, well under
//! one 8-bit code over most of the range; the quantization is output-defining
//! and is why the slot counts are constants here rather than parameters.

use exeviz_core::features::ByteClass;

use crate::palette::{Oklch, Palette};

use super::drivers::{Drivers, FunctionTone};

/// Byte classes (§3.6), each with its own ramp.
pub(super) const CLASS_SLOTS: usize = 13;

/// Tone steps in the memo table — 1/256 of a ramp per step.
const TONE_SLOTS: usize = 256;

/// Chroma steps in the memo table.
const CHROMA_SLOTS: usize = 12;

/// Hue-drift steps in the memo table (§7.4.2's opclass tint, quantized).
const HUE_SLOTS: usize = 25;

/// Widest hue drift a cell may take from its class hue, degrees, full span.
///
/// The opclass tint table spans −72°…+86° and [`FUNCTION_HUE_GAIN`] scales it,
/// so the reachable drift is well inside this; the span is what the memo table
/// quantizes over.
pub(super) const HUE_SPAN_DEG: f64 = 64.0;

/// How much of §7.4.2's opclass tint a function imposes on the cells it owns.
///
/// At 0.28 the reachable drift is −20.2°…+24.1°: enough for a crypto-heavy
/// function to read differently from a string-mover, and small against the
/// class hues it modulates.
///
/// **It does not, on its own, keep a class inside §7.3.9's ±40°** — an earlier
/// version of this comment claimed it did, and the arithmetic is against it:
/// that only holds for a class whose designed offset is within ±16°, and
/// `Relocation` sits at −40°, `Header` at −26° and `Data` at +20°. What keeps
/// the drawn hue inside the discipline is [`hue_room`], which clamps this term
/// into whatever room the class has left; the gain decides how much *tint* a
/// function asks for, not how much it gets.
pub(super) const FUNCTION_HUE_GAIN: f64 = 0.28;

/// §7.3.9's hue discipline, in degrees: how far a class's **drawn** hue may sit
/// from the anchor the section gives it. See [`hue_room`].
pub(super) const HUE_DISCIPLINE_DEG: f64 = 40.0;

/// Sentinel for "not computed yet" in the packed table.
const UNCOMPUTED: u32 = u32::MAX;

/// Base chroma unit, before a ramp's own multiplier and the lightness envelope.
const CHROMA_UNIT: f64 = 0.162;

/// Floor on the chroma envelope's driver: even an unsaturated cell keeps 30% of
/// its ramp's chroma, so a class never turns grey.
const CHROMA_FLOOR: f64 = 0.30;

/// Shadow-lift exponent (§7.3.5).
///
/// The first v2 pass used a smoothstep here, which has zero derivative at both
/// ends and therefore *crushes* the tails: 11.7% of the plate came out below
/// RGB 8, scattered as black speckle through the code field. A mild `t^0.82`
/// lifts the shadows instead, keeping the range without the holes.
const SHADOW_LIFT: f64 = 0.82;

/// One class's ramp.
///
/// `l_lo`/`l_hi` are Oklch lightness; `chroma` multiplies [`CHROMA_UNIT`];
/// `heat` is how far the hot end drifts toward the family's signal hue;
/// `hue_off` is degrees from the family's own `Code` hue (§7.3.9).
#[derive(Debug, Clone, Copy)]
struct Ramp {
    l_lo: f64,
    l_hi: f64,
    chroma: f64,
    heat: f64,
    hue_off: f64,
}

const fn ramp(l_lo: f64, l_hi: f64, chroma: f64, heat: f64, hue_off: f64) -> Ramp {
    Ramp {
        l_lo,
        l_hi,
        chroma,
        heat,
        hue_off,
    }
}

/// Per-class ramps, in §3.6 order — §7.3.5's table.
///
/// The lightness windows are deliberately *overlapping but offset*: a class is
/// still readable as a tonal register (zeros sit in the bottom eighth, packed
/// data in the top third) while every one of them has at least 0.45 L of
/// internal range to spend on the signal.
///
/// Hues are §7.3.9's — **designed offsets from the family's own `Code` hue**,
/// not the thirteen scattered anchors of §7.4.2's first cut. Reading v1's debug
/// dump for `ls` explains the rejection as well as anything: the code field
/// resolved to hue 47° (rust), the ASCII strings — 7.9% of the plate, in one
/// solid block — to 316° (magenta), and the import stubs to 166° (green). Three
/// unrelated hues, none of them chosen. Here everything structural sits within
/// ±40° of the family hue, strings sit at the complement (+152°) at half chroma
/// as a deliberate cool counterpoint, and `HighEntropy` keeps the family signal
/// hue as the one luminous accent.
static RAMPS: [Ramp; CLASS_SLOTS] = [
    // Header — structural, cool side of the family hue.
    ramp(0.110, 0.790, 0.70, 0.25, -26.0),
    // Code — the widest ramp; most of the picture is this.
    ramp(0.115, 0.905, 0.95, 0.55, 0.0),
    // CodeUnclaimed — same cloth as Code, one register down.
    ramp(0.095, 0.720, 0.62, 0.25, 8.0),
    // ImportStub — an accent, but a *related* one.
    ramp(0.240, 0.960, 1.10, 0.70, 58.0),
    // Relocation.
    ramp(0.070, 0.760, 0.80, 0.30, -40.0),
    // SymbolTable.
    ramp(0.065, 0.700, 0.55, 0.20, -14.0),
    // AsciiString — the complement, at half chroma.
    ramp(0.135, 0.895, 0.58, 0.30, 152.0),
    // Utf16String.
    ramp(0.145, 0.895, 0.62, 0.35, 164.0),
    // HighEntropy — luminous, on the family's signal hue.
    ramp(0.245, 0.975, 1.10, 1.00, 0.0),
    // ZeroRun — the only true black on the plate, and it should stay there.
    ramp(0.030, 0.185, 0.45, 0.05, -8.0),
    // PadRun.
    ramp(0.045, 0.320, 0.50, 0.10, 6.0),
    // Data.
    ramp(0.100, 0.830, 0.62, 0.40, 20.0),
    // Overlay.
    ramp(0.090, 0.850, 0.85, 0.50, 118.0),
];

// ---------------------------------------------------------------------------
// The recipes (§7.3.5 item 2)
// ---------------------------------------------------------------------------

/// Weight of the class-mixture term, shared by every recipe.
///
/// A cell straddling two classes is a boundary cell and is pushed toward the
/// light. There is one class-run boundary every 24–148 bytes on a real binary,
/// so before `bytes.value_curve` this was the finest *measured* mark on the
/// plate; it is now the second finest.
const MIXTURE_WEIGHT: f64 = 0.08;

/// Gain on the whole value-curve band (§3.4.1, §7.3.6).
const BAND_GAIN: f64 = 0.55;

/// Weight of the window's mean byte value within the band.
const BAND_MEAN_WEIGHT: f64 = 0.42;

/// Weight of the window's deviation within the band.
const BAND_DEVIATION_WEIGHT: f64 = 0.85;

/// Deviation the band measures against — roughly the median `mad2/255` of real
/// material, so the term is signed rather than a constant lift.
const BAND_DEVIATION_PIVOT: f64 = 0.18;

/// Function extent, in bytes, at which phase shading reaches full strength.
const PHASE_FULL_BYTES: f64 = 4_096.0;

/// Which recipe a class uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Recipe {
    /// Executable material: the per-function and per-span drivers dominate.
    Exec,
    /// Strings: one run is one string, so run length *is* the content.
    Text,
    /// Container metadata: relocation density is the live driver.
    Meta,
    /// Padding: flat because the bytes are, and entropy is all there is.
    Fill,
    /// Everything else, `Data` and `Overlay` included.
    Bulk,
}

fn recipe(class: ByteClass) -> Recipe {
    match class {
        ByteClass::Code | ByteClass::CodeUnclaimed | ByteClass::ImportStub => Recipe::Exec,
        ByteClass::AsciiString | ByteClass::Utf16String => Recipe::Text,
        ByteClass::Header | ByteClass::Relocation | ByteClass::SymbolTable => Recipe::Meta,
        ByteClass::ZeroRun | ByteClass::PadRun => Recipe::Fill,
        _ => Recipe::Bulk,
    }
}

/// `sin(π·p)` — an extent shaded as a round thread.
///
/// **This was the plan, and per *run* it does not work**; §7.3.5 item 5 records
/// why, because it is re-inventable. A smooth gradient along the Hilbert curve
/// is not a smooth gradient in the plane: consecutive curve cells are plane
/// neighbours, but a cell's plane neighbours are frequently thousands of cells
/// apart on the curve. Rendering `thread(run_phase)` on its own gives literal
/// salt-and-pepper — measured sd 0.31, visually a checkerboard.
///
/// It survives only where the phase runs over a *large* extent, where the turn
/// -over is slow enough for the plane to carry it, which is why the caller
/// scales it by the owning function's length.
fn thread(phase: f64) -> f64 {
    libm::sin(core::f64::consts::PI * phase.clamp(0.0, 1.0))
}

/// The tone and chroma drivers for one cell, each on `[0, 1]` (§7.3.5 item 2).
///
/// `grain` is the per-cell ground jitter (§7.2.1 corollary 1's exempt "uniform
/// ground texture"), added here rather than after standardisation so that a
/// class's σ is measured over the surface the viewer sees.
pub(super) fn drive(drivers: &Drivers, owner: Option<&FunctionTone>, grain: f64) -> (f64, f64) {
    let entropy = drivers.entropy;
    // "How short is the feature this cell is in" — the complement of the size
    // driver, and the one that carries fine structure in the string blocks.
    let detail = 1.0 - drivers.run_scale;
    let boundary = drivers.boundary;

    let (tone, chroma) = match recipe(drivers.class) {
        Recipe::Exec => {
            // Per-function scalars are coherent over 57–601 bytes, so they read
            // as a mosaic of tiles rather than as noise. `size` dominates
            // because it is the one with real spatial contrast.
            let shape = owner.map_or(0.45, |tone| {
                0.42 * tone.size
                    + 0.24 * tone.complexity
                    + 0.20 * tone.branchy
                    + 0.14 * tone.loopiness
            });
            let shade = owner.map_or(0.5, |tone| {
                #[allow(clippy::cast_precision_loss)]
                let long =
                    (tone.end.saturating_sub(tone.start) as f64 / PHASE_FULL_BYTES).clamp(0.0, 1.0);
                0.5 + (thread(drivers.function_phase) - 0.5) * long
            });
            (
                0.28 * entropy
                    + 0.26 * drivers.instr_density
                    + 0.19 * shape
                    + 0.15 * drivers.len_variance
                    + 0.12 * shade,
                0.26 + 0.44 * drivers.len_variance + 0.30 * entropy,
            )
        }
        // Strings: each run is one string, so `detail` is literally "how short
        // is this string" and it is the content of the region. It gets less
        // weight than it wants, because at full strength the string blocks read
        // as snow.
        Recipe::Text => (
            0.56 * entropy + 0.24 * detail + 0.20 * boundary,
            0.32 + 0.44 * detail + 0.24 * entropy,
        ),
        Recipe::Meta => (
            0.44 * entropy + 0.26 * detail + 0.20 * drivers.reloc + 0.10 * boundary,
            0.26 + 0.44 * drivers.reloc + 0.30 * detail,
        ),
        Recipe::Fill => (
            0.62 * entropy + 0.38 * detail,
            0.25 + 0.55 * entropy + 0.20 * detail,
        ),
        Recipe::Bulk => (
            0.52 * entropy + 0.32 * detail + 0.16 * boundary,
            0.24 + 0.54 * entropy + 0.22 * detail,
        ),
    };

    let tone = tone + MIXTURE_WEIGHT * (1.0 - drivers.class_share) + band(drivers) + grain;
    (tone.clamp(0.0, 1.0), chroma.clamp(0.0, 1.0))
}

/// The value-curve band (§3.4.1), which is the plate's finest *measured*
/// frequency (§7.3.6).
///
/// Signed about the mid byte value and about a typical deviation, so a window
/// with nothing unusual in it moves the tone by nothing. This is the term that
/// replaced the two-scale cosine ripple on file offset: the ripple was real
/// structure (binaries are aligned data) but it was not a measurement, and
/// §7.2.1 corollary 1 forbids quoting the finest band of structure to one.
fn band(drivers: &Drivers) -> f64 {
    BAND_GAIN
        * (BAND_MEAN_WEIGHT * (drivers.value_mean - 0.5)
            + BAND_DEVIATION_WEIGHT * (drivers.value_deviation - BAND_DEVIATION_PIVOT))
}

// ---------------------------------------------------------------------------
// Identity earned by feature size (§7.3.5 item 4)
// ---------------------------------------------------------------------------

/// `log2(bytes)` below which a run earns no class identity at all — 2^4.4 ≈ 21
/// bytes.
pub(super) const IDENTITY_FLOOR_LOG2: f64 = 4.4;

/// Width of the knee, in `log2(bytes)` — full identity at 2^9 = 512 bytes.
pub(super) const IDENTITY_KNEE_LOG2: f64 = 4.6;

/// How much of its own class's identity a run earns, `[0, 1]` (§7.3.5 item 4).
///
/// Attributing specks back to their bytes found that **72% of the bright specks
/// in `ls`'s code field were single-cell `Data` runs**, 46% of every
/// `ImportStub` cell was a speck, and 68% of the dark specks were short
/// `ZeroRun` alignment gaps — runs of 1–16 bytes, which at 3.6 px per cell carry
/// no shape, only dirt. So a cell blends between its own class ramp and its
/// locally enclosing class by `log2(run length)`: full identity past ~512 bytes,
/// none below ~24.
///
/// Nothing is hidden — the tone still moves. A 16-byte island reads as a tonal
/// inflection of its surroundings; a 16 KB region reads as a region.
pub(super) fn identity(run_scale: f64) -> f64 {
    ((run_scale * 20.0 - IDENTITY_FLOOR_LOG2) / IDENTITY_KNEE_LOG2).clamp(0.0, 1.0)
}

// ---------------------------------------------------------------------------
// The memoized ramp evaluator
// ---------------------------------------------------------------------------

/// §7.3.5's colour stack, memoized over its quantized key space.
#[derive(Debug)]
pub(super) struct CellPalette {
    /// `0x00RRGGBB` or [`UNCOMPUTED`].
    table: Vec<u32>,
    /// Per class: the resolved hue in degrees, `Code`'s family hue plus the
    /// ramp's designed offset (§7.3.9).
    hue: [f64; CLASS_SLOTS],
    /// The family's signal hue — the hot end of every ramp drifts toward it.
    signal_hue: f64,
}

impl CellPalette {
    /// The stack for one render.
    pub(super) fn new(palette: &Palette) -> Self {
        let base = palette.byte_class(ByteClass::Code).hue_deg;
        let mut hue = [0.0; CLASS_SLOTS];
        for (class, slot) in hue.iter_mut().enumerate() {
            *slot = crate::palette::wrap_degrees(base + RAMPS[class].hue_off);
        }
        CellPalette {
            table: vec![UNCOMPUTED; CLASS_SLOTS * TONE_SLOTS * CHROMA_SLOTS * HUE_SLOTS],
            hue,
            signal_hue: palette.ramp_high().hue_deg,
        }
    }

    /// The sRGB bytes for one cell.
    ///
    /// `tone` and `chroma` are on `[0, 1]`; `hue_drift` is in degrees and is
    /// clamped to ±[`HUE_SPAN_DEG`]/2.
    pub(super) fn color(
        &mut self,
        class: usize,
        tone: f64,
        chroma: f64,
        hue_drift: f64,
    ) -> [u8; 3] {
        let class = class.min(CLASS_SLOTS - 1);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let tone_slot = ((tone.clamp(0.0, 1.0) * (TONE_SLOTS - 1) as f64) + 0.5) as usize;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let chroma_slot = ((chroma.clamp(0.0, 1.0) * (CHROMA_SLOTS - 1) as f64) + 0.5) as usize;
        let normalized = (hue_drift / HUE_SPAN_DEG + 0.5).clamp(0.0, 1.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let hue_slot = ((normalized * (HUE_SLOTS - 1) as f64) + 0.5) as usize;

        let key = ((class * TONE_SLOTS + tone_slot.min(TONE_SLOTS - 1)) * CHROMA_SLOTS
            + chroma_slot.min(CHROMA_SLOTS - 1))
            * HUE_SLOTS
            + hue_slot.min(HUE_SLOTS - 1);
        let cached = self.table[key];
        if cached != UNCOMPUTED {
            return [
                (cached >> 16) as u8,
                (cached >> 8) as u8,
                (cached & 0xff) as u8,
            ];
        }
        let rgb = self.compute(class, tone_slot, chroma_slot, hue_slot);
        self.table[key] = (u32::from(rgb[0]) << 16) | (u32::from(rgb[1]) << 8) | u32::from(rgb[2]);
        rgb
    }

    /// The stack itself: ramp position → chroma envelope → heat → hue drift.
    fn compute(
        &self,
        class: usize,
        tone_slot: usize,
        chroma_slot: usize,
        hue_slot: usize,
    ) -> [u8; 3] {
        let ramp = RAMPS[class.min(CLASS_SLOTS - 1)];
        #[allow(clippy::cast_precision_loss)]
        let position = libm::pow(
            (tone_slot.min(TONE_SLOTS - 1) as f64 / (TONE_SLOTS - 1) as f64).clamp(0.0, 1.0),
            SHADOW_LIFT,
        );
        #[allow(clippy::cast_precision_loss)]
        let saturation = chroma_slot.min(CHROMA_SLOTS - 1) as f64 / (CHROMA_SLOTS - 1) as f64;
        #[allow(clippy::cast_precision_loss)]
        let drift =
            (hue_slot.min(HUE_SLOTS - 1) as f64 / (HUE_SLOTS - 1) as f64 - 0.5) * HUE_SPAN_DEG;

        let lightness = ramp.l_lo + (ramp.l_hi - ramp.l_lo) * position;
        // Chroma has to fall off at both ends of the lightness axis or the
        // gamut mapper eats it silently; `4L(1−L)` is the cheap parabola that
        // tracks the sRGB envelope, and its square root keeps chroma alive
        // further into the shadows — a dark cell reads as deep rust rather than
        // as a hole in the cloth.
        let envelope = libm::sqrt(4.0 * lightness * (1.0 - lightness));
        let chroma = CHROMA_UNIT
            * ramp.chroma
            * envelope
            * (CHROMA_FLOOR + (1.0 - CHROMA_FLOOR) * saturation);

        let hue = self.drawn_hue(class, position, drift);

        Oklch::new(lightness, chroma, hue).to_srgb8()
    }

    /// The hue the plate draws for one cell: the class's anchor, rotated toward
    /// the family's signal hue by `heat·position²` and by the owning function's
    /// opclass tint, **bounded by [`hue_room`]** so §7.3.9's discipline holds on
    /// the drawn hue and not merely on the table.
    ///
    /// `position` is the ramp parameter (the shadow-lifted tone), `drift` the
    /// requested tint in degrees. Shared with the test that guards the
    /// discipline, so the assertion cannot drift away from the implementation.
    fn drawn_hue(&self, class: usize, position: f64, drift: f64) -> f64 {
        let class = class.min(CLASS_SLOTS - 1);
        let ramp = RAMPS[class];
        let base = self.hue[class];
        let delta = crate::palette::signed_hue_delta(base, self.signal_hue);
        // The class's whole hue budget is `room`: the tint spends first,
        // because it identifies a region, and the heat scales into what is
        // left, because it shades one.
        let room = hue_room(class);
        let drift = drift.clamp(-room, room);
        let heat = if room.is_infinite() || delta.abs() <= f64::EPSILON {
            ramp.heat
        } else {
            ramp.heat * ((room - drift.abs()).max(0.0) / delta.abs()).min(1.0)
        } * position
            * position;
        crate::palette::wrap_degrees(base + delta * heat + drift)
    }
}

/// How far a class's **drawn** hue may sit from the anchor §7.3.9 gives it, in
/// degrees — and the fix for a breach the static table could not show.
///
/// §7.3.9 is normative: *"everything structural sits within ±40° of the family
/// hue, strings sit at the complement (+152°) at half chroma […] and
/// `HighEntropy` keeps the family signal hue as the one luminous accent."*
/// [`RAMPS`]' `hue_off` column satisfies it — and the drawn hue did not.
/// `heat` rotates a class toward the family's signal hue with the square of
/// ramp position, so on a family whose signal is far from its `Code` hue
/// (*aurora*: 148° against 302°) an ordinary structural class swung most of the
/// way there: measured over the eight families and the reachable drift,
/// `Relocation` reached **113.9°**, `Code` 108.8° and `Data` 97.7° from the
/// family hue, and two committed fixtures already drew 73.6°. Every family
/// breached, because `Relocation`'s designed offset is −40° and *any* rotation
/// takes it past.
///
/// So the budget is bounded by construction rather than clipped at the output:
/// `drift` is clamped into the room the class has left after its designed
/// offset, and `heat` is *scaled* by what remains — which keeps the hue a
/// smooth, monotone function of ramp position (a clamp on the composed hue
/// would freeze the highlights of a far-signal family into a constant-hue band,
/// which is the hard edge §7.2.1 corollary 2 rejects). The tint spends first
/// because it identifies a region and the heat shades one.
///
/// The three exemptions are §7.3.9's own, and they are exemptions from the
/// *centre* rather than from the bound: the strings and the two accents keep
/// their own designed anchor and may move ±40° about **it**, and `HighEntropy`
/// is unbounded because its ramp *is* family hue → signal hue, which is what
/// "the one luminous accent" means.
fn hue_room(class: usize) -> f64 {
    match ByteClass::ALL[class.min(CLASS_SLOTS - 1)] {
        // Its hot end is the signal hue by specification.
        ByteClass::HighEntropy => f64::INFINITY,
        // Accents: centred on their own anchor, so the whole band is theirs.
        ByteClass::AsciiString
        | ByteClass::Utf16String
        | ByteClass::ImportStub
        | ByteClass::Overlay => HUE_DISCIPLINE_DEG,
        // Structural: centred on the family hue, so the designed offset is
        // already spent.
        _ => (HUE_DISCIPLINE_DEG - RAMPS[class.min(CLASS_SLOTS - 1)].hue_off.abs()).max(0.0),
    }
}

#[cfg(test)]
mod tests {
    use exeviz_core::features::OpClass;

    use crate::palette::Family;
    use crate::seed::LayerNoise;

    use super::*;

    fn palette() -> Palette {
        Palette::resolve(Family::Verdigris, 0, 0.0, LayerNoise::from_u64(0x5eed))
    }

    /// Every class gets a ramp, and every ramp is a real span rather than v1's
    /// single mid-tone (§7.3.5 item 1).
    #[test]
    fn every_class_owns_a_two_stop_ramp_with_range_to_spend() {
        assert_eq!(RAMPS.len(), ByteClass::ALL.len());
        let mut widest: f64 = 0.0;
        for (class, ramp) in ByteClass::ALL.iter().zip(RAMPS.iter()) {
            assert!(ramp.l_hi > ramp.l_lo, "{class:?} has an inverted ramp");
            assert!(ramp.l_lo >= 0.0 && ramp.l_hi <= 1.0, "{class:?} escapes L");
            widest = widest.max(ramp.l_hi - ramp.l_lo);
            // Padding is *supposed* to be a narrow dark register; everything
            // else has to have room to move.
            if !matches!(class, ByteClass::ZeroRun | ByteClass::PadRun) {
                assert!(
                    ramp.l_hi - ramp.l_lo >= 0.45,
                    "{class:?} spans only {}",
                    ramp.l_hi - ramp.l_lo
                );
            }
        }
        // §7.3.5 says "spanning up to 0.89 L — against v1's anchors, which all
        // sat at L 0.47–0.80 (one mid-tone, thirteen times)". Measured on the
        // table the rescue's numbers were taken with, the widest *single* ramp
        // is `Code`'s 0.115 → 0.905 = **0.79**, and the lightness the plate as a
        // whole reaches is 0.030 (`ZeroRun`'s floor) → 0.975 (`HighEntropy`'s
        // ceiling) = 0.945. The prose rounds one of those; the table is what
        // was measured, so the table is what is pinned.
        assert!(widest > 0.78, "the widest ramp spans only {widest}");
        let floor = RAMPS.iter().fold(1.0_f64, |low, ramp| low.min(ramp.l_lo));
        let ceiling = RAMPS.iter().fold(0.0_f64, |high, ramp| high.max(ramp.l_hi));
        assert!(
            ceiling - floor > 0.94,
            "the plate reaches only {} of the lightness axis",
            ceiling - floor
        );
    }

    /// §7.3.9's designed offsets, checked on the table.
    ///
    /// This half is cheap and it is **not** the guard: the table can satisfy
    /// every offset while the drawn hue leaves the band, which is exactly what
    /// shipped in `62e7b62` (see [`hue_room`] and the test below).
    #[test]
    fn the_ramp_table_carries_the_designed_offsets() {
        let palette = palette();
        let cells = CellPalette::new(&palette);
        let base = palette.byte_class(ByteClass::Code).hue_deg;
        for (class, hue) in ByteClass::ALL.iter().zip(cells.hue.iter()) {
            let delta = crate::palette::signed_hue_delta(base, *hue).abs();
            match class {
                // The complement, at half chroma: a deliberate cool
                // counterpoint rather than a clash.
                ByteClass::AsciiString | ByteClass::Utf16String => {
                    assert!(delta > 140.0, "{class:?} is not the complement: {delta}");
                }
                // An accent and an unmapped-bytes marker: related, not
                // structural.
                ByteClass::ImportStub | ByteClass::Overlay => {
                    assert!(delta <= 120.0, "{class:?} drifts {delta}");
                }
                _ => assert!(
                    delta <= HUE_DISCIPLINE_DEG,
                    "{class:?} is {delta}° from the family hue, past §7.3.9's ±40°"
                ),
            }
        }
        // HighEntropy keeps the family signal hue as the one luminous accent:
        // its ramp is fully heated.
        assert!((RAMPS[ByteClass::HighEntropy.index()].heat - 1.0).abs() < 1e-12);
    }

    /// **§7.3.9's discipline, on the hue the plate actually draws** — every
    /// family, the whole ramp, and the whole reachable opclass drift.
    ///
    /// The test this replaces asserted on `cells.hue[class]`, the static
    /// per-class base, and so could never see a `heat` or a drift regression.
    /// Measured on the shipped `62e7b62` it would have had to fail: `aurora`
    /// drew `Relocation` 113.9°, `Code` 108.8° and `Data` 97.7° from the family
    /// hue, and two committed fixtures drew 73.6°.
    ///
    /// The sweep is a superset of what any render can request: `position` is
    /// the ramp parameter the tone slot resolves to, and the drift range is the
    /// widest §7.4.2 tint × [`FUNCTION_HUE_GAIN`] can produce (the memo table
    /// quantizes both, and quantization only ever samples this range).
    #[test]
    fn the_drawn_hue_stays_inside_the_discipline_for_every_family() {
        for family in Family::ALL {
            let palette = Palette::resolve(family, 0, 0.0, LayerNoise::from_u64(0x5eed));
            // The widest tint this family can ask for, scaled by the gain and
            // capped where the memo table saturates it (§7.3.5's key space).
            let reach = OpClass::ALL
                .iter()
                .map(|op| (palette.opclass_tint_deg(*op) * FUNCTION_HUE_GAIN).abs())
                .fold(0.0_f64, f64::max)
                .min(HUE_SPAN_DEG / 2.0);
            assert!(reach > 20.0, "the drift sweep is not reaching: {reach}");
            let cells = CellPalette::new(&palette);
            let family_hue = palette.byte_class(ByteClass::Code).hue_deg;
            let signal = palette.ramp_high().hue_deg;
            for (class, anchor) in ByteClass::ALL.iter().zip(cells.hue.iter()) {
                let index = class.index();
                // Structural classes are measured from the family hue; the
                // accents from their own anchor; `HighEntropy` is §7.3.9's
                // named exemption and is checked separately below.
                if *class == ByteClass::HighEntropy {
                    continue;
                }
                let centre = match class {
                    ByteClass::AsciiString
                    | ByteClass::Utf16String
                    | ByteClass::ImportStub
                    | ByteClass::Overlay => *anchor,
                    _ => family_hue,
                };
                for step in 0..=128 {
                    let position = f64::from(step) / 128.0;
                    for drift_step in -8..=8 {
                        let drift = reach * f64::from(drift_step) / 8.0;
                        let drawn = cells.drawn_hue(index, position, drift);
                        let excursion = crate::palette::signed_hue_delta(centre, drawn).abs();
                        assert!(
                            excursion <= HUE_DISCIPLINE_DEG + 1e-9,
                            "{}: {class:?} draws {excursion:.2}° from its anchor at \
                             position {position:.3}, drift {drift:.2} — past §7.3.9's \
                             ±{HUE_DISCIPLINE_DEG}°",
                            palette.family().data().name
                        );
                    }
                }
            }
            // …and the exemption is a promise, not a hole: `HighEntropy`'s hot
            // end **is** the family's signal hue, which is what makes it the one
            // luminous accent.
            let hot = cells.drawn_hue(ByteClass::HighEntropy.index(), 1.0, 0.0);
            assert!(
                crate::palette::signed_hue_delta(hot, signal).abs() < 1e-9,
                "{}: HighEntropy's hot end is {hot}, not the signal hue {signal}",
                palette.family().data().name
            );
        }
    }

    /// The bound is enforced by *scaling* the process, not by clipping its
    /// output: a class's drawn hue is still monotone in ramp position, so a
    /// far-signal family gets a shorter rotation rather than a frozen
    /// constant-hue band in its highlights (§7.2.1 corollary 2).
    #[test]
    fn the_bounded_hue_is_still_monotone_in_ramp_position() {
        for family in Family::ALL {
            let palette = Palette::resolve(family, 0, 0.0, LayerNoise::from_u64(7));
            let cells = CellPalette::new(&palette);
            for class in ByteClass::ALL {
                let anchor = cells.hue[class.index()];
                let mut previous = 0.0_f64;
                for step in 0..=64 {
                    let position = f64::from(step) / 64.0;
                    let travelled = crate::palette::signed_hue_delta(
                        anchor,
                        cells.drawn_hue(class.index(), position, 0.0),
                    );
                    assert!(
                        travelled.abs() >= previous.abs() - 1e-9,
                        "{class:?} on {} doubles back at position {position}",
                        palette.family().data().name
                    );
                    previous = travelled;
                }
            }
        }
    }

    /// `Relocation` sits at the edge of the band by design, so it has no room
    /// left — and that is a decision worth pinning rather than discovering.
    #[test]
    fn a_class_at_the_edge_of_the_band_spends_its_hue_budget_on_its_offset() {
        assert_eq!(
            hue_room(ByteClass::Relocation.index()).to_bits(),
            0.0_f64.to_bits(),
            "Relocation's designed offset is exactly ±40°, so its hue cannot move"
        );
        assert!(hue_room(ByteClass::Code.index()) > 39.0);
        assert!(hue_room(ByteClass::HighEntropy.index()).is_infinite());
        // The accents are centred on their own anchor, so they keep the whole
        // band whatever their offset is.
        for class in [
            ByteClass::AsciiString,
            ByteClass::Utf16String,
            ByteClass::ImportStub,
            ByteClass::Overlay,
        ] {
            assert!((hue_room(class.index()) - HUE_DISCIPLINE_DEG).abs() < 1e-12);
        }
    }

    #[test]
    fn the_table_is_a_cache_and_not_a_second_implementation() {
        let palette = palette();
        let mut cells = CellPalette::new(&palette);
        for class in 0..CLASS_SLOTS {
            for tone in [0.0, 0.13, 0.5, 0.87, 1.0] {
                for chroma in [0.0, 0.4, 1.0] {
                    for drift in [-32.0, 0.0, 17.0] {
                        let first = cells.color(class, tone, chroma, drift);
                        let second = cells.color(class, tone, chroma, drift);
                        assert_eq!(first, second, "the cache must not drift");
                    }
                }
            }
        }
    }

    /// A hostile sidecar cannot index off the end of the table (§9.6).
    #[test]
    fn every_key_is_clamped_rather_than_trusted() {
        let palette = palette();
        let mut cells = CellPalette::new(&palette);
        for class in [0, CLASS_SLOTS - 1, CLASS_SLOTS, usize::MAX] {
            for tone in [f64::NAN, -5.0, 5.0] {
                let _ = cells.color(class, tone, tone, tone);
            }
        }
        assert_eq!(
            cells.table.len(),
            CLASS_SLOTS * TONE_SLOTS * CHROMA_SLOTS * HUE_SLOTS
        );
    }

    /// The ramp is monotone in tone and the chroma driver is monotone in
    /// chroma: a brighter driver is never drawn darker (§7.2.1 corollary 2's
    /// sibling — a process, not a lookup).
    #[test]
    fn the_ramp_is_monotone_in_its_drivers() {
        let palette = palette();
        let mut cells = CellPalette::new(&palette);
        for class in 0..CLASS_SLOTS {
            let mut previous = -1_i32;
            for step in 0..=64 {
                let tone = f64::from(step) / 64.0;
                let rgb = cells.color(class, tone, 0.5, 0.0);
                let luma = i32::from(rgb[0]) + i32::from(rgb[1]) + i32::from(rgb[2]);
                assert!(
                    luma >= previous - 3,
                    "class {class} dips at tone {tone}: {luma} after {previous}"
                );
                previous = luma;
            }
        }
    }

    /// §7.3.5 item 4's knee, at both ends and in the middle.
    #[test]
    fn identity_is_earned_by_run_length() {
        let scale = |bytes: f64| libm::log2(bytes) / 20.0;
        assert_eq!(identity(scale(4.0)).to_bits(), 0.0_f64.to_bits());
        assert_eq!(identity(scale(16.0)).to_bits(), 0.0_f64.to_bits());
        assert!(
            identity(scale(24.0)) > 0.0 && identity(scale(24.0)) < 0.2,
            "a 24-byte run is barely itself: {}",
            identity(scale(24.0))
        );
        assert!(
            (identity(scale(512.0)) - 1.0).abs() < 1e-9,
            "a 512-byte run is fully itself: {}",
            identity(scale(512.0))
        );
        assert_eq!(identity(scale(16_384.0)).to_bits(), 1.0_f64.to_bits());
        // Monotone and bounded on hostile input.
        assert_eq!(identity(-1.0).to_bits(), 0.0_f64.to_bits());
        assert_eq!(identity(5.0).to_bits(), 1.0_f64.to_bits());
    }

    /// The value-curve band is signed about a neutral window, so a sidecar
    /// whose curve says nothing unusual moves no tone (§7.3.6).
    #[test]
    fn the_value_band_is_signed_about_a_neutral_window() {
        let mut drivers = Drivers::blank();
        assert!(band(&drivers).abs() < 1e-12, "the blank record is neutral");

        drivers.value_mean = 1.0;
        assert!(band(&drivers) > 0.0, "a high-value window lifts the tone");
        drivers.value_mean = 0.0;
        assert!(band(&drivers) < 0.0, "a low-value window lowers it");

        // The deviation half carries the same amount of the band as the mean
        // half at twice the excursion, which is the ratio the prototype
        // measured the +31% median-σ gain with.
        let mut spread = Drivers::blank();
        spread.value_deviation = 1.0;
        assert!(band(&spread) > 0.0);
    }

    /// Every recipe answers on `[0, 1]`, for every class, at the extremes of
    /// every driver — the plate must not depend on a clamp it does not have.
    #[test]
    fn every_recipe_is_bounded_for_every_class() {
        let owner = FunctionTone {
            start: 0,
            end: 65_536,
            size: 1.0,
            branchy: 1.0,
            complexity: 1.0,
            loopiness: 1.0,
            hue_deg: 60.0,
        };
        for class in ByteClass::ALL {
            for extreme in [0.0, 1.0] {
                let drivers = Drivers {
                    class,
                    class_share: extreme,
                    entropy: extreme,
                    run_scale: extreme,
                    boundary: extreme,
                    value_mean: extreme,
                    value_deviation: extreme,
                    instr_density: extreme,
                    len_variance: extreme,
                    reloc: extreme,
                    owner: Some(0),
                    function_phase: extreme,
                };
                for grain in [-0.5, 0.0, 0.5] {
                    for tone in [
                        drive(&drivers, Some(&owner), grain),
                        drive(&drivers, None, grain),
                    ] {
                        assert!((0.0..=1.0).contains(&tone.0), "{class:?}: tone {tone:?}");
                        assert!((0.0..=1.0).contains(&tone.1), "{class:?}: chroma {tone:?}");
                    }
                }
            }
        }
    }

    /// Each recipe has to *move* with its own drivers, or the class is being
    /// coloured by its label again — which is what v1 was rejected for.
    #[test]
    fn each_recipe_moves_with_the_drivers_it_names() {
        let sample = |class: ByteClass, edit: &dyn Fn(&mut Drivers)| {
            let mut drivers = Drivers::blank();
            drivers.class = class;
            drivers.entropy = 0.5;
            drivers.run_scale = 0.5;
            edit(&mut drivers);
            drive(&drivers, None, 0.0).0
        };
        // A difference rather than an inequality: these are `f64`, and the
        // question is whether the driver *moved* the tone, not whether two
        // floats happen to differ in the last bit.
        let moved = |a: f64, b: f64| (a - b).abs() > 1e-9;
        for class in ByteClass::ALL {
            let base = sample(class, &|_| {});
            assert!(
                moved(base, sample(class, &|d| d.entropy = 0.9)),
                "{class:?} ignores entropy"
            );
            assert!(
                moved(base, sample(class, &|d| d.value_mean = 0.9)),
                "{class:?} ignores the value curve"
            );
            assert!(
                moved(base, sample(class, &|d| d.class_share = 0.5)),
                "{class:?} ignores the class mixture"
            );
        }
        // …and the drivers each recipe is *about*.
        assert!(
            moved(
                sample(ByteClass::Code, &|_| {}),
                sample(ByteClass::Code, &|d| d.instr_density = 1.0)
            ),
            "the exec recipe ignores instruction density"
        );
        assert!(
            moved(
                sample(ByteClass::Relocation, &|_| {}),
                sample(ByteClass::Relocation, &|d| d.reloc = 1.0)
            ),
            "the meta recipe ignores relocation density"
        );
        assert!(
            moved(
                sample(ByteClass::AsciiString, &|_| {}),
                sample(ByteClass::AsciiString, &|d| d.run_scale = 0.1)
            ),
            "the text recipe ignores run length"
        );
    }

    /// The constants that decide pixels, pinned by value — the way `plate.rs`
    /// pins `MIN_SIZE`. They are `PLATE_VERSION`-priced, and they were
    /// environment knobs in the prototype precisely so they would not be here.
    #[test]
    fn the_output_defining_constants_are_the_prototypes() {
        assert_eq!(TONE_SLOTS, 256);
        assert_eq!(CHROMA_SLOTS, 12);
        assert_eq!(HUE_SLOTS, 25);
        assert_eq!(SHADOW_LIFT.to_bits(), 0.82_f64.to_bits());
        assert_eq!(CHROMA_UNIT.to_bits(), 0.162_f64.to_bits());
        assert_eq!(MIXTURE_WEIGHT.to_bits(), 0.08_f64.to_bits());
        assert_eq!(BAND_GAIN.to_bits(), 0.55_f64.to_bits());
        assert_eq!(BAND_MEAN_WEIGHT.to_bits(), 0.42_f64.to_bits());
        assert_eq!(BAND_DEVIATION_WEIGHT.to_bits(), 0.85_f64.to_bits());
        assert_eq!(IDENTITY_FLOOR_LOG2.to_bits(), 4.4_f64.to_bits());
        assert_eq!(IDENTITY_KNEE_LOG2.to_bits(), 4.6_f64.to_bits());
        assert_eq!(FUNCTION_HUE_GAIN.to_bits(), 0.28_f64.to_bits());
    }
}
