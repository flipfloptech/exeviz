//! Writes the committed fixture corpus.
//!
//! ```text
//! cargo run -p exeviz-fixtures --bin exeviz-gen-fixtures [-- <output-dir>]
//! ```
//!
//! With no argument the corpus is written to the `fixtures/` directory that
//! contains this crate, which is what "regenerate the fixtures" means. The
//! output is a pure function of this source tree: no clock, no environment, no
//! host toolchain (§10, §11.1).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

fn main() -> ExitCode {
    // `std::env::args` is the CLI's input channel and stays allowed by the
    // lint wall; environment and CWD reads do not (clippy.toml).
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() > 1 || args.first().is_some_and(|a| a == "-h" || a == "--help") {
        eprintln!("usage: exeviz-gen-fixtures [<output-dir>]");
        return ExitCode::from(2);
    }
    let out: PathBuf = match args.first() {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/..")),
    };

    match write_corpus(&out) {
        Ok(n) => {
            println!("wrote {n} fixtures to {}", out.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("exeviz-gen-fixtures: {e}");
            ExitCode::FAILURE
        }
    }
}

fn write_corpus(out: &Path) -> std::io::Result<usize> {
    let corpus = exeviz_fixtures::corpus();
    for f in &corpus {
        let path = out.join(f.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, &f.bytes)?;
    }
    Ok(corpus.len())
}
