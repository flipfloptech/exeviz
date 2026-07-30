//! Container parsing — ELF and PE (design §4.1).
//!
//! This module turns a byte slice into a [`ContainerParse`]: sections,
//! segments, imports, exports, relocations, the entry point, and the header
//! byte ranges, plus the structured warnings that record every place the file
//! disagreed with itself.
//!
//! # Policy: degrade, warn, continue (§4.1, §9.1)
//!
//! Exactly one thing is fatal, and it happens before any table is read: a file
//! that cannot be identified as ELF or PE (or is empty) is a typed
//! [`ContainerError`], which the CLI maps to exit 3. After identification
//! *nothing* is fatal:
//!
//! * File ranges that cross EOF are clamped to the file size, one
//!   [`ParseWarningCode::SectionClamped`] each.
//! * `vsize` is clamped to [`VSIZE_CAP`] (1 GiB) per section or segment, with
//!   [`ParseWarningCode::MalformedSectionTable`] when any such clamp fires.
//! * More than [`SECTION_COUNT_CAP`] sections (or segments) are truncated to
//!   the first cap entries **in table order**, before any sort
//!   ([`ParseWarningCode::SectionCountCapReached`]).
//! * Overlapping section file claims are legal in both formats and are kept;
//!   an aggregate [`ParseWarningCode::OverlappingSections`] records them.
//! * Unreadable import/export/relocation tables yield empty collections plus
//!   [`ParseWarningCode::MalformedImports`] / `MalformedRelocs`.
//! * Anything that shortens the file relative to its own tables adds
//!   [`ParseWarningCode::TruncatedFile`].
//!
//! # Panics are bugs (§9.6), and so is unbounded work
//!
//! No input, however hostile, may panic this module, allocate without a bound,
//! or overflow an integer. Every offset computation uses checked or saturating
//! arithmetic, every collection has a documented cap, and the test suite
//! includes truncation and byte-flip sweeps over the whole corpus with
//! overflow checks on.
//!
//! Two of those bounds are on *work and memory* rather than on output, because
//! container tables can amplify: a few hundred kilobytes of header can name
//! millions of table entries, and thousands of them can share one string.
//!
//! * [`IMPORT_CAP`] and [`EXPORT_CAP`] bound entries **examined**, not entries
//!   kept. An entry whose name cannot be read still costs the parser a lookup,
//!   so it still pays.
//! * [`RELOC_CAP`] bounds both: relocations kept, and table entries or
//!   `SHT_RELR` bitmap words looked at. One bitmap word can describe 63
//!   relocations or none, and the ones describing none used to be free.
//! * [`NAME_BYTES_BUDGET`] bounds the total bytes of names retained by one
//!   parse, across sections, imports and exports together. Per-name limits
//!   alone do not bound anything: `IMPORT_CAP × NAME_LEN_CAP` is a gigabyte.
//! * [`LIBRARY_NAME_CAP`] bounds a library name to 256 bytes, which is what
//!   keeps the schema mapping cheap as well: §3.3's `Import.library` is an
//!   owned `String`, so its length is paid once per import downstream, where
//!   this module's interning cannot help.
//!
//! The same discipline applies to work this module hands to `object`: a call
//! that materializes a table (`ExportTable::exports()`) or scans an unbounded
//! string (`name_from_pointer`) is not made, because a cap applied to its
//! result is a cap applied too late.
//!
//! # One way to read a name
//!
//! That last rule was rediscovered seven times — once per table that resolves
//! names through a string table — so it is enforced rather than remembered.
//! `name_at` (private, in this module) is the only name reader there is: it
//! takes a string table's *bytes* and an offset, and reads at most
//! [`NAME_LEN_CAP`] + 1 of them. Every name in both backends comes from it.
//!
//! What the enforcement actually guarantees, in the order the checks bite:
//!
//! * **`clippy.toml` names eighteen `object` APIs** as `disallowed-methods` —
//!   every one that resolves a name or materializes a table — and bans
//!   `StringTable` as a `disallowed-type`, so the argument those APIs need
//!   cannot be *written* here. One `#[allow]` in elf.rs covers the empty table
//!   `SectionTable::new` demands and nothing reads.
//! * **`scripts/lint-wall.sh` refuses the shape rather than the API**: no
//!   method whose name contains `name` or `string` may be called anywhere in
//!   this directory, with a short list of checked-safe exceptions (raw header
//!   fields, `to_string`, and this module's own readers). An API `object`
//!   grows tomorrow fails by default; the list in clippy.toml would not have
//!   caught it, which is exactly how five siblings of the banned calls —
//!   `SymbolTable::symbol_name`, `Verneed::file`, `Vernaux::name`,
//!   `Verdaux::name`, `ExportTable::forward_string` — passed an earlier
//!   version of this wall.
//!
//! Between them: a name-resolving call needs a `StringTable`, every way to
//! obtain one here is refused by one wall or the other, and the six ways of
//! spelling such a call that have been tried are refused by both. That is a
//! bounded claim about mechanism, not a proof — a determined contributor can
//! still write an unbounded read (`memchr` on a slice, say). What it buys is
//! that doing so is now deliberate rather than the obvious path.
//!
//! Both are reported as [`ParseWarningCode::BudgetExhausted`] (§9.5) and both
//! are consumed in table order, so which entries survive is deterministic.
//! Measured with every cap saturated at once — 262,144 imports, 262,143
//! exports, 4,194,304 relocations and the full name budget, from a 15.3 MiB
//! input — peak RSS is 131 MiB, inside §12.1's "input size + 400 MiB".
//!
//! # Ownership: this is *not* the §3 schema
//!
//! [`ContainerParse`] and its friends are an **internal representation** owned
//! by this module. The serialized `Features` schema of §3 — `Section`,
//! `Segment`, `Import`, `Export`, `RelocDensity`, `Warning`, `Identity` — is
//! owned by the `features` module and is deliberately not referenced here.
//! The pipeline PR maps this representation into that schema (see the mapping
//! notes on each type). Two consequences worth stating:
//!
//! * **No indices are assigned here.** `finalize()` (§3.9) is the single
//!   normative ordering-and-indexing point; this module preserves *table
//!   order* (the order the fields appear in the file), which is deterministic
//!   for a given input, and leaves sorting to the schema side.
//! * **Extra fields exist on purpose.** `raw_type`, `raw_flags`, `iat_va` and
//!   friends carry container detail the schema drops but later analysis
//!   stages (classification, thunk resolution) need.

