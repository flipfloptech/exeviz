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
//! * **`--out` is all-or-nothing**: the sidecar is written to a temporary file
//!   beside the destination and renamed into place. See [`write_file`].

use std::ffi::OsString;
use std::io::Write as _;
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};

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
    // The temporary file's name is derived from the input's digest, which the
    // sidecar already carries — see `temp_path`.
    let tag: String = features.input.file_blake3.chars().take(16).collect();
    write_sidecar(args.out.as_deref(), text.as_bytes(), &tag)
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
/// printed in **the sidecar's own spelling** — `WarningCode::as_str`, which a
/// unit test holds equal to serde's — so that reading a code out of a sidecar
/// and grepping stderr for it works, which it did not while this printed the
/// `Debug` form.
fn report_warnings(features: &Features) {
    for warning in &features.warnings {
        let code = warning.code.as_str();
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
fn write_sidecar(out: Option<&Path>, bytes: &[u8], tag: &str) -> Result<(), CliError> {
    match out {
        Some(path) => write_file(path, bytes, tag),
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

/// Write `bytes` to `path` **atomically**: into a temporary file in the same
/// directory, then `rename` into place.
///
/// A plain `fs::write` is create-truncate-then-write, so a failure partway
/// through — a full disk, an `RLIMIT_FSIZE`, a signal — leaves a truncated,
/// unparseable sidecar at the path the user named, while the process reports
/// exit 5 and walks away. That file outlives the exit code, and PR 10's
/// `render --features SIDECAR.json` reads sidecars off disk: a half-written
/// one is a corrupt input waiting to be picked up. `rename` within a
/// filesystem is atomic, so the destination either does not change at all or
/// changes to the complete document.
///
/// Two details of the temporary file are deliberate:
///
/// * **It is named from the input's digest, not the process id.** `--out`
///   wants a name no concurrent run will collide with, and the obvious
///   `.tmp-<pid>` is not available: `std::process::id` is banned by the lint
///   wall as ambient state (§10 mechanism 2), and reaching for an `#[allow]`
///   to name a scratch file would be spending the wall's credibility on
///   nothing. The first 16 hex characters of `input.file_blake3` are already
///   in hand, cost nothing, and separate any two runs that could disagree
///   about the contents.
/// * **It is created with `create_new`.** Two runs of the *same* input into
///   the same destination therefore cannot interleave writes into one
///   temporary: the second fails cleanly, leaving the destination untouched,
///   rather than producing a file that is a mixture. The cost is that a
///   temporary orphaned by a killed process blocks a later identical run, so
///   that error says which file to delete.
///
/// # Errors
/// [`CliError::Output`] (exit 5) for any failure, with the temporary removed
/// on a best-effort basis.
fn write_file(path: &Path, bytes: &[u8], tag: &str) -> Result<(), CliError> {
    let path = &resolve_symlink(path);
    // Two destinations must not be renamed over, and neither has anything to
    // corrupt: a device or FIFO (`--out /dev/null`, `--out /dev/stdout`, a
    // named pipe a script is reading) holds no persistent document, and
    // replacing the node with a regular file would be a considerably worse
    // outcome than a short write. Anything else that is not a regular file —
    // a directory, say — falls here too and fails on the write, which is the
    // same exit 5 it earned before.
    if std::fs::metadata(path).is_ok_and(|meta| !meta.file_type().is_file()) {
        return std::fs::write(path, bytes)
            .map_err(|error| CliError::Output(format!("{}: {error}", path.display())));
    }

    let temp = temp_path(path, tag);
    // Creation is separated from the write so that cleanup can be confined to
    // a temporary *this* process made: the `AlreadyExists` case is someone
    // else's file (a concurrent run, or an orphan a killed one left), and
    // deleting it would be doing to them exactly what this function exists to
    // prevent.
    let mut file = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
    {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            return Err(CliError::Output(format!(
                "{}: a temporary file for this input already exists at {} — another exeviz \
                 run is writing it, or one was killed; remove it to retry",
                path.display(),
                temp.display()
            )));
        }
        Err(error) => return Err(CliError::Output(format!("{}: {error}", path.display()))),
    };

    let written = file.write_all(bytes).and_then(|()| file.flush());
    drop(file);
    match written.and_then(|()| std::fs::rename(&temp, path)) {
        Ok(()) => Ok(()),
        Err(error) => {
            // Best effort: if this fails too there is nothing further to try,
            // and the destination is still untouched, which is the promise.
            let _ = std::fs::remove_file(&temp);
            Err(CliError::Output(format!("{}: {error}", path.display())))
        }
    }
}

/// Follow a symlinked destination to the file it names.
///
/// `fs::write` wrote *through* a symlink, and renaming into place would
/// replace the link with a regular file instead — a silent difference in
/// behavior that atomicity does not require. Resolving first keeps the old
/// semantics: the temporary lands beside the real file and replaces that.
/// A dangling link resolves to nothing and is left as the caller gave it, so
/// the write creates the target the link points at.
fn resolve_symlink(path: &Path) -> PathBuf {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => {
            std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
        }
        _ => path.to_path_buf(),
    }
}

/// `<destination>.exeviz-<tag>.tmp`, in the destination's own directory —
/// which is what makes the `rename` a rename and not a cross-filesystem copy.
fn temp_path(path: &Path, tag: &str) -> PathBuf {
    let mut name = path
        .file_name()
        .map_or_else(|| OsString::from("sidecar"), OsString::from);
    name.push(format!(".exeviz-{tag}.tmp"));
    path.with_file_name(name)
}
