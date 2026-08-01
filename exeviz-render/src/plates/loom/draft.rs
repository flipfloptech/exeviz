//! The weaving draft: threading, treadling, tie-up and sett (§7.9).
//!
//! > A weaving draft is four things, and given all four the cloth is
//! > determined: **threading** (which shaft each warp end is heddled on),
//! > **treadling** (which treadle is pressed for each pick), **tie-up** (which
//! > shafts each treadle lifts) and **sett** (how fine the yarn is and how
//! > close it is set). Warp end `i` is on top at pick `j` exactly when
//! > `tieup[threading[i]][treadling[j]]`.
//!
//! That binding is [`Draft::over`], and everything else in this file is
//! §7.9's draft-element table, one row at a time:
//!
//! | draft element | `Features` source | here |
//! |---|---|---|
//! | sett (210–330 ends) | class-map grist: mean run length, log-scaled | [`sett_for`] |
//! | block width | mean decoded instruction length (`len_hist`) | [`zone_width`] |
//! | threading block | byte class × entropy band, in file order, quantile-ranked | [`quantile_levels`], `CLASS_RANK` |
//! | motif span (warp) | class runs crossed per end | [`walk_motif`] |
//! | warp colour | owning section's permissions, tinted by entropy | `warp_colour` |
//! | warp thickness | class-run density under that end | `build` |
//! | treadling order | depth-first walk of `call_edges` from `entry_va` | [`call_order`] |
//! | treadling block | the group's most over-represented opcode class | [`TreadleRule`] |
//! | picks per block | Σ `instr_count` of the group's functions | `build_picks` |
//! | pick thickness | mean `instr_count` | `build_picks` |
//! | motif span (weft) | mean `cyclomatic` | `build_picks` + [`walk_motif`] |
//! | pattern dye | depth below the entry point, banded 60/28/12 | [`weighted_bands`] |
//! | shaft count (4/6/8) | opcode classes carrying ≥ 2.5% of the total | [`tieup_for`] |
//! | twill direction | branch + jump fraction | [`tieup_for`] |
//! | dye lot | sketch lane 0 | [`super::dye::lot_for`] |
//! | weaving faults | one misthreaded heddle per analysis warning | `build` |
//!
//! # Three numbers are normative, and each one wrong destroys the figure
//!
//! §7.9 states them and this module holds them, with [`Rules`] carrying the
//! wrong answers as *rendered controls* rather than as prose (§11.8.1 rule 1):
//!
//! * **`rise = shafts / 2`** ([`RiseRule::Balanced`]). A rise of 3 on 8 shafts
//!   splits every threading pair across the lifted/dropped boundary and the
//!   cloth becomes an even tweed with no figure at all.
//! * **advance = ±1, coprime with the shaft count** ([`AdvanceRule::Twill`]).
//!   An advance of 3 on 6 shafts makes treadles `t` and `t+2` lift
//!   identically, so two thirds of the loom does nothing; and only ±1 moves
//!   the binding by the same amount for a warp step as for a weft step, which
//!   is the condition for a diagonal.
//! * **Block sequences step toward their data targets one shaft at a time**
//!   ([`step_toward`]). Quantile levels jump — 0, then 5, then 2 — and blocks
//!   that jump cross as a grid of rectangles, which is tartan. Staircases, and
//!   staircases that turn, are diamonds.
//!
//! Two rows of the table are load-bearing beyond their row, and both are
//! recorded as fixes to a first version that failed:
//!
//! * **The treadling block is a log-ratio, not an argmax** ([`TreadleRule`]).
//!   Roughly half of all x86 is `mov`, so the most *common* opcode class in
//!   any group is almost always `mov` and carries no information; what
//!   distinguishes a group is what it has more of than the binary's own
//!   baseline, `log2(observed/expected)·√observed`.
//! * **Entropy is quantile-ranked, not thresholded** ([`EntropyRule`]), because
//!   fixed thresholds put a whole binary in one band whenever its distribution
//!   sits inside one.
//!
//! And one warning, which is a trap rather than a rule: **repairing short runs
//! by merging them into longer neighbours is a fixpoint** — each merge makes
//! the neighbour longer and the next merge easier — and it collapsed the
//! entire warp to one block. *Quantize the decision* ([`zone_means`]), *never
//! repair the result* ([`repair_short_runs`], which exists only as the
//! control).

use exeviz_core::features::{ByteClass, CallTarget, Features, OpClass, Section};

use crate::field::light::Rgb;
use crate::seed::LayerNoise;

use super::dye::DyeLot;

/// Threads per axis, low end (§7.9's sett row, §12.3's range).
///
/// Below roughly this the image stops reading as cloth and starts reading as
/// a chart. This is the plate's own legibility **floor** under §7.2.3 tier 1,
/// not a §12.3 cap: nothing is discarded when it binds.
pub const MIN_ENDS: usize = 210;

/// Threads per axis, high end — **§12.3's `330 ends` cap**.
///
/// Above roughly this a 2048² canvas can no longer show a thread's shading and
/// the cloth turns into noise. Unlike [`MIN_ENDS`] this one *is* a cap: a
/// finer grist would have set more ends and the plate refuses, so a render
/// where it binds reports `loom_ends` (§7.4.4).
pub const MAX_ENDS: usize = 330;

/// Weft picks, all kinds — **§12.3's `510 picks` cap**.
///
/// Counted over every entry of [`Draft::weft`]: heading, tabby and pattern
/// alike, because what the cap bounds is the number of yarns the shader has to
/// resolve down the cloth. §7.9's bandwidth line quotes the *pattern* half of
/// it ("210 pattern picks over 4,265 functions is ~20 functions per pick"),
/// which at one tabby per pattern pick plus two headings is what this number
/// leaves room for.
pub const MAX_PICKS: usize = 510;

/// Warp ends given over to the woven border at each edge, as a fraction of the
/// width — **authored** (§7.9's Authored list).
///
/// The border is what makes the image read as a made object with an edge
/// rather than as a texture swatch cropped out of something bigger.
pub const BORDER_FRACTION: f64 = 0.045;

/// Ends of accent pinstripe just inside the border.
const PINSTRIPE: usize = 2;

/// Forward pattern picks the cloth wants at its coarsest — **the sparse rule's
/// floor** (§7.9: "sett and pick counts are set by the cloth, not by the
/// function count").
///
/// A four-function fixture weaves the same cloth as a four-thousand-function
/// one; what changes is how many functions share a pick. Without this the
/// prototype gave a 4-function binary twenty picks over the whole height and a
/// weft eleven pixels thick, which is not a sparse picture but a broken one.
pub const MIN_HALF_PICKS: usize = 60;

/// …and how many more the densest binary asks for, before §12.3's ceiling.
///
/// The total is log-scaled in the binary's own instruction count, exactly as
/// the sett is log-scaled in its class-map grist: more code, a finer cloth.
/// `MIN + SPAN` is **120**, which is past what [`MAX_PICKS`] permits (116), so
/// the ceiling is a cap that a large enough subject really reaches — measured,
/// `/usr/bin/bat` at 583,485 instructions does and `/usr/bin/ls` at 28,836
/// does not.
pub const PICK_SPAN: usize = 60;

/// The instruction count at which the pick target leaves its floor, as a
/// log2 — 2¹⁰ = 1,024 instructions.
const PICK_FLOOR_LOG2: f64 = 10.0;

/// …and how many doublings it takes to reach the ceiling: 2¹⁹ = 524,288.
const PICK_SPAN_LOG2: f64 = 9.0;

/// **The ground's gauge** (§11.11.5, §7.2.3).
///
/// §7.2.3's table names this plate's subject-gauged families as "sett and pick
/// pitch (by class-run grist)", so the ground — "everything the binary decides
/// suppressed" — may not keep them. It takes each at the **midpoint of its own
/// range** instead: one rule, four places, and it is the gauge with the data
/// taken out.
///
/// Ends: the midpoint of `MIN_ENDS..MAX_ENDS`.
pub const GROUND_ENDS: usize = (MIN_ENDS + MAX_ENDS) / 2;

/// Forward pattern picks: the midpoint of `MIN_HALF_PICKS..+PICK_SPAN`.
pub const GROUND_HALF_PICKS: usize = MIN_HALF_PICKS + PICK_SPAN / 2;

/// Class runs crossed per end: the midpoint of the `0..48` the width term
/// clamps to.
const GROUND_CROSSED: u32 = 24;

/// Pick thickness: the midpoint of the `1.10..1.55` a pattern pick can reach.
const GROUND_THICKNESS: f64 = 1.325;

