//! Shared 2-D numerics (design §7.2.6) — `FOUNDATION_VERSION` 1.
//!
//! > six prototypes wrote their own value noise; four wrote their own splat;
//! > two wrote their own marching squares. These are numerics, not art, and
//! > every duplicate is a place where two plates can disagree about a
//! > transcendental.
//!
//! | module | what it owns | ported from |
//! |---|---|---|
//! | [`noise`] | seeded value noise, fractal and ridged sums, domain warp, the unit-square fold, the two interpolants | cartography — **the design's named base implementation** — plus orrery's fold (PR 15) |
//! | [`contour`] | marching squares, edge-exact stitching, Chaikin smoothing | cartography |
//! | [`hilbert`] | the curve: index → grid coordinates | the tapestry, promoted unchanged when the orrery became its second consumer (PR 15) |
//! | [`ink`] | bilinear splatting, the additive coverage buffer, the distance-estimated polyline | orrery (splat) and murmuration (streak) |
//! | [`light`] | linear-light colour, the sRGB transfer, the encode LUT | loom |
//!
//! # Why this is foundation and not plate
//!
//! §7.2.6 draws the line at "numerics that are *right*, not art that is
//! *tuned*", and §11.9 prices it: **a one-line change here regenerates all 132
//! pixel goldens** — *once the plates that call it exist*. Everything in this
//! module is a pure function with a committed test vector, and nothing in it
//! decides what a picture looks like: a plate chooses the frequencies, the
//! amplitudes, the levels and the colours, and this module chooses none of
//! them.
//!
//! # What consumes this, and what the vectors are still the whole of
//!
//! **The tapestry (§7.3) is the first consumer**, since PR 13: [`noise`]'s
//! value noise is its resampling dither and its ±3% ground grain, sampled three
//! times per output pixel. So [`Noise`] is covered by that plate's 30 pixel
//! goldens and 4 flatness rows as well as by the committed vectors, and a
//! change to the lattice hash or the interpolant moves every one of them.
//!
//! **The orrery (§7.8) is the second, since PR 15**, and it consumes far more
//! of this module than the tapestry does: [`noise`]'s warp and [`fold_unit`]
//! are its projection stage 3, [`hilbert`] its stage 2, [`ink::splat_pixmap`]
//! every one of its ~1.1 M stipple dots, and [`noise`]'s value noise its
//! paper. So [`hilbert`] and the splat are covered by that plate's goldens as
//! well as by their vectors.
//!
//! [`contour`] and [`light`] are still unconsumed — the unit vectors below are
//! the entire coverage of those two, because nothing renders through them yet;
//! cartography (PR 16) is the first consumer of [`contour`] and loom (PR 19)
//! of [`light`].
//!
//! The `FOUNDATION_VERSION` price is therefore no longer zero: a change to
//! [`noise`] today regenerates the tapestry's pixel goldens and may move its
//! flatness rows, and it grows toward §11.9's 132 as the plates land.
//!
//! # What is deliberately *not* here yet
//!
//! Anything with no consumer and no near-term one moves with the plate that
//! first needs it, not with the PR that created this module (PR plan, Phase
//! A). Named cases: cartography's chamfer distance transform and D8 drainage
//! (PR 16), sediment's CIE/Michel-Lévy integration (PR 21, with its own
//! regeneration test), and interference's cos/sin tables (PR 22).
//!
//! Two things the orrery deliberately kept as plate code, because they are art
//! rather than numerics and no second plate needs them: its **weighted offset
//! axis** (a byte of code is worth 1.0 of sky and a byte of table 0.34 — that
//! ratio is a composition decision, and §11.9 prices a shared one at 132
//! goldens instead of 11) and its **Shirley–Chiu square→disc**, which only a
//! round plate can use. The Hilbert *order rule* stayed in the tapestry for
//! the same reason: three plates share the curve and none of them shares a
//! sampling of it.

pub mod contour;
pub mod hilbert;
pub mod ink;
pub mod light;
pub mod noise;

pub use contour::{smooth, trace, traced_and_smoothed, Curve};
pub use ink::{bilinear_taps, splat_pixmap, Coverage};
pub use light::{linear_to_srgb, srgb_to_linear, Rgb, SrgbEncoder};
pub use noise::{fold_unit, quintic, quintic_slope, smoothstep, Curl, Noise, Warp};
