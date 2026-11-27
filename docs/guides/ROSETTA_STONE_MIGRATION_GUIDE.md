---
doc_id: GUIDE-ROSETTA-MIGRATION-01
title: 多语言概念对照表与存量系统渐进迁移实战手册
diataxis_quadrant: how-to
layer: Layer 1 (Authored Normative & Explanation)
status: active
date: 2026-11-27
---

# 多语言概念对照表与存量系统渐进迁移实战手册

> **文档定位（Diátaxis How-To Guide）**：本手册面向具备 Rust、Go、TypeScript 或 Python 工程背景的团队，提供（1）主流语言到 Gift P-1 22 关键字表层的概念与惯用法对照表，（2）不重写存量系统的四步渐进迁移实操路径（反升骨架 → 填充 Zone A 状态机 → `GFTREC01` 线上影子双跑 → Rust 2024 / C `.h` / Wasm WIT 接入），以及（3）明确的技术适用边界。本文不重复定义底层词法或文法主表；权威规范以 [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)、[`tokens.json`](../spec/ref/tokens.json)、[`grammar.ebnf`](../spec/ref/grammar.ebnf)、[`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md) 及 [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) 为唯一事实源。

## 1. 概念对照总表（Rust / Go / TypeScript / Python ↔ Gift P-1）

Gift P-1 表层严格收口于 **22 个零重载关键字**（16 个全局关键字 `type`、`fn`、`port`、`unit`、`bind`、`always`、`keep`、`never`、`when`、`else`、`check`、`match`、`for`、`decide`、`true`、`false` + 4 个上下文关键字 `in`、`by`、`within`、`round` + 2 个循环控制词 `break`、`continue`），物理移除 `;`、`@` 属性、`?.` 空值链、块注释 `/* */` 与 Zone A/B 原始浮点字面量。

### 1.1 七大核心工程概念横向对照

| 核心维度 | Rust | Go | TypeScript | Python | Gift P-1（22 关键字零重载） |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **不可变绑定与受控状态跃迁** | `let x = e;`（默认不可变）；`let mut x = e; x = v;` | `x := e` 或 `var x = e`（默认可变，无语言级不可变局部变量） | `const x = e;`（仅绑定不可重赋，对象字段仍可变）；`let x = e;` | `x = e`（动态可变，`Final` 仅作静态类型提示） | 统一使用 `bind x = e` 声明不可变局部绑定；禁止 `let`/`var` 与 `:=`；仅允许在受控 `LValue`（实体状态字段或局部可变槽）上使用 `<-`、`+=`、`-=` 执行状态跃迁，严格隔离等式 `=` 与突变 `<-`（[`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) `TRAP-2`/`TRAP-3`）。 |
| **错误处理与早退传播** | `Result<T, E>` + `?` 传播；`panic!` 用于不可恢复错误 | 多返回值 `(T, error)` + `if err != nil { return ..., err }` | `throw new Error(...)` + `try/catch`（异常不进入函数签名） | `raise Exception(...)` + `try/except` | 纯计算域返回 `Result<T, E>`；跨 `port` 外部边界统一返回四态 `Outcome<T, E>`；前置守卫使用 `check cond else .Variant(...)` 单行早退，链式传播使用后缀 `?`；零未捕获异常，禁止 `-> T ! E` 混合写法（`TRAP-1`）。 |
| **代数类型与穷尽匹配** | `enum` + `struct` + `match`（编译期穷尽） | 无原生和类型（通常以 `interface{}` / `any` + `type switch` 模拟，无穷尽检查） | 判别联合（Discriminated Union）+ `switch`（依赖 `never` 技巧保穷尽） | `Union` + `dataclass` + `match/case`（运行期匹配，依赖 mypy/pyright 静态检查） | `type` 统一承载具名记录 `type Order(...)`、和类型 `type State = \| Draft \| Paid` 与带不变式实体 `type Vault { always ... keep ... never ... }`；`match` 强制穷尽，支持 `.Variant` 点简写与模式尾部 `..` 忽略（[`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) `S-2`/`S-3`）。 |
| **依赖注入与装配根** | Trait 对象 `dyn Port` 或泛型参数 `<P: Port>` 手工接线 | 隐式 `interface` + 构造函数手动传入或 Wire/Fx 容器 | 接口 `interface` + 构造函数注入或 DI 框架（装饰器反射） | `Protocol` / ABC + 构造函数传参或运行时 Monkeypatch | 业务代码仅声明抽象 `port` 接口与函数签名效应行 `! PortName`；全工作区适配器绑定唯一收口于 `gift.toml` `[bind]`（未覆写的 34 项基础设施域继承 `One-Best-Default`），编译期执行 Coherence 唯一性校验（[`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) §1）。 |
| **异步并发、超时与取消** | `async fn` / `.await`（函数染色）+ `tokio::time::timeout`（Drop 取消易产生半提交） | Goroutine + `context.Context`（需手动传递与检查 `ctx.Done()`） | `async`/`await` + `Promise` + `AbortController`（函数染色） | `async def` / `await` + `asyncio.timeout`（函数染色） | 零染色异步（由 Stage 3 静态效应行自动决定是否降级为 `PersistedCps<S>`）；超时预算显式写作 `within 3s { ... }`，静态收敛至四态 `Outcome<T, E>`（`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`），对 `Halt`（Belnap `UnknownDisconnect(⊥)`）静态禁止自动重试，跨挂起自动衰减为只读 `StaleSnapshot<E>`。 |
| **金融定点小数与量纲守恒** | 需引入 `rust_decimal` 等第三方库；量纲需手工 Newtype 封装 | 需引入 `shopspring/decimal`；`float64` 易误用于金额 | `number` 恒为 IEEE-754 双精度浮点，需引入 `decimal.js` / `BigInt` | `decimal.Decimal`（运行期全局上下文舍入，易隐式串扰） | `unit USD` 声明零开销量纲/币种（如 `100USD`）；Zone A/B 物理禁止原始浮点字面量；精确十进制算术采用 `Decimal<C, S>` 并强制双参 `round(expr, HalfEven)` 锁定舍入模式（`TRAP-6`）；账户总额守恒通过 `always` 与 `keep ... == old(...)` 静态证明。 |
| **敏感数据污点隔离** | 需手工封装 Newtype 并在 `Debug`/`Display` 逐一覆写脱敏，无内置信息流检查 | 无类型级污点隔离，日志打印结构体易泄露敏感字段 | 无类型级污点隔离，`JSON.stringify` 或模板字符串易误输出密钥 | 无类型级污点隔离，f-string / logging 易直接打印敏感变量 | 内置扁平乘积安全格 `Qual<T, C, I>`：`Secret<T>`（高保密）静态禁止进入字符串插值、日志或低密级输出（拒绝 `High -> Low` 信息流泄露），底层比较采用常量时间原语；外部输入强制包裹 `Untrusted<T>`，须经显式 `validate` 脱污见证后方可用于业务逻辑或查询。 |

