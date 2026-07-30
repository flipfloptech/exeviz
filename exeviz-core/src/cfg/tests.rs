//! CFG-metric unit tests (design §4.5, §11.8).
//!
//! Hand-built images and hand-built graphs, for the reason discovery's suite
//! gives: the committed fixture corpus is six synthetic ELFs of straight-line
//! code, and every property this stage has — a diamond, a loop, a nested
//! loop, irreducible flow, a jump table, a budget refusal — has to be checked
//! on the shape that exhibits it. The corpus goes through
//! `tests/analysis_pipeline.rs`, and the numbers on real material come from
//! dogfooding and from the `objdump` cross-check recorded in the PR summary.
//!
//! The dominator and loop tests state their graphs as edge lists
//! ([`Cfg::from_edges`]) rather than as machine code: block bodies do not
//! affect dominance, and an irreducible CFG is far easier to write down as
//! four edges than to coax a compiler-shaped byte sequence into producing.

use crate::container::{
    ContainerArch, ContainerFormat, ContainerParse, FileRange, ParsedImport, ParsedSection,
    SectionRole, PERM_R, PERM_W, PERM_X,
};
use crate::discovery::{self, Discovered};
use crate::features::{CallTarget, Function, OpClass, WarningCode};

use super::blocks::Cfg;
use super::{dom, run, run_bounded, Budget, CfgMetrics, FunctionMetrics};

/// Where a synthetic image's sections start in the file, past a header.
const FILE_BASE: u64 = 0x200;
/// Where a synthetic image's `.text` is mapped.
const TEXT_VA: u64 = 0x1000;
/// Where a synthetic image's jump table lives.
const TABLE_VA: u64 = 0x2000;

/// A synthetic image, its discovery result, and its CFG metrics.
#[derive(Debug)]
struct Analysis {
    discovered: Discovered,
    metrics: CfgMetrics,
}

impl Analysis {
    /// The metrics of the function whose entry is `va`.
    fn at(&self, va: u64) -> &FunctionMetrics {
        let position = self
            .discovered
            .functions
            .iter()
            .position(|function| function.entry_va == va)
            .unwrap_or_else(|| panic!("no function at {va:#x}"));
        &self.metrics.functions[position]
    }

    fn function_count(&self) -> usize {
        self.discovered.functions.len()
    }
}

/// Builds a one- or two-section image and runs discovery plus §4.5 over it.
#[derive(Debug)]
struct Image {
    data: Vec<u8>,
    parse: ContainerParse,
}

impl Image {
    fn new(code: &[u8]) -> Self {
        let mut data = vec![0u8; usize::try_from(FILE_BASE).expect("fits")];
        data.extend_from_slice(code);
        let parse = ContainerParse {
            format: ContainerFormat::Elf64,
            arch: ContainerArch::X86_64,
            little_endian: true,
            entry_va: TEXT_VA,
            image_base: 0,
            sections: vec![ParsedSection {
                name: ".text".to_owned(),
                role: SectionRole::Code,
                va: TEXT_VA,
                vsize: code.len() as u64,
                file: FileRange {
                    start: FILE_BASE,
                    len: code.len() as u64,
                },
                perms: PERM_R | PERM_X,
                raw_type: 1,
                raw_flags: 0,
            }],
            segments: Vec::new(),
            imports: Vec::new(),
            exports: Vec::new(),
            symbols: Vec::new(),
            relocs: Vec::new(),
            exception_table: None,
            tls_directory: None,
            needed_libraries: Vec::new(),
            header_ranges: Vec::new(),
            has_symbols: false,
            warnings: Vec::new(),
        };
        Image { data, parse }
    }

    fn with_data(mut self, name: &str, va: u64, bytes: &[u8]) -> Self {
        let start = self.data.len() as u64;
        self.data.extend_from_slice(bytes);
        self.parse.sections.push(ParsedSection {
            name: name.to_owned(),
            role: SectionRole::Data,
            va,
            vsize: bytes.len() as u64,
            file: FileRange {
                start,
                len: bytes.len() as u64,
            },
            perms: PERM_R | PERM_W,
            raw_type: 1,
            raw_flags: 0,
        });
        self
    }

    fn import(mut self, library: &str, symbol: &str, slot_va: u64) -> Self {
        self.parse.imports.push(ParsedImport {
            library: library.into(),
            symbol: symbol.to_owned(),
            slot_va: Some(slot_va),
        });
        self
    }

    fn analyze(self) -> Analysis {
        self.analyze_with(Budget::default())
    }

