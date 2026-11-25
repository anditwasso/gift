---
id: SPEC-M1
status: frozen
cell: I1,I4->O1,O3/Safety+Hyperproperty
discipline: PL/Lexing-Security
axis: Physical-Determinism
---

# M1 · 词法物理层规约（$\Sigma_{\text{UTF-8}}^* \to \text{Tok}^*$）

> **覆盖单元**：完整前端设计第 1–4 单元（隶属 [总纲](./00_CONSTITUTION_AND_NUMBERS.md)），规范编码预检、冻结词法分级、字面量消歧及 `FE-02` 无分号 3 条确定性续行律。

---

## 单元 1 · UTF-8 NFC、Stream-Safe $K \le 30$ 防 DoS 与零 Bidi 防线

在词法切分启动前，输入字节流必须通过单遍 $O(N)$ 物理预检：
1. **严格 UTF-8 与控制字符洁净**：拒绝非法 UTF-8 序列、代理项码位（`U+D800..U+DFFF`）、文件头 BOM（`U+FEFF`）、内嵌 `NUL`（`U+0000`）与孤立 `\r` 裸 CR（报错 `E-SYN-INVALID-UTF8`、`E-SYN-BOM`、`E-SYN-CTRL-CHAR`）；`CRLF` 规范归一化为 `LF`。
2. **UAX #15 NFC 与 Stream-Safe（$K \le 30$）**：底层调用 `unicode-normalization` 与 `unicode-ident`；源码必须满足 $\text{NFC}(S) = S$（`E-SYN-NON-NFC`）。同一基准字符后连续组合非起始标记若超过 $K = 30$，立即触发 `E-SYN-STREAM-SAFE-OVERFLOW`，彻底阻断组合字符规范化引发的 DoS 放大。
3. **12 种 Bidi Trojan-Source 控制字符硬拦截**：底层调用 `unicode-bidi::format_chars`，源码、字符串与注释内一律禁止全部 12 个 Unicode 双向控制字符（`U+202A..U+202E`、`U+2066..U+2069`、`U+200E`、`U+200F`、`U+061C`，防御 CVE-2021-42574），发现即报 `E-LEX-BIDI`；字符串内需表达此类码位时仅允许使用 `\u{XXXX}` 转义。

---

## 单元 2 · 12+3 冻结关键词、大小写分层与遗留噪音封禁

1. **12 个冻结全局关键字**：
   `always`, `keep`, `never`, `when`, `else`, `match`, `port`, `bind`, `unit`, `decide`, `true`, `false`。
2. **3 个上下文关键字**：
   `by`, `within`, `round`（仅在对应语法位识别为关键词，不侵占常规标识符命名权）。
3. **词法强制大小写分层**：
   - `UpperIdent ::= [A-Z][A-Za-z0-9]*`（严格 PascalCase、零下划线 `_`）：实体、变体、端口、量纲单位、类型参数与模块名空间。
   - `LowerIdent ::= [a-z]([a-z0-9] | "_" [a-z0-9])*`（严格 snake_case）：字段、因果规则、参数与局部变量。
   - `_`：独占通配符与 1 级占位闭包参数。
4. **永久封禁清单**：
   表层源码严禁 `@`（`E-SYN-NO-AT-ATTR`）、语句分隔 `;`、`/* ... */` 块注释（仅保留 `//` 与 `///`）、`+?`/`-?`/`*?`、`let`/`var`/`mut`、`fn`/`design`/`spec`/`effect`/`handle`/`perform`/`with`、手写位宽 `u8..i128`、`unsafe`、`null`/`nil` 与无界 `while`/`loop`。

---

## 单元 3 · 字面量消歧、紧邻量纲、字符串插值与 `///` Trivia

1. **下划线数字与精确小数**：
   - `IntLit` 支持千分位下划线分隔（`1_000_000`），禁用首尾与连续 `__`。
   - `DecLit ::= IntLit "." IntLit` 仅当 `.` 后紧跟数字时成词；若后随 `.`（如 `0..10`）则产出 `IntLit` + `DotDot`；若后随 `LowerIdent`（如 `100.abs()`）则产出 `IntLit` + `Dot`。
2. **紧邻量纲字面量（如 `30ms`、`100USD`）**：
   - 数字字面量后紧接零空白分隔的字母/大驼峰后缀时，绑定为该字面量的物理/货币 `UnitSuffix`；若与运算符之间存在空白（如 `100 / qty` 或 `x + 30ms`），则按标准词元与中缀算符正常切分，零歧义消解。禁用模糊日历单位 `1d`（`E-LIT-DURATION-NO-DAYS`）。
3. **字符串插值 `{expr}` 与三引号多行文本 `"""..."""`**：
   - 词法器通过有限模式栈 `Normal` $\leftrightarrow$ `String` $\leftrightarrow$ `Interp(brace_depth)` 精确配对插值大括号，产出无损 `StrStart`/`StrMid`/`StrEnd` 或纯净 `StrLit`；`"""..."""` 支持剥离基准缩进的多行文本与一致插值语义。
4. **`///` 结构化文档 Trivia**：
   - 所有 `//` 行注释与 `///` 文档注释均作为无损 Trivia 锚定于相邻 CST 节点，既支撑格式化零注释丢失，也为 `giftc docs-sync` 提供结构化契约来源。

---

## 单元 4 · 双模式块语法与 `FE-02` 三条确定性续行律

- **双模式等价定界**：花括号 `{ ... }` 为规范主风格（免疫复制粘贴缩进破坏）；冒号 `:` + 2 空格缩进为可选兼容风格（行首缩进禁用制表符 `\t`），二者规约为同一 CST（`ll1ConflictCount = 0`）。
- **`FE-02` 无分号三条确定性续行律**（绝不使用 `;` 或反斜杠 `\` 续行）：
  1. **括号内换行抑制律**：在 `(...)` 与 `[...]` 内部出现的所有换行符自动忽略，不触发语句终结或缩进变化。
  2. **算符自动续行律**：当前行尾以二元中缀运算符（`+`, `-`, `*`, `/`, `%`, `^`, `==`, `!=`, `<`, `<=`, `>`, `>=`, `&&`, `||`, `|>`, `??`, `=>`, `=`, `,`）结束，或下一行首个非空白词元以管道 `|>` 开头时，自动续行合并至同一逻辑表达式。
  3. **确定性终结与禁混写律**：其余一切换行均确定性结束当前语句或条款；**严禁在同一头部将单行 `:` 子句与缩进 `:` 代码块混写**（如 `when cond: a` 后紧接同层缩进块，触发 `E-SYN-MIXED-BLOCK-MODE`）。

---

## 知识图谱关联边（Knowledge Graph Edges）
- `[depends_on]` $\to$ [总纲 SPEC-CONST-00](./00_CONSTITUTION_AND_NUMBERS.md)
- `[refines]` $\to$ [ADR-057 FE-02 确定性三条续行律](../adr/ADR-057_FE02_DETERMINISTIC_THREE_LAW_CONTINUATION.md)
- `[proves]` $\to$ `proofs/lean4/Gift14_Omega48_LL1MachineCheck.lean` (`@spec(SPEC-M1)`)
- `[refines]` $\to$ `crates/gift-v1-frontend/src/unified_lexer.rs` (`@spec(SPEC-M1)`)
