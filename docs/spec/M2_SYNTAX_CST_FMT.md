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

> 隶属 [总纲](./00_CONSTITUTION_AND_NUMBERS.md)，与 `ADR-071` 统一设计契约完全对齐，完整机器可读 LL(1) 文法见 [grammar.ebnf](./ref/grammar.ebnf)（经 `scripts/check_ll1_grammar.py` 机检零冲突），词法记号总账见 [tokens.json](./ref/tokens.json)。主责第 1 跳 $I \to S$ 全四公理 `G-01`–`G-04`，协覆盖 `G-20`（低熵正交语法侧）。标的唯一归属契约见 [`SPEC-M8` §2.1](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)。

## 1. `ADR-071` 六构造正交核心与单一 `{ ... }` 块定界

为彻底消除早期文档与前端实现之间的双轨方言分裂（Dialect A / Dialect B），`ADR-071` 将全语言顶层声明严格收敛为 **6 个正交核心构造**（均可前置可选 `pub` 修饰符，或以单前导 `_` 标识模块私有），永久废除双模式 `:` 缩进块与 `;` 终结符，全语言唯一采用 `{ ... }` 定界代码块与声明体，并在 [grammar.ebnf](./ref/grammar.ebnf) 中闭合为 0 冲突 LL(1) 文法：

1. **`use`**：显式非通配符模块与符号导入声明（`use a.b.{X, Y as Z}`）。
2. **`type`**：代数数据类型声明，统一承载积类型记录 `type Point(x: Int, y: Int)`、和类型变体 `type Status = Active | Closed(reason: Text)` 及名义新类型/泛型别名。
3. **`entity`**：有状态领域实体声明，内部按「状态字段（`var` 或构造参数字段）→ 不变式（`always` / `keep`）→ `_私有方法` → 公开方法/变迁」分层组织；字段支持 `Ident ':' Type ('=' Expr)?` 及实体内 `var Ident ':' Type ('=' Expr)?`，统一覆盖必填字段、默认值与显式类型空集合默认值（如 `leases: Map<Text, WriteLease> = [:]`）。
4. **`fn`**：确定性纯函数与显式效应标注函数/实体方法声明（`fn name<T>(params) -> Ret ! Eff within dur { ... }`），支持可选返回类型、效应行、超时边界 `within Expr` 与确定性舍入模式 `round`。
5. **`port`**：Zone C 外部能力与 FFI 接口契约声明（支持接口块 `port Db { fn ... }` 与单操作端口 `port send(...) -> ... within ...`）。
6. **`unit`**：编译期可消去的物理量纲（$\mathbb{Z}^k$）与 ISO-4217 货币单位声明（`unit Speed = Meter / Second`），与 [SPEC-M1](./M1_LEXER_PHYSICAL.md) 中的量纲字面量严格正交，不再兼任记录类型声明。

此外，`decide("reason")` 唯一作为未决类型化空洞表达式（`DecideHole`）保留，不再充当函数声明关键字。

## 2. `FE-01` 构造正交、`Vault(..base, f: v)` 更新、单一集合类型拼写与严格 `LValue` 跃迁

1. **`FE-01` 三方正交律与 `{ ... }` 100% 代码块独占**（扩展自 [ADR-056](../adr/ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md)）：
   - **具名构造独占圆括号**：积类型与实体构造统一使用圆括号 `Vault(owner: a, buyer: 100)`（$\ge 2$ 字段强制具名，支持同名字段简写 `Vault(buyer, seller: 0)`；单字段变体支持位置构造 `Some(42)`）。
   - **不可变记录更新统一采用 `Vault(..base, f: v)`**：通过实参展开产生式 `Arg ::= '..' Expr | Expr (':' Expr)?`，所有不可变记录更新均写作 `Vault(..base, f: v)`，彻底移除旧版花括号更新 `{ ..base, f: v }`；由此保证 **`{ ... }` 在全语言表达式与语句位置 100% 独占代码块语义**，彻底消除块与记录字面量之间的歧义。
   - **集合字面量与单一集合类型拼写**：
     - 集合字面量独占方括号：List `[a, b]` / `[]`，Map `[k: v]` / `[:]`，Set 统一经构造器 `Set([a, b])` / `Set([])`；
     - **单一集合类型拼写（`ADR-071` 冻结）**：规范层统一采用名义泛型拼写 **`List<T>`**、**`Map<K, V>`** 与 **`Set<T>`** 作为唯一集合类型表达，禁止在用户代码与规范文档中混用 `[T]` / `[K: V]` 平行类型语法糖，消除同义双拼写熵增。
