> **语言**: [English](../../../../adr/ADR-000_TEMPLATE.md) | **简体中文**

---
id: ADR-NNN
title: "<简洁、中立的架构决策标题>"
status: proposed
date: YYYY-MM-DD
generation: "Gen 7"
spec_domain: "<所属 Clean Spec 或 RFC 领域>"
supersedes: []
superseded_by: []
depends_on: []
---

# ADR-NNN：<决策标题>

## 背景与问题

描述技术背景、需要解决的具体工程或形式化验证问题，以及约束条件。

## 决策

使用 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 规范性关键字（`MUST`、`MUST NOT`、`SHOULD`、`MAY`）清晰无歧义地陈述所采用的设计。

## MECE 边界影响检查表

每项拟议决策在获批前都必须满足双轴 MECE 概念边界宪法（[`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)）：

- [ ] **包含边界（Containing Boundary）**：同级概念保持两两互斥且联合穷尽；不引入双重归属或孤立构造。
- [ ] **内在边界（Intrinsic Boundary）**：内部状态、变体、格元素、状态转移、错误模式与上限均保持全定义且失败关闭（fail-closed）。
- [ ] **关键字预算（`+0`）**：向已冻结的 21 词 LL(1) 表层语法（[`llms-spec.txt`](../../../../../llms-spec.txt)）新增的全局、上下文或仅限循环关键字为零。
- [ ] **Wall 2 TCB 预算（`+0`）**：不新增 Wall 2 crate、不违反 Wall 2 硬安全不变量（`#![no_std]`、`#![forbid(unsafe_code)]`、`0` 内联测试）、且不引入任何外部依赖（[`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md)）。

## 被拒绝的备选方案与反例

记录评审过程中评估并拒绝的备选方案，包括可复现的反例或形式化否定依据。

## 权衡、验证与回滚边界

说明正向收益、结构性成本以及明确的剩余限制。指定正反测试用例、真实验证入口（`just` 门禁、`giftc`、`gift-verifier`）、所需证据层级（`T0`–`T3`）、回滚或替代触发条件，以及受影响消费方与持久化状态的恢复路径。

## 知识图谱边

声明指向相关 ADR、规范性 RFC（`RFC-001`–`RFC-005`）、规范文档、领域蓝图（[`docs/domains/README.md`](../../../../domains/README.md)）与验证资产的有向链接。
