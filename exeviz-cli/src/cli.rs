//! Argument parsing (design §8.1, §8.2) and the clap error remap (§8.3).
//!
//! Clap is called through `try_parse_from` and **never** through
//! `Error::exit`: clap's own exit conventions have changed across major
//! versions, and §8.3's table is ours. Everything clap can return is sorted
//! into exactly two outcomes here — a message to print with exit 0 (`--help`,
//! `--version`), or a [`CliError::Usage`] with exit 2.
//!
//! # Subcommands that are not here yet
//!
//! §8.1 lists five subcommands and this crate wires four: `features`,
//! `fingerprint`, `render` and `plates`. `diff` lands with PR 16.
//!
//! One flag §8.1 lists is deliberately absent: `--raw-salvage` selects the
//! salvage pipeline, which is PR 17. Accepting a flag that selects a pipeline
//! that does not exist would be a quieter lie than rejecting it.
//!
//! `--arc-weighting` is **not** in that category, and an earlier revision of
//! this file had it wrong. §8.2 does not merely permit it alongside a plate
//! that ignores it — it specifies exactly that: "Accepted with any plate
//! selection; plates without VA-arc geometry (the tapestry) ignore it", and
//! "Valid when rendering from a sidecar". Refusing it made the *documented
//! default value*, spelled explicitly, a usage error, and would have broken any
//! script that wrote it until PR 11 landed. It is accepted here and passed
//! through to `RenderOpts`; the tapestry ignores it and says so (§7.3).
//!
//! `--no-prologue-scan` *is* wired on `features` and `render`, because
//! discovery phase 2 exists — and is deliberately **not** on `fingerprint`,
//! which §8.1 does not give it: identity is flag-independent (§4.4.2, §5.6), so
//! a flag that could only ever produce the same output would advertise the
//! opposite.

use std::ffi::OsString;
use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};
use exeviz_render::plate::ArcWeighting;

use crate::error::CliError;

/// `exeviz` (§8.1).
#[derive(Debug, Parser)]
#[command(
    name = "exeviz",
    version,
    about = "Deterministic generative portraits of ELF and PE binaries",
    subcommand_required = true,
    arg_required_else_help = true,
    disable_help_subcommand = true
)]
pub(crate) struct Cli {
    /// The subcommand to run.
    #[command(subcommand)]
    pub(crate) command: Command,
}

/// The subcommands wired today (§8.1).
#[derive(Debug, Subcommand)]
pub(crate) enum Command {
    /// Render a plate as a PNG, from a binary or from a sidecar.
    Render(Box<RenderArgs>),
    /// Analyze a binary and emit its canonical `Features` sidecar.
    Features(FeaturesArgs),
    /// Print a binary's fingerprint, sketch and identity kind.
    Fingerprint(FingerprintArgs),
    /// List the registered plates: `id \t version \t description`.
    Plates,
}

/// `exeviz render <INPUT> [flags]` and `exeviz render --features SIDECAR.json
/// [flags]` (§8.1, §8.2).
///
/// clap enforces neither the "one of INPUT or --features" requirement nor the
/// three combinations §8.2 forbids: `render.rs` does, so that every one of them
/// produces §8.3's exit 2 with a message naming the rule rather than clap's
/// phrasing of a constraint the design states in its own words.
#[derive(Debug, Args)]
pub(crate) struct RenderArgs {
    /// The ELF or PE binary to analyze and render. Mutually exclusive with
    /// `--features`.
    #[arg(value_name = "INPUT")]
    pub(crate) input: Option<PathBuf>,

    /// Which plate to draw: a registered plate id, or `all` for every one of
    /// them. Defaults to the first registered plate; `exeviz plates` lists
    /// them.
    #[arg(long, value_name = "PLATE")]
    pub(crate) plate: Option<String>,

