> **语言**: [English](../../../../domains/D05_ECOMMERCE_SUPPLY_CHAIN_AND_ENTERPRISE.md) | **简体中文**

# 行业域 D05：电子商务、供应链、物流、差旅预订、ERP 与双时态企业系统

> **规范性行业域架构规范** — 定义企业商务、履约、差旅预订与双时态 ERP 系统的互斥且联合完备（MECE）子域划分、三区制 Gift Core v1.0 原语映射、零关键字形式化压力测试、惯用代码蓝图、验证矩阵以及诚实残余风险边界。已与 [Clean Spec v1.0](../../../../../spec/README.md)、[架构总览](../../../../../ARCHITECTURE.md)、[信任边界](../../../../../TRUST_BOUNDARY.md)、[标准库清单](../../../../../std/MANIFEST.json) 及[验证与证明矩阵](../../../../concepts/VERIFICATION_AND_PROOF_MATRIX.md) 对齐。

## 1. 域范围与 MECE 子域划分

企业商务、物流、差旅预订与 ERP 工作负载面临同一结构性挑战：它们必须在不可靠网络与不断演变的民用历法之上，将稀缺的物理或契约容量（仓库 SKU、航班座位、酒店房晚、货运运力）与精确的货币结算及法定会计历史绑定起来。为消除重叠与盲区，行业域 D05 划分为六个 MECE 子域：

| 子域 | 核心职责 | 规范状态与守恒律 | 重点缓解的失效模式 |
| :--- | :--- | :--- | :--- |
| **D05.1 库存、座位与配额预留** | 在秒杀并发下以有界 TTL 预占（Hold）控制 SKU、航司/铁路座位、酒店房晚与 API/伙伴配额的稀缺性。 | `available + held + committed == total_stock`；线性恰好一次 `HoldLease<Q>`；CALM 分片守恒 `sum(escrow_i) + central == available`。 | 超卖/超订、僵尸预占泄漏、重复提交、负库存、跨区脑裂超卖。 |
| **D05.2 双时态企业数据** | 面向追溯税率、薪资调整、合同定价、账单重述与监管审计的双轴历史真相（`valid_time` × `transaction_time`）。 | 只增不减的 `tx_time` 单调性；任一 `tx_at` 下按实体非重叠半开区间 `[valid_from, valid_to)` 划分；无损更正谱系。 | 破坏性覆盖已审计历史、追溯重述损坏、时点查询歧义。 |
| **D05.3 订单到收款（Order-to-Cash）与多仓履约 Saga** | 涵盖结账与支付授权、拆单分仓分配、承运商发运、妥投确认、退货及总账清算的端到端订单生命周期。 | 持久化 `PersistedCPS` 状态迁移；单调 `OutboxFence` 派发；`Outcome4` 恢复半格；账簿/网关/银行或 WMS/承运商三方对账。 | 重复扣款、部分失败导致孤儿运单、陈旧工作节点重复派发、财务暂记账未关闭。 |
| **D05.4 地理空间索引与物流路径** | 坐标表示、空间网格索引（H3/S2）、电子围栏进出校验、仓库到目的地距离/ETA 运动学以及车队运力边界。 | 定点 WGS84 微度/纳度；`U64` H3/S2 网格键；`std.unit` SI `Z^7` 量纲代数（`m`、`s`、`m*s^-1`、`kg`）。 | 单位混用导致的路径错误（公里对英里、磅对千克）、围栏检查中的浮点 NaN/漂移、非法 SLA 承诺。 |
| **D05.5 定价、税务与促销规则引擎** | 单价、阶梯折扣、优惠券/促销叠加、多法域 VAT/GST/销售税以及到岸关税的确定性计算。 | 精确 `std.decimal` 定标 `Decimal<S<=18>` 算术；显式舍入模式（`HalfEven`/`Floor`/`Trunc`）；`0 <= final_price <= base_price`；有界 $O(N)$ 分层求值。 | 二进制浮点分币漂移、组合爆炸 $O(N!)$ 叠券漏洞、负结账总额、非确定性税额舍入。 |
| **D05.6 全球化 i18n、l10n 与 CLDR** | 区域敏感字符串排序（UCA）、非公历民用历法投影、复数规则、地址格式化与 ISO-4217 多币种展示。 | 严格隔离规范性 Zone A 键/最小货币单位与 Zone C ICU4X/CLDR 展示视图；固定 `cldr_version` 与 `tzdb_epoch`。 | 区域敏感哈希/排序分歧破坏共识、币种精度混淆（JPY 0 位小数对 KWD 3 位小数对 USD 2 位小数）、UTF-8 切片损坏。 |

## 2. 向 Gift 核心原语的精确映射

全部六个子域均编译至 Gift 冻结的 **21 个关键字** LL(1) 表层语法（`17` 个全局关键字、`2` 个上下文关键字、`2` 个循环专用关键字），新增 **零个全局关键字**，且 **零 Wall 2 独立可信计算基（TCB）膨胀**（`gift-tcb-core`、`gift-verdict-mux`、`gift-verifier` 与 12 个 `tcb/gift-mk-*` 微内核共 `+0` SLOC）。复杂度严格沿着 Gift 的单向三区制（Zone A / B / C）隔离格（`Zone C -> Zone B -> Zone A`）划分：

