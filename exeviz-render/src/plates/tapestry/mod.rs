//! Plate A — the Hilbert tapestry (design §7.3), `PLATE_VERSION` **2**.
//!
//! The whole file, byte by byte, folded onto a square so that file locality
//! becomes 2-D locality: the classic byteplot made truthful to structure. This
//! is the plate that addresses **file offsets** (§7.3.2) — the map is total and
//! gap-free, because every byte of the file exists at exactly one offset — so
//! it is the registry head, the default plate, and the only one guaranteed to
//! render anything on any input. Everything VA-native it draws (the entry
//! marker, the function seams) arrives through §4.8's translation, and
//! everything with no file backing (BSS) is simply not drawn.
//!
//! # This is the rescue, not a refactor
//!
//! v1 was built, rejected and rescued. It was rejected for one measurement and
//! one geometry bug:
//!
//! * **the geometry.** `4^k` is the next power of four *above* the file size,
//!   so v1's `B = ⌈file_size/4^k⌉` map ran out partway along the curve and the
//!   tail rendered as background — on a Hilbert curve a tail is not a margin,
//!   it is a solid L-shaped void with a staircase edge, measured at 25.5% of
//!   the canvas for `ls` and **57.1% for `kernel32.dll`**. §7.3.1's
//!   proportional map fixes it in nine lines and it is the single largest
//!   improvement in the plate (`cells::CellGeometry::range`).
//! * **the colour.** One flat anchor per class modulated by entropy: the median
//!   16×16-pixel block of the `kernel32` render had *zero* luminance variance
//!   (§7.2.1). v2 gives every class a two-stop ramp and takes the position on
//!   it from §7.3.3's driver record (`color`, `drivers`).
//!
//! Measured, luminance over the content region in 16 px blocks at 2048²
//! (§11.11.1's metric), rejected v1 → the rescue prototype → **this
//! implementation**:
//!
//! | subject | v1 (rejected) | prototype | prototype + `value_curve` | shipped |
//! |---|---|---|---|---|
//! | `ls` | 1.96 / 61.2% | 10.29 / 5.9% | 13.44 | **13.38 / 9.7%** |
//! | `kernel32.dll` | 0.00 / 68.3% | 19.09 / 5.8% | 21.63 | **20.99 / 8.8%** |
//! | `bat` | 0.85 / 63.8% | 18.82 / 1.6% | — | **17.78 / 7.9%** |
//!
//! The `value_curve` column is §3.4.1's own measurement of the field PR 12
//! landed, taken on the prototype with the field wired in behind an experiment
//! flag; this plate reproduces it within half a point on both subjects it was
//! measured on.
//!
//! # Why `F` is higher than the prototype's, measured rather than assumed
//!
//! `F` sits 3–6 points above the prototype's, and the reason is **the trade
//! §7.3.6 asks for**: the retired two-scale alignment ripple was a
//! *content-independent* modulation of file offset, so it lifted local σ
//! everywhere — including in regions whose bytes barely vary — and
//! `bytes.value_curve`, which replaced it, only moves where the bytes move.
//!
//! Four mutations, each rebuilt and re-rendered at 2048², separate the terms
//! (`F`, against the shipped 9.74 / 8.81 / 7.90):
//!
//! | variant | `ls` | `kernel32` | `bat` |
//! |---|---|---|---|
//! | the prototype's interpolated entropy read | +0.15 | +0.09 | +0.02 |
//! | per-cell grain unscaled by lane 5 | 0.00 | −0.11 | −0.40 |
//! | per-pixel white-noise grain, not a value-noise field | −0.35 | −0.08 | −0.25 |
//! | **the ripple restored at its 0.060 default** | **−1.97** | **−0.30** | **−4.60** |
//! | the ripple restored *and* the value band off | **7.02** | **5.55** | **1.94** |
//!
//! The last row is the decisive one: swapping the band back for the ripple and
//! changing nothing else reproduces the prototype's published `F` — 6.72 /
//! 5.53 / 1.83 — to within 0.3 points on all three subjects. So everything
//! else about this implementation (the three-pass shared blur at matched radii,
//! the value-noise grain, lane 5, and §7.3.4's exact entropy mean) is worth
//! less than half a point between them, and the whole gap is the ripple.
//!
//! Attributing each flat 16 px block back through the curve to its byte class
//! says the same thing from the other side. The newly-flat blocks are not
//! padding: on `ls`, 284 `Data`, 242 `Code` and 223 `SymbolTable` blocks whose
//! median σ fell from 8.2 / 8.7 / 6.3 to 2.9 / 3.1 / **0.6**, against three
//! `ZeroRun` blocks (`ZeroRun` flat blocks: 426 here, 428 in the prototype); on
//! `kernel32`, 183 `Data`, 120 `SymbolTable`, 108 `Relocation` and 88 `Header`,
//! from ~10 to ~0.8, with `ZeroRun` again unmoved. Relocation tables, symbol
//! tables and headers are exactly the regions where the bytes are uniform and
//! the ripple was manufacturing texture.
//!
//! That is §7.2.1 corollary 1 working as intended and it is worth being plain
//! about the cost: **retiring decoration for data lowers measured texture
//! wherever the data is genuinely uniform.** The honest reading of `F` here is
//! "how much of this plate is showing something that does not vary", which is
//! what the plate should say. §7.3.9's "the residual flat fraction is almost
//! all `ZeroRun`" was true of the prototype's `kernel32` (84% of its flat
//! blocks) and is not true of this build: `ZeroRun` is 52% of `kernel32`'s flat
//! blocks and 28% of `ls`'s.
//!
//! # What is on the page
//!
//! | Layer | Source | Section |
//! |---|---|---|
//! | cell field | the driver record → a per-class ramp, σ-standardised | §7.3.3–§7.3.6 |
//! | function seams | `Function::ranges` → offsets, a one-cell darkening | §7.3.7 |
//! | entry marker | `InputInfo::entry_va`, gated twice | §7.3.7 |
//! | furniture band | the shared band (§7.4.5) | §7.4.5 |
//!
//! Compositing order is §7.3.9's, and it is normative: background → cell field
//! → function seams → entry marker → furniture band. Reordering is a
//! `PLATE_VERSION` bump, not a refactor. The seams are applied to the driver
//! field *before* resampling rather than stroked over the finished pixels,
//! which is what §7.3.7 means by drawing them "in the field": "the leading in a
//! stained-glass window rather than a pen line over a painting".
//!
//! Three overlays v1 drew are **off** (§7.3.7): 512 function outlines, which
//! read as scratches over the code region; the import constellations; and their
//! labels, which were "the second-loudest piece of noise on the plate".
//!
//! # What this plate takes from the foundation
//!
//! PR 11 extracted `field/` and `tone/` and could not re-point v1 at either,
//! because v1 had no blur, no standardisation and no noise field to re-point.
//! v2 has all three, and this plate is their first consumer:
//!
//! | foundation | used for |
//! |---|---|
//! | [`tone::standardize`](crate::tone::standardize) | §7.3.5's per-class σ-standardisation, its span floor and its population floor |
//! | [`tone::box_blur`](crate::tone::box_blur) | §7.3.5's grid-space smoothing at two radii, and the long curve-space term |
//! | [`field::Noise`](crate::field::Noise) | §7.3.6's resampling dither and the ±3% pixel grain |
//! | [`seed::LayerNoise`](crate::seed::LayerNoise) | §6.3's indexed noise, for the per-cell grain |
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
//! # No environment knobs
//!
//! The rescue prototype read twenty-eight `EXEVIZ_*` tuning variables so that an
//! iteration cost a render instead of a rebuild. Every one of them is a
//! `const` here — §10's determinism rules forbid ambient input, the lint wall
//! rejects `std::env::var` outright, and a constant is the only honest home for
//! a number that decides pixels.

