#!/usr/bin/env bash
# Enforce the golden↔version coupling of docs/DESIGN.md §11.9, in both
# directions.
#
# A golden is a promise that output has not moved. A version constant is the
# announcement that it has. Either without the other is a defect:
#
#   * a golden that changed with no version bump is an *undeclared* output
#     change — the thing goldens exist to catch, quietly re-blessed;
#   * a version bump with its goldens untouched is a *stale* golden — the
#     constant says the output moved and the committed bytes say it did not,
#     so one of them is lying and the next reviewer cannot tell which.
#
# §11.9's rules, transcribed:
#
# A golden is two artifacts since PR 11 (§11.3), and the split is what makes
# these rules expressible at all: a **pixel** golden hashes the decoded RGBA8
# buffer and answers "did the picture change"; a **provenance** golden records
# the ordered tEXt chunks and answers "did the stamping change". Before the
# split, `exeviz:features_format_version` — a tEXt key — made every schema-shape
# bump change every encoded PNG while the rule forbade image goldens from moving
# without an ANALYSIS_VERSION bump, so §12.4's own sanctioned mitigation was
# unmergeable.
#
#   FORWARD
#     1. Feature goldens may change only alongside an ANALYSIS_VERSION or
#        FEATURES_FORMAT_VERSION bump.
#     2. Pixel goldens may change only alongside the owning plate's
#        PLATE_VERSION bump, a FOUNDATION_VERSION bump, **or** an upstream
#        ANALYSIS_VERSION / NORMALIZATION_VERSION bump. FEATURES_FORMAT_VERSION
#        is deliberately not an escape here: a pure schema-shape bump moves
#        sidecar bytes and provenance chunks, and no pixels.
#     2b. Provenance goldens may change alongside **any** stamped constant,
#        FEATURES_FORMAT_VERSION included. That is the whole point of the split.
#     2c. The flatness freeze (§11.11) may change alongside a PLATE_VERSION or
#        FOUNDATION_VERSION bump — "re-freezing is a version event" — or an
#        upstream bump, which moves every pixel and therefore every pair.
#        **Four frozen numbers per row, from two instruments**: §11.11.1's
#        `(M, F)` pair and §11.11.5's `(ink%, depth)` pair. Both are checked,
#        separately, because they can move independently — the ink pair is a
#        difference against the plate's own `Plate::ground`, and a change to
#        that ground alone moves it while moving no pixel golden, no flatness
#        pair and nothing else this script reads. That is precisely the gap a
#        rule watching only the first pair would leave.
#
#   INVERSE (staleness)
#     3. A PLATE_VERSION bump with that plate's pixel goldens untouched is
#        stale.
#     3b. A FOUNDATION_VERSION bump with *any* pixel golden untouched is stale:
#        shared render code that moved no pixel anywhere is not a foundation
#        version event (PR plan, Phase A item 3 — "and 'provably' means the
#        golden set says so").
#     4. An ANALYSIS_VERSION or NORMALIZATION_VERSION bump with feature goldens
#        or *any* pixel golden untouched is stale. For pixels that is
#        guaranteed rather than likely: any fingerprint movement reseeds every
#        layer (§6.1), so such a bump necessarily regenerates every one.
#     4b. …with one exemption, and the reason is the ground rule 4 stands on.
#        "Any fingerprint movement reseeds every layer" is true of a bump that
#        moves identity, and true of one that moves a value a plate draws. It is
#        false of an **additive** analysis change: PR 12 added `bytes.value_curve`
#        (§3.4.1), which no plate reads until PR 13, so ANALYSIS_VERSION 5 → 6
#        moved every feature golden and — measured, by regenerating all thirty —
#        not one pixel. Rule 4 as first written made that PR unmergeable for
#        telling the truth, the same shape of deadlock FEATURES_FORMAT_VERSION
#        was in before the golden split.
#
#        So: an **ANALYSIS_VERSION-only** bump (NORMALIZATION_VERSION unchanged,
#        so no fingerprint moved) may leave pixel goldens untouched *if the pixel
#        table's stamp names the current constants and carries a digest*. The
#        stamp is written only by `cargo test -p exeviz-cli --test golden_images
#        -- --ignored regenerate`, and its digest covers the constants **and every
#        row**, so it cannot be advanced to a new version by editing the line and
#        a row cannot be edited without invalidating it. Two other things carry
#        this rule, because a stamp alone is a claim and not a proof:
#
#          * `the_pixel_table_stamp_is_evidence_of_regeneration` recomputes the
#            digest on every PR on every triple, so a hand-advanced stamp is a
#            red build rather than an accepted exemption;
#          * the **full-set CI leg** re-renders every committed row on exactly the
#            bumps that can license this (§11.3: "a FOUNDATION_VERSION or
#            ANALYSIS_VERSION bump requires it to have been run on the head
#            commit"). That leg is what *verifies* the premise; `needs-full-set`
#            below is the condition it keys off, so the rule and the leg cannot
#            disagree about when it applies.
#
#        A NORMALIZATION_VERSION bump keeps the absolute form: identity reseeds
#        every layer, so unchanged pixels there are a defect, not an additive
#        change.
#
# Three exemptions, all structural rather than convenient:
#
#   * A **new plate** (one whose PLATE_VERSION did not exist at the base) may
#     add its goldens freely: there is nothing for it to have bumped. The same
#     applies to a version constant that did not exist at the base at all —
#     introducing FOUNDATION_VERSION at 1 is not a bump from 0, because there
#     was no 0; it licenses golden movement and imposes no staleness duty,
#     since there is nothing for the goldens to be stale against.
#   * An image-golden row recording `error` carries no PNG — the fixture is one
#     §9.1 refuses to identify — so rule 4 cannot require it to change.
#   * A **new fixture** may add its goldens freely. Every rule here is about
#     "the same input now produces different output"; a golden keyed on a
#     fixture the base did not have is a *new input*, not a moved output.
#     Without this, adding one fixture would demand a PLATE_VERSION bump for a
#     plate nobody touched — and PR 14 turns every fuzzing crash into a
#     committed fixture, so it fires early and often.
#
#     Two granularities, because the two golden shapes differ. Image goldens are
#     one row per (plate, size, fixture), so the comparison is over the rows both
#     sides have, keyed exactly. Feature goldens are whole documents and
#     line-oriented tables, so the test is **whether the diff deletes anything**:
#     a purely additive change is a new input, while a moved output always
#     replaces a line (or a file). Both are conservative in the same direction —
#     adding a fixture *and* moving an existing golden in one change still
#     fires.
#
# Usage:
#   scripts/golden-version-rule.sh [BASE]            # BASE defaults to origin/main
#   scripts/golden-version-rule.sh selftest          # prove the rules fire
#   scripts/golden-version-rule.sh needs-full-set B  # "yes"/"no": must CI re-render
#                                                    # every golden row against B?
#
# The comparison is BASE against the **working tree**, so it is the same check
# locally with uncommitted work as in CI against a merge base.

