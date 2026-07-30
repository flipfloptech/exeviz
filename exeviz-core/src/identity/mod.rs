//! Fingerprint and sketch (design §5) — the stage that gives a binary a name.
//!
//! Identity is two-level, and the two levels exist for opposite reasons:
//!
//! | | what it is | what it drives | how it behaves |
//! |---|---|---|---|
//! | fingerprint | BLAKE3-256 over the canonical `norm_hash` multiset and the canonical imports (§5.4) | every layer seed (§6.1) | avalanches under *any* semantic change |
//! | sketch | 8 MinHash lanes over the same multiset (§5.5) | the coarse look — palette family, rotation, texture tier (§6.4) | survives a small change with probability ≈ 1 − 2f per lane |
//!
//! So a rebuild of identical source produces an identical portrait, a relative
//! keeps the family resemblance, and a stranger looks like a stranger. That is
//! the whole claim of §5, and it is only true if the *inputs* are stable, which
//! is what this module's three rules protect.
//!
//! # Rule 1 — nothing address-like reaches a hash
//!
//! The `tokens` module implements §5.2: register classes rather than registers,
//! RIP-relative displacements dropped, relocation-overlapping displacements
//! replaced, branches reduced to a direction, calls reduced to what they call
//! rather than where it lives. The measured consequence is §11.6's property
//! set: relinking, rebasing and renaming move no fingerprint.
//!
//! # Rule 2 — identity depends on no flag, and on no phase-2 result
//!
//! Stated once in §5.6 for both identity kinds: *no fingerprint or sketch input
//! — Semantic or ByteOnly — depends on phase-2 discovery or on any CLI flag*.
//! Four mechanisms keep it, none of them a promise:
//!
//! 1. Only `fingerprint_member` (phase-1) functions enter the multiset and the
//!    lanes (§5.4, §5.5).
//! 2. `tokens::Context` resolves call and jump targets against the **canonical
//!    entry set**, so a call into a prologue-scan discovery reads `call>?` with
//!    the scan on and off alike.
//! 3. The §5.6 triggers count canonical functions and canonical bytes only.
//! 4. Functions are normalized in discovery order — phase 1 to completion, then
//!    phase 2 (§4.4.2) — so a budget refusal can only ever truncate a phase-2
//!    function's token stream. This is the same argument §4.5's stage makes,
//!    and it is why the order is not an implementation detail.
//!
//! ByteOnly's inputs are byte-pass products (§4.2), which are computed before
//! discovery exists. The class map is excluded for exactly this reason (§5.6).
//!
//! # Rule 3 — budgets bound work, not output
//!
//! Two counters, both global across the file, both charged for work that
//! produces nothing: a decode whose bytes turn out to be unmapped, a
//! relocation pushed into a table nothing later reads, a claimed range that
//! decodes to zero instructions. See this module's `Budget`.
//!
//! # What PR 9 inherits
//!
//! [`Identity::fingerprint_bytes`] is the 32-byte root every
//! `blake3::derive_key` layer seed hangs off (§6.1), and `Identity::sketch` is
//! the eight lanes §6.4's normative table maps onto palette family, hue nudge,
//! texture tier, rotation, chord bundling, grain, glyph set and background.
//! Both are real values from this PR onward; a plate seeded from the PR 3
//! placeholder would have to be re-cut (§11.9).

mod fingerprint;
mod image;
mod tokens;

#[cfg(test)]
mod tests;

use crate::container::{ContainerParse, ParsedSection, PERM_X};
use crate::disasm::Bitness;
use crate::discovery::Discovered;
use crate::features::limits::MAX_DECODED_INSTRUCTIONS;
use crate::features::{
    ByteFeatures, Container, FingerprintKind, Identity, Warning, WarningCode, NORMALIZATION_VERSION,
};

use fingerprint::{NormHash, NormHasher};
use image::Image;

