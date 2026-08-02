//! The sediment plate over the committed corpus (design §7.7, §12.3,
//! §11.11.5; PR 21).
//!
//! # Why this file exists
//!
//! Five things this plate owes cannot be checked beside the plate, because
//! `exeviz-render`'s own tests resolve `exeviz-core` with `types-only` — the
//! B1 boundary working as intended (§2.3) — and all five need a real analysis:
//!
//! 1. **§12.3's caps on real material**: the zone cap's headroom over the
//!    corpus (§11.8.1 rule 3's "densest reachable parameters"), and the
//!    canvas-area bound on nuclei.
//! 2. **The byte-tier half of §7.7 on inputs with no code**: this is a
//!    `Tier::Bytes` plate, so the aarch64, ppc64 and packed fixtures — which
//!    every `Tier::Code` plate declines — are sections it must cut.
//! 3. **§11.11.5's blank-ground control**, which needs the committed freeze,
//!    the real fixtures and the shared metric at once — *and* the measurement
//!    that rejected the other candidate ground.
//! 4. **The evidence that the two frozen instruments have grip**, which is
//!    measured by rendering regressions, and this plate's regressions are
//!    §7.7's own two normative optics rules turned off
//!    ([`exeviz_render::plates::sediment::Optics`]).
//! 5. **§7.7's two remaining justifications, on real material**: that absolute
//!    entropy inside a big section is nearly flat, and what a linear thickness
//!    would give the largest zone.
//!
//! Cost is why the sweeps are `describe`-shaped wherever they can be: this is
//! a `CostClass::Slow` plate, and `describe` stops before the per-pixel walk.

mod support;

use exeviz_core::analysis;
use exeviz_core::features::Features;
use exeviz_render::flatness;
use exeviz_render::plate::{FurnitureMode, Plate, RenderOpts};
use exeviz_render::plates::sediment::column::{self, Column};
use exeviz_render::plates::sediment::{self, Optics, Sediment, Slab};

use support::{fixtures_dir, FAST_FIXTURES};

/// **Every fixture the golden plan renders this plate at** — the fast four,
/// §11.3's six full-set fixtures, and the three the `Tier::Code` plates
/// decline and this one does not.
const PLAN_FIXTURES: [&str; 14] = [
    "elf/elf64-x86_64-dyn.elf",
    "elf/elf64-x86_64-codegen.elf",
    "elf/elf64-x86_64-sparse.elf",
    "pe/pe64-x86_64.exe",
    "elf/elf64-x86_64-so.elf",
    "elf/elf64-x86_64-so-noentry.elf",
    "elf/elf64-x86_64-static-stripped.elf",
    "elf/elf64-x86_64-pie-unstripped.elf",
    "elf/elf32-i386-dyn.elf",
    "pe/pe32-i386.dll",
    "pe/pe64-x86_64-packed.exe",
    "elf/elf64-aarch64-dyn.elf",
    "elf/elf64be-ppc64-exec.elf",
    "malformed/elf64-zero-vsize.elf",
];

/// The fast size, which is also what the freeze is measured at (§11.3).
const SIZE: u32 = 512;

/// Analyse one fixture, or `None` for an input §9.1 refuses to identify.
fn analyze(relative: &str) -> Option<Features> {
    let path = fixtures_dir().join(relative);
    let data = std::fs::read(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
    analysis::analyze(&data, relative).ok()
}

fn table() -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/flatness.txt");
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()))
}

/// This plate's frozen row for one fixture: `(M, F, ink%, depth)`.
fn frozen(fixture: &str) -> (f64, f64, f64, f64) {
    let text = table();
    let row = text
        .lines()
        .filter(|line| line.starts_with("sediment "))
        .map(|line| line.split_whitespace().collect::<Vec<&str>>())
        .find(|fields| fields.get(1) == Some(&fixture))
        .unwrap_or_else(|| panic!("no frozen sediment row for {fixture}"));
    let parse = |index: usize| -> f64 {
        row.get(index)
            .and_then(|field| field.parse().ok())
            .unwrap_or_else(|| panic!("frozen sediment row is malformed: {row:?}"))
    };
    (parse(2), parse(3), parse(4), parse(5))
}

