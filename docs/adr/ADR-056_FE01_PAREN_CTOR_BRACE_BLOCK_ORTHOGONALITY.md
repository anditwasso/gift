---
id: ADR-056
status: frozen
cell: I1->O1,O4/Safety+Pareto
discipline: PL/Grammar-CST
axis: Orthogonal-Syntax
---

# ADR-056：`FE-01` 具名实体圆括号构造与 `{ ... }` 代码块正交分离

- **状态**：已裁决锁定（Accepted & Locked）
- **精化规范**：[SPEC-M2](../archive/README.md#v01-corpus-disposition) · 机检定理位于 `Gift14_Complete44LL1Grammar.lean`

## 背景与核心冲突
在 C 家族与 Rust 等语言中，`{ ... }` 同时用于表示代码块和具名结构体字面量（`UpperIdent { field: val }`），导致控制流条件位出现经典 LL(1)/LR 移进-归约冲突（如 `when x { ... }`），被迫强加条件小括号 `if (cond)` 或脆弱的解析回溯启发式。

## 裁决方案
1. **具名实体/记录构造统一使用圆括号**：如 `Vault(buyer: 100, seller: 0)` 与和类型变体构造 `Transfer(amount: 10)`，一律采用 `( ... )`。
2. **`{ ... }` 全语言独占代码块语义**：在 `when`、`else`、`match`、`port`、`bind`、`UpperIdent`、`LowerIdent(...)` 之后出现 `{ ... }` 无条件识别为代码块（表达式位中需改写记录时则用显式 `..base` 前导字面量 `{ ..base, f: v }` 区分）。
3. **直降 CST 废除中间源码拼接**：通过单遍无损 `unified_cst.rs` 与 `unified_direct_lower.rs` 直接构建 `Program` AST，消灭多遍字符串拼接脆弱路径。

## 被否决方案与最小反例
- **否决方案 A（复用 `UpperIdent { ... }` 构造）**：最小反例 `when Flag { buyer: 1 }` —— LL(1) 解析器看到 `UpperIdent` 后跟 `{` 时，无法在 1 个前瞻符下分辨是构造条件值还是进入 `when` 块，除非退化为 LL(k) 或强迫 `when (Flag { buyer: 1 }) { ... }`。
- **否决方案 B（引入 `new Vault(...)` 前缀关键字）**：将全局关键字从 12 膨胀至 13，破坏冻结宪法总账。

## 帕累托最优理由与诚实边界
实现严格 LL(1) 零冲突（`ll1ConflictCount = 0`）、零新增关键字、条件位彻底免除冗余圆括号。诚实代价：从 Rust 花括号构造迁移的源码遵循诊断附带的 `MachineApplicable` 修复提示将 `Vault { ... }` 替换为 `Vault(...)`。

## 知识图谱关联边（Knowledge Graph Edges）
- `[refines]` $\to$ [SPEC-M2](../archive/README.md#v01-corpus-disposition)
- `[proves]` $\to$ `proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean`
