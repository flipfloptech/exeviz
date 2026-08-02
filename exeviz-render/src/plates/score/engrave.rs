//! The engraver: bars in, ink on the page.
//!
//! Two jobs, and §7.13 states both.
//!
//! **Spacing.** *Every stave of a system shares one x-axis built from the
//! union of onsets across the system*, so a chord and the note under it line
//! up vertically; bar widths are proportional to their content
//! ([`crate::score::spacing`]) and then justified to the system width, which
//! is why the bars on a real page are all different widths.
//!
//! **Beaming.** *Groups are cut at the beat, break on a rest or a long note,
//! take stem direction from the group's centre of gravity, and get a slope
//! damped to [`BEAM_DAMPING`] of the raw pitch difference and clamped to
//! [`BEAM_MAX_RISE_SP`]; every stem is then lengthened to meet the beam.*
//! Secondary beams are drawn over maximal runs that carry them, with
//! inward-pointing beamlets for isolated semiquavers.
//!
//! Nothing in this module reads `Features`, and nothing in it takes a
//! `&mut Score`: the two facts together are §7.13's division expressed in
//! signatures, and [`super::ledger`] is the third.

use crate::canvas::Point;

use super::glyphs::{
    Barline, Pen, TextStyle, BARLINE_THIN, BEAM, BEAM_PITCH, HEAD_B, HEAD_HALF_W, STEM, STEM_LEN,
};

/// [`STEM_LEN`] under its §7.13 name, re-exported so a test can quote the
/// stem's length without reaching into the glyph module.
pub const STEM_LEN_SP: f64 = STEM_LEN;
use super::ledger::Ledger;
use super::Sheet;
use crate::score::model::{Accidental, Bar, BarEnd, Event, Score, Voice, TICKS_PER_BEAT};
use crate::score::spacing::LEFT_PAD;
use crate::score::{page as pagedef, spacing};

/// §7.13's beam damping: *"a slope damped to 0.38 of the raw pitch
/// difference"*. An engraver never draws the raw pitch line.
pub const BEAM_DAMPING: f64 = 0.38;

/// §7.13's beam clamp, in staff spaces: *"and clamped to 1.5 sp"*.
pub const BEAM_MAX_RISE_SP: f64 = 1.5;

/// Where a dynamic hangs when the bar's music leaves room for it: staff spaces
/// below the middle line.
pub const DYNAMIC_DROP_SP: f64 = 4.3;

/// How far below the bar's own lowest ink a dynamic is pushed when it does
/// not.
pub const DYNAMIC_CLEAR_SP: f64 = 1.1;

/// And where it stops. §7.13: *"a trill 3 sp above a notehead and a dynamic
/// 4.5 sp below the middle line are the same `y` at a 9 sp stave pitch, so
/// **both clamp**"* — the trill's clamp shipped and the dynamic's did not,
/// which review caught as a collision on `ls` bar 30 and `bat` bar 16. A
/// dynamic's cap is 1.7 sp and the next stave's top line is 7 sp down, so a
/// baseline here leaves 0.6 sp of air below it.
pub const DYNAMIC_FLOOR_SP: f64 = 6.4;

/// Where the page's staves sit.
#[derive(Debug, Clone, Copy)]
pub(super) struct Page {
    /// One staff space, in pixels — the rastral.
    pub(super) sp: f64,
    /// Left edge of a system.
    pub(super) left: f64,
    /// Right edge.
    pub(super) right: f64,
    /// Middle line of the first stave of the first system.
    pub(super) top: f64,
    /// Middle-line to middle-line distance inside a system.
    pub(super) stave_pitch: f64,
    /// Extra distance between the last stave of a system and the first of the
    /// next.
    pub(super) system_gap: f64,
}

impl Page {
    fn system_height(&self, staves: usize) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let gaps = (staves.max(1) - 1) as f64;
        gaps * self.stave_pitch + 4.0 * self.sp
    }
}

/// One system: a range of bars and the x-axis they were justified onto.
#[derive(Debug, Clone)]
pub(super) struct System {
    pub(super) first_bar: usize,
    pub(super) bars: Vec<BarLayout>,
    pub(super) x0: f64,
    pub(super) x1: f64,
    pub(super) top: f64,
    /// The factor this system's bars were stretched by to fill it — 1.0 is
    /// their natural width, and the clamp is `[0.55, 1.45]`.
    pub(super) justification: f64,
}

