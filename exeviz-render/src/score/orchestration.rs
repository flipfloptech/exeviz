//! Who plays the piece — the second axis, orthogonal to the treatment (§13.4).
//!
//! A treatment decides *what the notes are*; an orchestration decides *who
//! plays them*. Both are properties of the [`Score`](super::Score), and that is
//! the point: the instrument name printed on the page and the General MIDI
//! program PR 25 will send come from the same [`Instrument`] record, so a page
//! can never claim a flute while the audio plays a violin.
//!
//! (It could, before `SCORE_VERSION` 2. §13.2: the modal treatment printed
//! *Flauti, Oboi, Corni* and played programs 40–43 — a string orchestra
//! wearing woodwind labels. Both projections read the model, so they were
//! formally consistent and semantically lying. Binding the name to the program
//! in one record is the fix, and it is why this type is a field of the model
//! rather than a flag on the exporter.)
//!
//! # Registers, not slots
//!
//! Each orchestration supplies **five register bands with four candidates
//! each**, highest band first. A stave takes the band its tessitura falls in
//! and picks among that band's candidates by the opcode family dominating its
//! own functions — so *which* instrument plays remains a readout of the binary
//! rather than a costume.
//!
//! # Transposition
//!
//! Every orchestration here sounds at written pitch (`octave: 0`), which makes
//! the axis a pure timbre comparison: identical pitches and rhythms
//! throughout, asserted by `every_orchestration_engraves_the_same_notes_and_sounds_at_written_pitch`.
//! Transposing for an instrument's range would be legitimate and would change
//! the sounding pitches, therefore the model, therefore the digest: a
//! different *edition*, not a different recording (§13.4).
//!
//! # What is not here
//!
//! `Orchestration::Custom` — the `--instrument` label of producer mode — is
//! PR 27's, along with the flags that would create one. Adding a variant then
//! is not a `SCORE_VERSION` event by itself: the chosen instruments live in
//! [`StaveSpec`](super::StaveSpec), which is where every orchestration's
//! instruments already live.

use super::model::Treatment;

/// One playable voice: what the page prints and what PR 25's file plays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Instrument {
    /// Full name, printed on the first system.
    pub name: &'static str,
    /// Abbreviation, printed on later systems.
    pub abbrev: &'static str,
    /// General MIDI program number.
    pub program: u8,
}

/// One record, so the label and the program cannot come apart.
const fn voice(name: &'static str, abbrev: &'static str, program: u8) -> Instrument {
    Instrument {
        name,
        abbrev,
        program,
    }
}

/// Five register bands, four candidates each, highest band first (§13.4).
pub type Palette = [[Instrument; 4]; 5];

/// Which instruments play the piece (§13.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Orchestration {
    /// A string orchestra. The default for the modal treatment, and the sound
    /// this project settled on.
    Strings,
    /// Woodwind and horn: the classical wind band.
    Winds,
    /// Brass choir — trumpets down to tuba.
    Brass,
    /// Tuned percussion: glockenspiel, vibraphone, marimba, tubular bells.
    Bells,
    /// Voices and pads — the slowest-speaking family here.
    Choir,
    /// An early-music broken consort: recorder, harpsichord, lute, viols,
    /// chamber organ.
    Early,
    /// Everything on pianos — the reduction.
    Piano,
    /// A full orchestra: winds on top, brass in the middle, strings below.
    /// Six players from six families, which is the least blended of the set.
    Tutti,
}

impl Orchestration {
    /// Every orchestration, in a fixed order (§13.4's own order).
    pub const ALL: [Orchestration; 8] = [
        Orchestration::Strings,
        Orchestration::Winds,
        Orchestration::Brass,
        Orchestration::Bells,
        Orchestration::Choir,
        Orchestration::Early,
        Orchestration::Piano,
        Orchestration::Tutti,
    ];

