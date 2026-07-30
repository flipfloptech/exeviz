//! The analysis pipeline (design §4) and the container → §3 schema mapping.
//!
//! §4 fixes the stage order: container parse → fused byte pass → function
//! discovery → CFG metrics → classification → strings → packer heuristic →
//! fingerprint → `finalize()`. This module owns that sequence and the join
//! between the stages' internal representations and the serialized schema.
//! Stages land PR by PR; the ones that have not landed leave their fields at
//! the empty-but-present values §3 defines for them, so the sidecar is a valid
//! `Features` at every point along the way.
//!
//! # What runs today
//!
//! | Stage | §4 | Status |
//! |---|---|---|
//! | container parse | §4.1 | [`crate::container`] |
//! | fused byte pass | §4.2–4.3 | [`crate::bytepass`] |
//! | function discovery | §4.4 | [`crate::discovery`] |
//! | CFG metrics | §4.5 | [`crate::cfg`] |
//! | classification | §4.6 | [`crate::classify`] |
//! | strings | §4.7 | [`crate::strings`] |
//! | packer heuristic | §4.9 | [`crate::classify::packer_check`] |
//! | fingerprint and sketch | §5 | [`crate::identity`] |
//! | `finalize()` | §3.9 | [`Features::finalize`] |
//!
//! Every stage §4 lists now runs. The schema carries no placeholder values.
//!
//! # Two deviations, and why
//!
//! The string scan is a **second linear pass over the file**, which §12.2
//! forbids in as many words. It is a documented deviation under the §2.4
//! mechanism — `DESIGN.md` §2.4.2, with the measurement and the reasons — and
//! [`crate::strings`]'s module docs carry the same note where the code is.
//!
//! ## §4's stage list
//!
//! §4 orders the stages "… → CFG metrics → classification → strings → packer
//! heuristic → …", but §4.6's precedence 5 *is* §4.7's output: the classifier
//! cannot run before the scanner it consumes. The scan therefore runs first
//! and classification second. Nothing observable changes — stage order is not
//! a schema property, and both stages are pure functions of their inputs — but
//! the list above is the order this module actually runs, not §4's.
//!
//! # The mapping is a rename, and the places where it is not
//!
//! §3.3 and the `container` module's own docs define most of this join
//! field-for-field — `ParsedSection::role` is `Section::kind`, `file.start` is
//! `file_off`, and so on. Four decisions are not renames and are made here,
//! each with its reasoning at the function that makes it:
//!
//! * `section_entropy_q` — §3.3's coverage-weighted mean over the byte
//!   pass's windows, taken through [`EntropyCurve::mean_q`] so that the
//!   producer and `Features::verify` share one implementation of the rule.
//! * `reloc_density` — §3.3 says "lowest loaded VA" and stops there;
//!   `loaded_va_span` states the whole rule the buckets need.
//! * `code_features` — §3.5 is filled by four stages now that §5.3's
//!   `norm_hash` is real, and this is the table of which fields each one owns.
//! * **where §5 runs** — this module's `assemble` rather than
//!   [`analyze_with`], because
//!   its inputs are the assembled container block and byte tier rather than
//!   the raw stage outputs. The reason that is safe (and normative) is
//!   §5.4's: `Container::canonical_import_blob` is byte-identical before and
//!   after `finalize()`.

use std::path::Path;

use crate::bytepass;
use crate::cfg;
use crate::classify;
use crate::container::{
    self, ContainerArch, ContainerError, ContainerFormat, ContainerParse, ParseWarningCode,
    SectionRole, SegmentRole,
};
use crate::discovery;
use crate::features::limits::{
    BYTE_CLASS_COUNT, MAX_RELOC_BUCKETS, NORM_HASH_HEX_LEN, TEXTURE_SPAN_BYTES,
};
use crate::features::{
    Arch, BinaryFormat, ByteFeatures, CodeFeatures, CodeTexture, Container, EntropyCurve, Export,
    Features, Function, Import, InputInfo, RelocDensity, Section, SectionKind, Segment,
    SegmentKind, Warning, WarningCode, ANALYSIS_VERSION, FEATURES_FORMAT_VERSION, TOOL_VERSION,
};
use crate::identity;
use crate::strings;

