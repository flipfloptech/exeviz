//! The sheet's furniture: the engraved frame, the compass rose, the scale of
//! address space, the title cartouche and the references panel (design §7.10,
//! §7.4.5).
//!
//! `FurnitureMode::Integral` — "cartography sets a cartouche in open water" —
//! so `--no-furniture` suppresses the three marginal items (cartouche, rose,
//! references) and leaves the sheet itself: the frame, the chequered band and
//! the marginal index are the *plate's edge* rather than its caption, and a
//! full-bleed engraving still has a plate edge.
//!
//! §7.4.5 fixes the contents: "Contents must cover at least what the shared
//! band carries — filename, format/arch/size, fingerprint prefix, plate id and
//! version, tool version — in the plate's own typography."
//! `the_cartouche_carries_everything_the_band_would` holds all five, and the
//! prototype carried three of them.
//!
//! # The anchoring rule
//!
//! §7.10: "cartouche, rose, references | placed by sampling 4–6 candidate
//! anchors and taking the one with the most open water that collides with
//! nothing already placed". [`open_water`] is that rule, and it is on §7.10's
//! **Authored** list — the candidate positions are the plate's, identically on
//! every subject; which one is used is the binary's coastline's decision.

use exeviz_core::features::{Arch, BinaryFormat, Features};

use super::field::Terrain;
use super::ink::{
    bytes_label, caps, draw_text, grouped, pen, ring, stroke_points, Align, Inks, Type,
};
use super::paint::MapRect;
use crate::canvas::{polygon_path, Canvas, Point, TAU};

/// Outer rule inset, as a fraction of the canvas.
const RULE_OUTER: f64 = 0.0265;

/// Inner edge of the chequered band.
const RULE_INNER: f64 = 0.0375;

/// Where the map begins.
const MAP_INSET: f64 = 0.0495;

/// Chequer divisions per side of the border band.
const DIVISIONS: usize = 24;

/// Marginal index letters across the top and bottom.
const INDEX_LETTERS: [&str; 8] = ["A", "B", "C", "D", "E", "F", "G", "H"];

/// The map area for a canvas of `size` pixels.
pub(super) fn map_rect(size: f64) -> MapRect {
    let inset = size * MAP_INSET;
    MapRect {
        x0: inset,
        y0: inset,
        side: size - 2.0 * inset,
    }
}

/// The engraved border: heavy rule, chequered band, hairline, index letters.
pub(super) fn frame(canvas: &mut Canvas, size: f64, inks: &Inks, scale: f64) {
    let outer = size * RULE_OUTER;
    let inner = size * RULE_INNER;
    let map = map_rect(size);

    rect_outline(canvas, outer, size - outer, inks.ink, 2.4 * scale);
    let band_outer = outer + 3.2 * scale;
    let band_inner = inner;
    #[allow(clippy::cast_precision_loss)]
    let span = (size - 2.0 * band_outer) / DIVISIONS as f64;
    for step in (0..DIVISIONS).step_by(2) {
        #[allow(clippy::cast_precision_loss)]
        let a = band_outer + span * step as f64;
        let b = a + span;
        // top, bottom, left, right
        fill_rect(canvas, a, band_outer, b, band_inner, inks.ink);
        fill_rect(
            canvas,
            size - b,
            size - band_inner,
            size - a,
            size - band_outer,
            inks.ink,
        );
        fill_rect(canvas, band_outer, size - b, band_inner, size - a, inks.ink);
        fill_rect(canvas, size - band_inner, a, size - band_outer, b, inks.ink);
    }
    rect_outline(canvas, band_outer, size - band_outer, inks.ink, 0.9 * scale);
    rect_outline(canvas, band_inner, size - band_inner, inks.ink, 0.9 * scale);
    // Hairline round the map itself.
    rect_outline(canvas, map.x0, map.x0 + map.side, inks.ink, 1.5 * scale);

    // Marginal index: letters across, numerals down.
    let style = Type::tracked(9.0 * scale, 1.6 * scale).with_weight(1.0 * scale);
    for (step, label) in INDEX_LETTERS.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let fraction = (step as f64 + 0.5) / INDEX_LETTERS.len() as f64;
        let x = map.x0 + map.side * fraction;
        draw_text(
            canvas,
            label,
            Point::new(x, outer - 5.0 * scale),
            style,
            Align::Center,
            inks.ink_soft,
        );
        draw_text(
            canvas,
            label,
            Point::new(x, size - outer + 13.0 * scale),
            style,
            Align::Center,
            inks.ink_soft,
        );
        let numeral = format!("{}", step + 1);
        let y = map.y0 + map.side * fraction;
        draw_text(
            canvas,
            &numeral,
            Point::new(outer - 8.0 * scale, y + 3.5 * scale),
            style,
            Align::Center,
            inks.ink_soft,
        );
        draw_text(
            canvas,
            &numeral,
            Point::new(size - outer + 8.0 * scale, y + 3.5 * scale),
            style,
            Align::Center,
            inks.ink_soft,
        );
    }
}

