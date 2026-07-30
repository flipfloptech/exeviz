//! Canonical serialization (design §3.10) and the invariants that make the
//! sidecar byte-stable: no floats (B2, §2.2), declared field order, enum wire
//! form, and round-trip identity (§11.5a, §11.8).
//!
//! These tests are deliberately *invariant* tests rather than exercises: each
//! one asserts a property the schema promises, on a sample built to touch
//! every field.

mod support;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use exeviz_core::features::{
    Arch, BinaryFormat, CallTarget, Discovery, Features, FingerprintKind, SectionKind, SeedKind,
    SegmentKind, StringKind, ThunkKind, WarningCode,
};
use support::{minimal_features, rich_features};

// ---------------------------------------------------------------------------
// B2 — no floating point anywhere in the schema
// ---------------------------------------------------------------------------

/// §3.10 / §11.8: deserialize the sidecar into `serde_json::Value` and assert
/// every `Number` is an integer. A float in the tree would mean a quantization
/// rule was skipped, and with it the cross-platform byte stability of §10.6.
#[test]
fn no_float_numbers_in_the_serialized_tree() {
    for features in [minimal_features(), rich_features()] {
        let json = features.to_canonical_json();
        let value: serde_json::Value = serde_json::from_str(&json).expect("canonical JSON parses");
        let mut floats = Vec::new();
        walk_numbers(&value, "$", &mut floats);
        assert!(
            floats.is_empty(),
            "floating-point numbers in the sidecar: {floats:?}"
        );
        // And, belt-and-braces, no number token carries a decimal point or an
        // exponent — the textual form of the same claim.
        assert!(!json_number_tokens(&json)
            .iter()
            .any(|token| { token.contains('.') || token.contains('e') || token.contains('E') }));
    }
}

/// The `serde_json::Value` walk only sees fields a sample populates. This
/// source scan covers the rest: no float type may appear in the schema modules
/// at all (B2, §2.2).
///
/// The module list is **discovered**, not written down: a hardcoded list is
/// complete exactly until someone adds a module, and PRs 4–8 each want to add
/// one. Every `*.rs` under `src/features`, at any depth, is scanned.
#[test]
fn no_float_types_in_the_schema_source() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/features");
    let mut sources = Vec::new();
    collect_rust_sources(&root, &mut sources);
    sources.sort();

    // Sanity: the walk found the tree, not an empty directory from a wrong path.
    assert!(
        sources.len() >= 11,
        "expected the schema modules under {}, found {}",
        root.display(),
        sources.len()
    );
    for expected in ["mod.rs", "bytes.rs", "code.rs", "finalize.rs", "quant.rs"] {
        assert!(
            sources.iter().any(|path| path.ends_with(expected)),
            "{expected} missing from the discovered module list"
        );
    }

    for path in &sources {
        let source = std::fs::read_to_string(path).expect("schema module is readable");
        for (number, line) in source.lines().enumerate() {
            // Prose may name what it forbids; code may not use it.
            let code = line.split("//").next().unwrap_or("");
            for float in ["f32", "f64"] {
                assert!(
                    !contains_word(code, float),
                    "{}:{}: float type `{float}` in the schema (B2, §2.2): {line}",
                    path.display(),
                    number + 1
                );
            }
        }
    }
}

/// Every `*.rs` under `directory`, recursively.
fn collect_rust_sources(directory: &Path, into: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(directory)
        .unwrap_or_else(|error| panic!("reading {}: {error}", directory.display()));
    for entry in entries {
        let path = entry.expect("directory entry").path();
        if path.is_dir() {
            collect_rust_sources(&path, into);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            into.push(path);
        }
    }
}

// ---------------------------------------------------------------------------
// §3.10 — canonical form
// ---------------------------------------------------------------------------

/// Canonical form is compact: no whitespace outside string literals.
#[test]
fn canonical_form_is_compact() {
    let json = rich_features().to_canonical_json();
    let mut in_string = false;
    let mut escaped = false;
    for byte in json.bytes() {
        if in_string {
            match byte {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => in_string = false,
                _ => {}
            }
            continue;
        }
        if byte == b'"' {
            in_string = true;
            continue;
        }
        assert!(
            !byte.is_ascii_whitespace(),
            "whitespace outside a string in the canonical form"
        );
    }
}

