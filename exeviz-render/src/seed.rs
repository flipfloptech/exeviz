//! Seeding (design §6) — the only source of randomness in the render stage.
//!
//! Three mechanisms, in the order a plate uses them:
//!
//! 1. **Layer seeds** ([`layer_seed`], §6.1). `blake3::derive_key` turns the
//!    fingerprint into an independent 256-bit seed per `(plate, layer)` pair.
//!    The context string **excludes plate versions on purpose**: bumping a
//!    `PLATE_VERSION` must not reshuffle layers that did not change, and
//!    adding a layer (a new context string) never disturbs an existing one.
//! 2. **`ChaCha8Rng`** ([`PlateSeeds::rng`], §6.2). The only RNG type in the
//!    tree; `thread_rng`, `SmallRng` and every clock/PID/env-derived source
//!    are lint-banned. Sequential draws are permitted only where the iteration
//!    order is itself fixed and documented.
//! 3. **Indexed noise** ([`LayerNoise`], §6.3). `splitmix64(seed64 ^ index)`,
//!    which attaches jitter to an element's *identity* rather than to its
//!    position in a loop — so adding one chord does not re-jitter every other
//!    chord, and a parallel or reordered draw loop cannot change a pixel.
//!
//! [`SketchParams`] is the fourth piece: §6.4's normative sketch-lane →
//! parameter table, which is what makes *related binaries look related* while
//! the layer seeds avalanche on any change at all.

use blake3::derive_key;
use exeviz_core::features::{splitmix64, Features, Identity};
use rand_chacha::rand_core::SeedableRng;
use rand_chacha::ChaCha8Rng;

use crate::plate::RenderError;

/// Standard layer name: palette family perturbation (§6.1, §7.4.2).
pub const LAYER_PALETTE: &str = "palette";

/// Standard layer name: layout-level placement decisions (§6.1).
pub const LAYER_LAYOUT: &str = "layout";

/// Standard layer name: per-element geometric jitter (§6.1, §7.2.3).
pub const LAYER_JITTER: &str = "jitter";

/// `2^53` as an exact `f64` literal — the divisor that turns a 53-bit draw
/// into a unit-interval value (§6.3).
///
/// Written out rather than computed: `powi`/`powf` are banned (§10.11) and
/// `(1u64 << 53) as f64` is the same number, so the literal keeps the constant
/// visible in the source the way the design states it.
const TWO_POW_53: f64 = 9_007_199_254_740_992.0;

/// The KDF context for a `(plate, layer)` pair (§6.1).
///
/// Exposed because it is the specification: `"exeviz seed v1 {plate}
/// {layer}"`, with no version field of any kind. A test pins the exact string.
#[must_use]
pub fn layer_context(plate: &str, layer: &str) -> String {
    format!("exeviz seed v1 {plate} {layer}")
}

/// The 256-bit seed for one `(plate, layer)` pair (§6.1).
///
/// ```
/// # use exeviz_render::seed::layer_seed;
/// let fingerprint = [0x11; 32];
/// let a = layer_seed(&fingerprint, "tapestry", "grain");
/// let b = layer_seed(&fingerprint, "tapestry", "glyphs");
/// assert_ne!(a, b, "each layer gets an independent seed");
/// ```
#[must_use]
pub fn layer_seed(fingerprint: &[u8; 32], plate: &str, layer: &str) -> [u8; 32] {
    derive_key(&layer_context(plate, layer), fingerprint)
}

/// The `u64` a layer seed contributes to indexed noise: LE of bytes `[0..8]`
/// (§6.3).
#[must_use]
pub fn layer_seed64(seed: &[u8; 32]) -> u64 {
    let mut head = [0_u8; 8];
    head.copy_from_slice(&seed[..8]);
    u64::from_le_bytes(head)
}

/// Order-independent per-element noise (§6.3).
///
/// `noise(index) = splitmix64(layer_seed64 ^ index)`. The index is the
/// element's identity — a cell index, a span index, a palette slot — never its
/// position in an iteration. Same element ⇒ same jitter, forever.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayerNoise {
    seed64: u64,
}

