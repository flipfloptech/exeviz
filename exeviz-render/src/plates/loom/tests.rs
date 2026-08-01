//! The plate's own tests (design §7.9), under §11.8.1's six conventions.
//!
//! Every assertion here was broken before it was believed: the doc comment of
//! each test names the mutation and quotes the failure it produced, and
//! §7.9's four named failures are *rendered controls* ([`Rules`]) rather than
//! remembered numbers, re-measured on every run.
//!
//! **Rule 4's tell, applied to this plate, changed one of §7.9's sentences —
//! and §7.9 now carries the change.** See
//! `an_unbalanced_rise_thins_the_figure_it_does_not_erase_it`: the old
//! sentence's stated mechanism ("splits every threading pair") is
//! arithmetically false at every rise, and the failure it predicts does not
//! occur at the shipped constants. The *rule* survives — `rise = shafts/2` is
//! normative and is what ships — for the reason
//! `the_rise_is_what_balances_the_block_and_half_the_shafts_is_the_balance`
//! measures and §7.9's bullet now gives (PR 19).

use exeviz_core::features::{
    Arch, BinaryFormat, ByteClass, ByteFeatures, CallEdge, CallTarget, ClassMapBuilder,
    CodeFeatures, CodeTexture, Container, DigramField, Discovery, DiscoveryProvenance,
    EntropyCurve, Features, FingerprintKind, Function, Identity, InputInfo, RelocDensity, Section,
    SectionKind, StringSample, TrigramCloud, ValueCurve, Warning, WarningCode, ANALYSIS_VERSION,
    FEATURES_FORMAT_VERSION, NORMALIZATION_VERSION, PERM_R, PERM_W, PERM_X, TOOL_VERSION,
};

use crate::flatness::{self, Flatness, Ink};
use crate::plate::FurnitureMode;

use super::draft::{
    apportion, call_order, quantile_levels, repair_short_runs, sett_for, step_toward,
    threshold_levels, walk_motif, weft_entries, Cloth, Draft, PickKind, RiseRule, Rules, Tieup,
    GROUND_ENDS, MAX_ENDS, MAX_PICKS, MIN_ENDS, MIN_HALF_PICKS,
};
use super::*;

// ---------------------------------------------------------------------------
// A synthetic sidecar carrying every field this plate reads
// ---------------------------------------------------------------------------

/// How the synthetic file is laid out, in bytes.
const FILE_SIZE: u64 = 65_536;

/// What one synthetic subject varies. Everything here is a field §7.9's table
/// names as a draft element's source.
#[derive(Debug, Clone, Copy)]
struct Subject {
    /// Functions — the treadling's population.
    functions: usize,
    /// Instructions in the smallest function; the rest scale from it.
    instr: u32,
    /// Out-degree of the call graph.
    fanout: usize,
    /// Add cross edges, so the call graph is a DAG rather than a tree and a
    /// function can be pushed onto the walk's stack by two different callers.
    /// Without them the depth-first walk cannot revisit anything whatever its
    /// bookkeeping does, and its bound is untested (measured: deleting the
    /// `visited` check on pop left the walk test green on a tree).
    cross: bool,
    /// Class-map runs, which set the grist and therefore the sett.
    runs: usize,
    /// Spread of the entropy curve, in quanta: a *narrow* one is the case
    /// fixed thresholds cannot band and quantiles can.
    entropy_spread: u16,
    /// Override `opclass_totals` with this many equally loud classes, for the
    /// shaft-count test. **Zero means the honest thing**: the totals are the
    /// sum of the functions' own mixtures, as a real sidecar's are, so the
    /// treadling's log-ratio is measured against a baseline the groups really
    /// came from.
    loud_classes: usize,
    /// Branch + jump share of the totals, which is the twill's direction.
    branchy: bool,
    /// Let the class map carry structural runs (headers, strings, padding),
    /// whose *identity* chooses their threading block. `false` leaves the
    /// entropy curve owning every zone, which is what the entropy rule's
    /// control needs to measure only itself.
    structural: bool,
    /// Analysis warnings — misthreaded heddles.
    warnings: usize,
    /// Sketch lane 0 — the dye lot.
    lane0: u64,
}

impl Default for Subject {
    fn default() -> Self {
        Subject {
            functions: 400,
            instr: 40,
            fanout: 3,
            cross: true,
            runs: 900,
            entropy_spread: 2_600,
            loud_classes: 0,
            branchy: false,
            structural: true,
            warnings: 0,
            lane0: 3,
        }
    }
}

impl Subject {
    fn sparse() -> Self {
        Subject {
            functions: 4,
            ..Subject::default()
        }
    }
}

/// A finalized sidecar for one synthetic subject.
fn features_for(subject: Subject) -> Features {
    let mut features = raw_features(subject);
    features.finalize();
    features
}

#[allow(clippy::too_many_lines)]
fn raw_features(subject: Subject) -> Features {
    let windows = EntropyCurve::window_count_for(FILE_SIZE);
    let entropy = EntropyCurve {
        window: EntropyCurve::window_size_for(FILE_SIZE),
        values_q: (0..windows)
            .map(|window| {
                // A wandering curve whose *span* is `entropy_spread`, from a
                // floor of 1.5 bits. Narrow spans are the case §7.9's
                // quantile rule exists for; 4,096 is §3.4's quantum ceiling.
                let phase = (window * 37 + (window * window) % 101) % 256;
                #[allow(clippy::cast_possible_truncation)]
                let value =
                    (768 + phase * u64::from(subject.entropy_spread) / 256).min(4_096) as u16;
                value
            })
            .collect(),
    };

    let mut class_map = ClassMapBuilder::new();
    let run = (FILE_SIZE / subject.runs.max(1) as u64).max(1);
    let mut at = 0_u64;
    let mut index = 0_u64;
    while at < FILE_SIZE {
        let length = run.min(FILE_SIZE - at);
        let class = if subject.structural {
            match index % 6 {
                0 => ByteClass::Header,
                1 => ByteClass::Code,
                2 => ByteClass::AsciiString,
                3 => ByteClass::Data,
                4 => ByteClass::ZeroRun,
                _ => ByteClass::HighEntropy,
            }
        } else {
            match index % 3 {
                0 => ByteClass::Code,
                1 => ByteClass::Data,
                _ => ByteClass::HighEntropy,
            }
        };
        class_map.push(class, length);
        at += length;
        index += 1;
    }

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

    let functions: Vec<Function> = (0..subject.functions)
        .map(|index| function_at(index, subject.instr))
        .collect();

    let mut call_edges: Vec<CallEdge> = Vec::new();
    for child in 1..subject.functions {
        let parent = (child - 1) / subject.fanout.max(1);
        #[allow(clippy::cast_possible_truncation)]
        call_edges.push(CallEdge {
            from: parent as u32,
            to: CallTarget::Function(child as u32),
            count: 1 + (child % 7) as u32,
        });
    }
    if subject.cross {
        for child in 8..subject.functions {
            #[allow(clippy::cast_possible_truncation)]
            call_edges.push(CallEdge {
                from: (child - 7) as u32,
                to: CallTarget::Function(child as u32),
                count: 2,
            });
        }
    }
    call_edges.sort_by(CallEdge::canonical_cmp);
    call_edges.dedup_by(|a, b| a.from == b.from && a.to == b.to);

    let sections: Vec<Section> = (0..4)
        .map(|index| {
            let span = FILE_SIZE / 4;
            let file_off = span * u64::from(index);
            Section {
                index,
                name: format!(".sec{index}"),
                kind: match index % 3 {
                    0 => SectionKind::Code,
                    1 => SectionKind::Rodata,
                    _ => SectionKind::Data,
                },
                va: 0x1000 + file_off,
                vsize: span,
                file_off,
                file_size: span,
                perms: match index {
                    0 => PERM_R | PERM_X,
                    1 => PERM_R,
                    _ => PERM_R | PERM_W,
                },
                entropy_q: entropy
                    .mean_q(FILE_SIZE, file_off, file_off + span)
                    .unwrap_or(0),
                class_tally: {
                    let mut tally = [0_u64; 13];
                    tally[ByteClass::Data.index()] = span;
                    tally
                },
            }
        })
        .collect();

    let mut opclass_totals = [0_u64; 16];
    if subject.loud_classes == 0 {
        // The honest totals: the sum of what the functions actually decoded.
        for function in &functions {
            for (class, count) in function
                .opclass_mix()
                .expect("our own mixture decodes")
                .into_iter()
                .enumerate()
            {
                opclass_totals[class] += u64::from(count);
            }
        }
    } else {
        opclass_totals = [1_u64; 16];
        for total in opclass_totals.iter_mut().take(subject.loud_classes.min(16)) {
            *total = 1_000;
        }
    }
    if subject.branchy {
        // CondBranch (6) and Jump (7) well past §7.9's 11.5%, as a *share* of
        // whatever the totals already are — an absolute number would be a
        // different fraction on every subject.
        let sum: u64 = opclass_totals.iter().sum();
        opclass_totals[6] = sum / 4;
        opclass_totals[7] = sum / 8;
    }

    Features {
        format_version: FEATURES_FORMAT_VERSION,
        analysis_version: ANALYSIS_VERSION,
        tool_version: TOOL_VERSION.to_owned(),
        input: InputInfo {
            filename: "loom-sample.elf".to_owned(),
            file_size: FILE_SIZE,
            file_blake3: "5e".repeat(32),
            format: BinaryFormat::Elf64,
            arch: Arch::X86_64,
            little_endian: true,
            entry_va: 0x1000,
        },
        identity: Identity {
            kind: FingerprintKind::Semantic,
            fingerprint: "9c41".repeat(16),
            normalization_version: NORMALIZATION_VERSION,
            sketch: [subject.lane0, 13, 2, 71, 29, 3, 17, 11],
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
            texture: CodeTexture::empty(),
            opclass_totals,
        },
        warnings: (0..subject.warnings)
            .map(|index| Warning {
                code: WarningCode::FunctionRangeCapReached,
                detail: format!("synthetic warning {index}"),
            })
            .collect(),
        finalized: false,
    }
}

