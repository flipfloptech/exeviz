//! Container-derived features (design §3.3) — sections, segments, imports,
//! exports, relocation density, and the string sample.
//!
//! Producers live in PR 2 (`object`-based parsing, §4.1) and PR 7 (strings,
//! §4.7); this module owns the types, their canonical sort keys (§3.9), and
//! the integer geometry that both tiers depend on — most importantly the
//! section-based VA↔file-offset translation of §4.8, which is how VA-native
//! overlays land on the file-addressed tapestry and how file-offset entropy
//! windows land on the VA-addressed mandala.

use core::cmp::Ordering;

use serde::{Deserialize, Serialize};

use crate::features::codec::{self, CodecError};
use crate::features::limits::{
    MAX_IMPORTS, MAX_RELOC_BUCKETS, RELOC_BUCKET_MIN_BYTES, SYMBOL_NAME_MAX_BYTES,
};
use crate::features::truncate_middle;

/// `Section::perms` / `Segment::perms` bit 2 — readable (§3.3).
pub const PERM_R: u8 = 0b100;
/// `Section::perms` / `Segment::perms` bit 1 — writable (§3.3).
pub const PERM_W: u8 = 0b010;
/// `Section::perms` / `Segment::perms` bit 0 — executable (§3.3).
pub const PERM_X: u8 = 0b001;

/// Everything the container parser contributes (§3.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Container {
    /// Sorted (va asc, file_off asc, name asc bytewise); indices assigned in
    /// `finalize()` (§3.9).
    pub sections: Vec<Section>,
    /// Sorted (va asc, file_off asc, raw_kind asc) (§3.9).
    pub segments: Vec<Segment>,
    /// Sorted (library asc bytewise, symbol asc bytewise) (§3.9).
    pub imports: Vec<Import>,
    /// Sorted (va asc, name asc bytewise) (§3.9).
    pub exports: Vec<Export>,
    /// Bucketed relocation counts (§3.3).
    pub relocs: RelocDensity,
    /// String totals plus the ≤ 512-entry sample (§3.3).
    pub strings: StringSample,
}

impl Container {
    /// The `lib!symbol` display strings, one per canonical import, in
    /// canonical *pair* order — what `exeviz diff` compares (§8.2) and what
    /// §7.2.7's labels quote.
    ///
    /// Neither sorted nor deduplicated *as strings*: joining with `!` does not
    /// preserve order (`"a" < "a!b"` as libraries, yet `"a!z" > "a!b!c"` as
    /// strings) and two distinct imports can project onto one string. Both fall
    /// out of the list mirroring the sidecar record-for-record, which is the
    /// point of it. The fingerprint does **not** hash this — see
    /// [`Container::canonical_import_blob`], which frames the halves and so
    /// inherits neither property.
    ///
    /// **This is the identity input, and it is stage-order-independent.** §4
    /// computes the fingerprint before `finalize()` canonicalizes and merges
    /// imports, so hashing `imports` directly would hash strings the sidecar
    /// does not contain — two binaries with byte-identical `container.imports`
    /// could then carry different fingerprints, and `diff`'s import delta
    /// would not explain the difference. Calling this instead makes the two
    /// agree by construction: names are capped exactly as
    /// [`Import::qualified_name`] caps them, records that the cap made
    /// indistinguishable collapse, records past `MAX_IMPORTS` are dropped
    /// exactly as `finalize()` drops them, and the result is byte-identical
    /// before and after `finalize()`.
    ///
    /// The `lib!symbol` join is the *display* form — §5.2's tokens, §7.2.7's
    /// labels, §8.2's diff — and is knowingly lossy for a name containing `!`.
    /// [`Container::canonical_import_blob`] is what identity hashes, and it
    /// frames the two halves separately so it inherits no such ambiguity.
    #[must_use]
    pub fn canonical_import_strings(&self) -> Vec<String> {
        self.canonical_import_pairs()
            .into_iter()
            .map(|(library, symbol)| format!("{library}!{symbol}"))
            .collect()
    }

