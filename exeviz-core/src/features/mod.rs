//! The `Features` schema (design §3) — the analysis/render contract.
//!
//! This module is the whole of §3: the type set, the canonical ordering step
//! ([`Features::finalize`], §3.9), the packed base64 codecs ([`codec`], §3.8),
//! and the canonical JSON form ([`Features::to_canonical_json`], §3.10). It is
//! compiled unconditionally — in particular under `--no-default-features
//! --features types-only`, the view `exeviz-render` resolves (§2.3) — so
//! nothing here may reach for the analysis stack.
//!
//! # The two invariants this module exists to keep
//!
//! * **B1 — renderers consume only `Features`** (§2.2). Every visual encoding
//!   must be an explicit field here; if a plate needs a quantity, it is
//!   computed at analysis time and carried, not recomputed from bytes at
//!   render time. The clearest case is entropy: `Section::entropy_q` and the
//!   tapestry's per-cell entropy are both
//!   [`EntropyCurve::mean_q`](EntropyCurve::mean_q) over windows already in
//!   the sidecar (§3.3, §7.3.4).
//! * **B2 — no floating-point values anywhere in this tree** (§2.2). Every
//!   measured quantity is quantized to an integer at analysis time (entropy in
//!   units of 1/512 bit as `u16`, §3.4). Consequence: the sidecar is
//!   byte-stable across platforms, and libm variance cannot exist where there
//!   are no floats. A schema-walk test (§11.8) asserts every JSON number is an
//!   integer, and a source scan asserts no float type appears in these files.
//!
//! # Canonical form (§3.10)
//!
//! Compact `serde_json`, UTF-8, field order = struct declaration order, enums
//! as variant-name strings, no maps, no floats. Declaration order is therefore
//! part of the schema: changing it bumps `FEATURES_FORMAT_VERSION` (§2.5).
//!
//! # Construction
//!
//! Producers (PRs 2, 4–8) fill the collections in whatever order is natural,
//! assigning *provisional* indices, then call [`Features::finalize`] exactly
//! once. `finalize()` sorts every collection by its documented key, assigns
//! indices **after** sorting, rewrites every cross-reference to the post-sort
//! indices, recomputes the aggregates that depend on them, and verifies the
//! structural invariants. No pre-sort index ever escapes (§3.9).

pub mod codec;
pub mod limits;
pub mod quant;

mod bytes;
mod code;
mod container;
mod finalize;
mod identity;
mod text;
mod version;
mod warning;

pub use bytes::{
    ByteClass, ByteFeatures, ClassMap, ClassMapBuilder, ClassRun, DigramField, EntropyCurve,
    TrigramCloud, ValueCurve,
};
pub use code::{
    CallEdge, CallTarget, CodeFeatures, CodeTexture, Discovery, Function, OpClass, TextureRun,
    Thunk, ThunkKind,
};
pub use codec::CodecError;
pub use container::{
    qualified_import_name, Container, Export, Import, RelocDensity, Section, SectionKind, Segment,
    SegmentKind, StringKind, StringRef, StringSample, PERM_R, PERM_W, PERM_X,
};
pub use finalize::FinalizeError;
pub use identity::{splitmix64, DiscoveryProvenance, FingerprintKind, Identity, SeedKind};
pub use text::{
    escape_name_for_token, truncate_middle, TRUNCATION_DIGEST_HEX, TRUNCATION_MARKER,
    TRUNCATION_MIN_BUDGET, TRUNCATION_OVERHEAD,
};
pub use version::{ANALYSIS_VERSION, FEATURES_FORMAT_VERSION, NORMALIZATION_VERSION, TOOL_VERSION};
pub use warning::{Warning, WarningCode};

use serde::{Deserialize, Serialize};

/// The complete analysis result — and the only thing a renderer sees (§3.1).
///
/// Field order is the serialized order (§3.10). The trailing `finalized` flag
/// is bookkeeping rather than schema: it is `#[serde(skip)]`, so it appears in
/// no sidecar byte, and it exists only so [`Features::finalize`] can
/// debug-assert §3.9's "runs exactly once". Deserialization sets it to `true`,
/// because a sidecar is by definition already finalized.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Features {
    /// `= FEATURES_FORMAT_VERSION` (§2.5).
    pub format_version: u32,
    /// `= ANALYSIS_VERSION` (§2.5); asserted by the golden harness (§11.2).
    pub analysis_version: u32,
    /// e.g. `"0.3.1"`; normalized away in golden tests (§11.2).
    pub tool_version: String,
    /// What was analyzed (§3.1).
    pub input: InputInfo,
    /// Fingerprint, sketch, and discovery provenance (§3.2).
    pub identity: Identity,
    /// Container-derived features (§3.3).
    pub container: Container,
    /// Tier 1, byte-level features (§3.4).
    pub bytes: ByteFeatures,
    /// Tier 2, code-level features (§3.5); empty-but-present when unavailable.
    pub code: CodeFeatures,
    /// Structured warnings, sorted (code rank asc, detail asc) (§3.7, §3.9).
    pub warnings: Vec<Warning>,
    /// Bookkeeping, never serialized: has [`Features::finalize`] run?
    #[serde(skip, default = "finalized_when_parsed")]
    pub finalized: bool,
}

/// Deserialized sidecars are finalized by construction — they were written by
/// a run that ended in `finalize()`.
fn finalized_when_parsed() -> bool {
    true
}