fn rect_outline(canvas: &mut Canvas, low: f64, high: f64, colour: tiny_skia::Color, width: f64) {
    // A rectangle closes, so it is stroked closed (§11.3.1): four corners and
    // the first repeated as the fifth, which is what `ring_path` wants.
    let points = [
        Point::new(low, low),
        Point::new(high, low),
        Point::new(high, high),
        Point::new(low, high),
        Point::new(low, low),
    ];
    super::ink::stroke_ring(canvas, &points, colour, &pen(width));
}

fn fill_rect(canvas: &mut Canvas, x0: f64, y0: f64, x1: f64, y1: f64, colour: tiny_skia::Color) {
    #[allow(clippy::cast_possible_truncation)]
    if let Some(rect) = tiny_skia::Rect::from_ltrb(x0 as f32, y0 as f32, x1 as f32, y1 as f32) {
        canvas.fill_rect(rect, colour);
    }
}

/// Find the emptiest water box of the given size among a set of candidate
/// anchors — so the furniture lands on the ocean rather than on a city
/// (§7.10's anchoring rule).
///
/// The score is the fraction of a 9×7 sample grid over the box that is water,
/// less a flat penalty for every box already placed that it would overlap.
/// A **fixed** sample grid and a fixed candidate list: no search, no
/// convergence (§10 mechanism 4), and the answer is a function of the
/// coastline alone.
pub(super) fn open_water(
    terrain: &Terrain,
    candidates: &[(f64, f64)],
    half_width: f64,
    half_height: f64,
    taken: &[(f64, f64, f64, f64)],
) -> (f64, f64) {
    let mut best = (f64::MIN, *candidates.first().unwrap_or(&(0.5, 0.5)));
    for (cu, cv) in candidates.iter().copied() {
        let mut water = 0.0;
        let mut total = 0.0;
        for sy in 0..7 {
            for sx in 0..9 {
                let u = cu + half_width * (f64::from(sx) / 4.0 - 1.0);
                let v = cv + half_height * (f64::from(sy) / 3.0 - 1.0);
                total += 1.0;
                if !terrain.is_land(u.clamp(0.0, 1.0), v.clamp(0.0, 1.0)) {
                    water += 1.0;
                }
            }
        }
        let mut score = water / total;
        for (tu, tv, tw, th) in taken.iter().copied() {
            let overlap_x = (half_width + tw) - (cu - tu).abs();
            let overlap_y = (half_height + th) - (cv - tv).abs();
            if overlap_x > 0.0 && overlap_y > 0.0 {
                score -= 4.0;
            }
        }
        if score > best.0 {
            best = (score, (cu, cv));
        }
    }
    best.1
}

