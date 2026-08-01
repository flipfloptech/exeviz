//! `exeviz render` and `exeviz plates` behavior, the **render-from-sidecar B1
//! proof** (design §11.5(b)), and the **cross-process determinism harness**
//! (§11.4).
//!
//! Two of these are shared infrastructure PRs 11 and 17 inherit rather than
//! tests of the tapestry in particular: both sweep `exeviz plates`' own output,
//! so a newly registered plate joins them without a line changing here.
//!
//! # §11.5(b), and why it is run with the binary deleted
//!
//! > `render <binary>` output is byte-identical to `render --features
//! > <sidecar>` output with the binary **absent** (moved away) — the production
//! > proof of invariant B1.
//!
//! Absent is the operative word. A test that merely rendered twice from the
//! same directory would pass even if the renderer opened the input behind our
//! backs, because the input would still be there. [`render_from_a_sidecar_with
//! _no_binary_present_is_byte_identical`] copies each fixture into a scratch
//! directory, renders it, emits the sidecar, **deletes the copy**, and renders
//! again from the sidecar alone.
//!
//! # §11.4, and what "ambient" covers
//!
//! Working directory, `LC_ALL`/`LANG`, `RAYON_NUM_THREADS` ∈ {1, 8} and a
//! `SOURCE_DATE_EPOCH` that a build-reproducibility-minded caller might set.
//! All are things a renderer could read without meaning to; none may reach a
//! pixel (§10 mechanisms 2 and 5).

mod support;

use std::path::{Path, PathBuf};
use std::process::Command;

use support::{
    all_fixtures, assert_exit, exeviz, fixture, fixtures_dir, scratch, EXEVIZ, FAST_FIXTURES,
};

/// The fast size for every sweep here: §11.3's golden size, so a failure is
/// comparable with a golden row.
const SIZE: &str = "512";

/// Fixtures the full ambient matrix is run over.
///
/// Not every fixture, deliberately: the matrix is six invocations each and the
/// sweep below already renders *all* of them in two separate processes. These
/// four span the shapes that could plausibly pick up ambient state — a
/// symbol-bearing ELF, a PE with imports and relocations, a stripped binary
/// whose discovery is thin, and a non-x86 input that degrades to Tier 1 (§9.2).
const AMBIENT_MATRIX_FIXTURES: [&str; 4] = [
    "elf/elf64-x86_64-pie-unstripped.elf",
    "pe/pe64-x86_64.exe",
    "elf/elf64-x86_64-static-stripped.elf",
    "elf/elf64-aarch64-dyn.elf",
];

/// Every registered plate id, from the binary's own `plates` output — so a
/// plate registered in PR 11 joins these sweeps automatically.
fn registered_plates() -> Vec<String> {
    let output = assert_exit(&["plates"], 0);
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split('\t').next().map(str::to_owned))
        .filter(|id| !id.is_empty())
        .collect()
}

