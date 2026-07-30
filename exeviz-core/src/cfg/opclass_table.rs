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
/// `the_committed_table_lists_every_mnemonic`, which is where the "must"
/// is enforced.
#[cfg(test)]
pub(super) const LISTED: usize = 1894;

/// The table (§14.2).
///
/// `None` means the mnemonic is not listed — the `_` arm, which exists only
/// because `iced_x86::Mnemonic` is `#[non_exhaustive]` and is dead code for
/// every mnemonic the pinned version has. Returning it rather than folding it
/// into `Other` is what lets the exhaustiveness test see it; the caller
/// ([`super::opclass::class_of`]) maps it to `Other`.
#[rustfmt::skip]
pub(super) fn class_of(mnemonic: Mnemonic) -> Option<OpClass> {
    Some(match mnemonic {
        // --- 0 arith (57 mnemonics) ---
        Mnemonic::Aaa | Mnemonic::Aad | Mnemonic::Aam | Mnemonic::Aas | Mnemonic::Adc |
        Mnemonic::Adcx | Mnemonic::Add | Mnemonic::Adox | Mnemonic::Cbw | Mnemonic::Cdq |
        Mnemonic::Cdqe | Mnemonic::Cmp | Mnemonic::Cmpsb | Mnemonic::Cmpsq | Mnemonic::Cmpsw |
        Mnemonic::Cmpxchg | Mnemonic::Cmpxchg16b | Mnemonic::Cmpxchg8b | Mnemonic::Cqo |
        Mnemonic::Cwd | Mnemonic::Cwde | Mnemonic::Daa | Mnemonic::Das | Mnemonic::Dec |
        Mnemonic::Inc | Mnemonic::Kaddb | Mnemonic::Kaddd | Mnemonic::Kaddq | Mnemonic::Kaddw |
        Mnemonic::Neg | Mnemonic::Sbb | Mnemonic::Scasb | Mnemonic::Scasd | Mnemonic::Scasq |
        Mnemonic::Scasw | Mnemonic::Sub | Mnemonic::Xadd | Mnemonic::Aadd | Mnemonic::Aand |
        Mnemonic::Aor | Mnemonic::Axor | Mnemonic::Cmpbexadd | Mnemonic::Cmpbxadd |
        Mnemonic::Cmplexadd | Mnemonic::Cmplxadd | Mnemonic::Cmpnbexadd | Mnemonic::Cmpnbxadd |
        Mnemonic::Cmpnlexadd | Mnemonic::Cmpnlxadd | Mnemonic::Cmpnoxadd |
        Mnemonic::Cmpnpxadd | Mnemonic::Cmpnsxadd | Mnemonic::Cmpnzxadd | Mnemonic::Cmpoxadd |
        Mnemonic::Cmppxadd | Mnemonic::Cmpsxadd | Mnemonic::Cmpzxadd => OpClass::Arith,

        // --- 1 logic (71 mnemonics) ---
        Mnemonic::And | Mnemonic::Andn | Mnemonic::Bextr | Mnemonic::Blcfill | Mnemonic::Blci |
        Mnemonic::Blcic | Mnemonic::Blcmsk | Mnemonic::Blcs | Mnemonic::Blsfill |
        Mnemonic::Blsi | Mnemonic::Blsic | Mnemonic::Blsmsk | Mnemonic::Blsr | Mnemonic::Bsf |
        Mnemonic::Bsr | Mnemonic::Bt | Mnemonic::Btc | Mnemonic::Btr | Mnemonic::Bts |
        Mnemonic::Bzhi | Mnemonic::Crc32 | Mnemonic::Kandb | Mnemonic::Kandd |
        Mnemonic::Kandnb | Mnemonic::Kandnd | Mnemonic::Kandnq | Mnemonic::Kandnw |
        Mnemonic::Kandq | Mnemonic::Kandw | Mnemonic::Knotb | Mnemonic::Knotd |
        Mnemonic::Knotq | Mnemonic::Knotw | Mnemonic::Korb | Mnemonic::Kord | Mnemonic::Korq |
        Mnemonic::Kortestb | Mnemonic::Kortestd | Mnemonic::Kortestq | Mnemonic::Kortestw |
        Mnemonic::Korw | Mnemonic::Ktestb | Mnemonic::Ktestd | Mnemonic::Ktestq |
        Mnemonic::Ktestw | Mnemonic::Kxnorb | Mnemonic::Kxnord | Mnemonic::Kxnorq |
        Mnemonic::Kxnorw | Mnemonic::Kxorb | Mnemonic::Kxord | Mnemonic::Kxorq |
        Mnemonic::Kxorw | Mnemonic::Lzcnt | Mnemonic::Not | Mnemonic::Or | Mnemonic::Popcnt |
        Mnemonic::T1mskc | Mnemonic::Test | Mnemonic::Tzcnt | Mnemonic::Tzmsk | Mnemonic::Xor |
        Mnemonic::Kand | Mnemonic::Kandn | Mnemonic::Kandnr | Mnemonic::Knot | Mnemonic::Kor |
        Mnemonic::Kortest | Mnemonic::Kxnor | Mnemonic::Kxor | Mnemonic::Tzcnti => OpClass::Logic,

        // --- 2 shift (22 mnemonics) ---
        Mnemonic::Kshiftlb | Mnemonic::Kshiftld | Mnemonic::Kshiftlq | Mnemonic::Kshiftlw |
        Mnemonic::Kshiftrb | Mnemonic::Kshiftrd | Mnemonic::Kshiftrq | Mnemonic::Kshiftrw |
        Mnemonic::Rcl | Mnemonic::Rcr | Mnemonic::Rol | Mnemonic::Ror | Mnemonic::Rorx |
        Mnemonic::Sal | Mnemonic::Sar | Mnemonic::Sarx | Mnemonic::Shl | Mnemonic::Shld |
        Mnemonic::Shlx | Mnemonic::Shr | Mnemonic::Shrd | Mnemonic::Shrx => OpClass::Shift,

        // --- 3 mul_div (5 mnemonics) ---
        Mnemonic::Div | Mnemonic::Idiv | Mnemonic::Imul | Mnemonic::Mul | Mnemonic::Mulx => OpClass::MulDiv,

        // --- 4 mov (69 mnemonics) ---
        Mnemonic::Bswap | Mnemonic::Cmova | Mnemonic::Cmovae | Mnemonic::Cmovb |
        Mnemonic::Cmovbe | Mnemonic::Cmove | Mnemonic::Cmovg | Mnemonic::Cmovge |
        Mnemonic::Cmovl | Mnemonic::Cmovle | Mnemonic::Cmovne | Mnemonic::Cmovno |
        Mnemonic::Cmovnp | Mnemonic::Cmovns | Mnemonic::Cmovo | Mnemonic::Cmovp |
        Mnemonic::Cmovs | Mnemonic::Kmovb | Mnemonic::Kmovd | Mnemonic::Kmovq |
        Mnemonic::Kmovw | Mnemonic::Lahf | Mnemonic::Lds | Mnemonic::Lea | Mnemonic::Les |
        Mnemonic::Lfs | Mnemonic::Lgs | Mnemonic::Lodsb | Mnemonic::Lodsd | Mnemonic::Lodsq |
        Mnemonic::Lodsw | Mnemonic::Lss | Mnemonic::Mov | Mnemonic::Movbe |
        Mnemonic::Movdir64b | Mnemonic::Movdiri | Mnemonic::Movnti | Mnemonic::Movsb |
        Mnemonic::Movsq | Mnemonic::Movsw | Mnemonic::Movsx | Mnemonic::Movsxd |
        Mnemonic::Movzx | Mnemonic::Sahf | Mnemonic::Salc | Mnemonic::Seta | Mnemonic::Setae |
        Mnemonic::Setb | Mnemonic::Setbe | Mnemonic::Sete | Mnemonic::Setg | Mnemonic::Setge |
        Mnemonic::Setl | Mnemonic::Setle | Mnemonic::Setne | Mnemonic::Setno |
        Mnemonic::Setnp | Mnemonic::Setns | Mnemonic::Seto | Mnemonic::Setp | Mnemonic::Sets |
        Mnemonic::Stosb | Mnemonic::Stosd | Mnemonic::Stosq | Mnemonic::Stosw |
        Mnemonic::Umov | Mnemonic::Xchg | Mnemonic::Xlatb | Mnemonic::Kmov => OpClass::Mov,

        // --- 5 stack (14 mnemonics) ---
        Mnemonic::Enter | Mnemonic::Leave | Mnemonic::Pop | Mnemonic::Popa | Mnemonic::Popf |
        Mnemonic::Push | Mnemonic::Pusha | Mnemonic::Pushf | Mnemonic::Pushad |
        Mnemonic::Popad | Mnemonic::Pushfd | Mnemonic::Pushfq | Mnemonic::Popfd |
        Mnemonic::Popfq => OpClass::Stack,

        // --- 6 cond_branch (24 mnemonics) ---
        Mnemonic::Ja | Mnemonic::Jae | Mnemonic::Jb | Mnemonic::Jbe | Mnemonic::Jcxz |
        Mnemonic::Je | Mnemonic::Jecxz | Mnemonic::Jg | Mnemonic::Jge | Mnemonic::Jl |
        Mnemonic::Jle | Mnemonic::Jne | Mnemonic::Jno | Mnemonic::Jnp | Mnemonic::Jns |
        Mnemonic::Jo | Mnemonic::Jp | Mnemonic::Jrcxz | Mnemonic::Js | Mnemonic::Loop |
        Mnemonic::Loope | Mnemonic::Loopne | Mnemonic::Jknzd | Mnemonic::Jkzd => OpClass::CondBranch,

        // --- 7 jump (2 mnemonics) ---
        Mnemonic::Jmp | Mnemonic::Jmpe => OpClass::Jump,

        // --- 8 call (1 mnemonics) ---
        Mnemonic::Call => OpClass::Call,

        // --- 9 ret (13 mnemonics) ---
        Mnemonic::Iret | Mnemonic::Ret | Mnemonic::Retf | Mnemonic::Sysexit |
        Mnemonic::Sysret | Mnemonic::Sysexitq | Mnemonic::Sysretq | Mnemonic::Seamret |
        Mnemonic::Iretd | Mnemonic::Iretq | Mnemonic::Uiret | Mnemonic::Eretu | Mnemonic::Erets => OpClass::Ret,

        // --- 10 simd_int (564 mnemonics) ---
        Mnemonic::Extrq | Mnemonic::Insertq | Mnemonic::Kunpckbw | Mnemonic::Kunpckdq |
        Mnemonic::Kunpckwd | Mnemonic::Lddqu | Mnemonic::Maskmovdqu | Mnemonic::Maskmovq |
        Mnemonic::Movd | Mnemonic::Movdq2q | Mnemonic::Movdqa | Mnemonic::Movdqu |
        Mnemonic::Movntdq | Mnemonic::Movntdqa | Mnemonic::Movntq | Mnemonic::Movq |
        Mnemonic::Movq2dq | Mnemonic::Mpsadbw | Mnemonic::Pabsb | Mnemonic::Pabsd |
        Mnemonic::Pabsw | Mnemonic::Packssdw | Mnemonic::Packsswb | Mnemonic::Packusdw |
        Mnemonic::Packuswb | Mnemonic::Paddb | Mnemonic::Paddd | Mnemonic::Paddq |
        Mnemonic::Paddsb | Mnemonic::Paddsw | Mnemonic::Paddusb | Mnemonic::Paddusw |
        Mnemonic::Paddw | Mnemonic::Palignr | Mnemonic::Pand | Mnemonic::Pandn |
        Mnemonic::Pavgb | Mnemonic::Pavgusb | Mnemonic::Pavgw | Mnemonic::Pblendvb |
        Mnemonic::Pblendw | Mnemonic::Pcmpeqb | Mnemonic::Pcmpeqd | Mnemonic::Pcmpeqq |
        Mnemonic::Pcmpeqw | Mnemonic::Pcmpestri | Mnemonic::Pcmpestri64 | Mnemonic::Pcmpestrm |
        Mnemonic::Pcmpestrm64 | Mnemonic::Pcmpgtb | Mnemonic::Pcmpgtd | Mnemonic::Pcmpgtq |
        Mnemonic::Pcmpgtw | Mnemonic::Pcmpistri | Mnemonic::Pcmpistrm | Mnemonic::Pdep |
        Mnemonic::Pext | Mnemonic::Pextrb | Mnemonic::Pextrd | Mnemonic::Pextrq |
        Mnemonic::Pextrw | Mnemonic::Phaddd | Mnemonic::Phaddsw | Mnemonic::Phaddw |
        Mnemonic::Phminposuw | Mnemonic::Phsubd | Mnemonic::Phsubsw | Mnemonic::Phsubw |
        Mnemonic::Pinsrb | Mnemonic::Pinsrd | Mnemonic::Pinsrq | Mnemonic::Pinsrw |
        Mnemonic::Pmaddubsw | Mnemonic::Pmaddwd | Mnemonic::Pmaxsb | Mnemonic::Pmaxsd |
        Mnemonic::Pmaxsw | Mnemonic::Pmaxub | Mnemonic::Pmaxud | Mnemonic::Pmaxuw |
        Mnemonic::Pminsb | Mnemonic::Pminsd | Mnemonic::Pminsw | Mnemonic::Pminub |
        Mnemonic::Pminud | Mnemonic::Pminuw | Mnemonic::Pmovmskb | Mnemonic::Pmovsxbd |
        Mnemonic::Pmovsxbq | Mnemonic::Pmovsxbw | Mnemonic::Pmovsxdq | Mnemonic::Pmovsxwd |
        Mnemonic::Pmovsxwq | Mnemonic::Pmovzxbd | Mnemonic::Pmovzxbq | Mnemonic::Pmovzxbw |
        Mnemonic::Pmovzxdq | Mnemonic::Pmovzxwd | Mnemonic::Pmovzxwq | Mnemonic::Pmuldq |
        Mnemonic::Pmulhrsw | Mnemonic::Pmulhrw | Mnemonic::Pmulhuw | Mnemonic::Pmulhw |
        Mnemonic::Pmulld | Mnemonic::Pmullw | Mnemonic::Pmuludq | Mnemonic::Por |
        Mnemonic::Psadbw | Mnemonic::Pshufb | Mnemonic::Pshufd | Mnemonic::Pshufhw |
        Mnemonic::Pshuflw | Mnemonic::Pshufw | Mnemonic::Psignb | Mnemonic::Psignd |
        Mnemonic::Psignw | Mnemonic::Pslld | Mnemonic::Pslldq | Mnemonic::Psllq |
        Mnemonic::Psllw | Mnemonic::Psrad | Mnemonic::Psraw | Mnemonic::Psrld |
        Mnemonic::Psrldq | Mnemonic::Psrlq | Mnemonic::Psrlw | Mnemonic::Psubb |
        Mnemonic::Psubd | Mnemonic::Psubq | Mnemonic::Psubsb | Mnemonic::Psubsw |
        Mnemonic::Psubusb | Mnemonic::Psubusw | Mnemonic::Psubw | Mnemonic::Pswapd |
        Mnemonic::Ptest | Mnemonic::Punpckhbw | Mnemonic::Punpckhdq | Mnemonic::Punpckhqdq |
        Mnemonic::Punpckhwd | Mnemonic::Punpcklbw | Mnemonic::Punpckldq |
        Mnemonic::Punpcklqdq | Mnemonic::Punpcklwd | Mnemonic::Pxor | Mnemonic::Valignd |
        Mnemonic::Valignq | Mnemonic::Vbroadcasti128 | Mnemonic::Vbroadcasti32x2 |
        Mnemonic::Vbroadcasti32x4 | Mnemonic::Vbroadcasti32x8 | Mnemonic::Vbroadcasti64x2 |
        Mnemonic::Vbroadcasti64x4 | Mnemonic::Vdbpsadbw | Mnemonic::Vextracti128 |
        Mnemonic::Vextracti32x4 | Mnemonic::Vextracti32x8 | Mnemonic::Vextracti64x2 |
        Mnemonic::Vextracti64x4 | Mnemonic::Vinserti128 | Mnemonic::Vinserti32x4 |
        Mnemonic::Vinserti32x8 | Mnemonic::Vinserti64x2 | Mnemonic::Vinserti64x4 |
        Mnemonic::Vlddqu | Mnemonic::Vmaskmovdqu | Mnemonic::Vmovd | Mnemonic::Vmovdqa |
        Mnemonic::Vmovdqa32 | Mnemonic::Vmovdqa64 | Mnemonic::Vmovdqu | Mnemonic::Vmovdqu16 |
        Mnemonic::Vmovdqu32 | Mnemonic::Vmovdqu64 | Mnemonic::Vmovdqu8 | Mnemonic::Vmovntdq |
        Mnemonic::Vmovntdqa | Mnemonic::Vmovq | Mnemonic::Vmpsadbw | Mnemonic::Vp2intersectd |
        Mnemonic::Vp2intersectq | Mnemonic::Vp4dpwssd | Mnemonic::Vp4dpwssds |
        Mnemonic::Vpabsb | Mnemonic::Vpabsd | Mnemonic::Vpabsq | Mnemonic::Vpabsw |
        Mnemonic::Vpackssdw | Mnemonic::Vpacksswb | Mnemonic::Vpackusdw | Mnemonic::Vpackuswb |
        Mnemonic::Vpaddb | Mnemonic::Vpaddd | Mnemonic::Vpaddq | Mnemonic::Vpaddsb |
        Mnemonic::Vpaddsw | Mnemonic::Vpaddusb | Mnemonic::Vpaddusw | Mnemonic::Vpaddw |
        Mnemonic::Vpalignr | Mnemonic::Vpand | Mnemonic::Vpandd | Mnemonic::Vpandn |
        Mnemonic::Vpandnd | Mnemonic::Vpandnq | Mnemonic::Vpandq | Mnemonic::Vpavgb |
        Mnemonic::Vpavgw | Mnemonic::Vpblendd | Mnemonic::Vpblendmb | Mnemonic::Vpblendmd |
        Mnemonic::Vpblendmq | Mnemonic::Vpblendmw | Mnemonic::Vpblendvb | Mnemonic::Vpblendw |
        Mnemonic::Vpbroadcastb | Mnemonic::Vpbroadcastd | Mnemonic::Vpbroadcastmb2q |
        Mnemonic::Vpbroadcastmw2d | Mnemonic::Vpbroadcastq | Mnemonic::Vpbroadcastw |
        Mnemonic::Vpcmov | Mnemonic::Vpcmpb | Mnemonic::Vpcmpd | Mnemonic::Vpcmpeqb |
        Mnemonic::Vpcmpeqd | Mnemonic::Vpcmpeqq | Mnemonic::Vpcmpeqw | Mnemonic::Vpcmpestri |
        Mnemonic::Vpcmpestri64 | Mnemonic::Vpcmpestrm | Mnemonic::Vpcmpestrm64 |
        Mnemonic::Vpcmpgtb | Mnemonic::Vpcmpgtd | Mnemonic::Vpcmpgtq | Mnemonic::Vpcmpgtw |
        Mnemonic::Vpcmpistri | Mnemonic::Vpcmpistrm | Mnemonic::Vpcmpq | Mnemonic::Vpcmpub |
        Mnemonic::Vpcmpud | Mnemonic::Vpcmpuq | Mnemonic::Vpcmpuw | Mnemonic::Vpcmpw |
        Mnemonic::Vpcomb | Mnemonic::Vpcomd | Mnemonic::Vpcompressb | Mnemonic::Vpcompressd |
        Mnemonic::Vpcompressq | Mnemonic::Vpcompressw | Mnemonic::Vpcomq | Mnemonic::Vpcomub |
        Mnemonic::Vpcomud | Mnemonic::Vpcomuq | Mnemonic::Vpcomuw | Mnemonic::Vpcomw |
        Mnemonic::Vpconflictd | Mnemonic::Vpconflictq | Mnemonic::Vpdpbusd |
        Mnemonic::Vpdpbusds | Mnemonic::Vpdpwssd | Mnemonic::Vpdpwssds | Mnemonic::Vperm2i128 |
        Mnemonic::Vpermb | Mnemonic::Vpermd | Mnemonic::Vpermi2b | Mnemonic::Vpermi2d |
        Mnemonic::Vpermi2q | Mnemonic::Vpermi2w | Mnemonic::Vpermq | Mnemonic::Vpermt2b |
        Mnemonic::Vpermt2d | Mnemonic::Vpermt2q | Mnemonic::Vpermt2w | Mnemonic::Vpermw |
        Mnemonic::Vpexpandb | Mnemonic::Vpexpandd | Mnemonic::Vpexpandq | Mnemonic::Vpexpandw |
        Mnemonic::Vpextrb | Mnemonic::Vpextrd | Mnemonic::Vpextrq | Mnemonic::Vpextrw |
        Mnemonic::Vpgatherdd | Mnemonic::Vpgatherdq | Mnemonic::Vpgatherqd |
        Mnemonic::Vpgatherqq | Mnemonic::Vphaddbd | Mnemonic::Vphaddbq | Mnemonic::Vphaddbw |
        Mnemonic::Vphaddd | Mnemonic::Vphadddq | Mnemonic::Vphaddsw | Mnemonic::Vphaddubd |
        Mnemonic::Vphaddubq | Mnemonic::Vphaddubw | Mnemonic::Vphaddudq | Mnemonic::Vphadduwd |
        Mnemonic::Vphadduwq | Mnemonic::Vphaddw | Mnemonic::Vphaddwd | Mnemonic::Vphaddwq |
        Mnemonic::Vphminposuw | Mnemonic::Vphsubbw | Mnemonic::Vphsubd | Mnemonic::Vphsubdq |
        Mnemonic::Vphsubsw | Mnemonic::Vphsubw | Mnemonic::Vphsubwd | Mnemonic::Vpinsrb |
        Mnemonic::Vpinsrd | Mnemonic::Vpinsrq | Mnemonic::Vpinsrw | Mnemonic::Vplzcntd |
        Mnemonic::Vplzcntq | Mnemonic::Vpmacsdd | Mnemonic::Vpmacsdqh | Mnemonic::Vpmacsdql |
        Mnemonic::Vpmacssdd | Mnemonic::Vpmacssdqh | Mnemonic::Vpmacssdql |
        Mnemonic::Vpmacsswd | Mnemonic::Vpmacssww | Mnemonic::Vpmacswd | Mnemonic::Vpmacsww |
        Mnemonic::Vpmadcsswd | Mnemonic::Vpmadcswd | Mnemonic::Vpmadd52huq |
        Mnemonic::Vpmadd52luq | Mnemonic::Vpmaddubsw | Mnemonic::Vpmaddwd |
        Mnemonic::Vpmaskmovd | Mnemonic::Vpmaskmovq | Mnemonic::Vpmaxsb | Mnemonic::Vpmaxsd |
        Mnemonic::Vpmaxsq | Mnemonic::Vpmaxsw | Mnemonic::Vpmaxub | Mnemonic::Vpmaxud |
        Mnemonic::Vpmaxuq | Mnemonic::Vpmaxuw | Mnemonic::Vpminsb | Mnemonic::Vpminsd |
        Mnemonic::Vpminsq | Mnemonic::Vpminsw | Mnemonic::Vpminub | Mnemonic::Vpminud |
        Mnemonic::Vpminuq | Mnemonic::Vpminuw | Mnemonic::Vpmovb2m | Mnemonic::Vpmovd2m |
        Mnemonic::Vpmovdb | Mnemonic::Vpmovdw | Mnemonic::Vpmovm2b | Mnemonic::Vpmovm2d |
        Mnemonic::Vpmovm2q | Mnemonic::Vpmovm2w | Mnemonic::Vpmovmskb | Mnemonic::Vpmovq2m |
        Mnemonic::Vpmovqb | Mnemonic::Vpmovqd | Mnemonic::Vpmovqw | Mnemonic::Vpmovsdb |
        Mnemonic::Vpmovsdw | Mnemonic::Vpmovsqb | Mnemonic::Vpmovsqd | Mnemonic::Vpmovsqw |
        Mnemonic::Vpmovswb | Mnemonic::Vpmovsxbd | Mnemonic::Vpmovsxbq | Mnemonic::Vpmovsxbw |
        Mnemonic::Vpmovsxdq | Mnemonic::Vpmovsxwd | Mnemonic::Vpmovsxwq | Mnemonic::Vpmovusdb |
        Mnemonic::Vpmovusdw | Mnemonic::Vpmovusqb | Mnemonic::Vpmovusqd | Mnemonic::Vpmovusqw |
        Mnemonic::Vpmovuswb | Mnemonic::Vpmovw2m | Mnemonic::Vpmovwb | Mnemonic::Vpmovzxbd |
        Mnemonic::Vpmovzxbq | Mnemonic::Vpmovzxbw | Mnemonic::Vpmovzxdq | Mnemonic::Vpmovzxwd |
        Mnemonic::Vpmovzxwq | Mnemonic::Vpmuldq | Mnemonic::Vpmulhrsw | Mnemonic::Vpmulhuw |
        Mnemonic::Vpmulhw | Mnemonic::Vpmulld | Mnemonic::Vpmullq | Mnemonic::Vpmullw |
        Mnemonic::Vpmultishiftqb | Mnemonic::Vpmuludq | Mnemonic::Vpopcntb |
        Mnemonic::Vpopcntd | Mnemonic::Vpopcntq | Mnemonic::Vpopcntw | Mnemonic::Vpor |
        Mnemonic::Vpord | Mnemonic::Vporq | Mnemonic::Vpperm | Mnemonic::Vprold |
        Mnemonic::Vprolq | Mnemonic::Vprolvd | Mnemonic::Vprolvq | Mnemonic::Vprord |
        Mnemonic::Vprorq | Mnemonic::Vprorvd | Mnemonic::Vprorvq | Mnemonic::Vprotb |
        Mnemonic::Vprotd | Mnemonic::Vprotq | Mnemonic::Vprotw | Mnemonic::Vpsadbw |
        Mnemonic::Vpscatterdd | Mnemonic::Vpscatterdq | Mnemonic::Vpscatterqd |
        Mnemonic::Vpscatterqq | Mnemonic::Vpshab | Mnemonic::Vpshad | Mnemonic::Vpshaq |
        Mnemonic::Vpshaw | Mnemonic::Vpshlb | Mnemonic::Vpshld | Mnemonic::Vpshldd |
        Mnemonic::Vpshldq | Mnemonic::Vpshldvd | Mnemonic::Vpshldvq | Mnemonic::Vpshldvw |
        Mnemonic::Vpshldw | Mnemonic::Vpshlq | Mnemonic::Vpshlw | Mnemonic::Vpshrdd |
        Mnemonic::Vpshrdq | Mnemonic::Vpshrdvd | Mnemonic::Vpshrdvq | Mnemonic::Vpshrdvw |
        Mnemonic::Vpshrdw | Mnemonic::Vpshufb | Mnemonic::Vpshufbitqmb | Mnemonic::Vpshufd |
        Mnemonic::Vpshufhw | Mnemonic::Vpshuflw | Mnemonic::Vpsignb | Mnemonic::Vpsignd |
        Mnemonic::Vpsignw | Mnemonic::Vpslld | Mnemonic::Vpslldq | Mnemonic::Vpsllq |
        Mnemonic::Vpsllvd | Mnemonic::Vpsllvq | Mnemonic::Vpsllvw | Mnemonic::Vpsllw |
        Mnemonic::Vpsrad | Mnemonic::Vpsraq | Mnemonic::Vpsravd | Mnemonic::Vpsravq |
        Mnemonic::Vpsravw | Mnemonic::Vpsraw | Mnemonic::Vpsrld | Mnemonic::Vpsrldq |
        Mnemonic::Vpsrlq | Mnemonic::Vpsrlvd | Mnemonic::Vpsrlvq | Mnemonic::Vpsrlvw |
        Mnemonic::Vpsrlw | Mnemonic::Vpsubb | Mnemonic::Vpsubd | Mnemonic::Vpsubq |
        Mnemonic::Vpsubsb | Mnemonic::Vpsubsw | Mnemonic::Vpsubusb | Mnemonic::Vpsubusw |
        Mnemonic::Vpsubw | Mnemonic::Vpternlogd | Mnemonic::Vpternlogq | Mnemonic::Vptest |
        Mnemonic::Vptestmb | Mnemonic::Vptestmd | Mnemonic::Vptestmq | Mnemonic::Vptestmw |
        Mnemonic::Vptestnmb | Mnemonic::Vptestnmd | Mnemonic::Vptestnmq | Mnemonic::Vptestnmw |
        Mnemonic::Vpunpckhbw | Mnemonic::Vpunpckhdq | Mnemonic::Vpunpckhqdq |
        Mnemonic::Vpunpckhwd | Mnemonic::Vpunpcklbw | Mnemonic::Vpunpckldq |
        Mnemonic::Vpunpcklqdq | Mnemonic::Vpunpcklwd | Mnemonic::Vpxor | Mnemonic::Vpxord |
        Mnemonic::Vpxorq | Mnemonic::Vshufi32x4 | Mnemonic::Vshufi64x2 | Mnemonic::Tdpbuud |
        Mnemonic::Tdpbusd | Mnemonic::Tdpbsud | Mnemonic::Tdpbssd | Mnemonic::Paveb |
        Mnemonic::Paddsiw | Mnemonic::Pmagw | Mnemonic::Pdistib | Mnemonic::Psubsiw |
        Mnemonic::Pmvzb | Mnemonic::Pmvnzb | Mnemonic::Pmvlzb | Mnemonic::Pmvgezb |
        Mnemonic::Pmulhriw | Mnemonic::Pmachriw | Mnemonic::Kconcath | Mnemonic::Kconcatl |
        Mnemonic::Kextract | Mnemonic::Kmerge2l1h | Mnemonic::Kmerge2l1l |
        Mnemonic::Vloadunpackhd | Mnemonic::Vloadunpackhq | Mnemonic::Vloadunpackld |
        Mnemonic::Vloadunpacklq | Mnemonic::Vpackstorehd | Mnemonic::Vpackstorehq |
        Mnemonic::Vpackstoreld | Mnemonic::Vpackstorelq | Mnemonic::Vpadcd |
        Mnemonic::Vpaddsetcd | Mnemonic::Vpaddsetsd | Mnemonic::Vpcmpltd |
        Mnemonic::Vpmadd231d | Mnemonic::Vpmadd233d | Mnemonic::Vpmulhd | Mnemonic::Vpmulhud |
        Mnemonic::Vprefetch0 | Mnemonic::Vprefetch1 | Mnemonic::Vprefetch2 |
        Mnemonic::Vprefetche0 | Mnemonic::Vprefetche1 | Mnemonic::Vprefetche2 |
        Mnemonic::Vprefetchenta | Mnemonic::Vprefetchnta | Mnemonic::Vpsbbd |
        Mnemonic::Vpsbbrd | Mnemonic::Vpsubrd | Mnemonic::Vpsubrsetbd | Mnemonic::Vpsubsetbd |
        Mnemonic::Vpdpbssd | Mnemonic::Vpdpbssds | Mnemonic::Vpdpbsud | Mnemonic::Vpdpbsuds |
        Mnemonic::Vpdpbuud | Mnemonic::Vpdpbuuds | Mnemonic::Vpdpwsud | Mnemonic::Vpdpwsuds |
        Mnemonic::Vpdpwusd | Mnemonic::Vpdpwusds | Mnemonic::Vpdpwuud | Mnemonic::Vpdpwuuds => OpClass::SimdInt,

        // --- 11 simd_fp (744 mnemonics) ---
        Mnemonic::Addpd | Mnemonic::Addps | Mnemonic::Addsd | Mnemonic::Addss |
        Mnemonic::Addsubpd | Mnemonic::Addsubps | Mnemonic::Andnpd | Mnemonic::Andnps |
        Mnemonic::Andpd | Mnemonic::Andps | Mnemonic::Blendpd | Mnemonic::Blendps |
        Mnemonic::Blendvpd | Mnemonic::Blendvps | Mnemonic::Cmppd | Mnemonic::Cmpps |
        Mnemonic::Cmpsd | Mnemonic::Cmpss | Mnemonic::Comisd | Mnemonic::Comiss |
        Mnemonic::Cvtdq2pd | Mnemonic::Cvtdq2ps | Mnemonic::Cvtpd2dq | Mnemonic::Cvtpd2pi |
        Mnemonic::Cvtpd2ps | Mnemonic::Cvtpi2pd | Mnemonic::Cvtpi2ps | Mnemonic::Cvtps2dq |
        Mnemonic::Cvtps2pd | Mnemonic::Cvtps2pi | Mnemonic::Cvtsd2si | Mnemonic::Cvtsd2ss |
        Mnemonic::Cvtsi2sd | Mnemonic::Cvtsi2ss | Mnemonic::Cvtss2sd | Mnemonic::Cvtss2si |
        Mnemonic::Cvttpd2dq | Mnemonic::Cvttpd2pi | Mnemonic::Cvttps2dq | Mnemonic::Cvttps2pi |
        Mnemonic::Cvttsd2si | Mnemonic::Cvttss2si | Mnemonic::Divpd | Mnemonic::Divps |
        Mnemonic::Divsd | Mnemonic::Divss | Mnemonic::Dppd | Mnemonic::Dpps |
        Mnemonic::Extractps | Mnemonic::F2xm1 | Mnemonic::Fabs | Mnemonic::Fadd |
        Mnemonic::Faddp | Mnemonic::Fbld | Mnemonic::Fbstp | Mnemonic::Fchs | Mnemonic::Fclex |
        Mnemonic::Fcmovb | Mnemonic::Fcmovbe | Mnemonic::Fcmove | Mnemonic::Fcmovnb |
        Mnemonic::Fcmovnbe | Mnemonic::Fcmovne | Mnemonic::Fcmovnu | Mnemonic::Fcmovu |
        Mnemonic::Fcom | Mnemonic::Fcomi | Mnemonic::Fcomip | Mnemonic::Fcomp |
        Mnemonic::Fcompp | Mnemonic::Fcos | Mnemonic::Fdecstp | Mnemonic::Fdisi |
        Mnemonic::Fdiv | Mnemonic::Fdivp | Mnemonic::Fdivr | Mnemonic::Fdivrp |
        Mnemonic::Feni | Mnemonic::Ffree | Mnemonic::Ffreep | Mnemonic::Fiadd |
        Mnemonic::Ficom | Mnemonic::Ficomp | Mnemonic::Fidiv | Mnemonic::Fidivr |
        Mnemonic::Fild | Mnemonic::Fimul | Mnemonic::Fincstp | Mnemonic::Finit |
        Mnemonic::Fist | Mnemonic::Fistp | Mnemonic::Fisttp | Mnemonic::Fisub |
        Mnemonic::Fisubr | Mnemonic::Fld | Mnemonic::Fld1 | Mnemonic::Fldcw |
        Mnemonic::Fldenv | Mnemonic::Fldl2e | Mnemonic::Fldl2t | Mnemonic::Fldlg2 |
        Mnemonic::Fldln2 | Mnemonic::Fldpi | Mnemonic::Fldz | Mnemonic::Fmul |
        Mnemonic::Fmulp | Mnemonic::Fnclex | Mnemonic::Fndisi | Mnemonic::Fneni |
        Mnemonic::Fninit | Mnemonic::Fnsave | Mnemonic::Fnsetpm | Mnemonic::Fnstcw |
        Mnemonic::Fnstenv | Mnemonic::Fnstsw | Mnemonic::Fpatan | Mnemonic::Fprem |
        Mnemonic::Fprem1 | Mnemonic::Fptan | Mnemonic::Frndint | Mnemonic::Frstor |
        Mnemonic::Frstpm | Mnemonic::Fsave | Mnemonic::Fscale | Mnemonic::Fsetpm |
        Mnemonic::Fsin | Mnemonic::Fsincos | Mnemonic::Fsqrt | Mnemonic::Fst |
        Mnemonic::Fstcw | Mnemonic::Fstdw | Mnemonic::Fstenv | Mnemonic::Fstp |
        Mnemonic::Fstpnce | Mnemonic::Fstsg | Mnemonic::Fstsw | Mnemonic::Fsub |
        Mnemonic::Fsubp | Mnemonic::Fsubr | Mnemonic::Fsubrp | Mnemonic::Ftst |
        Mnemonic::Fucom | Mnemonic::Fucomi | Mnemonic::Fucomip | Mnemonic::Fucomp |
        Mnemonic::Fucompp | Mnemonic::Fxam | Mnemonic::Fxch | Mnemonic::Fxtract |
        Mnemonic::Fyl2x | Mnemonic::Fyl2xp1 | Mnemonic::Haddpd | Mnemonic::Haddps |
        Mnemonic::Hsubpd | Mnemonic::Hsubps | Mnemonic::Insertps | Mnemonic::Maxpd |
        Mnemonic::Maxps | Mnemonic::Maxsd | Mnemonic::Maxss | Mnemonic::Minpd |
        Mnemonic::Minps | Mnemonic::Minsd | Mnemonic::Minss | Mnemonic::Movapd |
        Mnemonic::Movaps | Mnemonic::Movddup | Mnemonic::Movhlps | Mnemonic::Movhpd |
        Mnemonic::Movhps | Mnemonic::Movlhps | Mnemonic::Movlpd | Mnemonic::Movlps |
        Mnemonic::Movmskpd | Mnemonic::Movmskps | Mnemonic::Movntpd | Mnemonic::Movntps |
        Mnemonic::Movntsd | Mnemonic::Movntss | Mnemonic::Movsd | Mnemonic::Movshdup |
        Mnemonic::Movsldup | Mnemonic::Movss | Mnemonic::Movupd | Mnemonic::Movups |
        Mnemonic::Mulpd | Mnemonic::Mulps | Mnemonic::Mulsd | Mnemonic::Mulss |
        Mnemonic::Orpd | Mnemonic::Orps | Mnemonic::Pf2id | Mnemonic::Pf2iw | Mnemonic::Pfacc |
        Mnemonic::Pfadd | Mnemonic::Pfcmpeq | Mnemonic::Pfcmpge | Mnemonic::Pfcmpgt |
        Mnemonic::Pfmax | Mnemonic::Pfmin | Mnemonic::Pfmul | Mnemonic::Pfnacc |
        Mnemonic::Pfpnacc | Mnemonic::Pfrcp | Mnemonic::Pfrcpit1 | Mnemonic::Pfrcpit2 |
        Mnemonic::Pfrcpv | Mnemonic::Pfrsqit1 | Mnemonic::Pfrsqrt | Mnemonic::Pfrsqrtv |
        Mnemonic::Pfsub | Mnemonic::Pfsubr | Mnemonic::Pi2fd | Mnemonic::Pi2fw |
        Mnemonic::Rcpps | Mnemonic::Rcpss | Mnemonic::Roundpd | Mnemonic::Roundps |
        Mnemonic::Roundsd | Mnemonic::Roundss | Mnemonic::Rsqrtps | Mnemonic::Rsqrtss |
        Mnemonic::Shufpd | Mnemonic::Shufps | Mnemonic::Sqrtpd | Mnemonic::Sqrtps |
        Mnemonic::Sqrtsd | Mnemonic::Sqrtss | Mnemonic::Subpd | Mnemonic::Subps |
        Mnemonic::Subsd | Mnemonic::Subss | Mnemonic::Ucomisd | Mnemonic::Ucomiss |
        Mnemonic::Unpckhpd | Mnemonic::Unpckhps | Mnemonic::Unpcklpd | Mnemonic::Unpcklps |
        Mnemonic::V4fmaddps | Mnemonic::V4fmaddss | Mnemonic::V4fnmaddps |
        Mnemonic::V4fnmaddss | Mnemonic::Vaddpd | Mnemonic::Vaddps | Mnemonic::Vaddsd |
        Mnemonic::Vaddss | Mnemonic::Vaddsubpd | Mnemonic::Vaddsubps | Mnemonic::Vandnpd |
        Mnemonic::Vandnps | Mnemonic::Vandpd | Mnemonic::Vandps | Mnemonic::Vblendmpd |
        Mnemonic::Vblendmps | Mnemonic::Vblendpd | Mnemonic::Vblendps | Mnemonic::Vblendvpd |
        Mnemonic::Vblendvps | Mnemonic::Vbroadcastf128 | Mnemonic::Vbroadcastf32x2 |
        Mnemonic::Vbroadcastf32x4 | Mnemonic::Vbroadcastf32x8 | Mnemonic::Vbroadcastf64x2 |
        Mnemonic::Vbroadcastf64x4 | Mnemonic::Vbroadcastsd | Mnemonic::Vbroadcastss |
        Mnemonic::Vcmppd | Mnemonic::Vcmpps | Mnemonic::Vcmpsd | Mnemonic::Vcmpss |
        Mnemonic::Vcomisd | Mnemonic::Vcomiss | Mnemonic::Vcompresspd | Mnemonic::Vcompressps |
        Mnemonic::Vcvtdq2pd | Mnemonic::Vcvtdq2ps | Mnemonic::Vcvtne2ps2bf16 |
        Mnemonic::Vcvtneps2bf16 | Mnemonic::Vcvtpd2dq | Mnemonic::Vcvtpd2ps |
        Mnemonic::Vcvtpd2qq | Mnemonic::Vcvtpd2udq | Mnemonic::Vcvtpd2uqq |
        Mnemonic::Vcvtph2ps | Mnemonic::Vcvtps2dq | Mnemonic::Vcvtps2pd | Mnemonic::Vcvtps2ph |
        Mnemonic::Vcvtps2qq | Mnemonic::Vcvtps2udq | Mnemonic::Vcvtps2uqq |
        Mnemonic::Vcvtqq2pd | Mnemonic::Vcvtqq2ps | Mnemonic::Vcvtsd2si | Mnemonic::Vcvtsd2ss |
        Mnemonic::Vcvtsd2usi | Mnemonic::Vcvtsi2sd | Mnemonic::Vcvtsi2ss |
        Mnemonic::Vcvtss2sd | Mnemonic::Vcvtss2si | Mnemonic::Vcvtss2usi |
        Mnemonic::Vcvttpd2dq | Mnemonic::Vcvttpd2qq | Mnemonic::Vcvttpd2udq |
        Mnemonic::Vcvttpd2uqq | Mnemonic::Vcvttps2dq | Mnemonic::Vcvttps2qq |
        Mnemonic::Vcvttps2udq | Mnemonic::Vcvttps2uqq | Mnemonic::Vcvttsd2si |
        Mnemonic::Vcvttsd2usi | Mnemonic::Vcvttss2si | Mnemonic::Vcvttss2usi |
        Mnemonic::Vcvtudq2pd | Mnemonic::Vcvtudq2ps | Mnemonic::Vcvtuqq2pd |
        Mnemonic::Vcvtuqq2ps | Mnemonic::Vcvtusi2sd | Mnemonic::Vcvtusi2ss | Mnemonic::Vdivpd |
        Mnemonic::Vdivps | Mnemonic::Vdivsd | Mnemonic::Vdivss | Mnemonic::Vdpbf16ps |
        Mnemonic::Vdppd | Mnemonic::Vdpps | Mnemonic::Vexp2pd | Mnemonic::Vexp2ps |
        Mnemonic::Vexpandpd | Mnemonic::Vexpandps | Mnemonic::Vextractf128 |
        Mnemonic::Vextractf32x4 | Mnemonic::Vextractf32x8 | Mnemonic::Vextractf64x2 |
        Mnemonic::Vextractf64x4 | Mnemonic::Vextractps | Mnemonic::Vfixupimmpd |
        Mnemonic::Vfixupimmps | Mnemonic::Vfixupimmsd | Mnemonic::Vfixupimmss |
        Mnemonic::Vfmadd132pd | Mnemonic::Vfmadd132ps | Mnemonic::Vfmadd132sd |
        Mnemonic::Vfmadd132ss | Mnemonic::Vfmadd213pd | Mnemonic::Vfmadd213ps |
        Mnemonic::Vfmadd213sd | Mnemonic::Vfmadd213ss | Mnemonic::Vfmadd231pd |
        Mnemonic::Vfmadd231ps | Mnemonic::Vfmadd231sd | Mnemonic::Vfmadd231ss |
        Mnemonic::Vfmaddpd | Mnemonic::Vfmaddps | Mnemonic::Vfmaddsd | Mnemonic::Vfmaddss |
        Mnemonic::Vfmaddsub132pd | Mnemonic::Vfmaddsub132ps | Mnemonic::Vfmaddsub213pd |
        Mnemonic::Vfmaddsub213ps | Mnemonic::Vfmaddsub231pd | Mnemonic::Vfmaddsub231ps |
        Mnemonic::Vfmaddsubpd | Mnemonic::Vfmaddsubps | Mnemonic::Vfmsub132pd |
        Mnemonic::Vfmsub132ps | Mnemonic::Vfmsub132sd | Mnemonic::Vfmsub132ss |
        Mnemonic::Vfmsub213pd | Mnemonic::Vfmsub213ps | Mnemonic::Vfmsub213sd |
        Mnemonic::Vfmsub213ss | Mnemonic::Vfmsub231pd | Mnemonic::Vfmsub231ps |
        Mnemonic::Vfmsub231sd | Mnemonic::Vfmsub231ss | Mnemonic::Vfmsubadd132pd |
        Mnemonic::Vfmsubadd132ps | Mnemonic::Vfmsubadd213pd | Mnemonic::Vfmsubadd213ps |
        Mnemonic::Vfmsubadd231pd | Mnemonic::Vfmsubadd231ps | Mnemonic::Vfmsubaddpd |
        Mnemonic::Vfmsubaddps | Mnemonic::Vfmsubpd | Mnemonic::Vfmsubps | Mnemonic::Vfmsubsd |
        Mnemonic::Vfmsubss | Mnemonic::Vfnmadd132pd | Mnemonic::Vfnmadd132ps |
        Mnemonic::Vfnmadd132sd | Mnemonic::Vfnmadd132ss | Mnemonic::Vfnmadd213pd |
        Mnemonic::Vfnmadd213ps | Mnemonic::Vfnmadd213sd | Mnemonic::Vfnmadd213ss |
        Mnemonic::Vfnmadd231pd | Mnemonic::Vfnmadd231ps | Mnemonic::Vfnmadd231sd |
        Mnemonic::Vfnmadd231ss | Mnemonic::Vfnmaddpd | Mnemonic::Vfnmaddps |
        Mnemonic::Vfnmaddsd | Mnemonic::Vfnmaddss | Mnemonic::Vfnmsub132pd |
        Mnemonic::Vfnmsub132ps | Mnemonic::Vfnmsub132sd | Mnemonic::Vfnmsub132ss |
        Mnemonic::Vfnmsub213pd | Mnemonic::Vfnmsub213ps | Mnemonic::Vfnmsub213sd |
        Mnemonic::Vfnmsub213ss | Mnemonic::Vfnmsub231pd | Mnemonic::Vfnmsub231ps |
        Mnemonic::Vfnmsub231sd | Mnemonic::Vfnmsub231ss | Mnemonic::Vfnmsubpd |
        Mnemonic::Vfnmsubps | Mnemonic::Vfnmsubsd | Mnemonic::Vfnmsubss |
        Mnemonic::Vfpclasspd | Mnemonic::Vfpclassps | Mnemonic::Vfpclasssd |
        Mnemonic::Vfpclassss | Mnemonic::Vfrczpd | Mnemonic::Vfrczps | Mnemonic::Vfrczsd |
        Mnemonic::Vfrczss | Mnemonic::Vgatherdpd | Mnemonic::Vgatherdps |
        Mnemonic::Vgatherpf0dpd | Mnemonic::Vgatherpf0dps | Mnemonic::Vgatherpf0qpd |
        Mnemonic::Vgatherpf0qps | Mnemonic::Vgatherpf1dpd | Mnemonic::Vgatherpf1dps |
        Mnemonic::Vgatherpf1qpd | Mnemonic::Vgatherpf1qps | Mnemonic::Vgatherqpd |
        Mnemonic::Vgatherqps | Mnemonic::Vgetexppd | Mnemonic::Vgetexpps |
        Mnemonic::Vgetexpsd | Mnemonic::Vgetexpss | Mnemonic::Vgetmantpd |
        Mnemonic::Vgetmantps | Mnemonic::Vgetmantsd | Mnemonic::Vgetmantss |
        Mnemonic::Vhaddpd | Mnemonic::Vhaddps | Mnemonic::Vhsubpd | Mnemonic::Vhsubps |
        Mnemonic::Vinsertf128 | Mnemonic::Vinsertf32x4 | Mnemonic::Vinsertf32x8 |
        Mnemonic::Vinsertf64x2 | Mnemonic::Vinsertf64x4 | Mnemonic::Vinsertps |
        Mnemonic::Vmaskmovpd | Mnemonic::Vmaskmovps | Mnemonic::Vmaxpd | Mnemonic::Vmaxps |
        Mnemonic::Vmaxsd | Mnemonic::Vmaxss | Mnemonic::Vminpd | Mnemonic::Vminps |
        Mnemonic::Vminsd | Mnemonic::Vminss | Mnemonic::Vmovapd | Mnemonic::Vmovaps |
        Mnemonic::Vmovddup | Mnemonic::Vmovhlps | Mnemonic::Vmovhpd | Mnemonic::Vmovhps |
        Mnemonic::Vmovlhps | Mnemonic::Vmovlpd | Mnemonic::Vmovlps | Mnemonic::Vmovmskpd |
        Mnemonic::Vmovmskps | Mnemonic::Vmovntpd | Mnemonic::Vmovntps | Mnemonic::Vmovsd |
        Mnemonic::Vmovshdup | Mnemonic::Vmovsldup | Mnemonic::Vmovss | Mnemonic::Vmovupd |
        Mnemonic::Vmovups | Mnemonic::Vmulpd | Mnemonic::Vmulps | Mnemonic::Vmulsd |
        Mnemonic::Vmulss | Mnemonic::Vorpd | Mnemonic::Vorps | Mnemonic::Vperm2f128 |
        Mnemonic::Vpermi2pd | Mnemonic::Vpermi2ps | Mnemonic::Vpermil2pd |
        Mnemonic::Vpermil2ps | Mnemonic::Vpermilpd | Mnemonic::Vpermilps | Mnemonic::Vpermpd |
        Mnemonic::Vpermps | Mnemonic::Vpermt2pd | Mnemonic::Vpermt2ps | Mnemonic::Vrangepd |
        Mnemonic::Vrangeps | Mnemonic::Vrangesd | Mnemonic::Vrangess | Mnemonic::Vrcp14pd |
        Mnemonic::Vrcp14ps | Mnemonic::Vrcp14sd | Mnemonic::Vrcp14ss | Mnemonic::Vrcp28pd |
        Mnemonic::Vrcp28ps | Mnemonic::Vrcp28sd | Mnemonic::Vrcp28ss | Mnemonic::Vrcpps |
        Mnemonic::Vrcpss | Mnemonic::Vreducepd | Mnemonic::Vreduceps | Mnemonic::Vreducesd |
        Mnemonic::Vreducess | Mnemonic::Vrndscalepd | Mnemonic::Vrndscaleps |
        Mnemonic::Vrndscalesd | Mnemonic::Vrndscaless | Mnemonic::Vroundpd |
        Mnemonic::Vroundps | Mnemonic::Vroundsd | Mnemonic::Vroundss | Mnemonic::Vrsqrt14pd |
        Mnemonic::Vrsqrt14ps | Mnemonic::Vrsqrt14sd | Mnemonic::Vrsqrt14ss |
        Mnemonic::Vrsqrt28pd | Mnemonic::Vrsqrt28ps | Mnemonic::Vrsqrt28sd |
        Mnemonic::Vrsqrt28ss | Mnemonic::Vrsqrtps | Mnemonic::Vrsqrtss | Mnemonic::Vscalefpd |
        Mnemonic::Vscalefps | Mnemonic::Vscalefsd | Mnemonic::Vscalefss |
        Mnemonic::Vscatterdpd | Mnemonic::Vscatterdps | Mnemonic::Vscatterpf0dpd |
        Mnemonic::Vscatterpf0dps | Mnemonic::Vscatterpf0qpd | Mnemonic::Vscatterpf0qps |
        Mnemonic::Vscatterpf1dpd | Mnemonic::Vscatterpf1dps | Mnemonic::Vscatterpf1qpd |
        Mnemonic::Vscatterpf1qps | Mnemonic::Vscatterqpd | Mnemonic::Vscatterqps |
        Mnemonic::Vshuff32x4 | Mnemonic::Vshuff64x2 | Mnemonic::Vshufpd | Mnemonic::Vshufps |
        Mnemonic::Vsqrtpd | Mnemonic::Vsqrtps | Mnemonic::Vsqrtsd | Mnemonic::Vsqrtss |
        Mnemonic::Vsubpd | Mnemonic::Vsubps | Mnemonic::Vsubsd | Mnemonic::Vsubss |
        Mnemonic::Vtestpd | Mnemonic::Vtestps | Mnemonic::Vucomisd | Mnemonic::Vucomiss |
        Mnemonic::Vunpckhpd | Mnemonic::Vunpckhps | Mnemonic::Vunpcklpd | Mnemonic::Vunpcklps |
        Mnemonic::Vxorpd | Mnemonic::Vxorps | Mnemonic::Xorpd | Mnemonic::Xorps |
        Mnemonic::Tdpbf16ps | Mnemonic::Fnstdw | Mnemonic::Fnstsg | Mnemonic::Ftstp |
        Mnemonic::Frint2 | Mnemonic::Frichop | Mnemonic::Frinear | Mnemonic::Vaddph |
        Mnemonic::Vaddsh | Mnemonic::Vcmpph | Mnemonic::Vcmpsh | Mnemonic::Vcomish |
        Mnemonic::Vcvtdq2ph | Mnemonic::Vcvtpd2ph | Mnemonic::Vcvtph2dq | Mnemonic::Vcvtph2pd |
        Mnemonic::Vcvtph2psx | Mnemonic::Vcvtph2qq | Mnemonic::Vcvtph2udq |
        Mnemonic::Vcvtph2uqq | Mnemonic::Vcvtph2uw | Mnemonic::Vcvtph2w |
        Mnemonic::Vcvtps2phx | Mnemonic::Vcvtqq2ph | Mnemonic::Vcvtsd2sh |
        Mnemonic::Vcvtsh2sd | Mnemonic::Vcvtsh2si | Mnemonic::Vcvtsh2ss |
        Mnemonic::Vcvtsh2usi | Mnemonic::Vcvtsi2sh | Mnemonic::Vcvtss2sh |
        Mnemonic::Vcvttph2dq | Mnemonic::Vcvttph2qq | Mnemonic::Vcvttph2udq |
        Mnemonic::Vcvttph2uqq | Mnemonic::Vcvttph2uw | Mnemonic::Vcvttph2w |
        Mnemonic::Vcvttsh2si | Mnemonic::Vcvttsh2usi | Mnemonic::Vcvtudq2ph |
        Mnemonic::Vcvtuqq2ph | Mnemonic::Vcvtusi2sh | Mnemonic::Vcvtuw2ph |
        Mnemonic::Vcvtw2ph | Mnemonic::Vdivph | Mnemonic::Vdivsh | Mnemonic::Vfcmaddcph |
        Mnemonic::Vfmaddcph | Mnemonic::Vfcmaddcsh | Mnemonic::Vfmaddcsh |
        Mnemonic::Vfcmulcph | Mnemonic::Vfmulcph | Mnemonic::Vfcmulcsh | Mnemonic::Vfmulcsh |
        Mnemonic::Vfmaddsub132ph | Mnemonic::Vfmaddsub213ph | Mnemonic::Vfmaddsub231ph |
        Mnemonic::Vfmsubadd132ph | Mnemonic::Vfmsubadd213ph | Mnemonic::Vfmsubadd231ph |
        Mnemonic::Vfmadd132ph | Mnemonic::Vfmadd213ph | Mnemonic::Vfmadd231ph |
        Mnemonic::Vfnmadd132ph | Mnemonic::Vfnmadd213ph | Mnemonic::Vfnmadd231ph |
        Mnemonic::Vfmadd132sh | Mnemonic::Vfmadd213sh | Mnemonic::Vfmadd231sh |
        Mnemonic::Vfnmadd132sh | Mnemonic::Vfnmadd213sh | Mnemonic::Vfnmadd231sh |
        Mnemonic::Vfmsub132ph | Mnemonic::Vfmsub213ph | Mnemonic::Vfmsub231ph |
        Mnemonic::Vfnmsub132ph | Mnemonic::Vfnmsub213ph | Mnemonic::Vfnmsub231ph |
        Mnemonic::Vfmsub132sh | Mnemonic::Vfmsub213sh | Mnemonic::Vfmsub231sh |
        Mnemonic::Vfnmsub132sh | Mnemonic::Vfnmsub213sh | Mnemonic::Vfnmsub231sh |
        Mnemonic::Vfpclassph | Mnemonic::Vfpclasssh | Mnemonic::Vgetexpph |
        Mnemonic::Vgetexpsh | Mnemonic::Vgetmantph | Mnemonic::Vgetmantsh | Mnemonic::Vmaxph |
        Mnemonic::Vmaxsh | Mnemonic::Vminph | Mnemonic::Vminsh | Mnemonic::Vmovsh |
        Mnemonic::Vmovw | Mnemonic::Vmulph | Mnemonic::Vmulsh | Mnemonic::Vrcpph |
        Mnemonic::Vrcpsh | Mnemonic::Vreduceph | Mnemonic::Vreducesh | Mnemonic::Vrndscaleph |
        Mnemonic::Vrndscalesh | Mnemonic::Vrsqrtph | Mnemonic::Vrsqrtsh | Mnemonic::Vscalefph |
        Mnemonic::Vscalefsh | Mnemonic::Vsqrtph | Mnemonic::Vsqrtsh | Mnemonic::Vsubph |
        Mnemonic::Vsubsh | Mnemonic::Vucomish | Mnemonic::Vaddnpd | Mnemonic::Vaddnps |
        Mnemonic::Vaddsetsps | Mnemonic::Vcvtfxpntdq2ps | Mnemonic::Vcvtfxpntpd2dq |
        Mnemonic::Vcvtfxpntpd2udq | Mnemonic::Vcvtfxpntps2dq | Mnemonic::Vcvtfxpntps2udq |
        Mnemonic::Vcvtfxpntudq2ps | Mnemonic::Vexp223ps | Mnemonic::Vfixupnanpd |
        Mnemonic::Vfixupnanps | Mnemonic::Vfmadd233ps | Mnemonic::Vgatherpf0hintdpd |
        Mnemonic::Vgatherpf0hintdps | Mnemonic::Vgmaxabsps | Mnemonic::Vgmaxpd |
        Mnemonic::Vgmaxps | Mnemonic::Vgminpd | Mnemonic::Vgminps | Mnemonic::Vloadunpackhpd |
        Mnemonic::Vloadunpackhps | Mnemonic::Vloadunpacklpd | Mnemonic::Vloadunpacklps |
        Mnemonic::Vlog2ps | Mnemonic::Vmovnrapd | Mnemonic::Vmovnraps |
        Mnemonic::Vmovnrngoapd | Mnemonic::Vmovnrngoaps | Mnemonic::Vpackstorehpd |
        Mnemonic::Vpackstorehps | Mnemonic::Vpackstorelpd | Mnemonic::Vpackstorelps |
        Mnemonic::Vpermf32x4 | Mnemonic::Vrcp23ps | Mnemonic::Vrndfxpntpd |
        Mnemonic::Vrndfxpntps | Mnemonic::Vrsqrt23ps | Mnemonic::Vscaleps |
        Mnemonic::Vscatterpf0hintdpd | Mnemonic::Vscatterpf0hintdps | Mnemonic::Vsubrpd |
        Mnemonic::Vsubrps | Mnemonic::Tdpfp16ps | Mnemonic::Vbcstnebf162ps |
        Mnemonic::Vbcstnesh2ps | Mnemonic::Vcvtneebf162ps | Mnemonic::Vcvtneeph2ps |
        Mnemonic::Vcvtneobf162ps | Mnemonic::Vcvtneoph2ps | Mnemonic::Tcmmrlfp16ps |
        Mnemonic::Tcmmimfp16ps => OpClass::SimdFp,

        // --- 12 crypto (60 mnemonics) ---
        Mnemonic::Aesdec | Mnemonic::Aesdeclast | Mnemonic::Aesenc | Mnemonic::Aesenclast |
        Mnemonic::Aesimc | Mnemonic::Aeskeygenassist | Mnemonic::Gf2p8affineinvqb |
        Mnemonic::Gf2p8affineqb | Mnemonic::Gf2p8mulb | Mnemonic::Montmul |
        Mnemonic::Pclmulqdq | Mnemonic::Sha1msg1 | Mnemonic::Sha1msg2 | Mnemonic::Sha1nexte |
        Mnemonic::Sha1rnds4 | Mnemonic::Sha256msg1 | Mnemonic::Sha256msg2 |
        Mnemonic::Sha256rnds2 | Mnemonic::Vaesdec | Mnemonic::Vaesdeclast | Mnemonic::Vaesenc |
        Mnemonic::Vaesenclast | Mnemonic::Vaesimc | Mnemonic::Vaeskeygenassist |
        Mnemonic::Vgf2p8affineinvqb | Mnemonic::Vgf2p8affineqb | Mnemonic::Vgf2p8mulb |
        Mnemonic::Vpclmulqdq | Mnemonic::Xcryptcbc | Mnemonic::Xcryptcfb |
        Mnemonic::Xcryptctr | Mnemonic::Xcryptecb | Mnemonic::Xcryptofb | Mnemonic::Xsha1 |
        Mnemonic::Xsha256 | Mnemonic::Xstore | Mnemonic::Aesencwide128kl |
        Mnemonic::Aesdecwide128kl | Mnemonic::Aesencwide256kl | Mnemonic::Aesdecwide256kl |
        Mnemonic::Loadiwkey | Mnemonic::Aesenc128kl | Mnemonic::Aesdec128kl |
        Mnemonic::Aesenc256kl | Mnemonic::Aesdec256kl | Mnemonic::Encodekey128 |
        Mnemonic::Encodekey256 | Mnemonic::Ccs_hash | Mnemonic::Ccs_encrypt |
        Mnemonic::Xsha512 | Mnemonic::Xstore_alt | Mnemonic::Xsha512_alt |
        Mnemonic::Vsha512msg1 | Mnemonic::Vsha512msg2 | Mnemonic::Vsha512rnds2 |
        Mnemonic::Vsm3msg1 | Mnemonic::Vsm3msg2 | Mnemonic::Vsm3rnds2 | Mnemonic::Vsm4key4 |
        Mnemonic::Vsm4rnds4 => OpClass::Crypto,

        // --- 13 system (207 mnemonics) ---
        Mnemonic::Arpl | Mnemonic::Bound | Mnemonic::Cl1invmb | Mnemonic::Clac |
        Mnemonic::Clc | Mnemonic::Cld | Mnemonic::Cldemote | Mnemonic::Clflush |
        Mnemonic::Clflushopt | Mnemonic::Clgi | Mnemonic::Cli | Mnemonic::Clrssbsy |
        Mnemonic::Clts | Mnemonic::Clwb | Mnemonic::Clzero | Mnemonic::Cmc | Mnemonic::Cpuid |
        Mnemonic::Encls | Mnemonic::Enclu | Mnemonic::Enclv | Mnemonic::Enqcmd |
        Mnemonic::Enqcmds | Mnemonic::Fxrstor | Mnemonic::Fxrstor64 | Mnemonic::Fxsave |
        Mnemonic::Fxsave64 | Mnemonic::Getsec | Mnemonic::Hlt | Mnemonic::In |
        Mnemonic::Incsspd | Mnemonic::Incsspq | Mnemonic::Insb | Mnemonic::Insd |
        Mnemonic::Insw | Mnemonic::Int | Mnemonic::Int1 | Mnemonic::Into | Mnemonic::Invd |
        Mnemonic::Invept | Mnemonic::Invlpg | Mnemonic::Invlpga | Mnemonic::Invpcid |
        Mnemonic::Invvpid | Mnemonic::Lar | Mnemonic::Ldmxcsr | Mnemonic::Lfence |
        Mnemonic::Lgdt | Mnemonic::Lidt | Mnemonic::Lldt | Mnemonic::Llwpcb | Mnemonic::Lmsw |
        Mnemonic::Loadall | Mnemonic::Lsl | Mnemonic::Ltr | Mnemonic::Lwpins |
        Mnemonic::Lwpval | Mnemonic::Mcommit | Mnemonic::Mfence | Mnemonic::Monitor |
        Mnemonic::Monitorx | Mnemonic::Mwait | Mnemonic::Mwaitx | Mnemonic::Out |
        Mnemonic::Outsb | Mnemonic::Outsd | Mnemonic::Outsw | Mnemonic::Pcommit |
        Mnemonic::Pconfig | Mnemonic::Prefetch | Mnemonic::Prefetchnta | Mnemonic::Prefetcht0 |
        Mnemonic::Prefetcht1 | Mnemonic::Prefetcht2 | Mnemonic::Prefetchw |
        Mnemonic::Prefetchwt1 | Mnemonic::Ptwrite | Mnemonic::Rdfsbase | Mnemonic::Rdgsbase |
        Mnemonic::Rdmsr | Mnemonic::Rdpid | Mnemonic::Rdpkru | Mnemonic::Rdpmc |
        Mnemonic::Rdpru | Mnemonic::Rdrand | Mnemonic::Rdseed | Mnemonic::Rdsspd |
        Mnemonic::Rdsspq | Mnemonic::Rdtsc | Mnemonic::Rdtscp | Mnemonic::Rsm |
        Mnemonic::Rstorssp | Mnemonic::Saveprevssp | Mnemonic::Setssbsy | Mnemonic::Sfence |
        Mnemonic::Sgdt | Mnemonic::Sidt | Mnemonic::Skinit | Mnemonic::Sldt |
        Mnemonic::Slwpcb | Mnemonic::Smsw | Mnemonic::Stac | Mnemonic::Stc | Mnemonic::Std |
        Mnemonic::Stgi | Mnemonic::Sti | Mnemonic::Stmxcsr | Mnemonic::Str | Mnemonic::Swapgs |
        Mnemonic::Syscall | Mnemonic::Sysenter | Mnemonic::Tpause | Mnemonic::Umonitor |
        Mnemonic::Umwait | Mnemonic::Verr | Mnemonic::Verw | Mnemonic::Vldmxcsr |
        Mnemonic::Vmcall | Mnemonic::Vmclear | Mnemonic::Vmfunc | Mnemonic::Vmlaunch |
        Mnemonic::Vmload | Mnemonic::Vmmcall | Mnemonic::Vmptrld | Mnemonic::Vmptrst |
        Mnemonic::Vmread | Mnemonic::Vmresume | Mnemonic::Vmrun | Mnemonic::Vmsave |
        Mnemonic::Vmwrite | Mnemonic::Vmxoff | Mnemonic::Vmxon | Mnemonic::Vstmxcsr |
        Mnemonic::Wbinvd | Mnemonic::Wbnoinvd | Mnemonic::Wrfsbase | Mnemonic::Wrgsbase |
        Mnemonic::Wrmsr | Mnemonic::Wrpkru | Mnemonic::Wrssd | Mnemonic::Wrssq |
        Mnemonic::Wrussd | Mnemonic::Wrussq | Mnemonic::Xgetbv | Mnemonic::Xrstor |
        Mnemonic::Xrstor64 | Mnemonic::Xrstors | Mnemonic::Xrstors64 | Mnemonic::Xsave |
        Mnemonic::Xsave64 | Mnemonic::Xsavec | Mnemonic::Xsavec64 | Mnemonic::Xsaveopt |
        Mnemonic::Xsaveopt64 | Mnemonic::Xsaves | Mnemonic::Xsaves64 | Mnemonic::Xsetbv |
        Mnemonic::Rmpadjust | Mnemonic::Rmpupdate | Mnemonic::Psmash | Mnemonic::Pvalidate |
        Mnemonic::Serialize | Mnemonic::Xsusldtrk | Mnemonic::Xresldtrk | Mnemonic::Invlpgb |
        Mnemonic::Tlbsync | Mnemonic::Vmgexit | Mnemonic::Getsecq | Mnemonic::Rdshr |
        Mnemonic::Wrshr | Mnemonic::Smint | Mnemonic::Dmint | Mnemonic::Rdm | Mnemonic::Svdc |
        Mnemonic::Rsdc | Mnemonic::Svldt | Mnemonic::Rsldt | Mnemonic::Svts | Mnemonic::Rsts |
        Mnemonic::Bb0_reset | Mnemonic::Bb1_reset | Mnemonic::Cpu_write | Mnemonic::Cpu_read |
        Mnemonic::Altinst | Mnemonic::Undoc | Mnemonic::Tdcall | Mnemonic::Seamops |
        Mnemonic::Seamcall | Mnemonic::Testui | Mnemonic::Clui | Mnemonic::Stui |
        Mnemonic::Senduipi | Mnemonic::Hreset | Mnemonic::Lkgs | Mnemonic::Storeall |
        Mnemonic::Rdudbg | Mnemonic::Wrudbg | Mnemonic::Clevict0 | Mnemonic::Clevict1 |
        Mnemonic::Delay | Mnemonic::Spflt | Mnemonic::Prefetchit0 | Mnemonic::Prefetchit1 |
        Mnemonic::Rdmsrlist | Mnemonic::Rmpquery | Mnemonic::Wrmsrlist | Mnemonic::Wrmsrns |
        Mnemonic::Pbndkb => OpClass::System,

        // --- 14 nop (11 mnemonics) ---
        Mnemonic::Endbr32 | Mnemonic::Endbr64 | Mnemonic::Fnop | Mnemonic::Nop |
        Mnemonic::Pause | Mnemonic::Reservednop | Mnemonic::Ud0 | Mnemonic::Ud1 |
        Mnemonic::Ud2 | Mnemonic::Wait | Mnemonic::Int3 => OpClass::Nop,

        // --- 15 other (30 mnemonics) ---
        Mnemonic::INVALID | Mnemonic::Bndcl | Mnemonic::Bndcn | Mnemonic::Bndcu |
        Mnemonic::Bndldx | Mnemonic::Bndmk | Mnemonic::Bndmov | Mnemonic::Bndstx |
        Mnemonic::Db | Mnemonic::Dd | Mnemonic::Dq | Mnemonic::Dw | Mnemonic::Emms |
        Mnemonic::Femms | Mnemonic::Ibts | Mnemonic::Vzeroall | Mnemonic::Vzeroupper |
        Mnemonic::Xabort | Mnemonic::Xbegin | Mnemonic::Xbts | Mnemonic::Xend |
        Mnemonic::Xtest | Mnemonic::Ldtilecfg | Mnemonic::Tilerelease | Mnemonic::Sttilecfg |
        Mnemonic::Tilezero | Mnemonic::Tileloaddt1 | Mnemonic::Tilestored |
        Mnemonic::Tileloadd | Mnemonic::Zero_bytes => OpClass::Other,

        _ => return None,
    })
}
