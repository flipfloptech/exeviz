//! The §14.2 opcode-class table: `iced-x86` mnemonic → [`OpClass`].
//!
//! §14.2 makes two demands of this file and they pull in opposite directions:
//! the mapping is a **fixed committed table**, so that a reader can see every
//! decision and a change to one is visible in a diff (and costs an
//! `ANALYSIS_VERSION` bump, §2.5); and it has to cover **1,894 mnemonics**,
//! which nobody types by hand without making mistakes nobody can find.
//!
//! The resolution is §4.3's, the one the `LOG2Q` table already uses: a
//! **rule** ([`reference_class`]) states the classification in prose-shaped
//! code, a **generator** ([`generate`]) turns it into a committed `match`
//! ([`super::opclass_table::class_of`]), and a **test** re-derives every one
//! of the 1,894 entries from the rule and compares. So the table is what
//! ships, the rule is what explains it, and neither can drift from the other
//! without CI saying so. Adding a mnemonic to `iced-x86` fails that test
//! rather than silently landing in `Other`.
//!
//! # What the rule is
//!
//! Three layers, first match wins:
//!
//! 1. **Named families.** Every general-purpose instruction, every x87
//!    mnemonic, and every case the pattern layer gets wrong is listed by name
//!    under its class. This is the bulk of the interesting decisions.
//! 2. **Prefix families.** AES/SHA/SM3/SM4/PCLMUL/GF2P8 are `Crypto`; the
//!    AVX-512 mask-register instructions take the class of the operation they
//!    perform on the mask (`kmovb` is a `Mov`, `kandw` is `Logic`); 3DNow!'s
//!    `pf*` are floating point.
//! 3. **Suffix and lane tags.** After an optional VEX/EVEX `v`, a name that
//!    starts with `p` is packed *integer* (`paddb`, `vpdpwssd`, `pabsd` —
//!    note the last one ends in `sd` and is emphatically not floating point,
//!    which is why this test comes first). Otherwise a name ending in `ps`,
//!    `pd`, `ss`, `sd`, `sh` or `ph`, or a `cvt` naming one of them, or a
//!    lane tag like `f32x4`/`f128`, is `SimdFp`; a lane tag like
//!    `i32x4`/`i128`/`dq`/`qq` is `SimdInt`.
//!
//! # Decisions worth naming
//!
//! * **Vector instructions are `SimdInt`/`SimdFp` even when they only move
//!   data.** `movaps` is `SimdFp`, not `Mov`. The two SIMD classes then mean
//!   "this code uses the vector unit", which is what a portrait wants to say
//!   (§7.2.4's ring-4 arc color is the dominant class); if vector loads and
//!   stores were `Mov`, a hand-vectorized loop would read as data shuffling.
//! * **`movsd` and `cmpsd` are `SimdFp`.** `iced-x86` spells the string
//!   instruction and the SSE2 scalar-double instruction with one mnemonic
//!   each, so the table has to pick. It picks the SSE reading, because that
//!   is what the material contains: `libm.so.6` disassembles to 3,661 SSE
//!   `movsd` against 25 `movs` string instructions of *all* widths, and
//!   x86-64 compilers emit `rep movsq`/`rep movsb` rather than `rep movsd`.
//!   Their unambiguous siblings (`movsb`, `movsw`, `movsq`, `cmpsb`, `cmpsw`,
//!   `cmpsq`) stay in `Mov`/`Arith`.
//! * **x87 is `SimdFp`.** It is not SIMD, but the schema has exactly one
//!   floating-point class, and a 32-bit binary's `fmul`-heavy inner loop is
//!   more honestly floating point than `Other`.
//! * **`ud2`, `int3`, `endbr64` and `pause` are `Nop`.** §14.2's `Nop` is
//!   "nop, multi-byte nop, int3 pads" — the bytes that occupy space without
//!   computing. `endbr64` is a landing pad, `pause` is architecturally `rep
//!   nop`, and `ud2` is the trap a compiler writes where control never
//!   reaches, next to the `int3` padding §14.2 already names.
//! * **`syscall` is `System`, not `Call`; `sysret` is `Ret`.** §14.2 spells
//!   row 13 as "System (privileged, syscall, cpuid, in/out)" and row 8 as a
//!   bare "Call", so the design decides this one and the table follows it.
//!   `sysenter`, `vmcall`, `vmmcall`, `tdcall` and `seamcall` go with it:
//!   they are the same instruction with a different privilege target, and
//!   `iced-x86` reporting them as `FlowControl::Call` is a statement about
//!   the return address, not about who the callee is. The alternative was
//!   measurably wrong as well as textually wrong — `libc.so.6` has 448
//!   `syscall` instructions against 228 other System-class ones, so reading
//!   them as calls under-reported the class by 3× in exactly the binaries
//!   where it carries information. Returns stay in `Ret`: §14.2 leaves that
//!   row bare, and `iret`/`sysret` are what `Ret` means.
//! * **SIMD logicals are `SimdInt`, not `Logic`.** `pxor xmm0, xmm0` is a
//!   vector-unit instruction; `xorps` is `SimdFp` for the same reason.
//! * **`Other` is a real answer**, not a failure: MPX bounds instructions,
//!   the `db`/`dq` pseudo-mnemonics `iced-x86` uses for undecodable bytes,
//!   Knights-Corner-only encodings and transactional-memory control all land
//!   there deliberately.

