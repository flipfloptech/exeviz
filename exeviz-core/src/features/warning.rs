//! Structured warnings (design §3.7).
//!
//! Warnings are **data, not control flow**: they are serialized in `Features`,
//! echoed to stderr by the CLI, and never change the exit code (§9). Render
//! code cannot emit them at all — warnings live in `Features`, and `Features`
//! is what a renderer consumes (B1, §2.2) — which is why the render-side
//! analogues of two of these codes are PNG `tEXt` keys instead (§7.2.5).

use core::cmp::Ordering;

use serde::{Deserialize, Serialize};

/// One structured warning (§3.7).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Warning {
    /// What happened.
    pub code: WarningCode,
    /// Free-form detail; part of the canonical sort key, so it must be
    /// deterministic (no addresses that move between runs, no timings), and
    /// middle-truncated to
    /// [`SYMBOL_NAME_MAX_BYTES`](crate::features::limits::SYMBOL_NAME_MAX_BYTES)
    /// because details quote names that come from the input.
    pub detail: String,
}

impl Warning {
    /// A warning with the given code and detail.
    #[must_use]
    pub fn new(code: WarningCode, detail: impl Into<String>) -> Self {
        Warning {
            code,
            detail: detail.into(),
        }
    }

    /// Canonical sort key (§3.9): (code rank asc, detail asc bytewise). The
    /// pair determines the whole record, so the order is total on values.
    #[must_use]
    pub fn canonical_cmp(&self, other: &Self) -> Ordering {
        self.code
            .cmp(&other.code)
            .then_with(|| self.detail.cmp(&other.detail))
    }
}

/// Warning codes (§3.7). Declaration order is the `code rank` of §3.9.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WarningCode {
    /// The file ends before the container says it should (§4.1).
    TruncatedFile,
    /// The section table could not be read as declared (§4.1).
    MalformedSectionTable,
    /// A section's file range crossed EOF and was clamped (§4.1).
    SectionClamped,
    /// Sections claim overlapping file ranges; first claim in §3.9 order wins.
    OverlappingSections,
    /// The import table could not be parsed; imports are empty (§4.1).
    MalformedImports,
    /// Two or more import records carried the same `(library, symbol)` and
    /// were merged into one (§3.3, §3.9).
    ///
    /// Reachable two ways, both of them the input's doing rather than a bug: a
    /// malformed table that lists one symbol twice, and two symbols long
    /// enough that the §3.3 name cap makes them indistinguishable. `detail`
    /// carries how many records were merged away.
    ImportsMerged,
    /// The relocation table could not be parsed; relocs are empty (§4.1).
    MalformedRelocs,
    /// No symbol table was present.
    NoSymbols,
    /// The §4.9 packer heuristic fired — a warning, never a failure.
    SuspectedPacker,
    /// Tier 2 is unavailable for this ISA; `code` is empty-but-present (§9.2).
    UnsupportedIsaTier2,
    /// Decode errors ended one or more blocks; `detail` carries the total.
    DecodeErrors,
    /// A fixed budget bound the result; the partial set stands (§9.5).
    BudgetExhausted,
    /// The analysis-side call-edge cap bound the edge list (§4.5.3). Distinct
    /// from the render-side chord cap, reported as `exeviz:chords_capped`.
    EdgeCapReached,
    /// A function's range list hit the 64-entry cap (§4.4.5).
    FunctionRangeCapReached,
    /// The section table exceeded 4,096 entries and was truncated (§4.1).
    SectionCountCapReached,
    /// The segment list hit
    /// [`MAX_SEGMENTS`](crate::features::limits::MAX_SEGMENTS) and was
    /// truncated in canonical order (§3.3).
    ///
    /// Reachable, despite `e_phnum` being a `u16`: ELF's `PN_XNUM` escape puts
    /// the real count in section 0's `sh_info`, which is a `u32`, and the
    /// pinned `object` reader implements it — 65,537 program headers fit in a
    /// 3.5 MB file.
    SegmentCountCapReached,
    /// The import list hit [`MAX_IMPORTS`](crate::features::limits::MAX_IMPORTS)
    /// and was truncated in canonical order (§3.3).
    ImportCountCapReached,
    /// The export list hit [`MAX_EXPORTS`](crate::features::limits::MAX_EXPORTS)
    /// and was truncated in canonical order (§3.3).
    ExportCountCapReached,
    /// The thunk list hit [`MAX_THUNKS`](crate::features::limits::MAX_THUNKS)
    /// and was truncated in canonical order (§3.5). Thunks whose import was
    /// dropped by [`WarningCode::ImportCountCapReached`] go with it.
    ThunkCountCapReached,
    /// The warning list itself hit
    /// [`MAX_WARNINGS`](crate::features::limits::MAX_WARNINGS) and was
    /// truncated in canonical order (§3.7).
    WarningCountCapReached,
    /// Identity fell back to ByteOnly (§5.6).
    FingerprintByteOnly,
    /// Container identification was skipped: `--raw-salvage` (§4.10).
    RawSalvage,
}