2. **`let` / `var` 局部绑定与严格 `LValue` 状态跃迁（`<-` / `+=` / `-=`）**：
   - **`let` 与 `var` 显式区分可变性**：`let Pattern (':' Type)? '=' Expr` 声明不可变局部绑定；`var LowerIdent (':' Type)? '=' Expr` 声明函数/块内局部可变槽位（受 MVS-2A 局部纯度定理约束，禁止逃逸与修改外部只读入参）。
   - **100% 纯值方法**：全语言不设可变方法，所有 `a.f(b)` 均为纯值无副作用表达式。
   - **严格 `LValue` 跃迁约束**：实体字段与 `var` 局部槽位的状态变更唯一使用 `<-`、`+=`、`-=`，且左值必须在句法层严格满足 `LValue` 路径结构（对应 [grammar.ebnf](./ref/grammar.ebnf) `LValueOrCallTail` / `LValueOrExprTail` 右因式分解）：
     ```ebnf
     LValue    ::= LowerIdent ('.' LowerIdent | '[' Expr ']')*
     TransStmt ::= LValue ('<-' | '+=' | '-=') Expr
     ```
     静态拒绝非 `LValue` 一般表达式或函数调用结果出现在 `<-` / `+=` / `-=` 左侧；在唯一所有权条件下由 MVS-2A + Perceus 零拷贝降级为原地修改。

## 3. 统一控制流、完整模式匹配与表达式优先级

1. **条件分支 `if` / `else` 与 `when` 守卫正交分离**：
   - 条件表达式/语句统一采用 `if Expr Block ('else' (IfExpr | Block))?`；省略 `else` 的语句级 `if cond { ... }` 合法当且仅当分支体类型为 `()` 或 `Never`（否则静态报错 `E-TYP-IF-MISSING-ELSE`）。
   - **`when` 专职 `match` 分支守卫**：`MatchArm ::= Pattern ('when' Expr)? '=>' (Block | Expr)`，彻底消除条件语句与模式守卫共享关键字造成的语义冲突。
2. **扁平早退守卫 `check`**：
   - `check Expr 'else' Block` 强制 `else` 分支类型为 `Never`（$\bot$，如 `Err("...")?`、`break`、`continue`），依托逻辑爆炸原理自动保证控制流早退；未发散报 `E-TYP-GUARD-MUST-BE-NEVER`。
3. **双形态静态有界循环（`for` 与 `while ... decreases`）**：
   - **集合/区间有界循环**：`for Pattern 'in' Expr Block`（支持元组解构 `for (i, x) in xs.indexed() { ... }`）。
   - **显式终止秩循环**：`while Expr 'decreases' Expr Block` —— 强制携带良基终止秩表达式 `decreases rank_expr`（自然数或字典序元组严格递减，由 Wall 2 验证器静态证伪非终止），原生满足动态队列与状态收敛迭代需求的同时严格守住 Zone A 全停机公理；无 `decreases` 子句的无界 `while` 与 `loop` 仍永久禁止。
   - **循环控制词**：`break` 与 `continue` 仅限 `for` / `while` 体内，类型为 `Never`（$\bot$），循环外出现报 `E-SYN-LOOP-CTRL-OUTSIDE-LOOP`。
4. **超时边界 `within Expr Block` 与线性租约作用域 `with_lease`**：
   - **`within Expr Block`**：作为一等块级表达式限定执行截止时长或燃料预算，静态结果类型统一为四态恢复结果格 `Outcome<T, E>`（`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`，见 [总纲](./00_CONSTITUTION_AND_NUMBERS.md) `N-05` 与 [`stdlib.sig`](./ref/stdlib.sig)）。
   - **`with_lease Ident '=' Expr Block`**：建立词法作用域一次线性租约（Exact-Once Linearity / MVS-2A 资源域），保证在正常退出与 `?` 早退路径下均确定性归还或释放租约，静态杜绝租约泄漏与跨作用域逃逸。
5. **完整 `Pattern` 语法（位置 / 具名 / 元组 / 或模式 / 守卫 / 剩余模式）**：
   - 统一支持通配符 `_`、字面量（含区间模式）、变量绑定 `x`、路径与位置解构 `Some(x)` / `Pair(a, b)`、具名字段解构 `Vault(owner: a, buyer: b)`、元组解构 `(i, x)`、或模式 `P1 | P2`（要求各分支绑定变量集与类型一致）、剩余/忽略模式 `..`（记录 `Vault(owner: a, ..)` 与切片 `[head, ..tail]`），以及 `match` 分支上的 `when GuardExpr` 守卫。
