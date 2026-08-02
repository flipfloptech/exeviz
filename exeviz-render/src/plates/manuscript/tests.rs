//! The manuscript plate's own tests (design §7.11, §11.8.1).
//!
//! # What is tested here and what is tested in `manuscript_corpus.rs`
//!
//! This crate resolves `exeviz-core` with `types-only` (the B1 boundary,
//! §2.3), so everything here runs on synthetic subjects built by [`subject`].
//! That is the right place for the **mechanisms**: the pen is trigonometry,
//! the grid is arithmetic, the text rules are pure functions of a string, and
//! every one of §7.11's normative ornament rules has a control beside it.
//! What needs real material — the frozen flatness rows, the blank-ground
//! verdict, the elision distribution over the corpus and the caps' behaviour
//! on committed fixtures — is in `exeviz-cli/tests/manuscript_corpus.rs`.
//!
//! # The controls, and why they are switches rather than comments
//!
//! §7.11 states four of its rules in the form "X, because otherwise Y", and
//! §11.8.1 rule 1 wants Y measured rather than remembered. Three ship as live
//! controls — [`Bar::EndpointBox`] (the corner compartment), [`Leafing::Ribbon`]
//! (the sausage) and [`Hand::proto_feet`] (the near-perpendicular foot) — and
//! the fourth, the body nib, is [`Hand::PROTO_NIB_RATIO`]. Every one of them
//! is re-measured on every run.

use exeviz_core::features::{
    Arch, BinaryFormat, ByteClass, ByteFeatures, CallEdge, CallTarget, ClassMapBuilder,
    CodeFeatures, Container, DigramField, Discovery, DiscoveryProvenance, EntropyCurve, Features,
    FingerprintKind, Function, Identity, Import, InputInfo, RelocDensity, Section, SectionKind,
    StringKind, StringRef, StringSample, TrigramCloud, ValueCurve, ANALYSIS_VERSION,
    FEATURES_FORMAT_VERSION, NORMALIZATION_VERSION, PERM_R, PERM_X, TOOL_VERSION,
};
use tiny_skia::Pixmap;

use crate::canvas::{is_ring, Canvas, Point};
use crate::flatness;
use crate::font;
use crate::plate::{CostClass, FurnitureMode, Plate, RenderOpts, Tier};

use super::hand::{self, Hand};
use super::ink;
use super::ornament::{self, Bar, Border, Leafing};
use super::scripture::{self, Block, Voice};
use super::{
    describe, render_leaf, render_ported, render_skin, Grid, Leaf, Manuscript, Port, COLUMNS, ID,
    PLATE_VERSION, RULED_LINES,
};

// ---------------------------------------------------------------------------
// Synthetic subjects
// ---------------------------------------------------------------------------

/// One synthetic subject's shape.
#[derive(Debug, Clone)]
struct Shape {
    /// `(file_off, file_size, name, kind)` per section, in file order.
    sections: Vec<(u64, u64, String, SectionKind)>,
    /// `(file_off, len, kind, text)` per sampled string, in file order — the
    /// builder puts them into §3.9's canonical order itself.
    strings: Vec<(u64, u32, StringKind, String)>,
    /// `(cyclomatic, instr_count, branch_count, claimed_len)` per function.
    functions: Vec<(u32, u32, u32, u64)>,
    /// `(from, to, count)` per call edge; `to` is a function index.
    edges: Vec<(u32, u32, u32)>,
    /// `(from, import index, count)` per call edge into the import table.
    ///
    /// `finalize()` recomputes `Import::call_count` from these (§3.3, §3.9
    /// step 3), so a shape that wants a library to weigh anything has to say
    /// who calls it — which is how the real data works and is why the
    /// medallion ordering could not be tested without them.
    import_edges: Vec<(u32, u32, u32)>,
    /// `(library, symbol, call_count)` per import.
    imports: Vec<(String, String, u32)>,
    /// Total file size.
    file_size: u64,
}

impl Shape {
    /// A plausible small ELF: five sections, a string pool, a call graph and
    /// two libraries.
    fn ordinary() -> Self {
        let sections = vec![
            (0, 4_096, ".header".to_owned(), SectionKind::Header),
            (4_096, 20_000, ".text".to_owned(), SectionKind::Code),
            (24_096, 20_000, ".rodata".to_owned(), SectionKind::Rodata),
            (44_096, 8_000, ".data".to_owned(), SectionKind::Data),
            (52_096, 7_904, ".strtab".to_owned(), SectionKind::Strings),
        ];
        let strings = (0..40_u64)
            .map(|index| {
                let text = format!("a sampled string number {index} of some length");
                #[allow(clippy::cast_possible_truncation)]
                let len = text.len() as u32;
                (
                    // Spread across the section table, so the page has more
                    // than one book — and therefore champ initials, since the
                    // first book's letter goes to the great initial instead.
                    4_200 + index * 1_200,
                    len,
                    if index % 5 == 0 {
                        StringKind::Utf16Le
                    } else {
                        StringKind::Ascii
                    },
                    text,
                )
            })
            .collect();
        // `branch_count` is one below `cyclomatic` on a function with no
        // switch tables, which is what real material looks like (measured on
        // the corpus: `ls`'s champs run 293/253, 240/183, 173/172, …) and is
        // what keeps §7.11's three champ quantities three.
        let functions = (0..24_u32)
            .map(|index| {
                let cyclomatic = 1 + index;
                (
                    cyclomatic,
                    30 + index * 7,
                    cyclomatic.saturating_sub(1),
                    200 + u64::from(index),
                )
            })
            .collect();
        // §3.9 carries exactly one record per `(from, to)` pair, so the
        // generator walks distinct pairs rather than a modulus that repeats,
        // and every callee is a function this shape has.
        let edges = (0..24_u32)
            .map(|index| {
                (
                    index % 12,
                    12 + (index % 12 + index / 12) % 12,
                    1 + index % 5,
                )
            })
            .collect();
        let imports = vec![
            ("libc.so.6".to_owned(), "memcpy".to_owned(), 40),
            ("libc.so.6".to_owned(), "malloc".to_owned(), 12),
            ("libm.so.6".to_owned(), "pow".to_owned(), 3),
        ];
        Shape {
            sections,
            strings,
            functions,
            edges,
            import_edges: Vec::new(),
            imports,
            file_size: 60_000,
        }
    }

    /// Nothing but bytes: no sections, no strings, no functions, no imports —
    /// the `--raw-salvage` shape (§4.10) this `Tier::Bytes` plate must draw.
    fn bare() -> Self {
        Shape {
            sections: Vec::new(),
            strings: Vec::new(),
            functions: Vec::new(),
            edges: Vec::new(),
            import_edges: Vec::new(),
            imports: Vec::new(),
            file_size: 60_000,
        }
    }

    /// The subject with its whole code tier removed — §7.11's degradation
    /// clause, which is about a container that parsed and an ISA that did not
    /// decode.
    fn without_code(mut self) -> Self {
        self.functions.clear();
        self.edges.clear();
        self.import_edges.clear();
        self
    }

    /// The same, and no imports either, so the vine has only the section
    /// table left.
    fn without_code_or_imports(mut self) -> Self {
        self = self.without_code();
        self.imports.clear();
        self
    }

    /// `count` verses of one bare name each, all ≥ [`VERSAL_MIN_LEN`] bytes.
    fn litany(count: usize) -> Self {
        let mut shape = Shape::ordinary();
        shape.strings = (0..count)
            .map(|index| {
                let text = format!("SomeExportedSymbolNumber{index:04}");
                #[allow(clippy::cast_possible_truncation)]
                let len = text.len() as u32;
                (24_096 + index as u64 * 3, len, StringKind::Ascii, text)
            })
            .collect();
        shape
    }

    /// `count` verses of running prose, all ≥ 17 bytes and all several words.
    ///
    /// The opening word varies, because two verses that share fourteen
    /// leading bytes **elide** and an elided verse opens with the
    /// abbreviation stroke instead of a versal — which is the plate working
    /// as specified and would make this subject measure the elision rule
    /// rather than the versal rule.
    fn prose(count: usize) -> Self {
        const OPENERS: [&str; 7] = [
            "Below",
            "Units",
            "Report",
            "Mandatory",
            "With",
            "Exit",
            "Display",
        ];
        let mut shape = Shape::ordinary();
        shape.strings = (0..count)
            .map(|index| {
                let text = format!(
                    "{} {index:04} arguments to long options are mandatory too",
                    OPENERS[index % OPENERS.len()]
                );
                #[allow(clippy::cast_possible_truncation)]
                let len = text.len() as u32;
                (24_096 + index as u64 * 3, len, StringKind::Ascii, text)
            })
            .collect();
        shape
    }
}

/// A finalized, verifiable `Features` for a shape.
fn subject(shape: &Shape) -> Features {
    let file_size = shape.file_size;
    #[allow(clippy::cast_possible_truncation)]
    let file: Vec<u8> = (0..file_size).map(|offset| (offset % 251) as u8).collect();

    let windows = EntropyCurve::window_count_for(file_size) as usize;
    let values_q: Vec<u16> = (0..windows.max(1))
        .map(|index| {
            #[allow(clippy::cast_precision_loss)]
            let ripple = 90.0 * libm::sin(index as f64 * 0.6);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let value = (3_200.0 + ripple) as u16;
            value
        })
        .collect();
    let entropy = EntropyCurve {
        window: EntropyCurve::window_size_for(file_size),
        values_q,
    };

    let mut class_map = ClassMapBuilder::new();
    let mut tallies = vec![[0_u64; 13]; shape.sections.len()];
    const PALETTE: [ByteClass; 4] = [
        ByteClass::Code,
        ByteClass::Data,
        ByteClass::AsciiString,
        ByteClass::ZeroRun,
    ];
    let mut at = 0_u64;
    let mut run = 0_usize;
    while at < file_size {
        let length = (1_500 + (run as u64 % 5) * 300).min(file_size - at);
        let class = PALETTE[run % PALETTE.len()];
        class_map.push(class, length);
        for (index, (start, size, _, _)) in shape.sections.iter().enumerate() {
            let low = at.max(*start);
            let high = (at + length).min(start + size);
            if high > low {
                tallies[index][class.index()] += high - low;
            }
        }
        at += length;
        run += 1;
    }

    let sections: Vec<Section> = shape
        .sections
        .iter()
        .enumerate()
        .map(|(index, (file_off, size, name, kind))| Section {
            #[allow(clippy::cast_possible_truncation)]
            index: index as u32,
            name: name.clone(),
            kind: *kind,
            va: 0x1000 + file_off,
            vsize: *size,
            file_off: *file_off,
            file_size: *size,
            perms: if *kind == SectionKind::Code {
                PERM_R | PERM_X
            } else {
                PERM_R
            },
            entropy_q: entropy
                .mean_q(file_size, *file_off, file_off + size)
                .unwrap_or(0),
            class_tally: tallies[index],
        })
        .collect();

    let mut counts = [0_u32; 65_536];
    for pair in file.windows(2) {
        counts[DigramField::cell_index(pair[0], pair[1])] += 1;
    }
    let stride = TrigramCloud::stride_for(file_size);
    let points: Vec<[u8; 3]> = (0..file.len().saturating_sub(2))
        .step_by(stride.max(1) as usize)
        .map(|offset| [file[offset], file[offset + 1], file[offset + 2]])
        .collect();

    let mut sample: Vec<StringRef> = shape
        .strings
        .iter()
        .map(|(file_off, len, kind, text)| StringRef {
            file_off: *file_off,
            len: *len,
            kind: *kind,
            text: text.clone(),
        })
        .collect();
    sample.sort_by(StringRef::canonical_cmp);

    let functions: Vec<Function> = shape
        .functions
        .iter()
        .enumerate()
        .map(
            |(index, (cyclomatic, instr_count, branch_count, claimed))| Function {
                #[allow(clippy::cast_possible_truncation)]
                index: index as u32,
                entry_va: 0x1000 + 0x100 * index as u64,
                ranges: vec![(0x1000 + 0x100 * index as u64, *claimed)],
                claimed_len: *claimed,
                name: Some(format!("fn_{index}")),
                discovery: Discovery::Symbol,
                fingerprint_member: true,
                norm_hash: format!("{index:032x}"),
                instr_count: *instr_count,
                // §4.5.1: cyclomatic = max(1, cfg_edges − basic_blocks + 2), and
                // `finalize()` checks it, so the two counts are derived from the
                // one the shape asks for rather than chosen beside it.
                basic_blocks: cyclomatic + 1,
                cfg_edges: 2 * cyclomatic - 1,
                cyclomatic: *cyclomatic,
                loop_depth_max: 0,
                branch_count: *branch_count,
                opclass_mix_b64: Function::encode_opclass_mix(&[4; 16]),
                len_hist: [0; 15],
                callees_out: 0,
                callers_in: 0,
            },
        )
        .collect();

    let mut call_edges: Vec<CallEdge> = shape
        .edges
        .iter()
        .map(|(from, to, count)| CallEdge {
            from: *from,
            to: CallTarget::Function(*to),
            count: *count,
        })
        .collect();
    call_edges.extend(shape.import_edges.iter().map(|(from, to, count)| CallEdge {
        from: *from,
        to: CallTarget::Import(*to),
        count: *count,
    }));

    let imports: Vec<Import> = shape
        .imports
        .iter()
        .enumerate()
        .map(|(index, (library, symbol, call_count))| Import {
            #[allow(clippy::cast_possible_truncation)]
            index: index as u32,
            library: library.clone(),
            symbol: symbol.clone(),
            call_count: *call_count,
        })
        .collect();

    let mut features = Features {
        format_version: FEATURES_FORMAT_VERSION,
        analysis_version: ANALYSIS_VERSION,
        tool_version: TOOL_VERSION.to_owned(),
        input: InputInfo {
            filename: "manuscript-sample.elf".to_owned(),
            file_size,
            file_blake3: "3b".repeat(32),
            format: BinaryFormat::Elf64,
            arch: Arch::X86_64,
            little_endian: true,
            entry_va: 0x1000,
        },
        identity: Identity {
            kind: FingerprintKind::Semantic,
            fingerprint: "8d1c".repeat(16),
            normalization_version: NORMALIZATION_VERSION,
            sketch: [11, 5, 29, 3, 97, 17, 43, 7],
            discovery: DiscoveryProvenance::none(),
        },
        container: Container {
            sections,
            segments: Vec::new(),
            imports,
            exports: Vec::new(),
            relocs: RelocDensity::empty(),
            strings: StringSample {
                total_count: sample.len() as u64,
                total_bytes: sample.iter().map(|s| u64::from(s.len)).sum(),
                sample,
            },
        },
        bytes: ByteFeatures {
            entropy,
            value_curve: ValueCurve::for_bytes(&file),
            digram: DigramField::from_counts(&counts),
            trigram: TrigramCloud::from_points(stride, &points),
            class_map: class_map.finish(),
        },
        code: CodeFeatures {
            functions,
            call_edges,
            ..CodeFeatures::empty()
        },
        warnings: Vec::new(),
        finalized: false,
    };
    features.finalize();
    features
}

