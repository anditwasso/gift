---
id: ADR-071
status: frozen
cell: I1..I5->O1..O4/LL1-Closure
discipline: PL/Surface-Grammar-Orthogonality
axis: Minimal-Orthogonal-Surface-16Cell-Closure
---

# ADR-071：极简正交表层文法、零语义重载契约与 16 单元闭环锁定

- **状态**：`已采纳（Accepted & Frozen）`
- **日期**：2026-11-27
- **裁决范围**：[`docs/spec/ref/grammar.ebnf`](../spec/ref/grammar.ebnf)、[`scripts/check_ll1_grammar.py`](../../scripts/check_ll1_grammar.py)、[`docs/spec/M2_SYNTAX_CST_FMT.md`](../spec/M2_SYNTAX_CST_FMT.md)、[`docs/spec/M3_SCOPE_MODULE_EDITION.md`](../spec/M3_SCOPE_MODULE_EDITION.md)、[`docs/spec/M4_SEMANTICS_TYPES_PROOFS.md`](../spec/M4_SEMANTICS_TYPES_PROOFS.md)
- **前序承接**：[`ADR-056`](./ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md)、[`ADR-057`](./ADR-057_FE02_DETERMINISTIC_THREE_LAW_CONTINUATION.md)、[`ADR-058`](./ADR-058_FE03_LEXICAL_ZERO_SHADOW_ENTITY_LOCALITY.md)、[`ADR-063`](./ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md)、[`ADR-067`](./ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md)、[`ADR-068`](./ADR-068_SINGLE_SURFACE_NO_LEGACY.md)、[`ADR-070`](./ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md)

## 1. 背景与问题陈述

在历史实现文法中，表层产生式同时存在三类结构性缺陷，阻碍了前端语法树、类型检查器与 16 单元证明矩阵（`G-01..G-20`）之间的机械一致性：

1. **关键字与定界符语义重载**：`decide` 曾同时承担顶层函数声明与未决类型洞（typed hole）职责；`when` 既用于条件分支又用于模式匹配守卫；局部绑定未区分不可变绑定与可变槽位，且跃迁操作符 `<-`、`+=`、`-=` 在文法层面允许作用于任意表达式左侧，而非在句法层严格限定于左值（`LValue`）。
2. **代数数据类型与作用域设施缺失**：此前文法缺少和类型（`|`）、泛型参数 `<T>`、记录字段默认值、元组 `(A, B)`、路径表达式 `Path ::= Ident ('.' Ident)*`、后缀 `?` 传播、显式递减度量的 `while ... decreases ...` 循环以及线性租约作用域 `with_lease`。
3. **非闭合与 LL(1) 冲突隐患**：早期 EBNF 存在未定义非终结符（如 `ListTail`、`MapTail`）、可选分号 `';'?` 冗余以及朴素尾随逗号 `(Item (',' Item)* ','?)?` 引入的 `FIRST/FOLLOW` 冲突，无法通过机械 LL(1) 验证器闭环检验。

为落实 `ADR-063` 与 `ADR-068` 确立的单一表层原则，本裁决将 Gift 表层文法收束为极简、完全正交且经机械验证的 **0 未定义非终结符、0 不可达规则、0 冲突 LL(1)** 闭环文法。

## 2. 顶层六正交原语（Top-Level Orthogonal Basis）

所有顶层声明均可选前置 `pub` 导出修饰符，其核心声明空间严格收束为以下 **6 个正交关键字**（`FIRST` 集合两两互斥）：

| 顶层关键字 | 语法载体 | 核心职责与正交边界 |
| :--- | :--- | :--- |
| `type` | `TypeDecl` | 定义具名记录（`type Vault<T>(balance: Int = 0)`）、和类型（`type Result<T, E> = Ok(T) \| Err(E)`）、泛型参数 `<T>` 与字段默认值；采用圆括号载荷以保持 `{}` 严格归属代码块。 |
| `entity` | `EntityDecl` | 定义有状态领域容器，封装状态字段（圆括号参数或容器内 `var` 声明）、`always`/`keep` 不变式块、`_private` 私有辅助函数与公开/私有方法。 |
| `fn` | `FnDecl` | 定义纯函数与带效应行（`! Eff1, Eff2`）、泛型参数 `<T>`、返回类型 `-> Type` 及 `within Expr` 时延/预算约束的效应函数。 |
| `port` | `PortDecl` | 声明外部效应或 FFI 接口边界（支持多方法 `{ fn ... }` 接口块及单签名形态），作为跨区域契约防火墙的句法锚点。 |
| `unit` | `UnitDecl` | 声明物理量纲或货币单位（基础量纲 `unit USD` 与派生量纲 `unit Velocity = Meter / Second`）。 |
| `use` | `UseDecl` | 声明显式、无通配符（禁止 `*`）的模块导入及 `pub use` 重导出，支持单路径别名（`as`）与显式花括号分组导入。 |

## 3. 零语义重载与 LL(1) 句法契约

本裁决强制执行以下句法正交约束，全部约束已直接编码于 [`docs/spec/ref/grammar.ebnf`](../spec/ref/grammar.ebnf) 中：

