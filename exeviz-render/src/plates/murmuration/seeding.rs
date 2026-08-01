//! Every indexed draw this plate makes, in one place, with disjoint ranges
//! (design §6.3).
//!
//! §6.3's noise is *indexed*, and an index is a **name**: two quantities that
//! ask for the same index get the same number, for ever, on every subject. So
//! the index space is a namespace and it is enumerated here rather than spelled
//! out at the call sites.
//!
//! # The defect this replaces
//!
//! The prototype computed its indices inline and collided in two places:
//!
//! * bird `i`'s position jitter used `4i + 101…104` and bird `i`'s velocity
//!   jitter `4i + 201…203`, so **bird `i + 25`'s position jitter is bird `i`'s
//!   velocity jitter** — the same three numbers, in the same order;
//! * wind mode `m` used `7m + 1…7`, `7m + 11` and `7m + 13`, so mode 0's phase
//!   (`11`) is mode 1's wave-vector `x` (`7 + 4`), and mode 1's amplitude
//!   (`20`) is mode 2's wave-vector `z` (`14 + 6`).
//!
//! Neither is non-determinism — the same sidecar still renders the same
//! pixels — and neither is visible in a finished picture. Both are a plate
//! quietly claiming two independent draws where it has one, which is the kind
//! of thing that becomes a real correlation the moment someone reuses the
//! range. [`Draw::index`] makes the ranges disjoint by construction and
//! `every_noise_draw_has_its_own_index` walks the whole reachable space and
//! asserts it.

use crate::seed::LayerNoise;

/// Which family of draws an index belongs to.
///
/// The variants carry their own bounds: 16 slots per wind mode, 8 per bird,
/// three for the swirl axis, six for the shear frame, two for the glow centre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Draw {
    /// One of the five seeded shear-wave modes (`"sky"`).
    Wind {
        /// Mode, `< 5`.
        mode: u64,
        /// Slot, `< 16`.
        slot: u64,
    },
    /// The swirl axis (`"sky"`), three components.
    Swirl {
        /// Slot, `< 3`.
        slot: u64,
    },
    /// The shear frame (`"sky"`), six components.
    Shear {
        /// Slot, `< 6`.
        slot: u64,
    },
    /// The glow centre (`"sky"`), two components.
    Glow {
        /// Slot, `< 2`.
        slot: u64,
    },
    /// One bird's initial condition (`"flock"`), eight slots.
    Bird {
        /// Bird index, in address order.
        bird: u64,
        /// Slot, `< 8`.
        slot: u64,
    },
}

/// Slots per wind mode.
pub(super) const WIND_SLOTS: u64 = 16;

/// Slots per bird.
pub(super) const BIRD_SLOTS: u64 = 8;

/// Base of the swirl range.
const SWIRL_BASE: u64 = 1_000;

/// Base of the shear range.
const SHEAR_BASE: u64 = 2_000;

/// Base of the glow range.
const GLOW_BASE: u64 = 3_000;

/// Base of the per-bird range.
///
/// `1 << 32`, which is above every field-sized range and leaves room for
/// `8 × u32::MAX` bird slots below `u64::MAX` — so the arithmetic cannot wrap
/// however many functions a hand-edited sidecar claims.
const BIRD_BASE: u64 = 1 << 32;

impl Draw {
    /// This draw's index, in a range disjoint from every other family's.
    pub(super) fn index(self) -> u64 {
        match self {
            Draw::Wind { mode, slot } => mode * WIND_SLOTS + slot,
            Draw::Swirl { slot } => SWIRL_BASE + slot,
            Draw::Shear { slot } => SHEAR_BASE + slot,
            Draw::Glow { slot } => GLOW_BASE + slot,
            Draw::Bird { bird, slot } => BIRD_BASE + bird * BIRD_SLOTS + slot,
        }
    }
}

/// One `[-1, 1)` draw (§6.3).
pub(super) fn signed(noise: LayerNoise, draw: Draw) -> f64 {
    noise.signed(draw.index())
}

/// One `[0, 1)` draw (§6.3).
pub(super) fn unit(noise: LayerNoise, draw: Draw) -> f64 {
    noise.unit(draw.index())
}
