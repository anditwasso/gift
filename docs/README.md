# Gift 文档索引与导航

本目录是 Gift 语言的单一权威文档入口，按「规范标准、架构决策、工程参考、治理台账、形式化证明、历史归档」六类身份域严格分治。

> **语言与合规约定**：所有规范性技术文档、架构决策记录（ADR）、工程手册与治理文档均采用正式简体中文编写；法律与开源合规文件（根目录 `LICENSE`、`NOTICE`、`CITATION.cff` 及 `.github/SECURITY.md`、`.github/CODE_OF_CONDUCT.md`）保持英文原文。

## 1. 文档体系总览

| 文档域 | 入口路径 | 权威级别与职责 |
| :--- | :--- | :--- |
| **规范性标准** | [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](./spec/00_CONSTITUTION_AND_NUMBERS.md) | 语言表面语法、静态语义、效应与区域隔离、线协议及冻结数值的规范性定义。 |
| **架构决策记录** | [`docs/adr/README.md`](./adr/README.md) | 不可变架构决策台账（`ADR-056..ADR-070`）与全量谱系（[`ADR_LINEAGE_MASTER.md`](./adr/ADR_LINEAGE_MASTER.md)）。 |
| **工程架构与运维手册** | [`docs/engineering/ARCHITECTURE_STANDARD.md`](./engineering/ARCHITECTURE_STANDARD.md)<br>[`docs/engineering/ARCHITECTURE_RUNBOOK.md`](./engineering/ARCHITECTURE_RUNBOOK.md)<br>[`docs/engineering/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](./engineering/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md) | 11-Crate 工作区拓扑标准、本地/CI 运行与灾备手册、核心运行时不变量与 CLI 参考（[`CLI_REFERENCE.md`](./engineering/CLI_REFERENCE.md)）。 |
| **治理与状态台账** | [`docs/GOVERNANCE.md`](./GOVERNANCE.md)<br>[`docs/MASTER_STATUS_TABLE.md`](./MASTER_STATUS_TABLE.md) | 文档写入准入、四层权威层级、变更闭合规则及全仓唯一实现/验证状态台账。 |
| **形式化证明** | [`proofs/README.md`](../proofs/README.md) | Lean 4.36.0 形式化证明工程（57 模块、`0 sorry`）与定理追溯索引（[`THEOREM_INDEX.md`](../proofs/THEOREM_INDEX.md)）。 |
| **可执行示例** | [`examples/README.md`](../examples/README.md) | 正向可运行 `.gift` 示例、负向诊断夹具与自举验证套件分类说明。 |
| **历史归档** | [`docs/archive/00_ARCHIVE_INDEX.md`](./archive/00_ARCHIVE_INDEX.md) | 只读历史索引，不具备现行规范效力。 |
