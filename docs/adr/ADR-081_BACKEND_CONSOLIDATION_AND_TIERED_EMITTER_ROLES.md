> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-081_BACKEND_CONSOLIDATION_AND_TIERED_EMITTER_ROLES.md)

# ADR-081: Backend Consolidation and Tiered Emitter Roles

- **ADR ID**: `ADR-081`
- **Status**: Accepted (`Normative Architectural Decision`)
- **Date**: `2026-12-03`
- **Scope**: `crates/gift-codegen/`, `crates/gift-runtime/`, `crates/gift-ir/`, `bin/giftc/`
- **Reconciles**: [`RFC-001`](../rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md), [`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`](../architecture/ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md), [`ADR-075`](ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md), [`ADR-076`](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md)
- **Normative Language**: RFC 2119 / RFC 8174 (`MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHOULD`, `MAY`)

## 1. Context and Tension

Gift maintains a single GPQ-SSA intermediate representation (`UpqModule` / `UpqFunctionArena` in `crates/gift-ir`) and an air-gapped, zero-external-dependency Wall 2 verifier (`gift-verifier` and 12 `tcb/gift-mk-*` micro-kernels). Downstream of `gift-ir`, however, two competing architectural pressures emerged across [`RFC-001`](../rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md) and [`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`](../architecture/ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md):

1. **Anti-NIH Maintenance Pressure (`RFC-001`)**: `crates/gift-codegen` accumulated direct hand-written native assemblers (`x86_64.rs`, `aarch64.rs`, `riscv64.rs`) alongside already-integrated industrial codegen crates (`cranelift-*`, `object`, `wasm-encoder`, `wasmparser`) and the ejectable `Rust-0` emitter (`rust0/`). Expanding hand-written assemblers into full optimizing compilers duplicates decades of LLVM and Cranelift engineering and creates an unsustainable maintenance burden.
2. **Auditability, Constant-Time, and Differential Assurance Pressure (`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`)**: Eliminating all direct native emitters would destroy three distinct assurance properties:
   - **Zero-external-dependency native bootstrap and auditability** (`--no-default-features` compilation without Cranelift or LLVM).
   - **Six-lane Diverse Double-Compiling (DDC) and differential testing** (`CraneliftDev`, `LlvmRelease` via `Rust-0`, `WasmDet`, `Rv64Native`, `A64Native`, `ReferenceVm`), where independent lowering paths catch single-backend miscompilations.
   - **Direct constant-time (`.text.gift_ct`) machine emission** for `Secret<T>` kernels, where general-purpose optimizing backends (LLVM / Cranelift) can transform branchless masks back into secret-dependent branches or elide zeroization stores.

This ADR establishes a permanent, unambiguous tiered boundary for every backend in `crates/gift-codegen` and `crates/gift-runtime`.

## 2. Decision: Two-Tier Backend Consolidation

Every execution and code generation backend in Gift is assigned to exactly one of two normative tiers. No backend `MAY` expand outside its assigned tier mandate.

| Tier | Role & Mandate | Assigned Backends | Optimization & Feature Scope |
| :--- | :--- | :--- | :--- |
| **Tier-1** | **Primary Production Backends** | `Cranelift`, `Rust-0`, `Wasm32`, `UpqVm` | Full `Gift Core v1.0` semantic coverage (non-scalar structs, payload enums, slices, arrays, monomorphized generics, Zone A/B/C contracts), industrial optimization (`Cranelift` / `rustc -C opt-level=3`), deterministic sandboxing, and canonical reference execution. |
| **Tier-2** | **Zero-Dependency Audit, Differential & Constant-Time Reference Emitters** | Hand-written `x86_64`, `aarch64`, `riscv64` (plus direct `pe64` / `macho64` containers) | Compact, auditable, zero-external-dependency direct lowering from `UpqModule` for differential oracle parity, 6-lane DDC, and deterministic `.text.gift_ct` constant-time emission. **Prohibited from duplicating LLVM/Cranelift-class optimization passes.** |

### 2.1 Tier-1: Primary Production Backends

All production user workloads, release binaries, and ecosystem integrations `MUST` target one of the four Tier-1 lanes:

1. **`Cranelift` (`crates/gift-codegen/src/cranelift_backend.rs`)**: Primary fast native backend for development builds (`giftc build --target cranelift`) and cross-architecture ELF object emission (`--features cranelift-cross` for `x86_64`, `aarch64`, `riscv64`), leveraging upstream `ISLE` instruction selection and `regalloc2` register allocation.
2. **`Rust-0` (`crates/gift-codegen/src/rust0/`, `giftc eject` / `--target rust0`)**: Primary release-performance and host-interop backend. Emits strictly safe, auditable Rust 2024 (`#![no_std]` for Zone A `core_domain`, `#![forbid(unsafe_code)]` across Zones A/B/C-Safe) compiled by `rustc -C opt-level=3` (LLVM) for peak native optimization, target portability, and seamless integration with curated Zone C ecosystem crates.
3. **`Wasm32` (`crates/gift-codegen/src/wasm_emit.rs`)**: Primary deterministic sandbox and browser/Playground backend (`wasm-encoder` / `wasmparser` under `wasm-industrial`, with a minimal direct fallback), providing hardware-agnostic Wasm32 SFI isolation and Component Model (`WIT`) interop.
4. **`UpqVm` (`crates/gift-runtime/src/vm.rs`)**: Canonical semantic reference interpreter and Deterministic Simulation Testing (DST) oracle (`--verify-diff`, `GFTREC01` replay). Every Tier-1 and Tier-2 backend `MUST` match `UpqVm` observable values, traps, and effect ordering on supported slices.

### 2.2 Tier-2: Zero-Dependency Audit, Differential, and Constant-Time Reference Emitters

