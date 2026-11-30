# Changelog

All notable changes to Gift are documented in this file.

The format is based on [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning 2.0.0](https://semver.org/). Live engineering status is tracked in [PROJECT_STATUS.md](PROJECT_STATUS.md), and remaining `v0.3 -> v1.0` work is tracked in [OPEN_GAPS.md](OPEN_GAPS.md).

## [0.2.0] - 2026-11-30

### Added

- **Star-11 27-Crate Zero-External-Dependency Workspace**:
  - Re-architected the workspace into 27 Rust 2024 crates (`MSRV 1.100`, `resolver = "3"`, `0` external Cargo dependencies): 11 core crates (`crates/gift-tcb-core`, `gift-ir`, `gift-syntax`, `gift-typeck`, `gift-mem`, `gift-effect`, `gift-verify`, `gift-codegen`, `gift-runtime`, `gift-lsp`, `gift-ops-core`), 13 Wall 2 TCB crates (`tcb/gift-mk-*` + `tcb/gift-verdict-mux`), and 3 CLI binaries (`bin/giftc`, `bin/gift-verifier`, `bin/gift-ops`).
  - Added mechanical DAG and isolation enforcement in [scripts/check_star11_dag.py](scripts/check_star11_dag.py) (`0` cycles, `gift-tcb-core` out-degree `0`, `0` Layer-2 lateral edges, `giftc`/`gift-ops` unreachable from TCB microkernels, `#![forbid(unsafe_code)]`, and `#![no_std]` TCB checks).
- **0-`rustc` Native & WebAssembly Codegen (`crates/gift-codegen`)**:
  - Direct machine-code emission from `UpqModule` without invoking `rustc`: **Linux x86-64 ELF64** (`elf64`), **Windows x86-64 PE32+ `.exe`** (`pe64`), and **Deterministic WebAssembly (`Wasm-Det`)** (`wasm_spirv`), wired directly into `giftc build --target elf64|pe64|wasm`.
- **Deterministic `UpqVm` & `CapabilityGate` Runtime (`crates/gift-runtime`)**:
  - Added deterministic `UpqVm` execution, `SimRuntime` (`GFTREC01` simulation self-checks), and explicit deny-by-default `CapabilityGate` flags (`--allow-net`, `--allow-fs`, `--allow-clock`, `--allow-env`, `--allow-ai`) in `giftc run`.
- **Wall 2 TCB Core & 12 `#![no_std]` Microkernels**:
  - Delivered `crates/gift-tcb-core` (`1,695 / 2,000 SLOC`, `#![no_std]`, `#![forbid(unsafe_code)]`, `GFC3-v1` proof-certificate verifier + SHA-256 kernel), 12 `#![no_std]` microkernels (`gift-mk-src-za`, `gift-mk-memir`, `gift-mk-mach-rv64`, `gift-mk-mach-a64`, `gift-mk-mach-x86`, `gift-mk-mach-wasm`, `gift-mk-epoch-lens`, `gift-mk-gpu-spirv`, `gift-mk-mmio-svd`, `gift-mk-rtic-srp`, `gift-mk-mpk-x86`, `gift-mk-crypto-ct`), `tcb/gift-verdict-mux` (`192 / 220 SLOC`), and `bin/gift-verifier` (`258 / 400 SLOC`) enforced by [scripts/check_tcb_sloc.py](scripts/check_tcb_sloc.py).
- **Clean Spec v1.0, 93 Lean 4.36.0 Proofs & 64/64 Red-Team Vectors**:
  - Locked the 21-word Clean Spec v1.0 (`202` expanded BNF rules, `0` LL(1) conflicts, `128-bit` `UpqNode` with `101` opcodes, `17` byte-exact wire structs, `98` diagnostics) and `64/64` adversarial Red-Team vectors (`tests/redteam/manifest_check.rs`), verified by [spec/machine/check_clean_spec.py](spec/machine/check_clean_spec.py).
  - Expanded the Lean 4.36.0 formal proof library under `proofs/lean4/` to **93 modules / 1,736 public theorems / `0 sorry` / `0 admit` / `0 custom axiom`**.
- **58 `std.*` Modules & 9 Bootstrap Compiler Sources**:
  - Populated `58` standard library modules under `std/` and `9` 3-zone bootstrap compiler files under `compiler/` (`zone_a/{lexer,parser,tcb_check}.gift`, `zone_b/{effect,memir,typeck}.gift`, `zone_c/{codegen,ops,runtime}.gift`).
- **Unified Developer & Ops CLIs (`bin/giftc`, `bin/gift-verifier`, `bin/gift-ops`)**:
  - Wired `giftc` (15 subcommands including `build`, `check`, `run`, `verify`, `doctor`, `test`, `fmt`, `doc`, `lint`, `fix`, `lsp`, `pkg`, `compat-check`, `bindgen`, `mcp`), `gift-verifier` (`--gates`, `--self-test`, `--verify-gfc3`), and `gift-ops` (`pkg`, `sysroot`, `ddc`, `publish`, `pitr`, `chaos`, `telemetry`, `sbom`, `calibrate`).

### Changed

- Consolidated the local developer runner in [justfile](justfile) around 7 mechanical gates (`check`, `test`, `clippy`, `dag`, `sloc`, `spec-check`, `proofs`) and `just wave0-gate`.
- Eliminated all third-party Cargo dependencies across the workspace (`0` external crates in `Cargo.toml` / `Cargo.lock`) to harden supply-chain reproducibility and Wall 2 TCB auditability.

## [0.1.0] - 2026-11-27

First public release candidate establishing the initial Gift P-1 surface grammar, 11-crate Rust 2024 workspace, 21 `sota-wheels` ecosystem dependencies, 9-pass Rust-0 codegen pipeline, `{syn, sha2}` Wall 2 verifier, 67 Lean 4.36.0 proof modules (`1,794` theorems, `0 sorry`), and 8-gate CI preflight.

### Added

- **P-1 LL(1) Surface Grammar**: Frozen 22-keyword surface (`ADR-072`/`ADR-074`), 80 tokens, 150 conflict-free LL(1) productions, 7 literal forms, and Unicode NFC / Bidi security guards.
- **11-Crate Rust 2024 Workspace**: Initial `#![forbid(unsafe_code)]` workspace (`gift-numerics`, `gift-codec`, `gift-security`, `gift-kernel-checker`, `gift-vm`, `gift-runtime-ledger`, `gift-v1-frontend`, `gift-verifier`, `gift-ops`, `gift-client-wasm`, `gift-cli`) with `21/21` `sota-wheels` dependencies and 9-pass Rust-0 codegen.
- **Lean 4.36.0 Formal Proof Library (Initial Release)**: 67 leaf proof modules across 7 domains (`0 sorry`, `0 admit`, `0 custom axiom`).
- **CI Static Gates & Diátaxis Governance**: 8 Python preflight gates, single diagnostics registry, and separated manual docs vs. generated projections.

## [0.1.0-preview] - 2026-11-27

Initial pre-release baseline establishing the single-spine compiler architecture, 11-crate Rust 2024 workspace, initial 57 Lean 4.36.0 proof modules, and static SSOT verification scripts.
