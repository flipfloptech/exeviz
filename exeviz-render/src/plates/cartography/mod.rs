//! Plate — **cartography** (design §7.10), `PLATE_VERSION` **1**.
//!
//! > An engraved county map of an invented land: entropy is elevation, the
//! > contours are marching squares on that field, and the provinces, towns,
//! > roads and ports are the binary's own structure.
//!
//! `Tier::Bytes`, `FurnitureMode::Integral`, `CostClass::Fast`.
//!
//! # The construction, in order
//!
//! 1. **The sheet is the address space** (`field`), folded onto the plane by
//!    a Hilbert curve so locality survives both ways. The fold occupies the
//!    middle **84%** (`field::DOMAIN`); everything beyond it is ocean
//!    containing no bytes at all, which is what keeps settlements off the
//!    water and makes "unmapped space" literally true.
//! 2. **Elevation is entropy**: four Hilbert lattices at orders 3–6, weighted
//!    `[1.0, 0.68, 0.34, 0.13]`, stretched 1.75× about their own middle, with
//!    a ridged spine, two octaves of hills, a crinkle under one contour
//!    interval, a coast crinkle in a bell around sea level, a domain warp and
//!    a fall into the ocean beyond a wobbled superellipse.
//! 3. **Sea level** is the 34th percentile of the interior height histogram.
//! 4. **The line work** ([`crate::field::contour`]): 13 contours above sea
//!    level with an index line every fifth, the coast, five offshore water
//!    lines contoured from the *distance to the shore*, D8 rivers (`hydro`),
//!    province borders, hachures and ground ornament.
//! 5. **The places** (`places`): settlements from functions, roads from call
//!    edges, ports from imported libraries, sea lanes from import edges, a
//!    vermilion capital at the entry point.
//! 6. **The furniture** (`furniture`): cartouche, compass rose and
//!    references panel, each placed on the emptiest water the sheet offers.
//!
//! # The contour interval is a constant of the plate, not a taste
//!
//! §7.10: there are **13 levels above sea level**, so
//! `interval = (1 − sea_level)/13`, with an index contour every fifth. That
//! number is output-defining twice over — it sets the contour count **and** it
//! is the amplitude bound the plate's own invariant is measured against:
//!
//! > **the fine detail amplitude must be less than one contour interval.**
//!
//! With a field whose fine noise had roughly one interval of amplitude, every
//! octave spawned its own closed loop and the land turned to fur. It is tested
//! rather than respected: `fine_detail_stays_under_one_contour_interval`
//! measures the finished field's fine band against the interval and carries
//! the furred field as a live control.
//!
//! # What is measured on this plate and what is quoted
//!
//! Three numbers in §7.10 are conversions rather than captions, and all three
//! are computed:
//!
//! * the cartouche's **contour interval in bits of entropy**,
//!   `interval × 8·span/1.75`, where `span` is the input's own measured
//!   entropy range (`the_cartouche_interval_is_a_measurement_not_a_constant`);
//! * every **spot height**, which is the mean entropy in bits of the bytes
//!   under that summit;
//! * the **scale of the survey**, which is the address space one square of
//!   paper holds at this canvas size.
//!
//! # Flatness: what the border band did to `M`, and what it did not
//!
//! `flatness.txt`'s header asks a plate that does not sit near its §11.11.2
//! reference to say why, in its own module documentation, with the
//! attribution measured constant by constant. This plate's frozen 512² rows
//! are **1.652 / 60.72, 1.640 / 60.30, 1.405 / 61.40 and 1.343 / 64.52**, and
//! at 2048² it reads `ls` **1.121 / 60.87** and `bat` **0.886 / 60.46** —
//! well under the tapestry's published 10.16 / 6.7 on `ls`, and low enough
//! that review C8 asked whether the border band added in `47b7cd9` had
//! flattened the plate.
//!
//! **It did move `M`, it is one constant, and no detail was lost.** Measured
//! by moving one constant at a time and re-rendering, §11.11.1's region and
//! block edge throughout, with the σ list kept so the median can be taken
//! twice — once over all blocks (that is `M`) and once over the **inked**
//! ones, the blocks with σ ≥ 4 that `F` counts as *not* flat:
//!
//! | subject | shipped `M` / `F` | with `EDGE_SHORE` = 1.0 | with `OCEAN_FLOOR` = 0 |
//! |---|---|---|---|
//! | `ls` @2048² | 1.121 / 60.87 | **1.651** / 57.64 | 1.122 / 60.87 |
//! | `bat` @2048² | 0.886 / 60.46 | **1.480** / 58.27 | 0.912 / 60.48 |
//! | `dyn` @512² | 1.652 / 60.72 | 2.011 / 57.38 | 1.700 / 59.94 |
//! | `codegen` @512² | 1.640 / 60.30 | 1.856 / 58.88 | 1.905 / 58.05 |
//! | `sparse` @512² | 1.405 / 61.40 | 1.574 / 59.03 | 1.430 / 61.32 |
//! | `pe64` @512² | 1.343 / 64.52 | 1.484 / 62.53 | 1.341 / 64.51 |
//!
//! `EDGE_SHORE` is the whole of it on the dogfooding subjects: 0.92 → 1.0
//! takes `ls` from 1.121 to 1.651 and `bat` from 0.886 to 1.480, while
//! removing the ocean floor moves `ls` by **0.001**.
//!
//! And now the half that matters, because a drop in `M` normally means lost
//! detail. **The median σ of the inked blocks does not move:**
//!
//! | subject | inked `M`, shipped → `EDGE_SHORE` 1.0 | inked share of blocks |
//! |---|---|---|
//! | `ls` @2048² | 30.20 → 29.10 | 39.1% → 42.4% |
//! | `bat` @2048² | 31.82 → 31.54 | 39.5% → 41.7% |
//! | `dyn` @512² | 14.77 → 14.26 | 39.3% → 42.6% |
//! | `codegen` @512² | 15.16 → 14.53 | 39.7% → 41.1% |
//! | `sparse` @512² | 15.49 → 15.34 | 38.6% → 41.0% |
//! | `pe64` @512² | 14.80 → 14.27 | 35.5% → 37.5% |
//!
//! The ink is exactly as varied as it was; there is 2–3 points *less* of it,
//! because the band replaces the sheet's outermost ground with open water.
//! What that does to `M` is a property of the metric on this picture rather
//! than of the picture: the σ distribution is **bimodal** — bare ground and
//! blank paper near 1, contoured and hachured country near 15 (512²) or 30
//! (2048²) — and with 60% of blocks in the low mode the median sits on the
//! near-vertical part of the CDF. So here `M` reads *coverage*, not detail:
//! move the coverage 3 points and the median walks a long way along a flat
//! shelf without a single block changing its character.
//!
//! The band stays. The composition is better with it (§7.10's first recorded
//! failure is "the coast must not be the frame", and
//! `the_country_stays_inside_its_own_sheet` is what now holds it), the frozen
//! pairs are the shipped ones, and the gate's live halves still fire: `M`
//! frozen at 1.4–1.7 can drop 25% and `F` at 60–65 can rise 10 points, which
//! is the `MF` in every row.
//!
//! Measured on the tree at this commit, after `47b7cd9` — the last commit
//! that moved the field. The four fixture rows above reproduce
//! `flatness.txt`'s frozen values to three decimals, which is also the check
//! that nothing in this review round moved a pixel.
//!
//! # Re-proofed against the foundation's noise, and what moved
//!
//! §7.2.6's extraction "moves every consumer's field", and every Phase-B plate
//! owes a re-proof with "its §7 constants adjusted if the render needs it".
//! This plate is the odd case, and the odd case is the good one: PR 11 adopted
//! **cartography's own** value noise as the foundation's, "ported with its
//! constants intact", so the re-proof found the generators **bit-identical**
//! rather than merely close —
//! `the_foundations_noise_is_the_prototypes_own_field` writes the prototype's
//! arithmetic out inline and compares 4,096 samples of the value noise, the
//! fbm, the ridged sum and the warp, on `to_bits()`.
//!
//! Six constants did move, and none of them because of the noise:
//!
//! | constant | prototype | here | why |
//! |---|---|---|---|
//! | settlements cap | 900 | **4,096** | §12.3's row |
//! | roads cap | 1,000 | **8,192** | §12.3's row |
//! | ports cap | 11 | **64** | §12.3's row |
//! | contour levels drawn | 12 (`1..13`) | **13** (`1..=13`) | §7.10 says thirteen |
//! | trunk-road share | top 1/24 | **top 4%** | §7.10 says 4% |
//! | stage 3 | displacement | **the flow** | `field::WARP` |
//!
//! and three are new: `field::EDGE_SHORE` (the warp needed room, or the
//! coast lands on the frame), `places::BOW`'s floor (a hub with forty callees
//! drew forty straight lines), and the road-weight band (eight thousand
//! identical strokes read as scribble). Each is documented where it lives with
//! the render that produced it.
//!
//! # Byte tier, and what it degrades to
//!
//! `Tier::Bytes` (§7.1, §9.2): "cartography draws a country with contours,
//! coast and provinces but no towns or roads". Everything in step 4 above is
//! derived from `bytes.entropy` and `container.sections` alone, so an empty
//! code tier is a complete sheet with an empty interior — no settlements, no
//! roads, no sea lanes, no ports (a port's position comes from its library's
//! thunks, and inventing one would be §7.2.3 tier 3's forbidden move) and no
//! capital. `an_empty_code_tier_is_still_a_country` holds it.
//!
//! # Invariant B1
//!
//! Nothing here reads a file. Every mark is a `Features` field put through the
//! fold, and the only randomness is the four layer seeds of §6.1: `"paper"`,
//! `"relief"`, `"scatter"`, `"warp"`.

mod field;
mod furniture;
mod hydro;
mod ink;
mod paint;
mod places;

#[cfg(test)]
mod tests;

use exeviz_core::features::{BinaryFormat, Features, SectionKind};
use tiny_skia::Color;

