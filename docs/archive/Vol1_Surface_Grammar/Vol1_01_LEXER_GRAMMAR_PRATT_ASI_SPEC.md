# Gift v1.0 语言规范 — 卷一·第一章：词法文法、Pratt 优先级、虚拟分号（ASI）与 169 条 LL(2)/O(N) 表面语法架构

> **规范编号**：`GIFT-STD-V1.0-VOL1-01`（ISO/ECMA-262 规范级精度 · 纯设计规范，零 `.rs` 实现代码）
> **冻结基线**：Pure Unified Gift v1.0（M40–M42 冻结收敛版）
> **权威锚点**：
> - 冻结 EBNF 单一事实来源：`04_APPENDIX_A_FROZEN_EBNF.ebnf`（169 条产生式、17 个词法终结符、0 未定义/未使用非终结符、0 左递归）
> - Lean 4 核心门禁证明：`Gift14_FrozenEBNF169_LL2MachineCheck.lean`（主定理 `Gift14.gift_v1_frozen_surface_grammar_verified`，零 `sorry`、零自定义 `axiom`）
> **宪法硬预算**：`30` 全局保留关键字 · `0` `@` 属性记号（`TokenKind::At` 永久删除）· `20` 级无冲突 Pratt 优先级表 · `O(N)` 最坏时间复杂度 · `+0` LOC 至 Wall 2 `{syn, sha2}` TCB

---

## 0. 规范性声明与前端分层契约（Normative Scope）

本规范定义 Gift v1.0 前端（`gift-syntax` 阶段 `P0.0` 词法分析、`P0.5` 语法分析与 `gift fmt` 无损格式化）的**全部规范性规则**。任何声称符合 Gift v1.0 标准的编译器、LSP 服务器、格式化器或静态验证前端，必须严格遵守本规范中的自动机定义、错误码（`gift.diag.v1`）与复杂度上界：

| 阶段 | 组件 | 输入 / 输出 | 形式化不变量与复杂度保证 |
| :--- | :--- | :--- | :--- |
| **`P0.0`** | 源码编码预检与单遍词法转换器 $\mathcal{M}_{\text{lex}}$ | `UTF-8` 字节流 $\to$ 扁平 `Token` 序列 + `TriviaMap` | 单遍有界栈 $O(|s|)$，零回溯，零 `TokenKind::At`，零原始 Bidi 控制符 |
| **`P0.5`** | 双向 ASI + LL(2) 递归下降 + 20 级 Pratt 分析器 | `Token` 序列 $\to$ 无损 Red-Green CST + 强类型 AST | 严格 $O(N)$ 最坏时间，`failed_lt` 1-bit 记忆化（$\le 2N$），零死循环 |
| **`gift fmt`** | 无对齐（Align-Free）Wadler-Lindig 格式化器 | `(AST, TriviaMap)` $\to$ 规范化 `UTF-8` 源码 | 无损往返 `parse(fmt(A, T)) == (A, T)`，严格幂等 `fmt(fmt(s)) == fmt(s)` |

---

## 1. 词法文法规范（Lexical Grammar — Phase `P0.0`）

### 1.1 源码编码预检与 UTF-8 规范化（Source Encoding Preflight）

每个 `.gift` 源文件为有限字节序列 $B \in \{0,\dots,255\}^*$。在任何记号切分开始前，`P0.0` 必须执行单遍线性预检 $\mathsf{Preflight}(B)$：

1. **RFC 3629 UTF-8 有效性**：$B$ 必须合法解码为 Unicode 标量值序列 $S = c_0 c_1 \dots c_{m-1} \in \mathcal{U}^*$，其中 $\mathcal{U} = [\text{U+0000}, \text{U+D7FF}] \cup [\text{U+E000}, \text{U+10FFFF}]$。过长编码、孤立代理项、`0xF5..=0xFF` 及 UTF-16/UTF-32 BOM 一律触发 **`E-LEX-INVALID-UTF8`**。
2. **禁止 UTF-8 BOM**：若 $B[0..3] = \texttt{EF BB BF}$，立即触发 **`E-LEX-UTF8-BOM`**。
3. **禁止原始 NUL 字节**：$\forall i,\; c_i \neq \text{U+0000}$，否则触发 **`E-LEX-NUL-BYTE`**。
4. **规范行尾折叠**：所有 `\r\n`（`0x0D 0x0A`）在逻辑标量流中规范化为 `\n`（`0x0A`），同时 `ByteSpan` 保持原始字节偏移不变；孤立 `\r`（后不紧跟 `\n`）触发 **`E-LEX-BARE-CR`**。
5. **标识符与字符串 Unicode 卫生（NFC + 零 Trojan Source Bidi）**：
   - 标识符仅允许 ASCII 子集（自动处于 Unicode NFC 规范形式），彻底消除同形异义（confusable）欺骗风险；字符串内部字面文本保留有效 UTF-8 标量序列，边界入口由标准库 `TaintGate` 执行 NFC/NFKC/UTS#39 归一化。
   - **12 码点双向控制符全局禁令**：定义禁用集合：
     $$\mathcal{B}_{\text{bidi}} = \{\text{U+202A}..\text{U+202E},\; \text{U+2066}..\text{U+2069},\; \text{U+200E},\; \text{U+200F},\; \text{U+061C}\}$$
     $\forall i,\; c_i \notin \mathcal{B}_{\text{bidi}}$。无论出现在代码、注释（`//`、`/* */`）还是字面量（`"..."`、`r#"..."#`）中，一律立即拒绝并报告 **`E-LEX-BIDI`**（同 `E-LEX-UNICODE-BIDI`）。构造 Bidi 标量的唯一合法方式是在转义字符串或字符字面量中使用 ASCII 转义 `\u{202E}`。

### 1.2 词法记号记录结构与显式删除 `TokenKind::At`（Zero-`@` 宪法约束）

词法转换器 $\mathcal{M}_{\text{lex}}$ 输出的每个非琐碎（non-trivia）记号为确定性四元组：

$$t_i = \bigl(\,\mathsf{kind}_i \in \mathcal{K},\; \mathsf{span}_i = [s_i, e_i),\; \mathsf{leading\_nl}_i \in \mathbb{B},\; \mathsf{glued}_i \in \mathbb{B}\,\bigr)$$

- **`leading_newline`（`leading_nl`）**：当且仅当自上一非琐碎记号 $t_{i-1}$ 结束至 $t_i$ 开始之间的琐碎字节 $[e_{i-1}, s_i)$ 中包含至少一个 `\n`（包括多行块注释 `/* ... \n ... */` 内部或 `//` 末尾换行）时为 `true`。
- **`glued_to_prev`（`glued`）**：当且仅当 $i > 0 \land e_{i-1} = s_i$（与前一非琐碎记号之间零空白、零注释）时为 `true`，用于驱动 `LEX-05` 原子 `>` 融合。
- **显式删除 `TokenKind::At`（零 `@` 属性表面）**：
  - `TokenKind` 枚举在结构上**永久删除 `TokenKind::At`**，词法字母表 $\mathcal{K}$ 中不存在任何对应 `@` 或以 `@` 为前缀的构造子。
  - Lean 4 核心门禁 `Gift14_FrozenEBNF169_LL2MachineCheck.lean` 机械证明了以下 4 条零 `@` 定理：
    - `Gift14.Keywords.no_at_in_keywords : ∀ k ∈ keywords, k ≠ "@"`
    - `Gift14.Keywords.no_at_prefix_in_keywords : ∀ k ∈ keywords, k.toList.head? ≠ some '@'`
    - `Gift14.Keywords.lookupKeyword_never_at : lookupKeyword "@" = none`
    - `Gift14.tokenKind_zero_at_attr : ∀ t : TokenKind, t.lexemeTag ≠ "@"`
  - 词法器在任何非字符串/非注释位置遇到字节 `0x40`（`@`）时，必须立即拒绝并发出 **`E-LEX-NO-AT`** / **`E-SYN-NO-AT-ATTR`**（`MachineApplicable` 诊断：引导改用 `type` / `spec` / `design` / `derive(...)` / `#N` 线标签 / `///` 文档注释 / `gift.toml`）。
  - 同时在 `P0.0` 永久封禁的遗留/冲突记号包括：`nil`/`null`（`E-LEX-NO-NIL`，改用 `None`）、`?.`（`E-LEX-BANNED-OPERATOR`，避免与 `Db.load(id)?.balance` 冲突）、`++`/`--`/`~`/`$`/`?:`、复合赋值 `+=`/`-=`/`*=`/`/=`（在表面语法中保持受检溢出显式可见；注：`Gift14` 核心门禁模型中保留了 `assignOpTokens` 以证明通用赋值语句 LL(2) 互斥性）。

### 1.3 标识符词法分层（Type-vs-Value Lexical Stratification）

Gift v1.0 在词法层强制分离类型命名空间与值命名空间，从根源消除 C++/Rust/Scala 式的类型/值解析歧义：

| 终结符 | 精确词法正则（ASCII / NFC） | 合法语法角色 | 违规诊断 |
| :--- | :--- | :--- | :--- |
| **`UpperIdent`** | `[A-Z][A-Za-z0-9]*`（严格 PascalCase，**零 `_`**） | 类型名、类型参数、效应名、`design` 名、类型状态、枚举构造子、关联 `const`（如 `SCALE`） | `Order_Id`、`MAX_SIZE` $\to$ `E-LEX-CASE-VIOLATION` |
| **`LowerIdent`** | `[a-z][a-z0-9_]*` 或 `_[a-z0-9_]+`（严格 `snake_case`） | 变量、字段、参数、函数、`on` 迁移名、模块段、37 个上下文关键字 | `orderId`、`_Order` $\to$ `E-LEX-CASE-VIOLATION` |
| **`Underscore`** | `_`（单字符，后不紧跟 `[A-Za-z0-9_]`） | 通配模式、1 级占位 Lambda、类型推导洞 `Vec<_>`、线协议墓碑 `_ #N` | — |

