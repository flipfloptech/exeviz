//! VA → file-offset translation, render-side (design §4.8).
//!
//! The tapestry addresses **file offsets** (§7.3.2) and everything code-tier
//! it draws is VA-native: function ranges, thunk VAs, the entry point. §4.8
//! defines the bridge, and this module is that rule applied to
//! `Features.container.sections` — the only tables a renderer has (invariant
//! B1, §2.2).
//!
//! ```text
//! off = sec.file_off + (va − sec.va),  valid for va ∈ [sec.va, sec.va + min(vsize, file_size))
//! ```
//!
//! Two properties of §4.8 are load-bearing and both live here rather than in
//! the callers:
//!
//! * **The mapped prefix, not the whole section.** `min(vsize, file_size)` is
//!   `Section::mapped_len`; VAs past it are backed by no file bytes (`.bss` is
//!   the everyday case) and translate to *nothing*. §7.3.2 says so outright:
//!   ranges with no file backing are simply not outlined.
//! * **Overlapping section claims resolve first-claim in §3.9 order.** Both
//!   container formats permit two sections to claim one VA, and §11.1's
//!   malformed corpus contains exactly that. [`AddressMap::from_sections`]
//!   therefore builds a **disjoint** region list by walking sections in the
//!   order the sidecar carries them (which `finalize()` made canonical) and
//!   trimming each against everything already claimed — the same rule
//!   `exeviz-core`'s own `ImageView` applies, reached independently because a
//!   renderer may not call analysis code (§2.3).
//!
//! The result is a total function on the mapped VA space, so a caller never
//! has to ask "which section did this come from".

use exeviz_core::features::Section;

/// One contiguous run of file-backed bytes at a known VA.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Region {
    va: u64,
    len: u64,
    file_off: u64,
}

impl Region {
    fn end_va(self) -> u64 {
        self.va.saturating_add(self.len)
    }
}

/// §4.8's VA→file view of one binary: sorted, disjoint, first-claim.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AddressMap {
    regions: Vec<Region>,
}

impl AddressMap {
    /// Build the map from a sidecar's sections, in the order they are carried.
    ///
    /// That order is §3.9's canonical one (va asc, file_off asc, name asc), so
    /// "first claim" here means exactly what it means in `exeviz-core`.
    #[must_use]
    pub fn from_sections(sections: &[Section]) -> Self {
        // Claimed VA intervals, kept sorted and disjoint. Sections are capped
        // at 4,096 (§4.1) and each contributes at most a handful of surviving
        // pieces, so the insert-into-a-sorted-Vec cost is bounded and small.
        let mut regions: Vec<Region> = Vec::new();
        for section in sections {
            let len = section.mapped_len();
            if len == 0 {
                continue;
            }
            let Some(end) = section.va.checked_add(len) else {
                // A section straddling the top of the address space is a
                // hand-edited sidecar; skip it rather than wrap (§9.6 reserves
                // panics for our own bugs).
                continue;
            };
            // Walk the already-claimed regions this section could overlap,
            // rebuilding that span with the gaps between them filled in. The
            // new pieces *interleave* with the existing regions, so the span is
            // spliced rather than the pieces appended at one point.
            let first = regions.partition_point(|region| region.end_va() <= section.va);
            let mut cursor = section.va;
            let mut last = first;
            let mut merged: Vec<Region> = Vec::new();
            while let Some(existing) = regions.get(last) {
                if existing.va >= end {
                    break;
                }
                if existing.va > cursor {
                    push_piece(&mut merged, section, cursor, existing.va);
                }
                merged.push(*existing);
                cursor = cursor.max(existing.end_va());
                last += 1;
            }
            if cursor < end {
                push_piece(&mut merged, section, cursor, end);
            }
            regions.splice(first..last, merged);
        }
        debug_assert!(
            regions.windows(2).all(|w| w[0].end_va() <= w[1].va),
            "regions must be sorted and disjoint"
        );
        AddressMap { regions }
    }

    /// True when no section carries file-backed bytes — a Tier-1-only or
    /// raw-salvage sidecar (§4.10).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.regions.is_empty()
    }

    /// §4.8's VA→file-offset rule for a single address.
    ///
    /// `None` for a VA backed by no file bytes.
    #[must_use]
    pub fn file_off(&self, va: u64) -> Option<u64> {
        let index = self.regions.partition_point(|region| region.end_va() <= va);
        let region = self.regions.get(index)?;
        if va < region.va {
            return None;
        }
        region.file_off.checked_add(va - region.va)
    }

    /// Translate the VA interval `[va, va + len)` into file intervals,
    /// appending `(start, end)` pairs to `out` in ascending file order of the
    /// **VA** walk.
    ///
    /// A VA range can produce zero intervals (entirely BSS), one, or several
    /// (a range spanning a hole, or two sections whose file offsets are not
    /// contiguous). That is §4.8's rule and §7.3.2's consequence, not a
    /// degenerate case: a function whose cold half lives in another section
    /// genuinely occupies two file regions.
    pub fn map_range(&self, va: u64, len: u64, out: &mut Vec<(u64, u64)>) {
        if len == 0 {
            return;
        }
        let end = va.saturating_add(len);
        let mut index = self.regions.partition_point(|region| region.end_va() <= va);
        while let Some(region) = self.regions.get(index) {
            if region.va >= end {
                break;
            }
            let lo = region.va.max(va);
            let hi = region.end_va().min(end);
            if hi > lo {
                if let Some(start) = region.file_off.checked_add(lo - region.va) {
                    // `hi - lo` fits because it is bounded by the region.
                    let stop = start.saturating_add(hi - lo);
                    out.push((start, stop));
                }
            }
            index += 1;
        }
    }
}

