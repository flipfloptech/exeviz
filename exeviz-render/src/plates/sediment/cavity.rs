//! The cavity — design §7.7 stage 1: a botryoidal wall, and the depth field
//! grown inward from it.
//!
//! > The wall is a **union of overlapping spheres**, which is how a botryoidal
//! > surface is actually built, so depth is analytic:
//! > `d(p) = min_j(|p − c_j| − r_j)`. The level sets of that field do what
//! > agate bands do without being told to — hug each bulge near the wall,
//! > round out inward, cusp where two growth fronts collide, and close into
//! > **eyes** around any bulge standing proud. None of it is drawn; it is what
//! > a distance field *is*.
//!
//! Two things about that are worth stating in code rather than in prose,
//! because both are load-bearing and neither is obvious from the picture:
//!
//! * **The bands are level sets, so they cannot self-intersect, cannot cross,
//!   and cannot vary in count.** A drawn band system has to be told all three;
//!   this one gets them from the definition of a distance field.
//! * **The warp is applied to the sample coordinate, not to the field.**
//!   Warping the field afterwards blurs it by the warp's own gradient and
//!   every band goes soft; warping the *input* moves a sharp edge to a
//!   different place and leaves it exactly as sharp. §7.7 states this and it
//!   is the reason [`Cavity::depth`] takes raw canvas coordinates.

use exeviz_core::features::Features;

use crate::field::noise::{Noise, Warp};
use crate::seed::LayerNoise;

/// §7.7's bulge-count base: `9 + (section_count mod 13)`.
pub const BULGE_BASE: usize = 9;

/// §7.7's bulge-count modulus.
pub const BULGE_MODULUS: usize = 13;

/// Fewest bulges any subject gets, and the only end of §7.7's `(10–26)` range
/// the formula can reach — see [`bulge_count`] for the correction this PR made
/// to that parenthesis.
pub const BULGE_FLOOR: usize = 10;

/// Most bulges §7.7 permits. Unreachable by `9 + (n mod 13)`; kept because
/// §7.7 states it and because a future bulge driver must not silently exceed
/// it.
pub const BULGE_CEIL: usize = 26;

/// Second-generation buds per perimeter bulge, fewest and most (§7.7: "each
/// perimeter bulge carries 2–4 second-generation buds so the wall is bumpy at
/// two scales").
pub const BUDS_MIN: usize = 2;

/// Most buds a perimeter bulge carries.
pub const BUDS_MAX: usize = 4;

/// Most islands — fragments of country rock standing inside the cavity, and
/// the thing that produces the eyes (§7.7: "0–3 **islands**").
pub const ISLANDS_MAX: usize = 3;

/// Displacement amplitude of the domain warp's longest octave, in pixels at
/// the 2048² reference canvas (§7.7: "a three-octave **domain warp** (≈46, 14,
/// 4 px at the reference canvas)").
pub const WARP_AMPLITUDE_PX: f64 = 46.0;

/// Wavelength of the domain warp's longest octave, in reference pixels.
pub const WARP_WAVELENGTH_PX: f64 = 270.0;

/// Frequency ratio between the warp's octaves.
///
/// 3.3 rather than 2, because §7.7 quotes the *amplitudes* — 46, 14, 4 px —
/// and `persistence = 1/lacunarity` (the ladder that gives every octave the
/// same displacement gradient, [`Warp`]) turns that ratio into this one:
/// 46, 13.94, 4.22.
pub const WARP_LACUNARITY: f64 = 3.3;

/// Octaves in the domain warp (§7.7: three).
pub const WARP_OCTAVES: u32 = 3;

/// How far a perimeter bulge's *surface* reaches toward the middle, as a
/// fraction of the canvas edge — the constant §7.7 records as a repair.
///
/// > Reach is set so the wall mostly sits *outside* the frame: the composition
/// > is a **crop of a larger slab**, not a floating nodule — the first ten
/// > iterations rendered an amoeba on grey speckle, where the silhouette was
/// > the most contrasty and least interesting thing in the frame.
///
/// The frame's half-diagonal is 0.707 of the edge, so a surface at 0.68–0.98
/// of the edge from the centre reaches inside the frame only near the corners.
/// What that buys is measured rather than asserted:
/// `the_wall_mostly_sits_outside_the_frame` reads the host-rock fraction at
/// these constants and again at [`AMOEBA_REACH`].
pub const REACH_MIN: f64 = 0.68;

/// The width of the reach draw, as a fraction of the canvas edge.
pub const REACH_SPAN: f64 = 0.30;

