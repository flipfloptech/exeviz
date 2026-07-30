//! The cell-coloring stack (design §7.3.5), and the lookup table that makes
//! four million cells cost 26 conversions' worth of work rather than four
//! million.
//!
//! §7.3.5 stacks four Features-derived components onto every cell:
//!
//! 1. the **class color** — the palette anchor for the cell's majority byte
//!    class (§7.3.3);
//! 2. the **opclass tint** — a small hue rotation from the family's 16-entry
//!    table, applied when the cell has an owning function (§7.3.5's
//!    cell-ownership rule) whose dominant opclass is known; unowned cells get
//!    no tint;
//! 3. the **hash grain** — a per-cell lightness jitter of
//!    `±(0.006 × grain_level)` L units from indexed noise (§6.3, layer
//!    `"grain"`, index = cell index), which gives large flat regions a woven
//!    texture instead of dead flatness;
//! 4. **entropy modulation** — the result pulled toward the entropy ramp's hot
//!    stop with weight `(e_cell/4096)^1.6` (§7.4.3), so packed regions glow and
//!    zero padding recedes.
//!
//! # Two quantizations, both normative
//!
//! An Oklch → sRGB conversion is not free: it is three cube roots, three
//! transfer-function `pow`s and a gamut test (§7.4.2). At `k = 11` there are
//! 4,194,304 cells, and converting per cell would cost more than §12.1's whole
//! 1 s budget for a 2048² plate on its own. §7.4.2 states the shape the design
//! wants — "a plate that colors four million tapestry cells does 26
//! conversions' worth of work, not four million" — and this is what delivers
//! it: the stack above is evaluated over a **finite key space** and cached.
//!
//! Not literally 26, though, and the honest number is worth stating: 26 is
//! §7.4.2's count of palette *anchors*, and the tapestry's key is the product of
//! class, tint, grain rung and entropy slot. Measured on real material, the
//! number of conversions actually performed — distinct keys reached — is **210
//! for a 90 KiB utility and 505 for a 1 MiB one with grain off**, multiplied by
//! up to nine when grain is on. Four orders of magnitude below four million,
//! one above 26, and the argument for the table is unaffected: ~500 conversions
//! instead of 4,194,304.
//!
//! Making the key space finite quantizes two of the four inputs. Both choices
//! are output-defining, so both are constants here rather than tuning knobs:
//!
//! * **Grain is a ladder, not a continuum.** [`GRAIN_LADDER_HALF`] fixes nine
//!   steps spanning `±0.006 × grain_level`; the per-cell draw picks a rung with
//!   [`LayerNoise::below`], which is as much "indexed noise" as a unit draw is
//!   and is what §6.3 guarantees is order-independent. At the strongest grain
//!   level the rung spacing is 0.0045 L, near one 8-bit code — the texture is
//!   visible and the ladder is not.
//! * **Entropy is quantized to 1/256 of full scale** ([`ENTROPY_SHIFT`]):
//!   `e_q >> 4`, 257 reachable weights. One step is 16/4096 of the ramp's
//!   input, and the exponent flattens the ramp everywhere except its top, so
//!   the largest color step this can introduce is under two 8-bit codes.
//!
//! Neither quantization touches what the *cell entropy is* (§7.3.4 stays
//! exact, and it is what the ownership and class sweeps see); they bound only
//! how many distinct colors the field can contain.
//!
//! # The grain layer is the plate's largest cost, and it is not a render cost
//!
//! Worth recording where the knob is rather than where the time appears. Grain
//! is per **cell**, and at `k = 11` a cell is 0.9 px on a 2048² canvas — so
//! per-cell jitter becomes per-*pixel* noise, which is precisely what a Paeth
//! filter cannot predict and a deflate stream cannot compress. Measured at
//! 2048², holding everything else fixed and moving only sketch lane 5:
//!
//! ```text
//! 4.96 MiB input, grain level 1:  1.440 s   PNG 2,217,244 bytes
//! 4.96 MiB input, grain level 0:  0.553 s   PNG   755,979 bytes
//! 1.0  MiB input, grain level 3:  1.676 s   PNG 3,381,589 bytes
//! 1.0  MiB input, grain level 0:  0.245 s   PNG   470,326 bytes
//! ```
//!
//! So §12.1's "5 MiB … ≤ 1.0 s" is met with headroom at level 0 and missed at
//! level 1, and which one a binary gets is decided by its fingerprint. What the
//! grain buys at level 1 is a mean per-channel difference of **0.17 of an 8-bit
//! code** — below the quantization threshold over 99% of the canvas.
//!
//! The conclusion to *avoid* is "the encoder is the bottleneck, so this is
//! PR 15's problem": the encoder's workload is set here. The knob is
//! `PLATE_VERSION`-priced and is therefore deliberately **not** turned in this
//! PR — PR 13 replaces the tapestry's colour model and geometry wholesale, and
//! spending a version bump on a layer that is about to be rewritten would buy
//! nothing. It is recorded here so the rewrite inherits the measurement instead
//! of rediscovering it. Options that keep §7.3.5's intent: scale the amplitude
//! (or the rung count) by cells-per-pixel, so the texture stays visible where
//! cells are large and vanishes where they are sub-pixel; or apply the grain
//! per output pixel-block rather than per cell.

