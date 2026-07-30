//! The golden-image harness (design §11.3, §11.9) — **the shared test
//! infrastructure PRs 11 and 17 inherit.**
//!
//! > BLAKE3 hashes of encoded PNGs — one shared golden set, asserted on all
//! > three pinned triples. Per plate: fast 512² goldens for every fixture plus
//! > one 2048² default-size golden.
//!
//! Every registered plate (§7.1) is swept automatically, so PR 11 registering
//! the mandala adds its goldens by regenerating this file rather than by
//! writing a second harness. The 2048² row exists because encoder behavior,
//! label layout and cap interactions all differ with scale, and "the default
//! size must be covered by exactly what users run".
//!
//! # Why a hash and not the PNG
//!
//! A 2048² tapestry is ~4 MB; twenty-nine of them per plate would be a
//! committed corpus larger than the repository. A BLAKE3 of the encoded bytes
//! detects any change at all — pixels, chunk order, encoder settings — which
//! is what a golden is for. When one moves, the way to *see* what moved is to
//! render both revisions and look; `REGENERATE` says how.
//!
//! # What is normalized, and what is not
//!
//! Only `tool_version`, exactly as §11.2 normalizes it for feature goldens and
//! for the same reason: it is a PNG `tEXt` chunk (§7.4.4), so a release would
//! otherwise churn every image golden with no version bump to justify it under
//! §11.9. `analysis_version` and `normalization_version` are deliberately *not*
//! normalized — §11.9's rule leans on their being in the file, because a bump
//! to either necessarily regenerates every image golden.
//!
//! Regenerating (only alongside the version bump §11.9 requires):
//!
//! ```text
//! cargo test -p exeviz-cli --test golden_images -- --ignored regenerate
//! ```

mod support;

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::Command;

use exeviz_core::analysis;
use exeviz_core::features::Features;
use exeviz_render::plate::{ArcWeighting, RenderOpts};
use exeviz_render::plates::{self, PlateRef};
use exeviz_render::png::{self, PngMetadata};
use support::{all_fixtures, fixtures_dir, scratch, EXEVIZ, GOLDEN_TOOL_VERSION};

const REGENERATE: &str = "regenerate with: cargo test -p exeviz-cli --test golden_images \
                          -- --ignored regenerate";

/// §11.3's fast size: every fixture, every plate.
const FAST_SIZE: u32 = 512;

/// §11.3's default-size golden: one fixture per plate, at what users run.
const DEFAULT_SIZE: u32 = 2_048;

/// The fixture that carries the 2048² row.
///
/// The richest one in the corpus: real control flow, every §14.2 opcode lane,
/// symbols, imports and a string pool — so the default-size golden exercises
/// outlines, tint, constellations and labels rather than an empty field.
const DEFAULT_SIZE_FIXTURE: &str = "elf/elf64-x86_64-pie-unstripped.elf";

/// One row of the golden table.
#[derive(Debug, PartialEq, Eq)]
struct Row {
    plate: &'static str,
    size: u32,
    fixture: String,
    /// The PNG's BLAKE3, or `error` for a fixture §9.1 refuses to analyze.
    outcome: String,
}

impl Row {
    fn line(&self) -> String {
        format!(
            "{:<10} {:<5} {:<44} {}",
            self.plate, self.size, self.fixture, self.outcome
        )
    }
}

/// Render one fixture with one plate and hash the PNG.
///
/// A fixture analysis refuses (§9.1: not a container, empty) has no `Features`
/// and therefore no image; the row records `error` so that a fixture becoming
/// renderable — or ceasing to be — moves a golden instead of silently changing
/// what the sweep covers.
fn outcome(plate: PlateRef, fixture: &str, size: u32) -> String {
    let path = fixtures_dir().join(fixture);
    let data = std::fs::read(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
    let Ok(mut features) = analysis::analyze(&data, fixture) else {
        return "error".to_owned();
    };
    features.tool_version = GOLDEN_TOOL_VERSION.to_owned();
    blake3::hash(&encode(plate, &features, size))
        .to_hex()
        .to_string()
}

/// Render and encode, exactly as `exeviz render` does.
fn encode(plate: PlateRef, features: &Features, size: u32) -> Vec<u8> {
    let opts = RenderOpts::new(size, true, ArcWeighting::Sqrt);
    let pixmap = plate
        .render(features, &opts)
        .unwrap_or_else(|error| panic!("{}: {error}", plate.id()));
    png::encode(&pixmap, &PngMetadata::new(features, plate))
        .unwrap_or_else(|error| panic!("{}: {error}", plate.id()))
}

/// Every row the committed table must contain, in file order.
fn rows() -> Vec<Row> {
    let fixtures = all_fixtures();
    let mut rows = Vec::new();
    for plate in plates::all() {
        for fixture in &fixtures {
            rows.push(Row {
                plate: plate.id(),
                size: FAST_SIZE,
                fixture: fixture.clone(),
                outcome: outcome(*plate, fixture, FAST_SIZE),
            });
        }
        rows.push(Row {
            plate: plate.id(),
            size: DEFAULT_SIZE,
            fixture: DEFAULT_SIZE_FIXTURE.to_owned(),
            outcome: outcome(*plate, DEFAULT_SIZE_FIXTURE, DEFAULT_SIZE),
        });
    }
    rows
}

fn golden_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/images.txt")
}