The hand-written native emitters (`crates/gift-codegen/src/x86_64.rs`, `aarch64.rs`, `riscv64.rs`) are retained permanently under strict scope containment:

1. **Differential Oracle & 6-Lane DDC Baseline**: They provide independent, zero-dependency lowering paths cross-checked against `UpqVm`, `Cranelift`, and `Rust-0` (`qemu-aarch64` / `qemu-riscv64` / host `x86_64` parity) to detect compiler miscompilations without relying on a single external codegen library.
2. **Constant-Time (`.text.gift_ct`) Reference Emission**: For `Secret<T>` kernels audited by Wall 2 `gift-mk-crypto-ct` (`G-CT-1..4`), Tier-2 emitters provide deterministic, non-speculative instruction sequences that never introduce secret-dependent branches, secret-indexed loads, or dead-store elimination of epilogue zeroization.
3. **Hard Anti-NIH Scope Ceiling**: Tier-2 emitters `MUST NOT` grow into general-purpose optimizing compilers. Specifically, Tier-2 emitters `MUST NOT` implement:
   - Custom SSA-to-machine instruction-selection DSLs rivaling `ISLE` or LLVM SelectionDAG/GlobalISel.
   - Custom auto-vectorizers, polyhedral loop-nest schedulers, or microarchitectural instruction schedulers.
   - Target-specific ABI sprawl (variadic C FFI, C++ exception unwinding, DWARF debug info generation) beyond the fixed `GFABI1` calling convention and minimal symbol tables required for audit and differential execution.
   - Any opaque `_ =>` opcode catchalls: every `OpCode` variant in `gift-ir` `MUST` be matched explicitly—either lowered cleanly or rejected fail-closed with a structured unsupported-opcode error.

## 3. Rejected Alternatives

### 3.1 Alternative A: Unconditionally Delete All Hand-Written Native Assemblers

- **Proposal**: Remove `x86_64.rs`, `aarch64.rs`, and `riscv64.rs` completely, leaving only `Cranelift`, `Rust-0`, `Wasm32`, and `UpqVm`.
- **Reason for Rejection**:
  1. Eliminates zero-external-dependency native compilation (`--no-default-features`), coupling all native emission strictly to external crate graphs (`cranelift-*` or `rustc`/LLVM).
  2. Collapses 6-lane Diverse Double-Compiling (`DdcPath::Rv64Native`, `DdcPath::A64Native`) and removes independent native differential baselines against Cranelift and LLVM.
  3. Removes the direct, non-optimizing constant-time `.text.gift_ct` emission lane needed to prevent optimizer-induced timing leaks in `Secret<T>` kernels.

### 3.2 Alternative B: Replace Cranelift and LLVM with Hand-Written Native Assemblers

- **Proposal**: Invest in hand-written `x86_64`/`aarch64`/`riscv64` emitters as Gift's primary optimizing production backends to avoid `cranelift-*` and `rustc`/LLVM dependencies entirely.
- **Reason for Rejection**:
  1. Violates Gift's Anti-NIH constitution (`ADR-076`, `ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`): matching LLVM `-O3` code quality, SIMD lowering, and platform ABI coverage across multiple architectures requires hundreds of person-years of compiler-backend maintenance.
  2. Diverts engineering effort away from Gift's actual differentiators (Selective Control 3-Zone isolation, MVS-2A memory safety, SMT/Wall-2 proof-carrying verification, and deterministic simulation).
  3. Increases the risk of subtle backend miscompilation bugs in production workloads where `Cranelift` and `rustc`/LLVM already undergo continuous industry-wide fuzzing and verification.

## 4. Evolution and Governance Rules

1. **New Language Feature Landing Order**: Any new `UpqModule` opcode or type-layout feature `MUST` land in `UpqVm` first, then across Tier-1 backends (`Cranelift`, `Rust-0`, `Wasm32`). Tier-2 emitters `MUST` update their exhaustive `OpCode` match either to lower the feature cleanly (if required for Zone A / CT / DDC parity) or to return an explicit fail-closed `UnsupportedOp` diagnostic.
2. **Mandatory Exhaustive MECE Gate**: `scripts/check_semantic_mece.py` enforces 101/101 explicit `OpCode` matching with zero opaque `_ =>` catchalls across all Tier-1 and Tier-2 backends.
3. **Wall 2 TCB Independence**: Both Tier-1 and Tier-2 backends reside strictly in untrusted Wall 1 (`crates/gift-codegen`). Neither tier `MAY` introduce dependencies into Wall 2 (`crates/gift-tcb-core`, `tcb/*`, `bin/gift-verifier`).
4. **Proof-Tier Honesty**: Tier-1 and Tier-2 parity tests (`UpqVm` `--verify-diff`, `qemu-aarch64`, `qemu-riscv64`) establish `L2` differential evidence over tested inputs; certified machine-code refinement (`L3`) remains explicitly open in [`OPEN_GAPS.md`](../../OPEN_GAPS.md) (`GAP-V3-01`, `GAP-V3-03`).

## 5. Consequences

- **Positive**: Engineering effort concentrates on four clear Tier-1 production lanes (`Cranelift`, `Rust-0`, `Wasm32`, `UpqVm`) while retaining compact, zero-dependency Tier-2 emitters for auditability, 6-lane DDC, and constant-time emission.
- **Trade-off**: Tier-2 emitters intentionally produce unoptimized native code and explicitly reject unsupported high-level host features; users requiring optimized native binaries or full host FFI use Tier-1 `Cranelift` or `Rust-0` (`giftc eject`).
- **Governance Clarity**: Eliminates ambiguity between `RFC-001` backend consolidation goals and `ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md` dual-lane assurance guarantees.
