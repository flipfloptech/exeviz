//! The committed corpus must equal a fresh generation, byte for byte.
//!
//! This is what makes `fixtures/` trustworthy: the files in git are not
//! artifacts someone produced once on a machine nobody has any more, they are
//! the output of the generator in this tree, checked on every `cargo test`.

use std::path::{Path, PathBuf};

fn fixtures_dir() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
}

#[test]
fn committed_fixtures_match_a_fresh_generation() {
    let root = fixtures_dir();
    let mut missing = Vec::new();
    let mut differing = Vec::new();

    for f in exeviz_fixtures::corpus() {
        let path = root.join(f.path);
        match std::fs::read(&path) {
            Ok(committed) => {
                if committed != f.bytes {
                    differing.push(format!(
                        "{} (committed {} bytes, generated {} bytes)",
                        f.path,
                        committed.len(),
                        f.bytes.len()
                    ));
                }
            }
            Err(_) => missing.push(f.path.to_owned()),
        }
    }

    assert!(
        missing.is_empty() && differing.is_empty(),
        "the committed corpus is stale — run\n    \
         cargo run -p exeviz-fixtures --bin exeviz-gen-fixtures\n\
         missing: {missing:?}\ndiffering: {differing:?}"
    );
}

/// Every file under `fixtures/`, relative to it, in sorted order.
///
/// A recursive walk, not a fixed list of subdirectories: a hand-added file in
/// a directory nobody thought to enumerate is exactly the case this test is
/// for, and it is what the fixed list used to miss (a `fixtures/extra/stray.bin`
/// passed). Two entries are skipped by name — the generator crate, which is
/// source rather than corpus, and the README that documents it.
fn committed_files(dir: &Path, root: &Path, out: &mut Vec<String>) {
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
            committed_files(&path, root, out);
        } else {
            out.push(rel);
        }
    }
}

#[test]
fn no_stray_files_in_the_corpus() {
    let root = fixtures_dir();
    let root = root.canonicalize().unwrap_or(root);
    let expected: Vec<&str> = exeviz_fixtures::corpus().iter().map(|f| f.path).collect();
    let mut found = Vec::new();
    committed_files(&root, &root, &mut found);

    for rel in &found {
        assert!(
            expected.contains(&rel.as_str()),
            "{rel} is in fixtures/ but not in the generator's corpus; \
             fixtures are generated, never hand-added"
        );
    }
    // Both directions: the walk must have reached every generated file, or a
    // walk that quietly stopped early would prove nothing.
    assert_eq!(
        found.len(),
        expected.len(),
        "walked {found:?} but the corpus declares {expected:?}"
    );
}