fn header() -> String {
    format!(
        "# exeviz image goldens (§11.3, §11.9)\n\
         #\n\
         # BLAKE3 of each encoded PNG, with `tool_version` normalized to \
         {GOLDEN_TOOL_VERSION}.\n\
         # One shared set for all three pinned triples (§10.9): these hashes are \
         asserted\n\
         # on x86_64-gnu, aarch64-gnu and x86_64-musl, and a single-runner \
         mismatch is a\n\
         # determinism bug to root-cause, never a per-triple overlay.\n\
         #\n\
         # A row may move only alongside the owning plate's PLATE_VERSION bump, or an\n\
         # upstream ANALYSIS_VERSION / NORMALIZATION_VERSION bump \
         (§11.9; scripts/golden-version-rule.sh).\n\
         # A row *added* for a new fixture needs no bump: a new input is not a moved\n\
         # output, and the rule compares the rows both sides have.\n\
         #\n\
         # NOT A PALETTE FREEZE. The anchors these hashes were cut from are PR 9's\n\
         # placeholders: Resolved Question 2's print proof (all eight families proofed\n\
         # on paper, signed off per family) is still open. The PR plan made it PR 10's\n\
         # gate; it is an artefact outside an implementer's control, so it is carried\n\
         # to **PR 12**, whose furniture work already bumps both PLATE_VERSIONs and\n\
         # regenerates every row — the change rides that bump at zero marginal cost.\n\
         # Read this table as \"what the code currently draws\", not as \"what was\n\
         # chosen\".\n\
         #\n\
         # plate      size  fixture                                      \
         blake3(png)\n"
    )
}

fn render_table(rows: &[Row]) -> String {
    let mut text = header();
    for row in rows {
        let _ = writeln!(text, "{}", row.line());
    }
    text
}

fn read_golden() -> Vec<String> {
    let path = golden_path();
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("reading {}: {error}\n{REGENERATE}", path.display()));
    text.lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .map(str::to_owned)
        .collect()
}

/// §11.3: every committed hash still describes what the plate renders.
#[test]
fn image_goldens_match() {
    let produced = rows();
    let golden = read_golden();
    let produced_lines: Vec<String> = produced.iter().map(Row::line).collect();
    if produced_lines != golden {
        let mut report = String::new();
        for (index, expected) in golden.iter().enumerate() {
            match produced_lines.get(index) {
                Some(actual) if actual == expected => {}
                Some(actual) => {
                    let _ = writeln!(report, "  -{expected}\n  +{actual}");
                }
                None => {
                    let _ = writeln!(report, "  -{expected}\n  +<missing>");
                }
            }
        }
        for extra in produced_lines.iter().skip(golden.len()) {
            let _ = writeln!(report, "  -<missing>\n  +{extra}");
        }
        panic!(
            "image goldens moved. A plate change is a PLATE_VERSION event and an analysis \
             change is an ANALYSIS_VERSION one (§2.5, §11.9); {REGENERATE}\n{report}"
        );
    }
}

/// §11.3's second half, stated as coverage rather than trusted: every fixture
/// and every registered plate is in the table, and the default size is too.
#[test]
fn the_table_covers_every_fixture_and_plate_at_both_sizes() {
    let golden = read_golden();
    let fixtures = all_fixtures();
    for plate in plates::all() {
        for fixture in &fixtures {
            let prefix = format!("{:<10} {:<5} {:<44} ", plate.id(), FAST_SIZE, fixture);
            assert!(
                golden.iter().any(|line| line.starts_with(&prefix)),
                "no 512² golden for {} on {fixture}; {REGENERATE}",
                plate.id()
            );
        }
        let prefix = format!(
            "{:<10} {:<5} {:<44} ",
            plate.id(),
            DEFAULT_SIZE,
            DEFAULT_SIZE_FIXTURE
        );
        assert!(
            golden.iter().any(|line| line.starts_with(&prefix)),
            "no 2048² default-size golden for {}; {REGENERATE}",
            plate.id()
        );
    }
    assert_eq!(
        golden.len(),
        plates::all().len() * (fixtures.len() + 1),
        "the table has rows nothing produces; {REGENERATE}"
    );
}

