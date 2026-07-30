//! Plate B — the Hilbert tapestry (design §7.3), `PLATE_VERSION` 1.
//!
//! The whole file, byte by byte, folded onto a square so that file locality
//! becomes 2-D locality: the classic byteplot made truthful to structure. This
//! is the plate that addresses **file offsets** (§7.3.2) — the map is total and
//! gap-free, because every byte of the file exists at exactly one offset —
//! while the mandala (PR 11) is the VA-space view. Everything VA-native the
//! tapestry draws (function outlines, thunk glyphs, the entry marker) arrives
//! through §4.8's translation, and everything with no file backing (BSS) is
//! simply not drawn.
//!
//! # What is on the page
//!
//! | Layer | Source | Section |
//! |---|---|---|
//! | cell field | `ClassMap` majority × opclass tint × hash grain × entropy | §7.3.3–§7.3.5 |
//! | function outlines | `Function::ranges` → offsets, boundary segments | §7.3.6 |
//! | entry marker | `InputInfo::entry_va`, gated on `format != Raw` | §7.3.7 |
//! | constellations | `Thunk::va` per `Import` | §7.3.7 |
//! | labels | top 24 imports by call volume | §7.3.7 |
//!
//! Compositing order is §7.3.9's, and it is normative: background → cell field
//! → outlines → entry marker → glyphs → labels → furniture band. Reordering is
//! a `PLATE_VERSION` bump, not a refactor.
//!
//! # Invariant B1, concretely
//!
//! Nothing in this module or its children reads a file. The one place that
//! would be tempting is per-cell entropy, and §7.3.4 exists precisely to close
//! it: cell entropy is an exact integer coverage-weighted mean over the
//! `EntropyCurve` windows the sidecar already carries, so `render --features
//! foo.json` with no binary present is byte-identical to rendering from the
//! binary. `cells::EntropyCursor` is that mean, held equal to the schema's own
//! [`EntropyCurve::mean_q`](exeviz_core::features::EntropyCurve::mean_q) by a
//! property test.
//!
//! # Output-defining decisions this plate froze, and where they live
//!
//! Four things decide pixels that §7.3 does not fix, and all four are now in
//! committed golden hashes. They are listed here because a reader looking for
//! "why does it draw *that*" arrives at this module, and because §2.4 exists so
//! that a deviation is met where the rule lives — an index is the closest a
//! plate can get to that from inside the code.
//!
//! | Decision | Design text | Where it is specified |
//! |---|---|---|
//! | grain is a nine-rung ladder | §7.3.5 says continuous `±(0.006 × level)` | `color::GRAIN_LADDER_HALF` |
//! | entropy keys the colour at `e_q >> 4` | §7.3.5 does not quantize | `color::ENTROPY_SHIFT` |
//! | cell → pixel is an exact integer box filter | §7.3.1 says only "nearest-edge alignment" | `GridRegion`, `Coverage`, below |
//!
//! A fourth row stood here until PR 11 and is now **resolved rather than
//! deviating**: the entry marker is drawn only when `format != Raw` *and*
//! `entry_va != 0`, and PR 10 recorded that as a contradiction because §7.3.7
//! then required only the first condition. The design rewrite adopted the
//! code's gate verbatim — "Drawn only when `format != Raw` **and**
//! `entry_va != 0`; a shared object has `e_entry = 0`" — so `draw_entry_marker`
//! now implements the specification instead of arguing with it, and §4.10
//! states the same rule for raw salvage. Nothing in the code changed; the row
//! is gone because the disagreement is.

mod cells;
mod color;
mod hilbert;
mod outlines;
mod overlay;

use exeviz_core::features::{BinaryFormat, ByteClass, Features, Function, Import, OpClass, Thunk};
use tiny_skia::{PathBuilder, Pixmap, Rect};

use crate::address::AddressMap;
use crate::canvas::{polyline_path, Canvas, Layout, Point};
use crate::font;
use crate::palette::Palette;
use crate::plate::{CostClass, FurnitureMode, Plate, RenderError, RenderOpts, Tier};
use crate::seed::{PlateSeeds, SketchParams};

use cells::{CellGeometry, ClassCursor, EntropyCursor, OwnerSweep};
use color::CellPalette;
use outlines::NO_SLOT;

/// This plate's `PLATE_VERSION` (§2.5, §14.3).
///
/// Bumped whenever the tapestry's output changes for the same `Features`;
/// stamped into `exeviz:plate_version` (§7.4.4) and coupled to the image
/// goldens by the §11.9 CI rule (`scripts/golden-version-rule.sh`).
pub const PLATE_VERSION: u32 = 1;

/// `Plate::id` — also the plate half of every layer-seed context (§6.1).
pub const ID: &str = "tapestry";

/// `Plate::description`, as `exeviz plates` prints it.
pub const DESCRIPTION: &str =
    "Hilbert tapestry: file offsets folded onto a square, cells colored by byte class, \
     functions outlined, imports as constellations";

