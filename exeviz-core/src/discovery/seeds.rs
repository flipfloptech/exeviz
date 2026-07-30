//! Canonical phase-1 seeds (design §4.4.2, seed kinds 1–8).
//!
//! Phase 1 is **flag-independent and deterministic**, and this module is where
//! that is won or lost: it is the only place that decides *which* addresses
//! define the canonical function set, and §5 keys identity to that set. So:
//!
//! * no CLI option reaches this module — [`Options`](super::Options) is not
//!   passed to it, which is a structural statement rather than a promise;
//! * every collection is a `BTreeMap`/`BTreeSet` or a `Vec` walked in table
//!   order, so nothing depends on iteration order (§10 mechanism 3);
//! * every source is bounded by a fixed cap consumed in table order, so a
//!   hostile table truncates to a deterministic prefix (§9.5).
//!
//! Changing anything here changes fingerprints, and is therefore a
//! `NORMALIZATION_VERSION` event (§2.5, §5.5).
//!
//! # The seed rank
//!
//! Sources are gathered in `SeedKind` rank order, and the first source to name
//! an address owns its [`Discovery`] provenance. Rank is not a quality
//! judgement — it is a fixed order so that two runs agree — but it does run
//! from "the file says this is the entry point" to "the file has a pointer
//! here that a loader will call".

use std::collections::{BTreeMap, BTreeSet};

use crate::container::{ContainerFormat, ContainerParse, SymbolSource};
use crate::disasm::{Bitness, Decoder, Flow};
use crate::features::{Discovery, SeedKind, ThunkKind};

use super::ehframe;
use super::image::ImageView;

/// Entries examined per pointer array (`.init_array`, `.fini_array`,
/// `.ctors`, `.dtors`, the PE TLS callback list).
///
/// A pointer array is as long as its section header says, and a hostile one
/// says 1 GiB. Real arrays hold a handful of entries; 65,536 is the schema's
/// function cap, past which a seed cannot become a function anyway.
const POINTER_ARRAY_CAP: usize = 65_536;

/// `RUNTIME_FUNCTION` records examined in the PE exception table (§4.4.2 seed
/// 5). Each is 12 bytes, so the cap covers a 3 MiB `.pdata` — four times the
/// schema's function cap, past which a record cannot become a function.
const PDATA_ENTRY_CAP: usize = 262_144;

/// Thunk stubs recorded per image (§3.5's `MAX_THUNKS`, applied at the source
/// so the scan stops rather than filling a list `finalize()` would truncate).
const THUNK_CAP: usize = 65_536;

/// One import thunk found by the stub scan (§4.4.2 seed 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ThunkHit {
    /// Address of the stub's first byte.
    pub(crate) va: u64,
    /// Bytes the stub occupies: the absorbed `endbr64`/`bnd` prefixes plus the
    /// indirect jump itself.
    ///
    /// §3.5's `Thunk` carries only the address, because that is what a caller
    /// calls and what §7.2.7's ticks need. The *extent* is recorded here
    /// because §4.6 precedence 3 classifies "thunk byte ranges", and this scan
    /// is the only place that knows where a stub ends: it has already decoded
    /// the jump. Deriving it again in the classifier would be a second decoder
    /// with a second chance to disagree — and matching the stub to a function
    /// entry instead does not work, because a stub nothing calls is a barrier
    /// (`seeds.entries`) rather than a discovered function: 96 of `/usr/bin/ls`'s
    /// 98 `-fno-plt` jump stubs are exactly that shape.
    pub(crate) len: u64,
    /// Provisional import index — the position of the import in
    /// `ContainerParse::imports`, which is the provisional index the analysis
    /// stage assigns and `finalize()` rewrites (§3.9).
    pub(crate) import: u32,
    /// Stub shape (§3.5).
    pub(crate) kind: ThunkKind,
}