impl WarningCode {
    /// Every code, in declaration order — which is §3.9's `code rank`.
    ///
    /// Hand-written, and **checked against the enum rather than trusted**:
    /// `all_is_exactly_the_enums_variants` compares this list to the variant
    /// list serde's own derive reports, so a variant added to the enum and not
    /// to this array fails a test rather than passing silently. The array
    /// length is *not* the guard it looks like — adding a 23rd variant leaves
    /// a 22-element array compiling untouched.
    pub const ALL: [WarningCode; 22] = [
        WarningCode::TruncatedFile,
        WarningCode::MalformedSectionTable,
        WarningCode::SectionClamped,
        WarningCode::OverlappingSections,
        WarningCode::MalformedImports,
        WarningCode::ImportsMerged,
        WarningCode::MalformedRelocs,
        WarningCode::NoSymbols,
        WarningCode::SuspectedPacker,
        WarningCode::UnsupportedIsaTier2,
        WarningCode::DecodeErrors,
        WarningCode::BudgetExhausted,
        WarningCode::EdgeCapReached,
        WarningCode::FunctionRangeCapReached,
        WarningCode::SectionCountCapReached,
        WarningCode::SegmentCountCapReached,
        WarningCode::ImportCountCapReached,
        WarningCode::ExportCountCapReached,
        WarningCode::ThunkCountCapReached,
        WarningCode::WarningCountCapReached,
        WarningCode::FingerprintByteOnly,
        WarningCode::RawSalvage,
    ];

    /// The code's **serialized** spelling — the same `snake_case` string the
    /// sidecar carries.
    ///
    /// This exists so that the one place a warning is shown to a human (the
    /// CLI's stderr echo, §3.7) and the one place it is written down (the
    /// sidecar) agree to the byte. They did not: `{:?}` gives `SectionClamped`
    /// where the JSON gives `section_clamped`, so the obvious pipeline — read
    /// a code out of a sidecar, grep stderr for it — silently matched nothing.
    ///
    /// Drift is closed from both ends, because each end alone leaves a hole:
    /// the `match` below is exhaustive, so a new variant cannot compile
    /// without a spelling — but nothing makes that spelling *right*, and
    /// nothing makes it appear in [`WarningCode::ALL`]. So the tests take
    /// serde's derive as the oracle: `all_is_exactly_the_enums_variants`
    /// checks `ALL` against the variant list serde itself reports, and
    /// `as_str_is_the_serde_spelling` checks every entry of `ALL` against what
    /// serde actually writes. Together they cover every variant, whether or
    /// not whoever added it remembered this file.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            WarningCode::TruncatedFile => "truncated_file",
            WarningCode::MalformedSectionTable => "malformed_section_table",
            WarningCode::SectionClamped => "section_clamped",
            WarningCode::OverlappingSections => "overlapping_sections",
            WarningCode::MalformedImports => "malformed_imports",
            WarningCode::ImportsMerged => "imports_merged",
            WarningCode::MalformedRelocs => "malformed_relocs",
            WarningCode::NoSymbols => "no_symbols",
            WarningCode::SuspectedPacker => "suspected_packer",
            WarningCode::UnsupportedIsaTier2 => "unsupported_isa_tier2",
            WarningCode::DecodeErrors => "decode_errors",
            WarningCode::BudgetExhausted => "budget_exhausted",
            WarningCode::EdgeCapReached => "edge_cap_reached",
            WarningCode::FunctionRangeCapReached => "function_range_cap_reached",
            WarningCode::SectionCountCapReached => "section_count_cap_reached",
            WarningCode::SegmentCountCapReached => "segment_count_cap_reached",
            WarningCode::ImportCountCapReached => "import_count_cap_reached",
            WarningCode::ExportCountCapReached => "export_count_cap_reached",
            WarningCode::ThunkCountCapReached => "thunk_count_cap_reached",
            WarningCode::WarningCountCapReached => "warning_count_cap_reached",
            WarningCode::FingerprintByteOnly => "fingerprint_byte_only",
            WarningCode::RawSalvage => "raw_salvage",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [`WarningCode::as_str`] is the serialized spelling, for every variant —
    /// the property that lets the CLI's stderr echo and the sidecar be grepped
    /// with the same string.
    #[test]
    fn as_str_is_the_serde_spelling() {
        for code in WarningCode::ALL {
            let serialized = serde_json::to_string(&code).expect("a unit enum serializes");
            assert_eq!(
                serialized,
                format!("\"{}\"", code.as_str()),
                "{code:?}: as_str disagrees with serde"
            );
        }
    }