    /// Where to write the PNG. Defaults to `<input-stem>.<plate>.png` in the
    /// working directory; an existing directory receives that filename inside
    /// it. `--plate all` requires a directory. A write failure is exit 5.
    #[arg(long, value_name = "PATH")]
    pub(crate) out: Option<PathBuf>,

    /// Canvas edge in pixels; the canvas is always square. Clamped to
    /// [512, 8192] (§7.1) rather than refused, so a script cannot fail on a
    /// number.
    #[arg(long, default_value_t = exeviz_render::plate::DEFAULT_SIZE, value_name = "N")]
    pub(crate) size: u32,

    /// Render from a `Features` sidecar with **no binary present** — invariant
    /// B1 exercised in production (§2.2, §8.2). Mutually exclusive with INPUT,
    /// `--emit-features` and `--no-prologue-scan`.
    #[arg(long, value_name = "SIDECAR.json")]
    pub(crate) features: Option<PathBuf>,

    /// Also write the canonical sidecar produced during analysis.
    #[arg(long, value_name = "PATH")]
    pub(crate) emit_features: Option<PathBuf>,

    /// Mandala section-arc weighting (§7.2.1): `sqrt` (the default) or
    /// `proportional`.
    ///
    /// Render-side geometry only, like `--size`: it never reaches analysis and
    /// cannot move the fingerprint or the sketch. §8.2 accepts it with any
    /// plate selection; plates with no VA-arc geometry — the tapestry — ignore
    /// it.
    #[arg(long = "arc-weighting", default_value = "sqrt", value_name = "MODE",
          value_parser = parse_arc_weighting)]
    pub(crate) arc_weighting: ArcWeighting,

    /// Full-bleed plate: no poster furniture band (§7.4.5).
    #[arg(long = "no-furniture")]
    pub(crate) no_furniture: bool,

    /// Disable discovery phase 2 — the prologue scan (§4.4.3).
    ///
    /// Coverage drops and the picture changes; identity does not (§4.4.2).
    #[arg(long = "no-prologue-scan")]
    pub(crate) no_prologue_scan: bool,
}

/// `exeviz features <INPUT> [--out PATH] [--pretty]` (§8.1).
#[derive(Debug, Args)]
pub(crate) struct FeaturesArgs {
    /// The ELF or PE binary to analyze.
    #[arg(value_name = "INPUT")]
    pub(crate) input: PathBuf,

    /// Write the sidecar to PATH instead of standard output. The parent
    /// directory must exist and be writable — the sidecar is written beside
    /// PATH and renamed into place, so that a failed write cannot leave a
    /// truncated document there. A write failure is exit 5 (§8.2, §8.3).
    #[arg(long, value_name = "PATH")]
    pub(crate) out: Option<PathBuf>,

    /// Human-readable JSON. Explicitly non-canonical (§3.10): goldens,
    /// round-trips and `render --features` use the compact form.
    #[arg(long)]
    pub(crate) pretty: bool,

    /// Disable discovery phase 2 — the prologue scan (§4.4.3).
    ///
    /// Coverage drops and the picture changes; identity does not. Phase 1 is
    /// flag-independent by construction (§4.4.2), so the fingerprint, the
    /// sketch and `exeviz diff` are the same with and without this flag
    /// (§5.6, §11.6).
    #[arg(long = "no-prologue-scan")]
    pub(crate) no_prologue_scan: bool,
}

/// `exeviz fingerprint <INPUT> [--json]` (§8.1, §8.2).
///
/// No `--no-prologue-scan`: §8.1 does not list it here, and §5.6's invariant is
/// that no identity input depends on a flag — so the flag could only ever
/// produce identical output, while its presence would suggest otherwise.
#[derive(Debug, Args)]
pub(crate) struct FingerprintArgs {
    /// The ELF or PE binary to fingerprint.
    #[arg(value_name = "INPUT")]
    pub(crate) input: PathBuf,

    /// Machine-readable JSON on one line, instead of the human table.
    #[arg(long)]
    pub(crate) json: bool,
}

