# Gift v0.2.0 Multi-Target Code Generation Quality Standard (`MULTI_TARGET_GOD_TIER_CODEGEN_STANDARD`)

- **Document ID**: `GIFT-ARCH-MULTI-TARGET-CODEGEN-STD-2026` · **Version `v0.2.0`**
- **Architecture Layer**: Normative Engineering Blueprint (`docs/architecture/`) grounded in the **Gift v0.2.0 Star-11** workspace (`Cargo.toml`: 27 Rust 2024 crates, `MSRV 1.100`, `resolver = "3"`, zero external Cargo dependencies, `#![forbid(unsafe_code)]` workspace-wide).
- **Normative Language**: RFC 2119 / RFC 8174 (`MUST`, `MUST NOT`, `SHALL`, `SHOULD`, `MAY`).
- **Scope & Honesty Axis**: Every crate path, type name, constant, algorithm, and Wall 2 TCB microkernel below is grounded in the live Star-11 tree. Modules already implemented in-tree are marked **`[Implemented]`**; Wave 11 structural extractions or backend extensions whose contracts are locked by this standard are explicitly marked **`[Wave 11 Extension]`**. No runtime benchmarks or execution metrics are fabricated.

---

## 0. Architectural Invariants Shared Across All Six Targets

All six Gift compilation targets consume the same canonical SSA intermediate representation — `UpqModule` and `UpqFunctionArena` (`crates/gift-ir/src/module.rs`, `crates/gift-ir/src/upq.rs`: fixed 128-bit `UpqNode`, `101` opcodes `0x00..=0x64`) — and enforce five cross-target invariants:

1. **0-`rustc` Primary Path (`crates/gift-codegen/src/lanes.rs`)**: All six `BackendLane` values (`CraneliftDev`, `LlvmRelease`, `WasmDet`, `Rv64Native`, `A64Native`, `SpirvGpu`) set `uses_rustc = false`. Rust 2024 ejection (Target 2) is an explicit opt-in target (`giftc build --target rust0`), never a hidden dependency of native, Wasm, or SPIR-V builds.
2. **Bit-Exact Determinism**: Every IR pass, code emitter, bindgen emitter, and TCB microkernel **MUST** use deterministic ordered collections (`BTreeMap`, `BTreeSet`, dense `u32` arenas) and **MUST NOT** depend on `HashMap`, `HashSet`, `RandomState`, or wall-clock time.
3. **Cross-Target Semantic Laws (`R-01..R-03` in `crates/gift-codegen/src/lanes.rs`)**:
   - **R-01 (`OverflowPolicy`)**: `TrapOnOverflow` (default fail-closed), `Saturating`, or `WrappingExplicit` (only when explicitly requested or discharged by a Wall 2 `VerifiedRange` certificate).
   - **R-02 (Deterministic NaN Canonicalization)**: Observable IEEE-754 bit boundaries **MUST** canonicalize any NaN to `CANONICAL_F64_NAN_BITS = 0x7FF8_0000_0000_0000` (`canonicalize_f64_bits`) and `CANONICAL_F32_NAN_BITS = 0x7FC0_0000` (`canonicalize_f32_bits`).
   - **R-03 (`TrapCode`)**: Canonical trap codes `0x0010..=0x0015` (`IntOverflow = 0x0010`, `DivByZero = 0x0011`, `NullOrUninit = 0x0012`, `StackOverflow = 0x0013`, `ContractViolation = 0x0014`, `BoundsFault = 0x0015`).
4. **Fail-Closed Wall 2 TCB Closure**: Every emitted target artifact is independently auditable by a `#![no_std]`, `#![forbid(unsafe_code)]`, zero-external-dependency microkernel in `tcb/gift-mk-*`, aggregated by `tcb/gift-verdict-mux` (`Gate1Gfc3`, `Gate2SrcMem`, `Gate3MachSec`, `Gate4Domain`).
5. **Zone & Constant-Time Isolation**: Optimizations **MUST NOT** cross `ZoneTag` boundaries illegally, float pinned/side-effecting or secret-tainted operations, or break `.text.gift_ct` constant-time isolation.

---

## 1. Target 1 — Native Machine Code (`x86-64` ELF64/PE64, `AArch64` ELF64/Mach-O64, `RISC-V 64` ELF64)

### 1.1 Supported Targets & Star-11 Emitter Modules

