---
doc_id: GUIDE-ROSETTA-MIGRATION-01
title: 多语言概念对照表与存量系统渐进迁移实战手册
diataxis_quadrant: how-to
layer: Layer 1 (Authored Normative & Explanation)
status: active
date: 2026-11-27
---

# 多语言概念对照表与存量系统渐进迁移实战手册

> **文档定位（Diátaxis How-To Guide）**：面向具备 Rust、Go、TypeScript、Python 或 C/C++ 工程背景的团队，提供主流语言到 Gift P-1 的概念对照、不重写存量系统的渐进迁移路径与仓库级四步闭环（`lift-repo` → `holes-triage` → `compare-repo` → `sync-upstream`），以及明确的技术适用边界与诚实安全契约（规范契约见 [`SEMANTIC_LIFTER_BOUNDARY_SPEC.md`](../spec/SEMANTIC_LIFTER_BOUNDARY_SPEC.md)，CLI 参考见 [`analysis_and_interop.md`](../reference/cli/analysis_and_interop.md)）。首次上手请先读 [`QUICKSTART_HUMAN_5MIN.md`](./QUICKSTART_HUMAN_5MIN.md)；查看 Gift 源码到零开销 Rust 2024 成品的端到端对照请读 [`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](./FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md)。词法与 22 关键字清单以 [`tokens.json`](../spec/ref/tokens.json) 与 [`llms.txt`](../../llms.txt) 为唯一事实源，本文不再重复枚举。

## 1. 概念对照总表（Rust / Go / TypeScript / Python ↔ Gift P-1）

Gift P-1 采用 **22 关键字零重载表层**（完整词表与禁止词清单见 [`tokens.json`](../spec/ref/tokens.json) 与 [`llms.txt`](../../llms.txt)，文法见 [`grammar.ebnf`](../spec/ref/grammar.ebnf)），物理移除 `;`、`@` 属性、`?.` 空值链、`/* */` 块注释与 Zone A/B 原始浮点字面量。

### 1.1 七大核心工程概念横向对照

| 核心维度 | Rust | Go | TypeScript | Python | Gift P-1 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **不可变绑定与状态跃迁** | `let x = e;`；`let mut x = e; x = v;` | `x := e` / `var x = e`（默认可变） | `const x = e;`（字段仍可变）；`let x = e;` | `x = e`（动态可变，`Final` 仅作提示） | 统一使用 `bind x = e` 声明不可变绑定；禁止 `let`/`var`/`:=`；受控 `LValue` 仅允许 `<-`/`+=`/`-=` 跃迁，隔离等式 `=` 与突变 `<-`（[`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) `TRAP-2`/`TRAP-3`）。 |
| **错误处理与早退传播** | `Result<T, E>` + `?`；`panic!` | `(T, error)` + `if err != nil` | `throw` + `try/catch`（不入签名） | `raise` + `try/except` | 纯域返回 `Result<T, E>`；跨 `port` 边界返回四态 `Outcome<T, E>`；前置守卫用 `check cond else .Variant(...)` 单行早退，链式传播用 `?`；禁止 `-> T ! E` 混写（`TRAP-1`）。 |
| **代数类型与穷尽匹配** | `enum` + `struct` + `match` | 无原生和类型（`any` + `type switch`） | 判别联合 + `switch`（`never` 技巧） | `Union` + `dataclass` + `match/case` | `type` 统一承载记录 `type Order(...)`、和类型 `type State = \| Draft \| Paid` 与带不变式实体 `type Vault { always ... keep ... never ... }`；`match` 强制穷尽，支持 `.Variant` 与 `..` 忽略（`S-2`/`S-3`）。 |
| **依赖注入与装配根** | `dyn Port` 或泛型 `<P: Port>` | 隐式 `interface` + 手工传入/Wire | `interface` + 构造注入/DI 框架 | `Protocol`/ABC + 传参/Monkeypatch | 业务代码仅依赖抽象 `port` 与效应行 `! PortName`；全工作区适配器绑定唯一收口于 `gift.toml` `[bind]`（未覆写域继承 `One-Best-Default`），编译期强制 Coherence 校验（[`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) §1）。 |
| **异步并发与超时取消** | `async`/`await`（染色）+ `timeout` | Goroutine + `context.Context` | `async`/`await` + `AbortController` | `async`/`await` + `asyncio.timeout` | 零染色异步（Stage 3 按效应行自动降级为 `PersistedCps<S>`）；超时显式写作 `within 3s { ... }`，收敛至四态 `Outcome`（`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`），对 `Halt` 静态禁止自动重试，跨挂起衰减为只读 `StaleSnapshot<E>`。 |
| **金融定点小数与量纲** | `rust_decimal` + 手工 Newtype | `shopspring/decimal`（易误用 `float64`） | IEEE-754 `number` / `decimal.js` | `decimal.Decimal`（全局舍入上下文） | `unit USD` 声明零开销量纲（`100USD`）；Zone A/B 禁用原始浮点；精确十进制用 `Decimal<C, S>` 并强制双参 `round(expr, HalfEven)`（`TRAP-6`）；总额守恒由 `always` 与 `keep ... == old(...)` 静态证明。 |
| **敏感数据污点隔离** | 手工 Newtype 覆写 `Debug`/`Display` | 无类型级污点隔离 | 无类型级污点隔离 | 无类型级污点隔离 | 内置安全格 `Qual<T, C, I>`：`Secret<T>` 静态禁止进入日志或字符串插值，比较走常量时间原语；外部输入强制包裹 `Untrusted<T>`，须经显式 `validate` 脱污后使用。 |

### 1.2 四语言到 Gift P-1 典型代码对照

以下以同一订单计价与超时扣款片段展示核心惯用法映射（完整编译发射的 Rust 2024 成品代码见 [`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](./FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md)）。

