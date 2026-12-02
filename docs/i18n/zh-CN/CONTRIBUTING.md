> **语言**: [English](../../../CONTRIBUTING.md) | **简体中文**

# 参与贡献 Gift

感谢你为 Gift（`v0.2.0`）做出贡献。在提交 Pull Request 之前，请先阅读 [GOVERNANCE.md](GOVERNANCE.md)、[STABILITY.md](STABILITY.md)、[`.github/CODE_OF_CONDUCT.md`](.github/CODE_OF_CONDUCT.md) 以及 `docs/contributing/` 下的工程与写作宪法：

- [`docs/contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md`](../../contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md) —— 面向公众的严谨行文、术语纪律与文档卫生标准。
- [`docs/contributing/TEST_CODE_SEPARATION_CONSTITUTION.md`](../../contributing/TEST_CODE_SEPARATION_CONSTITUTION.md) —— Wall 1 / Wall 2 测试代码物理分离的强制规则。
- [`docs/governance/WORLD_STANDARD_ENGINEERING_RULES.md`](../../governance/WORLD_STANDARD_ENGINEERING_RULES.md) —— 核心 Rust、Lean 4、注释与格式化规范。
- [`docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md`](../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) —— 横跨规范、IR、运行时与文档的双轴 MECE 概念边界宪法。

若需报告安全漏洞，**切勿**开启公开 Issue，请改按 [SECURITY.md](SECURITY.md) 与 [`docs/reference/SECURITY_AND_THREAT_MODEL.md`](../../reference/SECURITY_AND_THREAT_MODEL.md) 的私密渠道披露。

[Rust 工具链](../../../rust-toolchain.toml)与 [Lean 工具链](../../../proofs/lean4/lean-toolchain)已在仓库中锁定。本地工具安装请参见 [scripts/README.md](../../../scripts/README.md#local-tool-setup)，权威门禁矩阵请参见[验证命令](../../../scripts/README.md#verification-commands)。

新增、改写或退役信息时，请遵守[知识变更规则](../../governance/DOCS_ARCHITECTURE.md#knowledge-changes)，并在同一次变更中将所有有效增量合入当前归属文档。

## 硬架构不变量（`ARCHITECTURE.md`、`TRUST_BOUNDARY.md`）

若 Pull Request 违反以下任意宪法级不变量，CI（`just dag`、`just sloc`、`just spec-check`、`just docs-check`）将直接拒绝合入：

1. **27-Crate 无环工作区 DAG 与 Wall-2 隔离**：27 个 crate（[Cargo.toml](../../../Cargo.toml)）之间零工作区环路；`gift-tcb-core` 保持出度 `0`；全部 12 个 `tcb/gift-mk-*` 微核仅依赖 `gift-tcb-core`；Layer-2 crate（`gift-mem`、`gift-effect`、`gift-verify`）禁止横向依赖；Wall 1 crate 不得存在任何通向 Wall 2 的依赖路径；全部 27 个 crate 强制 `#![forbid(unsafe_code)]`；Wall 2（`gift-tcb-core` `<= 2,000`、`gift-verdict-mux` `<= 220`、`gift-verifier` `<= 400`、各 `gift-mk-*` `<= 450` SLOC）保持 **0** 外部依赖、`#![no_std]` 库合规，且 `src/` 中保持 **0** 行内联 `#[cfg(test)]` 代码（[`TEST_CODE_SEPARATION_CONSTITUTION.md`](../../contributing/TEST_CODE_SEPARATION_CONSTITUTION.md)）。
2. **特性门控的 Wall 1 库（`Cargo.lock`）**：Wall 1 内部的第三方 crate（如 Cranelift 与 Wasm 轮子）MUST 按 [GOVERNANCE.md](GOVERNANCE.md#43-宪法底线不可豁免不变量) 进行特性门控，并在支持的路径上保持 `--no-default-features` 自举能力完整。
3. **确定性编译、路径卫生与文档同步**：编译器热路径 MUST 使用确定性序结构（`BTreeMap`/`BTreeSet`、稠密 ID —— 零 `HashMap`/`RandomState`）。活跃文件路径 MUST 为纯 ASCII、避开 Windows 保留设备名（`CON`、`PRN`、`AUX`、`NUL` 等）、按 [`.gitattributes`](../../../.gitattributes) 保持 `LF`（`\n`）换行符，且不得包含 `target/`、`.gift_cache/`、`.DS_Store` 或本机绝对路径。生成的快照（[SYSTEM_SNAPSHOT.md](docs/generated/SYSTEM_SNAPSHOT.md)、[THEOREM_INDEX.md](proofs/THEOREM_INDEX.md)）MUST 通过 `just docs-sync` / `just docs-check` 保持同步。

## 主干开发工作流（Trunk-Based Development）

1. **从 `main` 创建分支**：每次变更创建一个聚焦分支（例如 `feat/codegen-macho64-reloc`、`fix/tcb-gfc3-bounds`、`proof/lean4-memir`、`docs/ssot-cleanup`）。发起评审前先干净变基（rebase）至 `main`。
2. **约定式提交（Conventional Commits）**：提交标题格式为 `<type>(<scope>): <subject>`（`feat`、`fix`、`proof`、`docs`、`refactor`、`test`、`ci`、`chore`），并填写具体作用域。
3. **跨层闭环**：将实现代码、[Clean Spec](../../../spec/README.md) 或 [OPEN_GAPS.md](../../../OPEN_GAPS.md) 更新、文档与测试一并落地；最终推送 PR 前按 [`scripts/README.md`](../../../scripts/README.md#verification-commands) 在本地跑通全套门禁（`just dag`、`just sloc`、`just spec-check`、`just docs-check` 与 `python -B scripts/verify_v02_world_standard.py`），并关联相关 [ADR](../../adr/README.md)、[RFC](../../../rfcs/README.md) 或 `GAP-*` 编号。

## RFC 流程

对 21 词 Clean Spec v1.0 语法、`UpqNode` IR、线协议/ABI 契约（`GFC3-v1`、`GFI2`、`GFTSPAN1`、`GFABI1`）、Wall-2 边界、Lean 4 健全性义务、双轴 MECE 边界（[`RFC-005`](../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)）或 [STABILITY.md](STABILITY.md) 中已冻结表层的实质性变更，MUST 遵循 [rfcs/README.md](../../../rfcs/README.md) 并使用 [rfcs/0000-template.md](../../../rfcs/0000-template.md) 走 RFC 流程。
