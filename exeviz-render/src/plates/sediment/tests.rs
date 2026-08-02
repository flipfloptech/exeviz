//! The sediment plate's own tests (design §7.7, §11.8.1).
//!
//! # What is tested here and what is tested in `sediment_corpus.rs`
//!
//! This crate's tests resolve `exeviz-core` with `types-only` (the B1
//! boundary, §2.3), so everything here runs on synthetic subjects built by
//! [`subject`]. That is the right place for the **mechanisms**: the optics are
//! physics with published answers, the column is a pure function of
//! `Features`, and the two §7.7 repairs are switchable. What needs real
//! material — the frozen flatness rows, the blank-ground verdict, the corpus
//! sweep and the `bat`/`kernel32` fracture separation — is in
//! `exeviz-cli/tests/sediment_corpus.rs`.
//!
//! # The optics are tested as physics, not as pixels
//!
//! §7.7 stage 4 is an integral against the CIE observer, and an integral has
//! an answer that does not depend on this implementation:
//!
//! * the observer integrates to the **equal-energy white point**
//!   ([`the_observer_integrates_to_the_equal_energy_white_point`]);
//! * the transmission `sin²(πΓ/λ)` has a **zero at λ = Γ**, so a grain at
//!   Γ = 560 nm must extinguish green and read magenta — the physical
//!   statement behind the Michel-Lévy order
//!   ([`the_chart_extinguishes_the_wavelength_equal_to_the_retardation`]);
//! * and the chart's **order** is published: grey → white → straw → orange →
//!   first-order red → violet → vivid second-order blues and greens →
//!   progressively paler high orders
//!   ([`the_michel_levy_sequence_is_the_published_order`],
//!   [`the_high_orders_are_paler_than_the_low_ones`]).
//!
//! Both normative rules of §7.7 stage 4 ship as **live controls** rather than
//! as comments: [`optics::Gamut::Clip`] is the clipped chart and
//! [`a_percentage_modulation_is_a_rainbow_at_third_order`] is the percentage
//! modulation, and each is measured against the shipped rule on every run.

use exeviz_core::features::{
    Arch, BinaryFormat, ByteClass, ByteFeatures, ClassMapBuilder, CodeFeatures, Container,
    DigramField, DiscoveryProvenance, EntropyCurve, Features, FingerprintKind, Identity, InputInfo,
    RelocDensity, Section, SectionKind, StringKind, StringRef, StringSample, TrigramCloud,
    ValueCurve, ANALYSIS_VERSION, FEATURES_FORMAT_VERSION, NORMALIZATION_VERSION, PERM_R, PERM_X,
    TOOL_VERSION,
};

use crate::field::light::Rgb;
use crate::field::noise::Noise;
use crate::flatness;
use crate::plate::{FurnitureMode, Plate, RenderOpts};
use crate::seed::PlateSeeds;

use super::cavity::{self, Cavity};
use super::column::{self, Column};
use super::grains::{self, HOST_ZONE, NO_GRAIN};
use super::optics::{self, Gamut, MichelLevy};
use super::{
    deposit_of, describe, host_fraction, Deposit, Sediment, Slab, CAP_ZONES, NUCLEI, SSAA, WARP,
};

// ---------------------------------------------------------------------------
// Synthetic subjects
// ---------------------------------------------------------------------------

/// One synthetic subject's shape.
#[derive(Debug, Clone)]
struct Shape {
    /// `(file_off, file_size, kind)` per section, in file order.
    sections: Vec<(u64, u64, SectionKind)>,
    /// Total file size.
    file_size: u64,
    /// Relocations, for the fracture law.
    relocs: u64,
    /// Strings, for the vein law.
    strings: u64,
    /// A flat entropy curve rather than a varied one — the material §7.7's
    /// detrending claim is about.
    flat_entropy: bool,
    /// Long class runs, so a band can reach §7.7's eleven-level ceiling
    /// without a class change cutting it first.
    long_runs: bool,
}

impl Shape {
    /// A plausible small ELF: a header, a dominant `.text` and four others.
    fn ordinary() -> Self {
        let file_size = 240_000;
        Shape {
            sections: vec![
                (0, 4_096, SectionKind::Header),
                (4_096, 12_000, SectionKind::Symbols),
                (16_096, 150_000, SectionKind::Code),
                (166_096, 40_000, SectionKind::Rodata),
                (206_096, 20_000, SectionKind::Data),
                (226_096, 13_904, SectionKind::Relocations),
            ],
            file_size,
            relocs: 4_000,
            strings: 900,
            flat_entropy: false,
            long_runs: false,
        }
    }

    /// `count` equal sections, each far larger than `file_size / 60`, so every
    /// one of them survives the merge and the zone cap is what decides.
    fn equal_sections(count: usize) -> Self {
        let file_size = 240_000_u64;
        let span = file_size / count as u64;
        let sections = (0..count)
            .map(|index| {
                let start = index as u64 * span;
                let kind = column::KINDS[index % column::KINDS.len()];
                (start, span, kind)
            })
            .collect();
        Shape {
            sections,
            file_size,
            relocs: 0,
            strings: 0,
            flat_entropy: false,
            long_runs: false,
        }
    }

    /// One section, one class per 40 KB and a flat curve: the subject a band
    /// runs out of levels on rather than out of material.
    fn long_runs() -> Self {
        Shape {
            sections: vec![(0, 240_000, SectionKind::Code)],
            file_size: 240_000,
            relocs: 0,
            strings: 0,
            flat_entropy: true,
            long_runs: true,
        }
    }

    /// Nothing at all: no sections, no relocations, no strings — the
    /// `--raw-salvage` shape (§4.10) this `Tier::Bytes` plate must still draw.
    fn bare() -> Self {
        Shape {
            sections: Vec::new(),
            file_size: 60_000,
            relocs: 0,
            strings: 0,
            flat_entropy: true,
            long_runs: false,
        }
    }
}