/// `--pretty` exists for humans and is explicitly non-canonical (§3.10), but
/// it must still describe the same value.
#[test]
fn pretty_form_is_non_canonical_but_equivalent() {
    let features = rich_features();
    let pretty = features.to_pretty_json();
    assert_ne!(pretty, features.to_canonical_json());
    assert!(pretty.contains('\n'));
    assert_eq!(Features::from_json_str(&pretty).unwrap(), features);
}

/// §11.5(a): `Features` → JSON → parse → re-serialize is byte-identical, and
/// the parsed value equals the original.
#[test]
fn round_trip_is_byte_identical() {
    for features in [minimal_features(), rich_features()] {
        let json = features.to_canonical_json();
        let parsed = Features::from_json_str(&json).expect("sidecar parses");
        assert_eq!(
            parsed.to_canonical_json(),
            json,
            "re-serialization must be byte-identical"
        );
        assert_eq!(
            parsed, features,
            "a parsed sidecar equals the value that wrote it"
        );
        // A parsed sidecar is finalized by construction, and still verifies.
        assert!(parsed.finalized);
        parsed.verify().expect("a canonical sidecar verifies");
        // Bytes and string agree.
        assert_eq!(features.to_canonical_bytes(), json.as_bytes());
        assert_eq!(
            Features::from_json_slice(json.as_bytes()).unwrap(),
            features
        );
    }
}

/// §3.10: the schema contains only structs, sequences, strings, booleans and
/// integers — no maps. A JSON object in the tree is therefore always a struct
/// whose keys are the declared field names, which is what makes the
/// field-order test below meaningful.
#[test]
fn every_object_key_is_a_declared_field_name() {
    let json = rich_features().to_canonical_json();
    let root = parse_ordered(&json);
    let mut seen = BTreeSet::new();
    collect_keys(&root, &mut seen);
    // Every key is a snake_case identifier: no dynamic map keys (addresses,
    // names, hashes) can appear, because there are no maps.
    for key in &seen {
        assert!(
            key.bytes()
                .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'_')),
            "non-identifier object key {key:?}: a map leaked into the schema (§3.10)"
        );
    }
    assert!(seen.contains("format_version") && seen.contains("norm_hash"));
}

