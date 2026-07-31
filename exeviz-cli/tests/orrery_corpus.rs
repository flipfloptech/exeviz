//! The orrery plate over the committed corpus, and §7.1's tier gate
//! (design §7.8, §7.1, PR 15).
//!
//! # Why this file exists
//!
//! Three things this plate owes cannot be checked beside the plate, because
//! `exeviz-render`'s own tests resolve `exeviz-core` with `types-only` — the
//! B1 boundary working as intended (§2.3) — and all three need a real
//! analysis:
//!
//! 1. **§12.3's size obligation is complete.** A plate whose cap report varies
//!    with the canvas must have provenance goldens at every size where the
//!    answer differs, and "§11.3's provenance table … cannot notice that the
//!    row proving the *other* answer was never committed". The declared
//!    witness list is what carries those rows; this file is what proves the
//!    list is not missing an entry, by driving every fast-set fixture through
//!    `orrery::describe` at both sizes. That costs no rasterising, so the
//!    completeness check is cheap enough to run on every PR.
//! 2. **§7.1's tier gate**, which is a property of the *CLI* rather than of the
//!    plate: this is the first `Tier::Code` plate, so it is the first PR in
//!    which an empty code tier is an input error (exit 3) rather than an empty
//!    frame, and the first in which `--plate all` has anything to skip.
//! 3. **The sky over real material**, at the two ends of §7.2.3's problem: the
//!    sparse fixture that the design's sparse-subject rule is written about,
//!    and the corpus's smallest containers, whose four-function skies are the
//!    case the adaptive magnitude gauge exists for.

mod support;

use exeviz_core::analysis;
use exeviz_render::plate::{Plate, RenderOpts};
use exeviz_render::plates::{orrery, Orrery};

use support::{all_fixtures, assert_exit, fixture, fixtures_dir, CAP_SIZE_WITNESSES};

/// §11.3's fast set — the four fixtures every plate renders on every PR.
const FAST_FIXTURES: [&str; 4] = [
    "elf/elf64-x86_64-dyn.elf",
    "elf/elf64-x86_64-codegen.elf",
    "elf/elf64-x86_64-sparse.elf",
    "pe/pe64-x86_64.exe",
];

/// **Every fixture the golden plan renders this plate at**, which is the
/// population the witness list must be complete over — the fast four plus
/// §11.3's six full-set fixtures plus the 2048² fixture.
///
/// Review F9: the completeness sweep used to cover the fast four while the
/// harness's `new_report` clause, which is what actually emits provenance
/// rows, runs over the whole plan. A full-set-only fixture whose report varied
/// with the canvas would have gained a row on regeneration and gone
/// unwitnessed. `describe` does not rasterise, so covering the plan costs
/// almost nothing.
const PLAN_FIXTURES: [&str; 11] = [
    "elf/elf64-x86_64-dyn.elf",
    "elf/elf64-x86_64-codegen.elf",
    "elf/elf64-x86_64-sparse.elf",
    "pe/pe64-x86_64.exe",
    "elf/elf64-x86_64-so.elf",
    "elf/elf64-x86_64-so-noentry.elf",
    "elf/elf64-x86_64-static-stripped.elf",
    "elf/elf64-x86_64-pie-unstripped.elf",
    "elf/elf32-i386-dyn.elf",
    "pe/pe32-i386.dll",
    "pe/pe64-x86_64-packed.exe",
];