set -euo pipefail

FEATURE_GOLDEN_DIR="exeviz-core/tests/golden"
PIXEL_GOLDEN="exeviz-cli/tests/golden/pixels.txt"
PROVENANCE_GOLDEN="exeviz-cli/tests/golden/provenance.txt"
FLATNESS_GOLDEN="exeviz-cli/tests/golden/flatness.txt"
VERSION_FILE="exeviz-core/src/features/version.rs"
FOUNDATION_FILE="exeviz-render/src/version.rs"
PLATE_GLOB="exeviz-render/src/plates/*/mod.rs"

failures=0
fail() {
    echo "golden-version-rule: FAIL: $*" >&2
    failures=$((failures + 1))
}

# --- reading the two sides ---------------------------------------------------

# Value of a `pub const NAME: u32 = N;` in a file, at a ref or on disk.
# Prints nothing when the file or the constant is absent.
const_at() {
    local ref="$1" file="$2" name="$3" text
    if [ "$ref" = "WORKTREE" ]; then
        [ -f "$file" ] || return 0
        text=$(cat -- "$file")
    else
        text=$(git show "$ref:$file" 2>/dev/null) || return 0
    fi
    sed -n "s/^pub const ${name}: u32 = \([0-9_]*\);.*/\1/p" <<<"$text" | tr -d _ | head -n1
}

# Plate directories present on disk, as `id<TAB>mod.rs path`.
plates_on_disk() {
    local path id
    for path in $PLATE_GLOB; do
        [ -f "$path" ] || continue
        id=$(sed -n 's/^pub const ID: &str = "\([^"]*\)".*/\1/p' "$path" | head -n1)
        [ -n "$id" ] || id=$(basename "$(dirname "$path")")
        printf '%s\t%s\n' "$id" "$path"
    done
}

# The key of a pixel-golden row — everything but the hash.
row_key() {
    awk '{ print $1, $2, $3, $4 }'
}

# Non-comment, non-blank lines of a golden table, at a ref or on disk.
table_rows() {
    local ref="$1" path="$2" text
    if [ "$ref" = "WORKTREE" ]; then
        [ -f "$path" ] || return 0
        text=$(cat -- "$path")
    else
        text=$(git show "$ref:$path" 2>/dev/null) || return 0
    fi
    grep -vE '^\s*(#|$)' <<<"$text" || true
}

# The pixel-golden rows, whose key is (plate, set, size, fixture).
image_rows() {
    table_rows "$1" "$PIXEL_GOLDEN"
}

# The pixel table's regeneration stamp, verbatim from `# regenerated at …`.
#
# Written only by the golden harness's `regenerate` (a comment line, so it is
# not a row), and read here for rule 4b. Prints nothing when the table has no
# stamp — which is what a table written before the stamp existed looks like,
# and which the rule treats as "not regenerated".
pixel_stamp() {
    local ref="$1" text
    if [ "$ref" = "WORKTREE" ]; then
        [ -f "$PIXEL_GOLDEN" ] || return 0
        text=$(cat -- "$PIXEL_GOLDEN")
    else
        text=$(git show "$ref:$PIXEL_GOLDEN" 2>/dev/null) || return 0
    fi
    sed -n 's/^# regenerated at \(.*\)$/\1/p' <<<"$text" | head -n1
}

# Is a stamp well-formed for the given constants: the two versions, a row
# count, and a 64-character lower-case hex digest?
#
# The digest is *not* recomputed here — it is blake3 over the constants and
# every row, which the shell has no business evaluating, and
# `the_pixel_table_stamp_is_evidence_of_regeneration` checks it on every PR.
# What this checks is that the stamp has the shape only the regenerator writes,
# so a hand-typed "regenerated at analysis_version 7" is not an exemption.
stamp_is_fresh() {
    local stamp="$1" analysis="$2" normalization="$3"
    grep -Eq "^analysis_version ${analysis} normalization_version ${normalization} rows [0-9]+ digest [0-9a-f]{64}$" <<<"$stamp"
}

# The frozen flatness *values*: `plate fixture M F`, one per row.
#
# The values, not the file, because §11.11.4's rule is about a re-freeze — "a
# PLATE_VERSION bump re-freezes that plate's pairs" — and a table that gained a
# column or changed its spacing has re-frozen nothing. Keying on the file's diff
# caught exactly that false positive when PR 11's review added the derived
# `live` column: no pair moved, and the rule fired.
flatness_pairs() {
    table_rows "$1" "$FLATNESS_GOLDEN" | awk '{ print $1, $2, $3, $4 }'
}

