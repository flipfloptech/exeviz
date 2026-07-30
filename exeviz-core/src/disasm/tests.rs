//! Decoder unit tests (§11.8).
//!
//! Instruction boundaries are checked against hand-assembled bytes whose
//! lengths are known independently (`objdump -d` on the same bytes agrees;
//! the byte strings are commented with the disassembly they came from), and
//! the window rules are checked against the two ways a decode can leave it.

use super::*;

fn decode_all(bitness: Bitness, bytes: &[u8], base_va: u64) -> Vec<Insn> {
    let mut decoder = Decoder::new(bitness, bytes, base_va);
    let mut out = Vec::new();
    let mut va = base_va;
    while decoder.contains(va) {
        let insn = decoder.decode(va).expect("inside the window");
        va = insn.end_va().expect("no overflow in a test");
        out.push(insn);
    }
    out
}

/// A real prologue, decoded byte-exactly:
///
/// ```text
/// f3 0f 1e fa             endbr64
/// 55                      push   rbp
/// 48 89 e5                mov    rbp,rsp
/// e8 10 00 00 00          call   0x401025
/// 31 c0                   xor    eax,eax
/// 5d                      pop    rbp
/// c3                      ret
/// ```
#[test]
fn lengths_and_flow_match_the_disassembly() {
    let bytes = [
        0xf3, 0x0f, 0x1e, 0xfa, 0x55, 0x48, 0x89, 0xe5, 0xe8, 0x10, 0x00, 0x00, 0x00, 0x31, 0xc0,
        0x5d, 0xc3,
    ];
    let insns = decode_all(Bitness::Bits64, &bytes, 0x40_1010);
    let lengths: Vec<u32> = insns.iter().map(|i| i.len).collect();
    assert_eq!(lengths, [4, 1, 3, 5, 2, 1, 1]);
    let flows: Vec<Flow> = insns.iter().map(|i| i.flow).collect();
    assert_eq!(
        flows,
        [
            Flow::Sequential,
            Flow::Sequential,
            Flow::Sequential,
            Flow::Call,
            Flow::Sequential,
            Flow::Sequential,
            Flow::Return,
        ]
    );
    // call rel32: 0x40_1010 + 8 (offset of the call) + 5 (its length) + 0x10.
    assert_eq!(insns[3].target, Some(0x40_1010 + 8 + 5 + 0x10));
    assert!(insns[3].flow.falls_through());
    assert!(!insns[6].flow.falls_through());
    assert!(insns[6].flow.ends_block());
    assert!(!insns[3].flow.ends_block(), "a call does not end a block");
}

/// `jmp QWORD PTR [rip+0x2f2a]` — the PLT/IAT shape, whose slot address is
/// what resolves a thunk to its import (§4.4.2).
#[test]
fn rip_relative_indirect_jumps_name_their_slot() {
    let bytes = [0xff, 0x25, 0x2a, 0x2f, 0x00, 0x00];
    let insns = decode_all(Bitness::Bits64, &bytes, 0x1020);
    assert_eq!(insns.len(), 1);
    assert_eq!(insns[0].flow, Flow::IndirectJump);
    assert_eq!(insns[0].indirect_slot, Some(0x1020 + 6 + 0x2f2a));
    assert_eq!(insns[0].target, None);
}

/// The 32-bit forms: absolute `jmp [0x804a00c]` names a slot, GOT-relative
/// `jmp [ebx+0x10]` does not — the register's value is not a static fact.
#[test]
fn thirty_two_bit_indirect_forms() {
    let absolute = decode_all(
        Bitness::Bits32,
        &[0xff, 0x25, 0x0c, 0xa0, 0x04, 0x08],
        0x8048400,
    );
    assert_eq!(absolute[0].indirect_slot, Some(0x804_a00c));
    let got_relative = decode_all(
        Bitness::Bits32,
        &[0xff, 0xa3, 0x10, 0x00, 0x00, 0x00],
        0x8048400,
    );
    assert_eq!(got_relative[0].flow, Flow::IndirectJump);
    assert_eq!(got_relative[0].indirect_slot, None);
}

/// An instruction that would cross the end of the window is invalid, not
/// short, and not a read of the next section's bytes (§9.6).
#[test]
fn a_truncated_instruction_does_not_leave_the_window() {
    // `e8 10 00` is the first three bytes of a five-byte call.
    let insns = decode_all(Bitness::Bits64, &[0x90, 0xe8, 0x10, 0x00], 0x2000);
    assert_eq!(insns[0].flow, Flow::Sequential, "the nop decodes");
    assert_eq!(insns[1].flow, Flow::Invalid);
    assert_eq!(insns[1].len, 1, "an invalid instruction still advances");
}

/// Undecodable bytes end the block and cost one byte, deterministically —
/// never a panic, never a zero-length step that would spin (§9.4, §9.6).
#[test]
fn hostile_bytes_decode_to_invalid_without_panicking() {
    let hostile = [
        0xff, 0xff, 0xff, 0xff, 0x0f, 0x0b, 0xcc, 0x64, 0x65, 0x66, 0x67, 0xf0,
    ];
    let insns = decode_all(Bitness::Bits64, &hostile, 0);
    assert!(!insns.is_empty());
    assert!(insns
        .iter()
        .all(|i| i.len >= 1 && i.len <= MAX_INSTRUCTION_LEN));
    assert!(
        insns.iter().any(|i| i.flow == Flow::Invalid),
        "`ff ff` is not an instruction"
    );
    // The two trap forms, each decoded where it starts: `0f 0b` is ud2 (an
    // exception) and `cc` is int3 (an interrupt). Both end a block.
    let mut decoder = Decoder::new(Bitness::Bits64, &hostile, 0);
    assert_eq!(decoder.decode(4).expect("ud2").flow, Flow::Trap);
    assert_eq!(decoder.decode(6).expect("int3").flow, Flow::Trap);
}

