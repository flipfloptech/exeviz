//! The bath: analytic, exactly area-preserving operations with closed-form
//! inverses (design §7.12).
//!
//! > **Nothing here is a raster being pushed around.** The sheet is a pure
//! > function of a point, evaluated by **inverse mapping**: given an output
//! > point, undo the entire history of the bath backwards until something
//! > claims the point.
//!
//! Two ingredients, and both are exactly area preserving with a closed-form
//! inverse — which is the whole reason the veins stay razor sharp:
//!
//! * a **[`Drop`]** of radius `R` at `c` moves every point outward along its
//!   own radius, `r ↦ √(r² + R²)`, inverse `r' ↦ √(r'² − R²)`. Nobody draws
//!   the concentric suminagashi ring: drop *n* pushes drop *n−1* into an
//!   annulus of its own area.
//! * a **shear** ([`Gesture::Shear`]) is `p' = p + T·f(p·N)` with `T ⟂ N`.
//!   Because `T` is perpendicular to `N` the displacement never changes
//!   `p·N`, so the inverse is `p = p' − T·f(p'·N)` for *any* `f` whatsoever.
//!
//! That single observation is what buys the whole tool rack — the stylus, the
//! rake, the comb and the wave are one [`Profile`] enum — and it is the reason
//! this module has no tool that is not a shear except the one that is a
//! rotation ([`Gesture::Vortex`], the nightingale's nest), where the angle
//! depends only on the radius so `r` is preserved and the inverse is the
//! negated rotation.
//!
//! # Both directions are public, because the inverse is the inverse *of*
//! something
//!
//! [`Drop::forward`] and [`Gesture::forward`] are never called on a rendering
//! path: the plate only ever walks backwards. They are here because the two
//! claims this module makes — *exactly* area preserving, *exact* closed-form
//! inverse — are testable rather than assertable, and a test that cannot spell
//! the forward map can only re-state the inverse in its own words. What the
//! suite does with them is measure: `|det J − 1|` by central differences on
//! both maps, the shoelace area of a mapped ring against its preimage, and
//! `inverse ∘ forward` against the identity in ULPs (§11.8.1 rule 1).
//!
//! # Everything here is IEEE-exact or `libm`
//!
//! `sqrt`, `floor` and `abs` stay on hardware (§10.11); `sin` and `cos` go
//! through pure-Rust `libm` (§10 mechanism 11). There is no convergence loop
//! anywhere in this file — [`Profile::bias`] is a fixed 512-point quadrature,
//! which is a constant, not an iteration to a tolerance.

use exeviz_core::features::ByteClass;

/// One pigment drop on the bath — the Lu–Jaffer–Witkin displacement (§7.12).
///
/// The disc itself is the *claim*: walking backwards, a point either lies
/// inside it (and this drop's colour is the answer) or it is contracted and
/// the walk continues. Deliberately lean — three `f64` and no colour — because
/// the per-pixel walk is `O(drops)` and this struct is what it streams
/// (§7.12's cost paragraph); the pigment lives in [`Bath::palette`], indexed
/// by the id [`Bath::sample`] returns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drop {
    /// Centre, in sheet coordinates (the visible square is `[0, 1]²`).
    pub cx: f64,
    /// Centre, in sheet coordinates.
    pub cy: f64,
    /// `R²` — squared, because every use of it is squared.
    pub r2: f64,
}

impl Drop {
    /// A drop of radius `radius` at `(cx, cy)`.
    #[must_use]
    pub fn new(cx: f64, cy: f64, radius: f64) -> Self {
        Drop {
            cx,
            cy,
            r2: radius * radius,
        }
    }

    /// This drop's radius.
    #[must_use]
    pub fn radius(self) -> f64 {
        self.r2.sqrt()
    }

    /// The forward displacement: `r ↦ √(r² + R²)` along the point's own radius.
    ///
    /// Exactly area preserving — the Jacobian determinant is `(r'/r)·(dr'/dr)`
    /// and `dr'/dr = r/r'`, so it is `1` identically. **Not called by the
    /// renderer**: see the module docs on why both directions are public.
    ///
    /// The centre itself has no direction to move along, so it maps to the
    /// ring at angle zero. That is a convention on a measure-zero set and the
    /// only point where [`Drop::inverse`] is not its inverse (the inverse of
    /// every ring point is the centre, and a ring is not a point).
    #[must_use]
    pub fn forward(self, x: f64, y: f64) -> (f64, f64) {
        let (dx, dy) = (x - self.cx, y - self.cy);
        let r2 = dx * dx + dy * dy;
        if r2 == 0.0 {
            return (self.cx + self.radius(), self.cy);
        }
        let grow = ((r2 + self.r2) / r2).sqrt();
        (self.cx + dx * grow, self.cy + dy * grow)
    }

