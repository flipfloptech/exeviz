//! Linear-light shading and the sRGB encode LUT (design §7.2.6, §7.4.4).
//!
//! Shading happens in linear light and is encoded to sRGB exactly once, at the
//! end. Doing it the other way round is what makes CG cloth look like plastic:
//! a Lambert term applied to gamma-encoded values crushes the midtones and the
//! highlight goes chalky.
//!
//! §7.4.4 records why several plates write RGB bytes straight into the pixmap
//! rather than compositing through tiny-skia — "which is permitted and is the
//! reason those plates' shading is specified in linear light with one sRGB
//! encode at the end". This module is that encode, and [`Rgb`] is the value
//! they shade with.
//!
//! # Why the table, and why 65,536 entries
//!
//! The transfer function is a `libm::pow` per channel, and a supersampled
//! shader evaluates it a few times per output pixel: at 2048² with 3 channels
//! and 4× supersampling that is 50 M calls. The LUT is built once — 65,536
//! calls — and indexed after.
//!
//! 65,536 rather than the 4,096 the first attempt used, because the transfer
//! is steepest at the dark end — its slope there is 12.92 — so a coarse table
//! quantises the shadows far more heavily than the highlights, and the shadow
//! pockets between threads band visibly. The length is chosen so that the
//! table is within the *rounding* of the exact transfer rather than adding to
//! it: measured over 4,001 probes the worst deviation from the unrounded
//! transfer is **0.5008 code values** — the rounding and 0.0008 of table —
//! and at most four probes disagree with the correctly rounded transfer at
//! all. `the_table_agrees_with_the_exact_transfer` asserts both rather than
//! assuming them.
//!
//! The table is a **deterministic function of the transfer**, so it is not a
//! committed numeric table under §10.11's "every committed numeric table is
//! regenerated and compared" rule — it is regenerated on every render, and the
//! test compares it against the closed form.

/// Entries in the encode LUT. Output-defining: a different length is a
/// different quantisation and moves pixels.
pub const ENCODE_LUT_LEN: usize = 65_536;

/// sRGB transfer, **decode** direction (encoded → linear).
///
/// `libm::pow`, never `f64::powf` (§10.11).
#[must_use]
pub fn srgb_to_linear(value: f64) -> f64 {
    let value = value.clamp(0.0, 1.0);
    if value <= 0.040_45 {
        value / 12.92
    } else {
        libm::pow((value + 0.055) / 1.055, 2.4)
    }
}

/// sRGB transfer, **encode** direction (linear → encoded).
#[must_use]
pub fn linear_to_srgb(value: f64) -> f64 {
    let value = value.clamp(0.0, 1.0);
    if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * libm::pow(value, 1.0 / 2.4) - 0.055
    }
}

/// A colour, component-wise.
///
/// Whether it is sRGB-encoded or linear-light is the caller's bookkeeping —
/// the type carries no unit — but every method here is a *linear-light*
/// operation, and applying one to encoded values is the mistake the module
/// docs describe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb {
    /// Red.
    pub r: f64,
    /// Green.
    pub g: f64,
    /// Blue.
    pub b: f64,
}

impl Rgb {
    /// A colour.
    #[must_use]
    pub const fn new(r: f64, g: f64, b: f64) -> Self {
        Rgb { r, g, b }
    }

    /// From a `0xRRGGBB` sRGB literal — how an authored palette is written.
    #[must_use]
    pub fn hex(value: u32) -> Self {
        Rgb::new(
            f64::from((value >> 16) & 0xFF) / 255.0,
            f64::from((value >> 8) & 0xFF) / 255.0,
            f64::from(value & 0xFF) / 255.0,
        )
    }

    /// This sRGB-encoded colour in linear light.
    #[must_use]
    pub fn to_linear(self) -> Rgb {
        Rgb::new(
            srgb_to_linear(self.r),
            srgb_to_linear(self.g),
            srgb_to_linear(self.b),
        )
    }

    /// This linear-light colour sRGB-encoded.
    #[must_use]
    pub fn to_srgb(self) -> Rgb {
        Rgb::new(
            linear_to_srgb(self.r),
            linear_to_srgb(self.g),
            linear_to_srgb(self.b),
        )
    }

    /// Component-wise mix; `t = 0` is `self`.
    #[must_use]
    pub fn mix(self, other: Rgb, t: f64) -> Rgb {
        let t = t.clamp(0.0, 1.0);
        Rgb::new(
            self.r + (other.r - self.r) * t,
            self.g + (other.g - self.g) * t,
            self.b + (other.b - self.b) * t,
        )
    }

    /// Uniform scale — a lighting multiplier in linear light.
    #[must_use]
    pub fn scale(self, k: f64) -> Rgb {
        Rgb::new(self.r * k, self.g * k, self.b * k)
    }

