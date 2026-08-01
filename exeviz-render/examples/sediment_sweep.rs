//! **The visual and numeric sweep behind the sediment plate's constants**
//! (design §7.7, §11.11).
//!
//! Reads one sidecar, prints the census §12.3 asks for, and writes the plate,
//! its `Plate::ground` and the two named controls — the "amoeba" reach and the
//! unclamped grain spacing — so the two §7.7 repairs can be looked at as well
//! as measured.
//!
//! ```text
//! cargo run --release --example sediment_sweep -- /tmp/ls.json /tmp/sweep 512
//! ```
//!
//! What the columns mean:
//!
//! * `zones` — after §12.3's cap, over the merge's own candidate count.
//! * `nuclei` — accepted, over the grid cells offered (§12.3's canvas-area
//!   bound).
//! * `host%` — the fraction of the frame that is country rock, which is §7.7's
//!   "the wall mostly sits *outside* the frame" as a number.
//! * `radius%` — the largest zone's share of the depth range at `bytes^0.62`
//!   and at `bytes^1`, which is §7.7's "linear thickness gives 70% of the
//!   radius to `.text`".
//! * `M` / `F%` — §11.11.1's flatness pair.
//! * `ink%` / `depth` — §11.11.5's ink pair against this plate's own ground.
//!
//! Writing files is the *example's* job, not the library's: nothing in
//! `exeviz-render` touches the filesystem (B1).

