# Gift Dual-Lane Anti-NIH Industrial Backend Architecture (`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE`)

- **Document ID**: `GIFT-ARCH-DUAL-LANE-ANTI-NIH-2026` · **Version**: `v0.2.0` (Wave 22 — Full Anti-NIH Industrial Wheel Stack)
- **Architecture Layer**: Engineering Architecture Specification (`docs/architecture/`)
- **Normative Vocabulary**: RFC 2119 / RFC 8174 (`MUST`, `MUST NOT`, `SHALL`, `SHOULD`, `MAY`)
- **Authoritative Cross-References**:
  - Workspace manifest & crate graph (SSOT): [`Cargo.toml`](../../Cargo.toml)
  - Core constitution & direct-IR ABI: [`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [`spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`](../../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md)
  - System blueprint & single-spine pipeline: [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) · [`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md)
  - Rust-0 codegen & wheel-first reuse: [`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](./RUST0_MASTERPIECE_CODEGEN_STANDARD.md) · [`WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md`](./WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md)

## 1. Architectural Rationale: Full Anti-NIH Wheel Separation

Building a production compiler faces a structural tension:

1. **Auditability and verification independence** demand a tiny, zero-dependency, `#![no_std]`, `#![forbid(unsafe_code)]` Trusted Computing Base (TCB) that verifies artifacts in air-gapped environments without trusting external crates or compiler backends.
2. **Industrial codegen, tooling, and ecosystem quality** require decades of battle-tested engineering in instruction selection (`ISLE`), register allocation (`regalloc2`), Wasm binary encoding/validation, equality saturation, cryptographic hashing, LSP protocol types, CLI UX, and runtime crates.

Re-implementing LLVM, Cranelift, `egg`, `wasm-encoder`, or `lsp-types` from scratch inside Gift violates Anti-NIH discipline and bloats maintenance surface. Conversely, letting external crates leak into the Wall 2 verifier would destroy air-gapped auditability and inflate the TCB.

Wave 22 resolves this cleanly by enabling the **Full Anti-NIH Industrial Wheel Stack by default** across Wall 1 Tier-2 compiler and tooling crates (`gift-ir`, `gift-codegen`, `gift-lsp`, `gift-ops-core`, `giftc`), while keeping **Tier 0 Wall 2 TCB** strictly **0 external dependencies**, `#![no_std]`, `#![forbid(unsafe_code)]`, and air-gapped (and preserving `--no-default-features` for a 0-dep Tier-1 bootstrap build):

```text
   +-----------------------------------------------------------------------+
   | Wall 1 Tooling & Front-End (Default Industrial Wheels)                |
   | gift-lsp:   lsp-types + serde_json + serde                            |
   | gift-ops:   serde + toml                                              |
   | giftc CLI:  clap + miette                                             |
   +-----------------------------------+-----------------------------------+
                                       |
                                       v
   +-----------------------------------------------------------------------+
   | Unified Single-Entry Middle-End (gift-ir::pass_manager::PassManager)  |
   | Deterministic BTreeMap-only pipeline + UW PLSE `egg` E-Graph + `blake3`|
   +-------------------+---------------------------+-----------------------+
                       |                           |                       |
                       v                           v                       v
   +--------------------------+  +------------------------------+  +---------------------------+
   | TIER 1: Bootstrap Lane   |  | TIER 2A: Industrial Wheels   |  | TIER 2B: Rust-0 Ejection  |
   | (--no-default-features,  |  | (Enabled by Default)         |  | (giftc eject -> Rust 2024)|
   |  0 external deps)        |  | • Native multi-arch:         |  | • range_cert + structurizer|
   | gift-codegen in-house:   |  |   cranelift-{codegen,        |  |   + rust0_masterpiece     |
   | x86_64, aarch64,         |  |   frontend,module,object} +  |  |   (10,000 bps R01-R16)    |
   | riscv64, wasm_emit,      |  |   target-lexicon + object    |  | • rustc -C opt-level=3    |
   | spirv_emit               |  |   (ISLE + regalloc2)         |  | • Zone C ejected runtime: |
   |                          |  | • Wasm32 lane:               |  |   21/21 effect-pruned     |
   |                          |  |   wasm-encoder + wasmparser  |  |   Zone C industrial wheels|
   |                          |  |   (163 B on 02_fib_compute)  |  |                           |
   +-------------+------------+  +--------------+---------------+  +-------------+-------------+
                 |                              |                                |
                 +------------------------------+--------------------------------+
                                                | (untrusted artifact + GFC3-v1 cert)
  ══════════════════════════════════════════════╪════════ WALL 1 / WALL 2 BOUNDARY ═════════════
                                                v
   +-----------------------------------------------------------------------+
   | TIER 0: Air-Gapped Wall 2 TCB (0 External Deps, Air-Gapped)           |
   | gift-tcb-core (<= 2,000 SLOC, #![no_std], #![forbid(unsafe_code)])    |
   | + 12 tcb/gift-mk-* micro-kernels + tcb/gift-verdict-mux               |
   | + bin/gift-verifier (302 KB stripped / 132 KB xz release binary)      |
   | Checks Tier 1, Tier 2A, and Tier 2B outputs identically               |
   +-----------------------------------------------------------------------+
```

**Core Separation Invariant**: Gift builds in-house only its semantic moat—the 21-word LL(1) frontend, 128-bit GPQ-SSA IR, deterministic `PassManager`, `VerifiedRange` proof erasure, structured Rust-0 synthesis, 0-dep bootstrap emitters, and the air-gapped Wall 2 TCB. Industrial native lowering, Wasm binary encoding/validation, E-Graph saturation, BLAKE3 hashing, LSP/TOML/JSON/CLI plumbing, and Zone C runtime services are delegated to audited ecosystem wheels.

## 2. Tier 0: Air-Gapped Wall 2 TCB (`gift-tcb-core` + `tcb/` + `gift-verifier`)

Tier 0 is the independent verification island that bounds trust across all compiler and codegen lanes. Enabling the Wave 22 industrial wheel stack in Wall 1 **MUST NOT** alter a single dependency edge of Tier 0.

### 2.1 Hard Structural Constraints

`crates/gift-tcb-core`, all 13 `tcb/*` crates, and `bin/gift-verifier` **MUST** satisfy every invariant below on every commit:

| Constraint | Requirement | Verified Baseline |
| :--- | :--- | :--- |
| **External dependencies** | Strictly `0` external crates in `[dependencies]` | **`0`** across `gift-tcb-core`, 12 `tcb/gift-mk-*`, `gift-verdict-mux`, and `bin/gift-verifier` |
| **Core SLOC ceiling** | `<= 2,000` SLOC | `1,695` SLOC (`crates/gift-tcb-core`, out-degree `0`) |
| **Verifier binary footprint** | Standalone air-gapped binary | **`302 KB`** stripped / `132 KB` xz (`bin/gift-verifier`, `0` paths from `giftc`) |
| **Standard library** | `#![no_std]` | Enforced at crate root for `gift-tcb-core` and all 13 `tcb/*` crates |
| **Memory safety** | `#![forbid(unsafe_code)]` | Enforced at crate root across all Tier 0 crates |
| **Determinism** | Zero wall-clock, RNG, or hash-seeded iteration | Fixed-width integer (`i256`) and SHA-256 primitives only |

### 2.2 Backend-Agnostic Verification & Micro-Kernel Topology

Tier 0 does not trust *how* an artifact was produced. Whether an executable, Wasm module, SPIR-V shader, or `GFC3` certificate came from Tier 1 (0-dep bootstrap), Tier 2A (Cranelift / `wasm-encoder`), or Tier 2B (Rust-0 / LLVM), it **MUST** pass the identical independent checking pipeline composed of the 12 `tcb/gift-mk-*` micro-kernels and `tcb/gift-verdict-mux`:

- **Source & Memory IR**: `gift-mk-src-za`, `gift-mk-memir`
- **Machine & Target Checkers**: `gift-mk-mach-x86`, `gift-mk-mach-a64`, `gift-mk-mach-rv64`, `gift-mk-mach-wasm`, `gift-mk-gpu-spirv`
- **Domain & Security Kernels**: `gift-mk-epoch-lens`, `gift-mk-mmio-svd`, `gift-mk-rtic-srp`, `gift-mk-mpk-x86`, `gift-mk-crypto-ct`
- **Verdict Aggregation**: `gift-verdict-mux` (fail-closed)

### 2.3 Evidence Lattice & Quarantine Rules

1. **Strict Evidence Total Order**: `EvidenceLevel` enforces `Trust (0) < Dst (1) < Proven (2)`. No Wall 1 emitter or wheel **MAY** promote an artifact's evidence level; only Tier 0 independent verification may certify `Proven`.
2. **Acyclic Dependency Quarantine**: No Wall 1 industrial wheel (`cranelift-*`, `target-lexicon`, `object`, `wasm-encoder`, `wasmparser`, `egg`, `blake3`, `lsp-types`, `serde`, `serde_json`, `toml`, `clap`, `miette`) and no Zone C industrial wheels crate **MAY** appear anywhere in the transitive dependency graph of `gift-tcb-core`, `tcb/*`, or `bin/gift-verifier`.

## 3. Unified Single-Entry `PassManager` & Middle-End Wheels (`gift-ir`)

All middle-end transformations over `UpqModule` and `UpqFunctionArena` **MUST** execute through the single-entry `PassManager` in `crates/gift-ir/src/pass_manager.rs` so that Tier 1, Tier 2A, and Tier 2B observe identical post-optimization IR.

### 3.1 Wave 22 Middle-End & Crypto Wheels (Enabled by Default)

`crates/gift-ir` enables `industrial-wheels` by default:

```toml
[features]
default = ["industrial-wheels"]
industrial-wheels = ["dep:egg", "dep:blake3"]
```

- **UW PLSE `egg` (`0.9`)**: Powers fuel-bounded E-Graph equality saturation and algebraic rewrite extraction in Stage 4 (`egraph`), replacing ad-hoc hand-rolled congruence closure while preserving deterministic cost extraction.
- **`blake3` (`1.5`)**: Provides high-throughput cryptographic content hashing for IR artifacts, incremental cache keys, and deterministic digests inside Wall 1 (Wall 2 TCB continues to use its internal 0-dep `#![no_std]` SHA-256 implementation).
- **Air-Gapped Fallback**: Building `gift-ir` with `--no-default-features` disables `egg` and `blake3` cleanly for 0-dep bootstrap environments.

### 3.2 Deterministic Canonical Pipeline

`PassManager` executes a fixed, fuel-bounded, deterministic sequence of passes using `BTreeMap` / `BTreeSet` exclusively (zero `HashMap` iteration):

| Stage | Module (`crates/gift-ir/src/`) | Responsibility | Consumed By |
| :--- | :--- | :--- | :--- |
| 1 | `cytron_ssa` | Dominance frontier & minimal SSA construction | All lanes |
| 2 | `sccp_gvn_licm` | Sparse conditional constant propagation, GVN, LICM | All lanes |
| 3 | `alias_escape_sroa` | Escape analysis & scalar replacement of aggregates (fail-closed `SroaRejectReason`) | All lanes |
| 4 | `egraph` | Fuel-bounded equality saturation & algebraic simplification (`egg` by default) | All lanes |
| 5 | `loop_opt` | Natural-loop canonicalization, unswitching, and strength reduction | All lanes |
| 6 | `polyhedral_vec` | Polyhedral / SLP vectorization planning | Tier 1, Tier 2A |
| 7 | `sea_of_nodes_gcm` | Global code motion & schedule-early/schedule-late placement | All lanes |
| 8 | `ipo_inliner` | Interprocedural call-graph inlining under bounded size budgets | All lanes |
| 9 | `jump_table_match` | Dense match-arm lowering to jump tables | All lanes |
| 10 | `liveness_layout` | Liveness intervals & cache-line field layout | Tier 1, Tier 2B |
| 11 | `repr_synth` | Automatic bitwidth & stable wire-tag representation synthesis | All lanes |
| 12 | `structurizer` | Dominance / post-dominator CFG-to-AST reconstruction (`IfElse`, `WhileLoop`, fail-closed `IrreducibleFallback`) | Tier 1 (`wasm_emit`), Tier 2A (`wasm-wheels`), Tier 2B (`rust0_masterpiece`) |

### 3.3 Observability Symmetry & Profile Gates

- Every pass **MUST** support deterministic IR snapshot emission and structured pass statistics so any cross-lane divergence can be bisected to a single pass.
- `PassManager` exposes explicit optimization profiles (`O0` / diagnostic, `O2` / balanced, `O3` / release) without altering semantic trap behavior (`R-01..R-03`).

## 4. Tier 1: Zero-Dep Bootstrap Lane (`--no-default-features`)

Tier 1 provides a self-contained, zero-external-dependency, `#![forbid(unsafe_code)]` compilation lane inside `crates/gift-codegen` when built with `--no-default-features`. It guarantees that Gift can always bootstrap and compile programs to native executables, WebAssembly, and SPIR-V in air-gapped environments with zero external crates and zero `rustc` invocation.

### 4.1 Target Emitters & Wave 20–21 Optimizations

- **Native ISA Emitters**: `x86_64.rs` (ELF64 via `elf64.rs`, PE64 via `pe64.rs`), `aarch64.rs` (ELF64 / Mach-O via `macho64.rs`), `riscv64.rs` (ELF64).
- **Portable & GPU Emitters**: `wasm_emit.rs` (Wasm32 1.0 binary), `spirv_emit.rs` (SPIR-V compute/shader binary).
- **Shared Lowering**: `ssa_graph_color.rs` (LexBFS-PEO chordal SSA register allocation), `isel_sched.rs`, `simd_native.rs`.
- **Machine-Level Passes**: Compare-branch fusion (`cmp`+`jcc` / `CMP #imm12`+`B.cond` / RISC-V B-type), short-immediate & `LEA` 3-address selection, conditional-select lowering (`CMOVcc` / `CSEL`), tail-call elimination (TCE), leaf frame elision, and Wasm `local.tee` stack-machine folding.

### 4.2 Verified Compactness Baseline (`02_fib_compute.gift`)

Measured on `examples/v1_showcase/02_fib_compute.gift` (recursive Fibonacci, bit-exact exit status `42`, enforced by `crates/gift-codegen/tests/god_tier_e2e_parity.rs`):

| Target | Verified Output Size | Gate / Budget | Notable Reduction |
| :--- | :--- | :--- | :--- |
| **Wasm32 1.0** (`wasm-encoder` + `wasmparser` / `wasm_emit.rs`) | **`163 B`** | `< 16 KiB` (strict gate `<= 252 B`) | `252 B -> 163 B` (`-35.3%`) |
| **Linux x86-64 ELF64** (`x86_64.rs`) | **`4,369 B`** | `<= 4,513 B` (`.text <= 417 B`) | `4,513 B -> 4,369 B` (`-144 B`, `-34.5% .text`) |
| **AArch64 ELF64** (`aarch64.rs`) | **`4,484 B`** | `< 6 KiB` | `4,608 B -> 4,484 B` (`-124 B`) |

### 4.3 Honest Engineering Ceiling of Tier 1

Tier 1 is intentionally scoped as a compact, deterministic bootstrap and edge lane. It does **not** replicate industrial register coalescing under extreme pressure, full-scale auto-vectorization, or CPU-specific scheduling tables. Production workloads use Tier 2 (enabled by default).

## 5. Tier 2: Wave 22 Full Anti-NIH Industrial Wheel Stack (Enabled by Default)

Wave 22 promotes the complete industrial wheel stack to **default-enabled** across Wall 1 Tier-2 compiler and tooling crates, eliminating NIH maintenance overhead while keeping every wheel isolated behind feature flags and strictly outside Wall 2 TCB.

### 5.1 Complete Wave 22 Wheel Inventory

| Subsystem | Crate(s) | Default Feature | Industrial Wheels Enabled by Default |
| :--- | :--- | :--- | :--- |
| **Native Multi-Arch Backend** | `crates/gift-codegen` | `cranelift-backend` (opt-in `cranelift-cross`) | Bytecode Alliance `cranelift-codegen` (`0.116`, `host-arch` default; `cranelift-cross` adds `x86`/`arm64`/`riscv64`), `cranelift-frontend` (`0.116`), `cranelift-module` (`0.116`), `cranelift-object` (`0.116`), `target-lexicon` (`0.13`), `object` (`0.36`) |
| **Wasm32 Lane** | `crates/gift-codegen` | `wasm-wheels` | Bytecode Alliance `wasm-encoder` (`0.225`), `wasmparser` (`0.225`) |
| **Middle-End & Crypto** | `crates/gift-ir` | `industrial-wheels` | UW PLSE `egg` (`0.9`) E-Graph, `blake3` (`1.5`) |
| **LSP Protocol & Wire** | `crates/gift-lsp` | `industrial-lsp` | `lsp-types` (`0.97`), `serde_json` (`1`), `serde` (`1`) |
| **Ops & Manifests** | `crates/gift-ops-core` | `industrial-ops` | `serde` (`1`), `toml` (`0.8`) |
| **Compiler CLI & Diagnostics** | `bin/giftc` (`<= 3.1 MB` stripped) | `industrial-cli` | `clap` (`4`, `derive`), `miette` (`7`, `default-features = false`, `features = ["fancy-no-backtrace"]`) |
| **Zone C Ejected Runtime** | `giftc eject` (`sota_wheels_synth.rs`) | effect-pruned | **21/21** effect-pruned Zone C industrial wheels in `host_runtime/Cargo.toml` |
| **Wall 2 TCB (Air-Gapped)** | `gift-tcb-core`, 12 `tcb/gift-mk-*`, `gift-verdict-mux`, `bin/gift-verifier` | *(none)* | **Strictly `0` external dependencies** (`#![no_std]`, `#![forbid(unsafe_code)]`, `302 KB` stripped / `132 KB` xz verifier binary) |

### 5.2 Lane 2A: Native Multi-Arch Backend — Bytecode Alliance Cranelift

`crates/gift-codegen` enables both Cranelift and Wasm industrial wheels by default:

```toml
[features]
default = ["cranelift-backend", "wasm-wheels"]
cranelift-backend = [
    "dep:cranelift-codegen",
    "dep:cranelift-frontend",
    "dep:cranelift-module",
    "dep:cranelift-object",
    "dep:target-lexicon",
    "dep:object",
]
cranelift-cross = [
    "cranelift-backend",
    "cranelift-codegen/x86",
    "cranelift-codegen/arm64",
    "cranelift-codegen/riscv64",
]
wasm-wheels = ["dep:wasm-encoder", "dep:wasmparser"]
```

- **CLI Targets**: Default `giftc` (`<= 3.1 MB` stripped / `<= 1.2 MB` xz) compiles host-arch Cranelift (`--target cranelift`) with `cranelift-codegen` `default-features = false, features = ["std", "host-arch"]` for lean binary size. Cross-arch targets (`--target cranelift-aarch64`, `--target cranelift-riscv64`) are enabled on demand with `--features cranelift-cross`.
- **What Cranelift + `object` Supply**:
  - **ISLE** (Instruction Selection / Lowering Expressions) term-rewriting instruction selection across `x86_64`, `aarch64`, and `riscv64`.
  - **`regalloc2`** industrial SSA register allocator with live-range splitting, coalescing, and spill-slot reuse.
  - **Standard object emission & inspection** via `cranelift-object`, `target-lexicon`, and `object` without carrying an LLVM C++ toolchain dependency.
- **Lowering Boundary**: Consumes post-`PassManager` `UpqModule` GPQ-SSA functions, lowers each basic block into CLIF IR via `cranelift-frontend::FunctionBuilder`, and emits standard relocatable object files via `cranelift-module` / `cranelift-object`.
- **Mandatory Semantic Preservation (`R-01..R-03`)**:
  - **R-01 (Integer Overflow)**: Explicitly lowers `OverflowPolicy::TrapOnOverflow`, `Saturating`, and `WrappingExplicit` to exact CLIF overflow-checked or wrapping instructions; never relies on undefined signed overflow.
  - **R-02 (Canonical NaN)**: Enforces IEEE-754 quiet NaN canonicalization (`0x7FF8_0000_0000_0000` for `f64`, `0x7FC0_0000` for `f32`) at observable bit boundaries.
  - **R-03 (Canonical Trap Codes)**: Maps Gift `TrapCode` (`0x0010..=0x0015`) deterministically to CLIF `TrapCode::user(...)` so runtime trap diagnostics match Tier 1 and `UpqVm`.

### 5.3 Wasm32 Industrial Wheel Lane (`wasm-encoder` + `wasmparser`)

The default `wasm-wheels` feature pairs Bytecode Alliance `wasm-encoder` (`0.225`) with `wasmparser` (`0.225`):

- **Spec-Compliant Encoding**: Emits canonical Wasm32 1.0 sections (type, function, export, code) directly via `wasm-encoder`, eliminating hand-rolled LEB128/section-framing drift.
- **Immediate Structural Validation**: Every emitted Wasm32 binary is validated by `wasmparser::Validator` before leaving `gift-codegen`, catching type/stack/encoding defects at compile time before Tier 0 `gift-mk-mach-wasm` verification.
- **Verified Compactness**: Produces **`163 B`** verified Wasm32 output on `examples/v1_showcase/02_fib_compute.gift`.

### 5.4 Tooling, LSP, Ops, & CLI Wheels (`gift-lsp`, `gift-ops-core`, `giftc`)

- **`gift-lsp` (`industrial-lsp`, default)**: Uses `lsp-types` (`0.97`) + `serde_json` (`1`) + `serde` (`1`) for spec-accurate Language Server Protocol types and JSON-RPC serialization rather than hand-written JSON formatting.
- **`gift-ops-core` (`industrial-ops`, default)**: Uses `serde` (`1`) + `toml` (`0.8`) for manifest, lockfile, and supply-chain configuration parsing.
- **`bin/giftc` (`industrial-cli`, default, `<= 3.1 MB` stripped)**: Uses `clap` (`4`, `derive`) for structured CLI argument parsing/help generation and `miette` (`7`, `default-features = false`, `features = ["fancy-no-backtrace"]`) for lean, span-annotated source diagnostics.

### 5.5 Lane 2B: Handcrafted Rust-0 Ejection (`giftc eject`) & Zone C Runtime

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
   - **16-Rule Static Quality Gate (`R01–R16`)**: `audit_rust0_masterpiece` enforces `10,000 bps` (`16/16` rules) before writing ejected files, targeting `0` warnings under `rustc --edition 2024 -C opt-level=3 -D warnings` and `clippy::pedantic`.
4. **Effect-Pruned Zone C Runtime (`crates/gift-codegen/src/sota_wheels_synth.rs`)**:
   - Attaches **21/21 effect-pruned Zone C industrial wheels** strictly into `host_runtime/Cargo.toml` (Zone C) driven by static capability/effect rows—only emitting the crates a program's effects actually require—while keeping `core_domain` (Zone A/B) dependency-free and `#![forbid(unsafe_code)]`.

## 6. Cross-Lane Comparison & Selection Matrix

| Dimension | Tier 0: Wall 2 TCB | Tier 1: Bootstrap Lane | Tier 2A: Cranelift & Wasm Wheels | Tier 2B: Rust-0 (`giftc eject`) |
| :--- | :--- | :--- | :--- | :--- |
| **Crate / Entry** | `gift-tcb-core` + 12 `tcb/gift-mk-*` + `gift-verifier` | `gift-codegen --no-default-features` | `gift-codegen` (default: `cranelift-backend` + `wasm-wheels`) | `giftc eject` -> `rustc` (LLVM) |
| **External Deps** | Strictly **`0`** (`#![no_std]`, air-gapped) | **`0`** (air-gapped bootstrap) | 6 Cranelift/`object` + 2 Wasm Bytecode Alliance crates | `rustc`/LLVM + **21/21** effect-pruned Zone C industrial wheels |
| **Primary Role** | Independent verification island | Air-gapped 0-dep bootstrap, compact ELF/PE/Mach-O/SPIR-V | Host-arch native (`--target cranelift`; `--features cranelift-cross` for `aarch64`/`riscv64`) & validated Wasm32 | Peak LLVM `-O3` throughput, human-auditable Rust 2024 ejection |
| **Codegen Engine** | N/A (checker only) | In-house emitters + LexBFS-PEO | `ISLE` + `regalloc2` + `wasm-encoder` / `wasmparser` | `range_cert` + `structurizer` + `rust0_masterpiece` + LLVM `-O3` |
| **Verified Footprint** | `1,695 / 2,000` SLOC core · **`302 KB`** `gift-verifier` (`132 KB` xz) | `4,369 B` ELF64 / `4,484 B` AArch64 (`02_fib_compute`) | **`163 B`** Wasm32 · **`1,008 B`** Cranelift x64 `.o` (`giftc <= 3.1 MB`) | LLVM `-O3` native binary |
| **Wall 2 Checked** | Is the checker | Yes (mandatory) | Yes (mandatory) | Yes (`VerifiedRange` + `R01–R16` `10,000 bps`) |

**Differential Equivalence Rule**: For any deterministic Zone A/B program, execution results and canonical trap codes (`0x0010..=0x0015`) **MUST** agree bit-for-bit across `UpqVm`, Tier 1, Tier 2A (Cranelift / Wasm32), and Tier 2B (`rustc -C opt-level=3`). Any divergence is a P0 compiler defect.

## 7. Honest Proof-Tier Boundaries (L1 / L2 / L3) & Threat Model

Gift strictly distinguishes what is mathematically proved from what is checked per build or empirically tested. Conflating these tiers is forbidden.

| Proof Tier | Scope in Gift | Concrete Status | What It Does **NOT** Prove |
| :--- | :--- | :--- | :--- |
| **L1 — Abstract Model Proof** | Standalone Lean 4.36.0 formalization (`93` modules, `1,790` theorems: `1,745` public + `45` private, `0 sorry`, `0 axioms`) covering core IR semantics, type/effect algebra, and cost/refinement laws. | **Established** | Does **NOT** prove that the Rust implementations of `gift-ir`, `egg`, `gift-codegen`, Cranelift, `wasm-encoder`, or `rustc`/LLVM faithfully implement the Lean 4 model (**Model-Code Drift** remains possible). |
| **L2 — Exported VC / Per-Build Verification** | Per-artifact `GFC3` certificates, `VerifiedRange` `i128` interval proofs, `R01–R16` (`10,000 bps`) static audits, `wasmparser` structural validation, and independent Tier 0 Wall 2 micro-kernel checks (`gift-tcb-core` + 12 `tcb/gift-mk-*` + `302 KB` `gift-verifier`, `0` external deps). | **Established & Enforced** | Covers only properties explicitly encoded in Wall 2 micro-kernels and `VerifiedRange`; does **NOT** prove full functional equivalence of arbitrary machine-code instruction sequences emitted by Cranelift or LLVM. |
| **L3 — Certified Refinement / Translation Validation** | Machine-checked end-to-end semantic preservation from GPQ-SSA through `egg` rewrites, instruction selection (`ISLE`), and register allocation (`regalloc2`) to final machine code (CompCert / CakeML / verified-ISLE class). | **Not Yet Achieved** | Currently open for Tier 1, Tier 2A (Cranelift / Wasm32), and Tier 2B (`rustc`/LLVM). No claim of L3 closure **MAY** be made until machine-checked translation validation exists for a target lane. |

### 7.1 Explicit Threat Model & Mitigations for Unverified Backend Code

Because L3 certified refinement is not yet achieved, a miscompilation or rewrite bug in `egg`, Tier 1, Cranelift (`ISLE`/`regalloc2`), or LLVM (`rustc -C opt-level=3`) could theoretically violate semantic preservation. Gift mitigates this risk through defense in depth rather than pretending the risk is zero:

1. **Air-Gapped Tier 0 Wall 2 Check**: Every compiled artifact is checked by the strictly `0`-dep, `#![no_std]`, `#![forbid(unsafe_code)]` Wall 2 island (`gift-tcb-core` + 12 `tcb/gift-mk-*` + `gift-verdict-mux` + `302 KB` `gift-verifier`) for structural, memory-safety, ABI, and certificate invariants.
2. **Multi-Lane Differential Compilation (`--verify-diff`)**: High-assurance builds cross-check `UpqVm`, Tier 1, Tier 2A (Cranelift / Wasm32), and Tier 2B (`rustc`/LLVM) against the same `PassManager`-normalized `UpqModule`, making correlated miscompilations across independent code generators vastly less likely to escape detection.
3. **Strict Trust-Boundary & Bootstrap Isolation**: Although Wave 22 enables industrial wheels by default in Wall 1 compiler/tooling crates, Tier 0 Wall 2 TCB has **zero** transitive dependency edges to any external crate, and Wall 1 retains `--no-default-features` so security-critical or air-gapped environments can still build and run the 0-dep Tier 0 + Tier 1 stack independently of external crate ecosystems.