# The frozen ink pair (§11.11.5): `plate fixture ink% depth`, for the rows that
# carry it. Columns 5 and 6, which is why the table's column order is normative
# — the four measured numbers first, the derived `blocks` and `live` last.
#
# `NF >= 8` is the migration rule and it is deliberate: a row cut before these
# columns existed prints nothing, so that (plate, fixture) has no ink pair on
# that side and the comparison below has no common key for it. A column
# freezing for the first time is a **first freeze**, exactly like a new
# (plate, fixture) row, and §11.11.4 item 1 says a first freeze happens at
# merge and needs no bump. It is also the only treatment that does not
# deadlock: the alternative would demand a version bump for a change that moves
# no pixel, and rules 3 and 3b would then reject every bump available.
flatness_ink() {
    table_rows "$1" "$FLATNESS_GOLDEN" | awk 'NF >= 8 { print $1, $2, $5, $6 }'
}

# Rows of `after` whose (plate, fixture) key is on both sides and whose frozen
# values differ — i.e. what was re-frozen rather than frozen for the first time.
refrozen() {
    local before="$1" after="$2" common
    common=$(comm -12 \
        <(awk '{ print $1, $2 }' <<<"$before" | sort -u) \
        <(awk '{ print $1, $2 }' <<<"$after" | sort -u))
    comm -13 \
        <(join_pairs "$before" "$common") \
        <(join_pairs "$after" "$common") || true
}

# The subset of flatness pairs whose (plate, fixture) key is in `keys`, sorted.
join_pairs() {
    local pairs="$1" keys="$2"
    [ -n "$pairs" ] || return 0
    while IFS= read -r pair; do
        [ -n "$pair" ] || continue
        if grep -qxF "$(awk '{ print $1, $2 }' <<<"$pair")" <<<"$keys"; then
            printf '%s\n' "$pair"
        fi
    done <<<"$pairs" | sort
}

# The subset of `rows` whose (plate, size, fixture) key is in `keys`, sorted so
# the two sides are comparable.
join_rows() {
    local rows="$1" keys="$2"
    [ -n "$rows" ] || return 0
    while IFS= read -r row; do
        [ -n "$row" ] || continue
        if grep -qxF "$(row_key <<<"$row")" <<<"$keys"; then
            printf '%s\n' "$row"
        fi
    done <<<"$rows" | sort
}

# Did anything under a path change between BASE and the working tree?
#
# `git diff` sees tracked files only, so an untracked golden — the shape this
# check meets first, when a PR adds one — would read as "unchanged" and the
# forward rules would pass vacuously. Untracked files are therefore counted
# too, which also makes the local run agree with CI's committed one.
changed() {
    local base="$1" path="$2"
    if [ -n "$(git diff --name-only "$base" -- "$path")" ]; then
        return 0
    fi
    [ -n "$(git ls-files --others --exclude-standard -- "$path")" ]
}

# Did any *existing* golden content change under a path?
#
# True when the diff deletes a line or a file — which is what moving a golden
# always does, since a changed value replaces the line that held it. A purely
# additive diff (a new golden file, rows appended for a new fixture) is a new
# input and answers false. Untracked files contribute no deletions, which is the
# right answer for the same reason.
moved() {
    local base="$1" path="$2" deleted
    deleted=$(git diff --numstat "$base" -- "$path" |
        awk '$2 ~ /^[0-9]+$/ { total += $2 } END { print total + 0 }')
    [ "${deleted:-0}" -gt 0 ]
}

# --- the rules ---------------------------------------------------------------

