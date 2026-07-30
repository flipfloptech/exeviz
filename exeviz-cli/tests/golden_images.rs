//! The golden-image harness (design §11.3, §11.9) and the flatness gate
//! (§11.11) — **the shared test infrastructure the eleven plate PRs inherit.**
//!
//! # A golden is two artifacts, not one
//!
//! > a **pixel golden** — BLAKE3 of the *decoded* RGBA8 buffer, which answers
//! > "did the picture change"; a **provenance golden** — the ordered list of
//! > `tEXt` keys and values with `tool_version` normalised, which answers "did
//! > the stamping change".
//!
//! They fail separately and for different reasons, which is worth more than
//! one combined hash: a foundation change moves pixels, a schema bump moves
//! provenance, and a reviewer should not have to open a PNG to tell which
//! happened. The split is also what un-deadlocks §11.9's coupling rule —
//! `exeviz:features_format_version` is `tEXt` key 4, so a pure schema-shape
//! bump changes every *encoded* PNG and no pixel, which the old single hash
//! could not express.
//!
//! Encoder determinism — the property the old encoded-file hash also carried —
//! is covered by §11.4's cross-process harness, which byte-compares whole
//! encoded files across processes, locales and thread counts. That is a
//! stronger check than a committed hash because it runs on every fixture on
//! every triple. What *is* still checked here, once, is that the pixels a
//! golden records are the pixels a decoder gets back out of the file
//! (`the_decoded_buffer_is_what_the_pixel_golden_records`).
//!
//! # The three sets, and why they are split
//!
//! Twelve plates make the v1 policy — every fixture at 512² plus one 2048²,
//! per plate — cost more than it is worth, so §11.3 splits the set by *what a
//! golden is for*, keyed off [`Plate::cost`](exeviz_render::Plate::cost):
//!
//! | set | what | when |
//! |---|---|---|
//! | [`Set::Fast`] | every plate × four fixtures at 512², one of them the sparse fixture | every PR, every triple |
//! | [`Set::Full`] | every plate × the ten x86 fixtures at 512², plus one at 2048² | nightly and on every release tag |
//! | [`Set::Sweep`] | the **tapestry's own** sweep over the non-x86 and malformed fixtures | with the full set |
//!
//! The sweep is the tapestry's rather than the twelve-plate set's for a reason
//! that falls out of §7.1 rather than out of convenience: those inputs carry
//! no decodable code, so the six `Tier::Code` plates decline them and there is
//! no golden to cut. It is cheap, and the tapestry is the plate most likely to
//! expose a schema change.
//!
//! # The flatness gate rides along
//!
//! §11.11's `(M, F)` pair is measured from the **fast set's own 512² renders**
//! — the same pixmaps the pixel goldens are cut from, so the gate costs no
//! extra rendering — and frozen in `tests/golden/flatness.txt`. It is a
//! per-plate regression test with frozen values, **not a quality bar**; see
//! [`exeviz_render::flatness`] for four paragraphs on why no bar exists.
//!
//! # Regenerating
//!
//! Only alongside the version bump §11.9 requires:
//!
//! ```text
//! cargo test -p exeviz-cli --test golden_images -- --ignored regenerate
//! ```
//!
//! That regenerates all three sets, the provenance table and the flatness
//! freeze in one pass, and it is the *only* way any of them changes.

mod support;

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::Command;

use exeviz_core::analysis;
use exeviz_core::features::Features;
use exeviz_render::flatness::{self, Flatness};
use exeviz_render::plate::RenderOpts;
use exeviz_render::plates::{self, PlateRef};
use exeviz_render::png::{self, PngMetadata};
use support::{fixtures_dir, scratch, EXEVIZ, GOLDEN_TOOL_VERSION};

const REGENERATE: &str = "regenerate with: cargo test -p exeviz-cli --test golden_images \
                          -- --ignored regenerate";

/// §11.3's fast size: every plate, every fast-set fixture.
const FAST_SIZE: u32 = 512;

/// §11.3's default-size golden: one fixture per plate, at what users run.
const DEFAULT_SIZE: u32 = 2_048;

/// §11.3's fast set — four fixtures, every plate, every PR, every triple.
///
/// The sparse fixture is here for two reasons at once: it is the flatness
/// gate's primary input and it is the only fixture in the population regime
/// §7.2.3 is about (§11.1).
const FAST_FIXTURES: [&str; 4] = [
    "elf/elf64-x86_64-dyn.elf",
    "elf/elf64-x86_64-codegen.elf",
    "elf/elf64-x86_64-sparse.elf",
    "pe/pe64-x86_64.exe",
];

