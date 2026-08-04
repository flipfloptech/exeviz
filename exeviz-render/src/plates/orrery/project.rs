//! **This plate's sampling of** §7.8's projection: its two weights, its fold
//! order, and nothing else.
//!
//! The projection itself is no longer here. [`Axis`], [`Projection`],
//! [`sky::is_code_class`](crate::field::sky::is_code_class) and
//! [`sky::to_disc`](crate::field::sky::to_disc) moved to
//! [`field::sky`](crate::field::sky) when the astrograph (§7.16) became the
//! second plate to place a mark in this sky: §7.2.6's rule is that shared code
//! moves to the foundation, and a second *implementation* of a coordinate
//! system would put one byte at two points (§7.16.1). **The move changed no
//! arithmetic and moved no pixel** — this plate's calls supply the two numbers
//! the private code held as constants, and the pixel, provenance and flatness
//! goldens were not regenerated.
//!
//! §7.8's four stages, and where each of them lives now:
//!
//! | stage | what | where |
//! |---|---|---|
//! | 1 | the **weighted offset axis** — a byte of code is worth 1.0 of sky, a byte of table, string or padding 0.34 | [`WEIGHTS`], here → [`sky::Axis`](crate::field::sky::Axis) |
//! | 2 | the **Hilbert fold**, order 12 (4096² lattice) | [`FOLD_ORDER`], here → [`sky::Projection`](crate::field::sky::Projection) over [`field::hilbert`](crate::field::hilbert) |
//! | 3 | the **warp** — value noise displacing the square, folded at the boundary | [`super::WARP`], the plate's → `sky::Projection` over [`Curl`] |
//! | 4 | **Shirley–Chiu** concentric square→disc | [`sky::to_disc`](crate::field::sky::to_disc) |
//!
//! **What stayed is the part that is about *this plate*, and the split is the
//! load-bearing half of §7.16.1's plan.** The 0.34 is art — it decides how much
//! of the sky a relocation table earns — and §11.9 prices a shared constant at
//! 143 goldens against a plate's 11, so the *mechanism* was promoted and the
//! *numbers* are declared here. The fold order is handled the same way: a
//! parameter of the shared composer, declared as 12 by its caller. The warp's
//! ladder was already the plate's ([`super::WARP`]) and is untouched.
//!
//! Nothing here is a wrapper for its own sake: [`axis`] and [`projection`] are
//! the two places this plate's declarations meet the shared code, and the tests
//! below defend exactly that seam.

use exeviz_core::features::ClassRun;

use crate::field::noise::{Curl, Noise};
use crate::field::sky;

pub(super) use crate::field::sky::{Axis, Projection};

/// Hilbert order of the fold (§7.8 stage 2): a 4096² lattice.
///
/// Output-defining. At 2048² the disc holds ≈1.7 M pixels and the lattice
/// 16.7 M cells, so a cell is comfortably sub-pixel and the fold never reads
/// as a grid; at order 11 it would be 4.2 M cells against 1.7 M pixels and the
/// lattice would start to show through the stipple.
///
/// **The lattice side is not spelled beside it any more**, and that is the one
/// structural change the promotion made. This module used to carry a
/// `FOLD_SIDE` derived from this constant, with a comment recording why: with
/// the two written independently, changing the order alone left every mark
/// still divided by 4,096 and crammed the whole sky into one corner of the
/// square while every geometric relationship between marks stayed exactly
/// right. [`sky::Projection::new`](crate::field::sky::Projection::new) now
/// derives the side from the order it is handed, so the pair cannot be spelled
/// twice, and `the_lattice_is_the_one_the_declared_order_asks_for` measures the
/// realised pitch rather than comparing two constants.
pub(super) const FOLD_ORDER: u32 = 12;

/// Weight of one byte of **code** on the offset axis (§7.8 stage 1).
pub(super) const WEIGHT_CODE: f64 = 1.0;

/// Weight of one byte of table, string or padding (§7.8 stage 1).
///
/// > Without it `bat` gives half its sky to relocation tables and `kernel32` a
/// > quarter of it to `.rsrc`.
///
/// The map stays monotone in offset — "position from address" holds exactly —
/// and the weight only decides how much of the plate each kind of byte earns.
///
/// **Plate-local on purpose.** §7.2.6's line is numerics that are *right*, not
/// art that is *tuned*, and this number is tuned; promoting it would move it
/// into the layer §11.9 prices at 143 goldens instead of 11 (§7.16.1).
pub(super) const WEIGHT_OTHER: f64 = 0.34;

