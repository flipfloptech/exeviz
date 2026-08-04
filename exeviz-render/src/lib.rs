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
//! * [`plate`] — the [`Plate`] trait, [`RenderOpts`], the three §7.1
//!   self-descriptions ([`Tier`], [`FurnitureMode`], [`CostClass`]), the
//!   `[512, 8192]` size clamp every plate's geometry is written against, and
//!   [`RenderOutput`]/[`CapReport`], the channel a plate reports a bound
//!   §12.3 cap through (§7.4.4's `exeviz:caps`).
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
//! # What PR 11 added — the plate foundation (`FOUNDATION_VERSION` 1)
//!
//! * [`version`] — [`FOUNDATION_VERSION`] itself (§2.5), stamped into every
//!   PNG, and the constant §11.9's coupling rule keys the "every pixel golden
//!   may move" escape off.
//! * [`field`] — the shared 2-D numerics six prototypes each wrote privately
//!   (§7.2.6): seeded value noise with its fractal and ridged sums, domain
//!   warp, marching squares, bilinear splatting, a distance-estimated polyline
//!   renderer, and linear-light shading with the sRGB encode LUT.
//! * [`tone`] — the shared tone mapping three prototypes each solved (§7.2.6):
//!   percentile pivots from a log-magnitude histogram, `asinh` compression,
//!   shadow/highlight curves, Beer–Lambert accumulation and σ-standardisation.
//! * [`font`] gains the **broad-nib sweep** (§7.4.1): a second way of putting
//!   the same skeletons down, which the manuscript plate needs and any plate
//!   may use.
//! * [`flatness`] — §11.11.1's metric as a shared helper, so the gate has one
//!   implementation and not one per harness. It reads finished pixels and
//!   cannot move any.
//!
//! These are numerics, not art. §11.9's table is the reason the line is drawn
//! there: a one-line change to shared render code regenerates **all 143 pixel
//! goldens**, so foundation code should be things that are *right* rather than
//! things that are *tuned*.
//!
//! # What is not here
//!
//! The mandala — **dropped** with `ArcWeighting` and `--arc-weighting`
//! (Resolved Question 4 is void) — and raw salvage. Nothing in this crate
//! reads a file or writes one; encoding produces bytes and the caller decides
//! where they go.
//!
//! # What PR 24 added — the score, the page only
//!
//! * [`score`] — §13's musical model: [`Score`] with its [`Treatment`]s and
//!   [`Orchestration`]s, and `Features → Score`, which is **the single place
//!   any musical decision is made** (§13.1).
//! * [`plates::score`] — §7.13's engraver, which is the model's first
//!   projection, and [`RenderOpts`]'s two new fields, which name the two
//!   musical choices a render may make (§7.1, PR plan Phase A item 3).
//!
//! The second and third projections — the MIDI file, the two synthesisers,
//! `exeviz verify` and producer mode — are Phase C (PRs 25–27). §13.1's
//! promise is checkable only once there are two artifacts to compare, and the
//! page has to be provably a projection first.

pub mod address;
pub mod canvas;
pub mod field;
pub mod flatness;
pub mod font;
pub mod palette;
pub mod plate;
pub mod plates;
pub mod png;
pub mod score;
pub mod seed;
pub mod tone;
pub mod version;

#[cfg(test)]
mod test_support;

pub use address::AddressMap;
pub use canvas::{Canvas, ContentRect, Layout, Point};
pub use flatness::{Flatness, Ink};
pub use palette::{Family, Oklch, Palette};
pub use plate::{
    CapReport, CostClass, FurnitureMode, Plate, RenderError, RenderOpts, RenderOutput, Tier,
};
pub use plates::{Orrery, PlateRef, ScorePlate, Tapestry};
pub use png::{PngError, PngMetadata};
pub use score::{Orchestration, Score, Treatment};
pub use seed::{layer_seed, LayerNoise, PlateSeeds, SketchParams};
pub use tiny_skia::Pixmap;
pub use version::FOUNDATION_VERSION;
