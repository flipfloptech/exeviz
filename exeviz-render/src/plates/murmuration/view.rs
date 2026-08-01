//! The camera: **measured, not chosen** — and then one rule is authored
//! (design §7.15).
//!
//! > The flock's covariance is eigendecomposed (fixed-sweep Jacobi) and the two
//! > principal axes of largest variance become the screen plane, so the swarm
//! > is always seen broadside and never end-on; scale comes from a 1%-trimmed
//! > span, and a hard no-clip guard — padded by the longest a streak can be,
//! > not just by head positions — slides the frame so the full extent stays
//! > inside a 0.86 box, centring the *mass* rather than the union of the robust
//! > and full boxes.
//!
//! # What is authored here, and it is one thing
//!
//! §7.2.2 permits the frame, the symmetry group and the vantage to be authored
//! and forbids authoring the marks. The vantage is *measured* — it is the
//! flock's own covariance — but the **sign** of each screen axis is not
//! determined by an eigendecomposition, and something has to fix it or the
//! camera flips between subjects for no visible reason. The rule is: sign both
//! screen axes so that the distribution's third moment is positive along them,
//! which puts the massive end low-left and lets the thin end stream up-right.
//!
//! That is house style, it is declared in §7.15's **Authored** list, and it is
//! applied identically to every binary — which is the distinction §7.2.2 makes
//! decidable: "what it may not do is depend on which binary is in front of it
//! in a way the binary did not determine". The successor — choosing among three
//! or four framings by a measure of the flock's own asymmetry — is v2 work with
//! a `PLATE_VERSION` bump.

use super::flock::Flock;
use super::vec3::{add, cross, dot, eigen_sym3, norm, scale, sub, V3};

/// The widest the **full** extent of the flock may be, as a fraction of the
/// frame — the no-clip guard's box. A murmuration cropped by the frame edge
/// reads as a mistake.
pub(super) const NO_CLIP: f64 = 0.86;

/// Fraction of the mass trimmed from each tail before the scale is measured,
/// so a single stray bird cannot shrink the flock to a smudge.
pub(super) const SCALE_TRIM: f64 = 0.010;

/// Fraction trimmed before the depth span is measured. Smaller, because depth
/// only sets the perspective divisor.
const DEPTH_TRIM: f64 = 0.004;

/// How much longer than the streak the no-clip guard's padding is.
///
/// The streak trails *behind* the head and the tube has a radius, so a guard
/// measured on head positions under-measures and the flock still touches an
/// edge — the prototype's eighth failure.
const STREAK_PAD: f64 = 1.4;

/// A camera fitted to one flock.
pub(super) struct View {
    centre: V3,
    right: V3,
    up: V3,
    forward: V3,
    /// World → pixels.
    k: f64,
    cx: f64,
    cy: f64,
    focal: f64,
    depth_lo: f64,
    depth_hi: f64,
}

/// What the fit needs from the [`Look`](super::Look).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Framing {
    /// Fraction of the frame the flock's robust extent fills.
    pub fill: f64,
    /// Preferred flock centre, in frame fractions.
    pub centre: (f64, f64),
    /// Streak length as a fraction of the flock's mean spacing — what the
    /// no-clip guard pads by.
    pub streak: f64,
    /// Perspective strength (0 = orthographic).
    pub perspective: f64,
    /// Sign the screen axes from the distribution's skew (§7.15's authored
    /// rule). `false` is the control: eigenvector signs left to arithmetic,
    /// which is the prototype's tenth failure.
    pub skew_signed: bool,
    /// Pad the no-clip guard by the streak's own length. `false` is the
    /// control: the prototype's eighth failure, a guard measured on heads.
    pub pad_streaks: bool,
}

