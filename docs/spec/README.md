---
spec_id: SPEC-INDEX-00
id: SPEC-INDEX-00
title: Gift 规范文档总索引
status: active
version: 0.1.0
canonical_owner: docs/spec/README.md
cell: I1..I5->O4/Spec-Index
discipline: Meta/Information-Org
axis: Canonical-Spec-Index
owns_goals: []
covers_goals: []
---

# Gift 规范文档总索引（`docs/spec/`）

本目录为 Gift 单仓正交四层信息架构中的 **Layer 1 规范性权威文档层**，收录冻结语言宪法、词法与文法规范、类型与证明语义、Wall 2 可信计算基契约、四阶段闭环软件工程主循环规范及边界宪法。机器可读基准（`tokens.json`、`grammar.ebnf`、`stdlib.sig`、`wire_formats.schema.json` 等）存放于 `docs/spec/ref/`，具有高于 Markdown 文本的最终裁决权。

## 1. 宪政总纲、工程闭环与治理契约

| 规范编号 | 文档 | 核心覆盖范围 |
| :--- | :--- | :--- |
| `SPEC-CONST-00` | [`00_CONSTITUTION_AND_NUMBERS.md`](./00_CONSTITUTION_AND_NUMBERS.md) | Gift 语言宪法、P-1 零重载 22 关键字自举拐点、四级证据格与冻结主数值总账。 |
| `SPEC-WORKFLOW-01` | [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](./CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md) | 四阶段闭环软件工程主循环规范（意图约束、证据闸门、三区人机协同与运行态反馈回写）。 |
| `SPEC-RULEBOOK-01` | [`MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md`](./MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md) | 全域规则总册与机械强控矩阵，映射语言、Wall 2、系统 IR 与线格式门禁。 |
| `SPEC-HB-01` | [`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](./HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md) | 诚实边界、五大不可突破定律与统一可判定性宪法。 |
| `SPEC-INFO-01` | [`INFORMATION_REPRESENTATION_STANDARD.md`](./INFORMATION_REPRESENTATION_STANDARD.md) | 信息表征与 `RequirementId -> ConstraintId` 需求追溯标准。 |
| `SPEC-INFO-02` | [`WORLD_STANDARD_DOCS_ARCHITECTURE.md`](./WORLD_STANDARD_DOCS_ARCHITECTURE.md) | 单仓正交四层信息架构与零漂移文档规范。 |

## 2. 语言核心、编译前端与客户端边界规范（M1–M8）

| 规范编号 | 文档 | 核心覆盖范围 |
| :--- | :--- | :--- |
| `SPEC-M1` | [`M1_LEXER_PHYSICAL.md`](./M1_LEXER_PHYSICAL.md) | 物理词法层、纯 ASCII 标识符、精确十进制字面量与无分号续行规则。 |
| `SPEC-M2` | [`M2_SYNTAX_CST_FMT.md`](./M2_SYNTAX_CST_FMT.md) | 0 冲突 LL(1) 文法、无损 CST 与规范格式化器契约。 |
| `SPEC-M3` | [`M3_SCOPE_MODULE_EDITION.md`](./M3_SCOPE_MODULE_EDITION.md) | 作用域解析、模块可见性、工作区边界与 Edition 演进规则。 |
| `SPEC-M4` | [`M4_SEMANTICS_TYPES_PROOFS.md`](./M4_SEMANTICS_TYPES_PROOFS.md) | 类型系统、物理量纲、代数效应、MVS-2A 所有权推断与证明语义。 |
| `SPEC-M5` | [`M5_TOOLCHAIN_CLI_LSP_PARETO.md`](./M5_TOOLCHAIN_CLI_LSP_PARETO.md) | 工具链、CLI、增量 LSP 协议与人机交互帕累托契约。 |
| `SPEC-M6` | [`M6_UI_CLIENT_BOUNDARY_PASS5.md`](./M6_UI_CLIENT_BOUNDARY_PASS5.md) | 客户端边界、增量 DBSP 投影与 `< 16 KiB` Wasm 体积预算。 |
| `SPEC-M7` | [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](./RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md) | Rust-0 目标子集语法边界、`16 KiB` 栈深审计与 Wall 2 独立验证器宪法。 |
| `SPEC-M8` | [`PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md) | 4 跳 × 4 公理 16 格封闭证明矩阵、`G-01..G-20` 目标与 `T-01..T-30` 形式化理论索引。 |

## 3. 互操作、迁移与供应链安全专项规范

| 规范编号 | 文档 | 核心覆盖范围 |
| :--- | :--- | :--- |
| `SPEC-LIFT-01` | [`SEMANTIC_LIFTER_BOUNDARY_SPEC.md`](./SEMANTIC_LIFTER_BOUNDARY_SPEC.md) | 外部仓库语义提升器四层能力边界（Tier 0–Tier 3）、`decide()` 空洞保守性与双轨影子对拍。 |
| `SPEC-PQC-01` | [`PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md`](./PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md) | 供应链安全、SLSA 溯源与后量子密码敏捷性契约。 |

## 知识图谱关联边

- `[parent-index]` $\to$ [`docs/README.md`](../README.md)
- `[indexes]` $\to$ [`00_CONSTITUTION_AND_NUMBERS.md`](./00_CONSTITUTION_AND_NUMBERS.md)
- `[indexes]` $\to$ [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](./CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md)
- `[indexes]` $\to$ [`MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md`](./MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md)
- `[indexes]` $\to$ [`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](./HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md)
- `[indexes]` $\to$ [`SEMANTIC_LIFTER_BOUNDARY_SPEC.md`](./SEMANTIC_LIFTER_BOUNDARY_SPEC.md)
- `[indexes]` $\to$ [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](./RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)
- `[indexes]` $\to$ [`PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)
- [`OVERVIEW_EN.md`](OVERVIEW_EN.md) — Native English specification and architecture overview
