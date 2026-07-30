//! `exeviz features` (design §8.1, §8.2) — analyze a binary, write its
//! sidecar.
//!
//! The subcommand is three steps and four failure modes, and every one of the
//! four is a row of §8.3: the read (row 3), the analysis (row 3 for a file
//! that is not a container, row 4 for an invariant violation), and the write
//! (row 5). Warnings are neither: they are data (§3.7), echoed to stderr and
//! leaving the exit code at 0. The first three are [`crate::analyze`]'s, which
//! `fingerprint` shares; what is left here is `--out`, and `--out` is the
//! interesting half.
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
//!   beside the destination and renamed into place. See
//!   [`crate::outfile::write_file`].

use std::path::Path;

use exeviz_core::analysis;
use exeviz_core::discovery;

use crate::analyze;
use crate::cli::FeaturesArgs;
use crate::error::CliError;
use crate::outfile;

/// Run the subcommand.
///
/// # Errors
/// [`CliError`], already carrying its §8.3 row.
pub(crate) fn run(args: &FeaturesArgs) -> Result<(), CliError> {
    let input = args.input.as_path();
    let data = analyze::read(input)?;

    let features = analyze::analyze(&data, input, analysis_options(args))?;
    analyze::report_warnings(&features);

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

/// Write the sidecar to `--out` or to stdout.
///
/// # Errors
/// [`CliError::Output`] (exit 5) for any write failure — a missing parent
/// directory, a path that is a directory, a full disk, a closed pipe.
fn write_sidecar(out: Option<&Path>, bytes: &[u8], tag: &str) -> Result<(), CliError> {
    match out {
        Some(path) => outfile::write_file(path, bytes, tag),
        None => analyze::write_stdout(bytes),
    }
}
