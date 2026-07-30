//! Tier 2, code-level features (design §3.5) — functions, call edges, thunks,
//! and the per-span code texture.
//!
//! Producers land in PRs 5–6 (discovery, CFG metrics); this module owns the
//! types, their canonical sort keys (§3.9), the opclass table of §14.2, and
//! the packed accessors. `CodeFeatures` is **empty-but-present** whenever
//! Tier 2 is unavailable — an unsupported ISA (§9.2), a packed input with no
//! decodable code, or `--raw-salvage` (§4.10) — never absent, so consumers
//! never branch on a missing field.

use core::cmp::Ordering;

use serde::{Deserialize, Serialize};

use crate::features::codec::{self, CodecError};
use crate::features::limits::{
    OPCLASS_COUNT, TEXTURE_MAX_INSTR_PER_SPAN, TEXTURE_MAX_LEN_SQ_SUM, TEXTURE_MAX_LEN_SUM,
    TEXTURE_SPAN_BYTES,
};

/// Tier 2 features (§3.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CodeFeatures {
    /// Sorted (entry_va asc); indices assigned in `finalize()` (§3.9).
    pub functions: Vec<Function>,
    /// ≤ 262,144 edges, sorted (from asc, target-kind rank asc, target index
    /// asc); cap policy §4.5.3.
    pub call_edges: Vec<CallEdge>,
    /// Sorted (va asc) (§3.9).
    pub thunks: Vec<Thunk>,
    /// Per-256-byte-span instruction-length statistics (§3.5).
    pub texture: CodeTexture,
    /// Whole-binary opcode-class totals, indexed by [`OpClass`] (§14.2).
    pub opclass_totals: [u64; 16],
}

impl CodeFeatures {
    /// The empty-but-present Tier 2 tier (§3.1, §9.2, §4.10).
    #[must_use]
    pub fn empty() -> Self {
        CodeFeatures {
            functions: Vec::new(),
            call_edges: Vec::new(),
            thunks: Vec::new(),
            texture: CodeTexture::empty(),
            opclass_totals: [0; OPCLASS_COUNT],
        }
    }
}

/// One discovered function (§3.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Function {
    /// Assigned in `finalize()` after the sort (§3.9); `CallEdge::from` and
    /// `CallTarget::Function` reference it.
    pub index: u32,
    /// Entry virtual address.
    pub entry_va: u64,
    /// `(start VA, length in bytes)` pairs: sorted by start VA, coalesced,
    /// ≤ 64 entries (cap policy §4.4.5).
    ///
    /// Functions are frequently non-contiguous — cold sections, identical-code
    /// folding leftovers, jump-table islands — so a single `(start, end)`
    /// would be a lie, and both plates need the true byte extents (§3.5).
    pub ranges: Vec<(u64, u64)>,
    /// Exact bytes claimed: ≤ Σ range lengths, because a capped range may span
    /// a coalesced gap (§4.4.5).
    pub claimed_len: u64,
    /// Symbol name if present, middle-truncated to
    /// [`SYMBOL_NAME_MAX_BYTES`](crate::features::limits::SYMBOL_NAME_MAX_BYTES)
    /// — mangled C++/Rust names reach tens of KB and 65,536 of them must stay
    /// bounded (§10 mechanism 10, §12.4). **Never feeds the fingerprint**
    /// (§5.4), so truncation cannot move identity.
    pub name: Option<String>,
    /// How this function was found (§3.5).
    pub discovery: Discovery,
    /// True iff discovered in canonical phase 1 — the set identity is computed
    /// over (§4.4.2). Phase-2 finds render at 45% alpha (§4.4.3).
    pub fingerprint_member: bool,
    /// 32 lower-case hex chars: the first 16 bytes of BLAKE3 over the
    /// normalized token stream (§5.3). Shared currency of the fingerprint, the
    /// sketch, and `exeviz diff`.
    pub norm_hash: String,
    /// Decoded instructions in this function.
    pub instr_count: u32,
    /// Basic blocks (§4.5.1).
    pub basic_blocks: u32,
    /// Intra-function CFG edges (§4.5.1).
    pub cfg_edges: u32,
    /// `max(1, cfg_edges − basic_blocks + 2)` (§4.5.1).
    pub cyclomatic: u32,
    /// Natural-loop nesting depth (§4.5.2).
    pub loop_depth_max: u16,
    /// Conditional branches.
    pub branch_count: u32,
    /// base64(16 × LE u32) opcode-class mixture; see [`OpClass`] and §14.2.
    pub opclass_mix_b64: String,
    /// Instruction lengths 1..=15, index `i` counting length `i + 1`.
    pub len_hist: [u32; 15],
    /// Count of **distinct** call edges leaving this function — graph
    /// out-degree, not call-site volume (that lives in `CallEdge::count`).
    /// Recomputed by `finalize()` (§3.9 step 3).
    pub callees_out: u32,
    /// Count of **distinct** call edges arriving at this function — graph
    /// in-degree. Recomputed by `finalize()` (§3.9 step 3). Contrast
    /// `Import::call_count`, which sums call sites.
    pub callers_in: u32,
}

