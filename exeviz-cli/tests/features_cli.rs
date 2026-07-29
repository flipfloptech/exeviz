//! `exeviz features` behavior, and the cross-process half of the determinism
//! promise (design §8.2, §10, §11.4).
//!
//! §10's promise is bit-identical output per (tool version, target triple,
//! lockfile). In-process repetition is checked where the byte pass lives; what
//! only a test like this can check is that *nothing ambient* reaches the
//! sidecar — not the working directory, not the locale, not the environment,
//! and not how many threads rayon happened to use. §11.4 makes that a full
//! harness once there are PNGs to compare; this is its sidecar half, landing
//! with the first producer.

mod support;

use std::process::Command;

use exeviz_core::features::Features;
use support::{assert_exit, exeviz, fixture, scratch, EXEVIZ};

/// Run `exeviz features INPUT` under a chosen working directory, locale and
/// rayon thread count, and return stdout.
fn sidecar_under(cwd: &str, locale: &str, threads: &str, input: &str) -> Vec<u8> {
    let output = Command::new(EXEVIZ)
        .args(["features", input])
        .current_dir(cwd)
        .env("LC_ALL", locale)
        .env("LANG", locale)
        .env("RAYON_NUM_THREADS", threads)
        .env("SOURCE_DATE_EPOCH", "1")
        .output()
        .unwrap_or_else(|error| panic!("running exeviz: {error}"));
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

/// The determinism proof this PR owes: the same input, analyzed by separate
/// processes under different ambient conditions, must produce the same bytes.
#[test]
fn sidecars_are_byte_identical_across_processes() {
    let elf = fixture("elf/elf64-x86_64-dyn.elf");
    let input = elf.to_str().expect("utf-8 path");
    let scratch = scratch("determinism");
    let scratch = scratch.to_str().expect("utf-8 path");
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");

    let baseline = sidecar_under(root, "C", "1", input);
    assert!(!baseline.is_empty());
    for (cwd, locale, threads) in [
        (root, "C", "1"),
        (root, "C", "8"),
        (root, "en_US.UTF-8", "4"),
        (scratch, "C", "2"),
        (scratch, "en_US.UTF-8", "8"),
        ("/", "C", "3"),
    ] {
        let produced = sidecar_under(cwd, locale, threads, input);
        assert!(
            produced == baseline,
            "cwd={cwd} locale={locale} threads={threads}: sidecar differs"
        );
    }
}

/// Every fixture that analyzes at all does so identically twice — the sweep
/// version of the test above, cheaper per input.
#[test]
fn every_fixture_is_reproducible() {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../fixtures"));
    let mut checked = 0;
    for directory in ["elf", "pe", "malformed"] {
        let mut entries: Vec<_> = std::fs::read_dir(root.join(directory))
            .expect("fixture directory")
            .map(|entry| entry.expect("directory entry").path())
            .collect();
        entries.sort();
        for path in entries {
            let path = path.to_str().expect("utf-8 path").to_owned();
            let first = exeviz(&["features", &path]);
            let second = exeviz(&["features", &path]);
            assert_eq!(first.status.code(), second.status.code(), "{path}");
            assert!(first.stdout == second.stdout, "{path}: stdout differs");
            assert!(first.stderr == second.stderr, "{path}: stderr differs");
            checked += 1;
        }
    }
    assert!(checked >= 20, "only {checked} fixtures swept");
}

/// `--out` writes exactly what stdout would have carried (§8.2).
#[test]
fn out_and_stdout_agree() {
    let elf = fixture("pe/pe64-x86_64.exe");
    let input = elf.to_str().expect("utf-8 path").to_owned();
    let path = scratch("out-agrees").join("sidecar.json");
    let written = path.to_str().expect("utf-8 path").to_owned();
    let piped = assert_exit(&["features", &input], 0);
    assert_exit(&["features", &input, "--out", &written], 0);
    let file = std::fs::read(&path).expect("the sidecar was written");
    assert!(file == piped.stdout, "--out and stdout differ");
}

/// The sidecar on stdout is the canonical form (§3.10) plus the one trailing
/// newline the committed goldens also carry, and it parses and verifies.
#[test]
fn stdout_carries_a_canonical_sidecar() {
    let elf = fixture("elf/elf64-x86_64-so.elf");
    let output = assert_exit(&["features", elf.to_str().expect("utf-8 path")], 0);
    let text = String::from_utf8(output.stdout).expect("valid UTF-8");
    assert!(text.ends_with('\n'));
    let canonical = text.trim_end_matches('\n');
    assert!(!canonical.contains('\n'), "the canonical form is compact");

    let features = Features::from_json_str(canonical).expect("parses as Features");
    features.verify().expect("verifies");
    assert_eq!(
        features.to_canonical_json(),
        canonical,
        "byte-identical round trip"
    );
    // §3.1: the sidecar records a basename, not the path the caller typed.
    assert_eq!(features.input.filename, "elf64-x86_64-so.elf");
}

/// `--pretty` is human output and explicitly non-canonical (§3.10) — same
/// value, different bytes.
#[test]
fn pretty_is_the_same_value_in_different_bytes() {
    let elf = fixture("elf/elf32-i386-dyn.elf");
    let input = elf.to_str().expect("utf-8 path").to_owned();
    let compact = assert_exit(&["features", &input], 0).stdout;
    let pretty = assert_exit(&["features", &input, "--pretty"], 0).stdout;
    assert!(pretty != compact);
    assert!(pretty.len() > compact.len());

    let compact = String::from_utf8(compact).expect("utf-8");
    let pretty = String::from_utf8(pretty).expect("utf-8");
    let from_pretty = Features::from_json_str(&pretty).expect("pretty output parses");
    assert_eq!(
        from_pretty.to_canonical_json(),
        compact.trim_end_matches('\n'),
        "--pretty must carry the same value, only spaced out"
    );
}

/// Warnings go to stderr and change nothing else (§3.7): the sidecar bytes are
/// the same whether or not the input triggered any.
#[test]
fn warnings_are_reported_without_touching_the_payload() {
    let path = fixture("malformed/elf64-truncated-imports.elf");
    let output = assert_exit(&["features", path.to_str().expect("utf-8 path")], 0);
    let text = String::from_utf8(output.stdout).expect("utf-8");
    let features = Features::from_json_str(text.trim_end_matches('\n')).expect("parses");
    let stderr = String::from_utf8(output.stderr).expect("utf-8");
    assert_eq!(
        stderr.lines().count(),
        features.warnings.len(),
        "one stderr line per sidecar warning\n{stderr}"
    );
    for warning in &features.warnings {
        let code = format!("{:?}", warning.code);
        assert!(
            stderr.contains(&code),
            "{code} missing from stderr:\n{stderr}"
        );
    }
}
