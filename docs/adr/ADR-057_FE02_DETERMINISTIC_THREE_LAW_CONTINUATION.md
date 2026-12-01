---
id: ADR-057
status: frozen
cell: I1,I4->O1,O4/Safety+Pareto
discipline: PL/Lexing-Parsing
axis: Physical-Determinism
---

# ADR-057：`FE-02` 无分号三条确定性续行律与禁混写律

- **状态**：已裁决锁定（Accepted & Locked）
- **精化规范**：[SPEC-M1](../archive/README.md#v01-corpus-disposition) · 机检定理位于 `Gift14_Complete44LL1Grammar.lean`

## 背景与核心冲突
无分号语言的多行表达式切片极易陷入两种历史缺陷：Go 风格基于行尾有限词元的隐式分号插入（导致行首 `|>` 或跨行管线静默截断），或 Python 反斜杠 `\` 续行（行尾一旦多出隐藏空格即编译失败）。

## 裁决方案
在 `unified_lexer.rs` 中固化恰好 **3 条确定性续行律**：
1. **括号抑换行律**：`(...)` 与 `[...]` 内的所有换行符不产生语句终结或缩进事件。
2. **算符自动续行律**：行尾出现中缀二元运算符、`|>`、`=>`、`=`、`,`，或下一行首个非空白词元以 `|>` 开头时，自动续接为同一逻辑语句。
3. **确定性终结与禁混写律**：其余换行一律确定性终结语句；严禁在同一控制头部混用单行 `:` 表达式与多行缩进块（如 `when a: x` 后紧接缩进兄弟行，历史诊断码为 `E-SYN-MIXED-BLOCK-MODE`；经 [`ADR-067`](ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md)/[`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 锁定唯一 `{ ... }` 块定界后，统一由 `E-SYN-BLOCK-BRACE-ONLY` 替代）。永久禁用多行 `;`。

## 被否决方案与最小反例
- **否决方案 A（Go 式隐式 ASI）**：最小反例 `orders\n  |> filter(_.active)` —— Go 规则因第一行末是标识符而提前插入分号，导致第二行 `|>` 报孤立算符语法错误。
- **否决方案 B（`\` 反斜杠续行）**：物理不可见尾随空格即可破坏编译，违背物理确定性（$I_1$）。

## 帕累托最优理由与诚实边界
天然支撑干净的多行 `|>` 管道流、零分号视觉噪音、无空白隐形陷阱且在 Lean 4 中证明词流无歧义。边界约束：独立括号之外若把 `+`/`*` 写在下一行行首，不会自动续行（须置于上一行尾或用括号包裹；唯管道符 `|>` 允许行首续接）。

## 知识图谱关联边（Knowledge Graph Edges）
- `[refines]` $\to$ [SPEC-M1](../archive/README.md#v01-corpus-disposition)
- `[proves]` $\to$ `proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean`