### 1.4 数值、精确 `Decimal`、进制与 SI/IEC 单位字面量 DFA（`LEX-01` / `LEX-02`）

所有数值字面量均以 ASCII `[0-9]` 起始；一元负号 `-` 永远作为独立的 `TokenKind::Minus`（第 19 级前缀运算符）切分，绝不粘连进数值记号。

```ebnf
IntLit      ::= DecDigits
              | "0x" HexDigits
              | "0b" BinDigits
              | "0o" OctDigits
DecLit      ::= DecDigits "." DecDigits             (* 禁止尾随点 "1." -> E-LEX-TRAILING-DOT *)
DurationLit ::= DecDigits ( "ns" | "us" | "ms" | "s" | "m" | "h" )
BytesLit    ::= DecDigits ( "B" | "KiB" | "MiB" | "GiB" | "TiB" )

DecDigits   ::= [0-9] ( "_"? [0-9] )*               (* 严格禁止前导/尾随 "_" 与连续 "__" *)
HexDigits   ::= [0-9a-fA-F] ( "_"? [0-9a-fA-F] )*
BinDigits   ::= [01] ( "_"? [01] )*
OctDigits   ::= [0-7] ( "_"? [0-7] )*
```

**强制词法裁决规则（零歧义矩阵）**：
1. **精确 `Decimal` 与无尾随/前导点（`LEX-01`）**：
   - 仅当十进制数字后 2 字节前瞻满足 `peek(0) == '.' && peek(1) ∈ [0-9]` 时才产出 `DecLit`（默认上下文类型 `Decimal<S>`，零二进制浮点舍入误差；仅在显式标注 `F64`/`F32` 时转为浮点）。
   - `1..10` 与 `1..=10` 因 `peek(1) == '.'` 产出 `IntLit` + `DotDot`/`DotDotEq`；`1.abs()` 因 `peek(1) ∈ [a-z_]` 产出 `IntLit` + `Dot` + `LowerIdent`。
   - 尾随点 `1.` 立即触发 **`E-LEX-TRAILING-DOT`**（建议 `1.0`）；前导点 `.5` 非法。
   - **嵌套元组索引 `pair.0.1` 拆分**：词法器保持 100% 上下文无关，将 `pair.0.1` 切分为 `[LowerIdent("pair"), Dot, DecLit("0.1")]`；`P0.5` 后缀 `.` 规则检测到 `DecLit(s)` 满足纯十进制 `^\d+\.\d+$`（零 `_`）时，无回溯拆分为 `TupleIndex(0)` 与 `TupleIndex(1)`（深链 `t.0.1.2` 同理）。
2. **`_` 分隔符约束**：`_` 仅允许严格夹在两个有效数位之间；`100_`、`0x_FF`、`100_ms`、`1__0` 一律触发 **`E-LEX-INVALID-NUMERIC`**。
3. **SI/IEC 单位后缀仅限十进制整数（`LEX-02`）**：
   - 时间后缀（SI 单调纳秒 `ns`/`us`/`ms`/`s`/`m`/`h` $\to$ `QtyU64<NanoSec>`）与字节后缀（IEC 二进制 `B`/`KiB`/`MiB`/`GiB`/`TiB`）**仅可附着于十进制 `DecDigits`**。
   - `0x1B` 进入 `HexDigits` 状态，绝不与 `B` 后缀冲突（值为 27）；`1.5s`、`2.5MiB`、非 IEC 十进制 `10KB`/`4MB` 及历法单位 `7d`/`1mo` 均触发 **`E-LEX-BAD-UNIT`**（保障 `u64` 纳秒/字节精确无截断表示与 `CivilDuration` 隔离）。

### 1.5 字符串插值栈、去缩进多行字符串与字节字面量（`LEX-03`）

词法器维护有界插值状态栈 $\sigma = \texttt{interp\_stack}: \text{Vec}\langle\phi\rangle$，每帧为五元组 $\phi = (b, p, k, f, q)$（依次为大括号深度、圆括号深度、方括号深度、格式说明符标志 `in_fmt_spec`、引号类型 `Single | Multi`），栈深严格受 `[limits.syntax].max_parse_depth` 约束（越界触发 **`E-SYN-MAX-DEPTH`**）：

1. **单遍插值切分状态转移表**：
   - 进入 `"..."` 或 `"""\n..."""` 时置 $\eta = \bot$（未见插值）。若扫描至闭合引号仍为 $\eta = \bot$，产出静态字面量 **`StrLit`**（合法用于 `PatAtom` 与 `ConstAtom`）；否则产出 **`StrEnd`**。
   - 支持转义：`\\`, `\"`, `\'`, `\{`, `\}`, `\n`, `\r`, `\t`, `\0`, `\x[0-7][0-9a-fA-F]`（`\x80..\xFF` 触发 `E-LEX-HEX-ESCAPE-OUT-OF-ASCII`）, `\u{H..HHHHHH}`（仅限合法 Unicode 标量值，拒绝代理项 `D800..DFFF`）。
   - 遇到未转义 `{` 时：若 $\eta = \bot$ 产出 **`StrStart`**，否则产出 **`StrPart`**；压入新帧 $(0, 0, 0, \bot, q)$ 并切回 `Normal` 态词法分析。
   - 在激活插值态（栈顶 $\phi = (b, p, k, \bot, q)$）下，精确转移如下：

| 输入字符 | 条件守卫 | 栈帧更新与输出记号 | 语义作用 |
| :---: | :--- | :--- | :--- |
| `(` / `)` | 任意 | $p \leftarrow p + 1$ / $\max(0, p - 1)$；产出 `LParen` / `RParen` | 保护函数调用命名实参中的 `:` |
| `[` / `]` | 任意 | $k \leftarrow k + 1$ / $\max(0, k - 1)$；产出 `LBracket` / `RBracket` | 保护字面量映射 `["a": 1]` 中的 `:` |
| `{` | 任意 | $b \leftarrow b + 1$；产出 `LBrace` | 支持插值内嵌套记录与代码块 |
| `}` | $b > 0$ | $b \leftarrow b - 1$；产出 `RBrace` | 关闭内层块/记录，保持插值态 |
| `:` | $(b, p, k) = (0, 0, 0)$ | $f \leftarrow \top$；产出 **`FmtColon`**，切入 `FmtSpecScan` | 唯一零冲突触发格式说明符（如 `:.2`） |
| `:` | $(b, p, k) \neq (0, 0, 0)$ | 保持栈帧；产出普通 `Colon` | `calc(tax: rate)`、`{ a: 1 }` 零误判 |
| `}` | $b = 0$ | 弹出栈顶 $\phi$；恢复 `Str(q, ⊤)` | 结束当前插值段并续扫字符串文本 |

   - 进入 `FmtSpecScan` 后扫描至未转义 `}`（禁止 `{`、`\n`、EOF，否则 **`E-TYP-INVALID-FMT-SPEC`**），产出 **`FmtSpec`**，弹出 $\phi$ 并恢复 `Str(q, ⊤)`。

2. **多行去缩进字符串（`"""..."""`）**：开栅栏 `"""` 后必须紧跟 `\n`；闭栅栏 `"""` 必须独占一行且前导仅含水平空白前缀 $P \in \{\texttt{' '}, \texttt{'\t'}\}^*$。每个非空内部行必须以精确字节前缀 $P$ 开头并在词法期剥离（否则 **`E-LEX-MULTILINE-INDENT`**）；空白行归零为 `""`，闭栅栏前最后一个 `\n` 剥离。插值运行时输出不参与二次缩进剥离。
3. **原始字符串与字节字面量（2–3 字节前瞻，零并置冲突）**：

| 前缀形式 | 产出终结符 | 内部校验与约束 |
| :--- | :--- | :--- |
| `r"..."` / `r#"..."#` / `r"""..."""` | `StrLit` | `#` 数量 $h \le H_{\max} = 255$；零转义、零插值；仍受 `E-LEX-BIDI` 约束 |
| `b"..."` / `b"""\n..."""` | `ByteStrLit` | 可打印 ASCII `0x20..=0x7E` + `ByteEscape`（`\x00..\xFF`）；非 ASCII 或 `\u{...}` $\to$ `E-LEX-NON-ASCII-BYTE-LIT` |
| `br"..."` / `br#"..."#` | `ByteStrLit` | 零转义，严格 ASCII `0x01..=0x7F`（`>= 0x80` $\to$ `E-LEX-NON-ASCII-BYTE-LIT`） |
| `b'c'` | `ByteCharLit` | 精确单 ASCII 字节或 `ByteEscape`，类型固定为 `U8` |
| `x"de ad_be ef"` | `ByteStrLit` | 仅允许 `[0-9a-fA-F]`、`_` 与 ASCII 空白；须偶数半字节，否则 `E-LEX-INVALID-HEX-BYTES` |

### 1.6 琐碎信息（Trivia）、文档注释与无损 `TriviaMap` 格式化架构

