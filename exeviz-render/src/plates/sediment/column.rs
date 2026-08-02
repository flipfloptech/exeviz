//! The stratigraphic column — design §7.7 stage 2: the file read as a
//! deposition sequence.
//!
//! > File offset 0 is the cavity wall; EOF is the last thing to crystallise.
//! > One monotone offset→depth map, segmented three ways.
//!
//! **Nothing in this module is seeded.** Zones, levels and bands are a pure
//! function of `Features` and the level budget, which is what §7.7's "each a
//! physical process whose parameters — and only whose parameters — come from
//! `Features`" asks for and what makes the whole column testable without
//! rendering a pixel. (`archive/proto-sediment` carried two seeded jitters
//! here — ±14 nm on a band's retardation and ±20% on its grain spacing —
//! neither of which is in §7.7's driver table; §7.7 wins and both are gone.
//! See [`super`]'s prototype table.)
//!
//! # The three segmentations
//!
//! * **Zones** — merged sections, at most [`MAX_ZONES`], each given depth
//!   thickness ∝ `bytes^`[`THICKNESS_EXPONENT`]. Crystals never cross a zone
//!   boundary, which is what makes a section boundary an *unconformity*.
//! * **Levels** — the column resampled at roughly one level per pixel of
//!   radial depth, each carrying `EntropyCurve::mean_q` over its byte range,
//!   the dominant `ByteClass` from a walk of the RLE class map, and that
//!   class's share.
//! * **Bands** — a change-point segmentation of the levels, so band thickness
//!   is irregular *because the file is*.

use exeviz_core::features::{ByteClass, Features, SectionKind};

/// §12.3's reportable cap: **11 zones**.
pub const MAX_ZONES: usize = 11;

/// §12.3's selection order for that cap, spelled once so the test and the
/// implementation quote the same sentence.
pub const ZONE_SELECTION_ORDER: &str = "(section bytes desc, index asc)";

/// §7.7's deliberate reparameterisation of depth thickness: `bytes^0.62`.
///
/// > a deliberate reparameterisation, because linear thickness gives 70% of
/// > the radius to `.text` and crushes twenty other sections into a rim frill.
///
/// The exponent is a monotone map, so it preserves the order and the relative
/// rank of the sections; what it changes is how much of the *radius* the
/// largest one is allowed to own. §7.7's "70%" is a claim about real subjects
/// at the linear exponent, and
/// `the_thickness_exponent_gives_the_rim_its_radius_back_on_every_fixture`
/// measures it on the corpus rather than repeating it.
pub const THICKNESS_EXPONENT: f64 = 0.62;

/// A section thinner than `file_size / 60` merges into its predecessor (§7.7).
pub const MIN_ZONE_DIVISOR: u64 = 60;

/// Floor on that threshold, in bytes, so a tiny file does not merge every
/// section into one zone through integer division.
pub const MIN_ZONE_FLOOR: u64 = 64;

/// Longest a band may run before it is cut, in levels (§7.7: "or after 11
/// levels").
pub const MAX_BAND_LEVELS: usize = 11;

/// The entropy step that starts a new band, in quanta (§7.7: "an entropy step
/// > 44 (0.086 bit)").
pub const BAND_ENTROPY_STEP_Q: i32 = 44;

/// Half-width of the detrending window, in levels (§7.7: "±26-level moving
/// average").
pub const DETREND_HALF: usize = 26;

/// Floor on the entropy curve's own MAD, in quanta, so a perfectly flat file
/// detrends to zero rather than to noise divided by noise.
pub const DETREND_MAD_FLOOR: f64 = 6.0;

/// Width of the detrending's own scale, in MADs: the deviation is divided by
/// `1.6 × MAD` before it is clamped to ±1.
pub const DETREND_WIDTH: f64 = 1.6;

/// The retardation a byte class is measured against for §7.7's "±0.16 × its
/// offset from neutral", in nanometres.
pub const NEUTRAL_GAMMA_NM: f64 = 520.0;

/// §7.7's Γ driver 2: **zone mean entropy, ±85 nm**, written as the full swing.
pub const ZONE_ENTROPY_SWING_NM: f64 = 170.0;

/// §7.7's Γ driver 3: **within-zone entropy rank, ±33 nm**, as the full swing.
pub const ZONE_RANK_SWING_NM: f64 = 66.0;

/// §7.7's Γ driver 4: **the band's own byte class, ±0.16 × its offset from
/// neutral**.
pub const CLASS_GAMMA_WEIGHT: f64 = 0.16;

/// §7.7's Γ driver 5, the constant term: **±(62 − 258·spread) nm**.
pub const RHYTHM_BASE_NM: f64 = 62.0;