/// Units of non-decode work this stage may spend across a whole file.
///
/// Derived from the caps the work is bounded by, not guessed: the relocation
/// table is capped at 4,194,304 entries (`container::RELOC_CAP`) and is
/// charged twice — once to collect, once for the sort — the import table at
/// 262,144, the function and thunk lists at 65,536 each (§4.4.2), and claimed
/// ranges by the 1,048,576-instruction decode budget, since a range exists only
/// because an instruction claimed it. That is ≈ 9.9 million at the ceiling of
/// every one of them at once, so 2²⁴ is ~1.7× the worst input the caps permit.
///
/// Real inputs are nowhere near it. Measured by instrumenting [`run`] over the
/// dogfooding sweep (steps spent, not estimated):
///
/// | input | size | instructions | steps |
/// |---|---:|---:|---:|
/// | `libQt6WebEngineCore.so.6.11.1` | 203 MB | 1,048,568 | 1,033,825 |
/// | `libwebkit2gtk-4.1.so.0.21.9` | 93 MB | 1,048,576 | 616,278 |
/// | `libLLVM.so.22.1` | 144 MB | 1,048,573 | 383,903 |
/// | `libclang-cpp.so.22.1` | 55 MB | 1,048,576 | 380,629 |
/// | `libcrypto.so.3` | 6.9 MB | 994,526 | 109,183 |
/// | `/usr/bin/bash` | 1.3 MB | 201,912 | 14,192 |
/// | `/usr/bin/ls` | 195 KB | 28,836 | 2,734 |
///
/// So the ceiling is 16× the worst *measured* input and 1.7× the worst input
/// the caps permit at all — a bound on a hostile relocation table, not a limit
/// real code approaches. Re-derive it after changing what this stage charges
/// for.
const MAX_IDENTITY_STEPS: u64 = 16_777_216;

/// §5.6's first trigger: fewer canonical functions than this is ByteOnly.
const MIN_CANONICAL_FUNCTIONS: u32 = 4;

/// §5.6's second trigger, as a percentage of executable bytes.
const MIN_CANONICAL_CODE_PERCENT: u128 = 2;

/// What §5 produces.
#[derive(Debug)]
pub struct Identified {
    /// One `norm_hash` per discovered function, **parallel to
    /// `Discovered::functions`** — phase-2 functions included.
    ///
    /// §3.5 carries the field for every function, and `exeviz diff` (PR 16)
    /// compares the multisets; only the canonical ones reach the fingerprint
    /// and the sketch (§5.4).
    pub norm_hashes: Vec<String>,
    /// §3.2's identity block, complete.
    pub identity: Identity,
    /// `FingerprintByteOnly` (§5.6) and `BudgetExhausted` (§9.5).
    pub warnings: Vec<Warning>,
}

/// Everything §5 reads.
///
/// A struct rather than five parameters because the identity of a binary is
/// exactly "these five things and nothing else", and a reader checking §5.6's
/// flag-independence claim should be able to see the whole input list at once:
/// a container parse, the file, the canonical function set, the canonical
/// imports, and the byte-pass products. No option, no flag, no phase-2
/// argument.
#[derive(Debug, Clone, Copy)]
pub struct Input<'a> {
    /// The container parse (§4.1) — imports, relocations, sections.
    pub parse: &'a ContainerParse,
    /// The whole input file.
    pub data: &'a [u8],
    /// §4.4's discovery result, in discovery order.
    pub discovered: &'a Discovered,
    /// The schema's container block, for
    /// [`Container::canonical_import_blob`] (§5.4).
    pub container: &'a Container,
    /// §4.2's byte-pass products, for §5.6.
    pub bytes: &'a ByteFeatures,
}