    /// `ALL` is the whole enum, in declaration order — which §3.9 uses as the
    /// `code rank`, so the order is normative and not merely tidy.
    #[test]
    fn all_is_in_rank_order_without_repeats() {
        let mut sorted = WarningCode::ALL;
        sorted.sort_unstable();
        assert_eq!(sorted, WarningCode::ALL, "ALL must be in rank order");
        let mut seen = sorted.to_vec();
        seen.dedup();
        assert_eq!(seen.len(), WarningCode::ALL.len(), "ALL repeats a variant");
    }

    /// The variant list, taken from the only thing that always knows it: the
    /// serde derive on the enum itself.
    ///
    /// An unknown-variant error names every variant serde will accept, in
    /// declaration order and in the spelling the sidecar carries — so it is an
    /// enumeration of the enum that no hand-maintained list can drift from.
    /// (If serde ever changes that message, the parse below finds too few
    /// names and says so, rather than quietly passing.)
    fn variant_names_according_to_serde() -> Vec<String> {
        let error = serde_json::from_str::<WarningCode>("\"\"")
            .expect_err("the empty string is not a warning code")
            .to_string();
        let listed = error
            .split("expected one of ")
            .nth(1)
            .unwrap_or_else(|| panic!("serde's unknown-variant message changed: {error}"));
        // "`a`, `b`, `c` at line 1 column 2" → the odd-indexed splits are the
        // names, the even ones are the separators around them.
        let names: Vec<String> = listed
            .split('`')
            .skip(1)
            .step_by(2)
            .map(str::to_owned)
            .collect();
        assert!(
            names.len() > 5,
            "serde's unknown-variant message changed: {error}"
        );
        names
    }

    /// `ALL` is *exactly* the enum's variants, in the enum's own order.
    ///
    /// This is the test that makes the array trustworthy: a variant added to
    /// the enum and forgotten here fails, one listed twice fails, and a
    /// reordering fails. Without it the array's length is just a number that
    /// happens to match, and `as_str_is_the_serde_spelling` — which iterates
    /// `ALL` — would silently stop covering the new variant.
    #[test]
    fn all_is_exactly_the_enums_variants() {
        let expected = variant_names_according_to_serde();
        let listed: Vec<String> = WarningCode::ALL
            .iter()
            .map(|code| code.as_str().to_owned())
            .collect();
        assert_eq!(
            listed, expected,
            "WarningCode::ALL and the enum disagree: add the missing variant to ALL \
             (and give it an as_str spelling matching serde's)"
        );
    }

    #[test]
    fn warnings_sort_by_code_rank_then_detail() {
        let mut warnings = [
            Warning::new(WarningCode::RawSalvage, ""),
            Warning::new(WarningCode::SectionClamped, ".text"),
            Warning::new(WarningCode::SectionClamped, ".data"),
            Warning::new(WarningCode::TruncatedFile, "declared 4096, found 512"),
        ];
        warnings.sort_by(Warning::canonical_cmp);
        assert_eq!(
            warnings
                .iter()
                .map(|w| (w.code, w.detail.as_str()))
                .collect::<Vec<_>>(),
            [
                (WarningCode::TruncatedFile, "declared 4096, found 512"),
                (WarningCode::SectionClamped, ".data"),
                (WarningCode::SectionClamped, ".text"),
                (WarningCode::RawSalvage, ""),
            ]
        );
    }
}
