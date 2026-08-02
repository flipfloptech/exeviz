//! §13.2's `Score` — the single source of truth for every projection.
//!
//! A [`Score`] is a complete piece: staves, bars, ordered events with onset,
//! duration, staff position and articulation, plus tempo, key, metre,
//! dynamics and the page shape it was written for. [`crate::plates::score`]
//! turns it into ink. PR 25 turns the same value into a MIDI file.
//!
//! # The rule this module exists to enforce
//!
//! **Neither projection may make a musical decision.** Every pitch, duration,
//! onset, level and dynamic is fixed by [`mod@super::build`] before either
//! projection runs. The engraver decides beam groups, stem directions, slur
//! curvature and spacing; it is handed a `&Score` and never a `&mut` one, so
//! the compiler is the first half of that rule and
//! [`crate::plates::score::Ledger`] is the second.
//!
//! # Versioning
//!
//! [`SCORE_VERSION`] is bumped whenever the musical model changes for the same
//! `Features` (§2.5), and §11.9 gives that bump its own clause: it may move
//! the score plate's pixel goldens **and no other plate's**.

/// The musical model's version (§2.5, §14.3).
///
/// Same binary + same `SCORE_VERSION` + same tool version ⇒ the same `Score`,
/// hence the same page, in any order, on any day.
///
/// * **1 → 2**: [`Score::orchestration`] added (§13.2). Who plays the piece
///   became an explicit dimension of the model instead of a constant buried in
///   the treatment, and the instrument *name* on the page became bound to the
///   General MIDI *program* in the file — before the bump, the modal treatment
///   printed *Flauti, Oboi, Corni* over programs 40–43, a string orchestra.
///   The tree arrives at 2 directly: PR 24 is the first commit to carry the
///   model at all, and shipping the retracted shape to bump it in the next
///   commit would be a version event about nothing.
pub const SCORE_VERSION: u32 = 2;

/// Ticks per crotchet in the model (§13.2). One tick is a semiquaver.
pub const TICKS_PER_BEAT: u32 = 4;

/// The six dynamics, `0 = pp … 5 = ff` (§13.2).
///
/// [`Voice::level`] is the number; this is how the page spells it. PR 25's
/// `LEVEL_VELOCITY` is the other reading of the same integer, which is what
/// makes "a page marked *ff* cannot play *mp*" structural.
pub const LEVEL_NAMES: [&str; 6] = ["pp", "p", "mp", "mf", "f", "ff"];

/// A staff position: diatonic steps from the middle line of its stave, up
/// positive (§13.2). The stave's clef turns it into a pitch.
pub type Pos = i32;

/// How a binary is read as music (§13.3).
///
/// A treatment is a property of the [`Score`], so it changes the page and the
/// audio together — never one without the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, PartialOrd, Ord)]
pub enum Treatment {
    /// The control: no harmonic plan at all — independent lines, each
    /// following its own opcode gestures, colliding wherever they collide.
    Literal,
    /// Every bar carries a triad read off its own opcode mixture; on-beat
    /// notes are chord tones, off-beat notes may pass between them, and a leap
    /// is answered by a step the other way. §13.3's default.
    #[default]
    Modal,
    /// Note values multiplied, the tempo roughly halved, a bass pedal on the
    /// section's chord root, only staves with real mass entering.
    Ambient,
    /// Pitch collapsed to five steps per stave and snapped to the pentatonic,
    /// so nothing is left to attend to but the instruction lengths.
    Rhythmic,
}

impl Treatment {
    /// Every treatment, in a fixed order (§13.3's table order).
    pub const ALL: [Treatment; 4] = [
        Treatment::Literal,
        Treatment::Modal,
        Treatment::Ambient,
        Treatment::Rhythmic,
    ];

    /// The spelling `--treatment` takes and both artifacts are stamped with
    /// (§7.4.4 key 13).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Treatment::Literal => "literal",
            Treatment::Modal => "modal",
            Treatment::Ambient => "ambient",
            Treatment::Rhythmic => "rhythmic",
        }
    }

    /// Parse a `--treatment` value, or `None` for a name §13.3 does not
    /// define.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Treatment::ALL
            .into_iter()
            .find(|treatment| treatment.name() == text)
    }

    /// The subtitle line the page prints under the title, in the plate's own
    /// idiom.
    #[must_use]
    pub fn subtitle(self) -> &'static str {
        match self {
            Treatment::Literal => "lettura letterale",
            Treatment::Modal => "lettura modale",
            Treatment::Ambient => "lettura sospesa",
            Treatment::Rhythmic => "lettura ritmica",
        }
    }
}

