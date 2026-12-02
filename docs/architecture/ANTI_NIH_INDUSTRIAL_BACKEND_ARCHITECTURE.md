> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/architecture/ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md)

# Gift Dual-Lane Anti-NIH Industrial Backend Architecture

> This record describes the 4-tier wheel quarantine and dual-lane Anti-NIH backend design across the 3-binary toolchain (`giftc`, `gift-verifier`, `gift-ops`). For current feature resolution, see the [compiler manifest](../../bin/giftc/Cargo.toml) and [codegen manifest](../../crates/gift-codegen/Cargo.toml). Disabling a package's default features leaves dependency defaults in effect unless those edges disable them. Certificate and differential coverage are described in the [trust boundary](../../TRUST_BOUNDARY.md).

- **Document ID**: `GIFT-ARCH-DUAL-LANE-ANTI-NIH-2026` · **Design baseline**: `v0.2.0` (4-Tier Wheel Quarantine & Dual-Lane Backend)
- **Architecture Layer**: Engineering Architecture Specification (`docs/architecture/`)
- **Normative Vocabulary**: RFC 2119 / RFC 8174 (`MUST`, `MUST NOT`, `SHALL`, `SHOULD`, `MAY`)
- **Authoritative Cross-References**:
  - Workspace manifest & crate topology (SSOT): [`Cargo.toml`](../../Cargo.toml) · [`ARCHITECTURE.md`](../../ARCHITECTURE.md)
  - Core constitution & direct-IR ABI: [`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [`spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`](../../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md)
  - Security & 6-layer runtime stack: [`SECURITY_AND_THREAT_MODEL.md`](../reference/SECURITY_AND_THREAT_MODEL.md)
  - 10-industry zero-keyword domain architectures (`D01`–`D10`): [`docs/domains/README.md`](../domains/README.md)
  - Compiler algebra & multi-target quality: [`UNIFIED_MINIMAL_COMPILER_ALGEBRA.md`](UNIFIED_MINIMAL_COMPILER_ALGEBRA.md) · [`MULTI_TARGET_CODEGEN_STANDARD.md`](MULTI_TARGET_CODEGEN_STANDARD.md)
  - Rust-0 codegen & ejected Zone C wheels: [Rust-0 Codegen Standard](RUST0_MASTERPIECE_CODEGEN_STANDARD.md) · [`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) · [`CODEGEN_AND_TARGETS.md`](../guides/CODEGEN_AND_TARGETS.md)

## 1. Architectural Rationale: 4-Tier Wheel Quarantine & Dual-Wall Separation

Building a production compiler faces a structural tension:

1. **Auditability and verification independence** demand a tiny, zero-dependency, `#![no_std]`, `#![forbid(unsafe_code)]` Trusted Computing Base (TCB) that verifies artifacts in air-gapped environments without trusting external crates or compiler backends.
2. **Industrial codegen, tooling, and ecosystem quality** require decades of production-hardened engineering in instruction selection (`ISLE`), register allocation (`regalloc2`), Wasm binary encoding/validation, equality saturation, cryptographic hashing, LSP protocol types, CLI UX, and runtime crates.

Re-implementing LLVM, Cranelift, `egg`, `wasm-encoder`, or `lsp-types` from scratch inside Gift violates Anti-NIH discipline and bloats maintenance surface. Conversely, letting external crates leak into the Wall 2 verifier would destroy air-gapped auditability and inflate the TCB.

Gift resolves this tension through a **4-Tier Wheel Quarantine** (Tier 0 Wall 2 `0`-dep TCB, Tier 1 air-gapped direct bootstrap emitters, Tier 2 default-enabled Wall 1 industrial compiler/tooling wheels, and Tier 3 Zone C `21/21` effect-pruned ejected runtime wheels) aligned with the 3-binary split (`giftc` Wall 1 compiler/LSP/MCP, `gift-verifier` Wall 2 verifier, `gift-ops` Wall 1 SRE/supply-chain control plane). The [toolchain reference](../reference/TOOLCHAIN.md) records resolved reduced profiles. Wall 2 keeps zero third-party dependencies, `#![forbid(unsafe_code)]`, `#![no_std]` on all libraries, and zero inline `#[cfg(test)]` code in `src/`.