/// The tapestry's own layer name for the per-cell lightness jitter (§6.1,
/// §7.3.5).
pub const LAYER_GRAIN: &str = "grain";

/// The tapestry's own layer name for constellation placement (§6.1, §7.3.7).
pub const LAYER_GLYPHS: &str = "glyphs";

/// §7.3.6's outline cap: 512 functions, selected by (instr_count desc,
/// entry_va asc).
pub const MAX_OUTLINED_FUNCTIONS: usize = 512;

/// §7.3.7 and §12.3's label cap.
pub const MAX_LABELS: usize = 24;

/// Longest label, in characters, before middle truncation (§7.2.7's shape,
/// shared).
const LABEL_MAX_CHARS: usize = 18;

/// Outline stroke width at the 2048² reference canvas (§7.3.6).
const OUTLINE_WIDTH_PX: f64 = 1.0;

/// Alpha for phase-2 (prologue-scan) functions — visible uncertainty
/// (§4.4.3, §7.3.6).
const PHASE2_ALPHA: f64 = 0.45;

/// Constellation glyph radius at the reference canvas (§7.3.7).
const GLYPH_RADIUS_PX: f64 = 7.0;

/// Constellation glyph stroke width at the reference canvas.
const GLYPH_WIDTH_PX: f64 = 1.4;

/// Entry-marker ring radius at the reference canvas (§7.3.7).
const ENTRY_RADIUS_PX: f64 = 11.0;

/// Entry-marker stroke width at the reference canvas.
const ENTRY_WIDTH_PX: f64 = 1.8;

/// Label cap height at the reference canvas.
const LABEL_CAP_PX: f64 = 15.0;

/// Gap between a glyph and its label, at the reference canvas.
const LABEL_GAP_PX: f64 = 5.0;

/// Padding added around a label's bounding box for the collision test.
const LABEL_PADDING_PX: f64 = 3.0;

/// Width of the hairline rule separating content from the furniture band
/// (§7.4.5).
const BAND_RULE_PX: f64 = 2.0;

/// Plate B (§7.3).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tapestry;

impl Plate for Tapestry {
    fn id(&self) -> &'static str {
        ID
    }

    fn version(&self) -> u32 {
        PLATE_VERSION
    }

    fn description(&self) -> &'static str {
        DESCRIPTION
    }

    /// `Tier::Bytes` (§7.1): the plate is defined for every input, including a
    /// raw-salvage bag of bytes, which is why it is the registry head and the
    /// default.
    fn requires(&self) -> Tier {
        Tier::Bytes
    }

    /// `FurnitureMode::Band` (§7.4.5) — the shared band, and the only plate
    /// that uses it. §7.3.1's content geometry is derived from the 0.90 split
    /// the band defines, so the two are one decision.
    fn furniture_mode(&self) -> FurnitureMode {
        FurnitureMode::Band
    }

    /// `CostClass::Fast` (§7.3): 2.7–7.5 s at 2048², measured and
    /// unoptimised.
    fn cost(&self) -> CostClass {
        CostClass::Fast
    }

    fn render(&self, features: &Features, opts: &RenderOpts) -> Result<Pixmap, RenderError> {
        render(features, opts)
    }
}

/// The whole plate, in §7.3.9's order.
fn render(features: &Features, opts: &RenderOpts) -> Result<Pixmap, RenderError> {
    let seeds = PlateSeeds::from_features(ID, features)?;
    let params = SketchParams::from_features(features);
    let palette = Palette::for_plate(features, &seeds);
    let layout = Layout::new(*opts);
    let mut canvas = Canvas::for_opts(*opts)?;

    // 1. Background fill.
    canvas.fill(palette.background().to_color());

    let geometry = CellGeometry::for_file(features.input.file_size);
    let address = AddressMap::from_sections(&features.container.sections);
    let outlined = select_outlined(&features.code.functions);
    let field = build_field(
        features, &palette, &seeds, params, geometry, &address, &outlined,
    )?;

    let Some(region) = GridRegion::new(layout, geometry.side, opts.size) else {
        // A content square that rounds to nothing: unreachable while `--size`
        // clamps to [512, 8192] (§7.1), and a background-only plate rather than
        // an error if that ever changes.
        draw_band_rule(&mut canvas, layout, &palette, *opts);
        return Ok(canvas.into_pixmap());
    };

    // 2. Cell field.
    paint_field(&mut canvas, region, &field, geometry.side);

    // 3. Function outlines.
    draw_outlines(&mut canvas, region, &field, &outlined, &palette, *opts);

    // 4. Entry marker.
    draw_entry_marker(
        &mut canvas,
        features,
        &address,
        geometry,
        region,
        &palette,
        *opts,
    );

    // 5 and 6. Constellation glyphs, then their labels.
    let constellations = constellations(features, &address, geometry, region);
    draw_glyphs(&mut canvas, &constellations, params, &palette, *opts);
    draw_labels(
        &mut canvas,
        features,
        &constellations,
        region,
        &palette,
        *opts,
    );

    // 7. Furniture band (contents are PR 12; the rule is §7.4.5's).
    draw_band_rule(&mut canvas, layout, &palette, *opts);

    Ok(canvas.into_pixmap())
}