| 层级 / 区域 | Gift 原语与 `std.*` 模块 | 行业域 D05 职责 | 硬性隔离与预算规则 |
| :--- | :--- | :--- | :--- |
| **Zone A**（`core_m0` 纯全函数核区） | 带 `#N` 线格式标签的 `type`、`unit`、`fn`、`always` / `keep` / `never`、`within GasBudget(N)`、线性 `q = 1` 值、`std.decimal`、`std.unit`、`std.bounded`、`std.outcome4`、`std.str`、`std.cbor`、`std.hash` | `HoldLease<Q>` 预占状态迁移；`Bitemporal<T>` 区间代数与追溯拆分算术；分层定价/税费/促销求值；WGS84 定点包围盒与 SI `Quantity` ETA/载重校验；4 类对账差异分类。 | 全终止性（良基秩、基于 `BoundedVec` 的有界 `for`）、默认 `never: CowClone`、零环境时钟、零 `port` 调用、零原生浮点数、`--strict` fail-closed `Proven` 证据。 |
| **Zone B**（`dist_m2` 托管工作流区） | `PersistedCPS`（要求 `Persisted(T) => Codec(T) && Send(T)`）、`std.cron`、`std.outbox`、`std.tx`、`std.reconcile`、`std.time`、`std.tz`、`std.events`、`std.observe`、`std.auth`、`std.map`、`std.vec`、CALM 托管计数器 | 订单到收款与多仓履约 Saga；由 `std.cron` 与单调 `Instant` 驱动的 TTL 预占过期清扫器；带 `OutboxFence` 的事务性收发件箱派发；可串行化 `TxScope` 持久化；三方总账/WMS 对账 Saga；CALM 本地托管扣减与法定人数再平衡；通过固定 `std.tz` 将民用时间解析为 UTC。 | 显式效应行（`by Eff`）、`within` 有限截止期限、`Outcome4` 恢复（`Fail` 可重试；`Cancel`/`Halt` 绝不自动重试）、禁止在截止期限中使用环境墙上时钟（`E-TIME-WALL-IN-DEADLINE`）、每次 CPS 让出点均检查 `Persisted` 能力（`E-CAP-NOT-PERSISTED`）。 |
| **Zone C**（`app_host` 外部与 FFI 端口区） | `port` 接口、`Untrusted<T>` 入口包装器、`Secret<T>` 脱敏、`std.http`、`std.sql`、`std.fs`、`std.csv`、`std.json`、`std.tls` | 外部 ERP（SAP/NetSuite/Oracle）、WMS、承运商 EDI/AS2、航司 GDS/NDC、支付网关、税率数据源、H3/S2 空间索引/VRP 求解器以及 ICU4X/CLDR 格式化适配器。 | 所有入站数据均以 `Untrusted<T>` 进入，必须通过模式与域策略校验后方可跨越至 Zone B/A；`Secret<T>` 凭据绝不跨越 `GFABI1` 或 `std.observe`；证据等级严格为 `Trust`。 |

### 零关键字与零 Wall 2 膨胀合规性

行业域 D05 中的每一项企业级抽象均由现有 Gift v1.0 原语代数构造而成，而非语言级特例：

1. **时态与双时态查询**：以纯 Zone A 记录类型（`Bitemporal<T>`、`CivilBoundary`）配合 `#N` 线格式标签与 `always`/`keep`/`never` 区间不变量实现。不引入 `temporal`、`as_of` 或 `valid_time` 关键字。
2. **TTL 租约与线性预占**：利用 MVS-2a 可变值语义内存模型的线性重数（`q = 1`）约束 `HoldLease` 令牌，配合 Zone B `std.cron` 过期调度与单调 `OutboxFence` 纪元实现。不引入 `lease` 或 `expire` 关键字。
3. **Saga 与补偿**：利用 `PersistedCPS` 状态机、`std.tx.TxScope`、`std.outbox.OutboxRecord` 与 `std.reconcile.SagaStep` 实现。不引入 `saga`、`compensate` 或 `async`/`await` 关键字。
4. **Wall 2 TCB 中立性**：所有 D05 义务均降级为线性整数算术（`QF_LIA`）、八边形精化域、SI 指数向量（`Z^7`）以及现有 Wall 2 门禁（`gift-tcb-core`、`gift-mk-src-za`、`gift-mk-memir`、`gift-mk-epoch-lens`）已验证的线性所有权检查。Wall 2 不新增任何领域特定规则。

## 3. 压力测试与零关键字缺口闭合

四项对抗性压力测试验证了电商、供应链、差旅与双时态 ERP 中最棘手的边界情况均可在 Gift 的 21 关键字表层与可判定 Zone A 验证边界内干净闭合。

### 3.1 `Bitemporal<T>` 记录代数

企业税务、薪资、保险与计费引擎无法原地修改历史记录：监管机构要求同时重现系统在过去某个申报日所认知的事实（`as_of(valid_at, tx_at)`）以及今日经更正后的真相（`as_of(valid_at, now_tx)`）。

**规范半开区间表示**：
每条双时态事实将满足 `Codec + Eq` 的载荷 `T` 包装在两个半开整数区间 `[valid_from, valid_to)` 与 `[tx_from, tx_to)` 中，并附带不可变的 `entity_id` 与 `superseding_tx_id`：

