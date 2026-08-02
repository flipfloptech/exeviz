//! Unit tests for the plate's own parameter derivation (design §7.14).
//!
//! The geometry is tested where it lives ([`super::tiling`], [`super::strap`]);
//! what is tested here is the *table* — every row of §7.14's parameter list,
//! every row of its degraded form, and the two rules the design changed from
//! the prototype.

use exeviz_core::features::{
    Arch, BinaryFormat, ByteClass, ByteFeatures, CallEdge, CallTarget, ClassMapBuilder,
    CodeFeatures, Container, DigramField, Discovery, DiscoveryProvenance, EntropyCurve, Features,
    FingerprintKind, Function, Identity, InputInfo, OpClass, RelocDensity, Section, SectionKind,
    StringSample, TrigramCloud, ValueCurve, ANALYSIS_VERSION, FEATURES_FORMAT_VERSION,
    NORMALIZATION_VERSION, PERM_R, PERM_X, TOOL_VERSION,
};

use super::*;

const FILE_SIZE: u64 = 8_192;

/// A sidecar with the byte tier filled in and the code tier configurable.
fn features(sketch: [u64; 8], functions: usize) -> Features {
    let entropy = EntropyCurve {
        window: EntropyCurve::window_size_for(FILE_SIZE),
        values_q: (0..EntropyCurve::window_count_for(FILE_SIZE))
            .map(|window| {
                #[allow(clippy::cast_possible_truncation)]
                let value = (1_200 + window * 97).min(4_096) as u16;
                value
            })
            .collect(),
    };
    let mut class_map = ClassMapBuilder::new();
    class_map.push(ByteClass::Header, 512);
    class_map.push(ByteClass::Code, 3_072);
    class_map.push(ByteClass::CodeUnclaimed, 256);
    class_map.push(ByteClass::Data, 2_048);
    class_map.push(ByteClass::HighEntropy, 1_024);
    class_map.push(ByteClass::ZeroRun, 1_280);

    // A synthetic file, so the byte tier is self-consistent: the digram field
    // and the trigram cloud are counted off the same bytes `finalize()` will
    // check them against.
    #[allow(clippy::cast_possible_truncation)]
    let file: Vec<u8> = (0..FILE_SIZE).map(|o| (o % 251) as u8).collect();
    let mut counts = [0_u32; 65_536];
    for pair in file.windows(2) {
        counts[DigramField::cell_index(pair[0], pair[1])] += 1;
    }
    let stride = TrigramCloud::stride_for(FILE_SIZE);
    let points: Vec<[u8; 3]> = (0..file.len().saturating_sub(2))
        .step_by(stride as usize)
        .map(|offset| [file[offset], file[offset + 1], file[offset + 2]])
        .collect();

    let code = CodeFeatures {
        functions: (0..functions)
            .map(|index| {
                #[allow(clippy::cast_possible_truncation)]
                let index = index as u32;
                let cfg_edges = 9 + index % 5;
                let basic_blocks = 7 + index % 3;
                Function {
                    index,
                    entry_va: 0x1000 + u64::from(index) * 64,
                    ranges: vec![(0x1000 + u64::from(index) * 64, 64)],
                    claimed_len: 64,
                    name: None,
                    discovery: Discovery::Symbol,
                    fingerprint_member: true,
                    norm_hash: format!("{:02x}", index % 256).repeat(16),
                    instr_count: 20,
                    basic_blocks,
                    cfg_edges,
                    cyclomatic: Function::cyclomatic_for(cfg_edges, basic_blocks),
                    loop_depth_max: 1,
                    branch_count: 3,
                    opclass_mix_b64: Function::encode_opclass_mix(&[1; 16]),
                    len_hist: [2, 4, 6, 4, 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0],
                    callees_out: 2,
                    callers_in: 1,
                }
            })
            .collect(),
        call_edges: (0..functions.saturating_sub(1))
            .map(|index| {
                #[allow(clippy::cast_possible_truncation)]
                let index = index as u32;
                CallEdge {
                    from: index,
                    to: CallTarget::Function(index + 1),
                    count: 1,
                }
            })
            .collect(),
        thunks: Vec::new(),
        texture: exeviz_core::features::CodeTexture::empty(),
        opclass_totals: {
            let mut totals = [4_u64; 16];
            totals[OpClass::CondBranch.index()] = 40;
            totals[OpClass::Call.index()] = 20;
            totals
        },
    };

    let mut features = Features {
        format_version: FEATURES_FORMAT_VERSION,
        analysis_version: ANALYSIS_VERSION,
        tool_version: TOOL_VERSION.to_owned(),
        input: InputInfo {
            filename: "girih-sample.elf".to_owned(),
            file_size: FILE_SIZE,
            file_blake3: "5a".repeat(32),
            format: BinaryFormat::Elf64,
            arch: Arch::X86_64,
            little_endian: true,
            entry_va: 0x1000,
        },
        identity: Identity {
            kind: if functions == 0 {
                FingerprintKind::ByteOnly
            } else {
                FingerprintKind::Semantic
            },
            fingerprint: "7c1d".repeat(16),
            normalization_version: NORMALIZATION_VERSION,
            sketch,
            discovery: DiscoveryProvenance::none(),
        },
        container: Container {
            sections: vec![Section {
                index: 0,
                name: ".text".to_owned(),
                kind: SectionKind::Code,
                va: 0x1000,
                vsize: 4_096,
                file_off: 512,
                file_size: 4_096,
                perms: PERM_R | PERM_X,
                entropy_q: entropy.mean_q(FILE_SIZE, 512, 512 + 4_096).unwrap_or(0),
                class_tally: {
                    let mut tally = [0_u64; 13];
                    tally[ByteClass::Code.index()] = 4_096;
                    tally
                },
            }],
            segments: Vec::new(),
            imports: Vec::new(),
            exports: Vec::new(),
            relocs: RelocDensity::empty(),
            strings: StringSample::empty(),
        },
        bytes: ByteFeatures {
            entropy,
            value_curve: ValueCurve::for_bytes(&file),
            digram: DigramField::from_counts(&counts),
            trigram: TrigramCloud::from_points(stride, &points),
            class_map: class_map.finish(),
        },
        code,
        warnings: Vec::new(),
        finalized: false,
    };
    features.finalize();
    features
}

