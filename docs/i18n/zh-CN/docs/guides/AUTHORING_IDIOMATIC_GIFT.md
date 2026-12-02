> **语言**: [English](../../../../guides/AUTHORING_IDIOMATIC_GIFT.md) | **简体中文**

# 编写地道 Clean Spec v1.0 Gift 代码（`v0.2.0`）

> **精炼现行指南** — 本编写手册已与 [`spec/01`](../../../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md)–[`03`](../../../../../spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md)、[`crates/gift-syntax/src/{token,asi}.rs`](../../../../../crates/gift-syntax/src/asi.rs) 以及 [`examples/v1_showcase/`](../../../../../examples/README.md) 对齐。关于跨语言迁移（`Rust`/`Go`/`TS`/`Python` -> Gift），请参阅 [`POLYGLOT_MIGRATION.md`](POLYGLOT_MIGRATION.md)；关于这些表层语法选择为何能消除 $\Omega(N)$ 熵，请参阅 [`LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md`](../concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md)。

## 1. 冻结的 21 关键字词表与三定律自动换行续行

Gift 冻结了 **21 个关键字**（`17` 个全局关键字 + `2` 个上下文关键字 + `2` 个仅限循环关键字），以确保语法解析保持确定性 LL(1)（$k = 1$）且零语义重载（`crates/gift-syntax/src/token.rs::ALL_KEYWORDS_21`）：

| 关键字层级 | 精确词表 | 作用域与词法规则 |
| :--- | :--- | :--- |
| **全局（`17`）** | `type`, `fn`, `port`, `unit`, `bind`, `always`, `keep`, `never`, `when`, `else`, `check`, `match`, `for`, `decide`, `true`, `false`, `within` | 全局保留（`within` 为全局关键字，以保证 `within (budget) { ... }` 始终维持 $k = 1$ LL(1)）。 |
| **上下文（`2`）** | `in`, `by` | 仅在 `for Pat in Expr` 与 `by Path(...)` 子句中识别为关键字；在其他位置可作为 `LowerIdent` 使用。 |
| **仅限循环（`2`）** | `break`, `continue` | 仅在闭合的 `for` 循环体内合法（在循环外或跨越 `fn`/闭包边界时触发 `E-SYN-LOOP-CTRL-OUTSIDE`）。 |

### 三定律确定性行续接（`AsiMachine`）

显式分号被禁止（`E-LEX-NO-SEMI`）；语句边界由 `crates/gift-syntax/src/asi.rs` 确定性插入（`DEFAULT_MAX_NESTING_DEPTH = 256`，`E-SYN-MAX-NESTING-DEPTH`）：

1. **在 `()` 或 `[]` 内部**：换行符永不终止语句（在嵌套的 `{}` 内部重新启用）。
2. **行首续行词元**：若下一行以 `.`、`|>`、`??`、`else`、`by`、`->`、`||`、`&&`、`==>` 或 `<==>` 开头，则抑制上一行末尾的虚拟分号。
3. **头部花括号附着**：将 `{` 保留在与 `fn`、`type`、`port`、`when`、`else`、`match`、`for` 或 `within` 头部同一行，以避免表达式与代码块发生冲突。

### 标识符命名空间与词法禁令

- **`UpperIdent`（`TypeNS`）**：名义 `type` 声明、和类型构造器、`port`、`unit` 以及类型参数（`Ledger`、`MacTag`、`Outcome4`、`I64`）。
- **`LowerIdent`（`ValueNS ⊎ ModNS`）**：函数、`bind` 局部变量、字段、参数与模块名（`transfer`、`from_bal`）。前导 `_`（`fn _helper`、`type _Internal`）将声明标记为模块私有（`private(_)`）；双下划线 `__*` 在词法阶段被拒绝（`E-LEX-DOUBLE-UNDERSCORE`），同一作用域内的模块名与值名冲突会触发 `E-RES-MOD-VAL-COLLISION`。
- **禁止的表层词元**：`@`（`E-LEX-NO-AT`）、`;`（`E-LEX-NO-SEMI`）、`/* ... */`（`E-LEX-NO-BLOCK-COMMENT`；请使用 `//`、`///`、`//!`）、`?.`（`E-LEX-NO-OPT-CHAIN`；请使用 `?`、`??` 或 `match`）、`bind a.*`（`E-SYN-WILDCARD-IMPORT`）、`unsafe`（`E-SYN-NO-UNSAFE`）、文本宏（`E-SYN-NO-MACRO`）、链式比较 `a < b < c`（请写为 `a < b && b < c`）、链式赋值 `a = b = c`（`E-SYN-CHAIN-ASSIGN`），以及字面 Unicode Bidi 控制字符（`E-LEX-BIDI`）。

---

## 2. 三区制（Zone A / B / C）放置规则（`Zone A <: Zone B <: Zone C`）

