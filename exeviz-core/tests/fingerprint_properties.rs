//! §11.6's fingerprint property tests, plus the §5.6 invariant they exist to
//! protect.
//!
//! Six properties, and every one of them is a claim §5 makes to a user:
//!
//! | property | what it means | how it is exercised |
//! |---|---|---|
//! | link order | shuffling the object order changes nothing | the committed `codegen`/`codegen-relinked` pair |
//! | rebase | the same image at another image base is the same image | the committed `codegen`/`codegen-rebased` pair |
//! | rename | a symbol name is not part of identity | the fixture with its `.strtab` bytes rewritten |
//! | rebuild | a build stamp is not part of identity | the fixture with its `.comment` / PE `TimeDateStamp` rewritten |
//! | ByteOnly triggering | a packed input gets byte identity and says so | the committed packed PE |
//! | flag independence | `--no-prologue-scan` moves no fingerprint and no lane | **every** fixture, both ways |
//!
//! # Why three of them patch bytes instead of adding fixtures
//!
//! §11.1's corpus carries the relinked and rebased variants, and §11.6 also
//! asks for a renamed one and a rebuild. Both of those are *byte-level*
//! transformations of an existing fixture — rewrite the symbol strings,
//! rewrite the build stamp — and doing them here rather than in the generator
//! is the stronger test, not the weaker one: a generated variant is a second
//! image that is *supposed* to differ only in the intended way, while a patch
//! of the committed bytes provably differs only there. Each patch asserts that
//! it changed the file, that it changed the file's hash, and that it did not
//! change its length.

#![cfg(feature = "analysis")]

mod common;

use std::collections::BTreeMap;

use exeviz_core::analysis;
use exeviz_core::discovery;
use exeviz_core::features::{Features, FingerprintKind, WarningCode};

/// The codegen fixture: the only one with real control flow, imports, a jump
/// table and eight named routines (§11.1).
const CODEGEN: &str = "elf/elf64-x86_64-codegen.elf";
/// The same routines linked in a different order (§11.1).
const RELINKED: &str = "elf/elf64-x86_64-codegen-relinked.elf";
/// The same image at image base `0x140000000` (§11.1).
const REBASED: &str = "elf/elf64-x86_64-codegen-rebased.elf";
/// §11.1's self-built UPX-style packed sample — the ByteOnly case.
const PACKED: &str = "pe/pe64-x86_64-packed.exe";

/// The `.comment` string every generated ELF carries: a build stamp, in the
/// place a real toolchain writes its version.
const ELF_COMMENT: &[u8] = b"exeviz-fixtures synthetic\0";

/// Analyze bytes with the default options (phase 2 on).
fn analyze(name: &str, data: &[u8]) -> Features {
    analysis::analyze(data, name).unwrap_or_else(|error| panic!("{name}: {error}"))
}

/// Analyze with `--no-prologue-scan`.
fn analyze_without_phase2(name: &str, data: &[u8]) -> Features {
    let options = analysis::Options {
        discovery: discovery::Options {
            prologue_scan: false,
        },
    };
    analysis::analyze_with(data, name, options).unwrap_or_else(|error| panic!("{name}: {error}"))
}

/// `(fingerprint, sketch)` — the pair every property here compares.
fn identity(features: &Features) -> (String, [u64; 8]) {
    (
        features.identity.fingerprint.clone(),
        features.identity.sketch,
    )
}

/// The canonical `norm_hash` multiset (§5.4): `fingerprint_member` functions
/// only, duplicates kept.
fn canonical_multiset(features: &Features) -> BTreeMap<String, usize> {
    let mut multiset = BTreeMap::new();
    for function in &features.code.functions {
        if function.fingerprint_member {
            *multiset.entry(function.norm_hash.clone()).or_insert(0) += 1;
        }
    }
    multiset
}

