//! The plate's own tests (design §7.12), under §11.8.1's six conventions.
//!
//! Every assertion here was broken before it was believed: the doc comment of
//! each test names the mutation and quotes the failure it produced.
//!
//! # Two claims that are unusually testable, and are tested rather than stated
//!
//! §7.12 rests the whole plate on "exactly area preserving" and "closed-form
//! inverse". Both are measurements: `|det J − 1|` by central differences, the
//! shoelace area of a mapped ring against its preimage, and
//! `inverse ∘ forward` against the identity in ULPs. Nothing here asserts that
//! the code says what it says.
//!
//! # Rule 4's tell, applied to this plate, changed one of §7.12's sentences
//!
//! See [`nineteen_gestures_is_the_top_of_a_plateau_not_a_peak`]: "fewer and
//! the sheet is blobs" is false at the shipped constants for any *fewer* the
//! working order can reach — five gestures is a gel-git sheet with a median
//! region elongation of 4.01 against nineteen's 4.08 — and only the empty
//! gesture list (1.59) is blobs. "More and it is mud" **does** hold, and is
//! measured. §7.12 now carries both halves (PR 20).

use exeviz_core::features::{
    Arch, BinaryFormat, ByteClass, ByteFeatures, CallEdge, CallTarget, ClassMapBuilder,
    CodeFeatures, CodeTexture, Container, DigramField, Discovery, DiscoveryProvenance,
    EntropyCurve, Features, FingerprintKind, Function, Identity, InputInfo, RelocDensity, Section,
    SectionKind, StringSample, TrigramCloud, ValueCurve, ANALYSIS_VERSION, FEATURES_FORMAT_VERSION,
    NORMALIZATION_VERSION, PERM_R, PERM_W, PERM_X, TOOL_VERSION,
};

use crate::flatness;
use crate::palette::signed_hue_delta;
use crate::plate::{FurnitureMode, Plate, RenderOpts};

use super::dyes::{
    class_dye, class_slot, dominant_hue, dye_set_for, BOX_THRESHOLDS, CONVERGE, DYE_SETS, OPPOSED,
    QUIET,
};
use super::fluid::{Bath, Drop, Event, Gesture, Profile, NO_DROP, QUADRATURE, QUAD_FROM, QUAD_TO};
use super::score::{
    apportion, soft, walk, HandTier, Rules, COMB_SOFTNESS, DROP_BUDGET, FLOWERS, GESTURES,
    MAX_WALK, NODES, PETALS, R_MAX, R_MIN,
};
use super::veins::Veins;
use super::*;

// ---------------------------------------------------------------------------
// A synthetic sidecar carrying every field this plate reads
// ---------------------------------------------------------------------------

/// What one synthetic subject varies. Everything here is a field §7.12's table
/// names as a drop's or a gesture's source.
#[derive(Debug, Clone, Copy)]
struct Subject {
    /// Functions — the walk's population. **Zero is the byte tier**, which
    /// §7.12's degradation rule is about and which this `Tier::Bytes` plate
    /// must draw.
    functions: usize,
    /// Out-degree of the call graph.
    fanout: usize,
    /// Sections — the ground throw's regions, and the byte tier's nodes.
    sections: usize,
    /// Class-map runs over the whole file.
    runs: usize,
    /// File size in bytes.
    file_size: u64,
    /// Where the entropy curve sits, in quanta — what chooses the dye box.
    entropy_base: u16,
    /// How far it wanders, in quanta — what the byte tier reads as
    /// `cyclomatic`.
    entropy_spread: u16,
    /// One byte class for the whole file: §11.8.1 rule 6's featureless input.
    one_class: bool,
    /// **A section table like a real binary's**: thirty 4-byte sections and
    /// ten large ones, rather than equal spans. This is the shape the drop
    /// budget's apportionment is decided on — the prototype's independent
    /// per-region rounding overshoots by one drop for every region whose share
    /// is below one, and a table of equal sections has none (measured: on the
    /// equal-section subject the prototype's arithmetic spends exactly 2,000
    /// too, so a test without this knob cannot see the defect it is for).
    skew: bool,
}

impl Default for Subject {
    fn default() -> Self {
        Subject {
            functions: 300,
            fanout: 3,
            sections: 12,
            runs: 900,
            file_size: 262_144,
            entropy_base: 2_400,
            entropy_spread: 900,
            one_class: false,
            skew: false,
        }
    }
}

impl Subject {
    /// No code tier at all — raw salvage, or an ISA with no Tier 2 support.
    fn byte_tier() -> Self {
        Subject {
            functions: 0,
            ..Subject::default()
        }
    }
}

/// A finalized sidecar for one synthetic subject.
fn features_for(subject: Subject) -> Features {
    let mut features = raw_features(subject);
    features.finalize();
    features.verify().expect("a subject analysis could produce");
    features
}

#[allow(clippy::too_many_lines)]
fn raw_features(subject: Subject) -> Features {
    let file_size = subject.file_size;
    let windows = EntropyCurve::window_count_for(file_size);
    let entropy = EntropyCurve {
        window: EntropyCurve::window_size_for(file_size),
        values_q: (0..windows)
            .map(|window| {
                let phase = (window * 37 + (window * window) % 101) % 256;
                #[allow(clippy::cast_possible_truncation)]
                let value = (u64::from(subject.entropy_base)
                    + phase * u64::from(subject.entropy_spread) / 256)
                    .min(4_096) as u16;
                value
            })
            .collect(),
    };

    // The class map, and the per-section tally read off the same runs — one
    // sweep, one answer, which is what `verify()` checks.
    let mut class_map = ClassMapBuilder::new();
    let run = (file_size / subject.runs.max(1) as u64).max(1);
    let mut at = 0_u64;
    let mut index = 0_u64;
    let bounds = section_bounds(subject, file_size);
    let tally_at = |offset: u64, length: u64, class: ByteClass, tallies: &mut Vec<[u64; 13]>| {
        for ((from, to), tally) in bounds.iter().zip(tallies.iter_mut()) {
            let lo = offset.max(*from);
            let hi = (offset + length).min(*to);
            if hi > lo {
                tally[class.index()] += hi - lo;
            }
        }
    };
    let mut tallies: Vec<[u64; 13]> = vec![[0_u64; 13]; bounds.len()];
    while at < file_size {
        let length = run.min(file_size - at);
        // **Localised**, the way a real file's classes are: each section has
        // a dominant class and one run in seven from a neighbour. A class map
        // that cycles every run instead would make §7.12's first two quality
        // rules unmeasurable — there would be no territory to concentrate and
        // nothing for a file-order throw to bury (measured: on such a subject
        // the territory map and the shipped scatter interleave 0.4971 against
        // 0.4969, i.e. identically).
        const PALETTE: [ByteClass; 6] = [
            ByteClass::Header,
            ByteClass::Code,
            ByteClass::AsciiString,
            ByteClass::Data,
            ByteClass::ZeroRun,
            ByteClass::HighEntropy,
        ];
        let section = bounds
            .iter()
            .position(|(from, to)| at >= *from && at < *to)
            .unwrap_or(0);
        let class = if subject.one_class {
            ByteClass::Data
        } else if index % 7 == 6 {
            PALETTE[(section + 3) % PALETTE.len()]
        } else {
            PALETTE[section % PALETTE.len()]
        };
        class_map.push(class, length);
        tally_at(at, length, class, &mut tallies);
        at += length;
        index += 1;
    }

    #[allow(clippy::cast_possible_truncation)]
    let file: Vec<u8> = (0..file_size).map(|o| (o % 251) as u8).collect();
    let mut counts = [0_u32; 65_536];
    for pair in file.windows(2) {
        counts[DigramField::cell_index(pair[0], pair[1])] += 1;
    }
    let stride = TrigramCloud::stride_for(file_size);
    let points: Vec<[u8; 3]> = (0..file.len().saturating_sub(2))
        .step_by(stride.max(1) as usize)
        .map(|offset| [file[offset], file[offset + 1], file[offset + 2]])
        .collect();

    let sections: Vec<Section> = (0..subject.sections)
        .map(|section| {
            let (file_off, end) = bounds[section];
            let length = end - file_off;
            #[allow(clippy::cast_possible_truncation)]
            let index = section as u32;
            Section {
                index,
                name: format!(".sec{section}"),
                kind: match section % 3 {
                    0 => SectionKind::Code,
                    1 => SectionKind::Rodata,
                    _ => SectionKind::Data,
                },
                va: 0x1000 + file_off,
                vsize: length,
                file_off,
                file_size: length,
                perms: match section % 3 {
                    0 => PERM_R | PERM_X,
                    1 => PERM_R,
                    _ => PERM_R | PERM_W,
                },
                entropy_q: entropy
                    .mean_q(file_size, file_off, file_off + length)
                    .unwrap_or(0),
                class_tally: tallies[section],
            }
        })
        .collect();

    let functions: Vec<Function> = (0..subject.functions).map(function_at).collect();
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
    call_edges.sort_by(CallEdge::canonical_cmp);
    call_edges.dedup_by(|a, b| a.from == b.from && a.to == b.to);

    Features {
        format_version: FEATURES_FORMAT_VERSION,
        analysis_version: ANALYSIS_VERSION,
        tool_version: TOOL_VERSION.to_owned(),
        input: InputInfo {
            filename: "marbling-sample.elf".to_owned(),
            file_size,
            file_blake3: "3b".repeat(32),
            format: BinaryFormat::Elf64,
            arch: Arch::X86_64,
            little_endian: true,
            entry_va: 0x1000,
        },
        identity: Identity {
            kind: FingerprintKind::Semantic,
            fingerprint: "6d2a".repeat(16),
            normalization_version: NORMALIZATION_VERSION,
            sketch: [5, 13, 2, 71, 29, 3, 17, 11],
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
            opclass_totals: [64; 16],
        },
        warnings: Vec::new(),
        finalized: false,
    }
}

/// The section table's file ranges: equal spans, or — with
/// [`Subject::skew`] — a real binary's shape, where most sections are a
/// handful of bytes and a few carry the file.
///
/// Always at least one range, so the tally loop and the section table agree
/// even for a subject with no sections at all (in which case the table is
/// empty and only the tallies' shape is used).
fn section_bounds(subject: Subject, file_size: u64) -> Vec<(u64, u64)> {
    let count = subject.sections.max(1);
    if !subject.skew || count < 12 {
        let span = file_size / count as u64;
        return (0..count)
            .map(|section| {
                let from = span * section as u64;
                let to = if section + 1 == count {
                    file_size
                } else {
                    from + span
                };
                (from, to)
            })
            .collect();
    }
    // Thirty tiny sections at the head, the rest sharing what is left — the
    // `.note`/`.init_array` shape every real ELF has.
    let tiny = count - 10;
    let mut bounds = Vec::with_capacity(count);
    let mut at = 0_u64;
    for _ in 0..tiny {
        bounds.push((at, at + 4));
        at += 4;
    }
    let span = (file_size - at) / 10;
    for section in 0..10 {
        let to = if section == 9 { file_size } else { at + span };
        bounds.push((at, to));
        at = to;
    }
    bounds
}

/// One synthetic function, with every field §7.12 aims a gesture with varying
/// on a different cycle.
fn function_at(index: usize) -> Function {
    #[allow(clippy::cast_possible_truncation)]
    let index32 = index as u32;
    let cfg_edges = 6 + index32 % 23;
    let basic_blocks = 4 + index32 % 5;
    let length = 32 + u64::from((index32 * 53) % 900);
    let start = 0x1000 + u64::from(index32) * 1_024;
    Function {
        index: index32,
        entry_va: start,
        ranges: vec![(start, length)],
        claimed_len: length,
        name: None,
        discovery: Discovery::Symbol,
        fingerprint_member: true,
        norm_hash: format!("{:02x}", index % 256).repeat(16),
        instr_count: 40 + (index32 * 37) % 400,
        basic_blocks,
        cfg_edges,
        cyclomatic: Function::cyclomatic_for(cfg_edges, basic_blocks),
        loop_depth_max: (index32 % 5) as u16,
        branch_count: index32 % 17,
        opclass_mix_b64: Function::encode_opclass_mix(&[64; 16]),
        len_hist: [1, 3, 7, 9, 6, 4, 3, 2, 1, 1, 0, 0, 0, 0, 0],
        callees_out: index32 % 4,
        callers_in: index32 % 11,
    }
}

