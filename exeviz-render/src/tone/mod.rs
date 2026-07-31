//! Shared tone mapping (design §7.2.6) — `FOUNDATION_VERSION` 1.
//!
//! > interference, murmuration and tapestry each solved the same tone-mapping
//! > problem; the third solution was the good one.
//!
//! | module | what it owns | ported from |
//! |---|---|---|
//! | [`pivot`] | percentile pivots from a log-magnitude histogram | interference |
//! | [`curve`] | `asinh` and `log1p` compression, gamma, the shadow/highlight pair, local contrast and its blur | interference (compression), tapestry (two-radius recombination) |
//! | [`absorb`] | Beer–Lambert accumulation and slab compositing | murmuration |
//! | [`standardize`] | per-class σ-standardisation with its span floor | tapestry |
//!
//! # The order a tone chain applies them
//!
//! 1. **Pivot** — [`pivot::LogHistogram::pivot`] against the field's own
//!    magnitude histogram, so the exposure is the binary's and not a constant.
//! 2. **Local contrast**, optionally — [`curve::local_contrast`] against a
//!    blurred copy, which turns one global exposure into a per-region one.
//! 3. **Compress** — [`curve::asinh`] or [`curve::log1p`] on the pivoted
//!    value.
//! 4. **Shadow and highlight** — [`curve::lift`] and [`curve::shoulder`].
//! 5. **Colour**, last, and in linear light
//!    ([`field::light`](crate::field::light)).
//!
//! [`standardize`] is the alternative first step for a field that is *not* a
//! physical accumulation: a per-class distribution of a bounded measurement,
//! where a percentile stretch is wrong because the distributions are bimodal
//! (its own module docs explain at length).
//!
//! Every function here is monotone, pure, and covered by a committed vector.
//! None of them chooses a colour.
//!
//! # What consumes this, and what does not
//!
//! **The tapestry (§7.3) is the first consumer**, since PR 13: it takes
//! [`standardize`]'s per-class σ-standardisation — parameters and all, through
//! [`Standardization::tapestry`] — for its cell tone, and [`curve::box_blur`]
//! three times per render, twice on the grid and once along the Hilbert index.
//! Those two are therefore covered by that plate's 30 pixel goldens and 4
//! flatness rows as well as by the committed vectors here, and a change to
//! either moves pictures: mutating the tapestry's blur radius by one moves all
//! three dogfooding renders and ~3 points of its median block σ.
//!
//! [`pivot`] and [`absorb`] are still unconsumed — the committed vectors are
//! the whole of their coverage — and their first consumers are interference
//! (PR 22) and murmuration (PR 18).

pub mod absorb;
pub mod curve;
pub mod pivot;
pub mod standardize;

pub use absorb::{composite, opacity, over};
pub use curve::{asinh, box_blur, gamma, lift, local_contrast, log1p, shoulder};
pub use pivot::LogHistogram;
pub use standardize::{Distribution, Standardization, Stretch};
