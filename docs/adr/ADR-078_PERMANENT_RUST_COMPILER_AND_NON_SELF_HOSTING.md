> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md)

---
id: ADR-078
title: "Permanent Rust Compiler (`giftc`) and Explicit Non-Goal of Stage-1/2/3 Self-Hosting"
status: accepted
date: 2026-12-03
generation: "Gen 6"
spec_domain: "Compiler-Architecture/Trust-Boundary/Verification-Strategy"
supersedes: []
superseded_by: []
depends_on:
  - ADR-065
  - ADR-072
  - ADR-075
---

# ADR-078: Permanent Rust Compiler (`giftc`) and Explicit Non-Goal of Stage-1/2/3 Self-Hosting

- **Status**: `Accepted`
- **Date**: 2026-12-03
- **Decision Scope**: [`OPEN_GAPS.md`](../../OPEN_GAPS.md), [`PROJECT_STATUS.md`](../../PROJECT_STATUS.md), [`ROADMAP.md`](../../ROADMAP.md), [`docs/architecture/BOOTSTRAP_AND_TRUST_BOUNDARY_STRATEGY.md`](../architecture/BOOTSTRAP_AND_TRUST_BOUNDARY_STRATEGY.md), [`scripts/verify_bootstrap.py`](../../scripts/verify_bootstrap.py), [`compiler/README.md`](../../compiler/README.md)
- **Preceding Lineage**: Builds on [`ADR-065`](ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md) (Three-Zone isolation), [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) (Single-Spine architecture), and [`ADR-075`](ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md) (Three-Zone ejectable Rust-0 spine). Formally supersedes the Stage-1/2/3 self-hosting requirement previously tracked under `GAP-V3-02`.

## 1. Context & Problem

Earlier milestone plans tracked a Stage-1 -> Stage-2 -> Stage-3 self-hosting compiler written in `.gift` (`SHA256(S2) == SHA256(S3)`) as a closure criterion under `GAP-V3-02`. First-principles security, verification, and engineering economics demonstrate that pursuing a self-hosted Wall-1 compiler contradicts Gift's core constitutional architecture:

1. **Self-hosting does not solve Trusting Trust**: Rewriting a compiler in its own language reproduces any miscompilation bug or supply-chain backdoor consistently across Stage 2 and Stage 3.
2. **Duplicate compiler maintenance tax**: Maintaining a second full production compiler (lexer, parser, typechecker, SMT bridge, 12-pass optimizer, multi-target codegen, LSP, DAP) in `.gift` alongside the Rust 2024 `giftc` workspace would duplicate tens of thousands of lines of untrusted Wall-1 code while delivering zero additional soundness over Wall 2.
3. **Misaligned security boundary**: Under Gift's Dual-Wall Constitution, Wall 1 (`giftc`) is permanently untrusted; all soundness guarantees flow from the isolated, zero-dependency Wall-2 TCB (`gift-tcb-core`, 12 microkernels, `gift-verifier`) and mechanized proofs.

## 2. Decision

**Rust `giftc` is permanently designated as Gift's sole production compiler. Stage-1/2/3 self-hosting of `giftc` in `.gift` is formally declared a permanent Non-Goal.**

This decision rests on four first-principles pillars:

### 2.1 Zero-Circular-Trust via Independent Minimal Wall-2 TCB + Formal Proofs

Gift breaks Ken Thompson's *Reflections on Trusting Trust* circular-trust loop structurally rather than through compiler self-compilation:

- **Air-Gapped Wall-2 Verification (`gift-tcb-core` / `gift-verifier`)**: Every security and correctness claim is independently checked by the zero-dependency, `#![no_std]`, `#![forbid(unsafe_code)]` Wall-2 TCB over `GFC3-v1` proof certificates and 4-gate domain microkernels. Even a compromised Wall-1 `giftc` binary cannot forge an accepted proof verdict.
- **Mechanized Proof Ladder (`T0` -> `L1` -> `L2` -> `L2.5` -> `L3`)**: Formal assurance concentrates on the minimal Wall-2 TCB (`T0` wire/constant parity, `L1`/`L2` Lean 4 metatheory and wire refinement, `L2.5` Charon/Aeneas extraction of `gift-tcb-core`, and `L3` concrete backend refinement), keeping the trusted surface orders of magnitude smaller than any full compiler.

