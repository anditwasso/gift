> **Language**: **English** | [简体中文](docs/i18n/zh-CN/STABILITY.md)

# Stability Policy

This document defines the stability guarantees and edition evolution contract for Gift (`v0.2.0`). For current implementation status see [PROJECT_STATUS.md](PROJECT_STATUS.md); for open gaps see [OPEN_GAPS.md](OPEN_GAPS.md); for forward cutlines see [ROADMAP.md](ROADMAP.md).

Gift follows [Semantic Versioning 2.0.0](https://semver.org/) (`MAJOR.MINOR.PATCH`). Until `v1.0.0`, core language and TCB constitutional bounds are frozen while backends, CLIs, wire formats, and libraries evolve across `0.y.0` minor releases.

## Stability Classification (`v0.2.0`)

| Surface | Status (`0.2.x`) | Scope & SSOT Anchors | Change Policy |
| --- | --- | --- | --- |
| **21-Word Clean Spec v1.0 Surface Syntax** | **Frozen** | 21-word unambiguous LL(1) surface grammar (`202` expanded BNF rules, `0` conflicts), `128`-bit `UpqNode` IR (`101` opcodes), `17` byte-exact wire structs, `98` diagnostics, and `64` Red-Team vectors checked by [`spec/machine/check_clean_spec.py`](spec/machine/check_clean_spec.py). | No unannounced breaking changes. Requires an RFC/ADR ([docs/adr/](docs/adr/README.md)), green `just spec-check`, and deprecation or edition gating. |
| **Dual-Wall Workspace Topology & Wall 2 Invariants** | **Frozen** | [Cargo.toml](Cargo.toml), [TRUST_BOUNDARY.md](TRUST_BOUNDARY.md), zero external deps on Wall 2, strict DAG isolation, and `0` inline tests in `src/` (zero arbitrary SLOC caps). | Changes follow [GOVERNANCE.md](GOVERNANCE.md#42-substantive-language-tcb-proof-and-architecture-changes) and §4.3. |
| **Codegen Targets & Host Interop** | **Experimental** | `7` direct emitters (`elf64`, `pe64`, `aarch64-elf64`, `aarch64-macho64`, `riscv64-elf64`, `wasm`, `spirv`), `rust0` source emitter (`--eject`), `3` Cranelift ELF object targets, and `giftc bindgen` (`rust`, `ts`, `python`, `wit`) in [`crates/gift-codegen`](crates/gift-codegen/). | Codegen layouts, ABI conventions, and generated bindings may evolve across `0.y.0` releases while preserving Clean Spec semantics. |
| **CLI Binaries (`giftc`, `gift-verifier`, `gift-ops`)** | **Experimental** | Subcommand flags, JSON/human output formats, and exit codes across [`bin/giftc`](bin/giftc/), [`bin/gift-verifier`](bin/gift-verifier/), and [`bin/gift-ops`](bin/gift-ops/). | Stable within `0.2.z` patch releases; may change in `0.y.0` minor releases with entries in [CHANGELOG.md](CHANGELOG.md). |
| **LSP/MCP & Editor Tooling** | **Experimental** | Stdio LSP/MCP servers in [`crates/gift-lsp`](crates/gift-lsp/) and editor packaging in [editors/vscode-gift/](editors/vscode-gift/README.md). | May evolve across `0.y.0` releases prior to `v1.0.0`. |
| **Wire & Certificate Formats (`GFC3-v1`, `GFI2`, `GFTSPAN1`, `GFTREC01`)** | **Experimental** | Binary and structured trace formats across `crates/gift-tcb-core`, `crates/gift-ir`, and [`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`](spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md). | Subject to schema revision during `0.x`; scheduled for freeze at `v1.0.0`. |
| **Standard Library (`std/*`), Bootstrap (`compiler/`), Internal Crates** | **Experimental** | Standard library modules ([`std/MANIFEST.json`](std/MANIFEST.json)), 9 bootstrap files ([`compiler/`](compiler/README.md)), and internal Rust crate APIs. | No SemVer stability guarantee for external Rust library consumers before `v1.0.0`. |

## Pre-`1.0.0` SemVer Rules (`0.2.x`)

- **Patch releases (`0.2.z`)**: Bug fixes, security patches ([SECURITY.md](SECURITY.md)), documentation updates, and backward-compatible Lean proofs or gates.
- **Minor releases (`0.y.0`)**: May change **Experimental** surfaces with migration notes in [CHANGELOG.md](CHANGELOG.md).
- **Minimum Supported Toolchains**: Pinned in [`rust-toolchain.toml`](rust-toolchain.toml) (Rust `1.100.0`, Edition `2024`) and [`proofs/lean4/lean-toolchain`](proofs/lean4/lean-toolchain) (`leanprover/lean4:v4.36.0`).

## Edition Evolution Guarantees (Toward `v1.0.0`)

At `v1.0.0` ([ROADMAP.md](ROADMAP.md)), Gift freezes the Clean Spec v1.0 syntax, core operational semantics, stable CLI contracts, and `GFC3-v1`/`GFI2`/`GFTSPAN1`/`GFABI1` wire ABIs. Post-`1.0.0` language evolution uses opt-in `edition` declarations, cross-edition `UpqNode`/`GFI2` interoperability, and automated `giftc fix` migrations with prior deprecation warnings.