use exeviz_core::features::{ByteClass, OpClass};

use crate::palette::Palette;
use crate::seed::LayerNoise;

/// Tint slots: one for "no owning function" plus one per §14.2 opclass.
const TINT_SLOTS: usize = 1 + 16;

/// Half-width of the grain ladder: rungs run `−4 ..= +4`, nine in all.
pub(super) const GRAIN_LADDER_HALF: u32 = 4;

/// Number of grain rungs, `2 × GRAIN_LADDER_HALF + 1`.
pub(super) const GRAIN_SLOTS: usize = 2 * GRAIN_LADDER_HALF as usize + 1;

/// Per-level grain amplitude in Oklch L units (§7.3.5): the jitter is
/// `±(GRAIN_L_PER_LEVEL × grain_level)`.
pub(super) const GRAIN_L_PER_LEVEL: f64 = 0.006;

/// Right shift applied to `entropy_q` before it keys the table.
pub(super) const ENTROPY_SHIFT: u32 = 4;

/// Reachable entropy keys: `4096 >> 4` inclusive.
const ENTROPY_SLOTS: usize = (4_096 >> ENTROPY_SHIFT) + 1;

/// Byte classes (§3.6).
const CLASS_SLOTS: usize = 13;

/// Sentinel for "not computed yet" in the packed table.
const UNCOMPUTED: u32 = u32::MAX;

/// §7.3.5's coloring stack, memoized.
#[derive(Debug)]
pub(super) struct CellPalette<'a> {
    palette: &'a Palette,
    /// Sketch lane 5 (§6.4). Level 0 means no grain at all, which is a
    /// *structural* case rather than an amplitude that happens to be zero:
    /// it collapses the ladder to one rung, so the table keeps one grain slot.
    grain_level: u32,
    /// `GRAIN_L_PER_LEVEL × grain_level`.
    grain_amplitude: f64,
    /// `0x00RRGGBB`, or [`UNCOMPUTED`].
    table: Vec<u32>,
    background: [u8; 3],
}

impl<'a> CellPalette<'a> {
    /// The stack for one render.
    ///
    /// `grain_level` is sketch lane 5 (§6.4); the ±0.006-per-level amplitude is
    /// §7.3.5's.
    pub(super) fn new(palette: &'a Palette, grain_level: u32) -> Self {
        CellPalette {
            palette,
            grain_level,
            grain_amplitude: GRAIN_L_PER_LEVEL * f64::from(grain_level),
            table: vec![UNCOMPUTED; CLASS_SLOTS * TINT_SLOTS * GRAIN_SLOTS * ENTROPY_SLOTS],
            background: palette.background().to_srgb8(),
        }
    }

    /// The flat near-black field everything sits on (§7.4.2) — also what a
    /// cell past EOF paints (§7.3.1).
    pub(super) fn background(&self) -> [u8; 3] {
        self.background
    }

