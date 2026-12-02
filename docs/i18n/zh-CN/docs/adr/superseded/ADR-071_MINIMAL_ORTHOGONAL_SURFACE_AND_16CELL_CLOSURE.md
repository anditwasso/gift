> **语言**: [English](../../../../../adr/superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md) | **简体中文**

---
id: ADR-071
status: partially-superseded
superseded_by: ADR-072, ADR-074 (Class B keyword expansion only; all 8 Class A LL(1)/soundness fixes retained)
cell: I1..I5->O1..O4/LL1-Closure
discipline: PL/Surface-Grammar-Orthogonality
axis: Minimal-Orthogonal-Surface-16Cell-Closure
---

# ADR-071：极简正交表层文法、零语义重载契约与 16 单元闭环锁定

> **状态修订说明（2026-11-27）**：[`ADR-072`](../ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-074`](../ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 已正式**取代本裁决的 Class B 词汇扩张部分**（28 全局保留关键字及 6 顶层关键字扩张），将表层词表收束为与活体 Rust 前端 100% 对齐的外科手术式自举表层 `16+4+2=22`；同时**完整保留本裁决的全部 8 项 Class A LL(1) 闭环与健全性修复**（零 `;` / 零 `/*` 与 `FE-02` 4 律续行、严格 ASCII 标识符与单前导 `_` 私有、`{ ... }` 100% 块独占与 `Type(..base, f: v)` 更新、严格 `LValue` 句法限定、0 冲突闭合 LL(1) 文法、`DecLit`/`SciLit`/`min` vs SI `m` 与闭合定界符锚定去缩进、`Outcome<T, E>` 与证据格交运算 $\sqcap$，以及 `SH-1`–`SH-20` 自举健全性闭环）。

- **状态**：`部分取代（Partially Superseded by ADR-072 / ADR-074：保留 Class A 8 项 LL(1)/健全性修复，取代 Class B 28 词扩张）`
- **日期**：2026-11-27
- **裁决范围**：[`docs/spec/ref/grammar.ebnf`](../../archive/README.md#v01-corpus-disposition)、[`scripts/check_ll1_grammar.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ll1_grammar.py)、[`docs/spec/M2_SYNTAX_CST_FMT.md`](../../archive/README.md#v01-corpus-disposition)、[`docs/spec/M3_SCOPE_MODULE_EDITION.md`](../../archive/README.md#v01-corpus-disposition)、[`docs/spec/M4_SEMANTICS_TYPES_PROOFS.md`](../../archive/README.md#v01-corpus-disposition)、[`proofs/lean4/Gift.lean`](../../../../../../proofs/lean4/Gift.lean)
- **前序承接**：[`ADR-056`](../ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md)、[`ADR-057`](../ADR-057_FE02_DETERMINISTIC_THREE_LAW_CONTINUATION.md)、[`ADR-058`](../ADR-058_FE03_LEXICAL_ZERO_SHADOW_ENTITY_LOCALITY.md)、[`ADR-063`](../ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md)、[`ADR-067`](../ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md)、[`ADR-068`](ADR-068_SINGLE_SURFACE_NO_LEGACY.md)、[`ADR-070`](../ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md)
- **后续取代**：[`ADR-072`](../ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)、[`ADR-074`](../ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)

## 1. 背景与问题陈述

在历史实现文法中，表层产生式同时存在三类结构性缺陷，阻碍了前端语法树、类型检查器与 16 单元证明矩阵（`G-01..G-20`）之间的机械一致性：

1. **关键字与定界符语义重载**：`decide` 曾同时承担顶层函数声明与未决类型洞（typed hole）职责；`when` 既用于条件分支又用于模式匹配守卫；局部绑定未区分不可变绑定与可变槽位，且跃迁操作符 `<-`、`+=`、`-=` 在文法层面允许作用于任意表达式左侧，而非在句法层严格限定于左值（`LValue`）。
2. **代数数据类型与作用域设施缺失**：此前文法缺少和类型（`|`）、泛型参数 `<T>`、记录字段默认值、元组 `(A, B)`、路径表达式 `Path ::= Ident ('.' Ident)*`、后缀 `?` 传播、显式递减度量的 `while ... decreases ...` 循环以及线性租约作用域 `with_lease`。
3. **非闭合与 LL(1) 冲突隐患**：早期 EBNF 存在未定义非终结符（如 `ListTail`、`MapTail`）、可选分号 `';'?` 冗余以及朴素尾随逗号 `(Item (',' Item)* ','?)?` 引入的 `FIRST/FOLLOW` 冲突，无法通过机械 LL(1) 验证器闭环检验。

为落实 `ADR-063` 与 `ADR-068` 确立的单一表层原则，本裁决将 Gift 表层文法收束为极简、完全正交且经机械验证的 **0 未定义非终结符、0 不可达规则、0 冲突 LL(1)** 闭环文法。

## 2. 顶层六正交原语（Top-Level Orthogonal Basis）

> 注：本节 Class B 顶层关键字扩张已由 [`ADR-072`](../ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) §1–§2 与 [`ADR-074`](../ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 取代并收束为外科手术式 `16+4+2=22`；保留下表作为历史裁决记录。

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

本裁决确立以下句法正交与 Class A 闭环约束（其中 Class B 关键字扩张部分由 [`ADR-072`](../ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 取代，8 项 Class A LL(1) 与健全性修复持续生效）：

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

1. **机械 LL(1) 检验门禁**：新增纯 Python 零外部依赖分析器 [`scripts/check_ll1_grammar.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ll1_grammar.py)，直接解析 [`docs/spec/ref/grammar.ebnf`](../../archive/README.md#v01-corpus-disposition)，以不动点算法计算全部产生式及子表达式的 `NULLABLE`、`FIRST` 与 `FOLLOW` 集合，并强制断言：
   - 未定义非终结符数量 = `0`；
   - 自起始符号 `Program` 不可达规则数量 = `0`；
   - 禁用终结符 `';'` 出现次数 = `0`；
   - LL(1) `FIRST/FIRST` 与 `FIRST/FOLLOW` 冲突数量 = `0`。
2. **16 单元证明闭环映射**：
   - **唯一性（Uniqueness）**：0 冲突 LL(1) 产生式与单一 `Newline` 分隔规则保证了词法流到 CST 的唯一确定性解析。
   - **保真性（Fidelity）**：`LValue` 句法限定与线性租约契约将所有权与状态跃迁直接锚定于 CST 节点，消除下游语义降级歧义。
   - **完备性（Completeness）**：积/和类型、元组、有界循环与 `decide("reason")` 覆盖自举核验器与领域契约的全部表达需求。
   - **最优性（Optimality）**：消除历史文法中的双重模式与关键字重载，其 Class A 成果由 [`ADR-072`](../ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 纳入外科手术式 `14+3+2` 严格 MDL 前沿。

## 5. 帕累托前沿与 16 单元全链形式化证明映射（`Gift59`–`Gift64`）

为将 [`ADR-067`](../ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md) 确立的帕累托权衡拐点（`P-1`–`P-10`）与 [`PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](../../archive/README.md#v01-corpus-disposition) 定义的 4 跳 × 4 公理证明矩阵（`G-01`–`G-20`）统一纳入机械化证明基线，Lean 4 形式化证明库扩展至 **64 个模块（`Gift01`–`Gift64`）**。其中 `Gift59`–`Gift64` 构成帕累托最优与 16 单元全链形式化闭环专章，后续由 [`ADR-072`](../ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) §4 将其从有限样本比较性检验升级为 8 轴 `O1..O8` 无限空间全称不可能性下界证明体系：

| Lean 4 模块 | 证明域与核心命题 | 覆盖 16 单元 / 元目标 | 对接规范与帕累托拐点 |
| :--- | :--- | :--- | :--- |
| **`Gift59_ParetoOptimalityFoundations`** | **多目标帕累托支配关系基础与全局前沿最优性**：形式化多目标支配偏序、非支配前沿判定准则与有限样本比较性非支配校验，对接 `ADR-072` 8 轴 `O1..O8` 全称前沿。 | `G-04`、`G-20` | [`ADR-067`](../ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md) `P-1`–`P-10`、[`ADR-072`](../ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)、`SPEC-CONST-00` |
| **`Gift60_Hop1_SurfaceSyntaxParetoAndFullChain`** | **Hop 1 表层语法帕累托最优性与全链保义保持**：形式化 0 冲突 LL(1) 唯一解析、展开保真与正交基不可约性，证明第 1 跳（$I \to S$）的四公理闭环。 | `G-01`、`G-02`、`G-03`、`G-04` | `ADR-071` §3、`ADR-072` §2、`SPEC-M1`/`SPEC-M2`、`P-1`/`P-5` |
| **`Gift61_Hop2_StaticSemanticsParetoAndFullChain`** | **Hop 2 静态语义（类型、效应与所有权）帕累托最优性与全链保持**：证明第 2 跳（$S \to T$）两相静态推导可判定终止、证据格交运算 $\sqcap$ 反空洞与 `QF_NIA` 诚实拒止边界。 | `G-05`、`G-06`、`G-07`、`G-08` | `SPEC-M3`/`SPEC-M4`、`ADR-060`、`P-9` |
| **`Gift62_Hop3_LoweringDistributedParetoAndFullChain`** | **Hop 3 降级与分布式语义帕累托最优性及全链保持**：形式化第 3 跳（$T \to C$）规范线缆单射、`Outcome4` 重试安全、崩溃检查点双模拟与精确一次租约清理。 | `G-09`、`G-10`、`G-11`、`G-12` | `SPEC-M4`/`SPEC-M6`、`P-10` |
| **`Gift63_Hop4_MachineWall2ParetoAndFullChain`** | **Hop 4 机器执行与 Wall 2 证明内核帕累托最优性及全链保持**：形式化第 4 跳（$C \to M$）逐比特 DST、零 `unsafe` 内存安全、16 KiB 静态栈红线与统一 Wall 2 独立复验健全性。 | `G-13`、`G-14`、`G-15`、`G-16`、`G-19` | `SPEC-M6`/`SPEC-M7`/`SPEC-M8`、`SPEC-CONST-00` §1.4 |
| **`Gift64_Grand16CellAndParetoMasterTheorem`** | **16 单元四跳全链融合与全局帕累托前沿主定理（`grand_16cell_full_chain_and_pareto_master`）**：将 `Gift59`–`Gift63` 复合为端到端 16 单元与帕累托总定理，完成 64 模块形式化闭环。 | `G-17`、`G-18`、`G-19`、`G-20` | `SPEC-CONST-00`、`SPEC-M8` |

**诚实校验边界**：`Gift01`–`Gift64` 统一受控于 `proofs/lean4/` Lake 工程配置（`autoImplicit = false`、`warningAsError = true`）与 `0 sorry / 0 custom axiom` 门禁约束；在无编译器调用的静态文档更新周期内，实机内核类型检查与逐模块定理计数以本地执行 `lake build` 及 [`scripts/verify_lean_zero_sorry.sh`](../../../../../../scripts/check_star11_dag.py) 的实测输出为准。

## 6. 知识图谱关联边（Knowledge Graph Edges）

- `[superseded_in_part_by]` $\to$ [`ADR-072`](../ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)、[`ADR-074`](../ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)（取代 Class B 28 词扩张并收束至 `16+4+2=22` 词；完整保留 Class A 8 项 LL(1) 与健全性修复）
- `[supersedes]` $\to$ [`ADR-063`](../ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md)（表层文法产生式部分，继承其 16 单元闭环公理）
- `[refines]` $\to$ [`ADR-067`](../ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md)（将帕累托拐点 `P-1`–`P-10` 映射至 `Gift59`–`Gift64` 形式化闭环）
- `[refines]` $\to$ [`docs/spec/M2_SYNTAX_CST_FMT.md`](../../archive/README.md#v01-corpus-disposition)
- `[refines]` $\to$ [`docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](../../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/spec/ref/grammar.ebnf`](../../archive/README.md#v01-corpus-disposition)
- `[verified_by]` $\to$ [`scripts/check_ll1_grammar.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ll1_grammar.py)
- `[verified_by]` $\to$ [`proofs/lean4/Gift.lean`](../../../../../../proofs/lean4/Gift.lean)
