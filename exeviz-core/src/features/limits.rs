//! Schema caps, quantization scales, and the deterministic size rules
//! (design §3, §4.1–§4.8, §10 mechanism 10).
//!
//! These dimensions are bounded by a **constant** here, each with a documented
//! total-order selection rule (§10 mechanism 10): sections, imports, exports,
//! thunks, segments, functions, function ranges, call edges, warnings, the
//! string sample, and every name. The constants live here so that the producer
//! (which may select more cleverly), `finalize()` (which applies each cap as a
//! safety net) and [`Features::verify`](crate::features::Features::verify)
//! (which enforces the resulting bound) cannot drift apart.
//!
//! One dimension is bounded by something other than a constant, and saying so is
//! more useful than a blanket claim: **class-map runs** are bounded by
//! `file_size` alone, because the map is gap-free (§3.4) — a pathological input
//! whose byte class alternates every byte yields one run per byte at ~6.7
//! encoded bytes each. No cap can be applied without breaking coverage, so this
//! is the one sidecar term that scales with the input (§12.4).
//!
//! A note on what a format's own field width proves, since this cost a round:
//! nothing, unless the format has no escape. ELF's `e_phnum` is a `u16` with a
//! `PN_XNUM` escape into a `u32`, so [`MAX_SEGMENTS`] carries a truncation like
//! every other cap rather than restating a bound that is not there.
//!
//! The quantization constants live here for the same reason the caps do:
//! invariant B2 (§2.2) says every measured quantity is an integer, and the
//! scale that made it one is part of the schema.

use crate::features::ByteClass;

// --- collection caps (§4.1, §4.4.5, §4.5.3, §4.7) ---------------------------

/// Maximum sections carried; the parser truncates to the first 4,096 in table
/// order *before* the §3.9 sort and emits `SectionCountCapReached` (§4.1).
pub const MAX_SECTIONS: usize = 4_096;

/// Maximum segments carried (§3.3); selection is (va asc, file_off asc,
/// raw_kind asc), keep the first, emit `SegmentCountCapReached`.
///
/// `e_phnum` being a `u16` is *not* the bound it appears to be: ELF's
/// `PN_XNUM` escape puts the real program-header count in section 0's
/// `sh_info`, which is a `u32`, and `object` 0.39 — the reader this workspace
/// pins — implements it. 65,537 program headers fit in a 3.5 MB file, so this
/// cap is reachable from a crafted input and needs a truncation behind it like
/// every other list. Real containers stay far below: a handful of segments is
/// normal and a few dozen is a lot.
pub const MAX_SEGMENTS: usize = 65_536;

/// Maximum imports carried (§3.3). The container's import table scales with
/// the input, so without this the sidecar does too — at ~570 bytes per record
/// once names reach [`SYMBOL_NAME_MAX_BYTES`], which is the largest per-record
/// cost in the container tier. Selection is the canonical order itself:
/// (library asc, symbol asc), keep the first `MAX_IMPORTS`, emit
/// `ImportCountCapReached`.
pub const MAX_IMPORTS: usize = 65_536;

/// Maximum exports carried (§3.3); selection is (va asc, name asc), keep the
/// first, emit `ExportCountCapReached`. Real export tables are the largest of
/// the three container lists — `librustc_driver` defines ~19,600 symbols — so
/// the cap sits well above measured reality.
pub const MAX_EXPORTS: usize = 65_536;

/// Maximum thunks carried (§3.5); selection is (va asc), keep the first, emit
/// `ThunkCountCapReached`. Thunk count tracks import count in practice, so
/// this shares [`MAX_IMPORTS`]'s bound.
pub const MAX_THUNKS: usize = 65_536;

/// Maximum warnings carried (§3.7); selection is canonical order (code rank,
/// detail), keep the first, emit `WarningCountCapReached`.
///
/// Four times [`MAX_SECTIONS`], because the per-section warning classes of
/// §4.1 are what make the list long in practice — a producer that would still
/// exceed it should aggregate, as §4.4.2 already does for `DecodeErrors`.
pub const MAX_WARNINGS: usize = 16_384;

/// Maximum discovered functions; exceeding it sets `BudgetExhausted` and
/// `DiscoveryProvenance::decode_budget_hit` (§4.4.2).
pub const MAX_FUNCTIONS: usize = 65_536;

/// Maximum decoded instructions across a whole run (§4.4.2). Not a schema
/// bound — it is the budget that keeps `MAX_FUNCTIONS` reachable only in
/// theory — but it belongs with the other caps.
pub const MAX_DECODED_INSTRUCTIONS: u64 = 1_048_576;

/// Maximum ranges per function after coalescing; the smallest-gap merge rule
/// of §4.4.5 reduces to this cap and emits `FunctionRangeCapReached`.
pub const MAX_FUNCTION_RANGES: usize = 64;