6. **确定性 Pratt 优先级阶梯与单 `_` 强制不变量**：
   - 表达式层采用确定性 Pratt 优先级阶梯（`||`、`&&`、`==`/`!=`、`<`/`<=`/`>`/`>=`、`..`/`..=`、`+`/`-`、`*`/`/`/`%`、一元 `!`/`-`、后缀 `.field`/`.method()`/`[idx]`/`?` 与 `|>` 管道）。
   - 单个调用实参内独立占位符 `_` 至多出现 1 个（多 `_` 静态报错 `E-SYN-MULTI-PLACEHOLDER`）；永久封禁尾随闭包与 `?.`。

## 4. `rowan` 0-Panic 无损 CST 与规范分层格式化

- `unified_cst.rs` 基于 `rowan` 实现任意畸形输入的 0-panic 字节无损往返，完整保留空白、`//` 行注释与 `///` / `//!` 文档注释 Trivia。
- `pretty::RcDoc` 输出唯一 `{ ... }` 规范风格，实体内按「字段 → `always`/`keep` 不变式 → `_私有方法` → 公开方法/变迁」确定性分层，严格幂等且零列对齐（$O(1)$ Git Diff），规范多行 `.method()` 与 `|>` 链式缩进。

## 5. 自举验证套件修正集（`SH-1`–`SH-20`）：`ADR-071` 统一语法完备性登记簿

本节为 `SH-1`–`SH-20` 的**唯一登记簿**，记录使用 Gift 编写 Wall 2 校验内核与工作区治理引擎两轮自举验证中发现的 20 项语法/语义边界裁决。全部 20 项均已在 `ADR-071` 单一表面下完备表达，零 Dialect A / B 分裂。

