---
id: SPEC-M2
status: frozen
cell: I1,I5->O1,O4/Safety+Pareto
discipline: PL/Grammar-CST
axis: Orthogonal-Syntax
owns_goals: [G-01, G-02, G-03, G-04]
covers_goals: [G-01, G-02, G-03, G-04, G-20]
---

# M2 · 句法结构、无损 CST 与幂等格式化规约（$\text{Tok}^* \to \text{CST/AST}$）

> 隶属 [总纲](./00_CONSTITUTION_AND_NUMBERS.md)，完整机器可读文法见 [grammar_44.ebnf](./ref/grammar_44.ebnf)。主责第 1 跳 $I \to S$ 全四公理 `G-01`–`G-04`，协覆盖 `G-20`（42 条产生式，预算 ≤ 44 的源码压缩侧）。标的唯一归属契约见 [`SPEC-M8` §2.1](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)。

## 1. 3 不可约原语在 $\le 44$ 条单风格 LL(1) 产生式内严格闭合
全语言顶层声明仅由五类构成：`unit`（记录）、`port`（Zone C 边界）、`decide`（函数）、不变式（`always`/`keep`/`never`）与顶层 `bind`；彻底取消双模式 `:` 缩进块，唯一使用 `{ ... }` 代码块定界，全局 LL(1) 预测集两两不相交。

> **实现文法的确切边界（v2.4 final）**：CST 实测 **42** 条产生式（预算 ≤ 44），与 [grammar_44.ebnf](./ref/grammar_44.ebnf) 逐条对应。
> 上一版本文曾列出 `Entity` 声明、和类型变体（`| Variant`）、可选类型（`T?`）与或模式（`Pattern | Pattern`），
> 但四者在实现中都不存在（词法器直接拒绝裸 `|` 与 `?`）。这些条目已从文法与本段删除；
> Lean 侧定理名 `Gift14_Complete44LL1Grammar` 断言的是**预算 ≤ 44**，不是"恰为 44"。

## 2. 正交构造、映射、纯值方法与唯一 `<-` 状态跃迁
1. **`FE-01` 构造 vs 代码块 vs 映射三方正交**：
   - 具名实体构造独占圆括号 `Vault(owner: a, buyer: 100)`（$\ge 2$ 字段强制具名，支持同名简写 `Vault(buyer, seller: 0)`；单字段变体允许位置构造 `Some(42)`）；
   - 代码块独占花括号 `{ ... }`（记录更新 `{ ..base, f: v }` 以首词元 `..` 与语句 1-lookahead 区分）；
   - 集合独占方括号：List `[a, b]` / `[]`，Map `[k: v]` / `[:]`，Set 统一走构造器 `Set([a, b])`。
2. **纯值方法 + 唯一 `<-` 跃迁（Perceus 原地复用）**：
   - 全语言**取消一切可变方法**，所有 `a.f(b)` 100% 纯值无副作用；
   - 状态变更（实体字段与纯函数内有界 `for` 局部槽位）唯一使用 `<-` / `+=` / `-=`（如 `visited <- visited.with(next)`），由 MVS-2A + Perceus 在唯一拥有时零拷贝降级为原地修改。
3. **实体字段统一产生式**：`LowerIdent [':' Type] ['=' Expr]`（`:` 与 `=` 至少出现其一），覆盖必填字段、推导默认值与显式类型空集合默认值 `leases: Map<Text, WriteLease> = [:]`。

## 3. 统一控制流（`Never` $\bot$ 与 `()` $\top$）、14 级 Pratt 与单 `_` 强制不变量
- **扁平早退守卫**：`check cond else { e }` 强制 $e : \text{Never}$（如 `Err("...")?` 或 `for` 内 `break`），未发散报 `E-TYP-GUARD-MUST-BE-NEVER`。
- **语句级 `when`**：省略 `else` 的 `when cond { ... }` 合法当且仅当体类型为 `()` 或 `Never`（否则报 `E-TYP-WHEN-MISSING-ELSE`）。
- **有界 `for`**：仅允许有界序列/区间 `for x in xs { ... }` / `for (i, x) in xs.indexed() { ... }`，永久禁止无界 `while`/`loop`。
- **14 级 Pratt + 线性 `<T>` + 链式 ANF + 单 `_` 强制不变量**：单调用实参内独立 `_` 至多 1 个（多 `_` 报 `E-SYN-MULTI-PLACEHOLDER`）；永久封禁尾随闭包与 `?.`。

