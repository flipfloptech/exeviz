//! §7.8's projection: **one coordinate system, four stages, and every mark
//! passes through all four.**
//!
//! That sentence is the whole reason the plate is internally consistent. A
//! star, a thunk circle, a stipple dot, a constellation edge and a limb tick
//! are all a *file offset* put through the same pipeline, so a figure sits on
//! the nebulosity its own bytes made and the limb's graduation is the same
//! ruler the stars are placed against.
//!
//! | stage | what | where |
//! |---|---|---|
//! | 1 | the **weighted offset axis** — a byte of code is worth 1.0 of sky, a byte of table, string or padding 0.34 | [`Axis`], this module |
//! | 2 | the **Hilbert fold**, order 12 (4096² lattice) | [`field::hilbert`](crate::field::hilbert) |
//! | 3 | the **warp** — value noise displacing the square, folded at the boundary | [`Noise::warp`] + [`fold_unit`] |
//! | 4 | **Shirley–Chiu** concentric square→disc, area-preserving and seamless | [`to_disc`], this module |
//!
//! Two of the four are foundation and two are the plate's, and the split is
//! §7.2.6's: stages 2 and 3 are numerics three plates share, stages 1 and 4
//! are compositional decisions this one made. The 0.34 is art — it decides how
//! much of the sky a relocation table earns — and §11.9 prices a shared
//! constant at 132 goldens against a plate's 11.

use exeviz_core::features::{ByteClass, ClassRun};

use crate::field::hilbert;
use crate::field::noise::{fold_unit, Curl, Noise};

/// Hilbert order of the fold (§7.8 stage 2): a 4096² lattice.
///
/// Output-defining. At 2048² the disc holds ≈1.7 M pixels and the lattice
/// 16.7 M cells, so a cell is comfortably sub-pixel and the fold never reads
/// as a grid; at order 11 it would be 4.2 M cells against 1.7 M pixels and the
/// lattice would start to show through the stipple.
pub(super) const FOLD_ORDER: u32 = 12;

/// Lattice side, `2^FOLD_ORDER`.
///
/// **Derived rather than written**, and the difference is not cosmetic: with
/// the two spelled independently, changing [`FOLD_ORDER`] alone left every
/// mark still divided by 4,096 and crammed the whole sky into one corner of
/// the square while every geometric relationship between marks stayed exactly
/// right — which is to say, invisible to the tests that check those
/// relationships. Found by mutating the order and watching nothing fail.
pub(super) const FOLD_SIDE: u64 = 1 << FOLD_ORDER;

/// Weight of one byte of **code** on the offset axis (§7.8 stage 1).
pub(super) const WEIGHT_CODE: f64 = 1.0;

/// Weight of one byte of table, string or padding (§7.8 stage 1).
///
/// > Without it `bat` gives half its sky to relocation tables and `kernel32` a
/// > quarter of it to `.rsrc`.
///
/// The map stays monotone in offset — "position from address" holds exactly —
/// and the weight only decides how much of the plate each kind of byte earns.
pub(super) const WEIGHT_OTHER: f64 = 0.34;

/// Is this byte class "code" for the purpose of stage 1's weighting?
///
/// The three executable classes of §3.6: bytes a function claimed, executable
/// bytes no function claimed, and PLT/IAT stub bytes. Everything else —
/// headers, relocations, symbol tables, strings, high-entropy blobs, padding,
/// data, overlay — is table, string or padding.
pub(super) fn is_code_class(class: ByteClass) -> bool {
    matches!(
        class,
        ByteClass::Code | ByteClass::CodeUnclaimed | ByteClass::ImportStub
    )
}