/// `--arc-weighting`'s two documented spellings (§8.2).
///
/// Parsed here rather than through `clap::ValueEnum` so the accepted set is
/// `ArcWeighting`'s own — the enum lives in `exeviz-render`, and a derive on
/// this side would be a second list to keep in step with it.
fn parse_arc_weighting(value: &str) -> Result<ArcWeighting, String> {
    for candidate in [ArcWeighting::Sqrt, ArcWeighting::Proportional] {
        if candidate.name() == value {
            return Ok(candidate);
        }
    }
    Err(format!(
        "expected `{}` or `{}`",
        ArcWeighting::Sqrt.name(),
        ArcWeighting::Proportional.name()
    ))
}

/// What an invocation turned out to be.
#[derive(Debug)]
pub(crate) enum Invocation {
    /// Run this command.
    Run(Cli),
    /// Print this text to stdout and exit 0 — clap's `--help` and `--version`,
    /// which are successful invocations rather than errors however clap
    /// chooses to signal them.
    Message(String),
}

/// Parse arguments, remapping every clap outcome onto §8.3.
///
/// # Errors
/// [`CliError::Usage`] (exit 2) for anything clap rejects: an unknown flag, a
/// missing `INPUT`, an unknown subcommand, or no subcommand at all.
pub(crate) fn parse<I, T>(args: I) -> Result<Invocation, CliError>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    match Cli::try_parse_from(args) {
        Ok(cli) => Ok(Invocation::Run(cli)),
        Err(error) => remap(error),
    }
}

/// The remap itself, kept separate so the unit tests can exercise every clap
/// error kind without building a process.
///
/// `Ok(Invocation)` is a successful invocation clap reports as an error;
/// `Err(CliError)` is a real usage error.
fn remap(error: clap::Error) -> Result<Invocation, CliError> {
    use clap::error::ErrorKind;
    match error.kind() {
        // Asked for and answered: stdout, exit 0.
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
            Ok(Invocation::Message(error.render().to_string()))
        }
        // Everything else is row 2, including
        // `DisplayHelpOnMissingArgumentOrSubcommand` — `exeviz` with no
        // subcommand. Clap renders help for that one, but §8.3 has no row for
        // "printed the help because you gave no command" other than usage
        // error: nothing was asked for and nothing was done.
        _ => Err(CliError::Usage(clean(&error.render().to_string()))),
    }
}

