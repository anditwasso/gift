> **语言**: [English](../../../../adr/ADR-058_FE03_LEXICAL_ZERO_SHADOW_ENTITY_LOCALITY.md) | **简体中文**

---
id: ADR-058
status: frozen
cell: I1->O1,O3/Safety
discipline: Compiler/Modularity
axis: Referential-Locality
---

# ADR-058：`FE-03` 词法零字段遮蔽与实体局部可变性

- **状态**：已接受并锁定
- **细化规范**：[SPEC-M3](../../../../archive/README.md#v01-corpus-disposition) · 机检定理位于 `proofs/lean4/Gift/Frontend/Gift50_FrontEndLocalityAndContracts.lean`

## 背景与核心冲突

省略重复的 `self.` 前缀能显著提升如 `always buyer + seller == total` 等高密度不变量的可读性。然而，若实体块内的参数或局部绑定可以遮蔽字段名，或外部函数可以任意修改共享引用，程序便会遭遇静默字段遮蔽与跨函数别名风险。

## 决策

1. **词法零字段遮蔽（`E-SCOPE-FIELD-SHADOW`）**：静态禁止实体块内的参数名与局部绑定与所属实体的任何字段名发生冲突。
2. **仅限实体局部的状态转移**：仅有实体自身拥有的规则可通过 `+=`、`-=` 或赋值修改其字段；外部输入与独立函数保持引用透明的值语义。

## 被拒绝的备选方案与最小反例

- **被拒绝方案 A（处处强制 `self.` 前缀）**：在 `always`/`keep` 领域定律中引入大量语法重复。
- **被拒绝方案 B（允许静默字段遮蔽）**：最小反例 `deposit(buyer: Int) { buyer += 10 }` —— 意图更新 `buyer` 账户字段，却静默修改了局部参数，使账本状态保持未变。

## Pareto 依据与诚实边界

同时实现零 `self.` 噪声、零静默字段遮蔽与零跨函数别名可变性，简洁降级为 MVS-2A 无别名所有权（`Gift03`、`Gift50`）。诚实权衡：实体转移中的参数必须使用不同的名称（例如 `delta`、`recv_buyer`）。

## 知识图谱边

- `[refines]` -> [SPEC-M3](../../../../archive/README.md#v01-corpus-disposition)
- `[proves]` -> `proofs/lean4/Gift/Frontend/Gift50_FrontEndLocalityAndContracts.lean`
- `[refines]` -> `crates/gift-v1-frontend/src/unified_direct_lower.rs`

## MECE 与规范性交叉引用

- **规范性命名空间与内存规则**：[`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../../../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [`spec/03_MEMORY_CONCURRENCY_AND_ABI_MODEL.md`](../../../../../spec/03_MEMORY_CONCURRENCY_AND_ABI_MODEL.md)
- **MECE 边界宪法**：[`RFC-005` §2.1（命名空间不相交性）与 §5（MVS-2a 可变值语义内存模型）](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
