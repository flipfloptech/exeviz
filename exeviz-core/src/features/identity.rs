//! Identity: fingerprint, sketch, and discovery provenance (design §3.2, §5).
//!
//! The producer is [`crate::identity`]; this module owns the types, the
//! §6.3 finalizer both it and the render stage draw from, and — since PR 8 —
//! the freeze that `NORMALIZATION_VERSION` now carries. Two properties of the
//! shape are load-bearing rather than cosmetic:
//!
//! * `sketch` is eight `u64` MinHash lanes, and §6.4's normative lane→parameter
//!   table means the *positions* are part of the contract — lane 0 selects the
//!   palette family, lane 3 the mandala's global rotation, and so on.
//! * `discovery` records how the function set was obtained, so a fingerprint is
//!   never silently coupled to discovery quality: two runs with the same
//!   fingerprint but different provenance stay distinguishable (§3.2).

use serde::{Deserialize, Serialize};

use crate::features::codec;

/// The identity block (§3.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Identity {
    /// Which construction produced `fingerprint` (§5.4 vs §5.6).
    pub kind: FingerprintKind,
    /// 64 lower-case hex chars (BLAKE3-256), §5.4 / §5.6.
    pub fingerprint: String,
    /// `= NORMALIZATION_VERSION` at analysis time (§2.5, §5.5).
    pub normalization_version: u32,
    /// The eight MinHash lanes (§5.5); positions are normative (§6.4).
    pub sketch: [u64; 8],
    /// How the function set behind the fingerprint was obtained (§3.2).
    pub discovery: DiscoveryProvenance,
}

impl Identity {
    /// The fingerprint as raw bytes — what `blake3::derive_key` seeds every
    /// render layer from (§6.1).
    ///
    /// `None` when the field is not 64 canonical lower-case hex characters,
    /// which `Features::verify` refuses to produce.
    #[must_use]
    pub fn fingerprint_bytes(&self) -> Option<[u8; 32]> {
        codec::decode_lower_hex::<32>(&self.fingerprint)
    }
}

/// The `splitmix64` finalizer, with the committed constants (§5.5, §6.3).
///
/// Two callers, one implementation, and the second one is why this lives in the
/// schema module rather than beside its producer: §5.5 defines a sketch lane as
/// `min over elements of splitmix64(element ^ LANE_SALT[j])`, and §6.3 defines
/// every render-stage jitter as `splitmix64(layer_seed64 ^ index)`. The render
/// crate resolves `exeviz-core` with `types-only` (§2.3) and so cannot reach
/// the analysis side at all; a private copy over there would be a second
/// definition of a function whose whole job is to be the same one everywhere.
///
/// The constants are Vigna's, unchanged, and are part of the sketch's
/// specification: altering one is a `NORMALIZATION_VERSION` event (§5.5) and a
/// `PLATE_VERSION` event for every plate (§6.3).
#[must_use]
pub fn splitmix64(value: u64) -> u64 {
    let mut z = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Which identity construction ran (§5.4, §5.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FingerprintKind {
    /// Over the canonical function multiset and imports (§5.4).
    Semantic,
    /// Over byte-pass products, when canonical discovery is too thin or Tier 2
    /// is unavailable (§5.6). Emits `WarningCode::FingerprintByteOnly`.
    ByteOnly,
}

/// How the function set behind the fingerprint was obtained (§3.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryProvenance {
    /// Phase-1 (`fingerprint_member`) functions (§4.4.2).
    pub canonical_function_count: u32,
    /// Bytes claimed by phase-1 functions.
    pub canonical_code_bytes: u64,
    /// Prologue-scan additions (§4.4.3).
    pub phase2_function_count: u32,
    /// Which seed sources fired, sorted by enum rank and deduplicated (§3.9).
    pub seeds_used: Vec<SeedKind>,
    /// False under `--no-prologue-scan`; phase 1 is flag-independent (§4.4.2).
    pub prologue_scan_enabled: bool,
    /// True when a §4.4.2 budget bound the discovered set.
    pub decode_budget_hit: bool,
}

impl DiscoveryProvenance {
    /// No discovery ran: Tier 1 only, an unsupported ISA, or `--raw-salvage`.
    #[must_use]
    pub fn none() -> Self {
        DiscoveryProvenance {
            canonical_function_count: 0,
            canonical_code_bytes: 0,
            phase2_function_count: 0,
            seeds_used: Vec::new(),
            prologue_scan_enabled: false,
            decode_budget_hit: false,
        }
    }
}

/// Canonical phase-1 seed sources, in the rank order §4.4.2 gathers them —
/// which is also the `seeds_used` sort key (§3.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SeedKind {
    /// The container entry point.
    Entry,
    /// Export table entries.
    Export,
    /// `.symtab` / COFF function symbols.
    Symbol,
    /// `.dynsym` function symbols.
    DynSymbol,
    /// ELF PLT stub targets.
    PltThunk,
    /// PE IAT-referencing jump stubs.
    IatThunk,
    /// PE x64 `.pdata` / `RUNTIME_FUNCTION` entries.
    Pdata,
    /// ELF `.eh_frame` FDE start addresses, parsed with `gimli` (§4.4.2).
    EhFrame,
    /// `.init_array` / `.ctors` entries.
    InitArray,
    /// `.fini_array` entries.
    FiniArray,
    /// PE TLS callbacks.
    TlsCallback,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_decodes_to_the_seed_bytes() {
        let identity = Identity {
            kind: FingerprintKind::Semantic,
            fingerprint: "00ff".repeat(16),
            normalization_version: 1,
            sketch: [0; 8],
            discovery: DiscoveryProvenance::none(),
        };
        let bytes = identity.fingerprint_bytes().expect("canonical hex decodes");
        assert_eq!(bytes.len(), 32);
        assert_eq!(&bytes[..4], [0x00, 0xff, 0x00, 0xff]);
        let bad = Identity {
            fingerprint: "nope".to_owned(),
            ..identity
        };
        assert_eq!(bad.fingerprint_bytes(), None);
    }

    /// The finalizer is a specification, not an implementation detail: these
    /// vectors are Vigna's reference outputs for the first draws of a
    /// splitmix64 sequence seeded at 0, and a change to any constant moves
    /// every sketch lane (§5.5) and every render jitter (§6.3).
    #[test]
    fn splitmix64_matches_the_reference_vectors() {
        assert_eq!(splitmix64(0x0000_0000_0000_0000), 0xe220_a839_7b1d_cdaf);
        assert_eq!(splitmix64(0x9e37_79b9_7f4a_7c15), 0x6e78_9e6a_a1b9_65f4);
        assert_eq!(splitmix64(0x3c6e_f372_fe94_f82a), 0x06c4_5d18_8009_454f);
        // Deterministic and total: no input is special-cased.
        assert_eq!(splitmix64(u64::MAX), splitmix64(u64::MAX));
    }

    #[test]
    fn seed_rank_is_declaration_order() {
        // §4.4.2 gathers seeds in this order and §3.9 sorts `seeds_used` by it,
        // so the derived `Ord` is the specification, not a convenience.
        let mut seeds = vec![
            SeedKind::TlsCallback,
            SeedKind::Entry,
            SeedKind::EhFrame,
            SeedKind::Symbol,
            SeedKind::Export,
        ];
        seeds.sort_unstable();
        assert_eq!(
            seeds,
            [
                SeedKind::Entry,
                SeedKind::Export,
                SeedKind::Symbol,
                SeedKind::EhFrame,
                SeedKind::TlsCallback,
            ]
        );
    }
}
