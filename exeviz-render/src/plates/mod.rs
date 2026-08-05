//! The plate registry (design §7.1).
//!
//! > **The registry is a static, ordered list, its order is declared here, and
//! > its *form* is normative** — because the form is what decides whether
//! > twelve branches can merge.
//!
//! # The form, and why it has four blocks
//!
//! PR 10's registry was `static REGISTERED: [PlateRef; 1]`, and that array
//! **length** is a single shared token every plate branch must change, so
//! every pair of branches conflicted by construction whatever the line order.
//! The shipped form removes the token and groups the four insertion points:
//!
//! ```text
//! pub mod tapestry;   pub mod specimen;   /* … in declared order, one line each */
//! pub use tapestry::Tapestry;   pub use specimen::Specimen;   /* … same order */
//! static TAPESTRY: Tapestry = Tapestry;   static SPECIMEN: Specimen = Specimen;
//! static REGISTERED: &[PlateRef] = &[&TAPESTRY, &SPECIMEN, /* … */];
//! ```
//!
//! A plate PR touches exactly four lines, each at the same relative position in
//! its own block, and `&[…]` carries no length to collide over. Twelve plates
//! were prototyped in twelve worktrees branched from one commit, every one of
//! them touching this file, so this is where they all collide.
//!
//! # The declared order
//!
//! Fixed in §7.1 rather than by arrival, so every branch knows which line it
//! owns and two branches conflict only when their lines are adjacent — and the
//! resolution is always "both lines, in the declared order" rather than a
//! judgment call:
//!
//! ```text
//! tapestry, specimen, interference, sediment, orrery, loom,
//! cartography, manuscript, marbling, score, girih, murmuration, astrograph
//! ```
//!
//! `astrograph` is **appended rather than inserted**, and §7.1 gives the reason
//! rather than leaving it to habit: the declared order is what a user sees and
//! what `--plate all` iterates, the twelve ahead of it were fixed before twelve
//! worktrees merged against them, and a thirteenth plate that inserted itself
//! into the middle would move a line every one of those branches owns for no
//! reading benefit. The `mod` and `use` blocks are alphabetical and it lands
//! first in both, which is the same rule read in each block's own convention.
//!
//! Merge order (PR plan) is deliberately *different*, because it is optimised
//! for shared machinery landing early rather than for reading. A plate PR
//! inserts its line at its declared position, not at the end.
//!
//! # The default is the head, and the head is `tapestry`
//!
//! Not seniority — totality. The tapestry's file-offset addressing is defined
//! for every input, including raw-salvage bags of bytes and ISAs with no Tier 2
//! support, and a default that can fail on a legitimate input is not a default.
//!
//! Nothing else in the crate holds a plate list: `exeviz plates`, `--plate all`,
//! the golden sweep and the default plate all read this one slice.

pub mod astrograph;
pub mod cartography;
pub mod girih;
pub mod interference;
pub mod loom;
pub mod manuscript;
pub mod marbling;
pub mod murmuration;
pub mod orrery;
pub mod score;
pub mod sediment;
pub mod specimen;
pub mod tapestry;

pub use astrograph::Astrograph;
pub use cartography::Cartography;
pub use girih::Girih;
pub use interference::Interference;
pub use loom::Loom;
pub use manuscript::Manuscript;
pub use marbling::Marbling;
pub use murmuration::Murmuration;
pub use orrery::Orrery;
pub use score::ScorePlate;
pub use sediment::Sediment;
pub use specimen::Specimen;
pub use tapestry::Tapestry;

use crate::plate::{Plate, Tier};

/// A registered plate. `Sync` because the registry is a `static`.
pub type PlateRef = &'static (dyn Plate + Sync);

/// §7.1's **declared order**: the thirteen plate ids, in the order this document
/// fixes and `exeviz plates` prints, whether or not they are registered yet.
///
/// Public because two things outside this module need the *planned* thirteen
/// rather than the *registered* few, and a second copy of the list would be a
/// second place to forget a plate:
///
/// * `the_order_is_the_declared_one` checks the registry against it;
/// * §11.3's fast-set budget is `13 × fixtures ≤ 52`, and a budget computed
///   from the registered count instead would only bind at the last plate —
///   after every Phase-B PR has merged, which is exactly when
///   "a plate that cannot make its fast-set renders fit is a plate whose
///   `cost()` is wrong" is most expensive to act on.
///
/// The registry is a *subsequence* of this list, not a prefix: merge order
/// deliberately differs from declared order (PR 14 lands `girih`, declared
/// eleventh, as the registry's second entry).
pub const DECLARED_ORDER: [&str; 13] = [
    "tapestry",
    "specimen",
    "interference",
    "sediment",
    "orrery",
    "loom",
    "cartography",
    "manuscript",
    "marbling",
    "score",
    "girih",
    "murmuration",
    "astrograph",
];

