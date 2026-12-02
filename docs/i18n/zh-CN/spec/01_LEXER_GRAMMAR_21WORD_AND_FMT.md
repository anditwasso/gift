> **语言**: [English](../../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) | **简体中文**
> *注：本文为英文规范性原件的非规范性简体中文参考译本；如有语义歧义，一律以英文规范性原件为准。*

# 01 · 冻结的 21 词词法分析器、LL(1) 文法与无损格式化工具链

> **非规范性中文参考译本**：本文件对应规范性英文原件 [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md)。如存在表述差异，以规范性英文原件为准。

| 元数据 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-CLEAN-SPEC-01` |
| **规范版本** | `Gift Core v1.0`（Clean Spec v1.0 SSOT） |
| **适用范围** | `gift-syntax`（单一词法分析器 SSOT、ASI Mealy 状态机、事件流解析器、`CstSink`/`RowanSink`、`UpqSink`）、`gift fmt`、`gift doc`、`gift lint` |
| **规范用语** | 本文档中的 `MUST`、`MUST NOT`、`SHALL`、`SHOULD` 与 `MAY` 按 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 解释 |

## 1. 词法宪法与冻结的 21 词词汇表

### 1.1 编码、单一词法分析器 SSOT 与字节边界

所有前端工具（解析器、`gift fmt`、`gift doc`、`gift lint` 与模块加载器）`MUST` 消费由单一规范词法分析器（Single Lexer SSOT）产出的记号流或无损 CST，且 `MUST NOT` 维护独立的行级扫描器。

| 字节 / 标量类别 | 精确条件 | 词法动作与规范约束 | 诊断码 |
| :--- | :--- | :--- | :--- |
| **文件长度溢出** | `src.len() > u32::MAX`（> 4 GiB） | 立即中止词法分析，使全部 `GFTSPAN1` 字节区间无损适配 `(u32, u32)` | 硬性词法拒绝（长度溢出） |
| **无效 UTF-8** | 任意无效 UTF-8 字节序列 | 拒绝加载源文件 | 硬性词法拒绝（编码错误） |
| **NUL 字符** | 任意位置出现 `U+0000`（代码、注释、字符串、无效块注释） | 立即拒绝；`MUST NOT` 跳过或吞没 | 硬性词法拒绝（禁止 NUL） |
| **Bidi 控制字符（12 个码位）** | 任意位置出现 `U+061C`、`U+200E`、`U+200F`、`U+202A..=U+202E`、`U+2066..=U+2069`（代码、注释、字符串字面量） | 立即拒绝，并给出指向该 UTF-8 字节区间的诊断跨度 | `E-LEX-BIDI` |
| **行尾符** | `\n` 或 `\r\n` 归一化为单个 `Newline` 记号；拒绝裸 `\r`（未紧跟 `\n` 的 `\r`，包括注释内部） | `gift fmt` 始终输出 LF（`\n`） | `E-LEX-CR` |

### 1.2 冻结的 21 词规范词汇表（`17 + 2 + 2 = 21`）

Gift Core v1.0 的关键字词汇表永久且唯一地冻结为 **21 个关键字（`17 个全局 + 2 个上下文相关 + 2 个仅限循环`）**。早期草案计数（`16 + 4 + 2`、`14 + 3 + 2`）均已废止；本文档与 `machine/grammar_21word.ebnf` 为唯一权威。

所有 ASCII 小写词记号在词法层构成严格的 5 路互斥且完备（MECE）划分：

| 划分槽位 | 数量 | 精确词汇表 | 记号化与作用域规则 |
| :--- | :---: | :--- | :--- |
| **1. 全局保留关键字** | 17 | `type`, `fn`, `port`, `unit`, `bind`, `always`, `keep`, `never`, `when`, `else`, `check`, `match`, `for`, `decide`, `true`, `false`, `within` | 词法分析器发出专用 `SyntaxKind`；在任何位置均 `MUST NOT` 用作 `LowerIdent`、字段名、参数名或模块名 |
| **2. 上下文关键字** | 2 | `in`, `by` | 词法分析器在 $O(1)$ 内发出 `KwIn`/`KwBy`；在解析器、ASI、格式化器与降级中满足 `is_lower_ident_like() == true`；仅在无歧义位置（§1.2.2）作为关键字，其余位置作为普通标识符 |
| **3. 仅限循环关键字** | 2 | `break`, `continue` | 词法分析器发出专用 `SyntaxKind`；仅允许出现在直接或间接外围 `for` 循环体内部；**`MUST NOT` 跨越 `fn`、lambda（`\|\|` / `\|...\|`）或 `check` 边界**；循环外部出现时 `MUST` 发出 `E-SYN-LOOP-CTRL-OUTSIDE` |
| **4. 禁用遗留词** | 闭集 | 见 §1.3（含 `unsafe`、`usize`、`isize`、`let`、`mut`、`if`、`while`、`return`、`pub`、`export`、`use`、`as` 等） | 在词法或文法层硬性拒绝；**无法被 `gift lint` 抑制** |
| **5. 普通小写标识符（`LowerIdent`）** | 其余全部 | `[a-z][A-Za-z0-9_]*` 或 `_[a-z0-9][A-Za-z0-9_]*`（排除槽位 1–4 与 `__*`） | 归属于 `ValueNS ⊎ ModNS` |

#### 1.2.1 将 `within` 提升为全局关键字的 LL(1) 必要性证明

`within` 界定资源、时间或事务预算区域（`within ExprNoStruct Block`）。在表达式起始处（`FIRST(Expr)`），若 `within` 仅为上下文关键字，单记号前瞻（$k = 1$）将无法在不跳过任意层平衡括号扫描尾随 `{` 的情况下区分 `WithinExpr`（`within (timeout) { work() }`）与 `CallExpr`（`within (timeout)`），从而违反 LL(1)。将 `within` 提升为第 17 个全局保留关键字可在整个文法上实现 **0 个 LL(1) 冲突**。

#### 1.2.2 上下文关键字（`in`、`by`）的精确文法位置与 ASI 分类

| 记号 | 关键字触发位置（唯一合法位置） | 普通标识符位置 | ASI 分类（§5） |
| :--- | :--- | :--- | :--- |
| **`in`** | 仅限 `ForExpr ::= 'for' Pattern 'in' ExprNoStruct Block` | 可合法用作局部变量、参数、字段、函数或模块名 | $T_{\text{end}}$（`CanEndStmt`）成员；**绝不**属于 $T_{\text{cont}}$ |
| **`by`** | `TypeDecl`/`UnitDecl` 上的 `DeriveClause`、`FnDecl`/`PortMember` 上的 `EffectClause`、`TypeParamBound` 中的能力约束 | 可合法用作局部变量、参数、字段、函数或模块名 | $T_{\text{cont}}$ 成员（行首 `by` 抑制 `VS`；在 $T_{\text{end}}$ 行之后以标识符 `by` 开头的表达式语句需要显式绑定或括号） |

### 1.3 零容忍禁用表层列表（零表层债务）

以下符号、关键字与构造在 Gift Core v1.0 中永久禁止。词法与文法硬性拒绝具有单一职责，且 **`MUST NOT`** 降级为可抑制的 `gift lint` 规则：

| 类别 | 禁用项 | 拒绝层级 | 诊断码（`diagnostics_v1.json`） | 规范替代方案 |
| :--- | :--- | :--- | :--- | :--- |
| **符号 / 注释** | `@`（属性/注解前缀） | 词法分析器 | `E-LEX-NO-AT` | 派生使用 `by Path(...)`；线标签使用可选 `#N`；lint 抑制使用 `// gift-lint: allow(...)` |
| **符号 / 注释** | `;`（显式分号） | 词法分析器 | `E-LEX-NO-SEMI` | 语句边界由 §5 ASI Mealy 状态机确定性插入 `VS` |
| **符号 / 注释** | `/* ... */`（块注释） | 词法分析器 | `E-LEX-NO-BLOCK-COMMENT` | 仅限单行注释：`//`、`///`、`//!` |
| **符号 / 注释** | `?.`（可选链运算符） | 词法分析器 | `E-LEX-NO-OPT-CHAIN` | 后缀 `?` 传播、`??` 空合并、`match` 以及 `\|>` 上的尾随 `?` 自动提升 |
| **符号 / 注释** | `__*`（双下划线标识符） | 词法分析器 | `E-LEX-DOUBLE-UNDERSCORE` | 文件私有项使用单前导下划线 `_name` |
| **安全 / 宏 / 导入** | `unsafe`（不安全逃逸舱口） | 词法分析器 | `E-SYN-NO-UNSAFE` | 外部边界与副作用在三区制（Zone A / B / C）选择性控制下通过 `port` 声明 |
| **安全 / 宏 / 导入** | 宏调用 `ident!(...)`（表达式、顶层或类型位置） | 文法 | `E-SYN-NO-MACRO` | 封闭式 `by Path(...)` 派生 + 零能力 `Wasm-Det` 纯生成器 |
| **安全 / 宏 / 导入** | 通配符导入 `*`（`bind a.*` / `bind *`） | 文法 | `E-SYN-WILDCARD-IMPORT` | `TopBindDecl` 仅允许精确路径与显式花括号导入列表 |
| **已废止遗留词 / 类型** | `usize`、`isize`（指针宽度整数） | 词法 / 类型 | 硬性拒绝（禁止指针宽度整数） | 规范 `Int`（64 位领域整数）或显式定宽 `U8..U128`、`I8..I128`（Zone C 中使用 `PtrInt`） |
| **已废止遗留词 / 类型** | `let`、`mut`、`var`、`if`、`while`、`return`、`async`、`await` | 文法 | 硬性拒绝（非 21 词关键字） | `bind`、`when`/`else`、`for`、尾表达式/`break`、`by Effect` |
| **已废止可见性语法** | `pub`、`export`、`use`、`as`、`::`、双源 TOML 导出列表 | 文法 / 模块 | 硬性拒绝（见 §1.5） | 零关键字四层可见性格（`_` / `pkg` / `workspace.gift` / `lib.gift`）与 `bind a.b: alias` |

### 1.4 注释词法（仅限单行三态）

词法分析器 `MUST` 仅识别以下三种单行注释形式（每种从起始定界符延伸至 `\n` 或 `EOF`，不含 `\n` 本身）：

1. **`//!`（`InnerDocComment`）**：内部模块文档注释，仅允许出现在 `SourceFile` 第一个 `TopItem` 之前。任何出现在首个 `TopItem` 之后的 `//!` `MUST` 被拒绝，且 `MUST NOT` 跨文件静默丢弃或合并。
2. **`///`（`OuterDocComment`）**：外部项文档注释，附着于紧随其后的声明（`////` 或更多连续斜杠按普通 `LineComment` 词法化）。格式化器 `MUST` 保留 `OuterDocComment` 与 `LineComment` 的记号区分。
3. **`//`（`LineComment`）**：普通行注释（包括结构化的 `// gift-lint: allow(..., reason = "...")` 指令）。

### 1.5 大小写划分词法分区、命名空间互斥性与零关键字可见性矩阵

#### 1.5.1 词法分区与命名空间互斥公理

| 记号类别 | 正则定义 | 唯一命名空间 | 典型句法角色 |
| :--- | :--- | :--- | :--- |
| **`UpperIdent`** | `[A-Z][A-Za-z0-9_]*` 或 `_[A-Z][A-Za-z0-9_]*` | `TypeNS` | 名义类型、和类型构造器、`port`、`unit`、类型参数 |
| **`LowerIdent`** | `[a-z][A-Za-z0-9_]*` 或 `_[a-z0-9][A-Za-z0-9_]*` | `ValueNS ⊎ ModNS` | 函数、局部变量、顶层常量、字段、模块、参数 |
| **`Underscore`** | `_`（单下划线） | 通配符 / 丢弃 / 墓碑 | 通配模式、忽略绑定、`#k: _` 线协议墓碑 |

- **严格命名空间互斥公理**：在任意单一词法作用域 $S$ 内，$\text{ModNS}(S) \cap \text{ValueNS}(S) = \emptyset$ `MUST` 成立；冲突发出 `E-RES-MOD-VAL-COLLISION`。
- **零关键字四层可见性格**：
  $$\text{private(\_)} \;\sqsubset\; \text{pkg (package-internal default)} \;\sqsubset\; \text{workspace (\texttt{workspace.gift} facade export)} \;\sqsubset\; \text{public (\texttt{lib.gift} facade export)}$$

#### 1.5.2 `_` / `_name` / `__name` 完整句法 MECE 矩阵

| 句法位置 | 裸 `_` | `_name`（`_[a-z0-9]...` 或 `_[A-Z]...`） | `__name` |
| :--- | :--- | :--- | :--- |
| **顶层 `fn` / `type` / `port` / `unit` / `bind`** | 仅允许在 `bind _ = expr` 中（丢弃求值） | `private(_)` 文件私有；跨文件引用 `MUST` 发出 `E-VIS-PRIVATE-ITEM` | `E-LEX-DOUBLE-UNDERSCORE` |
| **记录字段（`FieldDecl`）** | 仅允许作为 `#k: _`（`FieldTombstone`） | `private(_)` 模块私有字段；外部访问 `MUST` 发出 `E-VIS-PRIVATE-FIELD` | `E-LEX-DOUBLE-UNDERSCORE` |
| **和类型变体（`VariantDecl`）** | 仅允许作为 `#k: _`（`VariantTombstone`） | **禁止**（变体继承父 `type` 可见性以保持外部完备 `match`） | `E-LEX-DOUBLE-UNDERSCORE` |
| **端口方法（`PortMember`）** | **禁止** | **禁止**（端口方法继承父 `port` 可见性） | `E-LEX-DOUBLE-UNDERSCORE` |
| **局部 `bind` / 参数 / `Pattern`** | `WildcardPat`（通配丢弃） | 显式未使用的局部绑定（抑制未使用变量 lint；**非**可见性修饰符） | `E-LEX-DOUBLE-UNDERSCORE` |
| **门面文件（`lib.gift` / `workspace.gift`）** | 禁止（`E-VIS-FACADE-NON-EXPORT`） | 禁止重导出私有符号（`E-VIS-FACADE-NON-EXPORT`）；重复导出发出 `E-VIS-EXPORT-COLLISION`；公共签名泄露私有类型发出 `E-VIS-LEAK`；清单漂移发出 `E-VIS-MANIFEST-DRIFT` | `E-LEX-DOUBLE-UNDERSCORE` |

### 1.6 完整字面量全集与字符串插值

所有字面量严格划分为 7 个互斥词法类别：

| 字面量类别 | 精确词法规则 | CST 记号 | 定型与降级契约 |
| :--- | :--- | :--- | :--- |
| **`IntLit`** | `0[xX][0-9a-fA-F](_?[0-9a-fA-F])*` \| `0[bB][01](_?[01])*` \| `0[oO][0-7](_?[0-7])*` \| `[0-9](_?[0-9])*`（禁止尾随 `_`；最长匹配在 `..` 或 `.LowerIdent` 前停止，例如 `0..10` 与 `0.abs()`） | `IntLit` | 定宽整数（默认 `Int` / `I64`，或按上下文定型为 `I8..I128`/`U8..U128`） |
| **`DecLit`** | `[0-9](_?[0-9])* '.' [0-9](_?[0-9])*`（无 `e`/`E` 的精确十进制，禁止尾随 `_`） | `DecLit` | 在十进制上下文中无损降级为 `Decimal<S>`，或在浮点上下文中降级为 IEEE 754-2019 `F64`/`F32` |
| **`FloatLit`** | `[0-9](_?[0-9])* ('.' [0-9](_?[0-9])*)? [eE] [+-]? [0-9](_?[0-9])*` | `FloatLit` | IEEE 754-2019 `F64`/`F32`（`CORE-MATH` $\le 0.5$ ULP） |
| **`UnitLit`** | `([0-9](_?[0-9])* ('.' [0-9](_?[0-9])*)?) [a-z][A-Za-z0-9_]*`（数字与后缀之间无 `_`；无进制前缀或科学计数法） | `UnitLit` | 在首个 `[a-z]` 处拆分为 `(IntLit \| DecLit, LowerIdent)` 并绑定至作用域内 `unit` 声明，不截断小数位 |
| **`StringLit`** | `"([^"\\\r\0] \| Escape)*"`（无插值的普通字符串） | `StringLit` | UTF-8 `Str` |
| **`InterpString`** | 含嵌套 `\{Expr}` 插值的双引号字符串；词法分析器在单遍 $O(N)$ 扫描中维护插值花括号深度栈 | `StringStart`, `StringMid`, `StringEnd` | 降级为 `Str` 分段拼接；`MUST NOT` 丢弃任何子表达式 |
| **`BoolLit`** | `true` \| `false` | `KwTrue` / `KwFalse` | `Bool` |

- **合法转义集**：字符串内部仅允许 `\n`、`\r`、`\t`、`\\`、`\"`、`\{`、`\}`, `\0` 与 `\u{HEX{1,6}}`（合法 Unicode 标量值）；任何其他转义序列 `MUST` 在词法层拒绝。
- **带符号数值模式**：`Pattern` 允许在数值字面量前使用前缀一元 `-`（如 `-42`、`-3.5`、`-50ms`）作为 `LiteralPat`。

## 2. 顶层左因子提取与核心 LL(1) 文法（EBNF）

本文法严格满足 **LL(1)**（表达式由 §4 的 18 级 Pratt 解析器解析）。`VS` 表示 §5 ASI Mealy 状态机发出的零宽度 `VirtualSemi`。经机器检查的完整 EBNF 冻结于 `machine/grammar_21word.ebnf`。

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

### 2.2 左因子化 `TopBindDecl`（统一导入、门面重导出与顶层绑定）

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

- `FIRST(TopBindIdentTail)` 的三个分支以两两互斥的记号集 `{ ':' }`、`{ '=' }`、`{ '.' }` 起始；`ImportItem` 排除 `*`，从而在文法层消除通配符导入（`E-SYN-WILDCARD-IMPORT`）。
- **门面别名约束**：在 `TopBindPathUpperTail` 的 `':' TypeExpr ('=' Expr)?` 分支中，当省略 `= Expr`（类型导入 / 门面别名 `bind mod.Type: AliasType`）时，`TypeExpr` `MUST` 为单个裸 `UpperIdent`。

### 2.3 `type` 声明：可选 `#N` 线标签、`#k: _` 墓碑与 `by` 派生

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

### 2.4 函数、端口、量纲单位与规范契约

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

AlwaysDecl      ::= 'always' (LowerIdent ':' Expr | ':'? Expr)
KeepDecl        ::= 'keep'   (LowerIdent ':' Expr | ':'? Expr)
NeverDecl       ::= 'never'  (LowerIdent ':' Expr | ':'? Expr)
CheckDecl       ::= 'check'  LowerIdent? (Block | ':' Expr)
```

`CheckDecl` 仅接受 `Block` 或 `: Expr`（**无** `check <cond> else <err>` 形式）；进入 `CheckDecl` 体时循环嵌套深度重置为 `0`（`check` 内部禁止使用外层 `break`/`continue`）。

### 2.5 语句、块、控制流、`decide` 与循环返回值

```ebnf
Block           ::= '{' BlockItemList? '}'
BlockItemList   ::= BlockItem BlockItemTail
BlockItemTail   ::= VS BlockItemList? |
BlockItem       ::= LocalBindStmt | FnDecl | AlwaysDecl | KeepDecl | NeverDecl | CheckDecl | Expr

LocalBindStmt   ::= 'bind' Pattern TypeAnnotOpt '=' Expr

Pattern         ::= OrPattern
OrPattern       ::= AtomPattern ('|' AtomPattern)*
AtomPattern     ::= LowerIdent PatternIdentTail?
                  | UpperIdent ('.' UpperIdent)* CtorPatTail?
                  | '.' UpperIdent CtorPatTail?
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

- **规范 `decide` 语法**：`DecideExpr ::= 'decide' StringLit?`（与 `when`/`within` 一致的无括号关键字表达式；禁止函数调用语法 `decide("reason")` 以及在 `decide` 中使用插值字符串）。`decide` 桥接两个平面：（1）编译期综合（`Unique` 自动修补、`Ambiguous` -> `E-DECIDE-AMBIGUOUS`/`W-DECIDE-AMBIGUOUS`、`Unsat` -> `E-DECIDE-UNSAT`、`FuelExhausted` -> `E-DECIDE-FUEL-EXHAUSTED`）；（2）人类审计治理（`gift.decisions.toml`，生产严格模式对任何未消解的 `decide` 故障关闭）。
- **`for ... { break expr } -> T?` 定型**：
  - 若循环体包含带值的 `break expr`（全部合一至 `T`），则 `ForExpr` 具有类型 `T?`（跳出时为 `Some(v)`，自然耗尽时为 `None`）。
  - 若循环仅包含裸 `break` 或不含 `break`，则 `ForExpr` 具有类型 `Unit`。
  - 在同一循环内混用裸 `break` 与带值 `break` `MUST` 发出 `E-TYP-BREAK-MIX`。
- **`ExprNoStruct` 边界**：在 `when`/`match`/`for`/`within` 条件位置禁止裸结构体字面量与无括号块体 lambda（请写作 `when (|| { true }) { ... }`），从而保证首个 `{` 无歧义地开启控制流块体。

### 2.6 类型表达式与 `>>` 记号拆分法则

```ebnf
TypeExpr        ::= TypePath ('<' TypeArgList '>')? '?'?
                  | '[' TypeExpr ']' '?'?
                  | '(' TypeExprList? ')' TypeParenTail
TypeParenTail   ::= '->' ('{' TypePathList '}')? TypeExpr | '?'?
```

定长数组写作 `Array<T, N>`（如 `Array<U8, 32>`，`TypeArg ::= TypeExpr | IntLit`），切片写作 `[T]`，严格零 `;`。当以 `>` 闭合 `TypeArgList` 时，若前瞻记号为 `>>`、`>>=` 或 `>=`，解析器 `MUST` 在逻辑上消费前导 `>`，并将剩余部分（`>`、`>=` 或 `=`）留给外围构造。

### 2.7 纯意图表层人体工程学（零新关键字，0 个 LL(1) 冲突）

所有纯意图人体工程学特性均严格运行于冻结的 21 词 LL(1) 文法之内，实现 `+0` 关键字与 `+0` Wall-2 TCB 膨胀：

1. **规范 `Int` 领域整数别名**：`Int` 是标准的纯意图有符号 64 位整数别名（等价降级为 `I64`），同时仍保留显式定宽 `I8..I128` / `U8..U128` 用于二进制协议与 FFI。
2. **可选 `#1..#N` 线标签**：纯意图记录与和类型中的字段和变体线标签（`#1`、`#2`、...）为可选项；省略时自动按声明顺序合成确定性索引。仅当固定线协议兼容模式或声明 `#k: _` 墓碑时才需显式 `#k` 标签。
3. **匿名契约**：`always`、`keep` 与 `never` 上的契约标签为可选项（`always: Expr` / `always Expr`、`keep: Expr` / `keep Expr`、`never: Expr` / `never Expr`），与命名契约（`always positive: x > 0`）并存。
4. **函数式记录展开（`{ ..base, ... }`）**：记录构造支持展开优先更新 `TypeName { ..base, field: new_val }`，在不修改 `base` 的前提下复制未修改字段。
5. **多态 `print(...)`**：`print(x)` 按实参类型在整数（`PrintI64`）、布尔值与 UTF-8 字符串（`WriteStdout`）间静态分派，消除面向用户代码中的底层 `print_i64` 样板。
6. **前导点 `.Variant` 简写**：在类型导向的表达式与模式位置（如 `match` 分支、返回值、实参），`.Variant` 无歧义地解析至期望的和类型，无需重复 `UpperIdent` 前缀。
7. **`A | B` 匹配或模式**：`MatchArm` 模式支持 `|` 交替（`Pattern ::= AtomPattern ('|' AtomPattern)*`），无需复制分支体即可归并等价情况。
8. **前缀一元 `-`**：第 17 级前缀一元 `-`（`(_, 33)`）与带符号数值模式（`-42`、`-3.5`、`-50ms`）为一等公民，且 `-` 严格排除于 $T_{\text{cont}}$ 之外，使换行分隔的一元负号绝不会误连为二元减法。

## 3. 后缀 `.<T>` 泛型实参与 `|>` 尾随 `?` 自动提升

### 3.1 调用点显式泛型实参 `.<T>`

```ebnf
PostfixOp       ::= '.' ('<' TypeArgList '>' | LowerIdent | UpperIdent | IntLit)
                  | '(' ArgList? ')'
                  | '[' Expr ']'
                  | '?'
```

紧随 `.` 之后，单记号前瞻集合 `{ '<' }`、`{ LowerIdent }`、`{ UpperIdent }` 与 `{ IntLit }` 两两互斥。

### 3.2 `|>` 右侧尾随 `?` 自动提升法则

当 `lhs |> rhs` 的右侧顶层具有 `TryExpr(inner)`（尾随 `?`）时，降级过程 `MUST` 将 `?` 提升至管道调用结果之上，使 `lhs` 绝不被丢弃：

$$\text{desugar}(e_1 \mathbin{\texttt{|>}} f\texttt{?}) \equiv (e_1 \mathbin{\texttt{|>}} f)\texttt{?}, \quad \text{desugar}(e_1 \mathbin{\texttt{|>}} f(a_1, \dots, a_k)\texttt{?}) \equiv f(e_1, a_1, \dots, a_k)\texttt{?}$$

内部非尾随 `?`（如 `e1 |> f(x?)`）仅作用于参数 `x`，不触发管道提升。

## 4. 18 级 Pratt 表达式优先级表

表达式优先级严格冻结为 **18 级**（`bp 1..35`）：

| 级别 | 类别 | 运算符 / 形式 | 结合性 | 绑定力 `(l_bp, r_bp)` | 规范说明 |
| :---: | :--- | :--- | :---: | :---: | :--- |
| **1** | Lambda 与带值 Break | `\|\| Expr`, `\|LambdaParamList?\| Expr`, `break Expr?` | 前缀右结合 | `(_, 1)` | 支持无类型参数与零参数 `\|\|`；允许体内部赋值 |
| **2** | 赋值与复合赋值 | `=`, `+=`, `-=`, `*=`, `/=`, `%=`, `&=`, `\|=`, `^=`, `<<=`, `>>=` | 不结合 | `(2, 2)` | 仅限合法左值（`PathExpr \| FieldExpr \| IndexExpr`）；拒绝链式赋值（`E-SYN-CHAIN-ASSIGN`） |
| **3** | Null/Option 合并 | `??` | 右结合 | `(6, 5)` | 低于 `\|>`，故 `a \|> f ?? fb` 解析为 `(a \|> f) ?? fb` |
| **4** | 契约蕴含 | `==>`, `<==>` | 右结合 | `(8, 7)` | 用于 `always`/`keep`/`never`/`check` 契约 |
| **5** | 逻辑或 | `\|\|` | 左结合 | `(9, 10)` | 短路求值 |
| **6** | 逻辑与 | `&&` | 左结合 | `(11, 12)` | 短路求值 |
| **7** | 相等比较 | `==`, `!=` | 不结合 | `(13, 13)` | 拒绝 `a == b == c` |
| **8** | 序比较 | `<`, `<=`, `>`, `>=` | 不结合 | `(15, 15)` | 拒绝 `a < b < c` |
| **9** | 管道应用 | `\|>` | 左结合 | `(17, 18)` | 高于比较/逻辑（`x \|> f == 0`）；支持 §3.2 尾随 `?` 自动提升 |
| **10** | 区间构造 | `..`, `..=` | 不结合 | `(19, 19)` | 高于 `\|>`，故 `0..10 \|> sum` 无需括号 |
| **11** | 按位或 | `\|` | 左结合 | `(21, 22)` | 仅限中缀位置 |
| **12** | 按位异或 | `^` | 左结合 | `(23, 24)` | 中缀 |
| **13** | 按位与 | `&` | 左结合 | `(25, 26)` | 中缀 |
| **14** | 移位 | `<<`, `>>` | 左结合 | `(27, 28)` | 右操作数固定为 `U32` |
| **15** | 加 / 减 | `+`, `-` | 左结合 | `(29, 30)` | 中缀 |
| **16** | 乘 / 除 / 取余 | `*`, `/`, `%` | 左结合 | `(31, 32)` | 中缀 |
| **17** | 前缀一元 | `-`, `!`, `~` | 前缀右结合 | `(_, 33)` | `-a.b()?` 解析为 `-(a.b()?)` |
| **18** | 后缀链 | `.field`, `.UpperIdent`, `.0`, `.<T>`, `(args)`, `[idx]`, `?` | 后缀左结合 | `(35, _)` | 自由左结合链式调用（含 `.Variant` 枚举路径） |

## 5. 换行感知 ASI Mealy 状态机（零 `;` 机制）

整个前端（解析器与格式化器）`MUST` 共享唯一的权威 ASI Mealy 状态机 $M = (Q, \Sigma, \Gamma, \delta, \lambda, q_0)$：

- **状态集**：$Q = \{ \text{Start}, \text{CanTerm} \} \times \text{DelimStack}$，其中 `DelimStack ::= (Paren | Bracket | Brace)*`（有界嵌套深度），初始状态为 $q_0 = (\text{Start}, \varepsilon)$。
- **语句终止记号集** $T_{\text{end}}$：`LowerIdent`（含 `KwIn`）、`UpperIdent`、`Underscore`（`_`，确保 `#k: _` 墓碑发出 `VS`）、`IntLit`、`DecLit`、`FloatLit`、`UnitLit`、`StringLit`、`StringEnd`、`true`、`false`、`break`、`continue`、`decide`、`)`、`]`、`}`、`?`。
- **精确 10 记号行首续行集** $T_{\text{cont}}$：
  $$T_{\text{cont}} = \{ \texttt{.}, \texttt{|>}, \texttt{??}, \texttt{else}, \texttt{by}, \texttt{->}, \texttt{||}, \texttt{\&\&}, \texttt{==>}, \texttt{<==>} \}$$
  - **严格排除记号**：`-`、`|`、`+`、`*`、`/`、`(` 与 `[` **`MUST NOT`** 加入 $T_{\text{cont}}$。这保证了 `bind x = a\n-b`（一元负号）、`foo()\n|x| x + 1`（lambda）与 `f\n(x)` 确定性地插入 `VS`，而不会错误合并。多行二元算术将运算符置于行尾（保持 `Start` 状态）或置于 `(...)` 内。
  - **零参数 Lambda 规则**：由于 `||` 属于 $T_{\text{cont}}$，紧随 `CanTerm` 表达式之后的新行上的零参数 lambda `|| expr` `MUST` 通过 `bind f = || expr` 或 `(|| expr)` 界定。
- **解析器驱动的泛型闭合 `>` / `>>` 终止法则**：在预扫描阶段不将 `>` 与 `>>` 无条件放入 $T_{\text{end}}$ 或 $T_{\text{cont}}$；当解析器消费 `TypeArgList` 的最终闭合 `>`（无剩余拆分 `>`）且其后紧跟 `Newline`，同时 `stack.top() ∉ {Paren, Bracket}` 且 $t_{\text{next}} \notin T_{\text{cont}}$ 时，解析器合成 `VirtualSemi`。这使得 `type Grid = Vec<Vec<Int>>\nfn main() {}` 能干净终止，而 `a >\nb` 能干净续行。

### 5.1 完备 ASI 迁移与输出表

| 当前状态 `(Mode, stack.top())` | 输入记号 / 事件 | 下一非 Trivia 记号 $t_{\text{next}}$ | 动作与栈迁移 | 发出输出 | 下一状态 |
| :--- | :--- | :--- | :--- | :---: | :--- |
| `(Start, any)` | `Newline` | 任意 | 无 | 无（抑制） | `(Start, stack)` |
| `(CanTerm, Empty \| Brace)` | `Newline` | $t_{\text{next}} \notin T_{\text{cont}}$ | 无 | **`VirtualSemi`** | `(Start, stack)` |
| `(CanTerm, Empty \| Brace)` | `Newline` | $t_{\text{next}} \in T_{\text{cont}}$ | 无 | 无（续行） | `(Start, stack)` |
| `(CanTerm, Paren \| Bracket)` | `Newline` | 任意 | 无 | 无（定界符内） | `(CanTerm, stack)` |
| `(any, any)` | `(` / `[` / `{` | — | `stack.push(Paren \| Bracket \| Brace)` | 透传记号 | `(Start, stack')` |
| `(any, matching)` | `)` / `]` / `}` | — | `stack.pop()`，然后更新模式 | 透传记号 | `(CanTerm, stack')` |
| `(any, mismatch \| Empty)` | `)` / `]` / `}` | — | 不出栈，保留模式，记录定界符失配 | 错误恢复 | `(Mode, stack)` |
| `(any, any)` | $t \in T_{\text{end}}$（非闭合定界符） | — | 无 | 透传记号 | `(CanTerm, stack)` |
| `(any, any)` | 其他非 trivia 记号（运算符、`,`、`:`、行首关键字） | — | 无 | 透传记号 | `(Start, stack)` |
| `(any, any)` | 空白 / 注释（Trivia） | — | 无 | 透传 trivia | `(Mode, stack)` |
| `(CanTerm, Empty \| Brace)` | `EOF` | — | 无 | 隐式语句结束 | `(Start, stack)` |

`VirtualSemi` 是零宽度合成事件，不向无损 CST 写入任何物理字节。

## 6. 双汇单遍前端架构（`Vec<ParseEvent>` -> `CstSink` / `UpqSink`）

核心解析器不直接构造树节点，而是将事件追加到扁平的 `Vec<ParseEvent>`（`StartNode { kind, forward_parent }`、`Token { kind, n_raw_tokens }`、`FinishNode`、`Error`、`Tombstone`），由同一事件流驱动两个汇：

1. **`CstSink` / `RowanSink`（无损 CST 汇）**：`CstSink` 是零外部依赖的自举无损 CST 汇（带可选 [`rowan`](https://crates.io/crates/rowan) 红绿树后端 `RowanSink`），严格满足逐字节 `root.text() == source`，服务于 `gift fmt`、`gift doc`、`gift lint`、`gift-lsp` 与中端降级。
2. **`UpqSink`（结构主干与同构汇）**：发出固定 16 字节的 `UpqSpineEntry` 记录与 `GFTSPAN1` `(u32, u32)` 跨度，同时丢弃空白与 `//` 注释，供给 `gift fmt` Gate 3（AST 同构验证）与增量主干哈希。
3. **错误记号与错误节点的严格分离**：`SyntaxKind` `MUST` 将叶子词法错误记号（`ErrorToken`，`is_node() == false`）与复合语法恢复节点（`ErrorNode`，`is_node() == true`）分离；未分类语法错误 `MUST NOT` 误映射至 `E-SYN-CHAIN-ASSIGN`。

> **端到端 21 词纯意图示例（规范机器 EBNF：`machine/grammar_21word.ebnf`）**：
> ```gift
> type OrderState = { | Pending | Paid(Decimal<2>) }
> fn settle(s: OrderState, cap: Ledger) -> Outcome4 by Ledger {
>   always: s != .Pending
>   within GasBudget(1000) { cap.commit(s) }
> }
> ```

## 7. 三槽 Trivia 附着、`WillBreak` 与无损格式化 / 文档 / Lint 工具链

### 7.1 三槽 Trivia 附着法则（尾随 / 前导 / 悬空）

`CommentAttachPass` 在单次 CST 遍历中确定性地将每条注释分配至三个互斥槽位之一：

1. **尾随（Trailing）**：在语法节点 $N_{\text{prev}}$ 之后同一物理行上出现（中间无 `\n`）-> 附着于 $N_{\text{prev}}$ 的 `trailing_comments`。
2. **前导（Leading）**：独立成行且同一容器内存在后续同级节点 $N_{\text{next}}$ -> 附着于 $N_{\text{next}}$ 的 `leading_comments`（`///` 直接固定至其目标声明）。
3. **悬空（Dangling）**：出现在空容器 `{ }`/`( )`/`[ ]` 内或文件末尾 -> 附着于外围容器或 `SourceFile` 的 `dangling_comments`。

### 7.2 防止 `//` 吞没代码的 `WillBreak` 不变量

`gift fmt` 使用 Wadler-Lindig `Doc` IR 并消费规范词法分析器与 `DelimStack`（禁止标量括号深度近似）。每个单行注释节点（`LineComment`、`OuterDocComment`、`InnerDocComment`）均携带内禀属性 **`WillBreak = true`**，该属性向上传播至每个外围 `Group`：任何包含 `//` 注释的 `Group` `MUST` 以换行（Break）模式排版，绝不可压平为单行，从而在数学上消除 `//` 注释吞没尾随代码的问题。

### 7.3 `gift fmt` 三重机械闸门

在将格式化输出写入磁盘前（以及在 `--check` / CI 模式下），`gift fmt` `MUST` 机械验证三条不变量，任一违例即以内部错误中止：

1. **幂等性**：`fmt(fmt(src)) == fmt(src)` 逐字节相等。
2. **注释守恒**：全部 `//`/`///`/`//!` 注释记号的有序序列（经尾随空白归一化后）100% 保留，零丢失、零重复。
3. **AST 同构性**：格式化前后经完整重解析 + `UpqSink` 产出的规范语法主干拓扑 `MUST` 100% 同构（仅靠原始记号列表对比无法捕获跨行 ASI 重结合，禁止用作替代）。

### 7.4 `gift doc` 与 5 模式确定性文档测试边界

- `gift doc` `MUST` 直接从规范词法分析器/CST 中提取 `//!`（仅限文件头）与 `///` 文档注释（绝不从多行字符串字面量内部提取），渲染离线静态 HTML 与 JSON 索引。
- 文档注释中的围栏 ```` ```gift ```` 块仅支持通过围栏信息字符串声明的 **5 种互斥确定性文档测试（Doctest）模式**（零 `@` 语法；组合互斥模式或未闭合围栏 `MUST` 被拒绝）：

| 模式槽 | 围栏信息字符串 | 执行阶段与能力沙箱 | 通过标准 |
| :---: | :--- | :--- | :--- |
| **1** | `gift`（默认，`run`） | 在 `port Test` 下完整编译并执行 | 零编译错误且退出码为 `0` |
| **2** | `gift,no_run` | 完整词法、语法、类型、效应、内存与验证检查；不执行 | 零编译错误 |
| **3** | `gift,compile_fail` | 完整编译期检查（可选预期诊断码） | `MUST` 编译失败且匹配预期诊断码；干净编译则文档测试失败 |
| **4** | `gift,sim` | 在带种子的 `port Sim` 确定性仿真沙箱内完整编译并执行 | 确定性回放以零违例通过 |
| **5** | `gift,ignore` | 跳过类型检查与执行，仍运行规范词法分析 | 通过词法合法性检查 |

### 7.5 `gift lint`（四层规则格与受审计抑制）

- Lint 严重级别严格划分为 4 层：**`allow` / `warn` / `deny` / `forbid`**，在工作区/包根 `gift.toml` `[lints]` 表中声明并支持工作区继承。
- 局部单点抑制禁止 `@`，且 `MUST` 使用按 §7.1 `CommentAttachPass` 附着的结构化行注释（`Trailing` 抑制当前行节点；`Leading` 抑制紧随其后的 AST 节点）：
  `// gift-lint: allow(<lint_id>, reason = "<non-empty rationale>")`
- `reason` 为必填且非空；省略 `reason`、引用未知 `lint_id`，或企图抑制 **`forbid` 级别规则**或任意 §1.3 硬性词法/文法拒绝，均 `MUST` 发出 `E-LINT-INVALID-DIRECTIVE`。所有诊断均支持 OASIS SARIF 2.1.0 输出。