- **区间良构性**：`valid_from < valid_to` 且 `tx_from < tx_to`，开放末端区间以哨兵值 `open_end = 9223372036854775807`（`I64` 最大值）编码，而非可空边界，从而使全部区间谓词保持在线性整数算术（`QF_LIA`）内。
- **事务时间只增单调性**：已提交记录的 `valid_from`、`valid_to`、`tx_from` 与 `payload` 严格不可变。对既有记录唯一允许的状态迁移是在单个 `std.tx.TxScope` 内原子地关闭其事务窗口（`tx_to: open_end -> now_tx`），并同时插入 `tx_from == now_tx` 的替代记录。
- **时点确定性查找（`as_of`）**：对任意 `(valid_at, tx_at)`，当且仅当 `valid_from <= valid_at && valid_at < valid_to && tx_from <= tx_at && tx_at < tx_to` 时记录匹配。唯一性由非重叠不变量强制保证：对任意固定的 `entity_id` 与 `tx_at`，活跃的有效时间区间两两不相交（`r1.valid_to <= r2.valid_from || r2.valid_to <= r1.valid_from`）。
- **追溯更正代数（三路区间拆分）**：在事务时刻 `now_tx` 对与 `[corr_from, corr_to)` 重叠的活跃记录 `R`（`R.tx_to == open_end`）应用新载荷 `P_new` 的追溯更正时，关闭 `R`（`R.tx_to = now_tx`）并在 `tx_from = now_tx, tx_to = open_end` 下发射至多三条新记录：
  1. **左前缀**（若 `R.valid_from < corr_from`）：`[R.valid_from, corr_from)` 携带 `R.payload`。
  2. **更正核心**：`[max(R.valid_from, corr_from), min(R.valid_to, corr_to))` 携带 `P_new`。
  3. **右后缀**（若 `corr_to < R.valid_to`）：`[corr_to, R.valid_to)` 携带 `R.payload`。
- **追溯财务重述差额**：由于新旧载荷在 `tx_at = now_tx - 1` 与 `tx_at = now_tx` 下共存，薪资或税务重述凭证无需修改已关账会计期间即可确定性地计算出精确补偿差额分录（`delta = new_amount - old_amount`）。

### 3.2 `HoldLease<Q>` 守恒与 CALM 托管计数器

高并发预留系统（演唱会票务、航司座位图、秒杀库存）存在两类经典故障：并发下的超卖，以及客户端在预占后放弃结账导致的库存永久泄漏。

**Zone A 线性守恒代数**：
`InventoryBucket` 在以下不变量下追踪 `#1 available: I64`、`#2 held: I64`、`#3 committed: I64` 与 `#4 total_stock: I64`：

```text
available >= 0 && held >= 0 && committed >= 0 && available + held + committed == total_stock
```

每次预留均铸造一个线性（`q = 1`）`HoldLease` 值，携带 `lease_id`、`sku_id`、`qty > 0`、`expires_at_secs` 与 `fence_epoch`。MVS-2a 线性重数保证 `HoldLease` 不能被静默丢弃（`E-MEM-LINEAR-EARLY-EXIT`）、复制或在两条分支中被重复消费（`E-MEM-LINEAR-SPLIT-STATE`）。每条执行路径必须通过以下三条全函数 Zone A 迁移之一来核销该租约：

1. **`commit_hold(bucket, lease, now_secs)`**：要求 `now_secs < lease.expires_at_secs` 且 `bucket.held >= lease.qty`；迁移 `held -= qty`、`committed += qty`；保持 `available + held + committed == total_stock`。
2. **`release_hold(bucket, lease)`**：客户取消；迁移 `held -= qty`、`available += qty`；保持守恒。
3. **`expire_hold(bucket, lease, now_secs)`**：要求 `now_secs >= lease.expires_at_secs`；由 Zone B `std.cron` 清扫器或惰性读修复调用；迁移 `held -= qty`、`available += qty`；保持守恒。

**多区域 CALM 托管分片（分区下零超卖）**：
在每次“加入购物车”请求上执行全局同步共识会破坏延迟 SLA，并在广域网分区下停摆。由于在预分配本地子配额内的有界扣减相对于本地零下界具有单调性，Gift 在区域履约分片间采用 **CALM 托管计数器**：

- 中央库存将 `available` 划分为互不相交的区域托管额加未分配中央储备：`sum(escrow_i) + central_reserve == available`，且 `escrow_i >= 0`。
- 当 `qty <= escrow_i` 时，区域节点无需跨区协调即可在本地直接提供 `reserve_hold` 服务（CALM 无协调路径）。
- 当 `qty > escrow_i` 时，节点升级至 Zone B `PersistedCPS` 法定人数再平衡流程，向 `central_reserve` 申请补额（或通过带栅栏的 `OutboxRecord` 转移向对等分片借调）。
- 在网络分区期间，分片绝不可能超卖 `escrow_i`：全局总预占加提交严格保持 `<= total_stock`（CP 安全性），仅当某被隔离分片的本地托管额耗尽时暂时出现假阴性缺货。

### 3.3 无组合爆炸的确定性促销叠加

无约束的电商促销引擎往往允许以任意顺序应用 $N$ 张优惠券与规则的任意子集。搜索“最优”排列的复杂度为 $O(N!)$，会导致 CPU 拒绝服务、非确定性结账总额，以及百分比折扣与固定折扣不可预测交互时产生的意外负价格。

**分层代数闭包（$O(N)$ 全求值）**：
Gift 不新增规则引擎关键字，而是在 Zone A 中将促销编译为基于 `BoundedVec<PromoRule, MAX_PROMOS>` 的固定 4 层流水线，并受 `within GasBudget(N)` 保护：

1. **规范优先级分层（固定求值顺序）**：
   - `Stratum 0`：订单行直降（按最小货币单位直减或按基点百分比折减单价）。
   - `Stratum 1`：订单小计满减促销（例如满 100.00 省 15%）。
   - `Stratum 2`：运费与履约费折扣。
   - `Stratum 3`：折后计税（在 Strata 0–2 之后确定性地计算各法域税基）与积分/支付券抵扣。
2. **层内冲突消解（`StackMode`）**：
   - 每条 `PromoRule` 携带 `#1 rule_id: I64`、`#2 stratum: I64`、`#3 stack_mode: I64`（`0 = ExclusiveBest`、`1 = AdditiveBounded`）、`#4 priority: I64`、`#5 discount_bps: I64`（`0..=10000`）与 `#6 discount_minor: I64`（`>= 0`）。
   - 在每一层内，规则按规范全序 `(priority, rule_id)` 求值。
   - `ExclusiveBest` 规则通过单次线性扫描取 `max(discount_minor)` 竞争——绝不枚举排列组合。
   - `AdditiveBounded` 规则确定性地累加，直至显式上限 `stratum_cap_minor`（且 `max_total_bps <= 10000`）。