// ---------------------------------------------------------------------------
// Grid ↔ canvas geometry (§7.3.1)
// ---------------------------------------------------------------------------

/// Where the `2^k × 2^k` grid lands on the canvas (§7.3.1).
///
/// > The grid maps to the canvas content square with nearest-edge alignment
/// > (cells are square).
///
/// Resolved as: the square's side is `floor(content side)` **pixels** and its
/// origin is the nearest pixel to the content square's origin. Three
/// consequences, each deliberate:
///
/// * the region is a whole number of pixels on both axes, so cells stay square
///   even though `0.90 · size` and `0.97 · size` are not integers;
/// * flooring rather than rounding the side keeps the square strictly above the
///   furniture band, which §7.3.1 requires ("flush above the band, never
///   overlapping it") — at 512² the band starts at y = 460.8 and the square
///   ends at y = 460;
/// * the grid is *not* snapped to whole pixels per cell, because it cannot be:
///   at `k = 11` on a 2048² canvas a cell is 0.9 px. Cell edges therefore fall
///   between pixels, and [`paint_field`] resolves that with exact integer area
///   coverage rather than by point sampling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct GridRegion {
    /// Left edge, in canvas pixels.
    x0: u32,
    /// Top edge, in canvas pixels.
    y0: u32,
    /// Side of the square, in canvas pixels.
    pixels: u32,
    /// Cells per axis, `2^k`.
    cells: u32,
}

impl GridRegion {
    /// The region for one render, or `None` if it rounds away to nothing.
    fn new(layout: Layout, cells: u32, canvas_size: u32) -> Option<Self> {
        let (origin, side) = layout.content_square();
        if !side.is_finite() || side < 1.0 || cells == 0 {
            return None;
        }
        // `side` is at most `size`, so the truncation is bounded by the canvas.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let pixels = (side.floor() as u32).min(canvas_size);
        if pixels == 0 {
            return None;
        }
        let place = |start: f64, span: u32| -> u32 {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let value = if start.is_finite() && start > 0.0 {
                (start + 0.5).floor() as u32
            } else {
                0
            };
            value.min(canvas_size.saturating_sub(span))
        };
        Some(GridRegion {
            x0: place(origin.x, pixels),
            y0: place(origin.y, pixels),
            pixels,
            cells,
        })
    }

    /// Canvas x of grid edge coordinate `g ∈ [0, cells]`.
    fn grid_x(self, g: f64) -> f64 {
        f64::from(self.x0) + g * f64::from(self.pixels) / f64::from(self.cells)
    }

    /// Canvas y of grid edge coordinate `g ∈ [0, cells]`.
    fn grid_y(self, g: f64) -> f64 {
        f64::from(self.y0) + g * f64::from(self.pixels) / f64::from(self.cells)
    }

    /// Canvas point at the centre of grid cell `(x, y)`.
    fn cell_center(self, x: u32, y: u32) -> Point {
        Point::new(
            self.grid_x(f64::from(x) + 0.5),
            self.grid_y(f64::from(y) + 0.5),
        )
    }

    /// Right edge of the region, in canvas pixels.
    fn right(self) -> f64 {
        f64::from(self.x0) + f64::from(self.pixels)
    }
}

// ---------------------------------------------------------------------------
// The cell field (§7.3.3 – §7.3.5)
// ---------------------------------------------------------------------------

/// One outlined function: its position in `Features.code.functions` and
/// whether it is canonical (§4.4.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Outlined {
    function: u32,
    phase1: bool,
}

/// §7.3.6's selection: 512 functions by (instr_count desc, entry_va asc).
fn select_outlined(functions: &[Function]) -> Vec<Outlined> {
    let mut order: Vec<(u32, u64, u32)> = functions
        .iter()
        .enumerate()
        .filter_map(|(position, function)| {
            u32::try_from(position)
                .ok()
                .map(|index| (function.instr_count, function.entry_va, index))
        })
        .collect();
    // (instr_count desc, entry_va asc, position asc) — total, so the selection
    // is a function of the sidecar's content and not of sort stability.
    order.sort_unstable_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    order.truncate(MAX_OUTLINED_FUNCTIONS);
    order
        .into_iter()
        .map(|(_, _, function)| Outlined {
            function,
            phase1: functions[function as usize].fingerprint_member,
        })
        .collect()
}

/// The rendered grid: one sRGB triple and one outline slot per cell, both in
/// row-major grid order.
#[derive(Debug)]
struct Field {
    colors: Vec<[u8; 3]>,
    owner: Vec<u16>,
}

/// Every function's dominant opclass, decoded once (§7.3.5's tint).
fn dominant_opclasses(functions: &[Function]) -> Result<Vec<Option<OpClass>>, RenderError> {
    functions
        .iter()
        .map(|function| {
            function.dominant_opclass().map_err(|error| {
                RenderError::malformed("code.functions[].opclass_mix_b64", format!("{error}"))
            })
        })
        .collect()
}

