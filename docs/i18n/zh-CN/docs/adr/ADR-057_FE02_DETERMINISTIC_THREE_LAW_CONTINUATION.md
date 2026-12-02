> **语言**: [English](../../../../adr/ADR-057_FE02_DETERMINISTIC_THREE_LAW_CONTINUATION.md) | **简体中文**

---
id: ADR-057
status: frozen
cell: I1,I4->O1,O4/Safety+Pareto
discipline: PL/Lexing-Parsing
axis: Physical-Determinism
---

# ADR-057：`FE-02` 无分号确定性三定律续行与反混用规则

- **状态**：已接受并锁定
- **细化规范**：[SPEC-M1](../../../../archive/README.md#v01-corpus-disposition) · 机检定理位于 `proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean`

## 背景与核心冲突

无分号语言中的多行表达式通常陷入两个历史陷阱：Go 风格的行尾自动分号插入（会在行首 `|>` 之前静默终止管道），或 Python 风格的反斜杠 `\` 续行（行尾一个不可见空格就会破坏编译）。

## 决策

在词法分析器（`unified_lexer.rs`）中锁定精确的**三条确定性续行定律**：
1. **定界符抑制定律**：`(...)` 与 `[...]` 内部的换行符永不产生语句终止符或缩进事件。
2. **运算符续行定律**：行尾的中缀二元运算符、`|>`, `=>`, `=`, `,` 或下一行行首的 `|>` 自动续接同一逻辑语句。
3. **确定性终止与反混用定律**：其余所有换行符确定性地终止语句。禁止在同一控制头上混用单行 `:` 表达式与缩进多行块（历史上记为 `E-SYN-MIXED-BLOCK-MODE`；在 [`ADR-067`](ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md) 与 [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 锁定 `{ ... }` 为唯一块定界符后统一归入 `E-SYN-BLOCK-BRACE-ONLY`）。显式 `;` 永久禁用。

## 被拒绝的备选方案与最小反例

- **被拒绝方案 A（Go 风格隐式 ASI）**：最小反例 `orders\n  |> filter(_.active)` —— Go 规则会在行尾标识符 `orders` 后插入分号，导致行首 `|>` 触发语法错误。
- **被拒绝方案 B（反斜杠 `\` 续行）**：不可见的行尾空格会破坏编译，违反物理确定性（$I_1$）。

## Pareto 依据与诚实边界

支持整洁的多行 `|>` 管道，实现零分号噪声、零不可见空白陷阱，并具备 Lean 4 词法流无歧义性证明。诚实边界：在圆括号之外，将 `+` 或 `*` 置于新行行首不会自动续行（请将二元算术运算符置于行尾或使用圆括号包裹；管道 `|>` 与规范续行标记集支持行首续行）。

## 知识图谱边

- `[refines]` -> [SPEC-M1](../../../../archive/README.md#v01-corpus-disposition)
- `[proves]` -> `proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean`

## MECE 与规范性交叉引用

- **规范性词法器与 ASI Mealy 机**：[`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../../../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [`spec/machine/grammar_21word.ebnf`](../../../../../spec/machine/grammar_21word.ebnf)
- **MECE 边界宪法**：[`RFC-005` §2.2（ASI 与 Pratt 闭包）](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