/// A plausible whole-binary x86 opcode profile, in §14.2's class order:
/// `Mov` at 40%, `Arith` 15%, `CondBranch` 8%, `Stack` 8%, and a long tail.
/// Nine classes clear §7.9's 2.5%, so this subject weaves on eight shafts, and
/// branch + jump is 10.9%, just under the S-twill threshold.
const PROFILE: [u32; 16] = [
    150, // Arith
    50,  // Logic
    20,  // Shift
    10,  // MulDiv
    400, // Mov
    80,  // Stack
    80,  // CondBranch
    30,  // Jump
    50,  // Call
    40,  // Ret
    20,  // SimdInt
    10,  // SimdFp
    2,   // Crypto
    5,   // System
    20,  // Nop
    30,  // Other
];

/// One synthetic function. `instr_count`, `cyclomatic` and the opcode mixture
/// vary on different cycles, so no two draft elements read the same rank.
fn function_at(index: usize, base: u32) -> Function {
    #[allow(clippy::cast_possible_truncation)]
    let index32 = index as u32;
    let cfg_edges = 6 + index32 % 23;
    let basic_blocks = 4 + index32 % 5;
    let length = 32 + u64::from((index32 * 53) % 900);
    let start = 0x1000 + u64::from(index32) * 1_024;
    // A plausible x86 profile — `Mov` at 40% of every function, which is what
    // makes an argmax treadling say nothing — with one class over-represented
    // on top, which is what the log-ratio is supposed to find.
    let mut mix = PROFILE;
    mix[(index * 5) % 16] += 300 + index32 % 200;
    Function {
        index: index32,
        entry_va: start,
        ranges: vec![(start, length)],
        claimed_len: length,
        name: None,
        discovery: Discovery::Symbol,
        fingerprint_member: true,
        norm_hash: format!("{:02x}", index % 256).repeat(16),
        instr_count: base + (index32 * 37) % 400,
        basic_blocks,
        cfg_edges,
        cyclomatic: Function::cyclomatic_for(cfg_edges, basic_blocks),
        loop_depth_max: (index32 % 5) as u16,
        branch_count: index32 % 17,
        opclass_mix_b64: Function::encode_opclass_mix(&mix),
        len_hist: [1, 3, 7, 9, 6, 4, 3, 2, 1, 1, 0, 0, 0, 0, 0],
        callees_out: 0,
        callers_in: 0,
    }
}

fn opts_at(size: u32) -> RenderOpts {
    RenderOpts::new(size, true)
}

/// The draft one subject weaves under one set of rules.
fn draft_for(subject: Subject, rules: Rules) -> Draft {
    draft_of(&features_for(subject), &opts_at(512), rules, Cloth::Figured).expect("a draft")
}

// ---------------------------------------------------------------------------
// Statistics — measured on the draft, never on the picture (§11.8.1 rule 6)
// ---------------------------------------------------------------------------

/// The binding matrix over pattern picks × non-selvedge ends.
fn binding(draft: &Draft) -> Vec<Vec<bool>> {
    let ends: Vec<usize> = (0..draft.warp.len())
        .filter(|&i| !draft.warp[i].selvedge)
        .collect();
    draft
        .weft
        .iter()
        .enumerate()
        .filter(|(_, pick)| matches!(pick.kind, PickKind::Pattern(_)))
        .map(|(j, _)| ends.iter().map(|&i| draft.over(i, j)).collect())
        .collect()
}

/// **The figure**: the fraction of interior binding cells whose four
/// neighbours agree. A block tie-up with pair threading lifts a whole block
/// over a whole treadled run, so a figure is solid areas.
fn solid_fraction(draft: &Draft) -> f64 {
    let grid = binding(draft);
    if grid.len() < 3 || grid[0].len() < 3 {
        return 0.0;
    }
    let mut solid = 0_u64;
    let mut cells = 0_u64;
    for row in 1..grid.len() - 1 {
        for column in 1..grid[row].len() - 1 {
            let here = grid[row][column];
            cells += 1;
            if grid[row][column - 1] == here
                && grid[row][column + 1] == here
                && grid[row - 1][column] == here
                && grid[row + 1][column] == here
            {
                solid += 1;
            }
        }
    }
    solid as f64 / cells.max(1) as f64
}

/// The area fraction of the *less common* binding state — the figure's
/// balance, and what the rise decides.
fn minority_fraction(draft: &Draft) -> f64 {
    let grid = binding(draft);
    let total: usize = grid.iter().map(Vec::len).sum();
    if total == 0 {
        return 0.0;
    }
    let over: usize = grid
        .iter()
        .map(|row| row.iter().filter(|&&value| value).count())
        .sum();
    let fraction = over as f64 / total as f64;
    fraction.min(1.0 - fraction)
}

/// Mean run of consecutive **pattern picks** an end stays bound the same way:
/// the warp float, which is what a twill diagonal is made of.
fn warp_float(draft: &Draft) -> f64 {
    let grid = binding(draft);
    if grid.is_empty() {
        return 0.0;
    }
    let columns = grid[0].len();
    let mut runs = 0_u64;
    for column in 0..columns {
        let mut previous = None;
        for row in &grid {
            if previous != Some(row[column]) {
                runs += 1;
            }
            previous = Some(row[column]);
        }
    }
    (grid.len() * columns) as f64 / runs.max(1) as f64
}

/// The largest ring distance between consecutive entries of a block sequence.
fn largest_jump(blocks: &[u8], shafts: u8) -> u8 {
    let ring = i32::from(shafts.max(1));
    let mut worst = 0_i32;
    for pair in blocks.windows(2) {
        let delta = (i32::from(pair[1]) - i32::from(pair[0]) + ring) % ring;
        worst = worst.max(delta.min(ring - delta));
    }
    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
    {
        worst as u8
    }
}

fn distinct(values: &[u8]) -> usize {
    let mut seen: Vec<u8> = Vec::new();
    for &value in values {
        if !seen.contains(&value) {
            seen.push(value);
        }
    }
    seen.len()
}

fn longest_run(values: &[u8]) -> usize {
    let mut best = 0;
    let mut run = 0;
    let mut previous = None;
    for &value in values {
        run = if previous == Some(value) { run + 1 } else { 1 };
        previous = Some(value);
        best = best.max(run);
    }
    best
}

/// The fraction of a sequence that is a period-2 alternation — `1,2,1,2`
/// reads 1.00.
fn two_cycle(values: &[u8]) -> f64 {
    if values.len() < 3 {
        return 0.0;
    }
    let hits = values
        .windows(3)
        .filter(|w| w[0] == w[2] && w[0] != w[1])
        .count();
    hits as f64 / (values.len() - 2) as f64
}

// ---------------------------------------------------------------------------
// §7.9's whole binding
// ---------------------------------------------------------------------------

/// > Warp end `i` is on top at pick `j` exactly when
/// > `tieup[threading[i]][treadling[j]]`. That is the whole binding.
///
/// Asserted end by end and pick by pick against the tie-up's own expression,
/// with the two structural exceptions [`Draft::over`] documents — the tabby's
/// plain weave and the warp-faced selvedge — asserted separately rather than
/// excused.
///
/// **The tie-up's expression is written out here rather than called**, which
/// is the difference between this test and the vacuous version of it: a first
/// draft asserted `over(i, j) == tieup.lift(threading[i], treadling[j])`,
/// which compares one function against the function it is written in terms of
/// and passes under *any* mutation of `lift` — measured, by flipping the sign
/// of the advance and watching it stay green.
///
/// Mutation: `Tieup::lift` reading `<=` instead of `<` fails on the first
/// pattern pick — *"end 27 pick 22: binding says true, §7.9 says false"* —
/// and flipping the sign of the advance term fails at *"end 15 pick 22"*.
/// Swapping `i` and `j` in `over` fails at end 0.
///
/// **And the A/B that shows the repair is a repair**, which is the only way to
/// demonstrate that a *fixed* vacuous test is fixed: with the sign of the
/// advance flipped, the shipped form above fails at "end 15 pick 22" and the
/// tautology form — `expected = draft.tieup.lift(end.shaft, treadle)`, one
/// line, the obvious way to write it — **passes**, because both sides of the
/// comparison are the mutated function. Same mutation, same subject, opposite
/// verdicts. That is what "the test does not read the mechanism it names"
/// looks like when it is caught.
#[test]
fn the_binding_is_the_tieup_of_the_threading_and_the_treadling() {
    let draft = draft_for(Subject::default(), Rules::SHIPPED);
    let (shafts, rise, advance) = (
        u32::from(draft.tieup.shafts),
        u32::from(draft.tieup.rise),
        u32::from(draft.tieup.advance),
    );
    let mut patterns = 0;
    let mut tabbies = 0;
    for (j, pick) in draft.weft.iter().enumerate() {
        for (i, end) in draft.warp.iter().enumerate() {
            let actual = draft.over(i, j);
            let expected = match pick.kind {
                PickKind::Pattern(_) if end.selvedge => true,
                // §7.9's whole binding, spelled out: `tieup[threading[i]][treadling[j]]`
                // over the twill family `((s + advance·t) mod shafts) < rise`.
                PickKind::Pattern(treadle) => {
                    (u32::from(end.shaft) + advance * u32::from(treadle)) % shafts < rise
                }
                PickKind::Tabby(phase) => (end.shaft % 2 == 0) == phase,
            };
            assert_eq!(
                actual, expected,
                "end {i} pick {j}: binding says {actual}, §7.9 says {expected}"
            );
        }
        match pick.kind {
            PickKind::Pattern(_) => patterns += 1,
            PickKind::Tabby(_) => tabbies += 1,
        }
    }
    assert!(patterns > 100, "{patterns} pattern picks");
    assert!(
        tabbies > patterns,
        "overshot binds every pattern pick with a tabby and heads the cloth: \
         {tabbies} tabby against {patterns} pattern"
    );
    // Out of range is `false`, not a panic: the shader samples one pick past
    // the last on every column.
    assert!(!draft.over(draft.warp.len(), 0));
    assert!(!draft.over(0, draft.weft.len()));
}

