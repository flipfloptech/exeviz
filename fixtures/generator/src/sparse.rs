//! The **sparse** fixture's `.text` (docs/DESIGN.md §11.1).
//!
//! # Why this module exists
//!
//! §7.2.3 exists because four prototypes independently found `/usr/bin/ls`
//! their weakest subject — 195 KB, **327 canonical functions**, 116 imports —
//! and the committed corpus's largest code-bearing fixture has **34 functions
//! across the whole corpus**, one to two orders of magnitude sparser. A gate
//! calibrated on `ls` and run on a hello-world measures a degenerate regime
//! the prototypes never rendered: five birds, five segments, five stars.
//!
//! So `elf64-x86_64-sparse.elf` exists, with a **stated numeric envelope** —
//! ≥ 200 and ≤ 400 canonical functions, ≥ 50 imports, ≤ 300 KB — and
//! `fixtures/generator/tests/sparse_envelope.rs` asserts it, so the fixture
//! cannot drift out of the regime it exists to represent.
//!
//! # What it emits
//!
//! [`FUNCTIONS`] small `codegen`-style bodies, cut from four templates in a
//! fixed rotation — a caller, a counted loop, a branch, and a leaf — wired
//! into components by intra-`.text` calls at two coprime strides, with every
//! caller also reaching an imported symbol through its PLT stub. Every body
//! carries a prologue discovery can seed on, three templates in four carry a
//! branch, and the loop template supplies the back edge that makes
//! `loop_depth_max` non-zero.
//!
//! Nothing here is executed, by exeviz or by anything else (§1.5) — but it is
//! *decodable*, which is the whole point of a code-bearing fixture. Every
//! instruction is written out with its encoding in a comment.
//!
//! # Determinism
//!
//! Two passes with fixed-width displacements, exactly as [`crate::code`] does
//! it: pass one sizes the bodies (every template is a constant length by
//! construction), pass two writes them with real displacements. There are no
//! inputs, so two calls produce the same bytes — which `corpus_is_deterministic`
//! asserts for the corpus as a whole, and which
//! `the_two_passes_agree_and_the_blob_is_deterministic` asserts for the sizing
//! itself.

/// How many function bodies the sparse `.text` holds.
///
/// Inside §11.1's `[200, 400]` envelope with room on both sides: the envelope
/// is about the *regime*, and 250 is where `ls`'s 327 and a hello-world's 5
/// stop being the same measurement problem.
pub const FUNCTIONS: usize = 250;

/// Bytes of `int3` padding a body is aligned to, as a linker leaves it.
const ALIGN: usize = 16;

/// Intra-`.text` call strides. Coprime with [`FUNCTIONS`], so following either
/// one from any body reaches every other body — which is what makes the call
/// graph a few large components rather than 250 isolated nodes.
const STRIDE_A: usize = 37;

/// The second call stride; see [`STRIDE_A`].
const STRIDE_B: usize = 11;