impl Function {
    /// Canonical sort key (§3.9): (entry_va asc), extended by the remaining
    /// **value** fields for totality.
    ///
    /// First-claim byte ownership (§4.4.2) makes shared entry VAs impossible —
    /// `Features::verify` requires `entry_va` to be unique — so nothing after
    /// the first component ever decides the order in a valid value. It is
    /// spelled out anyway so the comparator is a total order on values rather
    /// than on the producer's labelling: two functions that tie here are
    /// byte-identical apart from `index`, so their relative order cannot
    /// change the serialization (§3.10).
    ///
    /// The two `finalize()`-recomputed fields (`callees_out`, `callers_in`)
    /// are excluded: this sort runs *before* §3.9 step 3 recomputes them.
    #[must_use]
    pub fn canonical_cmp(&self, other: &Self) -> Ordering {
        self.entry_va
            .cmp(&other.entry_va)
            .then_with(|| self.norm_hash.cmp(&other.norm_hash))
            .then_with(|| self.ranges.cmp(&other.ranges))
            .then_with(|| self.claimed_len.cmp(&other.claimed_len))
            .then_with(|| self.name.cmp(&other.name))
            .then_with(|| self.discovery.cmp(&other.discovery))
            .then_with(|| self.fingerprint_member.cmp(&other.fingerprint_member))
            .then_with(|| self.instr_count.cmp(&other.instr_count))
            .then_with(|| self.basic_blocks.cmp(&other.basic_blocks))
            .then_with(|| self.cfg_edges.cmp(&other.cfg_edges))
            .then_with(|| self.cyclomatic.cmp(&other.cyclomatic))
            .then_with(|| self.loop_depth_max.cmp(&other.loop_depth_max))
            .then_with(|| self.branch_count.cmp(&other.branch_count))
            .then_with(|| self.opclass_mix_b64.cmp(&other.opclass_mix_b64))
            .then_with(|| self.len_hist.cmp(&other.len_hist))
    }

    /// §4.5.1's closed form: `max(1, cfg_edges − basic_blocks + 2)`.
    ///
    /// One implementation, called by both the producer (§4.5) and
    /// `Features::verify` (§3.9 step 4) — a second one that happened to agree
    /// would be two rules, and the whole point of verifying a derived field
    /// is that the check is not a copy of the computation.
    ///
    /// # This is the single-exit McCabe number
    ///
    /// It **under-reports a multi-exit function by `returns − 1`**, and every
    /// consumer of `cyclomatic` should know that. McCabe's construction adds
    /// a virtual exit node with an edge from each returning block, giving
    /// `E − N + R + 1`; §4.5.1's form is that with `R = 1`. A function with
    /// one decision and two exits — a conditional that `ret`s on one side and
    /// tail-calls on the other, which is ordinary compiler output — reports
    /// 1 where "decisions + 1" is 2.
    ///
    /// This is deliberate rather than a defect to route around: the formula
    /// is normative (§4.5.1), it is what `verify()` enforces, and a producer
    /// that quietly used `E − N + R + 1` would turn that check into a
    /// tautology. A consumer that wants a decision count should read
    /// `Function::branch_count`, which is exact. Changing the formula is an
    /// `ANALYSIS_VERSION` event and has to move `verify()` in the same
    /// commit (§4.5.1 records the same thing).
    ///
    /// The subtraction is done in `i64`: `cfg_edges` and `basic_blocks` are
    /// independent `u32`s in a sidecar that may have arrived from anywhere,
    /// so `0 − 4_294_967_295 + 2` has to be a number rather than a panic
    /// (§9.6). The `max(1)` is §4.5.1's, and it is what makes the formula
    /// total: a single-block function has `0 − 1 + 2 = 1`, and a
    /// hand-crafted sidecar claiming more blocks than edges cannot report a
    /// complexity below 1.
    #[must_use]
    pub fn cyclomatic_for(cfg_edges: u32, basic_blocks: u32) -> u32 {
        (i64::from(cfg_edges) - i64::from(basic_blocks) + 2)
            .max(1)
            .try_into()
            .unwrap_or(u32::MAX)
    }

