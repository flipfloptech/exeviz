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
    assert_eq!(one.data(), two.data());
}

/// Furniture is the inscription, and `--no-furniture` suppresses it (§7.4.5).
#[test]
fn no_furniture_suppresses_the_inscription_and_nothing_else() {
    let features = features([9, 8, 7, 6, 5, 4, 3, 2], 32);
    let with = Girih
        .render(&features, &RenderOpts::new(512, true))
        .expect("it renders");
    let without = Girih
        .render(&features, &RenderOpts::new(512, false))
        .expect("it renders");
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