use core::fmt;
use std::sync::Arc;

mod elf;
mod pe;

#[cfg(test)]
mod tests;

/// Maximum number of sections retained, in table order (§4.1).
pub const SECTION_COUNT_CAP: usize = 4_096;

/// Maximum number of segments retained, in table order.
///
/// §4.1 fixes the cap for sections; segments get the same treatment because
/// the same hostile-input argument applies, and both report through
/// [`ParseWarningCode::SectionCountCapReached`].
pub const SEGMENT_COUNT_CAP: usize = 4_096;

/// Per-section and per-segment virtual-size clamp: 1 GiB (§4.1).
pub const VSIZE_CAP: u64 = 1 << 30;

/// Maximum import-table entries **examined** per parse.
///
/// This bounds work, not just output. A PE import descriptor is 20 bytes and
/// may point its thunk list anywhere, including at a list another descriptor
/// already used, so `D` descriptors sharing a `T`-entry list describe `D × T`
/// entries in `20·D + 8·T` bytes of file. Counting only the imports *kept*
/// leaves that quadratic — an entry whose name fails to read costs a lookup
/// and must pay for it. Retained imports are therefore also ≤ this.
pub const IMPORT_CAP: usize = 262_144;

/// Maximum export-table entries examined per parse; same reasoning.
pub const EXPORT_CAP: usize = 262_144;

/// Maximum symbol-table entries **examined** per parse, across `.symtab`,
/// `.dynsym` and the PE COFF symbol table together (§4.4.2 seed kinds 3–4).
///
/// Examined rather than retained, for [`IMPORT_CAP`]'s reason: a symbol whose
/// name does not read still costs a lookup, and a hostile `sh_size` describes
/// as many entries as the file is long. The value is four times the schema's
/// function cap (`MAX_FUNCTIONS` = 65,536): a symbol table cannot usefully
/// seed more functions than discovery is allowed to keep, and the margin
/// covers tables whose function-typed entries are a minority of the whole.
pub const SYMBOL_CAP: usize = 262_144;

/// Maximum relocation entries retained **and** table entries examined.
/// `RelocDensity` (§3.3) only ever needs a bucketed count, so a truncated tail
/// costs density accuracy, nothing else.
///
/// Two counters against one number, because the two differ here: a `SHT_RELR`
/// bitmap word describes up to 63 relocations, or none, and section file
/// ranges may overlap (§4.1) so many `SHT_RELR` headers can share one blob.
/// Charging only what is emitted let 4,096 headers over 100,000 words of empty
/// bitmaps buy 258 million loop iterations for 1.01 MiB of file — 8.4 s, no
/// warning. Charging per bitmap *bit* instead would truncate real files
/// (`libwireshark.so` walks 4,764,879 bit positions to emit 1,934,855
/// relocations), so words are what the examined counter counts.
///
/// Sized against reality: the largest relocation count in 19,449 containers on
/// a developer workstation was 1,952,790 (`libwireshark.so`), so the cap is
/// ~2× the observed worst case and costs at most 64 MiB of parse state.
pub const RELOC_CAP: usize = 4_194_304;

/// Maximum length in bytes of a single name taken from the file.
///
/// Section, symbol and library names come from string tables the file itself
/// delimits; a hostile file can point one at a megabyte of text. Names are
/// truncated to this many bytes (on a UTF-8 boundary after lossy decoding).
///
/// Measured before choosing: across 19,449 real containers the longest import
/// symbol was 465 bytes (an LLVM C++ mangling), the longest export 1,227 (a Go
/// runtime symbol, and 18 exports exceeded 1,024), the longest library name 63
/// and the longest section name 184. 4,096 therefore truncates nothing real,
/// which matters because a truncated symbol is a wrong symbol — and the
/// *aggregate* is bounded by [`NAME_BYTES_BUDGET`] rather than by this.
pub const NAME_LEN_CAP: usize = 4_096;

