//! Shared fixtures for the render-foundation tests — and the **probe
//! surface**, the stand-in plate this PR is verified with.
//!
//! No plate exists yet (PR 10 draws the tapestry, PR 11 the mandala), so the
//! foundation would otherwise be verified only in pieces. [`ProbePlate`] is a
//! real `Plate` implementation that exercises every piece at once: it resolves
//! a palette from the sketch, seeds two layers, draws swatches for both
//! 13-anchor sets, walks the entropy ramp, strokes cubic chords (tiny-skia's
//! cubic path, the one that reaches `libm` inside the dependency), jitters
//! radial hatch lines with indexed noise, sets the whole ASCII glyph table
//! plus rotated text, and lays its content out against the furniture band.
//!
//! It is a **test fixture, not a plate**: it lives in `tests/`, it is never
//! compiled into the library, its `PLATE_VERSION` is 0, and no golden is cut
//! from it. `examples/surface_probe.rs` includes this file directly so the
//! cross-process determinism sweep renders exactly the same surface the tests
//! do.

// Each consumer uses a subset, and the module is private to whichever root
// includes it — so `dead_code` and `unreachable_pub` both fire on a shared
// support module by construction.
#![allow(dead_code, unreachable_pub)]

use exeviz_core::features::{
    Arch, BinaryFormat, ByteClass, ByteFeatures, CallEdge, CallTarget, ClassMapBuilder,
    CodeFeatures, CodeTexture, Container, DigramField, Discovery, DiscoveryProvenance,
    EntropyCurve, Export, Features, FingerprintKind, Function, Identity, Import, InputInfo,
    OpClass, RelocDensity, Section, SectionKind, SeedKind, StringSample, TrigramCloud, ValueCurve,
    ANALYSIS_VERSION, FEATURES_FORMAT_VERSION, NORMALIZATION_VERSION, PERM_R, PERM_W, PERM_X,
    TOOL_VERSION,
};
use exeviz_render::canvas::{
    annular_sector_path, arc_points, polar, polyline_path, radians, ring_path, Canvas, Layout,
    Point, TAU,
};
use exeviz_render::font;
use exeviz_render::palette::{Palette, SECTION_KINDS};
use exeviz_render::plate::{
    CostClass, FurnitureMode, Plate, RenderError, RenderOpts, RenderOutput, Tier,
};
use exeviz_render::png::{self, PngMetadata};
use exeviz_render::seed::{PlateSeeds, SketchParams, LAYER_JITTER, LAYER_LAYOUT};
use rand_chacha::rand_core::Rng;
use tiny_skia::{Pixmap, Transform};

/// Size of the synthetic "file" the rich sample's byte tier is derived from.
pub const SAMPLE_FILE_SIZE: u64 = 4_096;

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

/// A deterministic 4 KiB byte string with the regional structure a small ELF
/// has: header, code, rodata, data, padding.
fn synthetic_file() -> Vec<u8> {
    let mut bytes = Vec::with_capacity(SAMPLE_FILE_SIZE as usize);
    bytes.extend_from_slice(b"\x7fELF\x02\x01\x01\x00");
    while bytes.len() < 512 {
        let index = bytes.len() as u8;
        bytes.push(index.wrapping_mul(11).wrapping_add(3));
    }
    let code_unit: [u8; 16] = [
        0xf3, 0x0f, 0x1e, 0xfa, 0x55, 0x48, 0x89, 0xe5, 0x48, 0x83, 0xec, 0x20, 0x8b, 0x45, 0xfc,
        0xc3,
    ];
    while bytes.len() < 1_536 {
        let step = (bytes.len() / 16) as u8;
        for (offset, byte) in code_unit.iter().enumerate() {
            bytes.push(byte.wrapping_add(u8::from(offset == 13) * step));
        }
    }
    let pool = b"exeviz renders deterministic portraits of executables; ";
    while bytes.len() < 2_048 {
        let index = bytes.len() - 1_536;
        bytes.push(pool[index % pool.len()]);
    }
    while bytes.len() < 3_072 {
        let index = bytes.len() as u16;
        bytes.push((index.wrapping_mul(37) >> 3) as u8);
    }
    bytes.resize(4_032, 0);
    bytes.resize(SAMPLE_FILE_SIZE as usize, 0xCC);
    bytes
}