/// One bar's x-axis, in staff spaces before justification.
#[derive(Debug, Clone)]
pub(super) struct BarLayout {
    /// `(tick, offset from the bar's left edge)`.
    onsets: Vec<(u32, f64)>,
    width: f64,
    /// Filled in by justification.
    x: f64,
    /// Pixels per staff space, including this system's justification stretch.
    scale: f64,
}

impl BarLayout {
    fn x_of(&self, tick: u32) -> f64 {
        let mut offset = self.onsets.last().map_or(LEFT_PAD, |&(_, off)| off);
        for &(onset, value) in &self.onsets {
            if onset == tick {
                offset = value;
                break;
            }
        }
        self.x + offset * self.scale
    }

    /// The bar's right edge — where its barline is drawn.
    fn end(&self) -> f64 {
        self.x + self.width * self.scale
    }

    fn centre(&self) -> f64 {
        self.x + self.width * self.scale / 2.0
    }
}

/// Measure one bar onto the shared x-axis.
fn measure(bar: &Bar, bar_ticks: u32) -> BarLayout {
    let (onsets, width) = spacing::measure(bar, bar_ticks);
    BarLayout {
        onsets,
        width,
        x: 0.0,
        scale: 1.0,
    }
}

/// Break the score into systems and justify each one.
///
/// `per_system` forces the even distribution the planner already settled on,
/// which is what an engraver does once the page's bar count is fixed, so that
/// the last system is as full as the first.
pub(super) fn layout(
    score: &Score,
    page: &Page,
    max_systems: usize,
    per_system: usize,
) -> Vec<System> {
    let bar_ticks = score.bar_ticks();
    let measured: Vec<BarLayout> = score
        .bars
        .iter()
        .map(|bar| measure(bar, bar_ticks))
        .collect();

    let mut systems = Vec::new();
    let mut index = 0_usize;
    let mut system_index = 0_usize;
    while index < measured.len() && system_index < max_systems {
        let x0 = page.left;
        // Clef, key signature and (first system only) time signature, plus the
        // space an engraver leaves before the first note.
        let prefix = pagedef::prefix_sp(score.key, system_index == 0) * page.sp;
        let music_x = x0 + prefix;
        let available = page.right - music_x;

        let mut taken = Vec::new();
        let mut total = 0.0;
        while index + taken.len() < measured.len() && taken.len() < per_system {
            let candidate = &measured[index + taken.len()];
            total += candidate.width * page.sp;
            taken.push(candidate.clone());
        }
        if taken.is_empty() {
            break;
        }
        // Justify to the system width — but never stretch beyond 1.45×. The
        // last system of a piece is short in every engraved score ever
        // printed; it ends at the final barline and the staves stop there.
        let scale = if total > 0.0 {
            (available / total).clamp(0.55, 1.45)
        } else {
            1.0
        };
        let mut cursor = music_x;
        for bar in &mut taken {
            bar.x = cursor;
            bar.scale = scale * page.sp;
            cursor += bar.width * bar.scale;
        }
        let x1 = cursor.min(page.right).max(music_x + 4.0 * page.sp);
        #[allow(clippy::cast_precision_loss)]
        let row = system_index as f64;
        let top = page.top + row * (page.system_height(score.staves.len()) + page.system_gap);
        systems.push(System {
            first_bar: index,
            bars: taken,
            x0,
            x1,
            top,
            justification: scale,
        });
        index += systems.last().map_or(0, |system| system.bars.len());
        system_index += 1;
    }
    systems
}

/// Draw every system, claiming a permit for every notehead that reaches the
/// page (§11.12 item 2).
pub(super) fn draw(
    pen: &mut Pen<'_>,
    score: &Score,
    page: &Page,
    systems: &[System],
    sheet: Sheet,
    ledger: &mut Ledger,
) {
    for (system_index, system) in systems.iter().enumerate() {
        draw_system(pen, score, page, system, system_index, sheet, ledger);
    }
}