    /// The canonical `(library, symbol)` pairs behind
    /// [`Container::canonical_import_strings`] and
    /// [`Container::canonical_import_blob`], as the finished sidecar carries
    /// them.
    ///
    /// This mirrors `finalize()`'s import pipeline step for step — cap the
    /// names (§3.3), sort by `Import::canonical_cmp`, collapse records the cap
    /// made indistinguishable, then drop everything past `MAX_IMPORTS` — which
    /// is what makes the result the same before and after. Restating half of
    /// that pipeline is exactly how the count cap came to invalidate the
    /// guarantee once already.
    #[must_use]
    pub fn canonical_import_pairs(&self) -> Vec<(String, String)> {
        let mut pairs: Vec<(String, String)> = self
            .imports
            .iter()
            .map(|import| {
                (
                    truncate_middle(&import.library, SYMBOL_NAME_MAX_BYTES).into_owned(),
                    truncate_middle(&import.symbol, SYMBOL_NAME_MAX_BYTES).into_owned(),
                )
            })
            .collect();
        // Tuple order over the capped halves *is* `Import::canonical_cmp`
        // post-cap: (library asc, symbol asc), bytewise.
        pairs.sort_unstable();
        pairs.dedup();
        pairs.truncate(MAX_IMPORTS);
        pairs
    }

    /// The exact bytes §5.4 hashes for the import half of the fingerprint: for
    /// each canonical import in order, `LE u32 length ‖ library` followed by
    /// `LE u32 length ‖ symbol`.
    ///
    /// The framing is length-prefixed rather than separator-joined because no
    /// separator is safe here. An ELF `.dynstr` entry is a NUL-terminated byte
    /// string, so a symbol may legally contain **any** other byte — `\n` and
    /// `!` included — and a `'\n'`-joined list is then not injective:
    /// `{("a", "b"), ("c", "d")}` and `{("a", "b\nc!d")}` join to the same
    /// bytes and would hash to the same fingerprint. The two halves are framed
    /// separately for the same reason one level down: `lib!symbol` cannot tell
    /// `("a!b", "c")` from `("a", "b!c")`, and the fingerprint should not
    /// inherit an ambiguity the display form accepts. Eight bytes per import,
    /// in a hash nobody stores.
    ///
    /// Like [`Container::canonical_import_strings`], this is byte-identical
    /// before and after `finalize()`, cap included.
    #[must_use]
    pub fn canonical_import_blob(&self) -> Vec<u8> {
        let pairs = self.canonical_import_pairs();
        let mut blob = Vec::with_capacity(
            pairs
                .iter()
                .map(|(library, symbol)| library.len() + symbol.len() + 8)
                .sum(),
        );
        for (library, symbol) in pairs {
            for half in [library, symbol] {
                // Both halves are capped at `SYMBOL_NAME_MAX_BYTES`, so the
                // length always fits.
                debug_assert!(half.len() <= SYMBOL_NAME_MAX_BYTES);
                let length = u32::try_from(half.len()).unwrap_or(u32::MAX);
                blob.extend_from_slice(&length.to_le_bytes());
                blob.extend_from_slice(half.as_bytes());
            }
        }
        blob
    }

    /// The empty container that `--raw-salvage` produces (§4.10): no sections,
    /// segments, imports or exports, and the vacuous relocation density.
    #[must_use]
    pub fn empty() -> Self {
        Container {
            sections: Vec::new(),
            segments: Vec::new(),
            imports: Vec::new(),
            exports: Vec::new(),
            relocs: RelocDensity::empty(),
            strings: StringSample::empty(),
        }
    }
}

/// One section (§3.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Section {
    /// Assigned in `finalize()` after the sort (§3.9); every cross-reference
    /// (`TextureRun::section`) uses this value.
    pub index: u32,
    /// Section name as the container gives it, middle-truncated to
    /// [`SYMBOL_NAME_MAX_BYTES`](crate::features::limits::SYMBOL_NAME_MAX_BYTES)
    /// by the producer (§10 mechanism 10) — a hostile `.shstrtab` is
    /// unbounded.
    pub name: String,
    /// Coarse kind, for ring-1 coloring and classification precedence.
    pub kind: SectionKind,
    /// Virtual address.
    pub va: u64,
    /// Virtual size.
    pub vsize: u64,
    /// File offset of the section's bytes.
    pub file_off: u64,
    /// File size, clamped to the actual file size; clamping emits
    /// `WarningCode::SectionClamped` (§4.1).
    pub file_size: u64,
    /// Permission bits: [`PERM_R`] | [`PERM_W`] | [`PERM_X`].
    pub perms: u8,
    /// Entropy × 512 (0..=4096): the coverage-weighted mean of the
    /// `EntropyCurve` windows overlapping this section's file range — the same
    /// rule as §7.3.4, computed by
    /// [`EntropyCurve::mean_q`](crate::features::EntropyCurve::mean_q). There
    /// is no second entropy pass.
    ///
    /// **A section with no file bytes carries `0`.** `mean_q` has no answer
    /// over an empty range and returns `None`; the schema resolves that to
    /// zero, and `Features::verify` requires it. This is not an edge case —
    /// `.bss` is `SHT_NOBITS` on essentially every ELF, so a producer meets it
    /// on its first real binary.
    pub entropy_q: u16,
    /// Bytes per [`ByteClass`](crate::features::ByteClass) within this
    /// section's file range, indexed by class discriminant (§3.6).
    pub class_tally: [u64; 13],
}