#### 1.2.1 前置守卫、数据管道与穷尽匹配

**Rust / Go 典型写法对比**（TS/Python 类似，但金额易落入 IEEE-754 浮点且缺乏编译期穷尽校验）：

```rust
// Rust
fn calc_payable(items: &[i64], tier: CustomerTier) -> Result<i64, OrderError> {
    if items.is_empty() { return Err(OrderError::EmptyOrder); }
    let subtotal: i64 = items.iter().copied().filter(|&x| x > 0).sum();
    if subtotal <= 0 { return Err(OrderError::NonPositiveTotal); }
    let discount_bps = match tier {
        CustomerTier::Standard => 0,
        CustomerTier::Vip { level, .. } => level * 100,
    };
    Ok(subtotal - subtotal * discount_bps / 10_000)
}
```

```go
// Go
func calcPayable(items []int64, tier CustomerTier) (int64, error) {
    if len(items) == 0 { return 0, ErrEmptyOrder }
    var subtotal int64
    for _, x := range items { if x > 0 { subtotal += x } }
    if subtotal <= 0 { return 0, ErrNonPositiveTotal }
    return subtotal - subtotal*tier.DiscountBps()/10000, nil
}
```

**Gift P-1（零 `;`、零 `@`、零闭包字面量）**：

```gift
unit USD

type CustomerTier =
  | Standard
  | Vip(level: Int, region: Text)

type OrderError =
  | EmptyOrder
  | NonPositiveTotal(total: Int)

fn _is_positive(x: Int) -> Bool { x > 0 }

fn _sum_ints(xs: List<Int>) -> Int {
  bind acc = 0
  for x in xs { acc += x }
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

> **要点**：`|>` 优先级高于比较符（[`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) `G-FIX-2`），`items |> len > 0` 确定性解析为 `(items |> len) > 0`；过滤条件使用模块私有具名纯函数 `_is_positive`（前导 `_` 即私有，无匿名闭包 `TRAP-4`）；`check ... else .Variant`（`S-2`）与 `.Vip(level: lv, ..)`（`S-3`）压缩样板。

#### 1.2.2 依赖注入（`port` + `gift.toml` `[bind]`）与四态超时恢复（`within` + `Outcome`）

业务模块仅依赖抽象 `port`，无需 `async`/`await`；`Decimal`、`Outcome`、`HalfEven` 均在默认 Prelude 中无需重复导入：

```gift
type ChargeReq(order_id: Text, amount: Decimal, idempotency_key: Text)
type Receipt(tx_id: Text, settled_amount: Decimal)
type PayError = | Declined(code: Text) | InvalidAmount

port PaymentGateway {
  fn charge(req: ChargeReq) -> Outcome<Receipt, PayError>
}

fn execute_charge(req: ChargeReq) -> Outcome<Receipt, PayError> ! PaymentGateway {
  check req.amount > 0.00 else .InvalidAmount
  bind normalized = ChargeReq(..req, amount: round(req.amount, HalfEven))
  within 3s { PaymentGateway.charge(normalized) }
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

基础设施适配器统一在根目录 `gift.toml` 的 `[bind]` 段静态装配，单向投影为隐藏 `.gift-build/Cargo.toml`：

```toml
[package]
name = "checkout_core"
version = "0.1.0"
edition = "2026"

[bind]
"std.http.client"     = "reqwest-rustls"
"std.db.sql"          = "sqlx-postgres"
"port.PaymentGateway" = "adapters/stripe_zone_c.gift"
```

#### 1.2.3 敏感数据污点隔离（`Secret<T>` 与 `Untrusted<T>`）

```gift
type ApiCredential(merchant_id: Text, api_key: Secret<Text>)
type AuthError = | MalformedHeader | Unauthorized

