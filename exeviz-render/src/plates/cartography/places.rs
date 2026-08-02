//! What the survey found: provinces (sections), settlements (functions),
//! roads (call edges) and ports (imported libraries) — design §7.10's mark
//! table, everything in it that is a *place* rather than a *line of relief*.
//!
//! Every selection here has a total order and a §12.3 cap, and both are stated
//! at the cap rather than at the call site, because §12.3's row is the
//! contract: "settlements ≤ 4,096 by rank; roads ≤ 8,192 by (`count` desc,
//! `from` asc, `to` asc); trade routes 12; ports ≤ 64".

use exeviz_core::features::{CallTarget, Features, SectionKind};

use crate::address::AddressMap;
use crate::field::contour::{self, Curve};
use crate::field::noise::Noise;

use super::field::Terrain;
use super::ink;
use super::paint::TintField;

/// Resolution of the section-ownership grid.
///
/// 384² over the sheet is 5.3 px per cell at 2048², which is finer than the
/// dot-dash border drawn on top of it and coarse enough that the ownership
/// walk — one `advect` and one binary search per cell — stays inside the
/// plate's `Fast` budget.
pub(super) const TERRITORY_GRID: usize = 384;

/// Largest number of provinces that get an inked border and a name.
///
/// Not a §12.3 cap: it is a legibility floor on a *fixed-population* family
/// (§7.2.3 — one province per section, and the schema caps sections at 4,096
/// long before this binds). Fourteen names is what the sheet can set without
/// them colliding into a hedge; the sections past it are still washed and
/// still surveyed, they just do not get a border.
pub(super) const MAX_TERRITORIES: usize = 14;

/// Smallest share of the sheet a province must own before its border is drawn,
/// in ownership cells.
const MIN_TERRITORY_CELLS: u32 = 40;

/// …and of land, before it gets a name: a province that is entirely under
/// water has nowhere to put one.
const MIN_TERRITORY_LAND: u32 = 25;

/// The address under every cell of the [`TERRITORY_GRID`], computed once.
///
/// Two passes need it — the provinces and the unsurveyed blank — and the
/// lookup is the plate's most expensive single operation: one flow advection
/// per cell, eight midpoint steps of three octaves each. Computing it twice
/// cost 16% of a render for no difference in the result, which is the kind of
/// thing that is invisible in a picture and obvious in a profile.
#[derive(Debug)]
pub(super) struct Addresses {
    /// Cells per side.
    pub(super) side: usize,
    /// The file offset under each cell.
    offsets: Vec<u64>,
    /// Is the cell inside the address square at all (§7.10's `DOMAIN`)?
    inside: Vec<bool>,
}

impl Addresses {
    /// Walk the grid once.
    pub(super) fn build(terrain: &Terrain) -> Self {
        let side = TERRITORY_GRID;
        let mut offsets = vec![0_u64; side * side];
        let mut inside = vec![false; side * side];
        for gy in 0..side {
            for gx in 0..side {
                #[allow(clippy::cast_precision_loss)]
                let u = (gx as f64 + 0.5) / side as f64;
                #[allow(clippy::cast_precision_loss)]
                let v = (gy as f64 + 0.5) / side as f64;
                let (qx, qy) = terrain.domain_at(u, v);
                if (0.0..1.0).contains(&qx) && (0.0..1.0).contains(&qy) {
                    inside[gy * side + gx] = true;
                    offsets[gy * side + gx] = terrain.offset_in_domain(qx, qy);
                }
            }
        }
        Addresses {
            side,
            offsets,
            inside,
        }
    }

    /// The file offset under a cell, or `None` where the cell holds no bytes.
    pub(super) fn at(&self, gx: usize, gy: usize) -> Option<u64> {
        let index = gy * self.side + gx;
        self.inside
            .get(index)
            .copied()
            .unwrap_or(false)
            .then(|| self.offsets[index])
    }
}

/// One section, as a province of the map.
#[derive(Debug, Clone)]
pub(super) struct Territory {
    /// Display name, e.g. `TEXT`.
    pub(super) name: String,
    /// Border curves, smoothed, in unit coordinates.
    pub(super) curves: Vec<Curve>,
    /// Where its name is set.
    pub(super) label_at: (f64, f64),
    /// Fraction of the sheet the province covers.
    pub(super) area: f64,
}

