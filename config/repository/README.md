# 仓库工作追踪合同说明

- **身份与进度契约**：[`work-tracking-contract.json`](work-tracking-contract.json) 固定 `G`（根目标）与 `U`（稳定问题主题）的语义边界，防止将 Issue、分支或提交数量误用为工程进度。
- **现行运维控制面**：所有原子发布、Worktree CAS 结算、SIGTERM 优雅退场与 GDPR PITR 恢复已收口到纯 Rust crate `crates/gift-ops`；原 TypeScript 控制面动态投影文件（`current-state.yaml`、`rolling-plan.md`、`work-selection.md`、`work-packages/`）已清理并在 Git 历史 `2157b750` 保留。
- **核心架构与规则**：见 [`docs/engineering/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](../../docs/engineering/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md) 与 [`AGENTS.md`](../../AGENTS.md)。
