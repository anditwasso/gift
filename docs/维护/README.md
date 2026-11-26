# 维护这一份设计库（Layer B · 文档规范维护体系）

> **现行说明（`ADR-066` 对齐）**：本目录收敛为 3 份核心文档维护规范。产品与运行时不变量已汇总至 [`CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](../engineering/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md)，自动投影与全链路核验由 `cargo run --offline -p gift-cli --bin giftc -- docs-sync --verify-ssot .` 统一执行。

## 核心正文

| 文档 | 核心职责 |
|---|---|
| [`规格写作与完整性.md`](规格写作与完整性.md) | 规范文档写入准入、完整变化一次闭合与 ASMRVE 审查维度 |
| [`文档身份与来源保全.md`](文档身份与来源保全.md) | 四层权威、身份域合同、修改删并保全与归档剪枝边界 |

[返回文档总入口](../README.md) · [仓库开发规范](../开发/README.md)
