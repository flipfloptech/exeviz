//! The version constants that govern compatibility and golden tests
//! (design §2.5, initial values §14.3).
//!
//! Three of the four constants live here — the fourth, `PLATE_VERSION`, is
//! per-plate and belongs to `exeviz-render` (§2.5). All three are stamped into
//! the sidecar (`Features::format_version`, `Features::analysis_version`,
//! `Identity::normalization_version`) and two of them into the PNG `tEXt`
//! chunks (§7.4.4), which is what makes the CI golden↔version rule of §11.9
//! mechanical: a golden may only move alongside the bump that owns it.

/// Bumped when the JSON schema *shape* changes (§2.5).
///
/// "Shape" means the set of fields, their declaration order (which is the
/// serialized order, §3.10), or their encodings — anything that changes
/// sidecar bytes without changing an analysis result. Per §11.9 a
/// `FEATURES_FORMAT_VERSION`-only bump requires touched *feature* goldens and
/// leaves every image golden alone.
///
/// | value | what changed |
/// |---|---|
/// | 1 | the schema as PRs 2–8 shipped it |
/// | 2 | `bytes.value_curve` — §3.4.1's per-window mean and mad2, second field of `ByteFeatures` (PR 12). Not a shape-only bump: the field carries measured values, so `ANALYSIS_VERSION` moves with it |
pub const FEATURES_FORMAT_VERSION: u32 = 2;

/// Bumped when any analysis output changes for the same input (§2.5).
///
/// Classifier tweaks, budget changes, window rules — anything that moves a
/// value in `Features`. A `NORMALIZATION_VERSION` bump always entails an
/// `ANALYSIS_VERSION` bump, because `Identity` is analysis output (§11.9).
///
/// | value | what moved |
/// |---|---|
/// | 1 | the byte tier and the container mapping (PR 4) |
/// | 2 | the code tier: two-phase discovery, thunks and `CodeTexture` (PR 5) |
/// | 3 | CFG metrics: blocks, edges, cyclomatic, loop depth, the §14.2 opcode-class table, and the call graph (PR 6); `hlt` reclassified as `Flow::Trap`, which also moves discovery's claimed bytes (see `NORMALIZATION_VERSION`) |
/// | 4 | §4.6's classifier replaces PR 4's provisional one-run class map, §3.3's `class_tally` stops being zeros, §4.7's string scan fills `container.strings`, and §4.9's heuristic can add a `SuspectedPacker` warning (PR 7) |
/// | 5 | §5's identity becomes real: `Identity.kind`, `fingerprint` and `sketch` stop being the PR 3 placeholder, every `Function.norm_hash` stops being 32 zeros, and a ByteOnly input gains its `FingerprintByteOnly` warning (PR 8) |
/// | 6 | §3.4.1's `bytes.value_curve` is produced by the fused pass (PR 12). Nothing that existed at 5 moves: identity, the entropy curve, the digram grid, the trigram cloud and the class map are byte-identical, and the bump is owed to the new measured field alone |
///
/// The PR plan writes this bump as "`ANALYSIS_VERSION` 2", which is §14.3's
/// numbering from a draft where PR 12 followed PR 4. The constant is
/// monotonic and the merged tree reached 5 across PRs 4–8, so PR 12's bump is
/// 5 → 6; the plan's *pairing* (a `FEATURES_FORMAT_VERSION` bump and an
/// `ANALYSIS_VERSION` bump in the same commit) is what is normative and is
/// what happened.
pub const ANALYSIS_VERSION: u32 = 6;