/// Pale wash for a section kind — a hand-tinted engraving, not a key.
///
/// Authored (§7.2.5), and deliberately *pale*: these are washes laid inside a
/// border and read against each other rather than against a legend, so they
/// are separated by hue and barely at all by lightness.
pub(super) fn kind_tint(kind: SectionKind) -> [f32; 3] {
    match kind {
        SectionKind::Code => [0.836, 0.706, 0.470],
        SectionKind::Rodata => [0.640, 0.720, 0.520],
        SectionKind::Data => [0.870, 0.760, 0.420],
        SectionKind::Bss => [0.760, 0.760, 0.740],
        SectionKind::ImportTable => [0.836, 0.580, 0.540],
        SectionKind::ExportTable => [0.860, 0.640, 0.520],
        SectionKind::Relocations => [0.590, 0.690, 0.780],
        SectionKind::Resources => [0.700, 0.610, 0.780],
        SectionKind::DebugInfo => [0.740, 0.720, 0.680],
        SectionKind::Symbols => [0.560, 0.740, 0.700],
        SectionKind::Strings => [0.640, 0.780, 0.560],
        SectionKind::Header => [0.680, 0.680, 0.760],
        SectionKind::Other => [0.780, 0.750, 0.690],
    }
}

/// Province borders plus the wash field, both from one ownership grid.
///
/// §7.10: "the owning section washed as a band **inside** its own border,
/// which is what 18th-century hand-tinted county maps do and is far less
/// muddy than a flat fill".
pub(super) fn territories(
    features: &Features,
    terrain: &Terrain,
    addresses: &Addresses,
) -> (Vec<Territory>, TintField) {
    let side = TERRITORY_GRID;
    let mut owner = vec![u16::MAX; side * side];
    let mut tint = TintField::new(side);

    // File ranges, sorted, so a point's owner is one binary search.
    let mut ranges: Vec<(u64, u64, usize)> = features
        .container
        .sections
        .iter()
        .enumerate()
        .filter(|(_, section)| section.file_size > 0)
        .map(|(position, section)| {
            (
                section.file_off,
                section.file_off.saturating_add(section.file_size),
                position,
            )
        })
        .collect();
    ranges.sort_unstable();

    let count = features.container.sections.len();
    let mut counts = vec![0_u32; count];
    let mut land_counts = vec![0_u32; count];
    let mut sums = vec![(0.0_f64, 0.0_f64); count];

    for gy in 0..side {
        for gx in 0..side {
            #[allow(clippy::cast_precision_loss)]
            let u = (gx as f64 + 0.5) / side as f64;
            #[allow(clippy::cast_precision_loss)]
            let v = (gy as f64 + 0.5) / side as f64;
            let Some(offset) = addresses.at(gx, gy) else {
                continue;
            };
            let Some(position) = owner_of(&ranges, offset) else {
                continue;
            };
            #[allow(clippy::cast_possible_truncation)]
            {
                owner[gy * side + gx] = position as u16;
            }
            counts[position] += 1;
            if terrain.is_land(u, v) {
                land_counts[position] += 1;
                sums[position].0 += u;
                sums[position].1 += v;
            }
        }
    }

    // The band inside the border: distance from the ownership boundary,
    // blurred, so the wash is strong at the line and fades into the interior.
    let mut edge = super::field::ScalarField::new(side);
    for gy in 0..side {
        for gx in 0..side {
            let here = owner[gy * side + gx];
            if here == u16::MAX {
                continue;
            }
            let differs = [(1_i32, 0_i32), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .any(|(dx, dy)| {
                    #[allow(clippy::cast_possible_wrap, clippy::cast_possible_truncation)]
                    let nx = gx as i32 + dx;
                    #[allow(clippy::cast_possible_wrap, clippy::cast_possible_truncation)]
                    let ny = gy as i32 + dy;
                    #[allow(clippy::cast_possible_wrap, clippy::cast_possible_truncation)]
                    if nx < 0 || ny < 0 || nx >= side as i32 || ny >= side as i32 {
                        return true;
                    }
                    #[allow(clippy::cast_sign_loss)]
                    let neighbour = owner[ny as usize * side + nx as usize];
                    neighbour != here
                });
            if differs {
                edge.set(gx, gy, 1.0);
            }
        }
    }
    edge.blur(7);
    let peak = edge
        .values
        .iter()
        .copied()
        .fold(0.0_f32, f32::max)
        .max(1e-6);
    for gy in 0..side {
        for gx in 0..side {
            let here = owner[gy * side + gx];
            if here == u16::MAX {
                continue;
            }
            let kind = features.container.sections[here as usize].kind;
            #[allow(clippy::cast_precision_loss)]
            let u = (gx as f64 + 0.5) / side as f64;
            #[allow(clippy::cast_precision_loss)]
            let v = (gy as f64 + 0.5) / side as f64;
            let band = (f64::from(edge.values[gy * side + gx] / peak) * 2.6).clamp(0.0, 1.0);
            let weight = 0.20 + 0.80 * band;
            // At sea the wash is a quarter strength: a province that runs into
            // the water should tint the shallows, not paint them.
            let weight = if terrain.is_land(u, v) {
                weight
            } else {
                weight * 0.25
            };
            #[allow(clippy::cast_possible_truncation)]
            tint.set(gx, gy, kind_tint(kind), weight as f32);
        }
    }
    tint.blur(2);

    // The biggest provinces get an inked border and a name.
    let mut order: Vec<usize> = (0..counts.len())
        .filter(|index| counts[*index] > MIN_TERRITORY_CELLS)
        .collect();
    order.sort_unstable_by(|a, b| counts[*b].cmp(&counts[*a]).then_with(|| a.cmp(b)));
    order.truncate(MAX_TERRITORIES);

    let mut out = Vec::new();
    for position in order {
        let mut mask = vec![0.0_f32; side * side];
        for (index, value) in owner.iter().enumerate() {
            mask[index] = f32::from(u8::from(usize::from(*value) == position));
        }
        super::field::blur(&mut mask, side, 3);
        let curves: Vec<Curve> = contour::traced_and_smoothed(&mask, side, 0.5, 2, 0.035);
        if curves.is_empty() || land_counts[position] < MIN_TERRITORY_LAND {
            continue;
        }
        let count = land_counts[position].max(1);
        let label_at = (
            sums[position].0 / f64::from(count),
            sums[position].1 / f64::from(count),
        );
        let section = &features.container.sections[position];
        out.push(Territory {
            name: display_name(&section.name),
            curves,
            label_at,
            #[allow(clippy::cast_precision_loss)]
            area: f64::from(counts[position]) / (side * side) as f64,
        });
    }
    (out, tint)
}

fn owner_of(ranges: &[(u64, u64, usize)], offset: u64) -> Option<usize> {
    let index = ranges.partition_point(|(start, _, _)| *start <= offset);
    let candidate = index.checked_sub(1)?;
    let (start, end, position) = ranges[candidate];
    (offset >= start && offset < end).then_some(position)
}

fn display_name(name: &str) -> String {
    let transliterated = crate::png::transliterate_latin1(name);
    let trimmed = transliterated
        .trim_start_matches('.')
        .trim_start_matches('_');
    let text = if trimmed.is_empty() {
        transliterated.as_str()
    } else {
        trimmed
    };
    ink::caps(text)
}

// ---------------------------------------------------------------------------
// Settlements
// ---------------------------------------------------------------------------

/// §12.3: **settlements ≤ 4,096 by rank**.
pub(super) const MAX_SETTLEMENTS: usize = 4_096;

/// The cap's name in `exeviz:caps` (§7.4.4, §7.10's Caps line).
pub(super) const CAP_TOWNS: &str = "carto_towns";

/// §7.10's settlement rank: `log2(1+instr_count) + 0.75·log2(1+cyclomatic) +
/// 0.55·log2(1+callers_in)`.
///
/// The two weights are constants rather than literals inside the expression
/// because they are §7.10's and nothing else in the tree would notice one
/// moving:
/// `the_settlement_rank_weighs_complexity_and_callers_as_the_design_says`
/// drives a pair of functions whose order flips when they do.
pub(super) const RANK_CYCLOMATIC: f64 = 0.75;

/// …and the weight on `callers_in`.
pub(super) const RANK_CALLERS: f64 = 0.55;

/// One function's rank under §7.10's formula.
pub(super) fn rank_of(instr_count: u32, cyclomatic: u32, callers_in: u32) -> f64 {
    libm::log2(1.0 + f64::from(instr_count))
        + RANK_CYCLOMATIC * libm::log2(1.0 + f64::from(cyclomatic))
        + RANK_CALLERS * libm::log2(1.0 + f64::from(callers_in))
}

/// Rank fractions the four settlement tiers change at: city, town, village.
///
/// A **rank** ladder rather than a threshold on the score, for §7.2.3's
/// reason: the score's distribution moves with the subject, and a fixed
/// threshold would give `ls` no cities and `bat` four hundred. The top mark is
/// always the highest-ranked function, so every sheet has exactly one place a
/// reader looks first.
pub(super) const TIER_FRACTIONS: [f64; 3] = [0.012, 0.06, 0.22];

/// One function, as a place on the map.
#[derive(Debug, Clone)]
pub(super) struct Settlement {
    /// Position of the function's first byte on the sheet.
    pub(super) at: (f64, f64),
    /// Index into `Features::code::functions`.
    pub(super) function: usize,
    /// 0 hamlet, 1 village, 2 town, 3 city.
    pub(super) tier: u8,
    /// Symbol name, when the binary carried one.
    pub(super) name: Option<String>,
    /// Discovered in the canonical phase (§4.4.2); phase-2 places are drawn at
    /// 45% ink (§4.4.3, §7.10).
    pub(super) certain: bool,
}

/// Every function with file-backed bytes, as a settlement, largest first.
///
/// §7.10's rank: `log2(1+instr_count) + 0.75·log2(1+cyclomatic) +
/// 0.55·log2(1+callers_in)`. Returns the settlements and whether the §12.3
/// cap bound.
pub(super) fn settlements(
    features: &Features,
    terrain: &Terrain,
    address: &AddressMap,
) -> (Vec<Settlement>, bool) {
    let mut scored: Vec<(f64, usize)> = features
        .code
        .functions
        .iter()
        .enumerate()
        .map(|(position, function)| {
            (
                rank_of(
                    function.instr_count,
                    function.cyclomatic,
                    function.callers_in,
                ),
                position,
            )
        })
        .collect();
    // A total order: score desc, then the function's own index, so the cap is
    // a deterministic event and not a scheduler-dependent one (§10.10).
    scored.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let capped = scored.len() > MAX_SETTLEMENTS;
    scored.truncate(MAX_SETTLEMENTS);

    let mut out = Vec::with_capacity(scored.len());
    let drawn = scored.len().max(1);
    for (rank, (_score, position)) in scored.iter().copied().enumerate() {
        let function = &features.code.functions[position];
        let Some(offset) = address.file_off(function.entry_va) else {
            continue;
        };
        let (u, v) = terrain.place(offset);
        let (u, v) = terrain.ashore(u, v, 40);
        #[allow(clippy::cast_precision_loss)]
        let fraction = rank as f64 / drawn as f64;
        let tier = if rank == 0 || fraction < TIER_FRACTIONS[0] {
            3
        } else if fraction < TIER_FRACTIONS[1] {
            2
        } else if fraction < TIER_FRACTIONS[2] {
            1
        } else {
            0
        };
        out.push(Settlement {
            at: (u, v),
            function: position,
            tier,
            name: function.name.clone(),
            certain: function.fingerprint_member,
        });
    }
    (out, capped)
}

// ---------------------------------------------------------------------------
// Roads
// ---------------------------------------------------------------------------

/// §12.3: **roads ≤ 8,192 by (`count` desc, `from` asc, `to` asc)**.
pub(super) const MAX_ROADS: usize = 8_192;

/// The cap's name in `exeviz:caps`.
pub(super) const CAP_ROADS: &str = "carto_roads";

/// §12.3: **trade routes 12** — "the 12 heaviest long hauls, pecked, bowed,
/// ashore only".
pub(super) const MAX_TRADE_ROUTES: usize = 12;

/// The cap's name in `exeviz:caps` (§7.4.4; §12.3's row order puts the trade
/// routes third).
pub(super) const CAP_ROUTES: &str = "carto_routes";

/// Largest number of sea lanes drawn.
///
/// Not a §12.3 cap. A lane is a line across open water and the water is a
/// fixed share of the sheet, so past a few dozen they read as hatching rather
/// than as trade; `the_legibility_bounds_are_bounded_and_measured` reports
/// where the subjects actually sit, and
/// `cartography_corpus`'s `the_legibility_bounds_binding_rate_over_the_corpus`
/// gives the per-fixture rows.
pub(super) const MAX_SEA_LANES: usize = 38;

/// §7.10: "heaviest **4%** double-ruled as trunk roads".
pub(super) const TRUNK_FRACTION: f64 = 0.04;

/// Least traffic a road may have and still be a trunk road, whatever the 4%
/// says. On a sheet where every edge is a single call, "the heaviest 4%" is
/// three calls and a double rule means nothing.
const TRUNK_FLOOR: u32 = 3;

/// Smallest and largest bow a road's course may take, as a fraction of its own
/// span.
///
/// The floor is the load-bearing half and it is §7.10's third recorded
/// failure: "**Straight lines betray the machine**… long call edges drawn
/// straight read as construction lines". The prototype drew the bow as
/// `0.16 · signed noise`, which is *zero* for every road whose draw landed
/// near the middle — and a hub function with forty callees then radiated forty
/// straight lines from one point, which at 1:1 on `bat` reads as a scratch fan
/// rather than as a road network. Signing a floored magnitude keeps the
/// direction random and the curvature real.
const BOW: (f64, f64) = (0.06, 0.20);

/// §7.2.3's subject gauge for this plate: **road reach `3.2/√n`**, so "a
/// parish lane means the same thing on a 327-function sheet and a 4,265-
/// function one".
pub(super) const REACH_GAUGE: f64 = 3.2;

/// The gauge's floor and ceiling, as fractions of the sheet.
pub(super) const REACH_BOUNDS: (f64, f64) = (0.055, 0.30);

/// One call relation, as a road between two settlements.
#[derive(Debug, Clone)]
pub(super) struct Road {
    /// Bowed course, in unit coordinates.
    pub(super) points: Vec<(f64, f64)>,
    /// Aggregated call sites.
    pub(super) traffic: u32,
    /// One of the heaviest routes, drawn as a double line?
    pub(super) trunk: bool,
    /// A long haul across the country rather than a parish lane.
    pub(super) trade: bool,
    /// A sea lane to a port: drawn only where it is actually at sea.
    pub(super) lane: bool,
}

/// The reach that separates a parish lane from a long haul, on a sheet with
/// `n` settlements (§7.2.3).
pub(super) fn reach_for(settlements: usize) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let n = settlements.max(4) as f64;
    (REACH_GAUGE / n.sqrt()).clamp(REACH_BOUNDS.0, REACH_BOUNDS.1)
}

