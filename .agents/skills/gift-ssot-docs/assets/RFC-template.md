---
rfc_id: RFC-NNNN
title: "<简明、中性的演进提案标题>"
status: draft
date: YYYY-MM-DD
target_spec: "<目标规范路径，如 docs/spec/M2_SYNTAX_CST_FMT.md>"
affected_layers: ["Layer 0", "Layer 1"]
---

# RFC-NNNN：<提案标题>

> **术语约定**：本文中的「必须（MUST）」「禁止（MUST NOT）」「应当（SHOULD）」按 RFC 2119 解释。

## 1. 动机与第一性原理问题定义

说明现有表层语法、标准库或工具链契约中的具体缺口，并用第一性原理证明该能力无法由现有正交组合低代价表达。

## 2. 提议变更与机读契约差异

- **表层文法与词法影响**：确认是否保持 P-1 22 关键字零重载与闭合 LL(1) 零冲突（若试图新增关键字或禁用记号，默认直接否决）。
- **Layer 0 契约更新清单**：列出需同步修订的 `docs/spec/ref/`（`grammar.ebnf`、`tokens.json`、`stdlib.sig`、`diagnostics.json`、`wire_formats.schema.json`）或 `contracts/` 文件。
- **向后兼容与迁移路径**：说明对既有 `.gift` 源码、`gift.lock` 或线协议的影响及自动迁移方案。

## 3. 四阶段闭环验证计划（与 `CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md` 一致）

1. **Stage 1（意图与约束规则）**：明确新增/修订的 `type`/`unit`/`port`、`always`/`keep`/`never`、`decide("...")` 与 `gift.toml` 资源/SLO 预算，确保 `giftc spec-trace`（`RequirementId -> ConstraintId`）与 `scripts/check_ll1_grammar.py` / `scripts/check_ssot.py` 全量通过。
2. **Stage 2（确定性保证与证据闸门）**：明确静态类型/效应/MVS-2A、Wall 2（`GFC1` + `rust0_ast_verifier`）、SMT 求解器组合、`gift-vm`/DST 与 `proofs/lean4/Gift/`（`0 sorry / 0 custom axiom`）义务，并以四级证据格 `Draft ⊑ Guarded ⊑ Dst ⊑ Proven` 经 `giftc evidence-gate` 裁决（Zone A `Proven` / Zone B `Dst` / Zone C `Guarded`）。
3. **Stage 3（分区实现与人机协同）**：明确三区物理隔离落点（Zone A 零分配 `#![forbid(unsafe_code)]` Rust-0、Zone B 效应编排/持久 CPS、Zone C `HostPortAdapter` 防火墙）、涉及的 crate 与 `decide("...")` 空洞收敛计划。
4. **Stage 4（运行态反馈、回滚与约束回写）**：列出 `GFTREC01` 确定性回放、`compare-repo` 影子差分、正向例证与负向 `tests/ui/fail/`（`//~ ERROR`）回归用例，以及故障经 `giftc feedback-ingest` 生成最小复现、候选约束补丁与 `decide("INCIDENT-...")` 回写 Stage 1 的闭环路径。

## 4. 诚实边界与未解决开放问题

明确列出提案有意不解决的场景、理论不可判定限制以及待评审裁决的开放问题。

## 知识图谱关联边

- `[proposes_update_to]` -> `../spec/00_CONSTITUTION_AND_NUMBERS.md`（落地至 `docs/` 时改为标准 Markdown 链接）
- `[constrained_by]` -> `../spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`
- `[constrained_by]` -> `../spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md`