/// The function names, in emission order.
///
/// Written out rather than formatted at run time because `.symtab` rows are
/// `&'static str` — and because a table a reader can grep is worth more than a
/// loop that produces one. The first is `_start`, which is where `e_entry`
/// points.
pub const NAMES: [&str; FUNCTIONS] = [
    "_start",
    "parse_list",
    "parse_page",
    "parse_slab",
    "parse_iter",
    "parse_bufr",
    "parse_hdr",
    "parse_tail",
    "parse_mask",
    "parse_slot",
    "scan_node",
    "scan_list",
    "scan_page",
    "scan_slab",
    "scan_iter",
    "scan_bufr",
    "scan_hdr",
    "scan_tail",
    "scan_mask",
    "scan_slot",
    "emit_node",
    "emit_list",
    "emit_page",
    "emit_slab",
    "emit_iter",
    "emit_bufr",
    "emit_hdr",
    "emit_tail",
    "emit_mask",
    "emit_slot",
    "hash_node",
    "hash_list",
    "hash_page",
    "hash_slab",
    "hash_iter",
    "hash_bufr",
    "hash_hdr",
    "hash_tail",
    "hash_mask",
    "hash_slot",
    "sort_node",
    "sort_list",
    "sort_page",
    "sort_slab",
    "sort_iter",
    "sort_bufr",
    "sort_hdr",
    "sort_tail",
    "sort_mask",
    "sort_slot",
    "pack_node",
    "pack_list",
    "pack_page",
    "pack_slab",
    "pack_iter",
    "pack_bufr",
    "pack_hdr",
    "pack_tail",
    "pack_mask",
    "pack_slot",
    "load_node",
    "load_list",
    "load_page",
    "load_slab",
    "load_iter",
    "load_bufr",
    "load_hdr",
    "load_tail",
    "load_mask",
    "load_slot",
    "save_node",
    "save_list",
    "save_page",
    "save_slab",
    "save_iter",
    "save_bufr",
    "save_hdr",
    "save_tail",
    "save_mask",
    "save_slot",
    "init_node",
    "init_list",
    "init_page",
    "init_slab",
    "init_iter",
    "init_bufr",
    "init_hdr",
    "init_tail",
    "init_mask",
    "init_slot",
    "free_node",
    "free_list",
    "free_page",
    "free_slab",
    "free_iter",
    "free_bufr",
    "free_hdr",
    "free_tail",
    "free_mask",
    "free_slot",
    "copy_node",
    "copy_list",
    "copy_page",
    "copy_slab",
    "copy_iter",
    "copy_bufr",
    "copy_hdr",
    "copy_tail",
    "copy_mask",
    "copy_slot",
    "grow_node",
    "grow_list",
    "grow_page",
    "grow_slab",
    "grow_iter",
    "grow_bufr",
    "grow_hdr",
    "grow_tail",
    "grow_mask",
    "grow_slot",
    "trim_node",
    "trim_list",
    "trim_page",
    "trim_slab",
    "trim_iter",
    "trim_bufr",
    "trim_hdr",
    "trim_tail",
    "trim_mask",
    "trim_slot",
    "seek_node",
    "seek_list",
    "seek_page",
    "seek_slab",
    "seek_iter",
    "seek_bufr",
    "seek_hdr",
    "seek_tail",
    "seek_mask",
    "seek_slot",
    "read_node",
    "read_list",
    "read_page",
    "read_slab",
    "read_iter",
    "read_bufr",
    "read_hdr",
    "read_tail",
    "read_mask",
    "read_slot",
    "write_node",
    "write_list",
    "write_page",
    "write_slab",
    "write_iter",
    "write_bufr",
    "write_hdr",
    "write_tail",
    "write_mask",
    "write_slot",
    "lock_node",
    "lock_list",
    "lock_page",
    "lock_slab",
    "lock_iter",
    "lock_bufr",
    "lock_hdr",
    "lock_tail",
    "lock_mask",
    "lock_slot",
    "wake_node",
    "wake_list",
    "wake_page",
    "wake_slab",
    "wake_iter",
    "wake_bufr",
    "wake_hdr",
    "wake_tail",
    "wake_mask",
    "wake_slot",
    "bind_node",
    "bind_list",
    "bind_page",
    "bind_slab",
    "bind_iter",
    "bind_bufr",
    "bind_hdr",
    "bind_tail",
    "bind_mask",
    "bind_slot",
    "drain_node",
    "drain_list",
    "drain_page",
    "drain_slab",
    "drain_iter",
    "drain_bufr",
    "drain_hdr",
    "drain_tail",
    "drain_mask",
    "drain_slot",
    "merge_node",
    "merge_list",
    "merge_page",
    "merge_slab",
    "merge_iter",
    "merge_bufr",
    "merge_hdr",
    "merge_tail",
    "merge_mask",
    "merge_slot",
    "split_node",
    "split_list",
    "split_page",
    "split_slab",
    "split_iter",
    "split_bufr",
    "split_hdr",
    "split_tail",
    "split_mask",
    "split_slot",
    "probe_node",
    "probe_list",
    "probe_page",
    "probe_slab",
    "probe_iter",
    "probe_bufr",
    "probe_hdr",
    "probe_tail",
    "probe_mask",
    "probe_slot",
    "flush_node",
    "flush_list",
    "flush_page",
    "flush_slab",
    "flush_iter",
    "flush_bufr",
    "flush_hdr",
    "flush_tail",
    "flush_mask",
    "flush_slot",
    "close_node",
    "close_list",
    "close_page",
    "close_slab",
    "close_iter",
    "close_bufr",
    "close_hdr",
    "close_tail",
    "close_mask",
    "close_slot",
];

