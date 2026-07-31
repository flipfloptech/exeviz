# PR 12 — `bytes.value_curve` — implementation summary

Commits `7c3b231` (the PR) and the review follow-up `fix: address review feedback for PR 12`.
Everything below is measured on this machine unless it says otherwise, and it describes the tree
**after** the review round — §7 lists what the review changed.

---

## 1. What landed

### 1.1 Schema — §3.4.1 (`exeviz-core/src/features/bytes.rs`, `limits.rs`)

```rust
pub struct ValueCurve {
    pub window: u32,           // W_v
    pub values_b64: String,    // base64(count × 2 bytes: u8 mean, u8 mad2)
}
```

`ByteFeatures` gains `value_curve` as its **second** field (declaration order is
the wire order, §3.10; the declared-field-order test in `schema_canonical.rs`
now pins it).

* `window_size_for` — **§3.4.1's rule, not the prototype's**:
  `W_v = max(16, next_pow2(ceil(size / 65_536)))`, **no upper clamp**. The only
  ceiling is representational: the field is a `u32`, so the rule saturates at
  `2^31` above 128 TiB — 400× past the 1 TiB the design's arithmetic was
  verified to, and the ≤ 65,536-window bound survives it. A test pins the
  prototype's break point explicitly (`window_size_for(1 GiB) == 16_384`, not
  the clamped 4,096).
* `window_count_for` — §3.4's tail (`< W_v/4` merges backwards) and tiny-file
  rules, applied with `W_v`. The count rule is now **one** private helper
  (`window_count_for_width`) that both curves call, because §3.4.1 says the
  rules are shared and two copies is how they would drift apart.
* `window_values(&[u64; 256]) -> Option<(u8, u8)>` — the normative arithmetic,
  in the schema module beside the entropy mean, so producer and consumer cannot
  disagree. `round_half_up_div` from `quant` (one rounding rule in the tree),
  `u128` intermediates, no floats.
* `window_values_over(bins)` — the same arithmetic over a sparse bin listing
  (see §1.2), so the fast producer path and the dense reference are literally
  one implementation.
* `from_pairs`, `values`, `len`, `is_empty`, `window_range`. Decode enforces the
  2-byte record: an odd packed length is `CodecError::Misaligned { unit: 2 }`,
  never a dropped byte.
* New constants: `VALUE_WINDOW_MIN` 16, `VALUE_WINDOW_TARGET_COUNT` 65,536,
  `MAX_VALUE_WINDOWS` 65,536, `VALUE_WINDOW_MAX` 2^31, `VALUE_PAIR_BYTES` 2,
  `VALUE_CURVE_MAX_RAW_BYTES` 131,072, `VALUE_CURVE_MAX_BASE64_BYTES` 174,764.

### 1.2 Producer — §4.2 (`exeviz-core/src/bytepass/mod.rs`)

Still **one** traversal; no byte is read twice and no field re-reads the file.

* `Curve` / `Curves` carry both geometries and answer *which is finer* rather
  than assuming — `W_v` overtakes `W_e` at exactly 4 GiB (§3.4.1), so the roles
  swap on large inputs.
* `Rollup` is §4.2's two-histogram machine: the fine window's histogram, emitted
  and reset at its own boundaries and accumulated into the coarse window's,
  which is emitted and reset at *its* boundaries. The two tail-merge rules are
  applied independently; when the coarse window swallows a fine boundary the
  accumulation simply continues (the reverse cannot happen — every interior
  coarse boundary is a multiple of the fine width, and the only interior
  multiple a merged fine tail could swallow is one the coarse tail rule merges
  too; a `debug_assert` records it).
* The fine histogram is **sparse** (`present`: the bins this window touched, in
  first-touch order). This is a measured decision, not a style one: `W_v` is 16
  bytes for every input up to 1 MiB, and three dense 256-bin sweeps per window
  (Σ v·c, Σ c·|v−mean|, roll-up) would cost 48 bin operations per input byte.
  Over the touched bins it is at most three. Sum order cannot reach the output —
  they are exact integer sums.
* `ChunkPlan` partitions in **coarse-window index space**, so every boundary is
  a coarse window *end* and neither curve is ever split. Counting in widths
  instead is the defect the review found: §3.4's tail rule makes the final
  coarse window longer than `C`, so a boundary at `n_c·C` lands *inside* it —
  see §7, Issue 1.
