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
//! # Nothing calls this yet
//!
//! As with [`field`](crate::field): **no plate consumes `tone/` today**, so
//! the committed vectors are the whole of its coverage and no pixel golden or
//! flatness row exercises a line of it. The tapestry has no tone chain to
//! re-point — §7.3's σ-standardisation arrives with the rescue in PR 13, which
//! is this module's first consumer; interference (PR 22) is the first for
//! [`pivot`] and murmuration (PR 18) for [`absorb`].

pub mod absorb;
pub mod curve;
pub mod pivot;
pub mod standardize;

pub use absorb::{composite, opacity, over};
pub use curve::{asinh, box_blur, gamma, lift, local_contrast, log1p, shoulder};
pub use pivot::LogHistogram;
pub use standardize::{Distribution, Standardization, Stretch};
