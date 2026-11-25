---
id: SPEC-M2
status: frozen
cell: I1,I5->O1,O4/Safety+Pareto
discipline: PL/Grammar-CST
axis: Orthogonal-Syntax
---

# M2 · 句法结构、无损 CST 与幂等格式化规约（$\text{Tok}^* \to \text{CST/AST}$）

> **覆盖单元**：完整前端设计第 5–8 单元（隶属 [总纲](./00_CONSTITUTION_AND_NUMBERS.md)），定型 3 不可约原语、48 条 LL(1) 产生式、`FE-01` 构造与代码块正交分离、14 级 Pratt、链式不等式单次求值及单遍无损 CST。

---

## 单元 5 · 3 不可约顶层原语在 48 条 LL(1) 产生式内严格闭合

全语言所有合法顶层声明仅由以下 3 个 Felleisen 不可约原语（外加 `unit` 量纲定义与实体内变体 `|`）构成：
1. **实体与律法（`Entity+Law`：`UpperIdent { ... }` / `UpperIdent:` / `UpperIdent = ...`）**：统一数据记录、和类型变体（`| Variant(...)`）、不变式（`always`/`keep`/`never`）及实体内部因果变迁。
2. **因果规则（`Causal Rule`：`LowerIdent [TypeParams](Params) [-> Type] { ... }` / `= Expr` / `: Block`）**：无副作用或受类型保护的确定性纯值转换。
3. **外部世界边界（`World Boundary`：`port UpperIdent { ... }` / `bind UpperIdent { ... }`）**：独占宿主效应、时钟、账本与 FFI 适配边界。

全部外层产生式严格收敛于 **48 条双模式 LL(1) 产生式**（`Gift14_Omega48_LL1MachineCheck.lean` 实证 `ll1ConflictCount = 0`，且 `FIRST({) ∩ FIRST(:) = ∅`）。

---

## 单元 6 · `FE-01` 构造与代码块正交分离、14 级 Pratt 与零 Turbofish

1. **`FE-01` 圆括号具名构造 vs `{ ... }` 独占代码块**：
   - 具名实体与记录构造**统一采用圆括号**：`Vault(buyer: 100, seller: 0)`、`Transfer(amount: 10)`。
   - 花括号 `{ ... }` 全语言**独占表示代码块**（仅当表达式位首项明确出现 `..base` 记录更新语法 `{ ..base, f: v }` 或纯键值对映射上下文时与之区分）。
   - **彻底消除 LL(1) 碰撞**：`when cond { ... }` 头部中绝不会发生“条件 `cond` 末尾与结构体字面量 `{ ... }` 抢占前瞻符”的 C/Rust 经典冲突，彻底废除条件位强制括号 `if (cond)`。
2. **14 级 Pratt 算符优先级**：
   按绑定力从低到高严格分层：`(1) =>` $\to$ `(2) ||` $\to$ `(3) &&` $\to$ `(4) == !=` $\to$ `(5) < <= > >=` $\to$ `(6) |>` $\to$ `(7) ??` $\to$ `(8) .. ..=` $\to$ `(9) + -` $\to$ `(10) * / %` $\to$ `(11) 前缀 ! -` $\to$ `(12) ^` $\to$ `(13) 后缀 . () []` $\to$ `(14) 原子初等式`。
3. **链式不等式 ANF 单次求值降级**：
   Level 5 链式比较 `0 < f(x) <= limit` 在降级阶段绑定新鲜 SSA 临时变量（`t0 = 0; t1 = f(x); when t0 < t1 { ... } else false`），确保中间操作数 `f(x)` 严格至多求值一次并按左到右短路。
4. **零 Turbofish `<T>` 消歧**：
   结合前驱词元与局部前瞻判别 `TYPE_OPEN`，使 `parse<Int>(raw)` 无需丑陋的 `::<T>` 即可与 `a < b` 在 Pratt 层彻底正交。

---

## 单元 7 · 控制流、模式匹配、管道、`1` 级 `_` 占位与集合字面量

- **`when`/`else` 表达式**：全分支均产出值，废除 `return` 与悬挂 `else` 歧义。
- **`match` 模式匹配**：支持变体解构、或模式 `A | B`、`when` 守卫、字面量/区间与 `_` 通配。
- **`|>` 管道与严格 1 级 `_` 占位闭包**：在调用实参或 `|>` 右侧出现的独立 `_` 仅提升为紧邻外层的 1 级匿名函数（`items |> map(_ * 2)` $\equiv$ `items |> map(__p0 => __p0 * 2)`），严禁跨内嵌调用捕获（`f(g(_ + 1))` 内 `_` 仅绑定于 `g`）。
- **集合与元组**：`[a, b]` 有序序列、`(a, b)` 固定元组；统一采用确定性 `BTree` 映射/集合语义，严禁非确定性 `HashMap`/`HashSet`（`E-COL-NONDETERMINISTIC`）。

---

## 单元 8 · 单遍无损 CST、`SyncSet` 0-Panic 恢复与 Wadler-Lindig 幂等格式化

1. **单遍无损绿/红 CST（`unified_cst.rs`，基于 `rowan` 引擎）**：保留精确 UTF-8 字节区间及全部空白、`//`、`///` Trivia；任意 CST 叶子拼接恒等于输入原字节流。
2. **`SyncSet` 0-Panic 恐慌恢复**：遇语法残缺时在同步点集 `SyncSet = { RBrace '}', Newline, Dedent, port, bind, unit, always, keep, never, Eof }` 上回收错误节点 `ErrorNode` 并继续恢复后续结构解析，保证畸形源码下 **0-panic**。
3. **直降 Core AST（`unified_direct_lower.rs`）**：直接由 `rowan` CST 一次构造内存中的 `Program` AST，**彻底消灭分裂的旧解析器与中间字符串拼接降级（零 `canonical_core_source`）**。
4. **Wadler-Lindig 规范幂等格式化（基于 `pretty::RcDoc`）**：规范输出 `{ ... }` 主风格（支持 `--indent` 输出兼容缩进风格），保留全部注释且严格满足幂等定理 `fmt(fmt(x)) == fmt(x)`。

---

## 知识图谱关联边（Knowledge Graph Edges）
- `[depends_on]` $\to$ [SPEC-M1 词法物理层](./M1_LEXER_PHYSICAL.md)
- `[refines]` $\to$ [ADR-056 FE-01 括号构造与代码块正交](../adr/ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md)
- `[proves]` $\to$ `proofs/lean4/Gift14_Omega48_LL1MachineCheck.lean` (`@spec(SPEC-M2)`)
- `[proves]` $\to$ `proofs/lean4/Gift50_FrontEndLocalityAndContracts.lean` (`@spec(SPEC-M2)`)
- `[refines]` $\to$ `crates/gift-v1-frontend/src/unified_cst.rs` (`@spec(SPEC-M2)`)
- `[refines]` $\to$ `crates/gift-v1-frontend/src/unified_direct_lower.rs` (`@spec(SPEC-M2)`)
