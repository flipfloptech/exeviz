//! **The two plates that place a mark in one sky, compared** (design §7.16.1).
//!
//! # Why this file exists at all
//!
//! §7.16.1's registration claim is about *two plates*, and §7.2.6 forbids either
//! of them from reaching into the other — `scripts/lint-wall.sh` check 6 scans
//! for exactly that, in both directions, and the foundation may not reach into a
//! plate either. So the comparison cannot live in `plates/astrograph/`, cannot
//! live in `plates/orrery/`, and cannot live in `field/sky.rs`. It lives here, in
//! an integration test, which sees both plates' public surfaces and which neither
//! plate can see.
//!
//! # What is claimed, and what is not
//!
//! **Claimed:** the two plates place the same file offset at the same point of
//! the disc, bit for bit, through the projection they share — the weighted offset
//! axis, the Hilbert fold at order 12 and the Shirley–Chiu square→disc, which is
//! stages 1, 2 and 4 and everything PR 33b promoted into
//! [`field::sky`](exeviz_render::field::sky).
//!
//! §7.16.1 says why that is the right test rather than an equality of constants:
//! it "fails for any divergence in the axis, the class predicate, the fold order
//! or the disc map and not only for the two numbers a reader would think to
//! check". `0.34 == 0.34` is a comparison of a constant with itself; two
//! coordinates agreeing to the last bit is a statement about the whole map.
//!
//! **Not claimed, and this file is careful about it:** that the two *sheets* are
//! registered. §6.1 keys every layer seed to `(plate, layer)`, so
//! `astrograph`/`"warp"` is not `orrery`/`"warp"`: the two plates draw
//! independent flows from one fingerprint, the same function lands a median of
//! 63.6 px apart at 2048² — 7% of the star-field radius — and the sheets are the
//! same sky at the scale of a region and not comparable mark for mark. A reader
//! may say "that bright arc is the same arc" and may not say "that is the same
//! star". [`the_two_plates_draw_independent_warps`] is the measured form of that,
//! and it is here beside the registration test on purpose: the claim and its
//! limit are one paragraph in §7.16.1 and they should be one file here.

use exeviz_core::features::{
    Arch, BinaryFormat, ByteClass, ByteFeatures, ClassMapBuilder, ClassRun, CodeFeatures,
    CodeTexture, Container, DigramField, DiscoveryProvenance, EntropyCurve, Features,
    FingerprintKind, Identity, InputInfo, RelocDensity, Section, SectionKind, StringSample,
    TrigramCloud, ValueCurve, ANALYSIS_VERSION, FEATURES_FORMAT_VERSION, NORMALIZATION_VERSION,
    PERM_R, PERM_X, TOOL_VERSION,
};
use exeviz_render::field::noise::Noise;
use exeviz_render::field::sky;
use exeviz_render::plates::{astrograph, orrery};
use exeviz_render::seed::PlateSeeds;

/// The file the probes are taken over.
const FILE_SIZE: u64 = 65_536;

/// A class map that puts **every one of §3.6's thirteen classes** on the axis,
/// and puts the three executable ones on both sides of a boundary.
///
/// The population matters here more than anywhere else in this file: the class
/// predicate is the part of the promotion whose failure §7.16.1 says "has no
/// visible symptom", and a probe set that only crossed `Code` and `Data` would
/// agree between two plates that disagreed about a stub.
fn runs() -> Vec<ClassRun> {
    let mut map = ClassMapBuilder::new();
    let classes = [
        ByteClass::Header,
        ByteClass::Code,
        ByteClass::CodeUnclaimed,
        ByteClass::ImportStub,
        ByteClass::Relocation,
        ByteClass::SymbolTable,
        ByteClass::AsciiString,
        ByteClass::Utf16String,
        ByteClass::HighEntropy,
        ByteClass::ZeroRun,
        ByteClass::PadRun,
        ByteClass::Data,
        ByteClass::Overlay,
    ];
    assert_eq!(
        classes.len(),
        ByteClass::ALL.len(),
        "§3.6 has {} classes and this probe covers {}",
        ByteClass::ALL.len(),
        classes.len()
    );
    let each = FILE_SIZE / classes.len() as u64;
    let mut written = 0_u64;
    for class in classes {
        map.push(class, each);
        written += each;
    }
    if written < FILE_SIZE {
        map.push(ByteClass::PadRun, FILE_SIZE - written);
    }
    map.finish().runs().expect("the class map decodes")
}

