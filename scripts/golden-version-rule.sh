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
#   FORWARD
#     1. Feature goldens may change only alongside an ANALYSIS_VERSION or
#        FEATURES_FORMAT_VERSION bump.
#     2. Image goldens may change only alongside the owning plate's
#        PLATE_VERSION bump, **or** an upstream ANALYSIS_VERSION /
#        NORMALIZATION_VERSION bump. FEATURES_FORMAT_VERSION is deliberately
#        not an escape here: it appears in no tEXt chunk, so a pure schema-shape
#        bump moves sidecar bytes and no pixels.
#
#   INVERSE (staleness)
#     3. A PLATE_VERSION bump with that plate's image goldens untouched is
#        stale.
#     4. An ANALYSIS_VERSION or NORMALIZATION_VERSION bump with feature goldens
#        or *any* image golden untouched is stale. For images that is
#        guaranteed rather than likely: every PNG carries
#        `exeviz:analysis_version` and `exeviz:normalization_version` in its
#        tEXt chunks (§7.4.4), and any fingerprint movement reseeds every layer
#        (§6.1), so such a bump necessarily regenerates every image golden.
#     5. A FEATURES_FORMAT_VERSION-only bump requires touched *feature*
#        goldens and says nothing about image goldens — §12.4's sanctioned
#        short-field-name migration is exactly that, and must pass with every
#        image golden untouched.
#
# Three exemptions, all structural rather than convenient:
#
#   * A **new plate** (one whose PLATE_VERSION did not exist at the base) may
#     add its goldens freely: there is nothing for it to have bumped.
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
#   scripts/golden-version-rule.sh [BASE]     # BASE defaults to origin/main
#   scripts/golden-version-rule.sh selftest   # prove the rules fire
#
# The comparison is BASE against the **working tree**, so it is the same check
# locally with uncommitted work as in CI against a merge base.

set -euo pipefail

FEATURE_GOLDEN_DIR="exeviz-core/tests/golden"
IMAGE_GOLDEN="exeviz-cli/tests/golden/images.txt"
VERSION_FILE="exeviz-core/src/features/version.rs"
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

# The (plate, size, fixture) key of a golden row — everything but the hash.
row_key() {
    awk '{ print $1, $2, $3 }'
}