/// Clap renders multi-line, already-prefixed text ("error: …"); the CLI adds
/// its own `exeviz:` prefix, so the duplicate leading marker comes off.
fn clean(rendered: &str) -> String {
    rendered
        .trim_end()
        .strip_prefix("error: ")
        .unwrap_or(rendered.trim_end())
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usage_error(args: &[&str]) -> CliError {
        match parse(args.iter().copied()) {
            Err(error) => error,
            Ok(other) => panic!("{args:?} parsed as {other:?}"),
        }
    }

    #[test]
    fn a_features_invocation_parses() {
        let Invocation::Run(cli) = parse(["exeviz", "features", "/bin/ls"]).expect("parses") else {
            panic!("expected a command");
        };
        let Command::Features(args) = cli.command else {
            panic!("expected `features`");
        };
        assert_eq!(args.input, PathBuf::from("/bin/ls"));
        assert_eq!(args.out, None);
        assert!(!args.pretty);
        assert!(
            !args.no_prologue_scan,
            "phase 2 runs unless asked otherwise"
        );
    }

    /// §8.2's one analysis flag. It reaches discovery phase 2 and nothing
    /// else — the identity half of that promise is tested in `exeviz-core`
    /// (§11.6), which is where the fingerprint lives.
    #[test]
    fn the_prologue_scan_can_be_turned_off() {
        let Invocation::Run(cli) =
            parse(["exeviz", "features", "a.bin", "--no-prologue-scan"]).expect("parses")
        else {
            panic!("expected a command");
        };
        let Command::Features(args) = cli.command else {
            panic!("expected `features`");
        };
        assert!(args.no_prologue_scan);
    }

    #[test]
    fn out_and_pretty_are_accepted() {
        let Invocation::Run(cli) =
            parse(["exeviz", "features", "a.bin", "--out", "b.json", "--pretty"]).expect("parses")
        else {
            panic!("expected a command");
        };
        let Command::Features(args) = cli.command else {
            panic!("expected `features`");
        };
        assert_eq!(args.out, Some(PathBuf::from("b.json")));
        assert!(args.pretty);
    }

    /// §8.1's `fingerprint <INPUT> [--json]`, and the flag it deliberately
    /// does not take.
    #[test]
    fn a_fingerprint_invocation_parses() {
        let Invocation::Run(cli) = parse(["exeviz", "fingerprint", "/bin/ls"]).expect("parses")
        else {
            panic!("expected a command");
        };
        let Command::Fingerprint(args) = cli.command else {
            panic!("expected `fingerprint`");
        };
        assert_eq!(args.input, PathBuf::from("/bin/ls"));
        assert!(!args.json);

        let Invocation::Run(cli) =
            parse(["exeviz", "fingerprint", "a.bin", "--json"]).expect("parses")
        else {
            panic!("expected a command");
        };
        let Command::Fingerprint(args) = cli.command else {
            panic!("expected `fingerprint`");
        };
        assert!(args.json);
    }

    /// §8.1's `render`, with the flags this PR wires.
    #[test]
    fn a_render_invocation_parses_with_its_defaults() {
        let Invocation::Run(cli) = parse(["exeviz", "render", "/bin/ls"]).expect("parses") else {
            panic!("expected a command");
        };
        let Command::Render(args) = cli.command else {
            panic!("expected `render`");
        };
        assert_eq!(args.input, Some(PathBuf::from("/bin/ls")));
        assert_eq!(args.plate, None, "the default is the registry's first");
        assert_eq!(args.out, None);
        assert_eq!(args.size, 2_048, "§8.2's default --size");
        assert_eq!(
            args.arc_weighting,
            ArcWeighting::Sqrt,
            "§8.2's default --arc-weighting"
        );
        assert_eq!(args.features, None);
        assert_eq!(args.emit_features, None);
        assert!(!args.no_furniture, "furniture is on by default (RQ 6)");
        assert!(!args.no_prologue_scan);
    }

    /// §8.2: accepted with any plate selection, and valid from a sidecar. The
    /// tapestry ignores it — which is the documented behaviour, not a lie.
    #[test]
    fn arc_weighting_is_accepted_with_both_spellings_and_from_a_sidecar() {
        for (spelling, expected) in [
            ("sqrt", ArcWeighting::Sqrt),
            ("proportional", ArcWeighting::Proportional),
        ] {
            let Invocation::Run(cli) = parse([
                "exeviz",
                "render",
                "--features",
                "s.json",
                "--arc-weighting",
                spelling,
            ])
            .expect("parses") else {
                panic!("expected a command");
            };
            let Command::Render(args) = cli.command else {
                panic!("expected `render`");
            };
            assert_eq!(args.arc_weighting, expected);
        }
    }

    #[test]
    fn every_render_flag_this_pr_wires_is_accepted() {
        let Invocation::Run(cli) = parse([
            "exeviz",
            "render",
            "--features",
            "s.json",
            "--plate",
            "tapestry",
            "--out",
            "o.png",
            "--size",
            "512",
            "--no-furniture",
        ])
        .expect("parses") else {
            panic!("expected a command");
        };
        let Command::Render(args) = cli.command else {
            panic!("expected `render`");
        };
        assert_eq!(args.features, Some(PathBuf::from("s.json")));
        assert_eq!(args.plate.as_deref(), Some("tapestry"));
        assert_eq!(args.out, Some(PathBuf::from("o.png")));
        assert_eq!(args.size, 512);
        assert!(args.no_furniture);
        assert_eq!(args.input, None);
    }

    /// An unknown plate is `render.rs`'s error, not clap's: the registry is the
    /// authority on what exists, and the message lists it (§8.3 row 2).
    #[test]
    fn an_unknown_plate_parses_and_is_rejected_downstream() {
        let Invocation::Run(cli) =
            parse(["exeviz", "render", "a", "--plate", "nonesuch"]).expect("parses")
        else {
            panic!("expected a command");
        };
        let Command::Render(args) = cli.command else {
            panic!("expected `render`");
        };
        assert_eq!(args.plate.as_deref(), Some("nonesuch"));
    }

    /// §7.1's clamp is a render-side one: the CLI accepts any number.
    #[test]
    fn an_out_of_range_size_parses_and_is_clamped_later() {
        for value in ["1", "99999", "0"] {
            let Invocation::Run(cli) =
                parse(["exeviz", "render", "a", "--size", value]).expect("parses")
            else {
                panic!("expected a command");
            };
            let Command::Render(args) = cli.command else {
                panic!("expected `render`");
            };
            assert_eq!(args.size.to_string(), value);
        }
    }

    #[test]
    fn plates_takes_no_arguments() {
        let Invocation::Run(cli) = parse(["exeviz", "plates"]).expect("parses") else {
            panic!("expected a command");
        };
        assert!(matches!(cli.command, Command::Plates));
    }

    #[test]
    fn help_and_version_are_successes_not_errors() {
        for flag in ["--help", "--version"] {
            let Invocation::Message(text) = parse(["exeviz", flag]).expect("not a usage error")
            else {
                panic!("{flag} should print a message");
            };
            assert!(!text.is_empty());
        }
        let Invocation::Message(text) = parse(["exeviz", "features", "--help"]).expect("prints")
        else {
            panic!("subcommand help should print a message");
        };
        assert!(text.contains("--pretty"), "{text}");
    }

    #[test]
    fn everything_clap_rejects_is_a_usage_error() {
        for args in [
            vec!["exeviz"],                                            // no subcommand
            vec!["exeviz", "features"],                                // no INPUT
            vec!["exeviz", "features", "a", "--nope"],                 // unknown flag
            vec!["exeviz", "features", "a", "b"],                      // too many positionals
            vec!["exeviz", "features", "a", "--raw-salvage"],          // not wired yet (PR 17)
            vec!["exeviz", "render", "a", "b"],                        // too many positionals
            vec!["exeviz", "render", "a", "--nope"],                   // unknown flag
            vec!["exeviz", "render", "a", "--size"],                   // flag missing its value
            vec!["exeviz", "render", "a", "--size", "big"],            // not a number
            vec!["exeviz", "render", "a", "--raw-salvage"],            // not wired yet (PR 17)
            vec!["exeviz", "render", "a", "--arc-weighting"],          // missing its value
            vec!["exeviz", "render", "a", "--arc-weighting", "cubic"], // not a mode
            vec!["exeviz", "plates", "extra"],                         // takes no arguments
            vec!["exeviz", "features", "a", "--out"],                  // flag without its value
            vec!["exeviz", "fingerprint"],                             // no INPUT
            vec!["exeviz", "fingerprint", "a", "b"],                   // too many positionals
            vec!["exeviz", "fingerprint", "a", "--raw-salvage"],       // not wired yet (PR 17)
            // Identity is flag-independent (§4.4.2, §5.6), so §8.1 gives
            // `fingerprint` no discovery flag and neither does this parser.
            vec!["exeviz", "fingerprint", "a", "--no-prologue-scan"],
            vec!["exeviz", "fingerprint", "a", "--pretty"],
        ] {
            let error = usage_error(&args);
            assert_eq!(error.exit_code(), 2, "{args:?}");
        }
    }
}