/// The declared-field-order test of §11.8. Declaration order *is* the
/// serialized order (§3.10), so this table is the schema's field order written
/// down twice — once in the types, once here — and any reordering must be a
/// deliberate `FEATURES_FORMAT_VERSION` bump.
#[test]
fn fields_serialize_in_declaration_order() {
    let json = rich_features().to_canonical_json();
    let root = parse_ordered(&json);

    assert_keys(
        &root,
        &[
            "format_version",
            "analysis_version",
            "tool_version",
            "input",
            "identity",
            "container",
            "bytes",
            "code",
            "warnings",
        ],
        "Features",
    );
    assert_keys(
        field(&root, "input"),
        &[
            "filename",
            "file_size",
            "file_blake3",
            "format",
            "arch",
            "little_endian",
            "entry_va",
        ],
        "InputInfo",
    );
    let identity = field(&root, "identity");
    assert_keys(
        identity,
        &[
            "kind",
            "fingerprint",
            "normalization_version",
            "sketch",
            "discovery",
        ],
        "Identity",
    );
    assert_keys(
        field(identity, "discovery"),
        &[
            "canonical_function_count",
            "canonical_code_bytes",
            "phase2_function_count",
            "seeds_used",
            "prologue_scan_enabled",
            "decode_budget_hit",
        ],
        "DiscoveryProvenance",
    );

    let container = field(&root, "container");
    assert_keys(
        container,
        &[
            "sections", "segments", "imports", "exports", "relocs", "strings",
        ],
        "Container",
    );
    assert_keys(
        element(field(container, "sections"), 0),
        &[
            "index",
            "name",
            "kind",
            "va",
            "vsize",
            "file_off",
            "file_size",
            "perms",
            "entropy_q",
            "class_tally",
        ],
        "Section",
    );
    assert_keys(
        element(field(container, "segments"), 0),
        &[
            "index",
            "kind",
            "raw_kind",
            "va",
            "vsize",
            "file_off",
            "file_size",
            "perms",
        ],
        "Segment",
    );
    assert_keys(
        element(field(container, "imports"), 0),
        &["index", "library", "symbol", "call_count"],
        "Import",
    );
    assert_keys(
        element(field(container, "exports"), 0),
        &["name", "va"],
        "Export",
    );
    assert_keys(
        field(container, "relocs"),
        &["bucket_bytes", "base_va", "counts_b64", "total"],
        "RelocDensity",
    );
    let strings = field(container, "strings");
    assert_keys(
        strings,
        &["total_count", "total_bytes", "sample"],
        "StringSample",
    );
    assert_keys(
        element(field(strings, "sample"), 0),
        &["file_off", "len", "kind", "text"],
        "StringRef",
    );

    let bytes = field(&root, "bytes");
    assert_keys(
        bytes,
        &["entropy", "value_curve", "digram", "trigram", "class_map"],
        "ByteFeatures",
    );
    assert_keys(
        field(bytes, "entropy"),
        &["window", "values_q"],
        "EntropyCurve",
    );
    assert_keys(
        field(bytes, "value_curve"),
        &["window", "values_b64"],
        "ValueCurve",
    );
    assert_keys(field(bytes, "digram"), &["counts_b64"], "DigramField");
    assert_keys(
        field(bytes, "trigram"),
        &["stride", "points_b64"],
        "TrigramCloud",
    );
    assert_keys(field(bytes, "class_map"), &["runs_b64"], "ClassMap");

    let code = field(&root, "code");
    assert_keys(
        code,
        &[
            "functions",
            "call_edges",
            "thunks",
            "texture",
            "opclass_totals",
        ],
        "CodeFeatures",
    );
    assert_keys(
        element(field(code, "functions"), 0),
        &[
            "index",
            "entry_va",
            "ranges",
            "claimed_len",
            "name",
            "discovery",
            "fingerprint_member",
            "norm_hash",
            "instr_count",
            "basic_blocks",
            "cfg_edges",
            "cyclomatic",
            "loop_depth_max",
            "branch_count",
            "opclass_mix_b64",
            "len_hist",
            "callees_out",
            "callers_in",
        ],
        "Function",
    );
    assert_keys(
        element(field(code, "call_edges"), 0),
        &["from", "to", "count"],
        "CallEdge",
    );
    assert_keys(
        element(field(code, "thunks"), 0),
        &["va", "import", "kind"],
        "Thunk",
    );
    let texture = field(code, "texture");
    assert_keys(texture, &["span_bytes", "runs"], "CodeTexture");
    assert_keys(
        element(field(texture, "runs"), 0),
        &[
            "section",
            "start_va",
            "count",
            "instr_count_b64",
            "len_sum_b64",
            "len_sq_sum_b64",
        ],
        "TextureRun",
    );

    assert_keys(
        element(field(&root, "warnings"), 0),
        &["code", "detail"],
        "Warning",
    );
}

