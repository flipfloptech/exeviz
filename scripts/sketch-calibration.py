#!/usr/bin/env python3
"""The scheduled sketch calibration of Resolved Question 1 (docs/DESIGN.md §5.5).

`NORMALIZATION_VERSION` 1 may freeze only after 8 lanes / 6-of-8 has been
validated on a real corpus, against stated acceptance criteria:

  1. same-program pairs with a **function-set delta ≤ 5%** agree on **≥ 6 of 8
     lanes** in **≥ 90%** of cases;
  2. **unrelated** pairs agree on ≥ 6 of 8 lanes in **≤ 1%** of cases —
     judged on the **host binaries alone**, since pairs of generated programs
     are unrelated in an easy way and dilute the rate by roughly half;
  3. ByteOnly low-diversity inputs are reviewed against the same two numbers.

This script is that study, made repeatable. It is **not** a CI test: it needs a
C toolchain and a machine's worth of binaries, and its numbers are properties of
the corpus it is pointed at, not of the tree. Run it by hand when a token rule,
the lane construction, the lane count or the 6-of-8 threshold is proposed for a
change — which, after the freeze, is a `NORMALIZATION_VERSION` event anyway.

    scripts/sketch-calibration.py --exeviz target/release/exeviz

What it builds and measures
---------------------------

* **Same-program pairs.** `--programs` C programs are generated (a fixed
  pseudo-random shape drawn from a fixed seed, so the corpus is reproducible),
  each with `--functions` routines of mixed shape: counted loops, switches,
  recursion, string and struct work, libc calls. Each program is then rebuilt
  as: the same source from a different directory (a *rebuild*), one function
  body edited, three edited, one function added, `-O1` instead of `-O2`, and
  the same source through the other compiler. The pair's **function-set delta**
  is measured from the sidecars, not assumed from the edit — a one-line change
  to a hot function can move more than one `norm_hash`.
* **Unrelated pairs.** Every distinct pair of *different* programs in the
  generated corpus, plus every distinct pair of the sampled system binaries.
* **ByteOnly low-diversity inputs**, in **two container populations**.
  Mostly-zero, sparse, repeated-pattern, plain-text and two independent
  high-entropy payloads — the case §5.6 names as one where lanes might collide
  for a bad reason — each wrapped both in one shared minimal ELF header and in
  a per-file varied one. A degenerate payload contributes a single distinct
  trigram point, so a study with one shared wrapper measures its own harness;
  the difference between the two rows is the actual finding.
* **Stripped proximity.** §11.7's two numbers (≥ 75% of the stripped canonical
  multiset shared, ≥ 6/8 lanes) on `strip`ped copies of real binaries, reported
  for PR 13, which owns that threshold.

Everything is measured through the shipping analysis path: `exeviz features` for
the multisets, `exeviz fingerprint --json` for the lanes.
"""

from __future__ import annotations

import argparse
import concurrent.futures
import json
import os
import random
import shutil
import subprocess
import sys
import tempfile
from collections import Counter
from itertools import combinations
from pathlib import Path

LANES = 8
AGREE_THRESHOLD = 6
SMALL_DELTA_PERCENT = 5.0
# Below this many canonical functions a binary is mostly its C runtime, and two
# such binaries share most of what identity can see. Reported separately rather
# than filtered away.
SUBSTANTIAL_FUNCTIONS = 20


# --------------------------------------------------------------------------
# corpus generation
# --------------------------------------------------------------------------

BODIES = [
    # A counted loop with an accumulator.
    "long a=0; for(long i=0;i<n;i++){{ a += (i*{k}) ^ (a>>3); }} return a;",
    # A switch — the shape §4.4.2's jump-table matcher looks for.
    "switch(n & 7){{ case 0: return n+{k}; case 1: return n*{k}; case 2: return n^{k};"
    " case 3: return n-{k}; case 4: return n/({k}+1); case 5: return n%({k}+3);"
    " case 6: return ~n; default: return n<<1; }}",
    # Nested loops.
    "long a={k}; for(long i=0;i<n;i++) for(long j=0;j<8;j++) a += i^j; return a;",
    # String work through libc.
    "char b[64]; snprintf(b,sizeof b,\"%ld-{k}\",n); return (long)strlen(b) + b[0];",
    # Struct/pointer chasing.
    "struct s{{long x; long y;}} v[4]; for(int i=0;i<4;i++){{v[i].x=i*{k}; v[i].y=n^i;}}"
    " long a=0; for(int i=0;i<4;i++) a+=v[i].x*v[i].y; return a;",
    # Recursion.
    "if(n<2) return n+{k}; return f{sib}(n-1) + f{sib}(n-2);",
    # Bit twiddling.
    "unsigned long u=(unsigned long)n; u^=u>>{shift}; u*=0x9e3779b97f4a7c15UL; u^=u>>31;"
    " return (long)(u+{k});",
    # Floating point.
    "double d=(double)n*{k}.5; d=d*d+1.0; return (long)d;",
    # A libc call plus a branch.
    "if(n>{k}) {{ return (long)abs((int)n) + {k}; }} else {{ return (long)labs(n) - {k}; }}",
]

