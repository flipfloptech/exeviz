//! `exeviz` — command-line front end.
//!
//! Role (design §2.1): this crate owns argument parsing, subcommand wiring,
//! exit codes (§8.3), and stderr reporting. It contains no analysis and no
//! rendering logic; all access goes through `exeviz-core` and `exeviz-render`
//! (§2.3). Clap errors are remapped onto the §8.3 exit-code table by us
//! ([`cli::parse`], `try_parse_from`, never `Error::exit`), so a clap upgrade
//! cannot reshuffle codes.
//!
//! Four subcommands are wired: `render`, `features`, `fingerprint` and
//! `plates` (§8.1). `diff` lands with PR 16; `cli.rs` records which flags
//! belong to which, and which two §8.1 lists that this build does not accept
//! yet.
//!
//! # The three channels
//!
//! * **stdout** carries the payload and nothing else (§8.3) — the sidecar, or
//!   the text of `--help`/`--version`.
//! * **stderr** carries warnings (§3.7 — data, never a failure) and error
//!   reports.
//! * **the exit code** carries the §8.3 row, and is the only thing a script
//!   has to read.

mod analyze;
mod cli;
mod error;
mod features;
mod fingerprint;
mod outfile;
mod plates;
mod render;

use cli::{Command, Invocation};
use error::{CliError, EXIT_SUCCESS};

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::from(EXIT_SUCCESS),
        Err(error) => {
            error.report();
            std::process::ExitCode::from(error.exit_code())
        }
    }
}

fn run() -> Result<(), CliError> {
    match cli::parse(std::env::args_os())? {
        Invocation::Message(text) => print_message(&text),
        Invocation::Run(parsed) => match parsed.command {
            Command::Render(args) => render::run(&args),
            Command::Features(args) => features::run(&args),
            Command::Fingerprint(args) => fingerprint::run(&args),
            Command::Plates => plates::run(),
        },
    }
}

/// `--help` and `--version` output: stdout, exit 0 (§8.3 row 0).
///
/// A failed write is still an output error — a closed pipe is exit 5, not a
/// silent success.
fn print_message(text: &str) -> Result<(), CliError> {
    use std::io::Write as _;
    let stdout = std::io::stdout();
    let mut handle = stdout.lock();
    write!(handle, "{text}")
        .and_then(|()| handle.flush())
        .map_err(|error| CliError::Output(format!("standard output: {error}")))
}