use crate::address::AddressMap;
use crate::canvas::{polygon_path, Canvas, Point, TAU};
use crate::field::contour::{self, Curve};
use crate::field::noise::{smoothstep, Noise};
use crate::font;
use crate::plate::{
    CapReport, CostClass, FurnitureMode, Plate, RenderError, RenderOpts, RenderOutput, Tier,
};
use crate::seed::{PlateSeeds, SketchParams};

use field::{ScalarField, Terrain};
use ink::{
    caps, disc, dot_dash, draw_text, draw_text_haloed, pecked, pen, stroke_points, stroke_ring,
    Align, Inks, Type,
};
use paint::MapRect;
use places::{Port, Road, Settlement, Territory};

/// This plate's `PLATE_VERSION` (§2.5, §14.3).
pub const PLATE_VERSION: u32 = 1;

/// `Plate::id` — also the plate half of every layer-seed context (§6.1).
pub const ID: &str = "cartography";

/// `Plate::description`, as `exeviz plates` prints it.
///
/// §7.2.4 asks whether the plate is a *map* or a *summary*, and §7.10's
/// Bandwidth line answers **both**: a map for structure, a summary for bytes.
pub const DESCRIPTION: &str =
    "Ordnance survey of an invented land: entropy as elevation with inked contours, sections as \
     provinces, functions as towns, calls as roads (map for structure, summary for bytes)";

// ---------------------------------------------------------------------------
// The four layers (§6.1, §6.4's table, §7.10's Seeds line)
// ---------------------------------------------------------------------------

/// The paper's fibre, mottle and flecks.
pub const LAYER_PAPER: &str = "paper";

/// The relief: the ridged spine's strike, the hills, both crinkles.
pub const LAYER_RELIEF: &str = "relief";

/// Everything scattered or wandered: hachures, stipple, ornament, the meander
/// on rivers, borders and roads.
pub const LAYER_SCATTER: &str = "scatter";

/// The domain warp (§7.10's ±7.5%).
pub const LAYER_WARP: &str = "warp";

// ---------------------------------------------------------------------------
// The contour ladder (§7.10, normative)
// ---------------------------------------------------------------------------

/// §7.10: "There are **13 levels above sea level**, so
/// `interval = (1 − sea_level)/13` in normalised height".
///
/// Output-defining twice over — the contour count and the amplitude bound the
/// plate's invariant is measured against — "so an implementer who picks 20
/// gets both a different sheet and a different meaning for the rule".
pub const CONTOUR_LEVELS: usize = 13;

/// §7.10: "an **index contour every fifth**" — so levels 5 and 10 of the
/// thirteen are cut heavier and darker.
pub const INDEX_EVERY: usize = 5;

/// §7.10's five offshore water lines, as distances from the shore in sheet
/// units: "contours of distance-to-shore rather than of depth and… spaced in
/// their own units".
///
/// The spacing widens outward the way an engraver's water lines do — the first
/// three hug the coast and the last two are a wash of open sea.
pub const WATER_LINES: [f64; 5] = [0.0055, 0.0125, 0.021, 0.032, 0.046];

/// Largest number of named settlements. Not a §12.3 cap: a legibility bound on
/// the *lettering*, which is a fixed-population family (§7.2.3).
const MAX_SETTLEMENT_LABELS: usize = 22;

/// Largest number of spot heights, for the same reason.
const MAX_SPOT_HEIGHTS: usize = 22;

/// The one note the ocean carries — §7.10's "unmapped space", which is
/// literally true: beyond `DOMAIN` there are no bytes at all.
pub(super) const OCEAN_NOTE: &str = "UNMAPPED SPACE";

// ---------------------------------------------------------------------------
// Line weights (§7.2.3: contour and hachure widths are a fixed-population
// family, quoted in canvas units and scaled by `size/2048`)
// ---------------------------------------------------------------------------

/// Every stroke width the sheet uses, in reference-canvas pixels, with the
/// mark it draws.
///
/// A table rather than scattered literals because §7.10 makes the *tonal
/// hierarchy* normative — "near-black coast and lettering, sepia contours with
/// a heavier index line every fifth" — and a hierarchy is a set of relations
/// between weights and colours, which can only be asserted if both are in one
/// place. `the_tonal_hierarchy_is_the_one_the_design_fixes` reads this table
/// and [`ink::SWATCHES`] together.
pub(super) const WEIGHTS: [(&str, f64); 12] = [
    ("contour", 1.00),
    ("contour-index", 1.60),
    ("coast", 2.40),
    ("water-line", 0.95),
    ("river", 0.70),
    ("province", 1.05),
    ("road", 0.70),
    ("trunk-rail", 0.62),
    ("hachure", 0.55),
    ("ornament", 0.70),
    ("frame", 2.40),
    ("map-rule", 1.50),
];

/// Look one weight up by name.
fn weight(name: &str) -> f64 {
    WEIGHTS
        .iter()
        .find(|(key, _)| *key == name)
        .map_or(0.7, |(_, width)| *width)
}

// ---------------------------------------------------------------------------
// The plate
// ---------------------------------------------------------------------------

/// Plate — cartography (§7.10).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cartography;

impl Plate for Cartography {
    fn id(&self) -> &'static str {
        ID
    }

    fn version(&self) -> u32 {
        PLATE_VERSION
    }

    fn description(&self) -> &'static str {
        DESCRIPTION
    }

    /// `Tier::Bytes` (§7.1): the country is the entropy curve and the section
    /// table, and the code tier only populates it. §9.2's degraded form is a
    /// sheet with contours, coast and provinces and no towns.
    fn requires(&self) -> Tier {
        Tier::Bytes
    }

    /// `FurnitureMode::Integral` (§7.4.5): "cartography sets a cartouche in
    /// open water".
    fn furniture_mode(&self) -> FurnitureMode {
        FurnitureMode::Integral
    }

    /// `CostClass::Fast` (§7.10: "~4 s at 2048²").
    fn cost(&self) -> CostClass {
        CostClass::Fast
    }

    fn render(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        render(features, opts)
    }

    /// §11.11.5's ground: the paper and its grain, and the sheet's own frame.
    ///
    /// **Furniture partly kept, and this is the plate where the two come
    /// apart**: the frame is drawn at fixed insets and is kept, but the
    /// cartouche, the scale bar and the compass are not — `draw_furniture`
    /// reads the `Survey` (its projection, its extent, its place names), so
    /// on this plate the furniture is not a fixed population and drawing it
    /// would put the analysis back on a sheet that is meant to be without it.
    /// The control is the stricter for leaving it out only where it must:
    /// less ink on the ground makes the ground *easier* to distinguish, so
    /// this plate's verdict is the weaker claim, and it passes anyway.
    fn ground(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        ground(features, opts)
    }
}

// ---------------------------------------------------------------------------
// What the binary decides
// ---------------------------------------------------------------------------

/// The whole survey, before it is drawn at any particular size.
///
/// Built once and asked twice: [`render`] draws it and [`describe`] reports
/// it, so the probe and the picture cannot disagree — the rule girih's `Panel`
/// and the orrery's `Sky` both follow.
struct Survey {
    terrain: Terrain,
    unsurveyed: ScalarField,
    tint: paint::TintField,
    territories: Vec<Territory>,
    coast: Vec<Curve>,
    contours: Vec<(usize, Vec<Curve>)>,
    water_lines: Vec<Vec<Curve>>,
    rivers: Vec<hydro::River>,
    settlements: Vec<Settlement>,
    settlements_capped: bool,
    roads: Vec<Road>,
    roads_capped: bool,
    routes_capped: bool,
    lanes: Vec<Road>,
    ports: Vec<Port>,
    ports_capped: bool,
    libraries: usize,
    trade_candidates: usize,
    capital: Option<(f64, f64)>,
    sea: f64,
    interval: f64,
}

impl Survey {
    /// Build every mark, in sheet coordinates.
    fn build(features: &Features) -> Result<Self, RenderError> {
        Survey::build_with(features, field::Tuning::SHIPPED)
    }

    /// The same at a chosen [`field::Tuning`] — the controls' entry point, and
    /// the only way a test builds a survey at anything but the shipped field.
    fn build_with(features: &Features, tuning: field::Tuning) -> Result<Self, RenderError> {
        let seeds = PlateSeeds::from_features(ID, features)?;
        let terrain = Terrain::build_with(
            features,
            &seeds.layer_seed(LAYER_WARP),
            &seeds.layer_seed(LAYER_RELIEF),
            tuning,
        );
        let scatter = Noise::from_seed(&seeds.layer_seed(LAYER_SCATTER));
        let address = AddressMap::from_sections(&features.container.sections);

        // One walk of the 384² grid for both passes that ask "which address
        // is under this point": the answer costs a flow advection per cell.
        let addresses = places::Addresses::build(&terrain);
        let (territories, tint) = places::territories(features, &terrain, &addresses);
        let unsurveyed = unsurveyed_field(features, &addresses, &address);

        let sea = f64::from(terrain.sea);
        // §7.10's ladder: 13 levels above sea level, so the interval is
        // `(1 − sea)/13` and the levels are `sea + k·interval` for
        // `k = 1..=13`. The thirteenth sits at the top of the normalised
        // range, where it rings the few summits that reach it.
        #[allow(clippy::cast_precision_loss)]
        let interval = (1.0 - sea) / CONTOUR_LEVELS as f64;
        let mut contours = Vec::with_capacity(CONTOUR_LEVELS);
        for step in 1..=CONTOUR_LEVELS {
            #[allow(clippy::cast_precision_loss)]
            let level = sea + interval * step as f64;
            #[allow(clippy::cast_possible_truncation)]
            let traced =
                contour::traced_and_smoothed(&terrain.h, terrain.grid(), level as f32, 3, 0.030);
            contours.push((step, traced));
        }

        let coast: Vec<Curve> =
            contour::traced_and_smoothed(&terrain.h, terrain.grid(), terrain.sea, 3, 0.022);

        let offshore = terrain.shore_distance();
        let water_lines = WATER_LINES
            .iter()
            .map(|spacing| {
                #[allow(clippy::cast_possible_truncation)]
                contour::traced_and_smoothed(
                    &offshore.values,
                    offshore.side,
                    *spacing as f32,
                    3,
                    0.03,
                )
            })
            .collect();

        let rivers = hydro::rivers(&terrain);
        let (settlements, settlements_capped) = places::settlements(features, &terrain, &address);
        let (ports, ports_capped, libraries) = places::ports(features, &terrain, &address, &coast);
        let lanes = places::sea_routes(features, &settlements, &ports, scatter);
        let drawn = places::roads(features, &settlements, scatter);
        let (roads, roads_capped, routes_capped, trade_candidates) = (
            drawn.courses,
            drawn.roads_capped,
            drawn.routes_capped,
            drawn.route_candidates,
        );
        let capital = capital_position(features, &terrain, &address);

        Ok(Survey {
            terrain,
            unsurveyed,
            tint,
            territories,
            coast,
            contours,
            water_lines,
            rivers,
            settlements,
            settlements_capped,
            roads,
            roads_capped,
            routes_capped,
            lanes,
            ports,
            ports_capped,
            libraries,
            trade_candidates,
            capital,
            sea,
            interval,
        })
    }

