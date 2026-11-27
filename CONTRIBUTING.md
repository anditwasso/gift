# 贡献指南

欢迎向 Gift 仓库提交代码、形式化证明、文档修订与缺陷报告。参与协作前，请先阅读 [GOVERNANCE.md](GOVERNANCE.md)、[docs/GOVERNANCE.md](docs/GOVERNANCE.md) 与 [.github/CODE_OF_CONDUCT.md](.github/CODE_OF_CONDUCT.md)。若发现安全漏洞，请勿提交公开 Issue，而应按 [.github/SECURITY.md](.github/SECURITY.md) 指引私下报告；常规使用问题请参阅 [.github/SUPPORT.md](.github/SUPPORT.md)。

仓库地址：[`https://github.com/gift-lang/gift`](https://github.com/gift-lang/gift)。

## 工作跟踪契约

- 所有功能开发、缺陷修复、架构演进及规范变更均须关联对应的 Issue、RFC（[rfcs/README.md](rfcs/README.md)）或 ADR 编号（[docs/adr/README.md](docs/adr/README.md)）。
- 涉及跨 crate 依赖、验证器依赖上限或 Wasm 产物体积预算的变更，须同步对照 [BOUNDARY_MANIFEST.json](BOUNDARY_MANIFEST.json) 与 [docs/spec/00_CONSTITUTION_AND_NUMBERS.md](docs/spec/00_CONSTITUTION_AND_NUMBERS.md) 进行核查。
- 若变更影响模块状态、数量或规范覆盖范围，须在同一 Pull Request 中同步更新 [docs/MASTER_STATUS_TABLE.md](docs/MASTER_STATUS_TABLE.md)。

## Pull Request 流程

1. 从默认分支切出主题明确的特性或修复分支，保持单次 PR 变更范围聚焦、可独立审阅。
2. Rust 代码须遵循 Rust 2024 Edition，严禁绕过 `#![forbid(unsafe_code)]`，并满足 `gift-verifier`（3 依赖）与 `gift-client-wasm`（`no_std`、`< 16 KiB`）的边界要求。
3. Lean 4 证明变更须兼容 `proofs/lean4/lean-toolchain`（Lean 4.36.0），保持 `0 sorry`、`0 admit`、`0 custom axiom`，并通过 `proofs/lean4/Audit/AxiomCheck.lean` 审计。
4. 在 PR 描述中简要说明变更动机、关联工单或 ADR 编号，以及本地实际执行的验证命令与输出摘要。

## 提交信息规范（Conventional Commits）

提交标题须采用 `<type>(<scope>): <subject>` 格式，保持简明、客观的陈述语气：

- 常用 `<type>`：`feat`、`fix`、`proof`、`docs`、`refactor`、`test`、`ci`、`chore`。
- 常用 `<scope>`：具体 crate 名（如 `gift-verifier`、`gift-v1-frontend`）、`lean4`、`spec`、`adr`、`ssot`。
- 示例：`fix(gift-verifier): enforce strict wire framing bounds`、`proof(lean4): close lemma in core semantics`。

## 本地验证

提交 Pull Request 前，请按需在本地运行以下验证脚本（详细环境要求见 [docs/guides/ARCHITECTURE_RUNBOOK.md](docs/guides/ARCHITECTURE_RUNBOOK.md)）：

```bash
# 1. 快速静态预检（5 项核心零依赖门禁；追加 --all 可运行全部 8 项含遗留矩阵审计）
PYTHONDONTWRITEBYTECODE=1 python3 scripts/preflight.py

# 2. 全量验证（Rust 格式化/Clippy/工作区测试 + Wasm < 16 KiB 体积门禁 + SSOT + Lean 4 证明与公理检查）
bash scripts/verify_all.sh
```