    /// Rec. 709 luminance.
    ///
    /// The same coefficients §11.11.1's flatness metric uses — deliberately,
    /// so the crate has one luminance and not two — though the metric applies
    /// them to **sRGB codes** and this applies them to linear light. That is
    /// not a contradiction: §11.11.1 fixes its convention precisely because
    /// the two differ (10.06 against 5.59 on one measured render).
    #[must_use]
    pub fn luma(self) -> f64 {
        0.2126 * self.r + 0.7152 * self.g + 0.0722 * self.b
    }

    /// Push chroma away from (or toward) this colour's own luminance.
    #[must_use]
    pub fn saturate(self, k: f64) -> Rgb {
        let y = self.luma();
        Rgb::new(
            y + (self.r - y) * k,
            y + (self.g - y) * k,
            y + (self.b - y) * k,
        )
    }

    /// Lambert shading: a diffuse term about a mid-grey ambient, in linear
    /// light.
    ///
    /// `ambient + diffuse · max(0, n·l)` as a multiplier on the colour. The
    /// caller supplies the already-normalised dot product, because the surface
    /// normal is the plate's own construction (a thread's cylinder, a hill's
    /// gradient) and this module has no opinion about it.
    #[must_use]
    pub fn lambert(self, cosine: f64, ambient: f64, diffuse: f64) -> Rgb {
        self.scale(ambient + diffuse * cosine.clamp(0.0, 1.0))
    }
}

/// Component-wise sum — additive light, which is what two light sources do.
///
/// The trait rather than an inherent `add`, so `a + b` reads as the arithmetic
/// it is and clippy's `should_implement_trait` has nothing to say.
impl core::ops::Add for Rgb {
    type Output = Rgb;

    fn add(self, other: Rgb) -> Rgb {
        Rgb::new(self.r + other.r, self.g + other.g, self.b + other.b)
    }
}

/// The linear → sRGB → 8-bit table (§7.2.6).
///
/// Built once per render and indexed after; see the module docs for the
/// length.
#[derive(Debug, Clone)]
pub struct SrgbEncoder {
    table: Vec<u8>,
}

impl Default for SrgbEncoder {
    fn default() -> Self {
        SrgbEncoder::new()
    }
}

impl SrgbEncoder {
    /// Build the table.
    #[must_use]
    pub fn new() -> Self {
        let mut table = Vec::with_capacity(ENCODE_LUT_LEN);
        for index in 0..ENCODE_LUT_LEN {
            #[allow(clippy::cast_precision_loss)]
            let linear = index as f64 / (ENCODE_LUT_LEN - 1) as f64;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            table.push((linear_to_srgb(linear) * 255.0 + 0.5) as u8);
        }
        SrgbEncoder { table }
    }

    /// One linear channel as an 8-bit sRGB code value.
    #[must_use]
    pub fn encode(&self, linear: f64) -> u8 {
        if !linear.is_finite() {
            return 0;
        }
        let clamped = linear.clamp(0.0, 1.0);
        #[allow(clippy::cast_precision_loss)]
        let scale = (ENCODE_LUT_LEN - 1) as f64;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let index = (clamped * scale + 0.5) as usize;
        self.table[index.min(ENCODE_LUT_LEN - 1)]
    }