| 语法 | 琐碎/记号类型 | 规范语义与边界约束 |
| :--- | :--- | :--- |
| `// ...`、`//// ...` | `TriviaKind::LineComment` | 4 条及以上斜杠 `////` 严格为普通行注释，**非**文档注释；末尾 `\n` 置下一记号 `leading_newline = true`。 |
| `/// ...` | `TriviaKind::DocOuter` | 满足 `bytes[2] == '/' && bytes.get(3) != Some('/')`；附着于后续声明并导出至 `GFI1 v2`。 |
| `//! ...` | `TriviaKind::DocInner` | 模块级内部文档注释，仅合法位于文件首部第一条 `TopItem` 之前。 |
| `/* ... */` | `TriviaKind::BlockComment` | **支持任意嵌套**（深度计数器 $d \ge 1$）；内部若含 `\n` 则置后续记号 `leading_newline = true`；未闭合触发 `E-LEX-UNCLOSED-COMMENT`。 |
| `#` | `TokenKind::Hash` | **绝非注释！**独立标点记号，统一支持尾随线标签 `#1` 与墓碑范围 `_ #5..=6`；行首误作注释触发 `E-SYN-HASH-COMMENT`。 |

**无损 Red-Green CST 与 `TriviaMap` 双向投影**：
```text
record TokenFlags(u8)  { leading_newline, glued_to_prev, is_trivia, has_error }
record GreenTokenData  { kind: SyntaxKind(u16), flags: TokenFlags, text: SmolStr }
record GreenNodeData   { kind: SyntaxKind(u16), text_len: u32, flags: NodeFlags(u8),
                         structural_hash: u64, children: Box<[GreenElement]> }
record AttachedComment { kind: TriviaKind, blank_lines_before: u8, blank_lines_after: u8,
                         same_line_as_prev: Bool, same_line_as_next: Bool }
record TriviaMap       { leading: Map<NodeId, Vec<AttachedComment>>,
                         trailing: Map<NodeId, Vec<AttachedComment>>,
                         dangling: Map<NodeId, Vec<AttachedComment>>,
                         eof: Vec<AttachedComment> }
```
- **字节无损与安全内存模型**：Green Tree 仅存相对字节长度 `TextSize(u32)`，与绝对偏移无关，满足 $\forall s \in \text{UTF-8}^*,\; \mathsf{text}(\mathsf{parse\_cst}(s)) = s$（含语法错误源码）；Red Facade（`SyntaxNode` / `SyntaxToken`）在 `#![forbid(unsafe_code)]` 下惰性计算绝对偏移并支撑 `<5ms` p95 增量重解析。
- **`TriviaMap` 四步附着规则**：单遍 $O(N)$ 将所有注释归属至语义拥有者：(1) 文件首 `//!` 归属 `SourceFile.leading`；(2) 同行尾注释上提至以 `prev_tok` 结尾的最高语义祖先（止于容器与逗号之前，确保 `match`/`race` 臂的 `,` 永不被注释吞没；行内 `/* ... */` 紧邻同行后继记号时归属后继 `leading`）；(3) 闭合定界符 `}`/`)`/`]` 前的注释归属容器 `dangling`；(4) 其余行首注释上提至以 `next_tok` 起始的最高语义祖先 `leading`（保留饱和空行 `0/1`）。当 `gift fmt` 规则 `F6` 省略冗余 `by smt` 时，尾注释已附着于外层 `SpecClause`，实现**零注释丢失**。
- **无对齐 Wadler-Lindig 代数（`gift fmt` `F1`–`F12`）**：`Doc` IR 刻意删除 `Align` 组合子（缩进严格为 `2` 空格倍数，实现 $O(1)$ Diff 局部性），多行 `"""..."""` 以 `Doc::Opaque` 逐字节保真。定理 **T8/T9** 证明：$\mathsf{ast}(\mathsf{parse\_cst}(\mathsf{fmt}(s))) \equiv_{\text{norm}} \mathsf{ast}(\mathsf{parse\_cst}(s))$ 且 $\mathsf{fmt}(\mathsf{fmt}(s)) = \mathsf{fmt}(s)$。

---

## 2. 冻结 30 全局关键字注册表（Frozen 30 Global Keywords Registry）

### 2.1 宪法零扩容禁令（Why Zero Additional Keywords Are Permitted）

依据 Gift v1.0 宪法 Law 6，全局保留字严格冻结于 **30 个**，永不允许新增全局保留字，理由有三：
1. **词法空间零污染**：保留字越少，业务领域字段名（如 `states`、`from`、`timeout`、`residual`、`within`、`trust`、`extern`、`const`）越不易与语言关键字碰撞。
2. **LL(2) 判定表闭合性**：所有新增或扩展语法（如 `spec` 全部验证子句、`design` 状态机头、FFI ABI 修饰符、方差标记）均已通过 **37 个严格 LL(2) 互斥的上下文关键字**（词法上永远为 `LowerIdent`）无歧义吸收。
3. **Lean 4 机械门禁锁定**：`Gift14.Keywords.allKeywords_length : allKeywords.length = 30` 与 `keywords_nodup` 以内核归约（`rfl` / `decide`）硬编码冻结，任何超额关键字都将直接导致 Core Gate 验证失败。

### 2.2 权威 30 全局关键字注册表（`04_APPENDIX_A_FROZEN_EBNF.ebnf` 表面规范）

| # | 关键字 | 语法类别（Grammar Category） | 规范角色与语义锚点 |
| :-: | :--- | :--- | :--- |
| 1 | `use` | 顶层导入 | 模块路径导入与 `export use` 门面重导出（`UseDecl`） |
| 2 | `type` | 顶层声明 | 值优先记录、封闭和类型（`| ..` 开放枚举）、`opaque` 包装与精化类型（`TypeDecl`） |
| 3 | `effect` | 顶层声明 | 代数效应签名、效应束、`!CPS` 屏障、外部 `extern` 效应（`EffectDecl`） |
| 4 | `fn` | 顶层/函数类型 | 零染色函数声明（`FnDecl`）、`const fn`、函数类型 `fn(T) -> U` |
| 5 | `handle` | 顶层声明 | 效应解释器、`coherent handle`、外部符号绑定 `by extern`（`HandleDecl`） |
| 6 | `spec` | 顶层/成员声明 | 统一形式化规约、精化律、守恒律、单测、属性测试与 DST 混沌块（`SpecDecl`） |
| 7 | `design` | 顶层声明 | Zone A 有界状态机与持久化实体自动切片 `design Name(id) in Db`（`DesignDecl`） |
| 8 | `export` | 可见性修饰 | 公开可见性 `export` / `export(pkg)` / `export(workspace)`（取代 `pub`） |
| 9 | `let` | 绑定语句 | 不可变模式绑定 `let pat = expr`、`const let`、可选 `else`/`compensate` |
| 10 | `var` | 可变绑定/传参 | MVS-2A 局部可变绑定 `var x = e` 与调用点显式可变借用实参 `f(var x)` |
| 11 | `if` | 控制流表达式 | 条件分支 `if cond { ... } else { ... }`、`if let` 与 `const if` |
| 12 | `else` | 分支/守卫回退 | `if`/`let ... else`/`when ... else` 回退分支（位于 `EXPR_CONT` / `CLAUSE_CONT`） |
| 13 | `match` | 模式匹配 | 穷尽性模式匹配表达式 `match scrutinee { Pat when guard => expr }` |
| 14 | `for` | 迭代/目标绑定 | Zone A 自动 `BoundedFold` 迭代、`const for`、`handle ... for`、`spec ... for` |
| 15 | `while` | 条件循环 | 条件循环 `while cond { ... }` 与 `while let`（取代已删除的 `loop`） |
| 16 | `break` | 跳转语句 | 退出当前循环（可选返回值 `break expr`，受 ASI-4 换行守卫保护） |
| 17 | `continue` | 跳转语句 | 跳过当前迭代进入下一轮（无操作数，换行必插 `VIRTUAL_SEMI`） |
| 18 | `return` | 跳转语句 | 从当前函数/迁移返回（可选 `return expr`，受 ASI-4 换行守卫保护） |
| 19 | `with` | 效应/作用域 | 无括号效应行 `with Db + Clock`、内联作用域 `with Db.tx(cap) { ... }` |
| 20 | `when` | 守卫/前置条件 | `type ... when`、`design` 迁移守卫 `when ... else`、`match` 守卫、`spec` 前置条件 |
| 21 | `fail` | 错误发散 | 触发类型化错误 `fail expr`（第 2 级前缀发散形式，跨换行永续） |
| 22 | `catch` | 错误恢复 | 统一错误捕获 `expr catch { ... }` / `expr catch pat => expr`（第 4 级） |
| 23 | `in` | 归属/迭代/逆变 | `for x in xs`、`design X in Db`、`effect E in Zone`、泛型逆变 `in T` |
| 24 | `as` | 转换/别名/绑定 | 类型转换 `e as T`（第 18 级）、导入/线名别名 `as "wire"`、模式绑定 `Pat as id` |
| 25 | `is` | 模式收窄 | 流敏感类型收窄谓词 `expr is Pat`（第 8 级非结合，RHS 切入 `Pat` 模式） |
| 26 | `parallel` | 结构化并发 | 零染色并发块 `parallel { ... }` 与有界并发迭代 `parallel(limit: N) for ...` |
| 27 | `race` | 竞争并发 | 多路竞速 `race { arm => ..., timeout(d) => ... }`（自动取消败者） |
| 28 | `self` | 接收者/精化主体 | `design` 实体当前状态引用与 `type ... when self >= 0` 精化值引用 |
| 29 | `true` | 布尔字面量 | 静态布尔真值 `BoolLit`（合法用于 `PatAtom` 与 `ConstAtom`） |
| 30 | `false` | 布尔字面量 | 静态布尔假值 `BoolLit`（合法用于 `PatAtom` 与 `ConstAtom`） |