/// Everything phase 1 gathered before a single instruction was decoded.
#[derive(Debug, Default)]
pub(crate) struct Seeds {
    /// Address → provenance, in ascending address order: the §4.4.2 worklist.
    pub(crate) worklist: BTreeMap<u64, Discovery>,
    /// Every canonical entry address, including ones already claimed. Descent
    /// stops at these: they are where another function starts.
    pub(crate) entries: BTreeSet<u64>,
    /// Symbol/export names by address, for `Function::name` (§3.5).
    pub(crate) names: BTreeMap<u64, (u8, String)>,
    /// Import thunks, in scan order.
    pub(crate) thunks: Vec<ThunkHit>,
    /// Which sources produced at least one usable address (§3.2).
    pub(crate) sources: BTreeSet<SeedKind>,
    /// A seed source hit its cap, or `.eh_frame` was truncated.
    pub(crate) budget_hit: bool,
}

impl Seeds {
    /// Record a seed address, keeping the first (highest-rank) source's
    /// provenance.
    ///
    /// Returns whether the address was usable at all — an address outside
    /// every executable region is not, and §4.4.2 says so for `.eh_frame`
    /// specifically; the same rule applies to every source, because a seed
    /// that is not code cannot start a function.
    fn add(&mut self, image: &ImageView<'_>, va: u64, discovery: Discovery) -> bool {
        if va == 0 || !image.is_executable(va) {
            return false;
        }
        self.entries.insert(va);
        self.worklist.entry(va).or_insert(discovery);
        true
    }

    /// Record a name for an address, preferring the lower rank and then the
    /// bytewise-smaller name.
    ///
    /// Aliases at one address are common (a weak alias, a versioned symbol and
    /// its unversioned twin), and the tie-break has to be a property of the
    /// *values*: table order is a link-order artifact, and a name that moved
    /// with the link order would churn the sidecar on a rebuild. Names never
    /// feed the fingerprint (§5.4), so this is about the sidecar being stable,
    /// not about identity.
    fn name(&mut self, va: u64, rank: u8, name: &str) {
        if name.is_empty() {
            return;
        }
        match self.names.get(&va) {
            Some((existing_rank, existing))
                if (*existing_rank, existing.as_str()) <= (rank, name) => {}
            _ => {
                self.names.insert(va, (rank, name.to_owned()));
            }
        }
    }
}

/// Gather every canonical seed (§4.4.2 seeds 1–8).
///
/// `bitness` is needed by the thunk scan, which decodes; nothing else here
/// decodes an instruction.
pub(crate) fn gather(parse: &ContainerParse, image: &ImageView<'_>, bitness: Bitness) -> Seeds {
    let mut seeds = Seeds::default();

    // 1 — the entry point. `Discovery::EntryDescent` rather than a seed-kind
    // rename: §3.5's variant is "reached by recursive descent from the entry
    // point", and this address is where that descent starts.
    if seeds.add(image, parse.entry_va, Discovery::EntryDescent) {
        seeds.sources.insert(SeedKind::Entry);
    }

    // 2 — exports. An ELF export is a defined `.dynsym` entry of any type, so
    // the executable-region test is what keeps data exports out.
    for export in &parse.exports {
        if seeds.add(image, export.va, Discovery::Export) {
            seeds.sources.insert(SeedKind::Export);
        }
        seeds.name(export.va, 0, &export.name);
    }

    // 3, 4 — function-typed symbols, `.symtab` before `.dynsym`.
    for source in [SymbolSource::SymTab, SymbolSource::DynSym] {
        let (kind, discovery, rank) = match source {
            SymbolSource::SymTab => (SeedKind::Symbol, Discovery::Symbol, 1u8),
            SymbolSource::DynSym => (SeedKind::DynSymbol, Discovery::DynSymbol, 2u8),
        };
        for symbol in parse.symbols.iter().filter(|s| s.source == source) {
            if seeds.add(image, symbol.va, discovery) {
                seeds.sources.insert(kind);
            }
            seeds.name(symbol.va, rank, &symbol.name);
        }
    }

    // 5 — PLT/IAT stubs. This both records `Thunk`s and marks their addresses
    // as function starts, so a neighbouring function cannot swallow a stub.
    scan_thunks(parse, image, bitness, &mut seeds);

    // 6 — PE `.pdata`.
    scan_pdata(parse, image, &mut seeds);

    // 7 — ELF `.eh_frame` FDEs.
    scan_eh_frame(parse, image, &mut seeds);

    // 8 — `.init_array` / `.fini_array` / `.ctors` / `.dtors`, and PE TLS
    // callbacks.
    scan_pointer_arrays(parse, image, &mut seeds);
    scan_tls_callbacks(parse, image, &mut seeds);

    seeds
}