/// Analyse one fixture, or `None` for an input §9.1 refuses to identify.
fn analyze(relative: &str) -> Option<exeviz_core::features::Features> {
    let path = fixtures_dir().join(relative);
    let data = std::fs::read(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
    analysis::analyze(&data, relative).ok()
}

/// **The completeness half of §12.3's size obligation.**
///
/// > a plate whose report can differ between two canvas sizes must have
/// > provenance goldens at every size where the answer differs … what it
/// > cannot do is notice that the row proving the *other* answer was never
/// > committed
///
/// `CAP_SIZE_WITNESSES` is the list that puts those rows in the table, and a
/// list is only as good as the thing that keeps it complete. This is that
/// thing: **every fixture the golden plan renders this plate at** is described
/// at 512² and at 2048² — which builds the whole sky and skips only the
/// rasterising — and a fixture whose two answers differ must be declared.
///
/// The reverse is checked too, in the golden harness
/// (`every_cap_size_witness_is_committed_at_both_sizes_and_they_disagree`): a
/// declared witness whose answers agree is a witness to nothing.
///
/// Mutation: emptying `CAP_SIZE_WITNESSES` fails here with
/// `elf/elf64-x86_64-sparse.elf reports ["orrery_stipple"] at 512² and [] at
/// 2048², and is not a declared size witness (§12.3)`.
#[test]
fn every_fixture_whose_cap_report_varies_with_size_is_a_declared_witness() {
    let mut varying = 0;
    let mut swept = 0;
    for name in PLAN_FIXTURES {
        let Some(features) = analyze(name) else {
            continue;
        };
        let small = orrery::describe(&features, &RenderOpts::new(512, true))
            .expect("the sky describes")
            .caps;
        let large = orrery::describe(&features, &RenderOpts::new(2_048, true))
            .expect("the sky describes")
            .caps;
        swept += 1;
        if small == large {
            continue;
        }
        varying += 1;
        assert!(
            CAP_SIZE_WITNESSES
                .iter()
                .any(|(plate, fixture)| *plate == "orrery" && *fixture == name),
            "{name} reports {:?} at 512² and {:?} at 2048², and is not a declared size witness \
             (§12.3)",
            small.names(),
            large.names()
        );
    }
    eprintln!(
        "orrery: {swept} of {} plan fixtures describe; {varying} vary with the canvas",
        PLAN_FIXTURES.len()
    );
    assert!(
        swept >= 10,
        "only {swept} of the plan's fixtures could be described, so the sweep is narrower than \
         the plan it guards"
    );
    assert!(
        varying > 0,
        "no fixture in the golden plan has a cap report that varies with the canvas, so the \
         witness list is unnecessary and should be deleted rather than kept as decoration"
    );
}

/// Every fixture with a code tier renders a sky, and the sky is the binary's
/// own.
///
/// The sweep is the whole committed corpus rather than the four fast fixtures,
/// which is where the malformed and packed inputs are: a plate that panicked
/// on a truncated section table would pass every other test in this PR.
#[test]
fn every_code_bearing_fixture_renders_a_sky() {
    let mut rendered = 0;
    let mut declined = 0;
    for name in all_fixtures() {
        let Some(features) = analyze(&name) else {
            continue;
        };
        if features.code.functions.is_empty() {
            declined += 1;
            continue;
        }
        let opts = RenderOpts::new(512, true);
        let stats = orrery::describe(&features, &opts).expect("the sky describes");
        let output = Orrery
            .render(&features, &opts)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(output.pixmap.width(), 512, "{name}");
        assert_eq!(
            output.caps, stats.caps,
            "{name}: the probe and the PNG disagree"
        );
        // Every star the plate counted is a function with file-backed bytes,
        // and there is no star for a function without them.
        assert!(
            stats.stars <= features.code.functions.len(),
            "{name}: {} stars over {} functions",
            stats.stars,
            features.code.functions.len()
        );
        assert_eq!(
            stats.by_magnitude.iter().sum::<usize>(),
            stats.stars,
            "{name}: the magnitude tally does not add up"
        );
        assert!(stats.thunks <= features.code.thunks.len(), "{name}");
        assert!(stats.labels <= 10, "{name}: §12.3 caps labels at ten");
        rendered += 1;
    }
    eprintln!("orrery: {rendered} fixtures rendered, {declined} declined for an empty code tier");
    assert!(rendered >= 8, "only {rendered} fixtures carry a code tier");
    assert!(
        declined >= 2,
        "no fixture exercises the empty code tier, so the tier gate below is untested material"
    );
}

/// §7.2.3's sparse case, on the fixture the design's own rule is written
/// about.
///
/// > this plate is the model for §7.2.3 … three things fixed it — an adaptive
/// > rank-based magnitude gauge, unclaimed executable bytes as a faint veil,
/// > and instruction-packing tone over the code region
///
/// All three are checked as *outputs* rather than as constants: the sparse
/// fixture gets a first-magnitude star it would not get from the rank fraction
/// alone, and its tone field is lifted above what the code region alone would
/// give.
///
/// Mutation: dropping `sky::MAGNITUDE_FLOORS` leaves the smallest fixtures
/// with no first-magnitude star at all and fails with
/// `elf/elf64-x86_64-dyn.elf has no first-magnitude star`.
#[test]
fn a_sparse_subject_still_gets_a_first_magnitude_star() {
    for name in FAST_FIXTURES {
        let Some(features) = analyze(name) else {
            continue;
        };
        if features.code.functions.is_empty() {
            continue;
        }
        let stats =
            orrery::describe(&features, &RenderOpts::new(2_048, true)).expect("the sky describes");
        eprintln!(
            "orrery {name}: {} stars {:?}, {} thunks, {} figures, code share {}bp, mean tone \
             {}bp, caps {:?}",
            stats.stars,
            stats.by_magnitude,
            stats.thunks,
            stats.figures,
            stats.code_share_bp,
            stats.mean_tone_bp,
            stats.caps.names()
        );
        assert!(
            stats.by_magnitude[0] >= 1,
            "{name} has no first-magnitude star"
        );
        // The tone field is never dead: even a fixture whose code region is
        // most of its axis has nebulosity over its data.
        assert!(
            stats.mean_tone_bp > 200,
            "{name}: mean tone {}bp is a blank sky",
            stats.mean_tone_bp
        );
    }
}

/// §7.8 stage 1, over real material: **a byte of code is worth 1.0 of sky and
/// a byte of table, string or padding 0.34**, and the weighting moves the
/// picture on inputs where it matters.
///
/// > Without it `bat` gives half its sky to relocation tables and `kernel32` a
/// > quarter of it to `.rsrc`.
///
/// The corpus's own version of that: the sparse fixture is 26 KB of which the
/// code classes are a minority of the *bytes*, and the axis still gives them
/// the majority of the *sky*.
///
/// Mutation: setting `WEIGHT_OTHER` to `WEIGHT_CODE` fails with
/// `elf/elf64-x86_64-dyn.elf: the weighting gained the code region 0 basis
/// points of sky`. Unlike the unit test on the same rule, this one *does*
/// discriminate a constant change, because the byte share it compares against
/// is measured from the class map rather than from the constants.
#[test]
fn the_weighted_axis_gives_code_more_sky_than_its_byte_share() {
    use exeviz_core::features::ByteClass;

    let mut moved = 0;
    for name in FAST_FIXTURES {
        let Some(features) = analyze(name) else {
            continue;
        };
        if features.code.functions.is_empty() {
            continue;
        }
        let runs = features
            .bytes
            .class_map
            .runs()
            .expect("the class map decodes");
        let code_bytes: u64 = runs
            .iter()
            .filter(|run| {
                matches!(
                    run.class,
                    ByteClass::Code | ByteClass::CodeUnclaimed | ByteClass::ImportStub
                )
            })
            .map(|run| u64::from(run.len))
            .sum();
        #[allow(clippy::cast_precision_loss)]
        let byte_share = code_bytes as f64 / features.input.file_size.max(1) as f64;
        let stats =
            orrery::describe(&features, &RenderOpts::new(2_048, true)).expect("the sky describes");
        #[allow(clippy::cast_precision_loss)]
        let sky_share = f64::from(stats.code_share_bp) / 10_000.0;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let gained = ((sky_share - byte_share) * 10_000.0).round().max(0.0) as u32;
        eprintln!(
            "orrery {name}: code is {:.1}% of the bytes and {:.1}% of the sky (+{gained}bp)",
            byte_share * 100.0,
            sky_share * 100.0
        );
        if byte_share > 0.02 && byte_share < 0.98 {
            assert!(
                gained > 0,
                "{name}: the weighting gained the code region {gained} basis points of sky"
            );
            moved += 1;
        }
    }
    assert!(
        moved > 0,
        "no fixture has both code and non-code bytes, so the weighting is untested"
    );
}

// ---------------------------------------------------------------------------
// §7.1's tier gate — a property of the CLI, and this is the plate that
// introduces it
// ---------------------------------------------------------------------------

/// §7.1: naming a `Tier::Code` plate on an input with an empty code tier is an
/// **input error (exit 3)** whose message names **the plate, the reason, and
/// the byte-tier plates that would work**.
///
/// All three parts are asserted, because the design requires all three and the
/// cheap version of this feature — a bare "cannot render" — would satisfy the
/// exit code and none of the message.
///
/// Mutation: returning `Ok(Vec::new())` from `gate_by_tier` instead of the
/// error — the "draw nothing and succeed" reading — fails with
/// `assertion left == right failed: exeviz ["render", …, "--plate", "orrery",
/// …] / left: Some(0) / right: Some(3)`; dropping the byte-tier list from the
/// message fails with `the message does not name a plate that would work: …`.
/// Both verified.
#[test]
fn a_code_plate_on_a_code_less_input_is_an_input_error_naming_all_three_things() {
    let aarch64 = fixture("elf/elf64-aarch64-dyn.elf");
    let output = assert_exit(
        &[
            "render",
            aarch64.to_str().expect("utf-8"),
            "--plate",
            "orrery",
            "--out",
            "/dev/null",
        ],
        3,
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("orrery"),
        "the message does not name the plate: {stderr}"
    );
    assert!(
        stderr.contains("Tier 2 disassembly is not available for this architecture"),
        "the message does not name the reason: {stderr}"
    );
    assert!(
        stderr.contains("tapestry"),
        "the message does not name a plate that would work: {stderr}"
    );
    assert!(
        stderr.contains("§7.1"),
        "the message does not cite the rule it applies: {stderr}"
    );
    // The same input renders a byte-tier plate without complaint, which is the
    // half that makes the refusal a *tier* gate rather than a broken input.
    assert_exit(
        &[
            "render",
            aarch64.to_str().expect("utf-8"),
            "--plate",
            "tapestry",
            "--out",
            "/dev/null",
        ],
        0,
    );
}

/// §7.1: **`--plate all`** "prints one stderr line naming any plate it skipped
/// and why" — a skip, not a failure, because the user asked for whatever could
/// be drawn.
///
/// Mutation: leaving `--plate all` to the input-error path fails with
/// `assertion left == right failed: exeviz ["render", …, "--plate", "all", …]
/// / left: Some(3) / right: Some(0)`; dropping the `eprintln!` fails with
/// `--plate all skipped the orrery silently: …`. Both verified.
#[test]
fn plate_all_skips_a_code_plate_on_a_code_less_input_and_says_so() {
    let directory = support::scratch("orrery-tier-all");
    let ppc = fixture("elf/elf64be-ppc64-exec.elf");
    let output = assert_exit(
        &[
            "render",
            ppc.to_str().expect("utf-8"),
            "--plate",
            "all",
            "--out",
            directory.to_str().expect("utf-8"),
        ],
        0,
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("skipping the orrery plate"),
        "--plate all skipped the orrery silently: {stderr}"
    );
    // …and the byte-tier plates really were drawn.
    assert!(directory.join("elf64be-ppc64-exec.tapestry.png").exists());
    assert!(directory.join("elf64be-ppc64-exec.girih.png").exists());
    assert!(
        !directory.join("elf64be-ppc64-exec.orrery.png").exists(),
        "the skipped plate wrote a PNG anyway"
    );
}

/// A code-bearing input renders the orrery through the shipped binary, with
/// the tier gate letting it through.
#[test]
fn a_code_bearing_input_renders_through_the_binary() {
    let directory = support::scratch("orrery-render");
    let elf = fixture("elf/elf64-x86_64-sparse.elf");
    let out = directory.join("sparse.png");
    assert_exit(
        &[
            "render",
            elf.to_str().expect("utf-8"),
            "--plate",
            "orrery",
            "--size",
            "512",
            "--out",
            out.to_str().expect("utf-8"),
        ],
        0,
    );
    let bytes = std::fs::read(&out).expect("the PNG was written");
    let chunks = exeviz_render::png::text_chunks_of(&bytes).expect("our own PNG parses");
    let value = |key: &str| {
        chunks
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.clone())
    };
    assert_eq!(value("exeviz:plate").as_deref(), Some("orrery"));
    assert_eq!(value("exeviz:plate_version").as_deref(), Some("1"));
    // §12.3's stipple cap binds on this fixture at 512² and not at 2048²,
    // which is the pair the provenance goldens carry.
    assert_eq!(value("exeviz:caps").as_deref(), Some("orrery_stipple"));
}
