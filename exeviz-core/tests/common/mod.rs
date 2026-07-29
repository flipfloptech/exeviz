//! Shared helpers for the container integration tests.
//!
//! Fixtures are located from `CARGO_MANIFEST_DIR`, a compile-time constant —
//! not from the working directory or the environment, both of which are
//! ambient authority the determinism harness (§11.4) explicitly varies.

#![allow(dead_code)] // each test binary uses a subset

use std::path::PathBuf;

/// Absolute path of the committed `fixtures/` directory.
pub(crate) fn fixtures_dir() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../fixtures"))
}

/// Read one fixture, e.g. `elf/elf64-x86_64-dyn.elf`.
pub(crate) fn fixture(relative: &str) -> Vec<u8> {
    let path = fixtures_dir().join(relative);
    std::fs::read(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()))
}

/// Every committed fixture, as `(relative path, bytes)`, in sorted order.
///
/// The tree is walked recursively rather than by a fixed list of
/// subdirectories, so a fixture added in a new directory is swept by the
/// hostile tests without anyone remembering to widen a list. The generator
/// crate (source, plus whatever `target/` it has been built into) and the
/// README are skipped by name.
pub(crate) fn all_fixtures() -> Vec<(String, Vec<u8>)> {
    let root = fixtures_dir();
    let mut out = Vec::new();
    collect(&root, &root, &mut out);
    assert!(
        out.len() >= 20,
        "the committed corpus looks too small: {}",
        out.len()
    );
    out
}

fn collect(dir: &std::path::Path, root: &std::path::Path, out: &mut Vec<(String, Vec<u8>)>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("listing {}: {e}", dir.display()))
        .map(|e| e.expect("directory entry").path())
        .collect();
    entries.sort();
    for path in entries {
        let rel = path
            .strip_prefix(root)
            .expect("under the fixtures root")
            .to_string_lossy()
            .replace('\\', "/");
        if rel == "generator" || rel == "README.md" {
            continue;
        }
        if path.is_dir() {
            collect(&path, root, out);
        } else {
            let bytes = fixture(&rel);
            out.push((rel, bytes));
        }
    }
}