impl LayerNoise {
    /// Noise for a layer seed (§6.3).
    #[must_use]
    pub fn from_seed(seed: &[u8; 32]) -> Self {
        LayerNoise {
            seed64: layer_seed64(seed),
        }
    }

    /// Noise from a bare `u64`, for tests and for callers that already hold
    /// the folded seed.
    #[must_use]
    pub fn from_u64(seed64: u64) -> Self {
        LayerNoise { seed64 }
    }

    /// The raw 64-bit draw for `index`.
    #[must_use]
    pub fn raw(self, index: u64) -> u64 {
        splitmix64(self.seed64 ^ index)
    }

    /// The draw for `index` in `[0, 1)` (§6.3).
    ///
    /// `(raw >> 11) as f64 / 2^53`: a 53-bit integer converted exactly, then
    /// one IEEE division by a power of two. No transcendental, no rounding
    /// surprise, identical on every target (§10.11).
    #[must_use]
    pub fn unit(self, index: u64) -> f64 {
        // 53 bits, so the `as f64` conversion is exact.
        #[allow(clippy::cast_precision_loss)]
        let mantissa = (self.raw(index) >> 11) as f64;
        mantissa / TWO_POW_53
    }

    /// The draw for `index` in `[-1, 1)`.
    ///
    /// `2·u − 1` on exactly-representable operands; the multiplication and the
    /// subtraction are both IEEE-exact for this range.
    #[must_use]
    pub fn signed(self, index: u64) -> f64 {
        2.0 * self.unit(index) - 1.0
    }

    /// A symmetric bounded perturbation: `signed(index) × amplitude`.
    #[must_use]
    pub fn amplitude(self, index: u64, amplitude: f64) -> f64 {
        self.signed(index) * amplitude
    }

    /// A draw in `0..modulus`, or `0` when `modulus == 0` (never a division by
    /// zero, because hostile `Features` must not panic).
    #[must_use]
    pub fn below(self, index: u64, modulus: u64) -> u64 {
        if modulus == 0 {
            0
        } else {
            self.raw(index) % modulus
        }
    }
}

/// Every seed one plate draws from, rooted in one fingerprint (§6.1).
///
/// Construct once per render and hand it to the layers: the plate id is part
/// of every context, so two plates never share a layer's randomness even when
/// they share a layer *name*.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlateSeeds {
    plate: String,
    fingerprint: [u8; 32],
}

impl PlateSeeds {
    /// Seeds for `plate`, rooted in `fingerprint` (§6.1).
    #[must_use]
    pub fn new(plate: &str, fingerprint: [u8; 32]) -> Self {
        PlateSeeds {
            plate: plate.to_owned(),
            fingerprint,
        }
    }

    /// Seeds rooted in an [`Identity`]'s fingerprint.
    ///
    /// # Errors
    /// [`RenderError::MalformedFeatures`] when `identity.fingerprint` is not
    /// 64 canonical lower-case hex characters. `Features::verify` (§3.9)
    /// refuses to produce such a value; a hand-edited sidecar can still carry
    /// one, and that is an input error rather than a panic (§9.6).
    pub fn from_identity(plate: &str, identity: &Identity) -> Result<Self, RenderError> {
        let fingerprint = identity.fingerprint_bytes().ok_or_else(|| {
            RenderError::malformed(
                "identity.fingerprint",
                "expected 64 lower-case hex characters (§3.2)",
            )
        })?;
        Ok(PlateSeeds::new(plate, fingerprint))
    }

    /// Seeds rooted in a sidecar's identity.
    ///
    /// # Errors
    /// As [`PlateSeeds::from_identity`].
    pub fn from_features(plate: &str, features: &Features) -> Result<Self, RenderError> {
        PlateSeeds::from_identity(plate, &features.identity)
    }

    /// The plate id every context is built from.
    #[must_use]
    pub fn plate(&self) -> &str {
        &self.plate
    }

    /// The identity root (§5.4).
    #[must_use]
    pub fn fingerprint(&self) -> &[u8; 32] {
        &self.fingerprint
    }

