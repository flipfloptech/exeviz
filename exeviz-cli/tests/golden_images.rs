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
use support::{
    fixtures_dir, scratch, CAP_SIZE_WITNESSES, EXEVIZ, FAST_FIXTURES, GOLDEN_TOOL_VERSION,
};

const REGENERATE: &str = "regenerate with: cargo test -p exeviz-cli --test golden_images \
                          -- --ignored regenerate";

/// §11.3's fast size: every plate, every fast-set fixture.
const FAST_SIZE: u32 = 512;

/// §11.3's default-size golden: one fixture per plate, at what users run.
const DEFAULT_SIZE: u32 = 2_048;

/// §11.3's stated ceiling on the fast set: **48 renders per triple**, which is
/// four fixtures × the twelve declared plates.
///
/// Asserted against [`plates::DECLARED_ORDER`] rather than against the
/// registry, so it binds on the branch that adds a fixture instead of on the
/// branch that registers the twelfth plate.
const FAST_SET_BUDGET: usize = 48;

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
    /// The frozen row, ending in the **`live`** column.
    ///
    /// `live` is derived from the two frozen numbers rather than measured, and
    /// it is committed anyway: it is the difference between a reviewer seeing
    /// "M 0.000 / F 96.48" and a reviewer seeing "…and therefore this row can
    /// never fail". The gate re-derives it and does not read the column, so a
    /// hand-edited value misleads nobody but its author.
    fn line(&self) -> String {
        // Formatted first, then parsed back, then judged — because the gate
        // reads the *committed text*, and the two must agree. They did not on
        // the first attempt: a perfectly flat region leaves a σ of ~5e-14 from
        // the two-pass variance, which prints as `0.000` (dead, says the gate)
        // but is `> 0.0` (live, said the writer). The column now says what the
        // gate will conclude, because it is computed from the same digits.
        let median = format!("{:.3}", self.measured.median_sigma);
        let flat = format!("{:.2}", self.measured.flat_percent);
        let live = Liveness::of(median.parse().unwrap_or(0.0), flat.parse().unwrap_or(100.0));
        format!(
            "{:<12} {:<44} {:>8} {:>7} {:>6}  {}",
            self.plate,
            self.fixture,
            median,
            flat,
            self.measured.blocks,
            live.token()
        )
    }
}

/// §11.11.4's tolerances. Both directions of large movement are reported;
/// only the flattening direction fails.
const MEDIAN_DROP_TOLERANCE: f64 = 0.25;

/// §11.11.4: `F` may not rise by more than ten absolute points.
const FLAT_RISE_TOLERANCE: f64 = 10.0;

/// Which half of the gate a frozen pair can **actually fire**.
///
/// Both halves of §11.11.4's rule have a saturation point, and both matter:
///
/// * `M` is a relative drop, so a row frozen at `M = 0.000` can never move
///   *down* by 25% — there is nothing below zero to reach.
/// * `F` is a percentage of blocks and is bounded above by 100, so a row
///   frozen at `F ≥ 90` can never rise by 10 absolute points **under any
///   render whatsoever**, a blank canvas included.
///
/// **This is arithmetic liveness, not liveness against a render**, and the
/// distinction is load-bearing: a row can be arithmetically live and still be
/// unreachable by any picture the plate can draw. PR 17 is the worked example
/// — three of specimen's four rows are satisfied by a blank sheet of its own
/// paper — and §11.11.5's per-plate blank-ground control is the check for the
/// second question. Only a plate can render its own ground, which is why the
/// ground is a required method on the plate
/// ([`Plate::ground`](exeviz_render::Plate)) rather than something this module
/// could compute; what this module does with it is walk the registry and ask
/// every plate ([`every_plate_is_distinguished_from_its_own_ground`]).
///
/// A row where neither half can fire is exempt from the regression check in
/// fact, which §11.11.4 item 4 says no plate may be. The gate cannot fix that
/// by inventing a floor on `M` — §11.11.3 is four pages of measurement saying
/// no absolute bar exists, and that finding stands — so it does the two things
/// it legitimately can: it **reports every dead half by name**, and it refuses
/// to let a *plate* end up with no live row at all
/// ([`no_plate_got_flatter`]'s final assertion).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Liveness {
    /// Can the 25%-relative-drop check on `M` ever fire for this row?
    median: bool,
    /// Can the +10-absolute-point check on `F` ever fire for this row?
    flat: bool,
}

impl Liveness {
    /// The liveness of a frozen `(M, F)` pair.
    fn of(median: f64, flat: f64) -> Self {
        Liveness {
            // A drop below zero is unreachable, so a zero freeze is inert.
            median: median > 0.0,
            // `flat + 10 == 100` is inert too: the check is `delta > 10`, and
            // 100 is the most `F` can ever be.
            flat: flat + FLAT_RISE_TOLERANCE < 100.0,
        }
    }

