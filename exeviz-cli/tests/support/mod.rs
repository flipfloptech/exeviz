//! Shared helpers for the CLI integration tests.
//!
//! Paths come from compile-time constants (`CARGO_MANIFEST_DIR`,
//! `CARGO_BIN_EXE_exeviz`, `CARGO_TARGET_TMPDIR`), never from the working
//! directory or the environment: §11.4 varies both deliberately, so a test
//! that read them would be testing itself.

// Each test binary uses a subset of these helpers.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// The `exeviz` binary under test, built by cargo for this test target.
pub(crate) const EXEVIZ: &str = env!("CARGO_BIN_EXE_exeviz");

/// The token that replaces `tool_version` before a golden comparison (§11.2).
///
/// Image goldens normalize it for the same reason feature goldens do, and the
/// reason is sharper here: `exeviz:tool_version` is a PNG `tEXt` chunk
/// (§7.4.4), so without normalization cutting a release would change every
/// image golden's bytes with no `PLATE_VERSION` or `ANALYSIS_VERSION` bump —
/// which §11.9's CI rule would then have to be taught to forgive.
pub(crate) const GOLDEN_TOOL_VERSION: &str = "0.0.0-golden";

/// The committed fixture corpus (§11.1).
pub(crate) fn fixture(relative: &str) -> PathBuf {
    fixtures_dir().join(relative)
}

/// Absolute path of the committed `fixtures/` directory.
pub(crate) fn fixtures_dir() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../fixtures"))
}

/// Every committed fixture as a `fixtures/`-relative path, sorted.
///
/// Walked rather than listed, so a fixture added in a new directory joins the
/// image goldens and the determinism sweep without anyone remembering to widen
/// a list — the same rule `exeviz-core`'s `tests/common` applies to the
/// analysis sweeps. The generator crate and the README are skipped by name.
pub(crate) fn all_fixtures() -> Vec<String> {
    let root = fixtures_dir();
    let mut found = Vec::new();
    collect_fixtures(&root, &root, &mut found);
    found.sort();
    assert!(
        found.len() >= 20,
        "the committed corpus looks too small: {}",
        found.len()
    );
    found
}

fn collect_fixtures(directory: &Path, root: &Path, found: &mut Vec<String>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(directory)
        .unwrap_or_else(|error| panic!("listing {}: {error}", directory.display()))
        .map(|entry| entry.expect("directory entry").path())
        .collect();
    entries.sort();
    for path in entries {
        let relative = path
            .strip_prefix(root)
            .expect("under the fixtures root")
            .to_string_lossy()
            .replace('\\', "/");
        if relative == "generator" || relative == "README.md" {
            continue;
        }
        if path.is_dir() {
            collect_fixtures(&path, root, found);
        } else {
            found.push(relative);
        }
    }
}

/// A per-test scratch directory under cargo's target tmpdir, created fresh.
pub(crate) fn scratch(name: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap_or_else(|error| panic!("creating {path:?}: {error}"));
    path
}

/// Run `exeviz` with the given arguments.
pub(crate) fn exeviz(args: &[&str]) -> Output {
    Command::new(EXEVIZ)
        .args(args)
        .output()
        .unwrap_or_else(|error| panic!("running {EXEVIZ} {args:?}: {error}"))
}

/// The exit code of a run, or `None` if a signal killed it — which would
/// itself be a §9.6 failure, so callers say so rather than unwrapping blindly.
pub(crate) fn code(output: &Output) -> Option<i32> {
    output.status.code()
}

/// Assert an invocation's exit code, quoting stderr when it disagrees.
pub(crate) fn assert_exit(args: &[&str], expected: i32) -> Output {
    let output = exeviz(args);
    assert_eq!(
        code(&output),
        Some(expected),
        "exeviz {args:?}\n--- stderr ---\n{}\n--- stdout ({} bytes) ---",
        String::from_utf8_lossy(&output.stderr),
        output.stdout.len()
    );
    output
}