/// §7.7's Γ driver 5, the spread term.
pub const RHYTHM_SPREAD_NM: f64 = 258.0;

/// Lowest retardation a band may carry, in nanometres — below this a band is
/// black rather than a mineral.
pub const GAMMA_FLOOR_NM: f64 = 45.0;

/// Highest retardation a band may carry, in nanometres, inside the chart's
/// [`MAX_GAMMA_NM`](super::optics::MAX_GAMMA_NM).
pub const GAMMA_CEIL_NM: f64 = 3_100.0;

/// The entropy quantum [`Column::blank`] holds every level at: the one
/// [`entropy_norm`] maps to exactly 0.5, which is 5.5 bits.
pub const BLANK_ENTROPY_Q: u16 = 2_816;

/// The byte class [`Column::blank`] holds every level at — the schema's own
/// default for a mapped, unclassified byte.
pub const BLANK_CLASS: ByteClass = ByteClass::Data;

/// One resampled slice of the file.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Level {
    /// `EntropyCurve::mean_q` over this slice's byte range.
    pub entropy_q: u16,
    /// The dominant byte class over the slice, from a walk of the RLE map.
    pub class: ByteClass,
    /// Which zone the slice belongs to.
    pub zone: u16,
    /// Share of the slice held by its dominant class. A pure slice is one
    /// mineral; a mixed one carries accessory species.
    pub purity: f64,
}

/// A merged run of sections; grains terminate at its edges.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Zone {
    /// The kind the zone inherited — its own, or the largest contributor's.
    pub kind: SectionKind,
    /// First file offset.
    pub start: u64,
    /// One past the last file offset.
    pub end: u64,
    /// The section-table index that named this zone, which is the tie-break
    /// half of [`ZONE_SELECTION_ORDER`].
    pub order: u32,
    /// The file size of the **section that named the zone** — the largest
    /// contributor. This is the sort key of [`ZONE_SELECTION_ORDER`], and it
    /// is deliberately not [`Zone::bytes`]: a zone's span includes whatever
    /// merged into it and whatever unmapped file follows it, and §12.3 says
    /// *section* bytes.
    pub named_bytes: u64,
    /// First level, inclusive.
    pub level0: u32,
    /// Last level, exclusive.
    pub level1: u32,
}

impl Zone {
    /// File bytes in the zone — the sort key of [`ZONE_SELECTION_ORDER`].
    #[must_use]
    pub fn bytes(self) -> u64 {
        self.end.saturating_sub(self.start)
    }
}

/// The five §7.7 Γ drivers a band resolves, kept apart so each one's amplitude
/// can be asserted against the table in §7.7 rather than inferred from a sum.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GammaTerms {
    /// §7.7 driver 1: the zone's mineral, from its section kind.
    pub kind: f64,
    /// §7.7 driver 2: zone mean entropy, ±85 nm.
    pub zone_entropy: f64,
    /// §7.7 driver 3: within-zone entropy rank, ±33 nm.
    pub rank: f64,
    /// §7.7 driver 4: the band's own byte class, ±0.16 × its offset from
    /// neutral.
    pub class: f64,
    /// §7.7 driver 5: the detrended entropy rhythm, ±(62 − 258·spread) nm.
    pub rhythm: f64,
}

impl GammaTerms {
    /// The band's base retardation in nanometres, before the per-grain
    /// drivers.
    #[must_use]
    pub fn total(self) -> f64 {
        self.kind + self.zone_entropy + self.rank + self.class + self.rhythm
    }
}

/// One depositional band — a change-point segment of the level column.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Band {
    /// Which zone the band sits in; a band never spans two.
    pub zone: u16,
    /// The five drivers, unsummed.
    pub terms: GammaTerms,
    /// Base retardation in nanometres, before per-grain orientation.
    pub gamma: f64,
    /// Spread of per-grain retardation: the fraction of the variety this
    /// class carries in its *grains* rather than in its bands (§7.7).
    pub spread: f64,
    /// Multiplier on transmitted intensity — iron-stained bands go dark.
    pub bright: f64,
    /// Warm/cool bias applied to the interference colour.
    pub tint: [f64; 3],
    /// 0 = granular mosaic, 1 = fibres locked to the growth direction.
    pub fibrosity: f64,
    /// Target grain spacing in reference pixels at this depth, before
    /// geometric selection and patchiness.
    pub spacing: f64,
    /// Fraction of grains carrying polysynthetic twin lamellae.
    pub twin: f64,
    /// Fraction of grains that are a different mineral species entirely.
    pub accessory: f64,
    /// First level, inclusive — for the tests and the census.
    pub level0: u32,
    /// Last level, exclusive.
    pub level1: u32,
}

