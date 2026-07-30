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
//! §8.1 lists five subcommands and this crate wires two: `features` and
//! `fingerprint`. The rest land with their producers (`render` and `plates` in
//! PR 10, `diff` in PR 16), and so does one flag both of the wired ones list:
//! `--raw-salvage` selects the salvage pipeline (PR 17). It is not accepted
//! today, and that is deliberate — accepting a flag that changes nothing would
//! be a quieter lie than rejecting one that is not implemented.
//! `--no-prologue-scan` *is* wired on `features`, because discovery phase 2 now
//! exists — and is deliberately **not** on `fingerprint`, which §8.1 does not
//! give it: identity is flag-independent (§4.4.2, §5.6), so a flag that could
//! only ever produce the same output would advertise the opposite.

use std::ffi::OsString;
use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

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
    /// Analyze a binary and emit its canonical `Features` sidecar.
    Features(FeaturesArgs),
    /// Print a binary's fingerprint, sketch and identity kind.
    Fingerprint(FingerprintArgs),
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
            vec!["exeviz"],                                      // no subcommand
            vec!["exeviz", "features"],                          // no INPUT
            vec!["exeviz", "features", "a", "--nope"],           // unknown flag
            vec!["exeviz", "features", "a", "b"],                // too many positionals
            vec!["exeviz", "render", "a"],                       // not wired yet (PR 10)
            vec!["exeviz", "features", "a", "--raw-salvage"],    // not wired yet (PR 17)
            vec!["exeviz", "features", "a", "--out"],            // flag without its value
            vec!["exeviz", "fingerprint"],                       // no INPUT
            vec!["exeviz", "fingerprint", "a", "b"],             // too many positionals
            vec!["exeviz", "fingerprint", "a", "--raw-salvage"], // not wired yet (PR 17)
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