/// §7.8 stage 1: file offsets re-measured so a byte of code is worth 1.0 of
/// sky and a byte of table, string or padding 0.34.
///
/// Stored as the breakpoints of a monotone piecewise-linear map, one segment
/// per class run: `edges[i]` is the file offset where run `i` starts and
/// `axis[i]` its axis position, with the last entry closing the interval at
/// `(file_size, 1.0)`. Linear inside a run because a run is one weight
/// throughout, so the map is exact rather than approximated.
///
/// Both directions are needed and both are here: a mark knows its offset and
/// asks for its place ([`Axis::at`]), while the limb's graduation and the
/// entropy comb know their place and ask what is under it
/// ([`Axis::offset_of`]) — 256 ticks and 512 teeth "so the pitch is even on
/// every binary".
#[derive(Debug, Clone)]
pub(super) struct Axis {
    edges: Vec<u64>,
    axis: Vec<f64>,
    /// Was segment `i` weighted as code? Kept rather than recovered from the
    /// segment's slope: the two are the same answer today and a recovered one
    /// would start lying the day a third weight is added.
    code: Vec<bool>,
    file_size: u64,
}

impl Axis {
    /// Build the axis from the class map's runs (§3.6) and the file size.
    ///
    /// Degenerate inputs answer rather than diagnose, because a hand-edited
    /// sidecar reaches here: an empty run list, a run list that does not cover
    /// the file, and a zero-length file all produce the identity axis over
    /// `[0, max(file_size, 1))`, which is monotone and total like any other.
    pub(super) fn build(runs: &[ClassRun], file_size: u64) -> Self {
        let file_size = file_size.max(1);
        let mut edges = Vec::with_capacity(runs.len() + 2);
        let mut code = Vec::with_capacity(runs.len() + 1);
        let mut offset = 0_u64;
        for run in runs {
            if offset >= file_size {
                break;
            }
            let len = u64::from(run.len).min(file_size - offset);
            if len == 0 {
                continue;
            }
            edges.push(offset);
            code.push(is_code_class(run.class));
            offset += len;
        }
        if offset < file_size {
            // The uncovered tail — a truncated class map, or no map at all.
            edges.push(offset);
            code.push(false);
        }
        edges.push(file_size);

        // Cumulative weight, then normalised. `total` is positive because
        // every weight is and there is at least one segment.
        let mut cumulative = Vec::with_capacity(edges.len());
        let mut total = 0.0_f64;
        cumulative.push(0.0);
        for (index, is_code) in code.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let span = (edges[index + 1] - edges[index]) as f64;
            total += if *is_code { WEIGHT_CODE } else { WEIGHT_OTHER } * span;
            cumulative.push(total);
        }
        let scale = if total > 0.0 { 1.0 / total } else { 0.0 };
        let axis: Vec<f64> = cumulative.iter().map(|value| value * scale).collect();

        Axis {
            edges,
            axis,
            code,
            file_size,
        }
    }

    /// The file size the axis was built against.
    pub(super) fn file_size(&self) -> u64 {
        self.file_size
    }

    /// Stage 1 forward: file offset → axis position in `[0, 1]`.
    pub(super) fn at(&self, offset: u64) -> f64 {
        let offset = offset.min(self.file_size);
        // The last edge is `file_size`, so this lands in `1..edges.len()`
        // for every offset above the first edge.
        let index = self
            .edges
            .partition_point(|edge| *edge <= offset)
            .clamp(1, self.edges.len() - 1)
            - 1;
        let (lo, hi) = (self.edges[index], self.edges[index + 1]);
        let (a, b) = (self.axis[index], self.axis[index + 1]);
        if hi <= lo {
            return a;
        }
        #[allow(clippy::cast_precision_loss)]
        let fraction = (offset - lo) as f64 / (hi - lo) as f64;
        (a + (b - a) * fraction).clamp(0.0, 1.0)
    }

    /// Stage 1 inverse: axis position → the file offset under it.
    pub(super) fn offset_of(&self, t: f64) -> u64 {
        let t = if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let index = self
            .axis
            .partition_point(|value| *value <= t)
            .clamp(1, self.axis.len() - 1)
            - 1;
        let (a, b) = (self.axis[index], self.axis[index + 1]);
        let (lo, hi) = (self.edges[index], self.edges[index + 1]);
        if b <= a {
            return lo;
        }
        let fraction = ((t - a) / (b - a)).clamp(0.0, 1.0);
        #[allow(clippy::cast_precision_loss)]
        let span = (hi - lo) as f64;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let step = (fraction * span) as u64;
        (lo + step).min(self.file_size.saturating_sub(1))
    }

    /// How much of the sky the code classes earned, as a fraction.
    ///
    /// The number stage 1 exists to move, so [`super::describe`] reports it and
    /// the plate's tests assert on it rather than on the constant.
    pub(super) fn code_share(&self) -> f64 {
        self.code
            .iter()
            .enumerate()
            .filter(|(_, is_code)| **is_code)
            .map(|(index, _)| self.axis[index + 1] - self.axis[index])
            .sum()
    }
}

