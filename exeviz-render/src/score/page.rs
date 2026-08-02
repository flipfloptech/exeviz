//! Page geometry and the rastral solve, shared by the planner and the
//! engraver.
//!
//! The builder has to know how much music a page holds *before* it writes the
//! music — the page **is** the piece (§13.2), so the bar count is a musical
//! decision — and the engraver has to lay out exactly that. One set of
//! constants, quoted at the 2048² reference canvas and in staff spaces, serves
//! both, and neither may hold a second copy.
//!
//! # The rastral
//!
//! > The staff space itself is chosen like a rastral: **the plate solves for
//! > the largest number of systems that keeps the staves above a floor**, so a
//! > six-stave score prints smaller than a quartet and both fill the plate.
//! > (§7.13)
//!
//! [`staff_space`] is that solve, and it is arithmetic rather than a search: a
//! system of `staves` staves is `system_height_sp(staves)` staff spaces tall,
//! `systems` of them plus their gaps are `units` staff spaces, and the staff
//! space is `available_height() / units` — clamped above by [`SP_CEIL`], and
//! refused below [`SP_FLOOR`]. [`max_systems`] is the largest count the floor
//! still admits.

/// Left margin at the reference canvas; instrument names hang to its left.
pub const MARGIN_LEFT: f64 = 292.0;
/// Right margin.
pub const MARGIN_RIGHT: f64 = 158.0;
/// Top of the band the systems live in — the title block is above it.
pub const MUSIC_TOP: f64 = 452.0;
/// Bottom of that band — the plate number and the imprint are below it.
pub const MUSIC_BOTTOM: f64 = 1_896.0;
/// Middle-line to middle-line distance inside a system, in staff spaces.
pub const STAVE_PITCH_SP: f64 = 9.0;
/// Distance between one system's ink and the next's, in staff spaces.
pub const SYSTEM_GAP_SP: f64 = 9.0;
/// The smallest staff space the plate will print at, in reference pixels.
pub const SP_FLOOR: f64 = 6.4;
/// The largest. A short piece — a Largo of ten bars — is printed big, which is
/// what an engraver does with a page that has little music on it (§13.5).
pub const SP_CEIL: f64 = 13.5;
/// Most bars one system will take.
pub const MAX_BARS_PER_SYSTEM: usize = 9;
/// Fewest.
pub const MIN_BARS_PER_SYSTEM: usize = 3;
/// Most systems the page will consider.
pub const MAX_SYSTEMS: usize = 6;
/// Fewest.
pub const MIN_SYSTEMS: usize = 2;
/// The canvas every constant above is quoted at (§7.1's reference size).
const REFERENCE: f64 = 2_048.0;

/// Height available to the systems, at the reference canvas.
#[must_use]
pub fn available_height() -> f64 {
    MUSIC_BOTTOM - MUSIC_TOP
}

/// Width available to the systems, at the reference canvas.
#[must_use]
pub fn available_width() -> f64 {
    REFERENCE - MARGIN_LEFT - MARGIN_RIGHT
}

/// Vertical space one system needs, in staff spaces: the stave pitch between
/// its staves plus the two spaces above and below the outer ones.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn system_height_sp(staves: usize) -> f64 {
    (staves.max(1) - 1) as f64 * STAVE_PITCH_SP + 4.0
}

/// Staff spaces `systems` systems of `staves` staves occupy, gaps included.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn height_units(systems: usize, staves: usize) -> f64 {
    systems as f64 * system_height_sp(staves) + (systems.saturating_sub(1)) as f64 * SYSTEM_GAP_SP
}

/// The staff space `systems` systems of `staves` staves would be printed at,
/// or `None` when they would be smaller than [`SP_FLOOR`] (§7.13's rastral).
///
/// A six-stave score is printed smaller than a quartet so that both fill the
/// plate; a page with little music on it is printed at [`SP_CEIL`] rather than
/// at whatever height would fill it, because an engraver does not set a ten-bar
/// Largo in inch-high staves.
#[must_use]
pub fn staff_space(systems: usize, staves: usize) -> Option<f64> {
    let units = height_units(systems, staves);
    if units <= 0.0 {
        return None;
    }
    let sp = available_height() / units;
    if sp < SP_FLOOR {
        None
    } else {
        Some(sp.min(SP_CEIL))
    }
}

/// The most systems that fit at all, for a score of `staves` staves.
#[must_use]
pub fn max_systems(staves: usize) -> usize {
    (MIN_SYSTEMS..=MAX_SYSTEMS)
        .rev()
        .find(|&systems| staff_space(systems, staves).is_some())
        .unwrap_or(MIN_SYSTEMS)
}

/// Width of the clef, key signature and (first system only) time signature, in
/// staff spaces — the prefix every system's music starts after.
#[must_use]
pub fn prefix_sp(key: i32, first_system: bool) -> f64 {
    4.5 + 1.05 * f64::from(key.unsigned_abs()) + if first_system { 3.1 } else { 0.0 }
}

/// Width a system has for bars, in staff spaces, at the given staff space.
#[must_use]
pub fn music_width_sp(sp: f64, key: i32, first_system: bool) -> f64 {
    available_width() / sp - prefix_sp(key, first_system)
}