/// The rest of §11.3's full set: the remaining x86 fixtures every plate can
/// render.
const FULL_FIXTURES: [&str; 6] = [
    "elf/elf64-x86_64-so.elf",
    "elf/elf64-x86_64-so-noentry.elf",
    "elf/elf64-x86_64-static-stripped.elf",
    "elf/elf64-x86_64-pie-unstripped.elf",
    "elf/elf32-i386-dyn.elf",
    "pe/pe32-i386.dll",
];

/// The fixture that carries the 2048² row.
///
/// The richest one in the corpus: real control flow, every §14.2 opcode lane,
/// symbols, imports and a string pool.
const DEFAULT_SIZE_FIXTURE: &str = "elf/elf64-x86_64-pie-unstripped.elf";

/// §11.3's tapestry-only sweep: the inputs the `Tier::Code` plates decline.
const SWEEP_FIXTURES: [&str; 19] = [
    "elf/elf64-aarch64-dyn.elf",
    "elf/elf64be-ppc64-exec.elf",
    "elf/elf64-x86_64-codegen-rebased.elf",
    "elf/elf64-x86_64-codegen-relinked.elf",
    "pe/pe64-x86_64-packed.exe",
    "malformed/elf32-absurd-shnum.elf",
    "malformed/elf64-bad-shstrndx.elf",
    "malformed/elf64-header-truncated.elf",
    "malformed/elf64-huge-sizes.elf",
    "malformed/elf64-overlapping-sections.elf",
    "malformed/elf64-section-past-eof.elf",
    "malformed/elf64-truncated-imports.elf",
    "malformed/elf64-truncated-shdr.elf",
    "malformed/elf64-zero-vsize.elf",
    "malformed/empty.bin",
    "malformed/not-a-container.bin",
    "malformed/pe64-bad-datadirs.exe",
    "malformed/pe64-huge-sizes.exe",
    "malformed/pe64-overlapping-sections.exe",
];

/// Which set a row belongs to (§11.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Set {
    /// Every PR, every triple.
    Fast,
    /// Nightly and on every release tag.
    Full,
    /// The tapestry's own sweep, with the full set.
    Sweep,
}

impl Set {
    fn name(self) -> &'static str {
        match self {
            Set::Fast => "fast",
            Set::Full => "full",
            Set::Sweep => "sweep",
        }
    }
}

/// One row of the pixel-golden table.
#[derive(Debug, PartialEq, Eq)]
struct PixelRow {
    plate: &'static str,
    set: Set,
    size: u32,
    fixture: String,
    /// BLAKE3 of the decoded RGBA8 buffer, or `error` for a fixture §9.1
    /// refuses to analyze.
    outcome: String,
}

impl PixelRow {
    fn line(&self) -> String {
        format!(
            "{:<12} {:<6} {:<5} {:<44} {}",
            self.plate,
            self.set.name(),
            self.size,
            self.fixture,
            self.outcome
        )
    }
}

/// One row of the provenance table: a plate's `tEXt` chunks at one size.
#[derive(Debug, PartialEq, Eq)]
struct ProvenanceRow {
    plate: &'static str,
    size: u32,
    fixture: String,
    chunks: Vec<(String, String)>,
}

impl ProvenanceRow {
    /// `plate size fixture key=value;key=value;…` — readable, diffable, and
    /// one line, so a reviewer sees *which stamp* moved.
    fn line(&self) -> String {
        let joined: Vec<String> = self
            .chunks
            .iter()
            .map(|(key, value)| format!("{key}={value}"))
            .collect();
        format!(
            "{:<12} {:<5} {:<44} {}",
            self.plate,
            self.size,
            self.fixture,
            joined.join(";")
        )
    }
}

/// One row of §11.11's frozen flatness table.
#[derive(Debug, PartialEq)]
struct FlatnessRow {
    plate: &'static str,
    fixture: String,
    measured: Flatness,
}

impl FlatnessRow {
    fn line(&self) -> String {
        format!(
            "{:<12} {:<44} {:>8.3} {:>7.2} {:>6}",
            self.plate,
            self.fixture,
            self.measured.median_sigma,
            self.measured.flat_percent,
            self.measured.blocks
        )
    }
}

/// §11.11.4's tolerances. Both directions of large movement are reported;
/// only the flattening direction fails.
const MEDIAN_DROP_TOLERANCE: f64 = 0.25;