/// Compute §5's identity for one analyzed file.
#[must_use]
pub fn run(input: Input<'_>) -> Identified {
    let mut budget = Budget::default();
    let norm = normalize(input, &mut budget);

    // The canonical multiset (§5.4): `fingerprint_member` functions only,
    // duplicates kept, sorted ascending as byte strings.
    let mut members: Vec<NormHash> = Vec::with_capacity(norm.len());
    for (function, (hash, _)) in input.discovered.functions.iter().zip(norm.iter()) {
        if function.fingerprint_member {
            members.push(*hash);
        }
    }
    budget.steps(members.len() as u64);
    members.sort_unstable();

    let provenance = &input.discovered.provenance;
    let trigger = byte_only_trigger(input);
    let (kind, digest, sketch) = match trigger {
        Some(_) => (
            FingerprintKind::ByteOnly,
            fingerprint::byte_only_fingerprint(input.data.len() as u64, input.bytes),
            fingerprint::byte_only_sketch(input.bytes),
        ),
        None => (
            FingerprintKind::Semantic,
            fingerprint::semantic_fingerprint(&members, input.container, &mut budget),
            fingerprint::semantic_sketch(&members),
        ),
    };

    let mut warnings = Vec::new();
    if let Some(reason) = trigger {
        warnings.push(Warning::new(
            WarningCode::FingerprintByteOnly,
            format!("{reason} (§5.6); identity is over byte-pass features, not code"),
        ));
    }
    if budget.hit {
        warnings.push(Warning::new(
            WarningCode::BudgetExhausted,
            format!(
                "normalization stopped at {MAX_DECODED_INSTRUCTIONS} decoded instructions or \
                 {MAX_IDENTITY_STEPS} steps (§5.2); the partial token streams stand"
            ),
        ));
    }

    Identified {
        norm_hashes: norm.into_iter().map(|(_, hex)| hex).collect(),
        identity: Identity {
            kind,
            fingerprint: digest.to_hex().to_string(),
            normalization_version: NORMALIZATION_VERSION,
            sketch,
            discovery: provenance.clone(),
        },
        warnings,
    }
}

/// §5.3's per-function hash, for every discovered function in discovery order.
///
/// The instruction stream is **recovered the way §4.5.1 recovers it**: each
/// claimed interval is decoded linearly from its own first byte, and an
/// instruction that would leave the interval ends it. That reproduces §4.4.2's
/// own stream exactly rather than approximately, because a claimed interval is
/// tiled by the instructions that claimed it (the argument is written out in
/// `cfg::blocks`); re-running descent's control-flow walk would put a second
/// copy of the tail-call and jump-table rules in the tree, and identity would
/// be computed over whichever copy was wrong.
///
/// The pre-cap [`claimed_ranges`](crate::discovery::DiscoveredFunction::claimed_ranges)
/// are used for the same reason §4.5 uses them: §4.4.5's merge spans bytes the
/// function does not own.
///
/// **Discovery order is load-bearing here.** §4.4.2 emits phase 1 to
/// completion and then phase 2, so every canonical function is normalized
/// before the first prologue-scan result is; a budget refusal therefore falls
/// on phase-2 functions first and cannot move a canonical `norm_hash` when the
/// scan is switched off. Sorting this loop by anything else would quietly
/// couple identity to a flag.
fn normalize(input: Input<'_>, budget: &mut Budget) -> Vec<(NormHash, String)> {
    let mut out = Vec::with_capacity(input.discovered.functions.len());
    let Some(bitness) = Bitness::for_arch(&input.parse.arch) else {
        return out;
    };
    let context = tokens::Context::build(input.parse, input.discovered, budget);
    let mut image = Image::build(input.parse, input.data, bitness);
    // One token buffer for the whole file: a `String` per instruction is an
    // allocation per instruction, and §4.4.2 permits 1,048,576 of them.
    let mut token = String::new();

    for function in &input.discovered.functions {
        let mut hasher = NormHasher::new();
        let ranges = function.claimed_ranges();
        for &(start, len) in ranges {
            if !budget.step() {
                break;
            }
            let Some(end) = start.checked_add(len) else {
                continue;
            };
            let mut va = start;
            while va < end {
                if !budget.instruction() {
                    break;
                }
                let Some(decoded) = image.decode(va) else {
                    break;
                };
                let Some(next) = decoded.insn.end_va() else {
                    break;
                };
                if next > end {
                    break;
                }
                token.clear();
                context.emit(&mut token, &decoded, ranges);
                hasher.token(&token);
                va = next;
            }
        }
        out.push(hasher.finish());
    }
    out
}