/// A render at 512², the size every golden and every gate in this tree uses.
fn render_at(features: &Features, size: u32) -> Pixmap {
    Manuscript
        .render(features, &RenderOpts::new(size, true))
        .expect("a render")
        .pixmap
}

/// How many pixels of two renders differ by two or more luminance codes —
/// §11.11.5's own definition of ink, used here as an A/B measure.
fn moved(a: &Pixmap, b: &Pixmap) -> usize {
    let here = flatness::luma_plane(a);
    let there = flatness::luma_plane(b);
    here.iter()
        .zip(&there)
        .filter(|(a, b)| (*a - *b).abs() >= flatness::INK_CODES)
        .count()
}

// ---------------------------------------------------------------------------
// The plate's self-description (§7.1, §7.11)
// ---------------------------------------------------------------------------

/// §7.11's header line, as the four values the CLI prints.
///
/// Mutation: `Tier::Bytes` → `Tier::Code` fails with
/// `assertion `left == right` failed: §7.11: Tier::Bytes, because the string
/// scanner runs regardless / left: Code / right: Bytes` — and would also
/// remove the plate from `--raw-salvage`, which §4.10 gives to the byte-tier
/// six.
#[test]
fn the_plate_describes_itself_the_way_the_design_does() {
    assert_eq!(Manuscript.id(), ID);
    assert_eq!(Manuscript.id(), "manuscript");
    assert_eq!(Manuscript.version(), PLATE_VERSION);
    assert_eq!(PLATE_VERSION, 1, "§14.3: every plate but the tapestry is 1");
    assert_eq!(
        Manuscript.requires(),
        Tier::Bytes,
        "§7.11: Tier::Bytes, because the string scanner runs regardless"
    );
    assert_eq!(
        Manuscript.furniture_mode(),
        FurnitureMode::Integral,
        "§7.4.5: a colophon in the lower margin"
    );
    assert_eq!(Manuscript.cost(), CostClass::Medium, "§7.11");
    // §7.2.4: the description says whether the plate is a map or a summary,
    // and §7.11's Bandwidth line says it is both.
    let description = Manuscript.description();
    assert!(description.contains("map:"), "{description}");
    assert!(description.contains("summary:"), "{description}");
    assert!(!description.contains('\t'), "§8.2 is tab-separated");
}

/// §7.4.5's `Integral` contract: the colophon carries at least what the
/// shared band carries.
///
/// Mutation: this is the test that caught a real defect in this PR. The
/// colophon went through a `sanitize` that clamped every string to
/// [`scripture::MAX_VERSE_CHARS`], because the verse clamp and the
/// transliteration were one function; the rendered line stopped after the
/// fingerprint and the plate id, the version and the tool version were
/// silently missing. Restoring the clamp fails here with `the colophon must
/// carry §7.11's twelve hex: "Explicit · manuscript-sample.elf · ELF64 x86_64
/// · 60,000 bytes ·"` — sixty-four characters, cut mid-field.
#[test]
fn the_colophon_carries_everything_the_shared_band_carries() {
    let features = subject(&Shape::ordinary());
    let text = super::colophon_text(&features);
    assert!(
        text.contains("manuscript-sample.elf"),
        "the colophon must name the file: {text:?}"
    );
    assert!(
        text.contains("ELF64 x86_64"),
        "the colophon must carry the format and arch: {text:?}"
    );
    assert!(
        text.contains("60,000 bytes"),
        "the colophon must carry the size: {text:?}"
    );
    assert!(
        text.contains(&features.identity.fingerprint[..super::COLOPHON_FINGERPRINT_CHARS]),
        "the colophon must carry §7.11's twelve hex: {text:?}"
    );
    assert!(
        text.contains("manuscript v1"),
        "the colophon must name the plate: {text:?}"
    );
    assert!(
        text.contains(&format!("exeviz {}", features.tool_version)),
        "the colophon must carry the tool version: {text:?}"
    );
    // …and it is drawn, which is what `--no-furniture` turns off.
    let features = subject(&Shape::ordinary());
    let with = Manuscript
        .render(&features, &RenderOpts::new(512, true))
        .expect("a render")
        .pixmap;
    let without = Manuscript
        .render(&features, &RenderOpts::new(512, false))
        .expect("a render")
        .pixmap;
    assert!(
        moved(&with, &without) > 200,
        "--no-furniture must suppress the colophon; only {} pixels moved",
        moved(&with, &without)
    );
}

// ---------------------------------------------------------------------------
// The hand (§7.11's lettering)
// ---------------------------------------------------------------------------

/// §7.11's pen arithmetic, at the shipped pen: "verticals come out at
/// `cos 34° ≈ 0.83` of the nib width, horizontals at `sin 34° ≈ 0.56`,
/// diagonals parallel to the nib as hairlines".
///
/// Mutation: [`hand::PEN_DEG`] 34 → 0 (a pen held flat, which is what a
/// felt-tip does) fails with `vertical 1.0000000000000000` — and the same
/// mutation takes the horizontal to 0, i.e. every cross-stroke vanishes.
#[test]
fn the_pen_angle_is_what_makes_the_stems_thick() {
    let body = Hand::body(21.0);
    let nib = body.nib();
    let vertical = nib.thickness_along(0.0, 1.0) / nib.width;
    let horizontal = nib.thickness_along(1.0, 0.0) / nib.width;
    assert!(
        (vertical - libm::cos(crate::canvas::radians(hand::PEN_DEG))).abs() < 1e-12,
        "vertical {vertical:.4} is not cos 34°"
    );
    assert!(
        (vertical - 0.829_037_572_555_041_7).abs() < 1e-12,
        "vertical {vertical:.16}"
    );
    assert!(
        (horizontal - 0.559_192_903_470_746_8).abs() < 1e-12,
        "horizontal {horizontal:.16}"
    );
    // A stroke drawn *along* the nib is a hairline — exactly zero, not nearly.
    let (hx, hy) = nib.half();
    assert!(
        nib.thickness_along(hx, hy) < 1e-12,
        "a stroke along the nib has width {}",
        nib.thickness_along(hx, hy)
    );
}

/// §7.11's "`x`-height ≈ 3.6 nib widths, a light textura".
///
/// Mutation: [`hand::NIB_RATIO`] → [`Hand::PROTO_NIB_RATIO`] (0.225, the
/// prototype's) fails with `x-height is 2.8283 nib widths, not 3.6` — a
/// textura a third heavier than §7.11's.
#[test]
fn the_x_height_is_three_point_six_nib_widths() {
    for cap in [5.25, 10.5, 21.0, 42.0, 84.0] {
        let body = Hand::body(cap);
        let ratio = body.x_heights_per_nib();
        assert!(
            (ratio - hand::X_HEIGHTS_PER_NIB).abs() < 1e-12,
            "x-height is {ratio:.4} nib widths, not {}",
            hand::X_HEIGHTS_PER_NIB
        );
    }
    // The prototype's pen, for the comparison the sentence above is about.
    let proto = Hand {
        nib_ratio: Hand::PROTO_NIB_RATIO,
        ..Hand::body(21.0)
    };
    let ratio = proto.x_heights_per_nib();
    assert!(
        (ratio - 2.828_282_828_282_828_4).abs() < 1e-12,
        "the prototype's pen measures {ratio:.16}"
    );
}

/// The two displacements a hand appends to a stem: `(foot, head)`, told apart
/// by direction because the font draws some stems up and some down.
fn ends(stem: &[Point]) -> ((f64, f64), (f64, f64)) {
    let first = (stem[0].x - stem[1].x, stem[0].y - stem[1].y);
    let last = (
        stem[stem.len() - 1].x - stem[stem.len() - 2].x,
        stem[stem.len() - 1].y - stem[stem.len() - 2].y,
    );
    if first.1 > 0.0 {
        (first, last)
    } else {
        (last, first)
    }
}

/// §7.4.1 rule 1 and §7.11: "feet and heads drawn near-perpendicular to the
/// nib (parallel to the pen they are hairlines and invisible)".
///
/// The measurement is on the points the hand **actually produces**: take a
/// glyph whose stem ends at the baseline, find the foot the hand appended,
/// and ask [`Nib::thickness_along`] how thick a stroke in that direction
/// comes out, as a fraction of the nib width. 1.000 is a foot at full width;
/// 0.000 is one that leaves no ink at all.
///
/// Measuring the produced points rather than the rule is the difference
/// between this test and a restatement of the constant: the prototype's
/// hand-tuned offsets are *near* perpendicular and this says how near.
///
/// Mutation: giving the shipped branch of [`Hand::foot_point`] the
/// prototype's offsets — which is what [`Hand::proto_feet`] switches on, and
/// what the prototype did — fails with `the foot is drawn at 0.9187 of the
/// nib, not 1.0`.
#[test]
fn the_feet_are_drawn_along_the_nibs_perpendicular() {
    let body = Hand::body(21.0);
    let nib = body.nib();

    // `I` is one stroke from the baseline to the cap line, so the hand
    // appends a foot at one end and a head at the other and the polyline is
    // four points: head, top, baseline, foot.
    let drawn = body.glyph_polylines('I', Point::new(10.0, 40.0));
    let stem = &drawn[0];
    assert_eq!(stem.len(), 4, "`I` is a stem with a head and a foot");
    // Which end of the polyline is the baseline is the *glyph's* business —
    // the font draws `I` from the baseline up — so the two are told apart by
    // where they point rather than by their index.
    let (foot, head) = ends(stem);
    let shipped_foot = nib.thickness_along(foot.0, foot.1) / nib.width;
    let shipped_head = nib.thickness_along(head.0, head.1) / nib.width;
    assert!(
        (shipped_foot - 1.0).abs() < 1e-12,
        "the foot is drawn at {shipped_foot:.4} of the nib, not 1.0"
    );
    assert!(
        (shipped_head - 1.0).abs() < 1e-12,
        "the head is drawn at {shipped_head:.4} of the nib, not 1.0"
    );
    // The foot leaves the stem down-and-right and the head enters up-and-left,
    // which is the hand a right-handed scribe has.
    assert!(foot.0 > 0.0 && foot.1 > 0.0, "the foot goes {foot:?}");
    assert!(head.0 < 0.0 && head.1 < 0.0, "the head goes {head:?}");

    // The prototype's, measured the same way on the same glyph.
    let proto = Hand {
        proto_feet: true,
        ..body
    };
    let drawn = proto.glyph_polylines('I', Point::new(10.0, 40.0));
    let (foot, head) = ends(&drawn[0]);
    let proto_foot = nib.thickness_along(foot.0, foot.1) / nib.width;
    let proto_head = nib.thickness_along(head.0, head.1) / nib.width;
    assert!(
        (proto_foot - 0.918_689_394_826_165_5).abs() < 1e-12,
        "the prototype's foot measures {proto_foot:.16}"
    );
    assert!(
        (proto_head - 0.915_491_647_879_883_1).abs() < 1e-12,
        "the prototype's head measures {proto_head:.16}"
    );
    assert!(shipped_foot > proto_foot && shipped_head > proto_head);
    // …and the two hands really do put different ink down.
    assert_ne!(
        body.glyph_polylines('n', Point::new(4.0, 30.0)),
        proto.glyph_polylines('n', Point::new(4.0, 30.0)),
        "the two foot rules draw the same skeleton"
    );
}

