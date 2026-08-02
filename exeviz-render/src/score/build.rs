//! `Features` in, a [`Score`] out. **Every musical decision is made here**
//! (§13.1).
//!
//! §13.3's core mapping, in the order that section states it:
//!
//! | musical dimension | feature | rule |
//! |---|---|---|
//! | note value | `Function::len_hist` | instruction length 1–15 → ticks [`LEN_TICKS`], scaled by the stave's pace |
//! | the time axis | `CodeTexture` span `instr_count` | bar boundaries at equal **instruction** counts, not equal addresses ([`Clock`]) |
//! | stave assignment | `call_edges` + `opclass_mix` | `0.64 ×` call-hierarchy position + `0.36 ×` opcode timbre, banded at equal instruction mass |
//! | melodic motion | `opclass_mix_b64` | each class is a gesture ([`CLASS_MOTION`]) |
//! | who plays, how much | share of the window's instructions | a stave's share × stave count |
//! | where a line enters | where that stave's code starts in the window | an instrument enters where its stratum enters |
//! | dynamics | `EntropyCurve::mean_q` over the bar's file range | 3.9 bits → *pp*, 6.5 → *ff*, printed on change |
//! | repeat marks | `loop_depth_max` of the bar's dominant function | ≥ 5 closes, ≥ 6 opens, ≥ 7 adds a first-time bar |
//! | ornaments | `cyclomatic`, `branch_count` | slurs where branch density is low, staccato and accents where high |
//! | tempo | share of functions containing loops | then trimmed by mean instruction length |
//! | metre | whole-binary branch rate | > 11% conditional branches → 3/4, else 4/4 |
//! | key | whole-file entropy mean | magnitude 1–5, sharps above 6 bits and flats below |
//! | movements | executable `TextureRun`s | a double barline and a new tempo heading at each code section |
//! | number of staves | longest chain in the call graph | clamped to 4–6 (§12.3) |
//! | plate number | `identity.fingerprint[..10]` | bottom centre, where an engraver puts it |
//!
//! The **page shape is decided here too**, and deliberately: the page *is* the
//! piece, so "how many bars" is a musical question. It is answered by two
//! constraints at once — the plate must be full, and the piece must run under
//! [`TARGET_MAX_SECONDS`] (§13.5). Fewer bars is not less binary: a bar is a
//! quantile of the whole instruction stream, so a shorter piece samples the
//! same program more coarsely and never truncates it.
//!
//! # The two rules that were measured rather than chosen
//!
//! [`BuildPort`] keeps both of §13.3's rejected rules as live controls, which
//! is §11.8.1 rule 4's parameter reconstruction: the numbers this module's
//! documentation quotes are re-measured on every run by
//! `score_corpus`'s tests rather than remembered.
//!
//! * **[`ChordRule::Dominance`]** — "`mov` is the plurality of nearly every
//!   window, so a dominance rule gives every bar the same triad and the
//!   harmony never moves".
//! * **[`Clock::Address`]** — "using the address axis directly made one
//!   subject spend the first seven bars of the page nearly silent".

use exeviz_core::features::{Arch, BinaryFormat, CallTarget, Features, Function, TextureRun};

use crate::seed::{LayerNoise, PlateSeeds};

use super::model::{
    Accidental, Bar, BarEnd, Event, Mode, Pos, Score, StaveSpec, Treatment, Voice, LEVEL_NAMES,
    SCORE_VERSION, TICKS_PER_BEAT,
};
use super::orchestration::Orchestration;
use super::{page, spacing};

/// Longest piece the plate will write, in seconds (§13.5). A page is one page.
pub const TARGET_MAX_SECONDS: f64 = 84.0;

/// Note values the engraver can draw, in ticks.
pub const VALUES: [u32; 8] = [1, 2, 3, 4, 6, 8, 12, 16];

/// Instruction length (1..=15) → ticks (§13.3's note-value row).
pub const LEN_TICKS: [u32; 15] = [1, 1, 2, 2, 3, 3, 4, 4, 6, 6, 8, 8, 12, 16, 16];

/// §12.3's stave cap: "4–6 staves".
pub const MAX_STAVES: usize = 6;
/// The other end of the same row.
pub const MIN_STAVES: usize = 4;

/// Which stave height an opcode family sings at, indexed by `OpClass`.
const FAMILY_HEIGHT: [f64; 16] = [
    0.45, 0.40, 0.30, 0.55, 0.20, 0.85, 0.60, 0.70, 0.75, 0.95, 0.10, 0.05, 0.50, 0.90, 0.65, 0.35,
];

/// Opcode class → melodic motion: `(scale steps, reverse direction after)`
/// (§13.3).
///
/// Classes are read as *gestures* rather than as absolute pitches: absolute
/// pitches would put most of every line on one note, because `mov` is most of
/// every binary. As motion, that dominance becomes scalar runs while a call
/// leaps, a return falls and turns the line round, and a jump turns it
/// downward.
pub const CLASS_MOTION: [(i32, bool); 16] = [
    (1, false),
    (1, false),
    (2, false),
    (3, false),
    (1, false),
    (-2, false),
    (2, true),
    (-3, true),
    (4, false),
    (-4, true),
    (2, false),
    (5, false),
    (6, false),
    (-5, true),
    (0, false),
    (1, false),
];

/// Opcode class → the scale degree its chord is rooted on.
const CLASS_DEGREE: [usize; 16] = [3, 4, 1, 2, 0, 5, 1, 6, 4, 0, 2, 2, 5, 6, 0, 3];

/// Tempo words and the metronome mark each stands for.
const TEMPI: [(&str, u32); 8] = [
    ("Presto agitato", 168),
    ("Allegro con fuoco", 152),
    ("Allegro moderato", 132),
    ("Allegretto", 116),
    ("Andante con moto", 96),
    ("Andante sostenuto", 80),
    ("Adagio", 66),
    ("Largo maestoso", 52),
];

/// Headings for the movements after the first (§13.3's movement row).
const MOVEMENT_TEMPI: [&str; 6] = [
    "Allegro",
    "Andante",
    "Scherzo. Vivace",
    "Adagio ma non troppo",
    "Allegro vivace",
    "Finale. Presto",
];

/// How the bar's triad is chosen — §13.3's "chosen by lift, not by dominance",
/// with the rejected rule kept as a live control (§11.8.1 rule 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChordRule {
    /// **Shipped.** Which opcode class is unusually present in *this* window
    /// compared with the binary as a whole.
    Lift,
    /// The rejected rule: which class is simply the most present. `mov` wins
    /// nearly every window, so the harmony never moves.
    Dominance,
}

/// Where a bar boundary falls — §13.3's instruction clock, with the rejected
/// address axis kept as a live control (§11.8.1 rule 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Clock {
    /// **Shipped.** Equal *instruction* counts, read off the texture's
    /// per-span counts.
    Instructions,
    /// The rejected axis: equal *addresses*. A field of thin export thunks
    /// then costs as many bars as the dense code beside it.
    Address,
}