/// Maximum length in bytes of a **library** name, separately from
/// [`NAME_LEN_CAP`].
///
/// A library name is a file name, not a mangled symbol: the longest one in
/// 19,449 real containers is 63 bytes (`NAME_LEN_CAP`'s 4,096 exists for
/// 465-byte C++ manglings, which libraries never are). Bounding it here is
/// what keeps the schema seam cheap: §3.3's `Import.library` is an owned
/// `String`, so whatever this module hands over is materialized once *per
/// import* downstream — at 4,096 bytes that is 1 GiB at [`IMPORT_CAP`], and at
/// 256 it is 67 MiB, inside §12.1's budget however naive the mapping is
/// (interning bounds this module's own memory but cannot bound its consumer's).
pub const LIBRARY_NAME_CAP: usize = 256;

/// Maximum total bytes of names one parse may retain, across section, import,
/// export and library names together.
///
/// The per-name cap bounds nothing on its own: `IMPORT_CAP × NAME_LEN_CAP` is
/// 1 GiB, and a hostile file reaches it with 2.4 MiB of input by pointing
/// every thunk at one long string (measured: 2,028 MiB peak RSS before this
/// budget existed, against §12.1's "input size + 400 MiB").
///
/// 16 MiB is ~3× the largest real total observed in the same 19,449-container
/// sweep — 5,354,170 bytes of export names in `libclang-cpp.so` — so no real
/// binary comes close to it, and no hostile one gets past it.
pub const NAME_BYTES_BUDGET: usize = 16 * 1024 * 1024;

/// Maximum number of warnings retained. Every emitter is already bounded by a
/// cap above; this is the belt to those braces.
pub const WARNING_CAP: usize = 16_384;

/// Which container was recognized.
///
/// Maps 1:1 onto the non-`Raw` variants of the schema's `BinaryFormat` (§3.1);
/// `Raw` belongs to raw-salvage mode (§4.10), which never calls this module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContainerFormat {
    /// 32-bit ELF.
    Elf32,
    /// 64-bit ELF.
    Elf64,
    /// PE32 (`IMAGE_NT_OPTIONAL_HDR32_MAGIC`).
    Pe32,
    /// PE32+ (`IMAGE_NT_OPTIONAL_HDR64_MAGIC`).
    Pe32Plus,
}

/// Instruction set of the image.
///
/// Maps onto the schema's `Arch` (§3.1); `Other` carries the `object` crate's
/// architecture name so the sidecar records what was seen rather than
/// "unknown".
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContainerArch {
    /// x86 (32-bit).
    X86,
    /// x86-64.
    X86_64,
    /// Anything else: Tier 1 only (§9.2).
    Other(String),
}

/// What a section is for.
///
/// Variant-for-variant the schema's `SectionKind` (§3.3); the mapping is a
/// rename, nothing more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SectionRole {
    /// Executable code.
    Code,
    /// Initialized writable data.
    Data,
    /// Read-only data.
    Rodata,
    /// Zero-initialized data occupying no file bytes.
    Bss,
    /// Import tables and the machinery that resolves them.
    ImportTable,
    /// Export tables.
    ExportTable,
    /// Relocation tables.
    Relocations,
    /// Windows resources.
    Resources,
    /// Debug information.
    DebugInfo,
    /// Symbol tables.
    Symbols,
    /// String tables.
    Strings,
    /// Container headers.
    Header,
    /// Anything else.
    Other,
}

/// What a segment is for.
///
/// Variant-for-variant the schema's `SegmentKind` (§3.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SegmentRole {
    /// Loadable (`PT_LOAD`; every PE section, which has no separate program
    /// header table).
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

/// Permission bit for "readable" in [`ParsedSection::perms`] (§3.3).
pub const PERM_R: u8 = 0b100;
/// Permission bit for "writable".
pub const PERM_W: u8 = 0b010;
/// Permission bit for "executable".
pub const PERM_X: u8 = 0b001;

/// A half-open file byte range, always inside the input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct FileRange {
    /// First byte.
    pub start: u64,
    /// Length in bytes.
    pub len: u64,
}

impl FileRange {
    /// One past the last byte. Cannot overflow: both fields are clamped to the
    /// file size before a `FileRange` is constructed.
    pub fn end(&self) -> u64 {
        self.start.saturating_add(self.len)
    }

    /// True when the range covers no bytes.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

/// A section as the container declares it, after clamping.
///
/// Schema mapping (§3.3 `Section`): `name`, `role → kind`, `va`, `vsize`,
/// `file.start → file_off`, `file.len → file_size`, `perms` pass through
/// unchanged. `index`, `entropy_q` and `class_tally` are produced later —
/// `index` by `finalize()`, the other two by the byte pass and the classifier.
/// `raw_type` and `raw_flags` have no schema home and are dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedSection {
    /// Section name, lossily decoded and truncated to [`NAME_LEN_CAP`].
    pub name: String,
    /// Classification of the section's purpose.
    pub role: SectionRole,
    /// Virtual address (PE: image base + RVA).
    pub va: u64,
    /// Size in memory, clamped to [`VSIZE_CAP`].
    pub vsize: u64,
    /// File bytes this section claims, clamped to the input.
    pub file: FileRange,
    /// `R`/`W`/`X` bits (§3.3).
    pub perms: u8,
    /// ELF `sh_type`; PE sections have no type word, so 0.
    pub raw_type: u32,
    /// ELF `sh_flags` / PE `Characteristics`, verbatim.
    pub raw_flags: u64,
}