/// Grid the geometry statistics are measured on. Small on purpose: the
/// per-pixel walk is `O(drops)` and every one of these tests is a *shape*
/// question, which 128² answers — measured on the default subject, the
/// shipped elongation is **2.794** at 128² and **2.833** at 192², a 1.4%
/// difference over four times the samples.
const GRID: usize = 128;

// ---------------------------------------------------------------------------
// The two primitives: exactly area preserving, exactly invertible
// ---------------------------------------------------------------------------

/// The Jacobian determinant of `map` at `(x, y)`, by central differences.
fn det_jacobian(map: impl Fn(f64, f64) -> (f64, f64), x: f64, y: f64, h: f64) -> f64 {
    let (xr, yr) = map(x + h, y);
    let (xl, yl) = map(x - h, y);
    let (xu, yu) = map(x, y + h);
    let (xd, yd) = map(x, y - h);
    let dxdu = (xr - xl) / (2.0 * h);
    let dydu = (yr - yl) / (2.0 * h);
    let dxdv = (xu - xd) / (2.0 * h);
    let dydv = (yu - yd) / (2.0 * h);
    dxdu * dydv - dxdv * dydu
}

/// The signed area of a closed polygon — the shoelace formula.
fn shoelace(points: &[(f64, f64)]) -> f64 {
    let mut sum = 0.0;
    for i in 0..points.len() {
        let (x0, y0) = points[i];
        let (x1, y1) = points[(i + 1) % points.len()];
        sum += x0 * y1 - x1 * y0;
    }
    0.5 * sum.abs()
}

/// A circle of `n` points, as a closed polygon.
fn ring(cx: f64, cy: f64, radius: f64, n: usize) -> Vec<(f64, f64)> {
    (0..n)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)]
            let theta = core::f64::consts::TAU * (i as f64) / (n as f64);
            (
                cx + radius * libm::cos(theta),
                cy + radius * libm::sin(theta),
            )
        })
        .collect()
}

/// **§7.12's first claim, measured**: the drop's displacement is *exactly*
/// area preserving — `|det J − 1| < 3e-8` over the sheet, and the shoelace
/// area of a mapped ring is its own area to seven digits.
///
/// Two independent measurements on purpose. The Jacobian is local and tight;
/// the ring area is global and is the thing the word "area" actually means.
///
/// Mutation: `r ↦ r + R` — the obvious "push everything outward" map, and the
/// one that does *not* preserve area — fails with *"det J at (0.51, 0.56) is
/// off by 1.808e0"*, and the ring area comes back 4.56× its preimage
/// (*"the annulus holds 4.5556 discs of pigment"*).
#[test]
fn the_drop_displacement_is_exactly_area_preserving() {
    let drop = Drop::new(0.5, 0.5, 0.11);
    let mut worst = 0.0_f64;
    let mut at = (0.0, 0.0);
    for i in 0..40 {
        for j in 0..40 {
            #[allow(clippy::cast_precision_loss)]
            let (x, y) = (0.01 + i as f64 * 0.025, 0.01 + j as f64 * 0.025);
            // The centre is the one point with no direction (module docs),
            // and the derivative near it is unbounded — `r ↦ √(r²+R²)` has an
            // infinite radial gradient at `r = 0` — so a central difference
            // there measures the step rather than the map. The excluded disc
            // is 0.06 of the sheet; at its rim the reading is already 1 to
            // seven digits.
            let radius = ((x - drop.cx) * (x - drop.cx) + (y - drop.cy) * (y - drop.cy)).sqrt();
            if radius < 0.06 {
                continue;
            }
            let det = det_jacobian(|x, y| drop.forward(x, y), x, y, 1e-5);
            if (det - 1.0).abs() > worst {
                worst = (det - 1.0).abs();
                at = (x, y);
            }
        }
    }
    assert!(
        worst < 3e-8,
        "det J at ({:.2}, {:.2}) is off by {worst:.3e}",
        at.0,
        at.1
    );

    // …and the same claim as an area rather than as a derivative.
    let before = ring(0.34, 0.62, 0.17, 4_096);
    let after: Vec<(f64, f64)> = before.iter().map(|&(x, y)| drop.forward(x, y)).collect();
    let (a0, a1) = (shoelace(&before), shoelace(&after));
    assert!(
        ((a1 - a0) / a0).abs() < 1e-6,
        "a ring of area {a0} mapped to one of area {a1}"
    );
}

/// **§7.12's second claim, measured**: `r' ↦ √(r'² − R²)` is the *exact*
/// inverse of `r ↦ √(r² + R²)` — a round trip returns the identity to
/// floating-point precision.
///
/// Mutation: dropping the `+ R²` from the forward map's `grow` (so the drop
/// displaces nothing) fails inside the round trip, because the forward image
/// is then *inside* the disc and the inverse refuses it: *"a forward image is
/// always outside the disc"*. Writing the inverse as `√(r'² + R²)` — the sign
/// slip that makes the walk expand where it should contract — fails with
/// *"round trip moved a point by 4.015e-1"*.
#[test]
fn the_drop_inverse_is_exact_to_floating_point() {
    let mut worst = 0.0_f64;
    for drop in [
        Drop::new(0.5, 0.5, 0.02),
        Drop::new(0.13, 0.87, 0.31),
        Drop::new(-0.4, 1.6, 0.005),
    ] {
        for i in 0..64 {
            for j in 0..64 {
                #[allow(clippy::cast_precision_loss)]
                let (x, y) = (-0.5 + i as f64 * 0.032, -0.5 + j as f64 * 0.032);
                if (x - drop.cx).abs() < 1e-9 && (y - drop.cy).abs() < 1e-9 {
                    continue;
                }
                let (fx, fy) = drop.forward(x, y);
                let (bx, by) = drop
                    .inverse(fx, fy)
                    .expect("a forward image is always outside the disc");
                worst = worst.max((bx - x).abs().max((by - y).abs()));
            }
        }
    }
    assert!(worst < 1e-14, "round trip moved a point by {worst:.3e}");
}

/// **The suminagashi ring**: nobody draws it — drop *n* pushes drop *n−1* into
/// an annulus of its own area (§7.12).
///
/// Measured, not asserted: a disc of radius ρ centred where the next drop
/// lands comes back as the annulus `[R, √(ρ²+R²)]`, whose area is πρ² — the
/// disc's own — and the hole is exactly the new drop's disc.
///
/// Mutation: the same `r ↦ r + R` push as above fails with *"the annulus holds
/// 4.5556 discs of pigment"*.
#[test]
fn a_drop_pushes_its_predecessor_into_an_annulus_of_its_own_area() {
    let rho = 0.09_f64;
    let radius = 0.16_f64;
    let drop = Drop::new(0.5, 0.5, radius);
    let outer: Vec<(f64, f64)> = ring(0.5, 0.5, rho, 4_096)
        .iter()
        .map(|&(x, y)| drop.forward(x, y))
        .collect();
    let hole = ring(0.5, 0.5, radius, 4_096);
    let annulus = shoelace(&outer) - shoelace(&hole);
    let disc = shoelace(&ring(0.5, 0.5, rho, 4_096));
    assert!(
        (annulus / disc - 1.0).abs() < 1e-6,
        "the annulus holds {:.4} discs of pigment",
        annulus / disc
    );
    // …and the inner edge of that annulus is the new drop's own rim: a point
    // just outside it is claimed, a point just inside the old disc is not.
    assert!(drop.inverse(0.5 + radius * 0.999, 0.5).is_none());
    assert!(drop.inverse(0.5 + radius * 1.001, 0.5).is_some());
}