/// Which §5.6 trigger fired, if one did — the string is the warning's detail.
///
/// All three triggers read canonical (phase-1) quantities only, so triggering
/// is as flag-independent as the constructions they select between.
fn byte_only_trigger(input: Input<'_>) -> Option<String> {
    let provenance = &input.discovered.provenance;
    let executable = executable_bytes(input.parse);
    if executable == 0 {
        // Tier 2 is unavailable: an unsupported ISA (§9.2), an image with no
        // executable, file-backed bytes, or `--raw-salvage` (§4.10). §4.10
        // notes that this case *falls out* of the trigger list rather than
        // being special-cased, and here it does.
        return Some("no executable bytes to analyze".to_owned());
    }
    if provenance.canonical_function_count < MIN_CANONICAL_FUNCTIONS {
        return Some(format!(
            "canonical discovery found {} function(s), fewer than {MIN_CANONICAL_FUNCTIONS}",
            provenance.canonical_function_count
        ));
    }
    let claimed = u128::from(provenance.canonical_code_bytes);
    if claimed * 100 < u128::from(executable) * MIN_CANONICAL_CODE_PERCENT {
        return Some(format!(
            "canonical functions claim {} of {executable} executable bytes, under \
             {MIN_CANONICAL_CODE_PERCENT}%",
            provenance.canonical_code_bytes
        ));
    }
    None
}

/// Executable, file-backed bytes in the image — §5.6's denominator.
///
/// Section-derived, and **`min(vsize, file_size)` per section**, because the
/// question the ratio asks is "how much of the code did canonical discovery
/// claim" and discovery can only claim bytes that exist in the file. A PE
/// packer's `UPX0` — RWX, 40 KiB of virtual size, no file bytes at all —
/// contributes nothing to either side of the comparison, which is the honest
/// reading: there is no code there yet.
///
/// Sections rather than §4.8's regions so the denominator is a property of the
/// container alone. The two agree except for overlapping sections, where this
/// counts the overlap twice and §4.8 trims it — a malformed-input case that
/// can only *lower* the ratio, i.e. push a suspect image toward ByteOnly.
fn executable_bytes(parse: &ContainerParse) -> u64 {
    parse
        .sections
        .iter()
        .filter(|section| section.perms & PERM_X != 0)
        .map(mapped_len)
        .fold(0u64, u64::saturating_add)
}

/// A section's file-backed mapped length.
fn mapped_len(section: &ParsedSection) -> u64 {
    section.vsize.min(section.file.len)
}

/// The two counters §5 spends (§9.5, §9.6).
///
/// Global across the file rather than per function: a per-function allowance
/// multiplied by §4.4.2's 65,536-function cap bounds nothing, and the order
/// functions are processed in is fixed, so a shared counter is reproducible.
#[derive(Debug)]
pub(crate) struct Budget {
    instructions: u64,
    steps: u64,
    /// A budget bound the result (§9.5).
    pub(crate) hit: bool,
}

impl Default for Budget {
    fn default() -> Self {
        Budget {
            // The same ceiling §4.4.2 and §4.5 use, and for the same reason:
            // this stage re-decodes exactly the instructions discovery already
            // charged for, so it cannot bind on a well-formed run. The counter
            // exists so that a future producer walking something else has to
            // pay for it.
            instructions: MAX_DECODED_INSTRUCTIONS,
            steps: MAX_IDENTITY_STEPS,
            hit: false,
        }
    }
}

impl Budget {
    /// Charge one decode. False once the budget is spent.
    fn instruction(&mut self) -> bool {
        if self.instructions == 0 {
            self.hit = true;
            return false;
        }
        self.instructions -= 1;
        true
    }

    /// Charge one unit of table or range work. False once the budget is spent.
    fn step(&mut self) -> bool {
        if self.steps == 0 {
            self.hit = true;
            return false;
        }
        self.steps -= 1;
        true
    }

    /// Charge `count` units at once, for work done in one library call rather
    /// than in a loop this module writes — the two sorts.
    fn steps(&mut self, count: u64) {
        if self.steps < count {
            self.steps = 0;
            self.hit = true;
            return;
        }
        self.steps -= count;
    }
}