    /// Canonical range order (§3.9): (start VA asc), with length as the
    /// totality tie-break (coalescing makes equal starts impossible).
    #[must_use]
    pub fn range_cmp(left: &(u64, u64), right: &(u64, u64)) -> Ordering {
        left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1))
    }

    /// Pack an opcode-class mixture into `opclass_mix_b64`.
    #[must_use]
    pub fn encode_opclass_mix(mix: &[u32; OPCLASS_COUNT]) -> String {
        codec::encode_u32_le(mix)
    }

    /// Unpack `opclass_mix_b64` (§14.2 order).
    ///
    /// # Errors
    /// [`CodecError`] if the field is not base64 of exactly 16 LE `u32`s.
    pub fn opclass_mix(&self) -> Result<Vec<u32>, CodecError> {
        codec::decode_u32_le_exact(
            "code.functions[].opclass_mix_b64",
            &self.opclass_mix_b64,
            OPCLASS_COUNT,
        )
    }

    /// The function's dominant opcode class: argmax of the mixture, ties
    /// resolving to the lower index — the shared rule behind the mandala's
    /// ring-4 arc color (§7.2.4) and the tapestry's opclass tint (§7.3.5).
    ///
    /// `None` when the function decoded no instructions of any class.
    ///
    /// # Errors
    /// [`CodecError`] if `opclass_mix_b64` does not decode.
    pub fn dominant_opclass(&self) -> Result<Option<OpClass>, CodecError> {
        let mix = self.opclass_mix()?;
        let mut best: Option<(usize, u32)> = None;
        for (index, &count) in mix.iter().enumerate() {
            if count > 0 && best.is_none_or(|(_, best_count)| count > best_count) {
                best = Some((index, count));
            }
        }
        Ok(best.and_then(|(index, _)| OpClass::from_index(index)))
    }

    /// `norm_hash` as raw bytes — the shared currency of the fingerprint, the
    /// sketch's lane inputs (§5.5) and `exeviz diff` (§8.2).
    ///
    /// `None` when the field is not 32 canonical lower-case hex characters,
    /// which `Features::verify` refuses to produce.
    #[must_use]
    pub fn norm_hash_bytes(&self) -> Option<[u8; 16]> {
        codec::decode_lower_hex::<16>(&self.norm_hash)
    }

    /// Sum of range lengths — an upper bound on `claimed_len`, which may be
    /// smaller when a capped range spans a coalesced gap (§4.4.5).
    #[must_use]
    pub fn ranges_total_len(&self) -> u64 {
        self.ranges
            .iter()
            .map(|&(_, len)| len)
            .fold(0u64, u64::saturating_add)
    }
}

/// How a function was discovered (§3.5). The first ten are canonical phase 1
/// (§4.4.2); `PrologueScan` is phase 2 (§4.4.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Discovery {
    /// `.symtab` / COFF function symbol.
    Symbol,
    /// `.dynsym` function symbol.
    DynSymbol,
    /// Export table entry.
    Export,
    /// Reached by recursive descent from the entry point.
    EntryDescent,
    /// Reached as a direct `call` target.
    CallTarget,
    /// PE x64 `.pdata` / `RUNTIME_FUNCTION`.
    Pdata,
    /// ELF `.eh_frame` FDE start address.
    EhFrame,
    /// `.init_array` / `.ctors` entry.
    InitArray,
    /// `.fini_array` entry.
    FiniArray,
    /// PE TLS callback.
    TlsCallback,
    /// Phase-2 prologue scan (§4.4.3) — `fingerprint_member = false`.
    PrologueScan,
}