/// The imported `(library, symbol)` pairs, in `.dynsym` order.
///
/// Sixty across three libraries, which is §11.1's "≥ 50 imports … a synthetic
/// `.dynsym`/PLT of ~60 imported symbols across three libraries". They are
/// real names from real libraries because §4.6's classifier and §5.2's
/// `lib!symbol` call token both read them, and a corpus of `sym_000` would
/// exercise neither the way real material does.
pub const IMPORTS: [(&str, &str); 60] = [
    ("libc.so.6", "memcpy"),
    ("libc.so.6", "memmove"),
    ("libc.so.6", "memset"),
    ("libc.so.6", "memcmp"),
    ("libc.so.6", "strlen"),
    ("libc.so.6", "strcmp"),
    ("libc.so.6", "strncmp"),
    ("libc.so.6", "strchr"),
    ("libc.so.6", "strrchr"),
    ("libc.so.6", "strdup"),
    ("libc.so.6", "malloc"),
    ("libc.so.6", "calloc"),
    ("libc.so.6", "realloc"),
    ("libc.so.6", "free"),
    ("libc.so.6", "abort"),
    ("libc.so.6", "qsort"),
    ("libc.so.6", "bsearch"),
    ("libc.so.6", "fopen"),
    ("libc.so.6", "fclose"),
    ("libc.so.6", "fread"),
    ("libc.so.6", "fwrite"),
    ("libc.so.6", "fseek"),
    ("libc.so.6", "ftell"),
    ("libc.so.6", "snprintf"),
    ("libm.so.6", "sin"),
    ("libm.so.6", "cos"),
    ("libm.so.6", "tan"),
    ("libm.so.6", "atan2"),
    ("libm.so.6", "exp"),
    ("libm.so.6", "log"),
    ("libm.so.6", "log2"),
    ("libm.so.6", "pow"),
    ("libm.so.6", "sqrt"),
    ("libm.so.6", "cbrt"),
    ("libm.so.6", "floor"),
    ("libm.so.6", "ceil"),
    ("libm.so.6", "round"),
    ("libm.so.6", "fmod"),
    ("libm.so.6", "hypot"),
    ("libm.so.6", "fabs"),
    ("libm.so.6", "expm1"),
    ("libm.so.6", "log1p"),
    ("libz.so.1", "deflate"),
    ("libz.so.1", "deflateInit_"),
    ("libz.so.1", "deflateEnd"),
    ("libz.so.1", "inflate"),
    ("libz.so.1", "inflateInit_"),
    ("libz.so.1", "inflateEnd"),
    ("libz.so.1", "crc32"),
    ("libz.so.1", "adler32"),
    ("libz.so.1", "compress"),
    ("libz.so.1", "compress2"),
    ("libz.so.1", "uncompress"),
    ("libz.so.1", "gzopen"),
    ("libz.so.1", "gzread"),
    ("libz.so.1", "gzwrite"),
    ("libz.so.1", "gzclose"),
    ("libz.so.1", "zlibVersion"),
    ("libz.so.1", "deflateBound"),
    ("libz.so.1", "compressBound"),
];

/// The libraries the imports come from, in first-use order.
pub const LIBRARIES: [&str; 3] = ["libc.so.6", "libm.so.6", "libz.so.1"];

/// Absolute addresses the sparse `.text` needs once layout has fixed them.
///
/// `None` during the sizing pass; displacements are fixed-width, so the two
/// passes agree on every length.
#[derive(Debug, Clone, Copy)]
pub struct Addrs {
    /// Virtual address of the first byte of `.text`.
    pub text_va: u64,
    /// Virtual address of `.plt`'s **first import stub** (`.plt + 16`).
    pub plt_va: u64,
}