/// §3.10: enums serialize as their variant-name strings, and `Other(String)`
/// as `{"other": "..."}` — which pins the convention to snake_case. Every
/// variant of every schema enum is listed, so a rename cannot slip through.
#[test]
fn enum_wire_forms_are_pinned() {
    let cases: Vec<(String, &str)> = vec![
        (json(&BinaryFormat::Elf32), "\"elf32\""),
        (json(&BinaryFormat::Elf64), "\"elf64\""),
        (json(&BinaryFormat::Pe32), "\"pe32\""),
        (json(&BinaryFormat::Pe32Plus), "\"pe32_plus\""),
        (json(&BinaryFormat::Raw), "\"raw\""),
        (json(&Arch::X86), "\"x86\""),
        (json(&Arch::X86_64), "\"x86_64\""),
        (
            json(&Arch::Other("riscv64".to_owned())),
            "{\"other\":\"riscv64\"}",
        ),
        (json(&FingerprintKind::Semantic), "\"semantic\""),
        (json(&FingerprintKind::ByteOnly), "\"byte_only\""),
        (json(&SeedKind::Entry), "\"entry\""),
        (json(&SeedKind::Export), "\"export\""),
        (json(&SeedKind::Symbol), "\"symbol\""),
        (json(&SeedKind::DynSymbol), "\"dyn_symbol\""),
        (json(&SeedKind::PltThunk), "\"plt_thunk\""),
        (json(&SeedKind::IatThunk), "\"iat_thunk\""),
        (json(&SeedKind::Pdata), "\"pdata\""),
        (json(&SeedKind::EhFrame), "\"eh_frame\""),
        (json(&SeedKind::InitArray), "\"init_array\""),
        (json(&SeedKind::FiniArray), "\"fini_array\""),
        (json(&SeedKind::TlsCallback), "\"tls_callback\""),
        (json(&SectionKind::Code), "\"code\""),
        (json(&SectionKind::Data), "\"data\""),
        (json(&SectionKind::Rodata), "\"rodata\""),
        (json(&SectionKind::Bss), "\"bss\""),
        (json(&SectionKind::ImportTable), "\"import_table\""),
        (json(&SectionKind::ExportTable), "\"export_table\""),
        (json(&SectionKind::Relocations), "\"relocations\""),
        (json(&SectionKind::Resources), "\"resources\""),
        (json(&SectionKind::DebugInfo), "\"debug_info\""),
        (json(&SectionKind::Symbols), "\"symbols\""),
        (json(&SectionKind::Strings), "\"strings\""),
        (json(&SectionKind::Header), "\"header\""),
        (json(&SectionKind::Other), "\"other\""),
        (json(&SegmentKind::Load), "\"load\""),
        (json(&SegmentKind::Dynamic), "\"dynamic\""),
        (json(&SegmentKind::Interp), "\"interp\""),
        (json(&SegmentKind::Note), "\"note\""),
        (json(&SegmentKind::Tls), "\"tls\""),
        (json(&SegmentKind::GnuStack), "\"gnu_stack\""),
        (json(&SegmentKind::GnuRelro), "\"gnu_relro\""),
        (json(&SegmentKind::Other), "\"other\""),
        (json(&StringKind::Ascii), "\"ascii\""),
        (json(&StringKind::Utf16Le), "\"utf16_le\""),
        (json(&Discovery::Symbol), "\"symbol\""),
        (json(&Discovery::DynSymbol), "\"dyn_symbol\""),
        (json(&Discovery::Export), "\"export\""),
        (json(&Discovery::EntryDescent), "\"entry_descent\""),
        (json(&Discovery::CallTarget), "\"call_target\""),
        (json(&Discovery::Pdata), "\"pdata\""),
        (json(&Discovery::EhFrame), "\"eh_frame\""),
        (json(&Discovery::InitArray), "\"init_array\""),
        (json(&Discovery::FiniArray), "\"fini_array\""),
        (json(&Discovery::TlsCallback), "\"tls_callback\""),
        (json(&Discovery::PrologueScan), "\"prologue_scan\""),
        (json(&CallTarget::Function(3)), "{\"function\":3}"),
        (json(&CallTarget::Import(0)), "{\"import\":0}"),
        (json(&CallTarget::Unknown), "\"unknown\""),
        (json(&ThunkKind::Plt), "\"plt\""),
        (json(&ThunkKind::Iat), "\"iat\""),
        (json(&ThunkKind::JmpStub), "\"jmp_stub\""),
        (json(&WarningCode::TruncatedFile), "\"truncated_file\""),
        (
            json(&WarningCode::MalformedSectionTable),
            "\"malformed_section_table\"",
        ),
        (json(&WarningCode::SectionClamped), "\"section_clamped\""),
        (
            json(&WarningCode::OverlappingSections),
            "\"overlapping_sections\"",
        ),
        (
            json(&WarningCode::MalformedImports),
            "\"malformed_imports\"",
        ),
        (json(&WarningCode::MalformedRelocs), "\"malformed_relocs\""),
        (json(&WarningCode::NoSymbols), "\"no_symbols\""),
        (json(&WarningCode::SuspectedPacker), "\"suspected_packer\""),
        (
            json(&WarningCode::UnsupportedIsaTier2),
            "\"unsupported_isa_tier2\"",
        ),
        (json(&WarningCode::DecodeErrors), "\"decode_errors\""),
        (json(&WarningCode::BudgetExhausted), "\"budget_exhausted\""),
        (json(&WarningCode::EdgeCapReached), "\"edge_cap_reached\""),
        (
            json(&WarningCode::FunctionRangeCapReached),
            "\"function_range_cap_reached\"",
        ),
        (
            json(&WarningCode::SectionCountCapReached),
            "\"section_count_cap_reached\"",
        ),
        (
            json(&WarningCode::ImportCountCapReached),
            "\"import_count_cap_reached\"",
        ),
        (
            json(&WarningCode::ExportCountCapReached),
            "\"export_count_cap_reached\"",
        ),
        (
            json(&WarningCode::ThunkCountCapReached),
            "\"thunk_count_cap_reached\"",
        ),
        (
            json(&WarningCode::WarningCountCapReached),
            "\"warning_count_cap_reached\"",
        ),
        (
            json(&WarningCode::FingerprintByteOnly),
            "\"fingerprint_byte_only\"",
        ),
        (json(&WarningCode::RawSalvage), "\"raw_salvage\""),
    ];
    for (produced, expected) in cases {
        assert_eq!(produced, expected);
    }
}

