//! The score: `Features` → one ordered list of throws and gestures (§7.12).
//!
//! Nothing here touches a pixel. It reads `Features` and nothing else
//! (invariant B1) and emits the [`Bath`] the fluid model then renders by
//! inverse mapping.
//!
//! # The working order is craft and is fixed; the data fills it in
//!
//! | # | stage | gestures | driven by |
//! |---|---|---|---|
//! | 1 | the ground — throw 2,000 drops | — | one per file region |
//! | 2 | **gel-git** — broad rakes, back and forth on one axis | 4 | nodes 0–3 |
//! | 3 | a transverse **wave** across the gel-git | 1 | node 4 |
//! | 4 | **şal** — free stylus strokes, angles quantised to a 30° rosette | 5 | nodes 5–9 |
//! | 5 | **nonpareil** — the fine comb across the gel-git, and its half-pitch mate | 2 | function count, code texture |
//! | 6 | **çiçekli** — 6 flowers of 6 concentric drops, floated on the finished ground | — | the 6 busiest functions |
//! | 7 | **bülbül yuvası** — a swirl inside each flower | 6 | the same functions |
//! | 8 | the marbler's signature: one long stylus stroke | 1 | node 10 |
//!
//! **Nineteen gestures, always** — [`GESTURES`], and
//! `nineteen_gestures_and_six_flowers_on_every_subject_shape` is what makes
//! "always" a measurement. The stages are emitted in this order into one
//! [`Event`] list, and the flowers are thrown *after* the combing, which is
//! the whole reason drops and gestures share a list (§7.12: "a flower floated
//! on a finished ground is still round while everything under it has been
//! drawn out into veins").
//!
//! # Where the parameters come from, in both tiers
//!
//! Each of the eleven gesture stages takes one [`Node`], and a node is
//! whichever measurement is aiming that stage. With a code tier the nodes are
//! a 64-deep depth-first walk of the call graph ([`walk`]); with none — raw
//! salvage, an unsupported ISA — they are the sections in file order
//! ([`Hand::of`]), which is §7.12's own degradation rule:
//!
//! > The byte-tier analogue walks the same shapes over the same file: **the
//! > DFS is replaced by the sections in file order** … The sheet is still
//! > nineteen gestures over 2,000 drops; what changes is which measurements
//! > aim them.
//!
//! [`Node`] is what makes that one code path rather than two: the byte tier
//! maps each section statistic **onto the scale of the function field it
//! stands in for**, so every stage below reads the same struct and only the
//! constructor changes. The substitutions are §7.12's, and the three that
//! need a scale carry it as a named constant with its reasoning
//! ([`BYTE_MASS_UNITS`], [`BYTE_MAD_PER_BRANCH`]); the two §7.12 does not name
//! are marked as this plate's extension of the same rule.

use exeviz_core::features::{ByteClass, CallTarget, Features, Function, Section};

use crate::field::hilbert;
use crate::palette::Oklch;
use crate::seed::{LayerNoise, PlateSeeds, SketchParams};

use super::dyes::{class_dye, dominant_hue, dye_set_for, DyeSet};
use super::fluid::{Bath, Drop, Event, Gesture, Pigment, Profile};

/// τ, for angles.
const TAU: f64 = core::f64::consts::TAU;

/// §12.3's first fixed count: **2,000 drops** in the ground throw.
///
/// Fixed rather than a data cap: [`apportion`] spends exactly this many
/// whenever the file has the bytes and the regions to spend them on, and
/// [`Census`](crate::plates::marbling::Census)`::ground_drops` is what says
/// so on a real subject.
pub const DROP_BUDGET: usize = 2_000;

/// §12.3's second fixed count: **19 gestures**, always.
pub const GESTURES: usize = 19;

/// §12.3's third fixed count: **64 walk nodes** — how deep the call-graph walk
/// may go (§7.12).
pub const MAX_WALK: usize = 64;

/// How many of those nodes the working order actually consumes: eleven, one
/// per gesture that takes a node (4 gel-git + 1 wave + 5 şal + 1 signature).
///
/// The walk is deeper than the order needs on purpose — §7.12 caps it at 64
/// and the order reads the first eleven — so the *shape* of the walk is what
/// picks the eleven rather than the walk stopping the moment it has enough.
pub const NODES: usize = 11;

/// Hilbert order used to fold a file offset onto the bath: 256 × 256 cells.
pub const HILBERT_ORDER: u32 = 8;

/// Total pigment area as a multiple of the sheet (§7.12): **2.2**.
///
/// Above 1 because drops overlap, and the surplus is pushed off the edges —
/// which is exactly why the throw order has to be shuffled (§7.12's second
/// quality rule).
pub const COVER: f64 = 2.20;

/// Drops are thrown over this multiple of the visible square, so a hard drag
/// never pulls bare size in from outside the sheet.
pub const OVERSCAN: f64 = 1.48;

/// How far a drop is pulled from its Halton scatter toward its address's own
/// quarter of the bath (§7.12): **30%**. 0 is a pure interleaved throw, 1 the
/// rejected territory map.
pub const TERRITORY: f64 = 0.30;

/// Smallest drop radius, in units of the visible square.
///
/// §7.2.3 tier 1: the drop radius is this plate's one **subject-gauged** mark
/// family (`√(bytes in its slice)`), so it is clamped to a legibility floor
/// and ceiling rather than quoted in canvas units. The floor is where §7.12's
/// documented loss lives: "sub-pixel drops are clamped rather than
/// accumulated, so a file with thousands of tiny sections loses a little
/// pigment area".
pub const R_MIN: f64 = 0.0075;

/// Largest drop radius, in units of the visible square.
pub const R_MAX: f64 = 0.070;

/// Gel-git rakes (§7.12 stage 2).
pub const GEL_GIT: usize = 4;

/// Şal stylus strokes (§7.12 stage 4).
pub const STROKES: usize = 5;

/// Flowers, and therefore vortices (§7.12 stages 6 and 7).
pub const FLOWERS: usize = 6;

/// Concentric drops per flower (§7.12 stage 6).
pub const PETALS: usize = 6;

/// Byte-tier scale: **a section's byte share, in instruction-count units**.
///
/// §7.12 replaces `instr_count` with "its byte share", and a share is in
/// `[0, 1]` where the field it stands in for is a count read through
/// `soft(·, 260)`. One quarter of the file therefore stands for 256
/// instructions — a middling function — which puts a `.text` owning half the
/// file at 0.66 of the amplitude range and a 2% section at 0.07 of it.
pub const BYTE_MASS_UNITS: f64 = 1_024.0;