static TAPESTRY: Tapestry = Tapestry;
static SPECIMEN: Specimen = Specimen;
static INTERFERENCE: Interference = Interference;
static SEDIMENT: Sediment = Sediment;
static ORRERY: Orrery = Orrery;
static LOOM: Loom = Loom;
static CARTOGRAPHY: Cartography = Cartography;
static MANUSCRIPT: Manuscript = Manuscript;
static MARBLING: Marbling = Marbling;
static SCORE: ScorePlate = ScorePlate;
static GIRIH: Girih = Girih;
static MURMURATION: Murmuration = Murmuration;
static ASTROGRAPH: Astrograph = Astrograph;

/// Every registered plate, in §7.1's declared order.
///
/// A slice rather than an array: `&[…]` carries no length token for two plate
/// branches to conflict over (module docs).
static REGISTERED: &[PlateRef] = &[
    &TAPESTRY,
    &SPECIMEN,
    &INTERFERENCE,
    &SEDIMENT,
    &ORRERY,
    &LOOM,
    &CARTOGRAPHY,
    &MANUSCRIPT,
    &MARBLING,
    &SCORE,
    &GIRIH,
    &MURMURATION,
    &ASTROGRAPH,
];

/// The static, ordered plate list (§7.1) — what `exeviz plates` prints.
#[must_use]
pub fn all() -> &'static [PlateRef] {
    REGISTERED
}

/// The plate `--plate` names, or `None` for an unknown id (§8.3 row 2).
#[must_use]
pub fn find(id: &str) -> Option<PlateRef> {
    REGISTERED.iter().copied().find(|plate| plate.id() == id)
}

/// §8.2's default plate: the head of the registry.
///
/// # Panics
/// Never in a shipping build: the registry is a compile-time constant with at
/// least one entry, and `registry_is_never_empty_and_the_default_is_its_head`
/// holds that.
#[must_use]
pub fn default() -> PlateRef {
    *REGISTERED
        .first()
        .expect("the registry is never empty (§7.1)")
}

/// Every registered plate's id, for a usage message that lists what is
/// actually available.
#[must_use]
pub fn ids() -> Vec<&'static str> {
    REGISTERED.iter().map(|plate| plate.id()).collect()
}