/// One aggregated call relation (§3.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallEdge {
    /// Calling `Function::index`.
    pub from: u32,
    /// Callee.
    pub to: CallTarget,
    /// Aggregated call-site count.
    pub count: u32,
}

impl CallEdge {
    /// Canonical sort key (§3.9): (from asc, target-kind rank
    /// `Function` < `Import` < `Unknown`, target index asc), with `count` as
    /// the totality tie-break.
    ///
    /// §4.5.3 aggregates call sites into one record per `(from, to)` pair, so
    /// the tie-break never decides in a valid value — and `Features::verify`
    /// enforces that by rejecting a repeated pair, which would otherwise be
    /// double-counted by §3.9 step 3's aggregates.
    #[must_use]
    pub fn canonical_cmp(&self, other: &Self) -> Ordering {
        self.from
            .cmp(&other.from)
            .then_with(|| self.to.cmp(&other.to))
            .then_with(|| self.count.cmp(&other.count))
    }
}

/// A call edge's callee (§3.5).
///
/// The derived ordering *is* the §3.9 target rank: `Function` < `Import` <
/// `Unknown`, then target index ascending.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallTarget {
    /// A local function, by `Function::index`.
    Function(u32),
    /// An imported symbol, by `Import::index`.
    Import(u32),
    /// Indirect or unresolvable.
    Unknown,
}

/// One import thunk (§3.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Thunk {
    /// Thunk virtual address.
    pub va: u64,
    /// `Import::index` the thunk resolves to.
    pub import: u32,
    /// Thunk shape.
    pub kind: ThunkKind,
}

impl Thunk {
    /// Canonical sort key (§3.9): (va asc), with the remaining **value**
    /// fields (import, kind) as the totality tie-break — one VA can carry
    /// stubs for different imports in a malformed table, and two thunks that
    /// tie on all three are byte-identical, so their order cannot change the
    /// serialization.
    #[must_use]
    pub fn canonical_cmp(&self, other: &Self) -> Ordering {
        self.va
            .cmp(&other.va)
            .then_with(|| self.import.cmp(&other.import))
            .then_with(|| self.kind.cmp(&other.kind))
    }
}

/// Thunk shape (§3.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThunkKind {
    /// ELF PLT stub.
    Plt,
    /// PE IAT-referencing stub.
    Iat,
    /// A plain `jmp` stub to an import.
    JmpStub,
}

/// Per-span instruction-length statistics, one run per executable section
/// (§3.5). Feeds the mandala's ring-3 hatching (§7.2.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CodeTexture {
    /// Span width in bytes; always [`TEXTURE_SPAN_BYTES`] (256).
    pub span_bytes: u32,
    /// One run per executable section, sorted by section index (§3.9).
    pub runs: Vec<TextureRun>,
}

impl CodeTexture {
    /// No texture (no executable sections, or no Tier 2).
    #[must_use]
    pub fn empty() -> Self {
        CodeTexture {
            span_bytes: TEXTURE_SPAN_BYTES,
            runs: Vec::new(),
        }
    }
}

/// The spans of one executable section (§3.5).
///
/// An instruction is attributed to the span containing its **first byte**. All
/// three arrays provably fit `u16`: a 256-byte span holds at most 256 decoded
/// instructions, each at most 15 bytes, so `len_sum ≤ 3,840` and
/// `len_sq_sum ≤ 57,600` — see [`TEXTURE_MAX_LEN_SQ_SUM`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextureRun {
    /// `Section::index` this run covers.
    pub section: u32,
    /// Section VA; span `s` covers `[start_va + 256·s, start_va + 256·(s+1))`.
    pub start_va: u64,
    /// Number of spans: `ceil(min(vsize, file_size) / 256)`.
    pub count: u32,
    /// base64(count × LE u16): instructions whose first byte lands in the span.
    pub instr_count_b64: String,
    /// base64(count × LE u16): Σ instruction length.
    pub len_sum_b64: String,
    /// base64(count × LE u16): Σ instruction length².
    pub len_sq_sum_b64: String,
}