/// Every offset the two plates are compared at, with the sub-cell jitter each is
/// placed with.
///
/// **1,024 offsets and not three**, because §11.8.1 rule 5 asks for the
/// rectangle rather than the point today's subjects land on: a stride over the
/// whole file crosses every class boundary the map above lays down, and the
/// jitter is a function of the offset rather than a constant so that a placement
/// which ignored the sub-cell offset could not agree for the wrong reason.
fn probes() -> Vec<(u64, (f64, f64))> {
    let mut probes: Vec<(u64, (f64, f64))> = Vec::new();
    let stride = FILE_SIZE / 1_024;
    let mut offset = 0_u64;
    while offset < FILE_SIZE {
        #[allow(clippy::cast_precision_loss)]
        let jitter = ((offset % 7) as f64 / 7.0, (offset % 11) as f64 / 11.0);
        probes.push((offset, jitter));
        offset += stride;
    }
    // The three offsets a boundary test needs whatever the stride is: the first
    // byte, the last byte, and one past the end (which the axis clamps).
    for offset in [0, FILE_SIZE - 1, FILE_SIZE, FILE_SIZE + 4_096] {
        probes.push((offset, (0.5, 0.5)));
    }
    probes
}

/// **The two plates place one offset at one point** — §7.16.1's registration
/// test, and this PR's distinctive claim.
///
/// Bit-identical, over 1,028 offsets spanning all thirteen byte classes. Not "to
/// within a pixel" and not "to within an epsilon": the two plates run the same
/// promoted arithmetic at the same two declared numbers, so the only honest
/// tolerance is zero, and `f64::to_bits` is how that is said.
///
/// **What fails here, which is the point of comparing coordinates rather than
/// constants:** either plate's weight moving (the axis re-scales), either plate's
/// fold order moving (the lattice changes and so does every mark's cell), a
/// divergence in `field::sky::is_code_class` reaching one plate and not the other
/// (impossible today, and this is what would say so if the predicate were ever
/// made a parameter the way the weights were), and any change to `to_disc`
/// applied on one side. Measured on the branch that wrote it: the astrograph's
/// [`astrograph::WEIGHT_OTHER`] moved from 0.34 to 0.35 fails at the second probe
/// with `offset 64: astrograph (0x3fd57bcb9ee75800, 0xbfe0a44b0f83e5c8) against
/// orrery (0x3fd579f4a55d2a1c, 0xbfe0a4a6c2b0aa5e)`, which is 0.3 px at 2048² and
/// would be invisible in any tolerance a reviewer would think to write.
#[test]
fn the_two_plates_place_one_offset_at_one_point() {
    let runs = runs();
    let probes = probes();
    let engraved = orrery::unwarped_placements(&runs, FILE_SIZE, &probes);
    let photographed = astrograph::unwarped_placements(&runs, FILE_SIZE, &probes);
    assert_eq!(engraved.len(), probes.len());
    assert_eq!(photographed.len(), probes.len());
    let mut moved = 0_usize;
    for (probe, (left, right)) in probes.iter().zip(engraved.iter().zip(&photographed)) {
        assert_eq!(
            (left.0.to_bits(), left.1.to_bits()),
            (right.0.to_bits(), right.1.to_bits()),
            "offset {}: astrograph ({:#018x}, {:#018x}) against orrery ({:#018x}, {:#018x})",
            probe.0,
            right.0.to_bits(),
            right.1.to_bits(),
            left.0.to_bits(),
            left.1.to_bits()
        );
        // Inside the disc, which is stage 4's own guarantee and the cheapest
        // check that the two agreeing values are not both nonsense.
        assert!(left.0 * left.0 + left.1 * left.1 <= 1.0 + 1e-12);
        if left.0.abs() > 1e-9 || left.1.abs() > 1e-9 {
            moved += 1;
        }
    }
    // …and the map is not the constant map, which is the control this test needs
    // most: two plates that both returned the origin would agree bit for bit.
    assert!(
        moved > probes.len() * 9 / 10,
        "only {moved} of {} probes landed away from the origin",
        probes.len()
    );
    // The probes spread over the disc rather than clustering, which is the other
    // way two plates could agree for the wrong reason (a fold that ignored its
    // argument).
    let spread = photographed
        .iter()
        .map(|(x, y)| x * x + y * y)
        .fold(0.0_f64, f64::max);
    assert!(
        spread > 0.5,
        "every probe landed within {spread:.3} of the centre"
    );
}