### 1.2 四语言到 Gift P-1 典型代码对照

以下以同一业务片段（校验订单金额、计算含税总额并经外部支付端口发起带超时预算的扣款）展示语法与心智模型的直接映射。

#### 1.2.1 前置守卫、数据管道与穷尽匹配

**Rust（典型写法）**：

```rust
fn calc_payable(items: &[i64], tier: CustomerTier) -> Result<i64, OrderError> {
    if items.is_empty() {
        return Err(OrderError::EmptyOrder);
    }
    let subtotal: i64 = items.iter().copied().filter(|&x| x > 0).sum();
    if subtotal <= 0 {
        return Err(OrderError::NonPositiveTotal);
    }
    let discount_bps = match tier {
        CustomerTier::Standard => 0,
        CustomerTier::Vip { level, .. } => level * 100,
    };
    Ok(subtotal - subtotal * discount_bps / 10_000)
}
```

**Go（典型写法）**：

```go
func calcPayable(items []int64, tier CustomerTier) (int64, error) {
    if len(items) == 0 {
        return 0, ErrEmptyOrder
    }
    var subtotal int64
    for _, x := range items {
        if x > 0 {
            subtotal += x
        }
    }
    if subtotal <= 0 {
        return 0, ErrNonPositiveTotal
    }
    return subtotal - subtotal*tier.DiscountBps()/10000, nil
}
```

**TypeScript / Python（对比要点）**：在 TS/Python 中，金额通常落入 IEEE-754 浮点或运行期抛错分支；空集合与非法枚举缺乏编译期强制穷尽约束。

**Gift P-1（严格 22 关键字，零 `;`、零 `@`、零闭包字面量）**：

