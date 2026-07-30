//! The steps every analyzing subcommand shares (design §8.3, §9.6).
//!
//! `features` and `fingerprint` differ only in what they print. Reading the
//! input, running analysis with §9.6's panic caught, echoing warnings and
//! writing to standard output are the same four things, and each one is a row
//! of §8.3 — so they live here once rather than being reimplemented per
//! subcommand, where one copy would eventually map a failure to the wrong
//! code.

use std::io::Write as _;
use std::panic::AssertUnwindSafe;
use std::path::Path;

use exeviz_core::analysis;
use exeviz_core::features::Features;

use crate::error::CliError;

/// Read the input file (§8.3 row 3).
///
/// # Errors
/// [`CliError::Input`] for anything the filesystem refuses.
pub(crate) fn read(input: &Path) -> Result<Vec<u8>, CliError> {
    std::fs::read(input).map_err(|error| CliError::Input(format!("{}: {error}", input.display())))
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
///
/// # Errors
/// [`CliError::Input`] when the file is not a container §9.1 can identify,
/// [`CliError::Internal`] when analysis panicked.
pub(crate) fn analyze(
    data: &[u8],
    input: &Path,
    options: analysis::Options,
) -> Result<Features, CliError> {
    let name = input.to_string_lossy();
    let attempt = std::panic::catch_unwind(AssertUnwindSafe(|| {
        analysis::analyze_with(data, &name, options)
    }));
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
/// printed in **the sidecar's own spelling** — `WarningCode::as_str`, which a
/// unit test holds equal to serde's — so that reading a code out of a sidecar
/// and grepping stderr for it works, which it did not while this printed the
/// `Debug` form.
pub(crate) fn report_warnings(features: &Features) {
    for warning in &features.warnings {
        let code = warning.code.as_str();
        if warning.detail.is_empty() {
            eprintln!("exeviz: warning: {code}");
        } else {
            eprintln!("exeviz: warning: {code}: {}", warning.detail);
        }
    }
}

/// Write the payload to standard output (§8.3: nothing else ever goes there).
///
/// # Errors
/// [`CliError::Output`] (exit 5) for any write failure — a closed pipe
/// included.
pub(crate) fn write_stdout(bytes: &[u8]) -> Result<(), CliError> {
    let stdout = std::io::stdout();
    let mut handle = stdout.lock();
    handle
        .write_all(bytes)
        .and_then(|()| handle.flush())
        .map_err(|error| CliError::Output(format!("standard output: {error}")))
}
