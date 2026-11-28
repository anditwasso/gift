---
id: SPEC-M1
status: frozen
cell: I1,I4->O1,O3/Safety+Hyperproperty
discipline: PL/Lexing-Security
axis: Physical-Determinism
owns_goals: []
covers_goals: [G-01, G-04, G-20]
---

# M1 · 词法物理层规约（$\Sigma_{\text{UTF-8}}^* \to \text{Tok}^*$）

> 隶属 [总纲](./00_CONSTITUTION_AND_NUMBERS.md)，与 **P-1 零重载 22 关键字自举拐点**（`16` 全局 + `4` 上下文 + `2` 循环作用域）、[`ADR-071`](../adr/superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md) 保留的 Class A 词法安全与续行修复，以及 [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 的 7 类字面量全量接入 `grammar.ebnf` 与显式 `FE-02` 换行续行约束完全对齐；主责 `G-01`（词法 `FIRST` 不交子域）与 `G-04`（单遍 $O(|S|)$ 零回溯扫描），协覆盖 `G-20`（低熵确定性词法表面与严格 MDL 最优），并冻结 `FE-02` 4 律无分号续行。在正交 4 层 SSOT 信息架构与 4 阶段闭环研发管线（Stage 1 规范冻结）下，机器可读词法表唯一归属 Layer 0 [`tokens.json`](./ref/tokens.json)，实测统计投影见 Layer 2 [`SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md)，历史取代裁决归档于 [`docs/adr/superseded/`](../adr/superseded/)；标的唯一归属契约见 [`SPEC-M8` §2.1](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)。

## 1. UTF-8 NFC、Stream-Safe $K \le 30$ 与 Bidi 安全防线

1. **单遍 $O(|S|)$ 物理预检**：输入字节流必须为合法 UTF-8；静态拒绝代理项、字节序标记 BOM（`U+FEFF`）、`NUL`（`U+0000`）与裸 `\r`；所有 `CRLF`（`\r\n`）在扫描前确定性规范化为 `LF`（`\n`）。
2. **字符串与注释域的 Unicode 规范化约束**：调用 `unicode-normalization` 强制字符串字面量与注释（及完整源文本流）满足 $\text{NFC}(S) = S$，且连续非起始组合标记长度严格受 UAX #15 Stream-Safe 上限 $K \le 30$ 约束（越界报 `E-SYN-STREAM-SAFE-OVERFLOW`）。
3. **零 Bidi 视觉欺骗防线**：调用 `unicode-bidi` 对全部字符串字面量与注释硬拦截全部 12 个 UAX #9 双向格式控制字符（`E-LEX-BIDI`，消除 CVE-2021-42574 类攻击），保证视觉词元序 $\equiv$ 逻辑词元序。
4. **物理安全收敛**：由于全部代码标识符锁定为严格 ASCII（见 §2），非 ASCII Unicode 标量值仅合法出现于字符串字面量与单行注释中，结合 NFC + Stream-Safe + Bidi 预检，在物理层彻底消除标识符同形异义字混淆。

## 2. 严格 ASCII 标识符、P-1 零重载 22 关键字冻结词表（`16+4+2`）与可见性分层

1. **严格 ASCII 标识符（保留 `ADR-071` Class A 修复）**：
   - **`UpperIdent`**：严格匹配 ASCII 正则 `[A-Z][A-Za-z0-9]*`（PascalCase，禁止内部 `_`），独占公开/默认作用域的数据记录、和类型 ADT、有状态实体、变体构造子、`port` 与 `unit` 量纲/货币名称。
   - **`_UpperIdent`**：严格匹配 `_[A-Z][A-Za-z0-9]*`（单个前导 `_`，总长度 $\ge 2$），静态表示模块私有（`ModulePrivate`）类型、实体、变体、端口或量纲（替代 `pub` 关键字）。
   - **`LowerIdent`**：严格匹配 `[a-z][a-z0-9_]*`（`snake_case`），用于 `fn` 函数、方法、字段、参数与局部绑定。
   - **`_LowerIdent`**：严格匹配 `_[a-z][a-z0-9_]*`（单个前导 `_`，总长度 $\ge 2$），静态表示模块私有（`ModulePrivate`）`fn` 内部辅助函数与方法（替代 `pub` 关键字）。
   - **`Underscore` 通配符**：单个 `_`（长度 $= 1$）独占通配符模式与单占位符，不属于私有标识符。
   - **硬拦截规则**：标识符位置出现任何非 ASCII 字符或双前导下划线 `__...` 均静态报错（`E-LEX-NON-ASCII-IDENT` / `E-LEX-INVALID-IDENT`）。
2. **P-1 零重载 22 关键字自举拐点（`16 + 4 + 2 = 22`）**：
   - **16 个全局保留关键字（Global Keywords）**：`always`、`keep`、`never`、`when`、`else`、`check`、`match`、`for`、`port`、`bind`、`type`、`unit`、`fn`、`decide`、`true`、`false`。
   - **4 个上下文关键字（Contextual Keywords）**：`by`、`within`、`round`、`in` —— 仅在对应句法子句上下文识别（`for cond by rank`、`always`/`keep`/`never ... by Path`、`within Expr`、`round(...)`、`for pat in xs`），不侵占全局 `LowerIdent` 标识符空间。
   - **2 个循环作用域控制词（Loop-Domain Keywords）**：`break`、`continue` —— 仅限有界 `for` 循环体内（静态类型为 `Never` $\bot$，循环外使用报 `E-SYN-LOOP-CTRL-OUTSIDE-LOOP`）。
   - **P-1 严格零重载与零词法–句法反馈**：
     - `type` 严格独占数据结构（积记录、和类型 ADT 与有状态实体）；
     - `unit` 严格限定物理量纲（$\mathbb{Z}^k$）与 ISO-4217 货币单位，不再承载数据结构或实体声明；
     - `fn` 严格独占顶层函数、实体跃迁方法与 `port` 操作签名；
     - `decide("reason")` 严格限定表达式级未决类型化空洞（`DecideHole`），不再充当顶层函数声明关键字；
     - `never` 保留直接禁令表达（遵守 `ADR-067` `P-3` 零德摩根取反），`when` 统一承载条件分支与 `match` 守卫，`check ... else` 专职扁平 `Never` 早退。

## 3. `;`、`/* */` 与永久封禁词法记号的一致性裁决

与 [总纲](./00_CONSTITUTION_AND_NUMBERS.md)（`N-02`、`N-03`）及 P-1 零重载 22 关键字自举拐点保持严格一致：

1. **分号 `;` 物理移除与硬封禁**：词法层不存在 `Semicolon` 记号（`semicolon_token: false`）；源码中出现 `;` 直接静态报错 `E-SYN-NO-SEMICOLON`，语句终结唯一由 §5 的 `FE-02` 确定性换行续行律裁决。
2. **块注释 `/* */` 物理移除与单行注释唯一制**：词法层硬封禁 `/*` 块注释起始符（`E-LEX-NO-BLOCK-COMMENT`），全语言唯一使用 `//` 单行注释、`///` 项级文档注释与 `//!` 模块级文档注释，以无损旁路 Trivia 保留（内部同样受 §1 NFC、Stream-Safe $K \le 30$ 与 Bidi 预检约束）。
3. **9 项永久排除的冗余关键字**：词法与语法表层永久保持 **零 `pub`、`let`、`var`、`if`、`while`、`decreases`、`with_lease`、`return`、`as`**（其中 `if` 等高频误写词由 LL(1) 掩码与 `--llm-compact` 确定性引导至规范构造 `when` 等）。
4. **其余永久封禁词法记号**：`@`（`E-SYN-NO-AT-ATTR`）、`?.`（`E-SYN-FORBIDDEN-OPT-CHAIN`）、`loop`、`mut`、`struct`、`trait`、`impl`、`unsafe`、手写位宽 `u8..i128`、双模式 `:` 缩进块与尾随闭包。

## 4. 数值、量纲与字符串字面量消歧规则

1. **十进制整数、`DecLit` 与科学计数法 `SciLit`（Zone A/B 零原始浮点记号）**：
   - 十进制整数 `IntLit` 匹配 `[0-9][0-9_]*`（禁止下划线位于末尾、小数点两侧或进制前缀之后）。
   - **小数点三路消歧（至多 2 字节前瞻，零回溯）**：
     - `IntLit` 紧接 `'.' [0-9]` $\to$ 精确十进制字面量 `DecLit`（Zone A/B 词法层无原始 `FloatLit` 记号，`raw_float_literal_token: false`；Zone C IEEE-754 `totalOrder` 浮点须经 `std.float.TotalF64` 显式构造）；
     - `IntLit` 紧接 `'..'` 或 `'..='` $\to$ `IntLit + DotDot / DotDotEq`（区间运算符）；
     - `IntLit` 紧接 `'.' [a-z_]` $\to$ `IntLit + Dot`（字面量后缀成员/方法调用，如 `10.abs()`）。
   - **科学计数法 `SciLit`**：十进制 `IntLit` 与 `DecLit` 均支持指数后缀 `[eE][+-]?[0-9][0-9_]*`（如 `1e6`、`2.5e-3`、`6.022_140_76e23`），保持精确十进制表示，缺失有效指数数字报 `E-LEX-INVALID-EXPONENT`。
2. **非十进制整数字面量（`0x` / `0b` / `0o`）**：
   - 十六进制 `HexLit`（`0x[0-9A-Fa-f][0-9A-Fa-f_]*`）、二进制 `BinLit`（`0b[01][01_]*`）、八进制 `OctLit`（`0o[0-7][0-7_]*`）；前缀后缺失有效数字或出现越界数位报 `E-LEX-INVALID-RADIX-LIT`。
   - 非十进制字面量不支持小数点与科学计数法指数后缀。
3. **紧邻量纲字面量、`min` vs SI `m` 消歧与零 `!is_dec` 绕过律**：
   - 数值字面量零空白紧邻 ASCII 字母后缀构成量纲字面量 `UnitLit` / `DurationLit`（如 `100USD`、`30ms`、`2.5km`、`5min`、`10m`），与 `unit` 量纲/货币声明严格对应。
   - **分钟 `min` 与 SI 米 `m` 严格消歧**：时长字面量 `DurationLit` 唯一允许 `ns|us|ms|s|min|h`（分钟固定写作 **`min`**，继续禁止模糊后缀 `1d`）；单字母 **`m`** 唯一保留给 SI 长度单位米（`mm`、`cm`、`m`、`km`），彻底消除时间分钟与长度米的词法冲突。
   - **零 `!is_dec` 绕过强制不变量**：整数带量纲（`is_dec == false`）与小数带量纲（`is_dec == true`）必须通过**完全相同**的后缀白名单、量纲消歧与下划线合法性校验通道；严禁任何 `!is_dec` 条件分支跳过小数或整数路径的量纲与格式校验。
4. **原始字符串 `r"..."`、字节字面量 `b"..."` 与插值三引号闭合锚定去缩进**：
   - **原始字符串 `r"..."`**：支持 `r"..."` 与多定界 `r#"..."#`（按 `#` 计数单遍匹配），禁用反斜杠转义与 `{expr}` 插值，原样保留文本字节（仍受 §1 NFC / Stream-Safe / Bidi 约束）。
   - **字节字面量 `b"..."`（及原始字节串 `br"..."`）**：限定为严格 ASCII 可打印字节与标准字节转义（`\n`、`\r`、`\t`、`\\`、`\"`、`\xHH`），静态产出 `Bytes` 字面量；出现非 ASCII 原始字符报 `E-LEX-NON-ASCII-BYTE-LIT`。
   - **字符串插值模式栈、Unicode 标量转义与字面花括号**：常规字符串 `"..."` 与三引号多行文本 `"""..."""` 采用有限状态栈 `Normal ↔ Str ↔ Interp(brace_depth)`（见 [`tokens.json`](./ref/tokens.json) `lexer_modes`），仅计数 `{}` 括号平衡，**零词法–句法符号表反馈**；除标准转义（`\n`、`\r`、`\t`、`\"`、`\\`）外，支持 **Unicode 标量值转义 `\u{H...H}`**（1–6 位十六进制数字，经 `char::from_u32` 校验，静态拒绝 UTF-16 代理项 `0xD800..=0xDFFF` 及 `> 0x10FFFF`，非法时报错 `E-LEX-INVALID-ESCAPE` / `E-SYN-LEX-INVALID-ESCAPE`），并以 **`{{` $\to$ `{`、`}}` $\to$ `}`** 表达插值字符串中的字面花括号（原始字符串 `r"..."` / `r#"..."#` 禁用一切转义与花括号折叠）。
   - **跨插值闭合定界符锚定去缩进律（Closing-Delimiter-Anchored Dedent）**：三引号 `"""..."""` 的公共缩进基准列数 $c$ 唯一锚定于**最终闭合 `"""` 所在行的前导空格数**。无论文本内部是否包含单行或跨行 `{expr}` 插值，全部文本分段（`StrStart`、`StrMid`、`StrEnd`）均统一以该最终闭合 `"""` 行的列数 $c$ 执行双射去缩进（插值表达式内部的换行缩进独立于文本去缩进基准）；禁止混用 `\t` 与空格，任意非空文本行前导空格少于 $c$ 报 `E-LEX-DEDENT-UNDERFLOW`。
5. **`ADR-074` 7 类字面量全量接入 `grammar.ebnf` 裁决**：
   - 依据 [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)，此前仅登记于 [`tokens.json`](./ref/tokens.json) 而未在 [`grammar.ebnf`](./ref/grammar.ebnf) 显式挂接的 **7 类词法字面量**——`HexLit`、`BinLit`、`OctLit`、`SciLit`、`RawStrLit`、`ByteStrLit`、`TripleStrLit`——全量接入 `grammar.ebnf` 的 `Literal` 产生式（与既有的 `IntLit`、`DecLit`、`DurationLit`、`UnitSuffix`、`StrLit`、`true`、`false` 共同构成 14 项完备字面量终结符集合）。
   - 该裁决彻底消除 M1 词法表与 M2 机器可读文法之间的契约漂移，保持 `tokens.json` $\equiv$ `grammar.ebnf` 100% 对称、0 LL(1) 冲突，并严格维持 Zone A/B 零原始 `FloatLit` 记号与全单遍 $O(|S|)$ 词法扫描不变量。

## 5. `FE-02` 无分号续行律与无 ASI 悬挂算符免疫

在全语言唯一 `{ ... }` 块定界与零 `;` 契约下（扩展自 [ADR-057](../adr/ADR-057_FE02_DETERMINISTIC_THREE_LAW_CONTINUATION.md)，并在 Class A 修复与 [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 中显式冻结词法–句法换行约束），物理换行仅在满足以下 **4 条确定性续行条件**之一时被抑制（不产出语句终结 `'Newline'`）：

1. **括号抑换行律**：位于 `(...)` 或 `[...]` 内部的所有换行符均被抑制（天然覆盖多行参数列表、模式列表及 `ADR-074` 多维索引 `m[i, j]` 跨行书写）。
2. **行尾算符续行律**：当前行最后一个非注释有效词元为二元中缀运算符、`=`、`<-`、`+=`、`-=`、`,`、`=>` 或 `|>`。
3. **行首管道续行律**：下一行首个非空白非注释词元为 `|>`。
4. **行首成员/方法链续行律（Class A 显式扩展）**：当前行最后一个有效词元可作为后缀接收者（标识符、字面量、`)`、`]`、`}`），且下一行首个非空白非注释词元为 `.` 时，自动续接为同一逻辑表达式，原生支持多行方法链：
   ```gift
   queue
     .pushed(a)
     .filtered(x => x > 0)
   ```
   该规则与行尾二元算符续行正交共存，且不干扰独立表达式起始位及 `check c else .Variant` 简写中的枚举点缀缩写 `.Variant`。

**`ADR-074` 显式 `FE-02` 换行续行约束裁决**：
- **词法预过滤与显式 `'Newline'` 契约**：上述 4 条续行律由词法层在单遍扫描中确定性裁决——满足续行条件的物理换行静默降级为无损 Trivia（不发射 `'Newline'` 记号），其余物理换行显式发射 `'Newline'` 终结符并直接进入 [`grammar.ebnf`](./ref/grammar.ebnf) 产生式，避免句法层引入隐式 ASI 规则或回溯猜测。
- **成员链续行与点缀枚举 `.Variant` 严格分离**：行首 `.` 仅在上一行尾词元属于有限后缀接收者集合时抑制换行；当上一行尾为 `else`、`(`、`,`、`=>` 或新语句边界时，`.` 严格作为点缀枚举前缀 `.Variant` 解析（例如 `check c else .Variant` 及多行 `match` 分支）。
- **无 ASI 悬挂算符免疫定理**：除上述 4 条确定性续行条件外，任意换行后若下一行首词元为 `(`、`[`、`{`、前缀 `-` 或 `!`，上一条语句 100% 确定性终结，彻底消除 Go/JS/Kotlin 经典换行粘连与隐式分号插入（ASI）缺陷，并确保 LSP 残缺输入恢复可在 `'Newline'` 边界精确同步。

## 知识图谱关联边
- `[depends_on]` $\to$ [总纲 SPEC-CONST-00](./00_CONSTITUTION_AND_NUMBERS.md)
- `[refines]` $\to$ [tokens.json 词法记号真源](./ref/tokens.json)
- `[refines]` $\to$ [ADR-057 FE-02 确定性续行律](../adr/ADR-057_FE02_DETERMINISTIC_THREE_LAW_CONTINUATION.md)
- `[realizes]` $\to$ [ADR-072 外科手术式自举与全局帕累托](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)
- `[realizes]` $\to$ [ADR-074 全局语法精炼与人/AI/LSP三方帕累托](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)
- `[supports]` $\to$ [SPEC-M2 句法结构与无损 CST](./M2_SYNTAX_CST_FMT.md)
- `[references]` $\to$ [SSOT_METRICS_SNAPSHOT.md 实测指标快照](../generated/SSOT_METRICS_SNAPSHOT.md)
- `[references]` $\to$ [docs/adr/superseded/ 取代裁决归档](../adr/superseded/)
- `[proves]` $\to$ `proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean`
- `[proves]` $\to$ `proofs/lean4/Gift/Frontend/Gift51_FinalFrontendSyntaxProof.lean`
- `[refines]` $\to$ `crates/gift-v1-frontend/src/frontend/unified_lexer.rs`
