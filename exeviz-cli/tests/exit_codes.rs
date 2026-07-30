//! §11.10 — exit-code pinning for every process-reachable row of §8.3.
//!
//! This is the guard for the clap `try_parse` remap (§8.3): clap's own exit
//! conventions have shifted across major versions, and the only thing keeping
//! them out of exeviz's table is that we translate every outcome ourselves.
//! Canned invocations here assert the exact code.
//!
//! Every process-reachable row is **0, 2, 3 and 5**, and with PR 10 wiring
//! `render` and `plates` the table is now covered by *all four* subcommands
//! rather than by the two analysis ones: PR 4 pinned the `features` and
//! `fingerprint` invocations, and the render-specific ones below complete
//! §11.10's "every process-reachable row".
//!
//! The render rows matter beyond arithmetic parity with §8.3, because `render`
//! is the first subcommand whose *usage* rules are exeviz's rather than clap's:
//! §8.2's mutually exclusive flag combinations and the unknown-plate case are
//! rejected by `render.rs`, not by the parser, so nothing but a test like this
//! holds them at exit 2.
//!
//! Row 4 is unreachable by any canned invocation in a correct build — that is
//! what the row *means* — and is pinned instead by a unit test on the mapping
//! function (`exeviz-cli/src/error.rs`).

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

    // §8.1's `plates`: the registry, one line per plate, on stdout.
    let output = assert_exit(&["plates"], 0);
    let listing = String::from_utf8_lossy(&output.stdout);
    assert!(listing.contains("tapestry\t1\t"), "{listing}");
    assert!(output.stderr.is_empty());

    // §8.2's `--arc-weighting`: accepted with any plate selection, including
    // one that ignores it, and valid from a sidecar. Both spellings, because
    // refusing the *default* spelled explicitly is what this used to do.
    let directory = scratch("row0-arc-weighting");
    for mode in ["sqrt", "proportional"] {
        assert_exit(
            &[
                "render",
                elf_path,
                "--size",
                "512",
                "--arc-weighting",
                mode,
                "--out",
                directory
                    .join(format!("{mode}.png"))
                    .to_str()
                    .expect("utf-8 path"),
            ],
            0,
        );
    }

    // §8.1's `render`, both input modes — a binary, and a sidecar with no
    // binary read at all (§8.2, invariant B1).
    let directory = scratch("row0-render");
    let png = directory.join("row0.png");
    let sidecar = directory.join("row0.json");
    assert_exit(
        &[
            "render",
            elf_path,
            "--size",
            "512",
            "--out",
            png.to_str().expect("utf-8 path"),
            "--emit-features",
            sidecar.to_str().expect("utf-8 path"),
        ],
        0,
    );
    assert!(std::fs::metadata(&png).expect("written").len() > 0);
    let from_sidecar = directory.join("row0-sidecar.png");
    let output = assert_exit(
        &[
            "render",
            "--features",
            sidecar.to_str().expect("utf-8 path"),
            "--size",
            "512",
            "--out",
            from_sidecar.to_str().expect("utf-8 path"),
        ],
        0,
    );
    assert!(
        output.stdout.is_empty(),
        "render writes a file, never stdout (§8.3)"
    );

    // `--help` and `--version` are successful invocations, whatever clap calls
    // them internally, and their text is the payload — so it goes to stdout.
    for args in [
        vec!["--help"],
        vec!["--version"],
        vec!["features", "--help"],
        vec!["fingerprint", "--help"],
        vec!["render", "--help"],
        vec!["plates", "--help"],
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
        vec!["diff", path, path],                   // PR 16
        vec!["features", path, "--raw-salvage"],    // PR 17
        // --- render (§8.2) ---
        vec!["render"],                               // neither INPUT nor --features
        vec!["render", path, "--features", "s.json"], // mutually exclusive
        vec!["render", path, path],                   // a second positional
        vec!["render", path, "--nonesuch"],           // unknown flag
        vec!["render", path, "--size"],               // a flag missing its value
        vec!["render", path, "--size", "large"],      // not a number
        vec!["render", path, "--plate", "nonesuch"],  // unknown plate
        vec!["render", path, "--plate", "mandala"],   // registered in PR 11
        vec!["render", path, "--raw-salvage"],        // PR 17
        vec!["render", path, "--arc-weighting"],      // flag missing its value
        vec!["render", path, "--arc-weighting", "cubic"], // not a documented mode
        vec!["plates", "extra"],                      // takes no arguments
    ] {
        let output = assert_exit(&args, 2);
        assert!(
            output.stdout.is_empty(),
            "{args:?}: a usage error must not write to stdout (§8.3)"
        );
        assert!(!output.stderr.is_empty(), "{args:?}: silent usage error");
    }

    // §8.2's remaining render exclusions need a sidecar that exists, so that
    // the rejection is the *combination* and not a missing file (which would
    // be row 3 and would pass this test for the wrong reason).
    let directory = scratch("row2-render");
    let sidecar = directory.join("row2.json");
    assert_exit(
        &[
            "features",
            path,
            "--out",
            sidecar.to_str().expect("utf-8 path"),
        ],
        0,
    );
    let sidecar = sidecar.to_str().expect("utf-8 path").to_owned();
    for args in [
        vec![
            "render",
            "--features",
            &sidecar,
            "--emit-features",
            "e.json",
        ],
        vec!["render", "--features", &sidecar, "--no-prologue-scan"],
        vec![
            "render",
            "--features",
            &sidecar,
            "--plate",
            "all",
            "--out",
            "one-file.png",
        ],
    ] {
        let output = assert_exit(&args, 2);
        assert!(output.stdout.is_empty(), "{args:?}");
        assert!(!output.stderr.is_empty(), "{args:?}");
    }

    // …and the same sidecar renders fine on its own, so the three above are
    // failing for the reason claimed.
    assert_exit(
        &[
            "render",
            "--features",
            &sidecar,
            "--size",
            "512",
            "--out",
            directory.join("ok.png").to_str().expect("utf-8 path"),
        ],
        0,
    );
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

    // `render` shares those three, and adds two of its own: a sidecar that is
    // not one, and a sidecar from a schema shape this build does not read
    // (§8.2 — "sidecar format_version mismatch is an input error").
    let directory = scratch("row3-render");
    for path in [
        fixture("malformed/empty.bin"),
        fixture("malformed/not-a-container.bin"),
        directory.join("absent.elf"),
    ] {
        let path = path.to_str().expect("utf-8 path").to_owned();
        assert_exit(&["render", &path, "--size", "512"], 3);
    }

    let not_a_sidecar = directory.join("prose.json");
    std::fs::write(&not_a_sidecar, b"this is not JSON at all\n").expect("scratch write");
    let future = directory.join("future.json");
    std::fs::write(&future, br#"{"format_version":99}"#).expect("scratch write");
    let absent = directory.join("absent.json");
    for path in [&not_a_sidecar, &future, &absent] {
        let output = assert_exit(
            &["render", "--features", path.to_str().expect("utf-8 path")],
            3,
        );
        assert!(output.stdout.is_empty());
    }
    // The version mismatch says which version it found, not a serde field error.
    let output = assert_exit(
        &["render", "--features", future.to_str().expect("utf-8 path")],
        3,
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("format_version 99"), "{stderr}");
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

    // §8.3 row 5 is "cannot write PNG/JSON", and PR 10 supplies the PNG half:
    // a `--out` whose parent does not exist, and an `--emit-features` that
    // cannot be written even though the PNG could.
    let nested = dir.join("no-such-directory/plate.png");
    let output = assert_exit(
        &[
            "render",
            &input,
            "--size",
            "512",
            "--out",
            nested.to_str().expect("utf-8 path"),
        ],
        5,
    );
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("no-such-directory"),
        "the report must name the path"
    );

    let png = dir.join("emitted.png");
    assert_exit(
        &[
            "render",
            &input,
            "--size",
            "512",
            "--out",
            png.to_str().expect("utf-8 path"),
            "--emit-features",
            dir.join("nowhere/sidecar.json")
                .to_str()
                .expect("utf-8 path"),
        ],
        5,
    );

    // And the same render with both paths writable succeeds.
    assert_exit(
        &[
            "render",
            &input,
            "--size",
            "512",
            "--out",
            png.to_str().expect("utf-8 path"),
            "--emit-features",
            dir.join("sidecar.json").to_str().expect("utf-8 path"),
        ],
        0,
    );
}

/// No invocation may die from a signal: §9.6's panics are bugs, and an abort
/// would report neither 4 nor anything else in this table.
#[test]
fn nothing_is_killed_by_a_signal() {
    let elf = fixture("elf/elf64-x86_64-dyn.elf");
    let path = elf.to_str().expect("utf-8 path");
    let directory = scratch("signals");
    let out = directory.join("signal.png");
    let out = out.to_str().expect("utf-8 path");
    for args in [
        vec!["features", path],
        vec!["features", "/dev/null"],
        vec!["render", path, "--size", "512", "--out", out],
        vec!["render", "/dev/null", "--size", "512", "--out", out],
        vec!["plates"],
        vec![],
    ] {
        let output = support::exeviz(&args);
        assert!(
            support::code(&output).is_some(),
            "{args:?} was killed by a signal"
        );
    }
}
