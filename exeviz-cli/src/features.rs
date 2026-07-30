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
use exeviz_core::discovery;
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

    let features = analyze(&data, input, analysis_options(args))?;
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

/// The §8.2 flags this subcommand accepts, as analysis options.
///
/// One flag, and it governs discovery phase 2 alone (§4.4.3): the picture
/// changes, identity does not (§4.4.2).
fn analysis_options(args: &FeaturesArgs) -> analysis::Options {
    analysis::Options {
        discovery: discovery::Options {
            prologue_scan: !args.no_prologue_scan,
        },
    }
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
fn analyze(data: &[u8], input: &Path, options: analysis::Options) -> Result<Features, CliError> {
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
/// # What write-and-rename changes about permissions
///
/// Replacing a file is not the same operation as writing one, and the
/// difference is visible three ways. All three are deliberate:
///
/// * **The destination's directory must be writable**, where a truncating
///   write needed only the file to be. This is the standard cost of atomicity
///   — git, dpkg and every editor pay it — and it is worth a corrupt sidecar
///   never existing. `--out`'s help says so.
/// * **A write-protected destination is refused**, rather than silently
///   replaced. `rename` needs no permission on the file it replaces, so
///   atomicity would quietly make a mode-444 sidecar overwritable where
///   `fs::write` returned `EACCES`. Marking a file read-only is how a user
///   says "not this one", and losing that to an implementation detail is not
///   a trade worth making, so the mode is checked before anything is written.
///   (One divergence, and it is the safe direction: `root` may write a 444
///   file, and here is refused with everyone else.)
/// * **The destination's mode is preserved.** A fresh temporary is created at
///   `0666 & ~umask`, so without this a sidecar deliberately tightened to 600
///   would come back 644 — exeviz silently widening permissions on the user's
///   file, which is the one behavior in this function with a security flavour
///   rather than a convenience one.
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
    let existing = std::fs::metadata(path).ok();
    if existing
        .as_ref()
        .is_some_and(|meta| !meta.file_type().is_file())
    {
        return std::fs::write(path, bytes)
            .map_err(|error| CliError::Output(format!("{}: {error}", path.display())));
    }
    // `rename` would not consult the victim's mode; `fs::write` did, and a
    // read-only file is a deliberate statement. Checked before the temporary
    // exists, so a refusal leaves nothing behind.
    if let Some(meta) = &existing {
        if meta.permissions().readonly() {
            return Err(CliError::Output(format!(
                "{}: destination is write-protected",
                path.display()
            )));
        }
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

    let written = file
        .write_all(bytes)
        .and_then(|()| file.flush())
        .and_then(|()| {
            // Carry the destination's mode onto its replacement, so a sidecar
            // the user tightened stays tightened. Only when there is a
            // destination to copy from: a new file keeps `0666 & ~umask`,
            // which is what a plain write would have given it.
            match &existing {
                Some(meta) => file.set_permissions(meta.permissions()),
                None => Ok(()),
            }
        });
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

/// How many symlink hops `resolve_symlink` will follow before giving up.
///
/// Well past anything deliberate; the point is that a link loop terminates.
const MAX_SYMLINK_HOPS: usize = 8;

/// Follow a symlinked destination to the file it names, whether or not that
/// file exists yet.
///
/// **The chosen behavior is to write through the link, never to replace it** —
/// which is what `fs::write` did, and what `>` does. A symlink at `--out` is
/// the user saying "put it over there"; renaming a temporary onto the link
/// would instead delete the link and leave 1.4 MB where the link used to be,
/// which is a surprising way to lose a deliberate arrangement.
///
/// This walks the chain by hand rather than using `fs::canonicalize`, because
/// canonicalize requires the *final target to exist* — and the case that
/// distinguishes the two behaviors is exactly a dangling link, `ln -s
/// /mnt/big/x.json ./x.json` before `x.json` is written. Hand-walking resolves
/// that to `/mnt/big/x.json`, so the temporary lands beside the intended file
/// and the link survives. A relative target is joined against the link's own
/// directory, as the kernel does.
///
/// Two fallbacks, both returning the caller's path so the failure surfaces as
/// an ordinary write error naming what the user typed: an unreadable link, and
/// a chain longer than [`MAX_SYMLINK_HOPS`] (a loop, which the OS would answer
/// with `ELOOP`).
fn resolve_symlink(path: &Path) -> PathBuf {
    let mut current = path.to_path_buf();
    for _ in 0..MAX_SYMLINK_HOPS {
        let is_symlink =
            std::fs::symlink_metadata(&current).is_ok_and(|meta| meta.file_type().is_symlink());
        if !is_symlink {
            return current;
        }
        let Ok(target) = std::fs::read_link(&current) else {
            return path.to_path_buf();
        };
        current = if target.is_absolute() {
            target
        } else {
            current
                .parent()
                .map_or(target.clone(), |directory| directory.join(&target))
        };
    }
    path.to_path_buf()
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
