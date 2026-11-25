# Vol. 0 — 双向可追溯矩阵与零丢失机械审计报告

## 1. 全量分卷统计（零文字丢失审计）

| 卷目录 | 文件数 | 总行数 | 定位 |
|---|---:|---:|---|
| `Vol0_Governance_Index` | 2 | 553 | 治理总账、5 层职责、134 ADR 总索引与双向审计 |
| `Vol1_Surface_Grammar` | 2 | 830 | 30 关键字、0 `@`、20 阶 Pratt、ASI 与 169 条冻结 EBNF |
| `Vol2_Semantics_Memory` | 2 | 860 | 静态语义/型变/效应行 + MVS-2A/Perceus/16KB 栈界/`core_m0` |
| `Vol3_Verification_Security` | 1 | 452 | Wall 1+2 `GFC1` 证明核 + Mode 3 IFC/RLS/ZedToken/零 RCE/AI 闸门 |
| `Vol4_Concurrency_Distributed` | 1 | 457 | 结构化并发/DST + `PersistedCps`/Outbox/Saga + CALM/MPST/Raft/DBSP |
| `Vol5_Standard_Library` | 1 | 630 | `std.prelude` 与 30 个 `std.*` 零漂移权威 API 签名 |
| `Vol6_Wire_Formats_Schemas` | 1 | 521 | 8 大二进制线格式（`GFC1`/`GFI1`/`GFCBOR1`/`GFVM1` 等）与 JSON Schema |
| `Vol7_Tour_Masterpieces_Blueprint` | 3 | 1,567 | 十课教程 + 5 大零 `@` 生产范例 + 10-Crate 蓝图 + 36 条黄金测试 |
| `Vol8_Lean4_Core_Gate_16` | 16 | 11,311 | 16 个不可替代的 Gift 核心 Lean 4.36.0 机检门禁（0 sorry，23.5s 过核） |
| `Vol8_Lean4_Extended_32` | 32 | 19,017 | 32 个学科基石与扩展机制 Lean 4.36.0 归档模块（0 sorry） |
| `Vol9_Lossless_Full_SSOT_Archive` | 136 | 69,383 | M1–M43 全量 136 份原始设计规范与 14 份 ADR 台账（100% 无损保留） |
| **合计（Vol. 0 – Vol. 9）** | **197** | **105,581** | **唯一权威无损总库** |

## 2. 端到端双向可追溯链路

| 架构域 | 规范主卷 | 对应 Lean 4 核心门禁 | 对应黄金测试 | 覆盖状态 |
|---|---|---|---|---|
| 表面语法 / 30 关键字 / 0 `@` / LL(2) | Vol. 1 (`Vol1_01`, `Vol1_02`) | `Gift14` | `T01`–`T04` | PASS |
| 类型 / 型变 / 溢出 / 错误提升 | Vol. 2 (`Vol2_01`) | `Gift13`, `Gift16`, `Gift37` | `T05`–`T08` | PASS |
| MVS-2A / Perceus / 16KB 栈界 / `core_m0` | Vol. 2 (`Vol2_02`) | `Gift03`, `Gift15`, `Gift36` | `T09`–`T12` | PASS |
| 代数效应 / 能力衰减 / 零染色 | Vol. 2 (`Vol2_01`) | `Gift04`, `Gift13`, `Gift15` | `T13`–`T16` | PASS |
| Wall 1+2 `GFC1` / `Decimal` / 量纲 | Vol. 3 (`Vol3_01`), Vol. 5 | `Gift02`, `Gift08`, `Gift15` | `T17`–`T20` | PASS |
| Mode 3 IFC / `Secret` / `RelPlan` RLS | Vol. 3 (`Vol3_01`), Vol. 5 | `Gift07`, `Gift09`, `Gift13` | `T21`–`T24` | PASS |
| `PersistedCps` / Outbox / Saga / 锁序 | Vol. 4 (`Vol4_01`) | `Gift05`, `Gift06` | `T25`–`T28` | PASS |
| 零 RCE 供应链沙箱 / Zone C FFI 防火墙 | Vol. 3 (`Vol3_01`), Vol. 5 | `Gift19`, `Gift20` | `T29`–`T32` | PASS |
| AI `Untrusted` 策略闸门 / 孤儿一致性 / 全栈融合 | Vol. 3, Vol. 7 | `Gift11`, `Gift21`, `Gift48` | `T33`–`T36` | PASS |