impl Section {
    /// Canonical sort key (§3.9): (va asc, file_off asc, name asc bytewise).
    ///
    /// The design's key is partial — hostile containers do produce sections
    /// that share a VA, offset and name (§11.1's malformed corpus is built
    /// from exactly those) — so the remaining **value** fields extend it to a
    /// total order. They are values, not the element's provisional index:
    /// tie-breaking on the index would make the canonical form a function of
    /// how the producer happened to label its input rather than of the input,
    /// and two elements that tie here are byte-identical, so their relative
    /// order cannot change the serialization at all (§3.10, §10 mechanism 3).
    #[must_use]
    pub fn canonical_cmp(&self, other: &Self) -> Ordering {
        self.va
            .cmp(&other.va)
            .then_with(|| self.file_off.cmp(&other.file_off))
            .then_with(|| self.name.cmp(&other.name))
            .then_with(|| self.kind.cmp(&other.kind))
            .then_with(|| self.vsize.cmp(&other.vsize))
            .then_with(|| self.file_size.cmp(&other.file_size))
            .then_with(|| self.perms.cmp(&other.perms))
            .then_with(|| self.entropy_q.cmp(&other.entropy_q))
            .then_with(|| self.class_tally.cmp(&other.class_tally))
    }

    /// Bytes of this section that are backed by the file *and* mapped:
    /// `min(vsize, file_size)` (§4.8).
    #[must_use]
    pub fn mapped_len(&self) -> u64 {
        self.vsize.min(self.file_size)
    }

    /// The §4.8 VA→file-offset rule: `off = file_off + (va − va_base)`, valid
    /// only inside `[va, va + min(vsize, file_size))`.
    ///
    /// VAs backed by no file bytes (BSS) translate to nothing, which is why
    /// this returns `Option` rather than clamping. The addition is checked for
    /// the same reason the subtraction is: a hand-edited sidecar can place a
    /// section at `file_off = u64::MAX - 4`, and a renderer reading it must
    /// get an input error (§8.3), not an arithmetic panic in debug or a
    /// wrapped offset in release.
    #[must_use]
    pub fn va_to_file_off(&self, va: u64) -> Option<u64> {
        let delta = va.checked_sub(self.va)?;
        (delta < self.mapped_len()).then(|| self.file_off.checked_add(delta))?
    }

    /// The §4.8 file-offset→VA rule, the inverse of
    /// [`Section::va_to_file_off`] over the same mapped prefix.
    #[must_use]
    pub fn file_off_to_va(&self, file_off: u64) -> Option<u64> {
        let delta = file_off.checked_sub(self.file_off)?;
        (delta < self.mapped_len()).then(|| self.va.checked_add(delta))?
    }

    /// End of this section's file range, `file_off + file_size`, or `None` if
    /// that overflows — which `Features::verify` treats as a malformed range.
    #[must_use]
    pub fn file_range_end(&self) -> Option<u64> {
        self.file_off.checked_add(self.file_size)
    }

    /// True when the section carries the executable permission bit.
    #[must_use]
    pub fn is_executable(&self) -> bool {
        self.perms & PERM_X != 0
    }

    /// True when the section carries the writable permission bit.
    #[must_use]
    pub fn is_writable(&self) -> bool {
        self.perms & PERM_W != 0
    }

    /// True when the section carries the readable permission bit.
    #[must_use]
    pub fn is_readable(&self) -> bool {
        self.perms & PERM_R != 0
    }
}

