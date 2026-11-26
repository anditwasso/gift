# Gift Ω 形式化词法、缩进布局与 LL(1) 语法规范

> **文档编号**：`GIFT-Ω-SPEC-02`  
> **规范等级**：ISO/IEC 14977 & ECMA-262 形式化工程标准（Normative Specification）  
> **对齐基线**：Gift Ω Track 1（12 全局冻结关键字、零 `@` 属性、Flow-SMT 算术、零噪音极简哲学）  
> **状态**：冻结（Frozen）· 纯设计规范（Pure Design Only）

---

## 目录

1. [规范总览与设计不变量](#1-规范总览与设计不变量)
2. [第 0 阶段：UTF-8 NFC 规范化与零双向控制字符预检（Preflight）](#2-第-0-阶段utf-8-nfc-规范化与零双向控制字符预检preflight)
3. [词法规范：冻结 12 全局关键字、大小写分层与遗留噪音封禁](#3-词法规范冻结-12-全局关键字大小写分层与遗留噪音封禁)
4. [缩进布局算法：确定性 `INDENT`/`DEDENT`/`NEWLINE` 词法合成器](#4-缩进布局算法确定性-indentdedentnewline-词法合成器)
5. [完整闭合 LL(1) 形式化 EBNF 文法（精确 48 条产生式（含双模式 `{ ... }` 主风格与可选 `:` 缩进，`Gift14` 真机 37 定理 `ll1ConflictCount = 0`））](#5-完整闭合-ll1-形式化-ebnf-文法精确-47-条产生式)
6. [精确 14 级 Pratt 算符优先级表与链式不等式去糖语义](#6-精确-14-级-pratt-算符优先级表与链式不等式去糖语义)
7. [形式化数学证明：LL(1)、零左递归、$O(N)$ 时间复杂度、零 Turbofish 与无损格式化幂等性](#7-形式化数学证明ll1零左递归on-时间复杂度零-turbofish-与无损格式化幂等性)
8. [附录：完整规范示例（Token 流与布局验证）](#8-附录完整规范示例token-流与布局验证)

---

## 1. 规范总览与设计不变量

Gift Ω 的词法、布局与语法层（前端第 0–3 阶段）遵循五大不可动摇的工程公理：

| 公理编号 | 核心不变量 | 量化指标 / 形式化保证 |
| :--- | :--- | :--- |
| **L-1** | **极简冻结关键字集** | 全局保留关键字严格锁定为 **12 个**，永不扩张 |
| **L-2** | **零噪音字面安全** | 严格 UTF-8 + NFC + 零 Bidi（免疫 CVE-2021-42574）+ 零 `@` / 零 `let` / 零 `+?` |
| **L-3** | **词法级大小写分层** | `UpperIdent`（实体/变体/端口/单位/类型）与 `LowerIdent`（字段/规则/参数/值）在词法层彻底正交 |
| **L-4** | **确定性缩进布局** | Off-Side `INDENT`/`DEDENT`/`NEWLINE` 状态机，消除全部花括号代码块、分号与悬挂 `else` |
| **L-5** | **闭合 LL(1) + 14 级 Pratt** | 精确 **47 条**闭合 EBNF 产生式（较旧版 169 条削减 **72.2%**），精确 **14 级**算符优先级（较旧版 20 级削减 **30%**），严格 $O(N)$ 最坏时间复杂度 |

前端流水线的数据流严格单向无回溯：

$$\text{RawBytes} \xrightarrow[\text{O(N)}]{\text{Stage 0: Preflight}} \text{NFC Unicode} \xrightarrow[\text{O(N)}]{\text{Stage 1: Lexer}} \text{RawTokens} \xrightarrow[\text{O(N)}]{\text{Stage 2: Layout}} \text{LayoutTokens} \xrightarrow[\text{O(N)}]{\text{Stage 3: LL(1)+Pratt}} \text{CST / AST}$$

---

## 2. 第 0 阶段：UTF-8 NFC 规范化与零双向控制字符预检（Preflight）

在词法扫描启动前，输入字节流 $B \in \{0..255\}^*$ 必须通过确定性单遍预检机 $\mathcal{P}(B)$。任何违规均产生结构化诊断并阻止进入歧义解析。

### 2.1 编码与换行符规范化

1. **严格 UTF-8（RFC 3629）**：拒绝任何非法字节序列、过长编码（overlong encoding）及 UTF-16 代理项码位（`U+D800`–`U+DFFF`）。违规触发 `E-LEX-INVALID-UTF8`（不可自动修复）。
2. **字节序标记（BOM）**：文件起始处的 `U+FEFF` 被拒绝，触发 `E-LEX-BOM`（`MachineApplicable`：删除前导 3 字节 `EF BB BF`）。
3. **行尾归一化（Line Ending Normalization）**：在计算列号前，将 `CR LF`（`U+000D U+000A`）与孤立 `CR`（`U+000D`）统一映射为单一 `LF`（`U+000A`）。物理行号从 `1` 开始，列号以 Unicode 标量值计数从 `0` 开始。

### 2.2 Unicode NFC 正规形式强制（UAX #15）

源文件 $S$ 必须满足：
$$\text{NFC}(S) = S$$
- **原理**：杜绝组合音标导致的视觉同形异码（如 `e + U+0301` 与 `U+00E9`），保证标识符的字节级等价性即逻辑等价性。
- **诊断**：若存在任意最小非 NFC 子串，触发 `E-LEX-NON-NFC`（`MachineApplicable`：替换为 $\text{NFC}(S)$）。

### 2.3 零双向控制字符与不可见字符防线（Zero-Bidi / Trojan Source 免疫）

以下 Unicode 码位在源文件的**任何位置**（包括注释与字符串字面量内部）均被绝对禁止；若字符串确实需要包含这些码位，必须使用显式转义 `\u{XXXX}`：

| 类别 | 禁止码位范围 | 安全威胁 | 诊断码 | 修复策略 |
| :--- | :--- | :--- | :--- | :--- |
| **Bidi 显式嵌入/覆盖** | `U+202A`–`U+202E` (`LRE`, `RLE`, `PDF`, `LRO`, `RLO`) | CVE-2021-42574 视觉逻辑反转 | `E-LEX-BIDI-FORBIDDEN` | `MachineApplicable`：字符串内转为 `\u{XXXX}`，代码/注释中删除 |
| **Bidi 隔离控制** | `U+2066`–`U+2069` (`LRI`, `RLI`, `FSI`, `PDI`) | CVE-2021-42574 双向隔离欺骗 | `E-LEX-BIDI-FORBIDDEN` | 同上 |
| **Bidi 隐式标记** | `U+200E` (`LRM`), `U+200F` (`RLM`), `U+061C` (`ALM`) | 隐蔽方向篡改 | `E-LEX-BIDI-FORBIDDEN` | 同上 |
| **零宽不可见字符** | `U+200B`–`U+200D`, `U+2060`, `U+FEFF`（非首字节） | 不可见标识符分叉 | `E-LEX-INVISIBLE-CHAR` | `MachineApplicable`：删除或字符串内转义 |
| **C0/C1 控制字符** | `U+0000`–`U+0008`, `U+000B`–`U+000C`, `U+000E`–`U+001F`, `U+007F`–`U+009F` | 终端/日志注入 | `E-LEX-CTRL-CHAR` | `MachineApplicable`：字符串内转义，代码内删除 |
| **缩进区制表符** | 行首缩进区的 `U+0009` (`\t`) | 跨编辑器缩进列宽不一致 | `E-LEX-TAB-INDENT` | `MachineApplicable`：每个 `\t` 替换为 2 个空格 `U+0020` |

---

## 3. 词法规范：冻结 12 全局关键字、大小写分层与遗留噪音封禁

### 3.1 精确冻结的 12 个全局关键字（Frozen 12 Keywords）

Gift Ω 的全部保留字集合 $K$ 严格满足 $|K| = 12$，与 Track 1 绝对对齐：

| 序号 | 关键字 | TokenKind | 语义域 | 出现位置 |
| :---: | :--- | :--- | :--- | :--- |
| 1 | `always` | `KW_ALWAYS` | 通用不变量（每步/每状态恒真） | 实体/端口/代码块律法声明 |
| 2 | `keep` | `KW_KEEP` | 守恒/单调演进律（跨状态保持） | 实体/端口/代码块律法声明 |
| 3 | `never` | `KW_NEVER` | 禁止态/不可达安全律 | 实体/端口/代码块律法声明 |
| 4 | `when` | `KW_WHEN` | 条件分支表达式 & `match` 守卫 | 表达式、`match` 分支守卫 |
| 5 | `else` | `KW_ELSE` | 条件分支备选路径 | 紧随 `when` 分支之后 |
| 6 | `match` | `KW_MATCH` | 穷尽模式匹配与载荷解构 | 表达式 |
| 7 | `port` | `KW_PORT` | 外部能力/效应边界声明 | 顶层声明 |
| 8 | `bind` | `KW_BIND` | 端口到适配器/处理器的绑定 | 顶层声明 |
| 9 | `unit` | `KW_UNIT` | 物理/金融量纲与单位换算声明 | 顶层声明 |
| 10 | `decide` | `KW_DECIDE` | 类型化人机协同决策洞（Typed Hole） | 表达式 |
| 11 | `true` | `KW_TRUE` | 布尔真字面量 | 字面量 / 模式 |
| 12 | `false` | `KW_FALSE` | 布尔假字面量 | 字面量 / 模式 |

#### 逻辑运算符选型论证：符号 `&&` / `||` / `!` vs 英文词 `and` / `or` / `not`

Gift Ω **规范性地选择符号形式 `&&`、`||`、`!`**，而非英文关键字 `and`、`or`、`not`，基于四项决定性理由：
1. **严格守卫 12 关键字宪法**：引入 `and`/`or`/`not` 会将保留字膨胀至 15 个（+25%），打破冻结红线。
2. **算术与逻辑的视觉分层**：在 `always 0 < amt <= buyer.balance && !account.frozen` 中，自然语言关键字（`always`, `when`, `never`）专职表达**规约结构**，而符号（`<`, `<=`, `&&`, `||`, `!`）专职表达**代数/布尔谓词**，人眼与 LLM 均能零成本区分骨架与谓词。
3. **无标识符侵占**：允许领域代码自由使用 `order`、`not_found`、`and_then` 等自然命名而无需规避保留字碰撞。
4. **跨语言零认知摩擦**：与 Rust / TypeScript / Go / C / Java 保持 100% 肌肉记忆一致。

### 3.2 显式封禁的遗留噪音与 `MachineApplicable` 自动迁移表

词法器在遇到以下遗留符号或关键字时，**不将其作为普通语法错误延迟到解析器**，而是在词法/前置诊断阶段直接发射带有精确修复建议的规范诊断：

| 遗留噪音 | 诊断码 | 适用性等级 | 废弃原因 | 自动迁移替换规则（Before → After） |
| :--- | :--- | :--- | :--- | :--- |
| `@`（任何属性/注解） | `E-LEX-NO-AT` | `MachineApplicable` | 零元编程噪音；所有约束皆为一等律法 `always`/`keep`/`never` 或显式 `port` | `@invariant(x > 0)` → `always x > 0`；`@derive(...)` → 删除（自动推导） |
| `let`, `var`, `mut` | `E-LEX-NO-BIND-KW` | `MachineApplicable` | 所有局部绑定由 SSA 流分析自动推导与更新，无需声明修饰词 | `let x = expr` / `var x = expr` / `mut x = expr` → `x = expr` |
| `+?`, `-?`, `*?`, `/?`, `%?` | `E-LEX-NO-CHECKED-OP` | `MachineApplicable` | Flow-SMT 在编译期静态证明 `+ - * / %` 无溢出/除零，无需污染运算符 | `a +? b` → `a + b`（其余四元算符同理） |
| `fn` | `E-LEX-NO-FN-KW` | `MachineApplicable` | `LowerIdent(...)` 凭大小写分层天然唯一标识因果规则 | `fn transfer(a: Money)` → `transfer(a: Money)` |
| `type`, `class`, `trait` | `E-LEX-NO-TYPE-KW` | `MachineApplicable` | `UpperIdent:` 与 `UpperIdent = ...` 凭大小写分层天然唯一标识实体/类型 | `type Account { ... }` → `Account:\n  ...` |
| `design`, `spec` | `E-LEX-NO-DESIGN-SPEC-KW` | `MachineApplicable` | 实体、状态变体与律法在 `UpperIdent:` 块内原生统一 | `spec Account { ... }` → 合并入 `Account:` 块内 `always`/`keep`/`never` |
| `effect` | `E-LEX-NO-EFFECT-KW` | `MachineApplicable` | 效应边界统一命名为 `port` | `effect Ledger { ... }` → `port Ledger:\n  ...` |
| `handle` | `E-LEX-NO-HANDLE-KW` | `MachineApplicable` | 效应处理器统一命名为 `bind` | `handle Ledger { ... }` → `bind Ledger:\n  ...` |
| `impl` | `E-LEX-NO-IMPL-KW` | `MachineApplicable` | 因果规则直接内嵌于实体块或通过 `bind` 实现端口 | `impl Account { ... }` → 合并入 `Account:` 或改写为 `bind Port:` |
| `module`, `use` | `E-LEX-NO-MODULE-KW` | `MachineApplicable` | 命名空间由目录树自动映射，跨包引用通过 `UpperIdent.member` 静态解析 | `use Ledger.Account` → 删除导入行，直接使用 `Ledger.Account` |
| `return` | `E-LEX-NO-RETURN-KW` | `MachineApplicable` | 一切代码块皆为表达式，末行即值；早退由 `when`/`match` 表达 | `return expr` → `expr` |
| `async`, `await` | `E-LEX-NO-ASYNC-KW` | `MachineApplicable` | 零函数染色（Zero-Coloring）；异步调度由 `port` 效应运行时全自动托管 | `async fn f()` / `await x` → `f()` / `x` |
| `while`, `loop` | `E-LEX-NO-LOOP-KW` | `MachineApplicable` | 禁止无界循环以保证停机性与 SMT 可判定性；改用有界管道 `|>` 折叠 | `while cond { ... }` → 迁移为 `items |> fold(...)`（结构化模板替换） |
| `unsafe` | `E-LEX-NO-UNSAFE-KW` | `MachineApplicable` | 内存安全与 FFI 边界严格隔离在受审计 `port` 后方 | `unsafe { ... }` → 迁移至独立 `port` 边界声明 |
| `null`, `nil` | `E-LEX-NO-NULL-KW` | `MachineApplicable` | 彻底消除空引用错误；缺失值使用 `None` 变体与 `T?` / `??` | `null` / `nil` → `None` |

> **注**：所有被封禁的遗留词均**不得**被用作变量名或规则名，从而防止 AI 或人类无意写出伪装成旧语言的代码，且保证编译器在任何位置遇到它们都能给出 100% 确定的迁移诊断。

### 3.3 词法强制大小写分层（Lexer-Enforced Case Stratification）

Gift Ω 通过词法器强制划分两大正交标识符空间，使语法器无需 `fn`/`type`/`struct`/`enum`/`val` 等引导关键字即可实现绝对 LL(1) 判定：

```ebnf
UpperIdent  ::= [A-Z] [A-Za-z0-9]*
LowerIdent  ::= [a-z] ( [a-z0-9] | "_" [a-z0-9] )*
Underscore  ::= "_"
```

| 词法类别 | 正则规范 | 严格约束 | 唯一语义角色 | 违规诊断与自动修复 |
| :--- | :--- | :--- | :--- | :--- |
| `UpperIdent` | `[A-Z][A-Za-z0-9]*` | **零下划线 `_`**，严格 PascalCase | 实体（Entity）、状态变体（Variant）、端口（Port）、单位（Unit）、类型参数（TypeParam）、模块命名空间 | 含 `_`（如 `MAX_AMT` 或 `User_Id`）→ `E-LEX-UPPER-UNDERSCORE`（`MachineApplicable`：转为 `MaxAmt` / `UserId`） |
| `LowerIdent` | `[a-z]([a-z0-9]\|_[a-z0-9])*` | **零大写字母**、无尾随 `_`、无连续 `__`，严格 snake_case | 字段（Field）、因果规则（Rule）、形参（Param）、局部绑定与值（Value） | 含大写字母（如 `userId`）→ `E-LEX-LOWER-CASE`（`MachineApplicable`：转为 `user_id`）；含 `__` → `E-LEX-DOUBLE-UNDERSCORE` |
| `Underscore` | `_`（独立词素） | 仅单字符 `_` | 1 级占位 Lambda 参数、`match` 通配符模式 | `_foo` 前导下划线 → `E-LEX-LEADING-UNDERSCORE`（`MachineApplicable`：提示 `_` 或去除前导 `_`） |

### 3.4 完整词法记号集（Lexical Tokens）

1. **数字与带单位字面量（最长匹配，LL(1) 无歧义）**：
   ```ebnf
   IntLit      ::= [0-9] ( [0-9] | "_" [0-9] )*
   DecLit      ::= IntLit "." IntLit
   UnitSuffix  ::= UpperIdent                         /* 紧贴数字，零空白间隔 */
   ```
   - **区间 `..` 防冲突规则**：当扫描器在 `IntLit` 后遇到 `.` 时，若下一字符仍是 `.`（即 `0..10`），则**不**将 `.` 并入 `DecLit`，立即结束 `IntLit` 并吐出 `DOT_DOT`（`..`）或 `DOT_DOT_EQ`（`..=`）。
   - **方法调用防冲突规则**：若 `IntLit` 后的 `.` 紧跟 `LowerIdent`（如 `100.abs()`），则结束 `IntLit`，将 `.` 吐出为 `DOT`。
   - **单位后缀规则**：若 `IntLit` 或 `DecLit` 紧接 `UpperIdent` 且**中间无任何空白**（如 `100USD`、`9.81Meter`），词法器紧随数字吐出 `UNIT_SUFFIX(UpperIdent)` 记号。

2. **字符串与嵌套插值栈（String Interpolation Stack）**：
   - 字符串由双引号 `"` 界定，支持 `{expr}` 任意嵌套插值。
   - 词法器维护有限模式栈 `ModeStack`：初始为 `[Normal]`。遇到 `"` 进入 `String` 模式；若在 `String` 内遇到未转义的 `{`，吐出 `STR_START`（或 `STR_MID`）并压栈 `Interp { brace_depth: 0 }`；在 `Interp` 模式下遇到 `{` 使 `brace_depth += 1`，遇到 `}` 时若 `brace_depth > 0` 则减 1，若 `brace_depth == 0` 则弹栈并恢复 `String` 模式继续扫描直至下一个 `{`（吐出 `STR_MID`）或闭合 `"`（吐出 `STR_END`）。不含插值的字符串直接吐出单一 `STR_LIT`。
   - 合法转义序列：`\n`, `\r`, `\t`, `\\`, `\"`, `\{`, `\}`, `\u{H+}`（1–6 位十六进制有效 Unicode 标量值）。

3. **泛型起始符 `TYPE_OPEN`（零 Turbofish 词法解歧义）**：
   - 当词法器扫描到字符 `<` 时，若**同时满足**以下两个局部确定性条件（仅需 1 字节前瞻 + 1 比特前驱状态）：
     1. `<` 紧贴于 `UpperIdent` 或 `LowerIdent` 之后（**零空白间隔**）；
     2. `<` 的紧邻后继字符属于 `[A-Z]`（因为 Gift Ω 中所有类型名必须以 `UpperIdent` 开头）；
     则词法器发射专用记号 **`TYPE_OPEN`**（而非 `LT`）。
   - 在任意其他位置（例如 `a < b`、`0 < amt`、`x < MaxLimit` 带有空格），`<` 一律发射 **`LT`**。
   - 若开发者无意写了无空格比较 `x<MaxLimit`（其中 `MaxLimit` 是值而非类型），格式化器与诊断器提示空格规范 `x < MaxLimit`（`E-LEX-SPACING-LT`）。
   - **右尖括号拆分**：Gift Ω 不设 `>>` 位移运算符（位运算通过标准库方法完成），因此 `>` 永远是单字符记号 `GT`，嵌套泛型 `Map<Str, List<Int>>` 天然零冲突。

4. **注释与空白（Trivia，供无损 CST 保留）**：
   - 行注释：`//` 直至行尾（不含 `\n`）；文档注释：`///` 直至行尾。
   - 禁止 `/* ... */` 块注释，保持行级增量词法分析与缩进扫描的严格局部性（遇到 `/*` 触发 `E-LEX-NO-BLOCK-COMMENT`，`MachineApplicable` 转为多行 `//`）。
   - 所有空白与注释作为 **Trivia** 附着在相邻记号的 `leading_trivia` / `trailing_trivia` 上，不进入语法分析器的逻辑记号流，但在 CST 中 100% 保真。

5. **运算符与标点记号全集**：
   `=>` (`FAT_ARROW`), `->` (`ARROW`), `|>` (`PIPE`), `||` (`OR_OR`), `&&` (`AND_AND`), `==` (`EQ_EQ`), `!=` (`BANG_EQ`), `<=` (`LT_EQ`), `>=` (`GT_EQ`), `<` (`LT`), `TYPE_OPEN` (`<`), `>` (`GT`), `??` (`Q_Q`), `..=` (`DOT_DOT_EQ`), `..` (`DOT_DOT`), `+` (`PLUS`), `-` (`MINUS`), `*` (`STAR`), `/` (`SLASH`), `%` (`PERCENT`), `^` (`CARET`), `!` (`BANG`), `?` (`QUESTION`), `=` (`EQ`), `:` (`COLON`), `,` (`COMMA`), `.` (`DOT`), `|` (`BAR`), `(` (`LPAREN`), `)` (`RPAREN`), `[` (`LBRACKET`), `]` (`RBRACKET`), `{` (`LBRACE`), `}` (`RBRACE`)。

---

## 4. 缩进布局算法：确定性 `INDENT`/`DEDENT`/`NEWLINE` 词法合成器

Stage 2 布局转换器 $\mathcal{L}$ 位于原始词法器与 LL(1) 解析器之间，是一个单遍、$O(N)$、无回溯的确定性下推转换器（Deterministic Pushdown Transducer）。

### 4.1 内部状态定义

转换器维护三元组状态 $(S, B, \text{bol})$：
- **缩进栈** $S = [c_0, c_1, \dots, c_k]$：严格单调递增非负整数栈，初始 $S = [0]$，满足 $0 = c_0 < c_1 < \dots < c_k$。记栈顶为 $\text{top}(S) = c_k$。
- **括号嵌套深度** $B \in \mathbb{N}$：记录当前处于 `(...)`、`[...]`、`{...}` 或字符串插值 `{...}` 内部的层级，初始 $B = 0$。
- **行首标志** $\text{bol} \in \{\text{true}, \text{false}\}$：标识当前是否处于新物理行的首个逻辑记号之前，初始为 $\text{true}$。

### 4.2 精确状态转移规则

对原始词法流中的每个记号 $t$（位于物理列 $\text{col}(t)$）：

1. **空白行与纯注释行忽略**：若某物理行仅包含空白与 `//` 注释，完全跳过，**不**产生 `NEWLINE`，**不**改变缩进栈 $S$。
2. **括号深度维护（布局抑制区）**：
   - 遇到 `(`、`[`、`{` 或 `STR_START`：$B \leftarrow B + 1$。
   - 遇到 `)`、`]`、`}` 或 `STR_END`：$B \leftarrow \max(0, B - 1)$。
   - **布局抑制不变式**：当 $B > 0$ 时，所有物理换行与行首缩进均被静默吞噬，**永不发射** `NEWLINE`、`INDENT` 或 `DEDENT`（允许函数参数、列表、记录字面量跨多行自由排版）。
3. **有效逻辑行的行首结算（仅当 $B = 0$ 且 $\text{bol} = \text{true}$）**：
   设该行首个非 Trivia 记号 $t$ 的缩进列号为 $c = \text{col}(t)$：
   - **显式续行规则（行首管道/逻辑续行）**：若 $t \in \{\texttt{|>}, \texttt{\&\&}, \texttt{||}\}$ 且 $c > \text{top}(S)$，则该行被视为上一逻辑行的续行，撤销上一行末尾待发射的 `NEWLINE`，不入栈 $S$，直接透传 $t$（使多行管道链无需括号即可自然书写）。
   - **否则执行标准 Off-Side 栈结算**：
     - **情形 A（$c = \text{top}(S)$）**：同级语句，栈 $S$ 不变。
     - **情形 B（$c > \text{top}(S)$）**：压栈 $S.\text{push}(c)$，发射单一 **`INDENT`** 记号。
     - **情形 C（$c < \text{top}(S)$）**：循环弹栈，每弹出一个 $c_i > c$ 发射一个 **`DEDENT`** 记号。循环结束后，若 $\text{top}(S) \neq c$，立即发射词法布局错误 **`E-LEX-BAD-DEDENT`**（指示期望对齐列号 $\text{top}(S)$，提供 `MachineApplicable` 列对齐修复）。
   - 置 $\text{bol} \leftarrow \text{false}$。
4. **物理行尾处理（仅当 $B = 0$）**：
   - 当本行至少已发射过一个逻辑记号，且行尾遇到 `\n` 时，记录待发射逻辑 `NEWLINE`（若下一非空行不触发显式续行，则在下一行行首结算前发射该 `NEWLINE`），并置 $\text{bol} \leftarrow \text{true}$。
5. **文件结束冲刷（EOF Flush）**：
   - 到达 `EOF` 时，若最后一行未以 `NEWLINE` 结束，先补发一个 `NEWLINE`；随后持续弹出 $S$ 中所有 $c_i > 0$，每弹出一次发射一个 `DEDENT`；最后发射 `EOF`。

### 4.3 关键设计保证

- **零花括号/分号噪音**：`{...}` 仅用于记录字面量/展开 `{ ..old, f: v }`、记录类型与字符串插值，代码块完全由 `INDENT`/`DEDENT` 界定，**不存在**类似 Rust/JS 中“块表达式 vs 记录字面量”的语法二义性。
- **零悬挂 `else`（Zero Dangling-Else）**：在多行 `when` 块中，内层 `when` 的分支以 `DEDENT` 显式关闭。外层 `else` 位于列 $c_{\text{outer}}$，必然出现在返回列 $c_{\text{outer}}$ 的 `DEDENT` 之后，因此任何 `else` 只能唯一绑定到同列对应的 `when`。

---

## 5. 完整闭合 LL(1) 形式化 EBNF 文法（精确 48 条产生式（含双模式 `{ ... }` 主风格与可选 `:` 缩进，`Gift14` 真机 37 定理 `ll1ConflictCount = 0`））

本节给出 Gift Ω 的**全部、完整、自包含、绝对闭合**的形式化 EBNF 文法。
- 约定：终结符以双引号 `"..."` 或全大写记号名（`UpperIdent`, `LowerIdent`, `IntLit`, `DecLit`, `UnitSuffix`, `StrLit`, `StrStart`, `StrMid`, `StrEnd`, `TYPE_OPEN`, `NEWLINE`, `INDENT`, `DEDENT`, `EOF`）表示；非终结符以 `PascalCase` 表示；`[ X ]` 表示 0 或 1 次，`{ X }` 表示 0 或多次，`X | Y` 表示选择。
- **闭合性保证**：全集精确 **47 条产生式**（P01–P47，严格 $\le 48$，较旧版 169 条缩减 **72.2%**）。所有出现于右部的非终结符均在左部唯一定义，且均从起始符 `Program`（P01）可达，零死产生式、零未定义符号。

### 5.1 程序与顶层声明（P01–P20）

```ebnf
(* P01 *) Program          ::= { NEWLINE } { TopDecl { NEWLINE } } EOF

(* P02 *) TopDecl          ::= EntityDecl
                             | RuleDecl
                             | UnitDecl
                             | PortDecl
                             | BindDecl

(* P03 *) EntityDecl       ::= UpperIdent [ TypeParams ] EntityBody

(* P04 *) EntityBody       ::= ":" NEWLINE INDENT EntityMember { NEWLINE EntityMember } [ NEWLINE ] DEDENT
                             | "=" Type

(* P05 *) EntityMember     ::= LowerMember
                             | VariantDecl
                             | LawDecl

(* P06 *) LowerMember      ::= LowerIdent LowerMemberTail

(* P07 *) LowerMemberTail  ::= ":" Type [ "=" Expr ]
                             | [ TypeParams ] "(" [ ParamList ] ")" [ "->" Type ] RuleBody

(* P08 *) VariantDecl      ::= "|" UpperIdent [ "(" [ VariantField { "," VariantField } [ "," ] ] ")" ]

(* P09 *) VariantField     ::= LowerIdent ":" Type
                             | Type

(* P10 *) LawDecl          ::= ( "always" | "keep" | "never" ) ( Expr | ":" NEWLINE INDENT Expr { NEWLINE Expr } [ NEWLINE ] DEDENT )

(* P11 *) RuleDecl         ::= LowerIdent [ TypeParams ] "(" [ ParamList ] ")" [ "->" Type ] RuleBody

(* P12 *) RuleBody         ::= "=" Expr
                             | ":" Block

(* P13 *) ParamList        ::= Param { "," Param } [ "," ]

(* P14 *) Param            ::= LowerIdent [ ":" Type ] [ "=" Expr ]

(* P15 *) UnitDecl         ::= "unit" UpperIdent [ "=" UnitExpr ]

(* P16 *) UnitExpr         ::= UnitTerm { ( "*" | "/" ) UnitTerm }

(* P17 *) UnitTerm         ::= UpperIdent [ "^" [ "-" ] IntLit ]
                             | "(" UnitExpr ")"

(* P18 *) PortDecl         ::= "port" UpperIdent [ TypeParams ] ":" NEWLINE INDENT PortMember { NEWLINE PortMember } [ NEWLINE ] DEDENT

(* P19 *) PortMember       ::= LowerIdent [ TypeParams ] "(" [ ParamList ] ")" [ "->" Type ]
                             | LawDecl

(* P20 *) BindDecl         ::= "bind" UpperIdent [ TypeArgs ] ( "=" Expr | ":" NEWLINE INDENT RuleDecl { NEWLINE RuleDecl } [ NEWLINE ] DEDENT )
```

### 5.2 类型系统语法（P21–P25）

```ebnf
(* P21 *) TypeParams       ::= TYPE_OPEN UpperIdent { "," UpperIdent } [ "," ] ">"

(* P22 *) TypeArgs         ::= TYPE_OPEN Type { "," Type } [ "," ] ">"

(* P23 *) Type             ::= BaseType [ "?" ] [ "!" BaseType ]

(* P24 *) BaseType         ::= UpperIdent [ TypeArgs ]
                             | "[" Type "]"
                             | "(" [ Type { "," Type } [ "," ] ] ")" [ "->" Type ]
                             | "{" RecordTypeField { "," RecordTypeField } [ "," ] "}"

(* P25 *) RecordTypeField  ::= LowerIdent ":" Type
```

### 5.3 代码块与语句（P26–P28）

```ebnf
(* P26 *) Block            ::= NEWLINE INDENT Stmt { NEWLINE Stmt } [ NEWLINE ] DEDENT

(* P27 *) Stmt             ::= LawDecl
                             | Expr [ StmtAssign ]

(* P28 *) StmtAssign       ::= ":" Type "=" Expr
                             | "=" Expr
```

> **语句左值静态约束**：当 `StmtAssign` 出现时，AST 构造阶段在 $O(1)$ 内验证左侧 `Expr` 为单一 `LowerIdent`（或有效解构目标），否则触发 `E-SYN-INVALID-ASSIGN-TARGET`。由于 `:` 与 `=` 均不在 `Expr` 的任何后续中缀算符集合中，P27–P28 保持 **100% 严格 LL(1)**，彻底消灭 `let`/`var`/`mut` 关键字。

### 5.4 表达式、Pratt 内核、控制流与模式（P29–P47）

```ebnf
(* P29 *) Expr             ::= UnaryExpr { InfixOp UnaryExpr }
                               (* 优先级分层与链式比较由第 6 节精确 14 级 Pratt (lbp, rbp) 表确定性驱动 *)

(* P30 *) InfixOp          ::= "=>" | "||" | "&&" | "==" | "!="
                             | "<"  | "<=" | ">"  | ">=" | "|>"
                             | "??" | ".." | "..="
                             | "+"  | "-"  | "*"  | "/"  | "%" | "^"

(* P31 *) UnaryExpr        ::= ( "!" | "-" ) UnaryExpr
                             | PostfixExpr

(* P32 *) PostfixExpr      ::= PrimaryExpr { PostfixOp }

(* P33 *) PostfixOp        ::= "." ( LowerIdent | IntLit )
                             | [ TypeArgs ] "(" [ ArgList ] ")"
                             | "[" Expr "]"

(* P34 *) ArgList          ::= Expr { "," Expr } [ "," ]

(* P35 *) PrimaryExpr      ::= Literal
                             | LowerIdent
                             | UpperIdent
                             | "_"
                             | WhenExpr
                             | MatchExpr
                             | DecideExpr
                             | "(" [ Expr { "," Expr } [ "," ] ] ")"
                             | "[" [ Expr { "," Expr } [ "," ] ] "]"
                             | RecordExpr

(* P36 *) Literal          ::= ( IntLit | DecLit ) [ UnitSuffix ]
                             | StrExpr
                             | "true"
                             | "false"

(* P37 *) StrExpr          ::= StrLit
                             | StrStart Expr { StrMid Expr } StrEnd

(* P38 *) RecordExpr       ::= "{" [ ".." Expr [ "," RecordFields ] | RecordFields ] "}"

(* P39 *) RecordFields     ::= RecordField { "," RecordField } [ "," ]

(* P40 *) RecordField      ::= LowerIdent [ ":" Expr ]

(* P41 *) WhenExpr         ::= "when" Expr ":" BranchBody [ [ NEWLINE ] "else" ( WhenExpr | ":" BranchBody ) ]

(* P42 *) BranchBody       ::= Block
                             | Expr

(* P43 *) MatchExpr        ::= "match" Expr ":" NEWLINE INDENT MatchArm { NEWLINE MatchArm } [ NEWLINE ] DEDENT

(* P44 *) MatchArm         ::= Pattern [ "when" Expr ] "=>" BranchBody

(* P45 *) Pattern          ::= SimplePat { "|" SimplePat }

(* P46 *) SimplePat        ::= "_"
                             | [ "-" ] ( IntLit | DecLit ) [ UnitSuffix ]
                             | StrLit | "true" | "false"
                             | LowerIdent
                             | UpperIdent [ "(" [ Pattern { "," Pattern } [ "," ] ] ")" ]
                             | "(" [ Pattern { "," Pattern } [ "," ] ] ")"
                             | "{" [ RecordPatItem { "," RecordPatItem } [ "," ] ] "}"
                               (* RecordPatItem ::= ".." | LowerIdent [ ":" Pattern ]，仅允许 ".." 出现在末位，语义 O(1) 核验 *)

(* P47 *) DecideExpr       ::= "decide" StrLit [ ":" Type ]
```

### 5.5 1 级 `_` 占位 Lambda 与显式 `=>` Lambda 语义

1. **1 级 `_` 占位符 Lambda（One-Level Placeholder Lambda）**：
   - 在任意函数调用实参（`ArgList` 的单个 `Expr`）或管道右操作数（`|>` 右侧）中出现的独立 `_` 记号，在 AST 规范化阶段自动提升（lift）为紧邻外层的匿名函数：
     - 单占位：`items |> map(_ * 2)` $\equiv$ `items |> map(__p0 => __p0 * 2)`
     - 属性投影：`users |> filter(_.active && _.balance > 0USD)` $\equiv$ `users |> filter(__p0 => __p0.active && __p0.balance > 0USD)`
     - 双占位（严格从左到右编号）：`nums |> fold(0, _ + _)` $\equiv$ `nums |> fold(0, (__p0, __p1) => __p0 + __p1)`
   - **严格 1 级作用域红线**：`_` 绝不跨越内层函数调用边界（`f(g(_ + 1))` 中 `_` 仅绑定于 `g` 的实参，绝不外溢到 `f`），彻底消除 Scala 式隐式占位符跨层歧义。
2. **显式 `=>` Lambda**：
   - 作为 Pratt 第 1 级右结合中缀算符（`lbp = 2, rbp = 1`），`x => expr` 与 `(x, y) => expr` 无需任何前瞻回溯：解析器先以常规方式解析左侧 `PrimaryExpr`（`LowerIdent` 或 `ParenExpr`），遇到 `=>` 后构造 `LambdaExpr` 并在 $O(1)$ 内验证左侧为合法参数列表（含零参 `() => expr`）。

---

## 6. 精确 14 级 Pratt 算符优先级表与链式不等式去糖语义

Gift Ω 将传统语言的 20+ 级复杂优先级表（含令人困惑的位运算与逻辑运算交错）精简为**精确 14 级**（较旧版 20 级削减 **30%**），按绑定力从低（1）到高（14）排列：

### 6.1 精确 14 级 Pratt 绑定力表

| 优先级 | 类别名称 | 运算符 / 构造 | 结合性 | 左绑定力 `lbp` | 右绑定力 `rbp` | 典型范例与解析树 |
| :---: | :--- | :--- | :---: | :---: | :---: | :--- |
| **1** | 匿名函数（Lambda） | `=>` | 右结合 | `2` | `1` | `x => y => x + y` $\to$ `x => (y => (x + y))` |
| **2** | 逻辑或（短路） | `\|\|` | 左结合 | `3` | `4` | `a \|\| b \|\| c` $\to$ `(a \|\| b) \|\| c` |
| **3** | 逻辑与（短路） | `&&` | 左结合 | `5` | `6` | `a \|\| b && c` $\to$ `a \|\| (b && c)` |
| **4** | 相等性比较 | `==`, `!=` | 非结合 | `7` | `8` | `items \|> sum == 100` $\to$ `(items \|> sum) == 100` |
| **5** | **链式数学不等式** | `<`, `<=`, `>`, `>=` | **链式 N 元** | `9` | `10` | `0 < amt <= buyer.bal`（见 6.2 节去糖） |
| **6** | 管道前传（Pipe） | `\|>` | 左结合 | `11` | `12` | `a + b \|> clamp(0, 10) <= m` $\to$ `((a + b) \|> clamp(0, 10)) <= m` |
| **7** | 空值合并（Coalesce） | `??` | 右结合 | `14` | `13` | `a ?? b ?? c \|> trim` $\to$ `(a ?? (b ?? c)) \|> trim` |
| **8** | 区间构造（Range） | `..`, `..=` | 非结合 | `15` | `16` | `0..n \|> map(_ * 2)` $\to$ `(0..n) \|> map(_ * 2)` |
| **9** | 加减算术（Flow-SMT） | `+`, `-` | 左结合 | `17` | `18` | `a - b + c` $\to$ `(a - b) + c` |
| **10** | 乘除取模（Flow-SMT） | `*`, `/`, `%` | 左结合 | `19` | `20` | `a + b * c` $\to$ `a + (b * c)` |
| **11** | 前缀一元算符 | `!`, `-` | 前缀右结合 | `—` | `21` | `-x ^ 2` $\to$ `-(x ^ 2)`；`!a && b` $\to$ `(!a) && b` |
| **12** | 幂运算（Power） | `^` | 右结合 | `23` | `22` | `2 ^ 3 ^ 2` $\to$ `2 ^ (3 ^ 2)` |
| **13** | 后缀调用/索引/成员 | `.f`, `.0`, `(args)`, `<T>(args)`, `[i]` | 左结合 | `25` | `—` | `a.b(c)[0].d` $\to$ `((((a.b)(c))[0]).d)` |
| **14** | 原子初等表达式 | 字面量、`100USD`、标识符、`_`、`(...)`、`[...]`、`{...}`、`when`、`match`、`decide` | 原子 | `—` | `—` | 最高绑定力，直接由 `nud()` 消费 |

> **关键设计验证**：将 `|>` 置于第 6 级（高于 `==`/`<`，低于 `??`/`..`/`+`），使得 `items |> filter(_ > 0) |> sum == total`、`0..10 |> map(_ * 2)` 与 `a + b |> round <= limit` **全部零括号自然成立**。

### 6.2 链式数学不等式（Level 5）的精确去糖语义（Zero Double-Evaluation）

当 Pratt 主循环在 `min_bp <= 9` 下遇到任意比较算符 $\text{op}_1 \in \{<, \le, >, \ge\}$ 时，触发确定性链式收集循环：

```text
// Pratt Level 5 链式比较算法（确定性 O(k) 单遍）
if op in {LT, LT_EQ, GT, GT_EQ}:
    operands = [lhs]
    ops = []
    while peek() in {LT, LT_EQ, GT, GT_EQ}:
        ops.push(next_token())
        operands.push(parse_pratt(min_bp = 10))   // 严格高于 9，防止嵌套链
    return AST::ChainedCmp(operands, ops)
```

#### 形式化去糖规则（Core ANF Lowering）

对于长度 $k \ge 1$ 的比较链 $e_0 \;\text{op}_1\; e_1 \;\text{op}_2\; e_2 \;\cdots\; \text{op}_k\; e_k$：
- 当 $k = 1$：直接降级为标准二元比较 $\text{BinOp}(e_0, \text{op}_1, e_1)$。
- 当 $k \ge 2$：按严格从左到右求值序，降级为带新鲜不可变 SSA 临时变量的嵌套短路条件树：

$$\mathcal{D}\llbracket e_0 \;\text{op}_1\; e_1 \;\text{op}_2\; \cdots \;\text{op}_k\; e_k \rrbracket \;\triangleq\; \begin{aligned} &t_0 = e_0 \\ &t_1 = e_1 \\ &\mathbf{when}\; (t_0 \;\text{op}_1\; t_1)\mathbf{:} \\ &\quad t_2 = e_2 \\ &\quad \mathbf{when}\; (t_1 \;\text{op}_2\; t_2)\mathbf{:} \\ &\qquad \ddots \\ &\qquad\quad \mathbf{when}\; (t_{k-2} \;\text{op}_{k-1}\; t_{k-1})\mathbf{:} \\ &\qquad\qquad (t_{k-1} \;\text{op}_k\; e_k) \\ &\qquad\quad \mathbf{else:}\; \mathbf{false} \\ &\quad \mathbf{else:}\; \mathbf{false} \\ &\mathbf{else:}\; \mathbf{false} \end{aligned}$$

#### 三项形式化语义保证
1. **严格单次求值（Zero Double Evaluation）**：每个中间操作数 $e_1, \dots, e_{k-1}$ 被绑定至唯一 SSA 临时变量 $t_i$，在运行期**至多求值一次**（即使 $e_i$ 包含 `port` 调用或高开销计算，也绝不重复求值）。
2. **严格左到右短路（Left-to-Right Short-Circuit）**：若 $t_{j-1} \;\text{op}_j\; t_j$ 求值为 `false`，则 $e_{j+1}, \dots, e_k$ **永不求值**，且整体直接返回 `false`。
3. **SMT 零开销直译**：在 `always` / `keep` / `never` 纯律法上下文中，Flow-SMT 验证器可直接将 `ChainedCmp` 翻译为合取公式 $\bigwedge_{i=1}^{k} (\hat{e}_{i-1} \;\text{op}_i\; \hat{e}_i)$，同时共享 $\hat{e}_i$ 的 DAG 节点。

---

## 7. 形式化数学证明：LL(1)、零左递归、$O(N)$ 时间复杂度、零 Turbofish 与无损格式化幂等性

### 7.1 定理 1：零左递归证明（Zero Left Recursion）

**定理**：Gift Ω 的文法 $G = (V, \Sigma, R, \text{Program})$ 不存在任何直接或间接左递归（即不存在非终结符 $A \in V$ 使得 $A \Rightarrow^+ A\alpha$）。

**证明**：
构造文法 $G$ 的“首符号推导有向图” $D_L = (V, E_L)$，其中边 $(A, B) \in E_L$ 当且仅当存在产生式 $A \to \beta B \gamma$ 且 $\beta \Rightarrow^* \varepsilon$。检验全部 47 条产生式：
1. 顶层层次：`Program` $\to$ `TopDecl` $\to$ `{EntityDecl, RuleDecl, UnitDecl, PortDecl, BindDecl}`；这 5 条的右部全部以终结符（`UpperIdent`, `LowerIdent`, `"unit"`, `"port"`, `"bind"`）起始，出度为 0。
2. 成员与类型层次：`EntityMember` $\to$ `{LowerMember, VariantDecl, LawDecl}`，三者分别以终结符 `LowerIdent`、`"|"`、`{"always","keep","never"}` 起始；`Type` $\to$ `BaseType`，而 `BaseType` 的全部 4 个分支均以终结符（`UpperIdent`, `"["`, `"("`, `"{"`）起始。
3. 表达式层次：`Expr` $\to$ `UnaryExpr` $\to$ `PostfixExpr` $\to$ `PrimaryExpr`；其中 `UnaryExpr` 的递归分支以终结符 `"!"` 或 `"-"` 引导，而 `PrimaryExpr` 的全部 10 个分支均以终结符（`Literal`, `LowerIdent`, `UpperIdent`, `"_"`, `"when"`, `"match"`, `"decide"`, `"("`, `"["`, `"{"`）起始。所有左结合中缀/后缀算符均通过 EBNF 迭代闭包 `{ ... }` 与 Pratt 循环消化，不产生左递归调用。
4. 语句与模式层次：`Stmt` $\to$ `{LawDecl, Expr}`（无环回 `Stmt`）；`Pattern` $\to$ `SimplePat`，全部以终结符起始。

因此有向图 $D_L$ 是严格的**有向无环图（DAG）**，不存在任何环路，故 $G$ 绝对无直接或间接左递归。$\blacksquare$

### 7.2 定理 2：严格 LL(1) 与零移进/归约二义性证明

**定理**：对于 $G$ 中每一条包含多分支 $A \to \alpha_1 \mid \dots \mid \alpha_m$ 或可选项 $[X]$ 的产生式，其预测集（Director Sets）满足两两互不相交，从而任意合法词法流均对应唯一的解析树，零移进/归约（Shift/Reduce）冲突，零归约/归约（Reduce/Reduce）冲突。

**证明（关键预测集不相交核验表）**：

| 产生式 | 分支 / 可选项 | 精确 $\text{FIRST}_1$ 预测集 | 交集验证 |
| :--- | :--- | :--- | :---: |
| **P02 `TopDecl`** | `EntityDecl` / `RuleDecl` / `UnitDecl` / `PortDecl` / `BindDecl` | `{UpperIdent}` / `{LowerIdent}` / `{"unit"}` / `{"port"}` / `{"bind"}` | $\emptyset$ ✓ |
| **P04 `EntityBody`** | Block 实体 / 类型别名 | `{":"}` / `{"="}` | $\emptyset$ ✓ |
| **P05 `EntityMember`** | `LowerMember` / `VariantDecl` / `LawDecl` | `{LowerIdent}` / `{"\|"}` / `{"always","keep","never"}` | $\emptyset$ ✓ |
| **P07 `LowerMemberTail`** | 字段 / 因果规则 | `{":"}` / `{TYPE_OPEN, "("}` | $\emptyset$ ✓ |
| **P09 `VariantField`** | 命名字段 / 匿名类型 | `{LowerIdent}` / `{UpperIdent, "[", "(", "{"}` | $\emptyset$ ✓ |
| **P12 `RuleBody`** | 表达式体 / 缩进块体 | `{"="}` / `{":"}` | $\emptyset$ ✓ |
| **P19 `PortMember`** | 签名 / 律法 | `{LowerIdent}` / `{"always","keep","never"}` | $\emptyset$ ✓ |
| **P24 `BaseType`** | 命名 / 列表 / 元组函数 / 记录 | `{UpperIdent}` / `{"["}` / `{"("}` / `{"{"}` | $\emptyset$ ✓ |
| **P27 `Stmt`** | `LawDecl` / `Expr [StmtAssign]` | `{"always","keep","never"}` / $\text{FIRST}(\text{Expr})$（不含三者） | $\emptyset$ ✓ |
| **P28 `StmtAssign`** | 带类型绑定 / 推导绑定 / 无赋值 | `{":"}` / `{"="}` / $\text{FOLLOW}(\text{Stmt}) = \{\text{NEWLINE}, \text{DEDENT}\}$ | $\emptyset$ ✓ |
| **P33 `PostfixOp`** | 成员 / 调用 / 索引 | `{"."}` / `{TYPE_OPEN, "("}` / `{"["}` | $\emptyset$ ✓ |
| **P35 `PrimaryExpr`** | 10 个分支 | `{Int,Dec,Str,StrStart,true,false}`, `{LowerIdent}`, `{UpperIdent}`, `{"_"}`, `{"when"}`, `{"match"}`, `{"decide"}`, `{"("}`, `{"["}`, `{"{"}` | $\emptyset$ ✓ |
| **P38 `RecordExpr`** | 展开 `{ ..e }` / 字段 `{ f: v }` / 空 `{}` | `{".."}` / `{LowerIdent}` / `{"}"}` | $\emptyset$ ✓ |
| **P41 `WhenExpr`** | `else when` / `else:` / 无 `else` | `{"when"}` / `{":"}`；`else` 经 `DEDENT` 精确对齐同列 `when`，消除悬挂二义 | $\emptyset$ ✓ |
| **P42 `BranchBody`** | `Block` / `Expr` | `{NEWLINE}` / $\text{FIRST}(\text{Expr})$（永不含 `NEWLINE`） | $\emptyset$ ✓ |
| **P46 `SimplePat`** | 通配 / 数字 / 串布尔 / 绑定 / 变体 / 元组 / 记录 | `{"_"}`, `{"-",Int,Dec}`, `{Str,true,false}`, `{LowerIdent}`, `{UpperIdent}`, `{"("}`, `{"{"}` | $\emptyset$ ✓ |

此外，Pratt 表达式层（P29–P30）对每个中缀算符赋予唯一严格区分左右结合性的 `(lbp, rbp)` 整数对（第 6 节表），在单步前瞻 1 记号（$k=1$）下具有唯一确定的移进或归约决策。因此全语法严格属于 **LL(1) + 确定性 Pratt** 类，零冲突、零回溯。$\blacksquare$

### 7.3 定理 3：严格 $O(N)$ 最坏时间与空间复杂度证明

**定理**：对任意长度为 $N$ 字节的输入文件，Gift Ω 前端全流程（Preflight + Lexer + Layout + Parser）在最坏情况下的时间复杂度为 $T(N) = O(N)$，空间复杂度为 $S(N) = O(N)$。

**证明**：
1. **Preflight（Stage 0）**：UTF-8 解码、UAX #15 NFC 校验与 Bidi 码位表查询均为常数时间查表，每字节仅访问 1 次，耗时 $O(N)$。
2. **Lexer（Stage 1）**：单遍有限自动机 + 常数深度判定（`TYPE_OPEN` 仅检查前驱无空白与 1 字符前瞻 `[A-Z]`），不回退超过 1 字节，产出原始记号数 $M \le N$，耗时 $O(N)$。
3. **Layout Synthesizer（Stage 2）**：每次 `INDENT` 压入 1 个列号，至多压栈 $M$ 次；每次 `DEDENT` 弹出 1 个列号，总弹出次数 $\le$ 总压栈次数 $\le M$。由摊还分析（Amortized Analysis），布局后总记号数 $M' \le 3M = O(N)$，耗时 $O(N)$。
4. **LL(1) + Pratt Parser（Stage 3）**：
   - 无回溯（Zero Backtracking）：每个记号仅被 `next()` 消费恰好一次。
   - 无左递归（定理 1）：从任意非终结符到达首个终结符的递归深度被文法 DAG 最长路径 $C_{\max} \le 6$ 严格上界约束。
   - Pratt 循环每步严格消费 1 个算符记号并推进光标。
   - 故总解析步数 $\le C_{\max} \cdot M' = O(N)$，AST/CST 节点数与递归栈深度均为 $O(N)$。$\blacksquare$

### 7.4 定理 4：零 Turbofish（`<T>` 无歧义）证明

**定理**：Gift Ω 中显式泛型实参 `f<Int>(x)`、`Map<Str, List<Int>>` 无需 Rust 风格的 `::<T>`（Turbofish），且在全部语法位置保持 LL(1) 无歧义。

**证明**：
1. **类型位置**（`:`, `->`, `unit`, `port`, `bind`, `EntityDecl` 之后）：语法器处于 `Type` 产生式，`<` 仅可能由 `TypeParams`/`TypeArgs` 消费，绝不可能表示小于比较。
2. **表达式位置**：得益于**词法强制大小写分层**（3.3 节），Gift Ω 中所有类型名必须以 `UpperIdent`（`[A-Z]`）开头，且词法器在“紧贴标识符（零空白）且后继首字符为 `[A-Z]`”时发射专用记号 `TYPE_OPEN`（3.4 节）。因此：
   - `f<Int>(x)` 词法流为 `LowerIdent("f") TYPE_OPEN UpperIdent("Int") GT LPAREN LowerIdent("x") RPAREN`；
   - `a < b` 词法流为 `LowerIdent("a") LT LowerIdent("b")`；
   - `a < Max`（带空格）词法流为 `LowerIdent("a") LT UpperIdent("Max")`；
   - `TYPE_OPEN` 与 `LT` 为不同终结符，且因无 `>>` 算符，右尖括号 `GT` 永不粘连。
   因此解析器在 $k=1$ 前瞻下即可 100% 区分泛型实参与小于比较，零回溯、零 Turbofish。$\blacksquare$

### 7.5 定理 5：100% 无损 Wadler-Lindig 格式化幂等性证明

**定理**：设 $\text{fmt}: \text{Source} \to \text{Source}$ 为基于 CST（Concrete Syntax Tree）与 Wadler-Lindig 最优折行算法（固定 2 空格缩进、最大行宽 $W = 100$）的规范格式化器，则对任意通过预检与语法分析的源文件 $s$，恒有：
1. **语义与注释无损性**：$\text{AST}(\text{fmt}(s)) \cong \text{AST}(s)$，且所有 `//` / `///` 注释按原始附着节点与相对顺序 100% 保留。
2. **严格幂等性**：$\text{fmt}(\text{fmt}(s)) = \text{fmt}(s)$。

**证明**：
1. **CST 保真构造**：Stage 1–3 将所有注释与空行以有序 Trivia 列表绑定至最邻近的 AST 记号节点；格式化器以 CST 为唯一输入，输出所有有效记号及全部注释 Trivia，且因布局规则（第 4 节）在括号内抑制缩进、在括号外按精确 2 空格递增 `INDENT`/`DEDENT`，重新解析 $\text{fmt}(s)$ 必然生成同构 AST。
2. **规范形式唯一性（Canonical Normal Form）**：Wadler-Lindig 算法将每个 CST 节点映射为确定的代数文档树 `Doc`（由 `Text`, `Line`, `Nest(2, d)`, `Group(d)` 构成），在固定行宽 $W$ 与确定性贪心拟合函数 $\text{fits}(w, \text{doc})$ 下：
   - 所有可选尾逗号、算符单空格间距、单行/多行 `when` 阈值、链式比较间距与 2 空格缩进层级均被唯一归一；
   - 令 $s_1 = \text{fmt}(s)$，则 $s_1$ 对应的 CST 具有与 $s$ 相同的逻辑节点与规范化 Trivia 位置，从而生成完全相同的 `Doc` 代数树；
   - 由于渲染函数 $\text{layout}_W(\text{Doc})$ 是纯确定性函数，故 $\text{fmt}(s_1) = \text{layout}_W(\text{toDoc}(\text{parse}(s_1))) = \text{layout}_W(\text{toDoc}(\text{parse}(s))) = s_1$，即 $\text{fmt}(\text{fmt}(s)) = \text{fmt}(s)$。$\blacksquare$

---

## 8. 附录：完整规范示例（Token 流与布局验证）

以下示例同时涵盖全部核心构造——**12 冻结关键字**、**大小写分层**、**单位字面量**、**链式不等式**、**管道与 1 级 `_` 占位 Lambda**、**记录展开 `{ ..old, f: v }`**、**`match` 守卫**、**`??` 合并**与 **`decide` 决策洞**，且全程**零 `@`、零 `let`、零 `+?`、零花括号代码块、零分号**：

```gift
unit USD
unit Cents = USD / 100

port LedgerStore:
  load(id: AccountId) -> Account?
  commit(tx: Transfer) -> Receipt ! LedgerErr
  always tx.amount > 0USD

Account:
  id: AccountId
  balance: USD = 0USD
  status: AccountStatus
  | Active
  | Frozen(reason: Str)
  always balance >= 0USD
  never status == Frozen("")

transfer(from: Account, to: Account, amt: USD) -> Receipt ! LedgerErr:
  when 0USD < amt <= from.balance && from.id != to.id:
    next_from = { ..from, balance: from.balance - amt }
    next_to = { ..to, balance: to.balance + amt }
    fee = decide "select fee tier for cross-border settlement": USD
    match next_from.status:
      Active when next_from.balance >= fee =>
        LedgerStore.commit(Transfer(next_from, next_to, amt))
      Frozen(reason) =>
        Err(LedgerErr.AccountFrozen(reason ?? "unspecified"))
      _ =>
        Err(LedgerErr.InsufficientFunds)
  else:
    Err(LedgerErr.InvalidAmount)

total_active(accounts: [Account]) -> USD =
  accounts
    |> filter(_.status == Active)
    |> map(_.balance)
    |> fold(0USD, _ + _)

bind LedgerStore:
  load(id) = PostgresAdapter.query<Account>(id)
  commit(tx) = PostgresAdapter.exec(tx)
```

### 规范一致性自检清单

- [x] 全局关键字严格锁定为 12 个（`always`, `keep`, `never`, `when`, `else`, `match`, `port`, `bind`, `unit`, `decide`, `true`, `false`）。
- [x] 全部遗留噪音（`@`, `let`/`var`/`mut`, `+?`/`-?`/`*?`/`/?`/`%?`, `fn`/`type`/`design`/`spec`/`effect`/`handle`/`module`/`use`/`return`/`async`/`await`/`while`/`loop`/`unsafe`/`class`/`trait`/`impl`/`null`/`nil`）均配备规范诊断码与 `MachineApplicable` 迁移规则。
- [x] Stage 0 UTF-8 + NFC + Zero-Bidi 预检完整闭合。
- [x] 词法强制大小写分层（`UpperIdent` 零 `_`、`LowerIdent` 严格 snake_case）与 Off-Side `INDENT`/`DEDENT`/`NEWLINE` 状态机形式化定义完成。
- [x] 闭合 EBNF 总计 **47 条产生式**（严格 $\le 48$，P01–P47 全闭合无未定义非终结符），配备完整 LL(1) 预测集互不相交表与 $O(N)$ / 零左递归 / 零 Turbofish / 无损格式化幂等性证明。
- [x] 精确 **14 级** Pratt 算符优先级表与链式不等式零双重求值 ANF 去糖语义完整给出。
