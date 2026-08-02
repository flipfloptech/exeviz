//! The text: `container.strings.sample`, set verbatim, divided into books by
//! the section each string falls in (design §7.11).
//!
//! > | **body text** | `container.strings.sample`, sorted by `file_off`, set
//! > verbatim |
//!
//! This is the only plate in the twelve whose subject is *text the binary
//! actually contains*, and that makes two things load-bearing.
//!
//! # 1. The order is the file's, not the schema's
//!
//! §3.9 sorts the sample `(len desc, file_off asc)`, because the sample is a
//! *selection* and length is what selects. §7.11 sets it "sorted by
//! `file_off`", because a page is a walk through the file. The two are
//! different orders over the same 512 records and both are total: [`compile`]
//! re-sorts, with `(len desc, text asc)` behind `file_off` so that the order
//! is total on *values* rather than on the order they arrived in (two runs at
//! one offset differ only by encoding, §3.3).
//!
//! # 2. The text is untrusted, and `verify()` does not sanitise it
//!
//! `exeviz render --features` calls `Features::verify` (§9.1), which checks
//! that the sample is ≤ 512 records, sorted, and that each `text` is ≤ 64
//! bytes. It says **nothing** about what is in the text, and it cannot: the
//! field is "the text, truncated to 64 bytes with non-ASCII escaped `\xNN`",
//! and a hand-edited sidecar can put anything in it that is valid UTF-8. The
//! six cases and what this module does with each:
//!
//! | input | treatment | why |
//! |---|---|---|
//! | a character the font cannot draw (a control byte, CJK, an emoji) | `?`, by [`sanitize`] | §7.4.4's transliteration, so the page and the `tEXt` chunk agree — the equality the font's coverage exists to make true |
//! | a tab | one space | a tab is a *layout* character and this hand has no tab stops |
//! | text that sanitizes to nothing (empty, all spaces, all NULs) | **no verse** | a verse is one line of writing and there is nothing to write; counted as [`Census::mute`] rather than dropped silently |
//! | text longer than the schema's 64-byte cap | clamped to [`MAX_VERSE_CHARS`] characters | unreachable on a `verify()`-clean sidecar (64 characters is ≥ 64 bytes' worth for every encoding), so this is the hand-edited case and it is a *display* fault rather than a structural one — §7.1 reserves `RenderError::MalformedFeatures` for a field that cannot be used at all, and a long string can be used |
//! | more than 512 records | first 512 in schema order, `manuscript_verses` reported | §12.3's cap and its selection order |
//! | a `len` or `file_off` that does not match the text | used as given | both are *data* — `len` is §7.11's versal threshold and `file_off` is the book — and neither can make the page anything but odd |
//! | **two adjacent verses whose shared stem ends inside a multi-byte character** | the shared run is floored to a character boundary before it is used as an index ([`abbreviate`]) | §7.11 measures the stem in **bytes** and `&str` is indexed in bytes, so the two agree only on ASCII. Review found this as a **panic** — `end byte index 27 is not a char boundary` — on a sidecar `verify()` accepts, which §9.6 makes exit 4. It is the seventh case, and the only one of the seven that was not a display decision |
//!
//! What this module deliberately does **not** do is reject. A string table is
//! the most human thing in a binary and a hostile one is still a string
//! table; a plate that declined to draw `kernel32.dll` because one export
//! name contains a `\x7f` would be worse than one that draws a `?`. **And it
//! may not panic either** — a `?` beats a refusal, and a refusal beats a
//! panic; row 7 above is where that ordering was learned.
//!
//! # The two display rules, which §7.11 says are not data
//!
//! **Elision** ([`abbreviate`]) and **versal thinning** ([`verse_words`]).
//! Both are medieval, both are necessary, and both are measured rather than
//! asserted — see this plate's module documentation for what they do to the
//! three dogfood subjects, and for the tests
//! `the_elision_cuts_only_whole_segments_and_never_the_whole_string` and
//! `the_versal_rule_thins_a_litany_and_spares_a_page_of_prose`.

use exeviz_core::features::{Features, Section, StringKind, StringRef};

use crate::font;

/// §12.3's verse cap: the schema's own string sample (§3.3).
pub const MAX_VERSES: usize = 512;

/// The longest verse this plate will set, in characters.
///
/// The schema's `STRING_TEXT_MAX_BYTES` is 64 and `verify()` enforces it in
/// **bytes**, so 64 *characters* is a bound no valid sidecar can reach — this
/// clamp exists for the hand-edited one (module docs).
pub const MAX_VERSE_CHARS: usize = 64;