fn verify_ingress(raw_header: Untrusted<Text>, expected: ApiCredential) -> Result<Text, AuthError> {
  bind cleaned = validate_header(raw_header)?
  check ct_eq_secret(cleaned, expected.api_key) else .Unauthorized
  Ok(expected.merchant_id)
}
```

### 1.3 主流语言高频语法迁移陷阱（ADR-074 否决项速查）

| 源语言习惯写法 | Gift P-1 编译期结果 | Gift P-1 规范替代 |
| :--- | :--- | :--- |
| `let x = 1;` / `const x = 1;` / `x := 1` | 拒绝（无 `let`/`const`/`;`/`:=`） | `bind x = 1` |
| `balance = balance - amt`（可变赋值） | 拒绝（`TRAP-3`，`=` 仅用于绑定/等式/默认值） | `balance <- balance - amt` 或 `balance -= amt` |
| `fn f(x: Int) -> Int ! MyErr` | 拒绝（`TRAP-1`，`!` 独占代数效应行） | `fn f(x: Int) -> Result<Int, MyErr> ! Db` |
| `xs \|> filter(\|x\| x > 0)` / `x => x > 0` | 拒绝（`TRAP-4`，禁用匿名闭包） | `fn _pos(x: Int) -> Bool { x > 0 }` + `xs \|> filter(_pos)` |
| `user?.profile?.email` | 拒绝（`E-SYN-FORBIDDEN-OPT-CHAIN`） | 显式 `match`、`check ... else` 或 `?` |
| `round(price * rate)`（省略舍入模式） | 拒绝（`TRAP-6`，禁止隐式舍入） | `round(price * rate, HalfEven)` |
| `0 <= i < n` / `a == b == c` | 拒绝（`G-FIX-2`，比较符非结合） | `0 <= i && i < n` |
| `@derive(Debug)` / `/* 注释 */` | 拒绝（`E-SYN-NO-AT-ATTR` / `E-LEX-NO-BLOCK-COMMENT`） | 零 `@` 属性；仅用 `//` 行注释 |

## 2. 存量系统渐进迁移四步法（Strangler Fig 零重写路径）

