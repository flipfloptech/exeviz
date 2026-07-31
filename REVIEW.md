# Review — PR 12 `bytes.value_curve` (`7c3b231`)

Reviewed against `docs/DESIGN.md` §3.4.1, §4.2, §4.3, §3.9, §2.5, §11.3, §11.9, §12.4, §14.3 and
the PR-plan entry. Everything below was run on this machine; the commands and their real output are
in "What I ran". The tree as delivered is green (738 passing, 7 ignored, 0 failures), `cargo fmt
--all --check` clean, `cargo clippy --locked --workspace --all-targets -- -D warnings` clean.

One bug, four suggestions, three nits.

**Author's response (all eight addressed; `fix: address review feedback for PR 12`).** The bug is
fixed and its whole shape is now covered by tests — a plan-level sweep over ~6,000 sizes and a
data-level differential at three of your six, with all six re-checked end to end through the release
CLI. The §11.9 attack is closed from both ends: the stamp now carries a digest over the constants
**and every row**, so your `sed` forgery fails the per-PR suite (replayed and measured), and the
full-set CI leg now runs automatically on exactly the bumps rule 4b can excuse — plus nightly, which
did not exist. The two design lines are corrected, and §11.3/§11.9 now describe the mechanism that
shipped rather than one that did not. Per-issue detail under each **Status**.

---

### Issue 1 — Severity: bug

**File:** `exeviz-core/src/bytepass/mod.rs` (`ChunkPlan::new`, lines 570–615; `Rollup::new` 426–445;
`Rollup::finish` 514–524)

**Description.** The parallel pass is **not** bit-identical to the serial one, and `finalize()`
aborts with exit 4 on ordinary inputs. `ChunkPlan::new` rounds the chunk width up to a whole number
of *coarse* widths (`ratio = coarse.width / fine.width`), which makes every chunk boundary a
multiple of `coarse.width` — but §3.4's tail rule means the **final** coarse window is not
`coarse.width` long: it runs from `(n_c−1)·C` to `file_size`, past `n_c·C`. When the last chunk
starts at exactly `n_c·C`, that chunk starts *inside* the merged coarse window. The preceding chunk
then closes a partial coarse window through the `debug_assert!(false, "a chunk ended inside a coarse
window")` path in `Rollup::finish`, and the last chunk opens a spurious extra one
(`Rollup::new` computes `coarse_index = start / coarse.width = n_c`, which is one past the coarse
count, and `Curve::range` hands it `end = file_size`). Net: one coarse window too many, and the last
two carry the wrong bytes.

The comment at `close_window` (lines 473–484) proves the *other* direction — that a merged **fine**
tail cannot swallow an interior coarse boundary. That proof is correct (I re-derived it). The case
that bites is a merged **coarse** tail versus a *chunk* boundary, which nothing checks.

Measured, release, `exeviz-core::bytepass`:

```
size=  1048584 serial_e=  2048 par_e=  2049 serial_v= 32769 par_v= 32769 equal=false
size=  1048696 serial_e=  2048 par_e=  2049 serial_v= 32772 par_v= 32772 equal=false
size=  2097168 serial_e=  2048 par_e=  2049 serial_v= 32769 par_v= 32769 equal=false
size=  3145983 serial_e=  3072 par_e=  3073 serial_v= 49156 par_v= 49156 equal=false
size=  4194336 serial_e=  2048 par_e=  2049 serial_v= 32769 par_v= 32769 equal=false
size=113250973 serial_e=  3456 par_e=  3457 serial_v= 55299 par_v= 55299 equal=false
size=  1048583 serial_e=  2048 par_e=  2048 serial_v= 32768 par_v= 32768 equal=true   (control)
size=  4194321 serial_e=  2048 par_e=  2048 serial_v= 32768 par_v= 32768 equal=true   (control)
```

In a debug build the same input panics earlier, on the `debug_assert`:

```
thread '<unnamed>' panicked at exeviz-core/src/bytepass/mod.rs:520:13:
a chunk ended inside a coarse window
```

End to end on a real ELF padded to 1,048,584 bytes, release CLI:

```
$ ./exeviz-head features p.elf ; echo exit=$?
thread 'main' panicked at exeviz-core/src/features/finalize.rs:486:13:
exeviz: internal invariant violation in finalize(): bytes.entropy.values_q holds 2049 windows,
but §3.4's geometry gives 2048
exit=4
```

The same file on `HEAD~1` (pre-PR) exits 0, so this is a PR-12 regression, not a latent defect.

It is not rare. Modelling the plan and the rollup outside Rust (and checking the predictions against
the real code, above), the affected fraction of file sizes is:

| range | affected sizes |
|---|---|
| 1 MiB … 2 MiB | 0.011 % (exhaustive) |
| 2 MiB … 4 MiB | 0.023 % (exhaustive) |
| 4 MiB … 8 MiB | 0.046 % (exhaustive) |
| 8 MiB … 512 MiB | **0.98 %** (200,000 samples) |
| 1 … 4 GiB | 0.031 % (200,000 samples) |
| 4 … 64 GiB, where the value curve is the coarse one | 0.088 % (200,000 samples) |

So roughly **one binary in a hundred between 8 MiB and 512 MiB** fails analysis with exit 4. The
regime above 4 GiB is affected identically, with the *value* curve as the victim instead of entropy.
Every failure is loud (the count always comes out exactly one too high, so `finalize()` catches it);
no silently wrong sidecar is produced. That is the only good news here.

Why the suite misses it: `serial_and_parallel_agree` sweeps shapes but no shape in `corpus()` has a
size satisfying "coarse tail merged, fine tail not merged, `n_c·C` a chunk boundary" — 4 MiB + 17
comes closest and lands on `jmax·per_coarse = 1536 < n_c = 2048`.
`value_curve_and_entropy_swap_roles_above_four_gibibytes` chunks at four targets but its three
fabricated geometries over 1,061 bytes never merge a coarse tail with a ratio ≥ 2, and
`the_chunk_plan_is_a_function_of_file_size_alone` asserts only `chunk.start % width == 0`, which is
true in the failing case.

**Suggestion.** Bound the chunk boundaries by the coarse curve's *count*, not its width: no boundary
may exceed `(coarse.count − 1)·coarse.width`. Only the final boundary can ever offend (two multiples
of `per_coarse·C` cannot fit in `[n_c·C, file_size)` when the tail is merged), so the minimal fix is
to fold a final chunk whose `start >= (coarse.count − 1) * coarse.width` into its predecessor — or,
equivalently, partition in coarse-window *index* space and let the last chunk absorb the merged
coarse tail, the way the last chunk already absorbs the merged fine tail. Then:

* strengthen `the_chunk_plan_is_a_function_of_file_size_alone` to assert every chunk boundary is the
  **end of a coarse window** (`coarse.range(i, size).1`), not merely a multiple of the width;
* add sizes with this shape to `corpus()` — `1 MiB + 8`, `2,097,168`, `3,145,983` — so
  `serial_and_parallel_agree` covers it;
* extend the swap test's fabricated geometries with one whose coarse tail merges at ratio ≥ 2
  (e.g. entropy 16 / value 128 over 1,048 bytes), which is the >4 GiB analogue.

**Status: fixed** (`ChunkPlan::new`, `exeviz-core/src/bytepass/mod.rs`).

Diagnosis confirmed exactly as written. The partition now counts in **coarse-window index space**
rather than in widths: chunk `j` owns coarse windows `[j·per_chunk, …)`, its byte range is
`coarse.range(first).0 .. coarse.range(last).1`, and the last chunk therefore ends at `file_size` and
absorbs the merged coarse tail the same way it already absorbed the merged fine one. `n_c·C` is not a
boundary the new plan can express. Fine-window indices come out of the byte range
(`start / F .. end / F`, and `fine.count` for the final chunk), which is exact for the reason your
re-derivation gives: interior boundaries are multiples of `C`, hence of `F`, and the only fine window
that is not full width lives in the final chunk.

Verification, all on this machine:

* the six sizes from your table, end to end through the release CLI on padded ELFs — **exit 0 at all
  six**, with the window counts your *serial* column reported (`1048584 → e=2048 v=32769`,
  `1048696 → 2048/32772`, `2097168 → 2048/32769`, `3145983 → 3072/49156`, `4194336 → 2048/32769`,
  `113250973 → 3456/55299`). On `HEAD~1` the same files exit 4;
* `chunk_boundaries_are_window_ends` — a new plan-level sweep asserting every chunk start is a window
  **end in both curves** (`offset == file_size || (offset % width == 0 && offset / width < count)`),
  over your six sizes and their controls, every power of two ±1 to 64 GiB, every rule boundary, and
  6,000 deterministic samples split between ≤ 512 MiB and the 4–64 GiB swapped regime. It is over the
  plan, not over data, so the breadth costs arithmetic;
* `merged_coarse_tails_survive_the_parallel_pass` — real data at 1,048,584 / 2,097,168 / 3,145,983,
  serial vs parallel at the shipped target and three others, plus the window counts `finalize()`
  checks;
* `corpus()` gains `1 MiB + 8`, so `serial_and_parallel_agree`,
  `the_value_curve_is_its_windows_recomputed` and the thread-count and repeat tests all see the
  shape;
* `the_chunk_plan_is_a_function_of_file_size_alone` now calls the same
  `assert_partition_is_sound` helper, so the weak `start % width == 0` assertion is gone from the
  tree rather than merely supplemented.

