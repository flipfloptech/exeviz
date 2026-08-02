//! Plate — **sediment** (design §7.7), `PLATE_VERSION` **1**.
//!
//! > A binary deposited into a botryoidal cavity, crystallised, cut into a
//! > thin section and photographed under crossed polars.
//!
//! `Tier::Bytes`, `FurnitureMode::None`, `CostClass::Slow`. Palette provenance
//! **computed** (§7.2.5) — and this is the plate that subsection singles out:
//! "sediment's colour is *computed* from the Michel-Lévy chart and cannot be
//! authored at all". There is no colour constant anywhere in this module tree.
//! There is a spectrum, the CIE 1931 observer, a matrix and a gamut rule
//! ([`optics`]), and the chart is what comes out.
//!
//! # The six stages
//!
//! Each is a physical process whose parameters — and only whose parameters —
//! come from `Features`:
//!
//! 1. **The cavity** ([`cavity`]) — a union of overlapping spheres, so depth
//!    is analytic and the bands are its level sets.
//! 2. **The stratigraphic column** ([`mod@column`]) — offset 0 at the wall, EOF
//!    last, segmented into zones, levels and bands. Pure `Features`, no seed.
//! 3. **Nucleation and competitive growth** ([`grains`]) — an anisotropic,
//!    multiplicatively weighted Voronoi partition restricted to each nucleus's
//!    own zone.
//! 4. **Crossed-polars optics** ([`optics`]) — `I(λ) = sin²(2θ)·sin²(πΓ/λ)`
//!    integrated against the observer.
//! 5. **Fractures and veins** ([`veins`]) — from the relocation profile and
//!    the string pool, cutting across the grains because they post-date them.
//! 6. **Host rock** — outside the wall and inside every island, and also
//!    [`Sediment::ground`] in its entirety.
//!
//! # What is different from the prototype, and why
//!
//! Where §7.7 and `archive/proto-sediment` disagree, §7.7 wins.
//!
//! | | prototype | here | why |
//! |---|---|---|---|
//! | bulge count | `9 + (sections mod 13) + ⌊6·u⌋`, clamped to 10–26 | **`9 + (sections mod 13)`**, floored at 10 | §7.7 gives the formula without the draw. Its parenthetical "(10–26)" is the *prototype's* range and is corrected to **(10–21)** in this PR — the formula cannot reach 26 |
//! | domain warp | 0.046, 0.014, 0.0042 of the sample edge — **94, 29, 8.6 px** at the 2048² reference canvas | **46, 13.9, 4.2 px**, as [`Warp`](crate::field::noise::Warp) octaves at lacunarity 3.3 | §7.7 quotes "≈46, 14, 4 px at the reference canvas", which is half the prototype's displacement. §7.7 wins; the ladder shape (amplitude ∝ wavelength) is the prototype's and is what makes the three numbers land |
//! | band change points | a class or entropy change may not cut a band shorter than 3 levels | **no minimum run** | §7.7: "a new band at a zone change, a class change, an entropy step > 44 (0.086 bit), or after 11 levels" — four conditions, no fifth |
//! | band retardation | + a ±14 nm seeded jitter and a `+30·e` band-entropy term | **neither** | §7.7's Γ driver table has five drivers and neither of those is one. Dropping them makes the whole column a pure function of `Features` |
//! | band grain spacing | ±20% seeded jitter, clamped to 18–130 px | **`100 − 52·entropy`**, unjittered | same table, same reason; the range is 48–100 px by construction, so the clamp was inert as well as unstated |
//! | detrended entropy | clamped to ±1.6, so the rhythm driver reached ±1.6·(62 − 258·spread) | **clamped to ±1** | §7.7 states the driver as ±(62 − 258·spread) nm |
//! | elongation | `1.10 + 1.9·fibrosity + 1.0·u`, clamped at 3.3 — so 21% of the draw space was against the clamp | **`1.10 + 1.55·fibrosity + 0.65·u`** | §7.7: "the elongation 1.1–3.3 from the band's fibrosity". Same shape, and the range is now exactly the stated one |
//! | fracture and vein counts | `min(1.7·√total, 220)` and `min(0.26·√total, 60)` | **the √ laws alone** | §12.3: "fractures and veins bounded by their `√` laws", and the only cap it asks to be reported is the zone one. A silent second cap that binds above 16,750 relocations is a cap with no channel |
//! | zone cap | drop the *narrowest* zone until 11 remain | **§12.3's order: (section bytes desc, index asc)** | §12.3 states the selection order, and "narrowest span" is not it. The two agree on most subjects and not on all |
//! | noise | a private `value2`/`fbm2` | [`crate::field::noise`] | §7.2.6: one value noise in the tree |
//! | sRGB encode | a private 1,024-entry gamma LUT | [`crate::field::light::SrgbEncoder`] | §7.2.6 again; the shared LUT is 65,536 entries, so the encode is finer as well as shared |
//! | luminance | a spelled-out `0.2126·r + …` | [`Rgb::saturate`](crate::field::light::Rgb::saturate) | §11.11.1 and `scripts/lint-wall.sh` check 7: two files in the tree may name those coefficients and a plate is not one of them |
//! | `Plate::ground` | — | country rock, everywhere (§11.11.5) |
//! | trait surface | `id`/`version`/`description`/`render → Pixmap` | plus `requires`/`furniture_mode`/`cost`, `render → RenderOutput`, `ground` | §7.1 as it stands after PRs 13–20 |
//!
//! # Flatness, and §11.11.2's proximity clause
//!
//! §11.11.2's prototype row is **12.28 / 21.5**, **11.54 / 29.6** and
//! **12.30 / 17.1** on `ls`, `kernel32` and `bat`. Measured on this port's
//! shipped 2048² renders, §11.11.1's metric throughout:
//!
//! | subject | shipped `M` / `F` | §11.11.2's prototype row | this plate's ground |
//! |---|---|---|---|
//! | `ls` | **10.825** / 32.74 | 12.28 / 21.5 | 4.223 / 49.52 |
//! | `kernel32` | **9.420** / 36.62 | 11.54 / 29.6 | 1.769 / 55.29 |
//! | `bat` | **9.610** / 33.86 | 12.30 / 17.1 | 2.531 / 53.06 |
//!
//! **−11.8%, −18.4% and −21.9% on `M`, and `F` up by 7.0 to 16.8 points**, so
//! this plate does *not* simply sit on its prototype row and §11.11.2 says it
//! owes an explanation. Measured, one departure at a time, at 512² on `ls`
//! (shipped `M` 7.053 / `F` 40.69):
//!
//! | departure restored to the prototype's value | `M` | `F` |
//! |---|---|---|
//! | the ±14 nm per-band retardation jitter | 7.374 (**+4.6%**) | 36.55 (−4.14) |
//! | `elong = 1.10 + 1.9·fibrosity + 1.0·u`, clamped at 3.3 | 7.247 (+2.8%) | 39.94 (−0.75) |
//! | the detrended rhythm clamped at ±1.6 rather than ±1 | 7.207 (+2.2%) | 40.52 (−0.17) |
//! | the domain warp at 94 px rather than 46 | 6.647 (−5.8%) | 42.45 (+1.76) |
//!
//! So the three departures that §7.7 forced and that *raise* `M` account for
//! about **+10% of it and −5 points of `F`**, in the direction of the
//! prototype row; the fourth — the warp, where §7.7's number is half the
//! prototype's — pulls the other way. The residual is the codebase: this port
//! draws its value noise from [`crate::field::noise`], and that module's own
//! documentation names **this plate's patchiness domains** as one of the three
//! fields the shared implementation moves. A grain-size field that is a
//! different function is a different mosaic, and a mosaic is what `M`
//! measures.
//!
//! **Both halves of the gate are live on all four frozen rows, and both are
//! answered by the drawing rather than by the paper.** At 512² on the fast set
//! the blank-ground control is **4 of 4 with both halves firing on every row**
//! (`sediment_corpus`'s `the_freeze_is_not_satisfied_by_this_plates_own_ground`:
//! `M` −53.4% to −72.1%, `F` +4.24 to +12.83) — the same class as loom and
//! marbling, and stronger than specimen's or murmuration's 1 of 4.
//!
//! **What the ink pair catches here, and what it cannot** (§11.11.5, where
//! this is now recorded as the third class of limit): it fires 4 of 4 on the
//! two regressions that change *luminance structure* — the extinction crushed
//! (`depth` −7.95% to −14.70%) and a quarter of the nuclei (−3.77% to +4.28%)
//! — and it is blunt against the ones that change *colour*, **derivably**:
//! `ink%` and `depth` are differences of Rec.709 luminance and this plate's
//! palette is computed in chroma.
//!
//! Two qualifications, because the first way this was written overstated it.
//! The plate's own [`DESATURATE`] mixes toward the colour's own **linear**
//! luma ([`Rgb::saturate`](crate::field::light::Rgb::saturate)), so it is
//! luminance-preserving in linear light *only* — the pixel the instrument
//! reads has been through a per-channel tone curve and an sRGB encode, both
//! non-linear. And the pair is blunt rather than blind: mutating `DESATURATE`
//! from 0.22 to 0.60 moves no frozen row, but [`Optics::TIE_DYE`], which is
//! also a chroma-side change, **fails one row of four** at `depth` −1.33%. The
//! table and the two live optics controls are in `sediment_corpus`'s
//! `both_normative_optics_rules_move_the_picture`.
//!
//! # Cost
//!
//! `CostClass::Slow` (§7.1: ≤ 120 s at 2048²), and §7.7 quoted "~50 s at
//! 2048²" from the prototype. Measured on this port, `exeviz render --size
//! 2048`, wall clock on a release build: **17.3 s** for `ls`, **20.4 s** for
//! `kernel32` and **17.5 s** for `bat`. The difference from the prototype is
//! one rewrite: [`Cavity::depth`] compares squared distances and takes a
//! square root only when a sphere improves the running minimum, which removes
//! about a hundred `sqrt`s from each of 16.7 M samples.
//!
//! **The class stays `Slow` rather than moving to `Medium`**, and the reason
//! is the profile the golden harness runs in: `[profile.test]` builds this
//! crate at `opt-level = 3` with debug assertions **on**, and there the same
//! 2048² render is ~3× the release figure — over a minute, which is Slow's
//! band and not Medium's. §11.3's golden split already counts this plate as
//! one of the three `Slow` ones, and a `cost()` that changed by build profile
//! would be worse than one that is conservative.
//!
//! **Single-threaded, deliberately**, which is also why this plate owes no
//! §11.8.1 rule 7 partition test: it does not partition its own rendering, so
//! there is no partition to vary. §11.4's harness varies `RAYON_NUM_THREADS`
//! and this plate — like every plate but marbling — never reads it.

