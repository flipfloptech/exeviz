//! Three-vector arithmetic and a fixed-sweep symmetric eigensolver.
//!
//! Everything the flock and the camera need in 3-D, and nothing else. It is
//! plate-local rather than foundation code because nothing else in the tree
//! works in three dimensions: `field/` is a plane (§7.2.6), and a second
//! consumer is what would move this into it.
//!
//! Two determinism rules hold throughout (§10.11):
//!
//! * every transcendental goes through `libm` — `acos`, `cos`, `sin`, `fabs`
//!   here — while `+`, `-`, `*`, `/` and `sqrt` stay on hardware, because IEEE
//!   754 specifies them exactly;
//! * [`eigen_sym3`] runs a **fixed** number of Jacobi sweeps with no
//!   convergence test, so the work — and therefore the result — is the same for
//!   every input (§10 mechanism 4).

/// A 3-vector. An array rather than a struct: the component loops below read
/// better over one, and it costs no arithmetic.
pub(super) type V3 = [f64; 3];

#[inline]
pub(super) fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
pub(super) fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
pub(super) fn scale(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

#[inline]
pub(super) fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
pub(super) fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Euclidean length: `sqrt` of an exact sum of products, which is why `hypot`
/// is banned and this is not (§10.11).
#[inline]
pub(super) fn len(a: V3) -> f64 {
    dot(a, a).sqrt()
}

/// `a` scaled to unit length, or the zero vector when it has no direction.
///
/// The zero answer is deliberate: a caller that divides by a length has to
/// handle the degenerate case anyway, and returning an arbitrary axis would
/// invent a direction the data did not have.
#[inline]
pub(super) fn norm(a: V3) -> V3 {
    let length = len(a);
    if length > 1e-12 {
        scale(a, 1.0 / length)
    } else {
        [0.0, 0.0, 0.0]
    }
}

/// Rotate the unit vector `from` toward the unit vector `to` by at most
/// `max_angle` radians.
///
/// This is the bird's **agility** (§7.15): the integration limits the *heading
/// change* rather than the acceleration, because a boid that can turn freely
/// draws a scribble. The prototype's own third failure is the calibration —
/// 0.3 rad/step is 17° per step, which over a 12-step trail is 200° of curl
/// and renders as steel wool.
pub(super) fn turn_toward(from: V3, to: V3, max_angle: f64) -> V3 {
    let cosine = dot(from, to).clamp(-1.0, 1.0);
    let angle = libm::acos(cosine);
    if angle <= max_angle || angle < 1e-9 {
        return to;
    }
    // Gram–Schmidt the perpendicular component and slerp by exactly
    // `max_angle`, so the turn is a rotation in the plane the two span.
    let perpendicular = norm(sub(to, scale(from, cosine)));
    if len(perpendicular) < 1e-9 {
        return from;
    }
    norm(add(
        scale(from, libm::cos(max_angle)),
        scale(perpendicular, libm::sin(max_angle)),
    ))
}

/// Eigenvectors of a symmetric 3×3 matrix, largest eigenvalue first, as a
/// right-handed frame.
///
/// Cyclic Jacobi with **12 sweeps and no convergence test**: the work is the
/// same for every input, so the result cannot depend on a tolerance or on how
/// nearly degenerate the covariance happens to be (§10 mechanism 4). Twelve
/// sweeps of a 3×3 is 36 rotations, which is far past convergence for any
/// matrix — the residual off-diagonal mass is at the last bit — and costs
/// nothing at one call per render.
///
/// The handedness fix at the end is what stops the camera mirroring: an
/// eigenvector's sign is arbitrary, and a frame that happens to come out
/// left-handed would flip the picture end for end. Signing the two screen axes
/// from the flock's own skew is [`super::view`]'s job, not this function's.
pub(super) fn eigen_sym3(mut a: [[f64; 3]; 3]) -> [V3; 3] {
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..JACOBI_SWEEPS {
        for (p, q) in [(0usize, 1usize), (0, 2), (1, 2)] {
            let apq = a[p][q];
            if libm::fabs(apq) < 1e-18 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * apq);
            let t = if theta >= 0.0 {
                1.0 / (theta + (1.0 + theta * theta).sqrt())
            } else {
                -1.0 / (-theta + (1.0 + theta * theta).sqrt())
            };
            let c = 1.0 / (1.0 + t * t).sqrt();
            let s = t * c;
            // Three hand-rolled column loops: each reads *two* columns of the
            // same matrix and writes both, which no iterator form expresses
            // without a split borrow.
            #[allow(clippy::needless_range_loop)]
            for k in 0..3 {
                let akp = a[k][p];
                let akq = a[k][q];
                a[k][p] = c * akp - s * akq;
                a[k][q] = s * akp + c * akq;
            }
            #[allow(clippy::needless_range_loop)]
            for k in 0..3 {
                let apk = a[p][k];
                let aqk = a[q][k];
                a[p][k] = c * apk - s * aqk;
                a[q][k] = s * apk + c * aqk;
            }
            #[allow(clippy::needless_range_loop)]
            for k in 0..3 {
                let vkp = v[k][p];
                let vkq = v[k][q];
                v[k][p] = c * vkp - s * vkq;
                v[k][q] = s * vkp + c * vkq;
            }
        }
    }
    let mut order = [(a[0][0], 0usize), (a[1][1], 1), (a[2][2], 2)];
    // Three elements: a hand-rolled descending sort keeps the order total and
    // avoids a float comparator clippy would (rightly) squint at.
    for i in 0..3 {
        for j in (i + 1)..3 {
            if order[j].0 > order[i].0 {
                order.swap(i, j);
            }
        }
    }
    let mut out = [[0.0; 3]; 3];
    for (slot, (_, column)) in order.iter().enumerate() {
        out[slot] = norm([v[0][*column], v[1][*column], v[2][*column]]);
    }
    if dot(cross(out[0], out[1]), out[2]) < 0.0 {
        out[2] = scale(out[2], -1.0);
    }
    out
}

/// Jacobi sweeps [`eigen_sym3`] runs. Fixed, and therefore output-defining.
pub(super) const JACOBI_SWEEPS: u32 = 12;