/// Stages 2–4: an axis position and a sub-cell offset → a point on the unit
/// disc.
#[derive(Debug, Clone, Copy)]
pub(super) struct Projection {
    noise: Noise,
    warp: Curl,
}

impl Projection {
    /// The projection for one render's `"warp"` layer (§6.1).
    pub(super) fn new(noise: Noise, warp: Curl) -> Self {
        Projection { noise, warp }
    }

    /// Stages 2 and 4 **without** stage 3 — the unwarped placement.
    ///
    /// Not a code path the plate draws through: it exists so the warp can be
    /// measured against its own absence, which is the only way to assert that
    /// stage 3 is applied to the *placement* rather than to the density sample
    /// (§7.8's own rejected variant, and the defect review F1 found shipping
    /// with no guard at all).
    #[cfg(test)]
    pub(super) fn place_unwarped(t: f64, jitter: (f64, f64)) -> (f64, f64) {
        let (u, v) = Projection::fold(t, jitter);
        to_disc(u, v)
    }

    /// Stage 2 alone: axis position → unit square, before the warp.
    ///
    /// `jitter` places the mark inside its lattice cell; at order 12 a cell is
    /// 1/4096 of the square, which is under a pixel at every canvas size the
    /// plate renders, so the jitter is what turns a lattice into a scatter
    /// rather than what decides where anything is.
    pub(super) fn fold(t: f64, jitter: (f64, f64)) -> (f64, f64) {
        let t = if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let cells = FOLD_SIDE * FOLD_SIDE;
        #[allow(clippy::cast_precision_loss)]
        let scaled = t * (cells as f64);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let index = (scaled as u64).min(cells - 1);
        let (x, y) = hilbert::d2xy(FOLD_ORDER, index);
        #[allow(clippy::cast_precision_loss)]
        let side = FOLD_SIDE as f64;
        (
            (f64::from(x) + jitter.0.clamp(0.0, 1.0)) / side,
            (f64::from(y) + jitter.1.clamp(0.0, 1.0)) / side,
        )
    }

    /// Stage 3: displace the square by the warp and fold what leaves it back
    /// in (§7.8).
    pub(super) fn warp_point(&self, u: f64, v: f64) -> (f64, f64) {
        let (wx, wy) = self.warp.advect(self.noise, u, v);
        (fold_unit(wx), fold_unit(wy))
    }

    /// Stage 3 **before** the boundary fold, and the noise it runs on.
    ///
    /// The fold is a deliberate reflection that reverses orientation, so a
    /// `det J` measured through it would report the plate's own rim as a
    /// defect. What must not fold is the *displacement*, and this is what the
    /// folding test measures.
    #[cfg(test)]
    pub(super) fn unfolded(&self, u: f64, v: f64) -> (f64, f64) {
        self.warp.advect(self.noise, u, v)
    }

    /// All four stages: axis position → a point on the unit disc, `x² + y² ≤ 1`.
    pub(super) fn place(&self, t: f64, jitter: (f64, f64)) -> (f64, f64) {
        let (u, v) = Projection::fold(t, jitter);
        let (u, v) = self.warp_point(u, v);
        to_disc(u, v)
    }
}

