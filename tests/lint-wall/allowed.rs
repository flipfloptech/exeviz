//! Positive fixture for the lint wall (docs/DESIGN.md §10).
//!
//! Ordinary exeviz-shaped code: ordered containers, integer math, and the
//! IEEE-754 exact float operations. `scripts/lint-wall.sh` requires this file
//! to compile clean under the same `clippy-driver` invocation that must reject
//! `banned.rs`, so an over-broad wall is caught too.

#![deny(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types
)]
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};

// §10 mechanism 3 — ordered containers are the substitute.
pub fn ordered_map() -> BTreeMap<u32, u32> {
    let mut m = BTreeMap::new();
    m.insert(1, 2);
    m
}

pub fn ordered_set() -> BTreeSet<u32> {
    BTreeSet::from([3, 1, 2])
}

// §10 mechanism 11 — IEEE-exact operations stay on hardware: + - * / and sqrt.
pub fn exact_float_ops(x: f64, y: f64) -> f64 {
    let sum = x + y;
    let diff = x - y;
    let prod = x * y;
    let quot = x / y;
    let root = (x * x + y * y).sqrt();
    sum + diff + prod + quot + root
}

// §6.3 — the unit-interval conversion, written with exact operations only.
pub fn unit_interval(noise: u64) -> f64 {
    (noise >> 11) as f64 / 9_007_199_254_740_992.0
}

// Transcendentals go through the pure-Rust libm crate; spelled here as the
// free-function form the wall points contributors at (§10 mechanism 11).
pub fn transcendental_call_shape(x: f64) -> f64 {
    // `libm::sin(x)` in real code; this fixture links no crates, so the shape
    // is asserted by the free-function call syntax, not by a real libm call.
    fn sin(v: f64) -> f64 {
        v
    }
    sin(x)
}