impl Band {
    /// How many levels the band runs for.
    #[must_use]
    pub fn levels(self) -> usize {
        (self.level1 - self.level0) as usize
    }
}

/// The whole column (§7.7 stage 2).
#[derive(Debug, Clone)]
pub struct Column {
    levels: Vec<Level>,
    zones: Vec<Zone>,
    bands: Vec<Band>,
    band_of_level: Vec<u32>,
    detrended: Vec<f64>,
    zones_capped: bool,
    zone_candidates: usize,
}

impl Column {
    /// Resample the file into roughly `target` slices and segment it.
    #[must_use]
    pub fn build(features: &Features, target: usize) -> Self {
        let file_size = features.input.file_size.max(1);
        let target = target.max(64);
        let (spans, candidates) = merge_sections(features, file_size);
        // The cap bound exactly when the merge produced more zones than §12.3
        // permits — not when the *surviving* count is 11, which is also what a
        // subject with exactly eleven sections produces and is not a cap.
        let zones_capped = candidates > MAX_ZONES;

        // --- depth allocated to zones by a compressed byte count ------------
        let weights: Vec<f64> = spans
            .iter()
            .map(|zone| thickness_weight(zone.bytes()))
            .collect();
        let total: f64 = weights.iter().sum();
        let mut level_start: Vec<u64> = Vec::with_capacity(target + spans.len());
        let mut level_zone: Vec<u16> = Vec::with_capacity(target + spans.len());
        for (index, zone) in spans.iter().enumerate() {
            let share = if total > 0.0 {
                weights[index] / total
            } else {
                0.0
            };
            #[allow(clippy::cast_precision_loss)]
            let wanted = share * target as f64;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let count = (wanted.round() as usize).clamp(2, target);
            let bytes = zone.end - zone.start;
            for step in 0..count {
                let offset = zone.start + (bytes * step as u64) / count as u64;
                level_start.push(offset);
                #[allow(clippy::cast_possible_truncation)]
                let slot = index as u16;
                level_zone.push(slot);
            }
        }
        level_start.push(file_size);
        let count = level_zone.len();

        // --- per-level class tally, walking the RLE class map ---------------
        let runs = features.bytes.class_map.runs().unwrap_or_default();
        let mut tally = vec![[0_u64; ByteClass::ALL.len()]; count];
        let mut cursor = 0_u64;
        let mut level = 0_usize;
        for run in &runs {
            let end = cursor.saturating_add(u64::from(run.len));
            while cursor < end && level < count {
                while level + 1 < count && level_start[level + 1] <= cursor {
                    level += 1;
                }
                let level_end = level_start[level + 1].max(cursor + 1);
                let stop = level_end.min(end);
                tally[level][run.class.index()] += stop - cursor;
                cursor = stop;
            }
            cursor = end;
        }

        // --- levels ----------------------------------------------------------
        let curve = &features.bytes.entropy;
        let mut levels = Vec::with_capacity(count);
        for index in 0..count {
            let start = level_start[index];
            let end = level_start[index + 1].max(start + 1).min(file_size);
            let entropy_q = curve.mean_q(file_size, start, end).unwrap_or(0);
            let counts = &tally[index];
            let mut best = 0_usize;
            for (slot, value) in counts.iter().enumerate() {
                if *value > counts[best] {
                    best = slot;
                }
            }
            let covered: u64 = counts.iter().sum();
            #[allow(clippy::cast_precision_loss)]
            let purity = if covered == 0 {
                1.0
            } else {
                counts[best] as f64 / covered as f64
            };
            levels.push(Level {
                entropy_q,
                class: ByteClass::ALL[best],
                zone: level_zone[index],
                purity,
            });
        }

        let (detrended, smooth) = detrend(&levels);
        let zone_rank = zone_rank(&levels, &smooth, spans.len());
        let zone_gamma = zone_gamma(&levels, &spans);

        // --- zone extents in level space --------------------------------------
        let mut zones: Vec<Zone> = spans
            .iter()
            .map(|span| Zone {
                level0: u32::MAX,
                level1: 0,
                ..*span
            })
            .collect();
        for (index, level) in levels.iter().enumerate() {
            let slot = usize::from(level.zone).min(zones.len() - 1);
            #[allow(clippy::cast_possible_truncation)]
            let position = index as u32;
            zones[slot].level0 = zones[slot].level0.min(position);
            zones[slot].level1 = zones[slot].level1.max(position + 1);
        }
        for zone in &mut zones {
            if zone.level0 == u32::MAX {
                zone.level0 = 0;
                zone.level1 = 0;
            }
        }

        // --- change-point segmentation into bands ------------------------------
        let mut bands: Vec<Band> = Vec::new();
        let mut band_of_level = vec![0_u32; count];
        let mut start = 0_usize;
        for index in 0..count {
            let level = &levels[index];
            let head = &levels[start];
            let step = (i32::from(level.entropy_q) - i32::from(head.entropy_q)).abs();
            let changed = level.zone != head.zone
                || level.class != head.class
                || step > BAND_ENTROPY_STEP_Q
                || index - start >= MAX_BAND_LEVELS;
            if changed && index > start {
                bands.push(make_band(
                    &levels,
                    &detrended,
                    &zone_rank,
                    &zone_gamma,
                    start,
                    index,
                ));
                start = index;
            }
            #[allow(clippy::cast_possible_truncation)]
            let slot = bands.len() as u32;
            band_of_level[index] = slot;
        }
        if start < count {
            bands.push(make_band(
                &levels,
                &detrended,
                &zone_rank,
                &zone_gamma,
                start,
                count,
            ));
        }
        #[allow(clippy::cast_possible_truncation)]
        let last = bands.len().saturating_sub(1) as u32;
        for slot in &mut band_of_level {
            *slot = (*slot).min(last);
        }

        Column {
            levels,
            zones,
            bands,
            band_of_level,
            detrended,
            zones_capped,
            zone_candidates: candidates,
        }
    }