    /// The grain rung for a cell, drawn from the `"grain"` layer's indexed
    /// noise at `index = cell index` (§7.3.5, §6.3).
    ///
    /// Level 0 pins every cell to the middle rung, which keeps the table at one
    /// grain slot instead of nine when the sketch asked for no texture.
    pub(super) fn grain_step(&self, noise: LayerNoise, cell_index: u64) -> u8 {
        if self.grain_level == 0 {
            return GRAIN_LADDER_HALF as u8;
        }
        // `below` is bounded by GRAIN_SLOTS, so the cast is exact.
        #[allow(clippy::cast_possible_truncation)]
        {
            noise.below(cell_index, GRAIN_SLOTS as u64) as u8
        }
    }

    /// The sRGB bytes for one cell (§7.3.5).
    pub(super) fn color(
        &mut self,
        class: ByteClass,
        tint: Option<OpClass>,
        grain_step: u8,
        entropy_q: u16,
    ) -> [u8; 3] {
        let class_slot = class.index().min(CLASS_SLOTS - 1);
        let tint_slot = tint.map_or(0, |op| 1 + op.index().min(15));
        let grain_slot = usize::from(grain_step).min(GRAIN_SLOTS - 1);
        let entropy_slot = usize::from(entropy_q.min(4_096) >> ENTROPY_SHIFT);
        let key = ((class_slot * TINT_SLOTS + tint_slot) * GRAIN_SLOTS + grain_slot)
            * ENTROPY_SLOTS
            + entropy_slot;

        let cached = self.table[key];
        if cached != UNCOMPUTED {
            return [
                (cached >> 16) as u8,
                (cached >> 8) as u8,
                (cached & 0xff) as u8,
            ];
        }

        let rgb = self.compute(class, tint, grain_slot, entropy_slot);
        self.table[key] = (u32::from(rgb[0]) << 16) | (u32::from(rgb[1]) << 8) | u32::from(rgb[2]);
        rgb
    }

    /// The stack itself, in §7.3.5's order: anchor → tint → grain → entropy.
    fn compute(
        &self,
        class: ByteClass,
        tint: Option<OpClass>,
        grain_slot: usize,
        entropy_slot: usize,
    ) -> [u8; 3] {
        let mut color = self.palette.byte_class(class);
        if let Some(op) = tint {
            color = color.rotate_hue(self.palette.opclass_tint_deg(op));
        }
        if self.grain_level != 0 {
            // Rung r ∈ [0, 8] maps to (r − 4)/4 ∈ [−1, +1]; both operands are
            // small integers, so the division is exact.
            let rung =
                (grain_slot as f64 - f64::from(GRAIN_LADDER_HALF)) / f64::from(GRAIN_LADDER_HALF);
            color = color.shift_lightness(rung * self.grain_amplitude);
        }
        // The slot's representative entropy: `slot << 4`, which is exactly
        // 4096 at the top so a saturated cell reaches the hot stop.
        let entropy_q = u16::try_from(entropy_slot << ENTROPY_SHIFT).unwrap_or(4_096);
        self.palette.toward_hot(color, entropy_q).to_srgb8()
    }
}

#[cfg(test)]
mod tests {
    use crate::palette::Family;

    use super::*;

    fn palette() -> Palette {
        Palette::resolve(Family::Verdigris, 0, 0.0, LayerNoise::from_u64(0x5eed))
    }

    #[test]
    fn the_table_is_a_cache_and_not_a_second_implementation() {
        let palette = palette();
        let mut cells = CellPalette::new(&palette, 3);
        for class in ByteClass::ALL {
            for tint in [None, Some(OpClass::Mov), Some(OpClass::Crypto)] {
                for grain in 0..GRAIN_SLOTS as u8 {
                    for entropy in [0_u16, 1, 1_000, 4_095, 4_096] {
                        let first = cells.color(class, tint, grain, entropy);
                        let second = cells.color(class, tint, grain, entropy);
                        assert_eq!(first, second, "the cache must not drift");
                        let direct = cells.compute(
                            class,
                            tint,
                            usize::from(grain),
                            usize::from(entropy.min(4_096) >> ENTROPY_SHIFT),
                        );
                        assert_eq!(first, direct);
                    }
                }
            }
        }
    }