use exeviz_core::features::Features;
use exeviz_render::field::noise::Noise;
use exeviz_render::flatness::{self, Flatness, Ink};
use exeviz_render::plate::{FurnitureMode, Plate, RenderOpts};
use exeviz_render::plates::sediment::cavity::{self, Cavity};
use exeviz_render::plates::sediment::optics::{self, Gamut, MichelLevy};
use exeviz_render::plates::sediment::{self, Sediment};
use exeviz_render::png;
use exeviz_render::seed::PlateSeeds;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(sidecar), Some(outdir)) = (args.first(), args.get(1)) else {
        eprintln!("usage: sediment_sweep <sidecar.json> <outdir> [size]");
        std::process::exit(2);
    };
    let size: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(512);
    let text = std::fs::read_to_string(sidecar).unwrap_or_else(|error| {
        eprintln!("reading {sidecar}: {error}");
        std::process::exit(2);
    });
    let features = Features::from_json_str(&text).unwrap_or_else(|error| {
        eprintln!("parsing {sidecar}: {error}");
        std::process::exit(2);
    });
    std::fs::create_dir_all(outdir).expect("output directory");
    let stem = std::path::Path::new(sidecar).file_stem().map_or_else(
        || "subject".to_owned(),
        |s| s.to_string_lossy().into_owned(),
    );

    let opts = RenderOpts::new(size, true);
    let census = sediment::describe(&features, &opts).expect("a deposit");
    println!(
        "{stem}: zones {}/{}{} · {} levels · {} bands · {} bulges · nuclei {}/{} ({:.2}%) · \
         {} fractures · {} veins · host {:.2}% · radius {:.1}% (linear {:.1}%)",
        census.zones,
        census.zone_candidates,
        if census.zones_capped { " CAPPED" } else { "" },
        census.levels,
        census.bands,
        census.bulges,
        census.nuclei,
        census.nucleus_candidates,
        100.0 * census.nuclei as f64 / census.nucleus_candidates as f64,
        census.fractures,
        census.veins,
        100.0 * census.host_fraction,
        100.0 * census.thickest_share,
        100.0 * census.thickest_share_linear,
    );

    // §7.7's first normative optics rule, over the entries it applies to.
    let shipped = MichelLevy::new();
    let clipped = MichelLevy::with_gamut(Gamut::Clip);
    let mut out = 0_usize;
    let (mut here, mut there) = (0.0_f64, 0.0_f64);
    for index in 0..optics::TABLE_LEN {
        let gamma = MichelLevy::gamma_of(index);
        let raw = optics::xyz_to_linear_srgb(optics::interference_xyz(gamma));
        if raw.r.min(raw.g).min(raw.b) >= 0.0 {
            continue;
        }
        out += 1;
        here += optics::saturation(shipped.entry(index));
        there += optics::saturation(clipped.entry(index));
    }
    let population = out as f64;
    println!(
        "  gamut: {out}/{} entries out of gamut; chroma {:.4} desaturated against {:.4} clipped \
         (+{:.1}%)",
        optics::TABLE_LEN,
        here / population,
        there / population,
        100.0 * (there / here - 1.0),
    );

    // §7.7's second normative optics rule, as four path lengths.
    println!(
        "  modulation: +80 nm walks {:.3} at Γ=400 and {:.3} at Γ=1600; +20% walks {:.3} and \
         {:.3}",
        optics::hue_path(&shipped, 400.0, 480.0),
        optics::hue_path(&shipped, 1600.0, 1680.0),
        optics::hue_path(&shipped, 400.0, 480.0),
        optics::hue_path(&shipped, 1600.0, 1920.0),
    );

    // §7.7's grain-spacing clamp: how often it fires, and what the frame
    // looks like without it.
    let deposit =
        sediment::deposit_of(&features, &opts, sediment::Slab::Section).expect("a deposit");
    println!(
        "  clamp: {} of {} cells asked past the ceiling ({:.3}%); unclaimed {:.3}% shipped \
         against {:.3}% unclamped",
        deposit.grains.clamped(),
        deposit.grains.candidates(),
        100.0 * deposit.grains.clamped() as f64 / deposit.grains.candidates() as f64,
        100.0 * sediment::unclaimed_fraction(&deposit, 192),
        100.0
            * sediment::unclaimed_fraction(
                &sediment::deposit_unclamped(&features, &opts).expect("a deposit"),
                192
            ),
    );

    let drawn = Sediment.render(&features, &opts).expect("a render").pixmap;
    let ground = Sediment.ground(&features, &opts).expect("a ground").pixmap;
    // The two §7.7 optics rules, as renders: how far each regression moves
    // the picture, against the plate itself.
    for (name, tuned) in [
        ("oil slick", sediment::Optics::OIL_SLICK),
        ("tie dye", sediment::Optics::TIE_DYE),
    ] {
        let other = sediment::render_tuned(&features, &opts, tuned)
            .expect("a render")
            .pixmap;
        let a = flatness::luma_plane(&drawn);
        let b = flatness::luma_plane(&other);
        let mut moved = 0_usize;
        let mut worst = 0.0_f64;
        let mut total = 0.0_f64;
        for (here, there) in a.iter().zip(&b) {
            let delta = (here - there).abs();
            if delta >= 2.0 {
                moved += 1;
                total += delta;
            }
            worst = worst.max(delta);
        }
        let against = flatness::measure_ink_plate(&other, &ground, opts, FurnitureMode::None);
        write(outdir, &features, &stem, &name.replace(' ', "-"), &other);
        println!(
            "  {name:<10}: {:.2}% of pixels move >= 2 codes (mean {:.2}, worst {:.2}) · \
             ink {:.4}% at depth {:.3}",
            100.0 * moved as f64 / a.len() as f64,
            if moved == 0 {
                0.0
            } else {
                total / moved as f64
            },
            worst,
            against.coverage,
            against.depth,
        );
    }

    let flat = flatness::measure_plate(&drawn, opts, FurnitureMode::None);
    let ink = flatness::measure_ink_plate(&drawn, &ground, opts, FurnitureMode::None);
    report("plate", &flat, Some(&ink));
    report(
        "ground",
        &flatness::measure_plate(&ground, opts, FurnitureMode::None),
        None,
    );
    write(outdir, &features, &stem, "plate", &drawn);
    write(outdir, &features, &stem, "ground", &ground);

    // The two §7.7 repairs, as pictures rather than as sentences.
    let seeds = PlateSeeds::from_features("sediment", &features).expect("seeds");
    let sample = f64::from(size) * 2.0;
    let scale = sample / 2048.0;
    let sections = features
        .container
        .sections
        .iter()
        .filter(|section| section.file_size > 0)
        .count();
    let amoeba = Cavity::with_reach(
        sections,
        sample,
        scale,
        seeds.noise("cavity"),
        Noise::from_seed(&seeds.layer_seed("warp")),
        cavity::AMOEBA_REACH,
    );
    println!(
        "  reach: shipped host {:.2}% against the amoeba's {:.2}%",
        100.0
            * sediment::host_fraction(
                &Cavity::build(
                    &features,
                    sample,
                    scale,
                    seeds.noise("cavity"),
                    Noise::from_seed(&seeds.layer_seed("warp")),
                ),
                sample,
                192,
            ),
        100.0 * sediment::host_fraction(&amoeba, sample, 192),
    );
}

fn report(label: &str, flat: &Flatness, ink: Option<&Ink>) {
    match ink {
        Some(ink) => println!(
            "  {label:<7} M {:>8.3} · F {:>6.2}% · {} blocks · ink {:.4}% at depth {:.3}",
            flat.median_sigma, flat.flat_percent, flat.blocks, ink.coverage, ink.depth
        ),
        None => println!(
            "  {label:<7} M {:>8.3} · F {:>6.2}% · {} blocks",
            flat.median_sigma, flat.flat_percent, flat.blocks
        ),
    }
}

fn write(outdir: &str, features: &Features, stem: &str, label: &str, pixmap: &tiny_skia::Pixmap) {
    let path = std::path::Path::new(outdir).join(format!("{stem}.{label}.png"));
    let metadata = png::PngMetadata::new(features, &Sediment, &Default::default());
    std::fs::write(&path, png::encode(pixmap, &metadata).expect("encode")).expect("write");
    println!("  wrote {}", path.display());
}