    /// **§11.11.5's ground column**: one zone, one band, one mineral, and no
    /// rhythm at all — the column of a subject that decided nothing.
    ///
    /// Every driver §7.7's table gives is held at its neutral value: the zone
    /// is `SectionKind::Other`, every level carries the entropy quantum that
    /// [`entropy_norm`] maps to 0.5 and the byte class `Data`, the detrended
    /// rhythm is flat, and the within-zone rank has nowhere to be. What
    /// survives is the *machinery* — the level ladder, the change-point
    /// segmentation (which finds no change point), and the mineral the neutral
    /// class picks out.
    ///
    /// Deliberately built through the same `make_band` as the plate's own
    /// bands, so the ground cannot drift from the thing it controls.
    #[must_use]
    pub fn blank(target: usize) -> Self {
        let count = target.max(64);
        let levels = vec![
            Level {
                entropy_q: BLANK_ENTROPY_Q,
                class: BLANK_CLASS,
                zone: 0,
                purity: 1.0,
            };
            count
        ];
        let zones = vec![Zone {
            kind: SectionKind::Other,
            start: 0,
            end: 1,
            order: 0,
            named_bytes: 1,
            level0: 0,
            #[allow(clippy::cast_possible_truncation)]
            level1: count as u32,
        }];
        let (detrended, smooth) = detrend(&levels);
        let rank = zone_rank(&levels, &smooth, 1);
        let gamma = zone_gamma(&levels, &zones);
        let bands = vec![make_band(&levels, &detrended, &rank, &gamma, 0, count)];
        Column {
            levels,
            zones,
            bands,
            band_of_level: vec![0; count],
            detrended,
            zones_capped: false,
            zone_candidates: 1,
        }
    }

    /// Every level, wall to EOF.
    #[must_use]
    pub fn levels(&self) -> &[Level] {
        &self.levels
    }

    /// Every zone, in file order.
    #[must_use]
    pub fn zones(&self) -> &[Zone] {
        &self.zones
    }

    /// Every band, in depth order.
    #[must_use]
    pub fn bands(&self) -> &[Band] {
        &self.bands
    }

    /// The detrended entropy per level, in `[-1, 1]` — §7.7's band rhythm.
    #[must_use]
    pub fn detrended(&self) -> &[f64] {
        &self.detrended
    }

    /// **Did §12.3's zone cap bind?** — what `exeviz:caps` reports.
    #[must_use]
    pub fn zones_capped(&self) -> bool {
        self.zones_capped
    }

    /// How many zones the merge produced *before* the cap — the population the
    /// cap is over, which §11.8.1 rule 5 asks to be quoted with the fraction.
    #[must_use]
    pub fn zone_candidates(&self) -> usize {
        self.zone_candidates
    }

    /// The band covering a level.
    ///
    /// # Panics
    /// Never: both indices are clamped, and a column always has at least one
    /// level and one band.
    #[must_use]
    pub fn band_at(&self, level: usize) -> &Band {
        let index = self.band_of_level[level.min(self.band_of_level.len() - 1)] as usize;
        &self.bands[index.min(self.bands.len() - 1)]
    }

    /// The zone a level belongs to.
    #[must_use]
    pub fn zone_of_level(&self, level: usize) -> u16 {
        self.levels[level.min(self.levels.len() - 1)].zone
    }

