//! What the committed corpus must be able to reach (design §11.1).
//!
//! # Why this file exists
//!
//! PR 6's review measured the whole corpus and found the code tier could not
//! move: **34 functions, 34 basic blocks, 0 CFG edges, 0 conditional branches,
//! maximum loop depth 0, maximum cyclomatic complexity 1**, and 9 of the 16
//! §14.2 opcode lanes structurally zero. He then proved the consequence by
//! mutation — of four §4.5 defects injected on purpose (deleted jump-table
//! edges and leaders, `loop_depth_max` forced to zero, a dropped conditional
//! fall-through, a cyclomatic off-by-one), **three passed every golden**. Two
//! real bugs PR 6 fixed (`syscall` misclassified, `hlt` deleting a canonical
//! function) could not have moved a golden either, because no fixture contains
//! a `syscall` or a `hlt`.
//!
//! Goldens catch changes to what the corpus *exercises*. This file asserts
//! what the corpus exercises, so that the coverage cannot quietly regress: a
//! future PR that simplifies a fixture, or a discovery change that stops
//! following jump tables, fails **here**, with a sentence saying which
//! property was lost — rather than by leaving a golden green.
//!
//! Every threshold below is a floor, deliberately well under what the corpus
//! actually produces today, so that ordinary movement does not trip it.

#![cfg(feature = "analysis")]

mod common;

use exeviz_core::analysis;
use exeviz_core::features::{ByteClass, Features, OpClass, SeedKind, ThunkKind};

fn corpus() -> Vec<(String, Features)> {
    common::all_fixtures()
        .into_iter()
        .filter_map(|(name, data)| {
            let features = analysis::analyze(&data, &name).ok()?;
            Some((name, features))
        })
        .collect()
}

/// §4.5.1 — the corpus contains real control flow: branches, edges and blocks.
#[test]
fn the_corpus_contains_conditional_branches_and_cfg_edges() {
    let corpus = corpus();
    let branches: u32 = corpus
        .iter()
        .flat_map(|(_, features)| &features.code.functions)
        .map(|function| function.branch_count)
        .sum();
    let edges: u32 = corpus
        .iter()
        .flat_map(|(_, features)| &features.code.functions)
        .map(|function| function.cfg_edges)
        .sum();
    let multi_block = corpus
        .iter()
        .flat_map(|(_, features)| &features.code.functions)
        .filter(|function| function.basic_blocks > 1)
        .count();
    assert!(branches >= 10, "the corpus has {branches} branches");
    assert!(edges >= 20, "the corpus has {edges} CFG edges");
    assert!(
        multi_block >= 10,
        "only {multi_block} functions have more than one block"
    );
}

/// §4.5.2 — natural loops, and a nest at least two deep. A `loop_depth_max`
/// forced to zero must break something.
#[test]
fn the_corpus_contains_nested_loops() {
    let depths: Vec<u16> = corpus()
        .iter()
        .flat_map(|(_, features)| &features.code.functions)
        .map(|function| function.loop_depth_max)
        .collect();
    assert!(
        depths.iter().any(|depth| *depth >= 1),
        "no fixture contains a loop"
    );
    assert!(
        depths.iter().any(|depth| *depth >= 2),
        "no fixture contains a loop *nest*: {depths:?}"
    );
}

/// §4.5.1 — a function with a cyclomatic complexity above 1, so an off-by-one
/// in the closed form is visible.
#[test]
fn the_corpus_contains_a_function_of_complexity_above_one() {
    let max = corpus()
        .iter()
        .flat_map(|(_, features)| &features.code.functions)
        .map(|function| function.cyclomatic)
        .max()
        .unwrap_or(0);
    assert!(max >= 3, "the corpus tops out at cyclomatic {max}");
}

/// §4.4.2's jump-table matcher: a function whose block count can only come
/// from a resolved table. The `dispatch` routine has one four-entry table and
/// nothing else that branches, so deleting the table's leaders or its edges
/// moves this fixture's numbers.
#[test]
fn the_corpus_contains_a_resolved_jump_table() {
    let corpus = corpus();
    let dispatch = corpus
        .iter()
        .flat_map(|(name, features)| features.code.functions.iter().map(move |f| (name, f)))
        .find(|(_, function)| function.name.as_deref() == Some("dispatch"))
        .map(|(_, function)| function)
        .expect("no `dispatch` function: the code-bearing fixture is gone");
    // entry, four cases, the default, and the block after the guard.
    assert!(
        dispatch.basic_blocks >= 6,
        "dispatch has {} blocks: the four table targets are not leaders",
        dispatch.basic_blocks
    );
    assert!(
        dispatch.cfg_edges >= 5,
        "dispatch has {} edges: the table's edges are missing",
        dispatch.cfg_edges
    );
}