### 2.3 Lean 4 门禁 `Gift14` 与 `04_APPENDIX_A` 关键字双射对账（Zero-Drift Reconciliation）

Lean 4 核心门禁 `Gift14_FrozenEBNF169_LL2MachineCheck.lean` 独立机械验证了一个 **30 关键字 × 8 顶层构造** 的核心文法内核（`Gift14.Keywords.Keyword`），与 `04_APPENDIX_A_FROZEN_EBNF.ebnf` 保持严格 30 词预算守恒，二者精确映射如下：

- **共同冻结核（23 词）**：`use, type, effect, fn, handle, spec, design, let, var, if, else, match, for, in, while, break, continue, return, with, when, fail, true, false`。
- **7 词精确映射**：`Gift14` 核心门禁将 `module, pub, loop, on, must, forbid, conserves` 计入其 30 词内核以证明 8 顶层构造（含显式 `module` 声明）与 `spec` 核心律的 LL(2) 互斥性；`04_APPENDIX_A` 完整表面语法将 `pub` 规范为 `export`、`loop` 规约为 `while true`、`module` 默认由文件路径隐式推导（同时兼容文件首部显式 `module path.name` 声明）、将 `on`/`must`/`forbid`/`conserves` 划归为 37 个 LL(2) 互斥上下文关键字，并将释放出的 7 个全局槽位分配给 `export, as, is, catch, parallel, race, self`——总预算在两侧均严格锁定 **30**，零膨胀。

### 2.4 37 个严格 LL(2) 互斥上下文关键字（Contextual Keywords）

以下 37 个词在 `P0.0` 永远作为普通 `LowerIdent` 切分，仅在精确 $\mathsf{LA}_2$ 上下文中触发语法角色，其余位置可自由用作变量、字段或函数名：

- **可见性与修饰（6）**：`pkg` / `workspace`（仅 `export(...)` 内）、`opaque`（`=` 后且 `LA(2) ≠ "."`）、`coherent`（`LA(2) == handle`）、`extern`（`TopItem` `LA(2) == StrLit` 或 `HandleDecl` `by` 后）、`const`（`LA(2) ∈ {fn, let, if, for, UpperIdent}`）。
- **结构、泛型与并发（8）**：`derive`（`TypeDecl` 尾 `LA(2) == "("`）、`out`（`TypeParam` 协变 `LA(2) == UpperIdent`）、`by`（`HandleDecl` / `Evidence`）、`states`（`DesignMember` `LA(2) == "{"`）、`init`（`DesignMember` `LA(2) == "("`）、`from`（`OnDecl` `LA(2) == UpperIdent`）、`timeout`（`RaceArm` `LA(2) == "("`）、`compensate`（`LetStmt` 尾 `LA(2) == "{"`）。
- **`design` / `spec` 子句与证据（23）**：`on`、`must`、`forbid`、`conserves`、`eventually`、`unique`、`residual`、`within`、`example`、`property`、`simulate`、`expect`、`cases`、`forall`、`exists`、`any`、`err`、`smt`、`induction`、`rank`、`dst`、`trust`、`decide`（`LA(2) == StrLit`）。所有 37 词均在 M42 Doc 97 定理 **T5/T7** 逐条证成 $\mathsf{LA}_2(\text{kw}) \cap \mathsf{LA}_2(\text{id}) = \emptyset$。

---

## 3. 20 级无冲突 Pratt 运算符优先级与结合性表（Phase `P0.5`）

### 3.1 完整 1–20 级绑定力表（Tier 20 最紧 $\to$ Tier 1 最松）

在 Pratt 算法中，第 $k$ 级左结合二元运算符采用 `(lbp, rbp) = (10k, 10k + 1)`，右结合采用 `(10k + 1, 10k)`，非结合采用 `(10k, 10k)` 并在 RHS 规约后显式拒绝同级链式连接（触发 **`E-SYN-AMBIGUOUS-PREC`**）。Lean 4 门禁 `Gift14.Pratt` 对全 20 级证明了满射覆盖性（`prec_covers_all_20_tiers`）、同级结合性唯一性（`tier_assoc_unique`）、零移进-规约冲突（`pratt_no_shift_reduce_conflict`）及 `(lBP, rBP)` 等价定理（`shouldShift_iff_bindingPower`）。

| Tier | `(lbp, rbp)` | 运算符类别 | 精确运算符集合 | 结合性 | 语法域与特殊约束 |
| :-: | :-: | :--- | :--- | :---: | :--- |
| **20** | `(200, 201)` | **后缀主操作（Postfix）** | `.field`, `.0`, `.m(args)`, `f(args)`, `f<T>(args)` / `.<T>`, `xs[i]`, `?` | Left | `(`, `[`, `<T>` 严格要求 `!leading_newline` |
| **19** | `(-, 190)` | **前缀一元（Prefix）** | `!`（逻辑非 / `Wrap<U>` 按位取反）, `-`（算术取负） | Right | 仅 `Expr` 模式（与类型 `!` 和 `Arg` `var` 互斥） |
| **18** | `(180, 181)` | **显式类型转换（Cast）** | `as TypeRef` | Left | 仅 `Expr`（`Pat as id` 仅在 `Pat` 模式） |
| **17** | `(170, 171)` | **乘除模与受检传播** | `*`, `/`, `%`, **`*?`**, **`/?`**, **`%?`** | Left | 数值 / `Decimal<S>` / `Qty<D, S>`；`*?`/`/?`/`%?` 溢出/除零传播至 `! E` |
| **16** | `(160, 161)` | **加减与受检传播** | `+`, `-`, **`+?`**, **`-?`** | Left | 数值 / `Decimal<S>` / `Qty<D, S>` / 仿射量；`+?`/`-?` 溢出传播 |
| **15** | `(150, 151)` | **按位移位（Shift）** | `<<`, `>>` *（原子 `Gt+Gt` 融合）* | Left | 仅 `Wrap<U>` / 无符号整数；`>>` 需 `glued_to_prev == true` |
| **14** | `(140, 141)` | **按位与（Bitwise AND）** | `&` | Left | 高于 `==`（根除 C/Go/Rust 的 `flags & mask == 0` 陷阱） |
| **13** | `(130, 131)` | **按位异或（Bitwise XOR）** | `^` | Left | 仅 `Wrap<U>` / 无符号整数 |
| **12** | `(120, 121)` | **按位或（Bitwise OR）** | `\|` | Left | 仅 `Expr` 模式（与模式 `PatOr` 及错误联合 `ErrorUnion` 模式隔离） |
| **11** | `(110, 110)` | **范围（Range）** | `..`, `..=` | **Non-assoc** | `0..n`, `0..=n`；链式 `a..b..c` 拒绝 |
| **10** | `(100, 101)` | **数据管道（Pipeline）** | `\|>` | Left | 首参注入 + **`PREC-02` 管道步 `?` 脱糖律** |
| **9** | `(90, 90)` | **关系比较（Relational）** | `==`, `!=`, `<`, `<=`, `>`, `>=` *（原子 `Gt+Eq` 融合）* | **Non-assoc** | 禁止链式 `a < b < c`（`E-SYN-AMBIGUOUS-PREC`） |
| **8** | `(80, 80)` | **模式收窄（Narrowing）** | `is Pat` | **Non-assoc** | RHS 切入 `Pat` 模式；`!e is Pat` 触发 `E-SYN-UNARY-NOT-BEFORE-IS` |
| **7** | `(70, 71)` | **逻辑与（Logical AND）** | `&&` | Left | 短路 `Bool` |
| **6** | `(60, 61)` | **逻辑或（Logical OR）** | `\|\|` | Left | 短路 `Bool` |
| **5** | `(51, 50)` | **可选合并（Coalesce）** | `??` | Right | `Option<T>`（`T?`）：`a ?? b ?? c` $\equiv$ `a ?? (b ?? c)` |
| **4** | `(40, 41)` | **错误恢复（Catch）** | `catch { MatchArm* }` / `catch Pat => Expr` | Left | 单臂 RHS 以 `rbp = 20` 解析（支持 `catch e => fail .Wrap(e)`） |
| **3** | `(31, 30)` / `(30, 30)` | **规约逻辑（Spec Logic）** | `==>` *（Right）*, `<==>` *（Non-assoc）* | Right / Non | 仅 `spec` 子句；混用 `==>` 与 `<==>` 须显式括号 |
| **2** | `(-, 20)` | **Lambda 与错误发散** | `params => body`, `fail expr` | Right | `x => x + 1`, `(a, b) => a + b`, `opt ?? fail .NotFound` |
| **1** | `(11, 10)` | **语句赋值（Assign）** | `=` | Right | **仅限语句顶层**（`PlaceExpr = Expr`，返回 `Unit`，禁止嵌套入子表达式） |

### 3.2 关键运算符与特殊语法机制规范