/// The shortest verse that earns a coloured versal, in bytes (§7.11:
/// "versals go to verses of ≥ 17 bytes").
pub const VERSAL_MIN_LEN: u32 = 17;

/// One in this many *bare names* gets a versal (§7.11: "to every third bare
/// name").
pub const VERSAL_BARE_EVERY: u32 = 3;

/// The shortest shared stem that may be elided, in bytes.
pub const ELIDE_MIN: usize = 14;

/// Which pen a run is written with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voice {
    /// Iron gall — the body.
    Text,
    /// Vermilion — rubrics, versals, the punctus.
    Red,
    /// Ultramarine — the alternating versals.
    Blue,
    /// Burnished leaf. §7.11: a verse whose text *is* an imported symbol is
    /// laid in gold — the names this program borrows from the world outside
    /// it.
    Gold,
}

/// One word, plus whatever decoration attaches to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    /// The letters.
    pub text: String,
    /// The pen the body of the word is written with.
    pub voice: Voice,
    /// The first drawable character is a *littera notabilior*: enlarged and
    /// coloured in this voice.
    pub versal: Option<Voice>,
    /// A coloured punctus trailing the word.
    pub punctus: Option<Voice>,
}

impl Word {
    fn plain(text: impl Into<String>, voice: Voice) -> Self {
        Word {
            text: text.into(),
            voice,
            versal: None,
            punctus: None,
        }
    }
}

/// A *champ* initial: a small painted panel with a gold letter, opening a
/// book (§7.11).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Champ {
    /// The letter, dropped out of the book's first verse.
    pub letter: char,
    /// §7.11: "complexity sets height" — the function's `cyclomatic`.
    pub complexity: u32,
    /// §7.11: "`instr_count` the ground colour".
    pub instructions: u32,
    /// §7.11: "`branch_count` the number of white penwork sprays".
    ///
    /// The prototype used `cyclomatic` here for both the height and the
    /// sprays, so two of §7.11's three quantities were one; this is the
    /// third.
    pub branches: u32,
}

/// A run of words that sets as a paragraph, or a line that stands alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    /// Body text, justified, optionally opened by a champ initial.
    Body(Vec<Word>, Option<Champ>),
    /// A rubric: its own line, centred, in vermilion.
    Rubric(Vec<Word>),
}

/// What [`compile`] made of a subject, for §12.3's report and for the tests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Census {
    /// Records offered by the sidecar, before §12.3's cap.
    pub offered: usize,
    /// Records the cap kept.
    pub kept: usize,
    /// Verses that reached the page's copy — one per record that had
    /// something drawable in it.
    pub verses: usize,
    /// Records with nothing drawable in them at all (module docs, row 3).
    pub mute: usize,
    /// Records whose display text was clamped to [`MAX_VERSE_CHARS`] — zero
    /// on any sidecar `verify()` would accept.
    pub overlong: usize,
    /// Books: one rubric per contiguous run of one section.
    pub books: usize,
    /// Verses whose shared stem was elided and marked with a red tilde.
    pub elided: usize,
    /// Verses that earned a coloured versal.
    pub versals: usize,
    /// Verses whose text **is** an imported symbol name (§7.11's gold
    /// versals).
    ///
    /// Counted on the record rather than on the surviving versal, because the
    /// first verse of every book gives its opening letter to the champ beside
    /// it and a gilded verse in that position is drawn as a gold champ rather
    /// than as a gold versal.
    pub gilt: usize,
    /// Champ initials the books could be given.
    pub champs: usize,
}

impl Census {
    /// Did §12.3's verse cap bind?
    #[must_use]
    pub fn verses_capped(&self) -> bool {
        self.offered > self.kept
    }
}

