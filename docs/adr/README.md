---
id: ADR-INDEX
status: frozen
cell: I1,I5->O1,O4/Pareto
discipline: Meta/Decision-Registry
axis: Pareto-Rationale
---

# Gift 架构决策记录索引（`ADR-056` – `ADR-066`）

> **格式规范**：MADR v3.0 · ISO/IEC/IEEE 42010:2022 Clause 5.8。  
> **演进脉络**：历史决策 `ADR-001`–`ADR-055` 总览见 [历史 ADR 注册表](../engineering/00_constitution_and_adrs/ADR_REGISTRY.md) 与 [不可变决策谱系总表](./ADR_LINEAGE_MASTER_001_TO_065.md)；本单仓最新帕累托裁决如下表所示。

| ADR 编号 | 关联单元 | 核心裁决摘要 | 详情 |
| :--- | :---: | :--- | :--- |
| **ADR-056** | `FE-01` | 具名实体圆括号构造 `Vault(buyer: 100)` 与 `{ ... }` 代码块正交分离 | [ADR-056](./ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md) |
| **ADR-057** | `FE-02` | 无分号 3 条确定性续行律；代码块统一收口至单一 `{ ... }` | [ADR-057](./ADR-057_FE02_DETERMINISTIC_THREE_LAW_CONTINUATION.md) |
| **ADR-058** | `FE-03` | 词法级零字段遮蔽（`E-SCOPE-FIELD-SHADOW`）与仅实体自身可变局部性 | [ADR-058](./ADR-058_FE03_LEXICAL_ZERO_SHADOW_ENTITY_LOCALITY.md) |
| **ADR-059** | `FE-04` | `port` 与导出实体强制契约签名（`E-TYPE-BOUNDARY-SIGNATURE-REQUIRED`） | [ADR-059](./ADR-059_FE04_BOUNDARY_CONTRACT_FIREWALL.md) |
| **ADR-060** | `FE-05` | $N$ 元守恒律位宽收缩、端口/布局防崖哨兵与 `QF_NIA` 诚实边界 | [ADR-060](./ADR-060_FE05_NARY_CONSERVATION_BITWIDTH_AND_QFNIA_HONESTY.md) |
| **ADR-061** | `FE-06/07` | 统一单语言 `giftc` CLI（`--legacy-ir` 降级）+ 原生 LSP `inlayHint` | [ADR-061](./ADR-061_FE06_FE07_UNIFIED_CLI_LSP_INLAY_HINTS.md) |
| **ADR-062** | `Docs-Sync` | 纯 Rust BLAKE3 三方失步锁、`llms.txt` 与矩阵投影 | [ADR-062](./ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md) |
| **ADR-063** | `16-Cell` | 4×4 证明总纲、纯值方法 + 唯一 `<-` + Perceus 与 `Never` 早退统一 | [ADR-063](./ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md) |
| **ADR-064** | `Shannon` | 香农信源–信道最优、6 意图槽位、`TD-1..TD-5` 与 20 证明目标 | [ADR-064](./ADR-064_SHANNON_INTENT_SLOTS_AND_20_PROOF_GOALS.md) |
| **ADR-065** | `v2.7–v2.9` | All-45 收敛、`gift-verifier` 独立 Wall 2、`gift-ops`、`< 16 KiB` Wasm | [ADR-065](./ADR-065_v27_All45_Convergence_And_ZoneC_Boundary.md) |
| **ADR-066** | `Alignment` | 全仓真理对齐、5 项冲突设计权衡与无用遗产精确剪枝 | [ADR-066](./ADR-066_Truth_Alignment_And_Conflict_Resolution.md) |

> 全历史连续编号谱系见 [ADR_LINEAGE.md](./ADR_LINEAGE.md) 与 [ADR_LINEAGE_MASTER_001_TO_065.md](./ADR_LINEAGE_MASTER_001_TO_065.md)。

---

## 知识图谱关联边（Knowledge Graph Edges）
- `[refines]` $\to$ [统一宪法总纲](../spec/00_CONSTITUTION_AND_NUMBERS.md)
- `[supersedes]` $\to$ [历史 ADR 注册表](../engineering/00_constitution_and_adrs/ADR_REGISTRY.md)
