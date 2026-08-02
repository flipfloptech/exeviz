#!/usr/bin/env bash
# Prove the lint wall (docs/DESIGN.md §10, mechanisms 2, 3 and 11) actually fires.
#
# A banned-construct list is worthless unless something checks that it rejects
# banned code *and* accepts ordinary code. This script compiles the two
# fixtures in tests/lint-wall/ with `clippy-driver` — the same lint engine
# `cargo clippy` runs, reading the same clippy.toml — and asserts:
#
#   1. tests/lint-wall/allowed.rs compiles clean (the wall is not over-broad);
#   2. tests/lint-wall/banned.rs is rejected, with every expected diagnostic
#      present (the wall is not silently empty);
#   3. the root Cargo.toml still denies the three `disallowed_*` lints for
#      every workspace crate (lists without levels lint nothing);
#   4. no crate source names the two blend modes §2.3 puts off-limits;
#   5. one bounded name reader in the container parser (§4.1);
#   6. no plate reaches into another plate's module, and no foundation module
#      reaches into a plate at all (§7.2.6);
#   7. one luminance convention, spelled in one place (§11.11.1);
#   8. every identifier-shaped citation in the tree's prose names something
#      the tree's code actually contains (§11.8.1 rule 1), asserted against
#      tests/lint-wall/citations.rs in both directions.
#
# Check 4 is a source scan rather than a clippy.toml entry because clippy
# cannot express it: `disallowed_types`/`disallowed_methods` reject enum
# variants ("expected a type, found a variant" — measured, not assumed).
# `BlendMode::ColorDodge` and `BlendMode::ColorBurn` are tiny-skia's only
# consumers of the approximate `recip_fast`, whose SSE, NEON and scalar forms
# disagree bit-for-bit, so either mode would split the aarch64 golden from the
# x86_64 ones (§2.3, §7.4.4, §10.9). Everything else the plates draw is
# backend-independent, which is why `simd` stays on.
#
# Not checkable here: the `rand::*` and `getrandom::*` entries in clippy.toml.
# Neither crate is in any dependency graph (rand_chacha pulls only rand_core),
# and clippy is silent about config paths whose crate is not loaded — those
# entries arm themselves the day someone adds `rand`, which is their purpose.
# Once the crate *is* loaded, a path that no longer resolves is reported as
# "<path> does not refer to a reachable function/type" — a warning that
# `-D warnings` does not upgrade, so the CI clippy step greps for that string
# and fails on it. Deliberate version-span entries (the rand ≤ 0.9 vs 0.10
# spellings) carry `allow-invalid = true` so only genuine rot is loud.
#
# Usage: scripts/lint-wall.sh   (run from anywhere; CI runs it in the clippy job)

set -euo pipefail

repo_root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
cd "$repo_root"

if ! command -v clippy-driver >/dev/null 2>&1; then
    echo "lint-wall: clippy-driver not found; install the clippy component" >&2
    exit 127
fi

export CLIPPY_CONF_DIR="$repo_root"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

run_driver() {
    clippy-driver \
        --edition 2021 \
        --crate-type lib \
        --emit=metadata \
        --out-dir "$tmp" \
        -D clippy::disallowed_macros \
        -D clippy::disallowed_methods \
        -D clippy::disallowed_types \
        "$1"
}

failures=0
fail() {
    echo "lint-wall: FAIL: $*" >&2
    failures=$((failures + 1))
}

# --- 1. ordinary code passes ------------------------------------------------
if out=$(run_driver tests/lint-wall/allowed.rs 2>&1); then
    if [ -n "$out" ]; then
        fail "allowed.rs compiled but produced diagnostics:"$'\n'"$out"
    else
        echo "lint-wall: ok: tests/lint-wall/allowed.rs is clean"
    fi
else
    fail "allowed.rs was rejected by the lint wall:"$'\n'"$out"
fi

# --- 2. banned code is rejected --------------------------------------------
if banned_out=$(run_driver tests/lint-wall/banned.rs 2>&1); then
    fail "banned.rs compiled cleanly — the lint wall is not firing"
    banned_out=""