PRELUDE = """#include <stdio.h>
#include <stdlib.h>
#include <string.h>

"""


def program_source(rng: random.Random, functions: int, edits: list[int], extra: bool) -> str:
    """One C program: `functions` routines plus a `main` that calls them all.

    `edits` names the routines whose body is replaced with a different shape —
    that is the "small change" the calibration is about. `extra` appends one
    more routine, the other small change.
    """
    shapes = [rng.randrange(len(BODIES)) for _ in range(functions)]
    constants = [rng.randrange(1, 97) for _ in range(functions)]
    for index in edits:
        shapes[index] = (shapes[index] + 1 + rng.randrange(len(BODIES) - 1)) % len(BODIES)
        constants[index] = rng.randrange(101, 199)

    out = [PRELUDE]
    total = functions + (1 if extra else 0)
    # Forward declarations: the recursive shape calls its neighbour, which may
    # be defined later in the file.
    for index in range(total):
        out.append(f"long f{index}(long n);\n")
    for index in range(total):
        shape = shapes[index] if index < functions else rng.randrange(len(BODIES))
        constant = constants[index] if index < functions else 7
        body = BODIES[shape].format(
            k=constant, sib=(index + 1) % total, shift=(index % 17) + 3
        )
        out.append(f"__attribute__((noinline)) long f{index}(long n) {{ {body} }}\n")
    calls = " + ".join(f"f{index}(argc + {index})" for index in range(total))
    out.append(f"int main(int argc, char **argv) {{ (void)argv; long a = {calls};"
               f" printf(\"%ld\\n\", a); return (int)(a & 1); }}\n")
    return "".join(out)


def compile_program(source: str, out: Path, compiler: str, opt: str, cwd: Path) -> bool:
    """Compile one program; False when the toolchain refuses it."""
    src = cwd / "prog.c"
    src.write_text(source)
    result = subprocess.run(
        [compiler, opt, "-w", "-o", str(out), "prog.c"],
        cwd=cwd,
        capture_output=True,
    )
    if result.returncode != 0:
        print(f"  compile failed: {result.stderr.decode()[:200]}", file=sys.stderr)
        return False
    return True


