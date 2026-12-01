# Gift Dual-Lane Anti-NIH Industrial Backend Architecture (`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE`)

- **Document ID**: `GIFT-ARCH-DUAL-LANE-ANTI-NIH-2026` · **Version**: `v0.2.0`
- **Architecture Layer**: Engineering Architecture Specification (`docs/architecture/`)
- **Normative Vocabulary**: RFC 2119 / RFC 8174 (`MUST`, `MUST NOT`, `SHALL`, `SHOULD`, `MAY`)
- **Authoritative Cross-References**:
  - Workspace manifest & crate graph (SSOT): [`Cargo.toml`](../../Cargo.toml)
  - Core constitution & direct-IR ABI: [`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [`spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`](../../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md)
  - System blueprint & single-spine pipeline: [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) · [`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md)
  - Rust-0 codegen & wheel-first reuse: [`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](./RUST0_MASTERPIECE_CODEGEN_STANDARD.md) · [`WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md`](./WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md)

## 1. Architectural Rationale: Dual-Lane Anti-NIH Separation

Building a production compiler faces a structural tension:

1. **Auditability and bootstrap independence** demand a tiny, zero-dependency, `#![forbid(unsafe_code)]` trusted base that can compile and verify artifacts in air-gapped environments without external C++ toolchains.
2. **Peak native throughput and multi-architecture maturity** require decades of industrial engineering in instruction selection, register allocation, auto-vectorization, and micro-architectural tuning—capabilities already solved by Bytecode Alliance Cranelift and `rustc`/LLVM.

Re-implementing LLVM from scratch inside Gift would violate Anti-NIH engineering discipline and bloat the compiler's maintenance surface. Conversely, making LLVM or Cranelift a mandatory compile-time dependency of the core compiler and verifier would destroy air-gapped auditability and inflate the Trusted Computing Base (TCB).

Gift resolves this tension through a **Three-Tier, Dual-Lane Anti-NIH Codegen Architecture** fed by a single deterministic middle-end (`gift-ir::pass_manager::PassManager`):

```text
                         +---------------------------------------------+
                         |   Frontend -> GPQ-SSA Spine (UpqModule)     |
                         +----------------------+----------------------+
                                                |
                                                v
                         +---------------------------------------------+
                         | Unified Single-Entry Middle-End             |
                         | gift-ir::pass_manager::PassManager          |
                         | (deterministic, BTreeMap-only, fail-closed) |
                         +-----+----------------+----------------+-----+
                               |                |                |
             +-----------------+                |                +-------------------+
             v                                  v                                    v
+-------------------------+      +-----------------------------+      +-----------------------------+
| TIER 1: Bootstrap Lane  |      | TIER 2A: Industrial Wheel   |      | TIER 2B: Industrial Wheel   |
| (Default, 0-dep)        |      | (--features                 |      | (giftc eject -> Rust-0)     |
| gift-codegen:           |      |  cranelift-backend)         |      | range_cert + structurizer + |
| x86_64, aarch64,        |      | cranelift-{codegen,frontend,|      | rust0_masterpiece           |
| riscv64, wasm_emit,     |      |  module,object} +           |      | (10,000 bps R01-R16)        |
| spirv_emit              |      | target-lexicon              |      | -> rustc -C opt-level=3     |
+------------+------------+      +--------------+--------------+      +--------------+--------------+
             |                                  |                                    |
             +----------------------------------+------------------------------------+
                                                |
                                                v
                         +---------------------------------------------+
                         | TIER 0: Air-Gapped Wall 2 TCB               |
                         | gift-tcb-core (<= 2,000 SLOC, 0-dep,        |
                         |   #![no_std], #![forbid(unsafe_code)])      |
                         | + 13 tcb/ micro-kernels & gift-verdict-mux  |
                         | Checks Tier 1 & Tier 2 outputs identically  |
                         +---------------------------------------------+
```

**Core Separation Invariant**: Gift builds in-house only what constitutes its semantic moat—the GPQ-SSA IR, deterministic middle-end, `VerifiedRange` proof erasure, structured Rust-0 synthesis, zero-dep bootstrap emitters, and the air-gapped Wall 2 verifier. Industrial native lowering and backend optimization are delegated to Cranelift and `rustc`/LLVM behind explicit feature/ejection boundaries.

## 2. Tier 0: Air-Gapped Wall 2 TCB (`gift-tcb-core` + `tcb/`)

Tier 0 is the independent verification island that bounds trust across all codegen lanes.

### 2.1 Hard Structural Constraints

`crates/gift-tcb-core` **MUST** satisfy all five invariants on every commit:

| Constraint | Requirement | Verified Baseline |
| :--- | :--- | :--- |
| **SLOC ceiling** | `<= 2,000` SLOC | `1,894` total lines across 5 files (`lib.rs`, `gfc3.rs`, `i256.rs`, `sha256.rs`, `mux_types.rs`) |
| **External dependencies** | `0` crates in `[dependencies]` | `0` (`crates/gift-tcb-core/Cargo.toml`) |
| **Standard library** | `#![no_std]` | Enforced at crate root (`crates/gift-tcb-core/src/lib.rs`) |
| **Memory safety** | `#![forbid(unsafe_code)]` | Enforced at crate root |
| **Determinism** | Zero wall-clock, RNG, or hash-seeded iteration | Fixed-width integer (`i256`) and SHA-256 primitives only |

### 2.2 Backend-Agnostic Verification & Micro-Kernel Topology

Tier 0 does not trust *how* an artifact was produced. Whether an executable, Wasm module, SPIR-V shader, or `GFC3` certificate came from Tier 1 (bootstrap) or Tier 2 (Cranelift / Rust-0), it **MUST** pass the identical independent checking pipeline composed of the 13 micro-kernels under `tcb/`:

- **Source & Memory IR**: `gift-mk-src-za`, `gift-mk-memir`
- **Machine & Target Checkers**: `gift-mk-mach-x86`, `gift-mk-mach-a64`, `gift-mk-mach-rv64`, `gift-mk-mach-wasm`, `gift-mk-gpu-spirv`
- **Domain & Security Kernels**: `gift-mk-epoch-lens`, `gift-mk-mmio-svd`, `gift-mk-rtic-srp`, `gift-mk-mpk-x86`, `gift-mk-crypto-ct`
- **Verdict Aggregation**: `gift-verdict-mux`

### 2.3 Evidence Lattice & Quarantine Rules

1. **Strict Evidence Total Order**: `EvidenceLevel` enforces `Trust (0) < Dst (1) < Proven (2)`. No Tier 1 or Tier 2 emitter **MAY** promote an artifact's evidence level; only Tier 0 independent verification may certify `Proven`.
2. **Acyclic Dependency Quarantine**: Tier 2 crates (`cranelift-*`, `target-lexicon`) and Zone C `sota-wheels` **MUST NOT** appear anywhere in the transitive dependency graph of `gift-tcb-core` or any `tcb/*` crate.

## 3. Unified Single-Entry `PassManager` (`gift-ir::pass_manager`)

Previously, optimization sequences were wired ad hoc across CLI entrypoints, native emitters, and Rust-0 ejection. To guarantee cross-lane semantic equivalence and eliminate pass-ordering drift, all middle-end transformations over `UpqModule` and `UpqFunctionArena` **MUST** execute through the single-entry `PassManager` in `crates/gift-ir/src/pass_manager.rs`.

### 3.1 Deterministic Canonical Pipeline

`PassManager` executes a fixed, fuel-bounded, deterministic sequence of passes using `BTreeMap` / `BTreeSet` exclusively (zero `HashMap` iteration):

| Stage | Module (`crates/gift-ir/src/`) | Responsibility | Consumed By |
| :--- | :--- | :--- | :--- |
| 1 | `cytron_ssa` | Dominance frontier & minimal SSA construction | All lanes |
| 2 | `sccp_gvn_licm` | Sparse conditional constant propagation, GVN, LICM | All lanes |
| 3 | `alias_escape_sroa` | Escape analysis & scalar replacement of aggregates (fail-closed `SroaRejectReason`) | All lanes |
| 4 | `egraph` | Fuel-bounded equality saturation & algebraic simplification | All lanes |
| 5 | `loop_opt` | Natural-loop canonicalization, unswitching, and strength reduction | All lanes |
| 6 | `polyhedral_vec` | Polyhedral / SLP vectorization planning | Tier 1, Tier 2A |
| 7 | `sea_of_nodes_gcm` | Global code motion & schedule-early/schedule-late placement | All lanes |
| 8 | `ipo_inliner` | Interprocedural call-graph inlining under bounded size budgets | All lanes |
| 9 | `jump_table_match` | Dense match-arm lowering to jump tables | All lanes |
| 10 | `liveness_layout` | Liveness intervals & cache-line field layout | Tier 1, Tier 2B |
| 11 | `repr_synth` | Automatic bitwidth & stable wire-tag representation synthesis | All lanes |
| 12 | `structurizer` | Dominance / post-dominator CFG-to-AST reconstruction (`IfElse`, `WhileLoop`, fail-closed `IrreducibleFallback`) | Tier 1 (`wasm_emit`), Tier 2B (`rust0_masterpiece`) |

### 3.2 Observability Symmetry & Profile Gates

- Every pass **MUST** support deterministic IR snapshot emission and structured pass statistics so any lane divergence can be bisected to a single pass.
- `PassManager` exposes explicit optimization profiles (`O0` / diagnostic, `O2` / balanced, `O3` / release) without altering semantic trap behavior (`R-01..R-03`).

## 4. Tier 1: Zero-Dep Bootstrap Lane (`gift-codegen` Default Build)

Tier 1 provides a self-contained, zero-external-dependency, `#![forbid(unsafe_code)]` compilation lane inside `crates/gift-codegen`. It guarantees that Gift can always compile programs to native executables, WebAssembly, and SPIR-V in air-gapped or bootstrap environments with zero external crates and zero `rustc` invocation.

### 4.1 Target Emitters & Support Infrastructure

- **Native ISA Emitters**: `x86_64.rs` (ELF64 via `elf64.rs`, PE64 via `pe64.rs`), `aarch64.rs` (ELF64 / Mach-O via `macho64.rs`), `riscv64.rs` (ELF64).
- **Portable & GPU Emitters**: `wasm_emit.rs` (Wasm32 1.0 binary), `spirv_emit.rs` (SPIR-V compute/shader binary).
- **Shared Lowering**: `ssa_graph_color.rs` (LexBFS-PEO chordal SSA register allocation as default fast path), `isel_sched.rs` (instruction selection and scheduling), `simd_native.rs`.

### 4.2 Wave 20–21 Codegen Optimizations

Tier 1 incorporates targeted, high-leverage machine-level optimizations while keeping total emitter complexity auditable:

1. **Compare-Branch Fusion**:
   - `x86_64`: Fuses compare + conditional jump (`cmp` + `jcc`) without materializing intermediate boolean registers.
   - `aarch64`: Fuses `CMP #imm12` + `B.cond`.
   - `riscv64`: Emits native single-instruction B-type compare-branch instructions (`BLT`, `BGE`, `BEQ`, `BNE`).
2. **Short-Immediate & `LEA` 3-Address Selection**:
   - `x86_64`: Uses 3-address `LEA` for non-destructive add/shift-add and elides immediate-only constant materializations.
   - `aarch64`: Uses `ADD`/`SUB #imm12` immediate forms.
   - `riscv64`: Uses `ADDI` immediate fusion.
3. **Conditional-Select Lowering (`CMOV` / `CSEL`)**:
   - Lowers pure short-diamond `Select` / branch-free conditional moves to `CMOVcc` (`x86_64`) and `CSEL` (`aarch64`) to avoid branch-misprediction penalties on predictable scalar selects.
4. **Tail-Call Elimination (TCE)**:
   - Converts eligible tail calls (self-recursive and ABI-compatible sibling calls with matching stack-argument frame requirements) into direct jumps after epilogue restoration, preventing unbounded stack growth.
5. **Leaf Frame Elision**:
   - Omits frame-pointer setup/teardown (`push rbp; mov rbp, rsp` / `stp x29, x30`) and stack allocation on leaf functions with zero register spills and zero local stack slots.
6. **Peephole & Wasm Stack-Machine Folding**:
   - Eliminates redundant register moves and unreachable epilogues across native targets.
   - Folds constant operands and applies `local.tee` stack-machine peephole passes in `wasm_emit.rs`.

### 4.3 Verified Compactness Baseline (`02_fib_compute.gift`)

Measured on `examples/v1_showcase/02_fib_compute.gift` (recursive Fibonacci, bit-exact exit status `42`, enforced by `crates/gift-codegen/tests/god_tier_e2e_parity.rs`):

| Target | Verified Output Size | Gate / Budget | Notable Reduction |
| :--- | :--- | :--- | :--- |
| **Wasm32 1.0** (`wasm_emit.rs`) | **`163 B`** | `< 16 KiB` (strict gate `<= 252 B`) | `252 B -> 163 B` (`-35.3%`) |
| **Linux x86-64 ELF64** (`x86_64.rs`) | **`4,369 B`** | `<= 4,513 B` (`.text <= 417 B`) | `4,513 B -> 4,369 B` (`-144 B`, `-34.5% .text`) |
| **AArch64 ELF64** (`aarch64.rs`) | **`4,484 B`** | `< 6 KiB` | `4,608 B -> 4,484 B` (`-124 B`) |

### 4.4 Honest Engineering Ceiling of Tier 1

Tier 1 is intentionally scoped as a compact, deterministic bootstrap and edge/Wasm lane. It does **not** attempt to replicate full-scale LLVM loop vectorization, complex register coalescing under extreme pressure, or CPU-specific instruction scheduling tables. Workloads requiring peak native optimization route to Tier 2.

## 5. Tier 2: Industrial Wheel Lanes

Tier 2 delegates heavy native machine-code generation to proven industrial compiler backends without compromising Gift's semantic invariants or Tier 0 verification boundary.

### 5.1 Lane 2A: Bytecode Alliance Cranelift (`--features cranelift-backend`)

Lane 2A integrates the Bytecode Alliance Cranelift compiler stack as an **opt-in Cargo feature** on `gift-codegen`:

```toml
# Opt-in industrial wheel feature (disabled in default 0-dep workspace builds)
[features]
cranelift-backend = [
  "dep:cranelift-codegen",
  "dep:cranelift-frontend",
  "dep:cranelift-module",
  "dep:cranelift-object",
  "dep:target-lexicon",
]
```

- **What Cranelift Supplies**:
  - **ISLE** (Instruction Selection / Lowering Expressions) term-rewriting instruction selection across `x86_64`, `aarch64`, and `riscv64`.
  - **`regalloc2`** industrial SSA register allocator with live-range splitting, coalescing, and spill-slot reuse.
  - **Fast native compile times** and standard relocatable object emission (`cranelift-object` + `target-lexicon`) without carrying an LLVM C++ toolchain dependency.
- **Lowering Boundary**:
  - Consumes post-`PassManager` `UpqModule` GPQ-SSA functions and lowers each basic block into CLIF IR via `cranelift-frontend::FunctionBuilder`.
  - Emits native object files via `cranelift-module` / `cranelift-object`.
- **Mandatory Semantic Preservation (`R-01..R-03`)**:
  - **R-01 (Integer Overflow)**: Explicitly lowers `OverflowPolicy::TrapOnOverflow`, `Saturating`, and `WrappingExplicit` to exact CLIF overflow-checked or wrapping instructions; never relies on undefined signed overflow.
  - **R-02 (Canonical NaN)**: Enforces IEEE-754 quiet NaN canonicalization (`0x7FF8_0000_0000_0000` for `f64`, `0x7FC0_0000` for `f32`) at observable bit boundaries.
  - **R-03 (Canonical Trap Codes)**: Maps Gift `TrapCode` (`0x0010..=0x0015`) deterministically to CLIF `TrapCode::user(...)` so runtime trap diagnostics match Tier 1 and `UpqVm`.

### 5.2 Lane 2B: Handcrafted Rust-0 Ejection (`giftc eject`)

Lane 2B emits a standalone, human-readable, 3-Zone acyclic Rust 2024 workspace and delegates final native optimization (inlining, SIMD auto-vectorization, PGO/LTO, target micro-architecture tuning) to **`rustc -C opt-level=3` (LLVM)**.

Gift's in-house moat executes *before* `rustc` is invoked:

1. **Proof-Driven Range Synthesis (`crates/gift-verify/src/range_cert.rs`)**:
   - Runs deterministic, fail-closed `i128` closed-interval propagation over `UpqFunctionArena` (backed by `gift_ir::unified_kernel::ClosedInterval`).
   - Triggers on-demand local CEGAR packed-octagon refinement (`±x ± y <= c`, bounded by `DEFAULT_OCTAGON_FUEL = 4_096`, max `24` variables) only where scalar intervals cannot discharge a relational bound.
   - Emits domain-hashed (`GFC3-RNG-V1`) `VerifiedRange` certificates.
2. **Structured Control-Flow Recovery (`crates/gift-ir/src/structurizer.rs`)**:
   - Reconstructs idiomatic `IfElse` and `WhileLoop` ASTs from flat GPQ-SSA CFGs using `DomTree` dominance, immediate post-dominator merge detection, and natural-loop analysis.
   - Fails closed via `StructuredResult::IrreducibleFallback` on irreducible CFGs rather than emitting unsound control flow.
3. **Masterpiece Rust-0 Synthesis & Proof Erasure (`crates/gift-codegen/src/rust0_masterpiece.rs`)**:
   - Executes the 9-pass 3-Zone emitter under `#![forbid(unsafe_code)]`, zero `#[allow(...)]`, and deterministic `BTreeMap` ordering.
   - **Wall 2 `VerifiedRange` Proof Erasure**: Arithmetic operations backed by valid `VerifiedRange` certificates proving absence of signed 64-bit overflow or division-by-zero lower to branchless wrapping operations annotated with their `proof_cert_id`; unproven operations fail closed to checked arithmetic.
   - Performs single-use expression inlining, idiomatic literal formatting, and demand-driven dead-scaffolding pruning.
   - **16-Rule Static Quality Gate (`R01–R16`)**: `audit_rust0_masterpiece` enforces `10,000 bps` (`16/16` rules) before writing ejected files, targeting `0` warnings under `rustc --edition 2024 -C opt-level=3 -D warnings` and `clippy::pedantic`.
4. **Effect-Pruned Zone C Wheels (`crates/gift-codegen/src/sota_wheels_synth.rs`)**:
   - Optional `--sota-wheels` attaches audited ecosystem crates strictly into `host_runtime/Cargo.toml` based on static effect rows, keeping `core_domain` dependency-free and `#![forbid(unsafe_code)]`.

## 6. Cross-Lane Comparison & Selection Matrix

| Dimension | Tier 0: Wall 2 TCB | Tier 1: Bootstrap Lane | Tier 2A: Cranelift | Tier 2B: Rust-0 (`giftc eject`) |
| :--- | :--- | :--- | :--- | :--- |
| **Crate / Entry** | `gift-tcb-core` + `tcb/*` | `gift-codegen` (default) | `gift-codegen --features cranelift-backend` | `giftc eject` -> `rustc` (LLVM) |
| **External Deps** | `0` (`#![no_std]`) | `0` | 5 Bytecode Alliance crates | `rustc`/LLVM (external toolchain) + optional Zone C wheels |
| **Primary Role** | Independent verification island | Air-gapped bootstrap, ultra-compact Wasm/ELF/SPIR-V | Fast industrial native dev/release builds without LLVM | Peak native throughput, human-auditable Rust ejection |
| **Codegen Engine** | N/A (checker only) | In-house emitters + LexBFS-PEO | ISLE + `regalloc2` | `range_cert` + `structurizer` + `rust0_masterpiece` + LLVM `-O3` |
| **Target Footprint** | `<= 2,000` SLOC core (`1,894` actual) | `163 B` Wasm / `4,369 B` ELF64 (`02_fib_compute`) | Standard native object code | LLVM `-O3` native binary |
| **Wall 2 Checked** | Is the checker | Yes (mandatory) | Yes (mandatory) | Yes (`VerifiedRange` + `R01–R16` `10,000 bps`) |

**Differential Equivalence Rule**: For any deterministic Zone A/B program, execution results and canonical trap codes (`0x0010..=0x0015`) **MUST** agree bit-for-bit across `UpqVm`, Tier 1, Tier 2A (Cranelift), and Tier 2B (`rustc -C opt-level=3`). Any divergence is a P0 compiler defect.

## 7. Honest Proof-Tier Boundaries (L1 / L2 / L3) & Threat Model

Gift strictly distinguishes what is mathematically proved from what is checked per build or empirically tested. Conflating these tiers is forbidden.

| Proof Tier | Scope in Gift | Concrete Status | What It Does **NOT** Prove |
| :--- | :--- | :--- | :--- |
| **L1 — Abstract Model Proof** | Standalone Lean 4 formalization (`93` modules, `1,736` theorems, `0 sorry`) covering core IR semantics, type/effect algebra, and cost/refinement laws. | **Established** | Does **NOT** prove that the Rust implementations of `gift-ir`, `gift-codegen`, Cranelift, or `rustc`/LLVM faithfully implement the Lean 4 model (**Model-Code Drift** remains possible). |
| **L2 — Exported VC / Per-Build Verification** | Per-artifact `GFC3` certificates, `VerifiedRange` `i128` interval proofs, `R01–R16` (`10,000 bps`) static audits, and independent Tier 0 Wall 2 micro-kernel checks (`<= 2,000` SLOC `gift-tcb-core`). | **Established & Enforced** | Covers only properties explicitly encoded in Wall 2 micro-kernels and `VerifiedRange`; does **NOT** prove full functional equivalence of arbitrary machine-code instruction sequences emitted by Cranelift or LLVM. |
| **L3 — Certified Refinement / Translation Validation** | Machine-checked end-to-end semantic preservation from GPQ-SSA through instruction selection and register allocation to final machine code (CompCert / CakeML / verified-ISLE class). | **Not Yet Achieved** | Currently open for Tier 1, Tier 2A (Cranelift), and Tier 2B (`rustc`/LLVM). No claim of L3 closure **MAY** be made until machine-checked translation validation exists for a target lane. |

### 7.1 Explicit Threat Model & Mitigations for Unverified Backend Code

Because L3 certified refinement is not yet achieved, a miscompilation bug in Tier 1, Cranelift (`regalloc2`/ISLE), or LLVM (`rustc -C opt-level=3`) could theoretically violate semantic preservation. Gift mitigates this risk through defense in depth rather than pretending the risk is zero:

1. **Tier 0 Wall 2 Check**: Every compiled artifact is checked by the air-gapped, `0`-dep, `#![forbid(unsafe_code)]` Wall 2 island for structural, memory-safety, ABI, and certificate invariants.
2. **Multi-Lane Differential Compilation**: High-assurance builds can cross-check `UpqVm`, Tier 1, Tier 2A (Cranelift), and Tier 2B (`rustc`/LLVM) against the same `PassManager`-normalized `UpqModule`, making correlated miscompilations across three independent code generators (in-house, Cranelift, LLVM) vastly less likely to escape detection.
3. **Supply-Chain Isolation**: Because Tier 2A (`cranelift-backend`) is strictly opt-in and excluded from Tier 0 and default builds, security-critical environments can audit and run the `0`-dep Tier 0 + Tier 1 stack independently of external crate ecosystems.
