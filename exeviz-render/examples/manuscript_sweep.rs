//! **The visual and numeric sweep behind the manuscript plate's constants**
//! (design §7.11, §11.11).
//!
//! Reads one sidecar, prints the census §12.3 asks for and the measurements
//! §7.11's own claims are made of, and writes the plate, its `Plate::ground`,
//! the ground it rejected and the three live controls, so each can be looked
//! at as well as measured.
//!
//! ```text
//! cargo run --release --example manuscript_sweep -- /tmp/ls.json /tmp/sweep 512
//! ```
//!
//! What the columns mean:
//!
//! * `verses` — set, over the records offered, after §12.3's 512 cap.
//! * `mute` — records with nothing drawable in them (§7.11's hostile-input
//!   row 3).
//! * `elided` — verses whose shared stem was abbreviated, which is the
//!   population §7.11's Elision claim is about.
//! * `versals` — coloured capitals, against what the page would carry with
//!   §7.11's thinning rule off.
//! * `M` / `F%` — §11.11.1's flatness pair.
//! * `ink%` / `depth` — §11.11.5's ink pair against this plate's own ground.
//!
//! Writing files is the *example's* job, not the library's: nothing in
//! `exeviz-render` touches the filesystem (B1).

use exeviz_core::features::Features;
use exeviz_render::flatness::{self, Flatness, Ink};
use exeviz_render::plate::{FurnitureMode, Plate, RenderOpts};
use exeviz_render::plates::manuscript::ornament::{Bar, Leafing};
use exeviz_render::plates::manuscript::{self, hand, scripture, Leaf, Manuscript, Port};
use exeviz_render::png;

