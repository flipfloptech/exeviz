//! ELF `.eh_frame` FDE start addresses (design §4.4.2 seed 6, Resolved
//! Question 3).
//!
//! This is the seed that makes stripped ELF work. A compiler emits one FDE per
//! function whether or not the binary keeps its symbols — unwinding is a
//! runtime requirement, not a debugging convenience — so `.eh_frame` recovers
//! most of what `strip` removed, and §4.4.4 leans on it: *canonical* coverage
//! of a stripped ELF approaches the unstripped set, at no cost in identity,
//! because the seed was promoted into phase 1 before `NORMALIZATION_VERSION` 1
//! froze.
//!
//! # Degrade, don't fail (§4.1, §9.1)
//!
//! Malformed CFI parses as far as it goes: the entry iterator stops at the
//! first error and everything already read stands. An FDE whose initial
//! address is not in an executable section is discarded by the caller — a
//! `.eh_frame` may describe addresses this image does not map, and §4.4.2 says
//! so explicitly.
//!
//! # Bounded work (§9.6)
//!
//! `gimli` reads within the section slice, so the work is bounded by the
//! section's length — but a 100 MiB `.eh_frame` of two-byte entries is 50
//! million iterations, and every one of them would allocate nothing and cost
//! real time. [`FDE_ENTRY_CAP`] charges each entry examined, CIE or FDE, and
//! stops the walk when the budget is spent.

use gimli::{BaseAddresses, CieOrFde, EhFrame, LittleEndian, UnwindSection};

/// `.eh_frame` entries (CIEs and FDEs together) examined per parse.
///
/// Four times the schema's function cap: an image cannot usefully seed more
/// functions than discovery may keep, and the margin covers the CIEs and the
/// FDEs whose addresses fall outside executable sections.
pub(crate) const FDE_ENTRY_CAP: usize = 262_144;

/// What one `.eh_frame` walk produced.
#[derive(Debug, Default)]
pub(crate) struct EhFrameScan {
    /// FDE initial addresses, in table order (the caller sorts).
    pub(crate) starts: Vec<u64>,
    /// The walk stopped at a malformed entry (§9.1: degrade and continue).
    pub(crate) truncated: bool,
    /// [`FDE_ENTRY_CAP`] stopped the walk.
    pub(crate) budget_hit: bool,
}

