//! The plate's own tests (design §7.13, §13), under §11.8.1's seven
//! conventions.
//!
//! What is here is the **mechanism**: the rastral solve, the spacing law, the
//! beam slope, the permit rule, the caption and the two seeds. What needs a
//! real analysis — the caps on real material, §11.11.5's ground control, the
//! ink pair's grip and the two rejected rules of §13.3 — is in
//! `exeviz-cli/tests/score_corpus.rs`, because this crate resolves
//! `exeviz-core` with `types-only` and cannot analyse anything (§2.3).

use exeviz_core::features::{
    Arch, BinaryFormat, ByteClass, ByteFeatures, CallEdge, CallTarget, ClassMapBuilder,
    CodeFeatures, CodeTexture, Container, DigramField, Discovery, DiscoveryProvenance,
    EntropyCurve, Features, FingerprintKind, Function, Identity, InputInfo, RelocDensity, Section,
    SectionKind, StringSample, TextureRun, TrigramCloud, ValueCurve, ANALYSIS_VERSION,
    FEATURES_FORMAT_VERSION, NORMALIZATION_VERSION, PERM_R, PERM_W, PERM_X, TOOL_VERSION,
};
use tiny_skia::Pixmap;

use super::*;
use crate::score::build::{self, BuildPort, ScoreCaps, TARGET_MAX_SECONDS};
use crate::score::model::{midi_pitch, Event, Mode, Pos, Treatment, LEVEL_NAMES, TICKS_PER_BEAT};
use crate::score::{page as pagedef, spacing, Bar, BarEnd, StaveSpec, Voice};

// ---------------------------------------------------------------------------
// A synthetic sidecar with every field this plate reads
// ---------------------------------------------------------------------------

/// The synthetic file's size, in bytes.
const FILE_SIZE: u64 = 24_576;
/// The code section's VA.
const CODE_VA: u64 = 0x1000;
/// Its size — 32 texture spans.
const CODE_LEN: u64 = 8_192;

/// What one synthetic subject varies.
#[derive(Debug, Clone, Copy)]
struct Shape {
    /// Total functions.
    functions: usize,
    /// Length of the deepest call chain, in nodes — §13.3's stave count is
    /// `chain` clamped to 4–6, so this is the knob §12.3's stave cap turns.
    chain: usize,
    /// Give every function a loop, which is what §13.3's tempo row reads.
    looping: bool,
    /// Long instructions, which drags the tempo down far enough for §13.5's
    /// 84-second ceiling to bite.
    heavy: bool,
    /// Concentrate the instructions in the first third of the section — the
    /// shape §13.3's instruction clock exists for.
    front_loaded: bool,
    /// Give every function the same **plurality** class on top of its own
    /// bump, so that dominance answers the same thing everywhere and lift does
    /// not — the shape §13.3's chord rule is about.
    skewed: bool,
}

impl Default for Shape {
    fn default() -> Self {
        Shape {
            functions: 32,
            chain: 5,
            looping: true,
            heavy: false,
            front_loaded: false,
            skewed: false,
        }
    }
}

impl Shape {
    /// A subject whose call graph offers more strata than §12.3's six staves.
    fn deep() -> Self {
        Shape {
            chain: 9,
            ..Shape::default()
        }
    }

    /// A subject with `mov`'s shape: one class the plurality of every window,
    /// which is what §13.3 says a dominance rule cannot see past.
    fn skewed() -> Self {
        Shape {
            skewed: true,
            ..Shape::default()
        }
    }

    /// A subject slow enough that §13.5's ceiling refuses a full page.
    fn slow() -> Self {
        Shape {
            looping: false,
            heavy: true,
            ..Shape::default()
        }
    }
}

/// A finalized sidecar for one synthetic subject.
fn subject(shape: Shape) -> Features {
    let mut features = raw_subject(shape);
    features.finalize();
    features
}

#[allow(clippy::too_many_lines)]
fn raw_subject(shape: Shape) -> Features {
    let entropy = EntropyCurve {
        window: EntropyCurve::window_size_for(FILE_SIZE),
        values_q: (0..EntropyCurve::window_count_for(FILE_SIZE))
            .map(|window| {
                #[allow(clippy::cast_possible_truncation)]
                let value = (900 + (window * 811) % 3_100) as u16;
                value
            })
            .collect(),
    };

    let mut class_map = ClassMapBuilder::new();
    class_map.push(ByteClass::Header, 1_024);
    class_map.push(ByteClass::Code, CODE_LEN);
    class_map.push(ByteClass::AsciiString, 4_096);
    class_map.push(ByteClass::Data, FILE_SIZE - 1_024 - CODE_LEN - 4_096);

    #[allow(clippy::cast_possible_truncation)]
    let file: Vec<u8> = (0..FILE_SIZE).map(|offset| (offset % 251) as u8).collect();
    let mut counts = [0_u32; 65_536];
    for pair in file.windows(2) {
        counts[DigramField::cell_index(pair[0], pair[1])] += 1;
    }
    let stride = TrigramCloud::stride_for(FILE_SIZE);
    let points: Vec<[u8; 3]> = (0..file.len().saturating_sub(2))
        .step_by(stride as usize)
        .map(|offset| [file[offset], file[offset + 1], file[offset + 2]])
        .collect();

    let functions: Vec<Function> = (0..shape.functions)
        .map(|index| function_at(index, shape))
        .collect();
    // The binary's own opcode totals, summed from its functions rather than
    // invented: §13.3's lift is a *ratio* against them, so a synthetic value
    // here would be measuring an inconsistent binary.
    let mut opclass_totals = [0_u64; 16];
    for function in &functions {
        for (slot, value) in opclass_totals
            .iter_mut()
            .zip(function.opclass_mix().expect("our own encoding"))
        {
            *slot += u64::from(value);
        }
    }

    // One chain of `chain` nodes — the longest path is what §13.3's stave
    // count reads — plus a shallow fan over everything else.
    let mut call_edges: Vec<CallEdge> = Vec::new();
    for step in 1..shape.chain.min(shape.functions) {
        #[allow(clippy::cast_possible_truncation)]
        call_edges.push(CallEdge {
            from: (step - 1) as u32,
            to: CallTarget::Function(step as u32),
            count: 1 + (step % 5) as u32,
        });
    }
    for index in shape.chain..shape.functions {
        #[allow(clippy::cast_possible_truncation)]
        call_edges.push(CallEdge {
            from: (index % 3) as u32,
            to: CallTarget::Function(index as u32),
            count: 2,
        });
    }
    call_edges.sort_by(CallEdge::canonical_cmp);
    call_edges.dedup_by(|a, b| a.from == b.from && a.to == b.to);

    // One executable section, then two that are not.
    let spans = TextureRun::span_count_for(CODE_LEN) as usize;
    let instr: Vec<u16> = (0..spans)
        .map(|span| {
            #[allow(clippy::cast_possible_truncation)]
            let dense = if shape.front_loaded && span >= spans / 3 {
                2
            } else {
                40 + (span * 7 % 23) as u16
            };
            dense
        })
        .collect();
    let len_sum: Vec<u16> = instr.iter().map(|&count| count * 4).collect();
    let len_sq: Vec<u16> = instr.iter().map(|&count| count * 18).collect();
    let texture = CodeTexture {
        span_bytes: 256,
        runs: vec![TextureRun::from_spans(
            0, CODE_VA, &instr, &len_sum, &len_sq,
        )],
    };

    let sections: Vec<Section> = (0..3)
        .map(|index| {
            let (va, file_off, len) = match index {
                0 => (CODE_VA, 1_024, CODE_LEN),
                1 => (CODE_VA + CODE_LEN, 1_024 + CODE_LEN, 4_096),
                _ => (
                    CODE_VA + CODE_LEN + 4_096,
                    1_024 + CODE_LEN + 4_096,
                    FILE_SIZE - 1_024 - CODE_LEN - 4_096,
                ),
            };
            Section {
                index,
                name: format!(".sec{index}"),
                kind: match index {
                    0 => SectionKind::Code,
                    1 => SectionKind::Rodata,
                    _ => SectionKind::Data,
                },
                va,
                vsize: len,
                file_off,
                file_size: len,
                perms: if index == 0 {
                    PERM_R | PERM_X
                } else {
                    PERM_R | PERM_W
                },
                entropy_q: entropy
                    .mean_q(FILE_SIZE, file_off, file_off + len)
                    .unwrap_or(0),
                class_tally: {
                    let mut tally = [0_u64; 13];
                    tally[ByteClass::Code.index()] = len;
                    tally
                },
            }
        })
        .collect();

    Features {
        format_version: FEATURES_FORMAT_VERSION,
        analysis_version: ANALYSIS_VERSION,
        tool_version: TOOL_VERSION.to_owned(),
        input: InputInfo {
            filename: "score-sample.elf".to_owned(),
            file_size: FILE_SIZE,
            file_blake3: "6d".repeat(32),
            format: BinaryFormat::Elf64,
            arch: Arch::X86_64,
            little_endian: true,
            entry_va: CODE_VA,
        },
        identity: Identity {
            kind: FingerprintKind::Semantic,
            fingerprint: "35ba".repeat(16),
            normalization_version: NORMALIZATION_VERSION,
            sketch: [7, 19, 3, 61, 23, 5, 29, 13],
            discovery: DiscoveryProvenance::none(),
        },
        container: Container {
            sections,
            segments: Vec::new(),
            imports: Vec::new(),
            exports: Vec::new(),
            relocs: RelocDensity::empty(),
            strings: StringSample::empty(),
        },
        bytes: ByteFeatures {
            entropy,
            value_curve: ValueCurve::for_bytes(&file),
            digram: DigramField::from_counts(&counts),
            trigram: TrigramCloud::from_points(stride, &points),
            class_map: class_map.finish(),
        },
        code: CodeFeatures {
            functions,
            call_edges,
            thunks: Vec::new(),
            texture,
            opclass_totals,
        },
        warnings: Vec::new(),
        finalized: false,
    }
}

