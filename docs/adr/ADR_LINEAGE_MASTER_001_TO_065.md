---
id: ADR-LINEAGE-MASTER-001-065
title: Gift 不可变架构决策谱系总表（ADR-001 至 ADR-069）
version: v2.9
status: frozen
date: 2026-11-26
format: MADR v3.0 / ISO/IEC/IEEE 42010:2022 Clause 5.8
ssot_layer: 1
coverage: ADR-001..ADR-069
---

# Gift 不可变架构决策谱系总表（`ADR-001` – `ADR-069`）

> **治理铁律**：历史 ADR 永不删号或重排编号；被取代条款显式标记为 `已取代` 并指向后继决策，跨全部演进代际形成可审计 DAG。

## 演进代际总览

| 代际 | 版本 | ADR 范围 | 条目数 | 核心架构主题 | 状态分布 |
| :--- | :---: | :---: | :-: | :--- | :--- |
| **Gen 1** | `v0.x` | `ADR-001`–`ADR-013` | 13 | 核心内核、证伪方法论、Rule 34 M0 五原语、排除公理、纯 Rust 与供应链禁令 | 13 项已采纳 |
| **Gen 2** | `v1.0` | `ADR-014`–`ADR-042` | 29 | 单主干编译器、线协议编解码（`GFTSPAN1`/`GFI1`/`GFC1`/`GFCBOR1`）、MVS-2A、Wall 2、`gift-vm`、数值代数、IFC、CPS/CALM、8 前缀诊断 | 28 项已采纳 / 1 项已取代（`ADR-040`） |
| **Gen 3** | `v2.0` | `ADR-043`–`ADR-055` | 13 | Gift 3 原语极简语法、Flow-SMT 位宽合成、ISO 42010 SSOT 融合 | 10 项已采纳 / 3 项已取代（`ADR-044`、`ADR-053`、`ADR-054`） |
| **Gen 4** | `v2.4+` | `ADR-056`–`ADR-064` | 9 | `FE-01..FE-07`、14 全局关键词、单一 `{ ... }` 块定界、4×4 16 格证明闭环（`ADR-063`）、香农 6 意图槽最优（`ADR-064`） | 8 项已采纳 / 1 项已取代（`ADR-057` 缩进条款） |
| **Gen 5** | `v2.7–v2.9` | `ADR-065`–`ADR-066` | 2 | All-45 全域收敛、独立 Wall 2 TCB（`gift-verifier`）、Zone C 防火墙、`SPEC-M6` `< 16 KiB` Wasm（`6,149 B`）、`gift-ops` 原语、全仓真理对齐与双轨归档收口 | 2 项已采纳 |

## 关键替代演进链

- `ADR-040`（30 关键词旧表层）→ `ADR-043`/`ADR-044`（3 原语 / 12 关键词）→ `ADR-063`/`ADR-064`（`14` 全局 + `3` 上下文 + `2` 循环关键词）。
- `ADR-053` / `ADR-057`（`{ ... }` 与 `:` 缩进双模式）→ `ADR-063`/`ADR-064`/`ADR-065`（统一单一 `{ ... }` 块定界与 $\le 44$ 条严格 LL(1) 规则，由 `Gift14_Complete44LL1Grammar.lean` 机检通过）。
- `ADR-054`（过渡双入口）→ `ADR-061`（`FE-06` 统一 `giftc` CLI）→ `ADR-065`（12-Crate 纯 Rust 工作区）→ `ADR-066`（真理对齐、冲突权衡与遗留控制面只读归档保留）。

## 全规范域绑定映射（`SPEC-M1`–`SPEC-M8`、`SPEC-INFO-01/02`）

- `SPEC-M1` 词法物理层（`ADR-028`、`ADR-044`、`ADR-045`、`ADR-057`）
- `SPEC-M2` 句法、LL(1) CST 与格式化（`ADR-043`、`ADR-051`、`ADR-053`、`ADR-056`、`ADR-063`、`ADR-064`）
- `SPEC-M3` 作用域、模块与版次演化（`ADR-013`、`ADR-024`、`ADR-039`、`ADR-049`、`ADR-050`、`ADR-058`、`ADR-059`）
- `SPEC-M4` 静态语义、类型、内存与证明（`ADR-002`、`ADR-004`、`ADR-012`、`ADR-014`、`ADR-016`–`ADR-027`、`ADR-029`–`ADR-030`、`ADR-034`、`ADR-046`–`ADR-048`、`ADR-052`、`ADR-060`）
- `SPEC-M5` 工具链、CLI、LSP 与 SSOT 同步（`ADR-001`、`ADR-003`、`ADR-007`、`ADR-011`、`ADR-036`–`ADR-038`、`ADR-041`、`ADR-055`、`ADR-061`、`ADR-062`、`ADR-066`）
- `SPEC-M6` UI/客户端边界与 `< 16 KiB` Wasm（`ADR-042`、`ADR-065`）
- `SPEC-M7` `Rust-0` 语法边界与独立 Wall 2 TCB（`ADR-017`、`ADR-018`、`ADR-020`、`ADR-021`、`ADR-022`、`ADR-065`）
- `SPEC-M8` 16 格证明矩阵、30 理论与自举试炼场（`ADR-063`、`ADR-064`、`ADR-065`）

## Gen 6 补充演进裁决（`ADR-067` – `ADR-069`）

| ADR | 标题 | 状态 | 权威文件 |
| :---: | :--- | :---: | :--- |
| **`ADR-067`** | 语法帕累托权衡拐点与永久否决方案登记 | 已采纳 | [`ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md`](ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md) |
| **`ADR-068`** | 单一表层终态——分期删除 30 关键字 legacy 与 `v27_*` 对照实现 | 已采纳（P1 完成） | [`ADR-068_SINGLE_SURFACE_NO_LEGACY.md`](ADR-068_SINGLE_SURFACE_NO_LEGACY.md) |
| **`ADR-069`** | 全仓世界标准归一、编译器架构总收敛与老设计/垃圾处置清单 | 已采纳 | [`ADR-069_WORLD_STANDARD_UNIFICATION_AND_LEGACY_DISPOSITION.md`](ADR-069_WORLD_STANDARD_UNIFICATION_AND_LEGACY_DISPOSITION.md) |