fn digram_of(bytes: &[u8]) -> DigramField {
    let mut counts = [0_u32; 65_536];
    for pair in bytes.windows(2) {
        counts[DigramField::cell_index(pair[0], pair[1])] += 1;
    }
    DigramField::from_counts(&counts)
}

/// §3.4.1's byte-value curve over `bytes`, through the schema's own
/// test-support constructor, so this sample and the analysis pipeline agree
/// about the window walk by construction.
pub(crate) fn value_curve_of(bytes: &[u8]) -> ValueCurve {
    ValueCurve::for_bytes(bytes)
}

/// A value curve with the right window geometry and **no signal in it**: every
/// window carries the same mean and a zero deviation.
///
/// The control for §7.3.6's band — a plate that draws the same picture with
/// this curve as with the real one is not reading the field.
pub(crate) fn flat_value_curve(file_size: u64) -> ValueCurve {
    let bytes = vec![0x80_u8; usize::try_from(file_size).unwrap_or(0)];
    ValueCurve::for_bytes(&bytes)
}

fn trigram_of(bytes: &[u8]) -> TrigramCloud {
    let stride = TrigramCloud::stride_for(bytes.len() as u64);
    let points: Vec<[u8; 3]> = (0..bytes.len().saturating_sub(2))
        .step_by(stride as usize)
        .map(|offset| [bytes[offset], bytes[offset + 1], bytes[offset + 2]])
        .collect();
    TrigramCloud::from_points(stride, &points)
}

fn opclass_mix(dominant: OpClass) -> String {
    let mut mix = [1_u32; 16];
    mix[dominant.index()] = 64;
    Function::encode_opclass_mix(&mix)
}

fn function(
    index: u32,
    entry_va: u64,
    name: &str,
    hash_byte: u8,
    dominant: OpClass,
    phase1: bool,
) -> Function {
    let cfg_edges = 9;
    let basic_blocks = 7;
    Function {
        index,
        entry_va,
        ranges: vec![(entry_va, 96), (entry_va + 160, 48)],
        claimed_len: 144,
        name: Some(name.to_owned()),
        discovery: if phase1 {
            Discovery::Symbol
        } else {
            Discovery::PrologueScan
        },
        fingerprint_member: phase1,
        norm_hash: format!("{hash_byte:02x}").repeat(16),
        instr_count: 42,
        basic_blocks,
        cfg_edges,
        cyclomatic: Function::cyclomatic_for(cfg_edges, basic_blocks),
        loop_depth_max: 1,
        branch_count: 4,
        opclass_mix_b64: opclass_mix(dominant),
        len_hist: [3, 6, 9, 7, 5, 4, 3, 2, 1, 1, 1, 0, 0, 0, 0],
        callees_out: 0,
        callers_in: 0,
    }
}

#[allow(clippy::too_many_arguments)]
fn section(
    index: u32,
    name: &str,
    kind: SectionKind,
    va: u64,
    vsize: u64,
    file_off: u64,
    file_size: u64,
    perms: u8,
    class: ByteClass,
    entropy: &EntropyCurve,
) -> Section {
    let mut class_tally = [0_u64; 13];
    class_tally[class.index()] = file_size;
    Section {
        index,
        name: name.to_owned(),
        kind,
        va,
        vsize,
        file_off,
        file_size,
        perms,
        entropy_q: entropy
            .mean_q(SAMPLE_FILE_SIZE, file_off, file_off + file_size)
            .unwrap_or(0),
        class_tally,
    }
}

