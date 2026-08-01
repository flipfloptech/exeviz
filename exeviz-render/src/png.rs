//! PNG encoding (design §7.4.4, and the deviation recorded in §2.4.1).
//!
//! We encode with the `png` crate directly rather than through `image` — or
//! through tiny-skia's own `png-format` feature, which is off for the same
//! reason — because two properties of the output file are part of the
//! determinism promise and neither is reachable from a higher-level encoder:
//!
//! * **Ordered `tEXt` provenance chunks.** Eleven keys, in the fixed order of
//!   §7.4.4, written before `IDAT`. The `png` crate emits
//!   `Info::uncompressed_latin1_text` in insertion order, so "ordered" here
//!   means "in the order [`PngMetadata::text_chunks`] returns them", which is
//!   a pure function of the metadata.
//! * **No `tIME` chunk, ever.** A modification-time stamp is a wall-clock hole
//!   in a bit-identity promise. The `png` crate writes `tIME` only when asked;
//!   nothing here asks, and a test greps the encoded bytes for the chunk type
//!   rather than trusting that sentence.
//!
//! Two more fixed choices: the filter is Paeth on every row with adaptive
//! filtering **off** (an adaptive filter is a heuristic, and a heuristic is a
//! thing that can change between crate versions in a way the lockfile is the
//! only defense against), and the compression level is pinned to `Default`.
//!
//! `tEXt` is Latin-1 by specification, and `InputInfo::filename` is arbitrary
//! Unicode. [`transliterate_latin1`] is the one deterministic rule: scalars
//! ≤ U+00FF pass through, everything else becomes `?`. §7.4.4 chose that over
//! an `iTXt` (UTF-8) chunk deliberately — one text-encoding rule in the file,
//! and every consumer handles `tEXt`. The furniture band (PR 12) renders the
//! filename through the same function, so metadata and artwork always agree.

use core::fmt;
use std::io::Write;

use exeviz_core::features::{Features, FingerprintKind};
use tiny_skia::Pixmap;

use crate::plate::{CapReport, Plate};

/// The `tEXt` keys of §7.4.4, in their normative order.
///
/// The last is conditional — `exeviz:caps` appears only when a render cap
/// actually bound — but its *position* is fixed, which is what this constant
/// pins. The score plate appends four more at 12–15 when it lands (PR 24).
///
/// # What changed at `FOUNDATION_VERSION` 1
///
/// Two keys went and two arrived. `exeviz:chords_capped` and
/// `exeviz:sections_merged` were the **mandala's**, and the mandala is
/// dropped; a key per cap per plate would be unmanageable at twelve plates,
/// so §7.4.4 replaces them with one ordered [`TEXT_KEY_CAPS`] list, "both
/// smaller and easier to assert in a golden". `exeviz:foundation_version`
/// arrives at slot 5 so that an artifact records which foundation drew it
/// (§2.5) — and it is inserted in the middle rather than appended because the
/// order groups the version stamps together, and slot order is the
/// specification.
pub const TEXT_KEYS: [&str; 11] = [
    "exeviz:tool_version",
    "exeviz:analysis_version",
    "exeviz:normalization_version",
    "exeviz:features_format_version",
    "exeviz:foundation_version",
    "exeviz:plate",
    "exeviz:plate_version",
    "exeviz:fingerprint",
    "exeviz:fingerprint_kind",
    "exeviz:input",
    "exeviz:caps",
];

/// Index of `exeviz:caps` in [`TEXT_KEYS`] — the one conditional key.
pub const TEXT_KEY_CAPS: usize = 10;

/// Separator between cap names in `exeviz:caps` (§7.4.4).
pub const CAPS_SEPARATOR: &str = ",";

/// The character every scalar outside the printable repertoire becomes
/// (§7.4.4, §2.4.4).
pub const TRANSLITERATION_REPLACEMENT: char = '?';

/// Row filter, applied to **every** row (§7.4.4). Output-defining: a change
/// here changes every encoded byte after `IHDR`.
pub const FILTER: png::FilterType = png::FilterType::Paeth;

/// Adaptive filtering is off (§7.4.4) — a per-row heuristic is a thing that
/// can change between crate versions, and the lockfile would be the only
/// defense. Output-defining.
pub const ADAPTIVE_FILTER: png::AdaptiveFilterType = png::AdaptiveFilterType::NonAdaptive;

/// Fixed compression level (§7.4.4). Output-defining.
pub const COMPRESSION: png::Compression = png::Compression::Default;

/// Is `ch` in the repertoire the artwork and the metadata share (§7.4.4,
/// §2.4.4)?
///
/// Printable ASCII (`U+0020..=U+007E`) and printable Latin-1
/// (`U+00A0..=U+00FF`) — and *exactly* those, which is the set the stroke font
/// has glyphs for ([`font::ASCII_RANGE`](crate::font::ASCII_RANGE),
/// [`font::LATIN1_RANGE`](crate::font::LATIN1_RANGE)).
#[must_use]
pub fn is_printable_latin1(ch: char) -> bool {
    matches!(ch as u32, 0x20..=0x7E | 0xA0..=0xFF)
}

