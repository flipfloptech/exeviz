//! The packer heuristic (design §4.9) — a warning, never a failure.
//!
//! §4.9: flag `SuspectedPacker` when at least two of four signals fire.
//!
//! | | signal | measured here as |
//! |---|---|---|
//! | a | ≥ 60% of mapped bytes lie in windows ≥ 7.0 bits | the exact byte count of the mapped union inside windows at or above [`PACKER_ENTROPY_Q`] |
//! | b | fewer than 5 imports | `parse.imports.len() < `[`PACKER_MIN_IMPORTS`] |
//! | c | any writable+executable section | `perms & (W\|X) == W\|X` |
//! | d | known packer section names | [`PACKER_SECTION_NAMES`], ASCII-case-insensitive |
//!
//! Everything after that is §9.3: the warning is data, the full Tier 1 and
//! best-effort Tier 2 still run, and the render proceeds — "a packed binary's
//! uniform high-entropy field is itself an honest portrait".
//!
//! # Why this is not read off the class map
//!
//! `ByteClass::HighEntropy` is precedence 7 (§4.6), so a byte in a 7.9-bit
//! window that is also a header, a string or claimed code carries the *other*
//! class. Counting class-map bytes would therefore under-report exactly the
//! files this heuristic exists for: UPX's payload section is one enormous
//! high-entropy blob, but a compressed `.text` that discovery managed to walk
//! would vanish from the count. Signal (a) is defined over windows and mapped
//! bytes, so it is computed from windows and mapped bytes.
//!
//! # No floats (invariant B2)
//!
//! The 60% test is `high · 100 ≥ mapped · 60` in `u128`; the percentage in the
//! warning text is integer division. Entropy itself is already quantized to
//! 1/512 bit by §3.4, so "7.0 bits" is the exact integer 3,584.

use crate::container::{ContainerParse, PERM_W, PERM_X};
use crate::features::limits::{
    PACKER_ENTROPY_Q, PACKER_HIGH_ENTROPY_PERCENT, PACKER_MIN_IMPORTS, PACKER_SIGNALS_REQUIRED,
};
use crate::features::{EntropyCurve, Warning, WarningCode};

/// Section names that name a packer (§4.9's "known packer section names").
///
/// Sorted, lower-case, compared ASCII-case-insensitively against the section
/// name as the container spells it. Deliberately short and boring: every entry
/// is a section name a *specific* packer writes, so a false positive needs a
/// linker to have chosen the same name. Growing it is cheap; growing it with
/// generic names like `.text1` would not be.
const PACKER_SECTION_NAMES: [&str; 24] = [
    ".adata",   // ASPack
    ".aspack",  // ASPack
    ".boom",    // The Boomerang
    ".enigma1", // Enigma Protector
    ".enigma2", // Enigma Protector
    ".mpress1", // MPRESS
    ".mpress2", // MPRESS
    ".nsp0",    // NsPack
    ".nsp1",    // NsPack
    ".nsp2",    // NsPack
    ".packed",  // RLPack / generic
    ".petite",  // Petite
    ".rlpack",  // RLPack
    ".themida", // Themida
    ".upack",   // Upack
    ".vmp0",    // VMProtect
    ".vmp1",    // VMProtect
    ".vmp2",    // VMProtect
    ".winlice", // WinLicense
    ".y0da",    // yoda's crypter
    "fsg!",     // FSG
    "upx!",     // UPX
    "upx0",     // UPX
    "upx1",     // UPX
];

