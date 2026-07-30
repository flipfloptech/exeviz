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
pub const FEATURES_FORMAT_VERSION: u32 = 1;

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
pub const ANALYSIS_VERSION: u32 = 4;

/// Bumped when the fingerprint token rules (§5.2) **or** canonical discovery
/// behavior (§4.4.2) change — i.e. whenever an existing binary's fingerprint
/// could move (§2.5, §5.5).
///
/// Still 1 after PR 5 landed canonical discovery and PR 6 corrected `hlt`, and
/// deliberately so: this constant versions *movement* in an existing binary's
/// fingerprint, and there are no fingerprints yet — §5's producer is PR 8,
/// which is also where version 1 freezes (Resolved Question 1). §4.4.4 makes
/// the same point about `.eh_frame` seeding specifically: promoting it into
/// phase 1 before the freeze is what makes it free.
///
/// Canonical-phase behavior that moved before the freeze, so that PR 8 can see
/// what it is freezing:
///
/// | change | effect measured |
/// |---|---|
/// | PR 5 | every §4.4.2 decision — seeds, descent, tail calls, jump tables |
/// | PR 6: `hlt` is `Flow::Trap` (`disasm::Decoder::summarize`) | descent stops at a `hlt` instead of running through the alignment padding after it. Across a 12-binary sweep: 10 functions lost 31 instructions and 129 claimed bytes, and two binaries **gained** a canonical function that `_start` had been swallowing whole (`ls` 324 → 325, `bash` 2,438 → 2,439) |
///
/// Every canonical-phase decision made in PRs 5 and 6 is covered by this
/// constant from PR 8 onward.
pub const NORMALIZATION_VERSION: u32 = 1;

/// The tool version stamped into `Features::tool_version` (§3.1).
///
/// Resolved at compile time from the crate manifest, so reading it is not a
/// runtime environment read (`std::env::var` is banned by the lint wall,
/// §10 mechanism 2). Golden feature tests normalize this value away before
/// byte-comparison (§11.2) so that a release does not churn every golden.
pub const TOOL_VERSION: &str = env!("CARGO_PKG_VERSION");