/// Every rule this model measured before choosing — §11.8.1 rule 4's
/// reconstruction surface, as a switch rather than as a sentence.
///
/// [`build`] is always [`BuildPort::SHIPPED`], so nothing about the shipped
/// music depends on which binary is in front of it (§7.2.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BuildPort {
    /// How the bar's triad is chosen.
    pub chord: ChordRule,
    /// Where a bar boundary falls.
    pub clock: Clock,
}

impl Default for BuildPort {
    fn default() -> Self {
        BuildPort::SHIPPED
    }
}

impl BuildPort {
    /// What [`build`] uses: §13.3 throughout.
    pub const SHIPPED: BuildPort = BuildPort {
        chord: ChordRule::Lift,
        clock: Clock::Instructions,
    };

    /// Both rejected rules at once — the model §13.3 measured and refused.
    pub const REJECTED: BuildPort = BuildPort {
        chord: ChordRule::Dominance,
        clock: Clock::Address,
    };
}

/// §12.3's row for this plate: "4–6 staves; bars bounded by the page and the
/// 84 s ceiling", and which of them bound while the model was built.
///
/// A cap is a property of the **model**, not of the engraving, because both
/// bounds are musical decisions (§13.5). The plate reads this into its
/// [`CapReport`](crate::plate::CapReport) in §12.3's row order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ScoreCaps {
    /// The call graph offered more strata than [`MAX_STAVES`] staves.
    pub staves: bool,
    /// [`TARGET_MAX_SECONDS`] refused a layout the page had room for.
    pub bars: bool,
}

/// A finished model and the caps that bound while it was built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Built {
    /// The piece.
    pub score: Score,
    /// §12.3's row.
    pub caps: ScoreCaps,
}

/// How a treatment reads the same data (§13.3).
#[derive(Debug, Clone, Copy)]
struct Style {
    /// Note-value multiplier at the top stave and at the bottom one.
    pace: (f64, f64),
    /// Multiplier on how much of each bar a stave plays.
    density: f64,
    /// Multiplier on the chance a note becomes a rest.
    silence: f64,
    /// Constrain pitches to the bar's triad?
    harmony: bool,
    /// Hold one chord for this many bars.
    chord_bars: u32,
    /// Collapse pitch to a small fixed set: rhythm only.
    ostinato: bool,
    /// A held root in the bottom stave, every bar.
    drone: bool,
    /// Multiplier on the tempo.
    tempo_scale: f64,
    /// Shift every dynamic level by this much.
    dynamic_shift: i32,
    /// Bias on the legato test.
    legato_bias: u32,
}

fn style_for(treatment: Treatment) -> Style {
    match treatment {
        // The control. Nothing is imposed: the intervals are the opcode
        // gestures, the durations are the instruction lengths, and whatever
        // harmony happens is an accident of independent lines.
        Treatment::Literal => Style {
            pace: (0.72, 2.02),
            density: 1.30,
            silence: 1.0,
            harmony: false,
            chord_bars: 1,
            ostinato: false,
            drone: false,
            tempo_scale: 1.0,
            dynamic_shift: 0,
            legato_bias: 16,
        },
        // The same notes, pulled onto a harmonic frame the data chooses.
        Treatment::Modal => Style {
            pace: (0.88, 2.30),
            density: 1.16,
            silence: 0.9,
            harmony: true,
            chord_bars: 1,
            ostinato: false,
            drone: false,
            tempo_scale: 0.92,
            dynamic_shift: 0,
            legato_bias: 22,
        },
        // Long tones over a drone: the same strata, heard as sustain.
        Treatment::Ambient => Style {
            pace: (2.8, 5.4),
            density: 0.78,
            silence: 1.5,
            harmony: true,
            chord_bars: 4,
            ostinato: false,
            drone: true,
            tempo_scale: 0.62,
            dynamic_shift: -1,
            legato_bias: 100,
        },
        // Pitch collapsed so the rhythm — the instruction lengths — is all
        // that is left to hear.
        Treatment::Rhythmic => Style {
            pace: (0.55, 1.15),
            density: 1.55,
            silence: 0.65,
            harmony: false,
            chord_bars: 1,
            ostinato: true,
            drone: false,
            tempo_scale: 1.12,
            dynamic_shift: 1,
            legato_bias: 0,
        },
    }
}

/// Counter-based dice: order-independent draws keyed by an element identity
/// (§6.3), so nothing depends on the order bars happen to be generated in.
#[derive(Debug, Clone, Copy)]
struct Dice {
    noise: LayerNoise,
    key: u64,
    step: u64,
}

impl Dice {
    fn new(noise: LayerNoise, key: u64) -> Self {
        Dice {
            noise,
            key: key.wrapping_mul(0x9E37_79B9_7F4A_7C15),
            step: 0,
        }
    }

    fn unit(&mut self) -> f64 {
        self.step += 1;
        self.noise.unit(self.key.wrapping_add(self.step))
    }

    fn below(&mut self, modulus: u64) -> u64 {
        self.step += 1;
        self.noise.below(self.key.wrapping_add(self.step), modulus)
    }
}

/// A function, with the derived facts the mapping needs.
#[derive(Debug, Clone)]
struct Part {
    lo: u64,
    hi: u64,
    ranges: Vec<(u64, u64)>,
    height: f64,
    stave: usize,
    mix: [u32; 16],
    len_weights: [u32; 15],
    cyclomatic: u32,
    branch_rate: f64,
    loop_depth: u16,
    instr: u32,
}

impl Part {
    fn ranges_len(&self) -> u64 {
        self.ranges.iter().map(|&(_, len)| len).sum()
    }

    fn overlap(&self, lo: u64, hi: u64) -> u64 {
        self.ranges
            .iter()
            .map(|&(start, len)| {
                let end = start.saturating_add(len);
                let a = start.max(lo);
                let b = end.min(hi);
                b.saturating_sub(a)
            })
            .sum()
    }
}

/// One movement: an executable span of the texture (§13.3's movement row).
struct Movement<'a> {
    run: &'a TextureRun,
    counts: Vec<u16>,
    section: Option<&'a exeviz_core::features::Section>,
    bars: usize,
}

/// Everything the bar generator reads.
struct Ctx<'a> {
    features: &'a Features,
    parts: Vec<Part>,
    staves: usize,
    stave_specs: Vec<StaveSpec>,
    beats: u32,
    key: i32,
    mode: Mode,
    tonic: usize,
    treatment: Treatment,
    style: Style,
    port: BuildPort,
    noise: LayerNoise,
    span_bytes: u64,
    totals: [u64; 16],
}

/// Turn a sidecar into a piece, in the treatment's own default orchestration.
#[must_use]
pub fn build(features: &Features, treatment: Treatment) -> Score {
    build_with(features, treatment, Orchestration::default_for(treatment))
}

/// Turn a sidecar into a piece, played by a chosen edition.
#[must_use]
pub fn build_with(
    features: &Features,
    treatment: Treatment,
    orchestration: Orchestration,
) -> Score {
    build_ported(features, treatment, orchestration, BuildPort::SHIPPED).score
}