3. **精确舍入与非负不变量**：
   - 百分比折扣使用整数最小货币单位计算 `(eligible_minor * discount_bps) / 10000`（或使用带显式 `HalfEven`/`Floor` 舍入的 `std.decimal.Decimal`），消除浮点漂移。
   - 每次跨层迁移均强制执行 `keep non_neg_total: next_total >= 0` 与 `keep monotone_discount: next_total <= prev_total`。

### 3.4 民用时间与 UTC 双时态边界

企业 ERP 与差旅系统常将*物理时刻*（数据库事务提交的时刻）与*民用历法边界*（酒店入住开始、税率生效或劳工班次在当地法域结束的时刻）混为一谈。在数据摄取时将民用日期扁平化为 UTC 会在夏令时（DST）切换及立法变更时区时崩溃（例如某国在未来酒店预订或税务计划持久化之后取消夏令时）。

**严格双时钟表示（零新关键字）**：
Gift 使用 `std.time`（`Timestamp`、`CivilDate`）与 `std.tz`（`TzOffset`、`TzDatabasePort`）强制执行清晰分离：

- **`transaction_time` 始终为 UTC**：所有 `tx_from` / `tx_to` 均使用由数据库 LSN/纪元加栅栏的单调 UTC Unix 秒（`std.time.Timestamp`）。事务时间绝不依赖本地时区或夏令时。
- **`valid_time` 区分物理时刻与民用边界**：
  - 锚定物理时刻的事实（如秒杀 TTL 预占、外汇即期报价、承运商 GPS 打点）存储 UTC `unix_secs`。
  - 锚定民用历法的事实（如“当地纳税年度 2026-04-01 00:00:00 生效”、“酒店入住当地时间 2026-11-01 15:00”）存储 `CivilBoundary` 记录，包含 `CivilDate`、`local_sec_of_day`（`0..=86399`）、`zone_id`、固定的 `tzdb_epoch` 以及显式的 `DstPolicy`（`0 = RejectAmbiguous`、`1 = FirstOffset`、`2 = SecondOffset`、`3 = ShiftForwardOnGap`）。
- **确定性 DST 与立法漂移闭合**：
  - Zone B 严格通过固定至 `tzdb_epoch` 的 `TzDatabasePort.resolve_offset(zone_id, ...)` 将 `CivilBoundary` 解析为 UTC 时刻，并使用 `std.tz.tz_offset_new`（`[-43200, +50400]`）与 `std.tz.tz_local_to_utc`（`keep roundtrip_ok: utc + off.offset_secs == local_secs`）校验偏移量。
  - 在春季前跳空窗（如 `02:30` 不存在）或秋季回拨重叠（如 `01:30` 出现两次）期间，`DstPolicy` 强制执行显式确定性消解，而非依赖宿主机操作系统的静默 libc 行为。
  - 当新的 `tzdb_epoch` 发布时（立法时区变更），历史 `Bitemporal<T>` 记录完整保留其原始 `tzdb_epoch` 以供审计重现，同时由 Zone B `std.cron` 迁移作业重新投影未来民用边界并追加新的 `tx_from = now_tx` 版本。

## 4. 规范性惯用 Gift v1.0 代码蓝图

以下蓝图严格遵循 Gift Core v1.0 语法（冻结的 `21` 个关键字、`#N` 线格式标签、`always`/`keep`/`never`、`within`、`by`，零 `@`/`;`/`/* */`/`let`/`if`/`async`）。它展示了 Zone A 守恒、双时态区间拆分、分层促销叠加、SI 量纲交付 SLA 校验以及基于 Zone C 端口的 Zone B 持久化 Saga 编排。

