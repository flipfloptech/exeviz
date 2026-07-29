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
//! # Panics are bugs (§9.6)
//!
//! No input, however hostile, may panic this module, allocate without a bound,
//! or overflow an integer. Every offset computation uses checked or saturating
//! arithmetic, every collection has a documented cap, and the test suite
//! includes truncation and byte-flip sweeps over the whole corpus with
//! overflow checks on.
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

/// Maximum imports retained. Beyond this the table is a denial-of-service
/// vector rather than a description of a program.
pub const IMPORT_CAP: usize = 262_144;

/// Maximum exports retained.
pub const EXPORT_CAP: usize = 262_144;

/// Maximum relocation entries retained. `RelocDensity` (§3.3) only ever needs
/// a bucketed count, so a truncated tail costs density accuracy, nothing else.
pub const RELOC_CAP: usize = 4_194_304;

/// Maximum length in bytes of any name taken from the file.
///
/// Section, symbol and library names come from string tables the file itself
/// delimits; a hostile file can point one at a megabyte of text. Names are
/// truncated to this many bytes (on a UTF-8 boundary after lossy decoding).
pub const NAME_LEN_CAP: usize = 4_096;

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
/// Schema mapping (§3.3 `Import`): `library` and `symbol` pass through;
/// `call_count` is filled from the call graph, and `index` by `finalize()`.
/// `iat_va` is dropped by the mapping but is what PE thunk resolution (§4.4.2
/// seed kind 4) needs, so it is recorded here where the tables are already in
/// hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedImport {
    /// Library name, lowercased (§3.3). Empty when unresolvable — an ELF
    /// import with no version information cannot be attributed to a
    /// `DT_NEEDED` entry.
    pub library: String,
    /// Symbol name, case preserved. PE ordinal-only imports are recorded as
    /// `#<ordinal>`.
    pub symbol: String,
    /// PE only: virtual address of this symbol's import-address-table slot.
    pub iat_va: Option<u64>,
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
    /// Relocation targets in table order.
    pub relocs: Vec<ParsedReloc>,
    /// File ranges occupied by container headers and their tables — the
    /// `Header` class of §4.6, "reported by the parser".
    pub header_ranges: Vec<FileRange>,
    /// True when the image carries symbols usable as discovery seeds.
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

/// Decode a name from the file: lossy UTF-8, truncated to [`NAME_LEN_CAP`]
/// bytes on a character boundary.
pub(crate) fn decode_name(raw: &[u8]) -> String {
    let cut = raw.len().min(NAME_LEN_CAP);
    // `from_utf8_lossy` on a byte prefix can split a multi-byte sequence; the
    // replacement character it emits is harmless and the length stays bounded.
    String::from_utf8_lossy(&raw[..cut]).into_owned()
}

/// Lowercase a library name (§3.3: PE DLL names and ELF `DT_NEEDED` matches
/// are compared case-insensitively, so they are stored folded).
///
/// ASCII-only folding on purpose: Unicode case folding is locale-adjacent and
/// library names are ASCII in every real image.
pub(crate) fn fold_library(raw: &[u8]) -> String {
    let mut s = decode_name(raw);
    s.make_ascii_lowercase();
    s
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