/// A finalized, `verify`-clean sidecar for a small synthetic ELF64: four
/// sections, two functions (one phase-2), three imports, a real byte tier.
#[must_use]
pub fn sample_features() -> Features {
    let file = synthetic_file();
    let entropy = EntropyCurve {
        window: EntropyCurve::window_size_for(SAMPLE_FILE_SIZE),
        values_q: (0..EntropyCurve::window_count_for(SAMPLE_FILE_SIZE))
            .map(|window| {
                // A plausible curve: low in the header, high in the middle,
                // collapsing over the tail padding.
                let position = window as i64 - 8;
                let value = 3_400 - position * position * 40;
                value.clamp(64, 4_096) as u16
            })
            .collect(),
    };

    let mut class_map = ClassMapBuilder::new();
    class_map.push(ByteClass::Header, 512);
    class_map.push(ByteClass::Code, 896);
    class_map.push(ByteClass::CodeUnclaimed, 128);
    class_map.push(ByteClass::AsciiString, 512);
    class_map.push(ByteClass::Data, 1_024);
    class_map.push(ByteClass::HighEntropy, 960);
    class_map.push(ByteClass::ZeroRun, 32);
    class_map.push(ByteClass::PadRun, 32);

    let mut features = Features {
        format_version: FEATURES_FORMAT_VERSION,
        analysis_version: ANALYSIS_VERSION,
        tool_version: TOOL_VERSION.to_owned(),
        input: InputInfo {
            filename: "specimen-ελληνικά.elf".to_owned(),
            file_size: SAMPLE_FILE_SIZE,
            file_blake3: "9c4e".repeat(16),
            format: BinaryFormat::Elf64,
            arch: Arch::X86_64,
            little_endian: true,
            entry_va: 0x1040,
        },
        identity: Identity {
            kind: FingerprintKind::Semantic,
            fingerprint: "3b7d19f2".repeat(8),
            normalization_version: NORMALIZATION_VERSION,
            sketch: [
                0x9e37_79b9_7f4a_7c15,
                0x0000_0000_0000_0011,
                0xbf58_476d_1ce4_e5b9,
                0x94d0_49bb_1331_11eb,
                0x0123_4567_89ab_cdef,
                0xfedc_ba98_7654_3210,
                0x5555_5555_5555_5555,
                0xaaaa_aaaa_aaaa_aaab,
            ],
            discovery: DiscoveryProvenance {
                canonical_function_count: 1,
                canonical_code_bytes: 144,
                phase2_function_count: 1,
                seeds_used: vec![SeedKind::Entry, SeedKind::Symbol],
                prologue_scan_enabled: true,
                decode_budget_hit: false,
            },
        },
        container: Container {
            sections: vec![
                section(
                    0,
                    ".text",
                    SectionKind::Code,
                    0x1000,
                    1_024,
                    512,
                    1_024,
                    PERM_R | PERM_X,
                    ByteClass::Code,
                    &entropy,
                ),
                section(
                    1,
                    ".rodata",
                    SectionKind::Rodata,
                    0x2000,
                    512,
                    1_536,
                    512,
                    PERM_R,
                    ByteClass::AsciiString,
                    &entropy,
                ),
                section(
                    2,
                    ".data",
                    SectionKind::Data,
                    0x3000,
                    1_024,
                    2_048,
                    1_024,
                    PERM_R | PERM_W,
                    ByteClass::Data,
                    &entropy,
                ),
                section(
                    3,
                    ".bss",
                    SectionKind::Bss,
                    0x4000,
                    512,
                    3_072,
                    0,
                    PERM_R | PERM_W,
                    ByteClass::Data,
                    &entropy,
                ),
            ],
            segments: Vec::new(),
            imports: vec![
                Import {
                    index: 0,
                    library: "libc.so.6".to_owned(),
                    symbol: "printf".to_owned(),
                    call_count: 0,
                },
                Import {
                    index: 1,
                    library: "libc.so.6".to_owned(),
                    symbol: "__libc_start_main".to_owned(),
                    call_count: 0,
                },
                Import {
                    index: 2,
                    library: "libm.so.6".to_owned(),
                    symbol: "pow".to_owned(),
                    call_count: 0,
                },
            ],
            exports: vec![Export {
                name: "entry".to_owned(),
                va: 0x1040,
            }],
            relocs: RelocDensity::empty(),
            strings: StringSample::empty(),
        },
        bytes: ByteFeatures {
            entropy: entropy.clone(),
            value_curve: value_curve_of(&file),
            digram: digram_of(&file),
            trigram: trigram_of(&file),
            class_map: class_map.finish(),
        },
        code: CodeFeatures {
            functions: vec![
                function(0, 0x1040, "main", 0x5a, OpClass::Mov, true),
                function(1, 0x1200, "helper", 0xa5, OpClass::SimdInt, false),
            ],
            call_edges: vec![
                CallEdge {
                    from: 0,
                    to: CallTarget::Function(1),
                    count: 3,
                },
                CallEdge {
                    from: 0,
                    to: CallTarget::Import(0),
                    count: 7,
                },
            ],
            thunks: Vec::new(),
            texture: CodeTexture::empty(),
            opclass_totals: [4; 16],
        },
        warnings: Vec::new(),
        finalized: false,
    };
    features.finalize();
    features
}