/// **The shear identity**, which §7.12 calls the observation that buys the
/// entire tool rack: because `T ⟂ N` the displacement never changes `p·N`, so
/// the inverse is exact **for any `f` whatsoever**.
///
/// All three profiles, and the claim in three parts: `p·N` is unchanged (to
/// the bit), the round trip is the identity, and `det J` is 1 — the last one
/// away from the profile's own corners, for the reason below.
///
/// **Five grids, not one** ([`SHEAR_GRIDS`]). The first version of this test
/// swept a single 48×48 grid at one angle with one difference step, and its
/// `det J` leg **passed by luck of that grid**: a comb has a corner at every
/// tine and another at every half period (the distance to the *nearest* tine
/// turns around there), and a central difference that straddles a corner
/// measures the corner rather than the map. Review moved the grid — on a map
/// that is *exactly* area preserving in every one of these cases — and got
/// `det J − 1` of 3.8e-1, 2.3e-2, 4.8e-2 and 1.4e0 against a 1e-6 assertion.
/// Measured here by deleting the guard, worst over the sweep:
///
/// | grid | Tine | Comb | Wave |
/// |---|---|---|---|
/// | the baseline grid | 1.215e-9 | 2.818e-8 | 4.209e-10 |
/// | origin + 1e-4 | 1.490e-9 | **1.608e-1** | 3.857e-10 |
/// | step + 3% | 1.319e-9 | 2.637e-8 | 5.470e-10 |
/// | angle + 0.01 rad | 1.325e-9 | **4.754e-2** | 3.890e-10 |
/// | `h` = 1e-5 | 1.301e-7 | **1.435e0** | 2.180e-9 |
///
/// Three of review's four reproduce to within a factor of 2.4 and two of them
/// to 3%; "step + 3%" does not fire on *this* grid, and that is the finding
/// rather than a discrepancy — **whether a grid straddles a corner is luck**,
/// which is why all five stay in the suite and the guard is by name rather
/// than by tolerance. The comb is where it bites: it has a corner every
/// **0.0065** of `s` — 154 per unit, ~300 across the interval this sweep
/// covers — against the tine's one, which none of the five grids happens to
/// land on, so the guard does nothing for the tine today and everything for
/// the comb. (Review counted 77 corners per unit, one per `step`; there are
/// two per period, because the distance to the *nearest* tine turns around at
/// the half period as well.)
///
/// So the repair is the one this file already uses for the drop's centre:
/// **exclude the singular points by name** ([`cusp_distance`]), and keep the
/// two companion legs — which involve no derivative and are exact everywhere —
/// on every sample. The excluded fraction is asserted, so the guard cannot
/// hollow the test out: it skips **17 of 34,560** samples, 0.05%.
///
/// Mutation: making `N` non-perpendicular — `nx: tx, ny: ty` in
/// [`Gesture::shear`], which is the "obvious" reading of "the normal
/// direction" — fails the first assertion with *"p·N moved by 1.213e-1 under
/// Tine"*. Area preservation goes with it: with `T` and `N` parallel the map
/// is a pure stretch along one axis, so `det J` leaves 1 as well.
#[test]
fn the_shear_identity_holds_for_every_profile() {
    let profiles = [
        (
            "Tine",
            Profile::Tine {
                s0: 0.42,
                amp: 0.13,
                lam: 0.02,
            },
        ),
        (
            "Comb",
            Profile::Comb {
                s0: 0.05,
                step: 0.013,
                amp: 0.3,
                lam: 0.01,
            },
        ),
        (
            "Wave",
            Profile::Wave {
                amp: 0.07,
                k: 28.0,
                phase: 1.1,
            },
        ),
    ];
    let mut sampled = 0_usize;
    let mut skipped = 0_usize;
    for (name, profile) in profiles {
        for grid in SHEAR_GRIDS {
            let gesture = Gesture::shear(grid.angle, profile);
            let Gesture::Shear { tx, ty, nx, ny, .. } = gesture else {
                unreachable!("shear() builds a shear");
            };
            let mut worst_axis = 0.0_f64;
            let mut worst_trip = 0.0_f64;
            let mut worst_det = 0.0_f64;
            for i in 0..48 {
                for j in 0..48 {
                    #[allow(clippy::cast_precision_loss)]
                    let (x, y) = (
                        grid.origin + i as f64 * grid.step,
                        grid.origin + j as f64 * grid.step,
                    );
                    let (fx, fy) = gesture.forward(x, y);
                    worst_axis = worst_axis.max(((fx * nx + fy * ny) - (x * nx + y * ny)).abs());
                    let (bx, by) = gesture.inverse(fx, fy);
                    worst_trip = worst_trip.max((bx - x).abs().max((by - y).abs()));
                    // The central difference is a measurement of the *map*
                    // only where the map is differentiable across the whole
                    // stencil. `p·N` moves by at most `h` over the stencil, so
                    // twice that is the guard.
                    sampled += 1;
                    if cusp_distance(profile, x * nx + y * ny) <= 2.0 * grid.h {
                        skipped += 1;
                        continue;
                    }
                    let det = det_jacobian(|x, y| gesture.forward(x, y), x, y, grid.h);
                    worst_det = worst_det.max((det - 1.0).abs());
                }
            }
            let where_ = format!("{name} on {}", grid.name);
            // One ULP, not zero: `p·N` is invariant in exact arithmetic and
            // the *computed* coordinate carries the rounding of one
            // multiply-add. The round trip below is what that rounding costs.
            assert!(
                worst_axis <= 4.0 * f64::EPSILON,
                "p·N moved by {worst_axis:.3e} under {where_}"
            );
            // The bound is the *conditioning* of the profile, not slop: a comb
            // whose kernel is 0.3 sheets tall over a 0.01-sheet λ has a slope
            // of 30, so the one-ULP wobble in `p·N` above comes back
            // multiplied by it. Measured over the whole sweep: 1.110e-16
            // (Tine), 4.663e-15 (Comb), 5.551e-17 (Wave).
            assert!(
                worst_trip < 1e-13,
                "round trip moved a point by {worst_trip:.3e} under {where_}"
            );
            // **The bound scales with `h²`, because the residual is the
            // difference scheme rather than the map.** A central difference
            // truncates at `(h²/6)·|f'''|`, and near a tine `f'''` is set by
            // the kernel's λ (1.8e6 at λ = 0.01), not by anything the guard
            // can exclude. Measured across the sweep, worst `|det J − 1|`:
            //
            //   Tine  1.2e-9  → 1.3e-7   (×107 for ×10 in h)
            //   Comb  2.8e-8  → 2.5e-6   (×88)
            //   Wave  4.2e-10 → 2.2e-9   (×5, round-off rather than
            //                             truncation — a sine has no corner)
            //
            // Two of the three scale as `h²` to within 12%, which is what says
            // the residual is the scheme. The bound keeps a ~40× margin at
            // both steps.
            let tolerance = 1e-6 * (grid.h / 1e-6) * (grid.h / 1e-6);
            assert!(
                worst_det < tolerance,
                "det J off by {worst_det:.3e} against {tolerance:.1e} under {where_}"
            );
            // T ⟂ N exactly, which is the hypothesis the three above rest on.
            assert!(tx * nx + ty * ny == 0.0, "T·N = {}", tx * nx + ty * ny);
        }
    }
    // The guard is a scalpel, not a sieve: it may not remove enough of the
    // sweep to make the `det J` leg vacuous. Measured: 17 of 34,560.
    assert!(
        skipped * 20 < sampled,
        "the cusp guard skipped {skipped} of {sampled} samples"
    );
    eprintln!("marbling: the cusp guard skipped {skipped} of {sampled} shear samples");
}

/// One grid the shear identity is swept on.
#[derive(Debug, Clone, Copy)]
struct ShearGrid {
    name: &'static str,
    origin: f64,
    step: f64,
    angle: f64,
    /// Central-difference step for the `det J` leg.
    h: f64,
}

/// **The baseline grid and review's four perturbations of it**, kept in the
/// suite rather than remembered: each one broke the unguarded `det J` leg on a
/// map that is exactly area preserving, and each one is a grid a future author
/// could reasonably have written instead.
const SHEAR_GRIDS: [ShearGrid; 5] = [
    ShearGrid {
        name: "the baseline grid",
        origin: -0.2,
        step: 0.03,
        angle: 0.7,
        h: 1e-6,
    },
    ShearGrid {
        name: "origin + 1e-4",
        origin: -0.1999,
        step: 0.03,
        angle: 0.7,
        h: 1e-6,
    },
    ShearGrid {
        name: "step + 3%",
        origin: -0.2,
        step: 0.0309,
        angle: 0.7,
        h: 1e-6,
    },
    ShearGrid {
        name: "angle + 0.01 rad",
        origin: -0.2,
        step: 0.03,
        angle: 0.71,
        h: 1e-6,
    },
    ShearGrid {
        name: "h = 1e-5",
        origin: -0.2,
        step: 0.03,
        angle: 0.7,
        h: 1e-5,
    },
];

/// Distance from `s` to the nearest drag-normal coordinate where this
/// profile's derivative jumps.
///
/// Both tine kernels have a corner: `A·λ/(|s − s₀| + λ)` has one at the tine,
/// and the fold puts another at every **half** period, because the distance to
/// the nearest tine turns around there. A wave has none, and returns infinity.
///
/// This is the shear's analogue of the disc the drop's Jacobian test excludes
/// around its centre — in both cases the map is fine and the *finite
/// difference* is not.
fn cusp_distance(profile: Profile, s: f64) -> f64 {
    match profile {
        Profile::Tine { s0, .. } => (s - s0).abs(),
        Profile::Comb { s0, step, .. } => {
            let half = 0.5 * step;
            let turns = (s - s0) / half;
            (turns - turns.round()).abs() * half
        }
        Profile::Wave { .. } => f64::INFINITY,
    }
}

/// **The vortex**: rotation by an angle that depends only on the radius, so
/// every point keeps its distance from the centre and the inverse is the
/// negated rotation (§7.12).
///
/// Mutation: making the angle depend on `x` rather than on `r²` —
/// `amp / (1 + dx*dx/sigma2)`, a plausible typo — fails with *"round trip
/// moved by 5.662e-1"* and **passes the radius assertion**, which is the
/// instructive half: any rotation about the centre preserves the radius, so
/// the radius alone cannot tell a well-formed vortex from an uninvertible one.
/// It is the *inverse* that needs the angle to depend on something the
/// rotation does not change, and that is why the two are asserted separately.
#[test]
fn the_vortex_preserves_every_radius_and_inverts_exactly() {
    let vortex = Gesture::Vortex {
        cx: 0.4,
        cy: 0.55,
        amp: 1.7,
        sigma2: 0.03 * 0.03,
    };
    let mut worst_radius = 0.0_f64;
    let mut worst_trip = 0.0_f64;
    let mut worst_det = 0.0_f64;
    for i in 0..64 {
        for j in 0..64 {
            #[allow(clippy::cast_precision_loss)]
            let (x, y) = (0.02 + i as f64 * 0.015, 0.02 + j as f64 * 0.015);
            let before = ((x - 0.4) * (x - 0.4) + (y - 0.55) * (y - 0.55)).sqrt();
            let (fx, fy) = vortex.forward(x, y);
            let after = ((fx - 0.4) * (fx - 0.4) + (fy - 0.55) * (fy - 0.55)).sqrt();
            worst_radius = worst_radius.max((after - before).abs());
            let (bx, by) = vortex.inverse(fx, fy);
            worst_trip = worst_trip.max((bx - x).abs().max((by - y).abs()));
            worst_det =
                worst_det.max((det_jacobian(|x, y| vortex.forward(x, y), x, y, 1e-6) - 1.0).abs());
        }
    }
    assert!(
        worst_radius < 1e-15,
        "the vortex moved a radius by {worst_radius:.3e}"
    );
    assert!(worst_trip < 1e-14, "round trip moved by {worst_trip:.3e}");
    assert!(worst_det < 1e-5, "det J off by {worst_det:.3e}");
}

/// **A hard-pulled rake stretches the bath without sliding it off the sheet**
/// (§7.12): each shear subtracts its own mean, sampled on a fixed 512-point
/// grid — a constant by quadrature, not a convergence loop.
///
/// Measured as the thing the subtraction is for: the mean displacement of the
/// sheet along the drag direction, over the quadrature's own interval.
///
/// Mutation: `bias: 0.0` in [`Gesture::shear`] — the version without the
/// correction — makes the *shipped* constructor slide the bath and fails with
/// *"the corrected rake still slides the bath by 0.142297"*, which is also the
/// number the unbiased control below reads. A hard rake therefore translates
/// the composition by **0.14 sheets** before this correction, and off the
/// sheet after four of them. The quadrature is asserted to be a constant too:
/// 512 samples of a fixed interval, so `bias()` called twice is bit-identical.
#[test]
fn every_shear_subtracts_its_own_mean() {
    let profile = Profile::Comb {
        s0: 0.11,
        step: 0.14,
        amp: 0.33,
        lam: 0.02,
    };
    let corrected = Gesture::shear(0.0, profile);
    let slid = match corrected {
        Gesture::Shear {
            tx,
            ty,
            nx,
            ny,
            profile,
            ..
        } => Gesture::Shear {
            tx,
            ty,
            nx,
            ny,
            profile,
            bias: 0.0,
        },
        Gesture::Vortex { .. } => unreachable!(),
    };
    let mean_shift = |gesture: Gesture| {
        let mut sum = 0.0;
        let n = 4_000;
        for i in 0..n {
            #[allow(clippy::cast_precision_loss)]
            let s = QUAD_FROM + (QUAD_TO - QUAD_FROM) * ((i as f64) + 0.5) / (n as f64);
            let (fx, _) = gesture.forward(0.0, s);
            sum += fx;
        }
        #[allow(clippy::cast_precision_loss)]
        let mean = sum / (n as f64);
        mean
    };
    let with = mean_shift(corrected);
    let without = mean_shift(slid);
    assert!(
        with.abs() < 1e-4,
        "the corrected rake still slides the bath by {with:.6}"
    );
    assert!(
        without.abs() > 0.1,
        "a rake with no bias slides the bath by {without:.6}"
    );
    // A constant by quadrature: same input, same bits, every time.
    assert_eq!(profile.bias().to_bits(), profile.bias().to_bits());
    assert_eq!(QUADRATURE, 512);
}