/// Semantic rank 0..7 for each byte class — the order the threading blocks
/// progress in, so the draft has a legible direction rather than an arbitrary
/// enum order. Padding and zeros at one end, dense code and ciphertext at the
/// other.
const CLASS_RANK: [u8; 13] = [
    2, // Header
    6, // Code
    5, // CodeUnclaimed
    4, // ImportStub
    3, // Relocation
    2, // SymbolTable
    4, // AsciiString
    4, // Utf16String
    7, // HighEntropy
    0, // ZeroRun
    1, // PadRun
    3, // Data
    7, // Overlay
];

/// Semantic rank 0..7 for each opcode class: data movement low, control flow
/// high. The treadling walks this, so a leaf that only shuffles registers and
/// a dispatcher full of indirect calls press different treadles.
const OPCLASS_RANK: [u8; 16] = [
    3, // Arith
    4, // Logic
    5, // Shift
    6, // MulDiv
    1, // Mov
    2, // Stack
    6, // CondBranch
    5, // Jump
    7, // Call
    2, // Ret
    6, // SimdInt
    7, // SimdFp
    7, // Crypto
    0, // System
    0, // Nop
    3, // Other
];

/// The fraction of the binary's opcode total a class must carry to earn a
/// shaft (§7.9's `shaft count` row: "≥ 2.5% of the total").
const SHAFT_SHARE: u64 = 40;

/// Branch + jump fraction above which the twill leans the other way (§7.9's
/// `twill direction` row).
const S_TWILL_ABOVE: f64 = 0.115;

/// τ, for phase arithmetic.
const TAU: f64 = core::f64::consts::TAU;

// ---------------------------------------------------------------------------
// Rules — the shipped derivation, and the wrong answers as live controls
// ---------------------------------------------------------------------------

/// How the rise is chosen. [`RiseRule::Balanced`] ships; the other is §7.9's
/// first named failure, kept renderable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiseRule {
    /// **`rise = shafts / 2`** — normative (§7.9).
    Balanced,
    /// A fixed rise, clamped into `1..shafts`. `Fixed(3)` on 8 shafts is the
    /// "even tweed with no figure at all" §7.9 records.
    Fixed(u8),
}

/// How the shaft advance per treadle is chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdvanceRule {
    /// **±1, by the branch + jump fraction** — normative (§7.9). `+1` is a
    /// Z-twill, `shafts − 1` (≡ −1) an S-twill.
    Twill,
    /// A fixed advance. `Fixed(3)` on 6 shafts is §7.9's "two thirds of the
    /// loom does nothing".
    Fixed(u8),
}

/// How a treadled group picks its block (§7.9's `treadling block` row).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreadleRule {
    /// **The most over-represented class**, `log2(observed/expected)·√observed`
    /// against the binary's own opcode baseline — normative (§7.9).
    LogRatio,
    /// The *most common* class. The first version of this plate treadled
    /// `1,2,1,2` for the entire cloth, because roughly half of all x86 is
    /// `mov`.
    Argmax,
}

/// How the entropy curve becomes a threading band (§7.9's `threading block`
/// row).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntropyRule {
    /// **Quantile-ranked** against the binary's own distribution — normative
    /// (§7.9).
    Quantile,
    /// Fixed thresholds over the 0..1 range, which put a whole binary in one
    /// band whenever its distribution sits inside one.
    Threshold,
}

/// The structural rules of the draft, with the shipped answers in
/// [`Rules::SHIPPED`] and §7.9's four named failures reachable as controls.
///
/// This is the sweep surface (§11.8.1 rule 5) and the control surface
/// (rule 1): "revert the mechanism the test defends, watch the test fail, and
/// record the failing numbers where the next reader will see them". Every
/// field defaults to the normative answer, so a control is one field changed
/// and nothing else — which is also what makes the comparison a *compensated*
/// one (rule 6): the two drafts differ by the named mechanism alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rules {
    /// Warp float length.
    pub rise: RiseRule,
    /// Twill angle.
    pub advance: AdvanceRule,
    /// Walk block sequences one shaft at a time (`false` is the tartan
    /// control).
    pub step_blocks: bool,
    /// Merge threading runs shorter than this into their longer neighbour —
    /// **the fixpoint**, and `None` is what ships.
    pub repair_short_runs: Option<usize>,
    /// How a group picks its treadle.
    pub treadle: TreadleRule,
    /// How entropy becomes a band.
    pub entropy: EntropyRule,
}

impl Rules {
    /// What ships (§7.9).
    pub const SHIPPED: Rules = Rules {
        rise: RiseRule::Balanced,
        advance: AdvanceRule::Twill,
        step_blocks: true,
        repair_short_runs: None,
        treadle: TreadleRule::LogRatio,
        entropy: EntropyRule::Quantile,
    };

    /// §7.9's first named failure: an unbalanced rise, "an even tweed with no
    /// figure at all".
    pub const UNBALANCED_RISE: Rules = Rules {
        rise: RiseRule::Fixed(3),
        ..Rules::SHIPPED
    };

    /// §7.9's second: an advance sharing a factor with the shaft count, "two
    /// thirds of the loom does nothing".
    pub const SHARED_FACTOR_ADVANCE: Rules = Rules {
        advance: AdvanceRule::Fixed(3),
        ..Rules::SHIPPED
    };

    /// §7.9's third: blocks that jump, "which is tartan".
    pub const JUMPING_BLOCKS: Rules = Rules {
        step_blocks: false,
        ..Rules::SHIPPED
    };

    /// The trap: repairing short runs instead of quantizing the decision,
    /// "and it collapsed the entire warp to one block".
    pub const MERGED_RUNS: Rules = Rules {
        repair_short_runs: Some(6),
        ..Rules::SHIPPED
    };

    /// The first version's treadling: `1,2,1,2` for the entire cloth.
    pub const ARGMAX_TREADLING: Rules = Rules {
        treadle: TreadleRule::Argmax,
        ..Rules::SHIPPED
    };

    /// The first version's threading band: a whole binary in one band.
    pub const THRESHOLD_ENTROPY: Rules = Rules {
        entropy: EntropyRule::Threshold,
        ..Rules::SHIPPED
    };
}

impl Default for Rules {
    fn default() -> Self {
        Rules::SHIPPED
    }
}

/// Whether a draft carries its figure or only the cloth it is woven on
/// (§11.11.5).
///
/// One enum threaded through [`build`] rather than two builders, because two
/// builders is how a control drifts from the thing it controls: the ground is
/// *this* draft with the draft suppressed, and the compiler will not let it be
/// anything else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cloth {
    /// The plate.
    Figured,
    /// §11.11.5's blank-ground control: the same loom, dressed with the same
    /// yarn at the same sett and the same pitch, woven **plain in the undyed
    /// ground yarn**. See [`Plate::ground`](crate::Plate::ground) on [`super::Loom`] for what that
    /// keeps and why.
    Ground,
}

// ---------------------------------------------------------------------------
// The four things a draft is
// ---------------------------------------------------------------------------

/// One warp thread — a vertical yarn under tension.
#[derive(Clone, Debug)]
pub struct Warp {
    /// Centre x in pixels.
    pub center: f64,
    /// Half-width in pixels.
    pub half: f64,
    /// Shaft this thread is heddled on.
    pub shaft: u8,
    /// Yarn colour, linear light.
    pub color: Rgb,
    /// Sideways wander amplitude in pixels.
    pub drift: f64,
    /// Phase of the wander.
    pub drift_phase: f64,
    /// Spatial frequency of the wander, cycles per pixel.
    pub drift_freq: f64,
    /// Thick-and-thin (slub) amplitude, as a fraction of `half`.
    pub slub: f64,
    /// Phase of the slub.
    pub slub_phase: f64,
    /// Frequency of the slub, cycles per pixel.
    pub slub_freq: f64,
    /// Ply-twist period in pixels.
    pub twist: f64,
    /// Ply-twist phase.
    pub twist_phase: f64,
    /// Per-thread lightness multiplier — dye-lot variation between skeins.
    pub tone: f64,
    /// How glossy the fibre is: linen and silk high, carded wool low.
    pub sheen: f64,
    /// True for the doubled threads at the two edges.
    pub selvedge: bool,
}

/// What a pick is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickKind {
    /// A plain-weave binder pick. The phase alternates the odd and even
    /// shafts, which is what holds the pattern floats down.
    Tabby(bool),
    /// A pattern pick on `treadle`.
    Pattern(u8),
}

/// One weft pick — the shuttle crossing once.
#[derive(Clone, Debug)]
pub struct Weft {
    /// Centre y in pixels.
    pub center: f64,
    /// Half-height in pixels.
    pub half: f64,
    /// Tabby or pattern.
    pub kind: PickKind,
    /// Yarn colour, linear light.
    pub color: Rgb,
    /// Vertical wander amplitude in pixels.
    pub drift: f64,
    /// Phase of the wander.
    pub drift_phase: f64,
    /// Frequency of the wander, cycles per pixel.
    pub drift_freq: f64,
    /// Slub amplitude as a fraction of `half`.
    pub slub: f64,
    /// Phase of the slub.
    pub slub_phase: f64,
    /// Frequency of the slub.
    pub slub_freq: f64,
    /// Ply-twist period in pixels.
    pub twist: f64,
    /// Ply-twist phase.
    pub twist_phase: f64,
    /// Per-pick lightness multiplier.
    pub tone: f64,
    /// Fibre gloss.
    pub sheen: f64,
}