/// Bumped when the fingerprint token rules (§5.2) **or** canonical discovery
/// behavior (§4.4.2) change — i.e. whenever an existing binary's fingerprint
/// could move (§2.5, §5.5).
///
/// # Version 1 is frozen (PR 8)
///
/// Until PR 8 this constant versioned nothing: `Identity.fingerprint` was 64
/// zeros and every `norm_hash` was 32, so canonical-phase behavior could move
/// for free — which is the licence PR 5's discovery, PR 6's `hlt` correction
/// and §4.4.4's `.eh_frame` promotion were all taken under. **That licence
/// ends here.** PR 8's producer makes the fingerprint a real value, and
/// Resolved Question 1's precondition is discharged: the scheduled calibration
/// (`scripts/sketch-calibration.py`, 80 generated programs × 7 build variants
/// plus 100 host binaries) measured **205 same-program pairs at ≤ 5%
/// function-set delta agreeing on ≥ 6/8 lanes in 100% of cases** (125 of them
/// with a non-zero delta, also 100%) against a required 90%.
///
/// The unrelated-pair rate is quoted on **host binaries alone**, because
/// pairs of generated programs are unrelated in an easy way and halve the
/// figure: **15 of 4,950 host pairs — 0.30% — agree**, against a permitted 1%.
/// That margin is ~3×, and it is sample-sensitive: an independently drawn
/// 100-binary sample measured 0.687% during review, so **treat the host rate
/// as 0.3–0.7%**. The robust statement, identical across both samples, is that
/// **no pair whose two sides each have ≥ 20 canonical functions agrees**
/// (0 of 2,701 here, 0 of 2,346 there). Every agreeing pair is a 5–8-function
/// C-runtime wrapper whose canonical set is four shared glibc startup stubs —
/// binaries with almost no identity to be wrong about. 8 lanes and 6-of-8
/// stand as specified.
///
/// From this commit forward every one of the following changes an existing
/// binary's fingerprint and therefore bumps this constant *and*
/// `ANALYSIS_VERSION`, regenerating the feature **and** image goldens (§11.9):
///
/// * a §5.2 token rule or its spelling (`identity::tokens`);
/// * §5.3's per-function hash, §5.4's fingerprint or §5.5's lane construction,
///   including the lane count and the lane salts;
/// * §5.6's ByteOnly construction or its triggering thresholds;
/// * **any** canonical-phase discovery behavior (§4.4.2) — a seed source, a
///   descent rule, the tail-call rule, the jump-table matcher, a phase-1
///   budget, or the range-coalescing cap;
/// * the §3.3 name cap or the import canonicalization §5.4 hashes, since both
///   are identity inputs;
/// * **an `iced-x86` upgrade.** This one is not ours and is the easiest to
///   miss: §5.2's mnemonic *is* iced's generated `Mnemonic` name table
///   (`identity::tokens` formats it), and every operand fact a token carries —
///   operand count, `OpKind`, the register-class predicates,
///   `memory_displ_size`, `get_constant_offsets` — is iced's decode. A minor
///   version that renames a mnemonic, reclassifies an operand or decodes one
///   byte sequence differently moves fingerprints with no constant here
///   moving. §10 mechanism 8 scopes *reproducibility* to the committed
///   lockfile, which is a different promise. Treat a bump of that dependency
///   as a fingerprint event: re-cut the goldens and bump this constant.
///   `identity::tests::mnemonic_spelling_is_pinned` makes the common cases
///   loud rather than silent.
///
/// PR 13's thunk-chain hardening is the first scheduled item that pays this
/// price, and the PR plan already says so.
///
/// Canonical-phase behavior that moved *before* the freeze, recorded because
/// it is what version 1 now means:
///
/// | change | effect measured |
/// |---|---|
/// | PR 5 | every §4.4.2 decision — seeds, descent, tail calls, jump tables |
/// | PR 6: `hlt` is `Flow::Trap` (`disasm::Decoder::summarize`) | descent stops at a `hlt` instead of running through the alignment padding after it. Across a 12-binary sweep: 10 functions lost 31 instructions and 129 claimed bytes, and two binaries **gained** a canonical function that `_start` had been swallowing whole (`ls` 324 → 325, `bash` 2,438 → 2,439) |
/// | PR 6: the syscall family is not a call edge (`cfg::blocks`) | affects §4.5.3's graph, and reaches identity only through §5.2's rule that a `syscall` keeps its own mnemonic instead of collapsing to `call>?` |
pub const NORMALIZATION_VERSION: u32 = 1;

/// The tool version stamped into `Features::tool_version` (§3.1).
///
/// Resolved at compile time from the crate manifest, so reading it is not a
/// runtime environment read (`std::env::var` is banned by the lint wall,
/// §10 mechanism 2). Golden feature tests normalize this value away before
/// byte-comparison (§11.2) so that a release does not churn every golden.
pub const TOOL_VERSION: &str = env!("CARGO_PKG_VERSION");