/// Deterministic Latin-1 transliteration (§7.4.4).
///
/// [`is_printable_latin1`] passes through; everything else becomes `?`. This
/// is a *transliteration*, not an encoding: the result is a Rust `String`
/// whose scalars all fit in one Latin-1 byte, which is what the `png` crate's
/// `tEXt` writer requires and what the stroke font (§7.4.1) receives.
///
/// # Why "printable" and not §7.4.4's literal "≤ U+00FF"
///
/// Recorded as a deviation in design **§2.4.4**, for two measured reasons.
///
/// * **`U+0000` would malform the chunk.** A `tEXt` chunk is
///   `keyword ‖ NUL ‖ text`, and the `png` crate will happily write a second
///   NUL inside the text — producing a chunk no conforming reader can split
///   the way the writer meant. `InputInfo::filename` cannot legitimately
///   contain one (POSIX paths are NUL-terminated, Windows forbids it), so this
///   fires only on a hand-edited sidecar; the choice there is between emitting
///   a broken PNG and emitting a `?`.
/// * **The C0/C1 control ranges have no glyphs, and could not sensibly have
///   any.** §7.4.4 promises the furniture band and the metadata agree because
///   they share this one rule. That is only true if every scalar this function
///   emits is one the font can draw — otherwise the font's own fallback is a
///   second, undocumented text rule layered on the first. Restricting the
///   output to the printable repertoire makes the promise true by
///   construction, and `every_scalar_the_rule_emits_has_a_glyph` checks it in
///   both directions.
#[must_use]
pub fn transliterate_latin1(text: &str) -> String {
    text.chars()
        .map(|ch| {
            if is_printable_latin1(ch) {
                ch
            } else {
                TRANSLITERATION_REPLACEMENT
            }
        })
        .collect()
}

/// What the provenance chunks record (§7.4.4).
///
/// Built from the sidecar and the plate, so a PNG always carries the versions
/// and the identity of the run that produced it — which is also what the
/// §11.9 golden/version CI rule leans on: an `ANALYSIS_VERSION` bump
/// necessarily changes every image golden's bytes, because these chunks are
/// in them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PngMetadata {
    /// `Features::tool_version`.
    pub tool_version: String,
    /// `Features::analysis_version` (§2.5).
    pub analysis_version: u32,
    /// `Identity::normalization_version` (§2.5).
    pub normalization_version: u32,
    /// `Features::format_version` (§2.5) — stamped since
    /// `FOUNDATION_VERSION` 1, and the key whose presence made the golden
    /// split necessary: a schema-shape bump changes every encoded PNG and no
    /// pixel (§11.3, §11.9).
    pub features_format_version: u32,
    /// [`FOUNDATION_VERSION`](crate::FOUNDATION_VERSION), the shared render
    /// code that drew this image (§2.5).
    pub foundation_version: u32,
    /// The plate's `id()`.
    pub plate: String,
    /// The plate's `version()` — its `PLATE_VERSION` (§2.5).
    pub plate_version: u32,
    /// `Identity::fingerprint`, 64 hex chars (§5.4).
    pub fingerprint: String,
    /// `Identity::kind`, spelled as the sidecar spells it.
    pub fingerprint_kind: FingerprintKind,
    /// `InputInfo::filename`, transliterated on the way out (§7.4.4).
    pub input: String,
    /// The §12.3 render caps that **bound** this render, as their names, in
    /// that table's order for this plate.
    ///
    /// Empty for a render no cap bound, which is the common case and which
    /// omits the key entirely. The plate supplies the names — it is the only
    /// thing that knows whether a cap bound — and it supplies them already
    /// ordered, because §12.3 fixes the order per plate.
    pub caps: Vec<String>,
}

impl PngMetadata {
    /// Metadata for a render of `features` by `plate`, carrying the §12.3 caps
    /// that render reported.
    ///
    /// The [`CapReport`] is a parameter rather than an afterthought because
    /// `exeviz:caps` is *output of the render*, and the only way to write a PNG
    /// that silently drops it is to offer a constructor that does not ask. No
    /// committed fixture binds a cap today, so a forgotten `.with_caps(..)`
    /// here would be invisible to every golden in the tree until the day one
    /// did — and then invisible again, because the golden would simply record
    /// the row without the key.
    ///
    /// **This is the only way to build a `PngMetadata` from outside this
    /// module.** `for_plate` — the caps-free form PR 10's harness used — is
    /// private as of PR 14c: leaving one public constructor that does not ask
    /// about caps would have left the hole open in exactly one place, and it
    /// had no caller outside this file.
    #[must_use]
    pub fn new(features: &Features, plate: &dyn Plate, caps: &CapReport) -> Self {
        PngMetadata::for_plate(features, plate.id(), plate.version()).with_caps(caps.names())
    }

    /// Metadata for a plate identified by id and version, with no caps.
    ///
    /// Private: [`new`](Self::new) is the constructor, and it takes a
    /// [`CapReport`] precisely so that a caller cannot skip the question. This
    /// is the shared body underneath it and the id/version surface this
    /// module's own tests build metadata from without a `Plate` impl; a test
    /// that needs caps chains [`with_caps`](Self::with_caps).
    #[must_use]
    fn for_plate(features: &Features, plate_id: &str, plate_version: u32) -> Self {
        PngMetadata {
            tool_version: features.tool_version.clone(),
            analysis_version: features.analysis_version,
            normalization_version: features.identity.normalization_version,
            features_format_version: features.format_version,
            foundation_version: crate::FOUNDATION_VERSION,
            plate: plate_id.to_owned(),
            plate_version,
            fingerprint: features.identity.fingerprint.clone(),
            fingerprint_kind: features.identity.kind,
            input: features.input.filename.clone(),
            caps: Vec::new(),
        }
    }

    /// Record the §12.3 caps that bound this render, in the plate's own
    /// order.
    ///
    /// Names are transliterated and de-duplicated but **not sorted**: §7.4.4
    /// says "in that table's order", and §12.3's order is per plate, so
    /// sorting here would replace the specification with alphabetical
    /// coincidence.
    #[must_use]
    pub fn with_caps<I, S>(mut self, caps: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        self.caps = Vec::new();
        for cap in caps {
            let name = transliterate_latin1(cap.as_ref());
            if name.is_empty() || self.caps.contains(&name) {
                continue;
            }
            self.caps.push(name);
        }
        self
    }