/// The tie-up: which shafts each treadle lifts.
///
/// Generated rather than stored, from the twill family
/// `lift(s, t) = ((s + advance·t) mod shafts) < rise`. That one expression
/// covers plain weave, every regular and broken twill and the satins — which
/// is the range of binding structures a treadle loom has — and it is a
/// **block** tie-up in §7.9's sense whenever `rise = shafts/2`: each treadle
/// lifts a contiguous run of half the shafts, so with pair threading a whole
/// block of warp lifts together and the pattern weft floats across it as one
/// mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tieup {
    /// Number of shafts: 4, 6 or 8.
    pub shafts: u8,
    /// How many shafts a treadle lifts — the warp float length.
    pub rise: u8,
    /// Shaft advance per treadle — the twill angle.
    pub advance: u8,
}

impl Tieup {
    /// Is warp on shaft `shaft` lifted by `treadle`?
    #[must_use]
    pub fn lift(self, shaft: u8, treadle: u8) -> bool {
        let shafts = u32::from(self.shafts.max(1));
        let value = (u32::from(shaft) + u32::from(self.advance) * u32::from(treadle)) % shafts;
        value < u32::from(self.rise)
    }

    /// Is the advance coprime with the shaft count? §7.9 requires it: a shared
    /// factor makes distinct treadles lift identically.
    #[must_use]
    pub fn advance_is_coprime(self) -> bool {
        gcd(self.shafts.max(1), self.advance) == 1
    }

    /// How many treadles lift **distinctly**.
    ///
    /// `shafts` when the advance is coprime, and `shafts / gcd` when it is
    /// not — which is the arithmetic behind §7.9's "two thirds of the loom
    /// does nothing" at advance 3 on 6 shafts.
    #[must_use]
    pub fn distinct_treadles(self) -> usize {
        let shafts = self.shafts.max(1);
        let mut seen: Vec<Vec<bool>> = Vec::new();
        for treadle in 0..shafts {
            let column: Vec<bool> = (0..shafts).map(|shaft| self.lift(shaft, treadle)).collect();
            if !seen.contains(&column) {
                seen.push(column);
            }
        }
        seen.len()
    }

    /// The weave-structure name, for the census.
    #[must_use]
    pub fn name(self) -> String {
        let (s, r, a) = (self.shafts, self.rise, self.advance);
        if s == 2 || (r == 1 && s - r == 1) {
            return "plain weave".to_owned();
        }
        let gcd = gcd(s, a);
        if a >= 2 && gcd == 1 && (r == 1 || r == s - 1) {
            format!("{s}-end satin, counter {a}")
        } else if gcd == 1 {
            format!("{r}/{} twill on {s}", s - r)
        } else {
            format!("{r}/{} broken twill on {s}", s - r)
        }
    }
}

fn gcd(a: u8, b: u8) -> u8 {
    let (mut x, mut y) = (a, b);
    while y != 0 {
        let t = y;
        y = x % y;
        x = t;
    }
    x
}

/// Which §12.3 caps bound while the draft was built.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Bound {
    /// The 330-end sett ceiling bound: a finer grist would have set more ends.
    pub ends: bool,
    /// The 510-pick ceiling bound: pattern picks were dropped from each half.
    pub picks: bool,
}

/// Everything the shader needs, plus what the census reports.
#[derive(Debug)]
pub struct Draft {
    /// Warp threads, left to right.
    pub warp: Vec<Warp>,
    /// Weft picks, top to bottom.
    pub weft: Vec<Weft>,
    /// The binding.
    pub tieup: Tieup,
    /// Colour of the shadow between threads, linear light.
    pub interstice: Rgb,
    /// Name of the dye lot.
    pub lot_name: &'static str,
    /// Threading block width in ends (§7.9's `block width` row).
    pub zone: usize,
    /// The warp's per-zone threading **block**, before [`walk_motif`] turns it
    /// into a shaft. Kept because it is what §7.9's stepping rule is *about*:
    /// the threading itself carries the motif's offsets on top, so a jump
    /// measured there is a jump in the motif and not in the block sequence.
    pub zone_blocks: Vec<u8>,
    /// The weft's per-group **block**, before the motif walk — the sequence
    /// §7.9's `treadling block` row decides, and where an argmax treadling
    /// shows as two values instead of eight.
    pub group_blocks: Vec<u8>,
    /// The weft's per-group treadle, after the motif walk.
    pub group_treadles: Vec<u8>,
    /// Pattern picks before the mirror — half the figure.
    pub half_picks: usize,
    /// Misthreaded heddles actually introduced (§7.9's `weaving faults` row).
    pub faults: usize,
    /// Which §12.3 caps bound.
    pub bound: Bound,
    /// Whether the figure was woven at all (§11.11.5).
    pub cloth: Cloth,
}

impl Draft {
    /// **Is warp `i` on top at pick `j`?** — §7.9's whole binding.
    ///
    /// `tieup[threading[i]][treadling[j]]`, with two structural exceptions
    /// that are the plate's and not the data's:
    ///
    /// * the border is **warp-faced** — the pattern weft passes underneath it
    ///   and never shows, which is what turns the edge into a plain band of
    ///   ground colour. The tabby picks still bind it, so it has the same
    ///   cloth texture as the field;
    /// * a tabby pick is plain weave on the shaft's own parity, which is the
    ///   binder every overshot pattern pick is paired with.
    #[must_use]
    pub fn over(&self, i: usize, j: usize) -> bool {
        let Some(warp) = self.warp.get(i) else {
            return false;
        };
        let Some(weft) = self.weft.get(j) else {
            return false;
        };
        match weft.kind {
            PickKind::Pattern(_) if warp.selvedge => true,
            PickKind::Pattern(treadle) => self.tieup.lift(warp.shaft, treadle),
            PickKind::Tabby(phase) => (warp.shaft % 2 == 0) == phase,
        }
    }

    /// How many entries of [`Draft::weft`] are pattern picks.
    #[must_use]
    pub fn pattern_picks(&self) -> usize {
        self.weft
            .iter()
            .filter(|pick| matches!(pick.kind, PickKind::Pattern(_)))
            .count()
    }

    /// The threading, as one shaft per end.
    #[must_use]
    pub fn threading(&self) -> Vec<u8> {
        self.warp.iter().map(|thread| thread.shaft).collect()
    }

    /// The treadling, as one treadle per **pattern** pick in weft order.
    #[must_use]
    pub fn treadling(&self) -> Vec<u8> {
        self.weft
            .iter()
            .filter_map(|pick| match pick.kind {
                PickKind::Pattern(treadle) => Some(treadle),
                PickKind::Tabby(_) => None,
            })
            .collect()
    }
}

// ---------------------------------------------------------------------------
// Reading the byte tier
// ---------------------------------------------------------------------------

/// Coverage-weighted majority byte class over a file range, plus the number of
/// distinct runs it crosses (the yarn's grist).
struct ClassCursor {
    runs: Vec<(u64, ByteClass)>,
}

impl ClassCursor {
    fn new(features: &Features) -> Self {
        let mut runs = Vec::new();
        let mut at = 0_u64;
        if let Ok(decoded) = features.bytes.class_map.runs() {
            for run in decoded {
                at = at.saturating_add(u64::from(run.len));
                runs.push((at, run.class));
            }
        }
        ClassCursor { runs }
    }

    /// `(majority class, runs crossed)` over `[start, end)`.
    fn sample(&self, start: u64, end: u64) -> (ByteClass, u32) {
        let mut tally = [0_u64; 13];
        let mut crossed = 0_u32;
        let mut prev_end = 0_u64;
        for &(run_end, class) in &self.runs {
            let lo = prev_end.max(start);
            let hi = run_end.min(end);
            prev_end = run_end;
            if run_end <= start {
                continue;
            }
            if hi > lo {
                tally[class.index()] += hi - lo;
                crossed += 1;
            }
            if run_end >= end {
                break;
            }
        }
        let mut best = (ByteClass::Data, 0_u64);
        for (index, &count) in tally.iter().enumerate() {
            if count > best.1 {
                best = (ByteClass::ALL[index], count);
            }
        }
        (best.0, crossed.max(1))
    }

    fn total_runs(&self) -> usize {
        self.runs.len()
    }
}

/// Which section owns a file offset (first claim in canonical order).
fn section_at<'a>(sections: &[&'a Section], offset: u64) -> Option<&'a Section> {
    sections.iter().copied().find(|section| {
        section.file_size > 0
            && offset >= section.file_off
            && section.file_range_end().is_some_and(|end| offset < end)
    })
}