fn draw_system(
    pen: &mut Pen<'_>,
    score: &Score,
    page: &Page,
    system: &System,
    index: usize,
    sheet: Sheet,
    ledger: &mut Ledger,
) {
    let first = index == 0;
    let sp = page.sp;
    let staves = score.staves.len();
    #[allow(clippy::cast_precision_loss)]
    let mids: Vec<f64> = (0..staves)
        .map(|stave| system.top + stave as f64 * page.stave_pitch)
        .collect();
    let top = mids[0] - 2.0 * sp;
    let bottom = mids[staves - 1] + 2.0 * sp;

    // --- the ruling: the sheet a printer sold before a note was written ----
    if sheet.ruled() {
        for &mid in &mids {
            pen.stave(system.x0, system.x1, mid);
        }
        pen.vrule(system.x0, top, bottom, BARLINE_THIN);
        pen.bracket(system.x0 - 0.75 * sp, top, bottom);
    }
    if !sheet.written() {
        return;
    }

    // Instrument names: in full on the first system, abbreviated after.
    for (stave, spec) in score.staves.iter().enumerate() {
        let label = if first { &spec.name } else { &spec.abbrev };
        let cap = if first { 1.35 * sp } else { 1.2 * sp };
        pen.text_right(
            label,
            system.x0 - 1.9 * sp,
            mids[stave] + 0.45 * cap,
            cap,
            TextStyle::plain(1.15),
        );
    }

    // Clefs, key signatures, and the time signature on the first system.
    for (stave, spec) in score.staves.iter().enumerate() {
        let mid = mids[stave];
        let mut cursor = system.x0 + 1.55 * sp;
        if spec.bass {
            pen.clef_bass(cursor, mid - sp);
        } else {
            pen.clef_treble(cursor, mid + sp);
        }
        cursor += 2.1 * sp;
        cursor += key_signature(pen, cursor, mid, score.key, spec.bass);
        if first {
            time_signature(pen, cursor + 0.55 * sp, mid, score.beats);
        }
    }

    for (bar_index, bar_layout) in system.bars.iter().enumerate() {
        let bar = &score.bars[system.first_bar + bar_index];
        draw_bar(
            pen,
            bar,
            bar_layout,
            score.bar_ticks(),
            &mids,
            top,
            bottom,
            ledger,
        );
    }

    // A boxed rehearsal letter at each system start after the first.
    if let Some(bar_layout) = system.bars.first() {
        if index > 0 {
            #[allow(clippy::cast_possible_truncation)]
            let letter = ((index - 1) % 26) as u8;
            let mark = char::from(b'A' + letter).to_string();
            rehearsal_mark(pen, &mark, bar_layout.x, top);
        }
    }
}

fn rehearsal_mark(pen: &mut Pen<'_>, mark: &str, x: f64, top: f64) {
    let sp = pen.sp();
    let cap = 1.75 * sp;
    let style = TextStyle::plain(1.7);
    let width = pen.text_width(mark, cap, style);
    let baseline = top - 2.5 * sp;
    pen.text(mark, Point::new(x + 0.55 * sp, baseline), cap, style);
    let (bx0, by0) = (x - 0.15 * sp, baseline - cap - 0.4 * sp);
    let (bx1, by1) = (x + width + 1.25 * sp, baseline + 0.45 * sp);
    pen.hrule(bx0, bx1, by0, 0.13);
    pen.hrule(bx0, bx1, by1, 0.13);
    pen.vrule(bx0, by0, by1, 0.13);
    pen.vrule(bx1, by0, by1, 0.13);
}

/// Draw the key signature; returns the width consumed.
fn key_signature(pen: &mut Pen<'_>, x: f64, mid: f64, key: i32, bass: bool) -> f64 {
    let sp = pen.sp();
    // Positions of the sharps and flats, in diatonic steps from the middle
    // line of a treble stave; a bass stave is two steps lower.
    const SHARPS: [i32; 5] = [8, 5, 9, 6, 3];
    const FLATS: [i32; 5] = [4, 7, 3, 6, 2];
    let shift = if bass { -2 } else { 0 };
    let count = key.unsigned_abs().min(5) as usize;
    for index in 0..count {
        let position = if key > 0 {
            SHARPS[index] + shift
        } else {
            FLATS[index] + shift
        };
        let y = mid - f64::from(position) * 0.5 * sp;
        #[allow(clippy::cast_precision_loss)]
        let slot = index as f64;
        pen.accidental(
            x + slot * 1.05 * sp,
            y,
            if key > 0 {
                Accidental::Sharp
            } else {
                Accidental::Flat
            },
        );
    }
    #[allow(clippy::cast_precision_loss)]
    let width = count as f64 * 1.05 * sp;
    width
}

