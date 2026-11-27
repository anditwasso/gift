---
id: ADR-NNN
title: "<简明、中性的中文裁决标题>"
status: proposed
date: YYYY-MM-DD
generation: "Gen 6"
spec_domain: "<所属规范域，如 SPEC-M2 / SPEC-WALL2 / SPEC-LIFT-01>"
supersedes: []
superseded_by: []
depends_on: []
---

# ADR-NNN：<裁决标题>

> **术语约定**：本文中的「必须（MUST）」「禁止（MUST NOT）」「应当（SHOULD）」按 RFC 2119 解释。

## 1. 背景与问题

说明本项裁决所处的技术上下文、需要解决的具体工程或形式化问题，以及不可逾越的物理与数学约束条件。

## 2. 裁决方案

清晰、无歧义地陈述最终采纳的设计方案、涉及的 Layer 0 机读契约变更以及对应的机械强控落点（精确到 crate、验证器或静态门禁脚本）。

## 3. 核心意图硬约束与帕累托边界权衡

- **第一优先级（Core Human Intent 硬底线）**：验证本方案严格满足选择性控制、零非必要控制税、可判定核心与最小 Wall 2 TCB 约束。
- **第二优先级（摊销 KL 税 vs 永久结构税）**：若涉及边缘边界权衡，量化说明为何拒绝引入永久结构税。

## 4. 被否决方案与可复现反例

| 备选方案 | 否决维度（`O1`–`O8` / 规则编号） | 可复现反例或结构性代价 |
| :--- | :--- | :--- |
| 备选方案 A | `<受影响维度>` | `<具体反例或复杂度退化>` |

## 5. 诚实边界与回滚影响

说明本裁决明确不覆盖的范围、受影响的现有规范/ADR（如取代旧 ADR 须同步迁入 `docs/adr/superseded/`）以及验证闭环命令。

## 知识图谱关联边

- `[refines]` -> `../spec/00_CONSTITUTION_AND_NUMBERS.md`（落地至 `docs/adr/` 时改为标准 Markdown 链接）
- `[depends_on]` -> `<关联 ADR 或规范相对路径>`
- `[enforced_by]` -> `<对应门禁脚本或 crate 路径>`
