//! The plate's own tests (design §7.15), under §11.8.1's six conventions.

use exeviz_core::features::{
    Arch, BinaryFormat, ByteClass, ByteFeatures, CallEdge, CallTarget, ClassMapBuilder,
    CodeFeatures, CodeTexture, Container, DigramField, Discovery, DiscoveryProvenance,
    EntropyCurve, Features, FingerprintKind, Function, Identity, Import, InputInfo, RelocDensity,
    Section, SectionKind, StringSample, TrigramCloud, ValueCurve, ANALYSIS_VERSION,
    FEATURES_FORMAT_VERSION, NORMALIZATION_VERSION, PERM_R, PERM_W, PERM_X, TOOL_VERSION,
};

use super::*;

// ---------------------------------------------------------------------------
// A synthetic sidecar with every field this plate reads
// ---------------------------------------------------------------------------

/// How the synthetic file is laid out, in bytes.
const FILE_SIZE: u64 = 24_576;

/// What one synthetic subject varies.
#[derive(Debug, Clone, Copy)]
struct Subject {
    /// Total functions — the bird count.
    functions: usize,
    /// How many of them are wired into the call graph. The rest are the
    /// unconnected exports every real DLL is mostly made of (§7.15: 83% of
    /// `kernel32`'s functions have no call edge at all).
    wired: usize,
    /// Out-degree inside the wired part.
    fanout: usize,
    /// Extra cross edges, so the graph is a DAG rather than a tree.
    cross: bool,
    /// Give the edges **tied** call counts, so §12.3's `(count desc, from asc,
    /// to asc)` order has ties for its tie-break to decide.
    tied_counts: bool,
    /// Vary the entropy curve — the field a *derived* wind would read and a
    /// seeded one must not.
    curve_salt: u16,
}

impl Default for Subject {
    fn default() -> Self {
        Subject {
            functions: 400,
            wired: 240,
            fanout: 3,
            cross: true,
            tied_counts: false,
            curve_salt: 0,
        }
    }
}

/// A finalized sidecar for one synthetic subject.
fn features_for(subject: Subject) -> Features {
    let mut features = raw_features(subject);
    features.finalize();
    features
}

