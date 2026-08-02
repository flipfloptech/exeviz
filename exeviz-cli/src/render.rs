//! `exeviz render` (design §8.1, §8.2) — analyze (or read) a sidecar, draw a
//! plate, write a PNG.
//!
//! Two input modes, and the difference between them is the whole point of
//! invariant B1 (§2.2):
//!
//! * `render <INPUT>` analyzes the binary and renders the `Features` it
//!   produced;
//! * `render --features SIDECAR.json` renders **with no binary present at
//!   all**, and must produce byte-identical output.
//!
//! §11.5(b) pins that equality with the binary moved away, which is the
//! production proof of B1 rather than a test-only arrangement: the second mode
//! is a shipped feature, so the invariant is exercised every time someone uses
//! it.
//!
//! # The flags this subcommand takes today
//!
//! §8.1 lists eight; this crate wires six of them —
//! `--plate/--out/--size/--features/--emit-features/--no-furniture`
//! and `--no-prologue-scan`. Three are deliberately absent: `--raw-salvage`
//! selects an analysis pipeline that does not exist yet, and
//! `--treatment`/`--orchestration` select a musical model that lands with the
//! score plate (PR 24). Accepting a flag that selects nothing would be a
//! quieter lie than rejecting it — which is also why `--arc-weighting` is gone
//! rather than ignored (§7.1).
//!
//! # Output paths
//!
//! `--out` defaults to `<input-stem>.<plate>.png` in the working directory
//! (§8.2). An `--out` that names an **existing directory** puts the same
//! filename inside it; anything else is taken as the file to write. With
//! `--plate all` a directory is required, because one path cannot receive two
//! images — §8.2 calls that combination a usage error, and so does this.
//!
//! Under `--features`, the stem comes from the **sidecar's own path**, not from
//! `InputInfo::filename`. A sidecar is user-supplied data and its filename
//! field is arbitrary text; deriving a path from it would let a hand-edited
//! sidecar choose where exeviz writes. The rendered *bytes* are unaffected —
//! the filename still reaches the PNG's `exeviz:input` chunk and the furniture
//! band (§7.4.4) — so the B1 equality of §11.5 is untouched.

use std::path::{Path, PathBuf};

use exeviz_core::analysis;
use exeviz_core::discovery;
use exeviz_core::features::{Features, WarningCode, FEATURES_FORMAT_VERSION};
use exeviz_render::plate::{RenderOpts, Tier};
use exeviz_render::plates::{self, PlateRef};
use exeviz_render::png::{self, PngMetadata};
use exeviz_render::score::{Orchestration, Treatment};

use crate::analyze;
use crate::cli::RenderArgs;
use crate::error::CliError;
use crate::outfile;

/// `--plate all` (§8.2).
pub(crate) const PLATE_ALL: &str = "all";

/// `--orchestration auto` (§13.4): the treatment's own default, which the
/// model spells `None` rather than as a ninth edition.
pub(crate) const ORCHESTRATION_AUTO: &str = "auto";

/// The one plate §8.2's musical flags reach.
const SCORE_PLATE: &str = exeviz_render::plates::score::ID;

