//! The planisphere coordinate system (design §7.16.1): **a file offset → a
//! point on the unit disc**, and back.
//!
//! Promoted out of `plates/orrery/project.rs` when the astrograph (§7.16)
//! became the second plate to place a mark in this sky. §7.2.6's rule is that
//! shared code moves to the foundation or it does not move, and here a second
//! *implementation* would be worse than a reach: the two plates would put one
//! byte at two points, and the sibling relationship that is the only reason the
//! second plate exists would be false.
//!
//! **The move changed no arithmetic and moved no pixel.** Every expression
//! below is the one that shipped; the orrery's 12 pixel goldens, 4 provenance
//! goldens and 4 flatness rows were not regenerated, and that plate's
//! `the_promoted_projection_places_a_mark_where_the_private_one_did` holds a
//! coordinate vector recorded on the commit before the promotion.
//!
//! # Re-establishing bit-identity, whenever this module's arithmetic is touched
//!
//! **The pre-promotion implementation is frozen at
//! `ea3810c:exeviz-render/src/plates/orrery/project.rs`** and that is deliberately
//! where it lives rather than in the tree: a control is only a control while it is
//! frozen, git freezes that revision perfectly, and a resident copy would be
//! reformatted, re-linted and eventually "fixed" — this PR's own mutation harness
//! had an anchor silently reflowed by `cargo fmt` an hour after it was measured,
//! which is the same failure one level down.
//!
//! The recipe, because a declination that rests on an instrument being cheap to
//! reconstruct owes the reconstruction:
//!
//! ```text
//! git show ea3810c:exeviz-render/src/plates/orrery/project.rs \
//!     > exeviz-render/src/plates/orrery/legacy.rs
//! # prepend `#![allow(dead_code)]` to legacy.rs — `cargo test` only warns, and
//! # the board's `clippy -D warnings` refuses the file without it;
//! # add `#[cfg(test)] mod legacy;` to plates/orrery/mod.rs, then write a test
//! # that builds both and compares `at`, `offset_of`, `fold`, `place_unwarped`,
//! # `place`, `warp_point` and `unfolded` bit for bit; delete both afterwards.
//! ```
//!
//! That `allow` is the recipe's own argument for non-residency, legible at the
//! point of use: a control that needs the lint wall switched off to compile is not
//! a file this tree can keep.
//!
//! It must go under `plates/orrery/` — `WARP` is `pub(super)` and `project` is
//! private, and a copy anywhere outside `plates/` also trips
//! `scripts/lint-wall.sh`'s §7.2.6 check. Measured on the review's own version of
//! this control: **4,004 offsets × 7 quantities on a 91-run map covering all
//! thirteen `ByteClass` variants, plus 5,001 inverse points and three degenerate
//! maps, in 0.03 s** — about half a minute end to end including the rebuild. Worth
//! doing on any change to the expressions below, and worth doing again the day a
//! second plate is wired in (§7.16.1's cross-plate registration test).
//!
//! # The four stages, and where each of them lives now
//!
//! | stage | what | where |
//! |---|---|---|
//! | 1 | the **weighted offset axis** — a byte of code outweighs a byte of table, string or padding | [`Axis`], here |
//! | 2 | the **Hilbert fold** at a declared order | [`Projection::fold`], here, over [`field::hilbert`](crate::field::hilbert) |
//! | 3 | the **warp** — a divergence-free flow displacing the square, folded at the boundary | [`Projection::warp_point`], here, over [`Curl`] and [`fold_unit`] |
//! | 4 | **Shirley–Chiu** concentric square→disc | [`to_disc`], here |
//!
//! All four are numerics. **Two things are deliberately not here, and they are
//! the load-bearing half of §7.16.1's plan:**
//!
//! * **The two weights.** `project.rs` called the smaller of them art in as
//!   many words — "it decides how much of the sky a relocation table earns" —
//!   and §7.2.6's line is numerics that are *right*, not art that is *tuned*.
//!   So the mechanism is here and the numbers arrive as [`Weights`], declared
//!   by each plate. §11.9 prices a shared constant at 143 goldens against a
//!   plate's 11, which is exactly the trade that section warns against.
//! * **The fold order.** Same treatment: a parameter of [`Projection::new`]
//!   rather than a constant of this module, declared as 12 by the orrery.
//!
//! **What that leaves for a registration claim is a coordinate and not a
//! constant**, which is the stronger of the two. §7.16.1: project one set of
//! offsets through both plates' *unwarped* placement — stages 1, 2 and 4,
//! which is everything the promotion shares — and assert the coordinates are
//! bit-identical. That fails for any divergence in the axis, the class
//! predicate, the order or the disc map, and not only for the two numbers a
//! reader would think to check. It lands with the second plate (PR 33c), which
//! does not exist yet; there is deliberately no stand-in for it here.
//!
//! # What this module does **not** own
//!
//! **Function → offset.** That is [`AddressMap`](crate::AddressMap) plus each
//! plate's own choice of which functions to place and where in their range, and
//! it stays plate-private (§7.16.1). A plate that wanted the orrery's star
//! *selection* as well as its coordinates would be asking for something this
//! promotion does not give.
//!
//! **The flow's field.** [`Projection`] takes a [`Noise`] and a [`Curl`] and
//! composes them; it does not choose them. §6.1 keys a seed to
//! `(plate, layer)`, so the two plates draw independent flows from one
//! fingerprint and their sheets are not registered (§7.16.1, §11.8.1 rule 1's
//! row 17). The *construction* is shared and the field is not.