/// **Overshot**: every pattern pick is bound by a plain-weave tabby pick in
/// the undyed ground yarn, and consecutive tabby picks alternate phase (§7.9).
///
/// Mutation: dropping the tabby emit from the pick loop fails with *"pattern
/// pick 22 is not preceded by a tabby"*. Toggling the phase twice per pair —
/// which is what the first version of the ground branch did to the figured
/// one — fails with *"tabby picks 23 and 25 share phase true"*.
#[test]
fn every_pattern_pick_is_bound_by_an_alternating_tabby() {
    let draft = draft_for(Subject::default(), Rules::SHIPPED);
    let mut previous_tabby: Option<bool> = None;
    for (index, pick) in draft.weft.iter().enumerate() {
        match pick.kind {
            PickKind::Tabby(phase) => {
                if let Some(before) = previous_tabby {
                    assert_ne!(
                        before,
                        phase,
                        "tabby picks {} and {index} share phase {phase}",
                        index - 1
                    );
                }
                previous_tabby = Some(phase);
            }
            PickKind::Pattern(_) => {
                assert!(
                    index > 0 && matches!(draft.weft[index - 1].kind, PickKind::Tabby(_)),
                    "pattern pick {index} is not preceded by a tabby"
                );
                // The pattern pick does not disturb the tabby's alternation.
            }
        }
    }
}

// ---------------------------------------------------------------------------
// §7.9's three normative numbers
// ---------------------------------------------------------------------------

/// **`rise = shafts / 2`** is normative, and this is the arithmetic that makes
/// it so — which is *not* the arithmetic §7.9 gives.
///
/// §7.9: "a rise of 3 on 8 shafts splits every threading pair across the
/// lifted/dropped boundary and the cloth becomes an even tweed with no figure
/// at all". The first clause is false at every rise, and this test measures
/// why: with pair threading `(b, b+1)` and a contiguous lifted window of
/// length `rise`, a pair is split exactly when `b` maps to `rise − 1` or to
/// `shafts − 1`, so **two of `shafts` pair positions are split at every rise
/// from 1 to `shafts − 1`**. What the rise actually decides is the *balance*:
/// `rise − 1` pair positions lift as a unit and `shafts − rise − 1` drop as a
/// unit, and `rise = shafts/2` is the unique choice that maximises the smaller
/// of the two. At rise 1 or `shafts − 1` the smaller is **zero** — no pair
/// ever lifts as a unit, no pattern float exists, and *that* is the even
/// tweed.
///
/// The rendered half is in
/// `an_unbalanced_rise_thins_the_figure_it_does_not_erase_it`.
///
/// Mutation: `RiseRule::Balanced` returning `shafts / 2 + 1` fails the last
/// block of this test — *"the shipped rule must choose the balance: 3 of 4"* —
/// which is the assertion that ties the arithmetic above to the rule the plate
/// actually ships. (Without it the arithmetic is true of tie-ups in general
/// and says nothing about this plate; that was the first version, and it
/// stayed green under the mutation.)
#[test]
fn the_rise_is_what_balances_the_block_and_half_the_shafts_is_the_balance() {
    for shafts in [4_u8, 6, 8] {
        let mut best = (0_u8, 0_usize);
        for rise in 1..shafts {
            let tieup = Tieup {
                shafts,
                rise,
                advance: 1,
            };
            let (lifted, dropped, split) = pair_states(tieup);
            assert_eq!(
                split, 2,
                "{shafts} shafts, rise {rise}: {split} split pairs, not 2 — \
                 §7.9's 'splits every threading pair' is false at every rise"
            );
            assert_eq!(lifted, usize::from(rise) - 1);
            assert_eq!(dropped, usize::from(shafts - rise) - 1);
            if lifted.min(dropped) > best.1 {
                best = (rise, lifted.min(dropped));
            }
        }
        let balanced = Tieup {
            shafts,
            rise: shafts / 2,
            advance: 1,
        };
        let (lifted, dropped, _) = pair_states(balanced);
        assert_eq!(
            best.0,
            shafts / 2,
            "{shafts} shafts: rise {} gives ({lifted}, {dropped}) lifted/dropped pairs, \
             but rise {} gives the balance",
            best.0,
            shafts / 2
        );
        // …and the two extremes have no pattern float at all, which is the
        // failure §7.9 describes.
        for rise in [1, shafts - 1] {
            let (lifted, dropped, _) = pair_states(Tieup {
                shafts,
                rise,
                advance: 1,
            });
            assert_eq!(
                lifted.min(dropped),
                0,
                "{shafts} shafts, rise {rise}: ({lifted}, {dropped})"
            );
        }
        // **And the shipped rule is the one that chooses it.** Everything
        // above is arithmetic about tie-ups; this is the line that makes it a
        // statement about this plate.
        let loud = match shafts {
            4 => 2,
            6 => 4,
            _ => 8,
        };
        let features = features_for(Subject {
            loud_classes: loud,
            ..Subject::default()
        });
        let shipped = super::draft::tieup_for(&features, Rules::SHIPPED);
        assert_eq!(shipped.shafts, shafts);
        assert_eq!(
            shipped.rise,
            shafts / 2,
            "the shipped rule must choose the balance: {} of {shafts}",
            shipped.rise
        );
    }
}

/// `(pairs lifted as a unit, dropped as a unit, split)` over the `shafts`
/// positions a threading pair `(b, b+1)` can sit at, for one treadle.
fn pair_states(tieup: Tieup) -> (usize, usize, usize) {
    let shafts = tieup.shafts;
    let mut lifted = 0;
    let mut dropped = 0;
    let mut split = 0;
    for base in 0..shafts {
        let a = tieup.lift(base, 0);
        let b = tieup.lift((base + 1) % shafts, 0);
        match (a, b) {
            (true, true) => lifted += 1,
            (false, false) => dropped += 1,
            _ => split += 1,
        }
    }
    (lifted, dropped, split)
}

/// §7.9's first named failure, **re-measured at the shipped constants**
/// (§11.8.1 rule 4's tell), and it does not happen.
///
/// "The cloth becomes an even tweed with no figure at all" is not what a rise
/// of 3 on 8 shafts produces here. Measured on the synthetic subject, one rule
/// changed and nothing else:
///
/// | rise on 8 shafts | minority area, synthetic | minority area, `/usr/bin/ls` |
/// |---|---|---|
/// | **4 (shipped)** | **0.4689** | **0.451** |
/// | 3 (§7.9's example) | 0.3675 (−21.6%) | 0.332 (−26.4%) |
/// | 1 | 0.0963 (−79.5%) | 0.115 (−74.5%) |
///
/// The figure is *thinner*, not absent: a fifth to a quarter of the minority
/// area goes, and the cloth still reads as a coverlet. At rise 1 it is gone on
/// both — a tenth of the cloth, which is the border and the two split pair
/// positions — and *that* is the even tweed. So the control this plate ships
/// for the rise is `RiseRule::Fixed(1)`, and `Fixed(3)` is kept beside it as
/// the measurement that says §7.9's own example is not one.
///
/// **Both columns are re-measured rather than remembered**, because this table
/// is the evidence for a design sentence being wrong and a stale citation is
/// the failure one grade below a stale claim: the synthetic row is printed by
/// this test on every run (`cargo test -p exeviz-render --lib
/// an_unbalanced -- --nocapture`) and the `ls` row is the `mnrty` column of
/// `examples/loom_sweep`. §7.9 now carries the corrected mechanism, so this is
/// the test behind a design edit rather than a note against one.
///
/// Mutation: `RiseRule::Balanced` returning `shafts / 4` makes the "shipped"
/// tie-up the rise-2 one and fails this test's own precondition, *"assertion
/// `left == right` failed: left 2, right 4"* — the shipped rise **is** half
/// the shafts, asserted here before anything is measured.
#[test]
fn an_unbalanced_rise_thins_the_figure_it_does_not_erase_it() {
    let subject = Subject::default();
    let shipped = draft_for(subject, Rules::SHIPPED);
    let three = draft_for(subject, Rules::UNBALANCED_RISE);
    let one = draft_for(
        subject,
        Rules {
            rise: RiseRule::Fixed(1),
            ..Rules::SHIPPED
        },
    );
    assert_eq!(shipped.tieup.shafts, 8);
    assert_eq!(shipped.tieup.rise, 4);

    let (balanced, thin, gone) = (
        minority_fraction(&shipped),
        minority_fraction(&three),
        minority_fraction(&one),
    );
    // Printed, not remembered: this table is the evidence for a design
    // sentence being wrong, so it is re-measured on every run and the doc
    // comment above is re-cut from this line rather than from memory
    // (§11.8.1 rule 1 — "record the failing numbers where the next reader
    // will see them").
    eprintln!(
        "rise: minority {balanced:.4} at 4, {thin:.4} at 3 ({:+.1}%), {gone:.4} at 1 ({:+.1}%)",
        100.0 * (thin - balanced) / balanced,
        100.0 * (gone - balanced) / balanced,
    );
    assert!(
        balanced > 0.40,
        "the shipped rise must be the balanced one: {balanced:.3}"
    );
    assert!(
        thin > 0.25 && thin < balanced,
        "§7.9 says rise 3 is 'an even tweed with no figure at all'; measured it is a \
         thinner figure: {thin:.3} against {balanced:.3}"
    );
    assert!(
        gone < 0.20,
        "rise 1 is the real erasure: {gone:.3} against {balanced:.3}"
    );
    // …and at rise 1 the cloth is one state almost everywhere, which is what
    // "no figure" means as a picture: the solid fraction goes *up* while the
    // figure disappears, so a coherence statistic alone cannot see it and the
    // balance is the one that can.
    assert!(
        solid_fraction(&one) > solid_fraction(&shipped),
        "rise 1: solid {:.3} against {:.3}",
        solid_fraction(&one),
        solid_fraction(&shipped)
    );
}

