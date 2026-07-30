//! The decoding view the normalizer reads through (design §4.8).
//!
//! The §4.8 VA→file translation itself is **not** re-implemented here: this is
//! [`ImageView`](crate::discovery::image::ImageView), built from the same
//! `(parse, data)` discovery built it from, so the three stages that walk code
//! cannot disagree about where a virtual address's bytes live.
//!
//! What is local is the per-region decoder cache and *what a decode returns*.
//! §4.5's wrapper hands back `(Insn, Mnemonic)`, which is everything the CFG
//! metrics need and not enough for §5.2: a token names operand kinds, register
//! classes, displacements and immediates, all of which live on the raw
//! `iced-x86` instruction, and the relocation rule needs the byte offset of the
//! displacement field inside the encoding — which only the decoder that
//! produced the instruction can report. Widening the CFG wrapper to return all
//! of that would push `iced-x86` detail into a stage that has no use for it, so
//! the two wrappers differ in their *return type* while sharing the rule.

use iced_x86::Instruction;

use crate::container::ContainerParse;
use crate::disasm::{Bitness, Decoder, Insn};
use crate::discovery::image::{ImageView, Region};

/// One decoded instruction, with everything §5.2 tokenizes from.
#[derive(Debug, Clone, Copy)]
pub(super) struct Decoded {
    /// The flow-control summary shared with §4.4 and §4.5.
    pub(super) insn: Insn,
    /// The raw instruction: operand kinds, registers, displacement, immediates.
    pub(super) raw: Instruction,
    /// Virtual address range `[start, end)` of the encoded displacement field,
    /// when the instruction has one — §5.2's relocation-overlap test.
    pub(super) displacement_field: Option<(u64, u64)>,
}

/// The image, with one lazily built decoder per region.
#[derive(Debug)]
pub(super) struct Image<'data> {
    regions: Vec<Region<'data>>,
    decoders: Vec<Option<Decoder<'data>>>,
    bitness: Bitness,
}

impl<'data> Image<'data> {
    /// Build the view and the (empty) decoder cache.
    pub(super) fn build(parse: &ContainerParse, data: &'data [u8], bitness: Bitness) -> Self {
        let view = ImageView::build(parse, data);
        let regions: Vec<Region<'data>> = view.regions().to_vec();
        let decoders = (0..regions.len()).map(|_| None).collect();
        Image {
            regions,
            decoders,
            bitness,
        }
    }

    /// Decode the instruction at `va`, or `None` when `va` is in no executable
    /// region.
    pub(super) fn decode(&mut self, va: u64) -> Option<Decoded> {
        let index = self.region_index(va)?;
        let region = *self.regions.get(index)?;
        let bitness = self.bitness;
        let decoder = self
            .decoders
            .get_mut(index)?
            .get_or_insert_with(|| Decoder::new(bitness, region.bytes, region.va));
        let insn = decoder.decode(va)?;
        // `Instruction` is `Copy`, so the borrow of the decoder ends here and
        // the constant offsets — which describe *this* instruction and are
        // only valid until the next decode — are read while it is still the
        // decoder's last.
        let raw = *decoder.last();
        let offsets = decoder.constant_offsets();
        let displacement_field = displacement_field(
            va,
            offsets.displacement_offset(),
            offsets.displacement_size(),
        );
        Some(Decoded {
            insn,
            raw,
            displacement_field,
        })
    }

    /// Index of the executable region containing `va`.
    fn region_index(&self, va: u64) -> Option<usize> {
        let position = match self.regions.binary_search_by_key(&va, |region| region.va) {
            Ok(position) => position,
            Err(0) => return None,
            Err(position) => position - 1,
        };
        let region = self.regions.get(position)?;
        (va >= region.va && va < region.end_va() && region.executable).then_some(position)
    }
}

/// The displacement field's `[start, end)` in virtual-address space.
///
/// `None` when the instruction encodes no displacement (`size == 0`), which is
/// most of them, and when the arithmetic would wrap — reachable only from a
/// section mapped against the top of the address space.
fn displacement_field(va: u64, offset: usize, size: usize) -> Option<(u64, u64)> {
    if size == 0 {
        return None;
    }
    let start = va.checked_add(offset as u64)?;
    let end = start.checked_add(size as u64)?;
    Some((start, end))
}