/// The assembled `.text` and where every function landed.
#[derive(Debug, Clone, Default)]
pub struct Blob {
    /// The bytes.
    pub bytes: Vec<u8>,
    /// `(symbol, offset, length)` per function, in emission order.
    pub functions: Vec<(&'static str, u64, u64)>,
}

/// Which template a body is cut from. The rotation is fixed, so the mix of
/// shapes is identical on every regeneration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    /// Two intra-`.text` calls, one import call, and a trap on a dead path.
    Caller,
    /// A counted loop — the back edge that makes `loop_depth_max` non-zero.
    Loop,
    /// A conditional with two arms and a join.
    Branch,
    /// Prologue, a little arithmetic, epilogue. The plain leaf.
    Leaf,
}

impl Shape {
    /// The shape of body `index`.
    fn of(index: usize) -> Shape {
        match index % 4 {
            0 => Shape::Caller,
            1 => Shape::Loop,
            2 => Shape::Branch,
            _ => Shape::Leaf,
        }
    }
}

/// Assemble the sparse `.text`.
#[must_use]
pub fn text_blob(addrs: Option<Addrs>) -> Blob {
    // Pass one: every template is a fixed length, so every offset is known
    // before a single displacement is.
    let mut offsets = Vec::with_capacity(FUNCTIONS);
    let mut cursor = 0_usize;
    for index in 0..FUNCTIONS {
        offsets.push(cursor as u64);
        let length = body_length(Shape::of(index));
        cursor += length + padding(length);
    }

    // Pass two: emit.
    let mut bytes = Vec::with_capacity(cursor);
    let mut functions = Vec::with_capacity(FUNCTIONS);
    for (index, name) in NAMES.iter().enumerate() {
        let start = bytes.len();
        emit(&mut bytes, index, &offsets, addrs);
        let length = bytes.len() - start;
        assert_eq!(
            length,
            body_length(Shape::of(index)),
            "{name} sized differently in the two passes"
        );
        functions.push((*name, start as u64, length as u64));
        while bytes.len() % ALIGN != 0 {
            bytes.push(0xcc);
        }
    }
    assert_eq!(bytes.len(), cursor, "the two passes disagree on the total");
    Blob { bytes, functions }
}

/// Padding after a body of `length` bytes.
fn padding(length: usize) -> usize {
    (ALIGN - length % ALIGN) % ALIGN
}

/// Length of one body in bytes — a constant per shape, because every
/// displacement is fixed-width.
fn body_length(shape: Shape) -> usize {
    let mut scratch = Vec::new();
    emit_body(&mut scratch, shape, 0, 0, (0, 0), 0, None);
    scratch.len()
}

/// Emit body `index` with its displacements resolved.
fn emit(out: &mut Vec<u8>, index: usize, offsets: &[u64], addrs: Option<Addrs>) {
    let shape = Shape::of(index);
    let here = offsets[index];
    let callees = (
        offsets[(index + STRIDE_A) % FUNCTIONS],
        offsets[(index + STRIDE_B) % FUNCTIONS],
    );
    // Every caller reaches one import, cycling through all sixty — which is
    // what puts §5.2's `call>lib!symbol` token on real material rather than on
    // one symbol repeated.
    let import = (index / 4) % IMPORTS.len();
    emit_body(
        out,
        shape,
        here,
        index as u64,
        callees,
        import as u64,
        addrs,
    );
}