fn time_signature(pen: &mut Pen<'_>, x: f64, mid: f64, beats: u32) {
    let sp = pen.sp();
    pen.numeral(x + 0.7 * sp, mid - sp, beats);
    pen.numeral(x + 0.7 * sp, mid + sp, 4);
}

#[allow(clippy::too_many_arguments)]
fn draw_bar(
    pen: &mut Pen<'_>,
    bar: &Bar,
    layout: &BarLayout,
    bar_ticks: u32,
    mids: &[f64],
    top: f64,
    bottom: f64,
    ledger: &mut Ledger,
) {
    let sp = pen.sp();

    if bar.start_repeat {
        pen.barline(layout.x - 0.2 * sp, top, bottom, Barline::RepeatStart);
        for &mid in mids {
            pen.repeat_dots(layout.x + 1.0 * sp, mid);
        }
    }

    for (stave, voice) in bar.voices.iter().enumerate() {
        if stave >= mids.len() {
            break;
        }
        draw_voice(
            pen,
            voice,
            layout,
            mids[stave],
            bar_ticks,
            bar.number,
            stave,
            ledger,
        );
        // Dynamics live under their own stave, below the music **the mark
        // itself stands under** and above the next stave (§7.13's clamp) —
        // and where the music leaves no room at the head of the bar, the mark
        // steps to the right until it finds some, which is what an engraver
        // does with it.
        let slot = dynamic_slot(pen, voice, layout, mids[stave]);
        let mark_x = slot.x;
        let base = dynamic_baseline(mids[stave], sp, slot.floor);
        if voice.dynamic.is_some() {
            ledger.place(super::ledger::PlacedDynamic {
                bar: bar.number,
                stave,
                mid: mids[stave],
                sp,
                baseline: base,
                floor: slot.floor,
                head_floor: slot.head_floor,
                steps: slot.steps,
            });
        }
        if let Some(mark) = &voice.dynamic {
            pen.text(
                mark.as_str(),
                Point::new(mark_x, base),
                1.7 * sp,
                TextStyle {
                    slant: 0.30,
                    weight: 2.1,
                    tracking: -0.06,
                },
            );
        }
        if let Some(crescendo) = voice.hairpin {
            let from = mark_x + (DYNAMIC_WIDTH_SP + 0.9) * sp;
            let to = (layout.end() - 1.2 * sp).min(from + 7.0 * sp);
            if to - from > 3.5 * sp {
                pen.hairpin(from, to, base - 0.6 * sp, crescendo);
            }
        }
    }

    // Bar number, above the top stave.
    pen.text(
        &bar.number.to_string(),
        Point::new(layout.x + 0.5 * sp, top - 1.3 * sp),
        0.95 * sp,
        TextStyle::plain(1.0),
    );

    if let Some(tempo) = &bar.tempo {
        pen.text(
            tempo,
            Point::new(layout.x + 0.7 * sp, top - 3.9 * sp),
            2.0 * sp,
            TextStyle::italic(1.35),
        );
    }

    if let Some(volta) = bar.volta {
        let y = top - 2.0 * sp;
        pen.hrule(layout.x, layout.end(), y, 0.12);
        pen.vrule(layout.x, y, y + 1.1 * sp, 0.12);
        pen.text(
            &format!("{volta}."),
            Point::new(layout.x + 0.45 * sp, y + 1.05 * sp),
            1.0 * sp,
            TextStyle::plain(1.0),
        );
    }

    let x = layout.end();
    match bar.end {
        BarEnd::Single => pen.barline(x, top, bottom, Barline::Single),
        BarEnd::Double => pen.barline(x, top, bottom, Barline::Double),
        BarEnd::Final => pen.barline(x - 0.2 * sp, top, bottom, Barline::Final),
        BarEnd::RepeatEnd => {
            pen.barline(x - 0.2 * sp, top, bottom, Barline::RepeatEnd);
            for &mid in mids {
                pen.repeat_dots(x - 1.5 * sp, mid);
            }
        }
    }
}