/// §11.11.4: `F` may not rise by more than ten absolute points.
const FLAT_RISE_TOLERANCE: f64 = 10.0;

/// One render, kept once and asked three questions.
struct Render {
    pixels: Option<String>,
    chunks: Vec<(String, String)>,
    flatness: Option<Flatness>,
}

/// Render one fixture with one plate, and take all three measurements from the
/// one pixmap.
///
/// A fixture analysis refuses (§9.1: not a container, empty) has no `Features`
/// and therefore no image; the row records `error` so that a fixture becoming
/// renderable — or ceasing to be — moves a golden instead of silently changing
/// what the sweep covers.
fn render(plate: PlateRef, fixture: &str, size: u32) -> Render {
    let path = fixtures_dir().join(fixture);
    let data = std::fs::read(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
    let Ok(mut features) = analysis::analyze(&data, fixture) else {
        return Render {
            pixels: None,
            chunks: Vec::new(),
            flatness: None,
        };
    };
    features.tool_version = GOLDEN_TOOL_VERSION.to_owned();

    let opts = RenderOpts::new(size, true);
    let pixmap = plate
        .render(&features, &opts)
        .unwrap_or_else(|error| panic!("{}: {error}", plate.id()));
    let measured = flatness::measure_plate(&pixmap, opts, plate.furniture_mode());
    let metadata = PngMetadata::new(&features, plate);
    let encoded =
        png::encode(&pixmap, &metadata).unwrap_or_else(|error| panic!("{}: {error}", plate.id()));
    let chunks = png::text_chunks_of(&encoded).expect("our own PNG parses");

    Render {
        pixels: Some(blake3::hash(&decode_rgba8(&encoded)).to_hex().to_string()),
        chunks,
        flatness: Some(measured),
    }
}

/// The **decoded** RGBA8 buffer §11.3 hashes.
///
/// Decoded rather than taken from the pixmap on purpose: the golden is a
/// promise about the picture a consumer receives, and going through the
/// decoder is what makes it one.
fn decode_rgba8(encoded: &[u8]) -> Vec<u8> {
    png::decode_rgba8(encoded)
        .expect("our own PNG decodes as 8-bit RGBA")
        .2
}

/// The plan, optionally restricted to one set (§11.3).
fn plan_for(only: Option<Set>) -> Vec<(PlateRef, Set, u32, String)> {
    plan()
        .into_iter()
        .filter(|(_, set, _, _)| only.is_none_or(|wanted| *set == wanted))
        .collect()
}

/// Every (plate, set, size, fixture) the tables cover, in file order.
fn plan() -> Vec<(PlateRef, Set, u32, String)> {
    let mut rows = Vec::new();
    for plate in plates::all() {
        for fixture in FAST_FIXTURES {
            rows.push((*plate, Set::Fast, FAST_SIZE, fixture.to_owned()));
        }
        for fixture in FULL_FIXTURES {
            rows.push((*plate, Set::Full, FAST_SIZE, fixture.to_owned()));
        }
        rows.push((
            *plate,
            Set::Full,
            DEFAULT_SIZE,
            DEFAULT_SIZE_FIXTURE.to_owned(),
        ));
    }
    // The sweep is the registry head's alone (§11.3).
    let tapestry = plates::default();
    for fixture in SWEEP_FIXTURES {
        rows.push((tapestry, Set::Sweep, FAST_SIZE, fixture.to_owned()));
    }
    rows
}

/// The three tables, for one set of rows.
type Tables = (Vec<PixelRow>, Vec<ProvenanceRow>, Vec<FlatnessRow>);

/// The **fast** set's tables, rendered once per test binary.
///
/// Two things are going on here and both are §11.3's budget, which this PR
/// owns enforcing.
///
/// *Once*, because four tests read these tables and each would otherwise
/// re-render the plan: at one plate that is a rounding error, at twelve it is
/// four times the stated 48 renders per triple. `OnceLock` rather than a
/// mutex, because the tests are parallel threads of one process and the value
/// is immutable after the first write.
///
/// *Fast only*, because the alternative — one shared table for every test —
/// would make the leg that runs on every PR pay for the full set and the
/// 2048² rows, which is exactly the cost §11.3 split the sets to avoid.
fn fast_tables() -> &'static Tables {
    static TABLES: std::sync::OnceLock<Tables> = std::sync::OnceLock::new();
    TABLES.get_or_init(|| measure(&plan_for(Some(Set::Fast))))
}