def build_corpus(root: Path, programs: int, functions: int, seed: int,
                 compilers: list[str], jobs: int) -> list[dict]:
    """Build every program and its variants. Returns one record per program."""
    built = []
    pending: list[tuple[dict, str, str, str, str, Path, Path]] = []
    for index in range(programs):
        rng = random.Random(seed + index)
        base_source = program_source(random.Random(seed + index), functions, [], False)
        variants: dict[str, tuple[str, str, str]] = {
            # name: (source, compiler, optimisation)
            "base": (base_source, compilers[0], "-O2"),
            "rebuild": (base_source, compilers[0], "-O2"),
            "edit1": (
                program_source(random.Random(seed + index), functions,
                               [rng.randrange(functions)], False),
                compilers[0], "-O2"),
            "edit3": (
                program_source(random.Random(seed + index), functions,
                               rng.sample(range(functions), 3), False),
                compilers[0], "-O2"),
            "add1": (
                program_source(random.Random(seed + index), functions, [], True),
                compilers[0], "-O2"),
            "opt": (base_source, compilers[0], "-O1"),
        }
        if len(compilers) > 1:
            variants["cc"] = (base_source, compilers[1], "-O2")

        record: dict[str, object] = {"index": index, "paths": {}}
        built.append(record)
        for name, (source, compiler, opt) in variants.items():
            # A *rebuild* is the same source compiled somewhere else, so each
            # variant gets its own directory and the rebuild differs from the
            # base in nothing but that.
            cwd = root / f"p{index:03d}" / name
            cwd.mkdir(parents=True, exist_ok=True)
            pending.append((record, name, source, compiler, opt, cwd, cwd / "prog"))

    done = 0
    with concurrent.futures.ThreadPoolExecutor(max_workers=jobs) as pool:
        futures = {
            pool.submit(compile_program, source, binary, compiler, opt, cwd):
                (record, name, binary)
            for record, name, source, compiler, opt, cwd, binary in pending
        }
        for future in concurrent.futures.as_completed(futures):
            record, name, binary = futures[future]
            if future.result():
                record["paths"][name] = binary
            done += 1
            print(f"  compiled {done}/{len(pending)}", end="\r", file=sys.stderr)
    print(file=sys.stderr)

    for record in built:
        if "base" not in record["paths"]:
            continue
        # A stripped copy of the base, for §11.7's proximity numbers.
        stripped = root / f"p{record['index']:03d}" / "stripped"
        stripped.mkdir(parents=True, exist_ok=True)
        target = stripped / "prog"
        shutil.copy(record["paths"]["base"], target)
        if subprocess.run(["strip", str(target)], capture_output=True).returncode == 0:
            record["paths"]["strip"] = target
    return [record for record in built if "base" in record["paths"]]


def minimal_elf(payload: bytes, variant: int = 0) -> bytes:
    """The smallest valid ELF64 that carries `payload` and no executable bytes.

    §9.1 refuses a file it cannot identify as ELF or PE, and `--raw-salvage`
    (the documented opt-in) is PR 17's. So a degenerate *payload* is wrapped in
    a container here: one `PT_LOAD` with no `PF_X`, no section table. The
    absence of executable bytes is exactly §5.6's third trigger, so identity is
    ByteOnly for the reason under study.

    **`variant` is the correction PR 8's review demanded, and it changes the
    answer.** A 256 KiB zero-filled payload contributes *one* distinct trigram
    point; the wrapper contributes ~18. With one shared wrapper across every
    input, two degenerate files overlap in ~18 of ~20 points and MinHash duly
    reports Jaccard ≈ 0.8 — a measurement of the harness, not of the payloads.
    Real files differ in their headers, so `variant` perturbs the fields a
    linker genuinely varies (`EI_OSABI`, `EI_ABIVERSION`, the `EI_PAD` bytes a
    toolchain leaves its mark in, `e_entry`, `e_flags`, `p_vaddr`) while
    changing nothing else about the shape. Both populations are measured, and
    the difference between them *is* the finding.
    """
    header = bytearray(64)
    header[0:4] = b"\x7fELF"
    header[4] = 2      # ELFCLASS64
    header[5] = 1      # ELFDATA2LSB
    header[6] = 1      # EV_CURRENT
    if variant:
        header[7] = variant & 0xff              # EI_OSABI
        header[8] = (variant >> 8) & 0xff       # EI_ABIVERSION
        header[9:16] = bytes(
            (variant * (index + 3)) & 0xff for index in range(7)
        )                                       # EI_PAD
    header[16:18] = (2).to_bytes(2, "little")    # ET_EXEC
    header[18:20] = (62).to_bytes(2, "little")   # EM_X86_64
    header[20:24] = (1).to_bytes(4, "little")    # e_version
    header[24:32] = (0x400000 + variant * 0x1000).to_bytes(8, "little")  # e_entry
    header[32:40] = (64).to_bytes(8, "little")   # e_phoff
    header[48:52] = (variant * 0x0101).to_bytes(4, "little")  # e_flags
    header[52:54] = (64).to_bytes(2, "little")   # e_ehsize
    header[54:56] = (56).to_bytes(2, "little")   # e_phentsize
    header[56:58] = (1).to_bytes(2, "little")    # e_phnum
    header[58:60] = (64).to_bytes(2, "little")   # e_shentsize
    base = 0x400000 + variant * 0x21000
    phdr = b"".join([
        (1).to_bytes(4, "little"),        # PT_LOAD
        (4).to_bytes(4, "little"),        # PF_R — deliberately not PF_X
        (120).to_bytes(8, "little"),      # p_offset — straight after the phdr
        base.to_bytes(8, "little"),       # p_vaddr
        base.to_bytes(8, "little"),       # p_paddr
        len(payload).to_bytes(8, "little"),
        len(payload).to_bytes(8, "little"),
        (1).to_bytes(8, "little"),        # p_align
    ])
    # No padding: 4 KiB of alignment zeros would be a component every
    # low-diversity input shared, and the collision under study would be
    # partly this wrapper's doing.
    return bytes(header) + phdr + payload