| Target Triple / Container | `giftc` Flag (`bin/giftc/src/main.rs`) | Emitter Modules (`crates/gift-codegen/src/`) | Container / ABI Constants | Wall 2 TCB Gate (`tcb/`) |
| :--- | :--- | :--- | :--- | :--- |
| **Linux x86-64 ELF64** | `--target elf64` / `linux-x86_64` | `x86_64.rs`, `elf64.rs`, `native_isa.rs` | `ELF64_TEXT_VADDR = 0x0040_1000`, `ELF64_PAGE_ALIGN = 0x1000`, SysV AMD64 ABI | `tcb/gift-mk-mach-x86`, `tcb/gift-mk-mpk-x86`, `tcb/gift-mk-crypto-ct` |
| **Windows x86-64 PE32+** | `--target pe64` / `win64` | `x86_64.rs`, `pe64.rs` | `PE64_IMAGE_BASE = 0x0000_0001_4000_0000`, `IMAGE_FILE_MACHINE_AMD64 = 0x8664`, `PE32PLUS_MAGIC = 0x020B`, Win64 ABI + `kernel32.dll` IAT (`ExitProcess`, `GetStdHandle`, `WriteFile`) | `tcb/gift-mk-mach-x86`, `tcb/gift-mk-crypto-ct` |
| **Linux AArch64 ELF64** | `--target aarch64-elf64` / `linux-aarch64` | `aarch64.rs`, `native_isa.rs` | `EM_AARCH64 = 183`, `ELF64_A64_TEXT_VADDR = 0x0040_1000`, `SVC #0` (`SYS_write = 64`, `SYS_exit = 93`) | `tcb/gift-mk-mach-a64`, `tcb/gift-mk-crypto-ct` |
| **macOS ARM64 Mach-O64** | `--target aarch64-macho64` / `macho64` / `macos-arm64` | `aarch64.rs`, `macho64.rs` | `MH_MAGIC_64 = 0xFEED_FACF`, `CPU_TYPE_ARM64 = 0x0100_000C`, `MACHO_PAGE_SIZE = 0x4000`, `MACHO_TEXT_VMADDR = 0x0000_0001_0000_0000`, `SVC #0x80` (`SYS_exit = 1`, `SYS_write = 4`) | `tcb/gift-mk-mach-a64`, `tcb/gift-mk-crypto-ct` |
| **Linux RISC-V 64 ELF64** | `--target riscv64-elf64` / `riscv64` / `rv64` | `riscv64.rs`, `native_isa.rs` | `EM_RISCV = 243`, `EF_RISCV_FLOAT_ABI_DOUBLE = 0x0000_0004`, `RV64IM`, `ECALL` (`a7 = 64` write, `a7 = 93` exit) | `tcb/gift-mk-mach-rv64`, `tcb/gift-mk-crypto-ct` |

### 1.2 Full 8-Stage Native Optimization & Codegen Pass Spine

Every native release build **SHALL** execute the following deterministic pass spine over `UpqModule` prior to binary container emission:

```text
UpqModule (GPQ-SSA)
  │
  ├─► [1] IPO Inliner (32 KiB L1i code-size budget)         [Wave 11 Extension]
  ├─► [2] SCCP / GVN / LICM + Constant Fold & DCE           [Implemented: gift-ir/src/{sccp_gvn_licm,opt}.rs]
  ├─► [3] E-Graph Equality Saturation (fuel-bounded)        [Implemented: gift-ir/src/egraph.rs]
  ├─► [4] Click Global Code Motion (GCM)                    [Implemented: gift-ir/src/sea_of_nodes_gcm.rs]
  ├─► [5] Polyhedral GCD/Banerjee + SLP Auto-Vectorization  [Implemented: gift-ir/src/polyhedral_vec.rs]
  ├─► [6] Pettis-Hansen Hot Fall-Through Block Layout       [Implemented: gift-ir/src/liveness_layout.rs]
  ├─► [7] George-Appel IRC Graph-Coloring Register Alloc    [Implemented: gift-codegen/src/ssa_graph_color.rs]
  └─► [8] Native ISA + AVX2/NEON SIMD + CET/BTI + CT Closure [Implemented: x86_64/aarch64/riscv64/ct_closure.rs; AVX2/NEON lowering Wave 11 Extension]
```

#### Stage 1 — Interprocedural Inliner (`32 KiB` L1i Budget) `[Wave 11 Extension]`
- **Contract**: Computes a deterministic bottom-up call-graph order (via `crates/gift-ir/src/dom.rs::compute_sccs`) and inlines small, hot, non-recursive callees subject to a hard per-hot-region `32 KiB` (`32_768` bytes) L1 instruction-cache budget.
- **Invariants**:
  - **MUST NOT** inline a non-CT callee into a `.text.gift_ct` caller without first cloning and verifying the callee under `G-CT-1..G-CT-4`.
  - **MUST NOT** inline across `ZoneTag` security boundaries (`ZoneA` <-> `ZoneC`) or across `PersistedCps` yield boundaries.
  - **MUST** preserve exact `SpanId` provenance and deterministic node ID ordering.

#### Stage 2 — `SCCP / GVN / LICM` + Local Peephole/DCE (`crates/gift-ir/src/sccp_gvn_licm.rs`, `opt.rs`) `[Implemented]`
- **SCCP (`run_sccp`)**: Wegman-Zadeck sparse conditional constant propagation over `SccpVal` lattice (`Top`, `Constant`, `Overdefined`), pruning unreachable CFG edges and folding dead branches.
- **GVN (`run_gvn`)**: Dominator-scoped global value numbering keyed by canonical `GvnKey` in deterministic `BTreeMap` scopes, eliminating redundant pure expressions across dominated blocks.
- **Interval Analysis & LICM (`analyze_intervals_and_licm`)**: Computes `IntervalBounds` (`BTreeMap<u32, (i128, i128)>`) and identifies loop-invariant pure `LicmCandidate` nodes for hoisting out of natural loops discovered by `crates/gift-ir/src/dom.rs::compute_loops`.
- **Entrypoint**: `optimize_module_sccp_gvn` followed by `crates/gift-ir/src/opt.rs::optimize_module` for alias compression and dead pure node elimination.