pub mod cavity;
pub mod column;
pub mod grains;
pub mod optics;
pub mod veins;

#[cfg(test)]
mod tests;

use exeviz_core::features::Features;
use tiny_skia::Pixmap;

use crate::address::AddressMap;
use crate::field::light::{Rgb, SrgbEncoder};
use crate::field::noise::Noise;
use crate::plate::{
    CapReport, CostClass, FurnitureMode, Plate, RenderError, RenderOpts, RenderOutput, Tier,
};
use crate::seed::{LayerNoise, PlateSeeds};

use cavity::Cavity;
use column::Column;
use grains::{Grains, HOST_ZONE, NO_GRAIN};
use optics::{Extinction, Gamut, MichelLevy, Modulation};
use veins::{Stroke, Surface};

/// This plate's `PLATE_VERSION` (§2.5, §14.3).
pub const PLATE_VERSION: u32 = 1;

/// `Plate::id` — also the plate half of every layer-seed context (§6.1).
pub const ID: &str = "sediment";

/// §7.7's Seeds line, layer 1: where the bulges of the wall sit.
pub const CAVITY: &str = "cavity";

/// §7.7's Seeds line, layer 2: the domain warp on the depth field.
pub const WARP: &str = "warp";

/// §7.7's Seeds line, layer 3: nucleation, every grain's own properties, and
/// the two-scale warp that sutures the grain boundaries.
pub const NUCLEI: &str = "nuclei";

/// §7.7's Seeds line, layer 4: fractures and veins.
pub const FRACTURE: &str = "fracture";

/// `Plate::description`, as `exeviz plates` prints it.
///
/// §7.2.4 asks whether the plate is a *map* or a *summary*; §7.7's Bandwidth
/// line says **a summary, and the code tier does not reach it at all**, so the
/// line says so in the same words.
pub const DESCRIPTION: &str =
    "Sediment: the file deposited into a botryoidal cavity, crystallised and cut as a \
     petrographic thin section under crossed polars (summary: <=11 zones, per-level entropy and \
     mineral; no function is on the page)";

/// §12.3's one reportable cap for this plate: **11 zones**.
pub const CAP_ZONES: &str = "sediment_zones";

/// Supersampling factor, per axis.
///
/// Grain boundaries, Becke lines and band edges are all one-pixel features of
/// a field that is evaluated rather than drawn, so there is no geometry to
/// anti-alias and no coverage to compute — the only available filter is more
/// samples. Two per axis is what sets the plate's cost — measured 17.3–20.4 s
/// at 2048², release — because the sample count is `(2·size)²`.
pub const SSAA: usize = 2;