/// One synthetic function, laid end to end down the code section.
fn function_at(index: usize, shape: Shape) -> Function {
    #[allow(clippy::cast_possible_truncation)]
    let index32 = index as u32;
    let cfg_edges = 6 + index32 % 13;
    let basic_blocks = 4 + index32 % 5;
    let start = CODE_VA + u64::from(index32) * 256;
    let length = 240;
    let mut mix = [1_u32; 16];
    mix[index % 16] += 30 + index32 % 40;
    if shape.skewed {
        // One class is most of every function, the way `mov` is most of every
        // real one — so a dominance rule answers it in every window.
        mix[4] += 400;
    }
    // Long instructions drag the tempo down (§13.3's tempo row).
    let len_hist = if shape.heavy {
        [0, 0, 0, 0, 0, 1, 2, 4, 7, 9, 6, 3, 2, 1, 1]
    } else {
        [2, 4, 6, 4, 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0]
    };
    Function {
        index: index32,
        entry_va: start,
        ranges: vec![(start, length)],
        claimed_len: length,
        name: None,
        discovery: Discovery::Symbol,
        fingerprint_member: true,
        norm_hash: format!("{:02x}", index % 256).repeat(16),
        instr_count: 20 + (index32 * 37) % 180,
        basic_blocks,
        cfg_edges,
        cyclomatic: Function::cyclomatic_for(cfg_edges, basic_blocks),
        loop_depth_max: if shape.looping {
            1 + (index32 % 4) as u16
        } else {
            0
        },
        branch_count: index32 % 11,
        opclass_mix_b64: Function::encode_opclass_mix(&mix),
        len_hist,
        callees_out: 0,
        callers_in: 0,
    }
}

fn opts_at(size: u32) -> RenderOpts {
    RenderOpts::new(size, true)
}

/// Engrave one subject, or panic with the plate's own error.
fn engraved(features: &Features, opts: &RenderOpts) -> Engraved {
    engrave_sheet(features, opts, Sheet::Page).expect("a page")
}

/// **The model's own note list**, computed from the `Score` and nothing else.
///
/// The comparison side of §11.12 item 2: this walks the model, the ledger
/// walks the page, and the two are compared. It is deliberately not the
/// ledger's own code.
fn notes_of(score: &Score) -> Vec<DrawnNote> {
    let mut out = Vec::new();
    for bar in &score.bars {
        for (stave, voice) in bar.voices.iter().enumerate() {
            for event in &voice.events {
                for &position in &event.pitches {
                    out.push(DrawnNote {
                        bar: bar.number,
                        stave,
                        onset: event.onset,
                        dur: event.dur,
                        position,
                    });
                }
            }
        }
    }
    out.sort_unstable();
    out
}

/// How many pixels differ between two renders of the same size.
fn moved(a: &Pixmap, b: &Pixmap) -> usize {
    a.pixels()
        .iter()
        .zip(b.pixels())
        .filter(|(left, right)| left != right)
        .count()
}

// ---------------------------------------------------------------------------
// What the plate says it is
// ---------------------------------------------------------------------------

/// §7.13's own header, and §12.3's row names.
///
/// Mutation: `requires()` returning `Tier::Bytes` fails with
/// `left: Bytes, right: Code` — and would make `--plate score` draw an empty
/// frame for an input with no code instead of §7.1's exit 3.
#[test]
fn the_plate_describes_itself_the_way_the_design_does() {
    assert_eq!(ScorePlate.id(), "score");
    assert_eq!(ScorePlate.version(), 1, "§14.3: every plate but tapestry");
    assert_eq!(ScorePlate.requires(), Tier::Code);
    assert_eq!(ScorePlate.furniture_mode(), FurnitureMode::Integral);
    assert_eq!(ScorePlate.cost(), CostClass::Medium);
    assert!(!ScorePlate.description().contains('\t'), "§8.2 is TSV");
    assert!(
        ScorePlate.description().contains("summary"),
        "§7.2.4: a plate's description says map or summary: {}",
        ScorePlate.description()
    );
    // The two seed contexts are one plate and two layers (§6.1, §7.13).
    assert_eq!(crate::score::SEED_PLATE, ID);
    assert_eq!(crate::score::LAYER_VOICES, "voices");
    assert_eq!(LAYER_PAPER, "paper");
    assert_ne!(crate::score::LAYER_VOICES, LAYER_PAPER);
}

// ---------------------------------------------------------------------------
// The rastral (§7.13's claim about how the page is sized)
// ---------------------------------------------------------------------------

/// **§7.13's rastral claim, measured at the shipped constants** (§11.8.1
/// rule 4): *"the plate solves for the largest number of systems that keeps
/// the staves above a floor, so a six-stave score prints smaller than a
/// quartet and both fill the plate."*
///
/// All three halves hold, and the third only up to [`pagedef::SP_CEIL`], which
/// is the sentence's real domain: a page whose systems would be printed larger
/// than the ceiling is *not* filled, and §13.5 says so in the next paragraph
/// ("ten bars of Largo printed large"). The numbers below are the arithmetic,
/// re-measured on every run.
///
/// Mutation: [`pagedef::SP_FLOOR`] 6.4 → 3.0 lets six systems through and
/// fails with `left: 6, right: 5`; removing the `.min(SP_CEIL)` fails the
/// ceiling assertion with `20.338028169014084` — the staff space two systems
/// of four staves would be printed at if nothing stopped them.
#[test]
fn the_rastral_prints_six_staves_smaller_than_four_and_fills_the_plate() {
    // The largest number of systems the floor admits, per stave count.
    assert_eq!(pagedef::max_systems(4), 5);
    assert_eq!(pagedef::max_systems(5), 4);
    assert_eq!(pagedef::max_systems(6), 4);

    let quartet = pagedef::staff_space(pagedef::max_systems(4), 4).expect("a quartet fits");
    let sextet = pagedef::staff_space(pagedef::max_systems(6), 6).expect("six staves fit");
    assert!(
        sextet < quartet,
        "a six-stave score must print smaller than a quartet: {sextet} vs {quartet}"
    );
    assert!(sextet >= pagedef::SP_FLOOR, "above the floor: {sextet}");

    // "Both fill the plate": the systems' own height is the available height,
    // exactly, wherever the ceiling does not bind.
    for (systems, staves) in [(pagedef::max_systems(4), 4), (pagedef::max_systems(6), 6)] {
        let sp = pagedef::staff_space(systems, staves).expect("a rastral");
        let used = pagedef::height_units(systems, staves) * sp;
        assert!(
            (used - pagedef::available_height()).abs() < 1e-9,
            "{staves} staves × {systems} systems fill {used} of {}",
            pagedef::available_height()
        );
    }

    // …and where it does bind, the page is deliberately not full: two systems
    // of four staves would want a 20.3 px staff space and are printed at 13.5.
    let large = pagedef::staff_space(2, 4).expect("a short piece fits");
    assert!((large - pagedef::SP_CEIL).abs() < 1e-9, "{large}");
    let used = pagedef::height_units(2, 4) * large;
    assert!(
        used < pagedef::available_height() * 0.7,
        "a ten-bar Largo is printed large and the page is not full: {used}"
    );
}

// ---------------------------------------------------------------------------
// Spacing (§7.13's proportional justified spacing)
// ---------------------------------------------------------------------------

/// **§7.13's spacing law, measured**: `2.35 · ticks^0.42`, *"which is why bars
/// are all different widths"*.
///
/// The exponent is the claim: engraved spacing is strongly sub-linear, so a
/// semibreve gap is **3.204×** a semiquaver's for **16×** the duration, not
/// 16×. Both halves are measured here, the second on a real page.
///
/// Mutation: [`spacing::SPACE_EXP`] 0.42 → 1.0 (linear spacing) fails with
/// `a semibreve gap is 16.000× a semiquaver's, not sub-linear`; 0.0 (every gap
/// the same) fails the same assertion with `1.000×`, and would make every bar
/// on the page the same width.
#[test]
fn the_spacing_law_is_sub_linear_and_that_is_what_the_exponent_buys() {
    let semiquaver = spacing::space_for(1);
    let semibreve = spacing::space_for(16);
    assert!(
        (semiquaver - spacing::SPACE_BASE).abs() < 1e-12,
        "one tick earns the base: {semiquaver}"
    );
    let ratio = semibreve / semiquaver;
    assert!(
        (ratio - 3.204).abs() < 0.001,
        "a semibreve gap is {ratio:.3}× a semiquaver's, not sub-linear"
    );
    // Monotone, so a longer note is never narrower.
    for ticks in 1..64_u32 {
        assert!(spacing::space_for(ticks + 1) > spacing::space_for(ticks));
    }

    // …and on a real page the bars really are all different widths.
    let features = subject(Shape::default());
    let score = crate::score::build(&features, Treatment::Modal);
    let ticks = score.bar_ticks();
    let widths: Vec<f64> = score
        .bars
        .iter()
        .map(|bar| spacing::measure(bar, ticks).1)
        .collect();
    let mut distinct = widths.clone();
    distinct.sort_by(|a, b| a.partial_cmp(b).expect("no NaN"));
    distinct.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    assert!(
        distinct.len() * 2 >= widths.len(),
        "every bar on the page is {:.2} staff spaces wide",
        widths.first().copied().unwrap_or_default()
    );
    let (min, max) = (
        distinct.first().copied().expect("a bar"),
        distinct.last().copied().expect("a bar"),
    );
    assert!(
        max > min * 1.1,
        "the widest bar ({max:.2} sp) is not 10% wider than the narrowest ({min:.2} sp)"
    );
}

// ---------------------------------------------------------------------------
// Beams (§7.13's damped, clamped slope)
// ---------------------------------------------------------------------------

