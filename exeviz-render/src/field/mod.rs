//! Shared 2-D numerics (design §7.2.6) — `FOUNDATION_VERSION` 1.
//!
//! > six prototypes wrote their own value noise; four wrote their own splat;
//! > two wrote their own marching squares. These are numerics, not art, and
//! > every duplicate is a place where two plates can disagree about a
//! > transcendental.
//!
//! | module | what it owns | ported from |
//! |---|---|---|
//! | [`noise`] | seeded value noise, fractal and ridged sums, domain warp, the two interpolants | cartography — **the design's named base implementation** |
//! | [`contour`] | marching squares, edge-exact stitching, Chaikin smoothing | cartography |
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
//! [`contour`], [`ink`] and [`light`] are still unconsumed — the unit vectors
//! below are the entire coverage of those three, because nothing renders
//! through them yet; orrery (PR 15) is the first consumer of [`ink`]'s splat,
//! cartography (PR 16) of [`contour`], and loom (PR 19) of [`light`].
//!
//! The `FOUNDATION_VERSION` price is therefore no longer zero: a change to
//! [`noise`] today regenerates the tapestry's pixel goldens and may move its
//! flatness rows, and it grows toward §11.9's 132 as the plates land.
//!
//! # What is deliberately *not* here yet
//!
//! Anything with no consumer and no near-term one moves with the plate that
//! first needs it, not with this PR (PR plan, Phase A). Named cases:
//! cartography's chamfer distance transform (PR 16), its Hilbert fold and
//! D8 drainage (plate-specific by construction), sediment's CIE/Michel-Lévy
//! integration (PR 21, with its own regeneration test), and interference's
//! cos/sin tables (PR 22).

pub mod contour;
pub mod ink;
pub mod light;
pub mod noise;

pub use contour::{smooth, trace, traced_and_smoothed, Curve};
pub use ink::{bilinear_taps, splat_pixmap, Coverage};
pub use light::{linear_to_srgb, srgb_to_linear, Rgb, SrgbEncoder};
pub use noise::{quintic, smoothstep, Noise};