/// Probe grid used to find the depth range the frame can actually show.
///
/// §7.7: "Depth is normalised over what the frame can show,
/// `u = (d − d_min)/(d_max − d_min)`, so the whole file is on the page even
/// when the wall is not." 161 × 161 samples of a field whose finest warp
/// octave is 4 px is a coarse probe on purpose: what it estimates is the
/// *envelope*, and a per-pixel exact range would make the column depend on
/// which pixel happened to be deepest.
pub const DEPTH_PROBE: usize = 160;

/// Fewest levels the column is resampled into, whatever the depth span.
pub const MIN_LEVELS: usize = 320;

/// Most levels the column is resampled into.
pub const MAX_LEVELS: usize = 1_500;

/// Floor on the depth span, in output pixels, so a frame that shows almost no
/// depth still has a column.
pub const MIN_DEPTH_SPAN: f64 = 64.0;

/// §7.7's Becke line: a boundary darkening over ~1.5 reference pixels.
///
/// A *fixed-population* family in §7.2.3's table, so it is quoted in canvas
/// units and scales with `size/2048`. "Without it the mosaic looks painted,
/// with it it looks crystalline."
pub const BECKE_PX: f64 = 1.5;

/// How dark the centre of a Becke line goes, as a multiplier.
pub const BECKE_FLOOR: f64 = 0.20;

/// §7.7's grain-orientation driver: **−(spread × 310) nm**.
pub const ORIENT_GAMMA_NM: f64 = 310.0;

/// Retardation added inside a twin lamella, in nanometres — additive, like
/// every other modulation on this plate (§7.7's second normative optics rule).
pub const TWIN_GAMMA_NM: f64 = 26.0;

/// Peak-to-peak retardation of oscillatory zoning, in nanometres.
pub const ZONING_GAMMA_NM: f64 = 30.0;

/// Peak-to-peak retardation of the thin section's own thickness wobble, in
/// nanometres.
pub const WOBBLE_GAMMA_NM: f64 = 20.0;

/// Wavelength of that wobble, in reference pixels.
pub const WOBBLE_WAVELENGTH_PX: f64 = 170.0;

/// How far a grain's colour is pulled toward its own luminance before it is
/// lit.
///
/// A thin section is glass, a condenser and a camera, none of which is
/// perfectly efficient; 22% is what keeps the second-order blues from reading
/// as a printer's cyan. Applied through
/// [`Rgb::saturate`](crate::field::light::Rgb::saturate), which is the tree's
/// one luminance (§11.11.1).
pub const DESATURATE: f64 = 0.22;

/// Least transmission a grain at full extinction shows: not quite black,
/// because a real section has stray light.
pub const EXTINCTION_FLOOR: f64 = 0.032;

/// §7.7's host rock, lowest retardation in nanometres.
pub const HOST_GAMMA_LOW_NM: f64 = 105.0;

/// §7.7's host rock, highest retardation in nanometres.
pub const HOST_GAMMA_HIGH_NM: f64 = 315.0;

/// §7.7's fracture law: count ≈ `1.7·√total` relocations.
pub const FRACTURE_LAW: f64 = 1.7;

/// §7.7's vein law: count ≈ `0.26·√total_count` strings.
pub const VEIN_LAW: f64 = 0.26;

/// Exposure applied to the linear-light accumulation before the tone curve.
pub const EXPOSURE: f64 = 1.30;

/// Weight of the S-curve over plain Reinhard: a polished slab has real blacks
/// and real highlights, and pure Reinhard leaves everything in the middle.
pub const CONTRAST: f64 = 0.34;

/// Plate — sediment (§7.7).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sediment;

impl Plate for Sediment {
    fn id(&self) -> &'static str {
        ID
    }

    fn version(&self) -> u32 {
        PLATE_VERSION
    }

    fn description(&self) -> &'static str {
        DESCRIPTION
    }

    /// `Tier::Bytes` (§7.1): §7.7's Bandwidth line says "the code tier does not
    /// reach it at all", so this plate draws a full section under
    /// `--raw-salvage` and on an ISA with no Tier 2 support. What degrades on
    /// a container-less input is the *zone* structure — one zone instead of
    /// eleven — and nothing else.
    fn requires(&self) -> Tier {
        Tier::Bytes
    }

    /// `FurnitureMode::None` (§7.4.5): a thin section under crossed polars is
    /// a full-bleed object. `--no-furniture` is a documented no-op, which
    /// `exeviz plates` marks so the no-op is discoverable.
    fn furniture_mode(&self) -> FurnitureMode {
        FurnitureMode::None
    }

    /// `CostClass::Slow`: **17.3–20.4 s** at 2048², single-threaded, on a
    /// release build, and about 3× that in the `[profile.test]` build the
    /// golden harness runs in — which is why the class is `Slow` rather than
    /// `Medium`. §7.7's "~50 s" was the prototype's and PR 21 corrected it;
    /// see the module documentation for the rewrite that accounts for the
    /// difference.
    fn cost(&self) -> CostClass {
        CostClass::Slow
    }

    fn render(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        render_slab(features, opts, Slab::Section, Optics::SHIPPED)
    }

    /// §11.11.5's ground: **the same slab, crystallised out of a column that
    /// decided nothing.**
    ///
    /// **Suppressed**, because the binary decides it: the whole stratigraphic
    /// column — every zone, band and level, every entropy rhythm, every
    /// mineral, the unconformities and the grain-size structure that follows
    /// them — the bulge count (the one number `Features` contributes to the
    /// wall, held at [`cavity::BULGE_FLOOR`] here), and every fracture and
    /// vein, which are the relocation and string counts.
    ///
    /// **Kept**, because it is the *material* rather than the drawing:
    ///
    /// * **the composition**, which §7.7's own Authored list makes house style
    ///   — "the full-bleed slab crop and the wall's position mostly
    ///   off-frame". A ground that changed the crop would be measuring the
    ///   crop.
    /// * **the fixed-population families** §7.2.3's table names for this
    ///   plate: the 4.5 px nucleation grid, the 1.5 px Becke lines, and the
    ///   domain warp — plus the two-scale warp that sutures a grain boundary.
    /// * **the host rock**, §7.7 stage 6, wherever the wall or an island
    ///   reaches into the frame.
    /// * **the optics**, because the Michel-Lévy chart is a physical constant
    ///   and not a palette (§7.2.5).
    ///
    /// So the ground is a one-mineral mosaic: the crystals still grow, still
    /// coarsen inward under geometric selection, and still extinguish at their
    /// own azimuths, and there is nothing in the frame that says which binary
    /// it is.
    ///
    /// **The physically prior object — country rock, no cavity at all — was
    /// measured and rejected**, and the rejection is a number rather than a
    /// preference: it reads `M` 17.2 against this plate's own 7.0 on `ls` at
    /// 512², because a fine-grained aggregate at three output pixels per grain
    /// is the noisiest thing this plate can draw. A freeze against *that*
    /// tripped 0 of 4 rows and could never notice the drawing disappearing;
    /// this one trips 4 of 4. [`cavity::Cavity::country_rock`] is kept for the
    /// test that re-measures it.
    ///
    /// `FurnitureMode::None`, so there is no furniture to keep or suppress and
    /// `--no-furniture` changes nothing here either.
    ///
    /// One builder — `render_slab` with [`Slab::Ground`] — so the control
    /// cannot drift from the thing it controls: the two renders differ by one
    /// argument, and that argument's whole effect is which two of the six
    /// stages read `Features`.
    fn ground(&self, features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
        render_slab(features, opts, Slab::Ground, Optics::SHIPPED)
    }
}