```gift
//! Domain D05 Reference Blueprint: Inventory Hold Conservation, Bitemporal Tax Ledger,
//! Stratified Promotion Engine, SI Delivery SLA Check, and Durable Fulfillment Saga.
bind std.decimal.{Decimal}
bind std.outcome4.{Outcome4}
bind std.time.{CivilDate, Timestamp}
bind std.tz.{TzOffset, tz_local_to_utc}
bind std.unit.{Quantity, SiDim, dim_meter, dim_second, dim_div}
bind std.outbox.{OutboxFence, OutboxPort, OutboxRecord, claim_record}
bind std.cron.{CronPort}
bind std.reconcile.{LedgerTriplet, ReconcilePort, evaluate_triplet}

// ============================================================================
// ZONE A: Pure Total Domain Kernels (Proven Evidence, Zero Ambient I/O)
// ============================================================================

/// Open-ended sentinel for half-open bitemporal intervals [from, to).
bind open_end: I64 = 9223372036854775807

/// Conserved inventory bucket for a single SKU or seat class.
type InventoryBucket {
  #1 sku_id: I64
  #2 available: I64
  #3 held: I64
  #4 committed: I64
  #5 total_stock: I64
} by Eq, Codec

/// Linear hold lease token (multiplicity q = 1 enforced by MVS-2A).
type HoldLease {
  #1 lease_id: I64
  #2 sku_id: I64
  #3 qty: I64
  #4 expires_at_secs: I64
  #5 fence_epoch: I64
} by Eq, Codec

/// Result of reserving a bounded TTL hold without violating stock conservation.
type ReserveResult {
  #1 bucket: InventoryBucket
  #2 lease: HoldLease
} by Eq, Codec

/// Reserves `qty` units from `available` into `held`, minting a TTL-bounded HoldLease.
fn reserve_hold(
  b: InventoryBucket,
  lease_id: I64,
  qty: I64,
  now_secs: I64,
  ttl_secs: I64,
  fence_epoch: I64
) -> ReserveResult {
  always conserved_in: b.available + b.held + b.committed == b.total_stock
  always non_neg_stock: b.available >= 0 && b.held >= 0 && b.committed >= 0
  always pos_qty: qty > 0
  always has_stock: b.available >= qty
  always pos_ttl: ttl_secs > 0
  always pos_epoch: fence_epoch > 0
  never overbook: b.available - qty < 0

  bind next_bucket = InventoryBucket {
    sku_id: b.sku_id,
    available: b.available - qty,
    held: b.held + qty,
    committed: b.committed,
    total_stock: b.total_stock
  }
  bind lease = HoldLease {
    lease_id: lease_id,
    sku_id: b.sku_id,
    qty: qty,
    expires_at_secs: now_secs + ttl_secs,
    fence_epoch: fence_epoch
  }
  keep conserved_out:
    next_bucket.available + next_bucket.held + next_bucket.committed == next_bucket.total_stock
  keep strictly_future_expiry: lease.expires_at_secs > now_secs
  ReserveResult { bucket: next_bucket, lease: lease }
}

/// Consumes a valid, unexpired HoldLease and moves its quantity from `held` to `committed`.
fn commit_hold(b: InventoryBucket, lease: HoldLease, now_secs: I64) -> InventoryBucket {
  always conserved_in: b.available + b.held + b.committed == b.total_stock
  always matching_sku: b.sku_id == lease.sku_id
  always pos_qty: lease.qty > 0
  always held_covers_lease: b.held >= lease.qty
  always not_expired: now_secs < lease.expires_at_secs
  never negative_held: b.held - lease.qty < 0

  bind next = InventoryBucket {
    sku_id: b.sku_id,
    available: b.available,
    held: b.held - lease.qty,
    committed: b.committed + lease.qty,
    total_stock: b.total_stock
  }
  keep conserved_out: next.available + next.held + next.committed == next.total_stock
  next
}

/// Expires an overdue HoldLease, returning its quantity from `held` back to `available`.
fn expire_hold(b: InventoryBucket, lease: HoldLease, now_secs: I64) -> InventoryBucket {
  always conserved_in: b.available + b.held + b.committed == b.total_stock
  always matching_sku: b.sku_id == lease.sku_id
  always pos_qty: lease.qty > 0
  always held_covers_lease: b.held >= lease.qty
  always is_expired: now_secs >= lease.expires_at_secs
  never premature_expiry: now_secs < lease.expires_at_secs

  bind next = InventoryBucket {
    sku_id: b.sku_id,
    available: b.available + lease.qty,
    held: b.held - lease.qty,
    committed: b.committed,
    total_stock: b.total_stock
  }
  keep conserved_out: next.available + next.held + next.committed == next.total_stock
  next
}

/// Half-open bitemporal record [valid_from, valid_to) x [tx_from, tx_to) for audit-safe ERP data.
type Bitemporal<T> {
  #1 entity_id: I64
  #2 payload: T
  #3 valid_from: I64
  #4 valid_to: I64
  #5 tx_from: I64
  #6 tx_to: I64
  #7 superseding_tx_id: I64
} by Eq, Codec

/// Civil-time boundary pinned to an IANA timezone database epoch and DST policy.
/// dst_policy: 0 = RejectAmbiguous, 1 = FirstOffset, 2 = SecondOffset, 3 = ShiftForwardOnGap.
type CivilBoundary {
  #1 date: CivilDate
  #2 local_sec_of_day: I64
  #3 zone_id: I64
  #4 tzdb_epoch: I64
  #5 dst_policy: I64
} by Eq, Codec

/// Result of splitting an active bitemporal record under a retroactive correction window.
type BitemporalSplit<T> {
  #1 closed_original: Bitemporal<T>
  #2 left_prefix: Bitemporal<T>?
  #3 corrected_core: Bitemporal<T>
  #4 right_suffix: Bitemporal<T>?
} by Eq, Codec

/// Returns true iff `rec` is active at `(valid_at, tx_at)` under half-open semantics.
fn bitemporal_is_active<T>(rec: Bitemporal<T>, valid_at: I64, tx_at: I64) -> Bool {
  always valid_ordered: rec.valid_from < rec.valid_to
  always tx_ordered: rec.tx_from < rec.tx_to
  rec.valid_from <= valid_at
    && valid_at < rec.valid_to
    && rec.tx_from <= tx_at
    && tx_at < rec.tx_to
}

/// Applies a retroactive correction over [corr_from, corr_to) at transaction instant `now_tx`.
/// Preserves full audit history by closing `rec.tx_to = now_tx` and emitting up to 3 disjoint slices.
fn apply_retroactive_correction<T>(
  rec: Bitemporal<T>,
  corr_from: I64,
  corr_to: I64,
  new_payload: T,
  now_tx: I64,
  tx_id: I64
) -> BitemporalSplit<T> {
  always open_record: rec.tx_to == open_end
  always tx_monotonic: now_tx > rec.tx_from
  always valid_corr_window: corr_from < corr_to
  always overlaps_rec: corr_from < rec.valid_to && rec.valid_from < corr_to
  never mutate_closed_history: rec.tx_to != open_end

  bind closed = Bitemporal {
    entity_id: rec.entity_id,
    payload: rec.payload,
    valid_from: rec.valid_from,
    valid_to: rec.valid_to,
    tx_from: rec.tx_from,
    tx_to: now_tx,
    superseding_tx_id: tx_id
  }

  bind core_from = when corr_from > rec.valid_from { corr_from } else { rec.valid_from }
  bind core_to = when corr_to < rec.valid_to { corr_to } else { rec.valid_to }

  bind core = Bitemporal {
    entity_id: rec.entity_id,
    payload: new_payload,
    valid_from: core_from,
    valid_to: core_to,
    tx_from: now_tx,
    tx_to: open_end,
    superseding_tx_id: 0
  }

  bind left = when rec.valid_from < core_from {
    Some(Bitemporal {
      entity_id: rec.entity_id,
      payload: rec.payload,
      valid_from: rec.valid_from,
      valid_to: core_from,
      tx_from: now_tx,
      tx_to: open_end,
      superseding_tx_id: 0
    })
  } else {
    None
  }

  bind right = when core_to < rec.valid_to {
    Some(Bitemporal {
      entity_id: rec.entity_id,
      payload: rec.payload,
      valid_from: core_to,
      valid_to: rec.valid_to,
      tx_from: now_tx,
      tx_to: open_end,
      superseding_tx_id: 0
    })
  } else {
    None
  }

  keep closed_at_now: closed.tx_to == now_tx
  keep core_non_empty: core.valid_from < core.valid_to
  keep core_open: core.tx_to == open_end
  BitemporalSplit {
    closed_original: closed,
    left_prefix: left,
    corrected_core: core,
    right_suffix: right
  }
}

/// Deterministic stratified promotion rule (minor units + basis points, zero floats).
/// stack_mode: 0 = ExclusiveBest, 1 = AdditiveBounded.
type PromoRule {
  #1 rule_id: I64
  #2 stratum: I64
  #3 stack_mode: I64
  #4 discount_bps: I64
  #5 discount_minor: I64
} by Eq, Codec

/// Evaluates one promotion stratum in O(N) without combinatorial permutation search.
fn apply_promo_stratum(
  base_minor: I64,
  stratum_cap_minor: I64,
  rules: [PromoRule]
) -> I64 {
  always non_neg_base: base_minor >= 0
  always non_neg_cap: stratum_cap_minor >= 0
  always bounded_cap: stratum_cap_minor <= base_minor

  within GasBudget(256) {
    bind best_exclusive: I64 = 0
    bind sum_additive: I64 = 0
    for r in rules {
      always valid_bps: r.discount_bps >= 0 && r.discount_bps <= 10000
      always valid_flat: r.discount_minor >= 0
      bind pct_off = (base_minor * r.discount_bps) / 10000
      bind rule_off = pct_off + r.discount_minor
      when r.stack_mode == 0 {
        when rule_off > best_exclusive {
          best_exclusive = rule_off
        }
      } else {
        sum_additive = sum_additive + rule_off
      }
    }
    bind raw_off = when best_exclusive >= sum_additive { best_exclusive } else { sum_additive }
    bind capped_off = when raw_off > stratum_cap_minor { stratum_cap_minor } else { raw_off }
    bind final_minor = base_minor - capped_off
    keep non_neg_price: final_minor >= 0
    keep never_exceeds_base: final_minor <= base_minor
    final_minor
  }
}

/// Checks whether a delivery route satisfies maximum speed bounds using SI dimensional algebra.
fn is_route_speed_feasible(dist_m: Quantity, max_time_s: Quantity, max_speed_mps: I64) -> Bool {
  always is_distance: dist_m.dim == dim_meter()
  always is_duration: max_time_s.dim == dim_second()
  always non_neg_dist: dist_m.value >= 0
  always pos_time: max_time_s.value > 0
  always pos_limit: max_speed_mps > 0
  bind speed_dim: SiDim = dim_div(dist_m.dim, max_time_s.dim)
  keep velocity_dim_m: speed_dim.m == 1
  keep velocity_dim_s: speed_dim.s == 0 - 1
  dist_m.value <= max_speed_mps * max_time_s.value
}

// ============================================================================
// ZONE C BOUNDARY PORTS: External ERP, Carrier & Geo-Spatial Adapters
// ============================================================================

/// Untrusted external carrier dispatch acknowledgement entering from Zone C.
type CarrierAck {
  #1 tracking_id: I64
  #2 accepted_qty: I64
  #3 status_code: I64
} by Eq, Codec

port CarrierAdapterPort {
  fn tender_shipment(order_id: I64, idempotency_key: I64, qty: I64) -> Untrusted<CarrierAck>
}

// ============================================================================
// ZONE B: Durable Order-to-Cash Fulfillment Saga (PersistedCPS + Outbox + Cron)
// ============================================================================

type FulfillmentSagaState = {
  | #1 Reserved(I64)
  | #2 Dispatched(I64)
  | #3 Reconciled(I64)
  | #4 Compensated(I64)
} by Eq, Codec

/// Executes one fenced fulfillment dispatch step and validates the untrusted carrier response.
fn dispatch_fulfillment_step(
  order_id: I64,
  qty: I64,
  outbox_rec: OutboxRecord,
  fence: OutboxFence,
  outbox: OutboxPort,
  carrier: CarrierAdapterPort
) -> Outcome4 by OutboxPort, CarrierAdapterPort {
  always pos_order: order_id > 0
  always pos_qty: qty > 0

  bind claimed = claim_record(outbox_rec, fence)
  bind persisted = outbox.claim_dispatching(claimed.record_id, fence)
  when persisted.state != 1 {
    Outcome4.FAIL
  } else {
    within DurationMs(5000) {
      bind raw_ack = carrier.tender_shipment(order_id, persisted.idempotency_key, qty)
      match raw_ack.verify(|ack| ack.accepted_qty == qty && ack.status_code == 200) {
        Some(_) -> {
          bind delivered = outbox.mark_delivered(persisted.record_id, fence.worker_epoch)
          when delivered { Outcome4.OK } else { Outcome4.FAIL }
        }
        None -> Outcome4.FAIL
      }
    }
  }
}
```