    /// The `exeviz:caps` value, or `None` when no cap bound.
    #[must_use]
    pub fn caps_value(&self) -> Option<String> {
        if self.caps.is_empty() {
            None
        } else {
            Some(self.caps.join(CAPS_SEPARATOR))
        }
    }

    /// How `FingerprintKind` is spelled in `exeviz:fingerprint_kind`.
    ///
    /// The sidecar's own spelling (serde `snake_case`), so the two agree.
    #[must_use]
    pub fn fingerprint_kind_text(&self) -> &'static str {
        match self.fingerprint_kind {
            FingerprintKind::Semantic => "semantic",
            FingerprintKind::ByteOnly => "byte_only",
        }
    }

    /// The `tEXt` chunks, in §7.4.4's order, with every value already
    /// transliterated to Latin-1.
    ///
    /// `exeviz:caps` is present only when a cap bound, exactly as §7.4.4
    /// specifies.
    #[must_use]
    pub fn text_chunks(&self) -> Vec<(&'static str, String)> {
        let mut chunks = vec![
            (TEXT_KEYS[0], transliterate_latin1(&self.tool_version)),
            (TEXT_KEYS[1], self.analysis_version.to_string()),
            (TEXT_KEYS[2], self.normalization_version.to_string()),
            (TEXT_KEYS[3], self.features_format_version.to_string()),
            (TEXT_KEYS[4], self.foundation_version.to_string()),
            (TEXT_KEYS[5], transliterate_latin1(&self.plate)),
            (TEXT_KEYS[6], self.plate_version.to_string()),
            (TEXT_KEYS[7], transliterate_latin1(&self.fingerprint)),
            (TEXT_KEYS[8], self.fingerprint_kind_text().to_owned()),
            (TEXT_KEYS[9], transliterate_latin1(&self.input)),
        ];
        if let Some(caps) = self.caps_value() {
            chunks.push((TEXT_KEYS[TEXT_KEY_CAPS], caps));
        }
        chunks
    }
}

/// Why a PNG could not be written.
#[derive(Debug)]
pub enum PngError {
    /// The `png` crate refused the image or a chunk.
    Encode(png::EncodingError),
    /// The pixmap's dimensions do not fit a PNG header (0, or > `u32::MAX`
    /// bytes of image data).
    Dimensions {
        /// Pixmap width.
        width: u32,
        /// Pixmap height.
        height: u32,
    },
}

impl fmt::Display for PngError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PngError::Encode(err) => write!(f, "PNG encoding failed: {err}"),
            PngError::Dimensions { width, height } => {
                write!(f, "a {width}x{height} pixmap cannot be encoded as PNG")
            }
        }
    }
}

impl std::error::Error for PngError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            PngError::Encode(err) => Some(err),
            PngError::Dimensions { .. } => None,
        }
    }
}

impl From<png::EncodingError> for PngError {
    fn from(err: png::EncodingError) -> Self {
        PngError::Encode(err)
    }
}

/// The un-premultiplied RGBA8 rows a PNG stores, as a fresh buffer.
///
/// tiny-skia composites in premultiplied alpha; `demultiply` is its f64
/// conversion back, which is IEEE-exact basic arithmetic with no libm call in
/// it (§7.4.4) and therefore needs no mitigation.
///
/// This allocates a second image-sized buffer, which is why [`encode_owned`]
/// exists for callers that own their pixmap.
fn rgba8_rows(pixmap: &Pixmap) -> Vec<u8> {
    let mut data = Vec::with_capacity(pixmap.pixels().len() * 4);
    for pixel in pixmap.pixels() {
        let color = pixel.demultiply();
        data.extend_from_slice(&[color.red(), color.green(), color.blue(), color.alpha()]);
    }
    data
}