fn seeds(features: &Features) -> PlateSeeds {
    PlateSeeds::from_features(ID, features).expect("a well-formed fingerprint")
}

fn params_of(features: &Features) -> Params {
    Params::derive(features, &seeds(features)).expect("the parameters derive")
}

#[test]
fn the_plate_describes_itself_the_way_the_design_does() {
    let plate = Girih;
    assert_eq!(plate.id(), "girih");
    assert_eq!(plate.version(), PLATE_VERSION);
    assert_eq!(plate.version(), 1, "§7.14 ships girih at PLATE_VERSION 1");
    assert_eq!(plate.requires(), Tier::Bytes);
    assert_eq!(plate.furniture_mode(), FurnitureMode::Integral);
    assert_eq!(plate.cost(), CostClass::Medium);
    // §7.2.4: the description says whether the plate is a map or a summary,
    // and §7.14 calls this one's bandwidth thin.
    assert!(plate.description().contains("summary"));
    assert!(plate.description().contains("thin"));
}

/// §7.14: `m = 4 + (lane₂ mod 3)`, and nothing else feeds it.
#[test]
fn the_symmetry_order_is_lane_two_alone() {
    for lane in 0..12_u64 {
        let mut sketch = [0_u64; 8];
        sketch[2] = lane;
        #[allow(clippy::cast_possible_truncation)]
        let expected = MIN_GRIDS + (lane % 3) as usize;
        assert_eq!(symmetry_order(&sketch), expected);
    }
    // All three orders are reachable, and only those three: 14-fold is not
    // offered (§7.14).
    let reachable: std::collections::BTreeSet<usize> = (0..24_u64)
        .map(|lane| {
            let mut sketch = [0_u64; 8];
            sketch[2] = lane;
            symmetry_order(&sketch)
        })
        .collect();
    assert_eq!(
        reachable,
        [4, 5, 6]
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>()
    );

    // …and the other seven lanes do not move it, which is the half that says
    // "an identity draw from *this* lane" rather than "from the sketch".
    let base = features([11, 22, 33, 44, 55, 66, 77, 88], 40);
    let baseline = params_of(&base).grids;
    for lane in [0, 1, 3, 4, 5, 6, 7] {
        let mut sketch = [11, 22, 33, 44, 55, 66, 77, 88];
        sketch[lane] = 0xdead_beef_0bad_f00d;
        let moved = features(sketch, 40);
        assert_eq!(
            params_of(&moved).grids,
            baseline,
            "lane {lane} moved the symmetry order"
        );
    }
}

/// The reason §7.14 gives for preferring a lane to a fingerprint byte: a lane
/// survives a rebuild.
#[test]
fn the_symmetry_order_survives_a_fingerprint_avalanche() {
    let a = features([11, 22, 33, 44, 55, 66, 77, 88], 40);
    let mut b = a.clone();
    b.identity.fingerprint = "3f9c".repeat(16);
    assert_ne!(a.identity.fingerprint, b.identity.fingerprint);
    assert_eq!(params_of(&a).grids, params_of(&b).grids);
    assert_eq!(params_of(&a).scheme.name, params_of(&b).scheme.name);
    // The *fine* half of the offsets does move, which is the other half of
    // §6.4's contrast: coarse look from the sketch, fine detail from the
    // layer seeds.
    assert_ne!(params_of(&a).offsets, params_of(&b).offsets);
}

/// §7.14's grid-offset rule, both halves.
#[test]
fn the_grid_offsets_are_lanes_four_to_seven_mixed_with_j() {
    let sketch = [1, 2, 3, 4, 0x1111_2222_3333_4444, 0x5555, 0x9999, 0xabcd];
    let noise = LayerNoise::from_u64(0);
    for grids in MIN_GRIDS..=MAX_GRIDS {
        let offsets = grid_offsets(&sketch, noise, grids);
        assert_eq!(offsets.len(), grids);
        for offset in &offsets {
            assert!((0.0..1.0).contains(offset), "γ escaped [0, 1): {offset}");
        }
        // The mixing is what keeps γ_4 from being γ_0 — without it the two
        // families would be exactly coincident and the tiling would degenerate
        // to a lower symmetry (§7.14).
        if grids > MIN_GRIDS {
            assert!(
                (offsets[4] - offsets[0]).abs() > 1e-6,
                "γ_4 and γ_0 coincide: {:?}",
                offsets
            );
        }
    }
    // The coarse half really is the lane: change one lane and exactly the
    // offsets that read it move.
    let mut moved = sketch;
    moved[6] = 0xffff_0000_ffff_0000;
    let before = grid_offsets(&sketch, noise, 6);
    let after = grid_offsets(&moved, noise, 6);
    assert!((before[0] - after[0]).abs() < 1e-12, "lane 6 moved γ_0");
    assert!(
        (before[2] - after[2]).abs() > 1e-9,
        "lane 6 did not move γ_2"
    );
}

/// §7.14 refuses the prototype's pinning of `Σγ` to an integer.
#[test]
fn the_offset_sum_is_not_pinned() {
    // Over a spread of sketches the fractional part of Σγ must be spread too;
    // pinning would leave it at (nearly) zero every time.
    let noise = LayerNoise::from_u64(0x1234_5678);
    let mut near_integer = 0;
    let samples = 64;
    for seed in 0..samples {
        let sketch = [
            0,
            0,
            0,
            0,
            seed * 7 + 1,
            seed * 13 + 2,
            seed * 29 + 3,
            seed * 31 + 5,
        ];
        let sum: f64 = grid_offsets(&sketch, noise, 5).iter().sum();
        if (sum - sum.round()).abs() < 0.02 {
            near_integer += 1;
        }
    }
    assert!(
        near_integer < samples / 4,
        "{near_integer} of {samples} offset sums are integers — Σγ looks pinned"
    );
}