    /// The spelling `--orchestration` takes and both artifacts are stamped
    /// with (§7.4.4 key 14).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Orchestration::Strings => "strings",
            Orchestration::Winds => "winds",
            Orchestration::Brass => "brass",
            Orchestration::Bells => "bells",
            Orchestration::Choir => "choir",
            Orchestration::Early => "early",
            Orchestration::Piano => "piano",
            Orchestration::Tutti => "tutti",
        }
    }

    /// Parse an `--orchestration` value; `auto` is the caller's `None` rather
    /// than a variant, because §13.4 defines it as "the treatment's own
    /// default" and a variant would be a ninth edition that plays as an
    /// existing one.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Orchestration::ALL
            .into_iter()
            .find(|orchestration| orchestration.name() == text)
    }

    /// What the page prints beside the treatment, in the same idiom.
    #[must_use]
    pub fn subtitle(self) -> &'static str {
        match self {
            Orchestration::Strings => "per archi",
            Orchestration::Winds => "per fiati",
            Orchestration::Brass => "per ottoni",
            Orchestration::Bells => "per percussioni intonate",
            Orchestration::Choir => "per voci",
            Orchestration::Early => "per consort antico",
            Orchestration::Piano => "riduzione per pianoforte",
            Orchestration::Tutti => "per orchestra",
        }
    }

    /// The orchestration a treatment uses when none is asked for — `auto`
    /// (§13.4).
    #[must_use]
    pub fn default_for(treatment: Treatment) -> Self {
        match treatment {
            Treatment::Literal => Orchestration::Winds,
            Treatment::Modal => Orchestration::Strings,
            Treatment::Ambient => Orchestration::Choir,
            Treatment::Rhythmic => Orchestration::Bells,
        }
    }

    /// This orchestration's register bands.
    ///
    /// The bands are indexed by the stave's tessitura, top first; the
    /// candidate within a band is the opcode family's (§13.4).
    #[must_use]
    pub fn palette(self) -> Palette {
        match self {
            Orchestration::Strings => [
                [
                    voice("Violino I", "Vl. I", 40),
                    voice("Violino II", "Vl. II", 40),
                    voice("Violini", "Vni.", 48),
                    voice("Violino solo", "Vl. solo", 40),
                ],
                [
                    voice("Violino II", "Vl. II", 40),
                    voice("Viola I", "Vla. I", 41),
                    voice("Violini ripieni", "Vni. rip.", 48),
                    voice("Violino III", "Vl. III", 40),
                ],
                [
                    voice("Viola", "Vla.", 41),
                    voice("Viola II", "Vla. II", 41),
                    voice("Archi", "Archi", 48),
                    voice("Violetta", "Vlta.", 41),
                ],
                [
                    voice("Violoncello", "Vc.", 42),
                    voice("Violoncelli", "Vc.", 42),
                    voice("Viola da gamba", "Gamba", 41),
                    voice("Violoncello II", "Vc. II", 42),
                ],
                [
                    voice("Contrabasso", "Cb.", 43),
                    voice("Contrabassi", "Cbi.", 43),
                    voice("Violone", "Vlne.", 43),
                    voice("Basso continuo", "B. c.", 42),
                ],
            ],
            Orchestration::Winds => [
                [
                    voice("Ottavino", "Ott.", 72),
                    voice("Flauto I", "Fl. I", 73),
                    voice("Flauti", "Fl.", 73),
                    voice("Flauto solo", "Fl. solo", 73),
                ],
                [
                    voice("Oboe", "Ob.", 68),
                    voice("Flauto II", "Fl. II", 73),
                    voice("Corno inglese", "C. ingl.", 69),
                    voice("Oboi", "Ob.", 68),
                ],
                [
                    voice("Clarinetto", "Cl.", 71),
                    voice("Clarinetti", "Cl.", 71),
                    voice("Corno inglese", "C. ingl.", 69),
                    voice("Clarinetto II", "Cl. II", 71),
                ],
                [
                    voice("Fagotto", "Fag.", 70),
                    voice("Corno", "Cor.", 60),
                    voice("Clarinetto basso", "Cl. b.", 71),
                    voice("Fagotti", "Fag.", 70),
                ],
                [
                    voice("Controfagotto", "Cfg.", 70),
                    voice("Tuba", "Tb.", 58),
                    voice("Fagotto II", "Fag. II", 70),
                    voice("Corno basso", "Cor. b.", 60),
                ],
            ],
            Orchestration::Brass => [
                [
                    voice("Tromba I", "Tr. I", 56),
                    voice("Tromba piccola", "Tr. picc.", 56),
                    voice("Trombe", "Tr.", 61),
                    voice("Tromba solo", "Tr. solo", 56),
                ],
                [
                    voice("Tromba II", "Tr. II", 56),
                    voice("Tromba con sordina", "Tr. sord.", 59),
                    voice("Trombe II", "Tr. II", 61),
                    voice("Cornetta", "Cnt.", 56),
                ],
                [
                    voice("Corno I", "Cor. I", 60),
                    voice("Corni", "Cor.", 60),
                    voice("Flicorno", "Flic.", 61),
                    voice("Corno II", "Cor. II", 60),
                ],
                [
                    voice("Trombone", "Trb.", 57),
                    voice("Tromboni", "Trbi.", 57),
                    voice("Corno basso", "Cor. b.", 60),
                    voice("Trombone II", "Trb. II", 57),
                ],
                [
                    voice("Tuba", "Tb.", 58),
                    voice("Trombone basso", "Trb. b.", 57),
                    voice("Bombardone", "Bomb.", 58),
                    voice("Tuba contrabassa", "Cb. tb.", 58),
                ],
            ],
            Orchestration::Bells => [
                [
                    voice("Campanelli", "Camp.", 9),
                    voice("Celesta", "Cel.", 8),
                    voice("Carillon", "Car.", 14),
                    voice("Glockenspiel", "Glsp.", 9),
                ],
                [
                    voice("Celesta", "Cel.", 8),
                    voice("Vibrafono", "Vib.", 11),
                    voice("Campanelli II", "Camp. II", 9),
                    voice("Dulcimer", "Dulc.", 15),
                ],
                [
                    voice("Vibrafono", "Vib.", 11),
                    voice("Marimba", "Mar.", 12),
                    voice("Xilofono", "Xil.", 13),
                    voice("Vibrafono II", "Vib. II", 11),
                ],
                [
                    voice("Marimba", "Mar.", 12),
                    voice("Campane tubolari", "Cne.", 14),
                    voice("Marimba bassa", "Mar. b.", 12),
                    voice("Xilofono basso", "Xil. b.", 13),
                ],
                [
                    voice("Timpani", "Timp.", 47),
                    voice("Marimba contrabassa", "Mar. cb.", 12),
                    voice("Campane gravi", "Cne. gr.", 14),
                    voice("Timpani II", "Timp. II", 47),
                ],
            ],
            Orchestration::Choir => [
                [
                    voice("Soprani", "S.", 52),
                    voice("Voci bianche", "V. b.", 53),
                    voice("Soprano solo", "S. solo", 54),
                    voice("Soprani II", "S. II", 52),
                ],
                [
                    voice("Contralti", "A.", 52),
                    voice("Voci (oo)", "V. oo", 53),
                    voice("Contralto solo", "A. solo", 54),
                    voice("Contralti II", "A. II", 52),
                ],
                [
                    voice("Tenori", "T.", 52),
                    voice("Coro", "Coro", 52),
                    voice("Aura", "Aura", 94),
                    voice("Tenori II", "T. II", 53),
                ],
                [
                    voice("Bassi", "B.", 52),
                    voice("Coro grave", "Coro gr.", 53),
                    voice("Aura grave", "Aura gr.", 89),
                    voice("Bassi II", "B. II", 52),
                ],
                [
                    voice("Bordone", "Bord.", 89),
                    voice("Bassi profondi", "B. prof.", 52),
                    voice("Organo di fondo", "Org.", 91),
                    voice("Bordone II", "Bord. II", 95),
                ],
            ],
            Orchestration::Early => [
                [
                    voice("Flauto dolce", "Fl. d.", 74),
                    voice("Cornetto", "Cnto.", 56),
                    voice("Flauto dolce soprano", "Fl. d. S", 74),
                    voice("Zufolo", "Zuf.", 72),
                ],
                [
                    voice("Flauto dolce contralto", "Fl. d. A", 74),
                    voice("Clavicembalo", "Cemb.", 6),
                    voice("Bombarda", "Bomb.", 68),
                    voice("Flauto dolce II", "Fl. d. II", 74),
                ],
                [
                    voice("Clavicembalo", "Cemb.", 6),
                    voice("Liuto", "Liuto", 24),
                    voice("Viola da braccio", "Vla. br.", 41),
                    voice("Arpa", "Arpa", 46),
                ],
                [
                    voice("Viola da gamba", "Gamba", 41),
                    voice("Liuto basso", "Liuto b.", 24),
                    voice("Fagotto antico", "Fag. a.", 70),
                    voice("Violoncello barocco", "Vc. bar.", 42),
                ],
                [
                    voice("Violone", "Vlne.", 43),
                    voice("Organo positivo", "Org. pos.", 19),
                    voice("Gamba grave", "Gamba gr.", 42),
                    voice("Basso continuo", "B. c.", 6),
                ],
            ],
            Orchestration::Piano => [
                [
                    voice("Pianoforte I", "Pf. I", 0),
                    voice("Pianoforte I", "Pf. I", 0),
                    voice("Pianoforte I", "Pf. I", 0),
                    voice("Pianoforte I", "Pf. I", 0),
                ],
                [
                    voice("Pianoforte II", "Pf. II", 0),
                    voice("Pianoforte II", "Pf. II", 0),
                    voice("Pianoforte II", "Pf. II", 0),
                    voice("Pianoforte II", "Pf. II", 0),
                ],
                [
                    voice("Pianoforte III", "Pf. III", 0),
                    voice("Pianoforte III", "Pf. III", 0),
                    voice("Pianoforte III", "Pf. III", 0),
                    voice("Pianoforte III", "Pf. III", 0),
                ],
                [
                    voice("Pianoforte IV", "Pf. IV", 0),
                    voice("Pianoforte IV", "Pf. IV", 0),
                    voice("Pianoforte IV", "Pf. IV", 0),
                    voice("Pianoforte IV", "Pf. IV", 0),
                ],
                [
                    voice("Pianoforte V", "Pf. V", 0),
                    voice("Pianoforte V", "Pf. V", 0),
                    voice("Pianoforte V", "Pf. V", 0),
                    voice("Pianoforte V", "Pf. V", 0),
                ],
            ],
            Orchestration::Tutti => [
                [
                    voice("Flauti", "Fl.", 73),
                    voice("Ottavino", "Ott.", 72),
                    voice("Oboi", "Ob.", 68),
                    voice("Violino I", "Vl. I", 40),
                ],
                [
                    voice("Oboi", "Ob.", 68),
                    voice("Clarinetti", "Cl.", 71),
                    voice("Flauti II", "Fl. II", 73),
                    voice("Violino II", "Vl. II", 40),
                ],
                [
                    voice("Corni", "Cor.", 60),
                    voice("Trombe", "Tr.", 56),
                    voice("Clarinetti", "Cl.", 71),
                    voice("Viola", "Vla.", 41),
                ],
                [
                    voice("Tromboni", "Trbi.", 57),
                    voice("Fagotti", "Fag.", 70),
                    voice("Violoncello", "Vc.", 42),
                    voice("Corni bassi", "Cor. b.", 60),
                ],
                [
                    voice("Contrabassi", "Cbi.", 43),
                    voice("Tuba", "Tb.", 58),
                    voice("Timpani", "Timp.", 47),
                    voice("Controfagotto", "Cfg.", 70),
                ],
            ],
        }
    }
}

impl core::fmt::Display for Orchestration {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.name())
    }
}