/// Analyze one input and return its finalized [`Features`] (§4).
///
/// `input_name` is the path the user named; only its last component reaches
/// the sidecar (§3.1 — `InputInfo::filename` is a basename), and the §3.3 name
/// cap is applied by `finalize()` like every other name.
///
/// # Errors
/// [`ContainerError`] — and only that. §9.1 makes container identification the
/// single fatal outcome: an empty file, a file that is neither ELF nor PE, or
/// one whose mandatory headers are unusable. Everything after identification
/// degrades into `Features::warnings` and the run still produces a sidecar.
/// (`--raw-salvage`, §4.10, is the opt-in that analyzes the first two of those
/// anyway; it lands with PR 17.)
///
/// # Panics
/// Only through [`Features::finalize`], and only on a structural invariant
/// violation — a bug in this crate, never a property of the input (§9.6). The
/// CLI turns that panic into exit code 4.
pub fn analyze(data: &[u8], input_name: &str) -> Result<Features, ContainerError> {
    analyze_with(data, input_name, Options::default())
}

/// [`analyze`] with the analysis options of §8.2.
///
/// One option exists today — `--no-prologue-scan` — and it governs discovery
/// phase 2 alone (§4.4.3). The signature is separate from [`analyze`] rather
/// than replacing it because *most* callers must not have a choice: the
/// fingerprint, `exeviz diff` and the golden harness are all defined over
/// flag-independent analysis (§5.6, §8.2), and a default-argument-shaped API
/// would make the flag-free path the one that has to remember.
///
/// # Errors
/// As [`analyze`].
///
/// # Panics
/// As [`analyze`].
pub fn analyze_with(
    data: &[u8],
    input_name: &str,
    options: Options,
) -> Result<Features, ContainerError> {
    // Stage 1 — container parse (§4.1). The only fatal stage there is.
    let parse = container::parse(data)?;
    // Stage 2 — the fused byte pass (§4.2). One traversal, all of Tier 1.
    let bytes = bytepass::run(data);
    // Stage 3 — two-phase function discovery (§4.4). Tier 2 only: the module
    // returns an empty result for an unsupported ISA or an image with no
    // executable bytes, which is exactly §3.1's empty-but-present `code`.
    let discovered = discovery::run(&parse, data, options.discovery);
    // Stage 4 — CFG metrics (§4.5). Reads discovery's function set and
    // re-walks its claimed bytes; empty-but-present when Tier 2 found
    // nothing, exactly like the stage before it.
    let metrics = cfg::run(&parse, data, &discovered);
    // Stage 5 — the string scan (§4.7). Before classification, because §4.6's
    // precedence 5 is this stage's output (see the module docs).
    let strings = strings::scan(data);
    // Stage 6 — semantic classification (§4.6): the gap-free class map and
    // §3.3's per-section tallies.
    let classified = classify::run(
        &parse,
        data,
        &bytes.entropy,
        &bytes.runs,
        &strings.spans,
        &discovered,
    );
    // Stage 7 — the packer heuristic (§4.9). A warning, never a failure.
    let packer = classify::packer_check(&parse, &bytes.entropy, data.len() as u64);
    Ok(assemble(Assembly {
        data,
        input_name,
        parse: &parse,
        bytes,
        discovered,
        metrics,
        strings,
        classified,
        packer,
    }))
}

/// What the CLI's analysis flags select (§8.2).
///
/// Deliberately not a bag of booleans that reaches every stage: the only flag
/// v1 has that can change analysis output at all is `--no-prologue-scan`, and
/// it reaches exactly one `if` (§4.4.3). `--raw-salvage` (§4.10) selects a
/// different pipeline rather than an option here, and every render flag stops
/// at the render stage (§7.2.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Options {
    /// Discovery options (§4.4).
    pub discovery: discovery::Options,
}

/// Every stage's output, on the way to [`assemble`].
///
/// One struct rather than nine parameters: the pipeline grew a stage in each
/// of PRs 4–7 and the signature grew with it.
struct Assembly<'a> {
    data: &'a [u8],
    input_name: &'a str,
    parse: &'a ContainerParse,
    bytes: bytepass::BytePass,
    discovered: discovery::Discovered,
    metrics: cfg::CfgMetrics,
    strings: strings::Scan,
    classified: classify::Classification,
    packer: Option<Warning>,
}

