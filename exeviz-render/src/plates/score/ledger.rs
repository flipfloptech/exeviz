//! The permit a notehead needs — **the engraver/composer boundary in code**.
//!
//! §7.13's central invariant is that the engraver makes typographic decisions
//! only: *"It may not choose a pitch, a duration, an onset, a dynamic or an
//! instrument."* Two halves of that are the compiler's already — the engraver
//! is handed a `&Score` and never a `&mut` one, and it never sees the
//! `Features` the model was built from. This module is the third: **a notehead
//! cannot be drawn without a [`Notehead`], and a [`Notehead`] can only be
//! obtained from [`Ledger::claim`], which reads one [`Event`] of the model and
//! yields exactly one permit per pitch in it.**
//!
//! Two consequences, and it is worth being precise about which is structural
//! and which is a test, because a structural guarantee that is *also* asserted
//! is a vacuous test:
//!
//! * **"and invented none" is structural.** [`Notehead`]'s fields are private
//!   to this module and it has no public constructor, so there is no way to
//!   spell a notehead the model does not contain — and since review,
//!   [`Pen::notehead`](super::glyphs::Pen::notehead) computes the centre's `y`
//!   from [`Notehead::position`] itself rather than taking one, so the
//!   engraver cannot put a claimed note at an unclaimed height either. Both
//!   attacks are compiled in the plate's module documentation, with the two
//!   compiler errors they produce.
//! * **"the engraver drew every note" is not**, and that is what
//!   `the_engraver_drew_every_note_the_model_holds` measures: a bar the layout
//!   dropped, a system that overflowed, an event skipped by a `continue` all
//!   leave the model's pitch unclaimed, and the ledger is then *short*. The
//!   ledger is the record §11.12 item 2 compares against the model.
//!
//! The recording happens in `claim` rather than at the fill, which is the one
//! seam this design leaves: an engraver that claimed a permit and dropped it
//! would over-report. `every_notehead_glyph_is_a_permit_or_the_metronome`
//! closes it from the other side, by reconciling the glyphs the pen actually
//! filled against this record plus the single notehead the title block is
//! allowed — the count that was missing when review called `metronome_note`
//! beside every note and nothing moved.

use crate::score::model::{Event, Pos};

/// One notehead the engraver was permitted to draw, and therefore drew.
///
/// The record §11.12 item 2 compares against the model, event for event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct DrawnNote {
    /// Bar number, as printed.
    pub bar: u32,
    /// Stave index, top to bottom.
    pub stave: usize,
    /// Ticks from the start of the bar.
    pub onset: u32,
    /// Notated length in ticks.
    pub dur: u32,
    /// Staff position — diatonic steps from the middle line.
    pub position: Pos,
}

/// One dynamic the engraver placed, and what it had to clear.
///
/// The same idea as [`DrawnNote`] one layer up: the engraver records the
/// placement it chose so that "the mark clears the music" is a measurement
/// over a real page rather than a re-implementation of the rule in a test.
/// §7.13's clamp is the reason it exists — review found dynamics sitting on
/// noteheads and beams at a fixed offset.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedDynamic {
    /// Bar number, as printed.
    pub bar: u32,
    /// Stave index, top to bottom.
    pub stave: usize,
    /// The stave's middle line, in pixels.
    pub mid: f64,
    /// One staff space, in pixels.
    pub sp: f64,
    /// The baseline the mark was set on.
    pub baseline: f64,
    /// The lowest ink the mark had to clear, over its own x span.
    pub floor: f64,
    /// The same, at the **head of the bar** — where the retracted placement
    /// put every mark unconditionally. Recorded so the control the repair is
    /// measured against is the page's own geometry rather than a second
    /// implementation of it.
    pub head_floor: f64,
    /// How many steps to the right the mark took to find room; `0` is the head
    /// of the bar.
    pub steps: u32,
}

/// Which notehead a duration is drawn with. A *typographic* decision, which is
/// why it lives here and not in the model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Head {
    /// Crotchet and shorter: solid.
    Black,
    /// Minim: an open ring.
    Half,
    /// Semibreve: a wider open ring, and no stem.
    Whole,
}

impl Head {
    /// The head a notated duration takes, in ticks (one tick = a semiquaver).
    #[must_use]
    pub fn for_duration(dur: u32) -> Self {
        match dur {
            8 | 12 => Head::Half,
            dur if dur >= 16 => Head::Whole,
            _ => Head::Black,
        }
    }

    /// Does this value take a stem? A semibreve does not.
    #[must_use]
    pub fn stemmed(self) -> bool {
        !matches!(self, Head::Whole)
    }
}

/// **The permit.** One claimed pitch of one model event.
///
/// No public constructor and no public fields: [`Ledger::claim`] is the only
/// way to obtain one, and [`Pen::notehead`](super::glyphs::Pen::notehead) is
/// the only thing that consumes one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Notehead {
    position: Pos,
    dur: u32,
    dotted: bool,
}

impl Notehead {
    /// The staff position the model gave this note — the only vertical
    /// placement the engraver may use for it.
    #[must_use]
    pub fn position(self) -> Pos {
        self.position
    }

    /// The glyph this duration takes.
    #[must_use]
    pub fn shape(self) -> Head {
        Head::for_duration(self.dur)
    }

    /// The notated duration, in ticks.
    #[must_use]
    pub fn dur(self) -> u32 {
        self.dur
    }

    /// Does the value carry an augmentation dot? Dotted values are the ones
    /// that are one and a half times a plain value: 3, 6, 12 ticks.
    #[must_use]
    pub fn dotted(self) -> bool {
        self.dotted
    }
}

/// Every notehead the engraver has claimed, in claim order, and every dynamic
/// it has placed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ledger {
    drawn: Vec<DrawnNote>,
    dynamics: Vec<PlacedDynamic>,
}

impl Ledger {
    /// An empty ledger.
    #[must_use]
    pub fn new() -> Self {
        Ledger::default()
    }

    /// Claim every pitch of one model event, recording each.
    ///
    /// The returned permits are in the event's own pitch order, and there is
    /// exactly one per pitch — so the *count* of noteheads on the page is the
    /// model's count by construction, and only their *placement* is the
    /// engraver's.
    pub fn claim(&mut self, bar: u32, stave: usize, event: &Event) -> Vec<Notehead> {
        event
            .pitches
            .iter()
            .map(|&position| {
                self.drawn.push(DrawnNote {
                    bar,
                    stave,
                    onset: event.onset,
                    dur: event.dur,
                    position,
                });
                Notehead {
                    position,
                    dur: event.dur,
                    dotted: matches!(event.dur, 3 | 6 | 12),
                }
            })
            .collect()
    }

    /// Record where a dynamic was set and what it cleared.
    pub fn place(&mut self, placed: PlacedDynamic) {
        self.dynamics.push(placed);
    }

    /// The dynamics placed so far, in placement order.
    #[must_use]
    pub fn dynamics(&self) -> &[PlacedDynamic] {
        &self.dynamics
    }

    /// The record, sorted into a total order on values so that two runs of the
    /// same score compare equal whatever order the systems were drawn in.
    #[must_use]
    pub fn finish(mut self) -> (Vec<DrawnNote>, Vec<PlacedDynamic>) {
        self.drawn.sort_unstable();
        (self.drawn, self.dynamics)
    }

    /// How many noteheads have been claimed so far.
    #[must_use]
    pub fn len(&self) -> usize {
        self.drawn.len()
    }

    /// Has nothing been claimed?
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.drawn.is_empty()
    }
}