use exeviz_core::features::{ByteClass, ClassRun};

use crate::field::hilbert;
use crate::field::noise::{fold_unit, Curl, Noise};

/// Stage 1's two weights, in the caller's own units of sky per byte.
///
/// **A plate declares these; this module never names a value for them.** The
/// ratio between them decides how much of a sheet a relocation table earns,
/// which is a composition decision and not a numeric with a right answer
/// (§7.2.6, §7.16.1). Only the ratio is output-defining — [`Axis::build`]
/// normalises the total to 1.0 — but both are carried, because a plate that
/// added a third class would want all of them spelled the same way.
///
/// # Domain
///
/// **Each weight must be finite and non-negative, and [`Axis::build`] enforces
/// that rather than trusting it** ([`Weights::sanitised`]). The promotion made
/// these a caller's argument where they had been two module constants, and the
/// justification the accumulator carried — "`total` is positive because every
/// weight is" — stopped being a fact about this module and became an unstated
/// promise about a caller the day that happened. Measured before the guard
/// existed: a non-finite weight made [`Axis::at`] return `NaN` against its
/// documented `[0, 1]` and broke the monotonicity [`Axis`] promises, and
/// `{code: 1.0, other: -0.34}` gave a [`Axis::code_share`] of 1.515152 for a
/// quantity documented as a fraction. §11.8.1 rule 5's sweep is over the
/// *reachable parameter rectangle*, and a parameter this module introduced is
/// part of it: `a_hostile_weight_pair_still_yields_a_total_axis` sweeps it.
///
/// A rejected weight becomes `0.0` rather than a diagnostic, which is this
/// tree's rule for degenerate input, and `0.0` is already in the domain: it
/// means that class earns no sky. Both weights at zero gives the constant-zero
/// axis, which is monotone and total like any other.
#[derive(Debug, Clone, Copy)]
pub struct Weights {
    /// Weight of one byte the class predicate calls code.
    pub code: f64,
    /// Weight of one byte of table, string or padding.
    pub other: f64,
}

impl Weights {
    /// This pair with any weight outside the domain brought inside it: a
    /// non-finite or negative weight becomes `0.0`, and one large enough to
    /// overflow the accumulation is capped.
    ///
    /// A separate function, and called once at the top of [`Axis::build`] rather
    /// than inside its per-segment loop, so that **the accumulator's arithmetic
    /// is untouched**: the loop still adds `weights.code` or `weights.other`
    /// exactly as the promoted code did, and what changed is only that the two
    /// values it reads are now known to be usable. Every weight any caller in
    /// the tree declares passes through unchanged — `min` and the two
    /// comparisons return `1.0` and `0.34` unaltered — which is why the guard
    /// cannot move a pixel.
    ///
    /// **The cap is the half that reasoning missed and the sweep found.** The
    /// first version of this function checked finiteness and sign only, and
    /// `a_hostile_weight_pair_still_yields_a_total_axis` failed on its very next
    /// row with `Weights { code: 1.7976931348623157e308, other: … }: at(0) =
    /// NaN`: both weights are finite and positive, so they were kept, and then
    /// `total += weight * span` overflowed to infinity, `1.0 / ∞` gave a scale of
    /// zero, and `∞ × 0.0` is `NaN`. Finiteness of a *weight* is not finiteness
    /// of a weight times a file size, which is the kind of thing §11.8.1 rule 5
    /// exists to catch — a parameter's domain reasoned about one term at a time.
    ///
    /// The cap is derived rather than chosen: the accumulated total is at most
    /// `max_weight × file_size`, `file_size` is at most `u64::MAX`, and the
    /// factor of two is headroom for the rounding in the sum. It comes out near
    /// 4.9 × 10²⁸⁸, so no weight a plate would ever declare is within two
    /// hundred and eighty orders of magnitude of it.
    #[must_use]
    pub fn sanitised(self) -> Weights {
        #[allow(clippy::cast_precision_loss)]
        let ceiling = f64::MAX / (2.0 * u64::MAX as f64);
        let keep = |weight: f64| {
            if weight.is_finite() && weight >= 0.0 {
                weight.min(ceiling)
            } else {
                0.0
            }
        };
        Weights {
            code: keep(self.code),
            other: keep(self.other),
        }
    }
}

/// Is this byte class "code" for the purpose of stage 1's weighting?
///
/// The three executable classes of §3.6: bytes a function claimed, executable
/// bytes no function claimed, and PLT/IAT stub bytes. Everything else —
/// headers, relocations, symbol tables, strings, high-entropy blobs, padding,
/// data, overlay — is table, string or padding.
///
/// **Foundation rather than plate because it is a reading of §3.6's thirteen
/// classes and not a taste.** Two plates that disagreed about whether a stub is
/// code would disagree about where every byte after it lands, which is the
/// divergence that has no visible symptom and no bound.
///
/// **And a predicate whose stated reason for being foundation is that its
/// failure is invisible may not be guarded by a visible symptom**, which is what
/// it was until review: widening it by one class left all 651 lib tests green
/// and was caught only by the fast pixel goldens.
/// `is_code_class_is_the_three_executable_classes_and_no_others` — the partition
/// over every one of [`ByteClass::ALL`]'s thirteen variants — is the direct
/// measurement of the mechanism that §11.8.1 rule 1 asks for. (Plain backticks
/// and not a rustdoc link: a link into `#[cfg(test)]` is a target rustdoc never
/// compiles, which is the hole review finding 7 found on the other side.)
#[must_use]
pub fn is_code_class(class: ByteClass) -> bool {
    matches!(
        class,
        ByteClass::Code | ByteClass::CodeUnclaimed | ByteClass::ImportStub
    )
}

