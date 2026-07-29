//! The packed base64 codecs of design §3.8.
//!
//! Six schema fields carry arrays that would dominate the sidecar as JSON
//! integer lists — `DigramField::counts_b64`, `TrigramCloud::points_b64`,
//! `ClassMap::runs_b64`, `RelocDensity::counts_b64`, `Function::opclass_mix_b64`
//! and the three `TextureRun` arrays. They are packed instead: **RFC 4648
//! standard alphabet, with padding, little-endian integers** (§3.8). A full
//! trigram cloud is 768 KiB raw ≈ 1 MiB encoded; the same data as a JSON array
//! would exceed 5 MiB and dominate parse time (§3.4).
//!
//! Little-endian is normative and unconditional: the sidecar is byte-stable on
//! every platform (§10 mechanism 6), so the packing may not follow host
//! endianness. Everything here is integer-only — invariant B2 (§2.2) holds
//! trivially in this module because no float type appears in it.
//!
//! The typed wrappers around these functions live next to the types they
//! serve: [`DigramField::counts`](crate::features::DigramField::counts),
//! [`ClassMap::runs`](crate::features::ClassMap::runs),
//! [`Function::opclass_mix`](crate::features::Function::opclass_mix), and so
//! on. This module owns the raw packing and the error type they share.

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;

/// A packed field that did not decode to the shape the schema requires.
///
/// Decoding failures are only reachable from a hand-edited or foreign sidecar:
/// `exeviz-core` produces these fields with the encoders below, so a decode
/// error inside a run of the pipeline is an invariant violation (§9.6), while
/// a decode error while reading `--features SIDECAR.json` is an input error
/// (§8.3 row 3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodecError {
    /// The text is not valid base64 in the standard, padded alphabet.
    Base64 {
        /// Schema field name, e.g. `"digram.counts_b64"`.
        field: &'static str,
        /// The underlying base64 failure.
        source: base64::DecodeError,
    },
    /// The decoded byte length is not a whole number of records.
    Misaligned {
        /// Schema field name.
        field: &'static str,
        /// Record width in bytes (2 for LE u16, 4 for LE u32, 5 for a class run).
        unit: usize,
        /// Decoded byte length.
        bytes: usize,
    },
    /// The decoded record count differs from the count the schema fixes for
    /// this field (dense digram grid, 16-entry opclass mix, `TextureRun::count`).
    Length {
        /// Schema field name.
        field: &'static str,
        /// Records the schema requires.
        expected: usize,
        /// Records found.
        found: usize,
    },
    /// A packed byte-class discriminant outside the 13 classes of §3.6.
    ByteClass {
        /// Schema field name.
        field: &'static str,
        /// The out-of-range discriminant.
        value: u8,
    },
}

impl core::fmt::Display for CodecError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            CodecError::Base64 { field, source } => {
                write!(f, "{field}: invalid base64: {source}")
            }
            CodecError::Misaligned { field, unit, bytes } => write!(
                f,
                "{field}: {bytes} decoded bytes is not a multiple of the {unit}-byte record"
            ),
            CodecError::Length {
                field,
                expected,
                found,
            } => {
                write!(f, "{field}: expected {expected} records, found {found}")
            }
            CodecError::ByteClass { field, value } => {
                write!(f, "{field}: byte class {value} is outside 0..=12 (§3.6)")
            }
        }
    }
}