impl core::fmt::Display for Treatment {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.name())
    }
}

/// An accidental, both as ink and as a semitone (§13.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Accidental {
    /// Raises by a semitone.
    Sharp,
    /// Lowers by a semitone.
    Flat,
    /// Cancels the key signature for this letter.
    Natural,
}

/// The two modes the key signature can carry (§13.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mode {
    /// Sharps title the piece *major* (§13.3).
    Major,
    /// Flats title it *minor*.
    Minor,
}

/// How a bar ends (§13.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BarEnd {
    /// An ordinary barline.
    Single,
    /// A double barline: a new section, hence a new tempo heading (§13.3).
    Double,
    /// A repeat closes here.
    RepeatEnd,
    /// The final barline: thin, then thick.
    Final,
}

/// One notated event on one stave: a chord, or a rest when `pitches` is empty
/// (§13.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// Ticks from the start of its bar.
    pub onset: u32,
    /// Notated length in ticks.
    pub dur: u32,
    /// Staff positions, low to high. Empty for a rest.
    pub pitches: Vec<Pos>,
    /// An accidental on one of the positions.
    pub accidental: Option<(Pos, Accidental)>,
    /// Draw an accent wedge.
    pub accent: bool,
    /// Draw a staccato dot.
    pub staccato: bool,
    /// Draw a trill.
    pub trill: bool,
}

impl Event {
    /// A rest of `dur` ticks at `onset`.
    #[must_use]
    pub fn rest(onset: u32, dur: u32) -> Self {
        Event {
            onset,
            dur,
            pitches: Vec::new(),
            accidental: None,
            accent: false,
            staccato: false,
            trill: false,
        }
    }

    /// Is this event a rest — that is, does it carry no pitch?
    #[must_use]
    pub fn is_rest(&self) -> bool {
        self.pitches.is_empty()
    }
}

/// One stave's contribution to one bar (§13.2).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Voice {
    /// This bar's events, in onset order and gap-free.
    pub events: Vec<Event>,
    /// Slur the beamed groups of this bar (and, in PR 25, sound the notes
    /// their full length).
    pub legato: bool,
    /// The dynamic *printed* at the head of this bar, if it changed here —
    /// always [`LEVEL_NAMES`]`[level]` when it is `Some`
    /// (`a_printed_dynamic_is_the_name_of_its_own_level`).
    pub dynamic: Option<String>,
    /// A hairpin under this bar: `Some(true)` = crescendo.
    pub hairpin: Option<bool>,
    /// The dynamic level in force through this bar, `0 = pp … 5 = ff`
    /// (§13.2). The printed mark and PR 25's velocity are two readings of this
    /// one integer.
    pub level: u8,
}

/// One bar of the score, across every stave (§13.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bar {
    /// 1-based, and printed over the barline.
    pub number: u32,
    /// One voice per stave, in stave order.
    pub voices: Vec<Voice>,
    /// A repeat opens here.
    pub start_repeat: bool,
    /// How the bar ends.
    pub end: BarEnd,
    /// A first-time bar.
    pub volta: Option<u32>,
    /// A tempo heading printed here (a new movement).
    pub tempo: Option<String>,
}

/// One stave: who plays it, in what clef, with what MIDI voice (§13.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaveSpec {
    /// Printed in full on the first system.
    pub name: String,
    /// Printed on later systems.
    pub abbrev: String,
    /// Bass clef when true, treble when false.
    pub bass: bool,
    /// General MIDI program. Bound to `name` in one
    /// [`orchestration`](super::orchestration) record, which is what
    /// `SCORE_VERSION` 2 exists for.
    pub program: u8,
    /// Octaves added to every *sounding* pitch; the page is unchanged
    /// (§13.2). Every shipped orchestration sounds at written pitch (§13.4).
    pub octave: i32,
}