    fn analyze_with(self, budget: Budget) -> Analysis {
        let discovered = discovery::run(&self.parse, &self.data, discovery::Options::default());
        let metrics = run_bounded(&self.parse, &self.data, &discovered, budget);
        Analysis {
            discovered,
            metrics,
        }
    }
}

/// `endbr64; xor eax,eax; ret` — seven bytes, one block.
fn leaf() -> Vec<u8> {
    vec![0xf3, 0x0f, 0x1e, 0xfa, 0x31, 0xc0, 0xc3]
}

// ---------------------------------------------------------------------------
// §4.5.1 — blocks and edges
// ---------------------------------------------------------------------------

/// The floor: a function that never branches is one block with no edges, and
/// §4.5.1's closed form gives it a complexity of 1 — **not** the `0 − 0 + 2`
/// the placeholder this PR removes was written to avoid.
#[test]
fn a_straight_line_function_is_one_block_of_complexity_one() {
    let analysis = Image::new(&leaf()).analyze();
    let metrics = analysis.at(TEXT_VA);
    assert_eq!(metrics.basic_blocks, 1);
    assert_eq!(metrics.cfg_edges, 0);
    assert_eq!(metrics.cyclomatic, 1);
    assert_eq!(metrics.loop_depth_max, 0);
    assert_eq!(metrics.branch_count, 0);
}

/// A diamond: `test; je skip; <then>; skip: ret`.
///
/// Three blocks, three edges, complexity 2 — the number a hand count gives
/// and the one `objdump` gives for the same shape in `/usr/bin/ls`'s `.init`
/// (checked in the PR summary).
#[test]
fn a_conditional_branch_makes_a_three_block_diamond() {
    let mut code = Vec::new();
    code.extend_from_slice(&[0xf3, 0x0f, 0x1e, 0xfa]); // 1000 endbr64
    code.extend_from_slice(&[0x85, 0xc0]); // 1004 test eax,eax
    code.extend_from_slice(&[0x74, 0x02]); // 1006 je +2 -> 100a
    code.extend_from_slice(&[0x31, 0xc0]); // 1008 xor eax,eax
    code.extend_from_slice(&[0xc3]); // 100a ret

    let analysis = Image::new(&code).analyze();
    let metrics = analysis.at(TEXT_VA);
    assert_eq!(metrics.basic_blocks, 3);
    assert_eq!(metrics.cfg_edges, 3);
    assert_eq!(metrics.cyclomatic, 2);
    assert_eq!(metrics.branch_count, 1);
    assert_eq!(metrics.loop_depth_max, 0);
}

/// A call does not end a block (§4.5.1: only branches, no-return calls and
/// returns do), so a function that calls twice in a row is still one block.
///
/// The rule is [`Flow::ends_block`](crate::disasm::Flow::ends_block) — the
/// same predicate discovery uses, which is what keeps the two stages agreeing
/// about what a function contains.
#[test]
fn a_call_does_not_end_a_block() {
    let mut code = Vec::new();
    code.extend_from_slice(&[0xe8, 0x0b, 0x00, 0x00, 0x00]); // 1000 call 1010
    code.extend_from_slice(&[0xe8, 0x06, 0x00, 0x00, 0x00]); // 1005 call 1010
    code.extend_from_slice(&[0xc3]); // 100a ret
    code.resize(0x10, 0xcc);
    code.extend_from_slice(&leaf()); // 1010 callee

    let analysis = Image::new(&code).analyze();
    let metrics = analysis.at(TEXT_VA);
    assert_eq!(metrics.basic_blocks, 1);
    assert_eq!(metrics.cfg_edges, 0);
    assert_eq!(metrics.cyclomatic, 1);
    // … and the two sites folded into one edge with a count of 2 (§4.5.3).
    assert_eq!(analysis.metrics.call_edges.len(), 1);
    assert_eq!(analysis.metrics.call_edges[0].count, 2);
}

/// A branch into the middle of an instruction the function already claimed
/// names no block, and produces no edge rather than a panic or an invented
/// leader (§9.4, §9.6).
#[test]
fn a_branch_into_a_claimed_instruction_names_no_block() {
    let mut code = Vec::new();
    // 1000: movabs rax, imm64 — ten bytes, so 0x1004 is inside it.
    code.extend_from_slice(&[0x48, 0xb8, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88]);
    code.extend_from_slice(&[0x74, 0xf8]); // 100a je -8 → 1004
    code.extend_from_slice(&[0xc3]); // 100c ret

    let analysis = Image::new(&code).analyze();
    let metrics = analysis.at(TEXT_VA);
    assert_eq!(metrics.branch_count, 1);
    // Two blocks — the `je` ends one — and only the fall-through edge, since
    // 0x1004 is not an instruction start.
    assert_eq!(metrics.basic_blocks, 2);
    assert_eq!(metrics.cfg_edges, 1);
    assert_eq!(metrics.loop_depth_max, 0);
}