/// Walk the curve once, filling the colour and ownership grids (§7.3.3).
fn build_field(
    features: &Features,
    palette: &Palette,
    seeds: &PlateSeeds,
    params: SketchParams,
    geometry: CellGeometry,
    address: &AddressMap,
    outlined: &[Outlined],
) -> Result<Field, RenderError> {
    let side = geometry.side as usize;
    let mut cell_palette = CellPalette::new(palette, params.grain_level);
    let background = cell_palette.background();
    let mut field = Field {
        colors: vec![background; side * side],
        owner: vec![NO_SLOT; side * side],
    };

    let mut class_cursor = ClassCursor::new(&features.bytes.class_map)
        .map_err(|error| RenderError::malformed("bytes.class_map.runs_b64", format!("{error}")))?;
    let mut entropy_cursor = EntropyCursor::new(&features.bytes.entropy, features.input.file_size);
    let mut owner_sweep =
        OwnerSweep::new(&features.code.functions, address, features.input.file_size);
    let dominant = dominant_opclasses(&features.code.functions)?;
    let grain = seeds.noise(LAYER_GRAIN);
    // An empty code tier (§7.3.8), an unsupported ISA (§9.2) or raw salvage
    // (§4.10) claims no bytes at all: no tint, no outlines, pure Tier 1 — and
    // no reason to ask the sweep four million times.
    let owned = !owner_sweep.is_empty();

    // Function position → outline slot, for the grid the outline extractor
    // reads. Functions outside the 512 cap carry NO_SLOT and are invisible to
    // §7.3.6 while still owning their cells for §7.3.5's tint.
    let mut slot_of = vec![NO_SLOT; features.code.functions.len()];
    for (slot, entry) in outlined.iter().enumerate() {
        if let (Some(target), Ok(slot)) = (
            slot_of.get_mut(entry.function as usize),
            u16::try_from(slot),
        ) {
            *target = slot;
        }
    }

    for index in 0..geometry.count {
        let range = geometry.range(index);
        let (x, y) = hilbert::d2xy(geometry.order, index);
        let cell = y as usize * side + x as usize;
        if range.is_empty() {
            // Past EOF: background (§7.3.1). The cursors are monotone and this
            // cell has no bytes, so there is nothing for them to advance over.
            continue;
        }
        // A cell inside the file that the class map does not reach can only
        // come from a sidecar `Features::verify` would reject (§3.4's gap-free
        // rule); `Data` — "the default for mapped, unclassified bytes" (§3.6) —
        // is the truthful fallback, because the bytes do exist.
        let class = class_cursor.majority(range).unwrap_or(ByteClass::Data);
        let entropy_q = entropy_cursor.mean_q(range).unwrap_or(0);
        let owner = owned.then(|| owner_sweep.owner(range)).flatten();
        let tint = owner.and_then(|function| dominant.get(function as usize).copied().flatten());
        let grain_step = cell_palette.grain_step(grain, index);
        field.colors[cell] = cell_palette.color(class, tint, grain_step, entropy_q);
        if let Some(function) = owner {
            field.owner[cell] = slot_of.get(function as usize).copied().unwrap_or(NO_SLOT);
        }
    }

    Ok(field)
}

// ---------------------------------------------------------------------------
// Painting the field (§7.3.9 step 2)
// ---------------------------------------------------------------------------

/// Per-axis area coverage between the pixel grid and the cell grid.
///
/// Both grids are uniform over the same span, so coverage is exact in
/// integers: working in units of `1/(pixels · cells)` of the side, pixel `i`
/// spans `[i·cells, (i+1)·cells)` and cell `j` spans `[j·pixels, (j+1)·pixels)`.
/// Every weight is an integer and each pixel's weights sum to exactly `cells`,
/// so the resampling below has no floating point in it at all — the field is
/// bit-identical across the three golden triples before tiny-skia is involved.
#[derive(Debug)]
struct Coverage {
    /// First cell each pixel overlaps.
    first: Vec<u32>,
    /// Start of each pixel's weights in `weights`.
    offsets: Vec<u32>,
    /// Flattened weights.
    weights: Vec<u32>,
}

impl Coverage {
    fn new(pixels: u32, cells: u32) -> Self {
        let p = u64::from(pixels);
        let n = u64::from(cells);
        let mut first = Vec::with_capacity(pixels as usize);
        let mut offsets = Vec::with_capacity(pixels as usize + 1);
        let mut weights = Vec::new();
        for pixel in 0..p {
            let lo = pixel * n;
            let hi = lo + n;
            let start = lo / p;
            first.push(u32::try_from(start).unwrap_or(0));
            offsets.push(u32::try_from(weights.len()).unwrap_or(u32::MAX));
            let mut cell = start;
            while cell < n && cell * p < hi {
                let overlap = ((cell + 1) * p).min(hi) - (cell * p).max(lo);
                weights.push(u32::try_from(overlap).unwrap_or(u32::MAX));
                cell += 1;
            }
        }
        offsets.push(u32::try_from(weights.len()).unwrap_or(u32::MAX));
        Coverage {
            first,
            offsets,
            weights,
        }
    }

