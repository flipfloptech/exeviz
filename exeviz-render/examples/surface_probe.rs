//! Render the PR 9 probe surface to a PNG and print its BLAKE3.
//!
//! This exists for one reason: **cross-process determinism cannot be observed
//! from inside one process** (§11.4). The integration tests prove the render
//! is a pure function within a process; this binary lets a sweep run it in
//! separate processes, under different working directories, locales, time
//! zones, environments and thread counts, and byte-compare the results.
//!
//! PR 10 owns the real harness, over real plates and committed goldens. Until
//! a plate exists, this is what the foundation is measured with — so it shares
//! `tests/support/mod.rs` with the tests rather than drawing its own surface.
//!
//! ```text
//! cargo run --example surface_probe -- out.png [size] [furniture|no-furniture] [degenerate]
//! ```
//!
//! Prints `<blake3>  <path>`. Writing the file is the *example's* job, not the
//! library's: nothing in `exeviz-render` touches the filesystem (B1).

#[path = "../tests/support/mod.rs"]
mod support;

use exeviz_render::plate::{ArcWeighting, RenderOpts};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = args.first().cloned().unwrap_or_else(|| {
        eprintln!("usage: surface_probe <out.png> [size] [furniture|no-furniture] [degenerate]");
        std::process::exit(2);
    });
    let size: u32 = args
        .get(1)
        .and_then(|value| value.parse().ok())
        .unwrap_or(512);
    let furniture = args.get(2).is_none_or(|value| value != "no-furniture");
    let degenerate = args.iter().any(|value| value == "degenerate");

    let features = if degenerate {
        support::degenerate_features()
    } else {
        support::sample_features()
    };
    let opts = RenderOpts::new(size, furniture, ArcWeighting::Sqrt);
    let bytes = support::probe_png(&features, opts);

    if let Err(error) = std::fs::write(&path, &bytes) {
        eprintln!("surface_probe: cannot write {path}: {error}");
        std::process::exit(5);
    }
    println!("{}  {path}", blake3::hash(&bytes).to_hex());
}