/// `name → norm_hash` for every *named* canonical function.
///
/// The multiset comparison catches any movement; this one says which routine
/// moved, and the names are stable across a relink by construction.
fn named_hashes(features: &Features) -> BTreeMap<String, String> {
    features
        .code
        .functions
        .iter()
        .filter(|function| function.fingerprint_member)
        .filter_map(|function| {
            function
                .name
                .clone()
                .map(|name| (name, function.norm_hash.clone()))
        })
        .collect()
}

/// Replace one occurrence of `needle` with `replacement`, which must be the
/// same length — so the patch changes the bytes it names and nothing else.
///
/// Panics unless the needle occurs **exactly once**: a fixture where the
/// string also appears in `.text` would make the test say something other than
/// what it claims.
fn patch_once(data: &[u8], needle: &[u8], replacement: &[u8]) -> Vec<u8> {
    assert_eq!(needle.len(), replacement.len(), "patches keep the layout");
    let occurrences: Vec<usize> = data
        .windows(needle.len())
        .enumerate()
        .filter(|(_, window)| *window == needle)
        .map(|(offset, _)| offset)
        .collect();
    assert_eq!(
        occurrences.len(),
        1,
        "expected exactly one {:?}, found {}",
        String::from_utf8_lossy(needle),
        occurrences.len()
    );
    let mut patched = data.to_vec();
    let at = occurrences[0];
    patched[at..at + replacement.len()].copy_from_slice(replacement);
    assert_ne!(patched, data, "the patch must change the file");
    assert_eq!(patched.len(), data.len());
    patched
}

/// Link-order invariance (§11.6): the relinked fixture is the same eight
/// routines in a different order, so the sorted multiset — and therefore the
/// fingerprint and every lane — is identical.
///
/// **The fixture reaches the shape this property is actually about**, which it
/// did not until PR 8's review: `tail_call` carries a conditional branch to
/// `sum_loop`, and the two swap places between the linked and relinked orders.
/// A tokenizer that gives an inter-function branch a *direction* (§5.2 scopes
/// that rule to intra-function ones) fails here — and failed nowhere before,
/// because the whole corpus had zero such branches while `/usr/bin/bash` has
/// 1,039. `corpus_coverage.rs` asserts the shape is still there.
///
/// Note what the sketch does *not* do: under that bug, six of the eight lanes
/// still agreed. Only the fingerprint separates the two images, which is why
/// this property is asserted on the fingerprint and the per-function hashes
/// rather than on lane agreement.
#[test]
fn link_order_does_not_move_identity() {
    let linked = analyze(CODEGEN, &common::fixture(CODEGEN));
    let relinked = analyze(RELINKED, &common::fixture(RELINKED));

    assert_ne!(
        linked.input.file_blake3, relinked.input.file_blake3,
        "the two fixtures are different files"
    );
    assert_eq!(linked.identity.kind, FingerprintKind::Semantic);
    // By name first: a mismatch here says *which* routine moved, which is the
    // difference between "identity moved" and a five-minute diagnosis.
    assert_eq!(
        named_hashes(&linked),
        named_hashes(&relinked),
        "a named routine's norm_hash moved under a relink"
    );
    assert_eq!(identity(&linked), identity(&relinked));
    assert_eq!(
        canonical_multiset(&linked),
        canonical_multiset(&relinked),
        "the same functions, normalized the same way"
    );
    // The function *order* really did change, or the fixtures would not be
    // testing link order.
    let entry_order = |features: &Features| -> Vec<String> {
        features
            .code
            .functions
            .iter()
            .map(|function| function.norm_hash.clone())
            .collect()
    };
    assert_ne!(entry_order(&linked), entry_order(&relinked));
}