/// Stage 1: file offsets re-measured so that a byte of code is worth more of
/// the sky than a byte of table, string or padding.
///
/// Stored as the breakpoints of a monotone piecewise-linear map, one segment
/// per class run: `edges[i]` is the file offset where run `i` starts and
/// `axis[i]` its axis position, with the last entry closing the interval at
/// `(file_size, 1.0)`. Linear inside a run because a run is one weight
/// throughout, so the map is exact rather than approximated.
///
/// Both directions are needed and both are here: a mark knows its offset and
/// asks for its place ([`Axis::at`]), while a graduated limb or an entropy comb
/// knows its place and asks what is under it ([`Axis::offset_of`]).
#[derive(Debug, Clone)]
pub struct Axis {
    edges: Vec<u64>,
    axis: Vec<f64>,
    /// Was segment `i` weighted as code? Kept rather than recovered from the
    /// segment's slope: the two are the same answer today and a recovered one
    /// would start lying the day a third weight is added.
    code: Vec<bool>,
    file_size: u64,
}

impl Axis {
    /// Build the axis from the class map's runs (§3.6), the file size and the
    /// calling plate's [`Weights`].
    ///
    /// Degenerate inputs answer rather than diagnose, because a hand-edited
    /// sidecar reaches here: an empty run list, a run list that does not cover
    /// the file, and a zero-length file all produce the identity axis over
    /// `[0, max(file_size, 1))`, which is monotone and total like any other.
    ///
    /// **A weight outside [`Weights`]'s domain is degenerate input too**, and it
    /// is the one this list did not name until review pointed out that the
    /// promotion had turned two module constants into a caller's argument
    /// without asking what the argument may be. [`Weights::sanitised`] answers
    /// for it: a non-finite or negative weight becomes `0.0`, so `at` stays
    /// inside `[0, 1]`, the map stays monotone and `code_share` stays a
    /// fraction. Both of the tree's callers declare finite positive weights, so
    /// the guard is the identity on everything that renders.
    #[must_use]
    pub fn build(runs: &[ClassRun], file_size: u64, weights: Weights) -> Self {
        let weights = weights.sanitised();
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

        // Cumulative weight, then normalised. `total` is non-negative because
        // both sanitised weights are and every span is, and there is at least
        // one segment — so the `total > 0.0` test below is the whole of the
        // degenerate case rather than an unreachable branch. This comment used
        // to read "`total` is positive because every weight is", which was a
        // fact about two module constants and became an unstated promise about a
        // caller's argument the moment the weights were promoted into one.
        let mut cumulative = Vec::with_capacity(edges.len());
        let mut total = 0.0_f64;
        cumulative.push(0.0);
        for (index, is_code) in code.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let span = (edges[index + 1] - edges[index]) as f64;
            total += if *is_code {
                weights.code
            } else {
                weights.other
            } * span;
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
    #[must_use]
    pub fn file_size(&self) -> u64 {
        self.file_size
    }

    /// Stage 1 forward: file offset → axis position in `[0, 1]`.
    #[must_use]
    pub fn at(&self, offset: u64) -> f64 {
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
    #[must_use]
    pub fn offset_of(&self, t: f64) -> u64 {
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
    /// The number stage 1 exists to move, so a plate reports it and its tests
    /// assert on it rather than on the weights.
    #[must_use]
    pub fn code_share(&self) -> f64 {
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
///
/// The composer, and the one item of §7.16.1's four that gained a parameter in
/// the move: the **fold order** is declared by the caller rather than fixed
/// here, for the same reason the weights are (module docs).
#[derive(Debug, Clone, Copy)]
pub struct Projection {
    order: u32,
    side: u64,
    noise: Noise,
    warp: Curl,
}

impl Projection {
    /// The projection for one render: a fold order, and the `Noise` and `Curl`
    /// of the plate's own warp layer (§6.1).
    ///
    /// **`side` is derived here and nowhere else, which is the one behavioural
    /// consequence of making the order a parameter.** The orrery spelled the
    /// pair as two constants and its own comment recorded why that is a hazard:
    /// with `FOLD_ORDER` and `FOLD_SIDE` written independently, changing the
    /// order alone left every mark still divided by 4,096 and crammed the sky
    /// into one corner of the square while every geometric relationship between
    /// marks stayed exactly right — invisible to the tests that check those
    /// relationships, and found by mutating the order and watching nothing
    /// fail. A constant pair can be kept in step by a test; a *parameter* pair
    /// cannot, so the side is computed.
    ///
    /// It is computed through [`hilbert::side`], not as `1 << order`, so that
    /// the lattice this struct measures in and the lattice
    /// [`hilbert::d2xy`] walks are the same one at every order — `d2xy` clamps
    /// to [`hilbert::MAX_ORDER`] and a raw shift does not. What a raw shift does
    /// instead is stated correctly by [`hilbert::MAX_ORDER`]'s own comment and
    /// was stated too weakly here: past 63 it is **"a panic in debug and
    /// nonsense in release, and neither is an answer"**, and this crate sets no
    /// `overflow-checks` for release, which is how the tool ships and how the
    /// astrograph prototype is built. The accurate version is the stronger
    /// argument for deriving the side, not the weaker one. At order 12, the only
    /// order anything in the tree passes, the two spellings are the same 4,096.
    ///
    /// **The order is stored clamped**, so that [`Projection::order`] and
    /// [`Projection::side`] always describe one lattice. Storing the caller's
    /// raw order beside a clamped side let the pair say "order 20, side 65,536",
    /// which is no lattice at all: `1 << 20` is not 65,536, and a caller
    /// inverting the fold from `order()` would have divided by the wrong number.
    /// Clamping here changes nothing for [`hilbert::d2xy`], which clamps the same
    /// way internally, and nothing at all at order 12.
    #[must_use]
    pub fn new(order: u32, noise: Noise, warp: Curl) -> Self {
        Projection {
            order: order.min(hilbert::MAX_ORDER),
            side: u64::from(hilbert::side(order)),
            noise,
            warp,
        }
    }

    /// The **effective** fold order: the declared one, clamped to
    /// [`hilbert::MAX_ORDER`].
    ///
    /// The order the curve is actually walked at, which is the only order a
    /// caller can use for anything. `side() == 1 << order()` holds for every
    /// order any caller can declare, and
    /// `the_lattice_is_the_one_the_declared_order_asks_for` asserts it.
    #[must_use]
    pub fn order(&self) -> u32 {
        self.order
    }

    /// The lattice side, `2^order` clamped as [`hilbert::side`] clamps it.
    ///
    /// Exposed because a caller that inverts the fold needs the same side this
    /// one folded with — asking [`hilbert::side`] again would be a second
    /// answer to a question that already has one. The astrograph prototype's
    /// `axis_at` is that caller and calls this; it spelled `1 << FOLD_ORDER`
    /// instead until review noticed that the file this promotion rewrote had
    /// re-created the exact pair the promotion removed, in the exact expression
    /// [`Projection::new`] rejects.
    #[must_use]
    pub fn side(&self) -> u64 {
        self.side
    }

    /// Stage 2 alone: axis position → unit square, before the warp.
    ///
    /// `jitter` places the mark inside its lattice cell; at order 12 a cell is
    /// 1/4096 of the square, which is under a pixel at every canvas size the
    /// orrery renders, so the jitter is what turns a lattice into a scatter
    /// rather than what decides where anything is.
    #[must_use]
    pub fn fold(&self, t: f64, jitter: (f64, f64)) -> (f64, f64) {
        let t = if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let cells = self.side * self.side;
        #[allow(clippy::cast_precision_loss)]
        let scaled = t * (cells as f64);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let index = (scaled as u64).min(cells - 1);
        let (x, y) = hilbert::d2xy(self.order, index);
        #[allow(clippy::cast_precision_loss)]
        let side = self.side as f64;
        (
            (f64::from(x) + jitter.0.clamp(0.0, 1.0)) / side,
            (f64::from(y) + jitter.1.clamp(0.0, 1.0)) / side,
        )
    }

    /// Stages 2 and 4 **without** stage 3 — the unwarped placement.
    ///
    /// Not a code path any plate draws through. It exists so that the warp can
    /// be measured against its own absence, which is the only way to assert
    /// that stage 3 is applied to the *placement* rather than to the density
    /// sample (§7.8's own rejected variant, and the defect review F1 found
    /// shipping with no guard at all) — and it is the map §7.16.1's cross-plate
    /// registration test compares between two plates, since stages 1, 2 and 4
    /// are exactly what the promotion shares.
    #[must_use]
    pub fn place_unwarped(&self, t: f64, jitter: (f64, f64)) -> (f64, f64) {
        let (u, v) = self.fold(t, jitter);
        to_disc(u, v)
    }

    /// Stage 3: displace the square by the warp and fold what leaves it back
    /// in (§7.8).
    #[must_use]
    pub fn warp_point(&self, u: f64, v: f64) -> (f64, f64) {
        let (wx, wy) = self.warp.advect(self.noise, u, v);
        (fold_unit(wx), fold_unit(wy))
    }

    /// Stage 3 **before** the boundary fold, and the noise it runs on.
    ///
    /// The fold is a deliberate reflection that reverses orientation, so a
    /// `det J` measured through it would report the plate's own rim as a
    /// defect. What must not fold is the *displacement*, and this is what a
    /// folding test measures (§7.8: the guarantee is `det J < 0` on 0.00% of
    /// the square, taken on this map and not on the composite).
    #[must_use]
    pub fn unfolded(&self, u: f64, v: f64) -> (f64, f64) {
        self.warp.advect(self.noise, u, v)
    }

    /// All four stages: axis position → a point on the unit disc, `x² + y² ≤ 1`.
    #[must_use]
    pub fn place(&self, t: f64, jitter: (f64, f64)) -> (f64, f64) {
        let (u, v) = self.fold(t, jitter);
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
#[must_use]
pub fn to_disc(u: f64, v: f64) -> (f64, f64) {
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

    /// A weight pair that is **not** any plate's.
    ///
    /// Deliberately not 1.0 / 0.34: a foundation test written against the
    /// orrery's numbers would re-plant the art this module exists to keep out,
    /// and — the reason §11.8.1 rule 1 gives — an assertion whose two sides
    /// quote the same constant passes for the wrong reason. The ratio here is
    /// exactly 8, which no plate declares and no rounding produces by accident.
    const TEST_WEIGHTS: Weights = Weights {
        code: 4.0,
        other: 0.5,
    };

    /// The identity pair: with both weights equal the axis must be the plain
    /// offset map, whatever the class runs say.
    const FLAT_WEIGHTS: Weights = Weights {
        code: 1.0,
        other: 1.0,
    };

    /// The orrery's order, used where a test needs *an* order and the choice is
    /// not what is being measured.
    const ORDER: u32 = 12;

    fn runs(spec: &[(ByteClass, u32)]) -> Vec<ClassRun> {
        spec.iter()
            .map(|(class, len)| ClassRun {
                len: *len,
                class: *class,
            })
            .collect()
    }

    fn projection(order: u32) -> Projection {
        Projection::new(
            order,
            Noise::from_u64(7),
            Curl {
                displacement: 0.06,
                frequency: 2.30,
                lacunarity: 3.0,
                persistence: 0.62,
                octaves: 4,
                steps: 8,
            },
        )
    }

    /// Stage 1's promise, and the one §7.8 states twice: **the map stays
    /// monotone in offset**, so "position from address" holds exactly.
    ///
    /// Mutation: halving the normalising scale (`0.5 / total`) fails with
    /// `the axis spends 0.5 of its range, not all of it` — an axis that is
    /// monotone and spends half its range, which is the half of this test's name
    /// the monotonicity loop does not cover.
    ///
    /// **That citation used to read `left: 4602678819172646912, right:
    /// 4607182418800017408`, and re-taking it is how the branch found out that
    /// the message is not one this test can print.** The assertion beneath it is
    /// an `assert!` with its own format string, not an `assert_eq!`, so it has
    /// never emitted a `left:`/`right:` pair; the bit patterns are 0.5 and 1.0
    /// and were correct about the *arithmetic* while naming an output that does
    /// not exist. It was carried verbatim out of the pre-promotion module, where
    /// it was already wrong, and it is the strongest argument in this file for
    /// review's rule that a carried citation is re-measured rather than
    /// annotated: annotating it would have preserved it.
    ///
    /// The mutation that does *not* fire is worth recording: sorting the runs
    /// by class before accumulating — the obvious "group the code together"
    /// instinct — leaves this test green, because the edges are accumulated in
    /// whatever order the runs arrive and stay monotone either way. What it
    /// breaks is the *weighting's* attribution, which
    /// `the_axis_weights_a_code_byte_by_exactly_the_ratio_it_is_given`
    /// catches.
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
            TEST_WEIGHTS,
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

    /// Stage 1's *point*: a code byte earns more sky than a table byte does, in
    /// exactly the ratio the caller declared — and the caller's number is the
    /// only place that ratio comes from.
    ///
    /// This replaces the plate-local test named
    /// a_byte_of_code_is_worth_three_bytes_of_table — spelled without backticks
    /// because it no longer exists — whose "three" was 1.0 / 0.34 and is now a
    /// plate's declaration rather than this module's. The orrery keeps that half
    /// of the claim at its own numbers, measured through this mechanism, in
    /// `the_weights_this_plate_declares_are_the_weights_the_shared_axis_uses`.
    ///
    /// Mutation: making [`is_code_class`] return `false` — the un-weighted axis
    /// §7.8 rejects — fails the ratio assertion with `1.0000, wanted 8.0000`.
    /// Reading `weights.other` on both arms of [`Axis::build`]'s accumulator
    /// fails the same line with the same numbers, and that is the mutation that
    /// matters here: it is the one the promotion made possible and it could not
    /// have been written while the weights were constants.
    #[test]
    fn the_axis_weights_a_code_byte_by_exactly_the_ratio_it_is_given() {
        // Equal halves: 1024 bytes of code, 1024 of relocation.
        let spec = runs(&[(ByteClass::Code, 1_024), (ByteClass::Relocation, 1_024)]);
        let axis = Axis::build(&spec, 2_048, TEST_WEIGHTS);
        let code_span = axis.at(1_024) - axis.at(0);
        let table_span = axis.at(2_048) - axis.at(1_024);
        let ratio = code_span / table_span;
        let wanted = TEST_WEIGHTS.code / TEST_WEIGHTS.other;
        assert!(
            (ratio - wanted).abs() < 1e-9,
            "{ratio:.4}, wanted {wanted:.4}"
        );
        // Half the bytes, eight ninths of the sky.
        let share = axis.code_share();
        let wanted_share = 1.0 / (1.0 + TEST_WEIGHTS.other / TEST_WEIGHTS.code);
        assert!(
            (share - wanted_share).abs() < 1e-9,
            "code share {share:.4}, wanted {wanted_share:.4}"
        );

        // The control the parameterisation makes cheap, and the reason it is
        // here rather than in a plate: with the two weights equal the class map
        // stops being read at all and the axis is the plain offset map. A
        // build that ignored the weights and hard-coded a ratio would pass the
        // assertions above on one pair and fail here.
        let flat = Axis::build(&spec, 2_048, FLAT_WEIGHTS);
        for offset in [0_u64, 1, 512, 1_024, 1_500, 2_048] {
            #[allow(clippy::cast_precision_loss)]
            let plain = (offset.min(2_048) as f64) / 2_048.0;
            assert!(
                (flat.at(offset) - plain).abs() < 1e-12,
                "offset {offset}: {} against {plain}",
                flat.at(offset)
            );
        }
        assert!((flat.code_share() - 0.5).abs() < 1e-12);
    }

    /// The inverse is the inverse, over the whole reachable range rather than
    /// at the three points a fixture lands on.
    ///
    /// Mutation: dropping the `- 1` from [`Axis::offset_of`]'s
    /// `partition_point` fails with `t=0.000000: offset 64 maps back to
    /// 0.000623, off by 8.00 weighted bytes` — the search returns the segment
    /// *after* the one containing `t`.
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
            TEST_WEIGHTS,
        );
        // The slack is **one weighted byte**, not one byte: `offset_of`
        // truncates to a whole byte, and a byte of code outweighs a byte of
        // table on this axis, so the coarsest step in the round trip is the
        // code weight over the total. Computing it rather than quoting it is
        // what keeps the tolerance honest when the weights move — and now that
        // they are the caller's, they move for a second reason.
        let total = 64.0 * TEST_WEIGHTS.other
            + 4_096.0 * TEST_WEIGHTS.code
            + 1_024.0 * TEST_WEIGHTS.other
            + 65_536.0 * TEST_WEIGHTS.other
            + 3_280.0 * TEST_WEIGHTS.other;
        let one_weighted_byte = TEST_WEIGHTS.code / total;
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

    /// **The class partition itself**, over every one of §3.6's thirteen
    /// classes: three are code and ten are not.
    ///
    /// This module's justification for promoting the predicate is that a
    /// disagreement about it "has no visible symptom and no bound", and until
    /// review the predicate had no test of its own membership at all. Widening
    /// it to `… | ByteClass::Data` left **651 passed, 0 failed** across the whole
    /// lib suite — six foundation tests, two seam tests and the orrery's own
    /// hundred-odd — and was caught only by the fast pixel goldens, which is a
    /// visible symptom guarding a defect whose stated property is that it has
    /// none. §11.8.1 rule 1 asks for a direct measurement of the mechanism;
    /// §11.8.1 rule 2 adds that the three *positive* cases living in a leg of a
    /// plate test named after the **weights** meant the membership guard was
    /// credited to a different mechanism.
    ///
    /// Driven off [`ByteClass::ALL`] rather than a hand-written list, so a
    /// fourteenth class arriving in `exeviz-core` fails here — with a name — until
    /// somebody decides which side of the partition it is on. That is the case a
    /// hand-written list would silently ignore.
    ///
    /// Mutation: `| ByteClass::Data` added to the predicate fails with
    /// `Data: is_code_class says true, wanted false`. Removing `ImportStub` fails
    /// with `ImportStub: is_code_class says false, wanted true`. Both fail here
    /// before they reach a golden.
    #[test]
    fn is_code_class_is_the_three_executable_classes_and_no_others() {
        // §3.6's three executable classes, spelled as literals rather than
        // derived from the predicate under test.
        let code = [
            ByteClass::Code,
            ByteClass::CodeUnclaimed,
            ByteClass::ImportStub,
        ];
        let mut counted = 0;
        for class in ByteClass::ALL {
            let wanted = code.contains(&class);
            assert_eq!(
                is_code_class(class),
                wanted,
                "{class:?}: is_code_class says {}, wanted {wanted}",
                is_code_class(class)
            );
            counted += 1;
        }
        // The population, named: thirteen classes, three of them code. A count
        // is what turns "every variant I thought of" into "every variant".
        assert_eq!(counted, 13, "ByteClass::ALL is no longer thirteen classes");
        assert_eq!(
            ByteClass::ALL.iter().filter(|c| is_code_class(**c)).count(),
            3
        );
    }

    /// **A weight outside [`Weights`]'s domain answers rather than diagnoses**,
    /// and the answer keeps every promise [`Axis`] makes.
    ///
    /// §11.8.1 rule 5's sweep, applied to the parameter *this promotion
    /// introduced*. The PR reasoned carefully about what making the fold order a
    /// parameter cost and never asked the same question of the weights, which
    /// are the other half of the same change. Measured before
    /// [`Weights::sanitised`] existed, and this is what the sweep is against:
    /// `{NaN, 0.34}` made [`Axis::at`] return `NaN` from a function documented
    /// as returning `[0, 1]` and broke monotonicity; `{1.0, -0.34}` gave a
    /// [`Axis::code_share`] of **1.515152** for a quantity documented as a
    /// fraction.
    ///
    /// Mutation: dropping the `weights.sanitised()` call from [`Axis::build`]
    /// fails with `Weights { code: 1.0, other: -0.34 }: not monotone at 1025` —
    /// a negative weight makes the axis run *backwards* through that class's
    /// segment, which is a sharper symptom than the out-of-range `code_share`
    /// that review measured and the one that matters, because monotonicity is
    /// what "position from address" means. Dropping only the `min(ceiling)` from
    /// [`Weights::sanitised`] fails on the `f64::MAX` row with
    /// `Weights { code: 1.7976931348623157e308, other: 1.7976931348623157e308 }:
    /// at(0) = NaN` — which is how that row got into this sweep.
    #[test]
    fn a_hostile_weight_pair_still_yields_a_total_axis() {
        let spec = runs(&[
            (ByteClass::Code, 1_024),
            (ByteClass::Relocation, 1_024),
            (ByteClass::ImportStub, 512),
        ]);
        for weights in [
            Weights {
                code: 0.0,
                other: 0.0,
            },
            Weights {
                code: 0.0,
                other: 1.0,
            },
            Weights {
                code: 1.0,
                other: 0.0,
            },
            Weights {
                code: -1.0,
                other: 0.34,
            },
            Weights {
                code: 1.0,
                other: -0.34,
            },
            Weights {
                code: f64::NAN,
                other: 0.34,
            },
            Weights {
                code: 1.0,
                other: f64::NAN,
            },
            Weights {
                code: f64::INFINITY,
                other: 0.34,
            },
            Weights {
                code: f64::NEG_INFINITY,
                other: f64::NAN,
            },
            Weights {
                code: f64::MAX,
                other: f64::MAX,
            },
            Weights {
                code: f64::MIN_POSITIVE,
                other: f64::MIN_POSITIVE,
            },
            TEST_WEIGHTS,
        ] {
            let axis = Axis::build(&spec, 2_560, weights);
            // Every promise the type makes, on every pair.
            let mut previous = -1.0_f64;
            for offset in 0..=2_560 {
                let t = axis.at(offset);
                assert!(t.is_finite(), "{weights:?}: at({offset}) = {t}");
                assert!((0.0..=1.0).contains(&t), "{weights:?}: at({offset}) = {t}");
                assert!(t >= previous, "{weights:?}: not monotone at {offset}");
                previous = t;
            }
            assert_eq!(axis.at(0).to_bits(), 0.0_f64.to_bits(), "{weights:?}");
            let share = axis.code_share();
            assert!(
                share.is_finite() && (0.0..=1.0).contains(&share),
                "{weights:?}: code_share {share}"
            );
            // The inverse stays inside the file on every pair, and answers for
            // a hostile `t` as well.
            for t in [0.0, 0.5, 1.0, -1.0, 2.0, f64::NAN, f64::INFINITY] {
                assert!(axis.offset_of(t) < axis.file_size(), "{weights:?}: t={t}");
            }
        }
        // The pair the sweep exists to place: a rejected weight becomes 0.0, so
        // `{1.0, -0.34}` is `{1.0, 0.0}` — code takes the whole sky — rather than
        // the 1.515152 it used to give.
        let all_code = Axis::build(
            &spec,
            2_560,
            Weights {
                code: 1.0,
                other: -0.34,
            },
        );
        assert!(
            (all_code.code_share() - 1.0).abs() < 1e-12,
            "code share {}",
            all_code.code_share()
        );
        // And a sanitised pair is the identity on everything any caller declares.
        for weights in [
            TEST_WEIGHTS,
            FLAT_WEIGHTS,
            Weights {
                code: 1.0,
                other: 0.34,
            },
        ] {
            let kept = weights.sanitised();
            assert_eq!(kept.code.to_bits(), weights.code.to_bits(), "{weights:?}");
            assert_eq!(kept.other.to_bits(), weights.other.to_bits(), "{weights:?}");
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
            let axis = Axis::build(&spec, size, TEST_WEIGHTS);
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
    /// smear a constellation into an arc. **Re-taken on this branch** and
    /// reproducing to the digit: it was carried out of the pre-promotion module
    /// while the notes claimed every carried citation but one had been
    /// re-measured, which was two short.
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
    /// contiguous run of the file becomes a full-width stripe. **Re-taken on
    /// this branch** rather than carried from the pre-promotion tree, which is
    /// what the notes had claimed of it and had not done.
    ///
    /// The run's width is read off the projection rather than written beside
    /// [`ORDER`]: `1.0 / 4_096.0` spelled here was the smallest possible
    /// instance of the two-spellings hazard this module's headline finding is
    /// about, sitting in the module that names the class — change `ORDER` and the
    /// test went on passing while measuring a run of a different length.
    #[test]
    fn the_fold_keeps_a_contiguous_run_compact() {
        let projection = projection(ORDER);
        #[allow(clippy::cast_precision_loss)]
        let side = projection.side() as f64;
        let span = 1.0 / side;
        let mut lo = (f64::MAX, f64::MAX);
        let mut hi = (f64::MIN, f64::MIN);
        for step in 0..=512 {
            let t = 0.37 + span * f64::from(step) / 512.0;
            let (u, v) = projection.fold(t, (0.5, 0.5));
            lo = (lo.0.min(u), lo.1.min(v));
            hi = (hi.0.max(u), hi.1.max(v));
        }
        let extent = (hi.0 - lo.0).max(hi.1 - lo.1);
        assert!(
            extent < 0.05,
            "a 1/{side} run spans {extent:.4} of the square, wanted under 0.05"
        );
    }

    /// **The order is a parameter and the lattice follows it**, which is the
    /// one thing the promotion changed about [`Projection`] and therefore the
    /// one thing that needs its own guard.
    ///
    /// The orrery kept the order and its side as two constants and recorded, in
    /// the side's own doc comment, that mutating the order alone left every
    /// geometric relationship between marks exactly right and the whole sky in
    /// one corner. That pair cannot be kept in step by a test once the order is
    /// a caller's argument, so [`Projection::new`] derives the side — and this
    /// asserts the derivation, at four orders, by *measuring the realised
    /// lattice pitch* rather than by reading the field back.
    ///
    /// Mutation: `side: 4_096` in [`Projection::new`] — the promotion's own
    /// version of exactly the defect that comment describes — fails with
    /// `k=6: pitch 0.000000, wanted 0.015625`. The pitch is *zero*, not
    /// 1/4096, and the reason is worth a line: two consecutive cells of an
    /// order-6 curve, indexed as though the lattice were 4096 wide, land in the
    /// same cell, so the sky does not merely shrink into a corner — the fold
    /// stops separating neighbours at all.
    ///
    /// The pair-names-one-lattice loop has its own two mutations, and they are
    /// the two halves of the state that used to be reachable: `side: 1_u64 <<
    /// order.min(63)` — the raw shift, which agrees for every order ≤ 16 and
    /// diverges above it — fails with `k=17: side 131072 against order 16`, and
    /// storing the caller's unclamped order beside the clamped side fails with
    /// `k=17: side 65536 against order 17`. Both are `k=17`, one step past the
    /// curve's ceiling, which is the cheapest place either defect can show.
    ///
    /// **The two assertions that used to read the fields back are gone.**
    /// `assert_eq!(projection.side(), u64::from(hilbert::side(order)))` was
    /// literally the body of [`Projection::new`] compared with itself, inside the
    /// one test whose subject is the one thing the promotion changed. What
    /// replaces them relates the two accessors through an expression `new` does
    /// *not* use — a raw shift against `hilbert::side` — so it is a cross-check
    /// rather than a tautology, and it is the invariant that makes an
    /// `(order, side)` pair name a lattice at all.
    #[test]
    fn the_lattice_is_the_one_the_declared_order_asks_for() {
        for order in [6_u32, 8, 11, ORDER] {
            let projection = projection(order);
            let side = u64::from(hilbert::side(order));
            #[allow(clippy::cast_precision_loss)]
            let wanted = 1.0 / side as f64;
            // The pitch, **measured** — and measured first, because reading the
            // field back is the assertion a wrong derivation would agree with.
            // Cell 0 and cell 1 of the curve are grid neighbours, so the
            // distance between their corners is one cell of the lattice the
            // fold is actually dividing by.
            #[allow(clippy::cast_precision_loss)]
            let cells = (side * side) as f64;
            let (x0, y0) = projection.fold(0.5 / cells, (0.0, 0.0));
            let (x1, y1) = projection.fold(1.5 / cells, (0.0, 0.0));
            let pitch = (x1 - x0).abs().max((y1 - y0).abs());
            assert!(
                (pitch - wanted).abs() < 1e-12,
                "k={order}: pitch {pitch:.6}, wanted {wanted:.6}"
            );
        }
        // **The pair names one lattice, at every order a caller can declare.**
        // `1 << order()` is not how `new` computes the side, so this is the
        // invariant and not the constructor restated: it fails both for a
        // hard-coded side and for an unclamped order stored beside a clamped
        // side, which is the state that used to be reachable.
        for order in [
            0_u32,
            1,
            6,
            ORDER,
            15,
            hilbert::MAX_ORDER,
            17,
            20,
            64,
            u32::MAX,
        ] {
            let projection = projection(order);
            assert_eq!(
                projection.side(),
                1_u64 << projection.order(),
                "k={order}: side {} against order {}",
                projection.side(),
                projection.order()
            );
            assert!(projection.order() <= hilbert::MAX_ORDER, "k={order}");
        }
        // …and the clamp lands on the curve's ceiling rather than anywhere else,
        // asserted against literals so that nothing here is `hilbert::side`
        // compared with itself: order 16 is a 65,536-wide lattice and every
        // order above it is the same one.
        assert_eq!(projection(hilbert::MAX_ORDER).side(), 65_536);
        assert_eq!(projection(20).side(), 65_536);
        assert_eq!(projection(20).order(), 16);
        assert_eq!(projection(ORDER).side(), 4_096);
    }

    /// The composite is the four stages in the order §7.8 states them, and the
    /// one that is optional is stage 3.
    ///
    /// [`Projection::place`] is the composite and the other three methods are
    /// its parts, so a rewiring — stage 4 applied before stage 3, the warp
    /// applied to `t` rather than to `(u, v)` — shows up as a disagreement
    /// between the composite and the parts written out. The plate's own
    /// `the_warp_moves_the_placement_and_not_only_the_density` measures *how
    /// far* the warp moves a mark on a real subject; what this defends is only
    /// the wiring, which is the part the promotion could have broken.
    ///
    /// Mutation: dropping `self.warp_point(u, v)` from [`Projection::place`],
    /// which is the defect §7.8's review F1 found shipping with no guard at
    /// all, fails on the first sample — `t=0`, `left:
    /// (-0.7071560374663972, -0.7068848654137282)` against `right:
    /// (-0.708175248115259, -0.6946584754729261)` — rather than on the counted
    /// assertion at the end. Both would fire; the exact one fires first, which
    /// is the ordering to want.
    #[test]
    fn the_composite_is_the_four_stages_in_order() {
        let projection = projection(ORDER);
        let jitter = (0.25, 0.75);
        let mut moved = 0;
        for step in 0..64 {
            let t = f64::from(step) / 64.0;
            let (u, v) = projection.fold(t, jitter);
            let (wu, wv) = projection.warp_point(u, v);
            let composite = projection.place(t, jitter);
            let unwarped = projection.place_unwarped(t, jitter);
            assert_eq!(composite, to_disc(wu, wv), "t={t}");
            assert_eq!(unwarped, to_disc(u, v), "t={t}");
            if composite != unwarped {
                moved += 1;
            }
            assert!(
                composite.0 * composite.0 + composite.1 * composite.1 <= 1.0 + 1e-12,
                "t={t} escapes the disc"
            );
        }
        assert_eq!(
            moved, 64,
            "stage 3 is missing from the composite: {moved} of 64 samples moved"
        );
    }
}