use iced_x86::Mnemonic;

use crate::features::OpClass;

/// Classify one decoded mnemonic (§14.2).
///
/// A table lookup — the generated `match` of [`super::opclass_table`] — so
/// this is a jump table at run time and never touches a string.
///
/// The table answers `None` for a mnemonic it does not list, which today is
/// no mnemonic at all: `iced_x86::Mnemonic` is `#[non_exhaustive]`, so the
/// generated `match` needs a `_` arm, and making that arm *visible* is what
/// lets `the_committed_table_lists_every_mnemonic` assert exhaustiveness
/// rather than assume it. A mnemonic a future `iced-x86` adds classifies as
/// `Other` here and fails that test.
pub(crate) fn class_of(mnemonic: Mnemonic) -> OpClass {
    super::opclass_table::class_of(mnemonic).unwrap_or(OpClass::Other)
}

/// The mnemonic's name, lower-cased, as the rule reads it.
///
/// `iced-x86` renders the name through `Debug` from its own generated table,
/// which is the only spelling of a mnemonic the crate exposes without pulling
/// in a formatter. Generator- and test-only: nothing on the analysis path
/// formats a mnemonic.
#[cfg(test)]
pub(crate) fn mnemonic_name(mnemonic: Mnemonic) -> String {
    format!("{mnemonic:?}").to_ascii_lowercase()
}

/// The rule the committed table is generated from, over a lower-cased
/// mnemonic name.
///
/// Test- and generator-only; see the module docs for what it says.
#[cfg(test)]
pub(crate) fn reference_class(name: &str) -> OpClass {
    if let Some(class) = named_class(name) {
        return class;
    }
    // CMPccXADD (`cmpbexadd`, `cmpnlexadd`, …): sixteen names, one family.
    if name.starts_with("cmp") && name.ends_with("xadd") {
        return OpClass::Arith;
    }
    if let Some(class) = crypto_class(name) {
        return class;
    }
    if let Some(class) = mask_class(name) {
        return class;
    }
    // 3DNow!: `pfadd`, `pfcmpge`, `pi2fd`, `pf2iw`. Packed *float* despite
    // the `p`, so this precedes the packed-integer test below.
    if name.starts_with("pf") || name.starts_with("pi2f") || name.starts_with("pf2i") {
        return OpClass::SimdFp;
    }
    // Packed integer, before any suffix test: `pabsd`, `vpdpwssd` and
    // `vpdpbusd` all end in `sd` and none of them is floating point.
    let body = name.strip_prefix('v').unwrap_or(name);
    if body.starts_with('p') {
        return OpClass::SimdInt;
    }
    if ends_with_any(name, FP_SUFFIXES)
        || (name.contains("cvt") && FP_SUFFIXES.iter().any(|suffix| name.contains(suffix)))
        || contains_any(name, FP_LANE_TAGS)
    {
        return OpClass::SimdFp;
    }
    if contains_any(name, INT_LANE_TAGS) {
        return OpClass::SimdInt;
    }
    OpClass::Other
}

/// Layer 1 of the rule: the mnemonics listed by name.
#[cfg(test)]
fn named_class(name: &str) -> Option<OpClass> {
    for (class, names) in NAMED {
        if names.contains(&name) {
            return Some(*class);
        }
    }
    None
}

/// Layer 2a: the crypto extensions (§14.2 class 12).
#[cfg(test)]
fn crypto_class(name: &str) -> Option<OpClass> {
    let crypto = CRYPTO_PREFIXES
        .iter()
        .any(|prefix| name.starts_with(prefix))
        || name.contains("pclmul");
    crypto.then_some(OpClass::Crypto)
}