mod cells;
mod color;
mod drivers;
mod hilbert;
mod overlay;

use exeviz_core::features::{BinaryFormat, Features};

use crate::address::AddressMap;
use crate::canvas::{polyline_path, Canvas, Layout, Point};
use crate::field::Noise;
use crate::palette::Palette;
use crate::plate::{
    CapReport, CostClass, FurnitureMode, Plate, RenderError, RenderOpts, RenderOutput, Tier,
};
use crate::seed::{PlateSeeds, SketchParams};
use crate::tone::standardize::{Distribution, Standardization};

use cells::{CellGeometry, EntropyCursor, OwnerSweep};
use color::CellPalette;
use drivers::{Drivers, EntropyStretch, RelocField, RunField, TextureField, ValueField};

/// This plate's `PLATE_VERSION` (§2.5, §14.3).
///
/// **2**: every pixel moved. Bumped whenever the tapestry's output changes for
/// the same `Features`; stamped into `exeviz:plate_version` (§7.4.4) and coupled
/// to the image goldens by the §11.9 CI rule
/// (`scripts/golden-version-rule.sh`).
pub const PLATE_VERSION: u32 = 2;

/// `Plate::id` — also the plate half of every layer-seed context (§6.1).
pub const ID: &str = "tapestry";

/// `Plate::description`, as `exeviz plates` prints it.
///
/// It names the plate a **map** rather than a summary, which §7.2.4 asks every
/// plate's description to do: every byte of the file reaches the page.
pub const DESCRIPTION: &str =
    "Hilbert tapestry: every byte of the file folded onto a square, byte class choosing a ramp \
     and measurement choosing the position on it (map)";

/// The tapestry's own layer name for the ground grain and the resampling
/// dither (§6.1, §7.3.6, §7.3.9).
pub const LAYER_GRAIN: &str = "grain";

/// The name §12.3 gives this plate's one cap in `exeviz:caps` (§7.4.4).
///
/// The tapestry's row is a single entry — `cells ≤ 4^11 = 4,194,304`, "curve
/// order (geometry, not selection)" — and it binds on any file over 4 MiB,
/// which is an ordinary binary rather than an adversarial one. That makes this
/// the one cap in the two-plate tree that a real subject reaches, and the
/// reason the plate reports rather than proving it cannot bind (§11.8.1 rule
/// 3, whose stand-in test applies only to a cap that *cannot*).
pub const CAP_CELLS: &str = "tapestry_cells";

// ---------------------------------------------------------------------------
// The plate's constants (§7.3.5, §7.3.6, §7.3.7) — every one of them a knob the
// prototype read from the environment.
// ---------------------------------------------------------------------------

/// Radius, in **cells of the curve**, of the long low-weight smoothing term.
///
/// A box blur along the curve index is a trap at large weight — a 1-D curve
/// neighbourhood is a union of Hilbert sub-squares, so a long blur paints
/// power-of-two-aligned blocks that look like a corrupted JPEG (§7.3.5 item 5).
/// At [`WEIGHT_CURVE`] it contributes the file-order continuity the grid blurs
/// cannot see, and nothing structural.
const CURVE_RADIUS: usize = 260;