/// §7.14: palette selection is lane 0 alone, dropping the prototype's
/// `fingerprint[2]` blend.
#[test]
fn the_scheme_is_lane_zero_alone() {
    let mut seen = std::collections::BTreeSet::new();
    for lane in 0..8_u64 {
        let mut sketch = [0_u64; 8];
        sketch[0] = lane;
        let features = features(sketch, 12);
        seen.insert(params_of(&features).scheme.name);
    }
    assert_eq!(seen.len(), SCHEME_COUNT);
}

/// Every contact angle offered must fit inside the thinnest rhombus of its own
/// symmetry order — the check §7.14 asks the plate to compute.
#[test]
fn only_the_contact_angle_families_that_stay_inside_are_offered() {
    for grids in MIN_GRIDS..=MAX_GRIDS {
        let families = usable_families(grids);
        assert!(!families.is_empty(), "m = {grids} offers no contact angle");
        #[allow(clippy::cast_precision_loss)]
        let m = grids as f64;
        let acute = TAU / 2.0 / m;
        let span = 2.0 * libm::sin(acute / 2.0);
        let alpha = TAU / 2.0 - acute;
        let mut previous = f64::INFINITY;
        for theta in families {
            let reach = 0.5 * libm::sin(theta) / libm::sin(alpha / 2.0 + theta);
            assert!(
                reach < span,
                "m = {grids}: a motif at {:.1}° reaches {reach:.3} across a {span:.3} rhombus",
                theta * 360.0 / TAU
            );
            assert!(theta < previous, "families must be widest-first");
            previous = theta;
        }
    }
}

/// §7.14's table, row by row, on a sidecar whose code tier is present.
#[test]
fn the_parameter_table_reads_what_the_design_says_it_reads() {
    let base = features([3, 5, 7, 11, 13, 17, 19, 23], 64);
    let params = params_of(&base);
    assert!(params.code);
    assert!((TILES_ACROSS_FLOOR..=TILES_ACROSS_MAX).contains(&params.across));
    assert!((STRAP_FLOOR..=STRAP_CEIL).contains(&params.band_frac));
    assert!(params.merge_tol > 0.0);
    assert!(params.rosette_count >= ROSETTE_FLOOR);
    assert!(params.rotation >= 0.0 && params.rotation < TAU / 2.0);

    // Tiles across follows the function count, and slowly (§7.2.3 tier 1).
    let sparse = features([3, 5, 7, 11, 13, 17, 19, 23], 4);
    let dense = features([3, 5, 7, 11, 13, 17, 19, 23], 4_000);
    // …and slowly: a thousandfold population moves the panel by less than
    // half again, which is what keeps a sparse subject from getting an empty
    // sheet and a large one from getting confetti (§7.2.3 tier 1).
    assert!(params_of(&sparse).across < params_of(&dense).across);
    assert!(params_of(&dense).across / params_of(&sparse).across < 1.5);

    // The weave phase is the parity of the opclass totals.
    let mut odd = base.clone();
    odd.code.opclass_totals[0] += 1;
    assert_ne!(params_of(&base).weave_flip, params_of(&odd).weave_flip);

    // The rosette count follows the call edges.
    let mut busy = base.clone();
    busy.code.call_edges = (0..2_000)
        .map(|index| CallEdge {
            from: 0,
            to: CallTarget::Function(index % 64),
            count: 1,
        })
        .collect();
    assert!(params_of(&busy).rosette_count > params_of(&base).rosette_count);
}

/// §9.2's degraded form: six parameters, six byte-tier statistics of the same
/// shape, and **no division by zero**.
#[test]
fn the_degraded_form_substitutes_a_byte_statistic_for_every_code_parameter() {
    let salvaged = features([3, 5, 7, 11, 13, 17, 19, 23], 0);
    let params = params_of(&salvaged);
    assert!(!params.code);

    // 1. `m` needs nothing: lane 2 exists for both identity kinds (§5.6).
    assert_eq!(params.grids, symmetry_order(&salvaged.identity.sketch));
    // 2. The contact angle comes from the byte landscape and is a real angle.
    assert!(params.theta > 0.0 && params.theta < TAU / 4.0);
    // 3. Tiles across comes from the class-run count.
    assert!((TILES_ACROSS_FLOOR..=TILES_ACROSS_MAX).contains(&params.across));
    // 4. Strap width takes its floor constant, which §7.14 names as 0.09.
    assert_eq!(params.band_frac.to_bits(), STRAP_FLOOR.to_bits());
    assert_eq!(STRAP_FLOOR.to_bits(), 0.090_f64.to_bits());
    // 5. Rosette count takes the section count.
    assert_eq!(
        params.rosette_count,
        salvaged.container.sections.len().max(ROSETTE_FLOOR)
    );
    // 6. The weave phase takes the parity of the digram field's total.
    let total = digram_total(&salvaged).expect("the digram field decodes");
    assert_eq!(params.weave_flip, (total & 1) == 1);

    // …and the panel really is a panel.
    let stats = describe(&salvaged).expect("a salvaged panel describes");
    assert!(stats.tiles() > 100, "{} tiles", stats.tiles());
    assert!(!stats.code_tier);
}

/// The division-by-zero §7.14 records — an input with *nothing* in it.
#[test]
fn an_empty_input_divides_by_nothing() {
    let mut empty = features([0; 8], 0);
    empty.input.file_size = 0;
    empty.input.format = BinaryFormat::Raw;
    empty.container.sections.clear();
    empty.container.imports.clear();
    empty.bytes.class_map = ClassMapBuilder::new().finish();
    empty.bytes.digram = DigramField::zeros();
    empty.bytes.entropy = EntropyCurve::empty();
    let params = Params::derive(&empty, &seeds(&empty)).expect("no division by zero");
    assert!(params.across.is_finite());
    assert!(params.band_frac.is_finite());
    assert!(params.merge_tol.is_finite());
    assert!(params.theta.is_finite());
    assert_eq!(params.rosette_count, ROSETTE_SALVAGE_DEFAULT);
    for offset in &params.offsets {
        assert!(offset.is_finite());
    }
}