| 编号 | 自举验证触发场景 | `ADR-071` 冻结裁决 | 机制 / 诊断码 | 归属与当前实现状态 |
| :---: | :--- | :--- | :--- | :--- |
| **`SH-1`** | 纯函数 `fn` 内 `var verified = 0` 配合 `for step in dag.steps { verified += 1 }` 需局部累加，若全面禁止函数内 `<-`/`+=`/`-=` 则循环丧失实用性 | 允许纯函数内部对 `var` 局部声明槽位执行 `<-`/`+=`/`-=`（前提：不逃逸、不修改只读入参、不触及外部状态），由局部纯度定理保证外部引用透明 | 修改外部入参报 `E-MUT-EXTERNAL-PARAM-FORBIDDEN` | [SPEC-M3](./M3_SCOPE_MODULE_EDITION.md) §1 · 规约已冻结 |
| **`SH-2`** | `for`/`while` 与 `match` 嵌套中需立即以错误退出，单写 `Err(...)` 仅为分支表达式值 | 复用后缀 `?`：`Err("...")?` 静态类型为 `Never`（$\bot$），立即以 `Err` 退出外层 `Result` 函数；`match` 分支与 `check ... else` 内均适用 | 零新增关键字；变体提升见 `SH-8` | `SPEC-M2` §3 · 规约已冻结 |
| **`SH-3`** | Zone A 禁止递归 ADT，须以 `List<T>` + `Int` 索引建图；`terms[idx]` 若恒返 `Option` 则拆包冗余，若允许运行期越界崩溃则违背零崩溃公理 | **依赖区间索引擦除**：上游经 `check 0 <= lhs < terms.len() else { ... }` 或 `always` 静态证明索引区间后，允许零拆包索引 `terms[lhs]`，Phase 2 证明通过后擦除边界检查 | 未证明区间即静态拒绝 `E-VER-INDEX-UNPROVED` | [SPEC-M4](./M4_SEMANTICS_TYPES_PROOFS.md) §1 · 已实现（`final_paradigm_checker.rs`） |
| **`SH-4`** | `check cond else { ... }` 的 `else` 分支类型约束若依赖特例控制流补丁，会破坏类型系统组合性 | `else` 分支强制类型为 `Never`（$\bot$），由逻辑爆炸原理自动保证确定性早退，禁止硬编码控制流特例 | 未发散报 `E-TYP-GUARD-MUST-BE-NEVER` | `SPEC-M2` §3 · 规约已冻结（实现侧诊断命名待收口） |
| **`SH-5`** | 核验 `step.id == index` 需同时获取下标与元素；遍历 `Map<K, V>` 需保证确定性顺序 | 序列经 `.indexed()` 返回 `(Int, T)` 并结合元组模式 `for (i, step) in dag.steps.indexed()` 解构；`Map<K, V>` 遍历由类型系统保证底层恒为 `BTreeMap` 字典序 | 消除遍历非确定性 | `SPEC-M2` §3 · 规约已冻结 |
| **`SH-6`** | 从 `Bytes` 解码 `GFC1 v2` 魔数与变长载荷，同时禁止裸指针算术 | 以 `entity ByteCursor { var buf: Bytes, var pos: Int = 0, always bounds { 0 <= pos && pos <= buf.len() } }` 表达带不变式游标，配合经 `SH-3` 证明的 `buf.slice(pos, pos + n)` | 零拷贝、零 `unsafe` 解码 | `tests/conformance/crucible/` · 示例已对齐 `ADR-071` |
| **`SH-7`** | `fn verify_gfc1(dag: GfcProofDag)` 传入 64 KiB 证明 DAG，表层无 `&` 符号时是否引发深拷贝 | MVS-2A 默认对全部只读入参按不可变借用降级至底层实现；仅在真实所有权消费转移时执行 move | 零拷贝、零 `&`、零 `'a` 生命周期标注 | `SPEC-M7` · 规约已冻结 |
| **`SH-8`** | `_check_acyclic` 返回 `Result<(), CycleErr>` 而外层返回 `Result<Int, VerifyErr>`，在无 `impl From` 体系时 `?` 如何自动传播 | 当且仅当目标错误和类型中存在**唯一一个单载荷变体**承载源错误类型时，`?` 自动执行唯一变体提升；0 个或 $\ge 2$ 个匹配变体时静态要求显式 `match` | 零隐式歧义、零 `From` 样板 | [SPEC-M4](./M4_SEMANTICS_TYPES_PROOFS.md) §1 · 规约已冻结 |
| **`SH-9`** | `Ok(())` 的双括号是否应通过隐式单元值语法糖省略 | 保留标准 `()` 与 `Ok(())`，不引入 `void` 或隐式 `Ok` 包装规则 | 保持弗雷格组合性与零特例底线 | `SPEC-M2` §3 · 规约已冻结 |
| **`SH-10`** | 经 `SH-1`–`SH-9` 收敛后的 Wall 2 `GFC1` 校验内核是否可零方言分裂完整表达 | 以统一 `entity`/`fn`/`var`/`check`/`for` 语法完整表达局部累加器、嵌套早退、依赖区间零越界索引与唯一变体提升 | 端到端自举基准样例 | `tests/conformance/crucible/wall2_gfc1_verifier.gift` · 已对齐 `ADR-071` |
| **`SH-11`** | `<-` 早期仅覆盖顶层裸字段，无法表达 `LeaseManager` 中向 `Map<K, V>` 插入键值与更新嵌套字段 | **严格 `LValue` 约束**：`LValue ::= LowerIdent ('.' LowerIdent \| '[' Expr ']')*`；顶层键写 `leases[id] <- lease` 为总成功 Upsert（Zone A 定界容器须先证 `len() < cap`）；嵌套路径写 `leases[id].state <- ...` 须先静态证明键存在 | 未证键存在或容量上界即静态拒绝 | `SPEC-M2` §2 · 规约已冻结（前端待实现） |
| **`SH-12`** | 循环内 `if existing.state == Active { check ... }` 无需 `else` 分支，若强制写 `else { () }` 将产生冗余样板 | 语句级 `if` 允许省略 `else`，当且仅当分支体类型为 `()` 或 `Never`（`ADR-071` 下 `if` 专职条件语句，`when` 专职 `match` 守卫）；非 `()`/`Never` 省略则静态拒绝 | 报 `E-TYP-IF-MISSING-ELSE` | `SPEC-M2` §3 · 规约已冻结（前端待对齐） |
| **`SH-13`** | 空映射 `[:]` 无法从字面量独立推导键值类型，字段声明需同时支持类型标注与默认值 | 实体字段统一采用 `var leases: Map<Text, WriteLease> = [:]`（与 `Field ::= Ident ':' Type ('=' Expr)?`），配合单一集合类型拼写 `Map<K, V>`，严格无歧义 | 单一规范拼写、零二义 | `SPEC-M2` §2 · 规约已冻结 |
| **`SH-14`** | 全局不变式「任意两个活跃租约的路径集互不相交」是否需要新增 `forall` / `exists` 关键字 | 复用有限集合高阶组合子 `.all(...)` / `.any(...)` 写入 `always` 不变式，直接降级为 Wall 2 有界量词 | 零新增关键字 | `SPEC-M2` §5 · 规约已冻结（见 [`stdlib.sig`](./ref/stdlib.sig)） |
| **`SH-15`** | 禁止无界循环后，图 BFS 队列遍历无法边遍历原集合边入队 | 双形态有界支持：(a) `for _ in 0..max_steps { check !queue.is_empty() else { break } ... }`；(b) `while !queue.is_empty() decreases max_steps - steps { ... }`；`break`/`continue` 类型均为 `Never`（$\bot$） | 循环外使用报 `E-SYN-LOOP-CTRL-OUTSIDE-LOOP` | `SPEC-M2` §3 · `for`/`break` 已实现，`while ... decreases` 待前端落地 |
| **`SH-16`** | 外部直接构造 `WriteLease(..., token: 0)` 是否可能绕过 `always token >= 1` 不变式 | **构造即正确原子门禁**：任意携带 `always` 不变式的 `entity`/`type` 构造点（含 `WriteLease(...)` 与 `WriteLease(..base, ...)`）均由编译器静态校验不变式；不可静态证明时强制前置 `check` 或返回 `Result<T, InvariantErr>` | 违反报 `E-CONSTRUCT-INVARIANT` | `SPEC-M2` §5 · 规约已冻结（前端待实现） |
| **`SH-17`** | `keep next_token >= old(next_token)` 是否会在运行期对整个实体执行深拷贝 | 按 `old(...)` 的自由变量足迹执行精确标量/字段快照（本例仅保存 1 个 8 字节标量），静态验证通过后在 Release 构建中彻底擦除 | 零字节运行期深拷贝 | [SPEC-M4](./M4_SEMANTICS_TYPES_PROOFS.md) §2 · 已实现（`old(` 见于验证路径） |
| **`SH-18`** | `within 3s { Net.send(req) }` 的超时、取消与未知停机如何进入静态类型系统而不丢失 | 一等块级表达式 `within Expr Block` 静态返回统一四态恢复格 `Outcome<T, E>`（`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`），禁止静默吞错或无界重试；结合 `with_lease` 保证确定性租约释放 | 调用方须显式 `match` 或经 `?` 传播 | [SPEC-M4](./M4_SEMANTICS_TYPES_PROOFS.md) §2 · 规约已冻结（见 [`stdlib.sig`](./ref/stdlib.sig)） |
| **`SH-19`** | `{}` 由代码块独占后，`Set<T>` 字面量与记录更新如何保持定界符正交 | `{}` 100% 独占代码块，记录更新统一为 `Vault(..base, f: v)`，`[]` 独占 `List<T>`，`[:]` 独占 `Map<K, V>`，`Set<T>` 统一经构造器 `Set([a, b])` / `Set([])` | 零新定界符、零 LL(1) 冲突 | `SPEC-M2` §2 · 规约已冻结 |
| **`SH-20`** | 完整 `LeaseManager` + `ImpactGraph` BFS 能否在单一语法表面下端到端表达 | 以 `entity` + `fn` + `if`（无 `else`）+ `with_lease` + `while ... decreases` + `SH-11` 严格 `LValue` 路径写 + `SH-16` 构造门禁完整表达，零方言分裂 | 端到端治理基准样例 | `tests/conformance/crucible/workspace_governance.gift` · 已对齐 `ADR-071` |

