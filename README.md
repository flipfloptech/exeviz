# exeviz

**A deterministic portrait of a program.**

exeviz reads a PE or ELF executable, disassembles it, and renders artwork that
is a truthful likeness of that specific binary. Run it twice on the same
program and you get the same picture, byte for byte. Run it on a different
program and you get a different one.

It is in the lineage of Greg Conti's byteplots, Aldo Cortesi's Hilbert-curve
[binvis](https://binvis.io/), and Christopher Domas's
[Cantor.Dust](https://github.com/Battelle/cantordust) — but where those tools
visualise *bytes* for reverse engineering, exeviz analyses the *program* and
aims at pictures worth hanging on a wall.

## What makes the portrait truthful

Cantor.Dust had only bytes to work with. exeviz extracts a program's anatomy
first, and draws from that:

- sections and segments, with permissions and per-class byte tallies
- functions discovered by recursive descent from the entry point, symbols, PLT
  and IAT thunks, PE `.pdata`, ELF `.eh_frame` FDEs, and `.init_array`
- per-function basic blocks, CFG edges, cyclomatic complexity, loop nesting,
  branch density, a 16-way opcode mix and an instruction-length histogram
- a weighted call graph, imports grouped by library, and the string table
- sliding-window Shannon entropy, a 256×256 digram field, and a trigram cloud

On a *stripped* `/usr/bin/ls`, discovery finds 325 canonical functions against
322 `.eh_frame` FDEs — the extras being functions GCC emits no unwind
information for, such as the `.init_array`/`.fini_array` entries and
`deregister_tm_clones`.

## Identity: same program, same art

The artwork is keyed to a **semantic fingerprint** — a BLAKE3 hash over
normalised instruction sequences with addresses and relocations stripped — not
to the raw file bytes. That means:

```
$ exeviz fingerprint /usr/bin/objdump
fingerprint: 89880846f73a0ddf35c37dfb299b28639c53c2a91cc472142872c5eb6c150f11

$ strip -o /tmp/objdump-stripped /usr/bin/objdump
$ exeviz fingerprint /tmp/objdump-stripped
fingerprint: 89880846f73a0ddf35c37dfb299b28639c53c2a91cc472142872c5eb6c150f11
```

Stripping every symbol leaves the identity unchanged, because the identity is
the *code*, not the packaging. An 8-lane MinHash sketch sits alongside it so
that related builds look related: across a calibration corpus, pairs differing
by ≤5% agreed on ≥6 of 8 lanes in 100% of cases, while unrelated pairs agreed
0.3% of the time.

## Determinism is the whole design

"Same binary, same picture" is enforced, not hoped for:

- one BLAKE3 fingerprint, with a separate keyed sub-seed per render layer, so
  adding a layer never reshuffles the existing ones
- `ChaCha8Rng` only — no `thread_rng`, no clock, no PID, no environment
- no `HashMap` in any ordering-sensitive path; `finalize()` is the single
  ordering point for the whole schema
- every transcendental through the pure-Rust `libm`, because glibc's results
  change between versions on the *same* machine
- golden-image tests, and a `Features` sidecar so a render can be reproduced
  with the binary deleted

The promise is bit-identical output per (version, target triple, lockfile).
Cross-version changes are made *detectable* rather than silent: version
constants are stamped into every artifact.

## Status

The analysis pipeline is complete and reviewed. The plates are prototyped and
awaiting a design rewrite before they merge.

**Working on `main`:**

```
exeviz features <binary>      # canonical Features sidecar (JSON)
exeviz fingerprint <binary>   # fingerprint, sketch and identity kind
```

**Prototyped, not yet merged** — twelve plates, each a different way of seeing
the same program:

| Plate | What it draws |
|---|---|
| `specimen` | The call graph grown as an organism, in the manner of a Haeckel plate |
| `interference` | Functions as wave emitters; the summed field rendered as caustics |
| `sediment` | Crystallisation seeded by the entropy landscape — an agate slice |
| `orrery` | An engraved star chart; constellations are call-graph clusters |
| `loom` | A real weaving draft — warp from sections, weft from the call graph |
| `cartography` | Entropy as elevation, drawn as a surveyed map with contours |
| `manuscript` | An illuminated codex whose text is the binary's own strings |
| `marbling` | Suminagashi and ebru, combed by the call sequence |
| `score` | Engraved orchestral music — and it plays (see below) |
| `girih` | Islamic geometric strapwork, built by de Bruijn multigrid |
| `murmuration` | A starling flock whose coupling is the call graph |
| `tapestry` | The honest technical view: a Hilbert map of the file itself |

Sample renders are in [`gallery/`](gallery/).

## Listening to a program

The `score` plate engraves the binary as orchestral music — and the same model
exports MIDI and audio. The page and the music are two projections of one
`Score` value, so they cannot drift apart:

```
exeviz score <binary> --treatment modal --out-dir ./out --wav
exeviz verify out/prog-modal.png out/prog-modal.mid
```

`verify` compares the score digest, score version, treatment, fingerprint and
tool version stamped into both files. Generate the page today and the MIDI a
week later and they still match — or `verify` tells you loudly why they don't.

Four treatments read the same binary differently: `literal` (a deliberate
control), `modal`, `ambient` and `rhythmic`. Audio is rendered in-tree by a
vendored, `libm`-patched
[rustysynth](https://github.com/sinshu/rustysynth) against a hash-pinned
soundfont, so the audio is as reproducible as the page.

## Licence

Dual licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your
option. Every dependency is permissive; there is no copyleft in the tree.

`third_party/rustysynth` is MIT, vendored with a documented patch routing its
transcendentals through `libm`. Soundfonts are fetched rather than vendored and
carry their own terms; the default is GeneralUser GS, which permits
redistribution.