/// A hand-edited packed field is an input error, not a panic (§9.6).
#[test]
fn an_undecodable_class_map_is_a_render_error() {
    let mut broken = features([1, 2, 3, 4, 5, 6, 7, 8], 0);
    broken.bytes.class_map = exeviz_core::features::ClassMap {
        runs_b64: "not base64 at all!!".to_owned(),
    };
    let error = Params::derive(&broken, &seeds(&broken)).unwrap_err();
    assert!(matches!(
        error,
        RenderError::MalformedFeatures {
            field: "bytes.class_map.runs_b64",
            ..
        }
    ));
}

/// The inscription carries everything §7.4.5 requires of an integral caption.
#[test]
fn the_inscription_covers_what_the_shared_band_would() {
    let features = features([1, 2, 3, 4, 5, 6, 7, 8], 12);
    let text = inscription(&features);
    assert!(text.contains("girih-sample.elf"), "{text}");
    assert!(text.contains("ELF64 x86_64"), "{text}");
    assert!(text.contains("8,192 bytes"), "{text}");
    assert!(
        text.contains(&features.identity.fingerprint[..32]),
        "{text}"
    );
    assert!(text.contains("girih v1"), "{text}");
    assert!(text.contains(TOOL_VERSION), "{text}");
    // Every character is in the 191-glyph repertoire §7.4.4 transliterates to,
    // so the inscription and the tEXt chunks agree by construction.
    for ch in text.chars() {
        assert!(font::has_glyph(ch), "{ch:?} is not in the stroke font");
    }

    // §7.4.5's raw-salvage form.
    let mut raw = features.clone();
    raw.input.format = BinaryFormat::Raw;
    raw.identity.kind = FingerprintKind::ByteOnly;
    let text = inscription(&raw);
    assert!(text.contains("RAW \u{b7} 8,192 bytes"), "{text}");
    assert!(text.contains(" B1 ") || text.contains(&format!(" B{NORMALIZATION_VERSION} ")));
}

#[test]
fn thousands_are_grouped_by_digit_and_not_by_a_locale() {
    assert_eq!(grouped(0), "0");
    assert_eq!(grouped(999), "999");
    assert_eq!(grouped(1_000), "1,000");
    assert_eq!(grouped(5_242_880), "5,242,880");
    assert_eq!(grouped(u64::MAX), "18,446,744,073,709,551,615");
}

/// A non-Latin-1 filename reaches the inscription transliterated, exactly as it
/// reaches the `tEXt` chunk (§7.4.4).
#[test]
fn a_hostile_filename_is_transliterated_rather_than_dropped() {
    let mut features = features([1, 2, 3, 4, 5, 6, 7, 8], 4);
    features.input.filename = "\u{1F980}-crab-\u{4e2d}\u{6587}.elf".to_owned();
    let text = inscription(&features);
    assert!(text.contains('?'), "{text}");
    for ch in text.chars() {
        assert!(font::has_glyph(ch), "{ch:?} is not in the stroke font");
    }
}

/// The panel tallies §7.14 quotes, on a sidecar we control.
#[test]
fn describe_reports_a_tiling_with_rhombi_and_merged_polygons() {
    let features = features([3, 5, 7, 11, 13, 17, 19, 23], 64);
    let stats = describe(&features).expect("it describes");
    assert!((MIN_GRIDS..=MAX_GRIDS).contains(&stats.symmetry_order));
    assert!(stats.tiles() > 200, "{} tiles", stats.tiles());
    assert!(stats.merged() > 0, "no merged polygons at all");
    assert!(stats.compartments > stats.tiles());
    assert!(stats.crossings > 0);
    assert!(stats.caps.is_empty(), "a cap bound on an ordinary panel");
    assert!(stats.tiles() <= MAX_TILES);
    // Rhombi outnumber merged polygons by a wide margin, which is what makes
    // the merged ones read as *great* rosettes (§7.14).
    let rhombi = stats.tiles_by_order.get(&2).copied().unwrap_or(0);
    assert!(rhombi > stats.merged() * 2, "{:?}", stats.tiles_by_order);
}

/// Rendering is a pure function of `(Features, RenderOpts)` (§10).
#[test]
fn the_render_is_reproducible() {
    let features = features([9, 8, 7, 6, 5, 4, 3, 2], 32);
    let opts = RenderOpts::new(512, true);
    let one = Girih.render(&features, &opts).expect("it renders");
    let two = Girih.render(&features, &opts).expect("it renders");
    assert_eq!(one.pixmap.data(), two.pixmap.data());
    // The report is part of the render's output, so it is part of what
    // "reproducible" has to mean (§10): two runs report the same caps, in the
    // same order.
    assert_eq!(one.caps, two.caps);
}

/// Furniture is the inscription, and `--no-furniture` suppresses it (§7.4.5).
#[test]
fn no_furniture_suppresses_the_inscription_and_nothing_else() {
    let features = features([9, 8, 7, 6, 5, 4, 3, 2], 32);
    let with = Girih
        .render(&features, &RenderOpts::new(512, true))
        .expect("it renders")
        .into_pixmap();
    let without = Girih
        .render(&features, &RenderOpts::new(512, false))
        .expect("it renders")
        .into_pixmap();
    assert_ne!(with.data(), without.data(), "furniture changed nothing");
    // The field is untouched: the two differ only inside the border band.
    let size = 512_usize;
    let mut moved_rows = std::collections::BTreeSet::new();
    for (index, (a, b)) in with
        .pixels()
        .iter()
        .zip(without.pixels().iter())
        .enumerate()
    {
        if a != b {
            moved_rows.insert(index / size);
        }
    }
    let band_top =
        size - (f64::from(512_u32) * (MARGIN_FRACTION + BORDER_FRACTION)).ceil() as usize - 1;
    assert!(
        moved_rows.iter().all(|row| *row >= band_top),
        "furniture moved a pixel above the bottom border band: rows {:?}..{:?} against {band_top}",
        moved_rows.iter().next(),
        moved_rows.iter().next_back()
    );
}

