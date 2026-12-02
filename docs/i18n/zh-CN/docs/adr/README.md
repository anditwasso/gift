> **语言**: [English](../../../../adr/README.md) | **简体中文**

# 架构决策记录（ADR-056 .. ADR-077）

本索引跟踪 Gift 保留的架构决策记录（ADR）、其生命周期状态及明确的替代目标。历史记录反映决策当时的工程约束；当前规范性行为以 [Clean Spec v1.0](../../spec/README.md) 与活跃代码库为准。另见 [ADR 谱系总览](ADR_LINEAGE_MASTER.md)、[ADR 模板](ADR-000_TEMPLATE.md) 与 [RFC 流程](../../rfcs/README.md)。

## 1. ADR 目录

<a id="adr-catalog"></a>

| ID | 状态 | 文件与决策主题 | 代际 | 明确替代目标 |
| :---: | :---: | :--- | :---: | :--- |
| `ADR-056` | `accepted` | [`ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md`](ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md) · 圆括号构造器与花括号代码块语法正交性 | Gen 5 | — |
| `ADR-057` | `accepted` | [`ADR-057_FE02_DETERMINISTIC_THREE_LAW_CONTINUATION.md`](ADR-057_FE02_DETERMINISTIC_THREE_LAW_CONTINUATION.md) · 确定性三定律换行续行规则 | Gen 5 | — |
| `ADR-058` | `accepted` | [`ADR-058_FE03_LEXICAL_ZERO_SHADOW_ENTITY_LOCALITY.md`](ADR-058_FE03_LEXICAL_ZERO_SHADOW_ENTITY_LOCALITY.md) · 词法零遮蔽与实体局部性 | Gen 5 | — |
| `ADR-059` | `accepted` | [`ADR-059_FE04_BOUNDARY_CONTRACT_FIREWALL.md`](ADR-059_FE04_BOUNDARY_CONTRACT_FIREWALL.md) · 跨边界契约防火墙 | Gen 5 | — |
| `ADR-060` | `accepted` | [`ADR-060_FE05_NARY_CONSERVATION_BITWIDTH_AND_QFNIA_HONESTY.md`](ADR-060_FE05_NARY_CONSERVATION_BITWIDTH_AND_QFNIA_HONESTY.md) · $N$ 元守恒、位宽边界与 `QF_NIA` 诚实边界 | Gen 5 | — |
| `ADR-061` | `superseded` | [`superseded/ADR-061_FE06_FE07_UNIFIED_CLI_LSP_INLAY_HINTS.md`](superseded/ADR-061_FE06_FE07_UNIFIED_CLI_LSP_INLAY_HINTS.md) · 统一 CLI 与 LSP 内联提示 | Gen 5 | `SPEC-08` · [`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md) · [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) |
| `ADR-062` | `accepted` | [`ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md`](ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md) · 知识图谱与确定性 BLAKE3 SSOT 投影 | Gen 5 | — |
| `ADR-063` | `accepted` | [`ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md`](ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md) · 前端表层语法收敛与 16 格证明闭合 | Gen 5 | — |
| `ADR-064` | `accepted` | [`ADR-064_SHANNON_INTENT_SLOTS_AND_20_PROOF_GOALS.md`](ADR-064_SHANNON_INTENT_SLOTS_AND_20_PROOF_GOALS.md) · Shannon 意图槽位模型与 20 个证明目标 | Gen 6 | — |
| `ADR-065` | `accepted` | [`ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md`](ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md) · 全领域需求收敛与 Zone C 边界 | Gen 6 | — |
| `ADR-066` | `accepted` | [`ADR-066_TRUTH_ALIGNMENT_AND_CONFLICT_RESOLUTION.md`](ADR-066_TRUTH_ALIGNMENT_AND_CONFLICT_RESOLUTION.md) · 规范真实性对齐与跨文档冲突消解 | Gen 6 | — |
| `ADR-067` | `accepted` | [`ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md`](ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md) · 语法 Pareto 拐点分析与被拒备选方案 | Gen 6 | — |
| `ADR-068` | `superseded` | [`superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md`](superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md) · 单一表层语法与遗留移除 | Gen 6 | [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) · [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) · [`ADR-076`](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md) |
| `ADR-069` | `accepted` | [`ADR-069_WORLD_STANDARD_UNIFICATION_AND_LEGACY_DISPOSITION.md`](ADR-069_WORLD_STANDARD_UNIFICATION_AND_LEGACY_DISPOSITION.md) · 跨规范统一与遗留资产处置 | Gen 6 | — |
| `ADR-070` | `accepted` | [`ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) · 遗留兼容层退役与实现准入 | Gen 6 | — |
| `ADR-071` | `superseded` | [`superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md`](superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md) · 28 关键字探索与 16 格闭合 | Gen 6 | 保留健全性修复；表层语法收敛为 [`ADR-076`](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md) 中冻结的 21 词 Clean Spec v1.0 |
| `ADR-072` | `accepted` | [`ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) · 零重载关键字自举拐点、正交 SSOT 信息架构与全局 Pareto 框架 | Gen 6 | — |
| `ADR-073` | `accepted` | [`ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md`](ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) · 字典序约束 Pareto 理论与边缘边界锁定（`EB-1`–`EB-3`） | Gen 6 | — |
| `ADR-074` | `accepted` | [`ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) · 全局语法精化、人机/LSP Pareto 简化与迁移边界 | Gen 6 | — |
| `ADR-075` | `accepted` | [`ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md`](ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md) · 三区制可弹出 Rust-0 主干与语义外提 | Gen 6 | — |
| `ADR-076` | `accepted` | [`ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md`](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md) · 27-crate 双墙隔离、冻结的 21 词 Clean Spec v1.0 与双轨后端架构 | Gen 7 (`v0.2.0`) | — |
| `ADR-077` | `accepted` | [`ADR-077_FIVE_PLANE_SSOT_DOCUMENTATION_ARCHITECTURE.md`](ADR-077_FIVE_PLANE_SSOT_DOCUMENTATION_ARCHITECTURE.md) · 五平面正交 SSOT、Diátaxis 与 ISO 42010 文档架构 | Gen 7 (`v0.2.0`) | — |

## 2. 规范性 RFC 与领域架构交叉引用

`ADR-077` 之后的架构演进通过规范性 RFC 与零关键字行业领域蓝图进行治理：

- [`RFC-001`](../rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md) —— 完整泛型 `TypeTable`、固定宽度标量/数组布局、单态化与后端整合
- [`RFC-002`](../rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md) —— 类型化契约降级至 Wall 2 `GFC3-v1` 与机械 `T3` 提取路线图
- [`RFC-003`](../rfcs/RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) —— 运行时 C-ABI 防火墙、`SecretArena` 易失清零与有界 Wasm 内存
- [`RFC-004`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) —— 十大行业领域闭合（`+0` 关键字、`+0` Wall 2 SLOC）与双污点格（`Clean`、`Untrusted`、`PrivacyPhi`、`CryptoSecret`）
- [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) —— 横跨全部十大架构支柱的双轴 MECE 概念边界宪法
- [`docs/domains/README.md`](../domains/README.md) —— 全部十个 MECE 行业领域规范（`D01`–`D10`）总索引