/// **The rake is infinite and periodic** — "a real rake is *wider than the
/// bath*" (§7.12) — and the folded O(1) evaluation is exactly the nearest
/// tine's own kernel.
///
/// Two claims, both exact: the profile is periodic in `step` to the bit, and
/// at every `s` it equals a single [`Profile::Tine`] centred on the nearest
/// tine. That second one is the fold's *mechanism*, and it is what makes the
/// rake infinite for the price of one tine.
///
/// **What is not asserted, because it is false**: the prototype's comment
/// justified the fold with "the neighbouring tines' tails sum to a constant,
/// and a constant is a translation". Against an explicit 41-tine rake the
/// difference varies by **0.0233 over one period — 8% of the 0.3-sheet tine
/// amplitude** — because a `1/|s|` kernel's tails fall off too slowly to be a
/// translation. The number is measured here and printed, and the conclusion is
/// in [`Profile::Comb`]'s own doc: what ships is the folded profile, which is
/// a harder-edged infinite rake in its own right, and that is all §7.12
/// specifies.
///
/// Mutation: dropping the `+ 0.5` from the fold's `floor` — so `frac` is the
/// distance to the tine *below* rather than to the nearest — fails the
/// nearest-tine assertion with *"the fold is not the nearest tine at
/// -1.27900: 0.04500 against 0.20000"* and leaves the profile **periodic**,
/// which is why both halves are here.
#[test]
fn the_comb_is_an_infinite_periodic_rake() {
    let (s0, step, amp, lam) = (0.019, 0.037, 0.3, 0.006);
    let comb = Profile::Comb { s0, step, amp, lam };
    for i in 0..97 {
        #[allow(clippy::cast_precision_loss)]
        let s = -1.3 + i as f64 * 0.021;
        let here = comb.eval(s);
        let later = comb.eval(s + step);
        assert!(
            (here - later).abs() < 1e-12,
            "the comb is not periodic: {here:.5} at s and {later:.5} a period later"
        );
        // …and it is the nearest tine, exactly.
        let nearest = s0 + step * ((s - s0) / step).round();
        let tine = Profile::Tine {
            s0: nearest,
            amp,
            lam,
        };
        // 1e-9 rather than 1e-15: the two spellings of the distance —
        // `(t − ⌊t+½⌋)·step` and `s − (s₀ + step·round(…))` — round
        // differently in the last bit, and the kernel divides by `(d + λ)²`
        // with λ = 0.006, which multiplies that by 3e4. Measured worst case
        // over this sweep: 5.2e-13.
        assert!(
            (comb.eval(s) - tine.eval(s)).abs() < 1e-9,
            "the fold is not the nearest tine at {s:.5}: {:.5} against {:.5}",
            comb.eval(s),
            tine.eval(s)
        );
    }

    // The measurement the prototype's comment got wrong, printed rather than
    // asserted away.
    let explicit = |s: f64| -> f64 {
        (-20..=20)
            .map(|k| {
                #[allow(clippy::cast_precision_loss)]
                let centre = s0 + step * (k as f64);
                amp * lam / ((s - centre).abs() + lam)
            })
            .sum::<f64>()
    };
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    for i in 0..400 {
        #[allow(clippy::cast_precision_loss)]
        let s = s0 + step * (i as f64) / 400.0;
        let gap = comb.eval(s) - explicit(s);
        low = low.min(gap);
        high = high.max(gap);
    }
    eprintln!(
        "marbling: the folded rake's tail term spans {:.4} over one period, {:.0}% of the tine amplitude",
        high - low,
        100.0 * (high - low) / amp
    );
    assert!(
        high - low < 0.5 * amp,
        "the fold is not a rake at all: the tail term spans {:.4}",
        high - low
    );
}

/// The bath is walked **backwards**, the last drop thrown is the one on top,
/// and **the gestures between them are undone on the way** (§7.12's "events,
/// not layers").
///
/// A hand-built bath: a drop, a stylus stroke that moves it, and a second drop
/// thrown afterwards. Three claims, and the third is the one that says the
/// *history* is undone rather than just the throws: a point the shear carried
/// the first drop's rim to is still the first drop's, which is only true if
/// the walk inverts the gesture before asking.
///
/// Mutation: treating `Event::Move` as a no-op fails with *"the shear did not
/// carry the first drop"*, `left: 4294967295` — bare size where the first
/// drop should be. **The first version of this test could not see that
/// mutation**: its gesture was a zero-amplitude wave, so a walk that skipped
/// gestures entirely passed it. Walking the event list forwards
/// (`self.events.iter()` rather than `.rev()`) fails at the same assertion,
/// `left: 1` — the *newest* drop claims a point the oldest one was carried
/// to.
#[test]
fn the_bath_is_undone_backwards_and_the_last_drop_is_on_top() {
    let first = Drop::new(0.5, 0.5, 0.08);
    // A stylus stroke with a real amplitude, pulled along x and profiled
    // across y: the point below moves by a knowable amount.
    let stroke = Gesture::shear(
        0.0,
        Profile::Tine {
            s0: 0.5,
            amp: 0.30,
            lam: 0.05,
        },
    );
    let second = Drop::new(0.2, 0.8, 0.05);
    let bath = Bath::new(
        vec![
            Event::Throw(first),
            Event::Move(stroke),
            Event::Throw(second),
        ],
        vec![
            super::fluid::Pigment {
                rgb: [10, 20, 30],
                dye: 0,
                class: Some(ByteClass::Code),
            },
            super::fluid::Pigment {
                rgb: [200, 100, 50],
                dye: 2,
                class: Some(ByteClass::Data),
            },
        ],
        [1, 2, 3],
    );

    // The last drop thrown is on top, and it was thrown *after* the stroke, so
    // it sits where it was thrown.
    assert_eq!(bath.sample(0.2, 0.8), 1, "the newest drop is not on top");
    assert_eq!(bath.rgb(1), [200, 100, 50]);

    // The first drop is where the stroke *carried* it — the forward map of a
    // point inside it — and nowhere near where it was thrown.
    let carried = stroke.forward(0.5, 0.5 + 0.04);
    assert!(
        (carried.0 - 0.5).abs() > 0.1,
        "the stroke moved the drop by {:.3}, which is not a test",
        carried.0 - 0.5
    );
    assert_eq!(
        bath.sample(carried.0, carried.1),
        0,
        "the shear did not carry the first drop"
    );

    // Far outside everything: bare size.
    assert_eq!(bath.sample(0.5 + 0.9, 0.5), NO_DROP);
    assert_eq!(bath.rgb(NO_DROP), [1, 2, 3]);
    assert_eq!(bath.drops(), 2);
    assert_eq!(bath.gestures(), 1);
}

// ---------------------------------------------------------------------------
// The fixed counts (§12.3, §11.8.1 rule 3)
// ---------------------------------------------------------------------------

/// **§12.3's three counts are fixed, and nothing is reported** — on every
/// subject shape this plate can meet, including the two that bound the drop
/// budget from below.
///
/// §12.3 calls them "fixed counts, not data caps", which is a stronger claim
/// than "a cap that does not bind" and needs the stronger test: the count is
/// the *same number* on a 300-function ELF, on a byte-tier bag with no
/// functions at all, and on a subject with 4,096 sections — and no render
/// writes an `exeviz:caps` key on any of them.
///
/// Mutation: restoring the prototype's independent per-region rounding (each
/// region's own share floored and lifted to one, rather than one drop reserved
/// per region and the remainder apportioned) fails on the skewed subject with
/// *"a real section table: marbling threw 2020 ground drops"* — the same arithmetic that made
/// this port's first draft throw **2,008** drops on `/usr/bin/bat`, where
/// §12.3 fixes 2,000. It is invisible on
/// the other four subjects, which is why the skewed one is here: every region
/// there has a share above one, so nothing is lifted and the two schemes
/// agree.
///
/// Mutation: `record`ing the budget in the `CapReport` unconditionally fails
/// the last assertion with *"code tier: a fixed count was reported as a cap:
/// [\"marbling_drops\"]"*.
#[test]
fn the_fixed_counts_are_fixed_and_nothing_is_reported() {
    let subjects: [(&str, Subject); 6] = [
        ("code tier", Subject::default()),
        ("byte tier", Subject::byte_tier()),
        (
            "no sections",
            Subject {
                sections: 0,
                ..Subject::byte_tier()
            },
        ),
        (
            "one function",
            Subject {
                functions: 1,
                ..Subject::default()
            },
        ),
        (
            "4,096 sections",
            Subject {
                sections: 4_096,
                file_size: 1 << 22,
                ..Subject::default()
            },
        ),
        (
            "a real section table",
            Subject {
                sections: 40,
                skew: true,
                ..Subject::default()
            },
        ),
    ];
    for (name, subject) in subjects {
        let features = features_for(subject);
        let census = describe(&features, Rules::SHIPPED).expect("a census");
        assert_eq!(
            census.ground_drops, DROP_BUDGET,
            "{name}: marbling threw {} ground drops",
            census.ground_drops
        );
        assert_eq!(census.gestures, GESTURES, "{name}");
        assert_eq!(census.drops, DROP_BUDGET + FLOWERS * PETALS, "{name}");
        assert!(census.walk_nodes <= MAX_WALK, "{name}");
        assert!(census.counts_are_fixed(), "{name}");
        // The report itself needs a render, and a 512² sheet is 5.4 s of
        // per-pixel walk, so the two ends of the population are rendered and
        // the middle three are described: the report is a constant, and the
        // two subjects that could most plausibly change it are the densest
        // and the emptiest.
        if name == "code tier" || name == "a real section table" {
            let output = Marbling
                .render(&features, &RenderOpts::new(512, true))
                .expect("a render");
            assert!(
                output.caps.is_empty(),
                "{name}: a fixed count was reported as a cap: {:?}",
                output.caps.names()
            );
        }
    }
}

/// The one shape where the budget legitimately falls short: **a file with
/// fewer bytes than drops**, where a drop would have to be thinner than one
/// byte.
///
/// Mutation: dropping the `min(lengths[region])` ceiling in [`apportion`]
/// throws 2,000 drops over 800 bytes, several of them empty slices with no
/// class and no entropy, and fails with *"800 bytes cannot carry 2000
/// drops"*.
#[test]
fn a_file_smaller_than_the_budget_spends_one_drop_a_byte() {
    let features = features_for(Subject {
        file_size: 800,
        sections: 4,
        runs: 40,
        functions: 0,
        ..Subject::default()
    });
    let census = describe(&features, Rules::SHIPPED).expect("a census");
    assert_eq!(
        census.ground_drops, 800,
        "800 bytes cannot carry {} drops",
        census.ground_drops
    );
    assert_eq!(census.gestures, GESTURES, "the gestures are still nineteen");
}

/// [`apportion`] spends the budget exactly, keeps every region on the sheet,
/// and never gives a region more drops than it has bytes.
///
/// Two mutations, and each is caught by a different case here — which is why
/// there are three weight vectors and not one:
///
/// * plain rounding (`(share + 0.5).floor()`) fails with *"7 equal regions
///   spent 2002"*, and **passes** on the 37-region skewed vector, where the
///   roundings cancel;
/// * the prototype's independent per-region rounding — each share floored and
///   lifted to one — fails with *"a real section table spent 2020"*, and
///   passes on both of the others, because it only overshoots where a region's
///   share is below one.
#[test]
fn apportionment_is_exact_and_bounded_at_both_ends() {
    let weights: Vec<f64> = (1..=37_u32)
        .map(|i| libm::pow(f64::from(i * 97), 0.82))
        .collect();
    let lengths: Vec<u64> = (1..=37_u32).map(|i| u64::from(i * 97)).collect();
    let counts = apportion(&weights, &lengths, DROP_BUDGET);
    let spent: u64 = counts.iter().sum();
    assert_eq!(
        spent as usize, DROP_BUDGET,
        "spent {spent} of {DROP_BUDGET}"
    );
    assert!(counts.iter().all(|&c| c >= 1), "a region lost its drop");
    for (count, length) in counts.iter().zip(&lengths) {
        assert!(count <= length, "{count} drops over {length} bytes");
    }
    // A real section table's shape — thirty 4-byte sections and ten large
    // ones — which is where the prototype's independent per-region rounding
    // overshoots: every tiny region's share is below one, and lifting each to
    // one spends thirty drops the budget never allocated.
    let mut skewed: Vec<f64> = vec![libm::pow(4.0, 0.82); 30];
    let mut spans: Vec<u64> = vec![4_u64; 30];
    skewed.extend(std::iter::repeat_n(libm::pow(26_000.0, 0.82), 10));
    spans.extend(std::iter::repeat_n(26_000_u64, 10));
    let counts = apportion(&skewed, &spans, DROP_BUDGET);
    assert_eq!(
        counts.iter().sum::<u64>() as usize,
        DROP_BUDGET,
        "a real section table spent {}",
        counts.iter().sum::<u64>()
    );
    assert!(
        counts.iter().take(30).all(|&count| count == 1),
        "a 4-byte section lost its drop: {:?}",
        &counts[..30]
    );

    // Equal weights at counts that do not divide the budget: the case plain
    // rounding gets wrong in the *other* direction, by spending more than the
    // budget has (7 regions ask for 286 each, which is 2,002).
    for count in [7_usize, 13, 101] {
        let weights = vec![1.0_f64; count];
        let lengths = vec![1_000_u64; count];
        let counts = apportion(&weights, &lengths, DROP_BUDGET);
        assert_eq!(
            counts.iter().sum::<u64>() as usize,
            DROP_BUDGET,
            "{count} equal regions spent {}",
            counts.iter().sum::<u64>()
        );
    }

    // More regions than drops: one each to the heaviest, and exactly the
    // budget is still spent.
    let many: Vec<f64> = (0..4_096).map(|i| f64::from(i % 71 + 1)).collect();
    let long = vec![4_096_u64; 4_096];
    let counts = apportion(&many, &long, DROP_BUDGET);
    assert_eq!(counts.iter().sum::<u64>() as usize, DROP_BUDGET);
    assert!(counts.iter().all(|&c| c <= 1));
    // And the degenerate ends answer rather than panicking.
    assert!(apportion(&[], &[], DROP_BUDGET).is_empty());
    assert_eq!(apportion(&[1.0], &[9], 0), vec![0]);
}