/// **advance = ±1, and coprime with the shaft count** (§7.9), in both of its
/// clauses.
///
/// The coprimality clause is exact arithmetic: an advance sharing a factor `g`
/// with the shaft count gives `shafts / g` distinct treadles, so §7.9's
/// "advance of 3 on 6 shafts makes treadles `t` and `t+2` lift identically, so
/// two thirds of the loom does nothing" is **2 distinct treadles of 6**,
/// measured here rather than quoted.
///
/// The ±1 clause is a separate statement and needs a separate measurement,
/// because 3 *is* coprime with 8: only ±1 moves the binding by the same amount
/// for a warp step as for a weft step, which is the condition for a diagonal.
/// Measured on the synthetic subject at 8 shafts, one rule changed: the solid
/// fraction falls from **0.594** to **0.281** and the warp float from
/// **11.03** to **3.93** at advance 3 — the diagonal is gone and what is left
/// is a scatter.
///
/// Mutation: `AdvanceRule::Twill` returning `2` instead of `1` fails with
/// *"an unbranchy subject is a Z-twill: left 2, right 1"*, and the figure it
/// produces is the `advance-2` row of `examples/loom_sweep` — solid 0.413
/// against 0.587 on `/usr/bin/ls`.
#[test]
fn the_advance_is_one_and_coprime_and_both_halves_are_load_bearing() {
    // Coprimality, exactly.
    for shafts in [4_u8, 6, 8] {
        for advance in 1..shafts {
            let tieup = Tieup {
                shafts,
                rise: shafts / 2,
                advance,
            };
            let expected = usize::from(shafts / gcd_of(shafts, advance));
            assert_eq!(
                tieup.distinct_treadles(),
                expected,
                "{shafts} shafts, advance {advance}: {} distinct treadles",
                tieup.distinct_treadles()
            );
            assert_eq!(tieup.advance_is_coprime(), gcd_of(shafts, advance) == 1);
        }
    }
    // §7.9's own example: two thirds of a six-shaft loom doing nothing.
    let broken = Tieup {
        shafts: 6,
        rise: 3,
        advance: 3,
    };
    assert_eq!(broken.distinct_treadles(), 2);
    assert!(!broken.advance_is_coprime());

    // …and the ±1 clause, which coprimality does not cover.
    let subject = Subject::default();
    let shipped = draft_for(subject, Rules::SHIPPED);
    let three = draft_for(subject, Rules::SHARED_FACTOR_ADVANCE);
    assert_eq!(
        shipped.tieup.advance, 1,
        "an unbranchy subject is a Z-twill"
    );
    assert_eq!(three.tieup.advance, 3);
    assert!(three.tieup.advance_is_coprime(), "3 and 8 are coprime");
    let (good, bad) = (warp_float(&shipped), warp_float(&three));
    assert!(
        good > 2.0 * bad,
        "only ±1 makes a diagonal: warp float {good:.2} at advance 1 against {bad:.2} at 3"
    );
    assert!(solid_fraction(&shipped) > solid_fraction(&three) + 0.20);
}

fn gcd_of(a: u8, b: u8) -> u8 {
    let (mut x, mut y) = (a, b);
    while y != 0 {
        let t = y;
        y = x % y;
        x = t;
    }
    x
}

/// **Block sequences step toward their data targets one shaft at a time**
/// (§7.9), on both axes.
///
/// The measurement is on the *block* sequence and not on the threading,
/// because the threading carries the motif's own offsets on top: a jump
/// measured there is a goose eye, not a broken rule.
///
/// Mutation: shipping `Rules::step_blocks = false` — which is
/// [`Rules::JUMPING_BLOCKS`], the control this test drives — raises the warp's
/// largest jump from 1 to 4 and drops the solid fraction from **0.494** to
/// **0.369**. The failure it produces is *"the warp's blocks must step: [2, 2,
/// 2, 2, 2, 3, 1, 4, 0, 0, 4, 4, …] left: 4 right: 1"*. That is §7.9's tartan,
/// and the render of it is in `examples/loom_sweep`.
#[test]
fn block_sequences_step_one_shaft_at_a_time() {
    let subject = Subject::default();
    let stepped = draft_for(subject, Rules::SHIPPED);
    let jumping = draft_for(subject, Rules::JUMPING_BLOCKS);

    assert_eq!(
        largest_jump(&stepped.zone_blocks, stepped.tieup.shafts),
        1,
        "the warp's blocks must step: {:?}",
        &stepped.zone_blocks[..stepped.zone_blocks.len().min(24)]
    );
    assert_eq!(
        largest_jump(&stepped.group_blocks, stepped.tieup.shafts),
        1,
        "the weft's blocks must step too: {:?}",
        &stepped.group_blocks[..stepped.group_blocks.len().min(24)]
    );
    assert!(
        largest_jump(&jumping.zone_blocks, jumping.tieup.shafts) > 1,
        "the control must actually jump"
    );
    assert!(
        solid_fraction(&stepped) > solid_fraction(&jumping) + 0.10,
        "staircases are diamonds and jumps are tartan: {:.3} against {:.3}",
        solid_fraction(&stepped),
        solid_fraction(&jumping)
    );
    // The sequence still goes where the data sends it: stepping delays the
    // arrival, it does not choose the destination.
    assert!(
        distinct(&stepped.zone_blocks) >= 6,
        "{} distinct blocks",
        distinct(&stepped.zone_blocks)
    );
}

/// **The trap**: repairing short runs by merging them into longer neighbours
/// is a fixpoint, and it collapsed the entire warp to one block (§7.9).
///
/// Both halves are measured: the transform itself, on a hand-built sequence
/// where the collapse is visible in six values, and the whole plate under
/// [`Rules::MERGED_RUNS`], where the warp goes from 7 blocks to **1** and its
/// longest run from 3 zones to all 51.
///
/// Mutation: `zone_means` replaced by the repair — i.e. shipping
/// `Rules::MERGED_RUNS` — fails the last assertion with *"the shipped draft
/// uses 1 blocks with a longest run of 50"*. The repair's own fixpoint is
/// asserted directly, so the collapse is a property of the transform and not
/// of one subject.
#[test]
fn merging_short_runs_is_a_fixpoint_that_eats_the_whole_warp() {
    // Runs of 2–6, which is what the entropy curve gives: every one of them
    // is shorter than the minimum, and each merge makes the next one easier.
    let blocks: Vec<u8> = vec![0, 0, 1, 1, 1, 2, 2, 3, 3, 3, 3, 4, 4, 5, 5, 5];
    let repaired = repair_short_runs(&blocks, 6);
    assert_eq!(
        distinct(&repaired),
        1,
        "the fixpoint leaves one block: {repaired:?}"
    );
    assert_eq!(longest_run(&repaired), blocks.len());
    // Quantizing the decision cannot do that: zone means hold a value for a
    // fixed width and never look at their neighbours.
    assert!(distinct(&blocks) > 1);

    let subject = Subject::default();
    let shipped = draft_for(subject, Rules::SHIPPED);
    let merged = draft_for(subject, Rules::MERGED_RUNS);
    assert_eq!(
        distinct(&merged.zone_blocks),
        1,
        "the plate-level collapse: {} blocks",
        distinct(&merged.zone_blocks)
    );
    assert!(
        distinct(&shipped.zone_blocks) > 4 && longest_run(&shipped.zone_blocks) < 12,
        "the shipped draft uses {} blocks with a longest run of {}",
        distinct(&shipped.zone_blocks),
        longest_run(&shipped.zone_blocks)
    );
}

// ---------------------------------------------------------------------------
// §7.9's two load-bearing rows
// ---------------------------------------------------------------------------

