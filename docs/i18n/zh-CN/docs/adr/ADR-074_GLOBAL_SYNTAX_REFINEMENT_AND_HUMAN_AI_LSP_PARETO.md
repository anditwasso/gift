> **语言**: [English](../../../../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) | **简体中文**

---
id: ADR-074
status: accepted
date: 2026-11-27
generation: "Gen 6"
spec_domain: "Global-Syntax-Refinement/Human-AI-LSP-Pareto/Ecosystem-Migration-Boundaries"
cell: I1..I5->O1..O4/Global-Syntax-Refinement-And-Ecosystem-Locks
discipline: PL/Compiler-Frontend/Systems-Engineering/Ecosystem-Architecture
axis: LL1-Grammar-Audit-Tripartite-Pareto-Zero-Registry-Strangler-Outcome4
supersedes: []
superseded_by: []
depends_on:
  - ADR-056
  - ADR-057
  - ADR-063
  - ADR-065
  - ADR-067
  - ADR-072
  - ADR-073
---

# ADR-074：全域语法精炼、人/AI/LSP 三方严格帕雷托化简、伪优雅陷阱台账与全球生态迁移硬边界

- **状态**：`已采纳（Accepted）`
- **日期**：2026-11-27
- **裁决范围**：[`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../archive/README.md#v01-corpus-disposition)、[`docs/spec/M1_LEXER_PHYSICAL.md`](../archive/README.md#v01-corpus-disposition)、[`docs/spec/M2_SYNTAX_CST_FMT.md`](../archive/README.md#v01-corpus-disposition)、[`docs/spec/M3_SCOPE_MODULE_EDITION.md`](../archive/README.md#v01-corpus-disposition)、[`docs/spec/M4_SEMANTICS_TYPES_PROOFS.md`](../archive/README.md#v01-corpus-disposition)、[`docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md`](../archive/README.md#v01-corpus-disposition)、[`docs/spec/ref/grammar.ebnf`](../archive/README.md#v01-corpus-disposition)、[`docs/spec/ref/tokens.json`](../archive/README.md#v01-corpus-disposition)、[`docs/spec/ref/stdlib.sig`](../archive/README.md#v01-corpus-disposition)、[`docs/architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../archive/README.md#v01-corpus-disposition)、[`docs/architecture/WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md`](../archive/README.md#v01-corpus-disposition)
- **前序承接关系**：直接承接 [`ADR-073`](ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)（词典序约束多目标帕累托统一理论与双半圆证伪闭环）、[`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)（P-1 零重载 22 关键字 `16 + 4 + 2` 自举拐点）、[`ADR-067`](ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md)（语法帕累托拐点与 `P-1`/`P-3` 原则）、[`ADR-065`](ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md)（Zone A/B/C 三区隔离边界）、[`ADR-056`](ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md)（`FE-01` 构造与块正交律）与 [`ADR-057`](ADR-057_FE02_DETERMINISTIC_THREE_LAW_CONTINUATION.md)（`FE-02` 确定性无分号续行律）

在 [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 锁定 P-1 零重载 22 关键字自举拐点、[`ADR-073`](ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) 确立词典序约束多目标帕累托理论（$\operatorname{lex-min}(V_1(L), \mathbf{J}_2(L))$）与双半圆证伪闭环之后，本裁决面向全域语法一致性、人机协同开发效率及大规模生态迁移落地，正式固化四组架构与语法锁定：（1）10 维全语法审计检出的 3 处文法缺陷修复；（2）满足“人 + AI + 实时 LSP 联想”三方严格帕雷托双赢的 6 项表层与标准库化简；（3）7 项明确否决的伪优雅陷阱台账；（4）全球生态装配、存量工程迁移与跨边界四态 `Outcome` 硬边界。

## 1. 基于 10 维全语法审计的 3 处文法缺陷修复

在保持 `ADR-072` P-1 零重载 `16 + 4 + 2 = 22` 关键字预算与 0 冲突 LL(1) $k=1$ 硬约束（Priority-1，$V_1(L) = 0$）的前提下，对 [`M1_LEXER_PHYSICAL.md`](../archive/README.md#v01-corpus-disposition)、[`M2_SYNTAX_CST_FMT.md`](../archive/README.md#v01-corpus-disposition)、[`tokens.json`](../archive/README.md#v01-corpus-disposition) 与 [`grammar.ebnf`](../archive/README.md#v01-corpus-disposition) 执行 10 维全语法审计（覆盖词法终结符完备性、运算符结合性与优先级、续行律耦合、不变式证明挂接、模式与集合正交性、错误恢复边界、零语义重载、MDL 描述长度、格式化幂等性与自举闭合性），检出并正式锁定以下 3 处文法缺陷修复。

### 1.1 缺陷修复 G-FIX-1：7 类字面量全链对齐

- **审计发现**：[`M1_LEXER_PHYSICAL.md`](../archive/README.md#v01-corpus-disposition) §4 已完整规范十进制整数与非十进制整数（`0x`/`0b`/`0o`）、精确十进制与科学计数法（`DecLit`/`SciLit`）、紧邻量纲字面量（`UnitLit`/`UnitSuffix`）、时长字面量（`DurationLit`）、普通/三引号/插值/原始字符串（`StrLit`/`r"..."`）、字节字面量（`b"..."`/`br"..."`）及布尔字面量（`true`/`false`）；然而 [`grammar.ebnf`](../archive/README.md#v01-corpus-disposition) 终结符产生式 `Literal` 与词法分类之间存在映射缺口，导致 `SciLit`、非十进制整数、`RawStrLit` 与 `BytesLit` 在文法终结符层缺乏显式对齐声明。
- **正式裁决**：将词法物理层、机读词表 [`tokens.json`](../archive/README.md#v01-corpus-disposition) 与封闭文法 [`grammar.ebnf`](../archive/README.md#v01-corpus-disposition) 统一锁定为**严格 7 类字面量终结符体系**，继续坚守 Zone A/B 零原始 `FloatLit`、零 `!is_dec` 绕过律、`min` 与 SI 米 `m` 严格消歧及三引号闭合定界符锚定去缩进律：

| 序号 | 规范字面量类别 | 文法终结符归口 | 覆盖词法形态与物理不变量 |
| :---: | :--- | :--- | :--- |
| 1 | **整数字面量** | `IntLit` | 十进制 `[0-9][0-9_]*` 及非十进制 `HexLit`（`0x`）、`BinLit`（`0b`）、`OctLit`（`0o`）；非十进制禁小数点与指数后缀。 |
| 2 | **精确十进制字面量** | `DecLit` | 含小数十进制（`IntLit '.' [0-9]...`）与科学计数法 `SciLit`（`[eE][+-]?[0-9][0-9_]*`）；Zone A/B 严格禁止原始 `FloatLit`。 |
| 3 | **时长字面量** | `DurationLit` | 唯一白名单后缀 `ns\|us\|ms\|s\|min\|h`；分钟固定为 `min`，禁止模糊后缀 `1d`，与 `is_dec` 共享同一校验通道。 |
| 4 | **物理量纲与货币字面量** | `UnitSuffix` | 数值零空白紧邻 `unit` 声明后缀（如 `100USD`、`10m`、`2.5km`）；单字母 `m` 独占 SI 长度单位米。 |
| 5 | **字符串字面量** | `StrLit` | 普通双引号 `"..."`、跨行三引号 `"""..."""`（闭合锚定去缩进）、插值串（`Normal ↔ Str ↔ Interp` 栈）与原始串 `r"..."`/`r#"..."#`；全量受 NFC、Stream-Safe $K \le 30$ 与零 Bidi 预检约束。 |
| 6 | **字节字面量** | `BytesLit` | `b"..."` 与原始字节串 `br"..."`/`br#"..."#`；限定严格 ASCII 可打印字节与标准转义，静态产出 `Bytes`，非 ASCII 报 `E-LEX-NON-ASCII-BYTE-LIT`。 |
| 7 | **布尔字面量** | `'true' \| 'false'` | 唯二内置布尔常量，归属全局关键字表。 |

### 1.2 缺陷修复 G-FIX-2：`|>` 管道优先级上提与比较运算符严格非结合

- **审计发现**：
  1. 既有 [`grammar.ebnf`](../archive/README.md#v01-corpus-disposition) 将管道产生式 `Pipeline ::= LogicOr ('|>' LogicOr)*` 置于最低优先级（低于 `||`、`&&`、`==`/`!=` 与 `<`/`<=`/`>`/`>=`）。由此导致 `xs |> count > 0` 被解析为 `xs |> (count > 0)`，`a |> f == b |> g` 必须包裹冗余括号，违背数据流管道作为值变换组合子的直观语义。
  2. 既有产生式 `Equality ::= Comparison (('==' | '!=') Comparison)*` 与 `Comparison ::= Range (('<' | '<=' | '>' | '>=') Range)*` 使用 `*` 闭包，语法层允许 `a < b < c` 或 `a == b == c` 解析为左结合布尔比较 `(a < b) < c`，既与数学链式不等式含义冲突，又产生误导性类型报错。
- **正式裁决**：
  1. **上提 `|>` 优先级至 `Comparison` 之上、`Range` 之下（保持左结合）**：
     ```ebnf
     Expr       ::= LogicOr ;
     LogicOr    ::= LogicAnd ('||' LogicAnd)* ;
     LogicAnd   ::= Equality ('&&' Equality)* ;
     Equality   ::= Comparison (('==' | '!=') Comparison)? ;
     Comparison ::= Pipeline (('<' | '<=' | '>' | '>=') Pipeline)? ;
     Pipeline   ::= Range ('|>' Range)* ;
     ```
     由此 `xs |> len > 0 && ys |> is_empty` 与 `a |> f == b |> g` 在零括号下确定性解析为 `((xs |> len) > 0) && (ys |> is_empty)` 与 `(a |> f) == (b |> g)`，且 `x |> f |> g` 保持左结合值流；
  2. **比较与相等运算符严格非结合**：将 `Equality` 与 `Comparison` 的后缀由 `*` 收紧为至多一次 `?`（`EqTail` / `CompTail` 同步收紧）。凡需表达区间双侧约束，**MUST** 显式写作 `0 <= i && i < n`；出现无括号连写比较（如 `a < b < c` 或 `a == b == c`）在解析阶段确定性拒绝，保持 0 LL(1) 冲突与零语义错觉。

### 1.3 缺陷修复 G-FIX-3：`InvariantDecl` 显式 `by` 证据槽与和类型前导 `|` 规范化

- **审计发现**：
  1. 既有 `InvariantDecl ::= ('always' | 'keep' | 'never') Expr ;` 缺少可选的证明/规约挂接槽，实体不变式在需要绑定独立引理路径或外部已核验规约时无法在声明处直接声明依赖，割裂了源码意图与 Wall 2 `GFC1` 证明图谱的静态溯源；
  2. 和类型声明 `type Expr = ...` 在多行排版采用首变体前导 `|` 时（如换行后书写的 `| Lit(Int)`），与 `FE-02` 续行律及 `TypeRhs` 中 `'='` 后的换行容忍规则存在耦合缺口，易导致格式化器与人工多行排版在首行 `|` 处出现不一致。
- **正式裁决**：
  1. **为 `InvariantDecl` 增加可选 `by Path` 槽位**：
     ```ebnf
     InvariantDecl ::= ('always' | 'keep' | 'never') Expr ('by' Path)? ;
     ```
     复用既有上下文关键字 `by`（零新增全局关键字），`FIRST(Expr)` 与 `'by'` 在 `FOLLOW(Expr)` 上保持 LL(1) 无歧义。该槽位将实体不变式与具名规约/引理路径直接绑定，纳入 `GFI1` `proof_hash` 与 Wall 2 核验依赖图；
  2. **规范化和类型前导 `|` 产生式与续行规则**：在 `TypeDeclBody` 与 `TypeRhs` 中允许 `'='` 之后及各 `'|'` 之前出现确定性受控换行（与 `FE-02` 协同），支持单行无前导 `|`（`type State = Open | Closed`）与多行前导 `|`（每条变体独占一行且均以 `|` 开头）两种等价规范形态，保证新增或删除任一变体在版本控制中恒为 $O(1)$ 单行 Diff，且保持 0 冲突 LL(1)。

## 2. 6 项“人 + AI + 实时 LSP 联想”三方严格帕雷托双赢化简

依据 [`ADR-073`](ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) §2 的词典序约束框架，在严格满足 Priority-1 硬约束（$V_1(L) = 0$：零新增全局关键字、0 LL(1) 冲突、零语义重载、零静态安全降级）的前提下，将 Priority-2 工程代价细化为**三方协同向量**：

$$\mathbf{J}_{\text{tri}}(L) = \big( J_{\text{human}}(L),\ J_{\text{AI}}(L),\ J_{\text{LSP}}(L) \big)$$

分别度量人类读写认知负荷与样板噪声、AI/LLM 语料 MDL 码长与一次生成正确率（`pass@1`）、以及实时 LSP 基于局部前缀的确定性联想精准度与延迟。仅当一项语法或标准库化简在 $V_1 = 0$ 约束内使三方全部非退化且至少一方严格改善时，方可纳入规范。本裁决正式锁定以下 **6 项三方严格帕雷托双赢化简**：

| 编号 | 化简项 | 规范形态与约束 | 人类读写收益（$J_{\text{human}}$） | AI 生成与 MDL 收益（$J_{\text{AI}}$） | 实时 LSP 联想收益（$J_{\text{LSP}}$） |
| :---: | :--- | :--- | :--- | :--- | :--- |
| **S-1** | **默认 Prelude** | 将封闭基础核心集（`Int`/`Bool`/`Text`/`Bytes`/`Decimal`、`Option`/`Some`/`None`、`Result`/`Ok`/`Err`、`Outcome`、`List`/`Map`/`Set` 及标准舍入模式）纳入只读默认 Prelude，禁止通配符导入与用户隐式覆盖 | 消除每文件顶部重复机械 `bind` 样板，直达领域意图 | 稳定削减每文件固定前缀 Token，消除高频“遗漏基础导入”编译失败 | 零导入前缀下直接提供核心类型/变体精准补全与签名悬停，减少候选噪声 |
| **S-2** | **`check c else .Variant`** | 扩展 `CheckStmt` 支持 `check Expr 'else' '.' 'Ident' ('(' ArgList? ')')?`（与既有 `check Expr 'else' Block` 共存），经双向类型推导与 `SH-8` 唯一变体提升脱糖为早退错误传播（类型恒为 `Never` $\bot$） | 将高频前置守卫压缩为单行扁平契约，消除 `{ Err(...) ? }` 样板壳 | 显著降低花括号配对与 `?` 漏写失误，缩短条件卫语句 MDL | 键入 `else .` 时，LSP 依据当前函数返回错误和类型瞬时枚举全部合法变体，零无关候选项 |
| **S-3** | **模式尾部 `..`** | 在具名记录模式 `Vault(owner: a, ..)`、位置构造模式 `Header(magic, ..)` 与切片模式 `[head, ..tail]` / `[first, ..]` 中统一支持显式尾部忽略 `..` | 聚焦当前分支关心的子字段，避免无关字段演化触发级联样板修改；同时强制显式书写 `..` 杜绝隐式遗漏 | 消除长记录全字段默写幻觉，减少重构补丁跨度 | 在模式括号内依据目标结构体字段清单增量联想未绑定字段，并自动提示 `, ..)` 闭合项 |
| **S-4** | **多维索引 `m[i, j]`** | 将 `PostfixTail` 与 `LValue` 索引产生式扩展为 `'[' Expr (',' Expr)* ']'`（0 新关键字），统一承载多维矩阵/网格/复合键读写 `m[i, j]` 与 `m[i, j] <- v` | 与数学多维下标一致，消除 `m[i][j]` 中间切片代理与嵌套括号负担 | 降低多层方括号错配率，便于联合表达多维区间守卫与不变式 | 在 `[` 内按容器维度签名提供逐维参数类型提示与精确坐标越界诊断跨度 |
| **S-5** | **规约 `by Path`** | 统一复用上下文关键字 `by`，在 `InvariantDecl`（`always`/`keep`/`never Expr by Path`）与良基规约子句中以具名路径引用已核验引理或规约契约 | 将证明依赖与业务逻辑分离，保持实体声明简明可读且可静态审计 | 避免在业务函数体中内联冗长证明脚本，降低上下文窗口消耗 | 键入 `by ` 后，LSP 结合目标命题类型索引工作区已证引理路径，支持精准补全与跳转定义 |
| **S-6** | **`.rev()` / `.step()` / `.indexed()`** | 在 [`stdlib.sig`](../archive/README.md#v01-corpus-disposition) 区间与有序序列接口中冻结三项零关键字遍历组合子；`.step(n)` 静态要求步长 `n >= 1` 以维持 Zone A 有界停机 | 声明式表达逆序、步长与序号解构（如 `for (i, x) in xs.rev().indexed()`），零手动下标递减心智负荷 | 根除传统循环 `len - 1` 差一错误（Off-by-One）与步长符号错位 | 在 `Range`/`List` 后键入 `.` 即时呈现三元组组合子及精确元组元素类型，驱动后续模式补全 |

**零关键字扩张校验**：上述 6 项化简合计新增全局关键字 **`0`** 个、新增上下文关键字 **`0`** 个、新增 LL(1) 冲突 **`0`** 处，全部严格收敛于 `ADR-072` 的 `16 + 4 + 2 = 22` 词边界之内。

## 3. 7 项明确否决的伪优雅陷阱台账（Rejected Pseudo-Elegance Traps）

在语言表面演进评审中，若干源自其他主流语言的流行语法糖表面上具备“简短”或“熟悉”特征，但在双半圆证伪检验中均触发 Priority-1 硬约束违背（LL(1) 歧义、P-1 语义重载、选择性控制退化或隐式安全失真）或导致三方帕雷托严格退化。本裁决将其正式记入永久否决台账，后续演进 **MUST NOT** 重新引入：

| 编号 | 被否决的伪优雅陷阱 | 表面诱因 | 证伪依据与 Priority-1 / 三方帕雷托退化反例 | Gift 规范替代路径 |
| :---: | :--- | :--- | :--- | :--- |
| **`TRAP-1`** | **`-> T ! E`**（以 `! E` 混合值级错误返回） | 模仿部分系统语言的紧凑错误返回标注 | `!` 在 Gift 中已严格独占代数效应行（`EffectRow ::= '!' Path (',' Path)*`）。若兼作值错误类型将直接破坏 P-1 零语义重载（`OverloadEntropy > 0`），并割裂 `Result<T, E>` 与四态 `Outcome<T, E>` 作为一等代数类型的统一组合性。 | 返回类型显式写作 `-> Result<T, E>` 或 `-> Outcome<T, E>`；`!` 严格独占代数效应行。 |
| **`TRAP-2`** | **`x := e`**（短变量声明符） | 省去 `bind` 关键字，视觉简短 | 引入与 `bind x = e` 同义的双拼写声明符，增加文法与认知熵；同时在语句首词元 `Ident` 处扩大前瞻分叉，并造成 `=`、`:=`、`<-` 三符号视觉混淆，削弱 AI 与人类对“声明”与“跃迁”的瞬间区分。 | 统一使用 `bind Pattern (: Type)? = Expr` 声明不可变绑定。 |
| **`TRAP-3`** | **`=` 合并 `<-`**（取消 `<-`，复用 `=` 执行可变赋值） | 表面减少 1 个运算符，迎合 C/Python 历史习惯 | 彻底破坏“数学等式/不可变绑定（`=`）”与“受控状态跃迁（`<-`）”的正交隔离，直接引入高危语义重载，导致静态审计与代码审查无法在词法层直接识别状态突变点，违背选择性控制核心公理。 | 永久分离 `=`（绑定/等式/默认值）与 `<-`/`+=`/`-=`（严格 `LValue` 状态跃迁）。 |
| **`TRAP-4`** | **`x => e` / `\|x\| e` 闭包语法** | 常见函数式单行匿名函数简写 | `x => e` 与普通表达式起始符及 `match` 分支 `=>` 在 LL(1) $k=1$ 下存在不可消解的前缀冲突（如 `(a, b) => ...` 需无限前瞻或回溯）；`\|x\| e` 与和类型/或模式分隔符 `\|` 及逻辑或 `\|\|` 碰撞，且隐式环境捕获在 Zone A 零堆/16 KiB 栈红线下隐藏不可控逃逸与生命周期税。 | 使用具名辅助函数 `fn _helper(...)`、受控标准库组合子与显式数据流传递。 |
| **`TRAP-5`** | **`f<T>(x)` / `?.` / 缩进块** | 分别对应传统泛型调用、空值链式访问与无花括号缩进 | （1）表达式位 `f<T>(x)` 与比较符 `<`/`>` 触发经典 LL(1) 歧义（`f < a > (b)` 无法 $k=1$ 零符号表反馈消歧）；（2）`?.` 通过静默传播 `None` 掩盖故障路径，诱发空值雪崩（已封禁 `E-SYN-FORBIDDEN-OPT-CHAIN`）；（3）缩进块引入脆弱的空白状态机，在跨文件粘贴、Diff 合并与 AI 生成中高频引发静默作用域偏移。 | 双向类型推导（辅以绑定标注）；显式 `?`、`check ... else` 或 `match`；全语言唯一 `{ ... }` 块定界。 |
| **`TRAP-6`** | **静默默认 `round(x)`**（省略舍入模式参数） | 减少一个实参，贴合脚本语言惯例 | 在金融结算、税务清算与物理量纲计算中，舍入方向（`HalfEven`/`HalfUp`/`Floor`/`Ceiling`/`Trunc`）属于高风险领域意图而非机械细节。静默默认舍入会在账本守恒与合规审计中制造不可见误差漂移，违背选择性控制公理。 | 语法强制双参 `round(expr, mode)`（`RoundExpr`），显式锁定确定性舍入模式。 |
| **`TRAP-7`** | **双轨 `fn = Expr`**（单表达式函数等号缩写） | 缩短单行纯函数定义约 2 个字符 | 与 `fn ... { Expr }` 构成零语义增益的同义双拼写，违背单一规范表达原则；函数体由 1 行扩展为 2 行时强迫手工重写 `=` 为 `{ ... }` 并污染 `git diff`，同时增加 `=` 上下文重载与 AI/格式化器分支熵。 | 全语言唯一采用 `{ ... }` 函数体尾表达式返回，单行自然写作 `fn f(x: Int) -> Int { x + 1 }`。 |

## 4. 全球生态与迁移硬边界固化

为确保 Gift 在真实工业生态、存量大型代码库迁移及分布式跨边界协作中保持最小可信基、零重复造轮子与数学诚实性，本裁决正式固化以下三项全球生态与迁移硬边界。

### 4.1 单一装配根 `gift.toml` + `crates.io` / Git+SHA256 零自建中心仓库

承接 [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../archive/README.md#v01-corpus-disposition) §1 与 [`WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md`](../archive/README.md#v01-corpus-disposition) §2：

1. **单一装配根唯一入口**：全工作区的依赖版本约束、抽象 `port` 适配器绑定（`[bind]`）、34 项 `One-Best-Default` 轮子继承、构建期能力预算（`BuildCapabilityBudget`）与目标档位唯一收口于根清单 `gift.toml` 及离线锁文件 `gift.lock` v2；底层 `.gift-build/Cargo.toml` 仅作为编译器单向生成的只读隐藏构建产物存在，严禁人工维护双套清单。
2. **零自建中心包仓库（Zero Self-Hosted Central Registry）**：Gift **MUST NOT** 自建或运维独立的中心化公有包分发服务器。外部生态获取严格遵循双源零中心拓扑：
   - **Zone C 宿主与基础设施轮子**：直接复用 `crates.io` 既有成熟 Rust 生态（按静态效应行裁剪并默认 `default-features = false`）；
   - **Gift 原生模块与受控业务包**：采用去中心化 **Git 仓库 + 不可变 Commit 哈希 + 内容 SHA-256 / BLAKE3 密码学钉扎**（其中 `BLAKE3` 仅属非 TCB 工具链；Wall 2 可信核验内核严格锁定 `{syn, sha2}` 纯 SHA-256），直接写入 `gift.lock` v2。
3. **供应链确定性与零 RCE 门禁**：沿用 `pubgrub` CDCL 冲突驱动版本求解与菱形依赖主版本命名空间隔离，永久禁止构建期任意代码执行（无 `build.rs`、无隐式过程宏，`ERR_PKG_RCE_FORBIDDEN`），确保离线环境下的完全可复现构建与极小供应链攻击面。

### 4.2 存量工程迁移边界：绞杀者边界 + Lifter 骨架 + `decide` 洞（否决通用黑盒反编译）

1. **否决通用黑盒自动反编译 / 全自动转译**：任意存量 C/C++/Rust/Java/Go/Python 工程均隐含未声明的并发假设、隐式全局状态、非确定性副作用与潜在未定义行为（UB）。依据 Rice 定理与程序意图逆向推导的不可判定性，试图通过通用黑盒反编译器将遗留源码“一步自动转译”为带形式化证明的 Gift Zone A 代码，必然导致两类工程失效之一：（a）产出不可读、不可维护的机械转译代码，丧失选择性控制优势；（b）生成空洞或虚假的后置契约，触发实质性证明伪升（Proof Laundering）。因此，Gift 工具链 **MUST NOT** 承诺或建设通用黑盒全自动反编译管线。
2. **锁定三段式渐进迁移范式**：存量工程向 Gift 的演进统一采用以下确定性工程路径：
   - **第一层：绞杀者边界（Strangler Fig Boundary）**：通过显式 `port` 接口与 Zone C FFI panic 防火墙封装存量遗留系统，阻断遗留非确定性与异常向新核心泄漏；高风险核心域与新状态机在 Gift Zone A/B 中原生实现，按业务切片逐步替代旧模块直至下线；
   - **第二层：确定性 Lifter 骨架提取（Skeleton Lifter）**：迁移工具仅从机器可读的外部契约（OpenAPI 3.1、Protobuf v3、Wasm WIT、SQL DDL Schema 与 C/Rust 公开签名）确定性提取纯数据结构 `type`、物理量纲 `unit` 与外部 `port` 声明骨架，严格禁止凭空推断或捏造隐式业务不变式；
   - **第三层：`decide("reason")` 显式意图空洞**：凡无法从存量契约机械推导的核心业务规则、守恒定律与安全前提，Lifter 一律产出显式类型化空洞 `decide("...")`，纳入代码评审与人机协作工作流，由领域工程师逐步补全为 `always`/`keep`/`never` 不变式与纯逻辑实现，并受 Wall 2 零 `TrustHole` 发布门禁硬约束（含未闭合 `decide` 洞的模块允许开发态局部验证，但严禁进入生产发布签发）。

### 4.3 四态 `Outcome<T, E>` 跨一切外部边界普适性

依据分布式系统 CAP / FLP / Two-Generals 不可能性下界及 [`M4_SEMANTICS_TYPES_PROOFS.md`](../archive/README.md#v01-corpus-disposition) 与 [`00_CONSTITUTION_AND_NUMBERS.md`](../archive/README.md#v01-corpus-disposition) `N-05`：

1. **二态 `Result<T, E>` 的跨边界完备性缺陷**：在纯计算或进程内确定性调用中，`Result<T, E>` 足以区分成功（`Ok`）与确定失败（`Err`）。然而一旦跨越 `port` 外部边界（网络 HTTP/gRPC、数据库事务、消息队列、文件系统、硬件外设、外部子进程或 `within Expr Block` 超时预算域），物理世界必然存在“远端执行结果未知”的断连窗口。若强行将其折叠进二态 `Err`，调用方将无法在静态类型层区分“确定未生效（可安全重试）”与“状态未知（重试将导致双花或重复扣款）”。
2. **四态恢复格普适契约**：本裁决正式锁定**四态恢复格 `Outcome<T, E>`** 作为跨一切外部 `port` 边界与 `within` 预算域的普适返回契约：
   $$\text{Ok}(T) \sqsubseteq \text{Fail}(E) \sqsubseteq \text{Cancel} \sqsubseteq \text{Halt}$$
   - **`Ok(T)`**：外部操作已确定提交并返回经边界校验的有效载荷；
   - **`Fail(E)`**：外部操作已确定失败且未产生提交副作用，允许按策略显式处理或重试；
   - **`Cancel`**：协作取消已确定生效，进入结构化清理与线性租约确定性释放路径；
   - **`Halt`（Belnap `UnknownDisconnect(⊥)`）**：发生网络断连、超时截断或对端不可达，远端提交状态不可知。
3. **未知断连安全红线**：凡接收 `Outcome<T, E>` 的调用方，**MUST** 经由完备 `match` 或显式传播处理全部四态；在 `Halt` 分支中，协议层与运行时（`gift-runtime-ledger`）严格禁止自动冲正或盲目重放，强制收敛至只读状态探针与幂等对账状态机。

## 5. 诚实边界与实施状态说明

1. **形式化约束与经验度量的区分**：第 1 节的 3 处文法缺陷修复、第 2 节 6 项化简的“零新增全局关键字 / 0 LL(1) 冲突”属性、第 3 节 7 项伪优雅陷阱的文法/语义反例以及第 4 节的 CAP/FLP 与 Rice 理论边界均属于可静态核验的结构与形式化裁决；而 6 项三方帕雷托化简在真实大规模团队中的人类编码速度提升比例、商用 LLM `pass@1` 实测增益与 LSP 实际补全命中率属于经验指标，须在后续 `Gift-Eval-50` 及交互式基准中实证校准，不得以理论推导替代实测数据。
2. **现行同步状态与后续闭环**：本裁决在 Layer 1（`docs/adr/`）完成规范冻结与索引登记；Layer 0 机读契约（[`grammar.ebnf`](../archive/README.md#v01-corpus-disposition)、[`tokens.json`](../archive/README.md#v01-corpus-disposition)、[`stdlib.sig`](../archive/README.md#v01-corpus-disposition)）、编译器前端（`P1CanonicalFrontend`）、LSP 补全引擎及本地 `cargo`/`lake` 实机验证将在后续单主干工程实现计划中逐步同步闭合。

## 6. 知识图谱关联边（Knowledge Graph Edges）

- `[refines]` $\to$ [`ADR-073`](ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)（在词典序约束多目标帕累托框架下展开人/AI/LSP 三方化简与全球生态边界锁定）
- `[refines]` $\to$ [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)（在严格维持 P-1 零重载 `16 + 4 + 2 = 22` 关键字边界内闭合 3 处文法缺陷与 6 项三方化简）
- `[refines]` $\to$ [`ADR-067`](ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md)（扩充永久否决的 7 项伪优雅陷阱台账 `TRAP-1`–`TRAP-7`）
- `[refines]` $\to$ [`ADR-065`](ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md)（固化零自建中心仓库、绞杀者迁移边界与跨 `port` 四态 `Outcome` 普适性）
- `[refines]` $\to$ [`ADR-056`](ADR-056_FE01_PAREN_CTOR_BRACE_BLOCK_ORTHOGONALITY.md)（强化 `{ ... }` 块独占与单轨 `fn` / 构造正交性）
- `[refines]` $\to$ [`ADR-057`](ADR-057_FE02_DETERMINISTIC_THREE_LAW_CONTINUATION.md)（协同 `FE-02` 换行续行律规范化和类型前导 `|` 排版）
- `[governs]` $\to$ [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/spec/M1_LEXER_PHYSICAL.md`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/spec/M2_SYNTAX_CST_FMT.md`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/spec/M4_SEMANTICS_TYPES_PROOFS.md`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/spec/ref/grammar.ebnf`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/spec/ref/tokens.json`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/spec/ref/stdlib.sig`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/architecture/WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md`](../archive/README.md#v01-corpus-disposition)
- `[verified_by]` $\to$ [`scripts/check_ssot.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ssot.py)
## 7. MECE Reconciliation Note (Current Clean Spec v1.0 Authority)

This historical decision record is preserved verbatim above for provenance. Under the current Gift Core v1.0 normative specifications, the following boundaries reconcile and supersede legacy v0.1 references:

- **Frozen 21-Word Surface & Literal/Operator Closure**: The historical 22-keyword (`16 + 4 + 2`) surface and archived `M1`–`M5` specifications are superseded by the frozen **21-word** LL(1) grammar (`17` global + `2` contextual `in`/`by` + `2` loop-only `break`/`continue`), 7-class literal closure, 18 Pratt precedence levels, and 10-token ASI continuation set in [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) and [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md).
- **Human/AI/LSP Tripartite Observability & Causal Quadruple**: Tripartite human/AI/LSP observability, dual-track visibility regulation, and `GFTSPAN1` bidirectional traceability are governed by [`spec/04_DUAL_REGULATOR_CAUSAL_QUADRUPLE_SPEC.md`](../../spec/04_DUAL_REGULATOR_CAUSAL_QUADRUPLE_SPEC.md).
- **Air-Gapped Wall 2 TCB & Wire Formats**: The historical `{syn, sha2}` Wall 2 reference and `GFC1`/`GFI1` names are superseded by the zero-external-dependency `#![no_std]` Wall 2 TCB (`gift-tcb-core`, 12 microkernels, `gift-verdict-mux`) and the frozen `GFC3-v1 Raw` / `GFI2-GUA` / `GFABI1` contracts in [`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../../spec/06_VERIFICATION_AND_WALL2_TCB.md) and [`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`](../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md).