```gift
unit USD

type CustomerTier =
  | Standard
  | Vip(level: Int, region: Text)

type OrderError =
  | EmptyOrder
  | NonPositiveTotal(total: Int)

fn _is_positive(x: Int) -> Bool {
  x > 0
}

fn _sum_ints(xs: List<Int>) -> Int {
  bind acc = 0
  for x in xs {
    acc += x
  }
  acc
}

fn calc_payable(items: List<Int>, tier: CustomerTier) -> Result<Int, OrderError> {
  check items |> len > 0 else .EmptyOrder
  bind subtotal = items |> filter(_is_positive) |> _sum_ints
  check subtotal > 0 else .NonPositiveTotal(total: subtotal)
  bind discount_bps = match tier {
    .Standard => 0
    .Vip(level: lv, ..) => lv * 100
  }
  Ok(subtotal - (subtotal * discount_bps) / 10000)
}
```

> **P-1 语法要点说明**：
> 1. `|>` 管道优先级高于比较符（[`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) `G-FIX-2`），因此 `items |> len > 0` 在零括号下确定性解析为 `(items |> len) > 0`。
> 2. Gift 否决匿名闭包 `|x| x > 0` 与 `x => x > 0`（`TRAP-4`），过滤条件使用模块私有具名纯函数 `_is_positive`（前导 `_` 即表示模块内私有，零 `pub` 关键字）。
> 3. `check cond else .Variant`（`S-2`）将前置守卫压缩为单行早退；`match` 分支使用 `.Vip(level: lv, ..)`（`S-3`）显式忽略无关字段 `region`。

#### 1.2.2 依赖注入（`port` + `gift.toml` `[bind]`）与四态超时恢复（`within` + `Outcome`）

业务模块仅依赖抽象 `port`，不导入具体 HTTP/数据库客户端，也无需编写 `async`/`await`：

```gift
bind std.decimal.HalfEven

type ChargeReq(
  order_id: Text,
  amount: Decimal,
  idempotency_key: Text,
)

type Receipt(
  tx_id: Text,
  settled_amount: Decimal,
)

type PayError =
  | Declined(code: Text)
  | InvalidAmount

port PaymentGateway {
  fn charge(req: ChargeReq) -> Outcome<Receipt, PayError>
}

fn execute_charge(req: ChargeReq) -> Outcome<Receipt, PayError> ! PaymentGateway {
  check req.amount > 0.00 else .InvalidAmount
  bind rounded = round(req.amount, HalfEven)
  bind normalized = ChargeReq(..req, amount: rounded)
  within 3s {
    PaymentGateway.charge(normalized)
  }
}

fn handle_charge_outcome(res: Outcome<Receipt, PayError>) -> Text {
  match res {
    .Ok(receipt) => receipt.tx_id
    .Fail(.Declined(code: c)) => c
    .Fail(.InvalidAmount) => "invalid_amount"
    .Cancel => "cancelled_cleanly"
    .Halt => "unknown_disconnect_reconcile_readonly"
  }
}
```

具体基础设施适配器统一在工作区根目录 `gift.toml` 的 `[bind]` 段静态装配，由编译器执行 Coherence 唯一性检验并单向生成隐藏 `.gift-build/Cargo.toml`：

```toml
[package]
name = "checkout_core"
version = "0.1.0"
edition = "2026"

[bind]
"std.http.client"      = "reqwest-rustls"
"std.db.sql"           = "sqlx-postgres"
"port.PaymentGateway"  = "adapters/stripe_zone_c.gift"
```

#### 1.2.3 敏感数据污点隔离（`Secret<T>` 与 `Untrusted<T>`）

```gift
type ApiCredential(
  merchant_id: Text,
  api_key: Secret<Text>,
)

type AuthError =
  | MalformedHeader
  | Unauthorized

fn verify_ingress(raw_header: Untrusted<Text>, expected: ApiCredential) -> Result<Text, AuthError> {
  // 必须经显式脱污校验后，才能解除 Untrusted<T> 包装
  bind cleaned = validate_header(raw_header)?
  // Secret<Text> 仅允许走常量时间比对，静态禁止进入日志或字符串插值
  check ct_eq_secret(cleaned, expected.api_key) else .Unauthorized
  Ok(expected.merchant_id)
}
```

### 1.3 主流语言背景的高频语法迁移陷阱（ADR-074 否决项速查）

| 源语言习惯写法 | 在 Gift P-1 中的处理结果 | Gift P-1 规范替代写法 |
| :--- | :--- | :--- |
| `let x = 1;` / `const x = 1;` / `x := 1` | 编译期拒绝（无 `let`/`const`/`;`/`:=`） | `bind x = 1` |
| `balance = balance - amt`（用 `=` 做可变赋值） | 编译期拒绝（`TRAP-3`，`=` 严格保留给绑定/等式/默认值） | `balance <- balance - amt` 或 `balance -= amt` |
| `fn f(x: Int) -> Int ! MyErr`（用 `!` 标注值错误） | 编译期拒绝（`TRAP-1`，`!` 独占代数效应行） | `fn f(x: Int) -> Result<Int, MyErr> ! Db` |
| `xs \|> filter(\|x\| x > 0)` 或 `x => x > 0` | 编译期拒绝（`TRAP-4`，禁止匿名闭包语法） | `fn _pos(x: Int) -> Bool { x > 0 }` 配合 `xs \|> filter(_pos)` |
| `user?.profile?.email` | 词法/语法拒绝（`E-SYN-FORBIDDEN-OPT-CHAIN`） | 显式 `match`、`check ... else` 或后缀 `?` |
| `round(price * rate)`（省略舍入模式） | 语法拒绝（`TRAP-6`，禁止静默默认舍入） | `round(price * rate, HalfEven)` |
| `0 <= i < n` 或 `a == b == c` | 语法拒绝（`G-FIX-2`，比较符严格非结合） | `0 <= i && i < n` |
| `@derive(Debug)` / `@test` / `/* 注释 */` | 词法拒绝（`E-SYN-NO-AT-ATTR` / `E-LEX-NO-BLOCK-COMMENT`） | 零 `@` 属性（标准派生与能力由编译器/清单驱动）；仅使用 `//` 行注释 |

---

## 2. 存量系统渐进迁移四步法（Strangler Fig 零重写路径）

依据 [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) §4.2，Gift **明确否决通用黑盒全自动反编译 / 一步全自动源码转译**——存量 C/Rust/Go/TS/Python 源码隐含未声明并发假设、隐式全局状态与非确定性副作用，黑盒转译只会产生不可维护的机械代码或空洞的后置契约（证明伪升）。

存量系统向 Gift 演进统一采用**绞杀者边界（Strangler Fig）四步法**，在不停服、不推倒重写的前提下，按高风险业务切片逐块替换，并由工具链提供端到端的反升、影子比对与 ABI 守门闭环（核心实现见 [`p1_interop_lifter_shadow.rs`](../../crates/gift-v1-frontend/src/codegen/p1_interop_lifter_shadow.rs)）。

```text
[存量 Rust / SQL / OpenAPI / Protobuf]
          |
          |  第 1 步: giftc lift --from <rust|sql|openapi|proto>
          v
[ADR-074 type / port 骨架 + decide("...") 显式意图空洞]
          |
          |  第 2 步: 人工 + AI 填充 Zone A 状态机与 always/keep/never 不变量
          v
[经 giftc check --deep / dst / verify 核验的 Gift Zone A/B 核心]
          |
          |  第 3 步: 线上影子双跑 (GFTREC01 Shadow Diff，零结构差异签发 CutoverCertificate)
          v
[密码学切流凭证签发完毕]
          |
          |  第 4 步: giftc build / multitarget / bindgen
          v
[Rust 2024 Crate (#![forbid(unsafe_code)]) | C11 .h + 零展开防火墙 | 版本化 Wasm WIT]
```

### 2.1 第 1 步：`giftc lift --from <rust|sql|openapi|proto>` 自动反升骨架与 `decide(...)` 洞

Lifter 仅从**机器可读的存量外部契约**确定性提取数据结构 `type`、外部边界 `port` 与待补全的意图空洞 `decide("...")`，绝不凭空捏造业务不变量：

```bash
# 从存量 Rust 结构体提取
giftc lift --from rust    legacy/src/orders.rs      --module orders_core -o src/orders_core.gift

# 从存量 SQL DDL 表结构提取
giftc lift --from sql     legacy/schema/ledger.sql  --module ledger_core -o src/ledger_core.gift

# 从存量 OpenAPI 3.1 JSON Schema 提取
giftc lift --from openapi legacy/api/openapi.json   --module api_core    -o src/api_core.gift

# 从存量 Protobuf v3 协议定义提取
giftc lift --from proto   legacy/proto/pay.proto    --module pay_core    -o src/pay_core.gift
```

**反升器的确定性安全变换规则**（对应 `LiftOptions` 与 `lift_to_gift_skeleton`）：

1. **浮点强制升维告警**：存量契约中的 `f32`、`f64`、`FLOAT`、`DOUBLE`、`number` 一律确定性反升为精确 `Decimal`，同时发射 `W-LIFT-FLOAT-TO-DECIMAL` 审计告警，提示工程师显式确认精度与舍入模式。
2. **敏感字段自动标密**：当开启 `wrap_sensitive_as_secret`（默认开启）时，命中敏感/PII 命名规则的字段（如 `password`、`secret`、`token`、`api_key`、`ssn`、`card_number` 等）自动包裹为 `Secret<T>`，从反升第一天起阻断日志明文泄露。
3. **显式意图空洞 `decide("...")`**：每个反升实体自动生成配套 `port Legacy<Name>Port` 边界契约与含 `decide("...")` 的过渡函数。未闭合 `decide` 空洞允许在开发期通过局部类型检查，但在生产发布前会被 Wall 2 零 `TrustHole` 门禁确定性拦截。

**示例：存量 Rust 结构体输入**

```rust
pub struct EscrowOrder {
    pub order_id: i64,
    pub buyer_balance: f64,
    pub seller_balance: f64,
    pub api_token: String,
}
```

**`giftc lift --from rust` 产出的 P-1 初始骨架（经工程师确认记录语法形态）**：

```gift
// Generated by giftc lift (ADR-074 compliant, zero @-attributes, +0 keywords)
// Warning: W-LIFT-FLOAT-TO-DECIMAL: EscrowOrder.buyer_balance lifted from f64 to exact Decimal
// Warning: W-LIFT-FLOAT-TO-DECIMAL: EscrowOrder.seller_balance lifted from f64 to exact Decimal

type EscrowOrder(
  order_id: Int,
  buyer_balance: Decimal,
  seller_balance: Decimal,
  api_token: Secret<Text>,
)

port LegacyEscrowOrderPort {
  fn import_escrow_order(raw: EscrowOrder) -> EscrowOrder
}

fn lift_escrow_order(input: EscrowOrder) -> EscrowOrder {
  decide("Verify invariants and transition logic for EscrowOrder")
}
```

### 2.2 第 2 步：逐个填充核心状态机与不变量（Zone A）

逐一消除 `decide("...")` 空洞：将高风险业务切片重构为纯 Zone A 实体状态机，补全名义量纲 `unit`、前置 `check ... else .Variant` 守卫以及单态/双态不变量（`always`、`keep`、`never`）：

```gift
unit USD

type SettlementError =
  | NonPositiveAmount(amount: USD)
  | InsufficientBuyerFunds(available: USD, required: USD)

type EscrowSettlement {
  buyer_balance: USD = 10000USD
  seller_balance: USD = 0USD

  always buyer_balance >= 0USD && seller_balance >= 0USD
  keep buyer_balance + seller_balance == old(buyer_balance) + old(seller_balance)
  never buyer_balance < 0USD || seller_balance < 0USD

  fn settle(amt: USD) -> Result<(), SettlementError> {
    check amt > 0USD else .NonPositiveAmount(amount: amt)
    check amt <= buyer_balance else .InsufficientBuyerFunds(available: buyer_balance, required: amt)
    buyer_balance -= amt
    seller_balance += amt
    Ok(())
  }
}
```

每闭合一个业务切片，按顺序执行本地静态与仿真门禁（命令定义见 [`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)）：

```bash
# 1. 6 阶段深度静态检查（零 @ 属性、效应边界、确定性、栈红线、穷尽性与守恒）
giftc check src/orders_core.gift --deep

# 2. Wall 2 静态形式化证明 + 5,000 步 SplitMix64 确定性仿真测试（DST）
giftc dst src/orders_core.gift

# 3. 10,000 bps Rust 2024 代码质量与证明擦除审计
giftc audit src/orders_core.gift --strict
```

### 2.3 第 3 步：线上影子双跑比对（`GFTREC01` Shadow Diff）与切流凭证签发

在真正切换生产写流量前，将线上真实请求的只读副本同步镜像至新构建的 Gift 模块，旧服务与 Gift 模块各自输出规范化的 **`GFTREC01` 录制流**（线格式规范见 [`wire_formats.schema.json`](../spec/ref/wire_formats.schema.json) 与 [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) §3.4），再由结构化影子比对器（`compare_shadow_streams`）执行确定性校验：

1. **确定性流对齐（零线性扫描）**：比对器按 `(stream_id, sequence)` 将旧系统与 Gift 的 `ShadowRecord` 索引至有序 `BTreeMap`，逐条核对魔数（`magic == "GFTREC01"`）、操作名 `operation` 以及输出键值载荷 `payload`。
2. **比对前强制脱敏（零 PII/密钥泄露）**：凡在记录级 `secret_fields` 或全局脱敏集 `global_redacted_fields` 中声明的字段，在进入哈希计算与差异报告前一律转换为领域分离 SHA-256 摘要 `<REDACTED:SECRET:sha256:<hex>>`。比对器可在不暴露明文密钥的前提下，精确验证新旧两端的密文/脱敏值是否一致。
3. **7 类结构差异精确归因**：一旦检出以下任意分歧，即阻断切流并返回诊断码 `E-SHADOW-NONZERO-DIVERGENCE`（魔数非法报 `E-SHADOW-INVALID-MAGIC`）：
   - `InvalidMagic`：录制流缺少或损坏 `GFTREC01` 头部魔数；
   - `MissingInGift` / `UnexpectedInGift`：Gift 侧漏产或多产某条 `(stream_id, sequence)` 记录；
   - `OperationMismatch`：同一序号触发的状态跃迁名称不一致；
   - `MissingField` / `ExtraField` / `FieldValueMismatch`：输出结构字段缺失、多余或值不一致（注：旧系统浮点舍入误差导致的 1 分钱漂移往往在此阶段暴露，须由业务方确认是修复旧系统 Bug 还是对齐舍入模式）。
4. **最小反例复现**：对于任意发现的差异，直接将对应 `GFTREC01` 轨迹输入本地仿真引擎执行时间旅行重放与 `ddmin` 缩例，沉淀为永久回归用例。
5. **切流凭证唯一签发条件**：**当且仅当 `divergences.is_empty()` 且 `matched_records > 0`** 时，系统签发密码学绑定的 `CutoverCertificate`（含 `certificate_id`、`verified_record_count`、`redacted_field_count`、`legacy_stream_sha256`、`gift_stream_sha256`、`certificate_sha256`），作为发布流水线灰度切流（1% → 10% → 50% → 100%）的前置准入凭证。

### 2.4 第 4 步：通过 `giftc build` 输出 Rust 2024 Crate / C `.h` / Wasm WIT 接入原系统

取得切流凭证后，通过单主干构建命令将 Gift 核心编译为与原技术栈无缝衔接的零漂移产物：

```bash
# 输出自包含、#![forbid(unsafe_code)] 的 Rust 2024 Cargo Crate
giftc build --workspace gift.toml --out gift_out/

# 同步输出 wasm32-wasip2 WIT、#![no_std] 核、OpenAPI 3.1、Protobuf v3 与 TS/Python SDK
giftc multitarget src/orders_core.gift --out gift_multitarget/

# 生成并核验 Zone C HostAdapter 与跨语言 SDK 绑定
giftc bindgen src/orders_core.gift --out gift_sdk/
```

#### 2.4.1 三类标准交付形态与宿主接入表

| 原系统语言 / 运行环境 | 推荐接入产物 | 接入机制与安全边界 |
| :--- | :--- | :--- |
| **Rust 存量服务** | `#![forbid(unsafe_code)]` Rust 2024 Crate（`gift_out/Cargo.toml` + `src/lib.rs`） | 直接作为工作区成员或本地路径依赖接入；Zone A 状态机暴露零堆、无分支、经 Wall 2 证明擦除的原生 Rust 方法，零 FFI 开销。 |
| **Go / Python / C / C++ 服务** | C11 头文件（`.h`）+ 静态/动态库 + 零展开 Panic 防火墙垫片 | 通过单一 `AbiExportSchema` 生成 C11 `.h` 与 Rust 2024 `extern "C"` 垫片；Go 经 `cgo`、Python 经 `cffi`/`ctypes` 调用；所有跨边界入口均包裹 `catch_unwind`，杜绝跨 FFI 栈展开 UB。 |
| **TypeScript / Node / 浏览器 / 边缘节点** | 版本化 Wasm Component WIT（`package gift:<pkg>@<major>.<minor>.<patch>;`）+ `< 16 KiB` Wasm 校验器 | 前端与 Node/Deno 宿主经 Wasmtime 或标准 Wasm Component 绑定调用，实现服务端与客户端业务规则 100% 同源校验（参见 [`SPEC-M6`](../spec/M6_UI_CLIENT_BOUNDARY_PASS5.md)）。 |

#### 2.4.2 跨语言边界的两项硬门禁

1. **零展开 Panic 防火墙（`FfiErrorCode`）**：所有导出的 C-ABI 与 WIT 边界均自动包裹 `std::panic::catch_unwind(AssertUnwindSafe(...))`，在 Rust 侧销毁任意内部 panic 载荷（防止泄漏堆栈或敏感字符串），并将全部边界结果折叠为固定、无载荷的 `#[repr(i32)]` 错误码：

   | 错误码名称 | 整数值 | 含义 |
   | :--- | :-: | :--- |
   | `FfiErrorCode::Ok` | `0` | 调用成功完成 |
   | `FfiErrorCode::PanicContained` | `1` | 内部异常已被防火墙拦截并销毁载荷，未发生跨边界展开 |
   | `FfiErrorCode::InvalidArgument` | `2` | 传入参数不满足边界前置条件 |
   | `FfiErrorCode::NullPointer` | `3` | C-ABI 接收到空指针入参 |
   | `FfiErrorCode::BufferTooSmall` | `4` | 调用方提供的输出缓冲区长度不足 |
   | `FfiErrorCode::AbiVersionMismatch` | `5` | 宿主与导出的 ABI 版本号不匹配 |
   | `FfiErrorCode::InternalFault` | `6` | 边界适配器内部故障 |

2. **单调加性 ABI 演进门禁（`E-ABI-BREAKING-CHANGE`）**：每次发版前执行 `verify_monotonic_abi_evolution(previous, candidate)`，强制要求同一主版本下仅允许单调加性演进——禁止删除已有记录、禁止删减或重排既有字段顺序与类型、禁止修改既有枚举变体标签或已有函数签名；任何破坏性变更均触发 `E-ABI-BREAKING-CHANGE` 并阻断发布。

---

## 3. 明确适用边界：什么时候该用 Gift，什么时候继续用既有语言

Gift 的设计目标不是取代所有通用编程语言，而是精准承接**需要静态不变量保证、确定性重放与严格边界隔离的核心业务与控制面**（详见 [`GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md`](./GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md) §2 与 [`DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md`](./DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md)）。

### 3.1 强烈建议采用或迁入 Gift 的场景

- **资金、清结算、计费与库存账本（Zone A）**：需要零浮点误差（`Decimal` + `unit` + 显式 `round`）、双分录守恒证明（`keep ... == old(...)`）以及防双花对账状态机（四态 `Outcome`）。
- **核心订单、审批与分布式 Saga 状态机（Zone A/B）**：状态跃迁路径多、历史 Bug 高发、需要编译期穷尽匹配与 `GFTREC01` 时间旅行确定性回放。
- **权限、风控、合规与 AI Agent 策略闸门（Zone A/B）**：需要将不可信外部输入（`Untrusted<T>`）与敏感凭证（`Secret<T>`）在编译期静态隔离，并对工具调用步数、超时与经费预算施加硬上界。
- **嵌入式与硬实时控制律（Zone A `#![no_std]`）**：要求零堆分配、`#![forbid(unsafe_code)]`、静态栈帧 $\le 16\ \text{KiB}$ 且具备物理量纲静态检错。
- **跨端同源校验核与二进制线协议解析**：希望一次编写核心校验/解析逻辑，同步输出 Rust 2024 Crate、C `.h` 与 `< 16 KiB` Wasm WIT 给多语言调用方，根除规则漂移。

### 3.2 明确建议继续使用原有语言与生态的场景

| 场景类别 | 建议继续使用的技术栈 | 原因与与 Gift 的推荐协作方式 |
| :--- | :--- | :--- |
| **一次性运维脚本、临时数据清洗与探索性原型** | **Python / Shell（Bash / Zsh）** | 核心诉求是分钟级动态试错与交互式 REPL，而非长期维护的静态契约；待原型沉淀为长期运行的生产核心策略后，再按第 2 节四步法迁入 Gift。 |
| **机器学习模型训练、张量计算与科学数值求解** | **Python（PyTorch / JAX / NumPy）+ CUDA / BLAS** | 依赖大规模 GPU 稠密浮点矩阵运算与成熟科研生态；将模型训练与推理留在外部，Gift 仅承担前置数据脱污、预算控制与后置策略闸门（经 Zone C `port` 调用）。 |
| **裸机中断驱动、页表、DMA、手写 SIMD/汇编与自定义无锁原语** | **手写 `unsafe` Rust / C / Zig / 汇编** | 本质依赖硬件寄存器语义与裸指针操作，不应破坏 Zone A 的 `#![forbid(unsafe_code)]` 与确定性基线；将底层算子收敛为极小 Zone C 适配器，经 `port` 与 `HostAdapterContract` 接入。 |
| **Web 前端 DOM/CSS 视图、移动端原生 UI 与 GPU 着色器** | **TypeScript（React/Vue）/ SwiftUI / Kotlin / WGSL** | 平台渲染管线与组件生态高度异构；继续使用原生 UI 框架，仅引入 Gift 编译产出的 `< 16 KiB` Wasm 校验器与零漂移 SDK 共享业务契约。 |
| **高阶数学定理证明与复杂非线性算术元理论** | **Lean 4** | 受停机问题与 `QF_NIA` 不可判定性限制，高阶交互式证明策略不纳入工程语言表层；通过 Gift 的 `by Path` 证据槽外包至 Lean 4 独立核验。 |

### 3.3 团队选型快速决策矩阵

| 待评审模块特征 | 是否迁入 Gift | 推荐落点与接入方式 |
| :--- | :---: | :--- |
| 出现一次逻辑错误即导致资金损失、安全越权或数据不可逆损坏 | **是（高优先）** | 迁入 Gift Zone A，补全 `always`/`keep`/`never` + `GFTREC01` 影子双跑 |
| 多语言服务重复实现同一套校验/状态机且频繁漂移 | **是** | 抽离至单一 Gift 核心，经 `giftc multitarget` 同步分发 Rust/C/WIT |
| 需要处理弱网/跨服务超时且必须区分“确定失败”与“状态未知” | **是** | 迁入 Gift Zone B，使用 `within` + 四态 `Outcome<T, E>` 阻断盲目重试 |
| 仅做 CRUD 转发、简单页面渲染或一次性脚本任务 | **否** | 保持原 Go/TS/Python 实现，通过 HTTP/gRPC/WIT 调用 Gift 核心即可 |
| 需要直接操作内核态、裸指针内存池或 GPU 核函数 | **否** | 保持手写 `unsafe` Rust/C/CUDA，作为 Zone C 适配器挂载于 `port` 之下 |

---

## 4. 迁移上线前的六项核验门禁

在任何存量切片完成第 4 步并进入生产切流前，发布流水线 **MUST** 逐项验证通过：

1. **零未闭合空洞**：待发布模块中不再残留任何 `decide("...")` 空洞，且 `giftc verify` 通过独立 Wall 2 核验（零 `TrustHole`）。
2. **零深检诊断**：`giftc check <entry.gift> --deep` 返回退出码 `0`（零 `@` 属性、零非法浮点、零越界栈帧与零未处理状态分支）。
3. **零仿真反例**：`giftc dst <entry.gift>` 在至少 5,000 步故障注入下全部守恒与不变量通过。
4. **零影子结构差异**：`GFTREC01` 影子双跑报告满足 `is_cutover_ready() == true`（`divergences.is_empty()` 且 `matched_records > 0`），并归档 `CutoverCertificate` SHA-256 摘要。
5. **零 ABI 破坏**：若向既有外部宿主暴露 C `.h` 或 WIT 接口，`verify_monotonic_abi_evolution` 零 `E-ABI-BREAKING-CHANGE` 违例，且边界启用 `FfiErrorCode` 零展开防火墙。
6. **零代码质量退化**：`giftc audit <entry.gift> --strict` 达到 `10,000 bps`，产物头部强制声明 `#![forbid(unsafe_code)]`。

---

## 5. 关联文档与规范索引

- **语言表层与生态迁移裁决**：[`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) · [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) · [`ADR-065`](../adr/ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md)
- **机读词法、文法与线格式契约**：[`tokens.json`](../spec/ref/tokens.json) · [`grammar.ebnf`](../spec/ref/grammar.ebnf) · [`wire_formats.schema.json`](../spec/ref/wire_formats.schema.json)
- **装配根、多目标构建与 CLI 参考**：[`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) · [`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md) · [`COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md`](../architecture/COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md)
- **意图域边界与端到端成品参考**：[`GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md`](./GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md) · [`DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md`](./DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md) · [`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](./FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md)
- **反升、影子双跑与 FFI 防火墙实现锚点**：[`p1_interop_lifter_shadow.rs`](../../crates/gift-v1-frontend/src/codegen/p1_interop_lifter_shadow.rs)
