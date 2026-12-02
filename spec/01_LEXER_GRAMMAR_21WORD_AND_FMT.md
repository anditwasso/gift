# 01 · 21 词冻结词法、LL(1) 文法与无损格式化工具链

| 元数据项 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-CLEAN-SPEC-01` |
| **规范版本** | `Gift Core v1.0`（Clean Spec v1.0 SSOT） |
| **适用范围** | `gift-syntax`（单一词法器、ASI Mealy 状态机、事件流解析器、`CstSink`/`RowanSink`、`UpqSink`）、`gift fmt`、`gift doc`、`gift lint` |
| **规范用语** | 本文档中的 `MUST`、`MUST NOT`、`SHALL`、`SHOULD`、`MAY` 按 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 解释 |

## 1. 词法宪法与 21 词冻结词表

### 1.1 编码、单一词法源与字节边界

所有前端工具（解析器、`gift fmt`、`gift doc`、`gift lint` 与模块加载器）`MUST` 消费同一规范词法器（Single Lexer SSOT）产出的词元流或无损 CST，`MUST NOT` 各自维护独立的行级扫描器。

| 字节 / 标量类别 | 精确判定条件 | 词法动作与规范约束 | 对应诊断码 |
| :--- | :--- | :--- | :--- |
| **文件长度越界** | `src.len() > u32::MAX`（> 4 GiB） | 立即中止词法分析，保证所有 `GFTSPAN1` 字节区间无损表示为 `(u32, u32)` | 词法硬拒绝（长度越界） |
| **非合法 UTF-8** | 任意非法 UTF-8 字节序列 | 拒绝加载源文件 | 词法硬拒绝（编码错误） |
| **NUL 字符** | `U+0000` 出现在任意位置（含代码、注释、字符串、非法块注释内部） | 立即词法拒绝，`MUST NOT` 跳过或吞没 | 词法硬拒绝（NUL 禁止） |
| **双向控制字符（12 码点）** | `U+061C`、`U+200E`、`U+200F`、`U+202A..=U+202E`、`U+2066..=U+2069` 出现在源码任意位置（含代码、注释与字符串字面量） | 立即词法拒绝，报错区间指向对应 UTF-8 字节区间 | `E-LEX-BIDI` |
| **行结束符** | `\n` 或 `\r\n` 归一化为单个 `Newline` 词元；孤立 `\r`（后不紧跟 `\n`，含注释与非法块注释内部）拒绝 | `gift fmt` 写出统一使用 LF（`\n`） | `E-LEX-CR` |

### 1.2 21 词唯一规范冻结词表（`17 + 2 + 2 = 21`）

Gift Core v1.0 的关键字词表永久且唯一地冻结为 **21 个关键字（`17 全局 + 2 上下文 + 2 循环`）**。历史上曾出现过的 `16 + 4 + 2` 或 `14 + 3 + 2` 草案统计已全部废止，本文档与 `machine/grammar_21word.ebnf` 为唯一权威。

所有 ASCII 小写单词词元在词法层构成严格的 5 路互斥且穷尽（MECE）划分：

| 划分槽位 | 数量 | 精确词表 | 词法词元与作用域规则 |
| :--- | :---: | :--- | :--- |
| **1. 全局保留字（Global）** | 17 | `type`, `fn`, `port`, `unit`, `bind`, `always`, `keep`, `never`, `when`, `else`, `check`, `match`, `for`, `decide`, `true`, `false`, `within` | 词法器直接产出专属 `SyntaxKind`；`MUST NOT` 在任何位置用作 `LowerIdent`、字段名、参数名或模块名 |
| **2. 上下文关键字（Contextual）** | 2 | `in`, `by` | 词法器经 O(1) 哈希表产出 `KwIn`/`KwBy`，且在解析器、ASI、格式化器与降级器中统一满足 `is_lower_ident_like() == true`；仅在 §1.2.2 规定的无歧义语法位作关键字，其余位置可作普通标识符 |
| **3. 循环域关键字（Loop-Only）** | 2 | `break`, `continue` | 词法器直接产出专属 `SyntaxKind`；仅允许出现在直接或间接包裹于 `for` 循环体内的表达式/语句位置，**`MUST NOT` 跨越 `fn`、匿名函数（`\|\|` / `\|...\|`）或 `check` 声明边界**；循环体外出现 `MUST` 报错 `E-SYN-LOOP-CTRL-OUTSIDE` |
| **4. 禁用遗留词（Forbidden Legacy）** | 封闭表 | 见 §1.3（含 `unsafe`、`usize`、`isize`、`let`、`mut`、`if`、`while`、`return`、`pub`、`export`、`use`、`as` 等） | 词法或文法层硬拒绝，**不可被 `gift lint` 抑制** |
| **5. 普通小写标识符（`LowerIdent`）** | 其余全部 | `[a-z][A-Za-z0-9_]*` 或 `_[a-z0-9][A-Za-z0-9_]*`（排除以上 1–4 项与 `__*`） | 归属 `ValueNS ⊎ ModNS` |

#### 1.2.1 `within` 升格全局保留字的 LL(1) 必然性证明

`within` 用于界定资源、时间或事务预算域（`within ExprNoStruct Block`）。在表达式起始位（`FIRST(Expr)`），若 `within` 仅为上下文关键字，则面对 `within (timeout) { work() }` 与函数调用 `within (timeout)` 时，单词元前瞻（$k=1$）无法区分 `WithinExpr` 与 `CallExpr`，必须穿透任意长度括号观察后续 `{`，破坏 LL(1)。将 `within` 正式升格为第 17 个全局保留字后，全套文法实现 **0 LL(1) 冲突**。

#### 1.2.2 上下文关键字（`in`、`by`）精确语法位与 ASI 规则表

| 词元 | 关键字触发位置（唯一合法位置） | 普通标识符位置 | ASI 分类（第 5 节） |
| :--- | :--- | :--- | :--- |
| **`in`** | 仅 `ForExpr ::= 'for' Pattern 'in' ExprNoStruct Block` | 局部变量、参数、字段、函数、模块名均可使用 | 归属 $T_{\text{end}}$（`CanEndStmt`），**绝不**归属行首续行集 |
| **`by`** | `TypeDecl`/`UnitDecl` 的 `DeriveClause`、`FnDecl`/`PortMember` 的 `EffectClause`、`TypeParamBound` 的能力约束 | 局部变量、参数、字段、函数、模块名均可使用 | 归属 $T_{\text{cont}}$（行首 `by` 抑制 `VS`；若表达式语句以独立标识符 `by` 开头且前一行以 $T_{\text{end}}$ 结束，需显式赋值或加括号以消除歧义） |

### 1.3 严格零容忍禁用清单（Zero-Surface-Debt）

以下符号、关键字与机制在 Gift Core v1.0 永久禁止。词法层与文法层硬拒绝项为单一职责归属，**`MUST NOT`** 在 `gift lint` 中降级为可抑制规则：

| 禁用类别 | 禁用项 | 拒绝层级 | 诊断码（见 `diagnostics_v1.json`） | 规范性替代机制 |
| :--- | :--- | :--- | :--- | :--- |
| **符号/注释** | `@`（属性/注解前缀） | 词法层 | `E-LEX-NO-AT` | 派生用 `by Path(...)`；线缆编号用 `#N`；抑制用 `// gift-lint: allow(...)` |
| **符号/注释** | `;`（显式分号） | 词法层 | `E-LEX-NO-SEMI` | 语句边界完全由第 5 节 ASI Mealy 状态机基于换行符确定性插入 `VS` |
| **符号/注释** | `/* ... */`（块注释） | 词法层 | `E-LEX-NO-BLOCK-COMMENT` | 仅允许单行注释 `//`、`///`、`//!` |
| **符号/注释** | `?.`（可选链操作符） | 词法层 | `E-LEX-NO-OPT-CHAIN` | 使用后缀 `?` 传播、`??` 缺省合并、`match` 及 `\|>` 右侧尾随 `?` 自动抬升 |
| **符号/注释** | `__*`（双下划线标识符） | 词法层 | `E-LEX-DOUBLE-UNDERSCORE` | 文件私有使用单下划线前缀 `_name` |
| **安全/宏/导入** | `unsafe`（非安全逃生舱） | 词法层 | `E-SYN-NO-UNSAFE` | 外部边界与副作用契约一律通过 `port` 声明并受 3-Zone 与证据格管辖 |
| **安全/宏/导入** | 宏调用 `ident!(...)`（表达式、顶层或类型位） | 文法层 | `E-SYN-NO-MACRO` | 封闭式 `by Path(...)` 派生 + 零能力 `Wasm-Det` 纯函数生成器 |
| **安全/宏/导入** | 通配导入 `*`（`bind a.*` / `bind *`） | 文法层 | `E-SYN-WILDCARD-IMPORT` | `TopBindDecl` 仅允许精确路径导入与具名花括号列表导入 |
| **废止遗留词/类型** | `usize`、`isize`（指针宽度整数） | 词法/类型层 | 词法/类型硬拒绝（禁止指针宽度整数） | 一律使用定宽整数 `U8..U128`、`I8..I128`（Zone C 指针用 `PtrInt`） |
| **废止遗留词/类型** | `let`、`mut`、`var`、`if`、`while`、`return`、`async`、`await` | 文法层 | 文法硬拒绝（非 21 词关键字） | 分别对应 `bind`、`when`/`else`、`for`、尾表达式/`break`、`by Effect` |
| **废止可见性语法** | `pub`、`export`、`use`、`as`、`::`、TOML 导出清单双真源 | 文法/模块层 | 文法/可见性硬拒绝（见 §1.5） | 零关键字 4 级可见性格（`_` / `pkg` / `workspace.gift` / `lib.gift`）与 `bind a.b: alias` |

### 1.4 注释词法（仅单行三态）

词法器 `MUST` 仅识别以下三种单行注释（均从起始标记延伸至 `\n` 或 `EOF`，不含 `\n` 本身）：

1. **`//!`（`InnerDocComment`）**：内层模块文档注释，仅允许出现在 `SourceFile` 首个 `TopItem` 之前（归属当前模块/源文件）；出现在首个 `TopItem` 之后的内层文档注释 `MUST` 报错拒绝，`MUST NOT` 被静默丢弃或跨文件收集。
2. **`///`（`OuterDocComment`）**：外层项文档注释，归属紧随其后的声明项（`////` 及以上 4 个连续斜杠视为普通 `LineComment`）。格式化器 `MUST` 保留 `OuterDocComment` 与 `LineComment` 的词元区分。
3. **`//`（`LineComment`）**：普通行注释（含结构化 `// gift-lint: allow(..., reason = "...")` 指令）。

### 1.5 大小写词法二分、命名空间不交性与零关键字可见性矩阵

#### 1.5.1 词法二分与命名空间不交公理

| 词元类别 | 正则定义 | 唯一归属命名空间 | 典型语法角色 |
| :--- | :--- | :--- | :--- |
| **`UpperIdent`** | `[A-Z][A-Za-z0-9_]*` 或 `_[A-Z][A-Za-z0-9_]*` | `TypeNS` | 名义类型、代数和构造器、端口 `port`、单位 `unit`、类型参数 |
| **`LowerIdent`** | `[a-z][A-Za-z0-9_]*` 或 `_[a-z0-9][A-Za-z0-9_]*` | `ValueNS ⊎ ModNS` | 函数、局部变量、顶层常量、字段名、模块名、参数名 |
| **`Underscore`** | `_`（单下划线） | 通配 / 丢弃 / 墓碑 | 模式通配符、忽略绑定、`#k: _` 线缆墓碑 |

- **命名空间严格不交公理**：在任意同一词法作用域 $S$ 中，`MUST` 满足 $\text{ModNS}(S) \cap \text{ValueNS}(S) = \emptyset$；违者报告 `E-RES-MOD-VAL-COLLISION`。
- **零关键字 4 级可见性格**：
  $$\text{private(\_)} \;\sqsubset\; \text{pkg（默认包内可见）} \;\sqsubset\; \text{workspace（\texttt{workspace.gift} 门面导出）} \;\sqsubset\; \text{public（\texttt{lib.gift} 门面导出）}$$

#### 1.5.2 `_` / `_name` / `__name` 全语法位 MECE 判定矩阵

| 语法位置 | 裸 `_` | `_name`（`_[a-z0-9]...` 或 `_[A-Z]...`） | `__name` |
| :--- | :--- | :--- | :--- |
| **顶层 `fn` / `type` / `port` / `unit` / `bind`** | 仅允许 `bind _ = expr`（丢弃求值） | `private(_)` 文件私有；跨文件引用 `MUST` 报 `E-VIS-PRIVATE-ITEM` | `E-LEX-DOUBLE-UNDERSCORE` |
| **记录字段（`FieldDecl`）** | 仅允许 `#k: _`（`FieldTombstone`） | `private(_)` 模块私有字段；外部访问 `MUST` 报 `E-VIS-PRIVATE-FIELD` | `E-LEX-DOUBLE-UNDERSCORE` |
| **代数和变体（`VariantDecl`）** | 仅允许 `#k: _`（`VariantTombstone`） | **禁止**（变体继承父 `type` 可见性，防止破坏外部穷尽 `match`） | `E-LEX-DOUBLE-UNDERSCORE` |
| **端口方法（`PortMember`）** | **禁止** | **禁止**（端口方法继承父 `port` 可见性，防止破坏外部端口实现） | `E-LEX-DOUBLE-UNDERSCORE` |
| **局部 `bind` / 参数 / `Pattern`** | `WildcardPat`（通配丢弃） | 显式未使用的局部绑定（静默未使用变量检查，**非**可见性修饰） | `E-LEX-DOUBLE-UNDERSCORE` |
| **门面文件（`lib.gift` / `workspace.gift`）** | 禁止（`E-VIS-FACADE-NON-EXPORT`） | 禁止重导出私有符号（`E-VIS-FACADE-NON-EXPORT`）；重复导出报 `E-VIS-EXPORT-COLLISION`；公开签名泄漏私有类型报 `E-VIS-LEAK`；清单漂移报 `E-VIS-MANIFEST-DRIFT` | `E-LEX-DOUBLE-UNDERSCORE` |

### 1.6 字面量全集与字符串插值规范

所有字面量在词法层构成严格互斥的 7 类划分：

| 字面量类别 | 精确词法规则 | CST 词元 | 类型与降级契约 |
| :--- | :--- | :--- | :--- |
| **`IntLit`** | `0[xX][0-9a-fA-F](_?[0-9a-fA-F])*` \| `0[bB][01](_?[01])*` \| `0[oO][0-7](_?[0-7])*` \| `[0-9](_?[0-9])*`（禁止尾部 `_`；后紧跟 `..` 或 `.LowerIdent` 时最长匹配在此截断，如 `0..10` 与 `0.abs()`） | `IntLit` | 定宽整数（默认 `I64` 或受上下文约束为 `I8..I128`/`U8..U128`） |
| **`DecLit`** | `[0-9](_?[0-9])* '.' [0-9](_?[0-9])*`（精确小数，不含 `e`/`E`，禁止尾部 `_`） | `DecLit` | 上下文为 `Decimal<S>` 时按小数位数无损降级为精确十进制；浮点上下文中降级为 IEEE 754-2019 `F64`/`F32` |
| **`FloatLit`** | `[0-9](_?[0-9])* ('.' [0-9](_?[0-9])*)? [eE] [+-]? [0-9](_?[0-9])*` | `FloatLit` | IEEE 754-2019 `F64`/`F32`（`CORE-MATH` $\le 0.5$ ULP） |
| **`UnitLit`** | `([0-9](_?[0-9])* ('.' [0-9](_?[0-9])*)?) [a-z][A-Za-z0-9_]*`（数值与单位后缀间禁止 `_`，不支持进制前缀与科学计数） | `UnitLit` | 在首个 `[a-z]` 处切分为 `(IntLit \| DecLit, LowerIdent)` 并绑定至作用域内 `unit` 声明（严禁截断小数位） |
| **`StringLit`** | `"([^"\\\r\0] \| Escape)*"`（无插值纯字符串） | `StringLit` | UTF-8 `Str` |
| **`InterpString`** | 双引号内使用 `\{Expr}` 嵌套插值；词法器维护插值花括号深度栈，单遍 $O(N)$ 切分 | `StringStart`、`StringMid`、`StringEnd` | 降级为 `Str` 片段拼接，`MUST NOT` 丢弃任何子表达式 |
| **`BoolLit`** | `true` \| `false` | `KwTrue` / `KwFalse` | `Bool` |

- **合法转义集**：字符串内仅允许 `\n`、`\r`、`\t`、`\\`、`\"`、`\{`、`\}`、`\0` 与 `\u{HEX{1,6}}`（合法 Unicode 标量值）；其余未定义转义序列 `MUST` 词法拒绝。
- **有符号数值模式**：`Pattern` 允许前置 `-` 修饰数值字面量（如 `-42`、`-3.5`、`-50ms`）作为 `LiteralPat`。

## 2. 顶层左因子化与核心 LL(1) 文法（EBNF）

本文法严格满足 **LL(1)**（表达式内部由第 4 节 18 级 Pratt 解析器承接），`VS` 表示由第 5 节 ASI Mealy 状态机插入的 `VirtualSemi`。完整机检文法同步冻结于 `machine/grammar_21word.ebnf`。

### 2.1 编译单元与顶层声明

```ebnf
SourceFile      ::= InnerDoc* TopItemList? EOF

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

### 2.2 左因子化 `TopBindDecl`（统一导入、门面重导出与顶层常量）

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
TopBindBareUpperTail ::= ('.' UpperIdent)* CtorPatTail? TypeAnnotOpt '=' Expr
TopBindPathUpperTail ::= '.' UpperIdent ('.' UpperIdent)* CtorPatTail? TypeAnnotOpt '=' Expr
                       | CtorPatTail TypeAnnotOpt '=' Expr
                       | '=' Expr
                       | ':' TypeExpr ('=' Expr)?
ImportItemList  ::= ImportItem ImportItemTail
ImportItemTail  ::= ',' ImportItemList? |
ImportItem      ::= LowerIdent (':' LowerIdent)? | UpperIdent (':' UpperIdent)?
```

- `FIRST(TopBindIdentTail)` 三分支首符为 `{ ':' }`、`{ '=' }`、`{ '.' }`，严格两两不交；`ImportItem` 不包含 `*`，在文法层彻底封杀通配导入（`E-SYN-WILDCARD-IMPORT`）。
- **门面别名约束**：在 `TopBindPathUpperTail` 的 `':' TypeExpr ('=' Expr)?` 分支中，若省略 `= Expr`（表示类型导入/门面别名 `bind mod.Type: AliasType`），`TypeExpr` `MUST` 为单个裸 `UpperIdent`，禁止无初始化器的泛型、切片或元组类型表达式。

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

`CheckDecl` 仅接受 `Block` 或 `: Expr` 两种形式，**不存在** `check <cond> else <err>` 语法；且进入 `CheckDecl` 体时循环嵌套深度重置为 `0`（禁止在 `check` 内使用外层循环的 `break`/`continue`）。

### 2.5 语句、块、控制流、`decide` 与循环返回值

```ebnf
Block           ::= '{' BlockItemList? '}'
BlockItemList   ::= BlockItem BlockItemTail
BlockItemTail   ::= VS BlockItemList? |
BlockItem       ::= LocalBindStmt | FnDecl | AlwaysDecl | KeepDecl | NeverDecl | CheckDecl | Expr

LocalBindStmt   ::= 'bind' Pattern TypeAnnotOpt '=' Expr

Pattern         ::= LowerIdent PatternIdentTail?
                  | UpperIdent ('.' UpperIdent)* CtorPatTail?
                  | '_' | Literal | '-' (IntLit | DecLit | FloatLit | UnitLit)
                  | '(' PatternList? ')'
PatternIdentTail::= '.' (LowerIdent '.')* UpperIdent ('.' UpperIdent)* CtorPatTail?

FieldPat        ::= LowerIdent (':' Pattern)?
Literal         ::= IntLit | DecLit | FloatLit | UnitLit | StringLit | 'true' | 'false'
InterpString    ::= StringStart Expr (StringMid Expr)* StringEnd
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

- **`decide` 唯一规范语法**：`DecideExpr ::= 'decide' StringLit?`（无括号关键字表达式，与 `when`/`within` 一致；**禁止**写成函数调用形式 `decide("reason")`，亦禁止在 `decide` 说明串中使用插值表达式）。`decide` 统一连接两个平面：（1）编译期综合平面（`Unique` 自动求解、`Ambiguous` 触发 `E-DECIDE-AMBIGUOUS`/`W-DECIDE-AMBIGUOUS`、`Unsat` 触发 `E-DECIDE-UNSAT`、`FuelExhausted` 触发 `E-DECIDE-FUEL-EXHAUSTED`）；（2）人类审计治理平面（开发期显式签核记录于 `gift.decisions.toml`，生产严格模式对任何未解 `decide` 故障关闭拒绝）。
- **`for ... { break expr } -> T?` 规范**：
  - 若循环体内存在携值 `break expr`（所有携值 `break` 统一收敛为 `T`），则 `ForExpr` 类型为 `T?`（触发 `break expr` 得有值，自然耗尽得空值）；
  - 若仅含无值 `break` 或不含 `break`，则 `ForExpr` 类型为 `Unit`；
  - 同一循环内 `MUST NOT` 混用携值与无值 `break`（`E-TYP-BREAK-MIX`）。
- **`ExprNoStruct` 边界**：在 `when`/`match`/`for`/`within` 条件位中禁止裸结构体字面量与未加括号的块体匿名函数（如 `when (|| { true }) { ... }` 需显式加括号），确保首个 `{` 唯一归属控制流块体。

### 2.6 类型表达式与 `>>` 词元切分律

```ebnf
TypeExpr        ::= TypePath ('<' TypeArgList '>')? '?'?
                  | '[' TypeExpr ']' '?'?
                  | '(' TypeExprList? ')' TypeParenTail
TypeParenTail   ::= '->' ('{' TypePathList '}')? TypeExpr | '?'?
```

定长数组统一写为 `Array<T, N>`（如 `Array<U8, 32>`，`TypeParam ::= UpperIdent TypeParamBound? ('=' TypeArg)?`，`TypeArg ::= TypeExpr | IntLit`），切片写为 `[T]`，全程严格 0 `;`。解析 `TypeArgList` 闭合 `>` 时，若预读到 `>>`、`>>=` 或 `>=`，解析器 `MUST` 逻辑消费首个 `>` 并将剩余 `>`、`>=` 或 `=` 留供外层继续消费。完整左因子化无冲突 EBNF 以 `machine/grammar_21word.ebnf` 为唯一权威。

## 3. 后缀 `.<T>` 泛型实参与 `|>` 右侧尾随 `?` 自动抬升

### 3.1 调用点显式泛型实参 `.<T>`

```ebnf
PostfixOp       ::= '.' ('<' TypeArgList '>' | LowerIdent | UpperIdent | IntLit)
                  | '(' ArgList? ')'
                  | '[' Expr ']'
                  | '?'
```

在 `.` 之后，单词元前瞻 `{ '<' }`、`{ LowerIdent }`、`{ UpperIdent }`、`{ IntLit }` 两两不交。

### 3.2 `|>` 管道右侧尾随 `?` 自动抬升律

当 `lhs |> rhs` 中 `rhs` 顶层节点为 `TryExpr(inner)`（即右侧带有尾随 `?`）时，降级器 `MUST` 将 `?` 抬升至管道求值结果之上，严禁丢失 `lhs`：

$$\text{desugar}(e_1 \mathbin{\texttt{|>}} f\texttt{?}) \equiv (e_1 \mathbin{\texttt{|>}} f)\texttt{?}, \quad \text{desugar}(e_1 \mathbin{\texttt{|>}} f(a_1, \dots, a_k)\texttt{?}) \equiv f(e_1, a_1, \dots, a_k)\texttt{?}$$

非尾随内部 `?`（如 `e1 |> f(x?)`）仅作用于参数 `x`，不触发管道抬升。

## 4. 18 级 Pratt 表达式优先级表

表达式优先级严格冻结为 **18 级**（`bp 1..35`）：

| 级别 | 类别 | 操作符 / 形式 | 结合性 | 绑定力 `(l_bp, r_bp)` | 规范说明 |
| :---: | :--- | :--- | :---: | :---: | :--- |
| **1** | 匿名函数与携值跳出 | `\|\| Expr`、`\|LambdaParamList?\| Expr`、`break Expr?` | 前缀右结合 | `(_, 1)` | 支持无类型标注参数与零参 `\|\|`；允许体内出现赋值表达式 |
| **2** | 赋值与复合赋值 | `=`, `+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `\|=`, `^=`, `<<=`, `>>=` | 非结合 | `(2, 2)` | 仅允许合法左值（`PathExpr \| FieldExpr \| IndexExpr`）；显式拒绝链式赋值（`E-SYN-CHAIN-ASSIGN`） |
| **3** | 缺省合并 | `??` | 右结合 | `(6, 5)` | 低于 `\|>`，使 `a \|> f ?? fb` 解析为 `(a \|> f) ?? fb` |
| **4** | 规范逻辑蕴含 | `==>`, `<==>` | 右结合 | `(8, 7)` | 用于 `always`/`keep`/`never`/`check` 契约 |
| **5** | 逻辑或 | `\|\|` | 左结合 | `(9, 10)` | 短路求值 |
| **6** | 逻辑与 | `&&` | 左结合 | `(11, 12)` | 短路求值 |
| **7** | 相等性比较 | `==`, `!=` | 非结合 | `(13, 13)` | 禁止 `a == b == c` |
| **8** | 序关系比较 | `<`, `<=`, `>`, `>=` | 非结合 | `(15, 15)` | 禁止 `a < b < c` |
| **9** | 管道应用 | `\|>` | 左结合 | `(17, 18)` | 高于比较与逻辑，支持 `x \|> f == 0` 与 §3.2 右侧尾随 `?` 自动抬升 |
| **10** | 范围构造 | `..`, `..=` | 非结合 | `(19, 19)` | 高于 `\|>`，使 `0..10 \|> sum` 无需括号 |
| **11** | 按位或 | `\|` | 左结合 | `(21, 22)` | 仅中缀位置 |
| **12** | 按位异或 | `^` | 左结合 | `(23, 24)` | 中缀 |
| **13** | 按位与 | `&` | 左结合 | `(25, 26)` | 中缀 |
| **14** | 移位 | `<<`, `>>` | 左结合 | `(27, 28)` | 右操作数固定 `U32` |
| **15** | 加减 | `+`, `-` | 左结合 | `(29, 30)` | 中缀 |
| **16** | 乘除取模 | `*`, `/`, `%` | 左结合 | `(31, 32)` | 中缀 |
| **17** | 前缀一元 | `-`, `!`, `~` | 前缀右结合 | `(_, 33)` | `-a.b()?` 解析为 `-(a.b()?)` |
| **18** | 后缀链 | `.field`, `.UpperIdent`, `.0`, `.<T>`, `(args)`, `[idx]`, `?` | 后缀左结合 | `(35, _)` | 自由左结合链式组合（含 `.Variant` 枚举路径） |

## 5. 换行感知 ASI Mealy 状态机（0 `;` 机制）

全前端（解析器与格式化器）`MUST` 共享唯一权威的 ASI Mealy 状态机 $M = (Q, \Sigma, \Gamma, \delta, \lambda, q_0)$：

- **状态集**：$Q = \{ \text{Start}, \text{CanTerm} \} \times \text{DelimStack}$，其中 `DelimStack ::= (Paren | Bracket | Brace)*`（最大嵌套深度有界），初始状态 $q_0 = (\text{Start}, \varepsilon)$。
- **可终止词元集** $T_{\text{end}}$：`LowerIdent`（含 `KwIn`）、`UpperIdent`、`Underscore`（`_`，保障 `#k: _` 墓碑发射 `VS`）、`IntLit`、`DecLit`、`FloatLit`、`UnitLit`、`StringLit`、`StringEnd`、`true`、`false`、`break`、`continue`、`decide`、`)`、`]`、`}`、`?`。
- **精确 10 词元行首续行抑制集** $T_{\text{cont}}$：
  $$T_{\text{cont}} = \{ \texttt{.}, \texttt{|>}, \texttt{??}, \texttt{else}, \texttt{by}, \texttt{->}, \texttt{||}, \texttt{\&\&}, \texttt{==>}, \texttt{<==>} \}$$
  - **严格禁入项**：`-`、`|`、`+`、`*`、`/`、`(`、`[` **`MUST NOT`** 加入 $T_{\text{cont}}$。此举确保 `bind x = a\n-b`（一元负号）与 `foo()\n|x| x + 1`（匿名函数）以及 `f\n(x)` 均确定性插入 `VS` 而绝不误合并；多行算术应将二元运算符置于行尾（行尾运算符使状态保持 `Start` 而自然续行）或置于 `(...)` 括号内。
  - **零参匿名函数规则**：因 `||` 属于 $T_{\text{cont}}$，紧跟 `CanTerm` 表达式之后新起一行书写零参匿名函数 `|| expr` 时，`MUST` 通过 `bind f = || expr` 或外层括号 `(|| expr)` 界定。
- **解析器驱动的泛型闭合 `>` / `>>` 终止律**：`>` 与 `>>` 在预扫描阶段**不**无条件归入 $T_{\text{end}}$ 或 $T_{\text{cont}}$；当解析器消费 `TypeArgList` 的最终闭合 `>`（且无残留切分 `>`）时，若紧随其后为 `Newline` 且栈顶 $\notin \{\text{Paren}, \text{Bracket}\}$ 且下一非 Trivia 词元 $t_{\text{next}} \notin T_{\text{cont}}$，解析器直接合成 `VirtualSemi`。此规则同时保证 `type Grid = Vec<Vec<I64>>\nfn main() {}` 正常断句且 `a >\nb` 正常续行。

### 5.1 穷尽 ASI 状态转移与输出表

| 当前状态 `(Mode, stack.top())` | 输入词元 / 事件 | 下一非 Trivia 词元 $t_{\text{next}}$ | 动作与栈变化 | 发射输出 | 下一状态 |
| :--- | :--- | :--- | :--- | :---: | :--- |
| `(Start, any)` | `Newline` | 任意 | 无 | 无（抑制） | `(Start, stack)` |
| `(CanTerm, Empty \| Brace)` | `Newline` | $t_{\text{next}} \notin T_{\text{cont}}$ | 无 | **`VirtualSemi`** | `(Start, stack)` |
| `(CanTerm, Empty \| Brace)` | `Newline` | $t_{\text{next}} \in T_{\text{cont}}$ | 无 | 无（续行抑制） | `(Start, stack)` |
| `(CanTerm, Paren \| Bracket)` | `Newline` | 任意 | 无 | 无（括号内抑制） | `(CanTerm, stack)` |
| `(any, any)` | `(` / `[` / `{` | — | `stack.push(Paren \| Bracket \| Brace)` | 透传词元 | `(Start, stack')` |
| `(any, matching)` | `)` / `]` / `}` | — | 先执行 `stack.pop()`，成功后再更新状态 | 透传词元 | `(CanTerm, stack')` |
| `(any, mismatch \| Empty)` | `)` / `]` / `}` | — | 栈不弹出，状态不变，记录定界符失配错误 | 错误恢复 | `(Mode, stack)` |
| `(any, any)` | $t \in T_{\text{end}}$（非闭合括号） | — | 无 | 透传词元 | `(CanTerm, stack)` |
| `(any, any)` | 其他非 Trivia 词元（运算符、`,`、`:`、行首关键字等） | — | 无 | 透传词元 | `(Start, stack)` |
| `(any, any)` | 空白 / 注释（Trivia） | — | 无 | 透传 Trivia | `(Mode, stack)` |
| `(CanTerm, Empty \| Brace)` | `EOF` | — | 无 | 隐式语句结束 | `(Start, stack)` |

`VirtualSemi` 为零宽度合成事件，在无损 CST 中不写入任何物理字符。

## 6. 双宿单遍前端架构（`Vec<ParseEvent>` → `CstSink` / `UpqSink`）

核心解析器不直接构建树节点，仅向线性缓冲 `Vec<ParseEvent>`（含 `StartNode { kind, forward_parent }`、`Token { kind, n_raw_tokens }`、`FinishNode`、`Error`、`Tombstone`）追加事件，同一事件流驱动两类宿主：

1. **`CstSink` / `RowanSink`（无损 CST 宿主）**：`CstSink` 为零外部依赖自举无损 CST 宿主（可选启用基于 [`rowan`](https://crates.io/crates/rowan) 的红绿树宿主 `RowanSink`），严格满足 `root.text() == source` 100% 字节无损，供 `gift fmt`、`gift doc`、`gift lint`、`gift-lsp` 与中端降级器消费。
2. **`UpqSink`（结构脊柱与同构校验宿主）**：写入固定 16 字节 `UpqSpineEntry` 与 `GFTSPAN1` `(u32, u32)` 区间，丢弃普通空白与 `//` 行注释，供 `gift fmt` 门禁 3（AST 同构校验）与增量脊柱哈希消费。
3. **错误词元与错误节点严格分离**：`SyntaxKind` `MUST` 将叶级词法错误词元（`ErrorToken`，`is_node() == false`）与复合语法恢复节点（`ErrorNode`，`is_node() == true`）分离，且未归类语法错误 `MUST NOT` 误映射为 `E-SYN-CHAIN-ASSIGN`。

> **21 词极简文法端到端示例（权威机器 EBNF 见 `machine/grammar_21word.ebnf`）**：
> ```gift
> type OrderState = { | #1 Pending | #2 Paid(Decimal<2>) | #3: _ }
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

`gift fmt` 消费规范词法器与 `DelimStack`（禁止标量括号深度近似），并采用 Wadler-Lindig `Doc` IR。所有单行注释节点（`LineComment` / `OuterDocComment` / `InnerDocComment`）均携带固有属性 **`WillBreak = true`**，且该属性沿父 `Group` 向上传播：凡包含 `//` 注释的任意 `Group` `MUST` 强制以 Break 模式排版，绝不允许被压平为 Flat 单行，从数学上杜绝 `//` 吞噬同行后续代码。

### 7.3 `gift fmt` 三重机械门禁

每次 `gift fmt` 输出落盘前（以及 `--check` 与 CI 门禁中）`MUST` 机械校验三项不变量，任一违背均中止写出并报内部错误：

1. **幂等性（Idempotence）**：`fmt(fmt(src)) == fmt(src)` 逐字节全等。
2. **注释守恒（Comment Conservation）**：格式化前后所有 `//`/`///`/`//!` 词元序列（规范化行尾空白后）100% 逐条保序守恒，零丢失、零重复。
3. **AST 同构（AST Isomorphism）**：格式化前后分别经完整解析与 `UpqSink` 生成的规范化语法脊柱拓扑 `MUST` 100% 同构（仅比较原始词元列表不足以捕获跨行 ASI 重结合，严禁替代真拓扑比对）。

### 7.4 `gift doc` 与 5 模式 Doctest 规范边界

- `gift doc` `MUST` 从规范词法器/CST 中提取 `//!`（仅文件头部）与 `///` 文档注释（绝不从多行字符串字面量内部误提取），离线渲染静态 HTML 与 JSON 索引。
- 文档中的 ```` ```gift ```` 代码块支持且仅支持 **5 种互斥的确定性 Doctest 模式**（通过代码块信息串声明，零 `@` 语法；同一代码块声明多个互斥模式或未闭合围栏 `MUST` 报错拒绝）：

| 模式槽位 | 信息串写法 | 执行阶段与能力沙盒 | 通过判定标准 |
| :---: | :--- | :--- | :--- |
| **1** | `gift`（默认，`run`） | 完整编译并在 `port Test` 下执行 | 零编译错误且测试退出码为 `0` |
| **2** | `gift,no_run` | 完整词法、文法、类型、效应、内存与验证检查，不执行 | 零编译错误 |
| **3** | `gift,compile_fail` | 完整编译期检查（可选指定预期诊断码） | `MUST` 编译失败并命中预期诊断码；若编译通过则判 Doctest 失败 |
| **4** | `gift,sim` | 完整编译并在固定种子 `port Sim` 确定性仿真沙盒下执行 | 确定性重放通过且零违规 |
| **5** | `gift,ignore` | 跳过类型检查与执行，但仍执行规范词法校验 | 仅要求通过基础词法合法性校验 |

### 7.5 `gift lint`（4 级规则格与审计化抑制）

- 规则等级严格划分为 4 级：**`allow` / `warn` / `deny` / `forbid`**，统一在项目根 `gift.toml` 的 `[lints]` 表中声明并支持工作区继承。
- 局部单点抑制严禁使用 `@`，`MUST` 使用结构化行注释并按 §7.1 `CommentAttachPass` 规则归属（行尾 `Trailing` 抑制当前行节点，独立行 `Leading` 抑制紧随其后的首个 AST 节点）：
  `// gift-lint: allow(<lint_id>, reason = "<非空理由>")`
- `reason` 字段为必填非空字符串；缺失理由、引用不存在的 `lint_id`、或试图抑制 **`forbid` 级别规则** 或 §1.3 词法/文法硬拒绝项，均 `MUST` 触发 `E-LINT-INVALID-DIRECTIVE`。所有诊断同步支持 OASIS SARIF 2.1.0 输出。