/// Mean decoded instruction length over the whole binary — the grist of the
/// yarn, and §7.9's `block width` source.
#[must_use]
pub fn mean_instruction_length(features: &Features) -> f64 {
    let mut weighted = 0_u64;
    let mut count = 0_u64;
    for function in &features.code.functions {
        for (index, &tally) in function.len_hist.iter().enumerate() {
            weighted += u64::from(tally) * (index as u64 + 1);
            count += u64::from(tally);
        }
    }
    if count == 0 {
        3.0
    } else {
        weighted as f64 / count as f64
    }
}

/// §7.9's `block width` row: the threading block, in ends.
///
/// A block *unit* is only a handful of ends. The large figure does not come
/// from making the units big — that just gives a coarse plaid — it comes from
/// the units stepping through neighbouring blocks, so a run of them draws a
/// diagonal and a turn draws a diamond.
#[must_use]
pub fn zone_width(features: &Features) -> usize {
    ((mean_instruction_length(features) * 0.8) as usize).clamp(2, 4)
}

/// §7.9's sett row: how many ends, from the class map's grist.
///
/// Fine yarn is set close. `grist` is the mean class-run length in bytes, and
/// `log2` of it spans roughly 3..16 across real binaries; the result is
/// clamped into `[MIN_ENDS, MAX_ENDS]`, and the **upper** clamp is §12.3's cap
/// (returned as the second element, which is what `loom_ends` reports).
#[must_use]
pub fn sett_for(features: &Features, runs: usize) -> (usize, bool) {
    let size = features.input.file_size.max(1);
    let grist = size as f64 / (runs.max(1) as f64);
    let fineness = (16.0 - libm::log2(grist.max(2.0))) / 13.0;
    let span = (MAX_ENDS - MIN_ENDS) as f64;
    let unclamped = MIN_ENDS as f64 + fineness.clamp(0.0, f64::MAX) * span;
    let capped = unclamped > MAX_ENDS as f64;
    let ends = if capped {
        MAX_ENDS
    } else if unclamped < MIN_ENDS as f64 {
        MIN_ENDS
    } else {
        unclamped as usize
    };
    (ends, capped)
}

// ---------------------------------------------------------------------------
// The tie-up
// ---------------------------------------------------------------------------

/// §7.9's `shaft count` and `twill direction` rows, plus the normative rise.
#[must_use]
pub fn tieup_for(features: &Features, rules: Rules) -> Tieup {
    let totals = &features.code.opclass_totals;
    let sum: u64 = totals.iter().copied().fold(0, u64::saturating_add);

    // Shafts: how many opcode classes actually carry weight (≥ 2.5% of the
    // total). A binary that only moves and compares gets a simple four-shaft
    // loom; one that also does SIMD, crypto and heavy arithmetic gets more
    // shafts, hence more blocks and a more intricate figure.
    let significant = if sum == 0 {
        4
    } else {
        totals
            .iter()
            .filter(|&&count| count.saturating_mul(SHAFT_SHARE) >= sum)
            .count()
            .max(2)
    };
    let shafts: u8 = match significant {
        0..=3 => 4,
        4..=5 => 6,
        _ => 8,
    };

    let branchy = if sum == 0 {
        0.0
    } else {
        (totals[OpClass::CondBranch.index()] + totals[OpClass::Jump.index()]) as f64 / sum as f64
    };
    let advance = match rules.advance {
        AdvanceRule::Twill => {
            if branchy > S_TWILL_ABOVE {
                shafts - 1
            } else {
                1
            }
        }
        AdvanceRule::Fixed(value) => value.min(shafts - 1).max(1),
    };
    let rise = match rules.rise {
        RiseRule::Balanced => shafts / 2,
        RiseRule::Fixed(value) => value.clamp(1, shafts - 1),
    };

    Tieup {
        shafts,
        rise,
        advance,
    }
}

// ---------------------------------------------------------------------------
// The five sequence transforms the figure is made of
// ---------------------------------------------------------------------------

/// Average a per-end signal into fixed-width zones and hold it.
///
/// A draft is written in blocks of a set number of ends, not per thread. This
/// is that, and it replaced a coalescing pass that merged every run shorter
/// than a minimum into its longer neighbour — see [`repair_short_runs`], which
/// is kept only as the control.
#[must_use]
pub fn zone_means(values: &[f64], zone: usize) -> Vec<f64> {
    let zone = zone.max(1);
    let zones = values.len().div_ceil(zone);
    (0..zones)
        .map(|index| {
            let lo = index * zone;
            let hi = ((index + 1) * zone).min(values.len());
            if hi <= lo {
                return 0.0;
            }
            values[lo..hi].iter().sum::<f64>() / (hi - lo) as f64
        })
        .collect()
}

/// Expand a per-zone value back out to one entry per end.
#[must_use]
pub fn spread<T: Copy>(zoned: &[T], zone: usize, len: usize, fallback: T) -> Vec<T> {
    let zone = zone.max(1);
    (0..len)
        .map(|index| zoned.get(index / zone).copied().unwrap_or(fallback))
        .collect()
}

/// Assign each value a level `0..levels` by its **quantile** in the whole
/// sequence (§7.9: "quantile-ranked, not thresholded").
///
/// Entropy inside a single `.text` section drifts over a narrow band, so a
/// fixed threshold puts every end in one level and the draft has no figure.
/// Ranking against the binary's own distribution guarantees that all the
/// blocks get used — the *ordering* is the data's, only the spacing is
/// equalized.
#[must_use]
pub fn quantile_levels(values: &[f64], levels: usize) -> Vec<u8> {
    if values.is_empty() || levels <= 1 {
        return vec![0; values.len()];
    }
    let mut sorted: Vec<f64> = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let cuts: Vec<f64> = (1..levels)
        .map(|k| sorted[(k * sorted.len()) / levels])
        .collect();
    values
        .iter()
        .map(|&value| {
            let mut level = 0_u8;
            for &cut in &cuts {
                if value >= cut {
                    level += 1;
                }
            }
            level
        })
        .collect()
}

/// The control [`quantile_levels`] replaced: fixed thresholds over `0..1`,
/// evenly spaced.
#[must_use]
pub fn threshold_levels(values: &[f64], levels: usize) -> Vec<u8> {
    if values.is_empty() || levels <= 1 {
        return vec![0; values.len()];
    }
    values
        .iter()
        .map(|&value| {
            let mut level = 0_u8;
            for k in 1..levels {
                if value >= k as f64 / levels as f64 {
                    level += 1;
                }
            }
            level
        })
        .collect()
}

/// Walk a block sequence toward its data targets **one shaft at a time**
/// (§7.9, normative).
///
/// This is the difference between a plaid and a coverlet. Quantile levels
/// jump — 0, then 5, then 2 — and blocks that jump cross as a grid of
/// rectangles, which is what tartan is. A draft that *steps* to its next block
/// produces staircases, and staircases that turn produce the diamonds, stars
/// and roses of an overshot figure. The data still chooses every destination;
/// the loom just cannot get there in one move, which is also true of a real
/// loom.
#[must_use]
pub fn step_toward(targets: &[u8], shafts: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(targets.len());
    let mut current = targets.first().copied().unwrap_or(0);
    for &target in targets {
        // Move around the shaft ring the short way, so 7 -> 0 is one step.
        if target != current {
            let ring = i32::from(shafts.max(1));
            let delta = (i32::from(target) - i32::from(current) + ring) % ring;
            let step = if delta * 2 <= ring { 1 } else { -1 };
            current = ((i32::from(current) + step + ring) % ring) as u8;
        }
        out.push(current);
    }
    out
}

/// **The trap, kept as a control and never called by the shipped plate.**
///
/// Merge every run shorter than `minimum` into its longer neighbour. It is a
/// *fixpoint*: each merge makes the neighbour longer, which makes the next
/// merge easier, and with runs of 2–6 ends coming out of the entropy curve the
/// warp ends up as a single block across the entire cloth. Quantizing the
/// decision ([`zone_means`]) instead of repairing the result cannot do that.
#[must_use]
pub fn repair_short_runs(blocks: &[u8], minimum: usize) -> Vec<u8> {
    let mut out = blocks.to_vec();
    loop {
        let mut runs: Vec<(usize, usize, u8)> = Vec::new();
        for (index, &block) in out.iter().enumerate() {
            match runs.last_mut() {
                Some(run) if run.2 == block => run.1 = index + 1,
                _ => runs.push((index, index + 1, block)),
            }
        }
        let Some(position) = runs
            .iter()
            .position(|&(start, end, _)| end - start < minimum && runs.len() > 1)
        else {
            return out;
        };
        let (start, end, _) = runs[position];
        let before = position.checked_sub(1).map(|p| runs[p]);
        let after = runs.get(position + 1).copied();
        let winner = match (before, after) {
            (Some(b), Some(a)) => {
                if (a.1 - a.0) > (b.1 - b.0) {
                    a.2
                } else {
                    b.2
                }
            }
            (Some(b), None) => b.2,
            (None, Some(a)) => a.2,
            (None, None) => return out,
        };
        for slot in &mut out[start..end] {
            *slot = winner;
        }
    }
}