/// Layer 2b: AVX-512 mask-register instructions take the class of what they
/// do to the mask — `kmovd` moves, `kshiftlw` shifts, `kandnq` is logic.
#[cfg(test)]
fn mask_class(name: &str) -> Option<OpClass> {
    if !name.starts_with('k') {
        return None;
    }
    for (class, prefixes) in MASK_PREFIXES {
        if prefixes.iter().any(|prefix| name.starts_with(prefix)) {
            return Some(*class);
        }
    }
    None
}

#[cfg(test)]
fn ends_with_any(name: &str, suffixes: &[&str]) -> bool {
    suffixes.iter().any(|suffix| name.ends_with(suffix))
}

#[cfg(test)]
fn contains_any(name: &str, tags: &[&str]) -> bool {
    tags.iter().any(|tag| name.contains(tag))
}

/// Scalar/packed floating-point suffixes: single, double, half, packed or
/// scalar.
#[cfg(test)]
const FP_SUFFIXES: &[&str] = &["ps", "pd", "ss", "sd", "sh", "ph"];

/// EVEX lane tags that name a floating-point element width
/// (`vbroadcastf32x4`, `vinsertf128`, `vshuff64x2`, `vcvtneps2bf16`).
#[cfg(test)]
const FP_LANE_TAGS: &[&str] = &["f128", "f32x", "f64x", "f16"];

/// EVEX lane tags and element-width spellings that name an integer width
/// (`vinserti128`, `vshufi32x4`, `movdqa`, `vmovdqu64`, `punpcklqdq`).
#[cfg(test)]
const INT_LANE_TAGS: &[&str] = &["i128", "i32x", "i64x", "dq", "qq"];

/// Prefixes that name a cryptographic extension.
#[cfg(test)]
const CRYPTO_PREFIXES: &[&str] = &[
    "aes", "vaes", "sha", "vsha", "xsha", "sm3", "vsm3", "sm4", "vsm4", "xcrypt", "gf2p8", "vgf2p8",
];

/// AVX-512 mask-register families, in the order the rule tries them —
/// `kandn`/`kandnr` must not be shadowed by a bare `kand` test, so the
/// longest spellings come first inside each list and `Logic` is tried last.
#[cfg(test)]
const MASK_PREFIXES: &[(OpClass, &[&str])] = &[
    (OpClass::Mov, &["kmov"]),
    (OpClass::Shift, &["kshiftl", "kshiftr"]),
    (OpClass::Arith, &["kadd"]),
    (OpClass::SimdInt, &["kunpck"]),
    (
        OpClass::Logic,
        &[
            "kandn", "kand", "kor", "kxnor", "kxor", "knot", "kortest", "ktest",
        ],
    ),
];