/// Every table, over the whole plan — the nightly leg and the regeneration.
fn full_tables() -> &'static Tables {
    static TABLES: std::sync::OnceLock<Tables> = std::sync::OnceLock::new();
    TABLES.get_or_init(|| measure(&plan_for(None)))
}

/// Render a plan, once.
fn measure(plan: &[(PlateRef, Set, u32, String)]) -> Tables {
    let mut pixels = Vec::new();
    let mut provenance = Vec::new();
    let mut flat = Vec::new();
    // One provenance row per plate per size (§11.3), taken from the first
    // fixture that produced an image at that size — the stamps are the same
    // shape for every input, and a row per fixture would be 132 near-identical
    // lines nobody reads.
    let mut provenance_seen: Vec<(&str, u32)> = Vec::new();

    for (plate, set, size, fixture) in plan {
        let (plate, set, size, fixture) = (*plate, *set, *size, fixture.clone());
        let rendered = render(plate, &fixture, size);
        pixels.push(PixelRow {
            plate: plate.id(),
            set,
            size,
            fixture: fixture.clone(),
            outcome: rendered
                .pixels
                .clone()
                .unwrap_or_else(|| "error".to_owned()),
        });
        if rendered.pixels.is_some() && !provenance_seen.contains(&(plate.id(), size)) {
            provenance_seen.push((plate.id(), size));
            provenance.push(ProvenanceRow {
                plate: plate.id(),
                size,
                fixture: fixture.clone(),
                chunks: rendered.chunks,
            });
        }
        if set == Set::Fast {
            if let Some(measured) = rendered.flatness {
                flat.push(FlatnessRow {
                    plate: plate.id(),
                    fixture,
                    measured,
                });
            }
        }
    }
    (pixels, provenance, flat)
}

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name)
}

fn read_golden(name: &str) -> Vec<String> {
    let path = golden_path(name);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("reading {}: {error}\n{REGENERATE}", path.display()));
    text.lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
        .map(str::to_owned)
        .collect()
}

fn diff_report(expected: &[String], produced: &[String]) -> String {
    let mut report = String::new();
    for (index, want) in expected.iter().enumerate() {
        match produced.get(index) {
            Some(got) if got == want => {}
            Some(got) => {
                let _ = writeln!(report, "  -{want}\n  +{got}");
            }
            None => {
                let _ = writeln!(report, "  -{want}\n  +<missing>");
            }
        }
    }
    for extra in produced.iter().skip(expected.len()) {
        let _ = writeln!(report, "  -<missing>\n  +{extra}");
    }
    report
}

// ---------------------------------------------------------------------------
// The tests
// ---------------------------------------------------------------------------

/// §11.3's **fast set**: every plate × four fixtures at 512², every PR.
///
/// This is the row a plate author feels: it is the one that runs on their
/// branch, and §11.3's budget for it — 48 renders per triple at twelve plates
/// — is what `Plate::cost()` exists to protect.
#[test]
fn fast_pixel_goldens_match() {
    let (pixels, _, _) = fast_tables();
    let produced: Vec<String> = pixels
        .iter()
        .filter(|row| row.set == Set::Fast)
        .map(PixelRow::line)
        .collect();
    let golden: Vec<String> = read_golden("pixels.txt")
        .into_iter()
        .filter(|line| line.split_whitespace().nth(1) == Some("fast"))
        .collect();
    assert!(!golden.is_empty(), "the fast set cannot be empty");
    assert_eq!(
        produced,
        golden,
        "fast pixel goldens moved. A plate change is a PLATE_VERSION event, a shared-code \
         change is a FOUNDATION_VERSION one, and an analysis change is an ANALYSIS_VERSION one \
         (§2.5, §11.9); {REGENERATE}\n{}",
        diff_report(&golden, &produced)
    );
}