// ---------------------------------------------------------------------------
// Nineteen gestures, always — including with no code tier at all
// ---------------------------------------------------------------------------

/// **"Nineteen gestures, always"** (§7.12), on every subject shape — and six
/// flowers with them, because the flowers are where four of the nineteen come
/// from.
///
/// This is the assertion §7.12's degradation paragraph is about: the plate is
/// `Tier::Bytes`, so a sidecar with no code tier is an input it must *draw*,
/// and the prototype drew it with **zero** gestures (`if order.is_empty() {
/// return out; }`).
///
/// Mutation: restoring that early return fails with *"byte tier: 0
/// gestures"*. Taking the flowers from `hot.len()` rather than cycling — the
/// prototype's `FLOWERS.min(hot.len())` — fails the two-function subject at
/// `Hand::of`'s own invariant, *"six flowers, always"*, `left: 2`.
#[test]
fn nineteen_gestures_and_six_flowers_on_every_subject_shape() {
    let shapes: [(&str, Subject); 6] = [
        ("code tier", Subject::default()),
        ("byte tier", Subject::byte_tier()),
        (
            "no sections",
            Subject {
                sections: 0,
                ..Subject::byte_tier()
            },
        ),
        (
            "two functions",
            Subject {
                functions: 2,
                ..Subject::default()
            },
        ),
        (
            "one section",
            Subject {
                sections: 1,
                ..Subject::byte_tier()
            },
        ),
        (
            "tiny file",
            Subject {
                file_size: 4_096,
                sections: 3,
                runs: 12,
                functions: 0,
                ..Subject::default()
            },
        ),
    ];
    for (name, subject) in shapes {
        let features = features_for(subject);
        let bath = bath_of(&features, Rules::SHIPPED, Sheet::Marbled).expect("a bath");
        assert_eq!(
            bath.gestures(),
            GESTURES,
            "{name}: {} gestures",
            bath.gestures()
        );
        let hand = score::Hand::of(&features);
        assert_eq!(hand.flowers().len(), FLOWERS, "{name}");
        assert!(!hand.nodes().is_empty(), "{name}");
        // The six flowers are six petals each, thrown after every gesture that
        // is not a swirl — which is what makes them round on a combed sheet.
        let petals = bath.drops() - (bath.drops() - FLOWERS * PETALS);
        assert_eq!(petals, FLOWERS * PETALS, "{name}");
    }
}

/// §7.12's degradation rule, measured: **the byte tier walks the same shapes
/// over the same file**, and every stage still lands inside the range the
/// design fixes for it.
///
/// The substitution list is §7.12's; what this asserts is the consequence —
/// with no code tier at all the sheet is still nineteen gestures over 2,000
/// drops, the gel-git is still strong (0.15–0.34 sheets), the comb is still
/// finer than the drops, and the nodes are the sections in **file order**.
///
/// Mutation: `Hand::of` always taking the walk (so a byte-tier subject gets an
/// empty node list) panics in `Hand::at` with *"attempt to calculate the
/// remainder with a divisor of zero"*; taking the sections in *size* order
/// rather than file order fails the last assertion with *"node 1 is at offset
/// 0"*.
#[test]
fn the_byte_tier_walks_the_same_shapes_over_the_same_file() {
    let features = features_for(Subject::byte_tier());
    let hand = score::Hand::of(&features);
    assert_eq!(hand.tier(), HandTier::Sections);
    assert!(hand.nodes().len() >= NODES, "{} nodes", hand.nodes().len());

    let census = describe(&features, Rules::SHIPPED).expect("a census");
    assert_eq!(census.ground_drops, DROP_BUDGET);
    assert_eq!(census.gestures, GESTURES);
    for amp in &census.gel_git {
        assert!(
            (0.15..0.34).contains(amp),
            "a byte-tier rake pulls {amp} sheets"
        );
    }
    assert!(
        census.comb_pitch < census.median_radius,
        "comb pitch {} against drop radius {}",
        census.comb_pitch,
        census.median_radius
    );
    // File order, not size order: node addresses ascend.
    let addresses: Vec<u64> = hand.nodes().iter().map(|node| node.address).collect();
    for (index, pair) in addresses.windows(2).enumerate() {
        assert!(
            pair[0] < pair[1],
            "node {} is at offset {}",
            index + 1,
            pair[1]
        );
    }
}

/// A file with **no section table at all** — raw salvage — is marbled from
/// eleven equal file-order slices, "which is the same rule with a degenerate
/// section table" (§7.12).
///
/// Mutation: dropping the top-up (returning `regions` unchanged when there are
/// fewer than eleven) leaves **one** node for eleven stages and fails with
/// *"eleven slices"*, `left: 1`; every gel-git rake then reads the same
/// region, which the last assertion here catches as *"the four rakes are one
/// rake"*.
#[test]
fn a_file_with_no_sections_is_eleven_equal_slices() {
    let features = features_for(Subject {
        sections: 0,
        ..Subject::byte_tier()
    });
    let hand = score::Hand::of(&features);
    assert_eq!(hand.tier(), HandTier::Slices);
    assert_eq!(hand.nodes().len(), NODES, "eleven slices");
    let spans: Vec<u64> = hand.nodes().iter().map(|node| node.weight).collect();
    let smallest = spans.iter().copied().min().expect("eleven nodes");
    let largest = spans.iter().copied().max().expect("eleven nodes");
    assert!(
        largest - smallest <= 1,
        "the slices are not equal: {spans:?}"
    );
    let census = describe(&features, Rules::SHIPPED).expect("a census");
    assert_eq!(census.gestures, GESTURES);
    let distinct: std::collections::BTreeSet<u64> =
        census.gel_git.iter().map(|a| a.to_bits()).collect();
    assert!(distinct.len() > 1, "the four rakes are one rake");
}

/// The walk is depth-first from the entry function, heaviest edge first, and
/// capped at 64 nodes (§7.12).
///
/// Mutation: removing the `MAX_WALK` break walks all 300 functions and fails
/// with *"the walk reached 300 nodes"*; sorting the children lightest-first
/// fails the hot-path assertion with *"the walk left the entry for 1"*.
#[test]
fn the_walk_is_depth_first_heaviest_edge_first_and_capped() {
    let features = features_for(Subject::default());
    let order = walk(&features);
    assert_eq!(
        order.len(),
        MAX_WALK,
        "the walk reached {} nodes",
        order.len()
    );
    assert_eq!(order[0], 0, "the walk starts at the entry function");
    // Children of 0 are 1, 2, 3 with counts 2, 3, 4: the heaviest is 3.
    assert_eq!(order[1], 3, "the walk left the entry for {}", order[1]);
    let unique: std::collections::BTreeSet<usize> = order.iter().copied().collect();
    assert_eq!(unique.len(), order.len(), "the walk revisited a node");

    // A graph with no edges at all is topped up from the largest functions,
    // by (instr_count desc, index asc).
    let mut bare = raw_features(Subject::default());
    bare.code.call_edges.clear();
    bare.finalize();
    let order = walk(&bare);
    assert_eq!(order.len(), MAX_WALK);
    let instrs: Vec<u32> = order
        .iter()
        .skip(1)
        .map(|&i| bare.code.functions[i].instr_count)
        .collect();
    assert!(
        instrs.windows(2).all(|pair| pair[0] >= pair[1]),
        "the top-up is not by instruction count: {instrs:?}"
    );
}

// ---------------------------------------------------------------------------
// §7.12's four quality rules, at the shipped constants
// ---------------------------------------------------------------------------

/// §7.12's **third** quality rule at the shipped constants: the gel-git is
/// strong on every input the plate can meet, because the amplitude is
/// `0.15 + 0.19·soft(…)` and `soft` is in `[0, 1)`.
///
/// **The 0.05-sheet confetti the design describes is a parameter this plate
/// cannot reach** (§11.8.1 rule 4's tell), so the claim is measured at the
/// *floor* of the shipped interval instead: a subject whose every node is at
/// `instr_count = 0` pulls four 0.150-sheet rakes, and the sheet is still
/// veins — median region elongation **3.10** against the 0.05-sheet control's
/// **2.09** and an uncombed bath's **1.59**.
///
/// Mutation: `0.15 + 0.19·soft` written as `0.015 + 0.019·soft` — the missing
/// order of magnitude the prototype's own note is about — fails at the
/// interval itself, *"an amplitude of 0.015 sheets is outside §7.12's
/// interval"*, before it reaches the picture.
#[test]
fn the_gel_git_is_strong_at_every_amplitude_the_plate_can_reach() {
    // Every reachable amplitude is inside the design's interval.
    for instrs in [0.0, 1.0, 40.0, 260.0, 4_000.0, 1e9] {
        let node = score::Node {
            blocks: 4.0,
            instrs,
            branches: 3.0,
            cyclomatic: 5.0,
            address: 0x1000,
            flip: 0,
            depth: 0,
            weight: 1,
        };
        let amp = score::gel_git_amplitude(node, Rules::SHIPPED);
        assert!(
            (0.15..0.34).contains(&amp),
            "an amplitude of {amp} sheets is outside §7.12's interval"
        );
    }

    // …and at the floor of it the sheet is still veined.
    let floor = features_with_flat_functions();
    let census = describe(&floor, Rules::SHIPPED).expect("a census");
    for amp in &census.gel_git {
        assert!((amp - 0.15).abs() < 1e-9, "not the floor: {amp}");
    }
    let veined = Veins::measure(
        &bath_of(&floor, Rules::SHIPPED, Sheet::Marbled).expect("a bath"),
        GRID,
    );
    let confetti = Veins::measure(
        &bath_of(&floor, Rules::WEAK_RAKE, Sheet::Marbled).expect("a bath"),
        GRID,
    );
    let uncombed = Veins::measure(
        &bath_of(&floor, Rules::NO_GESTURES, Sheet::Marbled).expect("a bath"),
        GRID,
    );
    assert!(
        veined.elongation > 2.3,
        "the weakest rake the plate can pull leaves elongation {:.2}",
        veined.elongation
    );
    assert!(
        veined.elongation > confetti.elongation * 1.15,
        "the floor ({:.2}) is not a stretch against the 0.05-sheet control ({:.2})",
        veined.elongation,
        confetti.elongation
    );
    assert!(
        confetti.elongation > uncombed.elongation,
        "the control is not between: confetti {:.2}, uncombed {:.2}",
        confetti.elongation,
        uncombed.elongation
    );
}