impl std::error::Error for CodecError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            CodecError::Base64 { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Encode raw bytes (§3.8: standard alphabet, with padding).
#[must_use]
pub fn encode_bytes(raw: &[u8]) -> String {
    STANDARD.encode(raw)
}

/// Decode a packed field to raw bytes.
///
/// # Errors
/// [`CodecError::Base64`] if `text` is not canonical padded base64.
pub fn decode_bytes(field: &'static str, text: &str) -> Result<Vec<u8>, CodecError> {
    STANDARD
        .decode(text)
        .map_err(|source| CodecError::Base64 { field, source })
}

/// Encode a little-endian `u16` array.
#[must_use]
pub fn encode_u16_le(values: &[u16]) -> String {
    let mut raw = Vec::with_capacity(values.len() * 2);
    for value in values {
        raw.extend_from_slice(&value.to_le_bytes());
    }
    encode_bytes(&raw)
}

/// Decode a little-endian `u16` array.
///
/// # Errors
/// [`CodecError::Base64`] on invalid base64, [`CodecError::Misaligned`] if the
/// decoded length is odd.
pub fn decode_u16_le(field: &'static str, text: &str) -> Result<Vec<u16>, CodecError> {
    let raw = decode_bytes(field, text)?;
    if raw.len() % 2 != 0 {
        return Err(CodecError::Misaligned {
            field,
            unit: 2,
            bytes: raw.len(),
        });
    }
    Ok(raw
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect())
}

/// Decode a little-endian `u16` array whose length the schema fixes.
///
/// # Errors
/// As [`decode_u16_le`], plus [`CodecError::Length`] on a count mismatch.
pub fn decode_u16_le_exact(
    field: &'static str,
    text: &str,
    expected: usize,
) -> Result<Vec<u16>, CodecError> {
    let values = decode_u16_le(field, text)?;
    if values.len() != expected {
        return Err(CodecError::Length {
            field,
            expected,
            found: values.len(),
        });
    }
    Ok(values)
}

/// Encode a little-endian `u32` array.
#[must_use]
pub fn encode_u32_le(values: &[u32]) -> String {
    let mut raw = Vec::with_capacity(values.len() * 4);
    for value in values {
        raw.extend_from_slice(&value.to_le_bytes());
    }
    encode_bytes(&raw)
}

/// Decode a little-endian `u32` array.
///
/// # Errors
/// [`CodecError::Base64`] on invalid base64, [`CodecError::Misaligned`] if the
/// decoded length is not a multiple of four.
pub fn decode_u32_le(field: &'static str, text: &str) -> Result<Vec<u32>, CodecError> {
    let raw = decode_bytes(field, text)?;
    if raw.len() % 4 != 0 {
        return Err(CodecError::Misaligned {
            field,
            unit: 4,
            bytes: raw.len(),
        });
    }
    Ok(raw
        .chunks_exact(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect())
}

/// Decode a little-endian `u32` array whose length the schema fixes.
///
/// # Errors
/// As [`decode_u32_le`], plus [`CodecError::Length`] on a count mismatch.
pub fn decode_u32_le_exact(
    field: &'static str,
    text: &str,
    expected: usize,
) -> Result<Vec<u32>, CodecError> {
    let values = decode_u32_le(field, text)?;
    if values.len() != expected {
        return Err(CodecError::Length {
            field,
            expected,
            found: values.len(),
        });
    }
    Ok(values)
}

/// True when `text` is exactly `expected_len` lower-case hex characters — the
/// canonical form of every hash field in the schema (`input.file_blake3`,
/// `identity.fingerprint`, `Function::norm_hash`).
///
/// Case is normative because these strings are compared bytewise by
/// `exeviz diff` (§8.2) and stamped into PNG `tEXt` chunks (§7.4.4).
#[must_use]
pub fn is_canonical_lower_hex(text: &str, expected_len: usize) -> bool {
    text.len() == expected_len
        && text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Decode a canonical lower-case hex string into `N` bytes.
///
/// `None` if the text is not exactly `2·N` lower-case hex characters. The
/// render stage needs this to turn `identity.fingerprint` back into the 32
/// bytes `blake3::derive_key` seeds from (§6.1), and `exeviz diff` needs it
/// for `norm_hash` (§5.3) — both under `types-only`, so it lives here.
#[must_use]
pub fn decode_lower_hex<const N: usize>(text: &str) -> Option<[u8; N]> {
    if !is_canonical_lower_hex(text, 2 * N) {
        return None;
    }
    let mut out = [0u8; N];
    for (byte, pair) in out.iter_mut().zip(text.as_bytes().chunks_exact(2)) {
        let nibble = |value: u8| match value {
            b'0'..=b'9' => value - b'0',
            _ => value - b'a' + 10,
        };
        *byte = (nibble(pair[0]) << 4) | nibble(pair[1]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_alphabet_with_padding() {
        // §3.8 pins RFC 4648's standard alphabet *with* padding: `+` and `/`
        // rather than the URL-safe `-`/`_`, and a trailing `=` run.
        assert_eq!(encode_bytes(&[0xfb, 0xff, 0xbf]), "+/+/");
        assert_eq!(encode_bytes(&[0x01]), "AQ==");
        assert_eq!(encode_bytes(&[0x01, 0x02]), "AQI=");
        assert_eq!(encode_bytes(&[]), "");
    }

    #[test]
    fn padding_is_required_on_decode() {
        // Canonical padding keeps the codec a bijection: exactly one text
        // decodes to a given byte string, which is what byte-stability means.
        assert!(decode_bytes("t", "AQ").is_err());
        assert_eq!(decode_bytes("t", "AQ==").unwrap(), vec![0x01]);
    }

    #[test]
    fn u16_round_trip_is_little_endian() {
        let values = [0u16, 1, 0x00ff, 0xff00, 0xffff, 4096];
        let text = encode_u16_le(&values);
        assert_eq!(decode_u16_le("t", &text).unwrap(), values);
        // Byte order is normative, not host-dependent (§3.8).
        assert_eq!(
            decode_bytes("t", &encode_u16_le(&[0x0102])).unwrap(),
            vec![0x02, 0x01]
        );
    }

    #[test]
    fn u32_round_trip_is_little_endian() {
        let values = [0u32, 1, 0x0000_00ff, 0xff00_0000, u32::MAX];
        let text = encode_u32_le(&values);
        assert_eq!(decode_u32_le("t", &text).unwrap(), values);
        assert_eq!(
            decode_bytes("t", &encode_u32_le(&[0x0102_0304])).unwrap(),
            vec![0x04, 0x03, 0x02, 0x01]
        );
    }

    #[test]
    fn misalignment_and_length_are_distinct_errors() {
        let three_bytes = encode_bytes(&[1, 2, 3]);
        assert_eq!(
            decode_u16_le("t", &three_bytes),
            Err(CodecError::Misaligned {
                field: "t",
                unit: 2,
                bytes: 3
            })
        );
        assert_eq!(
            decode_u32_le_exact("t", &encode_u32_le(&[1, 2]), 3),
            Err(CodecError::Length {
                field: "t",
                expected: 3,
                found: 2
            })
        );
        assert!(matches!(
            decode_u32_le("t", "not base64!!"),
            Err(CodecError::Base64 { field: "t", .. })
        ));
    }

    #[test]
    fn lower_hex_is_canonical_and_decodes() {
        assert!(is_canonical_lower_hex("00ff", 4));
        assert!(
            !is_canonical_lower_hex("00FF", 4),
            "upper case is not canonical"
        );
        assert!(!is_canonical_lower_hex("00f", 4));
        assert!(!is_canonical_lower_hex("00fg", 4));
        assert_eq!(decode_lower_hex::<2>("00ff"), Some([0x00, 0xff]));
        assert_eq!(decode_lower_hex::<2>("0a1b"), Some([0x0a, 0x1b]));
        assert_eq!(decode_lower_hex::<2>("0A1B"), None);
        assert_eq!(decode_lower_hex::<3>("0a1b"), None);
    }

    #[test]
    fn errors_display_with_their_field_name() {
        let err = decode_u16_le("digram.counts_b64", &encode_bytes(&[1])).unwrap_err();
        assert!(err.to_string().starts_with("digram.counts_b64: "), "{err}");
    }
}
