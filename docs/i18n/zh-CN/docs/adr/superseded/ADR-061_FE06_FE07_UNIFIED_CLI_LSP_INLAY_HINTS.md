> **语言**: [English](../../../../../adr/superseded/ADR-061_FE06_FE07_UNIFIED_CLI_LSP_INLAY_HINTS.md) | **简体中文**

---
id: ADR-061
status: superseded
cell: I1,I5->O1,O4/Liveness+Pareto
discipline: Toolchain/Systems-UX
axis: Zero-Drift-Projection
---

> **状态更新（ADR-068 取代第 1 条的一半）**：本 ADR 把"旧 30 关键字 IR"降级为 `--legacy-ir` 兼容标志；
> `ADR-068` 已进一步**删除**该标志与整条 30 关键字表层（唯一拒绝码 `E-MIG-LEGACY-SURFACE-REMOVED`）。
> 本文件保留原裁决文本作为历史记录，现行实施状态统一以 [`ADR-072`](../ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)/[`ADR-074`](../ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 与 [`SPEC-M5`](../../archive/README.md#v01-corpus-disposition) 为准。

# ADR-061：`FE-06` 统一 `giftc` CLI 与 `FE-07` 原生 LSP `textDocument/inlayHint`

- **状态**：已裁决锁定（Accepted & Locked）
- **精化规范**：[SPEC-M5](../../archive/README.md#v01-corpus-disposition)

## 背景与核心冲突
同时保留 `giftc check`（旧 30 关键字前端）与 `giftc omega`（统一 3 原语前端）会让人类开发者与 AI 陷入“究竟哪一种才是正式 Gift 语言”的双轨分裂。此外，源码省去位宽与私有类型标注后，审核人必须在编辑器内直接看清合成位宽与证明结论。

## 裁决方案
1. **统一单语言 CLI（`FE-06`）**：`giftc check`、`build`、`run`、`fmt`、`lsp`、`test`、`docs-sync` 等全部主命令默认直接使用统一前端（`unified_lexer` $\to$ `unified_cst` $\to$ `unified_direct_lower`）；旧 30 关键字 IR 降格至内部 `--legacy-ir` 兼容标志，彻底消解 `giftc omega` 分裂。
2. **X 光透视型 LSP（`FE-07`）**：`crates/gift-cli/src/lsp/server.rs` 宣告 `"inlayHintProvider": true` 并响应 `"textDocument/inlayHint"`，在编辑器内无侵入投影推断类型、紧窄化位宽区间（如 `: u8 [0..=255]`）与 `✓ Wall2` 验证标记，同时提供悬停反例与一键修复。

## 被否决方案与最小反例
- **否决方案 A（保留 `giftc omega` 平行入口）**：持续迫使用户、示例与文档在两种语法间人工搬运。
- **否决方案 B（强制把 `: u8` 写回源代码）**：摧毁声明零噪音并把位宽调整变成破坏性源码重写。

## 帕累托最优理由与诚实边界
达成单一语言心智模型、源码零样板、IDE 零死角可观测性与原有 `--legacy-ir` 兼容测试全绿的兼得局面。

## 知识图谱关联边（Knowledge Graph Edges）
- `[refines]` $\to$ [SPEC-M5](../../archive/README.md#v01-corpus-disposition)
- `[refines]` $\to$ `crates/gift-cli/src/main.rs`
- `[refines]` $\to$ `crates/gift-cli/src/lsp/server.rs`

> **历史语境说明（`ADR-072` / `ADR-074` 对齐）**：本 ADR 中提及的 `Gift Ω` / `giftc omega` 与旧 30 关键字仅作为废除分裂子品牌时的历史对比语境；现行唯一规范已由 [`ADR-072`](../ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)/[`ADR-074`](../ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 统一收敛为单一 Gift v1.0 表层（`16+4+2=22` 关键词、单一 `{ ... }` 块、`150` 条零冲突 LL(1) 产生式）。