#### Stage 3 — Fuel-Bounded E-Graph Equality Saturation (`crates/gift-ir/src/egraph.rs`) `[Implemented]`
- **Algorithm**: Lifts pure `UpqNode` subgraphs into `EGraph` (`EClass`, `ENode`), applies sound algebraic rewrites (associativity, commutativity, strength reduction, shift/mask identities, branchless `Select`/`CtSelect` normalization) in `EGraph::saturate`, and extracts minimum-cost expressions via `EGraph::extract(&CostModel)`.
- **Fail-Closed Bound**: Saturation is strictly bounded by `EGraphConfig` iteration and node ceilings; hitting fuel stops saturation cleanly without aborting compilation. Side-effecting, trapping, and `CtSecret`-tainted nodes are excluded from unsound algebraic rewrites.

#### Stage 4 — Click Global Code Motion (`crates/gift-ir/src/sea_of_nodes_gcm.rs`) `[Implemented]`
- **Algorithm**: Classifies every `UpqNode` via `is_pinned` (pinning memory ops, calls, traps, `CtSecret`-flagged ops, unwind edges, and CFG-pinned nodes). Computes `ScheduleEarly` (deepest dominator of inputs) and `ScheduleLate` (`dom_lca` across all uses via `dom.rs::DomTree`, switching automatically to Semi-NCA above `SEMI_NCA_THRESHOLD = 4096`), then selects the block with minimum natural loop depth (`compute_natural_loop_depths`) between early and late placements.
- **Mechanical Soundness Self-Check**: `verify_gcm_dominance_soundness(arena, &plan)` **MUST** return `true` before proceeding, proving every floating node dominates all its uses and is dominated by all its inputs.

#### Stage 5 — Polyhedral GCD/Banerjee Dependence + SLP Auto-Vectorization (`crates/gift-ir/src/polyhedral_vec.rs`) `[Implemented]`
- **Dependence Prover**: Models loop-carried array/slice subscripts as `AffineExpr` over `LoopBound`. Runs exact `i128` `gcd_dependence_test` followed by exact `banerjee_dependence_test` (`banerjee_bounds` using positive/negative parts $a^+ = \max(a, 0)$, $a^- = \max(-a, 0)$) combined in `affine_dependence_test`. Emits `DependenceVerdict::Independent` only when mathematically proven non-aliasing.
- **SLP Vectorizer (`plan_slp_vectorization`)**: Scans basic blocks for isomorphic lane-parallel scalar operations (`is_slp_vectorizable_op`), evaluates `SlpCostDelta`, and emits `SlpPack` descriptors (`SlpWidth`) only when strictly profitable.

#### Stage 6 — Pettis-Hansen Hot Fall-Through Layout (`crates/gift-ir/src/liveness_layout.rs`) `[Implemented]`
- **Algorithm**: `plan_pettis_hansen_layout` chains basic blocks greedily by descending edge weight (`WEIGHT_LOOP_BACK_EDGE = 1_000`, `WEIGHT_LIKELY_BRANCH_EDGE = 80`, `WEIGHT_UNCONDITIONAL_EDGE = 50`, `WEIGHT_NORMAL_BRANCH_EDGE = 20`, `WEIGHT_COLD_EDGE = 1`) to maximize straight-line fall-through and push `#[cold]` trap/error blocks out of the hot instruction footprint.
- **Cache-Line Data Layout**: `pack_record_layout` enforces `CACHE_LINE_BYTES = 64` and `FALSE_SHARING_ISOLATION_BYTES = 128` isolation where requested.

#### Stage 7 — George-Appel IRC Graph-Coloring Register Allocator (`crates/gift-codegen/src/ssa_graph_color.rs`) `[Implemented]`
- **Algorithm**: Builds `InterferenceGraph` from sparse backward CFG liveness (`liveness_layout::compute_liveness_and_last_uses`) plus move-affinity edges (`Phi`, `Select`/`CtSelect`, scalar casts), then executes the full 5-phase George-Appel Iterated Register Coalescing worklist (`allocate_registers_irc`):
  1. **Simplify**: Remove low-degree ($\deg < K$) non-move-related nodes.
  2. **Coalesce**: Conservatively merge non-interfering move-related pairs (Briggs/George criteria).
  3. **Freeze**: Abandon move coalescing on low-degree move-related nodes when Simplify/Coalesce stall.
  4. **PotentialSpill**: Push minimum spill-cost ($\text{use\_count} / \deg$) node onto the select stack.
  5. **Select**: Pop in LIFO order, assign lowest non-interfering register color, or `Location::SpillSlot` if saturated.
- **Callee-Saved Across Calls**: Live values spanning `Call` sites **MUST** be constrained to `CALLEE_SAVED_REGS` (`[3, 12, 13, 14, 15]` — `rbx`, `r12`–`r15` on x86-64; `x19`–`x28` on AArch64; `s0`–`s11` on RV64), recorded deterministically in `IrcAllocPlan::used_callee_saved` for minimal prologue/epilogue save/restore.
- **Mechanical Verification**: `verify_irc_coloring(&graph, &plan)` **MUST** return `true` (zero interfering pairs share a physical register).