impl TextureRun {
    /// Canonical sort key (§3.9): (section asc), with the remaining **value**
    /// fields as the totality tie-break. There is exactly one run per
    /// executable section — `Features::verify` rejects a repeated `section` —
    /// so nothing after the first component decides in a valid value.
    #[must_use]
    pub fn canonical_cmp(&self, other: &Self) -> Ordering {
        self.section
            .cmp(&other.section)
            .then_with(|| self.start_va.cmp(&other.start_va))
            .then_with(|| self.count.cmp(&other.count))
            .then_with(|| self.instr_count_b64.cmp(&other.instr_count_b64))
            .then_with(|| self.len_sum_b64.cmp(&other.len_sum_b64))
            .then_with(|| self.len_sq_sum_b64.cmp(&other.len_sq_sum_b64))
    }

    /// Span count for a section: `ceil(min(vsize, file_size) / 256)` (§3.5).
    #[must_use]
    pub fn span_count_for(mapped_len: u64) -> u32 {
        u32::try_from(mapped_len.div_ceil(u64::from(TEXTURE_SPAN_BYTES))).unwrap_or(u32::MAX)
    }

    /// Pack one run's three arrays.
    ///
    /// # Panics
    /// In debug builds, if any value exceeds the §3.5 bounds
    /// (`instr_count ≤ 256`, `len_sum ≤ 3,840`, `len_sq_sum ≤ 57,600`) or the
    /// three slices differ in length — each would mean the producer attributed
    /// instructions to the wrong span.
    #[must_use]
    pub fn from_spans(
        section: u32,
        start_va: u64,
        instr_count: &[u16],
        len_sum: &[u16],
        len_sq_sum: &[u16],
    ) -> Self {
        debug_assert_eq!(
            instr_count.len(),
            len_sum.len(),
            "texture arrays must agree in length"
        );
        debug_assert_eq!(
            instr_count.len(),
            len_sq_sum.len(),
            "texture arrays must agree in length"
        );
        debug_assert!(
            instr_count
                .iter()
                .all(|&c| u32::from(c) <= TEXTURE_MAX_INSTR_PER_SPAN),
            "a 256-byte span holds at most 256 instructions (§3.5)"
        );
        debug_assert!(
            len_sum.iter().all(|&s| u32::from(s) <= TEXTURE_MAX_LEN_SUM),
            "len_sum ≤ 256 × 15 (§3.5)"
        );
        debug_assert!(
            len_sq_sum
                .iter()
                .all(|&s| u32::from(s) <= TEXTURE_MAX_LEN_SQ_SUM),
            "len_sq_sum ≤ 256 × 225 (§3.5)"
        );
        TextureRun {
            section,
            start_va,
            count: u32::try_from(instr_count.len()).unwrap_or(u32::MAX),
            instr_count_b64: codec::encode_u16_le(instr_count),
            len_sum_b64: codec::encode_u16_le(len_sum),
            len_sq_sum_b64: codec::encode_u16_le(len_sq_sum),
        }
    }

    /// Per-span instruction counts.
    ///
    /// # Errors
    /// [`CodecError`] if the field is not base64 of exactly `count` LE `u16`s.
    pub fn instr_counts(&self) -> Result<Vec<u16>, CodecError> {
        self.decode("code.texture.runs[].instr_count_b64", &self.instr_count_b64)
    }

    /// Per-span Σ instruction length.
    ///
    /// # Errors
    /// [`CodecError`] if the field is not base64 of exactly `count` LE `u16`s.
    pub fn len_sums(&self) -> Result<Vec<u16>, CodecError> {
        self.decode("code.texture.runs[].len_sum_b64", &self.len_sum_b64)
    }

    /// Per-span Σ instruction length².
    ///
    /// # Errors
    /// [`CodecError`] if the field is not base64 of exactly `count` LE `u16`s.
    pub fn len_sq_sums(&self) -> Result<Vec<u16>, CodecError> {
        self.decode("code.texture.runs[].len_sq_sum_b64", &self.len_sq_sum_b64)
    }

