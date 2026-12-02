> **语言**: [English](../../../../adr/ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md) | **简体中文**

---
id: ADR-063
status: frozen
superseded_in_surface_by: ADR-072, ADR-074
cell: I1,I5->O1,O4/Pareto
discipline: PL/Frontend-Paradigm
axis: Paradigm-Closure
---

# ADR-063：4×4 闭环证明总纲、纯值方法 + 唯一 `<-` 跃迁与 `Never` 早退统一

- **状态**：已裁决锁定（Accepted & Locked；表层语法已由 [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)/[`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 进一步演进收口，`superseded_in_surface_by: ADR-072, ADR-074`）
- **精化规范**：[宪法总纲](../archive/README.md#v01-corpus-disposition) · [SPEC-M2](../archive/README.md#v01-corpus-disposition) · [SPEC-M3](../archive/README.md#v01-corpus-disposition) · [SPEC-M4](../archive/README.md#v01-corpus-disposition)

## 背景与核心冲突
自举试写 Wall 2 核验器与 `LeaseManager`/`ImpactGraph` BFS 时，暴露出表层语法“半函数式 + 半命令式”接缝冲突：纯函数内 `for` 循环局部累加器、嵌套早退退出、集合可变方法 `.insert()` 与 `<-` 视觉不一致、以及无 `else` 语句级 `when` 边界不统一。

## 裁决方案（单公理焊死范式接缝）
1. **4 跳 × 4 公理（16 格 / `G-01..G-20`）封闭证明总纲**：从 `意图 -> 源码 -> 语法树 -> 语义核 -> 物理执行` 4 次不可约相变 × `{唯一性, 保真性, 完备性, 最优性}` 唯一导出全部 20 项证明目标。
2. **纯值方法 + 唯一 `<-` 跃迁 + Perceus 原地复用**：全语言彻底取消可变方法（一切 `a.f(b)` 100% 纯值无副作用），状态变更（含实体字段与纯函数内有界 `for` 局部槽位）唯一使用 `<-`/`+=`/`-=`（如 `visited <- visited.with(next)`），由 MVS-2A + Perceus 在引用计数为 1 时零拷贝原地更新。
3. **`Never`($\bot$) 与 `()`($\top$) 统一控制流**：`check cond else { e }` 强制 $e : \text{Never}$（含 `Err(...)?` 与有界 `for` 内 `break`）；语句级省略 `else` 的 `when cond { ... }` 当且仅当分支类型为 `()` 或 `Never`。
4. **单风格唯一 `{ ... }` 块与方括号映射 `[:]`**：砍掉双模式 `:` 缩进块，与圆括号具名构造 `Vault(k: v)` 严格 LL(1) 正交。

## 知识图谱关联边（Knowledge Graph Edges）
- `[refines]` $\to$ [SPEC-M2 句法与 CST 层](../archive/README.md#v01-corpus-disposition)
- `[proves]` $\to$ `proofs/lean4/Gift/Frontend/Gift51_FinalFrontendSyntaxProof.lean`

## MECE & Normative Cross-References

- **Current Frozen 21-Word Surface & Grammar**: [`../../llms-spec.txt`](../../../../../llms-spec.txt) · [`../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md)
- **Unified Proof Tiers (`T0`–`T3`) & 16-Cell Closure**: [`../concepts/VERIFICATION_AND_PROOF_MATRIX.md`](../concepts/VERIFICATION_AND_PROOF_MATRIX.md) · [`../../spec/06_VERIFICATION_AND_WALL2_TCB.md`](../../spec/06_VERIFICATION_AND_WALL2_TCB.md)
- **MECE Concept Boundary Constitution**: [`../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