/// Byte-tier scale: **entropy quanta per unit of `cyclomatic`**.
///
/// §7.12 replaces `cyclomatic` — the tine's sharpness — with "its entropy
/// MAD", which is in the curve's quanta (`bits × 512`, §3.4) where the field
/// it stands in for is a decision count in the low tens. A sixteenth of a bit
/// of mean absolute deviation stands for one decision point, so a section
/// whose entropy wanders by half a bit (256 quanta) pulls the tine of an
/// eight-branch function.
pub const BYTE_MAD_PER_BRANCH: f64 = 32.0;

/// How many equal file-order slices a file with no section table is marbled
/// from (§7.12): eleven, which is [`NODES`].
pub const RAW_SLICES: usize = NODES;

/// Which measurements are aiming the gestures — the census's own word for
/// which half of §7.12 ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandTier {
    /// A depth-first walk of the call graph (§7.12's table).
    Walk,
    /// The sections in file order (§7.12's "Degradation with no code tier").
    Sections,
    /// Eleven equal file-order slices: a file with no sections either.
    Slices,
}

impl HandTier {
    /// How the census prints it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            HandTier::Walk => "walk",
            HandTier::Sections => "sections",
            HandTier::Slices => "slices",
        }
    }
}

/// One gesture's parameter supply: a function of the call-graph walk, or the
/// section standing in for one.
///
/// The fields are named for what they *drive* nowhere and for the function
/// field they *are* everywhere, because that is what keeps the two
/// constructors honest: a reader can check `Hand::from_sections` against
/// §7.12's substitution list line by line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Node {
    /// `basic_blocks` | the section's mean class-run length, in bytes.
    ///
    /// Drives the rake pitch. Substituted directly into the same
    /// `soft(·, 40)`: a monotonous section (long runs) pulls a coarse rake, a
    /// finely mixed one a tighter one.
    pub blocks: f64,
    /// `instr_count` | the section's byte share × [`BYTE_MASS_UNITS`].
    ///
    /// Drives every amplitude, the flower's size and the swirl's strength.
    pub instrs: f64,
    /// `branch_count` | the section's class-run count.
    ///
    /// Drives the transverse wave's amplitude. **This plate's extension**:
    /// §7.12's substitution list does not name `branch_count`, and the run
    /// count is the byte landscape's own branchiness — the same statistic the
    /// nonpareil takes over the whole file.
    pub branches: f64,
    /// `cyclomatic` | the section's entropy MAD ÷ [`BYTE_MAD_PER_BRANCH`].
    ///
    /// Drives the tine sharpness λ and the swirl's reach.
    pub cyclomatic: f64,
    /// `entry_va` | the section's file offset.
    ///
    /// Drives the rake phase, the stroke position, the stroke angle and the
    /// flower's Hilbert locus.
    pub address: u64,
    /// `callees_out` | the node's index in file order.
    ///
    /// Its **parity** is the stroke's direction.
    pub flip: u64,
    /// `loop_depth_max` | the section's class-run count.
    ///
    /// Its **parity** is the swirl's direction. **This plate's extension**,
    /// for the reason `branches` is: §7.12 does not name `loop_depth_max`, and
    /// using the node index here as well would tie the swirl's direction to
    /// the stroke's on every byte-tier sheet.
    pub depth: u64,
    /// `callers_in` | the section's byte count.
    ///
    /// The flower ranking: §7.12's "six busiest functions", or its
    /// "six largest sections".
    pub weight: u64,
}

impl Node {
    /// The node a function supplies (§7.12's table).
    #[must_use]
    pub fn from_function(function: &Function) -> Self {
        Node {
            blocks: f64::from(function.basic_blocks),
            instrs: f64::from(function.instr_count),
            branches: f64::from(function.branch_count),
            cyclomatic: f64::from(function.cyclomatic),
            address: function.entry_va,
            flip: u64::from(function.callees_out),
            depth: u64::from(function.loop_depth_max),
            weight: u64::from(function.callers_in),
        }
    }
}

/// Everything the nineteen stages are aimed by: eleven-or-more gesture nodes,
/// exactly six flower loci, and the two whole-file numbers the nonpareil takes.
///
/// The fields are private and the invariant is why: `nodes` is never empty and
/// `flowers` is exactly [`FLOWERS`] long, which is what makes "nineteen
/// gestures, always" a property of the type rather than of the caller. Both
/// constructors go through [`Hand::of`].
#[derive(Debug, Clone, PartialEq)]
pub struct Hand {
    nodes: Vec<Node>,
    flowers: Vec<Node>,
    comb_population: f64,
    texture: f64,
    file_size: u64,
    tier: HandTier,
}

impl Hand {
    /// The hand this subject offers: the call graph if it has one, its
    /// sections if it does not.
    #[must_use]
    pub fn of(features: &Features) -> Self {
        let hand = if features.code.functions.is_empty() {
            Hand::from_sections(features)
        } else {
            Hand::from_walk(features)
        };
        debug_assert!(!hand.nodes.is_empty(), "a hand always has a node");
        debug_assert_eq!(hand.flowers.len(), FLOWERS, "six flowers, always");
        hand
    }

    /// §7.12's table: a depth-first walk of the call graph, and the six
    /// busiest functions.
    fn from_walk(features: &Features) -> Self {
        let functions = &features.code.functions;
        let nodes: Vec<Node> = walk(features)
            .into_iter()
            .map(|index| Node::from_function(&functions[index]))
            .collect();
        let mut hot: Vec<usize> = (0..functions.len()).collect();
        // (callers_in desc, instr_count desc, index asc) — a total order, so
        // which six are the busiest is never a tie broken by iteration.
        hot.sort_unstable_by(|&a, &b| {
            functions[b]
                .callers_in
                .cmp(&functions[a].callers_in)
                .then(functions[b].instr_count.cmp(&functions[a].instr_count))
                .then(a.cmp(&b))
        });
        let flowers = (0..FLOWERS)
            .map(|k| Node::from_function(&functions[hot[k % hot.len()]]))
            .collect();
        #[allow(clippy::cast_precision_loss)]
        let comb_population = functions.len() as f64;
        Hand {
            nodes,
            flowers,
            comb_population,
            texture: f64::from(features.code.texture.span_bytes),
            file_size: features.input.file_size.max(1),
            tier: HandTier::Walk,
        }
    }

