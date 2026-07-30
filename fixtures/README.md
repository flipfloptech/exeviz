# exeviz fixture corpus

Every file under `elf/`, `pe/` and `malformed/` is **generated**, never
hand-edited and never copied from a system. The generator is
[`generator/`](generator) (`exeviz-fixtures`), a workspace member with no
dependencies: no assembler, no linker, no mingw, no network, no host
toolchain. That is what makes the corpus reproducible on every CI triple and
license-clean (`docs/DESIGN.md` §11.1).

## Regenerating

```sh
cargo run -p exeviz-fixtures --bin exeviz-gen-fixtures
```

Writes the whole corpus into this directory. Pass a path to write elsewhere.
`cargo test -p exeviz-fixtures` fails if the committed files differ from a
fresh generation, or if a file exists here that the generator does not
produce — so a forgotten regeneration cannot reach review.

Nothing here is executable. The code sections hold plausible instruction
bytes, not working programs; exeviz never runs its input (§1.5). The
`codegen` fixtures are the exception to "plausible": their `.text` is real,
`objdump`-verified x86-64, assembled by [`generator/src/code.rs`](generator/src/code.rs)
— still never run, but genuinely decodable.

## Why the code-bearing fixtures exist

PR 6's review measured the whole committed corpus and found the code tier
could not move: **34 functions, 34 basic blocks, 0 CFG edges, 0 conditional
branches, maximum loop depth 0, maximum cyclomatic complexity 1**, with 9 of
the 16 §14.2 opcode lanes structurally zero — no conditional branch, no `jmp`,
no `syscall`, no `hlt` anywhere. Four §4.5 defects injected into the analyzer
on purpose passed the goldens **three times out of four**. The three `codegen`
fixtures are the fix: between them they carry conditional branches, a counted
loop, two nested loops, a four-entry jump table in the shape §4.4.2 matches,
`syscall`, `hlt` followed by 16 bytes of padding, `int3` on a live path, a
tail call, an indirect call, and at least one instruction in **all sixteen**
opcode lanes.

PR 8's review found the same kind of hole one layer up, in §5.2's token rules,
and the same three fixtures close it. Each of these shapes is the corpus's
**only** evidence for a rule that `NORMALIZATION_VERSION` 1 freezes, and each
was reached zero times before:

| shape | where | the rule it covers |
|---|---|---|
| a conditional branch **leaving** its function (`jne sum_loop`) | `tail_call` | §5.2 scopes the branch-*direction* rule to intra-function branches. Giving this branch a direction encodes where the linker put `sum_loop`, and `codegen`/`codegen-relinked` swap the two routines — so the §11.6 link-order property fails without the rule and passes with it. Real binaries are full of the shape (`bash`: 1,039); the corpus had none, which is exactly how the bug shipped to review. |
| a direct **call to an import's PLT stub** (`call puts@plt`) | `_start` | §5.2's `call>lib!symbol`, the one token that quotes input bytes. Every §11.6 property used to run over a stream that never emitted one. |
| a **text relocation over an instruction displacement** (`movabs rax, [abs64]` + `R_X86_64_64`) | `mixed_ops` | §5.2's "displacement values that overlap any relocation → `rel`". The `-Wl,-z,notext` shape, and load-bearing: `.rodata` is at `0x4005d0` here and `0x1400005d0` in `codegen-rebased`, which §5.2 buckets as `d17_32` and `d33_64`, so without the rule the two tokens differ and rebase invariance fails. The width is the point — at 32 bits the rebased address truncates into the *same* bucket and the property passes whether the rule fires or not, which is how it was first written. |

`exeviz-core/tests/corpus_coverage.rs` asserts all three are still reachable,
from the analysis output and from an independent decode — never from the
tokenizer, so the guard cannot agree with a wrong tokenizer.

## Well-formed