/// What one call to [`roads`] produced: the courses, and which of §12.3's two
/// road-shaped caps bound.
///
/// A struct rather than a tuple because the two caps are reported separately
/// (§7.4.4) and a `(Vec, bool, bool, usize)` at the call site is a place to
/// swap two booleans.
#[derive(Debug)]
pub(super) struct Roads {
    /// Every course, local roads first and then the long hauls.
    pub(super) courses: Vec<Road>,
    /// Did the 8,192-road cap bind?
    pub(super) roads_capped: bool,
    /// Did the 12-trade-route cap bind?
    pub(super) routes_capped: bool,
    /// How many long hauls the data offered before that cap.
    pub(super) route_candidates: usize,
}

/// Roads between drawn settlements, heaviest first.
pub(super) fn roads(features: &Features, settlements: &[Settlement], noise: Noise) -> Roads {
    // function index → settlement
    let mut lookup: Vec<(u32, usize)> = settlements
        .iter()
        .enumerate()
        .map(|(index, settlement)| {
            #[allow(clippy::cast_possible_truncation)]
            (settlement.function as u32, index)
        })
        .collect();
    lookup.sort_unstable();

    let find = |function: u32| -> Option<usize> {
        let index = lookup.partition_point(|(key, _)| *key < function);
        lookup
            .get(index)
            .filter(|(key, _)| *key == function)
            .map(|(_, value)| *value)
    };

    let reach = reach_for(settlements.len());
    let mut local: Vec<(u32, u32, u32, usize, usize)> = Vec::new();
    let mut haul: Vec<(u32, u32, u32, usize, usize)> = Vec::new();
    for edge in &features.code.call_edges {
        let CallTarget::Function(to) = edge.to else {
            continue;
        };
        let (Some(from_index), Some(to_index)) = (
            find_position(features, edge.from).and_then(|position| {
                #[allow(clippy::cast_possible_truncation)]
                find(position as u32)
            }),
            find_position(features, to).and_then(|position| {
                #[allow(clippy::cast_possible_truncation)]
                find(position as u32)
            }),
        ) else {
            continue;
        };
        if from_index == to_index {
            continue;
        }
        let a = settlements[from_index].at;
        let b = settlements[to_index].at;
        let span = ((a.0 - b.0) * (a.0 - b.0) + (a.1 - b.1) * (a.1 - b.1)).sqrt();
        if span < 0.0015 {
            continue;
        }
        // A lane between two hamlets is noise at this scale; a road on the
        // sheet joins places the sheet actually shows.
        if settlements[from_index].tier == 0 && settlements[to_index].tier == 0 {
            continue;
        }
        // §12.3's selection order, carried as a key: (`count` desc, `from`
        // asc, `to` asc). The two function indices are the sort key and the
        // two settlement indices are the payload.
        let key = (
            edge.count,
            edge.from,
            target_index(to),
            from_index,
            to_index,
        );
        if span <= reach {
            local.push(key);
        } else {
            haul.push(key);
        }
    }
    let by_traffic = |a: &(u32, u32, u32, usize, usize), b: &(u32, u32, u32, usize, usize)| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    };
    local.sort_unstable_by(by_traffic);
    let roads_capped = local.len() > MAX_ROADS;
    local.truncate(MAX_ROADS);
    haul.sort_unstable_by(by_traffic);
    let route_candidates = haul.len();
    let routes_capped = haul.len() > MAX_TRADE_ROUTES;
    haul.truncate(MAX_TRADE_ROUTES);

    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let trunk_at = (local.len() as f64 * TRUNK_FRACTION) as usize;
    let trunk_cut = local
        .get(trunk_at)
        .map_or(u32::MAX, |entry| entry.0)
        .max(TRUNK_FLOOR);

    let mut out = Vec::with_capacity(local.len() + haul.len());
    for (index, (traffic, _, _, from, to)) in local.iter().copied().enumerate() {
        let a = settlements[from].at;
        let b = settlements[to].at;
        #[allow(clippy::cast_precision_loss)]
        let bow = bow_for(noise.signed(index as f64 * 0.37, 4.1));
        out.push(Road {
            points: bowed(a, b, bow),
            traffic,
            trunk: traffic >= trunk_cut,
            trade: false,
            lane: false,
        });
    }
    for (index, (traffic, _, _, from, to)) in haul.iter().copied().enumerate() {
        let a = settlements[from].at;
        let b = settlements[to].at;
        #[allow(clippy::cast_precision_loss)]
        let bow = bow_for(noise.signed(index as f64 * 1.91 + 17.0, 9.4));
        out.push(Road {
            points: bowed(a, b, bow),
            traffic,
            trunk: false,
            trade: true,
            lane: false,
        });
    }
    Roads {
        courses: out,
        roads_capped,
        routes_capped,
        route_candidates,
    }
}

