# 架构决策记录（ADR）治理索引

本目录共维护 **17 Active + 3 Superseded = 20 ADRs（不含模板与索引）**，包含 Gift 项目现行生效的 17 份架构决策记录（Architecture Decision Records, ADR），以及物理隔离至 [`superseded/`](./superseded/) 子目录的 3 份历史 ADR。新增或修订 ADR 须使用 [`ADR-000_TEMPLATE.md`](./ADR-000_TEMPLATE.md)；历史代际 `ADR-001..ADR-055` 的演进脉络与取代链见 [`ADR_LINEAGE_MASTER.md`](./ADR_LINEAGE_MASTER.md)。

## 1. 现行生效 ADR 索引（Active ADRs，17 份）

| 编号 | 文件名 | 裁决主题 | 代际 | 状态 |
| :--- | :--- | :--- | :---: | :---: |
| `ADR-056` | [`ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md`](./ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md) | FE-01：圆括号构造与花括号块语法正交性 | Gen 5 | `accepted` |
| `ADR-057` | [`ADR-057_FE02_DETERMINISTIC_THREE_LAW_CONTINUATION.md`](./ADR-057_FE02_DETERMINISTIC_THREE_LAW_CONTINUATION.md) | FE-02：确定性换行续行规则 | Gen 5 | `accepted` |
| `ADR-058` | [`ADR-058_FE03_LEXICAL_ZERO_SHADOW_ENTITY_LOCALITY.md`](./ADR-058_FE03_LEXICAL_ZERO_SHADOW_ENTITY_LOCALITY.md) | FE-03：词法零遮蔽与实体局部性约束 | Gen 5 | `accepted` |
| `ADR-059` | [`ADR-059_FE04_BOUNDARY_CONTRACT_FIREWALL.md`](./ADR-059_FE04_BOUNDARY_CONTRACT_FIREWALL.md) | FE-04：跨边界契约防火墙机制 | Gen 5 | `accepted` |
| `ADR-060` | [`ADR-060_FE05_NARY_CONSERVATION_BITWIDTH_AND_QFNIA_HONESTY.md`](./ADR-060_FE05_NARY_CONSERVATION_BITWIDTH_AND_QFNIA_HONESTY.md) | FE-05：$N$ 元守恒、位宽约束与 QF_NIA 诚实性边界 | Gen 5 | `accepted` |
| `ADR-062` | [`ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md`](./ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md) | 知识图谱与 BLAKE3 单一事实来源投影机制 | Gen 5 | `accepted` |
| `ADR-063` | [`ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md`](./ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md) | 前端表层语法收敛与 16 单元证明闭环 | Gen 5 | `accepted` |
| `ADR-064` | [`ADR-064_SHANNON_INTENT_SLOTS_AND_20_PROOF_GOALS.md`](./ADR-064_SHANNON_INTENT_SLOTS_AND_20_PROOF_GOALS.md) | 香农意图槽位模型与 20 项证明目标 | Gen 6 | `accepted` |
| `ADR-065` | [`ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md`](./ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md) | v2.7 全域需求收敛与 Zone C 边界界定 | Gen 6 | `accepted` |
| `ADR-066` | [`ADR-066_TRUTH_ALIGNMENT_AND_CONFLICT_RESOLUTION.md`](./ADR-066_TRUTH_ALIGNMENT_AND_CONFLICT_RESOLUTION.md) | 规范事实对齐与跨文档冲突裁决机制 | Gen 6 | `accepted` |
| `ADR-067` | [`ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md`](./ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md) | 语法帕累托拐点分析与被否决备选方案 | Gen 6 | `accepted` |
| `ADR-069` | [`ADR-069_WORLD_STANDARD_UNIFICATION_AND_LEGACY_DISPOSITION.md`](./ADR-069_WORLD_STANDARD_UNIFICATION_AND_LEGACY_DISPOSITION.md) | 跨规范统一收敛与历史资产处置方案 | Gen 6 | `accepted` |
| `ADR-070` | [`ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md`](./ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) | 历史兼容模块退役完成与实现阶段准入裁决 | Gen 6 | `accepted` |
| `ADR-072` | [`ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md`](./ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) | P-1 零重载 22 关键字自举拐点、正交四层零漂移信息架构、四阶段闭环研发管线与无限空间全局帕累托最优框架 | Gen 6 | `accepted` |
| `ADR-073` | [`ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md`](./ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) | 词典序约束多目标帕累托统一理论、双半圆证伪闭环与三大边缘边界锁定（EB-1 / EB-2 / EB-3） | Gen 6 | `accepted` |
| `ADR-074` | [`ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md`](./ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) | 全域语法精炼、人/AI/LSP 三方严格帕雷托化简、伪优雅陷阱台账与全球生态迁移硬边界 | Gen 6 | `accepted` |
| `ADR-075` | [`ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md`](./ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md) | 三区可弹出 Rust-0 单一发射主干、TargetProfile / EntrypointDescriptor 契约与 SEME-Result 语义外提 | Gen 6 | `accepted` |

## 2. 已取代历史 ADR 归档索引（`superseded/` Historical ADRs，3 份）

以下文件已移至 `docs/adr/superseded/` 物理隔离，仅作历史决策审计与谱系溯源用途，不再作为现行开发或规范实现的直接准绳：

| 编号 | 归档路径 | 历史裁决主题 | 原代际 | 取代关系与状态 |
| :--- | :--- | :--- | :---: | :--- |
| `ADR-061` | [`superseded/ADR-061_FE06_FE07_UNIFIED_CLI_LSP_INLAY_HINTS.md`](./superseded/ADR-061_FE06_FE07_UNIFIED_CLI_LSP_INLAY_HINTS.md) | FE-06 / FE-07：统一 CLI 入口与 LSP 内嵌提示规范 | Gen 5 | `superseded`（原 `--legacy-ir` 兼容标志由 `ADR-068` 废止；现行 CLI/LSP 契约统一收口于 [`SPEC-M5`](../spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md) 与 [`ADR-072`](./ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)/[`ADR-074`](./ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)） |
| `ADR-068` | [`superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md`](./superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md) | 单一表层语法原则与历史兼容层剥离 | Gen 6 | `superseded`（单一表层收口与 `GAP-01..03` 规范闭合统一由 [`ADR-072`](./ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-074`](./ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 承接取代） |
| `ADR-071` | [`superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md`](./superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md) | 极简正交表层文法、零语义重载契约与 16 单元闭环锁定 | Gen 6 | `superseded`（其 Class B 28 关键字扩张由 [`ADR-072`](./ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-074`](./ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 正式废止并收束至 `16+4+2=22` 词；全部 8 项 Class A LL(1) 与健全性修复完整吸收并锁定于 `ADR-072`/`ADR-074`） |
