//! Phase 2 — provenance-tagged prologue scanning (design §4.4.3).
//!
//! Everything here is **render-only coverage**. Its results carry
//! `Discovery::PrologueScan` and `fingerprint_member = false`, so they reach
//! the picture (at 45% alpha, §7.2.4/§7.3.6) and never the fingerprint — which
//! is what lets the patterns below be improved in a later version without
//! moving a single identity (§4.4.1's Key Decision 5).
//!
//! Two structural facts make that guarantee mechanical rather than
//! aspirational, and both are worth stating because they are easy to break:
//!
//! * this module runs **after** phase 1 has drained its worklist, so every
//!   byte phase 1 wanted is already claimed and closed to it (§4.4.2's
//!   first-claim ownership);
//! * `--no-prologue-scan` is the only flag that reaches discovery at all, and
//!   it is checked by the *caller* — this module is never invoked with a
//!   parameter that changes what it finds.
//!
//! # The patterns
//!
//! §4.4.3 names them: `push rbp; mov rbp,rsp`, `endbr64` followed by frame
//! setup, the PE `mov edi,edi; push ebp` hot-patch prologue, and 16-byte
//! aligned `sub rsp, imm` forms. They are matched as *bytes* rather than by
//! decoding at every offset, because a scan of every unclaimed byte is a
//! linear-sweep decode by another name (§4.4.1 rejects that) and because the
//! byte forms are exactly what the design enumerates. A hit is only a
//! candidate: the descent that follows decodes it properly, and an address
//! whose bytes do not decode claims nothing.

use std::collections::BTreeMap;

use crate::disasm::Bitness;
use crate::features::Discovery;

use super::descent::Descent;

/// The prologue byte patterns, longest first so a more specific form wins.
///
/// Each entry is (bytes, "must be 16-byte aligned"). Alignment is required
/// only for the weakest pattern — a bare `sub rsp, imm` is three bytes of
/// arithmetic that appears mid-function constantly, and §4.4.3 asks for the
/// aligned form specifically.
struct Pattern {
    bytes: &'static [u8],
    aligned: bool,
}

/// 64-bit prologues.
const PATTERNS_64: &[Pattern] = &[
    // endbr64; push rbp
    Pattern {
        bytes: &[0xf3, 0x0f, 0x1e, 0xfa, 0x55],
        aligned: false,
    },
    // endbr64; sub rsp, imm8
    Pattern {
        bytes: &[0xf3, 0x0f, 0x1e, 0xfa, 0x48, 0x83, 0xec],
        aligned: false,
    },
    // endbr64; sub rsp, imm32
    Pattern {
        bytes: &[0xf3, 0x0f, 0x1e, 0xfa, 0x48, 0x81, 0xec],
        aligned: false,
    },
    // endbr64; mov rbp, rsp (a leaf that keeps a frame pointer)
    Pattern {
        bytes: &[0xf3, 0x0f, 0x1e, 0xfa, 0x48, 0x89, 0xe5],
        aligned: false,
    },
    // endbr64; push rbx / push r12..r15 — the callee-saved openers
    Pattern {
        bytes: &[0xf3, 0x0f, 0x1e, 0xfa, 0x53],
        aligned: false,
    },
    Pattern {
        bytes: &[0xf3, 0x0f, 0x1e, 0xfa, 0x41, 0x54],
        aligned: false,
    },
    Pattern {
        bytes: &[0xf3, 0x0f, 0x1e, 0xfa, 0x41, 0x55],
        aligned: false,
    },
    Pattern {
        bytes: &[0xf3, 0x0f, 0x1e, 0xfa, 0x41, 0x56],
        aligned: false,
    },
    Pattern {
        bytes: &[0xf3, 0x0f, 0x1e, 0xfa, 0x41, 0x57],
        aligned: false,
    },
    // push rbp; mov rbp, rsp
    Pattern {
        bytes: &[0x55, 0x48, 0x89, 0xe5],
        aligned: false,
    },
    // sub rsp, imm8 / imm32, at a function-aligned address
    Pattern {
        bytes: &[0x48, 0x83, 0xec],
        aligned: true,
    },
    Pattern {
        bytes: &[0x48, 0x81, 0xec],
        aligned: true,
    },
];