    /// Can this row fail at all?
    fn live(self) -> bool {
        self.median || self.flat
    }

    /// The `live` column of the freeze table: which halves are armed.
    fn token(self) -> &'static str {
        match (self.median, self.flat) {
            (true, true) => "MF",
            (true, false) => "M",
            (false, true) => "F",
            (false, false) => "none",
        }
    }
}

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
    let Some(features) = features_of(fixture) else {
        return Render {
            pixels: None,
            chunks: Vec::new(),
            flatness: None,
        };
    };

    let opts = RenderOpts::new(size, true);
    let rendered = plate
        .render(&features, &opts)
        .unwrap_or_else(|error| panic!("{}: {error}", plate.id()));
    let pixmap = rendered.pixmap;
    let measured = flatness::measure_plate(&pixmap, opts, plate.furniture_mode());
    // The provenance golden records what the *plate* said about its §12.3
    // caps (§7.4.4): a row that grows an `exeviz:caps` key is a cap that
    // started binding on a committed fixture, which is a golden movement and
    // not a silent one.
    let metadata = PngMetadata::new(&features, plate, &rendered.caps);
    let encoded =
        png::encode(&pixmap, &metadata).unwrap_or_else(|error| panic!("{}: {error}", plate.id()));
    let chunks = png::text_chunks_of(&encoded).expect("our own PNG parses");

    Render {
        pixels: Some(blake3::hash(&decode_rgba8(&encoded)).to_hex().to_string()),
        chunks,
        flatness: Some(measured),
    }
}