/// `Option<String>` fields serialize as `null` rather than vanishing: the
/// sidecar's object shape is fixed, so a consumer never has to distinguish
/// "absent" from "none" (§3.10).
#[test]
fn absent_function_names_serialize_as_null() {
    let json = rich_features().to_canonical_json();
    assert!(
        json.contains("\"name\":null"),
        "a stripped function must still carry the field"
    );
    assert!(json.contains("\"name\":\"main\""));
}

/// A hand-edited sidecar is an **input error** (§8.3 exit 3), never an
/// internal one (§9.6 exit 4) — so no accessor may divide by, index with, or
/// overflow on a value that came out of JSON. Each patch below produces a
/// document that parses; `verify()` must reject it, and every consumer helper
/// must answer rather than panic.
#[test]
fn hostile_sidecars_are_rejected_and_never_panic_a_consumer() {
    let canonical = rich_features().to_canonical_json();
    let patches: [(&str, &str, &str); 11] = [
        ("zero entropy window", "\"window\":256", "\"window\":0"),
        ("zero trigram stride", "\"stride\":1", "\"stride\":0"),
        (
            "zero reloc bucket",
            "\"bucket_bytes\":4096",
            "\"bucket_bytes\":0",
        ),
        (
            "zero texture span",
            "\"span_bytes\":256",
            "\"span_bytes\":0",
        ),
        (
            "empty entropy curve",
            "\"values_q\":[3204",
            "\"values_q\":[]},\"x\":[0",
        ),
        (
            "section at the top of the file space",
            "\"file_off\":64",
            "\"file_off\":18446744073709551615",
        ),
        (
            "texture run at the top of the VA space",
            "\"start_va\":4096",
            "\"start_va\":18446744073709551610",
        ),
        (
            "absurd texture span count",
            "\"count\":2,\"instr_count_b64\"",
            "\"count\":4294967295,\"instr_count_b64\"",
        ),
        (
            "file_size zeroed under a full class map",
            "\"file_size\":1024",
            "\"file_size\":0",
        ),
        (
            "misaligned digram grid",
            "\"digram\":{\"counts_b64\":\"",
            "\"digram\":{\"counts_b64\":\"A",
        ),
        (
            "malformed reloc counts",
            "\"relocs\":{\"bucket_bytes\":4096,\"base_va\":4096,\"counts_b64\":\"",
            "\"relocs\":{\"bucket_bytes\":4096,\"base_va\":4096,\"counts_b64\":\"!",
        ),
    ];

    for (name, from, to) in patches {
        assert!(
            canonical.contains(from),
            "{name}: patch anchor {from} not found"
        );
        let Ok(parsed) = Features::from_json_str(&canonical.replacen(from, to, 1)) else {
            // Rejected at the parser — also an input error, also not a panic.
            continue;
        };
        assert!(
            parsed.verify().is_err(),
            "{name}: verify() blessed a hostile sidecar"
        );
        exercise_every_accessor(&parsed);
    }

    // The canonical value itself must of course still pass both.
    let good = rich_features();
    good.verify().expect("the canonical value verifies");
    exercise_every_accessor(&good);
}