/// **§7.13's beam slope, measured at the shipped constants**: *"a slope damped
/// to 0.38 of the raw pitch difference and clamped to 1.5 sp"*.
///
/// The damping is arithmetic and asserted as such. The **clamp** is the part
/// §11.8.1 rule 4 is about: a control that needs a parameter the plate does
/// not ship measures the note's regime rather than the plate's. So the clamp
/// is measured on this plate's *own* beam groups — the raw rise a group of
/// this model's notes actually produces — rather than on an invented interval.
///
/// It is reachable: the melodic gestures of §13.3 span at most 15 diatonic
/// steps within a stave (positions are clamped to −8..=7), a step is 0.5 sp,
/// so a group's raw rise reaches 7.5 sp and `0.38 × 7.5 = 2.85 sp`, well past
/// the 1.5 sp clamp. The assertion below states the threshold exactly: the
/// clamp binds from a raw rise of 3.95 sp, which is 8 diatonic steps.
///
/// Mutation: [`engrave::BEAM_DAMPING`] 0.38 → 1.0 fails with
/// `assertion failed: (engrave::beam_rise(1.0 * sp / 5.0, sp) - 0.38 * sp / 5.0).abs() < 1e-12`;
/// [`engrave::BEAM_MAX_RISE_SP`] raised to 99 sp fails with
/// `the widest interval this model writes must reach the clamp`.
#[test]
fn the_beam_slope_is_damped_and_the_clamp_binds_on_this_plates_own_intervals() {
    let sp = 8.0;
    // Damping, at a rise no clamp touches: two diatonic steps is 1 sp.
    assert!((engrave::beam_rise(1.0 * sp / 5.0, sp) - 0.38 * sp / 5.0).abs() < 1e-12);
    let two_steps = engrave::beam_rise(1.9, sp);
    assert!(
        (two_steps - 1.9 * engrave::BEAM_DAMPING).abs() < 1e-12,
        "left: {two_steps}, right: {}",
        1.9 * engrave::BEAM_DAMPING
    );

    // The clamp, at the widest rise this plate's own positions can produce:
    // −8 to +7 is 15 steps, 7.5 sp at sp = 1.
    let widest = 15.0 * 0.5 * sp;
    assert!(
        (engrave::beam_rise(widest, sp) - engrave::BEAM_MAX_RISE_SP * sp).abs() < 1e-12,
        "the widest interval this model writes must reach the clamp"
    );
    // The exact threshold: 1.5 / 0.38 = 3.947 sp of raw rise, just under eight
    // diatonic steps.
    let threshold = engrave::BEAM_MAX_RISE_SP / engrave::BEAM_DAMPING;
    assert!(
        (threshold - 3.947_368_421_052_631_6).abs() < 1e-9,
        "{threshold}"
    );
    let seven_steps = 7.0 * 0.5;
    let eight_steps = 8.0 * 0.5;
    assert!(seven_steps < threshold && eight_steps > threshold);
    assert!(engrave::beam_rise(seven_steps * sp, sp) < engrave::BEAM_MAX_RISE_SP * sp);
    assert!(
        (engrave::beam_rise(eight_steps * sp, sp) - engrave::BEAM_MAX_RISE_SP * sp).abs() < 1e-12
    );
    // …and it is symmetric, because a beam can fall as well as rise.
    assert!(
        (engrave::beam_rise(-widest, sp) + engrave::BEAM_MAX_RISE_SP * sp).abs() < 1e-12,
        "a falling beam clamps at the same magnitude"
    );

    // Finally, the population: how many of this subject's own beam groups
    // reach the clamp. A claim about the clamp that no group reaches would be
    // measuring the note's regime (§11.8.1 rule 4).
    let features = subject(Shape::default());
    let score = crate::score::build(&features, Treatment::Modal);
    let (mut groups, mut clamped) = (0_usize, 0_usize);
    for bar in &score.bars {
        for voice in &bar.voices {
            for window in beamable_runs(voice) {
                groups += 1;
                let rise = f64::from(window.1 - window.0) * 0.5 * sp;
                if engrave::beam_rise(rise, sp).abs() >= engrave::BEAM_MAX_RISE_SP * sp - 1e-12 {
                    clamped += 1;
                }
            }
        }
    }
    assert!(groups > 20, "only {groups} beam groups to measure");
    assert!(
        clamped == 0 || clamped * 4 < groups,
        "the clamp is meant to be the exception, not the rule: {clamped} of {groups}"
    );
}

/// First and last positions of every run of beamable notes in a voice — the
/// raw pitch difference §7.13's damping is a fraction of.
fn beamable_runs(voice: &Voice) -> Vec<(Pos, Pos)> {
    let mut runs = Vec::new();
    let mut current: Vec<&Event> = Vec::new();
    let mut previous_end = u32::MAX;
    for event in &voice.events {
        if event.is_rest() {
            continue;
        }
        let beamable = engrave::beams_for(event.dur) > 0;
        let same_beat = event.onset / TICKS_PER_BEAT
            == current
                .first()
                .map_or(u32::MAX, |first| first.onset / TICKS_PER_BEAT);
        if beamable && !current.is_empty() && same_beat && previous_end == event.onset {
            current.push(event);
        } else {
            if current.len() > 1 {
                runs.push(extent(&current));
            }
            current.clear();
            if beamable {
                current.push(event);
            }
        }
        previous_end = event.onset + event.dur;
    }
    if current.len() > 1 {
        runs.push(extent(&current));
    }
    runs
}

fn extent(group: &[&Event]) -> (Pos, Pos) {
    let first = group[0].pitches.iter().copied().max().unwrap_or(0);
    let last = group[group.len() - 1]
        .pitches
        .iter()
        .copied()
        .max()
        .unwrap_or(0);
    (first, last)
}

// ---------------------------------------------------------------------------
// Rests (§7.13)
// ---------------------------------------------------------------------------

/// **§7.13's rest rules**: *"a bar of silence is always a centred semibreve
/// rest whatever the metre; dotted values get their dot in a space."*
///
/// The metre half is the interesting one, because it is a rule about the
/// **bar** rather than about the duration: in 3/4 a bar of silence is 12
/// ticks, which [`engrave::rest_shape`] would otherwise draw as a *dotted
/// minim* rest, at the first onset rather than in the middle of the bar. It is
/// measured on a hand-built piece — one 3/4 bar, four silent staves — through
/// [`engrave_score`], which is the whole engraver and takes no `Features`.
///
/// Mutation: `rest_shape(12)` returning `(0, false)` (a dotted minim rest
/// drawn as a semibreve) fails with `left: (0, false), right: (1, true)`;
/// removing the `event.dur == bar_ticks` branch from `draw_voice` fails the
/// centring with `3/4: the bar's silence sits 16.7% across its bar, not at its
/// centre` — which is where `rest_shape`'s dotted minim lands, at
/// `LEFT_PAD + 0.3` staff spaces from the barline instead of in the middle of
/// the bar.
#[test]
fn a_bar_of_silence_is_a_centred_semibreve_rest_in_every_metre() {
    // The shape table itself: the value → glyph mapping, dots included.
    assert_eq!(engrave::rest_shape(1), (4, false), "semiquaver");
    assert_eq!(engrave::rest_shape(2), (3, false), "quaver");
    assert_eq!(engrave::rest_shape(3), (3, true), "dotted quaver");
    assert_eq!(engrave::rest_shape(4), (2, false), "crotchet");
    assert_eq!(engrave::rest_shape(6), (2, true), "dotted crotchet");
    assert_eq!(engrave::rest_shape(8), (1, false), "minim");
    assert_eq!(engrave::rest_shape(12), (1, true), "dotted minim");
    assert_eq!(engrave::rest_shape(16), (0, false), "semibreve");

    // …and the bar rule overrides it, in both metres. The measurement takes no
    // geometry from the plate: a two-bar page is engraved, its barlines are
    // found as the only full-height columns of ink, and the second bar's rest
    // has to sit midway between the two that bound it.
    let opts = RenderOpts::new(1_024, false);
    let mut weights = Vec::new();
    for beats in [3_u32, 4] {
        let score = silent_bars(beats);
        let page = engrave_score(&score, &opts, Sheet::Page).expect("two bars");
        // The ruling is the same layout by construction — it is the same
        // `Score` — so differencing the two leaves the rests, the bar numbers
        // and the barlines, and the barlines are excluded by column.
        let ruled = engrave_score(&score, &opts, Sheet::Ruled).expect("the ruling alone");
        let (bars, rules) = barline_columns(&page.pixmap);
        assert!(
            bars.len() >= 3,
            "{beats}/4: found {} full-height marks, not a bracket and two barlines",
            bars.len()
        );
        let (left, right) = (bars[bars.len() - 2], bars[bars.len() - 1]);
        let (centre, weight) = rest_ink(&page.pixmap, &ruled.pixmap, &rules, left, right);
        let across = (centre - left) / (right - left);
        assert!(
            (across - 0.5).abs() < 0.08,
            "{beats}/4: the bar's silence sits {:.1}% across its bar, not at its centre",
            100.0 * across
        );
        weights.push(weight);
    }
    // "Whatever the metre": the two bars lay down comparable ink, because they
    // are the same glyph — the 2.8% between them is the sub-pixel phase of a
    // glyph that lands at a different x in a wider bar, not a different rest.
    let (three, four) = (weights[0], weights[1]);
    assert!(
        (three - four).abs() / four < 0.05,
        "a 3/4 bar of silence lays down {three:.0} of ink and a 4/4 bar {four:.0}, so they \
         are not the same rest"
    );
}

