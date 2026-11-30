# Project Status

> **`[Temporal Axis: As-Is Live Snapshot — v0.2.0]`**
> This document records the current **As-Is** engineering state of Gift `v0.2.0`. Remaining `v0.3 -> v1.0` work and honest limitations are tracked in [OPEN_GAPS.md](OPEN_GAPS.md); release history is in [CHANGELOG.md](CHANGELOG.md); security boundaries are in [SECURITY.md](SECURITY.md) and [TRUST_BOUNDARY.md](TRUST_BOUNDARY.md).

## Live `v0.2.0` Baseline Summary

| Area | `v0.2.0` As-Is Status | Mechanical Gate / Source of Truth |
| :--- | :--- | :--- |
| **Workspace Topology** | **27 Rust 2024 crates** (`MSRV 1.100`, `resolver = "3"`, **0 external Cargo dependencies**): 11 `crates/`, 13 `tcb/`, 3 `bin/`. `0` cycles, `0` Layer-2 lateral edges, strict CLI/TCB separation. | [Cargo.toml](Cargo.toml), `just dag` ([scripts/check_star11_dag.py](scripts/check_star11_dag.py)) |
| **Language & Spec** | **21-word Clean Spec v1.0**: `10` spec files + `3` appendices, `202` expanded BNF rules (`0` LL(1) conflicts), `128-bit` `UpqNode` (`101` opcodes), `17` byte-exact wire structs, `98` diagnostics. | `just spec-check` ([spec/machine/check_clean_spec.py](spec/machine/check_clean_spec.py)) |
| **Wall 2 TCB & SLOC** | **`gift-tcb-core`**: `1,695 / 2,000 SLOC` (`#![no_std]`, out-degree `0`); **12 `#![no_std]` microkernels** (`tcb/gift-mk-*`); **`gift-verdict-mux`**: `192 / 220 SLOC`; **`bin/gift-verifier`**: `258 / 400 SLOC`. All 27 crates enforce `#![forbid(unsafe_code)]`. | `just sloc` ([scripts/check_tcb_sloc.py](scripts/check_tcb_sloc.py)), `just dag` |
| **Native & Wasm Codegen** | **0-`rustc` direct codegen** in `crates/gift-codegen` targeting Linux x86-64 **ELF64**, Windows x86-64 **PE32+ (`.exe`)**, and **Wasm-Det**, wired into `giftc build --target elf64|pe64|wasm`. | `crates/gift-codegen`, `bin/giftc` |
| **Runtime & Stdlib** | Deterministic **`UpqVm`**, `SimRuntime` (`GFTREC01`), deny-by-default `CapabilityGate` (`--allow-*`), and **58 `std/*.gift`** standard library modules. | `crates/gift-runtime`, `std/` |
| **Formal Verification** | **93 Lean 4.36.0 proof modules**, **1,736 public theorems**, **`0 sorry` / `0 admit` / `0 custom axiom`**. `GFC3-v1` proof-certificate emission (`gift-verify`) and independent verification (`gift-tcb-core` / `gift-verifier`). | `just proofs`, [proofs/lean4/](proofs/lean4/) |
| **Adversarial & Self-Hosting** | **64/64 Red-Team vectors** (`tests/redteam/manifest_check.rs`) and **9 Stage-1 bootstrap compiler files** (`compiler/zone_{a,b,c}/*.gift`). | `just test`, `compiler/` |
| **Developer & Ops Tooling** | Three zero-external-dep binaries: **`giftc`** (15 subcommands incl. `build`, `check`, `run`, `verify`, `doctor`, `fmt`, `doc`, `lint`, `fix`, `lsp`, `mcp`), **`gift-verifier`** (`--gates`, `--self-test`, `--verify-gfc3`), and **`gift-ops`** (`pkg`, `sysroot`, `ddc`, `publish`, `pitr`, `chaos`, `telemetry`, `sbom`, `calibrate`). | `bin/giftc`, `bin/gift-verifier`, `bin/gift-ops` |

## What Is Complete vs. What Remains

- **Complete in `v0.2.0`**: The Star-11 27-crate zero-external-dep architecture, 21-word Clean Spec v1.0, 93 Lean 4.36.0 proofs (`1,736` theorems, `0 sorry`), Wall 2 `gift-tcb-core` + 12 `#![no_std]` microkernels within hard SLOC ceilings, 0-`rustc` ELF64/PE32+/Wasm-Det emitters, `UpqVm` + `CapabilityGate`, 58 `std.*` modules, 9 bootstrap `.gift` sources, and 64/64 Red-Team manifest vectors.
- **Remaining for `v0.3 -> v1.0`**: Live external Z3/cvc5 SMT solver CI execution, Stage-2 self-hosting bootstrap compilation, a full graph-coloring/linear-scan register allocator for native codegen, and hardware/hosted release infrastructure (detailed in [OPEN_GAPS.md](OPEN_GAPS.md)).