Not added as a test: 113,250,973 bytes, which is a 113 MB allocation per test thread — it is covered
end to end above and by the plan sweep. The `debug_assert!(false, …)` escape hatch in
`Rollup::finish` stays: it is now genuinely unreachable, which is what it always claimed to be.

---

### Issue 2 — Severity: suggestion

**File:** `scripts/golden-version-rule.sh` (rule 4b, lines 358–373; `pixel_stamp`, 172–187) and
`exeviz-cli/tests/golden_images.rs` (`the_pixel_table_records_the_current_versions`, 563–580)

**Description.** Rule 4b claims the stamp "is what tells 're-cut and identical' apart from 'never
re-cut'". It does not. The exemption fires on three conditions: `NORMALIZATION_VERSION` unchanged,
the stamp equals `analysis_version <new> normalization_version <same>`, and the stamp differs from
the base's. All three are satisfied by editing one comment line, and — this is the sharp part — a
**new, non-ignored test forces every author to make exactly that edit**. On any `ANALYSIS_VERSION`
bump, `the_pixel_table_records_the_current_versions` fails until the stamp names the new constant:

```
$ sed -i 's/ANALYSIS_VERSION: u32 = 6;/ANALYSIS_VERSION: u32 = 7;/' exeviz-core/src/features/version.rs
$ cargo test -p exeviz-cli --test golden_images the_pixel_table_records_the_current_versions
assertion `left == right` failed: pixels.txt was last regenerated at analysis_version 6 /
normalization_version 1, and the constants have moved since; regenerate with: …
  left: (6, 1)   right: (7, 1)
```

So the precondition of the exemption is established by a mandatory action that has nothing to do
with regenerating. Demonstrated against the real tree — `ANALYSIS_VERSION` 6 → 7, one feature golden
touched, the stamp line hand-edited with `sed`, **zero** pixel rows re-cut:

```
$ ./scripts/golden-version-rule.sh HEAD
golden-version-rule: note: ANALYSIS_VERSION 6 → 7 with 27 pixel golden row(s) unchanged,
permitted by rule 4b: the pixel table was regenerated in this change …
golden-version-rule: goldens and version constants agree (base HEAD)
exit=0
```

The consequence is that §11.9's inverse rule for pixels is now **inert for every
`ANALYSIS_VERSION`-only bump**: there is no reachable input on which rule 4's pixel half can fail
(the identity case is still absolute, and that part is right). The self-test's rule-4b "pass" case is
produced by the same `sed` on the same line as my forgery, which is the tell.

I do not think the direction is wrong — rule 4's "every row must move" was over-strict, and the PR is
honest that this wants the design owner's eye. But the stamp must carry something a regeneration
produces and a keystroke does not. §11.3 already specifies what: "the script records **the commit**
it regenerated from". A stamp of the form `# regenerated at <commit> analysis_version N
normalization_version M` cannot be honestly written by hand on a dirty tree, and rule 4b can then
require that the commit named is an ancestor of HEAD with no golden-affecting change since — which
is a checkable statement rather than a declaration.

**Suggestion.** Add the regenerated-from commit (`git rev-parse HEAD`, or the harness's own
`--ignored regenerate` marker plus the tree hash of `exeviz-core/src` + `exeviz-render/src`) to the
stamp and make rule 4b check it, as §11.3 says it already does. Failing that, pair rule 4b with the
CI gate of Issue 3, so that the exemption's premise is verified by CI rather than asserted by the
author.

**Status: fixed** (`exeviz-cli/tests/golden_images.rs`, `scripts/golden-version-rule.sh`, plus Issue 3's
CI leg).

The forgery is real and the sharpest part of it is the one I inflicted: a mandatory test that made
every author perform the exact edit the rule then accepted. Both halves are addressed.

**The stamp now carries a digest.** `# regenerated at analysis_version N normalization_version M rows
R digest D`, where `D` is BLAKE3 over a domain-separated preimage of **the constants and every row**.
Consequences:

* advancing the version numbers by hand leaves a digest that no longer covers them —
  `the_pixel_table_stamp_is_evidence_of_regeneration` recomputes it on every PR and fails. Your
  forgery, replayed against this tree (`ANALYSIS_VERSION` 6 → 7, `sed` on the stamp line): *"the
  stamp's digest does not cover this table's rows and constants — the stamp or a row was edited by
  hand rather than regenerated"*, test **FAILED**;
* editing a *row* by hand to silence a mismatch invalidates it too, which is a check the tree did not
  have at all;
* the honest path — run the regeneration — is now the only convenient one, so the mandatory-chore
  dynamic is gone.

`the_stamp_digest_binds_every_row_and_both_constants` proves the binding rather than asserting it:
edit a row, drop one, reorder two, or move either constant, and the digest moves.

**The script checks shape, not content.** `stamp_is_fresh` requires
`analysis_version <current> normalization_version <current> rows <n> digest <64 lower-case hex>`; the
digest itself is blake3, which the shell has no business evaluating, and the Rust test verifies it on
every PR on every triple. Two new self-test cases cover the forgeries that shape rejects: a
hand-typed stamp with no digest, and one whose digest is the wrong length.

**And the premise is now verified rather than asserted**, which is your closing point and the real
answer: Issue 3's CI leg re-renders every committed row on exactly the bumps rule 4b can excuse.
`scripts/golden-version-rule.sh needs-full-set BASE` is the shared condition, so the rule and the leg
cannot disagree about when it applies, and the self-test checks that agreement in four more cases.

On your §11.3 suggestion of recording the **commit**: I did not, and the reason is that it proves
less than it looks like. Regeneration runs on a dirty tree, before the commit it would name exists,
so the recorded commit is the PR's parent — and "no golden-affecting change since" is then false by
construction, since the PR's own diff is exactly that. The digest is the checkable form of the same
intent, and §11.3's sentence has been rewritten to say so.

What this still is not: proof. A determined author can compute a blake3. The stamp makes forgery
deliberate and reviewable instead of mandatory; the CI leg is what makes the claim checked.

---

### Issue 3 — Severity: suggestion

**File:** `.github/workflows/ci.yml` (`test` matrix, lines 184–221), `exeviz-cli/tests/golden_images.rs`
(`full_pixel_goldens_match`, `#[ignore]`, line 592)

