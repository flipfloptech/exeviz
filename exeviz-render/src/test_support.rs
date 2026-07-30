//! Synthetic `Features` for this crate's unit tests.
//!
//! No plate exists yet and no analysis run can reach this crate (B1), so the
//! unit tests here build their own sidecar values. The builder is deliberately
//! the *minimal* valid shape — a container-less bag of bytes, the §4.10
//! salvage shape — because the units under test (seeding, palette resolution,
//! PNG metadata) read identity, versions and the filename and nothing else.
//! The richer, section-and-function-bearing sample lives in
//! `tests/support/mod.rs`, where the integration surface needs it.
//!
//! Everything here passes `Features::verify` via `finalize()`, so a unit test
//! is never quietly working on a value analysis could not produce.

use exeviz_core::features::{
    Arch, BinaryFormat, ByteClass, ByteFeatures, ClassMapBuilder, CodeFeatures, Container,
    DigramField, DiscoveryProvenance, EntropyCurve, Features, FingerprintKind, Identity, InputInfo,
    TrigramCloud, ValueCurve, ANALYSIS_VERSION, FEATURES_FORMAT_VERSION, NORMALIZATION_VERSION,
    TOOL_VERSION,
};

/// §3.4.1's byte-value curve over `bytes`, derived so the sample satisfies
/// `finalize()`'s geometry check (§3.9) the way real output does.
fn value_curve_of(bytes: &[u8]) -> ValueCurve {
    let file_size = bytes.len() as u64;
    let window = ValueCurve::window_size_for(file_size);
    let count = ValueCurve::window_count_for(file_size) as usize;
    let width = window as usize;
    let pairs: Vec<(u8, u8)> = (0..count)
        .map(|index| {
            let start = index * width;
            let end = if index + 1 == count {
                bytes.len()
            } else {
                start + width
            };
            let mut histogram = [0_u64; 256];
            for byte in &bytes[start..end] {
                histogram[usize::from(*byte)] += 1;
            }
            ValueCurve::window_values(&histogram).expect("windows are non-empty")
        })
        .collect();
    ValueCurve::from_pairs(window, &pairs)
}

/// A finalized, verifiable `Features` for a 256-byte container-less input.
pub(crate) fn sample_features() -> Features {
    let file: Vec<u8> = (0..256_u32)
        .map(|byte| (byte as u8).wrapping_mul(31))
        .collect();
    let file_size = file.len() as u64;

    let mut counts = [0_u32; 65_536];
    for pair in file.windows(2) {
        counts[DigramField::cell_index(pair[0], pair[1])] += 1;
    }
    let stride = TrigramCloud::stride_for(file_size);
    let points: Vec<[u8; 3]> = (0..file_size.saturating_sub(2))
        .step_by(stride as usize)
        .map(|offset| {
            let index = offset as usize;
            [file[index], file[index + 1], file[index + 2]]
        })
        .collect();

    let mut class_map = ClassMapBuilder::new();
    class_map.push(ByteClass::Data, file_size);

    let mut features = Features {
        format_version: FEATURES_FORMAT_VERSION,
        analysis_version: ANALYSIS_VERSION,
        tool_version: TOOL_VERSION.to_owned(),
        input: InputInfo {
            filename: "probe.bin".to_owned(),
            file_size,
            file_blake3: "5c".repeat(32),
            format: BinaryFormat::Raw,
            arch: Arch::Other("unknown".to_owned()),
            little_endian: true,
            entry_va: 0,
        },
        identity: Identity {
            kind: FingerprintKind::Semantic,
            fingerprint: "7a3f".repeat(16),
            normalization_version: NORMALIZATION_VERSION,
            sketch: [
                0x0123_4567_89ab_cdef,
                0xfedc_ba98_7654_3210,
                0x0f0f_0f0f_0f0f_0f0f,
                0x1357_9bdf_0246_8ace,
                0xdead_beef_cafe_f00d,
                0x5555_aaaa_5555_aaaa,
                0x0000_0000_0000_002a,
                0xffff_ffff_ffff_fffe,
            ],
            discovery: DiscoveryProvenance::none(),
        },
        container: Container::empty(),
        bytes: ByteFeatures {
            entropy: EntropyCurve {
                window: EntropyCurve::window_size_for(file_size),
                values_q: vec![3_072],
            },
            value_curve: value_curve_of(&file),
            digram: DigramField::from_counts(&counts),
            trigram: TrigramCloud::from_points(stride, &points),
            class_map: class_map.finish(),
        },
        code: CodeFeatures::empty(),
        warnings: Vec::new(),
        finalized: false,
    };
    features.finalize();
    features
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sample_is_a_value_analysis_could_have_produced() {
        // `finalize()` panics on a violated invariant, so reaching here is
        // most of the assertion; `verify()` says it explicitly.
        let features = sample_features();
        features.verify().expect("sample must satisfy §3.9");
    }
}