    /// The §12.3 caps this render bound, in **§12.3's own row order**:
    /// settlements, roads, trade routes, ports.
    ///
    /// # Why all four, when §7.10's Caps line names two
    ///
    /// Because §12.3 is the one that governs the channel, and its sentence is
    /// unconditional: every cap in the table "is reported in the PNG's
    /// `exeviz:caps` key when it binds". Where the table means *fixed count
    /// rather than a cap on data* it says so in the row — interference's 3,000
    /// emitters, marbling's 2,000 drops — and cartography's row says no such
    /// thing about its twelve trade routes. The paired plate settles the
    /// reading from the other side: §7.8's Caps line names only
    /// `orrery_labels`, and the orrery reports all three of its §12.3 caps in
    /// row order.
    ///
    /// It is not academic. Driven over the 28 analysable fixtures,
    /// `elf/elf64-x86_64-sparse.elf` — one of §11.3's four **fast-set**
    /// fixtures, rendered on every PR on every triple — offers **43** long
    /// hauls and draws twelve. Under the first reading that golden row carried
    /// no `exeviz:caps` key at all while a §12.3 cap was binding on it.
    ///
    /// # The size obligation
    ///
    /// §12.3 permits a cap to depend on `Features`, on `RenderOpts`, or on
    /// both, and puts an obligation on the third case: a provenance golden at
    /// every size where the answer differs. **This plate is the first case
    /// only.** Nothing in the selection reads `opts`: the terrain is a fixed
    /// `field::GRID` at every canvas size, the settlement rank is a `Features`
    /// order, the road reach is a function of the settlement count, and the
    /// port and route selections are orders over the call graph. So its 512²
    /// and 2048² reports agree by construction, and
    /// `the_cap_report_does_not_depend_on_the_canvas_size` plus the CLI's
    /// `no_fixtures_cap_report_varies_with_the_canvas_size` are the checks
    /// that say so rather than a comment claiming it.
    fn caps(&self) -> CapReport {
        let mut caps = CapReport::none();
        caps.record_if(self.settlements_capped, places::CAP_TOWNS);
        caps.record_if(self.roads_capped, places::CAP_ROADS);
        caps.record_if(self.routes_capped, places::CAP_ROUTES);
        caps.record_if(self.ports_capped, places::CAP_PORTS);
        caps
    }

    /// The contour interval in **bits of entropy** — §7.10's own conversion,
    /// `interval × 8·span/1.75`.
    fn interval_bits(&self) -> f64 {
        self.interval * self.terrain.bits_per_unit
    }
}

/// The entry point's place on the sheet, or `None` where there is not one.
///
/// §7.10: "a vermilion star (**suppressed for `Raw` or `entry_va == 0`**)".
/// Both conditions are normative and §7.3.7 states the same rule for every
/// plate that draws one: a shared object has `e_entry = 0`, and without the
/// second condition the marker lands 144 MB into `libLLVM.so`, in `.comment`.
/// The prototype checked only the first.
fn capital_position(
    features: &Features,
    terrain: &Terrain,
    address: &AddressMap,
) -> Option<(f64, f64)> {
    if features.input.format == BinaryFormat::Raw || features.input.entry_va == 0 {
        return None;
    }
    let offset = address.file_off(features.input.entry_va)?;
    let (u, v) = terrain.place(offset);
    Some(terrain.ashore(u, v, 40))
}

/// Executable bytes that no function claims — §7.10's **unsurveyed blank**,
/// "the honest blank of a decode budget".
///
/// The field is 1.0 where the bytes under a point are executable and
/// unclaimed, blurred so the wash has a soft edge. §9.3: it "almost never
/// fires on ordinary binaries… it shows on packed input", which is exactly
/// what makes it worth having.
///
/// **Outside the address square there is nothing to be unsurveyed about.**
/// The grid is [`places::Addresses`], which answers `None` beyond `DOMAIN` —
/// §7.10: "everything beyond it is ocean containing no bytes at all". Sharing
/// that grid with the provinces is what caught the prototype's version of
/// this, which read the *clamped* offset out there and could hatch the last
/// executable byte of the file across a strip of open sea.
fn unsurveyed_field(
    features: &Features,
    addresses: &places::Addresses,
    address: &AddressMap,
) -> ScalarField {
    let side = addresses.side;
    let mut field = ScalarField::new(side);
    if features.code.functions.is_empty() {
        // With no functions at all, *nothing* is claimed — and a sheet whose
        // whole code region is hatched as unsurveyed would be a lie about a
        // byte-tier render rather than a report about a decode budget (§9.2).
        return field;
    }

    let mut executable: Vec<(u64, u64)> = features
        .container
        .sections
        .iter()
        .filter(|section| section.is_executable() && section.file_size > 0)
        .map(|section| {
            (
                section.file_off,
                section.file_off.saturating_add(section.file_size),
            )
        })
        .collect();
    executable.sort_unstable();

    let mut claimed: Vec<(u64, u64)> = Vec::new();
    let mut scratch = Vec::new();
    for function in &features.code.functions {
        for (va, len) in &function.ranges {
            scratch.clear();
            address.map_range(*va, *len, &mut scratch);
            claimed.extend(scratch.iter().copied());
        }
    }
    claimed.sort_unstable();
    let mut merged: Vec<(u64, u64)> = Vec::with_capacity(claimed.len());
    for (start, end) in claimed {
        match merged.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }

    let inside = |ranges: &[(u64, u64)], offset: u64| -> bool {
        let index = ranges.partition_point(|(start, _)| *start <= offset);
        index
            .checked_sub(1)
            .is_some_and(|candidate| offset < ranges[candidate].1)
    };

    for gy in 0..side {
        for gx in 0..side {
            let Some(offset) = addresses.at(gx, gy) else {
                continue;
            };
            if inside(&executable, offset) && !inside(&merged, offset) {
                field.set(gx, gy, 1.0);
            }
        }
    }
    field.blur(2);
    field
}

// ---------------------------------------------------------------------------
// The probe
// ---------------------------------------------------------------------------

/// What one binary's survey came out as — the plate's own measurements,
/// without rasterising them.
///
/// Public because three things outside this module need it and none of them
/// should have to read pixels for it: the plate's tests, the gallery notes,
/// and `exeviz:caps` (§7.4.4), which is written from the same `Survey::caps`
/// this struct's [`caps`](SurveyStats::caps) field holds.
#[derive(Debug, Clone, PartialEq)]
pub struct SurveyStats {
    /// Settlements drawn, up to §12.3's cap.
    pub settlements: usize,
    /// How many at each tier: hamlet, village, town, city.
    pub by_tier: [usize; 4],
    /// How many are phase-2 discoveries, drawn at 45% ink (§4.4.3).
    pub phase_two: usize,
    /// Roads drawn, excluding trade routes and sea lanes.
    pub roads: usize,
    /// …of which double-ruled as trunk roads (§7.10's heaviest 4%).
    pub trunk_roads: usize,
    /// Trade routes drawn, up to the twelve §12.3 allows.
    pub trade_routes: usize,
    /// Long hauls the data offered before that cap.
    pub trade_candidates: usize,
    /// Sea lanes drawn.
    pub sea_lanes: usize,
    /// Ports drawn, up to §12.3's 64.
    pub ports: usize,
    /// Imported libraries the subject offered.
    pub libraries: usize,
    /// Provinces with an inked border.
    pub provinces: usize,
    /// Rivers traced.
    pub rivers: usize,
    /// …of which end in a tarn rather than at the sea.
    pub tarns: usize,
    /// Closed contour loops over all thirteen levels plus the coast.
    pub closed_contours: usize,
    /// Open contour arcs — curves that reach the edge of the field's own grid.
    ///
    /// **Ordinarily zero, and that is the fall into the ocean working**: the
    /// drop past the superellipse is deep enough that no contour survives to
    /// the boundary, so every traced curve closes. The open runs the plate
    /// actually strokes come from the *cut* at unsurveyed ground, which
    /// happens after tracing (`surveyed_runs`).
    pub open_contours: usize,
    /// Sea level, in normalised height.
    pub sea_level: f64,
    /// One contour interval, in normalised height.
    pub interval: f64,
    /// The same interval in **bits of entropy** — what the cartouche prints.
    pub interval_bits: f64,
    /// The subject's measured entropy span, as a fraction of the 8-bit range.
    pub span: f64,
    /// Share of the sheet that is water, in ten-thousandths.
    pub water_bp: u32,
    /// Did this binary have an entry point to star?
    pub capital: bool,
    /// Did §12.3's 12-trade-route cap bind?
    pub routes_capped: bool,
    /// Did §12.3's 64-port cap bind?
    pub ports_capped: bool,
    /// The §12.3 caps that bound, in **§12.3's** row order — settlements,
    /// roads, trade routes, ports. Not §7.10's, which names only the first
    /// two; that reading was review C1's finding and this line was the last
    /// place still repeating it.
    pub caps: CapReport,
}

