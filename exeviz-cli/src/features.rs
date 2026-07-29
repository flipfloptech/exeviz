//! `exeviz features` (design §8.1, §8.2) — analyze a binary, write its
//! sidecar.
//!
//! The subcommand is three steps and four failure modes, and every one of the
//! four is a row of §8.3: the read (row 3), the analysis (row 3 for a file
//! that is not a container, row 4 for an invariant violation), and the write
//! (row 5). Warnings are neither: they are data (§3.7), echoed to stderr and
//! leaving the exit code at 0.
//!
//! # Output conventions
//!
//! * **Default sink is standard output.** §8.2 gives `render` a default
//!   `--out` path because a PNG in a terminal is useless; a JSON document is
//!   not, and `exeviz features x > x.json` is what a pipeline wants. Nothing
//!   but the sidecar ever reaches stdout (§8.3).
//! * **One trailing newline**, on either sink. The canonical form (§3.10) is
//!   the bytes before it; the newline is the same file convention the
//!   committed feature goldens carry, and JSON parsers ignore it — so
//!   redirecting stdout produces a file byte-identical to `--out`.

use std::io::Write as _;
use std::panic::AssertUnwindSafe;
use std::path::Path;

use exeviz_core::analysis;
use exeviz_core::features::Features;

use crate::cli::FeaturesArgs;
use crate::error::CliError;

/// Run the subcommand.
///
/// # Errors
/// [`CliError`], already carrying its §8.3 row.
pub(crate) fn run(args: &FeaturesArgs) -> Result<(), CliError> {
    let input = args.input.as_path();
    let data = std::fs::read(input)
        .map_err(|error| CliError::Input(format!("{}: {error}", input.display())))?;

    let features = analyze(&data, input)?;
    report_warnings(&features);

    let mut text = if args.pretty {
        features.to_pretty_json()
    } else {
        features.to_canonical_json()
    };
    text.push('\n');
    write_sidecar(args.out.as_deref(), text.as_bytes())
}

/// Analysis, with §9.6's panic caught so the process reports exit 4 rather
/// than the runtime's abort code.
///
/// `finalize()` panics on a structural invariant violation, and §8.3 row 4
/// says that is exit 4 with a message asking for a bug report. Catching the
/// unwind here is what turns the design's sentence into the process's
/// behavior; the default panic hook has already printed the location and the
/// bug-report text by the time this runs, so nothing is swallowed — the
/// backtrace a reporter needs is still on stderr.
///
/// This is the one place the workspace's unwinding panic strategy is
/// load-bearing rather than incidental: a profile built with `panic = "abort"`
/// would report the runtime's abort instead of row 4. Nothing sets one, and
/// §8.3 is the reason not to.
fn analyze(data: &[u8], input: &Path) -> Result<Features, CliError> {
    let name = input.to_string_lossy();
    let attempt = std::panic::catch_unwind(AssertUnwindSafe(|| analysis::analyze(data, &name)));
    match attempt {
        Ok(Ok(features)) => Ok(features),
        // §9.1: container identification is the only fatal analysis outcome,
        // and it is the user's input, not our bug.
        Ok(Err(error)) => Err(CliError::Input(format!("{}: {error}", input.display()))),
        Err(payload) => Err(CliError::Internal(panic_message(payload.as_ref()))),
    }
}

/// The message out of a caught panic payload, for the exit-4 report.
fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_owned()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "panic with a non-string payload".to_owned()
    }
}

/// Echo the sidecar's warnings to stderr in canonical order (§3.7).
///
/// Warnings never change the exit code and never touch stdout. The code is
/// printed in its Rust spelling (`SectionClamped`) rather than its serialized
/// one (`section_clamped`): the two differ only in case convention, and
/// rendering the serialized form would mean parsing JSON here — `serde_json`
/// is not among the three dependencies §2.3 allows this crate, and adding it
/// to spell a warning would trade a real boundary for a cosmetic one.
fn report_warnings(features: &Features) {
    for warning in &features.warnings {
        let code = format!("{:?}", warning.code);
        if warning.detail.is_empty() {
            eprintln!("exeviz: warning: {code}");
        } else {
            eprintln!("exeviz: warning: {code}: {}", warning.detail);
        }
    }
}

/// Write the sidecar to `--out` or to stdout.
///
/// # Errors
/// [`CliError::Output`] (exit 5) for any write failure — a missing parent
/// directory, a path that is a directory, a full disk, a closed pipe.
fn write_sidecar(out: Option<&Path>, bytes: &[u8]) -> Result<(), CliError> {
    match out {
        Some(path) => std::fs::write(path, bytes)
            .map_err(|error| CliError::Output(format!("{}: {error}", path.display()))),
        None => {
            let stdout = std::io::stdout();
            let mut handle = stdout.lock();
            handle
                .write_all(bytes)
                .and_then(|()| handle.flush())
                .map_err(|error| CliError::Output(format!("standard output: {error}")))
        }
    }
}