/// Every claimed instruction is counted exactly once in the opcode mixture
/// and exactly once in the length histogram (§3.5), and lands in the class
/// §14.2 names.
#[test]
fn the_mixture_and_the_histogram_count_every_instruction() {
    let mut code = Vec::new();
    code.extend_from_slice(&[0xf3, 0x0f, 0x1e, 0xfa]); // endbr64  → Nop, 4 bytes
    code.extend_from_slice(&[0x55]); // push rbp        → Stack, 1
    code.extend_from_slice(&[0x48, 0x89, 0xe5]); // mov rbp,rsp    → Mov, 3
    code.extend_from_slice(&[0x83, 0xc0, 0x01]); // add eax,1      → Arith, 3
    code.extend_from_slice(&[0x0f, 0x57, 0xc0]); // xorps xmm0,xmm0 → SimdFp, 3
    code.extend_from_slice(&[0x66, 0x0f, 0xef, 0xc9]); // pxor xmm1,xmm1 → SimdInt, 4
    code.extend_from_slice(&[0x5d]); // pop rbp         → Stack, 1
    code.extend_from_slice(&[0xc3]); // ret             → Ret, 1

    let analysis = Image::new(&code).analyze();
    let metrics = analysis.at(TEXT_VA);
    let mut expected = [0u32; 16];
    expected[OpClass::Nop.index()] = 1;
    expected[OpClass::Stack.index()] = 2;
    expected[OpClass::Mov.index()] = 1;
    expected[OpClass::Arith.index()] = 1;
    expected[OpClass::SimdFp.index()] = 1;
    expected[OpClass::SimdInt.index()] = 1;
    expected[OpClass::Ret.index()] = 1;
    assert_eq!(metrics.opclass_mix, expected);

    let mut lengths = [0u32; 15];
    lengths[0] = 3; // three 1-byte instructions
    lengths[2] = 3; // three 3-byte instructions
    lengths[3] = 2; // two 4-byte instructions
    assert_eq!(metrics.len_hist, lengths);

    // §3.5's whole-binary totals are the sum of the per-function mixtures.
    let mut totals = [0u64; 16];
    for function in &analysis.metrics.functions {
        for (slot, count) in totals.iter_mut().zip(function.opclass_mix.iter()) {
            *slot += u64::from(*count);
        }
    }
    assert_eq!(analysis.metrics.opclass_totals, totals);
}

// ---------------------------------------------------------------------------
// §4.5.1 — jump tables
// ---------------------------------------------------------------------------

/// A switch dispatch: the four case blocks are leaders, and the indirect jump
/// has an edge to each.
///
/// This is the one intra-function edge an instruction does not name, and the
/// targets come across from discovery's §4.4.2 matcher rather than being
/// re-derived here. Without them the case blocks would be unreachable and the
/// function's complexity would read as 2 instead of 6.
#[test]
fn a_jump_table_contributes_one_edge_per_case() {
    let cases = [
        TEXT_VA + 0x30,
        TEXT_VA + 0x40,
        TEXT_VA + 0x50,
        TEXT_VA + 0x60,
    ];
    let mut code: Vec<u8> = Vec::new();
    // 1000: lea r12, [rip + 0xff9]  → the table at 0x2000
    code.extend_from_slice(&[0x4c, 0x8d, 0x25, 0xf9, 0x0f, 0x00, 0x00]);
    // 1007: cmp eax, 3 ; ja +0x18   → four entries
    code.extend_from_slice(&[0x83, 0xf8, 0x03, 0x77, 0x18]);
    // 100c: movsxd rax,[r12+rax*4] ; add rax,r12 ; jmp rax
    code.extend_from_slice(&[0x49, 0x63, 0x04, 0x84, 0x4c, 0x01, 0xe0, 0xff, 0xe0]);
    // 1024: the `ja` default, and the fall-out of the dispatch block.
    for case in cases {
        code.resize(usize::try_from(case - TEXT_VA).expect("fits"), 0xcc);
        code.extend_from_slice(&leaf());
    }
    code.resize(0x70, 0xcc);

    let mut table: Vec<u8> = Vec::new();
    for case in cases {
        table.extend_from_slice(&((case as i64 - TABLE_VA as i64) as i32).to_le_bytes());
    }

    let analysis = Image::new(&code)
        .with_data(".rodata", TABLE_VA, &table)
        .analyze();
    let metrics = analysis.at(TEXT_VA);
    // Seven blocks: the guard (ending in `ja`), the dispatch tail (`movsxd` /
    // `add` / `jmp rax`), the `ja` default at 0x1024 — one `int3` of padding
    // — and the four cases.
    assert_eq!(metrics.basic_blocks, 7);
    // Six edges: guard → default, guard → dispatch tail, one per case.
    assert_eq!(metrics.cfg_edges, 6);
    assert_eq!(metrics.branch_count, 1);
    assert_eq!(
        metrics.cyclomatic,
        Function::cyclomatic_for(metrics.cfg_edges, metrics.basic_blocks)
    );

    // Without the table, the four cases are islands with no edge into them.
    let no_table = Image::new(&code).analyze();
    assert!(no_table.at(TEXT_VA).cfg_edges < metrics.cfg_edges);
}