/// The general form: a piece, its caps, and the rules it was built under.
///
/// `port` is [`BuildPort::SHIPPED`] on every path a render takes; the other
/// values exist so §13.3's two rejected rules are measurable rather than
/// remembered (§11.8.1 rule 4).
#[must_use]
#[allow(clippy::too_many_lines)]
pub fn build_ported(
    features: &Features,
    treatment: Treatment,
    orchestration: Orchestration,
    port: BuildPort,
) -> Built {
    let noise = PlateSeeds::from_features(super::SEED_PLATE, features)
        .map(|seeds| seeds.noise(super::LAYER_VOICES))
        // A malformed fingerprint cannot reach here through the CLI (the plate
        // rejects it first); fall back to a fixed stream rather than refuse to
        // make music.
        .unwrap_or_else(|_| LayerNoise::from_u64(0x5C07_E5EE_D000_0001));

    let (positions, longest_chain) = call_positions(features);
    let totals = &features.code.opclass_totals;
    let offered_strata = longest_chain + 1;
    let staves = offered_strata.clamp(MIN_STAVES, MAX_STAVES);
    let mut caps = ScoreCaps {
        staves: offered_strata > MAX_STAVES,
        bars: false,
    };
    let style = style_for(treatment);

    let mut parts: Vec<Part> = Vec::new();
    for (index, function) in features.code.functions.iter().enumerate() {
        if function.instr_count == 0 || function.ranges.is_empty() {
            continue;
        }
        let mix = decode_mix(function);
        let timbre = FAMILY_HEIGHT[family(&mix, totals)];
        // Two thirds call hierarchy, one third timbre: depth decides the
        // register, the opcode family decides which instrument in it plays.
        let height = match positions[index] {
            Some(position) => 0.64 * position + 0.36 * timbre,
            None => timbre,
        };
        let lo = function
            .ranges
            .iter()
            .map(|&(start, _)| start)
            .min()
            .unwrap_or(0);
        let hi = function
            .ranges
            .iter()
            .map(|&(start, len)| start.saturating_add(len))
            .max()
            .unwrap_or(0);
        parts.push(Part {
            lo,
            hi,
            ranges: function.ranges.clone(),
            height,
            stave: 0,
            mix,
            len_weights: function.len_hist,
            cyclomatic: function.cyclomatic,
            branch_rate: f64::from(function.branch_count) / f64::from(function.instr_count.max(1)),
            loop_depth: function.loop_depth_max,
            instr: function.instr_count,
        });
    }
    assign_staves(&mut parts, staves);

    let key = key_signature(features);
    let mode = if key >= 0 { Mode::Major } else { Mode::Minor };
    let beats = beats_for(features);
    let stave_specs = name_staves(&parts, staves, totals, orchestration);

    let ctx = Ctx {
        features,
        stave_specs,
        parts,
        staves,
        beats,
        key,
        mode,
        tonic: 0, // filled in below, once a Score exists to ask
        treatment,
        style,
        port,
        noise,
        span_bytes: u64::from(features.code.texture.span_bytes.max(1)),
        totals: *totals,
    };

    // Tempo: how much of the binary loops. Motoric code drives; a library of
    // straight-line stubs does not.
    let looping = features
        .code
        .functions
        .iter()
        .filter(|function| function.loop_depth_max > 0)
        .count();
    #[allow(clippy::cast_precision_loss)]
    let loop_share = looping as f64 / features.code.functions.len().max(1) as f64;
    #[allow(clippy::cast_possible_truncation)]
    let tempo_index = ((7.0 - loop_share * 20.0) as i64).clamp(0, 7) as usize;
    let (_, base_bpm) = TEMPI[tempo_index];
    let mean_len_all = mean_instruction_length(&ctx.parts);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let bpm = ((f64::from(base_bpm) - (mean_len_all - 3.8) * 14.0) * style.tempo_scale)
        .clamp(40.0, 200.0)
        .round() as u32;
    // The Italian word has to agree with the number under it: a treatment that
    // halves the tempo is not still an Allegro.
    let tempo_name = TEMPI
        .iter()
        .min_by_key(|(_, marked)| marked.abs_diff(bpm))
        .map_or("Andante", |(name, _)| *name);

    let mut score = Score {
        score_version: SCORE_VERSION,
        treatment,
        orchestration,
        fingerprint: features.identity.fingerprint.clone(),
        tool_version: features.tool_version.clone(),
        title: title_of(&features.input.filename),
        subtitle: String::new(),
        opus: format!("Op. {}", features.input.file_size % 200 + 1),
        plate: format!("Exv. {}", prefix(&features.identity.fingerprint, 10)),
        tempo_name: tempo_name.to_owned(),
        bpm,
        beats,
        key,
        mode,
        systems: page::MIN_SYSTEMS,
        bars_per_system: page::MIN_BARS_PER_SYSTEM,
        staves: ctx.stave_specs.clone(),
        bars: Vec::new(),
    };
    score.subtitle = subtitle_of(features);
    let tonic = score.tonic_letter();
    let ctx = Ctx { tonic, ..ctx };

    // --- how much music fits, and how much may sound ----------------------
    //
    // Two constraints at once: the plate must be full, and the piece must run
    // under TARGET_MAX_SECONDS. When the tempo is slow the second one bites
    // first, and the answer is the engraver's own — fewer systems, larger
    // staves, wider bars — not a truncated binary (§13.5).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let max_bars =
        ((TARGET_MAX_SECONDS * f64::from(bpm)) / (60.0 * f64::from(beats))).floor() as usize;
    let max_bars = max_bars.max(page::MIN_BARS_PER_SYSTEM * page::MIN_SYSTEMS);
    let mut chosen = (page::MIN_SYSTEMS, page::MIN_BARS_PER_SYSTEM);
    for systems in (page::MIN_SYSTEMS..=page::max_systems(staves)).rev() {
        let Some(sp) = page::staff_space(systems, staves) else {
            continue;
        };
        let width = page::music_width_sp(sp, key, false);
        let mut per_system = 5;
        // Fixed iteration count, never a convergence loop (§10 mechanism 4).
        for _ in 0..3 {
            let bars = generate(&ctx, systems * per_system);
            let fitted = spacing::bars_that_fit(
                &bars,
                beats * TICKS_PER_BEAT,
                width,
                page::MAX_BARS_PER_SYSTEM,
            )
            .clamp(page::MIN_BARS_PER_SYSTEM, page::MAX_BARS_PER_SYSTEM);
            if fitted == per_system {
                break;
            }
            per_system = fitted;
        }
        chosen = (systems, per_system);
        if systems * per_system <= max_bars {
            break;
        }
        // This layout is one the *page* would have printed and the 84 s
        // ceiling refused: §12.3's `score_bars`.
        caps.bars = true;
    }
    let (systems, mut per_system) = chosen;
    while systems * per_system > max_bars && per_system > page::MIN_BARS_PER_SYSTEM {
        per_system -= 1;
        caps.bars = true;
    }

    score.systems = systems;
    score.bars_per_system = per_system;
    score.bars = generate(&ctx, systems * per_system);
    Built { score, caps }
}