/// §11.3.1's closed-contour rule, for the book hand's own flattening.
///
/// The hand cannot call [`font::text_polylines`] — it flattens at §7.11's
/// seven facets per turn and applies its own condense and feet — so it snaps
/// full-turn arcs shut itself, through the foundation's [`font::is_full_turn`]
/// rather than a second copy of the predicate. This asserts the property the
/// snap exists for: **a contour is a ring exactly when its arc sweeps a full
/// turn**, at every cap height in the shipping range.
///
/// Mutation: deleting the snap (the `if ring` branch in
/// [`Hand::glyph_polylines`]) fails with `'@' at cap 5.25: 0 rings, 1
/// full-turn contours` — and at that size, where the hairline pass is inside
/// tiny-skia's alpha-modulated regime, the seam is drawn as two caps of ink.
#[test]
fn every_full_turn_contour_of_the_book_hand_comes_back_a_ring() {
    let mut rings = 0_usize;
    let mut turns = 0_usize;
    for cap in [5.25, 10.5, 21.0, 42.0, 213.7] {
        let hand = Hand::body(cap);
        for code in 0x20..=0xFF_u32 {
            let Some(ch) = char::from_u32(code) else {
                continue;
            };
            if !font::has_glyph(ch) {
                continue;
            }
            let expected = font::glyph(ch)
                .strokes()
                .filter(|stroke| match stroke {
                    font::Stroke::Arc {
                        start_deg, end_deg, ..
                    } => font::is_full_turn(*start_deg, *end_deg),
                    font::Stroke::Polyline(_) => false,
                })
                .count();
            let polylines = hand.glyph_polylines(ch, Point::new(3.5, 40.0));
            let found = polylines.iter().filter(|line| is_ring(line)).count();
            assert_eq!(
                found, expected,
                "{ch:?} at cap {cap}: {found} rings, {expected} full-turn contours"
            );
            #[allow(clippy::cast_possible_truncation)]
            {
                rings += found;
                turns += expected;
            }
        }
    }
    // The repertoire's own count, which the font module measures at 83 —
    // asserted here so a glyph gaining or losing a bowl is loud.
    assert_eq!(rings, turns);
    assert_eq!(rings, 83 * 5, "83 full-turn contours at each of five sizes");
}

/// …and the ring is *drawn* closed, which is the half a contour test cannot
/// see (§11.3.1: "a direct measurement of the mechanism").
///
/// **Where the defect is visible is a property of the width, and this plate
/// is always in the regime where it is.** `Canvas::stroke` uses round caps
/// and round joins, so above one device pixel two overlapping caps cover
/// exactly what a join covers and the seam is invisible — measured, at cap 48
/// and a 1.2 px stroke the closed and open contours are **0 pixels** apart.
/// Below one device pixel tiny-skia switches to an alpha-modulated hairline
/// and draws the caps as ink, which is §11.3.1's "visible blot". The body
/// hand's hairline pass is `max(0.20 · nib, 0.85 · scale)`, i.e. **0.2125 px
/// at 512² and 0.85 px at 2048²** — inside that regime at both sizes, and at
/// every size this plate ships.
///
/// Mutation: deleting the snap in [`Hand::glyph_polylines`] means the
/// contour is not a ring at all, and the test fails at its first assertion —
/// ``\`o\` is one full-turn contour / left: 0 / right: 1`` — because the
/// shipped path would then take the open branch. What that erases is measured
/// here: **5 pixels at the 512² body and 16 at the 2048² one**, all of them at
/// the one place the contour meets itself.
#[test]
fn a_snapped_bowl_and_an_open_one_are_different_pixels() {
    // (cap height, hairline width, pixels the seam is worth) — the first two
    // are the shipped body hand at 512² and at 2048².
    for (cap, width, expected) in [(5.25_f64, 0.2125_f64, 5), (21.0, 0.85, 16), (48.0, 1.2, 0)] {
        let hand = Hand::body(cap);
        let closed = hand.glyph_polylines('o', Point::new(cap * 0.4, cap * 1.4));
        assert_eq!(
            closed.iter().filter(|line| is_ring(line)).count(),
            1,
            "`o` is one full-turn contour"
        );
        let ring = &closed[0];
        // The shipped path: one contour, closed.
        let shut = crate::canvas::ring_path(ring).expect("a ring");
        // The control: the same points, stroked open. Built here rather than
        // through `polyline_path`, whose `debug_assert` refuses a ring on
        // purpose — that is §11.3.1's mirror guard, and this is the one
        // caller that wants the wrong answer.
        let open = {
            let mut builder = tiny_skia::PathBuilder::new();
            for (index, point) in ring.iter().enumerate() {
                let (x, y) = point.to_f32();
                if index == 0 {
                    builder.move_to(x, y);
                } else {
                    builder.line_to(x, y);
                }
            }
            builder.finish().expect("an open contour")
        };
        let draw = |path: &tiny_skia::Path| {
            let mut canvas = Canvas::new(96).expect("a canvas");
            canvas.fill(ink::vellum());
            canvas.stroke_path(path, ink::iron_gall(), width);
            canvas.into_pixmap()
        };
        let a = draw(&shut);
        let b = draw(&open);
        let differ = a
            .pixels()
            .iter()
            .zip(b.pixels())
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(
            differ, expected,
            "cap {cap} at {width} px: the seam is {differ} pixels, not {expected}"
        );
        // …and the plate takes the closed branch, which is what
        // `skeleton_path` decides from `is_ring`.
        let through = hand::skeleton_path(&closed).expect("a skeleton");
        let mut canvas = Canvas::new(96).expect("a canvas");
        canvas.fill(ink::vellum());
        canvas.stroke_path(&through, ink::iron_gall(), width);
        assert_eq!(canvas.into_pixmap().data(), a.data());
    }
}

// ---------------------------------------------------------------------------
// The grid (§7.11: "fixed and strict")
// ---------------------------------------------------------------------------

/// §7.11: "**The grid is fixed and strict:** 2 columns, 46 ruled lines."
///
/// **The prototype's count was 46 too, and that is the point of this test
/// rather than an argument against it.** Its rule was
/// `lines = floor(height / px(35))`, and every term of that is proportional
/// to the canvas, so it floors 46.171 to 46 at every size in the range — the
/// count was *derived* and happened to be right. Two things change here: the
/// count is the constant and the leading is derived from it, so the 0.171 of
/// a line the prototype left as slack at the foot of the block is
/// distributed into the 46 rules instead; and the count stops depending on
/// the margins.
///
/// That second half is what the mutation reaches, because a scale-invariant
/// arithmetic cannot be broken by changing the scale: a **5% change to the
/// lower margin** — 286 → 300, the kind of adjustment a print proof produces
/// — takes the prototype's rule to 45 lines at every size while the shipped
/// grid still rules 46. Applied to the shipped [`Grid`], that mutation fails
/// with `512²: 45 ruled lines`.
#[test]
fn the_grid_is_forty_six_ruled_lines_at_every_canvas_size() {
    for size in [512_u32, 1024, 2048, 4096, 8192] {
        let canvas = Canvas::new(size).expect("a canvas");
        let grid = Grid::new(&canvas, 5, 0.0);
        assert_eq!(
            grid.lines, RULED_LINES,
            "{size}²: {} ruled lines",
            grid.lines
        );
        assert_eq!(grid.total_lines(), RULED_LINES * COLUMNS);
        // The leading follows from the lines, not the other way round.
        let height = grid.block_bottom() - grid.y0;
        #[allow(clippy::cast_precision_loss)]
        let expected = height / RULED_LINES as f64;
        assert!(
            (grid.line_h - expected).abs() < 1e-9,
            "{size}²: leading {} against {expected}",
            grid.line_h
        );
        // The prototype's rule, at the shipped margins and at a lower margin
        // 5% deeper. The first is 46 at every size — which is why the change
        // is about robustness — and the second is 45 at every size.
        let writing =
            |bottom: f64| f64::from(size) - canvas.px(super::MARGIN_TOP) - canvas.px(bottom);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let proto = |bottom: f64| (writing(bottom) / canvas.px(35.0)).floor() as usize;
        assert_eq!(
            proto(super::MARGIN_BOT),
            46,
            "{size}²: the prototype's rule"
        );
        assert_eq!(
            proto(300.0),
            45,
            "{size}²: the prototype's rule at a 5% deeper lower margin"
        );
        // The shipped grid does not move when the margin does.
        assert_eq!(grid.lines, 46);
    }
}

/// The page is one composition at every size: every quantity the grid decides
/// is the same fraction of the canvas.
///
/// Mutation: adding half a pixel of absolute leading (`line_h = height / 46 +
/// 0.5`, the shape a hand-tuned nudge has) fails with `1024²:
/// 0.017641813858695652 against 0.018130095108695652`. A *scale-invariant*
/// wrong rule, like the prototype's, does not fail here, which is why the
/// line-count half is the test above.
#[test]
fn the_composition_does_not_depend_on_the_canvas_size() {
    let reference = {
        let canvas = Canvas::new(512).expect("a canvas");
        let grid = Grid::new(&canvas, 7, canvas.px(200.0));
        (
            grid.x0 / 512.0,
            grid.y0 / 512.0,
            grid.column_w / 512.0,
            grid.line_h / 512.0,
            grid.block_right() / 512.0,
            grid.block_bottom() / 512.0,
        )
    };
    for size in [1024_u32, 2048, 4096] {
        let canvas = Canvas::new(size).expect("a canvas");
        let grid = Grid::new(&canvas, 7, canvas.px(200.0));
        let edge = f64::from(size);
        let here = (
            grid.x0 / edge,
            grid.y0 / edge,
            grid.column_w / edge,
            grid.line_h / edge,
            grid.block_right() / edge,
            grid.block_bottom() / edge,
        );
        assert_eq!(
            grid.lines, 46,
            "{size}²: {} lines against 512²'s 46",
            grid.lines
        );
        for (a, b) in [
            (here.0, reference.0),
            (here.1, reference.1),
            (here.2, reference.2),
            (here.3, reference.3),
            (here.4, reference.4),
            (here.5, reference.5),
        ] {
            assert!((a - b).abs() < 1e-12, "{size}²: {a} against {b}");
        }
    }
}

// ---------------------------------------------------------------------------
// The text, and the input that is not text (§7.11, scripture's module docs)
// ---------------------------------------------------------------------------

/// A verse the font cannot draw is transliterated, not dropped and not
/// refused (§7.4.4's rule, applied to untrusted text).
///
/// Mutation: dropping the `has_glyph` arm of [`scripture::sanitize`] and
/// passing the character through fails downstream rather than here — the font
/// answers [`font::FALLBACK`] for it anyway — so the assertion that bites is
/// the *tab*: removing that arm fails with `left: "a?b" / right: "a b"`, and a
/// tab sets as a `?` in the middle of a word.
#[test]
fn an_unprintable_verse_is_transliterated_and_not_dropped() {
    assert_eq!(scripture::sanitize("a\tb"), "a b");
    assert_eq!(
        scripture::sanitize("caf\u{e9}"),
        "caf\u{e9}",
        "Latin-1 passes"
    );
    assert_eq!(scripture::sanitize("\u{4f60}\u{597d}"), "??");
    assert_eq!(scripture::sanitize("\u{1F600}"), "?");
    assert_eq!(scripture::sanitize("\u{0}\u{1}\u{7f}"), "???");
    assert_eq!(scripture::sanitize(""), "");
    // Every character the transliteration emits is one the font can draw,
    // which is §7.4.4's equality read from this side.
    for ch in scripture::sanitize("\u{0}a\u{4f60}\u{ff}~").chars() {
        assert!(font::has_glyph(ch), "{ch:?} is not in the repertoire");
    }
}

/// A record with nothing drawable in it sets no verse and is **counted**
/// (§7.11's hostile-input row 3).
///
/// Mutation: letting an empty text through — deleting `if words.is_empty()`'s
/// early return in [`scripture::compile`] — fails with `index out of bounds:
/// the len is 0 but the index is 0`, which is [`scripture::verse_words`]
/// reaching for the word the punctus attaches to. A verse with no words in it
/// is not a shorter verse; it is not a verse.
#[test]
fn a_verse_with_nothing_drawable_in_it_is_counted_rather_than_set() {
    let mut shape = Shape::ordinary();
    shape.strings = vec![
        (24_096, 0, StringKind::Ascii, String::new()),
        (24_100, 6, StringKind::Ascii, "      ".to_owned()),
        (24_110, 6, StringKind::Ascii, "\u{0}\u{1}\u{2}".to_owned()),
        (
            24_120,
            20,
            StringKind::Ascii,
            "a real verse here ok".to_owned(),
        ),
    ];
    let features = subject(&shape);
    let (blocks, census) = scripture::compile(&features);
    assert_eq!(census.offered, 4);
    assert_eq!(
        census.verses, 2,
        "the NULs transliterate to `???`, which is a word"
    );
    assert_eq!(census.mute, 2, "the empty and the all-space records");
    let words: usize = blocks
        .iter()
        .filter_map(|block| match block {
            Block::Body(words, _) => Some(words.len()),
            Block::Rubric(_) => None,
        })
        .sum();
    assert_eq!(
        words, 6,
        "`???` plus the four words of the real verse, plus…"
    );
    // …and the page still renders.
    let _ = render_at(&features, 512);
}

