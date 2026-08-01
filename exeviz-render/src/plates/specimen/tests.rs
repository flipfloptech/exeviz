//! The plate's own tests (design §7.5), under §11.8.1's six conventions.
//!
//! # Rule 5, stated for this plate
//!
//! The reachable parameter rectangle is *(function count) × (component shape)
//! × (import count) × (canvas size) × (the four tuning constants)*, and the
//! sweeps below cover it rather than the point the three demo subjects land
//! on. Both §12.3 caps are driven **across their own boundary** — 8,192 and
//! 8,193 segments, 210 and 211 symbionts — because no committed fixture comes
//! within two orders of magnitude of either, and the four tuning constants are
//! swept over the same grid `examples/specimen_sweep.rs` renders.
//!
//! # Rule 4, and what this plate can honestly offer
//!
//! `archive/proto-specimen` and `gallery/proto/PROTO-1.md` publish figures of
//! two kinds. The *data* figures — `ls` 327 functions in 197 components with
//! 186 singletons, `kernel32` 2,796/2,621/2,556, `bat` 4,265/2,110/1,861 — are
//! properties of subjects no test may read (`/usr/bin/ls` is neither committed
//! nor the same file on two machines). The *mechanism* figures are
//! reproducible, and that is what
//! [`the_prototypes_parameters_reproduce_its_published_tally`] holds: a
//! synthetic subject built to §7.5's published `ls` **shape** is grown with
//! every parameter at [`Tuning::PROTOTYPE`], and the tally the growth reports
//! — components, singletons, limbs, slice sizes, flowering count — is
//! asserted against the published numbers. The shipped tuning is run over the
//! same subject in the same test, so the three numbers the design deliberately
//! changed are visible as a diff rather than as an assertion nobody can check.
//!
//! The `ls` table itself is re-derived from the real binary in the PR's
//! summary, where a dogfood subject belongs.
//!
//! # Rule 6, and why two of these statistics are geometric
//!
//! The two things this plate is most likely to be wrong about — the felt-like
//! heads and the capsule's eye — are both *image* properties, and rule 6 says
//! an image statistic can be satisfied by covering a defect instead of
//! removing it. So:
//!
//! * the filament constraint is measured as a **distance between placed
//!   marks** ([`min_dart_separation`]), which no amount of ink drawn on top of
//!   it can improve, rather than as a saturation reading inside a head disc,
//!   which counts the neighbouring stems and the mirrored half as well;
//! * the capsule's statistic *is* an image statistic, because "does the middle
//!   read as a pupil" is nothing else — so it carries the two rejected
//!   interiors as **live controls** in the suite, and the assertion is that
//!   the shipped one separates from both.

use exeviz_core::features::{
    Arch, BinaryFormat, ByteClass, ByteFeatures, CallEdge, CallTarget, ClassMapBuilder,
    CodeFeatures, CodeTexture, Container, DigramField, Discovery, DiscoveryProvenance,
    EntropyCurve, Features, FingerprintKind, Function, Identity, Import, InputInfo, OpClass,
    RelocDensity, Section, SectionKind, StringSample, TrigramCloud, ValueCurve, ANALYSIS_VERSION,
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
    /// Total functions.
    functions: usize,
    /// Functions in the one connected component grown from the entry point;
    /// the rest are singletons, which is what a real call graph is made of.
    tree: usize,
    /// Out-degree of a node inside that tree — the comb the de-comb bound is
    /// about.
    fanout: usize,
    /// Imported symbols.
    imports: usize,
    /// Libraries they are spread over.
    libraries: usize,
    /// Sections in the container.
    sections: usize,
    /// Does the entry VA belong to a function?
    entry: bool,
    /// Add cross edges inside the tree, so a function is reachable by more
    /// than one path — a call graph is a **DAG**, not a tree, and the
    /// breadth-first walk's `seen` guard is what keeps it one segment.
    cross: bool,
    /// Give imports **tied** call counts, in threes. §12.3's symbiont order is
    /// (`call_count` desc, library asc), and a subject with no ties cannot
    /// tell that order from (`call_count` desc, index asc) — which is what the
    /// prototype used.
    tied_calls: bool,
}