/// Call every accessor the schema exposes. The assertions are incidental; the
/// test is that none of these panics on a value that came from untrusted JSON.
fn exercise_every_accessor(features: &Features) {
    let file_size = features.input.file_size;
    let curve = &features.bytes.entropy;
    for offset in [0u64, 1, 255, 4_096, u64::MAX / 2, u64::MAX] {
        let _ = curve.window_index_of(offset);
        let _ = curve.mean_q(file_size, offset, offset.saturating_add(256));
        let _ = curve.window_range(0, file_size);
        let _ = curve.window_range(usize::MAX, file_size);
    }
    let _ = features.bytes.digram.counts();
    let _ = features.bytes.trigram.points();
    let _ = features.bytes.class_map.runs();
    let _ = features.bytes.class_map.covered_len();
    let _ = features.bytes.class_map.run_count();

    for section in &features.container.sections {
        let _ = section.mapped_len();
        let _ = section.file_range_end();
        for va in [0u64, section.va, section.va.wrapping_add(1), u64::MAX] {
            let _ = section.va_to_file_off(va);
            let _ = section.file_off_to_va(va);
        }
    }
    let _ = features.container.relocs.counts();
    let _ = features.container.relocs.bucket_count_for(u64::MAX);
    for import in &features.container.imports {
        let _ = import.qualified_name();
    }

    let _ = features.identity.fingerprint_bytes();
    for function in &features.code.functions {
        let _ = function.opclass_mix();
        let _ = function.dominant_opclass();
        let _ = function.ranges_total_len();
        let _ = function.norm_hash_bytes();
    }
    for run in &features.code.texture.runs {
        let _ = run.instr_counts();
        let _ = run.len_sums();
        let _ = run.len_sq_sums();
        for index in [0u32, 1, u32::MAX] {
            let _ = run.span_start_va(index);
        }
    }
    // Serialization is a consumer too.
    let _ = features.to_canonical_json();
}

// ---------------------------------------------------------------------------
// helpers
// ---------------------------------------------------------------------------

fn json<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).expect("enum serialization cannot fail")
}

fn walk_numbers(value: &serde_json::Value, path: &str, floats: &mut Vec<String>) {
    match value {
        serde_json::Value::Number(number) => {
            if !number.is_i64() && !number.is_u64() {
                floats.push(format!("{path} = {number}"));
            }
        }
        serde_json::Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                walk_numbers(item, &format!("{path}[{index}]"), floats);
            }
        }
        serde_json::Value::Object(map) => {
            for (key, item) in map {
                walk_numbers(item, &format!("{path}.{key}"), floats);
            }
        }
        _ => {}
    }
}

/// Every JSON number token in `text`, found by scanning outside string
/// literals — used to assert no token carries `.`, `e` or `E`, the textual
/// form of "every number is an integer".
fn json_number_tokens(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut at = 0usize;
    while at < chars.len() {
        match chars[at] {
            '"' => {
                // Skip the string literal, escapes and all.
                at += 1;
                while at < chars.len() && chars[at] != '"' {
                    at += if chars[at] == '\\' { 2 } else { 1 };
                }
                at += 1;
            }
            ch if ch == '-' || ch.is_ascii_digit() => {
                let start = at;
                while at < chars.len()
                    && matches!(chars[at], '0'..='9' | '-' | '+' | '.' | 'e' | 'E')
                {
                    at += 1;
                }
                tokens.push(chars[start..at].iter().collect());
            }
            _ => at += 1,
        }
    }
    tokens
}