/// §11.3's **full set and sweep**, plus the fast set again — the whole table.
///
/// Ignored by default: at twelve plates this is 132 renders plus the sweep,
/// about ten minutes of wall clock (§11.3), and it belongs on the nightly leg
/// and on the head commit of any PR that bumps `FOUNDATION_VERSION` or
/// `ANALYSIS_VERSION`. Today it is one plate and takes seconds, and it is
/// still ignored, because the *policy* is what this test encodes.
#[test]
#[ignore = "§11.3's full set: nightly, on release tags, and on any FOUNDATION_VERSION bump"]
fn full_pixel_goldens_match() {
    let (pixels, provenance, _) = full_tables();
    let produced: Vec<String> = pixels.iter().map(PixelRow::line).collect();
    let golden = read_golden("pixels.txt");
    assert_eq!(
        produced,
        golden,
        "pixel goldens moved; {REGENERATE}\n{}",
        diff_report(&golden, &produced)
    );
    // …and the provenance rows the fast leg cannot reach, which is the 2048²
    // half: encoder behaviour and cap interactions both differ with scale.
    let produced: Vec<String> = provenance.iter().map(ProvenanceRow::line).collect();
    let golden = read_golden("provenance.txt");
    assert_eq!(
        produced,
        golden,
        "provenance goldens moved; {REGENERATE}\n{}",
        diff_report(&golden, &produced)
    );
}

/// §11.3's provenance goldens: the ordered `tEXt` keys and values.
///
/// Cheap — it re-renders, but the stamps are what it reads — and it is the
/// half that answers "did the *stamping* change", which under §11.9 may move
/// alongside **any** stamped constant, `FEATURES_FORMAT_VERSION` included.
#[test]
fn provenance_goldens_match() {
    let (_, provenance, _) = fast_tables();
    let produced: Vec<String> = provenance.iter().map(ProvenanceRow::line).collect();
    // The fast leg renders no 2048² row, so it checks the 512² half and the
    // full leg checks the rest — the same split, for the same reason.
    let golden: Vec<String> = read_golden("provenance.txt")
        .into_iter()
        .filter(|line| line.split_whitespace().nth(1) == Some(&FAST_SIZE.to_string()))
        .collect();
    assert!(!golden.is_empty(), "no 512² provenance rows are committed");
    assert_eq!(
        produced,
        golden,
        "provenance goldens moved. Any stamped constant may move these — and a \
         FEATURES_FORMAT_VERSION bump must move them and **no** pixel golden (§11.9); \
         {REGENERATE}\n{}",
        diff_report(&golden, &produced)
    );
}

/// §11.11's gate: **only the flattening direction fails**.
///
/// > CI fails when a later run moves `M` down by more than 25% relative or
/// > moves `F` up by more than 10 absolute points against the frozen pair.
/// > Both directions of *large* movement are reported; only the flattening
/// > direction fails.
///
/// It is a per-plate regression test with frozen values, not a quality bar,
/// and there is deliberately **no cross-plate floor** — §11.11.3 measured six
/// statistics over twelve plates and a control and found none that separates
/// the rejected plate from the shipping ones.
#[test]
fn no_plate_got_flatter() {
    let (_, _, measured) = fast_tables();
    let frozen = read_golden("flatness.txt");
    let mut failures = String::new();
    let mut notes = String::new();

    for row in measured {
        let prefix = format!("{:<12} {:<44} ", row.plate, row.fixture);
        let Some(line) = frozen.iter().find(|line| line.starts_with(&prefix)) else {
            let _ = writeln!(
                failures,
                "  {} on {} has no frozen pair — a plate freezes its own at merge (§11.11.4)",
                row.plate, row.fixture
            );
            continue;
        };
        let fields: Vec<&str> = line.split_whitespace().collect();
        let (Some(median), Some(flat)) = (
            fields.get(2).and_then(|f| f.parse::<f64>().ok()),
            fields.get(3).and_then(|f| f.parse::<f64>().ok()),
        ) else {
            let _ = writeln!(failures, "  unparseable frozen row: {line}");
            continue;
        };

        if median == 0.0 {
            // A plate frozen at M = 0 cannot get *relatively* flatter, so half
            // the gate is inert for it and the F check is carrying the row
            // alone. Said out loud rather than hidden, because a silent
            // half-gate is worse than a loud one: the v1 tapestry at 512² on
            // the fixture corpus is exactly this case, and PR 13's rescue is
            // what moves it off zero (§11.11.2's 2048² reference is 10.16).
            let _ = writeln!(
                notes,
                "  {} on {}: frozen M is 0.000, so only the F check applies to this row",
                row.plate, row.fixture
            );
        }
        let median_delta = if median > 0.0 {
            (row.measured.median_sigma - median) / median
        } else {
            0.0
        };
        let flat_delta = row.measured.flat_percent - flat;
        if median_delta < -MEDIAN_DROP_TOLERANCE {
            let _ = writeln!(
                failures,
                "  {} on {}: M {median:.3} -> {:.3} ({:+.1}%), past the -25% tolerance",
                row.plate,
                row.fixture,
                row.measured.median_sigma,
                100.0 * median_delta
            );
        }
        if flat_delta > FLAT_RISE_TOLERANCE {
            let _ = writeln!(
                failures,
                "  {} on {}: F {flat:.2}% -> {:.2}% ({:+.2} points), past the +10 tolerance",
                row.plate, row.fixture, row.measured.flat_percent, flat_delta
            );
        }
        // The other direction is reported, never failed: a plate that got
        // *less* flat is not a defect, but a 25% jump is still something a
        // reviewer should have seen coming.
        if median_delta > MEDIAN_DROP_TOLERANCE || flat_delta < -FLAT_RISE_TOLERANCE {
            let _ = writeln!(
                notes,
                "  {} on {}: M {median:.3} -> {:.3}, F {flat:.2}% -> {:.2}% — a large move in \
                 the good direction",
                row.plate, row.fixture, row.measured.median_sigma, row.measured.flat_percent
            );
        }
    }

    if !notes.is_empty() {
        eprintln!("flatness moved substantially (not a failure):\n{notes}");
    }
    assert!(
        failures.is_empty(),
        "a plate got flatter (§11.11.4). Re-freezing is a version event — a PLATE_VERSION bump \
         re-freezes that plate's pairs and a FOUNDATION_VERSION bump may re-freeze all of them, \
         and the re-freeze diff is part of the review; {REGENERATE}\n{failures}"
    );
}

