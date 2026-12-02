> **语言**: [English](../../../../scripts/README.md) | **简体中文**

# Gift 验证、文档与发布工具集（`scripts/`）

请在仓库根目录运行以下命令。本页是**唯一权威的仓库门禁矩阵**，按**变更范围 -> 可执行命令 -> 强制执行不变量**统一整合了 [`justfile`](../../../../justfile) 与 [`.github/workflows/ci.yml`](../../../../.github/workflows/ci.yml) 中的全部配方。

## 本地工具配置

- **必需**：Git、Python 3.11+（推荐 `python -B`）、与 [`rust-toolchain.toml`](../../../../rust-toolchain.toml) 匹配的 Rust/Cargo（含 `clippy`、`rustfmt`，可选 `wasm32-unknown-unknown`）、Node.js（用于实时 Wasm32 旗舰示例/自举执行），以及与 [`proofs/lean4/lean-toolchain`](../../../../proofs/lean4/lean-toolchain) 匹配的 Lean/Elan。
- **可选**：GitHub CLI（`gh`，用于 `check_repository_hygiene.py`）、OpenSSH `ssh-keygen`（用于 `test_gift_release.py`）以及 [`just`](../../../../.devcontainer/devcontainer.json)（`1.39.0`）。详细安装与 Windows Elan 说明请参阅 [`TOOLCHAIN.md`](../../../reference/TOOLCHAIN.md)。

## 验证命令

| 变更范围 / 用途 | 权威命令 | 强制执行的机械不变量 |
| --- | --- | --- |
| **文档结构、快照与治理提取** | `just docs-sync` (`python -B scripts/sync_docs.py`)<br>`just docs-check` (`python -B scripts/check_documentation.py`)<br>`python -B scripts/verify_v02_world_standard.py`<br>`python -B scripts/extract_constitution_and_standards.py` | 重新生成[系统快照](../../../generated/SYSTEM_SNAPSHOT.md)与[定理索引](../../../../proofs/THEOREM_INDEX.md)投影；提取 `docs/governance/EXTRACTED_PRINCIPLES_AND_STANDARDS_SSOT.md`；校验已注册页面、关系与分区覆盖率、引用锚点、生成产物新鲜度以及零遗留僵尸标记。[证据范围](../../../governance/DOCS_ARCHITECTURE.md#3-enforcement-and-evidence) |
| **工作区 DAG 与 Wall 2 TCB 检查** | `just dag` (`python -B scripts/check_star11_dag.py`)<br>`just sloc` (`python -B scripts/check_tcb_sloc.py`) | 强制全部 27 个 crate 无环、`gift-tcb-core` 出度为 0、`0` 个 Wall 2 外部依赖、Wall 1 -> Wall 2 物理隔离、`#![forbid(unsafe_code)]`、Wall 2 `#![no_std]` 以及 15/15 项 Wall 2 TCB 门禁检查。 |
| **Clean Spec v1.0 与红队向量** | `just clean-spec` (`python -B spec/machine/check_clean_spec.py`)<br>`just redteam` · `just spec-check` | 校验 Clean Spec 章节、202 条 BNF 规则 / 0 个 LL(1) 冲突、98 个诊断码、101 个操作码、64 条红队向量（`manifest_check.rs`）与 Lean 注册表头信息。 |
| **Lean 4 内核与零 `sorry` 证明** | `just proofs` (`lake build && lake exe axiom-check` in `proofs/lean4/`)<br>`bash scripts/verify_lean_zero_sorry.sh --require-lean --strict-version` | 校验零 `sorry`/`admit`、锁定 Lean `v4.36.0` 工具链、覆盖 **95** 个 `.lean` 模块的干净内核求值（**193** 个任务、**1,820** 条定理：**1,771** 条公开 + **49** 条私有，覆盖 L1 抽象模型 + L2 线格式/IR 精化）及仅限标准公理的审计（**27,337** 条声明）。 |
| **实时跨目标旗舰示例矩阵** | `python -B scripts/verify_cross_target_live.py` | 在 **61/61** 项实时检查中运行 **6/6** `examples/v1_showcase/*.gift`：x86_64 ELF64 实跑、Node Wasm32 实跑、`rustc -O3 -D warnings` Rust-0 实跑、Cranelift、AArch64、RISC-V 64、Mach-O64 临时 SHA-256 `LC_CODE_SIGNATURE`、PE32+，以及 Wall 2 GFC3 与 `10,168/10,168` 穷举 1-bit 篡改拒绝。 |
| **Stage-1/Stage-2 自举验证** | `python -B scripts/verify_bootstrap.py` | 验证 **10/10** `compiler/**/*.gift` 通过 `giftc check`，原生 `elf64`、`rust0`、Node `wasm` 与 `UpqVm` 四目标输出完全一致的确定性裁决 `108`，以及 `elf64`、`wasm`、`gfc3`、`rust0` 的 Pass 1 == Pass 2 位级一致 SHA-256。 |
| **Rust 编译器、运行时与发布门禁** | `just default` · `just fmt` · `just check` · `just clippy`<br>`just test` · `just workspace-test` · `just release-bins`<br>`just gates` (`dag` + `sloc` + `clean-spec`) · `just preflight-gate` | 完整格式检查（`cargo fmt --check`）、`-D warnings` 静态检查、工作区单元/集成测试（ARM64 上含 `gift-codegen/cranelift-cross`）、发布二进制构建（`release-bins`）以及端到端发布前预检门禁闭环（`preflight-gate`）。 |
| **发布溯源与脚本测试** | `python -B scripts/check_repository_hygiene.py`<br>`python -B scripts/test_gift_release.py` | 校验锁定的 GitHub Action SHA、规范仓库身份、保留 Git 标签（需 `gh` 认证），并对 [`gift_release.py`](../../../../scripts/gift_release.py) 运行单元测试（需 `ssh-keygen`）。 |

在资源受限的构建宿主上，可在执行同一门禁的 shell 中通过 `CARGO_BUILD_JOBS=1` 与 `RUST_TEST_THREADS=1` 降低 Cargo 构建与测试并行度。当检出磁盘空间紧张时，请设置专用 `CARGO_TARGET_DIR`，并记录任何影响构建或测试覆盖率的配置。应保持快速反馈与高开销的目标、模糊或长稳测试可独立区分。每道门禁都必须（MUST）强制非空扫描基数守卫（扫描目标数为零时失败关闭），并展示与其声明属性绑定的具体可证伪失效模式——严禁恒过字符串存在性作秀（`WS-43` 反作秀门禁规则）。[测试与诊断](../../../guides/TESTING_AND_DIAGNOSTICS.md)

## 私有发布安装脚本

安装脚本通过 `gh` 拉取已认证的私有 GitHub 发布资产，并对照[发布流程](../../../governance/REPOSITORY_HYGIENE.md#release-procedure)校验 `SHA256SUMS`：

| 脚本 | 平台 | 默认安装路径 |
| --- | --- | --- |
| [`install.sh`](../../../../scripts/install.sh) | Linux x86-64 / AArch64、macOS ARM64 | `$HOME/.local/bin` |
| [`install.ps1`](../../../../scripts/install.ps1) | Windows x86-64 | `%LOCALAPPDATA%\gift\bin` |