/// Build this binary's survey and report what it came out as, without
/// rasterising it.
///
/// # Errors
/// As [`Plate::render`]: a sidecar field that is present but unusable.
pub fn describe(features: &Features) -> Result<SurveyStats, RenderError> {
    let survey = Survey::build(features)?;
    let mut by_tier = [0_usize; 4];
    for settlement in &survey.settlements {
        by_tier[usize::from(settlement.tier).min(3)] += 1;
    }
    let (mut closed, mut open) = (0_usize, 0_usize);
    for curve in survey
        .contours
        .iter()
        .flat_map(|(_, curves)| curves)
        .chain(&survey.coast)
    {
        if curve.closed {
            closed += 1;
        } else {
            open += 1;
        }
    }
    let mut water = 0_usize;
    let mut total = 0_usize;
    let grid = survey.terrain.grid();
    for gy in 0..grid {
        for gx in 0..grid {
            total += 1;
            if survey.terrain.h[gy * grid + gx] <= survey.terrain.sea {
                water += 1;
            }
        }
    }
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let water_bp = (10_000.0 * water as f64 / total.max(1) as f64).round() as u32;

    Ok(SurveyStats {
        settlements: survey.settlements.len(),
        by_tier,
        phase_two: survey
            .settlements
            .iter()
            .filter(|settlement| !settlement.certain)
            .count(),
        roads: survey.roads.iter().filter(|road| !road.trade).count(),
        trunk_roads: survey.roads.iter().filter(|road| road.trunk).count(),
        trade_routes: survey
            .roads
            .iter()
            .filter(|road| road.trade && !road.lane)
            .count(),
        trade_candidates: survey.trade_candidates,
        sea_lanes: survey.lanes.len(),
        ports: survey.ports.len(),
        libraries: survey.libraries,
        provinces: survey.territories.len(),
        rivers: survey.rivers.len(),
        tarns: survey.rivers.iter().filter(|river| river.tarn).count(),
        closed_contours: closed,
        open_contours: open,
        sea_level: survey.sea,
        interval: survey.interval,
        interval_bits: survey.interval_bits(),
        span: survey.terrain.span,
        water_bp,
        capital: survey.capital.is_some(),
        routes_capped: survey.routes_capped,
        ports_capped: survey.ports_capped,
        caps: survey.caps(),
    })
}

// ---------------------------------------------------------------------------
// Render
// ---------------------------------------------------------------------------

/// The whole plate, in engraving order.
fn render(features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
    let seeds = PlateSeeds::from_features(ID, features)?;
    let params = SketchParams::from_features(features);
    let inks = Inks::resolve(params, seeds.noise(LAYER_PAPER));
    let survey = Survey::build(features)?;
    let caps = survey.caps();

    let mut canvas = Canvas::for_opts(*opts)?;
    let size = f64::from(opts.size);
    let scale = opts.scale();
    let map = furniture::map_rect(size);
    let grain = Noise::from_seed(&seeds.layer_seed(LAYER_PAPER));
    let scatter = Noise::from_seed(&seeds.layer_seed(LAYER_SCATTER));

    // 1. The paper.
    paint::paper(&mut canvas, grain, &inks);

    // 2. The washes: sea, hypsometric ramp, relief shading, province colour —
    //    then the unsurveyed ground faded back towards bare paper.
    paint::ground(
        &mut canvas,
        map,
        &survey.terrain,
        &survey.tint,
        grain,
        &inks,
    );
    paint::fade_unsurveyed(&mut canvas, map, &survey.unsurveyed, &survey.terrain, &inks);

    // 3. Offshore water lines, before anything on land, because they are the
    //    palest thing on the sheet.
    draw_water_lines(&mut canvas, map, &survey, &inks, scale);

    // 4. The contours, cut where they cross unsurveyed ground.
    draw_contours(&mut canvas, map, &survey, &inks, scale);

    // 5. Relief textures: hachures on the steep, ornament on the quiet.
    hachures(&mut canvas, map, &survey, scatter, &inks, scale);
    strand_and_marsh(&mut canvas, map, &survey, scatter, &inks, scale);
    ground_ornament(&mut canvas, map, features, &survey, scatter, &inks, scale);

    // 6. Water, then the coast that contains it.
    draw_rivers(&mut canvas, map, &survey, scatter, &inks, scale);
    for curve in &survey.coast {
        draw_curve(&mut canvas, map, curve, inks.ink, weight("coast") * scale);
    }

    // 7. Province borders, cut at the water's edge.
    draw_territories(&mut canvas, map, &survey, scatter, &inks, scale);

    // 8. Sea lanes, then the roads between towns.
    draw_roads(
        &mut canvas,
        map,
        &survey.lanes,
        &survey,
        scatter,
        &inks,
        scale,
    );
    draw_roads(
        &mut canvas,
        map,
        &survey.roads,
        &survey,
        scatter,
        &inks,
        scale,
    );

    // 9. The places themselves.
    draw_settlements(&mut canvas, map, &survey, &inks, scale);
    draw_ports(&mut canvas, map, &survey, &inks, scale);
    draw_capital(&mut canvas, map, &survey, &inks, scale);

    // 10. The furniture, then the labels that must dodge it.
    let mut taken: Vec<(f64, f64, f64, f64)> = Vec::new();
    if opts.furniture {
        draw_furniture(
            &mut canvas,
            features,
            map,
            &survey,
            &inks,
            scale,
            &mut taken,
        );
    }
    draw_labels(
        &mut canvas,
        map,
        features,
        &survey,
        &inks,
        scale,
        &mut taken,
    );
    spot_heights(
        &mut canvas,
        map,
        features,
        &survey,
        &inks,
        scale,
        &mut taken,
    );

    // 11. The sheet's own edge.
    furniture::frame(&mut canvas, size, &inks, scale);

    Ok(RenderOutput::new(canvas.into_pixmap()).with_caps(caps))
}

/// §11.11.5's blank-ground control for this plate — see
/// [`Cartography::ground`].
///
/// Steps 1 and 11 of [`render`], through the same two helpers; steps 2 to 10
/// — every wash, line and place the [`Survey`] decides — are left out.
fn ground(features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
    let seeds = PlateSeeds::from_features(ID, features)?;
    let params = SketchParams::from_features(features);
    let inks = Inks::resolve(params, seeds.noise(LAYER_PAPER));

    let mut canvas = Canvas::for_opts(*opts)?;
    let size = f64::from(opts.size);
    let scale = opts.scale();
    let grain = Noise::from_seed(&seeds.layer_seed(LAYER_PAPER));

    paint::paper(&mut canvas, grain, &inks);
    furniture::frame(&mut canvas, size, &inks, scale);

    Ok(RenderOutput::new(canvas.into_pixmap()))
}

// ---------------------------------------------------------------------------
// Line work
// ---------------------------------------------------------------------------

/// Stroke one traced curve, **closed as a ring and open as a polyline**
/// (§11.3.1).
///
/// Marching squares produces both: a contour that closes on itself comes back
/// with `closed = true` and its last vertex equal to its first, and an arc
/// that terminates at the domain edge comes back open. This is the rule's own
/// case — "your contours are *closed loops*… get the distinction right" — and
/// the two paths refuse each other's shapes, so a mistake here is a failed
/// `debug_assert!` in a test build rather than a capped seam in a print.
fn draw_curve(canvas: &mut Canvas, map: MapRect, curve: &Curve, colour: Color, width: f64) {
    let points: Vec<Point> = curve
        .points
        .iter()
        .map(|(u, v)| map.at(f64::from(*u), f64::from(*v)))
        .collect();
    draw_run(canvas, &points, curve.closed, colour, width);
}

/// Stroke a run of canvas points that knows whether it closes.
fn draw_run(canvas: &mut Canvas, points: &[Point], closed: bool, colour: Color, width: f64) {
    draw_run_with(canvas, points, closed, colour, &pen(width));
}

/// The same with a caller's own pen — the dashed ones, which a width cannot
/// carry.
fn draw_run_with(
    canvas: &mut Canvas,
    points: &[Point],
    closed: bool,
    colour: Color,
    stroke: &tiny_skia::Stroke,
) {
    if points.len() < 2 {
        return;
    }
    if closed && crate::canvas::is_ring(points) {
        stroke_ring(canvas, points, colour, stroke);
    } else if closed && points.len() >= 3 {
        // A curve that says it closes but whose ends do not meet to the bit —
        // which the smoother cannot produce and a hand-built input can — is
        // closed here rather than stroked open, so the two ends still join.
        let mut ring = points.to_vec();
        ring.push(points[0]);
        stroke_ring(canvas, &ring, colour, stroke);
    } else {
        stroke_points(canvas, points, colour, stroke);
    }
}

/// Offshore water lines: contours of the distance to the shore, so they echo
/// the coast rather than the sea floor (§7.10).
fn draw_water_lines(canvas: &mut Canvas, map: MapRect, survey: &Survey, inks: &Inks, scale: f64) {
    for (index, curves) in survey.water_lines.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let index_f = index as f64;
        let width = (weight("water-line") - 0.13 * index_f) * scale;
        let alpha = 0.62 - 0.10 * index_f;
        for curve in curves {
            draw_curve(canvas, map, curve, Inks::at(inks.water_soft, alpha), width);
        }
    }
}

/// The thirteen contours above sea level, with an index line every fifth,
/// **cut** where they cross unsurveyed ground (§7.10).
fn draw_contours(canvas: &mut Canvas, map: MapRect, survey: &Survey, inks: &Inks, scale: f64) {
    for (step, curves) in &survey.contours {
        let index_line = step % INDEX_EVERY == 0;
        let width = if index_line {
            weight("contour-index")
        } else {
            weight("contour")
        } * scale;
        let colour = if index_line {
            inks.contour_index
        } else {
            inks.contour
        };
        for curve in curves {
            for (run, closed) in surveyed_runs(curve, &survey.unsurveyed) {
                let points: Vec<Point> = run
                    .iter()
                    .map(|(u, v)| map.at(f64::from(*u), f64::from(*v)))
                    .collect();
                draw_run(canvas, &points, closed, colour, width);
            }
        }
    }
}

