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
//!   same-triple builds are not safe from libc — and glibc and musl do not
//!   agree bit-for-bit either, which the shared golden set (§10.9) requires.
//!   exeviz's own math calls `libm::` directly, and the clippy wall in
//!   `clippy.toml` bans the std float transcendental methods. IEEE-exact basic
//!   operations (`+`, `-`, `*`, `/`, `sqrt`) stay on hardware.
//!
//!   Two dependency feature forms are normative for the same reason, because
//!   clippy sees only our code and cannot police a dependency's internals:
//!   `palette` is built `default-features = false, features = ["libm"]` (its
//!   libm impls are `#[cfg(all(not(feature = "std"), feature = "libm"))]`,
//!   hence inert with default features on), and `tiny-skia` is built
//!   `default-features = false, features = ["no-std-float", "simd"]` — its
//!   `std` feature exists only to select std float math for
//!   `Transform::from_rotate` (sin/cos) and cubic stroking
//!   (`solve_cubic_poly`: acos/cos, `scalar_cube_root`: powf). CI probes over
//!   `cargo tree -e features -i palette` and `-i tiny-skia-path` assert both.
//! * **No `BlendMode::ColorDodge` / `BlendMode::ColorBurn`** (§2.3, §7.4.4).
//!   tiny-skia's `simd` feature — also normative — makes `recip_fast`
//!   architecture-specific (SSE, NEON and scalar disagree), and those two
//!   blend modes are its only callers, so either one would split the aarch64
//!   golden from the x86_64 ones (§10.9). Every other mode, and everything the
//!   plates draw today, is byte-identical with and without `simd`.
//!   `scripts/lint-wall.sh` scans crate sources for the two names, because
//!   clippy's `disallowed_*` lints cannot match enum variants.
//! * **One RNG** (§6.2): `ChaCha8Rng::from_seed(layer_seed(..))`, seeded by
//!   `blake3::derive_key` from the fingerprint (§6.1). `thread_rng`,
//!   `SmallRng`, and clock/PID/env-derived entropy are lint-banned.
//!
//! # What is here (PR 9, the render foundation)
//!
//! * [`plate`] — the [`Plate`] trait, [`RenderOpts`], and the `[512, 8192]`
//!   size clamp every plate's geometry is written against (§7.1).
//! * [`seed`] — §6 in full: `derive_key` layer seeds with version-free
//!   contexts, `ChaCha8Rng`, order-independent indexed noise, and §6.4's
//!   normative sketch-lane → parameter table.
//! * [`palette`] — the eight Oklch families with both 13-anchor sets, the
//!   entropy ramp, and sketch-driven selection and perturbation (§7.4.2,
//!   §7.4.3). The anchor *values* are placeholders pending the scheduled
//!   print proof (Resolved Question 2); the structure is final.
//! * [`font`] — the stroke font (§7.4.1): all text is paths, no font stack.
//! * [`png`] — the encoder (§7.4.4, §2.4.1): fixed filter, ordered `tEXt`,
//!   no `tIME`, Latin-1 transliteration.
//! * [`canvas`] — the tiny-skia surface, the shared polar/arc geometry, and
//!   the furniture-band layout arithmetic both plates derive from (§7.4.5).
//!
//! # What PR 10 added
//!
//! * [`address`] — §4.8's VA→file-offset rule over `Features`' own section
//!   table, first-claim in §3.9 order. The bridge every VA-native overlay on
//!   the file-addressed tapestry crosses (§7.3.2).
//! * [`plates`] — §7.1's static, ordered plate registry, and
//!   [`plates::tapestry`], Plate B (§7.3).
//!
//! # What is not here
//!
//! The mandala (PR 11), the furniture band's contents (PR 12), and raw salvage
//! (PR 17). Nothing in this crate reads a file or writes one; encoding produces
//! bytes and the caller decides where they go.

pub mod address;
pub mod canvas;
pub mod font;
pub mod palette;
pub mod plate;
pub mod plates;
pub mod png;
pub mod seed;

#[cfg(test)]
mod test_support;

pub use address::AddressMap;
pub use canvas::{Canvas, Layout, Point};
pub use palette::{Family, Oklch, Palette};
pub use plate::{ArcWeighting, Plate, RenderError, RenderOpts};
pub use plates::{PlateRef, Tapestry};
pub use png::{PngError, PngMetadata};
pub use seed::{layer_seed, LayerNoise, PlateSeeds, SketchParams};
pub use tiny_skia::Pixmap;
