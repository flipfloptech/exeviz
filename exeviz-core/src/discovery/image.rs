//! The address-space view discovery reads through, and the byte-ownership set
//! it writes through (design §4.4.2, §4.8).
//!
//! Two structures, one invariant each.
//!
//! * [`ImageView`] is the §4.8 VA→file-offset rule made total and
//!   non-overlapping: a sorted list of regions, each a contiguous run of
//!   file-backed bytes at a known VA, with overlapping claims resolved
//!   **first-claim in §3.9 section order** exactly as the classifier resolves
//!   them in file-offset space. Every read of the image — instruction bytes,
//!   `.pdata` entries, `.init_array` pointers, `.eh_frame` — goes through it,
//!   so no other module needs the translation rule.
//! * [`ClaimSet`] is §4.4.2's first-claim byte ownership: a set of disjoint,
//!   maximal VA intervals with O(log n) membership. It is sparse on purpose —
//!   a bitmap over executable bytes would scale with the image, and a hostile
//!   file can declare 4,096 sections that each map the whole file, while the
//!   number of *claimed* intervals is bounded by the decode budget (§4.4.2).

use std::collections::BTreeMap;

use crate::container::{
    ContainerFormat, ContainerParse, ParsedSection, SegmentRole, PERM_R, PERM_X,
};

/// Total file-backed bytes the region list may cover.
///
/// Sections may overlap and their virtual sizes are clamped only to 1 GiB
/// each (§4.1), so "the mapped bytes of every section" is not a bound: 4,096
/// sections mapping one 100 MiB file describe 409 GiB of address space. Every
/// pass that walks executable bytes rather than instructions — the thunk scan,
/// the prologue scan, the texture arrays — is linear in this number, so it is
/// capped, in canonical section order, with the surviving prefix deterministic
/// and [`crate::features::WarningCode::BudgetExhausted`] reported.
///
/// 512 MiB is far above any real image (the largest binary in the dogfooding
/// sweep is 194 MiB *in total*, code and data together) and costs at most
/// ~12 MiB of texture arrays and two ~0.2 s byte scans at the ceiling.
pub(crate) const EXEC_BYTES_BUDGET: u64 = 512 * 1024 * 1024;

/// One contiguous run of file-backed image bytes at a known virtual address.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Region<'data> {
    /// Virtual address of `bytes[0]`.
    pub(crate) va: u64,
    /// File offset of `bytes[0]` — §4.8's VA→offset rule, materialized.
    ///
    /// `bytes` is a window of the input, so this is derivable from the two
    /// pointers; carrying it is what keeps the derivation out of the
    /// classifier (§4.6), which needs the *inverse* map — a claimed VA range
    /// becomes the file bytes that back it — and must not re-invent the
    /// first-claim trim to get there.
    pub(crate) file_off: u64,
    /// The bytes themselves — a borrowed window of the input file.
    pub(crate) bytes: &'data [u8],
    /// Does the section or segment backing this region carry `X`?
    pub(crate) executable: bool,
    /// Provisional index (table position) of the section backing this region,
    /// when a section does. `None` for a region that came from a segment,
    /// which happens only in an ELF with no usable section table.
    pub(crate) section: Option<u32>,
}

impl Region<'_> {
    /// One past the last address.
    pub(crate) fn end_va(&self) -> u64 {
        self.va.saturating_add(self.bytes.len() as u64)
    }

    fn contains(&self, va: u64) -> bool {
        va >= self.va && va < self.end_va()
    }
}

/// The image as a sorted, non-overlapping list of file-backed regions.
#[derive(Debug, Default)]
pub(crate) struct ImageView<'data> {
    regions: Vec<Region<'data>>,
    /// True when [`EXEC_BYTES_BUDGET`] stopped the region list short.
    pub(crate) budget_hit: bool,
}