fn contains_word(haystack: &str, needle: &str) -> bool {
    haystack.match_indices(needle).any(|(at, _)| {
        let before = haystack[..at].chars().next_back();
        let after = haystack[at + needle.len()..].chars().next();
        let boundary = |ch: Option<char>| !ch.is_some_and(|c| c.is_alphanumeric() || c == '_');
        boundary(before) && boundary(after)
    })
}

/// A JSON tree that remembers key order — `serde_json::Value` does not, since
/// its object map is a `BTreeMap` unless `preserve_order` is on.
#[derive(Debug)]
enum Ordered {
    Object(Vec<(String, Ordered)>),
    Array(Vec<Ordered>),
    Leaf,
}

fn parse_ordered(text: &str) -> Ordered {
    let bytes = text.as_bytes();
    let mut at = 0usize;
    let value = parse_value(bytes, &mut at);
    assert_eq!(at, bytes.len(), "trailing bytes after the JSON document");
    value
}

fn parse_value(bytes: &[u8], at: &mut usize) -> Ordered {
    match bytes[*at] {
        b'{' => {
            *at += 1;
            let mut fields = Vec::new();
            if bytes[*at] == b'}' {
                *at += 1;
                return Ordered::Object(fields);
            }
            loop {
                let key = parse_string(bytes, at);
                assert_eq!(bytes[*at], b':', "expected ':' after an object key");
                *at += 1;
                fields.push((key, parse_value(bytes, at)));
                match bytes[*at] {
                    b',' => *at += 1,
                    b'}' => {
                        *at += 1;
                        return Ordered::Object(fields);
                    }
                    other => panic!("unexpected byte {other:?} in object"),
                }
            }
        }
        b'[' => {
            *at += 1;
            let mut items = Vec::new();
            if bytes[*at] == b']' {
                *at += 1;
                return Ordered::Array(items);
            }
            loop {
                items.push(parse_value(bytes, at));
                match bytes[*at] {
                    b',' => *at += 1,
                    b']' => {
                        *at += 1;
                        return Ordered::Array(items);
                    }
                    other => panic!("unexpected byte {other:?} in array"),
                }
            }
        }
        b'"' => {
            parse_string(bytes, at);
            Ordered::Leaf
        }
        _ => {
            while *at < bytes.len() && !matches!(bytes[*at], b',' | b'}' | b']') {
                *at += 1;
            }
            Ordered::Leaf
        }
    }
}

fn parse_string(bytes: &[u8], at: &mut usize) -> String {
    assert_eq!(bytes[*at], b'"', "expected a string");
    *at += 1;
    let start = *at;
    let mut escaped = false;
    while *at < bytes.len() {
        match bytes[*at] {
            _ if escaped => escaped = false,
            b'\\' => escaped = true,
            b'"' => break,
            _ => {}
        }
        *at += 1;
    }
    let text = String::from_utf8(bytes[start..*at].to_vec()).expect("UTF-8 string");
    *at += 1;
    text
}

fn assert_keys(node: &Ordered, expected: &[&str], type_name: &str) {
    let Ordered::Object(fields) = node else {
        panic!("{type_name} did not serialize as an object");
    };
    let found: Vec<&str> = fields.iter().map(|(key, _)| key.as_str()).collect();
    assert_eq!(
        found, expected,
        "{type_name}: field order is part of the schema (§3.10)"
    );
}

fn field<'a>(node: &'a Ordered, key: &str) -> &'a Ordered {
    let Ordered::Object(fields) = node else {
        panic!("expected an object")
    };
    &fields
        .iter()
        .find(|(name, _)| name == key)
        .expect("field is present")
        .1
}

fn element(node: &Ordered, index: usize) -> &Ordered {
    let Ordered::Array(items) = node else {
        panic!("expected an array")
    };
    &items[index]
}

fn collect_keys(node: &Ordered, into: &mut BTreeSet<String>) {
    match node {
        Ordered::Object(fields) => {
            for (key, value) in fields {
                into.insert(key.clone());
                collect_keys(value, into);
            }
        }
        Ordered::Array(items) => {
            for item in items {
                collect_keys(item, into);
            }
        }
        Ordered::Leaf => {}
    }
}