/// Rebase invariance (§11.6): every instruction byte is the same, only
/// addresses moved — so no token may carry an address.
///
/// This is also **§5.2's relocation rule, end to end**. `mixed_ops` holds a
/// `movabs rax, [abs64]` naming `.rodata`, which sits at `0x4005d0` in this
/// image and `0x1400005d0` in the rebased one: 23 bits against 33, which §5.2
/// buckets as `d17_32` and `d33_64`. The two hash alike **only** because a
/// text relocation covers those eight bytes and the rule replaces both with
/// `rel` — disable the rule and this test fails, which is the fault injection
/// that earns the sentence.
///
/// It did not earn it before. PR 8's reviewer caught the claim: the fixture
/// then held a 32-bit `mov eax, [abs32]`, and `0x1400005d0` truncated to
/// `0x400005d0` is still 31 bits and still `d17_32`, so both sides bucketed
/// alike and the property passed whether the rule fired or not — the removal
/// moved `mixed_ops` identically on both sides. The fixture was widened to the
/// 64-bit form, which is also what an assembler emits once an absolute address
/// exceeds 32 bits, so the property is now the rule's end-to-end coverage
/// rather than a sentence about it.
///
/// The rule's other two protectors, both confirmed by disabling it:
/// `identity::tests::relocated_displacements_are_replaced` for the field
/// boundaries, and `golden_analysis` for the token it produces.
/// `golden_classification` is *not* one of them — it records byte classes and
/// warning codes, which no token reaches, and it stays green with the rule
/// off. Naming it would repeat the mistake this comment exists to correct.
#[test]
fn rebasing_does_not_move_identity() {
    let base = analyze(CODEGEN, &common::fixture(CODEGEN));
    let rebased = analyze(REBASED, &common::fixture(REBASED));

    assert_ne!(base.input.entry_va, rebased.input.entry_va, "it is rebased");
    assert_eq!(identity(&base), identity(&rebased));
    assert_eq!(canonical_multiset(&base), canonical_multiset(&rebased));
}

/// Rename invariance (§11.6): `Function::name` never feeds the fingerprint
/// (§5.4), so rewriting the symbol strings in place changes nothing.
#[test]
fn renaming_symbols_does_not_move_identity() {
    let original = common::fixture(CODEGEN);
    let base = analyze(CODEGEN, &original);

    // Four of the eight routine names, rewritten to same-length strings. The
    // names are what `.symtab` seeds phase 1 with, so the *set* of canonical
    // functions is unchanged and only the labels move.
    let mut renamed = original.clone();
    for (from, to) in [
        (&b"sum_loop\0"[..], &b"loop_sum\0"[..]),
        (&b"dispatch\0"[..], &b"hctapsid\0"[..]),
        (&b"if_else\0"[..], &b"esle_fi\0"[..]),
        (&b"mixed_ops\0"[..], &b"spo_dexim\0"[..]),
    ] {
        renamed = patch_once(&renamed, from, to);
    }
    let renamed = analyze(CODEGEN, &renamed);

    // The rename landed: the sidecar's names moved.
    let names = |features: &Features| -> Vec<Option<String>> {
        features
            .code
            .functions
            .iter()
            .map(|function| function.name.clone())
            .collect()
    };
    assert_ne!(names(&base), names(&renamed), "the patch renamed something");
    assert!(names(&renamed)
        .iter()
        .flatten()
        .any(|name| name == "loop_sum"));

    assert_eq!(identity(&base), identity(&renamed));
    assert_eq!(canonical_multiset(&base), canonical_multiset(&renamed));
}

/// Rebuild invariance (§11.6): a rebuild in another directory at another time
/// moves the build stamps and nothing else.
///
/// Both stamp shapes are covered — an ELF `.comment`, which is where a
/// toolchain writes its version and build identity, and a PE
/// `TimeDateStamp`, which is a literal clock reading in the COFF header.
#[test]
fn a_rebuild_stamp_does_not_move_identity() {
    let original = common::fixture(CODEGEN);
    let base = analyze(CODEGEN, &original);
    let rebuilt_bytes = patch_once(&original, ELF_COMMENT, b"exeviz-fixtures rebuilt!!\0");
    let rebuilt = analyze(CODEGEN, &rebuilt_bytes);
    assert_ne!(base.input.file_blake3, rebuilt.input.file_blake3);
    assert_eq!(identity(&base), identity(&rebuilt));

    // The PE side. `pe64-x86_64.exe` is Semantic, so the stamp change has to
    // pass through the *code* construction rather than the byte one.
    let pe = "pe/pe64-x86_64.exe";
    let original = common::fixture(pe);
    let base = analyze(pe, &original);
    assert_eq!(base.identity.kind, FingerprintKind::Semantic);
    let stamped = with_pe_timestamp(&original, 0x6543_2100);
    let stamped = analyze(pe, &stamped);
    assert_ne!(base.input.file_blake3, stamped.input.file_blake3);
    assert_eq!(identity(&base), identity(&stamped));
}