    /// `(first cell, weights)` for one pixel.
    fn entry(&self, pixel: usize) -> (usize, &[u32]) {
        let from = self.offsets[pixel] as usize;
        let to = self.offsets[pixel + 1] as usize;
        (self.first[pixel] as usize, &self.weights[from..to])
    }
}

/// Round half up, in `u64` — the same rule as
/// [`round_half_up_div`](exeviz_core::features::quant::round_half_up_div),
/// which `the_channel_rounding_is_the_schemas_rule` holds it to.
fn round_channel(weighted: u64, total: u64) -> u8 {
    if total == 0 {
        return 0;
    }
    let value = (2 * weighted + total) / (2 * total);
    u8::try_from(value.min(255)).unwrap_or(255)
}

/// Resample the cell grid onto the pixel grid and write it into the canvas
/// (§7.3.9 step 2).
///
/// The field is written straight into the pixmap rather than drawn as four
/// million rectangles: at `k = 11` the cells are sub-pixel, so a path per cell
/// would be both far slower and *less* faithful — an exact area average is the
/// picture a byteplot means, at every ratio of cells to pixels. Cells are
/// opaque, so premultiplied and straight alpha coincide and no compositing is
/// skipped by writing directly.
fn paint_field(canvas: &mut Canvas, region: GridRegion, field: &Field, cells: u32) {
    let n = cells as usize;
    let coverage = Coverage::new(region.pixels, cells);
    let total = u64::from(cells) * u64::from(cells);
    let canvas_size = canvas.size() as usize;
    let pixmap = canvas.pixmap_mut();
    let pixels = pixmap.pixels_mut();

    for py in 0..region.pixels as usize {
        let (cell_y, weights_y) = coverage.entry(py);
        let row = (region.y0 as usize + py) * canvas_size + region.x0 as usize;
        for px in 0..region.pixels as usize {
            let (cell_x, weights_x) = coverage.entry(px);
            let rgb = if weights_x.len() == 1 && weights_y.len() == 1 {
                // The common case while upsampling: the pixel is inside one
                // cell, so the average is that cell.
                field.colors[cell_y * n + cell_x]
            } else {
                let mut acc = [0_u64; 3];
                for (dy, &wy) in weights_y.iter().enumerate() {
                    let base = (cell_y + dy) * n + cell_x;
                    for (dx, &wx) in weights_x.iter().enumerate() {
                        let color = field.colors[base + dx];
                        let weight = u64::from(wy) * u64::from(wx);
                        acc[0] += weight * u64::from(color[0]);
                        acc[1] += weight * u64::from(color[1]);
                        acc[2] += weight * u64::from(color[2]);
                    }
                }
                [
                    round_channel(acc[0], total),
                    round_channel(acc[1], total),
                    round_channel(acc[2], total),
                ]
            };
            pixels[row + px] =
                tiny_skia::ColorU8::from_rgba(rgb[0], rgb[1], rgb[2], 255).premultiply();
        }
    }
}

// ---------------------------------------------------------------------------
// Outlines (§7.3.6)
// ---------------------------------------------------------------------------

/// Stroke every outlined function's boundary (§7.3.9 step 3).
fn draw_outlines(
    canvas: &mut Canvas,
    region: GridRegion,
    field: &Field,
    outlined: &[Outlined],
    palette: &Palette,
    opts: RenderOpts,
) {
    if outlined.is_empty() {
        return;
    }
    let extracted = outlines::extract(&field.owner, region.cells, outlined.len());
    let width = opts.px(OUTLINE_WIDTH_PX);
    for (slot, entry) in outlined.iter().enumerate() {
        let mut builder = PathBuilder::new();
        for run in &extracted.vertical[slot] {
            let x = region.grid_x(f64::from(run.axis));
            builder.move_to(x as f32, region.grid_y(f64::from(run.from)) as f32);
            builder.line_to(x as f32, region.grid_y(f64::from(run.to)) as f32);
        }
        for run in &extracted.horizontal[slot] {
            let y = region.grid_y(f64::from(run.axis));
            builder.move_to(region.grid_x(f64::from(run.from)) as f32, y as f32);
            builder.line_to(region.grid_x(f64::from(run.to)) as f32, y as f32);
        }
        let Some(path) = builder.finish() else {
            continue;
        };
        // §4.4.3: phase-2 finds draw at 45% alpha, so uncertainty is visible in
        // the artwork rather than only in the sidecar.
        let alpha = if entry.phase1 { 1.0 } else { PHASE2_ALPHA };
        canvas.stroke_path(&path, palette.accent().to_color_alpha(alpha), width);
    }
}

// ---------------------------------------------------------------------------
// Entry marker and constellations (§7.3.7)
// ---------------------------------------------------------------------------

