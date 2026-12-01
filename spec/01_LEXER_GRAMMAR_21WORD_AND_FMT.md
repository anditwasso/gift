# 01 · 21 词冻结词法、LL(1) 文法与无损格式化工具链

| 元数据项 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-CLEAN-SPEC-01` |
| **规范版本** | `Gift Core v1.0`（Clean Spec v1.0 SSOT） |
| **适用范围** | `gift-syntax`（词法器、ASI Mealy 状态机、事件流解析器、`UpqSink`、`RowanSink`）、`gift fmt`、`gift doc`、`gift lint` |
| **规范用语** | 本文档中的 `MUST`、`MUST NOT`、`SHALL`、`SHOULD`、`MAY` 按 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 解释 |

## 1. 词法宪法与 21 词冻结词表

### 1.1 编码与源文本前提

1. 所有 Gift 源文件（`.gift`）`MUST` 为合法 UTF-8 编码，且 `MUST NOT` 包含 U+0000（NUL）。源码中的字面双向控制字符 U+061C、U+200E、U+200F、U+202A..U+202E 和 U+2066..U+2069 `MUST` 触发词法拒绝 `E-LEX-BIDI`。此规则覆盖代码、注释和字符串内未经转义直接出现的字符，拒绝位置指向对应 UTF-8 字节区间。
2. 行结束符 `SHALL` 归一化为 LF（`\n`）；词法器 `MUST` 接受 CRLF（`\r\n`）并将其作为单个 `Newline` 词元处理，孤立 CR（`\r`）`MUST` 触发 `E-LEX-CR`。
3. 源文件字节长度上限为 `u32::MAX`（4 GiB），保证所有 `GFTSPAN1` 字节区间偏移可无损表示为 `(u32, u32)`。

### 1.2 21 词冻结词表（17 全局 + 2 上下文 + 2 循环）

Gift Core v1.0 词表永久冻结为 **21 个关键字**，划分为三个严格正交的词法层级：

| 层级 | 数量 | 冻结词表 | 词法与作用域规则 |
| :--- | :---: | :--- | :--- |
| **全局保留字（Global）** | 17 | `type`, `fn`, `port`, `unit`, `bind`, `always`, `keep`, `never`, `when`, `else`, `check`, `match`, `for`, `decide`, `true`, `false`, `within` | 词法器直接产出专属 `SyntaxKind`；`MUST NOT` 在任何位置用作 `LowerIdent` 或字段/参数/模块名 |
| **上下文关键字（Contextual）** | 2 | `in`, `by` | 词法器产出普通 `LowerIdent`；解析器仅在确定无歧义语法位（`for Pat in Expr` 与 `by Path ('(' ArgList? ')')?`）将其识别为关键字，其余位置可作普通标识符 |
| **循环域关键字（Loop-Only）** | 2 | `break`, `continue` | 词法器直接产出专属 `SyntaxKind`；解析器仅允许其出现在直接或间接包裹于 `for` 循环体内的语句/表达式位置（不可跨越 `fn` 或闭包边界），循环体外出现 `MUST` 报错 `E-SYN-LOOP-CTRL-OUTSIDE` |

#### 1.2.1 `within` 升格全局保留字的 LL(1) 必然性证明

`within` 用于界定资源、时间或事务预算域（`within Expr Block`）。在表达式起始位（`FIRST(Expr)`），若 `within` 仅为上下文关键字，则面对 `within (timeout) { work() }` 与函数调用 `within (timeout)` 时，单词元前瞻（$k=1$）无法区分 `WithinExpr` 与 `CallExpr`，必须穿透任意长度括号观察后续 `{`，破坏 LL(1)。将 `within` 正式升格为第 17 个全局保留字后，全套文法实现 **0 LL(1) 冲突**（经机械 FIRST/FOLLOW 校验器验证）。

### 1.3 严格零容忍禁用清单（Zero-Surface-Debt）

以下符号与语法机制在 Gift Core v1.0 词法与文法层永久禁止，遇到时 `MUST` 立即拒绝编译：

| 禁用项 | 诊断代码 | 规范性替代机制 |
| :--- | :--- | :--- |
| **`@`（属性/注解前缀）** | `E-LEX-NO-AT` | 派生使用 `by Path(...)`；线缆编号使用 `#N`；静态检查抑制使用 `// gift-lint: allow(...)` |
| **`;`（显式分号）** | `E-LEX-NO-SEMI` | 语句边界完全由第 5 节 ASI Mealy 状态机基于换行符确定性插入 `VirtualSemi` |
| **`/* ... */`（块注释）** | `E-LEX-NO-BLOCK-COMMENT` | 仅允许单行注释 `//`、外层文档注释 `///` 与内层模块文档注释 `//!` |
| **`?.`（可选链操作符）** | `E-LEX-NO-OPT-CHAIN` | 使用后缀 `?` 传播、`??` 缺省合并、`match` 模式匹配及 `|>` 右侧尾随 `?` 自动抬升 |
| **`unsafe`（非安全逃生舱）** | `E-SYN-NO-UNSAFE` | 外部边界与副作用契约一律通过 `port` 声明并受 3-Zone 与证据格管辖 |
| **宏系统与过程宏** | `E-SYN-NO-MACRO` | 封闭式 `by Path(...)` 派生 + 零能力 `Wasm-Det` 纯函数生成器 |
| **通配导入 `*`（`bind a.*`）** | `E-SYN-WILDCARD-IMPORT` | `TopBindDecl` 仅允许精确路径导入与具名花括号列表导入，文法层封杀 `*` |

### 1.4 注释词法（仅单行三态）

词法器 `MUST` 仅识别以下三种单行注释（均从起始标记延伸至 `\n` 或 `EOF`，不含 `\n` 本身）：

1. **`//!`（`InnerDocComment`）**：内层文档注释，归属当前模块/源文件。
2. **`///`（`OuterDocComment`）**：外层文档注释，归属紧随其后的声明项（`////` 及以上视为普通 `LineComment`）。
3. **`//`（`LineComment`）**：普通行注释（含结构化 `// gift-lint: allow(..., reason = "...")` 指令）。

### 1.5 大小写词法二分与命名空间不交性

| 词元类别 | 正则定义 | 唯一归属命名空间 | 典型语法角色 |
| :--- | :--- | :--- | :--- |
| **`UpperIdent`** | `[A-Z][A-Za-z0-9_]*` 或 `_[A-Z][A-Za-z0-9_]*` | `TypeNS` | 名义类型、代数和构造器、端口 `port`、单位 `unit`、类型参数（`_` 前缀表文件私有 `private(_)`） |
| **`LowerIdent`** | `[a-z][A-Za-z0-9_]*` 或 `_[a-z0-9][A-Za-z0-9_]*` | `ValueNS ⊎ ModNS` | 函数、局部变量、顶层常量、字段名、模块名、参数名（`_` 前缀表文件私有 `private(_)`，与 `UpperIdent` 严格不交；**双下划线 `__*` 一律词法拒绝并报 `E-LEX-DOUBLE-UNDERSCORE`**） |
| **`Underscore`** | `_`（单下划线） | 通配/丢弃/墓碑 | 模式通配符、忽略绑定、`#k: _` 线缆墓碑 |

**命名空间严格不交公理**：在任意同一词法作用域 $S$ 中，`MUST` 满足 $\text{ModNS}(S) \cap \text{ValueNS}(S) = \emptyset$；违者报告 `E-RES-MOD-VAL-COLLISION`。

### 1.6 字面量与操作符词元

- **整数与十进制字面量**：`IntLit`（十/十六/二/八进制）与 `DecLit`。**词法最长匹配消歧律**：若整数后紧跟 `..` 或 `.LowerIdent`（如 `0.abs()`），词法器 `MUST` 仅切分出 `IntLit`，将 `..` 或 `.` 留作后续词元。
- **带单位字面量**：数字后紧接无空白 `LowerIdent` 后缀（如 `50ms`、`100usd`）构成 `UnitLit`，绑定至作用域内 `unit` 声明。
- **字符串字面量**：双引号 `"..."` 支持转义与嵌套插值 `\{Expr}`；词法器维护插值花括号深度栈，单遍 $O(N)$ 扫描。

## 2. 顶层左因子化与核心 LL(1) 文法（EBNF）

本文法严格满足 **LL(1)**（表达式内部由第 4 节 18 级 Pratt 解析器承接），`VS` 表示由第 5 节 ASI Mealy 状态机插入的 `VirtualSemi`。完整机检文法同步冻结于 `machine/grammar_21word.ebnf`。

### 2.1 编译单元与顶层声明

```ebnf
SourceFile      ::= InnerDoc* TopItem* EOF

TopItemList     ::= TopItem TopItemTail
TopItemTail     ::= VS TopItemList? |
TopItem         ::= OuterDoc*
                    ( TopBindDecl
                    | TypeDecl
                    | FnDecl
                    | PortDecl
                    | UnitDecl
                    | AlwaysDecl
                    | KeepDecl
                    | NeverDecl
                    | CheckDecl
                    )
```

### 2.2 左因子化 `TopBindDecl`（统一导入与顶层常量，文法封杀 `*`）

```ebnf
TopBindDecl     ::= 'bind'
                    ( LowerIdent TopBindIdentTail
                    | UpperIdent TopBindBareUpperTail
                    | '_' TypeAnnotOpt '=' Expr
                    | Literal TypeAnnotOpt '=' Expr
                    | '(' PatternList? ')' TypeAnnotOpt '=' Expr
                    )

TopBindIdentTail::= ':' TypeExpr '=' Expr | '=' Expr | '.' TopBindPathTail
TopBindPathTail ::= LowerIdent TopBindSubTail? | UpperIdent TopBindPathUpperTail? | '{' ImportItemList '}'
TopBindSubTail  ::= '.' TopBindPathTail | ':' LowerIdent
ImportItemList  ::= ImportItem ImportItemTail
ImportItemTail  ::= ',' ImportItemList? |
ImportItem      ::= LowerIdent (':' LowerIdent)? | UpperIdent (':' UpperIdent)?
```

`FIRST(TopBindIdentTail)` 三分支首符为 `{ ':' }`、`{ '=' }`、`{ '.' }`，严格两两不交；`ImportItem` 不包含 `*`，在文法层彻底封杀通配导入（完整辅助尾产生式见 `machine/grammar_21word.ebnf`）。

### 2.3 `type` 声明：`#N` 永久线缆标签、`#k: _` 墓碑与 `by` 派生

```ebnf
TypeDecl        ::= 'type' UpperIdent TypeParamList?
                    ( '=' TypeBody
                    | RecordBody
                    )
                    DeriveClause?

TypeParamList   ::= '<' TypeParamListInner '>'
TypeParamListInner ::= TypeParam TypeParamTail
TypeParamTail   ::= ',' TypeParamListInner? |
TypeParam       ::= UpperIdent TypeParamBound? ('=' TypeArg)?
TypeParamBound  ::= ':' TypeExpr | 'by' TypePath ('+' TypePath)*

TypeBody        ::= '|' VariantItem ('|' VariantItem)* | '{' SumBody '}' | TypeExpr
SumBody         ::= VS? '|' VariantItem SumBodyTail
SumBodyTail     ::= '|' VariantItem SumBodyTail | VS SumAfterVS |
SumAfterVS      ::= '|' VariantItem SumBodyTail |

RecordBody      ::= '{' FieldList? '}'
FieldList       ::= FieldOrTombstone FieldListTail
FieldListTail   ::= VS FieldList? |
FieldOrTombstone::= OuterDoc* (WireTag FieldAfterTag | LowerIdent ':' TypeExpr ('=' Expr)?)
FieldAfterTag   ::= ':' '_' | LowerIdent ':' TypeExpr ('=' Expr)?
VariantItem     ::= OuterDoc* (WireTag VariantAfterTag | VariantPayload)
VariantAfterTag ::= ':' '_' | VariantPayload
VariantPayload  ::= UpperIdent ('(' TypeExprList ')' | RecordBody)?

WireTag         ::= '#' IntLit
DeriveClause    ::= 'by' DeriveItem (',' DeriveItem)*
DeriveItem      ::= TypePath ('(' ArgList? ')')?
TypePath        ::= (LowerIdent '.')* UpperIdent
```

### 2.4 函数、端口、单位与规范契约声明

```ebnf
FnDecl          ::= 'fn' LowerIdent TypeParamList?
                    '(' ParamList? ')' ('->' TypeExpr)?
                    EffectClause?
                    (Block | '=' Expr)

ParamList       ::= Param ParamListTail
ParamListTail   ::= ',' ParamList? |
Param           ::= LowerIdent ':' TypeExpr ('=' Expr)?
EffectClause    ::= 'by' TypePath (',' TypePath)*

PortDecl        ::= 'port' UpperIdent TypeParamList?
                    '{' PortMemberList? '}'
PortMemberList  ::= PortMember PortMemberTail
PortMemberTail  ::= VS PortMemberList? |

PortMember      ::= OuterDoc* 'fn' LowerIdent TypeParamList?
                    '(' ParamList? ')' ('->' TypeExpr)? EffectClause?

UnitDecl        ::= 'unit' UpperIdent ('=' TypeExpr)? DeriveClause?

AlwaysDecl      ::= 'always' LowerIdent? ':' Expr
KeepDecl        ::= 'keep'   LowerIdent? ':' Expr
NeverDecl       ::= 'never'  LowerIdent? ':' Expr
CheckDecl       ::= 'check'  LowerIdent? (Block | ':' Expr)
```

### 2.5 语句、块、控制流与循环返回值

```ebnf
Block           ::= '{' BlockItemList? '}'
BlockItemList   ::= BlockItem BlockItemTail
BlockItemTail   ::= VS BlockItemList? |
BlockItem       ::= LocalBindStmt | FnDecl | AlwaysDecl | KeepDecl | NeverDecl | CheckDecl | Expr

LocalBindStmt   ::= 'bind' Pattern TypeAnnotOpt '=' Expr

Pattern         ::= LowerIdent PatternIdentTail?
                  | UpperIdent ('.' UpperIdent)* CtorPatTail?
                  | '_' | Literal | '(' PatternList? ')'
PatternIdentTail::= '.' (LowerIdent '.')* UpperIdent ('.' UpperIdent)* CtorPatTail?

FieldPat        ::= LowerIdent (':' Pattern)?
Literal         ::= IntLit | DecLit | UnitLit | StringLit | 'true' | 'false'
ExprStmt        ::= Expr

WhenExpr        ::= 'when' ExprNoStruct Block ('else' (WhenExpr | Block))?
MatchExpr       ::= 'match' ExprNoStruct '{' MatchArmList? '}'
MatchArmList    ::= MatchArm MatchArmTail
MatchArmTail    ::= VS MatchArmList? |
MatchArm        ::= Pattern (VS? 'when' Expr)? '->' Expr
ForExpr         ::= 'for' Pattern 'in' ExprNoStruct Block
WithinExpr      ::= 'within' ExprNoStruct Block
DecideExpr      ::= 'decide' StringLit?
BreakExpr       ::= 'break' Expr?
BreakNoBlock    ::= 'break' ExprNoBlock?
ContinueExpr    ::= 'continue'
```

**`for ... { break expr } -> T?` 规范**：
- 若循环体内存在携值 `break expr`（所有携值 `break` 统一收敛为 `T`），则 `ForExpr` 类型为 `T?`（触发 `break expr` 得有值，自然耗尽得空值）；
- 若仅含无值 `break` 或不含 `break`，则 `ForExpr` 类型为 `Unit`；
- 同一循环内 `MUST NOT` 混用携值与无值 `break`（`E-TYP-BREAK-MIX`）。

### 2.6 类型表达式与 `>>` 词元切分律

```ebnf
TypeExpr        ::= TypePath ('<' TypeArgList '>')? '?'?
                  | '[' TypeExpr ']' '?'?
                  | '(' TypeExprList? ')' TypeParenTail
TypeParenTail   ::= '->' ('{' TypePathList '}')? TypeExpr | '?'?
```

定长数组统一写为 `Array<T, N>`（如 `Array<U8, 32>`，`TypeParam ::= UpperIdent (':' TypeExpr)? ('=' TypeArg)?`，`TypeArg ::= TypeExpr | IntLit`），切片写为 `[T]`，全程严格 0 `;`。解析 `TypeArgList` 闭合 `>` 时，若预读到 `>>`、`>>=` 或 `>=`，解析器 `MUST` 逻辑消费首个 `>` 并将剩余 `>`、`>=` 或 `=` 留供外层继续消费。完整左因子化无冲突 EBNF（含 `Pattern`、`TopBindDecl`、`FieldOrTombstone`/`VariantItem`、`Block`、`Arg`、`LambdaExpr`（支持 `||` 零参及无类型标注参数）、`ExprNoStruct` 与 `PortMember EffectClause?`）以 `machine/grammar_21word.ebnf` 为唯一权威。

## 3. 后缀 `.<T>` 泛型实参与 `|>` 右侧尾随 `?` 自动抬升

### 3.1 调用点显式泛型实参 `.<T>`

```ebnf
PostfixOp       ::= '.' ('<' TypeArgList '>' | LowerIdent | UpperIdent | IntLit)
                  | '(' ArgList? ')'
                  | '[' Expr ']'
                  | '?'
```

在 `.` 之后，单词元前瞻 `{ '<' }`、`{ LowerIdent }`、`{ IntLit }` 两两不交。

### 3.2 `|>` 管道右侧尾随 `?` 自动抬升律

当 `lhs |> rhs` 中 `rhs` 顶层节点为 `TryExpr(inner)`（即右侧带有尾随 `?`）时，规范性降级规则将其自动抬升为对管道结果的传播：

$$\text{desugar}(e_1 \mathbin{\texttt{|>}} f\texttt{?}) \equiv (e_1 \mathbin{\texttt{|>}} f)\texttt{?}, \quad \text{desugar}(e_1 \mathbin{\texttt{|>}} f(a_1, \dots, a_k)\texttt{?}) \equiv f(e_1, a_1, \dots, a_k)\texttt{?}$$

非尾随内部 `?`（如 `e1 |> f(x?)`）仅作用于参数 `x`，不触发管道抬升。

## 4. 18 级 Pratt 表达式优先级表

| 级别 | 类别 | 操作符 / 形式 | 结合性 | 绑定力 `(l_bp, r_bp)` | 说明 |
| :---: | :--- | :--- | :---: | :---: | :--- |
| **1** | 匿名函数（Lambda） | `\|\| Expr` 或 `\|LambdaParamList?\| Expr` | 前缀右结合 | `(_, 1)` | 支持无类型标注参数与零参 `\|\|`；允许体内出现赋值表达式 |
| **2** | 赋值与复合赋值 | `=`, `+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `\|=`, `^=`, `<<=`, `>>=` | 非结合 | `(2, 2)` | 仅允许合法左值；显式拒绝链式赋值（`E-SYN-CHAIN-ASSIGN`） |
| **3** | 缺省合并 | `??` | 右结合 | `(6, 5)` | 低于 `\|>`，使 `a \|> f ?? fb` 解析为 `(a \|> f) ?? fb` |
| **4** | 规范逻辑蕴含 | `==>`, `<==>` | 右结合 | `(8, 7)` | 用于 `always`/`keep`/`never`/`check` 契约 |
| **5** | 逻辑或 | `\|\|` | 左结合 | `(9, 10)` | 短路求值 |
| **6** | 逻辑与 | `&&` | 左结合 | `(11, 12)` | 短路求值 |
| **7** | 相等性比较 | `==`, `!=` | 非结合 | `(13, 13)` | 禁止 `a == b == c` |
| **8** | 序关系比较 | `<`, `<=`, `>`, `>=` | 非结合 | `(15, 15)` | 禁止 `a < b < c` |
| **9** | 管道应用 | `\|>` | 左结合 | `(17, 18)` | 高于比较与逻辑，支持 `x \|> f == 0` 与右侧尾随 `?` 自动抬升 |
| **10** | 范围构造 | `..`, `..=` | 非结合 | `(19, 19)` | 高于 `\|>`，使 `0..10 \|> sum` 无需括号 |
| **11** | 按位或 | `\|` | 左结合 | `(21, 22)` | 仅中缀位置 |
| **12** | 按位异或 | `^` | 左结合 | `(23, 24)` | 中缀 |
| **13** | 按位与 | `&` | 左结合 | `(25, 26)` | 中缀 |
| **14** | 移位 | `<<`, `>>` | 左结合 | `(27, 28)` | 右操作数固定 `U32` |
| **15** | 加减 | `+`, `-` | 左结合 | `(29, 30)` | 中缀 |
| **16** | 乘除取模 | `*`, `/`, `%` | 左结合 | `(31, 32)` | 中缀 |
| **17** | 前缀一元 | `-`, `!`, `~` | 前缀右结合 | `(_, 33)` | `-a.b()?` 解析为 `-(a.b()?)` |
| **18** | 后缀链 | `.field`, `.UpperIdent`, `.0`, `.<T>`, `(args)`, `[idx]`, `?` | 后缀左结合 | `(35, _)` | 自由左结合链式组合（含 `.Variant` 枚举路径与 `BreakExpr`/`LambdaExpr` Level-1 `nud`） |

## 5. 换行感知 ASI Mealy 状态机（0 `;` 机制）

定义 Mealy 机 $M = (Q, \Sigma, \Gamma, \delta, \lambda, q_0)$：
- **状态集**：$Q = \{ \text{Start}, \text{CanTerm} \} \times \text{DelimStack}$，其中 `DelimStack ::= (Paren | Bracket | Brace)*`；仅当栈顶为 `Paren` 或 `Bracket` 时抑制 `VS`，栈顶为 `Brace`（如括号内嵌套闭包体 `map(|x| { ... })`）或栈空时正常发射 `VS`。
- **可终止词元集** $T_{\text{end}}$：`LowerIdent`, `UpperIdent`, `Underscore`（`_`，保障 `#k: _` 墓碑发射 `VS`）, `IntLit`, `DecLit`, `UnitLit`, `StringLit`, `true`, `false`, `break`, `continue`, `decide`, `)`, `]`, `}`, `?`（以及由解析器上下文确认的泛型闭合 `>` / 切分后 `>>`）。
- **行首续行抑制集** $T_{\text{cont}}$：`.`, `|>`, `??`, `else`, `by`, `->`, `||`, `&&`, `==>`, `<==>`。
- **转移与输出**：
  - 在 $(\text{CanTerm}, s)$ 且 `s.top() ∉ {Paren, Bracket}` 时遇 `Newline`：若下一非 Trivia 词元 $t_{\text{next}} \notin T_{\text{cont}}$，发射 `VirtualSemi` 并转至 $(\text{Start}, s)$；若 $t_{\text{next}} \in T_{\text{cont}}$，不发射 `VirtualSemi`；
  - 当 `s.top() ∈ {Paren, Bracket}`（如多行参数列表或数组字面量内部）遇 `Newline` 抑制 `VirtualSemi`；当嵌套进入 `Brace`（如 `map(|x| { ... })`）时栈顶变为 `Brace`，正常发射 `VirtualSemi`；
  - `(` 与 `[` 不属于 $T_{\text{cont}}$，彻底防止跨行隐式函数调用陷阱；
  - `VirtualSemi` 为零宽度合成事件，在 `RowanSink` 中不写入物理字符。

## 6. 双宿单遍前端架构（`Vec<ParseEvent>` → `UpqSink` / `RowanSink`）

核心解析器不直接构建树节点，仅向线性缓冲 `Vec<ParseEvent>`（含 `StartNode { kind, forward_parent }`、`Token { kind, n_raw_tokens }`、`FinishNode`、`Error`、`Tombstone`）追加事件，同一事件流零拷贝驱动两个宿主：

1. **`UpqSink`（编译器快路径宿主）**：写入 16B `UpqSpine` 与 `GFTSPAN1` `(u32, u32)` 区间，丢弃普通空白与 `//` 行注释，供中端分析与 Salsa 增量查询消费。
2. **`RowanSink`（无损 CST 宿主，基于 [`rowan`](https://crates.io/crates/rowan)）**：构建不可变线程安全红绿树，满足 `root.text() == source` 100% 字节无损，供 `gift fmt`、`gift doc`、`gift lint` 与 `gift-lsp` 消费。

> **21 词极简文法端到端示例（权威机器 EBNF 见 `machine/grammar_21word.ebnf`）**：
> ```gift
> type OrderState = { | #1 Pending | #2 Paid(Decimal<2>) | #3 _ }
> fn settle(s: OrderState, cap: Ledger) -> Outcome4 by Ledger {
>   always chk: s != OrderState.Pending
>   within GasBudget(1000) { cap.commit(s) }
> }
> ```

## 7. Trivia 三分挂载、`WillBreak` 与无损格式化/文档/静态检查工具链

### 7.1 Trivia 三分挂载律（Trailing / Leading / Dangling）

`CommentAttachPass` 在单遍 CST 遍历中将每条注释确定性归属至三个互斥槽位之一：
1. **Trailing**：位于有效语法节点 $N_{\text{prev}}$ 同物理行之后（中间无 `\n`）→ 挂载到 $N_{\text{prev}}$ 的 `trailing_comments`。
2. **Leading**：位于独立行且后续存在同父容器有效节点 $N_{\text{next}}$ → 挂载到 $N_{\text{next}}$ 的 `leading_comments`（`///` 强制贴紧目标声明）。
3. **Dangling**：位于空容器 `{ }`/`( )`/`[ ]` 内部或文件末尾 → 挂载到父容器或 `SourceFile` 的 `dangling_comments`。

### 7.2 `WillBreak` 防 `//` 吞代码不变量

`gift fmt` 采用 Wadler-Lindig `Doc` IR。所有单行注释节点（`LineComment` / `OuterDocComment` / `InnerDocComment`）均携带固有属性 **`WillBreak = true`**，且该属性沿父 `Group` 向上传播：凡包含 `//` 注释的任意 `Group` `MUST` 强制以 Break 模式排版，绝不允许被压平为 Flat 单行，从数学上杜绝 `//` 吞噬同行后续代码。

### 7.3 `gift fmt` 三重机械门禁

每次 `gift fmt` 输出落盘前（以及 `--check` 与 CI 门禁中）`MUST` 机械校验三项不变量，任一违背均中止写出并报 ICE：
1. **幂等性（Idempotence）**：`fmt(fmt(src)) == fmt(src)` 逐字节全等。
2. **注释守恒（Comment Conservation）**：格式化前后所有 `//`/`///`/`//!` 词元序列（规范化行尾空白后）100% 逐条保序守恒，零丢失、零重复。
3. **AST 同构（AST Isomorphism）**：格式化前后经 `UpqSink` 生成的规范化语法拓扑 100% 同构（等价于语义零漂移）。

### 7.4 `gift doc`（`pulldown-cmark` + 5 模式 Doctest）

- `gift doc` 从 `RowanSink` 提取 `//!` 与 `///` 文档注释，使用商用免费轮子 `pulldown-cmark` 渲染离线静态 HTML 与 JSON 索引。
- 文档中的 ```` ```gift ```` 代码块支持 **5 种确定性 Doctest 模式**（通过代码块信息串声明，零 `@` 语法）：
  1. 默认运行（`gift`）：编译并在 `port Test` 下执行通过；
  2. 仅编译（`gift,no_run`）：通过词法、类型、效应与借用检查但不执行；
  3. 预期编译失败（`gift,compile_fail`）：验证必须触发预期诊断码；
  4. 确定性仿真（`gift,sim`）：在固定种子 `port Sim` 沙盒下运行；
  5. 忽略文档示例（`gift,ignore`）：跳过编译但仍执行词法校验。

### 7.5 `gift lint`（零 `@` 配置与审计化抑制）

- 规则等级（`allow` / `warn` / `deny` / `forbid`）统一在项目根 `gift.toml` 的 `[lints]` 表中声明，支持工作区继承。
- 局部单点抑制严禁使用 `@`，`MUST` 使用结构化行注释：
  `// gift-lint: allow(<lint_id>, reason = "<非空理由>")`
- `reason` 字段为必填非空字符串；缺失理由或引用不存在的 `lint_id` `MUST` 触发 `E-LINT-INVALID-DIRECTIVE`。所有诊断同步支持 OASIS SARIF 2.1.0 输出。