/// **The shipped binary writes the bytes this table records.**
///
/// Everything above calls the library directly, which pins the plate and the
/// encoder but *not* the path a user takes. Those diverged the moment
/// `render` started encoding through `png::encode_owned` (the owned,
/// demultiply-in-place form that halves peak RSS at §12.3's 8192² ceiling)
/// while this harness kept calling `png::encode`. The two are documented as
/// byte-identical and unit-tested as byte-identical; this is the end-to-end
/// half, so a golden can never again describe something no user receives.
///
/// One fixture is enough: the divergence would be in the encoder, which is
/// input-independent. Rendering all of them a second time through 29 process
/// spawns would buy nothing and cost a minute.
#[test]
fn the_binary_writes_what_the_golden_table_records() {
    let fixture = "elf/elf64-x86_64-dyn.elf";
    let directory = scratch("golden-cli");
    let sidecar = directory.join("normalized.json");
    let png = directory.join("cli.png");

    // The table normalizes `tool_version`, so the sidecar handed to the binary
    // has to carry the same token — otherwise the `tEXt` chunk differs and the
    // hashes cannot be compared at all.
    let path = fixtures_dir().join(fixture);
    let data = std::fs::read(&path).expect("a fixture");
    let mut features = analysis::analyze(&data, fixture).expect("it analyzes");
    features.tool_version = GOLDEN_TOOL_VERSION.to_owned();
    std::fs::write(&sidecar, features.to_canonical_json()).expect("scratch write");

    let status = Command::new(EXEVIZ)
        .args([
            "render",
            "--features",
            sidecar.to_str().expect("utf-8"),
            "--size",
            &FAST_SIZE.to_string(),
            "--out",
            png.to_str().expect("utf-8"),
        ])
        .status()
        .expect("running exeviz");
    assert!(status.success(), "render failed: {status}");

    let written = blake3::hash(&std::fs::read(&png).expect("written"))
        .to_hex()
        .to_string();
    let prefix = format!("{:<10} {:<5} {:<44} ", "tapestry", FAST_SIZE, fixture);
    let row = read_golden()
        .into_iter()
        .find(|line| line.starts_with(&prefix))
        .expect("a golden row for this fixture");
    assert!(
        row.ends_with(&written),
        "the binary wrote {written}, the table records\n  {row}\n{REGENERATE}"
    );
}

/// The normalization has to be doing something, or the goldens would churn on
/// every release with no version bump to justify it (§11.9).
#[test]
fn tool_version_normalization_is_not_a_no_op() {
    let path = fixtures_dir().join("elf/elf64-x86_64-dyn.elf");
    let data = std::fs::read(&path).expect("a fixture");
    let features = analysis::analyze(&data, "elf64-x86_64-dyn.elf").expect("it analyzes");
    assert_ne!(features.tool_version, GOLDEN_TOOL_VERSION);

    let plate = plates::default();
    let real = encode(plate, &features, FAST_SIZE);
    let mut normalized = features.clone();
    normalized.tool_version = GOLDEN_TOOL_VERSION.to_owned();
    assert_ne!(real, encode(plate, &normalized, FAST_SIZE));

    // …and it is the *only* difference: the versions §11.9's rule leans on stay
    // in the file.
    let chunks = png::text_chunks_of(&encode(plate, &normalized, FAST_SIZE)).expect("a PNG");
    let value = |key: &str| {
        chunks
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.clone())
    };
    assert_eq!(
        value("exeviz:tool_version").as_deref(),
        Some(GOLDEN_TOOL_VERSION)
    );
    assert_eq!(
        value("exeviz:analysis_version").as_deref(),
        Some(exeviz_core::features::ANALYSIS_VERSION.to_string().as_str())
    );
    assert_eq!(
        value("exeviz:normalization_version").as_deref(),
        Some(
            exeviz_core::features::NORMALIZATION_VERSION
                .to_string()
                .as_str()
        )
    );
}

/// Rewrite the committed table. Ignored by default; run deliberately, and only
/// alongside the version bump §11.9 requires.
#[test]
#[ignore = "regenerates committed goldens; run deliberately"]
fn regenerate() {
    let path = golden_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap_or_else(|error| {
            panic!("creating {}: {error}", parent.display());
        });
    }
    std::fs::write(&path, render_table(&rows()))
        .unwrap_or_else(|error| panic!("writing {}: {error}", path.display()));
    eprintln!("wrote {}", path.display());
}