/// The sort key half of a call target: only `Function` edges become roads, so
/// this is the callee's index.
fn target_index(to: u32) -> u32 {
    to
}

/// `Function::index` is the sidecar's own index and functions are stored in
/// that order, so the position is the index when it is in range.
fn find_position(features: &Features, index: u32) -> Option<usize> {
    let position = index as usize;
    features
        .code
        .functions
        .get(position)
        .filter(|function| function.index == index)
        .map(|_| position)
}

/// A signed bow with a floored magnitude: the sign is the draw's, the size is
/// [`BOW`]'s band. No road on the sheet is straight.
fn bow_for(draw: f64) -> f64 {
    let magnitude = BOW.0 + (BOW.1 - BOW.0) * draw.abs().clamp(0.0, 1.0);
    if draw < 0.0 {
        -magnitude
    } else {
        magnitude
    }
}

/// A quadratic bow between two points, flattened into a short polyline.
///
/// §7.10: "long call edges drawn straight read as construction lines", so no
/// road on the sheet is a straight segment.
fn bowed(a: (f64, f64), b: (f64, f64), bow: f64) -> Vec<(f64, f64)> {
    let mid = ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let control = (mid.0 - dy * bow, mid.1 + dx * bow);
    let steps = 26;
    (0..=steps)
        .map(|step| {
            let t = f64::from(step) / f64::from(steps);
            let inv = 1.0 - t;
            (
                inv * inv * a.0 + 2.0 * inv * t * control.0 + t * t * b.0,
                inv * inv * a.1 + 2.0 * inv * t * control.1 + t * t * b.1,
            )
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Ports
// ---------------------------------------------------------------------------

/// §12.3: **ports ≤ 64**, one per imported library.
pub(super) const MAX_PORTS: usize = 64;

/// The cap's name in `exeviz:caps` (§12.3's row order puts the ports fourth).
pub(super) const CAP_PORTS: &str = "carto_ports";

/// One imported library, as a harbour on the coast.
#[derive(Debug, Clone)]
pub(super) struct Port {
    /// Where the harbour mark is drawn.
    pub(super) at: (f64, f64),
    /// Library name.
    pub(super) name: String,
    /// Total call sites into the library — §12.3's selection key, kept on the
    /// mark so `ports_are_chosen_by_traffic_and_named_by_their_library` can
    /// read the order back off the result rather than re-deriving it. The
    /// sheet draws every harbour the same size: a port is a *place*, and
    /// scaling it by traffic would make two libraries' harbours differ by
    /// something the map has no key for.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) traffic: u32,
}

/// Harbours for the busiest libraries, each snapped to the nearest **open**
/// coast (§7.10).
///
/// Returns the ports, whether the 64-port cap bound, and how many libraries
/// were offered — the last so the cap's headroom is measurable without
/// re-deriving the grouping.
pub(super) fn ports(
    features: &Features,
    terrain: &Terrain,
    address: &AddressMap,
    coast: &[Curve],
) -> (Vec<Port>, bool, usize) {
    if coast.is_empty() {
        return (Vec::new(), false, 0);
    }
    // library → (traffic, summed thunk position, thunk count)
    let mut libraries: Vec<(String, u32, f64, f64, u32)> = Vec::new();
    for import in &features.container.imports {
        let name = library_of(&import.library);
        let position = index_of(&mut libraries, name);
        libraries[position].1 = libraries[position].1.saturating_add(import.call_count);
    }
    for thunk in &features.code.thunks {
        let Some(import) = features.container.imports.get(thunk.import as usize) else {
            continue;
        };
        let name = library_of(&import.library);
        let position = index_of(&mut libraries, name);
        let Some(offset) = address.file_off(thunk.va) else {
            continue;
        };
        let (u, v) = terrain.place(offset);
        libraries[position].2 += u;
        libraries[position].3 += v;
        libraries[position].4 += 1;
    }

    let offered = libraries.len();
    let mut order: Vec<usize> = (0..libraries.len()).collect();
    // (`call_count` desc, library asc) — a total order over a set of strings.
    order.sort_unstable_by(|a, b| {
        libraries[*b]
            .1
            .cmp(&libraries[*a].1)
            .then_with(|| libraries[*a].0.cmp(&libraries[*b].0))
    });
    let capped = order.len() > MAX_PORTS;
    order.truncate(MAX_PORTS);

    let mut out = Vec::new();
    for position in order {
        let (name, traffic, sum_u, sum_v, count) = &libraries[position];
        // A library whose thunks are all unmapped has no position on the
        // sheet, and inventing one would be §7.2.3 tier 3's forbidden move:
        // the harbour is simply not drawn. This is also the byte-tier
        // degradation (§9.2), where there are no thunks at all.
        if *count == 0 {
            continue;
        }
        let anchor = (sum_u / f64::from(*count), sum_v / f64::from(*count));
        let Some(at) = nearest_shore(coast, anchor) else {
            continue;
        };
        out.push(Port {
            at,
            name: name.clone(),
            traffic: *traffic,
        });
    }
    (out, capped, offered)
}

/// Calls into an imported library are trade with a port: a fine sea lane from
/// the calling town to the harbour it deals with (§7.10's sea lanes).
pub(super) fn sea_routes(
    features: &Features,
    settlements: &[Settlement],
    ports: &[Port],
    noise: Noise,
) -> Vec<Road> {
    if ports.is_empty() {
        return Vec::new();
    }
    let mut lookup: Vec<(u32, usize)> = settlements
        .iter()
        .enumerate()
        .map(|(index, settlement)| {
            #[allow(clippy::cast_possible_truncation)]
            (settlement.function as u32, index)
        })
        .collect();
    lookup.sort_unstable();

    let port_of =
        |library: &str| -> Option<usize> { ports.iter().position(|port| port.name == library) };

    let mut lanes: Vec<(u32, usize, usize)> = Vec::new();
    for edge in &features.code.call_edges {
        let CallTarget::Import(import_index) = edge.to else {
            continue;
        };
        let Some(import) = features.container.imports.get(import_index as usize) else {
            continue;
        };
        let library = library_of(&import.library);
        let (Some(port), Some(from)) = (port_of(library), {
            let position = lookup.partition_point(|(key, _)| *key < edge.from);
            lookup
                .get(position)
                .filter(|(key, _)| *key == edge.from)
                .map(|(_, value)| *value)
        }) else {
            continue;
        };
        lanes.push((edge.count, from, port));
    }
    lanes.sort_unstable_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    lanes.dedup_by(|a, b| a.1 == b.1 && a.2 == b.2);
    lanes.truncate(MAX_SEA_LANES);

    lanes
        .iter()
        .enumerate()
        .map(|(index, (traffic, from, port))| {
            let a = settlements[*from].at;
            let b = ports[*port].at;
            #[allow(clippy::cast_precision_loss)]
            let bow = 1.2 * bow_for(noise.signed(index as f64 * 0.77 + 3.0, 21.0));
            Road {
                points: bowed(a, b, bow),
                traffic: *traffic,
                trunk: false,
                trade: true,
                lane: true,
            }
        })
        .collect()
}

/// An import's library, with the schema's empty-library case named rather than
/// blank — a PE import with no DLL recorded is still trade with *somewhere*.
fn library_of(library: &str) -> &str {
    if library.is_empty() {
        "unresolved"
    } else {
        library
    }
}

fn index_of(libraries: &mut Vec<(String, u32, f64, f64, u32)>, name: &str) -> usize {
    if let Some(position) = libraries.iter().position(|entry| entry.0 == name) {
        position
    } else {
        libraries.push((name.to_owned(), 0, 0.0, 0.0, 0));
        libraries.len() - 1
    }
}

/// The nearest point of the **open** coast (§7.10): harbours belong on the
/// mainland's shore, not on a tarn, so only shorelines of a decent length are
/// candidates.
fn nearest_shore(coast: &[Curve], from: (f64, f64)) -> Option<(f64, f64)> {
    let longest = coast
        .iter()
        .map(Curve::length)
        .fold(0.0_f64, f64::max)
        .max(1e-9);
    let mut best: Option<(f64, (f64, f64))> = None;
    for curve in coast.iter().filter(|curve| curve.length() > longest * 0.55) {
        for point in curve.points.iter().step_by(3) {
            let dx = f64::from(point.0) - from.0;
            let dy = f64::from(point.1) - from.1;
            let distance = dx * dx + dy * dy;
            if best.is_none_or(|(current, _)| distance < current) {
                best = Some((distance, (f64::from(point.0), f64::from(point.1))));
            }
        }
    }
    best.map(|(_, point)| point)
}