**Description.** Rule 4b's premise is "the renders came back identical". Nothing in per-PR CI checks
that for 26 of the 30 committed pixel rows. `fast_pixel_goldens_match` covers only `set == Fast`
(four rows today); `full_pixel_goldens_match` is `#[ignore]`d, and CI runs plain
`cargo test --locked --workspace --target …`, which never runs ignored tests. §11.3 says a
`FOUNDATION_VERSION` or `ANALYSIS_VERSION` bump "requires it to have been run on the head commit" —
there is no such leg in `ci.yml`, and `golden-version-rule.sh` does not look for one. Before this PR,
rule 4 was the de-facto substitute (any unchanged row failed the build); PR 12 removes the substitute
without adding the thing it stood in for.

Measured: corrupting a `full` row's hash to `deadbeef…` and running the whole per-PR suite for the
crate that owns it:

```
$ sed -i 's/^tapestry     full   2048 .*4d667919…/…deadbeef…/' exeviz-cli/tests/golden/pixels.txt
$ cargo test --locked -p exeviz-cli --test golden_images
test full_pixel_goldens_match ... ignored
test fast_pixel_goldens_match ... ok
test the_pixel_table_records_the_current_versions ... ok
test result: ok. 9 passed; 0 failed; 2 ignored
```

A stale `full`/`sweep`/2048² row therefore survives a PR undetected, and with rule 4b it survives the
version rule too.

**Suggestion.** Add a CI step that runs `cargo test -p exeviz-cli --test golden_images -- --ignored
full_pixel_goldens_match` when `ANALYSIS_VERSION`, `NORMALIZATION_VERSION` or `FOUNDATION_VERSION`
differs from the merge base (the constants are already parsed by `golden-version-rule.sh`, so the
condition is one `const_at` comparison). Today that is one plate and seconds of wall clock; at twelve
plates it is the ~10 minutes §11.3 already budgets for exactly this event.

**Status: fixed** (`.github/workflows/ci.yml`).

Two legs, because the gap has two halves.

* **On a bump.** The `goldens` job now runs `scripts/golden-version-rule.sh needs-full-set "$base"`
  and, when it answers `yes`, runs
  `cargo test --locked -p exeviz-cli --test golden_images -- --ignored --exact
  full_pixel_goldens_match`. `needs-full-set` is a new subcommand in the same script as the coupling
  rule — §11.3's condition ("`FOUNDATION_VERSION` or `ANALYSIS_VERSION` … on the head commit")
  expressed once, next to the rule whose premise it verifies, rather than re-derived in YAML. It
  answers `yes` for `ANALYSIS_VERSION`, `NORMALIZATION_VERSION` and `FOUNDATION_VERSION` movement
  (introduction included) and `no` for a plate-only bump; four self-test cases pin that.
* **Nightly.** There was no scheduled run at all, so the full set was never executed by CI on any
  trigger. `ci.yml` gains `schedule: cron "17 4 * * *"`, and the leg is unconditional on it — which
  is what catches a `full`/`sweep`/2048² row that goes stale *between* bumps, the case your corrupted
  row demonstrated.

Measured here: the leg's exact command passes in 10.0 s for the one merged plate, and the workflow
parses (`yaml.safe_load`, 7 steps in the job, the three conditional ones gated on
`steps.fullset.outputs.needed == 'yes'`). Release-tag runs are not wired: there is no tag trigger in
this workflow to hang it on, and inventing release plumbing is outside this PR.