/// A text longer than the schema's own cap is clamped, not refused (§7.11's
/// hostile-input row 5).
///
/// The clamp is in characters and the schema's cap is in bytes, so it cannot
/// fire on anything `Features::verify` would accept — this is the
/// hand-edited-sidecar case, and the plate's answer is a shorter line rather
/// than an error.
///
/// Mutation: removing the clamp fails with `assertion failed: overlong`, and
/// the typesetter then hyphenates one 4,000-character word across 40 lines of
/// a 92-line page.
#[test]
fn a_text_longer_than_the_schemas_cap_is_clamped_rather_than_refused() {
    let long = "z".repeat(4_000);
    let (text, overlong) = scripture::sanitize_verse(&long);
    assert!(overlong);
    assert_eq!(
        text.chars().count(),
        scripture::MAX_VERSE_CHARS,
        "the verse was set at {} characters",
        text.chars().count()
    );
    // A valid sidecar cannot reach it: 64 bytes is at most 64 characters.
    let (text, overlong) = scripture::sanitize_verse(&"z".repeat(64));
    assert!(!overlong);
    assert_eq!(text.chars().count(), 64);
    // Nor can 64 bytes of multi-byte Latin-1.
    let (_, overlong) = scripture::sanitize_verse(&"\u{e9}".repeat(32));
    assert!(!overlong, "32 characters in 64 bytes is not overlong");

    // End to end. `finalize()` refuses a 4,000-byte text — "exceeds the
    // 64-byte name cap (§3.3)" — so the value is built valid and then
    // hand-edited, which is exactly the sidecar this clamp is for: the CLI
    // calls `verify()` (§9.1) and a caller of the library need not.
    let mut shape = Shape::ordinary();
    shape.strings = vec![(24_096, 4_000, StringKind::Ascii, "placeholder".to_owned())];
    let mut features = subject(&shape);
    features.container.strings.sample[0].text = long;
    assert!(
        features.verify().is_err(),
        "this value is the one `verify()` rejects"
    );
    let (_, census) = scripture::compile(&features);
    assert_eq!(census.overlong, 1);
    let _ = render_at(&features, 512);
}

/// §7.11's **Elision**: "cutting only whole path segments so what remains is
/// a true tail of the original, and two identical strings still elide to two
/// different lines".
///
/// Mutation: dropping the segment search — `cut = shared`, cutting at the
/// shared prefix wherever it happens to end — fails with `an identical string
/// still abbreviates`, because the back-off then consumes the whole tail and
/// the guard refuses the elision outright. Dropping the guard instead fails
/// with `two identical strings elided to ""`.
#[test]
fn the_elision_cuts_only_whole_segments_and_never_the_whole_string() {
    let previous = "/build/.cargo/registry/src/index-1949cf/aho-corasick-1.1.3/src/lib.rs";
    let current = "/build/.cargo/registry/src/index-1949cf/aho-corasick-1.1.3/src/nfa.rs";
    let (shown, elided) = scripture::abbreviate(previous, current);
    assert!(elided);
    assert!(
        current.ends_with(&shown),
        "{shown:?} is not a segment tail of {current:?}"
    );
    // The cut lands after a separator, so the tail begins a segment.
    let cut = current.len() - shown.len();
    assert!(
        matches!(
            current.as_bytes()[cut - 1],
            b'/' | b'\\' | b'.' | b'_' | b'-' | b':' | b' ' | b'@'
        ),
        "the cut at {cut} is inside a segment: {shown:?}"
    );

    // Two identical strings still elide to two different, non-empty lines.
    let (shown, elided) = scripture::abbreviate(current, current);
    assert!(elided, "an identical string still abbreviates");
    assert!(!shown.is_empty(), "two identical strings elided to \"\"");
    assert!(shown.len() >= 4, "{shown:?} is too little to tell apart");

    // Short strings and unrelated ones are left alone.
    assert_eq!(
        scripture::abbreviate("", current),
        (current.to_owned(), false)
    );
    assert_eq!(
        scripture::abbreviate("/unrelated/path", current),
        (current.to_owned(), false)
    );
    assert_eq!(
        scripture::abbreviate("abcdefghijklmnop", "abcdefghijklmnop"),
        ("abcdefghijklmnop".to_owned(), false),
        "below twice ELIDE_MIN nothing is cut"
    );
}

/// **The seventh hostile case: a shared stem that ends inside a character.**
///
/// §7.11 measures the stem in **bytes** and `&str` is indexed in bytes, so
/// the two agree on ASCII and nowhere else. Review found this as a *panic* on
/// a sidecar `Features::verify` accepts — `end byte index 27 is not a char
/// boundary; it is inside 'è' (bytes 26..28)`, at `scripture.rs:439:26` —
/// reached through the front door by `exeviz render --features`, which §9.6
/// makes exit 4 and a bug in exeviz.
///
/// The two halves of the repair are both asserted: it does not panic, and on
/// **ASCII it is unchanged to the byte**, which is what says the fix moved no
/// pixel of any render this tree can produce.
///
/// Mutation: removing either [`scripture::floor_char_boundary`] call brings
/// the panic back. The first fails with `end byte index 27 is not a char
/// boundary; it is inside 'è' (bytes 26..28 of string)`. The second — the
/// **back-off** branch, which indexes `cut − 1` — needs an input with no
/// separator anywhere in the shared run and a multi-byte final character, and
/// the first version of this test did not have one: **the mutation came back
/// green**. With `"a".repeat(26) + "é"` against itself it fails with `end
/// byte index 27 is not a char boundary; it is inside 'é' (bytes 26..28 of
/// string)`.
#[test]
fn the_elision_survives_a_stem_that_ends_inside_a_character() {
    // The reported case, verbatim.
    let previous = "/aaaaaaaaaaaaaaaaaaaaaaaa/\u{e9}";
    let current = "/aaaaaaaaaaaaaaaaaaaaaaaa/\u{e8}";
    assert_eq!(previous.len(), 28, "both are ≥ 2 × ELIDE_MIN bytes");
    let (shown, elided) = scripture::abbreviate(previous, current);
    assert!(
        !elided,
        "the whole tail is one character; there is nothing to cut"
    );
    assert_eq!(shown, current);

    // A rectangle of multi-byte stems, at every length either side of
    // `ELIDE_MIN` and at every scalar width UTF-8 has, so the floor is
    // exercised at offsets 1, 2 and 3 below a boundary.
    for filler in ["a", "\u{e9}", "\u{4f60}", "\u{1F600}"] {
        for repeat in 1..=24_usize {
            let stem = filler.repeat(repeat);
            for (a, b) in [
                ("\u{e9}", "\u{e8}"),
                ("\u{4f60}", "\u{597d}"),
                ("\u{1F600}", "\u{1F601}"),
                ("x", "y"),
            ] {
                let previous = format!("/{stem}/tail-{a}-and-more-text-here");
                let current = format!("/{stem}/tail-{b}-and-more-text-here");
                let (shown, elided) = scripture::abbreviate(&previous, &current);
                assert!(
                    current.ends_with(&shown),
                    "{shown:?} is not a tail of {current:?}"
                );
                if elided {
                    assert!(shown.len() < current.len());
                }
                // …and the whole verse pipeline, not just the cut.
                let words = scripture::verse_words(&shown, 0, StringKind::Ascii, false, 40, elided);
                assert!(!words.is_empty());
            }
        }
    }

    // **The back-off branch needs its own input**, and the first version of
    // this test did not reach it — the mutation came back green, which is the
    // failure mode this file has now caught three times. It runs when the cut
    // would consume all but three bytes, and it indexes `cut − 1`; that is
    // mid-character when the *character ending at the cut* is multi-byte. So:
    // no separator anywhere in the shared run, and a multi-byte tail.
    let no_separator = "a".repeat(26) + "\u{e9}";
    assert_eq!(no_separator.len(), 28, "at least 2 × ELIDE_MIN bytes");
    assert!(
        !no_separator.is_char_boundary(no_separator.len() - 1),
        "the last character must be multi-byte for the back-off to land inside it"
    );
    let (shown, elided) = scripture::abbreviate(&no_separator, &no_separator);
    assert!(!elided, "there is no segment to cut back to");
    assert_eq!(shown, no_separator);
    // …and one where the two differ in that last character, which is the same
    // branch with a shorter shared run.
    let other = "a".repeat(26) + "\u{e8}";
    let (shown, elided) = scripture::abbreviate(&no_separator, &other);
    assert!(!elided);
    assert_eq!(shown, other);

    // The floor itself: a boundary is its own floor, and every offset inside
    // a scalar floors to that scalar's start.
    let text = "a\u{e9}\u{4f60}\u{1F600}b";
    let boundaries: Vec<usize> = (0..=text.len())
        .filter(|index| text.is_char_boundary(*index))
        .collect();
    assert_eq!(boundaries, [0, 1, 3, 6, 10, 11]);
    for index in 0..=text.len() {
        let floored = scripture::floor_char_boundary(text, index);
        assert!(
            text.is_char_boundary(floored),
            "{index} floored to {floored}"
        );
        assert!(floored <= index);
        assert!(
            (index - floored) <= 3,
            "a scalar is at most four bytes: {index} → {floored}"
        );
    }
    assert_eq!(scripture::floor_char_boundary(text, 999), text.len());

    // **On ASCII the fix is a no-op to the byte**, which is why no golden
    // moved: `floor_char_boundary` is the identity on an all-ASCII string.
    for index in 0..=32_usize {
        let ascii = "/build/.cargo/registry/src/index";
        assert_eq!(scripture::floor_char_boundary(ascii, index), index);
    }
}

/// §7.11's **Versal thinning**: "versals go to verses of ≥ 17 bytes that are
/// more than one word, to every third bare name, and always to a gilded
/// import".
///
/// Measured on two synthetic pages of 300 verses each, which is the
/// discrimination the rule is for: a litany of bare names keeps **one in
/// three** capitals and a page of prose keeps **all** of them.
///
/// Mutation: dropping the thinning entirely — the versal condition becomes
/// `len >= VERSAL_MIN_LEN`, which is what a page looks like before the rule
/// exists — fails with `a litany of 300 bare names kept 299 versals, not 99`.
/// That is §7.11's highlighter, as a number: three capitals in four rather
/// than one in three.
#[test]
fn the_versal_rule_thins_a_litany_and_spares_a_page_of_prose() {
    let litany = subject(&Shape::litany(300));
    let (_, census) = scripture::compile(&litany);
    assert_eq!(census.verses, 300);
    assert_eq!(
        census.versals, 99,
        "a litany of 300 bare names kept {} versals, not 99",
        census.versals
    );
    // 100 verses in three earn a versal and the book's first gives its
    // capital to the champ, which is where the hundredth went.

    let prose = subject(&Shape::prose(300));
    let (_, census) = scripture::compile(&prose);
    assert_eq!(census.verses, 300);
    assert_eq!(
        census.versals, 299,
        "a page of 300 prose verses kept {} versals, not 299",
        census.versals
    );

    // The length floor is 17 bytes, and it is read off the schema's `len`
    // rather than off the truncated text.
    let short = scripture::verse_words("hello there", 1, StringKind::Ascii, false, 11, false);
    assert!(
        short[0].versal.is_none(),
        "an 11-byte verse is not a versal"
    );
    let long = scripture::verse_words("hello there", 1, StringKind::Ascii, false, 17, false);
    assert_eq!(long[0].versal, Some(Voice::Blue), "17 bytes is the floor");
    // …and a gilded import always gets one, whatever its length.
    let gilt = scripture::verse_words("open", 1, StringKind::Ascii, true, 4, false);
    assert_eq!(gilt[0].versal, Some(Voice::Gold));
    // An elided verse opens with the abbreviation stroke instead.
    let elided = scripture::verse_words("tail", 1, StringKind::Ascii, false, 90, true);
    assert_eq!(elided[0].text, "~");
    assert_eq!(elided[0].voice, Voice::Red);
    assert!(elided.iter().all(|word| word.versal.is_none()));
}

/// §7.11: "closed with a punctus — vermilion for `Ascii`, lapis for
/// `Utf16Le`".
///
/// Mutation: mapping both kinds to `Voice::Red` fails with
/// `left: Some(Red), right: Some(Blue)` — and the page then says nothing
/// about which half of the world a string came from.
#[test]
fn the_punctus_tells_the_two_encodings_apart() {
    let ascii = scripture::verse_words("some words here", 0, StringKind::Ascii, false, 20, false);
    assert_eq!(ascii.last().expect("a word").punctus, Some(Voice::Red));
    let utf16 = scripture::verse_words("some words here", 0, StringKind::Utf16Le, false, 20, false);
    assert_eq!(utf16.last().expect("a word").punctus, Some(Voice::Blue));
    // Every verse closes with one.
    let features = subject(&Shape::ordinary());
    let (blocks, census) = scripture::compile(&features);
    let punctus: usize = blocks
        .iter()
        .filter_map(|block| match block {
            Block::Body(words, _) => Some(words.iter().filter(|w| w.punctus.is_some()).count()),
            Block::Rubric(_) => None,
        })
        .sum();
    assert_eq!(punctus, census.verses, "one punctus per verse");
}