/// Coarse section kind (§3.3). Thirteen variants, which coincidentally matches
/// [`ByteClass`](crate::features::ByteClass)'s count but corresponds to
/// nothing in it: the palette carries two independent anchor sets (§7.4.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SectionKind {
    /// Executable code.
    Code,
    /// Initialized writable data.
    Data,
    /// Read-only data.
    Rodata,
    /// Uninitialized data (no file bytes).
    Bss,
    /// Import directory / PLT-GOT machinery.
    ImportTable,
    /// Export directory.
    ExportTable,
    /// Relocation tables.
    Relocations,
    /// PE resources.
    Resources,
    /// DWARF/CodeView debug information.
    DebugInfo,
    /// Symbol tables.
    Symbols,
    /// String tables.
    Strings,
    /// Container headers and tables.
    Header,
    /// Anything else.
    Other,
}

/// One program header / PE section-characteristics entry (§3.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Segment {
    /// Assigned in `finalize()` after the sort (§3.9).
    pub index: u32,
    /// Coarse kind.
    pub kind: SegmentKind,
    /// ELF `p_type` / PE characteristics word, verbatim.
    pub raw_kind: u32,
    /// Virtual address.
    pub va: u64,
    /// Virtual size.
    pub vsize: u64,
    /// File offset.
    pub file_off: u64,
    /// File size, clamped like [`Section::file_size`].
    pub file_size: u64,
    /// Permission bits, encoded as in [`Section::perms`].
    pub perms: u8,
}

impl Segment {
    /// End of this segment's file range, `file_off + file_size`, or `None` if
    /// that overflows — §3.3 clamps a segment's file range exactly like a
    /// section's, and `Features::verify` holds it to that.
    #[must_use]
    pub fn file_range_end(&self) -> Option<u64> {
        self.file_off.checked_add(self.file_size)
    }

    /// Canonical sort key (§3.9): (va asc, file_off asc, raw_kind asc), with
    /// the remaining **value** fields as the totality tie-break — see
    /// [`Section::canonical_cmp`] for why the tie-break is values and never
    /// the provisional index.
    #[must_use]
    pub fn canonical_cmp(&self, other: &Self) -> Ordering {
        self.va
            .cmp(&other.va)
            .then_with(|| self.file_off.cmp(&other.file_off))
            .then_with(|| self.raw_kind.cmp(&other.raw_kind))
            .then_with(|| self.kind.cmp(&other.kind))
            .then_with(|| self.vsize.cmp(&other.vsize))
            .then_with(|| self.file_size.cmp(&other.file_size))
            .then_with(|| self.perms.cmp(&other.perms))
    }
}

/// Coarse segment kind (§3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SegmentKind {
    /// `PT_LOAD` / a mapped PE section.
    Load,
    /// `PT_DYNAMIC`.
    Dynamic,
    /// `PT_INTERP`.
    Interp,
    /// `PT_NOTE`.
    Note,
    /// `PT_TLS`.
    Tls,
    /// `PT_GNU_STACK`.
    GnuStack,
    /// `PT_GNU_RELRO`.
    GnuRelro,
    /// Anything else.
    Other,
}

/// One imported symbol (§3.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Import {
    /// Assigned in `finalize()` after the sort (§3.9); `Thunk::import` and
    /// `CallTarget::Import` reference it.
    pub index: u32,
    /// Lower-cased library name: PE DLL name, ELF `DT_NEEDED` match, or `""`
    /// when unresolvable. Middle-truncated to
    /// [`SYMBOL_NAME_MAX_BYTES`](crate::features::limits::SYMBOL_NAME_MAX_BYTES).
    ///
    /// `(library, symbol)` identifies the record: `Features::verify` requires
    /// the pair to be unique, since an `Import` aggregates all call sites to
    /// one imported symbol.
    pub library: String,
    /// Symbol name, case preserved, middle-truncated to
    /// [`SYMBOL_NAME_MAX_BYTES`](crate::features::limits::SYMBOL_NAME_MAX_BYTES).
    pub symbol: String,
    /// Aggregated call-graph in-degree from `CallEdge`: the **sum of
    /// `CallEdge::count`** over edges targeting this import — call-site
    /// volume, which is what §7.2.7's `log2(1 + call_count)` tick scaling
    /// wants. Recomputed by `finalize()` (§3.9 step 3); contrast
    /// `Function::callers_in`, which counts *distinct* edges.
    pub call_count: u32,
}