```text
   +-----------------------------------------------------------------------+
   | Wall 1 Tooling & Front-End (Tier 2 Default Industrial Wheels)         |
   | gift-lsp:   lsp-types + serde_json + serde (LSP 3.17 & 8-tool MCP)    |
   | gift-ops:   serde + toml (6-Way DDC, PITR, SPDX/CDX SBOM, Probes)     |
   | giftc CLI:  clap + miette (3-way exit codes 0/1/2, --llm-compact)     |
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
   | TIER 1: Bootstrap Lane   |  | TIER 2A: Industrial Wheels   |  | TIER 2B + TIER 3: Rust-0  |
   | (direct target emitters) |  | (Enabled by Default)         |  | (giftc eject -> Rust 2024)|
   |                          |  | • Native multi-arch:         |  | • range_cert + structurizer|
   | gift-codegen in-house:   |  |   cranelift-{codegen,        |  |   + rust0_masterpiece     |
   | x86_64, aarch64,         |  |   frontend,module,object} +  |  |   (10,000 bps R01-R16)    |
   | riscv64, wasm_emit,      |  |   target-lexicon + object    |  | • rustc -C opt-level=3    |
   | spirv_emit               |  |   (ISLE + regalloc2)         |  | • Tier 3 Zone C runtime:  |
   |                          |  | • Wasm32 lane:               |  |   21/21 effect-pruned     |
   |                          |  |   wasm-encoder + wasmparser  |  |   Zone C runtime wheels   |
   |                          |  |   (footprints: BENCHMARKS)   |  |                           |
   +-------------+------------+  +--------------+---------------+  +-------------+-------------+
                 |                              |                                |
                 +------------------------------+--------------------------------+
                                                | (untrusted artifact + GFC3-v1 cert)
  ══════════════════════════════════════════════╪════════ WALL 1 / WALL 2 BOUNDARY ═════════════
                                                v
   +-----------------------------------------------------------------------+
   | TIER 0: Air-Gapped Wall 2 TCB (0 External Deps, Air-Gapped)           |
   | gift-tcb-core (0 ext deps, #![no_std], #![forbid(unsafe_code)])      |
   | + 12 tcb/gift-mk-* micro-kernels + tcb/gift-verdict-mux               |
   | + bin/gift-verifier (standalone binary; footprints in BENCHMARKS.md)  |
   | Checks Tier 1, Tier 2A, and Tier 2B outputs identically               |
   +-----------------------------------------------------------------------+
```

**Core separation.** Gift owns its frontend, IR, optimization contracts, direct emitters, Rust-0 synthesis, 6-layer runtime stack, and isolated Wall 2 checker. Selected backends and tools use ecosystem components through Wall 1 feature gates. See the [build profiles](../reference/TOOLCHAIN.md) for current dependency closure and [`docs/domains/README.md`](../domains/README.md) for how all ten industries (`D01`–`D10`) compile through these same tiers with zero new global keywords.

## 2. Tier 0: Air-Gapped Wall 2 TCB (`gift-tcb-core` + `tcb/` + `gift-verifier`)

Tier 0 is the independent verification island that bounds trust across all compiler and codegen lanes. Enabling the default-enabled industrial wheel stack in Wall 1 **MUST NOT** alter a single dependency edge of Tier 0.

### 2.1 Hard Structural Constraints