/// Every bar of the piece, given how many there are to write.
fn generate(ctx: &Ctx<'_>, total_bars: usize) -> Vec<Bar> {
    let total_bars = total_bars.max(1);
    let movements = movements(ctx, total_bars);
    let bar_ticks = ctx.beats * TICKS_PER_BEAT;
    let mut bars: Vec<Bar> = Vec::with_capacity(total_bars);
    let mut previous_level = vec![usize::MAX; ctx.staves];
    let mut last_marked = vec![0_u32; ctx.staves];
    let mut last_chord = [0_usize, 2, 4];
    let mut held_chord: Option<(u32, [usize; 3])> = None;

    for (movement_index, movement) in movements.iter().enumerate() {
        let start_va = movement.run.start_va;
        let end_va = start_va + u64::from(movement.run.count) * ctx.span_bytes;
        let instructions: u64 = movement.counts.iter().map(|&value| u64::from(value)).sum();
        // Bar boundaries fall at equal *instruction* counts: a kilobyte of jump
        // thunks is an upbeat, a kilobyte of dense arithmetic is four bars.
        let boundary = |quantile: f64| -> u64 {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let by_address = || start_va + ((end_va - start_va) as f64 * quantile) as u64;
            if ctx.port.clock == Clock::Address || instructions == 0 || movement.counts.is_empty() {
                return by_address();
            }
            #[allow(clippy::cast_precision_loss)]
            let target = instructions as f64 * quantile;
            let mut seen = 0_f64;
            for (index, &value) in movement.counts.iter().enumerate() {
                let next = seen + f64::from(value);
                if next >= target {
                    let within = if value == 0 {
                        0.0
                    } else {
                        (target - seen) / f64::from(value)
                    };
                    #[allow(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        clippy::cast_precision_loss
                    )]
                    let offset = ((index as f64 + within) * ctx.span_bytes as f64) as u64;
                    return start_va + offset;
                }
                seen = next;
            }
            end_va
        };

        for bar_index in 0..movement.bars {
            // Bars see a window half again their own width, so a function that
            // straddles a boundary is heard on both sides of it.
            #[allow(clippy::cast_precision_loss)]
            let span = 1.0 / movement.bars.max(1) as f64;
            #[allow(clippy::cast_precision_loss)]
            let centre = (bar_index as f64 + 0.5) * span;
            let lo = boundary((centre - 0.75 * span).max(0.0));
            let hi = boundary((centre + 0.75 * span).min(1.0)).max(lo + 1);
            #[allow(clippy::cast_possible_truncation)]
            let number = bars.len() as u32 + 1;

            let window = scan(ctx, lo, hi);
            let chord = chord_of(ctx, &window, number, &mut held_chord);
            last_chord = chord;
            let mut voices = Vec::with_capacity(ctx.staves);
            for stave in 0..ctx.staves {
                voices.push(voice_for(
                    ctx,
                    stave,
                    &window,
                    lo,
                    hi,
                    bar_ticks,
                    chord,
                    u64::from(number) * 64 + stave as u64,
                ));
            }

            apply_dynamics(
                ctx,
                movement,
                lo,
                hi,
                number,
                &mut voices,
                &mut previous_level,
                &mut last_marked,
            );

            let loop_depth = window.loop_depth;
            let last_of_movement = bar_index + 1 == movement.bars;
            let last_of_piece = movement_index + 1 == movements.len() && last_of_movement;
            bars.push(Bar {
                number,
                voices,
                start_repeat: loop_depth >= 6,
                end: if last_of_piece {
                    BarEnd::Final
                } else if last_of_movement {
                    BarEnd::Double
                } else if loop_depth >= 5 {
                    BarEnd::RepeatEnd
                } else {
                    BarEnd::Single
                },
                volta: if loop_depth >= 7 { Some(1) } else { None },
                tempo: if bar_index == 0 && movement_index > 0 {
                    Some(MOVEMENT_TEMPI[movement_index % MOVEMENT_TEMPI.len()].to_owned())
                } else {
                    None
                },
            });
        }
    }
    // A degenerate binary (no code at all) still has to produce a page.
    while bars.len() < total_bars {
        #[allow(clippy::cast_possible_truncation)]
        let number = bars.len() as u32 + 1;
        bars.push(Bar {
            number,
            voices: (0..ctx.staves)
                .map(|_| Voice {
                    events: vec![Event::rest(0, bar_ticks)],
                    level: 2,
                    ..Voice::default()
                })
                .collect(),
            start_repeat: false,
            end: if bars.len() + 1 == total_bars {
                BarEnd::Final
            } else {
                BarEnd::Single
            },
            volta: None,
            tempo: None,
        });
    }
    bars.truncate(total_bars);
    if let Some(last) = bars.last_mut() {
        last.end = BarEnd::Final;
        cadence(ctx, last, last_chord, bar_ticks);
    }
    bars
}

/// The last bar is a cadence: every stave sustains one tone of the *final
/// window's own chord* for the whole bar (§13.10: "the last bar is a
/// convention").
///
/// One bar in thirty, and it is what turns a recording that stops into a piece
/// that ends. The chord is still the binary's — it is the triad the last
/// window's opcode mixture chose — so nothing generic is imported; only the
/// convention of holding it, which §7.13 lists as **authored**.
fn cadence(ctx: &Ctx<'_>, bar: &mut Bar, chord: [usize; 3], bar_ticks: u32) {
    for (stave, voice) in bar.voices.iter_mut().enumerate() {
        // Root in the bass, then fifth and third above it.
        let degree = chord[[0, 2, 1, 2, 1, 0][stave % 6]];
        let around: Pos = if stave + 1 == ctx.staves {
            -5
        } else if stave % 2 == 0 {
            1
        } else {
            -2
        };
        let position = nearest_degree(ctx, stave, around, degree);
        voice.events = vec![Event {
            onset: 0,
            dur: bar_ticks,
            pitches: vec![position],
            accidental: None,
            accent: false,
            staccato: false,
            trill: false,
        }];
        voice.legato = true;
        voice.hairpin = None;
    }
}

/// What one bar's window of the instruction stream contains.
struct Window<'a> {
    /// Per stave: `(weight, first VA, source)`.
    staves: Vec<(f64, u64, Option<&'a Part>)>,
    everyone: f64,
    mix: [u64; 16],
    loop_depth: u16,
}

/// One pass over the parts: everything every stave needs from this window.
fn scan<'a>(ctx: &'a Ctx<'_>, lo: u64, hi: u64) -> Window<'a> {
    let mut staves: Vec<(f64, u64, Option<&Part>)> = vec![(0.0, u64::MAX, None); ctx.staves];
    let mut best_overlap = vec![0_u64; ctx.staves];
    let mut everyone = 0.0;
    let mut mix = [0_u64; 16];
    let mut loop_depth = 0;
    let mut dominant = 0_u64;
    for part in &ctx.parts {
        if part.hi <= lo || part.lo >= hi {
            continue;
        }
        let overlap = part.overlap(lo, hi);
        if overlap == 0 {
            continue;
        }
        #[allow(clippy::cast_precision_loss)]
        let claimed = part.ranges_len().max(1) as f64;
        #[allow(clippy::cast_precision_loss)]
        let share = (overlap as f64 / claimed).min(1.0);
        let weight = f64::from(part.instr) * share;
        everyone += weight;
        for (slot, &value) in mix.iter_mut().zip(part.mix.iter()) {
            *slot += u64::from(value);
        }
        if overlap > dominant {
            dominant = overlap;
            loop_depth = part.loop_depth;
        }
        let stave = part.stave.min(ctx.staves - 1);
        staves[stave].0 += weight;
        staves[stave].1 = staves[stave].1.min(part.lo.max(lo));
        if overlap > best_overlap[stave] {
            best_overlap[stave] = overlap;
            staves[stave].2 = Some(part);
        }
    }
    Window {
        staves,
        everyone,
        mix,
        loop_depth,
    }
}

