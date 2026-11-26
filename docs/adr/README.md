# Gift 架构决策记录总索引（MADR v3.0 · `ADR-056` – `ADR-069`）

本目录收录 **Unified Gift Monorepo（`v2.9+`）** 的全部现役架构决策记录（MADR v3.0 格式）。全历史 6 代演进谱系（`ADR-001` – `ADR-069`）与被取代条款映射见 [`ADR_LINEAGE_MASTER_001_TO_065.md`](ADR_LINEAGE_MASTER_001_TO_065.md)。

## 现役架构决策目录（14 份）

| ADR | 核心裁决主题 | 状态 |
| :---: | :--- | :---: |
| [`ADR-056`](ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md) | `FE-01`：圆括号具名构造 `Vault(k: v)` 与 `{ ... }` 代码块正交分离 | Frozen |
| [`ADR-057`](ADR-057_FE02_DETERMINISTIC_THREE_LAW_CONTINUATION.md) | `FE-02`：无分号三条确定性续行律 | Frozen |
| [`ADR-058`](ADR-058_FE03_LEXICAL_ZERO_SHADOW_ENTITY_LOCALITY.md) | `FE-03`：词法零遮蔽与实体状态局部性 | Frozen |
| [`ADR-059`](ADR-059_FE04_BOUNDARY_CONTRACT_FIREWALL.md) | `FE-04`：边界契约显式签名防火墙（错误半径 = 1） | Frozen |
| [`ADR-060`](ADR-060_FE05_NARY_CONSERVATION_BITWIDTH_AND_QFNIA_HONESTY.md) | `FE-05`：N 元守恒位宽收缩与 `QF_NIA` 诚实边界 | Frozen |
| [`ADR-061`](ADR-061_FE06_FE07_UNIFIED_CLI_LSP_INLAY_HINTS.md) | `FE-06`/`FE-07`：单一 `giftc` 入口与 LSP Inlay Hints 透视 | Frozen |
| [`ADR-062`](ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md) | 知识图谱与纯 Rust BLAKE3 SSOT 自动投影 | Frozen |
| [`ADR-063`](ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md) | 终极前端语法（`14+3+2` / 单 `{}` / `<-` / Perceus）与 16 格闭环 | Frozen |
| [`ADR-064`](ADR-064_SHANNON_INTENT_SLOTS_AND_20_PROOF_GOALS.md) | 香农 6 意图槽位最优性与 20 项证明目标（`G-01`–`G-20`） | Frozen |
| [`ADR-065`](ADR-065_v27_All45_Convergence_And_ZoneC_Boundary.md) | v2.7 全部 45 项收敛与 Zone C 零污染边界 | Frozen |
| [`ADR-066`](ADR-066_Truth_Alignment_And_Conflict_Resolution.md) | 全仓真理对齐、5 项冲突权衡与遗留资产分层收口 | Frozen |
| [`ADR-067`](ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md) | 语法帕累托拐点（`P-1`–`P-10`）与永久否决方案登记 | Frozen |
| [`ADR-068`](ADR-068_SINGLE_SURFACE_NO_LEGACY.md) | 单一表层终态（P1–P3 分期移除旧表面）与诚实缺口 `GAP-01..03` | Frozen |
| [`ADR-069`](ADR-069_WORLD_STANDARD_UNIFICATION_AND_LEGACY_DISPOSITION.md) | 全仓世界标准归一、编译器总收敛与老设计/垃圾处置清单 | Frozen |