/// Walk a point-twill motif inside each block run (§7.9's two `motif span`
/// rows).
///
/// Straight pair threading (`span = 2`, the classic overshot unit) gives
/// `b, b+1, b, b+1` — solid rectangular blocks. A wider point motif — up to
/// `span` and back down, "goose eye" to a weaver — gives stepped diagonals,
/// and a block tie-up turns those into the diamonds and stars that make a
/// coverlet or a Diné blanket read as a *figure* rather than as a grid of
/// boxes.
///
/// The span is per-entry so it can come from the data, but it is sampled at
/// the start of each run: a motif that changed width halfway through would
/// just be noise.
#[must_use]
pub fn walk_motif(blocks: &[u8], spans: &[u8], shafts: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(blocks.len());
    let mut run_start = 0_usize;
    let mut span = 2_usize;
    for index in 0..blocks.len() {
        if index == 0 || blocks[index] != blocks[index - 1] {
            run_start = index;
            span = usize::from(
                spans
                    .get(index)
                    .copied()
                    .unwrap_or(2)
                    .clamp(2, shafts.max(2)),
            );
        }
        let period = (2 * span - 2).max(1);
        let position = (index - run_start) % period;
        let offset = if position < span {
            position
        } else {
            period - position
        };
        out.push(((usize::from(blocks[index]) + offset) % usize::from(shafts.max(1))) as u8);
    }
    out
}

/// Assign one of `cuts.len() + 1` bands by quantile, with the band widths
/// given as cumulative fractions (§7.9's `pattern dye` row, 60/28/12).
///
/// Equal quantiles give equal areas, which is wrong for a pattern weft: a
/// coverlet is one colour with a second used sparingly and a third as an
/// accent. Absolute thresholds are wrong too — they put an entire binary in
/// one band whenever its distribution happens to sit inside one.
#[must_use]
pub fn weighted_bands(values: &[f64], cuts: &[f64]) -> Vec<u8> {
    if values.is_empty() {
        return Vec::new();
    }
    let mut sorted: Vec<f64> = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let thresholds: Vec<f64> = cuts
        .iter()
        .map(|&fraction| {
            let index =
                ((fraction.clamp(0.0, 1.0) * sorted.len() as f64) as usize).min(sorted.len() - 1);
            sorted[index]
        })
        .collect();
    values
        .iter()
        .map(|&value| {
            let mut band = 0_u8;
            for &threshold in &thresholds {
                if value >= threshold {
                    band += 1;
                }
            }
            band
        })
        .collect()
}

/// The cumulative cuts §7.9's `pattern dye` row fixes: 60% first yarn, 28%
/// second, 12% accent.
pub const DYE_CUTS: [f64; 2] = [0.60, 0.88];

// ---------------------------------------------------------------------------
// The weft: a depth-first walk of the call graph
// ---------------------------------------------------------------------------

/// Depth-first order over the call graph from the entry point — §7.9's
/// `treadling order` row.
///
/// This is the shuttle's path: the weft is laid down in the order the program
/// would be walked, not in address order. Functions the entry point cannot
/// reach are woven afterwards, each as its own pass — which is exactly what
/// they are.
///
/// **§12.3's third cap, "DFS bounded by the function count", is structural
/// here rather than reported.** Every node is emitted at most once (the
/// `visited` set is checked on pop *and* before every push), so the returned
/// order is exactly `functions.len()` long on every input and the walk can
/// neither discard a function nor revisit one. A cap that cannot bind is a cap
/// that must be *proved* unable to bind rather than reported (§11.8.1 rule 3),
/// and `the_walk_is_bounded_by_the_function_count` is that proof; a channel
/// that reports on every render is the vacuous half of the same rule, which is
/// how murmuration's trail row was settled. §7.9's Caps line and §12.3's row
/// carry the annotation since PR 19.
#[must_use]
pub fn call_order(features: &Features) -> Vec<(u32, u32)> {
    let functions = &features.code.functions;
    let count = functions.len();
    if count == 0 {
        return Vec::new();
    }

    // Adjacency, from the already-canonically-sorted edge list (§3.9).
    let mut heads = vec![0_u32; count + 1];
    for edge in &features.code.call_edges {
        if let CallTarget::Function(_) = edge.to {
            if (edge.from as usize) < count {
                heads[edge.from as usize + 1] += 1;
            }
        }
    }
    for index in 0..count {
        heads[index + 1] += heads[index];
    }
    let mut adjacency = vec![0_u32; heads[count] as usize];
    let mut fill = heads.clone();
    for edge in &features.code.call_edges {
        if let CallTarget::Function(target) = edge.to {
            if (edge.from as usize) < count && (target as usize) < count {
                let slot = &mut fill[edge.from as usize];
                adjacency[*slot as usize] = target;
                *slot += 1;
            }
        }
    }

    let entry_va = features.input.entry_va;
    let root = functions
        .iter()
        .position(|function| function.entry_va == entry_va)
        .or_else(|| {
            functions.iter().position(|function| {
                function
                    .ranges
                    .iter()
                    .any(|&(start, len)| entry_va >= start && entry_va < start + len)
            })
        })
        .unwrap_or(0);

    let mut visited = vec![false; count];
    let mut order: Vec<(u32, u32)> = Vec::with_capacity(count);
    let mut stack: Vec<(u32, u32)> = Vec::new();

    let mut walk = |seed: usize, visited: &mut Vec<bool>, order: &mut Vec<(u32, u32)>| {
        if visited[seed] {
            return;
        }
        stack.clear();
        stack.push((seed as u32, 0));
        while let Some((node, depth)) = stack.pop() {
            let node_index = node as usize;
            if visited[node_index] {
                continue;
            }
            visited[node_index] = true;
            order.push((node, depth));
            let lo = heads[node_index] as usize;
            let hi = heads[node_index + 1] as usize;
            // Reverse-push so the lowest callee index is visited first: the
            // iteration order is fixed by the canonical edge sort (§3.9).
            for slot in (lo..hi).rev() {
                let target = adjacency[slot] as usize;
                if !visited[target] {
                    stack.push((adjacency[slot], depth + 1));
                }
            }
        }
    };

    walk(root, &mut visited, &mut order);
    for seed in 0..count {
        walk(seed, &mut visited, &mut order);
    }
    order
}

/// One pattern pick before it becomes yarn.
#[derive(Clone, Copy, Debug)]
struct Pick {
    treadle: u8,
    dye: u8,
    thickness: f64,
    depth: f64,
}

/// One treadled group: a run of the DFS order, compressed.
#[derive(Clone, Copy, Debug)]
struct Group {
    /// The block this group treadles, before the motif walk.
    block: u8,
    /// Σ `instr_count` — §7.9's `picks per block` source.
    instr_sum: f64,
    /// Mean `instr_count` — §7.9's `pick thickness` source.
    instr_mean: f64,
    /// Mean `cyclomatic` — §7.9's weft `motif span` source.
    cyclomatic: f64,
    /// Mean depth below the entry point, normalised — §7.9's `pattern dye`.
    depth: f64,
}

/// How many groups the cloth is treadled in, for a given warp.
fn target_groups(ends: usize) -> usize {
    (ends / 8).max(12)
}

/// **How many forward pattern picks this subject's cloth wants**, before
/// §12.3's ceiling — the weft's answer to [`sett_for`], and log-scaled in the
/// same way.
///
/// More code, a finer cloth: the total instruction count sets the pick density
/// between [`MIN_HALF_PICKS`] and `MIN_HALF_PICKS + PICK_SPAN`, and the
/// *function count* sets nothing, which is §7.9's sparse rule. The returned
/// value is deliberately **unclamped** by [`MAX_PICKS`]: the caller compares
/// it against [`max_half_picks`] and that comparison is what `loom_picks`
/// reports.
#[must_use]
pub fn pick_target(features: &Features) -> usize {
    let total: u64 = features.code.functions.iter().fold(0_u64, |sum, function| {
        sum.saturating_add(u64::from(function.instr_count))
    });
    let fineness =
        ((libm::log2(total as f64 + 1.0) - PICK_FLOOR_LOG2) / PICK_SPAN_LOG2).clamp(0.0, 1.0);
    MIN_HALF_PICKS + (fineness * PICK_SPAN as f64).round() as usize
}