/// §14.2 — every one of the sixteen opcode lanes is reached by some fixture.
/// Nine were structurally zero before PR 7.
#[test]
fn the_corpus_reaches_every_opclass_lane() {
    let mut totals = [0u64; 16];
    for (_, features) in corpus() {
        for (lane, count) in features.code.opclass_totals.iter().enumerate() {
            totals[lane] += count;
        }
    }
    let empty: Vec<&str> = OpClass::ALL
        .iter()
        .filter(|class| totals[class.index()] == 0)
        .map(|class| class.name())
        .collect();
    assert!(
        empty.is_empty(),
        "opcode lanes no fixture reaches: {empty:?}"
    );
}

/// The two instructions PR 6 fixed bugs around, and which no fixture
/// contained: `syscall` (misclassified as `Other`) and `hlt` (treated as
/// falling through, which deleted a canonical function).
#[test]
fn the_corpus_contains_a_syscall_and_a_hlt() {
    let corpus = corpus();
    let system: u64 = corpus
        .iter()
        .map(|(_, features)| features.code.opclass_totals[OpClass::System.index()])
        .sum();
    assert!(system >= 2, "the corpus has {system} System-class opcodes");

    // `hlt` ends a block without a successor, so the routine that ends in one
    // claims exactly its own instructions and none of the padding after it.
    let syscall_exit = corpus
        .iter()
        .flat_map(|(_, features)| &features.code.functions)
        .find(|function| function.name.as_deref() == Some("syscall_exit"))
        .expect("no `syscall_exit` function: the code-bearing fixture is gone");
    assert_eq!(
        syscall_exit.instr_count, 5,
        "syscall_exit should claim endbr64/mov/xor/syscall/hlt and stop"
    );
    assert_eq!(
        syscall_exit.claimed_len, 14,
        "descent claimed the padding after the `hlt`"
    );
}

/// §4.5.1's two edge rules that PR 7's reviewer deleted without moving a
/// single fixture: the `Flow::Jump` arm, and `edges.dedup()`.
///
/// `if_else` is built for exactly this (see `fixtures/generator/src/code.rs`):
/// five blocks and five **distinct** edges, of which one comes from an
/// intra-function `jmp` and one is the pair a conditional-to-its-own-
/// fall-through produces twice.
///
/// * delete the `Flow::Jump` edge → 4 edges, cyclomatic 1
/// * delete `edges.dedup()` → 6 edges, cyclomatic 3
///
/// Both also move three fixtures' sidecars; this test is what says *which*
/// property was lost.
#[test]
fn the_corpus_pins_the_intra_function_jump_and_the_edge_dedup() {
    let corpus = corpus();
    let if_else = corpus
        .iter()
        .flat_map(|(_, features)| &features.code.functions)
        .find(|function| function.name.as_deref() == Some("if_else"))
        .expect("no `if_else` function: the code-bearing fixture is gone");
    assert_eq!(
        (
            if_else.basic_blocks,
            if_else.cfg_edges,
            if_else.cyclomatic,
            if_else.branch_count
        ),
        (5, 5, 2, 2),
        "if_else: an intra-function `jmp` edge is missing (4 edges) or a \
         duplicate `(block, successor)` pair survived (6 edges)"
    );
    // The unconditional jump really is intra-function: `tail_call`'s targets
    // another routine and correctly produces no edge, which is why it could
    // not pin this.
    let jumps: u64 = corpus
        .iter()
        .map(|(_, features)| features.code.opclass_totals[OpClass::Jump.index()])
        .sum();
    assert!(jumps >= 3, "the corpus has {jumps} unconditional jumps");
}