依据 [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) §4.2，Gift **明确否决黑盒全自动源码转译**——存量源码隐含未声明并发假设与隐式副作用，机械转译只会制造空洞契约（证明伪升）。存量演进统一采用**绞杀者边界（Strangler Fig）四步法**，按高风险业务切片渐进替换（核心实现见 [`p1_interop_lifter_shadow.rs`](https://github.com/sec-platform/gift/blob/0c76c5d9ed936102d1040ff886584a94343d1bb4/crates/gift-v1-frontend/src/codegen/lifter/interop_lifter_shadow.rs)）：

```text
[存量 Rust / SQL / OpenAPI / Protobuf]
  -> 第 1 步: giftc lift --from <rust|sql|openapi|proto>  (反升 type/port 骨架 + decide("...") 空洞)
  -> 第 2 步: 填充 Zone A 状态机与 always/keep/never 不变量 (giftc check --deep / dst / audit --strict)
  -> 第 3 步: 线上影子双跑 GFTREC01 Shadow Diff            (零结构差异签发 CutoverCertificate)
  -> 第 4 步: giftc build / multitarget / bindgen          (Rust 2024 Crate | C11 .h | Wasm WIT)
```

### 2.1 第 1 步：`giftc lift --from <rust|sql|openapi|proto>` 反升骨架与 `decide(...)` 洞

Lifter 仅从机器可读的外部契约确定性提取 `type`、`port` 与显式意图空洞 `decide("...")`，绝不凭空捏造不变量：

```bash
giftc lift --from rust    legacy/src/orders.rs      --module orders_core -o src/orders_core.gift
giftc lift --from sql     legacy/schema/ledger.sql  --module ledger_core -o src/ledger_core.gift
giftc lift --from openapi legacy/api/openapi.json   --module api_core    -o src/api_core.gift
giftc lift --from proto   legacy/proto/pay.proto    --module pay_core    -o src/pay_core.gift
```

- **浮点强制升维**：`f32`/`f64`/`FLOAT`/`DOUBLE`/`number` 一律反升为 `Decimal` 并发射 `W-LIFT-FLOAT-TO-DECIMAL`，要求显式确认精度与舍入模式。
- **敏感字段自动标密**：默认开启 `wrap_sensitive_as_secret`，命中 `password`/`secret`/`token`/`api_key`/`ssn`/`card_number` 等规则的字段自动包裹为 `Secret<T>`。
- **显式意图空洞**：自动生成 `port Legacy<Name>Port` 与 `decide("...")` 过渡函数；未闭合空洞在生产前会被 Wall 2 零 `TrustHole` 门禁拦截。

以存量 Rust 结构体 `pub struct EscrowOrder { pub order_id: i64, pub buyer_balance: f64, pub seller_balance: f64, pub api_token: String }` 为例，`giftc lift --from rust` 产出如下初始骨架：

```gift
// Warning: W-LIFT-FLOAT-TO-DECIMAL: buyer_balance / seller_balance lifted from f64 to Decimal
type EscrowOrder(order_id: Int, buyer_balance: Decimal, seller_balance: Decimal, api_token: Secret<Text>)

port LegacyEscrowOrderPort {
  fn import_escrow_order(raw: EscrowOrder) -> EscrowOrder
}

fn lift_escrow_order(input: EscrowOrder) -> EscrowOrder {
  decide("Verify invariants and transition logic for EscrowOrder")
}
```

### 2.2 第 2 步：逐个填充核心状态机与不变量（Zone A）

逐一消除 `decide("...")` 空洞，补全名义量纲 `unit`、前置 `check ... else .Variant` 守卫以及单态/双态不变量（`always`、`keep`、`never`）：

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

每闭合一个切片，按序运行本地门禁（命令详见 [`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)）：

```bash
giftc check src/orders_core.gift --deep    # 6 阶段静态深检（效应边界、确定性、栈红线、穷尽性与守恒）
giftc dst   src/orders_core.gift           # Wall 2 静态形式化证明 + 5,000 步 SplitMix64 确定性仿真
giftc audit src/orders_core.gift --strict  # 10,000 bps Rust 2024 代码质量与证明擦除审计
```

### 2.3 第 3 步：线上影子双跑比对（`GFTREC01` Shadow Diff）与切流凭证签发

切换生产写流量前，将线上真实请求的只读副本同步镜像至新 Gift 模块，双方各输出规范化 **`GFTREC01` 录制流**（线格式见 [`wire_formats.schema.json`](../spec/ref/wire_formats.schema.json) 与 [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) §3.4），由 `compare_shadow_streams` 校验：

1. **确定性流对齐**：按 `(stream_id, sequence)` 索引至有序 `BTreeMap`，逐条核对魔数 `GFTREC01`、`operation` 与键值 `payload`。
2. **比对前强制脱敏**：`secret_fields` 与 `global_redacted_fields` 中的字段在哈希与差异报告前统一替换为 `<REDACTED:SECRET:sha256:<hex>>`，在不暴露明文的前提下验证两端一致性。
3. **7 类结构差异精确归因**：检出 `InvalidMagic`（报 `E-SHADOW-INVALID-MAGIC`）或 `MissingInGift`、`UnexpectedInGift`、`OperationMismatch`、`MissingField`、`ExtraField`、`FieldValueMismatch`（报 `E-SHADOW-NONZERO-DIVERGENCE`）即阻断切流；旧系统浮点舍入导致的 1 分钱漂移往往在此暴露。
4. **最小反例复现**：任意差异轨迹可直接输入本地仿真引擎执行时间旅行重放与 `ddmin` 缩例，沉淀为永久回归用例。
5. **切流凭证唯一签发条件**：**当且仅当 `divergences.is_empty()` 且 `matched_records > 0`** 时签发 `CutoverCertificate`（含双方流与凭证 SHA-256 摘要），作为 1% → 10% → 50% → 100% 灰度放量的准入凭证。

### 2.4 第 4 步：`giftc build` 输出 Rust 2024 Crate / C `.h` / Wasm WIT 接入原系统

```bash
giftc build       --workspace gift.toml --out gift_out/         # 自包含 #![forbid(unsafe_code)] Rust 2024 Crate
giftc multitarget src/orders_core.gift  --out gift_multitarget/ # wasm32-wasip2 WIT / #![no_std] / OpenAPI / Proto / SDK
giftc bindgen     src/orders_core.gift  --out gift_sdk/         # Zone C HostAdapter 与跨语言 SDK 绑定
```

| 原系统技术栈 | 推荐接入产物 | 接入机制与安全边界 |
| :--- | :--- | :--- |
| **Rust 存量服务** | `#![forbid(unsafe_code)]` Rust 2024 Crate | 直接作为工作区成员或本地路径依赖接入；Zone A 暴露零堆、经 Wall 2 证明擦除的原生方法，零 FFI 开销。 |
| **Go / Python / C / C++** | C11 `.h` + 静态/动态库 + 零展开防火墙垫片 | 单一 `AbiExportSchema` 生成 C11 `.h` 与 `extern "C"` 垫片；Go 经 `cgo`、Python 经 `cffi`/`ctypes` 调用，`catch_unwind` 杜绝跨 FFI 栈展开 UB。 |
| **TS / Node / 浏览器 / 边缘** | 版本化 Wasm Component WIT + `< 16 KiB` Wasm 校验器 | 经 Wasmtime 或标准 Wasm Component 绑定调用，前后端 100% 同源校验（参见 [`SPEC-M6`](../spec/M6_UI_CLIENT_BOUNDARY_PASS5.md)）。 |

**跨语言边界两项硬门禁**：
- **零展开 Panic 防火墙（`FfiErrorCode`）**：所有 C-ABI 与 WIT 出口均包裹 `catch_unwind`，销毁内部 panic 载荷并折叠为 `#[repr(i32)]` 错误码：`0=Ok`、`1=PanicContained`、`2=InvalidArgument`、`3=NullPointer`、`4=BufferTooSmall`、`5=AbiVersionMismatch`、`6=InternalFault`。
- **单调加性 ABI 演进（`E-ABI-BREAKING-CHANGE`）**：发版前运行 `verify_monotonic_abi_evolution`，同一主版本下禁止删除记录、删改或重排既有字段与类型、修改变体标签或函数签名，违例即阻断发布。

### 2.5 仓库级四步自动化提升与上游同步闭环（`lift-repo` → `holes-triage` → `compare-repo` → `sync-upstream`）

针对多语言整仓（Rust / Go / TypeScript / Python / C/C++）渐进迁移，工具链提供四条确定性 CLI 子命令，均通过 `--json` 输出规范 `gift.cli.envelope.v1` 信封、采用整数基点（`0..=10000`，零浮点运算）并经 `BTreeMap`/`BTreeSet` 确定性序列化：

```text
lift-repo -> holes-triage -> compare-repo -> sync-upstream
```

#### 1. 三区静态扫描与初始反升（`giftc lift-repo`）

`giftc lift-repo` 在**零外部代码执行**（严禁运行 `build.rs`、过程宏、`setup.py`、`postinstall` 或外部编译器）前提下离线扫描目标仓库，将文件划分为三区并计算自底向上拓扑迁移序 `migration_order`，向 `--out` 发射 Zone A/B `.gift` 骨架：

- **`ZoneAPureCore`**：无 I/O 与 FFI/`unsafe` 信号的纯计算逻辑（最高提升就绪度）。
- **`ZoneBIoPort`**：含网络、文件系统、时钟、数据库、HTTP 或异步 I/O 信号的模块（提升为类型化 `port` 契约）。
- **`ZoneCFfiFirewall`**：含 `unsafe`、`extern "C"`、裸指针、`asm!`、`cgo`、`ctypes` 或手工堆分配的模块（隔离在 Zone C FFI 防火墙外，不强行提升至 Zone A/B）。

```bash
giftc lift-repo ./legacy_payments --out ./lifted_gift --json
```

```json
{
  "schema": "gift.cli.envelope.v1",
  "ok": true,
  "command": "lift-repo",
  "data": {
    "root_label": "./legacy_payments",
    "total_files": 3,
    "total_loc": 284,
    "zone_a_files": 1,
    "zone_b_files": 1,
    "zone_c_files": 1,
    "lang_counts": { "C/C++": 1, "Go": 1, "Rust": 1 },
    "units": [
      {
        "rel_path": "core/fee_calc.rs",
        "lang": "Rust",
        "zone": "ZoneAPureCore",
        "loc": 92,
        "fn_count": 4,
        "io_signals": [],
        "unsafe_or_ffi_signals": [],
        "imports": [],
        "readiness_score_bps": 10000
      },
      {
        "rel_path": "gateway/settlement.go",
        "lang": "Go",
        "zone": "ZoneBIoPort",
        "loc": 118,
        "fn_count": 5,
        "io_signals": ["net/http", "database/sql"],
        "unsafe_or_ffi_signals": [],
        "imports": ["core/fee_calc"],
        "readiness_score_bps": 6750
      },
      {
        "rel_path": "native/hmac_ffi.c",
        "lang": "Cpp",
        "zone": "ZoneCFfiFirewall",
        "loc": 74,
        "fn_count": 2,
        "io_signals": [],
        "unsafe_or_ffi_signals": ["extern \"C\"", "malloc"],
        "imports": [],
        "readiness_score_bps": 2000
      }
    ],
    "migration_order": ["core/fee_calc.rs", "gateway/settlement.go", "native/hmac_ffi.c"]
  },
  "diagnostics": []
}
```

退出码：`0`（扫描与写出成功）；`1`（扫描失败、非法相对路径、符号链接拒绝或 I/O 错误：`E-LIFT-REPO-SCAN` / `E-LIFT-REPO-PATH` / `E-IO-*`）；`2`（参数缺失或未知标志：`E-LIFT-REPO-ARGS`）。

#### 2. 确定性空洞分诊排序（`giftc holes-triage`）

提升器遵循**零静默丢弃（Zero Silent Drop）**：凡遇到超出可判定子集的语法或语义，一律发射带内容寻址 `HoleId`（`H-<32-hex>`，对 `(rel_path, symbol_name, normalized_subtree, ordinal)` 执行域分离 SHA-256，行号变动与注释修改不破坏 ID）的 `decide("LIFT-HOLE ...")`。`giftc holes-triage` 采用纯整数优先级公式对大批量空洞排序：

```text
priority_score = tier_base_score
               + min(call_graph_fan_in, 100_000) * 1_000
               + min(dynamic_coverage_heat, 100_000) * 100
```

其中 `Tier0Critical = 3_000_000_000`，`Tier1ControlFlow = 2_000_000_000`，`Tier2Diagnostic = 1_000_000_000`。

```bash
giftc holes-triage holes.json --top 10 --json
```

示例输入（`holes.json`）与典型输出：

```json
{
  "holes": [
    {
      "hole_id": "H-4b9a1f0e8c2d7a6b3e1f90c4d5a2b8e1",
      "rel_path": "core/fee_calc.rs",
      "symbol": "compute_tiered_fee",
      "risk_tier": "Tier0Critical",
      "call_graph_fan_in": 48,
      "dynamic_coverage_heat": 9200,
      "summary": "Unbounded integer multiplication requires checked_mul invariant"
    },
    {
      "hole_id": "H-9d2e7c1a5b8f0e3d6a4c2b9f1e7d3a50",
      "rel_path": "gateway/settlement.go",
      "symbol": "retry_dispatch",
      "risk_tier": "Tier1ControlFlow",
      "call_graph_fan_in": 12,
      "dynamic_coverage_heat": 3400,
      "summary": "defer/recover control flow requires explicit Outcome<T, E> mapping"
    }
  ]
}
```

```json
{
  "schema": "gift.cli.envelope.v1",
  "ok": true,
  "command": "holes-triage",
  "data": [
    {
      "rank": 1,
      "priority_score": 3000968000,
      "hole_id": "H-4b9a1f0e8c2d7a6b3e1f90c4d5a2b8e1",
      "rel_path": "core/fee_calc.rs",
      "symbol": "compute_tiered_fee",
      "risk_tier": "Tier0Critical",
      "call_graph_fan_in": 48,
      "dynamic_coverage_heat": 9200,
      "summary": "Unbounded integer multiplication requires checked_mul invariant"
    },
    {
      "rank": 2,
      "priority_score": 2000352000,
      "hole_id": "H-9d2e7c1a5b8f0e3d6a4c2b9f1e7d3a50",
      "rel_path": "gateway/settlement.go",
      "symbol": "retry_dispatch",
      "risk_tier": "Tier1ControlFlow",
      "call_graph_fan_in": 12,
      "dynamic_coverage_heat": 3400,
      "summary": "defer/recover control flow requires explicit Outcome<T, E> mapping"
    }
  ],
  "diagnostics": []
}
```

退出码：`0`（排序成功）；`1`（读文件失败或非法 JSON：`E-IO-READ` / `E-HOLES-TRIAGE-JSON`）；`2`（缺少 `<holes_json>`、`--top 0` 或未知标志：`E-HOLES-TRIAGE-ARGS`）。

#### 3. 双轨差分影子验证（`giftc compare-repo`）

闭合高优先级空洞并编译为 Rust-0 后，对存量实现与 Gift/Rust-0 实现执行离线语料回放或影子流量对拍，每个用例互斥归类为：

1. **`ExactMatch`**：两者输出完全一致且无崩溃或静态拒绝。
2. **`StaticDefectCatch`**：存量实现发生 panic、溢出或状态损坏，而 Gift 静态拦截该缺陷，归入 7 类规范 `DefectCategory`（`IntegerOverflow`、`OutOfBoundsAccess`、`UnhandledStateTransition`、`NullOrNilDereference`、`NonDeterministicIteration`、`UnboundedResourceGrowth`、`UnsafeFfiBoundary`）。
3. **`BehavioralDivergence`**：无规范静态缺陷拦截解释的输出分歧（或 Gift 误拒合法输入）。任意分歧均置 `verdict_pass = false` 并以退出码 `1` 阻断。

```bash
giftc compare-repo shadow_corpus.json --json
```

```json
{
  "schema": "gift.cli.envelope.v1",
  "ok": true,
  "command": "compare-repo",
  "data": {
    "project_name": "legacy_payments",
    "total_cases": 2,
    "exact_match_cases": 1,
    "static_defect_catches": 1,
    "behavioral_divergences": 0,
    "equivalence_bps": 10000,
    "defects_by_category": { "IntegerOverflow": 1 },
    "metrics": {
      "legacy_loc": 284, "gift_loc": 142,
      "legacy_tokens": 1920, "gift_tokens": 1080,
      "legacy_branches": 36, "gift_branches": 18
    },
    "divergence_ids": [],
    "verdict_pass": true
  },
  "diagnostics": []
}
```

退出码：`0`（`verdict_pass == true`）；`1`（存在未解释分歧 `E-COMPARE-REPO-DIVERGENCE` 或输入/JSON 错误 `E-COMPARE-REPO-JSON`）；`2`（参数错误 `E-COMPARE-REPO-ARGS`）。

#### 4. 三路语义上游同步（`giftc sync-upstream`）

绞杀者迁移期间上游仓库仍在演进，`giftc sync-upstream` 基于 `gift-lift.lock.json`（`schema: "gift-lift-lock-v1"`）执行确定性符号级三路合并：

| 符号状态 | `MergeAction` | 合并行为 |
| :--- | :--- | :--- |
| 上游未变 | `KeepHuman` | 保留人工 `.gift` 修订与已闭合的 `HoleId` |
| 上游变更、人工未改 | `FastForwardUpstream` | 将锁文件快进至最新反升上游哈希 |
| 上游变更**且**人工已改 | `ConflictPendingReview`（`E-SYNC-CONFLICT`） | **仅降级冲突符号**，保留基线锁条目待人工审定，退出码 `1` |
| 上游已删除 | `ArchiveDeleted` | 从活跃锁文件移除并累加 `archived_deleted_count` |

```bash
giftc sync-upstream sync_manifest.json --out-lock ./gift-lift.lock.json --json
```

退出码：`0`（无冲突干净合并，`conflict_count == 0`）；`1`（命中 `ConflictPendingReview` / `E-SYNC-CONFLICT`、符号链接拒绝 `E-SYNC-UPSTREAM-PATH` 或 I/O/JSON 错误）；`2`（参数缺失或未知标志 `E-SYNC-UPSTREAM-ARGS`）。

## 3. 明确适用边界：何时迁入 Gift，何时保留既有技术栈

Gift 旨在承接**需要静态不变量、确定性重放与严格边界隔离的核心业务与控制面**，而非取代所有通用语言（详见 [`GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md`](./GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md) §2 与 [`DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md`](./DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md)）。

### 3.1 建议采用或迁入 Gift 的场景

- **资金、清结算、计费与库存账本（Zone A）**：需要零浮点误差（`Decimal` + `unit` + 显式 `round`）、双分录守恒（`keep ... == old(...)`）与四态 `Outcome` 防双花对账。
- **核心订单、审批与分布式 Saga 状态机（Zone A/B）**：状态跃迁复杂、需编译期穷尽匹配与 `GFTREC01` 时间旅行确定性回放。
- **权限、风控、合规与 AI Agent 策略闸门（Zone A/B）**：需编译期隔离 `Untrusted<T>` 与 `Secret<T>`，并对步数、超时与预算施加硬上界。
- **嵌入式与硬实时控制律（Zone A `#![no_std]`）**：要求零堆、`#![forbid(unsafe_code)]`、静态栈帧 $\le 16\ \text{KiB}$ 与物理量纲检错。
- **跨端同源校验核与二进制线协议解析**：单源编写并同步分发 Rust 2024 Crate、C `.h` 与 `< 16 KiB` Wasm WIT，消除多端规则漂移。

### 3.2 建议保留既有语言与生态的场景

| 场景类别 | 建议保留的技术栈 | 原因与协作方式 |
| :--- | :--- | :--- |
| **一次性运维脚本、临时清洗与探索原型** | **Python / Shell** | 诉求是分钟级动态试错与 REPL；待原型沉淀为长期核心策略后，再按第 2 节四步法迁入 Gift。 |
| **机器学习训练、张量计算与科学数值求解** | **Python（PyTorch/JAX/NumPy）+ CUDA** | 依赖 GPU 稠密浮点矩阵与科研生态；Gift 仅承担前置脱污、预算控制与后置策略闸门（经 Zone C `port`）。 |
| **裸机中断、页表、DMA、手写 SIMD 与无锁原语** | **`unsafe` Rust / C / Zig / 汇编** | 依赖硬件寄存器与裸指针语义；收敛为极小 Zone C 适配器，经 `port` 与 `HostAdapterContract` 接入。 |
| **Web DOM/CSS、移动端原生 UI 与 GPU 着色器** | **TS（React/Vue）/ SwiftUI / Kotlin / WGSL** | 渲染管线高度异构；保留原生 UI，仅引入 Gift 产出的 `< 16 KiB` Wasm 校验器共享业务契约。 |
| **高阶数学定理证明与复杂非线性元理论** | **Lean 4** | 受停机问题与 `QF_NIA` 不可判定性限制，高阶交互式证明通过 `by Path` 证据槽外包至 Lean 4 核验。 |

### 3.3 团队选型快速决策矩阵

| 待评审模块特征 | 是否迁入 Gift | 推荐落点与接入方式 |
| :--- | :---: | :--- |
| 单次逻辑错误即导致资金损失、越权或不可逆数据损坏 | **是（高优先）** | 迁入 Gift Zone A，补全 `always`/`keep`/`never` + `GFTREC01` 影子双跑 |
| 多语言服务重复维护同一套校验/状态机且频繁漂移 | **是** | 抽离至单一 Gift 核心，经 `giftc multitarget` 同步分发 Rust/C/WIT |
| 跨服务超时必须严格区分“确定失败”与“状态未知” | **是** | 迁入 Gift Zone B，使用 `within` + 四态 `Outcome<T, E>` 阻断盲目重试 |
| 仅做 CRUD 转发、简单页面渲染或一次性脚本 | **否** | 保持原 Go/TS/Python 实现，通过 HTTP/gRPC/WIT 调用 Gift 核心 |
| 需直接操作内核态、裸指针内存池或 GPU 核函数 | **否** | 保持手写 `unsafe` Rust/C/CUDA，作为 Zone C 适配器挂载于 `port` 之下 |

### 3.4 `v0.1.0` 语义提升器诚实边界、五语言硬边界与不可信仓库安全契约

依据 [`SEMANTIC_LIFTER_BOUNDARY_SPEC.md`](../spec/SEMANTIC_LIFTER_BOUNDARY_SPEC.md)，Gift 对 `v0.1.0` 语义提升的能力范围作如下诚实声明：

1. **`v0.1.0` 原型范围与后续生产前端**：当前扫描器与提升器（`p1_repo_lifter_scanner.rs`、`p1_ast_semantic_lifter.rs`）属于**零外部依赖、`#![forbid(unsafe_code)]` 的 Tier 1 词法/结构原型**，不执行预处理器宏展开、全量静态类型推导、Trait/接口解析、跨翻译单元符号绑定、指针别名分析或 SSA 重建。后续生产前端将复用成熟编译器生态（Rust `syn` + `ra_ap_hir`、C/C++ `libclang`、Go `go/types` + `go/ssa`、TypeScript `oxc` + `tsc`、Python `ruff` + `pyright`）。
2. **四级能力边界与反证明伪升矩阵**：

| 等级 | 覆盖范围 | 产出物 | 证据上限 | 发布门禁规则 |
| :--- | :--- | :--- | :---: | :--- |
| **Tier 0** | 纯确定性值子集（无 `unsafe`、有界循环、可判定算术） | 0 空洞完整 `.gift` | `Proven` | 必须通过 `giftc check` + Wall 2（`GFC1` + `rust0_ast_verifier`） |
| **Tier 1** | 含隐式不变量或 I/O 的常规业务/系统代码 | `.gift` 骨架 + 显式 `decide("LIFT-HOLE ...")` | `UnverifiedHole`（`Draft`） | 阻断发布，直至空洞闭合并通过验证 |
| **Tier 2** | 经双轨影子执行（`compare-repo`）验证的已闭合空洞 | 已闭合 `.gift` + 影子评分卡 | `Dst` | **严禁**仅凭有限影子语料伪升为 `Proven` |
| **Tier 3** | `asm!`、自定义分配器、依赖 UB 的 C/C++、`cgo`/`ctypes`/`eval`/MMIO | 薄宿主实现 + Gift `port` + `FfiErrorCode` 防火墙 | `Trust`（`Guarded`） | 永久隔离于 Zone C 并登记入 TCB 审计台账 |

3. **五语言硬边界（不可无损自动提升构造）**：

| 语言 | 无法无损自动提升的语言构造 | 默认落点 |
| :--- | :--- | :--- |
| **Rust** | 未展开 `macro_rules!`/`proc-macro`、`unsafe`、裸指针、`Pin`/`UnsafeCell`、原子 `Ordering`、HRTB、`GlobalAlloc`、`asm!`、`extern "C"` | 宏/复杂 Trait → `decide()` 洞；`unsafe`/`asm!`/FFI → **Zone C** |
| **Go** | 隐式 `goroutine`/`channel` 竞态、`any`/`reflect`、`unsafe.Pointer`/`uintptr`、`cgo`、`init()` 顺序、`defer`/`panic`/`recover` | 反射/非局部控制流 → `decide()` 洞；`unsafe`/`cgo` → **Zone C** |
| **TypeScript** | `any`、未检 `as unknown as T`、原型链变更、`Proxy`/`Reflect`、IEEE-754 `NaN`/`-0` 隐式强转、`eval`/`new Function`、N-API 插件 | `any`/动态派发 → `decide()` 洞；`eval`/N-API → **Zone C** |
| **Python** | 动态类型、猴子补丁、元类、`__getattr__` 钩子、`eval`/`exec`/`importlib`、C-API/`ctypes`/`cffi`、GIL 假设 | 缺失类型/动态派发 → `decide()` 洞；`eval`/C-API → **Zone C** |
| **C / C++** | 预处理器条件/Token 拼接、指针别名/类型双关、UB（有符号溢出、越界、未初始化读）、模板、异常、`setjmp`/`longjmp` | 纯确定性子集 → Tier 1；UB/指针算术/C-ABI → **Zone C** |

4. **不可信仓库安全契约**：
   - **零外部代码执行**：永不执行目标仓库的构建脚本、宏或钩子。
   - **路径穿越与符号链接防护**：拒绝含 `..`、`\`、NUL 字节或前导 `/` 的相对路径；校验输出路径严格位于规范化 `--out` 根目录内；通过 `symlink_metadata` 拒绝符号链接。
   - **失效封闭资源配额**：磁盘扫描器强制执行 `MAX_SCAN_DEPTH = 32`、`MAX_FILE_BYTES = 2 MiB`、`MAX_TOTAL_BYTES = 128 MiB`、`MAX_FILES = 10,000` 及 8 KiB NUL 字节二进制嗅探拦截。

## 4. 迁移上线前的六项核验门禁

存量切片进入生产切流前，发布流水线 **MUST** 逐项通过以下门禁：

1. **零未闭合空洞**：模块无残留 `decide("...")`，`giftc verify` 通过独立 Wall 2 核验（零 `TrustHole`）。
2. **零深检诊断**：`giftc check <entry.gift> --deep` 返回退出码 `0`（零 `@` 属性、零非法浮点、零越界栈帧）。
3. **零仿真反例**：`giftc dst <entry.gift>` 在至少 5,000 步故障注入下全部守恒与不变量通过。
4. **零影子结构差异**：`GFTREC01` 报告满足 `is_cutover_ready() == true`（`divergences.is_empty()` 且 `matched_records > 0`），并归档 `CutoverCertificate` SHA-256。
5. **零 ABI 破坏**：暴露 C `.h` 或 WIT 时，`verify_monotonic_abi_evolution` 零 `E-ABI-BREAKING-CHANGE` 违例且启用 `FfiErrorCode` 防火墙。
6. **零代码质量退化**：`giftc audit <entry.gift> --strict` 达到 `10,000 bps`，产物头部强制声明 `#![forbid(unsafe_code)]`。

## 5. 关联文档与规范索引

- **上手、闭环与端到端成品对照**：[`QUICKSTART_HUMAN_5MIN.md`](./QUICKSTART_HUMAN_5MIN.md) · [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](../spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md) · [`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](./FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md)
- **机读词法、上下文契约与文法**：[`tokens.json`](../spec/ref/tokens.json) · [`llms.txt`](../../llms.txt) · [`grammar.ebnf`](../spec/ref/grammar.ebnf) · [`wire_formats.schema.json`](../spec/ref/wire_formats.schema.json)
- **语言宪法、提升器边界与裁决**：[`00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md) · [`SEMANTIC_LIFTER_BOUNDARY_SPEC.md`](../spec/SEMANTIC_LIFTER_BOUNDARY_SPEC.md) · [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) · [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) · [`ADR-065`](../adr/ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md)
- **装配根、多目标构建与 CLI**：[`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) · [`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md) · [`analysis_and_interop.md`](../reference/cli/analysis_and_interop.md) · [`COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md`](../architecture/COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md)
- **意图边界与代码实现锚点**：[`GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md`](./GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md) · [`DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md`](./DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md) · [`p1_interop_lifter_shadow.rs`](https://github.com/sec-platform/gift/blob/0c76c5d9ed936102d1040ff886584a94343d1bb4/crates/gift-v1-frontend/src/codegen/lifter/interop_lifter_shadow.rs)