/// §7.11: "**gold versals** — verses whose text *is* an imported symbol
/// name".
///
/// Mutation: comparing against the *library* rather than the symbol fails
/// with `only the two exact symbol names / left: 1 / right: 2` — the one that
/// survives is the verse whose text is `libc.so.6`, which is a library name
/// and not a symbol.
#[test]
fn a_gilded_verse_is_one_whose_text_is_an_imported_symbol() {
    let mut shape = Shape::ordinary();
    shape.strings = vec![
        // The book's first verse gives its opening letter to the champ, so a
        // gilded verse in that position is drawn as a gold champ instead —
        // which is why the plain one goes first here.
        (
            24_200,
            20,
            StringKind::Ascii,
            "an opening verse xxx".to_owned(),
        ),
        (24_300, 6, StringKind::Ascii, "memcpy".to_owned()),
        (24_400, 6, StringKind::Ascii, "malloc".to_owned()),
        (
            24_500,
            20,
            StringKind::Ascii,
            "memcpy is mentioned".to_owned(),
        ),
        (24_600, 9, StringKind::Ascii, "libc.so.6".to_owned()),
        (24_700, 7, StringKind::Ascii, "nothing".to_owned()),
    ];
    let features = subject(&shape);
    let (blocks, census) = scripture::compile(&features);
    assert_eq!(census.gilt, 2, "only the two exact symbol names");
    let gold: usize = blocks
        .iter()
        .filter_map(|block| match block {
            Block::Body(words, _) => Some(
                words
                    .iter()
                    .filter(|w| w.versal == Some(Voice::Gold))
                    .count(),
            ),
            Block::Rubric(_) => None,
        })
        .sum();
    assert_eq!(gold, 2);
}

/// §7.11: "**books** — the `Section` each string's `file_off` falls in", and
/// the rubric names it.
///
/// Mutation: dropping the `section != current` guard — one rubric per string
/// — fails with `header, rodata, and nowhere / left: 4 / right: 3`, one book
/// per verse.
#[test]
fn the_books_are_the_sections_the_offsets_fall_in() {
    let mut shape = Shape::ordinary();
    shape.strings = vec![
        (
            100,
            20,
            StringKind::Ascii,
            "one in the header xx".to_owned(),
        ),
        (
            24_200,
            20,
            StringKind::Ascii,
            "two in the rodata xx".to_owned(),
        ),
        (
            24_300,
            20,
            StringKind::Ascii,
            "three in rodata xxxx".to_owned(),
        ),
        (
            900_000,
            20,
            StringKind::Ascii,
            "four in nothing at all".to_owned(),
        ),
    ];
    let features = subject(&shape);
    let (blocks, census) = scripture::compile(&features);
    assert_eq!(census.books, 3, "header, rodata, and nowhere");
    let rubrics: Vec<String> = blocks
        .iter()
        .filter_map(|block| match block {
            Block::Rubric(words) => Some(
                words
                    .iter()
                    .map(|word| word.text.clone())
                    .collect::<Vec<_>>()
                    .join(" "),
            ),
            Block::Body(_, _) => None,
        })
        .collect();
    assert_eq!(rubrics[0], "Incipit liber .header");
    assert_eq!(rubrics[1], "Incipit liber .rodata");
    assert_eq!(
        rubrics[2], "Incipit liber sine loco",
        "a byte no section claims still opens a book"
    );
}

// ---------------------------------------------------------------------------
// §12.3's caps (§11.8.1 rule 3)
// ---------------------------------------------------------------------------

/// §11.8.1 rule 3's **pair**, on the one cap a committed fixture can bind: a
/// render that binds it reports it, and a render that does not is missing the
/// key entirely.
///
/// The control is the sharpest available — 46 function-target call edges and
/// 47 — because both draw the same border and the same vine and differ by one
/// stalk that was never going to fit.
///
/// Mutation: `edges.len() > MAX_STALKS` → `>=` fails with
/// `46 edges must not bind the stalk cap`; reporting unconditionally fails
/// the same assertion; never reporting fails with `47 edges must bind it`.
#[test]
fn the_stalk_cap_is_reported_only_when_it_binds() {
    let with = |count: u32| {
        let mut shape = Shape::ordinary();
        shape.functions = (0..count + 1)
            .map(|index| (1 + index % 7, 30 + index, index % 5, 100))
            .collect();
        shape.edges = (0..count)
            .map(|index| (0, index + 1, 1 + index % 3))
            .collect();
        let features = subject(&shape);
        describe(&features)
    };
    let clear = with(46);
    assert!(
        !clear.caps.contains(super::CAP_STALKS),
        "46 edges must not bind the stalk cap: {:?}",
        clear.caps.names()
    );
    assert_eq!(clear.stalks, 46);
    assert!(clear.caps.is_empty(), "nothing else bound either");

    let bound = with(47);
    assert!(
        bound.caps.contains(super::CAP_STALKS),
        "47 edges must bind it: {:?}",
        bound.caps.names()
    );
    assert_eq!(bound.stalks, ornament::MAX_STALKS);
    assert_eq!(bound.stalks_offered, 47);
    // …and the PNG key is the plate's §12.3 row order, not alphabetical.
    assert_eq!(bound.caps.names(), [super::CAP_STALKS]);
}

/// §11.8.1 rule 3's **headroom** half, for the two caps no committed fixture
/// can reach: drive them to their densest reachable parameters and assert
/// they behave at the edge.
///
/// The corpus cannot reach either — the largest committed string sample is
/// 316 of 512 (62%) and the largest import table has 3 libraries of 24
/// (13%) — so the day one binds is the day this test says so, from a
/// synthetic subject at 511/512/513 records and 23/24/25 libraries.
///
/// Mutation: capping verses with `take(MAX_VERSES + 1)` fails with
/// `513 records must be cut to 512`; reporting the verse cap at 512 offered
/// records fails with `exactly 512 records is not the cap binding`.
#[test]
fn the_two_caps_no_fixture_can_reach_are_driven_to_their_edge() {
    let verses = |count: usize| {
        let mut shape = Shape::litany(count);
        shape.strings.truncate(count);
        let features = subject(&shape);
        describe(&features)
    };
    let under = verses(511);
    assert_eq!(under.census.kept, 511);
    assert!(!under.caps.contains(super::CAP_VERSES));
    let exact = verses(512);
    assert_eq!(exact.census.kept, 512);
    assert!(
        !exact.caps.contains(super::CAP_VERSES),
        "exactly 512 records is not the cap binding"
    );
    // 513 records cannot survive `Features::verify` (§3.3 caps the sample at
    // 512), so the cap is driven through `compile` on a value built by hand —
    // which is the only way a plate can meet it, and the reason the plate
    // caps rather than trusting the schema.
    let mut features = subject(&Shape::litany(512));
    let extra = features.container.strings.sample[0].clone();
    features.container.strings.sample.push(extra);
    let (_, census) = scripture::compile(&features);
    assert_eq!(
        census.kept,
        scripture::MAX_VERSES,
        "513 records must be cut to {}",
        scripture::MAX_VERSES
    );
    assert!(census.verses_capped());

    let libraries = |count: usize| {
        let mut shape = Shape::ordinary();
        shape.imports = (0..count)
            .map(|index| {
                (
                    format!("lib{index:03}.so"),
                    format!("symbol_{index}"),
                    #[allow(clippy::cast_possible_truncation)]
                    {
                        count as u32 - index as u32
                    },
                )
            })
            .collect();
        let features = subject(&shape);
        describe(&features)
    };
    let under = libraries(23);
    assert_eq!(under.medallions, 23);
    assert!(!under.caps.contains(super::CAP_MEDALLIONS));
    let exact = libraries(24);
    assert_eq!(exact.medallions, 24);
    assert!(!exact.caps.contains(super::CAP_MEDALLIONS));
    let over = libraries(25);
    assert_eq!(over.medallions, ornament::MAX_MEDALLIONS);
    assert_eq!(over.medallions_offered, 25);
    assert!(over.caps.contains(super::CAP_MEDALLIONS));
    assert_eq!(over.caps.names(), [super::CAP_MEDALLIONS]);
}

/// §12.3's obligation on a plate whose report could differ between two canvas
/// sizes: this one's cannot, because nothing on the cap path reads
/// [`RenderOpts`].
///
/// Mutation: making any cap a function of `opts.size` fails here with
/// `512² reported ["manuscript_stalks"] and 2048² reported []`, and would
/// oblige a `CAP_SIZE_WITNESSES` row in `tests/support/mod.rs`.
#[test]
fn the_cap_report_does_not_depend_on_the_canvas_size() {
    let mut shape = Shape::ordinary();
    shape.functions = (0..60)
        .map(|index| (1 + index % 7, 30 + index, index % 5, 100))
        .collect();
    shape.edges = (0..59).map(|index| (0, index + 1, 1 + index % 3)).collect();
    let features = subject(&shape);
    let at = |size: u32| {
        Manuscript
            .render(&features, &RenderOpts::new(size, true))
            .expect("a render")
            .caps
    };
    let small = at(512);
    let large = at(2048);
    assert_eq!(
        small.names(),
        large.names(),
        "512² reported {:?} and 2048² reported {:?}",
        small.names(),
        large.names()
    );
    assert_eq!(small.names(), [super::CAP_STALKS]);
    // …and `describe` agrees with the render, which is what lets every other
    // test in this file measure caps without rasterising.
    assert_eq!(describe(&features).caps.names(), small.names());
}

/// §12.3's selection orders: `schema order`, `(count desc)`, `(summed
/// call_count desc)`, each with a tie-break that makes it total (§10.10).
///
/// Mutation: sorting stalks by callee index instead of by count fails with
/// `the heaviest edge is not the first stalk: 3 against 9`; dropping the
/// medallion tie-break makes two libraries of equal weight order by
/// insertion, which fails with `left: "libb.so", right: "liba.so"` on the
/// shuffled input below.
#[test]
fn the_selection_orders_are_the_ones_the_design_gives() {
    let mut shape = Shape::ordinary();
    shape.functions = (0..12)
        .map(|index| (1 + index, 30 + index, index % 4, 100))
        .collect();
    shape.edges = vec![(0, 1, 3), (0, 2, 9), (0, 3, 9), (0, 4, 1)];
    let features = subject(&shape);
    let (stalks, capped) = ornament::stalks(&features);
    assert!(!capped);
    assert_eq!(
        stalks[0].count, 9,
        "the heaviest edge is not the first stalk: {} against 9",
        stalks[0].count
    );
    // Ties break on the seeding index, ascending, so the order is total.
    assert_eq!(stalks[0].seed_index, 2);
    assert_eq!(stalks[1].seed_index, 3);
    assert_eq!(stalks[2].count, 3);
    assert_eq!(stalks[3].count, 1);

    // Medallions: summed `call_count` desc, library asc.
    let mut shape = Shape::ordinary();
    shape.imports = vec![
        ("libb.so".to_owned(), "one".to_owned(), 0),
        ("liba.so".to_owned(), "two".to_owned(), 0),
        ("libc.so".to_owned(), "three".to_owned(), 0),
        ("libc.so".to_owned(), "four".to_owned(), 0),
    ];
    // `finalize()` recomputes `call_count` from the call graph, so the volume
    // is stated where the schema states it (§3.3).
    shape.import_edges = vec![(0, 0, 4), (1, 1, 4), (2, 2, 40), (3, 3, 1)];
    let features = subject(&shape);
    let (medallions, capped) = ornament::medallions_of(&features);
    assert!(!capped);
    assert_eq!(medallions[0].library, "libc.so");
    assert_eq!(
        medallions[0].weight, 43,
        "two imports summed, plus one each"
    );
    assert_eq!(medallions[1].library, "liba.so");
    assert_eq!(medallions[2].library, "libb.so");
}

// ---------------------------------------------------------------------------
// §7.11's ornament rules, each against the defect it names
// ---------------------------------------------------------------------------

