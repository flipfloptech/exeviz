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
//! | [`distance`] | the chamfer distance transform, with nearest-source memory | cartography — promoted with the plate that needed it (PR 16) |
//! | [`hilbert`] | the curve: index → grid coordinates, **both directions** | the tapestry, promoted unchanged when the orrery became its second consumer (PR 15); the inverse arrived with cartography (PR 16) |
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
//! **Cartography (§7.10) is the third, since PR 16**, and it is the first
//! consumer of [`contour`] — every contour, coastline, offshore water line and
//! province border on that sheet is a [`Curve`] — of [`distance`], which is
//! what stops a settlement stranding at sea, and of [`hilbert::xy2d`], which
//! is how a point on the sheet says which address is under it. So those three
//! are covered by that plate's goldens as well as by their vectors.
//!
//! **Loom (§7.9) is the fourth, since PR 19, and it is the first consumer of
//! [`light::SrgbEncoder`]** — the encode LUT, and only that. [`light`] itself
//! has been consumed since PR 18: murmuration's `photo` and `sky` import
//! [`light::Rgb`], [`linear_to_srgb`] and [`srgb_to_linear`], so the transfer
//! is already covered by that plate's goldens, and it is the **table** that
//! had no caller outside its own tests until loom landed. Every pixel of that
//! plate is shaded in [`light::Rgb`] at nine samples and encoded through one
//! table, three channels at a time, so the LUT's length — an output-defining
//! constant, since a different length is a different quantisation — is now
//! covered by 11 pixel goldens and 4 flatness rows as well as by the unit
//! vectors below.
//!
//! The `FOUNDATION_VERSION` price is therefore no longer zero: a change to
//! [`noise`] today regenerates the tapestry's pixel goldens and may move its
//! flatness rows, and it grows toward §11.9's 132 as the plates land.
//!
//! # What is deliberately *not* here yet
//!
//! Anything with no consumer and no near-term one moves with the plate that
//! first needs it, not with the PR that created this module (PR plan, Phase
//! A). Named cases: sediment's CIE/Michel-Lévy integration (PR 21, with its
//! own regeneration test) and interference's cos/sin tables (PR 22).
//!
//! Cartography's two were named here as one line and arrived as two answers,
//! which is the distinction §7.2.6 draws rather than an inconsistency. The
//! **chamfer distance transform** came here, as the PR plan says it should:
//! it is a nearest-neighbour field with one correct answer, and the plate
//! chooses nothing about it but the mask. **D8 drainage stayed in the plate**,
//! because what it computes is not a distance but a *river* — where a channel
//! begins, how much catchment makes it one, what happens to a course that
//! closes into a basin (§7.10: "a closed course ends in a tarn"), and how the
//! staircase is meandered afterwards. Those are cartographic decisions, they
//! have no second consumer in the twelve, and §11.9 prices a shared one at 132
//! goldens against 11. The PR plan's own list names only the transform for
//! `field/`.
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
pub mod distance;
pub mod hilbert;
pub mod ink;
pub mod light;
pub mod noise;

pub use contour::{smooth, trace, traced_and_smoothed, Curve};
pub use distance::Nearest;
pub use ink::{bilinear_taps, splat_pixmap, Coverage};
pub use light::{linear_to_srgb, srgb_to_linear, Rgb, SrgbEncoder};
pub use noise::{fold_unit, quintic, quintic_slope, smoothstep, Curl, Noise, Warp};