impl View {
    /// Choose the vantage from the flock's own shape.
    pub(super) fn fit(flock: &Flock, framing: Framing, size: u32, tilt_deg: f64) -> View {
        let n = flock.n.max(1);
        #[allow(clippy::cast_precision_loss)]
        let count = n as f64;
        let mut centre = [0.0; 3];
        for p in &flock.pos {
            centre = add(centre, *p);
        }
        centre = scale(centre, 1.0 / count);

        let mut covariance = [[0.0f64; 3]; 3];
        for p in &flock.pos {
            let d = sub(*p, centre);
            for a in 0..3 {
                for b in 0..3 {
                    covariance[a][b] += d[a] * d[b];
                }
            }
        }
        for row in &mut covariance {
            for value in row.iter_mut() {
                *value /= count;
            }
        }
        let axes = eigen_sym3(covariance);

        // The two axes of largest variance become the screen plane — the flock
        // is seen broadside, never end-on — rotated in that plane by the tilt
        // so the silhouette runs across the frame rather than squarely along
        // it.
        let theta = tilt_deg * core::f64::consts::PI / 180.0;
        let (ct, st) = (libm::cos(theta), libm::sin(theta));
        let mut right = norm(add(scale(axes[0], ct), scale(axes[1], st)));
        let mut up = norm(add(scale(axes[0], -st), scale(axes[1], ct)));

        if framing.skew_signed {
            // An eigenvector's sign is arbitrary, so the camera would otherwise
            // flip on an arithmetic accident. Skew is the cheap statistic that
            // says which end is which: a dense knot with a long tail is a
            // skewed distribution, and the tail is the sign.
            if skew(&flock.pos, centre, right) < 0.0 {
                right = scale(right, -1.0);
            }
            if skew(&flock.pos, centre, up) < 0.0 {
                up = scale(up, -1.0);
            }
        }
        let forward = norm(cross(right, up));

        // Depth first, because perspective changes the screen extent and the
        // fit has to be measured through it.
        let mut depths: Vec<f64> = flock
            .pos
            .iter()
            .map(|p| dot(sub(*p, centre), forward))
            .collect();
        let (depth_lo, depth_hi) = robust_span(&mut depths, DEPTH_TRIM);
        let depth_span = (depth_hi - depth_lo).max(1e-6);
        let focal = depth_span / framing.perspective.max(1e-3);

        // Pass 1: unit-scale projection, so the fit is measured on exactly the
        // coordinates the strokes will use.
        let mut xs: Vec<f64> = Vec::with_capacity(n);
        let mut ys: Vec<f64> = Vec::with_capacity(n);
        for p in &flock.pos {
            let d = sub(*p, centre);
            let z = dot(d, forward);
            let s = focal / (focal + z).max(1e-3);
            xs.push(dot(d, right) * s);
            ys.push(dot(d, up) * s);
        }

        // Two spans: a robust one that decides the scale, and the full one,
        // which supplies the hard no-clip guard. The strays are still drawn.
        let pad = if framing.pad_streaks {
            framing.streak * flock.spacing * STREAK_PAD
        } else {
            0.0
        };
        let (mut fx_lo, mut fx_hi) = robust_span(&mut xs.clone(), 0.0);
        let (mut fy_lo, mut fy_hi) = robust_span(&mut ys.clone(), 0.0);
        fx_lo -= pad;
        fx_hi += pad;
        fy_lo -= pad;
        fy_hi += pad;
        let (x_lo, x_hi) = robust_span(&mut xs, SCALE_TRIM);
        let (y_lo, y_hi) = robust_span(&mut ys, SCALE_TRIM);

        let extent_x = (x_hi - x_lo).max(1e-6);
        let extent_y = (y_hi - y_lo).max(1e-6);
        let s = f64::from(size);
        let k_robust = (framing.fill * s / extent_x).min(framing.fill * s / extent_y);
        let k_hard =
            (NO_CLIP * s / (fx_hi - fx_lo).max(1e-6)).min(NO_CLIP * s / (fy_hi - fy_lo).max(1e-6));
        let k = k_robust.min(k_hard);

        // Centre the **mass**, not the union of the two boxes: the strays are
        // composition, and letting them drag the frame leaves the dense knot
        // jammed against an edge (the prototype's ninth failure). The clamp
        // below is what keeps the strays on the page.
        let mid_x = (x_lo + x_hi) * 0.5;
        let mid_y = (y_lo + y_hi) * 0.5;
        let mut cx = framing.centre.0 * s - mid_x * k;
        let mut cy = framing.centre.1 * s + mid_y * k;

        // …then slide the whole frame until the full extent is inside the
        // margin. The preferred centre is only a preference.
        let margin = (1.0 - NO_CLIP) * 0.5 * s;
        let (bx_lo, bx_hi) = (cx + fx_lo * k, cx + fx_hi * k);
        if bx_lo < margin {
            cx += margin - bx_lo;
        } else if bx_hi > s - margin {
            cx -= bx_hi - (s - margin);
        }
        // Screen y is negated, so the full box maps to `cy − fy_hi·k` upward.
        let (by_lo, by_hi) = (cy - fy_hi * k, cy - fy_lo * k);
        if by_lo < margin {
            cy += margin - by_lo;
        } else if by_hi > s - margin {
            cy -= by_hi - (s - margin);
        }

        View {
            centre,
            right,
            up,
            forward,
            k,
            cx,
            cy,
            focal,
            depth_lo,
            depth_hi,
        }
    }