* `entropy_q` takes `&[u64; 256]` (was `&[u32; 256]`) so both curves read one
  histogram; the sum is saturating.

### 1.3 `finalize()` — §3.9 (`exeviz-core/src/features/finalize.rs`)

Two new variants, `ValueCurveWindow` and `ValueCurveWindowCount`, and the checks
behind them: the window is `ValueCurve::window_size_for(input.file_size)`, the
window count is `values()?.len()` — a full validating decode, at the one place
whose job is to reject a foreign sidecar — and because the decode refuses an odd
length, "its packed length is exactly twice its window count" is that same
comparison, stated once. A codec failure stays a codec error (input error, exit
3), never exit 4.

### 1.4 Tests

* **Rational reference** (`features::bytes::tests::value_pairs_match_a_rational_reference`)
  — §3.4.1's two formulas in exact rational arithmetic, rounding by remainder
  comparison rather than by the shared `round_half_up_div`, over 17 windows
  (extremes, exact-.5 ties on both mean and mad2, odd `n`, the full alphabet,
  five pseudo-random lengths). Includes the extremal `n = 2, {0, 255}` window,
  asserted at exactly `(128, 255)` from both sides.
* **The bound, brute-forced** (`mad2_never_exceeds_255_and_the_clamp_never_binds`)
  — every ordered pair at `n = 2` (65,536), every difference at every split for
  `n ∈ [3, 8]`, the translation invariance that argument rests on, and 200,000
  deterministic pseudo-random multisets. It recomputes the value **unclamped**
  in `u128` and asserts the clamp never altered anything; the maximum over the
  whole sweep is exactly 255. **No test asserts 256.** 3.5 s in debug.
* **Rollup assembly** (`the_value_curve_is_its_windows_recomputed`) — every
  window of every corpus shape recomputed from the file's own bytes.
* **The swapped ordering** (`value_curve_and_entropy_swap_roles_above_four_gibibytes`)
  — three geometries (value finer / equal / value coarser) driven over a 1,061-byte
  buffer with fabricated widths, both curves checked window by window and the
  chunked pass compared against the serial one at four chunk targets. This is how
  the > 4 GiB regime is exercised without a > 4 GiB input.
* **§3.4.1's cost table reproduced from the rule**
  (`the_measured_cost_table_of_the_design_falls_out_of_the_rule`): `ls` 195,312 B
  → `W_v` 16, 12,207 windows, 32,552 encoded; `kernel32.dll` 450,000 B → 16,
  28,125, 75,000; `bat` 6,072,704 B → 128, 47,443, 126,516; `libLLVM.so`
  144,000,000 B → 4,096, ~93.8 KB. Every figure the design quotes, to the byte.
* **Sizing** — `value_curve_is_bounded_from_one_byte_to_a_tebibyte` (every power
  of two ±1 and every rule boundary from 1 B to 1 TiB; bound tight, i.e. some
  size reaches 65,536 windows), `the_value_curve_is_under_175_kb_at_every_size`,
  and `byte_tier_is_bounded_regardless_of_input` extended to the tier's worst
  case.
* **`finalize()`** — `value_curve_geometry_must_match_the_file_size` (wrong
  window, wrong count, odd packed length, `window: 0`), plus the existing
  `> 4 GiB` class-map test now carries a real value curve and asserts that it is
  the coarser curve there.
* **The partition** — `chunk_boundaries_are_window_ends` (every chunk start is a
  window *end* in both curves, over ~6,000 sizes including the 4–64 GiB swapped
  regime) and `merged_coarse_tails_survive_the_parallel_pass` (real data at
  1,048,584 / 2,097,168 / 3,145,983, serial vs parallel at four chunk targets).
  Both landed with the review's Issue 1; see §7.
* **The golden stamp** — `the_pixel_table_stamp_is_evidence_of_regeneration` and
  `the_stamp_digest_binds_every_row_and_both_constants` (§3.3, §7).
* Existing determinism tests cover the new field for free: `BytePass` equality
  includes it, so serial-vs-parallel, chunk-geometry and thread-count equality
  all now assert the curve too.

### 1.5 Versions and goldens

`FEATURES_FORMAT_VERSION` 1 → **2**, `ANALYSIS_VERSION` 5 → **6**,
`NORMALIZATION_VERSION` frozen at 1 (identity is untouched: §5.6's ByteOnly
fingerprint hashes file size, the digram grid and the entropy curve by name, not
`ByteFeatures` wholesale — verified by the unchanged `exeviz:fingerprint` in the
provenance goldens).