/// Radius, in grid cells, of the sharp isotropic blur.
///
/// **1 rather than the prototype's 2, and that is the extraction's price, not a
/// re-tune by eye.** The prototype's private blur was a *single* separable box
/// pass, whose variance at half-width `r` is `r(r+1)/3`; the foundation's
/// [`tone::box_blur`](crate::tone::box_blur) is three passes, at `r(r+1)`. So
/// radius 1 here is variance 2, which is exactly radius 2 there, and radius 4
/// is variance 20 against radius 7's 18.7. Measured, the substitution
/// reproduces the rescue's own numbers: `ls` median σ 13.38 against the
/// prototype's 13.44 with the same value curve, `kernel32` 20.99 against 21.63.
/// At the prototype's literal radii through the shared kernel the plate blurs
/// too far and drops to 10.92 and 18.54.
const SOFT_RADIUS: usize = 1;

/// Radius, in grid cells, of the broad isotropic blur — see [`SOFT_RADIUS`] for
/// why it is 4 and not the prototype's 7.
const MID_RADIUS: usize = 4;

/// Weight of the curve-space term in the recombination.
const WEIGHT_CURVE: f64 = 0.16;

/// Weight of the broad grid blur.
const WEIGHT_MID: f64 = 0.18;

/// Weight of the sharp grid blur.
const WEIGHT_SOFT: f64 = 0.26;

/// Strength of the unsharp mask taken **between the two blur radii**.
///
/// The multi-scale mix is what stops the plate shattering; this is what stops
/// it going to mush. Taking the high-pass against a 2-D blur rather than
/// against the raw curve signal is what restores acutance without restoring the
/// salt-and-pepper.
const SHARPEN: f64 = 0.55;

/// Half-width, in cells of the curve, of the window §7.3.5 item 4 takes the
/// enclosing class over.
const ENCLOSING_RADIUS: usize = 90;

/// Per-cell ground grain at the strongest [`SketchParams::grain_level`], in
/// tone units (§7.3.5, §7.3.9's "grain intensity lane 5").
///
/// Uniform by construction and carrying no spatial claim, so it is §7.2.1
/// corollary 1's exempt *material* rather than a structural band. Lane 5 scales
/// it: level 0 is a grainless surface, level 3 the full ±2.2%.
const CELL_GRAIN: f64 = 0.022;

/// Levels lane 5 spans (§6.4: `sketch[5] % 4`).
const GRAIN_LEVELS: f64 = 3.0;

/// §7.3.6's ±3% aperiodic pixel grain, as a fraction of each channel.
///
/// Fixed rather than lane-scaled: §7.2.1's exemption for it turns on its being
/// uniform by construction, and §7.3.6 states the amplitude outright.
const PIXEL_GRAIN: f64 = 0.030;

/// Spatial frequency of the pixel grain, in cycles per pixel — deliberately not
/// a round fraction, so the grain's own lattice cannot beat against the cell
/// lattice at any zoom.
const PIXEL_GRAIN_FREQUENCY: f64 = 0.83;

/// §7.3.6's resampling dither, in cells.
const DITHER_CELLS: f64 = 0.30;

/// Floor on the cell-per-pixel scale the dither is quoted against, so an
/// upsampled render still ragged-edges its cells.
const DITHER_SCALE_FLOOR: f64 = 0.85;

/// Spatial frequency of the dither field, in cycles per pixel: a joint that
/// wanders over ~3 px reads as woven, where per-pixel jitter reads as fringe.
const DITHER_FREQUENCY: f64 = 0.37;

/// Decorrelating offsets into the one noise field, so the dither's two axes and
/// the grain are three independent draws of one seed rather than three views of
/// one draw. The same device as
/// [`Noise::warp`](crate::field::Noise::warp)'s.
const NOISE_OFFSETS: [(f64, f64); 3] = [(0.0, 0.0), (137.31, 61.79), (911.17, 503.41)];

/// §7.3.7's function seam: how much a boundary cell is darkened.
const SEAM_WEIGHT: f64 = 0.22;

/// Entry-marker ring radius at the 2048² reference canvas (§7.3.7).
const ENTRY_RADIUS_PX: f64 = 11.0;

/// Entry-marker stroke width at the reference canvas.
const ENTRY_WIDTH_PX: f64 = 1.8;

/// Width of the hairline rule separating content from the furniture band
/// (§7.4.5).
const BAND_RULE_PX: f64 = 2.0;

/// Sentinel for "no function owns this cell" in the ownership grid.
const NO_OWNER: u32 = u32::MAX;

/// Plate A (§7.3).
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

    fn render(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        render(features, opts)
    }

    /// §11.11.5's ground: the background wash the palette chooses, and the
    /// hairline that separates the content square from the furniture band.
    ///
    /// **Furniture kept**: all of it. The band rule is this plate's whole
    /// furniture (`FurnitureMode::Band`, §7.4.5) and it is drawn at a fixed
    /// inset from a fixed palette slot, so nothing about it is decided by the
    /// input. What is suppressed is the cell field, its seams and the entry
    /// marker — every mark that carries a spatial claim.
    fn ground(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        ground(features, opts)
    }
}

/// §11.11.5's blank-ground control for this plate — see [`Tapestry::ground`].
fn ground(features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
    let seeds = PlateSeeds::from_features(ID, features)?;
    let palette = Palette::for_plate(features, &seeds);
    let layout = Layout::new(*opts);
    let mut canvas = Canvas::for_opts(*opts)?;
    canvas.fill(palette.background().to_color());
    draw_band_rule(&mut canvas, layout, &palette, *opts);
    Ok(RenderOutput::new(canvas.into_pixmap()))
}