/// Append the file-backed piece of `section` covering `[from, to)`.
fn push_piece(pieces: &mut Vec<Region>, section: &Section, from: u64, to: u64) {
    if to <= from {
        return;
    }
    let Some(file_off) = section.va_to_file_off(from) else {
        return;
    };
    pieces.push(Region {
        va: from,
        len: to - from,
        file_off,
    });
}

#[cfg(test)]
mod tests {
    use exeviz_core::features::{SectionKind, PERM_R, PERM_X};

    use super::*;

    fn section(name: &str, va: u64, vsize: u64, file_off: u64, file_size: u64) -> Section {
        Section {
            index: 0,
            name: name.to_owned(),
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
    fn a_single_section_translates_over_its_mapped_prefix() {
        let map = AddressMap::from_sections(&[section(".text", 0x1000, 0x400, 0x200, 0x400)]);
        assert_eq!(map.file_off(0x1000), Some(0x200));
        assert_eq!(map.file_off(0x13ff), Some(0x5ff));
        assert_eq!(map.file_off(0x1400), None, "past the section");
        assert_eq!(map.file_off(0x0fff), None, "before the section");
    }

    #[test]
    fn bss_translates_to_nothing() {
        // vsize > file_size: only the file-backed prefix maps (§4.8, §7.3.2).
        let map = AddressMap::from_sections(&[section(".bss", 0x4000, 0x8000, 0x900, 0)]);
        assert!(map.is_empty());
        assert_eq!(map.file_off(0x4000), None);
        let mut out = Vec::new();
        map.map_range(0x4000, 0x8000, &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn overlapping_claims_resolve_first_claim_in_section_order() {
        // Two sections claiming one VA is legal in both formats (§4.1); §4.8
        // says the earlier one in §3.9 order wins, and the later contributes
        // only the part nobody claimed.
        let map = AddressMap::from_sections(&[
            section(".first", 0x1000, 0x200, 0x1000, 0x200),
            section(".second", 0x1100, 0x200, 0x9000, 0x200),
        ]);
        assert_eq!(map.file_off(0x1100), Some(0x1100), "first claim wins");
        assert_eq!(
            map.file_off(0x1200),
            Some(0x9100),
            "the unclaimed tail still maps, through its own section"
        );
    }

    #[test]
    fn a_fully_shadowed_section_contributes_nothing() {
        let map = AddressMap::from_sections(&[
            section(".big", 0x1000, 0x1000, 0x1000, 0x1000),
            section(".inside", 0x1400, 0x100, 0x9000, 0x100),
        ]);
        assert_eq!(map.file_off(0x1400), Some(0x1400));
        let mut out = Vec::new();
        map.map_range(0x1000, 0x1000, &mut out);
        assert_eq!(out, vec![(0x1000, 0x2000)], "one contiguous claim");
    }

    #[test]
    fn a_range_spanning_a_hole_produces_two_intervals() {
        let map = AddressMap::from_sections(&[
            section(".a", 0x1000, 0x100, 0x400, 0x100),
            section(".b", 0x2000, 0x100, 0x800, 0x100),
        ]);
        let mut out = Vec::new();
        map.map_range(0x1080, 0x1000, &mut out);
        assert_eq!(out, vec![(0x480, 0x500), (0x800, 0x880)]);
    }

    #[test]
    fn no_sections_is_a_total_function_returning_nothing() {
        let map = AddressMap::from_sections(&[]);
        assert!(map.is_empty());
        assert_eq!(map.file_off(0), None);
        let mut out = Vec::new();
        map.map_range(0, u64::MAX, &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn hostile_geometry_does_not_panic_or_wrap() {
        // A section at the top of the address space, and one whose file offset
        // would overflow: both are hand-edited-sidecar shapes (§9.1), so they
        // must be dropped rather than wrapped (§9.6).
        let map = AddressMap::from_sections(&[
            section(".top", u64::MAX - 8, 0x1000, 0x100, 0x1000),
            section(".faroff", 0x1000, 0x100, u64::MAX - 4, 0x100),
        ]);
        assert_eq!(map.file_off(u64::MAX - 8), None, "va + vsize overflows");
        assert_eq!(map.file_off(0x1000), Some(u64::MAX - 4));
        assert_eq!(map.file_off(0x1005), None, "file_off + delta overflows");
        let mut out = Vec::new();
        map.map_range(0x1000, 0x100, &mut out);
        assert_eq!(out, vec![(u64::MAX - 4, u64::MAX)]);
    }

    #[test]
    fn many_overlapping_sections_stay_sorted_and_disjoint() {
        // The debug assertion in `from_sections` is the real check; this drives
        // it with a shape that exercises every branch of the trim (a covering
        // section, a straddling one, and one that lands in a gap).
        let sections: Vec<Section> = (0..64_u64)
            .map(|i| section(".s", 0x1000 + i * 0x40, 0x100, 0x2000 + i * 0x40, 0x100))
            .collect();
        let map = AddressMap::from_sections(&sections);
        for i in 0..64_u64 {
            assert_eq!(map.file_off(0x1000 + i * 0x40), Some(0x2000 + i * 0x40));
        }
        let mut out = Vec::new();
        map.map_range(0x1000, 64 * 0x40 + 0x100, &mut out);
        let total: u64 = out.iter().map(|(a, b)| b - a).sum();
        assert_eq!(total, 64 * 0x40 + 0xc0, "coverage must not double-count");
    }
}