1. **受检传播算术（`+?`, `-?`, `*?`, `/?`, `%?`）**：
   - 在 `P0.0` 作为单一双字符记号切分（绝不拆分为 `+` 与 `?`），在 `P0.5` 与对应普通算术运算符共享第 16/17 级优先级。
   - 在 Zone A（`core_m0` / `--strict`）中，裸 `+`/`-`/`*`/`/` 要求 Wall 2 静态证成无溢出/无除零（否则 `E-TYP-UNCHECKED-OVERFLOW`）；而 `a +? b` 将溢出路径静态提升为 `Fail<ArithOverflow>` 并自动传播至函数签名的 `! E` 错误行。
2. **管道步 `?` 脱糖律（`PREC-02`）**：
   - 因后缀 `?`（Tier 20）紧于 `|>`（Tier 10），`req |> parse()? |> validate()?` 初始解析为 `Pipe(req, Try(Call(parse, [])))`。
   - `P0.5` 局部 $O(1)$ 规范化：凡 `Pipe(lhs, Try(inner))` 且 `inner` 为合法管道目标（`Call`/`MethodCall`/`Path`），一律重写为 `Try(Pipe(lhs, inner))` $\equiv$ `validate(parse(req)?)?`。
3. **开放错误提升 `| ..SubErr`（Error-Lifting）**：
   - 严格位于函数/迁移签名的 `ReturnClause`（类型模式）：`ReturnClause ::= "->" TypeRef ("!" ErrorUnion)? | "!" ErrorUnion`，其中 `ErrorUnion ::= ErrorAtom ("|" ErrorAtom)*`，`ErrorAtom ::= ".." TypeRef | TypeRef`。
   - 示例：`fn settle() -> Receipt ! InvalidState | ..LedgerErr` 将 `LedgerErr` 全部变体扁平提升并入当前错误并集（与类型体内 `type AppErr = | Overflow | ..SubErr` 一致），且与 Tier 12 按位 `|` 及 `PatOr` `|` 处于完全隔离的语法模式，零冲突。
4. **无 Turbofish 泛型应用 `<T>` 与 `.<T>` 规范演进**：
   - **v1.0 冻结标准（直接 `f<T>(x)`，零 Turbofish）**：Gift v1.0 永久废除 Rust `::<T>`（触发 `E-SYN-TURBOFISH` / `E-LEX-BANNED-OPERATOR`），允许直接书写 `f<T>(x)` 与 `Map<Str<32>, Vec<Int>>.new()`。其类型无关、严格 $O(N)$ 消歧由四步机制保证：
     1. **Law 7 快速拒绝**：`LA(1) == "<"` 且 `!leading_newline` 时，检查 `LA(2)` 是否属于 $\mathsf{FIRST}_1(\texttt{TypeArg})$（`a < b, c > d` 因 `LA(2) == Lower("b"), LA(3) == "," ≠ "."` 在 $O(1)$ 立即拒绝）；
     2. **原子 `Gt` 消费**（见下条）；
     3. **分离后继检查（`FOLLOW_TYPE_ARGS`）**：设参数个数为 $r \ge 1$，闭合 `>` 后紧跟记号 $t_{\text{after}}$ 满足 $t_{\text{after}} \in \mathcal{F}_{\text{strict}} = \{\texttt{(}, \texttt{\{}, \texttt{.}, \texttt{[}, \texttt{?}, \texttt{as}, \texttt{is}, \texttt{|>}, \texttt{,}, \texttt{)}, \texttt{]}, \texttt{;}, \texttt{\}}, \texttt{VIRTUAL\_SEMI}, \texttt{EOF}\}$ 或 $(r = 1 \land t_{\text{after}} \in \mathcal{F}_{\text{binop}})$ 才提交（故 `bar(a < Mode.Fast, Mode.Slow > -1)` 因 $r=2$ 且 `-` $\notin \mathcal{F}_{\text{strict}}$ 安全回退）；
     4. **1-bit `failed_lt: BitVec` 记忆化**：任一 `<` 偏移 $i$ 试探失败即置 `failed_lt[i] = 1` 并回退，保证全文件试探总步数 $\le 2N$（定理 **T3**）。
   - **关于 `.<T>` 点式显式类型应用**：早期 LL(1) 草案曾采用 `f.<T>(x)`（在 `PostfixOp` 的 `.` 后匹配 `<`）规避 `<` 回溯；M30–M40 升级为直接 `f<T>(x)` + `failed_lt` 方案后，`f.<T>(x)` 在 `P0.5` 可触发 `MachineApplicable` 诊断统一规范为 `f<T>(x)`，彻底无需任何 Turbofish 符号。
5. **原子 `Gt`（`>`）与 `>>` 移位拆分 / 融合机制（`LEX-05`）**：
   - 词法器 `P0.0` **永不**直接产出 `Shr`（`>>`）或 `Ge`（`>=`），而是无条件产出原子 `TokenKind::Gt`（`>`）并标注 `glued_to_prev: bool`。
   - 在 `TypeArgs` / `TypeParams` 中，`Vec<Vec<Int>>` 与 `let x: Vec<Int>=[]` 逐个消费独立 `Gt`，**零令牌拆分、零回溯**。
   - 仅在 Pratt 表达式中缀位置，`P0.5` 按粘连标志执行融合：
     - `LA(1) == Gt && LA(2) == Gt && LA(2).glued_to_prev` $\implies$ `BinOp::Shr`（`>>`，Tier 15）；带空格的 `a > > b` 因 `glued_to_prev == false` 拒绝融合并报错。
     - `LA(1) == Gt && LA(2) == Eq && LA(2).glued_to_prev` $\implies$ `BinOp::Ge`（`>=`，Tier 9）。

### 3.3 对抗性优先级压力测试矩阵（Adversarial Precedence Verification）

| 压力用例表达式 | 20 级表规范解析树 | 消除的经典语言陷阱 |
| :--- | :--- | :--- |
| `orders \|> map(_.amount) \|> sum() == total` | `((orders \|> map(_.amount)) \|> sum()) == total` | `\|>` (10) > `==` (9)：规约与条件判断零括号 |
| `req \|> parse()? \|> validate()?` | `validate(parse(req)?)?` | `PREC-02` 管道步 `?` 自动提升至管道外侧 |
| `scores \|> max() ?? 0` | `(scores \|> max()) ?? 0` | `\|>` (10) > `??` (5)：合并作用于管道最终输出 |
| `flags & mask == 0` | `(flags & mask) == 0` | `&` (14) > `==` (9)：根除 C/Go/Rust 位运算比较陷阱 |
| `a + b is .Some(x) && x > 0` | `((a + b) is .Some(x)) && (x > 0)` | `+` (16) > `is` (8) > `&&` (7)：流敏感收窄零括号 |
| `!order is .Paid` | 触发 **`E-SYN-UNARY-NOT-BEFORE-IS`** | 拦截 `(!order) is .Paid` 误读，自动修复为 `!(order is .Paid)` |
| `f = x => x + 1` | `f = (x => (x + 1))` | `=>` (2) > `=` (1)：Lambda 赋值零括号 |
| `order is .Shipped ==> order.tracking is .Some(_)` | `(order is .Shipped) ==> (order.tracking is .Some(_))` | `==>` (3) < `is` (8) / `&&` (7) / `\|\|` (6) |
| `let x: Vec<Int>=[]` | `LetStmt(x, Vec<Int>, EmptySeqLit)` | `LEX-05` 原子 `Gt` 防止 `>=` 贪婪误切 |
| `bar(a < Mode.Fast, Mode.Slow > -1)` | `bar((a < Mode.Fast), (Mode.Slow > -1))` | $r=2$ 禁用 $\mathcal{F}_{\text{binop}}$，`failed_lt` $O(1)$ 回退 |

### 3.4 多角色标点符号模式隔离矩阵（Mode-Stratified Punctuation Determinism）

Gift v1.0 的全部复用标点符号在 5 种语法模式（`Decl` / `Type` / `Pat` / `Expr` / `Spec`）下均严格实现零回溯确定性消歧：

| 标点 | 合法语法角色与所在模式 | 确定性消歧守卫（`LA(1)` / `LA(2)` / 语法模式） |
| :---: | :--- | :--- |
| **`\|`** | (1) `Decl` 和类型 `type S = \| A \| B`；(2) `Type` 错误并集 `! E1 \| E2`；(3) `Decl` 状态图 `A \| B -> C`；(4) `Pat` 模式或 `.A \| .B`；(5) `Expr` 第 12 级按位或 | 5 种模式完全隔离；`\|x\| e` 闭包语法已永久禁止（`E-SYN-NO-PIPE-CLOSURE`） |
| **`!`** | (1) `Type` `ReturnClause` 错误标记 `-> T ! E`；(2) `Decl` 效应约束 `effect DbTx : !CPS`；(3) `Expr` 第 19 级一元逻辑非 `!flag` | 类型模式仅出现在 `)`/`TypeRef` 后，效应界仅出现在 `:`/`+` 后，与表达式前缀互斥 |
| **`?`** | (1) `Type` 可选后缀 `T?`（`Option<T>`）；(2) `Expr` 第 20 级错误传播 `load(id)?`；(3) 复合记号 `+?`/`-?`/`*?`/`/?`/`%?`/`??` | 类型与表达式模式隔离；`?.` 与 `?:` 在 `P0.0` 永久封禁 |
| **`.`** | (1) `Expr` 第 20 级成员/元组投影 `x.f` / `t.0`；(2) `Expr`/`Pat` 前导点枚举 `.Paid`；(3) `Path` 路径段；(4) `DecLit` 小数点 | 前导点仅在无 LHS 且 `LA(2) == UpperIdent` 时触发；跨行受 ASI-3a 隔离 |
| **`..` / `..=`** | (1) `Expr` 范围 `0..n`/`0..=n`；(2) `Expr` 更新 `{ ..old, a.b: v }`；(3) `Pat` 切片/记录/范围；(4) `Decl` 开放枚举 `\| ..`；(5) `Type` 行/错误提升 `..E`；(6) 墓碑 `_ #5..=6` | 各自受独立上下文前缀（`{`, `[`, `\|`, `with`, `!`, `_ #`）唯一锁定 |
| **`_`** | (1) `Decl` 线协议墓碑 `_ #5`；(2) `Pat` 通配符；(3) `Type` 类型推导洞 `Vec<_>`；(4) `Expr` 单层占位 Lambda `_.amount` | 四大模式互不重叠；嵌套占位符触发 `E-SYN-NESTED-PLACEHOLDER` |
| **`*`** | (1) `TypeArg` 存在类型状态通配 `Design<*>`；(2) `Expr`/`ConstExpr` 第 17 级乘法 `a * b` | `TypeArg` 仅当无左侧操作数且 `LA(1) == "*" && LA(2) ∈ {",", ">"}` 时为存在通配 |