/// The same sidecar with a different identity — a "related binary" whose
/// sketch lanes moved, which is what changes the coarse look (§5.5, §6.4).
#[must_use]
pub fn sample_features_with_identity(fingerprint: &str, sketch: [u64; 8]) -> Features {
    let mut features = sample_features();
    features.identity.fingerprint = fingerprint.to_owned();
    features.identity.sketch = sketch;
    features
}

/// A deliberately degenerate sidecar: empty file, empty class map, no
/// sections, no functions, an all-ones sketch, a hostile filename.
///
/// Built **without** `finalize()`, because `verify()` would reject it — that
/// is the point. A sidecar can be hand-edited (§9.1), and the render
/// foundation must degrade rather than panic on odd-but-parseable values.
#[must_use]
pub fn degenerate_features() -> Features {
    Features {
        format_version: FEATURES_FORMAT_VERSION,
        analysis_version: ANALYSIS_VERSION,
        tool_version: String::new(),
        input: InputInfo {
            filename: "\u{10FFFF}\u{0}\u{7f}".to_owned(),
            file_size: 0,
            file_blake3: String::new(),
            format: BinaryFormat::Raw,
            arch: Arch::Other(String::new()),
            little_endian: true,
            entry_va: u64::MAX,
        },
        identity: Identity {
            kind: FingerprintKind::ByteOnly,
            fingerprint: "00".repeat(32),
            normalization_version: 0,
            sketch: [u64::MAX; 8],
            discovery: DiscoveryProvenance::none(),
        },
        container: Container::empty(),
        bytes: ByteFeatures::empty(),
        code: CodeFeatures::empty(),
        warnings: Vec::new(),
        finalized: true,
    }
}

// ---------------------------------------------------------------------------
// The probe surface
// ---------------------------------------------------------------------------

/// The stand-in plate PR 9 is verified with. Not a v1 plate; see the module
/// docs.
#[derive(Debug, Clone, Copy, Default)]
pub struct ProbePlate;

