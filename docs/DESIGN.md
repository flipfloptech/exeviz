# exeviz — Design Document

**Status:** accepted for implementation. §§1–6 and §§8–12 are implemented and merged through PR 9, with PR 10 reviewed. §7 and §13 were rewritten after the twelve-plate prototype round, and §7.16 was added afterwards as the one plate specified from measurement rather than from a prototype; the PR plan at the end of this document is the current one.
**Targets:** Linux-first CLI; ELF and PE inputs; x86/x86_64 Tier 2 analysis
**Audience:** experienced developers implementing the tool

---

## 1. Overview, Goals, Non-Goals

### 1.1 What exeviz is

exeviz is a command-line tool that takes a PE or ELF executable, parses and disassembles it, and renders deterministic generative artwork that is a truthful "portrait" of that specific program. It stands in the lineage of Greg Conti's byteplots and digram plots, Aldo Cortesi's Hilbert-curve binvis.io, and Christopher Domas's Cantor.Dust (and the Battelle/cantordust Ghidra plugin) — but where those are interactive reverse-engineering triage instruments, exeviz is an art generator. The output is a static image suitable for printing, and every visual element in it is derived from a measured property of the input binary. Nothing is decorative noise; everything is evidence. One of the twelve plates additionally *sounds*: the score plate engraves a page of music and exports the same music as MIDI and audio (§13).

Two properties are non-negotiable:

1. **Determinism.** Running exeviz twice on the same binary produces bit-identical output (scoped precisely in §10). There is no hidden entropy: no clocks, no PIDs, no thread scheduling artifacts, no hash-map iteration order.
2. **Truthfulness.** The image is a function of the binary's content. Rebuilding the same source produces a near-identical image; a related binary (a patched version, the same program for a different libc) produces a visibly related image; an unrelated binary produces an unrelated image. This is achieved by keying visual identity to a *semantic fingerprint* over normalized instruction sequences (§5), not to raw bytes.

A third property is not a promise about correctness but about what the tool is for, and it was learned the expensive way. The first design shipped one plate — a Hilbert tapestry that coloured a cell per byte class — and it was rejected on sight: *"there is nothing visually appealing about these"*. A second round of Cantor.Dust-idiom alternatives was rejected as derivative. The diagnosis, which is now a design rule (§7.2), is that **mapping data to pixels produces charts**. Every plate that works instead **drives a process whose output is inherently beautiful** — growth, wave physics, crystallisation, weaving, flocking, interference, tiling, fluid displacement — and hands that process the binary as its seed and its parameters. Truthfulness is unchanged by this: every parameter of every process is a `Features` field, and no plate invents evidence. What changes is where the beauty comes from.

### 1.2 Feature tiers

Analysis is organized in two tiers. Tier 1 works on any file; Tier 2 requires a parseable container and a supported ISA.

**Tier 1 — byte-level (ISA-independent):**

- Byteplot with byte-class coloring, laid out on a Hilbert curve.
- Digram density field: each byte pair `(b[i], b[i+1])` accumulates into a 256×256 counter grid. x86 code produces characteristic vertical/horizontal ridges, ASCII text produces block structure, packed/encrypted data fills the field uniformly. It is exact — every pair in the file, no sampling — and **no v1 plate draws it**: the plate that would have, and which §1.3 used to list as a future candidate, is recorded as measured-out in the trigram bullet below and in §11.8.1 rule 1.
- Trigram point cloud: `(b[i], b[i+1], b[i+2])` points in 256³, stride-sampled. **Its only consumer is the ByteOnly identity lanes (§5.6), and this line no longer promises a second one.** It used to say that a future plate would "project it through a fixed rotation"; that plan was measured before it was built and does not survive, twice over. *The cloud is a stack of axis-aligned planes:* per-axis marginal entropy is 5.3–7.1 bits of 8, the busiest single byte value per axis holds 26–44% of all points and the busiest **eight** hold **73.0% / 76.2% / 58.5%** on `ls` / `kernel32` / `bat` (`0x00 0xff 0x48 0x0f 0x89 0x20 0x02 0x8b` on `ls` — padding, the REX prefix, the two-byte escape, the `mov` opcode). A populated plane has straight boundaries and a hard density step under any linear projection, and three families of them at right angles is an orthogonal scaffold, so every rotation renders a wireframe box whose shape belongs to byte-value space rather than to the program. It is not a treatment problem: an emission/absorption volume integral moves the frame-ink lift from 2.00 to 1.96, a density falloff `ρ^0.35` to 1.71, and masking the faces *and* the diagonal *and* the eight busiest planes per axis leaves 26.5% / 23.6% / 40.8% of the points still reading 1.17–1.24. *And the sample is coarse:* a quarter of a million points is a median of one per occupied 256³ voxel and supports a **16³** volume. Third-order structure in it is nonetheless real — a surrogate preserving `p(b0,b1)` and `p(b2|b1)` renders 1.57–1.93× further from the true cloud than a surrogate-vs-surrogate null — so the honest statement is *the third byte carries measurable structure that no projection of it renders legibly*, and the field stays in the sidecar for identity and for a future viewer on that basis rather than on a promise of a plate.
- Sliding-window Shannon entropy curve.
- Sliding-window **byte-value curve**: per-window mean byte value and mean absolute deviation, on a window an order of magnitude finer than the entropy curve for every input below 4 GiB (§3.4.1); above that both curves are at their own limits and the value curve becomes the coarser of the two. This is the finest measured signal in the sidecar and it exists for one reason: the tapestry's finest visible frequency band was otherwise carrying decoration rather than data (§7.3.5).

**Tier 2 — structural/semantic (x86/x86_64 in v1):**

- Sections and segments with permissions.
- Function boundaries from symbols plus recursive descent from the entry point (§4.4).
- Per-function CFG statistics: basic blocks, edges, branch density, natural-loop nesting depth, cyclomatic complexity.
- Opcode class mixture over 16 classes (arithmetic, logic, memory, branch, SIMD, crypto, privileged, nop, …; full table in §14.2).
- Instruction-length distribution (1–15 bytes on x86).
- Call graph and cross-references; imports grouped by library; exports.
- String pools; relocation density; per-256-byte-span code texture statistics.

For ISAs outside x86/x86_64, exeviz degrades to Tier 1 *as a first-class mode*, not an error: the plates render their byte-level layers, code-dependent layers are omitted or replaced by documented fallbacks in the six byte-tier plates, while the six code-tier plates decline rather than draw an empty frame (§7.1, §9.2), and identity falls back to the byte-only fingerprint (§5.6). Capstone-based Tier 2 support for ARM/RISC-V is planned but out of scope for v1.

### 1.3 Plates

Renderers are pluggable behind a `Plate` trait (§7.1). v1 ships **thirteen** plates, each a different process driven by the same `Features` value:

| id | § | What it is |
|---|---|---|
| `tapestry` | §7.3 | The honest technical view: the file folded onto a Hilbert curve, byte class choosing a ramp and measured signal choosing the position on it |
| `specimen` | §7.5 | The call graph grown as an organism, in the manner of a Haeckel plate |
| `interference` | §7.6 | Functions as a coherent wave source; the summed field rendered as caustics |
| `sediment` | §7.7 | Crystallisation in a botryoidal cavity, seen in thin section under crossed polars |
| `orrery` | §7.8 | An engraved planisphere; constellations are call-graph communities |
| `loom` | §7.9 | A real weaving draft — warp from the byte landscape, weft from the call graph |
| `cartography` | §7.10 | Entropy as elevation, surveyed as an engraved county map |
| `manuscript` | §7.11 | An illuminated codex whose scripture is the binary's own string table |
| `marbling` | §7.12 | Suminagashi and ebru: a virtual size bath, combed by the call sequence |
| `score` | §7.13 | Engraved orchestral music — and the same model plays (§13) |
| `girih` | §7.14 | Quasiperiodic Islamic strapwork built by a de Bruijn multigrid |
| `murmuration` | §7.15 | A starling flock whose coupling is the call graph, frozen mid-flight |
| `astrograph` | §7.16 | The orrery's sky photographed instead of engraved: the same projection, in light, on a black ground |

The circular **mandala** of the original design is dropped. It was the second half of a two-plate v1 whose first half was rejected, and it fails the §7.2 rule by construction: rings, chords and hatching are a data-to-pixel mapping with a circular frame around it. Nothing in it is unrecoverable — the VA→angle mapping, the bundled-chord geometry and the digram rose are all in this document's history — but nothing in it is missed either.

Twelve of the thirteen came out of the prototype round and were rendered before they were specified. The thirteenth did not: `astrograph` is the orrery's own projection in a different medium, designed against the shipped plate rather than against a prototype of its own, and §7.16 is written to keep that visible — including the condition under which it should be withdrawn rather than shipped.

Named future candidates (not designed here): instruction-turtle, strata, CodeCity. The **digram nebula leaves this list without becoming a plate**: it was designed as §7.16 and measured out of existence in the same round (§1.2, §3.4, §11.8.1 rule 1 rows 12–15). `archive/proto-nebula` renders and is worth looking at; it is a chart of byte pairs with a glow on it, and the reasons that is not fixable are recorded in §1.2 so that nobody proposes it a third time.

### 1.4 Goals

- G1: Deterministic, reproducible renders (§10 defines the exact promise).
- G2: Identity keyed to program semantics, robust to rebuilds and link order (§5).
- G3: Truthful visual encodings — every mark traceable to a `Features` field.
- G4: ELF and PE on Linux in v1; x86 and x86_64 Tier 2; graceful Tier 1 degradation elsewhere.
- G5: Analysis/render separation strict enough that renders can be reproduced from a JSON sidecar alone (§2.2).
- G6: Handle hostile/malformed inputs without crashing; degrade with structured warnings (§9).
- G7: **Process, not projection.** Every plate is a simulated or constructed process whose output is beautiful on its own terms; the binary supplies the seed, the parameters and the material, never the pixels (§7.2).
- G8: **One musical model, two projections.** The engraved page, the MIDI file and the rendered audio of the score plate are projections of one `Score` value; neither projection may make a musical decision, and the correspondence is checkable after the fact (§13).

### 1.5 Non-goals (v1)

- **No interactive viewer.** Static renders only. `Features` is serializable precisely so that a viewer can be built later without touching analysis (Key Decision 16).
- **No editing.** The score plate writes a page, a MIDI file and a WAV; it is not a notation editor, a DAW or a sequencer. The MIDI file is the hand-off point for anyone who wants to go further (§13.9).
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
├── exeviz-render/        # Features + fingerprint → image, Score, MIDI, audio
├── exeviz-cli/           # clap front-end; subcommands; exit codes
├── third_party/
│   └── rustysynth/       # vendored, libm-patched; workspace `exclude` (§2.4.5)
├── fixtures/             # committed corpus + its generator
├── scripts/              # lint wall, feature-set probes, soundfont fetch
└── docs/
```

- **`exeviz-core`** owns container parsing (`object`), disassembly (`iced-x86`), the analysis pipeline (§4), the `Features` schema (§3), and the fingerprint/sketch (§5). Its output is a fully quantized, float-free, canonically ordered `Features` value plus its canonical JSON form.
- **`exeviz-render`** owns the `Plate` trait, seeding (§6), the shared plate foundation and the thirteen plates (§7), PNG encoding, and — because a `Score` is a projection of `Features` and not an analysis of a binary — the musical model, the engraver, the MIDI exporter and the two synthesisers (§13). It consumes `Features` and nothing else.
- **`exeviz-cli`** owns argument parsing, subcommand wiring, exit codes (§8), soundfont path resolution and hash checking, and stderr reporting. It contains no analysis, rendering or musical logic.

The score work lives in `exeviz-render` rather than in a fourth crate deliberately. It is bound by exactly the invariants the render crate already carries — B1 (consume `Features`, never the file), no ambient entropy, no host-libc transcendentals — and splitting it out would mean either duplicating those walls or weakening them. `exeviz-render` grows two feature gates instead: `sampled` (SoundFont rendering, pulling in the vendored synthesiser and `sha2`) and the existing types-only check that proves the crate never reaches for an analysis item.

`Cargo.lock` is committed at the workspace root, and CI builds and tests with `--locked`. The determinism promise in §10 applies to lockfile-pinned builds; a dependency upgrade is a version event like any other (§10.8).

### 2.2 Boundary invariants

Two invariants define the architecture. Both are test-enforced (§11.5, §11.8).

- **B1 — Renderers consume only `Features`, never the input file.** No code in `exeviz-render` opens, maps, or receives the input binary or any raw byte slice of it. Every pixel is computable from the `Features` value alone. Consequence: `exeviz render --features foo.json` with no binary present must produce output byte-identical to rendering from the binary directly. This invariant holds *everywhere* — in particular, the tapestry's per-cell entropy is computed as an exact integer coverage-weighted mean over the `EntropyCurve` windows already in `Features` (§7.3.4), not from raw file bytes.
- **B2 — `Features` contains no floating-point values.** Every measured quantity is quantized to an integer at analysis time (e.g., entropy in units of 1/512 bit as `u16`). `exeviz-core` performs no floating-point arithmetic on any path that produces `Features` content — even Shannon entropy is computed with a committed fixed-point log₂ table (§4.3). Consequence: the JSON sidecar is byte-stable across platforms, and all floating-point (and libm-variance) concerns are confined to the render stage, where they are addressed separately (§10.11).

### 2.3 Dependency policy

| Crate | May depend on | Must NOT depend on |
|---|---|---|
| `exeviz-core` | `object = { version = "0.39", default-features = false, features = ["read_core", "elf", "pe", "std"] }`, `iced-x86` 1.21, `gimli` 0.31 (`.eh_frame` FDE seeds, §4.4.2), `blake3` 1.8, `serde`/`serde_json`, `base64`, `rayon` | `tiny-skia`, `palette`, `png`, `rand_chacha`, `libm`, anything graphical; no float math in Features-producing paths (B2) |
| `exeviz-render` | `exeviz-core` (types only), `tiny-skia = { version = "0.12", default-features = false, features = ["no-std-float", "simd"] }`, `palette = { version = "0.7", default-features = false, features = ["libm"] }`, `libm` 0.2, `png` 0.17, `blake3` 1.8, `rand_chacha` 0.10, `serde`/`serde_json` (the `Score` model is serializable, §13.2), and behind the `sampled` feature `rustysynth = { path = "third_party/rustysynth" }` + `sha2` 0.10 | `object`, `iced-x86`, `std::fs` reads of the input binary (B1); std transcendental float methods (§10.11); `palette` or `tiny-skia` with their `std` feature (see below); any HTTP/TLS client (§13.7 — the tool never fetches anything) |
| `exeviz-cli` | `exeviz-core`, `exeviz-render`, `clap` 4, `sha2` 0.10 (soundfont pinning) | direct dependencies on `object`, `iced-x86`, `tiny-skia`, `png` — all access goes through the two library crates |

The dependency direction is `cli → render → core` and `cli → core`. `exeviz-render` depends on `exeviz-core` only for the `Features` type definitions; it must not call any analysis function. Structurally, `exeviz-core` exposes a `types-only` feature that `exeviz-render` depends on, which compiles the schema module without `object`/`iced-x86` — but the gate alone proves nothing in a whole-workspace build, because Cargo unifies features across the build graph (when `exeviz-cli` is built, core resolves with the union of requested features and analysis items exist). The **actual enforcement** is a dedicated CI step: `cargo check -p exeviz-render` (workspace `resolver = "2"`), which resolves `exeviz-core` with only `types-only` and fails to compile if render code references any analysis item. This step lands in PR 1's CI and runs on every change.

`object` is taken with default features off because v1 reads ELF and PE only: the default `read` set adds Mach-O/XCOFF/archive readers nothing calls, and the default `compression` feature adds `flate2` and `ruzstd` for decompression exeviz never performs (`.eh_frame` is an allocated section, and debug sections are only ever byte-classified) — `ruzstd` also declares a higher MSRV than the workspace, so the trim keeps the workspace's `rust-version` honest rather than aspirational. CI checks that MSRV on its own leg.

Two `palette` details are load-bearing for determinism mechanism #11 (§10.11). First, the exact dependency form above is normative: palette's libm implementations are gated `#[cfg(all(not(feature = "std"), feature = "libm"))]`, so the `libm` feature is **inert unless default features (`std`) are disabled** — `default-features = false` is not optional. Second, no palette feature that re-enables `std` may ever be added (e.g., `serializing` requires `std`); a CI step asserts the resolved feature set — `cargo tree -e features -i palette` must show `palette feature "libm"` and no other palette feature — so dependency drift cannot silently reconnect color math to host libm. The **inverted** form is required: `-p palette` prints palette's *dependencies* (where `libm` does appear) but never palette's own enabled features, so "must not show `std`" is unverifiable with it.

`tiny-skia`'s feature form is normative for exactly the same reason, and is not a detail of packaging. Its `std` feature selects nothing but the float backend — the `NoStdFloat` trait it displaces covers `sin`, `cos`, `acos` and `powf` alongside `sqrt`/`floor`/`round` — and those transcendentals sit on ordinary drawing paths: `Transform::from_rotate` (sin/cos), reached by every rotated label, and cubic stroking (`solve_cubic_poly`: acos/cos; `scalar_cube_root`: powf), reached by any stroked path carrying a cubic — the specimen's stems, the manuscript's vine, every slur on the score page — though not §7.4.1's glyphs, whose stroke data is polylines and arcs (§2.4.3) whose joins and caps route through the transcendental-free quad path. Built with `std` they run on the host libc, which puts glibc on the two `-gnu` runners and musl on the `-musl` runner inside the same drawing code — a direct contradiction of the one-shared-golden-set promise (§10.9). Built `default-features = false, features = ["no-std-float", "simd"]` they run on the same pure-Rust `libm` palette uses, at no cost in packages. `png-format` stays off as well (§2.4). A second CI step asserts it: `cargo tree -e features -i tiny-skia-path` must show `libm` and must not show a `std` feature on either `tiny-skia` or `tiny-skia-path`. (tiny-skia's sRGB `powf` in its highp pipeline is its own vendored `f32x8` polynomial, not libc, and needs no mitigation.)

`simd` is normative in the same sentence, and it carries one constraint that `libm` cannot lift. The feature swaps in architecture-specific intrinsics, of which `f32x4::recip_fast`/`f32x8::recip_fast` are *deliberately* approximate: `_mm_rcp_ps` (~12-bit) on x86_64, `vrecpeq_f32` plus one Newton–Raphson step on aarch64 NEON, an exact `1.0 / x` in the scalar fallback. The three do not agree bit-for-bit, and `recip_fast` has exactly two call sites in tiny-skia, both in the highp pipeline: the `color_burn` and `color_dodge` blend modes. Measured on one scene (fills, cubics, dashed strokes, linear and radial gradients, a pattern, a clip mask) rendered by identical source under `simd` and scalar builds: the `SourceOver` raster is byte-identical, the `ColorDodge` raster is not. Therefore: **`BlendMode::ColorDodge` and `BlendMode::ColorBurn` are off-limits to plates** — using either forfeits the §10.9 bit-identity promise between the aarch64 and x86_64 runners, and a golden mismatch would send someone hunting a transcendental that is not there. Every other blend mode, and everything the plates do today (fills, strokes, cubics, gradients, patterns, masks, all `SourceOver`), is bit-identical across the backends, so `simd` stays on. If a plate ever genuinely needs dodge or burn, the price is dropping `simd` workspace-wide and re-cutting goldens — never a per-triple golden overlay (§10.9). The ban is enforced mechanically by `scripts/lint-wall.sh`, as a source scan rather than a clippy entry: clippy's `disallowed_types`/`disallowed_methods` reject enum variants outright ("expected a type, found a variant").

### 2.4 Documented deviations

Five places where the implementation knowingly departs from a rule stated elsewhere in this document
or from the obvious dependency choice. Each is recorded here — rather than in a commit message or a
comment — so that a future reader meets the deviation where the rule lives. §2.4.1 and §2.4.2 are
analysis-side and landed with PRs 3–7; §2.4.3 and §2.4.4 are render-side and landed with PR 9;
§2.4.5 is the vendored synthesiser and lands with the sampled audio backend (§13.6).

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
2. Swapping in the original data later **moves every pixel of every label**, which is now a
   `FOUNDATION_VERSION` event regenerating all 143 pixel goldens (§2.5, §11.9) —
   the font is shared foundation, and eleven of the thirteen plates set type. It is therefore a
   *pre-golden* decision with the same shape as the palette freeze (§7.4.2, Resolved Question 2):
   cheap before the first goldens are cut, expensive afterwards, and the cost has grown by an order
   of magnitude since the sentence was first written. Reviewed on the merits during PR 9 — specimen
   rendered and read — and **kept**.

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

**2.4.5 A third-party crate is vendored and patched, and is excluded from the workspace** (§13.6).
`third_party/rustysynth` is upstream `rustysynth` 1.3.6 (MIT, zero dependencies, 5,827 lines) with
twelve call sites redirected from host-libc `powf`/`sinf`/`cosf`/`log10f`/`exp` to the pure-Rust
`libm` crate. Two departures from otherwise-standing rules, both deliberate:

1. **A vendored dependency at all**, where §2.3's table otherwise names crates.io versions. The
   patch is the point: §10 mechanism 11 bans host-libc transcendentals on any output path, and the
   audio path is an output path. Measured, the patch moves 0.80% of samples by at most 1 LSB of
   32768 (−90.3 dBFS peak, −111.3 dBFS RMS) — inaudible, and a different hash, which is exactly the
   difference between "bit-identical per target triple" and "bit-identical per libc".
2. **`third_party/rustysynth` is a workspace `exclude`, not a member**, so it does not inherit the
   workspace lint wall — which denies `unsafe_code`, and the upstream crate has three audited
   `unsafe` blocks (a slice cast for sample data, a four-character-code read, a denormal check in the
   reverb), all in parsing rather than synthesis. Rewriting them would make the fork something other
   than "upstream plus the float patch", and that property — a diff a reviewer can read in one
   sitting — is the only thing that makes vendoring defensible. `third_party/rustysynth/PATCHES.md`
   carries the complete diff and the audit notes.

### 2.5 Versioning constants

Six version constants govern compatibility and golden tests (see §10.8, §11.9):

| Constant | Lives in | Bumped when |
|---|---|---|
| `FEATURES_FORMAT_VERSION` | `exeviz-core` | JSON schema shape changes |
| `ANALYSIS_VERSION` | `exeviz-core` | any analysis output changes for the same input (classifier tweaks, budget changes, window rules…) |
| `NORMALIZATION_VERSION` | `exeviz-core` | fingerprint token rules **or canonical discovery behavior** change (§5.5) |
| `FOUNDATION_VERSION` | `exeviz-render` | any **shared** render-side change that can move a pixel in more than one plate: the stroke font, the palette/gamut machinery, the PNG encoder settings, the seeding helpers, the address map, the furniture band, canvas setup (§7.2.6) |
| `PLATE_VERSION` (per plate, thirteen of them) | `exeviz-render` | that plate's own output changes for the same `Features` |
| `SCORE_VERSION` | `exeviz-render` | the musical model changes for the same `Features` — new dimensions, new treatments, changed note generation (§13.3) |

`FOUNDATION_VERSION` exists because thirteen plates make the alternative untenable. Before it, a
one-glyph change to the stroke font would have required thirteen `PLATE_VERSION` bumps in one commit,
each of them a lie about what changed. With it, a shared change bumps one number, licenses the
regeneration of *every* pixel golden (§11.9) and touches no plate's own version; a plate change
bumps that plate and regenerates only its goldens. Both numbers are stamped into every PNG (§7.4.4),
so an artifact records which foundation drew it.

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
                               // volume, which is what the specimen's symbiont sizing, the
                               // orrery's figure naming and the manuscript's medallion radii
                               // all want). Contrast Function.callers_in, distinct edges.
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

The truncation is middle truncation with a digest, the label shape the plates use plus eight bytes:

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
    pub value_curve: ValueCurve,   // FEATURES_FORMAT_VERSION 2 (§3.4.1)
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

#### 3.4.1 Byte-value curve (`FEATURES_FORMAT_VERSION` 2)

The same shape as the entropy curve, an order of magnitude finer, carrying what the entropy curve
cannot: *where in byte-value space* a window sits, and how tightly.

```rust
pub struct ValueCurve {
    pub window: u32,           // W_v; size rule below
    pub values_b64: String,    // base64(count × 2 bytes: u8 mean, u8 mad2), file-offset order
}
```

**Window size rule:** `W_v = max(16, next_pow2(ceil(file_size / 65_536)))` — targeting ≈65,536
windows, minimum 16 bytes, **no upper clamp**. Window `i` covers `[i·W_v, (i+1)·W_v)`; the tail rule
and the tiny-file rule are §3.4's, applied with `W_v` (a final window holding fewer than `W_v/4`
bytes merges into its predecessor; a file smaller than 16 bytes is one window).

The absent upper clamp is the one place this rule departs from the prototype that measured it, and
it is deliberate: with `W_v` capped at 4,096 the window *count* grows without bound above a 256 MiB
input (a 1 GiB file would carry 262,144 windows), and the field's whole justification is that it is
bounded. Uncapped, the count is `≤ 65,536` for every input that exists, so the field is
**≤ 131,072 bytes raw and ≤ 174,764 bytes base64 — under 175 KB, always** (verified by evaluating
the rule at every size from 1 byte to 1 TiB), at the cost of a coarser window on inputs above a
quarter of a gigabyte, where the plates that read it are drawing many kilobytes per pixel anyway.

One consequence of the uncapped rule is worth stating where it can be missed: `W_v` overtakes `W_e`
at exactly 4 GiB, since `W_e` is clamped at 65,536 and `W_v` is not. Below 4 GiB the value curve is
the finer of the two curves, by roughly an order of magnitude; at 4 GiB they are equal; above it the
value curve is the *coarser*. Nothing breaks — §4.2's rollup is phrased in terms of "the finer of
the two" precisely so the ordering may swap — but prose elsewhere that calls the value curve "the
finest measured signal" is scoped to inputs below 4 GiB.

**Per-window values, exact integers (invariant B2):**

```
mean = (Σ_b b + n/2) / n                                 // u64, round-half-up, 0..=255
mad2 = min(255, (2·Σ_b |b − mean| + n/2) / n)            // u64, round-half-up, saturating
```

`mad2` is twice the mean absolute deviation, and it fits a `u8` for every window that can exist:
the mean absolute deviation about the mean of a byte window cannot exceed 127.5, so twice it cannot
exceed 255. **The `min(255, …)` is a bound proof made executable, not a reachable case.** The
extremal window is `n = 2` with bytes `{0, 255}`, and it lands exactly on the boundary rather than
over it: the integer mean is `(255 + 1)/2 = 128`, `Σ|b − mean| = 128 + 127 = 255`, and
`mad2 = (2·255 + 1)/2 = 255` in integer arithmetic. Brute force over every two-value multiset for
`n ∈ [2, 8]` plus 200,000 random multisets finds the same maximum and never makes the clamp bind.
The clamp stays — defensive clamping of a `u8` field costs nothing and an implementation that
computed the deviation against the *exact* rational mean could round differently — but nobody should
design around a wrap hazard that does not exist, and no test should assert 256. The mean the deviation is measured against is the **rounded integer
mean**, not the exact rational one, so the pair is computable from a byte histogram alone with no
second pass and no floats (§4.2).

**Cost, measured on real sidecars** (prototype instrumentation, PR 12 re-measures): `ls` 195 KB →
`W_v` 16, 12,207 windows, 32.6 KB base64, **+2.3%** on a 1.42 MB sidecar; `kernel32.dll` 450 KB →
75.0 KB, **+2.4%**; `bat` 6.07 MB → `W_v` 128, 47,443 windows, 126.5 KB, **+2.8%**; `libLLVM.so`
144 MB → ~94 KB, **+0.5%**. The measured benefit, on the plate that asked for it: median 16 px block
σ on the tapestry rises 10.29 → 13.44 (+31%) for `ls` and 19.09 → 21.63 (+13%) for `kernel32`, and
the gain is largest exactly where the plates are weakest — small binaries, where cells are several
pixels across.

Two alternatives were measured and rejected. A **per-cell byte summary** would need up to 4,194,304
entries (4 MB raw, 5.6 MB base64) and would leak a rendering resolution into the schema. A
**per-window 16-bucket histogram** costs 8× for a signal every consumer immediately reduces to one
or two scalars; the digram field already answers "which byte values does this file favour" globally,
and what the plates need is *where*.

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

**The stride is the field's sharpest limitation and it is anisotropic, which is not obvious from the rule.** Point `i` is `(b[i·s], b[i·s+1], b[i·s+2])`, so the three axes sample file offsets congruent to 0, 1 and 2 modulo the stride: above 256 KiB the cube stops being symmetric in a way that belongs to the sampling grid rather than to the input. Measured on `kernel32.dll` at stride 2, the sampled axis means are (77.36, 69.51, 77.36) where the whole trigram set gives (73.43, 73.43, 73.43) — a parity artefact — and on a 6 MB Rust binary at stride 24, where each axis is locked to a fixed phase of an 8-byte-aligned word, they are (102.04, 96.11, 87.21) against (88.87, 88.87, 88.87). In Jensen–Shannon distance over a 32³ histogram the shipped sample sits **3.00×** and **1.59×** further from the whole set than a uniform random subsample of the same size does. This is a property of the schema and no plate reads the field, so nothing in §7 has to claim around it today. It is recorded here because the anisotropy is invisible in §3.4's rule as written — nothing in `max(1, ceil((file_size − 2) / 262_144))` says the axes stop being comparable — and because the next person to propose a plate over this field will not measure it before proposing (§1.2).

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

`Function.ranges` exists because plates need byte extents, not just entry points: the tapestry attributes cells to functions and draws their boundaries as seams (§7.3.5), cartography places a settlement on the ground its bytes occupy, murmuration takes a bird's mass from `claimed_len`, and interference's emitters inherit the properties of the function owning the address they sample. Functions are frequently non-contiguous (cold sections, `-ffunction-sections` + identical-code-folding leftovers, jump-table islands), so a single `(start, end)` would be a lie.

**`CodeTexture`** is the per-span instruction-density and instruction-length signal, and it has four consumers: the score's bar boundaries fall at equal span instruction counts (§7.13), the tapestry reads density and length variance as tone (§7.3.5), the orrery draws instruction packing as a faint cloud over claimed code (§7.8), and marbling takes its nonpareil amplitude from it (§7.12). For every 256-byte span of every executable section, it records enough to reconstruct the mean and variance of instruction lengths in that span:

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
    EdgeCapReached,            // analysis-side call-edge cap (§4.5.3); distinct from every
                               // render-side cap (§12.3), which are reported per plate via
                               // PNG tEXt keys, never as Warnings — render code cannot emit
                               // a Warning (warnings live in Features; B1)
    FunctionRangeCapReached, SectionCountCapReached,
    ImportCountCapReached, ExportCountCapReached,   // §3.3's list caps; the tail is dropped
    ThunkCountCapReached, WarningCountCapReached,   // in canonical order
    FingerprintByteOnly,
    RawSalvage,                // container identification skipped: --raw-salvage mode (§4.10)
}
```

Warnings are data, not control flow: they are serialized in `Features`, echoed to stderr by the CLI, and never change the exit code (§9).

### 3.8 Field-packing summary

Packed base64 codecs (RFC 4648 standard alphabet, with padding, LE integers) are used for: `DigramField.counts_b64`, `ValueCurve.values_b64`, `TrigramCloud.points_b64`, `ClassMap.runs_b64`, `RelocDensity.counts_b64`, `Function.opclass_mix_b64`, and the three `TextureRun` arrays. Everything else is plain JSON integers/strings. Rationale: packing bounds every input-size-scaling field, keeping the byte-tier portion of the sidecar under ~1.5 MiB regardless of input; worst-case sidecar size is then dominated by the (capped) function and call-edge lists — honest numbers in §12.4.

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
4. Verifies invariants and panics on violation — such a panic is a bug, exit code 4 (§9.6). Structural: class map covers the file and its runs are maximal, ranges sorted/coalesced, no index out of bounds, no cap exceeded, hashes canonical lower-case hex, packed fields the length the schema fixes. Derived geometry, checked rather than trusted because a producer that gets it wrong draws wrong pixels rather than failing: the entropy curve's `window` and window count follow §3.4's rule for `input.file_size`; the value curve's `window` and window count follow §3.4.1's rule for the same size, its packed length is exactly twice its window count, and `mad2` is bounded by 255 — which the codec enforces **structurally**, since it decodes a `u8`, so `finalize()` states no runtime check for it: §3.4.1's clamp is a bound proof rather than a reachable case (brute-forced there and in `ValueCurve::window_values`'s tests, maximum exactly 255), and a comparison that can never fail is not an invariant; every `Section.entropy_q` equals the coverage-weighted window mean over that section's file range (§3.3), and its file range lies inside the file (§4.1's clamp); every `TextureRun` covers an executable section, starts at that section's VA, and carries `ceil(min(vsize, file_size) / 256)` spans (§3.5); every segment's file range lies inside the file, like a section's; and every `Function.cyclomatic` equals §4.5.1's `max(1, cfg_edges − basic_blocks + 2)`.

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

Nothing after header identification is fatal. Hostile inputs are a fuzzing target (PR 28), not an error path.

**Container-parse budgets.** Container tables amplify: a few hundred kilobytes of header can name millions of entries, and thousands of entries can share one string, so the clamps above are paired with caps on *work and memory*, all reported as `BudgetExhausted` (§9.5) and all consumed in table order so the surviving prefix is deterministic. Imports and exports cap at **262,144 entries examined** — examined, not retained, because an entry whose name fails to read still costs a lookup and an output-only cap leaves the walk quadratic (a PE with 7,500 descriptors sharing one 75,000-entry thunk list is 733 KiB of file and was 17.6 s of parse before the cap counted work). Relocations cap at **4,194,304**, in both directions — entries retained *and* table entries or `SHT_RELR` bitmap words examined, because one bitmap word describes up to 63 relocations or none, and charging only what is emitted made 4,096 section headers sharing one blob of empty bitmaps an 8.4 s parse of a 1.01 MiB file (the cap is ~2× the largest real count in 19,449 containers; charging per bitmap *bit* instead was measured and rejected — `libwireshark.so` walks 4,764,879 bit positions to emit 1,934,855 real relocations). Any single name truncates at **4,096 bytes** and the *total* of all names retained caps at **16 MiB** (~3× the largest real total, `libclang-cpp.so`'s 5.1 MiB of export names) — the per-name limit alone bounds nothing, since 262,144 × 4,096 is a gigabyte. Library names are interned once per library rather than cloned per import, and truncate at **256 bytes** rather than 4,096 — a library name is a file name (63 bytes is the longest real one), and §3.3's `Import.library` is an owned `String`, so whatever the parser hands over is materialized once per import downstream: 4,096 bytes would be 1 GiB at the import cap and 256 is 67 MiB. Names are read one way only — bounded to the per-name cap, from the string table's bytes — because every library call that resolves a name scans to the next NUL with no bound but the file, and each is made once per table entry: that shape was found six times over (`.dynsym`, `DT_NEEDED`, PE import and export names, section names in both backends, and the symbol-version table, whose `Verneed`/`Vernaux` chains also have no record cap: **72 KiB of input, 18 s of parse, no warning**). `clippy.toml` and `scripts/lint-wall.sh` both refuse the alternatives. Tables the parser cannot bound are not handed to a library that materializes them: PE exports are walked from the borrowed address table rather than through `object`'s `exports()`, whose `Vec<Export>` cost 1,721 MiB on a 100 MiB input (203 MiB after), and export names are read within a bounded window rather than scanned to the next NUL, which was quadratic in file size. With every ELF cap saturated simultaneously, measured peak RSS is 131 MiB, inside §12.1's budget.

### 4.2 Fused byte pass

One O(n) pass over the mapped file computes, simultaneously: entropy windows, the byte-value curve, the digram field, the stride-sampled trigram cloud, and zero/pad run detection. This single pass is the performance floor (§12.2) — the file is read exactly once for all Tier 1 features.

The value curve costs no extra traversal and no extra memory, because both curves are read out of **one 256-bin histogram**. `W_e` (§3.4) and `W_v` (§3.4.1) are both powers of two and both aligned to offset 0, so one always divides the other: the histogram is maintained at the finer of the two window sizes, emitted and reset at each of that window's boundaries, and accumulated into a running histogram for the coarser window, which is emitted and reset at *its* boundaries. Entropy needs the counts (§4.3); the value curve needs `Σ_v v·c_v` and, after the integer mean is known, `Σ_v c_v·|v − mean|` — both single sweeps over 256 bins. The two curves' tail-merge rules are applied independently, which is the only place the nesting is not exact and where the merge simply keeps accumulating.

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

Phase-2 functions are rendered at **reduced alpha** (45%) wherever a plate draws functions individually — cartography's settlements are the surviving example (§7.10) — so uncertainty is visible in the artwork itself. `--no-prologue-scan` disables phase 2 entirely; because the fingerprint is computed over canonical phase-1 discovery regardless, this flag changes pictures (less coverage) but never identity.

#### 4.4.4 Stripped binaries

Stripped inputs get: entry descent, thunk seeds, `.pdata` (PE), **`.eh_frame` FDEs (ELF)**, init/fini arrays, TLS callbacks, plus phase-2 prologue scanning. `.eh_frame` seeding is part of canonical phase 1 **from the start** — promoted before `NORMALIZATION_VERSION` 1 ever freezes, so it costs no identity break and stripped ELF canonical coverage approaches unstripped coverage (Resolved Question 3). This substantially de-risks the sparse-code-tier scenario for stripped ELF — which now decides whether six of the twelve plates render at all (§7.1) — and PE stripped binaries retain `.pdata` as their equivalent.

#### 4.4.5 Range coalescing cap

After descent, each function's claimed byte intervals are sorted by start VA and adjacent/overlapping intervals coalesced. If more than 64 ranges remain, the two consecutive ranges with the smallest gap are merged (ties: lower VA) repeatedly until 64 remain; merged ranges span their gaps, `claimed_len` keeps the exact claimed byte count, and `FunctionRangeCapReached` is emitted once per file. This keeps `Features` bounded against pathological/hostile layouts.

### 4.5 CFG metrics

#### 4.5.1 Blocks and edges

Within each function's claimed ranges: leaders = function entry, branch targets, instructions following branches/calls-noreturn/rets. Basic blocks and intra-function edges are counted; `cyclomatic = max(1, cfg_edges − basic_blocks + 2)` (single connected component per function by construction).

Three properties of that sentence are worth stating outright, because seven plates read these numbers — specimen's lateral bow, murmuration's agility, loom's weft motif span, cartography's settlement rank, marbling's tine sharpness, manuscript's initials, the score's ornaments — and PR 6 measured all three against `objdump` on real material.

**`cfg_edges` counts distinct `(block, successor)` pairs** — the CFG is a simple digraph, not a multigraph. The distinction only shows up at a jump table whose cases share a body: a 256-entry table with four destinations is four edges. As a multigraph it would be 256, and the enclosing function's cyclomatic number would be ~250 rather than ~5.

**Two leader kinds are implied by "within each function's claimed ranges" rather than named above**, and both are required: the first instruction of every claimed interval (nothing inside the function falls into it — the preceding bytes belong to another function or to nobody), and every jump-table target the §4.4.2 matcher resolved (a branch target the instruction itself does not name). Without the second, a `switch`'s case blocks are unreachable islands with no edge into them.

**The closed form is the single-exit McCabe number, and it under-reports multi-exit functions by `returns − 1`.** McCabe's construction adds a virtual exit node with an edge from each returning block, giving `E − N + R + 1`; the form above is that with `R = 1`. So a function with one decision and two exits — a conditional that ends in `ret` on one side and a tail call on the other, which is extremely common — reports 1 where "decisions + 1" is 2. This is deliberate: the formula is normative, `finalize()` verifies every `Function.cyclomatic` against it (§3.9 step 4), and a producer that silently used a different one would make that check meaningless. Consumers that want a decision count should read `branch_count`, which is exact. Changing the formula would be an `ANALYSIS_VERSION` event and would have to move `verify()` in the same commit.

#### 4.5.2 Dominators and loops

Dominators via the Cooper–Harvey–Kennedy iterative algorithm over RPO; iteration count is bounded by a fixed cap (64 passes — far beyond convergence for any real CFG; hitting it is recorded via `BudgetExhausted` and the partial result stands, deterministically). Natural loops: back edge `n → h` where `h` dominates `n`; loop body via standard reverse-flood from `n` to `h`. `loop_depth_max` = deepest header-containment nesting. Irreducible flow simply contributes no natural loops — depth underestimates, never errors.

#### 4.5.3 Call edges

Call sites aggregate into `(from, to)` pairs with counts. Analysis-side cap: **262,144 distinct edges**. If exceeded, edges are sorted by (count desc, from asc, target rank/index asc) and the first 262,144 kept; `Warning::EdgeCapReached` is emitted. (Plates apply their own, smaller render-side caps on how many edges they draw — §12.3 tabulates them — and report those through PNG `tEXt` keys, never as warnings. The two kinds of cap are independent and named distinctly on purpose.)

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

Entropy windows (and value-curve windows, by the same rule) live in file-offset space. VA-space consumers — the interference plate's placement law, the sediment plate's fracture depths, the specimen's capsule rosette — map them as follows: for each section in §3.9 order, the file interval `[file_off, file_off + file_size)` maps linearly to VA interval `[va, va + min(vsize, file_size))`. A window's file interval is intersected with each section's file interval; each non-empty intersection yields one VA interval carrying the window's `values_q`. A window may map to zero (unmapped bytes), one, or several VA intervals; overlapping section claims resolve first-claim in §3.9 order. File-space consumers (tapestry, cartography, marbling, sediment's column) use windows directly with no mapping. The symmetric VA→file-offset rule (used wherever a function, thunk or entry point must be placed in file space) inverts the same tables: `off = sec.file_off + (va − sec.va)`, valid for `va ∈ [sec.va, sec.va + min(vsize, file_size))`; VAs backed by no file bytes (BSS) translate to nothing.

This rule is implemented once, in `exeviz-render/src/address.rs` (`AddressMap`), and is shared foundation rather than plate code (§7.2.6): seven plates need it, every one of them needs it to agree with every other, and a second implementation would be a second answer to "where does this function live in the file".

### 4.9 Packer heuristic

A binary is flagged `SuspectedPacker` (warning only — **never** a failure) when at least two of: (a) ≥ 60% of mapped bytes lie in windows ≥ 7.0 bits; (b) fewer than 5 imports; (c) any writable+executable section; (d) known packer section names (`UPX!`, `UPX0`, `.aspack`, `.vmp0`, …). Packed inputs still get full Tier 1 features and best-effort Tier 2; identity falls back to ByteOnly per §5.6 if canonical discovery is too thin. Rendering proceeds — a packed binary's uniform high-entropy field is itself an honest portrait.

### 4.10 Raw-salvage mode

Under `--raw-salvage` (§8.2), the pipeline treats the input as a bag of bytes — **unconditionally**, even if the file would parse as ELF/PE (conditional fallback would make output depend on parser quirks; unconditional is deterministic and predictable). Precisely:

- **Container identification is skipped.** `InputInfo`: `format = Raw`, `arch = Other("unknown")`, `little_endian = true` (fixed, vacuous), `entry_va = 0`; filename/size/`file_blake3` as normal. `Container`: `sections`, `segments`, `imports`, `exports` empty; `relocs` = `{ bucket_bytes: 4096, base_va: 0, counts_b64: "", total: 0 }`. `Warning::RawSalvage` is always emitted.
- **The fused byte pass runs in full** (§4.2): entropy curve, value curve, digram field, trigram cloud, run detection — Tier 1 needs no container. The **string scanner** (§4.7) also runs: it operates on raw bytes.
- **Classification** uses a reduced precedence (no container-derived classes): `AsciiString`/`Utf16String` → `ZeroRun`/`PadRun` → `HighEntropy` → `Data`. The map is still gap-free over the whole file.
- **No discovery, no code tier:** `code` is present-but-empty. **Identity is ByteOnly** (§5.6) — this falls out of the existing trigger ("no executable sections") rather than being a special case, and remains flag-independent in the §5.6 sense: `--raw-salvage` selects *which* pipeline runs, and the ByteOnly construction within it depends on no other flag.
- **Rendering: byte-tier plates only** (§7.1, §8.2) — the six plates whose `Plate::requires()` is `Tier::Bytes` (`tapestry`, `sediment`, `cartography`, `manuscript`, `marbling`, `girih`) render; naming a code-tier plate together with `--raw-salvage` is a usage error (exit 2), because salvage is an explicit choice and refusing it explicitly beats drawing an empty organism. Within those six plates, code-derived layers are naturally absent (empty collections) and each plate's documented degraded form applies. The entry marker is omitted wherever a plate draws one (rule: only when `format != Raw` **and** `entry_va != 0`, §7.3.7). Furniture degrades per §7.4.5.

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

`norm_hash` = first 16 bytes (hex) of `BLAKE3("exeviz norm v1\0" ‖ token₀ ‖ '\n' ‖ token₁ ‖ '\n' ‖ …)`. It appears in `Features` per function and is the shared currency of the fingerprint, the sketch, and `exeviz diff` (PR 30).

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

The import list is **length-framed, not separator-joined**, and framed **per half**: each import contributes `LE u32 ‖ library` then `LE u32 ‖ symbol`. No separator is safe at either level. An ELF `.dynstr` entry is NUL-terminated, so a symbol may legally contain any other byte — `\n` and `!` included: `{("a","b"), ("c","d")}` and `{("a","b\nc!d")}` would join identically at the list level, and `("a!b","c")` and `("a","b!c")` collide at the record level for the same reason. Framing both levels leaves the fingerprint no ambiguity to inherit; the `lib!symbol` display form (§5.2's tokens, the plates' labels, §8.2's diff) keeps its `!` and its knowing looseness. `exeviz-core` produces the exact bytes as `Container::canonical_import_blob`, so PR 8 hashes them rather than re-deriving the encoding.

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

The hash inputs are chosen to be **discovery-independent**: file size, digram counts, entropy windows, and the trigram cloud are all computed by the fused byte pass (§4.2), before and independent of function discovery. The class map is deliberately **excluded** — its `Code`/`CodeUnclaimed` runs embed discovery results including phase 2 (§4.6 item 4), so hashing it would couple ByteOnly identity to prologue-scan heuristics and to `--no-prologue-scan`, exactly the coupling two-phase discovery exists to prevent. The ByteOnly *triggering* thresholds (above) count canonical phase-1 functions only, so triggering is likewise flag-independent. Net invariant, stated once for both identity kinds: **no fingerprint or sketch input — Semantic or ByteOnly — depends on phase-2 discovery or on any CLI flag.** One boundary clarification: `--raw-salvage` (§4.10) is not an exception but a documented *mode switch* — it selects the ByteOnly pipeline for the whole run (equivalent to analyzing a different kind of input), and within either pipeline no flag moves identity; render-only flags (`--size`, `--no-furniture`, `--treatment`, `--orchestration`) never reach analysis at all. The invariant is property-tested on the packed fixture with and without `--no-prologue-scan` (§11.6).

A note on lane saturation, since packed inputs are ByteOnly's canonical case: the lanes cannot saturate the 2²⁴ trigram space, because the cloud is capped at 262,144 stride-sampled points (§3.4) — ≤ 1.6% coverage — so two unrelated high-entropy inputs have trigram-set Jaccard well under 1% and near-independent lanes. Degenerate *low-diversity* inputs (e.g., two mostly-zero files) can share lanes and thus a coarse look; whether that case warrants count-sensitive lane elements is evaluated in PR 8's scheduled sketch calibration (Resolved Question 1) before `NORMALIZATION_VERSION` 1 freezes.

---

## 6. Seeding

### 6.1 Sub-seed derivation

All render-stage randomness flows from the fingerprint through BLAKE3's KDF:

```rust
fn layer_seed(fingerprint: &[u8; 32], plate: &str, layer: &str) -> [u8; 32] {
    blake3::derive_key(&format!("exeviz seed v1 {plate} {layer}"), fingerprint)
}
// e.g. contexts: "exeviz seed v1 girih grid", "exeviz seed v1 tapestry grain"
```

Each `(plate, layer)` pair gets an independent 256-bit seed. **Contexts deliberately exclude plate versions**: bumping `PLATE_VERSION` must not reshuffle layers that didn't change, and adding a new layer (new context string) never disturbs existing ones. Standard layer names: `"palette"`, `"layout"`, `"jitter"`; plates add their own and must list them in their §7 subsection, because a layer name is part of the plate's output definition — renaming one moves every pixel it touches. **The names below are the prototypes' own, read out of the working code, not improved versions of them.** An earlier draft of this section renamed six plates' layers to read better; that is a pixel-moving change to plates whose renders have already been reviewed and approved, and a document that states a layer name as fact must state the one the picture was made with. The inventory:

| plate | layer names |
|---|---|
| tapestry | `"grain"` (v1's `"glyphs"` is retired with the glyph overlay, §7.3.7) |
| specimen | `"growth"`, `"filament"`, `"paper"`, `"symbiont"` |
| interference | none — the shipped parameters use no RNG at all |
| sediment | `"cavity"`, `"warp"`, `"nuclei"`, `"fracture"` |
| orrery | `"grain"`, `"stipple"`, `"churn"`, `"warp"`, `"jitter"` |
| loom | `"yarn"` |
| cartography | `"paper"`, `"relief"`, `"scatter"`, `"warp"` |
| manuscript | `"hand"`, `"illumination"`, `"vellum"` |
| marbling | `"throw"`, `"dye"`, `"gesture"`, `"bouquet"`, `"grain"` |
| score | `"voices"` (the model, §13.2), `"paper"` (the page, §7.13) |
| girih | `"grid"` |
| murmuration | `"flock"`, `"grain"`, `"sky"` |
| astrograph | `"warp"`, `"grain"`, `"jitter"`, `"dither"` — the `"warp"` layer has the orrery's name and, by the rule above, **not** its field: a seed is keyed to `(plate, layer)`, so the two plates draw independent flows and their sheets are not registered (§7.16.1). `"dither"` is the fourth and was missing from this row and from §7.16's own seed list until PR 33c shipped the plate (§11.8.1 rule 1's row 34): a centred half-quantum dither on the entropy the nebulosity reads, indexed by **tone bin**, which cannot share `"jitter"` because that layer is indexed by *mark* and the two index spaces overlap |

Renaming any of them later is legitimate and is a `PLATE_VERSION` event, for the reason stated above.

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

Two plates would have been enough to give all eight lanes one fixed global meaning. Thirteen are not: a
"chord bundling" lane is meaningless to twelve of them, and a lane whose meaning is invented per
plate anyway is better declared that way. The table therefore splits.

**Lanes 0–3 have fixed global meanings**, and any plate that has the corresponding degree of freedom
must take it from here rather than inventing a second source:

| Lane | Parameter | Mapping |
|---|---|---|
| 0 | Palette family / scheme | `lane % k` → the plate's own palette set, `k` = its size (§7.4.2) |
| 1 | Hue nudge | `(lane % 25) − 12` → degrees ∈ [−12, +12] applied ÷2 → ±6° Oklch hue shift |
| 2 | Coarse structural tier | `lane % 4` → tier 0–3 wherever a plate grades ornament density; more generally, **any small-cardinality structural choice a plate must keep stable across rebuilds** — girih's symmetry order is `4 + (lane₂ mod 3)` (§7.14) |
| 3 | Global rotation / vantage | `(lane % 256) / 256` turn — marbling's base axis, girih's rotation within one symmetry sector, murmuration's ±17° camera tilt |

**Lanes 4–7 are a per-plate coarse block.** A plate may consume any of them with its own documented
mapping, stated in its §7 subsection and covered by its `PLATE_VERSION`; a plate that does not
consume a lane must not read it "just in case", because the point of a lane is that its meaning is
stable across releases for the plate that owns it. Current uses, which is also how a future plate
author avoids a collision: **girih takes lane 2** for its symmetry order — the second kind of choice
the widened meaning above names — and **lanes 4–7** as the coarse half of its four to six grid offsets
`γ_j` (§7.14); **tapestry takes lane 5** as grain intensity (§7.3.5); lanes 6 and 7 are unclaimed. **`astrograph` (§7.16) reads none**, and the register says so rather than leaving it to be inferred: its palette is one authored ramp with no scheme to select, its composition is fixed, and its geometry is the orrery's — so the fingerprint reaches it through its three layer seeds and nothing else. Loom's dye lot and girih's colour scheme are palette selections and so take lane 0, not a
private lane — that is what the fixed meanings are for.

Coarse look = sketch (stable under small change); fine detail = full-fingerprint layer seeds
(avalanches under any change). That contrast is the identity design working as intended, and PR 10's
dogfooding measured it: stripping a Rust binary left all four visual lanes it used unchanged while
moving every pixel of the code field by a mean of 6.1/255 — the family survives, the detail does not.

---

## 7. Plates

### 7.1 The `Plate` trait and the registry

```rust
pub struct RenderOpts {
    pub size: u32,                              // clamped to [512, 8192]
    pub furniture: bool,                        // §7.4.5; meaning depends on FurnitureMode
    pub treatment: Treatment,                   // score plate only (§13.3)
    pub orchestration: Option<Orchestration>,   // score plate only (§13.4); None = the
                                                // treatment's own default
}
// The last two fields arrive with the score itself (PR 24), not with the
// foundation: they name types the score owns, and adding a defaulted field that
// one plate reads moves no pixel in the other eleven, so it is not a
// FOUNDATION_VERSION event (PR plan, Phase A).


/// What a plate needs from `Features` in order to be a picture at all.
pub enum Tier { Bytes, Code }

/// How a plate carries its caption (§7.4.5).
pub enum FurnitureMode {
    Band,      // the shared band; `--no-furniture` removes it
    Integral,  // the plate draws its own cartouche inside the composition;
               // `--no-furniture` suppresses that
    None,      // the plate has no furniture; `--no-furniture` is a documented no-op
}

/// Advisory wall-clock class at 2048² (§12.1). Consumed by `--plate all`
/// messaging and by the golden-set split (§11.3).
pub enum CostClass { Fast, Medium, Slow }   // ≤ 15 s, ≤ 30 s, ≤ 120 s at 2048²
// The three bounds are the *ceilings* a class promises and not a partition of the
// measured times: three plates declare `Slow` while measuring inside `Medium`'s
// ceiling — sediment at 17–21 s, interference at 19–23 s and the astrograph at
// 18.8–19.2 s — because a class is a budget and each of those has a term that
// scales with something the fixtures do not exercise (§7.16.7 states the reasoning
// and the measurement side by side for the astrograph). A plate may declare a
// slower class than it measures; it may not declare a faster one.

/// What one render produced: the picture, and the §12.3 caps that bound
/// while it was drawn (§7.4.4's `exeviz:caps`). PR 14c.
pub struct RenderOutput {
    pub pixmap: tiny_skia::Pixmap,
    pub caps: CapReport,      // insertion-ordered &'static str list, never sorted
}

pub trait Plate {
    fn id(&self) -> &'static str;
    fn version(&self) -> u32;                 // PLATE_VERSION; stamped in PNG tEXt
    fn description(&self) -> &'static str;    // one line; shown by `exeviz plates`
    fn requires(&self) -> Tier;
    fn furniture_mode(&self) -> FurnitureMode;
    fn cost(&self) -> CostClass;
    fn render(&self, features: &Features, opts: &RenderOpts)
        -> Result<RenderOutput, RenderError>;
}
```

`render` returns `RenderOutput` rather than taking a caps out-parameter, and the choice is made against the ten plates still to be written rather than the two that exist (§12.3): a plate that binds no cap writes `Ok(pixmap.into())` and neither allocates nor names a parameter it ignores; a returned value cannot carry the previous plate's caps into the next plate's PNG the way one `&mut` buffer reused across `--plate all`'s twelve renders can; and the next datum a plate needs to hand back extends one struct instead of twelve signatures. The cost — every caller changing — was three call sites in this tree, paid once.

`ArcWeighting` and `--arc-weighting` are **removed**: they existed for the mandala's section arcs and nothing else reads them (Resolved Question 4 is void, and is marked so).

All coordinates in this section are given for the default 2048×2048 canvas; stroke widths, mark sizes and font sizes scale linearly with `size/2048` unless a plate says otherwise (several quote sizes against a per-subject gauge instead — §7.2.3). `size` is clamped to [512, 8192].

**The registry is a static, ordered list, its order is declared here, and its *form* is normative** — because the form is what decides whether twelve branches can merge. PR 10's registry is not one line per plate: it is a `mod`, a `use`, a `static` binding and an entry in `static REGISTERED: [PlateRef; 1]`, and that array **length** is a single shared token every branch must change, so every pair of branches conflicts by construction whatever the line order. The shipped form removes the shared token and groups the four insertion points:

```rust
pub mod tapestry;   pub mod specimen;   /* … in declared order, one line each */
pub use tapestry::Tapestry;   pub use specimen::Specimen;   /* … same order */
static TAPESTRY: Tapestry = Tapestry;   static SPECIMEN: Specimen = Specimen;   /* … */
static REGISTERED: &[PlateRef] = &[&TAPESTRY, &SPECIMEN, /* … */];   // no length token
```

A plate PR touches exactly four lines, each at the same relative position in its own block, and `&[…]` carries no length to collide over. Twelve plates were prototyped in twelve worktrees branched from one commit, every one of them touching this file, so this is where they all collide. Fixing the order *in this document* rather than letting it fall out of merge order is what makes those collisions cheap — every branch knows which line it owns and where it goes, so two branches conflict only when their lines are adjacent, and the resolution is always "both lines, in the declared order" rather than a judgment call. Nothing else in the crate holds a plate list: `exeviz plates`, `--plate all`, the golden sweep and the default plate all read this one array. (Deriving the registry from link-time collection — an `inventory`-style crate — was considered and rejected: it removes the conflict by removing the *order*, and the order is output, since it is what `exeviz plates` prints and what `--plate all` iterates.)

**The default plate is the head of the list, and the head is `tapestry`.** The reason is not seniority, it is totality: the tapestry's file-offset addressing is defined for every input, including raw-salvage bags of bytes and ISAs with no Tier 2 support, and a default that can fail on a legitimate input is not a default. The declared order — the order of §§7.3, 7.5–7.15, and the order a user sees:

```
tapestry, specimen, interference, sediment, orrery, loom,
cartography, manuscript, marbling, score, girih, murmuration, astrograph
```

`astrograph` is appended rather than inserted, and the reason is the one this paragraph is about: the declared order is what a user sees and what `--plate all` iterates, and the twelve ahead of it were fixed before twelve worktrees merged against them. A thirteenth plate that inserted itself into the middle would move a line every one of those branches owns, for no reading benefit.

Merge order (§ PR Plan) is deliberately *different*, because it is optimised for shared machinery landing early rather than for reading. A plate PR inserts its line at its declared position, not at the end.

**`--plate all`** renders every registered plate whose `requires()` the input satisfies, in registry order, and prints one stderr line naming any plate it skipped and why. It is not cheap — the thirteen at 2048² are a few minutes of work, dominated by `marbling`, `sediment` and `interference` (§12.1) — and the CLI says so on stderr before it starts.

**`Tier` gating** is the generalisation of what used to be "raw salvage renders the tapestry only" (§4.10):

- `Tier::Bytes` — `tapestry`, `sediment`, `cartography`, `manuscript`, `marbling`, `girih`. These render from the byte tier alone; each declares in its own subsection what its code-derived layers degrade to. They are exactly the plates available under `--raw-salvage`.
- `Tier::Code` — `specimen`, `interference`, `orrery`, `loom`, `score`, `murmuration`, `astrograph`. Each of these *is* a construction over functions or call edges; with `code.functions` empty there is no organism, no flock and no music, only an empty frame with a caption. Naming one with `--raw-salvage` is a usage error (exit 2). Reaching one with an empty code tier for a reason the user did not choose — an unsupported ISA, a container whose executable sections did not decode — is an input error (exit 3) whose message names the plate, the reason, and the byte-tier plates that would work. This is a deliberate amendment to §9.2's blanket "exit 0 for unsupported ISAs": with two plates, both could draw Tier 1; with thirteen, refusing to draw an empty flock is more honest than drawing one.

### 7.2 The house rule, and the three problems it did not solve

#### 7.2.1 Process, not projection

The first tapestry mapped byte class to cell colour and entropy to brightness. It was rejected, and the measurement afterwards said why in one number: on `kernel32.dll`, **the median 16×16-pixel block of the render had zero luminance variance**, and 57% of the canvas was dead black. A picture whose data is faithfully encoded and whose surface is flat is a chart with a poster's dimensions.

The rule that replaced it, and which every plate in §§7.3–7.15 obeys:

> **A plate simulates or constructs a process whose output is beautiful on its own terms, and takes every parameter of that process from `Features`.** The binary is the seed and the material, never the pixel values.

The plates that work are the ones where the beautiful part is *computed rather than chosen*: sediment's Michel-Lévy interference colours fall out of integrating the crossed-polars transmission against the CIE observer, girih's rosettes fall out of zonogon merging in a de Bruijn multigrid, marbling's concentric rings fall out of an area-preserving drop map, loom's twill diagonal falls out of a height-field z-buffer nobody drew, interference's caustics fall out of a coherent wavefront folding. In each case the prototype's own report says some version of "the parts that look best are the parts nobody designed".

Three corollaries are normative:

1. **No plate may quote its finest band of *structure* to a non-measurement.** The tapestry's byte-alignment ripple was decoration standing in for data at the scale at which a viewer reads the plate as structure; `bytes.value_curve` (§3.4.1) exists to retire it. The rule is about bands a viewer can read as structure, and it explicitly **exempts uniform ground texture** — the tapestry's ±3% pixel grain, orrery's paper noise, manuscript's pigment grain, marbling's ±1.6% lightness grain, the score's ±2-level mottle, murmuration's ±0.5-code dither. Those are *material*, the way paper tooth is material: they are uniform by construction, carry no spatial claim, and would be dishonest only if they pretended to vary with the binary. A plate whose finest *structural* band is noise must say so in this document; a plate's ground grain is not its finest band.
2. **A hard edge in a process is a defect, not detail.** Interference learned this as a physical fact — a discontinuity in a coherent source diffracts into a streak — and cartography learned it as a cartographic one: fine detail must have amplitude below one contour interval, or it spawns contours of its own. Both are the same rule: detail modulates the process, it does not interrupt it.
3. **Legibility is not the goal and is not the measure.** Marbling's territories intermediate was the most legible sheet of the set and the worst picture. Where a plate trades legibility for coherence, it says so under "bandwidth" (§7.2.4).

#### 7.2.2 Composition may be authored; evidence may not

Four prototypes flagged their own strongest compositional feature as the *author's* decision rather than the binary's: specimen's bilateral symmetry, loom's four-fold point-draft-and-border, girih's centring on the largest merged polygon, murmuration's skew rule putting mass at lower-left. Each is correct to flag it, and the answer is not to pretend otherwise. The rule:

> **The frame, the symmetry group, the vantage and the working order may be authored. The set of marks, their data and their placement within the frame may not.**

**"Authored" means chosen per subject or per render.** A fixed rule the plate applies identically to every binary is not authored, however much of the composition it decides; what it may not do is depend on which binary is in front of it in a way the binary did not determine. That distinction is what makes the rule decidable, and without it the rule reads as forbidding things the document itself specifies: specimen's grafting slices orphans into eleven equal-count runs, marbling's Halton scatter is pulled 30% toward the Hilbert fold, cartography's `DOMAIN` and superellipse bound where any settlement can land, orrery's warp displaces every star. All four are fixed rules, identical on every input, and all four are permitted; what would not be permitted is nudging one binary's star because the picture looked better that way.

Concretely: specimen may mirror the organism it grew, because mirroring is a property of the plate and every function is still grown exactly once from its own data; it may not decide *which* functions become limbs by anything but measured weight. Murmuration may choose to photograph the flock broadside and put its mass low-left, because that is where a photographer stands; it may not move a bird. Marbling may fix the nineteen-gesture working order, because that order is the craft, and it may not choose which function supplies a gesture.

Every plate's subsection carries an explicit **Authored** list. Those lists are the audit: they are what a reader consults to know how much of a picture is house style, and they are why the answer to "is the symmetry the binary's?" is a documented no rather than an implied yes. Two of them have identified data-driven successors — specimen's near-symmetry by pairing components of similar weight at mirrored bearings, murmuration's choice among three or four framings by a measure of the flock's own asymmetry — and both are v2 work with a `PLATE_VERSION` bump, not v1 blockers.

#### 7.2.3 The sparse-subject rule

`/usr/bin/ls` is 195 KB with 327 functions, and it was the weakest subject for cartography, orrery, murmuration and specimen. Four prototypes independently reported the same thing, so it is a design problem and gets a design answer, in three tiers, applied in order.

**Tier 1 — the subject gauge.** The rule is about *populations*, not about pixels:

> **A mark family whose population scales with a `Features` count may not have its size quoted in canvas units.** It is quoted against a gauge in that count — `N^(−1/2)` in the plane, `N^(−1/3)` in a volume — clamped to the plate's own legibility floor and ceiling. **A mark family whose population is fixed by the plate** — rules, borders, hairlines, engraving primitives, ground grain, the cartouche — **is quoted in canvas units and scales with `size/2048`** (§7.1).

An earlier draft stated this as "no plate may quote a mark's size in absolute pixels", which contradicts §7.1 and five of the plate specs in this document (orrery's 0.5–0.9 px hairlines, sediment's 4.5 px nucleation grid and 1.5 px Becke lines, interference's 2.7 px minimum fringe, the tapestry's grain, manuscript's nib). Those are all fixed-population families and all correct. The three prototypes that solved their sparse case gauged the *variable* families and named it: murmuration quotes every radius in units of the flock's mean spacing `(4/3·π·r₀³/n)^(1/3)` and every streak in units of on-screen spacing; cartography scales road reach as `3.2/√n`. **Rank-based sizing is a legitimate third answer**, not an instance of the gauge: orrery's magnitude ladder is a *rank* over the star population, so a sparse sky is engraved with bigger dots without any explicit `N` term. Each plate declares which of its families are subject-gauged:

| plate | subject-gauged families | fixed-population families |
|---|---|---|
| tapestry | cell size (by `4^k` and file size) | seam width, grain, entry marker |
| specimen | segment length and girth, head size, filament separation | capsule struts, caption rule |
| interference | none — the emitter count is fixed at 3,000 | fringe scale, nodal-line width |
| sediment | grain spacing (by nucleation density) | Becke lines, twin lamellae, domain warp |
| orrery | star magnitude (**by rank**), figure edge cut `0.14 R` | hairlines, stipple dot, limb, cartouche |
| loom | sett and pick pitch (by class-run grist) | yarn shading, selvedge, border |
| cartography | settlement symbol size, road reach `3.2/√n` | contour and hachure widths, lettering |
| manuscript | none — §7.11's grid is fixed at 46 ruled lines, so the leading is a fixed-population quantity and a sparse subject leaves lines empty rather than re-leading the page (tier 3) | nib width, ruling, prickings, border; **compartments are one per section and therefore gauged**, at `perimeter / sections` |
| marbling | drop radius (by bytes in its slice) | comb pitch, tine kernel, grain |
| score | staff space (**by rastral solve**), bar width | staff line, stem, beam, notehead |
| girih | tiles across the panel (by function count) | strap width, border repeat |
| murmuration | every radius, streak length and stroke width (by mean spacing) | sky gradient, glow, dither |
| astrograph | glow radius and spike length (by mean on-screen star separation) | emission-field resolution, ground grain, vignette |

**Tier 2 — spend the surplus on second-tier data, never on invention.** A sparse subject leaves canvas unfilled; the fill must come from `Features` fields the plate was not yet reading. Orrery's three fixes are the model: unclaimed executable bytes drawn as a faint veil, instruction packing from `CodeTexture` drawn as tone over the code region, and an adaptive magnitude gauge — *three more fields on the page, not three fudges*. Two plates needed this and both say so in their subsections (orrery §7.8, cartography §7.10); the others were not sparse-limited, and a plate that becomes so records what it reached for when it does.

**Tier 3 — accept and say so.** A small program has less in it. Where tiers 1 and 2 are exhausted, the plate renders a smaller, sparser, honest picture and this document records which subject class is thin. What a plate must not do is invent marks, duplicate data to fill space, or (cartography's rejected first instinct) change format per subject so that a series stops being a series.

**The flatness gate** (§11.11) is the mechanical part, and its scope is narrower than an earlier draft of this section claimed. That draft proposed a cross-plate bar — median 16 px block σ ≥ 6.0, fewer than 20% of blocks below σ 4 — and asserted it sat "comfortably below every shipping plate". **Measured over all twelve plates × three subjects, three pass and nine fail**, and the ones that fail worst are among the best pictures in the gallery: the score page is black ink on cream, so half its blocks are blank paper; specimen is a fine drawing on a large ground; murmuration is a wisp against an enormous sky, which its own §7.15 calls the *solution* to the sparse case. Flatness is a defect for a field-filling plate and a virtue for line art, and a single number cannot say which it is looking at.

Worse, no repair of the metric rescues the bar. **Six statistics were measured over all twelve plates and over the rejected v1 renders, and under every one of them the minimum across the shipping twelve is below the minimum across the rejected plate** (§11.11.3 has the table). Restricting to the *inked* region — the obvious fix, and the right instinct — leaves murmuration at 0.09 against v1's worst subject at 5.87. The two statistics aimed squarely at v1's own pathology, a large area of one exact colour, fail hardest of all: the score page is a single flat cream over 67% of the sheet against v1-`kernel32`'s 57% void. And the decisive datum is a control render that exists in the gallery — v1's colour model on v2's geometry, the plate that would be rejected *next* — which is statistically indistinguishable from murmuration and the score page on all six. That is not a defect in the statistics; it is the finding: the v1 rejection was never about how varied the surface was, it was about a flat field **where the plate claimed data was**, and no image statistic can see a claim.

So the gate ships as a **per-plate regression test with frozen values**, not as a quality bar (§11.11), and this section's contribution to the sparse-subject problem is tiers 1–3 above plus the published distribution: every plate's numbers sit in one table where a reviewer sees a new plate against eleven others. That is weaker than a bar and it is what the evidence supports.

#### 7.2.4 Bandwidth, stated per plate

The third self-reported weakness is that some processes are narrow pipes: marbling summarises 4,265 functions in nineteen gestures and 2,000 drops, girih's whole call graph reaches the panel as a rosette count and three scalars, loom's 210 pattern picks are ~20 functions each, interference low-passes everything before it reaches the field. This is a real cost of the §7.2.1 rule — a process has parameters, and parameters are few — and pretending otherwise would be the dishonest move.

So every plate's subsection ends with a **Bandwidth** line stating, in the plate's own units, how much of the binary reaches the page: how many `Features` elements are drawn individually, how many are aggregated, and what is dropped. §7.17 tabulates them. Two consequences:

- A plate's `description()` — what `exeviz plates` prints — says whether it is a *map* (per-element) or a *summary* (aggregated), so a user choosing a plate knows what they are getting.
- Where a parameter was chosen by the author after seeing that it separated the three demo subjects, that is overfitting and is fixed rather than documented. Girih's symmetry order is the named case: the prototype took it from a single fingerprint byte chosen after the fact. §7.14 replaces it with a measured derivation.

#### 7.2.5 Palette is per plate

The original design specified eight hand-tuned Oklch families shared by every plate, selected by sketch lane 0. **Every one of the twelve prototypes abandoned or partly abandoned them**, and not by carelessness: sediment's colour is *computed* from the Michel-Lévy chart and cannot be authored at all; marbling needs four boxes of six deeply saturated traditional dyes because thirteen equal pastels is precisely the failure the first tapestry was rejected for; manuscript needs lapis, vermilion, gold, iron gall, vellum and lead white and nothing else (five pigments and the white its penwork is drawn in — §7.17's row has said six since it was written, and §7.11's element table requires the sixth); murmuration needs an authored dusk sky through a 512-entry LUT; orrery needs one ink on one paper; girih needs four historical schemes; score needs black on cream; interference needs three per-channel transfer curves over a self-tuning exposure; even the tapestry rescue, the one plate that kept the families, replaced their thirteen scattered anchors with designed offsets from the family's own `Code` hue after finding v1 had put code at 47°, strings at 316° and import stubs at 166° — three unrelated hues, none of them chosen.

**Decision: palette is per plate.** The eight families remain in the foundation as the tapestry's palette and as the default offer to any future plate that wants a family choice; they are no longer a cross-plate identity mechanism. What stays shared is the *machinery*, which is where the determinism lives (§7.4.2): Oklch↔sRGB conversion through `palette` built `default-features = false, features = ["libm"]`, the normative gamut mapper (reduce chroma by fixed 12-step bisection, never clip channels), the ±6° hue nudge, and the bounded chroma perturbation. Every plate's palette, however authored, goes through that machinery and is held to the same gamut test.

What is lost is a real thing and worth naming: two plates of the same binary no longer share a colour family, so the "related binaries look related" resemblance is now within a plate rather than across the set. That resemblance was never the promise — §5's promise is per plate anyway, since each plate seeds independently — and the alternative was twelve compromised palettes.

Each plate declares its **palette provenance**: *computed* (sediment), *authored* (interference, marbling, girih, manuscript, orrery, score, loom, specimen, cartography, murmuration, astrograph), or *shared families* (tapestry). Murmuration's dusk sky was listed as computed until PR 18 and is **authored**: three chosen Oklch stops read through a 512-entry LUT is a fixed gradient, identical on every binary, and the only thing the fingerprint decides about it is where the glow sits — §7.15's own Authored list said so ("the dusk palette") while this line said otherwise. What the LUT computes is the *conversion*, which every plate's palette does through the same machinery; that is not what this declaration is about.

**Interference moved the same way in PR 22, by the same argument, and it is the second time this declaration has needed correcting rather than a coincidence.** §7.6's three per-channel transfer curves are seven chosen anchors read as a piecewise-linear ramp: a fixed gradient, identical on every binary, and the only thing the binary decides is where a pixel lands on it. What *is* computed on that plate is the **tone** — a 99.9th-percentile pivot taken from the render's own log-magnitude histogram, so the exposure self-tunes per binary with no per-binary constant — and a self-tuning exposure is not a palette. That leaves **sediment alone** in the computed column, and it stays alone: the thirteenth plate argued its way in on exactly sediment's terms and was ruled against (§7.16.5), which is the third time this declaration has had to be corrected and the first time it was corrected *before* the plate shipped. It is the column §7.2.1 is about: "sediment's colour is *computed* from the Michel-Lévy chart and cannot be authored at all". **The checkable form of that — "there is no colour constant in its module tree" — is false as written, and is recorded as debt in §7.16.5 rather than repaired here**: `plates/sediment/mod.rs` carries three, the fracture and vein stroke colours. The declaration is very probably still right, because those are ink drawn *over* the mineral rather than the mineral's own colour, but until §7.7 restates the test **no plate may cite it as precedent**. The general form, since two of twelve got this wrong: *a palette is computed when the set of colours it can emit is the output of a physical model, and authored when a person chose them, however the plate then indexes into them.* Authored palettes are held to the same print-proof discipline the families were: proofed at 2048² and signed off before that plate's goldens are cut (Resolved Question 2, restated per plate).

#### 7.2.6 What is foundation and what is plate

The line, stated once. **Foundation** (`exeviz-render`, outside `plates/`, covered by `FOUNDATION_VERSION`):

| Module | What it owns | Why shared |
|---|---|---|
| `plate.rs` | the trait, `RenderOpts`, size clamp, tier/furniture/cost enums | the seam itself |
| `seed.rs` | `layer_seed`, `ChaCha8Rng` construction, `LayerNoise` (indexed `splitmix64`, §6.3) | one RNG discipline or none |
| `palette/` | Oklch↔sRGB through libm, the gamut mapper, hue nudge, chroma perturbation, the eight families | determinism lives here; a second converter is a second answer |
| `font/` | the 191-glyph stroke font as paths, metrics, arc flattening, the nib sweep (§7.11 needs a broad-nib variant of the same skeletons) | one text repertoire, one transliteration (§2.4.3, §2.4.4) |
| `address.rs` | `AddressMap`: §4.8's VA↔offset rule over the sidecar's section table | seven plates need it to agree |
| `field/sky.rs` **(PR 33b, §7.16.1)** | the planisphere coordinate system: the weighted offset axis and its inverse, the code-class predicate, the Shirley–Chiu square→disc, and the composer that applies the fold and the flow | two plates place marks in one sky; a second implementation would put one byte at two points. The two weights and the fold order stay **plate-local** — numerics move, art stays — and the equality that matters is asserted on the resulting coordinates, not on the constants |
| `png.rs` | encoder settings, ordered `tEXt`, no `tIME`, transliteration | one provenance format |
| `canvas.rs` | pixmap allocation, content-region geometry against the furniture band | one geometry rule |
| `furniture.rs` | the shared band (§7.4.5) | plates that use it must agree |
| `field/` **(new)** | value noise (smoothstep-interpolated, seeded), fractal/ridged sums, domain warp, marching squares, bilinear/sub-pixel splatting, a distance-estimated line renderer, linear-light shading and the sRGB encode LUT | six prototypes wrote their own value noise; four wrote their own splat; two wrote their own marching squares. These are numerics, not art, and every duplicate is a place where two plates can disagree about a transcendental |
| `tone/` **(new)** | percentile pivots from log-magnitude histograms, `asinh` compression, shadow/highlight curves, Beer–Lambert accumulation, per-class σ-standardisation | interference, murmuration and tapestry each solved the same tone-mapping problem; the third solution was the good one |

**Plate** (`plates/<id>/`, covered by that plate's `PLATE_VERSION`): the process, its parameter derivation from `Features`, its palette, its composition, its caps and its layer names. A plate may not reach into another plate's module; shared code moves to the foundation with a `FOUNDATION_VERSION` bump or it does not move.

**The bump has one exemption and this section is the place a reader is sent, so it says so here rather than only in the PR plan.** A promotion that *provably cannot move a pixel* is not a `FOUNDATION_VERSION` event — the PR plan's Phase A item 3 and §11.9's staleness rule, which makes a bump with every pixel golden untouched **stale** and therefore unmergeable. "Provably" means the golden set says so: the arithmetic is unchanged, every committed row comes back byte-identical, and the ignored full leg is run rather than assumed. Three promotions have now landed on that exemption — PR 15a (the Hilbert curve), PR 16a (the chamfer transform and the curve's inverse) and PR 33b (`field/sky.rs`) — which is a pattern rather than a pair, and it is why the sentence above should be read as "or it does not move" being the alternative to *moving*, not to *bumping*.

The `field/` and `tone/` extraction is the largest single piece of pre-merge work in the PR plan, and it is why the foundation PR lands before any plate PR: twelve private copies of value noise is twelve places for a golden to drift.

### 7.3 Plate — Hilbert tapestry (`PLATE_VERSION` 2)

The whole file, byte by byte, folded onto a square so that file locality becomes 2-D locality — the classic byteplot made truthful to structure. `Tier::Bytes`, `FurnitureMode::Band`, `CostClass::Fast` (2.7–7.5 s at 2048², measured; unoptimised).

This is the one plate that was built, rejected and rescued rather than designed once. The v1 specification is preserved below where it survived — the Hilbert order, the streaming merge, the exact integer cell entropy — and replaced where it did not. `PLATE_VERSION` is **2**: every pixel moved.

#### 7.3.1 Hilbert order and cell geometry

`k = clamp(⌈log2(max(file_size, 1)) / 2⌉, 6, 11)` → a `2^k × 2^k` grid of `N = 4^k` cells (4,096 … 4,194,304). The grid maps to the canvas content square with nearest-edge alignment (cells are square). With furniture on, the content square has side `0.90 × size`, horizontally centred and vertically filling the top `0.90·size` region exactly; with furniture off, side `0.97 × size`, canvas-centred.

**Cell ranges are proportional, not truncating.** Cell `c` covers file offsets `[⌊c·file_size/N⌋, ⌊(c+1)·file_size/N⌋)`, widened to at least one byte:

```
start(c) = min(file_size − 1, ⌊c · file_size / N⌋)          // u128 intermediate
end(c)   = max(start(c) + 1, ⌊(c+1) · file_size / N⌋)       // clamped to file_size
```

This replaces v1's `B = ⌈file_size / N⌉`, `[c·B, (c+1)·B)`, and it is **the single largest improvement in the plate**. Because `4^k` is the next power of four *above* the file size, v1's file ran out partway along the curve and the tail rendered as background — and on a Hilbert curve a tail is not a margin, it is a solid L-shaped void with a staircase edge, measured at 25.5% of the canvas for `ls`, 27.6% for `bat` and **57.1% for `kernel32`**. No colour model survives that. The proportional map is the same byteplot, nearest-neighbour resampled instead of truncated: still monotone, still gap-free, still exact, and every cell holds bytes on every input.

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

Property tests (§11.8): bijectivity for k ≤ 11; adjacency (consecutive d differ by exactly 1 in exactly one coordinate); quadrant locality (indices `[q·4^(k−1), (q+1)·4^(k−1))` stay within one quadrant).

#### 7.3.2 File-offset addressing (rationale)

The tapestry addresses **raw file offsets**, not VAs. Every byte of the file exists at exactly one offset, so the map is total and gap-free; VA space has holes, aliasing, and BSS ranges with no bytes at all, which would force arbitrary invention. Consequence: VA-native overlays translate VA→offset via §4.8's `AddressMap`; ranges with no file backing (BSS) are simply not drawn. This is why the tapestry is the default plate (§7.1) and the only one guaranteed to render anything on any input.

#### 7.3.3 Streaming per-cell merge

Cells in Hilbert-index order are cells in file-offset order, so one coordinated sweep over the `ClassMap` runs, the `EntropyCurve` windows, the `ValueCurve` windows, the `CodeTexture` spans and the function ranges computes per-cell aggregates in **O(1) state per cell**: monotone cursors, one per source, advanced together. Per cell the sweep emits the **driver record**, not a colour:

```
majority class, class mixture (share of the majority), enclosing-class id,
log2 run length of the run covering the cell's midpoint, distance in cells to
the nearest run boundary, entropy mean (§7.3.4), value-curve mean and mad2,
span instruction density and length variance, owning function (§7.3.5) with its
instr_count / cyclomatic / branch density / loop depth / dominant opclass,
reloc bucket density
```

The dominant opclass is in the record because the plate draws it: it is §7.4.2's
16-entry tint table, v1's one hue modulation, and it survives into v2 as a bounded
rotation of the owning function's cells (§7.3.9). An earlier draft of this list
omitted it while §7.3.5 kept drawing it, which is the kind of gap a reader finds by
diffing the code against the record rather than by reading either.

Majority class = argmax of the 13-counter tally, ties → lower class index. Separating drivers from colour is what makes §7.3.6's resampling possible and what keeps the colour stack memoizable over a finite key space.

#### 7.3.4 Cell entropy (Features-only, invariant B1)

Cell entropy is an **exact integer coverage-weighted mean** over `EntropyCurve` windows — no raw bytes, no per-cell histogram. Window `w` covers file bytes `[w·W, (w+1)·W)` (tail rule §3.4); for cell `c` covering `[start(c), end(c))`:

```
e_cell = round( Σ_w overlap_bytes(w, c) · values_q[w]  /  Σ_w overlap_bytes(w, c) )
         // u64 arithmetic, round-half-up — same rounding rule as §4.3
```

**The value curve is read differently, and deliberately so:** `v_cell` and `d_cell` come from **piecewise-linear interpolation between window centres**, clamped to the first and last window's values outside them, evaluated at the cell's own midpoint offset. The rule is `v(o) = lerp(values[i], values[i+1], (o − c_i)/(c_{i+1} − c_i))` where `c_i = (i + 0.5)·W_v` is window `i`'s centre and `i` is the window whose centre is the greatest not exceeding `o`; the arithmetic is `f64` on integers with no transcendental.

Two rules for two different jobs, and the difference is not an oversight. The entropy rule is a coverage-weighted *mean* because `Section::entropy_q` is defined that way and `finalize()` verifies the two agree (§3.9) — a second reading would be a second answer to a question the schema already answers. The value curve has no such consumer, and at the scales that matter the mean is the wrong reading: on `ls`, `W_v` is 16 bytes while a cell holds under a byte, so ~21 consecutive cells share one window and a coverage-weighted mean makes them a piecewise-constant plateau — which, on the Hilbert curve, is a 4×4-ish block of identical driver values — while interpolation makes them a ramp. §7.3.6's bilinear resampling smooths *within* a cell and cannot restore a ramp across a plateau. **The measured +31%/+13% median-σ gain (§3.4.1) was obtained with the interpolated read**, so specifying the mean here would have quietly invalidated the number that justified adding the field. Either way the computation is exact, deterministic, and derived entirely from the sidecar — `render --features foo.json` with no binary present is byte-identical to rendering from the binary. A property test holds this cursor equal to the schema's own `EntropyCurve::mean_q`, so the tapestry and `Section::entropy_q` cannot come apart.

#### 7.3.5 Cell colour: class chooses a ramp, measurement chooses the position

v1 gave each class one flat anchor and modulated it by entropy. That is the flat-picture failure in one sentence. v2:

**1. Each of the 13 classes owns a two-stop Oklch ramp**, the widest spanning **0.79 L** (`Code`, 0.115 → 0.905) and the thirteen together reaching **0.945** of the lightness axis (`ZeroRun`'s 0.030 floor to `HighEntropy`'s 0.975 ceiling) — against v1's anchors, which all sat at L 0.47–0.80 (one mid-tone, thirteen times). *(Earlier revisions of this line said "up to 0.89 L", transcribed from `PROTO-12.md`; the shipped table is byte-identical to the prototype's, so the table is right and the number was wrong at its source. Widening a ramp to reach 0.89 would invalidate every figure in §7.3.9 and §11.11.2 for nothing.)* Hue discipline is §7.3.9's. Chroma rides a second driver and falls off as `√(4L(1−L))`, so it survives into the shadows instead of being eaten by the gamut mapper.

**2. Position on the ramp comes from a per-class recipe** over the driver record: stretched window entropy, `log2` run length, class mixture, run-boundary proximity, per-span instruction density and length variance, per-function `instr_count`/`cyclomatic`/branch density/`loop_depth_max`, reloc density, and — new at `FEATURES_FORMAT_VERSION` 2 — **value-curve mean and deviation**, which carry the finest band. The recipes are normative per class and live in one table; they are the plate's art direction and its `PLATE_VERSION`.

**3. Tone is σ-standardised per class**, mean → 0.39 with ±1.85 σ mapped to the ramp ends, so every class spends its whole ramp. Two failures on the way are part of the specification because both are re-inventable: a **percentile** stretch (p1.5/p98.5) shatters the plate, because the distributions are bimodal (owned vs unowned code, inside vs outside a texture span) and clipping slams both modes into the ends; and without a **floor on the standardised span**, a class whose tone barely varies has its noise amplified to full range. A `t^0.82` shadow lift replaces a smoothstep, which has zero derivative at both ends and was crushing 11.7% of the plate below RGB 8.

**4. Class identity is earned by feature size.** Attributing specks back to their bytes found that 72% of the bright specks in `ls`'s code field were **single-cell `Data` runs**, 46% of every `ImportStub` cell was a speck, and 68% of the dark specks were short `ZeroRun` alignment gaps — runs of 1–16 bytes, which at 3.6 px per cell carry no shape, only dirt. So every cell blends between its own class ramp and its **locally enclosing class** (majority over ±90 cells of the curve) by `log2(run length)`: full identity past ~512 bytes, none below ~24. A 16-byte island reads as a tonal inflection of its surroundings; a 16 KB region reads as a region. Nothing is hidden — the tone still moves. (The first attempt blended toward a single *global* neutral, which fixed the code field and wrecked the string block: a 4-byte run inside a teal string region got a warm neutral and became a white speck. The blend target must be local.)

**5. A gradient along the curve is noise in the plane**, and this is structural rather than a tuning failure: **cells adjacent on the Hilbert curve are adjacent in the plane, but cells adjacent in the plane are frequently thousands of cells apart on the curve.** Any signal that turns over within a few hundred cells is therefore high-frequency 2-D noise however smooth it is in file order — a per-run `sin(π·phase)` "thread shading" renders as literal salt-and-pepper. For the same reason a box blur **along the curve index** is a trap: a 1-D curve neighbourhood is a union of Hilbert sub-squares, so a long blur paints power-of-two-aligned blocks that look like a corrupted JPEG. Smoothing is an **isotropic blur on the grid** at two radii, plus a long curve-space term at low weight, plus an unsharp mask against the soft blur to keep acutance.

**Cell ownership** (the rule the seams of §7.3.7 and any per-function driver share): for each cell, the candidates are the functions covering at least one of the cell's bytes (via ranges→offset translation, §4.8) **plus a synthetic no-owner candidate** accruing every byte covered by no function. The winner is the candidate with the most bytes; a tie among functions resolves to the lower function index; a tie between a function and no-owner resolves to the function. Ownership is a total partition, so every grid edge has a well-defined boundary status. At one byte per cell — any file over ~4 MiB — a function ending mid-cell against padding produces such a tie at roughly half of all function boundaries, so the rule is load-bearing rather than pedantic.

#### 7.3.6 Resampling: continuous quantities interpolate, regions do not

The renderer does not average finished colours over a cell's pixels. It stores the driver record per cell and, **per pixel**, takes **tone and chroma bilinearly** between cell centres while taking **class nearest-neighbour**, with the sample position dithered by ~0.3 of a cell from the plate's `"grain"` layer noise. Continuous quantities are interpolated because they are continuous; region borders stay crisp because they are borders; and every cell edge — including the Hilbert quadrant seams, which v1 rendered as visible rectangles — is ragged rather than ruled. A ±3% aperiodic pixel grain over the top unifies the surface; its period is unrelated to the cell lattice so it cannot beat against it.

The two-scale cosine ripple on file offset (64 and 4096 bytes) that supplied v2's finest weave in the prototype is **removed**: it is real structure (binaries are aligned data) but it is not a measurement, and `bytes.value_curve` now occupies that band with one. This is the §7.2.1 corollary applied to the plate that motivated it.

#### 7.3.7 Overlays: three off, one kept

- **Function outlines: off.** 512 white 1 px accent hairlines over the code region read as scratches. What they carried is drawn *in* the field instead, as a one-cell darkening at every function boundary (weight 0.22) — the leading in a stained-glass window rather than a pen line over a painting. It reads as cellular structure and it is what makes the code region legible as "where things are".
- **Import constellation glyphs: off**, and **import labels: off** — one finding, not two. Twenty-four stroked labels and their glyphs scattered over the field were the second-loudest piece of noise on the plate, after the outlines. (`PROTO-12.md` reports the pair together; an earlier draft of this section split them into two bullets and left the glyphs' half of the sentence empty.)
- **Entry marker: kept.** One small ring-and-crosshair at the entry point's cell — the only mark on the plate that points at a single byte. Drawn only when `format != Raw` **and** `entry_va != 0`; a shared object has `e_entry = 0`, and without the second condition the marker landed 144 MB into `libLLVM.so`, in `.comment`. **Both conditions are normative**: PR 10 shipped the gate that way and recorded the second one as a deviation, because the pre-rewrite §7.3.7 required only the first; this section adopted the code's gate, so the deviation is discharged rather than outstanding, and §4.10 states the same rule for raw salvage.

#### 7.3.8 Edge cases

Tiny files (k floor = 6; the proportional map gives every cell at least one byte, and cells simply repeat bytes when `file_size < N`); empty `code` tier (no seams, no per-function drivers — a pure Tier 1 tapestry, still a complete artwork); overlay bytes render as class 12 (they are real file bytes); raw salvage renders with the reduced class set and no entry marker; files > 4 GiB are in scope for the map (`u128` intermediates) and out of scope for the render caps only in that cells stop resolving individual bytes.

#### 7.3.9 Palette discipline and compositing order

Hues are **designed offsets from the family's own `Code` hue** rather than the thirteen scattered anchors of §7.4.2's first cut: everything structural sits within ±40° of the family hue, strings sit at the complement (+152°) at half chroma as a deliberate cool counterpoint, and `HighEntropy` keeps the family signal hue as the one luminous accent. Family selection is sketch lane 0; hue nudge lane 1; grain intensity lane 5; the `"palette"` layer seed perturbs chroma within ±0.01 C.

**The discipline binds the hue that is *drawn*, not the offsets in the table, and two terms rotate a cell away from its offset.** A class's ramp warms toward the family's own signal hue with the square of ramp position — §7.4.3's entropy ramp, applied per class rather than once — and the owning function's dominant opclass adds §7.4.2's tint at 28% (a reach of −20.2°…+24.1°). Both are measurements and both stay, but *unbounded* they break the sentence above rather than implementing it: measured over the eight families and the whole reachable range, `Relocation` drew 113.9° from the family hue, `Code` 108.8° and `Data` 97.7°, and two committed fixtures already drew 73.6° — every family breached, because `Relocation`'s designed offset is −40° and any rotation at all takes it past. So each class carries a **hue budget of 40°** measured from its anchor — the family hue for the nine structural classes, its own offset for the strings and the two accents, and no bound for `HighEntropy`, whose ramp *is* family hue → signal hue. The tint spends from that budget first, because it identifies a region; the warm drift is *scaled* into what is left, because it shades one, and scaling rather than clipping is what keeps the hue monotone in ramp position instead of freezing a far-signal family's highlights into a constant-hue band (§7.2.1 corollary 2). A plate asserting this on its ramp table rather than on its rendered hue is asserting nothing: that is how the breach shipped in the first place.

Compositing order: 1. background fill → 2. cell field (class ramp × standardised tone × chroma × identity blend × grain) → 3. function-boundary seams → 4. entry marker → 5. furniture band (if enabled). Any reordering is a `PLATE_VERSION` bump.

**Measured, v1 → the rescue prototype → the shipped plate**, luminance over the content region in 16 px blocks: `ls` median σ 1.96 → 10.29 → **13.38**, flat fraction (σ < 4) 61.2% → 5.9% → **9.7%**; `kernel32` 0.00 → 19.09 → **20.99**, 68.3% → 5.8% → **8.8%**; `bat` 0.85 → 18.82 → **17.78**, 63.8% → 1.6% → **7.9%**. Local texture up 5–20× on v1.

The third column is `bytes.value_curve` in place of the prototype's alignment ripple (§7.3.6), and the two directions in it are one finding, measured by mutation: restoring the ripple and disabling the band reproduces the prototype's figures to within 0.3 points of `F` on all three subjects, so the whole difference is that swap. **Retiring decoration for data raises median σ and also raises the flat fraction**, because the ripple was a function of file offset alone and lifted σ in regions whose bytes do not vary. Attributing each flat block back through the curve says so directly: the blocks that went flat are relocation tables, symbol tables, headers and uniform `Data` — median σ ~10 → ~0.8 — while padding is unmoved (`ZeroRun` flat blocks 426 against the prototype's 428 on `ls`). That is §7.2.1 corollary 1 being paid for rather than admired, and the plate's `F` should be read as "how much of this picture is showing something that does not vary". The earlier claim here that the residual flat fraction is "almost all `ZeroRun`" held for the prototype's `kernel32` (84% of its flat blocks) and does not hold now: `ZeroRun` is 52% of `kernel32`'s flat blocks and 28% of `ls`'s.

**Authored:** none beyond the palette. The composition is the file.
**Bandwidth:** a *map*. Every byte of the file reaches the page, at `file_size / 4^k` bytes per cell (1 byte for files under 4 MiB, 35 for a 144 MB library); every function's extent reaches it as seams; the finest measured band is 16-byte windows. Nothing is aggregated away except by the cell size the canvas can hold.
**Caps:** cells ≤ 4^11; no other render dimension scales with input size. Reported as `tapestry_cells`, which binds on any input over 4 MiB — the one cap in the tree that ordinary subjects reach.
**Seeds:** `"grain"`, `"palette"`.

### 7.4 Shared render layers

#### 7.4.1 Stroke font

An embedded stroke font, rendered as stroked paths through tiny-skia. **All text is paths**: no font rasterizer, no platform font stack, no hinting variance — text is exactly as deterministic as any other geometry, and posters scale cleanly.

The font that ships is an **original single-stroke font in the Hershey simplex idiom**, not Hershey's own data — a knowing departure from this section as first written, recorded in full at **§2.4.3** along with why it was reviewed and kept. Coverage is printable ASCII plus printable Latin-1 (191 glyphs), which is exactly the repertoire §7.4.4's transliteration emits; the accented letters are composed from an ASCII base plus a diacritic. Glyph metrics, the flattening rule for the arcs, and the coverage equality are all test-pinned.

**The broad-nib sweep** is a foundation addition the manuscript plate needs and any plate may use (§7.11): a nib is a line segment of fixed length held at a fixed angle, and sweeping it along a polyline segment leaves a parallelogram, so the union of those parallelograms over a glyph's polyline is exactly the pen's track. It is a *renderer* for the same skeletons, not a second font — one text repertoire, one transliteration, two ways of putting it down. Two rules are normative because both were found the hard way: a glyph's entry and exit serifs must be drawn **near-perpendicular to the nib** (parallel to it they are hairlines and invisible), and a nib-swept letter is **filled twice** — once with a nib widened by twice the outline in the outline colour, once at true width in the fill — never stroked, because stroking a nib track outlines every internal parallelogram and corrugates the letter.

#### 7.4.2 Palettes and colour machinery

Per §7.2.5, palette selection is a plate's own business; what lives here is the machinery every plate's colour goes through, and it is where the determinism lives.

**The eight families** (working names *verdigris, oxide, aurora, mica, ember, tidal, gilt, nocturne*) remain in the foundation as the tapestry's palette and the standing offer to any plate wanting a family choice. Each defines: 4 near-black background variants, 13 byte-class anchors, 13 `SectionKind` anchors, a 2-stop entropy ramp (§7.4.3), a 16-entry opclass tint table, and an accent. Family selection is lane 0; hue nudge ±6° is lane 1; the `"palette"` layer seed perturbs chroma by bounded ±0.01 C.

Oklch→sRGB conversion goes through `palette` 0.7 built as `default-features = false, features = ["libm"]` — the exact form matters, because palette's libm code paths compile only when its `std` feature is off (§2.3) — so every transcendental in colour math uses the pure-Rust `libm` crate (§10.11).

**Gamut mapping is normative, because it is output-defining.** Convert **unclamped** (`palette`'s `FromColor` is defined as `from_color_unclamped(..).clamp()`, so using it would silently per-channel-clip and the question could never be asked), test the three channels against `[0, 1]` with a `1e-9` tolerance, and for a colour outside, **reduce chroma** — never clip channels — by a **fixed 12-step bisection** on a chroma scale factor, then quantize with `round(x × 255)`. Fixed steps, not convergence: §10 mechanism 4. Chroma reduction rather than clipping because clipping trades hue for saturation, and an art-directed palette that says "this family's hue" must keep the hue: measured, the mapper holds hue to within 0.3° and lightness to within 0.001. Sediment's Michel-Lévy colours take the same rule from the other direction — out-of-gamut interference colours desaturate toward the white point, and that single line is the difference between a mineral and an oil slick.

**Every palette, authored or computed, is held to the gamut.** A test asserts that every anchor of every family and every authored palette in `plates/*/` stays inside sRGB at all 25 hue nudges lane 1 can produce and at the chroma perturbation's bound. Print proofs are per plate, at 2048², signed off before that plate's goldens are cut.

#### 7.4.3 Entropy ramp

Per family, a two-stop Oklch ramp: low stop (muted: L ≈ 0.55, C ≈ 0.04, family hue) → high stop (hot: L ≈ 0.75, C ≈ 0.14, family-specific signal hue). Mix weight `(e_q/4096)^1.6` — the exponent biases visual emphasis toward genuinely high-entropy regions instead of washing everything amber.

One caveat the tapestry rescue measured and every consumer should know: **the mapping was flatter than the data.** `(e_q/4096)^1.6` on real material uses the middle third of the ramp — `ls` runs p10 1114 → p90 2870 out of 4096 — so a plate that wants the ramp's full range must *stretch entropy against its own distribution first* (the tapestry standardises per class; cartography stretches 1.75× about its own middle; sediment detrends against a moving average). Entropy was never the flat signal; the mapping was.

#### 7.4.4 PNG encoding

- `png` crate, RGBA8, **fixed filter** (Paeth on every row; adaptive filtering disabled), fixed compression level. Encoder behavior is additionally pinned by the committed lockfile.
- **No `tIME` chunk, ever** (wall-clock hole; §2.4).
- `tEXt` chunks in this fixed order:
  1. `exeviz:tool_version` 2. `exeviz:analysis_version` 3. `exeviz:normalization_version` 4. `exeviz:features_format_version` 5. `exeviz:foundation_version` 6. `exeviz:plate` 7. `exeviz:plate_version` 8. `exeviz:fingerprint` 9. `exeviz:fingerprint_kind` 10. `exeviz:input` 11. `exeviz:caps` (present only when a render cap bound; value is a comma-separated list of the cap names from §12.3, in that table's order)
- The score plate appends **four** more: 12. `exeviz:score_version` 13. `exeviz:treatment` 14. `exeviz:orchestration` 15. `exeviz:score_digest`. **All four land with PR 25 rather than with the plate** (PR plan: "the six stamps in both artifacts"), and the forward reference is marked here rather than left for a reader to discover: PR 24 ships a page whose `tEXt` stops at key 11. Three of the four are facts about the page alone and could have shipped with it; the fourth is a hash of a model form PR 25 introduces, and splitting the set would buy two provenance re-cuts and a `verify` that reads a key its counterpart does not write. `exeviz verify` compares **six** stamps (§13.8) — these four plus `exeviz:tool_version` and `exeviz:fingerprint`, which every plate already writes at slots 1 and 8 — and it compares and reports them **in this chunk order**, so there is one order for the six strings and not three. (The prototype's `Score::stamps()` uses a different order internally; that is an implementation detail of a function whose output is a set, and the writer sorts into chunk order.)
- Producer mode adds one conditional key, 16. `exeviz:soundfont_sha256`, present only when an instrument was chosen by *name* rather than by number (§13.1); when present in either artifact it is compared too, making the comparison seven stamps for those renders.
- `tEXt` is Latin-1 by specification. Filenames are **transliterated deterministically**: scalars in the **printable** Latin-1 repertoire — `U+0020..=U+007E` and `U+00A0..=U+00FF` — pass through; all others become `?` (§2.4.4). We chose transliteration over the `iTXt` (UTF-8) chunk deliberately: one text-encoding rule in the file instead of two, and every consumer handles `tEXt`. The same transliteration feeds every plate's caption text, so metadata and artwork always agree — true *by construction*, because the emitted repertoire and the stroke font's coverage are the same 191 scalars, asserted in both directions.

The per-plate `exeviz:caps` key replaces v1's `exeviz:chords_capped` and `exeviz:sections_merged`: with thirteen plates, a key per cap per plate would be unmanageable, and a single ordered list is both smaller and easier to assert in a golden.

tiny-skia note: compositing uses premultiplied alpha; its `demultiply` conversion is IEEE-754 f64 arithmetic, which is exactly specified and bit-reproducible, with no transcendental involved. The one compositing choice that is *not* free: `BlendMode::ColorDodge` and `BlendMode::ColorBurn` are the only tiny-skia paths that touch the approximate `recip_fast`, which differs between SSE, NEON and scalar builds, so **plates must not use them** (§2.3, §10.11); a source scan in `scripts/lint-wall.sh` enforces it. Every other mode is bit-identical across the three triples. Several plates sidestep the question entirely by writing RGB bytes straight into the pixmap (loom, marbling, murmuration, interference), which is permitted and is the reason those plates' shading is specified in linear light with one sRGB encode at the end.

#### 7.4.5 Poster furniture

`FurnitureMode` (§7.1) decides what `--no-furniture` means for a given plate, because thirteen plates do not agree about captions and pretending they do would mean either a band over a full-bleed marbled sheet or a flag that silently does nothing.

**`Band`** — the shared band, unchanged from v1 and used by `tapestry` alone. Plate content occupies the top `0.90·size`; the band occupies exactly `[0.90·size, size]`, separated by a hairline rule; the 0.90 constant is normative because the plate's content geometry is derived from it (§7.3.1). Contents, left to right, all stroke-font paths: transliterated filename; format/arch/size line (`ELF64 x86_64 · 5,242,880 bytes`); mini section table (top 8 by vsize: name, kind glyph, perms, vsize); fingerprint (first 32 hex chars, `S`/`B` kind tag, normalization version); plate id + version; tool version. For raw-salvage renders the format/arch line reads `RAW · <size> bytes` and the section table is replaced by `raw salvage — no container`. Default **on**; `--no-furniture` is the full-bleed escape.

**`Integral`** — the plate draws its own caption inside its own idiom, because a poster band under an engraved sky is a caption under a caption: `orrery` and `cartography` set a cartouche in open water/sky, `manuscript` sets a colophon in the lower margin, `score` sets a title block, opus line and plate number where an engraver puts them, `girih` carries an inscription band in the border, and `specimen` sets a caption and hairline rule at the foot of the sheet, as its prototype already does (§7.5). Contents must cover at least what the shared band carries — filename, format/arch/size, fingerprint prefix, plate id and version, tool version — in the plate's own typography. Default **on**; `--no-furniture` suppresses it.

**`None`** — `interference`, `sediment`, `loom`, `marbling`, `murmuration`, `astrograph`. These are full-bleed objects: a starling photograph does not have a caption band, and a marbled sheet with one is a marbled sheet someone printed a receipt on. `--no-furniture` is a documented no-op, and `exeviz plates` marks these plates so that the no-op is discoverable rather than surprising. Their provenance lives in the PNG `tEXt` chunks, which is where a program looks anyway.

### 7.5 Plate — specimen (`PLATE_VERSION` 1)

The call graph grown as an organism and drawn as a Haeckel plate. `Tier::Code`, `FurnitureMode::Integral`, `CostClass::Medium`. Ground: sepia ink on warm paper.

The furniture mode is `Integral` because the prototype already draws one: a caption and a hairline rule at the foot of the plate, the width of the caption plus air. That is the Haeckel convention and it is better than a poster band, so it is specified here rather than contradicted — it carries the filename, the format/arch/size line, the fingerprint prefix, the plate id and version and the tool version, set in the plate's own small caps, and `--no-furniture` suppresses it.

**What the data actually is, and why it forced the design.** A static call graph is not a tree. Measured:

| | functions | components | singletons | entry component |
|---|---|---|---|---|
| `ls` | 327 | 197 | 186 | 1 |
| `kernel32.dll` | 2,796 | 2,621 | 2,556 | 24 |
| `bat` | 4,265 | 2,110 | 1,861 | 1 |

It is **one modest tree plus dust**, and for ELF binaries the entry point calls nothing resolvable at all (`_start` reaches `main` indirectly through `__libc_start_main`). "Grow from the entry point" is a fiction unless the other 95% is dealt with deliberately: hanging the dust off a virtual centre makes a sunburst of 200 identical spokes, and grafting by nearest address makes one bloated limb and ten bald threads because the biggest component covers most of the address space.

**The growth process.**

**Half of what is on the sheet is a reflection of the other half.** The body is grown into one half-plane and mirrored (see *Authored* below): every function is grown exactly once and drawn twice, at reflected positions, and the only thing that differs between the two halves is the fine detail — filaments, barbs, blossom jitter — redrawn from a second noise salt. A reader looking for a component on the left and finding it again on the right is seeing the plate's symmetry group, not two data points. Say it here rather than only in the *Authored* list, because it is the first thing a viewer notices and the last thing they should have to measure.

1. **Skeleton.** Breadth-first from the entry function over `call_edges` (function→function only), heaviest call first, yielding a spanning forest.
2. **Limbs.** The 11 largest components become primary limbs seated on a central capsule, laid out heaviest-first from the **low edge** of the growth wedge so the mass grades from a crown down to fine tendrils. (Organ-pipe ordering puts the heaviest limb at the wedge's centre — due east — and the mirror makes a dumbbell.)
3. **Grafting.** Every remaining component is folded onto a limb: orphans sorted by `entry_va` and cut into 11 **equal-count contiguous slices**, one per limb, position within a slice mapping monotonically from limb base to tip. So **a limb is a region of the binary** and file neighbours stay neighbours on the organism. This is the third grafting rule tried and the only one that worked.
4. **De-comb.** No axis carries more than 5 laterals; surplus children are pushed onto their own heaviest siblings, address order preserved. This is what turns a 60-callee function from a comb into a branching twig. Children seat **along** the parent's stem, not at its tip (a node with 200 callees seated at the tip is a 200-ray starburst), and off-axis branches seat low while on-axis branches seat high, which keeps them from crossing.

**Per-segment geometry.**

| drives | from |
|---|---|
| length | `instr_count` (√, p95-normalised) × depth decay 0.905 × seat taper × body-plan lobe |
| girth | subtree weight ^0.40, scaled by `callers_in` |
| lateral bow | `cyclomatic` |
| ripple along the spine | `loop_depth_max` (amplitude and frequency) |
| terminal crozier | strongly-connected-component size and self-recursion, gated on segment length |
| barbs along the stem | `branch_count` |
| wedge share | subtree weight ^0.55, mixed 30% with an equal share |
| seat on the parent stem | angular deviation from the parent axis |

**Terminal heads.** The sixteen `opclass_mix` counts fold into eight harmonics of a polar radius profile, so a head's silhouette is its instruction mixture; the argmax picks a habit (needle for arith/logic/shift/muldiv, droop for mov/stack, fork-of-forks for branch/jump/call, rosette with spore tips for SIMD/crypto/system, club for ret/nop/other), and mixture entropy sets how wide the head opens. The prototype's own verdict was that the heads are less differentiated than the code implies — most x86 is `mov`-dominant, so most heads are droops, and the harmonic differences are invisible at plate size. Three v1 corrections, together: **head count down** (the top ~12% of tips by `instr_count` flower, from 20%), **head size up** in proportion, and **harmonic amplitude doubled**. A visible difference between an arithmetic-heavy leaf and a memory-heavy leaf is the whole point of the mechanism.

**Those three numbers were provisional and PR 17 settled them by render.** The acceptance was a rendered sweep of three head fractions (20%, 12%, 8%) at matched ink, the middle one chosen unless a render said otherwise. **It did not: 12% froze.** Two things the sweep decided that the arithmetic could not:

- *"Head size up in proportion" means the head's **area**, not its radius* — the reading that keeps the ink matched. Both readings are in the code as `HeadSize::Area` and `HeadSize::Length` so that the rejected one can be rendered rather than described, and the comparison that decides between them has to be the rendered one: `Σ (radius/gauge)²` is invariant under the area rule *by construction* (the count falls as `f`, `radius²` rises as `1/f`), so its 2.1%-against-155.3% is an identity of the two definitions and not evidence. Rendered, as a percentage of the content region at 2048² across 20 / 12 / 8%: **area** 9.404 / 8.261 / 7.117 on `ls`, 14.202 / 14.698 / 14.444 on `kernel32`, 17.962 / 17.737 / 17.354 on `bat`; **length** 9.404 / 7.571 / 5.891, 14.202 / 14.629 / 14.138, 17.962 / 18.904 / 19.114. The area rule is flatter on `ls` (32% spread against 60%) and on `bat` (3.5% against 6.4%) and level on `kernel32` (3.5% against 3.5%). It is the better of the two by measurement and by a margin worth stating honestly: on the dense subjects, not by much.
- *The doubled harmonic amplitude is chosen on the **clamp rate**, not on a maximum.* Two `mov`-dominant heads that differ only in their secondary class — §7.5's own hard case — differ over 0.00% / 58.86% / 71.95% / 67.09% of their rendered ink at amplitudes 0 / 0.44 / 0.88 / 1.32. It is tempting to read the third figure as a peak and **that reading does not survive**: on a finer grid the curve is a plateau over roughly 0.77–1.10 whose argmax is 0.99, the seed noise across five dart ids exceeds the 4.9-point fall past it, and on two of four sibling `mov`-dominant pairs the doubling is *worse* than the prototype's 0.44 (Call/Nop 55.66 → 48.12, Shift/SimdInt 40.46 → 38.63). What does hold over the family is the profile's `[0.12, 2.4]` **clamp**, which is a deterministic property of the shape rather than an image statistic: at 0.88 it flattens 9.4–13.6% of the turn and at 1.32 it flattens 31.4–40.7%, on all four pairs. A clamped lobe is a flat spot on the silhouette, so the low end of the plateau is the right end, and that is why 0.88 ships.

**Filaments** are placed under a **collision constraint**, not scattered: a fixed-count dart-throwing sequence — **32 darts per tip**, each rejected if it lands within **0.6 gauge units** of an accepted dart (the gauge being the mark scale the segment lengths already use, §7.2.3 — measured as the organism's mean tip spacing, `extent·√(π/2T)`, clamped to a legibility band), accepted otherwise, with the sequence drawn from indexed noise so it cannot depend on iteration order. What is *not* negotiable is that the count is fixed and the rejection test is a distance, because a convergence loop or an adaptive count would break §10 mechanism 4. **Both numbers were provisional and PR 17's sweep kept both**: 0.6 gauge admits 12 of 32 darts on a plate-scale head against 26 at 0.09, and at 0.09 a head carries visibly doubled filaments while at 0.6 every one is separately legible. The **count** was settled by eye on the sweep's crops rather than by a statistic, and this document says so rather than inventing one: at the shipped separation the same head keeps 9, 12 and 21 filaments at 16, 32 and 64 darts, so 64 is not "the same head for more throws" — it is 75% more ink — and 16 is a spray of nine. Thirty-two is the count where a head reads as a head and the paper still shows between its hairs. No test constrains it; every filament test parametrises over it. One thing the sweep added: at the prototype's 0.44 px floor a filament is a sub-pixel hair and thirty of them are grey mist, so the pen has a floor of **0.80 px** at the reference canvas — "fewer, heavier, more deliberate filaments" is two changes and the collision constraint is one of them. Without it, hundreds of overlapping ivory filaments saturate into a felt-like band and the plate reads soft where it should read engraved. A single **global ink budget** caps total filament count over the tips the body actually grew — the count must come from the grown body, never from `callees_out == 0` on the features, which after grafting is the wrong number and drew half a million filaments into `bat`.

**Symbionts.** Imports grouped by library, capped at 210 by call volume, seated on the organism's **own measured outline** (not a circle) in per-library arcs and clumped into tufts. Form family is a hash of the library name — plume, polyp, ray, crozier — so `libc.so.6` grows the same colony wherever it appears; size from `call_count`. Suppressed wherever the body has no outline, so nothing floats detached. Uncapped, `kernel32`'s 932 symbols fuse into a continuous contour and the specimen looks bagged.

**Capsule.** The centre carries the container: one strut per section weighted by `vsize`, and the entropy curve read round as a rosette. Struts must **not** converge on the centre: any ringed disc with a bright convergent middle becomes an eye, and the eye is then the only thing anyone looks at.

**Fit.** The drawn extent — spines plus the space each head will claim — is measured, and the whole organism scaled and re-centred into the plate window. Without it one deep chain walks the crown off the top edge.

**Rejected and not to be re-tried:** weight-proportional wedges (186 singleton components at 0.1° each and one at 300°); full 360° growth (faithful to lopsided data and permanently lopsided); translucent membranes webbed between sibling branches (they read as scanning smudges); recursion as a helix along the whole segment (thousands of cyclic functions fill the plate with tangled wire); colouring by call depth (one middling tone everywhere — girth is the right variable).

**Authored:** bilateral symmetry (the body is grown into one half-plane and mirrored, with fine detail — filaments, barbs, blossom jitter — redrawn from a different noise salt so the halves answer rather than copy each other); the 11-limb count; the wedge layout; the single ground. The Haeckel lineage is exactly this: he drew the symmetry a real specimen only approximates. The data-driven successor — pairing components of similar weight at mirrored bearings — is v2.
**Sparse subjects:** `ls` is a sparse dandelion and reads as one; the fit rule enlarges it, and the capsule, entropy rosette and symbiont colonies carry the frame.
**Bandwidth:** a *map*. Every function is a segment up to the cap, every import a symbiont up to 210, every section a strut.
**Caps:** 8,192 segments by (`instr_count` desc, `entry_va` asc); functions past the cap **contribute their subtree weight to the segment that would have carried them** rather than vanishing, so mass is conserved when detail is not. 210 symbionts. Reported as `specimen_segments`, `specimen_symbionts` in `exeviz:caps`.
**Seeds:** `"growth"`, `"filament"`, `"paper"`, `"symbiont"`.

### 7.6 Plate — interference (`PLATE_VERSION` 1)

Functions as a coherent wave source; the summed field rendered as caustics. `Tier::Code`, `FurnitureMode::None`, `CostClass::Slow` (~30 s at 2048² on six threads; **19.2–22.9 s** measured end to end on the merged plate, six bands, release, on PR 22's machine, which is not §12.1's documented reference hardware and is the faster of the two — its *single-band* field sum at 2048² on `ls` is 79.3 s. The class stays `Slow` rather than moving to `Medium` for sediment's reason: the number is hardware-dependent, the golden harness runs in `[profile.test]`, and a `cost()` that changed with either would be worse than a conservative one).

The plate sums a complex scalar field over the canvas and renders its magnitude:

```
psi(x) = Σ_i  A_i · G_i(x) · exp( i·( k_i·|x − p_i| + φ_i ) ) / (|x − p_i| + r₀)
```

**Emitters are address samples, not functions.** This is the single decision the plate turns on. One emitter per function makes the array's density the *subject's* rather than the plate's, and PR 22 measured what that costs at the shipped constants (§11.8.1 rule 4). Instead the virtual address range is sampled uniformly at **3,000 points**; each sample inherits the properties of the function owning that address, and samples falling in gaps between functions are dropped. Spacing along the source curve comes out at **0.34–0.43 of a wavelength** on the three subjects — 2.08, 2.49 and 2.70 px against a 6.15–6.25 px wavelength on `kernel32`, `bat` and `ls`, where the round 1.4 px this line used to give is `2πR/3000` and ignores both the wobble's path length and the dropped samples — and at **0.2987–0.6927** over the whole committed corpus, which is the figure that matters: the array is *continuous on every input*, a coherent luminous filament rather than a scatter of lamps. **Only a continuous wavefront can fold, and folds are what caustics are.**

**What one emitter per function costs is not sparsity — it is that the density stops being the plate's — and this line has now been wrong about it twice.** It first read "neighbours tens of wavelengths apart, phases scrambled, the sum a Gaussian random field, which is to say laser speckle, which is to say mud". PR 22 replaced that with the three dogfood figures, which is the same mistake mirrored: §11.8.1 rule 1's clause about replacements asks for the *population*, and the population is what the finding is.

**The spacing.** One emitter per function puts neighbours **2.79 to 134.23 wavelengths** apart across the ten committed fixtures — a factor of **48.1**, over populations of 2 to 312 functions — and **0.29 to 3.60** across the three dogfood binaries (`bat` 4,265 functions, `kernel32` 2,796, `ls` 327). So "tens of wavelengths" is true of **9 of the 10 fixtures** and of **none of the three subjects this section quotes its other numbers on**, where on the largest it is *denser* than the 3,000 samples the plate takes. Neither figure is the point. **The point is that the plate's own spacing does not move**: 0.2987–0.6927 λ over the same ten fixtures and 0.3366–0.4329 over the three subjects. Uniform address sampling buys a continuous wavefront on *every* input rather than on the inputs that happen to have enough functions, which is also §7.2.3's sparse-subject rule discharged by construction.

**The phases** are not scrambled: φ is zero by design, so what varies between neighbours is the path-length term alone.

**The field is not a Gaussian random field, and the two criteria that could say so disagree** — both are reported, because a criterion chosen after seeing which way it points is not evidence. Fully developed speckle has an exponentially distributed intensity, which fixes two numbers exactly: the brightest 1% of pixels carry `(1 + ln 100)·1%` = **5.605%** of the light, and the block contrast `σ(I)/⟨I⟩` is **1**. By the tail the per-function field is *further* from speckle than the plate on every subject with a real function population — 13.84% against 6.63% on the sparse fixture, 27.21% against 10.07% on `kernel32`, 12.54% against 10.88% on `ls`, 9.81% against 8.37% on `bat`. By the contrast it is *nearer* on the sparse fixture (0.9320 against 0.9018) and on `ls` (0.9054 against 0.8487), and further on `kernel32` (0.8713 against 0.8962) and `bat` (0.8871 against 0.8976). Neither arrangement reaches either limit on any subject. What the tail is picking up is **clumping**: a ring of unevenly spaced sources throws individual rays and one hot arc, which is this section's *other* named failure and the one the amplitude low-pass exists for.

**And the cost on the picture is subject-dependent too, so the range is quoted rather than a subject.** Under the per-function arrangement `M` moves by **−80.79% to +182.91%** over seven subjects: `kernel32` −80.79%, `pe64-x86_64` −41.80%, `bat` −9.96%, `ls` −6.77%, the sparse fixture **+31.48%**, `elf64-x86_64-dyn` +84.94%, `elf64-x86_64-codegen` +182.91%. On the sparse fixture — the only committed input whose function population is comparable to `ls`'s, 312 against 327 — **the sign reverses**. `interference_corpus`'s `one_emitter_per_function_is_not_the_speckle_the_note_describes` and `the_ink_pair_has_grip_on_this_plate` re-measure all of it on every run against `Shape::PerFunction`, which ships as a live control.

| quantity | source |
|---|---|
| position | sample's VA → the placement law below |
| wavenumber `k_i` | modal instruction length from `len_hist`, mapped to 0.90–1.20 rad/px |
| amplitude `A_i` | `log(1 + callers_in)`, low-passed along the curve, hard-bounded to ±35% about unity |
| curve shape | `bytes.entropy` at the sample's file offset (via `AddressMap`) |
| phase `φ_i` | **zero** |

**Phase is zero deliberately.** Per-emitter phase from `norm_hash` is available and is exactly the definition of a speckle field: above ~0.2 of the mix it destroys the picture. The information is not lost — it enters through `len_hist` (which sets `k`), `callers_in` (amplitude) and the entropy curve (shape). Coherence is not a style here, it is the physical precondition for structure.

**Placement law.** `θ = 2π·t`, `r = R·(1 + w·tanh(s(t)/1.6)·1.6)`, with `t` the sample's position in the VA range, `s(t)` the binary's entropy curve low-passed to ~6% of the address axis and normalised mean-zero unit-RMS, `R = 0.66` of the half-canvas, `w = 0.5`. **The address space is a closed loop and the binary's entropy profile is the shape of that loop.** The caustic of a curve is the envelope of its normals: for a perfect circle that envelope collapses to a Bessel bullseye, and for a wobbled circle it opens into a web of folds and cusps filling the interior, with spread going roughly as `R·e·n²` in modulation depth and undulation count — which is why both the wobble amplitude and the low-pass width are load-bearing. Five other placement laws (Fermat spiral, phyllotaxis, radial-by-size, per-section angular lobes, and a 3-D cloud of overlapping Fresnel zone plates) were tried and all lose to the wobbled loop; the cloud is instructive, being speckle with extra steps.

Two smoothings are required, not optional. **Amplitude** must be low-passed and bounded: `callers_in` spans two orders of magnitude, and an unsmoothed hot arc on a coherent source radiates a hard bright streak straight across the plate. **The seam** must be closed: a closed loop whose signal does not close is a discontinuity, a discontinuity in a coherent source is an edge, and an edge diffracts — so the normaliser removes the linear ramp whenever the placement is closed. The same rule kills the "aberration from a cumulative sum of instruction-length deviation" idea: a cumulative sum carries a linear drift, and a linear phase ramp across an aperture is *tilt*, which slides the focus sideways and adds nothing.

`G_i` is a cardioid directivity factor pointing at the canvas centre, **never above 1.0** — past it, everything concentrates inward and the interior saturates into a flat coloured silhouette.

**Tone mapping** (the foundation `tone/` chain, first solved here): 99.9th-percentile pivot from a 4,096-bin log-magnitude histogram of the image itself, so the mapping self-tunes per binary with no per-binary constants; `asinh(a·v)/asinh(a)` at `a = 8`; a `t^2.4` shadow curve, because a Rayleigh-distributed field has a *narrow* dynamic range and asinh alone leaves everything at mid-grey; a `1 − exp(−t/0.8)` highlight rolloff, because a caustic cusp is orders of magnitude above its surroundings and a hard clip turns it into a flat white scab; and three per-channel transfer curves (near-black indigo → teal → pale gold → white). **Nodal lines** — the zero set of `Re ψ` by distance estimation `d = |Re ψ| / |∇ Re ψ|` with a Gaussian falloff, added at 1.5× modulated by local amplitude — are what turn the interior from woven fabric into lace, and are the best single cosmetic change in the plate. Histogram equalisation and local-contrast normalisation were both tried and are both off: the first is harsh and lifts empty regions into noise, the second lifts the structureless radial fur outside the form to the brightness of the subject and kills the black ground. Chromatic dispersion (three detuned wavenumbers) is implemented and off: at fringe scales that look good the three channels decorrelate and it reads as RGB noise.

Fringe scale is a Nyquist question, and it is only visible at 1:1 — every 1024² preview looked fine at `k ≈ 0.5 rad/px`, where a 2048² render reads as knitting. `k ∈ [0.90, 1.20]` puts the minimum two-source fringe at ~2.7 px, just inside Nyquist.

**Cost and determinism.** `O(pixels × emitters)` — 12.6 G inner iterations at 2048², 12.37 G measured on `ls` where 2,949 of the 3,000 samples land inside a function — kept tractable by a 16,384-entry `libm`-built cos/sin table indexed by integer wrap (no transcendental in the inner loop), 32×32 pixel tiling with the emitter loop outermost, and **six index-partitioned row bands over `std::thread::scope`** (this line said "rayon" and `exeviz-render` has no rayon dependency: §2.3 gives it to `exeviz-core` alone, and marbling set the precedent). Every pixel's sum runs in one thread in canonical VA order; `f32` `+`/`*`/`sqrt` are IEEE-exact; the shipped parameters use no RNG at all. **Summing a complex field is a reduction and reduction order changes floating-point results**, so the partition is of the *output*: a band is a run of whole rows, no pixel's sum is split, and §11.8.1 rule 7's `the_split_across_row_bands_cannot_change_a_pixel` byte-compares 1, 3, 7, 8 and 64 bands.

**Prototype debt to pay before merge:** `params.rs` carries about fifty knobs, of which five survive (emitter count, wavenumber range, wobble depth, low-pass width, exposure); the six dead placement laws, `Tone::HistEq`, the local/glow, depth/zspread, focus, walk, spin, reference and phase-tint terms are deleted rather than shipped as dead code.

**Authored:** the centred form on black; one framing for every binary. This is the plate's weakest point and it is named: silhouettes differ a lot, composition does not. Letting the placement law's radius, centre and turn count vary with the binary is v2.
**Sparse subjects:** `ls` is one of the best of the three (an angular four-armed star with three bright cusps); the emitter count is fixed, so a small binary is not a sparse field. `kernel32` is the weak subject here, its flatter entropy profile giving a diffuse caustic.
**Bandwidth:** a *summary*, and honestly a narrow one — three signals (entropy shape, modal instruction length, call-graph in-degree), all heavily low-passed before they reach the field. Nothing about a particular function is legible, and every attempt to change that produced a hard edge, which on a coherent source is a streak rather than a detail. The fine texture is real interference of a *smoothed* program.
**Caps:** 3,000 emitters (fixed, not a cap on data). No cap reporting.
**Seeds:** none in the shipped path.

### 7.7 Plate — sediment (`PLATE_VERSION` 1)

A binary deposited into a botryoidal cavity, crystallised, cut into a thin section and photographed under crossed polars. `Tier::Bytes`, `FurnitureMode::None`, `CostClass::Slow` (**17.3–20.4 s** at 2048² on the merged plate, single-threaded, release; the ~50 s this line used to quote is `archive/proto-sediment`'s, and the difference is one rewrite of the wall's distance loop — PR 21 compares squared distances and takes a square root only when a sphere improves the running minimum. The class stays `Slow` rather than moving to `Medium`, because the `[profile.test]` build the golden harness runs in — `opt-level = 3` with debug assertions on — is about 3× that, and a `cost()` that changed with the build profile would be worse than a conservative one).

Six stages, each a physical process whose parameters — and only whose parameters — come from `Features`.

**1. The cavity.** The wall is a **union of overlapping spheres**, which is how a botryoidal surface is actually built, so depth is analytic: `d(p) = min_j(|p − c_j| − r_j)`. The level sets of that field do what agate bands do without being told to — hug each bulge near the wall, round out inward, cusp where two growth fronts collide, and close into **eyes** around any bulge standing proud. None of it is drawn; it is what a distance field *is*. Bulge count is `9 + (section_count mod 13)`, floored at 10 — **10–21**, corrected in PR 21 from the "(10–26)" this line used to give, which is `archive/proto-sediment`'s range with a `0..6` seeded draw the formula does not have; each perimeter bulge carries 2–4 second-generation buds so the wall is bumpy at two scales; 0–3 **islands** stand inside the cavity as fragments of country rock, and they are what produce the eyes. Reach is set so the wall mostly sits *outside* the frame: the composition is a **crop of a larger slab**, not a floating nodule — the first ten iterations rendered an amoeba on grey speckle, where the silhouette was the most contrasty and least interesting thing in the frame. The field is sampled through a three-octave **domain warp** (≈46, 14, 4 px at the reference canvas) applied to the *sample coordinate* rather than to the field afterwards, which keeps every band exactly one pixel sharp while making it wander. Depth is normalised over what the frame can show, `u = (d − d_min)/(d_max − d_min)`, so the whole file is on the page even when the wall is not.

**2. The stratigraphic column.** File offset 0 is the cavity wall; EOF is the last thing to crystallise. One monotone offset→depth map, segmented three ways. **Zones** are merged sections (≤ 11; sections thinner than `file_size/60` merge into their predecessor and hand it their kind if they are the largest contributor), each given depth thickness ∝ `bytes^0.62` — a deliberate reparameterisation, because linear thickness gives **69.2% of the radius to `.text` on `/usr/bin/ls`** — 49.2% on `kernel32.dll` and 52.3% on `bat`, and up to 92.6% on the committed corpus, which is the spread PR 21 measured behind the round "70%" this line used to state as a law — and crushes the other sections into a rim frill. **Crystals never cross a zone boundary**, and that plus a two-level darkening is what makes a section boundary an **unconformity** rather than a change of paint. **Levels** resample the column at roughly one level per pixel of radial depth, each carrying `EntropyCurve::mean_q` over its byte range, the dominant `ByteClass` from a walk of the RLE class map, and that class's share (its *purity*). **Bands** are a change-point segmentation of the levels: a new band at a zone change, a class change, an entropy step > 44 (0.086 bit), or after 11 levels — so band thickness is irregular *because the file is*, which is what stops the banding looking printed. The entropy curve is **detrended** against a ±26-level moving average and scaled by its own MAD; this matters more than anything else in the column, because absolute entropy inside `.text` is nearly flat and produces no banding at all while the local deviation is where the rhythm lives.

**3. Nucleation and competitive growth.** Nuclei are thrown at a jittered 4.5 px grid and kept with probability `(grid/spacing)²`, where `spacing = (100 − 52·entropy) × (1 + 1.5·u²) × patchiness(x, y)`. Entropy sets nucleation density (packed regions nucleate readily and crystallise fine; padding nucleates rarely and grows coarse); `(1 + 1.5u²)` is **geometric selection**, coarsening grains inward because the ones that win the race to the middle are the ones that get wide; `patchiness` is a slow noise field giving coarse and fine domains so the mosaic never reads as a tiling. Growth is an **anisotropic, multiplicatively weighted Voronoi partition restricted to the nucleus's own zone** — `d² = ((Δ·n)/e)² + (Δ·t)²`, scaled by `1/w²`, with `n` the local growth direction (radial from the nearest bulge), `e` the elongation 1.1–3.3 from the band's fibrosity, `w` a per-grain weight — which gives the palisade fabric of a botryoidal crust and the radial fans around each eye. The sample point is offset by a small two-scale warp before lookup, so boundaries are **sutured curves** rather than the straight chords of a plain Voronoi diagram. Grain spacing is clamped to the nearest-nucleus search radius: it clips the tail of the spacing distribution — on 13–40% of cells across the corpus — so that the spacing a cell may *ask* for stays inside the window the search can reach. **Two consequences this line has claimed for it do not survive measurement at the shipped constants** (§11.8.1 rule 4), and both corrections are PR 21's, the second of them made while fixing the first:

* *"without the clamp, whole grid cells go unclaimed and render as flat dark rectangles at the frame edge"* — the unclamped control reads **0.000% of the frame unclaimed, either way**, because the spacing a cell can ask for tops out near 310 reference px while neighbouring cells at ordinary spacings still claim the point;
* *"which is what keeps the ring search's early exit exact"* — **the search is not exact, and the window rather than the exit is why**. Against an exhaustive same-zone scan, **25 of 2,280 in-cavity lookups (1.096%)** are answered by a grain that is not the nearest; disabling the early exit leaves that at 25 and widening the window from 6 rings to 24 drops it to 2. The exit's own coefficient is 1.35× more permissive than the anisotropic weighted metric justifies (0.0918 against a sound 0.0682) and at these parameters it changes **no winning grain at all** — 0 of 2,280 under either the sound coefficient or no exit — while it does truncate the runner-up search, and therefore the Becke-line gap, on 9.78% of lookups. The permissive value ships because tightening it moves pixels and is a `PLATE_VERSION` event; the plate's own `PRUNE` documentation says so and names the sound value.

That the partition is approximate is a property of the plate rather than a defect in it: `Grains::at` *is* the render, so the windowed answer is the picture, and widening the window changes every pixel to move a boundary sliver between two adjacent grains.

**4. Crossed-polars optics — where the beauty is, and it is computed.** A birefringent grain of retardation Γ between crossed polars transmits `I(λ) = sin²(2θ)·sin²(πΓ/λ)`. Integrating that against the CIE 1931 observer over 385–730 nm and converting to sRGB **is** the Michel-Lévy chart: grey → white → straw → orange → first-order red → violet → vivid second-order blues and greens → progressively paler high orders. The observer uses the Wyman–Sloan–Shirley multi-lobe Gaussian fit so the table is self-contained; a 3,072-entry lookup covers Γ ∈ [0, 3400] nm. Two rules are normative: **out-of-gamut colours desaturate toward the white point, never clip** (clipping a negative channel *raises* saturation: measured on the 450 of 3,072 chart entries that leave the gamut, clipping raises the chromaticity distance from the white point on **every one of them**, by 3.9% on the mean); and **every retardation modulation is additive in nanometres, never a percentage** (the hue cycle has a fixed period in Γ, so a ±20% swing walks 3.5× as much colour at third order as at first, where an additive nudge walks 1.3×). **What both rules are worth in the finished picture is smaller than the prototype's report implied, and PR 21 measured it rather than repeating it** (§11.8.1 rule 4). Rendering the four fast-set fixtures at 512² with each rule off, against the same plate with both on — the numbers `sediment_corpus`'s `both_normative_optics_rules_move_the_picture` reprints on every run:

| rule off | content pixels moved ≥ 2 codes | mean move | worst |
|---|---|---|---|
| the gamut rule (clip instead of desaturate) | **3.40–11.76%** | 6.17–9.88 codes | 18.22–19.01 |
| the modulation rule (percentage instead of nanometres) | **29.57–32.69%** | 4.41–6.39 codes | 39.16–51.64 |

Both are real and both move every pixel golden; neither is the "oil slick" or the "tie-dye stage" the prototype's own notes describe, which describe a plate whose other parameters were also being changed. The rules stay normative because they are *right*, not because turning one off wrecks the sheet.

| Γ driver | effect |
|---|---|
| **section kind** of the zone | ±700 nm — the zone's mineral, spread over clean hues (Code 424, Data 682, Rodata 824, Symbols 976, Relocations 1205, Header 286…), avoiding the magenta lines at 560 and 1130 nm |
| zone mean entropy | ±85 nm |
| within-zone entropy rank | ±33 nm |
| band's own byte class | ±0.16 × its offset from neutral |
| **detrended entropy** (band rhythm) | ±(62 − 258·spread) nm |
| grain orientation | −(spread × 310) nm |
| accessory species | ×0.42 … ×4.3 |

`spread` is the fraction of the variety a class carries in its *grains* rather than its *bands* — 0.21 for code (a mosaic of grains at different orientations), 0.03 for zero-runs (one mineral in rhythmic layers) — and it is what keeps the two structures from fighting. **Extinction** is the other half: `sin²(2θ)` makes grains at 0° and 90° to the polariser go nearly black and grains at 45° blaze; where a band is fibrous, θ is locked to the growth direction and draws the sweeping dark cross through each spherulite, and where it is granular, θ scatters per grain and gives the mosaic. Grain-internal structure, all subtle: polysynthetic twin lamellae (mirrored extinction azimuth in alternating 3–10 px stripes) on ~10% of code grains, undulose extinction on all of them, oscillatory zoning on 7%, and a slow thickness wobble. **Grain boundaries** are a Becke-line darkening over ~1.5 px drawn from the gap to the runner-up nucleus; without it the mosaic looks painted, with it it looks crystalline.

**5. Fractures and veins**, both post-dating crystallisation and so cutting straight across grains. Fractures come from `RelocDensity`: count ≈ `1.7·√total`, start depths drawn from the bucket profile (VA → file offset through `AddressMap`), propagating roughly along the growth direction because shrinkage cracks in a radial crust open perpendicular to the bands. Veins come from `StringSample`: count ≈ `0.26·√total_count`, nucleating at the depths where sampled strings sit, crossing the bands, filled with pale cross-fibre chalcedony. Measured, this separates subjects hard: `bat` (10,334 relocations) is visibly shattered, `kernel32` (13) is barely cracked.

**6. Host rock.** Outside the wall and inside every island, a fine-grained aggregate at low retardation (105–315 nm) with its own grain boundaries — dark enough to frame the cavity, textured enough not to read as a hole punched in it.

**Palette debt (opened by §7.16.5, unpaid).** This plate's *computed* declaration rests, in §7.2.5 and in §7.16.5's ruling against the thirteenth plate, on the sentence "there is no colour constant in its module tree", and there are three: `exeviz-render/src/plates/sediment/mod.rs:952` `multiply: Rgb::new(0.16, 0.17, 0.20)`, `:999` `multiply: Rgb::new(0.35, 0.35, 0.38)` and `:1000` `add: Rgb::new(pale * 0.42, pale * 0.44, pale * 0.46)` — the cool-grey and blue-tinted strokes of the fractures and the veins, chosen by a person. Stage 4's colour is still the Michel-Lévy integral and nothing else, so the *declaration* is very likely sound; the *test* is not, and a test that the plate it certifies would fail is worth nothing to the next plate that cites it. Two repairs, either acceptable, neither costing a pixel: restate the test as **no colour constant on the retardation path**, naming these three as off it, or split the declaration — computed mineral, authored ink — and say the plate carries both. This is a §7.7 and §7.2.5 change and it belongs to whoever next touches this plate.

**Authored:** the full-bleed slab crop and the wall's position mostly off-frame. Bulge and island counts are data; the *style* of composition is a constant, so two structurally very different binaries still produce the same kind of picture. Letting an overlay-heavy PE produce a brecciated slab rather than a banded one is the v2 idea and is not v1.
**Sparse subjects:** unaffected — nucleation density is per-area, not per-function. `ls`'s weakness is the opposite one: 68% of the file is one section, so 60% of the frame is one mineral.
**Bandwidth:** a *summary*, and the code tier does not reach it at all: sections → ≤ 11 zones, entropy → per-level tone and nucleation density, class map → per-level mineral, relocation count → fracture count, string count → vein count. No function is on the page.
**Caps:** zones ≤ 11; nuclei bounded by canvas area; fractures and veins bounded by their `√` laws. Reported as `sediment_zones`.
**Seeds:** `"cavity"`, `"warp"`, `"nuclei"`, `"fracture"`.

### 7.8 Plate — orrery (`PLATE_VERSION` 1)

An engraved planisphere of an executable: aged paper, one accent, no gradients. `Tier::Code`, `FurnitureMode::Integral`, `CostClass::Medium` — **measured at 2.8–3.1 s at 2048² from a sidecar (§7.16.7), which is `Fast`.** The declared class is left alone here rather than corrected, because `cost()` is code and this is a documentation change; it is recorded so that the next person to touch this plate moves it, and so that §7.16's estimate can be built on a number rather than on a budget.

**Projection — one coordinate system, four stages, and every mark passes through all four**, which is what makes the picture internally consistent.

1. **A weighted offset axis.** File offsets re-measured so a byte of code is worth `1.0` of sky and a byte of table, string or padding is worth `0.34`. The map stays monotone in offset — "position from address" holds exactly — and the weight only decides how much of the plate each kind of byte earns. Without it `bat` gives half its sky to relocation tables and `kernel32` a quarter of it to `.rsrc`.
2. **A Hilbert fold**, order 12 (4096² lattice), of that axis onto the unit square. Locality preservation is the whole reason the constellations work: a compiler emits a translation unit contiguously, so a call-graph community lands as a compact patch of sky and its figure looks like a figure rather than a web.
3. **A warp** — four octaves of smooth value noise displacing the square before projection, ±6% at the longest wavelength, **folded** (not clamped, not attenuated) at the boundary, and **applied as an area-preserving flow rather than as a displacement**. This is the most important single element and it took three attempts. Unwarped, `bat` came out as a dead-straight vertical seam down the middle of the disc with the top-level Hilbert quadrant edges visible as rectangles — the rejected tapestry's failure mode reached from another direction, and structural: a locality-preserving fold of a file whose regions are contiguous *must* put a boundary somewhere, and Hilbert makes that boundary a lattice edge. Warping only the density *sample* does not fix it (stars stay put and the seam survives); the **placement** must warp, so stars and stipple move together and the seam becomes a coastline. Attenuating the warp near the square's edge to stop points piling on the limb brings the straight seams back in the outermost 11%, which is the most conspicuous band on the plate; folding with a 2% window leaves a soft textured edge that reads as the rim of a Milky Way.

   **The third attempt, and why the second was wrong.** A four-octave *displacement* ladder wide enough in spectrum to bend a 60 px edge — lacunarity 3, persistence 0.48, finest wavelength 33 px — bends it by **folding**: its Jacobian determinant is negative on **6.27%** of the square against the first attempt's 0.17% (both on `bat`'s own `"warp"` field; see the measurement note at the end of this stage — the same map reads 6.16% on the fixed field the plate's test uses, and the two figures are one map on two fields, not a discrepancy). That breaks this section's own premise, because a map that is not injective no longer takes an address to a position; and it produces **caustics**, a filament network that a *featureless uniform grid* acquires just by passing through the map — measured on `bat` at `r = +0.656` between the render and its own pushforward density, carrying 34% of the log-density variance at 33 px, which §7.2.1 corollary 1 forbids. The crinkle was not real either: divide the stipple's acceptance by `|det J|` so the density is honest, and the straight-run metric goes from 0 px back to 1,783 px on the same geometry. The caustics were covering the coastline, not bending it.

   So stage 3 is the **time-1 flow map of a divergence-free velocity field**. A planar velocity taken as the *skew gradient* of a scalar stream function is divergence-free identically rather than approximately — `v = ∇⊥ψ = (∂ψ/∂y, −∂ψ/∂x)` gives `∇·v = ψ_yx − ψ_xy ≡ 0` — and the flow of a divergence-free field preserves area exactly (Liouville). The warp advects each point along that field for unit time:

   ```text
   h = 1/steps;   repeat steps times:            v = ∇⊥ψ,  ψ = four octaves of value noise
       m = p + (h/2)·v(p)                        frequency 2.30, lacunarity 3, persistence 0.62
       p = p + h·v(m)                            steps = 8   (midpoint / RK2)
   ```

   **Integrating rather than adding is the whole of it, and that is a measurement, not a preference.** `p + v(p)` — a one-shot curl displacement — is area-preserving only to first order, and at the amplitude a plate needs that is nowhere near enough: it folds on **5.91%** of the square, against the *displacement* ladder's 6.16% that it was supposed to improve on, and reaches `det J` −12.94 against −1.77 — this pair on the fixed field, so that the two maps are compared on one field and one grid. Being divergence-free buys essentially nothing on its own. That row stays in the suite as a live control, because the temptation to simplify the construction back to one shot will recur.

   **The declared ladder, and the step count.** §7.8 fixes the octave count and the longest-wavelength amplitude; the lacunarity, the persistence and the integrator are the plate's and are declared constants with the sweep they came from, never derived silently from a shared helper. Eight steps rather than four because the *residual* is what the fold guarantee's margin is made of: measured at a step size fine enough that the central difference is not what is being measured, `rms|det J − 1|` runs 0.880 / 0.219 / 0.0328 / **0.0057** / 0.0013 at 1 / 2 / 4 / 8 / 16 steps — falling like `h²`, which identifies the integrator as the source rather than the field — and over 24 different noise fields the closest approach to `det J = 0` is 0.43 at four steps and **0.90** at eight. Four steps folds nowhere on any field measured; eight is not close to it. A **fixed** count, never a convergence test (§10 mechanism 4): the residual is reported, not iterated against.

   **The fold guarantee is normative and is held by a test.** `det J < 0` on **0.00%** of the square, on the plate's own seed and on a fixed one, with the lowest `det J` seen at 0.94 — measured on stage 3 *before* the boundary reflection, since `fold_unit` is a deliberate two-to-one map at the rim and a determinant taken through it would report the plate's own intent as a defect. That is not merely a defensible choice, and the review checked it rather than granting it: preimage counts of the **composite** map — reflection included — reach an interior maximum of 1.266 against an expected 1.0, with **zero** of 215,296 cells above 1.5× and the 3.45× band confined to the outer 4.5% of the radius. The only many-to-one region is the rim, which is the region the fold exists to create. This is a premise of the projection and not a quality bar: if the map is not injective, two file offsets land on one point and stage 1's "position from address" stops being true. It shipped once without a guard, and the guard is now `the_warp_never_folds_the_square_over_itself`, which keeps both folding maps as live controls. The caustics go with it: correlation between the render and its own pushforward density falls from **+0.656 to +0.036** against a null of +0.027, and the Jacobian's share of the 33 px log-density variance from 34% to **zero to the precision of the measurement** (0.0811 shipped, 0.0812 with the Jacobian compensated out).

   **What `±6%` means under a flow map.** It is the longest octave's *velocity*, and because the flow runs for unit time it is also that octave's displacement — which is the reading the sentence has always had. What it is **not** is the total: a flow map is a composition, not a sum, so the ladder's amplitudes bound the speed and not the distance travelled, and the realised peak displacement of the whole map is therefore **measured** rather than added up. It is 0.0554 of the square, 114 px at 2048², below the first attempt's nominal 0.1491. A plate that quotes a summed total under a flow map is quoting a bound it never reaches.

   **The coastline is bent but not everywhere.** With no caustics left to hide behind, the straight-run metric reads 462 px on `bat` against 2,875 px unwarped and 1,783 px for the compensated displacement ladder; on `kernel32` it reads 862 px against 4,430 px unwarped and 1,017 px compensated. `kernel32` therefore keeps some straight boundary in its north-east cloud — a 15% improvement on the honest ladder, not a 4× one. That is recorded here rather than tuned away, because the alternative is an artefact that measures well.
   **And the 2% window has come back into range, which corrects the record.** The sentence above — "folding with a 2% window" — is read as an *outcome*: the width of the boundary band that ends up receiving folded material, which is exactly how far outside the unit square the map carries a point. The plate's first cut measured that band at **8.84%** of the square, four times the figure, and concluded the 2% was not reachable at any amplitude worth having. It was reachable; it was the *map* that was wrong. On one field and one sweep:

   | stage 3 | fold window | at 2048² |
   |---|---|---|
   | `Noise::warp` at 0.105 — first attempt | 0.0884 | 181.1 px |
   | displacement ladder — second attempt | 0.0457 | 93.6 px |
   | **the flow — shipped** | **0.0337** | **69.0 px** |

   An area-preserving map cannot pile material up against the boundary the way a compressing one does, so the band narrows monotonically across the three attempts and the shipped map realises 1.7× the specified figure rather than 4.4×. The original spec was closer to right than the first implementation of it, and the plate asserts the outcome stays within twice the 2%.

   **How the numbers in this stage were measured**, because a ratio quoted from an unnamed metric is a number a reader can only believe. Two statistics are used and they are not interchangeable with anyone else's of the same name.

   *Fold area and `det J`.* Central differences on the stage-3 map **before** the boundary reflection, at `h` = 1/4096 unless a convergence claim says otherwise, over a uniform grid of the unit square. Two fields are used and every figure says which: a subject's own `"warp"` layer seed on a 1200² grid, and the plate test's fixed field on a 160² grid. The same map reads 6.27% on the first and 6.16% on the second — different fields and different sampling, not different answers — so figures are only ever compared *within* a field.

   *Straight runs.* On the finished 2048² PNG: take `255 − Y` as ink density, Gaussian-blur it at **σ = 10 px**, take a 3×3 Sobel gradient, keep the pixels inside 0.95 of the star-field radius whose gradient magnitude is at or above the **95th percentile** of that region, call a pixel a vertical edge when `atan2(|∂y|, |∂x|) ≤ 8°` and a horizontal edge at `≥ 82°`, find maximal runs of vertical-edge pixels down each column and horizontal-edge pixels along each row, and report the **total pixels lying in runs of 40 or more**. The blur scale is the whole metric and has to be quoted with it: at **σ = 3 px every candidate on both subjects scores 0**, including the unwarped plate, so the statistic says nothing at all; at **σ = 12 px** every figure rises by between 1.4× and 2.7× (`bat` unwarped 2,875 → 4,226, `bat` flow 462 → 1,044, `kernel32` unwarped 4,430 → 7,535, `kernel32` flow 862 → 2,354) **while the ordering of the candidates is unchanged**. So the ordering is the durable part and the absolute figures are not.

   Other implementations of "straight runs" will give other numbers, and one did: the review's reads `kernel32` at 2.6× the unwarped plate where the figures above give 5.14×. **The two conclusions that matter survive the change of metric**, which is why they are the ones stated — the flow's score is unchanged by compensating the Jacobian out, and its margin over the compensated displacement ladder on `kernel32` is a small one. Prefer those to the ratios.

4. **Shirley–Chiu concentric square→disc**, area-preserving and seamless.

| mark | source |
|---|---|
| star, 7 magnitudes | one per function with file-backed bytes; brightness `log2(1+instr_count) + 0.55·log2(1+callers_in)`, magnitude by **rank** (top 0.25% = mag I) |
| 4 spikes + outer ring | magnitudes I–II only |
| fine open circle | `Thunk` — an import table *is* a regular table, so PLT/IAT stubs read as an open cluster |
| hairline figures | minimum spanning trees over call-graph communities |
| stipple | the tone field: nebulosity from data bytes × entropy, a fainter veil over *unclaimed* executable bytes, and a faint cloud over claimed code whose density is instruction packing from `CodeTexture` |
| accent star, 8 rays | entry point (suppressed for `format == Raw` or `entry_va == 0`) |
| limb | the same axis as an angular coordinate, offset 0 at twelve o'clock running clockwise, 256 ticks, hex offsets at the quarters, section names at their own axis positions |
| entropy comb | between limb and star field, resampled to 512 teeth on the plate's axis so the pitch is even on every binary |
| cartouche | filename, format, arch, size, function and import counts, fingerprint in four groups (`FurnitureMode::Integral`) |

**Clustering** is weighted **label propagation** on the undirected call graph (`CallTarget::Function` edges, weight `count`), and every part of it is fixed rather than converged: **14 sweeps**, nodes visited in ascending index order, neighbour-label tallies in a label-sorted `Vec` (never a hash map), argmax weight with ties to the **lower label**. Each community keeps its brighter half (3–26 stars — real charts join the visible stars, not every dwarf) and its figure is a Euclidean **minimum spanning tree** over those positions (Prim, `O(n²)`, strictly-less comparison so the lowest index wins a tie) with every edge longer than `0.14 R` cut. Cutting is what turns a sprawling community into two or three compact figures instead of one spider; fragments of fewer than three stars are dropped. A figure is named after the import its members call most, first name not already used on the plate (otherwise every constellation is called `MALLOC`), ten labels maximum, each with an 80%-opacity cleared patch of ground and a ground-coloured stroke under the glyph skeleton — the engraver left that patch of the plate uncut — and rejected if its box collides with a placed label or crosses the limb.

**Engraving technique**, all of it normative because it is the difference between a plate and a screenshot: stipple is **written to the pixmap directly**, 1.1 M candidate points per 2048² frame rejection-sampled against the tone field and splatted with bilinear sub-pixel coverage at 26–66% ink (a stroked 0.5 px circle is a grey smudge and a 1×1 write aliases into rows); every line is a **hairline**, 0.5–0.9 px at 2048², with nothing above 1.5 px but the border rule and the plate mark; **no gradients anywhere** — tone is dot density and hatch pitch; stars have **reserves**, a ground-coloured disc beneath, so a star in the Milky Way stays crisp; type is the stroke font, letter-tracked and set on arcs glyph-by-glyph for the rim, flipped on the lower half so names read upright from outside; paper is two octaves of **smoothstep-interpolated** value noise (nearest-neighbour hash noise prints a visible checkerboard) plus a cubic vignette, with a **plate mark** — the debossed impression of the copper — just outside the border.

**Figure debt (opened by §7.16.3, unpaid).** The clustering above is sound and the figures drawn from it are compact by construction — but *by construction* is the problem. Measured over the shipped pipeline, the `0.14 R` cut and the three-star floor tighten the drawn figure **4.59× on `ls`, 6.78× on `kernel32` and 2.26× on `bat`** over the community it was cut from, and the median drawn figure is **three stars** on all three subjects. The cut does most work exactly where the communities are weakest: against a permutation null over community labels, `bat`'s communities are 6.07× tighter than chance while `ls`'s are 1.05× (null interval 0.93–1.12×) and `kernel32`'s are unsettled — 0.88× here, 1.20–1.56× under an independent implementation. So on a subject whose call graph has no community structure to speak of, this plate **names a triangle it selected for proximity**, and the name asserts a grouping the graph does not support. Nothing on the sheet is false; the label is doing more work than its evidence. Two repairs, neither taken here: gate a figure on its community beating the permutation null, or restate a figure in this section as a proximity fragment rather than as a community. Whoever next touches this plate owns it.

**Authored:** the disc, the limb graduation, the ten-label maximum, the paper ground (the indigo variant is arguably the better *image* and the paper the better *engraving*; one ground per plate, §7.2.5).
**Sparse subjects:** this plate is the model for §7.2.3. 327 marks cannot fill a 1.4 Mpx disc, and three things fixed it — an adaptive rank-based magnitude gauge, unclaimed executable bytes as a faint veil, and instruction-packing tone over the code region. It remains the thinnest of the three subjects at thumbnail size, and that thinness is true.
**Bandwidth:** a *map*. One star per function with file-backed bytes, one circle per thunk, one figure per community; call edges reach the page through the communities and their trees rather than individually.
**Caps:** stars ≤ 65,536 (the function cap); stipple points 1.1 M per 2048² scaled by area; labels ≤ 10. Reported as `orrery_labels`.
**Seeds:** `"grain"`, `"stipple"`, `"churn"`, `"warp"`, `"jitter"`.

### 7.9 Plate — loom (`PLATE_VERSION` 1)

The program as woven cloth: a real weaving draft, rendered as thread. `Tier::Code`, `FurnitureMode::None`, `CostClass::Fast` (11 s at 2048², single-threaded).

A weaving draft is four things, and given all four the cloth is determined: **threading** (which shaft each warp end is heddled on), **treadling** (which treadle is pressed for each pick), **tie-up** (which shafts each treadle lifts) and **sett** (how fine the yarn is and how close it is set). Warp end `i` is on top at pick `j` exactly when `tieup[threading[i]][treadling[j]]`. That is the whole binding, and all four inputs come from `Features`.

The structure is **overshot**, the weave of American coverlets: every pattern pick is bound by a plain-weave *tabby* pick in undyed ground yarn, which is why the cloth has both a bold figure and a fine ground. The tie-up is a **block** tie-up — each treadle lifts a contiguous run of half the shafts — and the threading is heddled in pairs `b, b+1, b, b+1`, so a whole block of warp lifts together and the pattern weft floats across it as one mark. Three numbers are normative because each of them, wrong, destroys the figure entirely:

- **`rise = shafts / 2`.** Balance is not a tuning knob, and what it balances is the *block*: with pair threading `(b, b+1)` and a contiguous lifted window of length `rise`, exactly `rise − 1` of the `shafts` pair positions lift as a unit and `shafts − rise − 1` drop as one, so `rise = shafts/2` is the unique choice that maximises the smaller of the two. At rise 1 or `shafts − 1` the smaller is **zero** — no pair ever lifts together, no pattern float exists, and the cloth is an even tweed with no figure at all.
  *(Corrected at PR 19, and the correction is a measurement. This bullet used to read "a rise of 3 on 8 shafts splits every threading pair across the lifted/dropped boundary". It does not: a pair is split exactly when `b` maps to `rise − 1` or to `shafts − 1`, which is **2 of `shafts` positions at every rise** from 1 to `shafts − 1` — enumerated over every shaft count, rise, advance and treadle with no counterexample, and asserted at 4, 6 and 8 shafts by the plate's own `the_rise_is_what_balances_the_block_and_half_the_shafts_is_the_balance`. So the split count cannot distinguish rise 3 from rise 4, and rise 3 on 8 shafts is not a tweed but a **thinner figure**: the minority area of the binding measures 0.4689 → 0.3675 on the plate's synthetic subject and 0.451 → 0.332 on `/usr/bin/ls`, against 0.0963 and 0.115 at rise 1. The rule is unchanged and still normative; only its reason is.)*
- **advance = ±1**, and coprime with the shaft count. An advance of 3 on 6 shafts makes treadles `t` and `t+2` lift identically, so two thirds of the loom does nothing; and even when coprime, only ±1 moves the binding by the same amount for a warp step as for a weft step, which is the condition for a diagonal.
- **Block sequences step toward their data targets one shaft at a time.** Quantile levels jump — 0, then 5, then 2 — and blocks that jump cross as a grid of rectangles, which is tartan. Staircases, and staircases that turn, are diamonds.

| draft element | `Features` source |
|---|---|
| sett (210–330 ends) | class-map grist: mean run length, log-scaled |
| block width | mean decoded instruction length (`len_hist`) |
| threading block | byte class × entropy band, in file order, **quantile-ranked** |
| motif span (warp) | class runs crossed per end |
| warp colour | owning section's permissions, tinted by `entropy_q` |
| warp thickness | class-run density under that end |
| treadling order | depth-first walk of `call_edges` from `entry_va` |
| treadling block | the group's **most over-represented** opcode class |
| picks per block | Σ `instr_count` of the group's functions |
| pick thickness | mean `instr_count` |
| motif span (weft) | mean `cyclomatic` — tangled control flow opens the figure |
| pattern dye | depth below the entry point, weighted-quantile banded 60/28/12 |
| shaft count (4/6/8) | how many opcode classes carry ≥ 2.5% of the total |
| twill direction | branch + jump fraction — Z-twill or S-twill |
| dye lot | sketch lane 0 |
| weaving faults | one misthreaded heddle per analysis warning |

Two of those are load-bearing beyond their row. **The treadling block is a log-ratio, not an argmax**: roughly half of all x86 is `mov`, so the most *common* opcode class in any group is almost always `mov` and carries no information; what distinguishes a group is what it has more of than the binary's own baseline, `log2(observed/expected)·√observed`. The first version used argmax and treadled `1,2,1,2` for the entire cloth. **Entropy is quantile-ranked, not thresholded**: fixed thresholds put a whole binary in one band whenever its distribution sits inside one. (A third fix belongs here as a warning: repairing short runs by merging them into longer neighbours is a *fixpoint* — each merge makes the neighbour longer and the next merge easier — and it collapsed the entire warp to one block. Quantize the decision, never repair the result.)

**The faults are real.** `bat` hit `function_range_cap_reached` and carries one misthreaded end, a broken line down the fabric exactly the way a misthreaded heddle looks on a real loom.

**Thread shading** is a per-pixel shader, 3×3 supersampled, writing straight into the pixmap; nothing fills a rectangle. For warp `i`, sample the binding at every pick centre and smoothstep-interpolate: the result `H_warp(y)` is the thread's **height** — 1 where it rides over a pick, 0 where it dives under, flat at 1 across a float because two consecutive overs interpolate to a constant. `H_weft(x)` is the same on the other axis. Then whichever height is greater is the yarn you can see (**a z-buffer, which is what a weave physically is**); the height's slope tilts the cylinder's axis so the over-and-under reads as relief rather than as colour; and low height means the yarn is descending into the cloth, so it takes the **contact shadow** of the yarn above it. Long floats come out glossy and unbroken, plain weave comes out beaded, and the twill diagonal appears without ever being drawn. Per fragment on top of that: a cylindrical normal flattened to 0.82 (a woven yarn is squashed by its neighbours), Lambert plus a 20th-power specular from upper-left, a **ply twist** (a helical band phase-shifted across the yarn — what stops a thread looking like extruded plastic), **dye unevenness** along the yarn, and **fibre noise** on a grid stretched along the axis so it streaks the way fibres lie. All shading is in **linear light**, encoded to sRGB once through a 65,536-entry table; doing Lambert on gamma-encoded values is most of why CG cloth looks like plastic. Exposure is set so the crown of a raised thread facing the light lands at roughly its own dye value — one notch higher and every dye renders above itself, deep indigo as pale slate.

Per-thread irregularity is deterministic and indexed by the thread's own identity: width ±21%, sideways drift ≤ 1.2 px, slub 7–29% at a 25–100 px period, ply-twist period 6–15 px, per-skein tone ±12%, 5% hue drift toward a neighbouring dye. The mirrored halves share a *draft* but not a *hand*.

**Authored:** the point draft turned at the centre on both axes (the file read across the left half and mirrored back, the shuttle thrown through the call graph and reversed), the border, the heading. No data is lost — every byte and every function is still surveyed, at twice the density — but the four-fold symmetry is the weaver's, not the binary's, and the same frame appears on every subject.
**Sparse subjects:** unaffected; sett and pick counts are set by the cloth, not by the function count. `ls` is the best of the three subjects.
**Bandwidth:** a *summary*. 232 pattern picks over 4,265 functions is ~18 functions per pick — the pattern-pick count is log-scaled in the binary's own instruction count between a cloth floor and whatever the 510-pick ceiling permits, and `bat` is the subject that reaches the ceiling (the prototype's figure here was 210, on an unbounded weft). The cloth is an honest summary of the program, not a readable map of it, and the interesting range is narrow — at 25 blocks across it reads as tweed, at 6 as a flag.
**Caps:** ends ≤ 330; picks ≤ 510, counted over every weft entry — heading, tabby and pattern; DFS bounded by the function count (**structural, not a cap on data**: the walk emits every function exactly once, so it cannot bind on any input, and §11.8.1 rule 3 therefore has it *proved* rather than reported — the same reading PR 18b settled murmuration's fixed-count trail with). Reported as `loom_ends`, `loom_picks`, in that order.
**Seeds:** `"yarn"`.

### 7.10 Plate — cartography (`PLATE_VERSION` 1)

An engraved county map of an invented land: entropy is elevation, the contours are marching squares on that field, and the provinces, towns, roads and ports are the binary's own structure. `Tier::Bytes`, `FurnitureMode::Integral`, `CostClass::Fast` (~4 s at 2048², ~13 s at 4096²).

**The sheet is the address space**, folded onto the plane by a Hilbert curve so locality survives both ways. The fold occupies the middle **84%** of the sheet (`DOMAIN`, output-defining and therefore normative); everything beyond it is ocean containing no bytes at all, which is what keeps settlements off the water and makes "unmapped space" literally true.

**Elevation is entropy.** Four Hilbert lattices at orders 3–6 (8² … 64² cells) each carry the exact coverage-weighted mean of `EntropyCurve` over the file interval their cell owns — the schema's own rule, so no byte is ever read — summed with weights `[1.0, 0.68, 0.34, 0.13]`: a crude pyramid of one 1-D signal, big massifs from the coarse level and local ground from the fine one. Entropy inside a single binary spans perhaps two bits, so the sum is stretched 1.75× about its own middle before anything else is added. On top: an **anisotropic ridged noise** (strike angle from the binary's own seed) and a two-octave hill noise, both amplitude-modulated by local entropy so dense bytes make rugged ground and sparse bytes make plains; a **crinkle** deliberately smaller than one contour interval; an extra **coast crinkle** in a bell-shaped band around sea level, which is how the shoreline gets fractal detail while inland contours stay clean; a **domain warp** (±7.5%) dissolving the fold's axis-aligned structure; and a gentle **fall into the ocean** beyond a wandering superellipse — a slope of the same order as the country's own relief, not a wall, so high ground still reaches the shore as headlands and islands. Sea level is the **34th percentile of the interior height histogram**: about a third of the country is water, and *where* it is is decided by the entropy curve — padding, symbol tables and string blobs drown; code and compressed data stand.

**The contour interval is a constant of the plate, not a taste.** There are **13 levels above sea level**, so `interval = (1 − sea_level)/13` in normalised height, with an **index contour every fifth**; the five offshore lines are contours of distance-to-shore rather than of depth and are spaced in their own units. The cartouche prints the interval in bits of entropy — the interval multiplied by the field's bits-per-unit, `8·span/1.75`, where 1.75 is this plate's stretch and `span` the input's measured entropy range — so `CONTOUR INTERVAL 0.21 BITS OF ENTROPY` on the rendered sheet is a real conversion of a real quantity. The number 13 is output-defining twice over, which is why it is here rather than in the code alone: it sets the contour count, **and** it is the amplitude bound the plate's own invariant is measured against, so an implementer who picks 20 gets both a different sheet and a different meaning for the rule.

**The normative invariant of this plate, and a rule worth borrowing:** *the fine detail amplitude must be less than one contour interval.* With those levels over a field whose fine noise had roughly one interval of amplitude, every octave spawned its own closed loop and the land turned to fur. Landforms come from low-frequency terms with large amplitude; detail comes from high-frequency terms whose amplitude is under the interval, so they bend lines instead of creating them. Related and also settled: histogram equalisation of the height field is a real cartographic trick and is wrong here, because equalisation amplifies noise in flat regions by the local slope of the CDF, which is exactly where the field is flattest — it is applied at 0.25, not 1.0.

| mark | source |
|---|---|
| contours, index contour every fifth | the elevation field, by marching squares |
| coastline | the sea-level contour; the ocean is beyond the last address |
| offshore water lines | five contours of the **distance to the shore**, so they echo the coast rather than the sea floor |
| rivers | D8 steepest descent + flow accumulation on the same field; width from catchment; a closed course ends in a tarn |
| provinces | `container.sections` — the owning section washed as a band **inside** its own border, which is what 18th-century hand-tinted county maps do and is far less muddy than a flat fill |
| province borders | dot-dash, meandered, cut at the water's edge |
| settlements | `code.functions`, ranked `log2(1+instr_count) + 0.75·log2(1+cyclomatic) + 0.55·log2(1+callers_in)`; hamlet / village / town / city by rank |
| phase-2 functions | 45% ink — the same visible-uncertainty rule as §4.4.3 |
| capital | `input.entry_va`, a vermilion star (suppressed for `Raw` or `entry_va == 0`) |
| roads | `call_edges` with both ends ashore; heaviest 4% double-ruled as trunk roads; reach scales as `3.2/√n` so a parish lane means the same thing on a 327-function sheet and a 4,265-function one |
| trade routes | the 12 heaviest long hauls, pecked, bowed, ashore only |
| sea lanes | `CallTarget::Import` edges, from the calling town to its library's harbour, drawn only at sea |
| ports | one per imported library, at the nearest point of the **open** coast to the mean of its `Thunk` positions; italic, water-coloured |
| spot heights | local summits, labelled with the **actual mean entropy in bits** of the bytes underneath (`+7.85` on `bat`'s `.rodata` is a real measurement) |
| ground ornament | flat land stippled by the *kind* of section under it: dots for rodata/strings, dashes for data, ticks for symbols/debug |
| hachures | short downhill strokes where slope exceeds a threshold |
| unsurveyed blank | executable bytes no `Function::ranges` claims: the wash fades to bare paper and the contours are **cut** where they cross it |
| cartouche, rose, references | placed by sampling 4–6 candidate anchors and taking the one with the most open water that collides with nothing already placed |
| scale bar | a chequered **square**, because the map is area-filling: this much paper holds that much address space |

Three failures are recorded as constraints. **The coast must not be the frame:** measuring the fall to the ocean from the nearest *sheet edge* put sea level inside that band, so the picture's strongest line was an artefact of the page — the drop is measured against a wobbled superellipse in address-square coordinates, and both the normalisation and the sea level are read off the sheet's **interior** only. **Settlements must not strand at sea:** with the address space filling the whole sheet, ~40% of functions folded onto water, and climbing the height gradient does nothing in mid-ocean because mid-ocean is flat — hence `DOMAIN` plus a chamfer distance transform that remembers the *nearest land cell*, not just the distance. **Straight lines betray the machine:** section boundaries in Hilbert space are straight cuts and long call edges drawn straight read as construction lines, so province borders carry the rivers' meander and long hauls are bowed, pecked and ashore-only. (D8 rivers are staircases at 45° that no corner-cutting removes; they become rivers only with a tapered, arclength-indexed perpendicular meander on top.)

Tonal hierarchy is decided explicitly rather than left to the palette: near-black coast and lettering, sepia contours with a heavier index line every fifth, a genuinely blue-grey sea, a three-stop hypsometric ramp, province colour as a band inside each border. Without that decision the plate is structurally correct and visually dead — cream land, cream contours, grey-cream sea.

**Authored:** `DOMAIN`, the superellipse, the tonal hierarchy, the furniture anchoring rule.
**Sparse subjects:** `ls` has 327 functions and most of its call graph goes to the PLT (drawn as sea lanes), so its interior is thinner than `kernel32`'s. Adaptive symbol sizes, adaptive road reach and hex toponyms narrowed the gap and did not close it; the honest reason is that a small binary has less in it.
**Bandwidth:** a *map* for structure (one settlement per function up to the cap, one road per edge up to the cap, one province per section, one port per library) and a *summary* for bytes (entropy at four scales). The "here be dragons" mechanism is correct and rarely fires, because all three demo subjects decode nearly all of their executable bytes; it shows on packed input.
**Caps:** settlements ≤ 4,096 by rank; roads ≤ 8,192 by (`count` desc, `from` asc, `to` asc); trade routes 12; ports ≤ 64. Reported as `carto_towns`, `carto_roads`.
**Seeds:** `"paper"`, `"relief"`, `"scatter"`, `"warp"`.

### 7.11 Plate — manuscript (`PLATE_VERSION` 1)

A leaf from a codex whose scripture is the binary's own string table. `Tier::Bytes`, `FurnitureMode::Integral`, `CostClass::Medium`.

| element | source |
|---|---|
| **body text** | `container.strings.sample`, sorted by `file_off`, set verbatim |
| **books** (`Incipit liber .rodata`, in red) | the `Section` each string's `file_off` falls in |
| **verses** | one sampled string each, closed with a punctus — vermilion for `Ascii`, lapis for `Utf16Le` |
| **gold versals** | verses whose text *is* an imported symbol name |
| **great initial** | the function with the highest `cyclomatic`; complexity sets the panel's height in lines and the diaper's cell size; `instr_count` parity chooses diaper vs plaitwork |
| **champ initials** | the next functions by `cyclomatic`, one per book; complexity sets height, `instr_count` the ground colour, `branch_count` the number of white penwork sprays (through `3 + round(1.5·log2(1 + branch_count))`, clamped to 3–18: the prototype's raw `clamp(3, 14)` answered 3 or 14 and nothing else on all seven subjects measured, so the quantity reached the page nowhere) |
| **marginal vine** | the 46 heaviest `call_edges`; `log2(1+count)` sets stalk length and girth; the callee's index seeds its archetype, handedness and foliage |
| **gold medallions** | imported libraries, largest first; radius from summed `call_count`, bearing the library's initial |
| **bar border compartments** | one run per `container.sections` entry |
| **drollery** | the serpent's length and girth from the share of the file no function claimed (`file_size − Σ claimed_len`) |
| **colophon** | `input` plus twelve hex of the fingerprint |

**The grid is fixed and strict:** 2 columns, 46 ruled lines, plummet ruling and prickings left visible, double bounding lines running off the leaf, generous outer and lower margins. Everything else negotiates around it.

**Two display rules that are not data**, both necessary and both medieval. **Elision:** a binary's string table can be hundreds of near-duplicates, and set in full they make a page of identical lines. The abbreviation stroke a scribe actually used is the honest answer: abbreviate the shared stem and mark it with a red tilde, cutting only whole path segments so what remains is a true tail of the original, and two identical strings still elide to two different lines. **The rule is for one subject class, and the population says so** — PR 23 measured it at the shipped constants over **sixteen** subjects: the thirteen committed inputs this `Tier::Bytes` plate renders (eleven x86, plus the aarch64, ppc64 and packed subjects the code-tier plates decline) all elide **0.0% of set verses**, `/usr/bin/ls` elides **1.6%**, `kernel32.dll` **1.2%**, and `bat` — whose string table is crate paths — **47.7%**, which is **29.8×** the next highest at the rates as printed and 30.6× on the unrounded counts (244/511 against 8/512). An earlier draft of this sentence illustrated the rule with "`bat`'s five hundred longest strings are all paths under one `.cargo/registry/src/index.crates.io-…/` stem"; that is false on the `bat` the gallery is cut from — **132 of its 512 sampled strings**, 25.8%, are under that stem, and the longest are regex alternations and Unicode property tables — and the distribution above replaces it, because a replacement claim is measured across the population it describes rather than on the subject that shows it best (§11.8.1 rule 1). **Versal thinning:** a versal opens a *verse*, and a list in which every entry is a coloured capital is a highlighter rather than a page of scripture (which is what `kernel32`'s 500-entry litany of bare names looked like — 419 of its 512 sampled strings are a single word, and 86 of them are export names). Versals go to verses of ≥ 17 bytes that are more than one word, to every third bare name, and always to a gilded import; measured on two synthetic pages of 300 verses, that keeps one capital in three on a litany and all of them on a page of prose.

**The lettering** is the part that decides whether the thing works, and it is one technique: the stroke font swept by a **broad nib** (§7.4.1) at 34° instead of stroked by a round one. Verticals come out at `cos 34° ≈ 0.83` of the nib width, horizontals at `sin 34° ≈ 0.56`, diagonals parallel to the nib as hairlines, and every terminal as a slanted slab — most of the medieval look, free. Four things on top: condensed to **0.70** and lightly tracked (book hands are narrow); arcs faceted at **7 segments per turn** so bowls break into the angular lozenges of a textura; **feet and heads** drawn near-perpendicular to the nib (parallel to the pen they are hairlines and invisible — that is the diamond a textura stands on); and a **waver**, each line riding a little above or below its rule, each word a little more, with body ink varying line to line between iron gall and the rustier tone a pen dries to. `x`-height ≈ 3.6 nib widths, a light textura: legible at 2048² and handsome at 4096². The nib ratio is *derived* from that proportion and the font's own metrics rather than chosen — `(14/22)/3.6 = 0.1768 × cap` — and the feet are drawn along the nib's own perpendicular rather than at a tuned offset, which is the difference between a foot at 1.000 of the nib width and one at 0.919. Gold letters are filled twice, never stroked (§7.4.1).

**Ornament rules learned the hard way, all normative.** A bar-border compartment is drawn by walking each edge separately, never as the axis-aligned box of its two endpoints — corner compartments become enormous squares that eat the text. Acanthus is **not** a ribbon: a smooth envelope over a curved spine gives a sausage, and a leaf needs a lobed, asymmetric profile, widest near the base, deeply notched, drawn to a point, with veins and a hard-edged lit sliver. A diaper is a **coarse** lattice with a painted quatrefoil in every lozenge, not a fishnet. The great initial's bowl fills solid at `nib = 0.165 × cap`; widen the letter and thin the pen — a letter narrower than its field is widened by the ratio of the two aspects and the nib is divided by the same factor, so `condense × nib_ratio` is 0.165 whatever the letter. The letter is fitted to the **nib's track** rather than to its advance width, because a broad pen overhangs its skeleton by about a nib on every side and fitting by advance puts the letter into its own frame. Vine tendrils are clamped to the room between the border and the page edge, and growth directions are clamped to the outward hemisphere so no leaf curls back over the writing. Finally, two cheap global passes carry more than any of the above: every painted edge is walked in short steps and displaced by about a pixel, and a final pass adds pigment grain in proportion to each pixel's saturation, so ground lapis and cinnabar are mineral while the vellum stays smooth. Without them the page is flat vector art.

**Degradation with no code tier** (raw salvage, or an ISA with no Tier 2 — this is a `Tier::Bytes` plate because the string scanner runs regardless): the great initial is taken from the first book's first verse with its panel height from the book's line count; champs likewise; the marginal vine grows from the import table if there is one and from the section table otherwise; the drollery takes the whole file as unclaimed, which it is.

**Authored:** the grid, the four-sided even border (real Gothic pages break the frame — the initial sprouts a bar down one margin only and the outer border is heavier; ours is even and slightly certificate-like as a result), the three leaf archetypes, the medallions' van der Corput placement around the border, the palette (lapis, vermilion, gold, iron gall, vellum and the lead white the champ initials' penwork is drawn in — §7.17's "6 pigments" — and nothing else; the plummet ruling and the prickings are iron gall at low opacity rather than a seventh).
**Sparse subjects:** a small binary has a short string table and gets a shorter page; the ruling, border and margins hold the composition. The real subject-dependence is different and worth naming: this plate is at its best when the strings are *human* — GNU's help text rubricated reads as scripture — and at its weakest on `bat`, whose string table is crate paths. **And the elision rule above is part of why, which is worth saying because an earlier draft of this line blamed the strings alone.** Measured on `bat`: 244 of its 512 verses elide, the longest unbroken run of them is **76 consecutive lines**, and **129 of the 244 — 52.9% — reduce to a four-character stub** (`clap · unic · rege · synt · memc · aho`), the median stub being four characters. The rule trades a page of near-identical long lines for a page of near-identical short ones, which is a better page and not a good one. A floor on the elided tail is the obvious repair and is **v2 work with a `PLATE_VERSION` bump**, not a v1 blocker: v1 ships what has been proofed.
**Bandwidth:** a *map* of the string sample (≤ 512 strings, set verbatim, which is the highest-fidelity text reproduction of any plate) and a *summary* of everything else (46 call edges, one initial per book, one medallion per library).
**Caps:** verses bounded by the schema's 512-string sample; vine stalks 46; medallions ≤ 24. Reported as `manuscript_verses`, `manuscript_stalks` and `manuscript_medallions`, in that order (§7.4.4). Of the three, only the stalks bind on a committed fixture — the sparse one offers 128 function-target edges — and the other two reach 62% and 13% of their limits on the densest subject the corpus has.
**Seeds:** `"hand"`, `"illumination"`, `"vellum"`.

### 7.12 Plate — marbling (`PLATE_VERSION` 1)

Suminagashi and ebru on a virtual size bath. `Tier::Bytes`, `FurnitureMode::None`, `CostClass::Slow` (~85 s at 2048² over eight cores).

**Nothing here is a raster being pushed around.** The sheet is a pure function of a point, evaluated by **inverse mapping**: given an output point, undo the entire history of the bath backwards until something claims the point. Two ingredients, both exactly area-preserving with closed-form inverses — which is the whole reason the veins stay razor sharp.

**A pigment drop** of radius `R` at `c` moves every point outward along its own radius: `r ↦ √(r² + R²)`, inverse `r' ↦ √(r'² − R²)`. That is exactly area preserving, and it is where the concentric suminagashi ring comes from — nobody draws a ring; drop *n* pushes drop *n−1* into an annulus of its own area. Going backwards, a point either lies inside the disc (and that drop's colour is the answer) or it is contracted and the walk continues.

**A shear** is `p' = p + T·f(p·N)` with `T ⟂ N`. Because `T` is perpendicular to `N` the displacement never changes `p·N`, so the inverse is `p = p' − T·f(p'·N)` for *any* `f` whatsoever, and that single observation buys the entire tool rack exactly: **stylus/tine** `f(s) = A·λ/(|s − s₀| + λ)`, **rake** the same kernel with period `step` folded into one period (O(1) — a real rake is *wider than the bath*, so the rake here is infinite and periodic, which both evens the composition and is cheaper than a finite one), and **wave** `f(s) = A·sin(ks + φ)`. A hard-pulled rake also translates the bath, which would slide the composition off the sheet, so each shear subtracts its own mean, sampled on a fixed 512-point grid — a constant by quadrature, not a convergence loop. The one non-shear is the **vortex** (*bülbül yuvası*, the nightingale's nest): rotation by an angle `A/(1 + r²/σ²)` depending only on the radius, so the inverse is the negated rotation.

**Events, not layers.** Drops and gestures live in one ordered list, because the craft interleaves them: a flower floated on a finished ground is still round while everything under it has been drawn out into veins, and that only works if the throw can happen *after* the combing.

**The working order is craft and is fixed; the data fills it in.** Nineteen gestures, always — and **the top of a plateau rather than a peak**, which PR 20 measured at the shipped constants when §11.8.1 rule 4's tell was applied to this sentence. The claim was "fewer and the sheet is blobs, more and it is mud"; measured as the median principal-axis ratio of a pigment region on the drop-id field, the working order truncated to 0, 5, 10, 19, 31 and 55 gestures reads **1.57, 3.06, 2.95, 2.79, 3.39, 3.12** with dye-boundary densities **0.309, 0.495, 0.503, 0.503, 0.665, 0.731**. So *more is mud* holds — each extra combing pass cuts the sheet into finer pieces, and at 55 gestures the veins are visibly a speckled mush — and *fewer is blobs* holds only of the **empty** gesture list: five gestures is a gel-git sheet with the wave across it, which is a traditional pattern in its own right, and the last fourteen are the şal, the nonpareil and the flowers, which are ornament. Nineteen is unchanged, because the working order is the craft; what is withdrawn is the claim that the sheet falls apart below it:

| # | stage | gestures | driven by |
|---|---|---|---|
| 1 | the ground — throw 2,000 drops | — | one per file region |
| 2 | **gel-git** — broad rakes, back and forth on one axis | 4 | DFS nodes 0–3 |
| 3 | a transverse **wave** across the gel-git | 1 | DFS node 4 |
| 4 | **şal** — free stylus strokes, angles quantised to a 30° rosette | 5 | DFS nodes 5–9 |
| 5 | **nonpareil** — the fine comb across the gel-git, and its half-pitch mate | 2 | function count, code texture |
| 6 | **çiçekli** — 6 flowers of 6 concentric drops, floated on the finished ground | — | the 6 busiest functions |
| 7 | **bülbül yuvası** — a swirl inside each flower | 6 | the same functions |
| 8 | the marbler's signature: one long stylus stroke | 1 | DFS node 10 |

| element | source |
|---|---|
| drop count per region | `Section::file_size^0.82`, normalised to a 2,000 budget |
| drop radius | `√(bytes in the drop's slice)`, scaled so total pigment area = 2.2 sheets, clamped |
| drop colour | class-map majority over the drop's byte range → dye; `EntropyCurve` mean over the same range → lightness and chroma |
| drop position | Halton scatter over the file-order rank, pulled 30% toward the Hilbert fold of the raw file offset |
| throw order | shuffled by indexed noise off the drop's identity |
| dye box | whole-file mean entropy: < 2150 suminagashi, < 2600 dutch, < 3000 ebru, else stormont |
| hue convergence | the dye carrying the most bytes; everything within 100° of it rotated 17% onto it, everything beyond quieted 12% |
| base axis | sketch lane 3 |
| rake pitch / amplitude | `basic_blocks` / `instr_count` of the DFS node (amplitude 0.15–0.34 sheets) |
| tine sharpness λ | `cyclomatic` — a branchy function pulls a harder-edged tine |
| rake phase, stroke position | the function's `entry_va` |
| stroke angle / direction | `(entry_va >> 5) mod 6` spokes of 30° / parity of `callees_out` |
| nonpareil pitch / amplitude | function count (a big program gets a finer comb) / `CodeTexture` |
| flower loci / size / swirl | `callers_in` ranking placed by the Hilbert fold of `entry_va`; `instr_count`, `cyclomatic`, `loop_depth_max` |

The **call-graph walk** is depth-first from the entry function, heaviest edge first, capped at 64 nodes and topped up from the largest unvisited functions when the graph is shallow or disconnected; each node the walk touches supplies one gesture's parameters, in the order the walk touched it.

**Four things that decide whether a sheet is beautiful or muddy**, each a failure first:

1. **Do not lay one colour in one place.** Placing each drop where its file offset lands on a Hilbert fold makes a section a coherent territory: legible, and a bad picture — one class owns 60% of the sheet as a flat mass, and worse, the comb has nothing to comb *through* over most of the sheet. Halton scatter over file-order rank spreads every region across the whole bath; only 30% of the territory map is mixed back, which keeps a gentle large-scale drift of colour density.
2. **Do not throw in file order.** Pigment thrown early is pushed *outward* by everything thrown after it, and with 2.2 sheets of pigment area the first sections end up outside the visible square — `kernel32`'s `.text`, 46% of the file, had all but vanished. Shuffling the throw order restores every class to its byte share of the visible area.
3. **The gel-git must be strong.** Rake amplitudes of 0.05 sheets leave the drops as round lozenges floating in a ground — confetti, not marbling. At 0.15–0.34 they stretch into the long parallel veins the whole form depends on. This is the single largest quality jump in the plate.
4. **The comb must be finer than the drops** — pitch 0.0094–0.0135 of the sheet against a median drop radius of 0.024–0.030 — and the tine kernel soft enough (`λ = 0.78 · pitch`) that the wave is an S and not a V. Twice the pitch and half the softness reads as a mechanical staircase drawn along a blob boundary. (The prototype quoted ~0.013 against ~0.024; the ratio is the rule and it is unchanged, but the shipped numbers moved when the throw began spending its budget *exactly* — 2,000 ground drops rather than 1,996–2,017 — which makes each slice, and so each radius, slightly larger. Measured on the three subjects: pitch 0.0125 / 0.0099 / 0.0094 against median radii 0.0304 / 0.0267 / 0.0285. This is also the one of the four rules that **neither** frozen image instrument can see, so it ships as the geometry test §11.3 prescribes rather than as a statistic on the picture.)

**The dye box** is four boxes of six dyes each — ink, indigo, crimson, saffron, verdigris, shell — with the thirteen byte classes folding onto them with a small per-class shade offset, so two classes sharing a dye stay siblings rather than becoming a seventh hue. Traditional marbling uses a handful of deeply saturated dyes with hard value contrast; thirteen equal pastels is precisely the failure the first tapestry was rejected for. **The box is chosen by the binary's own disorder** — the mean of the entropy curve — rather than by a sketch lane: an orderly file of tables and padding gets the austere sumi-and-indigo box, a dense high-entropy one gets full Turkish colour. It is also the only mapping that gave three subjects three different boxes; a lane selection put two of them in the same one. The final colour move is the **hue convergence**: six independent hues at full chroma is a carnival, and a sixth of a turn toward the majority colour is what makes a sheet look like it came out of one bath, while a genuinely complementary accent (beyond 100°) is a marbling virtue and is left alone.

**Rendering** is two passes over eight row bands (every output pixel is independent, so the split cannot change a pixel): resolve the drop id at every pixel centre, then supersample 4×4 only those pixels whose four-neighbourhood is not uniform. That is the point of inverse mapping — interiors are flat and *exact*, and only the boundary is filtered, so the veins are analytic curves antialiased at whatever resolution is asked for rather than a blurred advection. A ±1.6% lightness grain goes on last, and is nearly invisible deliberately: the whole value of this technique is the sharp edge, and grain fights it.

**Cost.** 85 s at 2048² is inside the §12.1 ceiling and is the slowest plate in the set. The per-pixel walk is `O(drops)` and nothing prunes: a point claimed by an early drop still pays for the whole list. The named optimisation is a spatial index over the drop centres in *pre-gesture* coordinates; it changes no pixel, so it can land after the plate does, without a `PLATE_VERSION` bump. Sub-pixel drops are clamped rather than accumulated, so a file with thousands of tiny sections loses a little pigment area — documented, and bounded by the 2,000-drop budget.

**Degradation with no code tier.** The 2,000-drop ground is pure byte tier, but all nineteen gestures are parameterised from a 64-node DFS of the call graph, so under raw salvage or an unsupported ISA the gesture list would have no parameters at all. The byte-tier analogue walks the same shapes over the same file: **the DFS is replaced by the sections in file order** (topped up, when there are fewer than eleven, by equal splits of the largest section), and each stage takes the section's own statistics in place of its function's — rake pitch from the section's mean class-run length in place of `basic_blocks`, amplitude from its byte share in place of `instr_count`, tine sharpness from its entropy MAD in place of `cyclomatic`, phase and stroke position from its file offset in place of `entry_va`, stroke direction from the parity of its index in place of `callees_out`, and the six flowers at the Hilbert positions of the six largest sections in place of the six busiest functions. Nonpareil pitch takes the class-run count in place of the function count. The sheet is still nineteen gestures over 2,000 drops; what changes is which measurements aim them. A file with no sections either (raw salvage) uses eleven equal file-order slices, which is the same rule with a degenerate section table.

**Authored:** the nineteen-gesture working order and the four dye boxes.
**Sparse subjects:** unaffected — the drop budget and gesture count are constants, so a 195 KB utility gets a full sheet. (`ls` is the deep Dutch blue one.)
**Bandwidth:** a *summary*, and the thinnest of the thirteen. 2,000 drops over 6 MB of `bat` is 3 KB per drop, and a class-map majority over 3 KB throws away almost everything; nineteen gestures from a 64-node walk of a 4,265-function call graph is thinner still — the call graph contributes texture and direction, not structure that could be read back. This is stated in the plate's `description()`.
**Caps:** 2,000 drops, 19 gestures, 64 walk nodes, 512-point quadrature. Fixed counts, not data caps; nothing is reported. The drop budget is spent *exactly*, by largest-remainder apportionment over the regions with a floor of one drop per region — the prototype rounded each region's share up independently and threw 1,996–2,017 ground drops on the three subjects (`PROTO-8`'s 2,038 / 2,032 / 2,053 totals less the flowers' 36 petals), which is a target rather than a fixed count. Two shapes spend less than the whole budget and both are the file's own bound rather than a cap: a file with fewer bytes inside its sections than drops in the budget (a drop is a slice, and a slice is at least one byte — several committed fixtures are in this class), and a file with more than 2,000 regions, where the largest 2,000 get one drop each in `(weight desc, offset asc)` order.
**Seeds:** `"throw"`, `"dye"`, `"gesture"`, `"bouquet"`, `"grain"`.

### 7.13 Plate — score (`PLATE_VERSION` 1)

A page of engraved orchestral music: black ink on cream, nothing else. `Tier::Code`, `FurnitureMode::Integral`, `CostClass::Medium`.

**This subsection specifies the engraving only.** The music — the `Score` model, the treatments, the orchestrations, and the MIDI and audio projections — is §13, and the division is the plate's central invariant: **the engraver makes typographic decisions only.** Rastral size, bar spacing, beam groups, stem directions, slur curvature, page layout. It may not choose a pitch, a duration, an onset, a dynamic or an instrument; those are fixed in the `Score` before it runs (§13.2). A page and a MIDI file of the same binary are therefore two projections of one value rather than two code paths that agree.

**There is no music font.** Every glyph is a path built in the plate, and one primitive draws most of them: a **variable-width ribbon** — a Catmull-Rom centreline with a width at each anchor, offset along its normals into a filled outline. Clefs, rests, flags, slurs, hairpins, brackets, accidental bowls and the time-signature numerals are all tables of `(x, y, width)` anchors in staff spaces, which is what makes them tunable by eye.

Everything is quoted in **staff spaces** at standard proportions — staff line 0.13 sp, stem 0.13, beam 0.5 with a 0.25 gap, stem length 3.4, notehead a 0.64 × 0.42 ellipse tilted 21°, ledger 0.16 — so the page keeps its proportions at any canvas size. The staff space itself is chosen like a rastral: **the plate solves for the largest number of systems that keeps the staves above a floor**, so a six-stave score prints smaller than a quartet and both fill the plate.

- **Spacing is proportional and justified.** Every stave of a system shares one x-axis built from the union of onsets across the system, spaced `2.35 · ticks^0.42` staff spaces plus room in front of an accidental; bar widths are then scaled to fill the system. That is why bars are all different widths and why a chord lines up with the note underneath it.
- **Beams** group at the beat, break on a rest or a long note, take stem direction from the group's centre of gravity, and get a slope damped to 0.38 of the raw pitch difference and clamped to 1.5 sp; every stem is then lengthened to meet the beam. Secondary beams are drawn over maximal runs that carry them, with inward-pointing beamlets for isolated semiquavers.
- **Rests** are chosen per duration; a bar of silence is always a centred semibreve rest whatever the metre; dotted values get their dot in a space.
- **Furniture** (`Integral`): bracket and system barline, full instrument names on the first system and abbreviations after, clef and key signature on every system, time signature on the first only, bar numbers over every barline, boxed rehearsal letters at system starts, double and repeat barlines, a final barline, and — where an engraver puts them — the title, the treatment as a subtitle, the opus line and the **plate number**, which is `identity.fingerprint[..10]`. §7.4.5's five required fields are covered by four of those: the filename is the title, the fingerprint prefix is the plate number, and the format/arch/size line sits under the key with the engraver's imprint (`score v1 · exeviz <version>`) at the foot — because an `Integral` caption that carries four of five is the defect PR 23 shipped and review caught.
- The page carries a faint two-octave mottle (±2 levels out of 255) so it reads as printed stock rather than a screen fill.

**Engraving failures worth not repeating:** slurs belong outside the noteheads on the side away from the stems and clear of *every* note in the group, not just its ends; a trill 3 sp above a notehead and a dynamic 4.5 sp below the middle line are the same `y` at a 9 sp stave pitch, so both clamp; the stroke font's digits are the one piece of type a musician looks straight at and a plotter's `4` reads as fake instantly, so the time-signature numerals are drawn (heavy stem, diagonal, crossbar); and the treble clef took three attempts, because it is the glyph that decides whether the page is believed.

**Authored:** the page format, the rastral solver's floor, the instrument naming convention, the closing held chord (§13.3).
**Sparse subjects:** the bar count is chosen so the plate is full, so a small binary gets a shorter piece printed larger rather than a thin page. `kernel32`'s opening is thin — **four bars in which 3, 4, 5 and 4 of its six staves rest**, full from the fifth — because the front of its `.text` is a field of leaf thunks; that is truthful, it does read at a glance as a thinned band, and it is kept. Which staves rest is the interesting part, and it is nearly what this line said for two revisions: bar 1 is *Violini ripieni* over the two basses, **bar 2 is the two bass staves alone and bar 3 the contrabasses alone**, and bar 4 is the solo violin over the contrabasses. So the opening is four bars rather than three and **two** of them are the basses by themselves (§11.8.1 rule 4 — and the instrument clause beside rule 1, because the first correction of this sentence was made with a tool that counted resting staves and could not name one).

A thin opening is common rather than exceptional — over the thirteen subjects this plate draws it runs from **0 to 20 bars**, and `ls` and `bat` have none. At the sparse end it does produce a nearly empty page: `pe32-i386.dll` is 2 canonical functions and **24 noteheads over 21 bars** of Adagio, so 20 of its 21 bars are half empty or worse and its lower systems are whole-bar rests almost throughout. That is §7.2.3 tier 3 — *a small program has less in it* — stated for this plate rather than hidden: the page is honest, and it is nearly blank.
**Bandwidth:** a *summary* with one unusually literal dimension. Bar boundaries fall at equal **instruction counts** over the whole binary, so every piece covers its binary end to end and a shorter piece samples it more coarsely rather than truncating it; note *durations* are drawn from the exact `len_hist` of the function owning that window; note *order* is fingerprint-seeded (§13.10 states this limitation and what would fix it).
**Caps:** staves 4–6; bars bounded by the page; see §13.5.
**Seeds:** `"voices"` (in `score::build`, where the note ordering is drawn) and `"paper"` (in the engraver, for the mottle). The split is the §13.1 invariant expressed in seed names: the model's randomness and the page's are different layers because they are different decisions.

### 7.14 Plate — girih (`PLATE_VERSION` 1)

A shrine door: quasiperiodic tiling, woven strapwork, gilded rosettes, every line meeting exactly. `Tier::Bytes`, `FurnitureMode::Integral`, `CostClass::Medium`.

**The tiling** is a **de Bruijn multigrid**: `m` families of parallel lines with normals at `π·j/m`, family `j` at `x·e_j + γ_j ∈ Z`. The dual of the arrangement is a tiling; each crossing of two grid lines becomes one rhombus with edges `e_j` and `e_l`. The important property is not the aperiodicity, it is the arithmetic: **a tile corner is an integer vector `K ∈ Z^m`** and its position is `Σ K_p·e_p`, so two tiles sharing a corner compute bit-identical coordinates for it. Nothing accumulates; the tiling does not *nearly* close; there is no tolerance anywhere in it.

**Merging is where the great rosettes come from.** A pure rhombic tiling has only rhombi and no rosette — one scale of motif, everywhere. The classical decagon is recovered from the grid side: when `q > 2` grid lines pass close to one point, the `C(q,2)` rhombi they generate are exactly the rhombic dissection of a **zonogon** with `q` generators, a `2q`-gon; for `q = m` with equally spaced directions that is a regular decagon (`m = 5`) or dodecagon (`m = 6`). So near-concurrent crossings are clustered and the zonogon emitted instead of its pieces — and the shape is *exactly* regular whether or not the concurrency is exact, because the corners are still integer vectors. **The tolerance decides only which rhombi merge, never where a corner lands.** (Forcing exact concurrency by pinning `Σγ_j` to an integer is over-determined, measure zero, and returns a tiling of nothing but rhombi.) Two guards, both learned from visible holes: a cluster merges only when **all `C(q,2)` pairwise crossings are present**, and only when **no grid line from another family passes through the cluster** — the zonogon's base corner is read off the arrangement cell the cluster sits in, and a stray line puts different members in different cells, sliding the polygon one edge sideways and tearing a hole in the tiling. For `ls` this yields 872 rhombi, 250 hexagons and 5 regular decagons; `kernel32` 1,313 / 255 / 19 octagons / 1 dodecagon; `bat` 1,280 / 291 / 26 octagons.

**The strapwork** is **polygons-in-contact** by Hankin's rule: at the midpoint of every tile edge two straight lines cross, each at the contact angle `θ` to the edge, and each sends one ray into the tile on either side. The two rays are *collinear*, so a strap runs dead straight through every crossing and continuity across a tile boundary is exact by construction rather than by snapping. Inside a tile, **the two rays that head for a given corner are the ones that meet** — always, at the point on the corner's bisector at `(L/2)·sin θ / sin(α/2 + θ)` — so every ray is consumed exactly once and the motif is a property of the polygon rather than of a search. (Greedy nearest-intersection matching, the obvious alternative, pairs rays across tiles' waists and produces a chain of separate links.) Contact angles are the classical families `θ = π/2 − k·π/(2m)`; not all `k` are usable, because once the motif's reach passes the far corner of the *thinnest* rhombus it spills into a neighbour's, so the plate computes the reach and offers only the families that stay inside.

**The weave alternates by proof, not by repair.** The strap network is a plane graph whose every vertex has even degree — 4 at a crossing, 2 at a corner — so its faces are two-colourable. Colour them, then: *the strand leaving a crossing along half-edge `h` passes over iff the face on the left of `h` is black.* Walking a strand from crossing `c` to `c'`, the 2-valent corners do not split faces, so the face `L` on its left is one face for the whole run; at `c` the rule reads `colour(L)`, and at `c'` the continuing half-edge is one quarter-turn round the vertex where the checkerboard has flipped, so it reads the opposite colour. Over, under, over, under, with no repair pass and no possibility of two overs in a row. Data enters as the **phase** — which colour class counts as black, from the parity of `opclass_totals` — and flipping it inverts the whole weave consistently. Per-crossing data control and strict alternation are mutually exclusive; alternation is what makes it look woven, so the data gets the global phase.

**Planarisation.** Once `θ` exceeds a rhombus's own acute angle the motifs at opposite corners genuinely cross mid-tile. That is correct strapwork — but only if the crossing is a **vertex**; left implicit it makes a self-intersecting face that fills as a bow-tie and leaves a triangular hole. Every intra-tile intersection is split into a node, and being 4-valent the weave rule covers it unchanged.

**Colour is by shape, not by position** — every 30° rhombus in the field is the same colour and every great star the same gold, which is what keeps a hand-cut mosaic coherent across two metres of wall. Compartments are the strap network's own faces and classify themselves:

| compartment | is | gets |
|---|---|---|
| all its links from one rhombus | the rhombus interior | ground colour by rhombus type — slot 0 is always the *fattest* (most numerous) rhombus, slot 1 the thinnest, which is a sliver whatever the symmetry order and so can carry a hot accent |
| all its links from one merged polygon | a hexagonal/octagonal motif | the secondary |
| links from several tiles | the star ringing a tiling corner | by point count: 3–4 recede into the ground, 5+ take the secondary |
| chosen as a rosette | a great rosette | gold, plus concentric inner rings |

Four schemes — **lapis** (night shrine door), **turquoise** (Timurid), **mamluk** (deep blue and gold on cream), **ink** (line-work on paper, gilding only on the rosettes) — selected by sketch lane 0. Across all four, **the strap is the only near-white thing in the panel**, so the interlace always reads as a net laid over compartments instead of dissolving into them. Colouring compartments by their boundary-crossing count is plausible and wrong: background compartments have many crossings, so every version of gold-by-count makes gold the ground.

**Rosettes and border.** The tiling is built well past the panel and the view centred on its largest merged polygon, which is gilded and given three concentric rings; elsewhere the gilded set is the largest merged polygons and biggest stars inside the frame, **as many as the call graph has heavily-called centres**, ranked against weighted in-degree, with the number of rings a rosette gets standing for how central the routine it marks is. Inner rings are the star's *own* outline shrunk toward its centre, so they cannot drift out of register. The **border** is four straight interlace runs plus a woven octagram medallion at each corner; runs start and end *on* a crossing, flush with the medallion's square, so the running motif stops and a knot takes over, which is how a real border turns a corner. Both the runs and the medallions carry an even number of crossings so their alternation closes, and the repeat is pinned to the band's own width so the border motif is always finer than the field's. (A single mitred interlace loop around the panel is geometrically defensible and visually a mess; a gilded petal wreath around the central rosette reads as a muddy brown flower and was cut.)

**The symmetry order is an identity draw, and is labelled as one.** The prototype took `m` from `fingerprint[16]` blended with fan-out, and its author's own note is that he chose *which* byte after seeing that it separated his three subjects. An earlier revision of this document replaced that with two "measured ratios" — `r_ext = imports/(imports + canonical_function_count)` and `r_fan = clamp(max(callees_out)/16, 0, 1)`, quantised from `s = 2·r_ext + r_fan`. **Measured over 22 real binaries, that rule is degenerate**, and the measurement is worth recording because it is the reason the rule is gone:

- **`r_fan` is dead.** It saturates at 1.0 on 21 of the 22 (the exception is a 7-function launcher stub, where it *lowers* `s`). A clamp divisor of 16 asks "does this program contain any function with ≥ 16 distinct callees", which is true of essentially everything; the corpus median of `max(callees_out)` is ~90. One of the two ratios contributed nothing.
- **`r_ext` does not measure foreignness, it ranks smallness.** `kernel32.dll`, the one PE forwarder in the set, scores 0.250 — *below* `/bin/ls` at 0.263 — while `gzip` (63 functions) tops the ranking at 0.568 and `vim` (7,977) sits near the bottom at 0.029. The stated intuition ("a forwarder DLL sits high; a static binary sits near zero") is contradicted by the first corpus it met.
- **The two demo subjects collapse.** `ls` and `kernel32` differ by 0.026 on a range of 1.5, so any separating threshold lives in a 1.7%-wide window — *more* overfitted than the fingerprint byte, not less.
- **The acceptance criterion did not catch any of that.** "No order takes more than 60% of the corpus and none fewer than 15%" is satisfiable by any strictly monotone statistic, including a random one, by placing the thresholds at corpus quantiles. It tested the thresholds, not the rule.

The shipped rule is therefore: **`m = 4 + (lane₂ mod 3)`** — 8-, 10- or 12-fold from sketch lane 2, whose §6.4 meaning is the coarse structural tier: a small-cardinality choice a plate must keep stable across rebuilds, which is exactly what a symmetry order is. This is honest about being an identity draw rather than a measurement, and it is a real improvement on the prototype for a reason that has nothing to do with taste: **a MinHash lane is stable under small change and a fingerprint byte is not.** `fingerprint[16]` avalanches on a one-instruction edit, so two builds of the same program get unrelated symmetry orders and the panel's family resemblance — the property §5 exists to provide — is destroyed at the plate's most structural parameter. Lane 2 survives an f-fraction code change with probability ≈ 1 − 2f (§5.5). The prototype's mechanism was the right *kind* of thing labelled wrongly; this is the same kind of thing labelled correctly and drawn from the source designed for it.

`m = 7` (14-fold) is **not offered**: the rhombus set at 7 is varied enough that the strapwork reads as crackle glaze rather than geometry, and the tradition uses 8, 10 and 12 anyway.

**Palette selection is lane 0 alone**, dropping the prototype's `fingerprint[2]` blend, for exactly the same reason: a scheme that changes on every rebuild is not a family resemblance. This is a deliberate change from the prototype and it moves two of the three demo panels' colours.

| parameter | source |
|---|---|
| symmetry order `m` | `4 + (lane₂ mod 3)` — an identity draw (above) |
| **grid offsets `γ_j`** | coarse half `frac(splitmix64(lane[4 + (j mod 4)] ⊕ j) / 2⁶⁴)`, fine half `"grid"` layer noise |
| contact angle family | opcode mixture: `(control + 2·simd) / total` |
| tiles across the panel | function count (13–16 on the demo subjects) |
| merge tolerance | peak section entropy, scaled by `5/m` |
| strap width | mean cyclomatic complexity |
| rotation | sketch lane 3, over one symmetry sector |
| palette scheme | sketch lane 0 |
| rosette count | `call_edges` count |
| weave phase | parity of `opclass_totals` |
| border repeat | import count |

**The grid offsets are the load-bearing input**: they select which tiling out of a continuum you get — where the decagons land, which vertex configurations occur, the whole large-scale rhythm — and they come mostly from the MinHash lanes, so two related binaries make related panels while two unrelated ones cannot make the same one. There are `m` ∈ {4, 5, 6} offsets and only four per-plate lanes, so `γ_4` and `γ_5` reuse lanes 4 and 5; mixing the lane with `j` through `splitmix64` before folding to the unit interval is what keeps `γ_4` from being `γ_0` — without it the two families would be exactly coincident and the tiling would degenerate to a lower symmetry. **Both halves of that rule differ from the prototype**, which read `sketch[j mod 8]` and folded it as `(lane mod 100_003)/100_003`: the lane choice because lanes 0–3 carry fixed global meanings (§6.4) and a plate may not quietly repurpose them, the mixing because of the degeneracy above. Since the offsets are the load-bearing input, this changes the tiling of every panel, and it is on the Unvalidated list with PR 14 named.

**Degradation with no code tier.** Six of girih's parameters read the code tier, so `Tier::Bytes` obliges the plate to say what happens when it is empty (raw salvage, or an ISA with no Tier 2). Every fallback below is a byte-tier statistic of the same shape, and none of them can divide by zero: `m` needs nothing (lane 2 exists for both identity kinds, §5.6); the contact-angle family takes `(high-entropy + code-unclaimed bytes)/file_size` in place of the opcode mixture; tiles-across takes the class-run count in place of the function count; strap width takes its floor constant 0.09 in place of mean cyclomatic; rosette count takes the section count (or 6 when there are no sections) in place of the call-edge count; the weave phase takes the parity of the digram field's total in place of `opclass_totals`. A salvaged panel is a real panel — the tiling and the strapwork never needed the code tier — with a density and an angle chosen from the byte landscape.

**Authored:** centring the view on the largest merged polygon (a composition device, not a measurement — the polygon is genuinely there and genuinely where the binary put it, but the panel's focus is chosen by the renderer); the four schemes; the border's corner medallions.
**Sparse subjects:** unaffected; panel density is set by tiles-across, which is a slow function of the function count.
**Unvalidated:** `m` from lane 2 and the palette from lane 0 alone both change which panel each demo subject gets; neither has been rendered (§ Unvalidated in this revision).
**Bandwidth:** *thin*, and it is stated in the plate's `description()`. The class map and section table barely reach the panel — colouring tiles by the semantic class of the address region they stand for was tried and makes confetti, because a tile panel that changes colour by position stops being a tile panel — so the byte data arrives only through the entropy → merge-tolerance path, and the call graph only through the rosette count. Eight scalars plus four to six grid offsets carry the whole panel. This is a defensible aesthetic call and a real reduction, and both halves of that sentence are true.
**Caps:** tiles ≤ 8,192; compartments ≤ 32,768; crossings ≤ 32,768. Reported as `girih_tiles`, `girih_compartments`, `girih_crossings` — three names, because §12.3 gives the row three caps and the plate can bind them independently; none binds at any reachable parameter today (§11.8.1 rule 3).
**Seeds:** `"grid"`.

### 7.15 Plate — murmuration (`PLATE_VERSION` 1)

The program as a frozen swarm: one bird per function, simulated in 3-D, photographed. `Tier::Code`, `FurnitureMode::None`, `CostClass::Medium`.

**Initial condition.** Birds are laid along a single heading with position proportional to their **rank in address order**, plus a bounded offset, and given a common initial velocity — so the flock starts as one coherent stream whose internal ordering *is* the address space, and file neighbours begin as flight neighbours. Everything after that is the rules.

**Per-step forces**, each quoted as a multiple of one acceleration ceiling `max_acc` so they are directly comparable:

| force | law | weight |
|---|---|---|
| separation | `Σ −d̂/‖d‖²`, scaled by mean spacing into a dimensionless crowding number, capped at 6× | 1.10 |
| alignment | `unit(mean neighbour velocity) − unit(own velocity)`, × the bird's `follow` | 1.30 |
| cohesion | `(neighbour centroid − p)/r_coh`, × the bird's `follow` | 0.35 |
| **call-graph springs** | per edge, saturating pull toward a rest length of 1.2 spacings | 0.55 |
| wind | five low-frequency shear-wave modes, × the bird's `lead` | 0.25 |
| shear | a traceless linear field in a seeded frame: stretch ×1.0, squeeze ×−0.55/−0.45 | 0.55 |
| swirl | global rotation about a seeded axis, × the bird's `loop_depth_max` | 0.55 |
| roost | weak, quadratic in radius, always on | 0.22 |
| containment | quadratic, engaged only outside 1.6 initial radii | 0.50 |

Radii are quoted in units of the flock's **mean spacing** `(4/3·π·r₀³/n)^(1/3)` — separation 1.25, alignment 2.6, cohesion 3.4 — so a 327-bird flock and a 4,265-bird flock obey the same rules at their own scale (§7.2.3's gauge, in its purest form). Integration: sum, cap total acceleration at 2×`max_acc`, limit the **heading change** to the bird's agility, relax speed toward its cruise, step. Neighbour search is a uniform 3-D grid built by counting sort, so buckets are in ascending bird index and iteration order is fixed.

**Separation must be a pressure, not a direction.** `w_sep · unit(sep)` has the same magnitude at every gap, so it holds no reserve: the equilibrium spacing is set by whatever compression happens to be applied rather than by the law, and in any regime where the compressive forces exceed `w_sep · max_acc` the gaps close with nothing to stop them. At v1's own weights that regime is not reached — separation 1.10 against cohesion 0.35 — and on `/usr/bin/ls` the two laws' nearest-neighbour spacing measures 0.923 against 0.829 at the freeze (**10.2%** apart) and 1.163 against 1.089 after eighteen times the flight (**6.4%**); the difference is **not** a matter of time. Drive cohesion to 4.0 and the failure is the one the law predicts: nearest-neighbour spacing 0.671 → 0.338, local density ×3.9, with the flock's extent down only 39% — a packed flock, not a point. The pressure law's repulsion grows as the inverse square of the gap, capped at 6× for numerical safety alone, so its equilibrium spacing is a property of the rule at any weighting rather than of the weights it is used with.

*Every figure in that paragraph is measured on `/usr/bin/ls` at 2048², and `examples/murmuration_sweep`'s `driven`, `long-20` and `long-40` rows reproduce them.* It replaces a sentence that read "`w_sep · unit(sep)` does not grow as birds get closer, so cohesion always wins **eventually** and the flock collapses to a point", which was lifted verbatim from `PROTO-11`'s "what failed" list and is false at v1's constants in both halves: flown eighteen times longer than the freeze the direction law sits at 1.089 nearest spacings against the pressure law's 1.163 — no trend, no runaway — and where cohesion *does* win the result is a packed flock rather than a point. The plate's own control test measures the same axis on a 900-bird synthetic subject and gets 1.1348 against 1.1212, i.e. 1.2% apart with the direction law *looser* where `ls` has it 6.4% tighter: the two subjects disagree about the sign, which is the strongest available statement that there is no trend to find. §11.8.1 rule 4 carries the general hazard.

**How the call graph enters.** Each function→function `CallEdge` is a spring between its two birds with weight `1 + ln(count)` and rest length 1.2 spacings. The pull **saturates** — `clamp((‖d‖−rest)/(3·rest), −0.6, 1.0)` — each bird's spring sum is normalised by `1/√(1+degree)`, and the total is capped at 1.5×`max_acc` before the generic rules are added. Without all three, the graph is not a sculpting force but a collapse (the first render was two black balls and a few birds flung across the frame on 800-pixel arcs). With them, tightly-coupled clusters condense into knots while unrelated subsystems only feel generic flocking and stream apart; the control render with springs off is a smooth sausage of almost uniform density, and springs on grow a dense vortex core with a shoal peeling off it.

**Per-bird character**, all ranked to `[0,1]` across the binary so the mapping is scale-free:

| trait | from | effect |
|---|---|---|
| cruise speed | `instr_count` rank | 0.58–1.43 × base; also sets **streak length** — motion blur is a shutter |
| agility (rad/step) | `cyclomatic` rank ÷ `claimed_len` rank | 0.28–1.78 × base; low-complexity heavies fly straight, twitchy small functions curl |
| inverse mass | `claimed_len` rank | big functions respond slowly to steering |
| `follow` | `callers_in` vs `callees_out` | a much-called hub weights alignment and cohesion hard — it sits in the core |
| `lead` | the same, inverted | a dispatcher feels the wind most — it is out on the leading edge |
| orbital bias | `loop_depth_max` | deep loops orbit the swirl axis |
| stroke width | `claimed_len` rank | 0.45–1.60 × base |

**The wind field is seeded in v1, and the derivation is specified as v2.** The prototype's five shear-wave modes take their directions and wavelengths from the `"sky"` layer seed: deterministic and binary-specific, but not *meaningful* — the plate's author named this the largest piece of unexploited `Features` in the plate, and an earlier revision of this document promoted his suggestion into v1. It is going back out, for a reason that is about process rather than about the idea: **v1 ships what has been rendered.** A derived wind changes every pixel of a plate whose current form was reviewed and approved, it has never been drawn, and it would land in the middle of an eleven-PR merge train where nobody could tell an improvement from a regression. It is also a genuinely delicate thing to get right — the first draft of the derivation, when written out to the standard of the rest of this section, was missing the transform, the bin count, the resampling rule, the bin→wavelength map, the detrending (without which bin 0 dominates every spectrum and all five modes are DC), the amplitude scale, and the behaviour when the curve is flat.

Specified, so that PR 18 or a later PR can take it as a `PLATE_VERSION` event if a render supports it:

```
resample values_q to a fixed 512 samples by coverage-weighted mean (§7.3.4's rule)
subtract the mean                                   // else bin 0 is every mode
X = real DFT to 256 bins, via a committed 512-entry cos/sin table (§10.11)
select the five largest |X_k| over k ∈ [1, 255], ties to the lower k
wavelength L(k) = clamp(2·r₀/k, 0.4·r₀, 4·r₀)       // in flock radii
amplitude  A    = w_wind · min(1, MAD_q / 512)      // MAD of values_q, in 1/512-bit units
if fewer than five bins are non-zero, or MAD_q == 0: no wind — a flat entropy
   curve is still air, and the flock is then shaped by shear and swirl alone
directions remain seeded from "sky"                 // a direction has no measured analogue
```

Everything in that block is output-defining, which is why v1 does not carry it on the strength of a sentence.

**Palette provenance: authored** (§7.2.5). The three Oklch stops, the near-neutral middle, the cubic glow's falloff and the two slab lightnesses are chosen values, identical on every binary; the LUT is a fixed gradient and the only thing the fingerprint decides about the sky is where the glow sits. An earlier revision listed this plate's sky under *computed*, which its own Authored list — "the dusk palette" — already contradicted.

**The freeze moment.** A fixed tick count is the wrong clock: boids are only stable if a bird moves a small fraction of its own spacing per step, and spacing shrinks as `n^(−1/3)`, so 350 ticks flies a 327-bird flock two and a half times further, in flock-diameter terms, than a 4,265-bird one — measured, `ls` at 350 was an over-condensed knot while `bat` at 350 was still opening. The freeze is quoted in **flock radii flown**, and the tick count derived:

```
steps = round(travel_radii · r₀ / (speed · spacing)),    travel_radii = 2.20
```

which resolves to 99 steps for `ls`, 202 for `kernel32` and 233 for `bat` — still a pure function of the bird count. **2.20 is the single most consequential artistic constant in the plate**, and the window is narrow: at 0.9 radii the flock has barely reorganised and is a soft round oval (the "featureless blob" failure); at 2.2 the shear has stretched the cloud, the springs have pulled a vortex core out of it and a shoal is peeling off downstream; at 5.0 the form has relaxed toward a fat diagonal lozenge; past about 8 everything is one blob again because roost and cohesion win. The usable range is roughly 1.5–3 radii.

**Rendering.** Each bird's last 14 positions are projected, then walked back from the head by a **screen-space** length (`0.95 × on-screen mean spacing × speed ratio`) — quoting the streak against the flock's own spacing is what lets one rule photograph both flocks. The streak is rasterised as **one distance field over the whole polyline** with a compact quartic falloff, half-width tapering 0.30→1.0 head-ward and intensity as `f²`; chained capsules double-count their joints in an additive buffer and turn every stroke into a string of pearls. Birds are sorted into three equal-count depth slabs and painted back to front into a 2× supersampled additive buffer, each slab tone-mapped `α = 1 − exp(−9.5·density)` and composited with its own ink (L 0.66 for the far slab, veiled by haze; L 0.13 for the near one) — Beer–Lambert giving the hard core and the wispy edge from one buffer. **The absorption is 9.5 and the prototype's was 5.5, and the difference is the space rather than the tone.** §7.4.4 names this plate among those whose shading is "specified in linear light with one sRGB encode at the end", and the prototype mixed its slabs on 0–255 sRGB codes; the same α over the same density is lighter in linear light against this plate's pale sky. Measured at 2048² as the mean |ΔY| over inked pixels against the plate's own ground, on `ls` / `kernel32` / `bat`: the prototype reads 83.71 / 91.85 / 101.51, its own constants in linear light read 65.35 / 70.28 / 79.62 (−21.9% / −23.5% / −21.6%), and 9.5 reads 83.99 / 90.91 / 100.96 — the rendered and approved tone, restored to within +0.3% / −1.0% / −0.5% **of the mean**. The two blends are not related by any constant, so that is an equality of averages and not of pixels: compared pixel for pixel on `ls`, the shipped render and the prototype's differ on 3.67% of the frame (153,959 of 4,194,304) by −13.1 to +17.3 codes, median −2.0, mean −0.49 — a small redistribution — against the 5.5-in-linear control, which differs from the prototype by a mean of **+19.65** with a 99th percentile of +60.3, i.e. a uniform lightening of every inked pixel. This section adopts the shipped value, so the deviation is discharged rather than outstanding (§2.4, and §7.3.7's precedent for adopting the code's number). The ground is a three-stop dusk sky through a 512-entry LUT plus a broad **cubic** glow (quadratic falloff leaves a visible ring; cubic is C¹ at the rim), with a ±0.5-code indexed dither against banding. A straight Oklch blue→gold sky runs its short hue arc through green and reads as a fault; the middle stop is near-neutral.

**Framing is measured, not chosen — and then one rule is authored.** The flock's covariance is eigendecomposed (fixed-sweep Jacobi) and the two principal axes of largest variance become the screen plane, so the swarm is always seen broadside and never end-on; scale comes from a 1%-trimmed span, and a hard no-clip guard — padded by the longest a streak can be, not just by head positions — slides the frame so the full extent stays inside a 0.86 box, centring the *mass* rather than the union of the robust and full boxes. Eigenvector **signs** are fixed from the skew of the position distribution, which both stops the camera flipping between subjects for no visible reason and puts the massive end low-left with the thin end streaming up-right.

**Authored:** the skew rule (every subject composes mass low-left, stream up-right), the ±17° tilt range from lane 3, the dusk palette, and — in v1 — the wind and shear fields' directions and wavelengths, which are seeded rather than derived (above). The prototype's own criticism stands: a viewer seeing all three subjects together notices the house style before the differences. Choosing among three or four framings by a measure of the flock's own asymmetry is the v2 fix.
**Sparse subjects:** 327 birds cannot make smoke. The gauge handles it — an early freeze (99 steps), a fit that zooms in so each bird is a large legible mark, and an enormous sky — and the result is a minimal photograph rather than a thin one. It is honestly a *different kind* of picture from the dense subjects, which is the limit of what the gauge can do.
**Known limit:** the core is never opaque. With 4,265 birds the densest column is perhaps 20 birds deep, and even with strokes sized to the spacing that tops out near 60% coverage; raising absorption darkens the core barely and muddies the fringe. Real murmuration photographs have 50,000 birds. This is a property of the data, and the plate does not reach the tonal drama of its references.
**Bandwidth:** a *map*. One bird per function up to the cap, one spring per call edge, and seven per-bird traits each from a distinct `Features` field. It is the highest-bandwidth of the process plates — and the air is not part of that: the wind, shear and swirl fields are seeded in v1 (above), so they carry the fingerprint and nothing else. `kernel32` is nonetheless its weakest subject for an honest reason: 83% of its 2,796 functions have no call edge at all, so the graph shapes almost nothing and what remains is generic flocking — a handsome picture of a DLL that is a bag of unrelated exports, which is true.
**Caps:** birds ≤ 20,000 by (`instr_count` desc, `entry_va` asc); springs ≤ 65,536 by (`count` desc, `from` asc, `to` asc); trail 14 positions, a **fixed count** rather than a cap on data — annotated as such in §12.3's row, beside interference's 3,000 emitters and marbling's 2,000 drops. Reported as `murmuration_birds`, `murmuration_springs`, and the trail is not reported: the freeze clock's floor is 24 steps, so a flight always discards earlier positions, an empty code tier exits 3 before a render happens, and a third name would therefore appear in `exeviz:caps` on every PNG a user can produce — the always-reporting channel §11.8.1 rule 3 calls vacuous.
**Seeds:** `"flock"`, `"grain"`, `"sky"` — the prototype's own three (§6.1). The wind, shear and swirl fields are all drawn from `"sky"`; they are one seeded air, not three.

### 7.16 Plate — astrograph (`PLATE_VERSION` 1)

The orrery's sky, photographed instead of engraved: the same weighted axis, fold and disc, the same star population, its own flow, on a black ground, in light. `Tier::Code`, `FurnitureMode::None`, **`CostClass::Slow`** — declared `Medium` until PR 33a's prototype measured 33–39 s a sheet against the ≈ 3.7 s §7.16.7 priced (§11.8.1 rule 1's row 24).

The premise is already in this document. Open Question 1 records that the orrery was prototyped on two grounds and §7.8's *Authored* list carries its author's verdict — "the indigo ground is arguably the better *image*, and the paper ground is the better *engraving*" — and the question was closed for a process reason, that variants double the golden set, rather than an aesthetic one. **This is not that variant.** A variant would be the orrery with its ink changed; this drops four of the orrery's nine mark families outright (the line figures and their names, the limb and its graduation, the entropy comb, the cartouche), converts a fifth from a one-ink halftone into a two-channel emission field, and takes the brightness of a sixth off a seven-step ladder. What it keeps is the *coordinate system*, which is not a plate.

**This section replaces a wholly different §7.16.** The first draft specified a nebula in byte-value space: the digram field as a medium, the trigram cloud as its provenance, an iso-entropy flow, and a computed emission spectrum. Its four cuts were confirmed by review and are recorded where they belong — §1.2 and §3.4 for the trigram cloud, §11.8.1 rule 1 rows 13–17 for the five of its own claims that measurement and review then falsified. What is left of it here is §7.16.5, because the ruling against its palette declaration governs this plate too — and because that ruling turned up a defect in the plate it cited as precedent, which is now recorded as debt against sediment rather than routed around.

**`astrograph`** — a telescope built for photographing the sky, and the instrument that replaced the engraved planisphere for exactly this purpose. The set names things: a tapestry, an orrery, a loom, a manuscript, a score. This one names the *other instrument*, which is the whole relationship: **an orrery is a machine that models the sky and an astrograph is a machine that photographs it**, and a reader who sees the two ids together learns the relationship before reading either section. It is also unambiguous in a way the alternatives are not — it says both "sky" and "photograph" in one word.

Three rejected, because the reasons are short and the next person will propose them. **`plate`** is the right word and is unusable: every renderer in this project is a plate. **`nocturne`** and **`aurora`** are the two best evocative candidates and both are names of §7.4.2's eight palette families, so either would make "the aurora family on the nocturne plate" a sentence someone eventually writes. **`emulsion`** names the medium precisely and is the runner-up; it lost because the medium is the half that is *new* and the sky is the half that is *shared*, and a plate id should say what the picture is, not what changed about it — `exeviz plates` would print a line about an emulsion and not tell a user it is a sky.

#### 7.16.1 What it shares, and the promotion that makes sharing legal

Both plates need §7.8's projection entire: **the weighted offset axis → the Hilbert fold at order 12 → the advected divergence-free flow → the Shirley–Chiu concentric square→disc**. §7.2.6 forbids the second copy — "a plate may not reach into another plate's module; shared code moves to the foundation with a `FOUNDATION_VERSION` bump or it does not move" — and a second *implementation* would be worse than a reach: the two plates would place the same byte at two points and the sibling relationship, which is the only reason this plate exists, would be false.

Half of it is already foundation. `plates/orrery/project.rs`'s own header says so: stage 2 is `field::hilbert` and stage 3 is `field::noise`'s `Curl` and `fold_unit`, "two of the four are foundation and two are the plate's". What moves is the other two plus the composer:

| item | today | after |
|---|---|---|
| `Axis` — the monotone piecewise-linear offset→sky map, both directions | `plates/orrery/project.rs` | `field::sky` |
| `is_code_class` — which of §3.6's thirteen classes weigh as code | same | `field::sky` |
| `to_disc` — Shirley–Chiu concentric square→disc | same | `field::sky` |
| `Projection` — the composer, and the fold order it applies | same | `field::sky`, with the order a **parameter** rather than a constant |
| the two weights, 1.0 and 0.34 | same | **stays plate-local, in both plates** |

**The weights stay plate-local, and that is the load-bearing part of the plan.** `project.rs` calls the 0.34 art in as many words — "it decides how much of the sky a relocation table earns" — and §7.2.6's line is numerics that are *right*, not art that is *tuned*. Promoting the constant would move a tuned number into the layer §11.9 prices at 143 goldens instead of 11, which is precisely the trade that section warns against. So the *mechanism* is promoted and the *numbers* are declared by each plate. The fold order is handled the same way: a parameter of the shared `Projection`, declared as 12 by both. **One test covers both, and it is not an equality of constants**: project the same set of file offsets through both plates' *unwarped* placement — stages 1, 2 and 4, which is everything the promotion shares — and assert the coordinates are bit-identical. That is strictly stronger than asserting `0.34 == 0.34`, because it fails for any divergence in the axis, the class predicate, the order or the disc map and not only for the two numbers a reader would think to check. It is also the only registration claim this plate makes, the warp being its own (below).

**The promotion is its own commit and must be proved pixel-neutral for the orrery.** The precedent is exact and there are two of it: `PR 15a: promote the Hilbert curve into field/, moving no pixel` and `PR 16a: promote the chamfer distance transform and the curve's inverse`, each landing the foundation half of a plate before the plate, each asserting that every committed pixel row stayed green with no table regenerated. The same three conditions apply here: the arithmetic is unchanged, the orrery's **12 pixel goldens, 4 provenance goldens and 4 flatness rows** come back byte-identical, and the ignored full leg is run rather than assumed. It is **not** a `FOUNDATION_VERSION` event, by the PR plan's Phase A item 3 — a shared change that provably cannot move a pixel is not one, and "provably" means the golden set says so.

> **The pixel and provenance counts in that sentence were 11 and 2 and are 12 and 4, counted in the committed tables by the PR that had to satisfy them** (§11.8.1 rule 1's row 31). They were read off §11.3's *policy* — eleven pixel goldens and two provenance goldens per plate — and this plate is the one the policy under-counts most, for two separate reasons that are both §12.3's. It is the **only** cap-size witness in the harness (`CAP_SIZE_WITNESSES` is one entry long: `orrery` on `elf64-x86_64-sparse.elf`), so that fixture is rendered at 512² *and* 2048² to show `orrery_stipple` binding at one size and not the other — **that** is the twelfth pixel row and the fourth provenance row. The third provenance row is the ordinary one every plate with a distinct `exeviz:caps` value gets, at 512²; `cartography`, `manuscript` and `score` each have three for that reason alone and are not size witnesses. The flatness figure, 4, was right. **The general form is worth more than the correction**: a per-plate obligation quoted from a policy is a prediction, and the tables are the measurement — `pixels.txt` holds 152 rows against the policy's 132 for twelve plates and `provenance.txt` 29 against 24, and **the two gaps have different contents, which the first draft of this sentence ran together** (§11.8.1 rule 1's row 33): the pixel gap of 20 is 19 sweep rows plus the one cap-size witness row and *nothing else*, since `cartography`, `manuscript` and `score` carry exactly eleven pixel rows each; the provenance gap of 5 is those three plates' extra caps row plus the orrery's two. §11.9's 143 is labelled as computed from the policy at thirteen plates and is left alone here, but it is the same gap and the section owes a recount; that is debt, not a correction this PR made. *(Discharged by PR 33c, which had to count the tables anyway to state its own obligation: at thirteen plates they hold 163 pixel rows and 31 provenance rows, and the two gaps are unchanged at 20 and 5 because the thirteenth plate is neither a sweep, nor a size witness, nor a plate with a distinct `exeviz:caps` value.)*

**Do not redesign the flow** — inherit the *construction* and draw your own field. Stage 3 took three attempts and two review rounds (§7.8), and its guarantee — `det J < 0` on 0.00% of the square, verified by `the_warp_never_folds_the_square_over_itself` with both rejected maps kept as live controls — is the reason "position from address" is true. The construction, the ladder, the integrator and the guarantee are inherited unchanged. **The field is not, and R1 said it was, which was false of §6.1 rather than merely optimistic.** `layer_seed` is `derive_key("exeviz seed v1 {plate} {layer}", fingerprint)` and §6.1's whole point is that "each `(plate, layer)` pair gets an independent 256-bit seed", so `astrograph`/`warp` is not `orrery`/`warp` and never was: the two plates draw different flows from the same fingerprint, and R1's promise of bit-identical disc coordinates was unbuildable.

Three repairs were considered and two were rejected on price. Deriving the warp from a foundation-owned context — `field::sky` rather than a plate name — is the principled one and it **moves every orrery pixel**, costing a `PLATE_VERSION` bump, eleven re-cut goldens and a re-proof on a shipped and reviewed plate, in exchange for a property nobody has asked for. Having the astrograph pass the orrery's own context string buys the same registration for free and leaves a trap: renaming a plate would silently change another plate's picture. So:

> **The astrograph draws its own warp, from its own `"warp"` layer, and the plates are not registered.** An orrery is a machine that models the sky and an astrograph is a machine that photographs it; two instruments have two optical distortions, which is what instruments have. §6.1 is untouched, and the promotion stays pixel-neutral.

**What that costs, measured.** §7.8's flow has a realised peak displacement of 0.0554 of the square, 114 px at 2048². Reimplementing the ladder — four octaves at frequency 2.30, lacunarity 3, persistence 0.62, eight midpoint steps, rescaled to that peak; the lattice hash is not the tree's, so these are the statistics of the difference and not the tree's own numbers — two independent draws put the same point **63.6 px apart at the median, 116 px at the 90th percentile and 218 px at the worst**, with only 7.5% of the square landing within 20 px and 35.1% within 50 px. Against a star-field radius of about 880 px that is **7% of the radius at the median**: the two sheets are recognisably the same sky at the scale of a region and are *not* comparable mark for mark. A reader may say "that bright arc is the same arc"; a reader may not say "that is the same star".

**Nothing in the document forbids it, and one thing that sounds as though it might does not.** Key Decision 15's "six plates cannot disagree about where a function is" is about **address translation** — one shared `AddressMap` so that VA→offset has one answer — and not about canvas position, which already differs between every pair of plates in the set. What the two plates must agree about is the *offset*, and that is `AddressMap`'s, untouched by this promotion.

**And the promotion covers offset→disc only.** `field::sky` owns the axis, the fold, the flow construction and the disc. It does **not** own function→offset: that is `AddressMap` plus each plate's own choice of which functions to place and where in their range to place them, and it stays plate-private. A plate that wanted the orrery's star *selection* as well as its coordinates would be asking for something this promotion does not give.

> **Landed by PR 33b, moving no pixel — and making the fold order a parameter cost one line of arithmetic that this section did not price.**
>
> The four items are in `field::sky`, the two weights and the order are declared by `plates/orrery/project.rs`, and the plate's 12 pixel goldens, 4 provenance goldens and 4 flatness rows came back byte-identical with no table regenerated, on the fast leg and on `full_pixel_goldens_match`. The header sentence this section quoted — "two of the four are foundation and two are the plate's" — is retired with the module it described: all four stages are foundation now and what is plate-local is two numbers and an order.
>
> **The one thing that could not be a pure move is the lattice side.** `project.rs` held `FOLD_ORDER` and a `FOLD_SIDE` derived from it, and its own comment recorded why the pair is a hazard: spelled independently, changing the order alone left every mark still divided by 4,096, crammed the sky into one corner of the square and left every geometric relationship between marks exactly right — invisible to the tests that check those relationships, and found by mutating the order and watching nothing fail. A constant pair can be kept in step by a test. **A parameter pair cannot**, because the caller supplies one of them, so the shared composer derives the side in `Projection::new` and no caller can spell it. It derives it through `field::hilbert::side`, which clamps to that module's `MAX_ORDER`, rather than as `1 << order`. **What a raw shift does past 63 is worse than the "would panic" this sentence first said**, and `field/hilbert.rs`'s own comment had it right all along: it is "a panic in debug and *nonsense in release*, and neither is an answer" — this workspace sets no release `overflow-checks`, and release is how the tool ships and how the astrograph prototype is built, so the wrong-lattice-silently case is the one that would actually happen. The accurate version is the stronger argument for deriving the side, not the weaker one. **At order 12 — the only order anything in the tree passes — the two spellings are the same 4,096, which is what keeps the promotion bit-identical**; above order 16 they differ, and that is a behaviour this section is choosing rather than inheriting. `the_lattice_is_the_one_the_declared_order_asks_for` measures the realised pitch at four orders, and the mutation that fixes the side at 4,096 takes the order-6 pitch to **zero** rather than to 1/4096, because two consecutive cells of an order-6 curve indexed on a 4096-wide lattice land in the same cell.
>
> **Two smaller findings, both about what a promotion has to decide.** `place_unwarped` and `unfolded` were `#[cfg(test)]` inside the plate and are unconditional in `field::sky`: the first is the map this section's own cross-plate registration test compares between two plates, so it is API and not scaffolding, and `#[cfg(test)]` on a shared coordinate system would mean the registration claim could only ever be made from inside this crate. And the axis's `code_share` is now the only thing that reads the weights back out, which makes it the natural place to assert a plate's declaration reached the shared code — which is what `the_weights_this_plate_declares_are_the_weights_the_shared_axis_uses` does, rather than comparing 0.34 to itself.
>
> **The pre-promotion implementation stays frozen in git rather than resident in the tree, and `field/sky.rs`'s module documentation carries the recipe.** `ea3810c`'s `plates/orrery/project.rs` is a complete second implementation of the promoted arithmetic; standing it up beside `field::sky` and comparing bit for bit costs one `git show`, one `#[cfg(test)] mod` line and half a minute, and it covers 4,004 offsets over all thirteen `ByteClass` variants where the committed vector covers ten. It is the right instrument for a *question* and the wrong artifact to keep, because a control is only a control while it is frozen and a file in the tree is not. **PR 33c should run it when it wires the second plate**, alongside the cross-plate registration test.
>
> **The prototype's 66 digests are the second half of the proof and they hold.** `examples/astrograph_proto.rs` carried a deliberate second copy of all four items (PR 33a, because the promotion had not landed); it now consumes `field::sky`, its own copies are deleted, and every recorded digest in `PRESERVED_PANELS`, every row of `CALIBRATION` and every row of `TONE_LADDER` reproduces. That is a stronger statement than the orrery's goldens alone — and **it is not the statement this sentence first made, which was that the second caller runs "at different constants"** (§11.8.1 rule 1's row 32). It does not: every constant the prototype declares is bit-identical to the orrery's, its own comment says it inherits them, and a second caller at identical constants is precisely blind to the weight- and order-dependent divergence the parameterisation newly admits. What the second proof actually is: the same weights and the same order through an **independently written caller**, on a different seed, a different flow time, four subjects, two canvas sizes and a wholly different tone chain — so it catches any divergence that does not depend on the two numbers, which is every divergence in the axis, the predicate, the fold and the disc map. The two numbers are covered separately, plate-side, by the seam tests and by the recorded vector. It also discharges §7.2.6's no-second-copy rule for this file, which a promotion that left the duplicate in place would not have.

> **Amended again by PR 33b's review, in the two places the promotion opened and nobody had swept.** Neither moves a pixel; both are the promotion's own change being asked the question it asked of the fold order and not of anything else.
>
> **The weights are a parameter and had no domain.** Making them a caller's argument silently turned `Axis::build`'s own justification — "`total` is positive because every weight is" — from a fact about two module constants into an unstated promise about a caller. Measured: a non-finite weight made `at` return `NaN` from a function documented as returning `[0, 1]`, and `{1.0, −0.34}` gave a `code_share` of **1.515152** for a quantity documented as a fraction. `Weights::sanitised` now answers for it — non-finite or negative becomes `0.0`, and the whole pair is capped so the accumulation cannot overflow — and `a_hostile_weight_pair_still_yields_a_total_axis` is §11.8.1 rule 5's sweep over the axis the promotion added. **The cap is there because the sweep found what the reasoning missed**: the first guard checked finiteness and sign only, and the sweep's next row, `{f64::MAX, f64::MAX}`, is two finite positive weights whose *product with a file size* is infinite, which then normalises to `NaN`. Finiteness of a weight is not finiteness of a weight times a span, and that is the whole reason rule 5 asks for a rectangle rather than an argument.
>
> **The class predicate had no test of its partition.** `is_code_class` is foundation *because* a disagreement about it has no visible symptom, and it was guarded only by three positive cases in a leg of a plate test named after the weights — so widening it by one class left **651 of 651** lib tests green and was caught only by the fast pixel goldens, a visible symptom standing in for the invisible one. `is_code_class_is_the_three_executable_classes_and_no_others` drives `ByteClass::ALL` and names the class that moves; a fourteenth class arriving upstream now fails there until somebody decides which side of the partition it belongs on.
>
> **The instrument built to check the promotion reproduced the promotion's own hazard, which is worth one line because it is the same line.** §7.16.1's headline finding is that a constant pair kept in step by hand is a defect a test cannot see; the mutation harness written to prove that finding kept its snapshot set and its edit list as two hand-written lists, and a mutation touching a third file was restored by nothing while the harness reported "tree restored byte-for-byte" — reproduced, then repaired by deriving one list from the other. **A construction that needs two lists kept in step is `FOLD_ORDER` beside `FOLD_SIDE`, wherever it appears**, and an instrument is not exempt for being scratch.
>
> **And the two-spellings hazard had moved rather than gone, in both of the ways review named.** The prototype had re-created `const FOLD_SIDE: u64 = 1 << FOLD_ORDER` for its *inverse* fold — the rejected expression, in the file this promotion rewrote — while `Projection::side`'s doc comment claimed it was public precisely for that caller, which had never called it. The inverse fold is now a method that reads `side()` and `order()` off the shared composer, and the constant is gone. Separately, `Projection` stored the caller's **unclamped** order beside a clamped side, so at order 20 the pair said "order 20, side 65,536", which is no lattice: the order is now stored clamped and `side() == 1 << order()` is asserted at ten orders including `u32::MAX`, through an expression `new` does not use.

> **Landed by PR 33c, and the registration claim holds bit-identical. The measured cost of *not* being registered is larger than this subsection said, and the two halves of that figure move in opposite directions.**
>
> `the_two_plates_place_one_offset_at_one_point` is in `exeviz-render/tests/sky_registration.rs` — an **integration** test, because a plate may not reach into another plate's module and the foundation may not reach into a plate at all (§7.2.6, `scripts/lint-wall.sh` check 6), so the only place that can see both plates is outside both. Each plate offers its own `unwarped_placements`, which §7.16.1 already anticipated by ruling `place_unwarped` "API and not scaffolding"; the orrery's is a second caller of the axis and projection its own render path already builds, and it moves no pixel. **1,028 offsets, spanning all thirteen `ByteClass` variants and *crossing* every class boundary, with a jitter that varies per offset, compared as `f64::to_bits`: identical.** Not "to within a pixel" — the two plates run one promoted arithmetic at two identical declarations, so the only honest tolerance is zero. Two controls sit in the same test, because two plates that both returned the origin would also agree bit for bit: over nine tenths of the probes land away from the centre, and the sample spreads over the disc rather than clustering.
>
> **The divergence is 5.4% of the disc radius at the median, which is 82.3 px at 2048² — and the 64 px this subsection has been quoting was measured against a geometry the plate no longer has.** Measured on the two *shipped* plates' own seeds, one fingerprint, 1,028 offsets: median **0.0536** of the disc radius, 90th percentile 0.1051, worst 0.1816. The figures above are a reimplemented ladder's — the paragraph says so itself, "the lattice hash is not the tree's" — and against them the fraction *falls* (7% → 5.4%) while the pixel count *rises* (64 px → 82 px), because §7.16.7's full-bleed crop draws the disc at a radius of 1,536 px where the earlier figure was taken at 881 px. **A displacement quoted in pixels is a claim about a canvas and a crop**, which is §11.8.1 rule 1's row 29 in a different subsection, and it is row 35 there now. The verdict the number supports is unchanged and slightly strengthened: the sheets are the same sky at the scale of a region, and a star has moved by more than a star.
>
> **The other half is the mechanism, and it is asserted rather than argued.** `the_two_plates_draw_independent_warps` compares the two plates' `"warp"` layer seeds and requires them to differ: that is what §6.1 promises, it is why the sheets are not registered, and a future rename that made them equal would look like an improvement and be both a §6.1 violation and the trap this subsection rejected buying registration with. The test also bounds the divergence away from zero *and* away from one — a flow that had stopped being a perturbation would be as wrong as a flow that had collided.
>
> **The frozen pre-promotion control was run, as this subsection asked.** `ea3810c`'s `plates/orrery/project.rs` was stood up beside `field::sky` by the recipe in `field/sky.rs`'s own module documentation and compared bit for bit; it agrees on every quantity. That is the third independent statement that PR 33b moved no arithmetic, after the orrery's untouched goldens and the prototype's sixty-six digests, and it is the one that covers offsets no committed vector reaches.
>
> **And the tone field is a second declaration rather than a shared module, which is a drift channel this PR opens and binds rather than hides.** §7.16.2 calls the brightness "the orrery's tone field, unchanged and shared"; what ships is two plates declaring one set of numbers, because those numbers are art that is tuned (§7.2.6) and §11.9 prices a shared one at 143 goldens against 11. Nothing in the compiler keeps them in step, so `the_two_plates_agree_about_where_the_sky_is_bright` measures it instead — the two plates' mean tone over one sidecar, through their own public `describe`, **measured 0 apart in ten-thousandths**, and the code share exactly equal because that comes from the shared axis. It fails the day either plate re-tunes `NEBULA_PEAK` or the cloud band. The reason it is a band rather than an equality is stated where the constants are: the astrograph dithers the *entropy* it reads by half a quantum per bin, so the two tone fields are not bit-identical over data bytes and their means agree to a few parts in ten thousand rather than exactly.

#### 7.16.2 What the photograph adds, each as a measurement, and the estimator that says so

Three things. All three exist because **an engraving has one ink**: §7.8's technique paragraph is normative that there are "no gradients anywhere — tone is dot density and hatch pitch", so the orrery has exactly one channel at any point of the sky and must multiply everything it knows into it. Measured on the three dogfooding subjects over an axis-uniform sample of 400,000 offsets, which is a disc-uniform sample because stages 2–4 are area-preserving end to end.

**The estimator, stated first, because getting it wrong is what R1 got wrong and getting the *split* wrong is what R2 got wrong.** The question is not "does a straight line through the engraved tone predict entropy" — a straight line is the wrong family, and the section's own description of the tone field says why: it is *branched*, entropy over data bytes and packing over code, and no line fits two branches. The question is how much of `Var(entropy)` **any** map from the engraved tone can explain, which is the correlation ratio `η² = Var(E[Y|X]) / Var(Y)`. It is estimated **out of sample**, and the held-out unit is the load-bearing part: bin the tone into equal-count bins on one half, take the bin means there, predict the other half, score the explained variance there. The figure quoted is the **largest** the sweep over 8…512 bins reaches, which is the most any map achieves without fitting noise.

**The split is by *block*, not by sample, and R2's was by sample.** Over claimed code the engraved tone is a function of the 256-byte packing span and over data bytes it is a function of the entropy window, so a random split of *offsets* puts the same span and the same window in both halves and holds nothing out. The tell was unambiguous once looked for: the sample split reproduced the in-sample figure to within 0.2 points at every bin count on every subject. The leak-free unit is a contiguous file block of `max(entropy_window, 256)` bytes — 256 divides every entropy-window size §3.4's rule can produce, so a block contains whole spans and whole windows — assigned to halves whole. In-sample binning remains unusable and is what the leak was reproducing: it rises from 49.2% to 86.7% on `ls` between 16 and 1,024 bins, because a fine binning of a span statistic memorises the sample.

| 1 − η², block-split | `ls` | `kernel32` | `bat` |
|---|---|---|---|
| whole sky | **35.5%** | **24.7%** | **24.0%** |
| claimed code (55–80% of the sky) | **85.0%** | **42.1%** | **57.0%** |
| data bytes (12–25% of the sky) | **0.3%** | **0.1%** | **0.2%** |
| *for comparison*, R2's leaking sample split | 18.0% | 20.1% | 19.3% |
| *for comparison*, the linear `1 − r²` R1 published | 98.6% | 94.7% | 69.6% |

**R1's 69.6–98.6% was inflated by a factor of 3.6 to 5.5, by exactly the branching this section describes.** R2's replacement was too small for the opposite reason, and by less: with the leak removed the whole-sky figure is **a quarter to a third** rather than a fifth, and over claimed code — 55–80% of the sky, and where a viewer looks for functions — it is **42.1% to 85.0%**. Essentially none of it is over data bytes. That is the case for a second channel and it is the only one this plate has (§7.16.6). *The correction runs in this plate's favour, which is the reason to state where it came from: it was found by a reviewer asking what the split held out, not by the author noticing that the plate's own case was understated.*

Two caveats belong with the number rather than under it, and the leak-free split changes both. **Convergence, in η² and not in `1 − η²`** — the sweep is over the explained share, so a *rising* sweep means a *falling* claim. `bat`'s code figure runs η² 42.6% → 39.6% across 8…512 bins with a peak of 43.0%, flat within three and a half points, so `1 − η²` there is 57.0–60.4% and converged. `kernel32`'s rises 38.3% → 57.9% and has not settled, so it is the subject whose answer still depends on how finely a reader can resolve a halftone. `ls`'s *falls* — it peaks at 15.0% at sixteen bins and reaches **−51.1%** at 512, worse than predicting the test mean, which is no generalisation at all — so its quoted 85.0% comes from the coarse end and the fine end of its sweep is not a measurement of anything. Under R2's leaking split the picture was the reverse of this and the case appeared to rest on `bat` alone; under the corrected split **all three subjects are strong over code** and the weak one is `kernel32`. The second caveat is what the first is made of: η² against a *span* statistic flatters itself at fine binning, because a tone value nearly identifies the span it came from, and only a **block-wise** split stops that being scored as prediction — a sample-wise one does not, which is rule 1's row 18.

**1. Entropy over claimed code, which one ink cannot hold.** The orrery's tone field (`plates/orrery/tone.rs`) is entropy over *data* bytes, a flat veil over unclaimed executable bytes, instruction packing over *claimed code*, and two constants for stubs and padding. So over data bytes it already **is** an entropy map — `1 − η² = 0.1–0.3%`, entropy recoverable from the tone essentially exactly, and the figure does not move under the block split because there is nothing there to leak — while over claimed code, which is 79.5% / 55.0% / 61.7% of the sky, entropy is simply not on the sheet.

**2. And what is missing over code is structure, not window noise.** R1 asserted this with a statistic whose null could not fail: the between-patch variance share of the *residual* came out within a point of the same statistic on the *raw* entropy field, so it was measuring that entropy is spatially autocorrelated and not that the residual is. Re-measured on the held-out half, on the any-map residual, against a permutation null that destroys spatial order, and with the patch size quoted in **entropy windows** so the window geometry is visible:

| patches | windows per patch (`ls` / `k32` / `bat`) | any-map residual, between-patch share | permuted null |
|---|---|---|---|
| 16 | 47.7 / 109.9 / 185.3 | 5.8% / 18.6% / 17.5% | 0.0% |
| 32 | 23.8 / 54.9 / 92.7 | 9.8% / 25.8% / 22.3% | 0.0% |
| 64 | 11.9 / 27.5 / 46.3 | 11.5% / 30.2% / 26.6% | 0.0% |
| 128 | 6.0 / 13.7 / 23.2 | 16.0% / 33.2% / 31.3% | 0.1% |
| 1,024 | 0.75 / 1.7 / 2.9 | 54.7% / 50.0% / 49.8% | 0.5% |

The 1,024-patch row is **not evidence and is printed to say so**: a patch there is under two entropy windows, so most of what it scores is that neighbouring samples share a window. At 64 patches — a region about 220 px across, spanning 12–46 windows — the residual carries **11.5% / 30.2% / 26.6%** of its variance between patches against a null of 0.0%. Restricted to the code region alone, where the channel is going, the same statistic reads **34.5% / 85.7% / 48.4%** at 64 patches. It is a field, not a speckle, and it is the field the shipped plate cannot draw.

**3. Star brightness, unquantised.** §7.8's magnitude ladder is seven ranks, because an engraver cuts seven dot sizes. The statistic is continuous — `log2(1 + instr_count) + 0.55·log2(1 + callers_in)`, the orrery's own — and **26.9% (`ls`), 14.2% (`kernel32`) and 21.8% (`bat`) of its variance survives inside a magnitude bin**, invisible; **180 of 327, 1,538 of 2,796 and 2,346 of 4,265 stars are magnitude VII**, one indistinguishable dot. This is a refinement of a mark the orrery already draws rather than a new channel, and it is stated at that weight.

*(A fourth thing was claimed in R1 and is withdrawn: "a tonal range a plate on paper does not have". Ink runs from paper to ink and light runs from black to clipping, but nothing about the binary is added by the difference and the plate should not list a property of its medium among its measurements.)*

**What hue is, given all that: one monotone map of window entropy over the whole sky, stretched against the *claimed-code* region's own 2nd–98th percentiles.** Three measurements fix each part of that sentence, and the obvious alternative — colour the code and leave the data neutral, which is where the honest number points — is the one they rule out:

* **Not a class switch.** The code/non-code partition is not two regions, it is confetti: **3,480 code arcs on `kernel32` and 5,102 on `bat`**, median code arc **116–219 px of disc area** (a blob twelve to sixteen pixels across), 32–37% of the code area in arcs under 400 px, and **65–73% of the sky within one 55 px patch of a class boundary**. A hue that switched by byte class would put a hard edge through two thirds of the disc at the finest structural band, which is §7.2.1 corollary 2 exactly. So hue stays one continuous map of one measured field.
* **Stretched against the code region, because that is where the ramp has work to do.** Globally stretched, claimed code occupies **20.1% / 25.6% / 19.8%** of the ramp between its own 5th and 95th percentiles, and clips at the top on **3.0% / 3.7% / 0.0%** of it. Stretched against the code region's own 2nd–98th percentiles it occupies **69.4% / 55.0% / 81.1%**. **It does not stop clipping and this document should not say it does**: a 2nd-to-98th-percentile stretch clips **4% of the region it is fitted to by construction**, measured at 3.9% / 3.8% / 3.9% of the code region, against a global stretch that clipped 3.0% / 3.7% / 0.0% and at one end only. What the code stretch buys is the three-to-four-fold gain in ramp *occupancy*, not the absence of clipping, and outside the code region it clips a great deal more — 12.1% / 19.3% / 23.6% of the whole sky — which is the next bullet rather than a defect.
* **Which costs nothing over data bytes, because brightness already carries entropy there at `r = +0.99`.** Under the code stretch, **12.1% / 19.3% / 23.6% of the sky** falls outside the code region's range and clips to the ends of the ramp — low-entropy tables to one end, packed blobs to the other. That is a loss of hue resolution in exactly the places where hue was measured to add **0.1–0.3%**, and where the *other* channel is a faithful entropy map. **The two channels are complementary where each is needed**, and that is the design rather than a compromise between two.
* **And stretching a 0.32–0.62 bit spread does not amplify noise, because there is structure in it.** Over the code region alone, between-patch variance share against a permutation null runs 18.8% / 65.2% / 18.1% at 16 patches and 34.5% / 85.7% / 48.4% at 64, against nulls of 0.0%.

#### 7.16.3 What it cuts

**Extinction — cut, and this is the element the brief asked to be hardest on.** "Dense low-entropy regions dim what is behind them" needs a depth order, and the projection is a disc rather than a volume: **there is nothing behind anything**. That is not an inconvenience of the composition, it is §7.8's central guarantee restated — the map is injective (`det J < 0` on 0.00% of the square; preimage counts of the composite reach an interior maximum of 1.266 against an expected 1.0, with the only many-to-one region the rim the boundary fold exists to create), so every point of the disc has exactly one file offset under it and no two data are ever stacked. Three candidate depths were considered and all three fail:

* **File offset as depth.** Every point already *has* one offset, so an ordering by offset orders nothing: there is no second thing at that point to be behind the first.
* **Resolution stacking.** At 2048² the disc holds ≈2.44 M pixels, and the three subjects put **0.08 / 0.18 / 2.49 bytes** on each of them, so on a large binary several offsets do share a pixel. But they share it because the canvas is finite, not because one is in front of another; rendering that as occlusion would be rendering the resampling, and it would vanish at 4096².
* **The rim.** The boundary fold *is* two-to-one, over the outer 4.5% of the radius. Occlusion there would draw the fold rather than the binary.

So the plate has no depth, no absorption and no occlusion. What the brief wanted from dust lanes it gets without any of them: a low-entropy region is **dark, because it emits nothing**, which is what the measurement says about it and what a dark nebula looks like anyway. The difference matters for what a viewer may conclude — see §7.16.4.

> **Amended by PR 33a, round 3: a depth is available after all, and the three candidates above are still rejected.** The prototype builds its emission as a **stack of transports** — the same measured field carried by the same area-preserving flow to eight stir times 0.10 apart, integrated front to back — and that gives a depth order, and with it the extinction this subsection cut: low-entropy material in a nearer slab attenuates the light from the slabs behind it, which is a **product and not a sort**.
>
> **This is not the thing the rule above forbids, and the distinction is the whole of it.** "No two data are ever stacked" is about stacking two *different* quantities, where a bright patch belongs to one of them and a viewer cannot tell which. One quantity at several depths introduces exactly one ambiguity, and it is **the ambiguity a telescope has**: in a photograph of a real nebula you cannot tell how far along the ray a bright patch lies either. Every layer is the same measurement, so a bright filament is high-emission bytes at whatever depth it appears, and a dark lane is low-entropy bytes in front of them.
>
> **What the depth axis is not.** It is stir time. It is **not a measurement**, it asserts nothing about the binary, and a viewer may not read "in front of" as any fact — the *only* depth on the sheet that means anything is the marks', where a star's slab is its own axis position and front-to-back among the stars is file order. That is why the three candidates above stay rejected: each tried to take depth from a *second measurement*, and what works is taking it from **no** measurement at all, so that nothing is claimed by it.
>
> **The limit, stated because the next plate will want to widen it: one field at several depths, never two fields at one.** Stacking the entropy field and the packing field into one sheet is exactly what this subsection forbids, for exactly the reason it gives.

> **Round 6 asked whether a *converging* ray bundle is inside that limit, concluded that it is, built it, and then found that it cannot work for a reason the stack's own construction guarantees.** Both halves are recorded, because the second is the more useful.
>
> **It is inside the limit.** Rounds 2–5 marched eight *parallel* slabs, so a pixel sampled the same point of the disc at every depth. A pinhole bundle scales each slab about the optical axis — near slabs magnified, far slabs minified — which is a statement about how a ray spreads with depth, and the depth axis is *not a measurement*: it is stir time, and this subsection's amendment already says it "asserts nothing about the binary". So a perspective scale asserts nothing either. It is still one measured field sampled at several depths, with nothing stacked on it, and the marks do not move — a mark's reference plane is its own plane, its scale is exactly 1.0, and perspective applies to the medium alone. At zero convergence the render is round 5's **bit for bit**, which the prototype asserts rather than assumes.
>
> **And it produces a zoom blur, because the stack's layers have to be correlated and correlated layers at different magnifications are a radial smear.** Round 3 chose the layer spacing by measuring the consecutive-layer correlation and rejecting 0.75 units on the ground that "an uncorrelated stack is an average, and an average of a colour field is grey"; at the shipped 0.10 the layers are **0.983 correlated in brightness** on `kernel32` (0.955–0.983 over the four subjects, and the figure this sentence carried until the fourth review pass re-ran the mode was 0.985 — rule 1's row 29). That is what makes eight slabs read as one medium. Perspective then displaces those same near-identical layers radially with respect to each other, by `r · c / (L − 1)` on screen — **26 px at the corner of a 1024² frame at a convergence of 0.25 over eight slabs** — and summing eight near-copies of the same picture along a radial line is a comb. Raising the slab count to 32 turns the comb into a continuous radial smear and destroys the tangential structure instead; the amplitude falls exactly as `c/(L−1)`, which is the arithmetic above and confirms the mechanism. Keeping the offset under a filament at any visible convergence needs of the order of **eighty slabs**, which is ten times this plate's per-pixel work and it is already an order of magnitude over its budget (§7.16.7).
>
> **The two requirements are in direct opposition and the opposition is structural, not a tuning problem.** A stack reads as a volume when its layers resemble one another; a perspective integral is informative when they do not. Real perspective does not smear because material at different depths *is different material*; here the depth axis is stir time and 0.7 units of stir is not enough difference to survive being magnified past itself. **Perspective is therefore available to this plate and useless to it**, and the next person to propose it should be shown the comb rather than this paragraph.
>
> **One thing about it is worth keeping, and it is a warning about instruments.** Both of this plate's image statistics *preferred* the zoom blur: condition C improved from 16.12% to 11.28% at the most strongly minified arrangement, and round 6's own new level-set statistic — built in the same round precisely because C could be fooled — read its summary slope as moving from +0.23 to +0.02, which is *toward* the reference photographs' +0.14. The statistic's **ladder** was honest (fine-scale curvature up, coarse-scale curvature down, which is exactly what a radial smear does); the single number summarising the ladder was not.
>
> **Which rule caught which is worth getting right, because the two failures are not the same failure.** This plate has exactly **two** image statistics, and rule 6 — "an image statistic can be satisfied by *covering* the defect instead of removing it" — has caught them **three times between them**: round 4's grain and round 5's seeded noise on condition C, and the zoom blur on condition C again, where radial streaks do add variation at C's own scale. The level-set statistic's failure is **not** rule 6's: a zoom blur *removes* structure rather than covering it, its ladder reported that removal correctly, and what failed was the slope fitted through the ladder. That belongs under rule 1's lesson, which the next sentence states: **a summary of a distribution can fail where the distribution does not.**

**The line figures and their names — cut, and the measurement is not flattering to the cut.** A photograph cannot draw a constellation figure; an open cluster is not drawn, it is *there*. Whether one is there is a fact about the binary, and measured — §7.8's own clustering, 14 sweeps of weighted label propagation, members placed through stages 1, 2 and 4 — the answer differs by subject by more than an order of magnitude. Median community rms radius on the unit disc, against a null that **permutes community labels among the placed functions**, preserving the size distribution exactly and destroying the graph, over 40 replicates:

| | communities (≥ 3 members) | median rms radius | null median | tighter than chance | null p5–p95 |
|---|---|---|---|---|---|
| `ls` | 14 of 157 | 0.400 (353 px at 2048²) | 0.420 | **1.05×** | 0.93–1.12× |
| `kernel32` | 38 of 2,385 | 0.441 (389 px) | 0.389 | **0.88×** | 0.81–0.93× |
| `bat` | 117 of 1,070 | 0.088 (**78 px**) | 0.534 | **6.07×** | 5.84–6.27× |

**On `bat` the clusters are real by a factor of six and no plausible variation in method changes that; on `ls` they are chance, with the null interval straddling 1.0.** `kernel32` is the one figure whose *sign* is not settled: this measurement puts it at 0.88× with a null interval of 0.81–0.93× that excludes 1.0, and an independent implementation of the same statistic in review put it at **1.20–1.56×**. Two implementations disagreeing about the direction of a 20–50% effect is itself the finding — a structure whose sign depends on how it is measured is not a structure a viewer will see — so the claim this plate makes is the weak one that both agree on: **on `kernel32` the communities are within about half a factor of chance in one direction or the other**, and only `bat` has clusters worth photographing.

So this plate shows compact groups of stars on one of its three subjects and a smooth field on the other two, where the orrery draws named figures on all three. That is a cost and not a boast: **the engraving asserts the community structure and the photograph only reports it, and on two of three subjects there is less to report than the engraving shows.**

> **Orrery debt, opened here because this measurement found it.** §7.8 draws a figure by keeping a community's brighter half, building an MST over it, cutting every edge longer than `0.14 R` and dropping fragments under three stars. Run on the shipped pipeline, **that cut tightens the drawn figure 4.59× on `ls`, 6.78× on `kernel32` and 2.26× on `bat` over the community it came from** — most on the two subjects where the communities are at chance, least on the one where they are real — and 14 communities become 11 figures on `ls`, 38 become 11 on `kernel32`, 117 become 92 on `bat`, with a **median drawn figure of three stars** on all three. (An independent implementation in review gets 4.72× / 6.25× / 1.69× and 14→7 / 38→11; the shape is the same and the details depend on how the brighter half is taken.) The plain reading is uncomfortable and belongs in §7.8 rather than here: **on a subject whose call-graph communities are indistinguishable from chance, the plate is naming triangles it selected for proximity.** The figures are not false — three stars within `0.14 R` of each other *are* in one community — but the *name* on them asserts a grouping the graph does not support, and a reader is entitled to know which subjects those are. Two repairs suggest themselves and neither is this plate's to choose: gate a figure on its community beating the permutation null, or say in §7.8 that a figure is a proximity fragment and not a community. This plate needs neither, because it draws no figures.

**The limb, the graduation, the entropy comb and the cartouche — cut**, and with them the ability to answer "where in the file is this". `FurnitureMode::None`; provenance lives in the PNG `tEXt` chunks. A photograph of the sky has no scale bar on it.

#### 7.16.4 Honesty, mark by mark

Every mark, its measurement, the inference a viewer could wrongly draw, and the test that separates a correct render from a plausible wrong one. Proposed test names are given as prose rather than as citations, because none of them exists yet.

| mark | measurement | wrong inference | what a test can tell |
|---|---|---|---|
| **star** | one per function with file-backed bytes; luminance continuous in `log2(1+instr_count) + 0.55·log2(1+callers_in)`; position from the shared projection | that a bright star is a *large* function — it is a function weighted by instruction count **and** by how often it is called, and the second term is 0.55 of the first | assert luminance is strictly monotone in the statistic and agrees with the orrery's magnitude *ordering* on every fixture — same ordering, no ladder — and that the two plates' disc coordinates for one offset are bit-identical |
| **diffraction spikes** | four vanes on the brightest stars, length monotone in the same statistic | that a spike is a second datum, or that a spiked star is a different *kind* of object | assert spike length is a monotone function of the star's own luminance and of nothing else, and that removing every spike changes no pixel outside the vanes' own footprint |
| **glow** | a halo per star, radius growing with the same statistic | that the halo is the function's *extent* — it is not, `claimed_len` is not on this plate at all | render with the glow at zero and assert the star positions and luminances are unchanged; assert the halo radius is a function of luminance alone, so it cannot smuggle in a second variable |
| **emission field: brightness** | the orrery's tone field, unchanged and shared | that brightness is entropy — over 55–80% of the sky it is instruction packing | assert the brightness field equals the orrery's tone field bin for bin, which is the strongest available statement that the two plates agree about where the sky is bright |
| **emission field: hue** | window entropy, stretched against the subject's own distribution (§7.4.3) | that hue is a *material* — it is disorder, and a high-entropy string table and a high-entropy compressed blob get the same colour | rebuild from a sidecar whose entropy curve is constant and assert the hue channel goes uniform while brightness is untouched; assert the residual-entropy structure of §7.16.2 survives into the rendered hue at the 1,024-neighbourhood scale |
| **thunk points** | one per `Thunk`, as the orrery draws them | that they are functions | assert the population equals `code.thunks` and that none is drawn where a function is |
| **entry accent** | `input.entry_va`, suppressed for `Raw` or `entry_va == 0` | — | the orrery's own gate, asserted the same way (§7.3.7's two conditions) |
| **the dark** | absence of emission | **that something is hidden behind it** — the plate has no depth and §7.16.3 says why | assert that no pixel's value depends on the order marks were drawn in: render with the mark list reversed and byte-compare |

The last row is the one to keep. Having cut extinction, the plate must not *look* as though it has it: a dark lane that reads as a foreground object is the same false claim arrived at by rendering rather than by design, and the reverse-order byte-compare is what makes "nothing occludes anything" a property of the code instead of a sentence.

> **Amended by PR 33a, round 4. The brightness row's claim is the *ordering*, the ordering is not exact, and the number is 0.9888.** Rounds 1–3 left this row saying that "the brightness field equals the orrery's tone field bin for bin, which is the strongest available statement", with round 2 noting in passing that bin-for-bin equality cannot survive a monotone stretch and that the row should say *ordering* instead. Round 4 measured the ordering instead of asserting it, and the correction is larger than the one it replaces.
>
> The instrument is the **Spearman rank correlation between the depth-integrated emission and the sheet's own Rec. 709 luminance**, over a strided sample of the disc (271 k pixels at 2048²), reported stage by stage on `kernel32`:
>
> | stage | ρ, composited light | ρ, finished sheet |
> |---|---|---|
> | the volume integral alone | 1.00000 | 0.99523 |
> | plus the haze | **0.98878** | 0.98450 |
> | plus round 4's veiling glare | **0.98736** | 0.98358 |
> | plus the marks | 0.96434 | 0.96004 |
>
> **The haze is why it is not 1.0, and the haze has been on this plate since round 2.** Every step of the tone chain is monotone *at a pixel* — the `asinh` stretch, the equalisation, the exponent, the shoulder — and the haze is not a step of the tone chain: it is a blur, and a blur is a spatial average, so a dark pixel beside a bright filament comes out brighter than an equally dark pixel in the middle of a dark region. So the sentence "every step is a monotone map of the measured tone", which the prototype's own module docs carried for two rounds, was **true of each step and false of the composite**. The vignette and the ground grain cost the further 0.005 between the two columns, for the same reason and by a fifth as much.
>
> What the row therefore said after round 4, at round 4's exponent of 2.40: **brighter means more of the measured tone, at a rank correlation of 0.9888 over the emission field, and the departure is the glow around bright gas.** That is a weaker claim than "the ordering survives" and it is the true one *at that exponent* — round 5 moved the exponent and with it the figure, and the row's current wording is at the end of this subsection. This paragraph is round 4's and is left in the past tense on purpose, because two "and now says" sentences for one row with two different numbers is the defect rule 1's replacement clause is about. A test can assert the correlation with a floor rather than assert monotonicity, and — the part worth keeping — it can assert that the correlation **does not fall** when a new term is added, which is how round 4's glare was admitted.
>
> **The glare is the reason this had to be measured, and the measurement is what admitted it.** A veiling glare is a property of the *instrument* and not of the binary — every real telescope image has a broad faint halo from scatter in the optics, and its absence is one of the strongest "this was computed" cues a synthetic sky has — so it is authored composition and is listed as such in §7.16.7. It could not be admitted on that argument alone, because a broad additive halo around the bright end is exactly the kind of term that quietly breaks the ordering this section defends. Measured, it costs **0.0014** of rank correlation where the haze already shipped costs 0.0112: an eighth, of a term this plate has had for two rounds. It is kept on that ratio and it would have been dropped on the opposite one.
>
> **Amended again by round 5, and the number moved a long way for a reason worth having.** Round 5 raises the emission exponent from 2.40 to 5.00 for the intermittency the reference photographs have (§7.16.7). That transfer is a power law: **strictly monotone, and the table's first row is still exactly 1.00000.** The composite is not, and it got worse:
>
> | stage | ρ at exponent 2.40 (round 4) | ρ at exponent 5.00 (round 5) |
> |---|---|---|
> | the volume integral alone | 1.00000 | **1.00000** |
> | plus the haze | 0.98878 | **0.96400** |
> | plus the veiling glare | 0.98736 | **0.95263** |
> | plus the marks | 0.96434 | **0.92850** |
>
> **Nothing in the transfer stopped being monotone; the haze's violation grew, because a blur's reordering scales with the contrast it blurs across.** That is the mechanism and it is the general fact: a spatial average moves a pixel by an amount proportional to the difference between it and its neighbours, so making the field more contrasty makes every blur on the sheet a bigger violation of the ordering without touching the ordering's own arithmetic. The haze went from costing 0.011 to costing 0.036, and the glare from 0.0014 to 0.0114 — so round 4's admission test for the glare (an eighth of the haze) now reads a third of the haze, and it is admitted on the same test rather than on a re-stated one.
>
> **The stage column is the composited light, and the encoded sheet is 0.0024 to 0.0041 behind it depending on the stage** — 0.99588 / 0.96160 / 0.95014 / **0.92578** at the shipped exponent, so gaps of **0.0041** / 0.0024 / 0.0025 / 0.0027. The isolated figure is the first: on the integral row nothing but the eight-bit quantisation is applied, so **0.0041 is what the encode costs**, and the three smaller gaps are the encode acting on a field a blur has already reordered — why they are smaller is not measured here and is not asserted. An earlier draft of this sentence said "0.003 at every stage", which was a spread quoted as a constant and was furthest wrong on the row it then singled out (the re-review's finding 31). The prototype's `tone` mode prints both columns side by side so neither can be quoted as the other; the decision table's `ρ` is the second one.
>
> **What the row now says, at the shipped constants and with the stage named, because the emission transfer is not a free parameter — `BRIGHT_EXPONENT` is 5.00: brighter means more of the measured tone at a rank correlation of 0.9640 over the emission field and 0.9285 with every term of the chain on (0.92578 once the sheet is encoded), and the departure is the glow around bright gas rather than the transfer.**
>
> The two figures are one claim at two stages and both are needed: the first is what the *field* supports and the second is what the *plate produces*. An earlier draft of this sentence quoted "between 0.95 and 0.99 depending on how contrasty the emission transfer is", and that was wrong three ways at once — the transfer is a constant and not a range, the 0.99 end was round 4's retracted 0.98878 that row 22 exists to falsify, and the 0.95 floor excluded the plate's own end-to-end figure of 0.9285. A test asserts a floor at each stage and asserts that neither figure falls when a term is added; it cannot assert monotonicity, and this document should stop implying that a chain of monotone steps is monotone. §11.8.1 rule 1's row 22 carries the finding.
>
> **Two rows also change, and neither is a weakening.** The **star** row gains a colour: a star is drawn with the emission ramp read at the entropy of *its own* file offset, taken 0.55 of the way from white, so hue on this sheet means one thing everywhere including on the marks. The wrong inference to guard against is a new one — that a star's colour is its temperature, or anything about the star — and what a test can tell is unusually sharp: because the ramp is normalised to unit luminance, **a tinted star and a white star of the same rank have bit-identical luminance**, so the tint provably cannot move a magnitude. The amplitude, 0.55, is authored and is in §7.16.7's list. The **the dark** row keeps its claim and acquires a caveat: with a veiling glare on the sheet, dark sky *near* a bright region is brighter than dark sky far from one, which is a fact about the optics and not about what is behind it. The reverse-order byte-compare still holds, because the glare is computed from the finished frame and not from any draw order.

#### 7.16.5 Palette provenance: **authored**

The hue ramp runs from a deep red to a teal, in the manner of an emission nebula, and it is **authored**. Two chosen colours and a stretch between them, identical on every binary, with the binary deciding only where on the ramp a pixel lands — which is, word for word, the case §7.2.5 has already ruled on twice: murmuration's dusk sky in PR 18 and interference's transfer curves in PR 22. This plate does not get a third exception, and the general form §7.2.5 states applies without argument: *a palette is computed when the set of colours it can emit is the output of a physical model, and authored when a person chose them, however the plate then indexes into them.*

The first draft of this section argued the other way — a spectrum of five real emission lines integrated against the CIE 1931 observer, declared computed on sediment's precedent — and **that argument was ruled against, on two measurements that are worth keeping because they generalise**:

* Its central factual claim was that five lines and a continuum "cannot reach any hue". They can: over 200,000 Dirichlet-sampled mixtures the emissible set covers **100% of the 5° hue bins** around the observer's white at chroma up to 0.395, against sediment's whole Michel-Lévy chart covering the same 100% at chroma up to 0.294. And the line list *is* the gamut — substituting [O I] 630.03 nm for [O III] 500.70 nm drops hue coverage to 44.4%, and five red lines give 2.8%. Choosing five wavelengths is choosing the reachable colour set.
* Its checkable form — "there is no colour constant in the plate's module tree" — **is false of the plate it cited as precedent**, and would have been false of this one four paragraphs later, where its own *Authored* list named the ground colour.

The general rule that falls out, and which the next plate to reach for *computed* should be held to: **a provenance test is only evidence if the plate it is modelled on passes it and the plates already ruled *authored* fail it.** The current test satisfies neither half.

> **Amended by PR 33a, round 4: the two authored colours no longer share one chroma, and the declaration is unchanged by that.** The prototype's ramp runs from a rust at Oklch chroma **0.132, hue 34°** to a pale cyan at **0.045, hue 197°**, where round 3 held both ends at 0.11. *(Round 5 moved the cool end to **172°** — the amendment is at the end of this subsection, and the figure is repeated here rather than left stale because this is the normative place the two colours are declared and the section a reader consults for the palette.)* Three things have to be said about it, because a reader is entitled to ask whether a third degree of freedom has been smuggled in.
>
> **First, chroma was never constant on this plate**, and the sentence above ("two chosen colours and a stretch between them") is why. The prototype interpolates **straight through Oklab** between the two endpoints rather than around the hue circle at fixed chroma — round 2's repair, because a constant-chroma arc between two nearly opposite hues runs through a saturated yellow and a saturated green and reads as an oil slick. A straight segment between two equally colourful ends passes close to the neutral axis in the middle: round 3's own realised chroma was 0.11 at the ends and **0.004** at its thinnest point. So the choice was never "constant chroma or not"; it was what chroma the two *ends* have, which is part of choosing the two colours.
>
> **Second, the licence is that chroma carries no measurement here, and it is narrow.** Brightness is the tone field (§7.16.4) and hue is the entropy field (§7.16.2); nothing on this sheet is chroma. A viewer who reads "more colourful" as "more of something" is reading something the plate does not claim at either end of the ramp, and the two channels that *do* carry measurements are untouched — hue remains one monotone map of window entropy and brightness one monotone map of the tone. Lightness is a different matter and is **not** varied along the ramp: it would be inert if it were, because the prototype normalises every ramp entry to unit luminance so that the emission's luminance is the field and nothing else, and a claim of inertness is worth less than the measurement behind it (the same sheet at ramp lightness 0.50 and 0.74 differs from 0.62 by a median of 0 sRGB codes).
>
> **Third, the two numbers come from the reference photographs and choosing them by measurement does not make the palette computed.** Three press images from the ordinary Hubble catalogue — the 2015 Pillars of Creation, the Carina panorama, the Lagoon — measured in Oklab have **mean chroma 0.041–0.110 and p95 0.069–0.129**, and in every one of them the warm end is the colourful one and the cool end is a pale gas at about a third of its chroma. Round 3's 0.11 at both ends is at or above the p95 of two of the three, which is why its teal read as poster paint. But a person still looked at photographs and chose two colours: by §7.2.5's own general form — *computed when the set of colours it can emit is the output of a physical model* — this is **authored**, and the measurement is evidence for the choice rather than a model that made it. The palette this plate can emit is a line segment between two points a person picked.

**Debt against sediment, recorded here rather than relied on.** §7.2.5 and §7.7 both rest sediment's *computed* declaration on "there is no colour constant in its module tree", and there are at least three: `exeviz-render/src/plates/sediment/mod.rs:952` `multiply: Rgb::new(0.16, 0.17, 0.20)` and `:999` `multiply: Rgb::new(0.35, 0.35, 0.38)` and `:1000` `add: Rgb::new(pale * 0.42, pale * 0.44, pale * 0.46)` — the cool-grey and blue-tinted stroke colours of the fractures and the veins, chosen by a person. Sediment's declaration is very likely still right: the *mineral* colour, which is what the declaration is about, is the Michel-Lévy integral and nothing else, and the fractures and veins are post-crystallisation ink drawn over it. But the sentence that makes it checkable is false as written, and the repair is sediment's to make, not this plate's to route around. **Two candidate repairs, for whoever takes it:** restate the test as *no colour constant on the retardation path* and name the three that are not on it, or reclassify the fracture-and-vein ink as an authored sub-palette and say the plate carries both kinds. Either is a §7.7 and §7.2.5 change with no pixel behind it; both are cheap; neither is this section's to choose. Until it is done, **no plate may cite that test as precedent**, which is why this one does not.

#### 7.16.6 How a viewer tells them apart, and whether both earn their place

The difference is checkable rather than stylistic, and the shortest form of it is that **the orrery is a map and the astrograph is a photograph of the same sky**.

- **The orrery answers "where".** Its limb is graduated in file offsets with hex at the quarters and section names at their own axis positions; its entropy comb resamples the axis to 512 even teeth; its cartouche prints the counts. Every one of those is cut here. A reader with the orrery can find a byte; a reader with the astrograph cannot.
- **The astrograph answers "how disordered, and how bright".** It carries the entropy field over the code region, which is where the engraving's one ink has none of it — **42.1–85.0%** of the variance there is unreachable through the tone, against 0.1–0.3% over data bytes where the engraving already is an entropy map — and the unquantised star statistic, of which the seven-rank ladder loses 14.2–26.9%.
- **They agree about the layout and not about the marks.** The axis, the fold and the disc are shared and asserted bit-identical; the flow is each plate's own, because §6.1 keys a seed to `(plate, layer)` (§7.16.1), so the same function lands a median of **5.4% of the disc radius** apart — 82 px at 2048² at the shipped crop, measured on the two shipped plates by PR 33c, where this line read 64 px and 7% against the pre-crop geometry (§7.16.1's amendment; §11.8.1 rule 1's row 35). The same sky through two instruments, which is what the two names say.
- **And they disagree about the community structure in a way a reader can see.** The orrery names figures on all three subjects; the astrograph shows clusters only where the stars are actually clustered, which is one of the three.

**Do both earn their place?** On **one** of §7.16.2's three measurements: the entropy channel. The second is a refinement of a mark the orrery already draws and the third was withdrawn. R1 said "join, narrowly" and stopped, which is a sentiment; what follows is the mechanism, because a condition without a threshold, a decider and a moment is not one. R2 supplied one that **could not fail** and is replaced below; the case itself is no longer narrow, the leak-free split having put the code-region figure at 42.1–85.0%.

> **The join test — two conditions, and the one that decides is an amplitude.** R2's gate measured the between-patch *variance share* of the rendered hue channel against a flattened-entropy control. It could not fail, three times over: it was calibrated on the any-map *residual* (11.5–30.2%) while measuring the hue channel, which is stretched entropy and reads **67.1 / 86.7 / 60.2%**; variance share is **scale-invariant**, so a wash — the exact failure the gate exists to catch — passes it unchanged; and the flattened control scores zero by construction. It is replaced by a pair, each catching what the other cannot.
>
> **A — the decider, and it fails on a wash.** On the finished 2048² render, partition the disc into the same 64 equal-area patches, take each patch's mean colour over its inked pixels, **renormalise every patch to a common luminance** so the statistic is chromatic rather than a restatement of brightness, and report the **median pairwise distance between those patch colours in sRGB code values**. The plate joins if that median is at least **6 code values** on at least three of the four subjects. This is absolute rather than scale-invariant: halve the chroma and it halves. Measured on the hue driver this design specifies, over an Oklch ramp from a deep red to a teal at lightness 0.62, the statistic runs
>
> | Oklch chroma | 0.00 | 0.01 | 0.02 | 0.04 | 0.08 | 0.12 |
> |---|---|---|---|---|---|---|
> | `ls` / `kernel32` / `bat`, in codes | 0.00 | 3.3 / 7.0 / 3.7 | 6.6 / 13.9 / 7.4 | 13.8 / 28.1 / 15.3 | 30.6 / 58.2 / 34.0 | 55.3 / 96.1 / 63.4 |
>
> so the bar is cleared from about chroma 0.02 and **failed by any ramp under roughly chroma 0.01** — and by a flattened entropy curve, which scores **0.00 at every chroma**. Six codes is three times the two-code floor this document already uses as the boundary of what a reader can see (§11.11.1's ink definition; §7.7's optics comparison counts pixels moved "≥ 2 codes"), the factor of three being the difference between *detecting* a difference and *reading a field* of them.
>
> **Why the implementer cannot simply raise the chroma to pass.** Because the chroma is not theirs to choose by then: Resolved Question 2 requires the palette to be **print-proofed and signed off before the goldens are cut**, and the proof happens first. The gate therefore measures what the *accepted* palette achieves, and the case it exists to catch is the real one for a plate whose ground is black — that the print proof, or the gamut mapper on a saturated emission ramp, forces chroma down to where the second channel stops reading. If that happens the plate is the orrery with its ink changed, which is the variant Open Question 1 declined.
>
> **B — a wiring assertion, which A cannot make.** Condition A is blind to *where* the colours are: permuting the patches leaves the median pairwise distance identically unchanged, measured. So B is the structural half — the between-patch variance share of the hue channel at 64 patches must exceed, by 25 points, the same statistic on a render whose entropy field has been **spatially permuted before rendering** at the same chroma. That control collapses the patch means onto the global mean and scores near zero, where a correct render scores 60–87%. B is expected to pass by a wide margin and is not the decision; it fails only if the hue channel has come unwired from position, which is a defect no golden would catch on a plate nobody has seen.
>
> **Who decides, and what happens on a fail.** The PR author reports A's four numbers and B's four pairs in the PR notes with the renders and the two controls attached; the reviewer of PR 33a decides on A. A fail is a **withdrawal**, not a re-tune: §7.16 is deleted rather than weakened. One re-tune is permitted and only one — the hue stretch may be re-derived from the code region's measured distribution if the first render clips more than the 4% that stretch clips by construction — because that is a stated design decision (§7.16.2) and not a search for a passing number.

The evidence for the join is weaker than R1 claimed and stronger than R2 measured — a quarter to a third of the entropy field over the whole sky and 42.1–85.0% of it over code, against R1's "most of it" — and the mechanism above exists because a claim of that size deserves a decision procedure rather than a sentence.

> **Amended by PR 33a, round 4: A's calibration table is re-measured on the palette that will actually be proofed, A's own control is nearly discharged, and *condition B has a floating-point floor of 44 points that nobody had looked for*.**
>
> **A, re-measured — and re-measured again, because the ramp moved underneath this table.** The ramp gives its two authored ends different chroma (§7.16.5's amendment), so the sweep is over a factor on both rather than over one chroma, and factor 1.00 is whatever `Palette::SHIPPED` currently is. On the hue driver at 2048², `ls` / `kernel32` / `bat`:
>
> | factor | 0.00 | 0.09 | 0.18 | 0.36 | 0.72 | **1.00** | 1.40 |
> |---|---|---|---|---|---|---|---|
> | warm-end chroma | 0.000 | 0.012 | 0.024 | 0.048 | 0.095 | **0.132** | 0.185 |
> | **A, in codes, at the shipped ramp (cool end 172°)** | 0.00 | **2.0 / 3.1 / 2.0** | **4.0 / 6.1 / 4.1** | **7.8 / 11.9 / 8.1** | **10.8 / 16.6 / 11.8** | **11.7 / 20.9 / 13.4** | **13.2 / 26.1 / 15.7** |
> | A, in codes, at round 4's ramp (cool end 197°) — *retracted, kept as the record* | 0.00 | 2.1 / 3.3 / 2.2 | 4.2 / 6.5 / 4.4 | 8.4 / 12.9 / 8.7 | 16.8 / 25.6 / 17.4 | 23.2 / 35.6 / 24.2 | 30.4 / 44.4 / 31.1 |
>
> **The second row stood in this subsection for two rounds after round 5 moved the ramp**, which is the review's blocker 32 and §11.8.1 rule 1's row 27. The cause is geometric and shows in the shape of the error: 197° → 172° took the authored ends from 163° apart to 138°, so the achievable separation between two patches is compressed, and the compression bites hardest where chroma is highest — the low factors moved 5–7% and factor 1.00 moved **41–50%**. The mode that prints this table now checks it against the table (`CALIBRATION`), so the two cannot part company again.
>
> At the shipped ramp the bar of **6 code values** is cleared from about factor 0.18 on `kernel32` and about 0.3 on the other two, and failed below roughly 0.09 on all three (2.0–3.1 codes there). **The shipped palette clears the bar by 1.95× on `ls`, 3.48× on `kernel32` and 2.24× on `bat`** — not the "four to six" this paragraph claimed at round 4's ramp, where it was true. On the finished sheets rather than the driver, A reads **17.09 / 29.11 / 14.10 / 27.89** (shipped crop) and **15.78 / 29.62 / 11.40 / 26.33** (at round 3's disc radius) — those are round 4's *look* on round 4's palette, they are the figures round 4's gate table records, and the `decide` mode asserts their panels digest by digest. **A: four of four, on both geometries**, and on round 5's own sheets it is 17.77 / 27.23 / 11.40 / 23.71, so the gate's verdict is unchanged by the correction. It is lower than round 3's 18.36–38.59, which is expected and is the point: this palette is less colourful because the reference photographs are, and the margin was never the objective.
>
> **A's flattened control is nearly discharged.** §7.16.6 says the flattened-entropy control "scores 0.00 at every chroma"; that is exactly true of the *driver* and was never true of a finished sheet, where the tone chain and the marks put a little colour on the page anyway. Round 1 measured 6.87–24.01, round 3 measured 0.65–6.15, and round 4 measures **0.08–1.51** — a quarter of round 3's and a twentieth of round 1's, because the luminance-mapped shoulder no longer turns bright coloured pixels into differently-bleached whites. The sentence should say "0.00 on the driver, and under 2 codes on a finished sheet, against 11–36 for the plate".
>
> **B has a floor of 44 points and the floor is arithmetic, not structure.** Condition B reads each inked pixel's Oklch **hue** off the finished 8-bit sheet. The hue of an achromatic colour does not exist, and what the conversion returns for one is the arctangent of two floating-point residues — an arbitrary angle that is nonetheless a *deterministic function of the grey level*, so it inherits the luminance field's spatial structure and scores as though it were hue structure. Measured, on the zero-chroma driver render, which is grey to the bit (the maximum spread between any pixel's channels is **0** codes, over **23** distinct grey levels): **B = 44.20%** on `kernel32` and 44.21% on `ls` and `bat` — a floor of **44 points**, not 27, and not near zero. *(27.14% and "26 grey levels" were this paragraph's figures at round 4's ramp; the driver sweeps the shipped ramp, round 5 moved it, and the review's blocker 32 caught both. The premise was re-checked rather than assumed — the sheet is still achromatic to the bit — so the finding is unchanged and larger.)* Restricted to pixels of at least 0.02 Oklch chroma — a quarter of the reference photographs' median — the same sheet scores **0.00%**, which is what this section has always said a colourless control should score, and the `driver` mode now prints that restricted column beside the unrestricted one so the statistic's domain is visible in its own output (rule 5).
>
> So the restriction is not a bar being widened; it is the statistic being computed where it is defined, which is §11.8.1 rule 5's instruction. **B is therefore reported twice from round 4 on, and the restricted figure is the one that means anything.** Rounds 1–3's B figures were all unrestricted and are inflated by an unknown amount up to that floor, which is one more reason not to read a trend into them.
>
> **And B fails on two of four subjects.** With the floor, at 2048² on the shipped crop, plate against spatially permuted control: `ls` 37.11 / 21.57 (margin **15.54**), `kernel32` 86.15 / 26.01 (**60.14**), `bat` 50.76 / 23.65 (**27.12**), sparse 45.77 / 49.11 (**−3.34**). Unrestricted: 21.95 / 69.48 / 22.90 / 6.57. Either way the plate clears on `kernel32` and fails on the sparse fixture; `ls` and `bat` swap sides depending on which measurement is used. Three things are happening at once and only the first is about the plate:
>
> * **The permuted control is not a null**, and this is the third round in a row in which the interesting thing about B is its control. Permuting the entropy curve does not permute the *packing* statistic, which is the tone field over 55–80% of the sky, so the control keeps real spatial structure — and the chroma restriction selects the pixels where that structure is strongest, which is why the control's own score rises from 10–11% to 22–26% under it.
> * **The crop costs 3 to 6 points** by itself: at round 3's disc radius the same sheets read 27.28 / 72.44 / 25.45 / 2.66 unrestricted, because two of the 64 patches per row are now off-frame and the statistic has less of the sky's large-scale hue variation to work with.
> * **A less colourful palette is measured less well by this statistic**, for the reason above: round 4 puts far more of the disc near the neutral axis than round 3 did.
>
> **Amended by PR 33a, round 6, which adds the instrument five rounds were flown without and reports what it says.**
>
> Conditions A and B are about *colour*, and the flatness condition the prototype added in round 2 counts pixels whose 3 × 3 luminance neighbourhood spans under two sRGB codes. None of the three can see the defect that has actually kept this plate from reading as a photograph, which is the **shape** of its iso-luminance contours: an area-preserving stir of a smooth field makes long smooth arcs at one scale, and a nebula has knots and hooks at every scale. Worse, the flatness condition has twice been shown to move without any defect being removed — fifteen points from raising the ground grain (round 4), a halving from seeded noise (round 5).
>
> **The statistic.** At an explicit ladder of scales `s` — the luminance field blurred to `s` pixels first by **three box passes**, which is the same approximation the prototype's own blur uses and whose rounded radius overshoots the nominal `s` by 22% at `s` = 2 falling to 1.5% at `s` = 32, so nothing finer contributes and the label `s` is nominal — take the isophote curvature `k = (Lx²Lyy − 2LxLyLxy + Ly²Lxx)/(Lx²+Ly²)^{3/2}` over the upper half of the gradient distribution, and report the median and 90th percentile of the dimensionless `|k|·s`, plus the slope of `log₂ median` against `log₂ s`. Three regimes disagree about it and the disagreement is the design: long smooth arcs of radius `R` give `|k|s ≈ s/R`, small and rising with slope +1; structure at every scale gives `|k|s ≈ 1` at every scale, slope 0; and the value at small `s` says how convoluted the finest visible band is.
>
> **The three photographs the band is measured from, with their provenance, because the band is what the whole verdict is stated against.** They are not in the git history — `gallery/` is excluded from the repository, so nothing under it can be committed — and the review's finding 13 is that this made every reference figure in three rounds a *remembered* number, which is what §11.8.1 rule 1's "re-measured on every run rather than remembered" exists to prevent. This table is the durable half of the repair; `gallery/refs/PROVENANCE.md` and the files themselves are the local half, and `gallery/shape.py` now **measures** the band from them and prints `[RECORDED, not measured]` when they are absent. **The instrument is on the same side of that line as the photographs, and the sentence is owed:** `shape.py` is itself under the excluded directory, so a reader with only the repository can obtain the same bytes and reimplement the statistic from the specification in this subsection — the curvature formula, the ladder, the upper-half gradient gate, the three-box blur with its radius bias, the 1280 px common width, min and max across the three photographs — but cannot *run* the tool that produced the numbers. Reproducible in principle, not executable in practice. That is the project's scratch-directory convention rather than anything this plate did, and it is why the statistic is specified here in full rather than by reference.
>
> | file | subject | dimensions | sha256 |
> |---|---|---|---|
> | `heic1501a.jpg` | Pillars of Creation, WFC3, 2015 (ESA/Hubble & NASA) | 1280 × 1335 | `285e1f921b1fc258f48532e83dcfd30a7f9bcc704e1af9b0fa2c6468e31bc39d` |
> | `heic0707a.jpg` | Carina Nebula panorama, ACS, 2007 (ESA/Hubble & NASA) | 1280 × 620 | `8071632a2d895f0bfdb8b5ff80456eafc3ff71ee2b8fa8e28b84b5994fcec4d3` |
> | `opo0613a.jpg` | Lagoon Nebula, 2006 (NASA, ESA, STScI) | 1280 × 1731 | `25bf29fbfb931f355200a911e9ff865da0535aa367fbe0eb704d2a24133edb08` |
>
> Fetched from ESA/Hubble's public archive at the "screen" size, which is what 1280 px means throughout: `curl -sSLo <id>.jpg https://esahubble.org/media/archives/images/screen/<id>.jpg`. ESA/Hubble still images are CC BY 4.0, so committing them would be permissible with attribution if the directory were tracked; the obstacle is the exclusion, not the licence. **The band re-measures from these bytes to the digits printed above**, which is how the recorded literals were checked rather than trusted.
>
> **Its controls, which are the part that makes it evidence.** An analytic laminar field reads median 0.003–0.100 with slope **+1.29**; white noise reads 0.338–0.410 with slope **+0.06**; and the three reference photographs read **0.192–0.338 with slope +0.14 to +0.16**, agreeing with each other to within 0.02 of slope. So the references occupy a **band with two sides** — laminar structure falls below it and white noise rises above it — which is the property condition C never had. *(A fourth control **set** was added by the third review pass's finding 28 — the one that produced rule 1's row 26 — and it is a sweep rather than a single field: four families of synthetic scale content, printed by `shape.py --single-scale`, whose purpose is to say what a **slope** means rather than where the band is. Its table is with the per-scale comparison below.)*
>
> **The band has two sides at `s` ≥ 4 and one side at `s` = 2 — which is the octave the deficit is deepest in, though not the only one it is present in** (the per-scale table below is what settles that, and it says the deficit re-opens above `s` = 8). A third control says so and the review found it built and unreported: *blurred* noise — white noise smoothed to σ = 3 and re-contrasted — reads **0.207 at `s` = 2, inside the reference band, with a slope of +0.23 that is the plate's own**, and only overshoots from `s` = 4 up (0.313 / 0.388 / 0.394 / 0.417). So the claim this paragraph made in its first draft, that the statistic "cannot be improved by adding texture without the overshoot showing", is **false at the finest scale** and true above it. It is now the third row of every table the tool prints, measured on each run rather than remembered.
>
> **And the texture this plate actually has was measured rather than assumed.** The seeded field's amplitude was swept (1.4 / 2.8 / 4.5 / 7.0) through the ladder: at its most effective setting it raises `s` = 2 by **+17.0%** on `kernel32` and **+20.9%** on `ls`, and it **never overshoots the band at any scale or amplitude**, because it is multiplicative on a field that is mostly dark. So the honest statement about the seeded variant is not that an overshoot would expose it — it would not — but that the ladder shows the gain is small and confined, which is what the eye said.
>
> **The slope is resolution-bound and the medians are not, which is why every comparison here is pinned at 1280 px.** The same `kernel32` sheet measured at three sizes:
>
> | median \|k\|s | s=2 | s=4 | s=8 | s=16 | s=32 | **slope** |
> |---|---|---|---|---|---|---|
> | native 2048 px | 0.080 | 0.128 | 0.186 | 0.211 | 0.210 | **+0.35** |
> | 1280 px | 0.106 | 0.164 | 0.200 | 0.208 | 0.216 | **+0.24** |
> | 640 px | 0.152 | 0.188 | 0.200 | 0.213 | 0.219 | **+0.12** |
>
> The `s` ≥ 8 medians hold to **±0.02 over a 3.2× range**, which is the claim worth making and the one condition C cannot make — C moves **27.52% → 16.12% → 7.89%** over *renders* at 2048 / 1024 / 512, a factor of 3.5, and **27.52% → 17.87% → 9.60%** over box-average *downscales* of the one 2048² sheet — two operations, two ladders, both size-dependent, and the prototype's `one` mode prints the second so the figure is the tool's rather than a transcription. But the **slope swings 0.23 across that range**, and the gap it is used to measure — the references' +0.14…+0.16 against this plate's +0.24 — is 0.08 to 0.10. **The drift is about three times the effect**, and at 640 px this sheet's slope sits below the reference band. So the slope may be compared only between images of the same width, it is not evidence of anything on its own, and the ladder is what carries the finding. That is a stronger reason to pin the comparison at 1280 px than the one first given.
>
> **Three things it cannot do, and the first is a control that does not separate.** *Round 1's camouflage disc scores median 0.211–0.312 with slope +0.07, which is better than round 5's* — because posterisation makes jagged contours, which are highly curved at every scale. So this statistic is **specific to the laminar defect and blind to posterisation**, exactly as the flatness condition is the reverse; neither is usable alone and the pair is the instrument. Second, it is an image statistic, so §11.8.1 rule 6 applies to it in full: a process that adds contour structure at scale `s` improves it at scale `s` whether or not that structure is data. What it adds over C is that the ladder shows *at which scales* the change happened. Third, its **summary slope can fail where its ladder does not** — round 6's zoom blur moved the slope toward the references while the ladder correctly reported fine-scale curvature up and coarse-scale curvature down.
>
> **What it says about this plate, which is the reason it was worth building.** At 1280 px, against the reference band — and **with condition C in the table**, because the two are a pair and each is blind to the other's defect, so quoting one alone is quoting half the instrument:
>
> | median \|k\|s | s=2 | s=4 | s=8 | s=16 | s=32 | slope | **C, 2048²** |
> |---|---|---|---|---|---|---|---|
> | the three references | 0.192–0.236 | 0.213–0.247 | 0.235–0.276 | 0.266–0.308 | 0.281–0.338 | +0.14…+0.16 | 0.34–1.83 (at 1280) |
> | blurred-noise control | 0.207 | 0.313 | 0.388 | 0.394 | 0.417 | +0.23 | — |
> | `kernel32`, round 5 honest | **0.106** | **0.164** | 0.200 | 0.208 | 0.216 | +0.24 | 27.52 |
> | `bat`, round 5 honest | **0.111** | **0.183** | 0.232 | 0.253 | 0.262 | +0.29 | 11.29 |
> | `ls`, round 5 honest | **0.067** | **0.116** | 0.176 | 0.231 | 0.284 | +0.51 | 21.51 |
> | sparse, round 5 honest | **0.084** | **0.145** | 0.230 | 0.301 | 0.324 | +0.50 | 26.27 |
> | round 1's camouflage disc, `kernel32` | 0.211 | 0.281 | 0.312 | 0.290 | 0.260 | +0.07 | 72.80 |
>
> **Compared per scale — which is the whole point of a scale-explicit statistic — no strong subject is inside the band at any scale, and the deficit does not close.** As a share of the band's lower edge:
>
> | | s=2 | s=4 | s=8 | s=16 | s=32 |
> |---|---|---|---|---|---|
> | `kernel32` | 55% | 77% | **85%** | 78% | 77% |
> | `bat` | 58% | 86% | **99%** | 95% | 93% |
> | `ls` | 35% | 54% | 75% | 87% | **101%** |
> | sparse | 44% | 68% | 98% | **113%** | **115%** |
>
> The deficit is **deepest in the finest two octaves** — 55–58% of the lower edge on the two strong subjects — narrows to a minimum at `s` = 8, and then **re-opens**: `kernel32` sits at 77% of the lower edge at `s` = 4 and 77% again at `s` = 32. Its cause at the fine end was measured in round 5 from the other side: the median source separation between horizontally adjacent pixels is 1.78 px at 2048², so the field is sampled below its own structure there and the finest octave arrives as aliasing rather than as filaments. Two independent instruments, one on the image and one on the map, agree about the fine end; **nothing explains the coarse end except that this plate is not a photograph at any scale.**
>
> **The two subjects that do enter the band are `ls` and sparse — the two this document calls marbled endpaper — and that is not a contradiction, which is now measured rather than argued.** The first version of this paragraph explained it as a "single-scale signature" and added "which is precisely what a slope of +0.50 means". Half of that was right and the slope attribution was wrong; the instrument was one call away and was not asked, which is §11.8.1 rule 1's row 26 and its own instrument clause. Four families of synthetic field, all built and measured by `gallery/shape.py --single-scale` on every run at the common 1280 px width, as shares of the same band's lower edge:
>
> | family | member | s=2 | s=4 | s=8 | s=16 | s=32 | slope |
> |---|---|---|---|---|---|---|---|
> | **arcs** — this section's own single-scale field, frequency swept | 853 px | 1% | 0% | 0% | 1% | 3% | **+0.75** |
> | | 213 px | 1% | 2% | 4% | 8% | 35% | **+1.29** |
> | | 53 px | 1% | 2% | 5% | 9% | 20% | **+1.13** |
> | **blobs** — band-limited isotropic structure at one scale | ~3 px | 120% | 175% | 211% | 254% | 353% | +0.51 |
> | | ~20 px | 24% | 42% | 71% | 110% | 145% | **+0.80** |
> | | ~50 px | 10% | 18% | 33% | 55% | 97% | **+0.94** |
> | **power law** — scale-free, `P(k) ∝ k^−β` | β = 1 | 154% | 160% | 155% | 144% | 132% | +0.08 |
> | | β = 3 | 92% | 94% | 93% | 87% | 90% | +0.12 |
> | **low pass** — a structure floor with content at every scale above it | floor ~8 px | 52% | 87% | 129% | 144% | 143% | **+0.51** |
> | | floor ~16 px | 28% | 49% | 81% | 116% | 131% | +0.71 |
> | `ls` | — | 35% | 54% | 75% | 87% | **101%** | **+0.51** |
> | sparse | — | 44% | 68% | 98% | **113%** | **115%** | **+0.50** |
>
> **The four constructions, in full, to the standard the band above is held to** — the review's finding 36, and the same argument as the photographs' provenance table: the instrument lives outside the repository, so the document is what survives a clone. All four are 1280 × 1280, 8-bit, written as PNG and measured by the ladder already specified. **Arcs:** `sin(2π(n·x + 1.4·sin(2π·1.1·y)))` over the unit square mapped to `128 + 90·(…)` and clipped, at `n` = 1.5 / 3 / 6 / 12 / 24 cycles — this is the laminar control's own construction with `n` swept, and `n` = 6 *is* the laminar control. **Blobs:** a difference of the ladder's own three-box blur at `s` and `2.5·s` over one field of standard normal noise, `s` = 3 / 8 / 20 / 50 px. **Power law:** the same noise field's FFT multiplied by `k^(−β/2)` with the DC term's `k` set to `1/1280`, inverse-transformed, `β` = 0.5…3. **Low pass:** the same noise field blurred to a floor `R` = 2 / 4 / 8 / 16 / 32 px. The three noise families are re-contrasted to a fixed `128 + 45·(f − mean)/σ` before quantisation, because a difference of blurs loses amplitude as its scale grows and a fixed gain would measure the quantiser instead of the field; the noise is one draw of NumPy's PCG64 at seed 28. **Seed sensitivity is checked rather than assumed, by `shape.py --seed-check`:** over seeds 28 / 29 / 1234 the floor-8 slope reads +0.51 / +0.54 / +0.51 and the 20 px blobs +0.80 / +0.81 / +0.80, while the levels move by up to 14 points at `s` = 32 (143 / 157 / 140) — so the two slopes the conclusions rest on are seed-robust and the levels are one draw and are quoted as one.
>
> **What survives, and it is the load-bearing half.** A field can sit far below the band finely and inside it coarsely — the 20 px and 50 px blobs and the floored fields all do — so `ls` and sparse entering the band at `s` ≥ 16 is a property of *where their content is* and not evidence that they read as photographs. **Band membership at one scale says nothing on its own and must be read with the slope.**
>
> **What does not survive is the attribution.** A single characteristic scale is the **+1** regime this subsection's own table names, and the arcs measure it: +0.75 to +1.29, at **1–2%** of the band's lower edge at `s` = 2 and rising to **3–35%** by `s` = 32 — the fine end is where the twenty-fold gap to `ls`'s 35% sits, and an earlier draft of this sentence said "1–2% at every scale", which is row 25's own error in the row after it (the review's finding 33; rule 1's row 28). Among the band-limited blobs the members whose *profile* resembles `ls` read **+0.80 to +0.94**; among those blobs the only member reading +0.51 is the 3 px field, which sits at 120–353% — the opposite end of the instrument. And a scale-free field is flat (+0.06 to +0.12). So "+0.50 means one scale" is false in three families at once.
>
> **What the two thin subjects' ladders do match is a *floor*, not a scale**, and this is the replacement claim, stated with its own limits. Low-pass noise — no content below a floor `R`, content at every scale above it — is the only family here that reproduces `ls`'s slope and its level together: the floor ~8 px member reads **+0.51**, `ls`'s exactly, and the ratio between them is near-constant across the whole ladder — `ls` is **0.58–0.71×** the floor-8 field (sparse 0.76–0.85×), which is the same slope with a lower intercept, i.e. the same distribution of structure with less of it. **The claim rests on those two legs and on no third, which took three drafts to get right.** The third draft's leg was the coarse-end rise, and measured over all twenty members it does not discriminate at all. As a share of the band's lower edge from `s` = 16 to `s` = 32 (`shape.py --single-scale` prints the column): the nine single-scale members rise **+11.3% to +477.8%**, the eleven floored and scale-free members **−15.7% to +53.4%**, and those two ranges **overlap between +11.3% and +53.4%** — with `ls` at **+16.4%** and sparse at **+1.9%** sitting inside the overlap. The 8 px blob rises +11.3%, *less* than `ls`; the 32 px floor rises +53.4%, far more. So the rise cannot place either thin subject in either family and is not evidence here; the first draft of this sentence said "every single-scale field keeps climbing steeply", the second said the floored fields "flatten or fall (−7% to +13%)" — a range no population supports, and one that excluded the +16.4% it was being used to place — and the third says what the ladder says, which is that this quantity is silent. That is the review's finding 38 and §11.8.1 rule 1's row 30. So the honest description of `ls` is **broad-band content above a structure floor, weighted toward coarse scales** — which is a respectable thing for a stirred field to be, and is not a single scale.
>
> **And what is not established, said rather than implied:** that the floor is the transport's. It is consistent with round 5's source-separation measurement — a field stirred until adjacent pixels sample material 1.78 px apart has a smallest structure size by construction — but a floor fitted at 1280 px against a separation measured at 2048² is not the same quantity, and no experiment here converts one into the other. `ls`'s +0.51 remains the quantitative form of "marbled endpaper" as a *description* of its ladder; the mechanism behind the floor is unmeasured and is marked so.
>
> **The sentence this replaces said the opposite and was the round's central positive finding.** "At scales of 8 pixels and coarser this plate's contours are as convoluted as a press image's … the structural gap is confined to the finest two octaves" was asserted in bold four lines below the table that falsifies it. The error was a range compared to a range: `kernel32`'s 0.200–0.216 *across scales 8–32* against the references' 0.235–0.338 *across the same scales*, read as "inside" when the two intervals are disjoint and ours lies wholly below. It survived the first review because the table then printed the band as one range with no `sparse` row, and **printing the band per scale is what exposed it** — an argument about how a measurement is reported, not only about this claim. §11.8.1 rule 1's row 25. The verdict is unaffected and strengthened: the plate is **further** from the references than the PR claimed, at every scale.
>
> **And it settles the round-5 question it was not built for — per subject, because the effect is not one number.** The seeded field halves condition C. What it does to the finest octave, at the shipped amplitude, at 2048² measured at 1280:
>
> | median \|k\|s at s = 2 | honest | seeded | change | slope honest → seeded |
> |---|---|---|---|---|
> | `kernel32` | 0.106 | 0.111 | **+4.7%** | +0.24 → +0.24 |
> | `bat` | 0.111 | 0.133 | **+19.8%** | +0.29 → +0.23 |
> | `ls` | 0.067 | 0.076 | **+13.4%** | +0.51 → +0.48 |
> | sparse | 0.084 | 0.085 | **+1.2%** | +0.50 → +0.46 |
>
> So the range is **+1.2% to +19.8%**, and **the slope moves on three of the four subjects** — an earlier draft of this paragraph quoted `kernel32`'s +4.7% as "5%" for all of them and said the slope moves "not at all", which was the friendliest member of the range read as its summary. The shortfall it is set against is a factor of **1.7 to 3.5** depending on subject, so the conclusion is unchanged and the arithmetic it was stated in was not. It is still not quoted in favour of the seeded variant — rule 6 forbids that, and the blurred-noise control above shows there is no overshoot to catch it with at this scale — but where two instruments disagree about a picture, the one whose controls separate is the one to keep.
>
> **What follows for the decision.** §7.16.6 already says B "is not the decision" and that it "fails only if the hue channel has come unwired from position". On `kernel32` the hue channel is wired by 60 points; on `ls` and `bat` it is wired by 16 to 27; on the sparse fixture, whose 103 entropy windows are 1.6 per patch, the statistic has never been able to say anything and now says the wrong thing with a negative sign. **B should be rebuilt or retired before this plate ships**, and the shape of the rebuild is visible in the failure: it needs a control that destroys the *tone* field's spatial order as well as the hue's, and a hue estimator with a domain. Neither is a change to the plate.

> **PR 33c: condition A is reported on the shipped plate and passes four of four; condition B is *retired*, which is the choice this subsection asked the shipping PR to make.**
>
> **A, on the finished sheets the plate draws at 2048², in §7.16.6's own units** (64 patches, each renormalised to a common luminance, median pairwise distance in sRGB code values, the prototype's `median_pairwise` expression):
>
> | | `ls` | `kernel32` | `bat` | sparse | *the orrery* |
> |---|---|---|---|---|---|
> | **A, in codes** | **16.16** | **28.68** | **12.30** | **24.74** | **0.14** |
> | round 4's prototype sheets | 17.09 | 29.11 | 14.10 | 27.89 | — |
>
> **Four of four, clearing the bar of 6 by 2.1× to 4.8×**, and within 6–13% of the prototype's — which is the agreement to expect rather than equality, because the plate's id is not the prototype's and §6.1 therefore gives it a different sky (§7.16.1). The plate's own `the_hue_channel_is_wired_to_the_measured_entropy_field` re-measures it at 512², where it reads 16.53 and moves by under 2% from the 2048² figure, so the statistic is not a resolution artefact.
>
> **The last column is the control §7.16.6 could not build from a synthetic input: a real plate with one ink.** *(This read "the control this subsection spent three rounds wanting", which is not what those rounds wanted — the round-4 amendment above reports A's flattened-entropy control measured in three successive rounds, 6.87–24.01 then 0.65–6.15 then 0.08–1.51, and what three rounds wanted was a rebuilt **B**. The review's finding 19.)* The *orrery's* own 2048² sheet, through the same instrument, reads **0.14 codes**: one ink, essentially zero chroma between patches, measured rather than asserted. A statistic that decides whether a second channel reads has to score nothing on the plate that has no second channel, and this one does — which is a stronger statement than any flattened control, because the orrery is a real plate drawing a real sky.
>
> **The shipped instrument is not quite this subsection's definition, and the deviation has now been measured both ways.** What runs is an 8 × 8 grid of the **sheet** with each patch's mean over **all** its pixels; what this subsection defines is 64 equal-area patches of the **disc** with means over **inked** pixels only. PR 33c's review re-measured both columns under the literal definition and got **0.20–0.26 codes for the orrery** (against the shipped instrument's 0.14) and **21.94 for this plate's `ls` sheet** (against 16.16). The deviation is therefore *conservative for the plate* — a patch mean pulled toward the unlit ground shrinks the pairwise distances the plate must exceed — and immaterial for the control, whose sheet has no chroma to dilute. Both halves are disclosed in the test's own doc comment rather than left for the next reader to find, and the shipped form is kept because a grid of the sheet is what a full-bleed plate's frame actually is (§7.16.7).
>
> **Condition B is retired, and the shipped replacement is A with a control that removes the channel instead of rearranging it.** §7.16.6 already said "B should be rebuilt or retired before this plate ships" and named three defects; the decision is retirement, on the ground that all three are in the *statistic* rather than in its threshold: it has a 44-point arithmetic floor from the hue of an achromatic colour, its variance share is scale-invariant so a wash passes it unchanged, and its control is not a null — permuting the entropy curve leaves the **packing** statistic untouched, and that is the tone field over 55–80% of the sky, so the control keeps real spatial structure and scored 22–26% where a null scores zero. What B was *for* — "the hue channel has come unwired from position" — is what the retained test measures with A's absolute, floor-free statistic against a **flattened** entropy curve, which is §7.16.4's hue row's own proposed control: the plate reads 16.53 codes and the control 1.34, inside the "under 2 codes on a finished sheet" this subsection states. The rebuild B would have needed — "a control that destroys the *tone* field's spatial order as well as the hue's, and a hue estimator with a domain" — is not a change to the plate and is not worth a second statistic when the first one has a control that fires.
>
> **What is lost by retiring it, said rather than skipped:** B was the *structural* half of the pair — A is blind to *where* the colours are, and permuting the patches leaves it identically unchanged. The flattened control does not restore that: it says the hue channel reads the entropy field, not that it reads it *at the right place*. What covers the placement instead is the registration test (§7.16.1) and the plate's own hue path, which reads the ramp at the entropy of the same axis position the emission is sampled at — one expression, in one function, with no second index that could disagree. That is a weaker guarantee than a working B and a stronger one than a B that fails on the sparse fixture with a negative sign.

There is a real cost to the pair that is not paid by any other two plates in the set, and it should be visible when the count is read: the registry gains a seventh `Tier::Code` plate and no new ISA coverage, so a user with an aarch64 binary still has six plates and a user with an x86 binary now has two pictures of one sky. The set was twelve honest processes; it is now twelve plus one honest *re-exposure*, and that is a different kind of entry.

#### 7.16.7 Sparse subjects, caps, cost, and what it does not claim

**Sparse subjects (§7.2.3).** This plate inherits the orrery's answer and improves one part of it. The orrery is the design's model for the sparse-subject rule and its three fixes were an adaptive rank-based magnitude gauge, a veil over unclaimed executable bytes, and instruction-packing tone over the code region — "*three more fields on the page, not three fudges*". All three are inherited. What changes is the first: with luminance continuous, a sparse sky does not need a rank ladder to keep its stars legible, so the gauge is the star's own glow radius, quoted in units of the mean on-screen star separation the way §7.15 quotes every radius in units of the flock's mean spacing. Subject-gauged families: glow radius and spike length (by mean star separation, `N^(−1/2)` in the plane). Fixed-population families: the emission field's own resolution, the ground grain, the vignette. `ls` remains the thinnest subject, as it is on the orrery, and for the same reason — 327 marks — but the emission field is continuous where the stipple is a halftone, so the surplus canvas is filled by a field rather than by dots.

**Caps** (§12.3): **none reported, and the star cap is the reason to say so explicitly.** R1 gave this plate an astrograph_stars cap at 65,536 "which can bind" — spelled here without backticks, as §11.8.1's convention requires of a name that is meant not to exist — and it cannot bind. `MAX_FUNCTIONS` is 65,536 (`exeviz-core`'s own limit), so `functions.len() > 65_536` is unreachable and the orrery's identical `MAX_STARS` guard is dead code in the same way — which is §11.8.1 rule 3's vacuous channel approached from the other side, a cap that never reports rather than one that always does. So this plate reports nothing and owes rule 3's other half: the test that drives its densest reachable parameters and asserts every limit stays clear. The limits themselves: stars bounded by `MAX_FUNCTIONS` and therefore by the schema rather than by the plate; emission-field light samples a fixed count per 2048² scaled by area, like the orrery's 1.1 M stipple candidates; spikes 256 by (luminance desc, function index asc), a fixed count. **And the same finding is debt against §7.8 and §12.3**, whose orrery row advertises "stars ≤ 65,536 (the function cap)" as a cap: it is a bound that the analysis cap makes unreachable, and the row should say so or drop it.

**Cost, measured on the plate this one shares its work with.** §7.8 declares `CostClass::Medium` as a budget and has never been measured; it is measured here, because measuring it is now cheap and because this plate's estimate is built on it. Rendering **from a sidecar** at 2048² on the documented eight cores, fastest of several runs on a machine that had a concurrent build on it — so an upper bound with a wide spread rather than a clean figure — the orrery takes **2.8 s (`ls`), 3.0 s (`kernel32`) and 3.1 s (`bat`)**, with individual contended runs as slow as 9.9 s; at 512² it is **0.24 s and 0.28 s**. *(A second box measures the same render at **1.32–1.42 s** — PR 33c, and its review re-measuring it — which is a different machine rather than a correction: §12.1 quotes every timing in this document for the documented reference hardware, and neither figure is that hardware's twin. The pair is recorded rather than reconciled, which is rule 1's "date it" cure for a number two instruments disagree about.)* So §7.8's `Medium` is conservative by a factor of about four, and §7.17's table now carries the measurement.

The astrograph's own arithmetic starts there. It keeps the axis, the fold, the flow, the tone field and the star placement — the bulk of that 3 s — drops the type, the limb, the comb, the figures and the cartouche, and adds two things: a per-pixel composite over the 2.44 Mpx disc through a hue LUT (murmuration's 512-entry sky LUT is the precedent, and a LUT is what keeps the gamut mapper's twelve-step bisection off the inner loop), and the glow.

**The glow is the only line that can go wrong, and R1 priced the wrong algorithm for it.** A halo whose radius varies per star is not one blur: blurring a canvas of impulses once gives every star the same halo. It is therefore drawn as a **fixed four-bucket ladder** — stars sorted into four radius classes by luminance, each bucket accumulated into its own quarter-resolution plane and blurred once — which is a fixed count rather than a per-star cost, is deterministic, and prices honestly. Measured blur kernels at 2048², single-threaded: 1.134 s at σ = 9 px, 4.920 s at σ = 24 px, 13.941 s at σ = 60 px; at quarter resolution a blur is 1/16 the pixels and 1/4 the kernel, so the four buckets together are under 0.2 s even with the widest at a σ = 48 px equivalent. Budgeting the composite at ~0.3 s and the four-bucket glow at ~0.4 s gives **≈ 3.7 s at 2048²**, comfortably inside `Fast`. The alternative — an analytic radial falloff evaluated per star into an additive buffer, which is what the orrery already does for 1.1 M stipple dots — is cheaper still and is the implementer's call; the bucket ladder is the one priced here because it is the one that bounds the cost from above. The declared class is nevertheless **`Medium`**, matching the orrery's, because a class is a budget and this plate has not been built. Peak render RSS is the orrery's plus two `f32` canvas planes for the emission field and its halo, ≈ 20 MiB over the orrery's, far inside §12.1's 457 MiB.

> **Measured by PR 33a, and the budget above is out by an order of magnitude in time and by a factor of sixteen in memory.** One 2048² sheet from a sidecar, whole-process wall time and peak RSS, single-threaded in a four-core cgroup on a box held near its thermal limit — so an upper bound with a wide spread rather than a clean figure:
>
> | | `ls` | `kernel32` | `bat` | sparse |
> |---|---|---|---|---|
> | the shipped orrery, for scale | 1.46 s / 36 MiB | 1.47 s / 38 MiB | 1.47 s / 45 MiB | 1.49 s / 34 MiB |
> | round 2, one transport | 17.96 s / 176 MiB | 17.91 s / 180 MiB | 18.75 s / 183 MiB | 18.55 s / 175 MiB |
> | round 3, the eight-layer stack | 31.08 s / 269 MiB | 32.21 s / 273 MiB | 31.23 s / 276 MiB | 34.63 s / 266 MiB |
> | **round 4** | **33.75 s / 319 MiB** | **36.10 s / 324 MiB** | **35.15 s / 326 MiB** | **32.42 s / 315 MiB** |
>
> Against "≈ 3.7 s" and "≈ 20 MiB over the orrery's" that is **nine to ten times the time and about seven times the orrery's whole footprint**. Almost none of it is the glow the paragraph above worried about: it is the volume integral — eight layers × 2.44 M disc pixels × (a bilinear transport lookup, a Hilbert index, two field samples and a ramp lookup) — and round 3's notes name two available repairs (holding the integrator's step at the plate's own eighth for the short layer hops, which would cut 104 substeps to 43; and the transports at quarter rather than half resolution, measured at 7.5 s against 18.6 s for a median difference of 0 sRGB codes). Round 4 adds 1.5–4 s and about 50 MiB on top of round 3, for the veiling glare's three canvas planes and the starlight's three, which is the cheapest thing in the table per unit of picture.
>
> **`CostClass::Medium` is not survivable and this section says `Slow`.** Three rounds have now measured 31–39 s a sheet against a budgeted ≈ 3.7 s, so the class above is corrected here rather than deferred again: **the astrograph's declared cost class is `Slow`**, and the ≈ 3.7 s figure is retained above only as the estimate rule 1's row 24 records as falsified. §7.17's row carries the old budget and is corrected with it. What is still deferred, and only this, is whether a *built* plate should instead be made cheap enough for `Medium` — round 3 named two available repairs (the integrator's step on the short layer hops, and quarter-resolution transports) and neither has been spent.

**What the plate does not claim.**

1. **No depth, no occlusion, nothing behind anything** (§7.16.3). The dark is empty, not veiled.
2. **No new information about the call graph.** It draws no edge, no figure and no community boundary; where clusters appear it is because the stars are clustered, which measured is true of one of the three subjects.
3. **Hue is disorder, not material.** A string table and a compressed blob at the same entropy get the same colour, and §7.16.4's row says so.
4. **It is not registered with the orrery, and does not claim to be.** The two plates share the axis, the fold and the disc — the same layout, asserted bit-identical before the warp — and draw independent flows, so the same function lands a median of 5.4% of the disc radius apart — 82 px at 2048² at the shipped crop, measured on the two shipped plates (§7.16.1's PR 33c amendment; the 64 px this line carried was measured against the pre-crop geometry). The sheets are the same sky at the scale of a region and are not comparable mark for mark; a reader who lines them up and finds a star moved has found the second instrument, not a bug.
5. **It does not widen the portfolio.** `Tier::Code`, like the plate it is paired with, so it declines exactly the inputs the orrery declines.

**Authored:** the black ground; the hue ramp's two ends; the glow and spike ladders; the decision to photograph the disc broadside and full-bleed. Not authored: every position (the orrery's, by construction), every luminance, and the field the hue is stretched against.
**Bandwidth:** a *map*, and the same map the orrery draws — one star per function with file-backed bytes, one point per thunk — plus a *two-channel* field where the orrery has one. Nothing is aggregated that the orrery does not aggregate, and one thing is disaggregated: the seven-rank ladder becomes a continuous luminance.

> **Amended by PR 33a, round 4, in three places: the *Authored* list is longer, the bandwidth line is smaller, and "full-bleed" turns out to cost data.**
>
> **The crop is the substantive one.** "Photograph the disc broadside and full-bleed" has been in the list above since the section was written and no prototype round obeyed it: rounds 1–3 put the disc inside the frame at 0.43 of the canvas edge, with a black margin all the way round and a soft circular edge, which reads as a specimen in a dish rather than as a photograph. Round 4 obeys it, at **0.75** of the canvas edge, chosen by a sweep (0.43 / 0.50 / 0.575 / 0.675 / 0.7071 / 0.75 / 0.85) rather than by argument, and the choice has a reason that is not aesthetic: 0.7071 is where the frame's corner first reaches the rim, and §7.16.3's boundary fold occupies the outer 4.5% of the radius, so **0.75 is the smallest crop that both fills the frame and keeps the fold out of the picture** (`0.5·√2 / 0.955 = 0.7405`). Drawing the fold would be drawing the projection, which §7.16.3 forbids in as many words.
>
> **What it costs is measured and it is not small.** The frame retains `4·(0.5/0.75)²/π` = **56.6% of the disc's area**, and the marks outside it are not drawn: **57.1% of `kernel32`'s stars, 57.4% of `bat`'s, 73.4% of `ls`'s and 64.1% of the sparse fixture's** survive the crop. So the bandwidth line above needs a clause it did not have: this plate is a map of **the part of the sky in frame**, and about two fifths of every subject's functions are off it. That is a real loss and it is the price of the composition — §7.2.2 permits the frame to be authored and this is a frame, applied identically to every subject, but §7.2.4 requires the cost to be stated in the plate's own units and the units here are functions. A reader who wants every function wants the orrery, which draws the whole disc inside its limb.
>
> **The *Authored* list gains three items and each is an instrument rather than a datum.** *The veiling glare* — a broad faint halo around the bright end, from scatter in the optics; §7.16.4's amendment measures what it costs the ordering (0.0014 of rank correlation, an eighth of the haze's) and admits it on that. *The star tint's amplitude* — a star's hue is measured (the ramp at its own offset's entropy) and how far toward it a star is taken, 0.55, is chosen. *The grain's amplitude* — raised from a level that could not be seen to one that can, which stays inside §7.2.1 corollary 1's explicit exemption for uniform ground texture and is reported under §11.8.1 rule 6 because it improves the plate's own flatness statistic without removing anything. The vignette was always authored and was always in the list by implication; it is named here so the list is complete.
>
> **And one authored element is retired**, which is worth as much as adding three: the prototype faded the emission to nothing over the outer tenth of the disc, so that a hard circular edge would not read as an orb. At the shipped crop there is no edge in the picture, so the fade is gone from it — it survives only in the control render at round 3's geometry.

> **Amended by PR 33a, round 5: the plate cannot have the references' tonal distribution and their structure at the same time, and that is a fact about its process rather than a tuning problem.**
>
> Round 4 matched the reference photographs' lightness distribution and left their *structure* a factor of eight to a hundred away: condition C, at matched pixel dimensions, reads 0.34–1.83% on three press images and 14.2–33.3% on round 4's four sheets. Round 5 went after the difference with four structural moves and the result is one sentence: **the only source of local contrast this plate has is its global contrast.** A real nebula is turbulent at every scale, so it can be narrow in tone and rich in structure at once; this plate's emission is a smooth measured field carried by a smooth flow, so a narrow tonal band is a *flat* band. Raising the emission exponent from 2.40 to 5.00 buys a quarter of `kernel32`'s flatness and half of `ls`'s (C 21.4 → 16.2 and 19.2 → 9.9) and costs the 95th percentile of luminance, 218 codes against the references' 99–188. That is the trade, it is now taken deliberately, and no setting escapes it.
>
> **Three of the four moves were rejected by their own measurements, which is the useful part of the round.**
>
> * **An emission floor** — `floor + (1 − floor)·x^k` rather than `x^k`, to keep the faint sky faint rather than absent, and the one operation that provably cannot cost the ordering anything because it is additive. It **makes the sheet flatter**: at exponent 5.00 a floor of 0.055 takes condition C from 16.18% to 26.96% on `kernel32` and from 9.97% to 27.42% on `ls`, because a pedestal compresses the relative contrast of everything standing on it. Rejected.
> * **A steeper absorption transfer**, on the argument that the references are made of hard-edged silhouettes against glow and that `exp(−k·(1−p)^e)` with a larger `e` would confine the absorption to genuinely cold material. It is the arithmetic read backwards: at the dusty end the exponent does nothing (`1^e = 1`), so all a steeper transfer can do is *remove* absorption from the middle of the ramp — and the middle of the ramp is where the structure is. C goes 16.18 → 19.62 and the flat share of the brightest decile 57.6% → 80.9% as `e` goes 2.4 → 7.0. **The absorption earns its place by acting on the mid-entropy gas.** Rejected.
> * **A finer transport spectrum.** §7.8's ladder is persistence 0.62 at lacunarity 3.0 over four octaves, and the proposal was that the fine octaves barely fold anything. **That premise is false and the measurement is the interesting part**: displacement falls by 0.62 per octave while wavelength falls by 3, so the *shear* — which is what folds a flow — grows as `(0.62 × 3)^n = 1.86^n`, and the finest octave dominates the folding by a factor of six over the coarsest. The flow is not laminar because its fine octaves are weak; it looks laminar because at 4.5 units of stirring its fine structure has been stretched **below the pixel** (median source separation 1.78 px between horizontally adjacent pixels at 2048²). Every finer spectrum makes that strictly worse *and folds*: at persistence 0.90 the determinant is negative on 13.2% of the square at §7.8's own central-difference step and still on **1.02% after refining the step 64×**, and at six octaves on 11.6% after refinement — real folding, not the estimator's, and folding manufactures density, which is the caustic §7.8 rejected and §7.2.1 corollary 1 forbids. **The spectra that look more like gas are the ones that fold.** Rejected on the guarantee, not on taste.
>
> **The one that was adopted besides the exponent is a palette correction**, and it inverts an aesthetic complaint rather than obeying it. This plate's teal was said to read *electric*; measured, its chroma **maximum** is 0.092 against the references' 0.154–0.171, so the top end never overshot. What is wrong is the middle: p25/p50 of 0.019/0.028 against the Pillars' 0.030/0.043, because a straight Oklab segment between two nearly opposite hues passes 0.010 from the neutral axis and two thirds of the ramp is therefore almost grey. A saturated pixel against a near-neutral surround reads as electric on local contrast. Moving the cool end from 197° to **172°** bows the same segment away from the axis — closest approach 0.024, sheet median chroma up a fifth to a half — and it is still exactly two authored colours and one straight stretch, so §7.16.5 needs nothing new.
>
> **And the star field is not short on the subjects that matter, which was the last of the four questions.** Stars are one per function with file-backed bytes, so the population is data and a shortfall would be reported rather than fixed. Counted at 1280 px: **1,575 marks per megapixel on `kernel32` and 1,727 on `bat`** (stars plus thunk points, in frame after the crop) against **2,173–3,805 point sources per megapixel detected on the three references** — and the reference figure is an *over*-count, because the same detector run on our own marks-suppressed renders finds 3,596–7,241 per megapixel, which is gas knots and grain. So on the dense subjects the density is plausibly comparable and the instrument cannot say better. On `ls` (190) and the sparse fixture (145) the sheet is short by a factor of **11 to 26**, and that is §7.2.3 tier 3: a small program has less in it.
**Seeds:** `"warp"`, `"grain"`, `"jitter"`, `"dither"` — the fourth added by PR 33c, which shipped the plate and counted its layers (§11.8.1 rule 1's row 34; §7.16.7's amendment for what it does and why it needs its own index space). The `"warp"` layer has the same *name* as the orrery's and is deliberately **not** the same field: §6.1 keys a seed to `(plate, layer)`, so the two plates draw independent flows and the sheets are not registered (§7.16.1). The name is kept because the layer does the same job, and §6.1's inventory says the two are different fields so that nobody re-derives R1's mistake from the shared spelling. Not `"stipple"` or `"churn"` unless the emission field turns out to need the orrery's plane-space modulation, which is a prototype question and not a design one.

> **The prototype answered it, and the answer is no — with the declaration written out anyway, because it was pre-authorised and the next reader is entitled to both halves.** PR 33a round 3 built the seeded variant: a `"churn"` layer of six-octave value noise evaluated in **material** coordinates, so it is carried by the flow and has a different phase in every slab of the depth stack, multiplied into each layer's brightness. Multiplicative and clamped at zero, so like the orrery's churn it can shade a cloud and cannot invent one.
>
> **If that variant were ever adopted, this is its declaration, and §7.2.1 corollary 1 requires it in this document rather than in a comment: the plate's finest structural band would be noise.** It would be seeded from the fingerprint, so it would be deterministic and specific to the binary — the same input always draws the same wisps and a different input draws different ones — and it would nonetheless **mean nothing**. A viewer may not read its structure as data at that band, in the way §7.15's flock is a simulation whose *shape* is the data and whose per-bird turbulence is not.
>
> **It is declined, on a measurement.** Against the honest stack at the same settings the seeded twin moves a median of 10 sRGB codes per pixel and changes the picture almost not at all: A reads 28.55 against 28.86, B's margin 54.80 against 55.59, C 33.48% against 31.91%, and at 2048² the two sheets are hard to tell apart at a glance. The composition of this plate is set by the measured field's large-scale structure and by the haze, not by its finest band — so the noise buys no picture, and a declaration that buys no picture is a cost with nothing on the other side.

> **Round 5 voided that measurement and re-took it, and the answer is different. The question is now open and is the user's, not this document's.**
>
> **Why round 3's number does not stand.** It was taken on a sheet whose median Oklab chroma was 0.006–0.012 with a fifth of its disc at literally zero chroma from being black (round 4 measured both). There was almost no picture there for the noise to move, so "the noise moves the pixels and not the picture" was measuring the absence of a picture. Round 4 rebuilt the tone chain; round 5 re-ran the same instrument on the result.
>
> | on `kernel32`, at 2048² | round 3's chain | round 4's chain | round 5's chain |
> |---|---|---|---|
> | median sRGB codes the seeded field moves | 10 | **21** | 14 |
> | share of the disc moving ≥ 2 codes | not measured | **97.1%** | 92.4% |
> | condition C, honest → seeded | 31.91 → 33.48 (**worse**) | 35.28 → **23.38** | 27.52 → **18.56** |
> | condition C at half resolution, honest → seeded | not measured | 23.41 → **11.75** | 17.87 → **9.49** |
>
> Swept over amplitudes 1.4 / 2.8 / 4.5 / 7.0 the effect is the same shape at every setting, so it is a fact about the noise and not about round 3's choice of amplitude.
>
> **And the number is not the argument, which is the part this document has to say out loud.** Condition C measures local contrast, and §11.8.1 rule 6 is exactly about it: round 4 moved C fifteen points on `kernel32` by raising the *ground grain*, with the flat share of the brightest decile moving one point, and reported it as covering a defect rather than removing one. **Seeded noise is the same move with a bigger amplitude.** C cannot distinguish structure that was revealed from texture that was added, so halving C is evidence that the sheet has more fine-scale variation and no evidence at all that it is more of a photograph.
>
> **What the eye says, from the author of the prototype, offered as the reading of one person who has looked at all four panels at 1:1 and at 900 px.** The seeded field buys a modest, real improvement: at 1:1 a soft mottle replaces the smooth interiors of the bright regions and the fine corduroy of the dark ones; at viewing size the surface reads as cloud rather than as poured paint. It does **not** change the large-scale topology, which is the thing that makes these sheets read as marbled ink — the long laminar swirls are the same swirls. So it is more than round 3's "almost nothing" and much less than the halving of C implies.
>
> **Therefore the declaration below is a *proposal awaiting the user's decision* and is not adopted text.** If the seeded variant is adopted, this is what §7.2.1 corollary 1 requires this document to say, and the wording is settled here so that the decision is about the picture and not about the drafting:
>
> > **Proposed, not adopted.** The astrograph's finest structural band is **noise**. A `"churn"` layer of six-octave value noise, evaluated in material coordinates so that the plate's own flow carries it, with a different phase in each slab of the depth stack, multiplies each layer's emission. It is seeded from the fingerprint, so it is deterministic and specific to the binary — the same input always draws the same wisps and a different input draws different ones — and it is nonetheless **meaningless**: a viewer may not read the structure at that band as a fact about the file, in the way §7.15's flock is a simulation whose *shape* is the data and whose per-bird turbulence is not. It is multiplicative and clamped at zero, so it can shade a cloud and cannot invent one: where the bytes are dark the sheet stays dark. What it changes, measured, is a median of 14 sRGB code values per pixel over 92% of the disc, and what it buys is a surface that reads as cloud rather than as poured paint.
>
> Two things the decision should weigh, neither of which is in the declaration. **Against:** this plate's whole case (§7.16.2) is that it carries a *measured* field the orrery cannot draw, and a plate that argues for a second measured channel while texturing its finest band with noise is spending its own argument. **For:** §7.2.1's corollary already permits this with a declaration; **eleven of the twelve** other plates carry seeded layers by §6.1's own inventory, only interference having none — though most of those are the ground texture corollary 1 exempts by name, so the count that matters is smaller and is not a count this document can derive. The precedent that actually bears on it is one plate: **§7.15's wind, shear and swirl**, which are a seeded *field* shaping the picture's structure and which that section admits are "seeded rather than derived" in v1, carrying "the fingerprint and nothing else". And the alternative on the two thin subjects is a sheet that reads as marbled endpaper.
**Unvalidated:** **all of it**, and unlike the first draft this is now cheap to fix rather than expensive. The orrery renders in 3 s from a committed sidecar, so the prototype round is: take the shipped plate, replace its ink with light, and look. **PR 33 begins with that**, before the promotion and before any golden, and §7.16.6's condition is what the prototype is for — if the entropy channel does not read, the plate does not ship.

> **Shipped by PR 33c. The built plate is half the prototype's cost and a third of its footprint, the caps are none as this subsection said, the seed list was one name short, and §12.3's spike count is corrected here.**
>
> **Cost, measured on the plate rather than on the prototype.** One 2048² sheet from a sidecar, whole-process wall time and peak RSS, single-threaded, on the same thermally-limited two-core box the prototype rounds were measured on:
>
> | | `ls` | `kernel32` | `bat` | sparse |
> |---|---|---|---|---|
> | the prototype, round 4 | 33.75 s / 319 MiB | 36.10 s / 324 MiB | 35.15 s / 326 MiB | 32.42 s / 315 MiB |
> | **the plate** | **19.16 s / 185 MiB** | **19.00 s / 189 MiB** | **18.96 s / 190 MiB** | **18.82 s / 182 MiB** |
> | the plate at 512² | 1.18 s / 19 MiB | 1.20 s / 23 MiB | 1.19 s / 25 MiB | 1.16 s / 19 MiB |
>
> **Half the time and 58% of the memory, and neither is an optimisation** — both are what the *port* left out. The prototype evaluated a supersample tap loop, a disc clip and a rim fade per pixel per slab on paths its shipped configuration made constant, ran §7.8's fourteen sweeps of label propagation to *report* a clustering it never drew, and held the transport stack alive through the haze and the glare. The plate drops all of that: the rejected variants are in §7.16's amendments rather than in a `Look`, the clustering is not computed because nothing draws it, and `compose` takes the stack **by value and drops it** before the haze allocates — which is a §12.1 decision, since holding it puts the peak at 64 bytes per canvas pixel against an allowance of `256 MiB + 48 bytes × size²`, inside it at 2048² and about 1% outside at 4096². Neither of the two repairs §7.16.7 named is spent, and neither is needed.
>
> **The `Slow` class stays, and the measurement is the argument for keeping it rather than against.** 19 s is inside `Medium`'s 30 s ceiling, so the question this subsection deferred — "whether a *built* plate should instead be made cheap enough for `Medium`" — is answered without either repair: it already is, by a factor of 1.6. It is declared `Slow` anyway, on the same ground §12.1 gives for the class being a *budget*: `interference` is `Slow` at 19–23 s, so 19 s in `Slow` is where this set already puts a plate of this cost, and a plate whose dominant term is a per-pixel integral over eight slabs has a margin of six at `Slow` and of one and a half at `Medium`. Re-declaring it is a reviewer's call and not an implementer's.
>
> **The fast set fits, which is the scheduling question the PR plan attached to this measurement.** §11.3 budgets the fast leg at 512², thirteen plates × four fixtures = 52 renders, and this plate's 512² sheet is **1.16–1.20 s** against marbling's 7.4 s — so the thirteenth plate adds under five seconds to a leg the three `Slow` plates already dominate, and the budget constant moves from 48 to 52 because a plate arrived rather than because a budget was trimmed (§11.3 states 52 in the same sentence as its arithmetic). *A plate that cannot make its fast-set renders fit is a plate whose `cost()` is wrong; this one fits at a sixth of the slowest plate's cost.*
>
> **Caps: none, as this subsection says, and rule 3's other half is `the_densest_reachable_subject_leaves_every_limit_clear`.** It drives `MAX_FUNCTIONS` = 65,536 functions through the marks and asserts 65,536 stars drawn, nothing truncated and `exeviz:caps` empty; the one limit that binds at the schema's maximum is the vane ladder's legibility **ceiling**, which drops no mark and is §7.2.3 tier 1's own requirement. The plate is not a §12.3 cap-size witness and needs no second provenance row, because none of its limits reads `RenderOpts`.
>
> **§12.3's "256 spikes (fixed count)" is corrected to the gauge**, which this subsection's sparse-subject paragraph already implied and §12.3 never followed: 256 is 78% of a 327-star sky, which is a lattice of crosses rather than a few bright foreground stars, so the vaned population is `0.4%` of the stars with a floor of 6 and a ceiling of **64**. A diffraction spike is what a bright *foreground* star does to a telescope and there are a few of those in a frame.
>
> **Seeds: `"warp"`, `"grain"`, `"jitter"` and — the correction — `"dither"`.** The seed list above named three and the plate draws four, and the fourth has been in every prototype round since the first: a centred half-quantum dither on the *entropy* the nebulosity reads, indexed by tone bin, which is what keeps a quantised curve's plateau boundaries from putting a hard edge through the hue channel (§7.2.1 corollary 2 arriving through the data rather than through a decision). It cannot share the `"jitter"` layer, because §6.3's noise is a pure function of an index and the two families index different things — 262,144 bins against two draws per function — so one layer would make a bin's dither and a mark's sub-cell offset the same number wherever the spaces overlap. §11.8.1 rule 1's row 34 records the list, not the mechanism: what was wrong was the *inventory*, and an inventory of seeded layers is a claim §6.1 makes about the whole tree.
>
> **Two things the plate carries that the foundation should own, recorded as debt rather than routed around.** The **blur** is the plate's own three-pass box blur over `f64` prefix sums with the edge *extended*, where `tone::curve::box_blur` accumulates in `f32` through a running add-and-subtract and *shrinks* the window at the frame: the first difference is §10 mechanism 3's own argument (a value that depends on how far along the row the window has travelled), and the second is a composition choice for a full-bleed sheet whose frame edge falls in the middle of the gas. Two blurs in one tree is a place where two plates can disagree about a transcendental, and the repair belongs to `tone::curve` — it owns the numerics, and changing its accumulator moves every pixel of the plates that already call it. The **tone constants** are the second: two plates now declare one set of §7.8's numbers and nothing in the compiler keeps them in step, which §7.16.1's amendment binds with a measurement instead (`the_two_plates_agree_about_where_the_sky_is_bright`).

### 7.17 The thirteen at a glance

| plate | tier | furniture | cost @2048² | palette | bandwidth | authored composition |
|---|---|---|---|---|---|---|
| `tapestry` | Bytes | Band | Fast (3–8 s) | shared families | map: every byte | none |
| `specimen` | Code | Integral | Medium | authored (sepia) | map: functions, imports, sections | bilateral mirror, 11 limbs |
| `interference` | Code | None | Slow (19–23 s) | authored (7-anchor transfer curves), computed exposure | summary: 3 low-passed signals | centred form, one framing |
| `sediment` | Bytes | None | Slow (17–21 s) | computed (Michel-Lévy) | summary: ≤11 zones, no functions | slab crop, wall off-frame |
| `orrery` | Code | Integral | Medium (**2.8–3.1 s** measured, §7.16.7) | authored (ink on paper) | map: functions, thunks, communities | disc, limb, 10 labels |
| `loom` | Code | None | Fast (~11 s) | authored (6 dye lots) | summary: ~20 functions per pick | four-fold point draft, border |
| `cartography` | Bytes | Integral | Fast (~4 s) | authored (hypsometric) | map structure, summary bytes | DOMAIN, superellipse, tonal plan |
| `manuscript` | Bytes | Integral | Medium | authored (6 pigments) | map: 512 strings verbatim | strict grid, even border |
| `marbling` | Bytes | None | Slow (~85 s) | authored (4 dye boxes) | summary: thinnest of the thirteen | 19-gesture working order |
| `score` | Code | Integral | Medium | authored (ink on cream) | summary + literal durations | page format, closing chord |
| `girih` | Bytes | Integral | Medium | authored (4 schemes) | thin: ~8 scalars + offsets | centring on the largest polygon |
| `murmuration` | Code | None | Medium | authored (dusk sky) | map: functions and edges | skew rule, dusk palette |
| `astrograph` | Code | None | **Slow (18.8–19.2 s measured, §7.16.7)** | authored (rust→pale-cyan emission ramp) | map: the orrery's *in frame* (57–73% of its functions), plus a second field channel | black ground, full bleed |

A parenthesised time is measured at 2048² — on the **merged** plate where one exists (tapestry, sediment, interference, and see those sections for the hardware each was taken on), on the prototype otherwise; a bare class is a *budget* the plate must meet, confirmed by the benchmark PR and by nothing else until then — the five still-unmeasured plates of the twelve are all vector or particle work of a kind that finishes in seconds, but "of a kind that" is not a measurement and is not written as one — the orrery has now come off that list, at 2.8–3.1 s from a sidecar at 2048² (§7.16.7), which is `Fast` against its declared `Medium`. `astrograph` has come off that list too, in the other direction: its prototype measured **33–39 s** at 2048² against the ≈ 3.7 s §7.16.7 priced, so its row reads `Slow` and the estimate is §11.8.1 rule 1's row 24. It is the only plate in the table whose declared class was corrected *downward* by measurement. **PR 33c re-measured it on the merged plate at 18.8–19.2 s**, which is what the row now carries — half the prototype's, because a port drops the paths a prototype keeps for its sweeps (§7.16.7) — and it is *inside* `Medium`'s ceiling while staying declared `Slow`, for the reason §7.16.7's amendment gives: `interference` is `Slow` at 19–23 s, so this is where the set already puts a plate of this cost.

Six `Tier::Bytes` plates and seven `Tier::Code`; **seven** carry a caption (one shared band, six integral cartouches) and **six** are full-bleed; **four** are `Slow`, the astrograph having joined them by measurement and stayed there when the built plate measured 19 s (§7.16.7). The distribution is not designed — it is what thirteen processes turned out to need — but it is worth reading as a portfolio, and the thirteenth is the first entry that does not widen it: a user with an unsupported ISA still has **six** plates, exactly as before, while a user with an x86 binary now has two exposures of one sky (§7.16.6). A user in a hurry has **three** measured in single-digit seconds — tapestry, cartography and, since §7.16.7 measured it, the orrery — and a user who wants a plate that places one mark per function has **four** — specimen, orrery, murmuration and the astrograph, by this table's own bandwidth column. *(It read **five** both before and after the thirteenth plate arrived, which is how the review found it: a count that does not move when the population does. It was not right before either — by the same column the pre-astrograph population was three (specimen, orrery, murmuration), `loom` and `score` being summaries — so this is a number the document had never checked against the table beneath it. The review's finding 29; §11.8.1 rule 1's row 38, beside rows 36 and 37 — §12.1's and §11.4's counts, which failed in the same pass and have a different cause, which is why they are three rows. The population is named here so the next edit that adds a plate has something to check against. Every other count in this paragraph was re-checked against the table and all of them hold.)*

Twelve of the thirteen were prototyped and rendered before they were specified. The thirteenth was specified against the *shipped* plate it is paired with — measured on the orrery's projection, tone field and star statistic rather than on a prototype of its own — and its own subsection is written to make that visible, including the one measurement the case rests on and the condition under which the plate should be withdrawn (§7.16.6).

---

## 8. CLI

### 8.1 Subcommands

```
exeviz render <INPUT> [--plate ID|all] [--out PATH] [--size N] [--no-furniture]
              [--treatment NAME] [--orchestration NAME]
              [--no-prologue-scan] [--raw-salvage] [--emit-features PATH]
exeviz render --features SIDECAR.json [--plate …] [--out PATH] [--size N]
              [--no-furniture] [--treatment …] [--orchestration …]
exeviz features <INPUT> [--out PATH] [--pretty] [--no-prologue-scan] [--raw-salvage]
exeviz fingerprint <INPUT> [--json] [--raw-salvage]
exeviz diff <A> <B> [--json]
exeviz plates
exeviz score <INPUT>|--features SIDECAR.json --out-dir DIR
              [--treatment literal|modal|ambient|rhythmic|all]
              [--orchestration NAME|all|auto] [--size N]
              [--no-png] [--no-midi] [--wav] [--emit-score]
              [--synth auto|sampled|builtin|fluidsynth]
              [--soundfont PATH] [--soundfont-sha256 HEX]
              [--instrument STAVE=PRESET]… [--stave-name STAVE=NAME]…
              [--stems] [--bpm N] [--bars N] [--loop] [--no-prologue-scan]
exeviz verify <PNG> <MIDI>
exeviz instruments [--soundfont PATH] [--features SIDECAR.json]
              [--treatment NAME] [--filter TEXT]
```

### 8.2 Flag semantics

- `--plate` (default: the registry head, `tapestry` — §7.1): `all` renders every registered plate whose `requires()` the input satisfies, naming the skipped ones on stderr; with `--out DIR`, filenames are `<input-stem>.<plate>.png`; with `--out FILE` and `all`, usage error. An unknown id is a usage error listing the registered ids. A `Tier::Code` plate against an empty code tier is an input error (exit 3) naming the byte-tier alternatives; with `--raw-salvage` it is a usage error (exit 2), because salvage is a choice the user just made.
- `--out` (default: `<input-stem>.<plate>.png` in CWD). Parent must exist; failure to write is exit 5.
- `--size` (default **2048**, clamp [512, 8192]): canvas edge in pixels. Clamped rather than refused, so a script cannot fail on a number.
- `--no-furniture`: suppresses the shared band on `FurnitureMode::Band` plates and the integral cartouche on `Integral` plates; a documented no-op on `None` plates, which `exeviz plates` marks (§7.4.5).
- `--treatment`, `--orchestration` on `render`: consumed by the score plate only, and ignored with a stderr note by every other plate. They are *musical* choices, not playback settings, so they change the page (§13.3, §13.4).
- `--raw-salvage`: treat the input as a bag of bytes, unconditionally — container identification is skipped even for valid ELF/PE (§4.10). Tier 1 features + strings only; ByteOnly identity; `Warning::RawSalvage`. Rendering is restricted to the six `Tier::Bytes` plates; `--plate all` renders exactly those six. Valid with `render`, `features`, and `fingerprint`; mutually exclusive with `--features` (it is an analysis flag) and redundant-but-harmless with `--no-prologue-scan` (no discovery runs at all).
- `--features SIDECAR.json`: render (or score) from a sidecar, **no binary read** (invariant B1 exercised in production, not just tests). Mutually exclusive with a positional `INPUT` — supplying both is a usage error (exit 2). Also mutually exclusive with `--emit-features`, `--no-prologue-scan`, and `--raw-salvage` (all govern analysis, and no analysis runs). Sidecar `format_version` mismatch is an input error (exit 3), and so is a sidecar that parses but **fails `Features::verify()`** — this is the one path that produces a picture from a document no analysis produced, so it is the one path that has to check the document itself (§3.9, §9.6).
- `--emit-features PATH`: also write the canonical sidecar produced during analysis.
- `--no-prologue-scan`: disables discovery phase 2 only; per §4.4.2 it can change the picture but **never** the fingerprint.
- `features --pretty`: human-readable JSON, explicitly non-canonical (§3.10).
- `fingerprint`: prints `kind`, fingerprint hex, `normalization_version`, and the 8 sketch lanes (hex); `--json` for machine form.
- `diff <A> <B>`: `A` and `B` are each a binary **or** a `Features` sidecar (a file that parses as `Features` JSON is a sidecar; anything else is analyzed as a binary; mixed forms allowed). Analysis, when needed, is canonical phase 1 only — diff output is flag-independent, like identity itself (§5.6). The two identities must carry equal `normalization_version`; a mismatch is an input error (exit 3), since norm_hashes from different normalizations are incomparable. Output (human text, or a stable JSON object with `--json`): both fingerprints + kinds and whether they are equal; sketch-lane agreement (`n`/8); norm_hash multiset comparison — shared/only-in-A/only-in-B counts and the shared fraction of each side; import delta (added/removed `lib!symbol`, sorted). **Exit 0 whether or not the inputs differ** — unlike `diff(1)`, differences are data, not errors.
- `plates`: one line per registered plate: `id \t version \t tier \t furniture \t cost \t description`. The extra columns exist so that "`--no-furniture` does nothing here" and "this one takes a minute and a half" are discoverable without reading this document.
- `score`: writes `<stem>-<treatment>.{png,mid,wav,score.json}` into `--out-dir`. Full semantics in §13; the flags that are *musical* (treatment, orchestration, instruments, stave names, bpm, bars, loop) enter the `Score` and therefore change the digest, and the flags that are not (`--size`, `--synth`, output selection) do not.
- `verify <PNG> <MIDI>`: compares the six score stamps both artifacts carry (§13.8). Exit 0 when they all agree, **exit 6** naming the ones that do not.
- `instruments`: enumerates the presets available to `--instrument` — from the soundfont when one is given (GeneralUser GS has 287, not 128, and its program 0 is called *Grand Piano*), from the General MIDI 128 otherwise — and, with `--features`, the staves of that binary's score, because how many there are depends on its call graph.

### 8.3 Exit codes

| Code | Meaning |
|---|---|
| 0 | success (warnings allowed; warnings go to stderr, never stdout) |
| 2 | usage error (bad flags, unknown plate, `INPUT` + `--features` together, a code-tier plate with `--raw-salvage`) |
| 3 | input error (unreadable file, empty file, not ELF/PE, incompatible sidecar, soundfont hash mismatch, a code-tier plate against an empty code tier) |
| 4 | internal analysis failure (invariant panic — always a bug; message requests a report) |
| 5 | output error (cannot write PNG/JSON/MIDI/WAV, canvas allocation failure) |
| 6 | **verification failure** — `exeviz verify` found two artifacts that are not the same piece of music |

Row 6 is deliberately not an "error" in the sense of rows 2–5: nothing is wrong with the invocation, the inputs or the tool. It is a *finding*, and it has its own code so that a script can tell "these two files disagree" from "I could not read one of them" (exit 3). Nothing else in the tool returns 6.

We call `clap`'s `try_parse` and **remap** its errors to this table ourselves rather than letting `Error::exit` choose (clap's own conventions have shifted across major versions). An integration test pins the exit code of canned invocations for every process-reachable row of the table (§11.10), so a clap upgrade cannot silently reshuffle codes.

---

## 9. Error Handling

Policy per failure class. The unifying rule, in the form twelve plates left it: **once the container format is identified, exeviz either produces an image or declines a named plate for a stated reason (§9.2); it never aborts mid-render and never fails silently.** Problems inside a plate that can draw degrade specific layers and leave structured `Warning`s (§3.7).

### 9.1 Malformed containers

Clamp, warn, continue (§4.1). Absent/hostile tables produce empty collections plus warnings. Only "cannot identify as ELF or PE" (and unreadable/empty files) exits 3 by default — exeviz is a portrait tool for *programs*, and silently rendering arbitrary files would blur that stance (Resolved Question 5). Users who want the bag-of-bytes portrait anyway opt in explicitly with `--raw-salvage` (§4.10, §8.2), which renders any readable non-empty file through the six byte-tier plates with ByteOnly identity.

### 9.2 Unsupported ISAs (Tier 2)

`Warning::UnsupportedIsaTier2`; `code` tier present-but-empty; identity = ByteOnly (§5.6). **The six `Tier::Bytes` plates render and exit 0** — first-class degradation (G4), each falling back to the degraded form its own subsection specifies: sediment is the one plate that genuinely never reads the code tier (§7.7); manuscript takes its initials from the string table (§7.11); cartography draws a country with contours, coast and provinces but no towns or roads (§7.10); the tapestry loses its function seams (§7.3.8); **marbling re-parameterises its nineteen gestures from the section table and class-run statistics** (§7.12); and **girih substitutes a byte-tier statistic for each of its six code-tier parameters** (§7.14). An earlier revision of this paragraph asserted that marbling never reads the code tier, which its own parameter table contradicts — all nineteen gestures come from a 64-node walk of the call graph — and that error is what prompted both plates to be given explicit degraded forms rather than an assumption. **The seven `Tier::Code` plates exit 3** with a message naming the plate, the reason and the byte-tier alternatives (§7.1).

This is a deliberate amendment to the two-plate design, where both plates could draw Tier 1 and "always exit 0" cost nothing. With thirteen, an empty flock, an organism with no body and a page of rests are not degraded pictures; they are empty frames with captions, and shipping one under a promise of graceful degradation would make the promise the misleading part. The exit code is 3 rather than 0-with-a-warning because the user asked for a specific plate and did not get it.

### 9.3 Packed inputs

`SuspectedPacker` warning (§4.9); everything proceeds. Thin canonical discovery triggers ByteOnly identity by the §5.6 thresholds. The render is an honest portrait of a packed file: a uniform high-entropy field on the tapestry, a high pale plateau with no towns on it in cartography, and — the one place packing makes a plate *more* interesting — cartography's "unsurveyed" mechanism, which cuts contours across executable bytes no function claims and almost never fires on ordinary binaries.

### 9.4 Decode errors

Per-block: end the block, count it. Aggregate `DecodeErrors` warning with total. Anti-disassembly tricks cost coverage (visible as `CodeUnclaimed` texture), never correctness.

### 9.5 Budget exhaustion

`BudgetExhausted` + `decode_budget_hit`; deterministic partial results stand (§4.4.2, §4.5.2). Caps with total-order selection rules cover call edges, ranges, sections, strings on the analysis side (§10.10) and every per-plate render cap in §12.3, each of which names itself in the PNG's `exeviz:caps` key rather than in a `Warning` (render code cannot emit warnings; B1).

### 9.6 Internal invariant violations

`finalize()` verification failures and render-stage impossibilities panic with a bug-report message → exit 4. These are the only panics permitted by policy; fuzzing exists to hunt them down.

**The same check on the other side of the B1 boundary is exit 3, not exit 4**, and the difference is who produced the document. `Features::verify()` at the end of `finalize()` is exeviz checking its own analysis: a failure there is a bug and gets row 4. The identical call in `render --features`'s sidecar read is exeviz checking *a user's file* — §8.3 row 3 already names it, "incompatible sidecar" — so it gets row 3 with a message naming the invariant and the record that broke it. Until PR 18b that call was missing altogether: two hand-edited sidecars, one with a duplicated call edge and one with a `call_edges[].to` past the end of `code.functions`, rendered through murmuration, specimen and orrery and **all six invocations exited 0**. Nothing panicked, which is why nothing caught it — every plate either bounds-checks the graph itself or iterates in a way that skips the bad record, so six wrong pictures were written and the shell reported success. `render_cli.rs`'s `a_hand_edited_sidecar_that_breaks_an_invariant_is_refused_by_every_plate` is the standing check, with the controls that make it one: the edited documents still parse, the unedited one still renders on all three plates, and the message names the invariant.

---

## 10. Determinism

The promise: **bit-identical output per (tool version, target triple, committed lockfile)** for PNGs, sidecars, MIDI files, `Score` JSON and WAVs (the last per soundfont, §13.6); across platforms, sidecars, MIDI and `Score` JSON are byte-identical and PNGs are visually identical. Twelve mechanisms, each mapped to the discipline it enforces:

1. **Single identity root, KDF-derived layer seeds.** All randomness derives from the fingerprint via `blake3::derive_key` per (plate, layer) with version-free contexts (§6.1) — adding plates/layers never reshuffles existing ones.
2. **ChaCha8Rng only.** No `thread_rng`, no clock/PID/env/locale entropy anywhere (§6.2); lint-enforced.
3. **No `HashMap` in ordering-sensitive paths.** `BTreeMap` or `Vec` + documented total-order sorts; `finalize()` (§3.9) is the single normative ordering point; schema forbids maps outright.
4. **Fixed iteration counts.** No converge-until-epsilon loops; dominator iteration and all descent loops carry fixed caps with deterministic partial results (§4.4.2, §4.5.2).
5. **Deterministic parallelism.** rayon work is partitioned by index and merged in index order; chunk boundaries are fixed by rule, not by scheduler (§4.2). Serial-equality test-enforced.
6. **Float-free, quantized `Features`** (invariant B2, §2.2): the sidecar is byte-stable cross-platform; libm variance cannot exist where there are no floats.
7. **Renderers consume only `Features`** (invariant B1, §2.2): the render is a pure function of (sidecar bytes, options, versions), proven by the render-from-sidecar equality test (§11.5).
8. **Versioning.** Six version constants (§2.5) stamped into the sidecar, the PNG `tEXt` chunks and the MIDI text meta events; goldens change only alongside the owning version bump, CI-enforced (§11.9). `Cargo.lock` is committed and CI runs `--locked`; the bit-identity promise applies to lockfile-pinned builds.
9. **Three pinned golden triples.** Golden-image hashes are asserted in CI on `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, and `x86_64-unknown-linux-musl` (Resolved Question 7), each carrying the explicit bit-identity promise. There is **one shared golden set**, not three: with all transcendentals in pure-Rust `libm` and everything else IEEE-exact basic ops (mechanism 11), renders are expected bit-identical across these triples, and CI asserting the same hashes on all three runners *proves* it continuously. Divergence policy: a golden mismatch on one runner only is treated as a **determinism bug to root-cause first** (a missed transcendental, a platform-dependent dependency path), never routinely accommodated; only an irreducible divergence — none is currently known or expected — would split that triple into a per-triple golden overlay directory, and that step requires a design-level review plus an update to §1.5's promise wording. Other triples: sidecars byte-identical, images visually identical (non-goal §1.5 scopes this explicitly).
10. **Deterministic downsampling and caps.** Every unbounded dimension has a cap with a documented total-order selection rule — analysis-side: trigram stride, call-edge cap, string sample, section/import/export/segment/thunk/warning caps, range coalescing (§3.3, §4.4.5, §4.5.3); render-side: one row per plate in §12.3, each with its selection order, each reported in `exeviz:caps`. A cap without a total order is a cap that reshuffles under a scheduler, so the order is part of the cap.
11. **Pure-Rust `libm` on every transcendental path.** Same-triple builds are *not* safe from libc: glibc's transcendental results have changed between releases (e.g., 2.17 → 2.34), so `x.powf(y)`/`x.ln()`/`sin`/`cos` via std can differ under the same target triple. Concretely: `exeviz-render` — the only crate with transcendentals — routes every one through the `libm` crate, and that means its dependencies' transcendentals too, not just its own call sites. `palette` is built as `default-features = false, features = ["libm"]` (the exact form matters; palette's libm paths compile only with `std` off). `tiny-skia` is built as `default-features = false, features = ["no-std-float", "simd"]`: its `std` feature does nothing but choose the float backend, and that backend carries `sin`/`cos`/`acos`/`powf` on the rotation and cubic-stroking paths, so `std` would place the host libc inside every rotated label and every bundled chord — glibc on the `-gnu` runners, musl on the `-musl` one, against a shared golden set. A CI probe asserts each resolved feature set (§2.3). tiny-skia's `simd` feature is normative too, and is the one place where pure-Rust code is still architecture-dependent: its approximate `recip_fast` differs between SSE, NEON and the scalar fallback, which puts the `color_dodge` and `color_burn` blend modes — and only those — off-limits to plates (§2.3, §7.4.4; a source scan enforces it). exeviz's own math calls `libm::` directly. `exeviz-core` has no float math at all by construction (B2), and `exeviz-cli` has none. The clippy `disallowed_methods` wall bans the std float transcendental methods (`powf`, `ln`, `log2`, `exp`, `sin`, `cos`, `tan`, …) in both `exeviz-render` and `exeviz-core` as belt-and-braces — noting that clippy sees only our code, which is why the palette and tiny-skia feature-set probes exist for dependency-internal calls. IEEE-exact basic operations (+, −, ×, ÷, `sqrt`) remain allowed — they are bit-specified by IEEE 754 (this is also why tiny-skia's f64 `demultiply` needs no mitigation, §7.4.4). The audio path is inside this mechanism, not beside it: the vendored `rustysynth` has twelve host-libc call sites redirected to `libm` (§2.4.5, §13.6), and everything else in it is `+ − × ÷`, `sqrt`, table lookups and a 64-bit fixed-point phase accumulator. Several plates additionally replace a transcendental with a committed table on an inner loop — interference's 16,384-entry cos/sin table indexed by integer wrap, loom's 65,536-entry sRGB encode table, murmuration's 512-entry sky LUT, sediment's 3,072-entry Michel-Lévy table, the built-in synth's 4,096-entry sine table. A table is exactly as deterministic as `libm` and several orders of magnitude faster at 12.6 G iterations; each is generated by a committed generator and regeneration-checked in a test, exactly as `LOG2Q` is (§4.3).
12. **One musical model, two projections.** The page, the MIDI file and the audio are projections of a single `Score` value (§13.2); neither projection re-derives anything musical, so they cannot drift even when generated days apart in separate processes. What the mechanism buys beyond same-version identity is *detectability across* versions: both artifacts carry the score digest, `SCORE_VERSION`, treatment, orchestration, fingerprint and tool version, and `exeviz verify` compares them (exit 6). Determinism that cannot be checked after the fact is a claim; this one is a command.

---

## 11. Testing

### 11.1 Fixture corpus

Committed under `fixtures/`, written by a checked-in generator (`fixtures/generator`, a workspace member with **no** dependencies — no assembler, no linker, no mingw, no host toolchain) so the corpus is reproducible on every CI triple and license-clean. What is actually there today, by the names the harness must use:

| group | files | note |
|---|---|---|
| `elf/` | `elf64-x86_64-dyn.elf`, `elf64-x86_64-so.elf`, `elf64-x86_64-static-stripped.elf`, `elf64-x86_64-pie-unstripped.elf`, `elf32-i386-dyn.elf`, `elf64-aarch64-dyn.elf`, `elf64be-ppc64-exec.elf`, and the three `elf64-x86_64-codegen{,-rebased,-relinked}.elf` | the `codegen` trio carry real `objdump`-verified x86-64 and are what makes the code tier move at all |
| `pe/` | `pe64-x86_64.exe`, `pe32-i386.dll`, `pe64-x86_64-packed.exe` | |
| `malformed/` | twelve files: truncated headers and section tables, ranges past EOF, overlapping sections, zero `vsize`, absurd section counts, truncated imports, bad `shstrndx`, huge sizes, an empty file, a non-container | grows from fuzzing finds |

Two gaps this document previously papered over, both of which the new testing policy depends on:

- **There is no Rust fixture.** An earlier version of this section promised "a mid-size Rust binary"; the generator does not produce one and cannot without a toolchain, and no such file is committed. The Rust subjects in the gallery are dogfooding material (`/usr/bin/bat`, exeviz's own binary), not fixtures. The promise is withdrawn: dogfooding covers what it was for, and §11.3's fast set names committed files only.
- **The sparse fixture must be added, and its defining property is numeric.** §7.2.3 exists because four prototypes independently found `/usr/bin/ls` their weakest subject — 195 KB, 327 canonical functions, 116 imports — and the corpus's largest code-bearing fixture has **34 functions across the whole corpus**, one to two orders of magnitude sparser. A gate calibrated on `ls` and run on a hello-world is measuring a degenerate regime the prototypes never rendered (five birds, five segments, five stars). `elf64-x86_64-sparse.elf` is therefore a new generator output with a stated envelope: **≥ 200 and ≤ 400 canonical functions, ≥ 50 imports, ≤ 300 KB**, produced by emitting ~250 small `codegen`-style function bodies (a mix of the existing prologue shapes, with a counted loop and a branch in most of them), a call graph wiring them into a handful of components, and a synthetic `.dynsym`/PLT of ~60 imported symbols across three libraries. It lands with PR 11, because the flatness gate's frozen values and §11.3's fast set both reference it. A test asserts the envelope so the fixture cannot drift out of the regime it exists to represent.

### 11.2 Golden features

For each fixture: byte-comparison of the canonical compact sidecar against a committed golden, with `tool_version` **normalized** (replaced by a fixed token before comparison) and `analysis_version` asserted to equal `ANALYSIS_VERSION` — so releases don't churn feature goldens, and analysis changes can't hide without a version bump.

### 11.3 Golden images, at thirteen plates

**A golden is two artifacts, not one**, and separating them is what keeps the coupling rule of §11.9
from deadlocking (Issue: a `tEXt` key that records `FEATURES_FORMAT_VERSION` changes every encoded
PNG, including for changes that move no pixel):

- a **pixel golden** — BLAKE3 of the *decoded* RGBA8 buffer, which answers "did the picture change";
- a **provenance golden** — the ordered list of `tEXt` keys and values with `tool_version` normalised,
  which answers "did the stamping change".

They fail separately and for different reasons, which is worth more than one combined hash: a
foundation change moves pixels, a schema bump moves provenance, and a reviewer should not have to
open a PNG to tell which happened. Encoder determinism — the property the old encoded-file hash also
carried — is covered by §11.4's harness, which byte-compares whole encoded files across processes,
locales and thread counts; that is a stronger check than a committed hash because it runs on every
fixture on every triple.

Pixel goldens are asserted as **one shared set on all three pinned triples**
(`x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`; divergence
policy in §10.9).

Thirteen plates make the v1 policy — every fixture at 512² plus one 2048², per plate — cost more than
it is worth, so the set is split by *what a golden is for*, keyed off `Plate::cost()`:

- **Fast set, every PR, every triple.** Every plate × **four fixtures** at **512²**:
  `elf64-x86_64-dyn.elf`, `pe64-x86_64.exe`, `elf64-x86_64-codegen.elf` and the sparse fixture
  `elf64-x86_64-sparse.elf` (§11.1) — the last being both the flatness gate's primary input (§11.11)
  and the only fixture in the regime §7.2.3 is about. **52 pixel goldens per triple.** `Fast` and
  `Medium` plates finish in seconds at 512²; the three `Slow` ones are what set this set's cost and
  are why it is 512² rather than 2048² (measured: marbling 7.4 s at 512²). **The fourth `Slow`
  plate was measured against this budget on the branch that added it** — the astrograph renders a
  512² sheet in 1.16–1.20 s, a sixth of marbling's, so the thirteenth plate adds under five seconds
  to the leg (§7.16.7). *A plate that cannot make its fast-set renders fit is a plate whose
  `cost()` is wrong*, and what says so is `the_tables_cover_every_plate_and_set`, which computes
  `13 × 4` against the budget constant rather than counting the registry.
- **Full set, nightly and on every release tag.** Every plate × the **ten x86 fixtures every plate can
  render** at 512² — the four fast-set fixtures plus `elf64-x86_64-so.elf`,
  `elf64-x86_64-so-noentry.elf`, `elf64-x86_64-static-stripped.elf`,
  `elf64-x86_64-pie-unstripped.elf`, `elf32-i386-dyn.elf`, `pe32-i386.dll` — which is 130, **plus** every plate × one fixture at
  2048² (13), because encoder behaviour, label layout, rastral solving and cap interactions all differ
  with scale and the default size must be covered by exactly what users run: **143 pixel goldens**, 11
  per plate. Provenance goldens are one per plate per size, so 26.
  **Both figures are this policy's arithmetic and both are smaller than the table the harness
  actually writes, which is where PR 33b's wrong obligation came from** (§11.8.1 rule 1's rows 31
  and 33; the dating cure was applied to §11.9, which *quotes* the policy, and not here, which
  *states* it — review's own finding). Two rules the harness has and this paragraph did not
  mention: a plate emits **an extra provenance row per distinct `exeviz:caps` value**, which is why
  `cartography`, `manuscript`, `score` and `orrery` carry three or four rather than two; and a
  plate declared a **cap-size witness** has its witness fixture rendered at both sizes, which no
  plate but `orrery` is today — the astrograph is not one, because none of its limits reads
  `RenderOpts` (§7.16.7). At twelve plates that made the committed tables 152 pixel rows against
  this policy's 132 and 29 provenance against 24; **at thirteen they hold 163 and 31 against 143 and
  26**, the thirteenth plate having added exactly the policy's 11 and 2, so both gaps are unchanged
  (PR 33c). **A plate reading its own obligation off
  this list should count `pixels.txt` and `provenance.txt` instead**; the figures here price the
  *rule* and are not a census.
  The non-x86 fixtures (`elf64-aarch64-dyn.elf`, `elf64be-ppc64-exec.elf`) and the malformed set are
  **the tapestry's own sweep**, not the thirteen-plate set, for a reason that falls out of §7.1 rather
  than out of convenience: they carry no decodable code, so the seven `Tier::Code` plates decline them
  with exit 3 and there is no golden to cut — and at thirteen plates that is seven declining rather than six. That sweep is cheap and the tapestry is the plate most
  likely to expose a schema change.
- **Score artifacts** are golden-tested as data before they are golden-tested as pixels (§11.12),
  which is both cheaper and more informative: a `Score` JSON diff says *which note moved*.

**A full-set regeneration is ~10 minutes of wall clock** at 2048²-dominated cost (measured: marbling
62 s, interference 28 s, everything else well under; the 130 renders at 512² are a few minutes
together). That is short enough that the answer to "who runs the full set for a PR that bumps
`FOUNDATION_VERSION`" is: **that PR does, on demand.** The CI workflow runs the full set
automatically on exactly the changes that need it — `scripts/golden-version-rule.sh needs-full-set`
answers "did `ANALYSIS_VERSION`, `NORMALIZATION_VERSION` or `FOUNDATION_VERSION` move against the
merge base", and the leg is gated on that answer, so the condition lives beside the coupling rule it
serves rather than being restated in the workflow. The nightly leg runs it unconditionally and
catches anything that went stale between bumps. A golden failure in the nightly set blocks the
release, not the next PR.

**What a 512² golden cannot adjudicate, stated so no plate relies on it.** A pixel golden answers
"did the picture change", and that is *not* the same question as "is the picture right" — which
matters most where a feature is small. PR 14 supplied the worked example. Its corner medallion was
drawn as a pinwheel of eight severed bars instead of a woven octagram, at all four corners of every
panel, for the whole of the plate's first commit: **every pixel golden, every provenance golden and
every flatness row was green**, because all of them had been cut from the defective render. When the
repair landed the set noticed — 11 pixel rows and 4 flatness rows moved — but "moved" is all it said,
and at 512² the whole medallion is about thirty pixels across, so the diff a reviewer sees cannot
distinguish a repair from a re-tune. The gate said even less: across its four rows `M` moved by
0.045, 0.227, 0.227 and 1.635 — a range whose bottom is a thousandth of the value it is measuring, on
rows whose block edge at 512² is four pixels, and all of it inside the noise of the other repairs in
the same commit.

Two mechanisms adjudicate what the set cannot, and a plate whose fine detail carries meaning owes
itself both: a **2048² render a human looks at** (§7.2.5's per-plate print proof, before the goldens
are cut) and a **property test on the geometry rather than on the picture** — for girih, a
connected-component count of the knot's ink, which is at most eight when the interlace is correct (one
arc per under-crossing per square) and reached 49 on the grid the shipped test sweeps when it was not.
The second is what makes the defect *reproducible*; the golden set only makes it *visible in
hindsight*.

**And the print proof is an artifact no golden binds**, which is worth one sentence because PR 20 met
it: `gallery/` is gitignored, so the 2048² renders a reviewer looks at are the one output of this
project that nothing in CI can reproduce or compare. PR 20's first set came from a build script whose
`cargo build` had failed with its status swallowed by a pipe, so three sheets were proofed from a
binary two commits stale — caught only because their digests were compared against fresh renders. The
discipline that catches it is cheap and is now the standing practice: **hash the proof, re-render it
from the committed tree, and quote both digests in the PR notes.** A proof whose digest does not
reproduce is a proof of something that is not being merged.

**All three tables are generated whole, and all three are now compared against their generators.** A golden table is a header plus rows, and until PR 18b only the rows were ever checked — so `flatness.txt`'s header, which is where a re-freezer meets the rules, could drift from the function that writes it and did (inside one PR, silently, until review). `the_committed_table_headers_are_what_their_generators_write` compares the header of each of the three line by line, and `flatness.txt` gains a regeneration stamp of its own whose digest covers **its header and every row** — the same mechanism as the pixel table's below, for the same reason plus one more: §11.11.5's ink pair fails outside ±1%, and a frozen value nudged by hand by half a percent passes every gate and is caught only by the digest.

The pixel table records what it was regenerated under, in a stamp the regeneration writes:
`# regenerated at analysis_version N normalization_version M rows R digest D`, where the digest is
BLAKE3 over those constants and every row of the table. An earlier draft of this sentence asked for
"the commit it regenerated from", which proves less than it appears to: regeneration runs on a dirty
tree, before the commit it would name exists. The digest is the checkable form of the same intent —
`the_pixel_table_stamp_is_evidence_of_regeneration` recomputes it on every PR, so a stamp advanced by
hand and a row edited by hand are both loud, and §11.9's rule 4b reads it.

**The table is cut from a render nobody ships, and the difference is not always nothing.** Pixel and
provenance goldens are rendered with `tool_version` normalised to `0.0.0-golden`, exactly as §11.2
normalises it for feature goldens and for the same reason — otherwise every row moves on every
release. For a plate that *draws* its provenance the normalisation changes the picture: girih's
inscription band sets `… · girih v1 · exeviz 0.1.0`, so the golden's line is a different string of a
different width, set at a different cap height, with its glyphs at different sub-pixel phases. PR 14b
measured the gap. Closing the stroke font's contours moved 1 pixel of the 4,194,304 in a real 2048²
`elf64-x86_64-pie-unstripped` render, and **zero** in the 2048² golden row for the same plate and
fixture, whose hash came back identical. A row that does not move is therefore evidence about the
normalised render and only weak evidence about the shipped one; where that distinction matters, the
adjudicating mechanism is the one below, not the table.

#### 11.3.1 The closed-contour rule, and the three detectors that cannot see it

**The rule, for the ten plates still to come: a shape that closes is stroked closed.** One contour,
through `canvas::ring_path`, whose `debug_assert!` refuses an open run; `canvas::polyline_path`
carries the mirror assertion and refuses a ring, so a plate that reaches for the wrong one hears
about it in a test build rather than in a print. The failure it prevents is small and permanent:
tiny-skia caps both ends where a path meets its own start, so instead of one join there are two caps,
and the seam is a half-covered pixel — or, below the one-device-pixel width where tiny-skia switches
to an alpha-modulated hairline and draws caps as ink, a visible blot.

This class has now been found twice, in two modules — PR 14 in girih's border octagram (four sites),
PR 14b in the stroke font (83 full-turn contours, every bowl, dot and diaeresis in the repertoire) —
and the honest summary of the second is that **none of this section's machinery caught either one**:

| detector | what it saw when the stroke font's 83 contours were closed |
|---|---|
| 512² pixel golden | **that something moved, and nothing more**: 10 of girih's 11 rows re-cut. The size of the thing they are reporting, measured on the equivalent shipped render, is 235 pixels of 262,144 — 0.09% of the frame, all of it inside one 6-pixel-tall band |
| 2048² pixel golden | **nothing**: the row's hash came back identical (the shipped render at that size moves 1 pixel of 4,194,304) |
| flatness gate (§11.11) | **nothing**: regeneration left `flatness.txt` byte-identical |

A 2048² pixel golden is close to blind to a sub-pixel stroke seam, which is worth stating plainly
because it is the row a reader assumes is the strict one: at 2048² the inscription's stroke is 2 px
wide, the seam is a fraction of one edge pixel, and anti-aliasing rounds it away. The 512² row is the
sensitive one *here* only because the stroke there is half a pixel wide and every pixel of the label
is partial coverage — that is luck, not a property of the size.

So the guard is neither: it is a **direct measurement of the mechanism** (§11.8.1 rule 1), which for
the font is "every full-turn arc comes back as a ring at every cap height in the shipping range, and
closing it changes exactly the pixels at that contour and no others, measured against the pre-fix
renderer kept in the suite as a control". That test fails when the fix is reverted; the goldens
mostly do not.

**A limitation of the rule, stated because it is load-bearing.** "Closed" is a property of a
*contour*, and both assertions are per contour. A shape that closes across several strokes is
invisible to them: in the stroke font `D` and `Ð` are closed circuits of four and five strokes, and
they are drawn as separate open strokes on purpose. Junctions are how this font joins everything — 45
of its 191 glyphs have one, 74 junction points in all, each of them two round caps overlapping — and
the ink above the shared top-left corner of `D`, `B`, `P` and `R` is identical (3 pixels, reaching
1.00 px above the corner at cap 5.495 px). Welding every junction in the repertoire would move 239
pixels across 44 glyphs; welding only the two that close would change those two and leave 43 capped.
A plate that wants welded skeletons is asking for a font-wide change to junctions, not for two glyph
fixes.

### 11.4 Cross-process determinism harness

Each fixture rendered **at 512²** twice in separate processes, plus once with different CWD, locale (`LC_ALL=C` vs `en_US.UTF-8` vs `tr_TR.UTF-8`), `TZ`, and `RAYON_NUM_THREADS` ∈ {1, 8}; all outputs byte-compared as **whole encoded files**, which is where encoder determinism is checked (§11.3). The size is 512² and stated, because the matrix is six runs × every fixture × **thirteen** plates × three triples: at 2048², with **four** `Slow` plates in it, that is hours of CI for a property that does not depend on canvas size. The 2048² path is covered once per plate by the full golden set. Runs on the full three-triple CI matrix (§10.9). Catches ambient-authority leaks that unit tests can't.

**What this harness does *not* reach, named because PR 20 found it inert:** the thread knob it varies is `RAYON_NUM_THREADS`, and a plate that partitions its own work by a private constant does not read it — marbling splits its two passes across `BANDS = 8` row bands with `std::thread::scope`, so all six runs of the matrix use the same partition, and so does every golden, since CI renders at whatever the plate ships. A partition-dependent pixel would therefore pass this leg *and* the golden set. The plate owes the test instead, and §11.8.1 rule 7 is that obligation; the alternative — having the plate read the environment so this harness could vary it — is banned outright (§6.2, §10 mechanism 2) and would be the wrong repair anyway, since ambient authority on a render path is a larger defect than the one it would test for.

**The code under test is built optimised, and the sweep is split fast/full** — amended at PR 16, on the measurement below, and stated here because the next nine plates depend on it holding.

The property this section states is a property of the **shipped** binary: that two processes, two locales and two thread counts produce the same bytes. A debug build of the renderer was never the artifact the promise is about; it was only cargo's default. The root manifest therefore sets `opt-level = 3` for `exeviz-core`, `exeviz-render` and their dependencies in the `dev` and `test` profiles. `debug-assertions` stay **on** — they are not a speed knob and the tree relies on them (§11.3.1's mirror assertions) — so what changes is arithmetic throughput and nothing else.

The measurement that forced it, one 512² render per plate: tapestry 0.93 s, orrery 1.15 s, girih 1.22 s, **cartography 11.76 s** in a debug build against 2.1 s in a release one, a **5.6× debug factor**. This section's sweep is every fixture × every plate × twice — 2 × 22 × 13 = 572 renders at thirteen plates — and with marbling's 7.4 s per 512² release render still to come, the unoptimised form is one to two hours per run. It is the plates whose cost is dominated by a *field* rather than by rasterising (cartography's 768² height field, marbling's advected dye) that make the debug factor bite, and there are more of them coming, so this is not a cartography-specific fix.

Optimisation alone is not enough at thirteen plates, so the sweep is split the way §11.3's goldens already are:

- **Fast leg, every PR, every triple.** §11.3's four fast fixtures × every registered plate × two processes. The same material the pixel goldens use, so "did the picture change" and "did the process matter" are asked of the same inputs.
- **Full leg**, every fixture × every plate × two processes — the form above, unchanged, `#[ignore]`d by default rather than deleted, and run **on the nightly schedule, on a release tag, on a manual `workflow_dispatch`, and on any change that already needs §11.3's full golden set** (an `ANALYSIS_VERSION`, `NORMALIZATION_VERSION` or `FOUNDATION_VERSION` bump). Those four are one condition in `ci.yml` — the `needs-full-set` output — and every ignored-but-required leg hangs off it, including this one, §11.3's full pixel set and cartography's corpus-wide legibility rates.

**There is deliberately no automatic "this PR touches determinism" trigger, and saying so is the point.** The first draft of this amendment promised the full leg on "any PR that touches determinism"; nothing in CI implemented it, and for one PR the whole-corpus sweep ran nowhere at all — a leg that had run on every PR on three triples became a leg with no runner, silently, because the promise lived in a doc comment and a design sentence rather than in a selector. Two things follow, and both are normative:

1. **The trigger is what the mechanism can deliver**, listed above and nowhere else. A determinism-affecting change has no sound cheap predicate: every render-path edit could in principle introduce process dependence, so a path-based heuristic either fires on nearly every PR — which is the cost this split exists to avoid — or draws a line that rots the first time a file moves. The judgement call stays with the reviewer, and the way a reviewer exercises it is to dispatch the workflow against the branch, which forces the full legs.
2. **When a change moves how tests are *selected*, the selector is what must be checked**, not the tests. A suite that still passes says nothing about a leg that is no longer invoked. The check is: enumerate every `#[ignore]` in the tree, and for each one name either the CI step that runs it or the reason it is manual-only (the `regenerate*` tests, which must never run in CI).

The ambient matrix (six invocations over four fixtures) is unsplit: it renders the default plate only, so its cost does not grow with the registry.

What this does **not** change: the property, the size, the byte comparison, or which plates are covered. A plate that renders identically in two debug processes but not in two optimised ones is a plate with a real defect (§10 mechanism 8 — the float model is the same at every `opt-level`, so a difference is an ambient read or an uninitialised path), and the optimised build is the one that would catch it.

`tr_TR.UTF-8` is in the list deliberately rather than for completeness: the score plate upper-cases its title, and Turkish is the locale that breaks naïve upper-casing. Rust's `to_uppercase` is Unicode-defined and locale-independent, so it does not break — but that is a thing to *check*, not to assume, and the check costs one row in a matrix. The audio path is covered by the same harness with the same six-way matrix plus `taskset -c 0`, which is how the sampled synthesiser's determinism was established in the first place.

### 11.5 Sidecar round-trip and B1 proof

(a) `Features` → JSON → parse → re-serialize is byte-identical. (b) `render <binary>` output is byte-identical to `render --features <sidecar>` output with the binary **absent** (moved away) — the production proof of invariant B1.

### 11.6 Fingerprint property tests

Link-order invariance (relinked fixture ⇒ identical fingerprint); rebuild invariance (rebuild in different directory/timestamp ⇒ identical); rebase invariance (rebased fixture ⇒ identical); rename invariance (symbol-renamed ⇒ identical); ByteOnly triggering on the packed fixture; **flag-independence of identity** — every fixture (packed fixture included, since it exercises the ByteOnly path) analyzed with and without `--no-prologue-scan` produces identical fingerprint and sketch (§4.4.2, §5.6).

### 11.7 Stripped-proximity property

On the stripped/unstripped fixture pair (deterministic, so thresholds are stable): ≥ 75% of the stripped binary's canonical `norm_hash` multiset present in the unstripped set, and ≥ 6 of 8 sketch lanes equal (§4.4.2). Owned and potentially tightened by PR 32.

### 11.8 Unit and property tests

Hilbert `d2xy` bijectivity/adjacency/locality (§7.3.1); integer-entropy vs float reference (±1 quantum) and `LOG2Q` table regeneration; **value-curve mean/MAD against a rational reference implementation, including the extremal case `n = 2, {0, 255}`, which must produce exactly 255 and must not be asserted to saturate** (§3.4.1); RLE gap-free invariant (Σ lengths == file size); `finalize()` ordering and index-assignment; schema-walk no-floats test; declared-field-order test; `u16` texture-bound proofs as debug asserts + tests; serial-vs-parallel byte-pass equality; **every committed numeric table regenerated and compared** (`LOG2Q`, the CIE/Michel-Lévy table, the sRGB encode table, the cos/sin and sine tables — §10.11); **girih's tiling closure** (every merged zonogon is regular to the last bit, every strap crossing is an edge midpoint shared exactly, the weave two-colouring alternates along every strand); **loom's binding identity** (`rise = shafts/2`, advance coprime with shaft count); **murmuration's spacing invariance** (the same rules at two flock sizes produce the same dimensionless statistics).

#### 11.8.1 Conventions for a plate's own tests (Phase B)

Seven rules, all of them learned from a Phase-B plate's review rather than proposed in advance, and all
of them cheap — the first five from the first such plate, the sixth from the second, the seventh from
the eighth. The plates that
follow inherit them; a reviewer is entitled to ask for each one by name.

1. **An assertion is mutation-checked, the mutation is named in the doc comment, and the control is
   in the suite.** Revert the mechanism the test defends, watch the test fail, and record the failing
   numbers where the next reader will see them — girih's bow-tie test says "62 / 39 / 17
   self-intersecting faces at `m` = 4 / 5 / 6 with the splitting removed", and its knot test carries
   the defective wiring as a `draw_two_pen` control so the numbers it quotes are re-measured on every
   run rather than remembered. A quoted figure that no longer exists in the tree is a stale citation,
   which is the failure one grade below a stale claim. This is also the only reliable way to catch a
   *nearly vacuous* assertion: girih shipped one that filtered self-intersecting faces to
   positive-area ones, which hid 62 of 62 defects at `m` = 4 and passed every day until someone
   reverted the fix.
   **And the rule PR 21 added, which is rule 1 applied to this document rather
   than to a test: a sentence written to *replace* a falsified one is itself a
   claim, and gets the same treatment — measured at the shipped constants, and
   its numbers carried into every place that repeats them.** **Thirty-eight design
   claims have now been falsified by measurement**, and the number is a count
   of this document rather than the previous number plus one — PR 23 was
   asked to recount after incrementing five to six and omitting three, two of
   them from the PR that wrote this clause, and PR 24 recounted the table
   below before adding to it; PR 33a's fourth round recounted it again before
   adding rows 20 and 21, its fifth added row 22, its sixth rows 23 and 24, and
   its review passes rows 25 to 30, PR 33b's promotion row 31, PR 33b's own review rows 32 and 33 and PR 33c's rows 34 and 35 — all sixteen of those are **its own section's**, and PR 33c's review adds rows 36, 37 and 38, whose columns name §12.1, §11.4 and §7.17 and no part of §7.16 — the first such rows since row 15, and the first in this table found by *counting this document* rather than by measuring anything. **They are three rows and not one**, and the reason is normative rather than clerical: rows 10 and 11 settled that two sentences with two sets of numbers, each counted separately, are two occurrences, and the three counts here have two different causes — §12.1's and §11.4's were left behind by the thirteenth plate, §7.17's was wrong before it arrived (row 38). One row would have carried a headline that is false of a third of its own contents, which is row 30's shape, and would have made this paragraph's count of *claims* one where the document has three — row 33 being the first whose text sits in this table rather than in that section and rows 34 and 35 the first found by *building* the plate rather than by designing, prototyping or reviewing it — row 22 being the first in this table
   to falsify another row's *replacement*, which rule 1's own clause says is a
   claim, and row 23 the first to falsify not a number but the *scope* a
   permission was read as having:

   | # | claim | where it was falsified |
   |---|---|---|
   | 1 | orrery's coastline | §7.8 |
   | 2 | murmuration's "cohesion always wins eventually and the flock collapses to a point" | §7.15, PR 18 |
   | 3 | loom's tweed | §7.9 |
   | 4 | marbling's "fewer is blobs" | §7.12 |
   | 5 | sediment's unclaimed cells | §7.7 |
   | 6 | interference's speckle — "neighbours tens of wavelengths apart … which is to say mud" | §7.6, PR 22 |
   | 7 | §12.1's "already bandwidth-bound", measured at 5.87× and 98% parallel efficiency | §12.1, PR 22 |
   | 8 | §7.2.5's palette provenance, **corrected twice** — murmuration's dusk sky (PR 18) and interference's transfer curves (PR 22) | §7.2.5 |
   | 9 | manuscript's "`bat`'s five hundred longest strings are all paths under one `.cargo/registry` stem" — 132 of 512 | §7.11, PR 23 |
   | 10 | the score's "`kernel32`'s opening — three bars of basses alone" — four thinned bars, of which two are the basses alone | §7.13, PR 24 |
   | 11 | §13.3's instruction clock, "the first seven bars … collapses that to three" — six bars against four at the shipped constants | §13.3, PR 24 |
   | 12 | §3's own plan for the trigram cloud — "the planned digram-nebula/trigram treatments project it through a fixed rotation" | §1.2, §3.4 |
   | 13 | the first §7.16's "a rotation genuinely buys about 5× the local texture" — scored under the tone chain that same section declared wrong; re-scored with a whole-field pivot over five chains, a rotation **costs** 30–60% | §1.2, and withdrawn with the section |
   | 14 | the first §7.16's iso-entropy flow, claimed to un-rectify a rectilinear medium — measured with §7.8's own straight-run instrument on the archived prototype's render it made it **7–12% worse** at three amplitudes, while looking better, which is §11.8.1 rule 6 with the signs swapped | withdrawn with the section |
   | 15 | the first §7.16's flow table — `det J` min 0.786–0.899 was not reproducible from the construction the section described (0.038–0.529 measured, with one subject folding at an amplitude the section said folds nowhere), because the ψ that produced it was smoothed and the section did not say so | withdrawn with the section |
   | 16 | §7.16's "69.6–98.6% of the entropy variance is unrecoverable from one ink" — the number reproduces and **the estimator was the wrong one**: `1 − r²` fits a straight line to a field the same section describes as two branches. Under the correlation ratio it is **18.0 / 20.1 / 19.3%** | §7.16.2 |
   | 17 | §7.16's shared `"warp"` seed, and with it the promise that the two plates place a byte at the same point — false of §6.1, which keys every seed to `(plate, layer)`; the two flows were never the same and the same offset lands a median of 64 px apart | §7.16.1, §6.1 |
   | 18 | §7.16's "the out-of-sample split is what stops that being scored as prediction" — the split was by *sample* and the tone is a function of a 256-byte span, so the same span sat in both halves and the held-out figure reproduced the in-sample one to within 0.2 points. Block-split, the code figure is 42.1–85.0% and not 13.0–54.6% | §7.16.2 |
   | 19 | §7.16's first join gate, which **could not fail**: scale-invariant, calibrated against a different quantity than it measured, and given a control that scores zero by construction | §7.16.6 |
   | 20 | §7.16.4's brightness row — "the brightness field equals the orrery's tone field bin for bin, which is the strongest available statement". Round 2 corrected the equality to an *ordering*; round 4 measured the ordering and it is **0.9888**, not 1, because the haze that has been on the plate since round 2 is a spatial average and no per-pixel monotonicity survives one | §7.16.4, PR 33a R4 |
   | 21 | §7.16.6's condition B, whose null "scores near zero" — measured on a render that is grey **to the bit**, the statistic reads **44.20%**, because the hue of an achromatic colour is the arctangent of two floating-point residues and therefore a deterministic function of the grey level. With a 0.02 chroma floor the same sheet reads 0.00%. *This row's own headline was re-measured by the fourth review pass and moved: 27.14% was the figure at round 4's ramp, and the driver sweeps the shipped one (row 27). The premise was re-checked as well — the sheet is still achromatic to the bit, over 23 grey levels and not 26 — so the finding stands and is larger* | §7.16.6, PR 33a R4, re-measured R4 review |
   | 22 | row 20's own replacement, one round later: "the ordering survives at ρ = 0.9888, and the departure is the haze" was read as a property of the chain. It is a property of the chain **and the field's contrast together** — the haze is a spatial average, so its reordering scales with the difference it averages across, and raising the emission exponent from 2.40 to 5.00 took ρ from **0.9888 to 0.9640** with every step of the transfer still exactly monotone (the integral alone reads 1.00000 at both) | §7.16.4, PR 33a R5 |
   | 23 | §7.16.3's round-3 amendment, which licensed the synthetic depth axis on the ground that it "is **not a measurement**, it asserts nothing about the binary" — read, reasonably, as meaning the axis is free. It is not: it is constrained by the property that makes the stack work. The layers must be **0.983 correlated** to read as one medium (0.985 as this row was first written; row 29), and a converging ray bundle over near-identical layers is a zoom blur at any convergence a viewer can see. Perspective is permitted by the rule and forbidden by the construction | §7.16.3, PR 33a R6 |
   | 24 | §7.16.7's cost estimate — "Budgeting the composite at ~0.3 s and the four-bucket glow at ~0.4 s gives **≈ 3.7 s at 2048², comfortably inside `Fast`**", with `CostClass::Medium` declared as the budget. Measured over three prototype rounds at **31–39 s and 266–327 MiB**, an order of magnitude out in time and seven times the orrery's whole footprint in memory. It is a priced estimate with arithmetic behind it, so it is a claim and not merely a requirement, and §7.17's note calls a bare class "a *budget* the plate must meet" | §7.16.7, PR 33a R6 |
   | 25 | §7.16.6's round-6 finding, asserted in bold four lines below the table that falsifies it: "**at scales of 8 pixels and coarser this plate's contours are as convoluted as a press image's** … the structural gap is confined to the finest two octaves". Compared *per scale* rather than range-to-range, `kernel32` sits at **55 / 77 / 85 / 78 / 77%** of the reference band's lower edge and is **inside it at no scale**; `bat` at 58 / 86 / 99 / 95 / 93%; the deficit narrows to `s` = 8 and re-opens above it. The only band entries belong to `ls` and the sparse fixture at coarse scales — the two subjects the same section calls marbled endpaper — which their slopes make a statement about where their content is rather than about how they read (row 26) | §7.16.6, PR 33a R6 review |
   | 26 | the sentence written to *explain* row 25, one review later: "that is the single-scale signature … **which is precisely what a slope of +0.50 means**", asserted in §7.16.6, in row 25 above and in two other places with **no measurement anywhere in the branch**. Measured over four synthetic families with the section's own instrument, a single characteristic scale is the **+1** regime the same subsection tabulates — swept arcs read **+0.75 to +1.29**, at 1–2% of the band's lower edge at `s` = 2 rising to 3–35% at `s` = 32 — and the band-limited fields whose profile resembles `ls` read **+0.80 to +0.94**. **Among those band-limited fields** the only +0.51 member sits at 120–353% of the band, the opposite end of the instrument. What `ls`'s ladder does match is a **structure floor with broad-band content above it** (floor ~8 px: slope +0.51, at 0.58–0.71× its level, the ratio near-constant across the ladder) | §7.16.6, PR 33a R6 re-review, scoping and quantifier corrected R4 review |
   | 27 | §7.16.6's **condition-A calibration table** — the join gate's own calibration, introduced as "re-measured … on the palette that will actually be proofed" — and with it the same subsection's condition-B null and rule 1's own row 21. The `driver` mode that produces them sweeps `Palette::SHIPPED`, round 5 moved its cool end 197° → 172°, and nothing re-measured: at factor 1.00, A reads **11.70 / 20.87 / 13.42** codes against the table's 23.2 / 35.6 / 24.2, out by **41–50%**, and the margin over the bar of 6 is **1.95–3.5×** and not "four to six". B's achromatic null reads **44.20%** against row 21's 27.14%, over **23** grey levels and not 26 — with the premise re-checked and intact, so that finding is unchanged and larger. It was the one number-printing mode outside `PRESERVED_PANELS`' assertion list, and its own comment said "re-measured on round 4's ramp" one line above the shipped palette | §7.16.6, §11.8.1 row 21, PR 33a R4 review |
   | 28 | the arcs' share of the band in the sentence that repaired row 26 — "at **1–2%** of the band's lower edge **at every scale**" — true at `s` = 2 and nowhere else: the same family reads 0–3% / 0–6% / 1–13% / **3–35%** at `s` = 4 / 8 / 16 / 32, so the quoted ceiling is out by seventeen times at the coarse end. The comparison it supports is untouched (1–2% against `ls`'s 35% at `s` = 2, a factor of twenty) and it is **row 25's own lesson — a figure true at one scale quoted as true at every scale — in the row written to record row 25** | §7.16.6, PR 33a R4 review |
   | 29 | §7.16.3's layer-coupling figures, quoted in three places and produced by the one mode this pass's inventory checked first: "at the shipped 0.10 the layers are **0.985 correlated in brightness**", with `LAYER_STEP`'s comment adding "2.9 px apart" at 0.1 and "21.6 px apart **at 2048²**" at 0.75. Re-run: **0.983** on `kernel32` and 0.955–0.983 over the four subjects, and the separations are **6.2 px** and **46.4 px** at 2048² — 2.15× the quoted pair, which are round 3's numbers at a canvas the comment misnames. The claim they support is untouched, since near-identical layers are what makes a perspective bundle a zoom blur at either figure | §7.16.3, PR 33a R4 review |
   | 30 | the range in the sentence that repaired row 26's *third* leg: the floored and scale-free fields "flatten or fall **(−7% to +13%)**" over `s` = 16 → 32. Measured as a share of the band over the eleven members that phrase covers, the range is **−15.7% to +53.4%** — the 32 px floor rises 53% — and over the four the table displays, −8.5% to +13.3%; **−7% is none of them**. It also excluded `ls`'s own **+16.4%**, which the sentence was using it to place. Measured over all twenty members the quantity does not discriminate: single-scale +11.3…+477.8%, floored and scale-free −15.7…+53.4%, **overlapping between +11.3% and +53.4%** with both thin subjects inside the overlap. The claim it was a third leg for stands on the other two (a slope matched exactly at a level no other member shares, and a constant ratio) | §7.16.6, PR 33a R5 review |
   | 31 | §7.16.1's own proof obligation for the promotion, quoted in that subsection and in the PR plan's PR 33 entry: "the orrery's **11 pixel goldens, 2 provenance goldens and 4 flatness rows** come back byte-identical". Counted in the committed tables by PR 33b, which had to satisfy it, the pixel and provenance figures are **12 and 4**; the flatness figure is right. Both were read off §11.3's *policy* rather than off `pixels.txt` and `provenance.txt`, and this plate is the harness's **only** cap-size witness — `elf64-x86_64-sparse.elf` is rendered at both sizes to show `orrery_stipple` binding at one and not the other — which is the extra pixel row and one of the two extra provenance rows. The whole table exceeds the policy the same way: **152 pixel rows against 132** and **29 provenance against 24** at twelve plates. *(The clause that stood here — "the balance being the tapestry's nineteen-fixture sweep and the three other plates with a distinct `exeviz:caps` value" — ran the two gaps together and is **superseded by row 33**: the pixel gap is 19 sweep rows plus one witness row and those three plates contribute nothing to it.)* **A per-plate obligation quoted from a policy is a prediction, and the artifact is the measurement** | §7.16.1, the PR plan's PR 33, PR 33b |
   | 32 | §7.16.1's own amendment for the promotion, one round later: the prototype's 66 digests are "a stronger statement than the orrery's goldens alone, because it exercises the same code from a second caller **at different constants** and a different flow time". Every constant that caller declares is bit-identical to the orrery's — 1.0, 0.34, order 12 and all six of the flow ladder's numbers — and its own comment says it inherits them rather than choosing them. The proof is real and is a different proof: an **independently written** caller at the *same* constants, on another seed, flow time, canvas and tone chain, which catches every divergence that does not turn on the two numbers and is precisely blind to the ones that do — the class the parameterisation newly admits. **The claim inflated the proof in the one direction that mattered**, and the PR's own notes had it right ('at the same weights but a different composition') while the normative document did not | §7.16.1, PR 33b review |
   | 33 | row 31's own closing attribution, and §7.16.1's copy of it: the 152-against-132 and 29-against-24 gaps explained as "the tapestry's nineteen-fixture sweep and the three other plates with a distinct `exeviz:caps` value", which runs two different gaps together. Counted: the **pixel** gap of 20 is 19 sweep rows plus the single cap-size witness row, and `cartography`, `manuscript` and `score` contribute **zero** to it — they carry exactly eleven pixel rows each; the **provenance** gap of 5 is those three plates' extra caps row plus the orrery's two. §11.9's copy of the sentence, written in the same pass, is the one that names all three contributors correctly. It shares its shape with row 26 — an *explanation* offered in place of a measurement, rather than a measurement that was wrong — and it is the first row written by an author who had a correct version of the same sentence four hundred lines away. *(This row first claimed to be "the third consecutive row … whose defect is an explanation (rows 26, 30, 33)", and both halves are contradicted by this table: 26, 30 and 33 are not consecutive, and rule 1's own row-26 discussion files row 30 with rows 25 and 28 as a **summary that outran its ladder** — row 30 was measured and mis-summarised, which is the other category. The consecutive pair of this shape is 32 and 33. A claim about this table's contents, contradicted by the table, is what rule 1 exists to hold, and its own clause is that an explanation is a claim.)* | §11.8.1 row 31, §7.16.1, PR 33b review |
   | 34 | §7.16's **Seeds** line, which names three layers — `"warp"`, `"grain"`, `"jitter"` — where the plate draws **four**. The fourth is a centred half-quantum dither on the entropy the nebulosity reads, indexed by tone bin; it has been in every prototype round since the first and in no inventory. It cannot share the `"jitter"` layer, because §6.3's noise is a pure function of an index and one layer would make a bin's dither and a mark's sub-cell offset the same number wherever 262,144 bins and two draws per function overlap. **A seeded-layer inventory is a claim §6.1 makes about the whole tree**, so an incomplete one is not a drafting slip: §6.1's own promise is that every `(plate, layer)` pair gets an independent seed, and a layer the document does not know about is a seed nobody has checked for collisions | §7.16.7, §6.1, PR 33c |
   | 35 | §7.16.1's divergence figure, quoted in four places as "a median of **64 px** apart at 2048² — **7%** of the disc radius". Measured on the two *shipped* plates' own seeds over 1,028 offsets: **5.4% of the disc radius, which is 82.3 px** at 2048² (p90 161.4 px, worst 278.9 px). **Both halves move and they move in opposite directions**, which is why it is one row and not two: the fraction falls because §7.16.1's own figures came from a reimplemented ladder whose "lattice hash is not the tree's", and the pixel count rises because §7.16.7's full-bleed crop draws the disc at a 1,536 px radius where the figure was taken at 881 px. **A displacement quoted in pixels is a claim about a canvas *and* a crop** — row 29's defect in another subsection — and the verdict it supports is unchanged and slightly stronger. *(The sweep this row's own PR reported as "carried into all four places that repeat it" reached the four this cell lists and missed four more: the plate's module documentation, its second non-claim citation, the cross-plate test's header and this document's Revision Summary. A reviewer found them with one `grep`, which is what the sweep should have been — the review's blocker 5, repaired in the same pass.)* | §7.16.1, §7.16.6, §7.16.7, Key Decision 15, PR 33c |
   | 36 | **§12.1's distribution of cost across the plates, left at twelve by the PR that made them thirteen:** "three plates measured in single-digit seconds … **five** budgeted under thirty, the astrograph measured at 19 s, and three measured at 30, 50 and 85" — 3 + 5 + 1 + 3 = **12**, because the edit that added the astrograph's own group also decremented the middle one and dropped `loom`. A `wc`-class fact about this document, which is row 31's lesson exactly — *a count of an artifact that exists is not a claim to be derived* — and the first of the three rows in this table found by a **reviewer counting the document after a plate landed** rather than by anyone measuring the plate. *(Repaired in the same pass, `cdfb47d`: "six budgeted under thirty", closing "thirteen, counted".)* | §12.1, PR 33c review |
   | 37 | §11.4's **determinism matrix**, sized at "**twelve** plates × three triples" with "**three** `Slow` plates in it" — three paragraphs above where the same section says thirteen, in the one section where the count is a *multiplier* on a sweep the same paragraph is arguing about the cost of. Row 36's defect in a second section, counted separately because rows 10 and 11 are the precedent for exactly that. *(Repaired in the same pass, `cdfb47d`: thirteen plates, four `Slow`.)* | §11.4, PR 33c review |
   | 38 | §7.17's "a user who wants every mark to be a function has **five**", where its own bandwidth column names four — **and this one was not left behind by the thirteenth plate; it was wrong before it arrived.** By the same column the pre-astrograph population was **three** (specimen, orrery, murmuration — `loom` and `score` are summaries), so the number was wrong at three, wrong at four, and did not move across the edit that should have moved it. That is why it is not rows 36 and 37's third occurrence: *a count that never moves* and *a count that failed to move once* have different causes and different dates, and a bundle would have put all three under a headline that is false of this one. The reviewed PR's own notes are right about it and the review's finding 29 understates it — the count "cannot be right on both sides of this change" understates a count that was right on neither. *(Repaired in the same pass, `cdfb47d`: four, with the four plates named in the paragraph so that the next edit adding a plate has something to check against.)* | §7.17, PR 33c review |

   **And the clause PR 24 added, which is about the *instrument* rather than
   about the claim: before a sentence is written, the instrument that would
   falsify it must be able to see what the sentence is about.** PR 24 replaced
   row 10's falsified claim about *which staves rest* with another claim about
   which staves rest — "no bar of that opening has the whole upper half
   silent" — and measured it with a sweep that counts resting staves and never
   names one. The replacement is false on its own subject (`kernel32`'s bar 2
   is the two bass staves alone and its bar 3 the contrabasses alone), and it
   was caught by a reviewer reading the merged 2048² proof, because nothing in
   the tree could have caught it: the claim was about identity and the
   instrument emitted a count. The tool was extended to print stave identity
   before the third version of the sentence was written, and §7.13 now names
   the staves. This is rule 1's replacement clause one level down — a
   replacement claim is a claim, and **a claim is only as checkable as the
   instrument standing beside it**. PR 24 is the third PR whose replacement
   needed correcting in turn, after PR 21 (twice) and PR 23, and the first
   where the reason was the instrument rather than the measurement.

   Rows 12–38 are one plate's design, six prototype rounds, five reviews, the promotion that followed them, the promotion's own review, the plate itself and the plate's own review, which is
   a record nobody should want, and the lesson in them is not the one their author
   expected. Row 12 is the first claim
   falsified **before** the thing it described was built — a sentence in §3
   about a plate nobody had written, measured out of existence for the price
   of a throwaway script — and it is the cheapest of the thirty-eight for exactly
   that reason. Rows 13–15 are the expensive kind and they are all the same
   mistake: **a design specified without a prototype measured its own
   substitute for one, and every substitute was scored by an instrument the
   design itself had already ruled against, or by a construction it had not
   fully written down.** Row 13 was scored under a tone chain the same section
   declared wrong two sub-sections later; row 14 never applied the document's
   own straight-run instrument to the claim the process existed to support;
   row 15 quoted a table from a ψ the prose does not describe. None of the
   three would have survived one render, and the plate they belonged to had a
   renderable ancestor in `archive/proto-nebula` that builds in 14 seconds.
   That is why §7.16.7 makes a prototype round the *first* item of PR 33
   rather than the acceptance at the end of it, and why the *Unvalidated*
   table's entry for that plate is a condition on shipping and not a caveat.
   **Rows 16 and 17 are the second round's and they are a different failure**:
   both survived a round because they were *checkable and nobody checked the
   right thing*. Row 16's number was correct and answered a question nobody
   had asked — the estimator was never named, so no reader could see that a
   linear fit had been applied to a branched field — which is why §7.16.2 now
   states its estimator, its out-of-sample construction and its bin sweep
   before it states a result. Row 17 was a claim about **this repository**,
   contradicted by §6.1 four hundred lines above it, and no measurement was
   needed to catch it, only reading. The rule that covers both, and it is
   cheaper than either: **name the estimator, and check a claim about the tree
   against the tree.**
   **Rows 18 and 19 are the third round's and they add the clause that has now
   earned its place**, because in three consecutive rounds the thing that
   failed was not the claim but the apparatus guarding it — a control measured
   with an instrument that could not see what it guarded (row 14), a split
   that held nothing out (row 18), and a gate that could not fail (row 19). So
   the extracted lesson is three clauses and not two: **name the estimator,
   check a claim about the tree against the tree, and check that the control
   you built actually controls.** The cheapest form of the third is to run the
   control on an input for which it *must* fire — a wash, a flattened field, a
   shuffled one — and confirm that it does, before quoting what it says about
   the real one.

   **Rows 20 and 21 are the fourth round's, and they are the third clause paying
   off and the first clause failing in a new way.** Row 21 is what happens when
   somebody finally does run the control on an input for which it must fire: the
   colourless render, which condition B's own paragraph says scores near zero,
   scores **44.20%** — and it took two rounds of quoting B's margins before
   anyone rendered a grey sheet and asked, and two more before anyone re-ran the
   sheet after the ramp it is rendered from had moved (row 27; the figure was
   27.14% at round 4's ramp and the finding is unchanged by the correction). The lesson is not "run the null",
   which the third clause already says; it is **which** null. A flattened
   entropy curve *was* run every round, and it does score zero, because it
   leaves the hue constant rather than absent; the input that exposes the defect
   is the one that removes the channel entirely, and it was one line away in a
   mode the prototype already had. Row 20 is subtler and is a warning about
   composition rather than about instruments: **every step of a chain can have a
   property that the chain does not.** Four monotone maps and a blur are not a
   monotone map, and the sentence "every step is monotone in the measured tone"
   was written and repeated for two rounds by someone who had checked every
   step. The cheap form of that check is to measure the property of the
   *composite* on the finished sheet, once, with a rank correlation.

   **Row 22 is the fifth round's and it is row 20's replacement being falsified
   in turn** — the *fifth* occurrence in this document of a replacement needing
   replacement. The count is of occurrences and not of PRs, and the tally in the
   clause PR 24 added, earlier in this rule, already stands at four ("PR 24 is
   the third PR whose replacement needed correcting in turn, after PR 21 (twice)
   and PR 23"). Row 20 said the ordering survives at 0.9888 and that the
   haze is the departure. Both halves are true and the sentence is still
   misleading, because it reads as a property of the *chain*: change nothing in
   the chain, make the field three times more contrasty, and the same haze takes
   the figure to 0.9640. The missing word is *interaction* — a spatial average's
   reordering is proportional to the difference it averages across, so a blur's
   cost to an ordering claim is not a constant of the blur. The general form,
   which is cheaper than remembering the instance: **a measured figure that
   depends on two things must name both, and a chain's property is not the
   conjunction of its steps' properties.** Rows 20 and 22 together are one
   sentence taking two rounds and three attempts to say, and the reason it took
   three is that the first two were each checked against exactly the thing they
   asserted and nothing else.

   **Row 23 is the sixth round's and it is a different kind of entry: what was
   falsified is not a figure but the *scope* a permission was read as having.**
   §7.16.3's amendment established that the depth axis asserts nothing about the
   binary, which is true, and the natural reading — that anything may therefore be
   done along it — is false. The axis is constrained by the construction that
   makes it work: the layers have to resemble each other closely to read as one
   medium, and that closeness is exactly what makes a perspective bundle over them
   a zoom blur. **A permission granted on honesty grounds is not a permission
   granted on every ground**, and the cheap check is the one round 6 ran: build
   the thing the permission allows and look at it, rather than reasoning from the
   permission to the picture. **Both** of this plate's two image statistics
   preferred the zoom blur, which is rule 6's third catch for condition C — radial
   streaks add variation at its scale — and *not* a rule 6 catch for the level-set
   statistic, whose ladder reported the loss of coarse structure correctly and
   whose fitted slope did not. That second failure is this rule's, and the
   sub-lesson is worth as much as the row: **a summary of a
   distribution can fail where the distribution does not.** The new statistic's
   scale ladder reported the blur correctly, as fine-scale curvature up and
   coarse-scale curvature down; the single slope fitted through that ladder moved
   toward the reference photographs and read as an improvement.

   **Row 24 is the oldest of PR 33a's eleven — rows 20 to 30 — and the plainest: a budget that was priced
   and missed by an order of magnitude.** It sat unrecorded for three rounds
   because a budget reads as a requirement rather than a claim, and §7.16.7's
   sentence is a *calculation* — "~0.3 s for the composite and ~0.4 s for the
   four-bucket glow gives ≈ 3.7 s" — which is exactly the kind of arithmetic rule
   1 covers. The counter-argument, that a budget is a target the implementation
   must meet and not an assertion about the world, is worth stating and does not
   hold here: §7.17's note calls a bare class "a *budget* the plate must meet,
   confirmed by the benchmark PR and by nothing else until then", so the class is
   a prediction awaiting measurement, and this is the measurement.

   **Row 25 is the sixth round's second and it is this table's third instance of
   one shape: a summary of a ladder saying something the ladder does not.** Row 22
   was a figure that depended on two things and named one; row 23's discussion
   above records a slope fitted through an honest ladder moving the wrong way;
   row 25 is a *range across scales* compared to a *range across scales* and read
   as "inside" when the two intervals are disjoint. Three different summaries of
   the same instrument, each wrong in the flattering direction, each checked
   against exactly what it asserted. **The rule that falls out is about reporting
   and not only about claiming: publish the ladder at full resolution beside any
   statement about it, because row 25 was invisible for a whole review cycle while
   the reference band was printed as a single range and became obvious the moment
   the same table printed it per scale.** The repair supplied the evidence against
   its own text, which is the cheapest way this document has ever caught itself.

   **Row 26 is row 25's own explanation, and it is a kind this table did not have
   before: not a measurement that was wrong, but an *explanation offered in place
   of one*.** Rows 13–15 were claims measured with the wrong instrument, rows 20,
   22 and 25 were summaries that outran their ladders; row 26 was never measured at
   all. It was written to make row 25's awkward result comfortable — the two
   subjects that read worst are the only two that reach the band coarsely, which
   invites an explanation — and the sentence it produced attributed a slope of
   +0.50 to a single characteristic scale while the same subsection's regime table
   assigns single scale +1, four paragraphs above. Nothing in the branch measured
   it, and the instrument was `shape.py --single-scale`: four families, a dozen
   fields, thirteen seconds. **So the clause this rule gains is the one the whole
   table has been circling: an explanation is a claim. If a sentence says *why* a
   measured result came out as it did, it is measured in the same pass or it is
   marked unestablished — and "unestablished" is the cheaper of the two to write
   and the only one of the two that cannot be wrong.** The repair states three
   things where the original stated one: what the tables support (a field can be
   below the band finely and inside it coarsely, so read the band with the slope),
   what they refute (+0.50 is not a single scale, in three families at once), and
   what remains unknown (the origin of the floor the ladders actually match).

   **Row 27 is the deepest of the guard rows and the one that says the guard was
   never the point.** Blocker 1, rows 19 and 29's finding and the ladder finding
   were each a preserved configuration drifting; each repair pinned the instance
   and, twice, claimed a guarantee it had not built. This pass mechanised the
   rule — every preserved render digested, every mode that prints one asserting —
   and the review then asked the obvious next question: *which mode is not on the
   list?* One was. `driver` produces §7.16.6's condition-A calibration, which is
   the plate's **ship/no-ship** procedure, and it sweeps `Palette::SHIPPED`; round
   5 moved that palette and the calibration sat 41–50% stale for two rounds, along
   with the achromatic null that is row 21's headline. **So a digest was never
   sufficient, and this is the clause: a number a document prints and a number a
   mode produces are two artefacts, and only a check that names both keeps them
   the same one.** `CALIBRATION` is that check — the document's own cells, in the
   code, compared at the precision the document prints them at — and the honest
   reading of four rounds of this defect is that the class is not "an unguarded
   constant" but **"a number that exists in two places and is measured in one"**.
   The inventory the review asked for is in the PR notes: every mode, whether it
   prints a number, whether it asserts, and whether anything quotes it.

   **Row 28 is smaller and is worth keeping for its shape alone: it is row 25's
   lesson broken in the row written to record row 25.** Row 25 was a figure true
   of one scale quoted as true of a range; row 28 is a figure true at `s` = 2
   quoted as true "at every scale", written in the sentence that repaired row 25,
   by an author who had just spent a pass on the distinction. The conclusion it
   supports survives untouched — the twenty-fold gap it cites is at `s` = 2, where
   the figure is right — which is exactly why it survived being written. **A
   quantifier is a measurement**: "at every scale" is a claim about five numbers
   and was checked against one, and the cheap defence is to read every *every* in
   a repair the way this table reads every figure.

   **Row 29 is the first row this table gained from an *inventory* rather than from
   a reader**, and it is the argument for making the inventory. Row 27's repair
   asked which modes print a number nothing checks; the answer was a list of
   twenty-seven entry points, and the first unguarded one examined — the layer
   coupling behind §7.16.3's zoom-blur argument — had three stale figures in it,
   including a separation quoted at 2.15× and labelled with the wrong canvas. Two
   of the six modes that class covers were checked in that pass and both held
   (`hue`'s four figures, `spectra`'s separation); the third did not. **So the
   generalisation of rows 19, 27 and 29 is not about palettes or ladders: any
   figure that lives in a document and is produced by a program will drift apart
   from it, and the only two cures are to check it mechanically or to date it.** The
   plate's remaining unguarded modes are listed in the PR notes with what each of
   them is quoted for, which is the cheapest form of dating.

   **Row 30 is counted separately from row 28 rather than folded into it, and the
   precedent is this table's own rows 10 and 11**: two sentences with two sets of
   numbers, each measured separately, are two occurrences. It is the *third*
   instance of one shape in three consecutive review passes — row 25 compared two
   ranges across scales, row 28 quoted a figure true at one scale as true at every
   scale, row 30 quoted a range that no population supported and that excluded the
   value it was placing — and the shape is worth naming once more because each
   instance was written by an author repairing the previous one. **The defence rows
   28 and 30 share is one line: a quantifier or a range is a measurement, so name
   the population it is over and print it.** Row 30's addition is the *population*
   half: "−7% to +13%" was a range over an unnamed set, and the moment the set was
   named — eleven members, or the four the table shows — neither reading contained
   the stated bounds. The repair also demonstrates the cheapest possible ending for
   this shape: the quantity turned out to be silent, so the sentence now says so and
   the claim rests on the two legs that measure.

   **Row 31 is the first in this table that is not about a picture, and it is the
   cheapest kind there is: a number this document derived where it could have
   counted.** §7.16.1 told PR 33b what to prove — that the orrery's goldens come
   back byte-identical — and got the size of the obligation wrong in two of its
   three figures, because the figures came from §11.3's *policy* rather than from
   the two committed tables the proof would actually be run against. Nothing was
   measured wrongly; nothing was measured at all. The row is worth its line for
   the shape rather than for the size of the error: **a count of an artifact that
   exists is not a claim to be derived, and rule 1's own clause about instruments
   applies to a `wc -l` as much as to a sweep.** It is cheaper even than row 12,
   which needed a throwaway script: the artifact was already committed and the
   instrument was a `grep`, which is why it is the one row in this table that
   nobody can claim was expensive to have caught. And the direction matters —
   the obligation was understated, by one pixel row and two provenance rows, so
   the failure mode it invited was a proof that stopped early and reported
   success rather than one that over-claimed. The general
   defence is one line and it is §11.9's own: **the policy predicts the table and
   the table is the record, so quote the table.** The same gap is 152 against 132
   pixel rows and 29 against 24 provenance rows over the whole set, which is debt
   against §11.9's price table rather than a correction this PR made.

   **Rows 32 and 33 are discussed in their own cells rather than here**, which is a
   gap in this prose and not in the table: both are PR 33b's review's, both are
   short, and both say in the cell what a paragraph here would repeat. Noted because
   the review inventoried every `row N` reference in this document and in the tree —
   29 of them in `.rs` files — and found them all resolving, so the only loose thing
   about this table was which rows the prose stops at.

   **Rows 34 and 35 are the plate's own, and they are the first two in this table
   that neither a design round, a prototype round nor a review found — building
   the thing found them.** Both are inventories rather than measurements, which is
   what makes them worth a line together. Row 34 is a *list* that was short by one:
   §7.16's seed line named three layers and the plate draws four, and the fourth
   had been in every prototype round since the first, unlisted, because nothing
   asks a prototype for its inventory. Row 35 is a *unit* that stopped being the
   unit: 64 px was measured before the crop that draws the disc at 1.74× the radius
   it was measured against, so the number went stale by the plate's own composition
   changing underneath it — the same shape as row 29's separation "labelled with the
   wrong canvas", one subsection over, and this table's fourth instance of a figure
   whose *geometry* moved while its digits did not. **The defence rows 34 and 35
   share is the one this table keeps arriving at from different directions: a count
   or a unit is a measurement.** An inventory of seeded layers is a claim §6.1 makes
   about the whole tree, and a displacement in pixels is a claim about a canvas and
   a crop; both are checkable by *building the artifact and counting*, which is why
   they are the cheapest rows here after row 31 and why neither survived the first
   day of the port.

   Rows 6 and 7 are the two the increment missed, and both were PR 22's own;
   row 8 is a *declaration* rather than a sentence, which is why it went
   uncounted, and it has needed correcting on two different plates. Rows 10
   and 11 are one *phenomenon* in two sections, counted twice because they are
   two sentences with two sets of numbers and each was measured separately;
   both are the prototype's regime promoted into a spec sentence, which is the
   hazard rule 4 names. PR 21 is
   the first whose *replacements* needed correcting in turn, and twice; PR 23
   is the first to answer one with a **distribution** — sixteen subjects, of
   which the named one is the extremum by a factor of 29.8 — rather than with
   a second subject. PR 21's clamp sentence was rewritten to rest on
   "which is what keeps the ring search's early exit exact", which a
   brute-force scan then falsified — the search is inexact at 1.096% of
   lookups and the *window* rather than the exit is why — and its two optics
   magnitudes were measured correctly into the PR notes and copied into §7.7
   in a stale form, wrong in all four ranges. Neither was carelessness in the
   measuring; both were a correction applied to the headline and not to the
   module documentation, the `cost()` note and the two test names still
   quoting the retracted version. A replacement claim is a claim.

2. **A test is named for the mechanism it defends, and only that one.** Two guards that fail
   differently need two tests: girih's `C(q,2)` completeness guard is caught by its consequence (two
   tiles at one centroid) and its stray-line guard is not, so the second gets a direct unit test on a
   hand-built input plus an A/B on the output it changes. A test named after a failure it cannot
   reproduce is worse than no test, because it is *credited* as coverage.
3. **A cap you cannot report is a cap you must prove cannot bind — and after PR 14c, so is a cap you
   can.** The first clause is spent: `Plate::render` returns a `RenderOutput` carrying a `CapReport`
   (§7.1, §12.3), so every plate can write `exeviz:caps`. The test stays, because reporting is not
   detection: a cap that started binding at parameters no fixture reaches would add a `tEXt` key to a
   PNG nobody reads and move no golden. So a plate whose caps cannot bind still ships the test that
   drives its densest reachable parameters and asserts the caps stay clear (girih: 26% / 19% / 19% of
   its three limits, failing if any reaches 90%), and the day a plate can hit a cap is the day CI says
   so. A plate whose caps *can* bind owes the other pair instead, and both halves are load-bearing: a
   render that binds one reports it, and a render that does not is missing the key entirely — a
   channel that always reports and a channel that never does are both vacuous, and only the pair
   distinguishes them (the tapestry's cell cap binds at 4 MiB + 1 byte and not at 4 MiB, which is the
   sharpest available control since both render the same 4,194,304-cell grid).
4. **A plate ported from a prototype gets a parameter-reconstruction check.** Hold *every* parameter at
   the prototype's value — including the ones the design deliberately changed, reconstructed from a
   pinned identity — run the shipped geometry over them, and assert the prototype's published figures.
   Girih's reproduces §7.14's `ls` tally to the tile (872 / 250 / 5 at merge tolerance 0.183). The
   check that does *not* discriminate, and which that one replaced, is comparing the shipped panel's
   tally against the prototype's: those tallies are set by parameters the port did not change, and
   their ensemble spread over offset draws is ±3% on totals and 6–71 on great polygons, so agreement
   there is evidence of nothing.

   **And the hazard that runs the other way, which cost PR 18 a round: a prototype-era failure note
   describes the regime it was observed in, and does not survive being promoted into a spec sentence
   unless it is re-measured at the shipped constants.** §7.15 carried "cohesion always wins
   eventually and the flock collapses to a point" as normative text; it was lifted verbatim out of
   `PROTO-11`'s "what failed" list — a list of defects found *while* the parameters were being
   changed, whose neighbouring entries have the springs uncapped at 10× `max_acc` and the agility at
   5.5× what shipped — and at v1's constants it is false. Flown to 18× the freeze, the two laws'
   median nearest-neighbour spacing differs by **6.4% on `/usr/bin/ls`** (1.163 against 1.089) and by
   **1.2% on the plate's 900-bird synthetic subject** (1.1212 against 1.1348), and the two subjects
   disagree about *which* law is the looser one — no trend, on either, in either direction (§7.15
   carries the `ls` measurement). The port was faithful, the formula was the design's own, and the
   port's control test could only reproduce the sentence's failure by driving cohesion **11× past
   its shipped weight**. That is the tell: **a control that needs a parameter the plate does not
   ship is measuring the note's regime rather than the plate's.** Twelve of the thirteen plates are
   ports of prototypes and six are still to come, each with a report full of notes like this one.
   The thirteenth (§7.16) is the one exception and it trades this hazard for a
   different one: with no prototype of its own there is no note to promote, but also no rendered
   picture to check a claim against — and a design round that tried to substitute for the missing
   picture produced rows 13–15 of rule 1's table. Its answer is not to substitute better; it is to
   measure against the *shipped* plate it shares a projection with, and to make a prototype the
   first commit of its PR rather than the last. A note that
   reaches this document as a claim about the *shipped* plate is re-measured at the shipped
   constants, or it is rewritten to name the regime it came from.
5. **Sweep the parameter rectangle, not the point today's subjects land on — and check the sweep
   covers the shipping range.** A branch no fixture reaches is a branch that ships untested: girih's
   medallion narrows its strap at 32 of the 75 points of its synthetic band/radius grid, at 2 of the 6
   corners of the range its own parameters can reach, and at **no** committed fixture or dogfood
   subject at all (the closest, `/bin/ls` at 2048², has 0.39 px of headroom) — which is exactly where its second
   defect lived. Quote each of those fractions with the population it is over; they are three
   different numbers about three different sets.
   The second half matters as much: girih's first sweep started at a radius twice what any 512² render
   uses, and the metric it asserted returns nonsense at the real size (dark-run counts of (13, 7) and
   (19, 7) where a correct knot reads (8, 8)) because the outline there is thinner than a pixel. The
   repair is **not** to widen the sweep until it passes. State the metric's domain, then cover the
   shipping range with a measurement that is valid in it — for girih, by proving the knot's shape is
   scale-invariant (`band/radius` and `edge/band` are bit-identical at 512² and 2048²) and asserting
   on the shape at the resolution where the metric holds.
6. **An image statistic can be satisfied by covering the defect instead of removing it. Measure it
   against a control with the suspected artefact taken out.** This is the one that cost the most, and
   neither the author nor the reviewer saw it: both believed the metric for two rounds.

   The orrery's §7.8 stage 3 exists to stop a locality-preserving fold from drawing its lattice
   boundaries as straight edges, and the acceptance was a straight-run count over the smoothed stipple
   density. A domain warp was tuned until that count went to **0 px** on `bat`, from 2,875 px
   unwarped, and it looked like a decisive fix. It was not. The warp had begun to **fold** — `det J`
   negative on 6.27% of the square — and a folded map throws **caustics**: bright filaments where the
   pushforward density diverges. The filaments were laid *across* the straight boundaries and the
   gradient statistic could no longer see them. Divide the mark density by `|det J|` so the warp's own
   contribution is removed, change nothing else, and the same geometry measures **1,783 px**. The
   metric had been reading an artefact drawn on top of the defect.

   The general shape, which is not specific to warps: a statistic computed on a *rendered image* is a
   statistic of everything in the image, so **any** process that adds structure at the same scale as
   the defect will improve it. Anti-aliasing, dither, grain, a second texture layer and a numerical
   instability all qualify. The statistic cannot tell "the boundary is bent" from "the boundary is
   obscured", and neither can a reviewer looking at a thumbnail.

   Three things follow, and a plate that measures its own picture owes all three:

   * **Name the mechanism the statistic is supposed to be reading, and construct a control in which
     that mechanism is unchanged and the suspected confound is not.** Compensation is usually
     available and usually cheap — here, one multiplication in the acceptance test.
   * **A statistic that does not move under the control is worth far more than a good one that
     does.** The map that shipped reads 462 px, and 462 px again compensated; the number that
     convinced was the *equality*, not the value. Report the pair.
   * **Ask what a featureless input would produce.** Pushing a uniform grid — no data in it at all —
     through the same pipeline reproduced the filament network line for line, which is how the
     artefact was identified as the map's rather than the file's. That test is available to any plate
     whose marks pass through a geometric transform, and §7.2.1 corollary 1 already forbids the
     result: a plate's finest structural band must be driven by the bytes at that location and not by
     its own seed.
7. **A plate that partitions its own rendering owes a test that varies the partition.** Nothing else
   in the suite does. §11.4's harness varies `RAYON_NUM_THREADS`, which a plate that spawns its own
   threads never reads, and the golden set renders at whatever partition the plate ships — so a
   pixel that depends on where the work was split passes both. Marbling is the first plate to
   partition anything (`BANDS = 8` row bands over two passes, §7.12), and its
   `the_split_across_row_bands_cannot_change_a_pixel` renders one subject at **1, 3, 7, 8 and 64**
   bands and byte-compares: 1 is the whole image in one band, 3 and 8 divide its 96 rows evenly, 7
   does not (six bands of 14 and a remainder of 12), and 64 saturates — `ceil(96/64)` is a two-row
   band, so the plate makes 48 chunks rather than the 64 asked for, which is the arithmetic a
   partition test should be exercising rather than assuming. The mutation is cheap to reach and was red — giving the ±1.6% grain a per-*band*
   index rather than a per-pixel one (§6.3) fails at *"1 bands and 3 bands disagree at byte
   12288"* — and it is the shape of mistake this rule exists for: the *arithmetic* of an
   embarrassingly parallel plate is trivially partition-independent, and the bookkeeping around it is
   not. The rule is about the partition and not about threads: a plate that tiles, banks or
   double-buffers its own work owes the same test, and a plate that draws in one pass owes nothing.

#### 11.8.2 The mutation harness, and the debt PR 33b leaves on it

§11.8.1 rule 1 requires every assertion to be mutation-checked and the failing numbers
quoted where the next reader will see them. Nothing in this document said how, and PR 33b
is the first PR to do it with a *program* rather than by hand — twenty-one mutations
across eleven tests, plus two neutral controls. The program is **not committed**: it is
`mutate.py`, kept with that PR's notes, because it is apparatus and not product. **It has
known debt, and this is where a reader arriving at PR 33c meets it**, since that PR needs
mutation testing again for the second plate and for the cross-plate registration test
(§7.16.1).

**The diagnosis, which is one sentence and not a list of symptoms.** The harness makes a
four-clause claim — *this named test ran; it failed; it failed by assertion; and the
failure was caused by the edit* — and it establishes clauses 1 to 3 by **scraping
human-readable `cargo test` output**, one regular expression per clause. Ten defects
were found in it across four review passes; **three** of them (a substring name match, a
non-compiling mutation scored as a catch, an `#[ignore]`d test reported as passing) are
that one design decision paying out, and each cost exactly one more regex. Clause 4 is
never attempted at all.

A fourth — a mutation of the test rather than of the mechanism — was listed here as a
scraping defect in the first draft of this subsection and **is not one**, which is worth
correcting rather than quietly dropping, because the size of that family is the
load-bearing quantity in this diagnosis. It was repaired by *source inspection*
(`text.find("\nmod tests {")` against the anchor's own offset, plus a path check), that
guard's body contains no regular expression and reads no command output, and structured
output would not have prevented it. It belongs with findings 32 and 33 below, in the group
this section says the rewrite will **not** fix — so an author scoping the rewrite off the
paragraph above scopes one item too wide.

**The repair has two halves and neither is optional.** Take clauses 1 to 3 from
structured output — `cargo test --message-format=json`, or `cargo nextest` — so the event,
the test's name and the panic's `file:line` are *fields*. And keep a **negative
self-test**, because the first half is still an enumeration: PR 33b's two neutral controls
begin this and do not finish it, being source edits that must leave a test green. The
review extended them by stubbing the verdict channel stuck at failure, at which point
both breaking mutations still reported a catch and both controls failed — a defect no
number of breaking mutations can see.

**The exit criteria, recorded so that nobody re-derives them.** Exhausted means an
adversarial pass that lands nothing in the scraping family *and* a negative self-test in
place; wrong beyond repair means one further defect in that family, in which case the
answer is the rewrite and not a twelfth regex. As a datum against both: two review rounds
attacked that family five times and landed **zero**, and landed two outside it. Scope the
rewrite to clauses 1 to 3 and do not expect it to fix either of those two.

**The two open defects, with their measurements, because they are cheap and specific.**

- **A gate refusal mid-run leaves the tree mutated.** The thermal gate raises, the test
  runner calls it, and the apply/run/restore triple has no `try/finally`, so an edit
  outlives the process — measured, `M exeviz-render/src/field/sky.rs` carrying
  `side: 1_u64 << order.min(63)`. It is loud and self-limiting, because the next run's
  tree-wide precondition refuses and names the file. Four lines: `try/finally`.
- **The harness cannot tell that the assertion which fired is the one the mutation was
  aimed at.** `to_disc` scaled in `y` and *labelled* a stage-3 wiring mutation reports a
  catch on `t=0 escapes the disc`, while the wiring the named test defends is provably
  untouched — both sides of its assertions call the same mutated function and still agree.
  Every scraped clause was scraped correctly, so structured output does not fix this; it
  is clause 4. The fix is a declared expected panic site compared against the `file:line`
  the JSON format hands over, so it belongs *with* the rewrite. §11.8.1 rule 2 already
  carries the human half of the same discipline.

**Where the artefacts are, and what a clone gets.** The harness and its logs are in the
author's scratch directory and the review's attack copies are under `.design2/`; **both
are per-machine, and `.design2/` is excluded by `.git/info/exclude`, which is per-clone.**
What survives a fresh clone is this subsection and the mutation citations in the doc
comments themselves — which is the point of writing the numbers into the tests rather than
into a report. A future author who wants the program should ask for it before assuming a
checkout contains it.

**This is PR 33c's cost, not a standing tax**, and it is not a blocker on PR 33b for a
reason worth stating: the harness is not evidence for anything that PR's release rests on.
Neutrality there stands on five independent instruments — `full_pixel_goldens_match`, the
cross-process sweep, a bit-comparison against the pre-promotion source, the recorded
vector's provenance and a prototype's sixty-six digests — and the harness's only product
is the citations, whose load-bearing ones were re-derived by hand. **A defect in how an
instrument will behave on a future run cannot retroactively weaken a number already
checked another way.** It gets no row in rule 1's table for the same reason: nothing here
falsifies a claim this document made, and the table counts falsified claims about the
artifact under design rather than disclosed limits of the apparatus.

*(One datum on the shape of the family, since it argues against reading it as one
program's flaw: the review's own board wrapper reported a gate refusal eight times and
exited 0 having run nothing, on a bad `sed`. That is the **twelfth** instrument defect
recorded in this PR and the first belonging to a reviewer rather than to an author — ten
in the harness, one in a driver script, one in the review's own wrapper; the count above
is of the harness alone and this one is not in it. A wrapper that reports success it did
not earn is a genre, not a bug.)*

> **Discharged by PR 33c, before the plate it was needed for, and the rewrite found a
> thirteenth defect in itself on its first run.**
>
> **The four clauses now come from four different structured fields, and the program is
> specified here rather than committed** — the decision above is unchanged, and this
> paragraph is what a clone gets instead. The harness builds with
> `cargo test --locked -p <package> <target> --no-run --message-format=json`, so a compile
> error is a `compiler-message` record with `level == "error"` and a build that produced no
> test binary has **no `executable` field to run**: a mutation that does not compile cannot
> be scored as a catch by construction rather than by a regex that looks for
> `running N tests`. It then runs the binary itself under libtest's own JSON
> (`--format json -Z unstable-options`, reachable on a stable toolchain with
> `RUSTC_BOOTSTRAP=1` at **run** time — the gate is libtest's, not rustc's, so nothing is
> compiled with an unstable flag and the board's build cache is untouched). Clause 1 is
> then `{"type": "suite", "event": "started", "test_count": 1}` beside a `{"type": "test",
> "name": …}` record whose name is compared for equality against a full module path
> resolved from `--list --format json` and selected with `--exact`; clause 2 is that
> record's `event` field; clause 3 is a `panicked at` location inside that record's own
> `stdout` field. The suite record's `passed`/`failed` counts are compared against the
> per-test record, because two structured fields agreeing is the cheapest available check
> that the channel is not stuck.
>
> **Clause 4 is finding 33's fix and it is a declared expected panic site.** Every breaking
> mutation names the assertion it expects to fire, as a file plus a substring of that
> assertion's own source — a bare `file:line` would rot on the next edit — and the harness
> resolves the anchor to a line and compares it against the `file:line` libtest handed
> over. `to_disc` scaled in `y` and labelled a stage-3 wiring mutation now reports
> `WRONG SITE` instead of a catch on `t=0 escapes the disc`.
>
> **Finding 32's fix is a `try/finally` around apply → run → restore and a second one
> around the whole run**, so a gate refusal, any other raise, or an interrupt cannot leave
> the tree mutated.
>
> **The negative self-test the second half asked for is sixteen canned cases and two stub
> modes, and it runs before every real run.** The cases drive the judgement over
> hand-written structured output — one per defect family, including all ten of the ones
> above — and each declares the verdict the harness is *required* to reach: a catch at the
> declared site, a panic at another assertion **in the same test**, a non-compiling
> mutation, a filter that selects nothing, a substring match on another test, an
> `#[ignore]`d test, a mutated tree that passed, a failure with no panic in it, a binary
> that emitted no suite record, a per-test record disagreeing with the suite's counts, a
> breaking mutation with no declared site, a panic in another file, and the review's own
> attack from both sides — a verdict channel stuck at failure and one stuck at pass. The two
> stub modes (`--stub-verdict=failed` and `--stub-verdict=passed`) run the **whole**
> pipeline against those channels with the build and the binary stubbed, so every anchor is
> applied to the real tree and restored, and the pass condition is that the run **fails**.
> It does, in both directions — and the honest half is that the *site* check does not catch
> a stuck-at-failure channel that knows the declared site, which is why PR 33b's two
> neutral controls stay in the list: they are the only rows that fail there.
>
> **Proved by re-running PR 33b's twenty-one mutations and two controls under the rewrite:
> 21 caught, 2 neutral controls green, no problems, in 10m49s** on the documented box, with
> every quoted message reproducing the citation in the test that carries it. That is also a
> second measurement of those citations, which is the cheapest use a rewritten instrument
> can be put to.
>
> **The thirteenth defect is the site check's own and it is the two-spellings hazard
> again.** The first run resolved each declared site against the *pristine* file and
> compared it against a panic reported in the *mutated* one, so every mutation whose edit
> was not line-for-line the same length reported `WRONG SITE` off by exactly the edit's line
> delta — eight of twenty-one, at −4 to +3 lines — while the thirteen whose edits happened
> to preserve the line count passed. Two coordinate systems for one file, kept in step by
> nothing, inside the clause built to check that two things are the same one. The anchor is
> now resolved in the tree that panicked. **A guard's first run is a measurement of the
> guard**, and this one cost four minutes because the eight failures were a legible
> pattern rather than a wrong answer.

> **And the debt PR 33c leaves in turn, which is about the *citations* rather than about
> the harness.** Rule 1 requires a failing message to be quoted in a doc comment, and
> nothing in a compiler binds that quotation to a run: prose compiles under every
> mutation. **Thirteen citations on this plate were found to be predicted rather than
> measured, across four passes** — seven quoting a number no run printed, five where rule 1
> required a citation and none existed, and one two-digit misquote the checking instrument
> could not see. A reader found the first twelve; the thirteenth was found by measuring the
> instrument's own hole. That is a rate rather than a set of accidents, and the reason is
> structural: **a citation is prose, and the tree had no mechanism that could fail because
> of prose.**
>
> **It has one now, and it is a stamp rather than a run** — §11.3's `pixels.txt` mechanism
> and §11.11's `flatness.txt` mechanism, applied to comments. Three artefacts are committed
> under `exeviz-render/tests/citations/`: `harness.log`, one frozen clean run of the harness
> verbatim; `check-citations.py`, the instrument that compares every row's printed message
> with the citation at its own site in both directions; and `stamp.txt`, carrying
> `# checked at rows R citations C digest D` over **the log's per-row messages, every
> citation span at every declared site in the tree, both counts, and `check-citations.py`'s
> own text**. `exeviz-render/tests/citations.rs` recomputes that digest on every
> `cargo test`, and a second test proves the digest moves when a message is edited, a span is
> edited, a row or a span is dropped, the order changes, or **the checker itself is edited**.
> The instrument was added to the preimage by pass 5, which measured why: reverting finding
> 48's repair inside the committed `check-citations.py` — putting `"instead of"` back into
> its retraction markers — recomputed the digest to the *same* value and left every board leg
> green, so the board said "checked" of a checker that had stopped checking. A check is a
> claim about a checker, and the digest now covers both. So editing a citation's prose without re-running the
> checker fails the board, and so does advancing the stamp by hand. Re-stamping is an
> `#[ignore]`d `regenerate_*` test, manual-only for the reason §11.4's inventory rule asks
> for: a CI job that re-stamped would advance the stamp over whatever the tree happened to
> say, which is the one thing it exists to prevent.
>
> **What the stamp is not.** It is not a proof that a citation is correct — it records that
> the citations and one archived run were last checked *together*, and fails when they part.
> The checking is the Python's, and keeping the frozen log from going stale is an obligation
> on §11.4's `needs-full-set` condition (nightly, release tags, `workflow_dispatch`, a
> version bump): **re-run the harness, re-run the checker, re-cut the log, re-stamp.** That
> leg cannot run in CI as things stand, because the harness is the untracked apparatus this
> subsection decided it should be; it is a maintainer's obligation, recorded here, and the
> stamp is what makes a skipped one visible — the tree's citations and the log stop agreeing
> as soon as either moves.
>
> **And what it does not reach, each measured by perturbing it rather than argued.** A
> citation at a site **no row declares** is invisible to it: the stamp finds the sites it
> reads by enumerating the frozen log's rows, so a `Mutation:` span added to a test no
> mutation targets left the digest exactly where it was. A **two-digit** count edited inside
> a citation *does* move the digest — every span edit does — which forces the check to be
> re-run, and the checker then says nothing about it, so the stamp cannot lend the checker
> sight it does not have (debt 2). And a **subset** log read without the untracked harness
> looks complete, because the log is then its own declaration list; that is safe to judge
> for misquotes — measured at **0** on an eight-row run, because every `Mutation:` span names
> its row and a span naming an absent row is skipped rather than attributed to a stranger —
> but "rows missing: 0" from that copy is not a statement that the harness ran clean.
>
> **One repair belongs here rather than in the debts, because it was live in the committed
> artefact.** Finding 51's guard demotes the misquote section on a subset log, and the copy
> without the harness read this run's four `neutral ok` controls as declared rows with no
> catch — so a *complete* 62-row log set that guard, and the review's own attack A came back
> as `QUESTION C10: 0.9999` with exit **0**. The one section that is a verdict had been
> switched off, in the copy that is the merge condition's artefact, by the fix for finding 51.
> Neutral controls are now set aside as `mutate.py`'s own list already sets them aside, and
> the attack is `MISQUOTE C10: 0.9999`, exit 1. **The retraction label is also now counted**:
> section E's size is compared against `EXPECTED_RETRACTIONS` in the committed script, because
> the label's other half — "its sentence names what supersedes it" — accepts any adjacent
> sentence naming any row, and this plate's convention supplies one beside nearly every
> citation. Measured: an invented retraction with nothing superseding it, and an honest one
> naming its successor, produced **byte-identical** output. Narrowing that half to the span's
> own sentence is not available, because all five real retractions in this tree name their
> successor in the *previous* sentence.
>
> **Three debts, each measured rather than estimated.**
>
> 1. **Citations are typed, not generated.** The end state is a citation pasted from its own
>    row by a tool. It is not taken here because it needs decisions this PR should not make
>    alone — where the generated text lives, how a human edits the prose around it, and what
>    happens when the tree and the log disagree at review time.
> 2. **The checker cannot see a number below its measurement threshold, and the threshold is
>    only half of why.** `NUMBER` matches two-or-more-decimal figures, three-or-more-digit
>    integers and exponent form, so a two-digit count is invisible; and the comparison is a
>    *substring* test, under which `44` is found inside `262144`. Measured: lowering the
>    threshold alone changes nothing at all, and lowering it **and** comparing numbers as
>    tokens catches the review's attack (`44 of 262144` where the run printed `12 of`) with
>    **no false positive on this plate**. **Three** corrections to that sentence, from pass 5
>    — *pass 5 wrote "two" above three of them, and pass 6 corrected the count; the third is
>    the one that matters most, since it is the sentence's own verdict rather than its
>    arithmetic.*
>    Its arithmetic does not close — one flag plus two is three, not four — and `star 47` is
>    not a live misquote in this tree: `e61739f` repaired it, in the commit before the one
>    that wrote the sentence, and the citation there now reads `star 0 is brighter than
>    star 1` with `star 47` retracted beside it. Re-measured at HEAD by a straightforward
>    widening, the count is **six flags**, four of them PR 33b's rows and two on `A5`, and
>    the widening **did not catch the review's attack**: at two digits the exemption for
>    numbers a mutation's own edit names — which has to exist, because a citation may quote
>    `5.00 → 2.40` — has `44` in it, along with `10`–`21`, `33`, `38`, `42`, `43` and `63`,
>    partly from row labels and partly because `\b44\b` matches inside `0.44`. So the debt
>    stands and its price does not: closing it needs the threshold lowered, the comparison
>    made token-wise, **and** the edit exemption narrowed to the row's own edit *values*.
>    "One line and a comparison rewrite" is an estimate no measurement supports, which is
>    rule 1's own clause about instruments applied to this one.
> 3. **The row-naming rule is enforced in this plate only.** Every `Mutation:` span here
>    names the row it was copied from — `` `…the message…` (`E7`) `` — which is what lets the
>    checker enumerate citations rather than only rows. The harness also covers PR 33b's
>    twenty-one rows, whose citations live in `field/sky.rs` and the orrery's tests: **seven**
>    spans there name no row, and one of them cites a `FOLD_ORDER` → 6 mutation the harness
>    does not declare at all. *Eleven was this section's own figure and it was the
>    instrument's over-count, corrected in pass 5: the checker re-read a site's comments once
>    per row declaring it, so one unnamed span in a test named by three rows was three
>    entries, and the eleventh entry was not a naming complaint at all. Seven distinct spans,
>    in eight reported entries.* Retro-fitting a convention into two other plates' files is not
>    this PR's to do; the checker reports them in a section of their own and they are owed by
>    whichever PR next touches those tests.
>
> **None of this gets a row in rule 1's table**, for the reason this subsection already
> gives above: the table counts falsified claims about the artifact under design, not
> disclosed limits of the apparatus. The thirteen citation defects are defects in *this
> plate's evidence*, each repaired where it was found and each now quoted from the run that
> produced it; the instrument's holes are debt, and this is where they are written down.
> **Pass 5 asked the question again of its own corrections above, and pass 6 of its own** —
> the seven-against-eleven count, debt 2's arithmetic, its stale `star 47`, and the widening
> that does not catch the attack the same sentence says it catches. **That is four and pass 5
> called it three**, counting the three it had listed and not the verdict it had overturned in
> the same paragraph; pass 6's own additions are debt 2's "two corrections" over a list of
> three and this sentence. All of them reach the same answer for the same reason: they are
> figures this subsection reports *about the apparatus*, several of them the apparatus's own
> count of itself, and none is a claim about the astrograph — so **rule 1's table stands at 38
> rows**, with its four totals and its group count of sixteen unmoved. A reviewer is entitled
> to disagree, and the place to say so is a row.
>
> What does move is the count of the class. **Thirteen citations on this plate** — that figure
> is unchanged, and pass 6 swept it into the five places `e61739f` left at twelve, which were
> `tests/citations.rs` (three), `check-citations.py` and `stamp.txt`: the commit that found the
> thirteenth moved no count, which is row 35's parenthetical exactly, and one `grep` finds
> them. **And four occurrences outside this plate, up from the two recorded here in pass 5:**
> a digest typed into a commit message (`36aff0c` corrects it); `B1` copied from a review note
> into a script docstring where the run says row `10` (`e0ed006` corrects it); `e0ed006`'s own
> message reporting attack B2 as "two misquotes" where the run it quotes prints `MISQUOTES: 3`
> — `8888`, `4444` and `1.0e9`, the third read past by the filter the author was looking
> through rather than off the summary line beneath it; and the sharpest of them, a
> `# Mutations` bullet in `tests/citations.rs` claiming the stamp fails with *"counts 214
> citation spans and this tree has 215"*, a message no run has printed — the leg was committed
> at 411 and has read 413 since `e61739f`, and one bullet stood for two counts with two
> different messages. **The last is the only one of the four that was a doc comment in the
> committed tree**, which is what rule 1's first clause governs, and the stamp built in this
> subsection could not see it: `tests/citations.rs` is not a declared site, so its own
> citations lie outside the set the stamp reads. Three of the four were caught by an
> instrument, and the fourth by pointing this subsection's own stamp at itself, which is the
> only part of this that is new — and the standing lesson is that an instrument's own prose is
> the one place it does not look. **The running total of the class is therefore seventeen:
> thirteen on the plate and four outside it**, and it is written as a sum rather than as an
> ordinal because pass 6's own first commit called its find "the fourteenth", which is
> `e61739f`'s number — an ordinal read off the last one recorded here instead of counted, in
> the sentence repairing a miscount, and the fifth thing in this subsection to be corrected
> for exactly that.

### 11.9 CI golden/version rule, and what it costs at thirteen plates

A CI script enforces golden↔version coupling in both directions, with an ownership rule that accounts for upstream inputs.

**Feature goldens** may change only alongside an `ANALYSIS_VERSION` or `FEATURES_FORMAT_VERSION` bump in the same change (a `NORMALIZATION_VERSION` bump always entails an `ANALYSIS_VERSION` bump, since `Identity` is analysis output).

**Pixel goldens** (§11.3) may change only alongside one of: the owning plate's `PLATE_VERSION` bump; a `FOUNDATION_VERSION` bump; an upstream `ANALYSIS_VERSION`/`NORMALIZATION_VERSION` bump; **or a `SCORE_VERSION` bump, which may move the score plate's pixel goldens and no other plate's**. The upstream escapes are necessary, not lenient — any fingerprint movement reseeds every layer (§6.1), so such a bump necessarily moves every plate's pixels with no plate having changed. The `SCORE_VERSION` clause has the same shape, and its restriction is the useful half: a change to the musical model must move exactly one plate's pictures, and if it moves another's then something that is not the model has changed. Without the clause a `SCORE_VERSION`-only bump would be unmergeable — a planned and expected event, since Open Questions 3 and 4 both entail one and §13.10 lists four more — for exactly the reason `FEATURES_FORMAT_VERSION` was before the golden split.

**Provenance goldens** may change alongside *any* stamped constant, `FEATURES_FORMAT_VERSION` included. This is the row that deadlocked before the golden was split: `exeviz:features_format_version` is `tEXt` key 4, so a schema-shape bump necessarily changes every encoded PNG, while the rule forbade image goldens from changing without an `ANALYSIS_VERSION` bump — which made §12.4's own sanctioned mitigation (short serde field names) unmergeable. With pixels and provenance hashed separately, a pure shape bump touches every provenance golden and **no** pixel golden, which is exactly what happened to the pictures.

The inverse (staleness) rule, per constant: a `PLATE_VERSION` bump with that plate's pixel goldens untouched is stale; a `FOUNDATION_VERSION` bump with *any* pixel golden untouched is stale; an `ANALYSIS_VERSION` or `NORMALIZATION_VERSION` bump with feature goldens untouched is stale, and so is one with any pixel golden untouched — **with one exemption, for the case the rule's own justification does not cover.** "Any fingerprint movement reseeds every layer" is true of a bump that moves identity and of one that moves a value a plate draws; it is false of an **additive** analysis change. PR 12 is the first: `bytes.value_curve` (§3.4.1) is a field no plate reads until PR 13, so `ANALYSIS_VERSION` 5 → 6 moved every feature golden and, measured by regenerating all thirty, not one pixel. Rule 4 as first written made that unmergeable for telling the truth — the same shape of deadlock `FEATURES_FORMAT_VERSION` was in before the golden split. So an **`ANALYSIS_VERSION`-only** bump (`NORMALIZATION_VERSION` unchanged, hence no fingerprint movement) may leave pixel goldens untouched when the pixel table carries a regeneration stamp for the current constants (§11.3). The stamp is a claim; two other things make it evidence: its digest covers the constants *and* every row, so it cannot be advanced by editing the line, and the full-set CI leg re-renders every committed row on exactly the bumps this exempts. A `NORMALIZATION_VERSION` bump keeps the absolute form; a `FEATURES_FORMAT_VERSION`-only bump requires touched feature **and provenance** goldens and must leave every pixel golden untouched — the strongest form of the rule, since it asserts that a shape change moved no pixel; a `SCORE_VERSION` bump with the score artifacts or the score plate's pixel goldens untouched is stale, **and one with any *other* plate's pixel goldens touched is a bug rather than a staleness failure** — it means something outside the musical model moved.

**What a shared-infrastructure change costs, honestly.** Before `FOUNDATION_VERSION` existed the answer was "thirteen `PLATE_VERSION` bumps in one commit, twelve of them lying about what changed". With it:

Counts are computed from §11.3's policy — 11 pixel goldens per plate (10 code-bearing fixtures at 512² plus one at 2048²), 143 across the thirteen, 2 provenance goldens per plate — not from the two-plate world an earlier draft of this table was written in. **They are a policy and the committed tables are larger**, which nobody had counted until PR 33b was told to satisfy a per-plate figure quoted from here (§11.8.1 rule 1's row 31): at thirteen plates `pixels.txt` holds **163** rows against 143 and `provenance.txt` **31** against 26 — 152 against 132 and 29 against 24 at twelve, before PR 33c added the astrograph's policy-exact 11 and 2 — the balance being the tapestry's own nineteen-fixture sweep, §12.3's one cap-size witness and the three plates with a distinct `exeviz:caps` value. **That is the recount §7.16.1's own amendment called debt against this table**, and it is discharged here: the gaps of 20 and 5 are the same gaps, because the thirteenth plate is none of the three things that widen them. The figures below are left as the policy's, because what they price is the *rule* rather than today's table; a plate reading off its own obligation should count the table:

| change | version events | goldens regenerated | wall clock |
|---|---|---|---|
| one plate's own code | 1 `PLATE_VERSION` | that plate's **11** pixel + 2 provenance | seconds, or ~1 min for a `Slow` plate |
| a glyph in the stroke font | 1 `FOUNDATION_VERSION` | **all 143** pixel + 26 provenance | ~11 min |
| the gamut mapper, the PNG encoder settings, `AddressMap`, the seeding helpers, anything in `field/` or `tone/` — including `field::sky`, in the tree since PR 33b | 1 `FOUNDATION_VERSION` | **all 143** pixel + 26 provenance | ~11 min |
| a classifier tweak, a discovery seed, a budget | `ANALYSIS_VERSION` (+ `NORMALIZATION_VERSION` if identity moves) | every feature golden **and all 143** pixel goldens, because the fingerprint reseeds every layer | ~10 min plus analysis |
| the musical model | `SCORE_VERSION` | every score artifact (JSON, MIDI, WAV hash, the score plate's 11 pixel goldens) | ~2 min |
| a schema shape change alone | `FEATURES_FORMAT_VERSION` | feature goldens + **26 provenance**, and **zero** pixel goldens | seconds |

The middle rows are the ones to feel the weight of: **a one-line change to shared render code regenerates all 143 pixel goldens**, about eleven minutes of wall clock and a diff no reviewer can eyeball — which is what §11.11's regression gate is for. That is correct — the pixels really did all move — and it is the strongest argument for the §7.2.6 boundary being drawn where it is. Foundation code should be numerics that are *right*, not art that is *tuned*; anything that will be adjusted by eye belongs in a plate, where adjusting it costs eleven goldens rather than a hundred and forty-three. It is also why the foundation PR lands first and why `field/`/`tone/` extraction happens once, before the plates, rather than opportunistically as each plate merges.

CI builds and tests `--locked` throughout.

### 11.10 Exit-code pinning

Integration test running canned invocations for every **process-reachable** row of the §8.3 table — 0, 2, 3, 5 **and 6** — asserting exact codes. Row 6 is reached exactly as §13.8 describes: `exeviz verify` over a page and a MIDI file written from two different treatments, which the score harness already produces. It is in the list because it is the row most likely to be mistaken for an error by a caller and the newest, so a future refactor that folded it into row 3 would be caught here; the guard for the clap `try_parse` remap. Row 4 (internal invariant panic) is unreachable by any canned invocation in a correct build *by definition* — that is what the row means — so it is pinned differently: a unit test on the error-to-exit-code mapping function asserts that the invariant-panic error variant maps to 4. No test-only panic backdoor is compiled into the shipping binary; determinism discipline forbids ambient triggers, and a unit test on the mapping gives the same regression protection.

### 11.11 The flatness gate

The measurement that diagnosed the rejected tapestry, promoted to a **per-plate regression test**. Its
job is to notice that a plate got flatter, not to decide whether a plate is good.

#### 11.11.1 The metric, defined exactly

A normative test cannot leave its own inputs to convention — measured on one tapestry render, the
median block σ is 10.06 with Rec.709 luma on sRGB codes, 10.27 with mean-RGB, 10.71 with L*×2.55 and
**5.59 with linear-light Y×255**, so an unstated convention flips the verdict against any threshold
near 6. Therefore:

- **Luminance:** `Y = 0.2126·R + 0.7152·G + 0.0722·B`, on **0–255 sRGB codes**, no linearisation. (This
  is the convention that reproduces the published tapestry figures; linear-light is a defensible
  choice and a different test.)
- **Content region:** for `FurnitureMode::Band`, the plate's content rectangle above the band
  (§7.3.1); for `Integral` and `None`, the full canvas inset by 1.5% on each edge. Every plate already
  computes a content rectangle in `canvas.rs` (§7.2.6) and the harness reads it from there rather than
  re-deriving it.
- **Blocks:** edge `b = max(4, round(16 × size/2048))` — 16 px at the reference canvas, 4 px at 512² —
  with the grid origin at the content region's **top-left** and any partial trailing row or column
  **discarded**.
- **Statistics:** `M` = median over blocks of the block's population standard deviation of `Y`;
  `F` = percentage of blocks with σ < 4.
- The measurement ships as a **shared test helper**, not as prose, and the helper is what every plate's
  harness row calls. §11.11.5's second instrument — `ink%` and `depth`, measured against the plate's
  own `Plate::ground` — ships in the same module, over the same luminance convention and the same
  per-`FurnitureMode` content rectangle, and is frozen in the same table.

#### 11.11.2 What the twelve actually measure

Every figure below is measured on the shipped 2048² prototype renders with the metric above. The
`tapestry v1` row is the **rejected** plate, included because it is the only reference point for what
failure looked like.

| plate | `ls` M / F% | `kernel32` M / F% | `bat` M / F% |
|---|---|---|---|
| girih | 56.05 / 27.4 | 52.73 / 29.5 | 69.22 / 25.6 |
| loom | 40.56 / 0.0 | 50.67 / 0.0 | 49.06 / 0.0 |
| manuscript | 34.90 / 24.2 | 36.75 / 21.3 | 33.80 / 21.4 |
| interference | 25.82 / 2.9 | 24.76 / 4.4 | 25.66 / 2.3 |
| tapestry (v2) | 10.16 / 6.7 | 18.83 / 5.5 | 18.65 / 1.8 |
| marbling | 10.51 / 26.0 | 15.80 / 19.7 | 14.41 / 24.6 |
| sediment | 12.28 / 21.5 | 11.54 / 29.6 | 12.30 / 17.1 |
| orrery | 6.05 / 43.8 | 7.13 / 43.5 | 8.66 / 43.0 |
| cartography | 1.42 / 59.5 | 3.16 / 52.5 | 1.78 / 57.8 |
| score | 0.85 / 51.8 | 0.87 / 50.7 | 0.89 / 50.3 |
| specimen | 0.62 / 62.6 | 0.61 / 67.0 | 0.63 / 60.3 |
| murmuration | 0.09 / 90.9 | 0.10 / 74.0 | 0.10 / 81.5 |
| **tapestry v1 (rejected)** | **1.96 / 61.2** | **0.00 / 68.3** | **1.40 / 57.2** |

Two caveats on how to read the table. It is measured on **full-bleed prototype renders**, so every row
used the `Integral`/`None` content region (§11.11.1); a plate whose shipped `FurnitureMode` differs
freezes against a slightly different rectangle — measured, the tapestry gives 10.16 under the 1.5%
inset and 10.24 under its `Band` square, which is the size of discrepancy to expect and not to
investigate. And the `tapestry v1` row is measured under the `Band` rule, because those renders were
made with furniture on; the first two figures reproduce `PROTO-12.md`'s published v1 numbers exactly,
which is a useful independent check that §11.11.1's content-region rule recovers the historical
measurement.

A third caveat, added once a plate actually shipped: **these are the prototypes' numbers, not the
merged plates'.** (Manuscript is the closest of the merged plates to its own prototype row —
33.661 / 24.23, 36.162 / 21.17 and 32.441 / 19.91 against 34.90 / 24.2, 36.75 / 21.3 and
33.80 / 21.4 — which is a fact about how little ink its eight departures move rather than about
the port being more faithful than the others.) The tapestry is the first to land and it measures 13.38 / 9.7, 20.99 / 8.8 and
17.78 / 7.9 — median σ up and flat fraction up against its own prototype row, both for the one
reason §7.3.9 records: `bytes.value_curve` replaced a content-independent alignment ripple, which
lifts texture where the bytes move and drops it where they do not. Expect a merged plate to sit
near its prototype row and to say why when it does not; the row is a reference point, not a target.

The thirteenth plate has no row here yet, and the reason is worth stating precisely because an earlier draft of this line got it wrong in a way that mattered. It is **not** that no prototype exists: `astrograph` is the orrery's projection in another medium, the orrery is shipped and renders in about three seconds, and §7.16.7 requires PR 33 to begin by rendering the thing. It is that the prototype has not been drawn *yet*, so there is no row to publish; when it is, the row is cut from it like every other row in this table, and it has an unusually good reference point beside it — the orrery's own 6.05 / 7.13 / 8.66, on the same projection and the same stars.

The distribution spans nearly three orders of magnitude, and the rejected plate sits in the middle of
it: `tapestry v1` on `ls` (1.96) scores *above* cartography (1.42) and an order of magnitude above
murmuration (0.09). There is no horizontal line through this table.

#### 11.11.3 Why no bar exists, under six statistics and a control

The obvious repair is to measure only where the plate drew — bare ground should not count against a
plate whose ground is meant to be bare. Six statistics were measured across all fifteen renders (the
twelve plates × three subjects, plus the three rejected v1 renders), and the question each must answer
is the one a gate actually asks: **is the minimum over the twelve shipping plates above the minimum
over the rejected plate?** A bar fires per fixture, so a plate is caught when *any* subject falls below
it; comparing the rejected plate's best subject against the shipping set's worst is the wrong test, and
an earlier draft of this section made exactly that mistake.

| statistic | rejected v1 (`ls`/`k32`/`bat`) | worst shipping plate | separates? |
|---|---|---|---|
| plain median block σ | 1.96 / 0.00 / 1.40 | murmuration 0.09 / 0.10 / 0.10 | **no** |
| ink = block mean vs exact modal ground, ≥ 2 codes | 5.87 / 11.41 / 6.63 | murmuration 0.09 | **no** |
| ink = ≥ 50% of a block's pixels ≥ 2 codes from ground | 5.39 / 11.40 / 6.56 | specimen 0.60; murmuration 0.09 | **no** |
| ink = per-block 95th-percentile ground | 5.87 / 15.29 / 7.86 | orrery 6.05 | **no**, by a 3% margin |
| % pixels within ±1 code of the modal colour | 25.4 / 57.0 / 27.6 | **score 67.1 / 67.1 / 67.4** | **no — worse than v1** |
| % blocks with σ < 1 | 24.9 / 66.8 / 43.4 | **murmuration 90.2 / 72.8 / 80.7** | **no — worse than v1** |

The last two are the interesting ones, because they were chosen to target v1's *specific* pathology —
a large area of one exact colour — and they fail hardest: the score page's cream is a single flat
colour over 67% of the sheet against v1-`kernel32`'s 57% void, and murmuration's sky is 90% dead blocks
against v1's 25–67%. The fourth definition is circular besides ("the block contains a pixel far from
its own 95th percentile" excludes flat drawn fields by construction, which is the defect being hunted),
so even its 3% margin is not a margin in a useful sense.

**The decisive control** is `12-tapestry-kernel32-int1-flat-class.png` — v1's colour model on v2's
geometry, i.e. a flat plate *without* the void, which is what the next rejected plate would look like.
It scores 0.33 plain median σ, 0.37 inked, 22.0% modal colour and 87.7% dead blocks: **statistically
indistinguishable from murmuration and the score page on every one of the six.** A plate that would be
rejected on sight today is, to every statistic tried, the same object as two plates that shipped.

The conclusion is worth stating plainly because it is the reason this section is short: **the v1
tapestry was not rejected for being statistically flat.** It was rejected for being flat *where it
claimed to be showing data* — 57% of the `kernel32` canvas was a dead void produced by a geometry bug
(§7.3.1), and the rest was pastel blocks standing for byte classes with nothing inside them. A
statistic cannot see the claim. A gate that could would need the plate to declare which pixels are
marks and what each mark asserts, and that is a design review, not a test.

#### 11.11.4 The gate as shipped

1. **Every plate freezes `(M, F)` per fast-set fixture** at merge, from its own first 512² golden
   render, committed next to the goldens as a small table the harness reads. The document does not
   carry those thirteen × four numbers, because they do not exist until the plates merge and a
   design document that copied them would go stale on the first re-freeze; what it carries is
   §11.11.2's 2048² prototype measurements, which are the reference the frozen values should be
   recognisably close to.
2. **CI fails** when a later run moves `M` down by more than **25% relative** or moves `F` up by more
   than **10 absolute points** against the frozen pair. Both directions of *large* movement are
   reported; only the flattening direction fails.
3. **Re-freezing is a version event**: a `PLATE_VERSION` bump re-freezes that plate's pairs, a
   `FOUNDATION_VERSION` bump may re-freeze all of them, and the re-freeze diff is part of the review.
   `scripts/golden-version-rule.sh`'s rule 2c enforces it, over **all four** frozen numbers per row
   — §11.11.1's `(M, F)` and §11.11.5's `(ink%, depth)`, compared separately, because the second
   pair is a difference against `Plate::ground` and no pixel golden hashes a ground.
4. **There is no cross-plate floor**, for the reason in §11.11.3, and no plate is exempt from the
   regression check. "Not exempt" is checked twice over, because the harness can only see half of
   it: it refuses a plate whose every frozen row is *arithmetically* inert (`M = 0`, or `F ≥ 90`
   so the +10 check is past 100), and §11.11.5's per-plate blank-ground control is what asks the
   other half — whether any render of the plate can reach the row at all.

What this buys, concretely: a `FOUNDATION_VERSION` change legitimately regenerates ~143 goldens
(§11.9) and no reviewer can eyeball 143 images. The gate turns "did any plate get flatter when we
unified the value noise" into thirteen numbers and a pass/fail — which is the single most likely way a
good plate silently degrades, and the reason the gate is worth keeping even though it cannot enforce
quality. It would also have caught the specific regression it was born from: the rejected
tapestry scores 1.70 against the shipped plate's 10.16, an 83% drop in `M` and a 60-point rise in `F`,
against tolerances of 25% and 10 points.

What it does not buy, stated so nobody relies on it: **it cannot stop a new plate from being flat**,
because a new plate freezes whatever it measures. The mechanism against that is the table in §11.11.2
— a plate arriving at 0.6 sits in the review next to eleven others, and its author has to say why.
That is a review aid, not a gate, and calling it one would be the same mistake as before.

#### 11.11.5 The blank-ground control, and why a frozen pair needs one

The gate freezes two numbers per plate per fixture and fails when they move the
wrong way. It cannot say, on its own, **which layer of the picture those two
numbers are describing** — and on a plate whose ground carries a texture, the
answer can be "the ground". PR 17 is the worked example and the reason this
subsection exists.

Measured at 512² on the fast set, one constant at a time: with `PAPER_GRAIN`
set to 0 and everything else shipped, the specimen plate's `M` falls **96.1%,
93.1%, 77.1% and 97.3%** on the four frozen fixtures while `F` moves by
**+0.03, +0.02, +0.13 and +0.07** points. `M` on that plate is the paper. And
the paper is exactly what §7.2.1 corollary 1 **exempts** as ground texture — a
mark family that carries no spatial claim — so the gate was watching the one
layer the honesty rule says is not evidence. The consequence, measured by
mutation against the frozen pairs: dropping a limb passes, thinning every
filament below the prototype's pen passes, deleting every terminal head passes,
and deleting the whole organism fails on one row of four.

**The control.** A plate renders its own **ground** — everything the binary
decides suppressed, the fixed-population furniture kept — and the frozen pair
is checked against it under the gate's own rule (§11.11.4: `M` down 25%
relative, or `F` up 10 absolute). A frozen row that a blank sheet of the
plate's own paper does not trip is a row that cannot notice the drawing. This
is §11.8.1 rule 6 applied to the gate rather than to a plate: *a statistic that
is satisfied by the ground is not measuring the ink.*

**The obligation, and why it is a method and not a sentence.** Per plate:
**at least one frozen row must be distinguished from the plate's own ground**,
and the control reports the verdict for every row so the ones that are not are
visible. An obligation recorded only in prose is an obligation that will be
missed — the sixth plate is written after the sentence is filed, by someone who
has not read it, which is precisely how §11.4's fourth leg shipped without a
runner. So it is enumerated twice, and neither place is a list anybody has to
remember to append to:

1. **`Plate::ground` is a required trait method with no default.** A plate does
   not compile until it answers. Deleting it from one plate's impl gives
   `error[E0046]: not all trait items implemented, missing: ground`, naming the
   plate and the trait line — the enumeration is the compiler's. There is
   deliberately no `GROUNDS: &[(&str, fn(..))]` table beside the harness,
   because a second list is a second place to forget a plate.
2. **`every_plate_is_distinguished_from_its_own_ground`** (the golden harness)
   walks the registry and asks whether the answer is any *good*: that the
   ground is not the plate's own render — a control that is the thing it
   controls proves nothing — and that at least one frozen row tells the two
   apart under §11.11.4's rule. Both assertions were mutation-checked: pointing
   a plate's `ground` at its `render` fails the first, and re-freezing a plate
   on its own ground's numbers fails the second.

The shared harness still reports its own liveness column as what it is —
*arithmetic* liveness (`M > 0`, `F + 10 < 100`), whether the check can fire and
not whether a render can make it. The two questions came apart on this plate,
and this control is what answers the second.

**What the control does not buy, stated so nobody mistakes it for a safety
net: it is a liveness assertion on the freeze, not a regression detector.**
Distinguishing the ground says the frozen row can notice the drawing
*disappearing*; it adds no grip on the drawing getting *worse*. Of the four
regressions measured above, three — a limb dropped, every filament thinned
below the prototype's pen, every terminal head deleted — still pass every
frozen row, and the fourth, the whole organism deleted, fails on one row of
four. The control's verdict is unchanged under all four **by construction**,
because it compares ground against freeze and neither of those moves when the
drawing changes. What grip is left, measured on
the specimen by undrawing segments and reading the drawn column against the
freeze: half the body lost is `F` +5.23 and passes, two thirds lost is +8.71
and passes, three quarters lost is +11.07 and fails by 1.07 points — and only
on the sparse fixture. **The gate first reacts somewhere between two thirds and
three quarters of the body, on one row of four.** Anything smaller than that is
a review's job, not the gate's.

**Method**, so the table below can be re-cut rather than believed: each row is
that plate's own `Plate::ground` rendered at 512² on the four fast fixtures,
**furniture on**, measured over the plate's own content rectangle for its
`FurnitureMode` — the frozen pairs' exact conditions, `tool_version`
normalisation included. The numbers are the stderr of
`every_plate_is_distinguished_from_its_own_ground`, so a reader reproduces them
with `cargo test -p exeviz-cli --test golden_images -- --nocapture` and not by
trusting this table. What each plate's ground keeps is in that plate's own
`ground` doc comment, because it is not the same everywhere: tapestry keeps its
band rule, girih its rules and inscription, orrery its cartouche and border,
specimen its caption; **cartography keeps only its frame**, because its
cartouche reads the survey and so is not a fixed population. Leaving furniture
*out* makes a ground easier to distinguish, so cartography's verdict is the
weaker claim of the five. (An earlier round measured this table with furniture
**off**, through a mutation that was not kept; those numbers are superseded by
these, and the verdicts are unchanged.)

| plate | ground `M` / `F` (four fixtures) | frozen `M` range | rows the ground trips |
|---|---|---|---|
| tapestry | 0.000 / 100.00 | 1.126–4.594 | 4 of 4 (`M` −100%, `F` +13.2 to +54.2) |
| girih | 0.000 / 92.50–92.55 | 35.8–53.6 | 4 of 4 (`M` −100%, `F` +56.1 to +62.4) |
| orrery | 1.740–1.758 / 91.04–91.25 | 2.271–8.245 | 4 of 4 (`M` −23.4% to −78.9%, `F` +37.2 to +51.1) |
| cartography | 1.726–1.736 / 85.43–85.78 | 1.343–1.652 | 4 of 4 (`F` +21.1 to +25.2) |
| **specimen** | 1.307–1.308 / 98.67–98.99 | 1.318–1.449 | **1 of 4** (the sparse fixture, `F` +34.51) |
| **murmuration** | 0.070 / 100.00 | 0.070–0.083 | **1 of 4** (the sparse fixture, `F` +11.70) |

Cartography is worth one line of its own: its ground's `M` is *higher* than its
drawn freeze on all four rows (+5.0% to +28.5%), because the paper grain is
noisier than the finished map. The `M` half of its gate therefore cannot be
tripped by a blank sheet at all, and the whole of its distinction is `F`.

**The score is worth two sentences of the same kind, and they are about the
`M` half.** Its ground is the blank leaf — the most that can vanish from that
page — and it moves `M` by **−6.56% to −16.56%** against §11.11.4's 25% rule,
so **no render of this plate can fail the `M` half at all**; the whole of its
4-of-4 verdict is `F`, +28.08 to +46.14 points from a ground sitting at the
100.00 ceiling. That is murmuration's position reached from the other
direction: there the ground is too smooth for `M` to fall, here the page is
already too smooth for it to have fallen from — two thirds of a score page is
blank stock, so the median block's σ is the paper's. The grip on the drawing
is the ink pair's, and §7.13's plate documentation carries the measurement.

**Murmuration is worth a paragraph, because its score and its grip are
different numbers and only the second one matters.** It scores 1 of 4 like
specimen, and it is in a materially worse position: this plate's ground is the
*extremum* of both statistics — nothing is smoother than a dithered gradient,
so `M` cannot fall and `F` cannot rise — and on three of its four rows the
ground moves `M` by **+0.4%** and `F` by **+1.35 to +2.18**, which means no
render of the plate can fail those rows at all. On the one live row (the sparse
fixture), five plausible regressions were measured against the frozen pair
under §11.11.4's rule, and **every one of them passes**: no motion blur
(`F` +8.19), every mark at a tenth of its size (+9.08), ink ten times paler
(+4.52), springs off (+1.72), and the featureless-blob freeze, which moves `F`
−5.97, i.e. the wrong way. Only total erasure fails, at +11.70. **So this
plate's frozen pair catches near-total erasure and nothing else**, and that is
a property of the metric rather than of the plate: `(M, F)` measures block
variance and block coverage, and this plate is thousands of small marks on a
smooth gradient, so the median 4-pixel block is sky whatever the birds do.

The plate therefore needed a **second frozen instrument** beside the pair:
`ink%` — content pixels two or more codes from the plate's own ground — and
`depth`, the mean |ΔY| over those pixels, frozen per fixture and failing
outside **±1%**. Measured against the same five regressions on the same
fixture, it catches **all five**: no motion blur (`ink%` −85.0%), every mark at
a tenth (−93.9%), ink ten times paler (`depth` −78.1%), the blob freeze
(`ink%` +67.5%) and springs off (−24.1%, which it sees at second hand, through
the fit zooming out on a flock 1.5× larger). Both numbers are differences
**against the plate's own ground**, so the gradient, the glow and the
±0.5-code dither cancel exactly rather than being estimated (§11.8.1 rule 6),
which is what makes a coverage statistic usable on a plate whose ground is a
gradient at all.

##### The instrument is every plate's, and it is a column rather than a sentence

PR 18 shipped that instrument as **murmuration's**, in murmuration's own test
file, with its own copy of the measurement and its own four-row table — and
recorded the obligation on the next flat plate as prose, in the subsection
whose thesis is that prose obligations get missed by "the sixth plate, written
after the sentence is filed". Murmuration *was* the sixth plate. PR 18b
generalised it, because nothing in it is murmuration's:

- **The measurement is in the shared metric.** `flatness::measure_ink_plate`
  sits beside `measure_plate` in the same module, reads the same Rec.709
  convention over the same per-`FurnitureMode` content rectangle, and takes the
  two pixmaps as arguments. `flatness::INK_BAND` is the ±1%, in one place,
  because two test binaries freeze against it, and `flatness::luma` /
  `flatness::luma_plane` are the luminance convention itself — seven harnesses
  outside the module were spelling out `0.2126` and now none is
  (`scripts/lint-wall.sh` check 7 keeps it that way, with `field/light.rs`'s
  linear-light copy as the one documented exception).
- **The freeze is two more columns of `flatness.txt`**, so the table is now
  `M F ink% depth blocks live` — the four measured numbers first, the two
  derived ones last. Every plate has a row because the rows come from the
  registry walk that writes the file, not from a list anybody appends to.
- **The obligation is enumerated by the walk.**
  `no_plate_changed_the_ink_it_lays_down` reads the two columns for every
  registered plate × fast fixture and fails outside the band. The ground it
  measures against is rendered **once**, into the shared table, and
  `every_plate_is_distinguished_from_its_own_ground` now reads that table
  instead of rendering its own pair. Counted by instrumenting `Plate::render`
  and `Plate::ground`: the harness binary makes **72** renders, against 96
  before this PR — the freeze's own tables went from 24 to 48 and the walker's
  48 went to zero. (The first version of this change claimed it "cost no new
  render"; it cost 24, because the walker still rendered its own pair. Review
  caught it, and sharing the tables is what made the claim true.) The next flat
  plate gets a red build, not a paragraph.
- **The table is checked against its own generator.** `flatness.txt` carries a
  regeneration stamp whose digest covers **the header text and every row**
  (the shape `pixels.txt` got in PR 12), and
  `the_committed_table_headers_are_what_their_generators_write` compares all
  three tables' headers line by line against the functions that write them.
  Both were needed: the header is the artefact a re-freezer reads and it
  drifted inside this PR — the committed table still claimed girih's `ink%` was
  "at its ceiling" (it is 80.6–82.6%) and was missing the limit paragraph the
  generator had gained — and at a ±1% band a row nudged by hand by half a
  percent passes every gate and is caught only by the digest.
- **It is inside §11.9's rule 2c**, which now compares the ink columns as well
  as the pair, separately. That separation is load-bearing: the ink pair is a
  difference against `Plate::ground`, and **no pixel golden hashes a ground**,
  so a change to a plate's ground moves these two numbers and nothing else the
  coupling rule can see. A row that *gains* the columns is a first freeze
  rather than a re-freeze — the same treatment a new (plate, fixture) gets, and
  the only one that does not deadlock, since a re-cut that moves no pixel has
  no bump available to it under rules 3 and 3b.

**No version constant was owed for the re-cut, and the rule agrees.** The
column addition moves no pixel — `pixels.txt` and `provenance.txt` came back
byte-identical from a full regeneration, and their stamp with them — and
`(M, F)` did not move on any of the 24 rows, so rules 2, 2b, 3, 3b and 4 have
nothing to license and rule 2c reads the new columns as a first freeze.
`scripts/golden-version-rule.sh` against the base returns "goldens and version
constants agree", and its self-test grew four cases: an ink coverage re-cut and
an ink depth re-cut both fail with no bump, the same re-cut passes alongside a
`PLATE_VERSION` bump, and a row that gains the columns passes.

**Grip on plates other than the one it came from**, measured by mutating each
plate's own shipped constant and running the two instruments together:

| plate | regression | flatness gate | ink pair, at ±1% |
|---|---|---|---|
| specimen | every filament at half the pen (`TRUNK_HALF` 7.6 → 3.8, `TIP_HALF` 0.28 → 0.14) — this section's own "thinning every filament below the prototype's pen **passes**" | **passes** 4 of 4 | **fails** 4 of 4: `ink%` −13.1% to −34.8%, `depth` −21.0% to −26.9% |
| orrery | every stipple dot a fifth paler (`STIPPLE_INK_LOW`/`HIGH` 0.26/0.66 → 0.21/0.53) | **passes** 4 of 4 | **fails** 4 of 4 on `depth` −15.3% to −15.5%; `ink%` −0.99% to −1.20%, which fires on 3 rows of 4 |
| tapestry | the one kept overlay off (`SEAM_WEIGHT` 0.22 → 0.0) | **passes** 4 of 4 | **fails** 1 of 4: `depth` +3.45% on the sparse fixture, +0.39% / +0.45% / +0.80% elsewhere |
| murmuration | the absorption cut 26% (`absorb` 9.5 → 7.0) | **passes** 4 of 4 | **fails** 4 of 4 on `depth` −12.5% to −14.1% |
| girih | every strap a third narrower (`STRAP_FLOOR`/`CEIL` 0.090/0.115 → 0.060/0.077) | fails 4 of 4 (`M` −37% to −56%) | fails 4 of 4 on `depth` −10.7% to −18.0% |
| cartography | every road and town gone (`MAX_ROADS`, `MAX_SETTLEMENTS` → 0) | passes 4 of 4 | **passes** — the genuine limit: `ink%` −0.02% to −0.12%, `depth` −0.00% to −0.71% |

Four of the six are caught while the flatness gate stays green. On girih the
two instruments overlap and `(M, F)` is the stronger one, which is the case
this pair was never needed for. What the generalisation buys is the other end
of the table: specimen and murmuration, where the ground is close to the
drawing and block variance reads the paper. `depth` is the half that travels
best — it fires on five of the six, including the rows where `ink%` is inert —
because it is a contrast measurement against a control image rather than a
count.

**The last row is a limit, and this is where the next author meets it.** On a
full-bleed field the linework is under a percent of the contrast budget:
cartography inks 90.2–91.1% of its content rectangle with terrain, so removing
**every** road and town moves `ink%` by 0.12 points and `depth` by 0.71, and
passes both instruments and the flatness gate. No third image statistic is
proposed for that class, and the reason is that §11.3 already prescribes the
answer — "a property test on the geometry rather than on the picture" — and
cartography has one that is green: `cartography_corpus`'s
`the_sparse_fixture_is_a_populated_country` asserts ≥ 200 settlements, every
symbol tier drawn, a capital and at least one road, and it fails that same
mutation with *"the sparse fixture's envelope is ≥ 200 canonical functions
(§11.1) and only 0 became settlements"*. A plate whose ink is a field owes a
geometry test, not a third statistic on the picture.

**A second class of limit, and this one is derivable before the plate is
written.** Cartography's had to be measured; marbling's follows from what the
plate *is*, and PR 20 states it as a two-premise argument because the first
premise alone does not close it:

1. **Every gesture is exactly area preserving** (§7.12), so no rake, comb,
   stroke or swirl changes the area of pigment in the *plane*.
2. **The pigment saturates the window.** Area preservation is a property of the
   plane and the sheet is a window onto it, so premise 1 alone permits a
   gesture to push pigment out of frame — which is §7.12's own second failure,
   the one the shuffled throw exists to fix. What forbids it here is the
   2.2 sheets of pigment: bare size is **1.3–2.2%** of the sheet on the three
   subjects and 0.5–2.2% across the committed corpus,
   so the flux across the window edge trades pigment for pigment, and both
   sides of the trade are far more than the ink pair's two codes from the size.

Together those make `ink%` and `depth` — a coverage count and a mean contrast
*against the plate's own ground* — near-invariants of the entire nineteen-gesture
working order, and the plate measures it: **removing every gesture moves `ink%`
by −0.22% and `depth` by +0.38%**, where the flatness pair reads `M` −80.4% and
`F` +24.16 on the same render.

Two things follow, and the second is why this paragraph is not a licence.
**The instrument still has grip on the other half of the plate** — the *throw*
— which is what it catches on marbling (the territory map at `depth` −8.44%,
the file-order throw at +6.88%), so the freeze is not vacuous and the plate is
not exempt. And **the blindness is about a third of the band, not zero**: 0.22%
and 0.38% against ±1%, so a gesture-side change three times larger than
*removing every gesture* would still fire. The derivation says where to look
first when the pair does not move; it does not say the pair may be skipped, and
a plate that reasons its way to this conclusion owes the measurement anyway —
because the residual is what says the second premise is load-bearing rather
than decorative.

**A third class, and it is about the instrument rather than about the plate.**
Cartography's limit is measured and marbling's is derivable from what the
plate does; sediment's is derivable from what the *pair* is. `ink%` and
`depth` are differences of Rec.709 **luminance** (§11.11.1), and sediment's
palette is computed in **chroma** — the Michel-Lévy chart is a locus that
moves largely across constant luminance (§7.7, §7.2.5). So a regression that
changes colour and not brightness is one this instrument is built not to see,
and PR 21 measured both halves of that on the four frozen rows:

| sediment regression | flatness gate | ink pair, at ±1% |
|---|---|---|
| extinction crushed (`EXTINCTION_FLOOR` 0.032 → 0.40) | passes 4 of 4 | **fails 4 of 4**: `depth` −7.95% to −14.70% |
| a quarter of the nuclei (`NUCLEATION_GRID_PX` 4.5 → 9.0) | passes 4 of 4 | **fails 4 of 4**: `depth` −3.77% to +4.28% |
| the Becke lines off (`BECKE_FLOOR` 0.20 → 1.00) | passes 4 of 4 | passes — the line is 0.375 px wide at 512² |
| chroma pulled to luma (`DESATURATE` 0.22 → 0.60) | passes 4 of 4 | **passes — the near-invariance this class is about** |
| §7.7's gamut rule off (`Optics::OIL_SLICK`, a live control) | passes 4 of 4 | passes: `depth` −0.14% to −0.93% |
| §7.7's modulation rule off (`Optics::TIE_DYE`, a live control) | passes 4 of 4 | fails **1** of 4: `depth` −1.33% on the codegen fixture |

Two things about that table are corrections to the first way it was written,
and both matter to anyone reaching for this argument again:

* **"Luminance-preserving by construction" is true in *linear* light and only
  there.** `Rgb::saturate` mixes toward the colour's own linear luma, so the
  linear luminance is exactly invariant — but the pixel the instrument reads
  has been through a per-channel tone curve and an sRGB encode, both
  non-linear, so the *coded* luminance moves a little. The class is a
  near-invariance, not an identity.
* **And the residual is about one band's worth**, which is the same shape as
  marbling's 0.22%/0.38% residual against ±1%: the modulation rule is a
  chroma-side change and it *does* fail one row of four, at `depth` −1.33%. A
  chroma-side regression on this plate lands within a factor of a few of the
  band rather than at zero, so the pair is blunt here and not blind.

No third instrument is proposed for this class, and the reason is the sentence
below rather than resignation: the pair still fires 4 of 4 on both
luminance-structural regressions, so the freeze is not vacuous, and every one
of the six regressions above moves between 3.4% and 32.7% of the frame — which
is to say every one of them moves eleven pixel hashes.

**And the class is narrower than "a computed palette", which the next plate
should check rather than assume.** PR 22's interference is the case: its
palette is a set of transfer curves rather than a locus in chroma, and those
curves are **monotone in luminance** over the whole of `t`, asserted at 1,001
points by `the_transfer_curves_are_monotone_in_luminance`. A change to that
picture is therefore a change to its luminance by construction, and the pair
measures it — five of that plate's six regressions fail it 4 of 4 while the
flatness gate stays green on all but one row. What puts sediment in this class
is not that its colour is computed; it is that the Michel-Lévy locus moves
largely *across* constant luminance.

**And the sentence that makes the whole arrangement honest: the pixel golden
remains the primary detector.** Any change that moves a pixel moves a hash,
which is stronger than anything these four numbers say. They exist for
§11.11.4's mass-re-cut case: a `FOUNDATION_VERSION` or upstream bump
legitimately regenerates ~143 pixel rows at once (§11.9), no reviewer can
eyeball them, and rows that are *all* being re-cut cannot object to their own
movement. That is the moment a plate can silently get worse, and this is what
still has an opinion then.

**One band for six plates, ±1%, and slack is not free.** The committed values
span two orders of magnitude (`ink%` 1.04 on murmuration to 99.41 on tapestry;
`depth` 27.8 on orrery to 113.3 on specimen) and the band is relative, which is
the shape that survives that. Its *width* is not an estimate of noise: with
nothing mutated **all 24 rows read ±0.00%**, because these are deterministic
functions of two renders, the measurement contains no transcendental at all,
and §11.3 already asserts one shared pixel set across the three pinned triples
— identical pixels give identical bits. The first form of this instrument
shipped at ±5% on the reasoning that a band is for cross-libm drift; the
measurement says there is none to allow for, and the slack had a price. At ±5%
tapestry's overlay regression above passes; at ±1% it fails. At ±25% — the
flatness gate's own tolerance — murmuration's 26% absorption cut (−13.2%), its
37% streak cut (−22.8%) and its springs-off regression (−24.1%) pass as well.
Widening `INK_BAND` to ±100% turns the specimen row green, which is the mutation
that says the number is load-bearing in the other direction too.

**Two numbers changed when the instrument moved, and only one of them.** The
shared helper measures over the plate's content rectangle where murmuration's
version measured the whole canvas, so `ink%` is up by exactly the area ratio
(262,144/246,016 = 1.0656; 1.5778 × 1.0656 = 1.6812, the committed row) and
`depth` is **unchanged to the last digit** on all four fixtures. That equality
is the useful half: every inked pixel this plate draws is already inside the
content rectangle, which is §7.15's no-clip guard measured a second way.

So the *defect* is one plate's and the *mechanism* is general: a plate whose
frozen `F` is already in the nineties has less than ten points of room for the
`F` half, and a plate whose ground is textured spends its `M` on the texture.
Two of the twelve are already known to be heading there — §11.11.2 measures
murmuration at `F` 74–91 and the score at 50–52 — so the control is a standing
obligation rather than a patch:

1. **Every plate ships a blank-ground control** with its frozen pairs, and a
   plate whose every row is satisfied by its own ground does not merge on that
   freeze. Specimen's passes on one row of four and reports the other three.
   **Every plate also freezes the ink pair**, which is what the earlier form of
   this clause — "a plate that passes on one row and can show that row has no
   grip either owes a second instrument or owes this section the measurement" —
   asked one plate at a time and got wrong: an obligation that fires on a
   condition a human has to notice is an obligation nobody will notice. The
   second instrument is now unconditional and free, and what stays per plate is
   the *evidence* that it has grip, because grip is measured by rendering
   regressions and a regression is a plate-specific object (murmuration's five
   live in `murmuration_corpus.rs`; the five in the table above were run by
   mutation and are recorded here and in the harness's own doc comment).
2. **The plates that shipped before it are not exempt and are not blocked**:
   all four implement `Plate::ground` and pass on all four rows today (table
   above), which is what made it possible to require the method rather than
   default it.
3. What this does **not** do is re-open §11.11.3. An inked-region statistic is
   still not a cross-plate bar; this is a per-plate control on a per-plate
   frozen value, which is a different question and the only one it answers.

#### 11.11.6 The obligation in §11.11 that is still prose, named

The generalisation above was asked for with a second question: are §11.11's
*other* obligations enumerable, and if one is not, which? One is not.

**§11.11.2's proximity clause.** "Expect a merged plate to sit near its
prototype row and to say why when it does not" — repeated by §11.11.4 item 1 as
"recognisably close to" and by `flatness.txt`'s own header as "a plate that does
NOT sit near its §11.11.2 row owes an explanation". Nothing checks it. The
orrery discharged it by hand (its module documentation carries the attribution
for measuring roughly twice its prototype row), and the next plate's author
discharges it by remembering, which is the failure mode this whole subsection
exists to name.

It is worth stating **why it is hard rather than merely undone**, because the
cheap mechanisation would be worse than nothing: §11.11.2's table is 2048²
renders of `ls`, `kernel32.dll` and `bat`, and the frozen rows are 512² renders
of the fixture corpus. They are different subjects at a different size — the
tapestry's own two numbers are 10.16 (prototype) against 1.126–4.594 (frozen) —
so a mechanical comparison of the two tables would fire on every plate and mean
nothing. Making it enumerable means committing the prototype figures beside
each plate and asserting the plate's **own** 2048² measurement of the same
three subjects against them, which costs three 2048² renders per plate per run
and needs two dogfood binaries the corpus does not carry. That is a real
proposal with a real price, and it is not this PR's.

A second one was named the same way and is **no longer prose**, which is worth
recording as the worked example of what closing one costs. §11.11.1 says "the
measurement ships as a **shared test helper**, not as prose, and the helper is
what every plate's harness row calls"; nothing enforced it, and PR 18 shipped a
fourth copy of the Rec.709 sRGB-code luminance inside one plate's corpus test,
twelve lines from the copy it was meant to replace. Counted at review, the
literal `0.2126` stood at **eight sites outside the metric module**. Seven of
them were the same convention and now call `flatness::luma` or
`flatness::luma_plane`; the eighth is `field/light.rs`, whose copy is the same
three coefficients on **linear light** — a different measurement (§11.11.1:
10.06 against 5.59 on one render) in *foundation* code that every plate calls,
and which therefore may not depend on the metric module at all, since that
module's own claim is that nothing on a rendering path calls it. So the
enforcement is a two-file allowance in `scripts/golden-version-rule.sh`'s
sibling, `scripts/lint-wall.sh` (check 7), and its cost was one exception with
a reason rather than a blanket ban. That is the shape the §11.11.2 clause above
does *not* have, which is why it is still open.

### 11.12 The score and audio suite

Fourteen tests in `exeviz-render/tests/score_audio.rs` plus eight in `tests/sampled.rs`, over real analyses of a committed ELF fixture and a dogfooded system binary, plus the degenerate no-code case. They exist because the page↔music invariant (§13.1) is the kind of promise that is easy to state and easy to break silently:

1. **The MIDI file contains exactly the notes the model says.** The file is parsed back by a reader *written separately from the writer* and compared on `(stave, onset, gate, pitch, velocity)`.
2. **The engraver drew every note and invented none.** The engraver records every notehead it fills; the recording is compared against the model event for event.
3. **The page and the MIDI agree note for note**, resolved through pitch, so both projections' own arithmetic is exercised rather than only the model's.
4. **Both artifacts carry the same stamps** (§13.8).
5. **Generation order does not matter**, and repeated generation is byte-identical for the model, the MIDI, the pixels and the audio — checked in-process and again across six CLI invocations in three orders (§11.4).
6. **The page holds the same notes at every canvas size** — `--size` is a printing decision, not a musical one.
7. **The fixtures actually contain music** (> 100 notes each). This is the test that stops the equality tests above from passing vacuously; an early version of the suite compared two empty sets and was very green.
8. **Tempo, metre and key in the file match the page**; the model round-trips through JSON; the four treatments really are four different pieces; the audio is neither silent nor clipped.
9. **The printed instrument is the one that sounds** — for every orchestration and for a hand-picked producer set, every printed stave name appears as the MIDI track name and its program matches. This test exists because the defect it catches shipped once: `SCORE_VERSION` 1 printed *Flauti, Oboi, Corni* over programs 40–43, a string orchestra.
10. **Every orchestration engraves and plays the same notes**, which is what makes the orchestration axis a pure timbre comparison rather than a different piece.
11. **Stems sum to the mix** to −85 dBFS (§13.9), on three different scores.
12. Sampled-path tests: byte-identical repeat renders; the SHA-256 implementation checked against the published `abc` and empty-string vectors; the WAV's metadata naming both the piece and the instrument set; audibility and non-clipping; and that two different soundfonts are distinguishable by hash.

Soundfont-dependent tests are skipped with a printed notice when no pinned soundfont is present (§13.7) and are **required** in the nightly job, which fetches it. A skipped test that could silently become a permanently skipped test is worse than no test, so the fast job asserts the skip count is exactly the expected one.

---

## 12. Performance

### 12.1 Targets (advisory), and the budget that replaced the old one

Measured by criterion benchmarks on documented reference hardware; **advisory, not CI-enforced gates** — the benchmark job reports deltas and a human judges them. Determinism is enforced; speed is tracked.

**The v1 render budget of ≤ 1 s per plate at 2048² is dead**, and it is worth being precise about why rather than quietly widening it. It was written when both planned plates were vector compositions — arcs, chords, cells — for which a second is generous. Every plate that survived the prototype round is a *process*, and processes cost: marbling walks an event list per pixel (85 s), sediment grows a competitive Voronoi and integrates a spectrum per grain (50 s), interference sums 3,000 emitters over 4.2 M pixels (30 s, 12.6 G inner iterations). Holding the 1 s budget would have meant rejecting the three plates that most obviously escape the chart idiom, in exchange for a number that serves nobody: **a poster is not rendered in a hot loop.** The realistic usage is one render, once, to a file, by a person who is going to look at it for a long time afterwards.

The replacement budget:

| Scenario | Budget |
|---|---|
| 5 MiB stripped ELF: full analysis | ≤ 1.5 s *(unchanged)* |
| 100 MiB binary: full analysis | ≤ 20 s *(unchanged)* |
| Analysis peak RSS | ≤ input size + 400 MiB *(unchanged)* |
| **any single plate at 2048²** | **≤ 120 s — hard ceiling; a plate that exceeds it does not ship** |
| a new plate at 2048² | ≤ 30 s advisory target; above it, the plate must justify itself as one of the `Slow` three do |
| `--plate all` at 2048² | ≤ 10 minutes for the whole registry (thirteen plates; the astrograph's measured 19 s is inside the slack, not on top of it — §7.16's ≈ 3.7 s estimate was out by an order of magnitude and §11.8.1 rule 1's row 24 records it) |
| any plate at 4096² | ≤ 4× its own 2048² time |
| 8192² | supported, unbudgeted, best-effort |
| **render peak RSS** | **≤ 256 MiB + 48 bytes × size²** — 457 MiB at 2048², 1.0 GiB at 4096², 3.2 GiB at 8192² |

**The conditions are part of the ceiling**, because a number without them cannot be applied to a plate nobody has measured yet. All plate timings in this document, and the ceiling itself, are quoted for: **rendering from a sidecar** (no analysis in the measurement), **at 2048²**, on the documented reference hardware, **pinned to 8 cores**, with the plate's own default threading. Where a figure is single-threaded it says so (sediment's ~50 s, the tapestry's 2.7–7.5 s). The difference is *not* small for the one plate this was claimed of: this line used to say "interference is 27.6 s at default threads and ~26.8 s extrapolated single-threaded, because its cost is dominated by a per-pixel emitter sum that parallelises over bands but is already bandwidth-bound", and PR 22 measured the shipped loop instead. Its field sum at 2048² on `/usr/bin/ls` takes **79.296 s in one band and 13.498 s in six — 5.87×, 98% parallel efficiency**; it is compute-bound, not bandwidth-bound, because a 32×32 tile's accumulator is 8 KiB and 1,024 pixels share one emitter's registers. A single-threaded figure for this plate is therefore ~5.9× its six-thread one and the two are not interchangeable. A new plate reports both numbers; the ceiling applies to the 8-core figure and the advisory 30 s target applies to it too.

**Why 120 s.** It is ~1.4× the slowest measured plate, which leaves room for the two plates that are known to be unoptimised (marbling's missing spatial index, the tapestry's unfused blurs) to *not* be optimised without breaking a promise, and it is short enough that a plate arriving at three minutes is a design conversation rather than a rounding error. It is a ceiling, not a target: the distribution matters more than the maximum, and the distribution is three plates measured in single-digit seconds — the orrery joined tapestry and cartography at 2.8–3.1 s when §7.16.7 measured it — six budgeted under thirty, the astrograph measured at 19 s, and three measured at 30, 50 and 85 — thirteen, counted (the review's finding 13: the edit that added the astrograph's group also decremented the middle one, which dropped `loom` and left this sentence accounting for twelve of thirteen plates).

**Why the memory bound is hard where the time budget is advisory.** Exceeding a time budget wastes a minute; exceeding a memory bound gets the process killed, on a shared machine, taking the user's render with it. "Hard" needs a mechanism, and it has one: **PR 29's bench harness reads `ru_maxrss` after each plate's 2048² render and fails on the bound.** That is the cheapest way to make the word true, and it is the one performance number in this document that CI enforces rather than reports. Measured headroom today is comfortable — the astrograph **182–190 MiB** at 2048², which is the largest in the set and the reason its `compose` frees the transport stack before the haze allocates (§7.16.7); interference **86.2–88.9 MiB** at 2048² on the merged plate (the 182.5 MiB this line used to quote is `archive/proto-interference`'s, which carried a three-channel complex field for a chromatic dispersion that was implemented and off: 100 MiB of buffer at 2048² to hold two channels of zeros, deleted in PR 22), marbling 54.7 MiB at 2048², against a 457 MiB allowance — which is the right position for a hard bound to be in. 48 bytes per canvas pixel is twelve `f32` planes' worth, which is what the field-heavy plates actually need (murmuration's supersampled additive buffer, cartography's four lattices plus the height field, sediment's grain and Γ fields); a plate needing more must reduce its internal supersampling by a documented rule at large canvases, and that rule is part of its output definition and therefore of its `PLATE_VERSION`.

### 12.2 Cost model

- **The fused byte pass is the floor**: every Tier 1 feature requires touching all n bytes once; the fusion (§4.2) guarantees exactly once, from a read-only mmap. The value curve rides that pass at no extra traversal (§3.4.1). Nothing else in the pipeline is allowed to re-read the whole file, with §2.4.2's one documented exception.
- Disassembly: O(decoded instructions), hard-capped at 1,048,576 (§4.4.2) — bounded regardless of input size.
- CFG + dominators: near-linear in instructions + edges for reducible CFGs; capped iteration (§4.5.2).
- Render, per plate, in the term that dominates it: tapestry O(pixels + cells); specimen O(segments + filaments); interference **O(pixels × emitters)** — the one super-linear-in-pixels term in the set, and the reason it is `Slow`; sediment O(pixels × log grains); orrery O(stipple points + stars + edges); loom O(pixels × supersample); cartography O(lattice cells + contour segments + places); manuscript O(glyph strokes); marbling **O(pixels × events)**; score O(notes + glyph paths); girih O(tiles + crossings); murmuration O(steps × birds × neighbours + pixels); astrograph O(the orrery's terms + pixels), the glow's wide blurs being the only term that is not the orrery's and the only one that has to be built at reduced resolution (§7.16.7). Every term is capped by §12.3.

### 12.3 Render caps

Canvas ≤ 8192². Per plate, with its selection order; each is reported in the PNG's `exeviz:caps` key when it binds (§7.4.4):

| plate | cap | selection order |
|---|---|---|
| tapestry | cells ≤ 4^11 = 4,194,304 | curve order (geometry, not selection) |
| specimen | 8,192 segments, 210 symbionts | (`instr_count` desc, `entry_va` asc); (`call_count` desc, library asc) |
| interference | 3,000 emitters | uniform VA sampling (fixed count, not a cap on data) |
| sediment | 11 zones; nuclei bounded by canvas area | (section bytes desc, index asc) |
| orrery | stars ≤ 65,536 (**unreachable**: `MAX_FUNCTIONS` is the same 65,536, so this row advertises a cap that can never bind — debt, §7.16.7); labels ≤ 10; 1.1 M stipple candidates per 2048² | function order; (community weight desc, index asc) |
| loom | 330 ends, 510 picks, DFS bounded by function count (structural, not a cap on data) | draft geometry |
| cartography | 4,096 towns, 8,192 roads, 12 trade routes, 64 ports | rank desc; (`count` desc, from asc, to asc) |
| manuscript | 512 verses (the schema's string sample), 46 vine stalks, 24 medallions | schema order; (`count` desc); (summed `call_count` desc) |
| marbling | 2,000 drops, 19 gestures, 64 walk nodes | fixed counts |
| score | 4–6 staves; bars bounded by the page and the 84 s ceiling (§13.5) | equal instruction mass |
| girih | 8,192 tiles, 32,768 compartments, 32,768 crossings | tiling order |
| murmuration | 20,000 birds, 65,536 springs, 14 trail positions (fixed count, not a cap on data) | (`instr_count` desc, `entry_va` asc); (`count` desc, from asc, to asc) |
| astrograph | stars bounded by `MAX_FUNCTIONS` (65,536) and therefore **unreachable**; vaned stars gauged at 0.4% of the population, floor 6, ceiling **64** (§7.16.7's amendment corrects the 256 this row carried: 256 is 78% of a 327-star sky); emission-field light samples `LAYERS × size²` (fixed by the canvas) | function order; (level desc, function index asc). **Nothing reported** — every limit here binds never, which is §11.8.1 rule 3's vacuous channel from the other side, so the plate owes rule 3's headroom test instead (§7.16.7). The orrery's row above advertises the same 65,536 as a cap and has the same defect |

No render dimension scales unboundedly with input size, and every cap above has a total order, so a cap binding is a deterministic event rather than a scheduler-dependent one (§10.10).

**Reporting a cap needs a channel the `Plate` trait did not have, and PR 14c is that channel.**
`Plate::render` returned a `Pixmap` and nothing else, so no plate could populate `exeviz:caps`: girih
named its three caps in `PanelStats::caps` and could not write them, and the tapestry did not name
its cap at all. `render` now returns a `RenderOutput` — the pixmap plus a `CapReport`, an
insertion-ordered `&'static str` list that is never sorted, because §7.4.4's order is §12.3's row
order and alphabetical would be coincidence (§7.1 states why that shape beat the out-parameter). It
landed **before the first plate whose caps can actually bind**: `orrery` (65,536 stars),
`murmuration` (20,000 birds, 65,536 springs) and `cartography` (8,192 roads).

**It was not a `FOUNDATION_VERSION` event, and the phrase "one `FOUNDATION_VERSION` event" above was
about batching rather than an instruction to bump.** §2.5 bumps the constant for a shared change
"that can move a pixel in more than one plate"; a reporting channel writes a `tEXt` key and moves
none, and §11.9 rule 3b makes that mechanical — a bump with every pixel golden untouched is stale,
and `scripts/golden-version-rule.sh` fails it. Nor did either plate's `PLATE_VERSION` move, for the
same reason under rule 3. The provenance goldens did not move either, but that is a fact about the
corpus rather than about the change: the largest committed fixture is 26,184 bytes and the
tapestry's cap binds above 4 MiB, so no golden row gains the key. A future fixture that does bind one
moves a provenance golden and no pixel, which §11.9 rule 2b permits alongside any stamped constant.

A plate whose caps still cannot bind keeps §11.8.1 rule 3's test for the half of it the channel does
not replace: reporting is not detection, so the day a cap starts binding is a red build only if
something asserts the headroom (girih: 26% / 19% / 19% of its three limits, failing at 90%).

**What a cap may depend on, stated because the next plate needs the permissive answer.** A cap may
bind as a function of `Features`, of `RenderOpts`, or of **both**. The stronger rule — caps are a
function of the sidecar alone — describes the two plates that exist and is false as a contract: this
table gives orrery "1.1 M stipple candidates per 2048² scaled by area", a budget on render cost whose
binding depends on the canvas, and forbidding it would leave that plate unable to report the cap it is
most likely to hit.

The obligation that comes with it falls on the plate author, because nothing else can check it: **a
plate whose report can differ between two canvas sizes must have provenance goldens at every size
where the answer differs.** §11.3's provenance table is keyed by `(plate, size, fixture)`, so it can
carry a row per size; what it cannot do is notice that the row proving the *other* answer was never
committed, and a cap that binds only at a size the golden set never renders is a cap whose reporting
is untested. The two plates in the tree today decide from `Features` alone — the tapestry from
`input.file_size`, girih from its parameter derivation, neither reading `RenderOpts` on that path — so
their 512² and 2048² rows agree by construction, and that is a property of those two plates rather
than a rule the next one inherits.

### 12.4 Sidecar sizing (honest numbers)

Byte-tier fields are input-size-independent after their caps: digram field 256 KiB raw ≈ 342 KiB base64 (always), trigram cloud ≤ 768 KiB raw ≈ 1 MiB encoded (cap), **value curve ≤ 128 KiB raw ≈ 175 KB base64 (cap, §3.4.1)**, class map RLE typically tens of KiB, `CodeTexture` ~160 KiB encoded for 5 MiB of code — the byte tier totals ≲ 1.7 MiB regardless of input. The value curve is the only field added since those numbers were measured, and it moves the byte tier by +0.5–2.8% depending on input size (measured: +2.3% on `ls`, +2.4% on `kernel32.dll`, +2.8% on `bat`, +0.5% on a 144 MB library), which is the cheapest new measurement in the schema per unit of visual consequence. Measured against the finished byte pass (PR 4), the digram field is **349,528 bytes in every sidecar** and the byte tier lands at 1.08–1.35 MiB for inputs from 4 KiB to 194 MiB.

"Input-size-independent" cuts both ways, and the floor is the half worth stating: the digram grid is dense and unconditional, so **no sidecar is smaller than ~343 KiB** whatever the input. A 52-byte ELF header — the shortest prefix that still identifies as a container — produces a 351,483-byte sidecar, **6,759× the input** (PR 4 measured 351,220 / 6,754×; PR 8's real `Identity` costs 135 bytes of sketch decimals and 129 for the `FingerprintByteOnly` warning record this input earns). Small inputs therefore produce ratios in the thousands; this is a property of a dense 256×256 counter grid, not a defect, and it is pinned — on real pipeline output, not a synthetic value — by `exeviz-core/tests/sidecar_sizing.rs` alongside the ceilings below.

The container tier is bounded twice over. The parser applies its own budgets first (§4.1) — caps on imports, exports, sections, segments and relocations, plus a 16 MiB ceiling on total name bytes — and `finalize()` then applies the schema's own caps to whatever survives, so neither stage depends on the other being correct. `RelocDensity` is bucketed and therefore fixed-size regardless of the relocation count.

Function and edge lists dominate the worst case, so here is the arithmetic done honestly. Every number below is measured, not estimated: `exeviz-core/tests/sidecar_sizing.rs` builds each shape and asserts its size, so these figures stay true or CI says so.

A minimal `Function` record in compact JSON with declaration-order field names — one range, no symbol name, a 32-char `norm_hash`, an 88-char `opclass_mix_b64`, a 15-entry `len_hist` — measures **468 B**; a `CallEdge` measures **49 B**. At the caps on that shape: 65,536 functions ≈ **29 MiB** plus 262,144 edges ≈ **12 MiB**, giving **~43 MiB**. But the caps permit a much larger record than the minimal one: at the 64-range coalescing cap (§4.4.5) with a name at the 256-byte cap (§3.3), a `Function` measures **1,480 B**, which puts the code tier's ceiling near **~105 MiB**.

The container lists carry the rest. They mirror tables that scale with the input, so §3.3 caps them, and at those caps with every name at 256 bytes they measure: imports 566 B × 65,536 ≈ 35 MiB, exports 281 B × 65,536 ≈ 18 MiB, warnings 290 B × 16,384 ≈ 4.5 MiB, thunks 42 B × 65,536 ≈ 2.6 MiB — **~60 MiB** together. Whole-sidecar pathological ceiling, all caps saturated at once: **~166 MiB**. All of these are ceilings only adversarial inputs approach; the point of stating them is that they exist.

**Typical mid-size binaries produce 2.5–7.5 MiB sidecars**: 2,000 functions with 6,000 edges measures 2.5 MiB and 10,000 functions with 30,000 edges measures 7.2 MiB, of which ~1.5 MiB is the input-independent byte tier in both cases (1.4 MiB before the value curve) (the trigram cloud saturates its cap for any input over ~256 KiB, so the byte tier is effectively a floor rather than a variable).

Segments add ~6.5 MiB at their own cap (103 B × 65,536), taking the container tier to ~67 MiB and the whole-sidecar figure to **~173 MiB**. One term is *not* bounded by a constant, and that figure excludes it: the class map is gap-free (§3.4), so an input whose byte class alternates every byte produces one run per byte at ~6.7 encoded bytes each, and no cap can be applied without breaking coverage. Typical maps are tens of KiB — the alternating case is the one place where sidecar size still scales with input size, and it is the honest exception to the paragraph above.

We accept the pathological ceiling for v1: every term but the class map is bounded by a constant — the function, edge, range, import, export, segment, thunk, warning and name caps, each enforced by `finalize()` — the ceiling is reached only by adversarial inputs, and a sidecar exists to be complete, not small. If it matters in practice, the sanctioned mitigation is short serde field names for `Function`/`CallEdge` (roughly halves those terms) behind a `FEATURES_FORMAT_VERSION` bump — deliberately not spent now, because readable field names are worth more than disk in the common case.

---

## 13. The score pipeline: one model, three artifacts

### 13.1 The invariant

> **`Features → Score` is the single place any musical decision is made.** The engraver and the MIDI exporter are two projections of that one value, and neither may re-derive or invent anything musical. Same binary + same version ⇒ byte-identical page, MIDI and WAV, generated in any order, days apart, in separate processes.

This is absolute, and it is the reason the score plate is a plate and not a feature bolted onto one. Two code paths that agree always eventually disagree: someone fixes a rounding rule in the engraver, or teaches the exporter about a dynamic, and from then on the page and the file are two different pieces that look consistent. Two projections of one value cannot do that.

The invariant has a second half, because a single version cannot promise anything about the next one. The musical model is allowed to improve; when it does, `SCORE_VERSION` is bumped and every piece changes. So **cross-version drift must be detectable**: both artifacts carry the same stamps, and `exeviz verify` compares them (§13.8). Determinism that cannot be checked after the fact is a claim; this one is a command with an exit code.

What the promise covers, stated plainly so it cannot be oversold:

- **Guaranteed, bit-identical, any order, any number of days apart:** the `.png`, the `.mid`, the `.score.json`, the `.wav` from the built-in synth, and the `.wav` from the sampled synth *for a given soundfont*, which the file itself records the SHA-256 of. **One qualification, on the page and the MIDI as well:** when `--instrument` names a preset by *name* rather than by number, the name→program resolution is the **bank's**, so the resolved program — and therefore the printed stave label, the MIDI program change and the digest — depends on which soundfont was loaded (§13.9). Everything remains checkable: the digest moves, `verify` still passes between the pair, and the artifacts record which bank defined them, because a render that used name resolution writes `exeviz:soundfont_sha256` into both the page and the MIDI (§7.4.4) and `verify` compares it. Naming a preset by number is unconditional.
- **Checked but not guaranteed:** across exeviz versions, and across soundfonts. Both are stamped, so both are detectable.
- **Outside the promise entirely:** MP3 bytes (an encoder's business, not ours) and `--synth fluidsynth`, which is kept for comparison and warns on stderr.

### 13.2 The `Score` model

```rust
pub const SCORE_VERSION: u32 = 2;
pub const TICKS_PER_BEAT: u32 = 4;      // one tick is a semiquaver
pub const MIDI_PPQ: u16 = 96;
pub const MIDI_TICKS_PER_UNIT: u32 = MIDI_PPQ as u32 / TICKS_PER_BEAT;

pub type Pos = i32;   // diatonic steps from the middle line of its stave, up positive

pub struct Score {
    pub score_version: u32,
    pub treatment: Treatment,           // §13.3
    pub orchestration: Orchestration,   // §13.4
    pub fingerprint: String,
    pub tool_version: String,
    pub title: String, pub subtitle: String, pub opus: String, pub plate: String,
    pub tempo_name: String, pub bpm: u32,
    pub beats: u32,                     // per bar; the denominator is always 4
    pub key: i32,                       // sharps positive, flats negative
    pub mode: Mode,
    pub systems: usize, pub bars_per_system: usize,
    pub staves: Vec<StaveSpec>,
    pub bars: Vec<Bar>,
}

pub struct StaveSpec {
    pub name: String, pub abbrev: String,
    pub bass: bool,                     // clef
    pub program: u8,                    // General MIDI program
    pub octave: i32,                    // sounding transposition; the page is unchanged
}

pub struct Bar {
    pub number: u32,
    pub voices: Vec<Voice>,             // one per stave
    pub start_repeat: bool, pub end: BarEnd, pub volta: Option<u32>,
    pub tempo: Option<String>,          // a heading printed here (a new movement)
}

pub struct Voice {
    pub events: Vec<Event>,
    pub legato: bool,
    pub dynamic: Option<String>,        // printed only where it changed
    pub hairpin: Option<bool>,          // Some(true) = crescendo
    pub level: u8,                      // 0 = pp … 5 = ff; velocity comes from this
}

pub struct Event {
    pub onset: u32, pub dur: u32,       // ticks, from the start of the bar
    pub pitches: Vec<Pos>,              // empty = rest
    pub accidental: Option<(Pos, Accidental)>,
    pub accent: bool, pub staccato: bool, pub trill: bool,
}
```

Three properties of this shape are load-bearing.

**The page *is* the piece.** `bars.len() == systems × bars_per_system`, always. The audio plays exactly the bars that are printed — nothing before the first barline and nothing after the last — so "look at the page while it plays" is a structural fact rather than an approximate one.

**`Voice::level` is a number, not a string.** The printed dynamic and the MIDI velocity are two readings of one integer (`LEVEL_VELOCITY = [34, 48, 62, 76, 94, 112]`, with a hairpin ramping ±14 across its own bar and an accent adding 16), so a page marked *ff* cannot play *mp*.

**The model is serializable**, which is what `--emit-score` writes. That is not a debugging convenience: it makes the *musical* layer golden-testable independently of either artifact, so a regression says "this note moved" rather than "these pixels differ".

**The one place a written note becomes a pitch** is `midi_pitch(stave, position, key, accidental)`, and both projections go through it — the engraver to place the notehead, the exporter to sound it. Treble middle line is B4 (MIDI 71), bass middle line is D3 (50); the key signature alters letters in the standard sharp order F C G D A E B and flat order B E A D G C F; an explicit accidental overrides it; `stave.octave` shifts the sounding pitch only; the result clamps to [12, 108].

**The note list** — `notes(score) -> Vec<Note>`, sorted by `(start, stave, pitch)` — is the shared intermediate the MIDI exporter and both synthesisers consume. Gate length is 45% of the notated value for staccato, 100% under a slur, 88% otherwise. Sorting by a total order on *values* means the list is a pure function of the `Score` and not of iteration order.

`SCORE_VERSION` is at **2**. The 1 → 2 bump added `Score::orchestration`: who plays the piece became an explicit dimension of the model instead of a constant buried in the treatment, and the instrument *name* on the page became bound to the General MIDI *program* in the file. Before it, the modal treatment printed *Flauti, Oboi, Corni* and played programs 40–43 — formally consistent, because both projections read the model, and semantically lying. Artifacts written at version 1 remain internally consistent and still verify against each other; they no longer match anything written at version 2, and `exeviz verify` says so rather than shrugging. That is exactly what the number is for.

### 13.3 Treatments

A treatment is a property of the `Score`, so each one engraves *and* plays; the page always matches its audio. The default is **`modal`**.

| treatment | what it does | measured |
|---|---|---|
| `literal` | the control: no harmonic plan at all — six independent lines, each following its own opcode gestures, colliding wherever they collide | 28–33% of simultaneities dissonant, 10–12% semitones or tritones |
| **`modal`** *(default)* | every bar carries a triad read off its own opcode mixture; on-beat notes are chord tones, off-beat notes may pass between them, a leap is answered by a step the other way | dissonance 3–10%, harsh intervals 1–5%, stepwise motion still ~half |
| `ambient` | note values multiplied 3–5×, tempo roughly halved, a bass pedal on the section's chord root, only staves with real mass entering | 1.6–4.3 notes/s, 97–100% consonant |
| `rhythmic` | pitch collapsed to five steps per stave and snapped to the pentatonic — which contains no semitone and no tritone, so whatever six staves happen to sound together cannot clash and nothing is left to attend to but the instruction lengths | 10–35 notes/s, **0% harsh intervals**, 52–55% leaps |

`literal` exists to be compared against: if `modal` does not sound better than `literal`, the harmonic plan is not doing anything.

**The chord is chosen by lift, not by dominance**, and this is the single most consequential rule in the modal treatment. `mov` is the plurality of nearly every window, so a dominance rule gives every bar the same triad and the harmony never moves — measurably: under dominance one piece spent 71% of its notes on three pitch classes, one chord for 56 seconds; under lift (which opcode class is unusually present in *this* window compared with the binary as a whole) it spends 54%, spread over a progression. Nothing generic is imported: the chord is the binary's, only the constraint is ours.

**The core mapping**, shared by all four treatments:

| musical dimension | feature | rule |
|---|---|---|
| note value | `Function::len_hist` | instruction length 1–15 → ticks `[1,1,2,2,3,3,4,4,6,6,8,8,12,16,16]`, scaled by the stave's pace |
| the time axis | `CodeTexture` span `instr_count` | bar boundaries at equal **instruction** counts, not equal addresses |
| stave assignment | `call_edges` + `opclass_mix` | 0.64 × call-hierarchy position + 0.36 × opcode timbre, banded at equal instruction mass |
| melodic motion | `opclass_mix_b64` | each class is a gesture: `mov`/`arith` step, `shift` a third, `call` leaps a fifth up, `ret` falls a fifth and turns the line round, `jump` turns it downward, `nop` repeats |
| who plays, how much | share of the window's instructions | a stave's share × stave count, so an average part plays most of the bar; an absent stratum is a whole-bar rest |
| where a line enters | where that stave's code starts in the window | an instrument enters where its stratum enters |
| dynamics | `EntropyCurve::mean_q` over the bar's file range | 3.9 bits → *pp*, 6.5 → *ff*; printed only on change, at most one in five bars; a two-level swing draws a hairpin |
| repeat marks | `loop_depth_max` of the bar's dominant function | ≥ 5 closes a repeat, ≥ 6 opens one, ≥ 7 adds a first-time bar |
| ornaments | `cyclomatic`, `branch_count` | slurs over beamed groups when branch density is low, staccato and accents when high, a trill on a long note in a very complex function |
| tempo | share of functions containing loops | 36% looping → *Presto agitato*; 3% → *Adagio*; then trimmed by mean instruction length |
| metre | whole-binary branch rate | > 11% conditional branches → 3/4, else 4/4 |
| key | whole-file entropy mean | magnitude 1–5, sharps above 6 bits and flats below; sharps title the piece *major*, flats *minor* |
| movements | executable `TextureRun`s ≥ 4 spans | a double barline and a new tempo heading at each code section |
| number of staves | longest chain in the call graph | clamped to 4–6 |
| plate number | `identity.fingerprint[..10]` | bottom centre, where an engraver puts it |

Two of those rows are the result of a failed first attempt and should not be re-litigated without reading this.

**Call depth, honestly.** "Depth below the entry point" is useless on real binaries: `_start` calls `__libc_start_main`, which is an *import*, so a descent from the entry point stops after one node, and one measured DLL has 2,621 functions with no local caller at all. What works is depth from *every* root balanced against height above *every* leaf — `d/(d+h)` — which puts top-level callers on top and the small leaf helpers everything calls in the bass. 909 functions in one subject and 2,333 in another have no local edge at all and no hierarchy position to speak of, which is why the blend is 0.64/0.36 rather than 1.0/0.0, and why the band boundaries are then cut at **equal instruction mass** — an orchestrator does not hand three quarters of the notes to the violas because that is where the ranking fell.

**The instruction clock.** Using the address axis directly made one subject spend the front of its page nearly silent, because the front of its `.text` is a field of thin export thunks. Re-cutting bar boundaries at equal instruction counts shortens that. Measured at the shipped constants on `kernel32.dll` (§11.8.1 rule 4), the thin opening — leading bars in which at least half the staves rest — is **six bars under the address axis and four under the instruction clock**, and the page is full from the fifth bar rather than the seventh; the silent-stave profiles are `3/6 4/6 5/6 4/6 4/6 3/6` against `3/6 4/6 5/6 4/6 0/6 0/6`. The "first seven bars … collapses that to three" this paragraph carried is the prototype's, at its own bar count and tempo: the mechanism and the direction survive re-measurement and the two numbers do not. The opening is thinned rather than bass-only — those thunks are leaves, so the weight is low — and it *opens* rather than stalls.

### 13.4 Orchestrations

**Who plays is part of the music, not a playback flag**, because a playback flag would let the page and the audio disagree. `Orchestration` is a field on `Score`; each supplies **five register bands with four candidate instruments each**; a stave takes the band its tessitura falls in and picks within that band by the opcode family dominating its own functions — so *which* instrument plays remains a readout of the binary. Each candidate carries its **name, its abbreviation and its General MIDI program in one record**, so the label the page prints and the program the file sends cannot come apart.

Eight editions ship — `strings`, `winds`, `brass`, `bells`, `choir`, `early`, `piano`, `tutti` — plus `auto`, which takes the treatment's own default. All eight sound at written pitch (`octave: 0`), which makes the axis a pure timbre comparison: identical pitches and rhythms throughout, asserted by a test. Transposing for an instrument's range would be perfectly legitimate and would change the sounding pitches, therefore the model, therefore the digest: a different *edition*, not a different recording. The field exists (`StaveSpec::octave`) and is already in the digest.

Measured spread (spectral centroid on one subject, same notes throughout): brass 3524 Hz, strings 2667, early 2412, tutti 1856, choir 1751, bells 1263, winds 1058, piano 872. **A four-fold spread — the orchestration axis moves the sound much further than the soundfont axis does** (four banks span 1652–2667 Hz), which is worth knowing before spending 32 MB on a different bank.

### 13.5 Length, and how it is bounded

A page is one page. The bar count is chosen so that the plate is full *and* the piece runs under **84 seconds**; when the tempo is slow the second constraint bites first, and the answer is the engraver's own — fewer systems, larger staves, wider bars. One measured piece is ten bars of Largo printed large.

**Fewer bars is not less binary.** A bar is a quantile of the whole instruction stream, so a shorter piece samples the same program more coarsely; it never truncates it. Every piece covers its binary end to end.

### 13.6 The synth stack

```
Features ──(score::build — pure, deterministic, versioned)──> Score
                                                                ├──> engraved PNG (§7.13)
                                                                ├──> standard MIDI (format 1)
                                                                └──> WAV: builtin | sampled
```

**MIDI** is a normal format-1 file: one track per stave, named, with its own channel, tempo, metre and key, plus the stamps as text meta events. It is the hand-off point for anyone with a better sampler than ours, and the design says so in the CLI help rather than pretending the in-tool audio is the destination.

**`--synth builtin`** is the zero-asset fallback: eight harmonics, an ADSR, a little vibrato and a Schroeder reverb, all table-driven `f64`, reading the *note list* (not the encoded MIDI). It will not be mistaken for an orchestra, and the same bytes come out on every machine with no assets whatsoever.

**`--synth sampled`** is the default whenever a soundfont is given, and it renders **the MIDI file, not the note list** — the very bytes the exporter produced — so the audio is provably a performance of the file the user was handed. It uses the vendored `rustysynth` (§2.4.5). Why that crate, from an audit rather than from reputation:

- **No clock, no threads, no entropy.** Nothing in it reads the time, spawns anything, or touches an RNG.
- **Its one `HashMap` never decides anything.** `Synthesizer::preset_lookup` is inserted into at construction and fetched by key at note-on; it is never iterated (verified by grep for every iteration method). Hash order cannot reach a sample. This was the disqualifying case to check for, and it does not apply.
- **The phase accumulator is 64-bit fixed point**, not float, so the one place where error would compound over minutes cannot.
- **`oxisynth` was rejected on evidence**: it calls `rand::random()` in its 16-bit output path — ambient-entropy dither, non-reproducible by construction.

Three constants are **output-defining** and therefore normative: block size **64** (envelopes, filters and pan update per block, so a different block size is a different rendering), peak normalisation **0.89**, tail **2.5 s** of silence after the sequence ends so reverb and release are not cut off. A fourth is output-defining for a subtler reason: **maximum polyphony 256**, raised from rustysynth's default of 64. A voice lives through its release tail, so a mallet part at 35 notes a second keeps far more voices alive than it has notes sounding; at 64 the whole-score pass steals voices while each six-times-sparser stem does not, and the stems then fail to reconstruct the mix by 29 dB in places. At 256 the gap closes to −85 dBFS. This is the kind of constant that looks like tuning and is arithmetic.

Known fidelity gap, measured rather than assumed: against `fluidsynth` on the same MIDI and the same soundfont, the in-tree render matches to an energy-envelope correlation of **0.98–0.99** and within a decibel per band except above 4 kHz, where it is **1.7 dB darker** — because rustysynth interpolates samples linearly while fluidsynth defaults to 4th-order, and linear interpolation is a gentle low-pass. Turning both reverbs off narrows the top-octave gap to 0.47 dB and lifts the envelope correlation to 0.992, so most of the audible difference is the two reverb units rather than the two synthesisers. A cubic interpolator in the vendored copy is about thirty lines in one function and would not affect determinism; it is not v1.

### 13.7 The soundfont: fetched, pinned, never vendored

**Default: GeneralUser GS 2.0.3**, `sha256 9575028c7a1f589f5770fccc8cff2734566af40cd26ed836944e9a5152688cfe`, 32,319,396 bytes. It is the smallest bank that is permissively licensed, loads in our reader, and sounds best — three constraints, one answer:

| bank | size | licence | verdict |
|---|---|---|---|
| **GeneralUser GS 2.0.3** | 32 MB | custom permissive; no attribution required, the only request is not to hot-link the author's downloads | **the default** |
| MuseScore_General 0.2 | 215 MB | MIT (carry the acknowledgements) | fine, 6.7× the size for a darker sound |
| FluidR3_GM | 148 MB | MIT | fine, same objection |
| TimGM6mb | 5.7 MB | **GPL-2.0** | **rejected**: copyleft in a permissively licensed project |
| Vintage Dreams Waves v2 | 0.3 MB | freeware, **no sale** permitted | rejected twice over — the licence, and our reader refuses the file |

Two findings worth carrying. GeneralUser has **four to ten times the energy above 4 kHz** of the other three, which is very likely why it was preferred on listening. And the tiny bank failed for a second, independent reason: rustysynth validates every instrument region's sample and loop offsets against the length of the wave data and rejects the file if any is out of range, where fluidsynth loads it happily and clamps silently — **whatever we pin must pass a stricter reader than fluidsynth's.** `.sf3` banks are rejected outright: they store samples as Ogg Vorbis, our reader refuses them by design, and adding a Vorbis decoder to the audio path is a far larger determinism surface than a larger download.

**The mechanism: a committed manifest, a fetch script, and enforcement in the tool.**

- `assets/soundfonts.toml` — for each named bank: name, version, URL, byte size, SHA-256, licence, SPDX identifier where one exists, and a note. Committed; **no soundfont is ever committed.**
- `scripts/fetch-soundfont.sh [name]` — downloads to `${XDG_DATA_HOME:-$HOME/.local/share}/exeviz/soundfonts/<name>.sf2`, verifies the SHA-256 against the manifest, and refuses to leave a file behind on mismatch. It is a script rather than tool code because a network client in `exeviz-render` or `exeviz-cli` would add a TLS stack to a crate whose dependency policy exists to keep the output path auditable (§2.3 bans it explicitly).
- **The tool never fetches.** `--soundfont PATH` names a file; `--soundfont-sha256 HEX` refuses to render unless it hashes to that value (exit 3, printing both hashes). With no `--soundfont`, `--synth auto` looks in the manifest's default location and, finding a file, **checks it against the manifest hash and refuses on mismatch** — a resolved path is a convenience, and a convenience that could silently substitute a different instrument set is not one. Finding nothing, it falls back to `builtin` with a stderr note.

Why not vendor: 32 MB of binary neither authored by nor licensed as exeviz, doubling the repository, for a guarantee the hash pin already gives — *this file or nothing*. The one thing vendoring would buy is offline first-run, and the built-in synth already covers that with no assets at all.

**The hash is recorded in the output.** Every sampled WAV carries a RIFF `LIST`/`INFO` chunk with title, artist, encoder, and an `ICMT` comment carrying the score digest, score version, treatment, fingerprint, synth name, soundfont filename and soundfont SHA-256; `IKEY` carries the loop geometry (§13.9). Same discipline as the page and the MIDI: the score digest says *which piece*, the soundfont hash says *which instruments*, and a listener can check both with `sha256sum` and `ffprobe`.

### 13.8 `exeviz verify`

```
exeviz verify page.png piece.mid
```

Reads the `tEXt` chunks from the PNG and the text meta events from the MIDI and compares **six stamps** — `tool_version`, `fingerprint`, `score_version`, `treatment`, `orchestration`, `score_digest` — **in §7.4.4's chunk order**, which is also the order it reports them in, so the document defines one order for the six strings rather than three. A seventh, `soundfont_sha256`, is compared when either artifact carries it (§13.1). Exit 0 when they all agree, **exit 6** naming the ones that do not.

The digest is the strong one — BLAKE3 of the model's canonical JSON, first 16 hex characters — because two artifacts carrying the same digest were made from *the same notes*, not merely from the same binary and version. The other five are there so that a mismatch is *diagnosable*: "these differ" is much less useful than "you engraved this at `SCORE_VERSION` 1 and exported it at 2".

Orchestration is compared even though the digest subsumes it, for the same reason, and this is a deliberate extension of the five-stamp set the prototype shipped: a different edition is the most likely reason for a mismatch in practice, and naming it costs one row.

### 13.9 Producer mode

The gallery is about pages to frame; producer mode is about material to use. It ships, and it obeys the same invariant: **every producer flag that changes the music enters the `Score`**, so the page prints the instruments the file plays and the digest moves with them. A custom instrument set is not a playback override; it is a different edition of the piece.

- **`exeviz instruments`** enumerates what there is to choose from, from the soundfont rather than from an assumption: GeneralUser GS has **287** presets, not 128, and its program 0 is called *Grand Piano*, not *Acoustic Grand Piano*. With `--features` it also prints the staves of that binary's score, because how many there are depends on its call graph.
- **`--instrument STAVE=PRESET`**, repeatable. A number is a General MIDI program; anything else is matched against the soundfont's preset names — which is the one path in the whole pipeline where an external asset reaches the *model*, so a render that uses it stamps the bank's SHA-256 into the page and the MIDI and §13.1's guarantee is qualified accordingly. **An exact name wins; otherwise every substring match is a candidate and more than one is an error listing them.** `--instrument 0=bass` must not silently give you a bassoon — which is what a "prefer the unique prefix" rule did until a test caught it.
- **`--stave-name STAVE=NAME`**, repeatable: what the page prints and the MIDI track is called, together.
- **`--bpm N`** forces the tempo (the derived one is whatever the binary's loop density says, which is rarely a round number). **`--bars N`** forces the bar count — and because a bar is a quantile of the whole instruction stream, eight bars samples the same binary more coarsely rather than truncating it; the page re-shapes itself. **`--loop`** suppresses the closing cadence so the last bar leads back to the first.
- **`--stems`** writes the mix plus one WAV per stave, named `<stem>-<treatment>.<n>-<slug>.wav`. Each stem is a **real performance of one part** — the same conductor track with one instrument, not a muted mix — so it carries the same tempo, metre and key and lands on a DAW's grid without nudging. **The stems sum to the mix**: every stem is scaled by one gain shared with the mix, and the reconstruction residual is measured at **−85 dBFS** (the remaining gap is voice-stealing behaviour at the polyphony ceiling, §13.6; the pure-arithmetic residual is `f64` epsilon at −313 dBFS). A test asserts it on three different scores.
- Every sampled WAV records the loop geometry in `IKEY` (`120 bpm; 8 bars of 4/4; loop 16.000 s`), because the audio necessarily runs longer than the loop — there is a reverb tail after the last bar, and cutting it would click.

**Deliberately not built**, each for a stated reason: percussion kits (bank 128 needs a bank-select controller *and* channel 10, which means a `bank` field in the model and another `SCORE_VERSION` bump — General MIDI's programs 112–119 give real percussion timbres on an ordinary channel meanwhile); `.sf3` support (§13.7); `--seconds` (`--bars` and `--bpm` determine it, and loops are counted in bars); per-stave volume, pan and sends (that is what a mixer is for, and you have stems); time-stretching, transposition and swing (all change the notes, so they would be *treatments*, not settings).

### 13.10 What is still wrong, and what would fix it

Recorded here rather than in a commit message, because each is a design limitation rather than a defect:

- **The note order is seeded; only the statistics are data.** The sidecar carries `len_hist` per function and per-256-byte instruction counts — it does not carry the instruction *sequence*. So a bar's distribution of durations is exactly that function's distribution, and the order comes from fingerprint-seeded indexed noise. Every note is drawn from the right urn; no note is a specific instruction. **The fix is a schema field** — a quantised instruction-length sequence per span — and nothing else in the pipeline would change. It is an Open Question rather than a v1 item because it costs sidecar bytes on every input to benefit one plate (§ Open Questions).
- **Harmonic rhythm is uniform.** One chord per bar in modal, one per four in ambient, and no phrase structure over the top — no half cadence at the eighth bar, no preparation of the ending. A chord *plan* per section, rather than a chord per window, is the single biggest musical thing still missing.
- **The last bar is a convention.** Every piece ends on a held chord; the chord is the last window's own triad, so it is still the binary's, but the *holding* is authored. Without it the recordings stop rather than end.
- **Six voices is a lot of independent counterpoint.** Even in modal, six lines moving at once is thick; a treatment that thinned the texture — real orchestration, soloists — would probably be more listenable than any of the four.
- **Accidentals are decorative**: they mark rare opcode classes (crypto, system, mul/div, SIMD-fp) and are not consistent with the key signature.
- **No ties, no tuplets, no multi-voice staves, no clef changes, no cautionary accidentals.** Each is a day of work and none of them is missed at page scale.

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
14. **Palette is per plate; the shared machinery is not** (§7.2.5, §7.4.2). Every one of the twelve prototypes abandoned or partly abandoned the eight shared Oklch families, and for good reasons rather than careless ones — sediment's colour is *computed* from the Michel-Lévy chart, marbling needs six saturated traditional dyes, manuscript needs six pigments and nothing else. The families survive as the tapestry's palette and as the standing offer to any plate that wants a family choice; what stays shared is the Oklch conversion, the normative gamut mapper, the hue nudge and the bounded chroma perturbation, because that is where the determinism lives. The cost is real and named: two plates of the same binary no longer share a colour family.
15. **Each plate addresses the space where its statement is truthful** (§7.3.2, §4.8). The tapestry and cartography address file offsets, because the file view is total and gap-free; specimen, interference, orrery and murmuration address VAs, because that is where code structure lives; and `astrograph` addresses the orrery's own axis, through the same promoted projection, so the pair cannot disagree about where a byte is **on the axis** (§7.16.1) — they do disagree about where it lands on the *canvas*, by a median of 5.4% of the disc radius — 82 px at 2048² at the shipped crop (§7.16.1) — because each draws its own warp and §6.1 keys a seed to `(plate, layer)`. One shared `AddressMap` translates between offsets and VAs, so six plates cannot disagree about where a function is.
16. **Static renders first; serializable `Features` makes a viewer additive; poster furniture with text-as-paths** (§1.5, §7.4.5). The sidecar is the API a future interactive viewer consumes; nothing in v1 needs rework for it.
17. **Thirteen plates ship; the mandala is dropped** (§1.3, §7). Twelve directions were prototyped after the first tapestry was rejected and all twelve succeeded, which is a stronger result than picking two; the thirteenth (§7.16) is the orrery in another medium, designed against that shipped plate rather than from a prototype of its own, and its own section carries the one measurement its case rests on and the test that decides whether it joins at all. The mandala is not among them: a ring of section arcs with bundled chords through the hub is a data-to-pixel mapping with a circular frame, which is the thing that failed.
18. **Process, not projection** (§7.2.1). A plate simulates or constructs a process whose output is beautiful on its own terms and takes every parameter from `Features`. This is the diagnosis of the first rejection made into a rule, and it is why the best passages in the gallery — the extinction crosses, the caustic cusps, the twill diagonal, the concentric suminagashi rings — are the parts nobody designed.
19. **Composition may be authored; evidence may not** (§7.2.2). The frame, the symmetry group, the vantage and the working order are the plate's; the set of marks, their data and their placement are the binary's. Each plate carries an explicit *Authored* list so the line is auditable rather than implied.
20. **The sparse-subject rule, and a flatness gate that knows what it can measure** (§7.2.3, §11.11). A mark family whose *population* scales with a `Features` count is sized against a gauge in that count; fixed-population families (rules, hairlines, grain, engraving primitives) stay in canvas units. Surplus canvas is filled from second-tier `Features` fields, never from invention. The flatness gate ships as a **per-plate frozen regression test**, not a cross-plate quality bar: measured over twelve plates × three subjects, the proposed bar of 6.0/20% passes three and fails nine, and no repair rescues it — under all six statistics tried, the shipping minimum sits below the rejected plate's minimum, and a control render of v1's colour model on v2's geometry is statistically indistinguishable from two plates that shipped. The finding behind that is the useful part: v1 was rejected for being flat *where it claimed data was*, and no image statistic can see a claim.
21. **`FOUNDATION_VERSION` for shared render changes** (§2.5, §11.9). With thirteen plates, a one-glyph font change would otherwise mean thirteen `PLATE_VERSION` bumps, twelve of them lying. One number covers the shared layer, licenses regeneration of all 143 pixel goldens, and touches no plate's own version.
22. **`bytes.value_curve` added at `FEATURES_FORMAT_VERSION` 2** (§3.4.1). Per-window byte mean and MAD, bounded at 175 KB base64 for any input, riding the existing fused pass at no extra traversal. It buys +13–31% measured local texture on the tapestry and, more importantly, retires the one term in that plate that was decoration standing in for data.
23. **One musical model, two projections; `SCORE_VERSION` at 2** (§13.1, §13.2). The page, the MIDI and the audio are projections of one `Score`; neither projection makes a musical decision. Cross-version drift is made detectable rather than prevented: six stamps in both artifacts and `exeviz verify` with exit 6.
24. **Sampled audio in-tree; the soundfont fetched and hash-pinned, never vendored** (§2.4.5, §13.6, §13.7). Nothing about *samples* is non-deterministic — only fetching them from the environment is — so the synthesiser is vendored and libm-patched, and the bank is named by a committed manifest and enforced by SHA-256. GeneralUser GS 2.0.3 is the default: permissively licensed, 32 MB, loads in a reader stricter than fluidsynth's, and the brightest of the four measured.
25. **The 1 s render budget is retired for a ceiling in the low minutes** (§12.1). ≤ 120 s per plate at 2048², a hard memory bound of 256 MiB + 48 bytes/pixel, and a ≤ 10 minute budget for the whole registry. Holding 1 s would have meant rejecting the three plates that most obviously escape the chart idiom, in exchange for a number nobody needs: a poster is not rendered in a hot loop.
26. **Dual licence, MIT OR Apache-2.0.** Committed, with every dependency permissive and no copyleft in the tree. This is why TimGM6mb (GPL-2.0) is rejected as a default soundfont despite being what was first listened to, and why `third_party/rustysynth` (MIT) is vendorable at all.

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

### 14.3 Version constants (current)

`FEATURES_FORMAT_VERSION = 2` (the `value_curve` addition, §3.4.1) · `ANALYSIS_VERSION = 6` (same change; the constant is monotonic and the tree reached 5 across PRs 4–8, so PR 12's bump is 5 → 6 — the PR plan's "`ANALYSIS_VERSION` 2" was this section's own numbering from a draft in which PR 12 followed PR 4) · `NORMALIZATION_VERSION = 1` (frozen; identity is untouched by anything in this revision) · `FOUNDATION_VERSION = 2` (PR 14b: the stroke font's closed contours) · `SCORE_VERSION = 2` · `PLATE_VERSION`: tapestry **2**, every other plate **1** (including `astrograph`, which is specified at 1 and unimplemented).

### 14.4 Crate versions

`object` 0.39 (`default-features = false, features = ["read_core", "elf", "pe", "std"]` — §2.3) · `iced-x86` 1.21 · `gimli` 0.31 (`.eh_frame` FDE parsing, canonical phase-1 seed — §4.4.2) · `tiny-skia` 0.12 (`default-features = false, features = ["no-std-float", "simd"]` — the float backend, not packaging: §2.3, §10.11) · `blake3` 1.8 · `rand_chacha` 0.10 · `palette` 0.7 (`default-features = false, features = ["libm"]` — §2.3) · `libm` 0.2 · `png` 0.17 · `serde`/`serde_json` 1 · `base64` 0.22 · `clap` 4 · `rayon` 1 · `sha2` 0.10 (soundfont pinning) · `rustysynth` 1.3.6 **vendored and libm-patched** at `third_party/rustysynth`, behind `exeviz-render`'s `sampled` feature (§2.4.5) · dev: `criterion`, `cargo-fuzz`. Planned: `capstone` 0.14 (ARM/RISC-V Tier 2). All pinned by the committed `Cargo.lock`; the workspace `rust-version` is CI-checked on its own leg.

### 14.5 Licensing

exeviz is dual licensed **MIT OR Apache-2.0**, at the user's option, with both texts committed at the repository root. Every dependency is permissive; there is no copyleft in the tree, and that is a constraint rather than an observation — it is why `third_party/rustysynth` (MIT) can be vendored (§2.4.5) and why TimGM6mb (GPL-2.0) is rejected as the default soundfont despite being the bank the sound was first judged on (§13.7). Soundfonts are fetched rather than vendored and carry their own terms; the manifest records each bank's licence and SPDX identifier alongside its hash, so the question is answerable from the repository without a download.

One disclosure the default bank's own author makes, and which is passed on rather than buried: some GeneralUser GS samples came from free SoundFont sites years ago and he cannot be certain of every origin, while noting no complaint since 2000. That is more disclosure than most banks give, and it is a small real risk to be aware of before commercial use.

### 14.6 Glossary

**Canonical set** — phase-1 discovered functions, `fingerprint_member = true` (§4.4.2). **Sidecar** — the canonical compact JSON serialization of `Features`. **Lane** — one MinHash slot of the sketch (§5.5). **Layer seed** — KDF-derived 256-bit seed per (plate, layer) (§6.1). **Golden** — committed expected output (bytes or hash) for a fixture.

---

## Resolved Questions

The seven questions this design originally left open were decided by the user and are folded into the body sections cited. Two of them have since been overtaken by the plate rewrite, and are marked rather than deleted, because a reader who finds `--arc-weighting` in an old script deserves to find out here what happened to it.

1. **Sketch tuning → resolved: 8 lanes / 6-of-8, validated by corpus calibration in PR 8 before `NORMALIZATION_VERSION` 1 froze.** Done: across the calibration corpus, pairs differing by ≤ 5% agreed on ≥ 6/8 lanes in 100% of cases against an acceptance criterion of 90%, and unrelated pairs agreed 0.3% of the time against a criterion of ≤ 1%. `NORMALIZATION_VERSION` 1 is frozen.
2. **Palette control points → resolved, and now *per plate*.** The original decision — proof all eight families in print, sign off per family, freeze before the first goldens — stands for the families themselves (§7.4.2) and generalises: **every plate's palette, authored or computed, is proofed at 2048² and signed off before that plate's goldens are cut** (§7.2.5). Screen-tuned colour routinely fails on paper, and twelve of the thirteen plates now carry their own — the proof matters most on §7.16, whose colours nobody has yet seen on any surface.
3. **gimli `.eh_frame` → resolved: promoted into v1 canonical discovery** (§4.4.2, §4.4.4). Landed in PR 5 before the identity freeze, at zero identity cost. Dogfooding confirms the payoff: on a stripped `/usr/bin/ls`, discovery finds 325 canonical functions against 322 FDEs.
4. **Mandala arc weighting → *void*.** The mandala is dropped (§1.3), so `ArcWeighting`, `--arc-weighting` and the one 512² proportional golden go with it (§7.1, §8.2, §11.3). Nothing replaces the flag: no surviving plate has a section-arc geometry to weight, and the two plates that do fold the address space (orrery's weighted axis, cartography's Hilbert domain) make that choice from measurement rather than from a flag.
5. **Raw salvage → resolved and generalised: strict default, `--raw-salvage` mode ships.** Unidentifiable containers still exit 3 by default (§9.1). What changed is the render side: "tapestry-only" becomes "the byte-tier plates" (§7.1, §4.10), which is the same rule stated in a way that scales, and code-tier plates under `--raw-salvage` are a usage error.
6. **Tapestry furniture default → resolved, and now a three-way property.** The shared band remains the default for the plate that uses it, and `FurnitureMode` (§7.4.5) records that twelve plates carry an integral cartouche or none at all, so `--no-furniture` has a defined meaning everywhere instead of silently doing nothing on some of them.
7. **Target triples → resolved: full set in v1.** `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`, one shared golden set, divergence treated as a determinism bug (§10.9). Unchanged, and now covering MIDI and WAV goldens as well as PNGs.

Three further decisions were taken during the prototype round and are recorded here as settled rather than open: **all twelve plates ship** (§1.3); **the score plate's defaults are `modal`, `early`-derived orchestration selection via `auto`, and GeneralUser GS 2.0.3** (§13.3, §13.4, §13.7); and **the licence is MIT OR Apache-2.0**, already committed.

---

## Unvalidated in this revision

Every place where this document changes a prototype's behaviour without a render behind it, and the PR
that validates it. The list exists because the Open Questions below are all taste or scope calls, and a
reader triaging this document should spend attention here instead: these are the changes that can
produce a bad plate.

| change | § | why it changed | validated by |
|---|---|---|---|
| girih's symmetry order moves from `fingerprint[16]` to sketch lane 2 | §7.14 | the intervening "measured" rule was degenerate on a 22-binary corpus, and a fingerprint byte destroys family resemblance | PR 14 — a render of all three demo subjects, and a check that the three orders are not all the same across the fixture corpus |
| girih's palette drops `fingerprint[2]`, leaving lane 0 alone | §7.14 | same reason; a scheme that changes on every rebuild is not a resemblance | PR 14 |
| girih's **grid offsets** move from the prototype's `sketch[j mod 8]` folded as `(lane mod 100_003)/100_003` to lanes 4–7 with a `splitmix64(lane ⊕ j)` mixing step | §7.14 | forced twice over: the prototype's lanes 0–3 collide with §6.4's fixed meanings, and reusing a lane unmixed would make `γ₄ = γ₀`, collapsing two grid families into one. **This changes every `γ_j`, so every panel's tiling differs from the approved render** — a larger change than the palette, which is already on this list | PR 14, the same render |
| ~~specimen's head fraction (~12%), head size and doubled harmonic amplitude~~ | §7.5 | the prototype's own top recommendation, arrived at by arithmetic between two named failure modes | **PR 17 — settled**: 12% and 0.88 froze; "head size in proportion" resolved to the *area* reading by the rendered ink, with both readings in the code so the comparison re-runs. 0.88 rests on the **clamp rate**: the differentiation curve plateaus over 0.77–1.10 and reverses on half the head family, so no maximum is claimed |
| ~~specimen's filament dart count (32) and separation (0.6 gauge)~~ | §7.5 | the collision constraint is right; the numbers are not measured | **PR 17 — settled**: both kept. The separation is measured (12 of 32 darts at 0.6 against 26 at 0.09, and no accepted pair inside the distance); the **count** was chosen by eye on the crops and §7.5 says so — 16/32/64 keep 9/12/21 filaments on the same head |
| the tapestry's value-curve read | §7.3.4 | specified as interpolated, which is what the +31%/+13% measurement used; the surrounding entropy rule is a coverage-weighted mean and an implementer could reasonably have copied it | PR 13 — re-measure the block-σ delta with the specified read |
| the sparse fixture's envelope | §11.1 | the regime is right (it is `ls`'s); no plate has rendered *this* fixture, which does not exist yet | PR 11 generates it, PR 13 onward render it |
| the flatness gate's frozen pairs | §11.11 | the published table is measured on prototype renders at 2048²; the frozen values will come from 512² fast-set renders of the merged plates | each plate's own PR |
| **the whole of `astrograph`** | §7.16 | the thirteenth plate has never been drawn. Every figure in §7.16 is measured — on the orrery's projection, its tone field, its star statistic and its clustering — and none of them is measured on this plate's picture, because there is not one. Its case rests on a single measurement (§7.16.6) | **PR 33a**: take the shipped orrery, replace its ink with light, render the three dogfooding subjects and the sparse fixture at 2048², and run §7.16.6's join test — **condition A**, the median pairwise distance between the 64 luminance-normalised patch colours, needing **≥ 6 sRGB code values on three of four subjects**, with **condition B** (the hue channel's between-patch variance share against a *spatially permuted* entropy field, +25 points) as the wiring assertion beside it. A fail is a withdrawal, not a re-tune. Only then the promotion (§7.16.1), then the plate, then a golden |

Two items are on this list *because* they were taken off the risk pile rather than added to it:
murmuration's derived wind is now v2 (§7.15) and six plates' layer names are now the prototypes' own
(§6.1), so neither ships unrendered. **The thirteenth plate is on it for the opposite reason and is
the largest single item here**: everything else on this list is a named change to a drawn picture,
and that row is a picture nobody has drawn. It is one row rather than one per mark because the risk
is not in any mark — each is measured against the shipped plate in §7.16 — it is in whether a
photographic treatment of a sky that already works is worth a thirteenth registry entry, and no
measurement in this document answers that. **The difference from the round before is that answering
it is now cheap**: the orrery renders in three seconds from a committed sidecar, so the prototype is
an afternoon rather than a plate.

---

## Open Questions

Six things this document deliberately does not decide, because each is a judgment call that belongs to the user rather than to the architecture. Every one has a stated interim position, so nothing is blocked while they are open.

1. **Ground variants.** Two plates were prototyped with two grounds each: specimen as sepia-on-paper and as pale line-work on a dark ground, orrery as aged paper and as deep indigo. Its author's verdict on the latter was that "the indigo ground is arguably the better *image*, and the paper ground is the better *engraving*". **Interim position: one ground per plate — specimen sepia, orrery paper — because variants double the golden set, dilute the series, and turn a twelve-plate registry into a fourteen-entry one.** Switching either is a one-line change now and a `PLATE_VERSION` bump after goldens are cut, so the cheap moment to change your mind is before the plate merges.
2. **Should `exeviz` fetch the soundfont itself?** §13.7 specifies a committed manifest plus `scripts/fetch-soundfont.sh`, with the tool verifying a hash it is given and never opening a socket. The alternative — `exeviz soundfont fetch` — is friendlier by exactly one command and costs an HTTP/TLS dependency in a crate whose dependency policy exists to keep the output path auditable. **Interim position: the script.** This is a taste call about first-run experience, not an architectural one.
3. **A literal instruction-length sequence in the schema.** Today the score's note *order* is fingerprint-seeded and only its *statistics* are data (§13.10): every note is drawn from the right urn, and no note is a specific instruction. A `Features` field carrying a quantised instruction-length sequence per span would make the rhythm literal and nothing else in the pipeline would change. **Interim position: not in v1** — it costs sidecar bytes on every input to benefit one plate, unlike `value_curve`, which is bounded at 175 KB and benefits the default plate. If the answer is yes, it is a `FEATURES_FORMAT_VERSION` + `ANALYSIS_VERSION` + `SCORE_VERSION` event and wants to land in the same window as any other schema change.
4. **Percussion kits in producer mode.** `--instrument` reaches melodic bank 0 only. True kits need a bank-select controller *and* MIDI channel 10, which means a `bank` field in the model and another `SCORE_VERSION` bump. **Interim position: General MIDI programs 112–119 (steel drums, woodblock, taiko, melodic tom, synth drum) give real percussion timbres on an ordinary channel, and anyone who wants a drum plugin can import the MIDI.**
5. **Does `--plate all` include the `Slow` plates by default?** Thirteen plates at 2048² is a few minutes, dominated by three of them. **Interim position: yes, all thirteen, with a stderr warning naming the cost before it starts** — surprising a user with four minutes is better than surprising them with a missing plate. The alternative is `--plate all` meaning "the ten fast ones" plus `--plate every`, which is a worse name for a real distinction.
6. **How far to take the data-driven composition successors.** §7.2.2 accepts four authored compositional decisions as house style and names a data-driven successor for two of them (specimen's near-symmetry by pairing components of similar weight at mirrored bearings; murmuration's choice among framings by the flock's own asymmetry). Both are real work and both would change every pixel of their plate. **Interim position: v2, not v1** — the authored versions are defensible, documented and good-looking, and the successors are improvements rather than corrections.

---

## PR Plan

### Where the tree is

PRs 1–9 are merged. **PR 10 (Hilbert tapestry + `render`/`plates` CLI + the golden and determinism harnesses) is complete and reviewed but unmerged**, and its plate is superseded by the v2 rescue (§7.3). It merges anyway, as reviewed: it carries the `render` and `plates` subcommands, the golden-image harness, the cross-process determinism harness, the render-from-sidecar B1 equality test, the Hilbert machinery and the `AddressMap` — every one of which the other eleven plates depend on — and re-reviewing a squashed PR-10-plus-rescue would throw away a completed review to save one `PLATE_VERSION` bump. The rescue then lands as its own PR, which is also the first real exercise of §11.9's coupling rule.

The twelve plate prototypes live in twelve git worktrees, **all branched from PR 10's head commit, and every one of them appends to `exeviz-render/src/plates/mod.rs`**. They conflict by construction, in exactly one place, and the plan below is shaped around that fact.

### How the conflicts are handled

Four rules, applied to every plate PR:

1. **A plate PR touches four registry lines, one in each of §7.1's four blocks, at a position declared there.** Because the order is fixed in advance rather than by arrival, and because the shipped form carries no array length to collide over, two branches conflict only where their lines are adjacent, and the resolution is always "both lines, in the declared order" — a ten-second rebase rather than a merge strategy or a design discussion.
2. **The foundation lands first and once.** Six prototypes wrote their own value noise, four their own sub-pixel splat, three their own tone mapping. PR 11 extracts `field/` and `tone/` from the prototypes *before* any plate merges, so each plate PR deletes its private copy on rebase instead of shipping a twelfth duplicate — and so that a shared numeric never has two implementations that can disagree about a golden (§11.9's third row).
3. **Each plate PR rebases onto the previous one and re-cuts its own goldens.** Goldens are per plate, so a rebase never invalidates a merged plate's goldens — the only shared artifacts are the registry list and `exeviz plates`' output, which is a one-line test fixture.
4. **Plates merge in an order that puts shared needs early.** Anything a later plate will want in the foundation is discovered by an earlier one and moved there with a `FOUNDATION_VERSION` bump, which is cheap while few plates exist and expensive later.

### The plan

**Phase A — foundation (blocking).**

- **PR 10 — Hilbert tapestry + `render`/`plates` CLI + harnesses.** *As reviewed.* Merge unchanged.
- **PR 11 — Plate foundation v2.** *Files:* `exeviz-render/src/{plate.rs, plates/mod.rs, field/*, tone/*, address.rs, canvas.rs, palette/*, font/*}`, `FOUNDATION_VERSION`, `fixtures/generator/src/*` (the sparse fixture), `scripts/lint-wall.sh`. *Depends on:* PR 10.
  The `Plate` trait gains `requires()`, `furniture_mode()` and `cost()` (§7.1); `ArcWeighting` and `--arc-weighting` are removed (Resolved Question 4); the registry becomes the append-ordered list with the default as its head; `FOUNDATION_VERSION` is introduced and stamped (§2.5, §7.4.4), along with the `exeviz:caps` key replacing the two mandala-specific ones. `field/` and `tone/` are extracted from the prototypes: smoothstep value noise, fractal and ridged sums, domain warp, marching squares, bilinear splatting, distance-estimated polyline rendering, linear-light shading with the sRGB LUT; percentile pivots, `asinh` compression, shadow/highlight curves, Beer–Lambert accumulation, σ-standardisation. The broad-nib sweep joins `font/` (§7.4.1). The **sparse fixture** (§11.1) is generated here, because the golden harness and the gate both reference it. The golden harness is split fast/full and pixel/provenance (§11.3) and the **flatness gate** lands with it (§11.11). `FOUNDATION_VERSION` 1, regenerated tapestry goldens.

  Three things about this PR that the plan previously understated, all of which change review expectations:

  1. **The extraction is a re-tuning event, not a deletion event.** The six prototype value-noise implementations are not the same function — `value_noise(noise, x, y, salt)`, `fbm(x, y, frequency, octaves)` with its own smoothstep, `ridged(...)`, `fbm2(x, y, salt, octaves)`, `value_noise_grid(noise, n, salt)` — with different lattice hashing, octave weights and interpolation. Adopting one moves every consumer's field, and for plates whose composition is tuned *against* their own noise (cartography's coast crinkle below one contour interval, sediment's patchiness domains, orrery's paper) that means re-proofing the picture and possibly adjusting the plate's own constants. Every Phase-B plate PR's acceptance therefore includes: **re-proofed against the foundation's noise, with its §7 constants adjusted if the render needs it, and its flatness-gate pair frozen from the re-proofed render.** The base implementation is named so the target is concrete: **cartography's**, which is the most general (fbm plus ridged plus warp, all seeded, all already `libm`-routed).
  2. **`field/` and `tone/` ship with a consumer.** Extracting numerics that nothing calls until PR 15 would merge a body of foundation code that no golden covers for four PRs. So PR 11 carries unit tests with committed vectors for every extracted function *and* re-points the tapestry (its grain, its two-radius grid blur and its σ-standardisation are already `tone/`-shaped) at the shared code, making it the first consumer in the same PR that creates the module. Anything with no consumer and no near-term one is not extracted here; it moves with the plate that first needs it.
  3. **The `RenderOpts` ordering is resolved explicitly.** `RenderOpts` carries `treatment: Treatment` and `orchestration: Option<Orchestration>`, and those types belong to the score, which lands in PR 24. **PR 24 extends `RenderOpts`; PR 11 does not.** Adding a field that only one plate reads, with a default that changes no existing plate's output, moves no pixel in any of the eleven other plates, so it is **not** a `FOUNDATION_VERSION` event — which is worth stating because the enum lives in a foundation file and the mechanical reading of §2.5 would say otherwise. The rule generalises: a foundation change that provably cannot move a pixel in any plate is not a foundation version event, and "provably" means the golden set says so.
- **PR 12 — `bytes.value_curve`.** *Files:* `exeviz-core/src/features/*`, `bytepass/*`, feature goldens. *Depends on:* PR 11 (ordering only; it touches no render code).
  §3.4.1's schema, the histogram rollup in the fused pass (§4.2), the `finalize()` checks, the rational-reference test including the extremal `n = 2, {0, 255}` window (§3.4.1), and the sizing assertions. `FEATURES_FORMAT_VERSION` 2 + `ANALYSIS_VERSION` 2, every feature golden regenerated, every provenance golden with them, and — because the `ANALYSIS_VERSION` bump moves the analysis the tapestry draws from — every pixel golden too (§11.9).
- **PR 13 — Tapestry v2.** *Files:* `exeviz-render/src/plates/tapestry/*`. *Depends on:* PR 12.
  §7.3 in full: proportional cell ranges (the void fix), the driver record, the per-class ramps and recipes including the `value_curve` band, σ-standardisation with its floor, identity-by-feature-size, grid-space smoothing, driver-space resampling, function seams, outlines/glyphs/labels off, the alignment ripple retired. Every `EXEVIZ_*` environment knob becomes a constant. `PLATE_VERSION` 2, goldens re-cut, flatness gate green.

**Phase B — the eleven plates**, in this merge order (the thirteenth is PR 33, in Phase D, for the reason given there). Each is one PR: the plate's module, its registry line, its palette, its goldens, its flatness-gate row, and the prototype debt named in its §7 subsection.

- **PR 14 — girih.** First because it is the most self-contained (pure geometry, no shared-numerics needs, no `field/` dependency) and because its `PLATE_VERSION`-1 goldens are the cheapest way to prove the split golden harness works on a second plate. Lands the **lane-derived symmetry order** and the mixed grid offsets (§7.14) — neither of which existed in the prototype — with the validation the Unvalidated table names: a render of all three demo subjects, plus a check that the three symmetry orders are not all equal across the fixture corpus. There is no threshold calibration to pass; the rule that needed one was measured degenerate and deleted (§7.14).
- **PR 15 — orrery.** First consumer of `field/`'s value noise, warp and splatting at scale, and the first `FurnitureMode::Integral` plate; it will move things into the foundation, which is why it is early.
- **PR 16 — cartography.** Shares orrery's Hilbert fold, warp and stipple, and adds marching squares and the chamfer distance transform to `field/`. Sequencing it directly after orrery means one review absorbs both plates' shared numerics.
- **PR 17 — specimen.** The first plate whose whole subject is the call graph (orrery, at PR 15, is `Tier::Code` too but draws functions as points rather than growing them). Lands the collision-constrained filament placement, the head-differentiation corrections and the rendered sweep that settles their four provisional constants (§7.5).
- **PR 18 — murmuration.** Shares specimen's graph traversal; lands the additive-buffer/Beer–Lambert path in `tone/`, the covariance framing with its skew-signed eigenvectors, and the freeze-in-flock-radii clock. **The wind stays seeded**, as §7.15 ships it; the derived wind specified there is a later `PLATE_VERSION` event and is explicitly not this PR's work.
- **PR 19 — loom.** First per-pixel shader plate; lands linear-light shading and the sRGB LUT as foundation if PR 11 has not already.
- **PR 20 — marbling.** Second shader plate, and the slowest; its 85 s is inside §12.1's ceiling and its spatial-index optimisation is explicitly *not* in this PR (it changes no pixel and so can land later without a version bump).
- **PR 21 — sediment.** Self-contained but heavy: the cavity field, the column, competitive growth, and the CIE/Michel-Lévy table with its regeneration test.
- **PR 22 — interference.** Lands the tone chain's percentile pivot and asinh compression into `tone/` if not already there, plus the cos/sin table discipline; collapses ~50 prototype knobs to five and deletes the dead placement laws.
- **PR 23 — manuscript.** Depends on PR 11's nib sweep; lands the elision and versal-thinning display rules and the ornament corrections (§7.11).
- **PR 24 — score plate (the page only).** *Files:* `exeviz-render/src/score/{model,build,orchestration,spacing,page}.rs`, `plates/score/*`. Lands `Score`, `SCORE_VERSION` 2, the four treatments, the eight orchestrations, and the engraver — with **§11.12 items 2, 6, 7 and 10**: the engraver's own record of every notehead it filled compared against the model event for event, size-independence of the notes, the anti-vacuity check, and the proof that all eight orchestrations engrave identical notes. **Item 9 (the printed instrument is the one that sounds) belongs to PR 25**, since half of it reads the MIDI track name and program, which do not exist yet — and it is the test that catches the exact defect `SCORE_VERSION` 2 exists to fix, so it must not be recorded as landing before the artifact it checks. No MIDI, no audio: the page must be provably a projection before there is a second projection to compare it against.

**Phase C — the second and third projections.**

- **PR 25 — MIDI, `exeviz score`, `exeviz verify`, built-in synth.** *Depends on:* PR 24. The format-1 exporter with its independently written parser for the round-trip test, the `score` subcommand and its output selection, the six stamps in both artifacts, `exeviz verify` and **exit code 6** (§8.3) — including §11.10's canned invocation for row 6, two artifacts from different treatments — **§11.12 item 9**, the built-in oscillator synth and its WAV writer, and the order-independence harness across six CLI invocations (§11.12 item 5).
- **PR 26 — sampled synthesis.** *Depends on:* PR 25. `third_party/rustysynth` vendored with the twelve-call-site libm patch and `PATCHES.md`; the workspace `exclude` and its justification (§2.4.5); `exeviz-render`'s `sampled` feature; the polyphony, block-size, peak and tail constants; `assets/soundfonts.toml`, `scripts/fetch-soundfont.sh`, `--soundfont`/`--soundfont-sha256` enforcement and the default-location hash check (§13.7); the WAV `LIST`/`INFO` metadata; the nightly soundfont-dependent test job and the skip-count assertion.
- **PR 27 — producer mode.** *Depends on:* PR 26. `exeviz instruments`, `--instrument`/`--stave-name` with the exact-match-wins/ambiguity-is-an-error rule, `--bpm`/`--bars`/`--loop`, `--stems` with the summation test, and the `IKEY` loop geometry.

**Phase D — carried over, independent of Phase B ordering.**

- **PR 28 — fuzzing.** cargo-fuzz targets for the container parser, the decode/descent loop, the RLE/classmap invariants and sidecar parse-reserialize; crashes become malformed fixtures. Can start any time after PR 2 and is listed here only because it has no ordering constraint left.
- **PR 29 — benchmarks.** Criterion benches for the byte pass, discovery, CFG and **every plate at 512²/2048²/4096²**, reporting the per-plate cost class against §12.1's table. Advisory by design: the job posts deltas and a human judges.
- **PR 30 — `exeviz diff`.** Exactly as specified in §8.2; zero new analysis, since everything reuses §5.3's per-function hashes.
- **PR 31 — raw salvage.** `--raw-salvage` per §4.10 and §8.2, now gated by `Tier` rather than by a plate name: the six byte-tier plates render, code-tier plates are a usage error, and each byte-tier plate's degraded form gets a fixture and a golden.
- **PR 32 — stripped-binary improvements.** Prologue-scan pattern tuning and thunk-chain resolution hardening. The second of those is **explicitly an identity change** — thunk resolution is phase-1 canonical machinery — so it lands with a `NORMALIZATION_VERSION` + `ANALYSIS_VERSION` bump and regenerates fingerprint, feature **and every image** golden. With thirteen plates that blast radius is thirteen times what it was when this item was first written, which is an argument for doing it early in a release cycle or not at all.
- **PR 33 — astrograph (§7.16).** *Depends on:* PR 15 (the orrery, whose projection it shares) and PR 11. Last, and in three commits rather than one, because the order is the finding of the round that produced it (§11.8.1 rule 1, rows 13–15). **33a: the prototype.** Take the shipped orrery, replace its ink with light — continuous luminance, an entropy hue channel, a glow — and render `ls`, `kernel32`, `bat` and the sparse fixture at 2048². §7.16.6's condition is decided here and nowhere else: if the entropy channel does not read, the plate is withdrawn and this PR ends. **33b: the promotion** — *landed* — its own commit on the PR 15a / PR 16a pattern: `Axis`, `is_code_class`, `to_disc` and `Projection` move to `field::sky` with the fold order a parameter and the two weights left in both plates, and the orrery's **12 pixel goldens, 4 provenance goldens and 4 flatness rows** come back byte-identical, full leg run rather than assumed. Not a `FOUNDATION_VERSION` event. (The counts read 11 and 2 here and in §7.16.1 until the PR that had to satisfy them counted the tables — §11.8.1 rule 1's row 31. The prototype's second copy of all four items is deleted in the same commit, and its 66 recorded digests reproduce.) **33c: the plate**, its registry line, its palette, its goldens, its flatness row, and the cross-plate test that both plates project one offset to bit-identical disc coordinates. It also inherits **§11.8.2's mutation-harness debt** — 33b did its mutation checking with a program rather than by hand, and 33c needs the same for the second plate and for that cross-plate test, so the rewrite scoped there is this PR's cost and is priced before it starts.

### Parallelism, honestly

Phase A is strictly serial. Within Phase B, the pairs that share machinery (orrery/cartography, specimen/murmuration, loom/marbling) are best reviewed adjacently but can be *written* in parallel; the merge order is what matters, and it is fixed above so that no two authors are resolving the same registry conflict twice. Phase C is serial by construction — each projection exists to be compared against the previous one. Phase D is fully parallel with everything after its own dependency.

The one scheduling risk worth naming: **eleven plate PRs each re-cutting goldens is eleven opportunities for the fast golden set to grow past what a PR run should cost.** The budget is stated in §11.3 (52 renders at 512² per triple) and PR 11 owns enforcing it; a plate that cannot make its fast-set renders fit is a plate whose `cost()` is wrong.

---

## Revision Summary

**The thirteenth plate (§7.16), added after everything below, and rewritten once.**

*The first attempt* was a deep-field astrophotograph in byte-value space — the trigram cloud as a
galaxy through a fixed rotation, functions as star clusters, imported libraries as planets, entropy
driving an ionised-gas palette, dust lanes occluding what is behind them. Four of the five elements
were cut by measurement before anything was specified, and **review confirmed all four cuts and
falsified three of the reasons given for them**. The cuts and the corrected reasons are kept, in the
places they belong rather than in a plate section: §1.2 now records why the trigram cloud has no plate
consumer and will not get one — its marginals are concentrated on a few dozen byte values (per-axis
entropy 5.3–7.1 bits of 8; the busiest eight values per axis hold 73.0% / 76.2% / 58.5% of all
points), so every rotation renders an orthogonal scaffold, and masking the faces, the diagonal *and*
those planes leaves a quarter to two-fifths of the points still reading it — and §3.4 records the
stride's phase-locked axis anisotropy. The three falsified reasons are §11.8.1 rule 1 rows 13–15, all
from one design round, all the same mistake: **a design with no prototype scored its own claims with
instruments it had already ruled against.** Its palette was declared *computed* and that is ruled
against too (§7.16.5), on two measurements that generalise — five emission lines reach 100% of the
5° hue bins, so a line list *is* a gamut and choosing one is authoring it; and the checkable test it
offered is false of sediment, the plate it cited. That last finding is recorded as **debt against
sediment** in §7.7 and §7.2.5 rather than quietly relied on.

*What replaced it* is `astrograph`: **the orrery's sky photographed instead of engraved.** The same
weighted axis, Hilbert fold, area-preserving flow *construction* and Shirley–Chiu disc — promoted into
`field::sky` on the PR 15a / PR 16a pattern, with the two tuned weights and the fold order left
plate-local and the equality asserted on the resulting coordinates — the same stars, in light, on
black, with no limb, no comb, no cartouche and no line figures.

**Its case is one measurement, and getting that measurement right took two further rounds — the
estimator in one and the split in the next.** An engraving has one ink, so the orrery must multiply
class, entropy and packing into one channel. How much of the entropy field that loses is the
**correlation ratio** — how much of `Var(entropy)` *any* map from the engraved tone explains — and it
must be estimated out of sample, because binned in-sample it climbs from 49.2% to 86.7% on `ls` as the
bins get finer. R1 published 69.6–98.6% from `1 − r²`, a straight line through a field its own text
calls branched (rule 1's row 16). R2 replaced it with an out-of-sample figure whose split was by
*sample*, and the engraved tone is a function of a 256-byte span, so the same span sat in both halves
and nothing was held out — the tell being that the "held-out" figure matched the in-sample one to
within 0.2 points (row 18). Split by **contiguous file block of `max(entropy_window, 256)` bytes**,
which contains whole spans and whole windows:

    whole sky      35.5 / 24.7 / 24.0%
    claimed code   85.0 / 42.1 / 57.0%     55-80% of the sky
    data bytes      0.3 /  0.1 /  0.2%

**The correction runs in the plate's favour**, which is why it is worth saying that a reviewer found it
by asking what the split held out. Where the quarter-to-a-third lives is the design: essentially none
of it over data bytes, where the engraving already is an entropy map at `r = +0.99`. So hue is one
monotone map of entropy stretched against the **code region's** own distribution — not a class switch,
because the code/non-code partition is confetti (3,480 and 5,102 arcs, 65–73% of the sky within one
55 px patch of a boundary, which §7.2.1 corollary 2 forbids), and at no cost over data bytes, where
brightness carries entropy exactly. The two channels are complementary where each is needed.

**And the gate that was supposed to decide all this could not fail.** R2's join test measured a
*variance share*, which is scale-invariant, so the wash it existed to catch passed it unchanged; it
was calibrated against a different quantity than it measured; and its control scored zero by
construction. It is replaced by an amplitude in the units this document already gates in — the median
pairwise chromatic separation between 64 sky patches, in sRGB code values, at least 6 of them on three
of four subjects — which halves when the chroma halves, reads 0.00 on a flattened entropy curve, and
is failed by any ramp under about Oklch chroma 0.01. That is rule 1's row 19, and with rows 14 and 18
it is why the extracted lesson is now three clauses: name the estimator, check a claim about the tree
against the tree, **and check that the control you built actually controls.**

**And R1 promised a shared warp that does not exist.** §6.1 keys every seed to `(plate, layer)`, so
`astrograph`/`warp` was never `orrery`/`warp`: the plates draw independent flows and the same offset
lands a **median of 5.4% of the disc radius apart — 82.3 px at 2048² at the shipped crop**, measured on the two shipped plates by PR 33c (§7.16.1's amendment; this said 64 px, which was the reimplemented ladder's figure against a pre-crop radius). Of the three repairs, two cost a `PLATE_VERSION` bump on a
shipped plate or leave a rename trap, so the plate **draws its own warp and the sheets are not
registered** — two instruments, two optical distortions. They agree on the layout, asserted
bit-identical before the warp, and disagree by 5.4% of the disc radius after it. Nothing in the document
forbids that: Key Decision 15 is about address translation, not canvas position.

Two debts are recorded rather than routed around. Sediment's *computed* declaration rests on a test
that is false of sediment (§7.7). And the orrery's constellation figures are tightened **4.59× / 6.78×
/ 2.26×** by the `0.14 R` cut over the communities they came from, most on the two subjects whose
communities are indistinguishable from chance, with a median drawn figure of three stars: on those
subjects the plate names a triangle it selected for proximity (§7.8). Neither is this plate's to
repair. One measurement falls out for the plate it is paired with: **the orrery, declared `Medium` and
never measured, renders in 2.8–3.1 s at 2048² from a sidecar** — `Fast`, by a factor of four.

This revision answers a design review that measured rather than read: the reviewer implemented §11.11's
gate and ran it over twelve plates × three subjects, evaluated §7.14's symmetry rule over 22 real
binaries, re-measured two plates' cost and RSS, brute-forced §3.4.1's saturation claim, re-derived the
value-curve window arithmetic from 1 byte to 1 TiB, and diffed §7's constants against six prototypes.
Twenty-eight issues; all are addressed here and none is refused outright, though three are answered
differently from the way they were suggested and one suggestion is rejected on the reviewer's own data.

**The critical one: the flatness gate.** The proposed cross-plate bar (median 16 px block σ ≥ 6.0,
< 20% of blocks below σ 4) passes three of twelve plates and fails nine, including the score, specimen,
cartography and murmuration — the plates whose emptiness is the point. The claim that it sat
"comfortably below every shipping plate" was false. Before choosing a repair, the ink-restricted
variants the reviewer preferred were measured too, and they do not rescue a bar either: with ink
defined by the exact ground colour, the **rejected** v1 tapestry scores 12.04 on `kernel32` against
shipping orrery's 6.05; with ink defined by a per-block 95th-percentile ground it scores 16.63 against
orrery's 6.25 and the shipped tapestry's own 10.42 — and that second definition is circular besides,
since it excludes flat drawn fields by construction. So §11.11 now ships the gate as a **per-plate
frozen regression test** with the twelve × three measurements tabulated, the metric defined to the
digit (luminance formula, content region per `FurnitureMode`, block edge, grid origin, discarded
remainder, shared helper), and an explicit statement of what it cannot do. The finding underneath is
recorded because it outlives the mechanism: **v1 was not rejected for being statistically flat — it was
rejected for being flat where it claimed data was, and no image statistic can see a claim.**

**Girih's symmetry order** loses its "measured" rule, which the reviewer's 22-binary corpus showed to
be degenerate in three separate ways (`r_fan` saturating on 21 of 22; `r_ext` ranking smallness, with
`kernel32` *below* `ls`; the two demo subjects 0.026 apart on a 1.5 range). It is now `4 + (lane₂ mod
3)` — an identity draw, labelled as one, and defensibly better than the prototype's fingerprint byte
for a reason unrelated to taste: a MinHash lane survives a rebuild and a fingerprint byte does not, so
the panel's family resemblance survives at its most structural parameter.

**Murmuration's derived wind** goes back out of v1. The direction is right and the specification was a
sentence pretending to be a mechanism; it is now written out in full — resampling, detrending,
transform, bin selection, wavelength map, amplitude scale, degenerate cases — as a `PLATE_VERSION`
event for a later PR, so v1 ships what has been rendered.

**Everything else, by theme.** Two plates classified `Tier::Bytes` were driven by the code tier with no
degraded form (marbling's nineteen gestures, girih's six parameters, one of which divided by zero under
raw salvage); both now have explicit byte-tier fallbacks, and §9.2's false claim that marbling never
reads the code tier is gone. The golden-coupling rule deadlocked on `FEATURES_FORMAT_VERSION`, which is
stamped in `tEXt` and therefore changes every encoded PNG; goldens are now split into **pixel** and
**provenance** hashes, which resolves the deadlock and makes "did the picture change" and "did the
stamping change" two different failures. The no-absolute-pixels rule is restated in terms of mark
*populations* and given a per-plate audit table, since it contradicted §7.1 and five plate specs. The
fixture corpus is described as it actually is — the promised Rust fixture withdrawn, the fast set's
names reconciled with committed filenames — and the sparse fixture the whole sparse-subject policy
depends on is specified with a numeric envelope. The cost table is recomputed from §11.3's own policy
(11 goldens per plate, 143 in total, ~11 minutes to regenerate) and given a story for who runs the full
set. `field/`/`tone/` extraction is re-scoped as the re-tuning event it is, with a named base
implementation, a first consumer in the same PR, and an explicit resolution of the `RenderOpts`
ordering. Six plates' layer names are restored to the prototypes' own, because a renamed layer moves
every pixel it touches and the gallery renders are the approved ones. The `mad2` saturation case is
corrected — the maximum is exactly 255 and the clamp never binds — and the test that asserted it is
restated as a bound. Cartography gains its contour-interval rule, specimen gains `FurnitureMode::Integral`
to match the caption its prototype already draws and provisional markings on its three unrendered
constants, and the score's two projections gain one qualification: a preset chosen *by name* resolves
against the bank, so those renders stamp the soundfont's hash into both artifacts. Exit 6 joins the
pinning test; the tEXt count, the §7.17 tallies, the `sampled.rs` test count and the ">4 GiB" caveat on
the value curve are corrected.

**One suggestion declined.** The reviewer's preferred repair for the flatness gate — measure over the
inked region and re-derive thresholds — is implemented as a *reported* variant and rejected as a *bar*,
on his own framing and my measurements: under both ink definitions the rejected plate outscores at
least one shipping plate, so the threshold he was hoping for does not exist. The rest of his suggestion
(publish the twelve measured values so the next reader sees the bar against the distribution) is taken
literally, and the table is now the section's centrepiece.

**What is still unvalidated** is listed in its own section rather than left implicit: seven items, each
with the PR that renders it. That list is shorter than it would have been, because two of the changes
that would have headed it — murmuration's wind and the layer renames — were withdrawn rather than
defended.

### Revision 3 (final)

A second review pass signed the document off subject to five minor corrections, all of them propagation
errors rather than design defects, and supplied a stronger version of the flatness-gate argument than
the one revision 2 shipped. Both are folded in.

**The gate argument is now the reviewer's, because it is better.** Revision 2 argued that no bar exists
because "the rejected plate outscores at least one shipping plate" — which compared v1's *best* subject
against the shipping set's *worst*, and is not the test a per-fixture gate applies. The right question
is whether the **minimum over the twelve** sits above the **minimum over the rejected plate**, and
§11.11.3 now asks it that way over six statistics rather than two, including two aimed squarely at v1's
own pathology (% pixels within ±1 code of the modal colour, % blocks with σ < 1) which fail hardest of
all: the score page is a single flat cream over 67% of its sheet against v1-`kernel32`'s 57% void.
The decisive datum is a control that was in the gallery all along —
`12-tapestry-kernel32-int1-flat-class.png`, v1's colour model on v2's geometry, i.e. the plate that
would be rejected *next* — which scores 0.33 / 0.37 / 22.0% / 87.7% and is statistically
indistinguishable from murmuration and the score page on every statistic tried. §7.2.3 and Key
Decision 20 are updated to summarise the stronger form.

**The five corrections.** Two decisions this revision *withdrew* were still being instructed in the PR
plan — PR 18 said it lands the entropy-derived wind and PR 14 said it lands the measured symmetry rule
and its threshold calibration — and §7.15's Bandwidth line still counted the wind as data; all three are
fixed, along with two smaller stale lines in the same plan (conflict rule 1's "one line per plate", PR
17's "first `Tier::Code` plate"). §11.9's pixel-golden escape list gains `SCORE_VERSION`, with the
restriction that a musical change may move the score plate's pixel goldens **and no other plate's** —
the Issue-6 deadlock had reappeared for a different constant, which is worth noting as a lesson about
checking an escape list against the whole set of version constants rather than against the ones under
discussion. §6.4's lane 2 is widened from "texture/density tier" to "coarse structural tier — any
small-cardinality structural choice a plate must keep stable across rebuilds", which is what girih's
symmetry order actually is, and the current-uses list is updated so a future plate author can see the
collisions. The Unvalidated list gains girih's grid offsets, changed twice from the prototype and by the
plate's own account its load-bearing input. And §11.11.2 gains the caveat that its rows were measured
full-bleed, with the size of the discrepancy a `Band` plate should expect (10.16 against 10.24), plus
the v1 row restated under the `Band` rule where it reproduces `PROTO-12.md`'s published figures exactly.

The document ships at this revision.