    /// The closed-form inverse, or `None` when the point is *inside* the disc
    /// — which is this drop claiming it.
    ///
    /// `r' ↦ √(r'² − R²)`, written as a contraction by `√(1 − R²/r'²)` so the
    /// direction comes out of the same subtraction as the length.
    #[must_use]
    pub fn inverse(self, x: f64, y: f64) -> Option<(f64, f64)> {
        let (dx, dy) = (x - self.cx, y - self.cy);
        let r2 = dx * dx + dy * dy;
        if r2 <= self.r2 {
            return None;
        }
        let shrink = (1.0 - self.r2 / r2).sqrt();
        Some((self.cx + dx * shrink, self.cy + dy * shrink))
    }
}

/// Samples in a shear's mean-displacement quadrature (§7.12).
///
/// §12.3 lists this as one of the plate's fixed counts: **512-point
/// quadrature**, a constant by quadrature rather than a convergence loop.
pub const QUADRATURE: u32 = 512;

/// Lower end of the quadrature's interval, in sheet units.
///
/// The interval is the sheet plus the overscan a hard drag can pull in from —
/// a mean taken over `[0, 1]` alone would leave the part of the bath that
/// arrives from outside unaccounted for, which is the same defect as not
/// subtracting the mean at all, one octave quieter.
pub const QUAD_FROM: f64 = -0.8;

/// Upper end of the quadrature's interval, in sheet units.
pub const QUAD_TO: f64 = 1.8;

/// The displacement profile of a shear, as a function of the coordinate
/// **perpendicular** to the drag (§7.12).
///
/// Every tool in the rack is one of these three, and the reason they can be is
/// the shear identity: `p' = p + T·f(p·N)` with `T ⟂ N` is invertible for any
/// `f` at all, so a tine profile costs nothing in exactness.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Profile {
    /// A single stylus tine: `A·λ / (|s − s₀| + λ)`.
    ///
    /// `λ` is the softness: small is a hard-edged stroke, large is a broad
    /// pull. §7.12's fourth quality rule is about this number.
    Tine {
        /// Where the tine is, along the drag-normal axis.
        s0: f64,
        /// `A`, the amplitude, in sheet units. Signed: the sign is which way
        /// the stylus was pulled.
        amp: f64,
        /// `λ`, the kernel softness, in sheet units.
        lam: f64,
    },
    /// The rake and the comb: **an infinite periodic row** of the same tine
    /// kernel, period `step`, phase `s0`.
    ///
    /// §7.12: "a real rake is *wider than the bath*, so the rake here is
    /// infinite and periodic, which both evens the composition and is cheaper
    /// than a finite one". Evaluated in O(1) by folding `s` into one period,
    /// which makes the profile **exactly** periodic — the tool this plate
    /// rakes with *is* that periodic profile.
    ///
    /// The prototype's comment justified the fold by saying "the neighbouring
    /// tines' tails sum to a constant, and a constant is a translation".
    /// Measured, they do not: against an explicit 41-tine rake the difference
    /// varies by **8% of the tine amplitude** within one period
    /// (`the_comb_is_an_infinite_periodic_rake`), because a `1/|s|` kernel's
    /// tails fall off too slowly for that. So the folded rake is a slightly
    /// harder-edged infinite rake rather than an approximation of a softer
    /// one — which is what ships, and which is all §7.12 asks for: it
    /// specifies the fold, not the tails.
    Comb {
        /// Phase along the drag-normal axis.
        s0: f64,
        /// Tine pitch, in sheet units.
        step: f64,
        /// Amplitude, in sheet units. Signed.
        amp: f64,
        /// Kernel softness, in sheet units.
        lam: f64,
    },
    /// A smooth transverse wave: `A·sin(k·s + φ)`.
    Wave {
        /// Amplitude, in sheet units.
        amp: f64,
        /// Angular wavenumber, in radians per sheet.
        k: f64,
        /// Phase, in radians.
        phase: f64,
    },
}

impl Profile {
    /// The displacement this profile asks for at drag-normal coordinate `s`.
    #[must_use]
    pub fn eval(self, s: f64) -> f64 {
        match self {
            Profile::Tine { s0, amp, lam } => amp * lam / ((s - s0).abs() + lam),
            Profile::Comb { s0, step, amp, lam } => {
                // Fold into one period: `frac` is the signed distance to the
                // nearest tine, in periods.
                let t = (s - s0) / step;
                let frac = t - (t + 0.5).floor();
                amp * lam / ((frac * step).abs() + lam)
            }
            Profile::Wave { amp, k, phase } => amp * libm::sin(k * s + phase),
        }
    }

