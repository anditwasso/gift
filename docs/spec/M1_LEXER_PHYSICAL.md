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

> 隶属 [总纲](./00_CONSTITUTION_AND_NUMBERS.md)，主责 `G-01`（词法 `FIRST` 不交子域）与 `G-04`（单遍 $O(|S|)$ 零回溯扫描），协覆盖 `G-20`（`14+3+2` 词汇熵侧），并冻结 `FE-02` 无分号续行律。标的唯一归属契约见 [`SPEC-M8` §2.1](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)。

## 1. UTF-8 NFC、Stream-Safe $K \le 30$ 与零 Bidi 防线
1. 单遍 $O(|S|)$ 物理预检：拒绝非法 UTF-8、代理项、BOM（`U+FEFF`）、`NUL` 与裸 `\r`；`CRLF` 规范化为 `LF`。
2. 调用 `unicode-normalization` / `unicode-ident` 强制 $\text{NFC}(S) = S$ 且组合标记长度 $K \le 30$（`E-SYN-STREAM-SAFE-OVERFLOW`）。
3. 调用 `unicode-bidi` 硬拦截全部 12 个 UAX #9 双向格式字符（`E-LEX-BIDI`），保证视觉词元序 $\equiv$ 逻辑词元序。

## 2. 14 全局词 + 3 上下文词 + 2 循环词（零词法反馈）
- **14 全局关键字（一词一义）**：`always`, `keep`, `never`, `when`, `else`, `check`, `match`, `for`, `port`, `bind`, `unit`, `decide`, `true`, `false`。
- **3 上下文关键字**：`by`, `within`, `round`。
- **2 循环控制词（仅限 `for` 体内）**：`break`, `continue`（类型 `Never` $\bot$）。
- **词法大小写与可见性分层**：`UpperIdent`（PascalCase，零 `_`）独占类型/实体/构造子/端口/量纲；`LowerIdent`（`snake_case`）用于字段/规则/局部绑定；前导 `_LowerIdent` 静态表示模块私有内部规则（零 `pub` 噪音）。
- **永久封禁**：`@`、`;`、`/* */`、`?.`、`while`/`loop`/`return`/`let`/`var`/`mut`/`fn`/`struct`/`trait`/`impl`/`unsafe`/手写位宽 `u8..i128`、双模式 `:` 缩进块与尾随闭包。

## 3. 字面量消歧、紧邻量纲与字符串插值模式栈
- `IntLit` 紧接 `'.' [0-9]` $\to$ `DecLit`；`'..'` $\to$ `IntLit + DotDot`；`'.' [a-z]` $\to$ `IntLit + Dot`；零空白紧邻字母 $\to$ `UnitSuffix`（如 `100USD`, `30ms`，禁用模糊 `1d`）。
- 字符串插值 `{expr}` 与三引号 `"""..."""` 采用有限模式栈 `Normal ↔ Str ↔ Interp(brace_depth)`，仅计数 `{}` 平衡，**零词法–句法符号表反馈**；`"""..."""` 按结束行空格数双射去缩进，禁止混用 `\t`。

## 4. `FE-02` 无分号续行律与无 ASI 悬挂算符免疫
- 唯一 `{ ... }` 块定界下，续行仅在：(1) `(...)`/`[...]` 内；(2) 行尾为二元中缀符、`=`、`,`、`=>`；(3) 下一行首词元为 `|>` 时触发。
- **无 ASI 悬挂免疫定理**：换行后紧接 `(`、`[`、`{`、前缀 `-` 或 `!` 时，上一条语句 100% 确定性终结，彻底消灭 Go/JS/Kotlin 经典换行粘连陷阱。

## 知识图谱关联边
- `[depends_on]` $\to$ [总纲 SPEC-CONST-00](./00_CONSTITUTION_AND_NUMBERS.md)
- `[proves]` $\to$ `proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean`
- `[proves]` $\to$ `proofs/lean4/Gift/Frontend/Gift51_FinalFrontendSyntaxProof.lean`
- `[refines]` $\to$ `crates/gift-v1-frontend/src/frontend/unified_lexer.rs`
