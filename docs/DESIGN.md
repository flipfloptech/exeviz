# exeviz — Design Document

**Status:** accepted for implementation
**Targets:** Linux-first CLI; ELF and PE inputs; x86/x86_64 Tier 2 analysis
**Audience:** experienced developers implementing the tool

---

## 1. Overview, Goals, Non-Goals

### 1.1 What exeviz is

exeviz is a command-line tool that takes a PE or ELF executable, parses and disassembles it, and renders deterministic generative artwork that is a truthful "portrait" of that specific program. It stands in the lineage of Greg Conti's byteplots and digram plots, Aldo Cortesi's Hilbert-curve binvis.io, and Christopher Domas's Cantor.Dust (and the Battelle/cantordust Ghidra plugin) — but where those are interactive reverse-engineering triage instruments, exeviz is an art generator. The output is a static image suitable for printing, and every visual element in it is derived from a measured property of the input binary. Nothing is decorative noise; everything is evidence.

Two properties are non-negotiable:

1. **Determinism.** Running exeviz twice on the same binary produces bit-identical output (scoped precisely in §10). There is no hidden entropy: no clocks, no PIDs, no thread scheduling artifacts, no hash-map iteration order.
2. **Truthfulness.** The image is a function of the binary's content. Rebuilding the same source produces a near-identical image; a related binary (a patched version, the same program for a different libc) produces a visibly related image; an unrelated binary produces an unrelated image. This is achieved by keying visual identity to a *semantic fingerprint* over normalized instruction sequences (§5), not to raw bytes.

### 1.2 Feature tiers

Analysis is organized in two tiers. Tier 1 works on any file; Tier 2 requires a parseable container and a supported ISA.

**Tier 1 — byte-level (ISA-independent):**

- Byteplot with byte-class coloring, laid out on a Hilbert curve.
- Digram density field: each byte pair `(b[i], b[i+1])` accumulates into a 256×256 counter grid. x86 code produces characteristic vertical/horizontal ridges, ASCII text produces block structure, packed/encrypted data fills the field uniformly.
- Trigram point cloud: `(b[i], b[i+1], b[i+2])` points in 256³, stride-sampled. Its v1 consumer is the ByteOnly identity lanes (§5.6); no v1 plate draws it. It is carried in the sidecar for future plates — the planned digram-nebula/trigram treatments project it through a fixed rotation — and for a future viewer.
- Sliding-window Shannon entropy curve.

**Tier 2 — structural/semantic (x86/x86_64 in v1):**

- Sections and segments with permissions.
- Function boundaries from symbols plus recursive descent from the entry point (§4.4).
- Per-function CFG statistics: basic blocks, edges, branch density, natural-loop nesting depth, cyclomatic complexity.
- Opcode class mixture over 16 classes (arithmetic, logic, memory, branch, SIMD, crypto, privileged, nop, …; full table in §14.2).
- Instruction-length distribution (1–15 bytes on x86).
- Call graph and cross-references; imports grouped by library; exports.
- String pools; relocation density; per-256-byte-span code texture statistics.

For ISAs outside x86/x86_64, exeviz degrades to Tier 1 *as a first-class mode*, not an error: the plates render their byte-level layers, code-dependent layers are omitted or replaced by documented fallbacks (§7.2.7, §9.3), and identity falls back to the byte-only fingerprint (§5.6). Capstone-based Tier 2 support for ARM/RISC-V is planned but out of scope for v1.

### 1.3 Plates

Renderers are pluggable behind a `Plate` trait (§7.1). v1 ships two plates:

- **Plate A — circos mandala** (§7.2): a circular composition where angle is derived from virtual address, sections form concentric rings, the call graph is drawn as bundled chords across the hub, and instruction-length statistics appear as radial hatching.
- **Plate B — Hilbert tapestry** (§7.3): a square composition where file offsets are laid out along a Hilbert curve, cells are colored by semantic byte class, function boundaries are stroked outlines, and imports appear as labeled constellations.

Named future candidates (not designed here): instruction-turtle, digram nebula, strata, CodeCity.

### 1.4 Goals

- G1: Deterministic, reproducible renders (§10 defines the exact promise).
- G2: Identity keyed to program semantics, robust to rebuilds and link order (§5).
- G3: Truthful visual encodings — every mark traceable to a `Features` field.
- G4: ELF and PE on Linux in v1; x86 and x86_64 Tier 2; graceful Tier 1 degradation elsewhere.
- G5: Analysis/render separation strict enough that renders can be reproduced from a JSON sidecar alone (§2.2).
- G6: Handle hostile/malformed inputs without crashing; degrade with structured warnings (§9).

### 1.5 Non-goals (v1)

- **No interactive viewer.** Static renders only. `Features` is serializable precisely so that a viewer can be built later without touching analysis (Key Decision 16).
- **No Mach-O support.**
- **No universal cross-platform bit-identity.** The bit-identity promise is per (tool version, target triple, lockfile), and v1 carries it explicitly for three pinned triples — `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-musl` — all golden-verified in CI (§10.9). Elsewhere, outputs are visually identical and the JSON sidecar *is* byte-identical everywhere.
- **No execution of inputs.** exeviz never runs, loads, emulates, or `dlopen`s the binary. All analysis is static. Malformed inputs can at worst produce a bad picture, never code execution.
- No disassembly listings, patching, or RE-tool features. exeviz is not a triage tool.

---

## 2. Architecture

### 2.1 Workspace layout

A Cargo workspace with three crates:

```
exeviz/
├── Cargo.toml            # workspace root; Cargo.lock is committed
├── exeviz-core/          # parse + disassemble → serializable Features
├── exeviz-render/        # Features + fingerprint → image; Plate trait
└── exeviz-cli/           # clap front-end; subcommands; exit codes
```

- **`exeviz-core`** owns container parsing (`object`), disassembly (`iced-x86`), the analysis pipeline (§4), the `Features` schema (§3), and the fingerprint/sketch (§5). Its output is a fully quantized, float-free, canonically ordered `Features` value plus its canonical JSON form.
- **`exeviz-render`** owns the `Plate` trait, seeding (§6), palettes, the stroke font, PNG encoding, and the two plates (§7). It consumes `Features` and nothing else.
- **`exeviz-cli`** owns argument parsing, subcommand wiring, exit codes (§8), and stderr reporting. It contains no analysis or rendering logic.

`Cargo.lock` is committed at the workspace root, and CI builds and tests with `--locked`. The determinism promise in §10 applies to lockfile-pinned builds; a dependency upgrade is a version event like any other (§10.8).

### 2.2 Boundary invariants

Two invariants define the architecture. Both are test-enforced (§11.5, §11.8).

- **B1 — Renderers consume only `Features`, never the input file.** No code in `exeviz-render` opens, maps, or receives the input binary or any raw byte slice of it. Every pixel is computable from the `Features` value alone. Consequence: `exeviz render --features foo.json` with no binary present must produce output byte-identical to rendering from the binary directly. This invariant holds *everywhere* — in particular, the tapestry's per-cell entropy is computed as an exact integer coverage-weighted mean over the `EntropyCurve` windows already in `Features` (§7.3.4), not from raw file bytes.
- **B2 — `Features` contains no floating-point values.** Every measured quantity is quantized to an integer at analysis time (e.g., entropy in units of 1/512 bit as `u16`). `exeviz-core` performs no floating-point arithmetic on any path that produces `Features` content — even Shannon entropy is computed with a committed fixed-point log₂ table (§4.3). Consequence: the JSON sidecar is byte-stable across platforms, and all floating-point (and libm-variance) concerns are confined to the render stage, where they are addressed separately (§10.11).

### 2.3 Dependency policy

| Crate | May depend on | Must NOT depend on |
|---|---|---|
| `exeviz-core` | `object = { version = "0.39", default-features = false, features = ["read_core", "elf", "pe", "std"] }`, `iced-x86` 1.21, `gimli` 0.31 (`.eh_frame` FDE seeds, §4.4.2), `blake3` 1.8, `serde`/`serde_json`, `base64`, `rayon` | `tiny-skia`, `palette`, `png`, `rand_chacha`, `libm`, anything graphical; no float math in Features-producing paths (B2) |
| `exeviz-render` | `exeviz-core` (types only), `tiny-skia = { version = "0.12", default-features = false, features = ["no-std-float", "simd"] }`, `palette = { version = "0.7", default-features = false, features = ["libm"] }`, `libm` 0.2, `png` 0.17, `blake3` 1.8, `rand_chacha` 0.10 | `object`, `iced-x86`, `std::fs` reads of the input binary (B1); std transcendental float methods (§10.11); `palette` or `tiny-skia` with their `std` feature (see below) |
| `exeviz-cli` | `exeviz-core`, `exeviz-render`, `clap` 4 | direct dependencies on `object`, `iced-x86`, `tiny-skia`, `png` — all access goes through the two library crates |

The dependency direction is `cli → render → core` and `cli → core`. `exeviz-render` depends on `exeviz-core` only for the `Features` type definitions; it must not call any analysis function. Structurally, `exeviz-core` exposes a `types-only` feature that `exeviz-render` depends on, which compiles the schema module without `object`/`iced-x86` — but the gate alone proves nothing in a whole-workspace build, because Cargo unifies features across the build graph (when `exeviz-cli` is built, core resolves with the union of requested features and analysis items exist). The **actual enforcement** is a dedicated CI step: `cargo check -p exeviz-render` (workspace `resolver = "2"`), which resolves `exeviz-core` with only `types-only` and fails to compile if render code references any analysis item. This step lands in PR 1's CI and runs on every change.

`object` is taken with default features off because v1 reads ELF and PE only: the default `read` set adds Mach-O/XCOFF/archive readers nothing calls, and the default `compression` feature adds `flate2` and `ruzstd` for decompression exeviz never performs (`.eh_frame` is an allocated section, and debug sections are only ever byte-classified) — `ruzstd` also declares a higher MSRV than the workspace, so the trim keeps the workspace's `rust-version` honest rather than aspirational. CI checks that MSRV on its own leg.

Two `palette` details are load-bearing for determinism mechanism #11 (§10.11). First, the exact dependency form above is normative: palette's libm implementations are gated `#[cfg(all(not(feature = "std"), feature = "libm"))]`, so the `libm` feature is **inert unless default features (`std`) are disabled** — `default-features = false` is not optional. Second, no palette feature that re-enables `std` may ever be added (e.g., `serializing` requires `std`); a CI step asserts the resolved feature set — `cargo tree -e features -i palette` must show `palette feature "libm"` and no other palette feature — so dependency drift cannot silently reconnect color math to host libm. The **inverted** form is required: `-p palette` prints palette's *dependencies* (where `libm` does appear) but never palette's own enabled features, so "must not show `std`" is unverifiable with it.