/// Columns of `page` that carry ink over most of the system's height — the
/// bracket and the barlines, and nothing else on a page of rests. Returns the
/// marks' centres and every column they occupy.
fn barline_columns(page: &Pixmap) -> (Vec<f64>, Vec<usize>) {
    let (width, height) = (page.width() as usize, page.height() as usize);
    let mut runs: Vec<f64> = Vec::new();
    let mut columns: Vec<usize> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    for x in 0..width {
        let dark = (0..height)
            .filter(|&y| {
                page.pixel(x as u32, y as u32)
                    .is_some_and(|pixel| u32::from(pixel.red()) + 40 < u32::from(PAPER[0]))
            })
            .count();
        // A barline spans four staves and their gaps; a rest glyph is half a
        // staff space tall, four times over.
        if dark * 8 > height {
            current.push(x);
            columns.push(x);
        } else if !current.is_empty() {
            #[allow(clippy::cast_precision_loss)]
            let centre = current.iter().sum::<usize>() as f64 / current.len() as f64;
            // A final barline is a thin rule and a thick one, and a bracket
            // stands beside the system's left line: neighbours within a staff
            // space are one mark.
            match runs.last_mut() {
                Some(previous) if centre - *previous < 12.0 => {
                    *previous = (*previous + centre) / 2.0
                }
                _ => runs.push(centre),
            }
            current.clear();
        }
    }
    (runs, columns)
}

/// The horizontal centroid and total weight of the ink `page` has and the
/// ruling does not, strictly between two columns and clear of every barline.
fn rest_ink(page: &Pixmap, ruled: &Pixmap, rules: &[usize], from: f64, to: f64) -> (f64, f64) {
    let width = page.width() as usize;
    let (mut weight, mut moment) = (0.0_f64, 0.0_f64);
    let (mut left, mut right) = (f64::MAX, 0.0_f64);
    for (index, (drawn, line)) in page.pixels().iter().zip(ruled.pixels()).enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let x = (index % width) as f64;
        if x <= from + 2.0 || x >= to - 2.0 {
            continue;
        }
        // A barline is not a rest, and the ruled sheet carries none of them.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let column = x as usize;
        if rules.iter().any(|&rule| rule.abs_diff(column) <= 2) {
            continue;
        }
        let ink = f64::from(line.red()) - f64::from(drawn.red());
        if ink <= 8.0 {
            continue;
        }
        weight += ink;
        moment += ink * x;
        left = left.min(x);
        right = right.max(x);
    }
    assert!(
        weight > 0.0,
        "the bar is empty of everything, rests included"
    );
    let _ = (left, right);
    (moment / weight, weight)
}

/// A score of two silent bars in `beats`/4, on four staves.
fn silent_bars(beats: u32) -> Score {
    let staves: Vec<StaveSpec> = (0..4)
        .map(|index| StaveSpec {
            name: format!("Stave {index}"),
            abbrev: format!("S{index}"),
            bass: index >= 2,
            program: 40,
            octave: 0,
        })
        .collect();
    let voice = Voice {
        events: vec![Event::rest(0, beats * TICKS_PER_BEAT)],
        level: 2,
        ..Voice::default()
    };
    let voices: Vec<Voice> = (0..staves.len()).map(|_| voice.clone()).collect();
    let bar = |number: u32, end: BarEnd| Bar {
        number,
        voices: voices.clone(),
        start_repeat: false,
        end,
        volta: None,
        tempo: None,
    };
    Score {
        score_version: crate::score::SCORE_VERSION,
        treatment: Treatment::Modal,
        orchestration: Orchestration::Strings,
        fingerprint: "35ba".repeat(16),
        tool_version: "0.0.0-test".to_owned(),
        title: "SILENCE".to_owned(),
        subtitle: "ELF64 x86-64 · 0 bytes".to_owned(),
        opus: "Op. 1".to_owned(),
        plate: "Exv. 0000000000".to_owned(),
        tempo_name: "Adagio".to_owned(),
        bpm: 60,
        beats,
        key: 0,
        mode: Mode::Major,
        systems: 1,
        bars_per_system: 2,
        staves,
        bars: vec![bar(1, BarEnd::Single), bar(2, BarEnd::Final)],
    }
}

// ---------------------------------------------------------------------------
// The engraver/composer boundary (§7.13, §11.12 item 2)
// ---------------------------------------------------------------------------

/// **§11.12 item 2**: *"the engraver drew every note and invented none."*
///
/// "Invented none" is structural — [`ledger::Notehead`] has no public
/// constructor — so what this measures is the other half: that no note of the
/// model was **dropped**, which a system that overflowed or an event skipped
/// by a `continue` would do silently.
///
/// Mutation: `draw_voice` skipping the first event of every voice
/// (`for &index in notes.iter().skip(1)`) fails with
/// `the page and the model disagree about how many noteheads there are —
/// left: 285, right: 350`.
#[test]
fn the_engraver_drew_every_note_the_model_holds() {
    let features = subject(Shape::default());
    let page = engraved(&features, &opts_at(512));
    let expected = notes_of(&page.score);
    assert!(
        expected.len() > 100,
        "§11.12 item 7: the fixture must actually contain music, not {} notes",
        expected.len()
    );
    assert_eq!(
        page.drawn.len(),
        expected.len(),
        "the page and the model disagree about how many noteheads there are"
    );
    assert_eq!(page.drawn, expected, "the page is not the model's notes");
}

/// The permit rule's other end, and **the hole review found in it**: every
/// notehead glyph on the sheet is either a claimed permit or the title block's
/// single metronome crotchet.
///
/// The first form of this test compared `Pen::noteheads_filled` against
/// `Ledger::len` while [`glyphs::Pen::metronome_note`] did not increment the
/// counter, so an engraver that called it beside every real note drew a second
/// notehead on every pitch and left all 37 tests green. The counter now counts
/// every glyph and the engraver reconciles it, which is what this asserts —
/// with the furniture on *and* off, because the allowance is one glyph and
/// only when the title block is drawn.
///
/// Mutation: `pen.metronome_note(..)` called beside every notehead fails with
/// `left: 700, right: 351`; the allowance widened to 2 fails with
/// `left: 351, right: 352`; dropping the `pen.notehead(..)` call while keeping
/// the claim fails with `left: 1, right: 351`.
#[test]
fn every_notehead_glyph_is_a_permit_or_the_metronome() {
    let features = subject(Shape::default());
    let with = engraved(&features, &opts_at(512));
    assert!(with.drawn.len() > 100, "nothing to reconcile");
    assert_eq!(with.furniture_glyphs, 1, "the title block's crotchet");
    assert_eq!(
        with.glyphs_filled,
        with.drawn.len() + with.furniture_glyphs,
        "a notehead glyph reached the page without a permit"
    );

    let without = engraved(&features, &RenderOpts::new(512, false));
    assert_eq!(without.furniture_glyphs, 0, "no title block, no allowance");
    assert_eq!(without.glyphs_filled, without.drawn.len());
    assert_eq!(with.drawn, without.drawn, "furniture is not music");

    // The ground draws neither.
    let ground = engrave_sheet(&features, &opts_at(512), Sheet::Blank).expect("a ground");
    assert_eq!((ground.glyphs_filled, ground.drawn.len()), (0, 0));
}

/// **The permit fixes the ink, not only the record** — the other hole review
/// found: with a `Point` argument, `y_of(position + 2)` compiled and put every
/// notehead a third off its pitch while §11.12 item 2 stayed green, because
/// the ledger recorded the pitch the engraver *claimed* rather than the one it
/// *drew*.
///
/// [`glyphs::Pen::notehead`] now takes the stave's middle line and computes
/// the centre itself, so the offset is unrepresentable. What is left to assert
/// is that the arithmetic it uses is the stave's: a diatonic step is half a
/// staff space, up is negative y, and the middle line is the middle line.
///
/// Mutation: `staff_y`'s `0.5` → `0.75` fails with `left: 21.0, right: 14.0`;
/// its sign flipped fails with `left: 114.0, right: 86.0`; the ink assertion
/// below fails on the same mutations by 4 px of centroid.
#[test]
fn a_claimed_note_is_drawn_on_the_line_the_permit_names() {
    let mut canvas = Canvas::for_opts(opts_at(512)).expect("a canvas");
    canvas.fill(tiny_skia::Color::from_rgba8(
        PAPER[0], PAPER[1], PAPER[2], 255,
    ));
    let mut pen = Pen::new(
        &mut canvas,
        tiny_skia::Color::from_rgba8(INK[0], INK[1], INK[2], 255),
        14.0,
    );
    assert!(
        (pen.staff_y(100.0, 0) - 100.0).abs() < 1e-12,
        "the middle line"
    );
    assert!(
        (pen.staff_y(100.0, 2) - 86.0).abs() < 1e-12,
        "left: {}, right: 86.0",
        pen.staff_y(100.0, 2)
    );
    assert!(
        (pen.staff_y(100.0, -2) - 114.0).abs() < 1e-12,
        "left: {}, right: 114.0",
        pen.staff_y(100.0, -2)
    );

    // …and the ink follows it. Two permits an octave apart, drawn through the
    // pen, land 3.5 staff spaces apart on the page — measured on the pixels
    // rather than on the return value, because the return value is the thing
    // under test.
    let mut ledger = Ledger::new();
    let low = Event {
        onset: 0,
        dur: 4,
        pitches: vec![-3],
        accidental: None,
        accent: false,
        staccato: false,
        trill: false,
    };
    let high = Event {
        pitches: vec![4],
        ..low.clone()
    };
    let permits: Vec<_> = ledger
        .claim(1, 0, &low)
        .into_iter()
        .chain(ledger.claim(1, 1, &high))
        .collect();
    let centres: Vec<f64> = permits
        .iter()
        .map(|permit| pen.notehead(120.0, 200.0, permit).y)
        .collect();
    assert!(
        (centres[0] - centres[1] - 7.0 * 0.5 * 14.0).abs() < 1e-12,
        "seven diatonic steps must be 3.5 staff spaces: {centres:?}"
    );
    // The pixels agree: the two heads are that far apart in ink, measured
    // centre to centre over the two contiguous runs of inked rows.
    let pixmap = canvas.into_pixmap();
    let inked: Vec<u32> = (0..pixmap.height())
        .filter(|&y| {
            (100..140).any(|x| {
                pixmap
                    .pixel(x, y)
                    .is_some_and(|pixel| u32::from(pixel.red()) + 40 < u32::from(PAPER[0]))
            })
        })
        .collect();
    let mut runs: Vec<(u32, u32)> = Vec::new();
    for row in inked {
        match runs.last_mut() {
            Some(run) if row <= run.1 + 1 => run.1 = row,
            _ => runs.push((row, row)),
        }
    }
    assert_eq!(runs.len(), 2, "two heads, two runs of ink: {runs:?}");
    let centre_of = |run: (u32, u32)| (f64::from(run.0) + f64::from(run.1)) / 2.0;
    let apart = centre_of(runs[1]) - centre_of(runs[0]);
    assert!(
        (apart - 7.0 * 0.5 * 14.0).abs() < 1.0,
        "the two heads are {apart:.1} px apart in ink, not {:.1}",
        7.0 * 0.5 * 14.0
    );
}

