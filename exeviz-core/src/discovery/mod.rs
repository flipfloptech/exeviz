//! Two-phase function discovery (design §4.4, Key Decision 5).
//!
//! Recursive descent over a *canonical seed set* defines identity; a
//! provenance-tagged prologue scan adds coverage that identity never sees.
//! That split is the whole design of this module, and everything else here
//! serves it.
//!
//! | | phase 1 (§4.4.2) | phase 2 (§4.4.3) |
//! |---|---|---|
//! | seeds | entry, exports, symbols, PLT/IAT stubs, `.pdata`, `.eh_frame` FDEs, init/fini arrays, TLS callbacks | prologue byte patterns over unclaimed bytes |
//! | `fingerprint_member` | `true` | `false` |
//! | affected by CLI flags | **never** | `--no-prologue-scan` disables it |
//! | version constant | `NORMALIZATION_VERSION` (§5.5) | `ANALYSIS_VERSION` |
//! | rendered | full alpha | 45% alpha (§7.2.4, §7.3.6) |
//!
//! # Why phase 1 must be flag-independent, and how this module keeps it
//!
//! §5 keys the fingerprint to the multiset of canonical functions, so if a
//! flag could add or remove one, the same binary would have two identities and
//! §11.6's property test would be unsatisfiable. Three structural properties
//! keep that from happening, rather than a promise not to:
//!
//! 1. [`Options`] reaches exactly one place — the `if` that runs phase 2. It
//!    is not passed to the seed, descent or texture modules, so no code that
//!    decides *which* functions exist can read it.
//! 2. Phase 1 runs to completion before phase 2 starts, and first-claim byte
//!    ownership (§4.4.2) means phase 2 can only ever claim bytes phase 1 did
//!    not want. Phase 2 cannot take a byte, an address, or a budget slot away
//!    from phase 1.
//! 3. Every container is single-threaded here and every collection is ordered:
//!    `BTreeMap`/`BTreeSet` worklists, `Vec`s walked in table order. There is
//!    no rayon in this module and no `HashMap` in the crate (§10 mechanism 3).
//!
//! Two tests assert the result rather than the mechanism:
//! `phase_1_does_not_depend_on_the_prologue_scan_flag` in `tests.rs`, on
//! hand-built images, and `the_prologue_scan_flag_moves_no_canonical_function`
//! in `tests/analysis_pipeline.rs`, on every fixture through the public
//! pipeline.
//!
//! # Bounded work, not just bounded output (§9.6)
//!
//! Every loop in this module is charged to a budget: decoded instructions
//! (1,048,576) and functions (65,536) from §4.4.2, plus a cap per seed source,
//! a cap on the bytes any pass may scan (`image::EXEC_BYTES_BUDGET`), and a
//! cap on the total texture spans. A cap on output alone is not a bound — PR 2
//! learned that seven times over — so the counters here charge for work that
//! produces nothing: a decode whose bytes are already claimed, a seed address
//! that is not executable, a `.eh_frame` entry that is a CIE.
//!
//! # What this module hands to later PRs
//!
//! * **[`crate::cfg`] (CFG metrics, §4.5)** gets [`Discovered::functions`] —
//!   entry VAs and the *exact* claimed intervals to re-walk
//!   ([`DiscoveredFunction::claimed_ranges`], which is the pre-cap list, since
//!   §4.4.5's merge would otherwise hand it bytes this function does not own)
//!   — plus [`crate::disasm`] to walk them with,
//!   [`DiscoveredFunction::table_targets`] for the intra-function edges an
//!   indirect jump does not name, and [`Discovered::thunks`] to resolve a call
//!   through a stub to an import.
//! * **[`crate::classify`] (§4.6)** gets the claimed ranges (precedence 4) and
//!   [`Discovered::thunk_extents`] (precedence 3). It fills `basic_blocks`, `cfg_edges`,
//!   `cyclomatic`, `loop_depth_max`, `branch_count`, `opclass_mix_b64`,
//!   `len_hist`, `call_edges` and `opclass_totals`.
//! * **[`crate::identity`] (fingerprint and sketch, §5)** gets the
//!   `fingerprint_member` flag — which is the whole canonical set, and so the
//!   whole fingerprint — the claimed ranges it normalizes, the thunk table its
//!   `lib!symbol` tokens resolve through, and the provenance block.