/// Rewrite a PE's COFF `TimeDateStamp` — the four bytes at `e_lfanew + 8`.
fn with_pe_timestamp(data: &[u8], stamp: u32) -> Vec<u8> {
    let lfanew = u32::from_le_bytes(data[0x3c..0x40].try_into().expect("four bytes")) as usize;
    assert_eq!(&data[lfanew..lfanew + 4], b"PE\0\0", "a PE signature");
    let at = lfanew + 8;
    let mut patched = data.to_vec();
    assert_ne!(
        &patched[at..at + 4],
        &stamp.to_le_bytes(),
        "the stamp must change"
    );
    patched[at..at + 4].copy_from_slice(&stamp.to_le_bytes());
    patched
}

/// The `lib!symbol` call token, end to end and under hostile bytes.
///
/// §5.2's import token is the **only** place input-controlled bytes enter
/// identity, and PR 3 spent rounds on the two rules that make it safe: the
/// injective escape (§5.2) and the length-framed blob (§5.4). Both were unit
/// tested in isolation and neither was exercised by the corpus until
/// `_start` gained a call through `puts`'s PLT stub — so no §11.6 property
/// proved anything about a token stream that contains one.
///
/// Here the same hostile name is patched into a linked/relinked pair — `!`
/// (the display form's separator), `\` (the escape) and a control byte (which
/// §5.3's `'\n'` join would otherwise be at the mercy of) — and identity must
/// still be link-order invariant, while a *different* name must still move it.
#[test]
fn import_tokens_are_stable_under_hostile_names() {
    // Four bytes, so the patch keeps `.dynstr`'s layout: `!`, a backslash, a
    // control byte, and one ordinary character.
    const HOSTILE: &[u8] = b"!\\\x01z";

    let base = analyze(CODEGEN, &common::fixture(CODEGEN));
    assert!(
        base.container
            .imports
            .iter()
            .any(|import| import.call_count > 0),
        "the fixture must actually call an import, or this proves nothing"
    );

    let patched = |fixture: &str| -> Features {
        let data = patch_once(
            &common::fixture(fixture),
            b"puts\0",
            &[HOSTILE, b"\0"].concat(),
        );
        analyze(fixture, &data)
    };
    let left = patched(CODEGEN);
    let right = patched(RELINKED);

    // The name really did reach the sidecar, unescaped, exactly as read.
    let symbol = left
        .container
        .imports
        .iter()
        .map(|import| import.symbol.clone())
        .find(|symbol| symbol.contains('!'))
        .expect("the hostile symbol is in the import table");
    assert_eq!(symbol.as_bytes(), HOSTILE);

    // …and identity is still link-order invariant over the token that quotes
    // it.
    assert_eq!(identity(&left), identity(&right));
    assert_eq!(named_hashes(&left), named_hashes(&right));

    // The name is *part of* identity: changing it moves the fingerprint, both
    // through the token and through §5.4's import blob.
    assert_ne!(identity(&base), identity(&left));
    let other = analyze(
        CODEGEN,
        &patch_once(&common::fixture(CODEGEN), b"puts\0", b"!\\\x01y\0"),
    );
    assert_ne!(
        identity(&left),
        identity(&other),
        "two hostile names one byte apart must not collide"
    );
}