# Non-comment, non-blank lines of the image-golden table, at a ref or on disk.
image_rows() {
    local ref="$1" text
    if [ "$ref" = "WORKTREE" ]; then
        [ -f "$IMAGE_GOLDEN" ] || return 0
        text=$(cat -- "$IMAGE_GOLDEN")
    else
        text=$(git show "$ref:$IMAGE_GOLDEN" 2>/dev/null) || return 0
    fi
    grep -vE '^\s*(#|$)' <<<"$text" || true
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
    fmt_before=$(const_at "$base" "$VERSION_FILE" FEATURES_FORMAT_VERSION)
    fmt_after=$(const_at WORKTREE "$VERSION_FILE" FEATURES_FORMAT_VERSION)
    analysis_before=$(const_at "$base" "$VERSION_FILE" ANALYSIS_VERSION)
    analysis_after=$(const_at WORKTREE "$VERSION_FILE" ANALYSIS_VERSION)
    norm_before=$(const_at "$base" "$VERSION_FILE" NORMALIZATION_VERSION)
    norm_after=$(const_at WORKTREE "$VERSION_FILE" NORMALIZATION_VERSION)

    # `cond && var=1` would abort the whole script under `set -e` whenever the
    # condition is false, so every one of these is an explicit `if`.
    local fmt_bumped=0 analysis_bumped=0 norm_bumped=0
    if [ "$fmt_before" != "$fmt_after" ]; then fmt_bumped=1; fi
    if [ "$analysis_before" != "$analysis_after" ]; then analysis_bumped=1; fi
    if [ "$norm_before" != "$norm_after" ]; then norm_bumped=1; fi
    local upstream_bumped=$((analysis_bumped | norm_bumped))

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
            if [ "$plate_bumped" = 0 ] && [ "$upstream_bumped" = 0 ]; then
                fail "image goldens for plate \`$id\` changed with no PLATE_VERSION bump and no upstream ANALYSIS_VERSION/NORMALIZATION_VERSION bump (§11.9 rule 2)"
            fi
        else
            # --- rule 3 ---
            if [ "$plate_bumped" = 1 ]; then
                fail "plate \`$id\` bumped PLATE_VERSION $before → $after with its image goldens untouched — stale (§11.9 rule 3)"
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
            fail "ANALYSIS_VERSION/NORMALIZATION_VERSION bumped, but $(wc -l <<<"$unchanged") image golden row(s) are unchanged — every PNG embeds those constants, so all of them must move (§11.9 rule 4):"$'\n'"$(head -3 <<<"$unchanged")"
        fi
    fi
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
        "$(dirname "$IMAGE_GOLDEN")" exeviz-render/src/plates/tapestry
    cat >"$VERSION_FILE" <<'EOF'
pub const FEATURES_FORMAT_VERSION: u32 = 1;
pub const ANALYSIS_VERSION: u32 = 5;
pub const NORMALIZATION_VERSION: u32 = 1;
EOF
    cat >exeviz-render/src/plates/tapestry/mod.rs <<'EOF'
pub const PLATE_VERSION: u32 = 1;
pub const ID: &str = "tapestry";
EOF
    echo '{"golden":1}' >"$FEATURE_GOLDEN_DIR/features.json"
    cat >"$IMAGE_GOLDEN" <<'EOF'
# header
tapestry   512   a.elf   aaaa
tapestry   512   b.elf   bbbb
tapestry   512   c.bin   error
EOF
    mkdir -p scripts
    git add -A
    git commit -qm base
    local base
    base=$(git rev-parse HEAD)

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

    sed -i 's/aaaa/cccc/' "$IMAGE_GOLDEN"
    expect fail "an image golden changed with no version bump (rule 2)"
    reset

    sed -i 's/aaaa/cccc/' "$IMAGE_GOLDEN"
    sed -i 's/PLATE_VERSION: u32 = 1/PLATE_VERSION: u32 = 2/' exeviz-render/src/plates/tapestry/mod.rs
    expect pass "an image golden changed alongside a PLATE_VERSION bump"
    reset

    sed -i 's/PLATE_VERSION: u32 = 1/PLATE_VERSION: u32 = 2/' exeviz-render/src/plates/tapestry/mod.rs
    expect fail "a PLATE_VERSION bump with untouched image goldens (rule 3)"
    reset

    echo '{"golden":2}' >"$FEATURE_GOLDEN_DIR/features.json"
    expect fail "a feature golden changed with no version bump (rule 1)"
    reset

    echo '{"golden":2}' >"$FEATURE_GOLDEN_DIR/features.json"
    sed -i 's/ANALYSIS_VERSION: u32 = 5/ANALYSIS_VERSION: u32 = 6/' "$VERSION_FILE"
    expect fail "an ANALYSIS_VERSION bump that left image goldens behind (rule 4)"

    sed -i 's/aaaa/cccc/;s/bbbb/dddd/' "$IMAGE_GOLDEN"
    expect pass "an ANALYSIS_VERSION bump that moved every golden — the error row is exempt"
    reset

    echo '{"golden":2}' >"$FEATURE_GOLDEN_DIR/features.json"
    sed -i 's/FEATURES_FORMAT_VERSION: u32 = 1/FEATURES_FORMAT_VERSION: u32 = 2/' "$VERSION_FILE"
    expect pass "a FEATURES_FORMAT_VERSION-only bump leaves image goldens alone (rule 5)"
    reset

    # --- the new-fixture exemption ---
    printf '{"golden":1,"extra":true}\n' >"$FEATURE_GOLDEN_DIR/added.json"
    printf 'tapestry   512   d.elf   dddd\n' >>"$IMAGE_GOLDEN"
    expect pass "a new fixture adds a feature golden and an image row, no bump"
    rm -f "$FEATURE_GOLDEN_DIR/added.json"
    reset

    printf 'tapestry   512   d.elf   dddd\n' >>"$IMAGE_GOLDEN"
    expect pass "a new fixture adds a row without any version bump"
    reset

    printf 'tapestry   512   d.elf   dddd\n' >>"$IMAGE_GOLDEN"
    sed -i 's/aaaa/cccc/' "$IMAGE_GOLDEN"
    expect fail "a new row does not license moving an existing one (rule 2)"
    reset

    # …and a new fixture does not excuse an upstream bump from moving the rest.
    echo '{"golden":2}' >"$FEATURE_GOLDEN_DIR/features.json"
    sed -i 's/ANALYSIS_VERSION: u32 = 5/ANALYSIS_VERSION: u32 = 6/' "$VERSION_FILE"
    printf 'tapestry   512   d.elf   dddd\n' >>"$IMAGE_GOLDEN"
    sed -i 's/aaaa/cccc/' "$IMAGE_GOLDEN"
    expect fail "an ANALYSIS_VERSION bump still requires every pre-existing row to move"
    reset

    echo '{"golden":2}' >"$FEATURE_GOLDEN_DIR/features.json"
    sed -i 's/ANALYSIS_VERSION: u32 = 5/ANALYSIS_VERSION: u32 = 6/' "$VERSION_FILE"
    printf 'tapestry   512   d.elf   dddd\n' >>"$IMAGE_GOLDEN"
    sed -i 's/aaaa/cccc/;s/bbbb/eeee/' "$IMAGE_GOLDEN"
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