1. **控制流与表达式零重载**：
   - `decide("reason")` **仅**作为表达式层的未决类型洞（`DecideHole`），彻底退出顶层声明位。
   - `if` / `else` 专用于条件分支：值级 `IfExpr` 强制携带 `else` 分支（确保表达式求值完备并消除与 `check ... else` 之间的 `'else'` `FIRST/FOLLOW` 冲突），语句级 `IfStmt` 允许省略 `else` 分支。
   - `when` **仅**作为 `match` 分支守卫（`Pattern ('when' Expr)? '=>' (Block | Expr)`），不再承担 `if` 职责。
   - `check cond else { ... }` 专用于扁平早退守卫（`CheckStmt`）。
2. **绑定、可变性与 `LValue` 句法限定**：
   - `let Pattern (':' Type)? '=' Expr` 声明不可变局部绑定；`var Ident (':' Type)? '=' Expr` 声明可变局部槽位，两者均支持可选类型标注 `':' Type`。
   - 状态跃迁操作符 `<-`、`+=`、`-=` 通过左提取规则 `LValueOrCallTail` / `LValueOrExprTail` 在上下文无关文法层严格限定于左值路径（`Ident ('.' Ident | '[' Expr ']')*`），调用表达式、后缀 `?` 与算术表达式在句法层即被拒绝作为赋值左端。
3. **定界符严格正交与记录更新**：
   - `{ ... }` 100% 保留为块结构（及 `use` 分组、`entity`/`port`/`match` 成员体）；记录函数式更新统一采用 `Vault(..base, f: v)`（`Arg ::= '..' Expr | Expr (':' Expr)?`），列表与映射字面量统一采用 `[...]` 与 `[:]`。
4. **线性租约、有界迭代与预算域**：
   - `with_lease Ident '=' Expr Block` 承载词法作用域内的精确一次（exact-once）线性租约语义。
   - `while Expr 'decreases' Expr Block` 强制显式终止性递减度量；`for Pattern 'in' Expr Block` 支持完整模式解构迭代。
   - `within Expr Block` 作为独立受限预算/时延作用域表达式。
5. **类型、模式与终止符规范**：
   - 支持后缀 `?` 错误传播、`|` 和类型与或模式、元组 `(A, B)`（类型、模式与表达式三处一致）、限定路径 `Path ::= Ident ('.' Ident)*`（类型与模式一致）。
   - 文法中**完全禁止 `;` 语句终止符**，采用显式 `'Newline'` 分隔语句与顶层项；所有逗号分隔列表均采用右提取形态（`List -> Item ListTail`, `ListTail -> (',' ListMore)?`, `ListMore -> List?`），在支持可选尾随逗号的同时严格保持 0 LL(1) 冲突。

## 4. 机械验证与 16 单元闭环对齐

1. **机械 LL(1) 检验门禁**：新增纯 Python 零外部依赖分析器 [`scripts/check_ll1_grammar.py`](../../scripts/check_ll1_grammar.py)，直接解析 [`docs/spec/ref/grammar.ebnf`](../spec/ref/grammar.ebnf)，以不动点算法计算全部产生式及子表达式的 `NULLABLE`、`FIRST` 与 `FOLLOW` 集合，并强制断言：
   - 未定义非终结符数量 = `0`；
   - 自起始符号 `Program` 不可达规则数量 = `0`；
   - 禁用终结符 `';'` 出现次数 = `0`；
   - LL(1) `FIRST/FIRST` 与 `FIRST/FOLLOW` 冲突数量 = `0`。
2. **16 单元证明闭环映射**：
   - **唯一性（Uniqueness）**：0 冲突 LL(1) 产生式与单一 `Newline` 分隔规则保证了词法流到 CST 的唯一确定性解析。
   - **保真性（Fidelity）**：`let`/`var` 分离、`LValue` 句法限定与 `with_lease` 作用域将所有权与线性契约直接锚定于 CST 节点，消除下游语义降级歧义。
   - **完备性（Completeness）**：6 顶层原语与 `type` 和类型/记录、元组、`while ... decreases` 覆盖自举核验器与领域契约的全部表达需求，且 `decide("reason")` 显式保留受控未决槽位。
   - **最优性（Optimality）**：消除历史文法中的双重模式与关键字重载，以最小正交语法面支撑 `SPEC-M2` 至 `SPEC-M4` 的机械一致性。

## 5. 知识图谱关联边（Knowledge Graph Edges）

- `[supersedes]` $\to$ [`ADR-063`](./ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md)（表层文法产生式部分，继承其 16 单元闭环公理）
- `[refines]` $\to$ [`docs/spec/M2_SYNTAX_CST_FMT.md`](../spec/M2_SYNTAX_CST_FMT.md)
- `[governs]` $\to$ [`docs/spec/ref/grammar.ebnf`](../spec/ref/grammar.ebnf)
- `[verified_by]` $\to$ [`scripts/check_ll1_grammar.py`](../../scripts/check_ll1_grammar.py)
