---
doc_id: GUIDE-QUICKSTART-HUMAN-5MIN
title: Gift 5 分钟上手与渐进实战教程
diataxis_quadrant: tutorial
layer: Layer 1 (Authored Normative & Explanation)
status: active
date: 2026-11-27
---

# Gift 5 分钟上手与渐进实战教程

> **阅读预期**：本教程面向一线开发者，用 5 分钟跑通 Gift 的核心开发闭环——从安装工具链、量纲纯函数与 4 条日常命令，到 Zone A 可验证状态实体、Zone B 单一装配根与存量工程迁移，再到常驻 IDE LSP。所有 `.gift` 示例均严格遵循冻结的 P-1 22 词表层规范（[`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)）。

## 0. Step 0：安装或源码构建 `giftc 0.1.0`

在开始第一个 `.gift` 程序前，先通过以下任一方式在本地安装 `giftc 0.1.0` 命令行编译器：

```bash
# 方式 A：运行仓库根目录安装脚本（自动检测环境并安装 giftc）
./scripts/install.sh

# 方式 B：使用 Rust 2024 工具链从本仓库源码构建并安装
cargo install --path crates/gift-cli
```

安装完成后，运行版本与环境自检命令确认工具链就绪：

```bash
giftc --version
giftc doctor
```

## 1. 第 1 分钟：30 秒看懂 Gift 是什么

Gift 是一门**面向意图控制与静态证明的编程语言**：你只需要用极简语法写清核心业务规则、物理/货币量纲与必须成立的不变量，单主干编译器在编译期完成类型、效应、借用与不变量证明，并默认编译为**零开销、零 `unsafe`（`#![forbid(unsafe_code)]`）、零告警**的 Rust 2024 成品代码。

| 你在 `.gift` 源码中写什么 | 编译器默认替你做什么 |
| :--- | :--- |
| 货币与物理量纲（`unit`）、数据记录与和类型（`type`） | 生成 `#[repr(transparent)]` 零开销量纲新类型与 1 字节 `#[repr(u8)]` 枚举 |
| 不可变绑定（`bind`）、扁平前置守卫（`check ... else .Variant`） | 自动完成局部类型推导、MVS-2A 零拷贝借用（`&[T]`/`&str`）与冗余 `.clone()` 消除 |
| 状态实体与不变量（`type` / `always` / `keep` / `never`） | 3 层 SMT + 独立 Wall 2 核验后，将已证无溢出算术擦除为无分支 `wrapping_*` |
| 外部能力接口（`port`）与单一装配根（`gift.toml` `[bind]`） | 零 `async/await` 染色，按实际效应行自动生成最小特性的隐藏 `.gift-build/Cargo.toml` |

在开始写代码前，只需要记住 Gift 的三区心智模型：

- **Zone A（纯确定性核）**：零堆分配、零 I/O、静态证明不变量，默认编译为 `#![forbid(unsafe_code)]` Rust 2024（并可按需发射 `#![no_std]` 且静态栈 `<= 16 KiB` 的嵌入式核心）。
- **Zone B（业务编排层）**：通过 `port` 与外部数据库、HTTP、消息队列交互，所有跨边界调用统一返回四态 `Outcome<T, E>`（`Ok` / `Fail` / `Cancel` / `Halt`）。
- **Zone C（外部宿主与存量适配层）**：直接复用成熟 Rust 生态与存量系统，由 `catch_unwind` Panic 防火墙与污点校验隔离，绝不污染核心逻辑。

## 2. 第 2 分钟：第一个程序（量纲 + 纯函数 + `check ... else .Variant`）

在工作区新建 `src/pricing.gift`，体验 Gift 最常用的四件套：量纲声明（`unit`）、不可变绑定（`bind`）、扁平早退守卫（`check ... else .Variant`）与值流管道（`|>`）。

```gift
// src/pricing.gift
unit USD

type QuoteError = InvalidAmount | RateOutOfRange

type OrderQuote(
  subtotal: USD,
  fee: USD,
  net: USD,
)

fn calc_net_quote(amount: USD, fee_bps: Int) -> Result<OrderQuote, QuoteError> {
  check amount > 0 else .InvalidAmount
  check fee_bps >= 0 && fee_bps <= 10000 else .RateOutOfRange

  bind fee = (amount * fee_bps) / 10000
  bind net = amount - fee
  .Ok(OrderQuote(subtotal: amount, fee: fee, net: net))
}

fn is_positive(x: Int) -> Bool {
  x > 0
}

fn double_bps(x: Int) -> Int {
  x * 2
}

fn total_valid_bps(xs: List<Int>) -> Int {
  xs
    |> filter(is_positive)
    |> map(double_bps)
    |> sum
}

fn main() -> Int {
  bind sample = [15, -5, 25, 10]
  total_valid_bps(sample)
}
```

几点直观的语法约定：

- **零分号、零 `@` 注解、零块注释**：语句按确定性换行结束，注释统一使用 `//`。
- **零嵌套早退**：`check 条件 else .变体` 会根据当前函数的错误返回类型自动推导对应变体，把多层条件嵌套压平为直白的前置契约。
- **管道优先级在比较符之上**：`xs |> filter(is_positive) |> len > 0` 无需额外括号，直接按左结合数据流解析。

### 日常必用的 4 条 `giftc` 命令

写好源码后，日常开发 90% 的操作只围绕下面 4 条命令（完整子命令清单参见 [`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)）：

```bash
# 1. 静态检查词法、类型、效应、借用与不变量（CI 可加 --deep 或 --sarif）
giftc check src/pricing.gift

# 2. 编译为自包含、#![forbid(unsafe_code)] 的 Rust 2024 Cargo crate（默认输出到 gift_out/）
giftc build src/pricing.gift --out gift_out

# 3. 降级至 gift-vm 字节码并在默认燃料预算内直接运行 main()，输出单行结果
giftc run src/pricing.gift

# 4. 无损保留注释的规范格式化（CI 门禁使用 --check）
giftc fmt src/pricing.gift
```

> **提示**：需要确认 `giftc fmt` 是否已对齐规范时，运行 `giftc fmt src/pricing.gift --check`。

## 3. 第 3 分钟：Zone A 可验证状态实体（`type` + `always` / `keep` + `fn`）

在金融清结算、库存扣减或设备控制场景中，最怕“某个分支漏检导致余额变负或总额不守恒”。在 Gift 中，直接把状态不变量、双态守恒律与状态转移方法写进 Zone A 的 `type` 状态实体块，由编译器静态证明。

新建 `src/escrow.gift`：

```gift
// src/escrow.gift
unit USD

type ClearingError = InvalidAmount | InsufficientBuyerBalance

type EscrowClearing {
  buyer: USD = 10000
  seller: USD = 0

  always buyer >= 0 && seller >= 0
  keep buyer + seller == old(buyer) + old(seller)

  fn settle(amt: USD) -> Result<Bool, ClearingError> {
    check amt > 0 else .InvalidAmount
    check amt <= buyer else .InsufficientBuyerBalance

    buyer <- buyer - amt
    seller <- seller + amt
    .Ok(true)
  }
}
```

这里有四个一目了然的设计细节：

- **`always`**：声明单态不变量——无论构造还是任意状态转移后，买卖双方余额都必须非负。
- **`keep ... old(...)`**：声明双态守恒律——转移前后 `buyer + seller` 总额严格守恒。
- **`fn` 与 `check ... else .Variant`**：把合法转移的前提条件显式声明在方法入口，供证明器直接推导并在非法输入时返回精确错误变体。
- **`<-` 与 `=` 严格分离**：`=` 只用于初始化和不可变绑定，`<-` 专用于状态字段跃迁，代码评审时一眼就能定位全部状态突变点。

### 查看 Wall 2 证明擦除后的无分支 Rust 2024 产物

执行 `giftc build src/escrow.gift --out gift_out` 后，打开 `gift_out/src/lib.rs`，可以看到编译器默认发射的 Rust 2024 成品核心结构（完整对照参见 [`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](./FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md)）：

```rust
#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(transparent)]
pub struct USD(pub i64);

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ClearingError {
    InvalidAmount,
    InsufficientBuyerBalance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C, align(64))]
pub struct EscrowClearing {
    pub buyer: i64,
    pub seller: i64,
}

impl EscrowClearing {
    #[must_use]
    #[inline(always)]
    pub fn settle(&mut self, amt: i64) -> Result<bool, ClearingError> {
        if !(amt > 0) {
            return Err(ClearingError::InvalidAmount);
        }
        if !(amt <= self.buyer) {
            return Err(ClearingError::InsufficientBuyerBalance);
        }
        self.buyer = self.buyer.wrapping_sub(amt); // proof-erased by Wall 2
        self.seller = self.seller.wrapping_add(amt); // proof-erased by Wall 2
        Ok(true)
    }
}
```

关键观察点：

- **量纲零开销**：`USD` 编译为 `#[repr(transparent)]` 新类型，运行期与原始 `i64` 布局一致。
- **防伪共享对齐**：状态实体结构体自动获得 `#[repr(C, align(64))]` 64 字节缓存行对齐，热路径零堆分配。
- **证明驱动的无分支算术**：因为 `amt > 0`、`amt <= self.buyer` 与 `always`/`keep` 已被独立 Wall 2 核验器证明不可能下溢或越界，编译器将受检算术安全降级为无分支 `wrapping_sub` / `wrapping_add`；若缺少证明，编译器会失效封闭保留受检算术，绝不凭猜测擦除检查。

你可以用下面两条命令做双重验证：

```bash
# 审计 Rust 2024 产物是否满足 10,000 bps 8 项质量门禁与证明擦除率
giftc audit src/escrow.gift --strict

# 联合执行 Wall 2 静态证明 + 5,000 步确定性仿真（100 种子 x 50 步）
giftc dst src/escrow.gift --seeds 100 --steps 50
```

## 4. 第 4 分钟：Zone B 业务与单一装配根（`port` + `gift.toml` `[bind]`）

真实业务离不开数据库、HTTP 网关与日志观测。Gift 通过 **Zone B 抽象 `port` + `gift.toml` `[bind]` 单一装配根**，让核心业务逻辑完全不知道底层用的是哪个数据库驱动或 HTTP 客户端。

### 4.1 用 `port` 声明外部边界，并用四态 `Outcome` 诚实处理网络断连

新建 `src/settlement_service.gift`：

```gift
// src/settlement_service.gift
unit USD

type TransferReceipt(
  tx_id: Text,
  settled: USD,
)

type GatewayError = Declined | RateLimited

port LedgerStore {
  fn record_settlement(tx_id: Text, amt: USD) -> Outcome<TransferReceipt, GatewayError>
}

port AuditLog {
  fn write_event(event_id: Text, detail: Text) -> Outcome<Bool, GatewayError>
}

fn settle_order(
  store: LedgerStore,
  log: AuditLog,
  tx_id: Text,
  amt: USD,
) -> Outcome<TransferReceipt, GatewayError> within 3s {
  check amt > 0 else .Declined

  bind res = store.record_settlement(tx_id, amt)
  match res {
    .Ok(receipt) => {
      bind _ = log.write_event(tx_id, "settled")
      .Ok(receipt)
    },
    .Fail(err) => .Fail(err),
    .Cancel => .Cancel,
    .Halt => .Halt,
  }
}
```

为什么跨 `port` 和 `within 3s` 强制返回四态 `Outcome<T, E>` 而不是二态 `Result<T, E>`？

- `Ok(T)`：远端已确定提交成功。
- `Fail(E)`：远端明确拒绝且未生效，可按业务策略处理或重试。
- `Cancel`：协作取消已生效，进入清理路径。
- `Halt`：网络断连或超时截断，远端提交状态**未知**——静态类型层强制将其与 `Fail` 拆开，阻断盲目重试导致的重复扣款或双花，引导收敛到幂等对账探针。

### 4.2 用 `gift.toml` `[bind]` 统一装配基础设施

在项目根目录编写唯一的配置清单 `gift.toml`（规范详见 [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md)）：

```toml
[package]
name = "escrow_service"
version = "0.1.0"
edition = "2026"

[bind]
# 未显式声明的标准能力域自动继承 34 项 One-Best-Default 默认轮子
"std.db.sql"       = "sqlx-postgres"
"std.http.client"  = "reqwest-rustls"
"std.obs.tracing"  = "tracing-otel"
"port.LedgerStore" = "adapters/postgres_ledger_zone_c.gift"
```

这样装配带来三个直接好处：

1. **零手写双套清单**：底层 `.gift-build/Cargo.toml` 由编译器根据静态效应行单向自动生成，且所有外部依赖默认 `default-features = false` 按需裁剪（纯 Zone A 工程不会引入任何异步运行时或网络依赖）。
2. **编译期唯一性门禁**：同一 `port` 在同一目标档位下必须且只能有一条生效绑定，禁止第三方包私自孤儿覆写。
3. **离线可复现锁定**：所有 `[bind]` 映射、依赖版本与能力预算都以 BLAKE3 摘要钉扎到 `gift.lock`，无构建期任意代码执行。

### 4.3 用 `giftc lift` 从存量 Rust / SQL / OpenAPI 渐进迁入

如果团队已有存量系统，Gift **不做黑盒全自动反编译**，而是采用确定性的三步渐进迁移（绞杀者模式，参见 [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) §4.2）：

1. **先用 `port` 划出绞杀者边界**：把旧系统封装在 Zone C 适配器外侧，新核心在 Zone A/B 原生编写。
2. **用 `giftc lift` 提取确定性骨架**：从存量 Rust `struct`、SQL DDL、OpenAPI 3.1 JSON 或 Protobuf 定义提取 P-1 规范的 `type` 记录与 `port` 契约骨架（存量浮点数会自动升格为精确 `Decimal` 并输出审计提示，敏感字段可自动包裹 `Secret<T>`）。
3. **用 `decide("...")` 显式补全不变量**：无法从外部 Schema 机械推导的业务规则会落为类型化空洞 `decide("reason")`，由工程师逐步补全为 `always` / `keep` / `never` 不变式并通过 Wall 2 发布门禁。

```bash
# 示例：按架构规范从存量接口契约反升 Gift 骨架（支持 Rust struct / SQL DDL / OpenAPI / Protobuf）
giftc lift --from sql schema/orders.sql --out src/lifted_orders.gift
giftc lift --from openapi api/payments_openapi.json --out src/lifted_payments.gift
```

> **实现状态说明**：`giftc lift` 的核心反升引擎（`RustStruct` / `SqlDdl` / `OpenApiJson` / `Protobuf` 四路解析、浮点转精确 `Decimal` 与 `Secret<T>` 包裹）已落地于前端 `p1_interop_lifter_shadow` 模块；完整迁移对照与影子双跑切流步骤请参阅 [`ROSETTA_STONE_MIGRATION_GUIDE.md`](./ROSETTA_STONE_MIGRATION_GUIDE.md)。

## 5. 第 5 分钟：IDE 常驻 LSP 与下一步地图

### 5.1 接入常驻语言服务器（`giftc lsp`）

Gift 内置标准 JSON-RPC 2.0 / LSP 3.17 语言服务器，直接以 `stdio` 模式运行：

```bash
giftc lsp
```

将其配置到 VS Code、Neovim、Helix 或 Zed 的自定义 LSP 客户端后，日常编辑最直观的 3 项体验是：

- **精确类型驱动补全（`.` 与 `else .`）**：在记录、量纲或集合后键入 `.` 只列出合法字段与纯值组合子（如 `.rev()` / `.step()` / `.indexed()`）；在 `check 条件 else .` 后键入点号时，直接枚举当前函数返回错误和类型的全部合法变体，零无关候选噪音。
- **未闭合语法局部恢复**：得益于唯一的 `{ ... }` 块定界与零重载顶层关键字，正在编辑的半成品函数体不会破坏文件其余部分的跳转定义（Go to Definition）与类型悬停（Hover）。
- **函数体级 Early-Cutoff 与亚 50 ms 响应**：每个模块维护 `GFI1 v2` 四哈希指纹（`ast_hash` / `sig_hash` / `effect_hash` / `proof_hash`）。仅修改函数体内部逻辑时，后三项接口哈希不变，下游依赖模块重检数为 `0`；击键热路径仅运行无 SMT 的静态检查，耗时证明异步解耦在后台有界进程池中执行。

### 5.2 下一步学习地图

完成这 5 分钟体验后，你可以按当前角色和目标直接跳转到对应的专题文档：

| 如果你接下来想做…… | 推荐阅读 |
| :--- | :--- |
| 看更多 Gift 源码到零开销 Rust 2024 成品的逐行对照（清结算、订单状态机、流式管道） | [`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](./FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md) |
| 了解 10 大行业意图域的 22 词建模映射、8 类编译器自动推导合约与常驻 LSP 架构 | [`GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md`](./GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md) |
| 让 AI Coding Agent 零样本写出一次通过编译的 `.gift` 代码并规避常见陷阱 | [`AI_AGENT_ZERO_SHOT_COOKBOOK.md`](./AI_AGENT_ZERO_SHOT_COOKBOOK.md) |
| 从 Rust / Go / TypeScript / Python / Java 团队平滑迁移存量工程到 Gift | [`ROSETTA_STONE_MIGRATION_GUIDE.md`](./ROSETTA_STONE_MIGRATION_GUIDE.md) |
| 查阅全部 `giftc` 子命令的参数、JSON/SARIF 输出格式与退出码 | [`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md) |
| 查阅冻结 22 词表层、7 项否决的伪优雅陷阱与生态迁移硬边界 | [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) |

## 6. 知识图谱关联边

- `[leads_to]` -> [`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](./FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md)
- `[leads_to]` -> [`GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md`](./GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md)
- `[leads_to]` -> [`AI_AGENT_ZERO_SHOT_COOKBOOK.md`](./AI_AGENT_ZERO_SHOT_COOKBOOK.md)
- `[leads_to]` -> [`ROSETTA_STONE_MIGRATION_GUIDE.md`](./ROSETTA_STONE_MIGRATION_GUIDE.md)
- `[references]` -> [`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)
- `[references]` -> [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md)
- `[grounded_in]` -> [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)
