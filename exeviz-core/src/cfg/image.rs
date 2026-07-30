//! The decoding view this stage reads through (design §4.8).
//!
//! A thin wrapper over discovery's [`ImageView`](crate::discovery::image) —
//! the same §4.8 VA→file translation, built from the same tables, so the two
//! stages cannot disagree about where a virtual address's bytes are — plus
//! the per-region decoder cache that makes a second pass over 1,048,576
//! instructions cheap. `iced-x86`'s decoder construction is not free, and one
//! decoder per function measured slower than one per region on the same
//! corpus (the same finding §4.4's descent records).
//!
//! Rebuilding the view rather than borrowing discovery's is deliberate. It is
//! a pure function of `(parse, data)` — a sort of the section table and a
//! first-claim trim, no file read — so the two builds are identical by
//! construction, and threading a lifetime-carrying view out of
//! [`Discovered`](crate::discovery::Discovered) would put a borrow of the
//! input into a type the analysis stage owns.

use iced_x86::Mnemonic;

use crate::container::ContainerParse;
use crate::disasm::{Bitness, Decoder, Insn};
use crate::discovery::image::{ImageView, Region};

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

    /// Decode the instruction at `va`, with the mnemonic §14.2 classifies.
    ///
    /// `None` when `va` is in no executable region — which, for an address
    /// inside a claimed range, means the container's own tables no longer map
    /// it, not that the range was wrong.
    pub(super) fn decode(&mut self, va: u64) -> Option<(Insn, Mnemonic)> {
        let index = self.region_index(va)?;
        let region = *self.regions.get(index)?;
        let bitness = self.bitness;
        let decoder = self
            .decoders
            .get_mut(index)?
            .get_or_insert_with(|| Decoder::new(bitness, region.bytes, region.va));
        let insn = decoder.decode(va)?;
        Some((insn, decoder.last().mnemonic()))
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