/// **The two seeds are two layers** (§7.13): the model's randomness and the
/// page's are different decisions, so the paper cannot move a note.
///
/// Mutation: giving the two layers one name ([`LAYER_PAPER`] `= "voices"`)
/// fails with `the two layers must not share a seed` and both 32-byte seeds
/// printed. That is the mutation worth having, because seeding the *mottle*
/// from the model's layer leaves the ledger untouched and every other
/// assertion here green — the seeds are the only place the split is
/// observable without a second projection to compare against.
#[test]
fn the_paper_seed_cannot_move_a_note() {
    let features = subject(Shape::default());
    let seeds = crate::seed::PlateSeeds::from_features(ID, &features).expect("a fingerprint");
    assert_ne!(
        seeds.layer_seed(crate::score::LAYER_VOICES),
        seeds.layer_seed(LAYER_PAPER),
        "the two layers must not share a seed"
    );

    // The page's own ledger is a function of the model alone: re-engraving the
    // same score with a different paper draw moves pixels and no notes.
    let page = engraved(&features, &opts_at(512));
    let mut whiter = features.clone();
    whiter.identity.fingerprint = "35bb".repeat(16);
    let other = engraved(&whiter, &opts_at(512));
    assert_ne!(
        page.pixmap.data(),
        other.pixmap.data(),
        "a different fingerprint must move the page"
    );

    // And the model is a function of the sidecar, not of the paper: two
    // renders of one sidecar are the same notes and the same pixels.
    let again = engraved(&features, &opts_at(512));
    assert_eq!(page.drawn, again.drawn);
    assert_eq!(page.pixmap.data(), again.pixmap.data());
}

/// **§11.12 item 6**: *"the page holds the same notes at every canvas size —
/// `--size` is a printing decision, not a musical one."*
///
/// Mutation: making the layout depend on the canvas (passing
/// `opts.size / 256` as the system count to `engrave::layout`) fails with
/// `the two sizes engraved a different number of noteheads — left: 175,
/// right: 350`: at 512² the page then keeps two of the four systems the
/// planner chose, and half the piece is not printed.
#[test]
fn the_page_holds_the_same_notes_at_every_canvas_size() {
    let features = subject(Shape::default());
    let small = engraved(&features, &opts_at(512));
    let large = engraved(&features, &opts_at(2_048));
    assert_eq!(
        small.drawn.len(),
        large.drawn.len(),
        "the two sizes engraved a different number of noteheads"
    );
    assert_eq!(small.drawn, large.drawn);
    assert_eq!(
        small.score, large.score,
        "the piece is not a printing choice"
    );
    assert_eq!(small.caps, large.caps, "§12.3: the caps are the model's");
}

/// **§11.12 item 10**: *"every orchestration engraves the same notes"*, which
/// is what makes §13.4's axis a pure timbre comparison.
///
/// Mutation: letting the edition transpose (`StaveSpec::octave` from the
/// chosen instrument's program) fails with `strings's Archi transposes —
/// left: -1, right: 0`, which is §13.4's own retracted design.
#[test]
fn every_orchestration_engraves_the_same_notes_and_sounds_at_written_pitch() {
    let features = subject(Shape::default());
    let reference = engrave_sheet(
        &features,
        &opts_at(512).with_orchestration(Some(Orchestration::Strings)),
        Sheet::Page,
    )
    .expect("a page");
    for orchestration in Orchestration::ALL {
        let page = engrave_sheet(
            &features,
            &opts_at(512).with_orchestration(Some(orchestration)),
            Sheet::Page,
        )
        .expect("a page");
        assert_eq!(
            page.drawn, reference.drawn,
            "{orchestration} engraves different notes from strings"
        );
        // §13.4: all eight sound at written pitch, so the digest moves with
        // the instruments and never with the pitches.
        for stave in &page.score.staves {
            assert_eq!(
                stave.octave, 0,
                "{orchestration}'s {} transposes",
                stave.name
            );
        }
        // …and the name and the program come from one record (§13.4).
        assert!(page
            .score
            .staves
            .iter()
            .all(|stave| !stave.name.is_empty() && !stave.abbrev.is_empty()));
    }
    // The four treatments, on the other hand, really are four different
    // pieces (§11.12 item 8).
    let pieces: Vec<Vec<DrawnNote>> = Treatment::ALL
        .into_iter()
        .map(|treatment| {
            engrave_sheet(
                &features,
                &opts_at(512).with_treatment(treatment),
                Sheet::Page,
            )
            .expect("a page")
            .drawn
        })
        .collect();
    for (index, one) in pieces.iter().enumerate() {
        for other in pieces.iter().skip(index + 1) {
            assert_ne!(one, other, "two treatments engraved the same piece");
        }
    }
}

// ---------------------------------------------------------------------------
// The model's own invariants (§13.2)
// ---------------------------------------------------------------------------

/// **§13.2's page-is-the-piece invariant**, and §13.5's ceiling.
///
/// Mutation: `build_ported` writing `systems * per_system + 1` bars fails with
/// `left: 25, right: 24`; [`TARGET_MAX_SECONDS`] raised to 999 leaves the slow
/// subject at 52.6 s and fails nothing — which is why the *ceiling* assertion
/// is on the shape that reaches it, and the cap test below is the one that
/// says it bound.
#[test]
fn the_page_is_the_piece_and_it_runs_under_the_ceiling() {
    for shape in [Shape::default(), Shape::deep(), Shape::slow()] {
        for treatment in Treatment::ALL {
            let features = subject(shape);
            let score = crate::score::build(&features, treatment);
            assert_eq!(
                score.bars.len(),
                score.systems * score.bars_per_system,
                "§13.2: bars.len() == systems × bars_per_system"
            );
            assert!(
                score.seconds() <= TARGET_MAX_SECONDS,
                "{treatment} on {shape:?} runs {:.1} s, past §13.5's ceiling",
                score.seconds()
            );
            assert!(
                (crate::score::build::MIN_STAVES..=crate::score::build::MAX_STAVES)
                    .contains(&score.staves.len()),
                "§12.3: 4–6 staves, not {}",
                score.staves.len()
            );
            assert_eq!(score.score_version, crate::score::SCORE_VERSION);
        }
    }
}

/// **§13.2's "two readings of one integer"**: a printed dynamic is the *name*
/// of its own level, so a page marked *ff* cannot play *mp*.
///
/// Mutation: `apply_dynamics` printing `LEVEL_NAMES[(slot + 1).min(5)]` while
/// storing `slot` fails with
/// `bar 1 stave 0 prints "p" at level 0 — left: "p", right: "pp"`. The obvious mutation —
/// `LEVEL_NAMES[slot.min(4)]`, clamping the printed mark to *f* — leaves this
/// **green**, because no bar of these subjects reaches level 5 and the
/// clamped branch is never taken; that is why the distinct-level count below
/// is asserted rather than assumed.
#[test]
fn a_printed_dynamic_is_the_name_of_its_own_level() {
    let features = subject(Shape::default());
    let mut printed = 0_usize;
    for treatment in Treatment::ALL {
        let score = crate::score::build(&features, treatment);
        for bar in &score.bars {
            for (stave, voice) in bar.voices.iter().enumerate() {
                assert!(usize::from(voice.level) < LEVEL_NAMES.len());
                if let Some(mark) = &voice.dynamic {
                    printed += 1;
                    assert_eq!(
                        mark.as_str(),
                        LEVEL_NAMES[usize::from(voice.level)],
                        "bar {} stave {stave} prints {mark:?} at level {}",
                        bar.number,
                        voice.level
                    );
                }
            }
        }
    }
    assert!(printed > 0, "no dynamic was printed at all");
    let mut marks: Vec<&str> = Vec::new();
    for treatment in Treatment::ALL {
        let score = crate::score::build(&features, treatment);
        for bar in &score.bars {
            for voice in &bar.voices {
                if let Some(mark) = &voice.dynamic {
                    if !marks.contains(&mark.as_str()) {
                        marks.push(LEVEL_NAMES[usize::from(voice.level)]);
                    }
                }
            }
        }
    }
    assert!(
        marks.len() >= 2,
        "every printed dynamic on this subject is {marks:?}, so an equality against one \
         name proves nothing"
    );
}

/// §13.2's pitch arithmetic — the one place a written note becomes a pitch.
///
/// Mutation: `BASS_MIDDLE` `3 * 7 + 1` → `3 * 7 + 2` fails with
/// `left: 52, right: 50`; dropping the key-signature branch fails with
/// `left: 71, right: 70` on one flat.
#[test]
fn the_middle_line_is_the_one_its_clef_names() {
    let treble = StaveSpec {
        name: "T".to_owned(),
        abbrev: "T".to_owned(),
        bass: false,
        program: 0,
        octave: 0,
    };
    let bass = StaveSpec {
        bass: true,
        ..treble.clone()
    };
    assert_eq!(midi_pitch(&treble, 0, 0, None), 71, "treble middle line B4");
    assert_eq!(midi_pitch(&bass, 0, 0, None), 50, "bass middle line D3");
    assert_eq!(midi_pitch(&treble, 1, 0, None), 72, "a diatonic step");
    assert_eq!(midi_pitch(&treble, 0, -1, None), 70, "one flat is B flat");
    assert_eq!(
        midi_pitch(&treble, 0, -1, Some(crate::score::Accidental::Natural)),
        71,
        "an explicit accidental overrides the signature"
    );
    // The clamp, which a hand-edited sidecar could otherwise drive out of the
    // MIDI range.
    assert_eq!(midi_pitch(&treble, -400, 0, None), 12);
    assert_eq!(midi_pitch(&treble, 400, 0, None), 108);
}