    #[test]
    fn each_component_of_the_stack_is_visible() {
        let palette = palette();
        let mut cells = CellPalette::new(&palette, 3);
        let base = cells.color(ByteClass::Code, None, 4, 0);
        assert_ne!(
            base,
            cells.color(ByteClass::Data, None, 4, 0),
            "the class must colour the cell"
        );
        assert_ne!(
            base,
            cells.color(ByteClass::Code, Some(OpClass::Crypto), 4, 0),
            "the opclass tint must be visible"
        );
        assert_ne!(
            base,
            cells.color(ByteClass::Code, None, 0, 0),
            "the grain must be visible"
        );
        assert_ne!(
            base,
            cells.color(ByteClass::Code, None, 4, 4_096),
            "entropy must pull the colour toward the hot stop"
        );
    }

    #[test]
    fn grain_level_zero_flattens_the_ladder() {
        let palette = palette();
        let mut cells = CellPalette::new(&palette, 0);
        let noise = LayerNoise::from_u64(7);
        let middle = cells.color(ByteClass::Data, None, 4, 2_048);
        for cell in 0..64 {
            let step = cells.grain_step(noise, cell);
            assert_eq!(u32::from(step), GRAIN_LADDER_HALF);
            assert_eq!(cells.color(ByteClass::Data, None, step, 2_048), middle);
        }
    }

    #[test]
    fn the_grain_ladder_is_order_independent_and_covers_its_rungs() {
        let palette = palette();
        let cells = CellPalette::new(&palette, 2);
        let noise = LayerNoise::from_u64(0xabcd_ef01);
        let forward: Vec<u8> = (0..4_096).map(|i| cells.grain_step(noise, i)).collect();
        let backward: Vec<u8> = (0..4_096)
            .rev()
            .map(|i| cells.grain_step(noise, i))
            .collect();
        assert_eq!(
            forward,
            backward.into_iter().rev().collect::<Vec<_>>(),
            "the rung must depend on the cell index alone (§6.3)"
        );
        let rungs: std::collections::BTreeSet<u8> = forward.into_iter().collect();
        assert_eq!(rungs.len(), GRAIN_SLOTS, "every rung must be reachable");
    }

    #[test]
    fn entropy_quantization_reaches_both_ends_of_the_ramp() {
        let palette = palette();
        let mut cells = CellPalette::new(&palette, 0);
        let cold = cells.color(ByteClass::Data, None, 4, 0);
        let hot = cells.color(ByteClass::Data, None, 4, 4_096);
        assert_ne!(cold, hot);
        // The top slot is exactly the hot stop, not one step short of it.
        assert_eq!(hot, palette.ramp_high().to_srgb8());
        // A hand-edited sidecar carrying entropy past full scale clamps.
        assert_eq!(cells.color(ByteClass::Data, None, 4, u16::MAX), hot);
    }

    #[test]
    fn every_slot_of_the_key_space_is_addressable() {
        // A key that escaped the table would be an index panic on a hostile
        // sidecar (§9.6), so the clamps are asserted rather than assumed.
        let palette = palette();
        let mut cells = CellPalette::new(&palette, 1);
        for class in ByteClass::ALL {
            for op in OpClass::ALL {
                let _ = cells.color(class, Some(op), 255, u16::MAX);
            }
        }
        assert_eq!(
            cells.table.len(),
            CLASS_SLOTS * TINT_SLOTS * GRAIN_SLOTS * ENTROPY_SLOTS
        );
    }

    #[test]
    fn the_quantization_constants_are_the_documented_ones() {
        // Both are output-defining: a change moves every cell of every render.
        assert_eq!(GRAIN_LADDER_HALF, 4);
        assert_eq!(GRAIN_SLOTS, 9);
        assert_eq!(ENTROPY_SHIFT, 4);
        assert_eq!(ENTROPY_SLOTS, 257);
        assert_eq!(GRAIN_L_PER_LEVEL.to_bits(), 0.006_f64.to_bits());
    }
}