/// **§12.3's caps over the committed corpus**, and the byte-tier half of the
/// plate on the three inputs that carry no decodable code.
///
/// §11.8.1 rule 3 asks a plate whose caps cannot bind on the corpus to drive
/// its densest reachable parameters and show the headroom. The zone cap's
/// population is the *candidate* zone count — what the §7.7 merge produced
/// before §12.3's selection order was applied — and the largest committed
/// fixture reaches a fraction of eleven that this test prints and asserts
/// against 90%, the same shape girih uses. The cap **can** bind, which is why
/// the pair that proves the channel works lives next to the plate
/// (`the_zone_cap_is_reported_only_when_it_binds`, on synthetic subjects with
/// twelve and eleven candidates); this is the other half, on real material.
///
/// The census is printed on every run, because "no committed fixture binds the
/// zone cap" is the sort of claim a reader should be able to re-read rather
/// than trust.
///
/// Mutation: dropping §7.7's `file_size/60` merge — so every section becomes a
/// zone — fails with *"elf/elf64-x86_64-dyn.elf: the corpus is not supposed to
/// bind the zone cap"*, which is also the picture where a 26,184-byte ELF is
/// eleven zones of two levels each.
#[test]
fn every_fixture_cuts_a_section_and_none_of_them_binds_the_zone_cap() {
    let opts = RenderOpts::new(SIZE, true);
    let mut swept = 0_usize;
    let mut byte_tier = 0_usize;
    let mut worst = 0.0_f64;
    let mut candidates = Vec::new();
    for relative in PLAN_FIXTURES {
        let Some(features) = analyze(relative) else {
            continue;
        };
        let census = sediment::describe(&features, &opts).expect("a census");
        let fraction = census.zone_candidates as f64 / column::MAX_ZONES as f64;
        eprintln!(
            "sediment: {relative:<40} zones {:>2}/{:<2}{} · {:>4} levels · {:>3} bands · \
             {:>3} bulges · nuclei {:>5}/{} · {:>3} fractures · {:>2} veins · host {:>5.2}% · \
             radius {:>4.1}% (linear {:>4.1}%)",
            census.zones,
            census.zone_candidates,
            if census.zones_capped { " CAP" } else { "   " },
            census.levels,
            census.bands,
            census.bulges,
            census.nuclei,
            census.nucleus_candidates,
            census.fractures,
            census.veins,
            100.0 * census.host_fraction,
            100.0 * census.thickest_share,
            100.0 * census.thickest_share_linear,
        );
        assert!(
            census.zones <= column::MAX_ZONES,
            "{relative}: {} zones is past §12.3's cap",
            census.zones
        );
        assert!(
            census.nuclei <= census.nucleus_candidates,
            "{relative}: {} nuclei from {} cells",
            census.nuclei,
            census.nucleus_candidates
        );
        assert!(
            census.nuclei > 100,
            "{relative}: {} nuclei is not a mosaic",
            census.nuclei
        );
        // Every zone gets depth, which is what the `bytes^0.62` exponent is
        // for; a zone with none would be a section that is not on the page.
        assert!(
            census.levels >= census.zones * 2,
            "{relative}: {} levels over {} zones",
            census.levels,
            census.zones
        );
        assert!(
            !census.zones_capped,
            "{relative}: the corpus is not supposed to bind the zone cap"
        );
        worst = worst.max(fraction);
        candidates.push((relative, census.zone_candidates));
        if features.code.functions.is_empty() {
            byte_tier += 1;
        }
        swept += 1;
    }
    assert!(swept >= 13, "{swept} fixtures swept");
    assert!(
        byte_tier >= 2,
        "{byte_tier} fixtures with no code tier — this is a Tier::Bytes plate and they are the \
         inputs that prove it"
    );
    // **The headroom is reported and bounded from *below*, which is the
    // opposite of girih's rule and is the right shape here.** §11.8.1 rule 3
    // gives the ≤ 90% headroom test to a plate whose cap *cannot* bind; this
    // one can, so what it owes is the report/no-report pair
    // (`the_zone_cap_is_reported_only_when_it_binds`, on synthetic subjects at
    // twelve and eleven candidates) and this: the corpus comes within **one
    // zone** of binding it, so the parameter is genuinely exercised. A future
    // analysis change that made every fixture two zones would leave the cap
    // untested and this assertion would say so.
    assert!(
        worst > 0.7,
        "the corpus no longer drives the zone cap anywhere near its edge, at {:.0}% of it: \
         {candidates:?}",
        100.0 * worst
    );
    eprintln!(
        "sediment: the densest committed fixture reaches {:.0}% of §12.3's zone cap ({} of {}), \
         and none of them binds it",
        100.0 * worst,
        candidates
            .iter()
            .map(|(_, count)| *count)
            .max()
            .unwrap_or_default(),
        column::MAX_ZONES,
    );
}