/// The grid cell holding a file offset.
fn cell_at_offset(geometry: CellGeometry, offset: u64) -> Option<(u32, u32)> {
    if offset >= geometry.file_size {
        return None;
    }
    let index = offset / geometry.bytes_per_cell;
    (index < geometry.count).then(|| hilbert::d2xy(geometry.order, index))
}

/// The entry point's marker (§7.3.9 step 4).
///
/// Drawn only when the input **has** an entry point, which is two conditions
/// rather than §7.3.7's one.
///
/// * `format != Raw`, as §7.3.7 states: a raw-salvage input (§4.10) has no
///   container and hence no entry.
/// * `entry_va != 0`. §7.3.7 gives the Raw gate its reason — "`entry_va = 0`
///   must not paint a false marker" — and that reason is not particular to raw salvage:
///   **a shared object with `e_entry = 0` is the ordinary case**, and a PE DLL
///   with `AddressOfEntryPoint = 0` is too. Neither VA is an address; zero is
///   how both formats spell "there is no entry point".
///
///   Left ungated this is worse than a marker at cell 0, because §4.8's map is
///   built from *every* section and non-allocated sections (`.comment`,
///   `.shstrtab`, …) carry `va = 0`: on `libLLVM.so.22.1` the marker landed in
///   `.comment`, 144 MB into the file, pointing at a byte no execution has ever
///   reached. No real entry point can be at VA 0 — neither kernel maps page
///   zero — so the gate cannot suppress a true marker.
///
/// A VA that translates to no file byte — a hand-edited sidecar, or an entry in
/// BSS — draws nothing either, for the same reason §7.3.2 does not outline BSS.
fn draw_entry_marker(
    canvas: &mut Canvas,
    features: &Features,
    address: &AddressMap,
    geometry: CellGeometry,
    region: GridRegion,
    palette: &Palette,
    opts: RenderOpts,
) {
    if features.input.format == BinaryFormat::Raw || features.input.entry_va == 0 {
        return;
    }
    let Some(offset) = address.file_off(features.input.entry_va) else {
        return;
    };
    let Some((x, y)) = cell_at_offset(geometry, offset) else {
        return;
    };
    let center = region.cell_center(x, y);
    if let Some(path) = overlay::entry_marker_path(center, opts.px(ENTRY_RADIUS_PX)) {
        canvas.stroke_path(&path, palette.accent().to_color(), opts.px(ENTRY_WIDTH_PX));
    }
}

/// One import's constellation: where its glyph landed.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Constellation {
    import: u32,
    center: Point,
}

/// Place one glyph per import that has a thunk (§7.3.7).
///
/// An import with several thunks uses its **lowest VA** one, matching §7.2.7's
/// "first thunk VA"; `thunks` is sorted by VA (§3.9), so that is the first
/// record naming the import.
fn constellations(
    features: &Features,
    address: &AddressMap,
    geometry: CellGeometry,
    region: GridRegion,
) -> Vec<Constellation> {
    let imports = &features.container.imports;
    if imports.is_empty() {
        return Vec::new();
    }
    let mut first_thunk: Vec<Option<u64>> = vec![None; imports.len()];
    for thunk in &features.code.thunks {
        let Thunk { va, import, .. } = *thunk;
        if let Some(slot) = first_thunk.get_mut(import as usize) {
            if slot.is_none() {
                *slot = Some(va);
            }
        }
    }
    let mut placed = Vec::new();
    for (index, va) in first_thunk.iter().enumerate() {
        let Some(va) = *va else { continue };
        let Some(offset) = address.file_off(va) else {
            continue;
        };
        let Some((x, y)) = cell_at_offset(geometry, offset) else {
            continue;
        };
        let Ok(import) = u32::try_from(index) else {
            continue;
        };
        placed.push(Constellation {
            import,
            center: region.cell_center(x, y),
        });
    }
    placed
}

/// Stroke the constellation glyphs (§7.3.9 step 5).
fn draw_glyphs(
    canvas: &mut Canvas,
    constellations: &[Constellation],
    params: SketchParams,
    palette: &Palette,
    opts: RenderOpts,
) {
    if constellations.is_empty() {
        return;
    }
    let radius = opts.px(GLYPH_RADIUS_PX);
    let width = opts.px(GLYPH_WIDTH_PX);
    let color = palette.accent().to_color_alpha(0.85);
    let mut builder = PathBuilder::new();
    for constellation in constellations {
        if let Some(path) = overlay::glyph_path(params.glyph_set, constellation.center, radius) {
            builder.push_path(&path);
        }
    }
    if let Some(path) = builder.finish() {
        canvas.stroke_path(&path, color, width);
    }
}