/// Share `total` picks out among groups in proportion to `shares`, giving
/// every group at least one — Hamilton apportionment, largest remainder first
/// and ties by index, so the total is hit **exactly** and the result is a
/// deterministic function of the shares (§10 mechanism 3).
///
/// √ of the share rather than the share itself: one 20,000-instruction
/// function should be a band and not the whole cloth, and the same compression
/// is already in the grouping weight.
#[must_use]
pub fn apportion(shares: &[f64], total: usize) -> Vec<usize> {
    let n = shares.len();
    if n == 0 {
        return Vec::new();
    }
    if total <= n {
        return vec![1; n];
    }
    let weights: Vec<f64> = shares
        .iter()
        .map(|&share| (share.max(0.0) + 1.0).sqrt())
        .collect();
    let sum: f64 = weights.iter().sum();
    let spare = total - n;
    let quotas: Vec<f64> = weights
        .iter()
        .map(|&weight| spare as f64 * weight / sum.max(f64::MIN_POSITIVE))
        .collect();
    let mut allocated: Vec<usize> = quotas.iter().map(|quota| 1 + *quota as usize).collect();
    let placed: usize = allocated.iter().sum();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| {
        let fa = quotas[a] - quotas[a].floor();
        let fb = quotas[b] - quotas[b].floor();
        fb.total_cmp(&fa).then(a.cmp(&b))
    });
    for &index in order.iter().take(total.saturating_sub(placed)) {
        allocated[index] += 1;
    }
    allocated
}

/// The largest number of **forward** pattern picks whose mirrored cloth,
/// tabby and two headings still fit under §12.3's [`MAX_PICKS`].
///
/// Solved rather than guessed, because the heading length is itself a function
/// of the pick count: `4·P + 2·heading(2P) ≤ 510`.
fn pick_budget() -> usize {
    (1..=MAX_PICKS)
        .take_while(|&half| weft_length(half) <= MAX_PICKS)
        .last()
        .unwrap_or(0)
}

/// How many weft entries a cloth with `half` forward pattern picks has.
fn weft_length(half: usize) -> usize {
    4 * half + 2 * heading_picks(2 * half)
}

/// Heading picks at each end of the cloth — the plain band the border's
/// horizontal half is woven in.
fn heading_picks(pattern_picks: usize) -> usize {
    ((pattern_picks as f64) * BORDER_FRACTION * 2.0) as usize + 3
}

/// Compress the call order into treadled blocks, then into pattern picks.
///
/// A small binary gets roughly one group per function; a large one packs
/// several per group, weighted by instruction count, so every function is in
/// the cloth somewhere and the sett stays weavable. Each group is then
/// treadled for as many picks as its code volume earns — §7.9's `picks per
/// block` row, **Σ `instr_count` of the group's functions** — which is what
/// turns a big function into a wide band of one colour instead of a single
/// line.
#[allow(clippy::too_many_lines)]
fn build_picks(
    features: &Features,
    order: &[(u32, u32)],
    ends: usize,
    tieup: Tieup,
    rules: Rules,
    bound: &mut Bound,
) -> Treadled {
    let functions = &features.code.functions;
    if order.is_empty() {
        return Treadled::default();
    }
    let shafts = tieup.shafts;

    // The whole-binary opcode profile, as the baseline every group is measured
    // against (§7.9: the treadling block is a log-ratio, not an argmax).
    let totals = &features.code.opclass_totals;
    let totals_sum: f64 = totals.iter().map(|&count| count as f64).sum::<f64>() + 16.0;

    let groups_wanted = target_groups(ends);

    // Grouping weight, deliberately **not** the pick count: √instr keeps a
    // 20,000-instruction function from becoming a group of one while a leaf
    // gets a group of four hundred. How many picks a group then earns is
    // §7.9's own row, and is Σ instr_count (below).
    let weights: Vec<f64> = order
        .iter()
        .map(|&(index, _)| {
            functions.get(index as usize).map_or(1.0, |function| {
                (f64::from(function.instr_count) + 4.0).sqrt()
            })
        })
        .collect();
    let total: f64 = weights.iter().sum();
    let quantum = (total / groups_wanted as f64).max(f64::MIN_POSITIVE);
    let max_depth = order
        .iter()
        .map(|&(_, depth)| depth)
        .max()
        .unwrap_or(1)
        .max(1);

    let mut groups: Vec<Group> = Vec::with_capacity(groups_wanted + 2);
    let mut mix = [0_u64; 16];
    let mut instr = 0_u64;
    let mut cyclomatic = 0_u64;
    let mut depth_sum = 0_u64;
    let mut members = 0_u64;
    let mut carried = 0.0;

    for (slot, &(index, depth)) in order.iter().enumerate() {
        if let Some(function) = functions.get(index as usize) {
            if let Ok(decoded) = function.opclass_mix() {
                for (class, &count) in decoded.iter().enumerate() {
                    mix[class] += u64::from(count);
                }
            }
            instr += u64::from(function.instr_count);
            cyclomatic += u64::from(function.cyclomatic);
        }
        depth_sum += u64::from(depth);
        members += 1;
        carried += weights[slot];

        if carried < quantum && slot + 1 < order.len() {
            continue;
        }

        let group_sum: f64 = mix.iter().map(|&count| count as f64).sum::<f64>() + 16.0;
        let mut best = (0_usize, f64::NEG_INFINITY);
        for class in 0..16 {
            let observed = (mix[class] as f64 + 1.0) / group_sum;
            let score = match rules.treadle {
                TreadleRule::LogRatio => {
                    // Weighted log-ratio: a class only wins if it is both
                    // over-represented and actually present in quantity.
                    let expected = (totals[class] as f64 + 1.0) / totals_sum;
                    libm::log2(observed / expected) * observed.sqrt()
                }
                TreadleRule::Argmax => observed,
            };
            if score > best.1 {
                best = (class, score);
            }
        }
        let rank = OPCLASS_RANK[best.0];
        let members_f = members.max(1) as f64;
        groups.push(Group {
            block: (u32::from(rank) * u32::from(shafts) / 8) as u8 % shafts,
            instr_sum: instr as f64,
            instr_mean: instr as f64 / members_f,
            cyclomatic: cyclomatic as f64 / members_f,
            depth: (depth_sum as f64 / members_f / f64::from(max_depth)).clamp(0.0, 1.0),
        });

        mix = [0; 16];
        instr = 0;
        cyclomatic = 0;
        depth_sum = 0;
        members = 0;
        carried = 0.0;
    }

    // The block sequence steps, then walks its motif — the same two transforms
    // the threading gets, on the other axis. §7.9's weft `motif span` row is
    // mean `cyclomatic`: tangled control flow opens the figure.
    let blocks: Vec<u8> = groups.iter().map(|group| group.block).collect();
    let blocks = if rules.step_blocks {
        step_toward(&blocks, shafts)
    } else {
        blocks
    };
    let tangles: Vec<f64> = groups.iter().map(|group| group.cyclomatic).collect();
    let spans: Vec<u8> = quantile_levels(&tangles, 4)
        .into_iter()
        .map(|level| if level >= 3 { 3 } else { 2 })
        .collect();
    let treadles = walk_motif(&blocks, &spans, shafts);

    // **One treadle per block, held.** The pair alternation belongs to the
    // threading and to the motif walk above, not to the expansion: a version
    // that changed treadle on every single pick stacked no two weft floats and
    // the whole figure collapsed into vertical stripes. In a real overshot
    // draft the weaver presses one treadle for the length of the block.
    //
    // How many picks *in total* is the cloth's question and how they are
    // shared out is the data's: §7.9's `picks per block` row is Σ
    // `instr_count` of the group's functions, and its sparse rule is "sett and
    // pick counts are set by the cloth, not by the function count".
    let wanted = pick_target(features);
    let budget = pick_budget();
    bound.picks = wanted > budget;
    let shares: Vec<f64> = groups.iter().map(|group| group.instr_sum).collect();
    let repeats = apportion(&shares, wanted.min(budget));
    let mut carriers: Vec<usize> = Vec::with_capacity(budget);
    let mut treadling: Vec<u8> = Vec::with_capacity(budget);
    for (index, &count) in repeats.iter().enumerate() {
        for _ in 0..count {
            treadling.push(treadles[index]);
            carriers.push(index);
        }
    }

    // Which of the pattern yarns each pick is thrown in, from how deep below
    // the entry point its functions sit. Sixty per cent of the cloth is the
    // first yarn, then a second, then an accent — a coverlet's proportions.
    let depths: Vec<f64> = carriers.iter().map(|&index| groups[index].depth).collect();
    let dyes = weighted_bands(&depths, &DYE_CUTS);

    Treadled {
        picks: treadling
            .iter()
            .zip(carriers.iter().zip(&dyes))
            .map(|(&treadle, (&index, &dye))| {
                let group = &groups[index];
                Pick {
                    treadle,
                    dye,
                    thickness: (1.10_f64
                        + 0.45 * (group.instr_mean / 200.0).clamp(0.0, 1.0).sqrt())
                    .min(1.6),
                    depth: group.depth,
                }
            })
            .collect(),
        blocks,
        treadles,
    }
}