---

## 4. 虚拟分号（ASI）确定性状态机（Virtual Semicolon Automaton）

Gift v1.0 采用 `{ ... }` 块结构配合**双向自动分号插入（Two-Sided ASI）**，既免除冗余行尾 `;`（同行多语句仍可用显式 `;` 分隔），又从数学上根除 JavaScript/Go/Swift 的全部 ASI 陷阱。

### 4.1 容器作用域 ASI 开关（`AsiMode(C)`）

$$\mathsf{AsiMode}(C) = \begin{cases}
\mathsf{OFF} & C \in \{\texttt{(...)},\; \texttt{[...]},\; \texttt{<...>}\} \quad (\text{换行仅为纯空白}) \\
\mathsf{ON} & C \in \{\texttt{SourceFile},\; \texttt{Block},\; \texttt{SpecBlock},\; \texttt{design\{\}},\; \texttt{states\{\}},\; \texttt{spec\{\}},\; \texttt{handle\{\}},\; \texttt{effect\{\}}\} \\
\mathsf{ARM} & C \in \{\texttt{match\{\}},\; \texttt{catch\{\}},\; \texttt{race\{\}},\; \texttt{Record\{\}}\} \quad (\text{逗号或换行分隔分支/字段})
\end{cases}$$

### 4.2 精确划分的终止类与续行类记号集合

1. **语句终止前驱类（$\mathcal{S}_{\text{end}}$，对应 `Gift14.ASI.isTerminatorPrev`）**：
   $$\mathcal{S}_{\text{end}} = \{\texttt{UpperIdent}, \texttt{LowerIdent}, \texttt{IntLit}, \texttt{DecLit}, \texttt{DurationLit}, \texttt{BytesLit}, \texttt{ByteStrLit}, \texttt{ByteCharLit}, \texttt{StrLit}, \texttt{StrEnd}, \texttt{CharLit}, \texttt{true}, \texttt{false}, \texttt{self}, \texttt{return}, \texttt{break}, \texttt{continue}, \texttt{)}, \texttt{]}, \texttt{\}}, \texttt{?}, \texttt{>}, \texttt{\_}\}$$