/// ByteOnly triggering (§5.6, §11.6): the packed fixture's canonical discovery
/// is too thin for code identity, and the sidecar says so.
#[test]
fn the_packed_fixture_gets_byte_only_identity() {
    let features = analyze(PACKED, &common::fixture(PACKED));
    assert_eq!(features.identity.kind, FingerprintKind::ByteOnly);
    assert!(
        features.identity.discovery.canonical_function_count < 4,
        "the trigger is thin canonical discovery, not the packer warning"
    );
    let byte_only = features
        .warnings
        .iter()
        .find(|warning| warning.code == WarningCode::FingerprintByteOnly)
        .expect("§5.6 emits the warning");
    assert!(
        byte_only.detail.contains("§5.6"),
        "the detail names the rule: {}",
        byte_only.detail
    );
    // A real value, not the PR 3 placeholder.
    assert_ne!(features.identity.fingerprint, "0".repeat(64));
    assert_ne!(features.identity.sketch, [0; 8]);

    // §5.6's construction is over byte-pass products, so it is a *byte*
    // identity: one changed byte moves it. The packed payload is the honest
    // place to prove that.
    let mut edited = common::fixture(PACKED);
    let last = edited.len() - 1;
    edited[last] ^= 0xff;
    let edited = analyze(PACKED, &edited);
    assert_eq!(edited.identity.kind, FingerprintKind::ByteOnly);
    assert_ne!(
        edited.identity.fingerprint, features.identity.fingerprint,
        "ByteOnly identity is byte-level and §5.6 says so"
    );
    // …while the lanes are robust to a few-byte perturbation, which is what
    // carries rebuild proximity for ByteOnly inputs (§5.6).
    let agreeing = edited
        .identity
        .sketch
        .iter()
        .zip(features.identity.sketch.iter())
        .filter(|(left, right)| left == right)
        .count();
    assert!(
        agreeing >= 6,
        "one changed byte flipped {} of 8 lanes",
        8 - agreeing
    );
}

/// **Flag independence of identity** (§4.4.2, §5.6, §11.6): every fixture,
/// with and without `--no-prologue-scan`, produces the same fingerprint, the
/// same sketch and the same canonical `norm_hash` multiset.
///
/// The whole corpus rather than a chosen fixture, because the coupling this
/// forbids is the kind that appears on the one input nobody thought to try:
/// the packed PE (which takes the ByteOnly path), the aarch64 ELF (no Tier 2
/// at all), the malformed set (degraded parses), and the code-bearing trio.
#[test]
fn identity_does_not_depend_on_the_prologue_scan() {
    let mut checked = 0usize;
    let mut phase2_seen = 0usize;
    for (name, data) in common::all_fixtures() {
        let Ok(with) = analysis::analyze(&data, &name) else {
            continue; // §9.1's fatal class: no sidecar, no identity.
        };
        let without = analyze_without_phase2(&name, &data);
        checked += 1;
        if with.identity.discovery.phase2_function_count > 0 {
            phase2_seen += 1;
        }
        assert_eq!(
            identity(&with),
            identity(&without),
            "{name}: --no-prologue-scan moved identity"
        );
        assert_eq!(
            canonical_multiset(&with),
            canonical_multiset(&without),
            "{name}: --no-prologue-scan moved a canonical norm_hash"
        );
        // The flag did reach *something*, or the fixture proves nothing about
        // the flag. (Provenance is where the difference is allowed to show.)
        assert!(with.identity.discovery.prologue_scan_enabled);
        assert!(!without.identity.discovery.prologue_scan_enabled);
    }
    assert!(checked >= 15, "only {checked} fixtures analyzed");
    assert!(
        phase2_seen >= 1,
        "no fixture exercises phase 2, so the property is vacuous"
    );
}