/// What `build_picks` produces: the picks, and the two per-group sequences the
/// tests measure the treadling's mechanisms on.
#[derive(Default)]
struct Treadled {
    picks: Vec<Pick>,
    /// One block per group, before the motif walk.
    blocks: Vec<u8>,
    /// One treadle per group, after it.
    treadles: Vec<u8>,
}

// ---------------------------------------------------------------------------
// Building the whole draft
// ---------------------------------------------------------------------------

/// What one end of the warp surveys of the address space.
struct EndSurvey {
    majority: ByteClass,
    crossed: u32,
    entropy: f64,
    executable: bool,
    writable: bool,
    into_section: u64,
}

/// Lighting is achromatic and the specular highlight is near-white, so both
/// pull chroma out of every yarn on the way to the pixel. Push it back in at
/// the dye pot, once, rather than fighting it per pixel.
const CHROMA: f64 = 1.20;

/// Build the whole draft (§7.9).
#[allow(clippy::too_many_lines)]
#[must_use]
pub fn build(
    features: &Features,
    lot: DyeLot,
    side: f64,
    fingerprint: &[u8; 32],
    rules: Rules,
    cloth: Cloth,
) -> Draft {
    let noise = LayerNoise::from_seed(&crate::seed::layer_seed(
        fingerprint,
        super::ID,
        super::YARN,
    ));
    let class = ClassCursor::new(features);
    let tieup = tieup_for(features, rules);
    let mut bound = Bound::default();

    let ground = lot.ground.to_linear().saturate(CHROMA);
    let ground_shade = lot.ground_shade.to_linear().saturate(CHROMA);
    let pattern: Vec<Rgb> = lot
        .pattern
        .iter()
        .map(|dye| dye.to_linear().saturate(CHROMA))
        .collect();
    let figured = cloth == Cloth::Figured;

    // --- sections, in file order -------------------------------------------
    let mut sections: Vec<&Section> = features
        .container
        .sections
        .iter()
        .filter(|section| section.file_size > 0)
        .collect();
    sections.sort_by_key(|section| (section.file_off, section.index));

    // --- warp: survey the address space one end at a time ------------------
    //
    // The ground is dressed at the **midpoint of the plate's own gauge**
    // instead (§11.11.5, §7.2.3): sett and pick pitch are this plate's
    // subject-gauged families, so a ground that kept them would be keeping
    // something the binary decided.
    let (ends, ends_capped) = match cloth {
        Cloth::Figured => sett_for(features, class.total_runs()),
        Cloth::Ground => (GROUND_ENDS, false),
    };
    bound.ends = ends_capped;
    let file_size = features.input.file_size.max(1);

    // The draft is a **point draft, turned at the centre** (§7.9's Authored
    // list): the file is read across the left half of the cloth and the
    // threading is then mirrored back. Almost every historical draft does
    // this, and it is the difference between a composition and a swatch — an
    // earlier version ran the data straight across and, with no repeat
    // anywhere in it, came out as tweed. No information is lost: every byte is
    // still surveyed, at twice the density.
    let half_ends = ends.div_ceil(2);

    let survey: Vec<EndSurvey> = (0..half_ends)
        .map(|index| {
            if cloth == Cloth::Ground {
                return EndSurvey {
                    majority: ByteClass::Data,
                    crossed: GROUND_CROSSED,
                    entropy: 0.0,
                    executable: false,
                    writable: false,
                    into_section: u64::MAX,
                };
            }
            let start = (index as u64) * file_size / half_ends as u64;
            let end = ((index as u64 + 1) * file_size / half_ends as u64).max(start + 1);
            let (majority, crossed) = class.sample(start, end);
            let entropy = features
                .bytes
                .entropy
                .mean_q(file_size, start, end)
                .unwrap_or(0);
            let section = section_at(&sections, start);
            EndSurvey {
                majority,
                crossed,
                entropy: f64::from(entropy) / 4096.0,
                executable: section.is_some_and(Section::is_executable),
                writable: section.is_some_and(Section::is_writable),
                into_section: section.map_or(u64::MAX, |s| start - s.file_off),
            }
        })
        .collect();

    // Threading blocks. Structural bytes — headers, symbol tables, string
    // pools, padding — take their block from *what they are*; the big
    // amorphous regions (code, data, ciphertext) take theirs from how dense
    // they are, ranked against the binary's own entropy distribution so that
    // every block is actually used.
    let shafts = tieup.shafts;
    let zone = zone_width(features);
    let density = zone_means(
        &survey.iter().map(|end| end.entropy).collect::<Vec<_>>(),
        zone,
    );
    let bands = match rules.entropy {
        EntropyRule::Quantile => quantile_levels(&density, usize::from(shafts)),
        EntropyRule::Threshold => threshold_levels(&density, usize::from(shafts)),
    };
    // One target block per zone, from whichever source owns that zone…
    let zone_targets: Vec<u8> = bands
        .iter()
        .enumerate()
        .map(|(index, &level)| {
            let end = &survey[(index * zone).min(survey.len().saturating_sub(1))];
            if is_structural(end.majority) {
                (u32::from(CLASS_RANK[end.majority.index()]) * u32::from(shafts) / 8) as u8 % shafts
            } else {
                level % shafts
            }
        })
        .collect();
    // …and then the whole sequence steps, structural blocks included. The
    // prototype stepped only the entropy half, so a structural zone could jump
    // several shafts in one move — which is the tartan §7.9 forbids, arriving
    // by the back door.
    let zone_blocks = if rules.step_blocks {
        step_toward(&zone_targets, shafts)
    } else {
        zone_targets
    };
    let zone_blocks = match rules.repair_short_runs {
        Some(minimum) => repair_short_runs(&zone_blocks, minimum),
        None => zone_blocks,
    };
    let blocks = spread(&zone_blocks, zone, half_ends, 0);

    // Motif width from the yarn's grist: an end spun from many different class
    // runs is a busy end, and it gets a wider figure. Span 2 is the plain
    // overshot pair; span 3 opens it into a goose eye. Wider than that and the
    // block is spread over so many shafts that the tie-up no longer lifts it
    // as a unit — the figure dissolves back into an even twill, which is
    // exactly how the first draft failed.
    let grist = zone_means(
        &survey
            .iter()
            .map(|end| f64::from(end.crossed.min(64)))
            .collect::<Vec<_>>(),
        zone,
    );
    let zone_spans = quantile_levels(&grist, 4);
    let spans: Vec<u8> = spread(&zone_spans, zone, half_ends, 0)
        .into_iter()
        .map(|level| if level >= 3 { 3 } else { 2 })
        .collect();
    let threading = walk_motif(&blocks, &spans, shafts);

    let mut warp: Vec<Warp> = Vec::with_capacity(ends);
    let border = ((ends as f64) * BORDER_FRACTION) as usize + 2;

    for index in 0..ends {
        // Turn at the centre. The *draft* mirrors; the hand does not — the
        // jitter below is drawn from the end's own position, so the two halves
        // are the same design woven twice, not a copied bitmap.
        let source = if index < half_ends {
            index
        } else {
            (ends - 1 - index).min(half_ends - 1)
        };
        let end = &survey[source];
        let from_edge = index.min(ends - 1 - index);
        let selvedge = from_edge < border;
        let pinstripe = from_edge >= border && from_edge < border + PINSTRIPE;
        // The ground is woven plain: every end on the alternating shaft pair,
        // which is what a loom dressed with no draft in it does.
        let shaft = if figured {
            threading[source]
        } else {
            (index % 2) as u8
        };

        let mut color = if !figured {
            if selvedge && from_edge < 2 {
                ground_shade
            } else if selvedge {
                ground_shade.mix(ground, 0.55)
            } else {
                ground
            }
        } else if selvedge {
            // The border yarn is the ground, doubled and beaten hard, with the
            // outermost two ends darker where the weft turns.
            if from_edge < 2 {
                ground_shade
            } else {
                ground_shade.mix(ground, 0.55)
            }
        } else if pinstripe {
            pattern[3]
        } else {
            // Colour: an undyed warp that the section tints. The warp is not
            // where the pattern colour lives — that is the weft's job — but it
            // is where the address space stays legible, as tonal stripes.
            let toward = if end.executable {
                ground_shade
            } else if end.writable {
                pattern[1]
            } else {
                pattern[2]
            };
            let strength = if end.executable {
                0.05 + 0.16 * end.entropy
            } else {
                0.04 + 0.10 * end.entropy
            };
            ground.mix(toward, strength)
        };
        // Ikat: the resist is tied at a section boundary, so the dye does not
        // take for the first few ends and the edge of every stripe is
        // feathered rather than ruled.
        if figured && end.into_section < (file_size / half_ends as u64) * 3 {
            color = color.mix(ground, 0.40);
        }

        let jitter = |slot: u64| noise.unit(index as u64 * 16 + slot);
        let tone = 0.88 + 0.24 * jitter(1);
        // A hand-dyed skein is never twice the same colour: let each end drift
        // a little toward its neighbouring dye.
        let color = if figured {
            color.mix(pattern[usize::from(index as u8 % 4)], 0.05 * jitter(12))
        } else {
            color
        };
        // Grist: an end crossing many class runs is spun from mixed stock and
        // comes out thicker and more irregular.
        let grist = (f64::from(end.crossed.min(48)) / 48.0).sqrt();
        let half = 0.5 * (0.80 + 0.34 * jitter(2) + 0.16 * grist);

        warp.push(Warp {
            center: 0.0,
            half,
            shaft,
            color: color.scale(tone),
            drift: 0.28 + 0.95 * jitter(3),
            drift_phase: jitter(4) * TAU,
            drift_freq: 0.004 + 0.010 * jitter(5),
            slub: 0.07 + 0.20 * jitter(6),
            slub_phase: jitter(7) * TAU,
            slub_freq: 0.010 + 0.030 * jitter(8),
            twist: 6.0 + 9.0 * jitter(9),
            twist_phase: jitter(10) * TAU,
            tone,
            sheen: 0.30 + 0.45 * jitter(11),
            selvedge,
        });
    }

    // **Weaving faults.** Where the analysis hit a budget it did not see the
    // whole program, and the cloth says so: one threading error per warning,
    // an end heddled on the wrong shaft, which breaks the figure in a line
    // down the fabric exactly the way a misthreaded heddle does on a real
    // loom.
    let mut faults = 0;
    if figured {
        // Inside the field, never in the border: a misthreaded heddle is a
        // defect in the *draft*, and one hidden under a warp-faced selvedge
        // would be a fault the cloth does not show. The field is what is left
        // once both borders are taken off.
        let field = ends.saturating_sub(2 * border).max(1) as u64;
        for fault in 0..features.warnings.len().min(MAX_FAULTS) {
            let position = border + noise.below(7_000_000 + fault as u64, field) as usize;
            if let Some(thread) = warp.get_mut(position) {
                debug_assert!(!thread.selvedge, "a fault landed in the border");
                thread.shaft = (thread.shaft + 1 + (fault as u8 % 2)) % shafts;
                faults += 1;
            }
        }
    }

    // Lay the warp out so it exactly spans the cloth.
    let total: f64 = warp.iter().map(|thread| thread.half * 2.0).sum();
    let scale = if total > 0.0 { side / total } else { 1.0 };
    let mut cursor = 0.0;
    for thread in &mut warp {
        let width = thread.half * 2.0 * scale;
        thread.center = cursor + width / 2.0;
        thread.half = width / 2.0 * 1.045;
        cursor += width;
    }

    // --- weft ---------------------------------------------------------------
    let treadled = match cloth {
        Cloth::Figured => {
            let order = call_order(features);
            build_picks(features, &order, ends, tieup, rules, &mut bound)
        }
        // The ground is thrown with the same shuttle at the gauge's own
        // midpoint: no call graph, no treadles, no dye, no cap.
        Cloth::Ground => Treadled {
            picks: vec![
                Pick {
                    treadle: 0,
                    dye: 0,
                    thickness: GROUND_THICKNESS,
                    depth: 0.0,
                };
                GROUND_HALF_PICKS
            ],
            blocks: Vec::new(),
            treadles: Vec::new(),
        },
    };
    let forward = treadled.picks;
    let half_picks = forward.len();
    // The shuttle goes out and comes back. Treadling "as drawn in" and then
    // reversing is standard practice, and it is what turns the two mirrored
    // halves of the threading into a centred medallion rather than a pair of
    // stripes (§7.9's Authored list).
    let mut picks = forward.clone();
    picks.extend(forward.iter().rev().copied());

    let mut weft: Vec<Weft> = Vec::with_capacity(picks.len() * 2 + 64);
    let mut tabby_phase = false;
    let mut slot = 0_u64;

    let mut emit =
        |weft: &mut Vec<Weft>, kind: PickKind, color: Rgb, thickness: f64, sheen: f64| {
            let jitter = |channel: u64| noise.unit(900_000 + slot * 16 + channel);
            let tone = 0.90 + 0.20 * jitter(1);
            weft.push(Weft {
                center: 0.0,
                half: thickness * (0.84 + 0.32 * jitter(2)) / 2.0,
                kind,
                color: color.scale(tone),
                drift: 0.26 + 0.88 * jitter(3),
                drift_phase: jitter(4) * TAU,
                drift_freq: 0.003 + 0.009 * jitter(5),
                slub: 0.07 + 0.22 * jitter(6),
                slub_phase: jitter(7) * TAU,
                slub_freq: 0.010 + 0.032 * jitter(8),
                twist: 6.0 + 9.0 * jitter(9),
                twist_phase: jitter(10) * TAU,
                tone,
                sheen,
            });
            slot += 1;
        };

    let heading = heading_picks(picks.len());
    for step in 0..heading {
        tabby_phase = !tabby_phase;
        let edge = step.min(heading - 1 - step);
        let color = if edge < 2 {
            ground_shade
        } else if edge < 4 && figured {
            pattern[3]
        } else {
            ground_shade.mix(ground, 0.55)
        };
        emit(
            &mut weft,
            PickKind::Tabby(tabby_phase),
            color,
            0.62,
            HEADING_SHEEN,
        );
    }
    for pick in &picks {
        tabby_phase = !tabby_phase;
        emit(
            &mut weft,
            PickKind::Tabby(tabby_phase),
            ground,
            0.30,
            TABBY_SHEEN,
        );
        if figured {
            let dye = pattern[usize::from(pick.dye) % pattern.len()];
            // Depth in the call graph darkens the yarn: the further from the
            // entry point, the deeper the dip.
            let dye = dye.mix(lot.interstice.to_linear(), 0.30 * pick.depth);
            emit(
                &mut weft,
                PickKind::Pattern(pick.treadle),
                dye,
                pick.thickness,
                PATTERN_SHEEN,
            );
        } else {
            // The ground's pattern picks keep their pitch and their yarn
            // irregularity and lose their draft: plain weave, undyed.
            tabby_phase = !tabby_phase;
            emit(
                &mut weft,
                PickKind::Tabby(tabby_phase),
                ground,
                pick.thickness,
                PATTERN_SHEEN,
            );
        }
    }
    for step in 0..heading {
        tabby_phase = !tabby_phase;
        let edge = step.min(heading - 1 - step);
        let color = if edge < 2 {
            ground_shade
        } else if edge < 4 && figured {
            pattern[3]
        } else {
            ground_shade.mix(ground, 0.55)
        };
        emit(
            &mut weft,
            PickKind::Tabby(tabby_phase),
            color,
            0.62,
            HEADING_SHEEN,
        );
    }

    let total: f64 = weft.iter().map(|pick| pick.half * 2.0).sum();
    let scale = if total > 0.0 { side / total } else { 1.0 };
    let mut cursor = 0.0;
    for pick in &mut weft {
        let height = pick.half * 2.0 * scale;
        pick.center = cursor + height / 2.0;
        pick.half = height / 2.0 * 1.045;
        cursor += height;
    }

    Draft {
        warp,
        weft,
        tieup,
        interstice: lot.interstice.to_linear(),
        lot_name: lot.name,
        zone,
        zone_blocks,
        group_blocks: treadled.blocks,
        group_treadles: treadled.treadles,
        half_picks,
        faults,
        bound,
        cloth,
    }
}