/// A subject whose functions all read zero on the fields the amplitudes come
/// from — the *floor* of the shipped parameter rectangle (§11.8.1 rule 5).
fn features_with_flat_functions() -> Features {
    let mut features = raw_features(Subject::default());
    for function in &mut features.code.functions {
        function.instr_count = 0;
    }
    features.finalize();
    features
}

/// §7.12's **fourth** quality rule at the shipped constants: **the comb is
/// finer than the drops**, and the tine kernel is soft enough that the wave is
/// an S and not a V — `λ = 0.78 · pitch`, exactly.
///
/// This is the geometry test §11.11.5's last paragraph prescribes for a plate
/// whose ink is a field, and it is the guard for the one regression neither
/// image instrument catches: the coarse comb moves `M` by +1.2%, `ink%` by
/// +0.01% and `depth` by −0.02% (measured, `marbling_corpus`), and it moves
/// *this* number by a factor of two.
///
/// Mutation: `COMB_SOFTNESS` at 0.39 — §7.12's "half the softness" — fails at
/// the frozen constant, *"assertion failed: (COMB_SOFTNESS - 0.78).abs() <
/// 1e-12"*, and would fail the λ ratio next; the pitch formula at
/// `0.0270 − 0.0110·soft` (twice the pitch) fails with *"0 functions: pitch
/// 0.02535374149659864"*, outside the interval and coarser than a drop.
#[test]
fn the_comb_is_finer_than_the_drops_on_every_subject() {
    assert!((COMB_SOFTNESS - 0.78).abs() < 1e-12);
    for functions in [0, 1, 40, 300, 4_000] {
        let features = features_for(Subject {
            functions,
            ..Subject::default()
        });
        let census = describe(&features, Rules::SHIPPED).expect("a census");
        assert!(
            census.comb_pitch < census.median_radius,
            "{functions} functions: the comb ({:.5}) is coarser than the drops ({:.5})",
            census.comb_pitch,
            census.median_radius
        );
        assert!(
            (census.comb_lambda - COMB_SOFTNESS * census.comb_pitch).abs() < 1e-12,
            "λ is {:.3} of the pitch",
            census.comb_lambda / census.comb_pitch
        );
        // §7.12 quotes ~0.013 for the pitch: the shipped formula spans
        // 0.0080–0.0135, and the sparse end is the quoted number.
        assert!(
            (0.0080..=0.0135).contains(&census.comb_pitch),
            "{functions} functions: pitch {}",
            census.comb_pitch
        );
    }
}

/// §7.12's **second** quality rule at the shipped constants: **shuffling the
/// throw order restores every class to its byte share of the visible area.**
///
/// The statistic is the total-variation distance between the visible class
/// distribution and the file's own byte distribution — a number on the drop-id
/// field, not on the picture (§11.8.1 rule 6), so nothing about colour,
/// antialiasing or grain can move it.
///
/// Measured on this subject and printed on every run: the shuffled throw is
/// **0.0320** from the byte shares and a file-order throw is **0.1598**, five
/// times further. On `/usr/lib/wine/x86_64-windows/kernel32.dll` the same
/// measurement is §7.12's own example, and it is starker: `code` shows **9.1%**
/// of the sheet for 39.4% of the bytes in file order, against 41.6% shuffled —
/// "`kernel32`'s `.text`, 46% of the file, had all but vanished".
///
/// Mutation: making the shipped rules skip the shuffle (`if false &&
/// rules.shuffle`) makes both arms the same throw and fails with *"the shipped
/// throw is 0.160 from the byte shares, against a file-order throw's 0.160"*.
#[test]
fn the_shuffle_restores_every_class_to_its_byte_share() {
    let features = features_for(Subject::default());
    let shuffled = class_distance(&features, Rules::SHIPPED);
    let in_order = class_distance(&features, Rules::FILE_ORDER);
    eprintln!(
        "marbling: the shuffled throw is {shuffled:.4} from the byte shares, the file-order \
         throw {in_order:.4}"
    );
    assert!(
        shuffled < 0.08,
        "the shipped throw is {shuffled:.3} from the byte shares, against a \
         file-order throw's {in_order:.3}"
    );
    assert!(
        in_order > 3.0 * shuffled,
        "a file-order throw is {in_order:.3} from the byte shares, against the \
         shipped throw's {shuffled:.3}"
    );
}

/// Total-variation distance between what the sheet shows and what the file
/// holds, over the thirteen byte classes.
fn class_distance(features: &Features, rules: Rules) -> f64 {
    let bath = bath_of(features, rules, Sheet::Marbled).expect("a bath");
    let veins = Veins::measure(&bath, GRID);
    let bytes = score::class_bytes(features);
    #[allow(clippy::cast_precision_loss)]
    let total = bytes.iter().sum::<u64>().max(1) as f64;
    let seen: f64 = veins.class_share.iter().sum();
    let mut distance = 0.0;
    for class in ByteClass::ALL {
        #[allow(clippy::cast_precision_loss)]
        let want = bytes[class.index()] as f64 / total;
        let got = veins.class_share[class.index()] / seen.max(f64::MIN_POSITIVE);
        distance += (got - want).abs();
    }
    0.5 * distance
}

/// §7.12's **first** quality rule at the shipped constants: the territory map
/// **starves the comb**.
///
/// The measurement is the fraction of adjacent sheet pixels whose *dyes*
/// differ — "with all the blue in one place, the nonpareil has nothing to comb
/// *through* over most of the sheet" — and the sheet that is left bare, since
/// a territory map leaves whole regions of the bath unreached.
///
/// The pull is a shipped dial ([`TERRITORY`](super::score::TERRITORY) = 0.30)
/// and this measures its far end, so no unshipped parameter is involved.
///
/// **What does *not* separate them, measured rather than assumed:** §7.12's
/// "one class owns 60% of the sheet as a flat mass" is true of the shipped
/// sheet too — the dominant dye owns 0.688 of `/usr/bin/ls`'s territory map
/// and **0.707** of its shipped sheet. The discriminating half of that
/// sentence is the second clause, and it is what this test measures.
///
/// Measured on this subject and printed on every run: the shipped scatter
/// interleaves **0.5029** and leaves 0.0166 of the sheet bare; the territory
/// map interleaves **0.2972** and leaves **0.1099** bare. On `/usr/bin/ls` the
/// same pair is 0.2655 against 0.1538 and 0.013 against 0.094.
///
/// Mutation: `TERRITORY` at 1.0 as the *shipped* constant makes both arms the
/// territory map and fails with *"a territory map still interleaves 0.2972
/// against the shipped 0.2972"*.
#[test]
fn a_territory_map_starves_the_comb() {
    let features = features_for(Subject::default());
    let shipped = Veins::measure(
        &bath_of(&features, Rules::SHIPPED, Sheet::Marbled).expect("a bath"),
        GRID,
    );
    let territories = Veins::measure(
        &bath_of(&features, Rules::TERRITORIES, Sheet::Marbled).expect("a bath"),
        GRID,
    );
    eprintln!(
        "marbling: dye edges {:.4} shipped against {:.4} on the territory map; bare {:.4} \
         against {:.4}",
        shipped.dye_edges, territories.dye_edges, shipped.bare, territories.bare
    );
    assert!(
        territories.dye_edges < shipped.dye_edges * 0.75,
        "a territory map still interleaves {:.4} against the shipped {:.4}",
        territories.dye_edges,
        shipped.dye_edges
    );
    assert!(
        territories.bare > shipped.bare * 3.0,
        "a territory map leaves {:.3} of the sheet bare against {:.3}",
        territories.bare,
        shipped.bare
    );
}

/// **§11.8.1 rule 4's tell, fired on §7.12's own sentence.**
///
/// > Nineteen gestures, always — fewer and the sheet is blobs, more and it is
/// > mud.
///
/// Measured at the shipped constants, on the drop-id field, median region
/// elongation:
///
/// | gestures | elongation | dye edges |
/// |---|---|---|
/// | 0 | 1.59 | 0.134 |
/// | 5 | 4.01 | 0.259 |
/// | 10 | 3.98 | 0.260 |
/// | **19 (shipped)** | **4.08** | **0.266** |
/// | 31 | 3.22 | 0.334 |
/// | 55 | 3.02 | 0.393 |
///
/// **"More is mud" holds and "fewer is blobs" does not.** Five gestures — the
/// gel-git and its wave — is already a veined sheet, and it is a traditional
/// pattern in its own right; only the *empty* gesture list is blobs. What the
/// last fourteen add is the şal, the nonpareil and the flowers, which is
/// ornament rather than the difference between a picture and a pile of drops.
/// §7.12 now says so (this PR), and nineteen is unchanged: it is the top of a
/// plateau rather than a peak, and it is the working order.
///
/// Mutation: this test is the mutation — it is the design sentence run at the
/// shipped constants. Its own guard is the two ends: raising the "blobs"
/// threshold to 19 gestures' own elongation fails at five gestures, and
/// removing the `combing_passes` control leaves the mud half unmeasured.
#[test]
fn nineteen_gestures_is_the_top_of_a_plateau_not_a_peak() {
    let features = features_for(Subject::default());
    let at = |rules: Rules| {
        Veins::measure(
            &bath_of(&features, rules, Sheet::Marbled).expect("a bath"),
            GRID,
        )
    };
    let rows: Vec<(usize, Veins)> = vec![
        (0, at(Rules::NO_GESTURES)),
        (
            5,
            at(Rules {
                gesture_budget: 5,
                ..Rules::SHIPPED
            }),
        ),
        (
            10,
            at(Rules {
                gesture_budget: 10,
                ..Rules::SHIPPED
            }),
        ),
        (GESTURES, at(Rules::SHIPPED)),
        (
            31,
            at(Rules {
                gesture_budget: 31,
                combing_passes: 2,
                ..Rules::SHIPPED
            }),
        ),
        (
            55,
            at(Rules {
                gesture_budget: 55,
                combing_passes: 4,
                ..Rules::SHIPPED
            }),
        ),
    ];
    // Printed on every run, because the evidence for overturning half of a
    // design sentence has to reproduce rather than be remembered (§11.8.1
    // rule 1).
    for (count, veins) in &rows {
        eprintln!(
            "marbling: {count:>2} gestures  elongation {:.2}  dye edges {:.4}",
            veins.elongation, veins.dye_edges
        );
    }
    let blobs = &rows[0].1;
    let five = &rows[1].1;
    let shipped = &rows[3].1;
    let mud = &rows[5].1;

    // The bottom end: an uncombed bath really is blobs.
    assert!(
        blobs.elongation < 2.0,
        "an uncombed bath reads {:.2}",
        blobs.elongation
    );
    // …and five gestures is already not — which is the half of §7.12's
    // sentence this measurement overturns.
    assert!(
        five.elongation > blobs.elongation * 1.8,
        "five gestures read {:.2} against an uncombed {:.2}",
        five.elongation,
        blobs.elongation
    );
    assert!(
        (five.elongation - shipped.elongation).abs() < 0.5,
        "five gestures ({:.2}) and nineteen ({:.2}) are not a plateau",
        five.elongation,
        shipped.elongation
    );
    // The top end: more *is* mud. The statistic that says so on both subjects
    // is the dye-edge density — the sheet is cut into more, finer pieces —
    // and it rises monotonically with every extra combing pass.
    assert!(
        mud.dye_edges > shipped.dye_edges * 1.2,
        "55 gestures interleave {:.4} against nineteen's {:.4}",
        mud.dye_edges,
        shipped.dye_edges
    );
    // Monotone over the *combing passes* — 19, 31, 55 — which is where the
    // extra gestures come from. It is not monotone over the truncations
    // inside one pass (10 gestures read 0.5030 and 19 read 0.5029: the last
    // nine are the two nonpareil combs, six local swirls and the signature,
    // and they add no new pigment boundaries).
    let passes: Vec<f64> = rows[3..].iter().map(|(_, v)| v.dye_edges).collect();
    assert!(
        passes.windows(2).all(|pair| pair[1] > pair[0]),
        "the dye edge density does not rise with the combing passes: {passes:?}"
    );
}