/// The pair, as [`sky::Axis`](crate::field::sky::Axis) takes them.
///
/// One place declares them and one call passes them, so a reader who wants to
/// know what this plate weights a table byte at has one line to read.
pub(super) const WEIGHTS: sky::Weights = sky::Weights {
    code: WEIGHT_CODE,
    other: WEIGHT_OTHER,
};

/// Stage 1 at this plate's weights.
pub(super) fn axis(runs: &[ClassRun], file_size: u64) -> Axis {
    Axis::build(runs, file_size, WEIGHTS)
}

/// Stages 2–4 at this plate's fold order, on the `"warp"` layer's own field.
///
/// The `Noise` is the caller's because §6.1 keys a seed to `(plate, layer)`;
/// the `Curl` is [`super::WARP`], which is this plate's declared ladder and not
/// the foundation's (§7.8's stage 3, and §7.16.1 on why the astrograph's flow
/// is a different field drawn from the same construction).
pub(super) fn projection(noise: Noise, warp: Curl) -> Projection {
    Projection::new(FOLD_ORDER, noise, warp)
}

#[cfg(test)]
mod tests {
    use super::*;

    use exeviz_core::features::ByteClass;

    /// A class map with all three code classes, both weights and a
    /// non-degenerate tail — the input the recorded vector below was taken on.
    fn spec() -> Vec<ClassRun> {
        [
            (ByteClass::Header, 64_u32),
            (ByteClass::Code, 4_096),
            (ByteClass::ImportStub, 96),
            (ByteClass::Relocation, 2_048),
            (ByteClass::AsciiString, 512),
            (ByteClass::CodeUnclaimed, 128),
            (ByteClass::HighEntropy, 8_192),
            (ByteClass::PadRun, 864),
        ]
        .iter()
        .map(|(class, len)| ClassRun {
            len: *len,
            class: *class,
        })
        .collect()
    }