/// §7.11: "A bar-border compartment is drawn by walking each edge separately,
/// **never as the axis-aligned box of its two endpoints** — corner
/// compartments become enormous squares that eat the text."
///
/// Both halves are measured. A compartment that straddles a corner comes back
/// as two rectangles under the shipped rule and one under the defect, and the
/// defect's box is **7.3 times** the painted area and lands **inside the
/// writing block**, which is what "eat the text" means as a number.
///
/// Mutation: making the `PerEdge` arm walk one interval instead of the
/// border's four edges collapses every compartment to one rectangle and fails
/// here with `some compartment straddles a corner` — after it, none does.
/// Drawing the plate under [`Bar::EndpointBox`] moves 1.05% of the pixels of
/// a real 512² `ls` render.
#[test]
fn the_corner_compartment_is_two_rectangles_and_not_one_square() {
    let border = Border {
        x0: 100.0,
        y0: 100.0,
        x1: 900.0,
        y1: 940.0,
        bar: 17.0,
    };
    // Five compartments over a perimeter of 3,280 cannot avoid the corners.
    let shipped = ornament::compartments(border, 5, Bar::PerEdge);
    let defect = ornament::compartments(border, 5, Bar::EndpointBox);
    assert_eq!(shipped.len(), 5);
    assert_eq!(defect.len(), 5);

    let area = |pieces: &[(f64, f64, f64, f64)]| -> f64 {
        pieces
            .iter()
            .map(|(x0, y0, x1, y1)| (x1 - x0) * (y1 - y0))
            .sum()
    };
    let straddling = shipped
        .iter()
        .position(|pieces| pieces.len() > 1)
        .expect("some compartment straddles a corner");
    assert_eq!(
        shipped[straddling].len(),
        2,
        "a corner compartment is {} rectangles, not 2",
        shipped[straddling].len()
    );
    assert_eq!(defect[straddling].len(), 1);
    let ratio = area(&defect[straddling]) / area(&shipped[straddling]);
    assert!(
        ratio > 5.0,
        "the endpoint box is only {ratio:.1}× the painted area"
    );

    // …and it lands inside the writing block, which the shipped one never
    // does: every shipped piece is within a bar's width of the border.
    let inside = (border.x0 + border.bar, border.y0 + border.bar);
    let (bx0, by0, bx1, by1) = defect[straddling][0];
    assert!(
        bx1 > inside.0 && by1 > inside.1 && bx0 < border.x1 && by0 < border.y1,
        "the endpoint box {:?} does not reach the text",
        defect[straddling][0]
    );
    for pieces in &shipped {
        for (x0, y0, x1, y1) in pieces {
            let thin = (x1 - x0).min(y1 - y0);
            assert!(
                thin <= border.bar + 1e-9,
                "a shipped compartment is {thin} across, wider than the bar"
            );
        }
    }
    // One compartment per section, whatever the count (§7.11's element table).
    for count in [1_usize, 2, 3, 4, 7, 13, 29, 64] {
        assert_eq!(
            ornament::compartments(border, count, Bar::PerEdge).len(),
            count
        );
    }
}

/// §7.11: "Acanthus is **not** a ribbon: a smooth envelope over a curved
/// spine gives a sausage, and a leaf needs a lobed, asymmetric profile."
///
/// Measured as the two properties the sentence names — **lobing** (the
/// profile crosses its own mean several times) and **asymmetry** (the two
/// sides are different widths) — against [`Leafing::Ribbon`], the sausage
/// kept as a live control.
///
/// **The profile comes from [`ornament::lobing`], the function the drawing
/// calls.** The first version of this test recomputed the arithmetic here and
/// the mutation below came back *green*: a test carrying its own copy of the
/// mechanism cannot notice the mechanism changing. That is this plate's
/// instance of §11.8.1 rule 1's "nearly vacuous assertion", and it was caught
/// by running the mutation rather than by reading the test.
///
/// Mutation: making [`ornament::lobing`]'s `Acanthus` arm return the ribbon's
/// `(1.0, 1.0)` fails with `a leaf's profile crosses its mean 2 times, not at
/// least 4 (lobes 2)`, and moves 2.44% of the pixels of a 512² `ls` render.
#[test]
fn a_leaf_is_lobed_and_a_ribbon_is_not() {
    // The same 44 steps and the same two functions `acanthus` walks.
    let profile = |leafing: Leafing, lobes: f64| -> (usize, f64) {
        let steps = 44_usize;
        let mut widths = Vec::with_capacity(steps + 1);
        let mut asymmetry = 0.0_f64;
        for step in 0..=steps {
            #[allow(clippy::cast_precision_loss)]
            let t = step as f64 / steps as f64;
            let (up, down) = ornament::lobing(leafing, lobes, t);
            widths.push(ornament::envelope(t) * up);
            asymmetry += (up - down).abs();
        }
        #[allow(clippy::cast_precision_loss)]
        let mean = widths.iter().sum::<f64>() / widths.len() as f64;
        let crossings = widths
            .windows(2)
            .filter(|pair| (pair[0] - mean) * (pair[1] - mean) < 0.0)
            .count();
        #[allow(clippy::cast_precision_loss)]
        (crossings, asymmetry / widths.len() as f64)
    };

    for lobes in [2.0_f64, 3.0, 4.0] {
        let (crossings, asymmetry) = profile(Leafing::Acanthus, lobes);
        assert!(
            crossings >= 4,
            "a leaf\'s profile crosses its mean {crossings} times, not at least 4 (lobes {lobes})"
        );
        assert!(
            asymmetry > 0.10,
            "a leaf\'s two sides differ by {asymmetry:.4}, which is a ribbon"
        );
        let (crossings, asymmetry) = profile(Leafing::Ribbon, lobes);
        assert_eq!(
            crossings, 2,
            "the sausage crosses its mean twice, as a hump does"
        );
        assert!(
            asymmetry < 1e-12,
            "the sausage is symmetric by construction"
        );
    }
    // …and the two draw different pictures, which is the half a profile
    // cannot say.
    let features = subject(&Shape::ordinary());
    let opts = RenderOpts::new(512, true);
    let leafy = render_leaf(
        &features,
        &opts,
        Leaf::Page,
        Bar::PerEdge,
        Leafing::Acanthus,
    )
    .expect("a render")
    .pixmap;
    let sausage = render_leaf(&features, &opts, Leaf::Page, Bar::PerEdge, Leafing::Ribbon)
        .expect("a render")
        .pixmap;
    assert!(
        moved(&leafy, &sausage) > 1_000,
        "the leaf and the sausage differ by only {} pixels",
        moved(&leafy, &sausage)
    );
}

/// §7.11: "The great initial's bowl fills solid at `nib = 0.165 × cap`; widen
/// the letter and thin the pen."
///
/// Both clauses, measured on the shipped fit. The first is the constant. The
/// second is the one the prototype had **backwards** — it multiplied the nib
/// by the widening — and it is also the one whose prototype form never fired
/// at all: [`ornament::proto_fatten`] compares a letter's *advance* against
/// 14 font units, and the narrowest uppercase letter in the repertoire is
/// `I` at exactly 14, so it returns 1.0 for every letter this plate can
/// choose. The shipped rule measures the drawn ink instead, so it fires.
///
/// Mutation: `pen.nib_ratio /= widen` → `*= widen` in
/// [`ornament::fit_letter`] fails with `a widened letter must thin the pen:
/// the nib went from 0.1650 to 0.4290 of cap`. Deleting the widening
/// altogether fails with `'I' must be widened to fill its field, and was
/// widened by 1.0000`.
#[test]
fn the_great_initials_pen_thins_as_the_letter_widens() {
    assert!(
        (ornament::GREAT_NIB_RATIO - 0.165).abs() < 1e-12,
        "§7.11 fixes the ratio at 0.165"
    );
    // The prototype's rule, over every letter this plate can choose: inert.
    for code in b'A'..=b'Z' {
        let letter = char::from(code);
        assert!(
            (ornament::proto_fatten(letter, 2.6) - 1.0).abs() < 1e-12,
            "the prototype's rule widened {letter:?} by {}",
            ornament::proto_fatten(letter, 2.6)
        );
    }
    assert!(
        (font::advance('I') - 14.0).abs() < 1e-12,
        "`I`'s advance is {}, and 14 is the prototype's own threshold",
        font::advance('I')
    );

    // The shipped rule, on a square-ish field: a narrow letter is widened and
    // its pen is thinned by the same factor.
    let field = (100.0, 100.0, 340.0, 350.0);
    let base = |_letter: char| Hand {
        cap_px: (field.3 - field.1) * 0.5,
        condense: 1.0,
        tracking: 0.0,
        facets: 34,
        nib_ratio: ornament::GREAT_NIB_RATIO,
        pen_deg: 22.0,
        foot: 3.4,
        proto_feet: false,
    };
    let (narrow, _) = ornament::fit_letter(base('I'), 'I', field, ornament::GREAT_WIDEN_MAX);
    assert!(
        narrow.condense > 1.5,
        "`I` must be widened to fill its field, and was widened by {:.4}",
        narrow.condense
    );
    assert!(
        narrow.nib_ratio < ornament::GREAT_NIB_RATIO,
        "a widened letter must thin the pen: the nib went from {:.4} to {:.4} of cap",
        ornament::GREAT_NIB_RATIO,
        narrow.nib_ratio
    );
    assert!(
        (narrow.condense * narrow.nib_ratio - ornament::GREAT_NIB_RATIO).abs() < 1e-12,
        "the pen thins by exactly the widening: {:.6} × {:.6}",
        narrow.condense,
        narrow.nib_ratio
    );
    // The widening is a *ratio of aspects*, so a letter already as wide as
    // its field is not widened at all and keeps §7.11's ratio to the bit. `M`
    // in a tall field is that case; `M` in a square one is widened by 1.3655,
    // which is the rule doing what it is for.
    let tall = (100.0, 100.0, 190.0, 350.0);
    let (wide, _) = ornament::fit_letter(base('M'), 'M', tall, ornament::GREAT_WIDEN_MAX);
    assert!(
        (wide.condense - 1.0).abs() < 1e-12,
        "`M` in a tall field was widened by {:.4}",
        wide.condense
    );
    assert!((wide.nib_ratio - ornament::GREAT_NIB_RATIO).abs() < 1e-12);
    // …and a wide letter is widened less than a narrow one in the same field.
    let (square_m, _) = ornament::fit_letter(base('M'), 'M', field, ornament::GREAT_WIDEN_MAX);
    assert!(
        square_m.condense < narrow.condense,
        "`M` widened by {:.4} and `I` by {:.4}",
        square_m.condense,
        narrow.condense
    );
    // The bound holds: nothing is widened past §7.11's ceiling.
    for code in b'A'..=b'Z' {
        let letter = char::from(code);
        let (pen, _) = ornament::fit_letter(base(letter), letter, field, ornament::GREAT_WIDEN_MAX);
        assert!(
            pen.condense <= ornament::GREAT_WIDEN_MAX + 1e-12,
            "{letter:?} widened by {:.4}",
            pen.condense
        );
    }
}

/// §7.11: "`branch_count` the number of white penwork sprays" — and the
/// quantity has to *reach the page*.
///
/// The prototype's mapping was `clamp(3, 14)` on the raw count. Measured over
/// the four fast fixtures and the three dogfood binaries, every champ
/// function's `branch_count` is either 0–2 or 47–475, so that clamp answered
/// 3 or 14 and nothing else — and answered the *same* number for `cyclomatic`
/// on all seven, which is how the inertness was found: the
/// [`Port::proto_champ_sprays`] switch moved **0.00%** of the pixels of every
/// one of them. §7.11's element table asks for three distinct quantities on
/// this element and the prototype delivered two.
///
/// Mutation: restoring `clamp(3, 14)` on the raw count — i.e. making
/// [`ornament::spray_count`] the prototype's — fails with `47 branches and
/// 253 branches must not draw the same champ: 14 against 14`.
#[test]
fn the_branch_count_reaches_the_page_as_sprays() {
    // The champs the corpus actually has, at both ends.
    assert_eq!(ornament::spray_count(0), 3, "a function with no branches");
    assert_eq!(ornament::spray_count(1), 5);
    assert_eq!(ornament::spray_count(2), 5);
    assert_eq!(ornament::spray_count(47), 11);
    assert_eq!(ornament::spray_count(135), 14);
    assert_eq!(ornament::spray_count(253), 15);
    assert_eq!(ornament::spray_count(475), 16);
    // The two ends of the corpus draw different champs, which is the whole
    // claim.
    assert_ne!(
        ornament::spray_count(47),
        ornament::spray_count(253),
        "47 branches and 253 branches must not draw the same champ: {} against {}",
        ornament::spray_count(47),
        ornament::spray_count(253)
    );
    // The prototype's mapping, for the comparison above.
    let proto = |branches: u32| (branches.min(14) as usize).max(3);
    assert_eq!(proto(47), proto(253), "the prototype's clamp");
    assert_eq!(proto(0), proto(2));
    // Monotone, and the ceiling is **load-bearing rather than tautological**:
    // `MIN_SPRAYS..=MAX_SPRAYS` would be asserting the clamp the function ends
    // in, which is the vacuous shape this file has already caught twice. What
    // is asserted instead is that the *unclamped* formula leaves the range —
    // `3 + round(1.5 · log2(1 + u32::MAX))` is 51 — so a champ panel's room is
    // enforced by something rather than by nothing.
    let mut previous = 0;
    for branches in [0_u32, 1, 3, 7, 15, 31, 63, 127, 255, 511, 4_095, u32::MAX] {
        let sprays = ornament::spray_count(branches);
        assert!(
            sprays >= previous,
            "{branches} sprays fewer than {previous}"
        );
        previous = sprays;
    }
    let unclamped = 3.0 + libm::round(1.5 * libm::log2(1.0 + f64::from(u32::MAX)));
    assert!(
        (unclamped - 51.0).abs() < 1e-12,
        "the unclamped formula reaches {unclamped}"
    );
    #[allow(clippy::cast_precision_loss)]
    let ceiling = ornament::MAX_SPRAYS as f64;
    assert!(
        unclamped > ceiling,
        "the ceiling is never reached, so it is not doing anything"
    );
    assert_eq!(ornament::spray_count(u32::MAX), ornament::MAX_SPRAYS);
    assert_eq!(ornament::spray_count(0), ornament::MIN_SPRAYS);
}