### 2.2 Multi-Backend Differential Compilation & Cross-Target Execution Parity

Independent cross-backend differential checking strictly dominates homogeneous self-hosting fixed points for miscompilation detection:

- **4-Target Live Parity & 6-Lane Differential Verification**: Gift continuously cross-checks emitted artifacts across independent execution and codegen paths—native `elf64`/`pe64`, `wasm` (Wasm32), `rust0` (compiled via `rustc --edition 2024 -C opt-level=3 -D warnings`), `UpqVm`, plus `Cranelift`, `aarch64` (`qemu-aarch64`), and `riscv64` (`qemu-riscv64`)—alongside `--verify-diff` pre-/post-optimization equivalence.
- **Orthogonal Bug Detection**: A shared semantic bug in a self-hosted compiler silently reaches `SHA256(S2) == SHA256(S3)`, whereas independent backends (`UpqVm` vs. direct native vs. Cranelift vs. `rustc` Rust-0 vs. Node Wasm) immediately surface semantic divergence.

### 2.3 Zero Maintenance Tax (Anti-NIH Industrial Precedent)

Following the proven industrial model of **Gleam**, **Typst**, and **Roc**, keeping `giftc` permanently in Rust 2024 obeys Gift's Anti-NIH Constitution:

- **Direct Reuse of Mature Systems Infrastructure**: Rust `giftc` leverages mature industrial crates (`cranelift-*`, `wasm-*`, `lsp-types`, `z3`/`cvc5` SMT-LIB2 bridges, `blake3`) without re-implementing compiler backends, linkers, or protocol stacks in `.gift`.
- **Focused Engineering Capital**: Engineering effort stays concentrated on high-leverage differentiators—Wall-2 TCB mathematical soundness, `L2.5`/`L3` formal proofs, ten-industry standard libraries (`D01`–`D10`), and LSP/DAP/Playground developer experience.

### 2.4 Formal Repositioning of `compiler/*.gift`

The 10 pure-intent modules under `compiler/**/*.gift` (including `compiler/bootstrap_driver.gift`) are permanently retained and formally repositioned as Gift's:

> **Language Expressiveness, Stage-0 Determinism & 4-Target Execution Parity Reference Suite**

Their concrete, mechanically enforced role (verified by `scripts/verify_bootstrap.py`) is:

1. **Expressiveness Dogfooding**: Proving that Gift's frozen 21-word pure-intent surface syntax cleanly expresses real compiler-domain data structures, state machines, and Zone A/B/C boundaries (`10/10` modules passing `giftc check`).
2. **Stage-0 Build Determinism**: Verifying bit-exact Pass 1 == Pass 2 SHA-256 reproducibility of `giftc` across `elf64`/`pe64`, `wasm`, `gfc3`, and `rust0`.
3. **4-Target Live Execution Parity & Wall-2 Acceptance**: Verifying identical non-zero runtime verdicts across native, `rust0`, `wasm`, and `UpqVm`, paired with independent `gift-verifier` `GFC3-v1` acceptance.

## 3. Consequences & Gap Disposition

1. **`GAP-V3-02` Self-Hosting Scope Closed (Superseded by `ADR-078`)**: The Stage-1/2/3 self-hosting and self-compiled Wheeler DDC clauses of `GAP-V3-02` are formally closed as **Resolved / Superseded by ADR-078 (Non-Goal)**. Only genuine remaining Wall-1 backend consolidation cleanup (retiring duplicate legacy assembler paths) remains tracked for engineering hygiene.
2. **Documentation & Script Alignment**: `OPEN_GAPS.md`, `PROJECT_STATUS.md`, `ROADMAP.md`, `docs/architecture/BOOTSTRAP_AND_TRUST_BOUNDARY_STRATEGY.md`, `scripts/verify_bootstrap.py`, and their `zh-CN` mirrors MUST reflect Rust `giftc` as the permanent compiler and `compiler/*.gift` as the Reference Suite.
3. **Reversibility**: Reopening self-hosting would require a superseding RFC demonstrating a net security or soundness gain that cannot be achieved more cheaply via Wall-2 TCB proofs and multi-backend differential verification.
