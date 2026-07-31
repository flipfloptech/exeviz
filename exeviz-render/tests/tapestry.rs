//! The Hilbert tapestry, exercised end to end on synthetic sidecars
//! (design §7.3).
//!
//! The unit tests in `src/plates/tapestry/` pin each mechanism — the curve, the
//! streaming merge, the ownership rule, the boundary extraction. This file
//! pins the *plate*: that it is a pure function of `Features`, that every
//! degenerate-but-valid sidecar renders instead of panicking (§9.6 reserves
//! panics for our own bugs), and that the layers §7.3.9 composites are each
//! visible in the output rather than merely coded for.
//!
//! Real binaries are covered where the analysis is: `exeviz-cli`'s golden and
//! determinism harnesses (§11.3, §11.4) sweep the whole fixture corpus through
//! the shipped binary. What only this file can do is hand the plate a sidecar
//! no analysis would produce.

mod support;

use exeviz_core::features::{
    Arch, BinaryFormat, ByteClass, ByteFeatures, ClassMapBuilder, CodeFeatures, Container,
    DigramField, DiscoveryProvenance, EntropyCurve, Features, FingerprintKind, Identity, InputInfo,
    TrigramCloud, ANALYSIS_VERSION, FEATURES_FORMAT_VERSION, NORMALIZATION_VERSION, TOOL_VERSION,
};
use exeviz_render::plate::{Plate, RenderOpts, RenderOutput, MAX_SIZE, MIN_SIZE};
use exeviz_render::plates::{self, Tapestry};
use exeviz_render::png::{self, PngMetadata};
use tiny_skia::Pixmap;

use support::{degenerate_features, sample_features};

fn opts(size: u32, furniture: bool) -> RenderOpts {
    RenderOpts::new(size, furniture)
}

fn render(features: &Features, opts: RenderOpts) -> Pixmap {
    render_output(features, opts).into_pixmap()
}

/// The pixmap **and** the §12.3 caps the plate reported (§7.4.4).
fn render_output(features: &Features, opts: RenderOpts) -> RenderOutput {
    Tapestry
        .render(features, &opts)
        .expect("the tapestry renders")
}

fn encoded(features: &Features, opts: RenderOpts) -> Vec<u8> {
    let rendered = render_output(features, opts);
    let metadata = PngMetadata::new(features, &Tapestry, &rendered.caps);
    png::encode(&rendered.pixmap, &metadata).expect("it encodes")
}

/// The encoded plate as a hash, so a failing comparison prints a line rather
/// than four million bytes.
fn digest(features: &Features, opts: RenderOpts) -> String {
    blake3::hash(&encoded(features, opts)).to_hex().to_string()
}

/// How many distinct colours a pixmap contains — a cheap "something was drawn"
/// probe that a flat fill cannot pass.
fn distinct_colors(pixmap: &Pixmap) -> usize {
    pixmap
        .data()
        .chunks_exact(4)
        .map(<[u8]>::to_vec)
        .collect::<std::collections::BTreeSet<_>>()
        .len()
}