/// One fixture's `Features`, with `tool_version` normalised the way every
/// golden row's render normalises it — `None` when the analysis refuses the
/// input (§9.1).
///
/// One function rather than two copies, because the blank-ground control
/// (§11.11.5) must measure the plate under *exactly* the conditions the frozen
/// pair was measured under: same fixture, same normalisation, same size.
fn features_of(fixture: &str) -> Option<Features> {
    let path = fixtures_dir().join(fixture);
    let data = std::fs::read(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
    let mut features = analysis::analyze(&data, fixture).ok()?;
    features.tool_version = GOLDEN_TOOL_VERSION.to_owned();
    Some(features)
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
        // §12.3's size witnesses: the same fixture at the other size, so both
        // answers are committed rather than one and an inference.
        for (id, fixture) in CAP_SIZE_WITNESSES {
            if plate.id() == id && fixture != DEFAULT_SIZE_FIXTURE {
                rows.push((*plate, Set::Full, DEFAULT_SIZE, fixture.to_owned()));
            }
        }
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
    // …**plus one per distinct `exeviz:caps` value a plate produces**, which is
    // the half §12.3 added and the table could not previously express. A cap
    // that starts binding on a committed fixture must move a golden; with only
    // the first-fixture rule it moves one *only if it binds on that fixture*,
    // so a plate could gain a whole cap silently. Keyed on the value rather
    // than on the fixture, so the table grows by one line per distinct answer
    // and not by one per input.
    let mut caps_seen: Vec<(&str, String)> = Vec::new();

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
        if rendered.pixels.is_some() {
            let caps = rendered
                .chunks
                .iter()
                .find(|(key, _)| key == "exeviz:caps")
                .map_or_else(String::new, |(_, value)| value.clone());
            let first_at_size = !provenance_seen.contains(&(plate.id(), size));
            let new_report = !caps_seen.contains(&(plate.id(), caps.clone()));
            let witness = CAP_SIZE_WITNESSES
                .iter()
                .any(|(id, name)| *id == plate.id() && *name == fixture);
            if first_at_size || new_report || witness {
                provenance_seen.push((plate.id(), size));
                caps_seen.push((plate.id(), caps));
                provenance.push(ProvenanceRow {
                    plate: plate.id(),
                    size,
                    fixture: fixture.clone(),
                    chunks: rendered.chunks,
                });
            }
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

/// The pixel table's stamp is evidence that the table was regenerated under
/// the constants it names (§11.3, §11.9 rule 4b).
///
/// §11.9's staleness rule wants an upstream bump to *show* its moved pixels,
/// and gives the reason: "any fingerprint movement reseeds every layer (§6.1),
/// so such a bump necessarily moves every one". That holds for a bump that
/// moves identity or moves a value a plate draws. It does not hold for an
/// **additive** analysis change — PR 12's `bytes.value_curve` is a field no
/// plate reads until PR 13, so `ANALYSIS_VERSION` 5 → 6 moved every feature
/// golden and, measurably, not one pixel. Without a stamp, "regenerated and
/// identical" and "never regenerated" are the same diff.
///
/// The stamp's first form recorded only the constants, and that was worse than
/// nothing: *this* test forced every author to hand-edit it on any bump, which
/// is exactly the edit the rule then accepted as evidence. The digest is the
/// repair — it covers the constants **and every row**, so:
///
/// * bumping the constants without regenerating leaves a digest that does not
///   match, and this test fails;
/// * editing a row by hand (to silence a pixel mismatch) invalidates it too,
///   which is a check the tree did not have at all;
/// * the honest path — run the regeneration — is now also the *only*
///   convenient one.
///
/// It is evidence rather than proof: the digest is computable by hand by
/// someone determined to lie. The premise itself is verified by the full-set
/// CI leg (`.github/workflows/ci.yml`), which renders every row on exactly the
/// bumps rule 4b can excuse.
#[test]
fn the_pixel_table_stamp_is_evidence_of_regeneration() {
    let path = golden_path("pixels.txt");
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("reading {}: {error}\n{REGENERATE}", path.display()));
    let stamp = Stamp::parse(&text).unwrap_or_else(|| {
        panic!("pixels.txt carries no parseable `# regenerated at …` stamp; {REGENERATE}")
    });
    let rows = read_golden("pixels.txt");
    let expected = Stamp::for_rows(&rows);

    assert_eq!(
        (stamp.analysis, stamp.normalization),
        (expected.analysis, expected.normalization),
        "pixels.txt was regenerated at analysis_version {} / normalization_version {}, and the \
         constants have moved since; {REGENERATE}",
        stamp.analysis,
        stamp.normalization
    );
    assert_eq!(
        stamp.rows,
        rows.len(),
        "the stamp counts {} rows and the table has {}; {REGENERATE}",
        stamp.rows,
        rows.len()
    );
    assert_eq!(
        stamp.digest, expected.digest,
        "the stamp's digest does not cover this table's rows and constants — the stamp or a row \
         was edited by hand rather than regenerated; {REGENERATE}"
    );
}

/// The stamp's digest actually binds what it claims to bind: change a
/// constant, change a row, or change the row count, and it moves.
///
/// Without this, "the digest covers the constants and every row" is a comment.
#[test]
fn the_stamp_digest_binds_every_row_and_both_constants() {
    let rows = read_golden("pixels.txt");
    let base = Stamp::for_rows(&rows);

    let mut edited = rows.clone();
    let last = edited.len() - 1;
    edited[last] = edited[last].replace(char::is_numeric, "0");
    assert_ne!(
        Stamp::for_rows(&edited).digest,
        base.digest,
        "editing a row must invalidate the stamp"
    );

    let mut dropped = rows.clone();
    dropped.pop();
    assert_ne!(
        Stamp::for_rows(&dropped).digest,
        base.digest,
        "dropping a row must invalidate the stamp"
    );

    let mut reordered = rows.clone();
    reordered.swap(0, 1);
    assert_ne!(
        Stamp::for_rows(&reordered).digest,
        base.digest,
        "reordering rows must invalidate the stamp"
    );

    // …and the constants, which is the half rule 4b leans on. The digest is
    // recomputed here with the version lines substituted, exactly as
    // `Stamp::for_rows` composes them.
    let preimage = |analysis: u32, normalization: u32| {
        let mut text = format!(
            "{STAMP_PREIMAGE}\nanalysis_version {analysis}\nnormalization_version \
             {normalization}\nrows {}\n",
            rows.len()
        );
        for row in &rows {
            text.push_str(row);
            text.push('\n');
        }
        blake3::hash(text.as_bytes()).to_hex().to_string()
    };
    assert_eq!(
        preimage(base.analysis, base.normalization),
        base.digest,
        "the preimage is what `Stamp::for_rows` hashes"
    );
    assert_ne!(
        preimage(base.analysis + 1, base.normalization),
        base.digest,
        "bumping ANALYSIS_VERSION must invalidate the stamp"
    );
    assert_ne!(
        preimage(base.analysis, base.normalization + 1),
        base.digest,
        "bumping NORMALIZATION_VERSION must invalidate the stamp"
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
    let mut liveness: Vec<(&str, String, Liveness)> = Vec::new();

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

        // Both saturation conditions, named, every run. An earlier version of
        // this gate reported only the first, which understated the problem:
        // the two are symmetric, and on this plate's own freeze *two of four
        // rows* are dead on both halves — a blank canvas passes them.
        let live = Liveness::of(median, flat);
        liveness.push((row.plate, row.fixture.clone(), live));
        if !live.median {
            let _ = writeln!(
                notes,
                "  {} on {}: frozen M is {median:.3}, so the -25% check cannot fire on this row",
                row.plate, row.fixture
            );
        }
        if !live.flat {
            let _ = writeln!(
                notes,
                "  {} on {}: frozen F is {flat:.2}%, so the +10-point check cannot fire on this \
                 row — F is capped at 100",
                row.plate, row.fixture
            );
        }
        if !live.live() {
            let _ = writeln!(
                notes,
                "  {} on {}: **this row cannot fail under any render** (M {median:.3}, \
                 F {flat:.2}%)",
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

    // The live surface, per plate, at a glance — so a reviewer of a re-freeze
    // sees how much grip the gate has before deciding whether the new pairs
    // are acceptable, rather than discovering it from a mutation months later.
    for plate in plates::all() {
        let rows: Vec<&(&str, String, Liveness)> = liveness
            .iter()
            .filter(|(id, _, _)| *id == plate.id())
            .collect();
        if rows.is_empty() {
            continue;
        }
        let live = rows.iter().filter(|(_, _, l)| l.live()).count();
        // **Arithmetic** liveness, and the wording says so: this is `M > 0`
        // and `F + 10 < 100`, which is whether the *check* can fire, not
        // whether any render of the plate can make it fire. The two came apart
        // at PR 17 — specimen's four rows are all arithmetically live and only
        // one of them survives a blank sheet of the plate's own paper — and
        // §11.11.5's per-plate blank-ground control is what answers the second
        // question, and `every_plate_is_distinguished_from_its_own_ground`
        // puts it to every plate in the registry.
        eprintln!(
            "flatness: {} — {live} of {} frozen rows are arithmetically live ({}); \
             whether a render can reach them is §11.11.5's blank-ground control, per plate",
            plate.id(),
            rows.len(),
            rows.iter()
                .map(|(_, fixture, l)| format!("{fixture}={}", l.token()))
                .collect::<Vec<_>>()
                .join(", ")
        );

        // §11.11.4 item 4: "no plate is exempt from the regression check". A
        // plate every one of whose rows is inert **is** exempt, whatever the
        // table says, so that is the one thing this gate refuses outright.
        //
        // This is not a bar and does not constrain any measurement: it says
        // nothing about how flat a plate may be, only that at least one of its
        // frozen pairs must be able to notice a change. A plate that trips it
        // fixes it by re-freezing from a subject with room to move, not by
        // making a prettier picture.
        assert!(
            live > 0,
            "every frozen row for `{}` is inert — no render, blank canvas included, could \
             fail this plate's flatness gate, so it is exempt from a check §11.11.4 says no \
             plate is exempt from. Freeze at least one pair with M > 0 or F < {} (§11.11.1's \
             metric is fixed; the *subject* is the free variable — §11.11.2's 2048² reference \
             for the tapestry is M 10.16 / F 6.7, where both halves are live).",
            plate.id(),
            100.0 - FLAT_RISE_TOLERANCE
        );
    }

    if !notes.is_empty() {
        eprintln!("flatness notes (not failures):\n{notes}");
    }
    assert!(
        failures.is_empty(),
        "a plate got flatter (§11.11.4). Re-freezing is a version event — a PLATE_VERSION bump \
         re-freezes that plate's pairs and a FOUNDATION_VERSION bump may re-freeze all of them, \
         and the re-freeze diff is part of the review; {REGENERATE}\n{failures}"
    );
}

/// **§11.11.5's per-plate obligation, enumerated** — every registered plate
/// renders its own ground, and at least one of its frozen rows can tell the
/// ground from the drawing.
///
/// > at least one frozen row must be distinguished from the plate's own
/// > ground, and the control reports the verdict for every row so the ones
/// > that are not are visible.
///
/// # Why a test and not a sentence
///
/// The obligation was filed as prose, and PR 16's own rule — written after
/// §11.4's fourth leg shipped with no runner — says that **an obligation
/// recorded only in prose is an obligation that will be missed**. The sixth
/// plate is written after the sentence, by someone who has not read it. So the
/// obligation is enumerated twice over here:
///
/// * [`Plate::ground`](exeviz_render::Plate) is a **required** trait method
///   with no default, so a new plate does not compile until it answers. That
///   is the compiler doing the enumeration, and it is why there is no
///   `GROUNDS: &[(&str, fn(..))]` table beside this test — a second list is a
///   second place to forget a plate.
/// * this test walks [`plates::all`] and asks whether the answer is any good:
///   that the ground is **not** the plate's own render, and that the frozen
///   pairs distinguish the two under the gate's own rule (§11.11.4).
///
/// It also *is* §11.11.5's measurement: the five-plate table in the design
/// document is this test's own stderr, so the numbers there are reproducible
/// from the tree rather than from a mutation somebody threw away.
///
/// # What it does not claim
///
/// Distinguishing the ground is **liveness on the freeze, not regression
/// grip** — see §11.11.5. A row the ground trips is a row that notices the
/// drawing *disappearing*; it says nothing about noticing the drawing get
/// worse. Measured on the specimen by undrawing segments and reading the
/// `drawn` column below against the freeze: half the body lost is `F` +5.23
/// and passes, two thirds lost is +8.71 and passes, three quarters lost is
/// +11.07 and fails — on one row of four.
///
/// # Mutations
///
/// Both assertions were checked by mutation:
///
/// * pointing one plate's `ground` at its own `render` (`Specimen::ground` →
///   `render_tuned(features, opts, Tuning::SHIPPED)`) fails the identity
///   assertion: *"specimen on elf/elf64-x86_64-dyn.elf: `Plate::ground`
///   returned the plate's own render"*.
/// * hand-editing specimen's four frozen rows to the ground's own numbers —
///   the shape of a freeze taken from a plate that draws nothing — fails the
///   distinction assertion: *"specimen: none of 4 frozen rows is distinguished
///   from this plate's own ground"*.
///
/// The enumeration itself was checked the same way: deleting `fn ground` from
/// `impl Plate for Cartography` — a plate forgetting the obligation — does not
/// reach this test, because it does not build: *"error[E0046]: not all trait
/// items implemented, missing: `ground`"*.
#[test]
fn every_plate_is_distinguished_from_its_own_ground() {
    let frozen = read_golden("flatness.txt");
    let mut failures = String::new();
    let mut table = String::new();

    for plate in plates::all() {
        let mut distinguished = 0_usize;
        let mut swept = 0_usize;
        for fixture in FAST_FIXTURES {
            let Some(features) = features_of(fixture) else {
                continue;
            };
            // The frozen pair's own conditions: fast size, furniture on, the
            // plate's own content rectangle.
            let opts = RenderOpts::new(FAST_SIZE, true);
            let drawn = plate
                .render(&features, &opts)
                .unwrap_or_else(|error| panic!("{}: {error}", plate.id()));
            let bare = plate
                .ground(&features, &opts)
                .unwrap_or_else(|error| panic!("{} ground: {error}", plate.id()));
            // A control that is the thing it controls answers every question
            // with "no change", so this is checked before anything is measured.
            assert!(
                drawn.pixmap.data() != bare.pixmap.data(),
                "{} on {fixture}: `Plate::ground` returned the plate's own render — a control \
                 that is the thing it controls proves nothing (§11.11.5)",
                plate.id()
            );

            let prefix = format!("{:<12} {:<44} ", plate.id(), fixture);
            let line = frozen
                .iter()
                .find(|line| line.starts_with(&prefix))
                .unwrap_or_else(|| {
                    panic!(
                        "no frozen pair for {} on {fixture}; {REGENERATE}",
                        plate.id()
                    )
                });
            let fields: Vec<&str> = line.split_whitespace().collect();
            let (Some(frozen_m), Some(frozen_f)) = (
                fields.get(2).and_then(|f| f.parse::<f64>().ok()),
                fields.get(3).and_then(|f| f.parse::<f64>().ok()),
            ) else {
                panic!("unparseable frozen row: {line}");
            };

            // The drawn render is measured too, and printed. It is not what
            // the assertion turns on — the frozen pair is — but it is what
            // makes this test the instrument §11.11.5's regression-grip
            // figures are taken with: mutate the plate, run this, read the
            // `drawn` column against the frozen one.
            let inked = flatness::measure_plate(&drawn.pixmap, opts, plate.furniture_mode());
            let measured = flatness::measure_plate(&bare.pixmap, opts, plate.furniture_mode());
            // §11.11.4's rule, applied to the ground instead of to a later
            // render: would a sheet with nothing on it fail this plate's gate?
            let median_drop = if frozen_m > 0.0 {
                (frozen_m - measured.median_sigma) / frozen_m
            } else {
                0.0
            };
            let flat_rise = measured.flat_percent - frozen_f;
            let fires = median_drop > MEDIAN_DROP_TOLERANCE || flat_rise > FLAT_RISE_TOLERANCE;
            distinguished += usize::from(fires);
            swept += 1;
            let _ = writeln!(
                table,
                "  {:<12} {:<40} frozen {frozen_m:>7.3}/{frozen_f:>6.2}  drawn \
                 {:>7.3}/{:>6.2}  ground {:>7.3}/{:>6.2}  M {:+7.1}%  F {:+6.2}  {}",
                plate.id(),
                fixture,
                inked.median_sigma,
                inked.flat_percent,
                measured.median_sigma,
                measured.flat_percent,
                -100.0 * median_drop,
                flat_rise,
                if fires {
                    "DISTINGUISHED"
                } else {
                    "not distinguished"
                }
            );
        }
        assert_eq!(
            swept,
            FAST_FIXTURES.len(),
            "{} was measured on {swept} of {} fast fixtures",
            plate.id(),
            FAST_FIXTURES.len()
        );
        if distinguished == 0 {
            let _ = writeln!(
                failures,
                "  {}: none of {swept} frozen rows is distinguished from this plate's own \
                 ground",
                plate.id()
            );
        }
    }

    eprintln!("blank-ground control (§11.11.5), ground against frozen:\n{table}");
    assert!(
        failures.is_empty(),
        "a plate's freeze is a measurement of its own ground (§11.11.5): every frozen row is \
         satisfied by a sheet the plate draws nothing on, so no render of that plate — blank \
         paper included — can fail its flatness gate. Fix it by freezing at least one pair on \
         a subject with room to move, not by drawing a busier picture.\n{failures}"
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
    //
    // **Measured against the declared twelve, not the registered few**, which
    // is the whole point and which an earlier version of this assertion got
    // wrong: `registered × fixtures ≤ 48` is satisfied by *twelve* fixtures per
    // plate while only one plate exists, so the ceiling would first bind at the
    // twelfth plate — after all eleven Phase-B PRs had merged, and long after
    // the cheap moment to act. Computed from `DECLARED_ORDER`, adding a fifth
    // fast fixture fails here immediately, on the branch that added it.
    let planned = plates::DECLARED_ORDER.len() * FAST_FIXTURES.len();
    assert!(
        planned <= FAST_SET_BUDGET,
        "{} fast fixtures × {} declared plates is {planned} renders per triple, over \
         §11.3's budget of {FAST_SET_BUDGET}. A plate that cannot make its fast-set \
         renders fit is a plate whose `cost()` is wrong — and a fixture that cannot is a \
         fixture for the full set.",
        FAST_FIXTURES.len(),
        plates::DECLARED_ORDER.len()
    );

    // …and the committed table really is that shape for the plates that exist.
    let fast = pixels
        .iter()
        .filter(|line| line.split_whitespace().nth(1) == Some("fast"))
        .count();
    assert_eq!(
        fast,
        plates::all().len() * FAST_FIXTURES.len(),
        "the fast set is not {} fixtures per registered plate; {REGENERATE}",
        FAST_FIXTURES.len()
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

/// §12.3's size obligation, held mechanically: every declared witness has a
/// committed provenance row at **both** sizes, and the two rows disagree.
///
/// The second half is what makes the first worth having. A witness whose two
/// rows carry the same `exeviz:caps` is a witness to nothing — it would sit in
/// the list looking like evidence while proving that the answer does *not*
/// vary — so this fails on it, which is the mis-declaration a reviewer cannot
/// see by reading the list.
///
/// Mutation: commenting out the committed `orrery 2048 …-sparse.elf` row —
/// which is what the table would look like if the plan never rendered the
/// witness at that size — fails with `no provenance row for orrery on
/// elf/elf64-x86_64-sparse.elf at 2048²; regenerate with: …`. That is exactly
/// the missing row the design says the table cannot notice on its own.
///
/// Note what the mutation is *not*: dropping the witness rows from `plan()`
/// leaves this test green, because the committed table still has them. That is
/// correct and worth saying — this test reads the *committed* artifact, so the
/// defect it defends against is a missing row rather than a missing render,
/// and the two are separated by the regeneration step.
#[test]
fn every_cap_size_witness_is_committed_at_both_sizes_and_they_disagree() {
    let provenance = read_golden("provenance.txt");
    for (plate, fixture) in CAP_SIZE_WITNESSES {
        let mut reports = Vec::new();
        for size in [FAST_SIZE, DEFAULT_SIZE] {
            let prefix = format!("{plate:<12} {size:<5} {fixture:<44} ");
            let row = provenance
                .iter()
                .find(|line| line.starts_with(&prefix))
                .unwrap_or_else(|| {
                    panic!("no provenance row for {plate} on {fixture} at {size}²; {REGENERATE}")
                });
            let caps = row
                .split(';')
                .find_map(|field| field.strip_prefix("exeviz:caps="))
                .unwrap_or("")
                .to_owned();
            reports.push((size, caps));
        }
        assert_ne!(
            reports[0].1, reports[1].1,
            "{plate} on {fixture} reports `{}` at both {}² and {}², so it is not a size witness \
             and should not be declared one (§12.3)",
            reports[0].1, reports[0].0, reports[1].0
        );
    }
}

/// Every distinct `exeviz:caps` value a plate produces over the plan is
/// witnessed by a committed provenance row.
///
/// §12.3: "a cap that binds only at a size the golden set never renders is a
/// cap whose reporting is untested, and the golden diff will not say so."
/// This is the half of that the table *can* check: within the plan, a cap that
/// starts binding produces a value nothing has a row for, and the row is then
/// missing.
///
/// Mutation: commenting out the committed `orrery 512 …-sparse.elf` row fails
/// with `orrery produces exeviz:caps=orrery_stipple on
/// elf/elf64-x86_64-sparse.elf at 512² and no committed row carries it;
/// regenerate with: …`. As above, the mutation is on the committed table
/// rather than on `measure`, because this test re-renders the plan and
/// compares it against what is on disk.
#[test]
fn every_distinct_cap_report_has_a_provenance_row() {
    let (_, _, _) = fast_tables();
    let committed = read_golden("provenance.txt");
    let mut produced: Vec<(&str, u32, String, String)> = Vec::new();
    for (plate, _set, size, fixture) in plan_for(Some(Set::Fast)) {
        let rendered = render(plate, &fixture, size);
        if rendered.pixels.is_none() {
            continue;
        }
        let caps = rendered
            .chunks
            .iter()
            .find(|(key, _)| key == "exeviz:caps")
            .map_or_else(String::new, |(_, value)| value.clone());
        produced.push((plate.id(), size, fixture, caps));
    }
    for (plate, size, fixture, caps) in &produced {
        let needle = if caps.is_empty() {
            String::new()
        } else {
            format!("exeviz:caps={caps}")
        };
        let witnessed = committed.iter().any(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            fields.first() == Some(plate)
                && fields.get(1) == Some(&size.to_string().as_str())
                && (if needle.is_empty() {
                    !line.contains("exeviz:caps=")
                } else {
                    line.contains(&needle)
                })
        });
        assert!(
            witnessed,
            "{plate} produces exeviz:caps={caps} on {fixture} at {size}² and no committed row \
             carries it; {REGENERATE}"
        );
    }
    // …and the check is not vacuous: at least one plate really does report a
    // cap somewhere in the fast set, so the loop above has something to find.
    assert!(
        produced.iter().any(|(_, _, _, caps)| !caps.is_empty()),
        "no plate binds a cap on any fast-set fixture, so this test asserts nothing"
    );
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
    let rendered = plate.render(&features, &opts).expect("it renders");
    let expected = rendered.pixmap.clone().take_demultiplied();
    let encoded = png::encode(
        &rendered.pixmap,
        &PngMetadata::new(&features, plate, &rendered.caps),
    )
    .expect("it encodes");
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
        let rendered = plate.render(features, &opts).expect("it renders");
        png::encode(
            &rendered.pixmap,
            &PngMetadata::new(features, plate, &rendered.caps),
        )
        .expect("it encodes")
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

/// The stamp's preimage header — a domain separator, so the digest cannot be
/// confused with any other blake3 in the tree.
const STAMP_PREIMAGE: &str = "exeviz pixel golden stamp v1";

/// The stamp the pixel table carries: the constants it was regenerated under,
/// the number of rows, and a digest binding the two together.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Stamp {
    analysis: u32,
    normalization: u32,
    rows: usize,
    digest: String,
}

impl Stamp {
    /// The stamp for a set of rows under the current constants.
    ///
    /// The digest covers **the constants and every row**, which is the whole
    /// point: a stamp whose version numbers were edited by hand no longer
    /// matches its rows, and neither does a table whose rows were edited by
    /// hand to silence a mismatch. Producing a valid stamp for new constants
    /// means running the regeneration — which re-renders every row — rather
    /// than touching a comment line.
    ///
    /// It is *evidence*, not proof: a determined author could compute this
    /// digest without rendering anything. What makes the premise checkable is
    /// the CI leg that runs `full_pixel_goldens_match` on any upstream or
    /// foundation bump (§11.3, `.github/workflows/ci.yml`); the stamp's job is
    /// to stop the honest path from *requiring* a hand edit, which is what
    /// made the first version of this mechanism inert.
    fn for_rows(rows: &[String]) -> Self {
        let analysis = exeviz_core::features::ANALYSIS_VERSION;
        let normalization = exeviz_core::features::NORMALIZATION_VERSION;
        let mut hasher = blake3::Hasher::new();
        let mut preimage = format!(
            "{STAMP_PREIMAGE}\nanalysis_version {analysis}\nnormalization_version \
             {normalization}\nrows {}\n",
            rows.len()
        );
        for row in rows {
            preimage.push_str(row);
            preimage.push('\n');
        }
        hasher.update(preimage.as_bytes());
        Stamp {
            analysis,
            normalization,
            rows: rows.len(),
            digest: hasher.finalize().to_hex().to_string(),
        }
    }

    fn line(&self) -> String {
        format!(
            "# regenerated at analysis_version {} normalization_version {} rows {} digest {}",
            self.analysis, self.normalization, self.rows, self.digest
        )
    }

    /// The stamp a committed table carries.
    ///
    /// `None` when the table has no stamp or the line does not parse — both of
    /// which read as "not regenerated", which is the safe answer.
    fn parse(text: &str) -> Option<Self> {
        let line = text
            .lines()
            .find(|line| line.starts_with("# regenerated at analysis_version"))?;
        let fields: Vec<&str> = line.split_whitespace().collect();
        // # regenerated at analysis_version N normalization_version M rows R digest D
        // 0 1           2  3                4 5                     6 7    8 9      10
        if fields.len() != 11 || fields[5] != "normalization_version" || fields[7] != "rows" {
            return None;
        }
        Some(Stamp {
            analysis: fields[4].parse().ok()?,
            normalization: fields[6].parse().ok()?,
            rows: fields[8].parse().ok()?,
            digest: fields[10].to_owned(),
        })
    }
}

fn pixels_header(stamp: &Stamp) -> String {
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
         # THE STAMP. §11.9's staleness rule asks an upstream bump to show its moved\n\
         # pixels, on the stated ground that \"any fingerprint movement reseeds every\n\
         # layer\" — true of a bump that moves identity, false of an *additive* one. PR 12\n\
         # is the first: `bytes.value_curve` is a field no plate reads until PR 13, so\n\
         # every hash here was re-cut and every one came back identical. The stamp records\n\
         # the constants the table was regenerated under **and a digest over those\n\
         # constants and every row below**, so it cannot be moved to a new version by\n\
         # editing this line, and a row cannot be edited without invalidating it. It is\n\
         # written only by `--ignored regenerate`, checked by\n\
         # `the_pixel_table_stamp_is_evidence_of_regeneration` on every PR, and read by\n\
         # scripts/golden-version-rule.sh (rule 4b). The premise it stands for — that the\n\
         # renders really are unchanged — is *verified* by the full-set CI leg, which runs\n\
         # on exactly the bumps that can license this (§11.3).\n\
         #\n\
         {stamp}\n\
         #\n\
         # plate        set    size  fixture                                      \
         blake3(rgba8)\n",
        stamp = stamp.line(),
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
     # The `live` column says which halves of the check this row can actually fire: `M`\n\
     # is the 25% relative drop, `F` the 10-point absolute rise. Both saturate — a row\n\
     # frozen at M = 0 can never drop, and F is capped at 100 so a row frozen at F >= 90\n\
     # can never rise 10 points. A `none` row cannot fail under any render, blank canvas\n\
     # included; the gate reports every dead half by name and refuses to let a *plate*\n\
     # end up with no live row at all. It does not invent a floor on M to fix this,\n\
     # because §11.11.3 measured six statistics and found no bar that separates the\n\
     # rejected plate from the shipping ones.\n\
     #\n\
     # §11.11.2's 2048² prototype measurements are the reference these should be\n\
     # recognisably close to — for the tapestry, M 10.16 / F 6.7 on `ls`. These rows are\n\
     # 512² renders of the fixture corpus, which is a different and much smaller subject,\n\
     # so they are not the same numbers and are not meant to be.\n\
     #\n\
     # The `live` column is ARITHMETIC liveness — whether the check can fire, not\n\
     # whether a render can make it. §11.11.5's per-plate blank-ground control asks\n\
     # the second question: every plate renders its own ground through the required\n\
     # `Plate::ground`, and every_plate_is_distinguished_from_its_own_ground walks the\n\
     # registry and checks that at least one frozen row can tell the two apart.\n\
     # Specimen freezes four arithmetically live rows of which ONE is distinguished\n\
     # from a blank sheet of its own paper; the other three are not, and the control\n\
     # prints them so the gate's real grip on this plate is visible.\n\
     #\n\
     # A plate that does NOT sit near its §11.11.2 row owes an explanation, and the\n\
     # explanation lives with the plate. `orrery` measures roughly twice its prototype\n\
     # row at 2048²; the attribution — measured constant by constant, and it is the\n\
     # stipple's 26-66%% ink band rather than the stars or the tone — is in that plate's\n\
     # module documentation under \"Flatness\".\n\
     #\n\
     # plate        fixture                                             M       F%  blocks  live\n"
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

    let rows: Vec<String> = pixels.iter().map(PixelRow::line).collect();
    let mut text = pixels_header(&Stamp::for_rows(&rows));
    for row in &rows {
        let _ = writeln!(text, "{row}");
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
