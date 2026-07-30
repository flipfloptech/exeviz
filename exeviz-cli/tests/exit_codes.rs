//! §11.10 — exit-code pinning for every process-reachable row of §8.3.
//!
//! This is the guard for the clap `try_parse` remap (§8.3): clap's own exit
//! conventions have shifted across major versions, and the only thing keeping
//! them out of exeviz's table is that we translate every outcome ourselves.
//! Canned invocations here assert the exact code.
//!
//! Rows reachable with `features` and `fingerprint`: **0, 2, 3 and 5**. Row 5
//! is a JSON write failure, which §8.3 defines as "cannot write PNG/JSON" and
//! is therefore reachable before any renderer exists (`fingerprint` has no
//! `--out`, so it reaches row 5 only through a closed stdout, which no canned
//! invocation can produce). Row 4 is unreachable by any
//! canned invocation in a correct build — that is what the row *means* — and
//! is pinned instead by a unit test on the mapping function
//! (`exeviz-cli/src/error.rs`). The render-specific invocations join this file
//! when PR 10 wires `render`.

mod support;

use support::{assert_exit, fixture, scratch};

/// Row 0 — success. Warnings are data (§3.7) and do not change it.
#[test]
fn row_0_success() {
    let elf = fixture("elf/elf64-x86_64-dyn.elf");
    let output = assert_exit(&["features", elf.to_str().expect("utf-8 path")], 0);
    assert!(
        output.stdout.starts_with(b"{\"format_version\":"),
        "stdout must carry the canonical sidecar and nothing else (§8.3)"
    );

    // A fixture whose tables are malformed still succeeds: §9.1 degrades,
    // warns and continues, and the warnings go to stderr.
    let clamped = fixture("malformed/elf64-section-past-eof.elf");
    let output = assert_exit(&["features", clamped.to_str().expect("utf-8 path")], 0);
    let stderr = String::from_utf8_lossy(&output.stderr);
    // The code is echoed in the sidecar's own spelling, so what a reader greps
    // out of the JSON matches what they grep out of stderr.
    assert!(stderr.contains("warning: section_clamped"), "{stderr}");
    assert!(
        !String::from_utf8_lossy(&output.stdout).contains("warning:"),
        "warnings never touch stdout (§8.3)"
    );

    // §8.2's analysis flag: accepted, and it changes the sidecar (fewer
    // functions) without changing the exit code or the shape of the output.
    let elf_path = elf.to_str().expect("utf-8 path");
    let full = assert_exit(&["features", elf_path], 0);
    let no_scan = assert_exit(&["features", elf_path, "--no-prologue-scan"], 0);
    assert!(no_scan.stdout.starts_with(b"{\"format_version\":"));
    assert!(
        String::from_utf8_lossy(&no_scan.stdout).contains("\"prologue_scan_enabled\":false"),
        "the sidecar records the flag (§3.2)"
    );
    assert!(String::from_utf8_lossy(&full.stdout).contains("\"prologue_scan_enabled\":true"));

    // §8.1's `fingerprint`: the identity block, and nothing else, on stdout.
    let output = assert_exit(&["fingerprint", elf_path], 0);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.starts_with("kind: semantic\nfingerprint: "),
        "{stdout}"
    );
    assert_eq!(stdout.lines().count(), 4, "§8.2's four fields: {stdout}");
    let json = assert_exit(&["fingerprint", elf_path, "--json"], 0);
    let json = String::from_utf8_lossy(&json.stdout);
    assert!(json.starts_with("{\"kind\":\"semantic\","), "{json}");
    // It is a projection of the sidecar, so the two agree field for field.
    let sidecar = String::from_utf8_lossy(&full.stdout);
    let fingerprint = stdout
        .lines()
        .nth(1)
        .and_then(|line| line.strip_prefix("fingerprint: "))
        .expect("the second line is the fingerprint");
    assert!(
        sidecar.contains(&format!("\"fingerprint\":\"{fingerprint}\"")),
        "`fingerprint` and `features` disagree"
    );

    // `--help` and `--version` are successful invocations, whatever clap calls
    // them internally, and their text is the payload — so it goes to stdout.
    for args in [
        vec!["--help"],
        vec!["--version"],
        vec!["features", "--help"],
        vec!["fingerprint", "--help"],
    ] {
        let output = assert_exit(&args, 0);
        assert!(!output.stdout.is_empty(), "{args:?} printed nothing");
        assert!(output.stderr.is_empty(), "{args:?} wrote to stderr");
    }
}

