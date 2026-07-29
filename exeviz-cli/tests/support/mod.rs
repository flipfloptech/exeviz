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

/// The committed fixture corpus (§11.1).
pub(crate) fn fixture(relative: &str) -> PathBuf {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../fixtures")).join(relative)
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