/// **The treadling block is a log-ratio, not an argmax** (§7.9).
///
/// The synthetic subject is built the way x86 is: every function carries 200
/// extra `Mov` and a different class over-represented on top, so the *most
/// common* class in every group is `Mov` and carries no information. Measured,
/// one rule changed and nothing else: the shipped log-ratio uses **8** distinct
/// treadles with a period-2 fraction of **0.29**, and the argmax uses **2**
/// with a period-2 fraction of **1.00** — `1,2,1,2` for the entire cloth,
/// which is what §7.9 records the first version doing.
///
/// Mutation: `TreadleRule::LogRatio` scoring `observed` instead of
/// `log2(observed/expected)·√observed` *is* the argmax, and fails the first
/// assertion with *"the shipped treadling uses 2 treadles at a 1.00 period-2
/// fraction"*.
#[test]
fn the_treadling_block_is_a_log_ratio_and_an_argmax_treadles_one_two_one_two() {
    let subject = Subject::default();
    let shipped = draft_for(subject, Rules::SHIPPED);
    let argmax = draft_for(subject, Rules::ARGMAX_TREADLING);

    let treadles = distinct(&shipped.group_treadles);
    let cycle = two_cycle(&shipped.group_treadles);
    assert!(
        treadles >= 6 && cycle < 0.6,
        "the shipped treadling uses {treadles} treadles at a {cycle:.2} period-2 fraction"
    );
    assert_eq!(
        distinct(&argmax.group_treadles),
        2,
        "the argmax must collapse to two: {:?}",
        &argmax.group_treadles[..argmax.group_treadles.len().min(16)]
    );
    assert!(
        (two_cycle(&argmax.group_treadles) - 1.0).abs() < 1e-12,
        "…and alternate between them: {:.2}",
        two_cycle(&argmax.group_treadles)
    );
    // The blocks the two rules choose differ before the motif walk, so this is
    // the treadling rule and not the motif.
    assert_eq!(distinct(&argmax.group_blocks), 1);
    assert!(distinct(&shipped.group_blocks) > 3);
}

/// **Entropy is quantile-ranked, not thresholded** (§7.9), because fixed
/// thresholds put a whole binary in one band whenever its distribution sits
/// inside one.
///
/// The subject here is the case: an entropy curve wandering over 0.25 bits
/// around 5, which is what a `.text` section looks like. Measured, one rule
/// changed: the quantile rule uses **8** threading blocks and the threshold
/// rule uses **1**.
///
/// Mutation: `EntropyRule::Quantile` calling `threshold_levels` fails with
/// *"the shipped rule banded a narrow curve into 1 blocks"*. The transform is
/// asserted directly as well, so the property belongs to the function and not
/// to this subject.
#[test]
fn entropy_is_quantile_ranked_because_a_narrow_curve_has_no_thresholds_in_it() {
    let narrow: Vec<f64> = (0..64).map(|i| 0.520 + f64::from(i % 8) * 0.001).collect();
    assert_eq!(
        distinct(&threshold_levels(&narrow, 8)),
        1,
        "a fixed ladder cannot band a narrow curve"
    );
    assert_eq!(
        distinct(&quantile_levels(&narrow, 8)),
        8,
        "…and a quantile ladder must use every band"
    );

    let subject = Subject {
        entropy_spread: 128, // 0.25 bits, end to end
        structural: false,   // …so the entropy rule owns every zone
        ..Subject::default()
    };
    let shipped = draft_for(subject, Rules::SHIPPED);
    let thresholded = draft_for(subject, Rules::THRESHOLD_ENTROPY);
    let banded = distinct(&shipped.zone_blocks);
    assert!(
        banded >= 6,
        "the shipped rule banded a narrow curve into {banded} blocks"
    );
    assert!(
        distinct(&thresholded.zone_blocks) < banded / 2,
        "the control must actually collapse: {} against {banded}",
        distinct(&thresholded.zone_blocks)
    );
}

// ---------------------------------------------------------------------------
// The rest of §7.9's table
// ---------------------------------------------------------------------------

/// The sett is log-scaled in the class-map grist, inside §12.3's range, and
/// **the 330-end ceiling is a cap that can bind** (§11.8.1 rule 3's pair).
///
/// Mutation: dropping the `libm::log2` for a linear ratio collapses the whole
/// range onto its floor — *"210 219 219"*, the coarse/measured/fine triple
/// this test prints — because a linear map of a 1..65,536-byte grist is zero
/// everywhere a real binary lives.
#[test]
fn the_sett_is_log_scaled_in_the_grist_and_its_ceiling_is_a_cap() {
    let features = features_for(Subject::default());
    let (ends, capped) = sett_for(&features, 900);
    assert!(
        ends > MIN_ENDS && ends < MAX_ENDS,
        "a 65,536-byte file in 900 runs must not weave the coarsest cloth: {ends}"
    );
    assert!(!capped);
    // Finer grist, more ends — monotone, and clamped at both ends.
    let (coarse, _) = sett_for(&features, 1);
    let (fine, fine_capped) = sett_for(&features, 40_000);
    assert!(coarse < ends && ends < fine, "{coarse} {ends} {fine}");
    assert_eq!(coarse, MIN_ENDS);
    assert_eq!(fine, MAX_ENDS);
    assert!(fine_capped, "the 330-end ceiling bound and must say so");
    // …and the *flag* travels with it. What the flag is worth on the reporting
    // channel is a different question and a different test, below: this one
    // stops at `sett_for`, which is the mechanism it is named for.
    let draft =
        draft_of(&features, &opts_at(512), Rules::SHIPPED, Cloth::Figured).expect("a draft");
    assert!(!draft.bound.ends);
    assert!(draft.warp.len() >= MIN_ENDS && draft.warp.len() <= MAX_ENDS);
}

/// §12.3's **330 ends**, in both directions (§11.8.1 rule 3's pair): a subject
/// whose grist would set more ends reports `loom_ends` **under that name**,
/// and one that would not is missing the key entirely.
///
/// **This test exists because review found the pair half-built.** Every
/// assertion in the tree was the *silent* half — no fixture binds this cap, so
/// no golden can carry it either — and the two mutations that matter both
/// passed the whole workspace: `bound.ends = false` (1,061 passed) and
/// `record_if(bound.ends, CAP_PICKS)` (1,061 passed). A cap that could be
/// reported under the wrong name, or never reported, with nothing noticing, is
/// the vacuous channel rule 3 is about — from the other side of it.
///
/// The binding subject is a class map of three-byte runs, which is a grist of
/// 3 bytes against the ~73 a real binary gives: `sett_for` asks for 343 ends
/// and 330 is what it gets.
///
/// Mutations, all three re-run after this test landed and all three now red
/// (they are the three the whole workspace passed before it):
///
/// * `bound.ends = false` — *"a 3-byte grist must bind the sett: 330 ends,
///   caps []"*;
/// * `record_if(bound.ends, CAP_PICKS)`, the right condition under the wrong
///   name — *"a 3-byte grist must bind the sett: 330 ends, caps
///   [\"loom_picks\"]"*;
/// * `record_if(true, CAP_ENDS)`, the always-reporting channel — fails the
///   silent half here and in the pick cap's own pair test, whose message
///   comes first: *"a 400-function subject reported [\"loom_ends\"]"*.
#[test]
fn the_sett_ceiling_is_a_cap_that_reports_when_it_binds_and_not_when_it_does_not() {
    // The loud half: a grist fine enough that 330 is a refusal and not a
    // reading.
    let fine = features_for(Subject {
        runs: 20_000,
        ..Subject::default()
    });
    let census = describe(&fine, &opts_at(512), Rules::SHIPPED).expect("a census");
    assert!(
        census.ends_capped && census.caps().names() == [CAP_ENDS],
        "a 3-byte grist must bind the sett: {} ends, caps {:?}",
        census.ends,
        census.caps().names()
    );
    assert_eq!(census.caps().names(), [CAP_ENDS]);
    assert_eq!(
        census.ends, MAX_ENDS,
        "the capped cloth is exactly the ceiling"
    );
    // …and it arrives on the channel §7.4.4 writes the PNG key from, not only
    // on the census: `Plate::render`'s own `CapReport`.
    let rendered = Loom.render(&fine, &opts_at(512)).expect("a render");
    assert_eq!(
        rendered.caps.names(),
        [CAP_ENDS],
        "the render's own report is what `exeviz:caps` is written from"
    );

    // The silent half: an ordinary grist reports nothing at all.
    let ordinary = features_for(Subject::default());
    let census = describe(&ordinary, &opts_at(512), Rules::SHIPPED).expect("a census");
    assert!(
        !census.ends_capped && census.caps().is_empty(),
        "a 73-byte grist reported {:?} at {} ends",
        census.caps().names(),
        census.ends
    );
    let rendered = Loom.render(&ordinary, &opts_at(512)).expect("a render");
    assert!(rendered.caps.is_empty(), "{:?}", rendered.caps.names());

    // The two caps are distinct names on distinct conditions: a subject that
    // binds the sett does not thereby bind the weft.
    assert!(!census.picks_capped);
    assert_eq!(CAP_ENDS, "loom_ends");
    assert_ne!(CAP_ENDS, CAP_PICKS);
}

/// **§7.9's sparse rule**: "sett and pick counts are set by the cloth, not by
/// the function count".
///
/// Four functions and four hundred weave the same number of ends and — at the
/// same code volume — the same number of picks; what changes is how many
/// functions share a pick. The prototype had no such floor and gave a
/// four-function binary twenty pattern picks over the whole height, a weft
/// eleven pixels thick at 512².
///
/// Mutation: `MIN_HALF_PICKS` at 0 — the prototype's behaviour — fails with
/// *"§7.9's cloth floor: left 0, right 120"*, and then, once that literal is
/// in place, with *"a 4-function subject wove 4 pattern picks"*.
#[test]
fn the_pick_count_is_the_cloths_and_not_the_function_counts() {
    let dense = draft_for(Subject::default(), Rules::SHIPPED);
    let sparse = draft_for(Subject::sparse(), Rules::SHIPPED);
    // The literal rather than `MIN_HALF_PICKS`: an assertion written against
    // the constant it defends passes when the constant is mutated to zero,
    // which is exactly the prototype behaviour this test exists to forbid
    // (measured — the first version of this line stayed green at
    // `MIN_HALF_PICKS = 0`).
    assert_eq!(2 * MIN_HALF_PICKS, 120, "§7.9's cloth floor");
    assert!(
        sparse.pattern_picks() >= 120,
        "a 4-function subject wove {} pattern picks",
        sparse.pattern_picks()
    );
    assert!(
        sparse.warp.len() > MIN_ENDS,
        "…and its sett is the cloth's: {} ends",
        sparse.warp.len()
    );
    // The dense subject has more *code*, so it earns a finer weft — that is
    // the volume speaking, not the function count.
    assert!(dense.pattern_picks() >= sparse.pattern_picks());
    // Every group of the sparse cloth is treadled for many picks rather than
    // one, which is what fills it.
    assert!(sparse.group_treadles.len() <= 12);
}