impl<'data> ImageView<'data> {
    /// Build the view from a container parse and the file's bytes.
    ///
    /// Sections are the source where the container has a usable table, and
    /// `PT_LOAD` segments are the fallback — an ELF whose section headers were
    /// stripped or corrupted still has its program headers, and §4.4.2's entry
    /// descent must work on it. Sections are preferred because §3.5's texture
    /// and §4.6's classification are both section-addressed.
    ///
    /// Ordering and trimming are the same rule §3.9 and §4.8 use: sort by
    /// (va, file_off, name), keep the first claim on any address, and drop
    /// what a later region would have re-mapped. Two sections at one VA is a
    /// malformed-input case the corpus contains, not a hypothetical.
    pub(crate) fn build(parse: &ContainerParse, data: &'data [u8]) -> Self {
        let mut candidates: Vec<Region<'data>> = Vec::new();
        let mapped: Vec<(usize, &ParsedSection)> = parse
            .sections
            .iter()
            .enumerate()
            .filter(|(_, section)| is_mapped(parse.format, section))
            .collect();
        if mapped.iter().any(|(_, section)| mapped_len(section) > 0) {
            let mut order = mapped;
            order.sort_by(|(left_index, left), (right_index, right)| {
                left.va
                    .cmp(&right.va)
                    .then_with(|| left.file.start.cmp(&right.file.start))
                    .then_with(|| left.name.as_bytes().cmp(right.name.as_bytes()))
                    .then_with(|| left_index.cmp(right_index))
            });
            for (index, section) in order {
                let len = mapped_len(section);
                if len == 0 {
                    continue;
                }
                let Some(bytes) = slice_of(data, section.file.start, len) else {
                    continue;
                };
                candidates.push(Region {
                    va: section.va,
                    file_off: section.file.start,
                    bytes,
                    executable: section.perms & PERM_X != 0,
                    section: u32::try_from(index).ok(),
                });
            }
        } else {
            let mut order: Vec<_> = parse
                .segments
                .iter()
                .filter(|segment| segment.role == SegmentRole::Load)
                .collect();
            order.sort_by(|left, right| {
                left.va
                    .cmp(&right.va)
                    .then_with(|| left.file.start.cmp(&right.file.start))
            });
            for segment in order {
                let len = segment.vsize.min(segment.file.len);
                if len == 0 {
                    continue;
                }
                let Some(bytes) = slice_of(data, segment.file.start, len) else {
                    continue;
                };
                candidates.push(Region {
                    va: segment.va,
                    file_off: segment.file.start,
                    bytes,
                    executable: segment.perms & PERM_X != 0,
                    section: None,
                });
            }
        }

        // First claim wins: trim each region's head to what earlier ones left,
        // in the canonical order above.
        let mut regions: Vec<Region<'data>> = Vec::with_capacity(candidates.len());
        let mut covered_to = 0u64;
        let mut total = 0u64;
        let mut budget_hit = false;
        for region in candidates {
            let start = region.va.max(covered_to);
            if start >= region.end_va() {
                continue;
            }
            let skip = start - region.va;
            let Ok(skip_usize) = usize::try_from(skip) else {
                continue;
            };
            let Some(bytes) = region.bytes.get(skip_usize..) else {
                continue;
            };
            let room = EXEC_BYTES_BUDGET.saturating_sub(total);
            if room == 0 {
                budget_hit = true;
                break;
            }
            let keep = (bytes.len() as u64).min(room);
            if keep < bytes.len() as u64 {
                budget_hit = true;
            }
            let Ok(keep_usize) = usize::try_from(keep) else {
                continue;
            };
            let bytes = &bytes[..keep_usize];
            total += keep;
            covered_to = start.saturating_add(keep);
            regions.push(Region {
                va: start,
                // The head trim moves the file offset exactly as far as it
                // moves the address: both name the same byte.
                file_off: region.file_off.saturating_add(skip),
                bytes,
                ..region
            });
        }

        ImageView {
            regions,
            budget_hit,
        }
    }

    /// Every region, in ascending VA order.
    pub(crate) fn regions(&self) -> &[Region<'data>] {
        &self.regions
    }