/// Run the subcommand.
///
/// # Errors
/// [`CliError`], already carrying its §8.3 row: usage (2) for a flag
/// combination §8.2 forbids or an unknown plate, input (3) for an unreadable
/// binary or an incompatible sidecar, internal (4) for an analysis invariant
/// violation, output (5) for a write that failed.
pub(crate) fn run(args: &RenderArgs) -> Result<(), CliError> {
    let all = args.plate.as_deref() == Some(PLATE_ALL);
    let selection = select_plates(args.plate.as_deref())?;
    let source = source(args)?;
    let features = source.features()?;
    // §7.1's tier gating, which needs the analysis and so cannot live in
    // `select_plates`: a `Tier::Code` plate reached with an empty code tier is
    // an input error, and `--plate all` skips it with one stderr line.
    let selection = gate_by_tier(selection, &features, all)?;
    let opts = musical_opts(args, &selection)?;

    if let Some(path) = &args.emit_features {
        let mut text = features.to_canonical_json();
        text.push('\n');
        outfile::write_file(path, text.as_bytes(), &tag(&features))?;
    }

    let destination = Destination::resolve(args.out.as_deref(), all, source.stem())?;
    for plate in &selection {
        let rendered = plate
            .render(&features, &opts)
            .map_err(|error| render_error(*plate, &error))?;
        // §7.4.4's `exeviz:caps`, from the plate that just drew: the key is
        // written only when a §12.3 cap bound, and the names arrive already in
        // that table's order for this plate, so nothing here sorts. A fresh
        // `RenderOutput` per plate is also why `--plate all` cannot leak one
        // plate's caps into the next plate's PNG.
        let metadata = PngMetadata::new(&features, *plate, &rendered.caps);
        // `encode_owned`: the CLI is the one caller that owns its pixmap and
        // has no further use for it, and at §12.3's 8192² ceiling the borrowed
        // form's second RGBA buffer is 256 MiB of peak RSS for nothing. The
        // encoded bytes are identical either way (§7.4.4's settings live in one
        // place, and `take_demultiplied` is the same loop in place).
        let bytes = png::encode_owned(rendered.pixmap, &metadata).map_err(|error| {
            CliError::Output(format!("encoding the {} plate: {error}", plate.id()))
        })?;
        let path = destination.path_for(plate.id());
        outfile::write_file(&path, &bytes, &tag(&features))?;
    }
    Ok(())
}

/// Temporary-file tag for [`outfile::write_file`] — the input's digest, which
/// the sidecar already carries (see that function on why not the PID).
fn tag(features: &Features) -> String {
    features.input.file_blake3.chars().take(16).collect()
}

/// A render failure, mapped onto §8.3.
///
/// Both variants are the *input's* fault or the machine's, never a bug: a
/// canvas the allocator refused is an output error (§8.3 row 5 names it), and a
/// `Features` field that is present but unusable is a hand-edited sidecar,
/// which is an input error (row 3).
fn render_error(plate: PlateRef, error: &exeviz_render::RenderError) -> CliError {
    match error {
        exeviz_render::RenderError::Canvas { .. } => {
            CliError::Output(format!("{}: {error}", plate.id()))
        }
        exeviz_render::RenderError::MalformedFeatures { .. } => {
            CliError::Input(format!("{}: {error}", plate.id()))
        }
    }
}

// ---------------------------------------------------------------------------
// Plate selection (§8.2) and tier gating (§7.1)
// ---------------------------------------------------------------------------

/// §7.1's `Tier` gating, applied once the analysis is in hand.
///
/// > `Tier::Code` — `specimen`, `interference`, `orrery`, `loom`, `score`,
/// > `murmuration`. Each of these *is* a construction over functions or call
/// > edges; with `code.functions` empty there is no organism, no flock and no
/// > music, only an empty frame with a caption. … Reaching one with an empty
/// > code tier for a reason the user did not choose — an unsupported ISA, a
/// > container whose executable sections did not decode — is an **input error
/// > (exit 3)** whose message names **the plate, the reason, and the byte-tier
/// > plates that would work**.
///
/// Two behaviours, and the difference is whether the user named the plate:
///
/// * a **named** `Tier::Code` plate on a code-less input is that input error,
///   with all three required parts in the message;
/// * **`--plate all`** "renders every registered plate whose `requires()` the
///   input satisfies, in registry order, and prints one stderr line naming any
///   plate it skipped and why" — a skip, not a failure, because the user asked
///   for whatever could be drawn.
///
/// This is "a deliberate amendment to §9.2's blanket 'exit 0 for unsupported
/// ISAs': with two plates, both could draw Tier 1; with twelve, refusing to
/// draw an empty flock is more honest than drawing one."
///
/// # Errors
/// [`CliError::Input`] (exit 3) for the named case.
fn gate_by_tier(
    selection: Vec<PlateRef>,
    features: &Features,
    all: bool,
) -> Result<Vec<PlateRef>, CliError> {
    if !features.code.functions.is_empty() {
        return Ok(selection);
    }
    let mut kept = Vec::with_capacity(selection.len());
    for plate in selection {
        if plate.requires() == Tier::Bytes {
            kept.push(plate);
        } else if all {
            eprintln!(
                "exeviz: skipping the {} plate: {} (§7.1)",
                plate.id(),
                empty_code_reason(features)
            );
        } else {
            return Err(CliError::Input(format!(
                "the {} plate needs a code tier and this input has none: {}. \
                 These plates render from the byte tier alone: {} (§7.1)",
                plate.id(),
                empty_code_reason(features),
                byte_tier_ids().join(", ")
            )));
        }
    }
    Ok(kept)
}

