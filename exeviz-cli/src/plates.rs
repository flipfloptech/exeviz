//! `exeviz plates` (design §8.1, §8.2).
//!
//! > `plates`: one line per registered plate: `id \t version \t description`
//! > (from `Plate::description()`).
//!
//! The list is `exeviz-render`'s static, ordered registry (§7.1), printed in
//! registry order — which is also the order §8.2's default `--plate` picks
//! from. Nothing here filters or sorts: the order *is* information, and a
//! plate missing from this output is a plate `--plate` will refuse.

use std::io::Write as _;

use exeviz_render::plates;

use crate::error::CliError;

/// Run the subcommand.
///
/// # Errors
/// [`CliError::Output`] (exit 5) if standard output cannot be written — a
/// closed pipe is an output error, not a silent success.
pub(crate) fn run() -> Result<(), CliError> {
    let mut text = String::new();
    for plate in plates::all() {
        text.push_str(&format!(
            "{}\t{}\t{}\n",
            plate.id(),
            plate.version(),
            plate.description()
        ));
    }
    let stdout = std::io::stdout();
    let mut handle = stdout.lock();
    handle
        .write_all(text.as_bytes())
        .and_then(|()| handle.flush())
        .map_err(|error| CliError::Output(format!("standard output: {error}")))
}