/// Every byte string in the fuzz-shaped sweep decodes to *something* with a
/// length in 1..=15, at every alignment, in both bitnesses. This is the
/// property the whole descent rests on: a decoder that returned 0 would spin,
/// and one that returned 16 would desynchronize the texture spans.
#[test]
fn every_byte_window_decodes_to_a_bounded_length() {
    let mut bytes = Vec::new();
    // A deterministic byte soup: every value, every pair, no entropy source.
    for a in 0..=255u8 {
        bytes.push(a);
        bytes.push(a.wrapping_mul(31).wrapping_add(7));
    }
    for bitness in [Bitness::Bits32, Bitness::Bits64] {
        let mut decoder = Decoder::new(bitness, &bytes, 0x1_0000);
        for offset in 0..bytes.len() as u64 {
            let insn = decoder.decode(0x1_0000 + offset).expect("inside");
            assert!(
                insn.len >= 1 && insn.len <= MAX_INSTRUCTION_LEN,
                "length {} at {offset}",
                insn.len
            );
        }
        assert_eq!(decoder.decode(0x1_0000 + bytes.len() as u64), None);
        assert_eq!(decoder.decode(0), None);
    }
}

#[test]
fn bitness_follows_the_container_arch() {
    assert_eq!(
        Bitness::for_arch(&ContainerArch::X86_64),
        Some(Bitness::Bits64)
    );
    assert_eq!(
        Bitness::for_arch(&ContainerArch::X86),
        Some(Bitness::Bits32)
    );
    assert_eq!(
        Bitness::for_arch(&ContainerArch::Other("Aarch64".to_owned())),
        None
    );
}

/// `int n` returns; `int3`, `int1` and `ud2` do not.
///
/// `int $0x80` is the syscall mechanism of every 32-bit Linux binary — one of
/// the two ISAs Tier 2 covers — and classifying it as a block end truncated
/// every function at its first syscall. Its siblings genuinely name no
/// successor, and `int3` is also the byte functions are padded with, so
/// getting the distinction wrong in the other direction would run descent
/// through the padding into the next function.
#[test]
fn int_n_falls_through_but_int3_does_not() {
    for bitness in [Bitness::Bits32, Bitness::Bits64] {
        let mut decoder = Decoder::new(bitness, &[0xcd, 0x80, 0xcc, 0xf1, 0x0f, 0x0b], 0x1000);
        let int80 = decoder.decode(0x1000).expect("int 0x80");
        assert_eq!(int80.len, 2);
        assert_eq!(int80.flow, Flow::Sequential, "{bitness:?}: int n returns");
        assert!(int80.flow.falls_through());
        assert!(!int80.flow.ends_block());

        let int3 = decoder.decode(0x1002).expect("int3");
        assert_eq!(int3.flow, Flow::Trap, "{bitness:?}: int3 is a breakpoint");
        let int1 = decoder.decode(0x1003).expect("int1");
        assert_eq!(int1.flow, Flow::Trap);
        let ud2 = decoder.decode(0x1004).expect("ud2");
        assert_eq!(ud2.flow, Flow::Trap);
    }
}

/// `hlt` names no successor, although `iced-x86` reports it as
/// `FlowControl::Next` (verified against the pinned 1.21: `hlt → Next`,
/// `ud0`/`ud1`/`ud2 → Exception`, `int1`/`int3 → Interrupt`).
///
/// This is the correction `Decoder::summarize` makes, and it is pinned in both
/// directions: `hlt` is a `Trap`, and the instruction that follows it is
/// reachable only through the decoder, never through a fall-through edge. A
/// regression here would give every `_start` a CFG edge that does not exist
/// and let descent claim the alignment padding after the `hlt`.
#[test]
fn hlt_names_no_successor() {
    for bitness in [Bitness::Bits32, Bitness::Bits64] {
        // hlt ; nop ; ret
        let mut decoder = Decoder::new(bitness, &[0xf4, 0x90, 0xc3], 0x1000);
        let hlt = decoder.decode(0x1000).expect("hlt");
        assert_eq!(hlt.len, 1);
        assert_eq!(hlt.flow, Flow::Trap, "{bitness:?}: hlt halts");
        assert!(!hlt.flow.falls_through());
        assert!(hlt.flow.ends_block());
        // The bytes after it still decode — the claim is about control flow,
        // not about the decoder giving up.
        assert_eq!(decoder.decode(0x1001).expect("nop").flow, Flow::Sequential);
    }
}

/// The 64-bit `syscall` instruction was never affected — `iced-x86` reports it
/// as a call, which falls through — but it is the other half of the same
/// question, so it is pinned here too.
#[test]
fn syscall_falls_through() {
    let mut decoder = Decoder::new(Bitness::Bits64, &[0x0f, 0x05], 0x1000);
    let insn = decoder.decode(0x1000).expect("syscall");
    assert!(insn.flow.falls_through());
}