    /// §7.12's degradation rule: the sections in file order, topped up to
    /// eleven by equal splits of the largest, and the six largest as flowers.
    fn from_sections(features: &Features) -> Self {
        let file_size = features.input.file_size.max(1);
        let regions = gesture_regions(features, file_size);
        let tier = if features.container.sections.is_empty() {
            HandTier::Slices
        } else {
            HandTier::Sections
        };
        let index = ClassIndex::new(features);
        let nodes: Vec<Node> = regions
            .iter()
            .enumerate()
            .take(MAX_WALK)
            .map(|(at, &(off, len))| section_node(features, &index, file_size, at, off, len))
            .collect();
        // The six largest, (bytes desc, file offset asc) — §7.12's "the six
        // largest sections", with the same total-order discipline the code
        // tier's ranking has.
        let mut largest: Vec<Node> = nodes.clone();
        largest.sort_unstable_by(|a, b| b.weight.cmp(&a.weight).then(a.address.cmp(&b.address)));
        let flowers = (0..FLOWERS).map(|k| largest[k % largest.len()]).collect();
        // §7.12: "Nonpareil pitch takes the class-run count in place of the
        // function count."
        #[allow(clippy::cast_precision_loss)]
        let comb_population = index.classes.len() as f64;
        Hand {
            nodes,
            flowers,
            comb_population,
            texture: f64::from(features.code.texture.span_bytes),
            file_size,
            tier,
        }
    }

    /// The node for gesture `k` of the working order — read modulo the walk's
    /// length, so a subject with fewer nodes than stages repeats its own
    /// rather than skipping a stage §7.12 fixes at nineteen.
    #[must_use]
    pub fn at(&self, k: usize) -> Node {
        self.nodes[k % self.nodes.len()]
    }

    /// The gesture nodes, in the order the walk (or the file) touched them.
    #[must_use]
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    /// The six flower loci, busiest (or largest) first.
    #[must_use]
    pub fn flowers(&self) -> &[Node] {
        &self.flowers
    }

    /// Function count | class-run count — what the nonpareil's pitch reads.
    #[must_use]
    pub fn comb_population(&self) -> f64 {
        self.comb_population
    }

    /// Which of §7.12's two halves built this.
    #[must_use]
    pub fn tier(&self) -> HandTier {
        self.tier
    }
}

/// The byte-tier gesture regions: sections in file order, topped up to
/// [`NODES`] by equal splits of the largest (§7.12).
///
/// A file with no section table at all — raw salvage — is [`RAW_SLICES`] equal
/// file-order slices, "which is the same rule with a degenerate section
/// table".
fn gesture_regions(features: &Features, file_size: u64) -> Vec<(u64, u64)> {
    let mut regions: Vec<(u64, u64)> = file_regions(features, file_size);
    if regions.len() >= NODES {
        return regions;
    }
    // Split the largest into as many equal parts as the shortfall needs, in
    // place, so the sequence stays in file order.
    let (at, &(off, len)) = regions
        .iter()
        .enumerate()
        .max_by(|(ai, a), (bi, b)| a.1.cmp(&b.1).then(bi.cmp(ai)))
        .expect("file_regions is never empty");
    let bytes = usize::try_from(len.max(1)).unwrap_or(usize::MAX);
    let parts = (NODES + 1 - regions.len()).min(bytes);
    let split: Vec<(u64, u64)> = (0..parts as u64)
        .map(|j| {
            let from = off + len * j / parts as u64;
            let to = off + len * (j + 1) / parts as u64;
            (from, to - from)
        })
        .collect();
    regions.splice(at..=at, split);
    regions
}

/// One byte-tier node, with §7.12's substitutions applied.
#[allow(clippy::cast_precision_loss)]
fn section_node(
    features: &Features,
    index: &ClassIndex,
    file_size: u64,
    at: usize,
    off: u64,
    len: u64,
) -> Node {
    let bytes = len as f64;
    let runs = index.runs_in(off, off + len);
    let mean_run = if runs == 0 {
        bytes
    } else {
        bytes / runs as f64
    };
    Node {
        blocks: mean_run,
        instrs: bytes / file_size as f64 * BYTE_MASS_UNITS,
        branches: runs as f64,
        cyclomatic: entropy_mad(features, off, off + len) / BYTE_MAD_PER_BRANCH,
        address: off,
        flip: at as u64,
        depth: runs as u64,
        weight: len,
    }
}

/// The mean absolute deviation of the entropy curve over `[from, to)`, in
/// quanta — the byte tier's stand-in for `cyclomatic` (§7.12).
///
/// Measured over the curve's own windows, which is the resolution the sidecar
/// carries; a range shorter than one window has no deviation and returns 0,
/// which reads as the softest tine.
fn entropy_mad(features: &Features, from: u64, to: u64) -> f64 {
    let curve = &features.bytes.entropy;
    let Some(first) = curve.window_index_of(from) else {
        return 0.0;
    };
    let last = curve
        .window_index_of(to.saturating_sub(1))
        .unwrap_or(first)
        .min(curve.values_q.len().saturating_sub(1));
    let values = &curve.values_q[first..=last.max(first)];
    if values.is_empty() {
        return 0.0;
    }
    #[allow(clippy::cast_precision_loss)]
    let n = values.len() as f64;
    let mean = values.iter().map(|v| f64::from(*v)).sum::<f64>() / n;
    values
        .iter()
        .map(|v| (f64::from(*v) - mean).abs())
        .sum::<f64>()
        / n
}

// ---------------------------------------------------------------------------
// Class map lookup
// ---------------------------------------------------------------------------

/// Decoded class runs with their absolute start offsets.
struct ClassIndex {
    starts: Vec<u64>,
    classes: Vec<ByteClass>,
}

impl ClassIndex {
    fn new(features: &Features) -> Self {
        let runs = features.bytes.class_map.runs().unwrap_or_default();
        let mut starts = Vec::with_capacity(runs.len() + 1);
        let mut classes = Vec::with_capacity(runs.len());
        let mut at = 0_u64;
        for run in runs {
            starts.push(at);
            classes.push(run.class);
            at += u64::from(run.len);
        }
        starts.push(at);
        ClassIndex { starts, classes }
    }