## 5. 验证与不变量矩阵

Gift 严格区分 **Level 1 / T1** 抽象形式模型（Lean 4）、**Level 2 / T0** 独立制品验证与确定性仿真（`gift-verifier` `GFC3-v1`、线格式常量一致性、`UpqVm` 差分预言机、DST 模糊测试）以及 **Level 3 / T3** 规划中的机械式提取。行业域 D05 的不变量按证明层级诚实原则映射至上述层级，绝不夸大证明强度：

| 不变量 ID | 子域 | 形式性质 | Gift 强制构造 | 目标证据层级 | 失效模式 / 诊断码 | 验证与 DST 策略 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| `INV-D05-01` | D05.1 预留 | `available + held + committed == total_stock` 且全部非负 | Zone A `always` / `keep` / `never`（`QF_LIA`） | `L2`（`GFC3-v1` Gate 1 + VC 降级推进中） | `E-VER-CONTRACT-VIOLATION`（编译期反例见证） | 边界测试 `[0, 1, qty - 1, qty, qty + 1]`；基于 `by Prop` 的属性模糊测试。 |
| `INV-D05-02` | D05.1 预留 | 每个 `HoldLease` 恰好消费一次（无泄漏、无重复提交） | MVS-2a 线性重数（`q = 1`） | `L2`（`gift-mem` + `gift-mk-memir`） | `E-MEM-LINEAR-EARLY-EXIT`、`E-MEM-LINEAR-SPLIT-STATE` | 早退与分支丢弃的编译失败负向夹具。 |
| `INV-D05-03` | D05.1 预留 | 多区域托管守恒 `sum(escrow_i) + central == available` | Zone B CALM 托管 + 带栅栏再平衡 | `L1`（`Gift06`/`Gift42`）+ `L2`（`SimRuntime` DST） | 再平衡拒绝 -> `Outcome4.FAIL` | 1,000 种子分区/乱序 DST（`by Sim`）配合 `ddmin_dst` 最小化缩减。 |
| `INV-D05-04` | D05.2 双时态 | 半开区间良构性 `valid_from < valid_to`、`tx_from < tx_to` | Zone A `always` / `keep`（`QF_LIA`） | `L2`（Gate 1 + `UpqVm` 检查） | `E-VER-CONTRACT-VIOLATION` | `valid_from - 1`、`valid_from`、`valid_to - 1`、`valid_to` 邻接边界测试。 |
| `INV-D05-05` | D05.2 双时态 | `tx_time` 只增不可变；同一 `tx_at` 下 `valid_time` 切片互不相交 | Zone A `apply_retroactive_correction` + `std.tx.TxScope` | `L2`（Zone A 拆分契约 + Zone B 可串行化事务） | 修改已关闭历史触发 `E-VER-CONTRACT-VIOLATION` | 随机重叠追溯拆分序列的属性测试。 |
| `INV-D05-06` | D05.3 履约 | 单调发件箱派发栅栏（`fence.worker_epoch >= rec.fence_epoch`） | `std.outbox.claim_record` + `OutboxFence` | `L2`（Zone B 契约 + DST） | 陈旧工作节点被 fail-closed 拒绝（`Outcome4.FAIL`） | 僵尸工作节点延迟注入与崩溃恢复 `PersistedCPS` 重放。 |
| `INV-D05-07` | D05.3 履约 | 在 `tolerance_cents` 内的三方结算一致或类型化升级 | `std.reconcile.evaluate_triplet` + `SagaStep` | `L2`（Zone A 差异分类器 + Zone B Saga） | 未匹配差异路由至 `action_code in {1, 2, 3}` | 合成银行/网关/WMS 漂移数据流（T+3 冲正、重复扣款）。 |
| `INV-D05-08` | D05.4 地理空间 | SI 量纲一致性（`m / s == m*s^-1`，严禁 `m + kg`） | `std.unit.SiDim` / `Quantity` `always` 守卫 | `L2`（`QF_LIA` 指数相等） | `E-VER-CONTRACT-VIOLATION` | 量纲不匹配负向测试（`km + s`、`kg + m`）与包围盒边界用例。 |
| `INV-D05-09` | D05.5 定价 | `0 <= final_price <= base_price`；零二进制浮点漂移；有界 $O(N)$ gas | `std.decimal`、`within GasBudget(N)`、`keep` 边界 | `L2`（Zone A 线性算术 + gas 预算） | `E-VER-CONTRACT-VIOLATION`、gas 陷阱（`HALT`） | 极端叠券模糊测试（`discount_bps = 10000`、`MAX_PROMOS`）。 |
| `INV-D05-10` | D05.6 民用/CLDR | 合法 IANA 偏移量 `[-43200, +50400]` 及精确 `local - utc == offset` | `std.tz.tz_offset_new`、`tz_utc_to_local`、`tz_local_to_utc` | `L2`（Zone A/B 契约） | `E-VER-CONTRACT-VIOLATION`、`E-TIME-WALL-IN-DEADLINE` | DST 春季前跳空窗与秋季回拨重叠夹具；`tzdb_epoch` 升级重放。 |
| `INV-D05-11` | Zone C 边界 | 所有 ERP/承运商/CLDR/地理响应均以 `Untrusted<T>` 进入并通过 `verify()` | `Untrusted<T>` 污点门禁 + `port` 隔离 | `L1`（`Gift20`/`Gift21`）+ `L2`（类型检查 + 契约测试） | `E-ZONE-BOUNDARY`、`HostFailure::ContractDrift` | 混沌契约注入（未知枚举、币种精度翻转、截断）。 |
| `INV-D05-12` | 横切面 | 跨越 Zone C -> Zone B -> Zone A 零证明洗白（`Proven > Dst > Trust`） | 证据下确界格（`ev(A o B) = min(ev(A), ev(B))`） | `L1`（`Gift61`）+ `L2`（`gift-tcb-core`） | `E-VER-LAUNDER`、`E-GFC3-MISSING-ANTI-TAUT` | `--strict` 构建下对篡改 `GFC3-v1` 与 `decide` 空洞的红队拒绝测试。 |