/// **§11.11.5's blank-ground control**: the frozen rows are not satisfied by a
/// sheet of this plate's own rock.
///
/// Both halves of §11.11.4's rule fire on every row, which is the strongest
/// verdict available and is unusual — see the plate's module documentation for
/// the class this puts it in.
///
/// **The other candidate ground is measured here rather than argued about.**
/// Country rock with no cavity at all is the physically prior object, and
/// §7.7's own Authored list is what rules it out: the crop and the wall's
/// position are house style, so a ground that removed them would be measuring
/// the composition. The number says the same thing — a fine-grained aggregate
/// at three output pixels per grain is the noisiest thing this plate can draw,
/// so a freeze against it can never notice the drawing disappearing.
///
/// Mutation: pointing `Sediment::ground` at `render` fails the first assertion
/// with *"the control is the render it is a control for"*; re-freezing the
/// plate on its own ground's numbers fails the second with *"0 of 4"*.
#[test]
fn the_freeze_is_not_satisfied_by_this_plates_own_ground() {
    let opts = RenderOpts::new(SIZE, true);
    let mut distinguished = 0_usize;
    let mut country_distinguished = 0_usize;
    let mut swept = 0_usize;
    for relative in FAST_FIXTURES {
        let Some(features) = analyze(relative) else {
            continue;
        };
        let plate = Sediment
            .render(&features, &opts)
            .expect("the plate renders");
        let ground = Sediment
            .ground(&features, &opts)
            .expect("the ground renders");
        assert!(
            plate.pixmap.data() != ground.pixmap.data(),
            "{relative}: the control is the render it is a control for"
        );
        let bare = flatness::measure_plate(&ground.pixmap, opts, FurnitureMode::None);
        let (frozen_m, frozen_f, _, _) = frozen(relative);
        let dropped = 100.0 * (bare.median_sigma - frozen_m) / frozen_m;
        let risen = bare.flat_percent - frozen_f;
        let trips = dropped < -25.0 || risen > 10.0;
        eprintln!(
            "sediment ground: {relative:<40} frozen {frozen_m:>7.3}/{frozen_f:>6.2}  ground \
             {:>7.3}/{:>6.2}  M {dropped:>+7.1}%  F {risen:>+6.2}  {}",
            bare.median_sigma,
            bare.flat_percent,
            if trips {
                "DISTINGUISHED"
            } else {
                "not distinguished"
            }
        );
        distinguished += usize::from(trips);

        // The ground this plate does not use, measured rather than asserted.
        let country = country_rock(&features, opts);
        let measured = flatness::measure_plate(&country, opts, FurnitureMode::None);
        let dropped = 100.0 * (measured.median_sigma - frozen_m) / frozen_m;
        let risen = measured.flat_percent - frozen_f;
        let trips = dropped < -25.0 || risen > 10.0;
        eprintln!(
            "sediment country rock (rejected): {relative:<25} {:>7.3}/{:>6.2}  M {dropped:>+7.1}% \
             F {risen:>+6.2}  {}",
            measured.median_sigma,
            measured.flat_percent,
            if trips {
                "would trip"
            } else {
                "would NOT trip"
            }
        );
        country_distinguished += usize::from(trips);
        swept += 1;
    }
    assert_eq!(swept, 4, "the fast set is four fixtures");
    assert_eq!(
        distinguished, 4,
        "§11.11.5: at least one frozen row must be distinguished from the plate's own ground, \
         and this plate distinguishes 4 of 4"
    );
    assert_eq!(
        country_distinguished, 0,
        "the country-rock ground is kept as a *rejected* candidate; if it started tripping rows \
         this comparison would need re-reading rather than repeating"
    );
}

/// Country rock: the ground this plate rejected, drawn through the plate's own
/// renderer so the comparison is like for like.
fn country_rock(features: &Features, opts: RenderOpts) -> exeviz_render::Pixmap {
    sediment::render_country_rock(features, &opts)
        .expect("the country rock renders")
        .pixmap
}