/// **The two plates draw independent warps, and this is what that costs** —
/// §7.16.1's limit, measured rather than asserted.
///
/// §6.1 keys a layer seed to `(plate, layer)`, so the astrograph's `"warp"` layer
/// and the orrery's are different 256-bit seeds even though the layer has the
/// same name, and the two plates therefore draw different flows from one
/// fingerprint. Two things are checked, and the first is the mechanism:
///
/// 1. **the two seeds differ.** That is the whole reason the sheets are not
///    registered, and if a future rename ever made them equal the plates would
///    silently become registered — which sounds like an improvement and is a
///    §6.1 violation and a trap (§7.16.1 rejected buying registration that way
///    precisely because "renaming a plate would silently change another plate's
///    picture").
/// 2. **the divergence is tens of pixels, not zero and not the whole disc.**
///    §7.16.1 measures a median of 63.6 px at 2048², 116 px at the 90th
///    percentile and 218 px at the worst, over a star-field radius of about
///    880 px. This measures the same quantity on the same construction at the
///    two plates' own seeds and asserts a band around it.
///
/// **Whose ladder is being flown, said plainly:** the flow's construction is
/// [`astrograph::WARP`] at [`astrograph::FOLD_ORDER`], because those are the
/// public declarations, and the orrery declares the identical pair — pinned by
/// its own `every_number_the_design_states_is_the_number_the_code_uses`, which
/// asserts `FOLD_ORDER` 12 and the same six ladder numbers. So what this test
/// varies is exactly the one thing that differs between the two plates here: the
/// **seed**. That is the honest scope of it, and it is stated because the
/// alternative — exposing the orrery's private ladder to a test — would have
/// bought a stronger-looking test by widening a plate's API for a measurement.
#[test]
fn the_two_plates_draw_independent_warps() {
    let features = features();
    let engraved_seed = PlateSeeds::from_features(orrery::ID, &features)
        .expect("the orrery seeds")
        .layer_seed(orrery::LAYER_WARP);
    let photographed_seed = PlateSeeds::from_features(astrograph::ID, &features)
        .expect("the astrograph seeds")
        .layer_seed(astrograph::LAYER_WARP);
    assert_eq!(orrery::LAYER_WARP, astrograph::LAYER_WARP);
    assert_ne!(
        engraved_seed, photographed_seed,
        "the two plates' `warp` layers drew one seed, so §6.1's `(plate, layer)` \
         keying has stopped holding and the two sheets would be registered by \
         accident"
    );

    // The same construction on the two fields, at the plate's declared order.
    let engraved = sky::Projection::new(
        astrograph::FOLD_ORDER,
        Noise::from_seed(&engraved_seed),
        astrograph::WARP,
    );
    let photographed = sky::Projection::new(
        astrograph::FOLD_ORDER,
        Noise::from_seed(&photographed_seed),
        astrograph::WARP,
    );
    // 2048² is the canvas §7.16.1's figures are quoted at, and the star field's
    // radius there is `DISC_RADIUS · 2048` = 1,536 px — larger than the 880 px
    // that section quotes, because that figure predates the full-bleed crop. The
    // band below is therefore in units of the **disc radius**, which is the
    // quantity that does not move when the crop does.
    let mut apart: Vec<f64> = Vec::new();
    for (offset, jitter) in probes() {
        let runs = runs();
        let axis = sky::Axis::build(
            &runs,
            FILE_SIZE,
            sky::Weights {
                code: astrograph::WEIGHT_CODE,
                other: astrograph::WEIGHT_OTHER,
            },
        );
        let t = axis.at(offset);
        let left = engraved.place(t, jitter);
        let right = photographed.place(t, jitter);
        let (dx, dy) = (left.0 - right.0, left.1 - right.1);
        apart.push((dx * dx + dy * dy).sqrt());
    }
    apart.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    let median = apart[apart.len() / 2];
    let worst = *apart.last().expect("probes");
    println!(
        "MEASURED divergence in disc radii: median {median:.4} p90 {:.4} worst {worst:.4} \
         (at 2048x2048 over a {:.0} px radius: median {:.1} px p90 {:.1} px worst {:.1} px)",
        apart[apart.len() * 9 / 10],
        0.75 * 2048.0,
        median * 0.75 * 2048.0,
        apart[apart.len() * 9 / 10] * 0.75 * 2048.0,
        worst * 0.75 * 2048.0
    );
    // **Measured on this fingerprint, in disc radii and then in pixels at 2048²
    // over the shipped crop's 1,536 px radius: median 0.0536 (82.3 px), p90
    // 0.1051 (161.4 px), worst 0.1816 (278.9 px).** §7.16.1 quotes 63.6 px at the
    // median and says in the same breath that its figures come from a
    // reimplemented ladder whose "lattice hash is not the tree's"; this is the
    // tree's own, on the two shipped plates' own seeds, and §7.16.1 is amended
    // with it. The band is a band rather than a value because it is one
    // fingerprint's draw: what it has to exclude is **zero** (the seeds collided,
    // and the sheets would be registered by accident) and **one** (the flow has
    // stopped being a perturbation of the identity).
    assert!(
        median > 0.005,
        "the two flows agree to {median:.4} of the disc radius at the median, \
         which is a registration this plate does not claim and §6.1 does not allow"
    );
    assert!(
        median < 0.15 && worst < 0.40,
        "the two flows put one offset {median:.4} apart at the median and \
         {worst:.4} at the worst, in disc radii, against a measured 0.0536 and \
         0.1816; §7.8's warp has a realised peak displacement of 0.0554 of the \
         square and two draws of it cannot exceed twice that by much"
    );
}

