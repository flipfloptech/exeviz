//! Proportional justified spacing — the one piece of typography the *planner*
//! also needs, because how much music a page holds decides how much music
//! there is (§13.5).
//!
//! > Every stave of a system shares one x-axis built from the union of onsets
//! > across the system, spaced `2.35 · ticks^0.42` staff spaces plus room in
//! > front of an accidental; bar widths are then scaled to fill the system.
//! > That is why bars are all different widths and why a chord lines up with
//! > the note underneath it. (§7.13)
//!
//! The exponent is the whole law: engraved spacing is strongly **sub-linear**,
//! so a minim is not eight times a semiquaver's width. At the shipped
//! constants a semiquaver gap earns 2.35 sp and a semibreve 7.68 —
//! 3.27× the space for 16× the duration
//! (`the_spacing_law_is_sub_linear_and_that_is_what_the_exponent_buys`).

use super::model::{Bar, Score};

/// Space given to the shortest gap, in staff spaces.
pub const SPACE_BASE: f64 = 2.35;
/// Exponent of the duration → space law (§7.13).
pub const SPACE_EXP: f64 = 0.42;
/// Space after a barline before the first note.
pub const LEFT_PAD: f64 = 1.15;
/// Space after the last note before the barline.
pub const RIGHT_PAD: f64 = 0.85;
/// Extra space in front of an onset that carries an accidental (§7.13's "plus
/// room in front of an accidental").
pub const ACCIDENTAL_PAD: f64 = 1.0;

/// The space one gap of `ticks` earns, in staff spaces.
#[must_use]
pub fn space_for(ticks: u32) -> f64 {
    SPACE_BASE * libm::pow(f64::from(ticks.max(1)), SPACE_EXP)
}

/// One bar's x-axis: `(tick, offset in staff spaces)` for every onset **any**
/// stave of the system uses, and the bar's total width.
///
/// Every stave shares this axis, which is why a chord lines up with the note
/// underneath it.
#[must_use]
pub fn measure(bar: &Bar, bar_ticks: u32) -> (Vec<(u32, f64)>, f64) {
    let mut onsets: Vec<u32> = Vec::new();
    let mut accidental_at: Vec<u32> = Vec::new();
    for voice in &bar.voices {
        for event in &voice.events {
            if !onsets.contains(&event.onset) {
                onsets.push(event.onset);
            }
            if event.accidental.is_some() && !accidental_at.contains(&event.onset) {
                accidental_at.push(event.onset);
            }
        }
    }
    onsets.sort_unstable();
    let mut placed = Vec::with_capacity(onsets.len());
    let mut cursor = LEFT_PAD;
    if accidental_at.contains(&0) {
        cursor += ACCIDENTAL_PAD;
    }
    for (index, &onset) in onsets.iter().enumerate() {
        placed.push((onset, cursor));
        let next = onsets.get(index + 1).copied().unwrap_or(bar_ticks);
        let mut gap = space_for(next.saturating_sub(onset));
        if accidental_at.contains(&next) {
            gap += ACCIDENTAL_PAD;
        }
        cursor += gap;
    }
    (placed, cursor + RIGHT_PAD)
}

/// How many of `bars` a system of `width_sp` staff spaces naturally holds.
///
/// The two tolerances are the engraver's: a bar may overhang by 6% rather than
/// be pushed to the next system, and a system that is 92% full takes no more.
#[must_use]
pub fn bars_that_fit(bars: &[Bar], bar_ticks: u32, width_sp: f64, cap: usize) -> usize {
    let mut total = 0.0;
    let mut taken = 0;
    for bar in bars {
        let (_, width) = measure(bar, bar_ticks);
        if taken > 0 && total + width > width_sp * 1.06 {
            break;
        }
        total += width;
        taken += 1;
        if taken >= cap || total > width_sp * 0.92 {
            break;
        }
    }
    taken.max(1)
}

/// Mean bar width of a score, in staff spaces — a diagnostic the tests read.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn mean_bar_width(score: &Score) -> f64 {
    if score.bars.is_empty() {
        return 0.0;
    }
    let ticks = score.bar_ticks();
    let total: f64 = score.bars.iter().map(|bar| measure(bar, ticks).1).sum();
    total / score.bars.len() as f64
}