    /// The first run index that can overlap `from`.
    fn first_at(&self, from: u64) -> usize {
        self.starts
            .partition_point(|&s| s <= from)
            .saturating_sub(1)
    }

    /// The class covering the most bytes of `[from, to)` — the drop's dye.
    fn majority(&self, from: u64, to: u64) -> ByteClass {
        if self.classes.is_empty() || to <= from {
            return ByteClass::Data;
        }
        let mut tally = [0_u64; 13];
        let mut i = self.first_at(from);
        while i < self.classes.len() && self.starts[i] < to {
            let lo = self.starts[i].max(from);
            let hi = self.starts[i + 1].min(to);
            if hi > lo {
                tally[self.classes[i].index()] += hi - lo;
            }
            i += 1;
        }
        let mut best = ByteClass::Data;
        let mut best_n = 0;
        for class in ByteClass::ALL {
            let n = tally[class.index()];
            if n > best_n {
                best_n = n;
                best = class;
            }
        }
        best
    }

    /// How many runs overlap `[from, to)` — the byte tier's branchiness.
    fn runs_in(&self, from: u64, to: u64) -> usize {
        if self.classes.is_empty() || to <= from {
            return 0;
        }
        let mut i = self.first_at(from);
        let mut count = 0;
        while i < self.classes.len() && self.starts[i] < to {
            if self.starts[i + 1].min(to) > self.starts[i].max(from) {
                count += 1;
            }
            i += 1;
        }
        count
    }
}

// ---------------------------------------------------------------------------
// Placement
// ---------------------------------------------------------------------------

/// A file offset's own place on the bath, in `[0, 1)²`, with sub-cell jitter.
///
/// [`hilbert::d2xy`] is the foundation's (§7.2.6): one curve in the tree, the
/// same one the tapestry folds the file onto and cartography reads back.
fn address_position(offset: u64, file_size: u64, noise: LayerNoise, id: u64) -> (f64, f64) {
    let cells = u64::from(hilbert::side(HILBERT_ORDER));
    let total = cells * cells;
    let span = file_size.max(1);
    #[allow(clippy::cast_possible_truncation)]
    let index = ((u128::from(offset) * u128::from(total)) / u128::from(span)) as u64;
    let (cx, cy) = hilbert::d2xy(HILBERT_ORDER, index.min(total - 1));
    #[allow(clippy::cast_precision_loss)]
    let side = cells as f64;
    let (fx, fy) = (f64::from(cx), f64::from(cy));
    (
        (fx + noise.unit(id * 2)) / side,
        (fy + noise.unit(id * 2 + 1)) / side,
    )
}

/// van der Corput radical inverse — the Halton scatter (§7.12's first quality
/// rule).
#[must_use]
pub fn radical_inverse(mut index: u64, base: u64) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let inv = 1.0 / base as f64;
    let mut f = 1.0;
    let mut r = 0.0;
    while index > 0 {
        f *= inv;
        #[allow(clippy::cast_precision_loss)]
        let digit = (index % base) as f64;
        r += f * digit;
        index /= base;
    }
    r
}

/// Bath coordinates from a unit-square position, with the overscan applied.
fn to_bath(u: f64, v: f64) -> (f64, f64) {
    (0.5 + (u - 0.5) * OVERSCAN, 0.5 + (v - 0.5) * OVERSCAN)
}

/// Where the `rank`-th drop of the throw lands (§7.12's first quality rule).
///
/// > A marbler does not pour one colour in one corner. … Halton scatter over
/// > file-order rank spreads every region across the whole bath; only 30% of
/// > the territory map is mixed back, which keeps a gentle large-scale drift
/// > of colour density.
///
/// `territory` is [`TERRITORY`] on every shipped render; the rejected
/// intermediate — "the most legible sheet of the set and the worst picture"
/// (§7.2.1) — is the same function at 1.0, which is what [`Rules::TERRITORIES`]
/// renders.
fn throw_position(
    rank: u64,
    offset: u64,
    file_size: u64,
    noise: LayerNoise,
    territory: f64,
) -> (f64, f64) {
    let hx = radical_inverse(rank + 1, 2);
    let hy = radical_inverse(rank + 1, 3);
    let (tx, ty) = address_position(offset, file_size, noise, rank);
    to_bath(
        hx + (tx - hx) * territory + noise.amplitude(rank ^ 0x1234_5678, 0.010),
        hy + (ty - hy) * territory + noise.amplitude(rank ^ 0x8765_4321, 0.010),
    )
}

// ---------------------------------------------------------------------------
// The control surface
// ---------------------------------------------------------------------------

/// **The control surface**: §7.12's four named failures, as renders rather
/// than as remembered numbers (§11.8.1 rule 1).
///
/// [`Plate::render`](crate::Plate::render) is always [`Rules::SHIPPED`], so
/// nothing about the shipped picture depends on which binary is in front of it
/// (§7.2.2). Every other value here exists so a test can measure what §7.12
/// says goes wrong — and two of them ([`Rules::WEAK_RAKE`],
/// [`Rules::COARSE_COMB`]) reach parameters the plate does **not** ship, which
/// is stated at each one because §11.8.1 rule 4's tell is exactly that: a
/// control that needs a parameter the plate does not ship is measuring the
/// note's regime rather than the plate's.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rules {
    /// How far a drop is pulled toward its address's own quarter of the bath.
    /// Shipped: [`TERRITORY`].
    pub territory: f64,
    /// Shuffle the throw order. Shipped: `true`.
    pub shuffle: bool,
    /// Force every gel-git rake to this amplitude, in sheets. Shipped: `None`
    /// — the amplitude comes from the node.
    pub rake_amp: Option<f64>,
    /// Multiply the nonpareil's pitch and divide its tine softness by this.
    /// Shipped: `None`.
    pub coarse_comb: Option<f64>,
    /// Stop after this many gestures. Shipped: [`GESTURES`].
    pub gesture_budget: usize,
    /// Re-run the combing stages (gel-git, wave, şal, nonpareil) this many
    /// times, on the walk's next eleven nodes each time. Shipped: 1.
    pub combing_passes: usize,
}

impl Rules {
    /// What every shipped render uses.
    pub const SHIPPED: Rules = Rules {
        territory: TERRITORY,
        shuffle: true,
        rake_amp: None,
        coarse_comb: None,
        gesture_budget: GESTURES,
        combing_passes: 1,
    };