/// How far into its bar a dynamic is set, in staff spaces.
pub const DYNAMIC_INSET_SP: f64 = 1.0;

/// How wide the widest of them is — `mp`, `mf` at a 1.7 sp cap.
pub const DYNAMIC_WIDTH_SP: f64 = 2.9;

/// How far right a dynamic may step to find room, in staff spaces, and how
/// many steps it may take. Fixed counts, never a search that converges
/// (§10 mechanism 4).
pub const DYNAMIC_STEP_SP: f64 = 1.0;
/// The number of those steps.
pub const DYNAMIC_STEPS: u32 = 6;

/// The x a dynamic is set at and the ink it has to clear there: the first of
/// [`DYNAMIC_STEPS`] positions across the head of the bar at which the mark
/// clears the music, or the first position when none of them does — which is
/// the clamp's residual and is measured rather than assumed
/// (`the_dynamic_clears_the_music_it_stands_over`).
fn dynamic_slot(pen: &Pen<'_>, voice: &Voice, layout: &BarLayout, mid: f64) -> Slot {
    let sp = pen.sp();
    let cap = 1.7 * sp;
    let mut first = None;
    for step in 0..DYNAMIC_STEPS {
        let x = layout.x + (DYNAMIC_INSET_SP + f64::from(step) * DYNAMIC_STEP_SP) * sp;
        if x + DYNAMIC_WIDTH_SP * sp > layout.end() {
            break;
        }
        let floor = voice_floor(
            pen,
            voice,
            mid,
            |onset| layout.x_of(onset),
            (x - 0.9 * sp, x + DYNAMIC_WIDTH_SP * sp),
        );
        let head_floor = *first.get_or_insert(floor);
        if dynamic_baseline(mid, sp, floor) - cap >= floor {
            return Slot {
                x,
                floor,
                head_floor,
                steps: step,
            };
        }
    }
    let head_floor = first.unwrap_or(mid + 2.0 * sp);
    Slot {
        x: layout.x + DYNAMIC_INSET_SP * sp,
        floor: head_floor,
        head_floor,
        steps: 0,
    }
}

/// Where a dynamic ended up, and what it had to clear to get there.
struct Slot {
    x: f64,
    floor: f64,
    head_floor: f64,
    steps: u32,
}

/// Where a dynamic's baseline goes: [`DYNAMIC_DROP_SP`] below the middle line,
/// pushed to [`DYNAMIC_CLEAR_SP`] under the bar's own lowest ink when the
/// music comes down that far, and clamped at [`DYNAMIC_FLOOR_SP`] so it never
/// reaches the stave below (§7.13).
#[must_use]
pub fn dynamic_baseline(mid: f64, sp: f64, floor_ink: f64) -> f64 {
    (mid + DYNAMIC_DROP_SP * sp)
        .max(floor_ink + DYNAMIC_CLEAR_SP * sp)
        .min(mid + DYNAMIC_FLOOR_SP * sp)
}

/// The lowest `y` this voice puts **notehead and beam** ink at within one x
/// span — what a dynamic underneath has to clear.
///
/// Two choices in that sentence, and both are the engraving convention rather
/// than convenience. **The span**: a mark clears what stands over it, not what
/// the other end of the bar is doing, which is how an engraver reads the page
/// and is the difference between reaching the clamp on 33 of 49 marks and on
/// 4. **Noteheads and beams**: a staccato dot is a 0.15 sp disc and an accent
/// a 1.2 sp wedge placed to sit clear, and treating either as a floor would
/// drive every mark to the clamp for the sake of ink an engraver does not
/// measure against. Those two are what review named, and they are what this
/// returns.
#[must_use]
pub fn voice_floor(
    pen: &Pen<'_>,
    voice: &Voice,
    mid: f64,
    x_of: impl Fn(u32) -> f64,
    span: (f64, f64),
) -> f64 {
    let sp = pen.sp();
    let mut floor = mid + 2.0 * sp;
    for event in &voice.events {
        if event.is_rest() {
            continue;
        }
        let x = x_of(event.onset);
        if x < span.0 || x > span.1 {
            continue;
        }
        let lowest = event.pitches.iter().copied().min().unwrap_or(0);
        let highest = event.pitches.iter().copied().max().unwrap_or(0);
        let up = f64::from(highest + lowest) / 2.0 <= 0.0;
        let head = pen.staff_y(mid, lowest);
        // The head's own bottom edge, and — when the stem points down — the
        // stem tip, which is where a beam sits.
        floor = floor.max(head + HEAD_B * sp);
        if !up {
            floor = floor.max(head + STEM_LEN * sp);
        }
    }
    floor
}