else
    echo "lint-wall: ok: tests/lint-wall/banned.rs was rejected"
fi

expected=(
    'disallowed type `std::collections::HashMap`'
    'disallowed type `std::collections::HashSet`'
    'disallowed type `std::time::SystemTime`'
    'disallowed type `std::time::Instant`'
    'disallowed method `f64::sin`'
    'disallowed method `f64::cos`'
    'disallowed method `f64::powf`'
    'disallowed method `f64::cbrt`'
    'disallowed method `f64::ln`'
    'disallowed method `f64::log2`'
    'disallowed method `f64::exp`'
    'disallowed method `f64::atan2`'
    'disallowed method `f32::tanh`'
    'disallowed method `f32::powi`'
    'disallowed method `std::time::SystemTime::now`'
    'disallowed method `std::time::Instant::now`'
    'disallowed method `std::process::id`'
    'disallowed method `std::env::var`'
    'disallowed method `std::env::vars_os`'
    'disallowed method `std::env::current_dir`'
    'disallowed macro `std::dbg`'
)
for want in "${expected[@]}"; do
    if ! grep -qF -- "$want" <<<"$banned_out"; then
        fail "expected diagnostic missing from banned.rs output: $want"
    fi
done

# --- 3. the workspace still denies the lints --------------------------------
for lint in disallowed_macros disallowed_methods disallowed_types; do
    if ! grep -qE "^${lint} = \"deny\"" Cargo.toml; then
        fail "root Cargo.toml no longer denies clippy::${lint} for the workspace"
    fi
done

# --- 4. no backend-dependent blend modes in crate sources -------------------
# `simd` makes `recip_fast` architecture-specific, and ColorDodge/ColorBurn are
# its only callers, so either mode breaks the §10.9 three-triple promise.
# Comment-only lines are skipped so the crate docs may name what they forbid;
# a doc example that actually used one would slip through, which is a trade
# accepted for keeping the prohibition documented where it is enforced.
blend_hits=$(grep -rnE '\bColor(Dodge|Burn)\b' --include='*.rs' exeviz-core exeviz-render exeviz-cli \
    | grep -vE ':[0-9]+:[[:space:]]*(//|\*)' || true)
if [ -n "$blend_hits" ]; then
    fail "backend-dependent blend mode used (§2.3, §7.4.4, §10.9 — recip_fast differs on SSE/NEON/scalar):"$'\n'"$blend_hits"
else
    echo "lint-wall: ok: no ColorDodge/ColorBurn in crate sources"
fi

# --- 5. one bounded name reader in the container parser ---------------------
# Every container name is "bytes at an offset, up to the next NUL", and every
# library API that resolves one scans to that NUL with no bound but the size of
# the string table — once per table entry. The parser rediscovered that defect
# seven times (§4.1), so `container::name_at` is the only reader and everything
# else is refused.
#
# clippy.toml refuses those APIs *by name*, which is precise but is a list: when
# this scan was a list too, five unlisted siblings passed both walls
# (`SymbolTable::symbol_name`, `Verneed::file`, `Vernaux::name`,
# `Verdaux::name`, `ExportTable::forward_string`). So this half is a rule about
# the shape of the call, inverted: **any** method whose name contains `name` or
# `string` is refused, and the handful that are safe are listed here instead.
# A name-resolving API in `object` — including one not written yet — is spelled
# that way and fails by default; the module's own bounded readers are free
# functions (`name_at`, `section_name`, `raw_section_name`, `coff_strings`,
# `decode_name`, `fold_library`), which a method-call pattern does not match.
#
# The exemptions, each one checked rather than assumed:
#   .sh_name/.st_name/.vn_*/.vd_* — raw `u32` header fields (an offset, which
#                                   is then read with `name_at`)
#   .string_section()            — returns a `SectionIndex`, not a string
#   .name_iter()                 — returns `(u32, u16)` pairs, not strings
#   .to_string()                 — `std::fmt::Display`
#   .thunk_name()                — this module's own bounded PE reader
#   StringTable::default()       — an *empty* table, which reads nothing; it is
#                                  the one `StringTable` the module names, and
#                                  clippy.toml bans the type so that use also
#                                  carries an `#[allow]` and a reason
# Adding to that list is a deliberate act; adding a new unbounded reader is not.
# Comment-only lines are skipped so the module may name what it forbids.
name_method='\.[a-z_]*(name|string)[a-z_]*\('
name_ctor='StringTable::|\.versions\(endian|\.exports\(\)'
name_safe='\.(sh_name|st_name|vn_[a-z]*|vna_[a-z]*|vd_[a-z]*|vda_[a-z]*|string_section|name_iter|to_string|thunk_name)\(|StringTable::default\(\)'
name_hits=$(grep -rnE "$name_method|$name_ctor" --include='*.rs' exeviz-core/src/container \
    | grep -vE ':[0-9]+:[[:space:]]*(//|/?\*)' \
    | grep -vE "$name_safe" \
    | grep -vE '#\[allow\(clippy::disallowed_types\)\]' || true)
