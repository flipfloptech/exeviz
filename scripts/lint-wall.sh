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
#   4. no crate source names the two blend modes §2.3 puts off-limits.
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
# six times (§4.1), so `container::name_at` is now the only reader and the
# alternatives are banned. clippy.toml carries the same list as
# `disallowed-methods`; this scan is the belt to that brace, because it also
# catches a call written through a re-export or a type alias clippy resolves
# differently. Comment-only lines are skipped so the module may name what it
# forbids.
name_api='\.(section_name|name_from_pointer|hint_name)\(|StringTable::(get|new)\(|\.versions\(endian|\.exports\(\)'
name_hits=$(grep -rnE "$name_api" --include='*.rs' exeviz-core/src/container \
    | grep -vE ':[0-9]+:[[:space:]]*(//|/?\*)' || true)
if [ -n "$name_hits" ]; then
    fail "unbounded name resolution in the container parser (§4.1 — use container::name_at):"$'\n'"$name_hits"
else
    echo "lint-wall: ok: container names are read only through name_at"
fi

if [ "$failures" -ne 0 ]; then
    echo "lint-wall: $failures check(s) failed" >&2
    exit 1
fi

echo "lint-wall: all checks passed (${#expected[@]} diagnostics asserted)"