impl Features {
    /// The canonical serialized form (§3.10): compact JSON, UTF-8, fields in
    /// declaration order.
    ///
    /// This is what goldens compare, what `--emit-features` writes, and what
    /// `render --features` reads back. Serialization cannot fail: the schema
    /// is structs, sequences, strings, booleans and integers only — no maps
    /// with non-string keys, and no floats to turn into `NaN`.
    #[must_use]
    pub fn to_canonical_json(&self) -> String {
        serde_json::to_string(self).expect("Features serialization cannot fail (§3.10)")
    }

    /// The canonical form as bytes.
    #[must_use]
    pub fn to_canonical_bytes(&self) -> Vec<u8> {
        self.to_canonical_json().into_bytes()
    }

    /// Human-readable JSON for `features --pretty`. **Explicitly
    /// non-canonical** (§3.10): goldens and round-trip tests use the compact
    /// form.
    #[must_use]
    pub fn to_pretty_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("Features serialization cannot fail (§3.10)")
    }

    /// Parse a sidecar.
    ///
    /// # Errors
    /// `serde_json::Error` when the text is not a `Features` document. Unknown
    /// fields are rejected: a sidecar from a different schema shape must fail
    /// loudly, and `format_version` is the supported compatibility channel.
    pub fn from_json_str(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(text)
    }

    /// Parse a sidecar from bytes.
    ///
    /// # Errors
    /// As [`Features::from_json_str`].
    pub fn from_json_slice(bytes: &[u8]) -> Result<Self, serde_json::Error> {
        serde_json::from_slice(bytes)
    }

    /// Read only `format_version` from a sidecar, ignoring everything else.
    ///
    /// A sidecar written by a different schema shape fails
    /// [`Features::from_json_str`] outright (unknown or missing fields are
    /// rejected on purpose), so the CLI reads the version *first* and reports
    /// the mismatch it actually found rather than a serde field error
    /// (§8.2: sidecar `format_version` mismatch is an input error, exit 3).
    ///
    /// `None` when the text is not JSON with a numeric `format_version`.
    #[must_use]
    pub fn peek_format_version(text: &str) -> Option<u32> {
        #[derive(Deserialize)]
        struct Peek {
            format_version: u32,
        }
        serde_json::from_str::<Peek>(text)
            .ok()
            .map(|peek| peek.format_version)
    }
}

/// What was analyzed (§3.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputInfo {
    /// Basename only, as given; may be non-Latin-1 (the render side
    /// transliterates deterministically, §7.4.4). Middle-truncated to
    /// [`SYMBOL_NAME_MAX_BYTES`](limits::SYMBOL_NAME_MAX_BYTES).
    pub filename: String,
    /// Size of the file in bytes.
    pub file_size: u64,
    /// 64 lower-case hex chars: BLAKE3 of the raw file.
    pub file_blake3: String,
    /// Container format, or `Raw` under `--raw-salvage` (§4.10).
    pub format: BinaryFormat,
    /// Architecture; `Other` carries the `object`-crate architecture name.
    pub arch: Arch,
    /// Endianness of the container.
    pub little_endian: bool,
    /// Entry point VA; `0` and meaningless when `format == Raw` (§4.10), which
    /// is why the tapestry's entry marker is gated on the format (§7.3.7).
    pub entry_va: u64,
}

/// Container format (§3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BinaryFormat {
    /// 32-bit ELF.
    Elf32,
    /// 64-bit ELF.
    Elf64,
    /// PE32.
    Pe32,
    /// PE32+.
    Pe32Plus,
    /// No container: `--raw-salvage` (§4.10).
    Raw,
}

/// Architecture (§3.1). `Other` serializes as `{"other": "..."}` (§3.10).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Arch {
    /// 32-bit x86 — Tier 2.
    X86,
    /// x86-64 — Tier 2.
    X86_64,
    /// Anything else: Tier 1 only (§9.2). Carries the `object`-crate name.
    Other(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enums_serialize_as_variant_name_strings() {
        // §3.10: "Enums serialize as their variant name strings; Other(String)
        // variants as {"other": "..."}" — which pins the naming convention to
        // snake_case for every enum in the schema.
        assert_eq!(
            serde_json::to_string(&BinaryFormat::Elf64).unwrap(),
            "\"elf64\""
        );
        assert_eq!(
            serde_json::to_string(&BinaryFormat::Pe32Plus).unwrap(),
            "\"pe32_plus\""
        );
        assert_eq!(serde_json::to_string(&Arch::X86_64).unwrap(), "\"x86_64\"");
        assert_eq!(
            serde_json::to_string(&Arch::Other("aarch64".to_owned())).unwrap(),
            "{\"other\":\"aarch64\"}"
        );
        assert_eq!(
            serde_json::to_string(&CallTarget::Function(7)).unwrap(),
            "{\"function\":7}"
        );
        assert_eq!(
            serde_json::to_string(&CallTarget::Unknown).unwrap(),
            "\"unknown\""
        );
    }

    #[test]
    fn format_version_is_readable_without_a_full_parse() {
        // A future sidecar shape must still report its version, so the CLI can
        // say "format 7, expected 1" instead of a serde field error (§8.2).
        assert_eq!(
            Features::peek_format_version(r#"{"format_version":7,"whatever":[1,2]}"#),
            Some(7)
        );
        assert_eq!(Features::peek_format_version("{}"), None);
        assert_eq!(Features::peek_format_version("not json"), None);
    }

    #[test]
    fn unknown_fields_are_rejected() {
        // A sidecar whose shape does not match is an input error, not a
        // silently half-read document (§3.10, §8.2).
        let err = serde_json::from_str::<InputInfo>(
            r#"{"filename":"a","file_size":0,"file_blake3":"","format":"raw",
                "arch":"x86_64","little_endian":true,"entry_va":0,"extra":1}"#,
        )
        .unwrap_err();
        assert!(err.to_string().contains("unknown field"), "{err}");
    }
}