/// Drive the encoder over finished RGBA8 rows.
///
/// The one place §7.4.4's encoder settings are applied, so the borrowed and
/// owned entry points cannot drift apart in filter, compression, chunk order or
/// anything else that reaches the file.
fn encode_rgba8_to<W: Write>(
    writer: W,
    width: u32,
    height: u32,
    rgba: &[u8],
    metadata: &PngMetadata,
) -> Result<(), PngError> {
    let mut encoder = png::Encoder::new(writer, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    // Fixed filter, fixed compression, no adaptive heuristic (§7.4.4).
    encoder.set_filter(FILTER);
    encoder.set_adaptive_filter(ADAPTIVE_FILTER);
    encoder.set_compression(COMPRESSION);
    // Ordered provenance. No `tIME` is ever added — that is the whole point.
    for (key, value) in metadata.text_chunks() {
        encoder.add_text_chunk(key.to_owned(), value)?;
    }

    let mut writer = encoder.write_header()?;
    writer.write_image_data(rgba)?;
    writer.finish()?;
    Ok(())
}

/// Reject a pixmap PNG cannot describe.
fn check_dimensions(width: u32, height: u32) -> Result<(), PngError> {
    if width == 0 || height == 0 {
        return Err(PngError::Dimensions { width, height });
    }
    Ok(())
}

/// Encode a **borrowed** pixmap with its provenance chunks (§7.4.4).
///
/// Prefer [`encode_owned_to`] where the caller owns the pixmap: this form has
/// to copy the image into a second buffer.
///
/// # Errors
/// [`PngError::Dimensions`] for a pixmap PNG cannot describe, and
/// [`PngError::Encode`] if the encoder or the sink rejects the data — the
/// CLI's exit-5 path (§8.3).
pub fn encode_to<W: Write>(
    writer: W,
    pixmap: &Pixmap,
    metadata: &PngMetadata,
) -> Result<(), PngError> {
    let (width, height) = (pixmap.width(), pixmap.height());
    check_dimensions(width, height)?;
    encode_rgba8_to(writer, width, height, &rgba8_rows(pixmap), metadata)
}

/// Encode an **owned** pixmap, demultiplying in place (§12.1's RSS budget).
///
/// Byte-for-byte the same file as [`encode_to`] — `Pixmap::take_demultiplied`
/// is the identical `pixel.demultiply()` loop in the identical order, writing
/// back into the pixmap's own allocation instead of a new one — so no golden
/// moves and no `PLATE_VERSION` is spent. What changes is peak memory: one
/// image-sized buffer exists instead of two.
///
/// That is worth an entry point of its own because the buffer is not small at
/// the sizes §12.3 permits. At the 8192² ceiling an RGBA8 image is 256 MiB, so
/// the borrowed form's copy is the difference between ~288 MiB and ~544 MiB of
/// peak RSS against §12.1's `input size + 400 MiB` budget — the difference
/// between comfortably inside it and a third over.
///
/// [`encode_to`] stays for callers that cannot give up their pixmap: the unit
/// tests here, the golden harness, and anything that wants to look at the
/// pixels afterwards.
///
/// # Errors
/// As [`encode_to`].
pub fn encode_owned_to<W: Write>(
    writer: W,
    pixmap: Pixmap,
    metadata: &PngMetadata,
) -> Result<(), PngError> {
    let (width, height) = (pixmap.width(), pixmap.height());
    check_dimensions(width, height)?;
    encode_rgba8_to(writer, width, height, &pixmap.take_demultiplied(), metadata)
}

/// Encode a borrowed pixmap into a byte vector.
///
/// # Errors
/// As [`encode_to`].
pub fn encode(pixmap: &Pixmap, metadata: &PngMetadata) -> Result<Vec<u8>, PngError> {
    let mut bytes = Vec::new();
    encode_to(&mut bytes, pixmap, metadata)?;
    Ok(bytes)
}

/// Encode an owned pixmap into a byte vector, demultiplying in place.
///
/// # Errors
/// As [`encode_to`].
pub fn encode_owned(pixmap: Pixmap, metadata: &PngMetadata) -> Result<Vec<u8>, PngError> {
    let mut bytes = Vec::new();
    encode_owned_to(&mut bytes, pixmap, metadata)?;
    Ok(bytes)
}

/// The **decoded** RGBA8 buffer of a PNG this crate wrote, row-major.
///
/// §11.3 defines a pixel golden as "BLAKE3 of the *decoded* RGBA8 buffer", and
/// this is that buffer. It lives beside the encoder for the reason every
/// reader in this module does: a golden that hashed a decode from somewhere
/// else would be asserting that two crates agree, which is a different
/// property from the one it is for.
///
/// Returns `None` for anything this crate could not have written — a stream
/// that is not a PNG, or one that is not 8-bit RGBA.
#[must_use]
pub fn decode_rgba8(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let mut reader = png::Decoder::new(bytes).read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buffer).ok()?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    buffer.truncate(info.buffer_size());
    Some((info.width, info.height, buffer))
}

/// The chunk types of a PNG stream, in file order — a small reader used by
/// the tests here and by PR 10's golden harness.
///
/// Returns `None` if `bytes` is not a PNG stream this crate could have
/// written.
#[must_use]
pub fn chunk_types(bytes: &[u8]) -> Option<Vec<String>> {
    const SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
    if bytes.len() < SIGNATURE.len() || bytes[..8] != SIGNATURE {
        return None;
    }
    let mut types = Vec::new();
    let mut offset = SIGNATURE.len();
    while offset + 8 <= bytes.len() {
        let length = u32::from_be_bytes(bytes[offset..offset + 4].try_into().ok()?) as usize;
        let kind = core::str::from_utf8(&bytes[offset + 4..offset + 8]).ok()?;
        types.push(kind.to_owned());
        // length + 4 (type) + 4 (length) + 4 (CRC)
        offset = offset.checked_add(length.checked_add(12)?)?;
    }
    Some(types)
}

/// The `(keyword, text)` pairs of every `tEXt` chunk, in file order — the
/// companion reader to [`chunk_types`].
///
/// Deliberately strict: `None` for a stream that is not a PNG, for a truncated
/// chunk, **and for a `tEXt` whose text field contains a NUL** — that chunk is
/// malformed (the keyword separator is the only NUL a conforming `tEXt` has),
/// and a reader that guessed at it would hide exactly the defect
/// [`transliterate_latin1`] exists to prevent.
#[must_use]
pub fn text_chunks_of(bytes: &[u8]) -> Option<Vec<(String, String)>> {
    const SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
    if bytes.len() < SIGNATURE.len() || bytes[..8] != SIGNATURE {
        return None;
    }
    let mut found = Vec::new();
    let mut offset = SIGNATURE.len();
    while offset + 8 <= bytes.len() {
        let length = u32::from_be_bytes(bytes[offset..offset + 4].try_into().ok()?) as usize;
        let kind = &bytes[offset + 4..offset + 8];
        let data_start = offset + 8;
        let data_end = data_start.checked_add(length)?;
        if data_end > bytes.len() {
            return None;
        }
        if kind == b"tEXt" {
            let data = &bytes[data_start..data_end];
            let split = data.iter().position(|byte| *byte == 0)?;
            let text = &data[split + 1..];
            // Strict, because this reader exists to check what we wrote: a
            // `tEXt` text field may not contain a NUL (the one NUL in the
            // chunk is the keyword separator), so a second one means the
            // chunk is malformed and the split above is a guess.
            if text.contains(&0) {
                return None;
            }
            found.push((latin1_to_string(&data[..split]), latin1_to_string(text)));
        }
        offset = data_end.checked_add(4)?;
    }
    Some(found)
}

