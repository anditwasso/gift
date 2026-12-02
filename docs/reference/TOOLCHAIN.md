> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/reference/TOOLCHAIN.md)

# Gift Toolchain & Build Configuration Reference (`v0.2.0`)

This reference documents pinned compiler/proof toolchains, Cargo feature lanes, and VS Code integration. Exact CLI flags live in [CLI_REFERENCE.md](CLI_REFERENCE.md); the complete change-scope gate & verification matrix lives in [`scripts/README.md`](../../scripts/README.md#verification-commands).

## 1. Pinned Toolchains

| Component | Pin Authoritative Source | Exact Version / Constraint |
| --- | --- | --- |
| **Rust Compiler & Cargo** | [`rust-toolchain.toml`](../../rust-toolchain.toml) · [`Cargo.toml`](../../Cargo.toml) | Rust `1.100.0`, Edition `2024`, Cargo `resolver = "3"`, `rust-version = "1.100"` |
| **Lean 4 Proof Assistant** | [`proofs/lean4/lean-toolchain`](../../proofs/lean4/lean-toolchain) | `leanprover/lean4:v4.36.0` |
| **Just Task Runner** | [`.devcontainer/devcontainer.json`](../../.devcontainer/devcontainer.json) | `1.39.0` (Windows local install: `cargo install --locked --version 1.39.0 --root target/tools --target-dir target/tool-build just`) |
| **Python Static Tooling** | [`justfile`](../../justfile) | Python `3.11+` (`python -B` on Windows / `python3 -B` on Unix) |

### Setup Verification

```sh
cargo --version
rustup component add clippy rustfmt
rustup target add wasm32-unknown-unknown
cd proofs/lean4 && elan toolchain install "$(cat lean-toolchain)" && lake --version
```

On Windows with a custom Elan location, expose Elan's `bin` directory on `PATH` and set `ELAN_HOME` in the shell running `just`. From `proofs/lean4/`, check `lake --version` and `lean --print-prefix` before running the proof gate. The release-contract tests also need `ssh-keygen` on that shell's `PATH`. A Git for Windows installation can supply it from its `usr/bin` directory. [Local tool setup](../../scripts/README.md#local-tool-setup)

## 2. Build Feature Profiles (Wall 1 Dual-Lane vs Wall 2 Zero-Dep)

The [workspace snapshot](../generated/SYSTEM_SNAPSHOT.md#workspace-topology) lists crate manifests, their feature definitions, and dependency inventory. Wall 2's zero external dependency requirement is enforced by the [trust boundary gate](../../TRUST_BOUNDARY.md). Use the commands below to select features per package. Cargo still uses each dependency's requested features and defaults.

| Build Profile | Cargo Command | Behavior & Use Case |
| --- | :--- | :--- |
| **Default Industrial Profile** | `cargo build --locked -p giftc -p gift-verifier -p gift-ops` | Enables all default Wall 1 industrial libraries (`cranelift-backend`, `wasm-wheels`, `egg`, `blake3`, `clap`, `miette`, `lsp-types`, `serde`, `toml`); `gift-verifier` stays 0-dep. |
| **Compiler without industrial CLI** | `cargo build --locked -p giftc --no-default-features` | Disables `giftc`'s `industrial-cli` feature (`clap` and `miette`). The internal dependencies retain their defaults, including Cranelift. |
| **Multi-Arch Cranelift Profile** | `cargo build --locked -p giftc --features cranelift-cross` | Enables simultaneous x86-64, AArch64, and RISC-V 64 Cranelift object emission in `gift-codegen` (used in ARM64 CI runs). |
| **Direct emitter crate** | `cargo check --locked -p gift-codegen --no-default-features` | Disables the crate's Cranelift and Wasm wheel features. The current `gift-ir` dependency still enables `egg` and `blake3`. |
| **Dependency-free IR crate** | `cargo check --locked -p gift-ir --no-default-features` | Disables that crate's optional wheels, leaving no external dependency in this standalone selection. |

Use `cargo tree --locked -p <package> --no-default-features` to verify the resolved dependency closure for a selection.

<a id="build-targets"></a>

Build targets emitted by `giftc build` are cataloged in [CLI_REFERENCE.md#build-targets](CLI_REFERENCE.md#build-targets).

## 3. Task Runner (`justfile`) & VS Code Extension

[`justfile`](../../justfile) exposes composable entrypoints (`just check`, `just clippy`, `just test`, `just dag`, `just sloc`, `just spec-check`, `just docs-sync`, `just docs-check`, `just gates`, `just proofs`); see the full scope-to-invariant matrix in [`scripts/README.md`](../../scripts/README.md#verification-commands).

VS Code integration settings live in [`editors/vscode-gift/README.md`](../../editors/vscode-gift/README.md) (`gift.lsp.path`, `gift.lsp.enabled`, `gift.lsp.serverArgs`, `gift.lsp.trace.server`, `gift.dap.path`, `gift.dap.args`).