    /// Per-level darkening that marks an **unconformity**: a hard surface
    /// where deposition stopped and restarted (§7.7: "that plus a two-level
    /// darkening is what makes a section boundary an unconformity rather than
    /// a change of paint").
    #[must_use]
    pub fn seam_strength(&self) -> Vec<f64> {
        let mut out = vec![1.0_f64; self.levels.len()];
        for index in 1..self.levels.len() {
            if self.levels[index].zone == self.levels[index - 1].zone {
                continue;
            }
            for offset in 0..2 {
                #[allow(clippy::cast_precision_loss)]
                let step = offset as f64;
                if index + offset < out.len() {
                    out[index + offset] *= 0.42 + 0.32 * step;
                }
                if index > offset {
                    out[index - offset - 1] *= 0.54 + 0.30 * step;
                }
            }
        }
        out
    }
}

/// `bytes^0.62`, the thickness weight of one zone.
#[must_use]
pub fn thickness_weight(bytes: u64) -> f64 {
    #[allow(clippy::cast_precision_loss)]
    let bytes = bytes.max(1) as f64;
    libm::pow(bytes, THICKNESS_EXPONENT)
}

/// The share of the radius each zone gets under an arbitrary exponent — the
/// control §7.7's "linear thickness gives 70% of the radius to `.text`" is
/// measured with.
#[must_use]
pub fn depth_shares(zones: &[Zone], exponent: f64) -> Vec<f64> {
    #[allow(clippy::cast_precision_loss)]
    let weights: Vec<f64> = zones
        .iter()
        .map(|zone| libm::pow(zone.bytes().max(1) as f64, exponent))
        .collect();
    let total: f64 = weights.iter().sum();
    if total <= 0.0 {
        return vec![0.0; zones.len()];
    }
    weights.iter().map(|weight| weight / total).collect()
}

/// Entropy in `[0, 1]`: 3 bits → 0, 8 bits → 1.
///
/// The stretch is what makes the ±85 nm zone-entropy driver visible at all:
/// real sections live between about 4 and 8 bits, and the unstretched quantum
/// uses a fifth of its range.
#[must_use]
pub fn entropy_norm(quantum: u16) -> f64 {
    let bits = f64::from(quantum) / 512.0;
    ((bits - 3.0) / 5.0).clamp(0.0, 1.0)
}

/// Base retardation per **byte class**, in nanometres: the mineral of a band.
///
/// Low-order greys for the padding that forms the matrix, the vivid second
/// order for code, the high orders for packed and relocation data. Only the
/// *offset from* [`NEUTRAL_GAMMA_NM`] reaches a band, at
/// [`CLASS_GAMMA_WEIGHT`], because the zone's own mineral is the stronger
/// driver and a band that picked its retardation from scratch is §7.7's oil
/// slick.
#[must_use]
pub fn class_gamma(class: ByteClass) -> f64 {
    match class {
        ByteClass::Header => 905.0,
        ByteClass::Code => 486.0,
        ByteClass::CodeUnclaimed => 424.0,
        ByteClass::ImportStub => 762.0,
        ByteClass::Relocation => 1_010.0,
        ByteClass::SymbolTable => 372.0,
        ByteClass::AsciiString => 296.0,
        ByteClass::Utf16String => 338.0,
        ByteClass::HighEntropy => 706.0,
        ByteClass::ZeroRun => 128.0,
        ByteClass::PadRun => 196.0,
        ByteClass::Data => 328.0,
        ByteClass::Overlay => 642.0,
    }
}

/// Transmitted-intensity multiplier per class: the quiet classes are the dark
/// seams between the colourful ones.
#[must_use]
pub fn class_bright(class: ByteClass) -> f64 {
    match class {
        ByteClass::ZeroRun => 0.26,
        ByteClass::PadRun => 0.42,
        ByteClass::Data => 0.78,
        ByteClass::SymbolTable => 0.70,
        ByteClass::AsciiString | ByteClass::Utf16String => 0.90,
        ByteClass::HighEntropy => 1.08,
        ByteClass::Code => 1.0,
        ByteClass::CodeUnclaimed => 0.84,
        _ => 0.92,
    }
}

/// Warm iron staining for string pools, cool for packed data.
#[must_use]
pub fn class_tint(class: ByteClass) -> [f64; 3] {
    match class {
        ByteClass::AsciiString | ByteClass::Utf16String => [1.10, 0.96, 0.80],
        ByteClass::ZeroRun | ByteClass::PadRun => [0.88, 0.94, 1.10],
        ByteClass::HighEntropy => [1.05, 0.99, 1.05],
        ByteClass::Relocation => [1.10, 0.95, 0.96],
        ByteClass::SymbolTable => [1.06, 0.98, 0.88],
        _ => [1.0, 1.0, 1.0],
    }
}