    /// This plate's seed for `layer` (§6.1).
    #[must_use]
    pub fn layer_seed(&self, layer: &str) -> [u8; 32] {
        layer_seed(&self.fingerprint, &self.plate, layer)
    }

    /// A `ChaCha8Rng` for `layer` — the only RNG the codebase permits (§6.2).
    ///
    /// Sequential draws from it are permitted only where the iteration order
    /// is itself fixed and documented; where an element has an identity, use
    /// [`PlateSeeds::noise`] instead.
    #[must_use]
    pub fn rng(&self, layer: &str) -> ChaCha8Rng {
        ChaCha8Rng::from_seed(self.layer_seed(layer))
    }

    /// Indexed noise for `layer` (§6.3).
    #[must_use]
    pub fn noise(&self, layer: &str) -> LayerNoise {
        LayerNoise::from_seed(&self.layer_seed(layer))
    }
}

/// The four chord-bundling strengths lane 4 selects (§6.4).
pub const CHORD_BUNDLING: [f64; 4] = [0.65, 0.72, 0.80, 0.88];

/// Palette families to choose from (§7.4.2); lane 0 is taken modulo this.
pub const PALETTE_FAMILY_COUNT: u64 = 8;

/// Hue-nudge modulus for lane 1 (§6.4): `(lane % 25) − 12` half-degrees.
pub const HUE_NUDGE_MODULUS: u64 = 25;

/// Hue-nudge bias for lane 1 (§6.4), in half-degrees.
pub const HUE_NUDGE_BIAS: i64 = 12;

/// Denominator of lane 3's global rotation (§6.4): `(lane % 256) / 256` turn.
pub const ROTATION_STEPS: u64 = 256;

/// §6.4's normative sketch-lane → parameter table, resolved.
///
/// The lane *positions* are part of the contract (§3.2): lane 0 is the palette
/// family, lane 3 the mandala's global rotation, and so on. Coarse look comes
/// from here — stable under a small semantic change, because each MinHash lane
/// survives an f-fraction change with probability ≈ 1 − 2f (§5.5) — while fine
/// detail comes from the layer seeds, which avalanche on any change at all.
///
/// Integer-valued parameters are stored as integers so the whole struct is
/// `Eq`: the float forms are accessors, computed with exact divisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SketchParams {
    /// Lane 0: palette family index, `0..8` (§7.4.2).
    pub palette_family: usize,
    /// Lane 1: hue nudge in **half-degrees**, `-12..=12`; see
    /// [`SketchParams::hue_nudge_deg`].
    pub hue_nudge_half_deg: i32,
    /// Lane 2: ring-3 hatch-density tier, `0..4` (§7.2.3).
    pub texture_tier: usize,
    /// Lane 3: global rotation numerator over [`ROTATION_STEPS`]; see
    /// [`SketchParams::rotation_turns`].
    pub rotation_step: u32,
    /// Lane 4: chord-bundling index into [`CHORD_BUNDLING`] (§7.2.5).
    pub chord_bundling: usize,
    /// Lane 5: tapestry grain level, `0..4` (§7.3.5).
    pub grain_level: u32,
    /// Lane 6: constellation glyph set, `0..4` (§7.3.7).
    pub glyph_set: usize,
    /// Lane 7: near-black background variant, `0..4` (§7.4.2).
    pub background_variant: usize,
}

impl SketchParams {
    /// Resolve §6.4's table for one sketch.
    #[must_use]
    pub fn from_sketch(sketch: &[u64; 8]) -> Self {
        // Casts are all from a value already reduced modulo a small constant.
        #[allow(clippy::cast_possible_truncation)]
        SketchParams {
            palette_family: (sketch[0] % PALETTE_FAMILY_COUNT) as usize,
            hue_nudge_half_deg: ((sketch[1] % HUE_NUDGE_MODULUS) as i64 - HUE_NUDGE_BIAS) as i32,
            texture_tier: (sketch[2] % 4) as usize,
            rotation_step: (sketch[3] % ROTATION_STEPS) as u32,
            chord_bundling: (sketch[4] % 4) as usize,
            grain_level: (sketch[5] % 4) as u32,
            glyph_set: (sketch[6] % 4) as usize,
            background_variant: (sketch[7] % 4) as usize,
        }
    }