/// Split a curve into the runs a predicate keeps.
///
/// A curve nothing cuts comes back **whole, carrying its own `closed` flag**;
/// a curve that is cut comes back as open runs, because a cut loop is an arc.
/// That distinction is the §11.3.1 bookkeeping, and it lives here once rather
/// than at each of the two places that cut a curve — the contours, which stop
/// at unsurveyed ground, and the province borders, which stop at the water's
/// edge.
///
/// It is one function because the second caller is where the rule was actually
/// broken: `draw_territories` strokes whatever the meander returns, and a
/// province whose whole border is ashore returns a closed ring, which went to
/// `polyline_path` and tripped its `debug_assert!` on the first code-less
/// fixture the corpus test reached.
fn kept_runs(
    points: &[(f32, f32)],
    closed: bool,
    keep: impl Fn((f32, f32)) -> bool,
) -> Vec<(Vec<(f32, f32)>, bool)> {
    if points.iter().copied().all(&keep) {
        return vec![(points.to_vec(), closed)];
    }
    let mut runs = Vec::new();
    let mut current: Vec<(f32, f32)> = Vec::new();
    for point in points.iter().copied() {
        if keep(point) {
            current.push(point);
        } else if current.len() >= 2 {
            runs.push((core::mem::take(&mut current), false));
        } else {
            current.clear();
        }
    }
    if current.len() >= 2 {
        runs.push((current, false));
    }
    runs
}

/// The runs of a contour that fall on **surveyed** ground (§7.10: the contours
/// are cut where they cross executable bytes no function claims).
fn surveyed_runs(curve: &Curve, unsurveyed: &ScalarField) -> Vec<(Vec<(f32, f32)>, bool)> {
    kept_runs(&curve.points, curve.closed, |(u, v)| {
        unsurveyed.sample(f64::from(u), f64::from(v)) <= 0.45
    })
}

/// Give a polyline a hand's meander: a smooth perpendicular displacement that
/// tapers to nothing at both ends, so junctions still meet.
///
/// §7.10: "**Straight lines betray the machine**… D8 rivers are staircases at
/// 45° that no corner-cutting removes; they become rivers only with a tapered,
/// arclength-indexed perpendicular meander on top."
fn meander(
    points: &[(f32, f32)],
    noise: Noise,
    amplitude: f64,
    wavelength: f64,
    phase: f64,
) -> Vec<(f32, f32)> {
    if points.len() < 4 {
        return points.to_vec();
    }
    let mut arc = 0.0;
    let mut out = Vec::with_capacity(points.len());
    for index in 0..points.len() {
        let previous = points[index.saturating_sub(1)];
        let next = points[(index + 1).min(points.len() - 1)];
        let here = points[index];
        if index > 0 {
            let dx = f64::from(here.0 - points[index - 1].0);
            let dy = f64::from(here.1 - points[index - 1].1);
            arc += (dx * dx + dy * dy).sqrt();
        }
        let dx = f64::from(next.0 - previous.0);
        let dy = f64::from(next.1 - previous.1);
        let norm = (dx * dx + dy * dy).sqrt();
        if norm < 1e-9 {
            out.push(here);
            continue;
        }
        #[allow(clippy::cast_precision_loss)]
        let fraction = index as f64 / (points.len() - 1) as f64;
        let taper = smoothstep(0.0, 0.12, fraction) * smoothstep(0.0, 0.12, 1.0 - fraction);
        let wave = noise.fbm(arc / wavelength, phase, 1.0, 3);
        let push = amplitude * taper * wave;
        #[allow(clippy::cast_possible_truncation)]
        out.push((
            (f64::from(here.0) - dy / norm * push) as f32,
            (f64::from(here.1) + dx / norm * push) as f32,
        ));
    }
    out
}

/// Short downhill strokes on steep ground — the engraver's shading (§7.10's
/// hachures).
fn hachures(
    canvas: &mut Canvas,
    map: MapRect,
    survey: &Survey,
    noise: Noise,
    inks: &Inks,
    scale: f64,
) {
    let steps = 150;
    let stroke = pen(weight("hachure") * scale);
    for gy in 0..steps {
        for gx in 0..steps {
            let index = f64::from(gy * steps + gx);
            let jitter_u = noise.at(index * 0.917, 3.1) - 0.5;
            let jitter_v = noise.at(7.3, index * 0.613) - 0.5;
            let u = (f64::from(gx) + 0.5 + jitter_u * 0.9) / f64::from(steps);
            let v = (f64::from(gy) + 0.5 + jitter_v * 0.9) / f64::from(steps);
            if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                continue;
            }
            if survey.terrain.relief(u, v) <= 0.012 || survey.unsurveyed.sample(u, v) > 0.4 {
                continue;
            }
            let (gxv, gyv) = survey.terrain.gradient(u, v);
            let slope = (gxv * gxv + gyv * gyv).sqrt();
            if slope < 3.2 {
                continue;
            }
            let strength = smoothstep(3.2, 8.0, slope);
            let length = (0.0020 + 0.0034 * strength) * map.scale();
            let norm = slope.max(1e-9);
            let start = map.at(u, v);
            let end = Point::new(start.x - gxv / norm * length, start.y - gyv / norm * length);
            stroke_points(
                canvas,
                &[start, end],
                Inks::at(inks.contour_index, 0.16 + 0.34 * strength),
                &stroke,
            );
        }
    }
}

/// Sand along the shore and marsh in the wet flats.
fn strand_and_marsh(
    canvas: &mut Canvas,
    map: MapRect,
    survey: &Survey,
    noise: Noise,
    inks: &Inks,
    scale: f64,
) {
    let steps = 300;
    let marsh_pen = pen(weight("ornament") * scale);
    for gy in 0..steps {
        for gx in 0..steps {
            let index = f64::from(gy * steps + gx) + 90_001.0;
            let jitter_u = noise.at(index * 0.371, 11.7) - 0.5;
            let jitter_v = noise.at(19.3, index * 0.827) - 0.5;
            let u = (f64::from(gx) + 0.5 + jitter_u * 1.4) / f64::from(steps);
            let v = (f64::from(gy) + 0.5 + jitter_v * 1.4) / f64::from(steps);
            if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                continue;
            }
            if survey.unsurveyed.sample(u, v) > 0.4 {
                continue;
            }
            let relief = survey.terrain.relief(u, v);
            let (gxv, gyv) = survey.terrain.gradient(u, v);
            let slope = (gxv * gxv + gyv * gyv).sqrt();
            let at = map.at(u, v);
            if (0.0..0.020).contains(&relief) && slope < 2.4 {
                // Sand: a stippled strand.
                if noise.at(u * 411.0, v * 411.0) > 0.42 {
                    continue;
                }
                disc(canvas, at, 0.55 * scale, Inks::at(inks.ink_soft, 0.5));
            } else if (0.012..0.075).contains(&relief) && slope < 0.9 {
                // Marsh: paired dashes.
                if noise.at(u * 233.0 + 5.0, v * 233.0 - 3.0) > 0.22 {
                    continue;
                }
                let half = 2.0 * scale;
                for offset in [-1.4 * scale, 1.4 * scale] {
                    stroke_points(
                        canvas,
                        &[
                            Point::new(at.x - half, at.y + offset),
                            Point::new(at.x + half, at.y + offset),
                        ],
                        Inks::at(inks.water, 0.55),
                        &marsh_pen,
                    );
                }
            }
        }
    }
}

/// §7.10's **ground ornament**: "flat land stippled by the *kind* of section
/// under it: dots for rodata/strings, dashes for data, ticks for symbols and
/// debug".
///
/// The pattern is chosen by the bytes under the point, so an empty province
/// still says what it is — which is this plate's answer to a sparse subject on
/// ground that would otherwise be blank (§7.2.3 tier 2).
fn ground_ornament(
    canvas: &mut Canvas,
    map: MapRect,
    features: &Features,
    survey: &Survey,
    noise: Noise,
    inks: &Inks,
    scale: f64,
) {
    let mut ranges: Vec<(u64, u64, SectionKind)> = features
        .container
        .sections
        .iter()
        .filter(|section| section.file_size > 0)
        .map(|section| {
            (
                section.file_off,
                section.file_off.saturating_add(section.file_size),
                section.kind,
            )
        })
        .collect();
    ranges.sort_unstable_by_key(|entry| entry.0);
    if ranges.is_empty() {
        return;
    }

    let steps = 190;
    let hair = pen(weight("ornament") * scale);
    for gy in 0..steps {
        for gx in 0..steps {
            let index = f64::from(gy * steps + gx) + 400_009.0;
            let jitter_u = noise.at(index * 0.523, 41.7) - 0.5;
            let jitter_v = noise.at(29.3, index * 0.911) - 0.5;
            let u = (f64::from(gx) + 0.5 + jitter_u * 1.5) / f64::from(steps);
            let v = (f64::from(gy) + 0.5 + jitter_v * 1.5) / f64::from(steps);
            if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                continue;
            }
            if survey.terrain.relief(u, v) <= 0.02 || survey.unsurveyed.sample(u, v) > 0.35 {
                continue;
            }
            let (gxv, gyv) = survey.terrain.gradient(u, v);
            if (gxv * gxv + gyv * gyv).sqrt() > 1.9 {
                continue;
            }
            let offset = survey.terrain.address_at(u, v);
            let position = ranges.partition_point(|(start, _, _)| *start <= offset);
            let Some(candidate) = position.checked_sub(1) else {
                continue;
            };
            let (start, end, kind) = ranges[candidate];
            if offset < start || offset >= end {
                continue;
            }
            let at = map.at(u, v);
            let draw = noise.at(u * 331.0 + 7.0, v * 331.0 - 5.0);
            match kind {
                SectionKind::Rodata | SectionKind::Strings => {
                    if draw > 0.34 {
                        continue;
                    }
                    disc(canvas, at, 0.62 * scale, Inks::at(inks.ink_soft, 0.42));
                }
                SectionKind::Data | SectionKind::Bss => {
                    if draw > 0.22 {
                        continue;
                    }
                    stroke_points(
                        canvas,
                        &[
                            Point::new(at.x - 2.1 * scale, at.y),
                            Point::new(at.x + 2.1 * scale, at.y),
                        ],
                        Inks::at(inks.ink_soft, 0.34),
                        &hair,
                    );
                }
                SectionKind::Symbols | SectionKind::DebugInfo => {
                    if draw > 0.20 {
                        continue;
                    }
                    stroke_points(
                        canvas,
                        &[
                            Point::new(at.x - 1.6 * scale, at.y - 1.6 * scale),
                            Point::new(at.x + 1.6 * scale, at.y + 1.6 * scale),
                        ],
                        Inks::at(inks.ink_soft, 0.30),
                        &hair,
                    );
                }
                SectionKind::Relocations | SectionKind::Resources => {
                    if draw > 0.16 {
                        continue;
                    }
                    disc(canvas, at, 0.55 * scale, Inks::at(inks.ink_soft, 0.34));
                    disc(
                        canvas,
                        Point::new(at.x + 2.6 * scale, at.y + 1.4 * scale),
                        0.55 * scale,
                        Inks::at(inks.ink_soft, 0.34),
                    );
                }
                _ => {}
            }
        }
    }
}