`crates/gift-tcb-core`, all 13 `tcb/*` crates, and `bin/gift-verifier` **MUST** satisfy every constitutional invariant below (hard security invariants maintained in [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md); live measured SLOC in [`SYSTEM_SNAPSHOT.md`](../generated/SYSTEM_SNAPSHOT.md#workspace-topology); recorded binary footprint in [`BENCHMARKS.md`](../../BENCHMARKS.md)):

| Constraint | Constitutional Requirement | Authoritative Verification Owner |
| :--- | :--- | :--- |
| **External dependencies** | Strictly `0` external crates across all 15 Wall 2 crates | `just dag` (workspace DAG verifier) |
| **Wall 2 TCB invariants** | Hard security invariants (`0` ext deps, `#![no_std]` libs, `#![forbid(unsafe_code)]`, `0` inline tests; zero arbitrary SLOC caps) | `just sloc` (`scripts/check_tcb_sloc.py`) · [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) |
| **Test/code separation** | `0` inline `#[cfg(test)]` lines inside Wall 2 `src/` (all tests isolated in `tests/`) | [`spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md`](../../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md) |
| **Verifier binary footprint** | Standalone air-gapped CLI (`0` dependency paths from `giftc`) | [`BENCHMARKS.md`](../../BENCHMARKS.md) · [`bin/gift-verifier`](../../bin/gift-verifier) |
| **Standard library & Safety** | `#![no_std]` on library crates + `#![forbid(unsafe_code)]` at every root | `just dag` |
| **Determinism** | Zero wall-clock, RNG, or hash-seeded iteration (`i256` & SHA-256 only) | [`crates/gift-tcb-core`](../../crates/gift-tcb-core) |

### 2.2 Backend-Agnostic Verification & Micro-Kernel Topology

Independent verification is a boundary separate from any emitter. The current `gift-verifier --verify-gfc3` executes Gate 1. `--gates` displays the checker inventory, and `--self-test` exercises synthetic fixtures. Exposing Gates 2–4 externally and wiring end-to-end emitted artifacts are tracked under [GAP-V3-01](../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10). [Verifier reference](../reference/CLI_REFERENCE.md#gift-verifier-options)

### 2.3 Evidence Lattice & Quarantine Rules

1. **Strict Evidence Total Order**: `EvidenceLevel` enforces `Trust (0) < Dst (1) < Proven (2)`. No Wall 1 emitter or wheel **MAY** promote an artifact's evidence level; only Tier 0 independent verification may certify `Proven`.
2. **Acyclic Dependency Quarantine**: No Wall 1 industrial wheel (`cranelift-*`, `target-lexicon`, `object`, `wasm-encoder`, `wasmparser`, `egg`, `blake3`, `lsp-types`, `serde`, `serde_json`, `toml`, `clap`, `miette`) and no Tier 3 Zone C runtime wheel crate **MAY** appear anywhere in the transitive dependency graph of `gift-tcb-core`, `tcb/*`, or `bin/gift-verifier`.

## 3. Unified Single-Entry `PassManager` & Middle-End Wheels (`gift-ir`)

The architecture calls for a shared sequence over `UpqModule` and `UpqFunctionArena`. [The current CLI](../../bin/giftc/src/main.rs) invokes its optimization stages through its unified optimization driver. The `PassManager` model below describes the intended scheduling interface and ordering constraints.

### 3.1 Middle-End & Crypto Wheels (Enabled by Default)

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

## 4. Tier 1: Direct Emitters

Direct emitters generate native binaries, Wasm and SPIR-V without invoking an external Rust compiler at artifact emission time. Their own build dependency closure depends on the selected package features. See the [direct emitter package profile](../reference/TOOLCHAIN.md#2-build-feature-profiles-wall-1-dual-lane-vs-wall-2-zero-dep).

### 4.1 Target Emitters & Native Backend Optimizations

- **Native ISA Emitters**: `x86_64.rs` (ELF64 via `elf64.rs`, PE64 via `pe64.rs`), `aarch64.rs` (ELF64 / Mach-O via `macho64.rs`), `riscv64.rs` (ELF64).
- **Portable & GPU Emitters**: `wasm_emit.rs` (Wasm32 1.0 binary), `spirv_emit.rs` (SPIR-V compute/shader binary).
- **Shared Lowering**: `ssa_graph_color.rs` (LexBFS-PEO chordal SSA register allocation), `isel_sched.rs`, `simd_native.rs`.
- **Machine-Level Passes**: Compare-branch fusion (`cmp`+`jcc` / `CMP #imm12`+`B.cond` / RISC-V B-type), short-immediate & `LEA` 3-address selection, conditional-select lowering (`CMOVcc` / `CSEL`), tail-call elimination (TCE), leaf frame elision, and Wasm `local.tee` stack-machine folding.

### 4.2 Verified Compactness Baseline (`02_fib_compute.gift`)

Measured on `examples/v1_showcase/02_fib_compute.gift` (recursive Fibonacci, bit-exact exit status `42`, enforced by the `gift-codegen` end-to-end parity test suite):

| Target | Verified Output Size | Gate / Budget | Notable Reduction |
| :--- | :--- | :--- | :--- |
| **Wasm32 1.0** (`wasm-encoder` + `wasmparser` / `wasm_emit.rs`) | **`163 B`** | `< 16 KiB` (strict gate `<= 252 B`) | `252 B -> 163 B` (`-35.3%`) |
| **Linux x86-64 ELF64** (`x86_64.rs`) | **`4,369 B`** | `<= 4,513 B` (`.text <= 417 B`) | `4,513 B -> 4,369 B` (`-144 B`, `-34.5% .text`) |
| **AArch64 ELF64** (`aarch64.rs`) | **`4,484 B`** | `< 6 KiB` | `4,608 B -> 4,484 B` (`-124 B`) |

### 4.3 Honest Engineering Ceiling of Tier 1

Tier 1 is intentionally scoped as a compact, deterministic bootstrap and edge lane. It does **not** replicate industrial register coalescing under extreme pressure, full-scale auto-vectorization, or CPU-specific scheduling tables. Production workloads use Tier 2 (enabled by default).

## 5. Tier 2 & Tier 3: Full Anti-NIH Industrial Wheel Stack (Enabled by Default)

The Dual-Lane Anti-NIH architecture promotes the complete industrial wheel stack to **default-enabled** across Wall 1 Tier-2 compiler and tooling crates while quarantining Tier-3 Zone C runtime dependencies exclusively inside ejected `host_runtime` workspaces, keeping every wheel strictly outside Wall 2 TCB.

### 5.1 Complete 4-Tier Wheel Inventory

| Tier & Subsystem | Crate(s) | Default Feature | Industrial Wheels Enabled by Default |
| :--- | :--- | :--- | :--- |
| **Tier 0 · Wall 2 TCB (Air-Gapped)** | `gift-tcb-core`, 12 `tcb/gift-mk-*`, `gift-verdict-mux`, `bin/gift-verifier` | *(none)* | **Strictly 0 external dependencies** (libraries use `#![no_std]`, `0` inline `src/` tests) |
| **Tier 1 · Direct Bootstrap** | `crates/gift-codegen` (`--no-default-features`) | *(none)* | In-house direct emitters (`x86_64`, `aarch64`, `riscv64`, `wasm_emit`, `spirv_emit`) |
| **Tier 2A · Native Multi-Arch Backend** | `crates/gift-codegen` | `cranelift-backend` | Bytecode Alliance `cranelift-codegen` (`0.116`), `cranelift-frontend` (`0.116`), `cranelift-module` (`0.116`), `cranelift-object` (`0.116`), `target-lexicon` (`0.13`), `object` (`0.36`) |
| **Tier 2A · Wasm32 Lane** | `crates/gift-codegen` | `wasm-wheels` | Bytecode Alliance `wasm-encoder` (`0.225`), `wasmparser` (`0.225`) |
| **Tier 2 · Middle-End & Crypto** | `crates/gift-ir` | `industrial-wheels` | UW PLSE `egg` (`0.9`) E-Graph, `blake3` (`1.5`) |
| **Tier 2 · LSP Protocol & Wire** | `crates/gift-lsp` | `industrial-lsp` | `lsp-types` (`0.97`), `serde_json` (`1`), `serde` (`1`) |
| **Tier 2 · Ops & Manifests** | `crates/gift-ops-core` | `industrial-ops` | `serde` (`1`), `toml` (`0.8`) |
| **Tier 2 · Compiler CLI & Diagnostics** | `bin/giftc` | `industrial-cli` | `clap` (`4`, `derive`), `miette` (`7`, `fancy`) |
| **Tier 3 · Zone C Ejected Runtime** | `giftc eject` (`sota_wheels_synth.rs`) | Zone C wheel injection | **21/21** effect-pruned Zone C crates in `host_runtime/Cargo.toml` |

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
wasm-wheels = ["dep:wasm-encoder", "dep:wasmparser"]
```

- **CLI Targets**: `--target cranelift` (x86-64), `--target cranelift-aarch64` (AArch64), and `--target cranelift-riscv64` (RISC-V 64).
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
- **Wasm structural validation.** The emitter calls its [structural validator](../../crates/gift-codegen/src/wasm_emit.rs). With `wasm-wheels` enabled, that path additionally calls `wasmparser::validate`. The independent machine checker has a separate evidence boundary.
- **Verified Compactness**: Produces **`163 B`** verified Wasm32 output on `examples/v1_showcase/02_fib_compute.gift`.

### 5.4 Tooling, LSP, Ops, & CLI Wheels (`gift-lsp`, `gift-ops-core`, `giftc`)

- **`gift-lsp` (`industrial-lsp`, default)**: Uses `lsp-types` (`0.97`) + `serde_json` (`1`) + `serde` (`1`) for spec-accurate Language Server Protocol types and JSON-RPC serialization across LSP 3.17 and 8-tool MCP 2.0.
- **`gift-ops-core` (`industrial-ops`, default)**: Uses `serde` (`1`) + `toml` (`0.8`) for MVS packaging, 6-way DDC, GDPR PITR, SBOM, and SRE probe operations.
- **`bin/giftc` (`industrial-cli`, default)**: Uses `clap` (`4`, `derive`) for structured CLI argument parsing/help generation and `miette` (`7`, `fancy`) for rich span-annotated source diagnostics alongside `--llm-compact`.

### 5.5 Lane 2B: Ejectable Rust-0 (`giftc eject`) & Tier 3 Zone C Runtime

Lane 2B emits a standalone, human-readable, 3-Zone acyclic Rust 2024 workspace and delegates final native optimization (inlining, SIMD auto-vectorization, PGO/LTO, target micro-architecture tuning) to **`rustc -C opt-level=3` (LLVM)**.

Gift's in-house verification and lowering passes execute *before* `rustc` is invoked:

1. **Proof-Driven Range Synthesis (`crates/gift-verify/src/range_cert.rs`)**:
   - Runs deterministic, fail-closed `i128` closed-interval propagation over `UpqFunctionArena` (backed by `gift_ir::unified_kernel::ClosedInterval`).
   - Triggers on-demand local CEGAR packed-octagon refinement (`±x ± y <= c`, bounded by `DEFAULT_OCTAGON_FUEL = 4_096`, max `24` variables) only where scalar intervals cannot discharge a relational bound.
   - Emits domain-hashed (`GFC3-RNG-V1`) `VerifiedRange` certificates.
2. **Structured Control-Flow Recovery (`crates/gift-ir/src/structurizer.rs`)**:
   - Reconstructs idiomatic `IfElse` and `WhileLoop` ASTs from flat GPQ-SSA CFGs using `DomTree` dominance, immediate post-dominator merge detection, and natural-loop analysis.
   - Fails closed via `StructuredResult::IrreducibleFallback` on irreducible CFGs rather than emitting unsound control flow.
3. **Zero-Overhead Rust-0 Synthesis & Proof Erasure (`crates/gift-codegen/src/rust0_masterpiece.rs`)**:
   - Executes the 9-pass 3-Zone emitter under `#![forbid(unsafe_code)]`, zero `#[allow(...)]`, and deterministic `BTreeMap` ordering.
   - **Rust arithmetic emission** follows the [Rust-0 evidence boundary](RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary).
   - **16-Rule Static Quality Gate (`R01–R16`)**: `audit_rust0_masterpiece` enforces `10,000 bps` (`16/16` rules) before writing ejected files, targeting `0` warnings under `rustc --edition 2024 -C opt-level=3 -D warnings` and `clippy::pedantic`.
4. **Tier 3 Effect-Pruned Zone C Runtime (`crates/gift-codegen/src/sota_wheels_synth.rs`)**:
   - Attaches **21/21 effect-pruned Zone C crates** strictly into `host_runtime/Cargo.toml` (Zone C) driven by static capability/effect rows—only emitting the crates a program's effects actually require—while keeping `core_domain` (Zone A/B) dependency-free and `#![forbid(unsafe_code)]`.

## 6. Cross-Lane Comparison & Selection Matrix

| Dimension | Tier 0: Wall 2 TCB | Tier 1: Bootstrap Lane | Tier 2A: Cranelift & Wasm Wheels | Tier 2B + Tier 3: Rust-0 (`giftc eject`) |
| :--- | :--- | :--- | :--- | :--- |
| **Crate / Entry** | `gift-tcb-core` + 12 `tcb/gift-mk-*` + `gift-verifier` | `gift-codegen --no-default-features` | `gift-codegen` (default: `cranelift-backend` + `wasm-wheels`) | `giftc eject` -> `rustc` (LLVM) |
| **External Deps** | Strictly **`0`** (`#![no_std]`, air-gapped) | **`0`** (air-gapped bootstrap) | 6 Cranelift/`object` + 2 Wasm Bytecode Alliance crates | `rustc`/LLVM + **21/21** effect-pruned Zone C crates |
| **Primary Role** | Independent verification island | Direct ELF, PE, Mach-O, Wasm and SPIR-V emission | Cranelift object emission and feature-gated Wasm validation | Auditable Rust 2024 ejection for host compilation |
| **Codegen Engine** | N/A (checker only) | In-house emitters + LexBFS-PEO | `ISLE` + `regalloc2` + `wasm-encoder` / `wasmparser` | `range_cert` + `structurizer` + `rust0_masterpiece` + LLVM `-O3` |
| **Measurement owner** | [TCB SLOC](../generated/SYSTEM_SNAPSHOT.md#workspace-topology) | [Artifact measurements](../../BENCHMARKS.md) | [Artifact measurements](../../BENCHMARKS.md) | Measure the pinned host Rust build |
| **Current checking scope** | [Independent certificate entry point](../../TRUST_BOUNDARY.md#4-gate-verification-pipeline-bitmasks--gfc3-v1-certificate-binding) | [Real artifact verification gap](../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10) | [Real artifact verification gap](../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10) | [Current Rust-0 checks](RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary) |

**Differential Equivalence Rule**: For any deterministic Zone A/B program, execution results (`Return` and `Trap` terminals) and canonical trap codes (`0x0010..=0x0015`) **MUST** agree bit-for-bit across `UpqVm`, Tier 1, Tier 2A (Cranelift / Wasm32), and Tier 2B (`rustc -C opt-level=3`). Any divergence is a P0 compiler defect.

## 7. Unified Proof-Tier Boundaries (`T0`–`T3`) & Threat Model

Gift strictly distinguishes **`T0` wire-constant parity** (automated byte-for-byte Rust-to-Lean constant checks), **`T1` abstract formal models** (Lean 4), **`T2` per-artifact checkers & `--verify-diff`** (Wall 2 & `UpqVm`), **`T2.5` cross-extracted TCB equivalence**, and **`T3` machine-checked end-to-end backend refinement** (currently **open**; never claimed for Tier 1, Cranelift `ISLE`/`regalloc2`, Wasm, or `rustc`/LLVM). See [`VERIFICATION_AND_PROOF_MATRIX.md §2`](../concepts/VERIFICATION_AND_PROOF_MATRIX.md#2-four-tier-evidence-taxonomy-t0t3-dual-regulator-observability--16-cell-closure), [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md), [`SECURITY_AND_THREAT_MODEL.md`](../reference/SECURITY_AND_THREAT_MODEL.md), and [`OPEN_GAPS.md`](../../OPEN_GAPS.md).

### 7.1 Explicit Threat Model & Mitigations for Unverified Backend Code

Because `T3` certified refinement is not yet achieved, a miscompilation or rewrite bug in `egg`, Tier 1, Cranelift (`ISLE`/`regalloc2`), or LLVM (`rustc -C opt-level=3`) could theoretically violate semantic preservation. Gift mitigates this risk through defense in depth rather than pretending the risk is zero:

1. **Independent checking.** `giftc build` emits an artifact. Use the separate `gift-verifier` binary for the certificate path in [§2.2](#22-backend-agnostic-verification--micro-kernel-topology). The [trust boundary](../../TRUST_BOUNDARY.md) defines evidence requirements per artifact.
2. **Optimization differential.** `--verify-diff` compares executions of the module before and after optimization in `UpqVm`. Native and cross-backend comparisons require separate target runs under [GAP-V3-03](../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10).
3. **Dependency isolation.** The [Wall 2 crate graph and SLOC gates](../../TRUST_BOUNDARY.md) enforce the verifier's trust boundary independently of Wall 1 feature selections.