    /// Mean displacement over the sheet, on a fixed [`QUADRATURE`]-point grid.
    ///
    /// > A hard-pulled rake also translates the bath, which would slide the
    /// > composition off the sheet, so each shear subtracts its own mean,
    /// > sampled on a fixed 512-point grid — a constant by quadrature, not a
    /// > convergence loop.
    ///
    /// Midpoint rule, so the samples are symmetric in the interval and no
    /// endpoint is counted twice. The accumulation order is the sample order
    /// and is therefore the same on every run and every triple (§10
    /// mechanism 3).
    #[must_use]
    pub fn bias(self) -> f64 {
        let mut sum = 0.0;
        for i in 0..QUADRATURE {
            let t = (f64::from(i) + 0.5) / f64::from(QUADRATURE);
            sum += self.eval(QUAD_FROM + (QUAD_TO - QUAD_FROM) * t);
        }
        sum / f64::from(QUADRATURE)
    }
}

/// One marbling gesture. All are exactly area preserving and exactly
/// invertible (§7.12).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Gesture {
    /// Drag along the unit vector `T`, profiled by the perpendicular
    /// coordinate `p·N`. The stylus, the rake, the comb and the wave are all
    /// this; [`Gesture::shear`] is the constructor that keeps `T ⟂ N` true by
    /// construction.
    Shear {
        /// Drag direction, x.
        tx: f64,
        /// Drag direction, y.
        ty: f64,
        /// Drag normal, x. Perpendicular to `T`, which is what makes the
        /// inverse exact.
        nx: f64,
        /// Drag normal, y.
        ny: f64,
        /// The tool.
        profile: Profile,
        /// [`Profile::bias`], subtracted so a hard drag stretches the bath
        /// without sliding it off the sheet.
        bias: f64,
    },
    /// A localised swirl — *bülbül yuvası*, the nightingale's nest.
    ///
    /// Rotation by `A/(1 + r²/σ²)`, an angle that depends only on the radius,
    /// so every point keeps its distance from the centre and the inverse is
    /// the negated rotation. §7.12: a stylus pulled straight through a
    /// bullseye makes a valentine; this makes a peacock eye.
    Vortex {
        /// Centre, x.
        cx: f64,
        /// Centre, y.
        cy: f64,
        /// Peak rotation at the centre, in radians. Signed.
        amp: f64,
        /// `σ²` — the squared radius at which the rotation is half its peak.
        sigma2: f64,
    },
}

impl Gesture {
    /// A shear dragging along `angle`, profiled across it — the constructor
    /// that makes `T ⟂ N` a property of the type rather than of the caller.
    ///
    /// `N` is `T` rotated a quarter turn, so `T·N = 0` exactly (the two
    /// products cancel bit for bit: `cos·(−sin) + sin·cos`), which is the
    /// hypothesis the exact inverse rests on. The bias is computed here, once
    /// per gesture, and never in the per-pixel loop.
    #[must_use]
    pub fn shear(angle: f64, profile: Profile) -> Self {
        let (tx, ty) = (libm::cos(angle), libm::sin(angle));
        Gesture::Shear {
            tx,
            ty,
            nx: -ty,
            ny: tx,
            profile,
            bias: profile.bias(),
        }
    }

    /// The gesture, applied forwards — what the marbler's hand did.
    ///
    /// **Not called by the renderer** (module docs): the sheet is evaluated by
    /// undoing history, and this exists so that history can be checked against
    /// its own undoing.
    #[must_use]
    pub fn forward(self, x: f64, y: f64) -> (f64, f64) {
        match self {
            Gesture::Shear {
                tx,
                ty,
                nx,
                ny,
                profile,
                bias,
            } => {
                let u = profile.eval(x * nx + y * ny) - bias;
                (x + tx * u, y + ty * u)
            }
            Gesture::Vortex {
                cx,
                cy,
                amp,
                sigma2,
            } => rotate_about(x, y, cx, cy, amp, sigma2, 1.0),
        }
    }

    /// The gesture, undone — the only direction the renderer walks.
    #[must_use]
    pub fn inverse(self, x: f64, y: f64) -> (f64, f64) {
        match self {
            Gesture::Shear {
                tx,
                ty,
                nx,
                ny,
                profile,
                bias,
            } => {
                // `p·N` is unchanged by the forward map, so this evaluates `f`
                // at exactly the argument the forward map used — which is why
                // the inverse is exact for *any* `f`.
                let u = profile.eval(x * nx + y * ny) - bias;
                (x - tx * u, y - ty * u)
            }
            Gesture::Vortex {
                cx,
                cy,
                amp,
                sigma2,
            } => rotate_about(x, y, cx, cy, amp, sigma2, -1.0),
        }
    }
}