#### Stage 8 — Native Emission, AVX2/NEON SIMD, CET/BTI & `.text.gift_ct` Closure
- **Native Code & Container Emission** (`[Implemented]`): Direct machine-code encoding in `x86_64.rs` (`elf64.rs`, `pe64.rs`), `aarch64.rs` (`macho64.rs`), and `riscv64.rs`.
- **Native AVX2 / NEON SIMD Lowering** (`[Wave 11 Extension]`): Lowers profitable `SlpPack` nodes from Stage 5 to x86-64 AVX2 (`ymm0`–`ymm15`, 256-bit `vpaddq`/`vpmullq`/`vaddpd`) and AArch64 NEON (`v0`–`v31`, 128-bit `add.2d`/`fadd.2d`), preserving R-02 NaN canonicalization at observable boundaries.
- **Hardware Control-Flow Integrity (CET / BTI)**:
  - x86-64 indirect/entry landing pads **MUST** emit `endbr64` (`ENDBR64_BYTES = [0xF3, 0x0F, 0x1E, 0xFA]`) when `X86VerifyPolicy::require_cet_endbr64` is active.
  - AArch64 function entries **MUST** emit `bti c` (`0xD503_245F`) or `bti jc` (`0xD503_24DF`) when `A64Policy::require_bti` is active.
- **Constant-Time `.text.gift_ct` Closure (`crates/gift-codegen/src/ct_closure.rs`)** (`[Implemented]`): `run_ct_closure_pass` computes the transitive downward call closure of all secret-handling functions into `.text.gift_ct` and rejects any violation of:
  - **`G-CT-1`**: Secret-tainted conditional branch (`CtOp::Branch { cond_secret: true }` — **MUST** lower to branchless `cmov`/`csel`).
  - **`G-CT-2`**: Secret-indexed memory access (`CtOp::Load { index_secret: true }`).
  - **`G-CT-3`**: Variable-latency division/remainder on secret operands (`CtOp::DivRem { operand_secret: true }`, also enforced at machine-byte level by `gift-mk-mach-{x86,a64,rv64}` `ct_mode`).
  - **`G-CT-4`**: Dynamic indirect `port` / function-pointer call inside `.text.gift_ct` (`CtOp::IndirectPortCall`).

### 1.3 Native Mechanical Verification Gates
1. `verify_gcm_dominance_soundness` (`crates/gift-ir/src/sea_of_nodes_gcm.rs`) == `true`.
2. `verify_irc_coloring` (`crates/gift-codegen/src/ssa_graph_color.rs`) == `true`.
3. `run_ct_closure_pass` (`crates/gift-codegen/src/ct_closure.rs`) returns `violations.is_empty()`.
4. Structural container validators: `validate_macho64` (`macho64.rs`), `validate_elf64_riscv64` (`riscv64.rs`), ELF64/PE64 header checks (`crates/gift-codegen/tests/e2e_native_exec.rs`).
5. Wall 2 TCB microkernels: `gift-mk-mach-x86::verify_x86_64`, `gift-mk-mach-a64::verify_a64_stream`, `gift-mk-mach-rv64::verify_rv64_stream`, `gift-mk-crypto-ct::verify_ct_module`, `gift-mk-mpk-x86::verify_mpk_binary`.

---

## 2. Target 2 — Ejectable Masterpiece Rust 2024 (Single-Crate & 3-Zone Acyclic Workspace)

### 2.1 Hand-Written Idiomatic Standard & Module Architecture

Target 2 (`giftc build --target rust0`, `crates/gift-codegen/src/rust0_masterpiece.rs`) produces human-maintainable, zero-dependency Rust 2024 code indistinguishable from hand-written systems Rust, supporting two packaging topologies:
- **Single-Crate Ejection** (`emit_single_crate_rust0`): Self-contained `#![forbid(unsafe_code)]` Rust 2024 module.
- **3-Zone Acyclic Workspace Ejection** (`emit_masterpiece_rust0` -> `EjectedWorkspace`):
  1. `core_domain` (Zone A): `#![no_std]`-compatible pure domain logic, **0 crate dependencies**.
  2. `app_workflow` (Zone B): Pure workflow & `Outcome4` orchestration, depends **ONLY** on `core_domain`.
  3. `host_runtime` (Zone C): Ingress taint validation, panic containment firewall, and CLI/IO boundary, depends on `core_domain` and `app_workflow`.
  - Acyclicity and strict zone dependency isolation are mechanically enforced by `verify_three_zone_acyclic_deps(&workspace)`.

### 2.2 Idiomatic Reconstruction & Optimization Passes

1. **Structured Control-Flow Reconstruction (`structurizer.rs`)** `[Wave 11 Extension; baseline straight-line & CFG lowering implemented in rust0_masterpiece.rs]`:
   - Reconstructs structured `if`/`else`, `while`, and `loop`/`break`/`continue` ASTs from `UpqFunctionArena` using the dominator tree (`dom.rs::DomTree`), post-dominators, and natural loop forest (`dom.rs::compute_loops`).
   - **Hard Gate**: Reducible CFGs **MUST** emit **zero** `match __pc` state-machine dispatch loops. Only genuinely irreducible multi-entry loops may fall back to an explicit minimal dispatcher.
2. **Single-Use Constant & Expression Inlining**:
   - Single-use pure SSA temporaries and constants **MUST** be inlined directly into their consuming expressions rather than emitting redundant `let v_12: i64 = 42;` chains.
   - Dead variables, unused parameters, and unreachable boilerplate **MUST** be stripped before emission (`collect_used_node_ids`, `collect_used_param_indices`).
3. **Wall 2 `VerifiedRange` Proof-Erased Arithmetic (`crates/gift-verify/src/range_cert.rs` + `rust0_masterpiece.rs`)** `[Implemented]`:
   - `derive_verified_ranges` propagates exact `i128` closed intervals (`[I64_MIN_I128, I64_MAX_I128]`) and mints content-addressed `VerifiedRange` certificates with `proof_cert_id` formatted as `GFC3-RNG-<32-hex>`.
   - `can_erase_overflow` + `emit_arith_expr` downgrade checked arithmetic to branchless `wrapping_add` / `wrapping_sub` / `wrapping_mul` annotated with inline `/* GFC3-RNG-<hex> */` audit comments **if and only if** the `i128` result interval is proven in-bounds. Missing or out-of-range proofs **MUST** fail closed to `checked_*` with `#[cold]` error paths.