// ---------------------------------------------------------------------------
// §4.5.2 — dominators, natural loops, nesting
// ---------------------------------------------------------------------------

/// Depth of the graph `edges` over `blocks` blocks, entry 0.
fn depth(blocks: usize, edges: &[(u32, u32)]) -> u16 {
    let mut budget = Budget::default();
    dom::loop_depth_max(&Cfg::from_edges(blocks, edges, 0), &mut budget)
}

/// A single loop is depth 1; the acyclic graph under it is depth 0.
#[test]
fn one_loop_is_depth_one() {
    // 0 → 1 → 2 → 1 (back edge), 2 → 3.
    assert_eq!(depth(4, &[(0, 1), (1, 2), (2, 1), (2, 3)]), 1);
    // The same graph without the back edge has no loop at all.
    assert_eq!(depth(4, &[(0, 1), (1, 2), (2, 3)]), 0);
    // A block that jumps to itself is a loop of one block.
    assert_eq!(depth(2, &[(0, 1), (1, 1)]), 1);
}

/// Two back edges to one header are **one** loop, not two nested ones —
/// `continue` inside a `while` is the everyday shape, and counting it as
/// depth 2 would make every such function look doubly nested.
#[test]
fn two_back_edges_to_one_header_are_one_loop() {
    // 0 → 1; 1 → 2 → 1; 1 → 3 → 1.
    assert_eq!(depth(4, &[(0, 1), (1, 2), (2, 1), (1, 3), (3, 1)]), 1);
}

/// Nested loops nest: an inner loop inside an outer one is depth 2, and three
/// deep is depth 3.
#[test]
fn nested_loops_report_their_nesting() {
    // Outer header 1, inner header 2.
    let two = [(0, 1), (1, 2), (2, 2), (2, 3), (3, 1), (1, 4)];
    assert_eq!(depth(5, &two), 2);

    // 1 ⊃ 2 ⊃ 3, each with its own back edge.
    let three = [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 3),
        (3, 4),
        (4, 2),
        (4, 5),
        (5, 1),
        (1, 6),
    ];
    assert_eq!(depth(7, &three), 3);
}

/// Two loops side by side are both depth 1 — disjoint, not nested.
#[test]
fn sibling_loops_do_not_stack() {
    let edges = [(0, 1), (1, 1), (1, 2), (2, 3), (3, 3), (3, 4)];
    assert_eq!(depth(5, &edges), 1);
}

/// §4.5.2: "Irreducible flow simply contributes no natural loops — depth
/// underestimates, never errors."
///
/// The textbook irreducible graph: a two-block cycle entered at both of its
/// blocks, so neither dominates the other and neither edge into the cycle is
/// a back edge.
#[test]
fn irreducible_flow_contributes_no_loops() {
    let edges = [(0, 1), (0, 2), (1, 2), (2, 1)];
    assert_eq!(depth(3, &edges), 0);
}

/// A block the entry cannot reach takes no part: it has no dominator, so an
/// edge out of it is not a back edge and it is in nobody's loop body.
#[test]
fn unreachable_blocks_do_not_form_loops() {
    // 0 → 1 is the whole reachable graph; 2 ⇄ 3 is a cycle nothing reaches,
    // with an edge into the reachable part so the flood could wander in.
    let edges = [(0, 1), (2, 3), (3, 2), (3, 1)];
    assert_eq!(depth(4, &edges), 0);
}