check() {
    local base="$1"

    local fmt_before fmt_after analysis_before analysis_after norm_before norm_after
    local foundation_before foundation_after
    fmt_before=$(const_at "$base" "$VERSION_FILE" FEATURES_FORMAT_VERSION)
    fmt_after=$(const_at WORKTREE "$VERSION_FILE" FEATURES_FORMAT_VERSION)
    analysis_before=$(const_at "$base" "$VERSION_FILE" ANALYSIS_VERSION)
    analysis_after=$(const_at WORKTREE "$VERSION_FILE" ANALYSIS_VERSION)
    norm_before=$(const_at "$base" "$VERSION_FILE" NORMALIZATION_VERSION)
    norm_after=$(const_at WORKTREE "$VERSION_FILE" NORMALIZATION_VERSION)
    foundation_before=$(const_at "$base" "$FOUNDATION_FILE" FOUNDATION_VERSION)
    foundation_after=$(const_at WORKTREE "$FOUNDATION_FILE" FOUNDATION_VERSION)

    # `cond && var=1` would abort the whole script under `set -e` whenever the
    # condition is false, so every one of these is an explicit `if`.
    local fmt_bumped=0 analysis_bumped=0 norm_bumped=0
    if [ "$fmt_before" != "$fmt_after" ]; then fmt_bumped=1; fi
    if [ "$analysis_before" != "$analysis_after" ]; then analysis_bumped=1; fi
    if [ "$norm_before" != "$norm_after" ]; then norm_bumped=1; fi
    local upstream_bumped=$((analysis_bumped | norm_bumped))

    # A constant absent at the base was *introduced*, not bumped: it licenses
    # golden movement and carries no staleness duty (see the exemptions).
    local foundation_bumped=0 foundation_new=0
    if [ -z "$foundation_before" ] && [ -n "$foundation_after" ]; then
        foundation_new=1
    elif [ "$foundation_before" != "$foundation_after" ]; then
        foundation_bumped=1
    fi
    local foundation_licenses=$((foundation_bumped | foundation_new))

    # "Moved", not merely "changed": rows appended for a new fixture are a new
    # input, and neither licence nor obligation attaches to them.
    local features_moved=0
    if moved "$base" "$FEATURE_GOLDEN_DIR"; then features_moved=1; fi

    # --- rule 1 -------------------------------------------------------------
    if [ "$features_moved" = 1 ] && [ "$fmt_bumped" = 0 ] && [ "$analysis_bumped" = 0 ]; then
        fail "feature goldens changed with no ANALYSIS_VERSION or FEATURES_FORMAT_VERSION bump (§11.9 rule 1)"
    fi

    # --- rule 4/5, feature half ---------------------------------------------
    if { [ "$upstream_bumped" = 1 ] || [ "$fmt_bumped" = 1 ]; } && [ "$features_moved" = 0 ]; then
        fail "a version constant was bumped but the feature goldens are untouched — stale (§11.9 rules 4, 5)"
    fi

    # --- image goldens ------------------------------------------------------
    local rows_before rows_after
    rows_before=$(image_rows "$base")
    rows_after=$(image_rows WORKTREE)

    local id path before after plate_bumped plate_rows_before plate_rows_after
    local plate_pixels_moved=0
    while IFS=$'\t' read -r id path; do
        [ -n "$id" ] || continue
        before=$(const_at "$base" "$path" PLATE_VERSION)
        after=$(const_at WORKTREE "$path" PLATE_VERSION)
        if [ -z "$before" ]; then
            # A plate that did not exist at the base has nothing to bump; its
            # goldens are new by construction.
            continue
        fi
        plate_bumped=0
        if [ "$before" != "$after" ]; then plate_bumped=1; fi

        plate_rows_before=$(grep -E "^${id}[[:space:]]" <<<"$rows_before" || true)
        plate_rows_after=$(grep -E "^${id}[[:space:]]" <<<"$rows_after" || true)
        # Rows for fixtures both sides have. A row added (a new fixture) or
        # removed (a retired one) is not a moved output, so it is not this
        # rule's business — see the exemptions at the top.
        common_keys=$(comm -12 \
            <(row_key <<<"$plate_rows_before" | sort -u) \
            <(row_key <<<"$plate_rows_after" | sort -u))
        shared_before=$(join_rows "$plate_rows_before" "$common_keys")
        shared_after=$(join_rows "$plate_rows_after" "$common_keys")

        if [ "$shared_before" != "$shared_after" ]; then
            # --- rule 2 ---
            if [ "$plate_bumped" = 0 ] && [ "$upstream_bumped" = 0 ] && [ "$foundation_licenses" = 0 ]; then
                fail "pixel goldens for plate \`$id\` changed with no PLATE_VERSION bump, no FOUNDATION_VERSION bump and no upstream ANALYSIS_VERSION/NORMALIZATION_VERSION bump (§11.9 rule 2)"
            fi
            plate_pixels_moved=1
        else
            # --- rule 3 ---
            if [ "$plate_bumped" = 1 ]; then
                fail "plate \`$id\` bumped PLATE_VERSION $before → $after with its pixel goldens untouched — stale (§11.9 rule 3)"
            fi
        fi
    done < <(plates_on_disk)

    # --- rule 4, image half -------------------------------------------------
    # Every row that carries a PNG must have moved: the bumped constant is in
    # the tEXt chunks of every one of them. `error` rows carry no PNG.
    if [ "$upstream_bumped" = 1 ] && [ -n "$rows_before" ]; then
        # Rows carrying a PNG, present on both sides, that did not move. A row
        # the base did not have cannot be stale.
        local unchanged common
        common=$(comm -12 \
            <(grep -v ' error$' <<<"$rows_before" | row_key | sort -u) \
            <(grep -v ' error$' <<<"$rows_after" | row_key | sort -u))
        unchanged=$(comm -12 \
            <(join_rows "$(grep -v ' error$' <<<"$rows_before")" "$common") \
            <(join_rows "$(grep -v ' error$' <<<"$rows_after")" "$common") || true)
        if [ -n "$unchanged" ]; then
            # --- rule 4b: the additive-analysis exemption ---
            local stamp_after
            stamp_after=$(pixel_stamp WORKTREE)
            if [ "$norm_bumped" = 0 ] &&
                stamp_is_fresh "$stamp_after" "$analysis_after" "$norm_after"; then
                # "The stamp moved in this change" is not checked, and does not
                # need to be: a base whose stamp already named the new
                # ANALYSIS_VERSION would have had a different constant, so it
                # would not be a bump. The lock that does work is the digest —
                # advancing the version in this line without regenerating
                # leaves one that does not cover the rows, which the golden
                # harness's own test rejects on every PR.
                echo "golden-version-rule: note: ANALYSIS_VERSION $analysis_before → $analysis_after with $(wc -l <<<"$unchanged") pixel golden row(s) unchanged, permitted by rule 4b: the pixel table carries a regeneration stamp for the current constants ($stamp_after), so the analysis change is additive and no fingerprint moved. The renders themselves are re-checked by the full-set CI leg (§11.3)."
            else
                fail "ANALYSIS_VERSION/NORMALIZATION_VERSION bumped, but $(wc -l <<<"$unchanged") pixel golden row(s) are unchanged — every render reseeds from the fingerprint, so all of them must move (§11.9 rule 4). If the change is additive and the renders really are identical, regenerate the pixel table so its stamp says so (rule 4b):"$'\n'"$(head -3 <<<"$unchanged")"
            fi
        fi
    fi

    # --- rule 3b: a FOUNDATION_VERSION bump that moved no pixel --------------
    # Shared render code that provably cannot move a pixel is not a foundation
    # version event, and the golden set is what "provably" means.
    if [ "$foundation_bumped" = 1 ] && [ "$plate_pixels_moved" = 0 ] && [ -n "$rows_before" ]; then
        fail "FOUNDATION_VERSION bumped $foundation_before → $foundation_after with every pixel golden untouched — stale (§11.9 rule 3b). A shared change that moves no pixel is not a FOUNDATION_VERSION event."
    fi

    # --- rule 5: a schema-shape bump must move provenance and no pixel -------
    local provenance_moved=0
    if moved "$base" "$PROVENANCE_GOLDEN"; then provenance_moved=1; fi

    local any_stamp_bumped=$((fmt_bumped | upstream_bumped | foundation_licenses))
    if [ "$provenance_moved" = 1 ] && [ "$any_stamp_bumped" = 0 ]; then
        # A plate's own bump is a stamped constant too (`exeviz:plate_version`).
        if ! any_plate_bumped "$base"; then
            fail "provenance goldens changed with no stamped constant bumped (§11.9 rule 2b)"
        fi
    fi
    if [ "$fmt_bumped" = 1 ] && [ "$upstream_bumped" = 0 ] && [ "$foundation_licenses" = 0 ]; then
        if [ "$provenance_moved" = 0 ]; then
            fail "a FEATURES_FORMAT_VERSION-only bump must move the provenance goldens — `exeviz:features_format_version` is a tEXt key (§11.9 rule 5)"
        fi
        if [ "$plate_pixels_moved" = 1 ]; then
            fail "a FEATURES_FORMAT_VERSION-only bump moved a pixel golden — a shape change moves no pixel (§11.9 rule 5)"
        fi
    fi

    # --- rule 2c: re-freezing the flatness gate is a version event -----------
    # Compared row by row, over the (plate, fixture) keys both sides have: a row
    # *added* is a new (plate, fixture) freezing for the first time, which
    # §11.11.4 item 1 says happens at merge and which no bump licenses or
    # requires. Two instruments, checked separately (§11.11.5): the `(M, F)`
    # pair, and the `(ink%, depth)` pair measured against the plate's own
    # ground. A change to a plate's `ground` moves the second and nothing else
    # in this script's field of view, which is why it is not folded into the
    # first comparison.
    local pairs_before pairs_after ink_before ink_after moved_pairs moved_ink
    pairs_before=$(flatness_pairs "$base")
    pairs_after=$(flatness_pairs WORKTREE)
    ink_before=$(flatness_ink "$base")
    ink_after=$(flatness_ink WORKTREE)
    if [ "$any_stamp_bumped" = 0 ]; then
        moved_pairs=""
        moved_ink=""
        if [ -n "$pairs_before" ]; then
            moved_pairs=$(refrozen "$pairs_before" "$pairs_after")
        fi
        if [ -n "$ink_before" ]; then
            moved_ink=$(refrozen "$ink_before" "$ink_after")
        fi
        if [ -n "$moved_pairs$moved_ink" ] && ! any_plate_bumped "$base"; then
            if [ -n "$moved_pairs" ]; then
                fail "a frozen flatness pair changed with no PLATE_VERSION or FOUNDATION_VERSION bump — re-freezing is a version event (§11.11.4):"$'\n'"$(head -3 <<<"$moved_pairs")"
            fi
            if [ -n "$moved_ink" ]; then
                fail "a frozen ink pair changed with no PLATE_VERSION or FOUNDATION_VERSION bump — re-freezing is a version event (§11.11.4, §11.11.5). These two numbers are measured against the plate's own ground, so a change to that ground moves them while every pixel golden stands still:"$'\n'"$(head -3 <<<"$moved_ink")"
            fi
        fi
    fi
}