/// The whole plate, in §7.3.9's order.
fn render(features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
    let seeds = PlateSeeds::from_features(ID, features)?;
    let params = SketchParams::from_features(features);
    let palette = Palette::for_plate(features, &seeds);
    let layout = Layout::new(*opts);
    let mut canvas = Canvas::for_opts(*opts)?;

    // 1. Background fill.
    canvas.fill(palette.background().to_color());

    let geometry = CellGeometry::for_file(features.input.file_size);
    // §12.3's one tapestry cap, decided by the geometry rather than by a
    // count taken afterwards: the curve order *is* the selection order, so the
    // cap has bound before a pixel is drawn (§7.4.4).
    let mut caps = CapReport::none();
    caps.record_if(geometry.cells_capped, CAP_CELLS);
    let address = AddressMap::from_sections(&features.container.sections);
    let field = build_field(features, &palette, &seeds, params, geometry, &address)?;

    let Some(region) = GridRegion::new(layout, geometry.side, opts.size) else {
        // A content square that rounds to nothing: unreachable while `--size`
        // clamps to [512, 8192] (§7.1), and a background-only plate rather than
        // an error if that ever changes.
        draw_band_rule(&mut canvas, layout, &palette, *opts);
        return Ok(RenderOutput::new(canvas.into_pixmap()).with_caps(caps));
    };

    // 2 and 3. The cell field, with the function seams already in it.
    paint_field(&mut canvas, region, &field, &palette, &seeds);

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

    // 5. Furniture band.
    draw_band_rule(&mut canvas, layout, &palette, *opts);

    Ok(RenderOutput::new(canvas.into_pixmap()).with_caps(caps))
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
///   furniture band, which §7.3.1 requires — at 512² the band starts at
///   y = 460.8 and the square ends at y = 460;
/// * the grid is *not* snapped to whole pixels per cell, because it cannot be:
///   at `k = 11` on a 2048² canvas a cell is 0.9 px. Cell edges therefore fall
///   between pixels, and [`paint_field`] resolves that by sampling the driver
///   field rather than by averaging finished colours (§7.3.6).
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
}

// ---------------------------------------------------------------------------
// The driver field (§7.3.3 – §7.3.5)
// ---------------------------------------------------------------------------

/// The rendered grid: the **drivers**, in row-major grid order, not colours.
///
/// §7.3.6 is why: the renderer does not average finished colours over a cell's
/// pixels, it interpolates the continuous quantities and takes the regions
/// nearest-neighbour. At `k = 9` a cell is 3.6 px, and a nearest-neighbour
/// colour field at that size reads as blocky rubble whatever the palette; a
/// bilinear one over finished colours smears the class boundaries that are the
/// plate's actual content. Storing drivers is what lets the two be different.
#[derive(Debug)]
struct Field {
    /// Cells per axis.
    side: usize,
    /// Standardised tone, `[0, 1]`.
    tone: Vec<f32>,
    /// Chroma driver, `0..=255`.
    chroma: Vec<u8>,
    /// Per-function hue drift in half-degrees (§7.4.2's opclass tint).
    drift: Vec<i8>,
    /// Majority byte class.
    class: Vec<u8>,
    /// How much of its class's identity the cell earned, `0..=255`.
    identity: Vec<u8>,
    /// The locally enclosing class — what a small feature is an inflection of.
    enclosing: Vec<u8>,
    /// False when the file has no bytes at all, in which case the field is not
    /// painted and the background stands (§7.3.8).
    painted: bool,
}

impl Field {
    /// An unpainted field of the right shape.
    fn blank(side: usize) -> Self {
        Field {
            side,
            tone: vec![0.0; side * side],
            chroma: vec![0; side * side],
            drift: vec![0; side * side],
            class: vec![0; side * side],
            identity: vec![255; side * side],
            enclosing: vec![0; side * side],
            painted: false,
        }
    }
}