impl Plate for ProbePlate {
    fn id(&self) -> &'static str {
        "probe"
    }

    fn version(&self) -> u32 {
        0
    }

    fn description(&self) -> &'static str {
        "render-foundation probe surface (PR 9 test fixture, not a v1 plate)"
    }

    /// `Tier::Bytes`: the probe draws palette swatches and text, and needs no
    /// code tier to do it.
    fn requires(&self) -> Tier {
        Tier::Bytes
    }

    /// `Band`, so the probe exercises the same content geometry the one
    /// shipping plate does.
    fn furniture_mode(&self) -> FurnitureMode {
        FurnitureMode::Band
    }

    fn cost(&self) -> CostClass {
        CostClass::Fast
    }

    fn render(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        let seeds = PlateSeeds::from_features(self.id(), features)?;
        let params = SketchParams::from_features(features);
        let palette = Palette::for_plate(features, &seeds);
        let layout = Layout::new(*opts);
        let mut canvas = Canvas::for_opts(*opts)?;

        canvas.fill(palette.background().to_color());

        let (origin, side) = layout.content_square();
        let unit = side / 64.0;

        // 1. Byte-class anchors: one swatch per §3.6 class.
        for (index, class) in ByteClass::ALL.into_iter().enumerate() {
            let x = origin.x + unit * (2.0 + index as f64 * 4.5);
            if let Some(rect) = tiny_skia::Rect::from_xywh(
                x as f32,
                (origin.y + unit * 2.0) as f32,
                (unit * 4.0) as f32,
                (unit * 4.0) as f32,
            ) {
                canvas.fill_rect(rect, palette.byte_class(class).to_color());
            }
        }

        // 2. SectionKind anchors: the independent second set (§7.4.2).
        for (index, kind) in SECTION_KINDS.into_iter().enumerate() {
            let x = origin.x + unit * (2.0 + index as f64 * 4.5);
            if let Some(rect) = tiny_skia::Rect::from_xywh(
                x as f32,
                (origin.y + unit * 7.0) as f32,
                (unit * 4.0) as f32,
                (unit * 4.0) as f32,
            ) {
                canvas.fill_rect(rect, palette.section_kind(kind).to_color());
            }
        }

        // 3. The entropy ramp, walked at 64 steps (§7.4.3).
        for step in 0..64_u16 {
            let entropy_q = step * 64;
            if let Some(rect) = tiny_skia::Rect::from_xywh(
                (origin.x + unit * f64::from(step)) as f32,
                (origin.y + unit * 12.0) as f32,
                unit as f32,
                (unit * 2.0) as f32,
            ) {
                canvas.fill_rect(rect, palette.entropy_color(entropy_q).to_color());
            }
        }

        // 4. Section-kind arcs and a jittered radial hatch — polar geometry
        //    through libm, with per-element noise indexed by identity (§6.3).
        let center = Point::new(origin.x + side / 2.0, origin.y + side * 0.62);
        let radius = side * 0.28;
        let jitter = seeds.noise(LAYER_JITTER);
        let sections = features.container.sections.len().max(1);
        for (index, kind) in SECTION_KINDS.into_iter().enumerate().take(sections.max(4)) {
            let start = radians(params.rotation_turns() * 360.0 + index as f64 * 40.0);
            let end = start + radians(34.0);
            if let Some(path) = annular_sector_path(center, radius * 0.86, radius, start, end) {
                canvas.fill_path(&path, palette.section_kind(kind).to_color_alpha(0.85));
            }
        }
        for span in 0..96_u64 {
            let angle = radians(params.rotation_turns() * 360.0) + TAU * span as f64 / 96.0;
            let wobble = jitter.amplitude(span, 0.04) * radius;
            let inner = polar(center, radius * 0.52 + wobble, angle);
            let outer = polar(center, radius * 0.80 - wobble, angle);
            if let Some(path) = polyline_path(&[inner, outer]) {
                canvas.stroke_path(
                    &path,
                    palette
                        .entropy_color((span * 42) as u16)
                        .to_color_alpha(0.7),
                    canvas.px(1.5),
                );
            }
        }

        // 5. Cubic chords across the hub — tiny-skia's cubic stroking is the
        //    dependency path that reaches libm (§2.3), so the probe must use
        //    it. Endpoints come from a ChaCha8 layer RNG drawn in a fixed
        //    order (§6.2).
        let mut rng = seeds.rng(LAYER_LAYOUT);
        let beta = params.chord_beta();
        let mut builder = tiny_skia::PathBuilder::new();
        for _ in 0..24 {
            let a = radians((rng.next_u64() % 3_600) as f64 / 10.0);
            let b = radians((rng.next_u64() % 3_600) as f64 / 10.0);
            let hub = radius * 0.50;
            let start = polar(center, hub, a);
            let end = polar(center, hub, b);
            let control = hub * (1.0 - beta);
            let c1 = polar(center, control, a);
            let c2 = polar(center, control, b);
            let (sx, sy) = start.to_f32();
            let (c1x, c1y) = c1.to_f32();
            let (c2x, c2y) = c2.to_f32();
            let (ex, ey) = end.to_f32();
            builder.move_to(sx, sy);
            builder.cubic_to(c1x, c1y, c2x, c2y, ex, ey);
        }
        if let Some(path) = builder.finish() {
            canvas.stroke_path(&path, palette.accent().to_color_alpha(0.35), canvas.px(1.2));
        }

        // 6. An arc-flattened ring in the accent color — a *closed* shape, so
        //    it goes through `ring_path` and joins where it meets its own start
        //    instead of capping twice (PR 14b's survey found this one here).
        //    `polar(c, r, TAU)` misses `polar(c, r, 0)` by about 1e-14 px
        //    because `libm::sin(TAU)` is `-2.4e-16`, so the last point is
        //    snapped to the first before the helper's closure check sees it.
        let mut ring = arc_points(center, radius * 1.04, 0.0, TAU);
        let first = ring.first().copied();
        if let (Some(first), Some(last)) = (first, ring.last_mut()) {
            *last = first;
        }
        if let Some(path) = ring_path(&ring) {
            canvas.stroke_path(&path, palette.accent().to_color_alpha(0.6), canvas.px(1.0));
        }

        // 7. Text: the whole glyph table, provenance lines, a truncated label,
        //    and one rotated line (Transform::from_rotate, §2.3's other libm
        //    path inside tiny-skia).
        let cap = canvas.px(15.0);
        let ink = palette.accent().to_color();
        let mut baseline = origin.y + side * 0.90;
        for line in [
            " !\"#$%&'()*+,-./0123456789:;<=>?@".to_owned(),
            "ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`".to_owned(),
            "abcdefghijklmnopqrstuvwxyz{|}~".to_owned(),
            png::transliterate_latin1(&features.input.filename),
            format!(
                "{} {} av{} nv{}",
                palette.family().name(),
                &features.identity.fingerprint[..16.min(features.identity.fingerprint.len())],
                features.analysis_version,
                features.identity.normalization_version
            ),
            font::middle_truncate("libc.so.6!__libc_start_main", 18),
        ] {
            if let Some(path) = font::text_path(&line, Point::new(origin.x + unit, baseline), cap) {
                canvas.stroke_path(&path, ink, font::stroke_width_px(cap));
            }
            baseline += cap * 1.5;
        }
        if let Some(path) = font::text_path_transformed(
            "rotated label",
            Point::new(center.x, center.y),
            cap,
            Transform::from_rotate_at(37.0, center.x as f32, center.y as f32),
        ) {
            canvas.stroke_path(&path, ink, font::stroke_width_px(cap));
        }

        // 8. The furniture band's geometry (its contents are PR 12).
        if let Some(band) = layout.band_rect() {
            canvas.fill_rect(band, palette.background().shift_lightness(0.04).to_color());
            let rule_y = layout.band_top().unwrap_or_default();
            if let Some(path) =
                polyline_path(&[Point::new(0.0, rule_y), Point::new(layout.size(), rule_y)])
            {
                canvas.stroke_path(&path, palette.accent().to_color_alpha(0.8), canvas.px(2.0));
            }
        }

        // The probe binds no §12.3 cap — it is not a plate and has no row in
        // that table — so it takes the one-token common case ten of the twelve
        // plates will take.
        Ok(canvas.into_pixmap().into())
    }

    /// The probe's ground (§11.11.5): the background and the furniture band,
    /// with all seven drawn steps left out.
    ///
    /// The probe is not registered and freezes no flatness pair, so nothing
    /// measures this; it exists because [`Plate::ground`] is a required method
    /// with no default, which is exactly the property that makes the twelfth
    /// plate unable to forget its own control.
    fn ground(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        let seeds = PlateSeeds::from_features(self.id(), features)?;
        let palette = Palette::for_plate(features, &seeds);
        let layout = Layout::new(*opts);
        let mut canvas = Canvas::for_opts(*opts)?;

        canvas.fill(palette.background().to_color());
        if let Some(band) = layout.band_rect() {
            canvas.fill_rect(band, palette.background().shift_lightness(0.04).to_color());
            let rule_y = layout.band_top().unwrap_or_default();
            if let Some(path) =
                polyline_path(&[Point::new(0.0, rule_y), Point::new(layout.size(), rule_y)])
            {
                canvas.stroke_path(&path, palette.accent().to_color_alpha(0.8), canvas.px(2.0));
            }
        }
        Ok(canvas.into_pixmap().into())
    }
}

/// Render the probe surface.
#[must_use]
pub fn probe_pixmap(features: &Features, opts: RenderOpts) -> Pixmap {
    ProbePlate
        .render(features, &opts)
        .expect("the probe surface renders")
        .into_pixmap()
}

/// Render the probe surface and encode it, provenance chunks and all.
#[must_use]
pub fn probe_png(features: &Features, opts: RenderOpts) -> Vec<u8> {
    let rendered = ProbePlate
        .render(features, &opts)
        .expect("the probe surface renders");
    let metadata = PngMetadata::new(features, &ProbePlate, &rendered.caps);
    png::encode(&rendered.pixmap, &metadata).expect("the probe surface encodes")
}

/// The BLAKE3 of an encoded probe surface — what the cross-process sweep
/// compares.
#[must_use]
pub fn probe_hash(features: &Features, opts: RenderOpts) -> String {
    blake3::hash(&probe_png(features, opts))
        .to_hex()
        .to_string()
}