    /// §7.12's first named failure: **the territories map**, the intermediate
    /// §7.2.1 calls "the most legible sheet of the set and the worst picture".
    ///
    /// Reaches no unshipped parameter: `territory` is a shipped dial and this
    /// is its far end.
    pub const TERRITORIES: Rules = Rules {
        territory: 1.0,
        ..Rules::SHIPPED
    };

    /// §7.12's second named failure: **throwing in file order**, which buries
    /// the sections thrown first under 2.2 sheets of everything thrown after.
    ///
    /// Reaches no unshipped parameter: it removes a step.
    pub const FILE_ORDER: Rules = Rules {
        shuffle: false,
        ..Rules::SHIPPED
    };

    /// §7.12's third named failure: **a gel-git an order of magnitude too
    /// weak** — "round lozenges floating in a ground — confetti, not
    /// marbling".
    ///
    /// **0.05 sheets is a parameter this plate cannot reach**: the shipped
    /// amplitude is `0.15 + 0.19·soft(instrs, 260)`, so it is in
    /// `[0.15, 0.34)` on every input. This control therefore measures the
    /// prototype's regime, and the claim about the *shipped* plate is the one
    /// `the_gel_git_is_strong_at_every_amplitude_the_plate_can_reach` makes
    /// at the floor of that interval.
    pub const WEAK_RAKE: Rules = Rules {
        rake_amp: Some(0.05),
        ..Rules::SHIPPED
    };

    /// §7.12's fourth named failure: **the comb at twice the pitch and half
    /// the tine softness** — "a mechanical staircase drawn along a blob
    /// boundary".
    ///
    /// Also outside the shipped range, and named as such: the shipped pitch is
    /// `0.0135 − 0.0055·soft(population, 1500)`.
    pub const COARSE_COMB: Rules = Rules {
        coarse_comb: Some(2.0),
        ..Rules::SHIPPED
    };

    /// The bath with no gesture at all — the round drops §7.12's "fewer and
    /// the sheet is blobs" is about, at its limit.
    pub const NO_GESTURES: Rules = Rules {
        gesture_budget: 0,
        ..Rules::SHIPPED
    };
}

// ---------------------------------------------------------------------------
// Stage 1: the ground throw
// ---------------------------------------------------------------------------

/// One drop before the radii are scaled to the pigment budget.
struct Blob {
    x: f64,
    y: f64,
    /// `√(bytes in the slice)` — the radius, up to the common scale.
    weight: f64,
    color: Oklch,
    class: ByteClass,
    dye: usize,
    /// Position in file order — the identity the throw order is drawn off,
    /// and the tiebreak that makes the shuffle a total order.
    id: u64,
    /// Throw order (§7.12's second quality rule).
    key: u64,
}

/// The file regions one drop each is thrown for: the sections that have bytes,
/// or the whole file when there is no section table.
fn file_regions(features: &Features, file_size: u64) -> Vec<(u64, u64)> {
    let mut regions: Vec<(u64, u64)> = features
        .container
        .sections
        .iter()
        .filter(|section: &&Section| section.file_size > 0 && section.file_off < file_size)
        .map(|section| {
            (
                section.file_off,
                section.file_size.min(file_size - section.file_off),
            )
        })
        .collect();
    if regions.is_empty() {
        regions.push((0, file_size));
    }
    regions.sort_unstable();
    regions
}

/// Spend exactly `budget` drops over the regions — **Hamilton's
/// largest-remainder apportionment**, with a floor of one drop per region and
/// a ceiling of one drop per byte.
///
/// §12.3 calls the 2,000 a *fixed count* rather than a data cap, and this is
/// what makes that true rather than approximate: the prototype rounded each
/// region's share up independently and threw 1,996–2,017 ground drops on the
/// three subjects `PROTO-8` reports. Three things bound the answer:
///
/// * **exactly `budget`**, whenever the file has at least `budget` bytes in at
///   most `budget` regions;
/// * **at most one drop per byte**, because a drop is a slice of the file and
///   an empty slice has no class and no entropy;
/// * **at least one drop per region**, which is what keeps a 27-byte `.init`
///   on the sheet at all — until there are more regions than drops, when the
///   largest `budget` of them get one each in `(weight desc, offset asc)`
///   order. §3's schema permits 4,096 sections and the budget is 2,000, so
///   that branch is reachable from a valid sidecar and has a total order.
#[must_use]
pub fn apportion(weights: &[f64], lengths: &[u64], budget: usize) -> Vec<u64> {
    let mut counts = vec![0_u64; weights.len()];
    if weights.is_empty() || budget == 0 {
        return counts;
    }
    if weights.len() >= budget {
        // More regions than drops: one drop each to the heaviest `budget`.
        let mut order: Vec<usize> = (0..weights.len()).collect();
        order.sort_unstable_by(|&a, &b| {
            weights[b]
                .partial_cmp(&weights[a])
                .unwrap_or(core::cmp::Ordering::Equal)
                .then(a.cmp(&b))
        });
        for &region in order.iter().take(budget) {
            counts[region] = 1;
        }
        return counts;
    }

    // One drop to every region first — §7.12's floor, and what keeps a
    // 27-byte `.init` on the sheet — and apportion what is left. Reserving the
    // floor *before* the shares is what makes the total exact: rounding each
    // region's own share up to one instead (the prototype's form) spends a
    // drop the budget never allocated, which is how this port's first draft
    // threw 2,008 on `/usr/bin/bat` — measured, before the reservation moved.
    let total: f64 = weights.iter().sum::<f64>().max(f64::MIN_POSITIVE);
    #[allow(clippy::cast_precision_loss)]
    let rest = (budget - weights.len()) as f64;
    let mut spent = 0_u64;
    let mut remainders: Vec<(usize, f64)> = Vec::with_capacity(weights.len());
    for (region, weight) in weights.iter().enumerate() {
        let share = rest * weight / total;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let floor = share.floor() as u64;
        let take = (floor + 1).min(lengths[region].max(1));
        counts[region] = take;
        spent += take;
        remainders.push((region, share - share.floor()));
    }
    // Largest remainder first, ties by region index — a total order.
    remainders.sort_unstable_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(core::cmp::Ordering::Equal)
            .then(a.0.cmp(&b.0))
    });
    let budget = budget as u64;
    // Hand out what the floors left over, one pass per region at most: a
    // region with no headroom is skipped, and the loop is bounded by the
    // remainder list rather than by convergence.
    while spent < budget {
        let mut handed = false;
        for &(region, _) in &remainders {
            if spent >= budget {
                break;
            }
            if counts[region] < lengths[region].max(1) {
                counts[region] += 1;
                spent += 1;
                handed = true;
            }
        }
        if !handed {
            // Every region is at one drop per byte; the file is smaller than
            // the budget and the budget cannot be spent.
            break;
        }
    }
    counts
}

