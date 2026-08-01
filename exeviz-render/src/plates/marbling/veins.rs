//! What the sheet's **geometry** measures — the plate's own instrument
//! (§11.8.1 rule 6, §11.3).
//!
//! > a **property test on the geometry rather than on the picture**
//!
//! Every statistic here is computed on the *drop-id field*
//! ([`resolve_ids`](super::resolve_ids)) rather than on a rendered pixmap, and
//! that is the point: an id field carries no colour, no antialiasing, no
//! grain and no supersampling, so nothing that "adds structure at the same
//! scale as the defect" can improve one of these numbers. §7.12's four quality
//! rules are all claims about this field, and this is what makes them
//! measurable at the shipped constants rather than quotable from the
//! prototype's report.
//!
//! # Why it is a module and not a test helper
//!
//! Three callers: the plate's own tests, `marbling_corpus`'s corpus sweep, and
//! `examples/marbling_sweep`. A statistic with three spellings is a statistic
//! with three answers — the argument [`crate::flatness`] makes for the
//! flatness pair, applied one level down.
//!
//! Nothing here is on a rendering path: [`Marbling::render`](super::Marbling)
//! resolves its own ids into a pixel buffer and never calls this module.

use exeviz_core::features::ByteClass;

use super::fluid::{Bath, NO_DROP};

/// Smallest pigment region, in grid pixels, that [`Veins::elongation`] will
/// take a shape from.
///
/// A region of three pixels has a covariance but not a shape. Measured on an
/// **undisturbed** throw at 256² — 2,036 round drops, no gesture at all — the
/// median ratio is **1.6138** over the 467 regions of 24 pixels or more and
/// **1.5733** over the 424 of 60 or more, so the statistic is stable to 2.5%
/// across that range of floors; no region reaches 200 pixels at all.
///
/// That an undisturbed throw reads 1.6 rather than 1.0 is the honest part: a
/// drop's *visible* region is its disc minus the discs thrown over it, and a
/// crescent is not round. The statistic is a comparison between sheets of the
/// same throw, and this is its zero.
pub const MIN_REGION: usize = 24;

/// The sheet's geometry, measured on one drop-id grid.
#[derive(Debug, Clone, PartialEq)]
pub struct Veins {
    /// Grid edge the field was resolved at.
    pub grid: usize,
    /// **The vein statistic**: the median over pigment regions of
    /// `√(λmax/λmin)` of the region's own coordinate covariance — 1.0 for a
    /// disc, large for a drawn-out vein.
    ///
    /// §7.12's third quality rule is a claim about this number: "at 0.15–0.34
    /// they stretch into the long parallel veins the whole form depends on",
    /// against "round lozenges floating in a ground — confetti".
    pub elongation: f64,
    /// How many distinct drops are visible at all.
    pub visible: usize,
    /// Regions large enough to have contributed to [`Veins::elongation`].
    pub shaped: usize,
    /// Fraction of the sheet no drop claimed — bare size.
    pub bare: f64,
    /// **The interleaving statistic**: the fraction of horizontally and
    /// vertically adjacent pixel pairs whose *dyes* differ.
    ///
    /// §7.12's first quality rule is a claim about this number: a territory
    /// map "starves the comb — with all the blue in one place, the nonpareil
    /// has nothing to comb *through* over most of the sheet".
    pub dye_edges: f64,
    /// Visible area share per dye slot, summing to `1 − bare`.
    pub dye_share: [f64; 6],
    /// Visible area share per byte class, summing to `1 − bare` less the
    /// flowers' petals, which have no class.
    ///
    /// §7.12's second quality rule is a claim about these: "shuffling the
    /// throw order restores every class to its byte share of the visible
    /// area".
    pub class_share: [f64; 13],
}

impl Veins {
    /// Measure a finished bath over a `grid × grid` sample of the sheet.
    ///
    /// The samples are pixel centres of a `grid`-square canvas, so this is
    /// exactly what a render of that size would resolve in its first pass.
    #[must_use]
    pub fn measure(bath: &Bath, grid: usize) -> Self {
        Veins::of_field(bath, grid, &super::resolve_ids(bath, grid))
    }