/// A sixteen-point rose, engraved: long cardinals with a light and a dark
/// half, short intercardinals, a graduated ring.
pub(super) fn compass_rose(
    canvas: &mut Canvas,
    centre: Point,
    radius: f64,
    inks: &Inks,
    scale: f64,
) {
    let hairline = pen(0.8 * scale);

    ring(canvas, centre, radius, inks.ink_soft, 1.0 * scale);
    ring(canvas, centre, radius * 0.93, inks.ink_soft, 0.7 * scale);
    for step in 0..72 {
        let angle = TAU * f64::from(step) / 72.0;
        let long = step % 9 == 0;
        let inner = radius * if long { 0.86 } else { 0.90 };
        let a = polar(centre, inner, angle);
        let b = polar(centre, radius * 0.93, angle);
        stroke_points(canvas, &[a, b], inks.ink_soft, &hairline);
    }

    // Points: 4 long, 4 medium, 8 short; each with one inked half and one
    // open, which is how an engraved rose reads as three-dimensional without a
    // gradient.
    for step in 0..16 {
        let angle = TAU * f64::from(step) / 16.0 - TAU / 4.0;
        let (length, width) = match step % 4 {
            0 => (radius * 0.86, radius * 0.13),
            2 => (radius * 0.60, radius * 0.10),
            _ => (radius * 0.38, radius * 0.06),
        };
        let tip = polar(centre, length, angle);
        let left = polar(centre, width, angle - TAU / 4.0);
        let right = polar(centre, width, angle + TAU / 4.0);
        if let Some(path) = polygon_path(&[centre, left, tip]) {
            canvas.fill_path(&path, inks.ink);
        }
        if let Some(path) = polygon_path(&[centre, right, tip]) {
            canvas.stroke_path_with_stroke(&path, inks.ink, &pen(0.8 * scale));
        }
    }

    // North star and lettering — the one place other than the capital where
    // the accent appears.
    let north = polar(centre, radius * 0.86, -TAU / 4.0);
    if let Some(path) = polygon_path(&[
        Point::new(north.x, north.y - radius * 0.20),
        Point::new(north.x + radius * 0.075, north.y - radius * 0.06),
        Point::new(north.x, north.y + radius * 0.02),
        Point::new(north.x - radius * 0.075, north.y - radius * 0.06),
    ]) {
        canvas.fill_path(&path, inks.accent);
    }
    let style = Type::tracked(radius * 0.20, radius * 0.03).with_weight(0.9 * scale);
    for (label, angle) in [
        ("E", 0.0),
        ("S", TAU / 4.0),
        ("W", TAU / 2.0),
        ("N", 3.0 * TAU / 4.0),
    ] {
        let at = polar(centre, radius * 1.20, angle);
        draw_text(
            canvas,
            label,
            Point::new(at.x, at.y + radius * 0.08),
            style,
            Align::Center,
            inks.ink,
        );
    }
}

fn polar(centre: Point, radius: f64, angle: f64) -> Point {
    Point::new(
        centre.x + radius * libm::cos(angle),
        centre.y + radius * libm::sin(angle),
    )
}

/// The scale of the survey (§7.10): "a chequered **square**, because the map
/// is area-filling: this much paper holds that much address space".
///
/// The unit is the power of two nearest the hinted square, so two sheets of
/// different subjects can be compared by eye — and the number printed under it
/// is a real conversion, not a caption.
pub(super) fn scale_key(
    canvas: &mut Canvas,
    centre: Point,
    bytes_per_pixel_squared: f64,
    hint: f64,
    inks: &Inks,
    scale: f64,
) {
    let target = hint * hint * bytes_per_pixel_squared;
    let mut unit = 1_u64;
    #[allow(clippy::cast_precision_loss)]
    while (unit as f64) < target && unit < 1 << 62 {
        unit = unit.saturating_mul(2);
    }
    // Round to the *nearer* power of two in the ratio sense, so a square that
    // wants 1.4 KiB is drawn as 1 KiB rather than 2.
    #[allow(clippy::cast_precision_loss)]
    if (unit as f64) / target > target / (unit as f64 / 2.0).max(1.0) {
        unit = (unit / 2).max(1);
    }
    #[allow(clippy::cast_precision_loss)]
    let side = ((unit as f64) / bytes_per_pixel_squared.max(1e-12)).sqrt();
    let side = side.clamp(hint * 0.55, hint * 1.7);
    let x0 = centre.x - side * 0.5;
    let y0 = centre.y - side * 0.5;

    let cells = 4;
    let step = side / f64::from(cells);
    for row in 0..cells {
        for column in 0..cells {
            if (row + column) % 2 == 0 {
                continue;
            }
            let mut chequer = inks.ink;
            chequer.set_alpha(0.55);
            fill_rect(
                canvas,
                x0 + step * f64::from(column),
                y0 + step * f64::from(row),
                x0 + step * f64::from(column + 1),
                y0 + step * f64::from(row + 1),
                chequer,
            );
        }
    }
    rect_outline_at(canvas, x0, y0, x0 + side, y0 + side, inks.ink, 1.1 * scale);

    draw_text(
        canvas,
        "SCALE OF THE SURVEY",
        Point::new(centre.x, y0 - 11.0 * scale),
        Type::tracked(8.0 * scale, 2.6 * scale).with_weight(0.9 * scale),
        Align::Center,
        inks.ink_soft,
    );
    draw_text(
        canvas,
        &format!("THIS SQUARE = {} OF ADDRESS SPACE", bytes_label(unit)),
        Point::new(centre.x, y0 + side + 14.0 * scale),
        Type::tracked(8.5 * scale, 1.5 * scale).with_weight(0.95 * scale),
        Align::Center,
        inks.ink,
    );
}