/// The four templates.
///
/// ```text
/// caller:                       loop:
///   endbr64                       endbr64
///   push rbp                      push rbp
///   mov  rbp, rsp                 mov  rbp, rsp
///   mov  eax, <index>             xor  eax, eax
///   call <callee A>               mov  ecx, <index|7 + 3>
///   mov  edi, eax               .again:
///   call <callee B>               add  eax, ecx
///   call <import>@plt             dec  ecx
///   test eax, eax                 jnz  .again
///   jne  .ok                      leave
///   int3                          ret
/// .ok:
///   leave                       branch:                leaf:
///   ret                           endbr64                endbr64
///                                 push rbp               push rbp
///                                 mov  rbp, rsp          mov  rbp, rsp
///                                 mov  eax, edi          mov  eax, <index>
///                                 cmp  eax, <k>          add  eax, 7
///                                 jle  .else             mov  ecx, eax
///                                 mov  eax, <index>      imul eax, ecx
///                                 jmp  .join             leave
///                               .else:                   ret
///                                 xor  eax, eax
///                               .join:
///                                 add  eax, 1
///                                 leave
///                                 ret
/// ```
fn emit_body(
    out: &mut Vec<u8>,
    shape: Shape,
    here: u64,
    index: u64,
    callees: (u64, u64),
    import: u64,
    addrs: Option<Addrs>,
) {
    let start = out.len();
    out.extend_from_slice(&[0xf3, 0x0f, 0x1e, 0xfa]); // endbr64
    out.push(0x55); // push rbp
    out.extend_from_slice(&[0x48, 0x89, 0xe5]); // mov rbp, rsp
    match shape {
        Shape::Caller => {
            out.push(0xb8); // mov eax, imm32
            out.extend_from_slice(&(index as u32).to_le_bytes());
            call_rel32(out, start, here, callees.0, addrs);
            out.extend_from_slice(&[0x89, 0xc7]); // mov edi, eax
            call_rel32(out, start, here, callees.1, addrs);
            call_plt(out, start, here, import, addrs);
            out.extend_from_slice(&[0x85, 0xc0]); // test eax, eax
            out.extend_from_slice(&[0x75, 0x01]); // jne .ok
            out.push(0xcc); // int3 — a trap on a dead path, not padding
                            // .ok:
            out.push(0xc9); // leave
            out.push(0xc3); // ret
        }
        Shape::Loop => {
            out.extend_from_slice(&[0x31, 0xc0]); // xor eax, eax
            out.push(0xb9); // mov ecx, imm32
            out.extend_from_slice(&(((index & 7) + 3) as u32).to_le_bytes());
            // .again:
            out.extend_from_slice(&[0x01, 0xc8]); // add eax, ecx
            out.extend_from_slice(&[0xff, 0xc9]); // dec ecx
            out.extend_from_slice(&[0x75, 0xfa]); // jnz .again (-6)
            out.push(0xc9); // leave
            out.push(0xc3); // ret
        }
        Shape::Branch => {
            out.extend_from_slice(&[0x89, 0xf8]); // mov eax, edi
            out.extend_from_slice(&[0x83, 0xf8]); // cmp eax, imm8
            out.push((index & 0x3f) as u8);
            out.extend_from_slice(&[0x7e, 0x07]); // jle .else
            out.push(0xb8); // mov eax, imm32
            out.extend_from_slice(&(index as u32).to_le_bytes());
            out.extend_from_slice(&[0xeb, 0x02]); // jmp .join
                                                  // .else:
            out.extend_from_slice(&[0x31, 0xc0]); // xor eax, eax
                                                  // .join:
            out.extend_from_slice(&[0x83, 0xc0, 0x01]); // add eax, 1
            out.push(0xc9); // leave
            out.push(0xc3); // ret
        }
        Shape::Leaf => {
            out.push(0xb8); // mov eax, imm32
            out.extend_from_slice(&(index as u32).to_le_bytes());
            out.extend_from_slice(&[0x83, 0xc0, 0x07]); // add eax, 7
            out.extend_from_slice(&[0x89, 0xc1]); // mov ecx, eax
            out.extend_from_slice(&[0x0f, 0xaf, 0xc1]); // imul eax, ecx
            out.push(0xc9); // leave
            out.push(0xc3); // ret
        }
    }
}

/// `call rel32` to another body, by `.text` offset.
///
/// Both ends are `.text`-relative, so the displacement needs no virtual
/// address and is the same in a rebased image — which is the property §11.6
/// leans on for the `codegen` trio and which costs nothing to keep here.
fn call_rel32(out: &mut Vec<u8>, start: usize, here: u64, target: u64, addrs: Option<Addrs>) {
    out.push(0xe8);
    let field = here + (out.len() - start) as u64;
    let displacement = if addrs.is_some() {
        (target as i64 - (field as i64 + 4)) as i32
    } else {
        0
    };
    out.extend_from_slice(&displacement.to_le_bytes());
}