/// Coverage, stated rather than trusted: every plate is in every table, at
/// every size and set §11.3 names.
#[test]
fn the_tables_cover_every_plate_and_set() {
    let pixels = read_golden("pixels.txt");
    let provenance = read_golden("provenance.txt");
    let frozen = read_golden("flatness.txt");

    for plate in plates::all() {
        for fixture in FAST_FIXTURES {
            let prefix = format!(
                "{:<12} {:<6} {:<5} {:<44} ",
                plate.id(),
                "fast",
                FAST_SIZE,
                fixture
            );
            assert!(
                pixels.iter().any(|line| line.starts_with(&prefix)),
                "no fast pixel golden for {} on {fixture}; {REGENERATE}",
                plate.id()
            );
            let prefix = format!("{:<12} {:<44} ", plate.id(), fixture);
            assert!(
                frozen.iter().any(|line| line.starts_with(&prefix)),
                "no frozen flatness pair for {} on {fixture} (§11.11.4); {REGENERATE}",
                plate.id()
            );
        }
        for size in [FAST_SIZE, DEFAULT_SIZE] {
            let prefix = format!("{:<12} {:<5} ", plate.id(), size);
            assert!(
                provenance.iter().any(|line| line.starts_with(&prefix)),
                "no provenance golden for {} at {size}²; {REGENERATE}",
                plate.id()
            );
        }
    }

    // §11.3's own budget: 4 fixtures × 12 plates = 48 fast renders per triple.
    // PR 11 owns enforcing it, and "a plate that cannot make its fast-set
    // renders fit is a plate whose `cost()` is wrong".
    let fast = pixels
        .iter()
        .filter(|line| line.split_whitespace().nth(1) == Some("fast"))
        .count();
    assert_eq!(
        fast,
        plates::all().len() * FAST_FIXTURES.len(),
        "the fast set is not four fixtures per plate; {REGENERATE}"
    );
    assert!(
        fast <= 48,
        "{fast} fast renders is over §11.3's budget of 48"
    );

    // The sweep is the registry head's alone (§11.3).
    for line in &pixels {
        if line.split_whitespace().nth(1) == Some("sweep") {
            assert!(
                line.starts_with(plates::default().id()),
                "the sweep belongs to the registry head: {line}"
            );
        }
    }
}

/// Every provenance row carries §7.4.4's keys, in §7.4.4's order.
///
/// The table above pins the *values*; this pins the *shape*, so a key that
/// moves position fails with a sentence rather than as 24 diff lines.
#[test]
fn provenance_rows_are_in_the_normative_key_order() {
    let (_, provenance, _) = fast_tables();
    assert!(!provenance.is_empty());
    for row in provenance {
        let keys: Vec<&str> = row.chunks.iter().map(|(key, _)| key.as_str()).collect();
        let expected: Vec<&str> = png::TEXT_KEYS[..png::TEXT_KEY_CAPS]
            .iter()
            .copied()
            .chain(
                keys.last()
                    .filter(|key| **key == "exeviz:caps")
                    .map(|_| "exeviz:caps"),
            )
            .collect();
        assert_eq!(keys, expected, "{} at {}²", row.plate, row.size);
        // The two stamps this PR added are in every row, and the two the
        // mandala owned are in none.
        assert!(keys.contains(&"exeviz:foundation_version"));
        assert!(keys.contains(&"exeviz:features_format_version"));
        assert!(!keys.contains(&"exeviz:chords_capped"));
        assert!(!keys.contains(&"exeviz:sections_merged"));
    }
}

