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

> 隶属 [总纲](./00_CONSTITUTION_AND_NUMBERS.md)，与 **P-1 零重载 22 关键字自举拐点**（`16` 全局 + `4` 上下文 + `2` 循环作用域；完整保留 [`ADR-071`](../adr/superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md) 全部 8 项 Class A LL(1) 与健全性修复，并以 `type`/`fn` 显式分离彻底消除 `unit`/`decide` 语义重载）以及 [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 的 6 项人/AI/LSP 三方双赢语法优化与伪优雅陷阱否决裁决严格对齐。在正交 4 层 SSOT 信息架构与 4 阶段闭环研发管线（Stage 1 规范契约冻结）下，机器可读 LL(1) 文法唯一归属 Layer 0 [grammar.ebnf](./ref/grammar.ebnf)（经 `scripts/check_ll1_grammar.py` 机检 0 冲突），词法记号表见 [tokens.json](./ref/tokens.json)，实测统计投影见 Layer 2 [SSOT_METRICS_SNAPSHOT.md](../generated/SSOT_METRICS_SNAPSHOT.md)，历史取代裁决归档于 [docs/adr/superseded/](../adr/superseded/)。主责第 1 跳 $I \to S$ 全四公理 `G-01`–`G-04`，协覆盖 `G-20`（低熵正交语法与严格 MDL 前沿）。标的唯一归属契约见 [`SPEC-M8` §2.1](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)。

## 1. P-1 零重载 22 关键字自举表面（`16+4+2`）与单一 `{ ... }` 块定界

为在彻底消除早期双轨方言分裂的同时实现**顶层构造严格零语义重载（P-1）**，Gift 将全语言表层收束为 **P-1 零重载 22 关键字自举拐点**（`16` 全局保留关键字 + `4` 上下文关键字 `by`/`within`/`round`/`in` + `2` 循环作用域控制词 `break`/`continue`，0 LL(1) 冲突），同时完整保留全部 8 项 Class A 修复与 `ADR-074` 6 项三方双赢精炼——永久废除双模式 `:` 缩进块与 `;` 终结符，全语言唯一采用 `{ ... }` 定界代码块与声明体：

1. **数据类型、和类型 ADT 与有状态实体（`type` 独占）**：
   - 纯代数数据类型支持具名积类型记录 `type Point(x: Int, y: Int)`、和类型变体 `type Status = Active | Closed(reason: Text)` 及泛型 `<T>` 与字段默认值；
   - 有状态领域实体写作 `type Escrow { ... }`，封装状态字段（含默认值与空集合标注 `leases: Map<Text, WriteLease> = [:]`）、`always`/`keep`/`never` 不变式（支持 `ADR-074` 可选证明策略子句 `by Path`）、私有方法 `fn _helper(...)` 与公开状态跃迁方法 `fn release(...)`；
   - 模块私有类型/实体通过词法前导下划线 `type _InternalCache { ... }` 声明，零 `pub` 关键字。
2. **顶层函数、实体方法与 `port` 签名（`fn` 独占）**：
   - 公开函数与方法以 `fn lower_name(...) -> Ret ! Eff within Expr { ... }` 声明，模块私有以 `fn _lower_name(...)` 声明（零 `pub` 关键字），支持可选返回类型 `-> Ret`、效应行 `! Eff`、上下文预算子句 `within Expr` 与确定性舍入子句 `round`。
   - 函数值类型写作 `Fn(A, B) -> C`；`Fn` 是类型位置按词素匹配的内建类型名，不加入 22 个关键字。无捕获 Lambda 写作 `|x: A| expr` / `|| expr`，`|` 与 `||` 仅在表达式前缀位置进入 Lambda 产生式，管线仍使用独立的 `|>` 运算符。`||` 在词法层仍是现有逻辑或 token；在 [grammar.ebnf](./ref/grammar.ebnf) 和 LL(1) 检查器显式表达该前缀上下文并通过零冲突门禁前，此语法的 LL(1) 合规状态为 **待验证**。
3. **物理量纲与货币单位（`unit` 严格限定）、显式导入（`bind`）与外部边界（`port`）**：
   - **`unit`**：严格限定编译期可消去的物理量纲（$\mathbb{Z}^k$，如 `unit Meter`、`unit Speed = Meter / Second`）与 ISO-4217 货币单位（`unit USD`），与 [SPEC-M1](./M1_LEXER_PHYSICAL.md) 中的量纲字面量严格正交，不再承载记录、ADT 或实体声明；
   - **`bind`**：显式、无通配符（禁止 `*`、零 `as`）的词法作用域模块与符号引入，以及显式局部不可变绑定；
   - **`port`**：Zone C 外部能力与 FFI 接口契约防火墙（其内部操作签名统一由 `fn` 引导）。
4. **受控未决空洞（`decide("reason")` 严格限定）与直接禁令（`never`）**：
   - `decide("reason")` 严格限定为表达式级未决类型化空洞（`DecideHole`），绝不充当顶层函数或方法声明关键字；
   - `never` 保留为直接禁令不变式关键字，避免强迫人类执行德摩根取反（[`ADR-067`](../adr/ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md) `P-3`）。
5. **9 项冗余关键字永久清零**：全语言永久排除 `pub`、`let`、`var`、`if`、`while`、`decreases`、`with_lease`、`return`、`as`，确保在零语义重载与最小描述长度（MDL）之间达到精确拐点。

### 1.1 纯意图目标函数原则与可选内部类型标注（`lex-min(V1=0, J2)`）

依据 [`00_CONSTITUTION_AND_NUMBERS.md`](./00_CONSTITUTION_AND_NUMBERS.md) §1.9 与机器可读文法 [`grammar.ebnf`](./ref/grammar.ebnf)，表层文法严格落实**纯意图目标函数原则（Pure-Intent Objective Function Principle）**：

1. **机器可派生工程要求全面退出人类语法**：所有可由编译器确定性推导的工程机制——整型位宽（`u8..i128`）、生命周期（`'a`）、借用修饰（`&`/`&mut`）、`async`/`await` 染色、机械 Trait 约束、可推导的内部 `: Type` / `: Int` 标注（覆盖 `Param ::= 'Ident' (':' Type)? ('=' Expr)?`、`Field ::= 'Ident' (':' Type)? ('=' Expr)?` 与 `TypeFieldDecl ::= 'Ident' (':' Type)? ('=' Expr)?`），以及冗余的 `Outcome` / `Ok(...)` 机械包装——一律从人类必填语法提升至编译器的字典序目标函数 `lex-min(V1=0, J2)` 自动求解与合成。
2. **内部可选、外部 `port` 强制边界律**：显式领域类型与物理/货币量纲类型（`unit`、`Decimal<C, S>` 等）在内部 `Param`、`Field`、`TypeFieldDecl` 上保持**可选（Optional）**，仅供提升可读性或锚定空集合/歧义字面量；**仅在外部 `port`（Zone C / FFI）边界强制要求显式类型签名**（详见 [`M4_SEMANTICS_TYPES_PROOFS.md`](./M4_SEMANTICS_TYPES_PROOFS.md) §1）。

## 2. `FE-01` 构造正交、`Vault(..base, f: v)` 更新、单一集合类型拼写与严格 `LValue` 跃迁

1. **`FE-01` 三方正交律与 `{ ... }` 100% 代码块独占**（扩展自 [ADR-056](../adr/ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md)，保留 `ADR-071` Class A 修复）：
   - **具名构造独占圆括号**：积类型与实体构造统一使用圆括号 `Vault(owner: a, buyer: 100)`（$\ge 2$ 字段强制具名，支持同名字段简写 `Vault(buyer, seller: 0)`；单字段变体支持位置构造 `Some(42)`）。
   - **不可变记录更新统一采用 `Vault(..base, f: v)`**：通过实参展开产生式 `Arg ::= '..' Expr | Expr (':' Expr)?`，所有不可变记录更新均写作 `Vault(..base, f: v)`，彻底移除旧版花括号更新 `{ ..base, f: v }`；由此保证 **`{ ... }` 在全语言表达式与语句位置 100% 独占代码块语义**，彻底消除块与记录字面量之间的歧义。
   - **集合字面量与单一集合类型拼写**：
     - 集合字面量独占方括号：List `[a, b]` / `[]`，Map `[k: v]` / `[:]`，Set 统一经构造器 `Set([a, b])` / `Set([])`；
     - **单一集合类型拼写（Class A 冻结）**：规范层统一采用名义泛型拼写 **`List<T>`**、**`Map<K, V>`** 与 **`Set<T>`** 作为唯一集合类型表达，禁止在用户代码与规范文档中混用 `[T]` / `[K: V]` 平行类型语法糖，消除同义双拼写熵增。
2. **零 `let`/`var` 冗余的绑定与严格 `LValue` 状态跃迁（`<-` / `+=` / `-=`）**：
   - **不可变绑定与局部槽位自然分离**：不可变局部绑定写作 `Pattern = Expr`（或 `bind Pattern = Expr`，零 `let` 关键字）；实体字段与纯函数内有界局部累加槽位的状态跃迁唯一使用 `<-`、`+=`、`-=`（零 `var` 关键字），并受 MVS-2A 局部纯度定理约束，禁止逃逸与修改外部只读入参。
   - **100% 纯值方法**：全语言不设可变方法，所有 `a.f(b)` 均为纯值无副作用表达式。
   - **严格 `LValue` 跃迁约束（保留 `ADR-071` Class A 修复并纳入 `ADR-074` 多维索引）**：状态变更左端必须在上下文无关文法层严格满足 `LValue` 路径结构（经右因式分解保持 0 冲突 LL(1)）：
     ```ebnf
     LValue    ::= LowerIdent ('.' LowerIdent | '[' Expr (',' Expr)* ']')*
     TransStmt ::= LValue ('<-' | '+=' | '-=') Expr
     ```
     静态拒绝非 `LValue` 一般表达式或函数调用结果出现在 `<-` / `+=` / `-=` 左侧；在唯一所有权条件下由 MVS-2A + Perceus 零拷贝降级为原地修改。

## 3. 统一控制流、完整模式匹配与表达式优先级

1. **条件分支 `when` / `else` 与 `match` 守卫（零 `if`）**：
   - 条件表达式/语句采用 `when Expr Block ('else' (WhenExpr | Block))?`；值级 `when` 强制携带 `else` 分支以确保求值完备并消除与 `check ... else` 之间的 `'else'` `FIRST/FOLLOW` 冲突；语句级 `when cond { ... }` 允许省略 `else` 当且仅当分支体类型为 `()` 或 `Never`（否则静态报错 `E-TYP-WHEN-MISSING-ELSE`）。
   - `match` 分支守卫写作 `Pattern ('when' Expr)? '=>' (Block | Expr)`，处于独立预测上下文内，与 `when` 语句零 LL(1) 冲突。
2. **扁平早退守卫 `check`（零 `return`，纳入 `ADR-074` `.Variant` 简写）**：
   - `check Expr 'else' (Block | '.' 'UpperIdent' ('(' ArgList? ')')?)` 强制 `else` 分支类型为 `Never`（$\bot$，如 `Err("...")?`、`break`、`continue` 或 `ADR-074` 点缀枚举错误简写 `check c else .InsufficientFunds` / `check c else .OutOfRange(i)`，在 `Result<_, E>` 上下文下确定性脱糖为 `Err(.Variant(...))?`），依托逻辑爆炸原理自动保证控制流早退；未发散报 `E-TYP-GUARD-MUST-BE-NEVER`。常规值返回唯一采用代码块尾表达式，零 `return` 关键字。
3. **零 `while`/`decreases` 的静态有界循环（`for` + 上下文 `in`/`by` + `break`/`continue`）**：
   - **集合/区间有界循环**：`for Pattern in Iterable Block`（上下文关键字 `in` 仅在 `for` 头有效，支持元组解构 `for (i, x) in xs.indexed() { ... }` 及 `for _ in 0..max_steps { check !queue.is_empty() else { break } ... }`）；
   - **良基条件有界循环**：`for Cond by Rank Block`（上下文关键字 `by` 显式声明严格递减的良基终止秩表达式，在保持 Zone A 全停机公理的前提下无需引入 `while`/`decreases` 全局关键字）；无界 `while` 与 `loop` 永久禁止；
   - **循环作用域控制词**：`break` 与 `continue` 仅限有界 `for` 体内，类型为 `Never`（$\bot$），循环外出现报 `E-SYN-LOOP-CTRL-OUTSIDE-LOOP`。
4. **上下文预算域 `within`、舍入 `round` 与库级线性租约 `std.lease.with_lease`**：
   - **`within Expr Block`**：作为上下文关键字引导的受限截止时长或燃料预算表达式，静态结果类型统一为四态恢复结果格 `Outcome<T, E>`（`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`，见 [总纲](./00_CONSTITUTION_AND_NUMBERS.md) `N-05` 与 [`stdlib.sig`](./ref/stdlib.sig)）。
   - **线性租约作用域（零 `with_lease` 关键字）**：词法作用域精确一次（Exact-Once Linearity）线性租约由标准库高阶函数 `std.lease.with_lease(resource, (lease) => { ... })` 结合 MVS-2A 仿射/线性类型静态强制，保证在正常退出与 `?` 早退路径下均确定性释放租约，无需扩张 `with_lease` 全局关键字。
5. **完整 `Pattern` 语法（位置 / 具名 / 元组 / 或模式 / 守卫 / 尾部 `..` 剩余模式）**：
   - 统一支持通配符 `_`、全部 14 类字面量（含区间模式与 `ADR-074` 接入的 7 类词法字面量）、变量绑定 `x`、路径与位置解构 `Some(x)` / `Pair(a, b)`、具名字段解构 `Vault(owner: a, buyer: b)`、元组解构 `(i, x)`、或模式 `P1 | P2`（要求各分支绑定变量集与类型一致）、`ADR-074` 正式纳入的模式尾部剩余忽略记号 `..`（`PatternArgList ::= PatternArg PatternArgListTail | '..' ','?`，覆盖记录 `Vault(owner: a, ..)` 与位置构造子 `Pair(first, ..)`），以及 `match` 分支上的 `when GuardExpr` 守卫。
6. **确定性 Pratt 优先级阶梯（`ADR-074` `|>` 修正与非结合比较）与单 `_` 强制不变量**：
   - 表达式层采用确定性 Pratt 优先级阶梯（自低向高）：逻辑或 `||` $\prec$ 逻辑与 `&&` $\prec$ 相等 `==`/`!=`（**非结合**）$\prec$ 序比较 `<`/`<=`/`>`/`>=`（**非结合**）$\prec$ 管道 `|>`（左结合，优先级高于比较与逻辑运算）$\prec$ 区间 `..`/`..=` $\prec$ 加减 `+`/`-` $\prec$ 乘除模 `*`/`/`/`%` $\prec$ 一元 `!`/`-` $\prec$ 后缀 `.field`/`.method()`/`[i, j]`/`?`。
   - **后缀与换行边界**：调用、成员访问、索引和 `?` 后缀必须与前一 token 位于同一物理行；其参数列表内部可以换行。块内换行开始新语句，禁止把下一行的 `(expr)`/`[expr]` 吸收到上一行末尾的字面量或变量上。解析器与 CST 负例必须共同锁定该边界。
   - 单个调用实参内独立占位符 `_` 至多出现 1 个（多 `_` 静态报错 `E-SYN-MULTI-PLACEHOLDER`）；永久封禁尾随闭包与 `?.`。

## 4. `rowan` 0-Panic 无损 CST、LSP 残缺输入恢复节点与规范分层格式化

- `unified_cst.rs` 基于 `rowan` 实现任意畸形输入的 0-panic 字节无损往返，完整保留空白、`//` 行注释与 `///` / `//!` 文档注释 Trivia。
- **LSP 残缺输入恢复节点（`ADR-074` 规范冻结）**：解析器针对交互式编辑器中间击键状态提供一等 CST 恢复节点（包括但不限于尾随点号残缺成员访问 `expr.`、未闭合实参/索引列表、缺省右侧表达式及局部化 `ErrorNode` 同步包裹），锚定于 `Newline`、`,`、`)`、`]`、`}` 与顶层声明关键字边界恢复同步，确保残缺源码下前缀类型上下文不丢失且不污染后续合法声明。
- `pretty::RcDoc` 输出唯一 `{ ... }` 规范风格，实体内按「字段 → `always`/`keep`/`never` 不变式 → `fn _私有方法` → `fn 公开方法/变迁`」确定性分层，严格幂等且零列对齐（$O(1)$ Git Diff），规范多行 `.method()` 与 `|>` 链式缩进。

## 5. 自举验证套件修正集（`SH-1`–`SH-20`）：P-1 零重载 `16+4+2` 完备性登记簿

本节为 `SH-1`–`SH-20` 的**唯一登记簿**，记录使用 Gift 编写 Wall 2 校验内核与工作区治理引擎两轮自举验证中发现的 20 项语法/语义边界裁决。全部 20 项均在 **P-1 零重载 22 关键字自举拐点**（`16+4+2`，结合保留的 8 项 Class A 修复）下完备表达，零语义重载、零方言分裂。

| 编号 | 自举验证触发场景 | P-1 零重载 `16+4+2`（+ Class A）冻结裁决 | 机制 / 诊断码 | 归属与当前实现状态 |
| :---: | :--- | :--- | :--- | :--- |
| **`SH-1`** | 纯函数内局部累加器 `verified = 0` 配合 `for step in dag.steps { verified += 1 }`，若全面禁止纯函数内 `<-`/`+=`/`-=` 则循环丧失实用性 | 允许纯 `fn` 内部对局部声明槽位执行 `<-`/`+=`/`-=`（前提：不逃逸、不修改只读入参、不触及外部状态），由局部纯度定理保证外部引用透明，零 `var` 关键字 | 修改外部入参报 `E-MUT-EXTERNAL-PARAM-FORBIDDEN` | [SPEC-M3](./M3_SCOPE_MODULE_EDITION.md) §1 · 规约已冻结 |
| **`SH-2`** | `for` 与 `match` 嵌套中需立即以错误退出，单写 `Err(...)` 仅为分支表达式值 | 复用后缀 `?`：`Err("...")?` 静态类型为 `Never`（$\bot$），立即以 `Err` 退出外层 `Result` 函数；`match` 分支与 `check ... else` 内均适用，零 `return` 关键字 | 零新增关键字；变体提升见 `SH-8` | `SPEC-M2` §3 · 规约已冻结 |
| **`SH-3`** | Zone A 禁止递归 ADT，须以 `List<T>` + `Int` 索引建图；`terms[idx]` 若恒返 `Option` 则拆包冗余，若允许运行期越界崩溃则违背零崩溃公理 | **依赖区间索引擦除**：上游经 `check 0 <= lhs && lhs < terms.len() else { ... }` 或 `always` 静态证明索引区间后，允许零拆包索引 `terms[lhs]`，Phase 2 证明通过后擦除边界检查 | 未证明区间即静态拒绝 `E-VER-INDEX-UNPROVED` | [SPEC-M4](./M4_SEMANTICS_TYPES_PROOFS.md) §1 · 已实现（`final_paradigm_checker.rs`） |
| **`SH-4`** | `check cond else { ... }` 的 `else` 分支类型约束若依赖特例控制流补丁，会破坏类型系统组合性 | `else` 分支强制类型为 `Never`（$\bot$），由逻辑爆炸原理自动保证确定性早退，禁止硬编码控制流特例 | 未发散报 `E-TYP-GUARD-MUST-BE-NEVER` | `SPEC-M2` §3 · 规约已冻结 |
| **`SH-5`** | 核验 `step.id == index` 需同时获取下标与元素；遍历 `Map<K, V>` 需保证确定性顺序 | 序列经 `.indexed()` 返回 `(Int, T)` 并结合元组模式 `for (i, step) in dag.steps.indexed()` 解构；`Map<K, V>` 遍历由类型系统保证底层恒为 `BTreeMap` 字典序 | 消除遍历非确定性 | `SPEC-M2` §3 · 规约已冻结 |
| **`SH-6`** | 从 `Bytes` 解码 `GFC1 v2` 魔数与变长载荷，同时禁止裸指针算术 | 以有状态实体 `type ByteCursor { buf: Bytes, pos: Int = 0, always bounds { 0 <= pos && pos <= buf.len() } }` 表达带不变式游标，配合经 `SH-3` 证明的 `buf.slice(pos, pos + n)` | 零拷贝、零 `unsafe` 解码 | `tests/conformance/crucible/` · 规约已冻结 |
| **`SH-7`** | `fn verify_gfc1(dag: GfcProofDag)` 传入 64 KiB 证明 DAG，表层无 `&` 符号时是否引发深拷贝 | MVS-2A 默认对全部只读入参按不可变借用降级至底层实现；仅在真实所有权消费转移时执行 move | 零拷贝、零 `&`、零 `'a` 生命周期标注 | `SPEC-M7` · 规约已冻结 |
| **`SH-8`** | `fn _check_acyclic` 返回 `Result<(), CycleErr>` 而外层返回 `Result<Int, VerifyErr>`，在无 `impl From` 体系时 `?` 如何自动传播 | 当且仅当目标错误和类型中存在**唯一一个单载荷变体**承载源错误类型时，`?` 自动执行唯一变体提升；0 个或 $\ge 2$ 个匹配变体时静态要求显式 `match` | 零隐式歧义、零 `From` 样板 | [SPEC-M4](./M4_SEMANTICS_TYPES_PROOFS.md) §1 · 规约已冻结 |
| **`SH-9`** | `Ok(())` 的双括号是否应通过 `void` 关键字或特例语法省略 | 保留标准 `()`（不引入 `void` 关键字）；纯值或可推导内部路径上的冗余 `Outcome`/`Ok(...)` 机械包装由纯意图目标函数 `lex-min(V1=0, J2)` 统一消去，仅在显式四态恢复或 `Result` 边界保留显式构造子 | 保持弗雷格组合性与零机械包装税 | `SPEC-M2` §1.1 / §3 · 规约已冻结 |
| **`SH-10`** | 经 `SH-1`–`SH-9` 收敛后的 Wall 2 `GFC1` 校验内核是否可零方言分裂完整表达 | 以 P-1 零重载 `16+4+2`（`type`/`fn` 显式分离）完整表达局部累加器、嵌套早退、依赖区间零越界索引与唯一变体提升 | 端到端自举基准样例 | `tests/conformance/crucible/wall2_gfc1_verifier.gift` |
| **`SH-11`** | `<-` 早期仅覆盖顶层裸字段，无法表达 `LeaseManager` 中向 `Map<K, V>` 插入键值与更新嵌套字段 | **严格 `LValue` 约束（Class A 保留）**：`LValue ::= LowerIdent ('.' LowerIdent \| '[' Expr (',' Expr)* ']')*`；顶层键写 `leases[id] <- lease` 为总成功 Upsert（Zone A 定界容器须先证 `len() < cap`）；嵌套路径写 `leases[id].state <- ...` 须先静态证明键存在 | 未证键存在或容量上界即静态拒绝 | `SPEC-M2` §2 · 规约已冻结（前端同步待 Stage 3 落地） |
| **`SH-12`** | 循环内 `when existing.state == Active { check ... }` 无需 `else` 分支，若强制写 `else { () }` 将产生冗余样板 | 语句级 `when` 允许省略 `else`，当且仅当分支体类型为 `()` 或 `Never`；非 `()`/`Never` 省略则静态拒绝 | 报 `E-TYP-WHEN-MISSING-ELSE` | `SPEC-M2` §3 · 规约已冻结 |
| **`SH-13`** | 空映射 `[:]` 无法从字面量独立推导键值类型，字段声明需同时支持类型标注与默认值 | 实体字段统一采用 `leases: Map<Text, WriteLease> = [:]`，配合单一集合类型拼写 `Map<K, V>`，严格无歧义 | 单一规范拼写、零二义 | `SPEC-M2` §2 · 规约已冻结 |
| **`SH-14`** | 全局不变式「任意两个活跃租约的路径集互不相交」是否需要新增 `forall` / `exists` 关键字 | 复用有限集合高阶组合子 `.all(...)` / `.any(...)` 写入 `always`/`never` 不变式，直接降级为 Wall 2 有界量词 | 零新增关键字 | `SPEC-M2` §5 · 规约已冻结（见 [`stdlib.sig`](./ref/stdlib.sig)） |
| **`SH-15`** | 禁止无界循环后，图 BFS 队列遍历无法边遍历原集合边入队 | 有界 `for _ in 0..max_steps { check !queue.is_empty() else { break } ... }` 与良基条件循环 `for cond by rank { ... }` 配合 `break`/`continue`（类型为 `Never` $\bot$），零 `while`/`decreases` 全局词 | 循环外使用报 `E-SYN-LOOP-CTRL-OUTSIDE-LOOP` | `SPEC-M2` §3 · `for`/`break`/`continue` 已实现于 `unified_lexer.rs` |
| **`SH-16`** | 外部直接构造 `WriteLease(..., token: 0)` 是否可能绕过 `always token >= 1` 不变式 | **构造即正确原子门禁（Class A 保留）**：任意携带 `always`/`never` 不变式的实体/记录构造点（含 `WriteLease(...)` 与 `WriteLease(..base, ...)`）均由编译器静态校验不变式；不可静态证明时强制前置 `check` 或返回 `Result<T, InvariantErr>` | 违反报 `E-CONSTRUCT-INVARIANT` | `SPEC-M2` §5 · 规约已冻结（前端同步待 Stage 3 落地） |
| **`SH-17`** | `keep next_token >= old(next_token)` 是否会在运行期对整个实体执行深拷贝 | 按 `old(...)` 的自由变量足迹执行精确标量/字段快照（本例仅保存 1 个 8 字节标量），静态验证通过后在 Release 构建中彻底擦除 | 零字节运行期深拷贝 | [SPEC-M4](./M4_SEMANTICS_TYPES_PROOFS.md) §2 · 已实现（`old(` 见于验证路径） |
| **`SH-18`** | `within 3s { Net.send(req) }` 的超时、取消与未知停机如何进入静态类型系统而不丢失 | 上下文关键字 `within Expr Block` 静态返回统一四态恢复格 `Outcome<T, E>`（`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`），禁止静默吞错或无界重试；结合 `std.lease.with_lease` 保证确定性租约释放 | 调用方须显式 `match` 或经 `?` 传播 | [SPEC-M4](./M4_SEMANTICS_TYPES_PROOFS.md) §2 · 规约已冻结（见 [`stdlib.sig`](./ref/stdlib.sig)） |
| **`SH-19`** | `{}` 由代码块独占后，`Set<T>` 字面量与记录更新如何保持定界符正交 | `{}` 100% 独占代码块，记录更新统一为 `Vault(..base, f: v)`，`[]` 独占 `List<T>`，`[:]` 独占 `Map<K, V>`，`Set<T>` 统一经构造器 `Set([a, b])` / `Set([])` | 零新定界符、零 LL(1) 冲突 | `SPEC-M2` §2 · 规约已冻结 |
| **`SH-20`** | 完整 `LeaseManager` + `ImpactGraph` BFS 能否在单一 P-1 零重载 `16+4+2` 表面下端到端表达 | 以 P-1 零重载 `16+4+2`（`type`/`fn` 零重载、`when` 无 `else`、`for _ in 0..max_steps`、`std.lease.with_lease`、`SH-11` 严格 `LValue` 路径写与 `SH-16` 构造门禁）完整表达，零语义重载、零方言分裂 | 端到端治理基准样例 | `tests/conformance/crucible/workspace_governance.gift` |

## 6. `ADR-074` 人/AI/LSP 三方双赢语法精炼与伪优雅陷阱否决依据

依据 [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)，在严格锁定 **P-1 零重载 22 关键字（`16+4+2`）**、**0 冲突 LL(1)** 与 **0 新增全局保留字** 底线的前提下，本规范正式冻结以下 **6 项人/AI/LSP 三方双赢语法优化**：

| 序号 | 优化项 | 冻结文法 / CST 形态 | 人 / AI / LSP 三方帕累托收益 |
| :---: | :--- | :--- | :--- |
| **1** | **`check c else .Variant` 早退简写** | `CheckStmt ::= 'check' Expr 'else' (Block \| '.' 'UpperIdent' ('(' ArgList? ')')?)`（`FIRST` 集合 `'{'` 与 `'.'` 严格不交，在 `Result<_, E>` 语境下确定性脱糖为 `Err(.Variant(...))?`，类型仍为 `Never` $\bot$） | 人类消除 `else { Err(.Variant)? }` 样板噪音；AI 降低守卫分支 Token 熵与花括号配对失误；LSP 依据返回类型 `E` 在 `.` 后直接精准补全错误变体 |
| **2** | **模式尾部 `..` 剩余忽略** | `PatternArgList ::= PatternArg PatternArgListTail \| '..' ','?`（如 `Vault(owner: a, ..)`、`Pair(first, ..)`），显式忽略未绑定的其余字段 | 人类演进记录字段时免去无关字段的 `_` 样板维护；AI 避免字段增删引起的模式失配；LSP 区分刻意省略与遗漏绑定，提供精确未绑定字段提示 |
| **3** | **多维索引 `m[i, j]`** | 后缀索引与 `LValue` 下标扩展为 `'[' Expr (',' Expr)* ']'`（如 `grid[row, col]`、`grid[r, c] <- v`），与 `SH-3` 依赖区间擦除正交 | 人类以自然数学下标表达矩阵与多维表，消除嵌套 `m[i][j]` 噪音；AI 减少嵌套方括号失配；LSP 按维度槽位提供精确参数类型签名 |
| **4** | **`always`/`keep`/`never ... by Path` 证明策略挂接** | 复用上下文关键字 `by`：`InvariantDecl ::= ('always' \| 'keep' \| 'never') Expr ('by' Path)?`（默认省略仍走自动 SMT 证明） | 人类可为非线性/高阶不变式显式声明可审计证明策略路径，零新增关键字；AI 在自动求解受限时可输出结构化战术引导；LSP 补全可用证明策略并原地呈现验证状态 |
| **5** | **`|>` 优先级修正与非结合比较** | `|>` 优先级提升至高于比较/相等与逻辑运算（`Range` 之下、`Comparison` 之上），且 `Comparison`（`<`/`<=`/`>`/`>=`）与 `Equality`（`==`/`!=`）改为严格非结合（`?` 替代 `*`） | 人类可无括号自然书写 `a \|> len > 0 && b \|> len > 0` 与 `x \|> norm == y \|> norm`，并杜绝 `a < b < c` / `a == b == c` 误解；AI 消除管道优先级误判与链式比较幻觉；LSP 悬停类型在每段管道与比较节点保持确定性 |
| **6** | **LSP 残缺输入恢复节点** | `rowan` CST 一等纳入尾随点号 `expr.`、未闭合实参/索引/块与局部 `ErrorNode` 同步节点，锚定于 `Newline`/`,`/`)`/`]`/`}` 及顶层关键字边界恢复 | 人类在编辑中途即可获得准确补全与局部红线；AI/代理在增量编辑与诊断反馈闭环中获得稳定 AST 前缀；LSP 维持 0-panic 字节无损往返且不污染后续合法声明 |

**否决伪优雅陷阱的依据（`ADR-074` 帕累托护栏）**：
为防止局部语法糖以牺牲全局 LL(1) 可判定性、AI 约束解码稳定性或 LSP 容错能力为代价换取表层“简短”，[`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 明确否决以下伪优雅陷阱：
1. **链式比较隐式合取糖（如 `a < b < c` 自动展开为 `a < b && b < c`）**：涉及中间操作数重复求值/求值次序隐含语义，且在 `<`、`!=`、`==` 混用时产生传递性直觉冲突，故强制非结合比较并要求显式 `&&` 连接。
2. **隐式多出口早退与无界隐式错误转换**：任意非局部隐式控制流跳转破坏控制流可追踪性（早退唯一经 `check` / `?` 显式表达）；与此同时，纯值或可推导内部路径上的冗余 `Outcome`/`Ok(...)` 机械包装由纯意图目标函数 `lex-min(V1=0, J2)` 自动消去，避免在无恢复歧义的内部代码中强迫人类书写机械包装样板。
3. **可选链 `?.` 与空值合并 `??` 糖**：诱导静默空值穿透并模糊边界错误责任，违背 Gift 显式 `match` / `check` / `?` 传播的容错哲学。
4. **尾随闭包、无括号函数调用与缩进敏感代码块（`:`）**：直接引入 LL(1) 预测冲突，破坏 `FE-01` `{ ... }` 块独占正交性与 `FE-02` 无分号确定性续行，并显著恶化 LSP 残缺输入的局部恢复精度。
5. **新增全局关键字或任意自定义中缀运算符重载**：打破 P-1 零重载 22 关键字自举拐点与固定 Pratt 优先级表，推高词法–句法熵并降低人类快速扫读与 LLM 首遍生成准确率。

**诚实实现边界说明（4 阶段闭环研发管线视角）**：本规范已完成 Stage 1 与 P-1 零重载 22 关键字自举拐点（`16+4+2`）、8 项 Class A 修复及 [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 6 项三方双赢优化的规范冻结；Layer 0 机器契约（[grammar.ebnf](./ref/grammar.ebnf)、[tokens.json](./ref/tokens.json)）、Stage 3 前端解析器（`type`/`fn` 零重载、`SH-11` 严格 `LValue` 复合路径写、`SH-16` 构造即正确门禁、`Vault(..base, f: v)` 更新及 `ADR-074` 6 项语法与 CST 恢复节点）及 Stage 4 自动指标快照（[SSOT_METRICS_SNAPSHOT.md](../generated/SSOT_METRICS_SNAPSHOT.md)）的端到端活体断言须待本地执行验证复测确认。

## 7. 22 关键字全称商划分表（`Gift68` Universal Quotient Partition）

依据 [`00_CONSTITUTION_AND_NUMBERS.md`](./00_CONSTITUTION_AND_NUMBERS.md) §1.2 确立的 **`Rust-0` 五零词源与三区 Rust 2024 目标层级**（`Zone A = Rust-0`、`Zone B = Safe Std/Async Rust 2024`、`Zone C = Full Host Rust 2024 + FFI`），以及 [`Gift68_TargetDerivedSyntaxQuotient.lean`](../../proofs/lean4/Gift/Frontend/Gift68_TargetDerivedSyntaxQuotient.lean) 形式化的全称商判据（Universal `Quotient` Criterion，`eliminable_iff_in_kernel`：一项表层语法构件可无损消去，当且仅当其落入观测等价核 $\ker(\text{obsBehavior})$ 且条件熵 $H(x \mid \text{AST}, \partial) = 0$，即属于可由目标契约确定性派生的机械税），Gift 表层的全部 **22 个关键字（16 全局 + 4 上下文 + 2 循环作用域）** 严格划分为以下两个互斥集合，且**可派生机械税关键字余额严格为 `0`**：

- **集合 A · 不可约 `ObsQuotient` / Rice 语义基（15 个：12 全局 + 3 上下文）**：不落入 $\ker(\text{obsBehavior})$（`eliminable_iff_in_kernel = false`），直接对应 `Gift68` 六维 `SelectiveControlCoord`（`domainType`、`effectRow`、`failureChannel`、`declarativeSpec`、`stateTransition`、`zoneBoundary`）或 `Gift41`/`Gift61` 停机与 Rice 不可判定边界，删除任一项都将导致严格的可观测语义损失；
- **集合 B · 联合 `O1..O8` LL(1) / 人机 / LLM 消歧保留词（7 个：4 全局 + 1 上下文 + 2 循环作用域）**：在纯语义编码层面原则上可脱糖归约至集合 A，但经 `Gift60`、[`ADR-067`](../adr/ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md)、[`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 联合目标向量 `O1..O8` 证明，保留该 7 词是维持 0 冲突 LL(1)（`O3`）、严格 MDL 拐点（`O2`）与人机/LLM 零认知翻转（`O1`）的最小必要消歧集；
- **集合 C · 目标可派生机械税关键字（0 个）**：依据纯意图目标函数原则（`lex-min(V1=0, J2)`），`Gift68` 的全部机械税——位宽打包（`u8..i128`）、生命周期 `'a`、借用模式 `&`/`&mut`、`async`/`await` 染色、`turbofish` `::<T>`、自动 Trait 约束、栈帧布局、线缆标签与证明脚手架，以及可推导的内部 `Param`/`Field`/`TypeFieldDecl` `: Type`/`: Int` 标注与冗余 `Outcome`/`Ok(...)` 包装——和 9 项冗余关键字（`pub`/`let`/`var`/`if`/`while`/`decreases`/`with_lease`/`return`/`as`）均已彻底移出人类必填语法，显式领域/量纲类型仅在内部可选、在外部 `port`（Zone C / FFI）边界强制。

| # | 关键字 | 词法层级 | 商划分归属 | `eliminable_iff_in_kernel` 判定依据与 `SelectiveControlCoord` / `O1..O8` 角色 |
| :-: | :--- | :--- | :--- | :--- |
| 1 | `type` | 全局（1/16） | **不可约 `ObsQuotient` 基** | `domainType` + `stateTransition`：独占记录、和类型 ADT 与有状态实体声明（P-1 零重载），界定数据结构与状态空间形态 |
| 2 | `fn` | 全局（2/16） | **不可约 `ObsQuotient` 基** | `domainType` + `effectRow`：独占顶层函数、实体方法与 `port` 操作签名，承载可执行映射与效应行边界 |
| 3 | `port` | 全局（3/16） | **不可约 `ObsQuotient` 基** | `zoneBoundary` + `effectRow`：声明 Zone C 外部世界能力与 FFI 防火墙接口，将非可信宿主效应与 `Rust-0` 核物理隔离 |
| 4 | `unit` | 全局（4/16） | **不可约 `ObsQuotient` 基** | `domainType`：声明编译期可消去的物理量纲（$\mathbb{Z}^k$）与 ISO-4217 货币维度，静态阻断跨量纲混算错误 |
| 5 | `bind` | 全局（5/16） | **联合 `O1..O8` 消歧保留** | `O2`/`O3` LL(1) 消歧：统一引导顶层显式无通配导入与局部不可变绑定，在零 `import`/`let`/`as` 下保持 $k=1$ 无歧义解析 |
| 6 | `always` | 全局（6/16） | **不可约 `ObsQuotient` / Rice 基** | `declarativeSpec`：单状态全局不变式；由 Rice 定理，非平凡状态谓词无法从实现代码自动判定，须由人类显式宣告 |
| 7 | `keep` | 全局（7/16） | **不可约 `ObsQuotient` / Rice 基** | `declarativeSpec` + `stateTransition`：双状态守恒与帧不变式（`old(...)`），刻画跨状态迁移守恒律，无法由编译器自动合成 |
| 8 | `never` | 全局（8/16） | **联合 `O1..O8` 消歧保留** | `O1`/`O2` 人机/LLM 消歧（`ADR-067` `P-3`）：语义可脱糖为 `always !(P)`，保留为直接禁令不变式以消除德摩根取反认知失误 |
| 9 | `when` | 全局（9/16） | **不可约 `ObsQuotient` 基** | `stateTransition`：条件控制流分支与 `match` 守卫，区分两条不可合并的可观测执行路径 |
| 10 | `else` | 全局（10/16） | **联合 `O1..O8` 消歧保留** | `O3` LL(1) 消歧：作为 `when ... else` 与 `check ... else` 的确定性分支分隔符，消除 `FIRST/FOLLOW` 冲突并保证值级分支完备 |
| 11 | `check` | 全局（11/16） | **联合 `O1..O8` 消歧保留** | `O1`/`O2`/`O3` 消歧：语义可脱糖为 `when !(c) { diverge }`，强制 `else` 分支为 `Never` $\bot$（含 `.Variant` 简写），消除深层嵌套与 `return` |
| 12 | `match` | 全局（12/16） | **不可约 `ObsQuotient` 基** | `domainType` + `failureChannel`：和类型 ADT 与四态 `Outcome<T, E>` 的完备模式解构，承担可观测分支完备性基 |
| 13 | `for` | 全局（13/16） | **不可约 `ObsQuotient` 基** | `stateTransition`：Zone A 全停机约束下的唯一有界迭代原语，统一集合遍历与良基秩条件循环 |
| 14 | `decide` | 全局（14/16） | **不可约 `ObsQuotient` / 诚实停机基** | `declarativeSpec` + `failureChannel`：表达式级未决类型化空洞 `decide("reason")`，显式升级外部主权并驱动四级证据格单调降级 |
| 15 | `true` | 全局（15/16） | **不可约 `ObsQuotient` 基** | `domainType`：布尔真值原子字面量，与 `false` 构成最小二元可观测真值基 |
| 16 | `false` | 全局（16/16） | **不可约 `ObsQuotient` 基** | `domainType`：布尔假值原子字面量，与 `true` 构成最小二元可观测真值基 |
| 17 | `in` | 上下文（1/4） | **联合 `O1..O8` 消歧保留** | `O3` LL(1) 消歧：仅在 `for pat in xs` 头上下文生效，以 $k=1$ 零冲突区分集合遍历与良基循环 `for cond by rank`，不占全局标识符空间 |
| 18 | `by` | 上下文（2/4） | **不可约 `ObsQuotient` / Rice 基** | `declarativeSpec`：引导 `for cond by rank` 良基终止秩与 `always/keep/never ... by Path` 证明策略；停机秩受停机问题制约无法普遍自动合成 |
| 19 | `within` | 上下文（3/4） | **不可约 `ObsQuotient` 基** | `failureChannel` + `zoneBoundary`：声明截止时长或燃料预算域，静态返回四态恢复格 `Outcome<T, E>`，决定超时/取消可观测语义 |
| 20 | `round` | 上下文（4/4） | **不可约 `ObsQuotient` 基** | `domainType`：显式锁定确定性十进制舍入模式（`HalfEven`/`Floor`/`Ceil`/`Trunc`，见 `TRAP-6`），不同模式产生严格不同的数值观测结果 |
| 21 | `break` | 循环作用域（1/2） | **联合 `O1..O8` 消歧保留** | `O1`/`O2` 有界循环早退消歧（`SH-15`）：类型为 `Never` $\bot$，仅限 `for` 体内；以更低 MDL 表达队列/BFS 早停而无需引入无界 `while` |
| 22 | `continue` | 循环作用域（2/2） | **联合 `O1..O8` 消歧保留** | `O1`/`O2` 有界循环步进消歧（`SH-15`）：类型为 `Never` $\bot$，仅限 `for` 体内；消除循环体深层条件嵌套并维持扁平结构化控制流 |

> **商划分收口核验**：`15`（不可约 `ObsQuotient` / Rice 基）+ `7`（联合 `O1..O8` LL(1)/人机/LLM 消歧保留）+ `0`（可派生机械税）= **`22` 关键字（`16 + 4 + 2`）**，与 [`tokens.json`](./ref/tokens.json) 及 [`Gift68_TargetDerivedSyntaxQuotient.lean`](../../proofs/lean4/Gift/Frontend/Gift68_TargetDerivedSyntaxQuotient.lean) 的零机械税全称最优定理完全一致。

## 知识图谱关联边
- `[depends_on]` $\to$ [SPEC-M1 词法物理层](./M1_LEXER_PHYSICAL.md)
- `[refines]` $\to$ [grammar.ebnf 机器可读文法](./ref/grammar.ebnf)
- `[refines]` $\to$ [tokens.json 词法记号真源](./ref/tokens.json)
- `[refines]` $\to$ [ADR-056 FE-01 构造与块正交分离](../adr/ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md)
- `[refines]` $\to$ [ADR-063 16格与纯值唯一跃迁](../adr/ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md)
- `[realizes]` $\to$ [ADR-072 外科手术式自举与全局帕累托](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)
- `[realizes]` $\to$ [ADR-074 全局语法精炼与人/AI/LSP三方帕累托](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)
- `[references]` $\to$ [SSOT_METRICS_SNAPSHOT.md 实测指标快照](../generated/SSOT_METRICS_SNAPSHOT.md)
- `[references]` $\to$ [docs/adr/superseded/ 取代裁决归档](../adr/superseded/)
- `[proves]` $\to$ `proofs/lean4/Gift/Frontend/Gift51_FinalFrontendSyntaxProof.lean`
- `[proves]` $\to$ [`Gift68_TargetDerivedSyntaxQuotient.lean`](../../proofs/lean4/Gift/Frontend/Gift68_TargetDerivedSyntaxQuotient.lean)
- `[refines]` $\to$ `crates/gift-v1-frontend/src/frontend/unified_cst.rs`
- `[refines]` $\to$ `crates/gift-v1-frontend/src/fuzzers/final_paradigm_checker.rs`