/// A segment as the container declares it, after clamping.
///
/// Schema mapping (§3.3 `Segment`): `role → kind`, `raw_kind`, `va`, `vsize`,
/// `file.start → file_off`, `file.len → file_size`, `perms`. `index` is
/// assigned by `finalize()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedSegment {
    /// Classification of the segment's purpose.
    pub role: SegmentRole,
    /// ELF `p_type` / PE section `Characteristics`, verbatim (§3.3).
    pub raw_kind: u32,
    /// Virtual address (PE: image base + RVA).
    pub va: u64,
    /// Size in memory, clamped to [`VSIZE_CAP`].
    pub vsize: u64,
    /// File bytes this segment claims, clamped to the input.
    pub file: FileRange,
    /// `R`/`W`/`X` bits.
    pub perms: u8,
}

/// One imported symbol.
///
/// Schema mapping (§3.3 `Import`): `library` and `symbol` pass through
/// (`library` needs a `.to_string()`, which is bounded — see the field);
/// `call_count` is filled from the call graph, and `index` by `finalize()`.
/// `iat_va` is dropped by the mapping but is what PE thunk resolution (§4.4.2
/// seed kind 4) needs, so it is recorded here where the tables are already in
/// hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedImport {
    /// Library name, lowercased (§3.3) and at most [`LIBRARY_NAME_CAP`] bytes.
    /// Empty when unresolvable.
    ///
    /// Interned: every import from one DLL or `DT_NEEDED` entry shares one
    /// allocation. Cloning a `String` per import is how a 2.4 MiB file reached
    /// 2 GiB of resident memory (a 4,000-byte DLL name × 262,144 imports), and
    /// libraries repeat by construction — `kernel32.dll` names 932 of
    /// `kernel32.dll`'s imports.
    ///
    /// **For the schema mapping:** interning bounds *this* module's memory,
    /// not its consumer's. §3.3's `Import.library` is an owned `String`, so
    /// the mapping materializes one string per import no matter what this
    /// field is — `Arc<str>` only makes the clone cheap here, and a hostile
    /// file with 262,143 imports of one 4,000-byte DLL name cost 1,050 MiB on
    /// the far side of a `.to_string()` while this module held 30 MiB.
    /// [`LIBRARY_NAME_CAP`] is why that trap is closed rather than documented:
    /// the value is ≤ 256 bytes, so the obvious mapping (`.to_string()` per
    /// import) is also the bounded one — 67 MiB of library bytes at
    /// [`IMPORT_CAP`], and 114 MiB of peak RSS for that same hostile file,
    /// measured. No index indirection, no cache, nothing for PR 4 to remember.
    pub library: Arc<str>,
    /// Symbol name, case preserved. PE ordinal-only imports are recorded as
    /// `#<ordinal>`.
    pub symbol: String,
    /// Virtual address of the **loader-patched indirection slot** this symbol
    /// resolves through, when the file names one.
    ///
    /// PE: the import-address-table entry. ELF: the `.got.plt`/`.got` word a
    /// `JUMP_SLOT`/`GLOB_DAT`-shaped relocation binds to this symbol. Both
    /// formats put the same thing there — the word a `jmp [slot]` stub jumps
    /// through — which is what §4.4.2's seed kind 4 resolves a thunk *to*, so
    /// the two are one field rather than two.
    ///
    /// The schema drops it (§3.3 `Import` has no such field); `Thunk::va` is
    /// what survives, pointing at the stub rather than at the slot.
    pub slot_va: Option<u64>,
}

/// A virtual-address range a container header points at.
///
/// Used for the two PE data directories function discovery seeds from
/// (§4.4.2): the exception table (`.pdata`) and the TLS directory. Both are
/// *addresses*, not file ranges — what they point at is read through the
/// discovery stage's VA→file mapping (§4.8), which is the one place that
/// translation lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VaRange {
    /// First virtual address (PE: image base + RVA).
    pub va: u64,
    /// Length in bytes, as the directory declares it.
    pub len: u64,
}

/// One defined, function-typed symbol — a canonical phase-1 seed (§4.4.2 seed
/// kinds 3 and 4).
///
/// **This is a fact list, not a seed list.** The parser filters by what the
/// file *says* — the symbol's type field, and that it is defined — because
/// that is the only part of §4.4.2's rule set the container owns. Everything
/// else the discovery PR decides and `NORMALIZATION_VERSION` governs: whether
/// an address outside every executable section counts (`SHN_ABS` values land
/// here and are discarded there), what a zero-size symbol means, and which of
/// several aliases at one address names the function.
///
/// No schema field holds these directly: `Function::name` picks a name from
/// them, and the addresses become `Function::entry_va`s.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedSymbol {
    /// Symbol name, case preserved; empty when the file gives none.
    pub name: String,
    /// Virtual address of the symbol's value (PE: image base + RVA).
    pub va: u64,
    /// Size in bytes as the symbol declares it; 0 when it declares none.
    ///
    /// Discovery does **not** take this as the function's extent — descent and
    /// first-claim ownership decide that (§4.4.2) — but it is a fact the file
    /// states, and later stages (§4.4.3's tuning, `exeviz diff`) may want it.
    pub size: u64,
    /// Which table the symbol came from, which is §4.4.2's seed rank.
    pub source: SymbolSource,
    /// True for ELF `STT_GNU_IFUNC`: the address is a *resolver* function,
    /// which is code, so it seeds discovery exactly like a plain function.
    pub ifunc: bool,
}