/// Row 2 — usage errors. Every one of these is clap rejecting the invocation,
/// which is exactly the path the remap owns.
#[test]
fn row_2_usage() {
    let elf = fixture("elf/elf64-x86_64-dyn.elf");
    let path = elf.to_str().expect("utf-8 path");
    for args in [
        vec![],                                  // no subcommand
        vec!["features"],                        // no INPUT
        vec!["features", path, "--nonesuch"],    // unknown flag
        vec!["features", path, path],            // a second positional
        vec!["features", path, "--out"],         // a flag missing its value
        vec!["fingerprint"],                     // no INPUT
        vec!["fingerprint", path, path],         // a second positional
        vec!["fingerprint", path, "--nonesuch"], // unknown flag
        // §8.1 gives `fingerprint` no discovery flag, because identity cannot
        // depend on one (§4.4.2, §5.6).
        vec!["fingerprint", path, "--no-prologue-scan"],
        vec!["fingerprint", path, "--raw-salvage"], // PR 17
        vec!["render", path],                       // PR 10
        vec!["diff", path, path],                   // PR 16
        vec!["plates"],                             // PR 10
        vec!["features", path, "--raw-salvage"],    // PR 17
    ] {
        let output = assert_exit(&args, 2);
        assert!(
            output.stdout.is_empty(),
            "{args:?}: a usage error must not write to stdout (§8.3)"
        );
        assert!(!output.stderr.is_empty(), "{args:?}: silent usage error");
    }
}

/// Row 3 — input errors: unreadable, empty, or not a container (§9.1).
#[test]
fn row_3_input() {
    let missing = scratch("row3").join("does-not-exist.bin");
    let directory = fixture("elf");
    for path in [
        missing,
        directory,
        fixture("malformed/empty.bin"),
        fixture("malformed/not-a-container.bin"),
    ] {
        let path = path.to_str().expect("utf-8 path").to_owned();
        for subcommand in ["features", "fingerprint"] {
            let output = assert_exit(&[subcommand, &path], 3);
            assert!(
                output.stdout.is_empty(),
                "{subcommand} {path}: wrote a partial payload"
            );
            assert!(
                String::from_utf8_lossy(&output.stderr).starts_with("exeviz: "),
                "{subcommand} {path}: unprefixed error report"
            );
        }
    }
}

/// Row 5 — output errors: the sidecar could not be written.
///
/// §8.2 says the parent of `--out` must exist and that a write failure is exit
/// 5; both spellings of "unwritable path" are pinned, and neither depends on
/// file modes (a test running as root would defeat a permission-based one).
#[test]
fn row_5_output() {
    let elf = fixture("elf/elf64-x86_64-dyn.elf");
    let input = elf.to_str().expect("utf-8 path").to_owned();
    let dir = scratch("row5");

    // A parent directory that does not exist.
    let nested = dir.join("no-such-directory/sidecar.json");
    let output = assert_exit(
        &[
            "features",
            &input,
            "--out",
            nested.to_str().expect("utf-8 path"),
        ],
        5,
    );
    assert!(
        output.stdout.is_empty(),
        "row 5 must not fall back to stdout"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("no-such-directory"), "{stderr}");

    // An `--out` path that is a directory.
    assert_exit(
        &[
            "features",
            &input,
            "--out",
            dir.to_str().expect("utf-8 path"),
        ],
        5,
    );

    // And the same path, writable, succeeds — so the two above are failing for
    // the reason claimed rather than because `--out` is broken.
    let good = dir.join("sidecar.json");
    assert_exit(
        &[
            "features",
            &input,
            "--out",
            good.to_str().expect("utf-8 path"),
        ],
        0,
    );
    assert!(std::fs::metadata(&good).expect("written").len() > 0);
}

/// No invocation may die from a signal: §9.6's panics are bugs, and an abort
/// would report neither 4 nor anything else in this table.
#[test]
fn nothing_is_killed_by_a_signal() {
    let elf = fixture("elf/elf64-x86_64-dyn.elf");
    let path = elf.to_str().expect("utf-8 path");
    for args in [
        vec!["features", path],
        vec!["features", "/dev/null"],
        vec![],
    ] {
        let output = support::exeviz(&args);
        assert!(
            support::code(&output).is_some(),
            "{args:?} was killed by a signal"
        );
    }
}