/// The reach the "amoeba on grey speckle" note describes — **a control, never
/// shipped**.
///
/// Half the shipped reach, which brings the whole wall inside the frame. It
/// exists so §7.7's justification is a number this suite re-measures rather
/// than a sentence it repeats (§11.8.1 rule 1).
pub const AMOEBA_REACH: f64 = 0.34;

/// One sphere of the botryoidal wall.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bulge {
    /// Centre x, in canvas pixels.
    pub cx: f64,
    /// Centre y, in canvas pixels.
    pub cy: f64,
    /// Radius, in canvas pixels.
    pub r: f64,
}

/// The depth field sampled at one point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Depth {
    /// Signed distance to the wall in canvas pixels; **negative inside the
    /// host rock**, positive inside the cavity.
    pub dist: f64,
    /// x of the unit vector the crystals grow along — radial from the nearest
    /// bulge.
    pub nx: f64,
    /// y of that vector.
    pub ny: f64,
}

/// The wall, and the field grown inward from it (§7.7 stage 1).
#[derive(Debug, Clone)]
pub struct Cavity {
    bulges: Vec<Bulge>,
    warp: Warp,
    noise: Noise,
    centre: f64,
}

/// Draws per bulge, so one bulge's identity is a contiguous run of indices and
/// adding a bulge never re-rolls another (§6.3).
const DRAWS_PER_BULGE: u64 = 8;

/// Where the buds' indices start, past any possible perimeter run.
const BUD_INDEX_BASE: u64 = 1 << 20;

/// Where the islands' indices start.
const ISLAND_INDEX_BASE: u64 = 1 << 40;

impl Cavity {
    /// Lay the wall out for one subject.
    ///
    /// `size` is the canvas edge **in the coordinates [`Cavity::depth`] will be
    /// asked in** — the supersampled grid, not the output pixmap — and `scale`
    /// is that edge over 2048, which is what turns §7.7's reference-canvas
    /// lengths into this render's pixels (§7.1).
    ///
    /// Everything the binary decides about the wall is here and is one number:
    /// `sections`, the count of sections carrying file bytes. Everything else
    /// is the fingerprint through `layout`, which is identity rather than
    /// drawing.
    #[must_use]
    pub fn build(
        features: &Features,
        size: f64,
        scale: f64,
        layout: LayerNoise,
        warp: Noise,
    ) -> Self {
        let sections = features
            .container
            .sections
            .iter()
            .filter(|section| section.file_size > 0)
            .count();
        Cavity::with_reach(sections, size, scale, layout, warp, REACH_MIN)
    }

    /// The wall at an arbitrary reach — the control surface, and the reason
    /// [`AMOEBA_REACH`] is public. [`Plate::render`](crate::Plate::render) is
    /// always [`REACH_MIN`].
    #[must_use]
    pub fn with_reach(
        sections: usize,
        size: f64,
        scale: f64,
        layout: LayerNoise,
        warp: Noise,
        reach_min: f64,
    ) -> Self {
        let centre = size * 0.5;
        let lobes = bulge_count(sections);
        let ring = size * 0.90;

        let mut bulges = Vec::with_capacity(lobes * (BUDS_MAX + 1) + ISLANDS_MAX);
        let phase = layout.unit(0) * core::f64::consts::TAU;
        for index in 0..lobes {
            let key = 1 + (index as u64) * DRAWS_PER_BULGE;
            #[allow(clippy::cast_precision_loss)]
            let spoke = core::f64::consts::TAU / (lobes as f64);
            #[allow(clippy::cast_precision_loss)]
            let base = spoke * (index as f64);
            let angle = base + phase + 0.16 * layout.signed(key) * spoke;
            let reach = size * (reach_min + REACH_SPAN * layout.unit(key + 1));
            let radius = ring * (0.42 + 0.30 * layout.unit(key + 2));
            let distance = reach + radius;
            let cx = centre + distance * libm::cos(angle);
            let cy = centre + distance * libm::sin(angle);
            bulges.push(Bulge { cx, cy, r: radius });

            // A botryoidal surface is bumpy at every scale it is looked at, so
            // each bulge carries a second generation riding on its inner face.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let buds =
                BUDS_MIN + (layout.unit(key + 3) * ((BUDS_MAX - BUDS_MIN + 1) as f64)) as usize;
            for bud in 0..buds.min(BUDS_MAX) {
                let bud_key = BUD_INDEX_BASE + ((index * BUDS_MAX + bud) as u64) * DRAWS_PER_BULGE;
                let swing = angle + core::f64::consts::PI + 1.70 * layout.signed(bud_key) * spoke;
                let bud_r = radius * (0.16 + 0.26 * layout.unit(bud_key + 1));
                let bud_d = radius - bud_r * (0.30 + 0.55 * layout.unit(bud_key + 2));
                bulges.push(Bulge {
                    cx: cx + bud_d * libm::cos(swing),
                    cy: cy + bud_d * libm::sin(swing),
                    r: bud_r,
                });
            }
        }

        // Included fragments: isolated spheres standing inside the cavity,
        // each of which the level sets wrap into an eye. This is the whole of
        // §7.7's "they are what produce the eyes" — an eye is not drawn, it is
        // what a distance field does around an island.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let islands = (layout.unit(2) * ((ISLANDS_MAX + 1) as f64)) as usize;
        for index in 0..islands.min(ISLANDS_MAX) {
            let key = ISLAND_INDEX_BASE + (index as u64) * DRAWS_PER_BULGE;
            let angle = layout.unit(key) * core::f64::consts::TAU;
            let radial = size * (0.08 + 0.26 * layout.unit(key + 1));
            bulges.push(Bulge {
                cx: centre + radial * libm::cos(angle),
                cy: centre + radial * libm::sin(angle),
                r: size * (0.008 + 0.038 * layout.unit(key + 2)),
            });
        }

        Cavity {
            bulges,
            warp: Cavity::warp_ladder(scale),
            noise: warp,
            centre,
        }
    }

