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

#[cfg(test)]
mod tests {
    use super::*;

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