impl Import {
    /// Canonical sort key (§3.9): (library asc bytewise, symbol asc bytewise).
    ///
    /// This one is total on values without a tie-break, because
    /// `Features::verify` requires `(library, symbol)` to be **unique**: an
    /// `Import` is one record per imported symbol, carrying that symbol's
    /// aggregated in-degree, so a repeated pair is a producer that failed to
    /// aggregate. `call_count` deliberately does *not* participate — it is
    /// recomputed by `finalize()` after this sort (§3.9 step 3), so ordering
    /// by it would make the sort depend on a value the sort precedes.
    #[must_use]
    pub fn canonical_cmp(&self, other: &Self) -> Ordering {
        self.library
            .cmp(&other.library)
            .then_with(|| self.symbol.cmp(&other.symbol))
    }

    /// The canonical `lib!symbol` form used by fingerprint tokens (§5.2),
    /// mandala labels (§7.2.7) and `exeviz diff` (§8.2).
    ///
    /// Canonical means **capped**: both halves go through the §3.3 name cap, so
    /// this returns the same bytes whether it is called before `finalize()`
    /// applies the cap or after. That is what lets identity (§5.2, §5.4) be
    /// computed at its own stage — §4 runs the fingerprint before
    /// `finalize()` — and still quote exactly the strings the finished sidecar
    /// carries.
    #[must_use]
    pub fn qualified_name(&self) -> String {
        qualified_import_name(&self.library, &self.symbol)
    }
}

/// [`Import::qualified_name`] over a library and symbol that are not (yet) an
/// [`Import`] — §5.2's call-target token, quoted from the container parse.
///
/// The tokenizer holds a `ParsedImport`, not a schema record, and building a
/// throwaway `Import` per call site to ask it for its name would be an
/// allocation per import and a second place that knows the rule. The rule is
/// here: cap both halves with the §3.3 truncation, join with `!`.
#[must_use]
pub fn qualified_import_name(library: &str, symbol: &str) -> String {
    format!(
        "{}!{}",
        truncate_middle(library, SYMBOL_NAME_MAX_BYTES),
        truncate_middle(symbol, SYMBOL_NAME_MAX_BYTES)
    )
}

/// One exported symbol (§3.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Export {
    /// Export name, middle-truncated to
    /// [`SYMBOL_NAME_MAX_BYTES`](crate::features::limits::SYMBOL_NAME_MAX_BYTES).
    pub name: String,
    /// Virtual address.
    pub va: u64,
}

impl Export {
    /// Canonical sort key (§3.9): (va asc, name asc bytewise). Exports carry
    /// no index, and (va, name) determines the whole record, so this order is
    /// total on values.
    #[must_use]
    pub fn canonical_cmp(&self, other: &Self) -> Ordering {
        self.va
            .cmp(&other.va)
            .then_with(|| self.name.cmp(&other.name))
    }
}

/// Bucketed relocation density over the loaded VA span (§3.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelocDensity {
    /// Bucket width: 4096, doubled (power of two) until the bucket count is
    /// ≤ 65,536. `u64` so the doubling terminates even for hostile VA spans —
    /// sections near 0 and near 2^63 need `bucket_bytes ≈ 2^48`.
    pub bucket_bytes: u64,
    /// Lowest loaded VA.
    pub base_va: u64,
    /// base64(LE u16 per bucket), saturating counts.
    pub counts_b64: String,
    /// Total relocations, unsaturated.
    pub total: u64,
}

impl RelocDensity {
    /// The vacuous density `--raw-salvage` emits (§4.10):
    /// `{ bucket_bytes: 4096, base_va: 0, counts_b64: "", total: 0 }`.
    #[must_use]
    pub fn empty() -> Self {
        RelocDensity {
            bucket_bytes: RELOC_BUCKET_MIN_BYTES,
            base_va: 0,
            counts_b64: String::new(),
            total: 0,
        }
    }

    /// The §3.3 bucket-width rule: start at 4,096 and double until the span
    /// needs no more than 65,536 buckets.
    #[must_use]
    pub fn bucket_bytes_for(va_span: u64) -> u64 {
        let mut bucket_bytes = RELOC_BUCKET_MIN_BYTES;
        while va_span.div_ceil(bucket_bytes) > MAX_RELOC_BUCKETS {
            // Doubling terminates: at 2^63 one bucket covers any u64 span.
            match bucket_bytes.checked_mul(2) {
                Some(doubled) => bucket_bytes = doubled,
                None => break,
            }
        }
        bucket_bytes
    }