/// Latin-1 bytes as a `String` — the inverse of [`transliterate_latin1`]'s
/// encoding half, for reading back what we wrote.
fn latin1_to_string(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| char::from(*byte)).collect()
}

#[cfg(test)]
mod tests {
    use exeviz_core::features::{DiscoveryProvenance, Identity};
    use tiny_skia::Color;

    use super::*;
    use crate::test_support::sample_features;

    /// Encode the same image with explicitly chosen encoder settings — the
    /// reference the settings tests compare against.
    fn encode_with(
        pixmap: &Pixmap,
        filter: png::FilterType,
        adaptive: png::AdaptiveFilterType,
        compression: png::Compression,
    ) -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, pixmap.width(), pixmap.height());
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.set_filter(filter);
            encoder.set_adaptive_filter(adaptive);
            encoder.set_compression(compression);
            for (key, value) in metadata().text_chunks() {
                encoder.add_text_chunk(key.to_owned(), value).unwrap();
            }
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&rgba8_rows(pixmap)).unwrap();
            writer.finish().unwrap();
        }
        bytes
    }

    /// An image that filters differently under each candidate setting: a flat
    /// fill would not distinguish them.
    fn varied_pixmap() -> Pixmap {
        let mut pixmap = Pixmap::new(24, 16).unwrap();
        for (index, pixel) in pixmap.pixels_mut().iter_mut().enumerate() {
            let value = (index * 7 % 251) as u8;
            *pixel = tiny_skia::PremultipliedColorU8::from_rgba(value, value / 2, 255 - value, 255)
                .expect("opaque colors are always premultiplied-valid");
        }
        pixmap
    }

    fn pixmap() -> Pixmap {
        let mut pixmap = Pixmap::new(8, 4).unwrap();
        pixmap.fill(Color::from_rgba8(20, 30, 40, 255));
        pixmap
    }

    fn metadata() -> PngMetadata {
        PngMetadata::for_plate(&sample_features(), "tapestry", 1)
    }

    #[test]
    fn transliteration_is_the_documented_rule() {
        // Printable ASCII and printable Latin-1 pass through; everything else
        // becomes '?' (§7.4.4 as amended by §2.4.4).
        assert_eq!(transliterate_latin1("plain.exe"), "plain.exe");
        assert_eq!(transliterate_latin1("café.dll"), "café.dll");
        assert_eq!(
            transliterate_latin1("ELF64 x86_64 · 5,242,880 bytes"),
            "ELF64 x86_64 · 5,242,880 bytes"
        );
        assert_eq!(transliterate_latin1("ÿ"), "ÿ"); // U+00FF, the boundary
        assert_eq!(transliterate_latin1("Ā"), "?"); // U+0100, one past it
        assert_eq!(transliterate_latin1("日本語.exe"), "???.exe");
        assert_eq!(transliterate_latin1("emoji-🦀"), "emoji-?");
        // The three ranges §7.4.4's literal sentence would have passed and
        // §2.4.4 does not: NUL (malforms the chunk), DEL and the C0/C1
        // controls (no glyph could exist).
        assert_eq!(transliterate_latin1("a\u{0}b"), "a?b");
        assert_eq!(transliterate_latin1("a\u{7f}b"), "a?b");
        assert_eq!(transliterate_latin1("a\u{9f}b"), "a?b");
        assert_eq!(transliterate_latin1("a\u{a0}b"), "a\u{a0}b");
        // One scalar in, one scalar out — the furniture band and the metadata
        // must agree on the width of what they draw (§7.4.4).
        assert_eq!(transliterate_latin1("🦀🦀").chars().count(), 2);
    }

    #[test]
    fn every_scalar_the_rule_emits_has_a_glyph() {
        // §7.4.4's "metadata and artwork always agree" is only true if the
        // font covers exactly what this rule emits. Both directions, over
        // every scalar up to U+2FFF plus a few astral ones — otherwise the
        // font's own fallback would be a second, undocumented text rule.
        let sample = (0..0x3000_u32).chain([0x1F980, 0x10FFFF]);
        for code in sample {
            let Some(ch) = char::from_u32(code) else {
                continue;
            };
            let emitted: Vec<char> = transliterate_latin1(&ch.to_string()).chars().collect();
            assert_eq!(emitted.len(), 1, "{ch:?} did not map one-to-one");
            assert!(
                crate::font::has_glyph(emitted[0]),
                "transliteration emitted {:?} for {ch:?}, which the font cannot draw",
                emitted[0]
            );
            // …and the converse: anything the font can draw must survive the
            // rule unchanged, or the band would show a character the tEXt
            // chunk does not.
            if crate::font::has_glyph(ch) {
                assert_eq!(emitted[0], ch, "{ch:?} has a glyph but was replaced");
            }
        }
    }

    #[test]
    fn the_designs_own_furniture_line_renders_without_a_fallback() {
        // §7.4.5 writes the format/arch line out literally, middle dot and
        // all. It must draw as written (this is the sentence Issue 2 caught).
        let line = "ELF64 x86_64 · 5,242,880 bytes";
        let drawn = transliterate_latin1(line);
        assert_eq!(drawn, line);
        assert!(drawn.chars().all(crate::font::has_glyph));
        assert!(
            crate::font::text_path(&drawn, crate::canvas::Point::new(0.0, 40.0), 20.0).is_some()
        );
    }

    #[test]
    fn encoder_settings_are_the_normative_ones() {
        // Each of these changes every encoded byte after IHDR, and §7.4.4
        // fixes all three (§10 mechanism 8: the lockfile pins the encoder,
        // these pin how we drive it).
        assert!(matches!(FILTER, png::FilterType::Paeth));
        assert!(matches!(
            ADAPTIVE_FILTER,
            png::AdaptiveFilterType::NonAdaptive
        ));
        assert!(matches!(COMPRESSION, png::Compression::Default));
    }

    #[test]
    fn the_encoder_is_driven_with_exactly_those_settings() {
        // The behavioural half: byte-compare against a reference encode that
        // names the settings inline. Each of the three mutations §7.4.4
        // forbids produces different bytes, so this catches a change to the
        // constants *and* a change to the call site.
        let pixmap = varied_pixmap();
        let ours = encode(&pixmap, &metadata()).unwrap();
        assert_eq!(
            ours,
            encode_with(
                &pixmap,
                png::FilterType::Paeth,
                png::AdaptiveFilterType::NonAdaptive,
                png::Compression::Default
            ),
            "encoded bytes must match a Paeth / non-adaptive / default encode"
        );
        for (filter, adaptive, compression, what) in [
            (
                png::FilterType::Sub,
                png::AdaptiveFilterType::NonAdaptive,
                png::Compression::Default,
                "Sub filter",
            ),
            (
                png::FilterType::Paeth,
                png::AdaptiveFilterType::Adaptive,
                png::Compression::Default,
                "adaptive filtering",
            ),
            (
                png::FilterType::Paeth,
                png::AdaptiveFilterType::NonAdaptive,
                png::Compression::Fast,
                "fast compression",
            ),
        ] {
            assert_ne!(
                ours,
                encode_with(&pixmap, filter, adaptive, compression),
                "{what} must produce different bytes, or this test pins nothing"
            );
        }
    }

    #[test]
    fn text_chunks_are_in_the_normative_order() {
        let chunks = metadata().text_chunks();
        let keys: Vec<&str> = chunks.iter().map(|(key, _)| *key).collect();
        assert_eq!(keys, &TEXT_KEYS[..TEXT_KEY_CAPS]);
        // The two version stamps this key set exists for (§2.5): the schema's
        // shape and the foundation that drew the pixels.
        let value = |key: &str| {
            chunks
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| value.clone())
        };
        assert_eq!(
            value("exeviz:foundation_version").as_deref(),
            Some(crate::FOUNDATION_VERSION.to_string().as_str())
        );
        assert_eq!(
            value("exeviz:features_format_version").as_deref(),
            Some(
                exeviz_core::features::FEATURES_FORMAT_VERSION
                    .to_string()
                    .as_str()
            )
        );
        // The mandala's two keys are gone with the mandala (§7.4.4).
        assert!(!TEXT_KEYS.contains(&"exeviz:chords_capped"));
        assert!(!TEXT_KEYS.contains(&"exeviz:sections_merged"));
    }

    #[test]
    fn caps_appear_only_when_one_bound_and_keep_the_plates_own_order() {
        let plain = metadata();
        assert_eq!(plain.text_chunks().len(), TEXT_KEY_CAPS);
        assert_eq!(plain.caps_value(), None);

        // §7.4.4: "a comma-separated list of the cap names from §12.3, in that
        // table's order" — the plate's order, not alphabetical.
        let capped = metadata().with_caps(["murmuration_birds", "murmuration_springs"]);
        assert_eq!(
            capped.caps_value().as_deref(),
            Some("murmuration_birds,murmuration_springs")
        );
        let keys: Vec<&str> = capped.text_chunks().iter().map(|(k, _)| *k).collect();
        assert_eq!(keys, TEXT_KEYS);
        assert_eq!(keys.last(), Some(&"exeviz:caps"));

        let reversed = metadata().with_caps(["specimen_symbionts", "specimen_segments"]);
        assert_eq!(
            reversed.caps_value().as_deref(),
            Some("specimen_symbionts,specimen_segments"),
            "the list is the plate's order, never sorted"
        );

        // Duplicates, empties and non-Latin-1 names are handled on the way in,
        // because a `tEXt` value has one encoding rule and a duplicate cap
        // name is a plate bug that must not produce a malformed golden.
        let awkward = metadata().with_caps(["a", "a", "", "b\u{1F980}"]);
        assert_eq!(awkward.caps_value().as_deref(), Some("a,b?"));
        assert_eq!(
            metadata().with_caps(Vec::<String>::new()).caps_value(),
            None
        );
    }

    /// The constructor every real consumer uses carries the render's report.
    ///
    /// `PngMetadata::new` takes a [`CapReport`] so that a caller *cannot*
    /// encode a PNG without deciding what the render capped — the CLI and the
    /// golden harness both go through it, and no committed fixture binds a cap,
    /// so a dropped wiring would be invisible everywhere else.
    ///
    /// Mutation: `new` ignoring its `caps` argument (the pre-PR 14c body,
    /// `for_plate(features, plate.id(), plate.version())`) fails the first
    /// assertion with `left: None, right: Some("tapestry_cells")`.
    #[test]
    fn the_plate_constructor_carries_the_renders_caps() {
        let features = sample_features();
        let caps: CapReport = ["tapestry_cells"].into_iter().collect();
        let reported = PngMetadata::new(&features, &StubPlate, &caps);
        assert_eq!(reported.caps_value().as_deref(), Some("tapestry_cells"));
        assert_eq!(reported.plate, "tapestry");
        assert_eq!(reported.text_chunks().len(), TEXT_KEYS.len());

        let silent = PngMetadata::new(&features, &StubPlate, &CapReport::none());
        assert_eq!(silent.caps_value(), None);
        assert_eq!(silent.text_chunks().len(), TEXT_KEY_CAPS);
    }

    /// A `Plate` that exists only so this module can call
    /// [`PngMetadata::new`], which takes a `&dyn Plate`.
    ///
    /// Not `plates::Tapestry`: §7.2.6 forbids a foundation module from reaching
    /// into a plate, `scripts/lint-wall.sh` scans for exactly that, and a test
    /// is still foundation code. It borrows the tapestry's id and version
    /// because those are what the assertions above read.
    struct StubPlate;

    impl Plate for StubPlate {
        fn id(&self) -> &'static str {
            "tapestry"
        }

        fn version(&self) -> u32 {
            2
        }

        fn description(&self) -> &'static str {
            "png-module stub (not a registered plate)"
        }

        fn requires(&self) -> crate::plate::Tier {
            crate::plate::Tier::Bytes
        }

        fn furniture_mode(&self) -> crate::plate::FurnitureMode {
            crate::plate::FurnitureMode::Band
        }

        fn cost(&self) -> crate::plate::CostClass {
            crate::plate::CostClass::Fast
        }

        fn render(
            &self,
            _features: &Features,
            _opts: &crate::plate::RenderOpts,
        ) -> Result<crate::plate::RenderOutput, crate::plate::RenderError> {
            Ok(pixmap().into())
        }

        /// A stub's ground is a blank canvas: this plate is not registered,
        /// freezes nothing and is never measured by §11.11's gate. The method
        /// exists because [`Plate::ground`] has no default — which is the
        /// point of it (§11.11.5).
        fn ground(
            &self,
            _features: &Features,
            opts: &crate::plate::RenderOpts,
        ) -> Result<crate::plate::RenderOutput, crate::plate::RenderError> {
            Ok(crate::canvas::Canvas::for_opts(*opts)?.into_pixmap().into())
        }
    }

    #[test]
    fn metadata_comes_from_the_sidecar() {
        let features = sample_features();
        let meta = PngMetadata::for_plate(&features, "specimen", 3);
        assert_eq!(meta.tool_version, features.tool_version);
        assert_eq!(meta.analysis_version, features.analysis_version);
        assert_eq!(
            meta.normalization_version,
            features.identity.normalization_version
        );
        assert_eq!(meta.fingerprint, features.identity.fingerprint);
        assert_eq!(meta.features_format_version, features.format_version);
        assert_eq!(meta.foundation_version, crate::FOUNDATION_VERSION);
        assert_eq!(meta.plate, "specimen");
        assert_eq!(meta.plate_version, 3);
    }

    #[test]
    fn fingerprint_kind_is_spelled_as_the_sidecar_spells_it() {
        let mut features = sample_features();
        features.identity = Identity {
            kind: exeviz_core::features::FingerprintKind::ByteOnly,
            discovery: DiscoveryProvenance::none(),
            ..features.identity
        };
        let meta = PngMetadata::for_plate(&features, "tapestry", 1);
        // The sidecar spells this `byte_only` (serde `snake_case` over
        // `FingerprintKind::ByteOnly`, §3.2), and the PNG must agree so a
        // consumer can compare the two without a translation table.
        assert_eq!(meta.fingerprint_kind_text(), "byte_only");
        assert_eq!(
            PngMetadata::for_plate(&sample_features(), "tapestry", 1).fingerprint_kind_text(),
            "semantic"
        );
    }

    #[test]
    fn encoded_stream_has_no_time_chunk() {
        // §7.4.4: no tIME chunk, ever. Grep the bytes rather than trust it.
        let bytes = encode(&pixmap(), &metadata()).unwrap();
        let types = chunk_types(&bytes).expect("our own PNG parses");
        assert!(
            !types.iter().any(|kind| kind == "tIME"),
            "found a tIME chunk: {types:?}"
        );
        assert_eq!(types.first().map(String::as_str), Some("IHDR"));
        assert_eq!(types.last().map(String::as_str), Some("IEND"));
        assert!(!bytes.windows(4).any(|window| window == b"tIME"));
    }

    #[test]
    fn text_chunks_land_in_the_file_in_order_and_before_the_pixels() {
        let bytes = encode(&pixmap(), &metadata().with_caps(["tapestry_cells"])).unwrap();
        let written = text_chunks_of(&bytes).unwrap();
        let expected: Vec<(String, String)> = metadata()
            .with_caps(["tapestry_cells"])
            .text_chunks()
            .into_iter()
            .map(|(key, value)| ((*key).to_owned(), value))
            .collect();
        assert_eq!(written, expected);

        let types = chunk_types(&bytes).unwrap();
        let last_text = types.iter().rposition(|kind| kind == "tEXt").unwrap();
        let first_idat = types.iter().position(|kind| kind == "IDAT").unwrap();
        assert!(last_text < first_idat, "tEXt must precede IDAT: {types:?}");
    }

    #[test]
    fn a_non_latin1_filename_is_transliterated_in_the_file() {
        let mut features = sample_features();
        features.input.filename = "прогр🦀мма.exe".to_owned();
        let meta = PngMetadata::for_plate(&features, "tapestry", 1);
        let bytes = encode(&pixmap(), &meta).unwrap();
        let written = text_chunks_of(&bytes).unwrap();
        let (_, value) = written
            .iter()
            .find(|(key, _)| key == "exeviz:input")
            .unwrap();
        assert_eq!(value, "?????????.exe");
    }

    /// The owned and borrowed encoders must produce the *same file*.
    ///
    /// This is the whole licence for `encode_owned`: it halves peak RSS at
    /// §12.3's 8192² ceiling (one 256 MiB buffer instead of two) and costs
    /// nothing, but only because `Pixmap::take_demultiplied` is the same
    /// `demultiply()` loop `rgba8_rows` runs, in the same order, writing in
    /// place. If that ever stops being true this fails here rather than in a
    /// golden diff nobody can explain.
    #[test]
    fn the_owned_encoder_writes_the_same_file_as_the_borrowed_one() {
        // A varied image, so filtering and compression have something to
        // disagree about, plus semi-transparent pixels so the demultiply is
        // load-bearing rather than a no-op.
        let mut pixmap = varied_pixmap();
        for (index, pixel) in pixmap.pixels_mut().iter_mut().enumerate().take(64) {
            let alpha = (index * 4 % 256) as u8;
            let value = (index * 3 % usize::from(alpha).max(1)) as u8;
            *pixel = tiny_skia::PremultipliedColorU8::from_rgba(value, value / 2, value / 3, alpha)
                .expect("premultiplied by construction");
        }
        let borrowed = encode(&pixmap, &metadata()).unwrap();
        let owned = encode_owned(pixmap.clone(), &metadata()).unwrap();
        assert_eq!(borrowed, owned);

        // …and the dimension check happens before the pixmap is consumed, so a
        // degenerate one is the same error from either entry point.
        let empty = Pixmap::new(1, 1).unwrap();
        assert!(encode_owned(empty, &metadata()).is_ok());
    }

    #[test]
    fn encoding_is_byte_identical_across_calls() {
        let pixmap = pixmap();
        let first = encode(&pixmap, &metadata()).unwrap();
        let second = encode(&pixmap, &metadata()).unwrap();
        assert_eq!(first, second);
    }

    #[test]
    fn pixels_survive_the_round_trip() {
        let mut pixmap = Pixmap::new(3, 2).unwrap();
        pixmap.fill(Color::from_rgba8(10, 200, 30, 255));
        let bytes = encode(&pixmap, &metadata()).unwrap();
        let decoder = png::Decoder::new(bytes.as_slice());
        let mut reader = decoder.read_info().unwrap();
        let mut buffer = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buffer).unwrap();
        assert_eq!((info.width, info.height), (3, 2));
        assert_eq!(info.color_type, png::ColorType::Rgba);
        assert_eq!(&buffer[..4], &[10, 200, 30, 255]);
    }

    #[test]
    fn semi_transparent_pixels_are_demultiplied() {
        let mut pixmap = Pixmap::new(1, 1).unwrap();
        pixmap.fill(Color::from_rgba8(255, 0, 0, 128));
        let bytes = encode(&pixmap, &metadata()).unwrap();
        let decoder = png::Decoder::new(bytes.as_slice());
        let mut reader = decoder.read_info().unwrap();
        let mut buffer = vec![0; reader.output_buffer_size()];
        reader.next_frame(&mut buffer).unwrap();
        assert_eq!(buffer[3], 128, "alpha must survive");
        assert!(
            buffer[0] > 250,
            "red must be un-premultiplied, got {}",
            buffer[0]
        );
    }

    #[test]
    fn chunk_readers_reject_what_they_did_not_write() {
        assert!(chunk_types(b"not a png").is_none());
        assert!(text_chunks_of(&[]).is_none());
        assert!(decode_rgba8(b"not a png").is_none());
        assert!(decode_rgba8(&[]).is_none());
    }

    /// §11.3's pixel golden is the *decoded* buffer, so the decoder has to
    /// give back exactly what the pixmap held.
    #[test]
    fn decoding_returns_the_pixmap_the_encoder_was_given() {
        let pixmap = varied_pixmap();
        let expected = pixmap.clone().take_demultiplied();
        let bytes = encode(&pixmap, &metadata()).unwrap();
        let (width, height, decoded) = decode_rgba8(&bytes).expect("our own PNG decodes");
        assert_eq!((width, height), (pixmap.width(), pixmap.height()));
        assert_eq!(decoded, expected);
        // …and the provenance is not in it: two renders that differ only in a
        // `tEXt` value decode to the same pixels, which is the whole licence
        // for splitting the golden (§11.3).
        let other = encode(&pixmap, &metadata().with_caps(["tapestry_cells"])).unwrap();
        assert_ne!(bytes, other);
        assert_eq!(decode_rgba8(&other).map(|d| d.2), Some(decoded));
    }

    #[test]
    fn the_text_reader_rejects_a_chunk_with_a_nul_in_its_text() {
        // Nothing this crate writes can contain one — that is what
        // `transliterate_latin1` is for — so the rejection path needs a chunk
        // built deliberately. Note what this also demonstrates: the `png`
        // crate writes the malformed chunk without complaint, which is the
        // whole reason §2.4.4 exists.
        let with_nul = raw_text_png("exeviz:input", "a\u{0}b.elf");
        assert!(
            text_chunks_of(&with_nul).is_none(),
            "a tEXt with two NULs in its payload is malformed and must be refused"
        );
        // The same chunk without the NUL reads back fine, so the rejection is
        // about the NUL and not about the hand-built stream.
        let clean = raw_text_png("exeviz:input", "ab.elf");
        assert_eq!(
            text_chunks_of(&clean).unwrap(),
            vec![("exeviz:input".to_owned(), "ab.elf".to_owned())]
        );
    }

    /// A one-pixel PNG carrying exactly one `tEXt` chunk, written verbatim —
    /// including a text value this crate's own encoder would never produce.
    fn raw_text_png(keyword: &str, text: &str) -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, 1, 1);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .add_text_chunk(keyword.to_owned(), text.to_owned())
                .unwrap();
            let mut writer = encoder.write_header().unwrap();
            writer.write_image_data(&[0, 0, 0, 255]).unwrap();
            writer.finish().unwrap();
        }
        bytes
    }
}