if [ -n "$name_hits" ]; then
    fail "name resolution outside container::name_at (§4.1 — a call whose name says it resolves a name):"$'\n'"$name_hits"
else
    echo "lint-wall: ok: container names are read only through name_at"
fi

# --- 6. the §7.2.6 boundary, in both directions -----------------------------
# "A plate may not reach into another plate's module; shared code moves to the
# foundation with a FOUNDATION_VERSION bump or it does not move." Twelve plates
# were prototyped in twelve worktrees from one commit, and the cheap failure
# mode is a plate PR that quietly imports the previous plate's helper instead of
# proposing it as foundation — which turns a `PLATE_VERSION` bump into a change
# that moves two plates' goldens, and leaves the shared numeric with two owners.
#
# Neither direction is expressible in clippy.toml: `disallowed_types` names
# types, and this is a rule about *which module* a path starts in.
#
# The scan is textual and deliberately blunt. `super::` inside a plate resolves
# within that plate, so only absolute `crate::plates::<other>` and
# `exeviz_render::plates::<other>` paths are refused — which is exactly how a
# cross-plate reach has to be spelled.
plate_dirs=$(find exeviz-render/src/plates -mindepth 1 -maxdepth 1 -type d -printf '%f\n' 2>/dev/null | sort)
cross_hits=""
for plate in $plate_dirs; do
    for other in $plate_dirs; do
        [ "$plate" = "$other" ] && continue
        hits=$(grep -rnE "(crate|exeviz_render)::plates::${other}\b" \
            --include='*.rs' "exeviz-render/src/plates/${plate}" 2>/dev/null \
            | grep -vE ':[0-9]+:[[:space:]]*(//|/?\*)' || true)
        [ -n "$hits" ] && cross_hits="${cross_hits}${hits}"$'\n'
    done
done
if [ -n "$cross_hits" ]; then
    fail "a plate reached into another plate's module (§7.2.6 — shared code moves to the foundation with a FOUNDATION_VERSION bump, or it does not move):"$'\n'"$cross_hits"
else
    echo "lint-wall: ok: no plate reaches into another plate"
fi

# The other direction: the foundation may not depend on a plate. A `field/` or
# `tone/` function that imported a plate's constant would make the plate's
# tuning part of the shared numerics, which is the §11.9 blast radius the
# boundary exists to bound (132 goldens instead of 11).
#
# Scanned by **exclusion**, not by enumeration: everything under
# `exeviz-render/src` that is not `plates/` is foundation (§7.2.6), so a
# foundation module is covered on the day it lands. The list this replaces was
# hand-maintained, and a probe `furniture.rs` — a module §7.2.6 names as
# foundation and which does not exist yet — passed it silently. This is the
# direction eleven plate PRs lean on, so it may not have a hole shaped like a
# file nobody has written.
#
# `lib.rs` is scanned too: its `pub mod plates;` and `pub use plates::Tapestry;`
# do not match a `crate::plates::…` path, so declaring and re-exporting the
# registry stays legal while reaching into a plate's insides does not.
foundation_hits=$(grep -rnE '(crate|exeviz_render)::plates::' --include='*.rs' \
    exeviz-render/src 2>/dev/null \
    | grep -vE '^exeviz-render/src/plates/' \
    | grep -vE ':[0-9]+:[[:space:]]*(//|/?\*)' || true)