    /// **§11.11.5's ground wall**: the same composition at a bulge count the
    /// binary did not choose.
    ///
    /// One number reaches this stage from `Features` — the section count — so
    /// suppressing it means fixing the count, and [`BULGE_FLOOR`] is the fixed
    /// rule the plate applies identically to every input. Everything else is
    /// unchanged, because everything else is either the fingerprint (identity,
    /// which every plate's ground keeps) or §7.7's own **Authored** list: "the
    /// full-bleed slab crop and the wall's position mostly off-frame".
    #[must_use]
    pub fn blank(size: f64, scale: f64, layout: LayerNoise, warp: Noise) -> Self {
        Cavity::with_reach(0, size, scale, layout, warp, REACH_MIN)
    }

    /// **The ground this plate does not use**, kept because rejecting it was a
    /// measurement rather than a preference.
    ///
    /// No cavity at all: a slab of the country rock the finished section
    /// frames its cavity with, cut before the cavity existed. It is the
    /// physically prior object and it is a *worse* control, because §7.7's own
    /// Authored list makes the crop and the wall's position house style rather
    /// than the binary's — and because the measurement says so:
    /// `the_ground_is_the_cavity_rather_than_the_country_rock` reads this one
    /// against the freeze at **0 of 4** rows and the shipped ground at 4 of 4.
    /// A fine-grained aggregate at 3 output pixels per grain is the noisiest
    /// thing this plate can draw, so a freeze against it could never notice
    /// the drawing disappearing.
    #[must_use]
    pub fn country_rock(size: f64, scale: f64, warp: Noise) -> Self {
        Cavity {
            bulges: Vec::new(),
            warp: Cavity::warp_ladder(scale),
            noise: warp,
            centre: size * 0.5,
        }
    }

    /// §7.7's three-octave warp ladder at this render's scale.
    fn warp_ladder(scale: f64) -> Warp {
        Warp {
            amplitude: WARP_AMPLITUDE_PX * scale,
            frequency: 1.0 / (WARP_WAVELENGTH_PX * scale),
            lacunarity: WARP_LACUNARITY,
            persistence: 1.0 / WARP_LACUNARITY,
            octaves: WARP_OCTAVES,
        }
    }

    /// The spheres the wall is a union of.
    #[must_use]
    pub fn bulges(&self) -> &[Bulge] {
        &self.bulges
    }

    /// The warp ladder, for the sweep and the tests.
    #[must_use]
    pub fn warp(&self) -> Warp {
        self.warp
    }

    /// The warped sample point for a canvas position (§7.7: the warp is
    /// applied to the *sample coordinate*).
    #[must_use]
    pub fn warped(&self, x: f64, y: f64) -> (f64, f64) {
        self.warp.displace(self.noise, x, y)
    }