    /// Measure an id field already resolved — the form a caller that wants
    /// both the field and its statistics uses.
    #[must_use]
    pub fn of_field(bath: &Bath, grid: usize, ids: &[u32]) -> Self {
        let mut moments: Vec<[f64; 6]> = vec![[0.0; 6]; bath.drops()];
        let mut bare = 0_usize;
        let mut dye_share = [0.0_f64; 6];
        let mut class_share = [0.0_f64; 13];
        for (index, &id) in ids.iter().enumerate() {
            if id == NO_DROP {
                bare += 1;
                continue;
            }
            #[allow(clippy::cast_precision_loss)]
            let (x, y) = ((index % grid) as f64, (index / grid) as f64);
            let slot = &mut moments[id as usize];
            slot[0] += 1.0;
            slot[1] += x;
            slot[2] += y;
            slot[3] += x * x;
            slot[4] += y * y;
            slot[5] += x * y;
            if let Some(pigment) = bath.pigment(id) {
                dye_share[pigment.dye] += 1.0;
                if let Some(class) = pigment.class {
                    class_share[class.index()] += 1.0;
                }
            }
        }

        let mut ratios: Vec<f64> = moments
            .iter()
            .filter(|m| m[0] >= MIN_REGION as f64)
            .map(|m| axis_ratio(*m))
            .collect();
        ratios.sort_unstable_by(f64::total_cmp);
        let shaped = ratios.len();
        let elongation = if shaped == 0 {
            0.0
        } else if shaped % 2 == 1 {
            ratios[shaped / 2]
        } else {
            0.5 * (ratios[shaped / 2 - 1] + ratios[shaped / 2])
        };

        #[allow(clippy::cast_precision_loss)]
        let pixels = ids.len() as f64;
        for share in &mut dye_share {
            *share /= pixels;
        }
        for share in &mut class_share {
            *share /= pixels;
        }
        Veins {
            grid,
            elongation,
            visible: moments.iter().filter(|m| m[0] > 0.0).count(),
            shaped,
            #[allow(clippy::cast_precision_loss)]
            bare: bare as f64 / pixels,
            dye_edges: dye_edges(bath, grid, ids),
            dye_share,
            class_share,
        }
    }

    /// The visible share of one byte class — §7.12's second quality rule reads
    /// this against the class's share of the file's bytes.
    #[must_use]
    pub fn share_of(&self, class: ByteClass) -> f64 {
        self.class_share[class.index()]
    }
}

/// `√(λmax/λmin)` of a region's coordinate covariance: 1 for a disc, large for
/// a vein.
///
/// The eigenvalues of a 2×2 symmetric matrix in closed form, which is exact
/// arithmetic plus one `sqrt` — no iteration and no transcendental.
fn axis_ratio(moments: [f64; 6]) -> f64 {
    let n = moments[0];
    let (mx, my) = (moments[1] / n, moments[2] / n);
    let vxx = moments[3] / n - mx * mx;
    let vyy = moments[4] / n - my * my;
    let vxy = moments[5] / n - mx * my;
    let half = 0.5 * (vxx + vyy);
    let gap = (0.25 * (vxx - vyy) * (vxx - vyy) + vxy * vxy).sqrt();
    let major = half + gap;
    let minor = half - gap;
    // A region one pixel wide has a zero minor axis; a twelfth of a pixel²
    // is the smallest variance a discrete region can have and is what a
    // single-pixel-wide line reads, so it is the floor rather than an epsilon.
    let minor = minor.max(1.0 / 12.0);
    (major / minor).sqrt()
}

/// The fraction of adjacent pixel pairs whose dyes differ — how interleaved
/// the throw is.
fn dye_edges(bath: &Bath, grid: usize, ids: &[u32]) -> f64 {
    let dye_of = |id: u32| bath.pigment(id).map(|pigment| pigment.dye);
    let mut differ = 0_usize;
    let mut pairs = 0_usize;
    for y in 0..grid {
        for x in 0..grid {
            let here = dye_of(ids[y * grid + x]);
            if x + 1 < grid {
                pairs += 1;
                differ += usize::from(here != dye_of(ids[y * grid + x + 1]));
            }
            if y + 1 < grid {
                pairs += 1;
                differ += usize::from(here != dye_of(ids[(y + 1) * grid + x]));
            }
        }
    }
    if pairs == 0 {
        return 0.0;
    }
    #[allow(clippy::cast_precision_loss)]
    let fraction = differ as f64 / pairs as f64;
    fraction
}