/// A long chain does not recurse: 200,000 blocks in a line, plus a back edge
/// from the end to the start, is a stack overflow in a recursive depth-first
/// walk and a bounded loop here (§9.6).
#[test]
fn a_very_deep_chain_does_not_recurse() {
    let blocks = 200_000usize;
    let mut edges: Vec<(u32, u32)> = (0..blocks as u32 - 1).map(|b| (b, b + 1)).collect();
    edges.push((blocks as u32 - 1, 0));
    let mut budget = Budget::default();
    let cfg = Cfg::from_edges(blocks, &edges, 0);
    assert_eq!(dom::loop_depth_max(&cfg, &mut budget), 1);
}

/// A complete graph is the pathological dominator input: every pass is
/// `O(blocks²)` predecessor visits, so §4.5.2's 64-pass cap alone does not
/// bound it. It must finish inside the step budget and say so, rather than
/// running long (§9.5, §12.1).
#[test]
fn a_complete_graph_stops_inside_the_budget() {
    let blocks = 512usize;
    let mut edges = Vec::with_capacity(blocks * blocks);
    for from in 0..blocks as u32 {
        for to in 0..blocks as u32 {
            edges.push((from, to));
        }
    }
    let cfg = Cfg::from_edges(blocks, &edges, 0);
    let mut budget = Budget::default();
    let depth = dom::loop_depth_max(&cfg, &mut budget);
    // Every block dominates itself, so every self-edge is a back edge: one
    // loop per block, all containing every block. Depth is the block count,
    // saturated into `u16` by the schema's width.
    assert!(depth > 0, "a complete graph is nothing but loops");

    // The same graph under a budget too small to finish it stops rather than
    // grinding, and reports it.
    let mut tight = Budget::with_limits(0, 1_000);
    let _ = dom::loop_depth_max(&cfg, &mut tight);
    assert!(tight.hit, "the refusal is recorded (§9.5)");
}

// ---------------------------------------------------------------------------
// §4.5.3 — call edges
// ---------------------------------------------------------------------------

/// The three callee shapes of §3.5, from one image: a local function, an
/// import reached through a PLT-shaped thunk, an import reached through its
/// slot directly (`-fno-plt`), and an unresolvable indirect call.
#[test]
fn call_targets_resolve_to_functions_imports_and_unknown() {
    const SLOT_VA: u64 = 0x3000;
    let mut code: Vec<u8> = Vec::new();
    code.extend_from_slice(&[0xe8, 0x2b, 0x00, 0x00, 0x00]); // 1000 call 1030 (local)
    code.extend_from_slice(&[0xe8, 0x36, 0x00, 0x00, 0x00]); // 1005 call 1040 (thunk)
                                                             // 100a: call [rip + 0x1ff0] → the import slot at 0x3000
    code.extend_from_slice(&[0xff, 0x15, 0xf0, 0x1f, 0x00, 0x00]);
    code.extend_from_slice(&[0xff, 0xd0]); // 1010 call rax (unknown)
    code.extend_from_slice(&[0xc3]); // 1012 ret
    code.resize(0x30, 0xcc);
    code.extend_from_slice(&leaf()); // 1030 the local callee
    code.resize(0x40, 0xcc);
    // 1040: jmp [rip + 0x1fba] → the same slot: a thunk (§4.4.2 seed 4).
    code.extend_from_slice(&[0xff, 0x25, 0xba, 0x1f, 0x00, 0x00]);
    code.resize(0x50, 0xcc);

    let analysis = Image::new(&code)
        .with_data(".got", SLOT_VA, &[0u8; 8])
        .import("libc.so.6", "puts", SLOT_VA)
        .analyze();

    assert_eq!(analysis.discovered.thunks.len(), 1, "the stub was found");
    let caller = analysis
        .discovered
        .functions
        .iter()
        .position(|function| function.entry_va == TEXT_VA)
        .expect("the entry is a function");
    let caller = u32::try_from(caller).expect("fits");
    let mine: Vec<(CallTarget, u32)> = analysis
        .metrics
        .call_edges
        .iter()
        .filter(|edge| edge.from == caller)
        .map(|edge| (edge.to, edge.count))
        .collect();
    let callee = analysis
        .discovered
        .functions
        .iter()
        .position(|function| function.entry_va == TEXT_VA + 0x30)
        .expect("the local callee is a function");
    assert_eq!(
        mine,
        vec![
            (
                CallTarget::Function(u32::try_from(callee).expect("fits")),
                1
            ),
            (CallTarget::Import(0), 2),
            (CallTarget::Unknown, 1),
        ],
        "the two import routes fold into one edge with a count of 2"
    );
}