fn rect_outline_at(
    canvas: &mut Canvas,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    colour: tiny_skia::Color,
    width: f64,
) {
    let points = [
        Point::new(x0, y0),
        Point::new(x1, y0),
        Point::new(x1, y1),
        Point::new(x0, y1),
        Point::new(x0, y0),
    ];
    super::ink::stroke_ring(canvas, &points, colour, &pen(width));
}

/// Every line of the cartouche, as text — the same strings the plate draws,
/// so a test can read them without rasterising (§7.4.5's five requirements
/// plus §7.10's contour interval).
///
/// The order is the order they are set: the dedication, the title, then the
/// particulars, the survey line, the interval, the plate line and the
/// fingerprint.
pub(super) fn cartouche_lines(
    features: &Features,
    contour_bits: f64,
    ports: u64,
    plate_version: u32,
) -> Vec<String> {
    let title = caps(&crate::png::transliterate_latin1(&features.input.filename));
    vec![
        "A CHOROGRAPHICAL SURVEY OF THE LANDS OF".to_owned(),
        title,
        format!(
            "{} · {} · {} BYTES",
            format_kind(features.input.format),
            format_arch(&features.input.arch),
            grouped(features.input.file_size)
        ),
        format!(
            "{} SETTLEMENTS · {} PROVINCES · {} PORTS",
            grouped(features.code.functions.len() as u64),
            grouped(features.container.sections.len() as u64),
            grouped(ports)
        ),
        format!("CONTOUR INTERVAL {contour_bits:.2} BITS OF ENTROPY"),
        // §7.4.5's last two: the plate and the tool that cut it. The prototype
        // carried neither, which is the one place its cartouche was short of
        // what the shared band carries.
        format!(
            "CARTOGRAPHY V{plate_version} · EXEVIZ {}",
            caps(&crate::png::transliterate_latin1(&features.tool_version))
        ),
        fingerprint_line(features),
    ]
}

/// The fingerprint, in four groups of sixteen hex characters.
fn fingerprint_line(features: &Features) -> String {
    let fingerprint = features.identity.fingerprint.as_str();
    let groups: Vec<&str> = (0..4)
        .filter_map(|index| fingerprint.get(index * 16..(index + 1) * 16))
        .collect();
    if groups.is_empty() {
        caps(fingerprint)
    } else {
        caps(&groups.join("  "))
    }
}

/// Where the cartouche goes and what it has to say — the plate's own
/// measurements, so the panel's geometry and its contents arrive as one value
/// rather than as nine parameters.
#[derive(Debug, Clone, Copy)]
pub(super) struct Panel {
    /// Centre of the panel, in canvas pixels.
    pub(super) centre: Point,
    /// Its width, in canvas pixels.
    pub(super) width: f64,
    /// The contour interval in bits of entropy (§7.10's own conversion).
    pub(super) contour_bits: f64,
    /// How many imported libraries the subject has.
    pub(super) ports: u64,
    /// This plate's `PLATE_VERSION`, which §7.4.5 asks the caption to carry.
    pub(super) plate_version: u32,
}

/// Height of the cartouche panel, in reference pixels.
const CARTOUCHE_HEIGHT: f64 = 166.0;

/// Cap height of the cartouche's title, in reference pixels, before it is
/// fitted to the panel.
const TITLE_CAP: f64 = 30.0;

/// Smallest the title is ever set at, in reference pixels.
///
/// A title that will not fit at this size is middle-truncated instead of set
/// smaller: below about 15 px the engraved letterforms lose their strokes and
/// a long filename becomes a grey bar.
const TITLE_CAP_FLOOR: f64 = 15.0;

/// Longest filename set whole, in characters, before
/// [`font::middle_truncate`](crate::font::middle_truncate) elides its middle.
const TITLE_CHARS: usize = 30;

/// Air between the title and the panel's inner rule, as a fraction of the
/// panel width.
const TITLE_MARGIN: f64 = 0.09;