if [ -n "$foundation_hits" ]; then
    fail "a foundation module reached into a plate (§7.2.6):"$'\n'"$foundation_hits"
else
    echo "lint-wall: ok: the foundation does not reach into any plate"
fi

# --- 7. one luminance convention, in one place (§11.11.1) -------------------
# "The measurement ships as a shared test helper, not as prose, and the helper
# is what every plate's harness row calls." That sentence was unenforced, and
# it was already false: PR 18 shipped a fourth copy of the Rec.709 sRGB-code
# luminance inside one plate's corpus test, twelve lines from the copy it was
# meant to replace, and by PR 18b the literal appeared at seven sites outside
# the metric module — three in murmuration's tests, two in the sweeps, two in
# the CLI's corpus tests. Every one of them now calls `flatness::luma` or
# `flatness::luma_plane`.
#
# Two files may name the coefficients, and the second is not an oversight:
#
#   * `flatness.rs` — §11.11.1's convention, on 0–255 sRGB codes;
#   * `field/light.rs` — the same three numbers on **linear light**, which is a
#     different measurement (§11.11.1 measures 10.06 against 5.59 on one
#     render) and is *foundation* code every plate calls. It may not depend on
#     the metric module, because the metric module's own claim is that nothing
#     on a rendering path calls it — so this is a deliberate second spelling,
#     documented at both ends, rather than a duplicate to fold away.
#
# Comment lines are skipped: a doc comment quoting the convention is what
# §11.11.1 asks for, and the check is about code.
luma_hits=$(grep -rn '0\.2126' --include='*.rs' \
    exeviz-core exeviz-render exeviz-cli fixtures 2>/dev/null \
    | grep -vE '^exeviz-render/src/flatness\.rs:' \
    | grep -vE '^exeviz-render/src/field/light\.rs:' \
    | grep -vE ':[0-9]+:[[:space:]]*(//|/?\*)' || true)
if [ -n "$luma_hits" ]; then
    fail "a luminance convention was spelled out instead of calling flatness::luma (§11.11.1 — the metric ships as a shared helper, and only flatness.rs and field/light.rs may name the coefficients):"$'\n'"$luma_hits"
else
    echo "lint-wall: ok: one luminance convention, spelled in one place"
fi