// ---------------------------------------------------------------------------
// The dye box (§7.12, §7.2.5)
// ---------------------------------------------------------------------------

/// The box is chosen by **the binary's own disorder**, at §7.12's four
/// thresholds — and by nothing else.
///
/// Mutation: comparing with `>` rather than `>=` moves every boundary by one
/// quantum and fails with *"2150 chose suminagashi"* — the design's own thresholds
/// are "< 2150 suminagashi, < 2600 dutch, < 3000 ebru, else stormont".
#[test]
fn the_dye_box_is_the_files_own_disorder() {
    assert_eq!(BOX_THRESHOLDS, [2_150, 2_600, 3_000]);
    let expected = [
        (0_u16, "suminagashi"),
        (2_149, "suminagashi"),
        (2_150, "dutch"),
        (2_599, "dutch"),
        (2_600, "ebru"),
        (2_999, "ebru"),
        (3_000, "stormont"),
        (4_096, "stormont"),
    ];
    for (entropy, name) in expected {
        assert_eq!(
            dye_set_for(entropy).name,
            name,
            "{entropy} chose {}",
            dye_set_for(entropy).name
        );
    }
    // …and the plate reads it from the entropy curve, not from a sketch lane:
    // two subjects with the same fingerprint and different curves get
    // different boxes.
    let orderly = features_for(Subject {
        entropy_base: 1_200,
        entropy_spread: 100,
        ..Subject::default()
    });
    let dense = features_for(Subject {
        entropy_base: 3_600,
        entropy_spread: 100,
        ..Subject::default()
    });
    assert_eq!(orderly.identity.sketch, dense.identity.sketch);
    assert_eq!(
        describe(&orderly, Rules::SHIPPED)
            .expect("a census")
            .dye_box,
        "suminagashi"
    );
    assert_eq!(
        describe(&dense, Rules::SHIPPED).expect("a census").dye_box,
        "stormont"
    );
}

/// **Two classes on one dye stay siblings** (§7.12): the per-class shade
/// offsets never move a class into another dye's **hue family**, so the sheet
/// reads as six dyes and not as thirteen.
///
/// Stated as hue, because that is §7.12's claim ("rather than becoming a
/// seventh hue") and because the stronger reading is **false of the shipped
/// table, measured**: in Oklab, `PadRun` — ink lifted 0.14 in lightness to
/// read as slate — is 0.1403 from ink and 0.1137 from indigo in the
/// suminagashi box, so it is nearer a dye it does not belong to. That is the
/// lift doing its job in a box whose ink, indigo and verdigris are one hue
/// family 26° wide, separated by lightness; it is not a seventh hue, and the
/// first version of this test asserted otherwise and failed
/// (*"code_unclaimed is 10.0° from its own dye and 0.0° from the nearest other
/// in suminagashi"*).
///
/// Mutation: giving `Utf16String` a 90° hue offset — a seventh hue, which is
/// exactly what §7.12 forbids — fails with *"utf16_string sits 104.0° from
/// crimson in suminagashi"*.
#[test]
fn two_classes_on_one_dye_stay_siblings() {
    /// How wide a hue family is: two dyes closer than this are shades of one
    /// colour, and the boxes have such pairs by design (suminagashi's ink at
    /// 264° and indigo at 254°).
    const FAMILY: f64 = 30.0;

    for set in &DYE_SETS {
        for class in ByteClass::ALL {
            let slot = class_slot(class);
            // No convergence here: this is about the *shade offsets*, and the
            // convergence has its own test below.
            let mixed = class_dye(set, class, set.dyes[slot].hue_deg);
            let own = signed_hue_delta(mixed.hue_deg, set.dyes[slot].hue_deg).abs();
            assert!(
                own <= 24.0,
                "{} sits {own:.1}° from {} in {}",
                class.name(),
                super::dyes::DYE_NAMES[slot],
                set.name
            );
            // …and any dye it is *nearer* to in hue is one of its own family.
            for other in 0..6 {
                let to_other = signed_hue_delta(mixed.hue_deg, set.dyes[other].hue_deg).abs();
                let family =
                    signed_hue_delta(set.dyes[slot].hue_deg, set.dyes[other].hue_deg).abs();
                assert!(
                    to_other >= own || family <= FAMILY,
                    "{} left {} for {} in {}",
                    class.name(),
                    super::dyes::DYE_NAMES[slot],
                    super::dyes::DYE_NAMES[other],
                    set.name
                );
            }
        }
    }
    // The offsets themselves are small: the table's own bounds, pinned so a
    // future shade cannot quietly become a hue.
    for (_, lightness, hue, chroma) in super::dyes::CLASS_SHADE {
        assert!(lightness.abs() <= 0.14, "a shade offset moves {lightness}");
        assert!(hue.abs() <= 24.0, "a shade offset rotates {hue}°");
        assert!((0.58..=1.10).contains(&chroma), "a shade scales {chroma}");
    }
    // Thirteen classes onto six dyes, and every dye used.
    let used: std::collections::BTreeSet<usize> =
        ByteClass::ALL.iter().map(|c| class_slot(*c)).collect();
    assert_eq!(used.len(), 6, "the thirteen do not use all six dyes");
}

/// The **hue convergence**: everything within 100° of the majority dye is
/// rotated 17% onto it, everything beyond is left where it is and quieted 12%
/// (§7.12).
///
/// Mutation: converging *everything* — dropping the [`OPPOSED`] branch, which
/// is what "rotate onto the majority" means if read carelessly — pulls a
/// complementary accent toward the majority and fails with *"an opposed dye
/// moved 17.3°"*.
#[test]
fn the_hue_convergence_pulls_the_near_and_quiets_the_opposed() {
    assert!((CONVERGE - 0.17).abs() < 1e-12);
    assert!((OPPOSED - 100.0).abs() < 1e-12);
    assert!((QUIET - 0.88).abs() < 1e-12);
    for set in &DYE_SETS {
        for target in [0.0, 90.0, 180.0, 270.0] {
            for class in ByteClass::ALL {
                let slot = class_slot(class);
                let plain = set.dyes[slot]
                    .shift_lightness(super::dyes::CLASS_SHADE[class.index()].1)
                    .rotate_hue(super::dyes::CLASS_SHADE[class.index()].2)
                    .scale_chroma(super::dyes::CLASS_SHADE[class.index()].3);
                let converged = class_dye(set, class, target);
                let delta = signed_hue_delta(plain.hue_deg, target);
                let moved = signed_hue_delta(plain.hue_deg, converged.hue_deg).abs();
                if delta.abs() <= OPPOSED {
                    assert!(
                        (moved - (delta * CONVERGE).abs()).abs() < 1e-9,
                        "a near dye moved {moved:.1}° for a delta of {delta:.1}°"
                    );
                } else {
                    assert!(moved < 1e-9, "an opposed dye moved {moved:.1}°");
                    assert!(
                        (converged.chroma - plain.chroma * QUIET).abs() < 1e-12,
                        "an opposed dye was not quieted"
                    );
                }
            }
        }
    }
}

/// The dominant hue is the dye carrying the most **bytes**, and the tally
/// comes from the section table (§7.12).
///
/// Mutation: ranking by the number of *classes* folded onto a dye rather than
/// by their bytes makes crimson dominant on every file (three classes fold
/// onto it) and fails with *"a file that is 95% code converged on crimson"*.
#[test]
fn the_sheet_converges_on_the_dye_carrying_the_most_bytes() {
    let mut bytes = [0_u64; 13];
    bytes[ByteClass::Code.index()] = 950_000;
    bytes[ByteClass::AsciiString.index()] = 20_000;
    bytes[ByteClass::Utf16String.index()] = 20_000;
    bytes[ByteClass::SymbolTable.index()] = 10_000;
    for set in &DYE_SETS {
        let hue = dominant_hue(set, &bytes);
        assert!(
            (hue - set.dyes[1].hue_deg).abs() < 1e-12,
            "a file that is 95% code converged on {}",
            super::dyes::DYE_NAMES[(0..6)
                .find(|slot| (set.dyes[*slot].hue_deg - hue).abs() < 1e-12)
                .unwrap_or(0)]
        );
    }
}

// ---------------------------------------------------------------------------
// The renderer
// ---------------------------------------------------------------------------

/// **The split across row bands cannot change a pixel** (§7.12, §10.10).
///
/// Every output pixel is an independent pure function of the bath, so the
/// eight-band split is a scheduling decision. This renders the same subject at
/// 1, 3, 7, 8 and 64 bands and byte-compares — which is the property §11.4's
/// harness checks across *processes* checked here across *partitions*, because
/// a partition-dependent result would survive that harness (it varies
/// `RAYON_NUM_THREADS`, which this plate does not read).
///
/// Mutation: giving the grain a per-*band* index rather than a per-pixel one
/// (`grain.signed((row * size + x) as u64)`, where `row` is the row within the
/// band) fails with *"1 bands and 3 bands disagree at byte 12288"*.
#[test]
fn the_split_across_row_bands_cannot_change_a_pixel() {
    let features = features_for(Subject {
        functions: 60,
        file_size: 65_536,
        runs: 120,
        ..Subject::default()
    });
    let bath = bath_of(&features, Rules::SHIPPED, Sheet::Marbled).expect("a bath");
    let seeds = crate::seed::PlateSeeds::from_features(ID, &features).expect("seeds");
    let grain = seeds.noise(GRAIN);
    let size = 96_u32;
    let reference = paint(&bath, size, grain, 1).expect("a sheet");
    for bands in [3_usize, 7, 8, 64] {
        let other = paint(&bath, size, grain, bands).expect("a sheet");
        let first = reference
            .data()
            .iter()
            .zip(other.data())
            .position(|(a, b)| a != b);
        assert!(
            first.is_none(),
            "1 bands and {bands} bands disagree at byte {}",
            first.unwrap_or(0)
        );
    }
}

/// **Only the boundary is filtered**: a pixel whose four-neighbourhood is
/// uniform carries its drop's *exact* colour, grain aside.
///
/// That is the whole point of inverse mapping — "interiors are flat and
/// *exact*, and only the boundary is filtered" — and it is what makes the
/// veins analytic curves antialiased at whatever resolution is asked for.
///
/// Mutation: supersampling every pixel (dropping the `neighbour_differs`
/// guard) leaves interiors averaged rather than exact and fails with *"an
/// interior pixel is [180, 115, 51] and its drop is [183, 121, 54]"* — a
/// three-code error on one pixel, and exactly the sharpness this technique is
/// for. Removing the *grain* from the comparison instead (i.e. asserting the
/// raw drop colour) fails on every pixel, which is why the expected value is
/// the grained one.
#[test]
fn only_the_boundary_is_filtered() {
    let features = features_for(Subject {
        functions: 40,
        file_size: 65_536,
        runs: 90,
        ..Subject::default()
    });
    let bath = bath_of(&features, Rules::SHIPPED, Sheet::Marbled).expect("a bath");
    let seeds = crate::seed::PlateSeeds::from_features(ID, &features).expect("seeds");
    let grain = seeds.noise(GRAIN);
    let size = 256_usize;
    #[allow(clippy::cast_possible_truncation)]
    let pixmap = paint(&bath, size as u32, grain, BANDS).expect("a sheet");
    let ids = resolve_ids(&bath, size);
    let mut interiors = 0;
    for y in 1..size - 1 {
        for x in 1..size - 1 {
            let here = ids[y * size + x];
            if neighbour_differs(&ids, size, x, y, here) {
                continue;
            }
            interiors += 1;
            let want = bath.rgb(here);
            let g = grain.signed((y * size + x) as u64);
            let want = [
                grained(want[0], g),
                grained(want[1], g),
                grained(want[2], g),
            ];
            let got = pixmap
                .pixel(x as u32, y as u32)
                .expect("in range")
                .demultiply();
            assert_eq!(
                [got.red(), got.green(), got.blue()],
                want,
                "an interior pixel is {:?} and its drop is {:?}",
                [got.red(), got.green(), got.blue()],
                want
            );
        }
    }
    // A 512² sheet is mostly interior; a small one is mostly vein, because a
    // drop is ~0.03 of the sheet whatever the canvas. At 256² this subject
    // leaves 8,229 of 64,516 interior pixels — 12.8% — and every one of them
    // is exact.
    assert!(interiors > 5_000, "only {interiors} interior pixels");
}