/// The title, fitted to the panel: truncated if it is very long, then set at
/// whatever cap height fits the width it has.
///
/// Both halves are needed and the second is the one the prototype was missing:
/// its title was set at a fixed 30 px and `elf64-x86_64-pie-unstripped.elf` ran
/// a third of the way out of the panel on both sides, straight over the
/// coastline.
///
/// **The second half is untested, and this sentence claimed otherwise.** It
/// cited a sweep called the_cartouche_title_is_fitted_to_its_panel — spelled
/// without backticks here because it is a retracted name rather than a
/// citation — and no test of that or of any other name exists. Measured:
/// `fitted_title` is named at exactly two places in the tree, this definition
/// and the one call in [`cartouche`], so nothing drives it at a second filename
/// length and its only cover is whichever names the golden fixtures happen to
/// carry. PR 22b's stale-citation check found the citation; the claim is
/// withdrawn here rather than repaired, because the §11.8.1 rule 5 sweep over
/// the lengths a real subject can produce is a test to write and a lint PR is
/// not where it gets written. **It is owed.**
fn fitted_title(title: &str, width: f64, scale: f64) -> (String, Type) {
    let text = caps(&crate::font::middle_truncate(title, TITLE_CHARS));
    let available = width * (1.0 - 2.0 * TITLE_MARGIN);
    let mut cap = TITLE_CAP * scale;
    let style = |cap: f64| Type::tracked(cap, cap * 0.233).with_weight(cap * 0.077);
    let full = style(cap).width(&text);
    if full > available && full > 0.0 {
        cap = (cap * available / full).max(TITLE_CAP_FLOOR * scale);
    }
    (text, style(cap))
}

/// The title cartouche: an opaque panel with a ruled border, the subject's
/// name, its particulars and its fingerprint (§7.4.5's `Integral` contents).
pub(super) fn cartouche(
    canvas: &mut Canvas,
    features: &Features,
    panel: Panel,
    inks: &Inks,
    scale: f64,
) {
    let Panel {
        centre,
        width,
        contour_bits,
        ports,
        plate_version,
    } = panel;
    let lines = cartouche_lines(features, contour_bits, ports, plate_version);
    let (title, title_style) = fitted_title(&lines[1], width, scale);
    let head_style = Type::tracked(10.0 * scale, 3.2 * scale).with_weight(1.0 * scale);
    let body_style = Type::tracked(9.5 * scale, 1.7 * scale).with_weight(0.95 * scale);
    let hex_style = Type::tracked(8.0 * scale, 1.3 * scale).with_weight(0.85 * scale);

    let height = CARTOUCHE_HEIGHT * scale;
    let half_w = width * 0.5;
    let half_h = height * 0.5;
    let x0 = centre.x - half_w;
    let y0 = centre.y - half_h;
    let x1 = centre.x + half_w;
    let y1 = centre.y + half_h;

    let mut ground = inks.halo;
    ground.set_alpha(0.93);
    fill_rect(canvas, x0, y0, x1, y1, ground);
    rect_outline_at(canvas, x0, y0, x1, y1, inks.ink, 1.9 * scale);
    rect_outline_at(
        canvas,
        x0 + 4.5 * scale,
        y0 + 4.5 * scale,
        x1 - 4.5 * scale,
        y1 - 4.5 * scale,
        inks.ink_soft,
        0.8 * scale,
    );
    // Corner pips.
    for (cx, cy) in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
        let d = 6.5 * scale;
        let diamond = [
            Point::new(cx, cy - d),
            Point::new(cx + d, cy),
            Point::new(cx, cy + d),
            Point::new(cx - d, cy),
        ];
        if let Some(path) = polygon_path(&diamond) {
            canvas.fill_path(&path, inks.ink);
        }
    }

    let mut y = y0 + 24.0 * scale;
    draw_text(
        canvas,
        &lines[0],
        Point::new(centre.x, y),
        head_style,
        Align::Center,
        inks.ink_soft,
    );
    y += 34.0 * scale;
    draw_text(
        canvas,
        &title,
        Point::new(centre.x, y),
        title_style,
        Align::Center,
        inks.ink,
    );
    y += 12.0 * scale;
    stroke_points(
        canvas,
        &[
            Point::new(x0 + 26.0 * scale, y),
            Point::new(x1 - 26.0 * scale, y),
        ],
        inks.ink_soft,
        &pen(0.8 * scale),
    );
    y += 16.0 * scale;
    for line in &lines[2..6] {
        draw_text(
            canvas,
            line,
            Point::new(centre.x, y),
            body_style,
            Align::Center,
            inks.ink,
        );
        y += 15.0 * scale;
    }
    draw_text(
        canvas,
        &lines[6],
        Point::new(centre.x, y + 3.0 * scale),
        hex_style,
        Align::Center,
        inks.ink_soft,
    );
}

fn format_kind(format: BinaryFormat) -> &'static str {
    match format {
        BinaryFormat::Elf32 => "ELF32",
        BinaryFormat::Elf64 => "ELF64",
        BinaryFormat::Pe32 => "PE32",
        BinaryFormat::Pe32Plus => "PE32+",
        BinaryFormat::Raw => "RAW",
    }
}