impl Default for Subject {
    fn default() -> Self {
        Subject {
            functions: 120,
            tree: 40,
            fanout: 3,
            imports: 24,
            libraries: 3,
            sections: 3,
            entry: true,
            cross: false,
            tied_calls: false,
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
                let value = (700 + (window * 977) % 3_300) as u16;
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

    let functions: Vec<Function> = (0..subject.functions)
        .map(|index| function_at(index, subject))
        .collect();

    // One tree grown from function 0 with `fanout` children a node, then dust:
    // §7.5's "one modest tree plus dust", which is what the growth is designed
    // around.
    let mut call_edges: Vec<CallEdge> = Vec::new();
    for child in 1..subject.tree.min(subject.functions) {
        let parent = (child - 1) / subject.fanout.max(1);
        #[allow(clippy::cast_possible_truncation)]
        call_edges.push(CallEdge {
            from: parent as u32,
            to: CallTarget::Function(child as u32),
            count: 1 + (child % 5) as u32,
        });
    }
    if subject.cross {
        // Diamonds: every seventh function is called from two places, which is
        // what a real call graph looks like and what the `seen` guard is for.
        for child in 8..subject.tree.min(subject.functions) {
            #[allow(clippy::cast_possible_truncation)]
            call_edges.push(CallEdge {
                from: (child - 7) as u32,
                to: CallTarget::Function(child as u32),
                count: 2,
            });
        }
    }
    for index in 0..subject.functions.min(subject.imports * 2) {
        #[allow(clippy::cast_possible_truncation)]
        call_edges.push(CallEdge {
            from: index as u32,
            to: CallTarget::Import((index % subject.imports.max(1)) as u32),
            count: 3,
        });
    }
    call_edges.sort_by(CallEdge::canonical_cmp);
    // §3.9: exactly one record per `(from, to)`. The cross edges above can
    // land on a tree edge, and `finalize()` rejects the repeat.
    call_edges.dedup_by(|a, b| a.from == b.from && a.to == b.to);

    let sections: Vec<Section> = (0..subject.sections)
        .map(|index| {
            let span = FILE_SIZE / (subject.sections.max(1) as u64);
            let file_off = span * (index as u64);
            Section {
                index: index as u32,
                name: format!(".sec{index}"),
                kind: match index % 3 {
                    0 => SectionKind::Code,
                    1 => SectionKind::Rodata,
                    _ => SectionKind::Data,
                },
                // VA follows the file layout, as a real image's does: a
                // gappy address space is the special case, and the rosette
                // test builds its own.
                va: 0x1000 + file_off,
                vsize: span,
                file_off,
                file_size: span,
                perms: if index % 3 == 0 {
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
            filename: "specimen-sample.elf".to_owned(),
            file_size: FILE_SIZE,
            file_blake3: "7c".repeat(32),
            format: BinaryFormat::Elf64,
            arch: Arch::X86_64,
            little_endian: true,
            entry_va: if subject.entry { 0x1000 } else { 0 },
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
            imports: (0..subject.imports)
                .map(|index| {
                    #[allow(clippy::cast_possible_truncation)]
                    Import {
                        index: index as u32,
                        library: format!("lib{}.so.6", index % subject.libraries.max(1)),
                        symbol: format!("sym_{index:05}"),
                        // Descending, so the cap's selection order has
                        // something to select on — in threes when the subject
                        // wants ties for the order's tie-break to decide.
                        call_count: if subject.tied_calls {
                            ((subject.imports - index) / 3) as u32
                        } else {
                            (subject.imports - index) as u32
                        },
                    }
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

/// One synthetic function. `instr_count` is deliberately **not** monotone in
/// the index, so the cap's `(instr_count desc, entry_va asc)` order is a real
/// permutation of the address order rather than a prefix of it.
fn function_at(index: usize, subject: Subject) -> Function {
    #[allow(clippy::cast_possible_truncation)]
    let index32 = index as u32;
    let cfg_edges = 7 + index32 % 11;
    let basic_blocks = 5 + index32 % 5;
    let start = 0x1000 + u64::from(index32) * 32;
    // Sixteen mixtures that walk the opclass table, so every head habit is
    // reachable from a subject with enough functions in it.
    let mut mix = [1_u32; 16];
    mix[index % 16] += 40 + (index32 % 30);
    Function {
        index: index32,
        entry_va: start,
        ranges: vec![(start, 32)],
        claimed_len: 32,
        name: None,
        discovery: Discovery::Symbol,
        fingerprint_member: true,
        norm_hash: format!("{:02x}", index % 256).repeat(16),
        instr_count: 3 + (index32 * 37) % 500,
        basic_blocks,
        cfg_edges,
        cyclomatic: Function::cyclomatic_for(cfg_edges, basic_blocks),
        loop_depth_max: (index32 % 4) as u16,
        branch_count: index32 % 17,
        opclass_mix_b64: Function::encode_opclass_mix(&mix),
        len_hist: [2, 4, 6, 4, 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0],
        callees_out: if index < subject.tree {
            subject.fanout as u32
        } else {
            0
        },
        callers_in: u32::from(index > 0 && index < subject.tree),
    }
}

fn opts_at(size: u32) -> RenderOpts {
    RenderOpts::new(size, true)
}

// ---------------------------------------------------------------------------
// The growth process (§7.5 steps 1–4)
// ---------------------------------------------------------------------------

/// §7.5 step 1: every function becomes exactly one segment, and the spanning
/// forest recovers the component structure the call graph actually has.
///
/// Mutation: dropping the `seen[to]` guard in the breadth-first walk (so a
/// function reachable by two paths is grown twice) fails the third assertion
/// with `left: 213, right: 120` — this subject's `cross` edges make it a DAG,
/// which is what a call graph is. Dropping the second `seed_component` loop —
/// "grow from the entry point", the fiction §7.5 names — fails the first with
/// `left: 1, right: 81`, because 80 singleton components never enter the body
/// at all.
#[test]
fn every_function_becomes_exactly_one_segment() {
    let subject = Subject {
        cross: true,
        ..Subject::default()
    };
    let features = features_for(subject);
    let census = describe(&features, &opts_at(2048), Tuning::SHIPPED);

    // 40 functions in the entry tree, 80 singletons beside it.
    assert_eq!(census.components, 1 + (subject.functions - subject.tree));
    assert_eq!(census.singletons, subject.functions - subject.tree);
    assert_eq!(census.segments, subject.functions);

    let organism = build(&features, &opts_at(2048), Tuning::SHIPPED);
    let mut drawn: Vec<usize> = organism
        .skeleton
        .nodes
        .iter()
        .skip(1)
        .map(|node| node.func)
        .collect();
    drawn.sort_unstable();
    drawn.dedup();
    assert_eq!(
        drawn.len(),
        subject.functions,
        "a function is drawn once, or not at all"
    );
}

/// §7.5 step 3: the orphans are cut into **eleven equal-count contiguous
/// address slices**, and the rejected rule — grafting by nearest address — is
/// in the suite as the control.
///
/// > Grafting them by nearest address makes one bloated limb and ten bald
/// > threads, because the biggest component covers most of the address space.
///
/// Mutation and control, measured on this subject (120 functions, 72 orphan
/// components over 11 limbs): the shipped rule gives
/// **`[7, 6, 6, 6, 7, 6, 6, 7, 6, 6, 7]`**; the nearest-address control gives
/// **`[0, 1, 71, 1, 1, 1, 1, 1, 1, 1, 1]`** — one limb takes 71 of the 72 and
/// one is a bald thread, which is §7.5's rejected rule 2 exactly. Replacing
/// the slice index `(rank * l) / total` with `0` gives
/// `[70, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]` and fails the first assertion.
#[test]
fn grafting_cuts_the_orphans_into_eleven_equal_count_slices() {
    let features = features_for(Subject::default());
    let organism = build(&features, &opts_at(2048), Tuning::SHIPPED);
    let skeleton = &organism.skeleton;
    assert_eq!(skeleton.nodes[0].kids.len(), grow::LIMBS, "eleven limbs");

    // How many *orphan components* each limb received. The components are
    // recomputed here from the call edges by union-find, independently of the
    // growth, so this measures the graft rather than restating it.
    let component = components_of(&features);
    let mut per_limb: Vec<usize> = Vec::new();
    for &limb in &skeleton.nodes[0].kids {
        let home = component[skeleton.nodes[limb].func];
        let mut count = 0;
        let mut walk = vec![limb];
        while let Some(node) = walk.pop() {
            if component[skeleton.nodes[node].func] != home {
                count += 1;
            }
            walk.extend_from_slice(&skeleton.nodes[node].kids);
        }
        per_limb.push(count);
    }
    eprintln!(
        "graft: shipped {per_limb:?}, nearest-address {:?}",
        nearest_address_graft(&features)
    );
    let low = *per_limb.iter().min().expect("eleven limbs");
    let high = *per_limb.iter().max().expect("eleven limbs");
    assert!(
        high - low <= 1,
        "equal-count slices differ by at most one: {per_limb:?}"
    );
    assert!(low >= 1, "no limb is a bald thread: {per_limb:?}");

    // The control: the rejected nearest-address rule, over the same orphans.
    let control = nearest_address_graft(&features);
    let control_high = *control.iter().max().expect("eleven limbs");
    let control_low = *control.iter().min().expect("eleven limbs");
    assert_eq!(
        control_low, 0,
        "the control must reproduce the bald threads it is a control for: {control:?}"
    );
    assert!(
        control_high >= 4 * high,
        "the control must be the lopsided rule: {control:?} against {per_limb:?}"
    );
}

/// Connected components of the **function → function** call graph, by
/// union-find: the growth's own step 1, recomputed independently so a test of
/// the graft is not a restatement of it.
fn components_of(features: &Features) -> Vec<usize> {
    let n = features.code.functions.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(parent: &mut [usize], mut node: usize) -> usize {
        while parent[node] != node {
            parent[node] = parent[parent[node]];
            node = parent[node];
        }
        node
    }
    for edge in &features.code.call_edges {
        if let CallTarget::Function(to) = edge.to {
            let (a, b) = (edge.from as usize, to as usize);
            if a < n && b < n {
                let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
                if ra != rb {
                    parent[ra] = rb;
                }
            }
        }
    }
    (0..n).map(|node| find(&mut parent, node)).collect()
}

/// §7.5's rejected rule 2, kept in the suite so the numbers the test above
/// quotes are re-measured on every run rather than remembered: every orphan
/// goes to the limb whose *address* is nearest it.
fn nearest_address_graft(features: &Features) -> Vec<usize> {
    let funcs = &features.code.functions;
    let component = components_of(features);
    let sizes = {
        let mut sizes = vec![0_usize; funcs.len()];
        for &root in &component {
            sizes[root] += 1;
        }
        sizes
    };
    // The eleven limbs are the heaviest components; on this subject the entry
    // tree is the only non-singleton, so the limbs are it plus the ten
    // singletons the tie-break picks first — which is the shape the real
    // subjects have too (§7.5: one modest tree plus dust).
    let organism = build(features, &opts_at(2048), Tuning::SHIPPED);
    let limbs: Vec<u64> = organism.skeleton.nodes[0]
        .kids
        .iter()
        .map(|&limb| funcs[organism.skeleton.nodes[limb].func].entry_va)
        .collect();
    let mut tally = vec![0_usize; limbs.len()];
    for (index, func) in funcs.iter().enumerate() {
        if sizes[component[index]] > 1 {
            continue;
        }
        let nearest = limbs
            .iter()
            .enumerate()
            .min_by_key(|(_, va)| va.abs_diff(func.entry_va))
            .map_or(0, |(index, _)| index);
        tally[nearest] += 1;
    }
    tally
}

/// §7.5's rejected rule 1, as a unit on the share formula: **weight-
/// proportional wedges** give "186 singleton components 0.1° each and one at
/// 300°", and the two halves of the repair — the `^0.55` softening and the
/// 30% equal-share floor — are what stop it.
///
/// The control is the rejected rule run on §7.5's own `ls` shape, and it
/// reproduces the published figures: **0.121° and 337.4°**, a spread of
/// 2,778×, against an equal share of 1.925°. The shipped formula on the same
/// input gives **1.76° and 32.0°**, a spread of 18×.
///
/// Which half of the repair does the work depends on the input, and the test
/// measures both: over 187 components the `^0.55` softening is nearly all of
/// it (0.121° → 1.694°, with the floor adding 4%), while over the **eleven
/// limbs the root actually carries** the floor is what saves the light ones —
/// 4.93° without it and 8.36° with, against an equal share of 16.36°.
///
/// Mutation: setting [`grow::WEDGE_EQUAL_MIX`] to 0 fails the eleven-limb
/// assertion at 4.93° against a half-share of 8.18°; setting
/// [`grow::WEDGE_EXPONENT`] to 1.0 as well *is* the control row, at 0.121°.
#[test]
fn weight_proportional_wedges_are_the_rejected_rule() {
    // §7.5's own `ls` shape: **186 singleton components beside one of 101**.
    // The singletons are import stubs of four instructions; the entry
    // component's functions average 110, which is what a real one measures.
    let mut instructions: Vec<f64> = vec![101.0 * 110.0];
    instructions.extend(std::iter::repeat_n(4.0, 186));
    let span = 360.0_f64;
    let equal = span / (instructions.len() as f64);

    // The rejected rule: share ∝ weight, and weight is the raw instruction
    // mass of the component.
    let total: f64 = instructions.iter().sum();
    let control: Vec<f64> = instructions.iter().map(|w| span * w / total).collect();

    // The shipped rule: the growth's own mass unit (`1 + √instr`, summed over
    // the component), softened by `^0.55`, mixed 30% with an equal share.
    let masses: Vec<f64> = instructions
        .iter()
        .enumerate()
        .map(|(index, &instr)| {
            if index == 0 {
                101.0 * (1.0 + (instr / 101.0).sqrt())
            } else {
                1.0 + instr.sqrt()
            }
        })
        .collect();
    let soften = |w: f64| libm::pow(w, grow::WEDGE_EXPONENT);
    let softened: f64 = masses.iter().copied().map(soften).sum();
    let fair = 1.0 / (masses.len() as f64);
    let shipped: Vec<f64> = masses
        .iter()
        .map(|&w| {
            span * ((1.0 - grow::WEDGE_EQUAL_MIX) * (soften(w) / softened)
                + grow::WEDGE_EQUAL_MIX * fair)
        })
        .collect();

    let extremes = |shares: &[f64]| {
        let low = shares.iter().copied().fold(f64::INFINITY, f64::min);
        let high = shares.iter().copied().fold(0.0_f64, f64::max);
        (low, high)
    };
    let (shipped_low, shipped_high) = extremes(&shipped);
    let (control_low, control_high) = extremes(&control);
    eprintln!(
        "wedge shares: shipped {shipped_low:.2}°–{shipped_high:.1}° ({:.0}×), \
         proportional {control_low:.3}°–{control_high:.1}° ({:.0}×), equal share {equal:.3}°",
        shipped_high / shipped_low,
        control_high / control_low
    );

    assert!(
        control_low < 0.2 && control_high > 300.0,
        "the control must reproduce §7.5's 0.1°/300°: {control_low:.3}° / {control_high:.1}°"
    );
    assert!(
        shipped_low > 0.5 * equal,
        "a component is squeezed to {shipped_low:.3}° against an equal share of {equal:.3}°"
    );
    assert!(
        shipped_high / shipped_low < 40.0,
        "the shipped spread is {:.0}×, the control's is {:.0}×",
        shipped_high / shipped_low,
        control_high / control_low
    );
    // **Which half does the work depends on how many children there are**, and
    // both halves are load-bearing somewhere. Over 187 components the
    // softening is nearly all of it: it takes the minimum from 0.121° to
    // 1.694°, and the floor adds 4% on top. Over the *eleven limbs* the root
    // actually carries — one heavy component and ten singletons — the floor is
    // what saves the light ones, and this is the input that shows it.
    let no_floor: Vec<f64> = masses
        .iter()
        .map(|&w| span * (soften(w) / softened))
        .collect();
    eprintln!(
        "  softening alone: {:.3}°; with the floor: {shipped_low:.3}°",
        extremes(&no_floor).0
    );

    let limbs: Vec<f64> = std::iter::once(101.0 * (1.0 + 110.0_f64.sqrt()))
        .chain(std::iter::repeat_n(1.0 + 4.0_f64.sqrt(), 10))
        .collect();
    let half_plane = core::f64::consts::PI.to_degrees();
    let equal = half_plane / (limbs.len() as f64);
    let softened: f64 = limbs.iter().copied().map(soften).sum();
    let fair = 1.0 / (limbs.len() as f64);
    let with_floor: Vec<f64> = limbs
        .iter()
        .map(|&w| {
            half_plane
                * ((1.0 - grow::WEDGE_EQUAL_MIX) * (soften(w) / softened)
                    + grow::WEDGE_EQUAL_MIX * fair)
        })
        .collect();
    let without: Vec<f64> = limbs
        .iter()
        .map(|&w| half_plane * (soften(w) / softened))
        .collect();
    eprintln!(
        "  eleven limbs: with the floor {:.2}°, without {:.2}°, equal share {equal:.2}°",
        extremes(&with_floor).0,
        extremes(&without).0
    );
    assert!(
        extremes(&with_floor).0 > 0.5 * equal,
        "a limb is squeezed to {:.2}° against an equal share of {equal:.2}°",
        extremes(&with_floor).0
    );
    assert!(
        extremes(&without).0 < 0.5 * equal,
        "the equal-share floor changes nothing at the root: {:.2}°",
        extremes(&without).0
    );
}

/// §7.5 step 4: **no axis carries more than 5 laterals.** The capsule is not
/// an axis — it carries the eleven limbs of step 2.
///
/// Mutation: making the de-comb pass a no-op (`if false && kids.len() > k`)
/// fails with **"an axis carries 14 laterals, over §7.5's bound of 5"**, which
/// is what §7.5 says a comb drawn as a frond becomes: a bottlebrush. The
/// control below is that same body, kept in the suite so the 14 is measured on
/// every run rather than remembered.
#[test]
fn no_axis_carries_more_than_five_laterals() {
    let subject = Subject {
        functions: 200,
        tree: 60,
        fanout: 13,
        ..Subject::default()
    };
    let features = features_for(subject);
    let census = describe(&features, &opts_at(2048), Tuning::SHIPPED);
    assert!(
        census.max_laterals <= grow::RAMIFY,
        "an axis carries {} laterals, over §7.5's bound of {}",
        census.max_laterals,
        grow::RAMIFY
    );
    assert_eq!(census.limbs, grow::LIMBS, "the capsule carries the limbs");

    // The control: the same growth with the bound lifted.
    let combed = grow::grow_for_test(
        &features,
        Point::new(1024.0, 964.0),
        test_habit(),
        LayerNoise::from_u64(0x5eed),
        usize::MAX,
    );
    let widest = combed
        .nodes
        .iter()
        .skip(1)
        .map(|node| node.kids.len())
        .max()
        .unwrap_or(0);
    assert!(
        widest > grow::RAMIFY,
        "the control must comb: widest axis {widest}"
    );
}

/// §7.5 step 4: "children seat **along** the parent's stem, not at its tip (a
/// node with 200 callees seated at the tip is a 200-ray starburst), and
/// off-axis branches seat low while on-axis branches seat high, which keeps
/// them from crossing".
///
/// Mutation: setting every `attach` to 1.0 — the starburst §7.5 rejects —
/// fails the spread assertion, because all five laterals then leave the parent
/// at one point.
#[test]
fn children_seat_along_the_parent_stem_and_not_at_its_tip() {
    let features = features_for(Subject {
        functions: 200,
        tree: 60,
        fanout: 13,
        ..Subject::default()
    });
    let organism = build(&features, &opts_at(2048), Tuning::SHIPPED);
    let nodes = &organism.skeleton.nodes;

    let mut examined = 0;
    for (index, node) in nodes.iter().enumerate().skip(1) {
        if node.kids.len() < 3 {
            continue;
        }
        examined += 1;
        let seats: Vec<f64> = node.kids.iter().map(|&kid| nodes[kid].attach).collect();
        let low = seats.iter().copied().fold(f64::INFINITY, f64::min);
        let high = seats.iter().copied().fold(0.0_f64, f64::max);
        assert!(
            high - low > 0.30,
            "node {index}'s children are bunched at one seat: {seats:?}"
        );
        assert!(
            (0.0..=1.0).contains(&low) && high <= 1.0,
            "a seat is a fraction of the parent's stem: {seats:?}"
        );
        // Off-axis low, on-axis high.
        let mut by_deviation: Vec<(f64, f64)> = node
            .kids
            .iter()
            .map(|&kid| {
                (
                    grow::wrap_pi(nodes[kid].angle - node.angle).abs(),
                    nodes[kid].attach,
                )
            })
            .collect();
        by_deviation.sort_by(|a, b| a.0.partial_cmp(&b.0).expect("finite angles"));
        let on_axis = by_deviation.first().expect("a child").1;
        let off_axis = by_deviation.last().expect("a child").1;
        assert!(
            on_axis >= off_axis,
            "the on-axis child seats at {on_axis:.3} and the off-axis one at {off_axis:.3}"
        );
    }
    assert!(
        examined >= 5,
        "only {examined} branching axes were examined"
    );
}

/// A habit for the control growths, at the plate's own numbers.
fn test_habit() -> Habit {
    Habit {
        extent: 788.0,
        packing: 0.90,
        lean: 0.34,
        trunk: 7.6,
        tip: 0.28,
        capsule: 82.7,
        lobes: [(4.0, 0.2, 0.4), (7.0, 0.1, 1.1)],
        wedge: (
            -core::f64::consts::FRAC_PI_2 - 0.05,
            core::f64::consts::FRAC_PI_2 - 0.34,
        ),
    }
}

// ---------------------------------------------------------------------------
// §12.3's two caps
// ---------------------------------------------------------------------------

/// §12.3's **8,192 segments**, driven across its own boundary, and §7.5's
/// conservation rule: "functions past the cap contribute their subtree weight
/// to the segment that would have carried them rather than vanishing, so mass
/// is conserved when detail is not".
///
/// The two subjects are written as literals — 8,193 and 8,192 functions — and
/// **not** as `MAX_SEGMENTS ± 1`, because a cap test whose subject is built
/// from the cap can never notice the cap moving: it would follow the constant
/// wherever it went and assert the same thing on both sides. If the constant
/// changes, this test fails, which is the point.
///
/// Mutation: deleting the `carried[anchor] += mass(..)` line in `prune_to_cap`
/// — the difference between contracting a node and deleting it — fails on the
/// 8,193-function subject with **"capped mass 131213.148 against the subject's
/// own 131215.880"**, and on the 12,000-function one it loses all 36,481.7
/// carried units of 192,165.8. Deleting the
/// re-parenting instead (so a kept function under a dropped one vanishes)
/// fails `segments == 8_192`.
///
/// **This test found a real one.** The first implementation skipped the root
/// in the post-order weight walk, which is correct for every node that has a
/// function and wrong for the capsule: a component the cap drops *whole* has
/// no kept ancestor but the root, so its mass landed in `carried[0]` and was
/// never added. On the 12,000-function subject that lost **12,599.5 of
/// 192,165.8** units — 6.6% — and the one-function control could not see it,
/// which is why the heavy case below is in the test.
#[test]
fn the_segment_cap_conserves_the_mass_it_stops_drawing() {
    let over = raw_features(Subject {
        functions: 8_193,
        tree: 2_000,
        fanout: 3,
        ..Subject::default()
    });
    let under = raw_features(Subject {
        functions: 8_192,
        tree: 2_000,
        fanout: 3,
        ..Subject::default()
    });

    let capped = describe(&over, &opts_at(2048), Tuning::SHIPPED);
    let clear = describe(&under, &opts_at(2048), Tuning::SHIPPED);

    assert!(capped.segments_capped, "8,193 functions must bind the cap");
    assert!(!clear.segments_capped, "8,192 functions must not");
    assert_eq!(capped.segments, 8_192, "the cap is what is drawn");
    assert_eq!(
        clear.segments, 8_192,
        "and so is the whole body just under it"
    );

    // Mass is conserved: the capped body's root weight is the *whole* subject's
    // mass, not the kept subset's.
    let whole: f64 = over.code.functions.iter().map(grow::mass).sum();
    assert!(
        (capped.mass - whole).abs() < 1e-6 * whole,
        "capped mass {} against the subject's own {whole}",
        capped.mass
    );
    // …and the two subjects differ by exactly the one function's mass, which is
    // what makes the equality above a measurement rather than a tautology.
    let kept_only: f64 = under.code.functions.iter().map(grow::mass).sum();
    assert!(
        capped.mass > kept_only,
        "the cap must carry more mass than the functions it drew: {} vs {kept_only}",
        capped.mass
    );

    // One function over the cap is the sharpest control and the weakest
    // measurement: it conserves 2.7 of 131,216 mass units. So the same
    // assertion is made where the cap drops **3,808** functions and the mass
    // it carries is a third of the body.
    let far_over = raw_features(Subject {
        functions: 12_000,
        tree: 3_000,
        fanout: 3,
        ..Subject::default()
    });
    let heavy = describe(&far_over, &opts_at(2048), Tuning::SHIPPED);
    let whole: f64 = far_over.code.functions.iter().map(grow::mass).sum();
    let drawn: f64 = {
        let organism = build(&far_over, &opts_at(2048), Tuning::SHIPPED);
        organism
            .skeleton
            .nodes
            .iter()
            .skip(1)
            .map(|node| grow::mass(&far_over.code.functions[node.func]))
            .sum()
    };
    eprintln!(
        "cap: {} of {} functions drawn, mass {:.1} of {whole:.1} drawn, {:.1} carried",
        heavy.segments,
        far_over.code.functions.len(),
        drawn,
        heavy.mass - drawn
    );
    assert!(
        (heavy.mass - whole).abs() < 1e-6 * whole,
        "capped mass {} against the subject's own {whole}",
        heavy.mass
    );
    assert!(
        heavy.mass - drawn > 0.15 * whole,
        "the carried mass is only {:.1} of {whole:.1} — the control is too weak to \
         notice the conservation rule",
        heavy.mass - drawn
    );
}

/// §12.3's selection order for the segment cap: (`instr_count` desc,
/// `entry_va` asc). A total order, so a cap binding is a deterministic event
/// rather than a scheduler-dependent one (§10.10).
///
/// Mutation: sorting by `entry_va` alone — the address order, which is the
/// order the sidecar carries and therefore the easy mistake — fails with
/// **"the drawn set is §12.3's selection"** and a left-hand side that is
/// `[0, 1, 2, …, 8191]`, the first 8,192 functions by address, because this
/// subject's `instr_count` is deliberately not monotone in the address.
#[test]
fn the_segment_cap_keeps_the_functions_its_selection_order_names() {
    let features = raw_features(Subject {
        functions: 9_000,
        tree: 1_500,
        fanout: 4,
        ..Subject::default()
    });
    let organism = build(&features, &opts_at(2048), Tuning::SHIPPED);

    let mut expected: Vec<usize> = (0..features.code.functions.len()).collect();
    expected.sort_by(|&a, &b| {
        let (fa, fb) = (&features.code.functions[a], &features.code.functions[b]);
        fb.instr_count
            .cmp(&fa.instr_count)
            .then(fa.entry_va.cmp(&fb.entry_va))
    });
    expected.truncate(grow::MAX_SEGMENTS);
    expected.sort_unstable();

    let mut drawn: Vec<usize> = organism
        .skeleton
        .nodes
        .iter()
        .skip(1)
        .map(|node| node.func)
        .collect();
    drawn.sort_unstable();
    assert_eq!(drawn, expected, "the drawn set is §12.3's selection");
}

/// §12.3's **210 symbionts**, driven across its own boundary, with the order
/// it names: (`call_count` desc, library asc).
///
/// Literal 211 and 210 again, for the reason above.
///
/// # Why the prototype's order was not wrong, and why this is still a
/// **value** order
///
/// §12.3 says (`call_count` desc, **library** asc) and the prototype sorted by
/// (`call_count` desc, **index** asc). Those are the *same order* on any
/// sidecar `finalize()` produced, because §3.9 sorts imports by (library asc,
/// symbol asc) and then assigns the indices — so the mutation "drop the
/// library tie-break" is undetectable on a canonical subject, and a test that
/// claimed to catch it would be lying. Measured: it changes nothing on the
/// 211-import subject below.
///
/// What is *not* the same is the order on a **hand-edited** sidecar, which is
/// an input §7.1 says a plate must survive, and that is what the second half
/// of this test drives: imports in a non-canonical index order, where the two
/// comparators **disagree on 210 of 211** records. Mutation: dropping the
/// `library` tie-break there fails with **"the colony is the *value* order
/// §12.3 names"**.
#[test]
fn the_symbiont_cap_binds_at_211_and_not_at_210() {
    let over = features_for(Subject {
        imports: 211,
        libraries: 5,
        tied_calls: true,
        ..Subject::default()
    });
    let under = features_for(Subject {
        imports: 210,
        libraries: 5,
        tied_calls: true,
        ..Subject::default()
    });

    let capped = describe(&over, &opts_at(2048), Tuning::SHIPPED);
    let clear = describe(&under, &opts_at(2048), Tuning::SHIPPED);
    assert!(capped.symbionts_capped, "211 imports must bind the cap");
    assert!(!clear.symbionts_capped, "210 must not");
    assert_eq!(capped.symbionts, symbiont::MAX_SYMBIONTS);
    assert_eq!(clear.symbionts, 210);

    // The set kept is the one §12.3's order names.
    let fringe = symbiont::select(&over);
    let mut chosen: Vec<(u32, &str, &str)> = fringe
        .colonies
        .iter()
        .flat_map(|colony| colony.members.iter())
        .map(|&index| {
            let import = &over.container.imports[index];
            (
                import.call_count,
                import.library.as_str(),
                import.symbol.as_str(),
            )
        })
        .collect();
    chosen.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)).then(a.2.cmp(b.2)));
    let mut expected: Vec<(u32, &str, &str)> = over
        .container
        .imports
        .iter()
        .map(|import| {
            (
                import.call_count,
                import.library.as_str(),
                import.symbol.as_str(),
            )
        })
        .collect();
    expected.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)).then(a.2.cmp(b.2)));
    expected.truncate(symbiont::MAX_SYMBIONTS);
    assert_eq!(chosen, expected, "the colony is §12.3's selection");

    // The order is a **value** order, not an index order. On a canonical
    // sidecar the two agree by §3.9; on a hand-edited one they do not, and
    // this is the half that says which one the plate follows.
    let mut hand_edited = over.clone();
    let count = hand_edited.container.imports.len();
    for (index, import) in hand_edited.container.imports.iter_mut().enumerate() {
        // Reverse the library order against the index order.
        import.library = format!("lib{:03}.so.6", count - index);
    }
    let disagreeing = {
        let imports: &Vec<Import> = &hand_edited.container.imports;
        let mut by_library: Vec<usize> = (0..count).collect();
        by_library.sort_by(|&a, &b| {
            imports[b]
                .call_count
                .cmp(&imports[a].call_count)
                .then_with(|| imports[a].library.cmp(&imports[b].library))
        });
        let mut by_index: Vec<usize> = (0..count).collect();
        by_index.sort_by(|&a, &b| {
            imports[b]
                .call_count
                .cmp(&imports[a].call_count)
                .then(a.cmp(&b))
        });
        by_library
            .iter()
            .zip(&by_index)
            .filter(|(a, b)| a != b)
            .count()
    };
    eprintln!("symbiont order: the two comparators disagree on {disagreeing} of {count}");
    assert!(
        disagreeing > count / 4,
        "the two comparators agree on this subject, so it proves nothing: \
         {disagreeing} of {count}"
    );
    let colony = symbiont::select(&hand_edited);
    let mut got: Vec<(u32, String)> = colony
        .colonies
        .iter()
        .flat_map(|c| c.members.iter())
        .map(|&index| {
            let import = &hand_edited.container.imports[index];
            (import.call_count, import.library.clone())
        })
        .collect();
    got.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut want: Vec<(u32, String)> = hand_edited
        .container
        .imports
        .iter()
        .map(|import| (import.call_count, import.library.clone()))
        .collect();
    want.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    want.truncate(symbiont::MAX_SYMBIONTS);
    assert_eq!(got, want, "the colony is the *value* order §12.3 names");
}

/// §7.4.4's `exeviz:caps`: the caps that bound, in §12.3's **row order**, and
/// nothing when none did.
///
/// §11.8.1 rule 3's pair, both halves: "a render that binds one reports it,
/// and a render that does not is missing the key entirely — a channel that
/// always reports and a channel that never does are both vacuous, and only the
/// pair distinguishes them".
///
/// Mutation: replacing `record_if(bound, ..)` with `record(..)` makes the
/// clear subject report both caps and fails the `is_empty` assertion; swapping
/// the two `record_if` lines fails the order assertion with
/// `["specimen_symbionts", "specimen_segments"]`, which is a legal §12.3 row
/// for some other plate and not for this one.
#[test]
fn the_caps_are_reported_in_the_designs_row_order_and_only_when_bound() {
    let quiet = features_for(Subject::default());
    let clear = build(&quiet, &opts_at(2048), Tuning::SHIPPED);
    assert!(
        caps_of(&clear).is_empty(),
        "nothing bound, nothing reported"
    );

    let both = raw_features(Subject {
        functions: 8_193,
        tree: 2_000,
        imports: 211,
        libraries: 5,
        ..Subject::default()
    });
    let bound = build(&both, &opts_at(2048), Tuning::SHIPPED);
    assert_eq!(
        caps_of(&bound).names(),
        [grow::CAP_SEGMENTS, symbiont::CAP_SYMBIONTS],
        "§12.3's row order is segments then symbionts"
    );

    // …and each alone, so the report is not two names that always travel
    // together.
    let segments_only = raw_features(Subject {
        functions: 8_193,
        tree: 2_000,
        imports: 12,
        ..Subject::default()
    });
    assert_eq!(
        caps_of(&build(&segments_only, &opts_at(2048), Tuning::SHIPPED)).names(),
        [grow::CAP_SEGMENTS]
    );
    let symbionts_only = features_for(Subject {
        imports: 400,
        libraries: 4,
        ..Subject::default()
    });
    assert_eq!(
        caps_of(&build(&symbionts_only, &opts_at(2048), Tuning::SHIPPED)).names(),
        [symbiont::CAP_SYMBIONTS]
    );
}

/// §12.3's size obligation: this plate's cap report is a function of
/// `Features` **alone**, so its 512² and 2048² provenance rows agree by
/// construction and it declares no `CAP_SIZE_WITNESSES` entry.
///
/// > a plate whose report can differ between two canvas sizes must have
/// > provenance goldens at every size where the answer differs.
///
/// Mutation: making either cap depend on `opts.size` — `segments_capped |=
/// opts.size <= 512`, say — fails here with `left: true, right: false`, which
/// is exactly the condition that would oblige a witness row.
#[test]
fn the_cap_report_does_not_depend_on_the_canvas_size() {
    for subject in [
        Subject::default(),
        Subject {
            imports: 400,
            libraries: 4,
            ..Subject::default()
        },
    ] {
        let features = features_for(subject);
        let small = describe(&features, &opts_at(512), Tuning::SHIPPED);
        let large = describe(&features, &opts_at(2048), Tuning::SHIPPED);
        assert_eq!(small.segments_capped, large.segments_capped);
        assert_eq!(small.symbionts_capped, large.symbionts_capped);
        assert_eq!(small.segments, large.segments);
        assert_eq!(small.symbionts, large.symbionts);
    }
}

/// §11.8.1 rule 3's other half, for the caps that *can* bind but do not on
/// anything the golden set renders: a subject **denser than any committed
/// fixture** leaves both caps with room, and the test says how much.
///
/// The name says "past any committed fixture" rather than "on the densest
/// committed parameters", because the subject is synthetic: 512 functions and
/// 64 imports against the corpus's densest 312 and 20 (review G5). The
/// committed half is
/// `every_fixture_grows_a_body_and_leaves_both_caps_clear` in
/// `specimen_corpus.rs`, which drives the real analysis and measures the real
/// headroom — 3.8% of the segment cap and 28.6% of the symbiont one.
#[test]
fn the_caps_stay_clear_at_a_density_past_any_committed_fixture() {
    let features = features_for(Subject {
        functions: 512,
        tree: 200,
        imports: 64,
        libraries: 4,
        ..Subject::default()
    });
    let census = describe(&features, &opts_at(2048), Tuning::SHIPPED);
    let segments = 100.0 * (census.segments as f64) / (grow::MAX_SEGMENTS as f64);
    let symbionts = 100.0 * (census.symbionts as f64) / (symbiont::MAX_SYMBIONTS as f64);
    assert!(
        segments < 90.0 && symbionts < 90.0,
        "segments at {segments:.0}% and symbionts at {symbionts:.0}% of their caps"
    );
    assert!(!census.segments_capped && !census.symbionts_capped);
}

// ---------------------------------------------------------------------------
// The heads, and §7.5's collision constraint
// ---------------------------------------------------------------------------

/// A head at the scale the plate actually draws one, for the filament tests.
fn a_head(reach: f64, gauge: f64, tuning: Tuning) -> (bloom::Bloom, bloom::Throw) {
    let features = features_for(Subject::default());
    let bloom = bloom::decode(&features.code.functions[3]);
    let throw = bloom::Throw {
        at: Point::new(500.0, 500.0),
        axis: 0.4,
        reach,
        gauge,
        darts: tuning.darts,
        separation: tuning.separation,
        budget: 64,
        amplitude: tuning.harmonic,
    };
    (bloom, throw)
}

/// §7.5's collision constraint, measured directly: **the count is fixed and
/// the rejection test is a distance**.
///
/// > what is *not* negotiable is that the count is fixed and the rejection
/// > test is a distance, because a convergence loop or an adaptive count would
/// > break §10 mechanism 4.
///
/// Measured on one head at the plate's own scale, over the rejection
/// distances the sweep rendered: **0.09 → 26 darts kept, 0.18 → 23, 0.30 →
/// 19, 0.60 → 12, 0.90 → 9**, with the closest accepted pair at 0.122, 0.205,
/// 0.319, 0.744 and 0.931 gauge respectively. The shipped 0.60 keeps twelve
/// filaments of thirty-two thrown.
///
/// **No test constrains [`Tuning::darts`] itself**, and this is where to say
/// so: every filament test parametrises over it, so 16 or 64 would be green
/// everywhere. On this same head the three counts keep 9, 12 and 21 at the
/// shipped separation — 64 is not "the same head for twice the throws", it is
/// 75% more filaments — so the count is §7.5's own, the sweep gave no reason
/// to move it, and what chose between the three was looking at the zoomed
/// crops. §7.5 now says that rather than quoting a measurement (review C2).
/// What *is* constrained is the rejection distance, below.
///
/// Mutation: removing the `accepted.iter().any(..)` guard — the prototype,
/// which had no constraint at all — fails with **"separation 0.09 gauge
/// admitted a pair 0.027 gauge apart"**, which is the doubled filament the
/// sweep's zoomed crops show. Making the loop adaptive instead
/// (`while accepted.len() < wanted`) is what §10 mechanism 4 forbids, and the
/// unconstrained control's `len() == darts` assertion is what catches it.
#[test]
fn no_two_filaments_land_closer_than_the_rejection_distance() {
    let gauge = 26.0;
    for separation in [0.09, 0.18, 0.30, 0.60, 0.90] {
        let tuning = Tuning {
            separation,
            ..Tuning::SHIPPED
        };
        let (bloom, throw) = a_head(2.4 * gauge, gauge, tuning);
        let placed = bloom::darts(&bloom, bloom::Form::Needle, throw, 0x1234, noise()).placed;
        let mut closest = f64::INFINITY;
        for (index, a) in placed.iter().enumerate() {
            for b in &placed[index + 1..] {
                closest = closest.min(a.tip.distance(b.tip));
            }
        }
        assert!(
            placed.len() >= 2,
            "separation {separation} left {} filaments — the sweep must stay in \
             the range where the statistic means something",
            placed.len()
        );
        assert!(
            closest >= separation * gauge - 1e-9,
            "separation {separation} gauge admitted a pair {:.3} gauge apart",
            closest / gauge
        );
        eprintln!(
            "separation {separation:.2} gauge: {} of {} darts kept, closest pair {:.3} gauge",
            placed.len(),
            tuning.darts,
            closest / gauge
        );
    }

    // The control: no constraint at all, which is what the prototype drew.
    let tuning = Tuning {
        separation: 0.0,
        ..Tuning::SHIPPED
    };
    let (bloom, throw) = a_head(2.4 * gauge, gauge, tuning);
    let unconstrained = bloom::darts(&bloom, bloom::Form::Needle, throw, 0x1234, noise()).placed;
    assert_eq!(
        unconstrained.len(),
        Tuning::SHIPPED.darts,
        "with no rejection distance every dart is accepted"
    );
    let mut closest = f64::INFINITY;
    for (index, a) in unconstrained.iter().enumerate() {
        for b in &unconstrained[index + 1..] {
            closest = closest.min(a.tip.distance(b.tip));
        }
    }
    assert!(
        closest < 0.05 * gauge,
        "the control must draw a doubled filament: closest pair {:.3} gauge",
        closest / gauge
    );
}

/// §6.3: the dart sequence is **indexed by the dart's identity, not by its
/// position in an iteration**, so nothing about the order the tips are walked
/// can move a filament.
///
/// A running counter across the body is not even *representable* here —
/// [`bloom::darts`] takes no stream — so what this pins is the property that
/// makes that true: dart `k` of head `id` is a function of `(id, k)` and of
/// nothing else. Two consequences are asserted, and both are things an
/// implementation can get wrong:
///
/// * **the head's identity is in the index**, so three heads are three
///   different heads;
/// * **the sequence is a prefix**, so throwing 16 darts gives the first 16 of
///   the 32 — a budget or a count that reshuffled the draw would break the
///   order-independence §6.3 is about.
///
/// Mutation: dropping `id` from the index — `noise.unit(0x1000 + k)`, which is
/// what "seed the layer once and walk it" looks like — makes every head
/// identical and fails the `assert_ne` pair. Reversing the index —
/// `hash2(id, 0x1000 + (darts − k))` — leaves the heads different and fails
/// the prefix assertion.
#[test]
fn the_darts_do_not_depend_on_the_order_the_tips_are_walked() {
    let gauge = 26.0;
    let (bloom, throw) = a_head(2.0 * gauge, gauge, Tuning::SHIPPED);
    let forward: Vec<Vec<(f64, f64)>> = [7_u64, 11, 13]
        .iter()
        .map(|&id| tips_of(&bloom, throw, id))
        .collect();
    let backward: Vec<Vec<(f64, f64)>> = [13_u64, 11, 7]
        .iter()
        .map(|&id| tips_of(&bloom, throw, id))
        .collect();
    assert_eq!(forward[0], backward[2]);
    assert_eq!(forward[1], backward[1]);
    assert_eq!(forward[2], backward[0]);
    // …and three heads are three different heads, so the equality above is not
    // satisfied by every head being the same.
    assert_ne!(forward[0], forward[1]);
    assert_ne!(forward[1], forward[2]);
    // …in their **bearings**, not merely in their lengths: the angle draw and
    // the length draw are two indices, and both have to carry the identity.
    // With every dart accepted, the bearings *are* the draw, so this compares
    // the sequence itself rather than which of it survived the constraint —
    // otherwise an angle draw that lost its identity would still look
    // different from head to head, because the rejection order differs.
    let bearings = |id: u64| -> Vec<u64> {
        bloom::darts(
            &bloom,
            bloom::Form::Rosette,
            bloom::Throw {
                separation: 0.0,
                ..throw
            },
            id,
            noise(),
        )
        .placed
        .iter()
        .map(|dart| (dart.theta * 1e9) as u64)
        .collect()
    };
    assert_ne!(bearings(7), bearings(11));
    assert_ne!(bearings(11), bearings(13));

    // The sequence is a prefix: the first sixteen of thirty-two darts are the
    // sixteen a sixteen-dart throw places.
    let short = bloom::darts(
        &bloom,
        bloom::Form::Rosette,
        bloom::Throw { darts: 16, ..throw },
        7,
        noise(),
    )
    .placed;
    let long = bloom::darts(&bloom, bloom::Form::Rosette, throw, 7, noise()).placed;
    assert!(!short.is_empty() && long.len() > short.len());
    for (a, b) in short.iter().zip(&long) {
        assert!(
            (a.tip.x - b.tip.x).abs() < 1e-12 && (a.tip.y - b.tip.y).abs() < 1e-12,
            "the shorter throw is not a prefix of the longer one"
        );
    }
}

fn tips_of(bloom: &bloom::Bloom, throw: bloom::Throw, id: u64) -> Vec<(f64, f64)> {
    bloom::darts(bloom, bloom::Form::Rosette, throw, id, noise())
        .placed
        .iter()
        .map(|dart| (dart.tip.x, dart.tip.y))
        .collect()
}

fn noise() -> LayerNoise {
    LayerNoise::from_u64(0x5eed_1eaf_c0ff_ee01)
}

/// §7.5's third head correction, measured on the **rendered** head rather
/// than on the profile: "a visible difference between an arithmetic-heavy leaf
/// and a memory-heavy leaf is the whole point of the mechanism".
///
/// Every pair is **both `mov`-dominant**, which is the case §7.5 says the
/// mechanism has to survive — "most x86 is `mov`-dominant, so most heads are
/// droops, and the harmonic differences are invisible at plate size". The two
/// members carry the same mixture entropy, the same purity and the same phase,
/// and differ only in *which* secondary class the mixture leans on, so the
/// habit, the spread, the dart sequence and the ornament are all identical and
/// the harmonic profile is the only thing that can move a pixel. That is
/// §11.8.1 rule 6's control built into the subject: at amplitude **0** the two
/// heads are pixel-identical, so the floor is a measured zero rather than an
/// argument.
///
/// # What this asserts, and what it deliberately does not
///
/// Review C1 took the first version of this test apart, and it was right to.
/// It asserted `1.32 < 0.88` — a two-point comparison on one hand-picked pair
/// at one dart seed — and §7.5 was then written to say "0.88 is where
/// differentiation peaks". On a finer grid the curve is a **plateau** over
/// roughly 0.77–1.10 (72.00 / 71.95 / 72.45 / 71.19) whose argmax is 0.99; the
/// claimed 4.9-point turnover is smaller than the curve's own wobble past it
/// (64.94 → 67.09 → 68.19); across five dart seeds the ordering holds at three;
/// and on two of four sibling pairs the doubling is *worse* than the
/// prototype's 0.44.
///
/// So the assertions are the ones that hold **over the family**, and the
/// numbers are printed for all of it:
///
/// | pair | differing at 0 / 0.44 / 0.88 / 1.32 | clamped at 0.88 / 1.32 |
/// |---|---|---|
/// | Arith / Logic | 0.00 / 58.86 / **71.95** / 67.09 | 9.4 / 40.7 |
/// | Stack / Ret | 0.00 / 54.80 / **71.15** / 62.93 | 11.7 / 38.3 |
/// | Call / Nop | 0.00 / **55.66** / 48.12 / 51.09 | 11.4 / 33.8 |
/// | Shift / SimdInt | 0.00 / **40.46** / 38.63 / 32.59 | 13.6 / 31.4 |
///
/// The bold cell is each row's best amplitude: **the doubling wins on two of
/// the four and loses on the other two**, which is the finding, and the clamp
/// ratio between 1.32 and 0.88 runs 2.31× to 4.33× on all four, which is the
/// property that holds.
///
/// 1. **the mechanism does something**: at amplitude 0 two mixtures draw one
///    head, and at every amplitude above it they do not — on all four pairs;
/// 2. **the clamp is what picks the low end of the plateau**, and that is a
///    deterministic property of the profile rather than an image statistic:
///    the shipped 0.88 clamps a few per cent of the turn where 1.32 clamps
///    tens of per cent, on all four pairs.
///
/// What ships rests on (2). §7.5 no longer claims a maximum.
///
/// Mutation: dropping the amplitude factor from `Bloom::profile` — the
/// mechanism itself — takes every row to 0.00% and fails the first assertion.
#[test]
fn a_heads_silhouette_is_its_instruction_mixture() {
    let family = [
        ("arith/logic", OpClass::Arith, OpClass::Logic),
        ("stack/ret", OpClass::Stack, OpClass::Ret),
        ("call/nop", OpClass::Call, OpClass::Nop),
        ("shift/simd", OpClass::Shift, OpClass::SimdInt),
    ];
    let amplitudes = [0.0, 0.44, 0.88, 1.32];
    let mut floors = 0_usize;

    for (name, first, second) in family {
        let left = mov_dominant_with(first);
        let right = mov_dominant_with(second);
        assert_eq!(left.dominant, OpClass::Mov);
        assert_eq!(right.dominant, OpClass::Mov);
        assert_eq!(
            bloom::form_of(left.dominant),
            bloom::form_of(right.dominant),
            "{name}: the two subjects must share a habit, or the habit is what is measured"
        );
        assert!(
            (left.flatness - right.flatness).abs() < 1e-12
                && (left.purity - right.purity).abs() < 1e-12
                && (left.phase - right.phase).abs() < 1e-12,
            "{name}: the two subjects must differ in their harmonics and nothing else"
        );

        let mut differing = Vec::new();
        let mut clamped = Vec::new();
        for amplitude in amplitudes {
            differing.push(rendered_difference(&left, &right, amplitude));
            clamped.push(clamp_rate(&left, amplitude).max(clamp_rate(&right, amplitude)));
        }
        eprintln!(
            "harmonic {name:<12} differing {:>6.2} {:>6.2} {:>6.2} {:>6.2}  clamped {:>5.1} \
             {:>5.1} {:>5.1} {:>5.1}",
            differing[0],
            differing[1],
            differing[2],
            differing[3],
            clamped[0],
            clamped[1],
            clamped[2],
            clamped[3]
        );

        // (1) The mechanism, over the whole family.
        assert!(
            differing[0] < 1e-9,
            "{name}: with the harmonics off the two heads must be one head: {:.2}%",
            differing[0]
        );
        for (amplitude, difference) in amplitudes.iter().zip(&differing).skip(1) {
            assert!(
                *difference > 20.0,
                "{name}: at amplitude {amplitude} the two mixtures differ over only \
                 {difference:.2}% of their ink"
            );
        }
        floors += 1;

        // (2) The clamp, which is what the shipped amplitude is chosen on.
        assert!(
            clamped[0] <= clamped[1] && clamped[1] <= clamped[2] && clamped[2] <= clamped[3],
            "{name}: the clamp rate must rise with the amplitude: {clamped:?}"
        );
        assert!(
            clamped[2] < 15.0,
            "{name}: the shipped amplitude clamps {:.1}% of the profile",
            clamped[2]
        );
        assert!(
            clamped[3] > 2.0 * clamped[2].max(1.0),
            "{name}: 1.32 must pay for its amplitude in clamping: {:.1}% against {:.1}%",
            clamped[3],
            clamped[2]
        );
    }
    assert_eq!(floors, family.len(), "every pair must be measured");
}

/// A `mov`-dominant mixture leaning on one secondary class, decoded the way
/// the plate decodes one.
fn mov_dominant_with(secondary: OpClass) -> bloom::Bloom {
    let mut mix = [1_u32; 16];
    mix[OpClass::Mov.index()] = 100;
    mix[secondary.index()] = 40;
    let mut function = function_at(0, Subject::default());
    function.opclass_mix_b64 = Function::encode_opclass_mix(&mix);
    bloom::decode(&function)
}

/// Two heads drawn alone on a small canvas; the percentage of the union's
/// inked pixels that only one of them covers.
fn rendered_difference(a: &bloom::Bloom, b: &bloom::Bloom, amplitude: f64) -> f64 {
    let mask = |bloom: &bloom::Bloom| -> Vec<bool> {
        let mut canvas = Canvas::new(256).expect("a canvas");
        canvas.fill(PAPER.to_color());
        let throw = bloom::Throw {
            at: Point::new(128.0, 128.0),
            axis: -core::f64::consts::FRAC_PI_2,
            reach: 96.0,
            gauge: 64.0,
            darts: Tuning::SHIPPED.darts,
            separation: Tuning::SHIPPED.separation,
            budget: 64,
            amplitude,
        };
        let placed = bloom::darts(bloom, bloom::form_of(bloom.dominant), throw, 0x99, noise());
        bloom::draw(
            &mut canvas,
            bloom,
            bloom::form_of(bloom.dominant),
            throw,
            &placed.placed,
            1.4,
            ink_at(0.4, 1.0),
            INK_DEEP.to_color_alpha(VEIL_ALPHA),
        );
        let ground = f64::from(PAPER.to_srgb8()[1]);
        canvas
            .pixmap()
            .pixels()
            .iter()
            .map(|pixel| {
                let colour = pixel.demultiply();
                f64::from(colour.green()) < ground - 12.0
            })
            .collect()
    };
    let (left, right) = (mask(a), mask(b));
    let union = left
        .iter()
        .zip(&right)
        .filter(|(l, r)| **l || **r)
        .count()
        .max(1);
    let differ = left.iter().zip(&right).filter(|(l, r)| l != r).count();
    100.0 * (differ as f64) / (union as f64)
}

/// How often the profile's `[0.12, 2.4]` clamp bites, over one turn.
fn clamp_rate(bloom: &bloom::Bloom, amplitude: f64) -> f64 {
    let samples = 720;
    let clamped = (0..samples)
        .filter(|&index| {
            let theta = crate::canvas::TAU * f64::from(index) / f64::from(samples);
            let mut raw = 1.0;
            for (j, &a) in bloom.harm.iter().enumerate() {
                raw += amplitude * a * libm::cos(((j + 2) as f64) * (theta + bloom.phase));
            }
            !(0.12..=2.4).contains(&raw)
        })
        .count();
    100.0 * (clamped as f64) / f64::from(samples)
}

/// §7.5's first head correction: the flowering set is a **rank** over the
/// body's own tips, "so a sparse binary flowers freely and a dense one is
/// selective".
///
/// Mutation: ranking over every grown node instead of over the tips — which
/// is what "the top 12% of functions" would mean before grafting and de-comb
/// move most of them off the tips — fails with **`0.2 of 275 tips is 55;
/// left: 80, right: 55`**, and the nodes it picks are not tips at all.
#[test]
fn the_head_fraction_is_a_rank_over_the_bodys_own_tips() {
    let features = features_for(Subject {
        functions: 400,
        tree: 150,
        ..Subject::default()
    });
    for fraction in [0.20, 0.12, 0.08] {
        let tuning = Tuning {
            head_fraction: fraction,
            ..Tuning::SHIPPED
        };
        let organism = build(&features, &opts_at(2048), tuning);
        let census = organism.census(&features);
        let wanted = ((census.tips as f64) * fraction).round() as usize;
        assert_eq!(
            census.flowering, wanted,
            "{fraction} of {} tips is {wanted}",
            census.tips
        );

        // Every head sits on a tip, and no un-flowered tip outranks a flowered
        // one.
        let mut flowered: Vec<u32> = Vec::new();
        for head in &organism.heads {
            let node = &organism.skeleton.nodes[head.node];
            assert!(node.leaf, "a head must sit on a tip");
            flowered.push(features.code.functions[node.func].instr_count);
        }
        let smallest_flowered = flowered.iter().copied().min().unwrap_or(0);
        let largest_bare = organism
            .skeleton
            .tips()
            .into_iter()
            .filter(|tip| !organism.heads.iter().any(|head| head.node == *tip))
            .map(|tip| features.code.functions[organism.skeleton.nodes[tip].func].instr_count)
            .max()
            .unwrap_or(0);
        assert!(
            smallest_flowered >= largest_bare,
            "a bare tip of {largest_bare} instructions outranks a flowered one of \
             {smallest_flowered}"
        );
    }
}

/// §7.5's "head size up **in proportion**", as the ink it is chosen to match.
///
/// The rule under test is `head_reach_gauge`: the head *area* is up by the
/// reciprocal of the fraction, so `Σ radius²` over the flowering set is
/// invariant. Measured on the plate's own heads at 2048², **in gauge units**
/// over §7.5's three fractions: **20% → 240.1, 12% → 241.0, 8% → 245.2**, a
/// spread of **2.1%**.
///
/// In gauge units and not in pixels, because the fit responds to the head
/// pads: a lower fraction makes bigger heads, the fit then scales the whole
/// body down to keep them on the sheet, and measured in canvas pixels the same
/// three rows differ by 34% — all of it the fit and none of it this rule.
///
/// The other reading is a live control in the same test: radius up by the
/// whole ratio gives **240.1 / 401.6 / 613.1**, a spread of **155.3%**.
///
/// Mutation: deleting the `(HEAD_FRACTION_BASE / head_fraction)` factor
/// altogether, so the head size does not answer the fraction at all, fails the
/// first assertion with a 63% spread the other way.
#[test]
fn head_size_is_matched_ink_against_the_head_fraction() {
    let features = features_for(Subject {
        functions: 400,
        tree: 150,
        ..Subject::default()
    });
    let mut totals: Vec<(f64, f64)> = Vec::new();
    for fraction in [0.20, 0.12, 0.08] {
        let organism = build(
            &features,
            &opts_at(2048),
            Tuning {
                head_fraction: fraction,
                ..Tuning::SHIPPED
            },
        );
        // In **gauge units**, not canvas pixels: the fit scales the head and
        // the gauge together, and the rule under test is `head_reach_gauge`
        // rather than the fit. Measured in pixels the three rows differ by
        // 34%, all of it the fit responding to the bigger pads a lower
        // fraction asks for.
        let area: f64 = organism
            .heads
            .iter()
            .map(|head| (head.reach / organism.gauge) * (head.reach / organism.gauge))
            .sum();
        totals.push((fraction, area));
        eprintln!("head fraction {fraction:.2}: Σ reach² = {area:.3e}");
    }
    let spread = |values: &[f64]| {
        let low = values.iter().copied().fold(f64::INFINITY, f64::min);
        let high = values.iter().copied().fold(0.0_f64, f64::max);
        (high - low) / low
    };
    let shipped: Vec<f64> = totals.iter().map(|(_, area)| *area).collect();
    // The control: the *length* reading, radius up by the whole ratio rather
    // than by its square root, applied to the same heads.
    let control: Vec<f64> = totals
        .iter()
        .map(|(fraction, area)| area * (HEAD_FRACTION_BASE / fraction))
        .collect();
    eprintln!(
        "matched ink: area rule spread {:.1}%, length rule spread {:.1}% ({control:.3?})",
        100.0 * spread(&shipped),
        100.0 * spread(&control)
    );
    assert!(
        spread(&shipped) < 0.15,
        "the three fractions are not at matched ink: {totals:?}"
    );
    assert!(
        spread(&control) > 4.0 * spread(&shipped),
        "the control must be the unmatched reading: {:.1}% against {:.1}%",
        100.0 * spread(&control),
        100.0 * spread(&shipped)
    );
}

/// §7.5's global ink budget: it "caps total filament count **over the tips the
/// body actually grew**", and never from `callees_out == 0` on the features,
/// "which after grafting is the wrong number and drew half a million filaments
/// into `bat`".
///
/// Mutation: taking the budget's divisor from
/// `features.code.functions.iter().filter(|f| f.callees_out == 0).count()` —
/// the prototype's rejected number — fails with `left: 16, right: 40`, because
/// grafting turns most nodes into tree leaves and the two counts differ by
/// 2.5× on this subject.
#[test]
fn the_ink_budget_comes_from_the_grown_body_not_from_callees_out() {
    let features = features_for(Subject {
        functions: 900,
        tree: 400,
        ..Subject::default()
    });
    let census = describe(&features, &opts_at(2048), Tuning::SHIPPED);
    let by_features = features
        .code
        .functions
        .iter()
        .filter(|function| function.callees_out == 0)
        .count();
    assert_ne!(
        census.tips, by_features,
        "the two counts must differ, or this test cannot tell them apart"
    );
    assert_eq!(
        census.per_head,
        (FILAMENT_BUDGET / census.flowering).clamp(FILAMENTS_MIN, FILAMENTS_MAX),
        "the allotment is the budget over the grown body's flowering tips"
    );
    // The budget binds where it is meant to: a body with enough heads gets
    // fewer filaments each, and the total stays under the budget.
    assert!(
        census.filaments <= FILAMENT_BUDGET,
        "{} filaments against a budget of {FILAMENT_BUDGET}",
        census.filaments
    );
    let dense = raw_features(Subject {
        functions: 8_000,
        tree: 3_000,
        ..Subject::default()
    });
    let crowded = describe(&dense, &opts_at(2048), Tuning::SHIPPED);
    assert!(
        crowded.per_head < FILAMENTS_MAX,
        "the budget must bind on a dense body: {} per head over {} heads",
        crowded.per_head,
        crowded.flowering
    );
    assert!(crowded.filaments <= FILAMENT_BUDGET);
}

// ---------------------------------------------------------------------------
// §7.2.3's subject gauge
// ---------------------------------------------------------------------------

/// §7.2.3 tier 1: this plate's variable mark families are quoted against a
/// gauge in the population, `N^(−1/2)` in the plane, and **never in canvas
/// units**.
///
/// Two properties, and the second is the one that catches a canvas-quoted
/// mark: the gauge scales as `N^(−1/2)` between two subject sizes inside the
/// clamp band, and the whole composition is **dimensionless in the canvas** —
/// the same subject at 512² and 2048² produces the same gauge as a fraction of
/// the plate, so a mark is the same size *on the page* at both.
///
/// §7.2.3 also lists **segment length and girth**, and they are gauged through
/// the weight share rather than by an explicit `N` term: measured, the mean
/// half-width is **0.0282 gauges** on a 79-tip body and **0.0244** on a
/// 1,330-tip one, 13% apart. The *widest* mark is not gauged — the trunk
/// saturates at the canvas-quoted `px(7.6)`, so it runs 0.079 against 0.181
/// gauges between the same two — which is defensible for a one-off mark and is
/// recorded here rather than left for a reader to find (review G6).
///
/// Measured: the pure gauge runs **49.411 px at 400 tips and 24.705 px at
/// 1,600** — exactly a factor of two for four times the population — and on
/// the plate a 79-tip body is engraved at 40.7 px against a 1,330-tip body at
/// 24.8 px, the first of those held by the legibility ceiling before the fit
/// rescales it. The mean head is **2.941 gauges** on the sparse subject and
/// **2.385** on the dense one.
///
/// Mutation: quoting the head's radius in reference pixels — `px(30.0)`, which
/// is what the prototype did before its `bloom_scale` — leaves the first
/// assertions passing (the gauge itself is untouched) and fails the last:
/// `reach/gauge` then reads 0.60 against 1.10 between the two subject sizes,
/// which is exactly what "a mark family whose population scales with a
/// `Features` count may not have its size quoted in canvas units" forbids.
#[test]
fn the_marks_are_subject_gauged_and_not_quoted_in_canvas_units() {
    let sparse = features_for(Subject {
        functions: 120,
        tree: 40,
        ..Subject::default()
    });
    let dense = features_for(Subject {
        functions: 1_920,
        tree: 600,
        ..Subject::default()
    });

    // The law itself, on the pure function, inside the clamp band: four times
    // the population is exactly half the mark.
    let extent = 2048.0 * EXTENT_FRAC;
    let (few, many) = (gauge(extent, 400), gauge(extent, 1_600));
    eprintln!("gauge: 400 tips → {few:.3} px, 1,600 tips → {many:.3} px");
    assert!(
        (few - 2.0 * many).abs() < 1e-9,
        "the gauge is not N^(-1/2): {few:.3} and {many:.3}"
    );
    // …and both legibility bounds are reachable, which is what makes them
    // bounds rather than decoration (§7.2.3).
    assert!((gauge(extent, 4) - extent * GAUGE_CEILING).abs() < 1e-9);
    assert!((gauge(extent, 1_000_000) - extent * GAUGE_FLOOR).abs() < 1e-9);

    let small = describe(&sparse, &opts_at(2048), Tuning::SHIPPED);
    let big = describe(&dense, &opts_at(2048), Tuning::SHIPPED);
    eprintln!(
        "on the plate: {} tips → {:.1} px, {} tips → {:.1} px",
        small.tips, small.gauge, big.tips, big.gauge
    );
    assert!(
        big.gauge < small.gauge,
        "a denser body must be engraved with smaller marks"
    );

    // …and the composition is dimensionless: the gauge is the same fraction of
    // the plate at both canvas sizes.
    for features in [&sparse, &dense] {
        let at_512 = describe(features, &opts_at(512), Tuning::SHIPPED);
        let at_2048 = describe(features, &opts_at(2048), Tuning::SHIPPED);
        let scaled = at_512.gauge * 4.0;
        assert!(
            (scaled - at_2048.gauge).abs() < 1e-6 * at_2048.gauge,
            "the gauge is canvas-quoted: {:.3} px at 512² against {:.3} px at 2048²",
            at_512.gauge,
            at_2048.gauge
        );
    }

    // …and the heads are quoted in it, which is the family §7.2.3 names.
    let reach_in_gauges = |features: &Features| -> f64 {
        let organism = build(features, &opts_at(2048), Tuning::SHIPPED);
        let total: f64 = organism.heads.iter().map(|head| head.reach).sum();
        total / (organism.heads.len().max(1) as f64) / organism.gauge
    };
    let (a, b) = (reach_in_gauges(&sparse), reach_in_gauges(&dense));
    eprintln!("mean head reach: {a:.3} gauges (sparse), {b:.3} gauges (dense)");
    assert!(
        (a - b).abs() < 0.30 * a.max(b),
        "the head is not gauged: {a:.3} against {b:.3} gauge units"
    );

    // §7.2.3 lists "segment length and girth" as subject-gauged too, and they
    // are gauged **through the weight share** rather than by an explicit `N`
    // term: a segment's half-width is `weight/total` raised to 0.40, and the
    // total grows with the population. The *ceiling* is not — the trunk
    // saturates at the canvas-quoted `px(7.6)` — so the mean is what is
    // asserted and the widest mark is what is reported (review G6).
    let girth_in_gauges = |features: &Features| -> (f64, f64) {
        let organism = build(features, &opts_at(2048), Tuning::SHIPPED);
        let widths: Vec<f64> = organism
            .skeleton
            .nodes
            .iter()
            .skip(1)
            .map(|node| node.h1 / organism.gauge)
            .collect();
        let mean = widths.iter().sum::<f64>() / (widths.len().max(1) as f64);
        let widest = widths.iter().copied().fold(0.0_f64, f64::max);
        (mean, widest)
    };
    let (sparse_mean, sparse_widest) = girth_in_gauges(&sparse);
    let (dense_mean, dense_widest) = girth_in_gauges(&dense);
    eprintln!(
        "mean girth: {sparse_mean:.4} gauges (sparse), {dense_mean:.4} (dense); \
         widest {sparse_widest:.3} against {dense_widest:.3}"
    );
    assert!(
        (sparse_mean - dense_mean).abs() < 0.30 * sparse_mean.max(dense_mean),
        "the girth is not gauged: {sparse_mean:.4} against {dense_mean:.4}"
    );
}

// ---------------------------------------------------------------------------
// The capsule, and the eye it must not be
// ---------------------------------------------------------------------------

/// Which interior a control capsule draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Interior {
    /// The shipped one: an areolate rosette at the golden angle.
    Areolate,
    /// The prototype's, and this port's first render: a bare disc inside a
    /// ring, with the entropy read as rays around it.
    RingAndRays,
    /// The first repair: a star polygon `{M/k}` strung across the interior.
    StarPolygon,
}

/// §7.5: "**Struts must not converge on the centre**: any ringed disc with a
/// bright convergent middle becomes an eye, and the eye is then the only thing
/// anyone looks at."
///
/// The statistic is what an eye *is*: a middle that carries no ink while the
/// ring around it does. It is measured as the inked fraction of the capsule's
/// central disc (`r < 0.28 R`) against the inked fraction of the annulus
/// between `0.34 R` and `0.72 R` — both inside the inner shell, so the shells
/// themselves cannot flatter either number.
///
/// §11.8.1 rule 6 asks for the control with the suspected artefact taken out,
/// and this statistic is an image statistic on a picture I chose, so it
/// carries **both** rejected interiors as live controls: the prototype's ring
/// and rays, and the star polygon that was this port's first repair. The
/// numbers, re-measured on every run:
///
/// | interior | centre inked | annulus inked | ratio |
/// |---|---|---|---|
/// | ring and rays (prototype) | 0.0% | 18.9% | **0.00** |
/// | star polygon (first repair) | 0.3% | 1.3% | **0.21** |
/// | **areolate (shipped)** | **24.0%** | **26.0%** | **0.92** |
///
/// Not converging is *necessary and not sufficient*, which is why the
/// prototype's interior fails a test its own rule passes: nothing in it
/// reaches the centre, and the centre is still a pupil.
///
/// Mutation: leaving the interior blank inside `0.55 R` — which is what the
/// shells and struts alone draw — fails with **"the capsule's middle is a
/// pupil: 0.00 of the annulus's ink"**. Replacing the areolate rosette with
/// either control fails the same assertion at its own row's ratio.
#[test]
fn the_capsule_has_no_eye() {
    let features = features_for(Subject::default());
    let mut measured: Vec<(Interior, f64, f64)> = Vec::new();
    for interior in [
        Interior::RingAndRays,
        Interior::StarPolygon,
        Interior::Areolate,
    ] {
        let (centre, annulus) = capsule_ink(&features, interior);
        measured.push((interior, centre, annulus));
        eprintln!(
            "{interior:?}: centre {:.1}% inked, annulus {:.1}% inked, ratio {:.2}",
            100.0 * centre,
            100.0 * annulus,
            centre / annulus.max(1e-9)
        );
    }
    let ratio = |kind: Interior| -> f64 {
        let row = measured
            .iter()
            .find(|(which, _, _)| *which == kind)
            .expect("every interior is measured");
        row.1 / row.2.max(1e-9)
    };
    assert!(
        ratio(Interior::RingAndRays) < 0.10,
        "the prototype's interior must be the eye it is a control for: {:.2}",
        ratio(Interior::RingAndRays)
    );
    assert!(
        ratio(Interior::StarPolygon) < 0.30,
        "the star polygon must still draw a pupil: {:.2}",
        ratio(Interior::StarPolygon)
    );
    assert!(
        ratio(Interior::Areolate) > 0.70,
        "the capsule's middle is a pupil: {:.2} of the annulus's ink",
        ratio(Interior::Areolate)
    );
    // …and the shipped interior actually draws something, so the ratio is not
    // 1.0 because both regions are blank.
    let shipped = measured
        .iter()
        .find(|(which, _, _)| *which == Interior::Areolate)
        .expect("the shipped interior");
    assert!(
        shipped.1 > 0.10 && shipped.2 > 0.10,
        "the capsule is empty: {:.1}% / {:.1}%",
        100.0 * shipped.1,
        100.0 * shipped.2
    );
}

/// Draw one capsule alone and measure the two regions.
fn capsule_ink(features: &Features, interior: Interior) -> (f64, f64) {
    let size = 512_u32;
    let radius = 190.0_f64;
    let at = Point::new(256.0, 256.0);
    let mut canvas = Canvas::new(size).expect("a canvas");
    canvas.fill(PAPER.to_color());
    let px = |value: f64| value * 0.25;
    let noise = LayerNoise::from_u64(0x0ca9_51e5_0ca9_51e5);
    match interior {
        Interior::Areolate => capsule(&mut canvas, features, at, radius, &px, noise),
        _ => control_capsule(&mut canvas, features, at, radius, &px, noise, interior),
    }

    let ground = f64::from(PAPER.to_srgb8()[1]);
    let pixels = canvas.pixmap().pixels();
    let mut centre = (0_u64, 0_u64);
    let mut annulus = (0_u64, 0_u64);
    for y in 0..size {
        for x in 0..size {
            let dx = f64::from(x) + 0.5 - at.x;
            let dy = f64::from(y) + 0.5 - at.y;
            let r = (dx * dx + dy * dy).sqrt() / radius;
            let inked = u64::from(
                f64::from(pixels[(y * size + x) as usize].demultiply().green()) < ground - 10.0,
            );
            if r < 0.28 {
                centre.0 += inked;
                centre.1 += 1;
            } else if (0.34..0.72).contains(&r) {
                annulus.0 += inked;
                annulus.1 += 1;
            }
        }
    }
    (
        (centre.0 as f64) / (centre.1.max(1) as f64),
        (annulus.0 as f64) / (annulus.1.max(1) as f64),
    )
}

/// The two rejected interiors, kept in the suite as live controls: the same
/// shells and struts, with the interior the plate does **not** draw.
fn control_capsule(
    canvas: &mut Canvas,
    features: &Features,
    at: Point,
    r: f64,
    px: &impl Fn(f64) -> f64,
    noise: LayerNoise,
    interior: Interior,
) {
    let ink_c = INK_DEEP.to_color_alpha(0.95);
    let faint = INK_DEEP.to_color_alpha(0.55);
    for (k, (rr, w)) in [(1.00_f64, 1.20_f64), (0.78, 0.55)].into_iter().enumerate() {
        let profile = ink::blob(at, 240, |a| {
            r * rr * (1.0 + 0.018 * libm::sin(7.0 * a + (k as f64)))
        });
        ink::stroke_ring(canvas, &profile, ink_c, px(w));
    }
    let sections = &features.container.sections;
    let n = sections.len().clamp(8, 40);
    for i in 0..n {
        let a = crate::canvas::TAU * (i as f64) / (n as f64) + 0.11;
        let inner = r * CAPSULE_BAND;
        let outer = r * 1.02;
        ink::fill_taper(
            canvas,
            &[
                Point::new(at.x + inner * libm::cos(a), at.y + inner * libm::sin(a)),
                Point::new(at.x + outer * libm::cos(a), at.y + outer * libm::sin(a)),
            ],
            px(1.2),
            px(0.35),
            ink_c,
        );
    }
    match interior {
        Interior::RingAndRays => {
            // The prototype: a third shell at 0.40 R and the entropy read as
            // rays outward from it. Nothing converges on the centre, and the
            // centre is a pupil anyway.
            let profile = ink::blob(at, 240, |a| r * 0.40 * (1.0 + 0.018 * libm::sin(7.0 * a)));
            ink::stroke_ring(canvas, &profile, ink_c, px(0.50));
            let curve = entropy_rosette(features, ROSETTE_SLOTS);
            for (i, value) in curve.iter().enumerate() {
                let Some(e) = value else { continue };
                let a = crate::canvas::TAU * (i as f64) / (ROSETTE_SLOTS as f64);
                let outer = r * (0.46 + 0.50 * e.clamp(0.0, 1.0));
                let inner = r * 0.40;
                ink::fill_taper(
                    canvas,
                    &[
                        Point::new(at.x + inner * libm::cos(a), at.y + inner * libm::sin(a)),
                        Point::new(at.x + outer * libm::cos(a), at.y + outer * libm::sin(a)),
                    ],
                    px(0.75),
                    px(0.22),
                    faint,
                );
            }
        }
        Interior::StarPolygon => {
            let m = features.container.sections.len().clamp(9, 31);
            let skip = (m / 2).saturating_sub(1).max(2);
            let vertex = |i: usize| {
                let a = crate::canvas::TAU * (i as f64) / (m as f64) + 0.11;
                let rr = r * CAPSULE_BAND;
                Point::new(at.x + rr * libm::cos(a), at.y + rr * libm::sin(a))
            };
            for i in 0..m {
                for step in [skip, skip.saturating_sub(2).max(2)] {
                    ink::hairline(
                        canvas,
                        &[vertex(i), vertex((i + step) % m)],
                        INK_DEEP.to_color_alpha(0.42),
                        px(0.42),
                    );
                }
            }
            let _ = noise;
        }
        Interior::Areolate => unreachable!("the shipped interior is not a control"),
    }
}

/// §4.8 names this rosette as one of the three **VA-space consumers** of the
/// entropy curve: "for each section in §3.9 order, the file interval maps
/// linearly to VA interval … A window's file interval is intersected with each
/// section's file interval".
///
/// The subject below is one where the two orders genuinely differ: two
/// sections whose VA order is the reverse of their file order, which is
/// ordinary in a PE and reachable in an ELF. Reading the curve in file order
/// then produces a *different rosette* — **all 144 slots** differ — and this
/// test is what says which one the plate draws.
///
/// Mutation: replacing the `map.file_off(va)` lookup with the file-order index
/// — the prototype's `curve[i * curve.len() / m]` — fails with **"slot 0 reads
/// VA 0x1000: left Some(0.1708984375), right Some(0.3408203125)"**.
#[test]
fn the_rosette_reads_the_entropy_curve_in_va_order() {
    let mut features = features_for(Subject {
        sections: 2,
        ..Subject::default()
    });
    // Reverse the VA order against the file order: section 0 holds the first
    // half of the file at the *higher* address.
    let half = FILE_SIZE / 2;
    features.container.sections[0].va = 0x9000;
    features.container.sections[0].file_off = 0;
    features.container.sections[0].file_size = half;
    features.container.sections[0].vsize = half;
    features.container.sections[1].va = 0x1000;
    features.container.sections[1].file_off = half;
    features.container.sections[1].file_size = half;
    features.container.sections[1].vsize = half;

    let va_order = entropy_rosette(&features, ROSETTE_SLOTS);
    let curve = &features.bytes.entropy.values_q;
    let file_order: Vec<Option<f64>> = (0..ROSETTE_SLOTS)
        .map(|i| {
            let index = i * curve.len() / ROSETTE_SLOTS;
            Some(f64::from(curve[index.min(curve.len() - 1)]) / 4096.0)
        })
        .collect();
    let differing = va_order
        .iter()
        .zip(&file_order)
        .filter(|(a, b)| a != b)
        .count();
    eprintln!("rosette: {differing} of {ROSETTE_SLOTS} slots differ between VA and file order");
    assert!(
        differing > ROSETTE_SLOTS / 4,
        "the two orders agree on this subject, so it proves nothing: {differing} of \
         {ROSETTE_SLOTS} slots differ"
    );

    // …and the VA reading is the one §4.8 defines: slot `i` samples the VA
    // `lo + (hi − lo)·i/slots` and reads the window containing its file offset.
    let map = AddressMap::from_sections(&features.container.sections);
    let window = u64::from(features.bytes.entropy.window);
    let (lo, hi) = (0x1000_u64, 0x9000 + half);
    for (i, value) in va_order.iter().enumerate() {
        let va = lo + (hi - lo) * (i as u64) / (ROSETTE_SLOTS as u64);
        let expected = map.file_off(va).map(|offset| {
            let index = (offset / window) as usize;
            f64::from(curve[index.min(curve.len() - 1)]) / 4096.0
        });
        assert_eq!(*value, expected, "slot {i} reads VA {va:#x}");
    }
    // A VA backed by no file bytes leaves a vacancy rather than a zero.
    assert!(
        va_order.iter().any(Option::is_none),
        "the gap between the two sections must leave vacancies"
    );
}

// ---------------------------------------------------------------------------
// The symbionts
// ---------------------------------------------------------------------------

/// §7.5: colonies are "**suppressed wherever the body has no outline**, so
/// nothing floats detached", and they are seated on "the organism's own
/// measured outline (not a circle)".
///
/// Mutation: replacing `rim_at`'s `None` with a fallback radius — seating on a
/// circle, which is what the rule forbids — fails with **"every symbiont found
/// an outline, so the suppression rule is untested on this subject: 24 of
/// 24"**, against the 22 the body actually has an outline under. Replacing the *rim* with a constant
/// fails the second assertion, because every symbiont then sits at one radius.
#[test]
fn a_colony_is_suppressed_where_the_body_has_no_outline() {
    let features = features_for(Subject {
        functions: 60,
        tree: 20,
        imports: 24,
        libraries: 3,
        ..Subject::default()
    });
    let organism = build(&features, &opts_at(2048), Tuning::SHIPPED);
    let fringe = &organism.fringe;
    assert_eq!(fringe.selected, 24);

    let mut canvas = Canvas::new(2048).expect("a canvas");
    canvas.fill(PAPER.to_color());
    let seated = symbiont::draw(
        &mut canvas,
        &features,
        fringe,
        &organism.skeleton,
        organism.centre,
        organism.extent,
        2048.0 * SHEET_BOUND,
        1.0,
        LayerNoise::from_u64(0x5417),
        ACCENT,
        ACCENT_COOL,
        INK_DEEP.to_color_alpha(0.45),
        false,
    );
    eprintln!("symbionts: {} selected, {seated} seated", fringe.selected);
    assert!(
        seated < fringe.selected,
        "every symbiont found an outline, so the suppression rule is untested \
         on this subject: {seated} of {}",
        fringe.selected
    );
    assert!(seated > 0, "no symbiont found the body at all");

    // The outline is the body's, not a circle: the rim varies with bearing.
    let rim = &organism.skeleton.rim;
    let low = rim.iter().copied().fold(f64::INFINITY, f64::min);
    let high = rim.iter().copied().fold(0.0_f64, f64::max);
    assert!(
        high > 1.5 * low.max(1.0),
        "the rim is a circle: {low:.1} to {high:.1}"
    );
}

/// The fringe's own containment: a colony is clipped to the sheet's bound, so
/// "nothing the plate draws leaves the sheet" is structural rather than lucky.
///
/// The bound is a **guard**, and this is the honest account of it: it does not
/// bind on any committed fixture or on any of the three dogfood subjects —
/// measured, it changes **0 pixels** of `kernel32` at 2048² — because the fit
/// window (0.448) and the sheet's bound (0.480) leave the colonies room. What it does is make the corpus
/// test's 2% margin a property of the geometry instead of an accident of the
/// current constants: without it a colony can reach `0.448 + 0.066 = 0.514` of
/// the canvas from the centre — past the sheet's own edge, and well inside the
/// margin `the_fit_keeps_every_organism_inside_its_own_sheet` asserts.
///
/// §11.8.1 rule 3's shape for a bound that cannot bind on real material:
/// drive it directly.
///
/// Measured: clipping the colony to twelve pixels past the body's own outline
/// takes its ink from **26,360 px to 22,114** and leaves **0 px** past the
/// bound in either case. Clamping the *stalk* alone was not enough — a polyp's
/// cilia and a crozier's curl reach past their own tip, and 376 px of colony
/// escaped — which is why `symbiont::FORM_OVERSHOOT` exists.
///
/// Mutation: removing the `.min((bound - seat) / FORM_OVERSHOOT)` clamp leaves
/// the tight-bound render identical to the loose one and fails the first
/// assertion; dropping `FORM_OVERSHOOT` to 1.0 — clamping the stalk and not
/// the form — puts **376 px past the bound**, printed as *"tight 22 seated /
/// 23895 px inked / 376 beyond"*. That mutation trips the ink assertion first
/// (23,895 px is not a tenth down on 26,360), so the escape is read off the
/// printed line rather than off the failure message.
#[test]
fn a_colony_is_clipped_to_the_sheets_own_bound() {
    let features = features_for(Subject {
        functions: 60,
        tree: 20,
        imports: 24,
        libraries: 3,
        ..Subject::default()
    });
    let organism = build(&features, &opts_at(2048), Tuning::SHIPPED);
    let ink_beyond = |bound: f64| -> (usize, u64, u64) {
        let mut canvas = Canvas::new(2048).expect("a canvas");
        canvas.fill(PAPER.to_color());
        let seated = symbiont::draw(
            &mut canvas,
            &features,
            &organism.fringe,
            &organism.skeleton,
            organism.centre,
            organism.extent,
            bound,
            1.0,
            LayerNoise::from_u64(0x5417),
            ACCENT,
            ACCENT_COOL,
            INK_DEEP.to_color_alpha(0.45),
            false,
        );
        let ground = f64::from(PAPER.to_srgb8()[1]);
        let pixels = canvas.pixmap().pixels();
        let mut beyond = 0_u64;
        let mut inked = 0_u64;
        for y in 0..2048_u32 {
            for x in 0..2048_u32 {
                if f64::from(pixels[(y * 2048 + x) as usize].demultiply().green()) >= ground - 10.0
                {
                    continue;
                }
                inked += 1;
                let dx = f64::from(x) + 0.5 - organism.centre.x;
                let dy = f64::from(y) + 0.5 - organism.centre.y;
                if (dx * dx + dy * dy).sqrt() > bound + 2.0 {
                    beyond += 1;
                }
            }
        }
        (seated, beyond, inked)
    };
    let rim_max = organism
        .skeleton
        .rim
        .iter()
        .copied()
        .fold(0.0_f64, f64::max);
    let (loose_seated, loose_beyond, loose_ink) = ink_beyond(2048.0 * SHEET_BOUND);
    // Twelve pixels past the outline: every colony is clipped to a stub, and a
    // stub under four pixels is not drawn at all.
    let (tight_seated, tight_beyond, tight_ink) = ink_beyond(rim_max + 12.0);
    eprintln!(
        "colony bound: loose {loose_seated} seated / {loose_ink} px inked / {loose_beyond} \
         beyond, tight {tight_seated} seated / {tight_ink} px inked / {tight_beyond} beyond"
    );
    assert!(
        tight_ink < (loose_ink * 9) / 10,
        "the bound does not bind even when driven: {tight_ink} px against {loose_ink}"
    );
    assert_eq!(tight_beyond, 0, "a colony reached past the bound");
    assert_eq!(
        loose_beyond, 0,
        "a colony reached past the sheet's own bound"
    );
    assert!(loose_ink > 0, "no colony was drawn at all");
}

/// §7.5: "Form family is a hash of the library name — plume, polyp, ray,
/// crozier — so `libc.so.6` grows the same colony wherever it appears".
///
/// Mutation: collapsing the four forms to one fails with **"Polyp is
/// unreachable: [Plume, Plume, …]"**; hashing the library's *index* instead of
/// its name — which is what "the same colony wherever it appears" forbids —
/// leaves the reachability assertions passing and fails the last two, since
/// `form_of` would no longer be a function of the name at all.
#[test]
fn a_librarys_form_is_a_hash_of_its_name() {
    let forms: Vec<symbiont::Form> = [
        "libc.so.6",
        "libm.so.6",
        "kernel32.dll",
        "ntdll.dll",
        "libstdc++.so.6",
        "advapi32.dll",
        "(unbound)",
        "libpthread.so.0",
    ]
    .iter()
    .map(|name| symbiont::form_of(name))
    .collect();
    // Every form is reachable, so the family is four families and not one.
    for form in [
        symbiont::Form::Plume,
        symbiont::Form::Polyp,
        symbiont::Form::Ray,
        symbiont::Form::Crook,
    ] {
        assert!(forms.contains(&form), "{form:?} is unreachable: {forms:?}");
    }
    // …and it is the *name* that decides, so one library is one colony
    // wherever it appears.
    assert_eq!(
        symbiont::form_of("libc.so.6"),
        symbiont::form_of("libc.so.6")
    );
    assert_ne!(
        symbiont::form_of("libc.so.6"),
        symbiont::form_of("libc.so.7"),
        "one byte of the name must be able to change the form"
    );
}

// ---------------------------------------------------------------------------
// The furniture, the render, and the port
// ---------------------------------------------------------------------------

/// §7.4.5's `Integral` contract: the caption "must cover at least what the
/// shared band carries — filename, format/arch/size, fingerprint prefix, plate
/// id and version, tool version — in the plate's own typography".
///
/// The prototype carried the filename alone, which is the one place its
/// caption was short of the band.
///
/// Mutation: dropping the second line — the shape the prototype shipped —
/// fails with **"the fingerprint prefix: ELF64 · X86-64 · 24,576 BYTES · 120
/// FUNCTIONS ·"**, and the plate id, version and tool version go with it.
#[test]
fn the_caption_carries_what_the_shared_band_carries() {
    let features = features_for(Subject::default());
    let lines = legend_lines(&features);
    let all = lines.join(" · ");

    assert!(all.contains("ELF64"), "the format: {all}");
    assert!(all.contains("X86-64"), "the architecture: {all}");
    assert!(all.contains("24,576 BYTES"), "the size: {all}");
    assert!(
        all.contains(&features.identity.fingerprint[..16].to_uppercase()),
        "the fingerprint prefix: {all}"
    );
    assert!(all.contains("SPECIMEN V1"), "the plate and version: {all}");
    assert!(
        all.contains(&format!("EXEVIZ {}", TOOL_VERSION.to_uppercase())),
        "the tool version: {all}"
    );
    // …and the filename, which the title carries.
    assert!(features
        .input
        .filename
        .to_uppercase()
        .contains("SPECIMEN-SAMPLE.ELF"));

    // Every character the caption sets is in the stroke font's repertoire
    // (§7.4.4: the emitted repertoire and the font's coverage are the same 191
    // scalars, asserted in both directions).
    for line in lines
        .iter()
        .chain(std::iter::once(&features.input.filename))
    {
        for ch in crate::png::transliterate_latin1(line)
            .to_uppercase()
            .chars()
        {
            assert!(font::has_glyph(ch), "the font cannot set {ch:?} in {line}");
        }
    }
}

/// The plate is a pure function of its sidecar, at both sizes, with furniture
/// on and off — §10's promise, from inside one process.
///
/// §11.4's harness is what proves it across processes; this is what catches an
/// iteration-order dependence introduced between two of its runs.
#[test]
fn the_plate_is_a_pure_function_of_its_sidecar() {
    let features = features_for(Subject::default());
    for size in [512_u32, 2048] {
        for furniture in [true, false] {
            let opts = RenderOpts::new(size, furniture);
            let first = Specimen.render(&features, &opts).expect("it renders");
            let second = Specimen.render(&features, &opts).expect("it renders");
            assert_eq!(
                first.pixmap.data(),
                second.pixmap.data(),
                "two renders at {size}² differ"
            );
            assert_eq!(first.caps, second.caps);
        }
    }
}

/// Degenerate-but-valid sidecars render rather than erroring (§7.1: "zero
/// functions, one section, an empty class map — are not errors: they render").
///
/// The `Tier::Code` gate is the CLI's, not the plate's: a plate handed an empty
/// code tier still has to produce a sheet.
#[test]
fn a_degenerate_sidecar_renders() {
    for subject in [
        Subject {
            functions: 0,
            tree: 0,
            imports: 0,
            sections: 1,
            entry: false,
            ..Subject::default()
        },
        Subject {
            functions: 1,
            tree: 1,
            imports: 0,
            sections: 1,
            ..Subject::default()
        },
        Subject {
            functions: 12,
            tree: 12,
            imports: 400,
            libraries: 1,
            ..Subject::default()
        },
    ] {
        let features = features_for(subject);
        for size in [512_u32, 2048] {
            let rendered = Specimen
                .render(&features, &RenderOpts::new(size, true))
                .expect("a degenerate sidecar renders");
            assert_eq!(rendered.pixmap.width(), size);
        }
    }
}

/// §11.8.1 rule 4: the **parameter-reconstruction check**.
///
/// Every parameter is held at [`Tuning::PROTOTYPE`] and the shipped geometry is
/// run over a synthetic subject built to §7.5's published `ls` **shape** — 327
/// functions in 197 components with 186 singletons and an entry component of
/// one. The tally the growth reports is asserted against the published
/// numbers, and the shipped tuning is run over the same subject in the same
/// test so the three numbers the design deliberately changed are visible as a
/// diff rather than as an assertion nobody can check.
///
/// Measured here: the prototype's parameters flower **36 of 181 tips** and
/// place **1,152 filaments** with no constraint at all; the shipped ones
/// flower **22** and place **367**, which is the "fewer, heavier, more
/// deliberate filaments" the prototype's own report asked for.
///
/// Mutation: any change to the forest, the graft or the de-comb that loses or
/// duplicates a component fails the first three assertions, which are §7.5's
/// own table for this subject.
#[test]
fn the_prototypes_parameters_reproduce_its_published_tally() {
    // §7.5's `ls` row: 327 functions, 197 components, 186 singletons, entry
    // component of 1. 186 singletons + 1 entry singleton + 10 multi-function
    // components = 197, and 327 − 187 = 140 functions across those ten.
    let features = ls_shaped();
    assert_eq!(features.code.functions.len(), 327);

    let prototype = describe(&features, &opts_at(2048), Tuning::PROTOTYPE);
    assert_eq!(prototype.components, 197, "§7.5's `ls` component count");
    assert_eq!(prototype.singletons, 187, "§7.5's 186 dust plus the entry");
    assert_eq!(prototype.segments, 327);
    assert_eq!(prototype.limbs, grow::LIMBS);
    assert!(prototype.max_laterals <= grow::RAMIFY);

    // The prototype's own head rule: "the top fifth of tips by `instr_count`
    // flower".
    assert_eq!(
        prototype.flowering,
        ((prototype.tips as f64) * 0.20).round() as usize
    );
    // …and with no rejection distance, every dart lands.
    assert_eq!(
        prototype.filaments,
        prototype
            .thrown
            .min(prototype.flowering * prototype.per_head)
    );

    let shipped = describe(&features, &opts_at(2048), Tuning::SHIPPED);
    eprintln!(
        "prototype: {} of {} tips flower, {} filaments; shipped: {} of {} tips, {} filaments",
        prototype.flowering,
        prototype.tips,
        prototype.filaments,
        shipped.flowering,
        shipped.tips,
        shipped.filaments
    );
    // The body is the same body — only the ornament changed.
    assert_eq!(shipped.segments, prototype.segments);
    assert_eq!(shipped.tips, prototype.tips);
    assert_eq!(shipped.components, prototype.components);
    // …and the three numbers §7.5 changed did change, in the direction it says.
    assert!(
        shipped.flowering < prototype.flowering,
        "head count down: {} against {}",
        shipped.flowering,
        prototype.flowering
    );
    assert!(
        shipped.filaments < prototype.filaments,
        "fewer, more deliberate filaments: {} against {}",
        shipped.filaments,
        prototype.filaments
    );
}

/// A subject with §7.5's published `ls` shape.
fn ls_shaped() -> Features {
    let mut features = raw_features(Subject {
        functions: 327,
        tree: 0,
        fanout: 3,
        imports: 24,
        libraries: 3,
        ..Subject::default()
    });
    // Ten components of fourteen functions each, then 187 singletons — 197
    // components, 186 of them dust beside the entry point's own.
    let mut edges = Vec::new();
    for component in 0..10_u32 {
        let base = 1 + component * 14;
        for child in 1..14_u32 {
            edges.push(CallEdge {
                from: base + (child - 1) / 3,
                to: CallTarget::Function(base + child),
                count: 1 + child % 4,
            });
        }
    }
    // The import edges stay, so the fringe still has something to seat.
    edges.extend(
        features
            .code
            .call_edges
            .iter()
            .filter(|edge| matches!(edge.to, CallTarget::Import(_)))
            .cloned(),
    );
    edges.sort_by(CallEdge::canonical_cmp);
    features.code.call_edges = edges;
    features.finalize();
    features
}

/// §11.3.1's closed-contour rule, for this plate's three closed families: the
/// capsule's two shells, the rosette's pores, and the rosette head's shell.
///
/// > a shape that closes is stroked closed. One contour, through
/// > `canvas::ring_path`, whose `debug_assert!` refuses an open run;
/// > `canvas::polyline_path` carries the mirror assertion and refuses a ring.
///
/// The enforcement is the pair of assertions in the foundation, and this test
/// is what *exercises* them: a whole render in a `debug_assertions` build
/// walks every one of those call sites, so a family stroked with the wrong
/// helper aborts the test rather than shipping a seam. What is asserted here
/// directly is the two properties the assertions cannot see for themselves —
/// that [`ink::blob`] hands back a profile that is **not** yet a ring (so a
/// caller cannot pass it to `ring_path` by accident), and that [`ink::ring`]
/// makes one that is.
///
/// Mutation: making [`ink::blob`] return `0..=n` instead of `0..n` — a
/// profile that is already a ring, so a caller could stroke it open without
/// either assertion firing — fails with **"a profile is its distinct points:
/// left 25, right 24"**. Stroking the capsule's shells with `ink::hairline`
/// instead, which is what the prototype did through its own `PathBuilder`,
/// aborts this test and every other rendering test in this file with
/// "polyline_path was handed a closed ring".
#[test]
fn every_closed_contour_is_stroked_closed() {
    let profile = ink::blob(Point::new(10.0, 10.0), 24, |_| 5.0);
    assert_eq!(profile.len(), 24, "a profile is its distinct points");
    assert!(
        !crate::canvas::is_ring(&profile),
        "blob must not hand back a ring: ring_path is the only way to close one"
    );
    let closed = ink::ring(&profile);
    assert!(crate::canvas::is_ring(&closed));
    assert_eq!(closed.len(), 25);
    assert_eq!(closed[0], closed[24]);

    // …and the render itself walks the three families, under the foundation's
    // assertions. (This is the half that would abort rather than fail.)
    let features = features_for(Subject::default());
    let rendered = Specimen
        .render(&features, &RenderOpts::new(512, true))
        .expect("it renders");
    assert_eq!(rendered.pixmap.width(), 512);
}

// ---------------------------------------------------------------------------
// The mirror (§7.5's Authored list), and the one thing that makes it honest
// ---------------------------------------------------------------------------

/// §7.5 authorises the bilateral symmetry and earns the permission with one
/// clause: the fine detail is "**redrawn from a different noise salt so the
/// halves answer rather than copy each other**".
///
/// Half this plate's ink carries no independent data — the mirrored half is a
/// whole-arena reflection, every `func` drawn twice — and §7.2.2 names this
/// plate as the worked example of what that permission covers. The clause is
/// the price, so the clause needs a test: without it the plate is a photocopy
/// and the *Authored* list is wrong about what it authorised.
///
/// Two halves of one assertion, because the permission has two halves:
///
/// * the **body** is an exact reflection — that is what "grown exactly once"
///   means, and a mirror that drifted would be a second body drawn from no
///   data;
/// * the **filaments** are not — every dart differs.
///
/// Mutation: `MIRROR_SALT = 0` — a literal photocopy — leaves the first half
/// passing and fails the second on the first head, with the two dart lists
/// identical member for member. Review S1 measured 537 of 537 filaments
/// identical under it, with the whole suite otherwise green.
#[test]
fn the_mirrored_half_answers_rather_than_copies() {
    let features = features_for(Subject {
        functions: 200,
        tree: 80,
        ..Subject::default()
    });
    let organism = build(&features, &opts_at(2048), Tuning::SHIPPED);
    let mirror = organism.skeleton.mirrored(organism.centre.x);

    // The body: an exact reflection about the plate's own axis.
    let mut points = 0_usize;
    let mut worst = 0.0_f64;
    for (near, far) in organism.skeleton.nodes.iter().zip(&mirror.nodes) {
        assert_eq!(near.func, far.func, "the mirror is the same body");
        for (a, b) in near.spine.iter().zip(&far.spine) {
            points += 1;
            worst = worst
                .max((2.0 * organism.centre.x - a.x - b.x).abs())
                .max((a.y - b.y).abs());
        }
    }
    assert!(points > 1_000, "only {points} spine points compared");
    assert!(worst < 1e-9, "the mirror is not a reflection: {worst:e} px");

    // The filaments: redrawn, on both salts, for every flowering head.
    let noise = LayerNoise::from_seed(&layer_seed(&fingerprint_of(&features), ID, LAYER_FILAMENT));
    let mut compared = 0_usize;
    let mut shared = 0_usize;
    for head in &organism.heads {
        let near = organism.darts_for(head, &organism.skeleton, 0, noise);
        let far = organism.darts_for(head, &mirror, MIRROR_SALT, noise);
        // **Lengths**, not tips: the mirrored head sits at a reflected position
        // and its bearings are reflected with it, so a tip comparison differs
        // whatever the salt does and would pass on a photocopy. The length is
        // the part the salt draws.
        for (a, b) in near.placed.iter().zip(&far.placed) {
            compared += 1;
            if (a.len - b.len).abs() < 1e-12 {
                shared += 1;
            }
        }
    }
    eprintln!(
        "mirror: {points} spine points reflect exactly; {shared} of {compared} filaments shared"
    );
    assert!(compared > 100, "only {compared} filaments compared");
    assert_eq!(
        shared, 0,
        "{shared} of {compared} filaments are a photocopy — §7.5's salt clause is what \
         permits the mirror, and it is doing nothing"
    );
}

// ---------------------------------------------------------------------------
// The capsule's remaining two mechanisms
// ---------------------------------------------------------------------------

/// The areolate rosette's pore is **sized by the entropy at its own bearing**,
/// which is the whole of §7.5's "the entropy curve read round as a rosette"
/// once the reading order is settled.
///
/// `the_rosette_reads_the_entropy_curve_in_va_order` tests the *helper*; this
/// tests the *drawing*. Two subjects whose curves differ must draw different
/// capsules, and a subject whose curve is flat must draw a capsule whose pores
/// are all one size — both of which a constant pore satisfies vacuously in one
/// direction and fails in the other, so the test asserts the pair.
///
/// Mutation: replacing `spacing * (0.20 + 0.46 · e)` with the constant
/// `spacing * 0.43` — the rosette stops reading the entropy value and becomes
/// 144 identical dots — makes the flat-curve and varied-curve capsules
/// **pixel-identical** and fails the first assertion. Review F4 found that
/// mutation green across the whole workspace.
#[test]
fn the_rosette_pore_is_sized_by_the_entropy_it_stands_for() {
    let varied = features_for(Subject::default());
    let mut flat = varied.clone();
    for value in &mut flat.bytes.entropy.values_q {
        *value = 2_048;
    }

    let capsule_of = |features: &Features| -> (Vec<u8>, u64) {
        let mut canvas = Canvas::new(512).expect("a canvas");
        canvas.fill(PAPER.to_color());
        capsule(
            &mut canvas,
            features,
            Point::new(256.0, 256.0),
            190.0,
            &|value: f64| value * 0.25,
            LayerNoise::from_u64(0x0ca9_51e5_0ca9_51e5),
        );
        let ground = f64::from(PAPER.to_srgb8()[1]);
        let pixels: Vec<u8> = canvas
            .pixmap()
            .pixels()
            .iter()
            .map(|pixel| pixel.demultiply().green())
            .collect();
        let inked = pixels
            .iter()
            .filter(|green| f64::from(**green) < ground - 10.0)
            .count() as u64;
        (pixels, inked)
    };
    let (varied_px, varied_ink) = capsule_of(&varied);
    let (flat_px, flat_ink) = capsule_of(&flat);
    let differing = varied_px
        .iter()
        .zip(&flat_px)
        .filter(|(a, b)| a != b)
        .count();
    eprintln!(
        "rosette pores: {differing} px differ between a varied and a flat curve \
         ({varied_ink} vs {flat_ink} inked)"
    );
    assert!(
        differing > 500,
        "a flat entropy curve draws the same capsule as a varied one — the pore is not \
         reading the value ({differing} px differ)"
    );

    // …and the flat curve's own pores are all one size, which is what says the
    // difference above is the *value* and not some other per-slot draw.
    let flat_rosette = entropy_rosette(&flat, ROSETTE_SLOTS);
    let mut sizes: Vec<u64> = flat_rosette
        .iter()
        .flatten()
        .map(|value| (value * 1e9) as u64)
        .collect();
    sizes.dedup();
    assert_eq!(sizes.len(), 1, "a flat curve must read as one value");
    assert!(flat_ink > 0 && varied_ink > 0, "the capsule drew nothing");
}

/// §7.5's fit rule, at the one input it cannot measure: **a body with no
/// spines**.
///
/// A sidecar with no code tier renders (§7.1) and has no extent, so the fit
/// ratio is `size · WINDOW_HALF_W / 1.0` — 917 at 2048² — and the capsule is
/// the only thing left to scale. The guard is what stops that, and
/// [`FIT_CEILING`] is the backstop behind it.
///
/// Mutation: `measured = true` — the guard removed — draws the capsule at the
/// ceiling's 4× and fails with **"the capsule reaches 0.186 of the canvas"**
/// against the 10% bound. Review F2 found that the guard as shipped could be
/// deleted with the whole workspace green, because no committed fixture
/// reaches it: the sparsest has one function and therefore a spine.
///
/// [`FIT_CEILING`] is **not** guarded by this test, and saying so is the
/// honest half: with the guard in place the ceiling is a bound behind a bound.
/// Measured over 1, 2, 3, 6 and 12-function subjects the fit runs 1.507,
/// 0.727, 0.725, 0.966 and 0.997 — a body with any segment at all reaches at
/// least the capsule's radius, so the ratio stays near 1 and the clamp is
/// never consulted. It stays because the arithmetic that produces it is a
/// ratio over a measurement, and §10 mechanism 4's answer to an unbounded
/// ratio is a fixed bound rather than a hope.
#[test]
fn the_capsule_is_not_scaled_up_when_there_is_no_body_to_fit() {
    let features = features_for(Subject {
        functions: 0,
        tree: 0,
        fanout: 1,
        imports: 0,
        sections: 1,
        entry: false,
        ..Subject::default()
    });
    assert!(
        features.code.functions.is_empty(),
        "the subject must be bodiless"
    );

    for size in [512_u32, 2048] {
        let opts = RenderOpts::new(size, true);
        let rendered = Specimen
            .render(&features, &opts)
            .expect("a bodiless sidecar renders");
        // Against the plate's **own ground**, not against a luminance
        // threshold: the vignette darkens a corner by up to 37 codes, and a
        // threshold counts that as ink — measured, it put the "furthest ink"
        // at 0.679 of the canvas on a sheet whose only mark is the capsule.
        // §11.8.1 rule 6: build the control with the confound in it.
        let ground = render_ground(&features, &opts).expect("the ground renders");
        let drawn = rendered.pixmap.pixels();
        let bare = ground.pixmap.pixels();
        let centre = (f64::from(size) * 0.5, f64::from(size) * 0.462);
        let mut furthest = 0.0_f64;
        for y in 0..size {
            // The caption is furniture and sits at the foot by design.
            if f64::from(y) > 0.88 * f64::from(size) {
                continue;
            }
            for x in 0..size {
                let index = (y * size + x) as usize;
                if drawn[index] == bare[index] {
                    continue;
                }
                let dx = f64::from(x) + 0.5 - centre.0;
                let dy = f64::from(y) + 0.5 - centre.1;
                furthest = furthest.max((dx * dx + dy * dy).sqrt() / f64::from(size));
            }
        }
        eprintln!(
            "bodiless at {size}²: ink reaches {:.3} of the canvas",
            furthest
        );
        assert!(
            furthest > 0.01,
            "nothing was drawn at all, so this test cannot see the capsule grow"
        );
        assert!(
            furthest < 0.10,
            "the capsule reaches {furthest:.3} of the canvas on a body with no extent"
        );
    }
}

/// §7.4.2's gamut discipline, in the form that is honest for a plate that
/// applies neither the hue nudge nor the chroma perturbation.
///
/// > A test asserts that every anchor of every family **and every authored
/// > palette in `plates/*/`** stays inside sRGB at all 25 hue nudges lane 1 can
/// > produce and at the chroma perturbation's bound.
///
/// Those two mechanisms belong to the shared-families path (§7.4.2): lane 1
/// nudges a *family's* hue and the `"palette"` layer seed perturbs a family's
/// chroma. This plate's palette is **authored** (§7.2.5) and fixed — five
/// anchors, no lane, no seed — so the nudged form would assert a property of
/// colours the plate never draws. Measured: `INK_DEEP` leaves gamut at +6° and
/// again at chroma +0.01, and neither is reachable here.
///
/// What is asserted instead is every colour this plate can actually put on the
/// page: the five anchors, the ink ramp the girth drives sampled across its
/// whole range, and the paper at both ends of the grain's own excursion.
///
/// Mutation: pushing `ACCENT`'s chroma to 0.20 — a saturated vermilion that
/// looks plausible in the source — fails with `accent … is outside sRGB`.
#[test]
fn every_colour_this_plate_can_draw_is_inside_srgb() {
    let inside = crate::palette::is_in_gamut;
    for (name, colour) in [
        ("paper", PAPER),
        ("ink-deep", INK_DEEP),
        ("ink-pale", INK_PALE),
        ("accent", ACCENT),
        ("accent-cool", ACCENT_COOL),
    ] {
        assert!(inside(colour), "{name} {colour:?} is outside sRGB");
    }
    // The ramp between the two inks, which is what every segment is drawn in.
    for step in 0..=32 {
        let t = f64::from(step) / 32.0;
        let mixed = INK_DEEP.mix(INK_PALE, t);
        assert!(inside(mixed), "the ink ramp at {t:.2} is outside sRGB");
    }
    // The paper at both ends of the grain's excursion (§7.2.1's exempt ground
    // texture still has to be printable).
    for swing in [-1.0_f64, 1.0] {
        let shifted = PAPER.shift_lightness(swing * PAPER_GRAIN * 1.35);
        assert!(
            inside(shifted),
            "the paper grain at {swing} is outside sRGB"
        );
    }
}