/// Analysis-side call-edge cap (§4.5.3). Selection is (count desc, from asc,
/// target rank/index asc); overflow emits `EdgeCapReached`. Distinct from the
/// render-side chord cap, which is reported in PNG `tEXt` (§7.2.5).
pub const MAX_CALL_EDGES: usize = 262_144;

/// Maximum entries in [`StringSample::sample`](crate::features::StringSample)
/// (§3.3, §4.7); selection is (len desc, file_off asc).
pub const MAX_STRING_SAMPLE: usize = 512;

/// `StringRef::text` is truncated to this many bytes, with non-ASCII escaped
/// `\xNN` (§3.3, §4.7).
pub const STRING_TEXT_MAX_BYTES: usize = 64;

/// Longest name the schema carries for a symbol-ish string (§3.3, §3.5,
/// §10 mechanism 10): `Section::name`, `Import::library`, `Import::symbol`,
/// `Export::name`, `Function::name`, `InputInfo::filename`, `Warning::detail`.
///
/// Names are the schema's only dimension that does not scale with a counted
/// collection, and they come straight from the input: mangled C++/Rust symbols
/// routinely reach tens of KB and a hostile `.strtab` or `.shstrtab` is
/// unbounded, so 65,536 functions × a 64 KiB name would be 4 GiB of sidecar
/// and "bounded by construction" (§12.4) would stop being true. Producers
/// apply the cap with [`truncate_middle`](crate::features::truncate_middle),
/// the same middle-truncation shape §7.2.7 uses for mandala labels; 256 bytes
/// clears every real mangled name we have measured while bounding the
/// pathological one.
pub const SYMBOL_NAME_MAX_BYTES: usize = 256;

/// Minimum run length for a detected string (§3.3): ASCII ≥ 6 printable
/// characters, UTF-16LE ≥ 6 units.
pub const STRING_MIN_CHARS: usize = 6;

// --- byte tier (§3.4, §4.2, §4.3) -------------------------------------------

/// Entropy quantization scale: `Features` stores entropy in units of 1/512
/// bit, so `values_q = round(bits × 512)` (§2.2, §3.4).
pub const ENTROPY_Q_SCALE: u32 = 512;

/// Maximum quantized entropy: 8 bits × 512 (§3.3, §3.4).
pub const ENTROPY_Q_MAX: u16 = 4_096;

/// `ByteClass::HighEntropy` threshold: 7.2 bits × 512 (§3.6, §4.6 item 7).
pub const HIGH_ENTROPY_Q: u16 = 3_686;

// --- packer heuristic (§4.9) -------------------------------------------------

/// §4.9 signal (a)'s entropy threshold: 7.0 bits × 512.
///
/// Deliberately **not** [`HIGH_ENTROPY_Q`]: §3.6's class threshold is 7.2 bits
/// and §4.9's packer signal is 7.0, and the two are different questions — one
/// asks "does this byte look like compressed data", the other "does this
/// *image* look packed". Sharing a constant would silently couple a
/// classification tweak to the heuristic.
pub const PACKER_ENTROPY_Q: u16 = 3_584;

/// §4.9 signal (a)'s share of mapped bytes, in percent.
pub const PACKER_HIGH_ENTROPY_PERCENT: u128 = 60;

/// §4.9 signal (b): fewer than this many imports is a signal.
pub const PACKER_MIN_IMPORTS: usize = 5;

/// §4.9's rule: at least this many of the four signals must fire.
pub const PACKER_SIGNALS_REQUIRED: usize = 2;

/// Smallest entropy window (§3.4). A file below this size is one window.
pub const ENTROPY_WINDOW_MIN: u32 = 256;

/// Largest entropy window (§3.4).
pub const ENTROPY_WINDOW_MAX: u32 = 65_536;

/// The window-count target that the §3.4 window-size rule aims for:
/// `W = clamp(next_pow2(ceil(file_size / 4096)), 256, 65536)`.
pub const ENTROPY_WINDOW_TARGET_COUNT: u64 = 4_096;

/// Smallest byte-value-curve window (§3.4.1). A file below this size is one
/// window.
pub const VALUE_WINDOW_MIN: u32 = 16;

/// The window-count target of §3.4.1's rule
/// `W_v = max(16, next_pow2(ceil(file_size / 65_536)))`.
///
/// There is deliberately **no** upper clamp on `W_v` (§3.4.1): a clamp bounds
/// the window size and lets the window *count* grow without bound, which is
/// the opposite of what this field needs. Uncapped, the count is
/// [`MAX_VALUE_WINDOWS`] for every input that exists, so the packed field is
/// bounded by [`VALUE_CURVE_MAX_BASE64_BYTES`].
pub const VALUE_WINDOW_TARGET_COUNT: u64 = 65_536;

