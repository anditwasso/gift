# Gift Verification, Documentation & Release Tooling (`scripts/`)

Run these commands from the repository root. This page is the **single authoritative repository gate matrix** unifying all recipes from [`justfile`](../justfile) and [`.github/workflows/ci.yml`](../.github/workflows/ci.yml) by **change scope -> executable command -> enforced invariant**.

## Local Tool Setup

- **Required**: Git, Python 3.11+ (`python -B` recommended), Rust/Cargo matching [`rust-toolchain.toml`](../rust-toolchain.toml) (`clippy`, `rustfmt`, optional `wasm32-unknown-unknown`), and Lean/Elan matching [`proofs/lean4/lean-toolchain`](../proofs/lean4/lean-toolchain).
- **Optional**: GitHub CLI (`gh`) for `check_repository_hygiene.py`, OpenSSH `ssh-keygen` for `test_gift_release.py`, and [`just`](../.devcontainer/devcontainer.json) (`1.39.0`). Detailed install & Windows Elan notes live in [`TOOLCHAIN.md`](../docs/reference/TOOLCHAIN.md).

## Verification Commands

| Change Scope / Purpose | Authoritative Command | Mechanical Invariants Enforced |
| --- | --- | --- |
| **Docs structure, snapshots & hygiene** | `just docs-sync` (`python -B scripts/sync_docs.py`)<br>`just docs-check` (`python -B scripts/check_documentation.py`)<br>`python -B scripts/verify_v02_world_standard.py` | Regenerates [system](../docs/generated/SYSTEM_SNAPSHOT.md) and [theorem](../proofs/THEOREM_INDEX.md) projections. Checks registered page, relation and partition coverage, referenced anchors, generated freshness and selected source-owned fields. [Scope of evidence](../docs/governance/DOCS_ARCHITECTURE.md#3-enforcement-and-evidence) |
| **Star-11 DAG & Wall 2 TCB SLOC** | `just dag` (`python -B scripts/check_star11_dag.py`)<br>`just sloc` (`python -B scripts/check_tcb_sloc.py`) | Enforces acyclicity across all 27 crates, `gift-tcb-core` out-degree 0, `0` Wall 2 external crates, Wall 1 -> Wall 2 air-gap, `#![forbid(unsafe_code)]`, Wall 2 `#![no_std]`, and hard Wall 2 SLOC ceilings. |
| **Clean Spec v1.0 & Red-Team Vectors** | `just clean-spec` (`python -B spec/machine/check_clean_spec.py`)<br>`just redteam` · `just spec-check` | Verifies Clean Spec chapters, 202 BNF rules / 0 LL(1) conflicts, 98 diagnostic codes, 101 opcodes, 64 red-team vectors (`manifest_check.rs`), and Lean registry headers. |
| **Lean 4 Kernel & Zero-Sorry Proofs** | `just proofs` (`lake build && lake exe axiom-check` in `proofs/lean4/`)<br>`bash scripts/verify_lean_zero_sorry.sh --require-lean --strict-version` | Verifies zero `sorry`/`admit`, pinned Lean `v4.36.0` toolchain, clean kernel elaboration across 93 `.lean` modules, and standard-axiom-only audit (`26,731` decls). |
| **Rust Compiler, Runtime & Release Gate** | `just default` · `just fmt` · `just check` · `just clippy`<br>`just test` · `just workspace-test` · `just release-bins`<br>`just gates` (`dag` + `sloc` + `clean-spec`) · `just wave0-gate` | Full formatting (`cargo fmt --check`), `-D warnings` lint, workspace unit/integration tests (`gift-codegen/cranelift-cross` on ARM64), release binary build (`release-bins`), plus full pre-merge closure (`wave0-gate`). |
| **Release Provenance & Script Tests** | `python -B scripts/check_repository_hygiene.py`<br>`python -B scripts/test_gift_release.py` | Checks pinned GitHub Action SHAs, canonical repo identity, preserved Git tags (requires `gh` auth), and unit-tests [`gift_release.py`](gift_release.py) (`ssh-keygen` required). |

For a constrained build host, lower Cargo build parallelism with `CARGO_BUILD_JOBS=1` and test parallelism with `RUST_TEST_THREADS=1` in the shell running the same gate. Use a dedicated `CARGO_TARGET_DIR` when the checkout volume is constrained, and record any configuration that affects build or test coverage. Keep fast feedback and expensive target, fuzz, or soak testing separately identifiable. Every gate MUST enforce a non-empty scan-cardinality guard (fail closed when zero targets are scanned) and demonstrate a concrete falsifiable failure mode tied to its stated property—never always-pass string-presence theater (`WS-43` anti-theatrical gate rule). [Testing and diagnostics](../docs/guides/TESTING_AND_DIAGNOSTICS.md)

## Private Release Installers

Installers fetch authenticated private GitHub release assets via `gh` and verify `SHA256SUMS` against [the release procedure](../docs/governance/REPOSITORY_HYGIENE.md#release-procedure):

| Script | Platform | Default Install Path |
| --- | --- | --- |
| [`install.sh`](install.sh) | Linux x86-64 / AArch64, macOS ARM64 | `$HOME/.local/bin` |
| [`install.ps1`](install.ps1) | Windows x86-64 | `%LOCALAPPDATA%\gift\bin` |