# Did any plate on disk bump its PLATE_VERSION against the base?
any_plate_bumped() {
    local base="$1" id path before after
    while IFS=$'\t' read -r id path; do
        [ -n "$id" ] || continue
        before=$(const_at "$base" "$path" PLATE_VERSION)
        after=$(const_at WORKTREE "$path" PLATE_VERSION)
        [ -z "$before" ] && continue
        if [ "$before" != "$after" ]; then
            return 0
        fi
    done < <(plates_on_disk)
    return 1
}

# --- self-test ---------------------------------------------------------------
#
# A rule wall nobody has seen fire is a comment. This builds a throwaway
# repository with the same file layout, mutates it six ways, and asserts which
# of them the rules accept.

selftest() {
    local tmp
    tmp=$(mktemp -d)
    trap 'rm -rf "$tmp"' RETURN
    local script
    script=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)/$(basename -- "${BASH_SOURCE[0]}")

    mkdir -p "$tmp/repo"
    cd "$tmp/repo"
    git init -q .
    git config user.email selftest@exeviz
    git config user.name selftest
    mkdir -p "$(dirname "$VERSION_FILE")" "$FEATURE_GOLDEN_DIR" \
        "$(dirname "$PIXEL_GOLDEN")" "$(dirname "$FOUNDATION_FILE")" \
        exeviz-render/src/plates/tapestry
    cat >"$VERSION_FILE" <<'EOF'
pub const FEATURES_FORMAT_VERSION: u32 = 1;
pub const ANALYSIS_VERSION: u32 = 5;
pub const NORMALIZATION_VERSION: u32 = 1;
EOF
    cat >exeviz-render/src/plates/tapestry/mod.rs <<'EOF'
pub const PLATE_VERSION: u32 = 1;
pub const ID: &str = "tapestry";
EOF
    cat >"$FOUNDATION_FILE" <<'EOF'
pub const FOUNDATION_VERSION: u32 = 1;
EOF
    echo '{"golden":1}' >"$FEATURE_GOLDEN_DIR/features.json"
    cat >"$PIXEL_GOLDEN" <<'EOF'
# header
# regenerated at analysis_version 5 normalization_version 1 rows 3 digest 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef
tapestry   fast   512   a.elf   aaaa
tapestry   fast   512   b.elf   bbbb
tapestry   fast   512   c.bin   error
EOF
    cat >"$PROVENANCE_GOLDEN" <<'EOF'
# header
tapestry   512   a.elf   exeviz:tool_version=0.0.0-golden;exeviz:foundation_version=1
EOF
    # Two rows on purpose. `a.elf` carries the full eight columns — the four
    # measured numbers, then the two derived ones — and `d.elf` is a row cut
    # before §11.11.5's ink columns existed, which is what the migration case
    # below needs on the base side.
    cat >"$FLATNESS_GOLDEN" <<'EOF'