## 4. `rowan` 0-Panic 无损 CST 与亚历山大尺度分层格式化
- `unified_cst.rs` 基于 `rowan` 实现任意畸形输入 0-panic 字节无损往返；`pretty::RcDoc` 输出唯一 `{ ... }` 规范风格，实体内按**字段 → 律法 → `_私有规则` → 公开变迁**规范分层，严格幂等且零列对齐（$O(1)$ Git Diff）。

## 5. 自举验证套件修正集（`SH-1`–`SH-20`）：两轮真实自举证伪的全部裁决

本节是**唯一登记簿**。`SH-*` 不是新语法，而是"用 Gift 写自己的 Wall 2 内核与工作区治理引擎时"被真实代码撞出的 20 处语法/语义死角及其最终根修裁决（`TR-20` 不动点验真的产出）。任何新增表层构造必须先证明它不违反本表已冻结的裁决。

| 编号 | 实战撞车（触发场景） | 冻结裁决 | 机制 / 失败码 | 归属与状态 |
| :---: | :--- | :--- | :--- | :--- |
| **`SH-1`** | 纯函数内 `for step in dag.steps { verified += 1 }` 与"实体外禁 `<-`/`+=`/`-=`"直接冲突，`for` 变成残废 | 允许纯规则内部对**局部声明槽位**执行 `<-`/`+=`/`-=`（前提：不逃逸、不改入参、不触外部状态），局部纯度定理保证外部引用透明 | 修改入参报 `E-MUT-EXTERNAL-PARAM-FORBIDDEN` | `SPEC-M3` §1 · 已冻结 |
| **`SH-2`** | `for` + `match` 嵌套中需立即以错误退出，但 `return` 已被砍掉，单写 `Err(...)` 只是分支值 | 用已有后缀 `?`：`Err("...")?` 的类型为 `Never`（$\bot$），立即以 `Err` 退出外层 `Result` 函数；`match` 分支与 `check ... else` 内均适用 | 零新增关键字；`?` 语义见 `SH-8` | `SPEC-M2` §3 · 已冻结 |
| **`SH-3`** | Zone A 禁递归 ADT，故必须用 `List<T>` + `Int` 索引；`terms[idx]` 若返回 `Option` 则 `?` 噪音满屏，若 panic 则违背零崩溃强制不变量 | **依赖区间索引擦除**：上游经 `check 0 <= lhs < terms.len() else { ... }` 或 `always` 证明区间后，允许零拆包零开销索引 `terms[lhs]`，Phase 2 证明通过即擦除边界检查 | 未证明即静态拒绝 `E-VER-INDEX-UNPROVED` | `SPEC-M4` §1 · 已实现（`final_paradigm_checker.rs`） |
| **`SH-4`** | `check cond else { ... }` 的 `else` 分支究竟应具有什么类型，是否需要特例控制流补丁 | `else` 分支强制类型 `Never`（$\bot$），由逻辑爆炸原理自动保证早退，**禁止**特例硬编码 | 报 `E-TYP-GUARD-MUST-BE-NEVER` | `SPEC-M2` §3 · 已冻结（实现侧命名待收口） |
| **`SH-5`** | 核验 `step.id == index` 需同时拿到下标与元素；遍历 Map 需确定性序 | 序列经 `.indexed()` 返回 `(Int, T)` 并支持解构 `for (i, step) in dag.steps.indexed()`；`Map` 遍历由类型系统保证底层恒为 `BTreeMap` 字典序 | 消灭遍历非确定性 | `SPEC-M2` §3 · 已冻结 |
| **`SH-6`** | 从 `Bytes` 解析 `GFC1 v2` 魔数与变长步长，但禁裸指针算术 | 用实体自身写带不变式游标 `ByteCursor { buf: Bytes; pos = 0; always 0 <= pos <= buf.len() }`，配合经 `SH-3` 区间证明的 `buf.slice(pos, pos + n)` | 100% 零拷贝、零 `unsafe` 解码 | `tests/conformance/crucible/` · 仅示例 |
| **`SH-7`** | `verify_gfc1(dag: GfcProofDag)` 传入 64 KiB 证明 DAG，表层无 `&`，是否发生深拷贝 | MVS-2A 默认对**一切只读入参**按不可变借用降级到 Rust-0；仅在真实消费转移时 move | 零拷贝、零 `&`、零 `'a` 噪音 | `SPEC-M7` · 已冻结 |
| **`SH-8`** | `_check_acyclic` 返回 `Result<(), CycleErr>` 而外层返回 `Result<Int, VerifyErr>`，无 `impl From` 体系时 `?` 如何通过 | 当且仅当目标错误类型中存在**唯一一个单载荷变体**承载源错误时，`?` 自动完成唯一变体提升；0 个或 $\ge 2$ 个匹配变体则静态要求显式 `match` | 零隐式歧义、零 `From` 样板 | `SPEC-M4` §1 · 已冻结 |
| **`SH-9`** | `Ok(())` 的双括号是否应被语法糖消除 | 保留标准 `()` 与 `Ok(())`，**不引入** `void` 或隐式 `Ok` 魔法 | 守住弗雷格组合性与零特例底线（`TR-05`） | `SPEC-M2` §3 · 已冻结 |
| **`SH-10`** | 经 `SH-1`–`SH-9` 回写后的 Wall 2 内核是否真的零痛点 | 34 行真代码零新增关键字解决局部累加器、嵌套早退、依赖区间零越界索引、唯一变体上抬四大死角 | 端到端可编译样例 | `tests/conformance/crucible/wall2_gfc1_verifier.gift` · 仅示例 |
| **`SH-11`** | `<-` 原先只定义顶层裸字段；写 `LeaseManager` 需往 `Map` 插键值与改嵌套字段 | **精确 `LValue` 文法**：`LValue ::= LowerIdent ('.' LowerIdent | '[' Expr ']')*`；顶层键写入 `leases[id] <- lease` 为总成功 Upsert（Zone A 定界容器须先证 `len() < cap`）；嵌套路径写 `leases[id].state <- ...` 必须先证键存在，确保 0 panic | 未证键存在即静态拒绝 | 本版新增 · 未实现 |
| **`SH-12`** | `for` 内 `when existing.state == .Active { check ... }` 不需要 `else`，死守必写 `else` 会逼出 `else { () }` 噪音 | 允许省略 `else`，**当且仅当**分支体类型为 `()` 或 `Never`；分支产出非 `()` 却省略则静态硬报 | 报 `E-TYP-WHEN-MISSING-ELSE` | `SPEC-M2` §3 · 已冻结（实现侧命名待收口） |
| **`SH-13`** | `leases = [:]` 无法从空 Map 推导键值类型，必须同时给类型与默认值 | 实体字段统一产生式 `LowerIdent [':' Type] ['=' Expr]`（`:` 与 `=` 至少出现其一），严格 LL(1)，覆盖必填 / 推导默认 / 显式类型默认三形态 | 单一产生式，零二义 | `SPEC-M2` §2 · 已冻结 |
| **`SH-14`** | 全局不变式"任意两活跃租约路径集互不相交"是否需要新增 `forall`/`exists` 关键字 | **零新词**：复用有限集合组合子 `.all(...)` / `.any(...)` 写入 `always`，可直接降级为 Wall 2 有界量词 | 零新增关键字 | 本版新增 · 部分实现（组合子语义未在 `stdlib_30.sig` 冻结） |
| **`SH-15`** | 禁 `while`/`loop` 后，图 BFS 队列遍历无写法（不能边 `for` 边入队） | **有界步进 + `break : Never`**：`for _ in 0..max_steps { check !queue.is_empty() else { break } ... }`；`break`/`continue` 仅限 `for` 体内，类型为 `Never`，与 `check ... else` 零缝隙融合 | 循环外使用报 `E-SYN-LOOP-CTRL-OUTSIDE-LOOP` | `SPEC-M8` §一 · 已实现（`v27_unified_cst.rs`） |
| **`SH-16`** | 外部直接构造 `WriteLease(..., token: 0)` 是否会绕过 `always token >= 1` | **构造即正确原子门禁**：任何带 `always` 的构造点，编译器静态检查入参是否满足不变式；能静态成立则零开销通过，否则强制前置 `check` 或返回 `Result<Entity, InvariantErr>`，绝不允许构造非法半成品 | 违反报 `E-CONSTRUCT-INVARIANT` | 本版新增 · 未实现 |
| **`SH-17`** | `keep next_token >= old(next_token)` 是否在运行期深拷贝整个大表 | 按 `old(...)` 的**自由变量足迹**精准快照：此例仅保存 1 个 8 字节标量，验证通过后在 Release 彻底擦除 | 0 字节运行期拷贝 | `SPEC-M4` §2 · 已实现（`old(` 见于 13 个源文件） |
| **`SH-18`** | `within 3s { Net.send(req) }` 的超时/断连如何进入类型而不丢失 | `within d { ... }` 的静态结果类型是**恢复格具体化** `Outcome4<T, E>`：`Ok ⊑ DomainErr ⊑ Retryable ⊑ FatalUnknown`；超时落 `Retryable`、协议错落 `DomainErr`、断连未知态落 `FatalUnknown` 且**静态禁止自动重试或静默回滚** | 调用方必须处理或用 `?` 传播 | `SPEC-M4` §2 · 已冻结（仓内存在两份 `Outcome4` 定义，待合并） |
| **`SH-19`** | `{}` 已被代码块独占，`Set` 字面量还剩什么定界符 | `[]` 独占 `List`、`[:]` 独占 `Map`、`{}` 独占代码块；`Set` 统一走构造器 `Set([a, b])` / `Set([])` | 零新定界符、零 LL(1) 冲突 | `SPEC-M2` §2 · 已冻结 |
| **`SH-20`** | 两轮炼钢后完整 `LeaseManager` + `ImpactGraph` BFS 是否真的写得出来 | 38 行实测：`acquire` 用 `for` + `when` 无 `else` + `SH-11` 复合路径写 + `SH-16` 构造点门禁；`commit` 用三次 `check ... else { Err(...)? }` 前置证明后 `leases[id].state <- ...` | 端到端可编译样例 | `tests/conformance/crucible/workspace_governance.gift` · 仅示例 |

**收紧说明**：`SH-11`、`SH-16` 是本版**新增**的冻结裁决（此前只存在于设计讨论，未进入任何规范）；`SH-14` 的组合子语义尚未在 `stdlib_30.sig` 冻结；`SH-6`/`SH-10`/`SH-20` 目前仅有样例、无门禁断言。这三类状态均按实情标注，不得据本表声称已实现。

## 知识图谱关联边
- `[depends_on]` $\to$ [SPEC-M1 词法物理层](./M1_LEXER_PHYSICAL.md)
- `[refines]` $\to$ [ADR-063 16格与纯值唯一跃迁](../adr/ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md)
- `[proves]` $\to$ `proofs/lean4/Gift/Frontend/Gift51_FinalFrontendSyntaxProof.lean`
- `[refines]` $\to$ `crates/gift-v1-frontend/src/unified_cst.rs`
- `[refines]` $\to$ `crates/gift-v1-frontend/src/final_paradigm_checker.rs`
