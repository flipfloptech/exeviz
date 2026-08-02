//! The musical model, and the one place a musical decision is made (§13).
//!
//! > **`Features → Score` is the single place any musical decision is made.**
//! > The engraver and the MIDI exporter are two projections of that one value,
//! > and neither may re-derive or invent anything musical.
//!
//! This module is the `Score` side of §13.1's invariant; the engraver is
//! [`crate::plates::score`], which reads a finished [`Score`] and decides
//! typography and nothing else.
//!
//! # What is here, and what is deliberately Phase C
//!
//! PR 24 is the page only, so this module ships exactly what the engraving
//! needs to consume (PR plan, Phase B/C):
//!
//! | here | later |
//! |---|---|
//! | [`model`] — §13.2's types, [`SCORE_VERSION`], [`model::midi_pitch`] | the note list with its gates and velocities, and the format-1 exporter (PR 25) |
//! | [`mod@build`] — `Features` → [`Score`], the four treatments | `--emit-score`, the `Score`'s JSON form and its digest (PR 25) |
//! | [`orchestration`] — the eight editions | the synthesisers, the soundfont and producer mode (PRs 26–27) |
//! | [`page`], [`spacing`] — the page shape the *planner* needs | — |
//!
//! [`model::midi_pitch`] is here rather than in PR 25 because §13.2 makes it
//! **the one place a written note becomes a pitch**, and a model that shipped
//! without it would invite the exporter to write a second one. Nothing on the
//! render path calls it; this crate's tests do, to measure §13.3's harmonic
//! claims at the shipped constants.
//!
//! # The two seeds, and why the split is the invariant
//!
//! §7.13: `"voices"` is drawn here, where the note ordering is decided;
//! `"paper"` is drawn in the engraver, for the mottle. *The model's randomness
//! and the page's are different layers because they are different decisions* —
//! and `the_paper_seed_cannot_move_a_note` is that sentence as a test.

pub mod build;
pub mod model;
pub mod orchestration;
pub mod page;
pub mod spacing;

pub use build::{build, build_with, BuildPort, ChordRule, Clock};
pub use model::{
    Accidental, Bar, BarEnd, Event, Mode, Pos, Score, StaveSpec, Treatment, Voice, LEVEL_NAMES,
    SCORE_VERSION, TICKS_PER_BEAT,
};
pub use orchestration::Orchestration;

/// The layer the note ordering is drawn from (§6.1, §7.13).
pub const LAYER_VOICES: &str = "voices";

/// The plate half of both score layer-seed contexts (§6.1).
///
/// The same string as [`crate::plates::score::ID`], and deliberately so: the
/// model and the engraver are two halves of one plate, so they share a plate
/// context and differ only in the layer.
pub const SEED_PLATE: &str = "score";