# --- 8. a citation names something that exists (§11.8.1 rule 1) -------------
# "A quoted figure that no longer exists in the tree is a stale citation, which
# is the failure one grade below a stale claim." Nothing enforced that, and it
# went wrong in three consecutive plate PRs; review caught each one by hand.
# A stale citation sends the next reader to something that is not there, and it
# usually means the *claim* beside it was not re-checked either — the four
# `the_ink_this_plate_lays_down_is_frozen` citations this check first found
# also carried the instrument's band as ±5% where the constant is 0.01.
#
# The rule: a backticked identifier in prose must name something the tree's
# **code** contains. Both halves of that are deliberate.
#
# *Prose* is every comment — `///`, `//!`, `//`, `/* */`, and the tail of a
# line whose head is code — plus every tracked `.md`. *Code* is everything
# else, and it is scanned as words rather than as definitions: a citation
# resolves against a `fn`, a `struct`, a `const`, a field, a method this tree
# calls, a `mod`, a macro or an enum variant, without the check having to know
# which. That is what keeps the false-positive rate at zero.
#
# The throwaway prototype this replaces resolved against `fn` names alone.
# Re-run tree-wide it knows 2,096 names and reports **54 distinct** unresolved
# ones, of which **7** are defects and **47** are not: a doc comment
# legitimately cites JSON field names (`opclass_mix_b64`), `exeviz:caps` keys
# (`carto_routes`), lint names (`unreachable_pub`), test *files*
# (`interference_corpus`), upstream APIs (tiny-skia's `scalar_cube_root`) and
# APIs this tree deliberately refuses to call (`object`'s `name_from_pointer`,
# named four times by §4.1's own prohibition). None of those is a citation of a
# test, and every one of them appears in this tree's code — so resolving
# against code rather than against definitions removes the noise instead of
# suppressing it, and it costs nothing: the shipped check reports 11 distinct
# unresolved names, and all 11 are defects.
#
# The shape threshold — **three underscores**, i.e. four words or more — is
# the other half, and it is measured rather than guessed. It is the shape of
# this project's test names: 1,142 of the 1,174 `#[test]` functions in the
# tree, 97.3%, are spelled that way, and it is the class that actually went
# stale (loom, sediment, interference). Relaxing it to two underscores adds
# one real defect and seven false ones — `solve_cubic_poly` and
# `scalar_cube_root` inside tiny-skia, `treat_as_hairline`,
# `uncompressed_latin1_text` in the `png` crate, two clippy lint names, and
# `name_from_pointer` — which is an allowlist longer than the defects it buys,
# and §11.8.1's own reasoning says a narrow check that holds beats a broad one
# that gets suppressed. The one it misses is recorded rather than hidden:
# `Descent::find_table_base` (the method is `find_table`), fixed in this PR and
# not defended by this check.
#
# There is deliberately **no allowlist**, and the escape hatch is a convention
# rather than a list: a name that is *meant* not to exist — one a comment is
# proposing, or one it is quoting as retracted — is spelled **without
# backticks**, which is also how it stops looking like a citation to a reader.
# The tree already does that for retracted prose (murmuration's tests quote
# §7.15's withdrawn sentence verbatim, introduced by "§7.15 said, before this
# PR amended it"), and cartography's `fitted_title` now does it for a withdrawn
# test name. `citation_exempt` below exists for the case that convention cannot
# cover — a backticked name that must stay backticked and must not exist — and
# it is empty, because on 307 citations nothing needed it. Adding to it is a
# deliberate act, the same one check 5's exemption list is.
#
# The file list comes from `git ls-files`: the wall judges what is committed,
# so an untracked scratch note is not held to the rule and a tracked file
# cannot be missed by a `find` that forgot a directory.
#
# The awk below is POSIX — no `gensub`, no `length(array)`, no `delete` — since
# `awk` is mawk on the ubuntu-24.04 runner and gawk on most developer machines.
# Checked rather than assumed: it prints byte-identical output under `gawk`,
# `gawk --posix` and `gawk --traditional`.
citation_exempt=""