    /// Resolve §6.4's table for a sidecar's identity.
    #[must_use]
    pub fn from_features(features: &Features) -> Self {
        SketchParams::from_sketch(&features.identity.sketch)
    }

    /// Lane 1 as degrees in `[-6, +6]`, in half-degree steps (§6.4).
    ///
    /// Exact: the numerator is a small integer and the divisor is 2.
    #[must_use]
    pub fn hue_nudge_deg(self) -> f64 {
        f64::from(self.hue_nudge_half_deg) / 2.0
    }

    /// Lane 3 as a fraction of a turn in `[0, 1)` (§6.4).
    ///
    /// Exact: `n / 256` for `n < 256`.
    #[must_use]
    pub fn rotation_turns(self) -> f64 {
        f64::from(self.rotation_step) / 256.0
    }

    /// Lane 4's bundling strength β (§7.2.5).
    #[must_use]
    pub fn chord_beta(self) -> f64 {
        CHORD_BUNDLING[self.chord_bundling % CHORD_BUNDLING.len()]
    }
}

#[cfg(test)]
mod tests {
    use exeviz_core::features::{DiscoveryProvenance, FingerprintKind};
    use rand_chacha::rand_core::Rng;

    use super::*;

    fn identity(fingerprint: &str, sketch: [u64; 8]) -> Identity {
        Identity {
            kind: FingerprintKind::Semantic,
            fingerprint: fingerprint.to_owned(),
            normalization_version: 1,
            sketch,
            discovery: DiscoveryProvenance::none(),
        }
    }

    #[test]
    fn context_strings_carry_no_version() {
        // §6.1: contexts deliberately exclude plate versions, so a
        // PLATE_VERSION bump cannot reshuffle a layer that did not change.
        assert_eq!(
            layer_context("mandala", "palette"),
            "exeviz seed v1 mandala palette"
        );
        assert_eq!(
            layer_context("tapestry", "jitter"),
            "exeviz seed v1 tapestry jitter"
        );
    }

    #[test]
    fn layer_seed_is_the_documented_kdf() {
        let fingerprint = [0xab_u8; 32];
        assert_eq!(
            layer_seed(&fingerprint, "tapestry", "grain"),
            blake3::derive_key("exeviz seed v1 tapestry grain", &fingerprint)
        );
    }

    #[test]
    fn layers_plates_and_fingerprints_are_all_independent() {
        let one = [0x01_u8; 32];
        let two = [0x02_u8; 32];
        assert_ne!(
            layer_seed(&one, "mandala", "palette"),
            layer_seed(&one, "mandala", "layout")
        );
        assert_ne!(
            layer_seed(&one, "mandala", "palette"),
            layer_seed(&one, "tapestry", "palette")
        );
        assert_ne!(
            layer_seed(&one, "mandala", "palette"),
            layer_seed(&two, "mandala", "palette")
        );
    }

    #[test]
    fn indexed_noise_is_order_independent_and_bounded() {
        let noise = LayerNoise::from_u64(0x0123_4567_89ab_cdef);
        // Same element, same jitter — whatever else was drawn in between.
        let expected: Vec<u64> = (0..8).map(|i| noise.raw(i)).collect();
        let reversed: Vec<u64> = (0..8).rev().map(|i| noise.raw(i)).collect();
        assert_eq!(
            expected,
            reversed.into_iter().rev().collect::<Vec<_>>(),
            "noise must depend on the index alone (§6.3)"
        );
        for index in 0..1_000 {
            let unit = noise.unit(index);
            assert!((0.0..1.0).contains(&unit), "unit draw out of range: {unit}");
            let signed = noise.signed(index);
            assert!(
                (-1.0..1.0).contains(&signed),
                "signed draw out of range: {signed}"
            );
            assert!(noise.below(index, 7) < 7);
        }
    }