// ---------------------------------------------------------------------------
// The window the viewer actually sees (§7.14's opening claim, §7.2.2's focus)
// ---------------------------------------------------------------------------

/// The window's far corner may not reach past the disc the plate builds, whose
/// radius grows as `PANEL_REACH · across`. A compile-time assertion, because
/// both sides are constants and a runtime check of two literals is theatre.
const _: () = assert!(PANEL_REACH > core::f64::consts::SQRT_2 / 2.0);

/// Parameters shaped like a real panel's, for a synthetic sweep.
fn swept_params(grids: usize, across: f64, draw: u64) -> Params {
    let noise = LayerNoise::from_u64(draw.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    let sketch = [
        draw,
        draw ^ 7,
        draw ^ 11,
        draw ^ 13,
        draw ^ 17,
        draw ^ 19,
        draw ^ 23,
        draw ^ 29,
    ];
    #[allow(clippy::cast_precision_loss)]
    let rotation = (draw % 256) as f64 / 256.0 * TAU / (2.0 * grids as f64);
    Params {
        grids,
        offsets: grid_offsets(&sketch, noise, grids),
        theta: usable_families(grids)[0],
        across,
        rotation,
        band_frac: STRAP_FLOOR,
        merge_tol: merge_tolerance(0.7, grids),
        scheme: scheme::scheme_for(0),
        weave_flip: false,
        border_stretch: BORDER_STRETCH_BASE,
        rosette_count: ROSETTE_FLOOR,
        rosette_weights: vec![1.0; ROSETTE_FLOOR],
        code: true,
    }
}

/// Is `point` (tiling units) inside some tile?
///
/// Tiles are convex, so the test is "left of every edge"; the centroid window
/// keeps it near-constant time, and it is exact rather than sampled because a
/// tile's edges are unit length so nothing outside a 2-unit box can contain the
/// point.
fn covered_by_a_tile(panel: &Panel, point: Point) -> bool {
    panel.tiling.tiles.iter().any(|tile| {
        if (tile.center.x - point.x).abs() > 2.0 || (tile.center.y - point.y).abs() > 2.0 {
            return false;
        }
        let n = tile.verts.len();
        (0..n).all(|k| {
            let a = panel.tiling.verts[tile.verts[k] as usize];
            let b = panel.tiling.verts[tile.verts[(k + 1) % n] as usize];
            (b.x - a.x) * (point.y - a.y) - (b.y - a.y) * (point.x - a.x) >= -1e-9
        })
    })
}

/// **The property §7.14 opens with, tested where it matters: inside the frame.**
///
/// The built disc is deliberately larger than the panel — `FOCUS_SLACK` buys a
/// 1.8× radius so the focus search has somewhere to look — and it is *ragged*
/// for the last few tile edges before that radius, because a tile is kept only
/// when its centroid falls inside. Neither of the two area tests notices that:
/// `the_tiling_covers_its_disc_up_to_its_ragged_rim` passes at 80% of the
/// disc, which is already the rim shortfall, and the strap coverage test
/// measures the same rim.
///
/// So this one samples the **visible window** — the field square, rotated as
/// the panel is and centred on the focus the composition chose — and asserts
/// every sample lands in a tile. Measured over the whole parameter range the
/// plate can reach (3 orders × 3 densities × 3 offset draws, 21² samples each):
/// **0 uncovered**, with a worst-case clearance of 2.5 tile edges between the
/// window's far corner and the built radius.
///
/// The clearance is asserted too, against the algebra that produces it — and
/// the algebra is worth writing down, because the obvious guess is wrong.
/// `FOCUS_SLACK` does **not** set the margin: the focus may wander up to
/// `slack·reach` from the origin and the radius is `(1 + slack)·reach`, so the
/// slack cancels exactly and what is left is
///
/// ```text
/// clearance ≥ reach − (√2/2)·across = (PANEL_REACH − √2/2)·across + 2
/// ```
///
/// i.e. the margin is `PANEL_REACH` against the window's own half-diagonal.
/// Mutation-checked both ways: `FOCUS_SLACK` 0.80 → 0.12 leaves this test green
/// (correctly — the geometry is unchanged), and `PANEL_REACH` 0.74 → 0.55
/// fails it on bare ground at m = 5.
#[test]
fn the_visible_window_is_fully_tiled_at_every_symmetry_order() {
    const SAMPLES: usize = 21;
    /// Half the diagonal of a unit square — the window's far corner, in units
    /// of `across`.
    const HALF_DIAGONAL: f64 = core::f64::consts::SQRT_2 / 2.0;
    let mut worst_clearance = f64::INFINITY;
    for grids in MIN_GRIDS..=MAX_GRIDS {
        for across in [TILES_ACROSS_FLOOR, 13.05, TILES_ACROSS_MAX] {
            for draw in 0..3_u64 {
                let params = swept_params(grids, across, draw);
                let panel = Panel::build(&params);
                let cos = libm::cos(params.rotation);
                let sin = libm::sin(params.rotation);

                for iy in 0..SAMPLES {
                    for ix in 0..SAMPLES {
                        #[allow(clippy::cast_precision_loss)]
                        let fraction = |index: usize| {
                            (index as f64 / (SAMPLES - 1) as f64 - 0.5) * params.across
                        };
                        let (u, v) = (fraction(ix), fraction(iy));
                        // The inverse of `Xf::map`, in tiling units.
                        let point = Point::new(
                            panel.focus.x + u * cos + v * sin,
                            panel.focus.y - u * sin + v * cos,
                        );
                        assert!(
                            covered_by_a_tile(&panel, point),
                            "m = {grids}, across {across}, draw {draw}: ({u:.2}, {v:.2}) of the \
                             visible window is not inside any tile — the frame shows bare ground"
                        );
                    }
                }

                let reach = params.across * PANEL_REACH + 2.0;
                let radius = reach * (1.0 + FOCUS_SLACK);
                let focus_radius =
                    (panel.focus.x * panel.focus.x + panel.focus.y * panel.focus.y).sqrt();
                let half_diagonal = params.across * HALF_DIAGONAL;
                let clearance = radius - focus_radius - half_diagonal;
                let guaranteed = (PANEL_REACH - HALF_DIAGONAL) * params.across + 2.0;
                assert!(
                    clearance >= guaranteed - 1e-9,
                    "m = {grids}, across {across}: clearance {clearance:.3} is below the \
                     {guaranteed:.3} the geometry guarantees"
                );
                worst_clearance = worst_clearance.min(clearance);
            }
        }
    }
    assert!(
        worst_clearance > 2.0,
        "the visible window comes within {worst_clearance:.2} tile edges of the built radius, \
         and the disc is ragged for about three edges before it"
    );
}

/// **Issue 7's regression test.** A rosette is ranked by *size*, across
/// classes.
///
/// §7.14 gilds "the largest merged polygons and biggest stars inside the
/// frame". An earlier ranking put class strictly before size — every
/// compartment of an order-4+ merged polygon ahead of every star — so a sliver
/// of a polygon's motif outranked the biggest star on the panel. Measured on
/// `kernel32.dll` at twelve rosettes, that swapped two 7,013 px² faces out for
/// two 5,181 px² ones and left the set unsorted (…6,539, 5,181, 5,181, 5,418,
/// 6,776…). With one comparison on area the same twelve come out
/// 68,272 / 38,923 / 38,923 / 7,013 / … / 5,244, in order.
#[test]
fn rosettes_are_the_largest_compartments_and_not_the_highest_class() {
    let params = swept_params(5, 15.0, 3);
    let panel = Panel::build(&params);

    // The render's own mapping, at unit scale so the areas are comparable.
    let size = 2048.0_f64;
    let field_lo = size * (MARGIN_FRACTION + BORDER_FRACTION);
    let field_side = size - 2.0 * field_lo;
    let unit = field_side / params.across;
    let cos = libm::cos(params.rotation);
    let sin = libm::sin(params.rotation);
    let xf = Xf {
        cx: size / 2.0 - unit * (panel.focus.x * cos - panel.focus.y * sin),
        cy: size / 2.0 + unit * (panel.focus.x * sin + panel.focus.y * cos),
        scale: unit,
        cos,
        sin,
    };
    let points: Vec<Point> = panel.work.nodes.iter().map(|node| xf.map(*node)).collect();
    let faces = classify(&panel, &points);
    let mut params = params;
    params.rosette_count = 12;
    let picked = select_rosettes(&faces, &params, (field_lo, field_side));
    assert_eq!(picked.len(), params.rosette_count, "not enough candidates");

    let area = |index: usize| faces[index].as_ref().expect("a live face").area;
    let smallest = picked
        .iter()
        .map(|index| area(*index))
        .fold(f64::INFINITY, f64::min);

    // Nothing eligible and unpicked is larger than the smallest pick — modulo
    // the one composition device §7.2.2 allows, the focus at the centre.
    let gauge = field_side / params.across;
    let centre = Point::new(field_lo + field_side / 2.0, field_lo + field_side / 2.0);
    for (index, face) in faces.iter().enumerate() {
        let Some(face) = face else { continue };
        let eligible = matches!(face.kind, Kind::Poly(q) if q >= 4)
            || (face.kind == Kind::Star && face.points >= 6);
        let visible = face.centre.x > field_lo - face.radius
            && face.centre.x < field_lo + field_side + face.radius
            && face.centre.y > field_lo - face.radius
            && face.centre.y < field_lo + field_side + face.radius;
        if !eligible || !visible || picked.contains(&index) {
            continue;
        }
        assert!(
            face.area <= smallest,
            "an unpicked {:?} of {:.0} px² is larger than the smallest gilded one ({smallest:.0})",
            face.kind,
            face.area
        );
    }

    // …and the gilded set is ordered by size after the focus, so the rings
    // (which stand for how central the routine is) are not scattered through a
    // shuffled list.
    let near = |index: usize| {
        centre.distance(faces[index].as_ref().expect("a live face").centre) < gauge * 1.2
    };
    let tail: Vec<f64> = picked
        .iter()
        .filter(|index| !near(**index))
        .map(|index| area(*index))
        .collect();
    for pair in tail.windows(2) {
        assert!(
            pair[0] >= pair[1],
            "the gilded set is not ordered by size: {pair:?}"
        );
    }
}

/// **Issue 8's guard rail — kept after the channel landed, for the half of it
/// that was never about the channel.**
///
/// §11.8.1 rule 3 asks a plate that *cannot report* a cap to prove the cap
/// cannot bind. Girih can report one now ([`Panel::caps`] →
/// [`RenderOutput::caps`](crate::plate::RenderOutput::caps) → `exeviz:caps`),
/// so that clause has expired and this test is no longer standing in for
/// missing wiring. Two things it does are not covered by reporting, which is
/// why it stays rather than being deleted with the clause:
///
/// * **Reporting is not detection.** A cap that started binding would add a
///   `tEXt` key to a PNG nobody is looking at: no committed fixture comes near
///   these parameters (the densest is 26% of the tile cap, below), so no golden
///   would move and CI would stay green. This test is the thing that goes red.
/// * **It is girih's negative half of the reporting test.** At every parameter
///   the plate can reach, the report is *empty* — so girih's channel is not one
///   that reports unconditionally. The positive half is the tapestry's, whose
///   cap binds on any file over 4 MiB
///   (`the_cell_cap_is_reported_only_when_it_binds`), and the corpus half is
///   `girih_corpus.rs`, which checks the render and the probe agree on all 20+
///   fixtures.
///
/// What this test deliberately does **not** assert is
/// `stats.caps == panel.caps()`: [`Panel::stats`] calls [`Panel::caps`] on the
/// same panel, so that comparison restates the call graph and cannot fail. The
/// value here is the pair it *does* assert — an empty report **and** measured
/// headroom, from the same panel, at the parameter extremes. The render-versus-
/// probe agreement is worth asserting only where the two build their panels
/// independently, which is `girih_corpus.rs` (`girih::describe` and
/// `Girih::render`, one fixture at a time) and `girih.rs`'s canvas-size test
/// (where `describe` has no size to take, so it is a size-free oracle).
///
/// The plate's own bounds decide the headroom: `across ≤ 16.5` gives a built
/// radius of about 26 tile edges, and the 8,192-tile cap needs about 70.
/// Measured at the densest reachable panel on this build: **26% / 19% / 19%**
/// of the tile, compartment and crossing caps — printed on every run rather
/// than remembered, and failing at 90%.
///
/// Mutation: `record_if(true, ..)` on the tile predicate in [`Panel::caps`] —
/// the always-reporting channel — fails here at the first swept point with
/// `a cap bound: CapReport { bound: ["girih_tiles"] }`, and fails
/// `girih_corpus.rs` on the first fixture with
/// `elf/elf32-i386-dyn.elf: a §12.3 cap bound: ["girih_tiles"]`.
#[test]
fn no_cap_can_bind_at_the_shipped_parameter_range() {
    let mut worst = (0.0_f64, 0.0_f64, 0.0_f64);
    for grids in MIN_GRIDS..=MAX_GRIDS {
        // The extremes of every parameter that can grow the panel: the densest
        // panel, and both ends of the merge tolerance (a low tolerance merges
        // less and so keeps more separate tiles).
        for entropy in [0.0_f64, 1.0] {
            for draw in 0..2_u64 {
                let mut params = swept_params(grids, TILES_ACROSS_MAX, draw);
                params.merge_tol = merge_tolerance(entropy, grids);
                let panel = Panel::build(&params);
                let stats = panel.stats(&params);
                assert!(stats.caps.is_empty(), "a cap bound: {:?}", stats.caps);
                #[allow(clippy::cast_precision_loss)]
                let fraction = |value: usize, cap: usize| value as f64 / cap as f64;
                worst = (
                    worst.0.max(fraction(stats.tiles(), MAX_TILES)),
                    worst
                        .1
                        .max(fraction(stats.compartments, strap::MAX_COMPARTMENTS)),
                    worst.2.max(fraction(stats.crossings, strap::MAX_CROSSINGS)),
                );
            }
        }
    }
    // Reported, not just asserted: a reviewer of the eleventh plate should be
    // able to see how much headroom this one has.
    eprintln!(
        "girih caps at the densest panel: tiles {:.0}%, compartments {:.0}%, crossings {:.0}% \
         of §12.3's limits",
        worst.0 * 100.0,
        worst.1 * 100.0,
        worst.2 * 100.0
    );
    assert!(
        worst.0 < 0.9 && worst.1 < 0.9 && worst.2 < 0.9,
        "a cap is within 10% of binding: {worst:?}"
    );
}

/// **The faithfulness check the tile tally could not be.**
///
/// Review was right that "this build's `kernel32` tally is within 2% of
/// §7.14's" proves little: the tally is set by `(m, radius, merge tolerance)`,
/// all three unchanged from the prototype, and is nearly blind to the offsets,
/// which are the only thing §7.14 changed. Measured at kernel32's own
/// parameters over 48 offset draws the ensemble spans 1,448–1,674 tiles and
/// 6–71 octagons, so both tallies are ordinary draws from it. The claim is
/// withdrawn.
///
/// This is the check that *does* discriminate. It holds every parameter at the
/// **prototype's** value — including the offsets, which means reconstructing the
/// prototype's own derivation from `/usr/bin/ls`'s pinned identity: its
/// `fingerprint[16]`-and-fan-out symmetry order, its `(lane mod 100_003)/100_003`
/// fold over `sketch[j mod 8]`, its `0.011·j` decorrelation, its `"grid"` layer
/// noise at 0.17, and its pin of `Σγ` to an integer — and then runs **this
/// crate's** tiling over them. If the multigrid, the clustering or either guard
/// had been transcribed wrongly, the tiling would land somewhere else in that
/// ensemble.
///
/// It lands on the prototype's published figures **exactly**: `m = 5`, **872
/// rhombi, 250 hexagons, 5 decagons**, which is §7.14's tally to the tile.
///
/// Getting there took one more parameter than the first version of this test
/// used, and review found it: the merge tolerance. Hard-coding "peak entropy =
/// 1.0" saturates it at 0.22 and lands on 866 / 252 / 5 — close, and not the
/// same tiling. `ls`'s own peak section entropy is 2,718 / 4,096 = 0.6636,
/// which gives `0.09 + 0.14 × 0.6636 = 0.1829` — **PROTO-10's published 0.183**
/// — and at that tolerance this crate's tiling is the prototype's, tile for
/// tile. So the check now pins four numbers rather than three, and asserts
/// equality rather than a 2% band.
///
/// What it proves: the multigrid, the clustering and both guards ported
/// faithfully. What it does not: anything about the shipped panels, which use
/// §7.14's offsets and are *supposed* to differ.
#[test]
fn the_prototypes_parameters_reproduce_the_prototypes_published_tiling() {
    // `/usr/bin/ls` as PR 10's gallery analysed it: 195,312 bytes, 327
    // canonical functions, max fan-out 65. Pinned rather than read, so the test
    // needs no host binary — it is a statement about geometry, not about `ls`.
    const SKETCH: [u64; 8] = [
        0x006a_c849_b4f0_a7c9,
        0x03d1_cdfc_17ca_e2c0,
        0x0221_6c58_8374_7097,
        0x0362_f7d8_c0c2_e0a6,
        0x0028_ff08_4da2_e1ea,
        0x00ff_5d7e_edc9_9847,
        0x01ae_3f5a_73f1_c07e,
        0x004e_f835_950a_bd70,
    ];
    const FINGERPRINT: &str = "35badfc72afe13042dcf09979d8246487369775530faaaaba3b230ddd2631cd2";
    const FUNCTIONS: f64 = 327.0;
    const WIDEST_FAN_OUT: usize = 65;
    /// `ls`'s peak section entropy, `bits × 512` (§3.4) — `.rodata`'s. The
    /// merge tolerance is the one parameter of the four that is *not*
    /// saturated on this subject, so it has to be the real one.
    const PEAK_ENTROPY_Q: f64 = 2_718.0;
    /// The prototype's symmetry-order table, in `fingerprint[16]` order.
    const GRID_CHOICES: [usize; 8] = [5, 6, 5, 4, 5, 4, 6, 5];

    let mut fingerprint = [0_u8; 32];
    for (index, byte) in fingerprint.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&FINGERPRINT[index * 2..index * 2 + 2], 16)
            .expect("a hex fingerprint");
    }
    let noise = LayerNoise::from_seed(&crate::seed::layer_seed(&fingerprint, ID, LAYER_GRID));

    // The prototype's symmetry order: a fingerprint byte, tempered by fan-out.
    let pick = usize::from(fingerprint[16]).wrapping_add(WIDEST_FAN_OUT / 16) % GRID_CHOICES.len();
    let grids = GRID_CHOICES[pick];
    assert_eq!(grids, 5, "the prototype drew `ls` at 10-fold");

    // The prototype's offsets, pin and all.
    let mut offsets: Vec<f64> = (0..grids)
        .map(|j| {
            let lane = SKETCH[j % 8];
            #[allow(clippy::cast_precision_loss)]
            let coarse = (lane % 100_003) as f64 / 100_003.0;
            #[allow(clippy::cast_precision_loss)]
            let fine = noise.unit(j as u64) * 0.17;
            #[allow(clippy::cast_precision_loss)]
            let value = coarse + fine + 0.011 * (j as f64);
            value - value.floor()
        })
        .collect();
    let sum: f64 = offsets.iter().sum();
    if let Some(last) = offsets.last_mut() {
        *last -= sum - sum.round();
    }

    // The prototype's density and tolerance, which are also this build's.
    let across = tiles_across(FUNCTIONS as usize);
    let merge_tol = merge_tolerance(PEAK_ENTROPY_Q / 4096.0, grids);
    assert!(
        (merge_tol - 0.183).abs() < 5e-4,
        "the reconstructed tolerance is {merge_tol}, not PROTO-10's 0.183"
    );
    let reach = across * PANEL_REACH + 2.0;
    let tiling = tiling::build(grids, &offsets, reach * (1.0 + FOCUS_SLACK), merge_tol);

    let mut by_order: BTreeMap<usize, usize> = BTreeMap::new();
    for tile in &tiling.tiles {
        *by_order.entry(tile.order).or_insert(0) += 1;
    }
    let count = |order: usize| by_order.get(&order).copied().unwrap_or(0);
    // **Equality, not a band.** A 2% band around the published tally is wide
    // enough to absorb a wrong tolerance: at `PEAK_ENTROPY_Q = 4096` the
    // tolerance saturates at 0.22 and the tiling comes out 866 / 252 / 5, which
    // a 2% band accepts. At the real 0.1829 it is the published tally to the
    // tile, so equality is both true and the stronger statement.
    assert_eq!(
        (count(2), count(3), count(4), count(5)),
        (872, 250, 0, 5),
        "§7.14 publishes 872 rhombi / 250 hexagons / 5 decagons for `ls`, and this tiling is \
         {by_order:?}"
    );
}