/// Build the schema value from the stage outputs and close it with §3.9's
/// `finalize()`.
fn assemble(stages: Assembly<'_>) -> Features {
    let Assembly {
        data,
        input_name,
        parse,
        bytes,
        discovered,
        metrics,
        strings,
        classified,
        packer,
    } = stages;
    let file_size = data.len() as u64;
    let entropy = bytes.entropy;

    let container = Container {
        sections: sections(parse, file_size, &entropy, &classified.tallies),
        segments: segments(parse),
        imports: imports(parse),
        exports: exports(parse),
        relocs: reloc_density(parse),
        strings: strings.sample,
    };
    let byte_features = ByteFeatures {
        entropy,
        value_curve: bytes.value_curve,
        digram: bytes.digram,
        trigram: bytes.trigram,
        class_map: classified.class_map,
    };

    // Stage 8 — fingerprint and sketch (§5). It runs here, after the container
    // block and the byte tier are assembled, because those two *are* its
    // inputs: §5.4 hashes `Container::canonical_import_blob` (byte-identical
    // before and after `finalize()`, which is what lets identity be computed
    // at this stage at all) and §5.6 hashes byte-pass products. It reads no
    // option: §5.6's invariant is that no identity input depends on a flag.
    let identified = identity::run(identity::Input {
        parse,
        data,
        discovered: &discovered,
        container: &container,
        bytes: &byte_features,
    });

    let mut features = Features {
        format_version: FEATURES_FORMAT_VERSION,
        analysis_version: ANALYSIS_VERSION,
        tool_version: TOOL_VERSION.to_owned(),
        input: InputInfo {
            filename: basename(input_name),
            file_size,
            file_blake3: blake3::hash(data).to_hex().to_string(),
            format: format_of(parse.format),
            arch: arch_of(&parse.arch),
            little_endian: parse.little_endian,
            entry_va: parse.entry_va,
        },
        identity: identified.identity,
        container,
        bytes: byte_features,
        code: code_features(&discovered, &metrics, &identified.norm_hashes),
        warnings: warnings(
            parse,
            &discovered,
            &metrics,
            &strings.warnings,
            &identified.warnings,
            packer,
        ),
        finalized: false,
    };
    features.finalize();
    features
}

