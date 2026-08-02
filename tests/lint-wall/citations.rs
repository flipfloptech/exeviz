//! Fixture for the lint wall's stale-citation check (docs/DESIGN.md §11.8.1
//! rule 1: "a quoted figure that no longer exists in the tree is a stale
//! citation").
//!
//! Half of the citations below name a test that exists in this tree and half
//! name one that does not, and `scripts/lint-wall.sh` asserts **exactly** which
//! half it flags. A checker that flagged everything would pass a
//! stale-only fixture, so the live half is the load-bearing one — it is what
//! says the wall is not over-broad, the same job `allowed.rs` does for clippy.
//!
//! Two properties make the file safe to keep deliberately wrong:
//!
//!   * it is **excluded from the tree-wide scan** (a fixture whose whole point
//!     is a stale citation cannot also be held to the rule), and
//!   * nothing in it is **harvested into the known set**, so a name that is
//!     stale everywhere else cannot be made to look live by appearing here.
//!
//! It is never compiled as part of the workspace and never linked; it is read
//! as text. It is still valid Rust, and `cargo fmt` never sees `tests/`, so
//! CI runs `rustfmt --check` over it beside the other two fixtures.

#![allow(dead_code)]

// ---------------------------------------------------------------------------
// Live citations. None of these may be flagged.
// ---------------------------------------------------------------------------

/// A plain citation of a test that exists:
/// `the_ink_freeze_catches_what_the_flatness_pair_sleeps_through`.
///
/// A rustdoc intra-doc link of one that exists:
/// [`the_tiling_covers_its_disc_up_to_its_ragged_rim`].
///
/// A call-shaped one: `the_two_passes_agree_and_the_blob_is_deterministic()`.
///
/// A path-qualified one, judged on its last segment:
/// `girih::tests::the_visible_window_is_fully_tiled_at_every_symmetry_order`.
///
/// Below the shape threshold, so not judged at all even though no such thing
/// exists: `no_such_name`, `two_word_thing`.
pub const LIVE: u32 = 0;

// A trailing comment carries citations too, and this one is live:
// `registry_is_never_empty_and_the_default_is_its_head`.
pub const TRAILING: u32 = 1;

/* A block comment, likewise, and this one is live:
 * `phase_1_does_not_depend_on_the_prologue_scan_flag`. */
pub const BLOCK: u32 = 2;

// ---------------------------------------------------------------------------
// Stale citations. Every one of these must be flagged, by file, line and name.
// ---------------------------------------------------------------------------

/// The rename class, and the one this check was built for: the name existed
/// at `271ae1e` and PR 18b renamed it away —
/// `the_ink_this_plate_lays_down_is_frozen`.
///
/// The same failure spelled as an intra-doc link, which rustdoc does not catch
/// in a test target or on a private item:
/// [`the_tiling_covers_its_disc_without_gaps`].
///
/// The invented class: a doc comment naming a test nobody wrote —
/// `a_test_this_fixture_invented_and_nobody_ever_wrote`.
///
/// The truncation class: a strict prefix of a real name, which a reader's grep
/// finds and a link does not — `registry_is_never_empty`.
pub const STALE: u32 = 3;

// The code side is not prose: this string is not a citation, and because the
// fixture is not harvested it cannot make the name above look live either.
pub const NOT_A_CITATION: &str = "the_ink_this_plate_lays_down_is_frozen";