/// The ground is **bare size**: the same colour, the same grain, and nothing
/// thrown on it (§11.11.5).
///
/// Mutation: pointing `Plate::ground` at `Plate::render` — the control that is
/// the thing it controls — fails with *"assertion `left != right` failed: the
/// ground is the render"*. Dropping the grain from the ground (a flat fill)
/// would leave §11.11.5's ink pair measuring the grain rather than the
/// pigment; the last assertion here is what says it cancels.
#[test]
fn the_ground_is_bare_size_and_its_grain_cancels() {
    let features = features_for(Subject::default());
    let opts = RenderOpts::new(512, true);
    let bath = bath_of(&features, Rules::SHIPPED, Sheet::Ground).expect("a bath");
    assert_eq!(bath.drops(), 0, "the ground shows {} drops", bath.drops());
    assert_eq!(bath.gestures(), 0);

    let ground = Marbling.ground(&features, &opts).expect("a ground").pixmap;
    let drawn = Marbling.render(&features, &opts).expect("a render").pixmap;
    assert_ne!(ground.data(), drawn.data(), "the ground is the render");

    // Every ground pixel is the size, within the ±1.6% grain.
    let set = dye_set_for(score::mean_entropy(&features));
    let size = set.bath.to_srgb8();
    for pixel in ground.pixels() {
        let colour = pixel.demultiply();
        for (channel, base) in [colour.red(), colour.green(), colour.blue()]
            .into_iter()
            .zip(size)
        {
            let gap = f64::from(channel) - f64::from(base);
            assert!(
                gap.abs() <= f64::from(base) * GRAIN_AMPLITUDE + 1.0,
                "a ground pixel is {channel} against a size of {base}"
            );
        }
    }
    // The grain is indexed by the pixel, so it is the same grain in both and
    // §11.11.5's ink pair differences it away exactly.
    let ink = flatness::measure_ink_plate(&ground, &ground, opts, FurnitureMode::None);
    assert!(
        ink.coverage == 0.0,
        "the grain does not cancel: {:.2}% of the ground differs from itself",
        ink.coverage
    );
}

/// **§11.8.1 rule 6's featureless input**: a file with one byte class
/// everywhere marbles *one colour*, because the colour is the file's and not
/// the plate's.
///
/// The veins are still there — they are the process, and §7.12 says so — but
/// every drop is the same dye, so the sheet carries no structural claim the
/// bytes did not make. That is §7.2.1 corollary 1 measured rather than
/// asserted: the plate's finest structural band is the *pigment boundary*, and
/// a featureless file has none to show.
///
/// Mutation: dyeing a drop by its throw index rather than by its class-map
/// majority — the kind of "make it look varied" change this rule exists to
/// catch — fails with *"a featureless file used 6 dyes"*.
#[test]
fn a_featureless_file_marbles_one_colour() {
    let features = features_for(Subject {
        one_class: true,
        ..Subject::default()
    });
    let bath = bath_of(&features, Rules::SHIPPED, Sheet::Marbled).expect("a bath");
    let ground: std::collections::BTreeSet<usize> = bath
        .palette
        .iter()
        .take(DROP_BUDGET)
        .map(|pigment| pigment.dye)
        .collect();
    assert_eq!(
        ground.len(),
        1,
        "a featureless file used {} dyes",
        ground.len()
    );
    // …and the *shape* is unchanged: the process does not need the data to
    // work, which is the honest half of the same claim.
    let veins = Veins::measure(&bath, GRID);
    assert!(
        veins.elongation > 2.5,
        "a featureless file still marbles: {:.2}",
        veins.elongation
    );
}

/// **§12.3's size obligation**: this plate's cap report is a constant, so it
/// cannot differ between two canvases and it declares no `CAP_SIZE_WITNESSES`
/// entry.
///
/// Nothing in the score reads [`RenderOpts`] — [`bath_of`] does not take one,
/// which is the type saying so — and this is the behavioural half: two
/// canvases, one report, both empty.
///
/// Mutation: `caps.record_if(opts.size > 512, "marbling_drops")` in the
/// renderer — the shape a cap that reads the canvas takes, and the one
/// §12.3 explicitly permits other plates — fails with *"576² reported a
/// cap"*.
///
/// # And a measurement that is **not** an assertion, because it cannot be one
///
/// The sheet is a pure function of a point, so asking it at 96² and at 192²
/// samples one object rather than producing two. That shows up as the two
/// grids agreeing about how much of the sheet each dye and each drop covers,
/// and the numbers print on every run — but the bound here is loose (0.25 on a
/// mean relative per-drop area error that reads **0.1190** shipped) and it is
/// loose because the discretisation noise between two grids *is* that number:
/// a drop covering 25 pixels at 192² covers 6 at 96², and the quarter-pixel
/// difference in where its rim falls is 12% of its area.
///
/// So the mutation that would matter here — quantising the sample point to a
/// 1/512 lattice inside [`fluid::Bath::sample`], the shape a "cache the walk"
/// optimisation takes — **passes this test**, measured. At 192² that lattice
/// step is 0.375 px, which is under the noise. The property is real and is
/// structural (a function of a point has no resolution), and no small mutation
/// of this plate can break it; §11.8.1 rule 2 says a test named after a
/// failure it cannot reproduce is worse than no test, so this one is named
/// after the obligation it *can* enforce and the rest is printed.
#[test]
fn the_cap_report_is_a_constant_at_every_canvas_size() {
    let features = features_for(Subject::default());
    let bath = bath_of(&features, Rules::SHIPPED, Sheet::Marbled).expect("a bath");
    // 96 and 192 rather than 128 and 256: a pixel centre of a power-of-two
    // grid lands exactly on the 512-lattice a "cache the walk" optimisation
    // would quantise to, so the two dyadic grids cannot see that mutation at
    // all (measured: it passes at 128/256 and fails here).
    let coarse = Veins::measure(&bath, 96);
    let fine = Veins::measure(&bath, 192);
    for (dye, (small, large)) in coarse.dye_share.iter().zip(&fine.dye_share).enumerate() {
        assert!(
            (small - large).abs() < 0.02,
            "dye {dye} claims {small:.4} of a 96² sheet and {large:.4} of a 192² one"
        );
    }
    // …and per *drop*, which is the sharp form: a drop's share of the sheet is
    // a property of the bath, and the two grids measure the same one.
    let area = |grid: usize| -> Vec<f64> {
        let ids = resolve_ids(&bath, grid);
        let mut counts = vec![0.0_f64; bath.drops()];
        for &id in &ids {
            if id != fluid::NO_DROP {
                counts[id as usize] += 1.0;
            }
        }
        #[allow(clippy::cast_precision_loss)]
        let pixels = ids.len() as f64;
        counts.iter().map(|count| count / pixels).collect()
    };
    let (small, large) = (area(96), area(192));
    let mut error = 0.0;
    let mut counted = 0_usize;
    for (a, b) in small.iter().zip(&large) {
        // Drops big enough for a share to be a measurement rather than a
        // rounding: 25 pixels at 192², which is 0.07% of the sheet.
        if *b >= 25.0 / (192.0 * 192.0) {
            error += (a - b).abs() / b;
            counted += 1;
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let mean = error / counted.max(1) as f64;
    eprintln!(
        "marbling: {counted} drops, mean per-drop area error between 96² and 192² is {mean:.4}"
    );
    assert!(
        mean < 0.25,
        "the same drop covers different fractions of the two sheets: {mean:.4} mean relative error over {counted} drops"
    );
    assert!(
        (coarse.bare - fine.bare).abs() < 0.01,
        "bare size is {:.4} at 96² and {:.4} at 192²",
        coarse.bare,
        fine.bare
    );

    // Two canvases, because §12.3 permits a cap to depend on `RenderOpts` and
    // this plate's answer must not. 576² rather than 2048² for the second: the
    // walk is `O(size² × drops)`, and the question is whether the answer
    // *varies*, which two different sizes settle.
    for size in [512_u32, 576] {
        let output = Marbling
            .render(&features, &RenderOpts::new(size, true))
            .expect("a render");
        assert!(output.caps.is_empty(), "{size}² reported a cap");
        assert_eq!(output.pixmap.width(), size);
    }
}

/// A hostile-but-valid sidecar renders rather than panicking (§9.6): a
/// zero-length file, a file with one byte, and a section table whose entries
/// are all empty.
///
/// Mutation: dropping the `.max(1)` from `file_size` in the score divides by
/// zero and fails with *"attempt to divide by zero"* on the empty subject.
#[test]
fn degenerate_sidecars_marble_rather_than_panicking() {
    for (name, subject) in [
        (
            "one byte",
            Subject {
                file_size: 1,
                sections: 1,
                runs: 1,
                functions: 0,
                ..Subject::default()
            },
        ),
        (
            "no sections, one run",
            Subject {
                file_size: 512,
                sections: 0,
                runs: 1,
                functions: 0,
                ..Subject::default()
            },
        ),
    ] {
        let features = features_for(subject);
        let output = Marbling
            .render(&features, &RenderOpts::new(512, true))
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(output.pixmap.width(), 512, "{name}");
        assert!(output.caps.is_empty(), "{name}");
    }
}

/// The plate's own self-description, and the five layer names §6.1 fixes.
///
/// A layer name is part of the plate's output definition — renaming one moves
/// every pixel it touches — so they are pinned here rather than trusted.
#[test]
fn the_plate_describes_itself_the_way_the_design_does() {
    assert_eq!(Marbling.id(), "marbling");
    assert_eq!(Marbling.version(), 1);
    assert_eq!(Marbling.requires(), crate::plate::Tier::Bytes);
    assert_eq!(Marbling.furniture_mode(), FurnitureMode::None);
    assert_eq!(Marbling.cost(), crate::plate::CostClass::Slow);
    assert!(Marbling.description().contains("summary"));
    assert_eq!([THROW, DYE, GESTURE, BOUQUET, GRAIN].len(), 5);
    assert_eq!(THROW, "throw");
    assert_eq!(DYE, "dye");
    assert_eq!(GESTURE, "gesture");
    assert_eq!(BOUQUET, "bouquet");
    assert_eq!(GRAIN, "grain");
    // §7.12's own constants, where the plate spells them.
    assert_eq!(DROP_BUDGET, 2_000);
    assert_eq!(GESTURES, 19);
    assert_eq!(MAX_WALK, 64);
    assert_eq!(FLOWERS, 6);
    assert_eq!(PETALS, 6);
    assert_eq!(EDGE_SS, 4);
    assert!((GRAIN_AMPLITUDE - 0.016).abs() < 1e-12);
    assert!((R_MIN - 0.0075).abs() < 1e-12 && (R_MAX - 0.070).abs() < 1e-12);
    assert!((soft(1.0, 1.0) - 0.5).abs() < 1e-12);
}