/// Rivers: the D8 courses, meandered, widening downstream, a tarn where a
/// course closes (§7.10).
fn draw_rivers(
    canvas: &mut Canvas,
    map: MapRect,
    survey: &Survey,
    noise: Noise,
    inks: &Inks,
    scale: f64,
) {
    for (index, river) in survey.rivers.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let phase = index as f64 * 3.7 + 0.5;
        let wandered = meander(&river.points, noise, 0.0055, 0.020, phase);
        let smoothed = contour::smooth(
            &Curve {
                points: wandered,
                closed: false,
            },
            3,
        );
        let points: Vec<Point> = smoothed
            .points
            .iter()
            .map(|(u, v)| map.at(f64::from(*u), f64::from(*v)))
            .collect();
        if points.len() < 3 {
            continue;
        }
        // Width from catchment (§7.10): draw the whole course thin, then the
        // lower reaches progressively heavier, which is how a river is
        // engraved — one line thickening rather than four lines.
        let mouth_flow = f64::from(*river.flow.last().unwrap_or(&0.0));
        let tiers = [(0.0, 0.7), (0.25, 1.15), (0.55, 1.8), (0.8, 2.7)];
        for (from, width) in tiers {
            if mouth_flow < from * 0.35 {
                continue;
            }
            #[allow(
                clippy::cast_precision_loss,
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss
            )]
            let start = (points.len() as f64 * from) as usize;
            if points.len().saturating_sub(start) < 2 {
                continue;
            }
            stroke_points(
                canvas,
                &points[start..],
                inks.water,
                &pen(width * weight("river") / 0.7 * scale * (0.6 + 0.9 * mouth_flow.min(1.0))),
            );
        }
        if river.tarn && mouth_flow > 0.10 {
            if let Some(last) = points.last().copied() {
                let radius = (1.6 + 3.4 * mouth_flow) * scale;
                disc(canvas, last, radius, Inks::at(inks.water, 0.45));
                ink::ring(canvas, last, radius, inks.water, 0.8 * scale);
            }
        }
    }
}

/// Province borders: dot-dash, meandered, **cut at the water's edge** (§7.10).
fn draw_territories(
    canvas: &mut Canvas,
    map: MapRect,
    survey: &Survey,
    noise: Noise,
    inks: &Inks,
    scale: f64,
) {
    let stroke = dot_dash(weight("province") * scale, 3.4 * scale);
    for (index, territory) in survey.territories.iter().enumerate() {
        for (piece, raw) in territory.curves.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let phase = (index * 17 + piece) as f64 * 2.9 + 5.0;
            let wandered = meander(&raw.points, noise, 0.0032, 0.030, phase);
            // Cut at the water's edge (§7.10), and closed when nothing cut it:
            // a province whose border is entirely ashore is a ring and is
            // stroked as one (§11.3.1).
            for (run, closed) in kept_runs(&wandered, raw.closed, |(u, v)| {
                survey.terrain.relief(f64::from(u), f64::from(v)) > -0.004
            }) {
                let points: Vec<Point> = run
                    .iter()
                    .map(|(u, v)| map.at(f64::from(*u), f64::from(*v)))
                    .collect();
                draw_run_with(canvas, &points, closed, Inks::at(inks.ink, 0.9), &stroke);
            }
        }
    }
}

