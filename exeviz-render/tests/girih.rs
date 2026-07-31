//! The girih plate, exercised end to end on synthetic sidecars (design §7.14).
//!
//! The unit tests in `src/plates/girih/` pin each mechanism — the multigrid,
//! the zonogon merge, Hankin's corner rule, the weave, the parameter table.
//! This file pins the *plate*: that it is a pure function of `Features`, that
//! it draws something on every degenerate-but-valid sidecar instead of
//! panicking (§9.6 reserves panics for our own bugs), and that the composition
//! is the same picture at every canvas size rather than a different one.
//!
//! Real binaries are covered where the analysis is: `exeviz-cli`'s golden,
//! determinism and corpus harnesses (§11.3, §11.4, `girih_corpus.rs`). What
//! only this file can do is hand the plate a sidecar no analysis would produce.

mod support;

use exeviz_render::plate::{Plate, RenderOpts};
use exeviz_render::plates::{girih, Girih};
use exeviz_render::png::{self, PngMetadata};
use tiny_skia::Pixmap;

use support::{degenerate_features, sample_features};

fn render(features: &exeviz_core::features::Features, size: u32, furniture: bool) -> Pixmap {
    Girih
        .render(features, &RenderOpts::new(size, furniture))
        .expect("girih renders")
        .into_pixmap()
}

/// How many distinct colours a pixmap holds — a cheap "something was drawn"
/// probe a flat fill cannot pass.
fn distinct_colors(pixmap: &Pixmap) -> usize {
    pixmap
        .data()
        .chunks_exact(4)
        .map(<[u8]>::to_vec)
        .collect::<std::collections::BTreeSet<_>>()
        .len()
}

#[test]
fn a_panel_is_drawn_and_is_not_a_flat_sheet() {
    let features = sample_features();
    let pixmap = render(&features, 512, true);
    assert_eq!((pixmap.width(), pixmap.height()), (512, 512));
    assert!(
        distinct_colors(&pixmap) > 64,
        "only {} colours — no panel was drawn",
        distinct_colors(&pixmap)
    );
}

/// §10: the render is a pure function of `(Features, RenderOpts, versions)`.
#[test]
fn the_same_sidecar_draws_the_same_panel_every_time() {
    let features = sample_features();
    let opts = RenderOpts::new(512, true);
    let a = Girih.render(&features, &opts).expect("girih renders");
    let b = Girih.render(&features, &opts).expect("girih renders");
    assert_eq!(a.pixmap.data(), b.pixmap.data());
    // The §12.3 report is part of the output, so it is part of what two runs
    // have to agree about (§7.4.4).
    assert_eq!(a.caps, b.caps);
    // …and through the encoder, which is where a stray clock or map iteration
    // would show up instead.
    let metadata = PngMetadata::new(&features, &Girih, &a.caps);
    let one = png::encode(&a.pixmap, &metadata).expect("it encodes");
    let two = png::encode(&b.pixmap, &metadata).expect("it encodes");
    assert_eq!(one, two);
}

/// `--size` is a printing decision, not a compositional one: the panel is the
/// same panel at every canvas size (§7.1's linear scale rule).
#[test]
fn the_composition_does_not_depend_on_the_canvas_size() {
    let features = sample_features();
    let stats = girih::describe(&features).expect("it describes");
    for size in [512_u32, 768, 1024] {
        let rendered = Girih
            .render(&features, &RenderOpts::new(size, true))
            .expect("girih renders");
        assert_eq!(rendered.pixmap.width(), size);
        assert!(distinct_colors(&rendered.pixmap) > 32);
        // …and so is the §12.3 report, which §12.3 permits to depend on
        // `RenderOpts` and which girih's does not: the panel is built in
        // tiling units from `Params::derive`, so the same sidecar caps the
        // same way at every canvas. One provenance row per size can therefore
        // stand for both sizes (§11.3) — for *this* plate, checked here.
        assert_eq!(
            rendered.caps, stats.caps,
            "the panel's caps moved with the canvas at {size}²"
        );
    }
    // The geometry is computed in tiling units, so `describe` has no size to
    // take — which is the same statement from the other side.
    assert_eq!(
        stats,
        girih::describe(&features).expect("it describes"),
        "describe is not a pure function of Features"
    );
}

