# Open Gaps & Honest `v0.3 -> v1.0` Roadmap

> **`[Temporal Axis: As-Is Open Gaps & Pre-1.0 Roadmap — v0.2.0]`**
> This document is the single honest ledger of what is **not yet finished** in Gift `v0.2.0` and what is required to progress from `v0.2.0` through `v0.3` to `v1.0.0`. For what is already delivered and mechanically verified in `v0.2.0`, see [PROJECT_STATUS.md](PROJECT_STATUS.md).

## 1. Active Engineering Gaps (`v0.3 -> v1.0`)

| Gap ID | Target | Current `v0.2.0` State | Remaining Work to Close |
| :--- | :---: | :--- | :--- |
| **`GAP-V3-01` Live External Z3 / cvc5 CI Runs** | `v0.3` | `crates/gift-verify` emits SMT-LIB2 scripts, runs the internal `SolverPortfolio`, and emits `GFC3-v1` proof certificates verified by `gift-tcb-core`; external solver adapters are wired structurally but not yet executed against live Z3/cvc5 binaries in CI. | Provision pinned `z3` and `cvc5` binaries in CI, run live end-to-end Alethe/proof-producing solver checks on the benchmark corpus, and verify every solver-emitted proof through `bin/gift-verifier`. |
| **`GAP-V3-02` Stage-2 Self-Hosting Bootstrap** | `v0.3` | All 9 bootstrap compiler files (`compiler/zone_a/{lexer,parser,tcb_check}.gift`, `zone_b/{effect,memir,typeck}.gift`, `zone_c/{codegen,ops,runtime}.gift`) exist in-tree and parse/check against the Clean Spec v1.0. | Compile the 9 bootstrap `.gift` modules with Stage-1 `giftc` into a standalone Stage-2 `giftc` binary, then achieve bit-for-bit Stage-2 vs. Stage-3 fixed-point reproducibility (`gift-ops ddc`). |
| **`GAP-V3-03` Full Register Allocator & Native Optimizations** | `v0.3` | `crates/gift-codegen` directly emits working 0-`rustc` Linux ELF64, Windows PE32+ (`.exe`), and Wasm-Det binaries using a straightforward stack/virtual-register lowering pass. | Implement a full linear-scan or graph-coloring register allocator, instruction scheduling, and dead-code/constant-folding passes for x86-64, AArch64, and RISC-V 64 while preserving Wall 2 microkernel (`gift-mk-mach-*`) checkability. |
| **`GAP-V3-04` Production `gift-ops` Subcommand Backends** | `v0.4` | `bin/gift-ops` exposes all 9 CLI subcommands (`pkg`, `sysroot`, `ddc`, `publish`, `pitr`, `chaos`, `telemetry`, `sbom`, `calibrate`) routed cleanly over `crates/gift-ops-core`. | Wire full persistent storage, registry publishing, and live telemetry export backends behind each `gift-ops` subcommand without reintroducing third-party TCB dependencies. |
| **`GAP-V1-01` Hardware Targets & Cross-Platform Runners** | `v1.0` | Native emitters cover x86-64 Linux ELF64, Windows PE32+ `.exe`, and Wasm-Det; `tcb/gift-mk-mach-{rv64,a64}` and `gift-mk-{mmio-svd,rtic-srp,gpu-spirv}` exist as `#![no_std]` TCB microkernels. | Execute live CI and hardware-in-the-loop verification on physical/emulated ARM64, RISC-V 64, and Windows MSVC runners, and complete native AArch64/RV64 machine emitters. |
| **`GAP-V1-02` Hosted Supply-Chain Provenance & Wire Freeze** | `v1.0` | Local SPDX/CycloneDX SBOM, SHA-256 commitments, and `GFC3-v1` / 17 wire structs are implemented and checked locally. | Connect external KMS/HSM signing and Sigstore/Rekor transparency logs for official releases, and freeze wire formats (`GFC3-v1`, `UpqNode`, `GFTREC01`) under the `v1.0.0` stability contract ([STABILITY.md](STABILITY.md)). |

## 2. Verification & Environment Boundaries

- **Lean 4 Kernel Check (`lake build`)**: All `93` Lean 4.36.0 proof modules (`1,736` public theorems) pass static `0 sorry` / `0 admit` checks everywhere via `just proofs`, and build cleanly where Lean `4.36.0` (`lake`) is installed. On hosts without `lake` in `PATH`, `just proofs` performs static verification only and does not substitute for a full Lean kernel type-check.
- **Pre-`1.0.0` Compatibility**: Until `v1.0.0`, wire formats (`GFC3-v1`, `GFTREC01`), internal `UpqNode` opcodes, and `gift-ops` CLI flags may evolve between minor releases (`0.2.x -> 0.3.x`).

## 3. Closed Historical Gaps (Archived from `v0.1.0`)

- **`GAP-01`..`GAP-03` (Closed in `v0.1.0`)**: Dimensional unit literals, HIR paradigm checker wiring, and multi-file workspace linking were closed prior to `v0.2.0` and superseded by the unified 27-crate Star-11 Clean Spec v1.0 pipeline.
- **Zero-External-Dep Wall 2 TCB & 0-`rustc` Native Codegen (Closed in `v0.2.0`)**: Replaced the `v0.1.0` 11-crate external-dependency workspace and Rust-0-only backend with the 27-crate Star-11 zero-external-dep workspace, `gift-tcb-core <= 2,000 SLOC` + 12 `#![no_std]` microkernels, and direct ELF64/PE32+/Wasm-Det codegen.