/// §4.6 ranks `ZeroRun`/`PadRun` (6) above `HighEntropy` (7), and the only
/// input that tells the two apart is a run of ≥ 16 identical bytes *inside* a
/// window that still clears §3.6's 7.2-bit threshold. Swapping the two ranks
/// moved no fixture before PR 7's review; the packed fixture now carries the
/// shape (`fixtures/generator/src/packed.rs`, `PAYLOAD_RUN_OFFSET`).
#[test]
fn the_corpus_has_a_run_inside_a_high_entropy_window() {
    use exeviz_core::features::limits::HIGH_ENTROPY_Q;

    let mut found = Vec::new();
    for (name, features) in corpus() {
        let curve = &features.bytes.entropy;
        let file_size = features.input.file_size;
        let mut offset = 0u64;
        for run in features.bytes.class_map.runs().expect("decodes") {
            let start = offset;
            offset += u64::from(run.len);
            if !matches!(run.class, ByteClass::PadRun | ByteClass::ZeroRun) {
                continue;
            }
            // The run must sit inside one window, and that window must be one
            // §3.6 would have called high-entropy.
            let (Some(first), Some(last)) = (
                curve.window_index_of(start),
                curve.window_index_of(offset - 1),
            ) else {
                continue;
            };
            if first != last {
                continue;
            }
            if curve
                .values_q
                .get(first)
                .is_some_and(|q| *q >= HIGH_ENTROPY_Q)
            {
                let _ = file_size;
                found.push(format!("{name} @{start}+{}", run.len));
            }
        }
    }
    assert!(
        !found.is_empty(),
        "no fixture has a ≥16-byte identical run inside a window at or above \
         {HIGH_ENTROPY_Q}/512 bits, so §4.6's rank 6 over rank 7 is unpinned"
    );
}

/// §4.4.2 seed 4 and §3.5's `Thunk`: both formats' stub shapes are present.
/// The corpus produced **zero** thunks before PR 7 — every PLT stub jumped
/// through `[rip + 0]`, which no import owns.
#[test]
fn the_corpus_contains_both_thunk_shapes() {
    let corpus = corpus();
    let kinds: Vec<ThunkKind> = corpus
        .iter()
        .flat_map(|(_, features)| &features.code.thunks)
        .map(|thunk| thunk.kind)
        .collect();
    assert!(
        kinds.contains(&ThunkKind::Plt),
        "no ELF PLT stub: {kinds:?}"
    );
    assert!(kinds.contains(&ThunkKind::Iat), "no PE IAT stub: {kinds:?}");
    let seeds: Vec<SeedKind> = corpus
        .iter()
        .flat_map(|(_, features)| features.identity.discovery.seeds_used.clone())
        .collect();
    assert!(seeds.contains(&SeedKind::PltThunk));
    assert!(seeds.contains(&SeedKind::IatThunk));
}

/// §3.6 — every byte class is produced by some fixture. `ImportStub` and
/// `Utf16String` were unreachable before PR 7.
#[test]
fn the_corpus_reaches_every_byte_class() {
    let mut totals = [0u64; 13];
    for (name, features) in corpus() {
        for run in features
            .bytes
            .class_map
            .runs()
            .unwrap_or_else(|error| panic!("{name}: {error}"))
        {
            totals[run.class.index()] += u64::from(run.len);
        }
    }
    let empty: Vec<&str> = ByteClass::ALL
        .iter()
        .filter(|class| totals[class.index()] == 0)
        .map(|class| class.name())
        .collect();
    assert!(
        empty.is_empty(),
        "byte classes no fixture reaches: {empty:?}"
    );
}