/// Which symbol table an entry came from (§4.4.2 seeds 3–4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SymbolSource {
    /// ELF `.symtab`, or the PE COFF symbol table — `SeedKind::Symbol`.
    SymTab,
    /// ELF `.dynsym` — `SeedKind::DynSymbol`.
    DynSym,
}

/// One exported symbol.
///
/// Schema mapping (§3.3 `Export`): `name` and `va`. `forwarded` is dropped;
/// a forwarder has no address in this image, and its `va` is 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedExport {
    /// Export name. PE ordinal-only exports are recorded as `#<ordinal>`.
    pub name: String,
    /// Virtual address, or 0 for a forwarder.
    pub va: u64,
    /// True when the export forwards to another library.
    pub forwarded: bool,
}

/// One relocation target.
///
/// Schema mapping (§3.3 `RelocDensity`): the `va`s are bucketed into
/// `counts_b64`, and `total` is the number of entries here (plus any dropped
/// by [`RELOC_CAP`], which is why the cap emits a warning).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ParsedReloc {
    /// Virtual address the relocation patches.
    pub va: u64,
    /// ELF `r_type` / PE `IMAGE_REL_BASED_*`.
    pub raw_type: u32,
}

/// A structured parse warning.
///
/// Schema mapping (§3.7 `Warning`): [`ParseWarningCode`] is a subset of
/// `WarningCode` with the same names and the same relative order, so the
/// mapping is a rename and the §3.9 "code rank asc" sort is preserved.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ParseWarning {
    /// What went wrong.
    pub code: ParseWarningCode,
    /// Human-readable detail; part of the sort key in `finalize()`, so it must
    /// be locale-independent (it is: only integers and bytes from the file).
    pub detail: String,
}

impl ParseWarning {
    fn new(code: ParseWarningCode, detail: impl Into<String>) -> Self {
        ParseWarning {
            code,
            detail: detail.into(),
        }
    }
}

/// Warning codes this module can emit.
///
/// Declared in the same relative order as §3.7's `WarningCode` so the derived
/// `Ord` matches the schema's rank.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ParseWarningCode {
    /// The file is shorter than its own tables claim.
    TruncatedFile,
    /// A table could not be read, or a virtual size had to be clamped.
    MalformedSectionTable,
    /// A section or segment file range was clamped to the file size.
    SectionClamped,
    /// Sections claim overlapping file bytes (legal, but worth recording).
    OverlappingSections,
    /// An import or export table could not be read.
    MalformedImports,
    /// A relocation table could not be read.
    MalformedRelocs,
    /// The image carries no symbols to seed discovery.
    NoSymbols,
    /// A cap other than the section-count cap was hit (imports, exports,
    /// relocations, warnings).
    BudgetExhausted,
    /// More sections or segments than [`SECTION_COUNT_CAP`].
    SectionCountCapReached,
}

/// Everything this module extracts from a container.
///
/// Field order is the order the pipeline consumes it in, not the schema's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContainerParse {
    /// Which container was recognized.
    pub format: ContainerFormat,
    /// Instruction set.
    pub arch: ContainerArch,
    /// Byte order of the image.
    pub little_endian: bool,
    /// Entry point virtual address; 0 when the image declares none.
    pub entry_va: u64,
    /// PE image base; 0 for ELF, whose section addresses are already absolute.
    pub image_base: u64,
    /// Sections in table order (§3.9 sorts them later).
    pub sections: Vec<ParsedSection>,
    /// Segments in table order.
    pub segments: Vec<ParsedSegment>,
    /// Imports in table order.
    pub imports: Vec<ParsedImport>,
    /// Exports in table order.
    pub exports: Vec<ParsedExport>,
    /// Defined, function-typed symbols in table order — `.symtab` first, then
    /// `.dynsym` (ELF) or the COFF symbol table (PE). §4.4.2 seeds 3–4; see
    /// [`ParsedSymbol`] for what the parser does and does not decide.
    pub symbols: Vec<ParsedSymbol>,
    /// Relocation targets in table order.
    pub relocs: Vec<ParsedReloc>,
    /// PE `IMAGE_DIRECTORY_ENTRY_EXCEPTION`: the `.pdata` / `RUNTIME_FUNCTION`
    /// table (§4.4.2 seed 5). `None` for ELF and for a PE without one.
    ///
    /// The directory rather than the section named `.pdata`, because the
    /// directory is what the loader reads and a stripped-of-names PE still has
    /// it. Its contents are read by discovery, through the VA→file rule.
    pub exception_table: Option<VaRange>,
    /// PE `IMAGE_DIRECTORY_ENTRY_TLS`: the `IMAGE_TLS_DIRECTORY` whose
    /// `AddressOfCallBacks` field lists §4.4.2's seed 8. `None` for ELF.
    pub tls_directory: Option<VaRange>,
    /// Libraries the image declares a dependency on, in table order: ELF
    /// `DT_NEEDED` entries, lowercased. Empty for PE, whose dependencies are
    /// exactly its import table's DLL names.
    ///
    /// No schema field holds this. It is here because §3.3 defines an import's
    /// library as a `DT_NEEDED` match, so the matching needs the list — and
    /// because a dependency named but never imported from is a fact later
    /// stages may want (a `DT_NEEDED` with no symbols is what `--as-needed`
    /// was invented to remove).
    pub needed_libraries: Vec<String>,
    /// File ranges occupied by container headers and their tables — the
    /// `Header` class of §4.6, "reported by the parser".
    pub header_ranges: Vec<FileRange>,
    /// True when the image carries symbols usable as discovery seeds: an ELF
    /// `.symtab` or `.dynsym` with entries, or a PE with COFF symbols or
    /// exports.
    ///
    /// True whenever a symbol table had entries — including tables whose
    /// entries are all data, which [`ContainerParse::symbols`] filters out.
    /// The two answer different questions: this one is "does the image carry
    /// symbols at all", which is what [`ParseWarningCode::NoSymbols`] reports,
    /// and `symbols` is "which of them are function-shaped facts discovery may
    /// seed from". A stripped image sets this false and leaves `symbols`
    /// empty; an image with only data symbols sets it true and still leaves
    /// `symbols` empty.
    ///
    /// What stays outside this module either way is §4.4.2's rule set, which
    /// `NORMALIZATION_VERSION` governs: whether a symbol's address is usable,
    /// what a seed's extent is, and which alias names a function. See
    /// [`ParsedSymbol`].
    pub has_symbols: bool,
    /// Warnings, in emission order (§3.9 sorts them later).
    pub warnings: Vec<ParseWarning>,
}