    /// The region containing `va`, if any.
    pub(crate) fn region_containing(&self, va: u64) -> Option<&Region<'data>> {
        let position = match self.regions.binary_search_by_key(&va, |region| region.va) {
            Ok(position) => position,
            Err(0) => return None,
            Err(position) => position - 1,
        };
        self.regions
            .get(position)
            .filter(|region| region.contains(va))
    }

    /// The file intervals backing the address range `[start_va, end_va)`,
    /// appended to `out` as `(file offset, length)` pairs in ascending address
    /// order (§4.8's inverse rule).
    ///
    /// A range may cross a region boundary — a function whose bytes span two
    /// sections, or a claimed range that runs into unmapped address space — so
    /// this yields zero, one or several intervals, and addresses backed by no
    /// file bytes yield nothing. That is the same answer §4.8 gives for BSS,
    /// and it is why the classifier appends rather than returning one range:
    /// `Code` is a set of file bytes, not an interval.
    pub(crate) fn file_ranges_of(&self, start_va: u64, end_va: u64, out: &mut Vec<(u64, u64)>) {
        if end_va <= start_va {
            return;
        }
        // The region containing `start_va`, or the first one after it.
        let mut index = match self.regions.binary_search_by_key(&start_va, |r| r.va) {
            Ok(position) => position,
            Err(0) => 0,
            Err(position) => position - 1,
        };
        while let Some(region) = self.regions.get(index) {
            index += 1;
            if region.va >= end_va {
                break;
            }
            let lo = start_va.max(region.va);
            let hi = end_va.min(region.end_va());
            if hi <= lo {
                continue;
            }
            out.push((region.file_off.saturating_add(lo - region.va), hi - lo));
        }
    }

    /// Is `va` a byte of an executable region?
    pub(crate) fn is_executable(&self, va: u64) -> bool {
        self.region_containing(va)
            .is_some_and(|region| region.executable)
    }

    /// The bytes at `va`, up to the end of the region containing it.
    ///
    /// A read that would cross a region boundary comes back short rather than
    /// continuing into whatever is mapped next — §4.8's translation is
    /// per-region, and the bytes after a region's end belong to a different
    /// one or to nothing at all.
    pub(crate) fn bytes_at(&self, va: u64) -> Option<&'data [u8]> {
        let region = self.region_containing(va)?;
        let offset = usize::try_from(va - region.va).ok()?;
        region.bytes.get(offset..)
    }

    /// Read one little- or big-endian pointer-sized word at `va`.
    ///
    /// The pointer arrays §4.4.2 seeds from — `.init_array`, `.fini_array`,
    /// `.ctors`, the PE TLS callback list — are all word arrays, and all of
    /// them can be truncated or point outside the image, so this returns
    /// `None` rather than reading short.
    pub(crate) fn read_word(&self, va: u64, wide: bool, little_endian: bool) -> Option<u64> {
        let bytes = self.bytes_at(va)?;
        if wide {
            let raw: [u8; 8] = bytes.get(..8)?.try_into().ok()?;
            Some(if little_endian {
                u64::from_le_bytes(raw)
            } else {
                u64::from_be_bytes(raw)
            })
        } else {
            let raw: [u8; 4] = bytes.get(..4)?.try_into().ok()?;
            Some(u64::from(if little_endian {
                u32::from_le_bytes(raw)
            } else {
                u32::from_be_bytes(raw)
            }))
        }
    }

    /// Read one 32-bit word at `va` (PE `.pdata` and TLS fields, always
    /// little-endian).
    pub(crate) fn read_u32(&self, va: u64) -> Option<u32> {
        let bytes = self.bytes_at(va)?;
        let raw: [u8; 4] = bytes.get(..4)?.try_into().ok()?;
        Some(u32::from_le_bytes(raw))
    }
}

/// A section's file-backed, mapped prefix: the §3.3 `min(vsize, file_size)`
/// rule, which `Section::mapped_len` states on the schema side.
fn mapped_len(section: &ParsedSection) -> u64 {
    section.vsize.min(section.file.len)
}

/// Is this section part of the loaded address space at all?
///
/// §4.8's VA↔offset rule is defined over *mapped* sections, and a section with
/// no address is not in the address space — but "has an address" is a
/// per-format question and getting it wrong deletes code silently:
///
/// * **ELF.** A non-allocated section (`.symtab`, `.strtab`, `.shstrtab`,
///   `.comment`, every `.debug_*`) has `sh_addr == 0` and a size that is
///   routinely megabytes. Admitted as a region it lands at VA 0, and the
///   first-claim trim then shadows every allocated section of a PIE or shared
///   object, whose VAs start just above 0. Measured before this filter:
///   `/usr/bin/bpftool` (unstripped, 3.0 MB) produced **zero** functions with
///   no warning, a `g++ -O0 -g` build produced zero, `/usr/bin/bpftrace` lost
///   45% of its functions, and 28 of 7,148 system ELF64 files were affected —
///   low only because system binaries are stripped, while everything a
///   developer builds locally is not. `SHF_ALLOC` is exactly this question,
///   and the ELF backend already records it as `PERM_R` (an allocated section
///   is readable once mapped; ELF has no separate read flag).
/// * **PE.** Every section of an image is mapped by the loader, and the
///   characteristics word says what the *permissions* are, not whether the
///   section exists in the address space. A section without
///   `IMAGE_SCN_MEM_READ` is unusual, but it is still mapped, and dropping an
///   execute-only section would be this same bug in the other format.
fn is_mapped(format: ContainerFormat, section: &ParsedSection) -> bool {
    match format {
        ContainerFormat::Elf32 | ContainerFormat::Elf64 => section.perms & PERM_R != 0,
        ContainerFormat::Pe32 | ContainerFormat::Pe32Plus => true,
    }
}

fn slice_of(data: &[u8], start: u64, len: u64) -> Option<&[u8]> {
    let start = usize::try_from(start).ok()?;
    let len = usize::try_from(len).ok()?;
    data.get(start..start.checked_add(len)?)
}