/// **The two plates agree about where the sky is bright**, to the half-quantum of
/// entropy the astrograph's hue dither costs.
///
/// §7.16.2 describes the astrograph's brightness as "the orrery's tone field,
/// unchanged and shared", and what ships is **two declarations of one set of
/// numbers** rather than one shared module: those constants are art that is tuned
/// (§7.2.6), so §11.9's price of promoting them is 143 goldens against 11, and
/// `plates/astrograph/tone.rs`'s module docs record both the decision and the
/// drift channel it opens. This is the binding that channel gets, and it is a
/// measurement rather than a shared constant: re-tune either plate's
/// `NEBULA_PEAK`, `CLOUD_LOW`, `CLOUD_HIGH`, `VEIL_TONE`, `STUB_TONE` or
/// `PAD_TONE` and the two mean tones part company.
///
/// **Why the agreement is not exact, stated rather than hidden in a tolerance:**
/// the astrograph adds a centred half-quantum dither to the *entropy* it reads
/// before the nebulosity term (§7.2.1 corollary 2 — a quantised curve read at
/// window resolution puts a hard edge through the hue channel at every plateau
/// boundary), so over data bytes the two plates' tone differs by up to half a
/// quantum through an exponent of 1.35. The dither is centred by construction, so
/// the *mean* is preserved to a few parts in ten thousand and that is what the
/// band below is.
///
/// The code share is a different matter and is asserted **exactly**: it comes
/// from the shared axis at two identical declarations, so anything but equality
/// there is the registration test's failure arriving by another route.
#[test]
fn the_two_plates_agree_about_where_the_sky_is_bright() {
    let features = features();
    let opts = exeviz_render::plate::RenderOpts::new(512, true);
    let engraved = orrery::describe(&features, &opts).expect("the orrery describes");
    let photographed = astrograph::describe(&features).expect("the astrograph describes");
    assert_eq!(
        engraved.code_share_bp, photographed.code_share_bp,
        "the two plates' code share differs ({} against {}), so they are not \
         building one axis",
        engraved.code_share_bp, photographed.code_share_bp
    );
    let apart = i64::from(engraved.mean_tone_bp) - i64::from(photographed.mean_tone_bp);
    println!(
        "MEASURED mean tone bp: orrery {} astrograph {} (apart {apart}); code share {} / {}",
        engraved.mean_tone_bp,
        photographed.mean_tone_bp,
        engraved.code_share_bp,
        photographed.code_share_bp
    );
    assert!(
        apart.abs() <= 5,
        "the two plates' mean tone differs by {apart} ten-thousandths ({} against \
         {}); measured, the gap is **0** — the half-quantum hue dither is centred \
         over 262,144 bins, so it costs the mean nothing at this precision — and a \
         gap over five parts in ten thousand means one plate's tone constants have \
         been re-tuned",
        engraved.mean_tone_bp,
        photographed.mean_tone_bp
    );
    assert!(
        engraved.mean_tone_bp > 0 && photographed.mean_tone_bp > 0,
        "a mean tone of zero would make this comparison vacuous"
    );
}

