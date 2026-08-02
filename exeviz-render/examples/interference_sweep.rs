//! **The visual and numeric sweep behind the interference plate's constants**
//! (design §7.6, §11.11).
//!
//! Reads one sidecar, prints the census §12.3 asks about, and writes the
//! plate, its `Plate::ground`, the ground it rejected, and §7.6's own named
//! failure — one emitter per function — so the three can be looked at as well
//! as measured.
//!
//! ```text
//! cargo run --release --example interference_sweep -- /tmp/ls.json /tmp/sweep 512
//! ```
//!
//! What the columns mean:
//!
//! * `kept` — address samples that landed inside a function, over the 3,000
//!   offered (§12.3's fixed count). The rest are the holes in the address
//!   space, and they stay holes.
//! * `spacing` — mean neighbour spacing along the source curve, in reference
//!   pixels and then **in wavelengths**, which is §7.6's continuity criterion.
//! * `contrast` / `top1%` — the two speckle statistics, against a fully
//!   developed speckle field's exact 1.000 and 5.605%.
//! * `M` / `F%` — §11.11.1's flatness pair.
//! * `ink%` / `depth` — §11.11.5's ink pair against this plate's own ground.
//!
//! Writing files is the *example's* job, not the library's: nothing in
//! `exeviz-render` touches the filesystem (B1).