/// §11.6's two invariance fixtures exist and differ in the way they are
/// supposed to: the relinked one holds the same routines at different
/// addresses, the rebased one holds identical code at a different base.
///
/// The fingerprint-equality assertions over them live in
/// `fingerprint_properties.rs`, which owns §11.6; this test stays the *shape*
/// check underneath them — a relinked fixture that stopped moving its routines
/// would leave those properties green and prove nothing.
#[test]
fn the_relinked_and_rebased_variants_are_what_they_claim() {
    let base = analysis::analyze(
        &common::fixture("elf/elf64-x86_64-codegen.elf"),
        "codegen.elf",
    )
    .expect("parses");
    let relinked = analysis::analyze(
        &common::fixture("elf/elf64-x86_64-codegen-relinked.elf"),
        "relinked.elf",
    )
    .expect("parses");
    let rebased = analysis::analyze(
        &common::fixture("elf/elf64-x86_64-codegen-rebased.elf"),
        "rebased.elf",
    )
    .expect("parses");

    let names = |features: &Features| -> Vec<String> {
        let mut out: Vec<String> = features
            .code
            .functions
            .iter()
            .filter_map(|function| function.name.clone())
            .collect();
        out.sort();
        out
    };
    let shape = |features: &Features| -> Vec<(u32, u32, u32, u16)> {
        let mut out: Vec<(u32, u32, u32, u16)> = features
            .code
            .functions
            .iter()
            .map(|function| {
                (
                    function.instr_count,
                    function.basic_blocks,
                    function.cfg_edges,
                    function.loop_depth_max,
                )
            })
            .collect();
        out.sort_unstable();
        out
    };

    // Same routines, same per-function shape, different addresses.
    assert_eq!(names(&base), names(&relinked));
    assert_eq!(shape(&base), shape(&relinked));
    let base_entries: Vec<u64> = base.code.functions.iter().map(|f| f.entry_va).collect();
    let relinked_entries: Vec<u64> = relinked.code.functions.iter().map(|f| f.entry_va).collect();
    assert_ne!(
        base_entries, relinked_entries,
        "the relinked fixture did not move anything"
    );

    // The rebased one is the same image at another base: same shape, every
    // address shifted by the same amount.
    assert_eq!(names(&base), names(&rebased));
    assert_eq!(shape(&base), shape(&rebased));
    let delta = rebased.input.entry_va - base.input.entry_va;
    assert_eq!(delta, 0x1_4000_0000 - 0x40_0000);
    assert_ne!(base.input.file_blake3, rebased.input.file_blake3);
}

/// **The three §5.2 shapes the corpus could not reach before PR 8's review**,
/// each of which had a rule frozen over it with no fixture behind it.
///
/// This is the file that exists so a coverage hole fails *here* rather than by
/// leaving a golden green, and all three of these were holes:
///
/// | shape | the rule it is the only evidence for | what it hid |
/// |---|---|---|
/// | a conditional branch leaving its function | §5.2's intra/inter split | a tokenizer that gave it a *direction*, i.e. the linker's layout — a fingerprint that moved under a pure relink |
/// | a call resolving to an import | §5.2's `lib!symbol`, the one token carrying input bytes | every §11.6 property proved on a stream that never emitted one |
/// | a relocation over an instruction displacement | §5.2's `rel` rule | a rule frozen with zero production evidence (0 occurrences across 1.6 M real tokens) |
///
/// Each is asserted from the analysis output or from a decode, never from the
/// tokenizer, so this test cannot agree with a wrong tokenizer.
#[test]
fn the_corpus_reaches_the_token_rules_that_have_no_other_evidence() {
    use exeviz_core::disasm::{Bitness, Decoder, Flow};

    let name = "elf/elf64-x86_64-codegen.elf";
    let data = common::fixture(name);
    let features = analysis::analyze(&data, name).expect("parses");

    // --- 1. a conditional branch whose target is another function ----------
    let entries: std::collections::BTreeSet<u64> = features
        .code
        .functions
        .iter()
        .filter(|function| function.fingerprint_member)
        .map(|function| function.entry_va)
        .collect();
    let bytes_at = |va: u64, len: u64| -> Option<&[u8]> {
        let section = features
            .container
            .sections
            .iter()
            .find(|s| va >= s.va && va + len <= s.va + s.file_size)?;
        let start = usize::try_from(section.file_off + (va - section.va)).ok()?;
        data.get(start..start + usize::try_from(len).ok()?)
    };
    let mut outbound = Vec::new();
    for function in &features.code.functions {
        for &(start, len) in &function.ranges {
            let Some(window) = bytes_at(start, len) else {
                continue;
            };
            let mut decoder = Decoder::new(Bitness::Bits64, window, start);
            let mut va = start;
            while va < start + len {
                let Some(insn) = decoder.decode(va) else {
                    break;
                };
                let Some(next) = insn.end_va() else { break };
                if insn.flow == Flow::ConditionalJump {
                    if let Some(target) = insn.target {
                        let inside = function
                            .ranges
                            .iter()
                            .any(|(s, l)| target >= *s && target < s + l);
                        if !inside {
                            outbound.push((function.name.clone(), va, target));
                        }
                    }
                }
                va = next;
            }
        }
    }
    assert!(
        !outbound.is_empty(),
        "no fixture has a conditional branch leaving its function — the shape \
         whose absence hid a fingerprint moving under a relink"
    );
    assert!(
        outbound
            .iter()
            .any(|(_, _, target)| entries.contains(target)),
        "the outbound branches reach no canonical function entry: {outbound:?}"
    );

    // --- 2. a call that resolves to an import ------------------------------
    let called: Vec<&str> = features
        .container
        .imports
        .iter()
        .filter(|import| import.call_count > 0)
        .map(|import| import.symbol.as_str())
        .collect();
    assert!(
        !called.is_empty(),
        "no import is called, so §5.2's `call>lib!symbol` token is unreachable"
    );

    // --- 3. a relocation inside an executable section ----------------------
    let relocs = &features.container.relocs;
    let counts = relocs.counts().expect("the density decodes");
    let text = features
        .container
        .sections
        .iter()
        .find(|section| section.name == ".text")
        .expect("a .text");
    let in_text = counts.iter().enumerate().any(|(bucket, count)| {
        let low = relocs.base_va + bucket as u64 * relocs.bucket_bytes;
        *count > 0 && low + relocs.bucket_bytes > text.va && low < text.va + text.vsize
    });
    assert!(
        in_text,
        "no relocation lands in .text, so §5.2's `rel` rule has no corpus coverage"
    );
}