/// §12.3's **510 picks**, in both directions (§11.8.1 rule 3's pair): a subject
/// that asks for more reports the cap, and one that does not is missing the
/// key entirely.
///
/// The arithmetic is asserted rather than restated: the budget is the largest
/// forward pattern-pick count whose mirrored cloth, its tabby and its two
/// headings still fit under 510, and the next one over does not.
///
/// Mutation: `bound.picks` hard-wired to `true` — the always-reporting channel
/// §11.8.1 rule 3 calls vacuous — fails the silent half with *"a 400-function
/// subject reported [\"loom_picks\"]"*. Hard-wired to `false` fails the loud
/// half.
#[test]
fn the_pick_ceiling_is_a_cap_that_reports_when_it_binds_and_not_when_it_does_not() {
    let budget = super::draft::max_half_picks();
    assert!(
        weft_entries(budget) <= MAX_PICKS,
        "{}",
        weft_entries(budget)
    );
    assert!(
        weft_entries(budget + 1) > MAX_PICKS,
        "the budget must be the largest that fits: {} at {}",
        weft_entries(budget + 1),
        budget + 1
    );

    let quiet = features_for(Subject::default());
    let census = describe(&quiet, &opts_at(512), Rules::SHIPPED).expect("a census");
    assert!(
        !census.picks_capped && census.caps().is_empty(),
        "a 400-function subject reported {:?}",
        census.caps().names()
    );
    assert!(census.picks <= MAX_PICKS);

    // A binary with two orders of magnitude more code asks for more picks than
    // 510 allows.
    let loud = features_for(Subject {
        functions: 2_000,
        instr: 4_000,
        ..Subject::default()
    });
    let census = describe(&loud, &opts_at(512), Rules::SHIPPED).expect("a census");
    assert!(census.picks_capped, "{} picks", census.picks);
    assert_eq!(census.caps().names(), [CAP_PICKS]);
    assert_eq!(
        census.picks, MAX_PICKS,
        "the capped cloth is exactly the ceiling"
    );
}

/// A cap that cannot depend on the canvas needs no `CAP_SIZE_WITNESSES` row,
/// and this is the half that says so (§12.3).
///
/// Mutation: making the pick target scale with `opts.size` fails with
/// *"512² reported [] and 2048² reported [\"loom_picks\"]"*.
#[test]
fn the_cap_report_does_not_depend_on_the_canvas_size() {
    for subject in [
        Subject::default(),
        Subject::sparse(),
        Subject {
            functions: 2_000,
            instr: 4_000,
            ..Subject::default()
        },
    ] {
        let features = features_for(subject);
        let small = describe(&features, &opts_at(512), Rules::SHIPPED).expect("a census");
        let large = describe(&features, &opts_at(2048), Rules::SHIPPED).expect("a census");
        assert_eq!(
            small.caps(),
            large.caps(),
            "512² reported {:?} and 2048² reported {:?}",
            small.caps().names(),
            large.caps().names()
        );
        assert_eq!(small.ends, large.ends);
        assert_eq!(small.picks, large.picks);
        assert_eq!(small.tieup, large.tieup);
    }
}

/// §12.3's third row entry — "DFS bounded by the function count" — **cannot
/// bind, and this is the proof rather than a report** (§11.8.1 rule 3).
///
/// Every function is emitted exactly once, in depth-first order from the entry
/// point, and the functions the entry cannot reach are woven afterwards. So
/// the walk's length *is* the function count on every input: it can neither
/// discard a function nor revisit one, and a channel that reported it would
/// fire on every render.
///
/// Mutation: removing the `visited` check on pop makes the walk longer than
/// the function count on the **cross-edged** subject — a node two callers both
/// pushed is emitted twice — and fails with *"the walk emitted 792 of 400
/// functions"*. On a tree it cannot: `Subject::cross` exists because the first
/// version of this test built one, and the mutation stayed green.
#[test]
fn the_walk_is_bounded_by_the_function_count() {
    for subject in [
        Subject::default(),
        Subject::sparse(),
        Subject {
            fanout: 1,
            ..Subject::default()
        },
        Subject {
            cross: false,
            ..Subject::default()
        },
    ] {
        let features = features_for(subject);
        let order = call_order(&features);
        assert_eq!(
            order.len(),
            features.code.functions.len(),
            "the walk emitted {} of {} functions",
            order.len(),
            features.code.functions.len()
        );
        let mut seen = vec![false; features.code.functions.len()];
        for &(index, _) in &order {
            assert!(!seen[index as usize], "function {index} woven twice");
            seen[index as usize] = true;
        }
        assert!(seen.iter().all(|&hit| hit), "a function was never woven");
        // The entry point is the first pick.
        assert_eq!(order[0].0, 0, "the shuttle starts at the entry point");
        assert_eq!(order[0].1, 0, "…at depth zero");
    }
    // An empty code tier is not an error, and weaves no pattern pick.
    let empty = features_for(Subject {
        functions: 0,
        ..Subject::default()
    });
    assert!(call_order(&empty).is_empty());
}

/// §7.9's `shaft count` row: 4, 6 or 8 by how many opcode classes carry ≥ 2.5%
/// of the total, and the `twill direction` row: ±1 by the branch + jump
/// fraction.
///
/// Mutation: the 2.5% test written as `count * 40 > sum` (strict) fails the
/// **boundary** case below — *"a class at exactly 2.5% counts: 4 shafts"* —
/// and nothing else, which is why the boundary case is here: with the loud
/// classes an order of magnitude over the threshold, strict and non-strict
/// agree on every one of them and the mutation stayed green. Reversing the
/// twill test fails with *"a branchy subject must lean the other way: 1"*,
/// and the strict form fails with *"a class at exactly 2.5% counts: 6
/// shafts"*.
#[test]
fn the_shafts_count_the_loud_classes_and_the_twill_leans_by_the_branches() {
    for (loud, shafts) in [(2_usize, 4_u8), (3, 4), (4, 6), (5, 6), (6, 8), (16, 8)] {
        let features = features_for(Subject {
            loud_classes: loud,
            ..Subject::default()
        });
        let tieup = super::draft::tieup_for(&features, Rules::SHIPPED);
        assert_eq!(
            tieup.shafts, shafts,
            "{loud} loud classes must give {shafts} shafts, got {}",
            tieup.shafts
        );
        assert_eq!(tieup.rise, shafts / 2, "the rise follows the shafts");
        assert!(tieup.advance_is_coprime());
    }
    // The boundary: §7.9 says "≥ 2.5%", so a class carrying exactly a fortieth
    // of the total earns its shaft — and this case is built so that the one
    // class *at* the threshold is the sixth, which is the one that takes the
    // loom from six shafts to eight. Five classes at 7,800 and one at 1,000 of
    // a 40,000 total is that case exactly.
    let mut totals = [0_u64; 16];
    for (index, total) in totals.iter_mut().enumerate() {
        *total = match index {
            0..=4 => 7_800,
            5 => 1_000,
            _ => 0,
        };
    }
    let mut boundary = features_for(Subject::default());
    boundary.code.opclass_totals = totals;
    let at_threshold = super::draft::tieup_for(&boundary, Rules::SHIPPED);
    assert_eq!(totals.iter().sum::<u64>(), 40_000);
    assert_eq!(
        at_threshold.shafts, 8,
        "a class at exactly 2.5% counts: {} shafts",
        at_threshold.shafts
    );

    let calm = features_for(Subject::default());
    let branchy = features_for(Subject {
        branchy: true,
        ..Subject::default()
    });
    let z = super::draft::tieup_for(&calm, Rules::SHIPPED);
    let s = super::draft::tieup_for(&branchy, Rules::SHIPPED);
    assert_eq!(z.advance, 1, "a calm subject is a Z-twill");
    assert_eq!(
        s.advance,
        s.shafts - 1,
        "a branchy subject must lean the other way: {}",
        s.advance
    );
    assert!(s.advance_is_coprime(), "±1 is coprime with anything");
}

/// §7.9's `weaving faults` row: one misthreaded heddle per analysis warning,
/// capped, never on the selvedge, and **none at all on a clean binary**.
///
/// Mutation: dropping the `warnings.len().min(MAX_FAULTS)` cap lets a
/// pathological sidecar misthread the whole warp. The clean half is the one
/// that matters most — a fault channel that always fires says nothing — and a
/// stray `+ 1` on the loop bound produces exactly *"a clean binary carries 1
/// faults: left 1, right 0"*.
#[test]
fn a_misthreaded_heddle_per_warning_and_none_without_one() {
    let clean = draft_for(Subject::default(), Rules::SHIPPED);
    assert_eq!(
        clean.faults, 0,
        "a clean binary carries {} faults",
        clean.faults
    );

    for warnings in [1_usize, 2, 20] {
        let draft = draft_for(
            Subject {
                warnings,
                ..Subject::default()
            },
            Rules::SHIPPED,
        );
        assert_eq!(
            draft.faults,
            warnings.min(super::draft::MAX_FAULTS),
            "{warnings} warnings"
        );
        // The threading is otherwise the clean one: a fault is a *local*
        // defect, not a different draft.
        let differences = clean
            .threading()
            .iter()
            .zip(draft.threading())
            .filter(|(a, b)| **a != *b)
            .count();
        assert!(
            differences <= 2 * draft.faults,
            "{warnings} warnings moved {differences} ends"
        );
    }
}