/// Stage 4: Shirley–Chiu concentric square→disc, area-preserving and seamless.
///
/// Takes `(u, v)` in `[0, 1]²` and returns a point in the unit disc. The
/// concentric form rather than the polar one (`r = √u`, `θ = 2πv`), and the
/// difference is not subtle: the polar map is area-preserving too but it
/// *shears* — a small square near the edge of the domain comes out as a long
/// thin wedge, so a compact patch of the Hilbert fold, which is the whole
/// reason a constellation looks like a figure, would be smeared into an arc.
/// The concentric map keeps neighbourhoods roughly round everywhere.
pub(super) fn to_disc(u: f64, v: f64) -> (f64, f64) {
    let a = 2.0 * u.clamp(0.0, 1.0) - 1.0;
    let b = 2.0 * v.clamp(0.0, 1.0) - 1.0;
    if a == 0.0 && b == 0.0 {
        return (0.0, 0.0);
    }
    let quarter = core::f64::consts::FRAC_PI_4;
    let (radius, phi) = if a * a > b * b {
        (a, quarter * (b / a))
    } else {
        (b, 2.0 * quarter - quarter * (a / b))
    };
    (radius * libm::cos(phi), radius * libm::sin(phi))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runs(spec: &[(ByteClass, u32)]) -> Vec<ClassRun> {
        spec.iter()
            .map(|(class, len)| ClassRun {
                len: *len,
                class: *class,
            })
            .collect()
    }

    /// Stage 1's promise, and the one §7.8 states twice: **the map stays
    /// monotone in offset**, so "position from address" holds exactly.
    ///
    /// Mutation: halving the normalising scale (`0.5 / total`) fails with
    /// `left: 4602678819172646912, right: 4607182418800017408` — 0.5 against
    /// 1.0 at the file's last byte, i.e. an axis that is monotone and spends
    /// half its range, which is the half of this test's name the monotonicity
    /// loop does not cover.
    ///
    /// The mutation that does *not* fire is worth recording: sorting the runs
    /// by class before accumulating — the obvious "group the code together"
    /// instinct — leaves this test green, because the edges are accumulated in
    /// whatever order the runs arrive and stay monotone either way. What it
    /// breaks is the *weighting's* attribution, which
    /// `a_byte_of_code_is_worth_three_bytes_of_table` catches.
    #[test]
    fn the_offset_axis_is_monotone_and_spends_its_whole_range() {
        let axis = Axis::build(
            &runs(&[
                (ByteClass::Header, 64),
                (ByteClass::Code, 512),
                (ByteClass::Relocation, 2_048),
                (ByteClass::AsciiString, 256),
                (ByteClass::CodeUnclaimed, 128),
                (ByteClass::ZeroRun, 992),
            ]),
            4_000,
        );
        assert_eq!(axis.at(0).to_bits(), 0.0_f64.to_bits());
        assert!(
            axis.at(4_000).to_bits() == 1.0_f64.to_bits(),
            "the axis spends {} of its range, not all of it",
            axis.at(4_000)
        );
        let mut previous = -1.0;
        for offset in 0..=4_000 {
            let t = axis.at(offset);
            assert!(t >= previous, "offset {offset}: {t} < {previous}");
            assert!((0.0..=1.0).contains(&t));
            previous = t;
        }
    }

    /// Stage 1's *point*: code earns more sky per byte than a table does, in
    /// exactly the documented ratio.
    ///
    /// Mutation: making [`is_code_class`] return `false` — the un-weighted
    /// axis §7.8 rejects — fails the ratio assertion with
    /// `1.0000, wanted 2.9412`.
    ///
    /// Note which mutation is *not* used: changing `WEIGHT_OTHER` itself
    /// leaves this test green, because both sides of the comparison are
    /// written against the constants. That is deliberate — this test defends
    /// the *axis*, and the constants are pinned against §7.8's literals in
    /// `every_number_the_design_states_is_the_number_the_code_uses`. An
    /// assertion that compared a measurement to the constant it was computed
    /// from would be the nearly-vacuous kind §11.8.1 rule 1 is about, and this
    /// pair is how the two halves are kept apart.
    #[test]
    fn a_byte_of_code_is_worth_three_bytes_of_table() {
        // Equal halves: 1024 bytes of code, 1024 of relocation.
        let axis = Axis::build(
            &runs(&[(ByteClass::Code, 1_024), (ByteClass::Relocation, 1_024)]),
            2_048,
        );
        let code_span = axis.at(1_024) - axis.at(0);
        let table_span = axis.at(2_048) - axis.at(1_024);
        let ratio = code_span / table_span;
        assert!(
            (ratio - WEIGHT_CODE / WEIGHT_OTHER).abs() < 1e-9,
            "{ratio:.4}, wanted {:.4}",
            WEIGHT_CODE / WEIGHT_OTHER
        );
        // Half the bytes, three quarters of the sky.
        let share = axis.code_share();
        assert!(
            (share - 1.0 / (1.0 + WEIGHT_OTHER)).abs() < 1e-9,
            "code share {share:.4}"
        );
    }

    /// The inverse is the inverse, over the whole reachable range rather than
    /// at the three points a fixture lands on.
    ///
    /// Mutation: dropping the `- 1` from `offset_of`'s `partition_point`
    /// fails with `t=0.000000: offset 64 maps back to 0.000781, off by 21.76
    /// weighted bytes` — the search returns the segment *after* the one
    /// containing `t`.
    #[test]
    fn the_axis_inverts_itself_to_within_one_byte() {
        let axis = Axis::build(
            &runs(&[
                (ByteClass::Header, 64),
                (ByteClass::Code, 4_096),
                (ByteClass::Data, 1_024),
                (ByteClass::HighEntropy, 65_536),
                (ByteClass::PadRun, 3_280),
            ]),
            74_000,
        );
        // The slack is **one weighted byte**, not one byte: `offset_of`
        // truncates to a whole byte, and a byte of code is worth three times a
        // byte of table on this axis, so the coarsest step in the round trip is
        // the code weight over the total. Computing it rather than quoting it
        // is what keeps the tolerance honest when the weights move.
        let total = 64.0 * WEIGHT_OTHER
            + 4_096.0 * WEIGHT_CODE
            + 1_024.0 * WEIGHT_OTHER
            + 65_536.0 * WEIGHT_OTHER
            + 3_280.0 * WEIGHT_OTHER;
        let one_weighted_byte = WEIGHT_CODE / total;
        for step in 0..=2_000 {
            let t = f64::from(step) / 2_000.0;
            let offset = axis.offset_of(t);
            let back = axis.at(offset);
            assert!(
                (back - t).abs() <= 1.5 * one_weighted_byte,
                "t={t:.6}: offset {offset} maps back to {back:.6}, off by {:.2} weighted bytes",
                (back - t).abs() / one_weighted_byte
            );
        }
        // …and the round trip the other way, at every segment boundary.
        for offset in [0_u64, 64, 4_160, 5_184, 70_720, 73_999] {
            let back = axis.offset_of(axis.at(offset));
            assert!(
                back.abs_diff(offset) <= 1,
                "offset {offset} round-trips to {back}"
            );
        }
    }

    /// Hostile and degenerate sidecars produce an axis, not a panic (§9.6).
    #[test]
    fn a_degenerate_class_map_still_yields_a_total_axis() {
        for (spec, size) in [
            (Vec::new(), 0_u64),
            (Vec::new(), 4_096),
            (runs(&[(ByteClass::Code, 0)]), 16),
            // A run list that overshoots the file.
            (runs(&[(ByteClass::Data, 1_000_000)]), 32),
            // A run list that undershoots it.
            (runs(&[(ByteClass::Data, 8)]), 4_096),
        ] {
            let axis = Axis::build(&spec, size);
            assert_eq!(axis.at(0).to_bits(), 0.0_f64.to_bits());
            assert!((0.0..=1.0).contains(&axis.at(u64::MAX)));
            assert!(axis.offset_of(0.5) < axis.file_size().max(1));
            assert!(axis.offset_of(f64::NAN) < axis.file_size().max(1));
            assert!((0.0..=1.0).contains(&axis.code_share()));
        }
    }

    /// Stage 4 is area-preserving, which is what stops the sky's density from
    /// bunching at the rim, and it lands inside the disc for every corner of
    /// the square.
    ///
    /// Mutation: replacing the concentric map with the polar one
    /// (`r = √u, θ = 2πv`) leaves the disc and area tests passing and fails the
    /// **shear** test with `aspect 12.3, wanted under 3` — a small square near
    /// the domain's edge comes out as a long thin wedge, which is what would
    /// smear a constellation into an arc.
    #[test]
    fn the_square_maps_onto_the_disc_without_shearing_it() {
        // Everything lands in the unit disc, corners included.
        for step in 0..=64 {
            for other in 0..=64 {
                let (u, v) = (f64::from(step) / 64.0, f64::from(other) / 64.0);
                let (x, y) = to_disc(u, v);
                assert!(
                    x * x + y * y <= 1.0 + 1e-12,
                    "({u}, {v}) -> ({x}, {y}) escapes the disc"
                );
            }
        }
        assert_eq!(to_disc(0.5, 0.5), (0.0, 0.0));
        // Area preservation, by counting: a uniform grid on the square must
        // land with uniform density on the disc, so the fraction inside the
        // half-radius circle is a quarter.
        let mut inside = 0;
        let total = 400 * 400;
        for a in 0..400 {
            for b in 0..400 {
                let (x, y) = to_disc((f64::from(a) + 0.5) / 400.0, (f64::from(b) + 0.5) / 400.0);
                if x * x + y * y <= 0.25 {
                    inside += 1;
                }
            }
        }
        #[allow(clippy::cast_precision_loss)]
        let fraction = f64::from(inside) / f64::from(total);
        assert!(
            (fraction - 0.25).abs() < 0.005,
            "half-radius disc holds {fraction:.4} of the points, wanted 0.25"
        );

        // No shear: a small square near the edge of the domain stays roughly
        // round. The polar map fails this by a factor of fourteen.
        let corner = |u: f64, v: f64| to_disc(u, v);
        let (x0, y0) = corner(0.98, 0.50);
        let (x1, y1) = corner(0.99, 0.50);
        let (x2, y2) = corner(0.98, 0.51);
        let along = ((x1 - x0) * (x1 - x0) + (y1 - y0) * (y1 - y0)).sqrt();
        let across = ((x2 - x0) * (x2 - x0) + (y2 - y0) * (y2 - y0)).sqrt();
        let aspect = (along / across).max(across / along);
        assert!(aspect < 3.0, "aspect {aspect:.1}, wanted under 3");
    }

    /// Stage 2 preserves locality, which is the whole reason the
    /// constellations work: a compiler emits a translation unit contiguously,
    /// so a call-graph community must land as a compact patch of sky.
    ///
    /// Mutation: replacing the Hilbert index with a raster scan
    /// (`x = index % side, y = index / side`) fails with
    /// `a 1/4096 run spans 0.9980 of the square, wanted under 0.05` — a
    /// contiguous run of the file becomes a full-width stripe.
    #[test]
    fn the_fold_keeps_a_contiguous_run_compact() {
        let span = 1.0 / 4_096.0;
        let mut lo = (f64::MAX, f64::MAX);
        let mut hi = (f64::MIN, f64::MIN);
        for step in 0..=512 {
            let t = 0.37 + span * f64::from(step) / 512.0;
            let (u, v) = Projection::fold(t, (0.5, 0.5));
            lo = (lo.0.min(u), lo.1.min(v));
            hi = (hi.0.max(u), hi.1.max(v));
        }
        let extent = (hi.0 - lo.0).max(hi.1 - lo.1);
        assert!(
            extent < 0.05,
            "a 1/4096 run spans {extent:.4} of the square, wanted under 0.05"
        );
    }
}