/// The vortex's rotation, in either direction (`sign` = ±1).
///
/// One function for both directions, so the inverse cannot drift from the
/// forward map by a sign convention: the angle is computed once, from a radius
/// the rotation itself preserves.
fn rotate_about(x: f64, y: f64, cx: f64, cy: f64, amp: f64, sigma2: f64, sign: f64) -> (f64, f64) {
    let (dx, dy) = (x - cx, y - cy);
    let r2 = dx * dx + dy * dy;
    let theta = sign * amp / (1.0 + r2 / sigma2);
    let (sn, cs) = (libm::sin(theta), libm::cos(theta));
    (cx + dx * cs - dy * sn, cy + dx * sn + dy * cs)
}

/// One thing the marbler did, in the order it was done (§7.12).
///
/// > **Events, not layers.** Drops and gestures live in one ordered list,
/// > because the craft interleaves them: a flower floated on a finished ground
/// > is still round while everything under it has been drawn out into veins,
/// > and that only works if the throw can happen *after* the combing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    /// A drop of pigment thrown onto the bath.
    Throw(Drop),
    /// A gesture drawn through it.
    Move(Gesture),
}

/// What one drop is made of — everything about a drop that is *not* geometry.
///
/// Parallel to the throws rather than inside [`Drop`], so the per-pixel walk
/// streams 24 bytes a drop instead of 40 and the colour is looked up once, at
/// the end, for the one drop that claimed the point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pigment {
    /// The sRGB the drop paints.
    pub rgb: [u8; 3],
    /// Which of the dye box's six dyes it was mixed from (§7.12).
    pub dye: usize,
    /// The byte class that chose the dye, or `None` for a flower's petal —
    /// which is placed by a function's rank rather than by a byte range.
    pub class: Option<ByteClass>,
}

/// Sentinel for "this point never touched pigment": the size itself.
pub const NO_DROP: u32 = u32::MAX;

/// The finished bath: one ordered event list, and the pigment each throw laid.
#[derive(Debug, Clone, PartialEq)]
pub struct Bath {
    /// Every throw and every gesture, in the order the marbler made them.
    pub events: Vec<Event>,
    /// The size — the colour of a point no drop ever claimed.
    pub bath_rgb: [u8; 3],
    /// One entry per [`Event::Throw`], in throw order: the id [`Bath::sample`]
    /// returns indexes this.
    pub palette: Vec<Pigment>,
}

impl Bath {
    /// Assemble a bath from an ordered event list and its pigments.
    ///
    /// # Panics
    /// In a debug build, when the pigment list is not one entry per throw —
    /// the two are built together and an id would otherwise index the wrong
    /// colour.
    #[must_use]
    pub fn new(events: Vec<Event>, palette: Vec<Pigment>, bath_rgb: [u8; 3]) -> Self {
        debug_assert_eq!(
            palette.len(),
            events
                .iter()
                .filter(|event| matches!(event, Event::Throw(_)))
                .count(),
            "one pigment per throw, in throw order"
        );
        Bath {
            events,
            bath_rgb,
            palette,
        }
    }

    /// How many drops were thrown.
    #[must_use]
    pub fn drops(&self) -> usize {
        self.palette.len()
    }

    /// How many gestures were drawn — §7.12's nineteen.
    #[must_use]
    pub fn gestures(&self) -> usize {
        self.events
            .iter()
            .filter(|event| matches!(event, Event::Move(_)))
            .count()
    }

    /// Which drop shows at sheet point `(x, y)` — **the whole plate, for one
    /// point**.
    ///
    /// The history, undone backwards: each gesture is inverted, and each drop
    /// asked whether the point started inside it. The first drop that claims
    /// the point wins, because it was the last one thrown over it.
    ///
    /// Returns [`NO_DROP`] when the point reaches the beginning of the list
    /// without being claimed — bare size.
    #[must_use]
    pub fn sample(&self, x: f64, y: f64) -> u32 {
        let (mut x, mut y) = (x, y);
        // Counted down as the walk goes, so the id is the drop's position
        // among *drops* rather than among events.
        #[allow(clippy::cast_possible_truncation)]
        let mut id = self.palette.len() as u32;
        for event in self.events.iter().rev() {
            match event {
                Event::Move(gesture) => {
                    let next = gesture.inverse(x, y);
                    x = next.0;
                    y = next.1;
                }
                Event::Throw(drop) => {
                    id -= 1;
                    match drop.inverse(x, y) {
                        None => return id,
                        Some((nx, ny)) => {
                            x = nx;
                            y = ny;
                        }
                    }
                }
            }
        }
        NO_DROP
    }

    /// The colour of a sampled id — the size, for [`NO_DROP`].
    #[must_use]
    pub fn rgb(&self, id: u32) -> [u8; 3] {
        self.pigment(id).map_or(self.bath_rgb, |ink| ink.rgb)
    }

    /// The pigment of a sampled id, or `None` for bare size.
    #[must_use]
    pub fn pigment(&self, id: u32) -> Option<&Pigment> {
        if id == NO_DROP {
            None
        } else {
            self.palette.get(id as usize)
        }
    }
}
