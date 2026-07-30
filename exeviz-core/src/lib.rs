//! `exeviz-core` — parse + disassemble → `Features`.
//!
//! Role (design §2.1): this crate owns container parsing (`object`),
//! disassembly (`iced-x86`), the analysis pipeline (§4), the `Features` schema
//! (§3), and the fingerprint/sketch (§5). Its output is a fully quantized,
//! float-free, canonically ordered `Features` value plus its canonical JSON
//! form. It knows nothing about drawing.
//!
//! # Boundary invariants owned here
//!
//! * **B2 — `Features` contains no floating-point values** (§2.2). Every
//!   measured quantity is quantized to an integer at analysis time (e.g.
//!   entropy in units of 1/512 bit as `u16`), and no path that produces
//!   `Features` content performs floating-point arithmetic — even Shannon
//!   entropy uses a committed fixed-point log₂ table (§4.3). Consequence: the
//!   JSON sidecar is byte-stable across platforms, and every libm-variance
//!   concern is confined to `exeviz-render` (§10 mechanism 11).
//! * **Ordering is normative** (§10 mechanism 3). `finalize()` (§3.9) is the
//!   single ordering point; unordered containers are banned by the lint wall
//!   (`clippy.toml`), and the schema forbids maps outright.
//!
//! # Feature gates
//!
//! * `analysis` (default) — the pipeline above, and with it the `object`,
//!   `iced-x86`, `gimli` and `rayon` dependencies.
//! * `types-only` — the `Features` schema alone. `exeviz-render` depends on
//!   this view (§2.3) so that render code cannot reach an analysis item; the
//!   isolated `cargo check -p exeviz-render` CI step is what enforces it,
//!   because a whole-workspace build unifies features across the graph.
//!
//! The `Features` schema (§3) lives in the `features` module and container
//! parsing (§4.1) in `container`. The rest of the pipeline (§4.2 onwards)
//! lands in later PRs, filling the schema's collections in.

pub mod features;

pub use features::{
    Features, ANALYSIS_VERSION, FEATURES_FORMAT_VERSION, NORMALIZATION_VERSION, TOOL_VERSION,
};

// The fused O(n) byte pass (§4.2) — entropy windows, the digram field, the
// stride-sampled trigram cloud and zero/pad run detection, in one traversal,
// with the committed fixed-point log₂ table of §4.3. Documented in the module
// itself so its intra-doc links resolve in its own scope.
//
// Compiled only under the `analysis` feature: it is parallelized with `rayon`.
#[cfg(feature = "analysis")]
pub mod bytepass;

// The analysis pipeline (§4) — the stage order that turns an input file into a
// finalized `Features`, and the container → §3 schema mapping that joins PR 2's
// parse to PR 3's schema. Documented in the module itself.
//
// Compiled only under the `analysis` feature. Any reference to an item in this
// module from `exeviz-render` is a boundary violation and fails the isolated
// `cargo check -p exeviz-render` step (§2.3), which resolves this crate with
// `types-only` alone.
#[cfg(feature = "analysis")]
pub mod analysis;

// Instruction decoding (§4.4, Key Decision 10) — the `iced-x86` seam: exact
// lengths and one flow-control vocabulary for discovery and CFG metrics. The
// module documents itself.
//
// Compiled only under the `analysis` feature.
#[cfg(feature = "analysis")]
pub mod disasm;

// Two-phase function discovery (§4.4) — canonical phase 1, which defines the
// fingerprint set, and provenance-tagged phase 2, which cannot. The module
// documents itself.
//
// Compiled only under the `analysis` feature.
#[cfg(feature = "analysis")]
pub mod discovery;

// CFG metrics (§4.5) — basic blocks and edges, Cooper–Harvey–Kennedy
// dominators and natural loops, the §14.2 opcode-class table, and §4.5.3's
// call-edge aggregation. The module documents itself.
//
// Compiled only under the `analysis` feature: it decodes through `iced-x86`.
#[cfg(feature = "analysis")]
pub mod cfg;

// Fingerprint and sketch (§5) — the §5.2 normalization tokenizer, §5.3's
// per-function hash, §5.4's fingerprint over the canonical multiset, §5.5's
// 8-lane MinHash and §5.6's ByteOnly fallback. The module documents itself.
//
// Compiled only under the `analysis` feature: it decodes through `iced-x86`.
// The *types* it fills — `Identity`, `Function::norm_hash` — live in
// `features` and are visible to `exeviz-render` under `types-only` (§2.3),
// which is the whole point of the split: PR 9 seeds from a fingerprint it can
// read and a producer it cannot reach.
#[cfg(feature = "analysis")]
pub mod identity;

// The string scanner (§4.7) — ASCII and UTF-16LE runs, the exact totals, and
// the deterministic ≤ 512-entry sample. The module documents itself.
//
// Compiled only under the `analysis` feature: it is a producer, and the schema
// value it fills (`StringSample`) lives in `features`, which `types-only` has.
#[cfg(feature = "analysis")]
pub mod strings;

// Semantic classification (§4.6) — the precedence-ordered, gap-free class map,
// the per-section `class_tally`, and §4.9's packer heuristic. The module
// documents itself.
//
// Compiled only under the `analysis` feature.
#[cfg(feature = "analysis")]
pub mod classify;

// Container parsing (§4.1) — ELF and PE sections, segments, imports, exports,
// relocations and the entry point, with the clamp/warn policy that keeps
// hostile inputs from becoming errors. The module documents itself; docs
// written *here* would resolve their intra-doc links in this scope rather than
// the module's, which silently breaks every link in `container/mod.rs`.
//
// Compiled only under the `analysis` feature: it is built on `object`, so a
// reference to it from `exeviz-render` fails the isolated
// `cargo check -p exeviz-render` step (§2.3).
#[cfg(feature = "analysis")]
pub mod container;