    /// Bucket count for a span at this density's bucket width.
    #[must_use]
    pub fn bucket_count_for(&self, va_span: u64) -> u64 {
        if self.bucket_bytes == 0 {
            0
        } else {
            va_span.div_ceil(self.bucket_bytes)
        }
    }

    /// Pack per-bucket counts.
    #[must_use]
    pub fn from_counts(bucket_bytes: u64, base_va: u64, counts: &[u16], total: u64) -> Self {
        RelocDensity {
            bucket_bytes,
            base_va,
            counts_b64: codec::encode_u16_le(counts),
            total,
        }
    }

    /// Unpack per-bucket counts.
    ///
    /// # Errors
    /// [`CodecError`] if the field is not base64 of whole LE `u16`s.
    pub fn counts(&self) -> Result<Vec<u16>, CodecError> {
        codec::decode_u16_le("container.relocs.counts_b64", &self.counts_b64)
    }
}

/// String totals plus a bounded, deterministically selected sample (§3.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StringSample {
    /// All detected strings: ASCII ≥ 6 printable chars, UTF-16LE ≥ 6 chars.
    pub total_count: u64,
    /// Total bytes those strings occupy.
    pub total_bytes: u64,
    /// ≤ 512 entries, sorted (len desc, file_off asc) (§3.9).
    pub sample: Vec<StringRef>,
}

impl StringSample {
    /// No strings detected — also the pre-scan state.
    #[must_use]
    pub fn empty() -> Self {
        StringSample {
            total_count: 0,
            total_bytes: 0,
            sample: Vec::new(),
        }
    }
}

/// One sampled string (§3.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StringRef {
    /// File offset of the run.
    pub file_off: u64,
    /// Original length in bytes, before truncation of `text`.
    pub len: u32,
    /// Encoding the run was detected in.
    pub kind: StringKind,
    /// The text, truncated to 64 bytes with non-ASCII escaped `\xNN` (§4.7).
    pub text: String,
}

impl StringRef {
    /// Canonical sort key (§3.9): (len desc, file_off asc), with the remaining
    /// **value** fields (kind, text) as the totality tie-break — two runs can
    /// share an offset and length only if they were detected in different
    /// encodings, and two that tie on all four are byte-identical.
    #[must_use]
    pub fn canonical_cmp(&self, other: &Self) -> Ordering {
        other
            .len
            .cmp(&self.len)
            .then_with(|| self.file_off.cmp(&other.file_off))
            .then_with(|| self.kind.cmp(&other.kind))
            .then_with(|| self.text.cmp(&other.text))
    }
}

