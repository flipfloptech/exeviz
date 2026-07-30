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

/// `--out` is all-or-nothing (§8.2, §8.3 row 5).
///
/// A sidecar outlives the exit code that warned about it, and PR 10's
/// `render --features` reads sidecars off disk — so a failed write must leave
/// the destination untouched rather than a truncated JSON document at the
/// path the user named. Forced here with `RLIMIT_FSIZE`, which is also how the
/// non-atomic version was caught: the process dies mid-write (from SIGXFSZ, so
/// not even the error path runs), and the destination must still not exist.
#[cfg(unix)]
#[test]
fn out_is_all_or_nothing_when_the_write_fails() {
    if Command::new("bash")
        .arg("-c")
        .arg("exit 0")
        .status()
        .is_err()
    {
        eprintln!("skipping: no bash to set an rlimit with");
        return;
    }
    let elf = fixture("elf/elf64-x86_64-dyn.elf");
    let dir = scratch("atomic-out");
    let dest = dir.join("sidecar.json");
    // 200 blocks = 204,800 bytes, well inside the ~373 KB this sidecar needs.
    let script = format!(
        "ulimit -c 0; ulimit -f 200; exec {} features {} --out {}",
        EXEVIZ,
        elf.display(),
        dest.display()
    );
    let status = Command::new("bash")
        .arg("-c")
        .arg(&script)
        .status()
        .expect("running bash");
    assert!(
        !status.success(),
        "the write was supposed to fail: {status}"
    );
    assert!(
        !dest.exists(),
        "a failed write left a file at the destination"
    );
    // Whatever was written is confined to an identifiable temporary beside it.
    // (Death by signal means our own cleanup never ran, which is exactly the
    // case the rename exists for.)
    for entry in std::fs::read_dir(&dir).expect("the scratch directory") {
        let path = entry.expect("directory entry").path();
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        assert!(
            name.starts_with("sidecar.json.exeviz-") && name.ends_with(".tmp"),
            "unexpected leftover: {name}"
        );
        std::fs::remove_file(&path).expect("cleanup");
    }
}