/// A whole page of music — and the whole piece (§13.2).
///
/// **The page *is* the piece**: `bars.len() == systems × bars_per_system`,
/// always, so the audio plays exactly the bars that are printed and
/// "look at the page while it plays" is a structural fact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Score {
    /// [`SCORE_VERSION`] at the time the model was built.
    pub score_version: u32,
    /// How the binary was read (§13.3).
    pub treatment: Treatment,
    /// Who plays it (§13.4). A different orchestration is a different
    /// *edition*: same notes, different players.
    pub orchestration: super::Orchestration,
    /// `Identity::fingerprint` — the root of both artifacts' stamps.
    pub fingerprint: String,
    /// The tool version that built the model.
    pub tool_version: String,
    /// The piece's title: the subject's filename.
    pub title: String,
    /// The key line, as a title reads it.
    pub subtitle: String,
    /// The opus line.
    pub opus: String,
    /// The engraver's plate number — `identity.fingerprint[..10]` (§7.13).
    pub plate: String,
    /// The Italian tempo word, which must agree with [`Score::bpm`].
    pub tempo_name: String,
    /// Crotchets per minute.
    pub bpm: u32,
    /// Beats per bar; the denominator is always 4 (§13.2).
    pub beats: u32,
    /// Sharps (positive) or flats (negative) in the key signature.
    pub key: i32,
    /// Major or minor.
    pub mode: Mode,
    /// Systems on the page.
    pub systems: usize,
    /// Bars in each of them.
    pub bars_per_system: usize,
    /// The staves, top to bottom.
    pub staves: Vec<StaveSpec>,
    /// The bars, in order.
    pub bars: Vec<Bar>,
}

impl Score {
    /// Ticks in one bar.
    #[must_use]
    pub fn bar_ticks(&self) -> u32 {
        self.beats * TICKS_PER_BEAT
    }

    /// Playing time in seconds — the quantity §13.5's 84 s ceiling bounds.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn seconds(&self) -> f64 {
        let beats = self.bars.len() as f64 * f64::from(self.beats);
        beats * 60.0 / f64::from(self.bpm.max(1))
    }

    /// The letter the key signature is rooted on, `0 = C … 6 = B`.
    ///
    /// Circle of fifths by letter, ignoring the accidental in the name —
    /// which is all the diatonic arithmetic in [`mod@super::build`] needs.
    #[must_use]
    pub fn tonic_letter(&self) -> usize {
        const SHARP_MAJOR: [usize; 6] = [0, 4, 1, 5, 2, 6]; // C G D A E B
        const FLAT_MAJOR: [usize; 6] = [0, 3, 6, 2, 5, 1]; // C F B E A D
        let count = self.key.unsigned_abs().min(5) as usize;
        let major = if self.key >= 0 {
            SHARP_MAJOR[count]
        } else {
            FLAT_MAJOR[count]
        };
        match self.mode {
            Mode::Major => major,
            // The relative minor is a third below.
            Mode::Minor => (major + 5) % 7,
        }
    }
}

/// The absolute diatonic number of a treble stave's middle line: B4.
const TREBLE_MIDDLE: i32 = 4 * 7 + 6;
/// The same for a bass stave: D3.
const BASS_MIDDLE: i32 = 3 * 7 + 1;

/// Semitones above C for each letter.
const LETTER_SEMITONES: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];

/// The order sharps are added to a key signature, by letter: F C G D A E B.
const SHARP_ORDER: [usize; 7] = [3, 0, 4, 1, 5, 2, 6];
/// The order flats are added: B E A D G C F.
const FLAT_ORDER: [usize; 7] = [6, 2, 5, 1, 4, 0, 3];

/// The sounding pitch of a staff position, as a MIDI note number (§13.2).
///
/// **The one place a written note becomes a pitch**, and every projection goes
/// through it. Treble middle line is B4 (71), bass middle line is D3 (50); the
/// key signature alters letters in the standard orders; an explicit accidental
/// overrides it; [`StaveSpec::octave`] shifts the sounding pitch only; the
/// result clamps to `[12, 108]`.
///
/// The engraver does **not** call this: a notehead is placed from its `Pos`,
/// which is what makes the page a projection of the model rather than of the
/// pitch arithmetic. It is here so that PR 25's exporter and this crate's own
/// harmonic measurements read one implementation.
#[must_use]
pub fn midi_pitch(
    stave: &StaveSpec,
    position: Pos,
    key: i32,
    accidental: Option<Accidental>,
) -> u8 {
    let middle = if stave.bass {
        BASS_MIDDLE
    } else {
        TREBLE_MIDDLE
    };
    let diatonic = middle + position;
    let letter = diatonic.rem_euclid(7) as usize;
    let octave = diatonic.div_euclid(7);
    let mut semitone = 12 * (octave + 1) + LETTER_SEMITONES[letter];

    match accidental {
        Some(Accidental::Sharp) => semitone += 1,
        Some(Accidental::Flat) => semitone -= 1,
        Some(Accidental::Natural) => {}
        None => {
            let count = key.unsigned_abs().min(7) as usize;
            if key > 0 && SHARP_ORDER[..count].contains(&letter) {
                semitone += 1;
            } else if key < 0 && FLAT_ORDER[..count].contains(&letter) {
                semitone -= 1;
            }
        }
    }
    semitone += 12 * stave.octave;
    semitone.clamp(12, 108) as u8
}