/// Section names whose contents are pointer arrays of initializers, and the
/// seed kind each carries (§4.4.2 seed 7).
///
/// `.ctors`/`.dtors` are the pre-`.init_array` spelling and are still emitted
/// by mingw; their arrays are terminated by `-1` and start with a `-1` count
/// word, both of which the sentinel filter below drops.
const POINTER_ARRAY_SECTIONS: [(&str, SeedKind, Discovery); 4] = [
    (".init_array", SeedKind::InitArray, Discovery::InitArray),
    (".fini_array", SeedKind::FiniArray, Discovery::FiniArray),
    (".ctors", SeedKind::InitArray, Discovery::InitArray),
    (".dtors", SeedKind::FiniArray, Discovery::FiniArray),
];

fn scan_pointer_arrays(parse: &ContainerParse, image: &ImageView<'_>, seeds: &mut Seeds) {
    let wide = matches!(
        parse.format,
        ContainerFormat::Elf64 | ContainerFormat::Pe32Plus
    );
    let word = if wide { 8u64 } else { 4 };
    for section in &parse.sections {
        let Some((_, kind, discovery)) = POINTER_ARRAY_SECTIONS
            .iter()
            .find(|(name, _, _)| *name == section.name)
        else {
            continue;
        };
        let len = section.vsize.min(section.file.len);
        let count = usize::try_from(len / word).unwrap_or(0);
        if count > POINTER_ARRAY_CAP {
            seeds.budget_hit = true;
        }
        for index in 0..count.min(POINTER_ARRAY_CAP) {
            let at = section.va.saturating_add(index as u64 * word);
            let Some(target) = image.read_word(at, wide, parse.little_endian) else {
                break;
            };
            // 0 and -1 are the array's own sentinels, not addresses.
            if target == 0 || target == u64::MAX || (!wide && target == u64::from(u32::MAX)) {
                continue;
            }
            if seeds.add(image, target, *discovery) {
                seeds.sources.insert(*kind);
            }
        }
    }
}

/// PE TLS callbacks (§4.4.2 seed 8).
///
/// `IMAGE_TLS_DIRECTORY` holds four pointers and two words; the fourth pointer
/// is `AddressOfCallBacks`, which points at a NULL-terminated array of
/// callback addresses. Both levels are *virtual addresses* — not RVAs — which
/// is why the container hands over the directory's VA and the read happens
/// here, through the one VA→file mapping (§4.8).
fn scan_tls_callbacks(parse: &ContainerParse, image: &ImageView<'_>, seeds: &mut Seeds) {
    let Some(directory) = parse.tls_directory else {
        return;
    };
    let wide = parse.format == ContainerFormat::Pe32Plus;
    let word = if wide { 8u64 } else { 4 };
    // Three pointers in, then the callback list pointer.
    let field = directory.va.saturating_add(word.saturating_mul(3));
    if directory.len < word.saturating_mul(4) {
        return;
    }
    let Some(list) = image.read_word(field, wide, true) else {
        return;
    };
    if list == 0 {
        return;
    }
    for index in 0..POINTER_ARRAY_CAP {
        let at = list.saturating_add(index as u64 * word);
        let Some(callback) = image.read_word(at, wide, true) else {
            break;
        };
        if callback == 0 {
            break;
        }
        if seeds.add(image, callback, Discovery::TlsCallback) {
            seeds.sources.insert(SeedKind::TlsCallback);
        }
    }
}