/// Stage 1 — the ground throw: one drop per slice of every file region.
fn ground_throw(
    features: &Features,
    set: &DyeSet,
    hue0: f64,
    seeds: &PlateSeeds,
    rules: Rules,
) -> Vec<Blob> {
    let file_size = features.input.file_size.max(1);
    let index = ClassIndex::new(features);
    let noise = seeds.noise(super::THROW);
    let jitter = seeds.noise(super::DYE);

    let regions = file_regions(features, file_size);
    // Nearly proportional to size, so the sheet's dominant colour is the
    // file's dominant class; the mild concavity keeps a 27-byte `.init` from
    // vanishing entirely (§7.12: `file_size^0.82`).
    #[allow(clippy::cast_precision_loss)]
    let weights: Vec<f64> = regions
        .iter()
        .map(|&(_, len)| libm::pow(len as f64, 0.82))
        .collect();
    let lengths: Vec<u64> = regions.iter().map(|&(_, len)| len).collect();
    let counts = apportion(&weights, &lengths, DROP_BUDGET);

    let mut blobs: Vec<Blob> = Vec::with_capacity(DROP_BUDGET);
    let mut id: u64 = 0;
    for (region, count) in regions.iter().zip(&counts) {
        let (off, len) = *region;
        let count = *count;
        for j in 0..count {
            let from = off + (len * j) / count;
            let to = off + (len * (j + 1)) / count;
            let bytes = (to - from).max(1);
            let class = index.majority(from, to);
            let entropy = features
                .bytes
                .entropy
                .mean_q(file_size, from, to)
                .unwrap_or(0);
            let (x, y) = throw_position(id, from + bytes / 2, file_size, noise, rules.territory);
            let e = (f64::from(entropy) / 4096.0).clamp(0.0, 1.0);
            // Entropy lifts the dye toward its brightest, most saturated form;
            // per-drop jitter keeps the mix looking hand-ground.
            let color = class_dye(set, class, hue0)
                .shift_lightness((e - 0.5) * 0.11)
                .scale_chroma(0.85 + e * 0.22)
                .rotate_hue(jitter.amplitude(id, 11.0))
                .shift_lightness(jitter.amplitude(id ^ 0x5bf0_3635, 0.075))
                .scale_chroma(1.0 + jitter.amplitude(id ^ 0x2545_f491, 0.16));
            #[allow(clippy::cast_precision_loss)]
            let weight = (bytes as f64).sqrt();
            blobs.push(Blob {
                x,
                y,
                weight,
                color,
                class,
                dye: super::dyes::class_slot(class),
                id,
                key: noise.raw(id ^ 0x9e37_79b9_7f4a_7c15),
            });
            id += 1;
        }
    }

    if rules.shuffle {
        // §7.12's second quality rule. Keyed on the drop's *identity* (§6.3),
        // with the file-order id as the tiebreak, so the order is a total
        // order and not the sort's.
        blobs.sort_unstable_by(|a, b| a.key.cmp(&b.key).then(a.id.cmp(&b.id)));
    }
    blobs
}

/// The radii the throw's blobs get: `√(bytes)`, scaled so the total pigment
/// area is [`COVER`] sheets, clamped to the §7.2.3 gauge.
fn radius_scale(blobs: &[Blob]) -> f64 {
    let area_target = COVER * OVERSCAN * OVERSCAN;
    let sum_w2: f64 = blobs
        .iter()
        .map(|blob| blob.weight * blob.weight)
        .sum::<f64>()
        .max(1.0);
    (area_target / (core::f64::consts::PI * sum_w2)).sqrt()
}

// ---------------------------------------------------------------------------
// The call-graph walk
// ---------------------------------------------------------------------------

/// Depth-first from the entry function, heaviest edge first, capped at
/// [`MAX_WALK`] nodes and topped up from the largest unvisited functions
/// (§7.12).
///
/// Returns indices into `features.code.functions`, in the order the walk
/// touched them — which is the order the working order consumes them in.
#[must_use]
pub fn walk(features: &Features) -> Vec<usize> {
    let functions = &features.code.functions;
    if functions.is_empty() {
        return Vec::new();
    }
    let mut children: Vec<Vec<(u32, u32)>> = vec![Vec::new(); functions.len()];
    for edge in &features.code.call_edges {
        if let CallTarget::Function(to) = edge.to {
            if let Some(slot) = children.get_mut(edge.from as usize) {
                if (to as usize) < functions.len() && to != edge.from {
                    slot.push((edge.count, to));
                }
            }
        }
    }
    for slot in &mut children {
        // Heaviest call first: the walk follows the program's hot path.
        slot.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    }

    let entry = features.input.entry_va;
    let root = functions
        .iter()
        .position(|f| entry != 0 && f.entry_va == entry)
        .or_else(|| {
            functions
                .iter()
                .enumerate()
                .filter(|(_, f)| f.callers_in == 0)
                .max_by_key(|(i, f)| (f.instr_count, core::cmp::Reverse(*i)))
                .map(|(i, _)| i)
        })
        .unwrap_or(0);

    let mut seen = vec![false; functions.len()];
    let mut order = Vec::with_capacity(MAX_WALK);
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if seen[node] {
            continue;
        }
        seen[node] = true;
        order.push(node);
        if order.len() >= MAX_WALK {
            break;
        }
        for &(_, to) in children[node].iter().rev() {
            if !seen[to as usize] {
                stack.push(to as usize);
            }
        }
    }
    // A shallow or disconnected graph still owes the recipe its gestures: fill
    // from the largest unvisited functions, by (instr_count desc, index asc).
    if order.len() < MAX_WALK {
        let mut rest: Vec<usize> = (0..functions.len()).filter(|&i| !seen[i]).collect();
        rest.sort_unstable_by(|&a, &b| {
            functions[b]
                .instr_count
                .cmp(&functions[a].instr_count)
                .then(a.cmp(&b))
        });
        for i in rest {
            order.push(i);
            if order.len() >= MAX_WALK {
                break;
            }
        }
    }
    order
}