/// **Every closed shape this plate draws goes through `ring_path`** (review
/// round 3, F4) — the class fix behind the medallion's mitred corner.
///
/// The instance was the border's octagram; the class is four sites — that
/// square, the frame rules, the rosette rings, and the strapwork's closed
/// loops. This test pins the helper's contract and shows the fourth site is
/// live, which is the one that could have been dismissed as theoretical: on
/// `swept_params(m, 13.05, draw 1)` — a panel-shaped tiling —  `strap::runs`
/// emits **7 / 6 / 2** closed loops at m = 4 / 5 / 6 out of 6,920 / 6,332 /
/// 5,980 runs, every one a five-node ring whose last node repeats its first.
/// (The count is offset-dependent; review measured 1 / 1 / 2 on a different
/// draw. What is *not* offset-dependent is that there is always at least one,
/// which is what this asserts.)
#[test]
fn closed_shapes_are_drawn_as_rings() {
    // The helper drops the repeated point and closes the path…
    let square = [
        Point::new(0.0, 0.0),
        Point::new(10.0, 0.0),
        Point::new(10.0, 10.0),
        Point::new(0.0, 10.0),
        Point::new(0.0, 0.0),
    ];
    let ring = ring_path(&square).expect("a ring path");
    // The open control is the defective rendering on purpose, so it goes
    // through the unchecked builder: `polyline_path` refuses a ring now
    // (`canvas::tests::polyline_path_refuses_a_closed_ring`).
    let open = crate::canvas::polyline_path_unchecked(&square).expect("an open path");
    let closes = |path: &tiny_skia::Path| {
        path.segments()
            .any(|segment| matches!(segment, tiny_skia::PathSegment::Close))
    };
    assert!(closes(&ring), "the ring is not a closed path");
    assert!(
        !closes(&open),
        "the control is not an open path, so the assertion above says nothing"
    );
    // The contract is enforced rather than documented — see
    // `canvas::tests::ring_path_refuses_an_open_polyline`, which lives beside
    // the helper now that PR 14b has promoted it into the foundation, and which
    // is its own test because the only thread-safe way to observe a panic is to
    // let the harness observe it.

    // The strapwork's closed loops are real, and `is_closed_run` finds them.
    let mut seen_closed = 0;
    for grids in MIN_GRIDS..=MAX_GRIDS {
        let params = swept_params(grids, 13.05, 1);
        let panel = Panel::build(&params);
        let runs = strap::runs(&panel.work);
        let closed: Vec<&Vec<u32>> = runs.iter().filter(|run| is_closed_run(run)).collect();
        assert!(
            !closed.is_empty(),
            "m = {grids}: no closed strap loops, so the ring branch is dead here"
        );
        for run in &closed {
            assert_eq!(run[0], run[run.len() - 1]);
            assert!(run.len() >= 4);
        }
        seen_closed += closed.len();
        // …and an open run is not mistaken for one.
        assert!(runs.iter().any(|run| !is_closed_run(run)));
    }
    assert!(
        seen_closed >= 10,
        "only {seen_closed} closed loops in three tilings"
    );
}