/// A sidecar with the code tier both plates need, over the class map [`runs`]
/// lays out.
///
/// Deliberately thin: nothing here is asked to look like a real binary, because
/// what is being compared is a coordinate system rather than a picture. What it
/// does have to be is *finalized*, so that the sidecar the two plates read is one
/// the schema would accept.
fn features() -> Features {
    let file: Vec<u8> = (0..FILE_SIZE)
        .map(|offset| {
            #[allow(clippy::cast_possible_truncation)]
            let byte = (offset % 251) as u8;
            byte
        })
        .collect();
    let mut counts = [0_u32; 65_536];
    for pair in file.windows(2) {
        counts[DigramField::cell_index(pair[0], pair[1])] += 1;
    }
    let stride = TrigramCloud::stride_for(FILE_SIZE);
    let points: Vec<[u8; 3]> = (0..file.len().saturating_sub(2))
        .step_by(stride as usize)
        .map(|offset| [file[offset], file[offset + 1], file[offset + 2]])
        .collect();
    let entropy = EntropyCurve {
        window: EntropyCurve::window_size_for(FILE_SIZE),
        values_q: (0..EntropyCurve::window_count_for(FILE_SIZE))
            .map(|window| {
                #[allow(clippy::cast_possible_truncation)]
                let value = (700 + (window * 811) % 3_300) as u16;
                value
            })
            .collect(),
    };
    let mut class_map = ClassMapBuilder::new();
    for run in runs() {
        class_map.push(run.class, u64::from(run.len));
    }
    let mut features = Features {
        format_version: FEATURES_FORMAT_VERSION,
        analysis_version: ANALYSIS_VERSION,
        tool_version: TOOL_VERSION.to_owned(),
        input: InputInfo {
            filename: "registration.elf".to_owned(),
            file_size: FILE_SIZE,
            file_blake3: "7c".repeat(32),
            format: BinaryFormat::Elf64,
            arch: Arch::X86_64,
            little_endian: true,
            entry_va: 0x1000,
        },
        identity: Identity {
            kind: FingerprintKind::Semantic,
            fingerprint: "31d4".repeat(16),
            normalization_version: NORMALIZATION_VERSION,
            sketch: [3, 5, 7, 11, 13, 17, 19, 23],
            discovery: DiscoveryProvenance::none(),
        },
        container: Container {
            sections: vec![Section {
                index: 0,
                name: ".text".to_owned(),
                kind: SectionKind::Code,
                va: 0x1000,
                vsize: FILE_SIZE,
                file_off: 0,
                file_size: FILE_SIZE,
                perms: PERM_R | PERM_X,
                entropy_q: entropy.mean_q(FILE_SIZE, 0, FILE_SIZE).unwrap_or(0),
                class_tally: {
                    let mut tally = [0_u64; 13];
                    for run in runs() {
                        tally[run.class.index()] += u64::from(run.len);
                    }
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
        code: CodeFeatures {
            functions: Vec::new(),
            call_edges: Vec::new(),
            thunks: Vec::new(),
            texture: CodeTexture::empty(),
            opclass_totals: [0; 16],
        },
        warnings: Vec::new(),
        finalized: false,
    };
    features.finalize();
    features
}