# header
tapestry   a.elf   10.000   5.00   42.5000   66.000   13225  MF
tapestry   d.elf    4.000   9.00   13225  MF
EOF
    mkdir -p scripts
    git add -A
    git commit -qm base
    local base
    base=$(git rev-parse HEAD)

    # The shell checks the stamp's *shape*; the digest itself is blake3 over
    # the constants and every row, recomputed by the golden harness's own test
    # (`the_pixel_table_stamp_is_evidence_of_regeneration`). A placeholder of
    # the right shape is therefore exactly what this self-test needs.
    local FAKE_DIGEST=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef
    local checked=0 wrong=0
    expect() {
        local want="$1" what="$2"
        local got=pass
        bash "$script" "$base" >/dev/null 2>&1 || got=fail
        checked=$((checked + 1))
        if [ "$got" != "$want" ]; then
            echo "golden-version-rule selftest: expected $want for '$what', got $got" >&2
            wrong=$((wrong + 1))
        fi
    }
    reset() { git checkout -q -- . ; }

    expect pass "an untouched tree"

    sed -i 's/aaaa/cccc/' "$PIXEL_GOLDEN"
    expect fail "a pixel golden changed with no version bump (rule 2)"
    reset

    sed -i 's/aaaa/cccc/' "$PIXEL_GOLDEN"
    sed -i 's/PLATE_VERSION: u32 = 1/PLATE_VERSION: u32 = 2/' exeviz-render/src/plates/tapestry/mod.rs
    expect pass "a pixel golden changed alongside a PLATE_VERSION bump"
    reset

    sed -i 's/PLATE_VERSION: u32 = 1/PLATE_VERSION: u32 = 2/' exeviz-render/src/plates/tapestry/mod.rs
    expect fail "a PLATE_VERSION bump with untouched pixel goldens (rule 3)"
    reset

    echo '{"golden":2}' >"$FEATURE_GOLDEN_DIR/features.json"
    expect fail "a feature golden changed with no version bump (rule 1)"
    reset

    echo '{"golden":2}' >"$FEATURE_GOLDEN_DIR/features.json"
    sed -i 's/ANALYSIS_VERSION: u32 = 5/ANALYSIS_VERSION: u32 = 6/' "$VERSION_FILE"
    expect fail "an ANALYSIS_VERSION bump that left pixel goldens behind (rule 4)"

    sed -i 's/aaaa/cccc/;s/bbbb/dddd/' "$PIXEL_GOLDEN"
    expect pass "an ANALYSIS_VERSION bump that moved every golden — the error row is exempt"
    reset

    echo '{"golden":2}' >"$FEATURE_GOLDEN_DIR/features.json"
    sed -i 's/FEATURES_FORMAT_VERSION: u32 = 1/FEATURES_FORMAT_VERSION: u32 = 2/' "$VERSION_FILE"
    sed -i 's/foundation_version=1/foundation_version=1;exeviz:features_format_version=2/' "$PROVENANCE_GOLDEN"
    expect pass "a FEATURES_FORMAT_VERSION-only bump moves provenance and no pixel (rule 5)"
    reset

    # --- rule 4b: the additive-analysis exemption -------------------------
    # The PR 12 shape: feature goldens move, every pixel is re-cut and comes
    # back identical, and the table's regeneration stamp is what says so. Here
    # the whole stamp is rewritten, as `--ignored regenerate` rewrites it.
    echo '{"golden":2}' >"$FEATURE_GOLDEN_DIR/features.json"
    sed -i 's/ANALYSIS_VERSION: u32 = 5/ANALYSIS_VERSION: u32 = 6/' "$VERSION_FILE"
    sed -i "s/^# regenerated at .*/# regenerated at analysis_version 6 normalization_version 1 rows 3 digest ${FAKE_DIGEST}/" "$PIXEL_GOLDEN"
    expect pass "an ANALYSIS_VERSION-only bump whose regenerated pixels are identical (rule 4b)"
    reset

    # A stamp naming the *old* constants is exactly the case rule 4 is for.
    echo '{"golden":2}' >"$FEATURE_GOLDEN_DIR/features.json"
    sed -i 's/ANALYSIS_VERSION: u32 = 5/ANALYSIS_VERSION: u32 = 6/' "$VERSION_FILE"
    expect fail "an ANALYSIS_VERSION bump with the stamp left at the old version (rule 4)"
    reset

    # A stamp advanced by hand, without the digest only the regenerator writes.
    # This is the forgery the first version of this rule accepted: one `sed` on
    # a comment line, which a mandatory test then *required* the author to make.
    echo '{"golden":2}' >"$FEATURE_GOLDEN_DIR/features.json"
    sed -i 's/ANALYSIS_VERSION: u32 = 5/ANALYSIS_VERSION: u32 = 6/' "$VERSION_FILE"
    sed -i 's/^# regenerated at .*/# regenerated at analysis_version 6 normalization_version 1/' "$PIXEL_GOLDEN"
    expect fail "a hand-typed stamp with no digest is not a regeneration (rule 4b)"
    reset

    # …nor is one whose digest is the wrong shape.
    echo '{"golden":2}' >"$FEATURE_GOLDEN_DIR/features.json"
    sed -i 's/ANALYSIS_VERSION: u32 = 5/ANALYSIS_VERSION: u32 = 6/' "$VERSION_FILE"
    sed -i 's/^# regenerated at .*/# regenerated at analysis_version 6 normalization_version 1 rows 3 digest cafe/' "$PIXEL_GOLDEN"
    expect fail "a stamp whose digest is not 64 hex characters (rule 4b)"
    reset

    # The stamp licenses nothing on its own: rows that moved still need a bump.
    echo '{"golden":2}' >"$FEATURE_GOLDEN_DIR/features.json"
    sed -i 's/aaaa/cccc/;s/bbbb/dddd/' "$PIXEL_GOLDEN"
    expect fail "pixel goldens moved with no version bump, stamp present (rule 1, rule 2)"
    reset

    # Identity keeps the absolute form: a NORMALIZATION_VERSION bump reseeds
    # every layer, so unchanged pixels are a defect rather than an additive
    # change, and a fresh stamp does not excuse them.
    echo '{"golden":2}' >"$FEATURE_GOLDEN_DIR/features.json"
    sed -i 's/ANALYSIS_VERSION: u32 = 5/ANALYSIS_VERSION: u32 = 6/' "$VERSION_FILE"
    sed -i 's/NORMALIZATION_VERSION: u32 = 1/NORMALIZATION_VERSION: u32 = 2/' "$VERSION_FILE"
    sed -i "s/^# regenerated at .*/# regenerated at analysis_version 6 normalization_version 2 rows 3 digest ${FAKE_DIGEST}/" "$PIXEL_GOLDEN"
    expect fail "a NORMALIZATION_VERSION bump with unchanged pixels is still stale (rule 4)"
    reset

    # `needs-full-set` and rule 4b must agree about when a bump is in play: the
    # leg that re-renders every row is what verifies rule 4b's premise, so a
    # bump the rule can excuse is a bump the leg must run on.
    if [ "$(bash "$script" needs-full-set "$base")" != "no" ]; then
        echo "golden-version-rule selftest: needs-full-set said yes on an untouched tree" >&2
        wrong=$((wrong + 1))
    fi
    checked=$((checked + 1))
    sed -i 's/ANALYSIS_VERSION: u32 = 5/ANALYSIS_VERSION: u32 = 6/' "$VERSION_FILE"
    if [ "$(bash "$script" needs-full-set "$base")" != "yes" ]; then
        echo "golden-version-rule selftest: needs-full-set missed an ANALYSIS_VERSION bump" >&2
        wrong=$((wrong + 1))
    fi
    checked=$((checked + 1))
    reset
    sed -i 's/FOUNDATION_VERSION: u32 = 1/FOUNDATION_VERSION: u32 = 2/' "$FOUNDATION_FILE"
    if [ "$(bash "$script" needs-full-set "$base")" != "yes" ]; then
        echo "golden-version-rule selftest: needs-full-set missed a FOUNDATION_VERSION bump" >&2
        wrong=$((wrong + 1))
    fi
    checked=$((checked + 1))
    reset
    sed -i 's/PLATE_VERSION: u32 = 1/PLATE_VERSION: u32 = 2/' exeviz-render/src/plates/tapestry/mod.rs
    if [ "$(bash "$script" needs-full-set "$base")" != "no" ]; then
        echo "golden-version-rule selftest: needs-full-set fired on a plate-only bump" >&2
        wrong=$((wrong + 1))
    fi
    checked=$((checked + 1))
    reset

    # --- the PR 11 rules ---
    echo '{"golden":2}' >"$FEATURE_GOLDEN_DIR/features.json"
    sed -i 's/FEATURES_FORMAT_VERSION: u32 = 1/FEATURES_FORMAT_VERSION: u32 = 2/' "$VERSION_FILE"
    expect fail "a FEATURES_FORMAT_VERSION-only bump that left provenance behind (rule 5)"
    reset

    echo '{"golden":2}' >"$FEATURE_GOLDEN_DIR/features.json"
    sed -i 's/FEATURES_FORMAT_VERSION: u32 = 1/FEATURES_FORMAT_VERSION: u32 = 2/' "$VERSION_FILE"
    sed -i 's/foundation_version=1/foundation_version=1;x=2/' "$PROVENANCE_GOLDEN"
    sed -i 's/aaaa/cccc/' "$PIXEL_GOLDEN"
    expect fail "a FEATURES_FORMAT_VERSION-only bump that moved a pixel (rule 5)"
    reset

    sed -i 's/aaaa/cccc/' "$PIXEL_GOLDEN"
    sed -i 's/FOUNDATION_VERSION: u32 = 1/FOUNDATION_VERSION: u32 = 2/' "$FOUNDATION_FILE"
    expect pass "a pixel golden changed alongside a FOUNDATION_VERSION bump (rule 2)"
    reset

    sed -i 's/FOUNDATION_VERSION: u32 = 1/FOUNDATION_VERSION: u32 = 2/' "$FOUNDATION_FILE"
    expect fail "a FOUNDATION_VERSION bump that moved no pixel (rule 3b)"
    reset

    sed -i 's/10.000/2.000/' "$FLATNESS_GOLDEN"
    expect fail "a flatness re-freeze with no version bump (rule 2c)"
    reset

    sed -i 's/13225  MF/13225  MF  extra/' "$FLATNESS_GOLDEN"
    expect pass "a derived column added to the freeze is not a re-freeze (rule 2c)"
    reset

    printf 'tapestry   b.elf   4.000   9.00   30.0000   50.000   13225  MF\n' >>"$FLATNESS_GOLDEN"
    expect pass "a new (plate, fixture) freezing for the first time (rule 2c)"
    reset

    sed -i 's/10.000/2.000/' "$FLATNESS_GOLDEN"
    sed -i 's/aaaa/cccc/' "$PIXEL_GOLDEN"
    sed -i 's/PLATE_VERSION: u32 = 1/PLATE_VERSION: u32 = 2/' exeviz-render/src/plates/tapestry/mod.rs
    expect pass "a flatness re-freeze alongside a PLATE_VERSION bump (rule 2c)"
    reset

    # --- rule 2c, second instrument: §11.11.5's ink pair ------------------
    # The columns the pair check cannot see. A plate's ground is not hashed by
    # any pixel golden, so a change to it moves these two numbers and *nothing
    # else this script reads* — which is why they get their own comparison and
    # their own self-test cases rather than being trusted to ride along.
    sed -i 's/42.5000/40.0000/' "$FLATNESS_GOLDEN"
    expect fail "a frozen ink coverage re-cut with no version bump (rule 2c)"
    reset

    sed -i 's/66.000/70.000/' "$FLATNESS_GOLDEN"
    expect fail "a frozen ink depth re-cut with no version bump (rule 2c)"
    reset

    sed -i 's/42.5000   66.000/40.0000   70.000/' "$FLATNESS_GOLDEN"
    sed -i 's/aaaa/cccc/' "$PIXEL_GOLDEN"
    sed -i 's/PLATE_VERSION: u32 = 1/PLATE_VERSION: u32 = 2/' exeviz-render/src/plates/tapestry/mod.rs
    expect pass "an ink re-freeze alongside a PLATE_VERSION bump (rule 2c)"
    reset

    # The migration this rule was written under, and the reason `NF >= 8` is
    # the shape of the ink comparison: a row that did not carry the columns
    # gains them, its `(M, F)` pair does not move, and no pixel moves either.
    # The alternative reading — "the row changed, so something must be bumped"
    # — is a deadlock, because rules 3 and 3b reject every bump that moves no
    # pixel.
    sed -i 's/^tapestry   d.elf    4.000   9.00   13225  MF$/tapestry   d.elf    4.000   9.00   12.0000   33.000   13225  MF/' "$FLATNESS_GOLDEN"
    expect pass "a row that gains the ink columns is a first freeze, not a re-freeze (rule 2c)"
    reset

    sed -i 's/exeviz:foundation_version=1/exeviz:foundation_version=9/' "$PROVENANCE_GOLDEN"
    expect fail "a provenance golden changed with no stamped constant bumped (rule 2b)"
    reset

    # --- the new-fixture exemption ---
    printf '{"golden":1,"extra":true}\n' >"$FEATURE_GOLDEN_DIR/added.json"
    printf 'tapestry   fast   512   d.elf   dddd\n' >>"$PIXEL_GOLDEN"
    expect pass "a new fixture adds a feature golden and an image row, no bump"
    rm -f "$FEATURE_GOLDEN_DIR/added.json"
    reset

    printf 'tapestry   fast   512   d.elf   dddd\n' >>"$PIXEL_GOLDEN"
    expect pass "a new fixture adds a row without any version bump"
    reset

    printf 'tapestry   fast   512   d.elf   dddd\n' >>"$PIXEL_GOLDEN"
    sed -i 's/aaaa/cccc/' "$PIXEL_GOLDEN"
    expect fail "a new row does not license moving an existing one (rule 2)"
    reset

    # …and a new fixture does not excuse an upstream bump from moving the rest.
    echo '{"golden":2}' >"$FEATURE_GOLDEN_DIR/features.json"
    sed -i 's/ANALYSIS_VERSION: u32 = 5/ANALYSIS_VERSION: u32 = 6/' "$VERSION_FILE"
    printf 'tapestry   fast   512   d.elf   dddd\n' >>"$PIXEL_GOLDEN"
    sed -i 's/aaaa/cccc/' "$PIXEL_GOLDEN"
    expect fail "an ANALYSIS_VERSION bump still requires every pre-existing row to move"
    reset

    echo '{"golden":2}' >"$FEATURE_GOLDEN_DIR/features.json"
    sed -i 's/ANALYSIS_VERSION: u32 = 5/ANALYSIS_VERSION: u32 = 6/' "$VERSION_FILE"
    printf 'tapestry   fast   512   d.elf   dddd\n' >>"$PIXEL_GOLDEN"
    sed -i 's/aaaa/cccc/;s/bbbb/eeee/' "$PIXEL_GOLDEN"
    expect pass "…and passes once they all have, new row included"
    reset

    if [ "$wrong" -ne 0 ]; then
        echo "golden-version-rule: selftest failed $wrong of $checked cases" >&2
        return 1
    fi
    echo "golden-version-rule: selftest passed ($checked cases)"
}