use exeviz_core::features::Features;
use exeviz_render::flatness::{self, Flatness, Ink};
use exeviz_render::plate::{FurnitureMode, Plate, RenderOpts};
use exeviz_render::plates::interference::source::Shape;
use exeviz_render::plates::interference::{self, field, source, Interference, Port};
use exeviz_render::png;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(sidecar), Some(outdir)) = (args.first(), args.get(1)) else {
        eprintln!("usage: interference_sweep <sidecar.json> <outdir> [size]");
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
    let census = interference::describe_at(&features, size, Shape::Subject);
    println!(
        "{stem}: kept {}/{} ({:.2}%) of {} functions · VA span {} · spacing {:.4} px = {:.4} λ \
         (λ {:.3} px) · amp [{:.4}, {:.4}] · k [{:.4}, {:.4}] · radius [{:.4}, {:.4}]",
        census.kept,
        census.offered,
        100.0 * census.coverage(),
        census.functions,
        census.va_span,
        census.spacing_px,
        census.spacing_in_wavelengths,
        census.wavelength_px,
        census.amp_range.0,
        census.amp_range.1,
        census.k_range.0,
        census.k_range.1,
        census.radius_range.0,
        census.radius_range.1,
    );

    // §7.6's claim, measured rather than repeated: the same plate with one
    // emitter per function instead of 3,000 address samples.
    let per_function = interference::describe_at(&features, size, Shape::PerFunction);
    println!(
        "{stem}: per-function control — {} emitters · spacing {:.4} px = {:.4} λ",
        per_function.kept, per_function.spacing_px, per_function.spacing_in_wavelengths,
    );

    // Everything that costs a full render is held to <= 1024²: this plate is
    // `O(pixels × emitters)` and one 2048² render is a quarter of a minute.
    let full = size <= 1_024;
    for (label, shape) in if full {
        Vec::from([
            ("plate", Shape::Subject),
            ("perfunction", Shape::PerFunction),
        ])
    } else {
        Vec::new()
    } {
        let built = source::build(&features, size, shape);
        let inside = emitters_inside(&built, size, field::SPECKLE_DISC);
        let field = field::sum(size, &built.emitters, field::BANDS);
        let speckle = field::speckle(&field, &built.emitters);
        println!(
            "{stem}: {label:<12} block contrast {:.4} (speckle {:.3}) · global {:.4} · top1% \
             {:.3}% (speckle {:.3}%) · {} blocks / {} px · {inside} emitters in the disc",
            speckle.contrast,
            field::SPECKLE_CONTRAST,
            speckle.global_contrast,
            speckle.top_share,
            field::SPECKLE_TOP_SHARE,
            speckle.blocks,
            speckle.pixels,
        );
    }

    let plate = Interference
        .render(&features, &opts)
        .expect("a render")
        .pixmap;
    let ground = Interference
        .ground(&features, &opts)
        .expect("a ground")
        .pixmap;
    let mode = FurnitureMode::None;
    let drawn = flatness::measure_plate(&plate, opts, mode);
    let bare = flatness::measure_plate(&ground, opts, mode);
    let ink = flatness::measure_ink_plate(&plate, &ground, opts, mode);
    println!(
        "{stem}: plate {} · ink {} | ground {}",
        show(drawn),
        show_ink(ink),
        show(bare),
    );

    // Everything below costs at least one more full render, and at 2048² this
    // plate is `O(pixels × emitters)` — a quarter of a minute each — so the
    // large-canvas sweep prints the geometry and the two sheets and stops.
    let mut extras: Vec<(&str, tiny_skia::Pixmap)> = Vec::new();
    if full {
        extras.push((
            "dark",
            interference::render_dark(&features, &opts)
                .expect("the rejected ground")
                .pixmap,
        ));
        extras.push((
            "perfunction",
            interference::render_wavefront(
                &features,
                &opts,
                Shape::PerFunction,
                field::BANDS,
                Port::SHIPPED,
            )
            .expect("the control")
            .pixmap,
        ));
        extras.push((
            "prototype",
            interference::render_ported(&features, &opts, Port::PROTOTYPE)
                .expect("the reconstruction")
                .pixmap,
        ));
        let unexposed = &extras[0].1;
        println!(
            "{stem}: rejected-ground {} · ink against it {}",
            show(flatness::measure_plate(unexposed, opts, mode)),
            show_ink(flatness::measure_ink_plate(&plate, unexposed, opts, mode)),
        );
        for (label, pixmap) in &extras[1..] {
            println!(
                "{stem}: {label:<12} {}",
                show(flatness::measure_plate(pixmap, opts, mode))
            );
        }
        // One prototype departure at a time.
        for (label, port) in [
            (
                "entropy at the function entry",
                Port {
                    entropy_at_function_entry: true,
                    ..Port::SHIPPED
                },
            ),
            (
                "amplitude +-87.5%",
                Port {
                    wide_amplitude: true,
                    ..Port::SHIPPED
                },
            ),
            (
                "the fine wobble",
                Port {
                    fine_wobble: true,
                    ..Port::SHIPPED
                },
            ),
            (
                "coded colour",
                Port {
                    coded_colour: true,
                    ..Port::SHIPPED
                },
            ),
        ] {
            let one = interference::render_ported(&features, &opts, port).expect("a render");
            println!(
                "{stem}: prototype departure restored — {label:<30} {}",
                show(flatness::measure_plate(&one.pixmap, opts, mode))
            );
        }
    }

    let mut sheets: Vec<(&str, &tiny_skia::Pixmap)> = vec![("plate", &plate), ("ground", &ground)];
    for (label, pixmap) in &extras {
        sheets.push((label, pixmap));
    }
    for (name, pixmap) in sheets {
        let path = format!("{outdir}/{stem}.{name}.png");
        let caps = exeviz_render::plate::CapReport::none();
        let bytes = png::encode(
            pixmap,
            &png::PngMetadata::new(&features, &Interference, &caps),
        )
        .expect("our own encoder");
        std::fs::write(&path, bytes).expect("writing the sheet");
        println!("wrote {path}");
    }
}

/// How many emitters sit inside the disc the speckle statistics use.
fn emitters_inside(built: &source::Source, size: u32, radius_frac: f64) -> usize {
    let half = f64::from(size) * 0.5;
    let reach = half * radius_frac;
    built
        .emitters
        .iter()
        .filter(|emitter| {
            let dx = f64::from(emitter.x) - half;
            let dy = f64::from(emitter.y) - half;
            libm::sqrt(dx * dx + dy * dy) <= reach
        })
        .count()
}

fn show(measured: Flatness) -> String {
    format!(
        "M {:.3} / F {:.2}%",
        measured.median_sigma, measured.flat_percent
    )
}

fn show_ink(measured: Ink) -> String {
    format!(
        "ink {:.4}% / depth {:.3}",
        measured.coverage, measured.depth
    )
}