/// Label the top imports, greedily, skipping any that would collide
/// (§7.3.9 step 6).
fn draw_labels(
    canvas: &mut Canvas,
    features: &Features,
    constellations: &[Constellation],
    region: GridRegion,
    palette: &Palette,
    opts: RenderOpts,
) {
    let imports = &features.container.imports;
    // §7.3.7's order: (call_count desc, library asc, symbol asc). Total on
    // values, so the label set is a function of the sidecar.
    let mut candidates: Vec<&Constellation> = constellations.iter().collect();
    candidates.sort_by(|a, b| {
        let left = imports.get(a.import as usize);
        let right = imports.get(b.import as usize);
        let key = |import: Option<&Import>| {
            import.map(|import| {
                (
                    core::cmp::Reverse(import.call_count),
                    import.library.clone(),
                    import.symbol.clone(),
                )
            })
        };
        key(left)
            .cmp(&key(right))
            .then_with(|| a.import.cmp(&b.import))
    });
    candidates.truncate(MAX_LABELS);

    let cap = opts.px(LABEL_CAP_PX);
    let gap = opts.px(LABEL_GAP_PX);
    let radius = opts.px(GLYPH_RADIUS_PX);
    let padding = opts.px(LABEL_PADDING_PX);
    let color = palette.accent().to_color_alpha(0.9);
    let width = font::stroke_width_px(cap);
    let mut placed: Vec<Rect> = Vec::with_capacity(MAX_LABELS);

    for constellation in candidates {
        let Some(import) = imports.get(constellation.import as usize) else {
            continue;
        };
        let text = font::middle_truncate(&import.qualified_name(), LABEL_MAX_CHARS);
        if text.is_empty() {
            continue;
        }
        let baseline = constellation.center.y + cap * 0.4;
        // Right of the glyph by default; mirrored to the left when the label
        // would run out of the content square. Both choices are functions of
        // the geometry, so the layout is reproducible.
        let width_px = font::text_width_px(&text, cap);
        let right_origin = Point::new(constellation.center.x + radius + gap, baseline);
        let origin = if right_origin.x + width_px <= region.right() {
            right_origin
        } else {
            Point::new(constellation.center.x - radius - gap - width_px, baseline)
        };
        let Some(bounds) = font::text_bounds(&text, origin, cap) else {
            continue;
        };
        let padded = Rect::from_ltrb(
            bounds.left() - padding as f32,
            bounds.top() - padding as f32,
            bounds.right() + padding as f32,
            bounds.bottom() + padding as f32,
        )
        .unwrap_or(bounds);
        if placed.iter().any(|other| overlaps(*other, padded)) {
            // §7.3.7's greedy rule: the tick — here, the glyph — remains and
            // the label is dropped.
            continue;
        }
        if let Some(path) = font::text_path(&text, origin, cap) {
            canvas.stroke_path(&path, color, width);
            placed.push(padded);
        }
    }
}

/// Do two rectangles overlap? Touching edges do not.
fn overlaps(a: Rect, b: Rect) -> bool {
    a.left() < b.right() && b.left() < a.right() && a.top() < b.bottom() && b.top() < a.bottom()
}

/// The hairline rule that separates the content from the furniture band
/// (§7.4.5, §7.3.9 step 7).
///
/// The band's *contents* are PR 12; what the tapestry owes today is the
/// separation §7.4.5 describes, so the plate's geometry reads as a poster
/// rather than as a square that happens to stop early.
fn draw_band_rule(canvas: &mut Canvas, layout: Layout, palette: &Palette, opts: RenderOpts) {
    let Some(top) = layout.band_top() else {
        return;
    };
    let Some(path) = polyline_path(&[Point::new(0.0, top), Point::new(layout.size(), top)]) else {
        return;
    };
    canvas.stroke_path(
        &path,
        palette.accent().to_color_alpha(0.55),
        opts.px(BAND_RULE_PX),
    );
}

#[cfg(test)]
mod tests {
    use exeviz_core::features::quant::round_half_up_div;

    use super::*;
    use crate::plate::MIN_SIZE;

    fn opts(size: u32, furniture: bool) -> RenderOpts {
        RenderOpts::new(size, furniture)
    }

    #[test]
    fn plate_identity_is_the_documented_one() {
        let plate = Tapestry;
        assert_eq!(plate.id(), "tapestry");
        assert_eq!(plate.version(), 1);
        assert_eq!(plate.version(), PLATE_VERSION);
        assert!(!plate.description().is_empty());
    }

    #[test]
    fn the_caps_are_the_ones_the_design_fixes() {
        // §7.3.6, §7.3.7 and §12.3; each bounds a dimension that would
        // otherwise scale with the input.
        assert_eq!(MAX_OUTLINED_FUNCTIONS, 512);
        assert_eq!(MAX_LABELS, 24);
    }

    #[test]
    fn the_content_square_never_reaches_into_the_furniture_band() {
        for size in [MIN_SIZE, 640, 1024, 2048, 8192] {
            let layout = Layout::new(opts(size, true));
            let region = GridRegion::new(layout, 64, size).expect("a region");
            let band_top = layout.band_top().expect("furniture is on");
            assert!(
                f64::from(region.y0 + region.pixels) <= band_top,
                "size {size}: square ends at {} but the band starts at {band_top}",
                region.y0 + region.pixels
            );
            assert!(region.x0 + region.pixels <= size);
        }
    }