/// The great initial is a letter *in* a field, not a second frame.
///
/// [`ornament::fit_letter`] measures the **nib's track** rather than the
/// advance width, because a broad pen overhangs its skeleton by half a nib on
/// every side plus its feet. This asserts what the fit is for: the ink clears
/// the field's edge on all four sides, for every letter the plate can choose.
///
/// Mutation: fitting by [`Hand::width_of`] — the advance width, which is what
/// this port shipped for one render — fails with `'L' overhangs its field by
/// 27.05 px on the left`, and the letter merges into the gold frame it is
/// supposed to sit inside.
#[test]
fn the_great_initial_does_not_touch_its_own_frame() {
    let field = (100.0, 100.0, 340.0, 350.0);
    for letter in ['A', 'I', 'L', 'M', 'O', 'W', 'Q', '1', '?'] {
        let (pen, origin) = ornament::fit_letter(
            Hand {
                cap_px: (field.3 - field.1) * 0.5,
                condense: 1.0,
                tracking: 0.0,
                facets: 34,
                nib_ratio: ornament::GREAT_NIB_RATIO,
                pen_deg: 22.0,
                foot: 3.4,
                proto_feet: false,
            },
            letter,
            field,
            ornament::GREAT_WIDEN_MAX,
        );
        let polylines = pen.polylines(&letter.to_string(), origin);
        let path = font::nib::nib_path(&polylines, pen.nib()).expect("a track");
        let bounds = path.bounds();
        let slack = 1e-3;
        assert!(
            f64::from(bounds.left()) >= field.0 - slack,
            "{letter:?} overhangs its field by {:.2} px on the left",
            field.0 - f64::from(bounds.left())
        );
        assert!(f64::from(bounds.top()) >= field.1 - slack, "{letter:?} top");
        assert!(
            f64::from(bounds.right()) <= field.2 + slack,
            "{letter:?} overhangs its field by {:.2} px on the right",
            f64::from(bounds.right()) - field.2
        );
        assert!(
            f64::from(bounds.bottom()) <= field.3 + slack,
            "{letter:?} bottom"
        );
        // …and it fills the field in at least one axis, so the fit is a fit
        // rather than a shrink.
        let fills = (f64::from(bounds.width()) / (field.2 - field.0))
            .max(f64::from(bounds.height()) / (field.3 - field.1));
        assert!(
            fills > 0.98,
            "{letter:?} fills only {fills:.3} of its field"
        );
    }
}

/// §7.11: "growth directions are clamped to the outward hemisphere so no leaf
/// curls back over the writing", and "vine tendrils are clamped to the room
/// between the border and the page edge".
///
/// Mutation: removing [`ornament::outward_only`]'s clamp fails with
/// `a growth direction 180.0° from outward survived`; removing
/// [`ornament::room_outward`]'s bound lets a stalk 1,000 px long grow off a
/// 512 px leaf, which fails with `room 1000.0 exceeds the page`.
#[test]
fn a_stalk_grows_outward_and_stays_on_the_leaf() {
    let max_dev = crate::canvas::radians(88.0);
    for outward_deg in [0.0_f64, 90.0, 180.0, 270.0] {
        let outward = crate::canvas::radians(outward_deg);
        for wanted_deg in [-180.0_f64, -90.0, -1.0, 0.0, 1.0, 90.0, 179.0, 359.0] {
            let wanted = crate::canvas::radians(wanted_deg);
            let got = ornament::outward_only(wanted, outward, max_dev);
            let mut delta = got - outward;
            while delta > core::f64::consts::PI {
                delta -= core::f64::consts::TAU;
            }
            while delta < -core::f64::consts::PI {
                delta += core::f64::consts::TAU;
            }
            assert!(
                delta.abs() <= max_dev + 1e-12,
                "a growth direction {:.1}° from outward survived",
                delta.to_degrees()
            );
        }
    }
    // The room is bounded by the page, from every point and in every
    // direction.
    let canvas = Canvas::new(512).expect("a canvas");
    let size = 512.0_f64;
    for at in [
        Point::new(30.0, 30.0),
        Point::new(256.0, 40.0),
        Point::new(480.0, 480.0),
        Point::new(0.0, 256.0),
    ] {
        for degrees in (0..360).step_by(15) {
            #[allow(clippy::cast_precision_loss)]
            let angle = crate::canvas::radians(degrees as f64);
            let room = ornament::room_outward(&canvas, at, angle);
            assert!(
                room <= size + 1e-9,
                "room {room} exceeds the page from {at:?} at {degrees}°"
            );
            assert!(
                room >= canvas.px(30.0) - 1e-9,
                "room {room} is below the floor"
            );
        }
    }
}

/// The medallions are evenly spread at every count, and the first one is at
/// the top-left corner (§7.11: "imported libraries, largest first").
///
/// Mutation: replacing the van der Corput sequence with `index / count` — a
/// placement that depends on how many libraries there are — fails with
/// `the first medallion moved when a second library appeared: 0.0000 against
/// 0.0000`… which it does not, so the assertion that bites is the *spread*:
/// `index / count` puts three medallions at 0, ⅓, ⅔ and the prefix property
/// is lost, failing `a prefix of 2 spans 0.3333 of the perimeter, not at
/// least 0.5`.
#[test]
fn the_medallions_are_evenly_spread_at_every_count() {
    // The first is always the top-left corner, whatever the count.
    assert!(ornament::medallion_position(0).abs() < 1e-12);
    // Every position is in [0, 1) and no two coincide.
    let mut seen: Vec<f64> = Vec::new();
    for index in 0..ornament::MAX_MEDALLIONS {
        let position = ornament::medallion_position(index);
        assert!(
            (0.0..1.0).contains(&position),
            "medallion {index} at {position}"
        );
        for other in &seen {
            assert!(
                (position - other).abs() > 1e-9,
                "medallion {index} lands on another at {position}"
            );
        }
        seen.push(position);
    }
    // The prefix property: any prefix is spread over the whole perimeter, so
    // a subject with two libraries and one with twenty-four both look placed.
    for count in 2..=ornament::MAX_MEDALLIONS {
        let mut prefix: Vec<f64> = (0..count).map(ornament::medallion_position).collect();
        prefix.sort_by(|a, b| a.partial_cmp(b).expect("finite"));
        let span = prefix[count - 1] - prefix[0];
        assert!(
            span >= 0.5,
            "a prefix of {count} spans {span:.4} of the perimeter, not at least 0.5"
        );
        // …and the largest gap is bounded, which is what "even" means here.
        let largest = prefix
            .windows(2)
            .map(|pair| pair[1] - pair[0])
            .fold(1.0 - span, f64::max);
        assert!(
            largest <= 0.5,
            "a prefix of {count} leaves a gap of {largest:.4}"
        );
    }
}

// ---------------------------------------------------------------------------
// §7.11's degradation clause
// ---------------------------------------------------------------------------

/// §7.11: "**Degradation with no code tier** … the great initial is taken
/// from the first book's first verse with its panel height from the book's
/// line count; champs likewise; the marginal vine grows from the import table
/// if there is one and from the section table otherwise; the drollery takes
/// the whole file as unclaimed."
///
/// The prototype had none of this: with no functions its vine returned early,
/// its champs were `None` and its initial fell back to a fixed height.
///
/// Mutation: restoring the early return in [`ornament::stalks`] — the
/// prototype's `if edges.is_empty() { return; }` — fails with
/// `a page with no code tier grew 0 stalks`; dropping the champ fallback in
/// [`scripture::compile`] fails with `5 books but 0 champs`.
#[test]
fn with_no_code_tier_the_page_still_has_initials_a_vine_and_a_drollery() {
    let features = subject(&Shape::ordinary().without_code());
    let page = describe(&features);
    assert_eq!(page.census.books, 3, "the sample spans three sections");
    assert_eq!(
        page.census.champs, page.census.books,
        "{} books but {} champs",
        page.census.books, page.census.champs
    );
    assert!(
        page.stalks > 0,
        "a page with no code tier grew {} stalks",
        page.stalks
    );
    assert!(page.vine_degraded, "the vine must know it degraded");
    assert_eq!(page.stalks, features.container.imports.len());
    assert!(
        (page.unclaimed - 1.0).abs() < 1e-12,
        "the drollery takes the whole file: {:.4}",
        page.unclaimed
    );
    assert!(page.initial.is_ascii_alphabetic(), "{:?}", page.initial);
    assert!((5..=9).contains(&page.initial_rows));

    // …and with no imports either, the section table.
    let features = subject(&Shape::ordinary().without_code_or_imports());
    let page = describe(&features);
    assert_eq!(page.stalks, features.container.sections.len());
    assert!(page.stalks > 0);

    // The bare bag of bytes still renders — §4.10's raw-salvage shape.
    let features = subject(&Shape::bare());
    let page = describe(&features);
    assert_eq!(page.census.verses, 0);
    assert_eq!(page.stalks, 0);
    assert_eq!(page.medallions, 0);
    assert_eq!(
        page.compartments, 1,
        "a frame with no sections is still a frame"
    );
    assert_eq!(page.initial, 'I', "the fallback letter");
    let _ = render_at(&features, 512);
}

// ---------------------------------------------------------------------------
// §11.8.1 rule 4: the reconstruction surface
// ---------------------------------------------------------------------------

/// [`Port::PROTOTYPE`] is a **different plate**, and each of its nine
/// switches is reachable on its own.
///
/// This is the surface `manuscript_corpus`'s
/// `the_prototypes_parameters_reconstruct_a_different_plate` measures against
/// §11.11.2's published row; what it asserts here is the property that makes
/// that measurement mean anything — that the switches are wired, that
/// [`Plate::render`] is always the shipped set, and that
/// [`Port::departures`] counts them.
///
/// Mutation: leaving a switch unread — dropping `port.proto_handedness` from
/// [`ornament::vine`]'s call, say — fails with `proto_handedness draws the
/// same page as the shipped plate`.
#[test]
fn every_prototype_switch_is_wired() {
    let features = subject(&Shape::ordinary());
    let opts = RenderOpts::new(512, true);
    let shipped = Manuscript
        .render(&features, &opts)
        .expect("a render")
        .pixmap;
    assert_eq!(Port::SHIPPED.departures(), 0);
    assert_eq!(Port::PROTOTYPE.departures(), 9);
    assert_eq!(Port::default(), Port::SHIPPED);

    let render = |port: Port| {
        render_ported(
            &features,
            &opts,
            Leaf::Page,
            Bar::PerEdge,
            Leafing::Acanthus,
            port,
        )
        .expect("a render")
        .pixmap
    };
    assert_eq!(
        render(Port::SHIPPED).data(),
        shipped.data(),
        "`Plate::render` is not `Port::SHIPPED`"
    );
    let prototype = render(Port::PROTOTYPE);
    assert!(
        moved(&shipped, &prototype) > 10_000,
        "the reconstruction is the shipped plate: {} pixels differ",
        moved(&shipped, &prototype)
    );

    for (name, port) in [
        (
            "heavy_nib",
            Port {
                heavy_nib: true,
                ..Port::SHIPPED
            },
        ),
        (
            "proto_feet",
            Port {
                proto_feet: true,
                ..Port::SHIPPED
            },
        ),
        (
            "proto_great_pen",
            Port {
                proto_great_pen: true,
                ..Port::SHIPPED
            },
        ),
        (
            "proto_initial_ground",
            Port {
                proto_initial_ground: true,
                ..Port::SHIPPED
            },
        ),
        (
            "proto_champ_sprays",
            Port {
                proto_champ_sprays: true,
                ..Port::SHIPPED
            },
        ),
        (
            "proto_compartments",
            Port {
                proto_compartments: true,
                ..Port::SHIPPED
            },
        ),
        (
            "proto_medallions",
            Port {
                proto_medallions: true,
                ..Port::SHIPPED
            },
        ),
        (
            "proto_handedness",
            Port {
                proto_handedness: true,
                ..Port::SHIPPED
            },
        ),
        (
            "proto_leading",
            Port {
                proto_leading: true,
                ..Port::SHIPPED
            },
        ),
    ] {
        assert_eq!(port.departures(), 1, "{name}");
        let other = render(port);
        assert!(
            moved(&shipped, &other) > 0,
            "{name} draws the same page as the shipped plate"
        );
    }
}

// ---------------------------------------------------------------------------
// §11.11.5's ground
// ---------------------------------------------------------------------------