/// §11.1's **sparse-fixture envelope**, asserted so the fixture cannot drift
/// out of the regime it exists to represent.
///
/// > `elf64-x86_64-sparse.elf` is therefore a new generator output with a
/// > stated envelope: **≥ 200 and ≤ 400 canonical functions, ≥ 50 imports,
/// > ≤ 300 KB**.
///
/// The bounds are two-sided on purpose, and the upper one is the interesting
/// half. Every other coverage assertion in this file is a floor, because more
/// coverage is never worse; this one is a *window*, because the fixture's
/// whole job is to sit in the population regime §7.2.3 is about — `ls`'s 327
/// canonical functions and 116 imports — and a fixture that grew to four
/// thousand functions would be measuring a different problem while still
/// looking like coverage.
///
/// §11.3's fast golden set and §11.11's flatness gate both key off this
/// fixture, so a drift here silently re-bases both.
#[test]
fn the_sparse_fixture_is_inside_its_stated_envelope() {
    let (name, data) = common::all_fixtures()
        .into_iter()
        .find(|(name, _)| name == "elf/elf64-x86_64-sparse.elf")
        .expect("§11.1's sparse fixture is committed");
    let features = analysis::analyze(&data, &name).expect("the sparse fixture analyzes");

    let canonical = features
        .code
        .functions
        .iter()
        .filter(|function| function.fingerprint_member)
        .count();
    assert!(
        (200..=400).contains(&canonical),
        "sparse fixture has {canonical} canonical functions, outside §11.1's [200, 400]"
    );
    assert!(
        features.container.imports.len() >= 50,
        "sparse fixture has {} imports, under §11.1's 50",
        features.container.imports.len()
    );
    assert!(
        features.input.file_size <= 300 * 1024,
        "sparse fixture is {} bytes, over §11.1's 300 KB",
        features.input.file_size
    );

    // The regime is about *populations*, but a population of stubs would be a
    // cheat: the bodies have to carry the control flow the sparse prototypes
    // were drawing. Three libraries, a live call graph, and loops.
    let libraries: std::collections::BTreeSet<&str> = features
        .container
        .imports
        .iter()
        .map(|import| import.library.as_str())
        .collect();
    assert_eq!(
        libraries.len(),
        3,
        "§11.1 asks for three libraries, got {libraries:?}"
    );
    assert!(
        features.code.call_edges.len() >= 100,
        "only {} call edges — the components are not wired",
        features.code.call_edges.len()
    );
    assert!(
        features
            .code
            .functions
            .iter()
            .any(|function| function.loop_depth_max >= 1),
        "no function in the sparse fixture has a loop"
    );
    assert!(
        features
            .code
            .functions
            .iter()
            .filter(|function| function.branch_count > 0)
            .count()
            >= 100,
        "too few branching bodies for the regime to be realistic"
    );
}