# --- entry point -------------------------------------------------------------

if [ "${1:-}" = "selftest" ]; then
    selftest
    exit $?
fi

# `needs-full-set BASE` — does CI have to re-render every committed pixel row
# on this change?
#
# §11.3: "a FOUNDATION_VERSION or ANALYSIS_VERSION bump requires [the full set]
# to have been run on the head commit". That leg is what verifies rule 4b's
# premise, so the condition lives here, next to the rule, rather than being
# re-derived in the workflow where the two could drift apart. A constant that
# did not exist at the base counts as introduced, not bumped — and introducing
# one licenses golden movement, so the leg runs then too.
if [ "${1:-}" = "needs-full-set" ]; then
    needs_base=${2:-origin/main}
    repo_root=$(git rev-parse --show-toplevel 2>/dev/null || true)
    [ -n "$repo_root" ] && cd "$repo_root"
    for constant in ANALYSIS_VERSION NORMALIZATION_VERSION; do
        if [ "$(const_at "$needs_base" "$VERSION_FILE" "$constant")" != "$(const_at WORKTREE "$VERSION_FILE" "$constant")" ]; then
            echo yes
            exit 0
        fi
    done
    if [ "$(const_at "$needs_base" "$FOUNDATION_FILE" FOUNDATION_VERSION)" != "$(const_at WORKTREE "$FOUNDATION_FILE" FOUNDATION_VERSION)" ]; then
        echo yes
        exit 0
    fi
    echo no
    exit 0
fi

# The repository the *invocation* is in, not the one this file lives in: the
# self-test above runs the same script against a throwaway repo, and a
# hard-coded root would silently check the real one instead.
repo_root=$(git rev-parse --show-toplevel 2>/dev/null || true)
if [ -z "$repo_root" ]; then
    echo "golden-version-rule: not inside a git repository" >&2
    exit 2
fi
cd "$repo_root"

base=${1:-origin/main}
if ! git rev-parse --verify --quiet "$base^{commit}" >/dev/null; then
    echo "golden-version-rule: base ref '$base' does not resolve; pass one explicitly" >&2
    exit 2
fi

check "$base"

if [ "$failures" -ne 0 ]; then
    echo "golden-version-rule: $failures rule(s) violated against $base" >&2
    exit 1
fi

echo "golden-version-rule: goldens and version constants agree (base $base)"