/// **§13.3's rhythmic row, measured**: the pentatonic *"contains no semitone
/// and no tritone, so whatever six staves happen to sound together cannot
/// clash"*, and the table's **0% harsh intervals**.
///
/// This is the one §13.3 claim the page can check without an exporter, because
/// it is a property of the model's pitches. It is measured over every
/// simultaneity of the whole piece.
///
/// Mutation: [`Style::ostinato`] off for `rhythmic` (so the melodic gestures
/// run instead) fails with `rhythmic: 12.9% harsh of 2015 simultaneities`.
#[test]
fn the_rhythmic_reading_cannot_sound_a_semitone_or_a_tritone() {
    let features = subject(Shape::default());
    let score = crate::score::build(&features, Treatment::Rhythmic);
    let (harsh, total) = harsh_share(&score);
    assert!(total > 200, "only {total} simultaneities to measure");
    assert_eq!(
        harsh,
        0,
        "rhythmic: {:.1}% harsh of {total} simultaneities",
        100.0 * harsh as f64 / total as f64
    );
    // The control: the same subject read literally, where nothing constrains
    // the vertical, does clash — so a zero above is a property of the
    // pentatonic rather than of a piece with nothing sounding together.
    let literal = crate::score::build(&features, Treatment::Literal);
    let (literal_harsh, literal_total) = harsh_share(&literal);
    assert!(
        literal_harsh > 0,
        "the literal control produced no harsh interval in {literal_total} \
         simultaneities, so the pentatonic claim is untested"
    );
}

/// Simultaneous pairs a semitone or a tritone apart, and the total.
fn harsh_share(score: &Score) -> (usize, usize) {
    let mut harsh = 0;
    let mut total = 0;
    for bar in &score.bars {
        // Sounding pitches per tick, over the bar.
        for tick in 0..score.bar_ticks() {
            let mut sounding: Vec<u8> = Vec::new();
            for (stave, voice) in bar.voices.iter().enumerate() {
                let Some(spec) = score.staves.get(stave) else {
                    continue;
                };
                for event in &voice.events {
                    if event.onset != tick {
                        continue;
                    }
                    for &position in &event.pitches {
                        let accidental = match event.accidental {
                            Some((at, kind)) if at == position => Some(kind),
                            _ => None,
                        };
                        sounding.push(midi_pitch(spec, position, score.key, accidental));
                    }
                }
            }
            for (index, &one) in sounding.iter().enumerate() {
                for &other in sounding.iter().skip(index + 1) {
                    total += 1;
                    let gap = one.abs_diff(other) % 12;
                    if gap == 1 || gap == 6 || gap == 11 {
                        harsh += 1;
                    }
                }
            }
        }
    }
    (harsh, total)
}

/// **§13.3's chord rule, on the material it is about** — the measurement the
/// committed corpus cannot make, because a generated fixture's opcode mixture
/// is close to uniform and lift then answers what dominance answers
/// (`the_chord_rule_and_the_rule_it_replaced_are_two_rules` records that).
///
/// > `mov` is the plurality of nearly every window, so a dominance rule gives
/// > every bar the same triad and the harmony never moves.
///
/// [`Shape::skewed`] is that material: one class is 400 of every function's
/// mixture, so it is the plurality of every window and of the binary. Under
/// dominance every bar takes its chord, and the piece sits on three pitch
/// classes; under lift the chord follows the class that is unusual *here*.
///
/// Mutation: [`ChordRule::Dominance`] made the shipped rule fails with
/// `on a subject with one plurality class, dominance holds 62.6% of the notes
/// on three pitch classes and lift 62.6%` — the two arms become one rule.
#[test]
fn the_chord_follows_the_lift_and_not_the_plurality() {
    let features = subject(Shape::skewed());
    let lift = concentration(&features, BuildPort::SHIPPED);
    let dominance = concentration(
        &features,
        BuildPort {
            chord: build::ChordRule::Dominance,
            ..BuildPort::SHIPPED
        },
    );
    assert!(
        dominance > lift + 10.0,
        "on a subject with one plurality class, dominance holds {dominance:.1}% of the \
         notes on three pitch classes and lift {lift:.1}%"
    );
    // …and on material where nothing is unusual the two rules agree, which is
    // why the corpus cannot see the difference.
    let flat = subject(Shape::default());
    let (flat_lift, flat_dominance) = (
        concentration(&flat, BuildPort::SHIPPED),
        concentration(
            &flat,
            BuildPort {
                chord: build::ChordRule::Dominance,
                ..BuildPort::SHIPPED
            },
        ),
    );
    assert!(
        (flat_lift - flat_dominance).abs() < 10.0,
        "the uniform subject separates the rules by {:.1} points, so the skewed one \
         proves nothing",
        (flat_lift - flat_dominance).abs()
    );
}

/// The share of a modal piece's notes on its three commonest pitch classes.
fn concentration(features: &Features, port: BuildPort) -> f64 {
    let built = build::build_ported(
        features,
        Treatment::Modal,
        Orchestration::default_for(Treatment::Modal),
        port,
    );
    let score = &built.score;
    let mut classes = [0_usize; 12];
    let mut total = 0_usize;
    for bar in &score.bars {
        for (stave, voice) in bar.voices.iter().enumerate() {
            let Some(spec) = score.staves.get(stave) else {
                continue;
            };
            for event in &voice.events {
                for &position in &event.pitches {
                    let accidental = match event.accidental {
                        Some((at, kind)) if at == position => Some(kind),
                        _ => None,
                    };
                    classes[usize::from(midi_pitch(spec, position, score.key, accidental) % 12)] +=
                        1;
                    total += 1;
                }
            }
        }
    }
    classes.sort_unstable();
    let top: usize = classes.iter().rev().take(3).sum();
    #[allow(clippy::cast_precision_loss)]
    if total == 0 {
        0.0
    } else {
        100.0 * top as f64 / total as f64
    }
}

/// **§7.13's clamp, on the mark it was written for** — the arithmetic half.
///
/// > a trill 3 sp above a notehead and a dynamic 4.5 sp below the middle line
/// > are the same `y` at a 9 sp stave pitch, so **both clamp**.
///
/// The trill's clamp shipped and the dynamic's did not: review found dynamics
/// at a fixed `mid + 4.3 sp` sitting on noteheads and beams on `ls` bar 30 and
/// `bat` bar 16 at 2048². [`engrave::dynamic_baseline`] has three regimes and
/// this asserts all three; the *population* — how often each regime is reached
/// and how many marks collide either way — is
/// `score_corpus`'s `the_dynamic_clears_the_music_it_stands_over`, because the
/// defect lives on real material.
///
/// Mutation: [`engrave::DYNAMIC_CLEAR_SP`] → 0.0 fails the pushed regime with
/// `left: 234.4, right: 232`; [`engrave::DYNAMIC_FLOOR_SP`] → 99.0 fails the
/// clamp with `left: 280.8, right: 992`; the span ignored in
/// [`engrave::voice_floor`] fails the floor assertion with
/// `left: 227.36, right: 236`.
#[test]
fn the_dynamic_hangs_below_the_music_and_clamps_before_the_stave_below() {
    let (mid, sp) = (200.0_f64, 8.0_f64);
    let nominal = mid + engrave::DYNAMIC_DROP_SP * sp;
    let clamp = mid + engrave::DYNAMIC_FLOOR_SP * sp;

    // 1. Music that leaves room: the mark hangs at its nominal drop.
    let high = mid - 2.0 * sp;
    assert!(
        (engrave::dynamic_baseline(mid, sp, high) - nominal).abs() < 1e-12,
        "left: {}, right: {nominal}",
        engrave::dynamic_baseline(mid, sp, high)
    );

    // 2. Music that does not: the mark is pushed under it.
    let low = mid + 4.0 * sp;
    let pushed = engrave::dynamic_baseline(mid, sp, low);
    assert!(
        (pushed - (low + engrave::DYNAMIC_CLEAR_SP * sp)).abs() < 1e-12,
        "left: {pushed}, right: {}",
        low + engrave::DYNAMIC_CLEAR_SP * sp
    );
    assert!(pushed > nominal, "the push must be downward");

    // 3. Music that comes down further than the stave pitch allows: the clamp
    //    holds the mark clear of the stave below, whose top line is 7 sp down.
    let deep = mid + 9.0 * sp;
    let clamped = engrave::dynamic_baseline(mid, sp, deep);
    assert!(
        (clamped - clamp).abs() < 1e-12,
        "left: {clamped}, right: {clamp}"
    );
    assert!(
        clamped < mid + 7.0 * sp,
        "a dynamic may not reach the top line of the stave below"
    );

    // …and the floor the three regimes read is the bar's own ink, over the x
    // span the mark stands on rather than the whole bar.
    let mut canvas = Canvas::for_opts(opts_at(512)).expect("a canvas");
    let pen = Pen::new(
        &mut canvas,
        tiny_skia::Color::from_rgba8(INK[0], INK[1], INK[2], 255),
        sp,
    );
    let under_the_mark = Voice {
        events: vec![Event {
            onset: 0,
            dur: 4,
            pitches: vec![-6],
            accidental: None,
            accent: false,
            staccato: false,
            trill: false,
        }],
        level: 2,
        ..Voice::default()
    };
    let x_of = |onset: u32| f64::from(onset) * 4.0 * sp;
    let span = (0.0, 3.0 * sp);
    let floor = engrave::voice_floor(&pen, &under_the_mark, mid, x_of, span);
    // Three spaces below the middle line: the stem goes **up**, so what a mark
    // underneath has to clear is the head's own bottom edge — half a notehead
    // below its centre. The articulation that sits lower still is not a floor
    // (see [`engrave::voice_floor`]: a 0.15 sp dot is not what an engraver
    // measures a dynamic against, and treating it as one drove every mark to
    // the clamp).
    let head_bottom = pen.staff_y(mid, -6) + glyphs::HEAD_B * sp;
    assert!(
        (floor - head_bottom).abs() < 1e-12,
        "left: {floor}, right: {head_bottom}"
    );
    let high_note = Voice {
        events: vec![Event {
            pitches: vec![8],
            ..under_the_mark.events[0].clone()
        }],
        ..under_the_mark.clone()
    };
    assert!(
        (engrave::voice_floor(&pen, &high_note, mid, x_of, span) - (mid + 2.0 * sp)).abs() < 1e-12,
        "a down-stem hangs from a high note and does not reach below the stave"
    );

    // …and a note at the other end of the bar is not the mark's business.
    let elsewhere = Voice {
        events: vec![Event {
            onset: 8,
            ..under_the_mark.events[0].clone()
        }],
        ..under_the_mark.clone()
    };
    assert!(
        (engrave::voice_floor(&pen, &elsewhere, mid, x_of, span) - (mid + 2.0 * sp)).abs() < 1e-12,
        "a mark clears what stands over it, not what the bar does elsewhere"
    );
}