/// Collect FDE initial addresses from an ELF `.eh_frame` section.
///
/// * `bytes` — the section's file-backed contents.
/// * `section_va` — its virtual address, which is the base every `pcrel`
///   pointer encoding in the section is relative to. Getting this wrong does
///   not fail; it silently shifts every address, which is why it comes from
///   the section header rather than from a guess.
/// * `text_va` — the lowest executable section's VA, for the rare `textrel`
///   encoding.
/// * `wide` — 64-bit ELF, which fixes the address size for absolute pointer
///   encodings.
///
/// Big-endian images are not read: v1's Tier 2 is x86 and x86-64 (§1.2), both
/// little-endian, and the caller only reaches this for a supported ISA. The
/// endianness is therefore fixed rather than plumbed, which keeps `gimli`'s
/// generic parameter monomorphized once.
pub(crate) fn scan(bytes: &[u8], section_va: u64, text_va: Option<u64>, wide: bool) -> EhFrameScan {
    let mut out = EhFrameScan::default();
    if bytes.is_empty() {
        return out;
    }
    let mut eh_frame = EhFrame::new(bytes, LittleEndian);
    eh_frame.set_address_size(if wide { 8 } else { 4 });
    let mut bases = BaseAddresses::default().set_eh_frame(section_va);
    if let Some(text) = text_va {
        bases = bases.set_text(text);
    }

    let mut entries = eh_frame.entries(&bases);
    let mut examined = 0usize;
    loop {
        if examined >= FDE_ENTRY_CAP {
            out.budget_hit = true;
            break;
        }
        examined += 1;
        match entries.next() {
            Ok(None) => break,
            Ok(Some(CieOrFde::Cie(_))) => {}
            Ok(Some(CieOrFde::Fde(partial))) => {
                // The CIE is re-parsed per FDE. `gimli` offers a cache for
                // this; it is a `HashMap`-shaped API and the lint wall bans
                // unordered containers in this crate (§10 mechanism 3), so the
                // straight parse is what runs. A CIE is a handful of bytes and
                // the cost is not measurable next to the descent that follows.
                match partial.parse(|_, bases, offset| eh_frame.cie_from_offset(bases, offset)) {
                    Ok(fde) => out.starts.push(fde.initial_address()),
                    Err(_) => {
                        out.truncated = true;
                        break;
                    }
                }
            }
            Err(_) => {
                out.truncated = true;
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hand-built `.eh_frame`: one CIE, two FDEs, then the terminator.
    ///
    /// The layout is the one every GCC/Clang x86-64 build emits — a `zR`
    /// augmentation selecting `DW_EH_PE_pcrel | DW_EH_PE_sdata4` pointers —
    /// so the addresses come out relative to the section VA, exactly as they
    /// do in a real binary.
    fn eh_frame_bytes(section_va: u64, functions: &[(u64, u32)]) -> Vec<u8> {
        let mut out: Vec<u8> = Vec::new();
        // --- CIE ---
        let mut cie = Vec::new();
        cie.extend_from_slice(&0u32.to_le_bytes()); // CIE id
        cie.push(1); // version
        cie.extend_from_slice(b"zR\0"); // augmentation
        cie.push(1); // code alignment factor (ULEB)
        cie.push(0x78); // data alignment factor (SLEB, -8)
        cie.push(16); // return address register
        cie.push(1); // augmentation data length
        cie.push(0x1b); // DW_EH_PE_pcrel | DW_EH_PE_sdata4
        while (cie.len() + 4) % 8 != 0 {
            cie.push(0); // DW_CFA_nop
        }
        out.extend_from_slice(&(cie.len() as u32).to_le_bytes());
        out.extend_from_slice(&cie);

        for (start, len) in functions {
            let mut fde = Vec::new();
            let cie_pointer_at = out.len() as u64 + 4;
            // CIE pointer: distance back to the CIE from this field.
            fde.extend_from_slice(&(cie_pointer_at as u32).to_le_bytes());
            // pcrel sdata4 initial location, relative to its own address.
            let pc_field_va = section_va + out.len() as u64 + 8;
            let delta = start.wrapping_sub(pc_field_va) as i64 as i32;
            fde.extend_from_slice(&delta.to_le_bytes());
            fde.extend_from_slice(&len.to_le_bytes()); // address range
            fde.push(0); // augmentation data length
            while (fde.len() + 4) % 8 != 0 {
                fde.push(0);
            }
            out.extend_from_slice(&(fde.len() as u32).to_le_bytes());
            out.extend_from_slice(&fde);
        }
        out.extend_from_slice(&0u32.to_le_bytes()); // terminator
        out
    }

    #[test]
    fn fde_start_addresses_are_recovered() {
        let section_va = 0x40_2000;
        let bytes = eh_frame_bytes(section_va, &[(0x40_1000, 0x20), (0x40_1120, 0x44)]);
        let scan = scan(&bytes, section_va, Some(0x40_1000), true);
        assert_eq!(scan.starts, vec![0x40_1000, 0x40_1120]);
        assert!(!scan.truncated);
        assert!(!scan.budget_hit);
    }

    /// A section cut in half mid-FDE keeps what it had (§9.1).
    #[test]
    fn a_truncated_section_degrades() {
        let section_va = 0x40_2000;
        let bytes = eh_frame_bytes(section_va, &[(0x40_1000, 0x20), (0x40_1120, 0x44)]);
        let cut = &bytes[..bytes.len() - 12];
        let scan = scan(cut, section_va, None, true);
        assert_eq!(scan.starts, vec![0x40_1000]);
        assert!(scan.truncated);
    }

    /// Every prefix and every single-byte corruption of a valid section either
    /// parses or degrades — never panics (§9.6).
    #[test]
    fn hostile_sections_never_panic() {
        let section_va = 0x1000;
        let good = eh_frame_bytes(section_va, &[(0x800, 0x10), (0x820, 0x10), (0x900, 0x30)]);
        for cut in 0..good.len() {
            let _ = scan(&good[..cut], section_va, Some(0x800), true);
            let _ = scan(&good[..cut], section_va, Some(0x800), false);
        }
        for index in 0..good.len() {
            for patch in [0x00u8, 0xff, 0x80, 0x7f] {
                let mut corrupt = good.clone();
                corrupt[index] = patch;
                // Whatever comes back is bounded and is not a panic; a
                // corrupted length field can reinterpret the section as any
                // number of entries, so the count is not the property here.
                let scan = scan(&corrupt, section_va, Some(0x800), true);
                assert!(scan.starts.len() <= FDE_ENTRY_CAP);
            }
        }
    }

    /// An empty or absent section is not an error.
    #[test]
    fn an_empty_section_yields_nothing() {
        let scan = scan(&[], 0x1000, None, true);
        assert!(scan.starts.is_empty());
        assert!(!scan.truncated);
    }
}
