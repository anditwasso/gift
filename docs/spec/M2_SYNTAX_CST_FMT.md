---
id: SPEC-M2
status: frozen
cell: I1,I5->O1,O4/Safety+Pareto
discipline: PL/Grammar-CST
axis: Orthogonal-Syntax
---

# M2 · 句法结构、无损 CST 与幂等格式化规约（$\text{Tok}^* \to \text{CST/AST}$）

> 隶属 [总纲](./00_CONSTITUTION_AND_NUMBERS.md)，完整机器可读文法见 [grammar_44.ebnf](./ref/grammar_44.ebnf)，覆盖 `G-02`–`G-04` 与 `G-07`。

## 1. 3 不可约原语在 $\le 44$ 条单风格 LL(1) 产生式内严格闭合
全语言顶层声明仅由 `Entity+Law`、`Causal Rule`、`World Boundary`（`port`/`bind`）及 `unit` 构成；彻底取消双模式 `:` 缩进块，唯一使用 `{ ... }` 代码块定界，全局 LL(1) 预测集两两不相交。

## 2. 正交构造、映射、纯值方法与唯一 `<-` 状态跃迁
1. **`FE-01` 构造 vs 代码块 vs 映射三方正交**：
   - 具名实体构造独占圆括号 `Vault(owner: a, buyer: 100)`（$\ge 2$ 字段强制具名，支持同名简写 `Vault(buyer, seller: 0)`；单字段变体允许位置构造 `Some(42)`）；
   - 代码块独占花括号 `{ ... }`（记录更新 `{ ..base, f: v }` 以首词元 `..` 与语句 1-lookahead 区分）；
   - 集合独占方括号：List `[a, b]` / `[]`，Map `[k: v]` / `[:]`，Set 统一走构造器 `Set([a, b])`。
2. **纯值方法 + 唯一 `<-` 跃迁（Perceus 原地复用）**：
   - 全语言**取消一切可变方法**，所有 `a.f(b)` 100% 纯值无副作用；
   - 状态变更（实体字段与纯函数内有界 `for` 局部槽位）唯一使用 `<-` / `+=` / `-=`（如 `visited <- visited.with(next)`），由 MVS-2A + Perceus 在唯一拥有时零拷贝降级为原地修改。
3. **实体字段统一产生式**：`LowerIdent [':' Type] ['=' Expr]`（`:` 与 `=` 至少出现其一），覆盖必填字段、推导默认值与显式类型空集合默认值 `leases: Map<Text, WriteLease> = [:]`。

## 3. 统一控制流（`Never` $\bot$ 与 `()` $\top$）、14 级 Pratt 与单 `_` 铁律
- **扁平早退守卫**：`check cond else { e }` 强制 $e : \text{Never}$（如 `Err("...")?` 或 `for` 内 `break`），未发散报 `E-TYP-GUARD-MUST-BE-NEVER`。
- **语句级 `when`**：省略 `else` 的 `when cond { ... }` 合法当且仅当体类型为 `()` 或 `Never`（否则报 `E-TYP-WHEN-MISSING-ELSE`）。
- **有界 `for`**：仅允许有界序列/区间 `for x in xs { ... }` / `for (i, x) in xs.indexed() { ... }`，永久禁止无界 `while`/`loop`。
- **14 级 Pratt + 线性 `<T>` + 链式 ANF + 单 `_` 铁律**：单调用实参内独立 `_` 至多 1 个（多 `_` 报 `E-SYN-MULTI-PLACEHOLDER`）；永久封禁尾随闭包与 `?.`。

## 4. `rowan` 0-Panic 无损 CST 与亚历山大尺度分层格式化
- `unified_cst.rs` 基于 `rowan` 实现任意畸形输入 0-panic 字节无损往返；`pretty::RcDoc` 输出唯一 `{ ... }` 规范风格，实体内按**字段 → 律法 → `_私有规则` → 公开变迁**规范分层，严格幂等且零列对齐（$O(1)$ Git Diff）。

## 知识图谱关联边
- `[depends_on]` $\to$ [SPEC-M1 词法物理层](./M1_LEXER_PHYSICAL.md)
- `[refines]` $\to$ [ADR-063 16格与纯值唯一跃迁](../adr/ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md)
- `[proves]` $\to$ `proofs/lean4/Gift51_FinalFrontendSyntaxProof.lean`
- `[refines]` $\to$ `crates/gift-v1-frontend/src/unified_cst.rs`
- `[refines]` $\to$ `crates/gift-v1-frontend/src/final_paradigm_checker.rs`
