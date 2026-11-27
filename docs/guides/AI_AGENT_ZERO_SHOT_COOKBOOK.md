# Gift AI Agent 零样本编写手册与防幻觉提示包（`AI_AGENT_ZERO_SHOT_COOKBOOK`）

- **文档标识**：`GIFT-GUIDE-AI-ZERO-SHOT-COOKBOOK-2026`
- **表层基线**：Gift P-1 零重载 22 关键字闭合 LL(1) 表层（`16` 全局 + `4` 上下文 + `2` 循环域，`0` LL(1) 冲突）
- **单一真源**：[`llms.txt`](../../llms.txt)（364 词）· [`tokens.json`](../spec/ref/tokens.json) · [`grammar.ebnf`](../spec/ref/grammar.ebnf) · [`SPEC-M5`](../spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md) · [`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)
- **适用对象**：代码生成 Agent、自主修复循环与 IDE 辅助合成器，用于最大化 P-1 源码首过编译与形式化核验命中率（`pass@1`）。

## 1. 最小上下文注入清单（Minimal Context Injection）

向 LLM 注入 Gift 仓库上下文时，禁止整仓读取实现体；按“静态词法契约 + 按需符号骨架”两层装载，将系统上下文控制在极低 Token 占用并充分利用 Prompt Caching。

### 1.1 两层装载契约

| 注入层级 | 来源与命令 | 预算上限 | 装载内容与作用 |
| :--- | :--- | :--- | :--- |
| **L0 固定前缀** | 仓库根目录 [`llms.txt`](../../llms.txt) | `364` 词（硬限 `< 450` 词） | 冻结 22 词表、默认 Prelude、禁写词法符、P-1 范例与 Zone A/B/C 分区 |
| **L1 按需骨架** | `giftc ai-skeleton --max-tokens <N> <file.gift>` | 默认 `512` Token（按任务调节 `256`–`1024`） | 剥离函数实现体，仅保留 `///` 文档注释、类型/端口签名与契约条款 |
| **L2 跨模块接口** | `.gift_iface`（`GFI1` 投影） | 相对源码 `10x–30x` 压缩 | 导出签名、效应行、边界容量与 `always`/`keep`/`never` 律法，隐藏私有实现 |

### 1.2 `giftc ai-skeleton` 调用与输出结构

```bash
# 对目标模块按需提取符号与契约骨架（默认上限 512 Token）
giftc ai-skeleton --max-tokens 384 examples/workspaces/vault_ledger/src/main.gift
```

命令向 `stdout` 输出单行 `AiSkeletonSummary` JSON：

```json
{
  "skeleton": "/// Escrow clearing vault\ntype Vault(buyer: USD, seller: USD) {\n  always buyer >= 0USD && seller >= 0USD\n}\nfn settle(v: Vault, amt: USD) -> Outcome<Vault, Err> { /* ... */ }",
  "estimated_tokens": 42,
  "included_symbols": ["Vault", "settle"],
  "omitted_symbols": 0,
  "original_bytes": 1840,
  "skeleton_bytes": 176
}
```

上下文装载规则：
1. 若 `omitted_symbols > 0`，仅对当前修改直接依赖的符号所在文件提高 `--max-tokens`，禁止展开无关模块实现体。
2. 仅当需要修改某函数内部逻辑时，才按行号读取该函数的完整源码片段。

### 1.3 可直接复用的 System Prompt 最小注入包

```text
You are writing Gift P-1 (22-keyword zero-overload LL(1) surface).
Load `llms.txt` verbatim as your grammar contract.
Hard rules:
1. Allowed keywords ONLY (22 total):
   - Global (16): type fn port unit bind always keep never when else check match for decide true false
   - Contextual (4): in by within round
   - Loop-domain (2): break continue
2. Strictly FORBIDDEN tokens/keywords:
   `;` `?.` `@` `/*` `pub` `let` `var` `if` `while` `decreases` `with_lease` `return` `as` `struct` `enum` `design` raw float literals.
3. Declarations:
   - Data record: `type Name(field: Type)` (update via `Name(..base, field: val)`).
   - Sum ADT: `type Name = | VarA | VarB(Type)`.
   - Stateful entity: `type Name(f: T) { always ... keep ... never ... }`.
   - Executable function/method: `fn name(x: T) -> R { ... }`.
   - Typed hole (blocks Proven): `decide("reason")`.
   - External boundary: `port Name(...) -> Outcome<T, E> within 3s`.
   - Imports & immutable locals: `bind a.b` / `bind x = expr`.
   - State mutation (LValue only): `<-`, `+=`, `-=`.
   - Visibility: default public; leading `_` is module-private (`_helper`).
   - Default prelude (do not re-import): `Untrusted`, `Outcome`, `Option`, `Decimal`, `HalfEven`.
4. After writing code, run `giftc check <file.gift> --json` and `giftc fmt <file.gift>` until exit code is 0.
```

## 2. P-1 22 词速查卡与 8 个零失误标准模板

### 2.1 22 关键字与核心符号速查卡（同步 [`tokens.json`](../spec/ref/tokens.json)）

| 分层 | 计数 | 完整词表 | 正交职责边界 |
| :--- | :-: | :--- | :--- |
| **全局关键字（Global）** | 16 | `type` `fn` `port` `unit` `bind` `always` `keep` `never` `when` `else` `check` `match` `for` `decide` `true` `false` | 5 正交构造（`type`/`fn`/`port`/`unit`/`bind`）、3 律法（`always`/`keep`/`never`）、5 控制流（`when`/`else`/`check`/`match`/`for`）、1 类型洞（`decide`）、2 布尔字面量 |
| **上下文关键字（Contextual）** | 4 | `in` `by` `within` `round` | `for pat in xs`、`for cond by rank` 与律法证径 `by Path`、超时/燃料 `within 3s`、确定性舍入 `round(x, HalfEven)` |
| **循环域关键字（Loop-domain）** | 2 | `break` `continue` | 仅限 `for` 循环体内使用，发散类型为 `Never` |
| **状态迁移算子** | 3 | `<-` `+=` `-=` | 语法级限定于 `LValue` 目标（字段或索引），禁止对普通 `bind` 局部量赋值 |
| **硬拒绝词法符** | 4 | `;` (`E-SYN-NO-SEMICOLON`) · `?.` (`E-SYN-FORBIDDEN-OPT-CHAIN`) · `@` (`E-SYN-NO-AT-ATTR`) · `/*` (`E-LEX-NO-BLOCK-COMMENT`) | 词法/语法前端无条件拒绝，零放行开关 |

### 2.2 八个零失误标准模板

以下 8 个模板均严格匹配 [`grammar.ebnf`](../spec/ref/grammar.ebnf) 产生式，可直接作为零样本骨架复用。

#### 模板 1：`unit` 量纲与导出方程

```gift
unit USD
unit Meter
unit Second
unit Speed = Meter / Second

fn travel_budget(dist: Meter, limit: Speed) -> Outcome<Second, Text> {
  check dist >= 0Meter else .NegativeDist
  Ok(dist / limit)
}
```

要点：数值后缀紧贴单位（`0Meter`、`100USD`）；时间后缀固定为 `ns|us|ms|s|min|h`（使用 `min` 避免与米 `m` 冲突）。

#### 模板 2：`type` 数据记录、和类型枚举与函数式更新

```gift
unit USD

type OrderState =
  | Draft
  | Reserved(USD)
  | Paid(USD)
  | Settled
  | Cancelled

type Order(id: Int, amount: USD, state: OrderState)

fn mark_paid(o: Order, paid: USD) -> Order {
  Order(..o, amount: paid, state: .Paid(paid))
}
```

要点：记录字段使用圆括号 `type Order(...)`；和类型使用 `=` 与 `|`；记录更新使用 `Order(..base, field: value)`，禁止大括号构造。

#### 模板 3：`fn` 纯函数、不可变 `bind` 与确定性舍入 `round`

```gift
unit USD

fn _basis_fee(amt: USD) -> USD {
  round(amt / 100, HalfEven)
}

fn net_payout(amt: USD) -> Outcome<USD, Text> {
  check amt > 0USD else .NonPositive
  bind fee = _basis_fee(amt)
  Ok(amt - fee)
}
```

要点：可执行函数与方法一律用 `fn`（`_basis_fee` 前导下划线表示模块私有）；局部不可变绑定用 `bind`；尾表达式即返回值，禁止 `return` 与 `;`。

#### 模板 4：`check c else .Variant` 扁平早退守卫

```gift
unit USD

type TransferErr =
  | BadAmt
  | InsufficientBalance(USD)

fn validate_transfer(balance: USD, amt: USD) -> Outcome<USD, TransferErr> {
  check amt > 0USD else .BadAmt
  check amt <= balance else .InsufficientBalance(balance)
  Ok(balance - amt)
}
```

要点：`check` 后的 `else` 分支可直接使用点简写变体 `.Variant` 或发散代码块 `else { ... }`（底类型 `Never`），避免深层嵌套 `when`。

#### 模板 5：`match` 穷尽分支、`when` 守卫与 `..` 省略

```gift
unit USD

type OrderState =
  | Draft
  | Paid(USD)
  | Settled
  | Cancelled

type Order(id: Int, state: OrderState, note: Text)

fn settle_fee(o: Order) -> USD {
  match o {
    Order(state: .Paid(amt), ..) when amt >= 100USD => round(amt / 100, HalfEven)
    Order(state: .Paid(_), ..) => 1USD
    Order(state: .Draft | .Settled | .Cancelled, ..) => 0USD
  }
}
```

要点：`match` 强制 Maranget 穷尽检查；记录模式允许尾随 `..` 省略无关字段；分支守卫使用只读 `when`。

#### 模板 6：`|>` 拉式管道与有界 `for` 循环

```gift
fn sum_positive_doubled(xs: [Int]) -> Int {
  xs
    |> filter(is_positive)
    |> map(double_val)
    |> fold(0, add_val)
}

fn bounded_converge(limit: Int) -> Int {
  for i in 0..limit {
    when i == 8 {
      break
    }
  }
  limit
}
```

条件有界循环必须显式提供良基递减秩（`for cond by rank`），消除无界 `while`：

```gift
fn step_down(n: Int) -> Int {
  for n > 0 by n {
    when n == 1 {
      break
    }
  }
  n
}
```

要点：`|>` 优先级高于比较运算符；所有循环仅使用 `for pat in xs` 或 `for cond by rank`。

#### 模板 7：`type` 状态机实体与 `always` / `keep` / `never ... by Path`

```gift
unit USD

type Vault(buyer: USD, seller: USD) {
  always buyer >= 0USD && seller >= 0USD
  keep buyer + seller == old(buyer) + old(seller) by Noether
  never buyer < 0USD || seller < 0USD

  fn settle(v: Vault, amt: USD) -> Outcome<Vault, Text> {
    check 0USD < amt && amt <= v.buyer else .BadAmt
    v.buyer -= amt
    v.seller += amt
    Ok(Vault(..v, buyer: v.buyer, seller: v.seller))
  }
}
```

要点：状态机与律法直接内嵌于 `type Name(...) { ... }` 实体块内（零独立 `design` 关键字）；`always`/`keep`/`never` 后直接写布尔表达式（不加 `{}`），可选追加 `by Path` 指定证明路径；状态迁移仅允许 `<-`、`+=`、`-=`。

#### 模板 8：`port` 外部边界与 `decide("reason")` 类型洞分治合成

```gift
unit USD

port Clock {
  fn now_epoch_ms() -> Int within 50ms
}

port LedgerGateway(req: Untrusted<USD>) -> Outcome<(), Text> within 3s

fn verify_and_quote(raw: Untrusted<USD>) -> Outcome<USD, Text> {
  decide("sanitize Untrusted<USD> and compute fee quote")
}
```

要点：
1. 所有外部世界能力（网络、存储、时钟、Zone C FFI）必须收敛于 `port` 并声明 `within <DurationLit>` 与 `Untrusted<T>` 污点边界。
2. `decide("reason")` 专用于表达式级类型洞：先锁定全局签名、效应行与律法骨架并通过 `giftc check`，再逐洞替换为真实实现；任意残留的 `decide(...)` 会将证据等级强制降为 `Draft`，阻断 `Proven`。

## 3. LLM 十大高频幻觉防错表（Rust / Python / TypeScript → Gift P-1）

下表列出大模型从 Rust、Python、TypeScript 或旧版草案迁移至 Gift P-1 时最常发生的 10 类错误及唯一正确写法：

| # | 来源语言惯性 | 高频错误写法（禁止） | Gift P-1 唯一正确写法 | 前端拦截 / 语义依据 |
| :-: | :--- | :--- | :--- | :--- |
| 1 | Rust / TS 变量与导入 | `let x = 1` / `let mut x = 1` / `const X = 1` / `import a as b` | `bind x = 1`；模块导入 `bind a.b` 或 `bind a.{B, C}`；状态变更仅用 `<-` / `+=` / `-=` | 禁用 `let`/`var`/`as`；`bind` 不可变，变更受限于 `LValue` |
| 2 | Rust / TS 记录与结构体 | `struct Point { x: Int }` / `type Point = { x: Int }` / `Point { x: 1 }` | `type Point(x: Int)`；构造 `Point(x: 1)`；更新 `Point(..p, x: 2)` | `ADR-056` 圆括号构造与大括号块正交，零 `struct` |
| 3 | Rust / Py / TS 条件与循环 | `if c { ... }` / `while n > 0 { ... }` / `decreases n` | `when c { ... } else { ... }`；`for pat in xs` 或 `for n > 0 by n` | 禁用 `if`/`while`/`decreases`；循环强制良基有界 |
| 4 | Py / TS / 旧草案声明词 | `def f()` / `function f()` / `decide f() -> Int` / `design Vault { ... }` | 函数一律用 `fn f() -> Int { ... }`；状态机一律用 `type Vault(...) { always ... }`；`decide("reason")` 仅作类型洞 | [`tokens.json`](../spec/ref/tokens.json) 5 正交构造冻结，防关键词过载 |
| 5 | Rust / Py / TS 注解属性 | `@pure` / `@conservation` / `#[derive(Eq)]` | 零 `@` / `#[...]` 语法；不变式写为 `always`/`keep`/`never`，边界写为 `port` | `E-SYN-NO-AT-ATTR` 词法硬拒绝 |
| 6 | Rust / TS 分号、注释与返回 | `bind x = 1;` / `/* note */` / `return x` | 零分号、仅 `//` 与 `///` 行注释、以块尾表达式隐式返回 `x` | `E-SYN-NO-SEMICOLON`、`E-LEX-NO-BLOCK-COMMENT`、禁用 `return` |
| 7 | Rust / TS 早退与可选链 | `if !c { return Err(E::Bad); }` / `user?.profile?.id` | `check c else .Bad`（或 `else { ... }`）+ 后缀 `?` 传播或显式 `match` | `E-SYN-FORBIDDEN-OPT-CHAIN` 拒绝 `?.` |
| 8 | Rust / Py / TS 散列与裸浮点 | `HashMap<K, V>` / `0.1 + 0.2` 裸 `f64` | 确定性有序映射 `[K: V]` / `[:]`（底层 `BTreeMap`）；Zone A/B 仅用 `DecLit` + `round(x, HalfEven)`（Zone C 浮点用 `std.float.TotalF64`） | 零非确定性哈希迭代，零原始 `FloatLit` 词法符 |
| 9 | Py / TS / Rust 裸墙钟与裸熵 | `SystemTime::now()` / `Date.now()` / `rand()` | 通过 `port Clock` / `tzdb` / 显式确定性种子注入，外部入参包裹 `Untrusted<T>` 并声明 `within` | Zone A/B 确定性隔离与 DST 可复现硬约束 |
| 10 | Rust 可见性与时长单位冲突 | `pub fn settle(...)` / `within 5m`（误把 `m` 当分钟） | 默认公开，私有项加前导 `_`（`fn _helper(...)`）；5 分钟写作 `5min`（`5m` 为 SI 米） | 禁用 `pub`；`DurationLit` 为 `ns|us|ms|s|min|h` |

## 4. 单轮 JSON 自愈闭环（1-Step Fix-It）

AI Coding Agent 修改任意 `.gift` 文件后，必须运行固定工具闭环，以机器可读 JSON 诊断驱动单轮收敛，避免自由文本解析漂移。

### 4.1 标准工具循环命令

```bash
# Step 1: 机器可读静态检查（退出码 0 表示通过；失败时仍向 stdout 输出合法 JSON 并返回 1）
giftc check path/to/module.gift --json

# 可选：超紧凑单行诊断（< 40 Token/条：code | file:line:col | witness | patch）
giftc check path/to/module.gift --llm-compact

# 可选：全单主干 P-1 管线检查（HIR/MIR/Wall 2/Rust-0/VM 摘要 JSON）
giftc check path/to/module.gift --p1

# Step 2: 应用 Fix-It 补丁后执行幂等格式化
giftc fmt path/to/module.gift

# Step 3: 终态双门禁收口（格式化无差异 + 静态检查零诊断）
giftc fmt path/to/module.gift --check && giftc check path/to/module.gift --json
```

### 4.2 诊断 JSON 与 `FixItEdit` 补丁协议

`giftc check <file.gift> --json` 输出 `CheckReport`（见 `crates/gift-cli/src/lib.rs`）：

```json
{
  "ok": false,
  "file": "examples/escrow.gift",
  "diagnostic_count": 2,
  "diagnostics": [
    {
      "code": "E-SYN-NO-SEMICOLON",
      "message": "Semicolons are forbidden; remove `;` and rely on newline termination"
    },
    {
      "code": "E-SYN-NO-AT-ATTR",
      "message": "Attribute prefix `@` is forbidden in Gift P-1 surface syntax"
    }
  ]
}
```

前端修复引擎（`crates/gift-v1-frontend/src/frontend/p1_diagnostic_repair_engine.rs`）产出的字节区间补丁结构 `FixItEdit`：

```json
{
  "start_byte": 42,
  "end_byte": 43,
  "replacement": "",
  "applicability": "MachineApplicable"
}
```

### 4.3 Agent 1-Step 自愈调度策略

```text
function repair_once(file_path):
  1. report = exec("giftc check {file_path} --json")
  2. if report.ok == true:
       exec("giftc fmt {file_path}")
       assert exec("giftc fmt {file_path} --check").exit_code == 0
       return OK
  3. if report contains FixItEdit with applicability == "MachineApplicable":
       apply non-overlapping edits in descending start_byte order
  4. else:
       inspect diagnostic.code + witness (or run `--llm-compact`),
       map against Section 3 hallucination table, rewrite minimal failing span
  5. exec("giftc fmt {file_path}")
  6. recheck = exec("giftc check {file_path} --json")
  7. if recheck.ok == true -> return OK
     else -> stop at max_retries = 2 and surface diagnostic.code + witness to caller
```

执行纪律：
1. **逆序字节区间替换**：同时应用多条 `MachineApplicable` 的 `FixItEdit` 时，按 `start_byte` 降序应用，防止偏移量漂移。
2. **禁止掩盖未证逻辑**：当 Wall 2 或守恒检查报错时，禁止插入 `decide("...")` 绕过证明门禁，应补充前置 `check` 守卫或修正状态迁移表达式。
3. **格式化收口幂等**：每次写入与自愈结束后必须执行 `giftc fmt` 与 `giftc fmt --check`，确保后续 diff 与 `GFI1` 哈希稳定。

## 5. 延伸阅读与规范索引

- 语言宪法与冻结指标：[`00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md)
- 词法与文法机器真源：[`tokens.json`](../spec/ref/tokens.json) · [`grammar.ebnf`](../spec/ref/grammar.ebnf)
- 工具链、紧凑诊断与评测协议：[`M5_TOOLCHAIN_CLI_LSP_PARETO.md`](../spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md)
- 旗舰源码到零开销 Rust-0 对照：[`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](./FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md)
- 意图边界与认识论指南：[`DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md`](./DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md)
- 边际锁定与词典序 Pareto 决策：[`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)