4. **Automatic Bit-Width Narrowing & Representation Synthesis (`repr_synth.rs`)** `[Wave 11 Extension; unit/record/design layout implemented in rust0_masterpiece.rs::pass5_zero_heap_types]`:
   - Consumes proven `VerifiedRange` intervals on private fields and locals to narrow `i64` to the smallest exact integer type (`u8`, `i8`, `u16`, `i16`, `u32`, `i32`, `NonZeroU8`..`NonZeroU64`) without changing observable `GFABI1` public signatures.
   - Enforces `#[repr(transparent)]` for `unit` newtypes, natural-alignment descending zero-padding field order for private `record`s, `#[repr(u8)]` for fieldless enums, and `#[repr(C, align(64))]` for `design` state-machine roots.
5. **Borrow-First Signatures & `const fn` / Error Ergonomics (`rust0_masterpiece.rs`)** `[Implemented]`:
   - Read-only non-`Copy` parameters rewrite to `&str` / `&[T]` / `&T` (`pass1_borrow_elision`).
   - Pure constructors lift to `pub const fn new(...)` paired with `impl Default`.
   - Domain errors implement `core::fmt::Display` + `core::error::Error` (`#![no_std]`-clean) with `#[cold]` rejection constructors (`pass7_error_ergonomics`).

### 2.3 The `10,000 bps` `R01–R16` Masterpiece Audit Matrix (`audit_rust0_masterpiece`)

Every ejected Rust-0 crate **MUST** score **`10,000 / 10,000 bps` (`16 / 16` rules passed)** in `crates/gift-codegen/src/rust0_masterpiece.rs::audit_rust0_masterpiece` (comment- and string-literal-stripped scan):

| Rule | Diagnostic Code | Mandatory Invariant (RFC 2119) |
| :-: | :--- | :--- |
| **R01** | `E-CGN-P1-UNSAFE` | Crate header **MUST** declare `#![forbid(unsafe_code)]`. |
| **R02** | `E-CGN-P1-UNSAFE-BLOCK` | Output **MUST NOT** contain any `unsafe` keyword token. |
| **R03** | `E-CGN-P1-SUPPRESSED-WARNING` | Output **MUST NOT** contain `#[allow(...)]` or `#![allow(...)]`. |
| **R04** | `E-CGN-P1-UNWRAP-PANIC` | Output **MUST NOT** call `.unwrap(` or `.expect(`. |
| **R05** | `E-CGN-P1-INCOMPLETE-STUB` | Output **MUST NOT** contain `todo!(`, `unimplemented!(`, `panic!(`, or `unreachable!(`. |
| **R06** | `E-CGN-P1-TRANSMUTE` | Output **MUST NOT** contain `transmute` or `dyn` dynamic dispatch tokens. |
| **R07** | `E-CGN-P1-NONDET-HASH` | Output **MUST NOT** reference `HashMap`, `HashSet`, or `RandomState`. |
| **R08** | `E-CGN-P1-INTERMEDIATE-VEC` | Iterator pipelines **MUST NOT** emit `.collect::<Vec<` intermediate allocations. |
| **R09** | `E-CGN-P1-LINEAR-SCAN` | Hot paths **MUST NOT** emit unbounded `.iter().find(` linear scans. |
| **R10** | `E-CGN-P1-REDUNDANT-CLONE` | Output **MUST NOT** emit `.iter().cloned()`. |
| **R11** | `E-CGN-P1-ENUM-REPR` | Fieldless enums **MUST** carry `#[repr(u8)]`. |
| **R12** | `E-CGN-P1-LAYOUT-CONTRACT` | `unit` newtypes **MUST** carry `#[repr(transparent)]`; `design` structs **MUST** carry `#[repr(C, align(64))]`. |
| **R13** | `E-CGN-P1-CONST-FN-MISSED` | Pure zero-arg `pub fn new(` constructors **MUST** be `pub const fn new(`. |
| **R14** | `E-CGN-P1-ERROR-NOSTD` | Error enums **MUST** implement `core::error::Error` + `core::fmt::Display` with `#[cold]` paths. |
| **R15** | `E-CGN-P1-PEDANTIC-ATTR` | Pure/`Result` `pub fn`s **MUST** carry `#[must_use]`; `pub const fn new()` **MUST** pair with `impl Default`. |
| **R16** | `E-CGN-P1-UNBALANCED-RUST` | Delimiters `()`/`[]`/`{}` **MUST** be balanced with zero trailing whitespace. |

### 2.4 Rust-0 Mechanical Verification Gates
1. `audit_rust0_masterpiece(src).score_bps == 10_000` (`16/16` rules, `violations.is_empty()`).
2. `verify_three_zone_acyclic_deps(&workspace) == true` (for 3-zone workspaces).
3. `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings <file>.rs` (zero warnings).
4. `cargo clippy --all-targets -- -D warnings` on ejected 3-zone workspaces (zero warnings, zero `#[allow(...)]`).

---

## 3. Target 3 — Deterministic Wasm32 1.0 + Component Model WIT (`wasm_emit.rs` + `polyglot_bindgen.rs`)