/// A sidecar with nothing in it — no container, no code, no bytes, a `Raw`
/// format, `u64::MAX` in every lane — renders rather than panicking or
/// dividing by zero (§9.6, §7.14's degraded form).
#[test]
fn the_most_degenerate_valid_sidecar_still_draws_a_panel() {
    let features = degenerate_features();
    let stats = girih::describe(&features).expect("it describes");
    assert!(!stats.code_tier);
    assert!(stats.tiles() > 100, "{} tiles", stats.tiles());
    assert!(stats.caps.is_empty());
    let pixmap = render(&features, 512, true);
    assert!(distinct_colors(&pixmap) > 32);
    // …and with the furniture off, where the inscription that reads the empty
    // filename is not drawn at all.
    let bare = render(&features, 512, false);
    assert!(distinct_colors(&bare) > 32);
}

/// Every scheme lane 0 can select draws, and they draw *differently* — the
/// palette is a real parameter and not four names for one panel (§7.2.5).
#[test]
fn all_four_schemes_render_and_differ() {
    let mut seen = std::collections::BTreeSet::new();
    for lane in 0..4_u64 {
        let mut features = sample_features();
        features.identity.sketch[0] = lane;
        let pixmap = render(&features, 512, true);
        seen.insert(blake3::hash(pixmap.data()).to_hex().to_string());
    }
    assert_eq!(seen.len(), 4, "two schemes drew the same pixels");
}

/// Each symmetry order draws a different panel, and all three are reachable —
/// the visible half of §7.14's `m = 4 + (lane₂ mod 3)`.
#[test]
fn all_three_symmetry_orders_render_and_differ() {
    let mut seen = std::collections::BTreeSet::new();
    let mut orders = std::collections::BTreeSet::new();
    for lane in 0..3_u64 {
        let mut features = sample_features();
        features.identity.sketch[2] = lane;
        orders.insert(girih::symmetry_order(&features.identity.sketch));
        let pixmap = render(&features, 512, true);
        seen.insert(blake3::hash(pixmap.data()).to_hex().to_string());
    }
    assert_eq!(orders.len(), 3, "lane 2 did not reach all three orders");
    assert_eq!(seen.len(), 3, "two symmetry orders drew the same pixels");
}

/// The grid offsets are the load-bearing input (§7.14), so moving one of their
/// lanes must move the tiling — and moving a lane the plate does not read must
/// not.
#[test]
fn the_offset_lanes_move_the_panel_and_the_others_do_not() {
    let base = sample_features();
    let reference = blake3::hash(render(&base, 512, true).data())
        .to_hex()
        .to_string();

    for lane in 4..8 {
        let mut moved = base.clone();
        moved.identity.sketch[lane] ^= 0x9e37_79b9_7f4a_7c15;
        let hash = blake3::hash(render(&moved, 512, true).data())
            .to_hex()
            .to_string();
        assert_ne!(hash, reference, "lane {lane} did not move the tiling");
    }

    // Lane 1 is the hue nudge, which §7.14's parameter table does not give
    // this plate: a historical scheme at +6° is not that scheme, so the plate
    // takes lane 0 and nothing else from the palette lanes.
    let mut untouched = base.clone();
    untouched.identity.sketch[1] ^= 0x9e37_79b9_7f4a_7c15;
    assert_eq!(
        blake3::hash(render(&untouched, 512, true).data())
            .to_hex()
            .to_string(),
        reference,
        "lane 1 moved a pixel; this plate reads no hue nudge"
    );
}

/// §7.4.5: `--no-furniture` suppresses the integral inscription, and the plate
/// declares `Integral` so the flag is not a no-op.
#[test]
fn furniture_is_the_inscription_band() {
    use exeviz_render::plate::FurnitureMode;
    assert_eq!(Girih.furniture_mode(), FurnitureMode::Integral);
    assert!(Girih.furniture_mode().honours_no_furniture());

    let features = sample_features();
    let with = render(&features, 512, true);
    let without = render(&features, 512, false);
    assert_ne!(with.data(), without.data());
}

/// A hand-edited sidecar is an input error, not a panic (§9.6, §7.1).
#[test]
fn a_hand_edited_fingerprint_is_an_error_rather_than_a_panic() {
    let mut features = sample_features();
    features.identity.fingerprint = "not a fingerprint".to_owned();
    let error = Girih
        .render(&features, &RenderOpts::new(512, true))
        .unwrap_err();
    assert!(error.to_string().contains("identity.fingerprint"));
    assert!(girih::describe(&features).is_err());
}