mod descent;
mod ehframe;
// §4.8's VA→file view. `pub(crate)` because the CFG stage (§4.5) reads the
// image through the same translation discovery does — one rule, not two.
pub(crate) mod image;
mod prologue;
mod ranges;
mod seeds;
mod texture;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use crate::container::ContainerParse;
use crate::disasm::Bitness;
use crate::features::{DiscoveryProvenance, SeedKind, TextureRun, Thunk, Warning, WarningCode};

pub use descent::DiscoveredFunction;

/// Discovery's only option (§8.2).
///
/// One field, and it governs phase 2 alone. `--raw-salvage` (§4.10) does not
/// appear because it selects a pipeline that never calls this module at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// Run phase 2 (§4.4.3). `false` under `--no-prologue-scan`, which changes
    /// the picture and never the fingerprint.
    pub prologue_scan: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            prologue_scan: true,
        }
    }
}

/// Everything discovery produces.
///
/// Indices in here are **provisional** (§3.9): `Thunk::import` and
/// `TextureRun::section` are positions in `ContainerParse::imports` and
/// `ContainerParse::sections`, which the analysis stage assigns as provisional
/// indices and `finalize()` rewrites after sorting. Nothing here is sorted:
/// producing values and letting `finalize()` order them is the rule (§3.9).
#[derive(Debug)]
pub struct Discovered {
    /// Functions, in discovery order.
    pub functions: Vec<DiscoveredFunction>,
    /// Import thunks (§3.5), with provisional import indices.
    pub thunks: Vec<Thunk>,
    /// `(address, length)` of every thunk's stub bytes, parallel to
    /// [`Discovered::thunks`] — §4.6 precedence 3's input.
    ///
    /// §3.5's `Thunk` records the address alone, because that is what a caller
    /// calls; the classifier needs the extent, and the stub scan is where it
    /// is known (§4.4.2 seed 4 decodes the jump to resolve the slot). Kept
    /// beside the schema list rather than inside it so the sidecar shape does
    /// not move for an internal need.
    pub thunk_extents: Vec<(u64, u64)>,
    /// One run per executable section, with provisional section indices.
    pub texture: Vec<TextureRun>,
    /// §3.2's provenance block. Complete: §5 fills the three fields around
    /// it (`kind`, `fingerprint`, `sketch`) and leaves this one alone.
    pub provenance: DiscoveryProvenance,
    /// Warnings this stage produced (§3.7): `DecodeErrors`,
    /// `FunctionRangeCapReached`, `BudgetExhausted`.
    pub warnings: Vec<Warning>,
}

impl Discovered {
    /// The empty result: an unsupported ISA (§9.2), no executable bytes, or
    /// `--raw-salvage` (§4.10).
    ///
    /// `prologue_scan_enabled` records the option as it was, even though no
    /// scan ran: §3.2's provenance is a record of the run, and a reader
    /// comparing two sidecars should see that the flag was set.
    #[must_use]
    pub fn none(options: Options) -> Self {
        Discovered {
            functions: Vec::new(),
            thunks: Vec::new(),
            thunk_extents: Vec::new(),
            texture: Vec::new(),
            provenance: DiscoveryProvenance {
                prologue_scan_enabled: options.prologue_scan,
                ..DiscoveryProvenance::none()
            },
            warnings: Vec::new(),
        }
    }
}