## 6. 诚实残余风险边界

形式化验证证明代码与其数学模型之间的一致性（`code |= spec`）；它无法凌驾于物理规律、外部组织边界或可计算性极限之上。行业域 D05 依据 Gift 基本定律（`Law 1`–`Law 5`）与诚实边界（`HB-01`–`HB-08`）显式记录五项不可消除的残余风险：

1. **物理仓库损耗、破损与未扫码移动（`Law 3` / `HB-02`）**：
   - *不可消除极限*：证明 `available + held + committed == total_stock` 仅保证软件账本内的守恒，无法保证仓库中的实物未被盗窃、损坏、错拣或未经扫描而被移动。
   - *工程缓解*：物理循环盘点与条码/RFID 扫描通过 Zone C 以 `Untrusted<CycleCount>` 进入，并向 `Bitemporal<InventoryBucket>` 过账显式、可审计的 `ShrinkageAdjustment` 记录，而非静默篡改 `total_stock`。周期性 `std.reconcile` Saga 将账面库存与 WMS 及承运商清单对账；安全库存缓冲吸收短窗口物理偏差。
   - *残余风险*：两次循环盘点对账窗口之间仍存在未观测到的实账偏差，即使数字账面库存为正，仍可能触发物理缺货。
2. **外部 ERP、承运商、GDS 与支付预言机漂移（`Law 3` / `HB-02`）**：
   - *不可消除极限*：Gift 无法验证第三方航司、支付处理商、报关行或遗留 ERP 的内部状态。外部 API 可能发生语义漂移（例如变更最小货币单位精度），或发出追溯性的 T+3 拒付与静默取消。
   - *工程缓解*：在 Zone C 适配器上部署固定的 OpenAPI/JSON-Schema 契约金丝雀、采用 `Untrusted<T>` fail-closed 入口门禁、实施三层 E2 发件箱分类（`IdempotentE2` 与 `ReconcilableE2` 先查询后重试；`OpaqueNonIdempotentE2` 升级至 `AMBIGUOUS_HALT`）、针对预发沙盒的 `GFTREC01` 影子重放，以及三方 `std.reconcile` Saga。
   - *残余风险*：语法合法但语义错误的外部响应（或在途超时的不透明非幂等调用）仍需人工运营或对账介入。
