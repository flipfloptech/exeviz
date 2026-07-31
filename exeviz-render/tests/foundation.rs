//! The render foundation, exercised end to end on the probe surface.
//!
//! The unit tests in `src/` pin each piece; this file pins the composition —
//! seeding, palette, canvas, font and PNG together — against the properties
//! §10 promises. Everything here is an *observation of output bytes*, not an
//! assertion about how they were produced: same input twice, different
//! identity, hostile sidecar, both furniture settings, three sizes.
//!
//! Cross-*process* determinism (§11.4) needs more than one process, so it
//! lives in `examples/surface_probe.rs` and the sweep that drives it; PR 10
//! owns the harness that will run it in CI for real plates.

mod support;

use exeviz_core::features::ByteClass;
use exeviz_render::palette::{Family, Palette};
use exeviz_render::plate::{CapReport, Plate, RenderOpts, MAX_SIZE, MIN_SIZE};
use exeviz_render::png::{self, PngMetadata, TEXT_KEYS};
use exeviz_render::seed::{PlateSeeds, SketchParams, LAYER_PALETTE};

use support::{
    degenerate_features, probe_hash, probe_pixmap, probe_png, sample_features,
    sample_features_with_identity, ProbePlate,
};

fn opts() -> RenderOpts {
    RenderOpts::new(512, true)
}

#[test]
fn the_same_features_render_the_same_bytes() {
    let features = sample_features();
    let first = probe_png(&features, opts());
    let second = probe_png(&features, opts());
    assert_eq!(first, second, "a render must be a pure function (§10)");
    // And through a JSON round trip, which is what `render --features` does
    // (§11.5's B1 proof, in miniature — the sidecar is the only input).
    let json = features.to_canonical_json();
    let reparsed = exeviz_core::features::Features::from_json_str(&json).unwrap();
    assert_eq!(
        probe_png(&reparsed, opts()),
        first,
        "rendering from the sidecar must match rendering from the value"
    );
}

#[test]
fn a_different_identity_renders_differently() {
    let base = sample_features();
    let moved = sample_features_with_identity(&"11ff".repeat(16), [3, 4, 5, 6, 7, 8, 9, 10]);
    assert_ne!(probe_hash(&base, opts()), probe_hash(&moved, opts()));

    // A fingerprint change alone (same sketch) must still move fine detail:
    // §6.1's layer seeds avalanche where §6.4's lanes do not.
    let mut same_lanes = sample_features();
    same_lanes.identity.fingerprint = "abcd1234".repeat(8);
    assert_ne!(probe_hash(&base, opts()), probe_hash(&same_lanes, opts()));
    assert_eq!(
        SketchParams::from_features(&base),
        SketchParams::from_features(&same_lanes),
        "the coarse parameters must not have moved — only the seeds did"
    );
}

#[test]
fn the_sketch_drives_the_coarse_look() {
    // §6.4/§7.4.2: lane 0 picks the family, and the family is visible.
    let features = sample_features();
    let mut families = Vec::new();
    for lane0 in 0..8_u64 {
        let mut variant = features.clone();
        variant.identity.sketch[0] = lane0;
        let seeds = PlateSeeds::from_features("probe", &variant).unwrap();
        let palette = Palette::for_plate(&variant, &seeds);
        assert_eq!(palette.family(), Family::from_lane(lane0));
        families.push(probe_hash(&variant, opts()));
    }
    families.sort_unstable();
    families.dedup();
    assert_eq!(families.len(), 8, "each family must render differently");
}

#[test]
fn the_palette_layer_seed_only_perturbs_within_its_bound() {
    // §7.4.2: chroma moves by at most ±0.01 C, whatever the fingerprint.
    let features = sample_features();
    let base = Family::from_lane(features.identity.sketch[0]).data();
    for byte in [0x00_u8, 0x5a, 0xff] {
        let mut variant = features.clone();
        variant.identity.fingerprint = format!("{byte:02x}").repeat(32);
        let seeds = PlateSeeds::from_features("probe", &variant).unwrap();
        let palette = Palette::resolve(
            Family::from_lane(variant.identity.sketch[0]),
            SketchParams::from_features(&variant).background_variant,
            SketchParams::from_features(&variant).hue_nudge_deg(),
            seeds.noise(LAYER_PALETTE),
        );
        for class in ByteClass::ALL {
            let moved = palette.byte_class(class).chroma - base.byte_class[class.index()].chroma;
            assert!(moved.abs() <= 0.01 + f64::EPSILON, "chroma moved {moved}");
        }
    }
}

#[test]
fn every_size_and_furniture_setting_renders() {
    let features = sample_features();
    for size in [MIN_SIZE, 640, 1024] {
        for furniture in [true, false] {
            let opts = RenderOpts::new(size, furniture);
            let pixmap = probe_pixmap(&features, opts);
            assert_eq!(pixmap.width(), size);
            assert_eq!(pixmap.height(), size);
            // Something was actually drawn: more than one distinct pixel.
            let distinct = pixmap
                .data()
                .chunks_exact(4)
                .map(<[u8]>::to_vec)
                .collect::<std::collections::BTreeSet<_>>();
            assert!(
                distinct.len() > 32,
                "{size}px furniture={furniture}: only {} distinct colors",
                distinct.len()
            );
        }
    }
}