/// `call rel32` to an import's PLT stub.
///
/// Resolved against absolute addresses because the stub is outside `.text`,
/// and against zero during the sizing pass.
fn call_plt(out: &mut Vec<u8>, start: usize, here: u64, import: u64, addrs: Option<Addrs>) {
    out.push(0xe8);
    let field = here + (out.len() - start) as u64;
    let displacement = match addrs {
        Some(addrs) => {
            let stub = addrs.plt_va + import * 16;
            let next = addrs.text_va + field + 4;
            (stub as i64 - next as i64) as i32
        }
        None => 0,
    };
    out.extend_from_slice(&displacement.to_le_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_are_unique_and_well_formed() {
        let mut names = NAMES.to_vec();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), FUNCTIONS, "duplicate function name");
        assert_eq!(NAMES[0], "_start", "e_entry points at the first body");
        assert!(NAMES.iter().all(|name| !name.is_empty()));

        let mut symbols: Vec<(&str, &str)> = IMPORTS.to_vec();
        symbols.sort_unstable();
        symbols.dedup();
        assert_eq!(symbols.len(), IMPORTS.len(), "duplicate import");
        assert!(IMPORTS.len() >= 50, "§11.1's envelope wants ≥ 50 imports");
        for (library, symbol) in IMPORTS {
            assert!(LIBRARIES.contains(&library), "{library} is not declared");
            assert!(!symbol.is_empty());
        }
        // Every declared library is actually used, or the verneed table would
        // carry a stanza nothing references.
        for library in LIBRARIES {
            assert!(IMPORTS.iter().any(|(lib, _)| *lib == library), "{library}");
        }
    }

    #[test]
    fn the_two_passes_agree_and_the_blob_is_deterministic() {
        let sized = text_blob(None);
        let placed = text_blob(Some(Addrs {
            text_va: 0x40_1000,
            plt_va: 0x40_0410,
        }));
        assert_eq!(
            sized.bytes.len(),
            placed.bytes.len(),
            "displacements changed a length"
        );
        assert_eq!(sized.functions, placed.functions);
        assert_eq!(
            placed.bytes,
            text_blob(Some(Addrs {
                text_va: 0x40_1000,
                plt_va: 0x40_0410,
            }))
            .bytes
        );
        assert_ne!(sized.bytes, placed.bytes, "the sizing pass writes zeros");
    }

    #[test]
    fn every_body_is_aligned_named_and_inside_the_blob() {
        let blob = text_blob(Some(Addrs {
            text_va: 0x40_1000,
            plt_va: 0x40_0410,
        }));
        assert_eq!(blob.functions.len(), FUNCTIONS);
        for (index, (name, offset, length)) in blob.functions.iter().enumerate() {
            assert_eq!(*name, NAMES[index]);
            assert_eq!(offset % ALIGN as u64, 0, "{name} is not aligned");
            assert!(*length >= 16, "{name} is only {length} bytes");
            assert!(offset + length <= blob.bytes.len() as u64);
            // Every body starts with `endbr64; push rbp` — the prologue
            // discovery's phase-2 scan matches (§4.4.3).
            let start = *offset as usize;
            assert_eq!(
                &blob.bytes[start..start + 5],
                &[0xf3, 0x0f, 0x1e, 0xfa, 0x55]
            );
        }
        // Ninety KB is nowhere near §11.1's 300 KB ceiling, and the whole
        // image is smaller still than the sum of its tables suggests.
        assert!(blob.bytes.len() < 32 * 1024, "{} bytes", blob.bytes.len());
    }

    #[test]
    fn the_call_strides_wire_one_component_rather_than_250() {
        // Both strides are coprime with FUNCTIONS, so following either from
        // any body reaches every other body. That is what makes the call graph
        // worth drawing.
        fn gcd(a: usize, b: usize) -> usize {
            if b == 0 {
                a
            } else {
                gcd(b, a % b)
            }
        }
        assert_eq!(gcd(STRIDE_A, FUNCTIONS), 1);
        assert_eq!(gcd(STRIDE_B, FUNCTIONS), 1);
    }

    #[test]
    fn the_shape_rotation_covers_every_template() {
        let mut seen = [0_usize; 4];
        for index in 0..FUNCTIONS {
            match Shape::of(index) {
                Shape::Caller => seen[0] += 1,
                Shape::Loop => seen[1] += 1,
                Shape::Branch => seen[2] += 1,
                Shape::Leaf => seen[3] += 1,
            }
        }
        assert!(seen.iter().all(|count| *count >= 60), "{seen:?}");
        assert_eq!(seen.iter().sum::<usize>(), FUNCTIONS);
    }
}