/// Run both phases of discovery over a parsed container (§4.4).
///
/// `data` is the whole input file; the address-space view is built from the
/// container's own tables (§4.8), so nothing here reads a file offset directly.
///
/// Returns an empty result — not an error — when Tier 2 does not apply: an
/// unsupported ISA (§9.2), or an image with no executable, file-backed bytes.
/// §9.1's "degrade, warn, continue" has no exception here, and there is
/// nothing to warn about that the container stage has not said already.
#[must_use]
pub fn run(parse: &ContainerParse, data: &[u8], options: Options) -> Discovered {
    let Some(bitness) = Bitness::for_arch(&parse.arch) else {
        return Discovered::none(options);
    };
    let view = image::ImageView::build(parse, data);
    if !view.regions().iter().any(|region| region.executable) {
        return Discovered::none(options);
    }

    // --- phase 1: canonical discovery (§4.4.2) ------------------------------
    // Note what is *not* threaded into this: `options`. Phase 1 cannot see a
    // flag, which is the guarantee §5 rests on.
    let mut found = seeds::gather(parse, &view, bitness);
    let mut worklist = core::mem::take(&mut found.worklist);
    let texture = texture::Texture::new(parse);
    let texture_budget_hit = texture.budget_hit;
    let mut engine = descent::Descent::new(&view, bitness, &found.entries, texture);
    engine.run(&mut worklist, true);

    let canonical_function_count = u32::try_from(engine.functions.len()).unwrap_or(u32::MAX);
    let canonical_code_bytes = engine
        .functions
        .iter()
        .map(|function| function.claimed_len)
        .fold(0u64, u64::saturating_add);

    // --- phase 2: prologue scanning (§4.4.3) --------------------------------
    if options.prologue_scan {
        prologue::scan(&mut engine, bitness);
    }

    // --- results ------------------------------------------------------------
    let phase2_function_count = u32::try_from(
        engine
            .functions
            .len()
            .saturating_sub(canonical_function_count as usize),
    )
    .unwrap_or(u32::MAX);

    let mut warnings = Vec::new();
    if engine.decode_errors > 0 {
        warnings.push(Warning::new(
            WarningCode::DecodeErrors,
            format!(
                "{} block(s) ended on undecodable bytes (§9.4)",
                engine.decode_errors
            ),
        ));
    }
    if engine.range_cap_hit {
        warnings.push(Warning::new(
            WarningCode::FunctionRangeCapReached,
            format!(
                "one or more functions exceeded {} ranges; the narrowest gaps were merged (§4.4.5)",
                crate::features::limits::MAX_FUNCTION_RANGES
            ),
        ));
    }
    if engine.budget.hit {
        warnings.push(Warning::new(
            WarningCode::BudgetExhausted,
            format!(
                "discovery stopped at {} decoded instructions or {} functions (§4.4.2); \
                 the partial set stands",
                crate::features::limits::MAX_DECODED_INSTRUCTIONS,
                crate::features::limits::MAX_FUNCTIONS
            ),
        ));
    }
    if view.budget_hit {
        warnings.push(Warning::new(
            WarningCode::BudgetExhausted,
            "executable byte budget reached; the tail of the section list was not scanned"
                .to_owned(),
        ));
    }
    if texture_budget_hit {
        warnings.push(Warning::new(
            WarningCode::BudgetExhausted,
            "code-texture span budget reached; the tail of the executable section list carries \
             no texture run (§3.5)"
                .to_owned(),
        ));
    }
    if found.budget_hit {
        warnings.push(Warning::new(
            WarningCode::BudgetExhausted,
            "a discovery seed table was truncated at its cap (§4.4.2)".to_owned(),
        ));
    }

    let seeds_used: Vec<SeedKind> = found.sources.iter().copied().collect();
    let thunks: Vec<Thunk> = found
        .thunks
        .iter()
        .map(|hit| Thunk {
            va: hit.va,
            import: hit.import,
            kind: hit.kind,
        })
        .collect();
    let thunk_extents = found.thunks.iter().map(|hit| (hit.va, hit.len)).collect();

    let mut functions = core::mem::take(&mut engine.functions);
    name_functions(&mut functions, &found.names);

    Discovered {
        functions,
        thunks,
        thunk_extents,
        texture: engine.texture.finish(),
        provenance: DiscoveryProvenance {
            canonical_function_count,
            canonical_code_bytes,
            phase2_function_count,
            seeds_used,
            prologue_scan_enabled: options.prologue_scan,
            decode_budget_hit: engine.budget.hit,
        },
        warnings,
    }
}

/// Attach symbol names to the functions whose entry VA they name (§3.5).
///
/// Only an exact entry-address match: a name for an address *inside* a
/// function is an alias for a block, not a name for the function, and
/// pretending otherwise would put a label on the wrong arc in ring 4.
/// `finalize()` applies the §3.3 length cap; producers hand over what the file
/// said (§3.9 step 0).
fn name_functions(functions: &mut [DiscoveredFunction], names: &BTreeMap<u64, (u8, String)>) {
    for function in functions {
        if let Some((_, name)) = names.get(&function.entry_va) {
            function.name = Some(name.clone());
        }
    }
}
