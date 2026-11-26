# Gift 全历史 ADR 连续编号谱系表（ADR Lineage Registry）

本文件彻底消除早期 `Vol0`（`ADR-001`–`ADR-134`）、`docs/engineering/00_constitution_and_adrs/ADR_REGISTRY.md`（`ADR-001`–`ADR-055`）与现役 `docs/adr/`（`ADR-056`–`ADR-064`）之间的编号重叠，建立唯一连续权威映射：

| 编号区间 | 历史归属 | 现行状态 | 权威映射说明 |
| :--- | :--- | :--- | :--- |
| `HIST-ADR-001` – `HIST-ADR-134` | `docs/archive/Vol0_Governance_Index/` | 只读历史溯源 | 早期 30 关键字 / M1–M43 阶段决策；核心内核定理（Wall 2、MVS-2A、`PersistedCps`、IFC、CALM、Decimal）已无损继承至现役 `docs/spec/` 与 `proofs/lean4/Gift01..48`，表层旧 30 关键字条款已由 `ADR-056`–`ADR-064` 正式取代 |
| `ENG-ADR-001` – `ENG-ADR-055` | `docs/engineering/00_constitution_and_adrs/ADR_REGISTRY.md` | 工程基线参考 | 单主干 6 阶段编译器与 ISO 42010 工程图谱基线决策 |
| **`ADR-056` – `ADR-064`** | **`docs/adr/`（现役唯一最高裁决权威）** | **现行冻结（Frozen）** | 统领完整前端定型（`FE-01..FE-07`）、纯 Rust BLAKE3 同步（`ADR-062`）、16 格纯值唯一 `<-` 范式闭合（`ADR-063`）与香农 6 槽位及 `TD-1..TD-5` 最终锁死（`ADR-064`） |