impl ContainerParse {
    /// True if any warning with this code was emitted.
    pub fn has_warning(&self, code: ParseWarningCode) -> bool {
        self.warnings.iter().any(|w| w.code == code)
    }
}

/// Which format the header claimed to be, when identification got that far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatHint {
    /// The file began with `\x7fELF`.
    Elf,
    /// The file began with `MZ`.
    Pe,
}

/// The only fatal outcomes (§9.1): the CLI maps all of them to exit 3.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContainerError {
    /// The input has no bytes.
    Empty,
    /// The input is not ELF or PE. `--raw-salvage` (§4.10) exists for this
    /// case; container parsing has nothing to say about it.
    Unrecognized,
    /// The magic matched but the mandatory headers are unusable, so not even
    /// the format's basic identity could be established.
    HeaderMalformed {
        /// What the magic claimed.
        format: FormatHint,
        /// Why the header could not be used.
        reason: String,
    },
}

impl fmt::Display for ContainerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ContainerError::Empty => write!(f, "input file is empty"),
            ContainerError::Unrecognized => {
                write!(f, "input is not an ELF or PE binary")
            }
            ContainerError::HeaderMalformed { format, reason } => {
                let name = match format {
                    FormatHint::Elf => "ELF",
                    FormatHint::Pe => "PE",
                };
                write!(f, "{name} header is unusable: {reason}")
            }
        }
    }
}

impl std::error::Error for ContainerError {}

/// Parse an ELF or PE image (§4.1).
///
/// `data` is the whole file. The only errors are the three identification
/// failures in [`ContainerError`]; every other defect is clamped and reported
/// through [`ContainerParse::warnings`].
pub fn parse(data: &[u8]) -> Result<ContainerParse, ContainerError> {
    if data.is_empty() {
        return Err(ContainerError::Empty);
    }
    if data.starts_with(b"\x7fELF") {
        elf::parse(data)
    } else if data.starts_with(b"MZ") {
        pe::parse(data)
    } else {
        Err(ContainerError::Unrecognized)
    }
}

// --- shared clamp/warn machinery --------------------------------------------

/// Accumulates warnings under [`WARNING_CAP`], deduplicating the codes that
/// are emitted at most once per parse.
#[derive(Debug, Default)]
pub(crate) struct Warnings {
    list: Vec<ParseWarning>,
    truncated: bool,
    vsize_clamped: bool,
    capped: bool,
}

impl Warnings {
    fn push(&mut self, code: ParseWarningCode, detail: impl Into<String>) {
        if self.list.len() >= WARNING_CAP {
            if !self.capped {
                self.capped = true;
                self.list.push(ParseWarning::new(
                    ParseWarningCode::BudgetExhausted,
                    format!("warning list capped at {WARNING_CAP} entries"),
                ));
            }
            return;
        }
        self.list.push(ParseWarning::new(code, detail));
    }

    /// Record that the file is shorter than its own tables claim. Emitted at
    /// most once; the per-entry detail rides on `SectionClamped`.
    fn truncated(&mut self, detail: impl Into<String>) {
        if !self.truncated {
            self.truncated = true;
            self.push(ParseWarningCode::TruncatedFile, detail);
        }
    }

    /// Record a virtual-size clamp (§4.1 pairs these with
    /// `MalformedSectionTable`). Emitted at most once, with the first detail.
    fn vsize_clamped(&mut self, detail: impl Into<String>) {
        if !self.vsize_clamped {
            self.vsize_clamped = true;
            self.push(ParseWarningCode::MalformedSectionTable, detail);
        }
    }

    fn into_vec(self) -> Vec<ParseWarning> {
        self.list
    }
}