/// Layer 1: every mnemonic the rule names outright, grouped by class.
///
/// The lists are the interesting part of the table — the general-purpose ISA,
/// x87, and every place the pattern layer would be wrong. `Other` appears
/// here too, for names the pattern layer would otherwise capture.
#[cfg(test)]
#[rustfmt::skip]
const NAMED: &[(OpClass, &[&str])] = &[
    (OpClass::Arith, &[
        "add", "adc", "adcx", "adox", "sub", "sbb", "inc", "dec", "cmp", "neg", "xadd",
        "cmpxchg", "cmpxchg8b", "cmpxchg16b",
        "aaa", "aad", "aam", "aas", "daa", "das",
        "cbw", "cwd", "cwde", "cdq", "cdqe", "cqo",
        "scasb", "scasw", "scasd", "scasq", "cmpsb", "cmpsw", "cmpsq",
        "aadd", "aand", "aor", "axor",
    ]),
    (OpClass::Logic, &[
        "and", "or", "xor", "not", "test", "andn",
        "bt", "bts", "btr", "btc", "bsf", "bsr", "bextr", "bzhi",
        "blsi", "blsr", "blsmsk", "blsfill", "blsic", "blcfill", "blci", "blcic", "blcmsk",
        "blcs", "t1mskc", "tzmsk", "tzcnt", "tzcnti", "lzcnt", "popcnt", "crc32",
    ]),
    (OpClass::Shift, &[
        "shl", "shr", "sar", "sal", "rol", "ror", "rcl", "rcr", "shld", "shrd",
        "shlx", "shrx", "sarx", "rorx",
    ]),
    (OpClass::MulDiv, &["mul", "imul", "div", "idiv", "mulx"]),
    (OpClass::Mov, &[
        "mov", "movzx", "movsx", "movsxd", "movbe", "lea", "xchg", "bswap", "xlatb",
        "salc", "umov",
        "movsb", "movsw", "movsq", "lodsb", "lodsw", "lodsd", "lodsq",
        "stosb", "stosw", "stosd", "stosq",
        "cmova", "cmovae", "cmovb", "cmovbe", "cmove", "cmovg", "cmovge", "cmovl", "cmovle",
        "cmovne", "cmovno", "cmovnp", "cmovns", "cmovo", "cmovp", "cmovs",
        "seta", "setae", "setb", "setbe", "sete", "setg", "setge", "setl", "setle", "setne",
        "setno", "setnp", "setns", "seto", "setp", "sets",
        "lahf", "sahf", "lds", "les", "lfs", "lgs", "lss",
        "movnti", "movdiri", "movdir64b",
    ]),
    (OpClass::Stack, &[
        "push", "pop", "pusha", "pushad", "popa", "popad",
        "pushf", "pushfd", "pushfq", "popf", "popfd", "popfq", "enter", "leave",
    ]),
    (OpClass::CondBranch, &[
        "ja", "jae", "jb", "jbe", "je", "jne", "jg", "jge", "jl", "jle",
        "jo", "jno", "jp", "jnp", "js", "jns",
        "jcxz", "jecxz", "jrcxz", "jknzd", "jkzd",
        "loop", "loope", "loopne",
    ]),
    (OpClass::Jump, &["jmp", "jmpe"]),
    // Just `call`, which iced spells the same for the direct and indirect
    // forms. The privileged mode-entry instructions are `System` — §14.2 puts
    // `syscall` there by name; see the module docs.
    (OpClass::Call, &["call"]),
    (OpClass::Ret, &[
        "ret", "retf", "iret", "iretd", "iretq", "sysret", "sysretq",
        "sysexit", "sysexitq", "uiret", "erets", "eretu", "seamret",
    ]),
    (OpClass::SimdInt, &[
        "movd", "movq", "movntq", "movdq2q", "movq2dq", "maskmovq", "maskmovdqu",
        "vmovd", "vmovq",
        "mpsadbw", "vmpsadbw", "vdbpsadbw", "valignd", "valignq", "extrq", "insertq",
        "tdpbssd", "tdpbsud", "tdpbusd", "tdpbuud",
        "vloadunpackhd", "vloadunpackhq", "vloadunpackld", "vloadunpacklq",
        "kconcath", "kconcatl", "kextract", "kmerge2l1h", "kmerge2l1l",
    ]),
    (OpClass::SimdFp, &[
        "movddup", "movshdup", "movsldup", "vmovddup", "vmovshdup", "vmovsldup",
        "extractps", "insertps", "vextractps", "vinsertps", "vmovw",
        // `vperm*` is packed *integer* by the `p` rule, but the members
        // whose element type is float are not.
        "vpermps", "vpermpd", "vpermilps", "vpermilpd", "vpermil2ps", "vpermil2pd",
        "vpermi2ps", "vpermi2pd", "vpermt2ps", "vpermt2pd", "vperm2f128", "vpermf32x4",
        "vpackstorehps", "vpackstorehpd", "vpackstorelps", "vpackstorelpd",
        // x87, all of it (see the module docs for why it is `SimdFp`).
        "f2xm1", "fabs", "fadd", "faddp", "fbld", "fbstp", "fchs", "fclex",
        "fcmovb", "fcmovbe", "fcmove", "fcmovnb", "fcmovnbe", "fcmovne", "fcmovnu", "fcmovu",
        "fcom", "fcomi", "fcomip", "fcomp", "fcompp", "fcos", "fdecstp", "fdisi",
        "fdiv", "fdivp", "fdivr", "fdivrp", "feni", "ffree", "ffreep",
        "fiadd", "ficom", "ficomp", "fidiv", "fidivr", "fild", "fimul", "fincstp", "finit",
        "fist", "fistp", "fisttp", "fisub", "fisubr",
        "fld", "fld1", "fldcw", "fldenv", "fldl2e", "fldl2t", "fldlg2", "fldln2", "fldpi",
        "fldz", "fmul", "fmulp",
        "fnclex", "fndisi", "fneni", "fninit", "fnsave", "fnsetpm", "fnstcw", "fnstenv",
        "fnstsw", "fnstdw", "fnstsg",
        "fpatan", "fprem", "fprem1", "fptan", "frndint", "frstor", "frstpm",
        "fsave", "fscale", "fsetpm", "fsin", "fsincos", "fsqrt",
        "fst", "fstcw", "fstenv", "fstp", "fstsw", "fstdw", "fstsg", "fstpnce",
        "fsub", "fsubp", "fsubr", "fsubrp",
        "ftst", "ftstp", "fucom", "fucomi", "fucomip", "fucomp", "fucompp",
        "fxam", "fxch", "fxtract", "fyl2x", "fyl2xp1",
        "frint2", "frichop", "frinear",
    ]),
    (OpClass::Crypto, &[
        "loadiwkey", "encodekey128", "encodekey256", "montmul",
        "xstore", "xstore_alt", "ccs_encrypt", "ccs_hash",
    ]),
    (OpClass::System, &[
        // Mode entry. §14.2 names `syscall` in this row, not in `Call`, and
        // its siblings are the same instruction with a different privilege
        // target; see the module docs.
        "syscall", "sysenter", "vmcall", "vmmcall", "tdcall", "seamcall",
        "cpuid", "rdtsc", "rdtscp", "rdpmc", "rdmsr", "wrmsr", "rdmsrlist", "wrmsrlist",
        "wrmsrns", "rdpid", "rdpru", "rdpkru", "wrpkru", "rdrand", "rdseed", "xgetbv", "xsetbv",
        "in", "out", "insb", "insw", "insd", "outsb", "outsw", "outsd",
        "hlt", "cli", "sti", "clac", "stac", "cld", "std", "cmc", "clc", "stc",
        "lgdt", "sgdt", "lidt", "sidt", "lldt", "sldt", "ltr", "str", "lmsw", "smsw", "clts",
        "lar", "lsl", "verr", "verw",
        "invd", "wbinvd", "wbnoinvd", "invlpg", "invlpga", "invlpgb", "invpcid",
        "invept", "invvpid",
        "swapgs", "monitor", "mwait", "monitorx", "mwaitx", "tpause", "umonitor", "umwait",
        "xsave", "xsave64", "xsaves", "xsaves64", "xsavec", "xsavec64", "xsaveopt",
        "xsaveopt64", "xrstor", "xrstor64", "xrstors", "xrstors64",
        "fxsave", "fxsave64", "fxrstor", "fxrstor64",
        "ldmxcsr", "stmxcsr", "vldmxcsr", "vstmxcsr",
        "rdfsbase", "rdgsbase", "wrfsbase", "wrgsbase", "lkgs",
        "clflush", "clflushopt", "clwb", "clzero", "cldemote",
        "clrssbsy", "setssbsy", "incsspd", "incsspq", "rdsspd", "rdsspq", "rstorssp",
        "saveprevssp", "wrssd", "wrssq", "wrussd", "wrussq",
        "lfence", "sfence", "mfence", "serialize",
        "int", "int1", "into", "getsec", "getsecq", "skinit", "stgi", "clgi",
        "vmload", "vmsave", "vmrun", "vmxon", "vmxoff", "vmlaunch", "vmresume",
        "vmread", "vmwrite", "vmfunc", "vmptrld", "vmptrst", "vmclear", "vmgexit",
        "encls", "enclu", "enclv", "rsm", "arpl", "bound",
        "clui", "stui", "testui", "senduipi",
        "tlbsync", "pconfig", "ptwrite", "hreset", "mcommit",
        "rmpadjust", "rmpupdate", "rmpquery", "seamops",
        "enqcmd", "enqcmds", "xsusldtrk", "xresldtrk",
        "cl1invmb", "clevict0", "clevict1", "delay", "spflt",
        "loadall", "storeall", "rdshr", "wrshr", "smint", "dmint", "rdm",
        "svdc", "rsdc", "svldt", "rsldt", "svts", "rsts",
        "bb0_reset", "bb1_reset", "cpu_read", "cpu_write", "altinst",
        "rdudbg", "wrudbg", "undoc",
        "llwpcb", "slwpcb", "lwpins", "lwpval",
        // Cache and platform control that begins with `p`, which the
        // packed-integer rule would otherwise swallow.
        "prefetch", "prefetchnta", "prefetcht0", "prefetcht1", "prefetcht2",
        "prefetchw", "prefetchwt1", "prefetchit0", "prefetchit1",
        "pcommit", "psmash", "pvalidate", "pbndkb",
    ]),
    (OpClass::Nop, &[
        "nop", "int3", "fnop", "endbr32", "endbr64", "reservednop", "pause",
        "wait", "ud0", "ud1", "ud2",
    ]),
    (OpClass::Other, &[
        "emms", "femms", "vzeroall", "vzeroupper",
        "xabort", "xbegin", "xend", "xtest",
        "db", "dw", "dd", "dq", "zero_bytes", "invalid", "ibts", "xbts",
        "bndcl", "bndcn", "bndcu", "bndldx", "bndmk", "bndmov", "bndstx",
        "tileloadd", "tileloaddt1", "tilestored", "tilezero", "tilerelease",
        "ldtilecfg", "sttilecfg",
    ]),
];

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fmt::Write as _;

    use super::*;

    /// Regenerating the committed table:
    ///
    /// ```text
    /// cargo test -p exeviz-core cfg::opclass -- --ignored regenerate
    /// ```
    const REGENERATE: &str =
        "regenerate with: cargo test -p exeviz-core cfg::opclass -- --ignored regenerate";

    /// The committed table **is** the rule, for all 1,894 mnemonics.
    ///
    /// This is §11.8's "table regeneration" test, in the shape §4.3's
    /// `LOG2Q` already uses. It catches a table whose class disagrees with the
    /// rule; `the_committed_table_lists_every_mnemonic` is the other half,
    /// and the two are needed together — this one alone passes when an arm is
    /// deleted whose class was `Other`, because the `_` arm answers the same
    /// thing.
    #[test]
    fn the_committed_table_is_the_rule() {
        let mut mismatches = Vec::new();
        for mnemonic in Mnemonic::values() {
            let name = mnemonic_name(mnemonic);
            let expected = reference_class(&name);
            let found = class_of(mnemonic);
            if found != expected {
                mismatches.push(format!(
                    "{name}: table says {}, the rule says {}",
                    found.name(),
                    expected.name()
                ));
            }
        }
        assert!(
            mismatches.is_empty(),
            "{} mnemonic(s) disagree with the rule; {REGENERATE}\n{}",
            mismatches.len(),
            mismatches.join("\n")
        );
    }

    /// The table has an arm for **every** mnemonic, so the generated `_` arm
    /// is dead code today.
    ///
    /// This is the guard against an `iced-x86` upgrade, and it has to be
    /// stated on the *table* rather than inferred from the rule. Deleting
    /// `Mnemonic::Aesenc` from the table is caught by
    /// `the_committed_table_is_the_rule` (the `_` arm says `Other`, the rule
    /// says `Crypto`); deleting `Mnemonic::Bndmov` is not, because both say
    /// `Other`. That is why `opclass_table::class_of` returns an `Option`:
    /// the `_` arm is visible from here, and a mnemonic that reaches it fails
    /// this test instead of quietly becoming `Other`.
    #[test]
    fn the_committed_table_lists_every_mnemonic() {
        let missing: Vec<String> = Mnemonic::values()
            .filter(|mnemonic| super::super::opclass_table::class_of(*mnemonic).is_none())
            .map(mnemonic_name)
            .collect();
        assert!(
            missing.is_empty(),
            "{} mnemonic(s) reach the table's `_` arm; {REGENERATE}\n{}",
            missing.len(),
            missing.join(" ")
        );
        assert_eq!(
            super::super::opclass_table::LISTED,
            Mnemonic::values().count(),
            "the table's own arm count disagrees with iced-x86; {REGENERATE}"
        );
    }

    /// Nothing in the rule's own lists is dead or duplicated: every name it
    /// spells is a real `iced-x86` mnemonic, and no name appears twice.
    ///
    /// Without this, a typo (`"popcount"`) or a name `iced-x86` dropped would
    /// sit in the list forever, silently classifying nothing.
    #[test]
    fn every_named_mnemonic_exists_exactly_once() {
        let real: BTreeMap<String, ()> = Mnemonic::values()
            .map(|mnemonic| (mnemonic_name(mnemonic), ()))
            .collect();
        let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
        for (_, names) in NAMED {
            for name in *names {
                *seen.entry(name).or_insert(0) += 1;
                assert!(
                    real.contains_key(*name),
                    "the rule names `{name}`, which is not an iced-x86 mnemonic"
                );
            }
        }
        let repeated: Vec<&&str> = seen
            .iter()
            .filter(|(_, count)| **count > 1)
            .map(|(name, _)| name)
            .collect();
        assert!(repeated.is_empty(), "named twice: {repeated:?}");
    }

    /// The classification of instructions a reader can check by eye. These
    /// are the load-bearing decisions of the module docs, pinned so that a
    /// regeneration cannot quietly move one.
    #[test]
    fn representative_mnemonics_land_where_the_docs_say() {
        for (mnemonic, expected) in [
            (Mnemonic::Add, OpClass::Arith),
            (Mnemonic::Cmp, OpClass::Arith),
            (Mnemonic::Xor, OpClass::Logic),
            (Mnemonic::Test, OpClass::Logic),
            (Mnemonic::Shl, OpClass::Shift),
            (Mnemonic::Imul, OpClass::MulDiv),
            (Mnemonic::Mov, OpClass::Mov),
            (Mnemonic::Lea, OpClass::Mov),
            (Mnemonic::Movzx, OpClass::Mov),
            (Mnemonic::Cmove, OpClass::Mov),
            (Mnemonic::Push, OpClass::Stack),
            (Mnemonic::Pop, OpClass::Stack),
            (Mnemonic::Je, OpClass::CondBranch),
            (Mnemonic::Loop, OpClass::CondBranch),
            (Mnemonic::Jmp, OpClass::Jump),
            (Mnemonic::Call, OpClass::Call),
            (Mnemonic::Ret, OpClass::Ret),
            (Mnemonic::Retf, OpClass::Ret),
            // Packed integer, including the three that end in `sd`/`ss`.
            (Mnemonic::Paddb, OpClass::SimdInt),
            (Mnemonic::Pxor, OpClass::SimdInt),
            (Mnemonic::Pabsd, OpClass::SimdInt),
            (Mnemonic::Vpdpwssd, OpClass::SimdInt),
            (Mnemonic::Movdqa, OpClass::SimdInt),
            (Mnemonic::Vmovdqu64, OpClass::SimdInt),
            (Mnemonic::Vinserti128, OpClass::SimdInt),
            // Floating point, including the shared string/SSE spellings.
            (Mnemonic::Addsd, OpClass::SimdFp),
            (Mnemonic::Movaps, OpClass::SimdFp),
            (Mnemonic::Xorps, OpClass::SimdFp),
            (Mnemonic::Movsd, OpClass::SimdFp),
            (Mnemonic::Cmpsd, OpClass::SimdFp),
            (Mnemonic::Cvtsi2sd, OpClass::SimdFp),
            (Mnemonic::Cvttps2dq, OpClass::SimdFp),
            (Mnemonic::Vinsertf128, OpClass::SimdFp),
            (Mnemonic::Vfmadd132ps, OpClass::SimdFp),
            (Mnemonic::Fmul, OpClass::SimdFp),
            (Mnemonic::Fld, OpClass::SimdFp),
            // The unambiguous string instructions keep their scalar classes.
            (Mnemonic::Movsq, OpClass::Mov),
            (Mnemonic::Cmpsb, OpClass::Arith),
            (Mnemonic::Aesenc, OpClass::Crypto),
            (Mnemonic::Sha256rnds2, OpClass::Crypto),
            (Mnemonic::Pclmulqdq, OpClass::Crypto),
            (Mnemonic::Vaesdec, OpClass::Crypto),
            // §14.2 names `syscall` in the System row, not in Call; the
            // returns stay in Ret, which §14.2 leaves bare.
            (Mnemonic::Call, OpClass::Call),
            (Mnemonic::Syscall, OpClass::System),
            (Mnemonic::Sysenter, OpClass::System),
            (Mnemonic::Vmcall, OpClass::System),
            (Mnemonic::Sysret, OpClass::Ret),
            (Mnemonic::Iretq, OpClass::Ret),
            (Mnemonic::Int, OpClass::System),
            (Mnemonic::Cpuid, OpClass::System),
            (Mnemonic::Rdtsc, OpClass::System),
            (Mnemonic::Wrssd, OpClass::System),
            (Mnemonic::Rdsspq, OpClass::System),
            (Mnemonic::Nop, OpClass::Nop),
            (Mnemonic::Int3, OpClass::Nop),
            (Mnemonic::Endbr64, OpClass::Nop),
            (Mnemonic::Pause, OpClass::Nop),
            (Mnemonic::Ud2, OpClass::Nop),
            (Mnemonic::Kmovw, OpClass::Mov),
            (Mnemonic::Kandnq, OpClass::Logic),
            (Mnemonic::Kshiftlb, OpClass::Shift),
            (Mnemonic::INVALID, OpClass::Other),
            (Mnemonic::Bndmov, OpClass::Other),
            (Mnemonic::Xbegin, OpClass::Other),
        ] {
            assert_eq!(class_of(mnemonic), expected, "{}", mnemonic_name(mnemonic));
        }
    }

    /// Every class is populated: a class no mnemonic reaches would be a
    /// column of zeros in every `opclass_mix_b64` in every sidecar.
    #[test]
    fn every_class_has_members() {
        let mut tally = [0usize; 16];
        for mnemonic in Mnemonic::values() {
            tally[class_of(mnemonic).index()] += 1;
        }
        for class in OpClass::ALL {
            assert!(
                tally[class.index()] > 0,
                "no mnemonic classifies as {}",
                class.name()
            );
        }
        assert_eq!(
            tally.iter().sum::<usize>(),
            Mnemonic::values().count(),
            "the table must cover every mnemonic"
        );
    }

    /// Rewrite `src/cfg/opclass_table.rs` from the rule. Ignored by default;
    /// run deliberately, and only alongside the `ANALYSIS_VERSION` bump
    /// §14.2 requires.
    #[test]
    #[ignore = "regenerates the committed OpClass table; run deliberately"]
    fn regenerate() {
        let mut by_class: Vec<Vec<String>> = vec![Vec::new(); 16];
        for mnemonic in Mnemonic::values() {
            let name = mnemonic_name(mnemonic);
            by_class[reference_class(&name).index()].push(format!("{mnemonic:?}"));
        }

        let listed: usize = by_class.iter().map(Vec::len).sum();
        let mut text = String::new();
        let _ = write!(text, "{HEADER}");
        let _ = writeln!(text, "pub(super) const LISTED: usize = {listed};");
        text.push_str(SIGNATURE);
        for class in OpClass::ALL {
            let members = &by_class[class.index()];
            if members.is_empty() {
                continue;
            }
            let _ = writeln!(
                text,
                "\n        // --- {} {} ({} mnemonics) ---",
                class.index(),
                class.name(),
                members.len()
            );
            let mut line = String::from("        ");
            for (position, member) in members.iter().enumerate() {
                let piece = format!("Mnemonic::{member}");
                let separator = if position + 1 == members.len() {
                    ""
                } else {
                    " | "
                };
                if line.len() + piece.len() + separator.len() > 96 && line.len() > 8 {
                    text.push_str(line.trim_end());
                    text.push('\n');
                    line = String::from("        ");
                }
                line.push_str(&piece);
                line.push_str(separator);
            }
            let _ = writeln!(text, "{} => OpClass::{:?},", line.trim_end(), class);
        }
        text.push_str(FOOTER);

        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/cfg/opclass_table.rs");
        std::fs::write(&path, text).expect("writing the OpClass table");
        eprintln!("wrote {}", path.display());
    }

    const HEADER: &str = "\
//! The committed §14.2 OpClass table — **generated, do not edit by hand**.
//!
//! One arm per `iced-x86` mnemonic, grouped by class in §14.2's order. The
//! rule that produced it, and the reasoning behind every group, live in
//! [`super::opclass`]; `the_committed_table_is_the_rule` in that module
//! re-derives this file and fails if the two disagree, and
//! `the_committed_table_lists_every_mnemonic` fails if an arm goes missing.
//!
//! Regenerate: `cargo test -p exeviz-core cfg::opclass -- --ignored regenerate`
//! — and bump `ANALYSIS_VERSION` in the same change (§2.5, §14.2).

use iced_x86::Mnemonic;

use crate::features::OpClass;

/// Mnemonics this table names explicitly, which must be every mnemonic
/// `iced-x86` has. Read only by
/// `the_committed_table_lists_every_mnemonic`, which is where the \"must\"
/// is enforced.
#[cfg(test)]
";

    const SIGNATURE: &str = "
/// The table (§14.2).
///
/// `None` means the mnemonic is not listed — the `_` arm, which exists only
/// because `iced_x86::Mnemonic` is `#[non_exhaustive]` and is dead code for
/// every mnemonic the pinned version has. Returning it rather than folding it
/// into `Other` is what lets the exhaustiveness test see it; the caller
/// ([`super::opclass::class_of`]) maps it to `Other`.
#[rustfmt::skip]
pub(super) fn class_of(mnemonic: Mnemonic) -> Option<OpClass> {
    Some(match mnemonic {\
";

    const FOOTER: &str = "
        _ => return None,
    })
}
";
}