    #[test]
    fn indexed_noise_matches_the_specified_formula() {
        let noise = LayerNoise::from_u64(0xdead_beef_0bad_f00d);
        assert_eq!(noise.raw(42), splitmix64(0xdead_beef_0bad_f00d ^ 42));
        // The unit interval is (raw >> 11) / 2^53 exactly.
        let raw = noise.raw(42);
        #[allow(clippy::cast_precision_loss)]
        let expected = (raw >> 11) as f64 / 9_007_199_254_740_992.0;
        assert_eq!(noise.unit(42).to_bits(), expected.to_bits());
    }

    #[test]
    fn modulus_zero_does_not_divide_by_zero() {
        // Hostile Features must not panic (§9.6); an empty collection asking
        // for "a random one of these" is the shape that would.
        assert_eq!(LayerNoise::from_u64(1).below(0, 0), 0);
    }

    #[test]
    fn seed64_is_little_endian_over_the_first_eight_bytes() {
        let mut seed = [0_u8; 32];
        seed[..8].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(
            layer_seed64(&seed),
            u64::from_le_bytes([1, 2, 3, 4, 5, 6, 7, 8])
        );
    }

    #[test]
    fn plate_seeds_reject_a_hand_edited_fingerprint() {
        let bad = identity("not a fingerprint", [0; 8]);
        let err = PlateSeeds::from_identity("tapestry", &bad).unwrap_err();
        assert!(matches!(
            err,
            RenderError::MalformedFeatures {
                field: "identity.fingerprint",
                ..
            }
        ));
    }

    #[test]
    fn plate_seeds_are_reproducible_across_instances() {
        let ident = identity(&"3f".repeat(32), [7; 8]);
        let first = PlateSeeds::from_identity("mandala", &ident).unwrap();
        let second = PlateSeeds::from_identity("mandala", &ident).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.layer_seed("chords"), second.layer_seed("chords"));

        let mut rng_a = first.rng(LAYER_LAYOUT);
        let mut rng_b = second.rng(LAYER_LAYOUT);
        let draws_a: Vec<u64> = (0..4).map(|_| rng_a.next_u64()).collect();
        let draws_b: Vec<u64> = (0..4).map(|_| rng_b.next_u64()).collect();
        assert_eq!(draws_a, draws_b);
    }

    #[test]
    fn sketch_table_is_the_normative_one() {
        // §6.4, worked by hand: every lane mapped through its own rule.
        let params = SketchParams::from_sketch(&[11, 30, 6, 300, 9, 2, 15, 7]);
        assert_eq!(params.palette_family, 3); // 11 % 8
        assert_eq!(params.hue_nudge_half_deg, -7); // 30 % 25 - 12
        assert_eq!(params.hue_nudge_deg().to_bits(), (-3.5_f64).to_bits());
        assert_eq!(params.texture_tier, 2); // 6 % 4
        assert_eq!(params.rotation_step, 44); // 300 % 256
        assert_eq!(
            params.rotation_turns().to_bits(),
            (44.0_f64 / 256.0).to_bits()
        );
        assert_eq!(params.chord_bundling, 1); // 9 % 4
        assert_eq!(params.chord_beta().to_bits(), 0.72_f64.to_bits());
        assert_eq!(params.grain_level, 2); // 2 % 4
        assert_eq!(params.glyph_set, 3); // 15 % 4
        assert_eq!(params.background_variant, 3); // 7 % 4
    }

    #[test]
    fn hue_nudge_spans_exactly_plus_or_minus_six_degrees() {
        let mut seen_min = false;
        let mut seen_max = false;
        for lane in 0..HUE_NUDGE_MODULUS {
            let params = SketchParams::from_sketch(&[0, lane, 0, 0, 0, 0, 0, 0]);
            let deg = params.hue_nudge_deg();
            assert!((-6.0..=6.0).contains(&deg), "hue nudge escaped ±6°: {deg}");
            seen_min |= deg.to_bits() == (-6.0_f64).to_bits();
            seen_max |= deg.to_bits() == 6.0_f64.to_bits();
        }
        assert!(seen_min && seen_max, "both ends of ±6° must be reachable");
    }
}