**诚实实现边界说明**：本规范及 [grammar.ebnf](./ref/grammar.ebnf) 已完成与 `ADR-071` 统一语法契约的 100% 对齐；其中 `SH-11`（严格 `LValue` 复合路径写）、`SH-16`（构造即正确门禁）、`while ... decreases`、`with_lease`、`Vault(..base, f: v)` 更新与完整 `Pattern` 尚待前端 `unified_lexer.rs` / `unified_cst.rs` 同步落地，`SH-6`/`SH-10`/`SH-20` 对应样例文件尚待纳入自动化端到端门禁断言。

## 知识图谱关联边
- `[depends_on]` $\to$ [SPEC-M1 词法物理层](./M1_LEXER_PHYSICAL.md)
- `[refines]` $\to$ [grammar.ebnf 机器可读文法](./ref/grammar.ebnf)
- `[refines]` $\to$ [tokens.json 词法记号真源](./ref/tokens.json)
- `[refines]` $\to$ [ADR-056 FE-01 构造与块正交分离](../adr/ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md)
- `[refines]` $\to$ [ADR-063 16格与纯值唯一跃迁](../adr/ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md)
- `[proves]` $\to$ `proofs/lean4/Gift/Frontend/Gift51_FinalFrontendSyntaxProof.lean`
- `[refines]` $\to$ `crates/gift-v1-frontend/src/frontend/unified_cst.rs`
- `[refines]` $\to$ `crates/gift-v1-frontend/src/fuzzers/final_paradigm_checker.rs`
