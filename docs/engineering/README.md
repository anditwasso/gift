# 工程文档目录（`docs/engineering/`）

本目录集中存放 Gift 的工程架构规范、编译器与运行时技术参考、需求追溯矩阵，以及依据 ISO/IEC/IEEE 42010 生成的只读工程视图投影。

## 1. 手工维护的工程参考与架构文档

| 文档路径 | 文档定位 | 核心范围 |
| :--- | :--- | :--- |
| [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) | 架构标准 | 11-Crate 工作区拓扑、分层边界与依赖约束。 |
| [`ARCHITECTURE_RUNBOOK.md`](./ARCHITECTURE_RUNBOOK.md) | 运行与运维手册 | 本地/CI 校验、受限容器串行模式、Day-2 灾备与 Wasm 客户端集成。 |
| [`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) | 单主干编译器规范 | 6 阶段单主干编译管线、无兜底降级与验证契约。 |
| [`CLI_REFERENCE.md`](./CLI_REFERENCE.md) | 命令行参考 | `giftc` 子命令、退出码与集成示例。 |
| [`CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](./CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md) | 核心产品与运行时不变量 | M0 封闭核心、`SEC-INV-1..5`、`Q0–Q7` 资格链与双时态账本不变量。 |
| [`ENGINEERING_ROADMAP_45_CLOSURE.md`](./ENGINEERING_ROADMAP_45_CLOSURE.md) | 工程闭环台账 | 45 项工程条目收口状态与 Anti-NIH 边界。 |
| [`00_constitution_and_adrs/REQUIREMENTS_TRACEABILITY_MATRIX.md`](./00_constitution_and_adrs/REQUIREMENTS_TRACEABILITY_MATRIX.md) | 需求追溯矩阵 | 需求、规范、实现与验证门禁双向追溯表。 |

## 2. 自动生成的 ISO/IEC/IEEE 42010 只读投影

> **只读声明**：以下目录与文件为自动生成的只读架构视图投影（已在 `.gitattributes` 标记 `linguist-generated=true`），严禁手工编辑。

- [`01_architecture/`](./01_architecture/INDEX.md)、[`02_behavior_and_protocols/`](./02_behavior_and_protocols/INDEX.md)、[`03_data_security_and_proofs/`](./03_data_security_and_proofs/INDEX.md)、[`04_industrial_mbse_and_ops/`](./04_industrial_mbse_and_ops/INDEX.md)、[`05_enterprise_views/`](./05_enterprise_views/INDEX.md)、[`06_contracts_and_targets/`](./06_contracts_and_targets/INDEX.md)
- [`atlas/engineering_graphs.html`](./atlas/engineering_graphs.html)、[`ENGINEERING_MANIFEST.json`](./ENGINEERING_MANIFEST.json)