/// Base retardation per **section kind**, in nanometres — §7.7's Γ driver 1.
///
/// > the zone's mineral, spread over clean hues (Code 424, Data 682,
/// > Rodata 824, Symbols 976, Relocations 1205, Header 286…), avoiding the
/// > magenta lines at 560 and 1130 nm
///
/// It is the section table rather than the byte histogram that differs most
/// between one binary and the next, which is why this is the strongest driver
/// on the page: without it a code-dominated file is one hue end to end.
#[must_use]
pub fn kind_gamma(kind: SectionKind) -> f64 {
    match kind {
        SectionKind::Code => 424.0,
        SectionKind::Rodata => 824.0,
        SectionKind::Data => 682.0,
        SectionKind::Bss => 155.0,
        SectionKind::ImportTable => 624.0,
        SectionKind::ExportTable => 902.0,
        SectionKind::Relocations => 1_205.0,
        SectionKind::Resources => 1_046.0,
        SectionKind::DebugInfo => 208.0,
        SectionKind::Symbols => 976.0,
        SectionKind::Strings => 398.0,
        SectionKind::Header => 286.0,
        SectionKind::Other => 508.0,
    }
}

/// How much of the retardation variety a class carries in its *grains* rather
/// than in its bands (§7.7's `spread`).
///
/// > 0.21 for code (a mosaic of grains at different orientations), 0.03 for
/// > zero-runs (one mineral in rhythmic layers) — and it is what keeps the two
/// > structures from fighting.
#[must_use]
pub fn class_spread(class: ByteClass) -> f64 {
    match class {
        ByteClass::Code => 0.21,
        ByteClass::CodeUnclaimed => 0.18,
        ByteClass::HighEntropy => 0.24,
        ByteClass::Overlay | ByteClass::Header => 0.17,
        ByteClass::ImportStub | ByteClass::Relocation => 0.12,
        ByteClass::SymbolTable | ByteClass::Data => 0.09,
        ByteClass::AsciiString | ByteClass::Utf16String => 0.08,
        ByteClass::ZeroRun | ByteClass::PadRun => 0.03,
    }
}

/// Fibrous where the deposit is chemical (padding, packed data), granular
/// where it is crystalline (code).
#[must_use]
pub fn class_fibrosity(class: ByteClass) -> f64 {
    match class {
        ByteClass::ZeroRun | ByteClass::PadRun => 0.95,
        ByteClass::HighEntropy => 0.78,
        ByteClass::AsciiString | ByteClass::Utf16String => 0.58,
        ByteClass::Data => 0.52,
        ByteClass::Relocation => 0.68,
        ByteClass::Code | ByteClass::CodeUnclaimed => 0.14,
        _ => 0.38,
    }
}

/// §7.7 stage 3's nucleation spacing before depth and patchiness:
/// `100 − 52·entropy`, in reference pixels.
#[must_use]
pub fn base_spacing(entropy: f64) -> f64 {
    100.0 - 52.0 * entropy.clamp(0.0, 1.0)
}

/// Local deviation of the entropy curve from its own ±[`DETREND_HALF`] moving
/// average, scaled by its own MAD and clamped to ±1.
///
/// > this matters more than anything else in the column, because absolute
/// > entropy inside `.text` is nearly flat and produces no banding at all
/// > while the local deviation is where the rhythm lives.
///
/// Returns the detrended series and the moving average itself, the second
/// being what the within-zone rank is measured against — a rank taken on the
/// raw curve would be a rank of the noise.
#[must_use]
pub fn detrend(levels: &[Level]) -> (Vec<f64>, Vec<f64>) {
    let count = levels.len();
    let mut prefix = vec![0_i64; count + 1];
    for (index, level) in levels.iter().enumerate() {
        prefix[index + 1] = prefix[index] + i64::from(level.entropy_q);
    }
    let mut raw = vec![0.0_f64; count];
    let mut smooth = vec![0.0_f64; count];
    let mut total = 0.0_f64;
    for index in 0..count {
        let low = index.saturating_sub(DETREND_HALF);
        let high = (index + DETREND_HALF + 1).min(count);
        #[allow(clippy::cast_precision_loss)]
        let mean = (prefix[high] - prefix[low]) as f64 / (high - low) as f64;
        smooth[index] = mean;
        let deviation = f64::from(levels[index].entropy_q) - mean;
        raw[index] = deviation;
        total += deviation.abs();
    }
    #[allow(clippy::cast_precision_loss)]
    let mad = (total / count.max(1) as f64).max(DETREND_MAD_FLOOR);
    for value in &mut raw {
        *value = (*value / (mad * DETREND_WIDTH)).clamp(-1.0, 1.0);
    }
    (raw, smooth)
}