/// §7.9's `dye lot` row: sketch lane 0, which §6.4 reserves for palette
/// selection — so two builds of one program come off the loom in the same
/// yarns.
///
/// Mutation: `lot_for` folding the fingerprint instead fails the first
/// assertion, because the two subjects here differ only in lane 0.
#[test]
fn the_dye_lot_is_sketch_lane_zero() {
    let names: Vec<&str> = (0..dye::LOTS.len() as u64 * 2)
        .map(|lane| dye::lot_for(lane).name)
        .collect();
    assert_eq!(&names[..dye::LOTS.len()], &names[dye::LOTS.len()..]);
    assert_eq!(distinct_names(&names), dye::LOTS.len());
    for lane in 0..12_u64 {
        assert_eq!(
            dye::lot_for(lane).name,
            dye::LOTS[dye::lot_index(lane)].name
        );
    }
    // …and the plate reads it from the sketch and nowhere else.
    for lane in [0_u64, 1, 5] {
        let draft = draft_for(
            Subject {
                lane0: lane,
                ..Subject::default()
            },
            Rules::SHIPPED,
        );
        assert_eq!(draft.lot_name, dye::lot_for(lane).name);
    }
}

fn distinct_names(names: &[&str]) -> usize {
    let mut seen: Vec<&str> = Vec::new();
    for name in names {
        if !seen.contains(name) {
            seen.push(name);
        }
    }
    seen.len()
}

/// §7.9's Authored list: "the point draft turned at the centre on both axes".
///
/// The *draft* mirrors and the *hand* does not — the yarn's own irregularity
/// is drawn from each thread's own index, so the two halves are the same
/// design woven twice rather than a copied bitmap.
///
/// Mutation: mirroring the jitter as well (indexing the noise by `source`
/// instead of `index`) makes the second assertion fail — *"the two halves
/// share a hand"* — and the render becomes visibly a reflected bitmap.
#[test]
fn the_point_draft_is_turned_at_the_centre_on_both_axes() {
    let draft = draft_for(Subject::default(), Rules::SHIPPED);
    let threading = draft.threading();
    let ends = threading.len();
    for index in 0..ends / 2 {
        assert_eq!(
            threading[index],
            threading[ends - 1 - index],
            "end {index} is not mirrored"
        );
    }
    let mut same_hand = 0;
    for index in 0..ends / 2 {
        let (left, right) = (&draft.warp[index], &draft.warp[ends - 1 - index]);
        if (left.tone - right.tone).abs() < 1e-12 {
            same_hand += 1;
        }
    }
    assert!(
        same_hand * 8 < ends,
        "the two halves share a hand: {same_hand} of {} ends",
        ends / 2
    );

    // The shuttle goes out and comes back, so the treadling mirrors too.
    let treadling = draft.treadling();
    let picks = treadling.len();
    for index in 0..picks / 2 {
        assert_eq!(
            treadling[index],
            treadling[picks - 1 - index],
            "pick {index} is not mirrored"
        );
    }
}

/// The two sequence transforms the figure is made of, on hand-built input
/// (§11.8.1 rule 2: a guard that fails differently gets its own test).
///
/// Mutation: `step_toward` taking the long way round the ring (inverting the
/// `delta * 2 <= ring` test) fails with *"7 -> 0 must be one step down, not
/// seven up: left [0, 1, 0, 1, 0, 1, 0]"*; `walk_motif`'s period written as
/// `span` instead of `2·span−2` makes a goose eye a sawtooth and fails with
/// *"left: [3, 4, 5, 3, 4, 5], right: [3, 4, 5, 4, 3, 4]"*.
#[test]
fn the_two_sequence_transforms_are_the_documented_ones() {
    // Stepping: one shaft per entry, the short way round.
    let stepped = step_toward(&[0, 5, 5, 5, 5, 5, 5], 8);
    assert_eq!(
        stepped,
        vec![0, 7, 6, 5, 5, 5, 5],
        "7 -> 0 must be one step down, not seven up"
    );
    assert_eq!(step_toward(&[0, 3, 3, 3], 8), vec![0, 1, 2, 3]);
    assert_eq!(step_toward(&[], 8), Vec::<u8>::new());
    assert_eq!(largest_jump(&step_toward(&[0, 4, 1, 7, 2], 8), 8), 1);

    // The motif: pair threading is `b, b+1, b, b+1`, a goose eye turns.
    let pairs = walk_motif(&[3, 3, 3, 3, 3, 3], &[2, 2, 2, 2, 2, 2], 8);
    assert_eq!(pairs, vec![3, 4, 3, 4, 3, 4]);
    let goose = walk_motif(&[3, 3, 3, 3, 3, 3], &[3, 3, 3, 3, 3, 3], 8);
    assert_eq!(goose, vec![3, 4, 5, 4, 3, 4]);
    // A new run resamples the span and restarts the motif.
    let turned = walk_motif(&[3, 3, 4, 4], &[2, 2, 3, 3], 8);
    assert_eq!(turned, vec![3, 4, 4, 5]);
    // The shafts wrap.
    assert_eq!(walk_motif(&[7, 7], &[2, 2], 8), vec![7, 0]);
}

/// Hamilton apportionment: the picks a group earns are its share of
/// Σ `instr_count`, every group gets at least one, and the total is exact.
///
/// Mutation: dropping the largest-remainder pass leaves the total short —
/// *"40 picks apportioned as 37"* — and the cloth stops before the border.
/// Dropping the √ — apportioning by the raw instruction count — fails with
/// *"[4, 11, 24, 1] is not compressed: 24 against 4"*, and is what turns one
/// 20,000-instruction function into most of the weft. Dropping the min-1 floor
/// silently removes the smallest groups from the cloth entirely, which is data
/// loss no cap reports.
#[test]
fn the_picks_a_block_earns_are_its_share_of_the_instruction_count() {
    let shares = vec![100.0, 400.0, 900.0, 1.0];
    let allocated = apportion(&shares, 40);
    assert_eq!(
        allocated.iter().sum::<usize>(),
        40,
        "40 picks apportioned as {}",
        allocated.iter().sum::<usize>()
    );
    assert!(allocated.iter().all(|&count| count >= 1));
    // Monotone in the share: more code, more picks.
    assert!(allocated[2] > allocated[1] && allocated[1] > allocated[0]);
    assert_eq!(*allocated.iter().min().expect("nonempty"), allocated[3]);
    // **√ of the share**, so one huge group is a band and not the whole cloth:
    // at 900 against 100 the allocation ratio is √9 = 3, not 9. The comparison
    // is against `allocated[0]` and not against the min-1 group, because the
    // floor flattens that one under either rule — which is how the first
    // version of this line passed with the √ removed.
    assert!(
        allocated[2] < 5 * allocated[0],
        "{allocated:?} is not compressed: {} against {}",
        allocated[2],
        allocated[0]
    );
    // Degenerate inputs are answers, not panics.
    assert_eq!(apportion(&[], 10), Vec::<usize>::new());
    assert_eq!(apportion(&[1.0, 1.0, 1.0], 2), vec![1, 1, 1]);
    assert_eq!(apportion(&[0.0, 0.0], 6), vec![3, 3]);
}

// ---------------------------------------------------------------------------
// §11.11.5's ground
// ---------------------------------------------------------------------------

/// **The ground is not the render**, and it is not the render's gauge either
/// (§11.11.5, §7.2.3).
///
/// What it keeps and what it suppresses is [`Loom::ground`]'s doc comment;
/// this asserts the parts a reader would otherwise have to trust: the sett and
/// the pick count are the plate's own midpoints rather than the subject's, no
/// end is heddled anywhere but on the plain-weave pair, no pick is a pattern
/// pick, no yarn is a dyed one, and no heddle is misthreaded.
///
/// Mutation: `Plate::ground` delegating to `Plate::render` — the control that
/// is the thing it controls — fails the first assertion (*"a control that is
/// the thing it controls proves nothing"*), and is also what
/// `every_plate_is_distinguished_from_its_own_ground` checks first. Keeping
/// the subject's sett (the first version of this ground) fails with *"the
/// ground is dressed at 300 ends, not the gauge's 270"*.
#[test]
fn the_ground_is_the_same_loom_dressed_blank() {
    let features = features_for(Subject::default());
    let opts = opts_at(512);
    let drawn = Loom.render(&features, &opts).expect("a render");
    let bare = Loom.ground(&features, &opts).expect("a ground");
    assert_ne!(
        drawn.pixmap.data(),
        bare.pixmap.data(),
        "a control that is the thing it controls proves nothing"
    );
    assert!(bare.caps.is_empty(), "the ground binds no cap");

    let figured = draft_of(&features, &opts, Rules::SHIPPED, Cloth::Figured).expect("a draft");
    let ground = draft_of(&features, &opts, Rules::SHIPPED, Cloth::Ground).expect("a ground");
    assert_eq!(
        ground.warp.len(),
        GROUND_ENDS,
        "the ground is dressed at {} ends, not the gauge's {GROUND_ENDS}",
        ground.warp.len()
    );
    assert_ne!(figured.warp.len(), ground.warp.len());
    assert_eq!(ground.half_picks, super::draft::GROUND_HALF_PICKS);
    assert_eq!(ground.faults, 0);
    assert!(ground.group_treadles.is_empty());
    assert!(
        ground
            .weft
            .iter()
            .all(|pick| matches!(pick.kind, PickKind::Tabby(_))),
        "the ground is woven plain"
    );
    for (index, end) in ground.warp.iter().enumerate() {
        assert_eq!(
            end.shaft,
            (index % 2) as u8,
            "end {index} is heddled on a block"
        );
    }
    // Its yarn is one colour plus the border's shade — no dye pot at all.
    let field: Vec<[u64; 3]> = ground
        .warp
        .iter()
        .filter(|end| !end.selvedge)
        .map(|end| {
            [
                (end.color.r * 1e6) as u64,
                (end.color.g * 1e6) as u64,
                (end.color.b * 1e6) as u64,
            ]
        })
        .collect();
    let hues: Vec<f64> = field
        .iter()
        .map(|c| c[0] as f64 / (c[2].max(1)) as f64)
        .collect();
    let spread = hues
        .iter()
        .fold(0.0_f64, |worst, &hue| worst.max((hue - hues[0]).abs()));
    assert!(
        spread < 1e-4,
        "the ground's field is one undyed skein: hue spread {spread}"
    );
}