保持依赖单向流动（`Zone C -> Zone B -> Zone A`，参见 [`compiler/README.md`](../../../../../compiler/README.md) 与 [`ARCHITECTURE.md`](../../../../../ARCHITECTURE.md)）：

- **Zone A（`core_m0` 纯全函数内核）**：使用纯算术（`I64`、`Decimal<S>`、SI `unit`）、`always`/`keep`/`never` 不变量，以及针对 `@ct` 机密的无分支 `^`/`|` 运算。禁止调用 `port`、环境宿主 I/O、原始 IEEE-754 浮点数或堆/FFI（`E-ZONE-BOUNDARY`、`E-ZONE-CAPTURE-VIOLATION`）。
- **Zone B（`dist_m2` 托管工作流）**：使用 `Outcome4` 四态结果模型编排（`1=Ok`、`2=Fail`、`3=Cancel`、`4=Halt`）、线性 `BufLease` 流水线、显式效应行 `by Eff`、`within` 截止期限以及 `check ... else ...` 早返回。禁止读取环境挂钟时间（`E-TIME-WALL-IN-DEADLINE`）、在 `Cancel`/`Halt` 上自动重试或使用 `ptr2int`。
- **Zone C（`app_host` 宿主边界）**：隔离 `port` 接口、`Untrusted<T>` 入口校验、`Secret<T>` 脱敏以及仅限宿主的 `PtrInt`。禁止跨 `GFABI1` 导出 `Secret<T>` 或零大小线性类型（`E-ABI-SECRET-EXPORT`、`E-ABI-LINEAR-ZST-FORBIDDEN`）。

---

## 3. 规范惯用法与可直接复用的代码模式

### 模式 1：余量优先守恒（`01_payment_ledger.gift`）

在执行加减运算前先建立算术余量，使用 `always` / `never` 声明领域不变量，并用 `keep` 验证后置状态守恒：

```gift
type Ledger {
  #1 from_bal: I64
  #2 to_bal: I64
  #3 total: I64
}

fn transfer(ledger: Ledger, amount: I64) -> Ledger {
  always positive_amount: amount >= 0
  always sufficient_funds: ledger.from_bal >= amount
  never negative_source: ledger.from_bal - amount < 0
  bind next = Ledger {
    from_bal: ledger.from_bal - amount,
    to_bal: ledger.to_bal + amount,
    total: ledger.total
  }
  keep conservation_of_money: next.from_bal + next.to_bal == next.total
  next
}
```

### 模式 2：扁平守卫早退与线协议模式演进

优先使用扁平的 `check <cond> else <err>` 守卫而非深层嵌套的 `when` 金字塔；将内联 `|` 和类型变体保留在 `=` 所在行（`|` 不是行首 ASI 续行词元）；移除 `#N` 记录字段时应使用 `#k: _` 墓碑位退役，而不要重新编号既有线协议标签：

```gift
type TransferErr = | NonPositiveAmount | InsufficientFunds

type LedgerV2 {
  #1 from_bal: I64
  #2: _
  #3 total: I64
  #4 memo_tag: I64
}
```

### 模式 3：常量时间机密累积（`04_ct_mac.gift`）

绝不对 `Secret<T>` 值执行条件分支（`when`）、内存索引或除法；使用常量时间 XOR/OR 掩码折叠差异（`E-OBS-SECRET-LEAK`、`E-CT-INDIRECT-CALL`）：

```gift
fn ct_verify_words(a: I64, b: I64) -> I64 {
  bind diff = a ^ b
  bind folded = (diff | (0 - diff)) >> 63
  1 + folded
}
```

### 模式 4：显式不可判定空洞（`decide("reason")`）

当领域算术超出可判定区间/线性边界（`HB-01`）时，应记录 `decide("explicit domain rationale")`，而不要静默削弱不变量。`decide(...)` 会通过 $\sqcap$ 单调地将调用方证据降级为 `Trust`，从而杜绝证明洗白（参见[验证矩阵](../concepts/VERIFICATION_AND_PROOF_MATRIX.md)）。

---

## 4. 格式化、静态检查与验证编辑闭环

编写有界状态转换时，须同时考虑守卫自身算术的安全性、检查拒绝路径是否保持先前已提交状态完好，并测试精确边界及其两侧紧邻输入（`[lo - 1, lo, hi, hi + 1]`）。独立证书签收遵循[信任边界](../../../../../TRUST_BOUNDARY.md)。

每次编辑后运行以下确定性闭环直至完全通过：

```sh
giftc fmt <file.gift> --write
giftc fix <file.gift> --write
giftc lint <file.gift>
giftc check <file.gift>
```

完整文法规则请参阅 [Clean Spec §01](../../../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md)，诊断修复模式请参阅 [TESTING_AND_DIAGNOSTICS.md](TESTING_AND_DIAGNOSTICS.md)。
