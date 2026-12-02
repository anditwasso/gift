> **语言**: [English](../../../../adr/ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md) | **简体中文**

---
id: ADR-056
status: frozen
cell: I1->O1,O4/Safety+Pareto
discipline: PL/Grammar-CST
axis: Orthogonal-Syntax
---

# ADR-056：`FE-01` 圆括号实体构造与 `{ ... }` 代码块正交性

- **状态**：已接受并锁定
- **细化规范**：[SPEC-M2](../../../../archive/README.md#v01-corpus-disposition) · 机检定理位于 `proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean`

## 背景与核心冲突

在 C 家族语言与 Rust 中，`{ ... }` 同时被重载用于代码块与具名结构体字面量（`UpperIdent { field: val }`），这会在控制流条件（如 `when x { ... }`）中引发经典的 LL(1)/LR 移进-归约冲突。为此，这些语言不得不强制要求条件表达式外加圆括号（`if (cond)`）或依赖脆弱的解析器回溯启发式规则。

## 决策

1. **圆括号具名实体 / 记录构造**：具名实体/记录构造（例如 `Vault(buyer: 100, seller: 0)`）与和类型变体构造（`Transfer(amount: 10)`）统一使用 `( ... )`。
2. **独占 `{ ... }` 代码块语义**：紧跟在 `when`、`else`、`match`、`port`、`bind`、`UpperIdent` 或 `LowerIdent(...)` 之后的 `{ ... }` 无条件解析为代码块（表达式位置中的记录更新使用显式 `..base` 前置语法 `{ ..base, f: v }`）。
3. **CST 到 AST 直接降级**：以单遍无损 CST 降级（`unified_cst.rs` 与 `unified_direct_lower.rs`）取代多遍字符串拼接，直接降级至 `Program` AST。

## 被拒绝的备选方案与最小反例

- **被拒绝方案 A（沿用 `UpperIdent { ... }` 构造）**：最小反例为 `when Flag { buyer: 1 }` —— 仅具备 `k = 1` 前瞻的 LL(1) 解析器看到 `UpperIdent` 后紧跟 `{` 时，无法区分这是被构造的条件值还是 `when` 主体，除非退化为 LL(k) 或强制写成 `when (Flag { buyer: 1 }) { ... }`。
- **被拒绝方案 B（引入 `new Vault(...)` 前缀关键字）**：在未解决底层语法正交性的情况下扩大了已冻结的全局关键字预算。

## Pareto 依据与诚实边界

实现严格零冲突的 LL(1) 解析（`ll1ConflictCount = 0`）、零新增关键字与无括号控制流条件。诚实权衡：从 Rust 花括号字面量语法迁移的代码需依据 `MachineApplicable` 诊断将 `Vault { ... }` 改写为 `Vault(...)`（或在适用时采用 Clean Spec v1.0 的 `ExprNoStruct` 规则）。

## 知识图谱边

- `[refines]` -> [SPEC-M2](../../../../archive/README.md#v01-corpus-disposition)
- `[proves]` -> `proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean`

## MECE 与规范性交叉引用

- **规范性语法与解析器**：[`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../../../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [`spec/machine/grammar_21word.ebnf`](../../../../../spec/machine/grammar_21word.ebnf)
- **MECE 边界宪法**：[`RFC-005` §2（表层语法、21 词关键字划分与命名空间不相交性）](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
