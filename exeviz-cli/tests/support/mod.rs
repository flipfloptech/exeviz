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

/// §11.3's fast set — four fixtures, every plate, every PR, every triple.
///
/// The sparse fixture is here for two reasons at once: it is the flatness
/// gate's primary input and it is the only fixture in the population regime
/// §7.2.3 is about (§11.1).
///
/// **Declared once, here, because four test binaries now key off it** —
/// `golden_images` (the pixel and provenance tables), `render_cli` (§11.4's
/// fast determinism leg), and the orrery's and cartography's corpus tests.
/// It used to be copied into each of them, and a copied list that stops
/// matching §11.3 keeps testing the old four while saying it tests the fast
/// set (review R4). `tests/support/` is compiled into every one of those
/// binaries already, which is why the list can live here and the plates'
/// own fixture lists — which are choices about *that plate*, not about
/// §11.3 — stay where they are.
pub(crate) const FAST_FIXTURES: [&str; 4] = [
    "elf/elf64-x86_64-dyn.elf",
    "elf/elf64-x86_64-codegen.elf",
    "elf/elf64-x86_64-sparse.elf",
    "pe/pe64-x86_64.exe",
];

/// §12.3's size obligation, as a declared list of witnesses.
///
/// > **a plate whose report can differ between two canvas sizes must have
/// > provenance goldens at every size where the answer differs.** §11.3's
/// > provenance table is keyed by `(plate, size, fixture)`, so it can carry a
/// > row per size; what it cannot do is notice that the row proving the
/// > *other* answer was never committed.
///
/// This list is what turns that from a thing an author must remember into a
/// thing the table holds. Each entry names a plate and the fixture whose
/// `exeviz:caps` value **differs between 512² and 2048²**; the plan renders it
/// at both sizes and the provenance table carries both rows, so a reader sees
/// the pair rather than having to infer that one of them exists.
///
/// The orrery is the first and so far only entry, and it is here because
/// §12.3 wrote its cap that way: "1.1 M stipple candidates per 2048², **scaled
/// by area**" is a budget on render cost, while what the plate asks for is a
/// function of the subject's class-run count — so the answer crosses over
/// between the two sizes across a sixteen-fold band of subjects, and the
/// sparse fixture sits inside it.
///
/// **Completeness is the plate's job, not this list's**, and the plate owes a
/// test for it: `orrery_corpus.rs`'s
/// `every_fixture_whose_cap_report_varies_with_size_is_a_declared_witness`
/// drives every fast-set fixture through `orrery::describe` at both sizes —
/// which costs no rasterising — and fails if one is missing from here.
pub(crate) const CAP_SIZE_WITNESSES: [(&str, &str); 1] =
    [("orrery", "elf/elf64-x86_64-sparse.elf")];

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