/// The ground is not the render, the skin is not the ground, and the ground
/// keeps the paper the ink pair has to cancel against.
///
/// Mutation: pointing [`Manuscript::ground`] at [`Manuscript::render`] fails
/// the first assertion here (and
/// `every_plate_is_distinguished_from_its_own_ground` in the golden harness);
/// seeding the ground's vellum from a different layer than the render's —
/// `seeds.noise("ground")` instead of `seeds.noise("vellum")` — fails the
/// cancellation assertion with `only 0.05% of the sheet is bit-identical
/// between the plate and its ground`, against the 83.60% it reads shipped.
#[test]
fn the_ground_is_not_the_render_and_the_skin_is_not_the_ground() {
    let features = subject(&Shape::ordinary());
    let opts = RenderOpts::new(512, true);
    let drawn = Manuscript
        .render(&features, &opts)
        .expect("a render")
        .pixmap;
    let ground = Manuscript
        .ground(&features, &opts)
        .expect("a ground")
        .pixmap;
    let skin = render_skin(&features, &opts).expect("a skin").pixmap;

    assert!(
        moved(&drawn, &ground) > 1_000,
        "the ground is the render: only {} pixels differ",
        moved(&drawn, &ground)
    );
    assert!(
        moved(&ground, &skin) > 100,
        "the ruling is what separates the ground from the skin: {} pixels",
        moved(&ground, &skin)
    );

    // **The paper cancels exactly**, which is what makes §11.11.5's ink pair
    // a measurement rather than an estimate: wherever the plate drew nothing,
    // the ground is the same *bits*, so the mottle, the cockling, the
    // follicles, the ruling and the pigment grain subtract out instead of
    // being modelled. Measured as the fraction of the canvas that is
    // bit-identical between the two renders.
    let identical = drawn
        .pixels()
        .iter()
        .zip(ground.pixels())
        .filter(|(a, b)| a == b)
        .count();
    #[allow(clippy::cast_precision_loss)]
    let fraction = identical as f64 / drawn.pixels().len() as f64;
    assert!(
        fraction > 0.80,
        "the paper must cancel: only {:.2}% of the sheet is bit-identical between the plate \
         and its ground",
        100.0 * fraction
    );
    // 83.60% on this subject at 512²: everything but the writing block, the
    // border and the vine.

    // §11.11.5's rule as the numbers that choose between two grounds: the
    // skin is the extremum of both statistics and is therefore the weaker
    // control. (The corpus test measures this on committed fixtures; here it
    // is the *ordering* that is asserted, which is what the choice rests on.)
    let mode = FurnitureMode::Integral;
    let plate = flatness::measure_plate(&drawn, opts, mode);
    let on_ground = flatness::measure_plate(&ground, opts, mode);
    let on_skin = flatness::measure_plate(&skin, opts, mode);
    assert!(
        on_skin.median_sigma < on_ground.median_sigma,
        "the skin's M {:.4} is not below the ruled sheet's {:.4}",
        on_skin.median_sigma,
        on_ground.median_sigma
    );
    assert!(
        on_skin.flat_percent >= on_ground.flat_percent,
        "the skin's F {:.2} is not above the ruled sheet's {:.2}",
        on_skin.flat_percent,
        on_ground.flat_percent
    );
    assert!(
        (on_skin.flat_percent - 100.0).abs() < 1e-9,
        "the skin's F is {:.2}, not the ceiling",
        on_skin.flat_percent
    );
    // …and the ground still trips the plate's own pair under §11.11.4's rule.
    assert!(
        on_ground.median_sigma < plate.median_sigma * 0.75,
        "M {:.3} against {:.3}",
        on_ground.median_sigma,
        plate.median_sigma
    );
    assert!(
        on_ground.flat_percent > plate.flat_percent + 10.0,
        "F {:.2} against {:.2}",
        on_ground.flat_percent,
        plate.flat_percent
    );
}

/// One builder, two sheets: [`render_leaf`] with a different [`Leaf`] is the
/// only difference between the plate and its control (§11.11.5).
///
/// Mutation: pointing [`Manuscript::ground`] at [`Leaf::Skin`] — the ground
/// this plate rejected, one word away in the same call — fails with
/// ``\`Plate::ground\` and \`render_leaf(Leaf::Ground)\` are two builders``
/// and the two digests beside it. Giving `ground` a builder of its own fails
/// the same assertion.
#[test]
fn the_ground_and_the_plate_come_from_one_builder() {
    let features = subject(&Shape::ordinary());
    let opts = RenderOpts::new(512, true);
    let digest = |pixmap: &tiny_skia::Pixmap| blake3::hash(pixmap.data()).to_hex().to_string();
    let through_trait = Manuscript
        .ground(&features, &opts)
        .expect("a ground")
        .pixmap;
    let through_leaf = render_leaf(
        &features,
        &opts,
        Leaf::Ground,
        Bar::PerEdge,
        Leafing::Acanthus,
    )
    .expect("a ground")
    .pixmap;
    assert_eq!(
        digest(&through_trait),
        digest(&through_leaf),
        "`Plate::ground` and `render_leaf(Leaf::Ground)` are two builders"
    );
    let skin = render_leaf(
        &features,
        &opts,
        Leaf::Skin,
        Bar::PerEdge,
        Leafing::Acanthus,
    )
    .expect("a skin")
    .pixmap;
    assert_ne!(
        digest(&through_trait),
        digest(&skin),
        "the ground and the skin are the same sheet"
    );
    assert!(Leaf::Ground.ruled() && !Leaf::Skin.ruled());
    assert!(Leaf::Page.written() && !Leaf::Ground.written() && !Leaf::Skin.written());
}

// ---------------------------------------------------------------------------
// The palette (§7.2.5, §7.4.2)
// ---------------------------------------------------------------------------

/// §7.2.5's list, plus the lead white §7.11's own element table requires.
///
/// Mutation: dropping lead white from [`ink::PIGMENTS`] fails with
/// `left: 5, right: 6`, and the champ initials lose the white penwork
/// `branch_count` is supposed to count.
#[test]
fn the_palette_is_six_pigments_and_their_tints() {
    assert_eq!(ink::PIGMENTS.len(), 6);
    let names: Vec<&str> = ink::PIGMENTS.iter().map(|(name, _)| *name).collect();
    assert_eq!(
        names,
        [
            "lapis",
            "vermilion",
            "gold",
            "iron gall",
            "vellum",
            "lead white"
        ]
    );
    // Each pigment's body tone is the colour the accessor returns, so the
    // list cannot drift from the palette.
    let bodies = [
        ink::lapis(),
        ink::vermilion(),
        ink::gold(),
        ink::iron_gall(),
        ink::vellum(),
        ink::white(),
    ];
    for ((name, hex), colour) in ink::PIGMENTS.iter().zip(bodies) {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let packed = ((colour.red() * 255.0).round() as u32) << 16
            | ((colour.green() * 255.0).round() as u32) << 8
            | ((colour.blue() * 255.0).round() as u32);
        assert_eq!(packed, *hex, "{name} is 0x{packed:06X}, not 0x{hex:06X}");
    }
    // The plummet is iron gall at low opacity, not a seventh pigment.
    let rule = ink::rule();
    assert!((f64::from(rule.alpha()) - ink::RULE_ALPHA).abs() < 0.01);
    assert!(
        (rule.red() - ink::iron_gall().red()).abs() < 1e-6,
        "the rule is not iron gall"
    );
}

/// §7.4.2's gamut question, answered by construction: this palette is
/// authored in the **output space**, so there is no Oklch anchor for lane 1's
/// ±6° hue nudge or the chroma perturbation to move.
///
/// Mutation: authoring a pigment outside `[0, 1]` is not representable —
/// `Color::from_rgba8` takes bytes — so what this asserts instead is the
/// property that makes the answer true: every colour the module can emit is
/// inside sRGB, including the mixes and the fades, which is where an
/// out-of-range value *could* come from. Making [`ink::mix`] extrapolate
/// (`t` unclamped) fails with `mix at t = 2 is Color { r: 0.14117648, … },
/// not the endpoint Color { r: 0.7882353, … }` — **not** with an out-of-gamut
/// channel, because `Color::from_rgba` refuses one and `unwrap_or(a)` hands
/// back the first colour instead. The first form of this test asserted only
/// the range, and that mutation came back green.
#[test]
fn every_pigment_is_an_srgb_triple_and_no_lane_can_move_it() {
    let colours = [
        ink::lapis(),
        ink::lapis_deep(),
        ink::lapis_pale(),
        ink::vermilion(),
        ink::vermilion_deep(),
        ink::gold(),
        ink::gold_lit(),
        ink::gold_dark(),
        ink::gold_edge(),
        ink::iron_gall(),
        ink::rusty(),
        ink::vellum(),
        ink::vellum_warm(),
        ink::vellum_shade(),
        ink::vellum_follicle(),
        ink::white(),
        ink::rule(),
        ink::prick(),
    ];
    for colour in colours {
        for channel in [colour.red(), colour.green(), colour.blue(), colour.alpha()] {
            assert!(
                (0.0..=1.0).contains(&channel),
                "a pigment channel is {channel}"
            );
        }
    }
    // Mixes and fades stay inside, and the way they do is a **clamp on `t`**
    // rather than a fallback on the result: an extrapolating mix would return
    // an out-of-gamut colour, `Color::from_rgba` would refuse it, and
    // `unwrap_or(a)` would quietly hand back the *first* colour — in gamut,
    // and wrong. So the assertion is that the ends are the endpoints.
    for t in [-1.0_f64, 0.0, 0.5, 1.0, 2.0] {
        let mixed = ink::mix(ink::lapis(), ink::gold(), t);
        for channel in [mixed.red(), mixed.green(), mixed.blue()] {
            assert!(
                (0.0..=1.0).contains(&channel),
                "mix at t = {t} is out of gamut: {channel}"
            );
        }
        let faded = ink::fade(ink::vermilion(), t);
        assert!((0.0..=1.0).contains(&faded.alpha()), "fade at t = {t}");
    }
    for (t, expected) in [
        (2.0_f64, ink::gold()),
        (1.0, ink::gold()),
        (-1.0, ink::lapis()),
        (0.0, ink::lapis()),
    ] {
        let mixed = ink::mix(ink::lapis(), ink::gold(), t);
        assert!(
            (mixed.red() - expected.red()).abs() < 1e-6
                && (mixed.green() - expected.green()).abs() < 1e-6
                && (mixed.blue() - expected.blue()).abs() < 1e-6,
            "mix at t = {t} is {mixed:?}, not the endpoint {expected:?}"
        );
    }
    assert!((ink::fade(ink::vermilion(), 2.0).alpha() - 1.0).abs() < 1e-6);
    assert!(ink::fade(ink::vermilion(), -1.0).alpha().abs() < 1e-6);
}

// ---------------------------------------------------------------------------
// Determinism and totality
// ---------------------------------------------------------------------------

/// Two renders of one subject are the same bytes, and every canvas size in
/// the shipping range draws something (§10, §7.1).
///
/// Mutation: reading the clock or the environment anywhere on the path is
/// banned by the lint wall; what this catches is the cheaper mistake —
/// iterating a hash container, which `clippy.toml` bans tree-wide, or seeding
/// from an address.
#[test]
fn a_render_is_a_pure_function_of_its_inputs() {
    let features = subject(&Shape::ordinary());
    for size in [512_u32, 700, 1024] {
        let opts = RenderOpts::new(size, true);
        let first = Manuscript
            .render(&features, &opts)
            .expect("a render")
            .pixmap;
        let second = Manuscript
            .render(&features, &opts)
            .expect("a render")
            .pixmap;
        assert_eq!(first.data(), second.data(), "{size}² is not deterministic");
        assert_eq!(first.width(), size);
        // The sheet is not blank: the vellum alone is more than one colour.
        let distinct: std::collections::BTreeSet<[u8; 4]> = first
            .pixels()
            .iter()
            .map(|pixel| [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()])
            .collect();
        assert!(
            distinct.len() > 1_000,
            "{size}²: {} colours",
            distinct.len()
        );
    }
}

/// Every subject shape in this file renders without panicking, at the two
/// sizes the golden set uses.
///
/// Mutation: the empty-sample case is the one that bites — `blocks[0]` on a
/// page with no verses, or `stalks[0]` on a subject with no edges, both panic
/// with an index out of bounds, and both are reachable from a real
/// `--raw-salvage` render (§4.10).
#[test]
fn every_degenerate_subject_still_renders() {
    for shape in [
        Shape::ordinary(),
        Shape::bare(),
        Shape::ordinary().without_code(),
        Shape::ordinary().without_code_or_imports(),
        Shape::litany(1),
        Shape::prose(1),
    ] {
        let features = subject(&shape);
        for size in [512_u32, 1024] {
            let output = Manuscript
                .render(&features, &RenderOpts::new(size, true))
                .expect("a render");
            assert_eq!(output.pixmap.width(), size);
            let ground = Manuscript
                .ground(&features, &RenderOpts::new(size, true))
                .expect("a ground");
            assert_eq!(ground.pixmap.width(), size);
        }
    }
}