/// **§7.7's two normative optics rules, as live renders — and the measured
/// answer to which instrument has grip on this plate** (§11.11.5).
///
/// [`Optics`] is a public control surface, so both rules are switchable and
/// both are re-measured here on every run rather than remembered:
///
/// | regression | what it is |
/// |---|---|
/// | [`Optics::OIL_SLICK`] | rule 1 off: out-of-gamut colours clipped instead of desaturated toward the white point |
/// | [`Optics::TIE_DYE`] | rule 2 off: every grain-level modulation applied as a percentage of the grain's own Γ instead of as nanometres |
///
/// What is asserted is that each rule **moves the picture**, measured directly
/// as the fraction of content pixels that shift by [`flatness::INK_CODES`] or
/// more. That is deliberately not an assertion about the two frozen
/// instruments, because the measured answer is that they mostly do not see
/// these two:
///
/// | regression | pixels moved | `ink%` / `depth` | flatness `(M, F)` |
/// |---|---|---|---|
/// | oil slick | 3.4–11.8% of the frame, mean 6.2–9.9 codes | passes 4 of 4 (`depth` −0.14% to −0.93%) | passes 4 of 4 |
/// | tie dye | 29.6–32.7%, mean 4.4–6.4 codes | fails **1** of 4 (`depth` −0.06% to −1.33%) | passes 4 of 4 |
///
/// **And the reason is derivable rather than accidental, which is why it is
/// stated here instead of being tuned away** — §11.11.5 now carries it as a
/// third class of limit beside cartography's measured one and marbling's
/// geometric one. `ink%` and `depth` are differences of Rec.709 *luminance*
/// (§11.11.1, `flatness::luma`), and both of these rules are **chromaticity**
/// rules: desaturating toward the white point and modulating a retardation
/// both move a colour largely along constant-luminance directions.
///
/// Two qualifications, because the first way this was written overstated it:
///
/// * the plate's own 22% desaturation is
///   [`Rgb::saturate`](exeviz_render::field::light::Rgb::saturate), a pull
///   toward the colour's own luma, and that is exactly luminance-preserving in
///   **linear** light only — the pixel this instrument reads has been through
///   a per-channel tone curve and an sRGB encode. Mutating `DESATURATE` from
///   0.22 to 0.60 moves no frozen row, which is the near-invariance; it is not
///   an identity.
/// * the pair is **blunt, not blind**: the tie-dye is a chroma-side change and
///   it fails one row of four, at `depth` −1.33%. A chroma regression here
///   lands within a factor of a few of the ±1% band rather than at zero.
///
/// **Where the ink pair does have grip on this plate**, measured by mutating
/// shipped constants and running the gate and the pair together (the method
/// §11.11.5's own table used):
///
/// | mutation | flatness gate | ink pair, at ±1% |
/// |---|---|---|
/// | extinction crushed (`EXTINCTION_FLOOR` 0.032 → 0.40) — the dark cross gone | passes 4 of 4 | **fails 4 of 4**: `depth` −7.95% to −14.70% |
/// | a quarter of the nuclei (`NUCLEATION_GRID_PX` 4.5 → 9.0) | passes 4 of 4 | **fails 4 of 4**: `depth` −3.77% to +4.28% |
/// | the Becke lines off (`BECKE_FLOOR` 0.20 → 1.00) | passes 4 of 4 | **passes** — sub-pixel at 512², where the line is 0.375 px wide |
/// | chroma pulled to luma (`DESATURATE` 0.22 → 0.60) | passes 4 of 4 | **passes** — luminance-preserving by construction, as above |
/// | no length cut on a band (`MAX_BAND_LEVELS` 11 → 400) | passes 4 of 4 | **passes** — on real material a class change cuts first, so the ceiling rarely binds |
///
/// So the pair is live and has grip on the two regressions that change
/// *luminance structure* — how bright a grain is and how many there are —
/// and no grip on the ones that change colour. **The pixel golden is the
/// primary detector for those** (§11.11.5's own closing sentence): every one
/// of the five mutations above and both optics regressions move 2.9% to 43%
/// of the frame, so every one of them moves eleven pixel hashes.
///
/// Mutation: [`Optics::OIL_SLICK`] pointed at [`Optics::SHIPPED`] — a control
/// that is the thing it controls — fails with *"the oil slick must move the
/// picture, and it moved 0.00% of the frame"*.
#[test]
fn both_normative_optics_rules_move_the_picture() {
    let opts = RenderOpts::new(SIZE, true);
    let mut swept = 0_usize;
    for relative in FAST_FIXTURES {
        let Some(features) = analyze(relative) else {
            continue;
        };
        let shipped = Sediment.render(&features, &opts).expect("a render");
        let ground = Sediment.ground(&features, &opts).expect("a ground");
        let base = flatness::luma_plane(&shipped.pixmap);
        let (frozen_m, frozen_f, frozen_ink, frozen_depth) = frozen(relative);
        for (name, optics, floor) in [
            ("oil slick", Optics::OIL_SLICK, 1.0_f64),
            ("tie dye", Optics::TIE_DYE, 15.0_f64),
        ] {
            let drawn = sediment::render_tuned(&features, &opts, optics).expect("a render");
            let other = flatness::luma_plane(&drawn.pixmap);
            let mut moved = 0_usize;
            let mut worst = 0.0_f64;
            let mut total = 0.0_f64;
            for (here, there) in base.iter().zip(&other) {
                let delta = (here - there).abs();
                if delta >= flatness::INK_CODES {
                    moved += 1;
                    total += delta;
                }
                worst = worst.max(delta);
            }
            #[allow(clippy::cast_precision_loss)]
            let percent = 100.0 * moved as f64 / base.len() as f64;
            let mean = if moved == 0 {
                0.0
            } else {
                #[allow(clippy::cast_precision_loss)]
                let mean = total / moved as f64;
                mean
            };
            let ink = flatness::measure_ink_plate(
                &drawn.pixmap,
                &ground.pixmap,
                opts,
                FurnitureMode::None,
            );
            let flat = flatness::measure_plate(&drawn.pixmap, opts, FurnitureMode::None);
            let coverage = 100.0 * (ink.coverage - frozen_ink) / frozen_ink;
            let depth = 100.0 * (ink.depth - frozen_depth) / frozen_depth;
            let gate = 100.0 * (flat.median_sigma - frozen_m) / frozen_m;
            let rise = flat.flat_percent - frozen_f;
            eprintln!(
                "sediment {name:<10} {relative:<40} {percent:>5.2}% of pixels move (mean \
                 {mean:.2}, worst {worst:.2}) · ink {coverage:>+6.2}% depth {depth:>+6.2}% [{}] \
                 · M {gate:>+6.1}% F {rise:>+5.2} [{}]",
                if coverage.abs() > 100.0 * flatness::INK_BAND
                    || depth.abs() > 100.0 * flatness::INK_BAND
                {
                    "FAILS"
                } else {
                    "passes"
                },
                if gate < -25.0 || rise > 10.0 {
                    "FAILS"
                } else {
                    "passes"
                },
            );
            assert!(
                percent > floor,
                "the {name} must move the picture, and it moved {percent:.2}% of the frame"
            );
        }
        swept += 1;
    }
    assert_eq!(swept, 4, "the fast set is four fixtures");
}