---

### Issue 4 — Severity: suggestion

**File:** `docs/DESIGN.md` §14.3 (line 2670) and §3.9 (line 691)

**Description.** Two normative lines in the design now contradict the shipped tree, and PR 12 is the
change that makes both wrong in a way a reader will trip over.

* §14.3 reads "`FEATURES_FORMAT_VERSION = 2` (the `value_curve` addition, §3.4.1) · `ANALYSIS_VERSION
  = 2` (same change)". The shipped constant is **6**, and I agree it should be: the tree reached 5 at
  PR 8 and the constant is monotonic. Every *artifact* agrees at 6 — `features/{minimal,rich}.json`,
  the three pipeline sidecars, `analysis/sidecars.txt` and `classification.txt` headers,
  `provenance.txt` (`exeviz:analysis_version=6`), and `pixels.txt`'s new stamp — and there is no
  stale `5` anywhere in the tree. The only disagreement is the design sentence that names this very
  change. §14.3 is titled "current values"; leaving it saying 2 sets a trap for PR 13, which is told
  by §14.3 what the current constants are.
* §3.9 still says the value curve's check includes "no `mad2` exceeds 255 (which the codec enforces
  and the check restates, **because the saturation is a real case rather than an impossible one**)",
  which is the opposite of §3.4.1 and of what shipped. The code's justification (`finalize.rs`
  1074–1085) is correct and I verified the bound independently (Issue-free, see "What I verified"),
  but a normative sentence that the implementation deliberately disobeys belongs in §2.4's
  documented-deviations list at minimum.

**Suggestion.** Correct §14.3's `ANALYSIS_VERSION` to 6 and strike §3.9's parenthetical (or add a
§2.4.6 recording both, if editing §3/§14 is the design owner's call rather than the PR's). This is
the one place I disagree with "I did not edit `docs/DESIGN.md`": the doc is normative, and the PR
that falsifies a line is the cheapest place to fix it.

**Status: fixed** (`docs/DESIGN.md` §3.9, §11.3, §11.9, §14.3).

You are right that the PR that falsifies a normative line is the cheapest place to fix it. Four
edits, all surgical:

* **§14.3** now reads `ANALYSIS_VERSION = 6`, with the reason inline: the constant is monotonic, the
  tree reached 5 across PRs 4–8, and the plan's "2" was this section's own numbering from a draft in
  which PR 12 followed PR 4.
* **§3.9** loses the false parenthetical. It now says `mad2` is bounded by 255 "which the codec
  enforces **structurally**, since it decodes a `u8`, so `finalize()` states no runtime check for it:
  §3.4.1's clamp is a bound proof rather than a reachable case … and a comparison that can never fail
  is not an invariant". The document and the implementation now say the same thing, so no §2.4 entry
  is needed.
* **§11.9** records rule 4b — the additive-analysis exemption, its scope (`ANALYSIS_VERSION`-only),
  the two things that make the stamp evidence rather than a claim, and the fact that a
  `NORMALIZATION_VERSION` bump keeps the absolute form. The script was already deviating from §11.9
  as written; now it implements it.
* **§11.3** describes the stamp as implemented and the automatic CI leg, and explains why the
  "records the commit it regenerated from" sentence it replaces was the weaker mechanism.

---

### Issue 5 — Severity: suggestion

**File:** `exeviz-core/src/features/bytes.rs` (`ValueCurve::window_range` 307–326, `len` 432–434,
`raw` 444–455)

**Description.** `window_range` calls `self.len()?`, which calls `raw()`, which base64-**decodes the
entire field into a fresh `Vec`** — up to 131,072 bytes — on every call. `EntropyCurve::window_range`
is `values_q.len()`, i.e. free, so the two curves' accessors look symmetric and are not. §6 of the
impl summary says `window_range` "is in place for" PR 13's §7.3.4 interpolated read between window
centres; the obvious loop for that is per cell, and at 512² that is 262,144 whole-field decodes and
allocations (at 2048², 4.2 million). This is a footgun aimed squarely at the next PR.

**Suggestion.** Decode once: either have consumers call `values()` and index it, or add a decoded
view (`struct ValueCurveView { window: u32, pairs: Vec<(u8,u8)> }` with `window_range`/`at` on it) and
keep `ValueCurve::window_range` as a convenience that documents its cost. Cheapest alternative:
compute the count from `values_b64.len()` (base64 length → byte length is exact arithmetic) instead
of decoding, so `len()`/`window_range` are O(1).

**Status: fixed** (`ValueCurve::len`, `window_range`, `Features::verify`).

`len()` is now O(1) on the encoded length: §3.8 pins padded standard base64, so
`bytes = (len/4)·3 − padding` is exact, and the pair count follows. `window_range` inherits it and
allocates nothing, which is what PR 13's per-cell loop needs — 262,144 calls at 512² were 32 GiB of
base64 decoding per render.

Two details, both deliberate:

* the arithmetic **does not validate the alphabet**, and says so in the doc comment. A shape it
  cannot account for (an odd decoded length) falls back to the decoder, so the error a caller sees is
  the exact one the codec produces;
* `Features::verify` therefore calls `values()` rather than `len()` — one full decode, at the one
  place whose job is to reject a sidecar that arrived from somewhere else. The "packed length is
  exactly twice the window count" check is unchanged in meaning.

`the_window_count_is_read_off_the_encoded_length` checks the fast path against the decoder for every
padding residue (0, 1, 2 across eleven window counts including 65,536), the fallback on an odd
length, and the documented split on a well-shaped non-base64 payload.

I did not add the `ValueCurveView` type: with `window_range` free, the remaining advice — decode once
with `values()` and index it — is a doc note rather than a type, and PR 13 is where the cursor that
would own such a view belongs (§7.3.4).

---

### Issue 6 — Severity: nit

**File:** `scripts/golden-version-rule.sh` (self-test, lines 537–575), `IMPL_SUMMARY.md` §3.3

**Description.** The summary describes the four new self-test cases as "the exemption; a stamp naming
the wrong version; **a stamp that did not move**; the identity bump". The third case is actually
`expect fail "pixel goldens moved with no version bump, stamp or no stamp (rule 2)"` — no bump, moved
rows — which exercises rule 2, not the stamp. The `stamp_after != stamp_before` clause of rule 4b has
no case, and in a green tree it is unreachable: a base whose stamp already named the new
`ANALYSIS_VERSION` would have failed `the_pixel_table_records_the_current_versions` at the base. So
the clause is dead weight rather than a second lock. (I did verify the rest of the claim: the
self-test went 22 → 26 cases as a pure insertion, no pre-existing `expect` line changed, and
`./scripts/golden-version-rule.sh selftest` prints "selftest passed (26 cases)".)

**Suggestion.** Either describe the case accurately, or replace the clause with something with teeth
(Issue 2).

**Status: fixed** (`scripts/golden-version-rule.sh` self-test, `IMPL_SUMMARY.md` §3.3).

The description was wrong and the clause was dead; both are gone.

* The mislabelled case is now described as what it is: *"pixel goldens moved with no version bump,
  stamp present (rule 1, rule 2)"*.
* The `stamp_after != stamp_before` clause is **removed**, with your argument recorded at the site:
  in a green tree a base stamp naming the new `ANALYSIS_VERSION` implies the base carried that
  constant, so it is not a bump. What replaced it has teeth and is reachable — `stamp_is_fresh`
  requires the row count and a 64-hex digest, so a hand-typed stamp is rejected on shape, and two
  self-test cases exercise exactly that.
* `IMPL_SUMMARY.md` §3.3 is rewritten around the digest mechanism and lists the self-test cases by
  their actual names.

The self-test went 26 → 32 cases (four rule-4b/stamp cases plus four `needs-full-set` agreement
checks, minus the two that the digest rework subsumed), and every pre-existing `expect` line still
carries its original expectation.

---

### Issue 7 — Severity: nit

**File:** `exeviz-core/src/features/limits.rs` (`MAX_VALUE_WINDOWS`, lines ~176–186)

**Description.** The doc comment says "`ceil(size / W_v) ≤ 65,536` for every size, because `W_v` is
`next_pow2(ceil(size / 65_536))` with no ceiling" — unqualified. Its neighbour `VALUE_WINDOW_MAX`
says the opposite for sizes above 128 TiB, and the code agrees with the neighbour:

```
size=2^40 W_v=16777216   count=65536   b64=174764
size=2^47 W_v=2147483648 count=65536   b64=174764
size=2^48 W_v=2147483648 count=131072  b64=349528     <- over §3.4.1's "always"
size=2^64 W_v=2147483648 count=8589934592
```

Unreachable in practice (a 256 TiB sparse file on XFS would do it, and would take days to traverse),
and the summary is candid about it — but two adjacent constants in the same file should not state
contradictory bounds.

**Suggestion.** Add "…for every size at or below 128 TiB; see [`VALUE_WINDOW_MAX`]" to
`MAX_VALUE_WINDOWS`'s first paragraph.

**Status: fixed** (`exeviz-core/src/features/limits.rs`).

`MAX_VALUE_WINDOWS` now says "**for every size at or below 128 TiB**", names what takes over above it
(`VALUE_WINDOW_MAX`), and states that the count does start to grow there — so the two adjacent
constants agree, and the one place the "always" is qualified is the place a reader meets first.

---

### Issue 8 — Severity: nit

**File:** `exeviz-render/src/test_support.rs`, `exeviz-render/tests/support/mod.rs`

**Description.** `value_curve_of` is duplicated verbatim (22 lines) in both support modules, and each
copy re-implements the window walk (`start`, `end = last ? bytes.len() : start + width`) that
`Curve::range`/`ValueCurve::window_range` already express. §3.4.1's own argument for one
`window_count_for_width` — "two copies is how they would drift apart" — applies here too, one layer
out.

**Suggestion.** Move it behind a `#[cfg(feature = "test-support")]` helper in `exeviz-core`
(next to `window_values`) and have both render modules call it.