3. **多区域预留中的 CAP、FLP 与两军问题权衡（`Law 5` / `HB-07`）**：
   - *不可消除极限*：在仓库或预订区域之间发生异步网络分区时，任何系统都无法同时保证零超卖（线性一致性）与 100% 写可用性。
   - *工程缓解*：CALM 托管计数器在每个分片预分配的托管下限内于本地维持零超卖，一旦分区期间本地托管额耗尽则 fail-closed（拒绝新预占而非超卖）。
   - *残余风险*：即使不可达区域尚有富余库存，被隔离区域仍可能出现暂时性的假阴性缺货。
4. **民用时间立法与 CLDR 规则漂移（`Law 3` / `HB-07`）**：
   - *不可消除极限*：政府可能在几乎无提前通知的情况下修改夏令时规则、财年边界与税率档位；Unicode CLDR 亦会随时间更新排序与币种格式表。
   - *工程缓解*：每条锚定民用历法的 `Bitemporal<T>` 记录均固定其 `tzdb_epoch` 与 `DstPolicy`，展示层严格在 Zone C 固定 `cldr_version`，不影响 Zone A 规范键或最小货币单位算术。
   - *残余风险*：在立法变更前创建的远期预订或税务计划需要显式的纪元迁移扫描以生成更新后的 `tx_time` 投影；陈旧的 `tzdb` 数据包在更新前会延迟准确的本地时间到 UTC 投影。
5. **NP-难路径规划与全局定价优化（`Law 1` / `HB-01`）**：
   - *不可消除极限*：带时间窗的车辆路径问题（VRP）与无约束多券整数优化属于 NP-难问题（`QF_NIA` / 组合优化），超出 Zone A 可判定的 `QF_LIA` 与全时间保证边界。
   - *工程缓解*：启发式或 MILP 求解器在有界 `within` 超时保护下于 Zone C/B 中运行，将候选方案作为 `Untrusted<RoutePlan>` 或 `Untrusted<PromoSelection>` 发射给 Zone A，由 Zone A 确定性地校验其可行性（SI 速度/运力边界、非负价格、精确守恒）。
   - *残余风险*：Zone A 认证的是候选路径或促销方案的*可行性与安全性*，而非启发式求解器的全局数学最优性。

## 7. 规范性交叉引用

- **行业域总图索引**：[`docs/domains/README.md`](../../../../domains/README.md)
- **十大行业域零关键字闭合**：[`RFC-004: Ten-Domain Industrial Closure`](../../../../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)
- **双轴 MECE 宪法**：[`RFC-005: Dual-Axis MECE Concept Boundary Constitution`](../../../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- **可视化架构图**：[`G29: Ten-Industry Domain Closure`](../../../../diagrams/mmd/G29_world_ten_industry_domains.mmd)
- **核心规范与信任边界**：[`spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`](../../../../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [`spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md`](../../../../../spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md) · [`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`](../../../../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) · [`TRUST_BOUNDARY.md`](../../../../../TRUST_BOUNDARY.md)