    /// Start VA of span `index` within this run: `start_va + 256·index`.
    ///
    /// `None` on overflow, which only a hand-edited sidecar can reach (a
    /// `start_va` near `u64::MAX`) — an input error (§8.3), not a panic.
    #[must_use]
    pub fn span_start_va(&self, index: u32) -> Option<u64> {
        u64::from(index)
            .checked_mul(u64::from(TEXTURE_SPAN_BYTES))
            .and_then(|offset| self.start_va.checked_add(offset))
    }

    fn decode(&self, field: &'static str, text: &str) -> Result<Vec<u16>, CodecError> {
        codec::decode_u16_le_exact(field, text, self.count as usize)
    }
}

/// The 16 opcode classes of §14.2.
///
/// Discriminants are positions in `Function::opclass_mix_b64` and in
/// `CodeFeatures::opclass_totals`, so this order is on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum OpClass {
    /// add/sub/inc/dec/cmp.
    Arith = 0,
    /// and/or/xor/not/test.
    Logic = 1,
    /// shl/shr/rol/….
    Shift = 2,
    /// mul/div and friends.
    MulDiv = 3,
    /// mov/lea/movzx/….
    Mov = 4,
    /// push/pop.
    Stack = 5,
    /// Conditional branches.
    CondBranch = 6,
    /// Unconditional jumps.
    Jump = 7,
    /// Calls.
    Call = 8,
    /// Returns.
    Ret = 9,
    /// Integer SIMD.
    SimdInt = 10,
    /// Floating-point SIMD.
    SimdFp = 11,
    /// AES-NI, SHA-NI, PCLMUL.
    Crypto = 12,
    /// Privileged, syscall, cpuid, in/out.
    System = 13,
    /// nop, multi-byte nop, int3 pads.
    Nop = 14,
    /// Everything else.
    Other = 15,
}

impl OpClass {
    /// Every class, in discriminant order (§14.2).
    pub const ALL: [OpClass; 16] = [
        OpClass::Arith,
        OpClass::Logic,
        OpClass::Shift,
        OpClass::MulDiv,
        OpClass::Mov,
        OpClass::Stack,
        OpClass::CondBranch,
        OpClass::Jump,
        OpClass::Call,
        OpClass::Ret,
        OpClass::SimdInt,
        OpClass::SimdFp,
        OpClass::Crypto,
        OpClass::System,
        OpClass::Nop,
        OpClass::Other,
    ];

    /// Position in the mixture array.
    #[must_use]
    pub fn index(self) -> usize {
        self as usize
    }

    /// Class at `index`; `None` outside 0..=15.
    #[must_use]
    pub fn from_index(index: usize) -> Option<Self> {
        OpClass::ALL.get(index).copied()
    }

    /// Stable lower-case name, for diagnostics.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            OpClass::Arith => "arith",
            OpClass::Logic => "logic",
            OpClass::Shift => "shift",
            OpClass::MulDiv => "mul_div",
            OpClass::Mov => "mov",
            OpClass::Stack => "stack",
            OpClass::CondBranch => "cond_branch",
            OpClass::Jump => "jump",
            OpClass::Call => "call",
            OpClass::Ret => "ret",
            OpClass::SimdInt => "simd_int",
            OpClass::SimdFp => "simd_fp",
            OpClass::Crypto => "crypto",
            OpClass::System => "system",
            OpClass::Nop => "nop",
            OpClass::Other => "other",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::limits::INSTR_LEN_HIST_LEN;

    fn function(entry_va: u64, index: u32) -> Function {
        Function {
            index,
            entry_va,
            ranges: vec![(entry_va, 16)],
            claimed_len: 16,
            name: None,
            discovery: Discovery::EntryDescent,
            fingerprint_member: true,
            norm_hash: "0".repeat(32),
            instr_count: 4,
            basic_blocks: 1,
            cfg_edges: 0,
            cyclomatic: 1,
            loop_depth_max: 0,
            branch_count: 0,
            opclass_mix_b64: Function::encode_opclass_mix(&[0; OPCLASS_COUNT]),
            len_hist: [0; INSTR_LEN_HIST_LEN],
            callees_out: 0,
            callers_in: 0,
        }
    }

