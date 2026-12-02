> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/scripts/README.md)

# Gift Verification, Documentation & Release Tooling (`scripts/`)

Run these commands from the repository root. This page is the **single authoritative repository gate matrix** unifying all recipes from [`justfile`](../justfile) and [`.github/workflows/ci.yml`](../.github/workflows/ci.yml) by **change scope -> executable command -> enforced invariant**.

## Local Tool Setup

- **Required**: Git, Python 3.11+ (`python -B` recommended), Rust/Cargo matching [`rust-toolchain.toml`](../rust-toolchain.toml) (`clippy`, `rustfmt`, optional `wasm32-unknown-unknown`), Node.js (for live Wasm32 showcase/bootstrap execution), and Lean/Elan matching [`proofs/lean4/lean-toolchain`](../proofs/lean4/lean-toolchain).
- **Optional**: GitHub CLI (`gh`) for `check_repository_hygiene.py`, OpenSSH `ssh-keygen` for `test_gift_release.py`, and [`just`](../.devcontainer/devcontainer.json) (`1.39.0`). Detailed install & Windows Elan notes live in [`TOOLCHAIN.md`](../docs/reference/TOOLCHAIN.md).

## Verification Commands

| Change Scope / Purpose | Authoritative Command | Mechanical Invariants Enforced |
| --- | --- | --- |
| **Docs structure, snapshots & governance extraction** | `just docs-sync` (`python -B scripts/sync_docs.py`)<br>`just docs-check` (`python -B scripts/check_documentation.py`)<br>`python -B scripts/verify_v02_world_standard.py`<br>`python -B scripts/extract_constitution_and_standards.py` | Regenerates [system](../docs/generated/SYSTEM_SNAPSHOT.md) and [theorem](../proofs/THEOREM_INDEX.md) projections; extracts `docs/governance/EXTRACTED_PRINCIPLES_AND_STANDARDS_SSOT.md`; checks registered page, relation and partition coverage, referenced anchors, generated freshness, and zero legacy zombie tokens. [Scope of evidence](../docs/governance/DOCS_ARCHITECTURE.md#3-enforcement-and-evidence) |
| **Workspace DAG & Wall 2 TCB SLOC** | `just dag` (`python -B scripts/check_star11_dag.py`)<br>`just sloc` (`python -B scripts/check_tcb_sloc.py`) | Enforces acyclicity across all 27 crates, `gift-tcb-core` out-degree 0, `0` Wall 2 external crates, Wall 1 -> Wall 2 air-gap, `#![forbid(unsafe_code)]`, Wall 2 `#![no_std]`, and 15/15 hard Wall 2 SLOC ceilings. |
| **Clean Spec v1.0 & Red-Team Vectors** | `just clean-spec` (`python -B spec/machine/check_clean_spec.py`)<br>`just redteam` · `just spec-check` | Verifies Clean Spec chapters, 202 BNF rules / 0 LL(1) conflicts, 98 diagnostic codes, 101 opcodes, 64 red-team vectors (`manifest_check.rs`), and Lean registry headers. |
| **Lean 4 Kernel & Zero-Sorry Proofs** | `just proofs` (`lake build && lake exe axiom-check` in `proofs/lean4/`)<br>`bash scripts/verify_lean_zero_sorry.sh --require-lean --strict-version` | Verifies zero `sorry`/`admit`, pinned Lean `v4.36.0` toolchain, clean kernel elaboration across **95** `.lean` modules (**193** jobs, **1,820** theorems: **1,771** public + **49** private, L1 Abstract Model + L2 Wire/IR Refinement), and standard-axiom-only audit (**27,337** decls). |
| **Live Cross-Target Showcase Matrix** | `python -B scripts/verify_cross_target_live.py` | Executes **6/6** `examples/v1_showcase/*.gift` across **61/61** live checks: x86_64 ELF64 live, Node Wasm32 live, `rustc -O3 -D warnings` Rust-0 live, Cranelift, AArch64, RISC-V 64, Mach-O64 ad-hoc SHA-256 `LC_CODE_SIGNATURE`, PE32+, and Wall 2 GFC3 + `10,168/10,168` exhaustive 1-bit tamper rejection. |
| **Stage-1/Stage-2 Bootstrap Verification** | `python -B scripts/verify_bootstrap.py` | Verifies **10/10** `compiler/**/*.gift` pass `giftc check`, 4-target deterministic verdict `108` across native `elf64`, `rust0`, Node `wasm`, and `UpqVm`, and bit-exact Pass 1 == Pass 2 SHA-256 across `elf64`, `wasm`, `gfc3`, and `rust0`. |
| **Rust Compiler, Runtime & Release Gate** | `just default` · `just fmt` · `just check` · `just clippy`<br>`just test` · `just workspace-test` · `just release-bins`<br>`just gates` (`dag` + `sloc` + `clean-spec`) · `just preflight-gate` | Full formatting (`cargo fmt --check`), `-D warnings` lint, workspace unit/integration tests (`gift-codegen/cranelift-cross` on ARM64), release binary build (`release-bins`), plus full end-to-end preflight gate closure (`preflight-gate`). |
| **Release Provenance & Script Tests** | `python -B scripts/check_repository_hygiene.py`<br>`python -B scripts/test_gift_release.py` | Checks pinned GitHub Action SHAs, canonical repo identity, preserved Git tags (requires `gh` auth), and unit-tests [`gift_release.py`](gift_release.py) (`ssh-keygen` required). |

For a constrained build host, lower Cargo build parallelism with `CARGO_BUILD_JOBS=1` and test parallelism with `RUST_TEST_THREADS=1` in the shell running the same gate. Use a dedicated `CARGO_TARGET_DIR` when the checkout volume is constrained, and record any configuration that affects build or test coverage. Keep fast feedback and expensive target, fuzz, or soak testing separately identifiable. Every gate MUST enforce a non-empty scan-cardinality guard (fail closed when zero targets are scanned) and demonstrate a concrete falsifiable failure mode tied to its stated property—never always-pass string-presence theater (`WS-43` anti-theatrical gate rule). [Testing and diagnostics](../docs/guides/TESTING_AND_DIAGNOSTICS.md)

## Private Release Installers

Installers fetch authenticated private GitHub release assets via `gh` and verify `SHA256SUMS` against [the release procedure](../docs/governance/REPOSITORY_HYGIENE.md#release-procedure):

| Script | Platform | Default Install Path |
| --- | --- | --- |
| [`install.sh`](install.sh) | Linux x86-64 / AArch64, macOS ARM64 | `$HOME/.local/bin` |
| [`install.ps1`](install.ps1) | Windows x86-64 | `%LOCALAPPDATA%\gift\bin` |
