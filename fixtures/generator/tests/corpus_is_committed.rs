//! The committed corpus must equal a fresh generation, byte for byte.
//!
//! This is what makes `fixtures/` trustworthy: the files in git are not
//! artifacts someone produced once on a machine nobody has any more, they are
//! the output of the generator in this tree, checked on every `cargo test`.

use std::path::PathBuf;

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

#[test]
fn no_stray_files_in_the_corpus() {
    let root = fixtures_dir();
    let expected: Vec<&str> = exeviz_fixtures::corpus().iter().map(|f| f.path).collect();
    for dir in ["elf", "pe", "malformed"] {
        let full = root.join(dir);
        let entries =
            std::fs::read_dir(&full).unwrap_or_else(|e| panic!("listing {}: {e}", full.display()));
        for entry in entries {
            let entry = entry.expect("directory entry");
            let name = entry.file_name().to_string_lossy().into_owned();
            let rel = format!("{dir}/{name}");
            assert!(
                expected.contains(&rel.as_str()),
                "{rel} is in fixtures/ but not in the generator's corpus; \
                 fixtures are generated, never hand-added"
            );
        }
    }
}