/// Everything the page might set, in order, plus what it is made of.
///
/// The typesetter takes as much of this as the leaf holds; a small binary
/// leaves lines empty, which is §7.2.3 tier 3 and §7.11's "a small binary has
/// a short string table and gets a shorter page".
#[must_use]
pub fn compile(features: &Features) -> (Vec<Block>, Census) {
    let sections = &features.container.sections;
    let offered = features.container.strings.sample.len();

    // §12.3's selection order for verses is **schema order** — the order
    // `finalize()` left the sample in, which is (len desc, file_off asc). The
    // cap therefore keeps the 512 longest, and only then does the page put
    // them back in file order (module docs).
    let mut sample: Vec<&StringRef> = features
        .container
        .strings
        .sample
        .iter()
        .take(MAX_VERSES)
        .collect();
    let kept = sample.len();
    sample.sort_by(|a, b| {
        a.file_off
            .cmp(&b.file_off)
            .then_with(|| b.len.cmp(&a.len))
            .then_with(|| a.text.cmp(&b.text))
    });

    let mut imported: Vec<&str> = features
        .container
        .imports
        .iter()
        .map(|import| import.symbol.as_str())
        .collect();
    imported.sort_unstable();
    imported.dedup();

    // §7.11: the great initial takes the most complex function and the champs
    // "the next functions by `cyclomatic`, one per book".
    let mut ranked: Vec<&exeviz_core::features::Function> =
        features.code.functions.iter().collect();
    ranked.sort_by(|a, b| {
        b.cyclomatic
            .cmp(&a.cyclomatic)
            .then_with(|| b.instr_count.cmp(&a.instr_count))
            .then_with(|| a.index.cmp(&b.index))
    });
    let mut next_function = 1_usize;

    // How many drawable verses each book holds, known before the book is
    // opened — §7.11's degradation clause needs it ("champs likewise": with no
    // code tier the panel height comes from the book's own line count).
    let book_sizes = book_sizes(sections, &sample);

    let mut census = Census {
        offered,
        kept,
        ..Census::default()
    };
    let mut blocks = Vec::new();
    let mut current: Option<usize> = None;
    let mut body: Vec<Word> = Vec::new();
    let mut verse = 0_u32;
    let mut previous = String::new();
    let mut champ: Option<Champ> = None;
    let mut book = 0_usize;

    for entry in sample {
        let section = owner(sections, entry.file_off);
        if section != current {
            if !body.is_empty() {
                blocks.push(Block::Body(core::mem::take(&mut body), champ.take()));
            }
            let name = section
                .and_then(|index| sections.get(index))
                .map_or_else(|| "sine loco".to_owned(), |s| s.name.clone());
            blocks.push(rubric(&name));
            current = section;
            let function = ranked.get(next_function).copied();
            next_function += 1;
            champ = Some(match function {
                Some(function) => Champ {
                    letter: 'a',
                    complexity: function.cyclomatic,
                    instructions: function.instr_count,
                    branches: function.branch_count,
                },
                // §7.11's degradation, and the only place the book itself has
                // to stand in for a function: the height comes from the book's
                // line count, the ground from its position in the codex, and
                // the sprays from its length again.
                None => {
                    let lines = book_sizes.get(book).copied().unwrap_or(1);
                    Champ {
                        letter: 'a',
                        complexity: lines,
                        #[allow(clippy::cast_possible_truncation)]
                        instructions: book as u32,
                        branches: lines,
                    }
                }
            });
            census.books += 1;
            census.champs += 1;
            book += 1;
        }
        let gilt = imported.binary_search(&entry.text.as_str()).is_ok();
        let (full, overlong) = sanitize_verse(&entry.text);
        if overlong {
            census.overlong += 1;
        }
        let (shown, abbreviated) = abbreviate(&previous, &full);
        previous = full;
        let mut words = verse_words(&shown, verse, entry.kind, gilt, entry.len, abbreviated);
        if words.is_empty() {
            census.mute += 1;
            continue;
        }
        if abbreviated {
            census.elided += 1;
        }
        if gilt {
            census.gilt += 1;
        }
        if body.is_empty() {
            if let Some(champ) = champ.as_mut() {
                drop_capital(champ, &mut words);
            }
        }
        // Counted *after* the champ has taken its letter, because a dropped
        // capital is a champ rather than a versal: the first verse of every
        // book gives its opening letter to the panel beside it.
        if words.iter().any(|word| word.versal.is_some()) {
            census.versals += 1;
        }
        body.extend(words);
        census.verses += 1;
        verse += 1;
    }
    if !body.is_empty() {
        blocks.push(Block::Body(body, champ));
    }
    (blocks, census)
}

/// Drawable verses per book, in book order — the pre-pass §7.11's degradation
/// clause needs.
///
/// "Drawable" is exactly [`verse_words`]'s own emptiness test, so a book of
/// nothing but unprintable runs counts zero rather than counting its records.
fn book_sizes(sections: &[Section], sample: &[&StringRef]) -> Vec<u32> {
    let mut sizes = Vec::new();
    let mut current: Option<usize> = None;
    let mut first = true;
    for entry in sample {
        let section = owner(sections, entry.file_off);
        if first || section != current {
            sizes.push(0);
            current = section;
            first = false;
        }
        let (text, _) = sanitize_verse(&entry.text);
        if text.split_whitespace().next().is_some() {
            if let Some(last) = sizes.last_mut() {
                *last += 1;
            }
        }
    }
    sizes
}