| File | Shape |
|---|---|
| `elf/elf64-x86_64-dyn.elf` | ELF64 LSB executable: interpreter, 10 program headers (incl. `PT_TLS`, `PT_GNU_RELRO`, `PT_GNU_STACK`), versioned imports from two libraries, exports, `.rela.dyn` + `.rela.plt`, `.symtab` and `.dynsym` |
| `elf/elf64-x86_64-so.elf` | ELF64 shared object: `DT_SONAME`, three exports, and a `SHT_RELR` section (the packed relative relocations modern glibc systems ship) |
| `elf/elf64-x86_64-static-stripped.elf` | ELF64 static executable with no dynamic tables and no symbol tables — the `NoSymbols` path |
| `elf/elf64-x86_64-codegen.elf` | ELF64 dynamic executable whose `.text` is eight real x86-64 routines: branches, loops, a 4-entry jump table, `syscall`, `hlt` + padding, `int3`, a tail call, an indirect call, a call through a PLT stub to an import, a conditional branch out of its function, a relocated 64-bit absolute displacement, all 16 opcode lanes |
| `elf/elf64-x86_64-codegen-relinked.elf` | the same eight routines in a different order — §11.1's "relinked (shuffled object order)" variant, and what §11.6's link-order invariance property needs |
| `elf/elf64-x86_64-codegen-rebased.elf` | the same image at image base `0x140000000` — §11.1's "rebased" variant; every instruction byte is identical, only addresses move |
| `elf/elf32-i386-dyn.elf` | ELF32 LSB executable using `SHT_REL` (no addends), the 32-bit symbol and relocation layouts |
| `elf/elf64-aarch64-dyn.elf` | ELF64 AArch64 — Tier 2 is unsupported for this ISA (§9.2), container parsing is not |
| `elf/elf64be-ppc64-exec.elf` | ELF64 **MSB** PowerPC64: the big-endian reader path |
| `pe/pe64-x86_64.exe` | PE32+ console executable: imports by name and by ordinal from two DLLs **plus a delay-load directory**, three exports (one a forwarder), `.reloc` with `DIR64` fixups and a non-zero-offset `ABSOLUTE` entry, a debug section |
| `pe/pe32-i386.dll` | PE32 DLL: the 32-bit optional header, 4-byte IAT slots, `HIGHLOW` fixups, and `AddressOfEntryPoint = 0` (a DLL with no `DllMain`) |
| `pe/pe64-x86_64-packed.exe` | §11.1's self-built UPX-style packed sample: `UPX0` (RWX, no file bytes, virtual size larger than the file), `UPX1` (RWX, 12 KiB of high-entropy payload behind a decodable stub), `UPX2` (a two-symbol import table). Trips all four §4.9 signals; nothing else in the corpus, and none of 400 system binaries swept, trips two |

## Malformed (the §4.1 degrade paths)

| File | The lie it tells | Expected behavior |
|---|---|---|
| `malformed/empty.bin` | — | `ContainerError::Empty`, exit 3 |
| `malformed/not-a-container.bin` | 4 KiB of deterministic pseudo-random bytes | `ContainerError::Unrecognized`, exit 3 (`--raw-salvage` is the opt-in, §4.10) |
| `malformed/elf64-header-truncated.elf` | 24 bytes of a valid ELF | `ContainerError::HeaderMalformed`, exit 3 |
| `malformed/elf64-truncated-shdr.elf` | file ends inside the section header table | `MalformedSectionTable` + `TruncatedFile`; segments survive |
| `malformed/elf64-section-past-eof.elf` | a section starting past EOF, one crossing it, a segment claiming 4× the file | `SectionClamped` per entry + `TruncatedFile` |
| `malformed/elf64-overlapping-sections.elf` | two sections claiming the same bytes | `OverlappingSections`; both claims kept (§4.1) |
| `malformed/elf64-huge-sizes.elf` | `sh_size`/`p_memsz` at `u64::MAX` | clamped to 1 GiB, `MalformedSectionTable` |
| `malformed/elf64-zero-vsize.elf` | zero-length sections and a zero-length load | legal, no warning, nothing downstream breaks |
| `malformed/elf64-truncated-imports.elf` | `.dynsym` linked to a nonexistent string table, `.dynstr` truncated | `MalformedImports`, empty imports/exports, everything else intact |
| `malformed/elf64-bad-shstrndx.elf` | `e_shstrndx` points at no section | `MalformedSectionTable`; the 28 section headers survive with empty names |
| `malformed/elf32-absurd-shnum.elf` | 4,200 section headers | truncated to 4,096 in table order, `SectionCountCapReached` |
| `malformed/pe64-section-past-eof.exe` | `PointerToRawData` past EOF, `SizeOfRawData` crossing it | `SectionClamped` + `TruncatedFile`; imports degrade with the section holding them |
| `malformed/pe64-huge-sizes.exe` | `VirtualSize` `0xffffffff`, an RVA whose end overflows `u32` | clamped to 1 GiB, no overflow |
| `malformed/pe64-overlapping-sections.exe` | two sections sharing file bytes | `OverlappingSections` |
| `malformed/pe64-bad-datadirs.exe` | import, delay-load, export and reloc directories pointing outside every section | empty tables, one warning naming each directory; sections intact |
| `malformed/pe64-truncated.exe` | file ends inside the section table | `MalformedSectionTable` + `TruncatedFile`; format, image base and entry still identified |

## Not committed: stress inputs

`generator/src/stress.rs` builds a fourth kind of input in memory and throws it
away: multi-megabyte import, export and relocation tables that saturate the
§4.1 parse budgets, and the quadratic-import shape that motivated them. They
live in code rather than in git because they are megabytes of table with
nothing to look at, and `exeviz-core`'s `container_limits` tests generate them
on demand.

Fuzzing (PR 14) adds to this set: a crash becomes a fixture here, and the
generator grows a function that reproduces it.