/// Run `exeviz render` under a chosen ambient environment.
fn render_under(cwd: &Path, locale: &str, threads: &str, args: &[&str]) -> Vec<u8> {
    let output = Command::new(EXEVIZ)
        .args(args)
        .current_dir(cwd)
        .env("LC_ALL", locale)
        .env("LANG", locale)
        .env("RAYON_NUM_THREADS", threads)
        .env("SOURCE_DATE_EPOCH", "1")
        .env("TZ", "Pacific/Kiritimati")
        .output()
        .unwrap_or_else(|error| panic!("running exeviz {args:?}: {error}"));
    assert_eq!(
        output.status.code(),
        Some(0),
        "exeviz {args:?}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

/// §8.2: one line per registered plate,
/// `id \t version \t tier \t furniture \t cost \t description`.
#[test]
fn plates_lists_the_registry() {
    let output = assert_exit(&["plates"], 0);
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(!text.is_empty(), "the registry cannot be empty");
    for line in text.lines() {
        let fields: Vec<&str> = line.split('\t').collect();
        assert_eq!(fields.len(), 6, "not six tab-separated fields: {line:?}");
        assert!(!fields[0].is_empty(), "empty plate id");
        assert!(
            fields[1].parse::<u32>().is_ok(),
            "version is not a number: {line:?}"
        );
        // The three self-descriptions are a closed vocabulary, and a user
        // scripting against this output is entitled to rely on it.
        assert!(
            ["bytes", "code"].contains(&fields[2]),
            "unknown tier: {line:?}"
        );
        assert!(
            ["band", "integral", "none"].contains(&fields[3]),
            "unknown furniture mode: {line:?}"
        );
        assert!(
            ["fast", "medium", "slow"].contains(&fields[4]),
            "unknown cost class: {line:?}"
        );
        assert!(!fields[5].is_empty(), "empty description");
    }
    assert!(text.contains("tapestry\t2\tbytes\tband\tfast\t"), "{text}");
    assert!(output.stderr.is_empty(), "plates wrote to stderr");
}

/// §8.2's default output path: `<input-stem>.<plate>.png` in the working
/// directory.
#[test]
fn the_default_output_path_is_stem_dot_plate_dot_png() {
    let directory = scratch("render-default-path");
    let elf = fixture("elf/elf64-x86_64-dyn.elf");
    render_under(
        &directory,
        "C",
        "1",
        &["render", elf.to_str().expect("utf-8"), "--size", SIZE],
    );
    for plate in registered_plates() {
        // Only the default plate is drawn without `--plate`, so exactly one of
        // these exists; the rest of the assertion is that the *name* is right.
        let path = directory.join(format!("elf64-x86_64-dyn.{plate}.png"));
        if path.exists() {
            assert!(std::fs::metadata(&path).expect("written").len() > 0);
            return;
        }
    }
    panic!("no PNG named <stem>.<plate>.png in {}", directory.display());
}

/// §8.2: `--plate all` with `--out DIR` writes one PNG per plate.
#[test]
fn plate_all_writes_one_png_per_plate_into_a_directory() {
    let directory = scratch("render-all");
    let elf = fixture("pe/pe64-x86_64.exe");
    assert_exit(
        &[
            "render",
            elf.to_str().expect("utf-8"),
            "--plate",
            "all",
            "--size",
            SIZE,
            "--out",
            directory.to_str().expect("utf-8"),
        ],
        0,
    );
    for plate in registered_plates() {
        let path = directory.join(format!("pe64-x86_64.{plate}.png"));
        assert!(path.exists(), "{} was not written", path.display());
    }
}

/// §7.1's clamp is a clamp, not a rejection: `--size 1` renders at 512.
#[test]
fn out_of_range_sizes_are_clamped_rather_than_refused() {
    let directory = scratch("render-clamp");
    let elf = fixture("elf/elf64-x86_64-dyn.elf");
    let input = elf.to_str().expect("utf-8").to_owned();
    for (requested, expected) in [("1", 512_u32), ("99999", 8_192)] {
        // 8192² is 268 MB of pixmap; only the small clamp is rendered, and the
        // large one is checked through the geometry the CLI hands the plate.
        if expected != 512 {
            continue;
        }
        let path = directory.join(format!("clamped-{requested}.png"));
        assert_exit(
            &[
                "render",
                &input,
                "--size",
                requested,
                "--out",
                path.to_str().expect("utf-8"),
            ],
            0,
        );
        let bytes = std::fs::read(&path).expect("written");
        let (width, height) = png_dimensions(&bytes);
        assert_eq!((width, height), (expected, expected), "--size {requested}");
    }
}

/// `--no-furniture` changes the picture (§7.3.1's full-bleed geometry).
#[test]
fn no_furniture_is_a_different_picture() {
    let directory = scratch("render-furniture");
    let elf = fixture("elf/elf64-x86_64-dyn.elf");
    let input = elf.to_str().expect("utf-8").to_owned();
    let with = directory.join("with.png");
    let without = directory.join("without.png");
    assert_exit(
        &[
            "render",
            &input,
            "--size",
            SIZE,
            "--out",
            with.to_str().expect("utf-8"),
        ],
        0,
    );
    assert_exit(
        &[
            "render",
            &input,
            "--size",
            SIZE,
            "--no-furniture",
            "--out",
            without.to_str().expect("utf-8"),
        ],
        0,
    );
    assert_ne!(
        std::fs::read(&with).expect("written"),
        std::fs::read(&without).expect("written"),
        "--no-furniture must change the geometry (§7.3.1)"
    );
}

/// `--emit-features` writes the same sidecar `features` would have (§8.2).
#[test]
fn emit_features_writes_the_canonical_sidecar() {
    let directory = scratch("render-emit");
    let elf = fixture("elf/elf64-x86_64-dyn.elf");
    let input = elf.to_str().expect("utf-8").to_owned();
    let sidecar = directory.join("emitted.json");
    assert_exit(
        &[
            "render",
            &input,
            "--size",
            SIZE,
            "--out",
            directory.join("x.png").to_str().expect("utf-8"),
            "--emit-features",
            sidecar.to_str().expect("utf-8"),
        ],
        0,
    );
    let emitted = std::fs::read(&sidecar).expect("the sidecar was written");
    let piped = assert_exit(&["features", &input], 0);
    assert!(
        emitted == piped.stdout,
        "`render --emit-features` and `features` disagree"
    );
}

/// **§11.5(b) — the production proof of invariant B1.**
///
/// Every fixture that renders at all, rendered from its binary and then from
/// its sidecar with the binary deleted. The two PNGs must be byte-identical:
/// if any pixel depended on a file byte the schema does not carry, this is
/// where it shows.
#[test]
fn render_from_a_sidecar_with_no_binary_present_is_byte_identical() {
    let directory = scratch("render-b1");
    let mut proved = 0;
    for relative in all_fixtures() {
        let source = fixtures_dir().join(&relative);
        let stem = relative.replace('/', "_");
        let copy = directory.join(format!("{stem}.input"));
        std::fs::copy(&source, &copy).expect("copying the fixture");

        let from_binary = directory.join(format!("{stem}.binary.png"));
        let sidecar = directory.join(format!("{stem}.json"));
        let output = exeviz(&[
            "render",
            copy.to_str().expect("utf-8"),
            "--size",
            SIZE,
            "--out",
            from_binary.to_str().expect("utf-8"),
            "--emit-features",
            sidecar.to_str().expect("utf-8"),
        ]);
        if output.status.code() != Some(0) {
            // §9.1 refuses to identify this one as a container; there is no
            // sidecar and nothing to prove.
            std::fs::remove_file(&copy).expect("removing the copy");
            continue;
        }

        // The binary goes away. Everything after this reads the sidecar alone.
        std::fs::remove_file(&copy).expect("removing the copy");
        assert!(!copy.exists());

        let from_sidecar = directory.join(format!("{stem}.sidecar.png"));
        assert_exit(
            &[
                "render",
                "--features",
                sidecar.to_str().expect("utf-8"),
                "--size",
                SIZE,
                "--out",
                from_sidecar.to_str().expect("utf-8"),
            ],
            0,
        );
        assert!(
            std::fs::read(&from_binary).expect("written")
                == std::fs::read(&from_sidecar).expect("written"),
            "{relative}: rendering from the sidecar differs from rendering from the binary — \
             invariant B1 is broken (§2.2, §11.5)"
        );
        proved += 1;
    }
    assert!(proved >= 15, "only {proved} fixtures proved B1");
}

/// **A hand-edited sidecar that violates a schema invariant is an input error
/// (exit 3), on every plate** — the guard PR 18's review found missing.
///
/// # What was wrong
///
/// `render --features` is the one path in the tool that produces a picture
/// from a document nothing has checked. `finalize()` ends every *analysis*
/// with [`Features::verify`], and this path runs no analysis (that is the
/// point of B1, §2.2), so until this test existed the CLI's only gates were
/// "does `format_version` match" and "does serde parse it". The review
/// measured what that costs: two hand-edited sidecars — one with a duplicated
/// call edge, one with a `call_edges[].to` past the end of `code.functions` —
/// rendered through murmuration, specimen and orrery, and **all six
/// invocations exited 0**. Nothing panicked; six wrong pictures were written
/// and the shell said everything was fine.
///
/// # The two documents, and why they are built rather than committed
///
/// Both start from what exeviz itself writes — `exeviz features` on a
/// committed fixture — and change exactly one thing, then re-sort into
/// canonical order so the *only* surviving violation is the one being tested:
///
/// * **a duplicated call edge**, inserted next to its twin, which is canonical
///   by `CallEdge::canonical_cmp` (equal keys tie) and fails `verify()`'s
///   uniqueness check. §4.5.3 aggregates call sites into one record per
///   `(from, to)`, so a repeat double-counts in every consumer that sums.
/// * **a dangling call-edge target**, `Function(len + 7)`, which fails the
///   bounds check. This is the one a plate is most likely to *index with*.
///
/// A committed pair of malformed sidecars would be ~1.4 MiB each (§12.4) and
/// would go stale on the next `ANALYSIS_VERSION` bump; building them from the
/// live analysis keeps them valid documents with one deliberate defect.
///
/// # The controls, which are what make this test say anything
///
/// Three, and each rules out a way of passing for the wrong reason:
///
/// 1. **the mutated document still parses.** Asserted directly, so a `verify()`
///    that was never called could not be credited with serde's rejection.
/// 2. **the unmutated document renders, exit 0, on all three plates.** Without
///    this, a test that rejected *every* sidecar would look identical.
/// 3. **the message names the invariant.** Exit 3 is also what an unreadable
///    file gives, so the code alone does not prove which gate fired.
///
/// # Mutation
///
/// The failure mode this is written against is a `verify()` whose `Result` is
/// discarded — present in review, inert in fact. Dropping the `?` in
/// `read_sidecar` (`let _ = features.verify();`) fails here six times over:
/// *"render --features --plate murmuration on a sidecar with a duplicated call
/// edge: expected exit 3, got Some(0)"*. Deleting the call entirely fails
/// identically, and so does the base commit's own binary — which is how the
/// six-exit-0 finding above was reproduced.
#[test]
fn a_hand_edited_sidecar_that_breaks_an_invariant_is_refused_by_every_plate() {
    use exeviz_core::features::{CallEdge, CallTarget, Features};

    let directory = scratch("render-sidecar-verify");
    // The sparse fixture, because it is the only committed input with a call
    // graph big enough for either edit to be more than a curiosity: 189 edges
    // over 312 functions, against 1 edge over 6 on the next-richest. It is
    // also §7.2.3's own regime and a fast-set row on all three plates below.
    let input = fixture("elf/elf64-x86_64-sparse.elf");
    let input = input.to_str().expect("utf-8").to_owned();

    // What exeviz itself writes, straight out of the shipped binary.
    let canonical = String::from_utf8(assert_exit(&["features", &input], 0).stdout)
        .expect("the sidecar is UTF-8");
    let good = Features::from_json_str(canonical.trim_end_matches('\n')).expect("it parses");
    assert!(
        good.code.call_edges.len() > 100 && good.code.functions.len() > 100,
        "this fixture must carry a call graph for either edit to mean anything: {} edges, {} \
         functions",
        good.code.call_edges.len(),
        good.code.functions.len()
    );

    let mut duplicated = good.clone();
    let twin = duplicated.code.call_edges[0].clone();
    duplicated.code.call_edges.push(twin);
    duplicated.code.call_edges.sort_by(CallEdge::canonical_cmp);

    let mut dangling = good.clone();
    let past_the_end = u32::try_from(good.code.functions.len() + 7).expect("a small corpus");
    let last = dangling.code.call_edges.len() - 1;
    dangling.code.call_edges[last].to = CallTarget::Function(past_the_end);
    dangling.code.call_edges.sort_by(CallEdge::canonical_cmp);

    // Control 1: both are still `Features` documents. What the CLI is about to
    // refuse is the invariant, not the JSON — and a test that could not tell
    // those apart would be satisfied by serde.
    for (name, edited) in [
        ("a duplicated call edge", &duplicated),
        ("a dangling call-edge target", &dangling),
    ] {
        let text = edited.to_canonical_json();
        assert!(
            Features::from_json_str(&text).is_ok(),
            "{name}: the edited document no longer parses, so this case would test serde \
             rather than verify()"
        );
        assert_ne!(text, good.to_canonical_json(), "{name}: nothing was edited");
    }

    // The three plates the review drove, which are also three different ways
    // of reading a call graph (§7.15's springs, §7.5's symbionts, §7.8's
    // communities).
    let plates = ["murmuration", "specimen", "orrery"];

    // Control 2: the *unedited* sidecar renders on all three. A guard that
    // refused every sidecar would pass every assertion below.
    let valid = directory.join("valid.json");
    std::fs::write(&valid, good.to_canonical_json()).expect("scratch write");
    for plate in plates {
        assert_exit(
            &[
                "render",
                "--features",
                valid.to_str().expect("utf-8"),
                "--plate",
                plate,
                "--size",
                SIZE,
                "--out",
                directory
                    .join(format!("valid.{plate}.png"))
                    .to_str()
                    .expect("utf-8"),
            ],
            0,
        );
    }

    let mut refused = 0;
    for (name, edited, expected) in [
        (
            "a duplicated call edge",
            &duplicated,
            "code.call_edges: element 1 repeats the (from, to) of element 0",
        ),
        (
            "a dangling call-edge target",
            &dangling,
            "code.call_edges[].to",
        ),
    ] {
        let path = directory.join(format!("{}.json", name.replace(' ', "-")));
        std::fs::write(&path, edited.to_canonical_json()).expect("scratch write");
        for plate in plates {
            let output = exeviz(&[
                "render",
                "--features",
                path.to_str().expect("utf-8"),
                "--plate",
                plate,
                "--size",
                SIZE,
                "--out",
                directory
                    .join(format!("never-written.{plate}.png"))
                    .to_str()
                    .expect("utf-8"),
            ]);
            assert_eq!(
                output.status.code(),
                Some(3),
                "render --features --plate {plate} on a sidecar with {name}: expected exit 3, \
                 got {:?}\n{}",
                output.status.code(),
                String::from_utf8_lossy(&output.stderr)
            );
            // Control 3: exit 3 is also "I could not read the file", so the
            // message has to say which gate fired and what it found.
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                stderr.contains("violates a schema invariant") && stderr.contains(expected),
                "{name} on {plate}: the message does not name the invariant: {stderr}"
            );
            assert!(
                !directory
                    .join(format!("never-written.{plate}.png"))
                    .exists(),
                "{name} on {plate}: a PNG was written for a document the CLI refused"
            );
            refused += 1;
        }
    }
    assert_eq!(
        refused, 6,
        "the six invocations the review ran, all refused"
    );
}

/// **§11.4 — the cross-process determinism harness, ambient half.**
#[test]
fn renders_are_byte_identical_across_ambient_conditions() {
    let directory = scratch("render-ambient");
    let root = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/.."));
    for relative in AMBIENT_MATRIX_FIXTURES {
        let input = fixtures_dir().join(relative);
        let input = input.to_str().expect("utf-8").to_owned();
        let mut baseline: Option<Vec<u8>> = None;
        for (index, (cwd, locale, threads)) in [
            (root.clone(), "C", "1"),
            (root.clone(), "C", "8"),
            (root.clone(), "en_US.UTF-8", "4"),
            (directory.clone(), "C", "2"),
            (directory.clone(), "en_US.UTF-8", "8"),
            (PathBuf::from("/"), "C", "3"),
        ]
        .into_iter()
        .enumerate()
        {
            let out = directory.join(format!("ambient-{index}.png"));
            render_under(
                &cwd,
                locale,
                threads,
                &[
                    "render",
                    &input,
                    "--size",
                    SIZE,
                    "--out",
                    out.to_str().expect("utf-8"),
                ],
            );
            let bytes = std::fs::read(&out).expect("written");
            match &baseline {
                None => baseline = Some(bytes),
                Some(expected) => assert!(
                    &bytes == expected,
                    "{relative}: cwd={} locale={locale} threads={threads} rendered differently",
                    cwd.display()
                ),
            }
        }
    }
}

/// **§11.4 — the cross-process determinism harness, sweep half, fast leg.**
///
/// §11.3's four fast fixtures × every registered plate × two processes, on
/// every PR.
///
/// # Why this is split (review C7)
///
/// The sweep was every fixture × every plate × twice, on every PR. That is
/// 2 × 22 × 12 = 528 renders at twelve plates, and the cost per render is not
/// uniform: measured at 512², one render each, tapestry 0.93 s, orrery
/// 1.15 s, girih 1.22 s and **cartography 11.76 s** in a debug build — 2.1 s
/// in a release one, a 5.6× factor. With marbling's 7.4 s per 512² release
/// render still to come, the unoptimised every-fixture matrix is an hour or
/// two per run.
///
/// Two things fix it, and neither weakens the property:
///
/// 1. **The code under test is built optimised** (the `profile.dev.package`
///    stanza in the root manifest). §11.4's property is a property of the
///    *shipped* binary, so a debug build was never the right artifact to
///    prove it on; it was only the default.
/// 2. **The sweep is split the way §11.3's goldens already are**: this fast
///    leg on every PR, and [`every_fixture_renders_identically_in_two_processes`]
///    — the whole corpus — ignored by default and run by `ci.yml`'s
///    `needs-full-set` leg, beside §11.3's full pixel set: the nightly
///    schedule, a release tag, a manual `workflow_dispatch`, or a version
///    bump. The fixtures here are §11.3's fast set, so a plate that passes
///    the fast golden set and fails this one has a *process* dependence
///    rather than a pixel disagreement, which is exactly the split §11.3
///    makes.
///
/// **The first cut of this split shipped the full leg with no runner at all**
/// — review R1. The trigger was written in an `#[ignore]` reason and in
/// §11.4, neither of which executes anything, and `ci.yml` was not touched:
/// a sweep that had run on every PR across three triples ran nowhere, and the
/// suite stayed green because the suite was never the thing that changed.
/// When the *selection* of tests changes, the selector is what has to be
/// checked.
#[test]
fn the_fast_fixtures_render_identically_in_two_processes() {
    let swept = sweep_two_processes(&FAST_FIXTURES.map(str::to_owned));
    // Four fixtures × the registered plates, all of which render every
    // fixture in the fast set.
    assert!(
        swept >= 4 * registered_plates().len(),
        "only {swept} renders swept over the fast set"
    );
}

/// **§11.4 — the cross-process determinism harness, sweep half, full leg.**
///
/// Every fixture, every registered plate, rendered by two separate processes.
///
/// Ignored by default for the reason in
/// [`the_fast_fixtures_render_identically_in_two_processes`]: this is the leg
/// whose cost grows as fixtures × plates, and the fast leg above is the one
/// that runs on every PR.
#[test]
#[ignore = "§11.4's full sweep: run by ci.yml's `needs-full-set` leg — nightly, release tags, workflow_dispatch, version bumps"]
fn every_fixture_renders_identically_in_two_processes() {
    let swept = sweep_two_processes(&all_fixtures());
    assert!(swept >= 15, "only {swept} renders swept");
}

/// Render every plate of every named fixture in two separate processes and
/// byte-compare; returns how many renders were compared.
fn sweep_two_processes(fixtures: &[String]) -> usize {
    let directory = scratch("render-twice");
    let plates = registered_plates();
    let mut swept = 0;
    for relative in fixtures {
        let input = fixtures_dir().join(relative);
        let input = input.to_str().expect("utf-8").to_owned();
        let stem = relative.replace('/', "_");
        for plate in &plates {
            let first = directory.join(format!("{stem}.{plate}.1.png"));
            let second = directory.join(format!("{stem}.{plate}.2.png"));
            let run = |out: &Path| {
                exeviz(&[
                    "render",
                    &input,
                    "--plate",
                    plate,
                    "--size",
                    SIZE,
                    "--out",
                    out.to_str().expect("utf-8"),
                ])
            };
            let a = run(&first);
            let b = run(&second);
            assert_eq!(a.status.code(), b.status.code(), "{relative}");
            assert!(a.stderr == b.stderr, "{relative}: stderr differs");
            if a.status.code() != Some(0) {
                continue;
            }
            assert!(
                std::fs::read(&first).expect("written") == std::fs::read(&second).expect("written"),
                "{relative} ({plate}): two processes rendered different bytes"
            );
            swept += 1;
        }
    }
    swept
}

/// Two different binaries must not look the same, and the same binary always
/// must (§1.4 G2's mechanical half).
#[test]
fn different_binaries_render_differently() {
    let directory = scratch("render-distinct");
    let mut seen: Vec<(String, Vec<u8>)> = Vec::new();
    for relative in [
        "elf/elf64-x86_64-dyn.elf",
        "elf/elf64-x86_64-pie-unstripped.elf",
        "elf/elf64-x86_64-static-stripped.elf",
        "elf/elf64-aarch64-dyn.elf",
        "pe/pe64-x86_64.exe",
        "pe/pe64-x86_64-packed.exe",
    ] {
        let input = fixtures_dir().join(relative);
        let out = directory.join(format!("{}.png", relative.replace('/', "_")));
        assert_exit(
            &[
                "render",
                input.to_str().expect("utf-8"),
                "--size",
                SIZE,
                "--out",
                out.to_str().expect("utf-8"),
            ],
            0,
        );
        let bytes = std::fs::read(&out).expect("written");
        for (other, previous) in &seen {
            assert!(
                &bytes != previous,
                "{relative} and {other} render identically"
            );
        }
        seen.push((relative.to_owned(), bytes));
    }
    assert_eq!(seen.len(), 6);
}

/// The PNG carries §7.4.4's provenance and no `tIME`, through the CLI rather
/// than through the library's own unit tests.
#[test]
fn the_written_png_carries_ordered_provenance_and_no_timestamp() {
    let directory = scratch("render-metadata");
    let elf = fixture("elf/elf64-x86_64-dyn.elf");
    let out = directory.join("meta.png");
    assert_exit(
        &[
            "render",
            elf.to_str().expect("utf-8"),
            "--size",
            SIZE,
            "--out",
            out.to_str().expect("utf-8"),
        ],
        0,
    );
    let bytes = std::fs::read(&out).expect("written");
    assert!(
        !bytes.windows(4).any(|window| window == b"tIME"),
        "a tIME chunk is a wall-clock determinism hole (§7.4.4)"
    );
    let text = String::from_utf8_lossy(&bytes);
    for key in [
        "exeviz:tool_version",
        "exeviz:analysis_version",
        "exeviz:normalization_version",
        "exeviz:plate",
        "exeviz:plate_version",
        "exeviz:fingerprint",
        "exeviz:fingerprint_kind",
        "exeviz:input",
    ] {
        assert!(text.contains(key), "missing {key}");
    }
}

/// **The shipped binary writes `exeviz:caps` when a §12.3 cap binds — and
/// omits it when none does.**
///
/// The library tests pin the plate's [`CapReport`](exeviz_render::CapReport)
/// and the encoder's key; this pins the wire between them, which is the piece
/// that can be silently mis-wired — `PngMetadata::new` takes the report as an
/// argument, so it cannot be forgotten, but it can still be handed an empty
/// one, and nothing else in the tree would notice.
///
/// Both halves are the same binary, the same plate and the same *content* —
/// one is the other with `4 MiB + 1 − 4,200` zero bytes appended, which the ELF
/// parser ignores and the tapestry's `k = clamp(⌈log2(n)/2⌉, 6, 11)` does not:
/// the padded copy asks for `k = 12` and is held at 11 (§7.3.1, §12.3). A file
/// over 4 MiB is an ordinary binary — `/bin/bash` is 1.4 MB and a debug build
/// of anything is larger — so this is a cap that binds in use, not one
/// constructed for a test.
///
/// The padding lives in the scratch directory rather than in `fixtures/`: a
/// committed 4 MiB fixture would join every golden sweep in §11.3 and cost
/// every triple a `k = 11` render per plate, for a property one test needs.
///
/// Mutation: passing `&CapReport::none()` instead of `&rendered.caps` in
/// `exeviz-cli/src/render.rs` — the shape of a dropped wiring, now that
/// `PngMetadata::new` will not let a caller omit the argument entirely — fails
/// here with `the padded input bound the cell cap, but the PNG carries no
/// exeviz:caps key: [.., "exeviz:input"]`, while every library test still
/// passes. That is exactly the hole this test is for.
#[test]
fn the_written_png_reports_a_cap_that_bound_and_omits_the_key_when_none_did() {
    /// §12.3's tapestry row: `cells ≤ 4^11 = 4,194,304`, which the order rule
    /// asks to exceed from 4 MiB + 1 byte up.
    const OVER_FOUR_MIB: usize = 4 * 1_024 * 1_024 + 1;

    let directory = scratch("render-caps");
    let small = fixture("elf/elf64-x86_64-dyn.elf");
    let source = std::fs::read(&small).expect("a fixture");
    assert!(
        source.len() < OVER_FOUR_MIB,
        "the fixture is already over the cap"
    );
    let padded = directory.join("padded.elf");
    let mut bytes = source.clone();
    bytes.resize(OVER_FOUR_MIB, 0);
    std::fs::write(&padded, &bytes).expect("scratch write");

    let render_to = |input: &Path, name: &str| {
        let out = directory.join(name);
        assert_exit(
            &[
                "render",
                input.to_str().expect("utf-8"),
                "--size",
                SIZE,
                "--out",
                out.to_str().expect("utf-8"),
            ],
            0,
        );
        let written = std::fs::read(&out).expect("written");
        exeviz_render::png::text_chunks_of(&written).expect("our own PNG parses")
    };

    let capped = render_to(&padded, "padded.png");
    assert_eq!(
        capped
            .last()
            .map(|(key, value)| (key.as_str(), value.as_str())),
        Some(("exeviz:caps", "tapestry_cells")),
        "the padded input bound the cell cap, but the PNG carries no exeviz:caps key: {:?}",
        capped.iter().map(|(key, _)| key).collect::<Vec<_>>()
    );

    let plain = render_to(&small, "small.png");
    assert!(
        !plain.iter().any(|(key, _)| key == "exeviz:caps"),
        "a 4,200-byte input bound no cap, so §7.4.4 omits the key: {:?}",
        plain.iter().map(|(key, _)| key).collect::<Vec<_>>()
    );
    // The key is the *only* difference in the stamping: same plate, same
    // versions, same fingerprint — the padding is not code and does not move
    // identity (§5.4).
    assert_eq!(
        capped.len(),
        plain.len() + 1,
        "the two renders differ by more than the caps key"
    );
    let fingerprint = |chunks: &[(String, String)]| {
        chunks
            .iter()
            .find(|(key, _)| key == "exeviz:fingerprint")
            .map(|(_, value)| value.clone())
            .expect("every PNG carries a fingerprint")
    };
    assert_eq!(fingerprint(&capped), fingerprint(&plain));
}

/// `IHDR`'s width and height, read straight out of the stream.
fn png_dimensions(bytes: &[u8]) -> (u32, u32) {
    assert!(bytes.len() > 24, "not a PNG");
    let width = u32::from_be_bytes(bytes[16..20].try_into().expect("four bytes"));
    let height = u32::from_be_bytes(bytes[20..24].try_into().expect("four bytes"));
    (width, height)
}