/// Most misthreaded heddles one cloth carries, however many warnings the
/// analysis raised.
pub const MAX_FAULTS: usize = 6;

/// Fibre gloss of the heading, the tabby and the pattern weft — carded wool
/// low, worsted pattern yarn higher.
const HEADING_SHEEN: f64 = 0.35;
const TABBY_SHEEN: f64 = 0.42;
const PATTERN_SHEEN: f64 = 0.55;

/// Byte classes whose *identity* chooses their block, rather than their
/// density: the structural furniture of a file.
fn is_structural(class: ByteClass) -> bool {
    matches!(
        class,
        ByteClass::Header
            | ByteClass::SymbolTable
            | ByteClass::Relocation
            | ByteClass::ImportStub
            | ByteClass::AsciiString
            | ByteClass::Utf16String
            | ByteClass::ZeroRun
            | ByteClass::PadRun
    )
}

/// §12.3's `510 picks`, as the number of forward pattern picks it permits —
/// exported so a test can assert the arithmetic rather than restate it.
#[must_use]
pub fn max_half_picks() -> usize {
    pick_budget()
}

/// How many weft entries a cloth with `half` forward pattern picks holds —
/// exported for the same reason.
#[must_use]
pub fn weft_entries(half: usize) -> usize {
    weft_length(half)
}