/// The bar's triad, as scale degrees — read off the window's own opcode mix.
///
/// `chord_bars` holds one chord over a group of bars: the ambient reading
/// changes harmony every fourth bar, which is what makes it a drone rather
/// than a progression. The held chord is the one the *group's first bar* chose,
/// so the grid is fixed rather than drifting.
fn chord_of(
    ctx: &Ctx<'_>,
    window: &Window<'_>,
    number: u32,
    held: &mut Option<(u32, [usize; 3])>,
) -> [usize; 3] {
    if !ctx.style.harmony {
        return [0, 2, 4];
    }
    let group = (number - 1) / ctx.style.chord_bars.max(1);
    if let Some((at, chord)) = *held {
        if at == group {
            return chord;
        }
    }
    // By *lift*, not by dominance (§13.3). `mov` is the plurality of almost
    // every window, so a dominance rule gives every bar the same chord and the
    // harmony never moves — measured. Lift asks which class is unusually
    // present *here* compared with the binary as a whole.
    let global: u64 = ctx.totals.iter().sum();
    let local: u64 = window.mix.iter().sum();
    let mut best = (0.0_f64, 4_usize);
    if local > 0 && global > 0 {
        for class in 0..16 {
            if window.mix[class] == 0 {
                continue;
            }
            #[allow(clippy::cast_precision_loss)]
            let share = window.mix[class] as f64 / local as f64;
            let score = match ctx.port.chord {
                ChordRule::Lift => {
                    #[allow(clippy::cast_precision_loss)]
                    let base = (ctx.totals[class] as f64 / global as f64).max(1.0 / global as f64);
                    share / base
                }
                ChordRule::Dominance => share,
            };
            if score > best.0 {
                best = (score, class);
            }
        }
    }
    let root = CLASS_DEGREE[best.1];
    let chord = [root, (root + 2) % 7, (root + 4) % 7];
    *held = Some((group, chord));
    chord
}

