//! `exeviz-render` — `Features` + seed → image.
//!
//! Role (design §2.1): this crate owns the `Plate` trait, seeding (§6),
//! palettes, the stroke font, PNG encoding, and the plates themselves (§7). It
//! consumes `Features` and nothing else.
//!
//! # Boundary invariants owned here
//!
//! * **B1 — renderers consume only `Features`, never the input file** (§2.2).
//!   No code in this crate opens, maps, or receives the input binary or any
//!   raw byte slice of it; every pixel is computable from the `Features` value
//!   alone. Structurally, this crate depends on `exeviz-core` with
//!   `default-features = false, features = ["types-only"]`, and the isolated
//!   `cargo check -p exeviz-render` CI step is the real enforcement — a
//!   whole-workspace build unifies Cargo features across the graph, so the
//!   feature gate alone proves nothing (§2.3).
//! * **Pure-Rust `libm` on every transcendental path** (§10 mechanism 11).
//!   glibc's transcendental results have changed between releases, so
//!   same-triple builds are not safe from libc. `palette` is built
//!   `default-features = false, features = ["libm"]` (its libm impls are
//!   `#[cfg(all(not(feature = "std"), feature = "libm"))]`, hence inert with
//!   default features on), exeviz's own math calls `libm::` directly, and the
//!   clippy wall in `clippy.toml` bans the std float transcendental methods.
//!   IEEE-exact basic operations (`+`, `-`, `*`, `/`, `sqrt`) stay on
//!   hardware. Clippy sees only our code, so a CI probe over
//!   `cargo tree -e features -p palette` guards the dependency-internal half.
//! * **One RNG** (§6.2): `ChaCha8Rng::from_seed(layer_seed(..))`, seeded by
//!   `blake3::derive_key` from the fingerprint (§6.1). `thread_rng`,
//!   `SmallRng`, and clock/PID/env-derived entropy are lint-banned.
//!
//! Nothing is implemented yet: PR 1 is workspace scaffolding. The render
//! foundation lands in PR 9 and the two plates in PRs 10–12.
