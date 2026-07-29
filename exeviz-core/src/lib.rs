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
//! The schema landed in PR 3; parsing lands in PR 2 and the pipeline in
//! PRs 4–8, filling the schema's collections in.

pub mod features;

pub use features::{
    Features, ANALYSIS_VERSION, FEATURES_FORMAT_VERSION, NORMALIZATION_VERSION, TOOL_VERSION,
};

/// Analysis pipeline (§4) — parsing, disassembly, discovery, fingerprint.
///
/// Compiled only under the `analysis` feature. Any reference to an item in
/// this module from `exeviz-render` is a boundary violation and fails the
/// isolated `cargo check -p exeviz-render` step (§2.3), which resolves this
/// crate with `types-only` alone.
#[cfg(feature = "analysis")]
pub mod analysis {}