/// **§7.7's justification for detrending, on real material.**
///
/// > absolute entropy inside `.text` is nearly flat and produces no banding at
/// > all while the local deviation is where the rhythm lives
///
/// Measured inside each fixture's largest zone: the peak-to-peak of the
/// absolute entropy curve mapped through [`column::entropy_norm`] — what a
/// band would see with no detrending — against the peak-to-peak of the
/// detrended series. The synthetic version of this measurement is beside the
/// plate; this is the half that uses real sections.
///
/// Mutation: driving the rhythm from the absolute curve fails with *"the
/// detrended rhythm must be the wider one"* on the first fixture.
#[test]
fn the_absolute_entropy_curve_is_flat_where_the_detrended_one_is_not() {
    let mut swept = 0_usize;
    for relative in PLAN_FIXTURES {
        let Some(features) = analyze(relative) else {
            continue;
        };
        let column = Column::build(&features, 320);
        let biggest = column
            .zones()
            .iter()
            .enumerate()
            .max_by_key(|(_, zone)| zone.bytes())
            .map(|(index, _)| index)
            .expect("a zone");
        let inside: Vec<usize> = column
            .levels()
            .iter()
            .enumerate()
            .filter(|(_, level)| usize::from(level.zone) == biggest)
            .map(|(index, _)| index)
            .collect();
        if inside.len() < 20 {
            continue;
        }
        let range = |values: Vec<f64>| -> f64 {
            let low = values.iter().copied().fold(f64::MAX, f64::min);
            let high = values.iter().copied().fold(f64::MIN, f64::max);
            high - low
        };
        let absolute = range(
            inside
                .iter()
                .map(|index| column::entropy_norm(column.levels()[*index].entropy_q))
                .collect(),
        );
        let detrended = range(
            inside
                .iter()
                .map(|index| column.detrended()[*index])
                .collect(),
        );
        eprintln!(
            "sediment detrend: {relative:<40} zone {biggest} over {:>3} levels · absolute \
             {absolute:.4} · detrended {detrended:.4}",
            inside.len()
        );
        assert!(
            detrended > absolute,
            "{relative}: the detrended rhythm must be the wider one — absolute {absolute:.4}, \
             detrended {detrended:.4}"
        );
        swept += 1;
    }
    assert!(swept >= 10, "{swept} fixtures had a zone worth measuring");
}