cat >"$tmp/citations.awk" <<'AWK'
# Split each line into code and prose, harvest identifiers from the code of
# every file but the fixture, and judge every backticked identifier in the
# prose of either the whole tree (`scan_only` empty, fixture excluded) or the
# fixture alone (`scan_only` = the fixture).
function harvest(s,   n, a, i) {
    n = split(s, a, /[^A-Za-z0-9_]+/)
    for (i = 1; i <= n; i++)
        if (a[i] != "")
            known[a[i]] = 1
}
BEGIN {
    n = split(exempt, e, " ")
    for (i = 1; i <= n; i++)
        if (e[i] != "")
            exempted[e[i]] = 1
}
FNR == 1 {
    inblock = 0
    rust = (FILENAME ~ /\.rs$/)
}
{
    prose = $0
    if (rust) {
        code = $0
        prose = ""
        if (inblock) {
            i = index(code, "*/")
            if (i > 0) {
                prose = substr(code, 1, i - 1)
                code = substr(code, i + 2)
                inblock = 0
            } else {
                prose = code
                code = ""
            }
        }
        i = index(code, "//")
        if (i > 0) {
            prose = prose " " substr(code, i)
            code = substr(code, 1, i - 1)
        }
        while ((i = index(code, "/*")) > 0) {
            rest = substr(code, i + 2)
            j = index(rest, "*/")
            if (j > 0) {
                prose = prose " " substr(rest, 1, j - 1)
                code = substr(code, 1, i - 1) " " substr(rest, j + 2)
            } else {
                prose = prose " " rest
                code = substr(code, 1, i - 1)
                inblock = 1
                break
            }
        }
        # A fixture that is deliberately stale may not vouch for itself.
        if (FILENAME != fixture)
            harvest(code)
    }
    if (scan_only == "") {
        if (FILENAME == fixture)
            next
    } else if (FILENAME != scan_only) {
        next
    }
    while (match(prose, /`[^`]+`/)) {
        token = substr(prose, RSTART + 1, RLENGTH - 2)
        prose = substr(prose, RSTART + RLENGTH)
        sub(/\(\)$/, "", token)     # `some_test()` cites `some_test`
        sub(/^.*::/, "", token)     # `a::b::some_test` likewise
        if (token !~ /^[a-z][a-z0-9_]*$/)
            continue
        if (gsub(/_/, "_", token) < min_underscores)
            continue
        checked++
        where[++found] = FILENAME ":" FNR
        cited[found] = token
    }
}
END {
    for (i = 1; i <= found; i++)
        if (!(cited[i] in known) && !(cited[i] in exempted))
            printf "%s: `%s`\n", where[i], cited[i]
    printf "@@ %d\n", checked
}
AWK

citation_fixture=tests/lint-wall/citations.rs
mapfile -t citation_files < <(git ls-files -- '*.rs' '*.md')
# A failure inside a process substitution does not reach `set -e`, and awk with
# no file operands reads stdin — which would hang the wall rather than fail it.
if [ "${#citation_files[@]}" -lt 2 ]; then
    fail "the citation check found ${#citation_files[@]} file(s) to read; \`git ls-files\` is how it enumerates the tree, so this has to run inside the checkout"
    citation_files=(/dev/null)
fi
run_citations() {
    awk -v min_underscores=3 -v exempt="$citation_exempt" \
        -v fixture="$citation_fixture" -v scan_only="$1" \
        -f "$tmp/citations.awk" "${citation_files[@]}"
}

citation_out=$(run_citations "")
citation_count=${citation_out##*@@ }
citation_hits=$(grep -v '^@@ ' <<<"$citation_out" || true)
if [ -n "$citation_hits" ]; then
    fail "a citation names something this tree does not contain (§11.8.1 rule 1 — a quoted name that no longer exists sends the next reader to nothing, and usually means the claim beside it was not re-checked either):"$'\n'"$citation_hits"
else
    echo "lint-wall: ok: $citation_count citations name something that exists"
fi

# The fixture, in both directions: every stale citation in it is flagged with
# its file, its line and its name, and every live one beside it is not. The
# second half is what says the check is not simply flagging everything — it is
# `allowed.rs`'s job, done for this check.
expected_citations=(
    "$citation_fixture:57: \`the_ink_this_plate_lays_down_is_frozen\`"
    "$citation_fixture:61: \`the_tiling_covers_its_disc_without_gaps\`"
    "$citation_fixture:64: \`a_test_this_fixture_invented_and_nobody_ever_wrote\`"
    "$citation_fixture:67: \`registry_is_never_empty\`"
)
fixture_out=$(run_citations "$citation_fixture")
fixture_count=${fixture_out##*@@ }
fixture_hits=$(grep -v '^@@ ' <<<"$fixture_out" || true)
for want in "${expected_citations[@]}"; do
    if ! grep -qxF -- "$want" <<<"$fixture_hits"; then
        fail "the stale-citation check did not fire on its own fixture: $want"
    fi
done
fixture_found=$(grep -c . <<<"$fixture_hits" || true)
if [ "$fixture_found" -ne "${#expected_citations[@]}" ]; then
    fail "tests/lint-wall/citations.rs produced $fixture_found flags, not ${#expected_citations[@]} — a live citation in it went stale, or the check became over-broad:"$'\n'"$fixture_hits"
else
    echo "lint-wall: ok: the fixture's ${#expected_citations[@]} stale citations fire and its $((fixture_count - fixture_found)) live ones do not"
fi

if [ "$failures" -ne 0 ]; then
    echo "lint-wall: $failures check(s) failed" >&2
    exit 1
fi

echo "lint-wall: all checks passed ($((${#expected[@]} + ${#expected_citations[@]})) diagnostics asserted)"
