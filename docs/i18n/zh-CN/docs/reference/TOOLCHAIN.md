> **语言**: [English](../../../../reference/TOOLCHAIN.md) | **简体中文**

# Gift 工具链与构建配置参考（`v0.2.0`）

本参考文档记录锁定的编译器/证明工具链、Cargo 特性通道及 VS Code 集成。精确 CLI 标志见 [CLI_REFERENCE.md](CLI_REFERENCE.md)；完整变更范围门禁与验证矩阵见 [`scripts/README.md`](../../scripts/README.md)。

## 1. 锁定工具链

| 组件 | 锁定权威源 | 精确版本 / 约束 |
| --- | --- | --- |
| **Rust 编译器与 Cargo** | [`rust-toolchain.toml`](../../../../../rust-toolchain.toml) · [`Cargo.toml`](../../../../../Cargo.toml) | Rust `1.100.0`、Edition `2024`、Cargo `resolver = "3"`、`rust-version = "1.100"` |
| **Lean 4 证明助手** | [`proofs/lean4/lean-toolchain`](../../../../../proofs/lean4/lean-toolchain) | `leanprover/lean4:v4.36.0` |
| **Just 任务运行器** | [`.devcontainer/devcontainer.json`](../../../../../.devcontainer/devcontainer.json) | `1.39.0`（Windows 本地安装：`cargo install --locked --version 1.39.0 --root target/tools --target-dir target/tool-build just`） |
| **Python 静态工具** | [`justfile`](../../../../../justfile) | Python `3.11+`（Windows 使用 `python -B` / Unix 使用 `python3 -B`） |

### 环境安装校验

```sh
cargo --version
rustup component add clippy rustfmt
rustup target add wasm32-unknown-unknown
cd proofs/lean4 && elan toolchain install "$(cat lean-toolchain)" && lake --version
```

在自定义 Elan 安装路径的 Windows 环境下，请将 Elan 的 `bin` 目录加入 `PATH`，并在运行 `just` 的 shell 中设置 `ELAN_HOME`。在运行证明门禁前，请先在 `proofs/lean4/` 目录下检查 `lake --version` 与 `lean --print-prefix`。发布契约测试还要求该 shell 的 `PATH` 中包含 `ssh-keygen`；Git for Windows 安装包可从其 `usr/bin` 目录提供该工具。[本地工具设置](../../scripts/README.md)

## 2. 构建特性配置（Wall 1 双通道 vs Wall 2 零依赖）

[工作区快照](../generated/SYSTEM_SNAPSHOT.md#workspace-topology)列出了各个 crate 清单、特性定义与依赖清单。Wall 2 的零外部依赖要求由[信任边界门禁](../../TRUST_BOUNDARY.md)强制执行。使用以下命令按包选择特性；Cargo 仍会使用每个依赖项所请求的特性与默认特性。

| 构建配置 | Cargo 命令 | 行为与适用场景 |
| --- | :--- | :--- |
| **默认工业配置** | `cargo build --locked -p giftc -p gift-verifier -p gift-ops` | 启用全部默认 Wall 1 工业库（`cranelift-backend`、`wasm-wheels`、`egg`、`blake3`、`clap`、`miette`、`lsp-types`、`serde`、`toml`）；`gift-verifier` 保持 0 依赖。 |
| **不含工业 CLI 的编译器** | `cargo build --locked -p giftc --no-default-features` | 禁用 `giftc` 的 `industrial-cli` 特性（`clap` 与 `miette`）。内部依赖保留其默认特性（含 Cranelift）。 |
| **多架构 Cranelift 配置** | `cargo build --locked -p giftc --features cranelift-cross` | 在 `gift-codegen` 中启用同步 x86-64、AArch64 与 RISC-V 64 Cranelift 目标文件发射（用于 ARM64 CI 运行）。 |
| **直接发射器 crate** | `cargo check --locked -p gift-codegen --no-default-features` | 禁用该 crate 的 Cranelift 与 Wasm 轮子特性。当前 `gift-ir` 依赖仍启用 `egg` 与 `blake3`。 |
| **无依赖 IR crate** | `cargo check --locked -p gift-ir --no-default-features` | 禁用该 crate 的可选轮子，在此独立选择下不引入任何外部依赖。 |

使用 `cargo tree --locked -p <package> --no-default-features` 核验所选配置的解析后依赖闭包。

<a id="build-targets"></a>

`giftc build` 发射的构建目标编目于 [CLI_REFERENCE.md#build-targets](CLI_REFERENCE.md#build-targets)。

## 3. 任务运行器（`justfile`）与 VS Code 扩展

[`justfile`](../../../../../justfile) 暴露可组合入口（`just check`、`just clippy`、`just test`、`just dag`、`just sloc`、`just spec-check`、`just docs-sync`、`just docs-check`、`just gates`、`just proofs`）；完整范围-不变量矩阵见 [`scripts/README.md`](../../scripts/README.md)。

VS Code 集成设置位于 [`editors/vscode-gift/README.md`](../../editors/vscode-gift/README.md)（`gift.lsp.path`、`gift.lsp.enabled`、`gift.lsp.serverArgs`、`gift.lsp.trace.server`、`gift.dap.path`、`gift.dap.args`）。