    /// **The promotion is arithmetically neutral**, held against coordinates
    /// recorded on the commit before it.
    ///
    /// This is the local form of the proof the golden set gives globally, and it
    /// is here because a golden says "the picture did not change" from eleven
    /// minutes away while this says "the projection returns the same `f64`" in
    /// milliseconds. Every column is a bit pattern printed by a throwaway
    /// recorder run against `ea3810c`, the commit before the promotion — the
    /// axis position, the folded square coordinates, the unwarped disc
    /// placement, the warped disc placement and the inverse — over ten offsets
    /// chosen to land on both sides of every class boundary in [`spec`],
    /// including the first byte, the last byte and the two ends of a run the
    /// weighting treats differently from its neighbours.
    ///
    /// The jitter is a function of the offset rather than a constant, so a
    /// defect that ignored the sub-cell offset shows up here too.
    ///
    /// Mutations, all three measured rather than predicted, and one per column
    /// so the columns are not credited for each other. [`WEIGHT_OTHER`]
    /// 0.34 → 0.35 — a hundredth of the plate's own tuning — fails on the code
    /// share with `0x3fe071051d790edc against 0x3fe0ac503a7de030`.
    /// [`FOLD_ORDER`] 12 → 11 fails with `fold at 1`, `left:
    /// (4574611742923498642, 4575145448723495471)` against `right:
    /// (4574571532212539977, 4575401335065959703)`. Dropping
    /// `self.warp_point(u, v)` from
    /// [`sky::Projection::place`](crate::field::sky::Projection::place) fails
    /// with `warped placement at 0`, `left: (13827916308072577997,
    /// 13827916308072577996)` against `right: (13827919476122872598,
    /// 13827807230055499934)` — the unwarped placement to the bit, which is
    /// what that defect *is*.
    #[test]
    fn the_promoted_projection_places_a_mark_where_the_private_one_did() {
        /// One row: a file offset, and every `f64` the pre-promotion
        /// projection returned for it as `f64::to_bits`.
        ///
        /// A struct rather than the nine-tuple this started as, and clippy asked
        /// for it (`type_complexity`) — which was the right ask: a table of raw
        /// bit patterns is unreadable without column names, and `plain` against
        /// `placed` is exactly the distinction a reader has to see.
        struct Row {
            offset: u64,
            /// `Axis::at(offset)` — stage 1.
            t: u64,
            /// `Projection::fold(t, jitter)` — stage 2.
            fold: (u64, u64),
            /// `Projection::place_unwarped(t, jitter)` — stages 2 and 4.
            plain: (u64, u64),
            /// `Projection::place(t, jitter)` — all four stages.
            placed: (u64, u64),
            /// `Axis::offset_of(t)` — stage 1 inverted.
            back: u64,
        }

        const RECORDED: [Row; 10] = [
            Row {
                offset: 0,
                t: 0x0000_0000_0000_0000,
                fold: (0x0000_0000_0000_0000, 0x0000_0000_0000_0000),
                plain: (0xbfe6_a09e_667f_3bcd, 0xbfe6_a09e_667f_3bcc),
                placed: (0xbfe6_a380_0502_6b16, 0xbfe6_3d69_b209_489e),
                back: 0,
            },
            Row {
                offset: 1,
                t: 0x3f05_7fe9_3c54_56b6,
                fold: (0x3f7c_2492_4924_9249, 0x3f7f_1745_d174_5d17),
                plain: (0xbfe6_5790_5bcd_d09d, 0xbfe6_4a77_4f50_5fea),
                placed: (0xbfe6_8038_b2af_f25d, 0xbfe5_f889_20f2_4121),
                back: 1,
            },
            Row {
                offset: 64,
                t: 0x3f65_7fe9_3c54_56b6,
                fold: (0x3faf_e492_4924_9249, 0x3fac_1a2e_8ba2_e8ba),
                plain: (0xbfe3_e0ef_3088_e53e, 0xbfe4_67a8_d402_5019),
                placed: (0xbfe4_5e22_e29e_e58d, 0xbfe4_5871_f70e_4015),
                back: 64,
            },
            Row {
                offset: 2_000,
                t: 0x3fce_3958_77fc_ae22,
                fold: (0x3f98_2db6_db6d_b6db, 0x3fda_9345_d174_5d17),
                plain: (0xbfee_310e_f2c6_3830, 0xbfc0_fca1_4368_2493),
                placed: (0xbfee_31ca_2166_9b34, 0xbfc0_dd22_4db0_da67),
                back: 2_000,
            },
            Row {
                offset: 4_160,
                t: 0x3fdf_c8fc_767c_3740,
                fold: (0x3fde_f524_9249_2492, 0x3fe1_405d_1745_d174),
                plain: (0xbf99_bbe1_ddc2_29b8, 0x3fb2_f604_d9e7_370a),
                placed: (0xbf8b_6353_4428_7bbb, 0x3fb0_71f6_2118_d705),
                back: 4_160,
            },
            Row {
                offset: 4_256,
                t: 0x3fe0_4358_312a_264c,
                fold: (0x3fe2_ee00_0000_0000, 0x3fe2_7dd1_745d_1746),
                plain: (0x3fc2_66a9_e3eb_3d34, 0x3fbd_0844_5901_bf69),
                placed: (0x3fc8_a0c9_81e0_44c7, 0x3fb1_8573_972e_3ee7),
                back: 4_256,
            },
            Row {
                offset: 6_304,
                t: 0x3fe2_f355_58b4_b122,
                fold: (0x3fe2_0124_9249_2492, 0x3fec_802e_8ba2_e8ba),
                plain: (0x3fb9_1f4f_c275_e24a, 0x3fe8_cdac_e3b7_b504),
                placed: (0x3fb9_76ab_0943_3f73, 0x3fe9_2dbf_1918_ac2d),
                back: 6_304,
            },
            Row {
                offset: 6_816,
                t: 0x3fe3_9f54_a297_53d8,
                fold: (0x3fe6_076d_b6db_6db7, 0x3feb_8145_d174_5d17),
                plain: (0x3fd2_6915_77f0_643f, 0x3fe5_16a1_fdcb_9c5a),
                placed: (0x3fd4_447a_afe5_de42, 0x3fe5_6561_e28d_f02c),
                back: 6_816,
            },
            Row {
                offset: 15_000,
                t: 0x3fee_b011_63b1_5a34,
                fold: (0x3fe9_17b6_db6d_b6db, 0x3fcc_5517_45d1_745d),
                plain: (0x3fda_1af1_a66e_b220, 0xbfd9_5314_5fea_d73d),
                placed: (0x3fd8_ef7f_40a1_5b2a, 0xbfd9_4352_9bf9_675e),
                back: 14_999,
            },
            Row {
                offset: 15_999,
                t: 0x3fef_ffaa_005b_0eaf,
                fold: (0x3fef_c724_9249_2492, 0x3f7f_745d_1745_d174),
                plain: (0x3fe6_56ed_bdbc_699d, 0xbfe6_497c_10c9_07ed),
                placed: (0x3fe7_511b_3622_1b88, 0xbfe5_c460_dc8a_48b5),
                back: 15_999,
            },
        ];

        /// The code share the same recorder printed, as `f64::to_bits`.
        const RECORDED_CODE_SHARE: u64 = 0x3fe0_ac50_3a7d_e030;

        let built = axis(&spec(), 16_000);
        let projection = projection(Noise::from_u64(7), super::super::WARP);
        assert_eq!(built.file_size(), 16_000);
        assert_eq!(
            built.code_share().to_bits(),
            RECORDED_CODE_SHARE,
            "code share {:#018x} against {RECORDED_CODE_SHARE:#018x}",
            built.code_share().to_bits()
        );
        for row in RECORDED {
            let offset = row.offset;
            let measured = built.at(offset);
            assert_eq!(
                measured.to_bits(),
                row.t,
                "axis at {offset}: {:#018x} against {:#018x}",
                measured.to_bits(),
                row.t
            );
            let jitter = (
                f64::from(u32::try_from(offset % 7).expect("under 7")) / 7.0,
                f64::from(u32::try_from(offset % 11).expect("under 11")) / 11.0,
            );
            let folded = projection.fold(measured, jitter);
            assert_eq!(
                (folded.0.to_bits(), folded.1.to_bits()),
                row.fold,
                "fold at {offset}"
            );
            let plain = projection.place_unwarped(measured, jitter);
            assert_eq!(
                (plain.0.to_bits(), plain.1.to_bits()),
                row.plain,
                "unwarped placement at {offset}"
            );
            let placed = projection.place(measured, jitter);
            assert_eq!(
                (placed.0.to_bits(), placed.1.to_bits()),
                row.placed,
                "warped placement at {offset}"
            );
            assert_eq!(built.offset_of(measured), row.back, "inverse at {offset}");
        }
    }