/// Apply §4.9. `None` when fewer than two signals fire.
///
/// `file_size` is the input's length, which fixes the entropy window geometry
/// (§3.4); `entropy` must be the curve the byte pass produced for the same
/// input.
#[must_use]
pub fn check(parse: &ContainerParse, entropy: &EntropyCurve, file_size: u64) -> Option<Warning> {
    let mut signals: Vec<String> = Vec::new();

    // (a) — the mapped union's overlap with high-entropy windows.
    let mapped = mapped_union(parse, file_size);
    let mapped_bytes: u64 = mapped
        .iter()
        .map(|(start, end)| end.saturating_sub(*start))
        .fold(0, u64::saturating_add);
    let high_bytes = high_entropy_bytes(&mapped, entropy, file_size);
    if mapped_bytes > 0
        && u128::from(high_bytes) * 100 >= u128::from(mapped_bytes) * PACKER_HIGH_ENTROPY_PERCENT
    {
        let percent = high_bytes.saturating_mul(100) / mapped_bytes;
        signals.push(format!(
            "{percent}% of mapped bytes in windows at or above 7.0 bits"
        ));
    }

    // (b) — an import table too thin to be a real program's.
    let imports = parse.imports.len();
    if imports < PACKER_MIN_IMPORTS {
        signals.push(format!("{imports} import(s)"));
    }

    // (c) — self-modifying-shaped permissions. First section in table order,
    // so the text is a function of the file rather than of iteration luck.
    if let Some(section) = parse
        .sections
        .iter()
        .find(|section| section.perms & (PERM_W | PERM_X) == PERM_W | PERM_X)
    {
        signals.push(format!(
            "writable+executable section {:?}",
            section.name.as_str()
        ));
    }

    // (d) — a section a packer named.
    if let Some(section) = parse
        .sections
        .iter()
        .find(|section| is_packer_section(&section.name))
    {
        signals.push(format!("packer section name {:?}", section.name.as_str()));
    }

    if signals.len() < PACKER_SIGNALS_REQUIRED {
        return None;
    }
    Some(Warning::new(
        WarningCode::SuspectedPacker,
        format!(
            "{} of 4 §4.9 signals: {}; analysis continues (§9.3)",
            signals.len(),
            signals.join("; ")
        ),
    ))
}

/// Is this a section name §4.9 lists?
fn is_packer_section(name: &str) -> bool {
    // Names come from the file, so the comparison is ASCII-case-insensitive
    // and allocation-free: UPX writes `UPX0`, some builders lower-case it.
    PACKER_SECTION_NAMES
        .iter()
        .any(|known| known.eq_ignore_ascii_case(name))
}

/// The file bytes some section or segment maps, as a sorted, coalesced
/// interval list.
///
/// This is §3.6's "mapped" — the complement of `Overlay` — computed from the
/// tables rather than from the class map, for the reason in the module docs.
fn mapped_union(parse: &ContainerParse, file_size: u64) -> Vec<(u64, u64)> {
    let mut ranges: Vec<(u64, u64)> =
        Vec::with_capacity(parse.sections.len() + parse.segments.len());
    let mut add = |start: u64, len: u64| {
        let start = start.min(file_size);
        let end = start.saturating_add(len).min(file_size);
        if end > start {
            ranges.push((start, end));
        }
    };
    for section in &parse.sections {
        add(section.file.start, section.file.len);
    }
    for segment in &parse.segments {
        add(segment.file.start, segment.file.len);
    }
    ranges.sort_unstable();

    let mut union: Vec<(u64, u64)> = Vec::with_capacity(ranges.len());
    for (start, end) in ranges {
        match union.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => union.push((start, end)),
        }
    }
    union
}

/// Bytes of `mapped` that fall in entropy windows at or above
/// [`PACKER_ENTROPY_Q`].
///
/// A two-pointer merge over two sorted lists: the coalesced mapped intervals
/// (≤ 8,192 of them) and the windows (~4,096 by §3.4's rule), so the cost is
/// their sum rather than their product.
fn high_entropy_bytes(mapped: &[(u64, u64)], entropy: &EntropyCurve, file_size: u64) -> u64 {
    let mut total = 0u64;
    let mut window = 0usize;
    for (start, end) in mapped {
        // Skip windows that end before this interval starts.
        while let Some((_, window_end)) = entropy.window_range(window, file_size) {
            if window_end <= *start {
                window += 1;
            } else {
                break;
            }
        }
        let mut cursor = window;
        while let Some((window_start, window_end)) = entropy.window_range(cursor, file_size) {
            if window_start >= *end {
                break;
            }
            if entropy
                .values_q
                .get(cursor)
                .is_some_and(|value| *value >= PACKER_ENTROPY_Q)
            {
                let low = window_start.max(*start);
                let high = window_end.min(*end);
                total = total.saturating_add(high.saturating_sub(low));
            }
            cursor += 1;
        }
    }
    total
}