/// Why the code tier is empty, from the analysis's own warnings (§3.7).
///
/// The message §7.1 requires has three parts and this is the second. It is
/// read off `Features` rather than guessed: an unsupported ISA and a container
/// whose executable sections did not decode are the two cases the design names,
/// and both leave a warning. The fallback says what is actually known —
/// no functions were discovered — rather than inventing a cause.
fn empty_code_reason(features: &Features) -> &'static str {
    let has = |code: WarningCode| features.warnings.iter().any(|warning| warning.code == code);
    if has(WarningCode::UnsupportedIsaTier2) {
        "Tier 2 disassembly is not available for this architecture (§9.2)"
    } else if has(WarningCode::SuspectedPacker) {
        "the input looks packed, so its executable sections did not decode (§9.3)"
    } else if has(WarningCode::DecodeErrors) {
        "its executable sections did not decode (§9.4)"
    } else if has(WarningCode::RawSalvage) {
        "raw salvage skips container identification, so no function was found (§4.10)"
    } else {
        "no function was discovered in it"
    }
}

/// The byte-tier plate ids, for the message above.
fn byte_tier_ids() -> Vec<&'static str> {
    plates::renderable(false)
        .into_iter()
        .map(|plate| plate.id())
        .collect()
}

/// §8.2's two musical flags, resolved and reported.
///
/// > `--treatment`, `--orchestration` on `render`: consumed by the score plate
/// > only, and **ignored with a stderr note by every other plate**. They are
/// > *musical* choices, not playback settings, so they change the page.
///
/// The note is per invocation rather than per plate, because `--plate all`
/// renders eleven plates that ignore them and one that does not, and eleven
/// identical lines is not a note.
///
/// # Errors
/// [`CliError::Usage`] (exit 2) for a name §13.3 or §13.4 does not define,
/// listing the ones they do — the same shape as an unknown plate.
fn musical_opts(args: &RenderArgs, selection: &[PlateRef]) -> Result<RenderOpts, CliError> {
    let mut opts = RenderOpts::new(args.size, !args.no_furniture);
    if let Some(name) = &args.treatment {
        let treatment = Treatment::parse(name).ok_or_else(|| {
            CliError::Usage(format!(
                "unknown treatment `{name}`; §13.3's treatments are {}",
                Treatment::ALL
                    .iter()
                    .map(|treatment| treatment.name())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        })?;
        opts = opts.with_treatment(treatment);
    }
    if let Some(name) = &args.orchestration {
        let orchestration = if name == ORCHESTRATION_AUTO {
            None
        } else {
            Some(Orchestration::parse(name).ok_or_else(|| {
                CliError::Usage(format!(
                    "unknown orchestration `{name}`; §13.4's editions are {}, or `{ORCHESTRATION_AUTO}`",
                    Orchestration::ALL
                        .iter()
                        .map(|orchestration| orchestration.name())
                        .collect::<Vec<_>>()
                        .join(", ")
                ))
            })?)
        };
        opts = opts.with_orchestration(orchestration);
    }
    let asked = args.treatment.is_some() || args.orchestration.is_some();
    let ignoring: Vec<&str> = selection
        .iter()
        .map(|plate| plate.id())
        .filter(|id| *id != SCORE_PLATE)
        .collect();
    if asked && !ignoring.is_empty() {
        eprintln!(
            "exeviz: --treatment/--orchestration are the score plate's; ignored by {} (§8.2)",
            ignoring.join(", ")
        );
    }
    Ok(opts)
}

/// Resolve `--plate` against the registry (§7.1, §8.2).
///
/// # Errors
/// [`CliError::Usage`] (exit 2) for an unknown plate — §8.3's row 2 names
/// exactly that case — with the registered ids in the message, because "which
/// plates are there" is the question a user has at that moment and `exeviz
/// plates` is the only other way to ask it.
fn select_plates(requested: Option<&str>) -> Result<Vec<PlateRef>, CliError> {
    match requested {
        None => Ok(vec![plates::default()]),
        Some(PLATE_ALL) => Ok(plates::all().to_vec()),
        Some(id) => plates::find(id).map(|plate| vec![plate]).ok_or_else(|| {
            CliError::Usage(format!(
                "unknown plate `{id}`; registered plates are {} (or `{PLATE_ALL}`)",
                plates::ids().join(", ")
            ))
        }),
    }
}

// ---------------------------------------------------------------------------
// Where the Features come from
// ---------------------------------------------------------------------------

/// The two input modes of §8.1.
#[derive(Debug)]
enum Source {
    /// A binary to analyze.
    Binary {
        path: PathBuf,
        no_prologue_scan: bool,
    },
    /// A sidecar to render from, with no binary present (B1).
    Sidecar { path: PathBuf },
}

/// Sort the flags into a source, rejecting the combinations §8.2 forbids.
///
/// # Errors
/// [`CliError::Usage`] (exit 2). Every one of these is a combination §8.2
/// names: `INPUT` with `--features`, neither of them, or `--features` with a
/// flag that governs an analysis that will not run.
fn source(args: &RenderArgs) -> Result<Source, CliError> {
    match (&args.input, &args.features) {
        (Some(_), Some(_)) => Err(CliError::Usage(
            "INPUT and --features are mutually exclusive: --features renders a sidecar with no \
             binary present (§8.2)"
                .to_owned(),
        )),
        (None, None) => Err(CliError::Usage(
            "render needs an INPUT binary or --features SIDECAR.json (§8.1)".to_owned(),
        )),
        (Some(path), None) => Ok(Source::Binary {
            path: path.clone(),
            no_prologue_scan: args.no_prologue_scan,
        }),
        (None, Some(path)) => {
            // All three govern analysis, and no analysis runs (§8.2).
            for (set, flag) in [
                (args.emit_features.is_some(), "--emit-features"),
                (args.no_prologue_scan, "--no-prologue-scan"),
            ] {
                if set {
                    return Err(CliError::Usage(format!(
                        "--features and {flag} are mutually exclusive: {flag} governs analysis, \
                         and --features runs none (§8.2)"
                    )));
                }
            }
            Ok(Source::Sidecar { path: path.clone() })
        }
    }
}

impl Source {
    /// The `Features` to render.
    fn features(&self) -> Result<Features, CliError> {
        match self {
            Source::Binary {
                path,
                no_prologue_scan,
            } => {
                let data = analyze::read(path)?;
                let features = analyze::analyze(
                    &data,
                    path,
                    analysis::Options {
                        discovery: discovery::Options {
                            prologue_scan: !no_prologue_scan,
                        },
                    },
                )?;
                analyze::report_warnings(&features);
                Ok(features)
            }
            Source::Sidecar { path } => {
                let features = read_sidecar(path)?;
                analyze::report_warnings(&features);
                Ok(features)
            }
        }
    }

    /// The `<input-stem>` half of §8.2's default filename.
    fn stem(&self) -> String {
        let path = match self {
            Source::Binary { path, .. } | Source::Sidecar { path } => path,
        };
        path.file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .filter(|stem| !stem.is_empty())
            .unwrap_or_else(|| "exeviz".to_owned())
    }
}

/// Read a sidecar, reporting a schema mismatch **or a broken invariant** as
/// the input error §8.2 makes it.
///
/// Three gates, in this order, because each one's error message is only useful
/// when the ones before it have passed:
///
/// 1. `format_version` is read *first*: a sidecar from another schema shape
///    fails `Features::from_json_str` with a serde field error, and "unknown
///    field `foo` at line 1 column 20719" is not what a user needs to be told.
///    The version they have and the version this build speaks is.
/// 2. `from_json_str` — is it a `Features` document at all?
/// 3. [`Features::verify`] — **is it one this build can trust?** A sidecar is
///    user-supplied data on a path with no binary present (B1, §2.2), so
///    nothing upstream has checked it: `finalize()` runs `verify()` at the end
///    of an *analysis*, and an analysis is exactly what this path does not do.
///
/// Gate 3 is the one PR 18's review found missing. Two hand-edited sidecars —
/// one with a duplicated call edge, one with a `call_edges[].to` index past the
/// end of `code.functions` — rendered through murmuration, specimen and orrery
/// and **all six invocations exited 0**. Nothing panicked, which is why no test
/// noticed: every plate that reads the call graph either bounds-checks it
/// itself or happens to iterate in a way that skips the bad record, so the
/// documents were accepted, drawn, and the pictures were quietly wrong. Six
/// more plates are still to be written against this path.
///
/// **Exit 3, not 4.** §9.6 sends `finalize()` verification failures to exit 4
/// — "always a bug" — and that is the right code *there*, where the producer
/// is exeviz's own analysis. Here the producer is the user's file, and §8.3
/// row 3 already names the class: "input error … incompatible sidecar". The
/// same `FinalizeError` therefore means "we have a bug" on one path and "your
/// file is wrong" on the other, and the difference is which side of the B1
/// boundary the document came from.
///
/// # What this does not tighten
///
/// `verify()` checks the invariants `finalize()` establishes, so every sidecar
/// exeviz has ever written passes it by construction — `--emit-features` and
/// `features` both write a finalized document, and `Features::finalize` ends
/// with the same call. The B1 sweep in `render_cli.rs` renders every committed
/// fixture's own emitted sidecar through this path, so "no sidecar exeviz
/// writes is newly refused" is a measurement and not a claim.
///
/// The line, for a **hand-edited** one, measured by editing a real sidecar one
/// field at a time and rendering it (`murmuration`, 512²):
///
/// | edit | verdict |
/// |---|---|
/// | `tool_version` rewritten | exit 0 |
/// | `input.filename` rewritten | exit 0 |
/// | a warning's `detail` redacted | exit 0 |
/// | `container.strings.sample` truncated from the tail | exit 0 |
/// | every `code.functions[].name` set to null | exit 0 |
/// | one function deleted from the middle of the list | **exit 3** — `code.functions[5].index is 6, expected 5` |
/// | `input.file_size` + 1 | **exit 3** — `bytes.class_map: runs cover 26184 bytes, file_size is 26185` |
///
/// Redaction and relabelling — the edits a user has a reason to make — pass.
/// What is newly refused is a document whose *structure* no longer holds
/// together: indices that no longer address what they name, a geometry that no
/// longer follows from `file_size`. Those are the two rejected rows above, and
/// both of them were rendering a picture that meant something other than what
/// the file said.
fn read_sidecar(path: &Path) -> Result<Features, CliError> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| CliError::Input(format!("{}: {error}", path.display())))?;
    match Features::peek_format_version(&text) {
        Some(FEATURES_FORMAT_VERSION) => {}
        Some(found) => {
            return Err(CliError::Input(format!(
                "{}: sidecar format_version {found}, but this build reads \
                 {FEATURES_FORMAT_VERSION} (§8.2)",
                path.display()
            )))
        }
        None => {
            return Err(CliError::Input(format!(
                "{}: not an exeviz sidecar (no format_version)",
                path.display()
            )))
        }
    }
    let features = Features::from_json_str(&text)
        .map_err(|error| CliError::Input(format!("{}: {error}", path.display())))?;
    // The `?` is the whole fix, and it is the thing to look at in review: a
    // `verify()` whose `Result` is dropped passes every test that only renders
    // a good sidecar.
    features.verify().map_err(|error| {
        CliError::Input(format!(
            "{}: this sidecar violates a schema invariant and cannot be rendered: {error} \
             (§3.9, §8.3 row 3)",
            path.display()
        ))
    })?;
    Ok(features)
}