/// First-claim byte ownership over VA space (§4.4.2).
///
/// Intervals are disjoint and maximal: inserting `[a, b)` next to an existing
/// `[b, c)` yields `[a, c)`, so the set's size tracks the *shape* of the
/// claimed code rather than the number of instructions in it, and a linear run
/// of 100,000 decoded instructions is one entry.
#[derive(Debug, Default, Clone)]
pub(crate) struct ClaimSet {
    /// start → end, disjoint and non-adjacent.
    intervals: BTreeMap<u64, u64>,
    total: u64,
}

impl ClaimSet {
    /// Is this address claimed?
    pub(crate) fn contains(&self, va: u64) -> bool {
        self.intervals
            .range(..=va)
            .next_back()
            .is_some_and(|(_, end)| va < *end)
    }

    /// The lowest claimed address in `[start, end)`, if any.
    ///
    /// This is what stops a descent at the first byte another function already
    /// owns, including the case where the *instruction* would straddle the
    /// boundary — claiming half an instruction someone else owns is exactly
    /// the ownership dispute §4.4.2 makes impossible by construction.
    pub(crate) fn first_claim_in(&self, start: u64, end: u64) -> Option<u64> {
        if start >= end {
            return None;
        }
        if let Some((claim_start, claim_end)) = self.intervals.range(..=start).next_back() {
            if start < *claim_end {
                return Some(start.max(*claim_start));
            }
        }
        self.intervals
            .range(start..)
            .next()
            .map(|(claim_start, _)| *claim_start)
            .filter(|claim_start| *claim_start < end)
    }

    /// The end of the claimed interval containing `va`, or `None` when `va` is
    /// unclaimed.
    ///
    /// Intervals are maximal and non-adjacent, so this is "the next address
    /// that might not be claimed" — which is how the phase-2 scan skips a
    /// claimed function in one step instead of one lookup per byte.
    pub(crate) fn claim_end(&self, va: u64) -> Option<u64> {
        self.intervals
            .range(..=va)
            .next_back()
            .map(|(_, end)| *end)
            .filter(|end| va < *end)
    }

    /// Claim `[start, end)`, merging with any neighbours.
    ///
    /// The caller must have checked [`ClaimSet::first_claim_in`] first: this
    /// counts every byte of the interval as newly claimed, which is true only
    /// when none of them was claimed before.
    pub(crate) fn insert(&mut self, start: u64, end: u64) {
        if start >= end {
            return;
        }
        self.total = self.total.saturating_add(end - start);
        let mut new_start = start;
        let mut new_end = end;
        // Absorb the interval ending at or overlapping our start …
        if let Some((left_start, left_end)) = self
            .intervals
            .range(..=start)
            .next_back()
            .map(|(s, e)| (*s, *e))
        {
            if left_end >= start {
                new_start = left_start;
                new_end = new_end.max(left_end);
                self.intervals.remove(&left_start);
            }
        }
        // … and every interval starting inside the result.
        let following: Vec<u64> = self
            .intervals
            .range(new_start..=new_end)
            .map(|(s, _)| *s)
            .collect();
        for key in following {
            if let Some(right_end) = self.intervals.remove(&key) {
                new_end = new_end.max(right_end);
            }
        }
        self.intervals.insert(new_start, new_end);
    }

    /// Bytes claimed, exactly (§3.5's `claimed_len`).
    pub(crate) fn claimed_len(&self) -> u64 {
        self.total
    }

    /// The claimed interval containing `va`, as `(start, length)`.
    ///
    /// O(log n), where [`ClaimSet::ranges`] is O(n) *and allocates*: the
    /// jump-table matcher needs the start of the block it is standing in, once
    /// per indirect jump, and a function may hold tens of thousands of
    /// intervals — asking for all of them each time is quadratic in a
    /// function's own size, which the decode budget does not bound (§9.6).
    pub(crate) fn range_containing(&self, va: u64) -> Option<(u64, u64)> {
        self.intervals
            .range(..=va)
            .next_back()
            .filter(|(_, end)| va < **end)
            .map(|(start, end)| (*start, end.saturating_sub(*start)))
    }

    /// The claimed intervals as `(start, length)` pairs in VA order: maximal,
    /// disjoint and non-adjacent, which is §3.9's "coalesced" for
    /// `Function::ranges` before the §4.4.5 cap is applied.
    pub(crate) fn ranges(&self) -> Vec<(u64, u64)> {
        self.intervals
            .iter()
            .map(|(start, end)| (*start, end.saturating_sub(*start)))
            .collect()
    }
}