`tiny-skia`'s feature form is normative for exactly the same reason, and is not a detail of packaging. Its `std` feature selects nothing but the float backend — the `NoStdFloat` trait it displaces covers `sin`, `cos`, `acos` and `powf` alongside `sqrt`/`floor`/`round` — and those transcendentals sit on ordinary drawing paths: `Transform::from_rotate` (sin/cos), reached by every rotated label, and cubic stroking (`solve_cubic_poly`: acos/cos; `scalar_cube_root`: powf), reached by any stroked path carrying a cubic — every bundled chord (§7.2.5), though not §7.4.1's glyphs, whose stroke data is polylines and arcs (§2.4.3) whose joins and caps route through the transcendental-free quad path. Built with `std` they run on the host libc, which puts glibc on the two `-gnu` runners and musl on the `-musl` runner inside the same drawing code — a direct contradiction of the one-shared-golden-set promise (§10.9). Built `default-features = false, features = ["no-std-float", "simd"]` they run on the same pure-Rust `libm` palette uses, at no cost in packages. `png-format` stays off as well (§2.4). A second CI step asserts it: `cargo tree -e features -i tiny-skia-path` must show `libm` and must not show a `std` feature on either `tiny-skia` or `tiny-skia-path`. (tiny-skia's sRGB `powf` in its highp pipeline is its own vendored `f32x8` polynomial, not libc, and needs no mitigation.)

`simd` is normative in the same sentence, and it carries one constraint that `libm` cannot lift. The feature swaps in architecture-specific intrinsics, of which `f32x4::recip_fast`/`f32x8::recip_fast` are *deliberately* approximate: `_mm_rcp_ps` (~12-bit) on x86_64, `vrecpeq_f32` plus one Newton–Raphson step on aarch64 NEON, an exact `1.0 / x` in the scalar fallback. The three do not agree bit-for-bit, and `recip_fast` has exactly two call sites in tiny-skia, both in the highp pipeline: the `color_burn` and `color_dodge` blend modes. Measured on one scene (fills, cubics, dashed strokes, linear and radial gradients, a pattern, a clip mask) rendered by identical source under `simd` and scalar builds: the `SourceOver` raster is byte-identical, the `ColorDodge` raster is not. Therefore: **`BlendMode::ColorDodge` and `BlendMode::ColorBurn` are off-limits to plates** — using either forfeits the §10.9 bit-identity promise between the aarch64 and x86_64 runners, and a golden mismatch would send someone hunting a transcendental that is not there. Every other blend mode, and everything the plates do today (fills, strokes, cubics, gradients, patterns, masks, all `SourceOver`), is bit-identical across the backends, so `simd` stays on. If a plate ever genuinely needs dodge or burn, the price is dropping `simd` workspace-wide and re-cutting goldens — never a per-triple golden overlay (§10.9). The ban is enforced mechanically by `scripts/lint-wall.sh`, as a source scan rather than a clippy entry: clippy's `disallowed_types`/`disallowed_methods` reject enum variants outright ("expected a type, found a variant").

### 2.4 Documented deviations

Four places where the implementation knowingly departs from a rule stated elsewhere in this document
or from the obvious dependency choice. Each is recorded here — rather than in a commit message or a
comment — so that a future reader meets the deviation where the rule lives. §2.4.1 and §2.4.2 are
analysis-side and landed with PRs 3–7; §2.4.3 and §2.4.4 are render-side and landed with PR 9.

**2.4.1 PNG encoding.** We encode PNGs with the `png` crate directly rather than the higher-level
`image` crate. Two reasons:

1. We need **ordered `tEXt` chunks** carrying provenance metadata (plate name, plate version, fingerprint, tool version — full list in §7.4.4) in a fixed, documented order. `image` does not give chunk-level control.
2. We must **suppress the `tIME` chunk**. An encoder that stamps modification time is a wall-clock determinism hole; `png` writes `tIME` only if asked, and we never ask.

**2.4.2 The string scan is a second pass over the file** (§4.7 vs §12.2). §12.2 says "nothing else in
the pipeline is allowed to re-read the whole file"; `strings::scan` does, once, after the fused byte
pass. The reasons it is not fused into §4.2:

1. §4.10 requires the scanner to be **separable**: raw-salvage runs the byte pass *and* the string
   scan, and the two are described as independent stages there and in §4's stage list.
2. Fusing would put **UTF-16LE parity-aware chunk stitching** into `bytepass`, the one module whose
   determinism rests on a serial/parallel equality proof (§4.2, §10 mechanism 5). A UTF-16 run's
   alignment depends on its absolute file offset, so a chunk boundary can split a run in a way the
   existing `ByteRun` stitching does not have to handle.
3. The measured cost is small and bounded: **~2.8–3.6 ns per byte**, i.e. +0.48 s on a 137 MiB input
   (0.96 s → 1.44 s), with the classifier and the per-section tally costing nothing measurable. That
   is ~7% of §12.1's 20 s budget for a 100 MiB binary. Both figures were reproduced independently in
   review with the scan stubbed out of the same build.

The deviation is bounded to one extra linear pass: no stage after §4.2 reads file *content* other
than this one, and §4.6's classifier works over intervals, never bytes. If the cost ever matters, the
fix is fusion under a `ANALYSIS_VERSION` bump, paying for the chunk-stitching proof at that point.

**2.4.3 The stroke font is not Hershey's data** (§7.4.1). §7.4.1 asks for "an embedded Hershey stroke
font (public domain)". What ships is an **original single-stroke font authored in the Hershey simplex
idiom**: the same construction — one-stroke skeletons on a small integer grid, polylines and circular
arcs, no outlines and no fills — with exeviz's own coordinates rather than Dr Hershey's. Every
property §7.4.1 actually wants is delivered: embedded, stroke-based, drawn as paths, no font stack,
no rasterizer variance, scales as geometry, and license-clean by authorship rather than by provenance
research. What is *not* delivered is glyph-for-glyph identity with Roman Simplex, and the distinction
is recorded for two reasons that outlive the choice:

1. A rendered label is **not evidence about Hershey's tables**. Nobody should compare an exeviz
   poster against a Hershey reference and conclude anything about either.
2. Swapping in the original data later **moves every pixel of every label**, which makes it a
   `PLATE_VERSION` event for both plates once goldens exist. It is therefore a *pre-golden* decision
   with the same shape as the palette freeze (§7.4.2, Resolved Question 2): free before PR 10 cuts
   its first goldens, expensive afterwards. Reviewed on the merits during PR 9 — specimen rendered
   and read — and **kept**.

Coverage is printable ASCII (`U+0020..=U+007E`) plus printable Latin-1 (`U+00A0..=U+00FF`), 191
glyphs, which is exactly the repertoire §2.4.4's transliteration emits. That equality is load-bearing
rather than tidy: §7.4.4 promises the furniture band and the `tEXt` metadata agree because they share
one text rule, and a font that stopped at ASCII would quietly add a second one — `café.dll` would be
`café.dll` in the chunk and `caf?.dll` on the poster, and §7.4.5's own `ELF64 x86_64 · 5,242,880
bytes` line would draw its `·` as a `?`. The accented Latin-1 letters are composed from an ASCII base
plus a diacritic, so `À` and `A` cannot drift apart.

**2.4.4 Transliteration passes the *printable* Latin-1 repertoire, not every scalar ≤ U+00FF**
(§7.4.4). §7.4.4's rule is stated as "Unicode scalars ≤ U+00FF pass through; all others become `?`".
The implementation passes `U+0020..=U+007E` and `U+00A0..=U+00FF` and replaces everything else. The
difference is the **C0 controls `U+0000..=U+001F` (32 scalars) and `U+007F..=U+009F` (33: `DEL` plus
the C1 controls) — 65 scalars in two contiguous ranges**, for two measured reasons:

1. **A NUL malforms the chunk it is written into.** A `tEXt` chunk is `keyword ‖ NUL ‖ text`, and the
   `png` crate will write a second NUL inside the text without complaint (verified in review), giving
   a chunk no conforming reader can split the way the writer meant. `InputInfo.filename` cannot
   legitimately contain one — POSIX paths are NUL-terminated and Windows forbids it — so this fires
   only on a hand-edited sidecar, where the choice is between emitting a broken PNG and emitting `?`.
2. **A control character has no glyph and could not sensibly have one**, so passing it through would
   break the very sentence §7.4.4 states two lines later: that the band and the metadata always
   agree. Restricting the output to the printable repertoire makes that promise true *by
   construction* — the emitted set and the font's coverage (§2.4.3) are the same set, asserted in
   both directions by a test — instead of true-except-for-the-font's-own-undocumented-fallback.

The deviation is bounded and one-directional: it can only turn a character that would have been
undrawable into `?`. Every scalar that §7.4.4's literal rule and this one both pass is unaffected,
which includes the entire accented Latin-1 range the rule exists to preserve.

### 2.5 Versioning constants

Four version constants govern compatibility and golden tests (see §10.8, §11.9):

| Constant | Lives in | Bumped when |
|---|---|---|
| `FEATURES_FORMAT_VERSION` | `exeviz-core` | JSON schema shape changes |
| `ANALYSIS_VERSION` | `exeviz-core` | any analysis output changes for the same input (classifier tweaks, budget changes, window rules…) |
| `NORMALIZATION_VERSION` | `exeviz-core` | fingerprint token rules **or canonical discovery behavior** change (§5.5) |
| `PLATE_VERSION` (per plate) | `exeviz-render` | that plate's output changes for the same `Features` |

---

## 3. `Features` Schema

This section is normative. The types below are the complete schema; the serialized form is canonical JSON as defined in §3.10. All integers are exact; there are no floats anywhere in this tree (invariant B2).

### 3.1 Top level

```rust
pub struct Features {
    pub format_version: u32,      // = FEATURES_FORMAT_VERSION
    pub analysis_version: u32,    // = ANALYSIS_VERSION
    pub tool_version: String,     // e.g. "0.3.1"; normalized in golden tests (§11.2)
    pub input: InputInfo,
    pub identity: Identity,
    pub container: Container,
    pub bytes: ByteFeatures,      // Tier 1
    pub code: CodeFeatures,       // Tier 2; empty-but-present when unavailable
    pub warnings: Vec<Warning>,   // sorted; see §3.9
}

pub struct InputInfo {
    pub filename: String,         // basename only, as given; may be non-Latin-1 (render-side transliteration, §7.4.4)
    pub file_size: u64,
    pub file_blake3: String,      // 64 hex chars, BLAKE3 of the raw file
    pub format: BinaryFormat,     // Elf32 | Elf64 | Pe32 | Pe32Plus | Raw (raw-salvage mode only, §4.10)
    pub arch: Arch,               // X86 | X86_64 | Other(String)  — Other carries the object-crate arch name
    pub little_endian: bool,
    pub entry_va: u64,
}
```

### 3.2 Identity

```rust
pub struct Identity {
    pub kind: FingerprintKind,        // Semantic | ByteOnly
    pub fingerprint: String,          // 64 hex chars (BLAKE3-256), §5.4 / §5.6
    pub normalization_version: u32,   // = NORMALIZATION_VERSION
    pub sketch: [u64; 8],             // MinHash lanes, §5.5
    pub discovery: DiscoveryProvenance,
}

pub struct DiscoveryProvenance {
    pub canonical_function_count: u32,   // phase-1 (fingerprint_member) functions
    pub canonical_code_bytes: u64,       // bytes claimed by phase-1 functions
    pub phase2_function_count: u32,      // prologue-scan additions
    pub seeds_used: Vec<SeedKind>,       // sorted by enum rank; which seed sources fired
    pub prologue_scan_enabled: bool,     // false under --no-prologue-scan
    pub decode_budget_hit: bool,
}

pub enum SeedKind { Entry, Export, Symbol, DynSymbol, PltThunk, IatThunk,
                    Pdata, EhFrame, InitArray, FiniArray, TlsCallback }
```

`Identity.discovery` records how the function set was obtained, so a fingerprint is never silently coupled to discovery quality: two runs that produce the same fingerprint but different provenance are distinguishable, and the provenance of the *canonical* set is what `NORMALIZATION_VERSION` governs (§5.5).

### 3.3 Container

```rust
pub struct Container {
    pub sections: Vec<Section>,
    pub segments: Vec<Segment>,
    pub imports: Vec<Import>,
    pub exports: Vec<Export>,
    pub relocs: RelocDensity,
    pub strings: StringSample,
}

pub struct Section {
    pub index: u32,            // assigned in finalize() after sort (§3.9); all cross-references use this
    pub name: String,
    pub kind: SectionKind,
    pub va: u64,
    pub vsize: u64,
    pub file_off: u64,
    pub file_size: u64,        // clamped to actual file size; clamping emits Warning::SectionClamped
    pub perms: u8,             // bit 2 = R, bit 1 = W, bit 0 = X
    pub entropy_q: u16,        // bits × 512 (0..=4096): coverage-weighted mean of the
                               // EntropyCurve windows overlapping this section's file range,
                               // round-half-up in u64 — same rule as §7.3.4; no second entropy
                               // pass. A section with no file bytes (.bss is SHT_NOBITS, so
                               // every ELF has one) carries 0, the value the mean has no
                               // answer for; finalize() checks it.
    pub class_tally: [u64; 13],// bytes per ByteClass (§3.6) within this section's file range
}

pub enum SectionKind {
    Code, Data, Rodata, Bss, ImportTable, ExportTable, Relocations,
    Resources, DebugInfo, Symbols, Strings, Header, Other,
}

pub struct Segment {
    pub index: u32,            // assigned in finalize()
    pub kind: SegmentKind,
    pub raw_kind: u32,         // ELF p_type / PE characteristics word, verbatim
    pub va: u64,
    pub vsize: u64,
    pub file_off: u64,
    pub file_size: u64,        // clamped like Section.file_size
    pub perms: u8,             // same encoding as Section.perms
}

pub enum SegmentKind { Load, Dynamic, Interp, Note, Tls, GnuStack, GnuRelro, Other }

pub struct Import {
    pub index: u32,            // assigned in finalize()
    pub library: String,       // lowercased; PE: DLL name, ELF: DT_NEEDED match or "" if unresolvable
    pub symbol: String,        // case preserved
    pub call_count: u32,       // aggregated call-graph in-degree from CallEdge: the SUM of
                               // CallEdge.count over edges targeting this import (call-site
                               // volume, which is what §7.2.7's tick scaling wants). Contrast
                               // Function.callers_in, which counts distinct edges.
}

pub struct Export { pub name: String, pub va: u64 }

pub struct RelocDensity {
    pub bucket_bytes: u64,     // 4096, doubled (power of two) until bucket count ≤ 65,536;
                               // u64 so the doubling terminates even for hostile VA spans
                               // (sections near 0 and near 2^63 need bucket_bytes ≈ 2^48)
    pub base_va: u64,          // lowest loaded VA
    pub counts_b64: String,    // base64(LE u16 per bucket), saturating counts
    pub total: u64,
}

pub struct StringSample {
    pub total_count: u64,      // all detected strings (ASCII ≥ 6 printable chars, UTF-16LE ≥ 6 chars)
    pub total_bytes: u64,
    pub sample: Vec<StringRef>,// ≤ 512, sorted (len desc, file_off asc); §3.9
}

pub struct StringRef {
    pub file_off: u64,
    pub len: u32,              // original length in bytes
    pub kind: StringKind,      // Ascii | Utf16Le
    pub text: String,          // truncated to 64 bytes, non-ASCII escaped \xNN
}
```

**Name lengths.** Strings are the one dimension that does not scale with a counted collection, and they come verbatim from the input: mangled C++/Rust symbols routinely reach tens of KB and a hostile `.strtab` or `.shstrtab` is unbounded, so 65,536 functions each carrying a 64 KiB name would be a 4 GiB sidecar and §12.4's "bounded by construction" would stop being true. Every name the schema carries — `Section.name`, `Import.library`, `Import.symbol`, `Export.name`, `Function.name`, `InputInfo.filename`, `Warning.detail` — is therefore capped at **256 bytes**. The cap is applied by `finalize()` (§3.9), not by each producer: one truncation in the tree means one sidecar per binary. A producer may bound names earlier and more loosely for its own memory reasons — the container parser does, since it must hold a whole symbol table — but that is a parsing budget, not the schema's cap. The two are independent in value, not in effect: truncating twice does not give what truncating once would (the digest sees a different input), so a change to the parser's budget changes sidecar bytes and is an `ANALYSIS_VERSION` event like any other budget change (§2.5).

The truncation is middle truncation with a digest, the §7.2.7 label shape plus eight bytes:

```
head ‖ "..." ‖ <16 hex chars of BLAKE3(name)> ‖ "..." ‖ tail
```

cut at UTF-8 boundaries, head and tail sharing what the markers leave. The digest is not decoration: plain middle truncation is **not injective**, and measured on 594 real shared objects it maps `librustc_driver`'s 19,639 symbols onto 19,545 — 38 collision groups. Two imports that collapse to one string are two call targets the sidecar can no longer tell apart, and §5.2's fingerprint tokens quote the canonical `lib!symbol` (§5.4), so a collision would blur two distinct calls in the identity as well. With the digest, a collision needs a BLAKE3 collision on 64 bits.

It digests the **whole name**, not the elided middle. Both are equally injective — two names that differ outside the middle already truncate apart — but hashing the whole name is budget-independent, so the same digest identifies the same symbol if the cap ever moves and is reusable as a name identity by `exeviz diff`; and it survives the degenerate case where head and tail meet and the elided middle is empty, which digest-of-middle would map to one value for every such name.

Truncation cannot move identity in the other direction either: it is a pure function of the name, so a rebuild that produces the same symbol produces the same token (§11.6), and function names never feed the fingerprint at all (§5.4). How often it fires at all: across those same 594 objects, ten imported symbols exceed 256 bytes (the longest 475, all in one C++ library) and none collide even without the digest.

**List lengths.** The three container lists mirror tables that scale with the input, so they are capped like everything else (§10 mechanism 10): **65,536 imports**, **65,536 exports**, **65,536 thunks**, and **16,384 warnings**. Selection is each list's own canonical order (§3.9) — keep the first N — and each emits its own `*CountCapReached` warning. `finalize()` applies them, as it applies the name cap, so a hostile import table cannot make the sidecar unbounded even if a producer forgets: dropping an import takes its references with it (a thunk into the dropped tail goes, an edge to it becomes `Unknown`, and edges that collapse onto one `(from, Unknown)` pair coalesce). Producers may of course select more cleverly — by call volume rather than alphabetically — before handing the list over. Real tables sit below, but by less than an early measurement suggested: a 594-shared-object sweep put the largest export table at ~19,600 symbols, and dogfooding the finished `features` pipeline (PR 4) found **41,633** exports in `libLLVM.so.22.1` and 37,451 in `libclang-cpp.so.22.1` — counts confirmed against `nm -D --defined-only` and `readelf --dyn-syms`. The export cap's real headroom over observed reality is therefore **~1.6×**, not the ~3.3× the older figure implied. It still holds, and the cap stays where it is; a corpus with monolithic C++ toolchain libraries in it is simply closer to the ceiling than the first sample showed, and the next such measurement should be taken as a reason to re-check rather than as reassurance. `Segment` is capped at 65,536 the same way, with `SegmentCountCapReached`. `e_phnum` being a `u16` does not bound it: ELF's `PN_XNUM` escape moves the program-header count into section 0's `sh_info`, a `u32`, and the reader v1 pins implements it — 65,537 headers fit in a 3.5 MB file. Nothing cross-references a segment, so the tail simply goes.

`Import` records are one per imported symbol: `(library, symbol)` identifies the record. Two records can nonetheless arrive carrying the same pair — a malformed table that lists a symbol twice, or two symbols that the cap made indistinguishable — and `finalize()` **merges** them, emitting `Warning::ImportsMerged`. Merging rather than rejecting is §9.1's rule applied where it belongs: the input is malformed or the tool truncated, and neither is a reason to blame the user's binary for an internal error (§9.6).

### 3.4 Byte-tier features

```rust
pub struct ByteFeatures {
    pub entropy: EntropyCurve,
    pub digram: DigramField,
    pub trigram: TrigramCloud,
    pub class_map: ClassMap,
}
```

**Entropy curve.** Windows are **file-offset based** (not VA-based); the window→VA mapping rule for VA-space consumers is defined in §4.8.

```rust
pub struct EntropyCurve {
    pub window: u32,           // W; size rule below
    pub values_q: Vec<u16>,    // entropy × 512 per window, file-offset order
}
```

Window size rule (deterministic, size-dependent): `W = clamp(next_pow2(ceil(file_size / 4096)), 256, 65536)` — targeting ≈4096 windows, minimum 256 bytes, maximum 64 KiB. Window `i` covers file offsets `[i·W, (i+1)·W)`. **Tail rule:** if the final partial window would hold fewer than `W/4` bytes, it is merged into the previous window (which then covers up to `W + W/4 − 1` bytes). **Tiny-file rule:** a file smaller than 256 bytes produces exactly one window covering the whole file. The entropy formula uses each window's *actual* byte count (§4.3).

**Digram field.** Dense 256×256 grid, row-major (`row = b[i]`, `col = b[i+1]`), saturating `u32` counts:

```rust
pub struct DigramField {
    pub counts_b64: String,    // base64(65,536 × LE u32) = 256 KiB raw ≈ 342 KiB encoded
}
```

**Trigram cloud.** Stride-sampled so the point count never exceeds 262,144:

```rust
pub struct TrigramCloud {
    pub stride: u32,           // max(1, ceil((file_size − 2) / 262_144))
    pub points_b64: String,    // base64(3 bytes per point: b[o], b[o+1], b[o+2]), offsets o = 0, stride, 2·stride, …
}
```

Both fields use packed base64 codecs rather than JSON integer arrays: a full trigram cloud is 768 KiB raw ≈ 1 MiB encoded, which as a JSON array would exceed 5 MiB and dominate parse time. Honest sidecar sizing is given in §12.4.

**Class map.** Gap-free run-length encoding over the whole file — the sum of run lengths MUST equal `file_size` (test-enforced):

```rust
pub struct ClassMap {
    pub runs_b64: String,      // base64(concatenated records: LE u32 length ‖ u8 class)
}
```

Canonical run rule: runs are **maximal** — adjacent records with equal class are forbidden — with one exception: a run longer than `u32::MAX` bytes (possible on > 4 GiB inputs, which analysis does not exclude) is split into `u32::MAX`-length records plus a remainder, the only permitted same-class adjacency. The gap-free invariant (Σ lengths == `file_size`) and the maximality rule are both test-enforced.

### 3.5 Code-tier features

```rust
pub struct CodeFeatures {
    pub functions: Vec<Function>,
    pub call_edges: Vec<CallEdge>,       // ≤ 262,144; cap policy §4.5.3
    pub thunks: Vec<Thunk>,
    pub texture: CodeTexture,
    pub opclass_totals: [u64; 16],
}

pub struct Function {
    pub index: u32,                  // assigned in finalize()
    pub entry_va: u64,
    pub ranges: Vec<(u64, u64)>,     // (start VA, length in bytes); sorted by start VA;
                                     // coalesced; ≤ 64 entries (cap policy §4.4.5)
    pub claimed_len: u64,            // exact bytes claimed (≤ Σ range lengths; ranges may span coalesced gaps)
    pub name: Option<String>,        // symbol name if present, capped at 256 bytes (§3.3);
                                     // NEVER feeds the fingerprint
    pub discovery: Discovery,
    pub fingerprint_member: bool,    // true iff discovered in canonical phase 1 (§4.4.2)
    pub norm_hash: String,           // 32 hex chars: first 16 bytes of BLAKE3 over the
                                     // normalized token stream (§5.3); reused by fingerprint,
                                     // sketch, and `exeviz diff`
    pub instr_count: u32,
    pub basic_blocks: u32,
    pub cfg_edges: u32,
    pub cyclomatic: u32,             // max(1, cfg_edges − basic_blocks + 2)
    pub loop_depth_max: u16,         // natural-loop nesting depth (§4.5.2)
    pub branch_count: u32,           // conditional branches
    pub opclass_mix_b64: String,     // base64(16 × LE u32); OpClass table §14.2
    pub len_hist: [u32; 15],         // instruction lengths 1..=15
    pub callees_out: u32,            // DISTINCT outgoing call edges (graph degree, not call-site
    pub callers_in: u32,             // volume — that lives in CallEdge.count)
}

pub enum Discovery { Symbol, DynSymbol, Export, EntryDescent, CallTarget,
                     Pdata, EhFrame, InitArray, FiniArray, TlsCallback, PrologueScan }

pub struct CallEdge {
    pub from: u32,                   // Function.index
    pub to: CallTarget,
    pub count: u32,                  // aggregated call-site count
}

pub enum CallTarget { Function(u32), Import(u32), Unknown }

pub struct Thunk {
    pub va: u64,
    pub import: u32,                 // Import.index
    pub kind: ThunkKind,             // Plt | Iat | JmpStub
}
```

`Function.ranges` exists because both plates need byte extents, not just entry points: the tapestry strokes function outlines over the cells a function's bytes occupy (§7.3.6), and the mandala draws per-range arcs in ring 4 and computes each function's mid-VA by walking its covered bytes (§7.2.4). Functions are frequently non-contiguous (cold sections, `-ffunction-sections` + identical-code-folding leftovers, jump-table islands), so a single `(start, end)` would be a lie.

**`CodeTexture`** supplies the mandala's ring-3 instruction-length hatching (§7.2.3). For every 256-byte span of every executable section, it records enough to reconstruct the mean and variance of instruction lengths in that span:

```rust
pub struct CodeTexture {
    pub span_bytes: u32,             // = 256
    pub runs: Vec<TextureRun>,       // one per executable section, sorted by section index
}

pub struct TextureRun {
    pub section: u32,                // Section.index
    pub start_va: u64,               // section VA; span s covers VAs [start_va + 256·s, start_va + 256·(s+1))
    pub count: u32,                  // number of spans = ceil(min(vsize, file_size) / 256)
    pub instr_count_b64: String,     // base64(count × LE u16)
    pub len_sum_b64: String,         // base64(count × LE u16)
    pub len_sq_sum_b64: String,      // base64(count × LE u16)
}
```

An instruction is attributed to the span containing its **first byte**. All three fields provably fit `u16`: a 256-byte span holds at most 256 decoded instructions (`instr_count ≤ 256 < 65,536`); each instruction is at most 15 bytes, so `len_sum ≤ 256 × 15 = 3,840` and `len_sq_sum ≤ 256 × 225 = 57,600 < 65,536`.

### 3.6 Byte classes

Exactly 13 classes, `u8`-encoded in `ClassMap` and indexed in `class_tally`. Assignment precedence is defined in §4.6.

| # | Class | Meaning |
|---|---|---|
| 0 | `Header` | container headers, section/segment tables |
| 1 | `Code` | bytes claimed by a discovered function |
| 2 | `CodeUnclaimed` | executable-section bytes claimed by no function |
| 3 | `ImportStub` | PLT/IAT thunk bytes |
| 4 | `Relocation` | relocation table bytes |
| 5 | `SymbolTable` | symbol/debug metadata bytes |
| 6 | `AsciiString` | detected ASCII string run |
| 7 | `Utf16String` | detected UTF-16LE string run |
| 8 | `HighEntropy` | window entropy ≥ 7.2 bits (q ≥ 3686), not otherwise classified |
| 9 | `ZeroRun` | run of ≥ 16 zero bytes |
| 10 | `PadRun` | run of ≥ 16 identical non-zero bytes (0xCC, 0x90, …) |
| 11 | `Data` | default for mapped, unclassified bytes |
| 12 | `Overlay` | file bytes mapped by no section/segment (e.g., PE overlay) |

### 3.7 Warnings

```rust
pub struct Warning { pub code: WarningCode, pub detail: String }

pub enum WarningCode {
    TruncatedFile, MalformedSectionTable, SectionClamped, OverlappingSections,
    MalformedImports, ImportsMerged, MalformedRelocs, NoSymbols, SuspectedPacker,
    UnsupportedIsaTier2, DecodeErrors, BudgetExhausted,
    EdgeCapReached,            // analysis-side call-edge cap (§4.5.3); distinct from the
                               // render-side chord cap, which is reported via the
                               // `exeviz:chords_capped` PNG tEXt key (§7.2.5)
    FunctionRangeCapReached, SectionCountCapReached,
    ImportCountCapReached, ExportCountCapReached,   // §3.3's list caps; the tail is dropped
    ThunkCountCapReached, WarningCountCapReached,   // in canonical order
    FingerprintByteOnly,
    RawSalvage,                // container identification skipped: --raw-salvage mode (§4.10)
}
```

Warnings are data, not control flow: they are serialized in `Features`, echoed to stderr by the CLI, and never change the exit code (§9).

### 3.8 Field-packing summary

Packed base64 codecs (RFC 4648 standard alphabet, with padding, LE integers) are used for: `DigramField.counts_b64`, `TrigramCloud.points_b64`, `ClassMap.runs_b64`, `RelocDensity.counts_b64`, `Function.opclass_mix_b64`, and the three `TextureRun` arrays. Everything else is plain JSON integers/strings. Rationale: packing bounds every input-size-scaling field, keeping the byte-tier portion of the sidecar under ~1.5 MiB regardless of input; worst-case sidecar size is then dominated by the (capped) function and call-edge lists — honest numbers in §12.4.

### 3.9 Canonical ordering and `finalize()`

`Features` construction ends with a single normative `finalize()` step. It is the **only** place indices are assigned, and it runs exactly once (debug-asserted). `finalize()`:

0. Applies the §3.3 name cap, with the one shared truncation, before anything is sorted — names are sort keys, so a name truncated afterwards would order by a string the sidecar does not contain.

1. Sorts every collection by its documented key:

| Collection | Sort key (total order) |
|---|---|
| `sections` | (va asc, file_off asc, name asc bytewise) |
| `segments` | (va asc, file_off asc, raw_kind asc) |
| `imports` | (library asc bytewise, symbol asc bytewise) |
| `exports` | (va asc, name asc bytewise) |
| `functions` | (entry_va asc) |
| `functions[i].ranges` | (start VA asc) — coalesced before capping |
| `call_edges` | (from asc, target-kind rank Function<Import<Unknown, target index asc) |
| `thunks` | (va asc) |
| `texture.runs` | (section asc) |
| `strings.sample` | (len desc, file_off asc) |
| `warnings` | (code rank asc, detail asc bytewise) |
| `discovery.seeds_used` | (enum rank asc) |

Several of those keys are partial on their own — hostile containers do declare two sections at one VA, offset and name (§11.1's malformed corpus is built from exactly that) — so each is extended to a total order by the element's **remaining value fields**, never by its position or provisional index. The canonical form is then a function of the content alone: two elements that still tie are identical apart from `index`, so their relative order cannot reach the serialized bytes, and `finalize()`'s verification can reject a shuffled sidecar rather than re-blessing it. Four keys do identify exactly one record, and a repeat is rejected rather than ordered: `imports` on (library, symbol), `functions` on entry_va (first-claim ownership, §4.4.2), `call_edges` on (from, to) (§4.5.3 aggregates them), and `texture.runs` on section.

Imports that share a `(library, symbol)` after step 0 are merged here into one record, with `Warning::ImportsMerged` (§3.3); every other collection keeps repeated records, since two identical rows are interchangeable and hostile containers do produce them.

2. Assigns `index` fields **after** sorting: `sections[i].index = i`, likewise segments, imports, functions. All cross-references (`CallEdge.from`, `CallEdge.to`, `Thunk.import`, `TextureRun.section`) are rewritten to post-sort indices inside `finalize()`. No pre-sort index ever escapes.
3. Recomputes aggregates that depend on final indices (`Import.call_count`, `Function.callers_in/callees_out`).
4. Verifies invariants and panics on violation — such a panic is a bug, exit code 4 (§9.6). Structural: class map covers the file and its runs are maximal, ranges sorted/coalesced, no index out of bounds, no cap exceeded, hashes canonical lower-case hex, packed fields the length the schema fixes. Derived geometry, checked rather than trusted because a producer that gets it wrong draws wrong pixels rather than failing: the entropy curve's `window` and window count follow §3.4's rule for `input.file_size`; every `Section.entropy_q` equals the coverage-weighted window mean over that section's file range (§3.3), and its file range lies inside the file (§4.1's clamp); every `TextureRun` covers an executable section, starts at that section's VA, and carries `ceil(min(vsize, file_size) / 256)` spans (§3.5); every segment's file range lies inside the file, like a section's; and every `Function.cyclomatic` equals §4.5.1's `max(1, cfg_edges − basic_blocks + 2)`.

### 3.10 Canonical serialization

- Canonical form is **compact** `serde_json` (no whitespace), UTF-8. `--pretty` output exists for humans and is explicitly non-canonical; goldens and round-trip tests use the compact form.
- Field order is struct-declaration order (serde's default). Declaration order is therefore part of the schema and changing it bumps `FEATURES_FORMAT_VERSION`.
- **No maps.** The schema contains only structs, sequences, strings, booleans, and integers. `HashMap`/`BTreeMap` never appear in the schema (and `HashMap` never appears anywhere ordering-sensitive in `exeviz-core`, §10.3).
- **No floats.** A schema-walk test deserializes the sidecar into `serde_json::Value` and asserts every `Number` is an integer (§11.8).
- Enums serialize as their variant name strings; `Other(String)` variants as `{"other": "..."}`.

These rules make the sidecar byte-stable: same input + same `ANALYSIS_VERSION` ⇒ same bytes, on every platform (§10.6).

---

## 4. Analysis Pipeline

The pipeline is a fixed sequence of stages. Each stage reads the memory-mapped input (read-only) and/or prior stages' outputs, and appends to the `Features` under construction. Stage order: container parse → fused byte pass → function discovery → CFG metrics → classification → strings → packer heuristic → fingerprint → `finalize()`.

The fingerprint stage runs **before** `finalize()`, because `Identity` is a `Features` field and `finalize()` is what closes the value. That ordering is deliberate and it has one consequence worth stating where it can be missed: identity is defined over the **canonical** import strings (§3.3, §5.4), which `finalize()` also produces, so the fingerprint stage must canonicalize its own inputs rather than hash the container's raw names. `exeviz-core` exposes that as one call (`Container::canonical_import_blob`, with `canonical_import_strings` for the display form), and its result is byte-identical before and after `finalize()` — names capped, duplicates merged, count cap applied, all of it — so the two stages cannot disagree about what was hashed, and the sidecar always records the import list its own fingerprint was computed from. Any future step that changes what `finalize()` does to `container.imports` has to change that helper in the same commit, or this promise is quietly false.

### 4.1 Container parsing

`object` 0.39 parses ELF and PE. Policy for malformed tables — **degrade, warn, continue**:

- A file that cannot be identified as ELF or PE at all is an input error (exit 3) — unless the user opts into `--raw-salvage`, which skips container identification entirely (§4.10, §8.2).
- Section/segment entries whose file ranges extend past EOF are **clamped** to the file size; `Warning::SectionClamped` records each. `vsize` is clamped to 1 GiB per section, with `MalformedSectionTable` emitted when any clamp of this kind fires.
- Section counts above 4,096 are truncated to the first 4,096 in table order before the §3.9 sort (`SectionCountCapReached`).
- Overlapping file claims between sections are permitted (both formats allow them); byte-level attribution uses first-claim in §3.9 sort order (§4.8).
- Unparseable import/export/reloc tables produce empty collections plus `MalformedImports`/`MalformedRelocs`; they never abort.
- A truncated file parses as far as it goes (`TruncatedFile`).
- Import libraries are attributed per §3.3: an ELF symbol's `Verneed` file when it is versioned — a fact read out of the file — otherwise the sole `DT_NEEDED` entry no `Verneed` accounts for. That second half is an *inference*, and it holds only where the file's own tables support it: in a **program** (`PT_INTERP` present), for a **non-weak** undefined symbol, when **exactly one** needed library is unaccounted for. A shared object need not resolve its undefined symbols out of its own `DT_NEEDED` — a `dlopen`ed module resolves against the host process — and a weak undefined symbol (`__gmon_start__`, `_ITM_*`) is permitted to resolve to nothing at all; in both cases the library stays `""`, as it does with two or more unaccounted entries. The conditions are not decoration: without them 18.4% of the attributions produced were false against the libraries actually on the host, and with them **0.42%** are (202 of 48,349, audited against `DT_RPATH`/`DT_RUNPATH`, the file's own directory and `ldconfig -p`; only 0.03% are undefined in the whole declared closure). Unattributed is a true statement and a wrong `lib!symbol` token (§5.2) is not, so the trade is deliberate — and it is a real trade, not a free one: **69.3% of what the conditions withhold would have been correct**, including a `DT_SONAME`-bearing-library slice that is only 6.0% wrong. Admitting that slice would buy 32,890 true attributions for 2,112 false ones and take the false rate to 2.8%; v1 keeps precision. The deduction still resolves `bash` from 101 unattributed imports of 317 to 3 and `ls` from 6 of 116 to 3 — the residue in each being the weak sentinels — and 2.0% of all ELF imports system-wide.

Nothing after header identification is fatal. Hostile inputs are a fuzzing target (PR 14), not an error path.

**Container-parse budgets.** Container tables amplify: a few hundred kilobytes of header can name millions of entries, and thousands of entries can share one string, so the clamps above are paired with caps on *work and memory*, all reported as `BudgetExhausted` (§9.5) and all consumed in table order so the surviving prefix is deterministic. Imports and exports cap at **262,144 entries examined** — examined, not retained, because an entry whose name fails to read still costs a lookup and an output-only cap leaves the walk quadratic (a PE with 7,500 descriptors sharing one 75,000-entry thunk list is 733 KiB of file and was 17.6 s of parse before the cap counted work). Relocations cap at **4,194,304**, in both directions — entries retained *and* table entries or `SHT_RELR` bitmap words examined, because one bitmap word describes up to 63 relocations or none, and charging only what is emitted made 4,096 section headers sharing one blob of empty bitmaps an 8.4 s parse of a 1.01 MiB file (the cap is ~2× the largest real count in 19,449 containers; charging per bitmap *bit* instead was measured and rejected — `libwireshark.so` walks 4,764,879 bit positions to emit 1,934,855 real relocations). Any single name truncates at **4,096 bytes** and the *total* of all names retained caps at **16 MiB** (~3× the largest real total, `libclang-cpp.so`'s 5.1 MiB of export names) — the per-name limit alone bounds nothing, since 262,144 × 4,096 is a gigabyte. Library names are interned once per library rather than cloned per import, and truncate at **256 bytes** rather than 4,096 — a library name is a file name (63 bytes is the longest real one), and §3.3's `Import.library` is an owned `String`, so whatever the parser hands over is materialized once per import downstream: 4,096 bytes would be 1 GiB at the import cap and 256 is 67 MiB. Names are read one way only — bounded to the per-name cap, from the string table's bytes — because every library call that resolves a name scans to the next NUL with no bound but the file, and each is made once per table entry: that shape was found six times over (`.dynsym`, `DT_NEEDED`, PE import and export names, section names in both backends, and the symbol-version table, whose `Verneed`/`Vernaux` chains also have no record cap: **72 KiB of input, 18 s of parse, no warning**). `clippy.toml` and `scripts/lint-wall.sh` both refuse the alternatives. Tables the parser cannot bound are not handed to a library that materializes them: PE exports are walked from the borrowed address table rather than through `object`'s `exports()`, whose `Vec<Export>` cost 1,721 MiB on a 100 MiB input (203 MiB after), and export names are read within a bounded window rather than scanned to the next NUL, which was quadratic in file size. With every ELF cap saturated simultaneously, measured peak RSS is 131 MiB, inside §12.1's budget.

### 4.2 Fused byte pass

One O(n) pass over the mapped file computes, simultaneously: entropy windows, the digram field, the stride-sampled trigram cloud, and zero/pad run detection. This single pass is the performance floor (§12.2) — the file is read exactly once for all Tier 1 features.

The pass is parallelized deterministically: the file is split into fixed chunks by index (chunk = entropy-window-aligned, 1 MiB nominal); per-chunk partial results (digram partial grids, run fragments, window histograms) are merged **in index order** on the calling thread. Boundary digrams/trigrams between chunks are handled by a fixed 2-byte overlap owned by the lower-indexed chunk. Result equality with the serial implementation is test-enforced.

### 4.3 Integer entropy

For a window of `n` bytes with byte counts `c_b`: `H = log2(n) − (1/n)·Σ c_b·log2(c_b)`. To honor B2, this is evaluated in fixed point using a committed table `LOG2Q[c] = round(log2(c) · 2^16)` for `c ∈ 1..=81_920` (max window bytes = 65,536 + tail merge 16,383):

```
num = n·LOG2Q[n] − Σ_b c_b·LOG2Q[c_b]          // u64; max term ≈ 81,920 × 1,114,112 — no overflow
H_q = (512·num + (n·2^16)/2) / (n·2^16)         // u128 intermediate; round-half-up; 0 ..= 4096
```

The table is a **generated, committed source file** (no float evaluation at build or run time in `exeviz-core`); a test regenerates it with a reference implementation and compares (§11.8).

### 4.4 Function discovery

#### 4.4.1 Alternatives considered

- **Linear sweep** (disassemble every executable byte, restart after errors): maximal coverage, but it misclassifies embedded data as code, produces phantom functions, and — decisive for us — its output is *unstable*: inserting one byte of padding reshuffles downstream decoding. As an identity substrate it would make rebuild-invariance (G2) unattainable.
- **Recursive descent** from provable entry points: under-approximates coverage (misses functions reachable only through data-driven indirection), but everything it finds is high-confidence and stable under rebuilds. Related: on stripped binaries, `main` is often reached only via a register argument to `__libc_start_main` from `_start`, so descent alone misses it unless heuristics fill in.
- **Hybrid with speculative heuristics folded into one set:** best coverage, but it couples identity to heuristic quality — a heuristic improvement in v1.4 would change every fingerprint.

**Decision (Key Decision 5): two-phase discovery.** Recursive descent over a *canonical seed set* defines identity; provenance-tagged prologue scanning adds render-only coverage. Coverage improvements land in phase 2 without touching fingerprints; canonical-phase changes are versioned via `NORMALIZATION_VERSION`.

#### 4.4.2 Phase 1 — canonical discovery (defines the fingerprint set)

Phase 1 is **flag-independent**: no CLI flag alters it (in particular `--no-prologue-scan` does not — that flag governs phase 2 only). Its behavior is covered by `NORMALIZATION_VERSION`: any change to seeds, budgets, or descent rules bumps that constant, because it changes fingerprints.

Seeds, gathered in `SeedKind` rank order:

1. Entry point (`Entry`).
2. Exports (`Export`).
3. Function-typed symbols from `.symtab` and `.dynsym` / PE COFF symbols (`Symbol`, `DynSymbol`).
4. PLT stub targets and IAT-referencing jump stubs (`PltThunk`, `IatThunk`) — recorded as `Thunk`s, and their local callers descend through them.
5. PE x64 `.pdata`/`RUNTIME_FUNCTION` entries (`Pdata`).
6. ELF `.eh_frame` FDE start addresses, parsed with `gimli` (`EhFrame`) — the ELF analog of `.pdata`; compilers emit an FDE per function even in stripped binaries, so this seed carries most of the canonical coverage for stripped ELF. Malformed CFI parses as far as it goes (degrade-and-continue, §4.1 policy); FDE addresses outside executable sections are discarded.
7. ELF `.init_array`/`.fini_array`/`.ctors` entries (`InitArray`, `FiniArray`).
8. PE TLS callbacks (`TlsCallback`).

Descent worklist is a `BTreeSet<u64>` (deterministic order). Decoding uses `iced-x86` in the container's bitness. Rules:

- **First-claim byte ownership:** each byte belongs to at most one function; the worklist processes lower entry VAs first, and a descent that runs into already-claimed bytes stops there. Ownership disputes are impossible by construction.
- Direct `call` targets inside executable sections are queued as new function seeds (`CallTarget`).
- Unconditional `jmp` to an unclaimed executable VA outside the current function's ranges is treated as a tail call and queued.
- Indirect calls/jumps end the block; jump tables are followed only for the classic `lea/movsxd`-bounded pattern with in-section targets (bounded to 4,096 entries per table).
- Decode errors end the block and increment a per-run counter (`DecodeErrors` warning carries the total).
- **Fixed budgets:** ≤ 1,048,576 decoded instructions total, ≤ 65,536 functions. Exceeding either sets `BudgetExhausted` and `decode_budget_hit`; the partial set (deterministic, because the worklist order is deterministic) stands.

Every phase-1 function gets `fingerprint_member = true`. Note that symbols *do* seed phase 1 when present — so stripping a binary genuinely changes the discovered set (typically shrinking it). Identity therefore does not promise stripped == unstripped equality; it promises *proximity*, verified by the property test in §11.7: on the fixture pair, the stripped binary's canonical `norm_hash` multiset shares ≥ 75% of its members with the unstripped set, and ≥ 6 of 8 sketch lanes agree. The 6-of-8 threshold is deliberate: it is calibrated to realistic stripped-discovery loss rather than asserting an equality that discovery cannot deliver.

#### 4.4.3 Phase 2 — prologue scanning (render-only coverage)

Over executable bytes claimed by no phase-1 function, scan for x86/x86_64 prologue patterns (`push rbp; mov rbp,rsp`, `endbr64` + frame setup, PE `mov edi,edi; push ebp` hot-patch prologues, and 16-byte-aligned `sub rsp, imm` forms). Each hit seeds a bounded descent under the same ownership rules. Results get `Discovery::PrologueScan` and `fingerprint_member = false`.

Phase-2 functions are rendered at **reduced alpha** (45%, §7.2.4/§7.3.6) so uncertainty is visible in the artwork itself. `--no-prologue-scan` disables phase 2 entirely; because the fingerprint is computed over canonical phase-1 discovery regardless, this flag changes pictures (less coverage) but never identity.

#### 4.4.4 Stripped binaries

Stripped inputs get: entry descent, thunk seeds, `.pdata` (PE), **`.eh_frame` FDEs (ELF)**, init/fini arrays, TLS callbacks, plus phase-2 prologue scanning. `.eh_frame` seeding is part of canonical phase 1 **from the start** — promoted before `NORMALIZATION_VERSION` 1 ever freezes, so it costs no identity break and stripped ELF canonical coverage approaches unstripped coverage (Resolved Question 3). This substantially de-risks the sparse-mandala-hub scenario for stripped ELF; PE stripped binaries retain `.pdata` as their equivalent.

#### 4.4.5 Range coalescing cap

After descent, each function's claimed byte intervals are sorted by start VA and adjacent/overlapping intervals coalesced. If more than 64 ranges remain, the two consecutive ranges with the smallest gap are merged (ties: lower VA) repeatedly until 64 remain; merged ranges span their gaps, `claimed_len` keeps the exact claimed byte count, and `FunctionRangeCapReached` is emitted once per file. This keeps `Features` bounded against pathological/hostile layouts.

### 4.5 CFG metrics

#### 4.5.1 Blocks and edges

Within each function's claimed ranges: leaders = function entry, branch targets, instructions following branches/calls-noreturn/rets. Basic blocks and intra-function edges are counted; `cyclomatic = max(1, cfg_edges − basic_blocks + 2)` (single connected component per function by construction).

Three properties of that sentence are worth stating outright, because both plates read these numbers (§7.2.4, §7.3.5) and PR 6 measured all three against `objdump` on real material.

**`cfg_edges` counts distinct `(block, successor)` pairs** — the CFG is a simple digraph, not a multigraph. The distinction only shows up at a jump table whose cases share a body: a 256-entry table with four destinations is four edges. As a multigraph it would be 256, and the enclosing function's cyclomatic number would be ~250 rather than ~5.

**Two leader kinds are implied by "within each function's claimed ranges" rather than named above**, and both are required: the first instruction of every claimed interval (nothing inside the function falls into it — the preceding bytes belong to another function or to nobody), and every jump-table target the §4.4.2 matcher resolved (a branch target the instruction itself does not name). Without the second, a `switch`'s case blocks are unreachable islands with no edge into them.

**The closed form is the single-exit McCabe number, and it under-reports multi-exit functions by `returns − 1`.** McCabe's construction adds a virtual exit node with an edge from each returning block, giving `E − N + R + 1`; the form above is that with `R = 1`. So a function with one decision and two exits — a conditional that ends in `ret` on one side and a tail call on the other, which is extremely common — reports 1 where "decisions + 1" is 2. This is deliberate: the formula is normative, `finalize()` verifies every `Function.cyclomatic` against it (§3.9 step 4), and a producer that silently used a different one would make that check meaningless. Consumers that want a decision count should read `branch_count`, which is exact. Changing the formula would be an `ANALYSIS_VERSION` event and would have to move `verify()` in the same commit.

#### 4.5.2 Dominators and loops

Dominators via the Cooper–Harvey–Kennedy iterative algorithm over RPO; iteration count is bounded by a fixed cap (64 passes — far beyond convergence for any real CFG; hitting it is recorded via `BudgetExhausted` and the partial result stands, deterministically). Natural loops: back edge `n → h` where `h` dominates `n`; loop body via standard reverse-flood from `n` to `h`. `loop_depth_max` = deepest header-containment nesting. Irreducible flow simply contributes no natural loops — depth underestimates, never errors.

#### 4.5.3 Call edges

Call sites aggregate into `(from, to)` pairs with counts. Analysis-side cap: **262,144 distinct edges**. If exceeded, edges are sorted by (count desc, from asc, target rank/index asc) and the first 262,144 kept; `Warning::EdgeCapReached` is emitted. (The mandala applies its own, smaller render-side chord cap and reports it separately via the `exeviz:chords_capped` PNG tEXt key — §7.2.5. The two caps are independent and named distinctly on purpose.)

### 4.6 Semantic classification

The class map (§3.6) is built over file offsets by applying classifiers in **precedence order** — first match wins per byte:

1. `Header` — container header and table ranges reported by the parser.
2. `Relocation`, `SymbolTable` — section-kind driven.
3. `ImportStub` — thunk byte ranges.
4. `Code` — bytes claimed by any discovered function (phase 1 or 2).
5. `AsciiString` / `Utf16String` — detected string runs (§4.7).
6. `ZeroRun` / `PadRun` — runs ≥ 16 identical bytes.
7. `HighEntropy` — bytes in windows with `values_q ≥ 3686` (7.2 bits).
8. `CodeUnclaimed` — remaining bytes of executable sections.
9. `Data` — remaining mapped bytes.
10. `Overlay` — bytes mapped by no section/segment.

The result is RLE-encoded gap-free (§3.4) and tallied per section into `class_tally`.

### 4.7 Strings

Single scan for ASCII runs (≥ 6 printable bytes, NUL- or boundary-terminated) and UTF-16LE runs (≥ 6 units of printable ASCII low bytes with zero high bytes). Totals are exact; the sample keeps ≤ 512 entries by (len desc, file_off asc), text truncated to 64 bytes with `\xNN` escapes.

### 4.8 Entropy-window → VA mapping rule

Entropy windows live in file-offset space. VA-space consumers (mandala ring 2) map them as follows: for each section in §3.9 order, the file interval `[file_off, file_off + file_size)` maps linearly to VA interval `[va, va + min(vsize, file_size))`. A window's file interval is intersected with each section's file interval; each non-empty intersection yields one VA interval carrying the window's `values_q`. A window may map to zero (unmapped bytes), one, or several VA intervals; overlapping section claims resolve first-claim in §3.9 order. File-space consumers (tapestry) use windows directly with no mapping. The symmetric VA→file-offset rule (used for function outlines) inverts the same tables: `off = sec.file_off + (va − sec.va)`, valid for `va ∈ [sec.va, sec.va + min(vsize, file_size))`; VAs backed by no file bytes (BSS) translate to nothing.

### 4.9 Packer heuristic

A binary is flagged `SuspectedPacker` (warning only — **never** a failure) when at least two of: (a) ≥ 60% of mapped bytes lie in windows ≥ 7.0 bits; (b) fewer than 5 imports; (c) any writable+executable section; (d) known packer section names (`UPX!`, `UPX0`, `.aspack`, `.vmp0`, …). Packed inputs still get full Tier 1 features and best-effort Tier 2; identity falls back to ByteOnly per §5.6 if canonical discovery is too thin. Rendering proceeds — a packed binary's uniform high-entropy field is itself an honest portrait.

### 4.10 Raw-salvage mode

Under `--raw-salvage` (§8.2), the pipeline treats the input as a bag of bytes — **unconditionally**, even if the file would parse as ELF/PE (conditional fallback would make output depend on parser quirks; unconditional is deterministic and predictable). Precisely:

- **Container identification is skipped.** `InputInfo`: `format = Raw`, `arch = Other("unknown")`, `little_endian = true` (fixed, vacuous), `entry_va = 0`; filename/size/`file_blake3` as normal. `Container`: `sections`, `segments`, `imports`, `exports` empty; `relocs` = `{ bucket_bytes: 4096, base_va: 0, counts_b64: "", total: 0 }`. `Warning::RawSalvage` is always emitted.
- **The fused byte pass runs in full** (§4.2): entropy curve, digram field, trigram cloud, run detection — Tier 1 needs no container. The **string scanner** (§4.7) also runs: it operates on raw bytes.
- **Classification** uses a reduced precedence (no container-derived classes): `AsciiString`/`Utf16String` → `ZeroRun`/`PadRun` → `HighEntropy` → `Data`. The map is still gap-free over the whole file.
- **No discovery, no code tier:** `code` is present-but-empty. **Identity is ByteOnly** (§5.6) — this falls out of the existing trigger ("no executable sections") rather than being a special case, and remains flag-independent in the §5.6 sense: `--raw-salvage` selects *which* pipeline runs, and the ByteOnly construction within it depends on no other flag.
- **Rendering: tapestry only** (§8.2) — its file-offset addressing (§7.3.2) is total without any container. The entry marker is omitted (rule: drawn only when `format != Raw`, §7.3.7); outlines/constellations/tint are naturally absent (empty collections). Furniture degrades per §7.4.5.

The salvage sidecar is a valid `Features` value: `render --features`, `fingerprint`, and `diff` all work on it unchanged.

---

## 5. Fingerprint and Sketch

Identity is two-level: a **full fingerprint** (BLAKE3-256) drives all sub-seeds (§6), so any semantic change changes fine detail everywhere; an **8-lane MinHash sketch** keys the coarse visual parameters (palette family, hue nudge, texture tier, …), so *small* semantic changes keep the family resemblance. Rebuilds of identical source produce identical fingerprints; relatives look related.

### 5.1 Normalization goals

The normalized form of a function must be invariant under: rebuild (timestamps, build paths), relinking (layout/addresses), relocation base changes, and non-semantic register renaming — while preserving what the code *does*. Everything address-like is stripped or reduced to structure.

### 5.2 Token rules (NORMALIZATION_VERSION 1)

Each decoded instruction in a function (ranges walked in VA order) emits one token string:

- **Mnemonic:** lowercase `iced-x86` mnemonic.
- **Register operands:** register *class*, not identity: `gpr8|gpr16|gpr32|gpr64|xmm|ymm|zmm|mmx|st|seg|cr|dr|kreg`. (`mov rax, rbx` ≡ `mov rcx, rdx`.)
- **Memory operands:** emitted as `mem(...)` with:
  - RIP-relative displacements **dropped**: token `mem.rip` (the displacement is pure layout).
  - **Scale omitted** entirely (it is address arithmetic detail; keeping it adds noise under struct-layout churn without adding identity).
  - Segment overrides: `fs:`/`gs:` are **preserved** as `mem.fs`/`mem.gs` — they are semantically meaningful (TLS, syscall structures); all other segment prefixes are dropped.
  - Displacement values that overlap any relocation → literal token `rel`.
  - Otherwise displacement d: exact if |d| ≤ 256, else bucketed by bit width: `d9_16`, `d17_32`, `d33_64`.
- **Immediates:** exact if |imm| ≤ 256; else bucketed `i9_16` / `i17_32` / `i33_64`. Small immediates carry real semantics (indices, flags, syscall numbers); large ones are usually addresses or sizes that churn.
- **Call targets:** calls resolving (directly or through a thunk) to an import → verbatim `lib!symbol` (library lowercased, symbol case preserved) in its **canonical** form — the §3.3 name cap applied, i.e. exactly the string the finished sidecar carries, never the raw one. Bytes below 0x20, 0x7F, **and `\` itself** are escaped `\xNN` / `\\` **in the token only**, so §5.3's `'\n'` join stays unambiguous: `.dynstr` permits every byte but NUL, newline included, and an unescaped one would let two different token streams hash alike. Escaping the escape is not optional pedantry — without it `escape("b\nc")` and `escape("b\x0ac")` are both `b\x0ac`, and the collision returns one layer down. The rule is therefore stated as an invariant rather than a list: **the escape must be injective**, which requires escaping the escape character. (§4.7 uses the same `\xNN` shape for `StringRef.text`, where it is display data and injectivity does not matter; the two look identical and are not. `exeviz-core` exposes this one as `escape_name_for_token`.) Calls to known local functions → `call>fn`. Unresolvable → `call>?`.
- **Branches:** intra-function conditional/unconditional branches reduce to mnemonic + direction: `jne>` (forward), `jne<` (backward). **Inter-function jumps** (tail calls): `jmp>fn` when the target is a known local function; `j>ext` when it resolves to an import or external.

### 5.3 Per-function hash

`norm_hash` = first 16 bytes (hex) of `BLAKE3("exeviz norm v1\0" ‖ token₀ ‖ '\n' ‖ token₁ ‖ '\n' ‖ …)`. It appears in `Features` per function and is the shared currency of the fingerprint, the sketch, and `exeviz diff` (PR 16).

### 5.4 Fingerprint

```
fingerprint = BLAKE3(
    "exeviz fingerprint v1\0"
  ‖ LE u32 NORMALIZATION_VERSION
  ‖ concat(sorted multiset of norm_hash bytes, fingerprint_member functions only, duplicates kept)
  ‖ concat over canonical (library, symbol) import pairs in (library, symbol)
      order, deduplicated by pair, of
      (LE u32 length ‖ library ‖ LE u32 length ‖ symbol)
)
```

The import list is **length-framed, not separator-joined**, and framed **per half**: each import contributes `LE u32 ‖ library` then `LE u32 ‖ symbol`. No separator is safe at either level. An ELF `.dynstr` entry is NUL-terminated, so a symbol may legally contain any other byte — `\n` and `!` included: `{("a","b"), ("c","d")}` and `{("a","b\nc!d")}` would join identically at the list level, and `("a!b","c")` and `("a","b!c")` collide at the record level for the same reason. Framing both levels leaves the fingerprint no ambiguity to inherit; the `lib!symbol` display form (§5.2's tokens, §7.2.7's labels, §8.2's diff) keeps its `!` and its knowing looseness. `exeviz-core` produces the exact bytes as `Container::canonical_import_blob`, so PR 8 hashes them rather than re-deriving the encoding.

**The import pairs are the canonical ones** — §3.3-capped, deduplicated *by pair*, **and truncated at the §3.3 count cap**: the exact list `Features.container.imports` carries after `finalize()`, never the container's raw table. The helper mirrors `finalize()`'s import pipeline step for step so the two cannot come apart; restating half of it is how the count cap silently invalidated this guarantee once already. This is normative, not an implementation note: the two readings give different fingerprints for the same binary whenever a name exceeds the cap, and `NORMALIZATION_VERSION` covers the difference. Canonical wins for three reasons. The sidecar stays a faithful record of its own identity, so two sidecars with byte-identical `container.imports` always carry the same fingerprint and `exeviz diff` (§8.2) can explain a fingerprint difference from the data it has. Every identity input is bounded by the same caps as everything else. And nothing is lost by it: the §3.3 truncation carries a 64-bit digest of the full name, so capped names discriminate as well as raw ones except where two names collapse — and where they collapse, the sidecar cannot tell them apart either, which is precisely the case identity should not pretend to resolve.

Sorting both inputs makes the fingerprint **link-order invariant**. Only `fingerprint_member` (canonical phase-1) functions participate — see §4.4.2 for why this decouples identity from discovery heuristics and CLI flags. Function *names* never participate; a renamed symbol changes nothing.

### 5.5 Sketch

8 lanes; lane `j`:

```
LANE_SALT[j] = LE u64 from first 8 bytes of BLAKE3("exeviz sketch v1 lane {j}")
lane[j]      = min over fingerprint_member functions of
                 splitmix64( LE_u64(norm_hash[0..8]) ^ LANE_SALT[j] )
```

(Empty canonical set ⇒ ByteOnly identity, §5.6, which defines its own lanes.) Each lane is an independent MinHash draw, so per-lane stability does not depend on how many lanes exist: an f-fraction change to the canonical function multiset perturbs a lane when the lane's minimizing function is removed or a newly added function hashes below the current minimum — together probability ≈ 2f — so **each lane survives an f-fraction code change with probability ≈ 1 − 2f**. Worked example: at f = 5%, ≈ 90% survival per lane and P(≥ 6 of 8 lanes agree) = Σₖ₌₆⁸ C(8,k)·0.9ᵏ·0.1⁸⁻ᵏ ≈ 0.96 — comfortably above the §11.7 threshold, which is exactly the stability the coarse parameters need. This estimate (and whether 8 lanes / 6-of-8 is the right stability-variation point) is validated by the scheduled corpus calibration in PR 8, which must complete before `NORMALIZATION_VERSION` 1 freezes (Resolved Question 1; acceptance criteria there). The normative lane→parameter table is in §6.4.

`NORMALIZATION_VERSION` covers §5.2's token rules **and** §4.4.2's canonical discovery behavior: any change that can alter the fingerprint of an existing binary bumps it, and it is stamped into both the sidecar (`Identity.normalization_version`) and the PNG (§7.4.4).

### 5.6 ByteOnly fallback

Used when: canonical functions < 4, or canonical claimed code bytes < 2% of executable-section bytes, or Tier 2 is unavailable (unsupported ISA, no executable sections). `Identity.kind = ByteOnly`, `Warning::FingerprintByteOnly` emitted.

```
fingerprint = BLAKE3(
    "exeviz byteonly fingerprint v1\0"
  ‖ LE u64 file_size
  ‖ digram counts (65,536 × LE u32)
  ‖ entropy values_q (LE u16 each, in order)
)
lane[j] = min over trigram cloud points p of splitmix64( (u64)(p₀‖p₁‖p₂) ^ LANE_SALT[j] )
```

Hashing quantized byte *features* rather than raw file bytes is a choice about specification and reuse — the inputs are already-computed byte-pass products with documented encodings — not about robustness, and the sensitivity should be stated plainly: the ByteOnly fingerprint is a **byte-level identity** and changes under *any* content change, timestamps included (a PE `TimeDateStamp` edit alters a handful of digram counts, and BLAKE3 avalanches — exactly as a raw-byte hash would). Byte-level identity cannot promise more. Rebuild-*proximity* for ByteOnly inputs is carried by the **sketch lanes**, which are robust to few-byte perturbations: `k` changed sampled trigram points flip each lane with probability ≈ 2k/262,144 — removal of the point holding the minimum, or a new point hashing below it: the same two-term mechanism as §5.5's semantic lanes, at set size 262,144 — so a rewritten 4-byte `TimeDateStamp` (k ≤ 6 sampled points at stride 1) leaves all 8 lanes intact with probability ≳ 0.999 (failure ≈ 4×10⁻⁴). The construction is fully specified and deterministic.

The hash inputs are chosen to be **discovery-independent**: file size, digram counts, entropy windows, and the trigram cloud are all computed by the fused byte pass (§4.2), before and independent of function discovery. The class map is deliberately **excluded** — its `Code`/`CodeUnclaimed` runs embed discovery results including phase 2 (§4.6 item 4), so hashing it would couple ByteOnly identity to prologue-scan heuristics and to `--no-prologue-scan`, exactly the coupling two-phase discovery exists to prevent. The ByteOnly *triggering* thresholds (above) count canonical phase-1 functions only, so triggering is likewise flag-independent. Net invariant, stated once for both identity kinds: **no fingerprint or sketch input — Semantic or ByteOnly — depends on phase-2 discovery or on any CLI flag.** One boundary clarification: `--raw-salvage` (§4.10) is not an exception but a documented *mode switch* — it selects the ByteOnly pipeline for the whole run (equivalent to analyzing a different kind of input), and within either pipeline no flag moves identity; render-only flags (`--size`, `--arc-weighting`, `--no-furniture`) never reach analysis at all. The invariant is property-tested on the packed fixture with and without `--no-prologue-scan` (§11.6).

A note on lane saturation, since packed inputs are ByteOnly's canonical case: the lanes cannot saturate the 2²⁴ trigram space, because the cloud is capped at 262,144 stride-sampled points (§3.4) — ≤ 1.6% coverage — so two unrelated high-entropy inputs have trigram-set Jaccard well under 1% and near-independent lanes. Degenerate *low-diversity* inputs (e.g., two mostly-zero files) can share lanes and thus a coarse look; whether that case warrants count-sensitive lane elements is evaluated in PR 8's scheduled sketch calibration (Resolved Question 1) before `NORMALIZATION_VERSION` 1 freezes.

---

## 6. Seeding

### 6.1 Sub-seed derivation

All render-stage randomness flows from the fingerprint through BLAKE3's KDF:

```rust
fn layer_seed(fingerprint: &[u8; 32], plate: &str, layer: &str) -> [u8; 32] {
    blake3::derive_key(&format!("exeviz seed v1 {plate} {layer}"), fingerprint)
}
// e.g. contexts: "exeviz seed v1 mandala palette", "exeviz seed v1 tapestry jitter"
```

Each `(plate, layer)` pair gets an independent 256-bit seed. **Contexts deliberately exclude plate versions**: bumping `PLATE_VERSION` must not reshuffle layers that didn't change, and adding a new layer (new context string) never disturbs existing ones. Standard layer names: `"palette"`, `"layout"`, `"jitter"`; plates may add named layers (mandala adds `"chords"`, tapestry adds `"grain"`, `"glyphs"`).

### 6.2 RNG discipline

`ChaCha8Rng::from_seed(layer_seed(...))` is the **only** RNG type in the codebase. `thread_rng`, `SmallRng`, clock-, PID-, or env-derived entropy are banned (clippy lint wall + `disallowed_types`/`disallowed_methods`, PR 1). Sequential draws from a layer RNG are permitted only where iteration order is itself fixed and documented.

### 6.3 Order-independent indexed noise

Per-element jitter must not depend on iteration order or element count (or adding one chord would re-jitter every other chord). For element `i` of a layer:

```rust
fn noise(layer_seed64: u64, index: u64) -> u64 { splitmix64(layer_seed64 ^ index) }
// layer_seed64 = LE u64 of layer_seed bytes [0..8]
// unit interval: (noise >> 11) as f64 / 9007199254740992.0
//   (2^53 as an exact literal, == (1u64 << 53) as f64 — no powi; only IEEE-exact ops)
```

`splitmix64` is the standard finalizer (committed constants). Same element ⇒ same jitter, forever.

### 6.4 Sketch-lane → parameter table (normative)

| Lane | Parameter | Mapping |
|---|---|---|
| 0 | Palette family | `lane % 8` → family index (§7.4.2) |
| 1 | Hue nudge | `(lane % 25) − 12` → degrees ∈ [−12, +12] applied ÷2 → ±6° Oklch hue shift |
| 2 | Texture tier | `lane % 4` → hatch-density tier 0–3 (ring 3) |
| 3 | Global rotation θ₀ | `(lane % 256) / 256` turn (mandala) |
| 4 | Chord bundling β | `lane % 4` → {0.65, 0.72, 0.80, 0.88} |
| 5 | Tapestry grain intensity | `lane % 4` → {0, 1, 2, 3} lightness-jitter levels |
| 6 | Constellation glyph set | `lane % 4` → glyph set 0–3 |
| 7 | Background variant | `lane % 4` → near-black variant 0–3 |

Coarse look = sketch (stable under small change); fine detail = full-fingerprint layer seeds (avalanches under any change). That contrast is the identity design working as intended.

---

## 7. Plates

### 7.1 The `Plate` trait

```rust
pub struct RenderOpts {
    pub size: u32,
    pub furniture: bool,
    pub arc_weighting: ArcWeighting,   // Sqrt (default) | Proportional; consumed by the mandala only (§7.2.1)
}

pub enum ArcWeighting { Sqrt, Proportional }

pub trait Plate {
    fn id(&self) -> &'static str;           // "mandala", "tapestry"
    fn version(&self) -> u32;               // PLATE_VERSION; stamped in PNG tEXt
    fn description(&self) -> &'static str;  // one line; shown by `exeviz plates`
    fn render(&self, features: &Features, opts: &RenderOpts)
        -> Result<tiny_skia::Pixmap, RenderError>;
}
```

Plates are registered in a static, ordered list. All coordinates below are given for the default 2048×2048 canvas; stroke widths and font sizes scale linearly with `size/2048`. `size` is clamped to [512, 8192].

### 7.2 Plate A — circos mandala (`PLATE_VERSION` 1)

A circular portrait: address space bent into a ring, structure radiating inward, the call graph knotted through the hub.

#### 7.2.1 Angular layout: `theta(va)`

Sections with `vsize > 0`, in §3.9 order, receive contiguous angular arcs weighted by `vsize`, separated by gutters. The weighting function is selectable via `RenderOpts.arc_weighting` (`--arc-weighting`, §8.2): **sqrt** (the default) uses `w_i = sqrt(vsize_i)`, tempering lopsided binaries — one section holding 98% of Σvsize no longer crushes every other section to a sliver, at the cost of literal proportionality; **proportional** uses `w_i = vsize_i`, the strictly literal mapping (Resolved Question 4). `sqrt` is an IEEE-exact basic operation (§10.11), so both modes are deterministic without libm involvement. This is a **render-side geometry parameter exactly like `--size`**: it never reaches `exeviz-core`, touches no `Features` field, and cannot affect fingerprint or sketch — the §5.6 identity invariant is untouched by construction. Golden images pin the default (`sqrt`) everywhere, plus one 512² proportional-weighting mandala golden to pin the alternate path (§11.3, PR 11).

- Gutter `g = min(1.5°, 90°/S)` where S = participating section count (the shrink rule keeps gutters ≤ 25% of the circle for section-heavy files).
- Arc for section i: `arc_i = (w_i / Σ w_j) × (360° − S·g)`, with `w` per the selected weighting; minimum arc width 0.35° (deficit taken proportionally from the largest arcs).
- `theta(va) = θ₀ + start_i + (va − va_i)/vsize_i × arc_i`, where θ₀ is the sketch-lane-3 global rotation. VAs outside every section clamp to the nearest section edge.
- **>200 sections:** keep the 200 largest by (vsize desc, index asc); merge the rest into a single "residue" arc drawn with diagonal warning hatching. This is a **render-side** condition: the plate records `exeviz:sections_merged = "true"` in the PNG tEXt metadata (§7.4.4), and when furniture is on the mini section table footer notes `+N merged`. It is deliberately distinct from the analysis-side `SectionCountCapReached` warning, which fires only at the 4,096-entry parser cap (§4.1) — the same analysis/render split as `EdgeCapReached` vs `exeviz:chords_capped` (§4.5.3), and render code cannot emit `Warning`s in any case (warnings live in `Features`; B1).
- **Σvsize = 0:** fall back to equal arcs weighted by `file_size`; if that is also all-zero, the plate renders hub-only (digram rose §7.2.6 + rosette + furniture).
- **Single section:** full circle minus one gutter.

This `theta(va)` mapping is shared by every VA-addressed layer below.

#### 7.2.2 Ring bands and content region

The mandala's content region accounts for the furniture band (§7.4.5), mirroring the tapestry's rule (§7.3.1): with furniture **on** (the default), the content region is the `size × 0.90·size` rectangle above the band, so the center is at `(0.5·size, 0.45·size)` and `R = 0.94 × (0.90·size)/2`; with furniture **off**, the center is the canvas center and `R = 0.94 × size/2`. All radii below are exact fractions of R:

| Band | Radii | Content |
|---|---|---|
| Ring 1 | [0.92 R, 1.00 R] | section arcs, colored by `SectionKind`; r/w/x permission notches on the outer edge |
| Ring 2 | [0.80 R, 0.91 R] | entropy: radial intensity from `EntropyCurve` via the §4.8 window→VA mapping |
| Ring 3 | [0.66 R, 0.79 R] | instruction-length texture (hatching from `CodeTexture`, §7.2.3) |
| Ring 4 | [0.52 R, 0.65 R] | function arcs (§7.2.4) |
| Ring 5 | [0.40 R, 0.51 R] | import ticks + labels (§7.2.7) |
| Hub | [0.10 R, 0.38 R] | call-graph chords (§7.2.5) or digram rose (§7.2.6) |
| Rosette | [0, 0.09 R] | fingerprint rosette (§7.2.8) |

Ring 2 intensity: each mapped VA interval fills its angular extent with the entropy ramp (§7.4.3) at weight `(values_q/4096)^1.6` (render-stage float; `pow` through the `libm` crate per §10.11).

#### 7.2.3 Ring 3 — instruction-length hatching

For each `CodeTexture` span with `instr_count > 0` (VA-placed via `TextureRun.start_va`):

```
mean      μ  = len_sum / instr_count                    (f64, render stage)
variance  σ² = len_sq_sum / instr_count − μ²
```

Radial hatch lines fill the span's angular extent: hatch lines run radially across the full band [0.66 R, 0.79 R] at stroke width 1 px × size/2048; spacing `s = base_tier(lane 2) × (μ / 4.0)` px, measured along the arc at the band's mid-radius (0.725 R) and scaling linearly with size/2048, with normative tier values `base_tier ∈ {3.0, 4.5, 6.5, 9.0}` px (at size 2048) for tiers 0–3 (long average instructions → coarse open hatching; dense 1–3-byte arithmetic → fine tight hatching). Each hatch line's endpoints are jittered radially by `±0.02 R × min(σ², 20)/20` using indexed noise (§6.3, layer `"jitter"`, index = global span index). High-variance code looks jagged; padding sleds look machine-ruled. Spans with `instr_count = 0` and non-code angular regions leave ring 3 empty — absence of texture truthfully marks absence of decoded code. The tier constants are normative, not implementation detail: lane 2 carries cross-binary visual identity, so two implementations must agree on them.

#### 7.2.4 Ring 4 — function arcs

Each function draws **one arc per entry in `Function.ranges`** (this is why ranges are in the schema): angular extent = `[theta(start), theta(start+len)]`, radial thickness `t = 0.13 R × clamp(log2(1 + instr_count)/16, 0.15, 1.0)` centered in the band, color = ramp color of the function's dominant opclass (argmax of `opclass_mix`, ties → lower index). Functions with `fingerprint_member = false` (prologue-scan finds) draw at **45% alpha** — visible uncertainty (§4.4.3).

**Mid-VA** (needed as chord endpoint): the covered-byte midpoint — walk `ranges` in order accumulating lengths; the VA holding byte `⌊claimed_len/2⌋` is the midpoint. This lands the chord anchor inside actual code even for split functions, unlike an entry-VA or bounding-box midpoint.

#### 7.2.5 Hub — bundled call-graph chords

Each rendered `CallEdge` (self-edges skipped; `Unknown` targets skipped) becomes a cubic Bézier between function mid-VAs (imports anchor at their thunk tick angle, §7.2.7) on the hub circle r₀ = 0.38 R. Closed forms, with `Δ` = angular separation ∈ (0, π], `dir` = sign of the shorter path, β from sketch lane 4:

```
control radius   r_c = r₀ × (1 − β·(Δ/π))                    // long chords dive to the center: bundling
control points   C₁ at (r_c, θ_u + 0.18·Δ·dir),  C₂ at (r_c, θ_v − 0.18·Δ·dir)
width            w  = (size/2048) × min(0.6 + 0.35·log2(1 + count), 4.0) px
alpha            α  = min(0.05 + 0.03·log2(1 + count), 0.30)
```

**Chord cap: 20,000.** Selection is a total order: (count desc, from asc, target rank/index asc), first 20,000. **Draw order is separate from selection order:** selected chords are drawn sorted by (count asc, from asc, target asc) so the heaviest chords land on top. If the cap binds, the PNG records `exeviz:chords_capped = "true"` in its tEXt metadata (§7.4.4) — this render-side event is distinct from the analysis-side `EdgeCapReached` warning (§4.5.3).

#### 7.2.6 Hub fallback — digram rose

When fewer than 24 chords exist (stripped binary with poor discovery, packed input, Tier-1-only ISA — the acknowledged sparse-hub risk), the hub renders the **digram rose** instead: the 256×256 `DigramField` warped to polar coordinates — cell (x, y) → angle `θ₀ + 2π·x/256`, radius `0.10 R + 0.28 R·(y/256)`, intensity `log2(1+count)/log2(1+max)` on the entropy ramp. Pure Tier 1 data, always available, and visually distinctive per binary (code ridges become spokes, text blocks become sectors). The threshold (24) is a named constant; tuning it is part of PR 13.

#### 7.2.7 Ring 5 — import ticks and labels

One tick per import: angle = `theta(first thunk VA)` if the import has a thunk; else `theta(mid-VA of lowest-index caller)`; imports with neither are laid out evenly in (library, symbol) order starting at θ₀. Tick length scales with `log2(1 + call_count)`. Labels (`lib!symbol`, middle-truncated to 18 chars, stroke font): processed in (call_count desc, library asc, symbol asc) order, max 40; **greedy collision handling** — a label is placed only if its angular extent (text arc + 0.5° padding each side) does not intersect any already-placed label; otherwise the label is skipped and the tick remains. Deterministic because processing order is total.

#### 7.2.8 Fingerprint rosette

Center glyph, r < 0.09 R: the 32 fingerprint bytes become 32 petals; petal `i` has length `(0.03 + 0.06·byte/255) R` and stepped ramp hue. The rosette is a human-checkable visual checksum: two prints match iff their rosettes match.

#### 7.2.9 Edge cases

Covered above where they arise: single section, >200 sections, Σvsize = 0, tiny files (<4096 bytes: rings 2–4 sparse but well-defined; minimum arc rule prevents degenerate slivers), no functions (ring 4 empty, digram-rose hub), no imports (ring 5 empty). Empty file is an input error before rendering (§8.3).

#### 7.2.10 Normative compositing order

1. background fill → 2. ring 2 entropy → 3. ring 3 hatching → 4. ring 1 section arcs + permission notches → 5. ring 4 function arcs → 6. hub chords **or** digram rose → 7. ring 5 ticks → 8. ring 5 labels → 9. fingerprint rosette → 10. furniture band (if enabled). Any reordering is a `PLATE_VERSION` bump.

### 7.3 Plate B — Hilbert tapestry (`PLATE_VERSION` 1)

The whole file, byte by byte, folded onto a square so that file locality becomes 2-D locality — the classic byteplot made truthful to structure.

#### 7.3.1 Hilbert order and cell geometry

`k = clamp(⌈log2(max(file_size, 1)) / 2⌉, 6, 11)` → a `2^k × 2^k` grid of `4^k` cells (4,096 … 4,194,304). Bytes-per-cell `B = ceil(file_size / 4^k)`; cell `c` covers file offsets `[c·B, (c+1)·B)`; trailing cells past EOF render as background. The grid maps to the canvas content square with nearest-edge alignment (cells are square). With furniture on (§7.4.5), the content square has side `0.90 × size`, horizontally centered and vertically filling the top `0.90·size` region exactly — flush above the band, never overlapping it; with furniture off, side `0.97 × size`, canvas-centered.

`d2xy` (curve index → grid coordinates), standard iterative form:

```
fn d2xy(k, d) -> (x, y):
    (x, y, t) = (0, 0, d)
    for s in [1, 2, 4, …, 2^(k−1)]:
        rx = 1 & (t / 2)
        ry = 1 & (t ^ rx)
        if ry == 0:
            if rx == 1: (x, y) = (s−1−x, s−1−y)
            (x, y) = (y, x)
        (x, y) = (x + s·rx, y + s·ry)
        t = t / 4
    return (x, y)
```

Property tests (§11.8): bijectivity for k ≤ 11; adjacency (consecutive d differ by exactly 1 in exactly one coordinate); quadrant locality (indices [q·4^(k−1), (q+1)·4^(k−1)) stay within one quadrant).

#### 7.3.2 File-offset addressing (rationale)

The tapestry addresses **raw file offsets**, not VAs. Every byte of the file exists at exactly one offset, so the map is total and gap-free; VA space has holes, aliasing, and BSS ranges with no bytes at all, which would force arbitrary invention. Consequence: VA-native overlays (function outlines) translate VA→offset via the §4.8 rule; ranges with no file backing (BSS) are simply not outlined. This asymmetry is deliberate and documented — the mandala is the VA-space view; the tapestry is the file view.

#### 7.3.3 Streaming per-cell merge

Cells in Hilbert-index order are cells in file-offset order, so one coordinated sweep over the `ClassMap` runs and `EntropyCurve` windows computes per-cell aggregates in **O(1) memory per cell**: maintain a 13-counter class tally and an entropy accumulator for the *current* cell only; on crossing a cell boundary, emit (majority class, entropy mean) and reset. Majority class = argmax of the tally, ties → lower class index.

#### 7.3.4 Cell entropy (Features-only, invariant B1)

Cell entropy is an **exact integer coverage-weighted mean** over `EntropyCurve` windows — no raw bytes, no per-cell histogram. Window `w` covers file bytes `[w·W, (w+1)·W)` (tail rule §3.4); for cell `c` covering `[c·B, min((c+1)·B, file_size))`:

```
e_cell = round( Σ_w overlap_bytes(w, c) · values_q[w]  /  Σ_w overlap_bytes(w, c) )
         // u64 arithmetic, round-half-up — same rounding rule as §4.3
```

When `B < W` (small files) a cell lies inside one window and inherits its value; when `B > W` (large files) the mean genuinely averages. Either way the computation is exact, deterministic, and derived entirely from the sidecar — `render --features foo.json` with no binary present is byte-identical to rendering from the binary.

#### 7.3.5 Cell coloring

Three multiplied components, all Features-derived:

1. **Class color:** palette anchor for the majority class (§7.4.2).
2. **Opclass tint (code cells only):** the cell's owning function per the **cell-ownership rule** below contributes its dominant opclass; a fixed 16-entry tint table applies a small hue rotation. Code painted by *what kind* of code it is. Unowned cells get no tint.
3. **Hash grain:** per-cell lightness jitter `±(0.006 × grain_level(lane 5))` L units via indexed noise (§6.3, layer `"grain"`, index = cell index) — order-independent, gives large flat regions a woven texture instead of dead flatness.

Entropy modulates the result toward the entropy ramp's hot stop with weight `(e_cell/4096)^1.6` (§7.4.3): packed regions glow, zero padding recedes.

**Cell-ownership rule** (normative; the single rule shared by the opclass tint above and the function outlines of §7.3.6): for each cell, the candidates are the functions covering at least one of the cell's bytes (via ranges→offset translation, §4.8) **plus a synthetic no-owner candidate** that accrues every byte covered by no function. The winner is the candidate with the most bytes; a tie **among functions** resolves to the lower function index; a tie **between a function and no-owner** resolves to the function (boundary cells stay attached to code, which is what the outlines exist to show). Ownership is therefore a total partition — every cell is owned by exactly one function or unowned — so every grid edge has a well-defined boundary status. Two clarifications: this is a distinct computation from §7.3.3's majority *class* (which mixes all 13 byte classes and never names a function); and the function-vs-no-owner tie rule is load-bearing, not decorative — at `B = 2` (any ~5 MiB file), a function ending mid-cell against padding produces a 1-vs-1 function/no-owner split at roughly half of all function boundaries.

#### 7.3.6 Function outlines

Cap: **512 outlined functions**, selected by (instr_count desc, entry_va asc). Cell membership is the **cell-ownership rule of §7.3.5** — candidates are covering functions plus no-owner; most bytes wins; function-vs-function ties → lower index; function-vs-no-owner ties → the function — applied identically here and for the opclass tint, so outlines and tint never disagree about who owns a cell. **Boundary-segment extraction:** a grid edge is a boundary segment iff exactly one of its two adjacent cells belongs to the function; segments merge into polylines (collinear-run merging), stroked at 1 px (× size/2048) in the palette accent color. Phase-2 functions stroke at 45% alpha (§4.4.3). Outline density itself becomes texture: small-function-swarms read as fine crackle, big monoliths as calm plates.

#### 7.3.7 Import constellations and entry marker

Each import with a thunk places a glyph at the cell containing the thunk VA's file offset (§4.8 translation); glyph shape from set `lane 6` (four hand-designed stroked glyph sets: diamond/dot, circle/dot, 4-point star, triangle/tick). The top 24 imports by (call_count desc, library asc, symbol asc) get stroke-font labels with the same greedy collision rule as the mandala (placed iff no bounding-box intersection with already-placed labels, else glyph only). The **entry point** gets a distinct ring+crosshair marker at its cell — the one place every execution starts. The marker is drawn only when `format != Raw`: a raw-salvage input (§4.10) has no container and hence no entry, and `entry_va = 0` must not paint a false marker at cell 0.

#### 7.3.8 Edge cases

Tiny files (k floor = 6, B = 1, unused cells render background); empty `code` tier (no outlines, no tint — pure Tier 1 tapestry, still a complete artwork); overlay bytes render as class 12 (they are real file bytes); files > 4 GiB fall out of scope for v1 render caps (`B` grows; cells cap at 4^11).

#### 7.3.9 Normative compositing order

1. background fill → 2. cell field (class × tint × grain × entropy) → 3. function outlines → 4. entry marker → 5. constellation glyphs → 6. labels → 7. furniture band (if enabled). Any reordering is a `PLATE_VERSION` bump.

### 7.4 Shared render layers

#### 7.4.1 Stroke font

An embedded stroke font, rendered as stroked paths through tiny-skia. **All text is paths**: no font rasterizer, no platform font stack, no hinting variance — text is exactly as deterministic as any other geometry, and posters scale cleanly.

The font that ships is an **original single-stroke font in the Hershey simplex idiom**, not Hershey's own data — a knowing departure from this section as first written, recorded in full at **§2.4.3** along with why it was reviewed and kept and why replacing it is a pre-golden decision. Coverage is printable ASCII plus printable Latin-1 (191 glyphs), which is exactly the repertoire §7.4.4's transliteration emits; the accented letters are composed from an ASCII base plus a diacritic. Glyph metrics, the flattening rule for the arcs, and the coverage equality are all test-pinned.

#### 7.4.2 Palettes

Eight hand-tuned **Oklch** palette families (working names: *verdigris, oxide, aurora, mica, ember, tidal, gilt, nocturne*). Each family defines: 4 near-black background variants (lane 7), 13 byte-class anchors, **13 `SectionKind` anchors** (consumed by mandala ring 1 and the furniture kind glyphs — `SectionKind` and `ByteClass` coincidentally both have 13 variants but do not correspond semantically, so the two anchor sets are independent), a 2-stop entropy ramp (§7.4.3), a 16-entry opclass tint table, and an accent (outlines/furniture). Family selection = lane 0; hue nudge ±6° = lane 1; the `"palette"` layer seed perturbs chroma by bounded ±0.01 C. Exact control points are placeholder until the scheduled print-proof review lands during PR 9–10 (Resolved Question 2): all 8 families are proofed in print at the default 2048² size, the user signs off per family, and the anchors freeze **before the first golden images are cut** — so finalization causes no `PLATE_VERSION` churn. The *structure* above is normative now.

The background is a flat near-black warm charcoal fill (one of the four lane-7 variants, e.g. Oklch L ≈ 0.13). The "plate/manuscript" character of the output comes from composition — generous margins, a furniture band, stroked lettering — **not** from any simulated paper texture; the field is a flat fill, which keeps compositing trivial and prints cleanly.

Oklch→sRGB conversion goes through `palette` 0.7 built as `default-features = false, features = ["libm"]` — the exact form matters, because palette's libm code paths compile only when its `std` feature is off (§2.3) — so every transcendental in color math (pow/cbrt in the Oklab transforms) uses the pure-Rust `libm` crate (§10.11).

**Gamut mapping is normative, because it is output-defining.** An anchor plus the ±6° hue nudge plus the ±0.01 C perturbation can land outside sRGB, and what happens then decides pixels. The rule: convert **unclamped** (`palette`'s `FromColor` is defined as `from_color_unclamped(..).clamp()`, so using it would silently per-channel-clip and the question could never be asked), test the three channels against `[0, 1]` with a `1e-9` tolerance, and for a color outside, **reduce chroma** — never clip channels — by a **fixed 12-step bisection** on a chroma scale factor, then quantize with `round(x × 255)`. Fixed steps, not convergence: §10 mechanism 4. Chroma reduction rather than clipping because clipping trades hue for saturation, and an art-directed palette that says "this family's hue" must keep the hue: measured, the mapper holds hue to within 0.3° and lightness to within 0.001. In-gamut colors — which every shipped anchor is — cost one conversion and skip the search. The families are additionally **held** to the gamut: a test asserts every anchor of every family stays inside sRGB at **every one of the 25 hue nudges lane 1 can produce** (§6.4 quantizes the nudge to half-degree steps, so that axis is exhaustive rather than sampled) and at the chroma perturbation's bound — which covers the chroma axis outright, since for a fixed lightness and hue the in-gamut chromas are an interval `[0, C_max]`, so an anchor that survives `+0.01 C` survives everything below it. The values the print proof signs off are therefore the values that print. Whatever that proof changes, the same test holds the result; the render crate's family tables also record the per-family constraints the first cut ran into, because they bound what the proof can move.

#### 7.4.3 Entropy ramp

Per family, a two-stop Oklch ramp: low stop (muted: L ≈ 0.55, C ≈ 0.04, family hue) → high stop (hot: L ≈ 0.75, C ≈ 0.14, family-specific signal hue). Mix weight `(e_q/4096)^1.6` — the exponent biases visual emphasis toward genuinely high-entropy regions instead of washing everything amber. Used by mandala ring 2, the digram rose, and tapestry entropy modulation.

#### 7.4.4 PNG encoding

- `png` crate, RGBA8, **fixed filter** (Paeth on every row; adaptive filtering disabled), fixed compression level. Encoder behavior is additionally pinned by the committed lockfile.
- **No `tIME` chunk, ever** (wall-clock hole; §2.4).
- `tEXt` chunks in this fixed order:
  1. `exeviz:tool_version` 2. `exeviz:analysis_version` 3. `exeviz:normalization_version` 4. `exeviz:plate` 5. `exeviz:plate_version` 6. `exeviz:fingerprint` 7. `exeviz:fingerprint_kind` 8. `exeviz:input` 9. `exeviz:chords_capped` (mandala only, present only when `"true"`) 10. `exeviz:sections_merged` (mandala only, present only when `"true"`; §7.2.1)
- `tEXt` is Latin-1 by specification. Filenames are **transliterated deterministically**: scalars in the **printable** Latin-1 repertoire — `U+0020..=U+007E` and `U+00A0..=U+00FF` — pass through; all others become `?`. (As first written this rule said "scalars ≤ U+00FF"; the 65 scalars that differ — the C0 controls `U+0000..=U+001F` and `U+007F..=U+009F` — and the two measured reasons, are §2.4.4.) We chose transliteration over the `iTXt` (UTF-8) chunk deliberately: one text-encoding rule in the file instead of two, and every consumer handles `tEXt`. The same transliteration feeds the furniture filename line, so metadata and artwork always agree — and that sentence is true *by construction*, because the emitted repertoire and the stroke font's coverage (§7.4.1, §2.4.3) are the same 191 scalars, asserted in both directions.

tiny-skia note: compositing uses premultiplied alpha; its `demultiply` conversion is IEEE-754 **f64 arithmetic** (not integer). IEEE basic operations (+, −, ×, ÷, sqrt) are exactly specified and bit-reproducible across conforming platforms, and no libm/transcendental call is involved — so this path is deterministic without further action. The one compositing choice that is *not* free: `BlendMode::ColorDodge` and `BlendMode::ColorBurn` are the only tiny-skia paths that touch the approximate `recip_fast`, which differs between SSE, NEON and scalar builds, so plates must not use them (§2.3, §10.11). Every other mode is bit-identical across the three triples.

#### 7.4.5 Poster furniture

When `furniture = true`, the plate content occupies the top `0.90·size` region and the furniture band occupies exactly the `[0.90·size, size]` strip of the (always square) canvas, separated by a hairline rule — the 0.90 constant is normative, since both plates' content geometry (§7.2.2, §7.3.1) is derived from it. Each plate defines its content-region geometry against this band explicitly — tapestry in §7.3.1, mandala in §7.2.2 — so plate layout is fully determined under either furniture setting. Contents, left to right, all stroke-font paths: transliterated filename; format/arch/size line (`ELF64 x86_64 · 5,242,880 bytes`); mini section table (top 8 by vsize: name, kind glyph, perms, vsize); fingerprint (first 32 hex chars, `S`/`B` kind tag, normalization version); plate id + version; tool version. For raw-salvage renders (§4.10) the format/arch line reads `RAW · <size> bytes` and the mini section table is replaced by a single `raw salvage — no container` note; everything else is unchanged. Default: furniture **on** for both plates via `RenderOpts` — **decided** (Resolved Question 6): the band is the default for the tapestry as well as the mandala, and `--no-furniture` remains the full-bleed escape.

---

## 8. CLI

### 8.1 Subcommands

```
exeviz render <INPUT> [--plate mandala|tapestry|all] [--out PATH] [--size N]
              [--arc-weighting sqrt|proportional] [--no-furniture]
              [--no-prologue-scan] [--raw-salvage] [--emit-features PATH]
exeviz render --features SIDECAR.json [--plate …] [--out PATH] [--size N]
              [--arc-weighting …] [--no-furniture]
exeviz features <INPUT> [--out PATH] [--pretty] [--no-prologue-scan] [--raw-salvage]
exeviz fingerprint <INPUT> [--json] [--raw-salvage]
exeviz diff <A> <B> [--json]
exeviz plates
```

### 8.2 Flag semantics

- `--plate` (default `mandala`): `all` renders every registered plate; with `--out DIR`, filenames are `<input-stem>.<plate>.png`; with `--out FILE` and `all`, usage error.
- `--out` (default: `<input-stem>.<plate>.png` in CWD). Parent must exist; failure to write is exit 5.
- `--size` (default **2048**, clamp [512, 8192]): canvas edge in pixels.
- `--arc-weighting` (default **`sqrt`**): mandala section-arc weighting, `sqrt` or `proportional` (§7.2.1). Render-side geometry only, like `--size` — it never reaches analysis and can never affect fingerprint or sketch. Accepted with any plate selection; plates without VA-arc geometry (the tapestry) ignore it. Valid when rendering from a sidecar (it is not an analysis flag).
- `--raw-salvage`: treat the input as a bag of bytes, unconditionally — container identification is skipped even for valid ELF/PE (§4.10). Tier 1 features + strings only; ByteOnly identity; `Warning::RawSalvage`. Rendering is **tapestry-only**: `--plate mandala` or `--plate all` with `--raw-salvage` is a usage error (exit 2), and the default plate under `--raw-salvage` is `tapestry`. Valid with `render`, `features`, and `fingerprint`; mutually exclusive with `--features` (it is an analysis flag) and redundant-but-harmless with `--no-prologue-scan` (no discovery runs at all).
- `--features SIDECAR.json`: render from a sidecar, **no binary read** (invariant B1 exercised in production, not just tests). Mutually exclusive with a positional `INPUT` — supplying both is a usage error (exit 2). Also mutually exclusive with `--emit-features`, `--no-prologue-scan`, and `--raw-salvage` (all govern analysis, and no analysis runs) — any such combination is a usage error (exit 2). Sidecar `format_version` mismatch is an input error (exit 3).
- `--emit-features PATH`: also write the canonical sidecar produced during analysis.
- `--no-furniture`: full-bleed plate.
- `--no-prologue-scan`: disables discovery phase 2 only; per §4.4.2 it can change the picture but **never** the fingerprint.
- `features --pretty`: human-readable JSON, explicitly non-canonical (§3.10).
- `fingerprint`: prints `kind`, fingerprint hex, `normalization_version`, and the 8 sketch lanes (hex); `--json` for machine form.
- `diff <A> <B>`: `A` and `B` are each a binary **or** a `Features` sidecar (a file that parses as `Features` JSON is a sidecar; anything else is analyzed as a binary; mixed forms allowed). Analysis, when needed, is canonical phase 1 only — diff output is flag-independent, like identity itself (§5.6). The two identities must carry equal `normalization_version`; a mismatch is an input error (exit 3), since norm_hashes from different normalizations are incomparable. Output (human text, or a stable JSON object with `--json`): both fingerprints + kinds and whether they are equal; sketch-lane agreement (`n`/8); norm_hash multiset comparison — shared/only-in-A/only-in-B counts and the shared fraction of each side; import delta (added/removed `lib!symbol`, sorted). **Exit 0 whether or not the inputs differ** — unlike `diff(1)`, differences are data, not errors; nonzero exits follow §8.3 for input/usage problems only.
- `plates`: one line per registered plate: `id \t version \t description` (from `Plate::description()`).

### 8.3 Exit codes

| Code | Meaning |
|---|---|
| 0 | success (warnings allowed; warnings go to stderr, never stdout) |
| 2 | usage error (bad flags, unknown plate, `INPUT` + `--features` together) |
| 3 | input error (unreadable file, empty file, not ELF/PE, incompatible sidecar) |
| 4 | internal analysis failure (invariant panic — always a bug; message requests a report) |
| 5 | output error (cannot write PNG/JSON, canvas allocation failure) |

We call `clap`'s `try_parse` and **remap** its errors to this table ourselves rather than letting `Error::exit` choose (clap's own conventions have shifted across major versions). An integration test pins the exit code of canned invocations for every process-reachable row of the table (§11.10), so a clap upgrade cannot silently reshuffle codes.

---

## 9. Error Handling

Policy per failure class. The unifying rule: **once the container format is identified, exeviz always produces an image**; problems degrade specific layers and leave structured `Warning`s (§3.7), never abort.

### 9.1 Malformed containers

Clamp, warn, continue (§4.1). Absent/hostile tables produce empty collections plus warnings. Only "cannot identify as ELF or PE" (and unreadable/empty files) exits 3 by default — exeviz is a portrait tool for *programs*, and silently rendering arbitrary files would blur that stance (Resolved Question 5). Users who want the bag-of-bytes portrait anyway opt in explicitly with `--raw-salvage` (§4.10, §8.2), which renders any readable non-empty file as a Tier-1-only tapestry with ByteOnly identity.

### 9.2 Unsupported ISAs (Tier 2)

`Warning::UnsupportedIsaTier2`; `code` tier present-but-empty; identity = ByteOnly (§5.6). Mandala: rings 3–4 empty, hub = digram rose, ring 5 from import tables when parseable. Tapestry: no outlines/tint, full Tier 1 field. Exit 0 — first-class degradation (G4).

### 9.3 Packed inputs

`SuspectedPacker` warning (§4.9); everything proceeds. Thin canonical discovery triggers ByteOnly identity by the §5.6 thresholds. The render is an honest portrait of a packed file: uniform high-entropy field, sparse structure, digram-rose hub.

### 9.4 Decode errors

Per-block: end the block, count it. Aggregate `DecodeErrors` warning with total. Anti-disassembly tricks cost coverage (visible as `CodeUnclaimed` texture), never correctness.

### 9.5 Budget exhaustion

`BudgetExhausted` + `decode_budget_hit`; deterministic partial results stand (§4.4.2, §4.5.2). Caps with total-order selection rules cover call edges, chords, outlines, ranges, sections, strings (§10.10).

### 9.6 Internal invariant violations

`finalize()` verification failures and render-stage impossibilities panic with a bug-report message → exit 4. These are the only panics permitted by policy; fuzzing (PR 14) exists to hunt them down.

---

## 10. Determinism

The promise: **bit-identical output per (tool version, target triple, committed lockfile)** for both PNGs and sidecars; across platforms, sidecars are byte-identical and PNGs are visually identical. Eleven mechanisms, each mapped to the discipline it enforces:

1. **Single identity root, KDF-derived layer seeds.** All randomness derives from the fingerprint via `blake3::derive_key` per (plate, layer) with version-free contexts (§6.1) — adding plates/layers never reshuffles existing ones.
2. **ChaCha8Rng only.** No `thread_rng`, no clock/PID/env/locale entropy anywhere (§6.2); lint-enforced.
3. **No `HashMap` in ordering-sensitive paths.** `BTreeMap` or `Vec` + documented total-order sorts; `finalize()` (§3.9) is the single normative ordering point; schema forbids maps outright.
4. **Fixed iteration counts.** No converge-until-epsilon loops; dominator iteration and all descent loops carry fixed caps with deterministic partial results (§4.4.2, §4.5.2).
5. **Deterministic parallelism.** rayon work is partitioned by index and merged in index order; chunk boundaries are fixed by rule, not by scheduler (§4.2). Serial-equality test-enforced.
6. **Float-free, quantized `Features`** (invariant B2, §2.2): the sidecar is byte-stable cross-platform; libm variance cannot exist where there are no floats.
7. **Renderers consume only `Features`** (invariant B1, §2.2): the render is a pure function of (sidecar bytes, options, versions), proven by the render-from-sidecar equality test (§11.5).
8. **Versioning.** Four version constants (§2.5) stamped into sidecar and PNG `tEXt`; goldens change only alongside the owning version bump, CI-enforced (§11.9). `Cargo.lock` is committed and CI runs `--locked`; the bit-identity promise applies to lockfile-pinned builds.
9. **Three pinned golden triples.** Golden-image hashes are asserted in CI on `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, and `x86_64-unknown-linux-musl` (Resolved Question 7), each carrying the explicit bit-identity promise. There is **one shared golden set**, not three: with all transcendentals in pure-Rust `libm` and everything else IEEE-exact basic ops (mechanism 11), renders are expected bit-identical across these triples, and CI asserting the same hashes on all three runners *proves* it continuously. Divergence policy: a golden mismatch on one runner only is treated as a **determinism bug to root-cause first** (a missed transcendental, a platform-dependent dependency path), never routinely accommodated; only an irreducible divergence — none is currently known or expected — would split that triple into a per-triple golden overlay directory, and that step requires a design-level review plus an update to §1.5's promise wording. Other triples: sidecars byte-identical, images visually identical (non-goal §1.5 scopes this explicitly).
10. **Deterministic downsampling and caps.** Every unbounded dimension has a cap with a documented total-order selection rule: trigram stride, call-edge cap, chord cap + separate draw order, outline cap, string sample, section merge, range coalescing (§4.4.5, §4.5.3, §7.2.5, §7.3.6).
11. **Pure-Rust `libm` on every transcendental path.** Same-triple builds are *not* safe from libc: glibc's transcendental results have changed between releases (e.g., 2.17 → 2.34), so `x.powf(y)`/`x.ln()`/`sin`/`cos` via std can differ under the same target triple. Concretely: `exeviz-render` — the only crate with transcendentals — routes every one through the `libm` crate, and that means its dependencies' transcendentals too, not just its own call sites. `palette` is built as `default-features = false, features = ["libm"]` (the exact form matters; palette's libm paths compile only with `std` off). `tiny-skia` is built as `default-features = false, features = ["no-std-float", "simd"]`: its `std` feature does nothing but choose the float backend, and that backend carries `sin`/`cos`/`acos`/`powf` on the rotation and cubic-stroking paths, so `std` would place the host libc inside every rotated label and every bundled chord — glibc on the `-gnu` runners, musl on the `-musl` one, against a shared golden set. A CI probe asserts each resolved feature set (§2.3). tiny-skia's `simd` feature is normative too, and is the one place where pure-Rust code is still architecture-dependent: its approximate `recip_fast` differs between SSE, NEON and the scalar fallback, which puts the `color_dodge` and `color_burn` blend modes — and only those — off-limits to plates (§2.3, §7.4.4; a source scan enforces it). exeviz's own math calls `libm::` directly. `exeviz-core` has no float math at all by construction (B2), and `exeviz-cli` has none. The clippy `disallowed_methods` wall bans the std float transcendental methods (`powf`, `ln`, `log2`, `exp`, `sin`, `cos`, `tan`, …) in both `exeviz-render` and `exeviz-core` as belt-and-braces — noting that clippy sees only our code, which is why the palette and tiny-skia feature-set probes exist for dependency-internal calls. IEEE-exact basic operations (+, −, ×, ÷, `sqrt`) remain allowed — they are bit-specified by IEEE 754 (this is also why tiny-skia's f64 `demultiply` needs no mitigation, §7.4.4).

---

## 11. Testing

### 11.1 Fixture corpus

Committed under `fixtures/`, built by a checked-in generator (assembler + linker scripts + tiny C sources with pinned flags) so fixtures are reproducible and license-clean: static & dynamic hello-world (ELF + PE via mingw), a mid-size Rust binary, stripped variants of each, a relinked (shuffled object order) variant, a rebased variant, a self-built UPX-style packed sample, and **malformed fixtures** (truncated section header table, section file ranges past EOF, overlapping sections, zero-vsize sections, absurd section counts, truncated imports) — the malformed set lands with the parser in PR 2 and grows from fuzzing finds.

### 11.2 Golden features

For each fixture: byte-comparison of the canonical compact sidecar against a committed golden, with `tool_version` **normalized** (replaced by a fixed token before comparison) and `analysis_version` asserted to equal `ANALYSIS_VERSION` — so releases don't churn feature goldens, and analysis changes can't hide without a version bump.

### 11.3 Golden images

BLAKE3 hashes of encoded PNGs — **one shared golden set, asserted on all three pinned triples** (`x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`; divergence policy in §10.9). Per plate: fast 512² goldens for every fixture **plus one 2048² default-size golden** (encoder behavior, label layout, and cap interactions differ with scale; the default size must be covered by exactly what users run). The mandala additionally gets **one 512² `--arc-weighting proportional` golden** so the non-default weighting path is pinned (§7.2.1); all other image goldens use the defaults.

### 11.4 Cross-process determinism harness

Each fixture rendered twice in separate processes, plus once with different CWD, locale (`LC_ALL=C` vs `en_US.UTF-8`), env, and `RAYON_NUM_THREADS` ∈ {1, 8}; all outputs byte-compared. Runs on the full three-triple CI matrix (§10.9). Catches ambient-authority leaks that unit tests can't.

### 11.5 Sidecar round-trip and B1 proof

(a) `Features` → JSON → parse → re-serialize is byte-identical. (b) `render <binary>` output is byte-identical to `render --features <sidecar>` output with the binary **absent** (moved away) — the production proof of invariant B1.

### 11.6 Fingerprint property tests

Link-order invariance (relinked fixture ⇒ identical fingerprint); rebuild invariance (rebuild in different directory/timestamp ⇒ identical); rebase invariance (rebased fixture ⇒ identical); rename invariance (symbol-renamed ⇒ identical); ByteOnly triggering on the packed fixture; **flag-independence of identity** — every fixture (packed fixture included, since it exercises the ByteOnly path) analyzed with and without `--no-prologue-scan` produces identical fingerprint and sketch (§4.4.2, §5.6).

### 11.7 Stripped-proximity property

On the stripped/unstripped fixture pair (deterministic, so thresholds are stable): ≥ 75% of the stripped binary's canonical `norm_hash` multiset present in the unstripped set, and ≥ 6 of 8 sketch lanes equal (§4.4.2). Owned and potentially tightened by PR 13.

### 11.8 Unit and property tests

Hilbert `d2xy` bijectivity/adjacency/locality (§7.3.1); integer-entropy vs float reference (±1 quantum) and `LOG2Q` table regeneration; RLE gap-free invariant (Σ lengths == file size); `finalize()` ordering and index-assignment; schema-walk no-floats test; declared-field-order test; `u16` texture-bound proofs as debug asserts + tests; serial-vs-parallel byte-pass equality.

### 11.9 CI golden/version rule

A CI script enforces golden↔version coupling in both directions, with an ownership rule that accounts for upstream inputs. **Feature goldens** may change only alongside an `ANALYSIS_VERSION` or `FEATURES_FORMAT_VERSION` bump in the same change (a `NORMALIZATION_VERSION` bump always entails an `ANALYSIS_VERSION` bump, since `Identity` is analysis output). **Image goldens** may change only alongside the owning plate's `PLATE_VERSION` bump **or** alongside an upstream `ANALYSIS_VERSION`/`NORMALIZATION_VERSION` bump in the same change — that upstream escape is necessary, not lenient: golden PNGs embed `exeviz:analysis_version` and `exeviz:normalization_version` in their tEXt chunks (§7.4.4), and any fingerprint movement reseeds every layer (§6.1), so **every** such bump necessarily regenerates **every** image golden with no plate having changed. `FEATURES_FORMAT_VERSION` is deliberately **not** in the image-golden escape: it appears in no tEXt chunk, and a pure schema-*shape* bump (§2.5) alters sidecar bytes without changing any rendered value or the fingerprint — the PNGs stay put. (A shape change bundled with an analysis-output change carries an `ANALYSIS_VERSION` bump, which supplies the escape.) A plate-only change still requires that plate's `PLATE_VERSION`. The inverse (staleness) rule, per constant: a `PLATE_VERSION` bump with that plate's goldens untouched is stale; an `ANALYSIS_VERSION` or `NORMALIZATION_VERSION` bump with feature goldens or *any* image golden untouched is stale (for images, the tEXt chunks alone guarantee byte changes); a `FEATURES_FORMAT_VERSION`-only bump requires touched **feature** goldens and says nothing about image goldens — §12.4's sanctioned short-field-name migration is exactly such a pure-shape bump and must pass CI with every image golden untouched. CI builds and tests `--locked` throughout.

### 11.10 Exit-code pinning

Integration test running canned invocations for every **process-reachable** row of the §8.3 table — 0, 2, 3, and 5 — asserting exact codes; the guard for the clap `try_parse` remap. Row 4 (internal invariant panic) is unreachable by any canned invocation in a correct build *by definition* — that is what the row means — so it is pinned differently: a unit test on the error-to-exit-code mapping function asserts that the invariant-panic error variant maps to 4. No test-only panic backdoor is compiled into the shipping binary; determinism discipline forbids ambient triggers, and a unit test on the mapping gives the same regression protection.

---

## 12. Performance

### 12.1 Targets (advisory)

Measured by criterion benchmarks on documented reference hardware; **advisory, not CI-enforced gates** — the benchmark job reports deltas and a human judges them (PR 15 matches this policy). Determinism is enforced; speed is tracked.

| Scenario | Target |
|---|---|
| 5 MiB stripped ELF: full analysis | ≤ 1.5 s |
| 5 MiB: each plate at 2048² | ≤ 1.0 s |
| 100 MiB binary: full analysis | ≤ 20 s |
| Peak RSS | ≤ input size + 400 MiB |

### 12.2 Cost model

- **The fused byte pass is the floor**: every Tier 1 feature requires touching all n bytes once; the fusion (§4.2) guarantees exactly once, from a read-only mmap. Nothing else in the pipeline is allowed to re-read the whole file.
- Disassembly: O(decoded instructions), hard-capped at 1,048,576 (§4.4.2) — bounded regardless of input size.
- CFG + dominators: near-linear in instructions + edges for reducible CFGs; capped iteration (§4.5.2).
- Render: O(cells + chords + outline segments), every term capped (§12.3).

### 12.3 Render caps

Canvas ≤ 8192²; tapestry cells ≤ 4^11 = 4,194,304; chords ≤ 20,000; outlines ≤ 512 functions; labels ≤ 40 (mandala) / 24 (tapestry); texture spans bounded by executable bytes / 256. No render dimension scales unboundedly with input size.

### 12.4 Sidecar sizing (honest numbers)

Byte-tier fields are input-size-independent after their caps: digram field 256 KiB raw ≈ 342 KiB base64 (always), trigram cloud ≤ 768 KiB raw ≈ 1 MiB encoded (cap), class map RLE typically tens of KiB, `CodeTexture` ~160 KiB encoded for 5 MiB of code — the byte tier totals ≲ 1.5 MiB regardless of input. Measured against the finished byte pass (PR 4), the digram field is **349,528 bytes in every sidecar** and the byte tier lands at 1.08–1.35 MiB for inputs from 4 KiB to 194 MiB.

"Input-size-independent" cuts both ways, and the floor is the half worth stating: the digram grid is dense and unconditional, so **no sidecar is smaller than ~343 KiB** whatever the input. A 52-byte ELF header — the shortest prefix that still identifies as a container — produces a 351,483-byte sidecar, **6,759× the input** (PR 4 measured 351,220 / 6,754×; PR 8's real `Identity` costs 135 bytes of sketch decimals and 129 for the `FingerprintByteOnly` warning record this input earns). Small inputs therefore produce ratios in the thousands; this is a property of a dense 256×256 counter grid, not a defect, and it is pinned — on real pipeline output, not a synthetic value — by `exeviz-core/tests/sidecar_sizing.rs` alongside the ceilings below.

The container tier is bounded twice over. The parser applies its own budgets first (§4.1) — caps on imports, exports, sections, segments and relocations, plus a 16 MiB ceiling on total name bytes — and `finalize()` then applies the schema's own caps to whatever survives, so neither stage depends on the other being correct. `RelocDensity` is bucketed and therefore fixed-size regardless of the relocation count.

Function and edge lists dominate the worst case, so here is the arithmetic done honestly. Every number below is measured, not estimated: `exeviz-core/tests/sidecar_sizing.rs` builds each shape and asserts its size, so these figures stay true or CI says so.

A minimal `Function` record in compact JSON with declaration-order field names — one range, no symbol name, a 32-char `norm_hash`, an 88-char `opclass_mix_b64`, a 15-entry `len_hist` — measures **468 B**; a `CallEdge` measures **49 B**. At the caps on that shape: 65,536 functions ≈ **29 MiB** plus 262,144 edges ≈ **12 MiB**, giving **~43 MiB**. But the caps permit a much larger record than the minimal one: at the 64-range coalescing cap (§4.4.5) with a name at the 256-byte cap (§3.3), a `Function` measures **1,480 B**, which puts the code tier's ceiling near **~105 MiB**.

The container lists carry the rest. They mirror tables that scale with the input, so §3.3 caps them, and at those caps with every name at 256 bytes they measure: imports 566 B × 65,536 ≈ 35 MiB, exports 281 B × 65,536 ≈ 18 MiB, warnings 290 B × 16,384 ≈ 4.5 MiB, thunks 42 B × 65,536 ≈ 2.6 MiB — **~60 MiB** together. Whole-sidecar pathological ceiling, all caps saturated at once: **~166 MiB**. All of these are ceilings only adversarial inputs approach; the point of stating them is that they exist.

**Typical mid-size binaries produce 2.5–7.5 MiB sidecars**: 2,000 functions with 6,000 edges measures 2.5 MiB and 10,000 functions with 30,000 edges measures 7.2 MiB, of which ~1.4 MiB is the input-independent byte tier in both cases (the trigram cloud saturates its cap for any input over ~256 KiB, so the byte tier is effectively a floor rather than a variable).

Segments add ~6.5 MiB at their own cap (103 B × 65,536), taking the container tier to ~67 MiB and the whole-sidecar figure to **~173 MiB**. One term is *not* bounded by a constant, and that figure excludes it: the class map is gap-free (§3.4), so an input whose byte class alternates every byte produces one run per byte at ~6.7 encoded bytes each, and no cap can be applied without breaking coverage. Typical maps are tens of KiB — the alternating case is the one place where sidecar size still scales with input size, and it is the honest exception to the paragraph above.

We accept the pathological ceiling for v1: every term but the class map is bounded by a constant — the function, edge, range, import, export, segment, thunk, warning and name caps, each enforced by `finalize()` — the ceiling is reached only by adversarial inputs, and a sidecar exists to be complete, not small. If it matters in practice, the sanctioned mitigation is short serde field names for `Function`/`CallEdge` (roughly halves those terms) behind a `FEATURES_FORMAT_VERSION` bump — deliberately not spent now, because readable field names are worth more than disk in the common case.

---

## Key Decisions

1. **Rust, three-crate workspace with an enforced dependency policy** (§2.1, §2.3). Analysis, rendering, and CLI concerns cannot bleed into each other; `exeviz-render` compiles against a types-only view of core. Rust gives memory safety against hostile inputs without a runtime.
2. **Renderers consume only `Features` (B1)** (§2.2). Makes renders reproducible from sidecars alone, makes plates testable without binaries, and forces every visual encoding to be an explicit schema field — including tapestry cell entropy, which is defined as an integer mean over `EntropyCurve` windows precisely so no raw byte is ever needed at render time (§7.3.4).
3. **Float-free, quantized `Features` (B2)** (§2.2, §4.3). Byte-stable sidecars across platforms; all float variance confined to the render stage where mechanism 11 handles it. Cost: fixed-point entropy math and quantization rules — paid once, in one module.
4. **Bit-identity scoped per (version, target triple, lockfile), explicitly promised and golden-verified on three triples (x86_64-gnu, aarch64-gnu, x86_64-musl) with one shared golden set; elsewhere visually identical + sidecar byte-identical** (§10.9). Universal pixel identity would require a software float pipeline for marginal benefit — but the libm + IEEE-exact discipline makes the three Linux triples bit-identical in practice, so CI asserts it rather than leaving it folklore; the sidecar carries reproducibility everywhere else.
5. **Two-phase function discovery: canonical recursive descent defines identity; provenance-tagged prologue scanning adds render-only coverage** (§4.4). Linear sweep was rejected as an identity substrate (unstable under padding/layout churn, phantom code); a single merged heuristic set was rejected because identity must not move when heuristics improve. Phase 1 is flag-independent, versioned by `NORMALIZATION_VERSION`, and seeded richly from the start — including gimli-parsed ELF `.eh_frame` FDEs (promoted into v1 before `NORMALIZATION_VERSION` 1 freezes, so stripped ELF gets near-unstripped canonical coverage at zero identity cost — Resolved Question 3) alongside PE `.pdata`; phase 2 renders at reduced alpha so uncertainty is visible. Stripped-vs-unstripped is a proximity guarantee, not equality (§4.4.2, §11.7).
6. **Fingerprint normalization = mnemonic + operand kinds; register classes; small immediates exact, large bucketed; relocated/RIP values stripped; imports verbatim; branches as direction; tail calls as `jmp>fn`/`j>ext`; `fs:`/`gs:` preserved; scale omitted** (§5.2). Chosen to make rebuilds identical and relatives near — the whole point of keying art to semantics.
7. **Two-level identity: full fingerprint → layer seeds; 8-lane MinHash sketch → coarse look** (§5.5, §6.4). Small edits keep palette/rotation/texture family while fine detail avalanches — "related binaries look related" made mechanical.
8. **`blake3::derive_key` seeding with version-free contexts** (§6.1). New layers/plates never reshuffle existing ones; version bumps don't either.
9. **ChaCha8Rng only + order-independent indexed `splitmix64` noise** (§6.2, §6.3). Jitter attaches to element identity, not iteration order; ambient entropy is lint-banned.
10. **iced-x86 for v1; capstone 0.14 later for ARM/RISC-V** (§1.2). iced-x86 gives exact lengths, rich operand metadata, and pure-Rust determinism for the x86 family; other ISAs degrade to first-class Tier 1 meanwhile.
11. **`png` crate directly, not `image`; `tEXt` with deterministic Latin-1 transliteration, not `iTXt`** (§2.4, §7.4.4). Ordered metadata chunks, suppressed `tIME`, and exactly one text-encoding rule in the file.
12. **Pure-Rust `libm` for all transcendentals + clippy lint wall banning std float transcendentals** (§10.11). glibc's libm changes between versions on the *same* triple; determinism cannot depend on the host's libc. `palette` must be built `default-features = false, features = ["libm"]` — its libm feature is inert while `std` is on — with a CI feature-set probe guarding against drift (§2.3), because clippy cannot see dependency-internal std calls. IEEE-exact basic ops stay on hardware.
13. **All text as embedded stroke paths** (§7.4.1). No font stack, no rasterizer variance, scales as geometry. The font is an original one in the Hershey simplex idiom rather than Hershey's own data, covering printable ASCII and printable Latin-1 so that artwork and `tEXt` metadata share one text repertoire (§2.4.3, §2.4.4).
14. **Eight hand-tuned Oklch palette families, sketch-selected, seed-perturbed within bounds** (§7.4.2). Art-directed color with mechanical variation; perceptually uniform space keeps ramps honest.
15. **Tapestry addresses file offsets; mandala addresses VAs** (§7.3.2, §7.2.1). The file view is total and gap-free; the VA view is where structure lives. Each plate takes the space where its statement is truthful, with explicit §4.8 translation rules between them.
16. **Static renders first; serializable `Features` makes a viewer additive; poster furniture with text-as-paths** (§1.5, §7.4.5). The sidecar is the API a future interactive viewer consumes; nothing in v1 needs rework for it.

---

## Supporting Material

### 14.1 Lineage

Byteplots and digram plots (Greg Conti, *Visual analysis of binary data*); Hilbert-curve binary visualization (Aldo Cortesi, binvis.io); trigram clouds and ISA-signature classification (Christopher Domas, Cantor.Dust; Battelle cantordust Ghidra plugin). exeviz borrows their encodings' truthfulness and redirects it from triage to portraiture.

### 14.2 OpClass table (16 classes)

| # | Class | | # | Class |
|---|---|---|---|---|
| 0 | `Arith` (add/sub/inc/dec/cmp) | | 8 | `Call` |
| 1 | `Logic` (and/or/xor/not/test) | | 9 | `Ret` |
| 2 | `Shift` (shl/shr/rol/…) | | 10 | `SimdInt` |
| 3 | `MulDiv` | | 11 | `SimdFp` |
| 4 | `Mov` (mov/lea/movzx/…) | | 12 | `Crypto` (AES-NI, SHA-NI, PCLMUL) |
| 5 | `Stack` (push/pop) | | 13 | `System` (privileged, syscall, cpuid, in/out) |
| 6 | `CondBranch` | | 14 | `Nop` (nop, multi-byte nop, int3 pads) |
| 7 | `Jump` (unconditional) | | 15 | `Other` |

Classification is a fixed committed table from iced-x86 mnemonic → class; changes bump `ANALYSIS_VERSION`.

### 14.3 Version constants (initial)

`FEATURES_FORMAT_VERSION = 1`, `ANALYSIS_VERSION = 1`, `NORMALIZATION_VERSION = 1`, mandala `PLATE_VERSION = 1`, tapestry `PLATE_VERSION = 1`.

### 14.4 Crate versions

`object` 0.39 (`default-features = false, features = ["read_core", "elf", "pe", "std"]` — §2.3) · `iced-x86` 1.21 · `gimli` 0.31 (`.eh_frame` FDE parsing, canonical phase-1 seed — §4.4.2) · `tiny-skia` 0.12 (`default-features = false, features = ["no-std-float", "simd"]` — the float backend, not packaging: §2.3, §10.11) · `blake3` 1.8 · `rand_chacha` 0.10 · `palette` 0.7 (`default-features = false, features = ["libm"]` — §2.3) · `libm` 0.2 · `png` 0.17 · `serde`/`serde_json` 1 · `base64` 0.22 · `clap` 4 · `rayon` 1 · dev: `criterion`, `cargo-fuzz`. Planned: `capstone` 0.14 (ARM/RISC-V Tier 2). All pinned by the committed `Cargo.lock`; the workspace `rust-version` is CI-checked on its own leg.

### 14.5 Glossary

**Canonical set** — phase-1 discovered functions, `fingerprint_member = true` (§4.4.2). **Sidecar** — the canonical compact JSON serialization of `Features`. **Lane** — one MinHash slot of the sketch (§5.5). **Layer seed** — KDF-derived 256-bit seed per (plate, layer) (§6.1). **Golden** — committed expected output (bytes or hash) for a fixture.

---

## Resolved Questions

All seven questions this design originally left open have been decided by the user; the decisions below are binding and are folded into the body sections cited. Two of them (1 and 2) resolve to *scheduled calibration work with acceptance criteria* — the design is fixed; only named constants get validated on real material before their freeze points.

1. **Sketch tuning → resolved: proceed with 8 lanes / 6-of-8, validated by scheduled corpus calibration in PR 8 before `NORMALIZATION_VERSION` 1 freezes.** The lane construction, count, and threshold in §5.5 are the design; PR 8 carries a calibration study on a real corpus (≥ 100 program pairs: same program across versions, distros, compilers, plus unrelated-pair controls and ByteOnly low-diversity inputs per §5.6). **Acceptance criteria:** same-program pairs with ≤ 5% function-set delta agree on ≥ 6/8 lanes in ≥ 90% of cases; unrelated pairs agree on ≥ 6/8 lanes in ≤ 1% of cases; ByteOnly low-diversity behavior reviewed against the same two numbers. If a criterion fails, lane count/threshold (and, for ByteOnly, count-sensitive lane elements) are adjusted *before* the freeze — after `NORMALIZATION_VERSION` 1 ships, changes cost an identity bump. This is calibration of constants, not open design.
2. **Palette control points → resolved: finalize from printed proofs during PR 9–10, with user sign-off.** The palette *structure* (§7.4.2: families, anchor sets, ramps, tint tables, lane wiring) is fixed; the exact Oklch anchor values are validated in print — all 8 families proofed at the default 2048² size, reviewed by the user, signed off per family — and frozen **before the first golden images are cut** (PR 10), so finalization never churns a `PLATE_VERSION`. Screen-tuned ramps routinely fail on paper; this is the scheduled check, not an undecided palette.
3. **gimli `.eh_frame` → resolved: promoted into v1 canonical discovery.** `.eh_frame` FDE parsing (via `gimli`, now a v1 dependency — §14.4) is phase-1 seed kind 6 from the start (§4.4.2), landing in PR 5 *before* `NORMALIZATION_VERSION` 1 ever freezes — so the promotion costs no identity break, and stripped ELF canonical coverage approaches unstripped (§4.4.4, Key Decision 5).
4. **Mandala arc weighting → resolved: flag-selectable, sqrt default.** `--arc-weighting {sqrt,proportional}`, default `sqrt` (§7.2.1, §8.2). Render-side geometry only — like `--size`, it never reaches analysis and cannot affect fingerprint or sketch, so the §5.6 identity invariant is untouched. Goldens pin the default everywhere plus one 512² proportional mandala golden (§11.3, PR 11).
5. **Raw salvage → resolved: strict default, `--raw-salvage` mode ships.** Unidentifiable containers still exit 3 by default — exeviz remains a portrait tool for programs (§9.1). The opt-in `--raw-salvage` flag renders any file as a bag of bytes: full semantics in §4.10 (Tier 1 + strings, reduced classifier, `format = Raw`, ByteOnly identity, `Warning::RawSalvage`, tapestry-only with mandala = usage error, degraded furniture). Ships as PR 17.
6. **Tapestry furniture default → resolved: the band stays the default** for both plates (§7.4.5 confirmed as written); `--no-furniture` remains the full-bleed escape.
7. **Target triples → resolved: full set in v1.** `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, and `x86_64-unknown-linux-musl` all get golden-pinned CI and the explicit bit-identity promise (§10.9, §11.3, PR 1). One **shared** golden set — the libm + IEEE-exact discipline makes the three triples bit-identical, and CI proves it continuously; a single-runner divergence is a determinism bug to root-cause, with a per-triple golden overlay only as a design-reviewed last resort (§10.9).

---

## PR Plan

Seventeen ordered PRs; each is independently reviewable and mergeable, keeps CI green, and lands with its own tests. Parallel tracks: **PR 9 (render foundation) can proceed alongside PRs 5–8** once PR 3's schema exists (it needs PR 8 only for final seed wiring, stubbed until then); PR 14 (fuzzing) can start incrementally any time after PR 2; PR 17 (raw salvage) is independent of PRs 11–16 and can land any time after PR 10.

1. **Workspace scaffolding + lint walls.**
   *Files:* root `Cargo.toml`, `Cargo.lock` (committed), three crate skeletons, `clippy.toml`/lint config, `.github/workflows/ci.yml`, `rustfmt.toml`.
   *Depends on:* —.
   Three-crate workspace (`resolver = "2"`) with the §2.3 dependency policy encoded; CI running fmt/clippy/test with `--locked` (the determinism promise is scoped to lockfile-pinned builds from day one) across the **three-triple matrix** (§10.9): an x86_64 runner building/testing both the `gnu` and `musl` targets (musl binaries are static and run on the gnu host) and a native aarch64 runner for `aarch64-unknown-linux-gnu`; clippy walls: `disallowed_types` (HashMap in core paths, thread_rng) and `disallowed_methods` (std float transcendentals per §10.11); the isolated `cargo check -p exeviz-render` CI step that is the real B1 type-boundary enforcement (§2.3 — feature unification makes the gate alone insufficient in whole-workspace builds).

2. **Container parsing (ELF/PE).**
   *Files:* `exeviz-core/src/container/*`, `fixtures/` + fixture generator.
   *Depends on:* PR 1.
   `object`-based parsing of sections, segments, imports, exports, relocs, entry; §4.1 clamp/warn policy; fixture generator with the initial well-formed corpus **and the malformed fixtures** (truncated tables, EOF-crossing ranges, overlapping sections) so the degrade paths are tested from the start.

3. **`Features` schema + canonical serialization.**
   *Files:* `exeviz-core/src/features/*` (schema, `finalize()`, codecs, serde), golden-features harness.
   *Depends on:* PR 1.
   **Owns the entire §3 schema in one PR — including `CodeFeatures`, `Function`, `CodeTexture`, `Identity` — before any producer exists** (producers land later and fill it in; this prevents a type-ownership race with the disassembly work). `finalize()` with normative sorts and post-sort index assignment; base64 codecs; no-float and ordering tests; golden-features comparison with `tool_version` normalization and `ANALYSIS_VERSION` assertion (§11.2).

4. **Fused byte pass + minimal CLI.**
   *Files:* `exeviz-core/src/bytepass/*` (incl. committed `LOG2Q` table), `exeviz-cli/src/*`.
   *Depends on:* PR 2, PR 3.
   Single O(n) pass (entropy windows with the size rule + W/4 tail rule, digram, stride trigram, run detection), deterministic rayon chunking with serial-equality test; `exeviz features` subcommand with §8.3 exit codes, clap `try_parse` remap, and the exit-code pinning test **covering the rows reachable with `features` alone: 0, 2, 3, and 5** (row 5 via JSON write failure to an unwritable `--out` path — §8.3 defines row 5 as "cannot write PNG/JSON", so it is reachable before any renderer exists), plus the row-4 unit test on the error-to-exit-code mapping (§11.10) — the render-specific usage/input/output invocations are added when PR 10 wires the `render` subcommand, completing the process-reachable table. **Early dogfooding milestone:** real sidecars from real binaries.

5. **Disassembly + two-phase function discovery.**
   *Files:* `exeviz-core/src/disasm/*`, `discovery/*`.
   *Depends on:* PR 3 (types), PR 2.
   iced-x86 decode loop; §4.4.2 canonical phase 1 — all seed kinds **including PE `.pdata` and gimli-parsed ELF `.eh_frame` FDEs** (Resolved Question 3; the `gimli` dependency lands here), `.init_array`/`.fini_array`, TLS callbacks, PLT/IAT thunk resolution — BTreeSet worklists, first-claim ownership, budgets; phase-2 prologue scan behind `fingerprint_member = false`; range coalescing cap; `CodeTexture` producer.

6. **CFG metrics.**
   *Files:* `exeviz-core/src/cfg/*`.
   *Depends on:* PR 5.
   Basic blocks, edges, CHK dominators, natural loops, `loop_depth_max`, cyclomatic; opclass classification table + per-function mix; length histograms; call-edge aggregation with the 262,144 cap and `EdgeCapReached`.

7. **Semantic classification + strings + packer heuristic.**
   *Files:* `exeviz-core/src/classify/*`, `strings.rs`.
   *Depends on:* PR 4, PR 5.
   §4.6 precedence classifier over 13 classes; gap-free RLE with invariant test; string scanner + deterministic sample; §4.9 packer heuristic; per-section `class_tally`.

8. **Fingerprint + sketch.**
   *Files:* `exeviz-core/src/identity/*`, `exeviz-cli` `fingerprint` subcommand.
   *Depends on:* PR 5, PR 6.
   §5.2 normalization tokenizer; `norm_hash`; fingerprint over the canonical multiset + imports; 8-lane MinHash; ByteOnly fallback + thresholds; property tests: link-order, rebuild, rebase, rename invariance; ByteOnly triggering; flag-independence of identity (± `--no-prologue-scan` ⇒ identical fingerprint + sketch, §11.6). **Closes with the scheduled sketch-calibration study** (Resolved Question 1): ≥ 100 same-program corpus pairs + unrelated controls + ByteOnly low-diversity inputs, against the acceptance criteria (≥ 90% of ≤ 5%-delta pairs agree on ≥ 6/8 lanes; ≤ 1% of unrelated pairs do); lane count/threshold adjusted if criteria fail — **`NORMALIZATION_VERSION` 1 freezes only after this passes.**

9. **Render foundation.**
   *Files:* `exeviz-render/src/{plate.rs, seed.rs, palette/*, font/*, png.rs, canvas.rs}`.
   *Depends on:* PR 3 (hard); PR 8 (seed wiring only — stubbed fingerprint until it lands). *Parallel track with PRs 5–8.*
   `Plate` trait (`id`/`version`/`description`); `derive_key` seeding + ChaCha8 + indexed noise; 8 palette families (byte-class + `SectionKind` anchor sets) + entropy ramps (placeholder anchors, final structure); stroke font as paths (§2.4.3); PNG writer with fixed filter, ordered `tEXt`, no `tIME`, Latin-1 transliteration; libm-only transcendentals verified by the PR 1 lint wall, **plus the palette feature-set CI probe** (`cargo tree -e features -p palette`: `libm` present, `std` absent — §2.3), landing here because this PR introduces the palette dependency.

10. **Tapestry plate + `render`/`plates` CLI + golden/determinism harness.**
    *Files:* `exeviz-render/src/plates/tapestry/*`, `exeviz-cli/src/{render.rs, plates.rs}`, `tests/golden/*`, determinism harness.
    *Depends on:* PR 9, PR 7, **PR 6** (per-function `opclass_mix` feeds cell tinting, §7.3.5), **PR 8** (real fingerprint/sketch drive palette family, grain, glyph set — goldens must be seeded from real identity values, never the PR 9 stub, or they churn when PR 8 lands and trip the §11.9 CI rule).
    Hilbert layout + property tests; streaming cell merge; §7.3.4 Features-only cell entropy; coloring stack; outline extraction with 512 cap + cell-membership rule; constellations; entry marker (with the `format != Raw` gate, §7.3.7); §7.3.9 compositing order. **Wires the `render` and `plates` subcommands** (`--plate/--out/--size/--arc-weighting/--features/--emit-features/--no-furniture`, PNG-write exit-5 paths) and completes the §11.10 process-reachable pinning invocations begun in PR 4. **Carries the shared test infrastructure:** golden-image harness (512² per fixture **and the 2048² default-size golden**, asserted on all three CI triples per §11.3), cross-process determinism harness, and the render-from-sidecar B1 equality test. **Gate: the §7.4.2 print-proof review** (Resolved Question 2) — all 8 palette families proofed in print and user-signed-off during PR 9–10, anchors frozen **before this PR's goldens are cut**.

11. **Mandala plate.**
    *Files:* `exeviz-render/src/plates/mandala/*`, goldens.
    *Depends on:* PR 9, PR 6, PR 8; harness from PR 10.
    `theta(va)` + gutters/shrink rule with **both arc weightings** (`sqrt` default + `proportional`, Resolved Question 4 — §7.2.1); rings 1–5 (per-range function arcs, `CodeTexture` hatching, entropy ring via §4.8 mapping); bundled chords with cap, draw order, and `exeviz:chords_capped`; digram-rose fallback; fingerprint rosette; §7.2.9 edge cases; §7.2.10 compositing order. Goldens pin the default weighting everywhere **plus the one 512² proportional golden** (§11.3).

12. **Poster furniture.**
    *Files:* `exeviz-render/src/furniture.rs`, both plates' integration, goldens.
    *Depends on:* PR 10, PR 11.
    §7.4.5 furniture band (filename transliteration shared with PNG metadata, mini section table, fingerprint line); `--no-furniture`; both `PLATE_VERSION`s bump with regenerated goldens (exercising the §11.9 CI rule).

13. **Stripped-binary improvements.**
    *Files:* `exeviz-core/src/discovery/*` (phase 2), `exeviz-render` thresholds, fixtures.
    *Depends on:* PR 8, PR 11.
    Prologue-scan pattern tuning; digram-rose threshold tuning; reduced-alpha rendering verification; **lands the §11.7 stripped-proximity property test** (≥ 75% shared norm_hashes, ≥ 6/8 lanes) and owns tightening its thresholds. Also: thunk-chain resolution hardening — **explicitly an identity change**, unlike the rest of this PR: thunk resolution is phase-1 canonical machinery (seed kind 4, and the `lib!symbol` tokens of §5.2 resolve "through a thunk"), so this item lands with a `NORMALIZATION_VERSION` + `ANALYSIS_VERSION` bump and regenerated fingerprint, feature, **and image** goldens (§2.5; per §11.9's upstream-bump rule the image goldens necessarily regenerate too — their tEXt chunks embed the bumped versions and every layer reseeds from the moved fingerprints). The blast radius is intentional and must be reviewed as such; if the release timing is wrong, this item splits into its own PR and waits.

14. **Fuzzing.**
    *Files:* `fuzz/*` targets, CI nightly job, corpus.
    *Depends on:* PR 2 (parser target immediately), extends through PR 7 (full-pipeline target).
    cargo-fuzz targets: container parser, decode/descent loop, RLE/classmap invariants, sidecar parse-reserialize. Crashes become malformed fixtures in `fixtures/`; §9.6's "panics are bugs" policy gets its enforcement arm.

15. **Benchmarks.**
    *Files:* `benches/*`, CI bench job (reporting only), `docs/reference-hardware.md`.
    *Depends on:* PR 10, PR 11.
    Criterion benches for byte pass, discovery, CFG, both plates at 512²/2048²/8192². **Advisory by design, matching §12.1: the job posts deltas; no CI gate fails on regression** — a human judges.

16. **`exeviz diff`.**
    *Files:* `exeviz-cli/src/diff.rs`, `exeviz-core/src/identity/diff.rs`.
    *Depends on:* PR 8.
    Implements the `diff` subcommand exactly as specified in §8.2 (binary/sidecar inputs, `normalization_version` compatibility check, output fields, exit-0-on-difference semantics): compares two inputs by `norm_hash` multiset — shared/added/removed functions, import delta, sketch-lane agreement — with text and `--json` output. Groundwork for future diff plates; zero new analysis — everything reuses §5.3's per-function hashes, which is why they live in the schema.

17. **Raw-salvage mode.**
    *Files:* `exeviz-core/src/salvage.rs`, `exeviz-cli` flag wiring, tapestry/furniture salvage paths, fixtures + goldens.
    *Depends on:* PR 10 (tapestry + CLI); independent of PRs 11–16.
    Implements `--raw-salvage` per §4.10 and §8.2 (Resolved Question 5): unconditional bag-of-bytes analysis (byte pass + strings, reduced classifier, `format = Raw`, empty container/code tiers, ByteOnly identity, `Warning::RawSalvage`); tapestry-only plate gating with the mandala/`all` usage error and the flipped default plate; entry-marker suppression; salvage furniture variant (§7.4.5). No schema change — `BinaryFormat::Raw` and `WarningCode::RawSalvage` were part of the PR 3 schema from the start, per the schema-first pattern, so no `FEATURES_FORMAT_VERSION` bump is needed. Tests: a non-container fixture (random bytes + a text file) with feature and image goldens; the `--raw-salvage` × `--features` usage-error pinning row; determinism harness coverage.

