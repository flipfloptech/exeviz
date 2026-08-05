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
//! **5.4% of the disc radius — 82.3 px at 2048² at the astrograph's crop** —
//! apart, and the sheets are the same sky at the scale of a region and not
//! comparable mark for mark. (This header said 63.6 px and 7%, which is
//! §7.16.1's *retracted* figure: measured on a reimplemented ladder against a
//! pre-crop radius of 881 px, corrected by §11.8.1 rule 1's row 35, and left
//! here by a sweep that reached the design and the plate and not this file.
//! Blocker 5 of PR 33c's review, and the fifth site of five.) A reader
//! may say "that bright arc is the same arc" and may not say "that is the same
//! star". [`the_two_plates_draw_independent_warps`] is the measured form of that,
//! and it is here beside the registration test on purpose: the claim and its
//! limit are one paragraph in §7.16.1 and they should be one file here.

use exeviz_core::features::{
    Arch, BinaryFormat, ByteClass, ByteFeatures, ClassMapBuilder, ClassRun, CodeFeatures,
    CodeTexture, Container, DigramField, DiscoveryProvenance, EntropyCurve, Features,
    FingerprintKind, Identity, InputInfo, RelocDensity, Section, SectionKind, StringSample,
    TextureRun, TrigramCloud, ValueCurve, ANALYSIS_VERSION, FEATURES_FORMAT_VERSION,
    NORMALIZATION_VERSION, PERM_R, PERM_X, TOOL_VERSION,
};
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
/// applied on one side. Measured, all three of those divergences, each at the third
/// probe:
///
/// * the **astrograph's** `WEIGHT_OTHER` 0.34 → 0.35 — `offset 64: astrograph
///   (0xbfe5df6ca0e3409f, 0xbfe568e947535d87) against orrery (0xbfe5f32a73f4281b,
///   0xbfe554ab818a9898)`, which is 0.0009 of the disc radius, 1.4 px at 2048², and
///   would pass any tolerance a reviewer would think to write;
/// * the **astrograph's** `FOLD_ORDER` 12 → 11 — `offset 64: astrograph
///   (0xbfe5f941d9a47d4f, 0xbfe55351a0ebc9f4) against orrery (…)`;
/// * the **orrery's** `WEIGHT_OTHER` 0.34 → 0.35, the same divergence from the other
///   side — `offset 64: astrograph (0xbfe5f32a73f4281b, 0xbfe554ab818a9898) against
///   orrery (0xbfe5df6ca0e3409f, …)` — which is the one no test written from inside
///   either plate could have caught.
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
/// §7.16.1's limit, measured on what the two plates draw.
///
/// §6.1 keys a layer seed to `(plate, layer)`, so the astrograph's `"warp"` layer
/// and the orrery's are different 256-bit seeds even though the layer has the same
/// name, and the two plates therefore draw different flows from one fingerprint.
/// Two things are checked and the second is the one that means anything:
///
/// 1. **the two seeds differ**, which is the mechanism — and if a future rename
///    ever made them equal the plates would silently become registered, which
///    sounds like an improvement and is a §6.1 violation and the trap §7.16.1
///    rejected buying registration with;
/// 2. **the two plates' own warped placements differ by tens of pixels**, read off
///    each plate's own `Sky` through its own `warped_placements`, over the same
///    1,028 offsets the registration test uses.
///
/// **The second assertion exists because the first does not control, which PR
/// 33c's mutation harness measured rather than argued.** The first version of this
/// test had clause 1 alone, deriving both seeds here from the two public ids: that
/// is a statement about `PlateSeeds` and not about either plate, and seeding the
/// astrograph's whole `Sky` from the string `"orrery"` — the exact defect §7.16.1
/// calls a trap — left it **green**, where the repaired test fails with `the two
/// plates place one offset 0.0000 of the disc radius apart at the median`. §11.8.1
/// rule 1's third clause is "check that
/// the control you built actually controls", and the cheapest form of that is to
/// mutate the thing the control is about and watch. The repair is a public
/// placement surface on each plate, so the limit is observed on the plates rather
/// than re-derived beside them.
///
/// **Measured, in disc radii and then in pixels at 2048² over the shipped crop's
/// 1,536 px radius: median 0.0536 (82.3 px), p90 0.1051 (161.4 px), worst 0.1816
/// (278.9 px).** §7.16.1 quotes 63.6 px at the median and says in the same breath
/// that its figures come from a reimplemented ladder whose "lattice hash is not the
/// tree's"; these are the tree's own, and §7.16.1 is amended with them (§11.8.1
/// rule 1's row 35). The band is a band rather than a value because it is one
/// fingerprint's draw: what it has to exclude is **zero** — the seeds collided, and
/// the sheets would be registered by accident — and **one**, the flow having
/// stopped being a perturbation of the identity.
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

    // What the two plates actually draw, each through its own `Sky`.
    let probes = probes();
    let opts = exeviz_render::plate::RenderOpts::new(2_048, true);
    let engraved = orrery::warped_placements(&features, &opts, &probes).expect("the orrery places");
    let photographed =
        astrograph::warped_placements(&features, &probes).expect("the astrograph places");
    let unwarped = astrograph::unwarped_placements(
        &features
            .bytes
            .class_map
            .runs()
            .expect("the class map decodes"),
        features.input.file_size,
        &probes,
    );
    let mut apart: Vec<f64> = Vec::new();
    // **One counter per plate, because the control has to hold for both.** The
    // first version counted only the astrograph, and the review measured what that
    // costs: with the *orrery's* `warped_placements` returning its unwarped points —
    // one plate drawing no warp at all — all three registration tests passed, because
    // the median then is just the astrograph's own displacement, comfortably inside
    // the band. The test that exists to say two plates draw two independent warps
    // passed when one of them drew none (its finding 6). The unwarped vector is
    // bit-identical between the plates — the sibling test asserts exactly that — so
    // `plain` is *both* plates' unwarped placement and one loop can check both.
    let mut engraved_moved = 0_usize;
    let mut photographed_moved = 0_usize;
    for ((left, right), plain) in engraved.iter().zip(&photographed).zip(&unwarped) {
        let (dx, dy) = (left.0 - right.0, left.1 - right.1);
        apart.push((dx * dx + dy * dy).sqrt());
        if (left.0 - plain.0).abs() > 1e-12 || (left.1 - plain.1).abs() > 1e-12 {
            engraved_moved += 1;
        }
        if (right.0 - plain.0).abs() > 1e-12 || (right.1 - plain.1).abs() > 1e-12 {
            photographed_moved += 1;
        }
    }
    let floor = probes.len() * 9 / 10;
    assert!(
        engraved_moved > floor,
        "the **orrery's** warp moved only {engraved_moved} of {} placements, so this \
         comparison is measuring one plate's warp against the shared unwarped map \
         rather than two plates against each other",
        probes.len()
    );
    assert!(
        photographed_moved > floor,
        "the **astrograph's** warp moved only {photographed_moved} of {} placements, \
         so this comparison is measuring one plate's warp against the shared unwarped \
         map rather than two plates against each other",
        probes.len()
    );
    apart.sort_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    let median = apart[apart.len() / 2];
    let worst = *apart.last().expect("probes");
    println!(
        "MEASURED divergence in disc radii: median {median:.4} p90 {:.4} worst {worst:.4} \
         (at 2048² over a {:.0} px radius: median {:.1} px p90 {:.1} px worst {:.1} px)",
        apart[apart.len() * 9 / 10],
        astrograph::DISC_RADIUS * 2048.0,
        median * astrograph::DISC_RADIUS * 2048.0,
        apart[apart.len() * 9 / 10] * astrograph::DISC_RADIUS * 2048.0,
        worst * astrograph::DISC_RADIUS * 2048.0
    );
    assert!(
        median > 0.005,
        "the two plates place one offset {median:.4} of the disc radius apart at the \
         median, which is a registration this plate does not claim and §6.1 does \
         not allow"
    );
    assert!(
        median < 0.15 && worst < 0.40,
        "the two plates put one offset {median:.4} apart at the median and \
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
///
/// **Both legs run, because one sidecar cannot exercise all six constants.**
/// [`features`] carries `CodeTexture::empty()`, so `packing_spans` returns
/// nothing, every `Code` bin takes the 0.5 default packing and
/// `PACKING_LOOSE_LEN` / `PACKING_TIGHT_LEN` are off the compared path entirely
/// — five of the six named constants are exercised and that pair is not, which
/// is the review's note 33. The second leg is the same comparison over
/// [`features_with_code_texture`], and it carries its own control: the textured
/// sidecar must *move* each plate's mean tone, or the leg is comparing the same
/// two numbers twice. **Measured: 1,894 against 1,894 ten-thousandths with the
/// texture and 1,783 against 1,783 without it** — the texture moves the mean by
/// 111 parts in ten thousand, which is the control, and the two plates still
/// agree exactly, which is the claim.
///
/// Mutation, one per leg: the astrograph's `NEBULA_PEAK` 0.66 → 0.67 — a
/// hundredth of one tone constant — fails with `the two plates' mean tone
/// differs by -17 ten-thousandths (1783 against 1800)` (`A5`); the astrograph's
/// `PACKING_LOOSE_LEN` 6.0 → 5.0 fails with `the two plates' mean tone over a
/// sidecar with a code texture differs by 21 ten-thousandths (1894 against
/// 1873)` — and it fails *there*, at the second leg's assertion, which is the
/// harness's declared-site check proving that the first leg passed the same
/// mutation. That is what note 33 was about.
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

    // The second leg (note 33): the same two plates over a sidecar that has a
    // code texture, so the packing window is on the compared path.
    let textured = features_with_code_texture();
    let engraved_packed = orrery::describe(&textured, &opts).expect("the orrery describes");
    let photographed_packed = astrograph::describe(&textured).expect("the astrograph describes");
    println!(
        "MEASURED with a code texture: orrery {} astrograph {}; without: {} / {}",
        engraved_packed.mean_tone_bp,
        photographed_packed.mean_tone_bp,
        engraved.mean_tone_bp,
        photographed.mean_tone_bp
    );
    assert!(
        engraved_packed.mean_tone_bp != engraved.mean_tone_bp
            && photographed_packed.mean_tone_bp != photographed.mean_tone_bp,
        "the code texture left both plates' mean tone where it was ({} and {}), \
         so this leg is comparing the textureless sidecar twice and the packing \
         window is still off the compared path",
        engraved_packed.mean_tone_bp,
        photographed_packed.mean_tone_bp
    );
    assert_eq!(
        engraved_packed.code_share_bp, photographed_packed.code_share_bp,
        "the two plates' code share differs over a textured sidecar ({} against \
         {}), so they are not building one axis",
        engraved_packed.code_share_bp, photographed_packed.code_share_bp
    );
    let apart_packed =
        i64::from(engraved_packed.mean_tone_bp) - i64::from(photographed_packed.mean_tone_bp);
    assert!(
        apart_packed.abs() <= 5,
        "the two plates' mean tone over a sidecar with a code texture differs by \
         {apart_packed} ten-thousandths ({} against {}); measured, the gap is the \
         same **0** the textureless leg reads, and a gap over five parts in ten \
         thousand here means one plate has re-tuned `PACKING_LOOSE_LEN`, \
         `PACKING_TIGHT_LEN`, `CLOUD_LOW` or `CLOUD_HIGH`",
        engraved_packed.mean_tone_bp,
        photographed_packed.mean_tone_bp
    );
}