/// A syscall is not a call site (§4.5.3) and is not `OpClass::Call` (§14.2).
///
/// `iced-x86` reports `syscall` as `FlowControl::Call`, which is a statement
/// about the return address; the callee is the kernel and it is not a node in
/// the call graph. Counting it produced a `(from, Unknown)` edge and charged
/// the function a `callees_out` for a callee that does not exist. §14.2 puts
/// the instruction in `System`, which is where the information lives instead.
#[test]
fn a_syscall_is_system_work_not_a_call_edge() {
    let mut code: Vec<u8> = Vec::new();
    code.extend_from_slice(&[0xf3, 0x0f, 0x1e, 0xfa]); // 1000 endbr64
    code.extend_from_slice(&[0x0f, 0x05]); // 1004 syscall
    code.extend_from_slice(&[0x0f, 0x05]); // 1006 syscall
    code.extend_from_slice(&[0x0f, 0x34]); // 1008 sysenter
    code.extend_from_slice(&[0xe8, 0x22, 0x00, 0x00, 0x00]); // 100a call 1031
    code.extend_from_slice(&[0xc3]); // 100f ret
    code.resize(0x31, 0xcc);
    code.extend_from_slice(&leaf()); // 1031 an ordinary callee

    let analysis = Image::new(&code).analyze();
    let metrics = analysis.at(TEXT_VA);
    assert_eq!(
        metrics.opclass_mix[OpClass::System.index()],
        3,
        "§14.2 row 13 names syscall"
    );
    assert_eq!(
        metrics.opclass_mix[OpClass::Call.index()],
        1,
        "only the `call` is a Call"
    );
    // One edge, to the local callee — no `(from, Unknown)` for the kernel.
    assert_eq!(analysis.metrics.call_edges.len(), 1);
    assert!(!analysis
        .metrics
        .call_edges
        .iter()
        .any(|edge| edge.to == CallTarget::Unknown));
    // A syscall still falls through, so it does not end a block.
    assert_eq!(metrics.basic_blocks, 1);
}

/// `hlt` names no successor, so the block it ends has no fall-through edge
/// and the padding after it belongs to nobody.
///
/// The shape is every glibc `_start`: `call __libc_start_main; hlt;` then
/// alignment padding. Before this was corrected, `hcase` reported 3 edges and
/// a cyclomatic of 2 where the truth is 2 and 1, and descent claimed the
/// padding.
#[test]
fn a_hlt_ends_its_block_without_a_successor() {
    let mut code: Vec<u8> = Vec::new();
    code.extend_from_slice(&[0x85, 0xc0]); // 1000 test eax,eax
    code.extend_from_slice(&[0x74, 0x03]); // 1002 je +3 -> 1007
    code.extend_from_slice(&[0xf4]); // 1004 hlt
    code.extend_from_slice(&[0x66, 0x90]); // 1005 xchg ax,ax (padding)
    code.extend_from_slice(&[0x31, 0xc0]); // 1007 xor eax,eax
    code.extend_from_slice(&[0xc3]); // 1009 ret

    let analysis = Image::new(&code).analyze();
    let metrics = analysis.at(TEXT_VA);
    // Blocks: the guard, the `hlt`, and the branch target.
    assert_eq!(metrics.basic_blocks, 3);
    // Edges: guard → hlt-block and guard → target, and that is all. The
    // `hlt` block's fall-through is the edge the old classification invented:
    // this same image reported `cfg_edges = 3, cyclomatic = 2` before.
    assert_eq!(metrics.cfg_edges, 2);
    assert_eq!(metrics.cyclomatic, 1);
    // Five instructions in two intervals, not seven in one: the two padding
    // bytes after the `hlt` are claimed by nobody.
    let function = analysis
        .discovered
        .functions
        .iter()
        .find(|f| f.entry_va == TEXT_VA)
        .expect("the entry is a function");
    assert_eq!(function.instr_count, 5);
    assert_eq!(function.claimed_len, 8);
    assert_eq!(function.ranges, vec![(TEXT_VA, 5), (TEXT_VA + 7, 3)]);
}