/// The largest window count §3.4.1's rule can produce, and therefore the bound
/// the whole field rests on.
///
/// `ceil(size / W_v) ≤ 65,536` **for every size at or below 128 TiB** —
/// because `W_v` is `next_pow2(ceil(size / 65_536))` with no ceiling, so
/// doubling the input doubles the window rather than the count. Above 128 TiB
/// the rule asks for a window wider than the `u32` schema field and
/// [`VALUE_WINDOW_MAX`] takes over, at which point the count does start to
/// grow: that boundary is stated there rather than left to contradict this
/// one. Verified over 1 byte … 1 TiB by
/// `value_curve_is_bounded_from_one_byte_to_a_tebibyte`.
pub const MAX_VALUE_WINDOWS: u64 = 65_536;

/// The largest `W_v` the `u32` schema field can carry: the greatest power of
/// two below `u32::MAX`.
///
/// This is a *representational* saturation, not §3.4.1's absent clamp. It
/// binds only above 128 TiB (`2^47` bytes), where the rule would ask for a
/// window of `2^32`; every input at or below that size keeps the
/// [`MAX_VALUE_WINDOWS`] bound, which is four hundred times the 1 TiB §3.4.1's
/// arithmetic was verified to.
pub const VALUE_WINDOW_MAX: u32 = 1 << 31;

/// Bytes per packed value-curve window: `u8` mean ‖ `u8` mad2 (§3.4.1).
pub const VALUE_PAIR_BYTES: usize = 2;

/// The raw ceiling of `ValueCurve::values_b64`: 65,536 windows × 2 bytes
/// (§3.4.1, §12.4).
pub const VALUE_CURVE_MAX_RAW_BYTES: usize = MAX_VALUE_WINDOWS as usize * VALUE_PAIR_BYTES;

/// The encoded ceiling of `ValueCurve::values_b64`: base64 of
/// [`VALUE_CURVE_MAX_RAW_BYTES`], which is 174,764 characters — "under 175 KB,
/// always" (§3.4.1, §12.4).
pub const VALUE_CURVE_MAX_BASE64_BYTES: usize = VALUE_CURVE_MAX_RAW_BYTES.div_ceil(3) * 4;

/// Cells in the dense digram grid: 256 × 256 (§3.4).
pub const DIGRAM_CELLS: usize = 65_536;

/// Maximum sampled trigram points; the stride rule
/// `max(1, ceil((file_size − 2) / 262_144))` enforces it (§3.4).
pub const MAX_TRIGRAM_POINTS: u64 = 262_144;

/// Number of byte classes (§3.6). Also the width of `Section::class_tally`.
pub const BYTE_CLASS_COUNT: usize = ByteClass::ALL.len();

// --- relocation density (§3.3) ----------------------------------------------

/// Starting relocation bucket size, doubled until the bucket count fits
/// [`MAX_RELOC_BUCKETS`] (§3.3).
pub const RELOC_BUCKET_MIN_BYTES: u64 = 4_096;

/// Maximum relocation buckets; `bucket_bytes` doubles until the VA span fits
/// (§3.3). `u64` bucket sizes are what make the doubling terminate for hostile
/// VA spans.
pub const MAX_RELOC_BUCKETS: u64 = 65_536;

// --- code tier (§3.5, §14.2) ------------------------------------------------

/// Bytes per `CodeTexture` span (§3.5).
pub const TEXTURE_SPAN_BYTES: u32 = 256;

/// Most instructions a 256-byte span can hold — one per byte (§3.5). Together
/// with the two bounds below this is §3.5's proof that all three `TextureRun`
/// arrays fit `u16`; the producer asserts them in debug builds (§11.8).
pub const TEXTURE_MAX_INSTR_PER_SPAN: u32 = TEXTURE_SPAN_BYTES;

/// Largest `len_sum` a span can reach: 256 instructions × 15 bytes (§3.5).
pub const TEXTURE_MAX_LEN_SUM: u32 = TEXTURE_MAX_INSTR_PER_SPAN * INSTR_LEN_MAX;

/// Largest `len_sq_sum` a span can reach: 256 × 15² = 57,600 < 65,536 (§3.5).
pub const TEXTURE_MAX_LEN_SQ_SUM: u32 = TEXTURE_MAX_INSTR_PER_SPAN * INSTR_LEN_MAX * INSTR_LEN_MAX;

/// Number of opcode classes (§3.5, §14.2).
pub const OPCLASS_COUNT: usize = 16;

/// Instruction-length histogram width: x86 lengths 1..=15 (§3.5).
pub const INSTR_LEN_HIST_LEN: usize = 15;

/// Maximum x86 instruction length in bytes (§3.5).
pub const INSTR_LEN_MAX: u32 = 15;

// --- identity (§3.2, §5) -----------------------------------------------------

/// MinHash sketch lanes (§5.5).
pub const SKETCH_LANES: usize = 8;

/// Hex characters in a BLAKE3-256 fingerprint or file hash (§3.1, §3.2).
pub const FINGERPRINT_HEX_LEN: usize = 64;

/// Hex characters in a per-function `norm_hash` — the first 16 bytes of a
/// BLAKE3 digest (§3.5, §5.3).
pub const NORM_HASH_HEX_LEN: usize = 32;