/// The outcome of clamping one declared file range to the input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ClampedRange {
    range: FileRange,
    /// The range lost bytes to the clamp.
    clamped: bool,
    /// The range started at or past EOF: none of it exists.
    past_eof: bool,
}

/// Clamp a declared `(offset, size)` file range to `file_len` (§4.1).
///
/// Total: every input, including `u64::MAX` for either field, yields a range
/// inside the file. Saturating arithmetic throughout — an overflow here would
/// be a panic on hostile input (§9.6).
///
/// `clamped` means *bytes were lost*, so a zero-length range never sets it.
/// That is not pedantry: separated-debug-info files (`.debug` companions with
/// their contents stripped out) legitimately carry empty segments whose
/// offsets sit past the end of the shrunken file, and warning about those
/// would be crying wolf on a normal build artifact.
pub(crate) fn clamp_file_range(offset: u64, size: u64, file_len: u64) -> ClampedRange {
    if offset >= file_len {
        return ClampedRange {
            range: FileRange {
                start: file_len,
                len: 0,
            },
            clamped: size > 0,
            past_eof: true,
        };
    }
    let available = file_len - offset; // offset < file_len, so this cannot wrap
    let len = size.min(available);
    ClampedRange {
        range: FileRange { start: offset, len },
        clamped: len < size,
        past_eof: false,
    }
}

/// Clamp a declared virtual size to [`VSIZE_CAP`] (§4.1).
pub(crate) fn clamp_vsize(vsize: u64) -> (u64, bool) {
    if vsize > VSIZE_CAP {
        (VSIZE_CAP, true)
    } else {
        (vsize, false)
    }
}

/// Read one NUL-terminated name out of a string table's bytes.
///
/// **This is the only way a name may be read in this module** (§4.1). Every
/// name in every container format is "bytes at an offset into a table, up to
/// the next NUL", and every library API that resolves one — `object`'s
/// `StringTable::get`, `Sym::name`, `SectionTable::section_name`,
/// `ImportTable::hint_name`, `ExportTable::name_from_pointer`,
/// `Dyn::string`, and the version-table parser — scans to that NUL with no
/// bound but the size of the table. Nothing bounds *how many times* it is
/// done either, so the module kept rediscovering the same defect: a bounded
/// count of unbounded scans is quadratic in file size, six times over
/// (`.dynsym` names, `DT_NEEDED`, PE export names, PE import names, section
/// names in both backends, and the symbol-version table).
///
/// The bound is the only thing needed to close all of them: a name is
/// truncated to [`NAME_LEN_CAP`] anyway, so reading further than that could
/// never change the answer. Where a table has no terminator this returns the
/// truncation instead of refusing the name, which §4.1 prefers to dropping
/// the entry that carries it.
///
/// `None` means "there is no name here": the offset is past the end of the
/// table, or the table has no bytes at all.
///
/// `scripts/lint-wall.sh` and `clippy.toml` both enforce that the alternatives
/// stay unused; see the module header.
pub(crate) fn name_at(strings: &[u8], offset: u64) -> Option<&[u8]> {
    if strings.is_empty() {
        return None;
    }
    let rest = strings.get(usize::try_from(offset).ok()?..)?;
    let window = &rest[..rest.len().min(NAME_LEN_CAP + 1)];
    let end = window.iter().position(|b| *b == 0).unwrap_or(window.len());
    Some(&window[..end])
}

/// Decode a name from the file: lossy UTF-8, truncated to [`NAME_LEN_CAP`]
/// bytes on a character boundary.
///
/// Callers that retain the result in a per-entry collection must charge it to
/// a [`NameBudget`] instead of calling this directly (§9.6).
pub(crate) fn decode_name(raw: &[u8]) -> String {
    decode_capped(raw, NAME_LEN_CAP)
}

/// Lossily decode `raw` and return **at most `cap` bytes** of UTF-8.
///
/// The cap is applied after decoding, not before, because lossy decoding is
/// not length-preserving: every invalid byte becomes a three-byte `U+FFFD`, so
/// cutting the input at the cap and decoding used to return up to *three
/// times* the cap — 12,288-byte section names and 768-byte library names, from
/// caps documented as 4,096 and 256. Cutting the input first is still worth
/// doing (it bounds the work and the intermediate allocation); it just is not
/// the cap.
fn decode_capped(raw: &[u8], cap: usize) -> String {
    let cut = raw.len().min(cap);
    // `from_utf8_lossy` on a byte prefix can split a multi-byte sequence; the
    // replacement character it emits is harmless and the length stays bounded.
    let mut s = String::from_utf8_lossy(&raw[..cut]).into_owned();
    if s.len() > cap {
        let mut end = cap;
        while end > 0 && !s.is_char_boundary(end) {
            end -= 1;
        }
        s.truncate(end);
    }
    s
}

/// Lowercase a library name (§3.3: PE DLL names and ELF `DT_NEEDED` matches
/// are compared case-insensitively, so they are stored folded), truncated to
/// [`LIBRARY_NAME_CAP`] rather than [`NAME_LEN_CAP`].
///
/// ASCII-only folding on purpose: Unicode case folding is locale-adjacent and
/// library names are ASCII in every real image.
pub(crate) fn fold_library(raw: &[u8]) -> String {
    let mut s = decode_capped(raw, LIBRARY_NAME_CAP);
    s.make_ascii_lowercase();
    s
}