    #[test]
    fn opclass_mix_round_trip_and_argmax() {
        let mut mix = [0u32; OPCLASS_COUNT];
        mix[OpClass::Mov.index()] = 40;
        mix[OpClass::Arith.index()] = 40; // tie → lower index wins
        mix[OpClass::Crypto.index()] = 7;
        let mut func = function(0x1000, 0);
        func.opclass_mix_b64 = Function::encode_opclass_mix(&mix);
        assert_eq!(func.opclass_mix().unwrap(), mix.to_vec());
        // 16 × LE u32 = 64 bytes → 88 base64 chars, as §12.4's arithmetic assumes.
        assert_eq!(func.opclass_mix_b64.len(), 88);
        assert_eq!(func.dominant_opclass().unwrap(), Some(OpClass::Arith));
        // An all-zero mixture has no dominant class.
        let empty = function(0x2000, 1);
        assert_eq!(empty.dominant_opclass().unwrap(), None);
    }

    #[test]
    fn call_target_order_is_the_documented_rank() {
        let mut targets = [
            CallTarget::Unknown,
            CallTarget::Import(0),
            CallTarget::Function(7),
            CallTarget::Function(1),
            CallTarget::Import(3),
        ];
        targets.sort_unstable();
        assert_eq!(
            targets,
            [
                CallTarget::Function(1),
                CallTarget::Function(7),
                CallTarget::Import(0),
                CallTarget::Import(3),
                CallTarget::Unknown,
            ]
        );
    }

    #[test]
    fn texture_bounds_fit_u16() {
        // §3.5's proof, restated as arithmetic rather than prose.
        assert_eq!(TEXTURE_MAX_INSTR_PER_SPAN, TEXTURE_SPAN_BYTES);
        assert_eq!(TEXTURE_MAX_LEN_SUM, 256 * 15);
        assert_eq!(TEXTURE_MAX_LEN_SQ_SUM, 256 * 225);
        assert!(TEXTURE_MAX_LEN_SQ_SUM < u32::from(u16::MAX));
    }

    #[test]
    fn texture_run_round_trip() {
        let run =
            TextureRun::from_spans(3, 0x1000, &[0, 256, 12], &[0, 256, 180], &[0, 256, 2_700]);
        assert_eq!(run.count, 3);
        assert_eq!(run.instr_counts().unwrap(), vec![0, 256, 12]);
        assert_eq!(run.len_sums().unwrap(), vec![0, 256, 180]);
        assert_eq!(run.len_sq_sums().unwrap(), vec![0, 256, 2_700]);
        assert_eq!(run.span_start_va(2), Some(0x1200));
        let far = TextureRun {
            start_va: u64::MAX - 8,
            ..run.clone()
        };
        assert_eq!(
            far.span_start_va(1),
            None,
            "overflow is an input error, not a panic"
        );
        // A `count` that disagrees with the payload is a decode error, not a
        // silent truncation.
        let mut broken = run.clone();
        broken.count = 4;
        assert!(matches!(
            broken.instr_counts(),
            Err(CodecError::Length {
                expected: 4,
                found: 3,
                ..
            })
        ));
    }

    #[test]
    fn span_count_rule() {
        assert_eq!(TextureRun::span_count_for(0), 0);
        assert_eq!(TextureRun::span_count_for(1), 1);
        assert_eq!(TextureRun::span_count_for(256), 1);
        assert_eq!(TextureRun::span_count_for(257), 2);
    }

    #[test]
    fn functions_sort_by_entry_va() {
        let mut functions = [
            function(0x2000, 0),
            function(0x1000, 1),
            function(0x1800, 2),
        ];
        functions.sort_by(Function::canonical_cmp);
        assert_eq!(
            functions.iter().map(|f| f.entry_va).collect::<Vec<_>>(),
            [0x1000, 0x1800, 0x2000]
        );
    }

    #[test]
    fn opclass_table_is_sixteen_wide_and_indexed_in_order() {
        assert_eq!(OpClass::ALL.len(), OPCLASS_COUNT);
        for (index, class) in OpClass::ALL.iter().enumerate() {
            assert_eq!(class.index(), index);
            assert_eq!(OpClass::from_index(index), Some(*class));
        }
        assert_eq!(OpClass::from_index(16), None);
    }
}