    /// World point → `(x, y, depth fraction, perspective scale)`.
    pub(super) fn project(&self, p: V3) -> (f64, f64, f64, f64) {
        let d = sub(p, self.centre);
        let z = dot(d, self.forward);
        let s = self.focal / (self.focal + z).max(1e-3);
        let x = self.cx + dot(d, self.right) * self.k * s;
        let y = self.cy - dot(d, self.up) * self.k * s;
        let t = ((z - self.depth_lo) / (self.depth_hi - self.depth_lo).max(1e-9)).clamp(0.0, 1.0);
        (x, y, t, s)
    }

    /// World → pixels, before perspective. The gauge every on-screen length is
    /// quoted through.
    pub(super) fn scale(&self) -> f64 {
        self.k
    }

    /// The three camera axes: right, up, forward.
    #[cfg(test)]
    pub(super) fn axes(&self) -> [V3; 3] {
        [self.right, self.up, self.forward]
    }

    /// The flock's centroid in world space.
    #[cfg(test)]
    pub(super) fn centroid(&self) -> V3 {
        self.centre
    }
}

/// Third moment of the flock's positions along `axis`, about `centre`.
///
/// Positive means the bulk sits low on the axis with a tail running high —
/// exactly the murmuration's own dense-knot-plus-stream shape, which is why it
/// is the statistic that decides which way is up.
pub(super) fn skew(pos: &[V3], centre: V3, axis: V3) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let n = pos.len() as f64;
    if n < 3.0 {
        return 0.0;
    }
    let mut m2 = 0.0;
    let mut m3 = 0.0;
    for p in pos {
        let t = dot(sub(*p, centre), axis);
        m2 += t * t;
        m3 += t * t * t;
    }
    let variance = m2 / n;
    if variance < 1e-12 {
        return 0.0;
    }
    (m3 / n) / (variance * variance.sqrt())
}

/// `[lo, hi]` with `fraction` of the population trimmed from each tail.
///
/// Sorts by value, which is a float comparison — but of a `Vec` whose contents
/// are a deterministic function of the flock, with `partial_cmp` falling back
/// to `Equal` so a NaN cannot make the order depend on the sort's pivot
/// choices.
pub(super) fn robust_span(values: &mut [f64], fraction: f64) -> (f64, f64) {
    if values.is_empty() {
        return (0.0, 1.0);
    }
    values.sort_unstable_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal));
    let n = values.len();
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let cut = ((n as f64) * fraction) as usize;
    let lo = values[cut.min(n - 1)];
    let hi = values[n - 1 - cut.min(n - 1)];
    if hi <= lo {
        (values[0], values[n - 1].max(values[0] + 1e-6))
    } else {
        (lo, hi)
    }
}