/// The champ takes the block's first *letter*, dropped from the text the way
/// a dropped capital always is.
///
/// Leading punctuation is not a capital and stays where it is — and
/// `__underscore_prefixes`, which are the commonest opening in a symbol
/// table, are nothing but leading punctuation.
fn drop_capital(champ: &mut Champ, words: &mut Vec<Word>) {
    let head = &words[0].text;
    let Some(at) = head.find(|ch: char| ch.is_ascii_alphanumeric()) else {
        return;
    };
    let letter = head[at..].chars().next().unwrap_or('Q');
    champ.letter = letter.to_ascii_uppercase();
    let skip = head[..at].chars().count();
    let rest: String = head
        .chars()
        .enumerate()
        .filter(|(index, _)| *index != skip)
        .map(|(_, ch)| ch)
        .collect();
    if words.len() > 1 && rest.chars().all(|ch| !ch.is_ascii_alphanumeric()) && rest.len() < 3 {
        words.remove(0);
    } else {
        words[0].text = rest;
        words[0].versal = None;
    }
}

/// Which section a file offset falls in, or `None` for a byte no section
/// claims.
fn owner(sections: &[Section], off: u64) -> Option<usize> {
    sections.iter().position(|section| {
        let end = section.file_off.saturating_add(section.file_size);
        off >= section.file_off && off < end
    })
}

/// `Incipit liber .rodata` — a chapter heading in red (§7.11).
fn rubric(name: &str) -> Block {
    let name = sanitize(name);
    Block::Rubric(vec![
        Word::plain("Incipit", Voice::Red),
        Word::plain("liber", Voice::Red),
        Word {
            text: name,
            voice: Voice::Red,
            versal: None,
            punctus: Some(Voice::Red),
        },
    ])
}