/// One stave's bar.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn voice_for(
    ctx: &Ctx<'_>,
    stave: usize,
    window: &Window<'_>,
    lo: u64,
    hi: u64,
    bar_ticks: u32,
    chord: [usize; 3],
    key: u64,
) -> Voice {
    let (mine, first, source) = window.staves[stave];
    let Some(source) = source else {
        // The drone sounds even where its own stratum is silent — it is the
        // section speaking, not a function.
        if ctx.style.drone && stave + 1 == ctx.staves {
            return drone_voice(ctx, chord, bar_ticks);
        }
        return Voice {
            events: vec![Event::rest(0, bar_ticks)],
            level: 2,
            ..Voice::default()
        };
    };
    if ctx.style.drone && stave + 1 == ctx.staves {
        return drone_voice(ctx, chord, bar_ticks);
    }

    let style = ctx.style;
    #[allow(clippy::cast_precision_loss)]
    let span = (hi - lo).max(1) as f64;
    // How much of the bar this instrument plays is its share of the window's
    // instructions, normalised so an average stave plays most of the bar.
    let share = if window.everyone > 0.0 {
        mine / window.everyone
    } else {
        0.0
    };
    #[allow(clippy::cast_precision_loss)]
    let fraction = (share * ctx.staves as f64 * style.density).clamp(0.18, 1.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let length = ((fraction * f64::from(bar_ticks)) as u32).max(1);
    #[allow(clippy::cast_precision_loss)]
    let start_fraction = ((first.saturating_sub(lo)) as f64 / span).clamp(0.0, 1.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let play_start = snap_down(
        ((start_fraction * f64::from(bar_ticks)) as u32).min(bar_ticks.saturating_sub(length)),
    );
    let play_end = (play_start + length).min(bar_ticks).max(play_start + 1);

    // Deeper staves move slower: the contrast between a busy top line and a
    // held bass is most of what an orchestral page looks like.
    #[allow(clippy::cast_precision_loss)]
    let reach = (ctx.staves.max(2) - 1) as f64;
    #[allow(clippy::cast_precision_loss)]
    let pace = style.pace.0 + (style.pace.1 - style.pace.0) * (stave as f64 / reach);

    // The treatment is folded into the element key rather than into the seed:
    // four readings of one binary are four different draws from one stream,
    // and none of them depends on the order the bars were generated in (§6.3).
    let mut dice = Dice::new(ctx.noise, key ^ ((ctx.treatment as u64 + 1) << 40));
    let mut events = Vec::new();
    fill_rests(&mut events, 0, play_start, bar_ticks);

    let mut position: Pos = if stave % 2 == 0 { 1 } else { -2 };
    let mut direction: i32 = if (ctx.key & 1) == 0 { 1 } else { -1 };
    let mut last_leap = 0_i32;
    let mut tick = play_start;
    let mut first_note = true;
    while tick < play_end {
        let length = sample_length(&source.len_weights, &mut dice);
        let base = LEN_TICKS[(length - 1) as usize];
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let scaled = (f64::from(base) * pace + 0.35) as u32;
        let mut dur = snap_value(scaled.max(1));
        let into_beat = tick % TICKS_PER_BEAT;
        if into_beat != 0 && into_beat + dur > TICKS_PER_BEAT && dur < TICKS_PER_BEAT {
            dur = TICKS_PER_BEAT - into_beat;
        }
        if dur >= TICKS_PER_BEAT && into_beat != 0 {
            dur = TICKS_PER_BEAT - into_beat;
        }
        dur = snap_value(dur.min(play_end - tick).max(1));

        if dice.unit() < silence_chance(source) * style.silence {
            events.push(Event::rest(tick, dur));
            tick += dur;
            first_note = true;
            continue;
        }

        let class = sample_class(&source.mix, &mut dice);
        if style.ostinato {
            // Pitch collapses to five steps of the stave: the class picks one,
            // and everything audible is then rhythm. The five are snapped to
            // the pentatonic, which has no semitone and no tritone in it — so
            // whatever the staves happen to sound together cannot clash.
            let step = [0, 2, -2, 4, -4][class % 5];
            position = pentatonic(ctx, stave, (if stave % 2 == 0 { 1 } else { -2 }) + step);
        } else {
            let (step, flip) = CLASS_MOTION[class];
            // A leap is answered by a step the other way — the one rule that
            // turns a random walk into a line.
            let mut motion = step * direction;
            if last_leap.abs() >= 4 && motion.abs() >= 2 {
                motion = if last_leap > 0 { -1 } else { 1 };
            }
            let mut next = position + motion;
            if flip {
                direction = -direction;
            }
            if next > 7 {
                next = 7 - (next - 7).min(6);
                direction = -1;
            }
            if next < -8 {
                next = -8 + (-8 - next).min(6);
                direction = 1;
            }
            last_leap = next - position;
            position = next;
            if style.harmony {
                let on_beat = tick % TICKS_PER_BEAT == 0 || dur >= TICKS_PER_BEAT;
                if on_beat {
                    position = snap_to_chord(ctx, stave, position, chord);
                } else {
                    // Off the beat a passing note is allowed, but only next to
                    // a chord tone.
                    let near = snap_to_chord(ctx, stave, position, chord);
                    if (near - position).abs() > 1 {
                        position = near;
                    }
                }
            }
        }

        let mut pitches = vec![position];
        if stave + 2 >= ctx.staves && dur >= TICKS_PER_BEAT && dice.unit() < 0.45 {
            #[allow(clippy::cast_possible_truncation)]
            let lower = position - 2 - 2 * (dice.below(2) as Pos);
            // The thickening note is snapped by the same rule as the melody,
            // and the `ostinato` arm is a **port correction**: the prototype
            // left this note unsnapped, so a rhythmic page could sound a
            // degree the pentatonic does not contain — measured at 2 harsh
            // pairs in 226 simultaneities, 0.9%, against §13.3's "0% harsh
            // intervals" and the mechanism that sentence gives for it
            // ("snapped to the pentatonic — which contains no semitone and no
            // tritone"). The design's mechanism wins over the prototype's
            // code; `the_rhythmic_reading_cannot_sound_a_semitone_or_a_tritone`
            // is the measurement, and it fails at 0.9% with this arm removed.
            let lower = if style.harmony {
                snap_to_chord(ctx, stave, lower, chord)
            } else if style.ostinato {
                pentatonic(ctx, stave, lower)
            } else {
                lower
            };
            if lower != position {
                pitches.insert(0, lower);
            }
        }
        let accidental = if style.harmony || style.ostinato {
            // A harmonised reading does not want chromatic decoration.
            None
        } else {
            match class {
                12 | 13 => Some((
                    position,
                    if class == 12 {
                        Accidental::Sharp
                    } else {
                        Accidental::Flat
                    },
                )),
                3 | 11 if dice.unit() < 0.3 => Some((position, Accidental::Natural)),
                _ => None,
            }
        };
        events.push(Event {
            onset: tick,
            dur,
            pitches,
            accidental,
            accent: first_note && source.branch_rate > 0.13,
            staccato: dur <= 1 && source.branch_rate > 0.16 && dice.unit() < 0.5,
            trill: dur >= 8 && source.cyclomatic > 48 && dice.unit() < 0.28,
        });
        tick += dur;
        first_note = false;
    }
    fill_rests(&mut events, tick, bar_ticks, bar_ticks);

    Voice {
        events,
        legato: source.cyclomatic * 100 < source.instr.max(1) * style.legato_bias,
        dynamic: None,
        hairpin: None,
        level: 2,
    }
}

/// The ambient treatment's pedal: one held root per bar.
fn drone_voice(ctx: &Ctx<'_>, chord: [usize; 3], bar_ticks: u32) -> Voice {
    let position = nearest_degree(ctx, ctx.staves - 1, -6, chord[0]);
    Voice {
        events: vec![Event {
            onset: 0,
            dur: bar_ticks,
            pitches: vec![position],
            accidental: None,
            accent: false,
            staccato: false,
            trill: false,
        }],
        legato: true,
        dynamic: None,
        hairpin: None,
        level: 1,
    }
}

/// Dynamics from the entropy of the bar's own file range (§13.3).
#[allow(clippy::too_many_arguments)]
fn apply_dynamics(
    ctx: &Ctx<'_>,
    movement: &Movement<'_>,
    lo: u64,
    hi: u64,
    number: u32,
    voices: &mut [Voice],
    previous_level: &mut [usize],
    last_marked: &mut [u32],
) {
    let level = movement.section.and_then(|section| {
        let file_lo = section.file_off + lo.saturating_sub(section.va);
        let file_hi = section.file_off + hi.saturating_sub(section.va);
        ctx.features.bytes.entropy.mean_q(
            ctx.features.input.file_size,
            file_lo,
            file_hi.max(file_lo + 1),
        )
    });
    let Some(level) = level else {
        for voice in voices.iter_mut() {
            voice.level = 2;
        }
        return;
    };
    // 3.9 bits → pp, 6.5 → ff: the band real code lives in.
    let bits = f64::from(level) / 512.0;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let slot =
        ((((bits - 3.9) / 0.52) as i64) + i64::from(ctx.style.dynamic_shift)).clamp(0, 5) as usize;
    for (stave, voice) in voices.iter_mut().enumerate() {
        if voice.events.iter().all(Event::is_rest) {
            voice.level = if previous_level[stave] == usize::MAX {
                2
            } else {
                #[allow(clippy::cast_possible_truncation)]
                let held = previous_level[stave].min(5) as u8;
                held
            };
            continue;
        }
        let fresh = previous_level[stave] == usize::MAX;
        let settled = number >= last_marked[stave] + 5;
        if previous_level[stave] != slot && (fresh || settled) {
            if !fresh && previous_level[stave].abs_diff(slot) >= 2 {
                voice.hairpin = Some(slot > previous_level[stave]);
            }
            // The printed mark is the *name* of the level, never a second
            // decision: §13.2's "two readings of one integer".
            voice.dynamic = Some(LEVEL_NAMES[slot].to_owned());
            previous_level[stave] = slot;
            last_marked[stave] = number;
        }
        #[allow(clippy::cast_possible_truncation)]
        let level = previous_level[stave].min(5) as u8;
        voice.level = level;
    }
}

// ---------------------------------------------------------------------------
// Feature reading
// ---------------------------------------------------------------------------

/// Where each function sits in the call hierarchy, as a fraction: `0.0` is a
/// top-level caller, `1.0` a leaf; `None` when the local call graph says
/// nothing about it. The second return is the longest chain — §13.3's stave
/// count.
///
/// §13.3's "call depth, honestly": depth below the entry point is useless on
/// real binaries, so this is depth from *every* root balanced against height
/// above *every* leaf, `d/(d+h)`.
fn call_positions(features: &Features) -> (Vec<Option<f64>>, usize) {
    let count = features.code.functions.len();
    let mut out = vec![Option::<f64>::None; count];
    let mut callees: Vec<Vec<u32>> = vec![Vec::new(); count];
    let mut callers: Vec<Vec<u32>> = vec![Vec::new(); count];
    for edge in &features.code.call_edges {
        let from = edge.from as usize;
        if from >= count {
            continue;
        }
        if let CallTarget::Function(to) = edge.to {
            let target = to as usize;
            if target >= count || target == from {
                continue;
            }
            callees[from].push(to);
            callers[target].push(edge.from);
        }
    }
    let level = |seeds: &dyn Fn(usize) -> bool, next: &Vec<Vec<u32>>| -> Vec<u32> {
        let mut value = vec![u32::MAX; count];
        let mut queue: std::collections::VecDeque<u32> = std::collections::VecDeque::new();
        for (index, slot) in value.iter_mut().enumerate() {
            if seeds(index) {
                *slot = 0;
                #[allow(clippy::cast_possible_truncation)]
                queue.push_back(index as u32);
            }
        }
        while let Some(node) = queue.pop_front() {
            let here = value[node as usize];
            for &step in &next[node as usize] {
                if value[step as usize] == u32::MAX {
                    value[step as usize] = here + 1;
                    queue.push_back(step);
                }
            }
        }
        value
    };
    let connected = |index: usize| !callees[index].is_empty() || !callers[index].is_empty();
    let depth = level(
        &|index| connected(index) && callers[index].is_empty(),
        &callees,
    );
    let height = level(
        &|index| connected(index) && callees[index].is_empty(),
        &callers,
    );

    let mut longest = 0_usize;
    for (index, slot) in out.iter_mut().enumerate() {
        if depth[index] == u32::MAX || height[index] == u32::MAX {
            continue;
        }
        let chain = depth[index] + height[index];
        if chain == 0 {
            continue;
        }
        longest = longest.max(chain as usize);
        *slot = Some(f64::from(depth[index]) / f64::from(chain));
    }
    (out, longest)
}

fn decode_mix(function: &Function) -> [u32; 16] {
    let mut mix = [0_u32; 16];
    if let Ok(values) = function.opclass_mix() {
        for (slot, value) in mix.iter_mut().zip(values) {
            *slot = value;
        }
    }
    mix
}

/// The opcode family a function belongs to: the class whose share of this
/// function most exceeds its share of the whole binary.
///
/// Dominance is useless here — `mov` wins most functions — but *lift* is not;
/// the same argument as [`ChordRule`], one level down.
fn family(mix: &[u32; 16], totals: &[u64; 16]) -> usize {
    let local: u64 = mix.iter().map(|&value| u64::from(value)).sum();
    let global: u64 = totals.iter().sum();
    if local == 0 || global == 0 {
        return 4;
    }
    let mut best = (0.0_f64, 4_usize);
    for class in 0..16 {
        if mix[class] == 0 {
            continue;
        }
        #[allow(clippy::cast_precision_loss)]
        let share = f64::from(mix[class]) / local as f64;
        #[allow(clippy::cast_precision_loss)]
        let base = (totals[class] as f64 / global as f64).max(1.0 / global as f64);
        let lift = share / base;
        if lift > best.0 {
            best = (lift, class);
        }
    }
    best.1
}

/// Band the parts into staves by **equal instruction mass**, in height order
/// (§13.3: "an orchestrator does not hand three quarters of the notes to the
/// violas because that is where the ranking fell").
fn assign_staves(parts: &mut [Part], staves: usize) {
    let mut order: Vec<usize> = (0..parts.len()).collect();
    order.sort_by(|&a, &b| {
        parts[a]
            .height
            .partial_cmp(&parts[b].height)
            .unwrap_or(core::cmp::Ordering::Equal)
            .then_with(|| parts[a].lo.cmp(&parts[b].lo))
    });
    let total: u64 = parts.iter().map(|part| u64::from(part.instr)).sum();
    let mut seen = 0_u64;
    for index in order {
        let stave =
            usize::try_from((seen * staves as u64).checked_div(total).unwrap_or(0)).unwrap_or(0);
        seen += u64::from(parts[index].instr);
        parts[index].stave = stave.min(staves - 1);
    }
}

/// Name the staves from the orchestration's register bands (§13.4).
fn name_staves(
    parts: &[Part],
    staves: usize,
    totals: &[u64; 16],
    orchestration: Orchestration,
) -> Vec<StaveSpec> {
    let mut specs: Vec<StaveSpec> = Vec::with_capacity(staves);
    let mut used: Vec<&str> = Vec::new();
    for stave in 0..staves {
        let mut mix = [0_u32; 16];
        for part in parts.iter().filter(|part| part.stave == stave) {
            for (slot, value) in mix.iter_mut().zip(part.mix.iter()) {
                *slot = slot.saturating_add(*value);
            }
        }
        let class = family(&mix, totals);
        #[allow(clippy::cast_precision_loss)]
        let height = (stave as f64 + 0.5) / staves as f64;
        let palette = orchestration.palette();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let band = ((height * palette.len() as f64) as usize).min(palette.len() - 1);
        let table = &palette[band];
        // The band comes from the register, the candidate within it from the
        // opcode family that dominates this stave — so which instrument plays
        // is still a readout of the binary, not a costume.
        let mut chosen = table[class % table.len()];
        for step in 0..table.len() {
            let candidate = table[(class + step) % table.len()];
            if !used.contains(&candidate.name) {
                chosen = candidate;
                break;
            }
        }
        used.push(chosen.name);
        specs.push(StaveSpec {
            name: chosen.name.to_owned(),
            abbrev: chosen.abbrev.to_owned(),
            bass: height >= 0.62,
            // The name and the program come from one record: the page cannot
            // print an instrument the file does not play (§13.4).
            program: chosen.program,
            // Every edition sounds at written pitch (§13.4).
            octave: 0,
        });
    }
    specs
}

/// Split the bars over the executable runs, proportional to size, one minimum
/// (§13.3's movements row).
fn movements<'a>(ctx: &'a Ctx<'_>, total_bars: usize) -> Vec<Movement<'a>> {
    let mut runs: Vec<&TextureRun> = ctx
        .features
        .code
        .texture
        .runs
        .iter()
        .filter(|run| run.count >= 4)
        .collect();
    if runs.is_empty() {
        runs = ctx
            .features
            .code
            .texture
            .runs
            .iter()
            .filter(|run| run.count > 0)
            .collect();
    }
    runs.sort_by_key(|run| run.start_va);
    if runs.is_empty() {
        return Vec::new();
    }
    let total: u64 = runs.iter().map(|run| u64::from(run.count)).sum();
    let budget = total_bars.max(runs.len());
    let mut allocation: Vec<usize> = Vec::with_capacity(runs.len());
    let mut assigned = 0;
    for run in &runs {
        let spread = u64::from(run.count) * (budget - runs.len()) as u64;
        let share = usize::try_from(spread.checked_div(total).unwrap_or(0)).unwrap_or(0) + 1;
        allocation.push(share);
        assigned += share;
    }
    if assigned < budget {
        if let Some((index, _)) = runs.iter().enumerate().max_by_key(|(_, run)| run.count) {
            allocation[index] += budget - assigned;
        }
    }
    runs.into_iter()
        .zip(allocation)
        .map(|(run, bars)| Movement {
            counts: run.instr_counts().unwrap_or_default(),
            section: ctx
                .features
                .container
                .sections
                .iter()
                .find(|section| section.index == run.section),
            run,
            bars,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Small musical helpers
// ---------------------------------------------------------------------------

/// The scale degree of a staff position, `0` = tonic.
fn degree_of(ctx: &Ctx<'_>, stave: usize, position: Pos) -> usize {
    let bass = ctx.stave_specs[stave.min(ctx.stave_specs.len() - 1)].bass;
    let middle = if bass { 3 * 7 + 1 } else { 4 * 7 + 6 };
    let diatonic = middle + position;
    #[allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
    let tonic = ctx.tonic as i32;
    (diatonic - tonic).rem_euclid(7) as usize
}

/// Move a position to the nearest tone of `chord`.
fn snap_to_chord(ctx: &Ctx<'_>, stave: usize, position: Pos, chord: [usize; 3]) -> Pos {
    for offset in [0, -1, 1, -2, 2, -3, 3] {
        let candidate = position + offset;
        if chord.contains(&degree_of(ctx, stave, candidate)) {
            return candidate;
        }
    }
    position
}

/// Move a position onto the pentatonic of the key — which contains no semitone
/// and no tritone (§13.3's rhythmic row).
fn pentatonic(ctx: &Ctx<'_>, stave: usize, position: Pos) -> Pos {
    // Major: do re mi so la. Minor: la do re mi so.
    let allowed: [usize; 5] = match ctx.mode {
        Mode::Major => [0, 1, 2, 4, 5],
        Mode::Minor => [0, 2, 3, 4, 6],
    };
    for offset in [0, -1, 1, -2, 2] {
        let candidate = position + offset;
        if allowed.contains(&degree_of(ctx, stave, candidate)) {
            return candidate;
        }
    }
    position
}

/// The position nearest `around` whose degree is `degree`.
fn nearest_degree(ctx: &Ctx<'_>, stave: usize, around: Pos, degree: usize) -> Pos {
    for offset in [0, -1, 1, -2, 2, -3, 3, -4, 4] {
        let candidate = around + offset;
        if degree_of(ctx, stave, candidate) == degree {
            return candidate;
        }
    }
    around
}

/// How often a note becomes a rest: sparse code breathes.
fn silence_chance(source: &Part) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let density = f64::from(source.instr) / (source.hi - source.lo).max(1) as f64;
    (0.30 - density).clamp(0.0, 0.22)
}

/// The largest drawable note value not longer than `ticks`.
fn snap_value(ticks: u32) -> u32 {
    let mut best = VALUES[0];
    for &value in &VALUES {
        if value <= ticks {
            best = value;
        }
    }
    best
}

fn snap_down(tick: u32) -> u32 {
    tick - tick % 2
}

/// Fill `[from, to)` with rests that do not straddle a beat.
fn fill_rests(events: &mut Vec<Event>, from: u32, to: u32, bar_ticks: u32) {
    if to <= from {
        return;
    }
    if from == 0 && to == bar_ticks {
        events.push(Event::rest(0, bar_ticks));
        return;
    }
    let mut tick = from;
    while tick < to {
        let mut dur = to - tick;
        let into_beat = tick % TICKS_PER_BEAT;
        if into_beat != 0 {
            dur = dur.min(TICKS_PER_BEAT - into_beat);
        } else {
            dur = dur.min(if dur >= 8 { 8 } else { TICKS_PER_BEAT });
        }
        let dur = snap_value(dur.max(1));
        events.push(Event::rest(tick, dur));
        tick += dur;
    }
}

/// Draw an instruction length from a function's own histogram.
fn sample_length(weights: &[u32; 15], dice: &mut Dice) -> u32 {
    let total: u64 = weights.iter().map(|&value| u64::from(value)).sum();
    if total == 0 {
        return 3;
    }
    let mut pick = dice.below(total);
    for (index, &weight) in weights.iter().enumerate() {
        let weight = u64::from(weight);
        if pick < weight {
            #[allow(clippy::cast_possible_truncation)]
            let length = index as u32 + 1;
            return length;
        }
        pick -= weight;
    }
    3
}

/// Draw an opcode class from a function's own mixture.
fn sample_class(mix: &[u32; 16], dice: &mut Dice) -> usize {
    let total: u64 = mix.iter().map(|&value| u64::from(value)).sum();
    if total == 0 {
        return 4;
    }
    let mut pick = dice.below(total);
    for (index, &weight) in mix.iter().enumerate() {
        let weight = u64::from(weight);
        if pick < weight {
            return index;
        }
        pick -= weight;
    }
    4
}

fn mean_instruction_length(parts: &[Part]) -> f64 {
    let mut weighted = 0.0;
    let mut total = 0.0;
    for part in parts {
        let counted: u32 = part.len_weights.iter().sum();
        let sum: u32 = part
            .len_weights
            .iter()
            .enumerate()
            .map(|(index, &count)| {
                #[allow(clippy::cast_possible_truncation)]
                let length = index as u32 + 1;
                length * count
            })
            .sum();
        if counted == 0 {
            continue;
        }
        weighted += f64::from(sum);
        total += f64::from(counted);
    }
    if total == 0.0 {
        4.0
    } else {
        weighted / total
    }
}

/// 4/4 unless the branch density says otherwise (§13.3's metre row).
fn beats_for(features: &Features) -> u32 {
    let branches: u64 = features
        .code
        .functions
        .iter()
        .map(|function| u64::from(function.branch_count))
        .sum();
    let instructions: u64 = features
        .code
        .functions
        .iter()
        .map(|function| u64::from(function.instr_count))
        .sum();
    if instructions == 0 {
        return 4;
    }
    #[allow(clippy::cast_precision_loss)]
    let rate = branches as f64 / instructions as f64;
    if rate > 0.11 {
        3
    } else {
        4
    }
}

/// Sharps for a high-entropy binary, flats for a low one (§13.3's key row).
fn key_signature(features: &Features) -> i32 {
    let values = &features.bytes.entropy.values_q;
    if values.is_empty() {
        return 0;
    }
    let sum: u64 = values.iter().map(|&value| u64::from(value)).sum();
    let mean = sum / values.len() as u64;
    #[allow(clippy::cast_precision_loss)]
    let bits = mean as f64 / 512.0;
    #[allow(clippy::cast_possible_truncation)]
    let magnitude = (((bits - 4.0) * 1.7) as i64).clamp(1, 5) as i32;
    if bits > 6.0 {
        magnitude
    } else {
        -magnitude
    }
}

/// The first `chars` characters of `text` — never a byte slice, because a
/// hand-edited sidecar's fingerprint is a `String` and `&text[..10]` panics in
/// the middle of a multi-byte scalar.
fn prefix(text: &str, chars: usize) -> String {
    text.chars().take(chars).collect()
}

/// The piece's title: the subject's filename, as a title page sets it.
fn title_of(filename: &str) -> String {
    filename
        .split('/')
        .next_back()
        .unwrap_or(filename)
        .to_uppercase()
}

/// The format/arch/size line §7.4.5 requires of an `Integral` caption, in the
/// idiom of a title page.
fn subtitle_of(features: &Features) -> String {
    let arch = match &features.input.arch {
        Arch::X86 => "x86",
        Arch::X86_64 => "x86-64",
        Arch::Other(name) => name.as_str(),
    };
    let format = match features.input.format {
        BinaryFormat::Elf32 => "ELF32",
        BinaryFormat::Elf64 => "ELF64",
        BinaryFormat::Pe32 => "PE32",
        BinaryFormat::Pe32Plus => "PE32+",
        BinaryFormat::Raw => "RAW",
    };
    format!(
        "{format} {arch} · {} bytes",
        thousands(features.input.file_size)
    )
}

/// `5,242,880` — the same grouping §7.4.5's band uses.
fn thousands(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}