fn format_arch(arch: &Arch) -> String {
    match arch {
        Arch::X86 => "X86".to_owned(),
        Arch::X86_64 => "X86-64".to_owned(),
        Arch::Other(name) => caps(&crate::png::transliterate_latin1(name)),
    }
}

/// Height of the references panel, in reference pixels.
const REFERENCES_HEIGHT: f64 = 236.0;

/// The references panel: what the marks mean, and how much address space a
/// square of paper holds. One panel rather than two, so the sheet carries four
/// pieces of furniture and not five.
pub(super) fn references(
    canvas: &mut Canvas,
    centre: Point,
    width: f64,
    bytes_per_pixel_squared: f64,
    inks: &Inks,
    scale: f64,
) {
    let height = REFERENCES_HEIGHT * scale;
    let x0 = centre.x - width * 0.5;
    let y0 = centre.y - height * 0.5;
    let x1 = centre.x + width * 0.5;
    let y1 = centre.y + height * 0.5;
    let mut ground = inks.halo;
    ground.set_alpha(0.90);
    fill_rect(canvas, x0, y0, x1, y1, ground);
    rect_outline_at(canvas, x0, y0, x1, y1, inks.ink, 1.5 * scale);
    rect_outline_at(
        canvas,
        x0 + 3.6 * scale,
        y0 + 3.6 * scale,
        x1 - 3.6 * scale,
        y1 - 3.6 * scale,
        inks.ink_soft,
        0.7 * scale,
    );
    draw_text(
        canvas,
        "REFERENCES",
        Point::new(centre.x, y0 + 19.0 * scale),
        Type::tracked(9.5 * scale, 3.4 * scale).with_weight(1.0 * scale),
        Align::Center,
        inks.ink,
    );
    key(
        canvas,
        Point::new(x0 + 24.0 * scale, y0 + 40.0 * scale),
        inks,
        scale,
    );
    let divider_y = y0 + 104.0 * scale;
    stroke_points(
        canvas,
        &[
            Point::new(x0 + 14.0 * scale, divider_y),
            Point::new(x1 - 14.0 * scale, divider_y),
        ],
        inks.ink_soft,
        &pen(0.7 * scale),
    );
    scale_key(
        canvas,
        Point::new(centre.x, divider_y + 52.0 * scale),
        bytes_per_pixel_squared,
        74.0 * scale,
        inks,
        scale,
    );
}

/// A small key of the symbols the sheet uses.
fn key(canvas: &mut Canvas, at: Point, inks: &Inks, scale: f64) {
    let style = Type::tracked(8.5 * scale, 1.4 * scale).with_weight(0.9 * scale);
    let mut y = at.y;
    let step = 15.0 * scale;
    let x = at.x;

    let entries: [(&str, u8); 4] = [
        ("CITY · A FUNCTION OF GREAT EXTENT", 3),
        ("TOWN · VILLAGE · HAMLET", 2),
        ("PORT · AN IMPORTED LIBRARY", 4),
        ("TRUNK ROAD · HEAVIEST CALL TRAFFIC", 5),
    ];
    for (label, tier) in entries {
        match tier {
            5 => {
                let a = Point::new(x - 6.0 * scale, y - 3.0 * scale);
                let b = Point::new(x + 6.0 * scale, y - 3.0 * scale);
                for offset in [-1.1 * scale, 1.1 * scale] {
                    stroke_points(
                        canvas,
                        &[Point::new(a.x, a.y + offset), Point::new(b.x, b.y + offset)],
                        inks.road,
                        &pen(0.7 * scale),
                    );
                }
            }
            4 => super::draw_port_mark(canvas, Point::new(x, y - 3.0 * scale), inks, scale),
            other => super::draw_town_mark(
                canvas,
                Point::new(x, y - 3.0 * scale),
                other,
                inks,
                scale,
                true,
            ),
        }
        draw_text(
            canvas,
            label,
            Point::new(x + 14.0 * scale, y),
            style,
            Align::Left,
            inks.ink,
        );
        y += step;
    }
}

/// How many bytes of address space one canvas pixel covers, on average: the
/// whole file spread over the map square, at this canvas size.
pub(super) fn bytes_per_pixel(features: &Features, map: MapRect) -> f64 {
    let pixels = map.side * map.side;
    if pixels <= 0.0 {
        return 1.0;
    }
    #[allow(clippy::cast_precision_loss)]
    {
        (features.input.file_size.max(1) as f64) / pixels
    }
}