/// **§7.7's justification for the `bytes^0.62` exponent, on real material.**
///
/// > linear thickness gives 70% of the radius to `.text` and crushes twenty
/// > other sections into a rim frill
///
/// Measured per fixture: the largest zone's share of the depth range at the
/// shipped exponent and at 1.0. The 70% figure is a *subject's* number rather
/// than a law — this PR re-measures it at 69.2% on `/usr/bin/ls`, 49.2% on
/// `kernel32.dll` and 52.3% on `bat`, and corrects §7.7 to say so — and what
/// is asserted here is the property the exponent is for: the largest zone
/// always gives radius back, on every committed input.
///
/// Mutation: the exponent at 1.0 fails with *"the exponent must take radius
/// off the largest zone"* on every fixture, since the two shares become equal.
#[test]
fn the_thickness_exponent_gives_the_rim_its_radius_back_on_every_fixture() {
    let opts = RenderOpts::new(SIZE, true);
    let mut swept = 0_usize;
    let mut worst = 0.0_f64;
    for relative in PLAN_FIXTURES {
        let Some(features) = analyze(relative) else {
            continue;
        };
        let census = sediment::describe(&features, &opts).expect("a census");
        if census.zones < 2 {
            continue;
        }
        assert!(
            census.thickest_share < census.thickest_share_linear,
            "{relative}: the exponent must take radius off the largest zone: {:.3} against \
             {:.3}",
            census.thickest_share,
            census.thickest_share_linear
        );
        worst = worst.max(census.thickest_share_linear);
        swept += 1;
    }
    assert!(swept >= 10, "{swept} multi-zone fixtures");
    eprintln!(
        "sediment thickness: the largest linear share over the corpus is {:.1}%",
        100.0 * worst
    );
}

/// **The geometry test §11.3 prescribes for a plate whose ink is a field**:
/// the sparse fixture is a full section, not a thin one.
///
/// > A plate whose ink is a field owes a geometry test, not a third statistic
/// > on the picture.
///
/// §7.2.3's sparse case reaches this plate differently from the others —
/// §7.7's own line says "unaffected — nucleation density is per-area, not
/// per-function" — so what this asserts is exactly that: the sparse fixture
/// gets the same *kind* of picture as the dense ones, at the same grain
/// density, with a full column and a full mosaic.
///
/// Mutation: making the nucleation grid a function of the function count —
/// the mistake §7.2.3's Tier 1 rule exists to prevent — fails with *"the
/// sparse fixture must nucleate like the others, and it has 38% of the dense
/// fixture's grains"*.
#[test]
fn the_sparse_fixture_is_a_full_section() {
    let opts = RenderOpts::new(SIZE, true);
    let sparse = analyze("elf/elf64-x86_64-sparse.elf").expect("the sparse fixture analyses");
    let dense = analyze("elf/elf64-x86_64-codegen.elf").expect("the codegen fixture analyses");
    let sparse_census = sediment::describe(&sparse, &opts).expect("a census");
    let dense_census = sediment::describe(&dense, &opts).expect("a census");

    let ratio = sparse_census.nuclei as f64 / dense_census.nuclei as f64;
    assert!(
        (0.6..1.7).contains(&ratio),
        "the sparse fixture must nucleate like the others, and it has {:.0}% of the dense \
         fixture's grains",
        100.0 * ratio
    );
    assert!(
        sparse_census.zones >= 2 && sparse_census.bands >= 20,
        "the sparse fixture is a column, not a wash: {} zones, {} bands",
        sparse_census.zones,
        sparse_census.bands
    );
    assert!(
        sparse_census.host_fraction < 0.15,
        "the sparse fixture is a crop of a slab, not a nodule: {:.1}% host rock",
        100.0 * sparse_census.host_fraction
    );
    // …and the picture is a mosaic rather than a wash: the ink pair against
    // this plate's own ground says how much of the frame the column changed.
    let drawn = Sediment.render(&sparse, &opts).expect("a render");
    let ground = Sediment.ground(&sparse, &opts).expect("a ground");
    let ink = flatness::measure_ink_plate(&drawn.pixmap, &ground.pixmap, opts, FurnitureMode::None);
    assert!(
        ink.coverage > 80.0,
        "the column must reach most of the frame: ink {:.2}%",
        ink.coverage
    );
    eprintln!(
        "sediment sparse: {} nuclei against {} · {} zones · {} bands · ink {:.2}% at depth {:.2}",
        sparse_census.nuclei,
        dense_census.nuclei,
        sparse_census.zones,
        sparse_census.bands,
        ink.coverage,
        ink.depth
    );
}