/// Walk the curve once, then smooth, standardise and seam (§7.3.3 – §7.3.7).
#[allow(clippy::too_many_lines)]
fn build_field(
    features: &Features,
    palette: &Palette,
    seeds: &PlateSeeds,
    params: SketchParams,
    geometry: CellGeometry,
    address: &AddressMap,
) -> Result<Field, RenderError> {
    let side = geometry.side as usize;
    let count = geometry.count as usize;
    let mut field = Field::blank(side);
    // Every packed field is decoded before the early return, so a hand-edited
    // sidecar is an input error on an empty file too (§9.6).
    let mut runs = RunField::new(&features.bytes.class_map, geometry.bytes_per_cell())
        .map_err(|error| RenderError::malformed("bytes.class_map.runs_b64", format!("{error}")))?;
    let values = ValueField::new(&features.bytes.value_curve).map_err(|error| {
        RenderError::malformed("bytes.value_curve.values_b64", format!("{error}"))
    })?;
    let tones = drivers::function_tones(features, address, palette)?;
    if geometry.file_size == 0 || count == 0 {
        return Ok(field);
    }

    let stretch = EntropyStretch::new(&features.bytes.entropy);
    let mut entropy = EntropyCursor::new(&features.bytes.entropy, geometry.file_size);
    let mut texture = TextureField::new(features, address);
    let mut relocs = RelocField::new(features, address);
    let mut owners = OwnerSweep::new(&features.code.functions, address, geometry.file_size);
    // An empty code tier (§7.3.8), an unsupported ISA (§9.2) or raw salvage
    // (§4.10) claims no bytes at all: no seams, no per-function drivers, a pure
    // Tier 1 tapestry — and no reason to ask the sweep four million times.
    let owned = !owners.is_empty();

    // §7.3.9's "grain intensity lane 5", as a per-cell tone jitter drawn from
    // §6.3's indexed noise — order-independent by construction.
    let grain_noise = seeds.noise(LAYER_GRAIN);
    let grain_amplitude = CELL_GRAIN * f64::from(params.grain_level) / GRAIN_LEVELS;

    // Pass 1: the driver sweep, in curve order.
    let mut class = vec![0_u8; count];
    let mut tone = vec![0_f32; count];
    let mut chroma = vec![0_u8; count];
    let mut drift = vec![0_i8; count];
    let mut identity = vec![255_u8; count];
    let mut owner = vec![NO_OWNER; count];
    // Curve index → grid cell, computed once: `d2xy` is cheap but it is not
    // free at four million cells, and the recombination walks the curve again.
    let mut grid_cell = vec![0_u32; count];

    for index in 0..geometry.count {
        let slot = index as usize;
        let range = geometry.range(index);
        let (x, y) = hilbert::d2xy(geometry.order, index);
        grid_cell[slot] = y * geometry.side + x;

        let mut record = Drivers::blank();
        runs.sample(range, &mut record);
        record.entropy = stretch.normalize(entropy.mean_q(range));
        let (mean, deviation) = values.at(range.start + range.len() / 2);
        record.value_mean = mean;
        record.value_deviation = deviation;
        texture.sample(range, &mut record);
        relocs.sample(range, &mut record);
        record.owner = owned.then(|| owners.owner(range)).flatten();

        let function = record.owner.and_then(|index| tones.get(index as usize));
        if let Some(function) = function {
            if function.end > function.start {
                #[allow(clippy::cast_precision_loss)]
                let span = (function.end - function.start) as f64;
                #[allow(clippy::cast_precision_loss)]
                let at = range.start.saturating_sub(function.start) as f64;
                record.function_phase = (at / span).clamp(0.0, 1.0);
            }
        }

        let (cell_tone, cell_chroma) = color::drive(
            &record,
            function,
            grain_noise.signed(index) * grain_amplitude,
        );
        class[slot] = u8::try_from(record.class.index()).unwrap_or(0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        {
            tone[slot] = cell_tone as f32;
            chroma[slot] = (cell_chroma * 255.0 + 0.5) as u8;
            identity[slot] = (color::identity(record.run_scale) * 255.0 + 0.5) as u8;
        }
        #[allow(clippy::cast_possible_truncation)]
        {
            // Half-degrees, so the whole reachable drift fits an `i8`.
            drift[slot] = (function
                .map_or(0.0, |function| function.hue_deg * color::FUNCTION_HUE_GAIN)
                * 2.0)
                .clamp(-127.0, 127.0) as i8;
        }
        if let Some(function) = record.owner {
            owner[slot] = function;
        }
    }

    // Pass 2: the enclosing class, a sliding majority over ±90 cells of the
    // curve (§7.3.5 item 4).
    //
    // A first attempt blended small features toward a single *global* neutral,
    // which fixed the code field and wrecked the string block: a 4-byte run
    // inside a teal string region got a warm neutral and became a white speck.
    // What a small feature should be an inflection *of* is its own
    // surroundings, so the blend target is the local majority.
    let enclosing = enclosing_classes(&class);

    // Pass 3: multi-scale recombination — **grid** space for the two structural
    // radii, curve space only for the long low-weight term (§7.3.5 item 5).
    let curve_wide = crate::tone::box_blur(&tone, count, 1, CURVE_RADIUS);
    let mut grid = vec![0.0_f32; side * side];
    for slot in 0..count {
        grid[grid_cell[slot] as usize] = tone[slot];
    }
    let soft = crate::tone::box_blur(&grid, side, side, SOFT_RADIUS);
    let mid = crate::tone::box_blur(&grid, side, side, MID_RADIUS);
    let weight_raw = (1.0 - WEIGHT_CURVE - WEIGHT_MID - WEIGHT_SOFT).max(0.0);

    // Pass 4: per-class σ-standardisation (§7.3.5 item 3), through the
    // foundation's own implementation and its two floors.
    let mut distribution = vec![Distribution::new(); drivers::CLASS_COUNT];
    for slot in 0..count {
        let cell = grid_cell[slot] as usize;
        let base = WEIGHT_CURVE * f64::from(curve_wide[slot])
            + WEIGHT_MID * f64::from(mid[cell])
            + WEIGHT_SOFT * f64::from(soft[cell])
            + weight_raw * f64::from(tone[slot]);
        let recombined =
            (base + SHARPEN * (f64::from(soft[cell]) - f64::from(mid[cell]))).clamp(0.0, 1.0);
        #[allow(clippy::cast_possible_truncation)]
        {
            tone[slot] = recombined as f32;
        }
        distribution[usize::from(class[slot]).min(drivers::CLASS_COUNT - 1)].add(recombined);
    }
    let parameters = Standardization::tapestry();
    let stretches: Vec<_> = distribution
        .iter()
        .map(|distribution| distribution.stretch(parameters))
        .collect();

    for slot in 0..count {
        let cell = grid_cell[slot] as usize;
        let class_slot = usize::from(class[slot]).min(drivers::CLASS_COUNT - 1);
        #[allow(clippy::cast_possible_truncation)]
        {
            field.tone[cell] = stretches[class_slot].apply(f64::from(tone[slot])) as f32;
        }
        field.chroma[cell] = chroma[slot];
        field.drift[cell] = drift[slot];
        field.class[cell] = class[slot];
        field.identity[cell] = identity[slot];
        field.enclosing[cell] = enclosing[slot];
    }
    field.painted = true;

    // Pass 5: §7.3.7's function seams, in the field rather than on top of it.
    if owned {
        let mut owner_grid = vec![NO_OWNER; side * side];
        for slot in 0..count {
            owner_grid[grid_cell[slot] as usize] = owner[slot];
        }
        draw_seams(&mut field, &owner_grid);
    }

    Ok(field)
}

/// §7.3.5 item 4's enclosing class: the majority over ±[`ENCLOSING_RADIUS`]
/// cells of the curve, as one sliding window.
fn enclosing_classes(class: &[u8]) -> Vec<u8> {
    let count = class.len();
    let mut enclosing = vec![0_u8; count];
    let mut window = [0_u32; drivers::CLASS_COUNT];
    let (mut low, mut high) = (0_usize, 0_usize);
    for (slot, majority) in enclosing.iter_mut().enumerate() {
        let want_high = (slot + ENCLOSING_RADIUS + 1).min(count);
        let want_low = slot.saturating_sub(ENCLOSING_RADIUS);
        while high < want_high {
            window[usize::from(class[high]).min(drivers::CLASS_COUNT - 1)] += 1;
            high += 1;
        }
        while low < want_low {
            window[usize::from(class[low]).min(drivers::CLASS_COUNT - 1)] -= 1;
            low += 1;
        }
        // Argmax with a strict `>` in class order — §7.3.3's tie rule again.
        let (mut best, mut best_count) = (0_usize, 0_u32);
        for (index, count) in window.iter().copied().enumerate() {
            if count > best_count {
                best = index;
                best_count = count;
            }
        }
        *majority = u8::try_from(best).unwrap_or(0);
    }
    enclosing
}

/// §7.3.7's function seams: a one-cell darkening at every ownership boundary.
///
/// > 512 white 1 px accent hairlines over the code region read as scratches.
/// > What they carried is drawn *in* the field instead […] the leading in a
/// > stained-glass window rather than a pen line over a painting. It reads as
/// > cellular structure and it is what makes the code region legible as "where
/// > things are".
///
/// Marked first and applied second, so a seam is a property of the *original*
/// ownership and a run of boundaries cannot darken itself twice.
fn draw_seams(field: &mut Field, owner: &[u32]) {
    let side = field.side;
    let mut seam = vec![false; side * side];
    for y in 0..side {
        for x in 0..side {
            let here = y * side + x;
            let owns = owner[here];
            let across = x + 1 < side && owner[here + 1] != owns;
            let below = y + 1 < side && owner[here + side] != owns;
            seam[here] = across || below;
        }
    }
    for (cell, marked) in seam.iter().copied().enumerate() {
        if marked {
            #[allow(clippy::cast_possible_truncation)]
            {
                field.tone[cell] = (f64::from(field.tone[cell]) * (1.0 - SEAM_WEIGHT)) as f32;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Painting the field (§7.3.6, §7.3.9 step 2)
// ---------------------------------------------------------------------------

/// Resample the driver field onto the pixel grid and write it into the canvas.
///
/// §7.3.6, in full:
///
/// > The renderer does not average finished colours over a cell's pixels. It
/// > stores the driver record per cell and, **per pixel**, takes **tone and
/// > chroma bilinearly** between cell centres while taking **class
/// > nearest-neighbour**, with the sample position dithered by ~0.3 of a cell
/// > from the plate's `"grain"` layer noise. Continuous quantities are
/// > interpolated because they are continuous; region borders stay crisp
/// > because they are borders; and every cell edge — including the Hilbert
/// > quadrant seams, which v1 rendered as visible rectangles — is ragged rather
/// > than ruled. A ±3% aperiodic pixel grain over the top unifies the surface;
/// > its period is unrelated to the cell lattice so it cannot beat against it.
///
/// The dither and the grain are three draws of the foundation's value noise
/// ([`field::Noise`](crate::field::Noise)) at decorrelating offsets, seeded from
/// the plate's `"grain"` layer (§6.1). Cells are opaque, so premultiplied and
/// straight alpha coincide and writing straight into the pixmap skips no
/// compositing.
fn paint_field(
    canvas: &mut Canvas,
    region: GridRegion,
    field: &Field,
    palette: &Palette,
    seeds: &PlateSeeds,
) {
    if !field.painted {
        return;
    }
    let cells = field.side;
    let mut cell_palette = CellPalette::new(palette);
    let noise = Noise::from_seed(&seeds.layer_seed(LAYER_GRAIN));
    let scale = f64::from(region.cells) / f64::from(region.pixels);
    let dither = DITHER_CELLS * scale.max(DITHER_SCALE_FLOOR);
    let canvas_size = canvas.size() as usize;
    let last = cells.saturating_sub(1);
    let clamp_cell = |value: isize| -> usize {
        #[allow(clippy::cast_possible_wrap)]
        {
            value.clamp(0, last as isize) as usize
        }
    };

    let pixmap = canvas.pixmap_mut();
    let pixels = pixmap.pixels_mut();
    for py in 0..region.pixels as usize {
        let row = (region.y0 as usize + py) * canvas_size + region.x0 as usize;
        #[allow(clippy::cast_precision_loss)]
        let pixel_y = py as f64;
        let grid_y = (pixel_y + 0.5) * scale;
        for px in 0..region.pixels as usize {
            #[allow(clippy::cast_precision_loss)]
            let pixel_x = px as f64;
            let grid_x = (pixel_x + 0.5) * scale;

            let sample = |offset: (f64, f64), frequency: f64| -> f64 {
                noise.signed(
                    pixel_x * frequency + offset.0,
                    pixel_y * frequency + offset.1,
                )
            };
            let sx = grid_x + sample(NOISE_OFFSETS[0], DITHER_FREQUENCY) * dither;
            let sy = grid_y + sample(NOISE_OFFSETS[1], DITHER_FREQUENCY) * dither;

            // Class, identity and hue drift: nearest cell, so a region border
            // stays a border; the dither is what makes it ragged rather than
            // ruled.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let here = (sy.max(0.0) as usize).min(last) * cells + (sx.max(0.0) as usize).min(last);

            // Tone and chroma: bilinear between cell centres.
            let (fx, fy) = (sx - 0.5, sy - 0.5);
            let (x0, y0) = (libm::floor(fx), libm::floor(fy));
            let (tx, ty) = (fx - x0, fy - y0);
            #[allow(clippy::cast_possible_truncation)]
            let (x0, y0) = (x0 as isize, y0 as isize);
            let (ax, bx) = (clamp_cell(x0), clamp_cell(x0 + 1));
            let (ay, by) = (clamp_cell(y0), clamp_cell(y0 + 1));
            let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
            let bilinear = |at: &dyn Fn(usize) -> f64| {
                lerp(
                    lerp(at(ay * cells + ax), at(ay * cells + bx), tx),
                    lerp(at(by * cells + ax), at(by * cells + bx), tx),
                    ty,
                )
            };
            let tone = bilinear(&|cell| f64::from(field.tone[cell]));
            let chroma = bilinear(&|cell| f64::from(field.chroma[cell])) / 255.0;

            // §7.3.5 item 4: blend between the enclosing class's ramp and this
            // cell's own by the identity its feature size earned.
            let drift = f64::from(field.drift[here]) / 2.0;
            let own = cell_palette.color(usize::from(field.class[here]), tone, chroma, drift);
            let earned = u32::from(field.identity[here]);
            let rgb = if earned == 255 {
                own
            } else {
                let base =
                    cell_palette.color(usize::from(field.enclosing[here]), tone, chroma, drift);
                let mix = |a: u8, b: u8| -> u8 {
                    // Round-half-up over the 0..255 weight, the same rounding
                    // rule the schema uses (§4.3).
                    #[allow(clippy::cast_possible_truncation)]
                    {
                        ((u32::from(a) * (255 - earned) + u32::from(b) * earned + 127) / 255) as u8
                    }
                };
                [
                    mix(base[0], own[0]),
                    mix(base[1], own[1]),
                    mix(base[2], own[2]),
                ]
            };

            // The ground grain: the one thing on the plate that is not data. It
            // unifies the surface the way paper does in a print, and §7.2.1
            // corollary 1 exempts it by name.
            let grain = 1.0 + sample(NOISE_OFFSETS[2], PIXEL_GRAIN_FREQUENCY) * PIXEL_GRAIN;
            let shade = |value: u8| -> u8 {
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                {
                    (f64::from(value) * grain + 0.5).clamp(0.0, 255.0) as u8
                }
            };
            pixels[row + px] =
                tiny_skia::ColorU8::from_rgba(shade(rgb[0]), shade(rgb[1]), shade(rgb[2]), 255)
                    .premultiply();
        }
    }
}

// ---------------------------------------------------------------------------
// Entry marker (§7.3.7) and the band rule (§7.4.5)
// ---------------------------------------------------------------------------

/// The grid cell holding a file offset — the inverse of §7.3.1's cell map.
fn cell_at_offset(geometry: CellGeometry, offset: u64) -> Option<(u32, u32)> {
    geometry
        .index_of(offset)
        .map(|index| hilbert::d2xy(geometry.order, index))
}

/// The entry point's marker (§7.3.9 step 4) — the only mark on the plate that
/// points at a single byte.
///
/// Drawn only when the input **has** an entry point, which §7.3.7 states as two
/// conditions and both are normative:
///
/// * `format != Raw`: a raw-salvage input (§4.10) has no container and hence no
///   entry.
/// * `entry_va != 0`. **A shared object with `e_entry = 0` is the ordinary
///   case**, and a PE DLL with `AddressOfEntryPoint = 0` is too. Neither VA is
///   an address; zero is how both formats spell "there is no entry point".
///
///   Left ungated this is worse than a marker at cell 0, because §4.8's map is
///   built from *every* section and non-allocated sections (`.comment`,
///   `.shstrtab`, …) carry `va = 0`: on `libLLVM.so.22.1` the marker landed in
///   `.comment`, 144 MB into the file, pointing at a byte no execution has ever
///   reached. No real entry point can be at VA 0 — neither kernel maps page
///   zero — so the gate cannot suppress a true marker.
///
/// A VA that translates to no file byte — a hand-edited sidecar, or an entry in
/// BSS — draws nothing either, for the same reason §7.3.2 does not draw BSS.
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

/// The hairline rule that separates the content from the furniture band
/// (§7.4.5, §7.3.9 step 5).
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
    use exeviz_core::features::ByteClass;

    use super::*;
    use crate::plate::MIN_SIZE;

    fn opts(size: u32, furniture: bool) -> RenderOpts {
        RenderOpts::new(size, furniture)
    }

    #[test]
    fn plate_identity_is_the_documented_one() {
        let plate = Tapestry;
        assert_eq!(plate.id(), "tapestry");
        assert_eq!(plate.version(), 2, "§14.3 fixes the tapestry at 2");
        assert_eq!(plate.version(), PLATE_VERSION);
        assert!(plate.description().contains("Hilbert"));
        // §7.2.4: a plate's description says whether it is a map or a summary.
        assert!(plate.description().contains("map"));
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

    /// §7.3.5 item 4's blend target is the *local* majority, and the sliding
    /// window is what makes it one.
    #[test]
    fn the_enclosing_class_is_the_local_majority() {
        let code = u8::try_from(ByteClass::Code.index()).expect("13 classes");
        let data = u8::try_from(ByteClass::Data.index()).expect("13 classes");
        let string = u8::try_from(ByteClass::AsciiString.index()).expect("13 classes");

        // A single `Data` cell inside a long code run is enclosed by code…
        let mut class = vec![code; 1_000];
        class[500] = data;
        let enclosing = enclosing_classes(&class);
        assert_eq!(enclosing[500], code);

        // …and the same cell inside a string block is enclosed by strings,
        // which is the case that killed the global-neutral first attempt.
        let mut class = vec![string; 1_000];
        class[500] = data;
        assert_eq!(enclosing_classes(&class)[500], string);

        // A window straddling a boundary follows the side it is on.
        let mut class = vec![code; 1_000];
        class[500..].fill(string);
        let enclosing = enclosing_classes(&class);
        assert_eq!(enclosing[100], code);
        assert_eq!(enclosing[900], string);

        // Degenerate inputs are answers, not panics.
        assert!(enclosing_classes(&[]).is_empty());
        assert_eq!(enclosing_classes(&[data]), vec![data]);
        // A class index no schema can produce is clamped rather than indexed.
        assert_eq!(enclosing_classes(&[250, 250]).len(), 2);
    }

    /// A seam is a property of the ownership grid, one cell wide, on the
    /// boundary side.
    #[test]
    fn seams_darken_exactly_the_boundary_cells() {
        let side = 4;
        let mut field = Field::blank(side);
        field.tone.fill(1.0);
        field.painted = true;
        // Left half owned by function 0, right half by function 1.
        let mut owner = vec![0_u32; side * side];
        for y in 0..side {
            for x in 2..side {
                owner[y * side + x] = 1;
            }
        }
        draw_seams(&mut field, &owner);
        for y in 0..side {
            for x in 0..side {
                let darkened = field.tone[y * side + x] < 1.0;
                assert_eq!(
                    darkened,
                    x == 1,
                    "cell ({x}, {y}) is {}",
                    field.tone[y * side + x]
                );
            }
        }
        // One cell, one darkening: the seam is not applied twice.
        assert!((f64::from(field.tone[1]) - (1.0 - SEAM_WEIGHT)).abs() < 1e-6);

        // A field with one owner has no seams at all.
        let mut field = Field::blank(side);
        field.tone.fill(1.0);
        draw_seams(&mut field, &vec![7_u32; side * side]);
        assert!(field.tone.iter().all(|tone| (*tone - 1.0).abs() < 1e-9));
    }

    /// The recombination weights are a partition: the raw signal keeps whatever
    /// the three smoothed terms do not take, so the mix cannot brighten or
    /// darken the plate as a whole.
    #[test]
    fn the_recombination_weights_sum_to_one() {
        let raw = 1.0 - WEIGHT_CURVE - WEIGHT_MID - WEIGHT_SOFT;
        assert!(raw > 0.0, "the smoothed terms have taken the whole mix");
        assert!(
            (WEIGHT_CURVE + WEIGHT_MID + WEIGHT_SOFT + raw - 1.0).abs() < 1e-12,
            "the weights are not a partition"
        );
        // The structural smoothing is in *grid* space and the curve-space term
        // is the small one — §7.3.5 item 5's whole point.
        const {
            assert!(WEIGHT_CURVE < WEIGHT_SOFT && WEIGHT_CURVE < WEIGHT_MID);
            assert!(SOFT_RADIUS < MID_RADIUS);
        }
    }

    /// The constants that decide pixels, pinned by value. Every one was an
    /// `EXEVIZ_*` environment variable in the rescue prototype.
    #[test]
    fn the_output_defining_constants_are_the_prototypes() {
        assert_eq!(CURVE_RADIUS, 260);
        // The two grid radii are the prototype's *scales* through the shared
        // three-pass kernel, not the prototype's literal numbers: see
        // `SOFT_RADIUS`. `r(r+1)` here against `r(r+1)/3` there.
        assert_eq!(SOFT_RADIUS, 1);
        assert_eq!(MID_RADIUS, 4);
        assert_eq!(SOFT_RADIUS * (SOFT_RADIUS + 1), 2 * (2 + 1) / 3);
        assert_eq!(ENCLOSING_RADIUS, 90);
        assert_eq!(WEIGHT_CURVE.to_bits(), 0.16_f64.to_bits());
        assert_eq!(WEIGHT_MID.to_bits(), 0.18_f64.to_bits());
        assert_eq!(WEIGHT_SOFT.to_bits(), 0.26_f64.to_bits());
        assert_eq!(SHARPEN.to_bits(), 0.55_f64.to_bits());
        assert_eq!(SEAM_WEIGHT.to_bits(), 0.22_f64.to_bits());
        assert_eq!(CELL_GRAIN.to_bits(), 0.022_f64.to_bits());
        assert_eq!(PIXEL_GRAIN.to_bits(), 0.030_f64.to_bits());
        assert_eq!(DITHER_CELLS.to_bits(), 0.30_f64.to_bits());
    }

    /// §7.3.5 item 3's parameters are the foundation's, by name — the plate
    /// does not keep a second copy of the numbers `tone/` was extracted with.
    #[test]
    fn the_standardization_is_the_shared_one() {
        let parameters = Standardization::tapestry();
        assert_eq!(parameters.sigma.to_bits(), 1.85_f64.to_bits());
        assert_eq!(parameters.span_floor.to_bits(), 0.34_f64.to_bits());
        assert_eq!(parameters.midpoint.to_bits(), 0.39_f64.to_bits());
        assert_eq!(parameters.minimum_population, 512);
    }
}
