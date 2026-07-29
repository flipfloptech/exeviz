//! Negative fixture for the lint wall (docs/DESIGN.md §10, mechanisms 2, 3, 11).
//!
//! Every item below is a construct `clippy.toml` bans. `scripts/lint-wall.sh`
//! compiles this file with `clippy-driver` under the workspace lint levels and
//! **requires** it to be rejected — the wall is only a wall if it falls over
//! when pushed. The companion `allowed.rs` must compile clean under the same
//! invocation, so the wall cannot pass by rejecting everything.
//!
//! Compiled standalone (no dependencies), which is why `rand` constructs are
//! exercised as types/paths the crate does not link: those entries are checked
//! by review, not by this fixture (see scripts/lint-wall.sh).

#![deny(
    clippy::disallowed_macros,
    clippy::disallowed_methods,
    clippy::disallowed_types
)]
#![allow(dead_code, unused_variables)]

use std::collections::HashMap;

// §10 mechanism 3 — unordered containers in ordering-sensitive paths.
pub fn unordered_map() -> HashMap<u32, u32> {
    HashMap::new()
}

pub fn unordered_set() -> std::collections::HashSet<u32> {
    std::collections::HashSet::new()
}

// §10 mechanism 11 — std float transcendentals must go through `libm`.
pub fn std_transcendentals(x: f64, y: f32) -> f64 {
    let a = x.sin();
    let b = x.cos();
    let c = x.powf(2.5);
    let d = x.cbrt();
    let e = x.ln();
    let f = x.log2();
    let g = x.exp();
    let h = x.atan2(0.5);
    let i = f64::from(y.tanh());
    let j = f64::from(y.powi(3));
    a + b + c + d + e + f + g + h + i + j
}

// §10 mechanisms 2 and 11 — ambient state must never reach output.
pub fn ambient_state() -> u64 {
    let now = std::time::SystemTime::now();
    let started = std::time::Instant::now();
    let pid = std::process::id();
    let home = std::env::var("HOME").unwrap_or_default();
    let env_count = std::env::vars_os().count();
    let cwd = std::env::current_dir().ok();
    u64::from(pid) + home.len() as u64 + env_count as u64 + cwd.iter().count() as u64
}

pub fn debug_leftover(x: u32) -> u32 {
    dbg!(x)
}