Regenerated: `tests/golden/features/{minimal,rich}.json`, the three byte-for-byte
pipeline sidecars, `tests/golden/analysis/sidecars.txt` (28 of 31 rows moved;
the 3 that did not are the `error` rows), `tests/golden/analysis/classification.txt`
(header line only — the classifier output is untouched), and
`exeviz-cli/tests/golden/provenance.txt` (both rows: `analysis_version` and
`features_format_version`).

---

## 2. Measured sidecar growth against §12.4's bound

§12.4/§3.4.1 state: **value curve ≤ 128 KiB raw ≈ 175 KB base64 (cap)**, and the
byte tier ≲ 1.7 MiB with it (1.5 MiB before).

| measurement | value |
|---|---|
| raw ceiling, 65,536 windows × 2 B | **131,072 B** (= §3.4.1's figure) |
| base64 ceiling | **174,764 B** (= §3.4.1's figure, under 175 KB) |
| largest over every size 1 B … 1 TiB (measured, 123 sizes) | **174,764 B** — the bound is tight, not merely true |
| byte tier, 5 MiB shape, as it actually is | 1,547,448 B (1.47 MiB) |
| byte tier with every cap saturated at once | **1,612,984 B (1.53 MiB)** — inside §12.4's ≲ 1.7 MiB |
| value curve as a share of the byte tier before it | **+12%** of the tier / +4% of a typical whole sidecar |

Per-fixture, from the regenerated `sidecars.txt` (before → after, whole canonical
sidecar):

| fixture | before | after | delta |
|---|---|---|---|
| `elf/elf64-x86_64-dyn.elf` | 379,944 | 380,692 | +748 (+0.20%) |
| `elf/elf64-x86_64-codegen.elf` | 383,967 | 384,771 | +804 (+0.21%) |
| `elf/elf64-x86_64-sparse.elf` | 647,207 | 651,619 | +4,412 (+0.68%) |
| `pe/pe64-x86_64.exe` | 370,901 | 371,545 | +644 (+0.17%) |
| `pe/pe64-x86_64-packed.exe` | 410,665 | 413,013 | +2,348 (+0.57%) |
| `malformed/elf32-absurd-shnum.elf` | 1,692,773 | 1,720,833 | +28,060 (+1.66%) |

Dogfood, the only input here big enough to be representative — exeviz's own
release binary, 4,052,656 B:

* sidecar **4,129,191 → 4,298,099 B, +168,908 (+4.09%)**; the field itself is
  168,864 encoded chars at `W_v` 64 / 63,323 windows, i.e. 96.6% of the ceiling.
  (§3.4.1's quoted +2.3–2.8% are for subjects whose size lands lower in a
  doubling interval — `bat` at 6.07 MB carries 47,443 windows, fewer than this
  4 MB binary's 63,323. Both are under the same 175 KB bound, which is the claim
  that matters.)

Analysis wall clock, same binary, `exeviz features`, release build, best of 5,
baseline built from `HEAD~1` in a scratch worktree against the same target dir:

| input | before | after | delta |
|---|---|---|---|
| 4.05 MB ELF | 0.397 s | 0.408 s | **+2.8%** |
| 16.2 MB (4 copies concatenated) | 0.455 s | 0.463 s | +1.8% |

That is ~2.7 ns per input byte, consistent with the ≤ 3 sparse bin operations
per byte the design of the rollup predicts. A dense-histogram rollup would have
been ~48 operations per byte on inputs below 1 MiB; the sparse path is why this
row is 2.8% and not 20%.

---

## 3. What the design underspecified or got wrong, and how I resolved it

**1. `ANALYSIS_VERSION` "2".** The PR plan says "`FEATURES_FORMAT_VERSION` 2 +
`ANALYSIS_VERSION` 2", and §14.3 repeats it. The merged tree is at 5 (PRs 4–8
each bumped it, with a table in `version.rs` saying what each value means), so
"2" is §14.3's numbering from a draft where PR 12 followed PR 4. The constant is
monotonic: I bumped **5 → 6** and recorded the discrepancy in `version.rs`. What
is normative — a `FEATURES_FORMAT_VERSION` bump and an `ANALYSIS_VERSION` bump in
the same commit — is what happened. **§14.3 now reads 6**, with the reasoning
inline: the review's Issue 4 argued that the PR which falsifies a normative line
is the cheapest place to fix it, and that is right.

**2. `mad2` saturation, and the `finalize()` check that assumed it.** §3.9 said
the check exists "because the saturation is a real case rather than an
impossible one"; §3.4.1's corrected text says the opposite, and it is right.
§3.9 has since been corrected in the same words the code uses (Issue 4). I
implemented the corrected text: the producer keeps `min(255, …)` (a `u8` clamp
costs nothing, and an implementation measuring deviation against the exact
rational mean could round differently), but **no runtime check restates the
bound**, because the codec decodes `mad2` as a `u8` and a comparison against 255
would be a branch that can never be taken pretending to be an invariant. The
bound is proved instead, executably, by the brute force in §1.4. A comment at the
check site says all of this so the next reader does not "fix" the omission.

**3. The pixel goldens do not move, and §11.9 rule 4 said they must.** This is the
one thing I resolved that changes shared machinery, so it is spelled out.

*Measurement first.* I regenerated all three image tables
(`cargo test -p exeviz-cli --test golden_images -- --ignored regenerate`, 10.5 s
for the tapestry's 30 rows). **Every pixel golden came back byte-identical**, the
flatness freeze too; only the two provenance rows moved. That is correct and
expected on inspection: no plate reads `value_curve` until PR 13, no existing
analysis value moved, and the fingerprint is unchanged — the change is purely
additive. The plan's "because the `ANALYSIS_VERSION` bump moves the analysis the
tapestry draws from … every pixel golden too" is false for this PR.

`scripts/golden-version-rule.sh` then failed with *"ANALYSIS_VERSION bumped, but
27 pixel golden rows are unchanged"*. The rule's own stated ground is "any
fingerprint movement reseeds every layer (§6.1)" — true of a bump that moves
identity, false of an additive one. Left alone, the rule makes this PR
unmergeable for telling the truth: the same shape of deadlock
`FEATURES_FORMAT_VERSION` was in before the golden split.

*Resolution — two mechanisms, because a stamp alone is a claim.* The question
rule 4 really asks is "were the goldens re-cut?", and a diff cannot tell "re-cut
and identical" from "never re-cut". The first attempt at this stamped only the
constants, and the review broke it in one line: three `sed` characters satisfied
the exemption, and a mandatory test *forced* every author to make exactly that
edit. What ships now:

* **The stamp carries a digest.** `# regenerated at analysis_version N
  normalization_version M rows R digest D`, `D` = BLAKE3 over a domain-separated
  preimage of the constants **and every row**. Advancing the versions by hand
  leaves a digest that does not cover them, and
  `the_pixel_table_stamp_is_evidence_of_regeneration` recomputes it on every PR;
  editing a row by hand invalidates it too, which is a check the tree did not
  have at all. `the_stamp_digest_binds_every_row_and_both_constants` proves the
  binding (edit a row, drop one, reorder two, move either constant → the digest
  moves). Replaying the review's forgery — `ANALYSIS_VERSION` 6 → 7 with the
  stamp `sed`-edited — now **fails** the per-PR suite.
* **CI verifies the premise.** `scripts/golden-version-rule.sh needs-full-set
  BASE` answers whether `ANALYSIS_VERSION`, `NORMALIZATION_VERSION` or
  `FOUNDATION_VERSION` moved, and the `goldens` job runs
  `full_pixel_goldens_match` when it says yes — §11.3's "requires it to have been
  run on the head commit", finally wired. `ci.yml` also gains a nightly
  `schedule`, so the 26 rows outside the fast set are no longer unchecked
  between bumps. The condition lives in the script so the rule and the leg cannot
  disagree.

Rule 4b itself is unchanged in scope: `ANALYSIS_VERSION`-only (identity keeps the
absolute form), stamp names the current constants, stamp has the shape only the
regenerator writes. The self-test runs **32 cases**, including a hand-typed stamp
with no digest, a malformed digest, the identity bump, and four checks that
`needs-full-set` and rule 4b agree about when a bump is in play. Every
pre-existing case keeps its original expectation.

Honest limit, stated because the mechanism invites over-reading: the digest is
evidence, not proof — a determined author can compute a blake3. It converts a
mandatory keystroke into a deliberate forgery; the CI leg is what checks the
claim. §11.9 and §11.3 now describe this, so the script no longer deviates from
the document.

**4. `W_v` above the `u32` field.** §3.4.1 says "no upper clamp" but the schema
field is a `u32`, and the rule asks for `2^32` at 256 TiB. I saturate at `2^31`
and documented it as a representational limit rather than the prototype's clamp
(the window-count bound holds to 128 TiB, 400× past the design's verified range).
Above that the count would exceed 65,536; no such input exists, and nothing
panics.

**5. `ByteFeatures` literals in render test fixtures.** Adding a required field
breaks three struct literals in `exeviz-render` (its `test_support`, its
`tests/support`, `tests/tapestry.rs`). These are the only render-side edits, and
after the review they are one line each: `ValueCurve::for_bytes`, behind
`exeviz-core`'s new `test-support` feature, is the single implementation of the
window walk for every hand-built sample in the tree. The gate is checked, not
assumed — a probe calling it from `exeviz-render/src/lib.rs` fails the isolated
`cargo check -p exeviz-render`, because dev-dependency features are not unified
into a non-test build, so a plate cannot reach it. No plate, no `RenderOpts`, no
render behaviour; every pixel golden confirms it.

---

## 4. Verification — what I ran

All on this machine, all green:

| step | result |
|---|---|
| `cargo fmt --all --check` | clean |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | clean (one `useless_conversion` found and fixed) |
| `cargo clippy --locked -p exeviz-core --no-default-features --features types-only --all-targets -- -D warnings` | clean |
| `cargo test --locked --workspace` | 29 suites, **742 passed, 7 ignored, 0 failed** |
| `./scripts/lint-wall.sh` | 21 diagnostics asserted, all checks passed |
| `cargo check --locked -p exeviz-render` (isolated; core resolves types-only — the B1 boundary) | clean |
| `cargo check --locked -p exeviz-core --no-default-features --features types-only` | clean |
| `cargo +1.85 check --locked --workspace --all-targets` (MSRV) | clean |
| `RUSTDOCFLAGS=-D warnings cargo doc --locked --no-deps --workspace` | clean (two private intra-doc links found and fixed) |
| golden regeneration idempotence (all four regenerators re-run) | second run produced **zero** further diff |
| fixture regeneration (`exeviz-gen-fixtures`) | 31 fixtures, **zero** diff |
| `./scripts/golden-version-rule.sh selftest` | **32 cases**, passed |
| `./scripts/golden-version-rule.sh HEAD~1` | passes, with the rule 4b note |
| `./scripts/golden-version-rule.sh needs-full-set HEAD~1` / `HEAD` | `yes` / `no` |
| `full_pixel_goldens_match` (§11.3's full leg, now wired into CI) | passed, 10.0 s (one plate) |
| `cargo test --release -p exeviz-core --lib bytepass` (debug asserts off — the review's release-only divergence) | 22 passed |
| the review's six failing sizes, padded ELFs through the release CLI | **exit 0 at all six**, window counts equal to its serial column |
| the review's rule-4b forgery, replayed (`ANALYSIS_VERSION` 6 → 7 + `sed` on the stamp) | **fails** `the_pixel_table_stamp_is_evidence_of_regeneration` |
| B1 probe: `ValueCurve::for_bytes` called from `exeviz-render/src/lib.rs` | isolated `cargo check -p exeviz-render` **fails**, as the gate intends |
| release build + timed analysis, before/after | table in §2 |

## 5. What I did **not** run, and what it would have shown

Machine budget (800% CPU, shared host); each of these was skipped deliberately.

* **The three-triple golden check** (`x86_64-gnu`, `aarch64-gnu`, `x86_64-musl`).
  Would have shown the pixel and provenance tables agreeing on all three pinned
  triples. Nothing in this PR touches float code, the encoder or the render path,
  and the pixel hashes did not move at all, so the cross-triple risk here is as
  close to nil as this repo gets. CI's `test` matrix runs it.
* **The cross-process determinism harness** (§11.4: six runs × every fixture ×
  locales/`TZ`/`RAYON_NUM_THREADS`). Would have shown byte-identical encoded PNGs
  and sidecars across processes. In-process substitutes did run: serial-vs-parallel
  equality at five chunk geometries, thread counts {1, 2, 3, 8}, and repeated-run
  equality over the whole byte-pass corpus — all of which now include the value
  curve, since they compare whole `BytePass` values.
* **Fuzzing** (PR 28's targets do not exist yet) and **criterion benchmarks**
  (PR 29). The benchmark I would have wanted is the byte pass at 512 KiB / 4 MiB /
  64 MiB; I substituted the end-to-end timing in §2, which measures the same
  regression at coarser resolution and cost 30 s instead of ten minutes.
* **A `/usr` corpus sweep.** Would have re-measured §3.4.1's `+2.3%`/`+2.4%`/`+2.8%`
  on `ls`, `kernel32.dll` and `bat` directly. I substituted the arithmetic: the
  window rule reproduces the design's window counts and encoded sizes for those
  three subjects **exactly** (`the_measured_cost_table_of_the_design_falls_out_of_the_rule`),
  and the sidecar-percentage half of those figures is a property of their sidecars,
  not of this code. One real 4 MB binary was measured end to end instead.
* **8192² renders** and the full twelve-plate golden set — one plate exists and
  its full set (30 rows) did run.
* **A > 4 GiB input.** Cannot be allocated under a 32 GB cap alongside a shared
  host, and the pass would take minutes. The regime it exercises — `W_v > W_e`,
  the swapped rollup, chunk boundaries aligned to value windows — is covered by
  `value_curve_and_entropy_swap_roles_above_four_gibibytes` (fabricated geometry,
  real data, serial and parallel) and by `ChunkPlan` assertions at 4 GiB + 1,
  8 GiB and 64 GiB, which are pure functions of `file_size`.

## 6. Notes for the next PR (13)

* The tapestry's `value_curve` band is PR 13's, and §7.3.4 specifies an
  **interpolated** read between window centres — not the coverage-weighted mean
  the entropy cursor uses. `ValueCurve::window_range` is in place for it and is
  **O(1)** — it reads the window count off the encoded length, so a per-cell loop
  costs no decoding. A cursor that also needs the values should call `values()`
  once and index it; nothing else was added speculatively.
* PR 13 is the first change that will move pixel goldens on account of this
  field, and it will do so under its own `PLATE_VERSION` 2 — at which point rule
  4b's exemption stops being reachable for the tapestry's rows.

---

## 7. What the review round changed

Eight issues, all addressed; per-issue detail with measurements is in `REVIEW.md` under each
**Status**.

| # | severity | resolution |
|---|---|---|
| 1 | **bug** | `ChunkPlan` partitioned by coarse *width*, so a chunk could begin inside a merged coarse tail — one file size in a hundred between 8 MiB and 512 MiB failed analysis with exit 4. It now partitions in coarse-window **index** space; new plan sweep (~6,000 sizes) + data differential at three sizes + `1 MiB + 8` in `corpus()`; all six reported sizes now exit 0 end to end |
| 2 | suggestion | the version-only stamp was forgeable with one `sed`, and a test *forced* that edit. The stamp now carries a BLAKE3 digest over the constants and every row; two tests check it; the shell checks its shape |
| 3 | suggestion | `full_pixel_goldens_match` was `#[ignore]`d and ran nowhere. CI now runs it whenever `needs-full-set` says an upstream/foundation constant moved, and unconditionally on a new nightly schedule |
| 4 | suggestion | `docs/DESIGN.md` §14.3 (`ANALYSIS_VERSION = 6`) and §3.9 (the false `mad2` parenthetical) corrected; §11.9 and §11.3 now describe rule 4b and the CI leg that ships |
| 5 | suggestion | `ValueCurve::len`/`window_range` are O(1) on the encoded length (they decoded 128 KiB per call, on a path PR 13 walks per cell); `verify()` keeps the one validating decode |
| 6 | nit | the mislabelled self-test case is described correctly, and the dead `stamp_after != stamp_before` clause is replaced by the digest-shape check, which is reachable and has two cases |
| 7 | nit | `MAX_VALUE_WINDOWS`'s doc no longer contradicts `VALUE_WINDOW_MAX`: the bound is stated "at or below 128 TiB" |
| 8 | nit | `value_curve_of` was duplicated in three test trees; it is now `ValueCurve::for_bytes` behind `exeviz-core`'s `test-support` feature, with the B1 gate verified by probe |

The performance and sizing numbers in §2 are unchanged by all of this: the fixed partition moves no
output on any input that was already correct (the 4.05 MB dogfood sidecar is byte-identical at
4,298,099 bytes, and the timing re-measured at 0.402–0.419 s against the same baseline).