    /// A linear-light colour as sRGB bytes.
    #[must_use]
    pub fn encode_rgb(&self, linear: Rgb) -> [u8; 3] {
        [
            self.encode(linear.r),
            self.encode(linear.g),
            self.encode(linear.b),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_transfer_is_the_standards_and_round_trips() {
        // The two anchors every sRGB implementation must agree on, plus the
        // knee, which is where a wrong threshold shows first.
        assert_eq!(linear_to_srgb(0.0).to_bits(), 0.0_f64.to_bits());
        assert!((linear_to_srgb(1.0) - 1.0).abs() < 1e-12);
        assert!((srgb_to_linear(0.5) - 0.214_041_140_482_232_9).abs() < 1e-12);
        assert!((linear_to_srgb(0.214_041_140_482_232_9) - 0.5).abs() < 1e-9);
        for step in 0..=100 {
            let encoded = f64::from(step) / 100.0;
            let round = linear_to_srgb(srgb_to_linear(encoded));
            assert!((round - encoded).abs() < 1e-9, "{encoded} -> {round}");
        }
        // Out-of-range input is clamped, not extrapolated into a NaN.
        assert_eq!(linear_to_srgb(-1.0).to_bits(), 0.0_f64.to_bits());
        assert!((linear_to_srgb(9.0) - 1.0).abs() < 1e-12);
    }

    /// The table is a deterministic function of the transfer, and the module
    /// docs claim every step is under half a code value. Both are checked.
    #[test]
    fn the_table_agrees_with_the_exact_transfer() {
        let encoder = SrgbEncoder::new();
        // Against the *unrounded* transfer the table can be off by half a
        // code plus the table's own step — measured worst 0.5008 over 4,001
        // probes, i.e. the quantisation and nothing else. Against the
        // correctly *rounded* transfer, which is what a caller compares to,
        // it is off by at most one code and agrees exactly almost everywhere.
        let mut worst = 0.0_f64;
        let mut disagreements = 0_u32;
        for step in 0..=4_000 {
            let linear = f64::from(step) / 4_000.0;
            let exact = linear_to_srgb(linear) * 255.0;
            let tabulated = f64::from(encoder.encode(linear));
            worst = worst.max((exact - tabulated).abs());
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let rounded = (exact + 0.5) as u8;
            if rounded != encoder.encode(linear) {
                disagreements += 1;
            }
        }
        assert!(worst <= 0.51, "worst table error {worst} code values");
        assert!(
            disagreements <= 4,
            "{disagreements} of 4001 probes disagree with the rounded transfer"
        );
        // The anchors, exactly.
        assert_eq!(encoder.encode(0.0), 0);
        assert_eq!(encoder.encode(1.0), 255);
        assert_eq!(encoder.encode(-5.0), 0);
        assert_eq!(encoder.encode(5.0), 255);
        assert_eq!(encoder.encode(f64::NAN), 0);
        // Committed vector: mid-grey (linear 0.2140 encodes to 0.5, which
        // lands on code 127 — 0.5 × 255 = 127.5, and the table rounds the
        // *table entry* rather than the product, so the tie falls low) and the
        // two thread-shadow values that motivated the length.
        assert_eq!(encoder.encode(0.214_041_140_482_232_9), 127);
        assert_eq!(encoder.encode(0.001), 3);
        assert_eq!(encoder.encode(0.0001), 0);
        assert_eq!(encoder.encode_rgb(Rgb::new(1.0, 0.5, 0.0)), [255, 188, 0]);
    }

    #[test]
    fn the_table_is_monotone() {
        // A non-monotone table would band or invert; the property is cheap to
        // hold and the failure is expensive to diagnose from a render.
        let encoder = SrgbEncoder::new();
        let mut previous = 0_u8;
        for index in 0..ENCODE_LUT_LEN {
            #[allow(clippy::cast_precision_loss)]
            let value = encoder.encode(index as f64 / (ENCODE_LUT_LEN - 1) as f64);
            assert!(value >= previous, "table dips at index {index}");
            previous = value;
        }
        assert_eq!(previous, 255);
    }

    #[test]
    fn linear_light_operations_are_the_documented_ones() {
        let ink = Rgb::hex(0x33_66_99);
        assert!((ink.r - 51.0 / 255.0).abs() < 1e-15);
        assert!((ink.g - 102.0 / 255.0).abs() < 1e-15);
        assert!((ink.b - 153.0 / 255.0).abs() < 1e-15);

        let a = Rgb::new(0.2, 0.4, 0.6);
        let b = Rgb::new(0.6, 0.4, 0.2);
        assert_eq!(a.mix(b, 0.0), a);
        assert_eq!(a.mix(b, 1.0), b);
        assert_eq!(a.mix(b, 0.5), Rgb::new(0.4, 0.4, 0.4));
        assert_eq!(a.mix(b, -3.0), a, "the mix parameter is clamped");
        assert_eq!(a.scale(2.0), Rgb::new(0.4, 0.8, 1.2));
        assert_eq!(a + b, Rgb::new(0.8, 0.8, 0.8));

        // Rec. 709, and saturate(0) collapses to that luminance.
        let luma = a.luma();
        assert!((luma - (0.2126 * 0.2 + 0.7152 * 0.4 + 0.0722 * 0.6)).abs() < 1e-15);
        let grey = a.saturate(0.0);
        assert!((grey.r - luma).abs() < 1e-15 && (grey.b - luma).abs() < 1e-15);
        assert_eq!(a.saturate(1.0), a);

        // Lambert: full ambient at zero incidence, ambient + diffuse at full.
        let lit = ink.lambert(0.0, 0.3, 0.7);
        assert!((lit.r - ink.r * 0.3).abs() < 1e-15);
        let lit = ink.lambert(1.0, 0.3, 0.7);
        assert!((lit.r - ink.r).abs() < 1e-15);
        // A back-facing normal is clamped, never negative light.
        assert_eq!(ink.lambert(-4.0, 0.3, 0.7), ink.lambert(0.0, 0.3, 0.7));
    }

    /// Shading in linear light and shading in encoded light are **not** the
    /// same picture, which is the whole reason this module exists.
    #[test]
    fn shading_in_the_wrong_space_is_visibly_different() {
        let encoder = SrgbEncoder::new();
        let encoded = Rgb::hex(0x80_80_80);
        let right = encoder.encode_rgb(encoded.to_linear().scale(0.5));
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let wrong = [(encoded.r * 0.5 * 255.0 + 0.5) as u8; 3];
        assert_ne!(right, wrong);
        assert!(
            i32::from(right[0]) - i32::from(wrong[0]) > 20,
            "half the light is {right:?} in linear and {wrong:?} encoded"
        );
    }
}