/// Roads, trade routes and sea lanes, each with its own treatment.
fn draw_roads(
    canvas: &mut Canvas,
    map: MapRect,
    roads: &[Road],
    survey: &Survey,
    noise: Noise,
    inks: &Inks,
    scale: f64,
) {
    let rail = pen(weight("trunk-rail") * scale);
    let ferry = pecked(0.45 * scale, 2.0 * scale, 2.8 * scale);
    let route = pecked(0.8 * scale, 7.0 * scale, 4.5 * scale);
    for (index, road) in roads.iter().enumerate() {
        #[allow(clippy::cast_possible_truncation)]
        let course: Vec<(f32, f32)> = road
            .points
            .iter()
            .map(|(u, v)| (*u as f32, *v as f32))
            .collect();
        #[allow(clippy::cast_precision_loss)]
        let phase = index as f64 * 1.31 + 11.0;
        let course = meander(&course, noise, 0.0035, 0.055, phase);
        // Solid ashore, pecked where the course crosses water.
        let mut run: Vec<Point> = Vec::new();
        let mut run_wet = false;
        for (u, v) in course.iter().copied() {
            let (u, v) = (f64::from(u), f64::from(v));
            let wet = !survey.terrain.is_land(u, v);
            if wet != run_wet && run.len() >= 2 {
                flush_road(
                    canvas, &run, road, run_wet, inks, &rail, &ferry, &route, scale,
                );
                let last = *run.last().expect("non-empty");
                run.clear();
                run.push(last);
            } else if wet != run_wet {
                run.clear();
            }
            run_wet = wet;
            run.push(map.at(u, v));
        }
        if run.len() >= 2 {
            flush_road(
                canvas, &run, road, run_wet, inks, &rail, &ferry, &route, scale,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn flush_road(
    canvas: &mut Canvas,
    points: &[Point],
    road: &Road,
    wet: bool,
    inks: &Inks,
    rail: &tiny_skia::Stroke,
    ferry: &tiny_skia::Stroke,
    route: &tiny_skia::Stroke,
    scale: f64,
) {
    if road.lane {
        // A sea lane exists at sea (§7.10: "drawn only at sea"). Ashore it is
        // somebody else's road.
        if wet {
            stroke_points(canvas, points, Inks::at(inks.water, 0.42), route);
        }
        return;
    }
    if road.trade {
        // A long haul: pecked, bowed and **ashore only** (§7.10).
        if !wet {
            stroke_points(canvas, points, Inks::at(inks.road, 0.52), route);
        }
        return;
    }
    if wet {
        // A road between two towns whose course crosses a bay: the ferry
        // convention, which is how a county map draws a crossing rather than
        // pretending the water is not there.
        stroke_points(canvas, points, Inks::at(inks.water, 0.45), ferry);
        return;
    }
    if road.trunk {
        let (left, right) = ink::rails(points, 2.3 * scale);
        stroke_points(canvas, &left, Inks::at(inks.road, 0.8), rail);
        stroke_points(canvas, &right, Inks::at(inks.road, 0.8), rail);
    } else {
        // A road's weight is its traffic, over the two-decade band a call
        // count actually spans. Without it every lane is drawn like a county
        // road: on `bat` that is 8,000 identical strokes at 0.7 px, and the
        // code region reads as scribble rather than as a network.
        let load = (libm::log2(1.0 + f64::from(road.traffic)) / 5.0).clamp(0.0, 1.0);
        let width = (ROAD_WIDTH.0 + (ROAD_WIDTH.1 - ROAD_WIDTH.0) * load) * scale;
        let alpha = ROAD_ALPHA.0 + (ROAD_ALPHA.1 - ROAD_ALPHA.0) * load;
        stroke_points(canvas, points, Inks::at(inks.road, alpha), &pen(width));
    }
}

/// The width band an ordinary road is drawn at, in reference pixels: a parish
/// lane and a busy county road.
pub(super) const ROAD_WIDTH: (f64, f64) = (0.42, 0.82);

/// …and the ink band that goes with it.
pub(super) const ROAD_ALPHA: (f64, f64) = (0.42, 0.90);

// ---------------------------------------------------------------------------
// Places
// ---------------------------------------------------------------------------

/// A settlement symbol: hamlet dot, village ring, town ring-and-dot, city ring
/// with radiating ticks.
///
/// `certain` is §4.4.3's visible-uncertainty rule — a phase-2 function is
/// drawn at **45% ink**, "so uncertainty is visible in the artwork itself".
fn draw_town_mark(
    canvas: &mut Canvas,
    at: Point,
    tier: u8,
    inks: &Inks,
    scale: f64,
    certain: bool,
) {
    let alpha = if certain { 1.0 } else { PHASE_TWO_INK };
    let ink = Inks::at(inks.ink, alpha);
    let ground = Inks::at(inks.halo, 0.92 * alpha);
    match tier {
        0 => disc(canvas, at, 1.15 * scale, Inks::at(inks.ink, 0.9 * alpha)),
        1 => {
            disc(canvas, at, 2.3 * scale, ground);
            ink::ring(canvas, at, 2.3 * scale, ink, 0.75 * scale);
        }
        2 => {
            disc(canvas, at, 3.5 * scale, ground);
            ink::ring(canvas, at, 3.5 * scale, ink, 0.9 * scale);
            disc(canvas, at, 1.0 * scale, ink);
        }
        _ => {
            let radius = 5.0 * scale;
            disc(canvas, at, radius, ground);
            ink::ring(canvas, at, radius, ink, 1.1 * scale);
            disc(canvas, at, 1.5 * scale, ink);
            for step in 0..8 {
                let angle = TAU * f64::from(step) / 8.0;
                let (cos, sin) = (libm::cos(angle), libm::sin(angle));
                stroke_points(
                    canvas,
                    &[
                        Point::new(at.x + radius * 1.05 * cos, at.y + radius * 1.05 * sin),
                        Point::new(at.x + radius * 1.55 * cos, at.y + radius * 1.55 * sin),
                    ],
                    ink,
                    &pen(0.8 * scale),
                );
            }
        }
    }
}

/// §4.4.3, §7.10: phase-2 functions are drawn at 45% ink.
pub(super) const PHASE_TWO_INK: f64 = 0.45;

/// A harbour: an anchor ring with a mooring bar.
fn draw_port_mark(canvas: &mut Canvas, at: Point, inks: &Inks, scale: f64) {
    disc(canvas, at, 2.6 * scale, Inks::at(inks.halo, 0.9));
    ink::ring(canvas, at, 2.6 * scale, inks.water, 1.0 * scale);
    stroke_points(
        canvas,
        &[
            Point::new(at.x, at.y + 1.0 * scale),
            Point::new(at.x, at.y + 6.0 * scale),
        ],
        inks.water,
        &pen(0.9 * scale),
    );
    stroke_points(
        canvas,
        &[
            Point::new(at.x - 3.0 * scale, at.y + 4.4 * scale),
            Point::new(at.x, at.y + 6.2 * scale),
            Point::new(at.x + 3.0 * scale, at.y + 4.4 * scale),
        ],
        inks.water,
        &pen(0.9 * scale),
    );
}

/// §7.2.3's subject gauge for the settlement symbols: a country with few
/// places draws them larger, because the sheet is the same size either way and
/// 300 specks read as dust.
///
/// A gauge in the *population* rather than in canvas units, which is the rule;
/// clamped to the plate's own legibility floor (1.0, the reference mark) and
/// ceiling (1.9, past which a city's ticks collide with its own name).
pub(super) fn mark_scale(count: usize) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let count = count.max(40) as f64;
    (1.0 + 0.62 * libm::log10(900.0 / count)).clamp(1.0, 1.9)
}

fn draw_settlements(canvas: &mut Canvas, map: MapRect, survey: &Survey, inks: &Inks, scale: f64) {
    let mark = mark_scale(survey.settlements.len()) * scale;
    // Smallest first, so the important marks sit on top.
    for tier in 0..=3_u8 {
        for settlement in survey.settlements.iter().filter(|s| s.tier == tier) {
            let at = map.at(settlement.at.0, settlement.at.1);
            draw_town_mark(canvas, at, tier, inks, mark, settlement.certain);
        }
    }
}

fn draw_ports(canvas: &mut Canvas, map: MapRect, survey: &Survey, inks: &Inks, scale: f64) {
    for port in &survey.ports {
        draw_port_mark(canvas, map.at(port.at.0, port.at.1), inks, scale);
    }
}

/// The entry point: a starred capital in the one accent colour (§7.10).
fn draw_capital(canvas: &mut Canvas, map: MapRect, survey: &Survey, inks: &Inks, scale: f64) {
    let Some((u, v)) = survey.capital else {
        return;
    };
    let at = map.at(u, v);
    let radius = 6.4 * scale;
    let mut star = Vec::with_capacity(16);
    for step in 0..16 {
        let angle = TAU * f64::from(step) / 16.0 - TAU / 4.0;
        let r = if step % 2 == 0 { radius } else { radius * 0.42 };
        star.push(Point::new(
            at.x + r * libm::cos(angle),
            at.y + r * libm::sin(angle),
        ));
    }
    if let Some(path) = polygon_path(&star) {
        canvas.fill_path(&path, Inks::at(inks.accent, 0.9));
        canvas.stroke_path_with_stroke(&path, inks.ink, &pen(0.7 * scale));
    }
    ink::ring(
        canvas,
        at,
        radius * 1.7,
        Inks::at(inks.accent, 0.75),
        0.8 * scale,
    );
}

// ---------------------------------------------------------------------------
// Furniture and labels
// ---------------------------------------------------------------------------

/// Candidate anchors for the cartouche: the four corners of the sheet.
const CARTOUCHE_ANCHORS: [(f64, f64); 4] = [
    (0.245, 0.135),
    (0.755, 0.135),
    (0.245, 0.865),
    (0.755, 0.865),
];

/// Candidate anchors for the compass rose: four corners and two edge middles.
const ROSE_ANCHORS: [(f64, f64); 6] = [
    (0.10, 0.13),
    (0.90, 0.13),
    (0.10, 0.87),
    (0.90, 0.87),
    (0.50, 0.10),
    (0.50, 0.90),
];

/// Candidate anchors for the references panel.
const PANEL_ANCHORS: [(f64, f64); 6] = [
    (0.145, 0.895),
    (0.855, 0.895),
    (0.145, 0.105),
    (0.855, 0.105),
    (0.500, 0.905),
    (0.500, 0.095),
];

/// Cartouche width as a fraction of the map square.
const CARTOUCHE_WIDTH: f64 = 0.40;

/// …and its half-height, for the collision boxes.
const CARTOUCHE_HALF_HEIGHT: f64 = 0.075;

/// Compass-rose radius as a fraction of the map square.
const ROSE_RADIUS: f64 = 0.055;

/// References panel width and height, as fractions of the map square.
const PANEL_SIZE: (f64, f64) = (0.285, 0.129);

fn draw_furniture(
    canvas: &mut Canvas,
    features: &Features,
    map: MapRect,
    survey: &Survey,
    inks: &Inks,
    scale: f64,
    taken: &mut Vec<(f64, f64, f64, f64)>,
) {
    let spot = furniture::open_water(
        &survey.terrain,
        &CARTOUCHE_ANCHORS,
        CARTOUCHE_WIDTH * 0.5,
        CARTOUCHE_HALF_HEIGHT,
        taken,
    );
    taken.push((
        spot.0,
        spot.1,
        CARTOUCHE_WIDTH * 0.55,
        CARTOUCHE_HALF_HEIGHT * 1.25,
    ));
    furniture::cartouche(
        canvas,
        features,
        furniture::Panel {
            centre: map.at(spot.0, spot.1),
            width: CARTOUCHE_WIDTH * map.scale(),
            contour_bits: survey.interval_bits(),
            ports: survey.libraries as u64,
            plate_version: PLATE_VERSION,
        },
        inks,
        scale,
    );

    let rose = furniture::open_water(
        &survey.terrain,
        &ROSE_ANCHORS,
        ROSE_RADIUS * 1.5,
        ROSE_RADIUS * 1.5,
        taken,
    );
    taken.push((rose.0, rose.1, ROSE_RADIUS * 1.7, ROSE_RADIUS * 1.7));
    furniture::compass_rose(
        canvas,
        map.at(rose.0, rose.1),
        ROSE_RADIUS * map.scale(),
        inks,
        scale,
    );

    let panel = furniture::open_water(
        &survey.terrain,
        &PANEL_ANCHORS,
        PANEL_SIZE.0 * 0.5,
        PANEL_SIZE.1 * 0.5,
        taken,
    );
    taken.push((panel.0, panel.1, PANEL_SIZE.0 * 0.55, PANEL_SIZE.1 * 0.62));
    furniture::references(
        canvas,
        map.at(panel.0, panel.1),
        PANEL_SIZE.0 * map.scale(),
        furniture::bytes_per_pixel(features, map),
        inks,
        scale,
    );
}

/// Province names, port names, settlement names, the capital's own name and
/// one note for the ocean — each placed where it fits and dropped where it
/// does not.
fn draw_labels(
    canvas: &mut Canvas,
    map: MapRect,
    features: &Features,
    survey: &Survey,
    inks: &Inks,
    scale: f64,
    taken: &mut Vec<(f64, f64, f64, f64)>,
) {
    // Province names first: they own the most space.
    for territory in &survey.territories {
        if territory.area < 0.014
            || !(0.06..0.94).contains(&territory.label_at.0)
            || !(0.06..0.94).contains(&territory.label_at.1)
        {
            continue;
        }
        let cap = (13.0 + 46.0 * territory.area.min(0.30)).clamp(13.0, 28.0) * scale;
        let style = Type::tracked(cap, cap * 0.60).with_weight(cap * 0.085);
        let at = map.at(territory.label_at.0, territory.label_at.1);
        let width = style.width(&territory.name);
        let box_u = (
            (at.x - width * 0.5 - map.x0) / map.side,
            (at.y - map.y0) / map.side,
        );
        let half = (width * 0.55 / map.side, cap * 1.1 / map.side);
        if collides(taken, (box_u.0 + half.0, box_u.1, half.0, half.1)) {
            continue;
        }
        taken.push((box_u.0 + half.0, box_u.1, half.0, half.1));
        // Set on a very large arc, which is what gives a province name the
        // faint curve an engraver's letterer leaves.
        ink::draw_text_arc(
            canvas,
            &territory.name,
            ink::Arc {
                centre: Point::new(at.x, at.y + map.side * 1.4),
                radius: map.side * 1.4,
                mid_angle: -TAU / 4.0,
                outward: true,
            },
            style,
            Inks::at(inks.ink, 0.72),
        );
    }

    // Ports, their names set out to sea and leaning (§7.10: "italic,
    // water-coloured").
    for port in &survey.ports {
        let (gx, gy) = survey.terrain.gradient(port.at.0, port.at.1);
        let norm = (gx * gx + gy * gy).sqrt().max(1e-9);
        let away = (-gx / norm, -gy / norm);
        let cap = 12.0 * scale;
        let style = Type::tracked(cap, cap * 0.22)
            .with_slant(0.2)
            .with_weight(cap * 0.085);
        let name = caps(&font::middle_truncate(
            &crate::png::transliterate_latin1(&port.name),
            20,
        ));
        let at_u = (
            port.at.0 + away.0 * 0.030,
            port.at.1 + away.1 * 0.030 + 0.004,
        );
        let at = map.at(at_u.0, at_u.1);
        let width = style.width(&name);
        let align = if away.0 < 0.0 {
            Align::Right
        } else {
            Align::Left
        };
        let centre_u = match align {
            Align::Right => at_u.0 - width * 0.5 / map.side,
            _ => at_u.0 + width * 0.5 / map.side,
        };
        let half = (width * 0.55 / map.side, cap * 0.9 / map.side);
        if collides(taken, (centre_u, at_u.1, half.0, half.1))
            || !(0.04..0.96).contains(&(centre_u - half.0))
            || !(0.04..0.96).contains(&(centre_u + half.0))
        {
            continue;
        }
        taken.push((centre_u, at_u.1, half.0, half.1));
        draw_text_haloed(
            canvas,
            &name,
            at,
            style,
            align,
            inks.water,
            ink::Halo {
                colour: Inks::at(inks.halo, 0.7),
                width: 2.0 * scale,
            },
        );
    }

    // Settlements: the biggest named places that still find room.
    let mut labelled = 0;
    for settlement in &survey.settlements {
        if labelled >= MAX_SETTLEMENT_LABELS {
            break;
        }
        let floor = if survey.settlements.len() < 700 { 1 } else { 2 };
        if settlement.tier < floor {
            continue;
        }
        let entry_va = features
            .code
            .functions
            .get(settlement.function)
            .map_or(0, |function| function.entry_va);
        let text = match settlement.name.as_ref() {
            Some(name) => {
                let name = font::middle_truncate(&crate::png::transliterate_latin1(name), 17);
                if settlement.tier == 3 {
                    caps(&name)
                } else {
                    name
                }
            }
            // A nameless place still has a position, and a surveyor still
            // writes it down: the entry address, as the map's only toponym.
            // §7.2.3's tier-2 answer for a stripped subject, where the
            // alternative is a sheet of unnamed dots.
            None if settlement.tier >= 2 => format!("{:X}", entry_va & 0xF_FFFF),
            None => continue,
        };
        let cap = if settlement.tier == 3 {
            14.5 * scale
        } else {
            11.5 * scale
        };
        let style = Type::tracked(cap, cap * 0.16).with_weight(cap * 0.085);
        let width = style.width(&text);
        let offsets = [
            (0.010, 0.004, Align::Left),
            (-0.010, 0.004, Align::Right),
            (0.0, -0.012, Align::Center),
            (0.0, 0.020, Align::Center),
        ];
        for (du, dv, align) in offsets {
            let anchor_u = settlement.at.0 + du;
            let anchor_v = settlement.at.1 + dv;
            let centre_u = match align {
                Align::Left => anchor_u + width * 0.5 / map.side,
                Align::Right => anchor_u - width * 0.5 / map.side,
                Align::Center => anchor_u,
            };
            let half = (width * 0.55 / map.side, cap * 0.85 / map.side);
            if collides(taken, (centre_u, anchor_v, half.0, half.1)) {
                continue;
            }
            if !(0.02..0.98).contains(&centre_u) || !(0.02..0.98).contains(&anchor_v) {
                continue;
            }
            taken.push((centre_u, anchor_v, half.0, half.1));
            draw_text_haloed(
                canvas,
                &text,
                map.at(anchor_u, anchor_v),
                style,
                align,
                inks.ink,
                ink::Halo {
                    colour: Inks::at(inks.halo, 0.82),
                    width: 2.4 * scale,
                },
            );
            labelled += 1;
            break;
        }
    }

    // The capital's own name is the subject's filename: the one place on the
    // sheet where the picture says what it is a picture of, outside the
    // cartouche.
    if let Some((u, v)) = survey.capital {
        let name = caps(&crate::png::transliterate_latin1(&features.input.filename));
        let cap = 16.0 * scale;
        let style = Type::tracked(cap, cap * 0.34).with_weight(cap * 0.10);
        let width = style.width(&name);
        let half = (width * 0.55 / map.side, cap * 1.0 / map.side);
        let anchor_v = v + 0.024;
        if !collides(taken, (u, anchor_v, half.0, half.1)) {
            taken.push((u, anchor_v, half.0, half.1));
            draw_text_haloed(
                canvas,
                &name,
                map.at(u, anchor_v),
                style,
                Align::Center,
                inks.ink,
                ink::Halo {
                    colour: Inks::at(inks.halo, 0.85),
                    width: 3.0 * scale,
                },
            );
        }
    }

    // One note for the ocean. The four anchors are inset far enough that the
    // widest the run can be — `UNMAPPED SPACE` at 15 px tracked 9 px, which is
    // 0.19 of the map square — still clears the frame at every one of them;
    // the prototype's 0.06/0.94 pair put half of it under the border rule on
    // `kernel32`.
    let ocean_spots = [(0.5, 0.045), (0.5, 0.955), (0.14, 0.5), (0.86, 0.5)];
    let spot = furniture::open_water(&survey.terrain, &ocean_spots, 0.10, 0.02, taken);
    let style = Type::tracked(15.0 * scale, 9.0 * scale)
        .with_slant(0.22)
        .with_weight(1.15 * scale);
    draw_text(
        canvas,
        OCEAN_NOTE,
        map.at(spot.0, spot.1),
        style,
        Align::Center,
        Inks::at(inks.water, 0.75),
    );
}

/// Spot heights: a cross and a figure at the local summits, and the figure is
/// the real thing — **the mean entropy, in bits, of the bytes under that
/// point** (§7.10).
fn spot_heights(
    canvas: &mut Canvas,
    map: MapRect,
    features: &Features,
    survey: &Survey,
    inks: &Inks,
    scale: f64,
    taken: &mut Vec<(f64, f64, f64, f64)>,
) {
    let grid = survey.terrain.grid();
    let radius = 7_usize;
    let mut candidates: Vec<(f32, usize, usize)> = Vec::new();
    let mut gy = radius;
    while gy < grid.saturating_sub(radius) {
        let mut gx = radius;
        while gx < grid.saturating_sub(radius) {
            let here = survey.terrain.h[gy * grid + gx];
            if here <= survey.terrain.sea {
                gx += 6;
                continue;
            }
            let mut summit = true;
            let mut ny = gy - radius;
            'scan: while ny <= gy + radius {
                let mut nx = gx - radius;
                while nx <= gx + radius {
                    if survey.terrain.h[ny * grid + nx] > here {
                        summit = false;
                        break 'scan;
                    }
                    nx += 3;
                }
                ny += 3;
            }
            if summit {
                candidates.push((here, gx, gy));
            }
            gx += 6;
        }
        gy += 6;
    }
    candidates.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

    let file_size = features.input.file_size.max(1);
    let curve = &features.bytes.entropy;
    let style = Type::tracked(10.0 * scale, 0.9 * scale).with_weight(0.95 * scale);
    let mut placed: Vec<(f64, f64)> = Vec::new();
    for (_, gx, gy) in candidates {
        if placed.len() >= MAX_SPOT_HEIGHTS {
            break;
        }
        #[allow(clippy::cast_precision_loss)]
        let u = (gx as f64 + 0.5) / grid as f64;
        #[allow(clippy::cast_precision_loss)]
        let v = (gy as f64 + 0.5) / grid as f64;
        if survey.unsurveyed.sample(u, v) > 0.35 {
            continue;
        }
        if placed
            .iter()
            .any(|(pu, pv)| (pu - u).abs() < 0.062 && (pv - v).abs() < 0.045)
        {
            continue;
        }
        let offset = survey.terrain.address_at(u, v);
        // A window around the point rather than a single byte: a spot height
        // is the height of a *hill*, and one entropy window is 16–4096 bytes
        // depending on the input, so the label would otherwise be quoting a
        // finer measurement than the ground it stands on.
        let window = (file_size / 512).clamp(256, 65_536);
        let start = offset.saturating_sub(window / 2);
        let end = (start + window).min(file_size);
        let Some(mean) = curve.mean_q(file_size, start, end.max(start + 1)) else {
            continue;
        };
        // `values_q` is entropy × 512 per §3.4, so this is bits.
        let bits = f64::from(mean) / 512.0;
        let label = format!("{bits:.2}");
        let width = style.width(&label);
        let half = (width * 0.55 / map.side, 8.0 * scale / map.side);
        if collides(taken, (u + 0.012, v, half.0, half.1)) {
            continue;
        }
        taken.push((u + 0.012, v, half.0, half.1));
        placed.push((u, v));

        let at = map.at(u, v);
        let arm = 2.2 * scale;
        stroke_points(
            canvas,
            &[Point::new(at.x - arm, at.y), Point::new(at.x + arm, at.y)],
            inks.ink_soft,
            &pen(0.8 * scale),
        );
        stroke_points(
            canvas,
            &[Point::new(at.x, at.y - arm), Point::new(at.x, at.y + arm)],
            inks.ink_soft,
            &pen(0.8 * scale),
        );
        draw_text_haloed(
            canvas,
            &label,
            Point::new(at.x + 4.5 * scale, at.y + 3.0 * scale),
            style,
            Align::Left,
            inks.ink_soft,
            ink::Halo {
                colour: Inks::at(inks.halo, 0.75),
                width: 2.0 * scale,
            },
        );
    }
}

/// Do two centred boxes (in unit coordinates) overlap?
fn collides(taken: &[(f64, f64, f64, f64)], candidate: (f64, f64, f64, f64)) -> bool {
    taken.iter().any(|(u, v, hw, hh)| {
        (candidate.0 - u).abs() < candidate.2 + hw && (candidate.1 - v).abs() < candidate.3 + hh
    })
}