/// A tail call is not a call site (§4.5.3): `jmp` produces no edge, by
/// decision, because §4.4.2's tail-call rule is discovery's and lives under
/// `NORMALIZATION_VERSION`.
#[test]
fn a_tail_call_is_not_a_call_edge() {
    let mut code: Vec<u8> = Vec::new();
    code.extend_from_slice(&[0xf3, 0x0f, 0x1e, 0xfa]); // 1000 endbr64
    code.extend_from_slice(&[0xe9, 0x27, 0x00, 0x00, 0x00]); // 1004 jmp 1030
    code.resize(0x30, 0xcc);
    code.extend_from_slice(&leaf()); // 1030

    let analysis = Image::new(&code).analyze();
    assert!(analysis.metrics.call_edges.is_empty());
    assert!(analysis.function_count() >= 1);
}

/// §4.5.3's cap: over 262,144 distinct edges the busiest survive, the list
/// comes back in canonical order, and `EdgeCapReached` is emitted.
#[test]
fn the_edge_cap_keeps_the_busiest_edges() {
    use super::calls::Aggregator;
    use crate::disasm::{Flow, Insn};
    use crate::features::limits::MAX_CALL_EDGES;

    let parse = Image::new(&leaf()).parse;
    let discovered = Discovered::none(discovery::Options::default());
    let mut aggregator = Aggregator::new(&parse, &discovered);
    let site = |va: u64| Insn {
        va,
        len: 5,
        flow: Flow::Call,
        target: None,
        indirect_slot: None,
    };
    // One `(from, Unknown)` edge per caller, and the last 100 callers call
    // twice, so the selection has something to prefer.
    let callers = MAX_CALL_EDGES as u32 + 1_000;
    for from in 0..callers {
        let sites = if from >= callers - 100 {
            vec![site(0x1000), site(0x1005)]
        } else {
            vec![site(0x1000)]
        };
        aggregator.record(from, &sites);
    }
    let (edges, capped) = aggregator.finish();
    assert!(capped);
    assert_eq!(edges.len(), MAX_CALL_EDGES);
    assert_eq!(edges.iter().filter(|edge| edge.count == 2).count(), 100);
    assert!(
        edges.windows(2).all(|pair| pair[0].from < pair[1].from),
        "the survivors come back in §3.9's canonical order"
    );
}

// ---------------------------------------------------------------------------
// Budgets, determinism, and the invariants `finalize()` will check
// ---------------------------------------------------------------------------

/// A budget refusal produces a partial result, not a wrong one: the one-block
/// minimum stands, §4.5.1's closed form still holds, and `BudgetExhausted` is
/// reported (§9.5). The `0 − 0 + 2 = 2` a zero-block function would produce
/// must never reach the schema.
#[test]
fn a_budget_refusal_leaves_the_one_block_minimum() {
    let mut code = Vec::new();
    for _ in 0..64 {
        code.extend_from_slice(&leaf());
        code.push(0xcc);
    }
    let analysis = Image::new(&code).analyze_with(Budget::with_limits(3, 0));
    assert!(analysis
        .metrics
        .warnings
        .iter()
        .any(|warning| warning.code == WarningCode::BudgetExhausted));
    assert_eq!(analysis.metrics.functions.len(), analysis.function_count());
    for metrics in &analysis.metrics.functions {
        assert!(metrics.basic_blocks >= 1);
        assert_eq!(
            metrics.cyclomatic,
            Function::cyclomatic_for(metrics.cfg_edges, metrics.basic_blocks)
        );
        assert_ne!(
            metrics.cyclomatic, 2,
            "a function nobody measured must not report complexity 2"
        );
    }
}

/// The stage is a pure function of its inputs (§10): two runs over the same
/// image agree on every field, including the edge list's order.
#[test]
fn repeated_runs_are_identical() {
    let mut code = Vec::new();
    code.extend_from_slice(&[
        0xf3, 0x0f, 0x1e, 0xfa, 0x85, 0xc0, 0x74, 0x02, 0x31, 0xc0, 0xc3,
    ]);
    code.resize(0x20, 0xcc);
    code.extend_from_slice(&leaf());
    let image = Image::new(&code);
    let first = run(&image.parse, &image.data, &{
        discovery::run(&image.parse, &image.data, discovery::Options::default())
    });
    let discovered = discovery::run(&image.parse, &image.data, discovery::Options::default());
    let second = run(&image.parse, &image.data, &discovered);
    assert_eq!(first.functions, second.functions);
    assert_eq!(first.call_edges, second.call_edges);
    assert_eq!(first.opclass_totals, second.opclass_totals);
}