/// Encoding a sampled string was detected in (§3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StringKind {
    /// Printable ASCII run.
    Ascii,
    /// UTF-16LE run of printable ASCII low bytes.
    Utf16Le,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section(va: u64, file_off: u64, vsize: u64, file_size: u64) -> Section {
        Section {
            index: 0,
            name: "s".to_owned(),
            kind: SectionKind::Code,
            va,
            vsize,
            file_off,
            file_size,
            perms: PERM_R | PERM_X,
            entropy_q: 0,
            class_tally: [0; 13],
        }
    }

    #[test]
    fn va_and_file_offset_translation_is_the_mapped_prefix() {
        // vsize > file_size: the BSS-like tail translates to nothing (§4.8).
        let sec = section(0x1000, 0x400, 0x2000, 0x800);
        assert_eq!(sec.mapped_len(), 0x800);
        assert_eq!(sec.va_to_file_off(0x1000), Some(0x400));
        assert_eq!(sec.va_to_file_off(0x17ff), Some(0xbff));
        assert_eq!(
            sec.va_to_file_off(0x1800),
            None,
            "past the file-backed prefix"
        );
        assert_eq!(sec.va_to_file_off(0x0fff), None, "before the section");
        assert_eq!(sec.file_off_to_va(0x400), Some(0x1000));
        assert_eq!(sec.file_off_to_va(0xbff), Some(0x17ff));
        assert_eq!(sec.file_off_to_va(0xc00), None);
        // file_size > vsize: the mapped prefix is vsize.
        let sec = section(0x1000, 0x400, 0x10, 0x800);
        assert_eq!(sec.mapped_len(), 0x10);
        assert_eq!(sec.va_to_file_off(0x1010), None);
    }

    #[test]
    fn translation_is_checked_against_overflow() {
        // A hand-edited sidecar can place a section at the top of the address
        // space; a renderer reading it must get `None`, not an arithmetic
        // panic in debug or a wrapped offset in release (§8.3, §9.6).
        let sec = section(0x1000, u64::MAX - 4, 0x2000, 0x2000);
        assert_eq!(sec.va_to_file_off(0x1000), Some(u64::MAX - 4));
        assert_eq!(
            sec.va_to_file_off(0x1005),
            None,
            "file_off + delta overflows"
        );
        assert_eq!(sec.file_range_end(), None);

        let sec = section(u64::MAX - 4, 0x1000, 0x2000, 0x2000);
        assert_eq!(sec.file_off_to_va(0x1000), Some(u64::MAX - 4));
        assert_eq!(sec.file_off_to_va(0x1005), None, "va + delta overflows");

        // And the ordinary case still ends where it should.
        let sec = section(0x1000, 0x400, 0x100, 0x100);
        assert_eq!(sec.file_range_end(), Some(0x500));
    }

    #[test]
    fn permission_bits_follow_the_documented_encoding() {
        let sec = section(0, 0, 0, 0);
        assert!(sec.is_readable() && sec.is_executable() && !sec.is_writable());
        assert_eq!(PERM_R | PERM_W | PERM_X, 0b111);
    }

    #[test]
    fn reloc_bucket_width_doubles_until_the_span_fits() {
        assert_eq!(RelocDensity::bucket_bytes_for(0), 4_096);
        assert_eq!(RelocDensity::bucket_bytes_for(4_096 * 65_536), 4_096);
        assert_eq!(RelocDensity::bucket_bytes_for(4_096 * 65_536 + 1), 8_192);
        // The hostile case §3.3 calls out: a span from near 0 to near 2^63.
        let hostile = 1u64 << 63;
        let bucket = RelocDensity::bucket_bytes_for(hostile);
        assert_eq!(bucket, 1 << 47, "§3.3's \"≈ 2^48\", exactly");
        assert!(hostile.div_ceil(bucket) <= MAX_RELOC_BUCKETS);
        // Terminates even for the full u64 span.
        let bucket = RelocDensity::bucket_bytes_for(u64::MAX);
        assert!(u64::MAX.div_ceil(bucket) <= MAX_RELOC_BUCKETS);
    }

    #[test]
    fn reloc_counts_round_trip() {
        let density = RelocDensity::from_counts(4_096, 0x40_0000, &[0, 7, u16::MAX], 9_001);
        assert_eq!(density.counts().unwrap(), vec![0, 7, u16::MAX]);
        assert_eq!(RelocDensity::empty().counts().unwrap(), Vec::<u16>::new());
    }

    #[test]
    fn string_sample_orders_longest_first() {
        let mut sample = [
            StringRef {
                file_off: 10,
                len: 6,
                kind: StringKind::Ascii,
                text: "aaaaaa".to_owned(),
            },
            StringRef {
                file_off: 4,
                len: 9,
                kind: StringKind::Ascii,
                text: "bbbbbbbbb".to_owned(),
            },
            StringRef {
                file_off: 2,
                len: 6,
                kind: StringKind::Ascii,
                text: "cccccc".to_owned(),
            },
        ];
        sample.sort_by(StringRef::canonical_cmp);
        assert_eq!(
            sample.iter().map(|s| s.file_off).collect::<Vec<_>>(),
            [4, 2, 10]
        );
    }

    /// §5.4's identity input must not depend on whether it is taken before or
    /// after `finalize()` — that is the whole point of it being canonical.
    #[test]
    fn canonical_import_strings_are_capped_and_deduplicated_by_pair() {
        let long = "_ZN4core3fmt".repeat(40); // 480 bytes
        let container = Container {
            imports: vec![
                Import {
                    index: 0,
                    library: "libm.so.6".to_owned(),
                    symbol: "cos".to_owned(),
                    call_count: 0,
                },
                Import {
                    index: 1,
                    library: "libc.so.6".to_owned(),
                    symbol: long.clone(),
                    call_count: 0,
                },
                // The same symbol twice: one record after canonicalization.
                Import {
                    index: 2,
                    library: "libc.so.6".to_owned(),
                    symbol: long.clone(),
                    call_count: 0,
                },
            ],
            ..Container::empty()
        };
        let strings = container.canonical_import_strings();
        assert_eq!(strings.len(), 2, "duplicates collapse, by pair");
        // In canonical *pair* order, which is not the joined strings' order in
        // general — so this asserts the pair order rather than a string sort.
        assert!(strings[0].starts_with("libc.so.6!"));
        assert!(strings[1].starts_with("libm.so.6!"));
        // Both halves are capped, not just the symbol: an over-cap *library*
        // would otherwise reach `finalize()`'s post-condition as a
        // `NameTooLong` panic, and §5.4 would hash a string the sidecar does
        // not contain.
        let long_library = Import {
            index: 3,
            library: "z".repeat(600),
            symbol: "puts".to_owned(),
            call_count: 0,
        };
        let capped = long_library.qualified_name();
        assert_eq!(capped.len(), SYMBOL_NAME_MAX_BYTES + "!puts".len());
        assert!(capped.ends_with("!puts"));
        assert!(!capped.contains(&"z".repeat(600)));
        assert!(strings[0].starts_with("libc.so.6!"));
        assert_eq!(
            strings[0].len(),
            "libc.so.6!".len() + SYMBOL_NAME_MAX_BYTES,
            "the symbol half is capped"
        );
        assert!(
            !strings[0].contains(&long),
            "the uncapped name is not hashed"
        );
        assert_eq!(strings[1], "libm.so.6!cos");
    }

    /// §5.4's hash input has to be injective, and a separator cannot be: any
    /// byte but NUL is legal in a `.dynstr` symbol name.
    #[test]
    fn the_import_blob_is_unambiguous_where_a_separator_would_not_be() {
        let split = Container {
            imports: vec![
                Import {
                    index: 0,
                    library: "a".to_owned(),
                    symbol: "b".to_owned(),
                    call_count: 0,
                },
                Import {
                    index: 1,
                    library: "c".to_owned(),
                    symbol: "d".to_owned(),
                    call_count: 0,
                },
            ],
            ..Container::empty()
        };
        let joined = Container {
            imports: vec![Import {
                index: 0,
                library: "a".to_owned(),
                symbol: "b\nc!d".to_owned(),
                call_count: 0,
            }],
            ..Container::empty()
        };
        // The '\n'-joined forms are equal …
        assert_eq!(
            split.canonical_import_strings().join("\n"),
            joined.canonical_import_strings().join("\n")
        );
        // … and the framed ones are not.
        assert_ne!(
            split.canonical_import_blob(),
            joined.canonical_import_blob()
        );

        // The framing is exactly `LE u32 length ‖ library ‖ LE u32 length ‖
        // symbol`, in canonical order.
        assert_eq!(
            split.canonical_import_blob(),
            b"\x01\x00\x00\x00a\x01\x00\x00\x00b\x01\x00\x00\x00c\x01\x00\x00\x00d".to_vec()
        );
        assert!(Container::empty().canonical_import_blob().is_empty());

        // Framing the halves separately also settles the `!` ambiguity one
        // level down, which the `lib!symbol` display form cannot: these two
        // are one import each, with the same joined string and different
        // blobs.
        let left = Container {
            imports: vec![Import {
                index: 0,
                library: "a!b".to_owned(),
                symbol: "c".to_owned(),
                call_count: 0,
            }],
            ..Container::empty()
        };
        let right = Container {
            imports: vec![Import {
                index: 0,
                library: "a".to_owned(),
                symbol: "b!c".to_owned(),
                call_count: 0,
            }],
            ..Container::empty()
        };
        assert_eq!(
            left.canonical_import_strings(),
            right.canonical_import_strings()
        );
        assert_ne!(left.canonical_import_blob(), right.canonical_import_blob());
    }

    #[test]
    fn qualified_import_name() {
        let import = Import {
            index: 0,
            library: "kernel32.dll".to_owned(),
            symbol: "CreateFileW".to_owned(),
            call_count: 3,
        };
        assert_eq!(import.qualified_name(), "kernel32.dll!CreateFileW");
    }
}