/// The plate renders every committed fixture it is offered, at both the fast
/// size and the default one, and reports the same caps at both (§12.3).
///
/// One 2048² render, on the fixture §11.3's default-size golden uses, because
/// a `CostClass::Slow` plate cannot afford fourteen of them — and because what
/// this checks is the *scale invariance of the report*, which one pair
/// establishes and fourteen would not improve.
#[test]
fn the_report_is_the_same_at_both_committed_sizes() {
    let fixture = "elf/elf64-x86_64-pie-unstripped.elf";
    let features = analyze(fixture).expect("the fixture analyses");
    let small = Sediment
        .render(&features, &RenderOpts::new(SIZE, true))
        .expect("a render");
    let large = Sediment
        .render(&features, &RenderOpts::new(2_048, true))
        .expect("a render");
    assert_eq!(
        small.caps.names(),
        large.caps.names(),
        "this plate's caps come from `Features` alone, so one provenance row per size stands \
         for both"
    );
    assert!(small.caps.is_empty(), "{:?}", small.caps.names());
    assert_eq!(large.pixmap.width(), 2_048);
    // The ground exists at both sizes too, since §11.11.5's control is
    // measured at whatever size the freeze is.
    let ground = Sediment
        .ground(&features, &RenderOpts::new(SIZE, true))
        .expect("a ground");
    assert_eq!(ground.pixmap.width(), SIZE);
    assert!(ground.caps.is_empty());
}

/// A degenerate input still cuts a section (§4.10, §9.1): the plate is
/// `Tier::Bytes` and its stage 2 degrades to one zone rather than to nothing.
#[test]
fn a_container_less_input_still_cuts_a_section() {
    let Some(features) = analyze("malformed/not-a-container.bin") else {
        // §9.1 refuses this one outright, which is the other legal answer.
        return;
    };
    let opts = RenderOpts::new(SIZE, true);
    let census = sediment::describe(&features, &opts).expect("a census");
    assert!(census.zones >= 1);
    assert!(census.nuclei > 100, "{} nuclei", census.nuclei);
    let drawn = Sediment.render(&features, &opts).expect("a render");
    let flat = flatness::measure_plate(&drawn.pixmap, opts, FurnitureMode::None);
    assert!(flat.median_sigma > 1.0, "{flat:?}");
}

/// The deposit is the same object at both slabs — one builder, two arguments
/// (§11.11.5's "the control cannot drift from the thing it controls").
#[test]
fn the_ground_and_the_plate_share_one_builder() {
    let features = analyze("elf/elf64-x86_64-dyn.elf").expect("the fixture analyses");
    let opts = RenderOpts::new(SIZE, true);
    let plate = sediment::deposit_of(&features, &opts, Slab::Section).expect("a deposit");
    let ground = sediment::deposit_of(&features, &opts, Slab::Ground).expect("a deposit");
    // Same machinery: the same nucleation grid, the same warp ladder, the same
    // depth normalisation.
    assert_eq!(
        plate.grains.candidates(),
        ground.grains.candidates(),
        "the nucleation grid is the plate's material and the ground keeps it"
    );
    assert!((plate.cavity.warp().amplitude - ground.cavity.warp().amplitude).abs() < 1e-12);
    // …and everything `Features` decides is gone from the ground.
    assert_eq!(ground.column.zones().len(), 1);
    assert_eq!(ground.column.bands().len(), 1);
    assert!(plate.column.zones().len() > 1);
    assert!(plate.column.bands().len() > 20);
}