/// [`features`], plus the one thing it does not have: a **code texture**.
///
/// One run over the fixture's single executable section — 256 spans of 64
/// instructions each, `len_sum` 192, so a mean decoded length of exactly 3.0
/// bytes, which sits inside §7.8's loose/tight window (6.0 → 2.4) and reads as a
/// packing of 0.8333 rather than the 0.5 an absent texture defaults to. That is
/// what puts `PACKING_LOOSE_LEN` and `PACKING_TIGHT_LEN` on the path this file
/// compares (the review's note 33), and the numbers are chosen to be legible
/// rather than realistic: 64 instructions per 256 bytes is dense, and `len_sq_sum`
/// is 576 per span for consistency although neither plate's tone reads it.
///
/// The geometry is not free to choose: §3.5 derives a run from its section, and
/// `Features::finalize` enforces it — one run per executable section, starting at
/// the section VA, with `ceil(min(vsize, file_size) / 256)` spans.
fn features_with_code_texture() -> Features {
    let mut features = features();
    let spans = usize::try_from(TextureRun::span_count_for(FILE_SIZE)).expect("256 spans");
    let mut texture = CodeTexture::empty();
    texture.runs.push(TextureRun::from_spans(
        0,
        0x1000,
        &vec![64_u16; spans],
        &vec![192_u16; spans],
        &vec![576_u16; spans],
    ));
    features.code.texture = texture;
    features.finalized = false;
    features.finalize();
    features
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