### 3.1 Binary & Interface Architecture (`[Implemented]`)
- **Wasm 1.0 Direct Binary Compiler (`crates/gift-codegen/src/wasm_emit.rs`, `wasm_spirv.rs`)**:
  - Emits standard WebAssembly 1.0 binary streams (`WASM_MAGIC = *b"\0asm"`, `WASM_VERSION = 1`) via deterministic unsigned/signed LEB128 encoders (`encode_uleb128`, `encode_sleb128_i32`, `encode_sleb128_i64`) with zero external dependencies.
  - Canonical section order: Section 1 (`Type`: deduplicated `(i64*) -> i64` signatures), Section 3 (`Function`), Section 7 (`Export`: `main` plus all named functions), Section 10 (`Code`: `i64` SSA locals and deterministic structured control flow).
- **Component Model WIT Emitter (`crates/gift-codegen/src/polyglot_bindgen.rs::emit_wit_interface`)**:
  - Emits deterministic `.wit` interface files directly from `UpqModule` using `sanitize_wit_kebab_ident`, mapping `Outcome4` and module `IrTypeInfo` records without schema drift.

### 3.2 Hard Determinism & Footprint Invariants
1. **`< 16 KiB` Client Budget**: `compile_module_wasm32` **MUST** reject any client Wasm module whose encoded byte length meets or exceeds `WASM_CLIENT_BUDGET_BYTES = 16_384` (fail-closed `WasmEmitError`).
2. **Zero-Alloc Linear Determinism**: Zone A client modules **MUST NOT** import ambient host allocators, clocks, or RNGs; linear memory growth is strictly capped by `WasmDetPolicy::max_pages` (`DEFAULT_MAX_PAGES = 256` pages = `16 MiB` ceiling in `tcb/gift-mk-mach-wasm`).
3. **NaN Canonicalization (R-02)**: Floating-point operations crossing observable bit boundaries **MUST** canonicalize NaN payloads to `CANONICAL_F64_NAN_BITS` (`0x7FF8_0000_0000_0000`) / `CANONICAL_F32_NAN_BITS` (`0x7FC0_0000`).
4. **Forbidden Nondeterministic Proposals**: Relaxed SIMD, threads/atomics, and nondeterministic host imports are **MUST NOT** be emitted in `WasmDet` mode.

### 3.3 Wasm Mechanical Verification Gates
1. `validate_wasm_binary(&bytes)` (`crates/gift-codegen/src/wasm_emit.rs`) succeeds and reports `within_client_budget == true` (`total_bytes < 16_384`).
2. Wall 2 TCB microkernel `tcb/gift-mk-mach-wasm::verify_wasm_det(&bytes, WasmDetPolicy { max_pages })` returns `Ok(WasmVerdict)` verifying magic, version `1`, strictly ascending known section IDs, and bounded memory pages.
3. `has_balanced_delimiters(&wit_src, "//") == true` for companion WIT interfaces.

---

## 4. Target 4 — SPIR-V 1.6 Compute GPU (`spirv_emit.rs`)

### 4.1 Logical GLSL450 Compute Shader Layout (`[Implemented]`)
`crates/gift-codegen/src/spirv_emit.rs::compile_module_spirv` emits spec-ordered little-endian SPIR-V 1.6 word streams directly from `UpqModule`:

1. **5-Word Header**:
   - Word 0: `SPIRV_MAGIC = 0x0723_0203`
   - Word 1: `SPIRV_VERSION_1_6 = 0x0001_0600`
   - Word 2: `SPIRV_GENERATOR_GIFT = 0x4749_4654` (`"GIFT"`)
   - Word 3: `bound` (`max_id + 1`, strictly `> 0`)
   - Word 4: `schema = 0`
2. **Capabilities & Memory Model**: `OpCapability Shader`, `OpCapability Int64`, followed by `OpMemoryModel Logical GLSL450` (`ADDRESSING_MODEL_LOGICAL`, `MEMORY_MODEL_GLSL450 = 1`).
3. **Entry Point & Execution Mode**: `OpEntryPoint GLCompute %main_entry "main"` and `OpExecutionMode %main_entry LocalSize 1 1 1`.
4. **Structured Control Flow**: Every conditional branch and loop **MUST** carry structured merge instructions (`OpSelectionMerge` / `OpLoopMerge`) to guarantee divergence-free reconvergence on SIMT GPU hardware; raw pointers, recursion, and dynamic heap allocation are forbidden in `Logical` addressing mode.

### 4.2 SPIR-V Mechanical Verification Gates
1. `validate_spirv_binary(&bytes)` (`crates/gift-codegen/src/spirv_emit.rs`) **MUST** verify 4-byte alignment, `SPIRV_MAGIC`, `SPIRV_VERSION_1_6`, non-zero `bound`, exact instruction word-count framing, and that every `<id>` operand lies strictly within `1..bound`.
2. Wall 2 TCB microkernel `tcb/gift-mk-gpu-spirv::verify_spirv(&words, SpirvLimits { max_workgroup_bytes })` **MUST** accept the stream and verify workgroup shared-memory bounds.

---

## 5. Target 5 — Polyglot Idiomatic SDKs (`polyglot_bindgen.rs` & `rust_bindgen.rs`)

All polyglot SDKs are synthesized directly from a single `UpqModule` (`IrTypeInfo`, `IrFnSig`) in deterministic `BTreeMap` order with zero external dependencies (`[Implemented]`):