/// Every registered plate whose [`Tier`] this input satisfies, in registry
/// order — what `--plate all` renders (§8.2).
///
/// `has_code` is "the code tier is non-empty", which is the only question
/// [`Tier`] asks.
#[must_use]
pub fn renderable(has_code: bool) -> Vec<PlateRef> {
    REGISTERED
        .iter()
        .copied()
        .filter(|plate| has_code || plate.requires() == Tier::Bytes)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_registry_is_ordered_and_addressable_by_id() {
        assert!(!all().is_empty());
        for plate in all() {
            assert_eq!(find(plate.id()).map(Plate::id), Some(plate.id()));
        }
        assert!(find("nonesuch").is_none());
        assert!(find("").is_none());
    }

    #[test]
    fn ids_are_unique_and_non_empty() {
        // An id is a `--plate` value, a PNG `tEXt` value and half of every
        // layer-seed context (§6.1); two plates sharing one would share their
        // randomness.
        let ids = ids();
        let unique: std::collections::BTreeSet<&str> = ids.iter().copied().collect();
        assert_eq!(unique.len(), ids.len(), "duplicate plate id: {ids:?}");
        assert!(ids.iter().all(|id| !id.is_empty()));
    }

    /// The registry is a **subsequence** of [`DECLARED_ORDER`] — every
    /// registered plate appears, in declared order, whatever order they merged
    /// in.
    ///
    /// A subsequence and deliberately **not** a prefix, which an earlier
    /// description of this test got wrong: merge order differs from declared
    /// order on purpose (PR 14 lands `girih`, declared eleventh, as the
    /// registry's second entry), so a prefix check would reject the very first
    /// Phase-B PR. What it does catch is the mistake a plate author actually
    /// makes — appending their line instead of inserting it at the position
    /// §7.1 declares — because that puts the ids out of declared order.
    #[test]
    fn the_order_is_the_declared_one() {
        let registered = ids();
        let mut expected = DECLARED_ORDER
            .iter()
            .filter(|id| registered.contains(id))
            .copied();
        for id in &registered {
            assert_eq!(
                Some(*id),
                expected.next(),
                "registry order is not §7.1's declared order: {registered:?}"
            );
        }
        for id in &registered {
            assert!(
                DECLARED_ORDER.contains(id),
                "{id} is not a declared plate id"
            );
        }
    }

    /// The declared list is the thirteen of §7.1, and it is the *only* copy.
    ///
    /// The count is asserted rather than derived because it is a claim about the
    /// *document*: §7.1 fixes thirteen ids and §7.17 tabulates thirteen rows, so a
    /// fourteenth arriving here without either of those moving is a plate the
    /// design has not admitted. `astrograph` is the thirteenth and it is
    /// **appended**, which the tail assertion below is about: the head is the
    /// default and the tail is the newest, and neither is alphabetical.
    #[test]
    fn the_declared_order_is_the_designs_thirteen() {
        assert_eq!(DECLARED_ORDER.len(), 13);
        assert_eq!(DECLARED_ORDER[0], "tapestry", "the head is the default");
        assert_eq!(
            DECLARED_ORDER[12], "astrograph",
            "§7.1 appends the thirteenth plate rather than inserting it"
        );
        let unique: std::collections::BTreeSet<&str> = DECLARED_ORDER.iter().copied().collect();
        assert_eq!(unique.len(), 13, "duplicate id in the declared order");
        assert!(DECLARED_ORDER.iter().all(|id| !id.is_empty()));
    }

    #[test]
    fn registry_is_never_empty_and_the_default_is_its_head() {
        assert!(!all().is_empty(), "`default()` would panic");
        assert_eq!(default().id(), all()[0].id());
        // §7.1: the head is the tapestry, because its addressing is total.
        assert_eq!(default().id(), "tapestry");
        assert_eq!(default().requires(), Tier::Bytes, "a default may not fail");
    }

    #[test]
    fn every_registered_plate_describes_itself() {
        for plate in all() {
            assert!(
                plate.version() >= 1,
                "{}: PLATE_VERSION starts at 1",
                plate.id()
            );
            assert!(!plate.description().is_empty(), "{}", plate.id());
            assert!(
                !plate.description().contains('\t'),
                "{}: `exeviz plates` is tab-separated (§8.2)",
                plate.id()
            );
            // The three §7.1 self-descriptions are total functions, and the
            // CLI prints all three, so exercising them here means a plate
            // cannot land with one that panics or is unspellable.
            assert!(!plate.requires().name().is_empty(), "{}", plate.id());
            assert!(!plate.furniture_mode().name().is_empty(), "{}", plate.id());
            assert!(!plate.cost().name().is_empty(), "{}", plate.id());
        }
    }

    #[test]
    fn tier_gating_selects_what_plate_all_would_render() {
        // With a code tier, everything; without one, the byte-tier plates —
        // which is also exactly §4.10's raw-salvage set.
        let with_code = renderable(true);
        let without = renderable(false);
        assert_eq!(with_code.len(), all().len());
        assert!(without.len() <= with_code.len());
        assert!(without.iter().all(|plate| plate.requires() == Tier::Bytes));
        // Order is preserved: §8.2 renders in registry order.
        let order: Vec<&str> = without.iter().map(|plate| plate.id()).collect();
        let expected: Vec<&str> = all()
            .iter()
            .filter(|plate| plate.requires() == Tier::Bytes)
            .map(|plate| plate.id())
            .collect();
        assert_eq!(order, expected);
    }

    /// Every `FurnitureMode` and `CostClass` a registered plate claims must be
    /// one this crate can spell — a compile-time truth, asserted so that the
    /// unused-variant warning cannot be silenced by deleting a variant the
    /// design requires.
    #[test]
    fn the_enums_the_registry_uses_are_the_designs() {
        use crate::plate::{CostClass, FurnitureMode};

        let modes = [
            FurnitureMode::Band,
            FurnitureMode::Integral,
            FurnitureMode::None,
        ];
        let costs = [CostClass::Fast, CostClass::Medium, CostClass::Slow];
        for plate in all() {
            assert!(modes.contains(&plate.furniture_mode()));
            assert!(costs.contains(&plate.cost()));
        }
    }
}