/// `x / (x + k)` — a bounded, saturating normaliser for unbounded counts.
#[must_use]
pub fn soft(x: f64, k: f64) -> f64 {
    x / (x + k)
}

/// Where along the drag-normal axis a node's address sits.
fn axis_position(node: Node, angle: f64) -> f64 {
    let (nx, ny) = (-libm::sin(angle), libm::cos(angle));
    let base = 0.5 * nx + 0.5 * ny;
    #[allow(clippy::cast_precision_loss)]
    let frac = ((node.address >> 4) % 1024) as f64 / 1024.0;
    base + (frac - 0.5) * 1.30
}

/// The amplitude one gel-git rake is pulled at, in sheets.
///
/// **`[0.15, 0.34)` on every input, by construction** — `soft` is in `[0, 1)`
/// — which is §7.12's third quality rule as arithmetic rather than as a note.
/// One spelling, read by the rake and by [`crate::plates::marbling::Census`]
/// alike, so the census cannot quote a number the picture does not use.
#[must_use]
pub fn gel_git_amplitude(node: Node, rules: Rules) -> f64 {
    rules
        .rake_amp
        .unwrap_or_else(|| 0.15 + 0.19 * soft(node.instrs, 260.0))
}

/// The gel-git rake for one node (§7.12 stage 2).
///
/// Pitch from `basic_blocks`, amplitude from `instr_count` — **0.15 to 0.34
/// sheets, by construction** — and tine sharpness from `cyclomatic`, "a
/// branchy function pulls a harder-edged tine".
fn gel_git(node: Node, k: usize, base: f64, rules: Rules) -> Gesture {
    let step = 0.085 + 0.115 * soft(node.blocks, 40.0);
    let amp = gel_git_amplitude(node, rules);
    let lam = step * (0.11 + 0.24 * (1.0 - soft(node.cyclomatic, 12.0)));
    let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
    #[allow(clippy::cast_precision_loss)]
    let phase = 0.25 * step * (k as f64);
    Gesture::shear(
        base,
        Profile::Comb {
            s0: axis_position(node, base) + phase,
            step,
            amp: amp * sign,
            lam,
        },
    )
}

/// The transverse wave across the gel-git (§7.12 stage 3).
fn transverse_wave(node: Node, base: f64) -> Gesture {
    let period = 0.22 + 0.45 * soft(node.instrs, 400.0);
    #[allow(clippy::cast_precision_loss)]
    let phase = TAU * (((node.address >> 6) % 256) as f64) / 256.0;
    Gesture::shear(
        base + TAU / 4.0,
        Profile::Wave {
            amp: 0.020 + 0.055 * soft(node.branches, 60.0),
            k: TAU / period,
            phase,
        },
    )
}

/// One şal stylus stroke, at a spoke of the 30° rosette (§7.12 stage 4).
fn sal_stroke(node: Node, base: f64) -> Gesture {
    #[allow(clippy::cast_precision_loss)]
    let spoke = ((node.address >> 5) % 6) as f64;
    let angle = base + spoke * (TAU / 12.0);
    let amp =
        (0.022 + 0.052 * soft(node.instrs, 200.0)) * if node.flip % 2 == 0 { 1.0 } else { -1.0 };
    let lam = 0.008 + 0.060 * (1.0 - soft(node.cyclomatic, 8.0));
    Gesture::shear(
        angle,
        Profile::Tine {
            s0: axis_position(node, angle),
            amp,
            lam,
        },
    )
}

/// The nonpareil's pitch, amplitude and tine softness (§7.12 stage 5).
///
/// §7.12's fourth quality rule is arithmetic here: the pitch is finer than a
/// drop radius (~0.013 against ~0.028) and `λ = 0.78 · pitch`, "so the wave is
/// an S and not a V".
#[must_use]
pub fn nonpareil(hand: &Hand, rules: Rules) -> (f64, f64, f64) {
    let coarse = rules.coarse_comb.unwrap_or(1.0);
    let step = (0.0135 - 0.0055 * soft(hand.comb_population, 1500.0)) * coarse;
    let amp = step * (0.26 + 0.30 * soft(hand.texture, 4096.0));
    let lam = step * COMB_SOFTNESS / coarse;
    (step, amp, lam)
}

/// §7.12's `λ = 0.78 · pitch`: soft enough that the comb's wave is an S and
/// not a V.
pub const COMB_SOFTNESS: f64 = 0.78;

// ---------------------------------------------------------------------------
// Assembly
// ---------------------------------------------------------------------------

