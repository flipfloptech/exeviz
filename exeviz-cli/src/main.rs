//! `exeviz` — command-line front end.
//!
//! Role (design §2.1): this crate owns argument parsing, subcommand wiring,
//! exit codes (§8.3), and stderr reporting. It contains no analysis and no
//! rendering logic; all access goes through `exeviz-core` and `exeviz-render`
//! (§2.3). Clap errors are remapped onto the §8.3 exit-code table by us
//! (`try_parse`, never `Error::exit`), so a clap upgrade cannot reshuffle
//! codes.
//!
//! Nothing is wired yet: PR 1 is workspace scaffolding. The `features`
//! subcommand lands in PR 4 and `render` in PR 10.

/// Usage error (design §8.3, row 2) — the only outcome available until
/// subcommands are wired.
const EXIT_USAGE: u8 = 2;

fn main() -> std::process::ExitCode {
    eprintln!(
        "exeviz {}: no subcommands are wired yet (see docs/DESIGN.md §8).",
        env!("CARGO_PKG_VERSION")
    );
    std::process::ExitCode::from(EXIT_USAGE)
}
