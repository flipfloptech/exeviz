//! The `CodeTexture` producer (design §3.5, §7.2.3).
//!
//! For every 256-byte span of every executable section, three numbers:
//! how many instructions start in it, the sum of their lengths, and the sum of
//! their squares. The mandala's ring 3 reconstructs the mean and variance of
//! instruction length from them (§7.2.3) — long average instructions draw
//! coarse open hatching, dense 1–3-byte arithmetic draws fine tight hatching,
//! and high variance jitters the hatch endpoints.
//!
//! # Why the `u16`s are safe
//!
//! §3.5's proof, restated as the property this module maintains: an
//! instruction is attributed to the span holding its **first byte**, and
//! first-claim ownership (§4.4.2) gives each byte to at most one instruction,
//! so at most 256 instructions are attributed to a 256-byte span. Each is at
//! most 15 bytes, so `len_sum ≤ 3,840` and `len_sq_sum ≤ 57,600`, both inside
//! `u16`. `TextureRun::from_spans` debug-asserts all three bounds, and the
//! accumulators saturate rather than wrap in release, so a future producer bug
//! draws a wrong hatch rather than corrupting the sidecar.
//!
//! # What is *not* counted
//!
//! Only claimed instructions — the ones a function owns. A decode that was
//! thrown away (it ran into another function's bytes, or the bytes were not an
//! instruction) is not code, and counting it would put texture where §3.6 puts
//! `CodeUnclaimed`. Both phases contribute: the texture describes the code
//! that was found, and §7.2.3's ring says nothing about confidence — that is
//! ring 4's 45%-alpha job (§4.4.3).

use std::collections::BTreeMap;

use crate::container::{ContainerParse, PERM_X};
use crate::features::limits::TEXTURE_SPAN_BYTES;
use crate::features::TextureRun;

use super::image::ImageView;

/// Total spans the texture may carry, across every executable section.
///
/// §3.5 fixes a run's span count at `ceil(min(vsize, file_size) / 256)` per
/// executable section, and a hostile container can declare 4,096 executable
/// sections that each map the whole file — 1.6 billion spans for a 100 MiB
/// input, at 6 bytes each. The cap is consumed in section order, so the
/// surviving prefix is deterministic, and `BudgetExhausted` reports it.
///
/// 4,194,304 spans is 1 GiB of executable bytes and 24 MiB of accumulator,
/// which no real image approaches: 5 MiB of code is 20,480 spans (§12.4's
/// "~160 KiB encoded" figure).
const MAX_TOTAL_SPANS: u64 = 4_194_304;

/// Per-span accumulators for one executable section.
#[derive(Debug)]
struct Run {
    section: u32,
    start_va: u64,
    instr_count: Vec<u16>,
    len_sum: Vec<u16>,
    len_sq_sum: Vec<u16>,
}

/// The texture under construction.
#[derive(Debug, Default)]
pub(crate) struct Texture {
    runs: Vec<Run>,
    /// Section VA → position in `runs`, for attribution.
    by_section: BTreeMap<u32, usize>,
    /// [`MAX_TOTAL_SPANS`] stopped the run list short.
    pub(crate) budget_hit: bool,
}

impl Texture {
    /// One run per executable section, in table order, sized from the
    /// section's mapped length (§3.5).
    ///
    /// Sections with no mapped bytes get a run with zero spans rather than no
    /// run: §3.5 says one run per executable section, and a zero-span run is
    /// the honest statement that the section has no bytes to describe.
    /// `Features::verify` checks the count against the same rule.
    pub(crate) fn new(parse: &ContainerParse) -> Self {
        let mut texture = Texture::default();
        let mut total = 0u64;
        for (index, section) in parse.sections.iter().enumerate() {
            if section.perms & PERM_X == 0 {
                continue;
            }
            let Ok(section_index) = u32::try_from(index) else {
                continue;
            };
            let mapped = section.vsize.min(section.file.len);
            let spans = mapped.div_ceil(u64::from(TEXTURE_SPAN_BYTES));
            if total.saturating_add(spans) > MAX_TOTAL_SPANS {
                texture.budget_hit = true;
                break;
            }
            total += spans;
            let Ok(spans) = usize::try_from(spans) else {
                texture.budget_hit = true;
                break;
            };
            texture.by_section.insert(section_index, texture.runs.len());
            texture.runs.push(Run {
                section: section_index,
                start_va: section.va,
                instr_count: vec![0; spans],
                len_sum: vec![0; spans],
                len_sq_sum: vec![0; spans],
            });
        }
        texture
    }

    /// Attribute one claimed instruction to the span holding its first byte.
    ///
    /// A VA in no executable region, or in a section whose run the span budget
    /// dropped, is silently not counted — the alternative would be inventing a
    /// span the schema has no room for.
    pub(crate) fn record(&mut self, image: &ImageView<'_>, va: u64, len: u32) {
        let Some(region) = image.region_containing(va) else {
            return;
        };
        let Some(section) = region.section else {
            return;
        };
        let Some(position) = self.by_section.get(&section).copied() else {
            return;
        };
        let Some(run) = self.runs.get_mut(position) else {
            return;
        };
        let Some(offset) = va.checked_sub(run.start_va) else {
            return;
        };
        let Ok(span) = usize::try_from(offset / u64::from(TEXTURE_SPAN_BYTES)) else {
            return;
        };
        let (Some(count), Some(sum), Some(square)) = (
            run.instr_count.get_mut(span),
            run.len_sum.get_mut(span),
            run.len_sq_sum.get_mut(span),
        ) else {
            return;
        };
        let len16 = u16::try_from(len).unwrap_or(u16::MAX);
        *count = count.saturating_add(1);
        *sum = sum.saturating_add(len16);
        *square = square.saturating_add(len16.saturating_mul(len16));
    }

    /// Pack the runs into the schema's form (§3.5).
    ///
    /// `TextureRun::section` carries the **provisional** section index — the
    /// section's position in `ContainerParse::sections`, which is the same
    /// provisional index the analysis stage assigns — and `finalize()`
    /// rewrites it to the post-sort one (§3.9).
    pub(crate) fn finish(self) -> Vec<TextureRun> {
        self.runs
            .into_iter()
            .map(|run| {
                TextureRun::from_spans(
                    run.section,
                    run.start_va,
                    &run.instr_count,
                    &run.len_sum,
                    &run.len_sq_sum,
                )
            })
            .collect()
    }
}