/// Identity is a function of the input alone: two analyses of the same bytes
/// agree, and analyses of different programs do not.
///
/// The second half is what makes the first half worth asserting — a constant
/// fingerprint would pass every invariance property in this file.
///
/// **Four groups of fixtures do share a fingerprint, and each one is §5
/// working rather than failing.** The corpus is generated, and several
/// fixtures are the *same image* with something identity is not allowed to see
/// changed:
///
/// | group | what differs | why identity does not move |
/// |---|---|---|
/// | the codegen trio | link order, image base | §5.1's two headline invariances |
/// | `pe64-x86_64.exe` + `pe64-overlapping-sections.exe` | a second section claiming the same file bytes | the malformed variant is built from the same code and the same import table; §4.1 clamps, and the canonical set survives |
/// | `elf64-x86_64-dyn.elf` + `pie-unstripped` + `huge-sizes` + `overlapping-sections` | 16 KiB of `.debug_info`, `ET_DYN` at base 0, `sh_size`/`p_memsz` lies, overlapping claims | debug information, rebasing and a damaged section table are all outside §5.2's inputs |
/// | `elf64-x86_64-so.elf` + `so-noentry` | `e_entry`, and nothing else | the two images differ in exactly eight header bytes (the fixture generator asserts it). `e_entry` is a §4.4.2 *seed*, not a §5.2 token: with `e_entry = 0` the `Entry` seed points outside every executable section and is discarded, and the exports and dynamic symbols still reach the same functions — so the canonical multiset is unchanged and §5.4 hashes the same bytes. A shared object having no entry point is not a fact about what its code *does* |
///
/// The groups are asserted **exactly**, and each is also required to share its
/// canonical multiset and its canonical import list — so a fingerprint
/// collision that is not earned by identical inputs fails here rather than
/// being absorbed by a permissive rule.
#[test]
fn identity_is_deterministic_and_discriminating() {
    /// Fixtures that must share a fingerprint, and only these.
    const EQUAL_GROUPS: [&[&str]; 4] = [
        &[CODEGEN, REBASED, RELINKED],
        &[
            "malformed/pe64-overlapping-sections.exe",
            "pe/pe64-x86_64.exe",
        ],
        &[
            "elf/elf64-x86_64-dyn.elf",
            "elf/elf64-x86_64-pie-unstripped.elf",
            "malformed/elf64-huge-sizes.elf",
            "malformed/elf64-overlapping-sections.elf",
        ],
        &["elf/elf64-x86_64-so-noentry.elf", "elf/elf64-x86_64-so.elf"],
    ];

    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut analyzed: BTreeMap<String, Features> = BTreeMap::new();
    for (name, data) in common::all_fixtures() {
        let Ok(first) = analysis::analyze(&data, &name) else {
            continue;
        };
        let second = analyze(&name, &data);
        assert_eq!(identity(&first), identity(&second), "{name}");
        groups
            .entry(first.identity.fingerprint.clone())
            .or_default()
            .push(name.clone());
        analyzed.insert(name, first);
    }

    let shared: Vec<Vec<String>> = groups
        .values()
        .filter(|names| names.len() > 1)
        .cloned()
        .collect();
    let expected: Vec<Vec<String>> = EQUAL_GROUPS
        .iter()
        .map(|group| group.iter().map(|name| (*name).to_owned()).collect())
        .collect();
    // Both sides sorted, inside and out: the groups are sets, and the corpus
    // order that produced them is not part of the claim.
    let sorted = |groups: Vec<Vec<String>>| -> Vec<Vec<String>> {
        let mut groups: Vec<Vec<String>> = groups
            .into_iter()
            .map(|mut group| {
                group.sort();
                group
            })
            .collect();
        groups.sort();
        groups
    };
    let shared_sorted = sorted(shared.clone());
    let expected_sorted = sorted(expected);
    assert_eq!(
        shared_sorted, expected_sorted,
        "the set of fixtures sharing a fingerprint moved"
    );

    // Each shared fingerprint is earned: the same canonical bodies and the
    // same canonical imports, which is exactly what §5.4 hashes.
    for group in &shared {
        let first = &analyzed[&group[0]];
        for name in &group[1..] {
            let other = &analyzed[name];
            assert_eq!(
                canonical_multiset(first),
                canonical_multiset(other),
                "{name}"
            );
            assert_eq!(
                first.container.canonical_import_strings(),
                other.container.canonical_import_strings(),
                "{name}"
            );
        }
    }
    assert!(
        groups.len() >= 10,
        "only {} distinct fingerprints",
        groups.len()
    );
}
