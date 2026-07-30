//! PNG encoding (design §7.4.4, and the deviation recorded in §2.4.1).
//!
//! We encode with the `png` crate directly rather than through `image` — or
//! through tiny-skia's own `png-format` feature, which is off for the same
//! reason — because two properties of the output file are part of the
//! determinism promise and neither is reachable from a higher-level encoder:
//!
//! * **Ordered `tEXt` provenance chunks.** Ten keys, in the fixed order of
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

use crate::plate::Plate;

/// The `tEXt` keys of §7.4.4, in their normative order.
///
/// The last two are conditional — they appear only when the mandala sets them
/// — but their *position* is fixed, which is what this constant pins.
pub const TEXT_KEYS: [&str; 10] = [
    "exeviz:tool_version",
    "exeviz:analysis_version",
    "exeviz:normalization_version",
    "exeviz:plate",
    "exeviz:plate_version",
    "exeviz:fingerprint",
    "exeviz:fingerprint_kind",
    "exeviz:input",
    "exeviz:chords_capped",
    "exeviz:sections_merged",
];

/// The character every non-Latin-1 scalar becomes (§7.4.4).
pub const TRANSLITERATION_REPLACEMENT: char = '?';

/// Deterministic Latin-1 transliteration (§7.4.4).
///
/// Scalars ≤ U+00FF pass through; everything else becomes `?`. This is a
/// *transliteration*, not an encoding: the result is a Rust `String` whose
/// scalars all fit in one Latin-1 byte, which is what the `png` crate's `tEXt`
/// writer requires and what the stroke font (§7.4.1) receives.
///
/// **One scalar is transliterated that §7.4.4's sentence would pass: `U+0000`.**
/// A `tEXt` chunk is `keyword ‖ NUL ‖ text`, so a NUL inside the text
/// terminates nothing but *does* make the chunk malformed — a reader is
/// entitled to treat the remainder as garbage, and this crate's own reader
/// stops there. `InputInfo::filename` cannot legitimately contain one (POSIX
/// paths are NUL-terminated and Windows forbids it), so this only fires on a
/// hand-edited sidecar; the choice is between emitting a broken PNG and
/// emitting a `?`. Recording it here rather than silently: the rule is
/// "`U+0001..=U+00FF` pass through, everything else becomes `?`".
#[must_use]
pub fn transliterate_latin1(text: &str) -> String {
    text.chars()
        .map(|ch| {
            let code = ch as u32;
            if code == 0 || code > 0xFF {
                TRANSLITERATION_REPLACEMENT
            } else {
                ch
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
    /// Mandala only: the §7.2.5 chord cap bound this render.
    pub chords_capped: bool,
    /// Mandala only: §7.2.1 merged sections into the residue arc.
    pub sections_merged: bool,
}

impl PngMetadata {
    /// Metadata for a render of `features` by `plate`.
    #[must_use]
    pub fn new(features: &Features, plate: &dyn Plate) -> Self {
        PngMetadata::for_plate(features, plate.id(), plate.version())
    }

    /// Metadata for a plate identified by id and version — the form PR 10's
    /// harness and any test surface can use without a `Plate` impl.
    #[must_use]
    pub fn for_plate(features: &Features, plate_id: &str, plate_version: u32) -> Self {
        PngMetadata {
            tool_version: features.tool_version.clone(),
            analysis_version: features.analysis_version,
            normalization_version: features.identity.normalization_version,
            plate: plate_id.to_owned(),
            plate_version,
            fingerprint: features.identity.fingerprint.clone(),
            fingerprint_kind: features.identity.kind,
            input: features.input.filename.clone(),
            chords_capped: false,
            sections_merged: false,
        }
    }

    /// Record that the §7.2.5 chord cap bound this render.
    #[must_use]
    pub fn with_chords_capped(mut self, capped: bool) -> Self {
        self.chords_capped = capped;
        self
    }

    /// Record that §7.2.1 merged sections into the residue arc.
    #[must_use]
    pub fn with_sections_merged(mut self, merged: bool) -> Self {
        self.sections_merged = merged;
        self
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
    /// The two conditional keys are present only when true, exactly as §7.4.4
    /// specifies ("present only when `\"true\"`").
    #[must_use]
    pub fn text_chunks(&self) -> Vec<(&'static str, String)> {
        let mut chunks = vec![
            (TEXT_KEYS[0], transliterate_latin1(&self.tool_version)),
            (TEXT_KEYS[1], self.analysis_version.to_string()),
            (TEXT_KEYS[2], self.normalization_version.to_string()),
            (TEXT_KEYS[3], transliterate_latin1(&self.plate)),
            (TEXT_KEYS[4], self.plate_version.to_string()),
            (TEXT_KEYS[5], transliterate_latin1(&self.fingerprint)),
            (TEXT_KEYS[6], self.fingerprint_kind_text().to_owned()),
            (TEXT_KEYS[7], transliterate_latin1(&self.input)),
        ];
        if self.chords_capped {
            chunks.push((TEXT_KEYS[8], "true".to_owned()));
        }
        if self.sections_merged {
            chunks.push((TEXT_KEYS[9], "true".to_owned()));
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

/// The un-premultiplied RGBA8 rows a PNG stores.
///
/// tiny-skia composites in premultiplied alpha; `demultiply` is its f64
/// conversion back, which is IEEE-exact basic arithmetic with no libm call in
/// it (§7.4.4) and therefore needs no mitigation.
fn rgba8_rows(pixmap: &Pixmap) -> Vec<u8> {
    let mut data = Vec::with_capacity(pixmap.pixels().len() * 4);
    for pixel in pixmap.pixels() {
        let color = pixel.demultiply();
        data.extend_from_slice(&[color.red(), color.green(), color.blue(), color.alpha()]);
    }
    data
}

/// Encode a pixmap with its provenance chunks (§7.4.4).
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
    if width == 0 || height == 0 {
        return Err(PngError::Dimensions { width, height });
    }

    let mut encoder = png::Encoder::new(writer, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    // Fixed filter, fixed compression, no adaptive heuristic (§7.4.4).
    encoder.set_filter(png::FilterType::Paeth);
    encoder.set_adaptive_filter(png::AdaptiveFilterType::NonAdaptive);
    encoder.set_compression(png::Compression::Default);
    // Ordered provenance. No `tIME` is ever added — that is the whole point.
    for (key, value) in metadata.text_chunks() {
        encoder.add_text_chunk(key.to_owned(), value)?;
    }

    let mut writer = encoder.write_header()?;
    writer.write_image_data(&rgba8_rows(pixmap))?;
    writer.finish()?;
    Ok(())
}

/// Encode a pixmap into a byte vector.
///
/// # Errors
/// As [`encode_to`].
pub fn encode(pixmap: &Pixmap, metadata: &PngMetadata) -> Result<Vec<u8>, PngError> {
    let mut bytes = Vec::new();
    encode_to(&mut bytes, pixmap, metadata)?;
    Ok(bytes)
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
            found.push((
                latin1_to_string(&data[..split]),
                latin1_to_string(&data[split + 1..]),
            ));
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
        // Scalars <= U+00FF pass through; everything else becomes '?'.
        assert_eq!(transliterate_latin1("plain.exe"), "plain.exe");
        assert_eq!(transliterate_latin1("café.dll"), "café.dll");
        assert_eq!(transliterate_latin1("ÿ"), "ÿ"); // U+00FF, the boundary
        assert_eq!(transliterate_latin1("Ā"), "?"); // U+0100, one past it
        assert_eq!(transliterate_latin1("日本語.exe"), "???.exe");
        assert_eq!(transliterate_latin1("emoji-🦀"), "emoji-?");
        // The one addition to §7.4.4's sentence: a NUL would malform the
        // chunk it lives in, so it transliterates too.
        assert_eq!(transliterate_latin1("a\u{0}b"), "a?b");
        // One scalar in, one scalar out — the furniture band and the metadata
        // must agree on the width of what they draw (§7.4.4).
        assert_eq!(transliterate_latin1("🦀🦀").chars().count(), 2);
    }

    #[test]
    fn text_chunks_are_in_the_normative_order() {
        let chunks = metadata().text_chunks();
        let keys: Vec<&str> = chunks.iter().map(|(key, _)| *key).collect();
        assert_eq!(keys, &TEXT_KEYS[..8]);
    }

    #[test]
    fn conditional_keys_appear_only_when_true_and_keep_their_positions() {
        let plain = metadata();
        assert_eq!(plain.text_chunks().len(), 8);

        let capped = metadata().with_chords_capped(true);
        let keys: Vec<&str> = capped.text_chunks().iter().map(|(k, _)| *k).collect();
        assert_eq!(keys.last(), Some(&"exeviz:chords_capped"));

        let both = metadata()
            .with_chords_capped(true)
            .with_sections_merged(true);
        let keys: Vec<&str> = both.text_chunks().iter().map(|(k, _)| *k).collect();
        assert_eq!(keys, TEXT_KEYS);

        // sections_merged alone still lands in position 10, not position 9.
        let merged = metadata().with_sections_merged(true);
        let keys: Vec<&str> = merged.text_chunks().iter().map(|(k, _)| *k).collect();
        assert_eq!(keys.last(), Some(&"exeviz:sections_merged"));
        assert!(!keys.contains(&"exeviz:chords_capped"));
    }

    #[test]
    fn metadata_comes_from_the_sidecar() {
        let features = sample_features();
        let meta = PngMetadata::for_plate(&features, "mandala", 3);
        assert_eq!(meta.tool_version, features.tool_version);
        assert_eq!(meta.analysis_version, features.analysis_version);
        assert_eq!(
            meta.normalization_version,
            features.identity.normalization_version
        );
        assert_eq!(meta.fingerprint, features.identity.fingerprint);
        assert_eq!(meta.plate, "mandala");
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
        let bytes = encode(&pixmap(), &metadata().with_chords_capped(true)).unwrap();
        let written = text_chunks_of(&bytes).unwrap();
        let expected: Vec<(String, String)> = metadata()
            .with_chords_capped(true)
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
    }
}