#[test]
fn out_of_range_sizes_are_clamped_rather_than_refused() {
    let features = sample_features();
    assert_eq!(
        probe_pixmap(&features, RenderOpts::default().with_size(1)).width(),
        MIN_SIZE
    );
    assert_eq!(RenderOpts::default().with_size(u32::MAX).size, MAX_SIZE);
}

#[test]
fn a_degenerate_sidecar_renders_instead_of_panicking() {
    // §9.1/§9.6: a hand-edited or hostile-but-parseable sidecar is an input,
    // not a bug. Empty file, empty class map, no sections, no functions, an
    // all-ones sketch, a filename of unassigned scalars.
    let features = degenerate_features();
    let bytes = probe_png(&features, opts());
    assert!(!bytes.is_empty());
    assert_eq!(bytes, probe_png(&features, opts()));

    let chunks = png::text_chunks_of(&bytes).unwrap();
    let input = chunks
        .iter()
        .find(|(key, _)| key == "exeviz:input")
        .unwrap();
    // An unassigned scalar, a NUL and a DEL: none is printable Latin-1, so all
    // three transliterate (§2.4.4) and the band can draw what the chunk says.
    assert_eq!(input.1, "???");
    assert!(input.1.chars().all(exeviz_render::font::has_glyph));
}

#[test]
fn the_furniture_band_can_draw_every_filename_the_metadata_records() {
    // §7.4.4's "metadata and artwork always agree", end to end: whatever the
    // sidecar carries, the tEXt value and the drawable text are the same
    // string, and the font has a glyph for every character in it.
    for filename in [
        "plain.exe",
        "café.dll",
        "Grüße-¾×2.so",
        "ELF64 x86_64 · 5,242,880 bytes",
        "日本語.exe",
        "emoji-🦀.bin",
        "ctl-\u{1}\u{7f}\u{9f}.bin",
    ] {
        let mut features = sample_features();
        features.input.filename = filename.to_owned();
        let bytes = probe_png(&features, opts());
        let chunks = png::text_chunks_of(&bytes).expect("a conforming stream");
        let (_, recorded) = chunks
            .iter()
            .find(|(key, _)| key == "exeviz:input")
            .expect("the input key is always present");

        let drawable = png::transliterate_latin1(filename);
        assert_eq!(recorded, &drawable, "{filename:?}: chunk and band disagree");
        assert!(
            drawable.chars().all(exeviz_render::font::has_glyph),
            "{filename:?}: the band cannot draw {drawable:?}"
        );
        assert_eq!(
            recorded.chars().count(),
            filename.chars().count(),
            "{filename:?}: transliteration must be one scalar in, one out"
        );
    }
}

#[test]
fn a_malformed_fingerprint_is_an_error_not_a_panic() {
    let mut features = sample_features();
    features.identity.fingerprint = "z".repeat(64);
    let err = ProbePlate.render(&features, &opts()).unwrap_err();
    assert!(
        err.to_string().contains("identity.fingerprint"),
        "unexpected error: {err}"
    );
}

#[test]
fn the_encoded_surface_carries_ordered_provenance_and_no_timestamp() {
    let features = sample_features();
    let bytes = probe_png(&features, opts());

    let types = png::chunk_types(&bytes).unwrap();
    assert!(!types.iter().any(|kind| kind == "tIME"), "{types:?}");

    let written = png::text_chunks_of(&bytes).unwrap();
    let keys: Vec<&str> = written.iter().map(|(key, _)| key.as_str()).collect();
    // Ten unconditional keys; `exeviz:caps` (11) appears only when a cap bound
    // and the probe has none (§7.4.4).
    assert_eq!(keys, &TEXT_KEYS[..png::TEXT_KEY_CAPS]);

    // The probe declares no §12.3 caps, which the key list above has just
    // asserted: ten chunks, no `exeviz:caps`.
    let expected = PngMetadata::new(&features, &ProbePlate, &CapReport::none());
    assert_eq!(written[0].1, expected.tool_version);
    assert_eq!(written[4].1, exeviz_render::FOUNDATION_VERSION.to_string());
    assert_eq!(written[5].1, "probe");
    assert_eq!(written[7].1, features.identity.fingerprint);
    assert_eq!(written[8].1, "semantic");
    // The Greek in the fixture's filename is Latin-1-unrepresentable and must
    // have been transliterated on the way out (§7.4.4).
    assert_eq!(written[9].1, "specimen-????????.elf");
    assert!(written[9].1.is_ascii());
}

#[test]
fn plate_identity_is_stable_and_stamped() {
    let plate = ProbePlate;
    assert_eq!(plate.id(), "probe");
    assert_eq!(plate.version(), 0);
    assert!(!plate.description().is_empty());
    // The trait is object safe — the CLI's static plate list (PR 10) needs it.
    let plates: Vec<&dyn Plate> = vec![&plate];
    assert_eq!(plates[0].id(), "probe");
}

#[test]
fn rendering_does_not_depend_on_the_plate_seeds_being_reused() {
    // Two independently constructed seed sets must agree — the render must
    // not accumulate state across calls (§10 mechanism 1).
    let features = sample_features();
    let a = PlateSeeds::from_features("probe", &features).unwrap();
    let b = PlateSeeds::from_features("probe", &features).unwrap();
    assert_eq!(a.layer_seed("jitter"), b.layer_seed("jitter"));
    assert_eq!(probe_hash(&features, opts()), probe_hash(&features, opts()));
}