// ---------------------------------------------------------------------------
// Where the PNG goes (§8.2)
// ---------------------------------------------------------------------------

/// Resolved `--out` (§8.2).
#[derive(Debug)]
enum Destination {
    /// One named file, for one plate.
    File(PathBuf),
    /// A directory; each plate writes `<stem>.<plate>.png` into it.
    Directory { directory: PathBuf, stem: String },
}

impl Destination {
    /// Resolve `--out` against the plate selection.
    ///
    /// # Errors
    /// [`CliError::Usage`] (exit 2) for `--plate all` with a path that is not
    /// an existing directory — §8.2: "with `--out FILE` and `all`, usage
    /// error". One path cannot receive two images, and silently overwriting the
    /// first plate with the second would be the worse answer.
    ///
    /// The rule keys on **`--plate all` having been asked for**, not on how
    /// many plates happen to be registered. Today the registry holds one, so an
    /// arity test would accept `--plate all --out x.png` and then reject it the
    /// day PR 11 registers the mandala — a CLI contract that changes under the
    /// user because of something inside the binary.
    fn resolve(out: Option<&Path>, all: bool, stem: String) -> Result<Self, CliError> {
        match out {
            None => Ok(Destination::Directory {
                directory: PathBuf::from("."),
                stem,
            }),
            Some(path) if path.is_dir() => Ok(Destination::Directory {
                directory: path.to_path_buf(),
                stem,
            }),
            Some(path) => {
                if all {
                    return Err(CliError::Usage(format!(
                        "--plate all writes one PNG per plate, so --out must be an existing \
                         directory; `{}` is not one (§8.2)",
                        path.display()
                    )));
                }
                Ok(Destination::File(path.to_path_buf()))
            }
        }
    }