**Status: fixed** (`exeviz-core`'s new `test-support` feature).

`ValueCurve::for_bytes` is the single implementation of the window walk, gated
`#[cfg(any(test, feature = "test-support"))]`. Both render support modules and `exeviz-core`'s own
integration-test support module now call it; the three copies are gone.

The gate is what keeps B1 honest, and I checked it rather than assuming: with a probe added to
`exeviz-render/src/lib.rs`, the isolated `cargo check --locked -p exeviz-render` fails with *"no
associated function or constant named `for_bytes` found for struct `ValueCurve`"*, because
dev-dependency features are not unified into a non-test build. So a plate cannot reach it, and the
existing B1 CI step is what says so. Core enables the feature for its own test targets through a
self dev-dependency (`exeviz-core = { path = ".", features = ["test-support"] }`), which is the only
way an integration test can see a feature-gated item of its own crate; `Cargo.lock` gains the
corresponding line.

---

## What I verified as sound (no issue)

* **The per-window arithmetic (§3.4.1, §4.3).** `round_half_up_div(n, d) = (2n + d) / (2d)` is
  exactly `floor(n/d + 1/2)`, and it agrees with §3.4.1's written form `(Σb + n/2)/n` for both
  parities of `n` (proved by cases: `Σ = qn + r` ⇒ both give `q + [2r ≥ n]`). Recomputed **2,912 real
  windows** of a live 1,048,583-byte sidecar in Python with exact integers, including the 39-byte
  merged tail: **0 mismatches**. The extremal `n = 2, {0, 255} → (128, 255)` reproduces from both the
  schema arithmetic and the pass. The rational reference in `bytes.rs` really is independent (it
  rounds by remainder comparison, not through `round_half_up_div`) and includes .5 ties on both mean
  and mad2.
* **The window rule and the bound (§3.4.1, §12.4).** Re-derived outside Rust over ~500,000 sizes
  (every power of two ±1/±2, every `k·65,536` boundary, 300k random ≤ 2 TiB, 200k random ≤ 2 MiB):
  maximum window count **65,536**, first reached at **1,048,564 bytes** → 131,072 raw → **174,764**
  base64. Bound holds and is tight; I could not find a size ≤ 1 TiB that exceeds it. The analytic
  argument is airtight below the `u32` saturation: `W ≥ ceil(S/65536)` ⇒ `floor(S/W) ≤ 65536`, and
  `count = floor+1` would need `S > 65536·W ≥ S`. The prototype's clamp does break as claimed
  (1 GiB → 16,384 uncapped vs 4,096 capped → 262,144 windows).
* **`mad2 ≤ 255` and the removed check.** Independently maximised: for a fixed rounded mean the
  deviation sum is linear in the bin counts, so the maximum sits on the `{0, 255}` extreme
  distributions; sweeping every `(n, k)` for `n ≤ 2,000` gives max **255 at `n = 2, k = 1`**. The
  perturbation analysis agrees (`f(μ) ≤ 127.5 + δ − 510δ² ≤ 127.5004`, so `2f < 255.5` and round-half-up
  can never reach 256). Dropping the runtime check is correct: `values()` yields `(u8, u8)`, so no
  decodable sidecar can carry 256. `grep`ed the tree — nothing asserts 256, and the only remaining
  `mad2` mentions are docs plus the producer's clamp.
* **The 4 GiB crossover.** `value_is_fine()` is `value.width <= entropy.width`; at exactly 4 GiB both
  are 65,536 and the tie goes to the value curve with identical geometry, at 4 GiB + 1 the roles swap
  (`W_v` 131,072 vs `W_e` 65,536). No off-by-one. The `finalize` >4 GiB test now asserts the value
  curve is the coarser one there.
* **The sparse histogram.** The first-touch list is drained and zeroed bin-by-bin in `close_window`
  and cleared, so no count can leak between windows; the 2,912-window Python recomputation above is a
  direct test of that (it is the sparse path — `W_v = 32`), as is
  `the_value_curve_is_its_windows_recomputed` over the corpus. Sparse and dense share one arithmetic
  implementation (`window_values_over`), which is the right call.
* **The +2.8 % cost claim.** Built `HEAD~1` into a scratch worktree against the same target dir and
  timed both binaries on the 4,052,656-byte dogfood ELF, best of 5:
  base **0.4009 s**, head **0.4101 s** → **+2.3 %**. Consistent with the claimed +2.8 %; the
  difference is run-to-run noise on a shared host, and the direction and magnitude check out.
* **Sidecar growth.** Reproduced exactly: 4,129,190 → 4,298,098 bytes, **+168,908 (+4.09 %)**,
  `W_v` 64, 63,323 windows, 168,864 encoded chars — every figure in §2 of the summary. The
  `elf64-x86_64-dyn.elf` row's **+748** reproduces too (379,938 → 380,686 live).
* **Versions.** `ANALYSIS_VERSION = 6` is the right number and every stamped artifact in the tree
  agrees (see Issue 4 for the design text). `NORMALIZATION_VERSION` correctly stays 1: the ByteOnly
  fingerprint hashes file size, the digram grid and the entropy curve by name
  (`identity/fingerprint.rs` 137–150), not `ByteFeatures` wholesale, so the new field cannot move
  identity — and the provenance goldens' `exeviz:fingerprint` is unchanged.
* **Rule 4b's blast radius is correctly limited** to `ANALYSIS_VERSION`-only: a
  `NORMALIZATION_VERSION` bump keeps the absolute form (self-test case present and passing), and the
  `FEATURES_FORMAT_VERSION`-only rule 5 path is untouched.

---

## What I ran

| command | result |
|---|---|
| `cargo test --locked --workspace` (twice, before and after my scratch edits) | **738 passed, 7 ignored, 0 failed** |
| `cargo fmt --all --check` | clean |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | clean |
| `./scripts/golden-version-rule.sh selftest` | `selftest passed (26 cases)` |
| `./scripts/golden-version-rule.sh HEAD~1` | passes, printing the rule 4b note for 27 unchanged rows |
| Forged rule 4b (ANALYSIS 6→7, stamp `sed`-edited, no regeneration) | **passes** — Issue 2 |
| Corrupted `full` pixel row + `cargo test -p exeviz-cli --test golden_images` | **passes** — Issue 3 |
| `ANALYSIS_VERSION` 6→7 + `the_pixel_table_records_the_current_versions` | fails, forcing the stamp edit — Issue 2 |
| Python: window rule + bound over ~500k sizes to 1 TiB | max 65,536 windows / 174,764 B, tight |
| Python: exact-fraction recomputation of 2,912 real value windows | 0 mismatches |
| Python: `mad2` maximisation over `{0,255}` multisets, `n ≤ 2,000` | max 255 at `n = 2` |
| Python model of `ChunkPlan` + `Rollup`, cross-checked against the real code | predicted and confirmed the Issue-1 divergence at 6 sizes |
| `cargo test --release -p exeviz-core --lib` with three scratch differential tests | Issue 1's table |
| `exeviz features` on a 1,048,584-byte ELF, `HEAD` vs `HEAD~1` release binaries | exit **4** vs exit **0** |
| release build + best-of-5 timing, `HEAD~1` vs `HEAD` | 0.4009 s → 0.4101 s |

All scratch edits (`exeviz-core/src/bytepass/tests.rs`, `exeviz-core/src/features/bytes.rs`,
`version.rs`, `pixels.txt`, `minimal.json`) were restored; the scratch worktree was removed. `git
status` is clean apart from the untracked `IMPL_SUMMARY.md` and this file.

## What I did not run, and what it would have shown

Per the session's cgroup budget (800 % CPU, 32 GB, shared host); none of these would change a finding
above.

* **The three-triple golden check.** Would have shown pixel and provenance tables agreeing on
  `x86_64-gnu`, `aarch64-gnu`, `x86_64-musl`. Nothing here touches float code, the encoder or the
  render path, and the pixel hashes did not move at all.
* **`full_pixel_goldens_match` / a full regeneration.** Would have re-cut all 30 rows and, per the
  author's measurement, produced no diff. I checked the mechanism instead (Issue 3), which is where
  the risk is.
* **A real > 4 GiB input.** Would have exercised the swapped ordering for real. I confirmed the
  crossover arithmetic and, via the same model that found Issue 1, that the >4 GiB regime is affected
  by it at a comparable rate (0.088 % of sampled sizes in 4–64 GiB).
* **Fuzzing, criterion benchmarks, 8192² renders, a `/usr` sweep.** Substituted by the end-to-end
  timing, the exact-arithmetic recomputation against a real sidecar, and the size-rule sweep.
* **A per-call cost measurement for Issue 5.** Would have quantified the whole-field base64 decode;
  the structural fact (a `Vec` allocation and a full decode per `window_range`) is visible in the
  code and is what matters for PR 13.