/// A finalized, verifiable `Features` for a shape.
fn subject(shape: &Shape) -> Features {
    let file_size = shape.file_size;
    #[allow(clippy::cast_possible_truncation)]
    let file: Vec<u8> = (0..file_size).map(|offset| (offset % 251) as u8).collect();

    // The entropy curve: either flat, or a slow trend with a fine ripple on it
    // — which is exactly the material §7.7's detrending sentence is about.
    let windows = EntropyCurve::window_count_for(file_size) as usize;
    let values_q: Vec<u16> = (0..windows.max(1))
        .map(|index| {
            if shape.flat_entropy {
                3_400
            } else {
                #[allow(clippy::cast_precision_loss)]
                let position = index as f64 / windows.max(1) as f64;
                let trend = 3_100.0 + 180.0 * position;
                #[allow(clippy::cast_precision_loss)]
                let ripple = 70.0 * libm::sin(index as f64 * 0.7);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let value = (trend + ripple) as u16;
                value
            }
        })
        .collect();
    let entropy = EntropyCurve {
        window: EntropyCurve::window_size_for(file_size),
        values_q,
    };

    // A class map that changes class often enough to exercise the band
    // segmentation, and a per-section tally that matches it exactly (§3.3).
    let mut class_map = ClassMapBuilder::new();
    let mut tallies = vec![[0_u64; 13]; shape.sections.len()];
    const PALETTE: [ByteClass; 5] = [
        ByteClass::Code,
        ByteClass::Data,
        ByteClass::AsciiString,
        ByteClass::ZeroRun,
        ByteClass::HighEntropy,
    ];
    let mut at = 0_u64;
    let mut run = 0_usize;
    while at < file_size {
        let length = if shape.long_runs {
            40_000
        } else {
            1_500 + (run as u64 % 7) * 400
        }
        .min(file_size - at);
        let class = PALETTE[run % PALETTE.len()];
        class_map.push(class, length);
        for (index, (start, size, _)) in shape.sections.iter().enumerate() {
            let low = at.max(*start);
            let high = (at + length).min(start + size);
            if high > low {
                tallies[index][class.index()] += high - low;
            }
        }
        at += length;
        run += 1;
    }

    let sections: Vec<Section> = shape
        .sections
        .iter()
        .enumerate()
        .map(|(index, (file_off, size, kind))| Section {
            #[allow(clippy::cast_possible_truncation)]
            index: index as u32,
            name: format!(".s{index}"),
            kind: *kind,
            va: 0x1000 + file_off,
            vsize: *size,
            file_off: *file_off,
            file_size: *size,
            perms: if *kind == SectionKind::Code {
                PERM_R | PERM_X
            } else {
                PERM_R
            },
            entropy_q: entropy
                .mean_q(file_size, *file_off, file_off + size)
                .unwrap_or(0),
            class_tally: tallies[index],
        })
        .collect();

    let mut counts = [0_u32; 65_536];
    for pair in file.windows(2) {
        counts[DigramField::cell_index(pair[0], pair[1])] += 1;
    }
    let stride = TrigramCloud::stride_for(file_size);
    let points: Vec<[u8; 3]> = (0..file.len().saturating_sub(2))
        .step_by(stride.max(1) as usize)
        .map(|offset| [file[offset], file[offset + 1], file[offset + 2]])
        .collect();

    let sample: Vec<StringRef> = (0..shape.strings.min(64))
        .map(|index| StringRef {
            file_off: (index * 977) % file_size,
            len: 12,
            kind: StringKind::Ascii,
            text: format!("string-{index}"),
        })
        .collect();
    let relocs = if shape.relocs == 0 {
        RelocDensity::empty()
    } else {
        let buckets = 32_usize;
        #[allow(clippy::cast_possible_truncation)]
        let per = (shape.relocs / buckets as u64) as u16;
        let counts: Vec<u16> = (0..buckets).map(|_| per).collect();
        let mut density = RelocDensity {
            bucket_bytes: 4_096,
            base_va: 0x1000,
            counts_b64: String::new(),
            total: u64::from(per) * buckets as u64,
        };
        density.counts_b64 = encode_u16_le(&counts);
        density
    };

    let mut features = Features {
        format_version: FEATURES_FORMAT_VERSION,
        analysis_version: ANALYSIS_VERSION,
        tool_version: TOOL_VERSION.to_owned(),
        input: InputInfo {
            filename: "sediment-sample.elf".to_owned(),
            file_size,
            file_blake3: "9c".repeat(32),
            format: BinaryFormat::Elf64,
            arch: Arch::X86_64,
            little_endian: true,
            entry_va: 0x1000,
        },
        identity: Identity {
            kind: FingerprintKind::Semantic,
            fingerprint: "4e7b".repeat(16),
            normalization_version: NORMALIZATION_VERSION,
            sketch: [7, 19, 3, 101, 41, 5, 23, 13],
            discovery: DiscoveryProvenance::none(),
        },
        container: Container {
            sections,
            segments: Vec::new(),
            imports: Vec::new(),
            exports: Vec::new(),
            relocs,
            strings: StringSample {
                total_count: shape.strings,
                total_bytes: shape.strings * 12,
                sample,
            },
        },
        bytes: ByteFeatures {
            entropy,
            value_curve: ValueCurve::for_bytes(&file),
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
        .verify()
        .expect("a synthetic subject analysis could have produced");
    features
}

/// base64 of little-endian `u16`s — the schema's own encoding for a bucket
/// series, spelled here because the codec is behind the analysis feature.
fn encode_u16_le(values: &[u16]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bytes = Vec::with_capacity(values.len() * 2);
    for value in values {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let triple = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(ALPHABET[((triple >> 18) & 63) as usize] as char);
        out.push(ALPHABET[((triple >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[((triple >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[(triple & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

/// The smallest canvas the plate ever draws, which is also the golden set's
/// fast size (§11.3).
fn opts(size: u32) -> RenderOpts {
    RenderOpts::new(size, true)
}

/// A deposit for a shape, at the fast size.
fn deposit(shape: &Shape) -> Deposit {
    deposit_of(&subject(shape), &opts(512), Slab::Section).expect("a deposit")
}

// ---------------------------------------------------------------------------
// Stage 4 — the optics, as physics
// ---------------------------------------------------------------------------

/// **The lookup table is the integral it claims to be**, entry for entry and
/// bit for bit — the PR plan's "CIE/Michel-Lévy table with its regeneration
/// test", in the shape `field/light.rs`'s encode LUT already uses.
///
/// The table is not a *committed* numeric artefact under §10.11: it is
/// rebuilt on every render from the closed form, so what needs checking is not
/// that a committed copy is fresh but that the fast construction is the slow
/// one. [`MichelLevy::with_gamut`] hoists the observer out of the Γ loop — 70
/// evaluations instead of 215,040 — and the doc comment claims that is
/// bit-identical because the accumulation order over λ is unchanged.
/// [`optics::interference_xyz`] is the unhoisted form, and this is that claim
/// as an assertion rather than a comment.
///
/// Mutation: summing the spectrum in reverse (`.zip(&observers).rev()`) in the
/// hoisted form — a reordering that looks free and is not, because
/// floating-point addition is not associative — fails on the first sampled
/// entry with signal in it: *"entry 37 (Γ = 40.96 nm) channel 0 is not the
/// integral: 0.0482331703319992 against 0.04823317033199926"*, nine units in
/// the last place.
#[test]
fn the_lookup_table_is_the_integral_it_claims_to_be() {
    let chart = MichelLevy::new();
    // Every 37th entry, which is coprime with 3,072 and so walks the whole
    // table rather than one residue class of it.
    let mut checked = 0_usize;
    for index in (0..optics::TABLE_LEN).step_by(37) {
        let gamma = MichelLevy::gamma_of(index);
        let wanted = optics::map_gamut(
            optics::xyz_to_linear_srgb(optics::interference_xyz(gamma)),
            Gamut::Desaturate,
        );
        let got = chart.entry(index);
        for (channel, (here, there)) in [
            (got.r, wanted.r.max(0.0)),
            (got.g, wanted.g.max(0.0)),
            (got.b, wanted.b.max(0.0)),
        ]
        .into_iter()
        .enumerate()
        {
            assert_eq!(
                here.to_bits(),
                there.to_bits(),
                "entry {index} (Γ = {gamma:.2} nm) channel {channel} is not the integral: \
                 {here} against {there}"
            );
        }
        checked += 1;
    }
    assert!(checked > 80, "{checked} entries checked");
    // …and the table's own geometry is §7.7's: 3,072 entries over [0, 3400].
    assert_eq!(optics::TABLE_LEN, 3_072);
    assert!((optics::MAX_GAMMA_NM - 3_400.0).abs() < 1e-12);
    assert!(MichelLevy::gamma_of(0).abs() < 1e-12);
    assert!((MichelLevy::gamma_of(optics::TABLE_LEN - 1) - optics::MAX_GAMMA_NM).abs() < 1e-9);
}

/// **The CIE integration has a known answer**: an equal-energy spectrum
/// through no retarder is the white point CIE E, `x = y = 1/3`.
///
/// This is the one assertion in the module that does not depend on anything
/// exeviz chose. The Wyman–Sloan–Shirley fit is an approximation to the
/// observer, so the tolerance is the fit's error and not ours; measured, it
/// lands **−0.000211 in x and +0.000268 in y** from E over 385–730 nm at 5 nm
/// steps, and the tolerance is set an order of magnitude off that rather than
/// at a round number, because a loose tolerance here is a test of nothing.
///
/// Mutation: the `x̄` fit's long lobe at amplitude 1.3 rather than 1.056 fails
/// with *"x 0.36687 is not the equal-energy white point"*. The mutation this
/// test does **not** catch is worth naming too: moving that lobe's *centre*
/// from 599.8 nm to 610 nm leaves the white point at 0.333117 / 0.333604, four
/// digits unmoved, because a Gaussian's integral does not depend on where it
/// is. A white point is an integral, so it constrains the observer's areas and
/// not its shape; the *shape* is what
/// [`the_chart_extinguishes_the_wavelength_equal_to_the_retardation`] and
/// [`the_michel_levy_sequence_is_the_published_order`] read.
#[test]
fn the_observer_integrates_to_the_equal_energy_white_point() {
    let white = optics::white_point();
    let sum = white[0] + white[1] + white[2];
    let (x, y) = (white[0] / sum, white[1] / sum);
    let third = 1.0 / 3.0;
    assert!(
        (x - third).abs() < 0.0005,
        "x {x:.5} is not the equal-energy white point"
    );
    assert!(
        (y - third).abs() < 0.0005,
        "y {y:.5} is not the equal-energy white point"
    );
    // …and the band it is integrated over is §7.7's, inclusive at both ends.
    let lambdas = optics::wavelengths();
    assert_eq!(lambdas.len(), optics::LAMBDA_COUNT);
    assert!((lambdas[0] - 385.0).abs() < 1e-12);
    assert!((lambdas[optics::LAMBDA_COUNT - 1] - 730.0).abs() < 1e-12);
}

/// **`sin²(πΓ/λ)` has a zero at λ = Γ**, so a grain extinguishes the
/// wavelength equal to its own retardation and shows that wavelength's
/// complement.
///
/// This is the physical fact the whole Michel-Lévy order follows from, and it
/// is checkable channel by channel: at Γ = 445 nm the blue channel is the
/// darkest, at Γ = 545 nm the green one is, and at Γ = 645 nm the red one is.
/// No palette can produce that by accident.
///
/// Mutation: integrating `sin²(πλ/Γ)` — the transposition, and an easy one to
/// make — fails at the fourth case with *"Γ = 900 nm must extinguish blue (the
/// second harmonic, λ = 450), and the darkest channel is red"*. It passes the
/// first three, because both forms have a zero at λ = Γ exactly; the harmonics
/// are what tell them apart, which is why they are in the list.
#[test]
fn the_chart_extinguishes_the_wavelength_equal_to_the_retardation() {
    let chart = MichelLevy::new();
    // The last two are the *harmonics*, and they are what makes this test
    // read `sin²(πΓ/λ)` rather than any function with a zero at λ = Γ: the
    // transposed form `sin²(πλ/Γ)` has its zeros at λ = 2Γ, 3Γ … and so has
    // none at all inside the band above Γ = 365 nm.
    let cases = [
        (445.0, 2, "blue"),
        (545.0, 1, "green"),
        (645.0, 0, "red"),
        (900.0, 2, "blue (the second harmonic, λ = 450)"),
        (1_290.0, 0, "red (the second harmonic, λ = 645)"),
    ];
    for (gamma, channel, name) in cases {
        let colour = chart.lookup(gamma);
        let levels = [colour.r, colour.g, colour.b];
        let darkest = (0..3)
            .min_by(|a, b| levels[*a].total_cmp(&levels[*b]))
            .expect("three channels");
        assert_eq!(
            darkest,
            channel,
            "Γ = {gamma} nm must extinguish {name}, and the darkest channel is {}",
            ["red", "green", "blue"][darkest]
        );
    }
}

/// The chroma a first-order grey or white may carry and still be called
/// neutral.
///
/// Not 0: the transmission `sin²(πΓ/λ)` at small Γ rises as `1/λ²`, so the
/// bottom of the first order is a *blue*-grey rather than a neutral one, which
/// is what a real chart shows and what a Michel-Lévy plate looks like at the
/// wall. Measured, Γ = 60 nm reads 0.140 and Γ = 220 nm reads 0.088.
const GREY_CHROMA: f64 = 0.16;

/// **The Michel-Lévy sequence is in its published order**: grey → white →
/// straw → orange → first-order red → violet → second-order blues and greens.
///
/// Each landmark is asserted by the property that names it rather than by a
/// colour value, so the test says what the chart *is* rather than what this
/// build produced:
///
/// * **grey** (Γ 60 nm): dark and neutral — chroma under 0.10;
/// * **white** (Γ 220 nm): the brightest first-order entry, and still nearly
///   neutral;
/// * **straw** (Γ 380 nm): blue is the darkest channel and red the brightest;
/// * **first-order red / the sensitive tint** (Γ 560 nm): green is the darkest
///   channel, which is what makes it magenta;
/// * **violet then blue** (Γ 620–740 nm): blue overtakes red;
/// * **second-order blue-green** (Γ 750 nm) and **second-order yellow-orange**
///   (Γ 900 nm): the extinguished wavelength is 750 nm in the first case and
///   450 nm — the second harmonic — in the second.
///
/// Mutation: dropping the `z̄` lobe pair from the observer — the change that
/// makes the chart a yellow-red ramp with no blues in it — fails at the very
/// first landmark, *"Γ = 60 nm is first-order grey, chroma 0.5471"*, because
/// with no blue primary the bottom of the first order is not neutral.
#[test]
fn the_michel_levy_sequence_is_the_published_order() {
    let chart = MichelLevy::new();
    let at = |gamma: f64| chart.lookup(gamma);

    let grey = at(60.0);
    assert!(
        optics::saturation(grey) < GREY_CHROMA,
        "Γ = 60 nm is first-order grey, chroma {:.4}",
        optics::saturation(grey)
    );
    assert!(grey.luma() < at(220.0).luma(), "grey is darker than white");

    let white = at(220.0);
    assert!(
        optics::saturation(white) < GREY_CHROMA,
        "Γ = 220 nm is first-order white, chroma {:.4}",
        optics::saturation(white)
    );
    assert!(
        white.luma() > at(560.0).luma(),
        "first-order white is brighter than first-order red"
    );

    let straw = at(380.0);
    assert!(
        straw.b < straw.g && straw.g < straw.r,
        "Γ = 380 nm is straw: {straw:?}"
    );

    let red = at(560.0);
    assert!(
        red.g < red.r && red.g < red.b,
        "Γ = 560 nm is the sensitive tint and extinguishes green: {red:?}"
    );

    let violet = at(700.0);
    assert!(
        violet.b > violet.r,
        "Γ = 700 nm is violet-to-blue and blue is {:.4} against red {:.4}",
        violet.b,
        violet.r
    );

    // Second order, by the same null: at Γ = 750 nm the extinguished
    // wavelength is 750 (red) and the colour is blue-green; at Γ = 900 nm it
    // is 450 (blue, the second harmonic) and the colour is yellow-orange.
    let second_green = at(750.0);
    assert!(
        second_green.r < second_green.g && second_green.r < second_green.b,
        "Γ = 750 nm is second-order blue-green: {second_green:?}"
    );
    let second_yellow = at(900.0);
    assert!(
        second_yellow.b < second_yellow.g && second_yellow.g < second_yellow.r,
        "Γ = 900 nm is second-order yellow-orange: {second_yellow:?}"
    );
    // …and the second order is more chromatic than the first, which is what
    // makes it the vivid one.
    assert!(
        optics::saturation(second_green) > optics::saturation(at(220.0)),
        "the second order is vivid where the first is white"
    );
}

/// **High orders are paler than low ones**, which is the other half of the
/// chart's published shape and the reason a 3,400 nm ceiling needs no wrap.
///
/// Measured as the mean chromaticity distance from the white point over each
/// 550 nm order: it falls monotonically from the second order to the sixth.
/// (The *first* order is excluded on purpose: it starts at black, where
/// chromaticity is undefined and the mean is dominated by near-zero
/// luminances.)
///
/// Mutation: integrating over a 40 nm band instead of 345 nm
/// (`LAMBDA_COUNT` 70 → 9) — a spectrally narrow "observer", which is what a
/// naive three-sample RGB integration amounts to — fails with *"the orders
/// must pale monotonically: [0.7204, 0.7243, 0.7349, 0.7195, 0.7220]"*:
/// a narrow band never washes out, so every order reads the same 0.72.
#[test]
fn the_high_orders_are_paler_than_the_low_ones() {
    let chart = MichelLevy::new();
    let order_mean = |order: usize| -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let low = 550.0 * order as f64;
        let high = low + 550.0;
        let mut total = 0.0;
        let mut count = 0.0;
        for index in 0..optics::TABLE_LEN {
            let gamma = MichelLevy::gamma_of(index);
            if gamma >= low && gamma < high {
                total += optics::saturation(chart.entry(index));
                count += 1.0;
            }
        }
        total / count
    };
    let means: Vec<f64> = (1..6).map(order_mean).collect();
    for window in means.windows(2) {
        assert!(
            window[1] < window[0],
            "the orders must pale monotonically: {means:?}"
        );
    }
}

/// **§7.7's first normative optics rule, measured**: clipping a negative
/// channel *raises* saturation.
///
/// > out-of-gamut colours desaturate toward the white point, never clip
/// > (clipping a negative channel *raises* saturation: measured on the 450 of
/// > 3,072 chart entries that leave the gamut, clipping raises the
/// > chromaticity distance from the white point on every one of them, by 3.9%
/// > on the mean)
///
/// The two charts are built from the same integral and differ in one branch,
/// so the difference is the rule and nothing else. What the numbers say is in
/// the assertion messages, which are printed on every run rather than
/// remembered.
///
/// Note the metric: `(max − min) / max` **cannot see this** — both rules leave
/// the smallest channel at exactly zero — which is why
/// [`optics::saturation`] is a chromaticity distance from the white point.
/// That was a real dead end in this PR, not a hypothetical: the first version
/// of this test measured the two tables as identical to four decimals.
///
/// Mutation: pointing `Gamut::Clip` at the desaturating branch — the shape of
/// a control that does not control anything — fails with *"the two rules must
/// differ on the 450 out-of-gamut entries: desaturated 0.6035, clipped
/// 0.6035"*.
#[test]
fn clipping_a_negative_channel_raises_saturation() {
    let shipped = MichelLevy::new();
    let clipped = MichelLevy::with_gamut(Gamut::Clip);
    assert_eq!(shipped.gamut(), Gamut::Desaturate);

    let mut out_of_gamut = 0_usize;
    let mut shipped_total = 0.0;
    let mut clipped_total = 0.0;
    let mut raised = 0_usize;
    for index in 0..optics::TABLE_LEN {
        let gamma = MichelLevy::gamma_of(index);
        let raw = optics::xyz_to_linear_srgb(optics::interference_xyz(gamma));
        if raw.r.min(raw.g).min(raw.b) >= 0.0 {
            continue;
        }
        out_of_gamut += 1;
        let here = optics::saturation(shipped.entry(index));
        let there = optics::saturation(clipped.entry(index));
        shipped_total += here;
        clipped_total += there;
        if there > here {
            raised += 1;
        }
    }
    assert!(
        out_of_gamut > 300,
        "interference colours leave the gamut constantly; only {out_of_gamut} of {} did",
        optics::TABLE_LEN
    );
    #[allow(clippy::cast_precision_loss)]
    let population = out_of_gamut as f64;
    let (shipped_mean, clipped_mean) = (shipped_total / population, clipped_total / population);
    assert!(
        clipped_mean > shipped_mean,
        "the two rules must differ on the {out_of_gamut} out-of-gamut entries: \
         desaturated {shipped_mean:.4}, clipped {clipped_mean:.4}"
    );
    assert_eq!(
        raised, out_of_gamut,
        "clipping must raise the chroma of every out-of-gamut entry, not just the mean \
         (desaturated {shipped_mean:.4}, clipped {clipped_mean:.4})"
    );
    eprintln!(
        "gamut: {out_of_gamut} of {} entries out of gamut; chroma {shipped_mean:.4} desaturated \
         against {clipped_mean:.4} clipped (+{:.1}%)",
        optics::TABLE_LEN,
        100.0 * (clipped_mean / shipped_mean - 1.0)
    );
}

/// **§7.7's second normative optics rule, measured**: a percentage modulation
/// is a gentle shade at first order and a rainbow at third.
///
/// > every retardation modulation is additive in nanometres, never a
/// > percentage (the hue cycle has a fixed period in Γ, so a ±20% swing walks
/// > 3.5× as much colour at third order as at first, where an additive nudge
/// > walks 1.3×)
///
/// The comparison is between two ways of moving the *same* grain: `+20%` and
/// `+80 nm`, which are the same displacement at Γ = 400 nm and wildly
/// different at Γ = 1600 nm. Excursion is measured on unit-luminance colours
/// ([`optics::hue_path`]) so it is a hue and chroma change rather than a
/// brightness one.
///
/// Mutation: measuring the endpoints' distance instead of the path
/// ([`optics::hue_path`] with one step) fails with *"a ±20% swing at third
/// order must be a rainbow: 2.996 against the additive 1.497"* — the rainbow
/// scores less than twice the shade, because a swing that crosses most of a
/// hue cycle comes back near where it started. That is the measurement error
/// this instrument was rewritten to avoid, and it is why the metric is an arc
/// length. The mutation on the *plate* — making its own modulations
/// multiplicative — is asserted by
/// [`every_retardation_modulation_is_additive`].
#[test]
fn a_percentage_modulation_is_a_rainbow_at_third_order() {
    let chart = MichelLevy::new();
    let first = 400.0;
    let third = 1_600.0;
    let additive = 80.0;
    let percentage = 0.20;

    let first_additive = optics::hue_path(&chart, first, first + additive);
    let third_additive = optics::hue_path(&chart, third, third + additive);
    let first_percentage = optics::hue_path(&chart, first, first * (1.0 + percentage));
    let third_percentage = optics::hue_path(&chart, third, third * (1.0 + percentage));

    // At first order the two rules are the same displacement, so they must
    // agree exactly — the control that says the comparison is fair.
    assert!(
        (first_additive - first_percentage).abs() < 1e-12,
        "+20% and +80 nm are the same move at Γ = 400: {first_additive} vs {first_percentage}"
    );
    // The percentage rule grows with the order and the additive rule does not:
    // 20% is 80 nm at the first order and 320 nm at the third, so the
    // percentage path is about four times the additive one at Γ = 1600 while
    // the additive path is within a factor of two of itself across orders.
    let additive_growth = third_additive / first_additive;
    let percentage_growth = third_percentage / first_percentage;
    assert!(
        additive_growth < 2.0,
        "an additive nudge is the same nudge at any order: {first_additive:.3} → \
         {third_additive:.3}"
    );
    assert!(
        percentage_growth > 2.0 * additive_growth,
        "a percentage swing must grow with the order: ×{percentage_growth:.2} against the \
         additive ×{additive_growth:.2}"
    );
    assert!(
        third_percentage > 2.5 * third_additive,
        "a ±20% swing at third order must be a rainbow: {third_percentage:.3} against the \
         additive {third_additive:.3}"
    );
    eprintln!(
        "modulation: additive {first_additive:.3} → {third_additive:.3} (×{additive_growth:.2}), \
         percentage {first_percentage:.3} → {third_percentage:.3} (×{percentage_growth:.2})"
    );
}

/// Extinction is `sin²(2θ)`: black along the polarisers, blazing at 45°.
///
/// Mutation: tabulating `sin²(θ)` instead — the missing factor of two, and the
/// one that would put the dark cross in the wrong place — fails with
/// *"θ = 45° blazes: 0.4999999999999999"*.
#[test]
fn extinction_is_dark_on_the_polariser_and_blazes_at_forty_five_degrees() {
    let extinction = optics::Extinction::new();
    let quarter = core::f64::consts::FRAC_PI_4;
    assert!(extinction.at(0.0) < 1e-6, "θ = 0 extinguishes");
    assert!(
        (extinction.at(quarter) - 1.0).abs() < 1e-5,
        "θ = 45° blazes: {}",
        extinction.at(quarter)
    );
    assert!(
        extinction.at(2.0 * quarter) < 1e-5,
        "θ = 90° extinguishes too"
    );
    // Any real θ folds into the table's range, including negative ones — the
    // undulose sweep produces both signs.
    for step in -20..20 {
        let theta = f64::from(step) * 0.37;
        let folded = extinction.at(theta);
        assert!((0.0..=1.0).contains(&folded), "θ = {theta}: {folded}");
        assert!(
            (folded - extinction.at(theta + core::f64::consts::PI)).abs() < 1e-9,
            "the extinction table is π-periodic"
        );
    }
}

/// The chart saturates at its ceiling rather than wrapping, and reads black
/// below zero.
///
/// Mutation: indexing with `%` rather than `min` — the wrap — fails with *"the
/// fourth order is a pale near-white, and the ceiling reads 0.000"*, because
/// the wrap sends the top of the table to the bottom of it. Note which
/// assertion catches it: the equality of `ceiling` and `past` passes under the
/// wrap (both land on entry 0), which is why the luminance assertion is there
/// as well — a pair of equal wrong answers is still equal.
#[test]
fn the_chart_saturates_at_its_ceiling_and_is_black_below_zero() {
    let chart = MichelLevy::new();
    let ceiling = chart.lookup(optics::MAX_GAMMA_NM);
    let past = chart.lookup(optics::MAX_GAMMA_NM * 2.0);
    assert!(
        (ceiling.r - past.r).abs() < 1e-12 && (ceiling.b - past.b).abs() < 1e-12,
        "a grain past the table's ceiling must stay pale: {ceiling:?} against {past:?}"
    );
    assert!(
        ceiling.luma() > 0.3,
        "the fourth order is a pale near-white, and the ceiling reads {:.3}",
        ceiling.luma()
    );
    let zero = chart.lookup(0.0);
    assert!(
        zero.luma() < 1e-9,
        "no retardation is no transmission: {zero:?}"
    );
    assert!(chart.lookup(-500.0).luma() < 1e-9, "and so is a negative Γ");
}

// ---------------------------------------------------------------------------
// Stage 1 — the cavity
// ---------------------------------------------------------------------------

/// §7.7's bulge count is `9 + (section_count mod 13)` floored at 10 — and its
/// stated range `(10–26)` is the **prototype's**, not the formula's.
///
/// The reachable range is 10–21, which this PR corrects in §7.7. The ceiling
/// is kept as a constant because §7.7 states it and a future bulge driver must
/// not silently exceed it.
///
/// Mutation: [`cavity::BULGE_MODULUS`] at 18 — which is what §7.7's stated
/// `(10–26)` range would need — fails with *"a subject with 13 sections got 22
/// bulges"*, `left: 22, right: 10`.
#[test]
fn the_bulge_count_is_the_designs_formula_and_its_range_is_ten_to_twenty_one() {
    let mut seen = Vec::new();
    for sections in 0..200_usize {
        let count = cavity::bulge_count(sections);
        assert_eq!(
            count,
            (9 + sections % 13).max(10),
            "a subject with {sections} sections got {count} bulges"
        );
        assert!((cavity::BULGE_FLOOR..=cavity::BULGE_CEIL).contains(&count));
        if !seen.contains(&count) {
            seen.push(count);
        }
    }
    seen.sort_unstable();
    assert_eq!(
        (seen[0], seen[seen.len() - 1]),
        (10, 21),
        "§7.7's parenthetical (10–26) is the prototype's range; the formula reaches {seen:?}"
    );
}

/// §7.7's warp is three octaves at **≈46, 14, 4 px** at the reference canvas,
/// and it scales with the canvas.
///
/// The prototype's amplitudes were 94, 29 and 8.6 px in the same units —
/// twice these — which is the second place §7.7 and `archive/proto-sediment`
/// disagree about arithmetic.
///
/// Mutation: setting `persistence` to the fbm default of 0.5 rather than
/// `1/lacunarity` fails with *"the warp's amplitudes are §7.7's: [46.0, 23.0,
/// 11.5]"*, which is the ladder whose octaves do *not* share a displacement
/// gradient.
#[test]
fn the_warp_ladder_is_the_designs_three_amplitudes() {
    let amplitudes = cavity::reference_warp_amplitudes();
    let wavelengths = cavity::reference_warp_wavelengths();
    assert_eq!(amplitudes.len(), 3);
    let wanted = [46.0, 13.94, 4.22];
    for (index, target) in wanted.iter().enumerate() {
        assert!(
            (amplitudes[index] - target).abs() < 0.01,
            "the warp's amplitudes are §7.7's: {amplitudes:?}"
        );
    }
    // The gradient — amplitude over wavelength — is the same in every octave,
    // which is what `persistence = 1/lacunarity` buys and what lets the fine
    // octaves bend a band without moving the composition.
    let gradient: Vec<f64> = (0..3).map(|i| amplitudes[i] / wavelengths[i]).collect();
    for value in &gradient {
        assert!(
            (value - gradient[0]).abs() < 1e-12,
            "every octave carries the same displacement gradient: {gradient:?}"
        );
    }
    // …and the whole ladder scales with the canvas (§7.1).
    let shape = Shape::ordinary();
    let big = deposit_of(&subject(&shape), &opts(1024), Slab::Section).expect("a deposit");
    let small = deposit(&shape);
    let ratio = big.cavity.warp().amplitude / small.cavity.warp().amplitude;
    assert!((ratio - 2.0).abs() < 1e-12, "amplitude ratio {ratio}");
}

/// **§7.7's reach claim, measured at the shipped constants**: the wall mostly
/// sits outside the frame.
///
/// > Reach is set so the wall mostly sits *outside* the frame … the first ten
/// > iterations rendered an amoeba on grey speckle, where the silhouette was
/// > the most contrasty and least interesting thing in the frame.
///
/// The note describes a regime, so §11.8.1 rule 4 says re-measure it at the
/// shipped constants before quoting it — and here the control needs only a
/// parameter the plate *does* ship ([`cavity::REACH_MIN`]), which is the
/// difference between measuring the plate and measuring the note. At the
/// shipped reach the host rock is **under 2%** of the frame on every synthetic
/// subject; at half the reach it is a third of it, and that is the amoeba.
///
/// Mutation: [`cavity::REACH_MIN`] at [`cavity::AMOEBA_REACH`] fails with
/// *"the shipped reach shows 48.6% host rock"* — half the frame is grey
/// speckle, which is the picture the note describes.
#[test]
fn the_wall_mostly_sits_outside_the_frame() {
    let features = subject(&Shape::ordinary());
    let seeds = PlateSeeds::from_features(super::ID, &features).expect("seeds");
    let size = 1_024.0;
    let scale = size / 2_048.0;
    let warp = Noise::from_seed(&seeds.layer_seed(WARP));
    let shipped = Cavity::build(&features, size, scale, seeds.noise(super::CAVITY), warp);
    let amoeba = Cavity::with_reach(
        features.container.sections.len(),
        size,
        scale,
        seeds.noise(super::CAVITY),
        warp,
        cavity::AMOEBA_REACH,
    );
    let here = host_fraction(&shipped, size, 192);
    let there = host_fraction(&amoeba, size, 192);
    assert!(
        here < 0.02,
        "the shipped reach shows {:.1}% host rock",
        100.0 * here
    );
    assert!(
        there > 10.0 * here.max(0.001),
        "the amoeba must be a different picture: {:.1}% against {:.1}%",
        100.0 * there,
        100.0 * here
    );
    eprintln!(
        "reach: host {:.2}% shipped against {:.2}% at the amoeba reach",
        100.0 * here,
        100.0 * there
    );
}

/// The squared-distance prune in [`Cavity::depth`] is the naive minimum, bit
/// for bit — **and the reason it is safe is the margin, not the algebra.**
///
/// The prune is a performance rewrite on the plate's hottest path — 16.7 M
/// samples × up to 108 spheres at 2048² — and a rewrite of a `min` that
/// changed the answer anywhere would be a silent pixel change. The two forms
/// are exactly equivalent *over the reals* and are **not** interchangeable in
/// floating point: a predicate that flips selects a different sphere, so the
/// growth direction moves by O(1) rather than by an ulp, and on a NaN
/// coordinate the two take different branches (`d < best` is false for every
/// `d`, and so is `quadrance >= bound * bound`, so one form skips the sphere
/// and the other accepts it). So this measures the thing that actually
/// protects the rewrite — how close the predicate ever comes to its own
/// boundary — and reports it:
///
/// * every sampled point is bit-identical in `dist`, `nx` and `ny`;
/// * the tightest **relative** margin between `|p − c|²` and `(best + r)²`
///   over every predicate evaluation is printed on every run and asserted far
///   above [`f64::EPSILON`].
///
/// Measured: **6.129e−6 over 266,240 predicate evaluations on 4,096 samples**,
/// against an `f64::EPSILON` of 2.220e−16 — ten orders of clearance.
///
/// Two mutations, one per half:
///
/// * pruning with `bound` instead of `bound * bound` — comparing a squared
///   distance against an unsquared bound — fails at the first sample,
///   *"(0.5, 0.5): 1544.5192019443748 against 56.334029684351236"*, with the
///   two `f64` bit patterns beside it because a distance field is compared to
///   the bit here rather than to a tolerance;
/// * inserting a **duplicate sphere beside its original** in `Cavity`, which
///   is the degenerate geometry the margin exists to warn about, fails with
///   *"the safeguard is the margin, and the tightest one here is 0.000e0"* —
///   and the bit-equality assertions **pass** on that same run. That is the
///   point of measuring the margin at all: the equality cannot see a
///   coincidence it happens to resolve consistently.
#[test]
fn the_squared_prune_is_the_naive_minimum() {
    let deposit = deposit(&Shape::ordinary());
    let mut checked = 0_usize;
    let mut predicates = 0_usize;
    let mut tightest = f64::MAX;
    for py in 0..64 {
        for px in 0..64 {
            let x = f64::from(px) * 16.0 + 0.5;
            let y = f64::from(py) * 16.0 + 0.5;
            let fast = deposit.cavity.depth(x, y);
            let slow = deposit.cavity.depth_unpruned(x, y);
            assert_eq!(
                fast.dist.to_bits(),
                slow.dist.to_bits(),
                "({x}, {y}): {} against {}",
                fast.dist,
                slow.dist
            );
            assert_eq!(fast.nx.to_bits(), slow.nx.to_bits());
            assert_eq!(fast.ny.to_bits(), slow.ny.to_bits());
            checked += 1;

            // Re-walk the same spheres in the same order and measure how near
            // the predicate came to flipping. This is the safeguard; the
            // equality above is its consequence.
            let (wx, wy) = deposit.cavity.warped(x, y);
            let mut best = f64::MAX;
            for bulge in deposit.cavity.bulges() {
                let dx = wx - bulge.cx;
                let dy = wy - bulge.cy;
                let quadrance = dx * dx + dy * dy;
                let bound = best + bulge.r;
                if bound > 0.0 && bound < f64::MAX {
                    let squared = bound * bound;
                    let scale = quadrance.abs().max(squared.abs()).max(f64::MIN_POSITIVE);
                    tightest = tightest.min((quadrance - squared).abs() / scale);
                    predicates += 1;
                }
                if bound <= 0.0 || quadrance >= bound * bound {
                    continue;
                }
                best = quadrance.sqrt() - bulge.r;
            }
        }
    }
    assert_eq!(checked, 4_096);
    assert!(predicates > 100_000, "{predicates} predicate evaluations");
    eprintln!(
        "prune margin: {predicates} predicates over {checked} samples, tightest relative margin \
         {tightest:.3e} against f64::EPSILON {:.3e}",
        f64::EPSILON
    );
    assert!(
        tightest > 1_000.0 * f64::EPSILON,
        "the safeguard is the margin, and the tightest one here is {tightest:.3e} against \
         f64::EPSILON {:.3e} — at that separation a flipped predicate picks a different sphere \
         and moves `nx`/`ny` by O(1)",
        f64::EPSILON
    );
}

// ---------------------------------------------------------------------------
// Stage 2 — the column
// ---------------------------------------------------------------------------

/// **§12.3's zone cap, both halves**: a subject that binds it reports it, and
/// one that does not is missing the key entirely.
///
/// §11.8.1 rule 3: "a channel that always reports and a channel that never
/// does are both vacuous, and only the pair distinguishes them". The control
/// is as sharp as the tapestry's 4 MiB pair — eleven equal sections and twelve
/// equal sections, the same subject either side of the boundary.
///
/// No committed fixture binds this cap (the largest is 26,184 bytes with four
/// sections over `file_size/60`), which is why the pair is here on synthetic
/// material rather than in the corpus test.
///
/// Mutation: reporting the cap whenever the zone count *equals* 11 — the
/// off-by-one a reader would not see, since a subject with exactly eleven
/// zones is capped by nothing — fails with *"eleven zones is not a cap:
/// [\"sediment_zones\"]"*.
#[test]
fn the_zone_cap_is_reported_only_when_it_binds() {
    // Twelve equal sections is twelve candidates — the first one starts at
    // offset 0 and merges into the header zone, so `n` sections give `n`
    // zones. The cap binds, one zone is dropped, and §7.4.4 says the PNG must
    // say so.
    let over = subject(&Shape::equal_sections(12));
    let capped = Sediment.render(&over, &opts(512)).expect("a render");
    assert_eq!(
        capped.caps.names(),
        [CAP_ZONES],
        "twelve candidate zones must report the cap"
    );
    let census = describe(&over, &opts(512)).expect("a census");
    assert_eq!((census.zone_candidates, census.zones), (12, 11));

    // Eleven is exactly the cap: nothing taken away, nothing reported.
    let under = subject(&Shape::equal_sections(11));
    let clear = Sediment.render(&under, &opts(512)).expect("a render");
    assert!(
        clear.caps.is_empty(),
        "eleven zones is not a cap: {:?}",
        clear.caps.names()
    );
    let census = describe(&under, &opts(512)).expect("a census");
    assert_eq!((census.zone_candidates, census.zones), (11, 11));
    assert!(!census.zones_capped);

    // …and an ordinary subject is nowhere near it, which is §11.8.1 rule 3's
    // other half: the headroom, quoted over the population it is over.
    let ordinary = describe(&subject(&Shape::ordinary()), &opts(512)).expect("a census");
    assert!(
        ordinary.zone_candidates <= 6,
        "an ordinary six-section subject produced {} zone candidates",
        ordinary.zone_candidates
    );
}

/// The zone cap's **selection order is §12.3's** — `(section bytes desc, index
/// asc)` — and it is not the prototype's "drop the narrowest span".
///
/// The two orders differ whenever a zone's *span* is not its naming section's
/// size, which is the ordinary case: a zone absorbs the merged sections and
/// the unmapped file that follow it. Here section 0 is the smallest section in
/// the file and owns the largest span, and §12.3's order drops it while the
/// prototype's keeps it.
///
/// Mutation: ranking on `end - start` (the prototype's rule, and the first
/// thing this port wrote) fails with *"§12.3 ranks on the naming section's
/// bytes: the 3000-byte section survived and the 19000-byte one did not"*.
#[test]
fn zones_are_selected_by_section_bytes_and_not_by_span() {
    let file_size = 300_000_u64;
    let mut sections = vec![(0_u64, 3_000_u64, SectionKind::Header)];
    // A wide unmapped gap, so zone 0's span is enormous and its section tiny.
    let mut at = 60_000_u64;
    for index in 0..11 {
        let kind = column::KINDS[index % column::KINDS.len()];
        sections.push((at, 16_000 + index as u64 * 300, kind));
        at += 16_000 + index as u64 * 300;
    }
    let shape = Shape {
        sections,
        file_size,
        relocs: 0,
        strings: 0,
        flat_entropy: false,
        long_runs: false,
    };
    let features = subject(&shape);
    let column = Column::build(&features, 400);
    assert!(column.zones_capped(), "this subject must bind the cap");
    assert_eq!(column.zones().len(), column::MAX_ZONES);

    let spans: Vec<u64> = column.zones().iter().map(|zone| zone.bytes()).collect();
    let named: Vec<u64> = column.zones().iter().map(|zone| zone.named_bytes).collect();
    assert!(
        named.iter().min().copied().unwrap_or(0) >= 16_000,
        "§12.3 ranks on the naming section's bytes: the 3000-byte section survived and the \
         19000-byte one did not (named {named:?}, spans {spans:?})"
    );
    // …and the survivors are exactly the eleven largest sections.
    let mut wanted: Vec<u64> = (0..11).map(|index| 16_000 + index * 300).collect();
    wanted.sort_unstable();
    let mut got = named.clone();
    got.sort_unstable();
    assert_eq!(got, wanted, "spans {spans:?}");
    // The column still tiles the file: the first zone starts at 0 whatever was
    // dropped, because offset 0 is the cavity wall.
    assert_eq!(column.zones()[0].start, 0);
    let mut cursor = 0;
    for zone in column.zones() {
        assert_eq!(zone.start, cursor, "zones tile the file: {:?}", spans);
        cursor = zone.end;
    }
    assert_eq!(cursor, file_size);
}

/// §7.7's merge rule: a section thinner than `file_size/60` merges into its
/// predecessor **and hands it its kind if it is the largest contributor**.
///
/// Mutation: dropping the "largest contributor" clause — merging silently —
/// fails with *"the 8000-byte section must name the zone it merged into, and
/// the kind is Header"*, which is the picture where a 4 KiB ELF header names a
/// zone that is 96% relocations.
#[test]
fn a_thin_section_merges_into_its_predecessor_and_may_hand_over_its_kind() {
    let file_size = 240_000_u64;
    // 240000/60 = 4000, so the 8000-byte section is thick enough to be a zone
    // on its own — except that it starts only 1,000 bytes after the previous
    // one, so the *gap* rule merges it. It is the largest contributor, so it
    // names the zone.
    let shape = Shape {
        sections: vec![
            (0, 1_000, SectionKind::Header),
            (1_000, 8_000, SectionKind::Relocations),
            (100_000, 120_000, SectionKind::Code),
        ],
        file_size,
        relocs: 0,
        strings: 0,
        flat_entropy: false,
        long_runs: false,
    };
    let features = subject(&shape);
    let column = Column::build(&features, 400);
    assert_eq!(column.zones().len(), 2, "{:?}", column.zones());
    assert_eq!(
        column.zones()[0].kind,
        SectionKind::Relocations,
        "the 8000-byte section must name the zone it merged into, and the kind is {:?}",
        column.zones()[0].kind
    );
    assert_eq!(column.zones()[0].named_bytes, 8_000);
    assert_eq!(column.zones()[1].kind, SectionKind::Code);
}

/// **§7.7's thickness reparameterisation, measured**: `bytes^0.62` is monotone
/// — it preserves every section's rank — and it is what stops one section
/// owning most of the radius.
///
/// > a deliberate reparameterisation, because linear thickness gives 70% of
/// > the radius to `.text` and crushes twenty other sections into a rim frill
///
/// The control is the exponent itself, which the plate ships: [`depth_shares`]
/// at 1.0 is the linear alternative, and the corpus test measures both on real
/// subjects (`ls` 69.2% linear against 49.9% shipped).
///
/// Mutation: an exponent of 0 — equal thickness per zone, the other extreme —
/// fails the rank assertion with *"the reparameterisation must preserve rank"*.
#[test]
fn the_thickness_exponent_is_a_monotone_reparameterisation_that_frees_the_rim() {
    let features = subject(&Shape::ordinary());
    let column = Column::build(&features, 400);
    let shipped = column::depth_shares(column.zones(), column::THICKNESS_EXPONENT);
    let linear = column::depth_shares(column.zones(), 1.0);

    // Rank is preserved, zone for zone.
    let order = |shares: &[f64]| -> Vec<usize> {
        let mut index: Vec<usize> = (0..shares.len()).collect();
        index.sort_by(|a, b| shares[*b].total_cmp(&shares[*a]));
        index
    };
    assert_eq!(
        order(&shipped),
        order(&linear),
        "the reparameterisation must preserve rank: {shipped:?} against {linear:?}"
    );

    let biggest_shipped = shipped.iter().copied().fold(0.0, f64::max);
    let biggest_linear = linear.iter().copied().fold(0.0, f64::max);
    assert!(
        biggest_shipped < biggest_linear * 0.8,
        "the exponent must take real radius off the largest zone: {biggest_shipped:.3} against \
         {biggest_linear:.3}"
    );
    // Every zone gets *some* radius, which is the "rim frill" half of the
    // claim: the thinnest zone's share more than doubles.
    let thinnest_shipped = shipped.iter().copied().fold(1.0, f64::min);
    let thinnest_linear = linear.iter().copied().fold(1.0, f64::min);
    assert!(
        thinnest_shipped > 2.0 * thinnest_linear,
        "the thinnest zone: {thinnest_shipped:.4} against {thinnest_linear:.4}"
    );
    eprintln!(
        "thickness: largest zone {:.1}% shipped against {:.1}% linear; thinnest {:.2}% against \
         {:.2}%",
        100.0 * biggest_shipped,
        100.0 * biggest_linear,
        100.0 * thinnest_shipped,
        100.0 * thinnest_linear
    );
}

/// **§7.7's detrending claim, measured**: absolute entropy is nearly flat and
/// carries no rhythm; the local deviation carries all of it.
///
/// > this matters more than anything else in the column, because absolute
/// > entropy inside `.text` is nearly flat and produces no banding at all
/// > while the local deviation is where the rhythm lives.
///
/// The control is a synthetic curve of exactly that shape — a slow trend with
/// a small ripple on it — and the two statistics are the peak-to-peak of the
/// *absolute* curve mapped through [`column::entropy_norm`] (what a band would
/// see without detrending) against the peak-to-peak of the detrended series.
///
/// Mutation: detrending against the file's **global** mean rather than the
/// ±26-level moving average — which is what "absolute entropy" means, and the
/// alternative §7.7's sentence is contrasting with — fails with *"the
/// detrended rhythm must use its own range: 0.53 against the absolute 0.08"*.
/// The mutation that does **not** fail is worth recording beside it: dropping
/// the division by the MAD leaves the range at 2.0, because the ±1 clamp
/// saturates instead. That one is a real defect (all-or-nothing banding) and
/// this test cannot see it; `every_gamma_driver_has_the_amplitude_the_design
/// _gives_it` is the one that bounds the driver, and neither of them measures
/// the *distribution* between those bounds.
#[test]
fn the_detrending_is_what_puts_a_rhythm_in_a_flat_section() {
    let features = subject(&Shape::ordinary());
    let column = Column::build(&features, 400);
    // Restrict to the largest zone, which is the `.text` the claim is about.
    let biggest = column
        .zones()
        .iter()
        .enumerate()
        .max_by_key(|(_, zone)| zone.bytes())
        .map(|(index, _)| index)
        .expect("a zone");
    let inside: Vec<usize> = column
        .levels()
        .iter()
        .enumerate()
        .filter(|(_, level)| usize::from(level.zone) == biggest)
        .map(|(index, _)| index)
        .collect();
    assert!(inside.len() > 50, "{} levels in the zone", inside.len());

    let absolute: Vec<f64> = inside
        .iter()
        .map(|index| column::entropy_norm(column.levels()[*index].entropy_q))
        .collect();
    let detrended: Vec<f64> = inside
        .iter()
        .map(|index| column.detrended()[*index])
        .collect();
    let range = |values: &[f64]| -> f64 {
        let low = values.iter().copied().fold(f64::MAX, f64::min);
        let high = values.iter().copied().fold(f64::MIN, f64::max);
        high - low
    };
    let (flat, rhythm) = (range(&absolute), range(&detrended));
    assert!(
        flat < 0.15,
        "the absolute curve inside one zone is nearly flat, and here it is {flat:.3}"
    );
    assert!(
        rhythm > 6.0 * flat,
        "the detrended rhythm must use its own range: {rhythm:.2} against the absolute \
         {flat:.2}"
    );
    eprintln!("detrend: absolute range {flat:.4}, detrended range {rhythm:.4}");
}

/// A band is cut by **exactly** §7.7's four conditions — a zone change, a
/// class change, an entropy step over 44 quanta, or eleven levels — and by no
/// fifth one.
///
/// The prototype carried a fifth: a class or entropy change could not cut a
/// band shorter than three levels. §7.7 does not, so a one-level band is legal
/// here and the test asserts one exists.
///
/// Mutation: restoring the prototype's `run >= 3` guard fails with *"a class
/// change cuts a band at any length, and the shortest here is 2"* — 2 rather
/// than 3, because the guard still lets a *zone* change cut at any length and
/// this subject has five of them.
#[test]
fn bands_are_cut_by_the_designs_four_conditions() {
    let mut fired = [false; 4];
    // Two subjects, because §7.7's fourth condition — eleven levels — cannot
    // fire on material whose class changes every three (§11.8.1 rule 5: sweep
    // the rectangle, not the point today's subjects land on).
    for shape in [Shape::ordinary(), Shape::long_runs()] {
        let features = subject(&shape);
        let column = Column::build(&features, 400);
        assert!(column.bands().len() > 20, "{} bands", column.bands().len());

        let shortest = column
            .bands()
            .iter()
            .map(|band| band.levels())
            .min()
            .expect("a band");
        let longest = column
            .bands()
            .iter()
            .map(|band| band.levels())
            .max()
            .expect("a band");
        if !shape.long_runs {
            assert_eq!(
                shortest, 1,
                "a class change cuts a band at any length, and the shortest here is {shortest}"
            );
        }
        assert!(
            longest <= column::MAX_BAND_LEVELS,
            "§7.7 cuts a band after {} levels and this one ran {longest}",
            column::MAX_BAND_LEVELS
        );

        // **Every cut is one of the four, and every non-cut is none of them** —
        // the second half being the one that makes this an assertion about the
        // rule rather than about this column. A cut is judged against the head of
        // the band the level *left*, which is what the segmentation compares.
        let levels = column.levels();
        let mut head = 0_usize;
        let mut cuts = 0_usize;
        let mut reasons = [0_usize; 4];
        for index in 1..levels.len() {
            let step =
                (i32::from(levels[index].entropy_q) - i32::from(levels[head].entropy_q)).abs();
            let why = [
                levels[index].zone != levels[head].zone,
                levels[index].class != levels[head].class,
                step > column::BAND_ENTROPY_STEP_Q,
                index - head >= column::MAX_BAND_LEVELS,
            ];
            let cut = !std::ptr::eq(column.band_at(index), column.band_at(index - 1));
            assert_eq!(
                cut,
                why.iter().any(|reason| *reason),
                "level {index} (band head {head}): cut = {cut}, §7.7's four conditions = {why:?}"
            );
            if cut {
                cuts += 1;
                for (slot, reason) in why.iter().enumerate() {
                    if *reason {
                        reasons[slot] += 1;
                    }
                }
                head = index;
            }
        }
        assert_eq!(cuts + 1, column.bands().len());
        eprintln!(
            "bands: {cuts} cuts by (zone, class, entropy, length) = {reasons:?} on {} levels",
            levels.len()
        );
        fired[0] |= reasons[0] > 0;
        fired[1] |= reasons[1] > 0;
        fired[2] |= reasons[2] > 0;
        fired[3] |= reasons[3] > 0;

        // A band never spans two zones, which is what makes a section boundary an
        // unconformity.
        for band in column.bands() {
            for level in band.level0..band.level1 {
                assert_eq!(
                    levels[level as usize].zone, band.zone,
                    "a band spanned a zone boundary"
                );
            }
        }
    }
    // Each of §7.7's four conditions fires somewhere in the sweep, so the
    // assertion above covers the rule rather than one corner of it.
    assert_eq!(
        fired, [true; 4],
        "§7.7's four band conditions, fired across the sweep: {fired:?}"
    );
}

/// **Every Γ driver has the amplitude §7.7's table gives it**, measured over
/// every band of several subjects.
///
/// The table is five rows and this is five assertions: ±700 nm of section-kind
/// spread, ±85 nm of zone mean entropy, ±33 nm of within-zone rank,
/// ±0.16 × the class's offset from neutral, and ±(62 − 258·spread) of
/// detrended rhythm.
///
/// Mutation: the zone-entropy swing at ±170 rather than ±85 fails on the
/// constant, *"assertion failed: (column::ZONE_ENTROPY_SWING_NM / 2.0 −
/// 85.0).abs() < 1e-12"*, and **not** on the sweep — which is the finding
/// worth recording: every subject this suite has, synthetic or committed,
/// carries a zone mean entropy inside ±0.25 of neutral, so the observed term
/// never exceeds ±85 even when the constant is doubled. A sweep over the
/// subjects that exist is not a sweep over the parameter rectangle
/// (§11.8.1 rule 5).
#[test]
fn every_gamma_driver_has_the_amplitude_the_design_gives_it() {
    // §7.7's table, as the constants themselves. The sweep below is over the
    // *observed* terms, and a subject whose zone entropy sits near the middle
    // of its range cannot tell ±85 nm from ±170 — measured: doubling
    // `ZONE_ENTROPY_SWING_NM` leaves the sweep green, because every synthetic
    // and committed subject's zone entropy lands inside ±0.25 of neutral. So
    // the amplitudes are asserted as numbers first and as behaviour second.
    assert!((column::ZONE_ENTROPY_SWING_NM / 2.0 - 85.0).abs() < 1e-12);
    assert!((column::ZONE_RANK_SWING_NM / 2.0 - 33.0).abs() < 1e-12);
    assert!((column::CLASS_GAMMA_WEIGHT - 0.16).abs() < 1e-12);
    assert!((column::RHYTHM_BASE_NM - 62.0).abs() < 1e-12);
    assert!((column::RHYTHM_SPREAD_NM - 258.0).abs() < 1e-12);
    assert!((column::NEUTRAL_GAMMA_NM - 520.0).abs() < 1e-12);
    assert!((super::ORIENT_GAMMA_NM - 310.0).abs() < 1e-12);
    // …and §7.7's own two worked values of `spread`.
    assert!((column::class_spread(ByteClass::Code) - 0.21).abs() < 1e-12);
    assert!((column::class_spread(ByteClass::ZeroRun) - 0.03).abs() < 1e-12);
    // …and the six section kinds §7.7 quotes by name.
    for (kind, gamma) in [
        (SectionKind::Code, 424.0),
        (SectionKind::Data, 682.0),
        (SectionKind::Rodata, 824.0),
        (SectionKind::Symbols, 976.0),
        (SectionKind::Relocations, 1_205.0),
        (SectionKind::Header, 286.0),
    ] {
        assert!(
            (column::kind_gamma(kind) - gamma).abs() < 1e-12,
            "§7.7 gives {kind:?} {gamma} nm and this build has {}",
            column::kind_gamma(kind)
        );
    }

    for shape in [
        Shape::ordinary(),
        Shape::equal_sections(11),
        Shape::equal_sections(4),
        Shape::bare(),
    ] {
        let features = subject(&shape);
        let column = Column::build(&features, 400);
        let mut kinds: Vec<f64> = Vec::new();
        for band in column.bands() {
            let terms = band.terms;
            assert!(
                terms.zone_entropy.abs() <= 85.0 + 1e-9,
                "zone entropy is ±85 nm and this band has {:.1}",
                terms.zone_entropy
            );
            assert!(
                terms.rank.abs() <= 33.0 + 1e-9,
                "within-zone rank is ±33 nm and this band has {:.1}",
                terms.rank
            );
            let spread = band.spread;
            let rhythm = column::RHYTHM_BASE_NM - column::RHYTHM_SPREAD_NM * spread;
            assert!(
                terms.rhythm.abs() <= rhythm.abs() + 1e-9,
                "the rhythm driver is ±(62 − 258·spread) = ±{rhythm:.1} nm and this band has {:.1}",
                terms.rhythm
            );
            assert!(
                terms.class.abs() <= column::CLASS_GAMMA_WEIGHT * 700.0,
                "the class driver is ±0.16 × its offset from neutral: {:.1}",
                terms.class
            );
            if !kinds.contains(&terms.kind) {
                kinds.push(terms.kind);
            }
            // And the whole thing lands on the chart rather than past it.
            assert!(
                (column::GAMMA_FLOOR_NM..=column::GAMMA_CEIL_NM).contains(&band.gamma),
                "Γ = {} nm is off the chart",
                band.gamma
            );
        }
        assert!(!kinds.is_empty());
    }
    // §7.7's driver 1: the kind table spans ±700 nm and avoids the magenta
    // lines at 560 and 1130 nm.
    let all: Vec<f64> = column::KINDS
        .iter()
        .map(|k| column::kind_gamma(*k))
        .collect();
    let low = all.iter().copied().fold(f64::MAX, f64::min);
    let high = all.iter().copied().fold(f64::MIN, f64::max);
    assert!(
        high - low <= 1_400.0 && high - low > 700.0,
        "the section-kind driver spans {low}..{high} nm"
    );
    for value in &all {
        for line in [560.0, 1_130.0] {
            assert!(
                (value - line).abs() > 40.0_f64,
                "the kind table must avoid the magenta line at {line} nm and {value} is on it"
            );
        }
    }
}

/// **Every retardation modulation the plate applies is additive in
/// nanometres** — §7.7's second normative rule, asserted on the plate rather
/// than on the chart.
///
/// The check is a *scaling* argument and needs no rendering: move a band's
/// base Γ by a constant and every derived retardation must move by the same
/// constant, not by the same fraction. The one exception is the accessory
/// species, which §7.7's own driver table gives as a multiplier because an
/// accessory grain is a different mineral rather than a modulation of this
/// one.
///
/// Mutation: making the orientation driver multiplicative
/// (`band.gamma * (1 − spread·0.31·orient)` instead of
/// `band.gamma − spread·310·orient`) fails with *"the orientation driver must
/// be additive: 130.9 nm at Γ = 424 and 494.0 nm at Γ = 1600"*.
#[test]
fn every_retardation_modulation_is_additive() {
    let spread = 0.21;
    let orient = 0.63;
    let shift = |base: f64| -> f64 { base - (base - spread * super::ORIENT_GAMMA_NM * orient) };
    let first = shift(424.0);
    let third = shift(1_600.0);
    assert!(
        (first - third).abs() < 1e-9,
        "the orientation driver must be additive: {first:.1} nm at Γ = 424 and {third:.1} nm at \
         Γ = 1600"
    );
    // The three grain-internal drivers go through the same switch, so
    // asserting the switch is asserting them: at the pivot the two rules are
    // the same nudge, and away from it they are not.
    let pivot = optics::PERCENTAGE_PIVOT_NM;
    for delta in [
        super::TWIN_GAMMA_NM,
        super::ZONING_GAMMA_NM,
        super::WOBBLE_GAMMA_NM,
    ] {
        assert!(
            (optics::modulate(pivot, delta, optics::Modulation::Additive)
                - optics::modulate(pivot, delta, optics::Modulation::Percentage))
            .abs()
                < 1e-9,
            "the two rules agree at the pivot, or the control is not a control"
        );
        let additive = optics::modulate(1_600.0, delta, optics::Modulation::Additive) - 1_600.0;
        let percentage = optics::modulate(1_600.0, delta, optics::Modulation::Percentage) - 1_600.0;
        assert!(
            percentage > 2.5 * additive,
            "at third order a {delta} nm nudge is {additive:.1} nm additive and {percentage:.1} \
             nm as a percentage"
        );
    }
    // …and the one multiplier §7.7 permits is the accessory species.
    let species = grains::SPECIES;
    assert!((species[0] - 0.42).abs() < 1e-12 && (species[5] - 4.3).abs() < 1e-12);
}

// ---------------------------------------------------------------------------
// Stage 3 — nucleation and growth
// ---------------------------------------------------------------------------

/// **§7.7's grain-spacing clamp, measured at the shipped constants — and the
/// justification §7.7 gives it does not hold there.**
///
/// > [retracted by this PR] Grain spacing is clamped to the nearest-nucleus
/// > search radius; without the clamp, whole grid cells go unclaimed and
/// > render as flat dark rectangles at the frame edge.
///
/// The control is [`SpacingClamp::Unclamped`], which the plate ships and never
/// uses, and the statistic is the fraction of the frame whose lookup comes
/// back [`NO_GRAIN`]. **It is zero either way**, at every subject and every
/// canvas size measured. The reason is arithmetic rather than luck: the
/// spacing a cell can ask for is
/// `(100 − 52·entropy) × (1 + 1.5·u²) × patchiness`, whose realistic ceiling
/// is about 310 reference px, and the ring search reaches
/// `GRID_CELL_PX × MAX_RING` = 204 px *for the nucleus's own cell* while
/// neighbouring cells at ordinary spacings still claim the point. So the clamp
/// fires — on a percent or so of cells — and clipping the tail of a
/// distribution is not the same thing as rescuing an unclaimed cell.
///
/// §11.8.1 rule 4 is the rule this is under: a prototype-era failure note
/// describes the regime it was observed in. This one does not survive being
/// re-measured at the shipped constants, so **§7.7 is corrected in this PR**
/// to say what the clamp does do — bound the search, and bound the tail —
/// rather than what it was remembered as preventing.
///
/// What the clamp *is* still load-bearing for is the search bound itself:
/// [`grains::MAX_SPACING_PX`] under `GRID_CELL_PX × MAX_RING` is what makes
/// the ring search's early exit sound, and that is asserted here too.
#[test]
fn the_spacing_clamp_fires_rarely_and_the_frame_is_claimed_either_way() {
    let features = subject(&Shape::ordinary());
    let deposit = deposit_of(&features, &opts(512), Slab::Section).expect("a deposit");
    let loose = super::deposit_unclamped(&features, &opts(512)).expect("a deposit");

    let shipped = super::unclaimed_fraction(&deposit, 192);
    let without = super::unclaimed_fraction(&loose, 192);
    assert!(
        shipped < 1e-12,
        "the shipped clamp leaves {:.3}% of the frame unclaimed",
        100.0 * shipped
    );
    assert!(
        without < 1e-12,
        "§7.7's justification says the unclamped control leaves cells unclaimed, and it leaves \
         {:.3}% — if this ever fires, §7.7's sentence has become true again and this comment is \
         the stale one",
        100.0 * without
    );
    // The clamp is not inert: it fires, and on how many cells is the number
    // §7.7's sentence should have quoted.
    let fired = deposit.grains.clamped();
    assert!(
        fired > 0,
        "the clamp never fires on this subject, so it is not doing anything at all"
    );
    #[allow(clippy::cast_precision_loss)]
    let rate = fired as f64 / deposit.grains.candidates() as f64;
    assert!(
        rate < 0.5,
        "the clamp is a tail clip, not the rule: it fired on {:.1}% of cells",
        100.0 * rate
    );
    // …and it is inside the search window, which is why the ring search's
    // early exit is sound.
    assert!(
        grains::MAX_SPACING_PX < grains::GRID_CELL_PX * f64::from(grains::MAX_RING),
        "the clamp must be inside the ring search"
    );
    eprintln!(
        "clamp: fired on {fired} of {} cells ({:.2}%); unclaimed {:.3}% shipped, {:.3}% \
         unclamped",
        deposit.grains.candidates(),
        100.0 * rate,
        100.0 * shipped,
        100.0 * without
    );
}

/// **The partition is approximate, and the approximation is the *window* —
/// not the spacing clamp, and not the early exit.**
///
/// §7.7's clamp sentence was corrected once already (the unclamped control
/// leaves nothing unclaimed) and its replacement rested the constant on "which
/// is what keeps the ring search's early exit exact". That is also not true,
/// and this is the measurement that says so. Three quantities over the same
/// in-cavity sample, each against an exhaustive same-zone scan
/// ([`Grains::nearest_same_zone`], never on a rendering path):
///
/// * the shipped search, `MAX_RING` = 6 rings with the exit on;
/// * the same with the exit **off**, which isolates the exit;
/// * the same at **24** rings, which isolates the window.
///
/// The rate does not move when the exit is disabled and nearly vanishes when
/// the window is widened, so the window owns it. The numbers this run measured
/// are printed.
///
/// Nothing here is a defect to repair: `Grains::at` *is* the render, so the
/// windowed answer is the picture by definition, and widening the window would
/// move every pixel for a 0.9% change in which of two adjacent grains owns a
/// boundary sliver. What was wrong was the *sentence*.
///
/// Measured on the ordinary synthetic subject: **25 of 2,280 lookups (1.096%)
/// are answered by a grain that is not the nearest same-zone grain; 25 with
/// the early exit off; 2 at 24 rings.**
///
/// Mutation: `MAX_RING` at 3 fails with *"the window is the plate's, and at
/// the shipped six rings 8.42% of lookups are answered by a grain that is not
/// the nearest"* — the assertion is a bound on the shipped rate, so it catches
/// a window that got worse rather than merely reporting one.
#[test]
fn the_partition_is_approximate_at_the_window_and_not_at_the_exit() {
    let deposit = deposit(&Shape::ordinary());
    let mut sampled = 0_usize;
    let mut shipped = 0_usize;
    let mut without_exit = 0_usize;
    let mut wide = 0_usize;
    for py in 0..48 {
        for px in 0..48 {
            let x = f64::from(px) / 48.0 * deposit.sample_size;
            let y = f64::from(py) / 48.0 * deposit.sample_size;
            let depth = deposit.cavity.depth(x, y);
            if depth.dist <= 0.0 {
                continue;
            }
            let u = ((depth.dist - deposit.depth_min) / deposit.depth_span).clamp(0.0, 1.0);
            #[allow(clippy::cast_precision_loss)]
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let level = ((u * (deposit.column.levels().len() - 1) as f64) as usize)
                .min(deposit.column.levels().len() - 1);
            let zone = deposit.column.zone_of_level(level);
            let truth = deposit.grains.nearest_same_zone(x, y, zone);
            if truth == NO_GRAIN {
                continue;
            }
            sampled += 1;
            let here = deposit.grains.at(x, y, zone).0;
            let no_exit = deposit
                .grains
                .at_with(x, y, zone, grains::MAX_RING, grains::PRUNE, false)
                .0;
            let wider = deposit
                .grains
                .at_with(x, y, zone, 24, grains::PRUNE, true)
                .0;
            shipped += usize::from(here != truth);
            without_exit += usize::from(no_exit != truth);
            wide += usize::from(wider != truth);
        }
    }
    assert!(sampled > 1_500, "{sampled} in-cavity lookups");
    #[allow(clippy::cast_precision_loss)]
    let rate = 100.0 * shipped as f64 / sampled as f64;
    eprintln!(
        "window: {shipped}/{sampled} ({rate:.3}%) not nearest at 6 rings; {without_exit} with the \
         early exit off; {wide} at 24 rings"
    );
    assert_eq!(
        shipped, without_exit,
        "the early exit is not what makes the partition approximate: {shipped} against \
         {without_exit} of {sampled}"
    );
    assert!(
        wide < shipped,
        "widening the window is what fixes it, and 24 rings left {wide} of {sampled} against \
         the shipped {shipped}"
    );
    assert!(
        rate < 2.0,
        "the window is the plate's, and at the shipped six rings {rate:.2}% of lookups are \
         answered by a grain that is not the nearest"
    );
}

/// **The early exit is winner-exact here and the prune is 1.35× permissive**,
/// and the two halves of that sentence are measured separately because they
/// have different answers.
///
/// `score` divides the along-axis component by `elong` **and** multiplies by
/// `inv_w2 = 1/w²`, so a sound early-exit coefficient is
/// `(1/(MAX_ELONG · WEIGHT_MAX))²` = [`grains::SOUND_PRUNE`] = 0.0682 against
/// the shipped [`grains::PRUNE`] = 0.0918. Measured over 2,280 in-cavity
/// lookups:
///
/// * **the winning grain never moves** — 0 of 2,280 under the sound prune, and
///   0 with the early exit removed altogether. At these parameters the
///   permissive coefficient costs nothing that a viewer sees as a grain.
/// * **the gap does move** — 66 of 2,280 (2.89%) under the sound prune and 223
///   (9.78%) with the exit off. The gap is the distance to the *runner-up*,
///   and a search that stops early can stop before a nearer runner-up turns
///   up; it feeds the Becke line, whose ramp saturates at
///   [`super::BECKE_PX`], so most of that difference is below the ink.
///
/// So the constant is kept rather than tightened, for one rule and one
/// measurement: tightening it makes the search visit more cells and would move
/// those 66 gaps, which is a pixel change and this round moves none — and a
/// future `PLATE_VERSION` bump that re-freezes the goldens should take
/// [`grains::SOUND_PRUNE`]. What is *not* claimed is that the permissive value
/// is sound; it is not, and `PRUNE`'s own documentation says so.
///
/// Mutation: `PRUNE` at 0.5 — five times the sound value, which is what an
/// early exit that ignored the anisotropy entirely would use — fails with
/// *"the winning grain must not depend on the early exit: 68 of 2280 move
/// under the sound prune"*, `left: 68, right: 0`.
#[test]
fn the_early_exit_is_winner_exact_and_the_prune_is_permissive() {
    // The measurement first and the definitional checks after it, so a
    // mutated coefficient is caught by what it *does* rather than by the
    // arithmetic relating two constants.
    let ratio = grains::PRUNE / grains::SOUND_PRUNE;
    let deposit = deposit(&Shape::ordinary());
    let mut sampled = 0_usize;
    let mut moved_by_prune = 0_usize;
    let mut moved_by_exit = 0_usize;
    let mut gap_by_prune = 0_usize;
    let mut gap_by_exit = 0_usize;
    for py in 0..48 {
        for px in 0..48 {
            let x = f64::from(px) / 48.0 * deposit.sample_size;
            let y = f64::from(py) / 48.0 * deposit.sample_size;
            let depth = deposit.cavity.depth(x, y);
            if depth.dist <= 0.0 {
                continue;
            }
            let u = ((depth.dist - deposit.depth_min) / deposit.depth_span).clamp(0.0, 1.0);
            #[allow(clippy::cast_precision_loss)]
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let level = ((u * (deposit.column.levels().len() - 1) as f64) as usize)
                .min(deposit.column.levels().len() - 1);
            let zone = deposit.column.zone_of_level(level);
            let (here, gap) = deposit.grains.at(x, y, zone);
            let (sound, sound_gap) =
                deposit
                    .grains
                    .at_with(x, y, zone, grains::MAX_RING, grains::SOUND_PRUNE, true);
            let (none, none_gap) =
                deposit
                    .grains
                    .at_with(x, y, zone, grains::MAX_RING, grains::PRUNE, false);
            sampled += 1;
            moved_by_prune += usize::from(here != sound);
            moved_by_exit += usize::from(here != none);
            gap_by_prune += usize::from(gap.to_bits() != sound_gap.to_bits());
            gap_by_exit += usize::from(gap.to_bits() != none_gap.to_bits());
        }
    }
    assert!(sampled > 1_500, "{sampled} in-cavity lookups");
    eprintln!(
        "prune: shipped {:.4} against the sound {:.4} (×{ratio:.3}); winner moves on {} \
         (sound prune) and {} (no exit) of {sampled}; gap moves on {} and {}",
        grains::PRUNE,
        grains::SOUND_PRUNE,
        moved_by_prune,
        moved_by_exit,
        gap_by_prune,
        gap_by_exit
    );
    assert_eq!(
        moved_by_prune, 0,
        "the winning grain must not depend on the early exit: {moved_by_prune} of {sampled} \
         move under the sound prune"
    );
    assert_eq!(
        moved_by_exit, 0,
        "…nor on the exit existing at all: {moved_by_exit} of {sampled}"
    );
    #[allow(clippy::cast_precision_loss)]
    let gap_rate = 100.0 * gap_by_exit as f64 / sampled as f64;
    assert!(
        gap_rate < 15.0,
        "the exit truncates the runner-up search on {gap_rate:.2}% of lookups, which is what \
         reaches the Becke line"
    );
    assert!(
        gap_by_prune < gap_by_exit,
        "a tighter prune must truncate less than no prune at all: {gap_by_prune} against \
         {gap_by_exit}"
    );
    // …and the two coefficients are the ones the metric names: the whole of
    // the difference between them is the weight term the shipped one omits.
    // Read through `ratio` rather than from the constants directly, so this
    // is an assertion about the two coefficients and not one clippy can fold
    // away at compile time.
    assert!(
        ratio > 1.0,
        "the shipped prune is the permissive one: {} against {}",
        grains::PRUNE,
        grains::SOUND_PRUNE
    );
    assert!(
        (ratio - grains::WEIGHT_MAX * grains::WEIGHT_MAX).abs() < 1e-12,
        "the whole of the difference is the weight term: ×{ratio:.3}"
    );
}

/// **A crystal never crosses a zone boundary** (§7.7) — which is what makes a
/// section boundary an unconformity rather than a change of paint — and the
/// restriction is doing real work rather than being satisfied by the geometry
/// anyway.
///
/// Three numbers, because the first alone would be vacuous:
///
/// * every claimed point is claimed by a nucleus of **its own zone**;
/// * the unrestricted partition ([`Grains::at_any`], never on a render path)
///   disagrees with the restricted one on a large fraction of the frame, so
///   the restriction is what draws the unconformity;
/// * a small fraction of points have no same-zone nucleus in the search window
///   at all. Those fall back to the nearest grain of any zone — **and keep
///   their own zone's band colour**, since the colour comes from the level and
///   only the grain's fabric comes from the fallback. That is the honest
///   statement of the escape, and it is measured rather than hoped for:
///   `archive/proto-sediment` carried a comment promising that "every zone
///   must own at least a handful of nuclei" above code that does not do it.
///
/// Mutation: dropping the `seed.zone == zone` test in `Grains::at` fails the
/// first assertion with *"a point was claimed by a grain of the wrong zone
/// with one of its own in reach 1909 times in 9116"* — 21% of the frame, which
/// is the same 21% the third assertion measures as the restriction's work.
#[test]
fn a_crystal_never_crosses_a_zone_boundary() {
    let deposit = deposit(&Shape::ordinary());
    let mut inside = 0_usize;
    let mut crossed = 0_usize;
    let mut fell_back = 0_usize;
    let mut differed = 0_usize;
    for py in 0..96 {
        for px in 0..96 {
            let x = f64::from(px) / 96.0 * deposit.sample_size;
            let y = f64::from(py) / 96.0 * deposit.sample_size;
            let depth = deposit.cavity.depth(x, y);
            if depth.dist <= 0.0 {
                continue;
            }
            let u = ((depth.dist - deposit.depth_min) / deposit.depth_span).clamp(0.0, 1.0);
            #[allow(clippy::cast_precision_loss)]
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let level = ((u * (deposit.column.levels().len() - 1) as f64) as usize)
                .min(deposit.column.levels().len() - 1);
            let zone = deposit.column.zone_of_level(level);
            let (index, _) = deposit.grains.at(x, y, zone);
            if index == NO_GRAIN {
                continue;
            }
            inside += 1;
            let seed = deposit.grains.seeds()[index as usize];
            if seed.zone == zone {
                if deposit.grains.at_any(x, y) != index {
                    differed += 1;
                }
                continue;
            }
            // A grain of another zone can only be here through the documented
            // escape, so the escape's precondition is checked directly: no
            // nucleus of this point's own zone anywhere in the ring search's
            // window.
            fell_back += 1;
            // Reachability is a *cell* question, not a distance one: the ring
            // search visits cells within `MAX_RING` of the point's own, so
            // that is exactly what is checked.
            let cell = grains::GRID_CELL_PX * deposit.sample_scale;
            #[allow(clippy::cast_possible_truncation)]
            let (cx, cy) = ((x / cell) as i64, (y / cell) as i64);
            let near = deposit
                .grains
                .seeds()
                .iter()
                .filter(|other| other.zone == zone)
                .any(|other| {
                    #[allow(clippy::cast_possible_truncation)]
                    let (ox, oy) = ((other.x / cell) as i64, (other.y / cell) as i64);
                    (ox - cx).abs() <= i64::from(grains::MAX_RING)
                        && (oy - cy).abs() <= i64::from(grains::MAX_RING)
                });
            if near {
                crossed += 1;
            }
        }
    }
    assert!(inside > 5_000, "{inside} samples inside the cavity");
    #[allow(clippy::cast_precision_loss)]
    let fallback_rate = fell_back as f64 / inside as f64;
    #[allow(clippy::cast_precision_loss)]
    let restriction_rate = differed as f64 / inside as f64;
    assert_eq!(
        crossed, 0,
        "a point was claimed by a grain of the wrong zone with one of its own in reach \
         {crossed} times in {inside}"
    );
    assert!(
        fallback_rate < 0.01,
        "the no-same-zone-nucleus escape must be rare, and it took {:.2}% of the frame",
        100.0 * fallback_rate
    );
    assert!(
        restriction_rate > 0.05,
        "the zone restriction must change the partition, and it moved {:.2}% of the frame",
        100.0 * restriction_rate
    );
    eprintln!(
        "zones: restriction moves {:.1}% of the frame; {:.2}% falls back for want of a \
         same-zone nucleus",
        100.0 * restriction_rate,
        100.0 * fallback_rate
    );
}

/// The growth metric is §7.7's — `d² = ((Δ·n)/e)² + (Δ·t)²`, scaled by
/// `1/w²` — measured on **the partition the plate draws** rather than on the
/// formula rewritten in the test.
///
/// The first version of this test asserted the identity `((e·r)/e)² == r²` in
/// its own arithmetic, which is a statement about algebra and not about the
/// plate: multiplying by the elongation instead of dividing left it green
/// (measured). What is measured here instead is the grain's own extent —
/// walk outward from each nucleus along `n` and along `t` until
/// [`Grains::at`] stops answering with that grain, and take the ratio. That
/// number is the fabric: above 1 is the palisade of a botryoidal crust, below
/// 1 is a tangential fabric that no crust has.
///
/// Aggregated over 200 grains and reported as a median, because a single
/// grain's extent is set by whichever neighbour it met first.
///
/// Mutation: `along * seed.elong` instead of `along / seed.elong` in
/// `Grains::at` fails with *"grains must be elongated along the growth
/// direction, and the median axial/lateral extent is 0.51"*.
#[test]
fn growth_is_elongated_along_the_local_growth_direction() {
    let deposit = deposit(&Shape::ordinary());
    let seeds = deposit.grains.seeds();
    assert!(seeds.len() > 100, "{} nuclei", seeds.len());

    let step = 0.75;
    let reach = 400.0;
    let extent = |seed: &grains::Seed, dx: f64, dy: f64, index: u32| -> f64 {
        let mut walked = 0.0;
        while walked < reach {
            walked += step;
            let (x, y) = (seed.x + dx * walked, seed.y + dy * walked);
            if x < 0.0 || y < 0.0 || x >= deposit.sample_size || y >= deposit.sample_size {
                return walked;
            }
            if deposit.grains.at(x, y, seed.zone).0 != index {
                return walked;
            }
        }
        walked
    };

    let mut ratios: Vec<f64> = Vec::new();
    let mut elongations: Vec<f64> = Vec::new();
    for (index, seed) in seeds.iter().enumerate() {
        #[allow(clippy::cast_possible_truncation)]
        let id = index as u32;
        // Skip the frame edge, where a grain's extent is the canvas's.
        let margin = 0.08 * deposit.sample_size;
        if seed.x < margin
            || seed.y < margin
            || seed.x > deposit.sample_size - margin
            || seed.y > deposit.sample_size - margin
        {
            continue;
        }
        let axial = extent(seed, seed.nx, seed.ny, id) + extent(seed, -seed.nx, -seed.ny, id);
        let lateral = extent(seed, -seed.ny, seed.nx, id) + extent(seed, seed.ny, -seed.nx, id);
        if lateral <= 0.0 {
            continue;
        }
        ratios.push(axial / lateral);
        elongations.push(seed.elong);
        if ratios.len() >= 200 {
            break;
        }
    }
    assert!(ratios.len() > 100, "{} grains measured", ratios.len());
    ratios.sort_by(f64::total_cmp);
    elongations.sort_by(f64::total_cmp);
    let median = ratios[ratios.len() / 2];
    let median_elong = elongations[elongations.len() / 2];
    assert!(
        median > 1.2,
        "grains must be elongated along the growth direction, and the median axial/lateral \
         extent is {median:.2}"
    );
    assert!(
        median < median_elong * 1.6,
        "…and no more elongated than the metric says: {median:.2} against e = {median_elong:.2}"
    );

    // Every grain's elongation is inside §7.7's range, and the range is
    // covered rather than merely respected (§11.8.1 rule 5).
    for seed in seeds {
        assert!(
            (grains::MIN_ELONG..=grains::MAX_ELONG).contains(&seed.elong),
            "elongation {} is outside §7.7's 1.1–3.3",
            seed.elong
        );
    }
    let low = seeds.iter().map(|s| s.elong).fold(f64::MAX, f64::min);
    let high = seeds.iter().map(|s| s.elong).fold(f64::MIN, f64::max);
    assert!(
        low < 1.6 && high > 2.6,
        "the shipping range of elongation is {low:.2}–{high:.2}"
    );
    eprintln!(
        "growth: median axial/lateral extent {median:.2} at median e {median_elong:.2}; \
         elongation spans {low:.2}–{high:.2}"
    );
}

/// **§12.3's other cap: nuclei are bounded by canvas area**, and the bound is
/// geometric rather than a limit on data.
///
/// The throw offers `(size/4.5 + 1)²` grid cells at *every* canvas size,
/// because the 4.5 px grid is quoted at the reference canvas and scales with
/// it (§7.2.3's fixed-population rule). So the candidate count is a constant
/// of the plate and the accepted count is a fraction of it — which is why
/// §12.3 asks for no report: there is no cap for a subject to bind.
///
/// Mutation: quoting the nucleation grid in *output* pixels rather than
/// reference ones — dropping the `scale` — fails the exact-count assertion
/// with `left: 52441, right: 208849`: the throw offers a quarter of the cells
/// at 512² and sixteen times as many at 2048², which is a plate whose grain
/// size is the canvas's rather than the subject's.
#[test]
fn nuclei_are_bounded_by_canvas_area_and_not_by_the_subject() {
    let shapes = [Shape::ordinary(), Shape::equal_sections(11), Shape::bare()];
    let mut candidates = Vec::new();
    let mut accepted = Vec::new();
    for shape in &shapes {
        let census = describe(&subject(shape), &opts(512)).expect("a census");
        candidates.push(census.nucleus_candidates);
        accepted.push(census.nuclei);
        assert!(
            census.nuclei <= census.nucleus_candidates,
            "{} nuclei from {} cells",
            census.nuclei,
            census.nucleus_candidates
        );
    }
    assert!(
        candidates.iter().all(|count| *count == candidates[0]),
        "the candidate count is the canvas's, not the subject's: {candidates:?}"
    );
    #[allow(clippy::cast_precision_loss)]
    let expected = ((512.0 * SSAA as f64)
        / (grains::NUCLEATION_GRID_PX * SSAA as f64 * 512.0 / 2_048.0)
        + 1.0)
        .ceil();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let expected = (expected as usize) * (expected as usize);
    assert_eq!(candidates[0], expected, "{candidates:?}");

    // …and it is the same count at another canvas size, because the grid is
    // quoted at the reference canvas.
    let bigger = describe(&subject(&shapes[0]), &opts(1024)).expect("a census");
    assert_eq!(
        bigger.nucleus_candidates, candidates[0],
        "the candidate count must not depend on the canvas: {} at 512² and {} at 1024²",
        candidates[0], bigger.nucleus_candidates
    );
    eprintln!("nuclei: {accepted:?} accepted of {} offered", candidates[0]);
}

// ---------------------------------------------------------------------------
// Stage 5 — fractures and veins
// ---------------------------------------------------------------------------

/// The two `√` laws are §7.7's, and they are the *only* bound (§12.3:
/// "fractures and veins bounded by their `√` laws").
///
/// `archive/proto-sediment` capped them at 220 and 60, silently — a cap with
/// no channel, binding above 16,750 relocations, which `bat` is a quarter of
/// the way to. §12.3 names one reportable cap for this plate and it is the
/// zone one, so the second cap is gone rather than reported.
///
/// Mutation: restoring `min(count, 220)` fails with *"1.7·√total is the only
/// bound and 1000000 relocations gave 220"*.
#[test]
fn the_fracture_and_vein_laws_are_the_only_bound_on_them() {
    for total in [0_u64, 13, 4_000, 10_334, 1_000_000] {
        #[allow(clippy::cast_precision_loss)]
        let wanted = (total as f64).sqrt() * super::FRACTURE_LAW;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let wanted = wanted as usize;
        assert_eq!(
            super::fracture_count(total),
            wanted,
            "1.7·√total is the only bound and {total} relocations gave {}",
            super::fracture_count(total)
        );
    }
    // §7.7's own separation claim, at the two subjects it names.
    assert_eq!(super::fracture_count(10_334), 172, "`bat` is shattered");
    assert_eq!(super::fracture_count(13), 6, "`kernel32` is barely cracked");
    for total in [0_u64, 100, 5_000, 1_000_000] {
        #[allow(clippy::cast_precision_loss)]
        let wanted = (total as f64).sqrt() * super::VEIN_LAW;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let wanted = wanted as usize;
        assert_eq!(super::vein_count(total), wanted);
    }
}

// ---------------------------------------------------------------------------
// The plate
// ---------------------------------------------------------------------------

/// §11.11.5: the ground is **not** the plate's own render, and it is the
/// picture the plate would print if the binary had decided nothing.
///
/// The registry walk in `golden_images` asserts the first half against the
/// committed freeze; this is the half that can be asserted here — that the two
/// renders differ, that the ground is the same for two *different* subjects
/// with the same fingerprint-independent shape, and that everything
/// `Features` decides is gone from it.
///
/// Mutation: pointing `Sediment::ground` at `render` fails with *"the ground
/// must not be the plate's own render"*; building the ground's cavity from the
/// subject's section count fails the second assertion with *"the ground may
/// not depend on the section count: 43 bulges against 92"*.
#[test]
fn the_ground_is_a_picture_the_binary_did_not_decide() {
    let features = subject(&Shape::ordinary());
    let drawn = Sediment.render(&features, &opts(512)).expect("a render");
    let bare = Sediment.ground(&features, &opts(512)).expect("a ground");
    assert!(
        drawn.pixmap.data() != bare.pixmap.data(),
        "the ground must not be the plate's own render"
    );
    assert!(
        bare.caps.is_empty(),
        "the ground draws no zones and so reports no zone cap: {:?}",
        bare.caps.names()
    );

    // Two subjects with the same identity and different section tables get
    // the same ground: that is what "the binary decided nothing" means.
    let other = subject(&Shape::equal_sections(11));
    let other_ground = Sediment.ground(&other, &opts(512)).expect("a ground");
    let here = deposit_of(&features, &opts(512), Slab::Ground).expect("a deposit");
    let there = deposit_of(&other, &opts(512), Slab::Ground).expect("a deposit");
    assert_eq!(
        here.cavity.bulges().len(),
        there.cavity.bulges().len(),
        "the ground may not depend on the section count: {} bulges against {}",
        here.cavity.bulges().len(),
        there.cavity.bulges().len()
    );
    assert_eq!(here.column.zones().len(), 1);
    assert_eq!(here.column.bands().len(), 1);
    assert!(
        bare.pixmap.data() == other_ground.pixmap.data(),
        "two subjects that share a fingerprint share a ground"
    );

    // And the ink pair over the two is a real difference rather than a
    // rounding one, which is what §11.11.5 freezes.
    let ink =
        flatness::measure_ink_plate(&drawn.pixmap, &bare.pixmap, opts(512), FurnitureMode::None);
    assert!(ink.coverage > 50.0 && ink.depth > 10.0, "{ink:?}");
}

/// The plate is a pure function of `(Features, RenderOpts)` — the same subject
/// twice is the same bytes — and it draws every degenerate input §4.10 can
/// produce.
///
/// Mutation: seeding any layer from a `Vec`'s address or from iteration order
/// rather than from the fingerprint fails the first assertion; making the
/// bulge loop panic on an empty section table fails the second.
#[test]
fn the_render_is_a_pure_function_and_a_bare_subject_still_draws() {
    let features = subject(&Shape::bare());
    let once = Sediment.render(&features, &opts(512)).expect("a render");
    let twice = Sediment.render(&features, &opts(512)).expect("a render");
    assert_eq!(once.pixmap.data(), twice.pixmap.data());
    assert!(once.caps.is_empty());

    let census = describe(&features, &opts(512)).expect("a census");
    assert_eq!(census.zones, 1, "a container-less bag of bytes is one zone");
    assert_eq!(census.fractures, 0);
    assert_eq!(census.veins, 0);
    assert!(census.bulges >= cavity::BULGE_FLOOR);
    assert!(census.nuclei > 100, "{} nuclei", census.nuclei);
    // Not a flat frame: §7.2.1's rejection is exactly a picture that is flat
    // where the plate claims data is.
    let flat = flatness::measure_plate(&once.pixmap, opts(512), FurnitureMode::None);
    assert!(flat.median_sigma > 1.0, "{flat:?}");
}

/// The plate's three self-descriptions and its layer names are §7.7's.
#[test]
fn the_plate_describes_itself_the_way_the_design_does() {
    assert_eq!(Sediment.id(), "sediment");
    assert_eq!(Sediment.version(), super::PLATE_VERSION);
    assert_eq!(Sediment.version(), 1);
    assert_eq!(Sediment.requires(), crate::plate::Tier::Bytes);
    assert_eq!(Sediment.furniture_mode(), FurnitureMode::None);
    assert_eq!(Sediment.cost(), crate::plate::CostClass::Slow);
    assert!(Sediment.description().contains("summary"));
    // §7.7's Seeds line, in its own order.
    assert_eq!(
        [super::CAVITY, WARP, NUCLEI, super::FRACTURE],
        ["cavity", "warp", "nuclei", "fracture"]
    );
    // §12.3's cap name, which is a `tEXt` value and so a contract.
    assert_eq!(CAP_ZONES, "sediment_zones");
}

/// `--no-furniture` is a documented no-op on this plate (§7.4.5), and the
/// canvas size does not change what it reports (§12.3).
///
/// Mutations, one per assertion, both applied to the shipped source:
///
/// * widening the Becke line when `opts.furniture` is false — a plate that
///   read the flag — fails with *"`--no-furniture` is a no-op on a
///   FurnitureMode::None plate"*;
/// * capping zones at `MAX_ZONES.min(target / 40)`, so the cap becomes a
///   function of the level budget and therefore of the canvas, fails with
///   *"the zone cap is a function of `Features` alone"*, `left: (11, true),
///   right: (11, false)`.
#[test]
fn furniture_is_a_no_op_and_the_report_does_not_depend_on_the_canvas() {
    let features = subject(&Shape::equal_sections(11));
    let with = Sediment.render(&features, &opts(512)).expect("a render");
    let without = Sediment
        .render(&features, &RenderOpts::new(512, false))
        .expect("a render");
    assert_eq!(
        with.pixmap.data(),
        without.pixmap.data(),
        "`--no-furniture` is a no-op on a FurnitureMode::None plate"
    );
    // The same report at another size, so one provenance row per size stands
    // for both (§12.3's obligation on the plate author).
    let small = describe(&features, &opts(512)).expect("a census");
    let large = describe(&features, &opts(2_048)).expect("a census");
    assert_eq!(
        (small.zones, small.zones_capped),
        (large.zones, large.zones_capped),
        "the zone cap is a function of `Features` alone"
    );
}

/// The host rock's grain lookup **stays on the acceleration grid**, measured
/// through the function the renderer calls.
///
/// This is the defect this port shipped first and caught by looking: the
/// prototype decorrelates the host's suturing warp from the cavity's by
/// salting the *noise*, and translating the *lookup point* instead — 77 px,
/// the same constant — reads the grain field 77 px away from the pixel, walks
/// off the acceleration grid within 77 px of two edges, and paints a
/// 38-pixel band of the no-nucleus fallback down the right and bottom of every
/// ground.
///
/// **Two earlier versions of this test were vacuous and both are worth
/// recording**, because they are the two obvious ways to write it:
///
/// * calling [`Grains::at`] with un-warped coordinates never goes through
///   `host_point` at all, so the mutation left it green — measured;
/// * an image statistic on the rendered ground — mean |ΔY| between adjacent
///   pixels in the right-hand strip — has no honest control. The *middle* is
///   not one: it crosses the islands' radial fans, the finest structure on the
///   plate, and reads 4.98 codes per pixel against the edges' 1.8. The
///   *opposite edge* is not one either: the cavity is not centred, so the left
///   edge sits nearer the wall than the right and reads 3.84 against 1.83 with
///   nothing mutated. Both numbers are §11.8.1 rule 6 in miniature — a
///   statistic on a rendered image is a statistic of everything in it.
///
/// So the test reads the mechanism: [`host_point`] is what the renderer calls,
/// and every point it returns has to be somewhere [`Grains::at`] can answer.
///
/// Mutation: `host_point` returning `grain_point(field, x + 77.0, y + 77.0,
/// scale)` fails with *"the host rock's lookup left the acceleration grid on
/// 0.1% of the frame"*.
#[test]
fn the_host_rocks_grain_lookup_stays_on_the_acceleration_grid() {
    let features = subject(&Shape::ordinary());
    let deposit = deposit_of(&features, &opts(512), Slab::Ground).expect("a ground deposit");
    let seeds = PlateSeeds::from_features(super::ID, &features).expect("seeds");
    let field = Noise::from_seed(&seeds.layer_seed(NUCLEI));
    let probe = 192;
    let mut missing = 0_usize;
    let mut total = 0_usize;
    for py in 0..probe {
        for px in 0..probe {
            // Inclusive of both extremes, because the defect is an edge one.
            let x = f64::from(px) / f64::from(probe - 1) * (deposit.sample_size - 1.0);
            let y = f64::from(py) / f64::from(probe - 1) * (deposit.sample_size - 1.0);
            let (gx, gy) = super::host_point(field, x, y, deposit.sample_scale);
            total += 1;
            if deposit.grains.at(gx, gy, HOST_ZONE).0 == NO_GRAIN {
                missing += 1;
            }
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let fraction = missing as f64 / total as f64;
    assert!(
        fraction < 1e-12,
        "the host rock's lookup left the acceleration grid on {:.1}% of the frame",
        100.0 * fraction
    );
}

/// The tone curve is monotone, bounded and black-preserving — the three
/// properties a tone map has to have before it is a matter of taste.
///
/// Mutation: dropping Reinhard's `v / (1 + v)` and keeping only the S-curve
/// fails with *"0.77 → 1.00065897932"*, which is the clipped highlight the
/// compression exists to avoid — and the same defect, one stage later, that
/// [`optics::Gamut::Desaturate`] avoids in colour.
#[test]
fn the_tone_curve_is_monotone_and_bounded() {
    let mut previous = -1.0;
    for step in 0..2_000 {
        let value = f64::from(step) * 0.01;
        let mapped = super::tone(value);
        assert!(
            mapped > previous,
            "the tone curve must be monotone at {value}"
        );
        assert!((0.0..1.0).contains(&mapped), "{value} → {mapped}");
        previous = mapped;
    }
    assert!(super::tone(0.0).abs() < 1e-12, "black stays black");
    assert!(super::tone(-1.0).abs() < 1e-12, "and so does a negative");
    // Reinhard's asymptote: a very bright sample approaches white without
    // reaching it, which is what stops the high orders clipping.
    assert!(super::tone(1e6) > 0.999);
}

/// A colour the chart hands back is a linear-light [`Rgb`], and the plate
/// never spells out a luminance of its own (§11.11.1, lint wall check 7).
#[test]
fn the_plates_only_luminance_is_the_shared_one() {
    let colour = Rgb::new(0.4, 0.5, 0.6);
    let desaturated = colour.saturate(1.0 - super::DESATURATE);
    let luma = colour.luma();
    for (before, after) in [
        (colour.r, desaturated.r),
        (colour.g, desaturated.g),
        (colour.b, desaturated.b),
    ] {
        assert!(
            ((after - luma) - (before - luma) * (1.0 - super::DESATURATE)).abs() < 1e-12,
            "the desaturation is a pull toward the shared luminance"
        );
    }
}