def low_diversity_payloads() -> dict[str, bytes]:
    """§5.6's degenerate cases, as payloads: two zero-filled, two nearly-zero,
    two single-byte sleds, one plain ASCII text, and two independent
    high-entropy blobs as the control that *should* not collide."""
    rng = random.Random(0xC0FFEE)
    line = b"exeviz deterministic corpus line\n"
    return {
        "zeros-a": bytes(256 * 1024),
        "zeros-b": bytes(256 * 1024 + 4096),
        "sparse-a": bytes(256 * 1024 - 8) + b"exeviz\x00\x00",
        "sparse-b": b"exeviz\x00\x00" + bytes(256 * 1024 - 8),
        "pattern-90": b"\x90" * (256 * 1024),
        "pattern-cc": b"\xcc" * (256 * 1024),
        # Plain text: still low diversity by any normal standard, but with a
        # real vocabulary (~60 distinct trigrams) rather than one.
        "text": (line * (256 * 1024 // len(line) + 1))[: 256 * 1024],
        "random-a": bytes(rng.randrange(256) for _ in range(256 * 1024)),
        "random-b": bytes(rng.randrange(256) for _ in range(256 * 1024)),
    }


def low_diversity_inputs(root: Path) -> tuple[dict[str, Path], dict[str, Path]]:
    """The degenerate payloads in **two** container populations.

    `shared` wraps every payload in a byte-identical 120-byte ELF header, as
    the first version of this study did; `distinct` gives each its own header
    variation. The pair is the measurement: everything the shared population
    reports about "unrelated low-diversity inputs colliding" has to be checked
    against the population where the *container* is not a shared component,
    because ~18 of the ~20 distinct trigram points in a zero-filled file come
    from the wrapper.
    """
    shared_root = root / "shared-header"
    distinct_root = root / "distinct-header"
    shared_root.mkdir(parents=True, exist_ok=True)
    distinct_root.mkdir(parents=True, exist_ok=True)
    shared: dict[str, Path] = {}
    distinct: dict[str, Path] = {}
    for index, (name, payload) in enumerate(low_diversity_payloads().items()):
        path = shared_root / f"{name}.elf"
        path.write_bytes(minimal_elf(payload))
        shared[name] = path
        other = distinct_root / f"{name}.elf"
        other.write_bytes(minimal_elf(payload, variant=index + 1))
        distinct[name] = other
    return shared, distinct


def perturbed(path: Path, out: Path, offset: int = -64, width: int = 4) -> Path:
    """A copy of `path` with `width` bytes rewritten — §5.6's "a rewritten
    4-byte `TimeDateStamp`" case, which the lanes are supposed to survive."""
    data = bytearray(path.read_bytes())
    at = offset if offset >= 0 else max(0, len(data) + offset)
    for index in range(width):
        if at + index < len(data):
            data[at + index] ^= 0x5a
    out.write_bytes(bytes(data))
    return out


def system_binaries(count: int, max_bytes: int) -> list[Path]:
    """A deterministic sample of the host's own executables — the unrelated
    controls that no generator could fake."""
    candidates = []
    for directory in ("/usr/bin", "/usr/lib"):
        base = Path(directory)
        if not base.is_dir():
            continue
        for entry in sorted(base.iterdir()):
            if not entry.is_file() or entry.is_symlink():
                continue
            try:
                size = entry.stat().st_size
            except OSError:
                continue
            if size < 16 * 1024 or size > max_bytes:
                continue
            try:
                with open(entry, "rb") as handle:
                    if handle.read(4) != b"\x7fELF":
                        continue
            except OSError:
                continue  # unreadable by this user; not a corpus member
            candidates.append(entry)
    # Evenly spread across the (sorted) list rather than taking a prefix, so
    # the sample is not all of `/usr/bin/a*`.
    if len(candidates) <= count:
        return candidates
    stride = len(candidates) / count
    return [candidates[int(i * stride)] for i in range(count)]


# --------------------------------------------------------------------------
# measurement
# --------------------------------------------------------------------------


def identity_of(exeviz: Path, path: Path) -> dict | None:
    """The canonical multiset and the eight lanes, from the shipping pipeline."""
    result = subprocess.run(
        [str(exeviz), "features", str(path)], capture_output=True
    )
    if result.returncode != 0:
        return None
    features = json.loads(result.stdout)
    identity = features["identity"]
    multiset = Counter(
        function["norm_hash"]
        for function in features["code"]["functions"]
        if function["fingerprint_member"]
    )
    # How many *distinct* trigram points the cloud holds: the size of the set
    # §5.6's lanes are a MinHash over, and the number that explains a
    # low-diversity collision.
    import base64

    points = base64.b64decode(features["bytes"]["trigram"]["points_b64"])
    distinct = len({points[i:i + 3] for i in range(0, len(points) - 2, 3)})
    return {
        "path": str(path),
        "kind": identity["kind"],
        "fingerprint": identity["fingerprint"],
        "sketch": identity["sketch"],
        "multiset": multiset,
        "canonical": identity["discovery"]["canonical_function_count"],
        "trigram_points": distinct,
    }


def measure_all(exeviz: Path, paths: list[Path], jobs: int) -> dict[str, dict]:
    out: dict[str, dict] = {}
    with concurrent.futures.ThreadPoolExecutor(max_workers=jobs) as pool:
        futures = {pool.submit(identity_of, exeviz, path): path for path in paths}
        for done, future in enumerate(concurrent.futures.as_completed(futures), 1):
            record = future.result()
            if record is not None:
                out[record["path"]] = record
            print(f"  analyzed {done}/{len(paths)}", end="\r", file=sys.stderr)
    print(file=sys.stderr)
    return out


def lane_agreement(left: dict, right: dict) -> int:
    return sum(1 for a, b in zip(left["sketch"], right["sketch"]) if a == b)


def multiset_delta_percent(left: Counter, right: Counter) -> float:
    """Symmetric multiset difference as a percentage of the larger side.

    The quantity §5.5's estimate is about: the fraction of the canonical
    function multiset that changed. `(A △ B) / max(|A|, |B|)`.
    """
    if not left and not right:
        return 0.0
    difference = sum(((left - right) + (right - left)).values())
    return 100.0 * difference / max(sum(left.values()), sum(right.values()))


def shared_fraction(subset: Counter, superset: Counter) -> float:
    """§11.7's number: how much of `subset` is present in `superset`."""
    total = sum(subset.values())
    if total == 0:
        return 0.0
    return 100.0 * sum((subset & superset).values()) / total


# --------------------------------------------------------------------------
# reporting
# --------------------------------------------------------------------------


def summarize(name: str, pairs: list[tuple[str, int, float]]) -> dict:
    """One row of the report: how many pairs, how many agreed on ≥ 6 lanes."""
    if not pairs:
        return {"name": name, "pairs": 0, "agree": 0, "percent": 0.0, "mean_lanes": 0.0}
    agree = sum(1 for _, lanes, _ in pairs if lanes >= AGREE_THRESHOLD)
    return {
        "name": name,
        "pairs": len(pairs),
        "agree": agree,
        "percent": 100.0 * agree / len(pairs),
        "mean_lanes": sum(lanes for _, lanes, _ in pairs) / len(pairs),
        "mean_delta": sum(delta for _, _, delta in pairs) / len(pairs),
        "identical": sum(1 for _, lanes, _ in pairs if lanes == LANES),
    }


def print_table(title: str, rows: list[dict]) -> None:
    print(f"\n## {title}\n")
    print(f"{'group':<34}{'pairs':>7}{'≥6/8':>7}{'%':>8}{'mean lanes':>12}{'mean Δ%':>10}")
    print("-" * 78)
    for row in rows:
        print(
            f"{row['name']:<34}{row['pairs']:>7}{row['agree']:>7}"
            f"{row['percent']:>7.1f}%{row['mean_lanes']:>12.2f}"
            f"{row.get('mean_delta', 0.0):>10.2f}"
        )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exeviz", default="target/release/exeviz", type=Path)
    parser.add_argument("--programs", type=int, default=60)
    parser.add_argument("--functions", type=int, default=80)
    parser.add_argument("--seed", type=int, default=20260730)
    parser.add_argument("--system-binaries", type=int, default=100)
    parser.add_argument("--max-system-bytes", type=int, default=8 * 1024 * 1024)
    parser.add_argument("--jobs", type=int, default=4)
    parser.add_argument("--keep", type=Path, default=None,
                        help="keep the generated corpus in this directory")
    args = parser.parse_args()

    exeviz = args.exeviz.resolve()
    if not exeviz.is_file():
        print(f"no exeviz at {exeviz}; cargo build --release -p exeviz-cli", file=sys.stderr)
        return 2

    compilers = [name for name in ("gcc", "clang") if shutil.which(name)]
    if not compilers:
        print("no C compiler; the same-program corpus needs one", file=sys.stderr)
        return 2

    root = Path(tempfile.mkdtemp(prefix="exeviz-calib-")) if args.keep is None else args.keep
    root.mkdir(parents=True, exist_ok=True)
    print(f"corpus root: {root}", file=sys.stderr)

    print("building the same-program corpus…", file=sys.stderr)
    programs = build_corpus(root / "programs", args.programs, args.functions,
                            args.seed, compilers, args.jobs)
    low, low_distinct = low_diversity_inputs(root / "low-diversity")
    # §5.6's rebuild-proximity claim, on the ByteOnly path: four rewritten
    # bytes must leave the lanes alone even though the fingerprint moves.
    perturbations = {
        f"{name}~4B": perturbed(path, path.with_name(f"{path.stem}-perturbed.elf"))
        for name, path in low.items()
    }
    system = system_binaries(args.system_binaries, args.max_system_bytes)
    print(f"system binaries sampled: {len(system)}", file=sys.stderr)

    every: list[Path] = []
    for record in programs:
        every.extend(record["paths"].values())
    every.extend(low.values())
    every.extend(low_distinct.values())
    every.extend(perturbations.values())
    every.extend(system)
    print(f"analyzing {len(every)} inputs…", file=sys.stderr)
    measured = measure_all(exeviz, every, args.jobs)

    # --- same-program pairs ------------------------------------------------
    groups: dict[str, list[tuple[str, int, float]]] = {
        "rebuild (same source, new dir)": [],
        "edit: one function body": [],
        "edit: three function bodies": [],
        "add: one function": [],
        "-O1 vs -O2": [],
        "gcc vs clang": [],
        "stripped vs unstripped": [],
    }
    label = {
        "rebuild": "rebuild (same source, new dir)",
        "edit1": "edit: one function body",
        "edit3": "edit: three function bodies",
        "add1": "add: one function",
        "opt": "-O1 vs -O2",
        "cc": "gcc vs clang",
        "strip": "stripped vs unstripped",
    }
    small_delta: list[tuple[str, int, float]] = []
    small_nontrivial: list[tuple[str, int, float]] = []
    identical_fingerprints = 0
    rebuild_pairs = 0
    stripped_shared: list[float] = []
    for record in programs:
        base = measured.get(str(record["paths"].get("base", "")))
        if base is None:
            continue
        for variant, path in record["paths"].items():
            if variant == "base":
                continue
            other = measured.get(str(path))
            if other is None:
                continue
            lanes = lane_agreement(base, other)
            delta = multiset_delta_percent(base["multiset"], other["multiset"])
            groups[label[variant]].append((variant, lanes, delta))
            if variant == "rebuild":
                rebuild_pairs += 1
                if base["fingerprint"] == other["fingerprint"]:
                    identical_fingerprints += 1
            if variant == "strip":
                stripped_shared.append(
                    shared_fraction(other["multiset"], base["multiset"])
                )
            elif delta <= SMALL_DELTA_PERCENT:
                small_delta.append((variant, lanes, delta))
                if delta > 0.0:
                    small_nontrivial.append((variant, lanes, delta))

    # --- unrelated pairs ---------------------------------------------------
    unrelated_synthetic: list[tuple[str, int, float]] = []
    bases = [measured[str(r["paths"]["base"])] for r in programs
             if str(r["paths"].get("base", "")) in measured]
    for left, right in combinations(bases, 2):
        unrelated_synthetic.append(
            ("synthetic", lane_agreement(left, right),
             multiset_delta_percent(left["multiset"], right["multiset"]))
        )
    unrelated_system: list[tuple[str, int, float]] = []
    system_records = [measured[str(p)] for p in system if str(p) in measured]
    # The unrelated pairs that *do* agree are the interesting ones: a "false
    # positive" here is usually two builds of the same upstream project, which
    # is a true positive the corpus mislabelled.
    agreeing_unrelated: list[tuple[str, str, int, float]] = []
    # A binary whose canonical set is a handful of CRT stubs has almost no
    # identity to be wrong about, and two of them are not "unrelated" in any
    # useful sense. The substantial subset is reported beside the whole one.
    unrelated_substantial: list[tuple[str, int, float]] = []
    for left, right in combinations(system_records, 2):
        lanes = lane_agreement(left, right)
        delta = multiset_delta_percent(left["multiset"], right["multiset"])
        unrelated_system.append(("system", lanes, delta))
        if min(left["canonical"], right["canonical"]) >= SUBSTANTIAL_FUNCTIONS:
            unrelated_substantial.append(("system", lanes, delta))
        if lanes >= AGREE_THRESHOLD:
            agreeing_unrelated.append((
                f"{Path(left['path']).name}({left['canonical']})",
                f"{Path(right['path']).name}({right['canonical']})",
                lanes, delta,
            ))

    # --- ByteOnly low-diversity -------------------------------------------
    def degenerate(population: dict[str, Path]) -> list[dict]:
        return [measured[str(path)] for path in population.values() if str(path) in measured]

    def degenerate_pairs(records: list[dict]) -> list[tuple[str, int, float]]:
        return [
            (
                f"{Path(l['path']).name.removesuffix('.elf')}/"
                f"{Path(r['path']).name.removesuffix('.elf')}",
                lane_agreement(l, r),
                0.0,
            )
            for l, r in combinations(records, 2)
        ]

    low_records = degenerate(low)
    low_distinct_records = degenerate(low_distinct)
    low_pairs = degenerate_pairs(low_records)
    low_distinct_pairs = degenerate_pairs(low_distinct_records)

    # --- ByteOnly perturbation --------------------------------------------
    perturbation_pairs: list[tuple[str, int, float]] = []
    perturbation_detail: list[tuple[str, int, bool]] = []
    for name, path in low.items():
        base = measured.get(str(path))
        other = measured.get(str(perturbations[f"{name}~4B"]))
        if base is None or other is None:
            continue
        lanes = lane_agreement(base, other)
        perturbation_pairs.append((name, lanes, 0.0))
        perturbation_detail.append(
            (name, lanes, base["fingerprint"] != other["fingerprint"])
        )

    # --- report ------------------------------------------------------------
    print("\n" + "=" * 78)
    print("exeviz sketch calibration — Resolved Question 1 / §5.5")
    print("=" * 78)
    print(f"programs: {len(programs)}  functions/program: {args.functions}  "
          f"compilers: {', '.join(compilers)}")
    print(f"system binaries: {len(system_records)}  low-diversity inputs: {len(low_records)}")

    print_table("Same-program variants", [summarize(name, pairs)
                                          for name, pairs in groups.items() if pairs])
    print_table("Acceptance criterion 1 — same-program pairs with Δ ≤ 5%", [
        summarize("Δ ≤ 5% (all)", small_delta),
        # The subset the criterion is really about: a pair that changed
        # *nothing* agrees on eight lanes by construction, so a corpus of
        # rebuilds could pass criterion 1 while saying nothing about
        # stability under change. Reported separately, and the verdict below
        # requires both.
        summarize("0 < Δ ≤ 5% (a real change)", small_nontrivial),
    ])
    print_table("Acceptance criterion 2 — unrelated pairs", [
        summarize("unrelated: generated corpus", unrelated_synthetic),
        summarize("unrelated: system binaries", unrelated_system),
        summarize(f"  … both ≥{SUBSTANTIAL_FUNCTIONS} canonical functions",
                  unrelated_substantial),
        summarize("unrelated: all", unrelated_synthetic + unrelated_system),
    ])
    if agreeing_unrelated:
        print("\n  unrelated system pairs that agreed on ≥6/8 — inspect each:")
        for left, right, lanes, delta in sorted(agreeing_unrelated):
            print(f"    {left:<34} {right:<34} {lanes}/8  Δ={delta:.1f}%")

    print_table("Acceptance criterion 3 — ByteOnly inputs", [
        summarize("low-diversity, one shared container", low_pairs),
        summarize("low-diversity, containers differ", low_distinct_pairs),
        summarize("4-byte perturbation (criterion 1)", perturbation_pairs),
    ])
    print("\n  The two rows above are the finding. A degenerate payload's own")
    print("  trigram vocabulary is one point; the container supplies the rest,")
    print("  so a study with one shared wrapper measures the wrapper.")
    if low_records:
        print("\n  distinct trigram points per input (the set the lanes MinHash):")
        for record in low_records:
            print(f"    {Path(record['path']).name:<26} "
                  f"{record['trigram_points']:>8}  kind={record['kind']}")
    if perturbation_detail:
        print("\n  4 bytes rewritten — lanes kept, fingerprint moved:")
        for name, lanes, moved in perturbation_detail:
            print(f"    {name:<26} {lanes}/8  fingerprint_moved={moved}")
    if low_pairs:
        print("\n  unrelated low-diversity pairs, per pair (shared → distinct container):")
        distinct_by_name = {name: lanes for name, lanes, _ in low_distinct_pairs}
        for name, lanes, _ in low_pairs:
            print(f"    {name:<28} {lanes}/8 → {distinct_by_name.get(name, 0)}/8")

    print("\n## Rebuild and stripped detail\n")
    print(f"  rebuild pairs with an identical fingerprint: "
          f"{identical_fingerprints}/{rebuild_pairs}")
    if stripped_shared:
        stripped_shared.sort()
        print(f"  §11.7 shared canonical multiset (stripped ⊆ unstripped): "
              f"min {stripped_shared[0]:.1f}%  median "
              f"{stripped_shared[len(stripped_shared)//2]:.1f}%  "
              f"max {stripped_shared[-1]:.1f}%")

    criterion1 = summarize("", small_delta)
    criterion1b = summarize("", small_nontrivial)
    # **The verdict is decided on the host binaries alone.** Pairs of generated
    # programs are unrelated too, and they agree 0 of thousands — the right
    # answer and an easy one, drawn from nine templates with large canonical
    # sets. Averaging them in roughly halves the reported rate and makes the
    # margin against the 1% limit look larger than the population that matters
    # supports. Both are printed; only the host row is judged.
    criterion2 = summarize("", unrelated_system)
    criterion2_all = summarize("", unrelated_synthetic + unrelated_system)
    criterion2_substantial = summarize("", unrelated_substantial)
    print("\n## Verdict\n")
    ok1 = criterion1["pairs"] >= 100 and criterion1["percent"] >= 90.0
    ok1b = criterion1b["pairs"] >= 100 and criterion1b["percent"] >= 90.0
    ok2 = criterion2["percent"] <= 1.0
    print(f"  1. ≥100 pairs at Δ≤5% agreeing ≥6/8 in ≥90%: "
          f"{criterion1['pairs']} pairs, {criterion1['percent']:.1f}% — "
          f"{'PASS' if ok1 else 'FAIL'}")
    print(f"  1b. the same, excluding Δ=0 rebuilds: "
          f"{criterion1b['pairs']} pairs, {criterion1b['percent']:.1f}% — "
          f"{'PASS' if ok1b else 'FAIL'}")
    print(f"  2. unrelated **host** pairs agreeing ≥6/8 in ≤1%: "
          f"{criterion2['percent']:.2f}% of {criterion2['pairs']} — "
          f"{'PASS' if ok2 else 'FAIL'}")
    print(f"       for reference, diluted with the generated corpus: "
          f"{criterion2_all['percent']:.2f}% of {criterion2_all['pairs']} "
          f"(not the number to quote)")
    print(f"       host pairs with ≥{SUBSTANTIAL_FUNCTIONS} canonical functions "
          f"on both sides: {criterion2_substantial['percent']:.2f}% of "
          f"{criterion2_substantial['pairs']} — the robust statement")
    print(f"\ncorpus kept at {root}" if args.keep else f"\ncorpus in {root} (temporary)")
    return 0 if (ok1 and ok1b and ok2) else 1


if __name__ == "__main__":
    sys.exit(main())