/// How many beams a duration carries.
pub(super) fn beams_for(dur: u32) -> u32 {
    match dur {
        1 => 2,
        2 | 3 => 1,
        _ => 0,
    }
}

/// Which rest shape a duration takes, and whether it is dotted.
///
/// §7.13: *"rests are chosen per duration; dotted values get their dot in a
/// space"* — and a bar of silence is handled by the caller, because
/// *"a bar of silence is always a centred semibreve rest whatever the metre"*
/// is a rule about the bar rather than about the duration.
pub(super) fn rest_shape(dur: u32) -> (u32, bool) {
    match dur {
        1 => (4, false),
        2 => (3, false),
        3 => (3, true),
        4 => (2, false),
        6 => (2, true),
        8 => (1, false),
        12 => (1, true),
        _ => (0, false),
    }
}

#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn draw_voice(
    pen: &mut Pen<'_>,
    voice: &Voice,
    layout: &BarLayout,
    mid: f64,
    bar_ticks: u32,
    bar_number: u32,
    stave: usize,
    ledger: &mut Ledger,
) {
    let sp = pen.sp();
    let y_of = |position: i32| mid - f64::from(position) * 0.5 * sp;

    // --- rests -------------------------------------------------------------
    for event in &voice.events {
        if !event.is_rest() {
            continue;
        }
        // A bar's worth of silence is a semibreve rest in every time
        // signature, centred in the bar — never a dotted minim.
        if event.dur == bar_ticks {
            pen.rest(layout.centre(), mid, 0);
            continue;
        }
        let (shape, dotted) = rest_shape(event.dur);
        let x = layout.x_of(event.onset) + 0.3 * sp;
        pen.rest(x, mid, shape);
        if dotted {
            pen.disc(Point::new(x + 0.95 * sp, mid - 0.5 * sp), 0.16);
        }
    }

    // --- beam groups -------------------------------------------------------
    let notes: Vec<usize> = (0..voice.events.len())
        .filter(|&index| !voice.events[index].is_rest())
        .collect();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    let mut previous_end = u32::MAX;
    for &index in &notes {
        let event = &voice.events[index];
        let beamable = beams_for(event.dur) > 0;
        let same_beat = event.onset / TICKS_PER_BEAT
            == current.first().map_or(u32::MAX, |&first| {
                voice.events[first].onset / TICKS_PER_BEAT
            });
        let contiguous = previous_end == event.onset;
        if beamable && !current.is_empty() && same_beat && contiguous {
            current.push(index);
        } else {
            if current.len() > 1 {
                groups.push(core::mem::take(&mut current));
            } else {
                current.clear();
            }
            if beamable {
                current.push(index);
            }
        }
        previous_end = event.onset + event.dur;
    }
    if current.len() > 1 {
        groups.push(current);
    }

    let in_group: Vec<bool> = {
        let mut flags = vec![false; voice.events.len()];
        for group in &groups {
            for &index in group {
                flags[index] = true;
            }
        }
        flags
    };

    // --- noteheads, accidentals, ledgers ------------------------------------
    for &index in &notes {
        let event = &voice.events[index];
        let x = layout.x_of(event.onset);
        // Every notehead on the page comes through here, and a permit can only
        // be had from the model's own event (§7.13's division, in code).
        for head in ledger.claim(bar_number, stave, event) {
            let position = head.position();
            // The centre is the pen's, computed from the permit: this call
            // cannot place a claimed note anywhere but on its own line, and
            // what hangs off the head — its ledger lines, its dot — hangs off
            // the point the pen returns rather than off a second computation
            // of it.
            let centre = pen.notehead(x, mid, &head);
            // Ledger lines.
            let mut line = 6;
            while line <= position {
                pen.ledger(x, y_of(line));
                line += 2;
            }
            let mut line = -6;
            while line >= position {
                pen.ledger(x, y_of(line));
                line -= 2;
            }
            if head.dotted() {
                // A dot sits in a space, so a note on a line takes it half a
                // space up from its own centre.
                let dot_y = centre.y - if position % 2 == 0 { 0.5 * sp } else { 0.0 };
                pen.disc(Point::new(x + 1.1 * sp, dot_y), 0.16);
            }
        }
        if let Some((position, kind)) = event.accidental {
            pen.accidental(x - 1.35 * sp, y_of(position), kind);
        }
    }

    // --- stems and flags for unbeamed notes ---------------------------------
    for &index in &notes {
        if in_group[index] {
            continue;
        }
        let event = &voice.events[index];
        if !super::ledger::Head::for_duration(event.dur).stemmed() {
            continue; // a semibreve has no stem
        }
        let x = layout.x_of(event.onset);
        let highest = event.pitches.iter().copied().max().unwrap_or(0);
        let lowest = event.pitches.iter().copied().min().unwrap_or(0);
        let up = f64::from(highest + lowest) / 2.0 <= 0.0;
        let from = if up { y_of(highest) } else { y_of(lowest) };
        let tip = if up {
            from - STEM_LEN * sp
        } else {
            from + STEM_LEN * sp
        };
        pen.stem(x, from, tip, up);
        let beams = beams_for(event.dur);
        if beams > 0 {
            let stem_x = x + if up { 1.0 } else { -1.0 } * (HEAD_HALF_W - STEM / 2.0) * sp;
            pen.flag(stem_x, tip, up, beams);
        }
    }

    // --- beamed groups -------------------------------------------------------
    for group in &groups {
        draw_beam_group(pen, voice, group, layout, mid);
    }

    // --- articulations -------------------------------------------------------
    for &index in &notes {
        let event = &voice.events[index];
        let x = layout.x_of(event.onset);
        let highest = event.pitches.iter().copied().max().unwrap_or(0);
        let lowest = event.pitches.iter().copied().min().unwrap_or(0);
        // Articulations sit on the side away from the stem.
        let stem_up = f64::from(highest + lowest) / 2.0 <= 0.0;
        if event.staccato {
            let position = if stem_up { lowest - 2 } else { highest + 2 };
            pen.staccato(x, y_of(position));
        }
        if event.accent {
            let position = if stem_up { lowest - 3 } else { highest + 3 };
            pen.accent(x, y_of(position));
        }
        if event.trill {
            // Clamped to just above this stave: a trill that floats free ends
            // up in the dynamics of the stave overhead (§7.13).
            let y = y_of(highest + 3).max(mid - 3.6 * sp);
            pen.trill(x, y, 3.2 * sp);
        }
    }

    // --- slurs over beamed groups --------------------------------------------
    if voice.legato {
        for group in &groups {
            if group.len() < 4 {
                continue;
            }
            let first = &voice.events[group[0]];
            let last = &voice.events[group[group.len() - 1]];
            #[allow(clippy::cast_precision_loss)]
            let mean: f64 = group
                .iter()
                .map(|&index| f64::from(voice.events[index].pitches[0]))
                .sum::<f64>()
                / group.len() as f64;
            // Stems one way, slur the other — always outside the noteheads,
            // and clear of *every* note in the group, not just its ends
            // (§7.13's first engraving failure).
            let stem_up = mean <= 0.0;
            let extreme = group
                .iter()
                .map(|&index| {
                    let pitches = &voice.events[index].pitches;
                    if stem_up {
                        pitches.iter().copied().min().unwrap_or(0)
                    } else {
                        pitches.iter().copied().max().unwrap_or(0)
                    }
                })
                .fold(if stem_up { i32::MAX } else { i32::MIN }, |acc, value| {
                    if stem_up {
                        acc.min(value)
                    } else {
                        acc.max(value)
                    }
                });
            let y = y_of(extreme) + if stem_up { 1.7 * sp } else { -1.7 * sp };
            let (x0, x1) = (
                layout.x_of(first.onset) - 0.15 * sp,
                layout.x_of(last.onset) + 0.15 * sp,
            );
            if x1 - x0 < 3.0 * sp {
                continue;
            }
            pen.slur(Point::new(x0, y), Point::new(x1, y), !stem_up);
        }
    }
}