/// The shared head of two adjacent verses, elided (§7.11's **Elision**).
///
/// A binary's string table is full of near-duplicates, and setting them in
/// full produces a page of identical lines. A scribe would not have written
/// them out either: he would have abbreviated and marked the abbreviation
/// with a stroke over the line. So the shared stem is dropped and a red tilde
/// — the medieval abbreviation mark, and the reason `~` is on the keyboard at
/// all — stands in its place.
///
/// Two properties are normative and both are tested:
///
/// * **only whole segments are cut**, so what remains is a true tail of the
///   original rather than a word broken mid-way;
/// * **two identical strings still elide to two different lines**, which is
///   why the cut backs off one further segment when it would consume the
///   whole string.
///
/// # The seventh hostile case, and why it is the one that got through
///
/// §7.11 measures the shared stem in **bytes** (`ELIDE_MIN`, and §3.3's own
/// `len`), and this function used those byte counts as `&str` indices
/// directly. A shared prefix that ends *inside* a multi-byte character is
/// then a slice at a non-boundary, which is a **panic**:
///
/// ```text
/// previous "/aaaaaaaaaaaaaaaaaaaaaaaa/é"   current "/aaaaaaaaaaaaaaaaaaaaaaaa/è"
/// panicked at scripture.rs:439:26:
/// end byte index 27 is not a char boundary; it is inside 'è' (bytes 26..28)
/// ```
///
/// **The bound on how bad it was, stated because it belongs beside the fix:**
/// no *scanned* binary can reach it. §4.7 escapes non-ASCII as `\xNN` before
/// the text reaches the schema, and measured over the whole committed corpus
/// (**1,136 records over 28 inputs**) plus the three dogfood subjects
/// (**1,536 more**) — 2,672 records — **not one carries a non-ASCII byte**
/// (`no_scanned_record_can_reach_the_multi_byte_case` re-measures the corpus
/// half on every run).
///
/// **And why that bound does not excuse it.** This module's thesis is that
/// the text is untrusted and that `Features::verify` does not sanitise it;
/// the two strings above are a sidecar `verify()` *accepts*, and
/// `a_hostile_string_table_still_sets_a_page` already feeds CJK and emoji
/// through it on purpose. The module deliberately does not reject, because a
/// `?` beats a refusal — and a panic beats neither. §9.6 makes it exit 4 and
/// a bug in exeviz.
///
/// The repair is [`floor_char_boundary`]: the byte count is floored to the
/// last character boundary at or below it before any slice, in all three
/// places. Flooring can only *shorten* the shared run, so an all-ASCII input
/// — which is every input the analyser can produce — is unaffected to the
/// bit.
#[must_use]
pub fn abbreviate(previous: &str, current: &str) -> (String, bool) {
    if previous.is_empty() || current.len() < ELIDE_MIN * 2 {
        return (current.to_owned(), false);
    }
    // The shared run is counted in bytes, as §7.11 and §3.3's `len` are, and
    // then floored to a character boundary before it is used as an index. The
    // two prefixes are equal byte for byte up to `shared`, so a boundary of
    // `current` at or below it is a boundary of `previous` too.
    let shared = previous
        .bytes()
        .zip(current.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    let shared = floor_char_boundary(current, shared);
    if shared < ELIDE_MIN {
        return (current.to_owned(), false);
    }
    const SEPARATORS: [char; 8] = ['/', '\\', '.', '_', '-', ':', ' ', '@'];
    // Every separator is one ASCII byte, so `at + 1` is a boundary; `shared`
    // is one by the line above.
    let mut cut = current[..shared]
        .rfind(SEPARATORS)
        .map_or(shared, |at| at + 1);
    if cut + 3 >= current.len() {
        cut = current[..floor_char_boundary(current, cut.saturating_sub(1))]
            .rfind(SEPARATORS)
            .map_or(0, |at| at + 1);
    }
    if cut < ELIDE_MIN || cut + 3 >= current.len() {
        return (current.to_owned(), false);
    }
    (current[cut..].to_owned(), true)
}

/// The last character boundary of `text` at or below `index`.
///
/// `str::floor_char_boundary` is unstable, and this tree's MSRV is 1.85
/// (§14.4), so it is spelled out. The loop runs at most three times: a UTF-8
/// scalar is at most four bytes.
#[must_use]
pub fn floor_char_boundary(text: &str, index: usize) -> usize {
    let mut index = index.min(text.len());
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

/// One sampled string becomes one verse: a versal, the words, and a closing
/// punctus (§7.11).
///
/// **Versal thinning**, §7.11's second display rule: "versals go to verses of
/// ≥ 17 bytes that are more than one word, to every third bare name, and
/// always to a gilded import". A list in which every entry is a coloured
/// capital is a highlighter rather than a page of scripture.
#[must_use]
pub fn verse_words(
    text: &str,
    index: u32,
    kind: StringKind,
    gilt: bool,
    len: u32,
    abbreviated: bool,
) -> Vec<Word> {
    let voice = if gilt {
        Voice::Gold
    } else if index % 2 == 0 {
        Voice::Red
    } else {
        Voice::Blue
    };
    let mut words: Vec<Word> = text
        .split_whitespace()
        .filter(|word| !word.is_empty())
        .map(|word| Word::plain(word, Voice::Text))
        .collect();
    if words.is_empty() {
        return words;
    }
    if abbreviated {
        // The abbreviation stroke, in red, standing for everything elided.
        words.insert(
            0,
            Word {
                text: "~".to_owned(),
                voice: Voice::Red,
                versal: None,
                punctus: None,
            },
        );
    } else if gilt || (len >= VERSAL_MIN_LEN && (words.len() > 1 || index % VERSAL_BARE_EVERY == 0))
    {
        words[0].versal = Some(voice);
    }
    let last = words.len() - 1;
    // §7.11: "closed with a punctus — vermilion for `Ascii`, lapis for
    // `Utf16Le`", which is how the two encodings are told apart on the page.
    words[last].punctus = Some(match kind {
        StringKind::Ascii => Voice::Red,
        StringKind::Utf16Le => Voice::Blue,
    });
    words
}

/// Everything the font cannot draw becomes `?`, exactly as §7.4.4's
/// transliteration would have it; a tab becomes a space.
///
/// **Length is not this function's business.** The colophon goes through here
/// too and it is far longer than a verse — clamping here rather than in
/// [`sanitize_verse`] is a defect this port shipped for one render, and it
/// cut §7.4.5's required contents off after the fingerprint
/// (`the_colophon_carries_everything_the_shared_band_carries` is the test).
#[must_use]
pub fn sanitize(text: &str) -> String {
    text.chars()
        .map(|ch| {
            if ch == '\t' {
                ' '
            } else if font::has_glyph(ch) {
                ch
            } else {
                font::FALLBACK
            }
        })
        .collect()
}

/// [`sanitize`] for one **verse**, clamped to [`MAX_VERSE_CHARS`] characters,
/// plus whether the clamp bound (module docs, row 5).
#[must_use]
pub fn sanitize_verse(text: &str) -> (String, bool) {
    let mut out = String::with_capacity(text.len().min(MAX_VERSE_CHARS * 4));
    let mut overlong = false;
    for (count, ch) in text.chars().enumerate() {
        if count == MAX_VERSE_CHARS {
            overlong = true;
            break;
        }
        out.push(if ch == '\t' {
            ' '
        } else if font::has_glyph(ch) {
            ch
        } else {
            font::FALLBACK
        });
    }
    (out, overlong)
}