/// Where each level sits inside its own zone's *smoothed* entropy range.
///
/// A section is not uniform: `.text` runs from dense hand-written prologues to
/// sparse jump tables, and stretching that range over the zone is what gives a
/// big single-class zone a colour gradient instead of one hue.
fn zone_rank(levels: &[Level], smooth: &[f64], zones: usize) -> Vec<f64> {
    let zones = zones.max(1);
    let mut low = vec![f64::MAX; zones];
    let mut high = vec![f64::MIN; zones];
    for (index, level) in levels.iter().enumerate() {
        let slot = usize::from(level.zone).min(zones - 1);
        low[slot] = low[slot].min(smooth[index]);
        high[slot] = high[slot].max(smooth[index]);
    }
    levels
        .iter()
        .enumerate()
        .map(|(index, level)| {
            let slot = usize::from(level.zone).min(zones - 1);
            let span = high[slot] - low[slot];
            if span < 1.0 {
                0.5
            } else {
                ((smooth[index] - low[slot]) / span).clamp(0.0, 1.0)
            }
        })
        .collect()
}

/// One mineral per zone: §7.7's driver 1 and driver 2, kept apart as
/// `(kind, zone entropy)` so a band can report them separately.
///
/// Letting every band pick its own retardation from scratch produces forty
/// hues in forty pixels. A zone is one rock, so the bands inside it vary
/// *around* a common base.
fn zone_gamma(levels: &[Level], zones: &[Zone]) -> Vec<(f64, f64)> {
    let count = zones.len().max(1);
    let mut sum = vec![0.0_f64; count];
    let mut population = vec![0_u32; count];
    for level in levels {
        let slot = usize::from(level.zone).min(count - 1);
        sum[slot] += entropy_norm(level.entropy_q);
        population[slot] += 1;
    }
    (0..count)
        .map(|slot| {
            let entropy = if population[slot] == 0 {
                0.5
            } else {
                sum[slot] / f64::from(population[slot])
            };
            // Additive, in nanometres, never a percentage (§7.7's second
            // normative optics rule): the Michel-Lévy hue cycle has a fixed
            // period in Γ, so a percentage swing that is a gentle shade at
            // first order is a full rainbow at third.
            (
                kind_gamma(zones[slot].kind),
                ZONE_ENTROPY_SWING_NM * (entropy - 0.5),
            )
        })
        .collect()
}

fn make_band(
    levels: &[Level],
    detrended: &[f64],
    rank: &[f64],
    zone_gamma: &[(f64, f64)],
    start: usize,
    end: usize,
) -> Band {
    let head = &levels[start];
    let mut entropy_sum = 0_u32;
    let mut deviation = 0.0_f64;
    let mut purity = 0.0_f64;
    let mut position = 0.0_f64;
    for slot in start..end {
        entropy_sum += u32::from(levels[slot].entropy_q);
        deviation += detrended[slot];
        purity += levels[slot].purity;
        position += rank[slot];
    }
    #[allow(clippy::cast_precision_loss)]
    let span = (end - start) as f64;
    #[allow(clippy::cast_possible_truncation)]
    let mean_q = (entropy_sum / (end - start) as u32) as u16;
    let deviation = deviation / span;
    let purity = purity / span;
    let position = position / span;
    let entropy = entropy_norm(mean_q);
    let spread = class_spread(head.class);

    let (kind, zone_entropy) = zone_gamma[usize::from(head.zone).min(zone_gamma.len() - 1)];
    let terms = GammaTerms {
        kind,
        zone_entropy,
        rank: ZONE_RANK_SWING_NM * (position - 0.5),
        class: CLASS_GAMMA_WEIGHT * (class_gamma(head.class) - NEUTRAL_GAMMA_NM),
        rhythm: (RHYTHM_BASE_NM - RHYTHM_SPREAD_NM * spread) * deviation,
    };

    // Iron staining: a band whose entropy runs against its neighbourhood is
    // darker or lighter than them. A multiplier on *intensity*, which is not a
    // retardation and so is not subject to §7.7's additive rule.
    let stain = (1.0 + (0.58 - 2.65 * spread) * deviation).clamp(0.30, 1.58);
    let tint = class_tint(head.class);
    let warm = 1.0 + 0.10 * deviation;
    #[allow(clippy::cast_possible_truncation)]
    Band {
        zone: head.zone,
        terms,
        gamma: terms.total().clamp(GAMMA_FLOOR_NM, GAMMA_CEIL_NM),
        spread,
        bright: class_bright(head.class) * stain,
        tint: [tint[0] * warm, tint[1], tint[2] / warm],
        fibrosity: class_fibrosity(head.class),
        spacing: base_spacing(entropy),
        twin: if matches!(head.class, ByteClass::Code | ByteClass::CodeUnclaimed) {
            0.10
        } else {
            0.03
        },
        accessory: (0.04 + 0.34 * (1.0 - purity)).clamp(0.015, 0.20),
        level0: start as u32,
        level1: end as u32,
    }
}

