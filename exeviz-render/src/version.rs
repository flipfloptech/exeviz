//! `FOUNDATION_VERSION` — the render side's shared-code version (design §2.5,
//! initial value §14.3).
//!
//! Twelve plates make the alternative untenable. Before this constant existed,
//! a one-glyph change to the stroke font would have required twelve
//! `PLATE_VERSION` bumps in one commit, eleven of them lying about what
//! changed. With it, a shared change bumps one number, licenses the
//! regeneration of *every* pixel golden (§11.9) and touches no plate's own
//! version; a plate change bumps that plate and regenerates only its goldens.
//! Both numbers are stamped into every PNG (§7.4.4), so an artifact records
//! which foundation drew it.
//!
//! # What is covered
//!
//! Everything in `exeviz-render` **outside** `plates/` (§7.2.6): the trait and
//! `RenderOpts`, the seeding helpers, `palette/`, `font/`, `address.rs`,
//! `png.rs`, `canvas.rs`, and the two modules this constant arrived with —
//! [`field`](crate::field) and [`tone`](crate::tone).
//!
//! **Covered is not the same as *watched*.** [`field`](crate::field),
//! [`tone`](crate::tone) and [`font::nib`](crate::font::nib) have **no
//! consumer in the tree** until PR 15; their unit vectors are their entire
//! coverage, and a bump of this constant before then regenerates 132 goldens
//! that cannot detect a change in any of them. Every other module in the list
//! is exercised by the tapestry's own goldens on every run. A foundation
//! author changing one of the three unwatched modules should expect the golden
//! set to stay green and should not read that as evidence.
//!
//! # What is *not* covered, and why that is not a loophole
//!
//! A foundation change that provably cannot move a pixel in any plate is not a
//! `FOUNDATION_VERSION` event, and "provably" means the golden set says so
//! (PR plan, Phase A, item 3). That is not an invitation to argue: §11.3 hashes
//! the *decoded* RGBA8 buffer separately from the provenance chunks, so
//! "no plate moved" is a mechanical result — the pixel goldens are untouched
//! and the provenance goldens are not — rather than a claim in a commit
//! message. The named case is PR 24 extending `RenderOpts` with the score's
//! two fields.

/// The shared render-side version stamped into `exeviz:foundation_version`
/// (§2.5, §7.4.4, §14.3).
///
/// | value | what moved |
/// |---|---|
/// | 1 | the constant itself, plus the shared numerics it arrived with: `field/`, `tone/`, the `Plate` trait's three self-descriptions, the registry form, the broad-nib sweep, and the `exeviz:caps` key replacing the two mandala-specific ones (PR 11) |
/// | 2 | the stroke font draws its **closed** contours closed: 83 full-turn arcs over the 191-glyph repertoire — every bowl, dot and diaeresis — were stroked as open polylines and capped twice where they met their own start (PR 14b). `ring_path` moved from girih into [`canvas`](crate::canvas) with it, unchanged, so both plates and the font stroke a ring the same way |
pub const FOUNDATION_VERSION: u32 = 2;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_foundation_version_is_the_one_the_design_fixes() {
        // §14.3, as PR 14b left it. A bump here regenerates every pixel golden
        // (§11.9's table — all 41 rows in the two-plate tree, 132 at twelve
        // plates), so it is a deliberate act with a wall-clock price, and the
        // number is pinned rather than merely declared.
        assert_eq!(FOUNDATION_VERSION, 2);
    }
}