/// The same sidecar without `finalize()` — for the cap sweeps, whose function
/// counts are large enough that the schema's own re-verification dominates the
/// test and proves nothing about this plate.
#[allow(clippy::too_many_lines)]
fn raw_features(subject: Subject) -> Features {
    let entropy = EntropyCurve {
        window: EntropyCurve::window_size_for(FILE_SIZE),
        values_q: (0..EntropyCurve::window_count_for(FILE_SIZE))
            .map(|window| {
                #[allow(clippy::cast_possible_truncation)]
                let value =
                    (700 + (window * 977 + u64::from(subject.curve_salt) * 61) % 3_300) as u16;
                value
            })
            .collect(),
    };

    let mut class_map = ClassMapBuilder::new();
    class_map.push(ByteClass::Header, 1_024);
    class_map.push(ByteClass::Code, 8_192);
    class_map.push(ByteClass::AsciiString, 4_096);
    class_map.push(ByteClass::Data, FILE_SIZE - 13_312);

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

    let functions: Vec<Function> = (0..subject.functions).map(function_at).collect();

    let mut call_edges: Vec<CallEdge> = Vec::new();
    for child in 1..subject.wired.min(subject.functions) {
        let parent = (child - 1) / subject.fanout.max(1);
        #[allow(clippy::cast_possible_truncation)]
        call_edges.push(CallEdge {
            from: parent as u32,
            to: CallTarget::Function(child as u32),
            count: if subject.tied_counts {
                1 + (child % 3) as u32
            } else {
                1 + (child % 97) as u32
            },
        });
    }
    if subject.cross {
        for child in 8..subject.wired.min(subject.functions) {
            #[allow(clippy::cast_possible_truncation)]
            call_edges.push(CallEdge {
                from: (child - 7) as u32,
                to: CallTarget::Function(child as u32),
                count: 2,
            });
        }
    }
    // A handful of import edges, which this plate does not spring on: an edge
    // with no second bird has nothing to pull.
    for index in 0..subject.functions.min(12) {
        #[allow(clippy::cast_possible_truncation)]
        call_edges.push(CallEdge {
            from: index as u32,
            to: CallTarget::Import((index % 4) as u32),
            count: 3,
        });
    }
    call_edges.sort_by(CallEdge::canonical_cmp);
    call_edges.dedup_by(|a, b| a.from == b.from && a.to == b.to);

    let sections: Vec<Section> = (0..3)
        .map(|index| {
            let span = FILE_SIZE / 3;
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
                perms: if index == 0 {
                    PERM_R | PERM_X
                } else {
                    PERM_R | PERM_W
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

    Features {
        format_version: FEATURES_FORMAT_VERSION,
        analysis_version: ANALYSIS_VERSION,
        tool_version: TOOL_VERSION.to_owned(),
        input: InputInfo {
            filename: "murmuration-sample.elf".to_owned(),
            file_size: FILE_SIZE,
            file_blake3: "7c".repeat(32),
            format: BinaryFormat::Elf64,
            arch: Arch::X86_64,
            little_endian: true,
            entry_va: 0x1000,
        },
        identity: Identity {
            kind: FingerprintKind::Semantic,
            fingerprint: "3f5a".repeat(16),
            normalization_version: NORMALIZATION_VERSION,
            sketch: [5, 13, 2, 71, 29, 3, 17, 11],
            discovery: DiscoveryProvenance::none(),
        },
        container: Container {
            sections,
            segments: Vec::new(),
            // Four imports, so the import edges below are legal references —
            // this plate springs on neither, and a spring needs two birds.
            imports: (0..4)
                .map(|index| Import {
                    index,
                    library: format!("lib{index}.so.6"),
                    symbol: format!("sym_{index}"),
                    call_count: 3,
                })
                .collect(),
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
            opclass_totals: [11; 16],
        },
        warnings: Vec::new(),
        finalized: false,
    }
}

/// One synthetic function.
///
/// `instr_count` is deliberately **not** monotone in the index, so §12.3's
/// `(instr_count desc, entry_va asc)` selection is a real permutation of the
/// address order rather than a prefix of it; `claimed_len`, `cyclomatic` and
/// `loop_depth_max` vary on their own cycles so no two traits are the same
/// rank.
fn function_at(index: usize) -> Function {
    #[allow(clippy::cast_possible_truncation)]
    let index32 = index as u32;
    let cfg_edges = 7 + index32 % 11;
    let basic_blocks = 5 + index32 % 5;
    let length = 24 + u64::from((index32 * 53) % 900);
    let start = 0x1000 + u64::from(index32) * 1_024;
    let mut mix = [1_u32; 16];
    mix[index % 16] += 40 + (index32 % 30);
    Function {
        index: index32,
        entry_va: start,
        ranges: vec![(start, length)],
        claimed_len: length,
        name: None,
        discovery: Discovery::Symbol,
        fingerprint_member: true,
        norm_hash: format!("{:02x}", index % 256).repeat(16),
        instr_count: 3 + (index32 * 37) % 500,
        basic_blocks,
        cfg_edges,
        cyclomatic: Function::cyclomatic_for(cfg_edges, basic_blocks),
        loop_depth_max: (index32 % 5) as u16,
        branch_count: index32 % 17,
        opclass_mix_b64: Function::encode_opclass_mix(&mix),
        len_hist: [2, 4, 6, 4, 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0],
        callees_out: 0,
        callers_in: 0,
    }
}

fn opts_at(size: u32) -> RenderOpts {
    RenderOpts::new(size, true)
}

/// A flock flown from a synthetic subject.
fn fly(subject: Subject, params: &Params) -> flock::Flock {
    let features = features_for(subject);
    let seeds = PlateSeeds::from_features(ID, &features).expect("a fingerprint");
    flock::simulate(&features, seeds.noise(LAYER_FLOCK), params)
}

/// A bare function list of `count` functions, for the cap sweeps that need
/// twenty thousand of them and none of the rest of a sidecar.
///
/// `instr_count` cycles with **period 499** here rather than [`function_at`]'s
/// 500, and the difference is the whole test: at period 500 the lightest
/// function with the highest address is function 20,000 — the last one — so
/// §12.3's `(instr_count desc, entry_va asc)` and a plain address order drop
/// the *same* bird from a 20,001-function subject, and the cap test cannot
/// tell them apart. Measured on the first version of this builder: the
/// selection mutation passed. At 499 the last of the 41 lightest is function
/// 19,960 and the two orders disagree.
fn functions(count: usize) -> Vec<Function> {
    (0..count)
        .map(|index| {
            #[allow(clippy::cast_possible_truncation)]
            let cycle = ((index * 37) % 499) as u32;
            Function {
                instr_count: 3 + cycle,
                ..function_at(index)
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// The freeze clock (§7.15's "the freeze moment")
// ---------------------------------------------------------------------------

/// **§11.8.1 rule 4, the parameter-reconstruction check.** §7.15's freeze
/// clock resolves to **99 / 202 / 233** steps at 327 / 2,796 / 4,265 birds, and
/// those are the prototype's published figures for `ls`, `kernel32` and `bat`.
///
/// This is the *mechanism* figure rather than the *data* figure: the bird
/// counts are properties of three subjects no test may read (`/usr/bin/ls` is
/// neither committed nor the same file on two machines), but the clock is a
/// pure function of the count and reproduces the published steps exactly.
///
/// The second half is what makes the first a *rule* rather than three
/// coincidences: every subject flies the same **2.20 flock radii** (measured:
/// 2.2006, 2.1958, 2.2002), which is what "a fixed tick count is the wrong
/// clock" means. At 350 ticks — the prototype's rejected constant — the same
/// three subjects fly **7.780, 3.805 and 3.305** radii, a 2.35× spread across
/// one series, and that spread is what §7.15 means by "`ls` at 350 was an
/// over-condensed knot while `bat` at 350 was still opening".
///
/// Mutation: `steps_for` returning a constant 350 fails with
/// `left: 350, right: 99`; dropping the `.round()` (truncating instead) fails
/// with `left: 98, right: 99` on `ls` and `left: 232, right: 233` on `bat`;
/// `travel_radii` 2.0 fails with `left: 90, right: 99`.
#[test]
fn the_freeze_is_quoted_in_flock_radii_and_not_in_ticks() {
    let params = Params::SHIPPED;
    assert_eq!(params.steps_for(327), 99, "ls");
    assert_eq!(params.steps_for(2_796), 202, "kernel32");
    assert_eq!(params.steps_for(4_265), 233, "bat");

    // Every subject flies the same distance in its own flock radii — that is
    // the whole point of deriving the tick count.
    let mut flown = Vec::new();
    for n in [327_usize, 2_796, 4_265] {
        let spacing = Params::spacing_for(n);
        let radii = f64::from(params.steps_for(n)) * params.speed * spacing / flock::R0;
        flown.push(radii);
        assert!(
            (radii - params.travel_radii).abs() < 0.01,
            "{n} birds fly {radii:.3} radii, not {:.2}",
            params.travel_radii
        );
    }
    // …against the fixed tick count it replaced, on the same three subjects.
    let fixed: Vec<f64> = [327_usize, 2_796, 4_265]
        .iter()
        .map(|&n| 350.0 * params.speed * Params::spacing_for(n) / flock::R0)
        .collect();
    eprintln!("freeze: derived {flown:?} radii against 350 fixed ticks {fixed:?}",);
    let spread = fixed[0] / fixed[2];
    assert!(
        spread > 2.0,
        "the fixed-tick control only spreads {spread:.2}×, so this test is not \
         measuring the thing it is named for"
    );

    // The bounds are bounds and not tuning: a one-function sidecar would
    // otherwise freeze at 14 steps, which is the trail depth.
    assert_eq!(params.steps_for(1), flock::MIN_STEPS);
    assert!(params.steps_for(20_000) < flock::MAX_STEPS);
    assert_eq!(params.steps_for(20_000), 390);
}

// ---------------------------------------------------------------------------
// §7.2.3 tier 1: the gauge
// ---------------------------------------------------------------------------

/// **§11.8's "murmuration's spacing invariance"**: the same rules at two flock
/// sizes produce the same dimensionless statistics.
///
/// > Radii are quoted in units of the flock's **mean spacing**
/// > `(4/3·π·r₀³/n)^(1/3)` — separation 1.25, alignment 2.6, cohesion 3.4 — so
/// > a 327-bird flock and a 4,265-bird flock obey the same rules at their own
/// > scale (§7.2.3's gauge, in its purest form).
///
/// Two flocks eight times apart in population are flown and compared on three
/// numbers that have no units in them: the local density (birds per
/// two-spacing sphere), the concentration (r50/r90) and the RMS radius in
/// initial radii. The **ungauged control** — [`Gauge::Absolute`], the same
/// rules with every radius quoted in world units fixed at the small flock's
/// spacing — is what says the agreement is the gauge's doing and not the
/// simulation being insensitive: it is in the suite, it is flown on every run,
/// and its numbers are printed beside the gauged ones.
///
/// Measured, 300 birds against 2,400 — eight times the population, half the
/// spacing:
///
/// | statistic | gauged (300 / 2,400) | ungauged control |
/// |---|---|---|
/// | concentration r50/r90 | 0.508 / 0.514 — **1.01×** | 0.508 / 0.710 — **1.40×** |
/// | RMS radius, in r₀ | 1.210 / 1.140 — **1.06×** | 1.210 / 1.620 — **1.34×** |
/// | density, birds per 2-spacing sphere | 13.40 / 20.18 — 1.51× | 13.40 / 31.55 — 2.35× |
///
/// The assertions are on the first two, and the third is **reported and not
/// asserted**, honestly: the flock's *shape* is scale-free to 1% and its
/// *extent* to 6%, and its local density is not — a bigger flock has more
/// springs pulling more sub-clusters, so it packs 51% tighter at the two-spacing
/// scale even under the gauge. Asserting on a number that only improves from
/// 2.35× to 1.51× would be claiming an invariance the measurement does not
/// support.
///
/// Mutation, and it is the control in the suite: [`Gauge::Absolute`] quotes
/// every radius in world units fixed at the small flock's spacing, and the
/// large flock's shape then disagrees by 40% where the gauge holds it to 1%.
#[test]
fn the_rules_are_the_same_at_two_flock_sizes() {
    let small = Subject {
        functions: 300,
        wired: 180,
        ..Subject::default()
    };
    let large = Subject {
        functions: 2_400,
        wired: 1_440,
        ..Subject::default()
    };

    let gauged = |subject: Subject| shape_of(&features_for(subject), &Params::SHIPPED);
    let (a, b) = (gauged(small), gauged(large));
    eprintln!(
        "gauged:   {:>5} birds dens {:>7.2} conc {:.3} rms {:.3} | {:>5} birds dens {:>7.2} \
         conc {:.3} rms {:.3}",
        a.birds,
        a.mean_neighbours,
        a.concentration,
        a.rms_radii,
        b.birds,
        b.mean_neighbours,
        b.concentration,
        b.rms_radii
    );

    let ungauged = Params {
        gauge: Gauge::Absolute(Params::spacing_for(300)),
        ..Params::SHIPPED
    };
    let (ua, ub) = (
        shape_of(&features_for(small), &ungauged),
        shape_of(&features_for(large), &ungauged),
    );
    eprintln!(
        "ungauged: {:>5} birds dens {:>7.2} conc {:.3} rms {:.3} | {:>5} birds dens {:>7.2} \
         conc {:.3} rms {:.3}",
        ua.birds,
        ua.mean_neighbours,
        ua.concentration,
        ua.rms_radii,
        ub.birds,
        ub.mean_neighbours,
        ub.concentration,
        ub.rms_radii
    );

    let ratio = |x: f64, y: f64| (x / y).max(y / x);
    let (gauged_shape, ungauged_shape) = (
        ratio(a.concentration, b.concentration),
        ratio(ua.concentration, ub.concentration),
    );
    let (gauged_extent, ungauged_extent) = (
        ratio(a.rms_radii, b.rms_radii),
        ratio(ua.rms_radii, ub.rms_radii),
    );
    eprintln!(
        "invariance: concentration {gauged_shape:.3}× gauged against {ungauged_shape:.3}× \
         ungauged; extent {gauged_extent:.3}× against {ungauged_extent:.3}×; density \
         {:.3}× against {:.3}×",
        ratio(a.mean_neighbours, b.mean_neighbours),
        ratio(ua.mean_neighbours, ub.mean_neighbours)
    );
    assert!(
        gauged_shape < 1.10,
        "the gauged flocks disagree about their shape by {gauged_shape:.3}×"
    );
    assert!(
        gauged_extent < 1.15,
        "the gauged flocks disagree about their extent by {gauged_extent:.3}×"
    );
    assert!(
        ungauged_shape > 1.25,
        "the ungauged control is not a control: it disagrees by only {ungauged_shape:.3}× \
         against the gauge's {gauged_shape:.3}×"
    );
    assert!(
        ungauged_extent > 1.25,
        "the ungauged control's extent agrees to {ungauged_extent:.3}×"
    );
}

// ---------------------------------------------------------------------------
// §7.15's two named failures, flown as controls
// ---------------------------------------------------------------------------

/// **§7.15's springs control**, flown rather than described.
///
/// > the control render with springs off is a smooth sausage of almost uniform
/// > density, and springs on grow a dense vortex core with a shoal peeling off
/// > it.
///
/// The statistic is [`Shape::concentration`] — the radius holding half the
/// birds over the radius holding nine tenths — which is **0.822 for a
/// uniformly filled body of any size or shape** and falls as mass concentrates
/// into a core. It is geometric, in 3-D, on the frozen positions, so §11.8.1
/// rule 6's confound does not apply: nothing drawn on top of the flock can
/// move it, and the streak length, the absorption and the dither are not in it
/// at all.
///
/// Mutation: this *is* the mutation. With `w_edge = 0` the same flock, same
/// seed, same wind and same freeze reads concentration **0.722** against the
/// shipped **0.537**, and is **1.51× larger** in RMS radius (1.666 against
/// 1.104) — the difference between a body whose middle holds half its mass in
/// 72% of its outer radius and one that holds it in 54%.
///
/// The second assertion is the one that keeps the first honest: a springs-off
/// flock is not *uniform* (0.722 against a uniform body's 0.822 — the roost
/// and cohesion concentrate it too), so what is asserted is that it sits
/// nearer the uniform body than the springs-on flock does. Claiming
/// "uniform" would be a claim the measurement does not support.
#[test]
fn springs_on_grow_a_core_that_springs_off_does_not() {
    let subject = Subject {
        functions: 900,
        wired: 620,
        ..Subject::default()
    };
    let features = features_for(subject);
    let on = shape_of(&features, &Params::SHIPPED);
    let off = shape_of(
        &features,
        &Params {
            w_edge: 0.0,
            ..Params::SHIPPED
        },
    );
    eprintln!(
        "springs on:  conc {:.3} dens {:>6.2} rms {:.3} core {:.2}\n\
         springs off: conc {:.3} dens {:>6.2} rms {:.3} core {:.2}  (uniform body = {:.3})",
        on.concentration,
        on.mean_neighbours,
        on.rms_radii,
        on.core_contrast,
        off.concentration,
        off.mean_neighbours,
        off.rms_radii,
        off.core_contrast,
        flock::UNIFORM_CONCENTRATION
    );
    assert!(
        on.concentration < off.concentration - 0.05,
        "springs on {:.3} against springs off {:.3}: the graph is not sculpting anything",
        on.concentration,
        off.concentration
    );
    assert!(
        off.concentration > 0.5 * (on.concentration + flock::UNIFORM_CONCENTRATION),
        "the springs-off control at {:.3} is not nearer a uniform body ({:.3}) than the \
         springs-on flock at {:.3} is",
        off.concentration,
        flock::UNIFORM_CONCENTRATION,
        on.concentration
    );
    assert!(
        off.rms_radii > on.rms_radii * 1.25,
        "springs off {:.3} against on {:.3}",
        off.rms_radii,
        on.rms_radii
    );
}

/// **§7.15's separation law, measured directly** (§11.8.1 rule 1: a direct
/// measurement of the mechanism).
///
/// > The pressure law's repulsion grows as the inverse square of the gap,
/// > capped at 6× for numerical safety alone, so its equilibrium spacing is a
/// > property of the rule at any weighting rather than of the weights it is
/// > used with.
///
/// The crowding number is `‖Σ −d̂/‖d‖²‖ × spacing`, so a single neighbour at
/// gap `g` spacings contributes `1/g²`. In units of `max_acc`, with the shipped
/// `w_sep` = 1.10:
///
/// | gap | crowd | pressure | direction |
/// |---|---|---|---|
/// | 2 spacings | 0.25 | 0.275 | 1.100 |
/// | 1 spacing | 1 | 1.100 | 1.100 |
/// | ½ spacing | 4 | 4.400 | 1.100 |
/// | ¼ spacing | 16 | **6.000** (the safety cap) | 1.100 |
///
/// Mutation: this *is* the mutation — [`Separation::Direction`] is the rejected
/// law, in the suite, and the right-hand column is what it does. Removing the
/// `min` instead (uncapping the pressure) fails the cap assertion with **"the
/// safety cap is 17.600, not 6.000"**.
#[test]
fn separation_grows_without_bound_as_the_gap_closes() {
    let params = Params::SHIPPED;
    let unit = 1.0;
    let pressure =
        |crowd: f64| flock::separation_magnitude(Separation::Pressure, crowd, params.w_sep, unit);
    let direction =
        |crowd: f64| flock::separation_magnitude(Separation::Direction, crowd, params.w_sep, unit);

    for (gap, want) in [(2.0, 0.275), (1.0, 1.100), (0.5, 4.400)] {
        let crowd = 1.0 / (gap * gap);
        assert!(
            (pressure(crowd) - want).abs() < 1e-12,
            "at {gap} spacings the pressure is {:.4} max_acc, not {want}",
            pressure(crowd)
        );
        assert!(
            (direction(crowd) - params.w_sep).abs() < 1e-12,
            "the direction law is not constant"
        );
    }
    // Unbounded means unbounded: it keeps growing until the numerical cap and
    // never past it.
    assert!(
        pressure(3.9) < pressure(4.0),
        "the pressure stopped growing"
    );
    assert!(
        (pressure(16.0) - flock::SEPARATION_CAP).abs() < 1e-12,
        "the safety cap is {:.3}, not {:.3}",
        pressure(16.0),
        flock::SEPARATION_CAP
    );
    assert!((pressure(1.0e9) - flock::SEPARATION_CAP).abs() < 1e-12);
    // …and the two laws agree at exactly one gap, which is why the flock-level
    // control below has to be flown in a regime cohesion can win.
    assert!((pressure(1.0) - direction(1.0)).abs() < 1e-12);
}

/// **§7.15's separation control, flown** — and the sentence it refutes.
///
/// §7.15 said, before this PR amended it:
///
/// > cohesion always wins **eventually** and the flock collapses to a point
///
/// **Measured, that is false at v1's constants, and "eventually" is the word
/// this test spends its time on.** The flock is flown to the shipped freeze and
/// then to **9× and 18× further** — 20 and 40 flock radii, 1,261 and 2,522
/// steps against the freeze's 139 — and the median nearest-neighbour distance,
/// in mean spacings:
///
/// | travel radii | 2.2 (freeze) | 20 | 40 |
/// |---|---|---|---|
/// | pressure | 0.9115 | 1.0584 | 1.1212 |
/// | direction | 0.9007 | 1.1204 | 1.1348 |
///
/// No trend and no runaway: at 18× the freeze the direction law's flock is
/// **looser** than the pressure law's, by 1.2%, **on this subject** — on
/// `/usr/bin/ls` the same comparison is 1.163 against 1.089, 6.4% the other
/// way (§7.15 carries that one, measured through
/// `examples/murmuration_sweep`'s `long-40` rows). Two subjects that disagree
/// about the *sign* is the strongest available statement that there is no
/// trend to find. The two laws are equal at a gap of one spacing by
/// construction (the table in
/// [`separation_grows_without_bound_as_the_gap_closes`]), the flock's
/// equilibrium gap is about one spacing, and separation at 1.10 `max_acc`
/// against cohesion's 0.35 means cohesion never gets to win.
///
/// **Where cohesion *can* win the law matters, and that is what is asserted.**
/// With `w_coh` at 4.0 and everything else shipped, still on the 900-bird
/// synthetic subject (§7.15's own figures for this row are `ls`'s, and they
/// differ: 0.671 → 0.338 with density ×3.9):
///
/// | | nearest | density | RMS radius |
/// |---|---|---|---|
/// | pressure | 0.697 spacings | 32.97 | 0.832 r₀ |
/// | direction | **0.327** | **159.04** | 0.680 r₀ |
///
/// — gaps closed by 53% and 4.8× the local density while the extent falls only
/// 18%: not a smaller flock, the same flock with its gaps shut. That is the
/// failure the pressure law makes unreachable.
///
/// **The subject matters too**, which is the other half of why the shipped-point
/// figure should never have been quoted as *the* number: on `/usr/bin/ls` the
/// two laws are **10.2%** apart in nearest spacing (0.923 against 0.829) and
/// **36%** in density (14.84 against 20.16) at the shipped freeze — the same
/// two laws, the same weights, a different call graph.
///
/// Mutation: this *is* the mutation, and [`Separation::Direction`] is it.
#[test]
fn a_separation_that_is_a_direction_closes_the_gaps_cohesion_opens() {
    let features = features_for(Subject {
        functions: 900,
        wired: 620,
        ..Subject::default()
    });
    let driven = |law: Separation| {
        shape_of(
            &features,
            &Params {
                w_coh: 4.0,
                separation: law,
                ..Params::SHIPPED
            },
        )
    };
    let (pressure, direction) = (driven(Separation::Pressure), driven(Separation::Direction));
    eprintln!(
        "driven (w_coh 4.0): pressure nearest {:.3} dens {:>7.2} rms {:.3} | direction nearest \
         {:.3} dens {:>7.2} rms {:.3}",
        pressure.nearest_spacings,
        pressure.mean_neighbours,
        pressure.rms_radii,
        direction.nearest_spacings,
        direction.mean_neighbours,
        direction.rms_radii
    );
    assert!(
        direction.nearest_spacings < pressure.nearest_spacings * 0.6,
        "the direction law holds its birds {:.3} spacings apart against the pressure law's \
         {:.3} — it is not closing the gaps, so this control proves nothing",
        direction.nearest_spacings,
        pressure.nearest_spacings
    );
    assert!(
        direction.mean_neighbours > pressure.mean_neighbours * 3.0,
        "{:.2} against {:.2} birds per two-spacing sphere",
        direction.mean_neighbours,
        pressure.mean_neighbours
    );
    // …and it is a *packing* failure rather than a smaller flock: the extent
    // barely moves while the gaps close.
    assert!(
        direction.rms_radii > pressure.rms_radii * 0.7,
        "the direction-law flock is simply smaller ({:.3} against {:.3} r0), which the \
         density statistic would report the same way",
        direction.rms_radii,
        pressure.rms_radii
    );

    // **The "eventually" row.** The shipped freeze, then 9× and 18× further,
    // which is the axis the old sentence was making a claim about.
    let at = |travel: f64, law: Separation| {
        let params = Params {
            travel_radii: travel,
            separation: law,
            ..Params::SHIPPED
        };
        (params.steps_for(900), shape_of(&features, &params))
    };
    let mut spreads = Vec::new();
    for travel in [2.2_f64, 20.0, 40.0] {
        let (steps, a) = at(travel, Separation::Pressure);
        let (_, b) = at(travel, Separation::Direction);
        eprintln!(
            "travel {travel:>5.1} radii ({steps:>5} steps): pressure nearest {:.4}, direction \
             {:.4} — {:+.1}%",
            a.nearest_spacings,
            b.nearest_spacings,
            100.0 * (b.nearest_spacings - a.nearest_spacings) / a.nearest_spacings
        );
        spreads.push((a.nearest_spacings, b.nearest_spacings));
    }
    let (long_pressure, long_direction) = spreads[2];
    assert!(
        long_direction > long_pressure * 0.9,
        "at 40 flock radii — 18× the freeze — the direction law has packed to {long_direction:.4} \
         spacings against the pressure law's {long_pressure:.4}: §7.15's withdrawn \
         \"eventually\" would be true after all and this test should be re-read, not deleted"
    );
    // …and neither law is running away: both flocks are *looser* at 40 radii
    // than at the freeze, which is the roost and cohesion reaching balance.
    assert!(
        spreads[2].0 > spreads[0].0 && spreads[2].1 > spreads[0].1,
        "a flock tightened over 18× the freeze: {spreads:?}"
    );
}

/// **The three things that make the call graph a sculpting force rather than a
/// collapse** (§7.15), each measured on the array it acts on.
///
/// > Without all three, the graph is not a sculpting force but a collapse (the
/// > first render was two black balls and a few birds flung across the frame on
/// > 800-pixel arcs).
///
/// 1. **The pull saturates.** [`flock::spring_pull`] is zero at the rest
///    length, `+1.0` from four rest lengths outward and `−0.6` however close
///    the two birds get — so a bird 40 spacings away pulls exactly as hard as
///    one 5 spacings away.
/// 2. **Each bird's sum is normalised by `1/√(1 + degree)`.** On a hub called
///    by 500 functions at weight `1 + ln(9)` = 3.197, that divisor is 40.0.
/// 3. **The total is capped at 1.5 × `max_acc`** before the generic rules are
///    added.
///
/// The measurement is [`flock::spring_accelerations`] on the flock's own
/// initial condition — the array §7.15's sentence is about — rather than a
/// bird's displacement after a step, which the *downstream* per-bird ceiling
/// would cap at 2 `max_acc` whatever the graph did. That is the difference
/// between this test and its first version, which passed with all three
/// safeguards removed.
///
/// Mutations, each measured here on a 500-caller hub:
///
/// | removed | hub's spring acceleration | fails on |
/// |---|---|---|
/// | nothing (shipped) | **1.500** `max_acc` | — |
/// | the 1.5× cap | **17.377** | the cap assertion |
/// | the cap and the `√(1+degree)` normalisation | **694.981** | the cap assertion |
/// | the saturation (`clamp` removed) | — | `spring_pull(40·rest) == 1.0` |
///
/// — and 695 `max_acc` in one step is the 800-pixel arc. The normalisation on
/// this hub is a divisor of √(1 + 500 × 3.197) = 40.0, and 17.377 × 40.0 =
/// 695.1, which is the arithmetic those two rows are made of.
#[test]
fn the_spring_pull_saturates_normalises_and_is_capped() {
    // 1. The pull's own shape, exactly.
    let rest = 12.0;
    assert!(flock::spring_pull(rest, rest).abs() < 1e-15, "zero at rest");
    assert!((flock::spring_pull(4.0 * rest, rest) - 1.0).abs() < 1e-15);
    assert!((flock::spring_pull(40.0 * rest, rest) - 1.0).abs() < 1e-15);
    assert!((flock::spring_pull(0.0, rest) + 1.0 / 3.0).abs() < 1e-15);
    assert!((flock::spring_pull(-1e9, rest) - flock::SPRING_PULL_IN).abs() < 1e-15);
    assert!(
        flock::spring_pull(2.0 * rest, rest) < flock::spring_pull(3.0 * rest, rest),
        "the pull must still grow inside the saturation distance"
    );

    // 2 and 3. The hub, on the array the safeguards act on.
    let features = hub_features(500);
    let params = Params::SHIPPED;
    let seeds = PlateSeeds::from_features(ID, &features).expect("a fingerprint");
    let start = flock::start(&features, seeds.noise(LAYER_FLOCK), &params);
    let spacing = start.plan.spacing;
    let max_acc = spacing * params.max_acc;
    let mut acc = vec![[0.0_f64; 3]; start.plan.n()];
    flock::spring_accelerations(&start.plan, &start.pos, &params, spacing, max_acc, &mut acc);
    let worst = acc
        .iter()
        .map(|a| super::vec3::len(*a) / max_acc)
        .fold(0.0_f64, f64::max);
    eprintln!("hub of 500 callers: worst spring acceleration {worst:.3} max_acc");
    assert!(
        worst <= 1.5 + 1e-9,
        "the graph contributed {worst:.3} max_acc before the generic rules"
    );
    assert!(
        worst > 1.4,
        "the cap is not even reached on a 500-caller hub ({worst:.3} max_acc), so this \
         subject does not exercise it"
    );

    // …and the flock that comes out of it is still a flock rather than two
    // balls: the hub's own subject, flown with the springs and without them,
    // spreads to within a few per cent of the same extent. The prototype's
    // failure is exactly the opposite — "two black balls and a few birds flung
    // across the frame on 800-pixel arcs" — so the springs-off run is the
    // reference the sprung one has to stay near.
    let furthest = |edge: f64| {
        flock::simulate(
            &features,
            seeds.noise(LAYER_FLOCK),
            &Params {
                w_edge: edge,
                ..params
            },
        )
        .pos
        .iter()
        .map(|p| super::vec3::len(*p) / flock::R0)
        .fold(0.0_f64, f64::max)
    };
    let (sprung, loose) = (furthest(params.w_edge), furthest(0.0));
    eprintln!(
        "hub of 500 callers: furthest bird {sprung:.2} initial radii with the springs, \
         {loose:.2} without"
    );
    assert!(
        sprung < loose * 1.25,
        "the springs flung a bird to {sprung:.2} initial radii against the springs-off \
         run's {loose:.2}"
    );
}

/// A subject shaped like the defect: one function called by `callers` others.
fn hub_features(callers: usize) -> Features {
    let mut features = raw_features(Subject {
        functions: callers + 1,
        wired: 0,
        cross: false,
        ..Subject::default()
    });
    features.code.call_edges = (1..=callers)
        .map(|from| CallEdge {
            #[allow(clippy::cast_possible_truncation)]
            from: from as u32,
            to: CallTarget::Function(0),
            count: 9,
        })
        .collect();
    features.code.call_edges.sort_by(CallEdge::canonical_cmp);
    features.finalize();
    features
}

// ---------------------------------------------------------------------------
// §12.3's three caps
// ---------------------------------------------------------------------------

/// §12.3's **20,000 birds**, driven across its own boundary, in the order it
/// names: (`instr_count` desc, `entry_va` asc).
///
/// The counts are literals — 20,001 and 20,000 — and not `MAX_BIRDS ± 1`, and
/// so are the assertions. A cap test whose subject is built *from* the cap
/// constant cannot fail when the constant moves, because both sides move
/// together; this one fails with `left: 20000, right: 19999` the moment
/// [`MAX_BIRDS`] is edited, which is the notice §12.3's row deserves.
///
/// Mutation: selecting by `entry_va` alone — the address order the sidecar
/// already carries, and therefore the easy mistake — fails with **"the flock
/// is §12.3's selection"** and a left-hand side that is the first 20,000
/// functions by address, because `instr_count` is deliberately not monotone in
/// the address here. Dropping the `entry_va` tie-break leaves 118 ties
/// unbroken on this subject and fails the same assertion.
#[test]
fn the_bird_cap_binds_at_20001_and_not_at_20000() {
    let over = functions(20_001);
    let under = functions(20_000);

    let (capped, over_bound) = flock::select_birds(&over);
    let (clear, under_bound) = flock::select_birds(&under);
    assert!(over_bound, "20,001 functions must bind the cap");
    assert!(!under_bound, "20,000 must not");
    assert_eq!(capped.len(), 20_000, "the cap is what flies");
    assert_eq!(
        clear.len(),
        20_000,
        "and so does the whole flock just under it"
    );

    // The set kept is the one §12.3's order names.
    let mut expected: Vec<u32> = (0..20_001_u32).collect();
    expected.sort_by(|&a, &b| {
        let (fa, fb) = (&over[a as usize], &over[b as usize]);
        fb.instr_count
            .cmp(&fa.instr_count)
            .then(fa.entry_va.cmp(&fb.entry_va))
    });
    expected.truncate(20_000);
    expected.sort_unstable();
    let disagreement = capped.iter().zip(expected.iter()).position(|(a, b)| a != b);
    assert!(
        disagreement.is_none() && capped.len() == expected.len(),
        "the flock is §12.3's selection: it first differs at index {:?}, where the plate has \
         {:?} and the order names {:?}",
        disagreement,
        disagreement.and_then(|index| capped.get(index)),
        disagreement.and_then(|index| expected.get(index))
    );

    // …and the order it flies in is the **address** order, whether or not the
    // cap bound, because the initial condition is the address space.
    assert!(capped.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(clear.windows(2).all(|pair| pair[0] < pair[1]));

    // The selection is a real permutation of the address order on this
    // subject — otherwise the assertion above would pass on a plate that never
    // sorted at all.
    let dropped: Vec<u32> = (0..20_001_u32).filter(|i| !capped.contains(i)).collect();
    assert_eq!(dropped.len(), 1);
    let lightest = over
        .iter()
        .map(|f| f.instr_count)
        .min()
        .expect("a function");
    let last_of_the_lightest = over
        .iter()
        .filter(|f| f.instr_count == lightest)
        .max_by_key(|f| f.entry_va)
        .expect("a function");
    assert_eq!(
        dropped[0], last_of_the_lightest.index,
        "the dropped bird is the last one §12.3's order names, not the last one in the file"
    );
    // The tie-break is doing work: this subject has 41 functions at the
    // minimum instruction count, so "the lightest" alone does not name one.
    let tied = over.iter().filter(|f| f.instr_count == lightest).count();
    eprintln!("bird cap: {tied} functions tie at the minimum instr_count of {lightest}");
    assert!(
        tied > 1,
        "no ties, so the entry_va tie-break is untested by this subject"
    );
}

/// §12.3's **65,536 springs**, driven across its own boundary, in the order it
/// names: (`count` desc, `from` asc, `to` asc).
///
/// Literal counts again, for the same reason.
///
/// # What "from asc, to asc" means on a canonical sidecar
///
/// The selection sorts on the endpoints' **`entry_va`s** rather than on their
/// indices. On any sidecar `finalize()` produced these are the same order —
/// §3.9 sorts functions by `entry_va` and *then* assigns the indices — so this
/// test asserts against the index form §12.3 spells and the code reads the VA
/// form, which is a property of the edge rather than of where the schema put
/// its endpoints. The assertion holds either way and the difference is only
/// reachable through a hand-edited sidecar.
///
/// Mutation: dropping the `count desc` key (keeping the sidecar's canonical
/// order and truncating) fails with **"the springs are §12.3's selection"**,
/// left-hand side the 65,536 lowest-addressed edges; reversing it to `count
/// asc` fails the same way. Dropping the re-sort into canonical order after
/// the cap leaves the kept set right and the *accumulation order* wrong, which
/// the last assertion catches.
#[test]
fn the_spring_cap_binds_at_65537_and_not_at_65536() {
    let over = dense_graph(65_537);
    let under = dense_graph(65_536);
    let birds: Vec<u32> = (0..over.code.functions.len() as u32).collect();
    let bird_of: Vec<u32> = birds.clone();

    let (capped, eligible, over_bound) = flock::select_springs(&over, &bird_of);
    let bird_of_under: Vec<u32> = (0..under.code.functions.len() as u32).collect();
    let (clear, _, under_bound) = flock::select_springs(&under, &bird_of_under);
    assert_eq!(eligible, 65_537);
    assert!(over_bound, "65,537 edges must bind the cap");
    assert!(!under_bound, "65,536 must not");
    assert_eq!(capped.len(), 65_536, "the cap is what pulls");
    assert_eq!(clear.len(), 65_536);

    // §12.3's order, spelled with the indices the table names.
    let expected: Vec<(u32, u32)> = {
        let mut ranked: Vec<(u32, u32, u32)> = over
            .code
            .call_edges
            .iter()
            .filter_map(|edge| match edge.to {
                CallTarget::Function(to) if to != edge.from => Some((edge.count, edge.from, to)),
                _ => None,
            })
            .collect();
        ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        ranked.truncate(65_536);
        ranked.sort_by(|a, b| a.1.cmp(&b.1).then(a.2.cmp(&b.2)));
        ranked.into_iter().map(|(_, from, to)| (from, to)).collect()
    };
    let got: Vec<(u32, u32)> = capped.iter().map(|s| (s.from, s.to)).collect();
    // Compared as a digest and a first disagreement rather than as two 65,536-
    // element vectors: a failing `assert_eq!` on those prints a megabyte and
    // says nothing a reader can act on.
    let disagreement = got.iter().zip(expected.iter()).position(|(a, b)| a != b);
    assert!(
        disagreement.is_none() && got.len() == expected.len(),
        "the springs are §12.3's selection: they first differ at index {:?}, where the plate \
         has {:?} and the order names {:?} ({} against {} springs)",
        disagreement,
        disagreement.and_then(|index| got.get(index)),
        disagreement.and_then(|index| expected.get(index)),
        got.len(),
        expected.len()
    );

    // …and they are accumulated in the sidecar's canonical order, capped or
    // not, so that capping changes *which* springs are summed and never the
    // order of the ones that survive.
    assert!(got.windows(2).all(|pair| pair[0] <= pair[1]));
    let clear_pairs: Vec<(u32, u32)> = clear.iter().map(|s| (s.from, s.to)).collect();
    assert!(clear_pairs.windows(2).all(|pair| pair[0] < pair[1]));

    // The weight is §7.15's `1 + ln(count)`, not the count.
    let heaviest = capped.iter().map(|s| s.weight).fold(f64::MIN, f64::max);
    assert!(
        (heaviest - (1.0 + libm::log(97.0))).abs() < 1e-12,
        "the heaviest spring weighs {heaviest}"
    );
}

/// A subject with `edges` distinct function→function call edges, in canonical
/// order, with counts that are **not** monotone in the endpoints — so §12.3's
/// `(count desc, …)` selection is a real permutation of the sidecar's order.
fn dense_graph(edges: usize) -> Features {
    let count = 300;
    let mut features = raw_features(Subject {
        functions: count,
        wired: 0,
        cross: false,
        ..Subject::default()
    });
    let mut call_edges = Vec::with_capacity(edges);
    'outer: for from in 0..count {
        for to in 0..count {
            if from == to {
                continue;
            }
            if call_edges.len() == edges {
                break 'outer;
            }
            #[allow(clippy::cast_possible_truncation)]
            call_edges.push(CallEdge {
                from: from as u32,
                to: CallTarget::Function(to as u32),
                count: 1 + ((from * 7919 + to * 104_729) % 97) as u32,
            });
        }
    }
    features.code.call_edges = call_edges;
    features.code.call_edges.sort_by(CallEdge::canonical_cmp);
    features
}

/// §12.3's **14 trail positions** are a *fixed count*, not a reported cap —
/// and the picture always draws a truncated history.
///
/// The trail is 14 on every render of every input, and the freeze clock's floor
/// is [`flock::MIN_STEPS`] = 24, so a flight always discards earlier positions.
/// That makes a `murmuration_trail` report a channel that fires on every PNG a
/// user can produce — §11.8.1 rule 3's own "a channel that always reports … is
/// vacuous" — so the plate reports two names and this test holds the *fact*
/// instead, which is what the streak's construction depends on: the walk back
/// from the head is a walk through a window, and if the window ever held the
/// whole flight the streak length would stop being a shutter.
///
/// Mutation: `MIN_STEPS` at 12 — below the trail — fails the floor assertion
/// with `left: 12, right: 24`, and the 12-step flock then reports
/// `trail_truncated == false`, which is the condition under which the trail
/// would stop being a fixed count.
#[test]
fn the_trail_is_a_fixed_count_and_the_flight_always_outruns_it() {
    let features = features_for(Subject::default());
    let census = describe(&features, &opts_at(512), &Params::SHIPPED);
    assert_eq!(census.trail, 14, "§12.3's trail depth");
    assert_eq!(TRAIL, 14);
    assert_eq!(
        flock::MIN_STEPS,
        24,
        "the freeze clock's floor is what keeps the trail truncated"
    );
    assert!(flock::MIN_STEPS as usize > TRAIL);
    assert!(census.steps > 14, "the flight is {} steps", census.steps);
    assert!(census.trail_truncated);

    // …on every bird count the clock can produce, from one function to the cap.
    for n in [1_usize, 2, 40, 327, 4_265, 20_000] {
        let steps = Params::SHIPPED.steps_for(n);
        assert!(
            steps as usize > TRAIL,
            "{n} birds fly {steps} steps, which the 14-position trail would hold whole"
        );
    }

    // The flock really does retain exactly 14 positions per bird, and they are
    // the *last* 14 — the head is the freeze position.
    let swarm = fly(Subject::default(), &Params::SHIPPED);
    assert_eq!(swarm.trail, 14);
    assert_eq!(swarm.trail_pos.len(), swarm.n * 14);
    for bird in 0..swarm.n {
        let (head, frozen) = (swarm.trail_pos[bird * 14 + 13], swarm.pos[bird]);
        assert!(
            head.iter()
                .zip(frozen.iter())
                .all(|(a, b)| a.to_bits() == b.to_bits()),
            "the head of bird {bird}'s trail is {head:?}, not its frozen position {frozen:?}"
        );
    }

    // And no cap is reported for it, on a subject that reports nothing else.
    assert!(
        census.caps().is_empty(),
        "an ordinary subject binds no cap: {:?}",
        census.caps().names()
    );
}

/// §7.4.4's `exeviz:caps`: the caps that bound, in §12.3's **row order**
/// (birds, then springs), and nothing that did not bind.
///
/// Mutation: replacing `record_if(bound, ..)` with `record(..)` makes the
/// ordinary subject report both and fails the `is_empty` assertion; swapping
/// the two lines fails the order assertion with `["murmuration_springs",
/// "murmuration_birds"]`, which is a legal §12.3 row for some other plate and
/// not for this one. Adding the trail back as a third name fails the first
/// assertion too, which is the guard against re-growing the vacuous channel.
#[test]
fn the_caps_are_reported_in_the_designs_row_order_and_only_when_bound() {
    let quiet = features_for(Subject::default());
    assert!(
        describe(&quiet, &opts_at(2048), &Params::SHIPPED)
            .caps()
            .is_empty(),
        "an ordinary subject binds neither data cap, and the trail is a fixed count: {:?}",
        describe(&quiet, &opts_at(2048), &Params::SHIPPED)
            .caps()
            .names()
    );

    let mut both = dense_graph(65_537);
    both.code.functions = functions(20_001);
    let census = describe(&both, &opts_at(2048), &Params::SHIPPED);
    assert!(census.birds_capped && census.springs_capped);
    assert_eq!(
        census.caps().names(),
        [CAP_BIRDS, CAP_SPRINGS],
        "§12.3's row order is birds then springs"
    );

    // …and each alone, so the report is not two names that always travel
    // together.
    let mut birds_only = raw_features(Subject {
        functions: 20_001,
        wired: 0,
        cross: false,
        ..Subject::default()
    });
    birds_only.code.call_edges.clear();
    assert_eq!(
        describe(&birds_only, &opts_at(2048), &Params::SHIPPED)
            .caps()
            .names(),
        [CAP_BIRDS]
    );
    let springs_only = dense_graph(65_537);
    assert_eq!(
        describe(&springs_only, &opts_at(2048), &Params::SHIPPED)
            .caps()
            .names(),
        [CAP_SPRINGS]
    );
}

/// §12.3's size obligation: this plate's cap report is a function of
/// `Features` **alone**, so its 512² and 2048² provenance rows agree by
/// construction and it declares no `CAP_SIZE_WITNESSES` entry.
///
/// > a plate whose report can differ between two canvas sizes must have
/// > provenance goldens at every size where the answer differs.
///
/// Mutation: making a cap depend on `opts.size` — `springs_capped &&
/// opts.size > 512`, say — fails here with `left: CapReport { bound: [] }`
/// against `right: CapReport { bound: ["murmuration_springs"] }`, which is
/// exactly the condition that would oblige a witness row.
#[test]
fn the_cap_report_does_not_depend_on_the_canvas_size() {
    for features in [
        features_for(Subject::default()),
        dense_graph(65_537),
        features_for(Subject {
            functions: 40,
            wired: 30,
            ..Subject::default()
        }),
    ] {
        let small = describe(&features, &opts_at(512), &Params::SHIPPED);
        let large = describe(&features, &opts_at(8192), &Params::SHIPPED);
        assert_eq!(small.caps(), large.caps());
        assert_eq!(
            (small.birds, small.springs, small.steps),
            (large.birds, large.springs, large.steps)
        );
    }
}

/// §11.8.1 rule 3's other half, for the two caps that *can* bind but do not on
/// anything the golden set renders: a subject **denser than any committed
/// fixture** leaves both with room, and the test says how much.
///
/// The name says "past any committed fixture" rather than "on the densest
/// committed parameters", because the subject is synthetic: 4,265 functions and
/// 8,934 edges — `bat`'s shape, the densest dogfood subject — against the
/// corpus's densest 312 functions. The committed half is
/// `every_fixture_flies_a_flock_and_leaves_both_caps_clear` in
/// `murmuration_corpus.rs`, which drives the real analysis.
#[test]
fn the_caps_stay_clear_at_a_density_past_any_committed_fixture() {
    let features = features_for(Subject {
        functions: 4_265,
        wired: 3_000,
        fanout: 2,
        ..Subject::default()
    });
    let census = describe(&features, &opts_at(2048), &Params::SHIPPED);
    #[allow(clippy::cast_precision_loss)]
    let birds = 100.0 * census.birds as f64 / MAX_BIRDS as f64;
    #[allow(clippy::cast_precision_loss)]
    let springs = 100.0 * census.springs as f64 / MAX_SPRINGS as f64;
    eprintln!(
        "caps at bat's density: birds {birds:.1}% of 20,000, springs {springs:.1}% of 65,536"
    );
    assert!(
        birds < 90.0 && springs < 90.0,
        "birds at {birds:.0}% and springs at {springs:.0}% of their caps"
    );
    assert!(!census.birds_capped && !census.springs_capped);
}

// ---------------------------------------------------------------------------
// Determinism: the summation order *is* the result
// ---------------------------------------------------------------------------

/// **The neighbour search's order is fixed, and it is the right set.**
///
/// §7.15: "Neighbour search is a uniform 3-D grid built by counting sort, so
/// buckets are in ascending bird index and iteration order is fixed." Both
/// halves are asserted, because they defend different failures: a grid that
/// returned the wrong *set* would be a physics bug, and one that returned the
/// right set in a varying *order* would be a determinism bug that no picture
/// shows until two machines disagree.
///
/// Mutations: inserting into the counting-sort buckets in descending index —
/// one `.rev()` on the key loop — leaves the *set* identical and fails **both**
/// order assertions: the direct per-bucket check with `"a bucket is not in
/// ascending bird index: [295, 225, 208]"`, and the flattened walk's with
/// `"the walk has 207 descending runs"`. Both are here because the second is a
/// **proxy** — it bounds descending runs by the 27 cells the walk crosses,
/// which bites on this subject only because the buckets are large — and the
/// first is the property itself. Walking only the bird's own cell instead of the 27 around it
/// fails the set assertion, `"bird 4 is within the radius of 0 and the grid
/// did not return it"`.
///
/// One thing that is **not** a mutation, measured: dropping the `+ 3` margin
/// on the grid's dimensions to `+ 1` changes nothing here, because
/// `Grid::coord` clamps a coordinate into range and the boundary cells then
/// hold the birds that would have fallen outside. The margin is slack, not a
/// correctness condition, and saying otherwise would be a stale citation.
#[test]
fn the_neighbour_grid_is_a_counting_sort_in_ascending_bird_index() {
    let swarm = fly(
        Subject {
            functions: 300,
            wired: 200,
            ..Subject::default()
        },
        &Params::SHIPPED,
    );
    let radius = swarm.spacing * Params::SHIPPED.r_coh;

    for probe in [0_usize, 1, 7, 150, 299] {
        let walk = flock::grid_probe::neighbours(radius, &swarm.pos, swarm.pos[probe]);
        // Within one cell the order is ascending; across cells it is the fixed
        // z, y, x sweep. What is asserted is the whole walk's determinism —
        // the same sequence, every run — plus ascending order inside each of
        // the 27 buckets, which is what the counting sort buys.
        let again = flock::grid_probe::neighbours(radius, &swarm.pos, swarm.pos[probe]);
        assert_eq!(walk, again, "the walk is not reproducible");
        // What the counting sort actually promises, checked directly: every
        // bucket is in ascending bird index.
        for bucket in flock::grid_probe::buckets(radius, &swarm.pos) {
            assert!(
                bucket.windows(2).all(|pair| pair[0] < pair[1]),
                "a bucket is not in ascending bird index: {bucket:?}"
            );
        }
        // …and the flattened walk, as a second reading of the same property:
        // the 27-cell sweep can only descend where it crosses a cell boundary.
        let mut runs = 1;
        for pair in walk.windows(2) {
            if pair[1] < pair[0] {
                runs += 1;
            }
        }
        assert!(
            runs <= 27,
            "the walk has {runs} descending runs, so a bucket is not sorted"
        );

        // The set the walk covers holds every true neighbour within the
        // radius: a 27-cell walk over cells of one radius cannot miss one.
        let brute: Vec<usize> = (0..swarm.n)
            .filter(|&j| {
                let d = super::vec3::sub(swarm.pos[j], swarm.pos[probe]);
                super::vec3::dot(d, d) <= radius * radius
            })
            .collect();
        let mut found: Vec<usize> = walk.clone();
        found.sort_unstable();
        found.dedup();
        for j in &brute {
            assert!(
                found.contains(j),
                "bird {j} is within the radius of {probe} and the grid did not return it"
            );
        }
        assert!(
            walk.len() >= brute.len(),
            "the walk returned fewer birds than there are neighbours"
        );
    }
}

/// The grid's per-axis bound is a **memory** bound and not a behaviour, and no
/// flock the containment allows comes near it.
///
/// The count array is `dim³` `u32`s, so an unbounded axis is an unbounded
/// allocation on a hostile input; at 128 cells the ceiling is 8.4 MB. The
/// question this test answers is whether the bound ever *clamps*, because a
/// clamped axis piles distant birds into an edge cell and changes the physics.
///
/// Mutation: dropping the bound to 8 clamps every axis and fails with `"the
/// grid clamped at [8, 8, 8], so a bird's neighbourhood is not its
/// neighbourhood"` — which is the assertion's shape as well as its value: it
/// compares the measured dimensions against the bound itself, and a clamped
/// axis reports *exactly* the bound, so the check cannot be satisfied by
/// moving the constant.
#[test]
fn the_neighbour_grid_never_clamps_on_a_flock_containment_allows() {
    let mut worst = [0_i64; 3];
    for functions in [40_usize, 300, 900, 2_400] {
        let swarm = fly(
            Subject {
                functions,
                wired: functions * 2 / 3,
                ..Subject::default()
            },
            &Params::SHIPPED,
        );
        let radius = swarm.spacing * Params::SHIPPED.r_coh;
        let dimensions = flock::grid_probe::dimensions(radius, &swarm.pos);
        for axis in 0..3 {
            worst[axis] = worst[axis].max(dimensions[axis]);
        }
    }
    eprintln!(
        "grid: worst dimensions over four flock sizes {worst:?} of {}",
        flock::MAX_GRID_DIM
    );
    // Strictly below the bound: a clamped axis reports *exactly* the bound, so
    // this fires whatever the bound is set to — including when it is set low
    // enough to clamp, which is the mutation.
    assert!(
        worst.iter().all(|&d| d < flock::MAX_GRID_DIM),
        "the grid clamped at {worst:?}, so a bird's neighbourhood is not its neighbourhood"
    );
    assert_eq!(flock::MAX_GRID_DIM, 128, "the bound this plate ships");
}

/// **Every indexed draw has its own index** (§6.3).
///
/// An index is a name: two quantities that ask for the same one get the same
/// number. The prototype's ranges collided in two places (see [`seeding`]), so
/// this walks the whole reachable space — five wind modes × 16 slots, the
/// swirl, the shear, the glow, and the first and last of 20,000 birds × 8
/// slots — and asserts every index is distinct.
///
/// Mutation: restoring the prototype's arithmetic for the wind (`mode × 7 +
/// slot`) fails with a duplicate at index 11 (mode 0 slot 11 against mode 1
/// slot 4); restoring `bird × 4 + 101` fails with a duplicate at 201.
#[test]
fn every_noise_draw_has_its_own_index() {
    use super::seeding::{Draw, BIRD_SLOTS, WIND_SLOTS};

    let mut indices: Vec<u64> = Vec::new();
    for mode in 0..flock::WIND_MODES {
        for slot in 0..WIND_SLOTS {
            indices.push(Draw::Wind { mode, slot }.index());
        }
    }
    for slot in 0..3 {
        indices.push(Draw::Swirl { slot }.index());
    }
    for slot in 0..6 {
        indices.push(Draw::Shear { slot }.index());
    }
    for slot in 0..2 {
        indices.push(Draw::Glow { slot }.index());
    }
    for bird in [0_u64, 1, 2, 19_998, 19_999] {
        for slot in 0..BIRD_SLOTS {
            indices.push(Draw::Bird { bird, slot }.index());
        }
    }
    let before = indices.len();
    indices.sort_unstable();
    indices.dedup();
    assert_eq!(
        indices.len(),
        before,
        "two draws share an index, so two quantities share a number"
    );
    // …and the bird range really is above every field range, for every bird
    // the cap allows.
    assert!(
        Draw::Bird { bird: 0, slot: 0 }.index()
            > Draw::Glow { slot: 1 }
                .index()
                .max(Draw::Shear { slot: 5 }.index())
                .max(Draw::Wind { mode: 4, slot: 15 }.index())
    );
    // …and it cannot wrap for any bird count a sidecar can carry.
    assert!(
        Draw::Bird {
            bird: u64::from(u32::MAX),
            slot: 7
        }
        .index()
            < u64::MAX
    );
}

/// The plate is a pure function of its sidecar (§10, invariant B1's
/// consequence): two renders of one `Features` are byte-identical, and so are
/// the flock and its shape.
///
/// This is the in-process half; §11.4's harness is the cross-process one, and
/// on this plate it is a real test rather than a formality — a 3-D simulation
/// of thousands of birds over hundreds of steps has one summation order and
/// every one of them has to be the same twice.
#[test]
fn the_plate_is_a_pure_function_of_its_sidecar() {
    let features = features_for(Subject::default());
    let opts = opts_at(512);
    let first = Murmuration.render(&features, &opts).expect("it renders");
    let second = Murmuration.render(&features, &opts).expect("it renders");
    assert_eq!(first.pixmap.data(), second.pixmap.data());
    assert_eq!(first.caps, second.caps);

    let a = fly(Subject::default(), &Params::SHIPPED);
    let b = fly(Subject::default(), &Params::SHIPPED);
    assert_eq!(a.pos, b.pos, "two flights of one flock diverged");
    assert_eq!(a.vel, b.vel);
    assert_eq!(a.trail_pos, b.trail_pos);

    // …and a *different* sidecar is a different picture, so the equality above
    // is not the plate ignoring its input.
    let other = features_for(Subject {
        functions: 401,
        ..Subject::default()
    });
    let different = Murmuration.render(&other, &opts).expect("it renders");
    assert_ne!(first.pixmap.data(), different.pixmap.data());
}

// ---------------------------------------------------------------------------
// The air: seeded in v1, and not derived
// ---------------------------------------------------------------------------

/// **The wind is seeded in v1 and reads no `Features` field but the
/// fingerprint** (§7.15).
///
/// > The prototype's five shear-wave modes take their directions and
/// > wavelengths from the `"sky"` layer seed: deterministic and
/// > binary-specific, but not *meaningful* … It is going back out, for a reason
/// > that is about process rather than about the idea: **v1 ships what has been
/// > rendered.**
///
/// §7.15 specifies the derived form in full — resample `values_q` to 512,
/// detrend, real DFT to 256 bins, five largest `|X_k|`, `L(k) = clamp(2·r₀/k,
/// 0.4·r₀, 4·r₀)`, amplitude from the MAD, no wind at all when the curve is
/// flat — and marks it a later `PLATE_VERSION` event. This is the guard that
/// says nobody has started: two sidecars that differ **only** in
/// `bytes.entropy_curve` fly identically, which is false the moment any part
/// of that derivation is wired in.
///
/// Mutation: multiplying the wind amplitude by `1 + max(values_q)/512` — the
/// smallest piece of the specified derivation, and the one that looks most
/// harmless — fails here with **"400 of 400 birds moved when only the entropy
/// curve changed"**.
#[test]
fn the_air_is_seeded_and_reads_no_curve() {
    let flat = features_for(Subject {
        curve_salt: 0,
        ..Subject::default()
    });
    let salted = features_for(Subject {
        curve_salt: 7,
        ..Subject::default()
    });
    assert_ne!(
        flat.bytes.entropy.values_q, salted.bytes.entropy.values_q,
        "the two subjects have the same curve, so this test compares nothing"
    );
    assert_eq!(
        flat.identity.fingerprint, salted.identity.fingerprint,
        "the two subjects have different fingerprints, which reseeds everything"
    );

    let seeds = PlateSeeds::from_features(ID, &flat).expect("a fingerprint");
    let a = flock::simulate(&flat, seeds.noise(LAYER_FLOCK), &Params::SHIPPED);
    let b = flock::simulate(&salted, seeds.noise(LAYER_FLOCK), &Params::SHIPPED);
    let moved = a
        .pos
        .iter()
        .zip(b.pos.iter())
        .filter(|(x, y)| {
            x.iter()
                .zip(y.iter())
                .any(|(a, b)| a.to_bits() != b.to_bits())
        })
        .count();
    assert_eq!(
        moved, 0,
        "{moved} of {} birds moved when only the entropy curve changed — the air is being \
         derived, which is a PLATE_VERSION event (§7.15)",
        a.n
    );

    // The whole picture, not just the flock: the sky's glow is seeded too.
    let opts = opts_at(512);
    let one = Murmuration.render(&flat, &opts).expect("it renders");
    let two = Murmuration.render(&salted, &opts).expect("it renders");
    assert_eq!(one.pixmap.data(), two.pixmap.data());
}

/// The initial condition **is the address space** (§7.15).
///
/// > Birds are laid along a single heading with position proportional to their
/// > **rank in address order**, plus a bounded offset … so the flock starts as
/// > one coherent stream whose internal ordering *is* the address space, and
/// > file neighbours begin as flight neighbours.
///
/// The measurement is the correlation between a bird's rank in address order
/// and its position along the heading: **0.9402** as shipped — exactly 1.0
/// before the jitter, which is bounded at 0.42 r₀ against a stream 1.9 r₀
/// long.
///
/// Mutation: laying the birds by `instr_count` rank instead — which is the
/// order the cap selects in, and therefore the plausible mistake — drops the
/// rank↔position correlation to **−0.0336**, and the test says so by name.
#[test]
fn the_initial_condition_is_the_address_space() {
    let features = features_for(Subject::default());
    let seeds = PlateSeeds::from_features(ID, &features).expect("a fingerprint");
    let start = flock::start(&features, seeds.noise(LAYER_FLOCK), &Params::SHIPPED);
    let heading = super::vec3::norm([0.86, 0.16, 0.48]);

    let along: Vec<f64> = start
        .pos
        .iter()
        .map(|p| super::vec3::dot(*p, heading))
        .collect();
    let n = along.len();
    let correlation = {
        #[allow(clippy::cast_precision_loss)]
        let count = n as f64;
        #[allow(clippy::cast_precision_loss)]
        let mean_rank = (count - 1.0) / 2.0;
        let mean_along = along.iter().sum::<f64>() / count;
        let (mut cov, mut var_rank, mut var_along) = (0.0, 0.0, 0.0);
        for (rank, value) in along.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let dr = rank as f64 - mean_rank;
            let dv = value - mean_along;
            cov += dr * dv;
            var_rank += dr * dr;
            var_along += dv * dv;
        }
        cov / (var_rank * var_along).sqrt()
    };
    eprintln!("initial condition: rank↔position correlation {correlation:.4}");
    assert!(
        correlation > 0.90,
        "the stream's ordering is not the address space: {correlation:.4}"
    );

    // …and the flock really is one stream rather than a ball: its extent along
    // the heading is several times its extent across.
    let across: Vec<f64> = start
        .pos
        .iter()
        .map(|p| {
            let along = super::vec3::scale(heading, super::vec3::dot(*p, heading));
            super::vec3::len(super::vec3::sub(*p, along))
        })
        .collect();
    let span = along.iter().copied().fold(f64::MIN, f64::max)
        - along.iter().copied().fold(f64::MAX, f64::min);
    let width = 2.0 * across.iter().copied().fold(f64::MIN, f64::max);
    assert!(
        span > width,
        "the initial cloud is {span:.1} long and {width:.1} across — not a stream"
    );
}

// ---------------------------------------------------------------------------
// The photograph
// ---------------------------------------------------------------------------

/// A flock and the camera fitted to it.
fn photograph(
    subject: Subject,
    params: &Params,
    look: &Look,
    size: u32,
) -> (flock::Flock, view::View) {
    let features = features_for(subject);
    let seeds = PlateSeeds::from_features(ID, &features).expect("a fingerprint");
    let swarm = flock::simulate(&features, seeds.noise(LAYER_FLOCK), params);
    let view = view::View::fit(&swarm, look.framing(), size, tilt_deg(&features, look));
    (swarm, view)
}

/// The mean on-screen streak length, in output pixels, and the on-screen mean
/// spacing it is quoted against.
fn streak_lengths(swarm: &flock::Flock, view: &view::View, look: &Look) -> (f64, f64) {
    #[allow(clippy::cast_precision_loss)]
    let ss = photo::SS as f64;
    let spacing_px = swarm.spacing * view.scale() * ss;
    let mean_speed = swarm.mean_speed();
    let mut total = 0.0;
    for bird in 0..swarm.n {
        let (points, _, _) =
            photo::streak_of(swarm, view, look, bird, spacing_px, mean_speed).expect("a streak");
        let mut length = 0.0;
        for pair in points.windows(2) {
            let (dx, dy) = (pair[1].0 - pair[0].0, pair[1].1 - pair[0].1);
            length += (dx * dx + dy * dy).sqrt();
        }
        total += length / ss;
    }
    #[allow(clippy::cast_precision_loss)]
    (total / swarm.n as f64, spacing_px / ss)
}

/// **§7.2.3 tier 1, on the family this plate is cited for.**
///
/// > murmuration quotes every radius in units of the flock's mean spacing
/// > `(4/3·π·r₀³/n)^(1/3)` and every streak in units of on-screen spacing
///
/// Two flocks eight times apart in population are photographed at one canvas
/// size, and the streak is measured twice: in **pixels**, where it must differ
/// (a denser flock is drawn with smaller marks), and in **on-screen
/// spacings**, where it must not (both obey one rule at their own scale).
///
/// The canvas-unit alternative is the counterfactual the ratio measures
/// directly: had the streak been quoted in pixels, the first column would be
/// equal and the second would differ by the same factor. Measured, **the pixel
/// lengths differ by 2.05× (74.39 px against 36.24 px) and the gauged lengths
/// agree to 2.8% (0.8675 against 0.8922 spacings)**.
///
/// Mutation: quoting the streak as a canvas-unit length of the same magnitude
/// — `0.95 × 60 px × speed ratio` — fails with **"the two flocks are drawn
/// with marks of the same pixel size (1.27×), so the gauge is not doing
/// anything here"**, which is the counterfactual arriving as a test failure.
#[test]
fn every_mark_is_quoted_against_the_flocks_own_spacing() {
    let look = Look::SHIPPED;
    let small = Subject {
        functions: 300,
        wired: 180,
        ..Subject::default()
    };
    let large = Subject {
        functions: 2_400,
        wired: 1_440,
        ..Subject::default()
    };
    let (sa, va) = photograph(small, &Params::SHIPPED, &look, 2048);
    let (sb, vb) = photograph(large, &Params::SHIPPED, &look, 2048);
    let (streak_a, spacing_a) = streak_lengths(&sa, &va, &look);
    let (streak_b, spacing_b) = streak_lengths(&sb, &vb, &look);
    let gauged_a = streak_a / spacing_a;
    let gauged_b = streak_b / spacing_b;
    eprintln!(
        "gauge: {} birds streak {streak_a:.2} px over spacing {spacing_a:.2} px = \
         {gauged_a:.4}; {} birds streak {streak_b:.2} px over spacing {spacing_b:.2} px = \
         {gauged_b:.4}",
        sa.n, sb.n
    );
    let pixel_ratio = (streak_a / streak_b).max(streak_b / streak_a);
    let gauged_ratio = (gauged_a / gauged_b).max(gauged_b / gauged_a);
    assert!(
        pixel_ratio > 1.5,
        "the two flocks are drawn with marks of the same pixel size ({pixel_ratio:.2}×), so \
         the gauge is not doing anything here"
    );
    assert!(
        gauged_ratio < 1.05,
        "the streak is not the same fraction of the spacing at two flock sizes: \
         {gauged_ratio:.3}×"
    );
    // …and the constant it holds is the one §7.15 names, within the speed
    // ratio's own spread.
    assert!(
        (gauged_a - look.streak_frac).abs() < 0.35 * look.streak_frac,
        "the mean streak is {gauged_a:.3} spacings against a nominal {}",
        look.streak_frac
    );
}

/// **The ±0.5-code dither, and the LUT read that makes it do anything**
/// (§7.15, §7.2.1 corollary 1's exempt ground texture).
///
/// The prototype indexed a 512-entry LUT of **8-bit** sRGB with a truncated
/// index and wrote the byte, so every sky pixel was an integer code — and
/// `round(code + d)` for `d ∈ [−0.5, 0.5)` is `code`. The dither moved **3** of
/// 262,144 pixels of the thing it exists for — the three whose fractional code
/// lands exactly on a rounding boundary — which is zero to two significant
/// figures and is not zero.
///
/// Two measurements, on a sky with no birds in it at 512²: how many pixels the
/// dither moves with the LUT read as this plate reads it (interpolated, in
/// linear light), and how many it moves with the prototype's quantised read —
/// which is in the suite as [`SkyLook::quantised_lut`] rather than described.
///
/// Measured: **14,642 of 262,144 pixels** through the interpolated LUT, and
/// **3** through the quantised one — 5.6% against 0.001%.
///
/// Mutation: this *is* the mutation, and the quantised column is what it does.
#[test]
fn the_dither_moves_the_sky_a_quantised_lut_would_not() {
    // A sidecar with no functions, so what is measured is the **sky** and not
    // the flock: an inked pixel is not an integer code either way, and it
    // would put the flock's own dithering into the control's column.
    let features = {
        let mut empty = raw_features(Subject::default());
        empty.code.functions.clear();
        empty.code.call_edges.clear();
        empty.finalize();
        empty
    };
    let opts = opts_at(512);
    let ground = |sky: SkyLook| {
        let look = Look {
            sky,
            ..Look::SHIPPED
        };
        render_tuned(&features, &opts, &Params::SHIPPED, &look)
            .expect("it renders")
            .pixmap
    };
    let moved = |a: &tiny_skia::Pixmap, b: &tiny_skia::Pixmap| -> usize {
        a.pixels()
            .iter()
            .zip(b.pixels().iter())
            .filter(|(x, y)| x != y)
            .count()
    };

    let interpolated = SkyLook::SHIPPED;
    let quantised = SkyLook {
        quantised_lut: true,
        ..SkyLook::SHIPPED
    };
    let off = |sky: SkyLook| SkyLook {
        dither: false,
        ..sky
    };

    let shipped_moved = moved(&ground(interpolated), &ground(off(interpolated)));
    let quantised_moved = moved(&ground(quantised), &ground(off(quantised)));
    let total = 512 * 512;
    eprintln!(
        "dither: moves {shipped_moved} of {total} pixels through the interpolated LUT, \
         {quantised_moved} through the prototype's quantised one"
    );
    assert!(
        shipped_moved > total / 100,
        "the dither moved {shipped_moved} of {total} pixels, so it is not dithering"
    );
    assert!(
        quantised_moved * 100 < shipped_moved,
        "the quantised control moved {quantised_moved} pixels, which is not the inert \
         channel it is a control for"
    );
}

/// **The no-clip guard, padded by the streak** (§7.15).
///
/// > a hard no-clip guard — padded by the longest a streak can be, not just by
/// > head positions — slides the frame so the full extent stays inside a 0.86
/// > box
///
/// The measurement is against the plate's **own ground** (§11.8.1 rule 6): a
/// pixel is ink when it is two or more codes of luminance from the same pixel
/// of [`render_ground`], which cancels the gradient, the glow and the dither
/// exactly rather than estimating them.
///
/// **Measured**, over §11.8.1 rule 5's sweep of the subject axis — 40, 400 and
/// 2,400 birds — with the unpadded control flown beside every row:
///
/// | birds | shipped | `pad_streaks: false` |
/// |---|---|---|
/// | 40 | 15.4% | 4.7% |
/// | 400 | 10.9% | 6.6% |
/// | 2,400 | 9.4% | 6.6% |
///
/// The control costs two thirds of the margin on the sparse subject and is
/// still inside the frame here, because none of these three has a stray bird
/// far enough out for the *hard* guard to be the binding constraint. Where it
/// is, the difference is the frame:
/// `no_fixture_flies_a_flock_through_the_frame_edge` in
/// `murmuration_corpus.rs` measures **2.7% against 0.0%** on
/// `elf64-x86_64-dyn.elf`, and 0.0% means ink on the edge pixel.
#[test]
fn no_ink_reaches_the_frame_edge() {
    for subject in [
        Subject::default(),
        Subject {
            functions: 40,
            wired: 30,
            ..Subject::default()
        },
        Subject {
            functions: 2_400,
            wired: 1_440,
            ..Subject::default()
        },
    ] {
        let features = features_for(subject);
        let opts = opts_at(512);
        let ground = render_ground(&features, &opts).expect("the ground renders");
        let plate = Murmuration.render(&features, &opts).expect("it renders");
        let closest = closest_ink_to_the_edge(&plate.pixmap, &ground.pixmap, 512);
        let unpadded = render_tuned(
            &features,
            &opts,
            &Params::SHIPPED,
            &Look {
                pad_streaks: false,
                ..Look::SHIPPED
            },
        )
        .expect("the control renders");
        let control = closest_ink_to_the_edge(&unpadded.pixmap, &ground.pixmap, 512);
        eprintln!(
            "no-clip: {} birds, closest ink {:.1}% from an edge; unpadded control {:.1}%",
            subject.functions,
            100.0 * closest,
            100.0 * control
        );
        assert!(
            closest > 0.03,
            "{} birds: ink at {:.1}% from an edge, inside the guard's own margin",
            subject.functions,
            100.0 * closest
        );
    }
}

/// The distance from the nearest inked pixel to the nearest frame edge, as a
/// fraction of the canvas.
fn closest_ink_to_the_edge(
    plate: &tiny_skia::Pixmap,
    ground: &tiny_skia::Pixmap,
    size: u32,
) -> f64 {
    let luma = |pixmap: &tiny_skia::Pixmap, x: u32, y: u32| -> f64 {
        let pixel = pixmap.pixels()[(y * size + x) as usize].demultiply();
        0.2126 * f64::from(pixel.red())
            + 0.7152 * f64::from(pixel.green())
            + 0.0722 * f64::from(pixel.blue())
    };
    let mut closest = u32::MAX;
    for y in 0..size {
        for x in 0..size {
            if (luma(plate, x, y) - luma(ground, x, y)).abs() >= 2.0 {
                let edge = x.min(y).min(size - 1 - x).min(size - 1 - y);
                closest = closest.min(edge);
            }
        }
    }
    if closest == u32::MAX {
        return 1.0;
    }
    f64::from(closest) / f64::from(size)
}

/// **The camera is the flock's own covariance, signed by its own skew**
/// (§7.15's framing, §7.2.2's authored rule).
///
/// Three things are asserted, and they are three different mechanisms sharing
/// one measurement pass because they are one construction:
///
/// * the two screen axes carry **more variance than the depth axis** — the
///   swarm is seen broadside and never end-on;
/// * the frame is orthonormal and right-handed, so the picture is not
///   mirrored;
/// * both screen axes are **skew-positive** after signing, which is what puts
///   the massive end low-left and the thin end streaming up-right on every
///   subject.
///
/// Mutation: `skew_signed: false` — the prototype's tenth failure, eigenvector
/// signs left to arithmetic — is in the suite as a `Look` switch and flown by
/// this test, and on this subject it leaves **both** screen axes negative
/// (skew −0.0711 and −0.8958 against the shipped +0.0711 and +0.8958): the
/// same picture, rotated 180°, with the mass in the top right.
#[test]
fn the_camera_is_the_flocks_own_covariance_signed_by_skew() {
    let (swarm, view) = photograph(Subject::default(), &Params::SHIPPED, &Look::SHIPPED, 2048);
    let [right, up, forward] = view.axes();
    let centroid = view.centroid();

    let variance = |axis: super::vec3::V3| -> f64 {
        let mut total = 0.0;
        for p in &swarm.pos {
            let t = super::vec3::dot(super::vec3::sub(*p, centroid), axis);
            total += t * t;
        }
        #[allow(clippy::cast_precision_loss)]
        let n = swarm.n as f64;
        total / n
    };
    let (vr, vu, vf) = (variance(right), variance(up), variance(forward));
    eprintln!("camera: variance right {vr:.1}, up {vu:.1}, forward {vf:.1}");
    assert!(
        vf < vr && vf < vu,
        "the depth axis carries more variance than a screen axis: the flock is seen end-on"
    );

    // Orthonormal and right-handed.
    for (a, b) in [(right, up), (right, forward), (up, forward)] {
        assert!(super::vec3::dot(a, b).abs() < 1e-9);
    }
    for axis in [right, up, forward] {
        assert!((super::vec3::len(axis) - 1.0).abs() < 1e-9);
    }
    assert!(
        super::vec3::dot(super::vec3::cross(right, up), forward) > 0.0,
        "the camera frame is left-handed, so the picture is mirrored"
    );

    // Signed by skew.
    let skew_right = view::skew(&swarm.pos, centroid, right);
    let skew_up = view::skew(&swarm.pos, centroid, up);
    eprintln!("camera: skew right {skew_right:+.4}, up {skew_up:+.4}");
    assert!(
        skew_right >= 0.0 && skew_up >= 0.0,
        "the skew rule did not fire"
    );

    let unsigned = Look {
        skew_signed: false,
        ..Look::SHIPPED
    };
    let (unsigned_swarm, unsigned_view) =
        photograph(Subject::default(), &Params::SHIPPED, &unsigned, 2048);
    let [ur, uu, _] = unsigned_view.axes();
    let unsigned_centroid = unsigned_view.centroid();
    let control = (
        view::skew(&unsigned_swarm.pos, unsigned_centroid, ur),
        view::skew(&unsigned_swarm.pos, unsigned_centroid, uu),
    );
    eprintln!(
        "camera: unsigned control skew {:+.4}, {:+.4}",
        control.0, control.1
    );
    assert!(
        control.0 < 0.0 || control.1 < 0.0,
        "the unsigned control happens to agree with the rule on this subject, so it is not \
         a control: {control:?}"
    );
}

/// Every colour this plate can draw is inside sRGB **without** the gamut
/// mapper having to pull it there (§7.4.2, §7.2.5's print-proof discipline) —
/// and the sky's hue arc does not pass through green.
///
/// An anchor that needs mapping is drawn desaturated, so the value signed off
/// in print is not the value drawn. This plate's palette is a fixed dusk
/// gradient and three slab inks, so the whole reachable set is enumerable and
/// is enumerated — **through `sky::ramp`, the function the LUT itself is built
/// from**. The first version of this test built its own copy of the three
/// stops, which made it a guard on a palette nothing drew: review put the
/// zenith's chroma at 0.26 (an order of magnitude out of gamut), turned the
/// middle stop green, and deleted the middle stop outright, and all 31 tests
/// passed each time.
///
/// # The green arc, which is §7.15's own named failure
///
/// > A straight Oklch blue→gold sky runs its short hue arc through green and
/// > reads as a fault; the middle stop is near-neutral.
///
/// Every other named failure in this plate ships a live control, and this is
/// that one: [`SkyLook::straight_mix`] drops the middle stop and mixes zenith
/// to horizon directly, which is renderable rather than described. Measured
/// over the 512-sample ramp: **no** sample of the shipped sky is in the green
/// band (hue 100°–200°) above a chroma of 0.010, and the straight mix is green
/// over **58.6%** of its ramp, passing **hue 167.0° at chroma 0.0280** halfway
/// and peaking at chroma 0.0296. That is a green with five times the chroma of
/// the near-neutral middle stop it replaces.
///
/// Mutations, all three of which the *previous* version of this test passed:
/// zenith chroma 0.26 fails with **"sky ramp at t=0.000 is outside sRGB"**; the
/// middle stop at hue 150° / chroma 0.020 fails with **"the shipped sky passes
/// through green at … 100.098°"**; deleting the middle stop fails with the same
/// assertion at 100.297° — and that last one is the control, run on every pass.
#[test]
fn every_colour_this_plate_can_draw_is_inside_srgb_and_never_green() {
    let look = Look::SHIPPED.sky;
    // The whole ramp, at the LUT's own resolution, through the LUT's own
    // recipe — not a copy of it.
    let mut worst_step = 0_i32;
    let mut previous: Option<[u8; 3]> = None;
    let mut greenest: Option<(f64, f64, f64)> = None;
    for index in 0..sky::LUT_LEN {
        #[allow(clippy::cast_precision_loss)]
        let t = index as f64 / (sky::LUT_LEN - 1) as f64;
        let colour = sky::ramp(look, t);
        assert!(
            crate::palette::is_in_gamut(colour),
            "sky ramp at t={t:.3} is outside sRGB: {colour:?}"
        );
        if let Some(green) = greenness(colour) {
            if greenest.is_none_or(|(worst, _, _)| green > worst) {
                greenest = Some((green, t, colour.hue_deg));
            }
        }
        let codes = colour.to_srgb8();
        if let Some(last) = previous {
            for channel in 0..3 {
                worst_step =
                    worst_step.max((i32::from(codes[channel]) - i32::from(last[channel])).abs());
            }
        }
        previous = Some(codes);
    }
    eprintln!(
        "sky LUT: {} entries, worst adjacent step {worst_step} code(s); greenest sample {:?}",
        sky::LUT_LEN,
        greenest
    );
    assert!(
        worst_step <= 1,
        "the sky LUT steps by {worst_step} codes between adjacent entries, so the ramp is a \
         staircase and the dither has bands to hide rather than rounding to break"
    );
    assert!(
        greenest.is_none(),
        "the shipped sky passes through green at {greenest:?} — §7.15's named fault"
    );

    // The control: §7.15's straight blue→gold mix, which does.
    let straight = SkyLook {
        straight_mix: true,
        ..look
    };
    let mut control: Option<(f64, f64, f64)> = None;
    let mut in_band = 0_usize;
    for index in 0..sky::LUT_LEN {
        #[allow(clippy::cast_precision_loss)]
        let t = index as f64 / (sky::LUT_LEN - 1) as f64;
        let colour = sky::ramp(straight, t);
        if let Some(green) = greenness(colour) {
            in_band += 1;
            if control.is_none_or(|(worst, _, _)| green > worst) {
                control = Some((green, colour.hue_deg, colour.chroma));
            }
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let band_share = 100.0 * in_band as f64 / sky::LUT_LEN as f64;
    let midpoint = sky::ramp(straight, 0.5);
    eprintln!(
        "sky control: the straight blue→gold mix is green over {band_share:.1}% of its ramp, \
         peaking at {control:?}, and passes hue {:.1}° at chroma {:.4} halfway",
        midpoint.hue_deg, midpoint.chroma
    );
    let (_, hue, chroma) = control.expect(
        "the straight mix does not pass through green on this palette, so it is not a control          for the failure §7.15 names",
    );
    assert!(
        (100.0..=200.0).contains(&hue) && chroma > 0.010,
        "the control's greenest sample is hue {hue:.1}° at chroma {chroma:.4}"
    );
    assert!(
        band_share > 25.0,
        "the control spends only {band_share:.1}% of its ramp in the green band"
    );

    // The three slab inks, over the whole depth range.
    for step in 0..=64 {
        let t = f64::from(step) / 64.0;
        let ink = photo::slab_ink(&Look::SHIPPED, t);
        assert!(ink.l >= 0.0 && ink.l <= 1.0);
        assert!(
            crate::palette::is_in_gamut(ink),
            "slab ink at t={t:.3} is outside sRGB: {ink:?}"
        );
        assert!(
            greenness(ink).is_none(),
            "slab ink at t={t:.3} is green: {ink:?}"
        );
    }
}

/// How green a colour is, or `None` if it is not in the green band at all.
///
/// The band is hue 100°–200° in Oklch, and a colour below `GREEN_FLOOR` chroma
/// is a grey whose hue is not a colour anyone sees — which is exactly what the
/// near-neutral middle stop is, and why the test would be meaningless without
/// the floor.
fn greenness(colour: crate::palette::Oklch) -> Option<f64> {
    const GREEN_FLOOR: f64 = 0.010;
    if colour.chroma <= GREEN_FLOOR || !(100.0..=200.0).contains(&colour.hue_deg) {
        return None;
    }
    Some(colour.chroma)
}

/// **§11.11.5's ground**: the plate's own sky, sharing one implementation with
/// the render, and not the render itself.
///
/// The walker in the golden harness asks the registry-wide questions — that a
/// plate's ground is not its render, and that a frozen row can tell the two
/// apart. This is the plate's own half: that the ground is *the sky*, which
/// means every pixel of it agrees with the real render wherever no bird flew,
/// and that suppressing the flock is the only difference.
///
/// Mutation: pointing `Plate::ground` at `Plate::render` fails the first
/// assertion; painting the ground's sky from a second copy of the LUT with any
/// constant of its own fails the third, which is the drift the shared helper
/// exists to prevent.
#[test]
fn the_ground_is_this_plates_sky_and_not_its_render() {
    let features = features_for(Subject::default());
    let opts = opts_at(512);
    let drawn = Murmuration.render(&features, &opts).expect("it renders");
    let bare = Murmuration
        .ground(&features, &opts)
        .expect("the ground renders");
    assert!(
        drawn.pixmap.data() != bare.pixmap.data(),
        "the control is the render it is a control for (§11.11.5)"
    );
    assert!(
        bare.caps.is_empty(),
        "a ground with no flock in it binds no flock cap"
    );

    // The ground *is* the sky the plate drew: with the birds suppressed, a
    // render of a sidecar with no functions is the ground, pixel for pixel.
    let mut empty = raw_features(Subject::default());
    empty.code.functions.clear();
    empty.code.call_edges.clear();
    empty.finalize();
    let sky_only = Murmuration.render(&empty, &opts).expect("it renders");
    let ground_of_empty = Murmuration.ground(&empty, &opts).expect("it renders");
    assert!(
        sky_only.pixmap.data() == ground_of_empty.pixmap.data(),
        "the ground is not the sky the plate would have drawn"
    );

    // …and on a real subject the two agree everywhere the flock is not: the
    // sky under the birds is the same sky.
    let differing = drawn
        .pixmap
        .pixels()
        .iter()
        .zip(bare.pixmap.pixels().iter())
        .filter(|(a, b)| a != b)
        .count();
    let total = 512 * 512;
    eprintln!("ground: the flock covers {differing} of {total} pixels");
    assert!(
        differing > 0 && differing < total / 2,
        "the flock covers {differing} of {total} pixels, which is not a flock against a sky"
    );
}

/// **What the move into linear light cost, and what the absorption bought
/// back** — the two constants this plate changed from §7.15's figures.
///
/// §7.4.4 names this plate among those whose "shading is specified in linear
/// light with one sRGB encode at the end", and the prototype composited its
/// Beer–Lambert slabs on 0–255 sRGB codes. The same α over the same density in
/// the other space is a *lighter* mark against this plate's pale dusk, and the
/// absorption is what pays for it.
///
/// The statistic is the mean |ΔY| over inked pixels **against the plate's own
/// ground** (§11.8.1 rule 6): the gradient, the glow and the ±0.5-code dither
/// are identical in both images at every pixel, so they cancel exactly instead
/// of being estimated, and the geometry is bit-identical across the three rows
/// because only the blend changed. Measured at 512² on the synthetic subject:
///
/// | | absorption | ink depth |
/// |---|---|---|
/// | prototype, sRGB code space | 5.5 | 75.18 |
/// | the same constants, linear light | 5.5 | 55.55 |
/// | **shipped**, linear light | **9.5** | **74.31** |
///
/// so the space change costs **26.1%** of the ink's depth and the absorption
/// gives it back to within **1.2%**. The same three rows at 2048² on
/// `/usr/bin/ls` read 83.71 / 65.35 / 83.99. **One** constant moved: the
/// far-slab lightness is still §7.15's 0.66.
///
/// Mutation: this *is* the mutation — [`Blend::SrgbCode`] and
/// [`Look::PROTOTYPE_INK`] are both in the suite, and the middle row is the
/// one that says the *space* moved the tone rather than the constants.
#[test]
fn the_move_into_linear_light_cost_ink_and_the_absorption_pays_it_back() {
    let features = features_for(Subject::default());
    let opts = opts_at(512);
    let ground = render_ground(&features, &opts).expect("the ground renders");
    let depth = |look: &Look| -> f64 {
        let rendered = render_tuned(&features, &opts, &Params::SHIPPED, look).expect("it renders");
        ink_depth(&rendered.pixmap, &ground.pixmap, 512)
    };
    let prototype = depth(&Look::PROTOTYPE_INK);
    let in_linear = depth(&Look::PROTOTYPE_INK_IN_LINEAR_LIGHT);
    let shipped = depth(&Look::SHIPPED);
    eprintln!(
        "ink depth: prototype (sRGB, 5.5) {prototype:.2}; its constants in linear light \
         {in_linear:.2}; shipped (linear, {}) {shipped:.2}",
        Look::SHIPPED.absorb
    );
    assert!(
        in_linear < prototype * 0.9,
        "the blend space cost nothing ({in_linear:.2} against {prototype:.2}), so this plate \
         had no reason to change a constant"
    );
    assert!(
        (shipped - prototype).abs() < 0.05 * prototype,
        "the shipped ink is {shipped:.2} against the prototype's {prototype:.2}, which is not \
         the tone that was rendered and approved"
    );
}

/// Mean |ΔY| over pixels at least two codes from the plate's own ground.
fn ink_depth(plate: &tiny_skia::Pixmap, ground: &tiny_skia::Pixmap, size: u32) -> f64 {
    let luma = |pixmap: &tiny_skia::Pixmap, index: usize| -> f64 {
        let pixel = pixmap.pixels()[index].demultiply();
        0.2126 * f64::from(pixel.red())
            + 0.7152 * f64::from(pixel.green())
            + 0.0722 * f64::from(pixel.blue())
    };
    let mut sum = 0.0;
    let mut inked = 0_u64;
    for index in 0..(size * size) as usize {
        let delta = (luma(plate, index) - luma(ground, index)).abs();
        if delta >= 2.0 {
            inked += 1;
            sum += delta;
        }
    }
    if inked == 0 {
        return 0.0;
    }
    #[allow(clippy::cast_precision_loss)]
    let mean = sum / inked as f64;
    mean
}

/// **§11.8.1 rule 5's sweep**: the freeze window, over the three points §7.15
/// names, on the statistic that reads them.
///
/// > at 0.9 radii the flock has barely reorganised and is a soft round oval
/// > (the "featureless blob" failure); at 2.2 the shear has stretched the
/// > cloud, the springs have pulled a vortex core out of it and a shoal is
/// > peeling off downstream; at 5.0 the form has relaxed toward a fat diagonal
/// > lozenge; past about 8 everything is one blob again because roost and
/// > cohesion win. The usable range is roughly 1.5–3 radii.
///
/// The parameter is swept over its whole documented range rather than over the
/// point today's subjects land on, and the sweep is bounded: five freeze
/// moments on one 900-bird flock, which is the shape of the rectangle that
/// matters here — the other axis, the bird count, is swept by
/// `the_rules_are_the_same_at_two_flock_sizes`.
///
/// What is asserted is the **ordering** §7.15 describes, on the concentration:
/// the early freeze is the least organised, the shipped moment is the most
/// concentrated, and by 8 radii the flock has relaxed back. Measured:
///
/// | travel radii | 0.9 | **2.2** | 5.0 | 8.0 |
/// |---|---|---|---|---|
/// | concentration | 0.674 | **0.537** | 0.604 | 0.668 |
/// | RMS radius, in r₀ | 0.880 | **1.104** | 1.161 | 1.080 |
/// | density | 21.27 | **17.74** | 13.52 | 13.46 |
///
/// Mutation: the window is what this defends, so the mutation is the constant
/// itself — `travel_radii` at 0.9 or at 8.0 is a picture §7.15 rejects by
/// name, and the table is what says the statistic can tell them apart.
#[test]
fn the_freeze_window_is_the_one_the_design_describes() {
    let features = features_for(Subject {
        functions: 900,
        wired: 620,
        ..Subject::default()
    });
    let at = |travel: f64| {
        shape_of(
            &features,
            &Params {
                travel_radii: travel,
                ..Params::SHIPPED
            },
        )
    };
    let points: Vec<(f64, Shape)> = [0.9, 2.2, 5.0, 8.0]
        .into_iter()
        .map(|travel| (travel, at(travel)))
        .collect();
    for (travel, shape) in &points {
        eprintln!(
            "freeze window: {travel:>4.1} radii — concentration {:.3}, rms {:.3}, dens {:>6.2}",
            shape.concentration, shape.rms_radii, shape.mean_neighbours
        );
    }
    let concentration: Vec<f64> = points.iter().map(|(_, s)| s.concentration).collect();
    assert!(
        concentration[1] < concentration[0],
        "the shipped freeze is no more organised than the blob at 0.9 radii: {:.3} against {:.3}",
        concentration[1],
        concentration[0]
    );
    assert!(
        concentration[1] < concentration[3],
        "the flock at 8 radii is more concentrated than at the freeze: roost and cohesion have \
         not won it back"
    );
    assert_eq!(
        Params::SHIPPED.travel_radii.to_bits(),
        2.20_f64.to_bits(),
        "§7.15's constant"
    );
}

// ---------------------------------------------------------------------------
// The 3-D primitives
// ---------------------------------------------------------------------------

/// The Jacobi eigensolver returns the axes it is given, largest first, as a
/// right-handed orthonormal frame.
///
/// Mutation: dropping the sweep count to 1 fails the eigenvector assertion at
/// **alignment 0.999_968_657_254_237** against the 1e-9 the shipped twelve
/// reach, and dropping the sort fails at alignment 1.7e-16 (it returns the
/// smallest axis first). Dropping the sweep count to 2
/// passes, which is the honest bound on what twelve sweeps buys: they are
/// there so the work cannot depend on the input, not because the twelfth
/// changes a bit.
#[test]
fn the_eigensolver_finds_the_axes_it_is_given() {
    // A covariance with known axes: 9, 4 and 1 along a frame rotated about all
    // three axes. **All three**, deliberately: a rotation about one axis
    // leaves the third eigenvector standing and the whole problem is a single
    // 2×2 block, which one Jacobi rotation solves exactly — measured, the
    // one-sweep mutation passed against a z-only rotation.
    let rotation = {
        let (c1, s1) = (libm::cos(0.5), libm::sin(0.5));
        let (c2, s2) = (libm::cos(0.9), libm::sin(0.9));
        let (c3, s3) = (libm::cos(1.3), libm::sin(1.3));
        // Rz(0.5) · Ry(0.9) · Rx(1.3), multiplied out.
        [
            [c1 * c2, c1 * s2 * s3 - s1 * c3, c1 * s2 * c3 + s1 * s3],
            [s1 * c2, s1 * s2 * s3 + c1 * c3, s1 * s2 * c3 - c1 * s3],
            [-s2, c2 * s3, c2 * c3],
        ]
    };
    let diagonal = [9.0, 4.0, 1.0];
    let mut matrix = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            for k in 0..3 {
                matrix[i][j] += rotation[i][k] * diagonal[k] * rotation[j][k];
            }
        }
    }
    let axes = super::vec3::eigen_sym3(matrix);
    for (slot, expected) in [
        [rotation[0][0], rotation[1][0], rotation[2][0]],
        [rotation[0][1], rotation[1][1], rotation[2][1]],
        [rotation[0][2], rotation[1][2], rotation[2][2]],
    ]
    .into_iter()
    .enumerate()
    {
        let alignment = super::vec3::dot(axes[slot], expected).abs();
        assert!(
            (alignment - 1.0).abs() < 1e-9,
            "axis {slot} is {:?}, not ±{expected:?} (alignment {alignment})",
            axes[slot]
        );
    }
    assert!(super::vec3::dot(super::vec3::cross(axes[0], axes[1]), axes[2]) > 0.0);
    // A degenerate covariance — every bird at one point — must not produce a
    // NaN frame.
    let axes = super::vec3::eigen_sym3([[0.0; 3]; 3]);
    for axis in axes {
        assert!(axis.iter().all(|c| c.is_finite()));
    }
}

/// A bird's heading turns by at most its agility, and lands exactly on the
/// target when it can reach it.
///
/// Mutation: returning `to` unconditionally — no turn limit, which is the
/// prototype's third failure ("17° per step over a 12-step trail is 200° of
/// curl … steel wool") — fails the bound assertion with an angle of 1.5708
/// against a limit of 0.055.
#[test]
fn agility_limits_the_heading_change() {
    let from = [1.0, 0.0, 0.0];
    let to = [0.0, 1.0, 0.0];
    let limit = Params::SHIPPED.agility;
    let turned = super::vec3::turn_toward(from, to, limit);
    let angle = libm::acos(super::vec3::dot(from, turned).clamp(-1.0, 1.0));
    assert!(
        (angle - limit).abs() < 1e-9,
        "turned {angle} radians against a limit of {limit}"
    );
    assert!((super::vec3::len(turned) - 1.0).abs() < 1e-12);
    // Within the limit, the turn completes.
    let near = super::vec3::norm([1.0, 0.01, 0.0]);
    let completed = super::vec3::turn_toward(from, near, limit);
    assert!(
        completed
            .iter()
            .zip(near.iter())
            .all(|(a, b)| a.to_bits() == b.to_bits()),
        "a turn inside the limit must land on its target: {completed:?} against {near:?}"
    );
    // Antiparallel: no perpendicular exists, so the heading is kept rather
    // than NaN'd.
    let back = [-1.0, 0.0, 0.0];
    let kept = super::vec3::turn_toward(from, back, limit);
    assert!(kept.iter().all(|c| c.is_finite()));
}

/// A degenerate sidecar renders rather than erroring (§7.1: "degenerate-but-
/// valid inputs — zero functions, one section, an empty class map — are not
/// errors: they render").
#[test]
fn a_degenerate_sidecar_renders() {
    let opts = opts_at(512);
    for functions in [0_usize, 1, 2] {
        let mut features = raw_features(Subject {
            functions: functions.max(1),
            wired: 0,
            cross: false,
            ..Subject::default()
        });
        features.code.call_edges.clear();
        if functions == 0 {
            features.code.functions.clear();
        }
        features.finalize();
        let rendered = Murmuration
            .render(&features, &opts)
            .unwrap_or_else(|error| panic!("{functions} functions: {error}"));
        assert_eq!(rendered.pixmap.width(), 512);
        let ground = Murmuration.ground(&features, &opts).expect("it renders");
        assert_eq!(ground.pixmap.width(), 512);
    }

    // A hand-edited fingerprint is an input error, not a panic (§9.6).
    let mut broken = features_for(Subject::default());
    broken.identity.fingerprint = "not hex".to_owned();
    assert!(Murmuration.render(&broken, &opts).is_err());
    assert!(Murmuration.ground(&broken, &opts).is_err());
}

/// The three depth slabs hold equal counts **by rank**, however the flock is
/// distributed in depth (§7.15).
///
/// Mutation: slabbing by depth *value* rather than by rank — the obvious
/// alternative — puts **[344, 471, 85]** birds in the three slabs on this
/// subject, which is the haze reading as a hard band rather than as
/// atmosphere. The by-value control is computed in the test as well, so the
/// equal-count assertion is not trivially true of any slabbing at all.
#[test]
fn the_depth_slabs_hold_equal_counts() {
    let (swarm, view) = photograph(
        Subject {
            functions: 900,
            wired: 620,
            ..Subject::default()
        },
        &Params::SHIPPED,
        &Look::SHIPPED,
        2048,
    );
    let slabs = photo::depth_slabs(&swarm, &view);
    let mut counts = [0_usize; 3];
    for slab in &slabs {
        counts[*slab] += 1;
    }
    eprintln!("slabs: {counts:?} of {} birds", swarm.n);
    let (low, high) = (
        counts.iter().copied().min().expect("three slabs"),
        counts.iter().copied().max().expect("three slabs"),
    );
    assert!(
        high - low <= 1,
        "the slabs hold {counts:?}, which is not equal counts"
    );
    // …and the by-value control, so the assertion above is not trivially true
    // of any slabbing at all.
    let mut by_value = [0_usize; 3];
    for p in &swarm.pos {
        let (_, _, depth, _) = view.project(*p);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let slab = ((depth * 3.0) as usize).min(2);
        by_value[slab] += 1;
    }
    eprintln!("slabs: by depth value they would be {by_value:?}");
    let spread = by_value.iter().copied().max().expect("three")
        - by_value.iter().copied().min().expect("three");
    assert!(
        spread > 10,
        "the flock is uniform in depth on this subject, so equal-count slabbing proves nothing"
    );
}

/// The composition is a property of the flock and not of the canvas: the same
/// subject at two sizes is the same picture, scaled.
///
/// Measured as the ink's centroid and its radius of gyration in **frame
/// fractions**, both against the plate's own ground, at 512² and 1024².
///
/// Mutation: making the fit read the canvas — `fill × size / 2048` in
/// [`view::View::fit`] — fails with **"the flock moved vertically"**. Quoting the *streak* in canvas pixels instead does **not**
/// fail this test (measured: gyration 0.2047 against 0.2056, 0.4% apart),
/// because the streak is a tenth of the flock's own extent and this statistic
/// is dominated by where the birds are;
/// `every_mark_is_quoted_against_the_flocks_own_spacing` is the test that
/// catches that one, and it does, at 1.27×.
#[test]
fn the_composition_does_not_depend_on_the_canvas_size() {
    let features = features_for(Subject::default());
    let measure = |size: u32| -> (f64, f64, f64) {
        let opts = RenderOpts::new(size, true);
        let ground = render_ground(&features, &opts).expect("it renders");
        let plate = Murmuration.render(&features, &opts).expect("it renders");
        let luma = |pixmap: &tiny_skia::Pixmap, index: usize| -> f64 {
            let pixel = pixmap.pixels()[index].demultiply();
            0.2126 * f64::from(pixel.red())
                + 0.7152 * f64::from(pixel.green())
                + 0.0722 * f64::from(pixel.blue())
        };
        let (mut mass, mut cx, mut cy) = (0.0, 0.0, 0.0);
        let mut points: Vec<(f64, f64, f64)> = Vec::new();
        for y in 0..size {
            for x in 0..size {
                let index = (y * size + x) as usize;
                let delta = (luma(&plate.pixmap, index) - luma(&ground.pixmap, index)).abs();
                if delta >= 2.0 {
                    let (u, v) = (
                        (f64::from(x) + 0.5) / f64::from(size),
                        (f64::from(y) + 0.5) / f64::from(size),
                    );
                    mass += delta;
                    cx += delta * u;
                    cy += delta * v;
                    points.push((u, v, delta));
                }
            }
        }
        cx /= mass;
        cy /= mass;
        let mut second = 0.0;
        for (u, v, weight) in points {
            second += weight * ((u - cx) * (u - cx) + (v - cy) * (v - cy));
        }
        (cx, cy, (second / mass).sqrt())
    };
    let small = measure(512);
    let large = measure(1024);
    eprintln!(
        "composition: 512² centroid ({:.4}, {:.4}) gyration {:.4}; 1024² ({:.4}, {:.4}) {:.4}",
        small.0, small.1, small.2, large.0, large.1, large.2
    );
    assert!((small.0 - large.0).abs() < 0.01, "the flock moved sideways");
    assert!(
        (small.1 - large.1).abs() < 0.01,
        "the flock moved vertically"
    );
    assert!(
        (small.2 - large.2).abs() < 0.02 * large.2,
        "the flock's spread is {:.4} at 512² and {:.4} at 1024²",
        small.2,
        large.2
    );
}