/// The pixel golden is a promise about the picture a *consumer* receives, so
/// the buffer it hashes must be the one a decoder produces.
#[test]
fn the_decoded_buffer_is_what_the_pixel_golden_records() {
    let fixture = "elf/elf64-x86_64-dyn.elf";
    let path = fixtures_dir().join(fixture);
    let data = std::fs::read(&path).expect("a fixture");
    let mut features = analysis::analyze(&data, fixture).expect("it analyzes");
    features.tool_version = GOLDEN_TOOL_VERSION.to_owned();
    let plate = plates::default();
    let opts = RenderOpts::new(FAST_SIZE, true);
    let pixmap = plate.render(&features, &opts).expect("it renders");
    let expected = pixmap.clone().take_demultiplied();
    let encoded = png::encode(&pixmap, &PngMetadata::new(&features, plate)).expect("it encodes");
    assert_eq!(
        decode_rgba8(&encoded),
        expected,
        "the decoded buffer is not the pixmap, so the pixel golden is hashing something else"
    );
}

/// **The shipped binary writes the pixels this table records.**
///
/// Everything above calls the library directly, which pins the plate and the
/// encoder but *not* the path a user takes. Those diverged once already, when
/// `render` started encoding through `png::encode_owned` while this harness
/// kept calling `png::encode`.
///
/// One fixture is enough: the divergence would be in the encoder, which is
/// input-independent.
#[test]
fn the_binary_writes_what_the_golden_table_records() {
    let fixture = "elf/elf64-x86_64-dyn.elf";
    let directory = scratch("golden-cli");
    let sidecar = directory.join("normalized.json");
    let png_path = directory.join("cli.png");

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
            png_path.to_str().expect("utf-8"),
        ])
        .status()
        .expect("running exeviz");
    assert!(status.success(), "render failed: {status}");

    let written = blake3::hash(&decode_rgba8(&std::fs::read(&png_path).expect("written")))
        .to_hex()
        .to_string();
    let prefix = format!(
        "{:<12} {:<6} {:<5} {:<44} ",
        "tapestry", "fast", FAST_SIZE, fixture
    );
    let row = read_golden("pixels.txt")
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
    let opts = RenderOpts::new(FAST_SIZE, true);
    let encode = |features: &Features| {
        let pixmap = plate.render(features, &opts).expect("it renders");
        png::encode(&pixmap, &PngMetadata::new(features, plate)).expect("it encodes")
    };
    let real = encode(&features);
    let mut normalized = features.clone();
    normalized.tool_version = GOLDEN_TOOL_VERSION.to_owned();
    let stamped = encode(&normalized);
    assert_ne!(real, stamped);
    // …and it moves the *provenance* only: the picture is the same, which is
    // the split working (§11.3).
    assert_eq!(decode_rgba8(&real), decode_rgba8(&stamped));

    // The versions §11.9's rule leans on stay in the file.
    let chunks = png::text_chunks_of(&stamped).expect("a PNG");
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
        value("exeviz:foundation_version").as_deref(),
        Some(exeviz_render::FOUNDATION_VERSION.to_string().as_str())
    );
}

// ---------------------------------------------------------------------------
// Regeneration
// ---------------------------------------------------------------------------