/// A successful `--out` leaves the destination and nothing else: the temporary
/// is renamed, never copied and never left behind.
#[test]
fn out_leaves_no_temporary_behind() {
    let elf = fixture("elf/elf64-x86_64-dyn.elf");
    let dir = scratch("atomic-clean");
    let dest = dir.join("sidecar.json");
    assert_exit(
        &[
            "features",
            elf.to_str().expect("utf-8 path"),
            "--out",
            dest.to_str().expect("utf-8 path"),
        ],
        0,
    );
    let entries: Vec<String> = std::fs::read_dir(&dir)
        .expect("the scratch directory")
        .map(|entry| {
            entry
                .expect("directory entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(entries, ["sidecar.json"]);

    // Failures do not leave one either: `--out` onto a directory creates the
    // temporary beside it and then fails to rename over it.
    assert_exit(
        &[
            "features",
            elf.to_str().expect("utf-8 path"),
            "--out",
            dir.to_str().expect("utf-8 path"),
        ],
        5,
    );
    let leftovers: Vec<String> = std::fs::read_dir(dir.parent().expect("a parent"))
        .expect("the parent directory")
        .map(|entry| {
            entry
                .expect("directory entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| name.contains(".exeviz-") && name.ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "temporary left behind: {leftovers:?}");
}

/// Destinations that are not regular files still work, and a symlinked one is
/// written *through* rather than replaced.
///
/// Atomic replacement is for documents; `--out /dev/null` names a device that
/// holds none, and renaming a regular file over it would be a much worse
/// outcome than the short write the rename exists to prevent.
#[cfg(unix)]
#[test]
fn irregular_and_symlinked_destinations_keep_working() {
    let elf = fixture("elf/elf64-x86_64-dyn.elf");
    let input = elf.to_str().expect("utf-8 path").to_owned();

    // The discard idiom, which a rename-into-place would have broken.
    assert_exit(&["features", &input, "--out", "/dev/null"], 0);

    // A symlink keeps pointing at its target, and the target gets the sidecar.
    let dir = scratch("symlink-out");
    let target = dir.join("real.json");
    let link = dir.join("link.json");
    std::fs::write(&target, b"placeholder").expect("seeding the target");
    std::os::unix::fs::symlink(&target, &link).expect("creating the symlink");
    assert_exit(
        &[
            "features",
            &input,
            "--out",
            link.to_str().expect("utf-8 path"),
        ],
        0,
    );
    assert!(
        std::fs::symlink_metadata(&link)
            .expect("the link")
            .file_type()
            .is_symlink(),
        "the symlink must survive the write"
    );
    let through = std::fs::read(&target).expect("the target");
    assert!(
        through.starts_with(b"{\"format_version\":"),
        "wrote through"
    );
    assert_eq!(std::fs::read(&link).expect("via the link"), through);

    // A **dangling** link is followed too, and the file it names is created —
    // the `ln -s /mnt/big/x.json ./x.json` case, where replacing the link
    // would silently drop 1.4 MB in the wrong directory and destroy the
    // arrangement the user made.
    let missing = dir.join("not-yet.json");
    let dangling = dir.join("dangling.json");
    std::os::unix::fs::symlink(&missing, &dangling).expect("creating the dangling symlink");
    assert!(!missing.exists());
    assert_exit(
        &[
            "features",
            &input,
            "--out",
            dangling.to_str().expect("utf-8 path"),
        ],
        0,
    );
    assert!(
        std::fs::symlink_metadata(&dangling)
            .expect("the link")
            .file_type()
            .is_symlink(),
        "the dangling link must survive, not be replaced by the sidecar"
    );
    assert!(missing.exists(), "the link's target must be created");
    assert_eq!(
        std::fs::read(&missing).expect("the target"),
        std::fs::read(&dangling).expect("via the link")
    );

    // A relative dangling target resolves against the link's own directory,
    // as the kernel does — not against the working directory.
    let relative_link = dir.join("relative.json");
    std::os::unix::fs::symlink("beside-the-link.json", &relative_link).expect("relative symlink");
    assert_exit(
        &[
            "features",
            &input,
            "--out",
            relative_link.to_str().expect("utf-8 path"),
        ],
        0,
    );
    assert!(
        dir.join("beside-the-link.json").exists(),
        "a relative link must resolve beside the link"
    );
}

/// Replacing a file is not the same operation as writing one, and `write_file`
/// documents three consequences of that. All three are pinned here.
#[cfg(unix)]
#[test]
fn out_keeps_the_destinations_permissions() {
    use std::os::unix::fs::PermissionsExt as _;

    let elf = fixture("elf/elf64-x86_64-dyn.elf");
    let input = elf.to_str().expect("utf-8 path").to_owned();
    let dir = scratch("out-permissions");

    // 1. A tightened destination stays tightened. Without this the rename
    //    installs a fresh `0666 & ~umask` file over a 600 one, which is exeviz
    //    silently widening permissions on the user's file.
    let private = dir.join("private.json");
    std::fs::write(&private, b"placeholder").expect("seeding");
    std::fs::set_permissions(&private, std::fs::Permissions::from_mode(0o600)).expect("chmod 600");
    assert_exit(
        &[
            "features",
            &input,
            "--out",
            private.to_str().expect("utf-8 path"),
        ],
        0,
    );
    let mode = std::fs::metadata(&private)
        .expect("the sidecar")
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600, "the destination's mode must survive a rewrite");
    assert!(std::fs::read(&private).expect("the sidecar").len() > 300_000);

    // 2. A write-protected destination is refused, as it was before the
    //    rename — `rename` itself would not have consulted its mode.
    let locked = dir.join("locked.json");
    std::fs::write(&locked, b"do not overwrite").expect("seeding");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o444)).expect("chmod 444");
    let output = assert_exit(
        &[
            "features",
            &input,
            "--out",
            locked.to_str().expect("utf-8 path"),
        ],
        5,
    );
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("write-protected"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        std::fs::read(&locked).expect("the destination"),
        b"do not overwrite",
        "a refused write must not touch the destination"
    );
    let leftovers: Vec<String> = std::fs::read_dir(&dir)
        .expect("the scratch directory")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| name.contains(".exeviz-"))
        .collect();
    assert!(
        leftovers.is_empty(),
        "a refusal left a temporary: {leftovers:?}"
    );

    // 3. The destination's *directory* must be writable, which is the
    //    documented cost of the rename: a writable file inside an unwritable
    //    directory used to work and now fails.
    let vault = dir.join("vault");
    std::fs::create_dir(&vault).expect("creating the directory");
    let inside = vault.join("sidecar.json");
    std::fs::write(&inside, b"placeholder").expect("seeding");
    std::fs::set_permissions(&vault, std::fs::Permissions::from_mode(0o555)).expect("chmod 555");
    // Root ignores directory permissions, so probe rather than assume.
    let writable_anyway = std::fs::File::create(vault.join("probe")).is_ok();
    if writable_anyway {
        let _ = std::fs::remove_file(vault.join("probe"));
        eprintln!("running as root: directory permissions are advisory here");
    } else {
        assert_exit(
            &[
                "features",
                &input,
                "--out",
                inside.to_str().expect("utf-8 path"),
            ],
            5,
        );
        assert_eq!(
            std::fs::read(&inside).expect("the destination"),
            b"placeholder",
            "the destination must be untouched"
        );
    }
    // Leave the tree removable for the next run's `scratch()`.
    std::fs::set_permissions(&vault, std::fs::Permissions::from_mode(0o755)).expect("chmod back");
}

/// A temporary that a killed run left behind is not silently written through:
/// the next identical run fails cleanly, says which file to remove, and leaves
/// the destination alone.
#[test]
fn a_stale_temporary_is_reported_rather_than_clobbered() {
    let elf = fixture("elf/elf64-x86_64-dyn.elf");
    let dir = scratch("atomic-stale");
    let dest = dir.join("sidecar.json");
    let input = elf.to_str().expect("utf-8 path").to_owned();
    let destination = dest.to_str().expect("utf-8 path").to_owned();

    // The temporary's name is derived from the input digest the sidecar
    // carries, so it can be predicted without reimplementing the rule.
    let first = assert_exit(&["features", &input, "--out", &destination], 0);
    assert!(first.stdout.is_empty(), "--out must not also write stdout");
    let written = std::fs::read_to_string(&dest).expect("the sidecar");
    let features = Features::from_json_str(written.trim_end_matches('\n')).expect("parses");
    let stale = dir.join(format!(
        "sidecar.json.exeviz-{}.tmp",
        &features.input.file_blake3[..16]
    ));
    std::fs::write(&stale, b"a killed run left this").expect("planting a stale temporary");
    let before = std::fs::read(&dest).expect("the sidecar");

    let output = assert_exit(&["features", &input, "--out", &destination], 5);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("already exists"), "{stderr}");
    assert!(stderr.contains(".tmp"), "{stderr}");
    assert_eq!(
        std::fs::read(&dest).expect("the sidecar"),
        before,
        "the destination must be untouched"
    );
    assert_eq!(
        std::fs::read(&stale).expect("the stale temporary"),
        b"a killed run left this",
        "someone else's temporary must not be overwritten or removed"
    );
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
    // Each code is echoed in the spelling the sidecar uses, so the obvious
    // pipeline — read a code out of the JSON, grep stderr for it — works. The
    // JSON is checked directly rather than through `as_str` alone, so this
    // fails if the two ever come apart.
    for warning in &features.warnings {
        let code = warning.code.as_str();
        assert!(
            stderr.contains(&format!("warning: {code}:")),
            "{code} missing from stderr:\n{stderr}"
        );
        assert!(
            text.contains(&format!("\"{code}\"")),
            "{code} is not the sidecar's spelling"
        );
    }
}
