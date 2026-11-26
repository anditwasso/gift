# Gift / SEC 历史归档与控制面保留索引（只读隔离）

> **双轨分类说明（`ADR-066`）**：
> 1. **自托管研发控制面、GitHub CI 编排与宿主/环境管理（保留在工作树供分期 Rust 迁移）**：
>    - 设计规格（11 份核心正文）：[`sec_control_plane_design/README.md`](sec_control_plane_design/README.md)
>    - 只读 TS 参考实现、5 个原 GitHub 编排工作流与动态模板：[`legacy/sec-ts-control-plane/README.md`](../../legacy/sec-ts-control-plane/README.md)
> 2. **已完全超越的旧语言/多卷宗设计（精简剪枝，完整历史在 Git `2157b750`）**：
>    - 原 `Vol0–Vol9`、`superseded_engineering_spec`、`sec_alternatives` 及老语言长文的核心工程法则已压缩提取至 [`CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](../engineering/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md)；原始字节可通过 `git show 2157b750:...` 随时检出。

## 分区锚点

- [`sec_control_plane_design/README.md`](sec_control_plane_design/README.md)：保留归档的 11 份自托管控制面、CI 会话握手与宿主生态规格。
- [`sec_original_design/README.md`](sec_original_design/README.md)：原 `sec` 旧语言设计全量快照锚点（完整版在 Git `2157b750`）。
- [`sec_alternatives/README.md`](sec_alternatives/README.md)：原 `sec` 未采纳文本语法/备选草稿锚点（完整版在 Git `2157b750`）。
