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
pub(crate) fn all_fixtures() -> Vec<(String, Vec<u8>)> {
    let root = fixtures_dir();
    let mut out = Vec::new();
    for dir in ["elf", "pe", "malformed"] {
        let full = root.join(dir);
        let mut names: Vec<String> = std::fs::read_dir(&full)
            .unwrap_or_else(|e| panic!("listing {}: {e}", full.display()))
            .map(|e| {
                e.expect("directory entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        for name in names {
            let rel = format!("{dir}/{name}");
            let bytes = fixture(&rel);
            out.push((rel, bytes));
        }
    }
    assert!(
        out.len() >= 20,
        "the committed corpus looks too small: {}",
        out.len()
    );
    out
}