    #[test]
    fn the_content_square_is_centred_and_square() {
        let size = 2048;
        for furniture in [true, false] {
            let layout = Layout::new(opts(size, furniture));
            let region = GridRegion::new(layout, 128, size).expect("a region");
            let left = region.x0;
            let right = size - (region.x0 + region.pixels);
            assert!(
                left.abs_diff(right) <= 1,
                "furniture={furniture}: {left} vs {right}"
            );
            if furniture {
                assert_eq!(region.y0, 0, "the square is flush with the top");
            } else {
                assert_eq!(region.x0, region.y0, "full bleed centres both axes");
            }
        }
    }

    #[test]
    fn coverage_weights_are_exact_and_sum_to_the_cell_count() {
        for (pixels, cells) in [
            (460_u32, 64_u32),
            (1_843, 2_048),
            (7_372, 2_048),
            (512, 512),
            (100, 7),
            (7, 100),
        ] {
            let coverage = Coverage::new(pixels, cells);
            for pixel in 0..pixels as usize {
                let (first, weights) = coverage.entry(pixel);
                let sum: u64 = weights.iter().map(|&w| u64::from(w)).sum();
                assert_eq!(
                    sum,
                    u64::from(cells),
                    "pixels={pixels} cells={cells} pixel={pixel}"
                );
                assert!(
                    first + weights.len() <= cells as usize,
                    "coverage ran past the grid"
                );
                assert!(weights.iter().all(|&w| w > 0), "empty weight");
            }
        }
    }

    #[test]
    fn coverage_is_a_partition_of_every_cell_too() {
        // The transpose of the property above: summed over pixels, each cell
        // contributes exactly `pixels` units, so no cell is dropped or
        // double-counted while downsampling.
        let (pixels, cells) = (1_843_u32, 2_048_u32);
        let coverage = Coverage::new(pixels, cells);
        let mut per_cell = vec![0_u64; cells as usize];
        for pixel in 0..pixels as usize {
            let (first, weights) = coverage.entry(pixel);
            for (offset, &weight) in weights.iter().enumerate() {
                per_cell[first + offset] += u64::from(weight);
            }
        }
        assert!(per_cell.iter().all(|&total| total == u64::from(pixels)));
    }

    #[test]
    fn the_channel_rounding_is_the_schemas_rule() {
        // §4.3's round-half-up, in u64 rather than u128 because the field's
        // accumulator cannot overflow one. The schema's version is the
        // definition; this is the same arithmetic.
        for (weighted, total) in [
            (0_u64, 1_u64),
            (1, 2),
            (3, 2),
            (255 * 4_194_304, 4_194_304),
            (127 * 9 + 4, 9),
        ] {
            let expected = round_half_up_div(u128::from(weighted), u128::from(total))
                .expect("non-zero denominator");
            assert_eq!(
                u128::from(round_channel(weighted, total)),
                expected.min(255)
            );
        }
        assert_eq!(round_channel(1, 0), 0, "a zero denominator must not divide");
    }

    #[test]
    fn outline_selection_is_the_documented_total_order() {
        let mut functions = Vec::new();
        for (entry_va, instr_count) in [(0x30, 10_u32), (0x10, 10), (0x20, 99), (0x40, 1)] {
            let mut function = sample_function(entry_va);
            function.instr_count = instr_count;
            functions.push(function);
        }
        let selected = select_outlined(&functions);
        // (instr_count desc, entry_va asc): 0x20 (99), then 0x10 and 0x30 (10
        // each, lower VA first), then 0x40.
        assert_eq!(
            selected.iter().map(|s| s.function).collect::<Vec<_>>(),
            vec![2, 1, 0, 3]
        );
    }

    #[test]
    fn the_outline_cap_binds_at_512() {
        let functions: Vec<Function> = (0..600_u64).map(|i| sample_function(i * 16)).collect();
        assert_eq!(select_outlined(&functions).len(), MAX_OUTLINED_FUNCTIONS);
    }

    fn sample_function(entry_va: u64) -> Function {
        Function {
            index: 0,
            entry_va,
            ranges: vec![(entry_va, 16)],
            claimed_len: 16,
            name: None,
            discovery: exeviz_core::features::Discovery::Symbol,
            fingerprint_member: true,
            norm_hash: "0".repeat(32),
            instr_count: 4,
            basic_blocks: 1,
            cfg_edges: 0,
            cyclomatic: 1,
            loop_depth_max: 0,
            branch_count: 0,
            opclass_mix_b64: Function::encode_opclass_mix(&[0; 16]),
            len_hist: [0; 15],
            callees_out: 0,
            callers_in: 0,
        }
    }

    #[test]
    fn rectangles_that_merely_touch_do_not_collide() {
        let a = Rect::from_ltrb(0.0, 0.0, 10.0, 10.0).unwrap();
        let b = Rect::from_ltrb(10.0, 0.0, 20.0, 10.0).unwrap();
        let c = Rect::from_ltrb(9.0, 9.0, 20.0, 20.0).unwrap();
        assert!(!overlaps(a, b));
        assert!(overlaps(a, c));
    }
}