    /// The path one plate's PNG is written to.
    fn path_for(&self, plate: &str) -> PathBuf {
        match self {
            Destination::File(path) => path.clone(),
            Destination::Directory { directory, stem } => {
                directory.join(format!("{stem}.{plate}.png"))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args() -> RenderArgs {
        RenderArgs {
            input: None,
            plate: None,
            out: None,
            size: 2_048,
            features: None,
            emit_features: None,
            no_furniture: false,
            no_prologue_scan: false,
            treatment: None,
            orchestration: None,
        }
    }

    /// §8.2's musical flags: parsed into the model's own vocabulary, and a
    /// name neither §13.3 nor §13.4 defines is a usage error (exit 2) rather
    /// than a silent default.
    ///
    /// Mutation: `Treatment::parse` falling back to `Treatment::default()` on
    /// an unknown name fails the third assertion with
    /// `left: Ok(..), right: an unknown treatment is exit 2` — and would give
    /// a user who typed `--treatment modl` a modal page with no warning.
    #[test]
    fn the_musical_flags_are_parsed_into_the_model_and_a_typo_is_exit_2() {
        let score = plates::find("score").expect("the score plate is registered");
        let mut asked = args();
        asked.treatment = Some("ambient".to_owned());
        asked.orchestration = Some("brass".to_owned());
        let opts = musical_opts(&asked, &[score]).expect("both names are §13's");
        assert_eq!(opts.treatment, Treatment::Ambient);
        assert_eq!(opts.orchestration, Some(Orchestration::Brass));

        // `auto` is the treatment's own default, spelled `None` (§13.4).
        let mut auto = args();
        auto.orchestration = Some(ORCHESTRATION_AUTO.to_owned());
        assert_eq!(
            musical_opts(&auto, &[score])
                .expect("auto is a name")
                .orchestration,
            None
        );

        let mut typo = args();
        typo.treatment = Some("modl".to_owned());
        let error = musical_opts(&typo, &[score]);
        assert!(
            matches!(error, Err(CliError::Usage(_))),
            "an unknown treatment is exit 2"
        );
        let mut wrong = args();
        wrong.orchestration = Some("harpsichords".to_owned());
        assert!(matches!(
            musical_opts(&wrong, &[score]),
            Err(CliError::Usage(_))
        ));

        // The defaults are the model's, so a render that asks for nothing gets
        // §13.3's default treatment and §13.4's `auto`.
        let plain = musical_opts(&args(), &[score]).expect("no flags");
        assert_eq!(plain.treatment, Treatment::default());
        assert_eq!(plain.orchestration, None);
    }

    #[test]
    fn the_default_plate_is_the_registrys_first() {
        let selected = select_plates(None).expect("a default");
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].id(), plates::default().id());
    }

    #[test]
    fn all_selects_every_registered_plate() {
        let selected = select_plates(Some(PLATE_ALL)).expect("all plates");
        assert_eq!(selected.len(), plates::all().len());
    }

    #[test]
    fn an_unknown_plate_is_a_usage_error_that_says_what_exists() {
        // `let Err(..) else` rather than `unwrap_err`: the Ok type is a
        // `dyn Plate` trait object, which has no `Debug` to print.
        let Err(error) = select_plates(Some("nonesuch")) else {
            panic!("an unknown plate must be refused");
        };
        assert_eq!(error.exit_code(), 2);
        let message = error.to_string();
        assert!(message.contains("nonesuch"), "{message}");
        assert!(message.contains("tapestry"), "{message}");
    }

    /// §8.2's mutually exclusive combinations, each exit 2.
    #[test]
    fn the_forbidden_flag_combinations_are_usage_errors() {
        let binary = PathBuf::from("a.elf");
        let sidecar = PathBuf::from("a.json");

        let mut both = args();
        both.input = Some(binary.clone());
        both.features = Some(sidecar.clone());
        assert_eq!(source(&both).unwrap_err().exit_code(), 2);

        assert_eq!(source(&args()).unwrap_err().exit_code(), 2, "neither given");

        let mut emit = args();
        emit.features = Some(sidecar.clone());
        emit.emit_features = Some(PathBuf::from("b.json"));
        assert_eq!(source(&emit).unwrap_err().exit_code(), 2);

        let mut scan = args();
        scan.features = Some(sidecar);
        scan.no_prologue_scan = true;
        assert_eq!(source(&scan).unwrap_err().exit_code(), 2);

        // …and the two legal shapes are accepted.
        let mut ok = args();
        ok.input = Some(binary);
        assert!(source(&ok).is_ok());
        let mut ok = args();
        ok.features = Some(PathBuf::from("a.json"));
        assert!(source(&ok).is_ok());
    }

    #[test]
    fn the_default_filename_is_stem_dot_plate_dot_png() {
        let destination =
            Destination::resolve(None, false, "ls".to_owned()).expect("a destination");
        assert_eq!(
            destination.path_for("tapestry"),
            PathBuf::from("./ls.tapestry.png")
        );
    }

    #[test]
    fn a_named_file_is_used_verbatim_for_a_single_plate() {
        let destination =
            Destination::resolve(Some(Path::new("/tmp/x.png")), false, "ls".to_owned())
                .expect("a destination");
        assert_eq!(
            destination.path_for("tapestry"),
            PathBuf::from("/tmp/x.png")
        );
    }

    #[test]
    fn all_plates_into_a_file_is_a_usage_error() {
        // Keyed on `--plate all`, not on the registry's size: see `resolve`.
        let error = Destination::resolve(Some(Path::new("/tmp/x.png")), true, "ls".to_owned())
            .expect_err("`all` cannot write two plates to one path");
        assert_eq!(error.exit_code(), 2);
        assert!(error.to_string().contains("existing directory"));
    }

    #[test]
    fn a_stem_is_always_produced() {
        // A path with no stem must not produce `..png`.
        let source = Source::Sidecar {
            path: PathBuf::from("/"),
        };
        assert_eq!(source.stem(), "exeviz");
        let source = Source::Binary {
            path: PathBuf::from("/usr/bin/ls"),
            no_prologue_scan: false,
        };
        assert_eq!(source.stem(), "ls");
        let source = Source::Sidecar {
            path: PathBuf::from("out/libLLVM.so.22.1.json"),
        };
        assert_eq!(source.stem(), "libLLVM.so.22.1");
    }
}