/// **The two normative optics rules of §7.7 stage 4, as a switch** — the
/// plate's control surface, and the reason [`Gamut`] and [`Modulation`] are
/// public.
///
/// [`Plate::render`] is always [`Optics::SHIPPED`], so nothing about the
/// shipped picture depends on which binary is in front of it (§7.2.2). The
/// other two are §7.7's own two named failures, kept as renders rather than as
/// sentences (§11.8.1 rule 1): a reviewer can look at both, and
/// `sediment_corpus`'s `both_normative_optics_rules_move_the_picture` measures
/// each against the frozen row on every run. The names are the prototype's
/// for the failures they are *aimed* at; what they are worth in the finished
/// picture is smaller than those names imply, and §7.7 now carries the
/// measurement rather than the epithet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Optics {
    /// What to do with an interference colour outside the sRGB gamut.
    pub gamut: Gamut,
    /// How a retardation modulation is applied.
    pub modulation: Modulation,
}

impl Default for Optics {
    fn default() -> Self {
        Optics::SHIPPED
    }
}

impl Optics {
    /// §7.7's two rules, both obeyed. What [`Plate::render`] draws.
    pub const SHIPPED: Optics = Optics {
        gamut: Gamut::Desaturate,
        modulation: Modulation::Additive,
    };

    /// **The oil slick**: out-of-gamut colours clipped instead of desaturated.
    pub const OIL_SLICK: Optics = Optics {
        gamut: Gamut::Clip,
        modulation: Modulation::Additive,
    };

    /// **The tie-dye**: every grain-level modulation applied as a percentage
    /// of the grain's own retardation instead of as nanometres.
    pub const TIE_DYE: Optics = Optics {
        gamut: Gamut::Desaturate,
        modulation: Modulation::Percentage,
    };
}

/// Which slab is being cut: the subject's, or §11.11.5's blank-ground
/// control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slab {
    /// The plate: this subject's cavity, filled with this subject's column.
    Section,
    /// [`Sediment::ground`]: the same composition, with nothing in it the
    /// binary decided.
    Ground,
    /// **The ground this plate rejected**: country rock, no cavity at all.
    ///
    /// Not reachable through [`Plate`]; [`render_country_rock`] is the only
    /// way to draw it, and the only caller is the test that re-measures why it
    /// is not the ground ([`Sediment::ground`] has the numbers).
    Country,
}

impl Slab {
    /// Is this the subject's own slab?
    #[must_use]
    pub fn is_subject(self) -> bool {
        matches!(self, Slab::Section)
    }
}

/// **§11.11.5's blank-ground control**, as a free function.
///
/// Not a slab a user can ask for. See [`Sediment::ground`] for exactly what it
/// keeps.
///
/// # Errors
/// As [`Plate::render`].
pub fn render_ground(features: &Features, opts: &RenderOpts) -> Result<RenderOutput, RenderError> {
    render_slab(features, opts, Slab::Ground, Optics::SHIPPED)
}

/// **The ground this plate rejected**, as a free function: country rock, no
/// cavity at all.
///
/// Kept because rejecting it was a measurement — see [`Sediment::ground`] —
/// and a measurement that cannot be re-run is a stale citation.
///
/// # Errors
/// As [`Plate::render`].
pub fn render_country_rock(
    features: &Features,
    opts: &RenderOpts,
) -> Result<RenderOutput, RenderError> {
    render_slab(features, opts, Slab::Country, Optics::SHIPPED)
}

/// Render the plate under arbitrary [`Optics`] — **the control surface**.
///
/// # Errors
/// As [`Plate::render`].
pub fn render_tuned(
    features: &Features,
    opts: &RenderOpts,
    optics: Optics,
) -> Result<RenderOutput, RenderError> {
    render_slab(features, opts, Slab::Section, optics)
}

/// Everything one subject makes of the six stages, in one struct.
///
/// Held together so the geometry can be measured without rasterising: the
/// corpus sweep, the census and every geometry test build a `Deposit` and stop
/// here.
#[derive(Debug, Clone)]
pub struct Deposit {
    /// Stage 1.
    pub cavity: Cavity,
    /// Stage 2.
    pub column: Column,
    /// Stage 3.
    pub grains: Grains,
    /// Shallowest depth the frame shows, in canvas pixels.
    pub depth_min: f64,
    /// Depth range the frame shows, in canvas pixels.
    pub depth_span: f64,
    /// The supersampled canvas edge these coordinates are in.
    pub sample_size: f64,
    /// That edge over 2048 (§7.1).
    pub sample_scale: f64,
}

/// Grow one subject's deposit, without rasterising a pixel.
///
/// # Errors
/// [`RenderError::MalformedFeatures`] when the fingerprint is unusable, which
/// is the only thing any stage needs beyond `Features` itself.
pub fn deposit_of(
    features: &Features,
    opts: &RenderOpts,
    slab: Slab,
) -> Result<Deposit, RenderError> {
    let seeds = PlateSeeds::from_features(ID, features)?;
    let out_size = opts.size as usize;
    #[allow(clippy::cast_precision_loss)]
    let sample_size = (out_size * SSAA) as f64;
    let sample_scale = sample_size / f64::from(crate::plate::REFERENCE_SIZE);

    let warp_noise = Noise::from_seed(&seeds.layer_seed(WARP));
    let cavity = match slab {
        Slab::Section => Cavity::build(
            features,
            sample_size,
            sample_scale,
            seeds.noise(CAVITY),
            warp_noise,
        ),
        Slab::Ground => Cavity::blank(sample_size, sample_scale, seeds.noise(CAVITY), warp_noise),
        Slab::Country => Cavity::country_rock(sample_size, sample_scale, warp_noise),
    };

    let (depth_min, depth_span) = depth_range(&cavity, sample_size);
    #[allow(clippy::cast_precision_loss)]
    let wanted = depth_span / SSAA as f64;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let levels = (wanted.round() as usize).clamp(MIN_LEVELS, MAX_LEVELS);
    let column = if slab.is_subject() {
        Column::build(features, levels)
    } else {
        Column::blank(levels)
    };
    let grains = Grains::grow(
        &cavity,
        &column,
        sample_size,
        sample_scale,
        depth_min,
        depth_span,
        seeds.noise(NUCLEI),
        Noise::from_seed(&seeds.layer_seed(NUCLEI)),
    );

    Ok(Deposit {
        cavity,
        column,
        grains,
        depth_min,
        depth_span,
        sample_size,
        sample_scale,
    })
}