2. **行尾未完续行类（$\mathcal{S}_{\text{trail}}$，规则 ASI-2）**：
   $$\mathcal{S}_{\text{trail}} = \{\texttt{+}, \texttt{-}, \texttt{*}, \texttt{/}, \texttt{\%}, \texttt{+?}, \texttt{-?}, \texttt{*?}, \texttt{/?}, \texttt{\%?}, \texttt{<<}, \texttt{>>}, \texttt{\&}, \texttt{\^}, \texttt{|}, \texttt{..}, \texttt{..=}, \texttt{|>}, \texttt{==}, \texttt{!=}, \texttt{<}, \texttt{<=}, \texttt{>=}, \texttt{\&\&}, \texttt{||}, \texttt{??}, \texttt{==>}, \texttt{<==>}, \texttt{=}, \texttt{!}, \texttt{as}, \texttt{is}, \texttt{,}, \texttt{:}, \texttt{->}, \texttt{=>}, \texttt{(}, \texttt{[}, \texttt{\{}, \texttt{with}, \texttt{from}, \texttt{by}, \texttt{when}, \texttt{else}, \texttt{catch}, \texttt{in}, \texttt{fail}\}$$
   （注：$\mathcal{S}_{\text{end}} \cap \mathcal{S}_{\text{trail}} = \emptyset$；原子 `>` 仅在闭合 `TypeArgs` 时归属 $\mathcal{S}_{\text{end}}$，在中缀关系/移位位置 Pratt 已强制等待 RHS。）
3. **行首表达式续行类（$\mathcal{C}_{\text{expr}}$，规则 ASI-3）**：
   $$\mathcal{C}_{\text{expr}} = \{\texttt{|>},\; \texttt{??},\; \texttt{?},\; \texttt{\&\&},\; \texttt{||},\; \texttt{==>},\; \texttt{<==>},\; \texttt{catch},\; \texttt{else},\; \texttt{is},\; \texttt{as}\}$$
   *严格排除*：`(`、`[`、`<`、`{`、`-`、`!`、`*`、`+`、字面量、`UpperIdent`、`LowerIdent`——上述记号位于行首时**必定**触发 `VIRTUAL_SEMI`，彻底杜绝 `let a = f\n(b + c)` 或 `let a = x\n-1` 被误合并。
4. **点链子谓词（规则 ASI-3a）**：
   $$\mathsf{DotCont}(t_{\text{next}}, t_{\text{next}+1}) \iff (t_{\text{next}}.\mathsf{kind} = \texttt{.}) \land (t_{\text{next}+1}.\mathsf{kind} \in \{\texttt{LowerIdent}, \texttt{IntLit}\})$$
   该规则确保多行方法链 `user\n  .profile\n  .email` 正常续行，而 `let x = a\n.Done`（后跟 `UpperIdent`）在换行处精确插入 `VIRTUAL_SEMI`，将 `.Done` 解析为独立前导点枚举值。
5. **行首声明/子句续行类（$\mathcal{C}_{\text{clause}}$，规则 ASI-3，仅 `ClauseMode` 激活）**：
   $$\mathcal{C}_{\text{clause}} = \{\texttt{->},\; \texttt{!},\; \texttt{with},\; \texttt{from},\; \texttt{by},\; \texttt{when},\; \texttt{residual},\; \texttt{within},\; \texttt{expect},\; \texttt{else},\; \texttt{compensate},\; \texttt{derive}\}$$
6. **硬断行控制流类（$\mathcal{S}_{\text{jump}}$，规则 ASI-4）**：$\mathcal{S}_{\text{jump}} = \{\texttt{return}, \texttt{break}, \texttt{continue}\}$。

### 4.3 闭式确定性状态转移函数与 Lean 4 定理

给定容器 $C$、解析模式 $M \in \{\mathsf{ExprMode}, \mathsf{ClauseMode}\}$、前驱记号 $t_{\text{prev}}$ 与前瞻对 $(t_{\text{next}}, t_{\text{next}+1})$：

$$\mathsf{InsertVirtualSemi}_M(C, t_{\text{prev}}, t_{\text{next}}, t_{\text{next}+1}) \triangleq \begin{cases}
\bot & \text{if } \mathsf{AsiMode}(C) = \mathsf{OFF} \;\lor\; t_{\text{next}}.\mathsf{kind} = \texttt{;} \;\lor\; \neg t_{\text{next}}.\mathsf{leading\_nl} \\
\top & \text{if } t_{\text{next}}.\mathsf{kind} \in \{\texttt{\}}, \texttt{EOF}\} \\
\top & \text{if } t_{\text{prev}}.\mathsf{kind} \in \mathcal{S}_{\text{jump}} \quad (\text{+ ASI-4 守卫 } \texttt{E-SYN-NEWLINE-AFTER-RETURN}) \\
\bot & \text{if } t_{\text{prev}}.\mathsf{kind} \in \mathcal{S}_{\text{trail}} \quad (\text{ASI-2}) \\
\bot & \text{if } t_{\text{next}}.\mathsf{kind} \in \mathcal{C}_{\text{expr}} \;\lor\; \mathsf{DotCont}(t_{\text{next}}, t_{\text{next}+1}) \quad (\text{ASI-3 / ASI-3a}) \\
\bot & \text{if } (M = \mathsf{ClauseMode}) \land (t_{\text{next}}.\mathsf{kind} \in \mathcal{C}_{\text{clause}}) \quad (\text{ASI-3}) \\
\top & \text{if } t_{\text{prev}}.\mathsf{kind} \in \mathcal{S}_{\text{end}} \\
\bot & \text{otherwise}
\end{cases}$$

### 4.4 ASI 反陷阱矩阵与 Lean 4 机械验证

| 跨行代码形态 | 状态机裁决 | 触发规则与设计保证 |
| :--- | :--- | :--- |
| `return\n  x + 1` | 插入 `VIRTUAL_SEMI` + **`E-SYN-NEWLINE-AFTER-RETURN`** | **ASI-4**：非 `Unit` 返回或更深缩进时强制报错，消灭 JS 静默死代码 |
| `let a = f\n(b + c)` / `let a = x\n[0]` | 插入 `VIRTUAL_SEMI`（两条独立语句） | **ASI-3 / ASI-4**：`(`、`[`、`<T>`、`{` 严格排除于 $\mathcal{C}_{\text{expr}}$ |
| `let a = x\n-1` | 插入 `VIRTUAL_SEMI`（第二条为一元 `-1`） | **ASI-3**：`-` 排除于 $\mathcal{C}_{\text{expr}}$ |
| `let x = a\n.Done` | 插入 `VIRTUAL_SEMI`（第二条为前导点 `.Done`） | **ASI-3a**：`.` 后跟 `UpperIdent` 使 $\mathsf{DotCont} = \bot$ |
| `user\n  .profile\n  .email` | 抑制 `VIRTUAL_SEMI`（续行） | **ASI-3a**：`.` 后跟 `LowerIdent` 使 $\mathsf{DotCont} = \top$ |
| `xs\n  \|> filter(_.ok)\n  \|> count()` | 抑制 `VIRTUAL_SEMI`（续行） | **ASI-3**：`\|>` $\in \mathcal{C}_{\text{expr}}$ |
| `opt\n  ?? fallback` / `must p\n  ==> q` | 抑制 `VIRTUAL_SEMI`（续行） | **ASI-3**：`??`、`==>`、`<==>` $\in \mathcal{C}_{\text{expr}}$（保证 `gift fmt` F6 可重解析） |
| `fn f(x: Int)\n  -> Bool ! Err\n  with Db` | 抑制 `VIRTUAL_SEMI`（续行） | **ASI-3**：`->`、`!`、`with` $\in \mathcal{C}_{\text{clause}}$ |
| `if cond\n{\n  body()\n}` | 正常解析（`gift fmt` 归一 `{` 至同行） | **ASI-4**：块头期望 `{` 忽略 `leading_newline`，无 Go 断行语法错 |

Lean 4 核心门禁 `Gift14.ASI` 机械证明：`asiDecision_total_deterministic`（全确定性）、`asi_eliminates_all_newlines`（全换行消除）、`asi_idempotent`（严格幂等性）与 `asi_preserves_zero_at`（保持零 `@` 不变量）。

---

## 5. 8 大顶层构造与 169 条产生式 LL(2)/O(N) 语法架构

### 5.1 169 条闭合产生式全景与同步恢复架构（锚定 `04_APPENDIX_A_FROZEN_EBNF.ebnf`）

`04_APPENDIX_A_FROZEN_EBNF.ebnf` 是 Gift v1.0 唯一冻结的完整 EBNF（**169 条产生式、17 个词法终结符、0 未定义非终结符、0 未使用非终结符、0 左递归环**），划分为 7 个正交层级：

| 章节 | 产生式区间（`04_APPENDIX_A`） | 核心非终结符与 LL(2)/$O(N)$ 架构特征 |
| :--- | :--- | :--- |
| **§0 词法与终结符** | `Semi`..`Literal` | 17 个终结符（含 `VIRTUAL_SEMI`、`StrStart`/`StrPart`/`FmtColon`/`FmtSpec`/`StrEnd`、`ByteStrLit`/`ByteCharLit`） |
| **§1 源文件与顶层构造** | `SourceFile`..`ExpectStmt` | 8 顶层构造 + `ConstLetDecl` + `DecideDecl`；可见性前缀 `Vis?` 在深度 $k = 2$ 实现两两互斥分派 |
| **§2 类型、泛型与常量** | `TypeParams`..`ConstAtom` | `T?` 后缀可选、`[T; N]` 固定数组、`Design<*>` 存在类型状态（`LA(2) ∈ {",", ">"}` 互斥于乘法）、`C::SCALE` 关联常量 |
| **§3 模式（Patterns）** | `Pat`..`SlicePatElem` | `PatOr`（`|`）、`Pat as id`（零 `@`）、`.Variant` 前导点模式、`[head, ..tail]` 零分配切片模式、`{ a, .. }` 记录模式 |
| **§4 块与语句** | `Block`..`WhenElseStmt` | 尾表达式 `Block ::= "{" Stmt* Expr? "}"`、`let ... else / compensate`、`var`、`when ... else` |
| **§5 完整表达式** | `PureExpr`..`RaceArm` | 20 级 Pratt 绑定力分层（零左递归）、`BracketExpr`（`[]`/`[:]`/`[k: v]`/`[v; N]`）、`BraceExpr`（LL(2) 区分 `Block` 与匿名记录） |
| **§6 头安全表达式层** | `ExprNoRecList`..`PrimaryNoRec` | 省略 `RecordLitTail`（`Type { ... }`），确保 `if`/`while`/`for`/`match`/`with`/`WhenGuard` 头部之后的 `{` 100% 无歧义开启 `Block` |

**有界错误恢复与 $O(N)$ 终结架构**：
- **6 组 128-bit 同步位掩码（`TokenSet` + 8-bit `ContextSyncFlags`）**：`SYNC_TOP`（顶层项）、`SYNC_DESIGN_MEMBER`（`design` 体内）、`SYNC_SPEC_CLAUSE`（`spec` 体内）、`SYNC_STMT`（块语句）、`SYNC_MATCH_ARM`（`match`/`catch`/`race` 臂）、`SYNC_ARG_OR_PARAM`（定界参数/实参列表），通过层级栈实时并集 `EffectiveSync` 在 $O(1)$ 完成外层救援。
- **单轮恐慌抑制与良基终结证明**：`in_panic` 标志确保每个损坏语法单元至多报告 1 条主诊断并在下一次合法 `bump()` 时立即重置；每个循环强制执行单调前进守卫（`pos > start_pos`）。以字典序良基势函数 $\Phi(p) = (N - p.\text{cursor},\; D_{\max} - p.\text{depth},\; \text{frames}) \in \mathbb{N}^3$ 结合 `failed_lt` 单调翻转与无嵌套括号的扁平 Lambda 扫描（$\le N$），证明**死循环数学上不可能**且最坏时间复杂度严格为 $O(N)$。

### 5.2 8 大顶层构造规范语法、LL(2) 分派与降级总览（Lowering Overview）

下表涵盖 Lean 4 核心门禁 `Gift14.LL2.TopLevelProd` 的全部 **8 大顶层构造**（经 `topLevel_LL2_pairwise_disjoint` 与 `dispatchTopLevel_unique` 机械证成 `First2Top` 两两 LL(2) 互斥）：

| # | 顶层构造 | 规范表面语法与 `First2Top` | 目标降级管线（`L0-HIR` $\to$ `CIR` / `MemIR` / `Wall 2`） |
| :-: | :--- | :--- | :--- |
| **1** | **`module`** | `module Path Semi`（`First2Top = {(module, ident)}`；`Gift14` / 黄金一致性显式模块头，`04_APPENDIX_A` 中默认由文件路径推导，二者语义同构） | 映射至模块图节点 `ModuleId`、`GFI1 v2` 接口摘要头与包级可见性边界 `export(pkg \| workspace)` |
| **2** | **`use`** | `Vis? "use" Ident ("." (Ident UseCont \| "{" UseItem,* "}") \| "as" Ident)? Semi` | 阶段 `P1.0` 静态名字解析符号表绑定；`export use` 降级为 `GFI1 v2` 公开门面重导出项 |
| **3** | **`type`** | `Vis? "type" UpperIdent TypeParams? ("as" StrLit)? "=" TypeBody ("when" PureExpr)? DeriveClause? Semi` | 降级为代数数据类型定义；`when` 精化生成构造期不变式义务送入 Wall 2；`#N` / `_ #5..=6` 写入线协议 Schema 与 `SchemaLens` 演进表；`derive(...)` 合成无宏协议实现 |
| **4** | **`effect`** | `Vis? ("extern" StrLit)? "effect" UpperIdent TypeParams? ("=" EffectRow Semi \| (":" EffectBoundList)? ("in" UpperIdent)? "{" EffectMember* "}")` | 降级为 Remy 效应行签名、能力格秩（`Attenuates`）约束及 `!CPS` 续体屏障标记；`extern "c"\|"rust"` 生成 Zone C FFI 防火墙桩（`Gift20`） |
| **5** | **`fn`** | `Vis? "const"? "fn" LowerIdent TypeParams? "(" ParamList? ")" ReturnClause? WithClause? Block` | 降级为单射（one-shot）证据传递（Evidence Passing）`L0-HIR` 函数；`-> T ! E` 展平为 ACI 规范化错误联合；Zone A 执行 16KB 静态栈界与 MVS-2A/Perceus 原地复用分析（`Gift03`） |
| **6** | **`handle`** | `Vis? "coherent"? "handle" TypeParams? (UpperIdent ...)? "for" Path TypeArgs? WithClause? ("by" "extern" StrLit StrLit Semi \| "{" HandlerMember* "}")` | 降级为单射效应处理器与孤儿规则/连贯性检验表（`Gift11`）；`handle_discharges_effect` 静态消除效应行项；`by extern` 绑定外部 ABI 符号 |
| **7** | **`spec`** | `Vis? "spec" UpperIdent? ("(" ParamList? ")")? (("for" \| "on") Path)? "{" SpecClause* "}"` | **9 大统一验证子句 + 5 路 `by` 证据路由**（详见 §5.3），100% 编译至 Wall 1 SMT / 归纳 / DST 与 Wall 2 `GFC1` 证明内核，运行时零额外开销 |
| **8** | **`design`** | `Vis? "design" UpperIdent TypeParams? ("(" ParamList? ")")? ("in" Path)? "{" DesignMember* "}"` | 降级为 Zone A 类型状态 DAG（`states {}`）、确定性状态迁移核 `core_m0::step_slice`；声明 `in Db` 时自动降级为有序键锁 `ORDER BY entity_id ASC FOR UPDATE`、`SqlxAdapter`、Postgres `FORCE ROW LEVEL SECURITY`（`Gift09`）与原子 `E2.Outbox`（`Gift05`/`Gift06`） |

### 5.3 `spec` 全 9 类子句与 `by` 证据路由详细规范

`SpecDecl` 体内支持 9 类一等验证/测试子句（外加作用域限定 `on PathList OnOutcome? { ... }` 与幽灵辅助 `fn`/`let`），全部在 `LA(1)` 上两两互斥：

| # | 子句关键字 | 精确 EBNF 形式（`04_APPENDIX_A` L123–L132） | 语义角色与降级目标 |
| :-: | :--- | :--- | :--- |
| **1** | `when` | `"when" LabeledSpecExpr Evidence? Semi` | 前置假设条件（Precondition / Assume） |
| **2** | `must` | `"must" LabeledSpecExpr Evidence? Semi` | 必须成立的不变式或后置断言（Invariant / Postcondition，支持 `old()` 与 `==>`/`<==>`） |
| **3** | `forbid` | `"forbid" LabeledSpecExpr Evidence? Semi` | 禁止可达的安全性反条件（等价于 `must !(P)`，独立报告违规反例） |
| **4** | `conserves` | `"conserves" LabeledSpecExpr ("residual" SpecExpr)? Evidence? Semi` | 精确守恒律（如复式记账 `conserves a + b`，可选有界残差 `residual`），直连 `Decimal<S>` 与 Wall 2 线性证明 |
| **5** | `unique` | `"unique" LabeledSpecExpr ("in" SpecExpr \| "for" LowerIdent "in" SpecExpr) Evidence? Semi` | 集合/键域唯一性约束（降低至数据库唯一索引 + SMT 量化公理） |
| **6** | `eventually` | `"eventually" LabeledSpecExpr ("within" Expr)? Evidence? Semi` | 活性/有界最终性（Liveness），与 `by rank(...)` 良基秩函数或超时界联立证明 |
| **7** | `example` | `"example" SpecName ("expect" ExpectOutcome)? SpecBlock` | 确定性单元测试用例（支持 `Ok(Pat)` / `Err(Pat)` / `Halt` 预期结果与 `expect expr` 语句） |
| **8** | `property` | `"property" SpecName ("cases" IntLit)? "forall"? "(" ParamList ")" ("when" SpecExpr)? ("expect" ExpectOutcome)? SpecBlock` | 基于 `Arbitrary` 生成器的属性模糊测试（支持前置过滤 `when` 与样例数 `cases`） |
| **9** | `simulate` | `"simulate" SpecName ("(" NamedArgList? ")")? ("with" ExprNoRecList)? SpecBlock` | 确定性混沌仿真（DST）：固定种子调度网络分区、崩溃重启与时钟漂移 |

**5 路 `by` 证据后端（`Evidence`）**：
- `by smt`（默认隐式，可省略；`gift fmt` 规则 `F6` 自动清理冗余裸 `by smt`）：Wall 1 SMT 求解并产出 `GFC1` 证书供 Wall 2 线性校验；
- `by induction(IdentList)`：结构归纳或数学归纳证明；
- `by rank(SpecExpr)`：良基测度下降证明（用于循环终止性与 `eventually` 活性）；
- `by dst(NamedArgs?)`：有界确定性仿真证据；
- `by trust(reason: ..., ticket: ..., expires: ...)`：显式受控信任逃生舱（必含过期时间与审计工单，到期自动编译失败）。

### 5.4 `design` 状态机与 `on` / `when` / `else` 声明式守卫规范

`design` 统一封装状态字段、类型状态转移图、初始化器与原子迁移：

- **状态图（`StatesDecl`）**：`states { Pending -> Paid | Cancelled; Paid -> Shipped #2; _ #3 }` 声明编译期类型状态 DAG（含 `#N` 线标签与 `_ #N` 墓碑）。
- **初始化与迁移（`InitDecl` / `OnDecl`）**：
  ```ebnf
  InitDecl   ::= "init" "(" ParamList? ")" ReturnClause? WithClause? InitGuard* Block
  OnDecl     ::= "on" LowerIdent "(" ParamList? ")" ReturnClause? FromClause? WithClause? WhenGuard* Block
  FromClause ::= "from" UpperIdent ( "|" UpperIdent )* "->" UpperIdent
  WhenGuard  ::= "when" ( "let" Pat "=" ExprNoRec | ExprNoRec ) "else" ExprNoRec
  ```
- **语义降级**：多条 `when cond else err_expr` 守卫按声明顺序降级为短路前置检查（条件不满足立即执行 `fail err_expr` 并回滚当前切片，零状态污染）；所有 `when` 谓词自动注入块内流敏感路径事实（Path-Fact），为后续算术与边界擦除提供免费 SMT 前提。

### 5.5 Lean 4 核心门禁 `Gift14` 机械验证索引（Normative Anchor）

本规范全部核心不变量均由 `lean4_core_gate/Gift14_FrozenEBNF169_LL2MachineCheck.lean`（Lean 4 纯核心，零 Mathlib、零 `sorry`、零自定义 `axiom`）端到端机械证成，主合取定理为 **`Gift14.gift_v1_frozen_surface_grammar_verified`**：

| 规范章节 | 对应 `Gift14` 定理名 | 机械验证结论 |
| :--- | :--- | :--- |
| §1.2 零 `@` 表面 | `tokenKind_zero_at_attr`, `no_at_in_keywords`, `lookupKeyword_never_at` | 全记号表与关键字表严格无 `@` |
| §2 30 关键字冻结 | `allKeywords_length`, `keywords_nodup`, `lexeme_injective` | 精确 30 词，两两互异，查找双射 |
| §3 20 级 Pratt 表 | `prec_covers_all_20_tiers`, `tier_assoc_unique`, `pratt_no_shift_reduce_conflict`, `shouldShift_iff_bindingPower` | 1–20 级满射、同级结合性唯一、零移进/规约冲突 |
| §4 虚拟分号 ASI | `asiDecision_total_deterministic`, `asi_eliminates_all_newlines`, `asi_idempotent`, `asi_preserves_zero_at` | 总确定性、全换行消除、严格幂等 |
| §5 LL(2) 语法分派 | `topLevel_LL2_pairwise_disjoint`, `dispatchTopLevel_unique`, `stmt_LL2_pairwise_disjoint`, `dispatchStmt_unique` | 8 顶层构造与 13 语句形式两两 LL(2) 互斥且分派唯一 |

### 5.6 规范 `P0.0` / `P0.5` 诊断码速查表（`gift.diag.v1`）

所有符合 Gift v1.0 的前端必须在对应触发条件发出以下精确规范诊断码（`spec_immutable: false`，零 `.rs` 内部实现泄漏）：

| 诊断码 | 阶段 | 自动修复性 | 触发条件与规范替代方案 |
| :--- | :---: | :---: | :--- |
| **`E-LEX-INVALID-UTF8`** / **`E-LEX-UTF8-BOM`** / **`E-LEX-NUL-BYTE`** / **`E-LEX-BARE-CR`** | `P0.0` | `Manual` | 源码违反 RFC 3629 UTF-8、含 BOM、原始 `U+0000` 或孤立 `\r` |
| **`E-LEX-BIDI`**（`E-LEX-UNICODE-BIDI`） | `P0.0` | `MachineApplicable` | 任意位置出现 12 码点 Bidi 覆盖符；改用 `\u{HHHH}` 转义 |
| **`E-LEX-NO-AT`** / **`E-SYN-NO-AT-ATTR`** | `P0.0` | `MachineApplicable` | 出现已永久删除的 `@` 记号；改用 `spec`/`design`/`derive`/`#N`/`///` |
| **`E-LEX-CASE-VIOLATION`** | `P0.0` | `MachineApplicable` | 违反 `UpperIdent`（PascalCase 无 `_`）或 `LowerIdent`（`snake_case`）分层 |
| **`E-LEX-TRAILING-DOT`** / **`E-LEX-INVALID-NUMERIC`** / **`E-LEX-BAD-UNIT`** | `P0.0` | `MachineApplicable` | 尾随小数点 `1.`、非法 `_` 位置、或非十进制整数/非 IEC/历法单位后缀 |
| **`E-LEX-MULTILINE-INDENT`** / **`E-LEX-UNCLOSED-COMMENT`** | `P0.0` | `Manual` | `"""` 开行未换行或内部行缺少闭栅栏前缀 $P$；嵌套 `/* */` 未闭合 |
| **`E-LEX-BANNED-OPERATOR`** / **`E-SYN-TURBOFISH`** / **`E-SYN-HASH-COMMENT`** | `P0.0`/`P0.5` | `MachineApplicable` | 封禁运算符（`?.`/`::`/`+=` 等）、`::<T>`、或行首误用 `#` 注释 |
| **`E-SYN-AMBIGUOUS-PREC`** / **`E-SYN-UNARY-NOT-BEFORE-IS`** | `P0.5` | `MachineApplicable` | 非结合运算符链式书写（如 `a < b < c`）或 `!expr is Pat` |
| **`E-SYN-NEWLINE-AFTER-RETURN`** / **`E-SYN-MAX-DEPTH`** | `P0.5` | `MachineApplicable` / `Manual` | `return`/`break` 换行后出现缩进/非 `Unit` 表达式；超出 `max_parse_depth` |