/// The ground shares its builder with the render, so the two cannot drift
/// apart: one argument is the whole difference (§11.11.5).
///
/// Mutation: giving the ground its own `build_ground` function and letting the
/// two diverge is what this forbids — with the shared builder, changing any
/// shipped constant moves both renders, and this test asserts the one place
/// they are allowed to differ.
#[test]
fn the_ground_and_the_render_differ_by_one_argument() {
    let features = features_for(Subject::default());
    let opts = opts_at(512);
    let a = draft_of(&features, &opts, Rules::SHIPPED, Cloth::Ground).expect("a ground");
    let b = render_ground(&features, &opts).expect("a ground render");
    let c = Loom.ground(&features, &opts).expect("the trait's ground");
    assert_eq!(a.cloth, Cloth::Ground);
    assert_eq!(b.pixmap.data(), c.pixmap.data());
    // …and the tie-up, which is the loom rather than the draft, is the same on
    // both cloths: the ground is this subject's loom, dressed blank.
    let figured = draft_of(&features, &opts, Rules::SHIPPED, Cloth::Figured).expect("a draft");
    assert_eq!(a.tieup, figured.tieup);
    assert_eq!(a.lot_name, figured.lot_name);
}

// ---------------------------------------------------------------------------
// The plate's surface
// ---------------------------------------------------------------------------

/// The §7.1 self-descriptions §7.9 fixes, and the seed layer §7.9 names.
#[test]
fn the_plate_describes_itself_the_way_the_design_does() {
    assert_eq!(Loom.id(), "loom");
    assert_eq!(Loom.version(), 1);
    assert_eq!(Loom.version(), PLATE_VERSION);
    assert_eq!(Loom.requires(), Tier::Code);
    assert_eq!(Loom.furniture_mode(), FurnitureMode::None);
    assert_eq!(Loom.cost(), CostClass::Fast);
    assert!(!Loom.furniture_mode().honours_no_furniture());
    assert!(
        Loom.description().contains("summary"),
        "§7.2.4: the description says map or summary"
    );
    assert_eq!(YARN, "yarn", "§7.9's Seeds line");
    assert_eq!(CAP_ENDS, "loom_ends");
    assert_eq!(CAP_PICKS, "loom_picks");
}

/// `--no-furniture` is a documented no-op on this plate (§7.4.5), which means
/// the flag moves no pixel — not that it is ignored somewhere convenient.
///
/// Mutation: reading `opts.furniture` anywhere on the render path — here, by
/// giving the flag eight pixels of the canvas — fails with *"--no-furniture
/// moved 779263 pixels"*.
#[test]
fn no_furniture_is_a_no_op_on_a_full_bleed_cloth() {
    let features = features_for(Subject::default());
    let with = Loom
        .render(&features, &RenderOpts::new(512, true))
        .expect("a render");
    let without = Loom
        .render(&features, &RenderOpts::new(512, false))
        .expect("a render");
    let moved = with
        .pixmap
        .data()
        .iter()
        .zip(without.pixmap.data())
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(moved, 0, "--no-furniture moved {moved} pixels");
}

/// A render is a pure function of `(Features, RenderOpts)` (§10), and a
/// degenerate-but-valid sidecar is a picture rather than an error (§7.1).
#[test]
fn the_render_is_deterministic_and_total() {
    let features = features_for(Subject::default());
    let opts = opts_at(512);
    let first = Loom.render(&features, &opts).expect("a render");
    let second = Loom.render(&features, &opts).expect("a render");
    assert_eq!(first.pixmap.data(), second.pixmap.data());
    assert_eq!(first.caps, second.caps);
    assert!(first.pixmap.pixels().iter().all(|p| p.alpha() == 255));

    // No functions, no sections, one class run: still cloth.
    let bare = features_for(Subject {
        functions: 0,
        runs: 1,
        ..Subject::default()
    });
    let rendered = Loom.render(&bare, &opts).expect("a render");
    assert_eq!(rendered.pixmap.width(), 512);
    // A hand-edited fingerprint is an input error, not a panic (§7.1).
    let mut broken = features_for(Subject::default());
    broken.identity.fingerprint = "not hex".to_owned();
    assert!(Loom.render(&broken, &opts).is_err());
    assert!(Loom.ground(&broken, &opts).is_err());
}

/// The draft is a property of the sidecar and not of the canvas: the same
/// subject at 512² and 2048² weaves the same cloth, scaled.
///
/// Mutation: deriving the sett from `opts.size` fails with *"512² wove 303
/// ends and 2048² wove 330"*, and would make the plate's own goldens
/// size-dependent in a way §11.3's two rows could not adjudicate.
#[test]
fn the_composition_does_not_depend_on_the_canvas_size() {
    let features = features_for(Subject::default());
    let small =
        draft_of(&features, &opts_at(512), Rules::SHIPPED, Cloth::Figured).expect("a draft");
    let large =
        draft_of(&features, &opts_at(2048), Rules::SHIPPED, Cloth::Figured).expect("a draft");
    assert_eq!(
        small.warp.len(),
        large.warp.len(),
        "512² wove {} ends and 2048² wove {}",
        small.warp.len(),
        large.warp.len()
    );
    assert_eq!(small.threading(), large.threading());
    assert_eq!(small.treadling(), large.treadling());
    // …and the geometry scales by exactly the size ratio.
    let ratio = large.warp[10].center / small.warp[10].center;
    assert!((ratio - 4.0).abs() < 1e-9, "centres scaled by {ratio}");
}

/// Two different binaries weave two different cloths — the property a
/// "process, not projection" plate is *for* (§7.2.1).
///
/// Mutation: dropping the `Features` argument from the threading (weaving the
/// same draft every time) fails with *"two subjects wove the same threading"*.
#[test]
fn two_subjects_weave_two_cloths() {
    let a = draft_for(Subject::default(), Rules::SHIPPED);
    let b = draft_for(
        Subject {
            functions: 900,
            instr: 300,
            runs: 300,
            entropy_spread: 3_800,
            loud_classes: 4,
            lane0: 1,
            ..Subject::default()
        },
        Rules::SHIPPED,
    );
    assert_ne!(
        a.threading(),
        b.threading(),
        "two subjects wove the same threading"
    );
    assert_ne!(a.treadling(), b.treadling());
    assert_ne!(a.tieup.shafts, b.tieup.shafts);
    assert_ne!(a.lot_name, b.lot_name);
}

/// §11.8.1 rule 6, on this plate's own instruments: the ink pair is measured
/// **against the plate's own ground**, so the yarn shading, the fibre noise,
/// the vignette and the drape — every term that is in both images — cancel,
/// and what is left is the figure.
///
/// The compensated control is the equality this asserts: a render measured
/// against *itself* has no ink at all, whatever the shading does. The value
/// that matters is the difference, and the four §7.9 controls move it while
/// the flatness pair barely notices (the numbers are in `loom_corpus.rs`,
/// re-measured on every run).
///
/// Mutation: measuring the ink against a modal background estimate instead of
/// the ground — which is what a plate without `Plate::ground` has to do —
/// gives 78% coverage on the self-comparison instead of 0%.
#[test]
fn the_ink_pair_measures_the_figure_and_not_the_yarn() {
    let features = features_for(Subject::default());
    let opts = opts_at(512);
    let drawn = Loom.render(&features, &opts).expect("a render").pixmap;
    let bare = Loom.ground(&features, &opts).expect("a ground").pixmap;

    let against_itself = flatness::measure_ink_plate(&drawn, &drawn, opts, FurnitureMode::None);
    assert_eq!(against_itself.coverage.to_bits(), 0.0_f64.to_bits());
    assert_eq!(against_itself.depth.to_bits(), 0.0_f64.to_bits());

    let Ink {
        coverage, depth, ..
    } = flatness::measure_ink_plate(&drawn, &bare, opts, FurnitureMode::None);
    assert!(
        coverage > 50.0,
        "a full-bleed cloth inks most of its own sheet: {coverage:.2}%"
    );
    assert!(depth > 5.0, "…and darkly: {depth:.2} codes");

    // The flatness pair is live on this plate in both halves, which is what
    // the freeze's `live` column reports.
    let Flatness {
        median_sigma,
        flat_percent,
        ..
    } = flatness::measure_plate(&drawn, opts, FurnitureMode::None);
    assert!(median_sigma > 0.0, "M {median_sigma}");
    assert!(flat_percent + 10.0 < 100.0, "F {flat_percent}");
}