| Target Ecosystem | Emitter Function & Module | `Outcome4` Representation | Immutability & Type Safety Contract | Hygiene Gate |
| :--- | :--- | :--- | :--- | :--- |
| **TypeScript (`.d.ts`)** | `emit_typescript_dts` (`crates/gift-codegen/src/polyglot_bindgen.rs`) | Discriminated union `Outcome4<T, E = Outcome4Error>` over `Outcome4Tag = "ok" \| "fail" \| "cancel" \| "halt"` | Every interface field and union branch **MUST** be `readonly`; identifiers sanitized via `sanitize_ts_type_ident` / `sanitize_ts_camel_ident` | `has_balanced_delimiters(src, "//")` |
| **Python 3.11+ (`.py`)** | `emit_python_typing` (`crates/gift-codegen/src/polyglot_bindgen.rs`) | `Outcome4Tag = Literal["ok", "fail", "cancel", "halt"]`, `TypedDict` `Outcome4Error`, `@dataclass(frozen=True)` variants, `Outcome4[T, E]` alias | All domain structs **MUST** be `@dataclass(frozen=True)`; host adapters **MUST** be `@runtime_checkable` `Protocol` classes; identifiers sanitized via `sanitize_py_type_ident` / `sanitize_py_snake_ident` | `has_balanced_delimiters(src, "#")` |
| **Rust 2024 `GFABI1` (`.rs`)** | `emit_rust_2024_interop` (`crates/gift-codegen/src/rust_bindgen.rs`) + `abi_gfabi1.rs` | `#[repr(u8)] pub enum Outcome4Tag` + 24-byte `#[repr(C)] pub struct Outcome4Abi` (`OUTCOME4_BYTES = 24`) | `#![forbid(unsafe_code)]`, declaration-order `#[repr(C)]` layout (zero reordering, zero niche compression), `ZERO-PAD-INVARIANT`, 1-byte ZST sentinel, `VwtDescriptor` / `PwtDescriptor` | `has_balanced_braces(src)`, `rustc --edition 2024 -D warnings` |

- **Zero-Drift Schema Parity**: Because TypeScript, Python, WIT, and Rust `GFABI1` bindings are all projected in one pass from the identical `UpqModule` IR, field names, tag discriminants (`ok`/`fail`/`cancel`/`halt`), and function arities cannot drift across languages.

---

## 6. Target 6 — Zero-Cost `PersistedCps` Resumable State Machines (`persisted_cps.rs` + `persisted_cps_emit.rs`)

### 6.1 Minimal Live-Across-Yield `#[repr(C)]` Zero-Padding Frame
- **Liveness-Driven Frame Minimization** (`[Wave 11 Extension]` in `crates/gift-codegen/src/persisted_cps_emit.rs`, consuming `[Implemented]` `crates/gift-ir/src/liveness_layout.rs::compute_liveness_and_last_uses` and `pack_record_layout`):
  - At every CPS suspension point (`yield` / `await` / `park`), ONLY SSA values strictly live across the suspension boundary are captured in the per-state frame.
  - Captured fields are packed in descending natural alignment order into a `#[repr(C)]` zero-padding frame struct, eliminating wasted checkpoint bytes and guaranteeing deterministic byte layout.
  - Non-CPS contexts are statically forbidden from invoking CPS effects (`crates/gift-effect/src/row_effects.rs::check_cps_boundary`, diagnostic `E-EFF-CPS-IN-NONCPS`).

### 6.2 `GFCPS1` Checkpoint Codec & Epoch Hygiene (`crates/gift-effect/src/persisted_cps.rs` `[Implemented]`)
- **Wire Codec (`PersistedFrame` / `GSP2_MAGIC` / `GFCPS1` frame contract)**:
  - Stores permanent `#N` wire-tagged fields `(permanent_tag, encoded_bytes)` in strictly ascending tag order (non-ascending tags fail closed).
  - Enforces hard DoS bounds: `MAX_PERSISTED_PAYLOAD_BYTES = 16 MiB` (`16 * 1024 * 1024`) and `MAX_PERSISTED_FIELDS = 65_536`.
- **Fence-Token Monotonicity**: `FenceTokenAuthority` rejects any stale resume token (`PersistedCpsError::StaleFenceToken { previous, observed }`), preventing split-brain zombie resumptions.
- **Idempotency-Key Epoch Hygiene**: `IdempotencyKeySchema` **MUST NOT** embed `code_epoch` (violations fail closed with `E-UPG-IDEMPOTENCY-EPOCH` / `DiagCode::EUpgIdempotencyEpoch`), ensuring retries across live upgrades deduplicate identically.

### 6.3 Axiom A2 Cross-Epoch Migration Lens (`crates/gift-effect/src/persisted_cps.rs` + `tcb/gift-mk-epoch-lens` `[Implemented]`)
- **Compatibility Classification**: `EpochCompatClassifier` classifies every state-machine schema evolution (`StateMachineSchema` V1 -> V2) into `EpochCompatClass` and selects a safe `UpgradeStrategy`.
- **Wall 2 TCB Lens Audit (`tcb/gift-mk-epoch-lens::verify_epoch_lens`)**:
  - Audits `EpochLens<V1, V2>` with `TagTransition::Map { from, to }` and `TagTransition::Tombstone { tag }`.
  - Rejects fail-closed on `NonMonotonicEpoch`, `EmptyConservationHash`, `ConservationHashMismatch`, `DuplicateV1Tag`, `DuplicateV2Tag`, `TombstoneReused`, `TombstoneDropped`, `UnmappedV1Tag`, `DuplicateTransition`, `UnknownV1SourceTag`, `UnknownV2TargetTag`, `DuplicateV2TargetTag`, or `MissingV2Tombstone`.
  - Returns an attested `EpochLensVerdict` sealed with a `gift_tcb_core::CoreReceipt` (Bit 7 in `mk_mask`).