fn pixels_header() -> String {
    format!(
        "# exeviz pixel goldens (§11.3, §11.9)\n\
         #\n\
         # BLAKE3 of each render's **decoded RGBA8 buffer** — the picture, not the file.\n\
         # `tool_version` is normalized to {GOLDEN_TOOL_VERSION} before rendering, exactly as\n\
         # §11.2 normalizes it for feature goldens and for the same reason.\n\
         #\n\
         # One shared set for all three pinned triples (§10.9): these hashes are asserted\n\
         # on x86_64-gnu, aarch64-gnu and x86_64-musl, and a single-runner mismatch is a\n\
         # determinism bug to root-cause, never a per-triple overlay.\n\
         #\n\
         # `set` is §11.3's split: `fast` runs on every PR on every triple, `full` nightly\n\
         # and on release tags, `sweep` is the registry head's own pass over the inputs the\n\
         # Tier::Code plates decline.\n\
         #\n\
         # A row may move only alongside the owning plate's PLATE_VERSION bump, a\n\
         # FOUNDATION_VERSION bump, or an upstream ANALYSIS_VERSION / NORMALIZATION_VERSION\n\
         # bump (§11.9; scripts/golden-version-rule.sh). A FEATURES_FORMAT_VERSION-only bump\n\
         # must move **no** row here and every row of provenance.txt.\n\
         #\n\
         # NOT A PALETTE FREEZE. The anchors these hashes were cut from are PR 9's\n\
         # placeholders: Resolved Question 2's print proof is still open, and §7.2.5 now\n\
         # makes palette per plate anyway. Read this table as \"what the code currently\n\
         # draws\", not as \"what was chosen\".\n\
         #\n\
         # plate        set    size  fixture                                      \
         blake3(rgba8)\n"
    )
}

fn provenance_header() -> String {
    format!(
        "# exeviz provenance goldens (§11.3, §11.9)\n\
         #\n\
         # The ordered `tEXt` keys and values of §7.4.4, one row per plate per size, with\n\
         # `tool_version` normalized to {GOLDEN_TOOL_VERSION}.\n\
         #\n\
         # This is the half that answers \"did the stamping change\". It may move alongside\n\
         # **any** stamped constant, FEATURES_FORMAT_VERSION included — which is the row\n\
         # that deadlocked the coupling rule before the golden was split (§11.9).\n\
         #\n\
         # plate        size  fixture                                      chunks\n"
    )
}

fn flatness_header() -> String {
    "# exeviz flatness freeze (§11.11)\n\
     #\n\
     # `M` = median over blocks of the block's population σ of luminance;\n\
     # `F` = percentage of blocks with σ < 4. Luminance is Rec.709 on 0–255 sRGB codes\n\
     # with no linearisation, the region is the plate's own content rectangle for its\n\
     # FurnitureMode, and the block edge is max(4, round(16 × size/2048)) — 4 px here,\n\
     # since these are the fast set's 512² renders (§11.11.1).\n\
     #\n\
     # **This is a per-plate regression test, not a quality bar.** CI fails when M drops\n\
     # by more than 25% relative or F rises by more than 10 absolute points against the\n\
     # frozen pair; the other direction is reported and never failed. There is no\n\
     # cross-plate floor and no plate is exempt: six statistics were measured over twelve\n\
     # plates and a control, and under every one of them the minimum across the shipping\n\
     # plates sits below the minimum across the plate that was rejected (§11.11.3).\n\
     #\n\
     # Re-freezing is a version event (§11.11.4): a PLATE_VERSION bump re-freezes that\n\
     # plate's pairs, a FOUNDATION_VERSION bump may re-freeze all of them, and the\n\
     # re-freeze diff is part of the review.\n\
     #\n\
     # §11.11.2's 2048² prototype measurements are the reference these should be\n\
     # recognisably close to — for the tapestry, M 10.16 / F 6.7 on `ls`. These rows are\n\
     # 512² renders of the fixture corpus, which is a different and much smaller subject,\n\
     # so they are not the same numbers and are not meant to be.\n\
     #\n\
     # plate        fixture                                             M       F%  blocks\n"
        .to_owned()
}

/// Rewrite all three committed tables. Ignored by default; run deliberately,
/// and only alongside the version bump §11.9 requires.
#[test]
#[ignore = "regenerates committed goldens; run deliberately"]
fn regenerate() {
    let (pixels, provenance, flat) = full_tables();
    let directory = golden_path("");
    std::fs::create_dir_all(&directory)
        .unwrap_or_else(|error| panic!("creating {}: {error}", directory.display()));

    let mut text = pixels_header();
    for row in pixels {
        let _ = writeln!(text, "{}", row.line());
    }
    write(&golden_path("pixels.txt"), &text);

    let mut text = provenance_header();
    for row in provenance {
        let _ = writeln!(text, "{}", row.line());
    }
    write(&golden_path("provenance.txt"), &text);

    let mut text = flatness_header();
    for row in flat {
        let _ = writeln!(text, "{}", row.line());
    }
    write(&golden_path("flatness.txt"), &text);
}

fn write(path: &PathBuf, text: &str) {
    std::fs::write(path, text)
        .unwrap_or_else(|error| panic!("writing {}: {error}", path.display()));
    eprintln!("wrote {}", path.display());
}