/// Every `SectionKind` §7.7 gives a mineral to — the table
/// [`kind_gamma`] is total over, and what the sweep and the tests enumerate.
pub const KINDS: [SectionKind; 13] = [
    SectionKind::Code,
    SectionKind::Rodata,
    SectionKind::Data,
    SectionKind::Bss,
    SectionKind::ImportTable,
    SectionKind::ExportTable,
    SectionKind::Relocations,
    SectionKind::Resources,
    SectionKind::DebugInfo,
    SectionKind::Symbols,
    SectionKind::Strings,
    SectionKind::Header,
    SectionKind::Other,
];

/// Merge the section table into file-ordered zones that tile
/// `[0, file_size)`, and apply §12.3's cap.
///
/// Returns the zones and **how many the merge produced before the cap**, which
/// is the population §11.8.1 rule 5 asks a cap's headroom to be quoted over.
///
/// Two rules, in order:
///
/// 1. §7.7's merge — "sections thinner than `file_size/60` merge into their
///    predecessor and hand it their kind if they are the largest contributor".
/// 2. §12.3's cap — 11 zones, selection order **(section bytes desc, index
///    asc)**. A total order, so which zones survive is a property of the
///    subject and never of the iteration. The earliest surviving zone is
///    extended back to offset 0, because the column has to tile the file:
///    offset 0 is the cavity wall and there is no depth in front of it.
#[must_use]
pub fn merge_sections(features: &Features, file_size: u64) -> (Vec<Zone>, usize) {
    let mut cuts: Vec<(u64, u64, SectionKind, u32)> = features
        .container
        .sections
        .iter()
        .filter(|section| section.file_size > 0 && section.file_off < file_size)
        .map(|section| {
            (
                section.file_off,
                section.file_size,
                section.kind,
                section.index,
            )
        })
        .collect();
    cuts.sort_by_key(|entry| (entry.0, entry.1, entry.3));

    let min_bytes = (file_size / MIN_ZONE_DIVISOR).max(MIN_ZONE_FLOOR);
    // `(start, kind, index, bytes of the section that named it)`.
    let mut starts: Vec<(u64, SectionKind, u32, u64)> = vec![(0, SectionKind::Header, 0, 0)];
    for (offset, size, kind, order) in cuts {
        let last = starts.last().map_or(0, |entry| entry.0);
        if offset.saturating_sub(last) >= min_bytes && size >= min_bytes {
            starts.push((offset, kind, order, size));
        } else if size > starts.last().map_or(0, |entry| entry.3) {
            // "…and hand it their kind if they are the largest contributor."
            if let Some(slot) = starts.last_mut() {
                slot.1 = kind;
                slot.2 = order;
                slot.3 = size;
            }
        }
    }

    let candidates = starts.len();
    if starts.len() > MAX_ZONES {
        // §12.3's selection order, as a total order: section bytes desc, then
        // section index asc, then position — the third key only so that two
        // zones named by the same section cannot depend on the sort's
        // stability.
        let mut ranked: Vec<(u64, u32, usize)> = starts
            .iter()
            .enumerate()
            .map(|(index, entry)| (entry.3, entry.2, index))
            .collect();
        ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        ranked.truncate(MAX_ZONES);
        let mut kept: Vec<usize> = ranked.iter().map(|entry| entry.2).collect();
        kept.sort_unstable();
        starts = kept.iter().map(|index| starts[*index]).collect();
        // The column has to tile the file: offset 0 is the cavity wall and
        // there is no depth in front of it, so the earliest surviving zone is
        // extended back to it.
        if let Some(first) = starts.first_mut() {
            first.0 = 0;
        }
    }

    let mut zones = Vec::with_capacity(starts.len());
    for (index, (start, kind, order, named_bytes)) in starts.iter().copied().enumerate() {
        let end = starts.get(index + 1).map_or(file_size, |next| next.0);
        if end > start {
            zones.push(Zone {
                kind,
                start,
                end,
                order,
                named_bytes,
                level0: 0,
                level1: 0,
            });
        }
    }
    if zones.is_empty() {
        zones.push(Zone {
            kind: SectionKind::Other,
            start: 0,
            end: file_size,
            order: 0,
            named_bytes: file_size,
            level0: 0,
            level1: 0,
        });
    }
    (zones, candidates)
}