/// 32-bit prologues.
const PATTERNS_32: &[Pattern] = &[
    // mov edi, edi; push ebp; mov ebp, esp — the PE hot-patch prologue
    Pattern {
        bytes: &[0x8b, 0xff, 0x55, 0x8b, 0xec],
        aligned: false,
    },
    // push ebp; mov ebp, esp, in both encodings
    Pattern {
        bytes: &[0x55, 0x89, 0xe5],
        aligned: false,
    },
    Pattern {
        bytes: &[0x55, 0x8b, 0xec],
        aligned: false,
    },
    // sub esp, imm8 / imm32, at a function-aligned address
    Pattern {
        bytes: &[0x83, 0xec],
        aligned: true,
    },
    Pattern {
        bytes: &[0x81, 0xec],
        aligned: true,
    },
];

/// Function alignment the weak patterns require.
const FUNCTION_ALIGNMENT: u64 = 16;

/// Scan every unclaimed executable byte and descend from each prologue hit
/// (§4.4.3).
///
/// Regions are visited in VA order and each hit is descended immediately, so a
/// prologue inside a body the previous hit claimed is skipped — the scan
/// re-reads the claim set as it advances rather than collecting candidates
/// first. That is what keeps phase 2 from splitting one function into two when
/// its body happens to contain a `push rbp` sequence.
pub(crate) fn scan(descent: &mut Descent<'_, '_>, bitness: Bitness) {
    let patterns = match bitness {
        Bitness::Bits64 => PATTERNS_64,
        Bitness::Bits32 => PATTERNS_32,
    };
    // Collected first because the descent needs `&mut Descent` while the
    // region slices borrow the image immutably through it. The list is a
    // handful of pointers, not a copy of the image.
    let regions: Vec<(u64, &[u8])> = descent
        .regions()
        .iter()
        .filter(|region| region.executable)
        .map(|region| (region.va, region.bytes))
        .collect();

    // A one-byte pre-filter, so the common case costs one array lookup rather
    // than a dozen slice comparisons: at 50 MiB of code the difference is the
    // whole cost of the pass.
    let mut starts = [false; 256];
    for pattern in patterns {
        if let Some(first) = pattern.bytes.first() {
            starts[usize::from(*first)] = true;
        }
    }

    let mut worklist: BTreeMap<u64, Discovery> = BTreeMap::new();
    for (region_va, bytes) in regions {
        let mut offset = 0usize;
        while offset < bytes.len() {
            if !starts[usize::from(bytes[offset])] {
                offset += 1;
                continue;
            }
            let va = region_va.saturating_add(offset as u64);
            // Claimed bytes are skipped whole: a claim set interval is
            // maximal, so its end is the next byte worth looking at.
            if let Some(end) = descent.claims().claim_end(va) {
                offset = usize::try_from(end.saturating_sub(region_va)).unwrap_or(bytes.len());
                continue;
            }
            let matched = patterns.iter().any(|pattern| {
                if pattern.aligned && va % FUNCTION_ALIGNMENT != 0 {
                    return false;
                }
                bytes
                    .get(offset..offset.saturating_add(pattern.bytes.len()))
                    .is_some_and(|window| window == pattern.bytes)
            });
            if !matched {
                offset += 1;
                continue;
            }
            worklist.clear();
            worklist.insert(va, Discovery::PrologueScan);
            descent.run(&mut worklist, false);
            if descent.budget_exhausted() {
                // §4.4.2: "exceeding either sets `BudgetExhausted` and
                // `decode_budget_hit`". A refusal sets it by itself, but this
                // return abandons the rest of the image *before* asking for
                // anything, so the flag has to be set here — the last descent
                // may have consumed the final slot without being refused, and
                // then 11.7 million unexamined candidates went unreported
                // (measured: exactly `MAX_FUNCTIONS` records with
                // `decode_budget_hit: false`).
                descent.note_budget_hit();
                return;
            }
            // Advance past whatever the descent claimed here, or by one byte
            // if it claimed nothing (undecodable bytes at the candidate).
            let next = descent
                .claims()
                .claim_end(va)
                .unwrap_or_else(|| va.saturating_add(1));
            offset = usize::try_from(next.saturating_sub(region_va)).unwrap_or(bytes.len());
        }
    }
}