/// The [`NAME_BYTES_BUDGET`] allowance for one parse.
///
/// Every name that ends up in `ContainerParse` is charged here, so the total
/// is bounded no matter how many table entries point at how long a string.
/// Exhaustion is not an error: the caller stops filling that collection and
/// emits one [`ParseWarningCode::BudgetExhausted`], exactly like a count cap.
#[derive(Debug)]
pub(crate) struct NameBudget {
    remaining: usize,
    exhausted: bool,
}

impl Default for NameBudget {
    fn default() -> Self {
        NameBudget {
            remaining: NAME_BYTES_BUDGET,
            exhausted: false,
        }
    }
}

impl NameBudget {
    /// Decode and charge a name, or return `None` once the budget is spent.
    fn take(&mut self, raw: &[u8]) -> Option<String> {
        let name = decode_name(raw);
        self.charge(name.len())?;
        Some(name)
    }

    /// Decode, lowercase and charge a library name.
    fn take_library(&mut self, raw: &[u8]) -> Option<String> {
        let name = fold_library(raw);
        self.charge(name.len())?;
        Some(name)
    }

    fn charge(&mut self, len: usize) -> Option<()> {
        match self.remaining.checked_sub(len) {
            Some(left) => {
                self.remaining = left;
                Some(())
            }
            None => {
                self.exhausted = true;
                None
            }
        }
    }

    /// True once a name has been refused.
    fn is_exhausted(&self) -> bool {
        self.exhausted
    }
}

/// Interns library names so that one DLL costs one allocation, not one per
/// import (§9.6: the per-import clone was a 2 GiB amplification).
///
/// A `BTreeSet` rather than a hash map — `HashMap` is lint-banned in this
/// crate (§10 mechanism 3) — and rather than the sorted `Vec` this started
/// as: `IMPORT_CAP` lets a PE present 262,144 *distinct* DLL names, and a
/// sorted `Vec` fed them in descending order memmoves the whole table on every
/// insert (measured: 4.3 s for 262,144 names, 1.0 s for 130,000 — cleanly
/// quadratic). A set rather than a map because `Arc<str>: Borrow<str>`, so
/// lookups take a `&str` and each name is stored exactly once.
#[derive(Debug, Default)]
pub(crate) struct LibraryInterner {
    entries: std::collections::BTreeSet<Arc<str>>,
}

impl LibraryInterner {
    /// The empty library name — "unattributable" (§3.3) — costs nothing.
    fn empty(&mut self) -> Arc<str> {
        self.intern_str("")
    }

    fn intern_str(&mut self, name: &str) -> Arc<str> {
        if let Some(found) = self.entries.get(name) {
            return Arc::clone(found);
        }
        let arc: Arc<str> = Arc::from(name);
        self.entries.insert(Arc::clone(&arc));
        arc
    }

    /// Fold, charge and intern a raw library name. Returns the empty name when
    /// the name budget is spent — the import itself still counts, so the
    /// caller's cap accounting is unaffected.
    fn intern(&mut self, raw: &[u8], budget: &mut NameBudget) -> Arc<str> {
        // Charge only names not already interned: the second import from
        // `kernel32.dll` costs nothing.
        let folded = fold_library(raw);
        if let Some(found) = self.entries.get(folded.as_str()) {
            return Arc::clone(found);
        }
        match budget.charge(folded.len()) {
            Some(()) => self.intern_str(&folded),
            None => self.empty(),
        }
    }
}

/// Detect overlapping section file claims and record one aggregate warning.
///
/// Overlaps are legal in both formats (§4.1) and are kept; byte attribution
/// resolves them first-claim in §3.9 order, which is the classifier's job.
/// Sections with no file bytes cannot overlap and are skipped — this is why
/// `.tbss` sharing an offset with the next section is not reported.
pub(crate) fn detect_overlaps(sections: &[ParsedSection], warnings: &mut Warnings) {
    let mut order: Vec<usize> = (0..sections.len())
        .filter(|i| !sections[*i].file.is_empty())
        .collect();
    order.sort_by_key(|i| (sections[*i].file.start, sections[*i].file.len, *i));

    let mut pairs = 0u64;
    let mut first: Option<String> = None;
    for w in order.windows(2) {
        let (a, b) = (&sections[w[0]], &sections[w[1]]);
        if b.file.start < a.file.end() {
            pairs += 1;
            if first.is_none() {
                first = Some(format!(
                    "{:?} [{:#x},{:#x}) overlaps {:?} [{:#x},{:#x})",
                    a.name,
                    a.file.start,
                    a.file.end(),
                    b.name,
                    b.file.start,
                    b.file.end()
                ));
            }
        }
    }
    if let Some(detail) = first {
        warnings.push(
            ParseWarningCode::OverlappingSections,
            format!("{pairs} overlapping file-range pair(s); first: {detail}"),
        );
    }
}

/// Apply a count cap to a table, warning when it bites.
pub(crate) fn cap_count(declared: usize, cap: usize, what: &str, warnings: &mut Warnings) -> usize {
    if declared > cap {
        warnings.push(
            ParseWarningCode::SectionCountCapReached,
            format!("{what}: {declared} declared, truncated to {cap} in table order"),
        );
        cap
    } else {
        declared
    }
}