/// The slope one beam group is drawn at, in pixels of rise over the group's
/// run — §7.13's damped, clamped slope, as a function so it can be measured
/// without a render.
#[must_use]
pub fn beam_rise(raw_rise: f64, sp: f64) -> f64 {
    (raw_rise * BEAM_DAMPING).clamp(-BEAM_MAX_RISE_SP * sp, BEAM_MAX_RISE_SP * sp)
}

fn draw_beam_group(
    pen: &mut Pen<'_>,
    voice: &Voice,
    group: &[usize],
    layout: &BarLayout,
    mid: f64,
) {
    let sp = pen.sp();
    let y_of = |position: i32| mid - f64::from(position) * 0.5 * sp;
    let events: Vec<&Event> = group.iter().map(|&index| &voice.events[index]).collect();

    #[allow(clippy::cast_precision_loss)]
    let mean: f64 = events
        .iter()
        .map(|event| {
            let high = event.pitches.iter().copied().max().unwrap_or(0);
            let low = event.pitches.iter().copied().min().unwrap_or(0);
            f64::from(high + low) / 2.0
        })
        .sum::<f64>()
        / events.len() as f64;
    let up = mean <= 0.0;

    let xs: Vec<f64> = events
        .iter()
        .map(|event| {
            layout.x_of(event.onset) + if up { 1.0 } else { -1.0 } * (HEAD_HALF_W - STEM / 2.0) * sp
        })
        .collect();
    let heads: Vec<f64> = events
        .iter()
        .map(|event| {
            let extreme = if up {
                event.pitches.iter().copied().max().unwrap_or(0)
            } else {
                event.pitches.iter().copied().min().unwrap_or(0)
            };
            y_of(extreme)
        })
        .collect();

    // Damped, clamped slope (§7.13).
    let raw = heads[heads.len() - 1] - heads[0];
    let run = (xs[xs.len() - 1] - xs[0]).max(0.001);
    let slope = beam_rise(raw, sp) / run;

    let mut anchor = f64::MAX;
    for (index, &head) in heads.iter().enumerate() {
        let candidate = if up {
            head - STEM_LEN * sp - slope * (xs[index] - xs[0])
        } else {
            -(head + STEM_LEN * sp - slope * (xs[index] - xs[0]))
        };
        anchor = anchor.min(candidate);
    }
    let anchor = if up { anchor } else { -anchor };
    let beam_y = |x: f64| anchor + slope * (x - xs[0]);
    let thickness = if up { BEAM * sp } else { -BEAM * sp };

    // Every stem is lengthened to meet the beam (§7.13).
    for (index, event) in events.iter().enumerate() {
        let head_extreme = if up {
            event.pitches.iter().copied().max().unwrap_or(0)
        } else {
            event.pitches.iter().copied().min().unwrap_or(0)
        };
        pen.stem(
            layout.x_of(event.onset),
            y_of(head_extreme),
            beam_y(xs[index]) + thickness,
            up,
        );
    }

    // Primary beam.
    let x_first = xs[0] - if up { 0.0 } else { STEM * sp / 2.0 };
    let x_last = xs[xs.len() - 1] + if up { STEM * sp / 2.0 } else { 0.0 };
    pen.beam(x_first, beam_y(x_first), x_last, beam_y(x_last), thickness);

    // Secondary beams over the maximal runs that carry them.
    let levels = events
        .iter()
        .map(|event| beams_for(event.dur))
        .collect::<Vec<_>>();
    let deepest = levels.iter().copied().max().unwrap_or(1);
    for level in 2..=deepest {
        let offset = f64::from(level - 1) * BEAM_PITCH * sp * if up { 1.0 } else { -1.0 };
        let mut index = 0;
        while index < levels.len() {
            if levels[index] < level {
                index += 1;
                continue;
            }
            let start = index;
            while index + 1 < levels.len() && levels[index + 1] >= level {
                index += 1;
            }
            if start == index {
                // A lone short note gets a beamlet pointing into the group.
                let stub = 0.95 * sp;
                let (a, b) = if start == 0 {
                    (xs[start], xs[start] + stub)
                } else {
                    (xs[start] - stub, xs[start])
                };
                pen.beam(a, beam_y(a) + offset, b, beam_y(b) + offset, thickness);
            } else {
                let (a, b) = (xs[start], xs[index]);
                pen.beam(a, beam_y(a) + offset, b, beam_y(b) + offset, thickness);
            }
            index += 1;
        }
    }
}