/// The same deposit with §7.7's grain-spacing clamp **off** — the control for
/// the repair, and never a render.
///
/// # Errors
/// As [`Plate::render`].
pub fn deposit_unclamped(features: &Features, opts: &RenderOpts) -> Result<Deposit, RenderError> {
    let mut deposit = deposit_of(features, opts, Slab::Section)?;
    let seeds = PlateSeeds::from_features(ID, features)?;
    deposit.grains = Grains::grow_with(
        &deposit.cavity,
        &deposit.column,
        deposit.sample_size,
        deposit.sample_scale,
        deposit.depth_min,
        deposit.depth_span,
        seeds.noise(NUCLEI),
        Noise::from_seed(&seeds.layer_seed(NUCLEI)),
        grains::SpacingClamp::Unclamped,
    );
    Ok(deposit)
}

/// The fraction of a `probe × probe` grid **inside the cavity** whose grain
/// lookup comes back [`NO_GRAIN`] — the statistic that measured §7.7's
/// retracted "whole grid cells go unclaimed", and reads 0.000% with the clamp
/// and 0.000% without it.
#[must_use]
pub fn unclaimed_fraction(deposit: &Deposit, probe: usize) -> f64 {
    let levels = deposit.column.levels().len();
    let mut empty = 0_usize;
    let mut total = 0_usize;
    for py in 0..probe {
        for px in 0..probe {
            #[allow(clippy::cast_precision_loss)]
            let x = (px as f64 + 0.5) / probe as f64 * deposit.sample_size;
            #[allow(clippy::cast_precision_loss)]
            let y = (py as f64 + 0.5) / probe as f64 * deposit.sample_size;
            let depth = deposit.cavity.depth(x, y);
            if depth.dist <= 0.0 {
                continue;
            }
            let u = ((depth.dist - deposit.depth_min) / deposit.depth_span).clamp(0.0, 1.0);
            #[allow(clippy::cast_precision_loss)]
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let level = ((u * (levels - 1) as f64) as usize).min(levels - 1);
            let zone = deposit.column.zone_of_level(level);
            total += 1;
            if deposit.grains.at(x, y, zone).0 == NO_GRAIN {
                empty += 1;
            }
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let fraction = empty as f64 / total.max(1) as f64;
    fraction
}

/// The depth range the frame can actually show (§7.7 stage 1).
fn depth_range(cavity: &Cavity, size: f64) -> (f64, f64) {
    let mut low = f64::MAX;
    let mut high = 1.0_f64;
    for py in 0..=DEPTH_PROBE {
        for px in 0..=DEPTH_PROBE {
            #[allow(clippy::cast_precision_loss)]
            let x = (px as f64 / DEPTH_PROBE as f64) * (size - 1.0);
            #[allow(clippy::cast_precision_loss)]
            let y = (py as f64 / DEPTH_PROBE as f64) * (size - 1.0);
            let depth = cavity.depth(x, y).dist;
            high = high.max(depth);
            low = low.min(depth);
        }
    }
    // With the wall outside the crop, depth 0 is the shallowest point still in
    // view; a negative floor would spend a third of the column on rock that is
    // not in the frame.
    let low = low.max(0.0);
    (low, (high - low).max(MIN_DEPTH_SPAN))
}

/// Render one slab — the one builder [`Plate::render`] and [`Plate::ground`]
/// share.
fn render_slab(
    features: &Features,
    opts: &RenderOpts,
    slab: Slab,
    optics: Optics,
) -> Result<RenderOutput, RenderError> {
    let seeds = PlateSeeds::from_features(ID, features)?;
    let deposit = deposit_of(features, opts, slab)?;
    let out_size = opts.size as usize;
    let scale = opts.scale();

    let chart = MichelLevy::with_gamut(optics.gamut);
    let extinction = Extinction::new();
    let grain_noise = Noise::from_seed(&seeds.layer_seed(NUCLEI));
    let seam = deposit.column.seam_strength();
    let level_top = deposit.column.levels().len() - 1;
    let becke = BECKE_PX * deposit.sample_scale;

    let mut surface = Surface::new(out_size);
    #[allow(clippy::cast_precision_loss)]
    let inv_samples = 1.0 / (SSAA * SSAA) as f64;
    for oy in 0..out_size {
        for ox in 0..out_size {
            let mut accumulated = Rgb::new(0.0, 0.0, 0.0);
            for sy in 0..SSAA {
                for sx in 0..SSAA {
                    #[allow(clippy::cast_precision_loss)]
                    let x = (ox * SSAA + sx) as f64 + 0.5;
                    #[allow(clippy::cast_precision_loss)]
                    let y = (oy * SSAA + sy) as f64 + 0.5;
                    let depth = deposit.cavity.depth(x, y);
                    let colour = if depth.dist <= 0.0 {
                        host_rock(&deposit, grain_noise, x, y, &chart, &extinction, becke)
                    } else {
                        let u =
                            ((depth.dist - deposit.depth_min) / deposit.depth_span).clamp(0.0, 1.0);
                        #[allow(clippy::cast_precision_loss)]
                        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                        let level = ((u * level_top as f64) as usize).min(level_top);
                        let band = deposit.column.band_at(level);
                        let zone = deposit.column.zone_of_level(level);
                        let (gx, gy) = grain_point(grain_noise, x, y, deposit.sample_scale);
                        let (index, gap) = deposit.grains.at(gx, gy, zone);
                        shade(
                            &deposit,
                            index,
                            gap,
                            becke,
                            (gx, gy),
                            band,
                            seam[level],
                            &chart,
                            &extinction,
                            grain_noise,
                            optics.modulation,
                        )
                    };
                    accumulated = accumulated + colour;
                }
            }
            surface.put(ox, oy, accumulated.scale(inv_samples));
        }
    }

    if slab.is_subject() {
        draw_structures(
            &mut surface,
            features,
            &deposit,
            scale,
            seeds.noise(FRACTURE),
        );
    }

    let pixmap = encode(&surface, opts.size)?;
    // §12.3: this plate reports exactly one cap, and only the section slab has
    // zones to cap. The ground draws none, so it says nothing — which is also
    // what a plate with an empty column would say, and the pair
    // `the_zone_cap_is_reported_only_when_it_binds` is what keeps the channel
    // from being vacuous in either direction.
    let mut caps = CapReport::none();
    if slab.is_subject() {
        caps.record_if(deposit.column.zones_capped(), CAP_ZONES);
    }
    Ok(RenderOutput::new(pixmap).with_caps(caps))
}

/// The small two-scale offset applied before the grain lookup, so grain
/// boundaries are **sutured curves** rather than the straight chords of a
/// plain Voronoi diagram (§7.7 stage 3).
fn grain_point(field: Noise, x: f64, y: f64, scale: f64) -> (f64, f64) {
    let coarse = 1.0 / (52.0 * scale);
    let fine = 1.0 / (11.0 * scale);
    let coarse_amplitude = 6.5 * scale;
    let fine_amplitude = 1.5 * scale;
    let dx = coarse_amplitude * field.fbm(x, y, coarse, 2)
        + fine_amplitude * field.signed(x * fine, y * fine);
    let dy = coarse_amplitude * field.fbm(x + 19.3, y - 4.7, coarse, 2)
        + fine_amplitude * field.signed(x * fine - 5.5, y * fine + 8.2);
    (x + dx, y + dy)
}

/// Where the host rock looks its grain up — **the same warped point the
/// cavity uses**.
///
/// A function rather than a call, because it is the mechanism a test has to be
/// able to read (§11.8.1 rule 1) and because the obvious mistranslation lives
/// exactly here: `archive/proto-sediment` decorrelates the host's suturing
/// warp from the cavity's by salting the warp *noise*, and translating the
/// *lookup point* instead — by the same 77 px — reads the grain field 77 px
/// away from the pixel, walks off the acceleration grid within 77 px of two
/// frame edges, and paints a 38-pixel band of the no-nucleus fallback down the
/// right and bottom of every ground. This port shipped that for one afternoon.
///
/// Nothing needs decorrelating: the host and the cavity draw from disjoint
/// nucleus sets already, because a nucleus belongs to one zone and
/// [`grains::HOST_ZONE`] is not one of the column's.
#[must_use]
pub fn host_point(field: Noise, x: f64, y: f64, scale: f64) -> (f64, f64) {
    grain_point(field, x, y, scale)
}

/// One sample inside the cavity: the grain that owns it, lit by the physics.
#[allow(clippy::too_many_arguments)]
fn shade(
    deposit: &Deposit,
    index: u32,
    gap: f64,
    becke: f64,
    at: (f64, f64),
    band: &column::Band,
    seam: f64,
    chart: &MichelLevy,
    extinction: &Extinction,
    field: Noise,
    modulation: Modulation,
) -> Rgb {
    if index == NO_GRAIN {
        // Unreachable while the spacing clamp holds (§7.7, `grains`), and a
        // plausible colour is far less visible than a flat patch if it ever is
        // not: `the_spacing_clamp_fires_rarely_and_the_frame_is_claimed_
        // either_way` is what says the branch is dead at the shipped
        // constants, with the clamp and without it.
        let colour = chart.lookup(band.gamma);
        return colour.scale(0.4 * band.bright * seam);
    }
    let seed = &deposit.grains.seeds()[index as usize];
    let dx = at.0 - seed.x;
    let dy = at.1 - seed.y;
    let along = dx * seed.nx + dy * seed.ny;
    let side = dy * seed.nx - dx * seed.ny;

    // Every one of these is additive in nanometres — §7.7's second normative
    // optics rule — except the accessory species, which §7.7's own driver
    // table gives as a multiplier because an accessory is a different mineral
    // rather than a modulation of this one.
    let mut gamma = optics::modulate(
        band.gamma,
        -band.spread * ORIENT_GAMMA_NM * seed.orient,
        modulation,
    ) * seed.species;
    let mut theta = seed.theta + seed.undulose * along;

    // Polysynthetic twinning: alternating lamellae extinguish at mirrored
    // azimuths, so a twinned grain is striped even where its colour is flat.
    if seed.lamella > 0.0 {
        let lamella = (side / seed.lamella).floor();
        #[allow(clippy::cast_possible_truncation)]
        let parity = (lamella as i64) & 1;
        if parity == 1 {
            theta = -theta + 0.16;
            gamma = optics::modulate(gamma, TWIN_GAMMA_NM, modulation);
        }
    }
    // Oscillatory zoning: a growth-rate rhythm inside one crystal.
    if seed.zoning > 0.0 {
        let radius = (along * along + side * side).sqrt() / seed.zoning;
        let phase = radius - radius.floor();
        let triangle = 1.0 - (2.0 * phase - 1.0).abs();
        gamma = optics::modulate(gamma, ZONING_GAMMA_NM * (triangle - 0.5), modulation);
    }
    // A thin section is never perfectly even, and thickness is the other half
    // of Γ = t·Δn.
    let wobble_frequency = 1.0 / (WOBBLE_WAVELENGTH_PX * deposit.sample_scale);
    gamma = optics::modulate(
        gamma,
        WOBBLE_GAMMA_NM * field.fbm(at.0 + 311.0, at.1 - 197.0, wobble_frequency, 2),
        modulation,
    );

    let colour = chart.lookup(gamma).saturate(1.0 - DESATURATE);
    let transmission = extinction.at(theta);
    // Interlocking grains are read by their edges: a thin darkening along the
    // shared face is the Becke line of a real section, and without it the
    // mosaic looks painted rather than crystalline.
    let edge = (gap / becke).clamp(0.0, 1.0);
    let rim = BECKE_FLOOR + (1.0 - BECKE_FLOOR) * (edge * edge * (3.0 - 2.0 * edge));
    let level =
        (EXTINCTION_FLOOR + (1.0 - EXTINCTION_FLOOR) * transmission) * band.bright * seam * rim;
    Rgb::new(
        colour.r * level * band.tint[0],
        colour.g * level * band.tint[1],
        colour.b * level * band.tint[2],
    )
}

/// One sample outside the wall or inside an island — §7.7 stage 6.
///
/// > a fine-grained aggregate at low retardation (105–315 nm) with its own
/// > grain boundaries — dark enough to frame the cavity, textured enough not
/// > to read as a hole punched in it.
fn host_rock(
    deposit: &Deposit,
    field: Noise,
    x: f64,
    y: f64,
    chart: &MichelLevy,
    extinction: &Extinction,
    becke: f64,
) -> Rgb {
    let (gx, gy) = host_point(field, x, y, deposit.sample_scale);
    let (index, gap) = deposit.grains.at(gx, gy, HOST_ZONE);
    let (key, edge) = if index == NO_GRAIN {
        // A sliver of rock at the frame edge with no nucleus in reach. Keep it
        // textured rather than flat.
        let frequency = 1.0 / (5.0 * deposit.sample_scale);
        let value = field.at(x * frequency, y * frequency);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let key = (value * 4_096.0) as u64;
        (key.wrapping_mul(0x9E37_79B9), 1.0_f64)
    } else {
        let seed = &deposit.grains.seeds()[index as usize];
        (seed.key, (gap / (0.8 * becke)).clamp(0.0, 1.0))
    };
    let draw = LayerNoise::from_u64(key);
    let gamma = HOST_GAMMA_LOW_NM + (HOST_GAMMA_HIGH_NM - HOST_GAMMA_LOW_NM) * draw.unit(0x5A);
    let theta = draw.unit(0x5D) * core::f64::consts::PI;
    let transmission = extinction.at(theta);
    let colour = chart.lookup(gamma);
    let level = (0.08 + 0.55 * transmission) * (0.30 + 0.70 * edge) * 0.40;
    // One grain in about 170 catches the light: a heavy accessory in the
    // matrix, and what stops the country rock reading as a flat mask.
    let speck = if draw.unit(0x5B) > 0.994 {
        0.10 * draw.unit(0x5C)
    } else {
        0.0
    };
    Rgb::new(
        colour.r * level * 1.12 + speck,
        colour.g * level + speck * 0.9,
        colour.b * level * 0.84 + speck * 0.7,
    )
}

/// §7.7 stage 5: fractures from the relocation profile, veins from the string
/// pool.
fn draw_structures(
    surface: &mut Surface,
    features: &Features,
    deposit: &Deposit,
    scale: f64,
    draw: LayerNoise,
) {
    #[allow(clippy::cast_precision_loss)]
    let out_size = surface.size() as f64;
    #[allow(clippy::cast_precision_loss)]
    let ssaa = SSAA as f64;
    // The shading ran at sample resolution; the strokes are drawn at output
    // resolution, so the depth test has to convert.
    let inside = |x: f64, y: f64| -> bool { deposit.cavity.depth(x * ssaa, y * ssaa).dist > 0.0 };

    let profile = reloc_profile(features);
    let fractures = fracture_count(features.container.relocs.total);
    for index in 0..fractures {
        let key = (index as u64) * 64;
        let target = sample_profile(&profile, draw.unit(key));
        let Some((x, y, nx, ny)) = point_at_depth(deposit, target, out_size, draw, key) else {
            continue;
        };
        // Shrinkage cracks in a radial crust open perpendicular to the bands,
        // so a fracture propagates roughly along the growth direction.
        let swing = 0.55 * draw.signed(key + 1);
        let direction = rotate(nx, ny, swing);
        let steps = 26.0 + 150.0 * draw.unit(key + 2);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let steps = steps as u32;
        veins::trace(
            surface,
            &Stroke {
                start: (x, y),
                direction,
                steps,
                step_len: 2.2 * scale,
                width: (0.62 + 0.65 * draw.unit(key + 3)) * scale,
                wander: 0.17,
                strength: 0.62,
                multiply: Rgb::new(0.16, 0.17, 0.20),
                add: Rgb::new(0.0, 0.0, 0.0),
                key: key + 0xF0,
            },
            draw,
            &inside,
        );
    }

    let strings = &features.container.strings;
    let veins_wanted = vein_count(strings.total_count);
    #[allow(clippy::cast_precision_loss)]
    let file_size = features.input.file_size.max(1) as f64;
    for index in 0..veins_wanted {
        let key = 0x5EED_0000 + (index as u64) * 64;
        let target = if strings.sample.is_empty() {
            draw.unit(key)
        } else {
            #[allow(clippy::cast_precision_loss)]
            let span = strings.sample.len() as f64;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let pick = (draw.unit(key) * span) as usize;
            let entry = &strings.sample[pick.min(strings.sample.len() - 1)];
            #[allow(clippy::cast_precision_loss)]
            let offset = entry.file_off as f64;
            offset / file_size
        };
        let Some((x, y, nx, ny)) = point_at_depth(deposit, target, out_size, draw, key) else {
            continue;
        };
        // A vein is a later fluid in an open crack, and it crosses the bands.
        let swing = 0.9 * draw.signed(key + 1) + core::f64::consts::FRAC_PI_2;
        let direction = rotate(nx, ny, swing);
        let steps = 40.0 + 220.0 * draw.unit(key + 2);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let steps = steps as u32;
        let pale = 0.16 + 0.34 * draw.unit(key + 4);
        veins::trace(
            surface,
            &Stroke {
                start: (x, y),
                direction,
                steps,
                step_len: 2.0 * scale,
                width: (1.0 + 2.0 * draw.unit(key + 3)) * scale,
                wander: 0.10,
                strength: 0.42,
                multiply: Rgb::new(0.35, 0.35, 0.38),
                add: Rgb::new(pale * 0.42, pale * 0.44, pale * 0.46),
                key: key + 0xB0,
            },
            draw,
            &inside,
        );
    }
}

/// Rotate a unit vector by an angle.
fn rotate(nx: f64, ny: f64, angle: f64) -> (f64, f64) {
    let (sin, cos) = (libm::sin(angle), libm::cos(angle));
    (nx * cos - ny * sin, nx * sin + ny * cos)
}

/// §7.7's fracture law, `1.7·√total`, with no second cap (§12.3: "bounded by
/// their `√` laws").
#[must_use]
pub fn fracture_count(relocations: u64) -> usize {
    #[allow(clippy::cast_precision_loss)]
    let total = relocations as f64;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let count = (total.sqrt() * FRACTURE_LAW) as usize;
    count
}

/// §7.7's vein law, `0.26·√total_count`.
#[must_use]
pub fn vein_count(strings: u64) -> usize {
    #[allow(clippy::cast_precision_loss)]
    let total = strings as f64;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let count = (total.sqrt() * VEIN_LAW) as usize;
    count
}

/// The relocation density as a cumulative profile over **file offset**, which
/// is what a depth is.
///
/// `RelocDensity` is bucketed by VA, so this is the one place the plate needs
/// [`AddressMap`] — §4.8's VA↔offset rule, shared because six plates need it
/// to agree (§7.2.6).
fn reloc_profile(features: &Features) -> Vec<(f64, f64)> {
    let relocs = &features.container.relocs;
    let counts = relocs.counts().unwrap_or_default();
    let address = AddressMap::from_sections(&features.container.sections);
    #[allow(clippy::cast_precision_loss)]
    let file_size = features.input.file_size.max(1) as f64;
    let mut profile = Vec::new();
    let mut total = 0.0_f64;
    for (index, count) in counts.iter().enumerate() {
        if *count == 0 {
            continue;
        }
        let va = relocs
            .base_va
            .saturating_add(relocs.bucket_bytes.saturating_mul(index as u64));
        if let Some(offset) = address.file_off(va) {
            #[allow(clippy::cast_precision_loss)]
            let position = offset as f64 / file_size;
            total += f64::from(*count);
            profile.push((position, total));
        }
    }
    profile
}

/// Draw one depth from a cumulative profile.
fn sample_profile(profile: &[(f64, f64)], draw: f64) -> f64 {
    let Some((_, total)) = profile.last() else {
        return draw;
    };
    let pick = draw * total;
    for (position, cumulative) in profile {
        if *cumulative >= pick {
            return *position;
        }
    }
    profile[profile.len() - 1].0
}

/// Find a point in the frame whose normalised depth is close to `target`.
///
/// A rejection search over 48 draws rather than an inversion, because the
/// depth field is a distance field through a domain warp and has no closed
/// inverse. The bound is fixed, never a convergence (§10 mechanism 4): 48
/// draws, keep the best, stop early at 0.01.
fn point_at_depth(
    deposit: &Deposit,
    target: f64,
    out_size: f64,
    draw: LayerNoise,
    key: u64,
) -> Option<(f64, f64, f64, f64)> {
    #[allow(clippy::cast_precision_loss)]
    let ssaa = SSAA as f64;
    let mut best = f64::MAX;
    let mut found = None;
    for attempt in 0..48_u64 {
        let index = key + 8 + attempt * 2;
        let x = draw.unit(index) * (out_size - 1.0);
        let y = draw.unit(index + 1) * (out_size - 1.0);
        let depth = deposit.cavity.depth(x * ssaa, y * ssaa);
        if depth.dist <= 0.0 {
            continue;
        }
        let u = (depth.dist - deposit.depth_min) / deposit.depth_span;
        let error = (u - target).abs();
        if error < best {
            best = error;
            found = Some((x, y, depth.nx, depth.ny));
        }
        if best < 0.01 {
            break;
        }
    }
    found
}

/// Reinhard on linear light, with a gentle S on top.
///
/// Reinhard keeps the second-order colours saturated while letting the
/// high-order whites roll off instead of clipping — which is the same
/// instinct as [`optics::Gamut::Desaturate`] one stage later, and for the same
/// reason: a clipped channel is a saturated channel.
#[must_use]
pub fn tone(value: f64) -> f64 {
    let exposed = (value * EXPOSURE).max(0.0);
    let mapped = exposed / (1.0 + exposed);
    let s = mapped * mapped * (3.0 - 2.0 * mapped);
    mapped + (s - mapped) * CONTRAST
}

/// Tone-map and encode the accumulation surface.
fn encode(surface: &Surface, size: u32) -> Result<Pixmap, RenderError> {
    let mut pixmap = Pixmap::new(size, size).ok_or(RenderError::Canvas {
        width: size,
        height: size,
    })?;
    let encoder = SrgbEncoder::new();
    let side = size as usize;
    // Alpha is 255 everywhere, so premultiplied and straight agree and the
    // bytes go in wholesale — §7.4.4 permits writing RGB straight into the
    // pixmap and names the plates that do.
    for (index, slot) in pixmap.data_mut().chunks_mut(4).enumerate() {
        let (x, y) = (index % side, index / side);
        let linear = surface.get(x, y);
        let mapped = Rgb::new(tone(linear.r), tone(linear.g), tone(linear.b));
        let [r, g, b] = encoder.encode_rgb(mapped);
        slot.copy_from_slice(&[r, g, b, 255]);
    }
    Ok(pixmap)
}

/// What one subject makes of this plate, without rasterising a pixel.
///
/// Everything §12.3 asks about — the zone cap and the population it is over,
/// the nucleus count against the canvas-area bound, the two `√` laws — plus
/// the numbers §7.7's own justifications are stated in.
#[derive(Debug, Clone, PartialEq)]
pub struct Census {
    /// Zones after §12.3's cap.
    pub zones: usize,
    /// Zones the merge produced before it — the population the cap is over.
    pub zone_candidates: usize,
    /// Did the cap bind? This is what `exeviz:caps` reports.
    pub zones_capped: bool,
    /// Levels the column was resampled into.
    pub levels: usize,
    /// Bands the change-point segmentation produced.
    pub bands: usize,
    /// Spheres in the wall — bulges, buds and islands.
    pub bulges: usize,
    /// Nuclei that survived the throw.
    pub nuclei: usize,
    /// Grid cells the throw offered them at — §12.3's canvas-area bound.
    pub nucleus_candidates: usize,
    /// Fractures, from `1.7·√relocations`.
    pub fractures: usize,
    /// Veins, from `0.26·√strings`.
    pub veins: usize,
    /// Fraction of the frame that is host rock rather than cavity — §7.7's
    /// "the wall mostly sits *outside* the frame".
    pub host_fraction: f64,
    /// The largest zone's share of the radius at `bytes^0.62`.
    pub thickest_share: f64,
    /// …and at `bytes^1`, which is §7.7's "linear thickness gives 70% of the
    /// radius to `.text`".
    pub thickest_share_linear: f64,
}

/// Describe what this plate would deposit for a subject.
///
/// # Errors
/// As [`Plate::render`].
pub fn describe(features: &Features, opts: &RenderOpts) -> Result<Census, RenderError> {
    let deposit = deposit_of(features, opts, Slab::Section)?;
    let shares = column::depth_shares(deposit.column.zones(), column::THICKNESS_EXPONENT);
    let linear = column::depth_shares(deposit.column.zones(), 1.0);
    Ok(Census {
        zones: deposit.column.zones().len(),
        zone_candidates: deposit.column.zone_candidates(),
        zones_capped: deposit.column.zones_capped(),
        levels: deposit.column.levels().len(),
        bands: deposit.column.bands().len(),
        bulges: deposit.cavity.bulges().len(),
        nuclei: deposit.grains.seeds().len(),
        nucleus_candidates: deposit.grains.candidates(),
        fractures: fracture_count(features.container.relocs.total),
        veins: vein_count(features.container.strings.total_count),
        host_fraction: host_fraction(&deposit.cavity, deposit.sample_size, DEPTH_PROBE),
        thickest_share: shares.iter().copied().fold(0.0, f64::max),
        thickest_share_linear: linear.iter().copied().fold(0.0, f64::max),
    })
}

/// The fraction of a `probe × probe` grid over the frame that is host rock.
///
/// §7.7's composition claim in one number: "Reach is set so the wall mostly
/// sits *outside* the frame". Public because
/// `the_wall_mostly_sits_outside_the_frame` measures it at the shipped reach
/// and again at [`cavity::AMOEBA_REACH`].
#[must_use]
pub fn host_fraction(cavity: &Cavity, size: f64, probe: usize) -> f64 {
    let mut host = 0_usize;
    let mut total = 0_usize;
    for py in 0..probe {
        for px in 0..probe {
            #[allow(clippy::cast_precision_loss)]
            let x = (px as f64 + 0.5) / probe as f64 * size;
            #[allow(clippy::cast_precision_loss)]
            let y = (py as f64 + 0.5) / probe as f64 * size;
            total += 1;
            if cavity.depth(x, y).dist <= 0.0 {
                host += 1;
            }
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let fraction = host as f64 / total.max(1) as f64;
    fraction
}