/// PE x64 `.pdata` / `RUNTIME_FUNCTION` entries (§4.4.2 seed 5).
///
/// Each record is three RVAs — begin, end, unwind info — and only the first is
/// a seed. The table is read from the exception **data directory** rather than
/// from a section called `.pdata`, because the directory is what the loader
/// reads and survives a section rename.
///
/// A record whose begin RVA is zero is padding, and one whose begin is not in
/// an executable region describes an address this image does not map: both are
/// dropped by [`Seeds::add`].
fn scan_pdata(parse: &ContainerParse, image: &ImageView<'_>, seeds: &mut Seeds) {
    let Some(table) = parse.exception_table else {
        return;
    };
    const RECORD_LEN: u64 = 12;
    let count = usize::try_from(table.len / RECORD_LEN).unwrap_or(0);
    if count > PDATA_ENTRY_CAP {
        seeds.budget_hit = true;
    }
    for index in 0..count.min(PDATA_ENTRY_CAP) {
        let at = table.va.saturating_add(index as u64 * RECORD_LEN);
        let Some(begin) = image.read_u32(at) else {
            break;
        };
        if begin == 0 {
            continue;
        }
        let va = parse.image_base.saturating_add(u64::from(begin));
        if seeds.add(image, va, Discovery::Pdata) {
            seeds.sources.insert(SeedKind::Pdata);
        }
    }
}

/// ELF `.eh_frame` FDE start addresses (§4.4.2 seed 6).
fn scan_eh_frame(parse: &ContainerParse, image: &ImageView<'_>, seeds: &mut Seeds) {
    let is_elf = matches!(
        parse.format,
        ContainerFormat::Elf32 | ContainerFormat::Elf64
    );
    if !is_elf {
        return;
    }
    let Some(section) = parse.sections.iter().find(|s| s.name == ".eh_frame") else {
        return;
    };
    let len = section.vsize.min(section.file.len);
    if len == 0 {
        return;
    }
    let Some(bytes) = image.bytes_at(section.va) else {
        return;
    };
    let Ok(len) = usize::try_from(len) else {
        return;
    };
    let bytes = &bytes[..len.min(bytes.len())];
    let text_va = image
        .regions()
        .iter()
        .find(|region| region.executable)
        .map(|region| region.va);
    let scan = ehframe::scan(
        bytes,
        section.va,
        text_va,
        parse.format == ContainerFormat::Elf64,
    );
    seeds.budget_hit |= scan.budget_hit;
    for start in scan.starts {
        if seeds.add(image, start, Discovery::EhFrame) {
            seeds.sources.insert(SeedKind::EhFrame);
        }
    }
}