    /// **The weights this plate declares are the weights the shared axis uses**,
    /// measured on the axis rather than read off the constants.
    ///
    /// The seam has two halves and only this one is about the plate: §7.8's two
    /// numbers are pinned against the design's literals by
    /// `every_number_the_design_states_is_the_number_the_code_uses`, and what is
    /// unpinned by that is whether [`axis`] *passes* them. A wrapper that
    /// handed [`sky::Axis`](crate::field::sky::Axis) any other pair would leave
    /// both the constants and the foundation's own
    /// `the_axis_weights_a_code_byte_by_exactly_the_ratio_it_is_given` green,
    /// which is the nearly-vacuous shape §11.8.1 rule 1 is about.
    ///
    /// This replaces the plate-local test named
    /// a_byte_of_code_is_worth_three_bytes_of_table — spelled without backticks
    /// because it no longer exists — and keeps its ratio: the mechanism moved to
    /// the foundation and is tested there at a ratio no plate declares, and the
    /// *number* is this plate's and is tested here.
    ///
    /// Mutation: swapping [`WEIGHTS`]' two fields fails with
    /// `0.3400, wanted 2.9412`; making
    /// [`sky::is_code_class`](crate::field::sky::is_code_class) return `false`
    /// fails with `1.0000, wanted 2.9412`; dropping `ByteClass::ImportStub` from
    /// that predicate leaves the ratio and the code share green — the halves
    /// they measure are `Code` and `Relocation` — and fails the third leg with
    /// `ImportStub is not weighted as code: share -0.0000`. That third leg is
    /// the whole reason the loop is here: two of the three executable classes
    /// never appear in the two-run fixture the ratio is taken on, so without it
    /// a predicate that had lost one of them would pass.
    #[test]
    fn the_weights_this_plate_declares_are_the_weights_the_shared_axis_uses() {
        // Equal halves: 1024 bytes of code, 1024 of relocation.
        let halves = [
            ClassRun {
                len: 1_024,
                class: ByteClass::Code,
            },
            ClassRun {
                len: 1_024,
                class: ByteClass::Relocation,
            },
        ];
        let built = axis(&halves, 2_048);
        let code_span = built.at(1_024) - built.at(0);
        let table_span = built.at(2_048) - built.at(1_024);
        let ratio = code_span / table_span;
        assert!(
            (ratio - WEIGHT_CODE / WEIGHT_OTHER).abs() < 1e-9,
            "{ratio:.4}, wanted {:.4}",
            WEIGHT_CODE / WEIGHT_OTHER
        );
        // Half the bytes, three quarters of the sky.
        let share = built.code_share();
        assert!(
            (share - 1.0 / (1.0 + WEIGHT_OTHER)).abs() < 1e-9,
            "code share {share:.4}"
        );
        // …and the three classes §3.6 calls executable are the three this plate
        // weights as code, which is the other thing the seam could get wrong
        // without moving either number.
        for class in [
            ByteClass::Code,
            ByteClass::CodeUnclaimed,
            ByteClass::ImportStub,
        ] {
            let single = axis(
                &[
                    ClassRun { len: 1_024, class },
                    ClassRun {
                        len: 1_024,
                        class: ByteClass::Relocation,
                    },
                ],
                2_048,
            );
            assert!(
                (single.code_share() - share).abs() < 1e-12,
                "{class:?} is not weighted as code: share {:.4}",
                single.code_share()
            );
        }
    }
}