// ---------------------------------------------------------------------------
// Caps (§12.3, §11.8.1 rule 3)
// ---------------------------------------------------------------------------

/// **§12.3's row, both halves of §11.8.1 rule 3**: a render that binds a cap
/// reports it, and a render that does not is missing the key entirely.
///
/// The stave cap is the sharp control: a call chain of six nodes offers six
/// strata and does not bind, seven offers seven and does.
///
/// Mutation: `record_if(built.caps.staves, ..)` → `record(..)` (the channel
/// that always reports) fails with
/// `left: ["score_staves"], right: [] — a chain of six must not bind`;
/// `offered_strata > MAX_STAVES` → `>=` fails the same way at six.
#[test]
fn the_stave_cap_binds_at_seven_strata_and_not_at_six() {
    let six = subject(Shape {
        chain: 6,
        ..Shape::default()
    });
    let seven = subject(Shape {
        chain: 7,
        ..Shape::default()
    });
    let below = engraved(&six, &opts_at(512));
    let above = engraved(&seven, &opts_at(512));
    assert_eq!(
        below.caps.names(),
        [] as [&str; 0],
        "a chain of six must not bind"
    );
    assert_eq!(above.caps.names(), [CAP_STAVES]);
    assert_eq!(below.score.staves.len(), 6);
    assert_eq!(above.score.staves.len(), 6, "and the cap held it at six");
}

/// The other cap: §13.5's 84-second ceiling, which refuses a layout the page
/// had room for.
///
/// Mutation: [`TARGET_MAX_SECONDS`] raised to 999 fails with `the slow subject
/// runs 216.0 s in 36 bars and reported []` — the ceiling stops refusing, the
/// page fills, and the piece is three and a half minutes long.
#[test]
fn the_bar_cap_binds_when_the_ceiling_refuses_a_page_the_plate_would_fill() {
    let slow = subject(Shape::slow());
    let page = engraved(&slow, &opts_at(512));
    assert!(
        page.caps.contains(CAP_BARS),
        "the slow subject runs {:.1} s in {} bars and reported {:?}",
        page.score.seconds(),
        page.score.bars.len(),
        page.caps.names()
    );
    // …and the piece really is under the ceiling *because* of it.
    assert!(page.score.seconds() <= TARGET_MAX_SECONDS);
    let ordinary = engraved(&subject(Shape::default()), &opts_at(512));
    assert!(
        !ordinary.caps.contains(CAP_BARS),
        "an Allegretto page is not length-bound"
    );
}

/// §12.3's caps are reported in that table's row order, and are functions of
/// `Features` alone — so no `CAP_SIZE_WITNESSES` row is owed.
///
/// Mutation: recording the bar cap before the stave cap fails with
/// `left: ["score_bars", "score_staves"], right: ["score_staves", "score_bars"]`.
#[test]
fn the_caps_are_in_row_order_and_do_not_depend_on_the_canvas() {
    let both = subject(Shape {
        chain: 9,
        ..Shape::slow()
    });
    let small = engraved(&both, &opts_at(512));
    let large = engraved(&both, &opts_at(2_048));
    assert_eq!(small.caps.names(), [CAP_STAVES, CAP_BARS]);
    assert_eq!(small.caps, large.caps);
    // The model reports them; the plate only copies them across.
    let built = build::build_ported(
        &both,
        Treatment::Modal,
        Orchestration::Strings,
        BuildPort::SHIPPED,
    );
    assert_eq!(
        built.caps,
        ScoreCaps {
            staves: true,
            bars: true
        }
    );
}

// ---------------------------------------------------------------------------
// The sheet: palette, furniture, ground (§7.2.5, §7.4.5, §11.11.5)
// ---------------------------------------------------------------------------

/// §7.13's palette: *"black ink on cream, nothing else"* — every pixel of the
/// page is a blend of [`PAPER`] and [`INK`], give or take the mottle.
///
/// Mutation: a yellower paper ([`PAPER`] `[238, 231, 120]`, still "cream" to a
/// reader) fails with `a pixel at (454, 393) is 5.0 codes off the paper→ink
/// axis` — the axis moves with the constant, so what it catches is the *ink*
/// no longer lying on it.
#[test]
fn black_on_cream_and_nothing_else() {
    let features = subject(Shape::default());
    let page = engraved(&features, &opts_at(512));
    let (mut worst, mut where_) = (0.0_f64, (0_u32, 0_u32));
    for (index, pixel) in page.pixmap.pixels().iter().enumerate() {
        let rgb = [
            f64::from(pixel.red()),
            f64::from(pixel.green()),
            f64::from(pixel.blue()),
        ];
        // Project onto the paper→ink segment and measure the residual.
        let axis = [
            f64::from(INK[0]) - f64::from(PAPER[0]),
            f64::from(INK[1]) - f64::from(PAPER[1]),
            f64::from(INK[2]) - f64::from(PAPER[2]),
        ];
        let delta = [
            rgb[0] - f64::from(PAPER[0]),
            rgb[1] - f64::from(PAPER[1]),
            rgb[2] - f64::from(PAPER[2]),
        ];
        let dot: f64 = axis.iter().zip(delta).map(|(a, d)| a * d).sum();
        let norm: f64 = axis.iter().map(|a| a * a).sum();
        let t = (dot / norm).clamp(0.0, 1.0);
        let residual: f64 = axis
            .iter()
            .zip(delta)
            .map(|(a, d)| {
                let error = d - a * t;
                error * error
            })
            .sum::<f64>()
            .sqrt();
        if residual > worst {
            worst = residual;
            #[allow(clippy::cast_possible_truncation)]
            let (x, y) = (
                (index % page.pixmap.width() as usize) as u32,
                (index / page.pixmap.width() as usize) as u32,
            );
            where_ = (x, y);
        }
    }
    // The mottle is ±2 levels on each channel, so 2√3 = 3.46 is its own
    // ceiling; anything above that is a third colour.
    assert!(
        worst <= 3.47,
        "a pixel at {where_:?} is {worst:.1} codes off the paper→ink axis"
    );
}

/// §7.13's mottle: *"a faint two-octave mottle (±2 levels out of 255)"*, and
/// §7.2.1 corollary 1's exemption depends on that number.
///
/// Mutation: [`MOTTLE_COARSE`] 1.4 → 4.0 fails with
/// `the mottle reaches 4.6 levels, past §7.13's ±2`.
#[test]
fn the_mottle_is_two_octaves_of_two_levels() {
    assert!(
        (MOTTLE_COARSE + MOTTLE_FINE - 2.0).abs() < 1e-12,
        "the mottle reaches {} levels, past §7.13's ±2",
        MOTTLE_COARSE + MOTTLE_FINE
    );
    // Two octaves, not one: neither amplitude may be zero. (A `const` block,
    // because clippy is right that this is a compile-time fact — and it is one
    // worth stating, since a mottle with one octave is a flat dither.)
    const { assert!(MOTTLE_COARSE > 0.0 && MOTTLE_FINE > 0.0) };

    // …and it is on the sheet: a blank corner of the page is not one colour.
    let features = subject(Shape::default());
    let page = engraved(&features, &opts_at(512));
    let mut levels: Vec<u8> = Vec::new();
    for y in 2..30 {
        for x in 2..30 {
            levels.push(page.pixmap.pixel(x, y).expect("in bounds").red());
        }
    }
    let low = levels.iter().copied().min().expect("pixels");
    let high = levels.iter().copied().max().expect("pixels");
    assert!(
        high > low,
        "the paper is a flat fill: every corner pixel is {low}"
    );
    assert!(
        u32::from(high - low) <= 5,
        "the corner spans {low}..={high}, which is not a faint mottle"
    );
}

/// §7.4.5's `Integral` contract: the title block carries at least what the
/// shared band carries.
///
/// Mutation: this is the failure the manuscript plate shipped and review
/// caught — a caption that drops three of the five fields. Removing the
/// imprint from [`caption_lines`] fails with
/// `the caption must name the plate and its version: ["SCORE-SAMPLE.ELF", …]`.
#[test]
fn the_caption_carries_everything_the_shared_band_carries() {
    let features = subject(Shape::default());
    let page = engraved(&features, &opts_at(512));
    let lines = caption_lines(&page.score);
    let text = lines.join(" · ");
    assert!(
        text.contains("SCORE-SAMPLE.ELF"),
        "the caption must name the file: {text:?}"
    );
    assert!(
        text.contains("ELF64 x86-64"),
        "the caption must carry the format and arch: {text:?}"
    );
    assert!(
        text.contains("24,576 bytes"),
        "the caption must carry the size: {text:?}"
    );
    assert!(
        text.contains(&features.identity.fingerprint[..10]),
        "the caption must carry the fingerprint prefix: {text:?}"
    );
    assert!(
        text.contains("score v1"),
        "the caption must name the plate and its version: {text:?}"
    );
    assert!(
        text.contains(&format!("exeviz {}", features.tool_version)),
        "the caption must carry the tool version: {text:?}"
    );
    // …and every line of it is drawn, which is what `--no-furniture` removes.
    let with = engraved(&features, &opts_at(512));
    let without = engraved(&features, &RenderOpts::new(512, false));
    assert!(
        moved(&with.pixmap, &without.pixmap) > 200,
        "--no-furniture must suppress the title block; only {} pixels moved",
        moved(&with.pixmap, &without.pixmap)
    );
    // …and it removes *only* that: the music is untouched.
    assert_eq!(with.drawn, without.drawn);
}