/// Phase 2 cannot move a phase-1 function's metrics (§4.4.2, §5).
///
/// Discovery guarantees the *set*; this stage has to preserve it, which means
/// spending its budgets on phase-1 functions first — they come first in
/// discovery order — and never letting a phase-2 function's cost change a
/// canonical one's numbers.
#[test]
fn the_prologue_scan_flag_does_not_move_canonical_metrics() {
    let mut code = Vec::new();
    code.extend_from_slice(&[0xf3, 0x0f, 0x1e, 0xfa]); // 1000 endbr64
    code.extend_from_slice(&[0x85, 0xc0, 0x74, 0x02, 0x31, 0xc0, 0xc3]); // test/je/xor/ret
    code.resize(0x10, 0xcc);
    // 1010: unreachable, but a textbook prologue — phase 2's only find.
    code.extend_from_slice(&[0x55, 0x48, 0x89, 0xe5, 0x31, 0xc0, 0x5d, 0xc3]);
    code.resize(0x20, 0xcc);

    let image = Image::new(&code);
    let metrics_for = |prologue_scan: bool| -> Vec<(u64, FunctionMetrics)> {
        let discovered = discovery::run(
            &image.parse,
            &image.data,
            discovery::Options { prologue_scan },
        );
        let metrics = run(&image.parse, &image.data, &discovered);
        discovered
            .functions
            .iter()
            .zip(metrics.functions.iter())
            .filter(|(function, _)| function.fingerprint_member)
            .map(|(function, measured)| (function.entry_va, measured.clone()))
            .collect()
    };
    assert_eq!(metrics_for(true), metrics_for(false));
    // … and the flag did something, or the assertion above is vacuous.
    let with = discovery::run(
        &image.parse,
        &image.data,
        discovery::Options {
            prologue_scan: true,
        },
    );
    assert_eq!(with.provenance.phase2_function_count, 1);
}

/// The whole pipeline agrees with `Features::verify` on the closed form, for
/// every function of every shape above — this is what §3.9 step 4 checks and
/// what would panic at exit 4 if this stage and the formula disagreed.
#[test]
fn every_measured_function_satisfies_the_closed_form() {
    let mut code = Vec::new();
    // 1000: endbr64; call 1020; call 1040; test; je; xor; ret
    code.extend_from_slice(&[0xf3, 0x0f, 0x1e, 0xfa]);
    code.extend_from_slice(&[0xe8, 0x17, 0x00, 0x00, 0x00]); // call 1020
    code.extend_from_slice(&[0xe8, 0x32, 0x00, 0x00, 0x00]); // call 1040
    code.extend_from_slice(&[0x85, 0xc0, 0x74, 0x02, 0x31, 0xc0, 0xc3]);
    code.resize(0x20, 0xcc);
    // 1020: xor eax,eax; 1022: inc rax; 1025: jne 1022; 1027: ret
    code.extend_from_slice(&[0x31, 0xc0, 0x48, 0xff, 0xc0, 0x75, 0xfb, 0xc3]);
    code.resize(0x40, 0xcc);
    code.extend_from_slice(&leaf());

    let analysis = Image::new(&code).analyze();
    assert!(analysis.metrics.warnings.is_empty());
    for metrics in &analysis.metrics.functions {
        assert_eq!(
            metrics.cyclomatic,
            Function::cyclomatic_for(metrics.cfg_edges, metrics.basic_blocks)
        );
    }
    // The middle function is `xor; inc; jne back; ret`: three blocks (the
    // `inc` is a branch target and the `ret` follows a branch), three edges —
    // one of them the back edge onto the `inc` — so depth 1, complexity 2.
    let loop_metrics = analysis.at(TEXT_VA + 0x20);
    assert_eq!(loop_metrics.basic_blocks, 3);
    assert_eq!(loop_metrics.cfg_edges, 3);
    assert_eq!(loop_metrics.cyclomatic, 2);
    assert_eq!(loop_metrics.loop_depth_max, 1);
    assert_eq!(loop_metrics.branch_count, 1);

    // The leaf at 0x1040 is the floor case again, reached as a call target.
    let leaf_metrics = analysis.at(TEXT_VA + 0x40);
    assert_eq!(leaf_metrics.basic_blocks, 1);
    assert_eq!(leaf_metrics.cyclomatic, 1);
    // `finalize()` checks the same closed form over the sidecar (§3.9 step 4);
    // `tests/analysis_pipeline.rs` runs that half on the committed corpus.
}