/// `InputInfo::filename` is a basename (§3.1).
///
/// Taken here rather than trusted from the caller: the schema says basename,
/// and a full path in that field would put the analysing machine's directory
/// layout into the sidecar and into §7.4.5's furniture line.
fn basename(input_name: &str) -> String {
    Path::new(input_name).file_name().map_or_else(
        || input_name.to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

// ---------------------------------------------------------------------------
// Renames (§3.1, §3.3)
// ---------------------------------------------------------------------------

fn format_of(format: ContainerFormat) -> BinaryFormat {
    match format {
        ContainerFormat::Elf32 => BinaryFormat::Elf32,
        ContainerFormat::Elf64 => BinaryFormat::Elf64,
        ContainerFormat::Pe32 => BinaryFormat::Pe32,
        ContainerFormat::Pe32Plus => BinaryFormat::Pe32Plus,
    }
}

fn arch_of(arch: &ContainerArch) -> Arch {
    match arch {
        ContainerArch::X86 => Arch::X86,
        ContainerArch::X86_64 => Arch::X86_64,
        // §3.1: `Other` carries the object-crate architecture name, so the
        // sidecar records what was seen rather than "unknown".
        ContainerArch::Other(name) => Arch::Other(name.clone()),
    }
}

fn section_kind_of(role: SectionRole) -> SectionKind {
    match role {
        SectionRole::Code => SectionKind::Code,
        SectionRole::Data => SectionKind::Data,
        SectionRole::Rodata => SectionKind::Rodata,
        SectionRole::Bss => SectionKind::Bss,
        SectionRole::ImportTable => SectionKind::ImportTable,
        SectionRole::ExportTable => SectionKind::ExportTable,
        SectionRole::Relocations => SectionKind::Relocations,
        SectionRole::Resources => SectionKind::Resources,
        SectionRole::DebugInfo => SectionKind::DebugInfo,
        SectionRole::Symbols => SectionKind::Symbols,
        SectionRole::Strings => SectionKind::Strings,
        SectionRole::Header => SectionKind::Header,
        SectionRole::Other => SectionKind::Other,
    }
}

fn segment_kind_of(role: SegmentRole) -> SegmentKind {
    match role {
        SegmentRole::Load => SegmentKind::Load,
        SegmentRole::Dynamic => SegmentKind::Dynamic,
        SegmentRole::Interp => SegmentKind::Interp,
        SegmentRole::Note => SegmentKind::Note,
        SegmentRole::Tls => SegmentKind::Tls,
        SegmentRole::GnuStack => SegmentKind::GnuStack,
        SegmentRole::GnuRelro => SegmentKind::GnuRelro,
        SegmentRole::Other => SegmentKind::Other,
    }
}

/// §3.7's codes are §4.1's codes with the same names and the same relative
/// order, so this is a rename and the "code rank asc" sort survives it.
fn warning_code_of(code: ParseWarningCode) -> WarningCode {
    match code {
        ParseWarningCode::TruncatedFile => WarningCode::TruncatedFile,
        ParseWarningCode::MalformedSectionTable => WarningCode::MalformedSectionTable,
        ParseWarningCode::SectionClamped => WarningCode::SectionClamped,
        ParseWarningCode::OverlappingSections => WarningCode::OverlappingSections,
        ParseWarningCode::MalformedImports => WarningCode::MalformedImports,
        ParseWarningCode::MalformedRelocs => WarningCode::MalformedRelocs,
        ParseWarningCode::NoSymbols => WarningCode::NoSymbols,
        ParseWarningCode::BudgetExhausted => WarningCode::BudgetExhausted,
        ParseWarningCode::SectionCountCapReached => WarningCode::SectionCountCapReached,
    }
}

/// Sections (§3.3), in table order with provisional indices — `finalize()`
/// sorts them and assigns the real ones (§3.9).
///
/// `tallies` is §4.6's output, one entry per section **in this same order**,
/// so the two are zipped by position exactly as the CFG metrics are.
fn sections(
    parse: &ContainerParse,
    file_size: u64,
    entropy: &EntropyCurve,
    tallies: &[[u64; BYTE_CLASS_COUNT]],
) -> Vec<Section> {
    parse
        .sections
        .iter()
        .enumerate()
        .map(|(position, section)| Section {
            index: provisional_index(position),
            name: section.name.clone(),
            kind: section_kind_of(section.role),
            va: section.va,
            vsize: section.vsize,
            file_off: section.file.start,
            file_size: section.file.len,
            perms: section.perms,
            entropy_q: section_entropy_q(
                entropy,
                file_size,
                section.file.start,
                section.file.end(),
            ),
            // §4.6's tally, by position. The fallback is unreachable —
            // `classify::run` produces one entry per parsed section — and
            // zeros are what a section with no file bytes carries anyway.
            class_tally: tallies
                .get(position)
                .copied()
                .unwrap_or([0; BYTE_CLASS_COUNT]),
        })
        .collect()
}

/// §3.3's `Section::entropy_q`: the coverage-weighted mean of the byte pass's
/// windows over the section's file range, or `0` where there is no answer.
///
/// Taken through [`EntropyCurve::mean_q`] rather than recomputed, for two
/// reasons that are really one: there is no second entropy pass (§3.3), and
/// `Features::verify` checks this field against exactly that call — a private
/// reimplementation here would be a second rule that happens to agree until it
/// does not. The `0` is normative rather than a fallback: a section with no
/// file bytes (`.bss` is `SHT_NOBITS`, so essentially every ELF has one) has
/// no mean, and §3.3 fixes the value the schema records for it.
fn section_entropy_q(entropy: &EntropyCurve, file_size: u64, start: u64, end: u64) -> u16 {
    entropy.mean_q(file_size, start, end).unwrap_or(0)
}

/// Segments (§3.3), in table order with provisional indices.
fn segments(parse: &ContainerParse) -> Vec<Segment> {
    parse
        .segments
        .iter()
        .enumerate()
        .map(|(position, segment)| Segment {
            index: provisional_index(position),
            kind: segment_kind_of(segment.role),
            raw_kind: segment.raw_kind,
            va: segment.va,
            vsize: segment.vsize,
            file_off: segment.file.start,
            file_size: segment.file.len,
            perms: segment.perms,
        })
        .collect()
}

/// Imports (§3.3), in table order with provisional indices.
///
/// The library name is materialized once per import, which is what §3.3's
/// owned `String` costs; the parser's 256-byte `LIBRARY_NAME_CAP` is what
/// keeps that bounded (67 MiB at its own import cap) without this mapping
/// needing a cache. `call_count` stays 0: it is the call-graph aggregate
/// `finalize()` recomputes from `code.call_edges` (§3.9 step 3), which PR 6
/// fills.
fn imports(parse: &ContainerParse) -> Vec<Import> {
    parse
        .imports
        .iter()
        .enumerate()
        .map(|(position, import)| Import {
            index: provisional_index(position),
            library: import.library.to_string(),
            symbol: import.symbol.clone(),
            call_count: 0,
        })
        .collect()
}

/// Exports (§3.3). A forwarder's `va` is 0, which is the address it has in
/// this image; the flag itself has no schema home and is dropped.
fn exports(parse: &ContainerParse) -> Vec<Export> {
    parse
        .exports
        .iter()
        .map(|export| Export {
            name: export.name.clone(),
            va: export.va,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Code tier (§3.5) — the discovery → schema mapping
// ---------------------------------------------------------------------------

/// Map §4.4's discovery output and §4.5's metrics into §3.5's `CodeFeatures`.
///
/// **Which stage owns which field**, since the code tier is filled by three of
/// them and a reader has to be able to tell them apart:
///
/// | field | owner | value here |
/// |---|---|---|
/// | `entry_va`, `ranges`, `claimed_len`, `name`, `discovery`, `fingerprint_member`, `instr_count` | §4.4 discovery | measured |
/// | `basic_blocks`, `cfg_edges`, `cyclomatic`, `loop_depth_max`, `branch_count`, `opclass_mix_b64`, `len_hist`, `call_edges`, `opclass_totals` | §4.5 CFG metrics | measured |
/// | `norm_hash` | §5.3 normalization | measured |
/// | `callees_out`, `callers_in`, `Import::call_count` | `finalize()` (§3.9 step 3) | recomputed there |
///
/// **No placeholders are left.** PR 5's `basic_blocks = 1, cyclomatic = 1` pair
/// went with PR 6, and PR 8 replaced the 32-zero `norm_hash` PR 5 left here
/// with §5.3's digest — the last field in the code tier that was not a
/// measurement.
///
/// The metrics and the hashes both arrive as lists **parallel to
/// `discovered.functions`**, so all three are zipped by position rather than
/// looked up by address.
fn code_features(
    discovered: &discovery::Discovered,
    metrics: &cfg::CfgMetrics,
    norm_hashes: &[String],
) -> CodeFeatures {
    CodeFeatures {
        functions: discovered
            .functions
            .iter()
            .enumerate()
            .map(|(position, function)| {
                let measured = metrics_for(metrics, position);
                Function {
                    index: provisional_index(position),
                    entry_va: function.entry_va,
                    ranges: function.ranges.clone(),
                    claimed_len: function.claimed_len,
                    name: function.name.clone(),
                    discovery: function.discovery,
                    fingerprint_member: function.fingerprint_member,
                    norm_hash: norm_hash_for(norm_hashes, position),
                    instr_count: function.instr_count,
                    basic_blocks: measured.basic_blocks,
                    cfg_edges: measured.cfg_edges,
                    cyclomatic: measured.cyclomatic,
                    loop_depth_max: measured.loop_depth_max,
                    branch_count: measured.branch_count,
                    opclass_mix_b64: Function::encode_opclass_mix(&measured.opclass_mix),
                    len_hist: measured.len_hist,
                    callees_out: 0,
                    callers_in: 0,
                }
            })
            .collect(),
        call_edges: metrics.call_edges.clone(),
        thunks: discovered.thunks.clone(),
        texture: CodeTexture {
            span_bytes: TEXTURE_SPAN_BYTES,
            runs: discovered.texture.clone(),
        },
        opclass_totals: metrics.opclass_totals,
    }
}

/// §5.3's hash for one function, by position.
///
/// The fallback is the 32 zeros PR 5 shipped as a placeholder, and it is
/// unreachable: [`identity::run`] returns one hash per discovered function.
/// `Features::verify` requires 32 lower-case hex characters whatever happens,
/// and zero is the value no BLAKE3 prefix takes — so a bug here shows up as a
/// visibly impossible hash rather than as a panic (§9.6).
fn norm_hash_for(norm_hashes: &[String], position: usize) -> String {
    norm_hashes
        .get(position)
        .cloned()
        .unwrap_or_else(|| "0".repeat(NORM_HASH_HEX_LEN))
}

/// The §4.5 metrics for one function, by position.
///
/// The fallback is §4.5's one-block minimum rather than zeros: a function
/// exists because it claimed bytes, so `basic_blocks = 0` would be false, and
/// §4.5.1's closed form would turn it into a cyclomatic complexity of 2 that
/// is false as well. `cfg::run` produces exactly one entry per discovered
/// function, so this branch is unreachable — and unreachable is exactly where
/// an index panic ships (§9.6).
fn metrics_for(metrics: &cfg::CfgMetrics, position: usize) -> cfg::FunctionMetrics {
    metrics
        .functions
        .get(position)
        .cloned()
        .unwrap_or_else(|| cfg::CfgMetrics::none(1).functions.swap_remove(0))
}

/// Warnings (§3.7), plus the one this stage can state on its own.
///
/// `UnsupportedIsaTier2` is emitted here, for a non-x86 image, because it is a
/// fact the container parse establishes and v1 will never decode those
/// architectures (§1.2, §9.2) — the sidecar should say so rather than leave a
/// reader to infer it from an empty `code` tier. Discovery, the CFG stage, the
/// string scan and §4.9's heuristic emit their own; none of them says anything
/// about the ISA, which the container already established. §4.6 emits none:
/// see [`classify::Classification`].
fn warnings(
    parse: &ContainerParse,
    discovered: &discovery::Discovered,
    metrics: &cfg::CfgMetrics,
    strings: &[Warning],
    identity: &[Warning],
    packer: Option<Warning>,
) -> Vec<Warning> {
    let mut warnings: Vec<Warning> = parse
        .warnings
        .iter()
        .map(|warning| Warning::new(warning_code_of(warning.code), warning.detail.clone()))
        .collect();
    if let ContainerArch::Other(name) = &parse.arch {
        warnings.push(Warning::new(
            WarningCode::UnsupportedIsaTier2,
            format!("{name}: Tier 2 analysis is x86 and x86-64 only (§1.2); Tier 1 is complete"),
        ));
    }
    warnings.extend(discovered.warnings.iter().cloned());
    warnings.extend(metrics.warnings.iter().cloned());
    warnings.extend(strings.iter().cloned());
    warnings.extend(identity.iter().cloned());
    warnings.extend(packer);
    warnings
}

/// Provisional index for a producer's collection (§3.9): position in table
/// order. `finalize()` sorts and re-assigns; these only have to be unique.
fn provisional_index(position: usize) -> u32 {
    u32::try_from(position).unwrap_or(u32::MAX)
}

// ---------------------------------------------------------------------------
// Relocation density (§3.3)
// ---------------------------------------------------------------------------

/// Bucket the parsed relocation VAs into §3.3's `RelocDensity`.
///
/// §3.3 defines the shape (4,096-byte buckets doubled until at most 65,536 of
/// them, saturating `u16` counts, `base_va` the lowest loaded VA) and leaves
/// two questions the buckets cannot avoid; both are answered here.
///
/// * **What span do the buckets cover?** [`loaded_va_span`]: from the lowest
///   loaded VA to the highest, over segments if the image has any and over
///   sections otherwise.
/// * **What happens to a relocation outside it?** It is counted in `total` and
///   in no bucket. A relocation that patches an address the image does not
///   map is a malformed table (§4.1's own corpus has them), and the
///   alternatives are worse: widening the span to fit one hostile VA at
///   `2^63` would coarsen every bucket in the file to `2^48` bytes and erase
///   the density that is the field's whole purpose, while clamping it into the
///   edge bucket would invent a relocation at an address that has none.
///   `total` stays honest either way, and it is what §3.3 documents as the
///   count.
fn reloc_density(parse: &ContainerParse) -> RelocDensity {
    let total = parse.relocs.len() as u64;
    let Some((base_va, end_va)) = loaded_va_span(parse) else {
        // Nothing is mapped, so there is nowhere to bucket: the vacuous
        // density §4.10 also uses, with the real total.
        return RelocDensity {
            total,
            ..RelocDensity::empty()
        };
    };

    let span = end_va.saturating_sub(base_va);
    let bucket_bytes = RelocDensity::bucket_bytes_for(span);
    // ≤ MAX_RELOC_BUCKETS by the doubling rule, and the `min` says so to the
    // allocator as well as to the reader (§9.6: no unbounded allocation).
    let buckets = usize::try_from(span.div_ceil(bucket_bytes).min(MAX_RELOC_BUCKETS)).unwrap_or(0);
    let mut counts = vec![0u16; buckets];
    for reloc in &parse.relocs {
        let Some(offset) = reloc.va.checked_sub(base_va) else {
            continue;
        };
        let bucket = usize::try_from(offset / bucket_bytes).unwrap_or(usize::MAX);
        if let Some(count) = counts.get_mut(bucket) {
            *count = count.saturating_add(1);
        }
    }
    RelocDensity::from_counts(bucket_bytes, base_va, &counts, total)
}

/// The image's loaded VA span, `[lowest, highest)`, or `None` when nothing is
/// mapped.
///
/// Segments are the loaded view where the container has one (ELF `PT_LOAD`,
/// and the PE backend reports one segment per mapped section), so they are
/// preferred; sections are the fallback for an ELF with no program headers —
/// a relocatable object, or a hostile file whose `e_phnum` is zero. Only
/// entries with a nonzero virtual size participate: a zero-size segment
/// declares no addresses, and letting one at VA 0 set the base would put the
/// whole image in the last bucket.
fn loaded_va_span(parse: &ContainerParse) -> Option<(u64, u64)> {
    let from_segments = parse
        .segments
        .iter()
        .filter(|segment| segment.role == SegmentRole::Load && segment.vsize > 0)
        .map(|segment| (segment.va, segment.va.saturating_add(segment.vsize)))
        .fold(None, widen_span);
    if from_segments.is_some() {
        return from_segments;
    }
    parse
        .sections
        .iter()
        .filter(|section| section.vsize > 0)
        .map(|section| (section.va, section.va.saturating_add(section.vsize)))
        .fold(None, widen_span)
}

/// Extend a `[lowest, highest)` accumulator by one range.
fn widen_span(span: Option<(u64, u64)>, (start, end): (u64, u64)) -> Option<(u64, u64)> {
    match span {
        Some((low, high)) => Some((low.min(start), high.max(end))),
        None => Some((start, end)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::container::{
        FileRange, ParsedReloc, ParsedSection, ParsedSegment, PERM_R, PERM_W, PERM_X,
    };

    /// A parse with nothing in it, for the mapping decisions that only look at
    /// one collection.
    fn empty_parse() -> ContainerParse {
        ContainerParse {
            format: ContainerFormat::Elf64,
            arch: ContainerArch::X86_64,
            little_endian: true,
            entry_va: 0,
            image_base: 0,
            sections: Vec::new(),
            segments: Vec::new(),
            imports: Vec::new(),
            exports: Vec::new(),
            symbols: Vec::new(),
            relocs: Vec::new(),
            exception_table: None,
            tls_directory: None,
            needed_libraries: Vec::new(),
            header_ranges: Vec::new(),
            has_symbols: false,
            warnings: Vec::new(),
        }
    }

    fn section(va: u64, vsize: u64) -> ParsedSection {
        ParsedSection {
            name: ".text".to_owned(),
            role: SectionRole::Code,
            va,
            vsize,
            file: FileRange { start: 0, len: 0 },
            perms: PERM_R | PERM_X,
            raw_type: 1,
            raw_flags: 0,
        }
    }

    fn segment(role: SegmentRole, va: u64, vsize: u64) -> ParsedSegment {
        ParsedSegment {
            role,
            raw_kind: 1,
            va,
            vsize,
            file: FileRange { start: 0, len: 0 },
            perms: PERM_R | PERM_W,
        }
    }

    #[test]
    fn the_filename_is_a_basename() {
        assert_eq!(basename("/usr/bin/ls"), "ls");
        assert_eq!(basename("ls"), "ls");
        assert_eq!(basename("./a/b/c.exe"), "c.exe");
        // A path with no final component keeps whatever was given rather than
        // producing an empty filename.
        assert_eq!(basename("/"), "/");
        assert_eq!(basename(""), "");
    }

    #[test]
    fn the_loaded_span_prefers_segments_and_falls_back_to_sections() {
        let mut parse = empty_parse();
        assert_eq!(loaded_va_span(&parse), None);

        // Sections alone: the span is theirs.
        parse.sections = vec![section(0x40_0000, 0x1000), section(0x40_2000, 0x800)];
        assert_eq!(loaded_va_span(&parse), Some((0x40_0000, 0x40_2800)));

        // A zero-size section at VA 0 must not drag the base down — it maps no
        // addresses at all.
        parse.sections.push(section(0, 0));
        assert_eq!(loaded_va_span(&parse), Some((0x40_0000, 0x40_2800)));

        // Segments win when there are any loadable ones …
        parse.segments = vec![
            segment(SegmentRole::GnuStack, 0, 0),
            segment(SegmentRole::Load, 0x60_0000, 0x2000),
        ];
        assert_eq!(loaded_va_span(&parse), Some((0x60_0000, 0x60_2000)));
        // … but a program header table with no PT_LOAD is not a loaded view.
        parse.segments = vec![segment(SegmentRole::Note, 0x70_0000, 0x40)];
        assert_eq!(loaded_va_span(&parse), Some((0x40_0000, 0x40_2800)));
    }

    #[test]
    fn relocations_are_bucketed_over_the_loaded_span() {
        let mut parse = empty_parse();
        parse.segments = vec![segment(SegmentRole::Load, 0x40_0000, 3 * 4_096)];
        parse.relocs = vec![
            ParsedReloc {
                va: 0x40_0000,
                raw_type: 1,
            },
            ParsedReloc {
                va: 0x40_0004,
                raw_type: 1,
            },
            ParsedReloc {
                va: 0x40_2000,
                raw_type: 1,
            },
        ];
        let density = reloc_density(&parse);
        assert_eq!(density.base_va, 0x40_0000);
        assert_eq!(density.bucket_bytes, 4_096);
        assert_eq!(density.total, 3);
        assert_eq!(density.counts().expect("decodes"), vec![2, 0, 1]);
    }

    #[test]
    fn relocations_outside_the_loaded_span_are_counted_but_not_bucketed() {
        let mut parse = empty_parse();
        parse.segments = vec![segment(SegmentRole::Load, 0x40_0000, 4_096)];
        parse.relocs = vec![
            ParsedReloc {
                va: 0x40_0010,
                raw_type: 1,
            },
            // Below the base and far past the end: a malformed table (§4.1),
            // which must neither panic nor invent a bucket.
            ParsedReloc { va: 0, raw_type: 1 },
            ParsedReloc {
                va: u64::MAX,
                raw_type: 1,
            },
        ];
        let density = reloc_density(&parse);
        assert_eq!(density.total, 3, "total counts every relocation parsed");
        assert_eq!(density.counts().expect("decodes"), vec![1]);
    }

    /// §3.3's doubling rule, at the span it exists for: sections near 0 and
    /// near 2^63. The bucket count must stay inside the cap and the counts
    /// must stay allocatable.
    #[test]
    fn a_hostile_virtual_address_span_stays_bounded() {
        let mut parse = empty_parse();
        parse.sections = vec![section(0, 0x1000), section(1 << 63, 0x1000)];
        parse.relocs = vec![
            ParsedReloc { va: 0, raw_type: 1 },
            ParsedReloc {
                va: 1 << 63,
                raw_type: 1,
            },
        ];
        let density = reloc_density(&parse);
        assert_eq!(density.base_va, 0);
        assert!(density.bucket_bytes.is_power_of_two());
        let counts = density.counts().expect("decodes");
        assert!(counts.len() as u64 <= MAX_RELOC_BUCKETS);
        assert_eq!(counts.iter().map(|c| u64::from(*c)).sum::<u64>(), 2);
    }

    /// Nothing mapped: the vacuous density of §4.10, with the real total.
    #[test]
    fn an_unmapped_image_gets_the_vacuous_density() {
        let mut parse = empty_parse();
        parse.relocs = vec![ParsedReloc { va: 7, raw_type: 1 }];
        let density = reloc_density(&parse);
        assert_eq!(density.bucket_bytes, 4_096);
        assert_eq!(density.base_va, 0);
        assert_eq!(density.total, 1);
        assert!(density.counts().expect("decodes").is_empty());
    }
}