/// §11.11.5: the ground is **the blank leaf** — the paper and its mottle, and
/// nothing the binary decided, *including the staves*.
///
/// The candidate this plate rejected — the ruled sheet — is kept as
/// [`Sheet::Ruled`] and measured in
/// `the_ground_this_plate_rejected_is_the_one_the_binary_ruled`, where the
/// four frozen rows are; what is here is the part that needs no freeze.
///
/// Mutation: `Plate::ground` delegating to `render` fails the first assertion
/// with `a control that is the thing it controls proves nothing`, which is
/// also what `every_plate_is_distinguished_from_its_own_ground` checks from
/// the harness side. `Plate::ground` returning the rejected candidate instead
/// fails with `the ruled candidate has no ruling on it` — the two sheets
/// become the same one.
#[test]
fn the_ground_is_the_blank_leaf_and_not_the_render() {
    let features = subject(Shape::default());
    let opts = opts_at(512);
    let page = ScorePlate.render(&features, &opts).expect("a page");
    let ground = ScorePlate.ground(&features, &opts).expect("a ground");
    assert_ne!(
        page.pixmap.data(),
        ground.pixmap.data(),
        "a control that is the thing it controls proves nothing"
    );

    // The ground carries no ruling: it differs from the ruled candidate by the
    // whole of the ruling, and the ruling is most of the page's ink.
    let ruled = engrave_sheet(&features, &opts, Sheet::Ruled).expect("the other candidate");
    let ruling = moved(&ground.pixmap, &ruled.pixmap);
    let music = moved(&page.pixmap, &ruled.pixmap);
    assert!(ruling > 2_000, "the ruled candidate has no ruling on it");
    assert!(
        ruling > music,
        "the ruling is the larger population, and a ground carrying it would \
         be measuring itself: left: {ruling}, right: {music}"
    );

    // …and neither candidate carries a notehead: the pen filled none.
    for sheet in [Sheet::Ruled, Sheet::Blank] {
        let bare = engrave_sheet(&features, &opts, sheet).expect("a ground");
        assert!(bare.drawn.is_empty(), "{sheet:?} engraved music");
    }
    assert!(!engraved(&features, &opts).drawn.is_empty());

    // The paper is on both sheets at the same seed, which is what makes it
    // cancel in §11.11.5's ink pair rather than be estimated: a corner of the
    // page with nothing drawn on it is bit-identical to the ground's.
    for y in 2..24_u32 {
        for x in 2..24_u32 {
            assert_eq!(
                page.pixmap.pixel(x, y),
                ground.pixmap.pixel(x, y),
                "the paper does not cancel at ({x}, {y})"
            );
        }
    }
}

/// The plate is a pure function of its sidecar and its options — §10, and the
/// property every golden rests on.
///
/// Mutation: reading the clock or the environment anywhere on this path is
/// lint-banned (§6.2) and cannot be written, so what this test defends is the
/// weaker reachable property — that two renders of one sidecar, and two
/// sidecars built the same way, are the same value. Every mutation in this
/// file that changes the picture fails it as a side effect; it is here as the
/// determinism guard the goldens rest on rather than as a claim of its own.
#[test]
fn the_plate_is_a_pure_function_of_its_sidecar() {
    let features = subject(Shape::default());
    let first = engraved(&features, &opts_at(512));
    let second = engraved(&features, &opts_at(512));
    assert_eq!(first.pixmap.data(), second.pixmap.data());
    assert_eq!(first.drawn, second.drawn);
    assert_eq!(first.score, second.score);
    // A second sidecar built the same way is the same piece — the model reads
    // values, never addresses or iteration order.
    let twin = subject(Shape::default());
    assert_eq!(crate::score::build(&twin, Treatment::Modal), first.score);
}

/// A degenerate subject still produces a page rather than a panic (§9.1):
/// every plate must draw or decline, never abort. `Tier::Code` means the CLI
/// declines an empty code tier before this is reached, but a sidecar with
/// functions and no texture is not declined and must still engrave.
///
/// Mutation: removing `generate`'s degenerate-input fallback fails with
/// `left: 0, right: 12` — the page would carry no bars at all, and §13.2's
/// page-is-the-piece invariant with it.
#[test]
fn a_subject_with_no_texture_still_prints_a_page() {
    let mut features = raw_subject(Shape::default());
    features.code.texture = CodeTexture::empty();
    features.finalize();
    let page = engraved(&features, &opts_at(512));
    assert_eq!(
        page.score.bars.len(),
        page.score.systems * page.score.bars_per_system
    );
    // Every bar is silent except the last, which is §13.10's closing chord —
    // *"every piece ends on a held chord"* — so the ledger holds exactly one
    // bar's worth of noteheads and no more.
    let staves = page.score.staves.len();
    assert_eq!(
        page.drawn.len(),
        staves,
        "a textureless subject has no windows, so only the cadence sounds"
    );
    assert!(page
        .drawn
        .iter()
        .all(|note| note.bar == page.score.bars.len() as u32));
    // The page is still a page: staves, clefs and the title block.
    let ground = engrave_sheet(&features, &opts_at(512), Sheet::Ruled).expect("a ground");
    assert!(moved(&page.pixmap, &ground.pixmap) > 1_000);
}

/// The layout prints exactly the bars the planner chose — so the page never
/// runs long and the last system is as full as the first (§7.13's justified
/// spacing) — and **which of the two justification clamps is reachable**.
///
/// This assertion is on [`engrave::layout`] rather than on the model, and the
/// difference is the whole test: the first version of it compared
/// `bars.len()` against `systems × bars_per_system`, which is a property of
/// the `Score` that the engraver cannot break — the greedy-layout mutation
/// below left it green.
///
/// **The clamp, corrected.** This test used to record the `x1 <= right` guard
/// as "not mutation-reachable because the 1.45× cap keeps the cursor inside",
/// and review pointed out that the reasoning names the wrong clamp: a factor
/// **above** 1 can only make a system wider *towards* the margin it is
/// computed from, and it is the **0.55 floor** — a system whose natural width
/// is more than 1.8× what it has — that would overflow, with `.min(page.right)`
/// truncating only the staff lines while the bars ran on. Measured over the
/// corpus at 2048², the shipped factors span **0.896 to 1.450 over 35
/// systems, 11 of them at the ceiling and none at the floor**
/// (`the_justification_never_reaches_the_clamp_that_could_overflow`) — so the
/// reachable clamp is the harmless one and the guard is a guard.
///
/// Mutation: `layout` filling greedily to [`pagedef::MAX_BARS_PER_SYSTEM`]
/// instead of to the planner's count fails with
/// `system 0 holds 9 bars, not 7`.
#[test]
fn the_layout_prints_exactly_the_bars_the_planner_chose() {
    let features = subject(Shape::default());
    let opts = opts_at(512);
    let page = engraved(&features, &opts);
    let score = &page.score;
    let geometry = Page {
        sp: pagedef::staff_space(score.systems, score.staves.len()).expect("a rastral") * 0.25,
        left: pagedef::MARGIN_LEFT * 0.25,
        right: 512.0 - pagedef::MARGIN_RIGHT * 0.25,
        top: pagedef::MUSIC_TOP * 0.25,
        stave_pitch: 9.0,
        system_gap: 9.0,
    };
    let systems = engrave::layout(score, &geometry, score.systems, score.bars_per_system);
    assert_eq!(systems.len(), score.systems);
    let mut placed = 0;
    for (index, system) in systems.iter().enumerate() {
        assert_eq!(
            system.bars.len(),
            score.bars_per_system,
            "system {index} holds {} bars, not {}",
            system.bars.len(),
            score.bars_per_system
        );
        assert!(
            system.x1 <= geometry.right + 1e-9,
            "system {index} ends at {:.1} px on a 512 px page",
            system.x1
        );
        placed += system.bars.len();
    }
    assert_eq!(placed, score.bars.len(), "the page dropped a bar");
}

/// §13.3's metre row, and the `Mode`/key pairing §13.3's key row states.
///
/// Mutation: `beats_for`'s threshold 0.11 → 0.0 fails with
/// `under 11% conditional branches is 4/4 — left: 3, right: 4`.
#[test]
fn the_metre_and_the_key_are_the_binarys() {
    let features = subject(Shape::default());
    let score = crate::score::build(&features, Treatment::Modal);
    let branches: u64 = features
        .code
        .functions
        .iter()
        .map(|f| u64::from(f.branch_count))
        .sum();
    let instructions: u64 = features
        .code
        .functions
        .iter()
        .map(|f| u64::from(f.instr_count))
        .sum();
    #[allow(clippy::cast_precision_loss)]
    let rate = branches as f64 / instructions as f64;
    assert!(rate < 0.11, "this subject's branch rate is {rate:.3}");
    assert_eq!(score.beats, 4, "under 11% conditional branches is 4/4");
    // Sharps title the piece major, flats minor (§13.3).
    match score.mode {
        Mode::Major => assert!(score.key >= 0),
        Mode::Minor => assert!(score.key < 0),
    }
    assert!((1..=5).contains(&score.key.abs()), "key {}", score.key);
}
