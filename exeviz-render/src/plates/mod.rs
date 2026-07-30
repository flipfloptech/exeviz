//! The plate registry (design §7.1).
//!
//! > Plates are registered in a static, ordered list.
//!
//! The order is the contract: `exeviz plates` prints it, and §8.2's default
//! `--plate` is the first entry. §8.1 lists the mandala first and names it the
//! default, and [`default`] returns the head of this list rather than a
//! separate constant precisely so that PR 11 registering the mandala at
//! position 0 restores that default without touching the CLI — and so that
//! today's default is an honest statement about what this build can draw
//! rather than a name that resolves to nothing.
//!
//! v1 ships two plates; the tapestry is here and the mandala is PR 11.

pub mod tapestry;

pub use tapestry::Tapestry;

use crate::plate::Plate;

/// A registered plate. `Sync` because the registry is a `static`.
pub type PlateRef = &'static (dyn Plate + Sync);

static TAPESTRY: Tapestry = Tapestry;

/// Every registered plate, in order (§7.1).
static REGISTERED: [PlateRef; 1] = [&TAPESTRY];

/// The static, ordered plate list (§7.1) — what `exeviz plates` prints.
#[must_use]
pub fn all() -> &'static [PlateRef] {
    &REGISTERED
}

/// The plate `--plate` names, or `None` for an unknown id (§8.3 row 2).
#[must_use]
pub fn find(id: &str) -> Option<PlateRef> {
    REGISTERED.iter().copied().find(|plate| plate.id() == id)
}

/// §8.2's default plate: the head of the registry.
#[must_use]
pub fn default() -> PlateRef {
    REGISTERED[0]
}

/// Every registered plate's id, for a usage message that lists what is
/// actually available.
#[must_use]
pub fn ids() -> Vec<&'static str> {
    REGISTERED.iter().map(|plate| plate.id()).collect()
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

    #[test]
    fn the_default_is_the_head_of_the_list() {
        assert_eq!(default().id(), all()[0].id());
        // Today that is the tapestry, because it is the only plate this build
        // can draw. §8.2 names the mandala, and PR 11 registering it first is
        // what makes that true — with no CLI change (module docs).
        assert_eq!(default().id(), "tapestry");
    }

    #[test]
    fn every_registered_plate_carries_a_version_and_a_description() {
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
        }
    }
}