/// A minimal but *valid* sidecar for a file of `file_size` bytes, all one
/// class, no container, no code.
fn tiny_features(file_size: u64, class: ByteClass) -> Features {
    let bytes: Vec<u8> = (0..file_size).map(|i| (i as u8).wrapping_mul(37)).collect();
    let mut counts = [0_u32; 65_536];
    for pair in bytes.windows(2) {
        counts[DigramField::cell_index(pair[0], pair[1])] += 1;
    }
    let stride = TrigramCloud::stride_for(file_size);
    let points: Vec<[u8; 3]> = (0..bytes.len().saturating_sub(2))
        .step_by(stride as usize)
        .map(|o| [bytes[o], bytes[o + 1], bytes[o + 2]])
        .collect();
    let mut class_map = ClassMapBuilder::new();
    class_map.push(class, file_size);

    let mut features = Features {
        format_version: FEATURES_FORMAT_VERSION,
        analysis_version: ANALYSIS_VERSION,
        tool_version: TOOL_VERSION.to_owned(),
        input: InputInfo {
            filename: "tiny.bin".to_owned(),
            file_size,
            file_blake3: "1a".repeat(32),
            format: BinaryFormat::Raw,
            arch: Arch::Other("unknown".to_owned()),
            little_endian: true,
            entry_va: 0,
        },
        identity: Identity {
            kind: FingerprintKind::ByteOnly,
            fingerprint: "c0ffee".repeat(10) + "abcd",
            normalization_version: NORMALIZATION_VERSION,
            sketch: [1, 2, 3, 4, 5, 6, 7, 8],
            discovery: DiscoveryProvenance::none(),
        },
        container: Container::empty(),
        bytes: ByteFeatures {
            entropy: EntropyCurve {
                window: EntropyCurve::window_size_for(file_size),
                values_q: vec![2_048; EntropyCurve::window_count_for(file_size) as usize],
            },
            value_curve: support::value_curve_of(&bytes),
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

#[test]
fn the_plate_is_registered_with_its_documented_identity() {
    let plate = plates::find("tapestry").expect("the tapestry is registered");
    assert_eq!(plate.id(), "tapestry");
    assert_eq!(
        plate.version(),
        2,
        "§14.3 fixes the tapestry at PLATE_VERSION 2"
    );
    assert!(plate.description().contains("Hilbert"));
}

/// **§12.3's `cells ≤ 4^11` cap is reported when it binds, and only then.**
///
/// The tapestry's row in §12.3 is one entry, `cells ≤ 4^11 = 4,194,304`, and
/// the plate's own §7.3 line names it: "Caps: cells ≤ 4^11". Before the
/// [`RenderOutput`](exeviz_render::RenderOutput) channel it named that cap
/// nowhere in code and reported it nowhere at all; this is the test that makes
/// the reporting real rather than declared.
///
/// **The control is the sharp one, deliberately.** Both capped sizes here
/// render the *same* `2048 × 2048` grid of 4,194,304 cells — the boundary is
/// whether the order rule *wanted* more, not how many cells it got
/// (`hilbert::the_cell_cap_binds_exactly_above_four_mebibytes` sweeps 190 file
/// sizes over that rule). So a plate that reported "the grid is at its
/// maximum" instead of "the cap bound" would pass a loose test and fails this
/// one at 4,194,304 bytes.
///
/// Mutations run against this test:
///
/// * `record_if(true, CAP_CELLS)` — always report: fails on the first sidecar
///   checked, with `a 4 KiB sidecar reported ["tapestry_cells"]`.
/// * dropping the `caps.record_if(..)` line — never report: fails at
///   4,194,305 bytes with `left: [] right: ["tapestry_cells"]`.
/// * `RenderOutput::new(..)` without `.with_caps(caps)` — the decision made and
///   then discarded, which is the wiring rather than the rule: the identical
///   failure, one layer further out.
/// * `order_is_capped` using `>=`: fails at 4,194,304 bytes with `a cap that
///   did not bind was reported: ["tapestry_cells"]`.
/// * a cap made canvas-dependent —
///   `record_if(geometry.cells_capped && opts.size < 1_024, ..)`, which keeps
///   every 512² answer right — fails the size-invariance assertion with
///   `the cell cap is a function of file_size, not of the canvas or the
///   furniture: left: CapReport { bound: [] } right: CapReport { bound:
///   ["tapestry_cells"] }`. (`record_if(opts.size >= 2_048, ..)`, the cruder
///   version, is caught earlier, at the 4,194,305-byte assertion.)
#[test]
fn the_cell_cap_is_reported_only_when_it_binds() {
    const FOUR_MIB: u64 = 4 * 1_024 * 1_024;

    // Below the cap by a wide margin: the 4 KiB sample every other test here
    // uses, and the shape of every committed fixture (the largest is 26,184
    // bytes), so this is also the assertion that the fixture corpus reports
    // nothing.
    let small = render_output(&sample_features(), opts(512, true));
    assert!(
        small.caps.is_empty(),
        "a 4 KiB sidecar reported {:?}",
        small.caps.names()
    );

    // Exactly at the boundary: `⌈log2(2^22)/2⌉ = 11`, so the rule asked for
    // `k = 11` and got it. Nothing was taken away, so nothing is reported.
    let at_boundary = render_output(&tiny_features(FOUR_MIB, ByteClass::Code), opts(512, true));
    assert!(
        at_boundary.caps.is_empty(),
        "a cap that did not bind was reported: {:?}",
        at_boundary.caps.names()
    );

    // One byte over: the rule asks for `k = 12` and the clamp holds it at 11,
    // so three of every four cells the file would have had are gone. That is
    // the cap binding, and §7.4.4 says the PNG must say so.
    let over = tiny_features(FOUR_MIB + 1, ByteClass::Code);
    let capped = render_output(&over, opts(512, true));
    assert_eq!(
        capped.caps.names(),
        ["tapestry_cells"],
        "one byte past 4 MiB the cell cap binds and must be reported"
    );

    // **The report is the same at another canvas size, and with the furniture
    // off.** §12.3 permits a cap to depend on `RenderOpts` (orrery's stipple
    // budget will), so "this plate's caps come from `Features` alone" is a
    // claim about *this* plate that has to be checked rather than assumed —
    // it is what lets one provenance row per size stand for both. One extra
    // render, varying both axes at once: if either mattered, the report would
    // move.
    let elsewhere = render_output(&over, opts(1_024, false));
    assert_eq!(
        elsewhere.caps, capped.caps,
        "the cell cap is a function of file_size, not of the canvas or the furniture"
    );

    // …and it reaches the file, in §7.4.4's slot 11, only in the capped case.
    // Encoded from the pixmaps already rendered above: a k = 11 render is 4.2
    // million cells and this test does three of them as it is.
    let chunks = |features: &Features, rendered: &RenderOutput| {
        let metadata = PngMetadata::new(features, &Tapestry, &rendered.caps);
        let bytes = png::encode(&rendered.pixmap, &metadata).expect("it encodes");
        png::text_chunks_of(&bytes).expect("our own PNG parses")
    };
    let written = chunks(&over, &capped);
    assert_eq!(
        written
            .last()
            .map(|(key, value)| (key.as_str(), value.as_str())),
        Some(("exeviz:caps", "tapestry_cells")),
        "the caps key is §7.4.4's last chunk: {written:?}"
    );
    assert_eq!(written.len(), png::TEXT_KEYS.len());

    let plain = chunks(&sample_features(), &small);
    assert!(
        !plain.iter().any(|(key, _)| key == "exeviz:caps"),
        "a render no cap bound on must omit the key entirely: {plain:?}"
    );
    assert_eq!(plain.len(), png::TEXT_KEY_CAPS);
}

#[test]
fn the_same_features_render_the_same_bytes() {
    let features = sample_features();
    let first = encoded(&features, opts(512, true));
    assert_eq!(first, encoded(&features, opts(512, true)));

    // …and through a JSON round trip, which is what `render --features` does:
    // the miniature of §11.5(b), whose full form runs the binary with the input
    // deleted (`exeviz-cli/tests/render_cli.rs`).
    let json = features.to_canonical_json();
    let reparsed = Features::from_json_str(&json).expect("a sidecar round-trips");
    assert_eq!(
        encoded(&reparsed, opts(512, true)),
        first,
        "the sidecar is the only input a plate has (B1, §2.2)"
    );
}

#[test]
fn identity_drives_the_picture() {
    let base = sample_features();
    let baseline = encoded(&base, opts(512, true));

    // A moved fingerprint with the same sketch: §6.1's layer seeds avalanche
    // where §6.4's lanes do not, so the grain moves and the palette does not.
    let mut reseeded = base.clone();
    reseeded.identity.fingerprint = "1234abcd".repeat(8);
    assert_ne!(baseline, encoded(&reseeded, opts(512, true)));

    // A moved lane 0 changes the palette family outright.
    let mut refamilied = base.clone();
    refamilied.identity.sketch[0] = refamilied.identity.sketch[0].wrapping_add(1);
    assert_ne!(baseline, encoded(&refamilied, opts(512, true)));
}

#[test]
fn every_size_and_furniture_setting_renders_something() {
    let features = sample_features();
    for size in [MIN_SIZE, 640, 1024] {
        for furniture in [true, false] {
            let pixmap = render(&features, opts(size, furniture));
            assert_eq!((pixmap.width(), pixmap.height()), (size, size));
            assert!(
                distinct_colors(&pixmap) > 64,
                "{size}px furniture={furniture}: only {} colours",
                distinct_colors(&pixmap)
            );
        }
    }
    // The clamp is a clamp (§7.1), not a rejection.
    assert_eq!(render(&features, opts(1, true)).width(), MIN_SIZE);
    assert_eq!(opts(u32::MAX, true).size, MAX_SIZE);
}

/// §7.3.1: with furniture on, the content square is flush above the band and
/// never in it, so the band's own rows are background plus the hairline rule.
#[test]
fn the_furniture_band_is_not_painted_over() {
    let features = sample_features();
    let pixmap = render(&features, opts(512, true));
    let size = 512_usize;
    // 0.90 · 512 = 460.8, so the band starts at row 460.
    let band_top = (512.0 * 0.90) as usize;
    // Six rows below the hairline rule, well clear of its anti-aliasing.
    let row = band_top + 6;
    let colors: std::collections::BTreeSet<Vec<u8>> = (0..size)
        .map(|x| pixmap.data()[(row * size + x) * 4..(row * size + x) * 4 + 4].to_vec())
        .collect();
    assert_eq!(
        colors.len(),
        1,
        "the furniture band must be flat background until PR 12 fills it"
    );
}

/// §7.3.8's edge cases, each of which a real input reaches.
#[test]
fn degenerate_but_valid_sidecars_render_instead_of_panicking() {
    // A file smaller than one Hilbert cell's worth of grid: k floors at 6, so
    // 4,096 cells address 1 byte each and 4,095 of them are background.
    for file_size in [1_u64, 2, 17, 255, 4_095, 4_096, 4_097] {
        let features = tiny_features(file_size, ByteClass::Data);
        let pixmap = render(&features, opts(512, true));
        assert_eq!(pixmap.width(), 512, "file_size {file_size}");
    }

    // An empty file: every cell is past EOF, so the field is background and the
    // plate is a background with a hairline rule. Still an image, not an error
    // — §8.3 rejects an empty *file* before it reaches a plate, but a sidecar
    // can carry `file_size = 0` (§4.10's shape with nothing in it).
    let empty = tiny_features(0, ByteClass::Data);
    let pixmap = render(&empty, opts(512, true));
    assert!(distinct_colors(&pixmap) < 64, "an empty file has no field");

    // The hand-edited sidecar: no class map, no digram, no sections, no
    // functions, an all-ones sketch, `entry_va = u64::MAX`, a hostile filename.
    let hostile = degenerate_features();
    let bytes = encoded(&hostile, opts(512, true));
    assert!(!bytes.is_empty());
    assert_eq!(bytes, encoded(&hostile, opts(512, true)));
}

/// §7.3.8: an empty code tier is a complete artwork, not a missing one.
#[test]
fn a_tier_one_only_sidecar_still_renders_a_full_field() {
    let mut features = sample_features();
    features.code = CodeFeatures::empty();
    features.container.imports.clear();
    let mut finalized = features.clone();
    finalized.finalized = false;
    finalized.finalize();

    let pixmap = render(&finalized, opts(512, true));
    assert!(
        distinct_colors(&pixmap) > 64,
        "the byte-class field carries the picture on its own (§9.2, §7.3.8)"
    );
    // …and it differs from the Tier 2 render, because the seams and the
    // per-function drivers are genuinely gone.
    assert_ne!(
        encoded(&finalized, opts(512, true)),
        encoded(&sample_features(), opts(512, true))
    );
}

/// §7.3.7's entry-marker gate, both halves.
#[test]
fn the_entry_marker_is_drawn_only_when_there_is_an_entry() {
    let with_entry = sample_features();
    assert_ne!(with_entry.input.entry_va, 0);
    assert_ne!(with_entry.input.format, BinaryFormat::Raw);
    let marked = encoded(&with_entry, opts(512, true));

    // `format = Raw` (§4.10): no container, so no entry to mark.
    let mut raw = with_entry.clone();
    raw.input.format = BinaryFormat::Raw;
    assert_ne!(marked, encoded(&raw, opts(512, true)));

    // `entry_va = 0`: how both ELF and PE spell "no entry point". A shared
    // object is the ordinary case, and §4.8's map is built from every section
    // — including the non-allocated ones, which carry `va = 0` — so leaving
    // this ungated puts a marker on `.comment`.
    let mut no_entry = with_entry.clone();
    no_entry.input.entry_va = 0;
    let unmarked = encoded(&no_entry, opts(512, true));
    assert_ne!(marked, unmarked, "the marker must have been drawn before");
    assert_eq!(
        unmarked,
        encoded(&raw, opts(512, true)),
        "`entry_va = 0` and `format = Raw` must both mean no marker"
    );

    // An entry that translates to no file byte draws nothing either (§7.3.2).
    let mut unmapped = with_entry.clone();
    unmapped.input.entry_va = u64::MAX - 16;
    assert_eq!(encoded(&unmapped, opts(512, true)), unmarked);
}

/// A malformed packed field is an input error, not a panic (§9.6).
#[test]
fn an_undecodable_packed_field_is_a_render_error() {
    let mut features = sample_features();
    features.bytes.class_map.runs_b64 = "!!!not base64!!!".to_owned();
    let error = Tapestry
        .render(&features, &opts(512, true))
        .expect_err("a class map that does not decode is unusable");
    assert!(
        error.to_string().contains("class_map"),
        "unexpected error: {error}"
    );

    let mut features = sample_features();
    features.code.functions[0].opclass_mix_b64 = "zzz".to_owned();
    let error = Tapestry
        .render(&features, &opts(512, true))
        .expect_err("an opclass mixture that does not decode is unusable");
    assert!(
        error.to_string().contains("opclass_mix"),
        "unexpected error: {error}"
    );

    // …and a hand-edited fingerprint is refused before anything is drawn.
    let mut features = sample_features();
    features.identity.fingerprint = "not hex".to_owned();
    let error = Tapestry
        .render(&features, &opts(512, true))
        .expect_err("the seeds cannot be derived");
    assert!(error.to_string().contains("identity.fingerprint"));
}

/// The layers of §7.3.9 are each visible: removing one changes the picture.
///
/// This is the v2 list. Three of v1's are gone (§7.3.7) and two are new: the
/// function *seams* replace the outlines, and `bytes.value_curve` is a band the
/// plate did not have before `FEATURES_FORMAT_VERSION` 2.
#[test]
fn each_composited_layer_is_actually_drawn() {
    let base = sample_features();
    let baseline = digest(&base, opts(1_024, true));

    // The per-function drivers and the seams (§7.3.5, §7.3.7) — drop the
    // functions and the plate loses both.
    let mut no_functions = base.clone();
    no_functions.code.functions.clear();
    no_functions.code.call_edges.clear();
    no_functions.finalized = false;
    no_functions.finalize();
    assert_ne!(baseline, digest(&no_functions, opts(1_024, true)));

    // The entropy driver (§7.3.4) — flatten the curve.
    let mut flat = base.clone();
    for value in &mut flat.bytes.entropy.values_q {
        *value = 0;
    }
    assert_ne!(baseline, digest(&flat, opts(1_024, true)));

    // **The value-curve band** (§3.4.1, §7.3.6), which is the finest measured
    // frequency on the plate and the term that retired the alignment ripple.
    // Flattening it to one neutral window must move pixels, or the plate is
    // quoting that band to nothing again.
    let mut flat = base.clone();
    flat.bytes.value_curve = support::flat_value_curve(base.input.file_size);
    assert_ne!(
        baseline,
        digest(&flat, opts(1_024, true)),
        "the value curve reaches no pixel"
    );

    // The class map, which chooses every cell's ramp (§7.3.5).
    let mut one_class = base.clone();
    let mut builder = exeviz_core::features::ClassMapBuilder::new();
    builder.push(ByteClass::Data, base.input.file_size);
    one_class.bytes.class_map = builder.finish();
    assert_ne!(baseline, digest(&one_class, opts(1_024, true)));

    // The grain (§7.3.5, §7.3.9's "grain intensity lane 5"). The shared
    // sample's lane 5 lands on level **0** — `0xfedc_ba98_7654_3210 % 4 == 0` —
    // so the baseline carries no per-cell jitter at all, and the interesting
    // direction is turning it on. Both are asserted, because "level 0 draws no
    // grain" is as much a promise as "level 3 does".
    assert_eq!(base.identity.sketch[5] % 4, 0);
    let mut ungrained = base.clone();
    ungrained.identity.sketch[5] = 8; // also level 0
    assert_eq!(baseline, digest(&ungrained, opts(1_024, true)));
    for level in 1..4_u64 {
        let mut grained = base.clone();
        grained.identity.sketch[5] = level;
        assert_ne!(
            baseline,
            digest(&grained, opts(1_024, true)),
            "grain level {level} must be visible"
        );
    }
}

/// §7.3.7's three retired overlays: the plate must **not** react to the data
/// that used to place them.
///
/// > Import constellation glyphs: off, and import labels: off — one finding,
/// > not two. Twenty-four stroked labels and their glyphs scattered over the
/// > field were the second-loudest piece of noise on the plate, after the
/// > outlines.
///
/// A thunk still reaches the page as `ImportStub` class bytes; what it no
/// longer does is place a mark, and a plate that quietly kept the glyphs would
/// pass every other test in this file.
#[test]
fn the_retired_overlays_leave_no_mark() {
    let base = sample_features();
    let baseline = digest(&base, opts(1_024, true));

    // Constellations were placed one per import that has a thunk; the thunk
    // list feeds nothing the v2 plate draws.
    let mut thunkless = base.clone();
    thunkless.code.thunks.clear();
    thunkless.finalized = false;
    thunkless.finalize();
    assert_eq!(
        baseline,
        digest(&thunkless, opts(1_024, true)),
        "a thunk still places a constellation glyph"
    );

    // Labels were the top 24 imports by call volume, drawn with the stroke
    // font; renaming every import must not move a pixel.
    let mut renamed = base.clone();
    for import in &mut renamed.container.imports {
        import.symbol = format!("z{}", import.symbol);
    }
    renamed.finalized = false;
    renamed.finalize();
    assert_eq!(
        baseline,
        digest(&renamed, opts(1_024, true)),
        "an import name still reaches the page"
    );

    // Outlines drew phase-2 finds at 45% alpha, which was §4.4.3's "visible
    // uncertainty". With the outlines gone the distinction is no longer drawn —
    // recorded here as a test rather than left as an absence, because it is a
    // capability the plate lost with `PLATE_VERSION` 2.
    let mut all_canonical = base.clone();
    for function in &mut all_canonical.code.functions {
        function.fingerprint_member = true;
    }
    assert_eq!(
        baseline,
        digest(&all_canonical, opts(1_024, true)),
        "the plate still distinguishes a phase-2 find"
    );
}

/// §7.4.4's provenance travels with the image.
#[test]
fn the_encoded_plate_stamps_its_version_and_identity() {
    let features = sample_features();
    let bytes = encoded(&features, opts(512, true));
    let chunks = png::text_chunks_of(&bytes).expect("our own PNG parses");
    let value = |key: &str| {
        chunks
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.clone())
            .unwrap_or_default()
    };
    assert_eq!(value("exeviz:plate"), "tapestry");
    assert_eq!(value("exeviz:plate_version"), "2");
    assert_eq!(value("exeviz:fingerprint"), features.identity.fingerprint);
    assert!(
        !chunks.iter().any(|(key, _)| key == "exeviz:chords_capped"),
        "the chord cap is the mandala's (§7.2.5)"
    );
}