/// The nineteen gestures and the flowers, in §7.12's working order.
///
/// `out` already carries the ground throw; everything here is appended to it,
/// which is what makes the flowers land on a combed sheet.
#[allow(clippy::too_many_lines)]
fn working_order(
    hand: &Hand,
    params: SketchParams,
    set: &DyeSet,
    seeds: &PlateSeeds,
    rules: Rules,
    out: &mut Vec<Event>,
    palette: &mut Vec<Pigment>,
) {
    let noise = seeds.noise(super::GESTURE);
    // §6.4 lane 3: the base axis, the one thing the sketch decides here.
    let base = TAU * params.rotation_turns();
    let mut spent = 0_usize;
    let push = |out: &mut Vec<Event>, spent: &mut usize, gesture: Gesture| {
        if *spent < rules.gesture_budget {
            out.push(Event::Move(gesture));
            *spent += 1;
        }
    };

    // --- 2-5. the combing, once per pass -----------------------------------
    for pass in 0..rules.combing_passes.max(1) {
        let first = pass * NODES;

        // gel-git: broad rakes, back and forth along one axis. A real rake is
        // wider than the bath, so every pass crosses the whole sheet; a finite
        // tine list would comb one band and leave the rest untouched.
        for k in 0..GEL_GIT {
            push(out, &mut spent, gel_git(hand.at(first + k), k, base, rules));
        }
        // one transverse wave: breaks the straightness of the gel-git.
        push(
            out,
            &mut spent,
            transverse_wave(hand.at(first + GEL_GIT), base),
        );
        // şal: free stylus strokes, angles quantised to a 30° rosette.
        for k in 0..STROKES {
            push(
                out,
                &mut spent,
                sal_stroke(hand.at(first + GEL_GIT + 1 + k), base),
            );
        }
        // nonpareil: the fine comb across the gel-git, and its half-pitch mate.
        let (step, amp, lam) = nonpareil(hand, rules);
        let cross = base + TAU / 4.0;
        push(
            out,
            &mut spent,
            Gesture::shear(
                cross,
                Profile::Comb {
                    s0: 0.0,
                    step,
                    amp,
                    lam,
                },
            ),
        );
        push(
            out,
            &mut spent,
            Gesture::shear(
                cross,
                Profile::Comb {
                    s0: step * 0.5,
                    step,
                    amp: -amp,
                    lam,
                },
            ),
        );
    }

    // --- 6. çiçekli: flowers floated on the finished ground ----------------
    let bouquet = seeds.noise(super::BOUQUET);
    let file_size = hand.file_size;
    let mut centers: Vec<(f64, f64, f64)> = Vec::with_capacity(FLOWERS);
    for (k, node) in hand.flowers.iter().enumerate() {
        #[allow(clippy::cast_possible_truncation)]
        let slot = 0x51_0000 + k as u64;
        let (u, v) = address_position(node.address % file_size, file_size, bouquet, slot);
        let (cx, cy) = to_bath(u, v);
        let scale = 0.017 + 0.020 * soft(node.instrs, 240.0);
        centers.push((cx, cy, scale));
        // A flower alternates two dyes and finishes with an eye; which dye the
        // eye is rotates, so a sheet's flowers are not six copies of one
        // bullseye.
        const RING: [usize; 2] = [1, 5];
        const EYE: [usize; 3] = [2, 3, 0];
        for petal in 0..PETALS {
            let dye = if petal + 1 == PETALS {
                EYE[k % EYE.len()]
            } else {
                RING[petal % RING.len()]
            };
            #[allow(clippy::cast_possible_truncation)]
            let id = (k as u64) * 64 + petal as u64;
            #[allow(clippy::cast_precision_loss)]
            let taper = 1.0 - 0.55 * (petal as f64) / (PETALS as f64);
            let radius = scale * taper;
            let colour = set.dyes[dye]
                .rotate_hue(bouquet.amplitude(id ^ 0x77, 7.0))
                .shift_lightness(bouquet.amplitude(id ^ 0x1f, 0.03));
            out.push(Event::Throw(Drop::new(
                cx + bouquet.amplitude(id, 0.009),
                cy + bouquet.amplitude(id ^ 0xa5a5, 0.009),
                radius,
            )));
            palette.push(Pigment {
                rgb: colour.to_srgb8(),
                dye,
                class: None,
            });
        }
    }

    // --- 7. bülbül yuvası: a swirl in each flower --------------------------
    //
    // A stylus pulled straight through a bullseye makes a valentine, which is
    // not what anyone means by a marbled sheet. A rotation whose angle falls
    // off with radius makes the nightingale's nest instead: the rings shear
    // into a spiral and the flower reads as a peacock eye.
    for (k, &(cx, cy, scale)) in centers.iter().enumerate() {
        let node = hand.flowers[k];
        let amp =
            (0.45 + 0.95 * soft(node.instrs, 300.0)) * if node.depth % 2 == 0 { 1.0 } else { -1.0 };
        let reach = scale * (1.5 + 1.6 * soft(node.cyclomatic, 10.0));
        push(
            out,
            &mut spent,
            Gesture::Vortex {
                cx,
                cy,
                amp,
                sigma2: reach * reach,
            },
        );
    }

    // --- 8. the marbler's signature: one long stylus stroke ----------------
    let node = hand.at(GEL_GIT + 1 + STROKES);
    let angle = base + TAU / 6.0 + noise.amplitude(0x9e00, 0.35);
    push(
        out,
        &mut spent,
        Gesture::shear(
            angle,
            Profile::Tine {
                s0: axis_position(node, angle),
                amp: 0.045,
                lam: 0.055,
            },
        ),
    );
}

/// How many file regions the ground throw is apportioned over — the sections
/// with bytes, or 1 for a file with no section table.
#[must_use]
pub fn region_count(features: &Features) -> usize {
    file_regions(features, features.input.file_size.max(1)).len()
}

/// The whole file's mean entropy, from the curve the sidecar already carries —
/// what chooses the dye box (§7.12).
#[must_use]
pub fn mean_entropy(features: &Features) -> u16 {
    features
        .bytes
        .entropy
        .mean_q(features.input.file_size, 0, features.input.file_size)
        .unwrap_or(0)
}

/// Total bytes per byte class, from the per-section tallies the sidecar
/// already carries — what chooses the hue everything converges on.
#[must_use]
pub fn class_bytes(features: &Features) -> [u64; 13] {
    let mut total = [0_u64; 13];
    for section in &features.container.sections {
        for (slot, count) in total.iter_mut().zip(section.class_tally.iter()) {
            *slot = slot.saturating_add(*count);
        }
    }
    total
}

/// Build the bath for one subject: **the plate, without a pixel**.
///
/// `marbled` false is [`Plate::ground`](crate::Plate::ground) — the same size,
/// the same dye box, and nothing thrown on it. One builder for both, so the
/// control cannot drift from the thing it controls (§11.11.5).
#[must_use]
pub fn compose(features: &Features, seeds: &PlateSeeds, rules: Rules, marbled: bool) -> Bath {
    let set = dye_set_for(mean_entropy(features));
    let bath_rgb = set.bath.to_srgb8();
    if !marbled {
        return Bath::new(Vec::new(), Vec::new(), bath_rgb);
    }

    let params = SketchParams::from_features(features);
    let hue0 = dominant_hue(set, &class_bytes(features));
    let blobs = ground_throw(features, set, hue0, seeds, rules);
    let scale = radius_scale(&blobs);

    let mut events: Vec<Event> = Vec::with_capacity(blobs.len() + FLOWERS * PETALS + GESTURES);
    let mut palette: Vec<Pigment> = Vec::with_capacity(blobs.len() + FLOWERS * PETALS);
    for blob in &blobs {
        events.push(Event::Throw(Drop::new(
            blob.x,
            blob.y,
            (blob.weight * scale).clamp(R_MIN, R_MAX),
        )));
        palette.push(Pigment {
            rgb: blob.color.to_srgb8(),
            dye: blob.dye,
            class: Some(blob.class),
        });
    }

    let hand = Hand::of(features);
    working_order(&hand, params, set, seeds, rules, &mut events, &mut palette);
    Bath::new(events, palette, bath_rgb)
}