const MODE: FurnitureMode = FurnitureMode::Integral;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(sidecar), Some(outdir)) = (args.first(), args.get(1)) else {
        eprintln!("usage: manuscript_sweep <sidecar.json> <outdir> [size]");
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
    let page = manuscript::describe(&features);
    let census = page.census;
    println!(
        "{stem}: verses {}/{}{} · mute {} · overlong {} · books {} · champs {} · elided {} \
         ({:.1}%) · versals {} (gilt {})",
        census.verses,
        census.offered,
        if census.verses_capped() {
            " CAPPED"
        } else {
            ""
        },
        census.mute,
        census.overlong,
        census.books,
        census.champs,
        census.elided,
        100.0 * census.elided as f64 / (census.verses.max(1) as f64),
        census.versals,
        census.gilt,
    );
    println!(
        "  stalks {}/{}{}{} · medallions {}/{}{} · compartments {} · initial {:?} over {} lines \
         · unclaimed {:.2}%",
        page.stalks,
        page.stalks_offered,
        if page.caps.contains("manuscript_stalks") {
            " CAPPED"
        } else {
            ""
        },
        if page.vine_degraded {
            " (degraded)"
        } else {
            ""
        },
        page.medallions,
        page.medallions_offered,
        if page.caps.contains("manuscript_medallions") {
            " CAPPED"
        } else {
            ""
        },
        page.compartments,
        page.initial,
        page.initial_rows,
        100.0 * page.unclaimed,
    );
    println!("  caps: {:?}", page.caps.names());

    // §7.11's versal-thinning claim, as the two counts it compares.
    let thick = thick_versals(&features);
    println!(
        "  versals: {} thinned against {} unthinned ({:.1}% of {} verses would be capitals)",
        census.versals,
        thick,
        100.0 * thick as f64 / (census.verses.max(1) as f64),
        census.verses,
    );

    // §7.11's lettering arithmetic, at the shipped pen.
    let body = hand::Hand::body(f64::from(size) / 2048.0 * hand::BODY_CAP_PX);
    let nib = body.nib();
    println!(
        "  pen: {:.1}° · vertical {:.4} · horizontal {:.4} · along the nib {:.2e} · x-height \
         {:.3} nibs",
        body.pen_deg,
        nib.thickness_along(0.0, 1.0) / nib.width,
        nib.thickness_along(1.0, 0.0) / nib.width,
        {
            let (hx, hy) = nib.half();
            nib.thickness_along(hx, hy) / nib.width
        },
        body.x_heights_per_nib(),
    );

    let drawn = Manuscript
        .render(&features, &opts)
        .expect("a render")
        .pixmap;
    let ground = Manuscript
        .ground(&features, &opts)
        .expect("a ground")
        .pixmap;
    let skin = manuscript::render_skin(&features, &opts)
        .expect("a skin")
        .pixmap;

    let flat = flatness::measure_plate(&drawn, opts, MODE);
    let ink = flatness::measure_ink_plate(&drawn, &ground, opts, MODE);
    report("plate", &flat, Some(&ink));
    report(
        "ground",
        &flatness::measure_plate(&ground, opts, MODE),
        Some(&flatness::measure_ink_plate(&ground, &ground, opts, MODE)),
    );
    report(
        "skin",
        &flatness::measure_plate(&skin, opts, MODE),
        Some(&flatness::measure_ink_plate(&drawn, &skin, opts, MODE)),
    );

    // §11.8.1 rule 4: the prototype's nine parameters, and each of them alone.
    let reconstruction = manuscript::render_ported(
        &features,
        &opts,
        Leaf::Page,
        Bar::PerEdge,
        Leafing::Acanthus,
        Port::PROTOTYPE,
    )
    .expect("a render")
    .pixmap;
    let flat = flatness::measure_plate(&reconstruction, opts, MODE);
    let ink = flatness::measure_ink_plate(&reconstruction, &ground, opts, MODE);
    println!(
        "  prototype   M {:>8.3} · F {:>6.2}% · ink {:.4}% at depth {:.3} · {:.2}% of pixels move",
        flat.median_sigma,
        flat.flat_percent,
        ink.coverage,
        ink.depth,
        100.0 * moved_pixels(&drawn, &reconstruction),
    );
    write(outdir, &features, &stem, "prototype", &reconstruction);
    for (name, port) in [
        (
            "heavy nib",
            Port {
                heavy_nib: true,
                ..Port::SHIPPED
            },
        ),
        (
            "proto feet",
            Port {
                proto_feet: true,
                ..Port::SHIPPED
            },
        ),
        (
            "proto great pen",
            Port {
                proto_great_pen: true,
                ..Port::SHIPPED
            },
        ),
        (
            "proto initial ground",
            Port {
                proto_initial_ground: true,
                ..Port::SHIPPED
            },
        ),
        (
            "proto champ sprays",
            Port {
                proto_champ_sprays: true,
                ..Port::SHIPPED
            },
        ),
        (
            "proto compartments",
            Port {
                proto_compartments: true,
                ..Port::SHIPPED
            },
        ),
        (
            "proto medallions",
            Port {
                proto_medallions: true,
                ..Port::SHIPPED
            },
        ),
        (
            "proto handedness",
            Port {
                proto_handedness: true,
                ..Port::SHIPPED
            },
        ),
        (
            "proto leading",
            Port {
                proto_leading: true,
                ..Port::SHIPPED
            },
        ),
    ] {
        let other = manuscript::render_ported(
            &features,
            &opts,
            Leaf::Page,
            Bar::PerEdge,
            Leafing::Acanthus,
            port,
        )
        .expect("a render")
        .pixmap;
        let flat = flatness::measure_plate(&other, opts, MODE);
        let ink = flatness::measure_ink_plate(&other, &ground, opts, MODE);
        println!(
            "  {name:<21}: M {:>8.3} · F {:>6.2}% · ink {:.4}% at depth {:.3} · {:.2}% moved",
            flat.median_sigma,
            flat.flat_percent,
            ink.coverage,
            ink.depth,
            100.0 * moved_pixels(&drawn, &other),
        );
    }

    // The two live controls, as renders: how far each defect §7.11 names
    // moves the picture.
    for (name, leaf, bar, leafing) in [
        (
            "endpoint-box",
            Leaf::Page,
            Bar::EndpointBox,
            Leafing::Acanthus,
        ),
        ("ribbon-leaf", Leaf::Page, Bar::PerEdge, Leafing::Ribbon),
    ] {
        let other = manuscript::render_leaf(&features, &opts, leaf, bar, leafing)
            .expect("a render")
            .pixmap;
        let moved = moved_pixels(&drawn, &other);
        let against = flatness::measure_ink_plate(&other, &ground, opts, MODE);
        write(outdir, &features, &stem, name, &other);
        println!(
            "  {name:<13}: {:.2}% of pixels move >= 2 codes · ink {:.4}% at depth {:.3}",
            100.0 * moved,
            against.coverage,
            against.depth,
        );
    }

    write(outdir, &features, &stem, "plate", &drawn);
    write(outdir, &features, &stem, "ground", &ground);
    write(outdir, &features, &stem, "skin", &skin);
}

/// How many versals the page would carry with §7.11's thinning rule off —
/// one per verse that is not an elision.
fn thick_versals(features: &Features) -> usize {
    let (blocks, _) = scripture::compile(features);
    blocks
        .iter()
        .filter_map(|block| match block {
            scripture::Block::Body(words, _) => Some(words),
            scripture::Block::Rubric(_) => None,
        })
        .flat_map(|words| words.iter())
        .filter(|word| word.punctus.is_some())
        .count()
}

fn moved_pixels(a: &tiny_skia::Pixmap, b: &tiny_skia::Pixmap) -> f64 {
    let here = flatness::luma_plane(a);
    let there = flatness::luma_plane(b);
    let moved = here
        .iter()
        .zip(&there)
        .filter(|(a, b)| (*a - *b).abs() >= 2.0)
        .count();
    moved as f64 / here.len() as f64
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
    let metadata = png::PngMetadata::new(
        features,
        &Manuscript,
        &exeviz_render::plate::CapReport::none(),
    );
    std::fs::write(&path, png::encode(pixmap, &metadata).expect("encode")).expect("write");
    println!("  wrote {}", path.display());
}