    /// `d(p) = min_j(|p − c_j| − r_j)`, and the growth direction with it.
    ///
    /// The loop is the plate's hot path — 16.7 M samples × up to 108 spheres
    /// at 2048² — so the comparison is done on **squared** distances and the
    /// square root is taken only when a sphere actually improves the running
    /// minimum: `|p − c| − r < best` is `|p − c|² < (best + r)²` whenever
    /// `best + r > 0`, and impossible otherwise, since `|p − c|` cannot be
    /// negative. Exact over the reals.
    ///
    /// **In floating point the safeguard is the margin, not the arithmetic**,
    /// and an earlier version of this comment got that wrong. The two forms
    /// are not interchangeable: a comparison that flips picks a *different
    /// sphere*, so `nx`/`ny` move by O(1) rather than by an ulp, and the two
    /// disagree outright on a NaN coordinate (`d < best` is false for every
    /// `d`, while `quadrance >= bound * bound` is also false, so the pruned
    /// form takes the branch the naive one skips). What makes the rewrite safe
    /// is that the two predicates are never close to their boundary at any
    /// point this plate samples: `the_squared_prune_is_the_naive_minimum`
    /// holds the two forms bit-identical over a grid **and reports the
    /// tightest relative margin between `|p − c|²` and `(best + r)²` it
    /// found** — measured **6.129e−6 over 266,240 predicate evaluations**,
    /// against an `f64::EPSILON` of 2.220e−16. A subject that closed that
    /// margin would be one with two spheres at exactly equal warped distance,
    /// and the test is what notices: inserting a duplicate sphere beside its
    /// original drives the margin to **0.000e0** and fails that assertion
    /// while the bit-equality assertions still pass.
    #[must_use]
    pub fn depth(&self, x: f64, y: f64) -> Depth {
        let (wx, wy) = self.warped(x, y);
        if self.bulges.is_empty() {
            // The ground (see `country_rock`): every point is host rock, and
            // the fabric is regional — radial from the frame centre, which is
            // a fixed rule and not a datum.
            let (dx, dy) = (wx - self.centre, wy - self.centre);
            let len = (dx * dx + dy * dy).sqrt();
            let inv = if len > 1e-6 { 1.0 / len } else { 0.0 };
            return Depth {
                dist: -1.0,
                nx: dx * inv,
                ny: dy * inv,
            };
        }
        let mut best = f64::MAX;
        let mut nx = 0.0;
        let mut ny = 0.0;
        for bulge in &self.bulges {
            let dx = wx - bulge.cx;
            let dy = wy - bulge.cy;
            let quadrance = dx * dx + dy * dy;
            let bound = best + bulge.r;
            if bound <= 0.0 || quadrance >= bound * bound {
                continue;
            }
            let len = quadrance.sqrt();
            best = len - bulge.r;
            let inv = if len > 1e-6 { 1.0 / len } else { 0.0 };
            nx = dx * inv;
            ny = dy * inv;
        }
        Depth { dist: best, nx, ny }
    }

    /// The same minimum, written the obvious way — the control
    /// [`Cavity::depth`]'s prune is measured against.
    #[must_use]
    pub fn depth_unpruned(&self, x: f64, y: f64) -> Depth {
        let (wx, wy) = self.warped(x, y);
        if self.bulges.is_empty() {
            return self.depth(x, y);
        }
        let mut best = f64::MAX;
        let mut nx = 0.0;
        let mut ny = 0.0;
        for bulge in &self.bulges {
            let dx = wx - bulge.cx;
            let dy = wy - bulge.cy;
            let len = (dx * dx + dy * dy).sqrt();
            let distance = len - bulge.r;
            if distance < best {
                best = distance;
                let inv = if len > 1e-6 { 1.0 / len } else { 0.0 };
                nx = dx * inv;
                ny = dy * inv;
            }
        }
        Depth { dist: best, nx, ny }
    }
}

/// §7.7's bulge count: `9 + (section_count mod 13)`, floored at
/// [`BULGE_FLOOR`].
///
/// **One of the places §7.7 and `archive/proto-sediment` disagree about
/// arithmetic**, and §7.7 wins: the prototype added a `0..6` draw off the
/// layout seed, which is where its `(10–26)` range came from. Under §7.7's
/// formula alone the reachable range is **10–21**, and the parenthesis in
/// §7.7 is corrected to say so in this PR.
#[must_use]
pub fn bulge_count(sections: usize) -> usize {
    (BULGE_BASE + (sections % BULGE_MODULUS)).clamp(BULGE_FLOOR, BULGE_CEIL)
}

/// The warp's three amplitudes at the reference canvas, longest wavelength
/// first — §7.7's "≈46, 14, 4 px", as the ladder actually produces them.
#[must_use]
pub fn reference_warp_amplitudes() -> Vec<f64> {
    Cavity::warp_ladder(1.0).amplitudes()
}

/// The warp's three wavelengths at the reference canvas, in pixels.
#[must_use]
pub fn reference_warp_wavelengths() -> Vec<f64> {
    Cavity::warp_ladder(1.0)
        .frequencies()
        .into_iter()
        .map(|frequency| 1.0 / frequency)
        .collect()
}