---

## 7. Unified 3-Way Bit-Exact Differential Oracle (`crates/gift-runtime/src/diff_oracle.rs`)

### 7.1 Bit-Exact Semantic Equivalence Envelope (`[Implemented]`)
To guarantee that no optimization pass or backend lowering introduces miscompilation, Gift runs a unified differential oracle (`crates/gift-runtime/src/diff_oracle.rs`) comparing canonical `OracleOutcome { exit_code: i64, stdout: String, step_count: u64 }` records via `OracleOutcome::bit_exact_eq` (strict equality of `exit_code` and byte-for-byte `stdout`):

```text
                       ┌──► [Lane A] Unoptimized UpqVm (crates/gift-runtime/src/vm.rs)
                       │
  UpqModule ───────────┼──► [Lane B] Full-Opt UpqVm (SCCP/GVN/LICM + E-Graph + GCM)
                       │
                       ├──► [Lane C] Native Machine Code (ELF64 / Mach-O64 / PE64)
                       │
                       └──► [Lane D] Ejected Rust-0 compiled with `rustc --edition 2024 -O3`
                                              │
                                              ▼
                       compare_outcomes() -> DifferentialReport (Bit-Exact Parity)
                                              │ (on divergence)
                                              ▼
                       ddmin_minimize_bounded(..., DDMIN_MAX_ITERATIONS = 4_096)
```

### 7.2 Oracle Contracts & Automated Witness Minimization
1. **`run_vm_differential`**: Executes the unoptimized `UpqModule` on `UpqVm` (`DEFAULT_MAX_STEPS = 1_000_000`), clones and runs the full `gift-ir` optimization pipeline, re-executes on `UpqVm`, and compares via `compare_outcomes` (optionally accepting a third native/Rust-0 `OracleOutcome` for full 3-way and 4-way verification).
2. **Failure Reporting**: Any mismatch in `exit_code` or `stdout` produces a `DifferentialReport` identifying the exact diverging lane pair; miscompilation is treated as a P0 release blocker.
3. **Deterministic Delta Debugging (`ddmin_minimize` / `ddmin_minimize_bounded`)**: Automatically shrinks any failing input or IR node sequence to a 1-minimal reproducing witness within a deterministic iteration ceiling (`DDMIN_MAX_ITERATIONS = 4_096`).

---

## 8. Unified Mechanical Verification Gate Matrix

| Target / Subsystem | Primary Star-11 Crates | Wall 2 TCB Microkernels (`tcb/`) | Automated Verification Commands (Run Locally on Host Toolchain) |
| :--- | :--- | :--- | :--- |
| **Target 1: Native (`x86-64`, `AArch64`, `RV64`)** | `crates/gift-ir`, `crates/gift-codegen` | `gift-mk-mach-{x86,a64,rv64}`, `gift-mk-mpk-x86`, `gift-mk-crypto-ct`, `gift-verdict-mux` | `cargo test -p gift-ir -p gift-codegen --tests` |
| **Target 2: Ejectable Rust 2024 (`rust0`)** | `crates/gift-codegen`, `crates/gift-verify` | `gift-mk-src-za`, `gift-mk-memir`, `gift-tcb-core` | `cargo test -p gift-codegen rust0_masterpiece`; `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings <out>.rs`; `cargo clippy --all-targets -- -D warnings` |
| **Target 3: Wasm32 1.0 + WIT** | `crates/gift-codegen` (`wasm_emit.rs`, `polyglot_bindgen.rs`) | `gift-mk-mach-wasm` | `cargo test -p gift-codegen wasm_emit`; `cargo test -p gift-mk-mach-wasm` |
| **Target 4: SPIR-V 1.6 GPU** | `crates/gift-codegen` (`spirv_emit.rs`) | `gift-mk-gpu-spirv` | `cargo test -p gift-codegen spirv_emit`; `cargo test -p gift-mk-gpu-spirv` |
| **Target 5: Polyglot SDKs (TS / Py / Rust `GFABI1`)** | `crates/gift-codegen` (`polyglot_bindgen.rs`, `rust_bindgen.rs`, `abi_gfabi1.rs`) | `gift-tcb-core` | `cargo test -p gift-codegen polyglot_bindgen rust_bindgen abi_gfabi1` |
| **Target 6: `PersistedCps` & Axiom A2** | `crates/gift-effect` (`persisted_cps.rs`), `crates/gift-ir` (`liveness_layout.rs`) | `gift-mk-epoch-lens`, `gift-verdict-mux` | `cargo test -p gift-effect persisted_cps`; `cargo test -p gift-mk-epoch-lens` |
| **3-Way Differential Oracle** | `crates/gift-runtime` (`diff_oracle.rs`, `vm.rs`) | `gift-verdict-mux` | `cargo test -p gift-runtime diff_oracle` |
| **Workspace DAG & TCB SLOC Ceilings** | All 27 Star-11 crates | `bin/gift-verifier` (`--self-test`) | `just dag && just sloc && cargo test --workspace --locked` |