/// PLT stubs and IAT-referencing jump stubs (§4.4.2 seed 4).
///
/// # What is scanned, and why a scan at all
///
/// A thunk is "a `jmp` through a slot the loader patches", and both formats
/// write it as `FF /4` with a memory operand: `jmp [rip + disp]` in 64-bit
/// code, `jmp [disp32]` in 32-bit non-PIC code. The stub's *address* is not
/// recorded anywhere in either container — the ELF `.plt` has no table of its
/// own entries, and a PE import thunk is ordinary `.text` — so finding them
/// means looking at the code.
///
/// The scan is a two-byte search over executable regions, and every hit is
/// then **verified twice**: the bytes must decode as an indirect jump, and its
/// slot must be an address the container already bound to an import
/// (`ParsedImport::slot_va`). That second test is what makes a byte search
/// safe here — `FF 25` inside a data blob or in the middle of another
/// instruction resolves to a slot no import owns, and is discarded. It is also
/// what makes the result flag-independent and stable: the set of import slots
/// is a container fact, not a heuristic.
///
/// Two prefixes are absorbed into the stub's start address so that the
/// recorded `Thunk::va` is the address a caller calls: `endbr64` (`F3 0F 1E
/// FA`), which every CET-enabled `.plt.sec` entry begins with, and the `bnd`
/// prefix (`F2`) that MPX-era binaries put on the jump itself.
fn scan_thunks(parse: &ContainerParse, image: &ImageView<'_>, bitness: Bitness, seeds: &mut Seeds) {
    // Slot VA → provisional import index. Built once; the first import to
    // claim a slot keeps it, which matters only for a malformed table that
    // binds one slot twice.
    let mut slots: BTreeMap<u64, u32> = BTreeMap::new();
    for (position, import) in parse.imports.iter().enumerate() {
        let Some(slot) = import.slot_va else { continue };
        let Ok(index) = u32::try_from(position) else {
            continue;
        };
        slots.entry(slot).or_insert(index);
    }
    if slots.is_empty() {
        return;
    }

    let is_elf = matches!(
        parse.format,
        ContainerFormat::Elf32 | ContainerFormat::Elf64
    );
    // A stub inside a `.plt`-family section is a PLT stub; the same shape
    // anywhere else is a plain jump stub, and in a PE it is an IAT stub.
    let plt_ranges: Vec<(u64, u64)> = parse
        .sections
        .iter()
        .filter(|section| section.name.starts_with(".plt") || section.name == ".iplt")
        .map(|section| (section.va, section.va.saturating_add(section.vsize)))
        .collect();

    for region in image.regions().iter().filter(|region| region.executable) {
        let mut decoder = Decoder::new(bitness, region.bytes, region.va);
        let bytes = region.bytes;
        let mut offset = 0usize;
        while offset + 1 < bytes.len() {
            if bytes[offset] != 0xff || bytes[offset + 1] != 0x25 {
                offset += 1;
                continue;
            }
            // The `bnd` prefix is part of the jump; `endbr64` is a separate
            // instruction in front of it. Both belong to the stub, so the
            // recorded address is the one a caller would call.
            let mut jump_at = offset;
            if jump_at > 0 && bytes[jump_at - 1] == 0xf2 {
                jump_at -= 1;
            }
            let mut start = jump_at;
            if start >= 4 && bytes[start - 4..start] == [0xf3, 0x0f, 0x1e, 0xfa] {
                start -= 4;
            }
            offset += 2;

            let stub_va = region.va.saturating_add(start as u64);
            let jump_va = region.va.saturating_add(jump_at as u64);
            let Some((slot, stub_len)) = decoder
                .decode(jump_va)
                .filter(|insn| insn.flow == Flow::IndirectJump)
                .and_then(|insn| insn.indirect_slot.map(|slot| (slot, insn.len)))
            else {
                continue;
            };
            let Some(import) = slots.get(&slot).copied() else {
                continue;
            };
            if seeds.thunks.len() >= THUNK_CAP {
                seeds.budget_hit = true;
                return;
            }
            let kind = if plt_ranges
                .iter()
                .any(|(low, high)| stub_va >= *low && stub_va < *high)
            {
                ThunkKind::Plt
            } else if is_elf {
                ThunkKind::JmpStub
            } else {
                ThunkKind::Iat
            };
            seeds.thunks.push(ThunkHit {
                va: stub_va,
                len: jump_va
                    .saturating_sub(stub_va)
                    .saturating_add(u64::from(stub_len)),
                import,
                kind,
            });
            seeds.sources.insert(if is_elf {
                SeedKind::PltThunk
            } else {
                SeedKind::IatThunk
            });
            // The stub's address is a function start even when nothing has
            // called it yet: recording it keeps the function *before* it from
            // decoding into it (§4.4.2's first-claim ownership needs to know
            // where the boundaries are, not only which bytes are taken).
            seeds.entries.insert(stub_va);
        }
    }
}
