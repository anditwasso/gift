> **语言**: [English](../../../../domains/D01_FINANCE_PAYMENTS_AND_CLEARING.md) | **简体中文**

# 领域架构规范：金融、支付、清算、司库与复式记账本

| 元数据 | 值 |
| :--- | :--- |
| **文档编号** | `GIFT-DOM-D01` |
| **所属领域** | 金融、支付、清算、司库与复式记账本 |
| **语言基线** | Gift Core v1.0（冻结的 21 词严格 LL(1) 表层语法，0 新增全局关键字） |
| **信任边界策略** | 零 Wall 2 TCB 膨胀（`gift-tcb-core` / `gift-verdict-mux` / `tcb/gift-mk-*` 中 `+0` 外部依赖、`+0` SLOC） |
| **规范性用语** | `MUST`、`MUST NOT`、`REQUIRED`、`SHALL`、`SHOULD`、`MAY` 遵循 RFC 2119 |

## 1. 领域范围与 MECE 子域分解

金融基础设施系统必须同时满足精确算术守恒、确定性可审计性、多方清算终局性，以及面向不可靠外部网络与合作通道的失效即关闭（fail-closed）韧性。本规范将金融领域划分为六个互斥且完备（MECE）的子域。每个子域承担各自明确的一致性、延迟与验证义务。

| 子域 | 业务范围 | 核心不变量 | 一致性与时序体制 |
| :--- | :--- | :--- | :--- |
| **1.1 零售与批发支付** | 银行卡预授权/请款/撤销/退款、P2P 钱包转账、平台分账打款、大额 RTGS/电汇指令、批量代发 | 幂等执行、严格的授权到请款界限、非负可用余额、零重复扣款 | 余额预占采用强局部一致性（CP）；多通道请款采用异步 Saga |
| **1.2 复式记账本** | 会计科目表（资产、负债、权益、收入、费用）、只追加不可变日记账、多分录过账、暂挂与清算账户 | 按币种零和守恒（$\sum \text{debits} = \sum \text{credits}$）、试算平衡闭合、已提交分录严格不可变 | 严格可串行化（`Isolation = 3`）只追加日志；零原地 `UPDATE`/`DELETE` |
| **1.3 多币种外汇与司库** | 即期/远期报价、买卖点差应用、带纪元 TTL 的时点锁汇、跨币种三角套算、Nostro/Vostro 流动性归集 | 经由显式外汇头寸账户的双币种清算守恒、锁汇纪元有效性、精确次分位尾差记账 | 锁汇与结算提交采用 CP；按币种最小单位规则执行确定性舍入 |
| **1.4 清算与结算通道** | ISO 20022（`pacs.008`、`pacs.002`、`pacs.004`、`camt.053`、`camt.054`）、SWIFT（`MT103`、`MT940`、gpi UETR）、ACH/NACHA 批次文件与 R-code 退票、RTP / FedNow / SEPA Instant | Schema 与线协议格式有效性、截算窗口与起息日遵循、单调结算状态机、带栅栏的发件箱派发 | 外部最终一致性（T+0 实时至 T+3 批次/代理行）；三层 E2 副作用策略 |
| **1.5 风险、保证金与托管** | 支付前速率与名义本金限额、抵押品折扣率、初始与变动保证金追缴、条件式多方托管释放/退款、热点账户流动性分片 | 敞口绝不超过核准信用/抵押上限、托管释放与退款互斥、全局分片总额守恒 | 单调本地配额检查（CALM 无协调）；分片再平衡采用带栅栏的纪元屏障 |
| **1.6 双时态会计与对账** | 双轴时间（`valid_time` / `as_of` vs. `tx_time` / `as_at`）、倒签调整与重述、三方对账（内部账本 vs. 网关 vs. 银行对账单） | 历史 `as_at` 快照永不改变、追溯调整只追加补偿增量、每笔三方差异均被确定性分类 | 只追加双时态日记账；流式 O(1)-RAM 外部归并排序对账 Saga |

## 2. 向 Gift 核心原语的精确映射

Gift 强制执行严格的三区隔离层级（`Zone A <: Zone B <: Zone C`）：Zone A（硬实时/零分配核区）承载纯计算、全函数、有界分配的金融决策内核；Zone B（常规应用托管区）编排持久化状态机、事务、发件箱栅栏与对账 Saga；Zone C（显式不安全/FFI 边界区）则将所有外部数据库、支付通道与线协议解析器隔离在受能力门控的 `port` 接口及 `Untrusted<T>` 污点边界之后。

### 2.1 Zone A：纯全函数金融决策核心

Zone A 模块具备全函数性、可终止性、无环境 I/O 与墙上时钟读取，且默认禁止 `CowClone`（`never: CowClone` / `within CowClone(0)`）。所有金融计算、守恒校验、舍入策略与差异分类**必须**驻留在 Zone A，以保持独立可验证性与回放确定性。

1. **精确定点数与货币单位（`std.decimal`、`unit`）**：
   - 在 Zone A 账本中，**严禁**使用浮点类型（`F32`、`F64`）表示货币金额、费率表或汇率。
   - 货币值使用 `std.decimal.Decimal`（或第 3.1 节定义的宽尾数 `Decimal128`），并配对 ISO 4217 数字货币代码（`U16`，如 `840` USD、`978` EUR、`392` JPY、`702` SGD）或静态 `unit` 声明（`unit Usd = Decimal<2> by Eq, Ord, Codec`），在编译期杜绝跨币种直接相加。
2. **内联守恒与安全契约（`always`、`keep`、`never`、`check`、`within`）**：
   - `always` 声明入口前置条件（正转账金额、有效外汇锁汇、充足可用余额、匹配币种代码）。
   - `keep` 声明后置条件与诺特定理式守恒律（复式借方总和等于贷方总和；转账后总余额等于转账前总余额；各分账腿之和加尾差余数等于总名义金额）。
   - `never` 声明不可达的禁止状态（非授信账户负余额、算术溢出、隐式 `CowClone`、向已关闭事务作用域写入）。
   - `within GasBudget(N)` 确定性地约束纯 Zone A 执行代价。
3. **结构化四态结果（`std.outcome4.Outcome4<T, E>`）**：
   - 金融内核沿单调严重度半格 `Ok(0) <= Fail(1) <= Cancel(2) <= Halt(3)` 返回 `Outcome4<T, E>`：
     - `Ok(0)`：已通过校验的状态转移或待持久化过账批次。
     - `Fail(1)`：可恢复的业务拒绝（余额不足、外汇报价过期、触及速率限额、无效 ISO 20022 字段）。可通过 `?` / `??` 安全地进行确定性重试或调用方处理。
     - `Cancel(2)`：来自结构化并发或截止时间到期（`within`）的协作式取消。**必须**触发 LIFO 补偿，而非盲目重试。
     - `Halt(3)`：不可恢复故障的确定性陷阱（`ArithFault` 错误码 `0x0010` 溢出至 `0x0015` 越界，或内部守恒被破坏）。**必须**停机并隔离；**严禁**当作 `Fail` 吞掉。
4. **MVS-2A 线性性与机密性（`std.secret`、`std.crypto`）**：
   - 线性能力令牌（`q = 1`）用于建模一次性预授权冻结与事务提交义务，确保同一笔冻结不会在早退分支中被重复请款或静默丢弃（`E-MEM-LINEAR-EARLY-EXIT`、`E-MEM-LINEAR-SPLIT-STATE`）。
   - 主账号（PAN）、CVV、HSM 会话密钥与 SWIFT/ISO 20022 HMAC 密钥**必须**封装在 `Secret<T>`（`!Codec`、`!Observe`、`!Persist`）中，仅在二阶 `!CPS` `expose_scoped` 闭包内读取，并由 `std.crypto` 中的 `.text.gift_ct` 恒定时间原语处理。

### 2.2 Zone B：持久化编排、事务、发件箱与 CALM 分片

Zone B 在不削弱 Zone A 不变量的前提下，跨进程重启、数据库提交与外部通道超时协调持久化工作流。

1. **持久化延续（`PersistedCPS` / `CausalFrame`）**：
   - 长周期工作流（多日 ACH 结算、SWIFT gpi 追踪、托管到期定时器、三方对账任务）作为 `PersistedCPS` 状态机执行，依托经认证的 `GSP2` 检查点与 `GFTREC01` 飞行记录仪日志，通过确定性 `CausalFrame` 步进推进。
   - 跨越挂起点存活的每个局部变量**必须**满足 `Persisted` 能力轴（`Persisted(T) => Codec(T) && Send(T)`），禁止不可序列化句柄或原始 `Secret<T>` 值跨越挂起边界（`E-CAP-NOT-PERSISTED`、`E-SEC-EXPOSE-CPS`）。
2. **事务性账本作用域（`std.tx`）**：
   - 账本分录与发件箱入队写入**必须**通过 `TxPort` 在 `isolation_level == 3`（`Serializable`）的单个 `TxScope` 内原子提交。
   - `std.tx.commit_scope` 与 `std.tx.abort_scope` 强制执行打开状态、截止时间（`now_ms < tx.deadline_ms`）与禁止重复提交不变量（`never double_commit: tx.state == 1`）。
3. **带栅栏的事务发件箱（`std.outbox`）**：
   - 每条出站支付指令（卡请款、RTP 贷记转账、SWIFT `pacs.008`、ACH 批次）都在扣减源账本账户并贷记 `ClearingSuspense` 账户的同一 `TxScope` 内写入 `OutboxRecord`。
   - 工作节点派发使用 `OutboxFence`（`worker_epoch`、`expected_sequence_no`）与 `claim_record`，在单调非递减纪元下将状态从 `Pending (0) -> Dispatching (1)` 推进，在调用任何外部 Zone C 通道前隔离僵尸工作节点（`never stale_worker: rec.fence_epoch != worker_epoch`）。
4. **热点账户的 CALM 托管分片**：
   - 高吞吐的汇总账户、商户结算账户与手续费归集账户若作为单行修改，会承受严重的 `Serializable` 锁竞争。
   - 依据 Gift 的 CALM 纪律（Law 5），热点账户被划分为 $K$ 条 `EscrowShard` 记录，每条持有互不相交的 `local_quota_minor` 预留额度。额度内的本地扣减属于单调配额消耗，无需跨分片协调。仅当某分片耗尽配额时，Zone B 再平衡 Saga 才执行带栅栏的纪元屏障（`OutboxFence` + `TxScope` Serializable），从兄弟分片划转富余配额。
5. **三方对账 Saga（`std.reconcile`）与民用时间（`std.time`、`std.tz`）**：
   - 对账作为幂等 `PersistedCPS` Saga 运行，以 `recon_run_id = blake3(window_start, window_end, bank_file_sha256, ledger_lsn)` 为键，使用 `ClockPort`（`std.time`）与固定 IANA 时区规则（`std.tz`）计算精确清算截算日期，避免环境时钟漂移。

### 2.3 Zone C：外部存储与支付通道适配器

Zone C 托管全部第三方驱动、网络套接字（`std.http`、`std.tls`）、参数化 SQL（`std.sql`）与文件解析器（`std.fs`、`std.csv`）。每个 Zone C 适配器均不可信（`Evidence = Trust`），隔离在 `port` 边界与 panic 防火墙之后，且入口**必须**返回 `Untrusted<T>`。

| 外部系统 | Gift Zone C Port 与模块 | 污点与边界强制执行 |
| :--- | :--- | :--- |
| **PostgreSQL** | `std.sql.SqlPort`、`std.tx.TxPort` | 零字符串拼接（`always clean_query: q.has_raw_taint == 0`）；严格参数绑定（`bound_params == param_count`）；只追加 `ledger_postings` + `e2_outbox` 在单个 `SERIALIZABLE` 事务中提交；对账采用 `REPEATABLE READ` 键集快照。 |
| **TigerBeetle** | 基于 `std.net` / `std.bytes` 的领域 `port TigerBeetlePort` | 定长 128 字节二进制转账批次；原生 `U128` 最小单位金额；两阶段 `PENDING` / `POST_PENDING` / `VOID_PENDING` 标志映射至线性 Zone A 冻结令牌；由 `idempotency_key` 派生的确定性 128 位转账 ID。 |
| **ISO 20022 / SWIFT** | 基于 `std.http`、`std.tls`、`std.fs` 的领域 `port Iso20022Port` | 入口 `pacs.002` / `camt.053` / `camt.054` XML 与 SWIFT `MT940` 文件通过流式 StAX 拉解析（50 GB+ 对账单仅占 O(1) RAM）以 `Untrusted<Bytes>` 进入，在跨越至 Zone B/A 前按固定 XSD/JSON Schema 校验（契约漂移时 `FailClosed`）。 |
| **ACH / NACHA & RTP / FedNow** | 基于 `std.http`、`std.tls`、`std.outbox` 的领域 `port RailDispatchPort` | 出站指令携带绑定至 `OutboxRecord.idempotency_key` 的确定性 `EndToEndId` / `UETR` / `Idempotency-Key`；入站退票文件（ACH R01–R29、RTP `pacs.002` RJCT）经 `Untrusted<T>` 校验后路由至补偿性的 Zone A 冲正日记账。 |

## 3. 压力测试分析与零关键字缺口闭合

对照机构级金融负载审查 Gift 当前标准库（`std/core/decimal.gift`、`std/dist/tx.gift`、`std/dist/outbox.gift`、`std/dist/reconcile.gift`），可识别出七项具体能力缺口。以下每一项缺口均严格通过纯库类型、`port` 契约与内联 `always`/`keep`/`never` 规约闭合，仅使用 Gift 冻结的 21 词语法（`+0` 全局关键字、`+0` Wall 2 TCB SLOC）。

### 3.1 缺口 1：`I64` 尾数溢出与缺失的监管舍入模式

**压力测试发现**：`std/core/decimal.gift` 当前定义 `Decimal { #1 mantissa: I64, #2 scale: I64 }` 且 `scale <= 18`。将一笔 `$10,000,000.00` 的机构电汇（`10^9` 最小单位）乘以 8 位小数外汇汇率（`1.08452315 * 10^8`）会得到 `1.08452315 * 10^17`，而两个 12 位精度国债收益率或大额 JPY/IDR/VND 名义本金相乘会立即溢出有符号 `I64`（`9.22 * 10^18`）。此外，`std/core/decimal.gift` 缺少舍入模式：US GAAP 与 IEEE 金融聚合要求 `HalfEven`（银行家舍入），欧盟 VAT 与零售开票常要求 `HalfUp` 或 `HalfAwayFromZero`，而监管资本充足率与预扣税常要求 `Floor` 或 `Ceiling`。

**零关键字闭合**：利用 Gift 现有的 `I128` 原语与带线协议标签的封闭和类型 `RoundingMode`，引入 Zone A 库模块 `std.finance.dec128`：
- `type Dec128 { #1 mantissa: I128, #2 scale: U8 } by Eq, Ord, Codec`，附带 `always valid_scale: d.scale <= 18`。
- `type RoundingMode = { | #1 HalfEven | #2 HalfUp | #3 HalfAwayFromZero | #4 Floor | #5 Ceiling | #6 Trunc } by Eq, Debug, Codec`。
- `fn div_round_128(num: I128, den: I128, mode: RoundingMode) -> Outcome4<RoundedQuot, I64>` 在 `always pos_den: den > 0` 下计算精确欧几里得商与有符号余数 `(q, r)`，应用显式 `RoundingMode` 规则，并在舍入前证明 `keep exact_decomp: q * den + r == num`。

### 3.2 缺口 2：分账、手续费与外汇换算中的次分位尾差泄漏

**压力测试发现**：将 `$100.00` 均分给 3 位收款人每人得 `$33.33`，丢失 `$0.01`。按 6 位小数汇率执行 `2.9%` 平台手续费或 `USD -> EUR` 换算同样会产生分数级最小单位。若每条分录独立舍入，复式总额 `debit - sum(credits)` 会按每条腿 $\pm 1$ 最小单位漂移，导致 `keep conserved` 失败或静默漏账。

**零关键字闭合**：在 Zone A 中强制实施**显式余数算术**：
- 每次舍入操作返回 `RoundedSplit { #1 rounded_minor: I128, #2 dust_num: I128, #3 dust_den: I128 }`，其中 `dust_num` 精确追踪有符号分数余数。
- 多腿分账在有界数组上使用纯 Zone A **最大余数（Hamilton）分配器**，或将确定性残差腿路由至专用的 `RoundingDust` 账本科目。
- 过账不变量保持线性（`QF_LIA`，可直接由 `FARKAS_I256` 与 `RES_CONS` 消解）：
  `keep split_conserved: leg_a + leg_b + leg_c + dust_minor == gross_minor`。

### 3.3 缺口 3：外汇锁汇纪元绑定与跨币种守恒

**压力测试发现**：单币种守恒律（`from_bal + to_bal == total`）无法在不引入单位错配错误的情况下跨 USD 与 EUR 求和。此外，若外汇报价在结账与结算提交之间过期，按过期汇率成交将使司库面临无界套利损失。

**零关键字闭合**：
- 将每笔锁定外汇报价表示为不可变、带线协议标签的 `FxQuoteLock` 记录，包含 `#1 quote_id: U64`、`#2 base_ccy: U16`、`#3 quote_ccy: U16`、`#4 rate_scaled: I128`（固定精度 `8`，即 `10^-8`）、`#5 issued_epoch: I64`、`#6 valid_until_epoch: I64` 与 `#7 commitment_hash: U64`。
- 将执行绑定至由 Zone B（`ClockPort` / 账本纪元）显式传入的单调或共识纪元：`always quote_not_expired: now_epoch <= lock.valid_until_epoch` 与 `always quote_active: now_epoch >= lock.issued_epoch`。
- 通过显式 `FxClearing` 头寸账户强制执行**按币种双腿守恒**：
  - 基础币种账本腿：`debit(customer_base, base_amt)` 与 `credit(fx_clearing_base, base_amt)`（`keep base_conserved: base_debit == base_credit`）。
  - 计价币种账本腿：`debit(fx_clearing_quote, quote_amt)` 与 `credit(recipient_quote, quote_amt)`（`keep quote_conserved: quote_debit == quote_credit`）。
  - 司库损益与按市值重估严格作用于 `fx_clearing_base` 与 `fx_clearing_quote`，绝不违反单币种零和守恒。

### 3.4 缺口 4：双时态追溯会计与不可变重述

**压力测试发现**：金融监管（SOX、IFRS、Basel）禁止修改历史账本行，但真实业务事件经常延迟到达（例如 12 月 3 日过账一笔起息日为 11 月 28 日的交换费调整）。常规单时态账本要么破坏 11 月 30 日历史结账报表，要么将费用错归到 12 月。

**零关键字闭合**：将每条账本分录建模为带两个显式正交时间戳的不可变 `BitemporalPosting` 记录：
- `#1 posting_id: I64`、`#2 journal_id: I64`、`#3 account_id: I64`、`#4 currency_iso: U16`、`#5 debit_minor: I128`、`#6 credit_minor: I128`、`#7 valid_at_sec: I64`（业务生效时间/起息日）、`#8 recorded_at_sec: I64`（不可变账本记账时间）、`#9 supersedes_journal_id: I64`（原始分录为 `0`，否则为前置日记账 ID）。
- 追溯更正**绝不**修改既有行；Zone A 构造一条 `recorded_at_sec = now_sec` 且 `valid_at_sec = historical_value_date` 的补偿增量日记账。
- 时点余额查询确定性地按 `valid_at_sec <= as_of_sec && recorded_at_sec <= as_at_sec` 过滤，保证在 `as_at = Nov 30` 下重跑 11 月 30 日关账永远复现逐位一致的余额，而在 `as_at = Dec 3` 下反映追溯调整。

### 3.5 缺口 5：大规模三方外部银行对账单对账

**压力测试发现**：`std/dist/reconcile.gift` 当前仅建模单个标量 `LedgerTriplet { internal_cents, gateway_cents, bank_cents, tolerance_cents }`。生产清算需要在存在 T+1..T+3 时差、静默拒付与网关重复请款的条件下，每日对账数百万笔交易，覆盖 50 GB+ 的 ISO 20022 `camt.053`/`camt.054`、SWIFT `MT940` 与 CSV 结算文件。

**零关键字闭合**：在纯 Zone A 四分类差异分类器之上叠加流式 Zone B/C 管线：
- **Zone C 流式摄取**：将内部账本快照（`REPEATABLE READ` 键集分页）、网关游标（于 `PersistedCPS` 中设检查点）与银行文件（`camt.053` 使用 `quick-xml` StAX，`MT940` 使用流式 `:20:`/`:61:`/`:86:` 成帧器）流式转换为规范的 `ReconEntry { #1 currency_iso: U16, #2 ref_hash: U64, #3 amount_minor: I128, #4 value_date_day: I64 }`。
- **Zone B 外部归并排序连接**：在 NVMe 上划分为有界定常 RAM 排序分段，在 `(currency_iso, ref_hash, amount_minor)` 上执行单遍三路 k 路归并连接，并辅以有界二次时间窗扫描（`value_date_day +/- settlement_sla_days`）。
- **Zone A 四分类差异分类器**：
  - `ReconBreak.TimingInTransit`：内部账与网关匹配、银行缺席且 `age_days <= settlement_sla_days`。结转至 `open_in_transit`；超过 SLA 则升级告警。
  - `ReconBreak.DuplicateCharge`：网关对同一内部订单结算两次。若 `amount_minor <= auto_refund_cap` 且通道为 `IdempotentKey`，则以 `recon:<run_id>:refund:<ref_hash>` 为键入队幂等退款 Saga；否则升级人工处理。
  - `ReconBreak.SilentReversal`：银行报告了内部账本缺失的冲正/拒付。生成平衡的 Zone A `LedgerReversal` 分录（`debit(chargeback_loss)` / `credit(clearing_suspense)`），并通过 `std.outbox` 冻结履约。
  - `ReconBreak.UnexplainedDrift`：对自动余额修改失效即关闭；过账至 `SuspenseQuarantine`，附带 `origin_trace_id` 与 `GFTREC01` 切片，并创建 P1 运维工单。

### 3.6 缺口 6：高竞争汇总账户的 CALM 托管分片

**压力测试发现**：平台结算或手续费汇总账户的单行账本记录会将所有并发支付串行化到同一把锁上，限制吞吐量；而朴素的多行分片又会破坏全局防透支保证。

**零关键字闭合**：将热点账户划分为 `EscrowShard { #1 account_id: I64, #2 shard_id: U16, #3 epoch: I64, #4 local_quota_minor: I128 }`。
- 本地扣减检查 `always shard_quota: shard.local_quota_minor >= amount_minor` 并仅扣减其分配到的分片（CALM 下的单调配额消耗，零跨分片锁）。
- 全局透支在数学上不可能发生，因为每次带栅栏的纪元再平衡（`TxScope` Serializable + `OutboxFence`）均维持不变量 $\sum_{i=0}^{K-1} \text{shard}_i.\text{local\_quota} \le \text{account\_committed\_balance}$。

### 3.7 缺口 7：外部通道非幂等性与在途超时歧义

**压力测试发现**：`std/dist/outbox.gift` 支持派发失败后重试（`fail_or_dead_letter`），这对幂等 API（Stripe `Idempotency-Key`、RTP `EndToEndId`）是安全的，但对于套接字超时后投递状态未知的传统非幂等银行接口却是灾难性的（两军问题）。

**零关键字闭合**：为每个出站通道配置附加显式的三层 `RailIdempotencyTier` 和类型：
- `#1 IdempotentKey`：允许在 `Outcome4.Fail` 时使用确定性 `OutboxRecord.idempotency_key` 进行带栅栏自动重试。
- `#2 ReconcilableQuery`：超时后重试前，Zone B **必须**先以 `UETR` / `EndToEndId` 为键执行只读状态查询（`pacs.028` / SWIFT gpi 追踪器）。
- `#3 OpaqueFailClosed`：超时直接将记录转移至 `DeadLettered (3)` / `AmbiguousHalt` 隔离区；静态禁止自动重试（`never blind_retry_opaque`）。

## 4. 规范的地道 Gift v1.0 代码蓝图

下方蓝图展示了严格合法的 Gift Core v1.0 21 词语法下的完整实现：包含 Zone A 复式外汇转账、次分位尾差守恒、双时态分录构造、四分类对账差异分类，以及 Zone B 带栅栏发件箱编排。

```gift
//! Finance, FX settlement, bitemporal posting, and reconciliation core.
//! Pure Gift Core v1.0 (frozen 21-word grammar, zero new keywords).

bind std.outcome4.{Outcome4, outcome_ok, outcome_fail, outcome_halt}
bind std.outbox.{OutboxRecord, OutboxFence, OutboxPort, claim_record}
bind std.tx.{TxScope, TxOutcome, TxPort, commit_scope}

/// Regulatory rounding policy for FX and fee arithmetic (Zone A).
type RoundingMode = {
  | #1 HalfEven
  | #2 HalfUp
  | #3 Floor
  | #4 Trunc
} by Eq, Debug, Codec

/// Three-tier external rail idempotency contract (Zone A/B).
type RailIdempotencyTier = {
  | #1 IdempotentKey
  | #2 ReconcilableQuery
  | #3 OpaqueFailClosed
} by Eq, Debug, Codec

/// Four-class break taxonomy for 3-way reconciliation (Zone A).
type ReconBreak = {
  | #1 Matched
  | #2 TimingInTransit
  | #3 DuplicateCharge
  | #4 SilentReversal
  | #5 UnexplainedDrift
} by Eq, Debug, Codec

/// Point-in-time locked FX quote with explicit epoch validity window.
type FxQuoteLock {
  #1 quote_id: I64
  #2 base_ccy_iso: I64
  #3 quote_ccy_iso: I64
  #4 rate_scaled_1e8: I128
  #5 issued_epoch: I64
  #6 valid_until_epoch: I64
  #7: _
} by Eq, Codec

/// Immutable bitemporal double-entry posting leg (minor units in I128).
type BitemporalLeg {
  #1 journal_id: I64
  #2 account_id: I64
  #3 currency_iso: I64
  #4 debit_minor: I128
  #5 credit_minor: I128
  #6 valid_at_sec: I64
  #7 recorded_at_sec: I64
  #8 supersedes_journal_id: I64
} by Eq, Codec

/// Dual-currency FX settlement bundle preserving per-currency zero-sum conservation.
type FxSettlementBatch {
  #1 base_customer_debit: BitemporalLeg
  #2 base_clearing_credit: BitemporalLeg
  #3 quote_clearing_debit: BitemporalLeg
  #4 quote_recipient_credit: BitemporalLeg
  #5 quote_dust_leg: BitemporalLeg
  #6 converted_minor: I128
  #7 dust_remainder_num: I128
} by Eq, Codec

/// Hot-account CALM escrow shard holding a disjoint local spendable quota.
type EscrowShard {
  #1 account_id: I64
  #2 shard_id: I64
  #3 epoch: I64
  #4 local_quota_minor: I128
} by Eq, Codec

/// Zone C storage port for atomic bitemporal journal persistence.
port JournalPort {
  fn append_fx_batch(tx: TxScope, batch: FxSettlementBatch) -> Outcome4<I64, I64>
}

/// Applies deterministic integer division with explicit regulatory rounding mode.
/// Denominator is fixed at 100_000_000 (10^8 FX scale) and returns rounded minor units.
fn round_fx_scaled(
  product: I128,
  mode: RoundingMode
) -> I128 {
  always non_neg_product: product >= 0
  bind scale: I128 = 100000000
  bind half: I128 = 50000000
  bind q = product / scale
  bind r = product % scale
  bind rounded = match mode {
    RoundingMode.Trunc -> q
    RoundingMode.Floor -> q
    RoundingMode.HalfUp -> when r >= half { q + 1 } else { q }
    RoundingMode.HalfEven -> when r > half {
      q + 1
    } else when r == half {
      when q % 2 == 0 { q } else { q + 1 }
    } else {
      q
    }
  }
  keep non_neg_rounded: rounded >= 0
  rounded
}

/// Decrements a hot-account CALM escrow shard without cross-shard coordination.
fn reserve_from_shard(
  shard: EscrowShard,
  amount_minor: I128
) -> Outcome4<EscrowShard, I64> {
  always positive_amount: amount_minor > 0
  always non_neg_quota: shard.local_quota_minor >= 0
  never negative_quota: shard.local_quota_minor < 0
  when shard.local_quota_minor < amount_minor {
    outcome_fail(shard, 4001, 4001)
  } else {
    bind next = EscrowShard {
      account_id: shard.account_id,
      shard_id: shard.shard_id,
      epoch: shard.epoch,
      local_quota_minor: shard.local_quota_minor - amount_minor
    }
    keep quota_conserved: next.local_quota_minor + amount_minor == shard.local_quota_minor
    keep non_neg_next: next.local_quota_minor >= 0
    outcome_ok(next, 0)
  }
}

/// Builds a verified dual-currency FX double-entry batch under an active rate lock.
fn build_fx_settlement(
  journal_id: I64,
  src_acct: I64,
  fx_base_acct: I64,
  fx_quote_acct: I64,
  dst_acct: I64,
  dust_acct: I64,
  base_amount_minor: I128,
  lock: FxQuoteLock,
  now_epoch: I64,
  valid_at_sec: I64,
  recorded_at_sec: I64,
  mode: RoundingMode
) -> Outcome4<FxSettlementBatch, I64> {
  always pos_base: base_amount_minor > 0
  always pos_rate: lock.rate_scaled_1e8 > 0
  always distinct_ccy: lock.base_ccy_iso != lock.quote_ccy_iso
  always lock_active: now_epoch >= lock.issued_epoch
  always lock_not_expired: now_epoch <= lock.valid_until_epoch
  never negative_base: base_amount_minor <= 0

  within GasBudget(2000) {
    bind scale: I128 = 100000000
    bind gross_scaled = base_amount_minor * lock.rate_scaled_1e8
    bind quote_minor = round_fx_scaled(gross_scaled, mode)
    bind dust_num = gross_scaled - quote_minor * scale

    bind leg1 = BitemporalLeg {
      journal_id: journal_id,
      account_id: src_acct,
      currency_iso: lock.base_ccy_iso,
      debit_minor: base_amount_minor,
      credit_minor: 0,
      valid_at_sec: valid_at_sec,
      recorded_at_sec: recorded_at_sec,
      supersedes_journal_id: 0
    }
    bind leg2 = BitemporalLeg {
      journal_id: journal_id,
      account_id: fx_base_acct,
      currency_iso: lock.base_ccy_iso,
      debit_minor: 0,
      credit_minor: base_amount_minor,
      valid_at_sec: valid_at_sec,
      recorded_at_sec: recorded_at_sec,
      supersedes_journal_id: 0
    }
    bind leg3 = BitemporalLeg {
      journal_id: journal_id,
      account_id: fx_quote_acct,
      currency_iso: lock.quote_ccy_iso,
      debit_minor: quote_minor,
      credit_minor: 0,
      valid_at_sec: valid_at_sec,
      recorded_at_sec: recorded_at_sec,
      supersedes_journal_id: 0
    }
    bind leg4 = BitemporalLeg {
      journal_id: journal_id,
      account_id: dst_acct,
      currency_iso: lock.quote_ccy_iso,
      debit_minor: 0,
      credit_minor: quote_minor,
      valid_at_sec: valid_at_sec,
      recorded_at_sec: recorded_at_sec,
      supersedes_journal_id: 0
    }
    bind leg5 = BitemporalLeg {
      journal_id: journal_id,
      account_id: dust_acct,
      currency_iso: lock.quote_ccy_iso,
      debit_minor: 0,
      credit_minor: 0,
      valid_at_sec: valid_at_sec,
      recorded_at_sec: recorded_at_sec,
      supersedes_journal_id: 0
    }

    keep base_zero_sum: leg1.debit_minor + leg2.debit_minor == leg1.credit_minor + leg2.credit_minor
    keep quote_zero_sum: leg3.debit_minor + leg4.debit_minor == leg3.credit_minor + leg4.credit_minor
    keep exact_dust_accounting: quote_minor * scale + dust_num == gross_scaled

    bind batch = FxSettlementBatch {
      base_customer_debit: leg1,
      base_clearing_credit: leg2,
      quote_clearing_debit: leg3,
      quote_recipient_credit: leg4,
      quote_dust_leg: leg5,
      converted_minor: quote_minor,
      dust_remainder_num: dust_num
    }
    outcome_ok(batch, 0)
  }
}

/// Pure Zone A 4-class break classifier for 3-way reconciliation.
fn classify_recon_break(
  internal_minor: I128,
  gateway_minor: I128,
  bank_minor: I128,
  age_days: I64,
  sla_days: I64
) -> ReconBreak {
  always non_neg_age: age_days >= 0
  always pos_sla: sla_days > 0
  when internal_minor == gateway_minor && gateway_minor == bank_minor {
    ReconBreak.Matched
  } else when internal_minor == gateway_minor && bank_minor == 0 {
    when age_days <= sla_days {
      ReconBreak.TimingInTransit
    } else {
      ReconBreak.UnexplainedDrift
    }
  } else when gateway_minor == internal_minor * 2 && bank_minor == gateway_minor {
    ReconBreak.DuplicateCharge
  } else when internal_minor > 0 && bank_minor < 0 {
    ReconBreak.SilentReversal
  } else {
    ReconBreak.UnexplainedDrift
  }
}

/// Zone B atomic ledger commit and fenced outbox enqueue under Serializable isolation.
fn commit_and_dispatch_fx(
  tx_port: TxPort,
  journal_port: JournalPort,
  outbox_port: OutboxPort,
  batch: FxSettlementBatch,
  rec: OutboxRecord,
  fence: OutboxFence,
  tier: RailIdempotencyTier,
  now_ms: I64,
  deadline_ms: I64
) -> Outcome4<TxOutcome, I64> by TxPort, JournalPort, OutboxPort {
  always valid_deadline: now_ms < deadline_ms
  always positive_epoch: fence.worker_epoch > 0

  bind tx = tx_port.begin_tx(3, deadline_ms)
  bind appended = journal_port.append_fx_batch(tx, batch)
  when appended.tag != 0 {
    bind aborted = tx_port.abort_tx(tx)
    outcome_fail(aborted, appended.code, appended.code)
  } else {
    bind enqueued = outbox_port.enqueue(rec)
    when !enqueued {
      bind aborted = tx_port.abort_tx(tx)
      outcome_fail(aborted, 5002, 5002)
    } else {
      bind committed = commit_scope(tx, now_ms)
      bind _ = match tier {
        RailIdempotencyTier.OpaqueFailClosed -> outbox_port.mark_dead_letter(rec.record_id)
        _ -> {
          bind claimed = claim_record(rec, fence)
          bind _ = outbox_port.claim_dispatching(claimed.record_id, fence)
          true
        }
      }
      outcome_ok(committed, 0)
    }
  }
}
```

## 5. 验证策略与 Wall 2 证明层级矩阵

Gift 在 Wall 1（非可信编译器与确定性求解器）与 Wall 2（跨 `gift-tcb-core`、`gift-verdict-mux`、`gift-verifier` 与 `12` 个领域微内核的隔离验证器，强制执行 Wall-2 硬安全不变量：`0` 外部依赖、全部 14 个库 crate 为 `#![no_std]`、`#![forbid(unsafe_code)]`、`0` 内联测试、零任意 LOC/SLOC 上限）之间保持严格隔离。本规范中的所有金融不变量均归约至既有 Wall 2 数学原语（`0b011 FARKAS_I256`、`0b111 RES_CONS`、`0b100 ANTI_TAUT`、`0b001 EQ_CHAIN`、`0b010 ADT_RULE`），**零**新增 Wall 2 crate 或 SLOC。

| 金融属性 | 分区 | Wall 1 求解器层级 | Wall 2 微内核 / 原语 | `v0.2.0` 已记录的保障 | 目标 `v1.0` 保障 |
| :--- | :---: | :--- | :--- | :--- | :--- |
| **复式零和守恒**（`base_zero_sum`、`quote_zero_sum`） | Zone A | Tier 1 进程内（`QF_IDL` / Octagon $W_{\max}=16$） | `gift-tcb-core`（`FARKAS_I256`、`RES_CONS`、`ANTI_TAUT`）+ `gift-mk-src-za` | **Level 1 / T1** Lean 抽象模型 + **Gate 1** `GFC3-v1` 承诺校验（`GAP-V3-01` 追踪完整 VC 降级） | **Level 2** 完整 SMT-to-`GFC3-v1` 消解（`Proven`）+ **Level 3 / T3** 提取验证器 |
| **非负余额与 CALM 分片配额守恒** | Zone A | Tier 1 进程内（`QF_IDL` / Octagon） | `gift-tcb-core`（`FARKAS_I256`、`RES_CONS`）+ `gift-mk-memir`（零 `CowClone`） | **Level 1 / T1** Lean 模型 + `UpqVm` 差分检查 | **Level 2**（`Proven`）覆盖 Gates 0–3 |
| **外汇锁汇纪元有效性与舍入分解** | Zone A | Tier 1（`QF_IDL` 线性纪元检查）；Tier 2（Z3/cvc5 + `carcara` 处理缩放整数除法） | `gift-tcb-core`（`FARKAS_I256`、`EQ_CHAIN`、`ANTI_TAUT`） | **Level 1 / T1** 抽象模型 + 确定性单元/属性测试 | **Level 2**（线性边界为 `Proven`；非线性交叉汇率为 `Dst` / 幽灵辅助 `Proven`） |
| **线性冻结/预授权单次消耗** | Zone A/B | `gift-mem`（Brandner 64-Loan NLL + Place Trie） | `gift-mk-memir`（Gate 2 线性 $\Box_1$ 闭合） | **Level 1 / T1** MVS-2A Lean 证明 + `gift-mk-memir` 单元夹具 | **Level 2**（在 Gate 2 端到端接入 `Proven`） |
| **双时态 Schema 演进与线协议兼容性**（`#N` 标签、`#k: _` 墓碑） | Zone A/B | `gift-typeck` + `GFCBOR1` 规范编解码器 | `gift-mk-epoch-lens`（双向透镜守恒） | **Level 1 / T1** + **T0** 线协议常量一致 | **Level 2**（经由 Gate 2 `epoch-lens` 达到 `Proven`） |
| **PAN / HMAC 密钥机密性与恒定时间 MAC** | Zone A | `gift-effect` 污点分析（`Secret<T>` 无干扰） | `gift-mk-crypto-ct`（`Wall 2C v2` `.text.gift_ct` 上的 `G-CT-1..4`） | **Level 1 / T1** IFC/TINI Lean 模型 + `gift-mk-crypto-ct` 夹具 | **Level 2**（在支持 `FEAT_DIT` / `DOITM` / `Zkt` 的硬件上为 `Proven`；旧 CPU 为 `Trust`） |
| **发件箱栅栏单调性与 Saga 补偿** | Zone B | `gift-runtime` `PCT-d` 确定性并发（`d = 3`）+ 混沌注入 | `gift-verdict-mux`（证据格交 $\sqcap$，零证明洗白） | **Level 1 / T1** CALM/MPST Lean 模型 + `Dst` 仿真 | **Dst**（带种子的 `PCT-d` + `ddmin_dst` 回归；绝不洗白为 `Proven`） |
| **PostgreSQL / TigerBeetle / ISO 20022 / SWIFT 适配器** | Zone C | Schema 金丝雀（`Untrusted<T>` -> `verify()`）+ `GFTREC01` 影子回放 | Panic 防火墙 + Wasm-Det / `gift-mk-mpk-x86` 隔离 | **Trust**（受证据格约束，始终限定为 `Trust`） | **Trust**（永久为 `Trust`；通过三方对账与契约测试缓解） |

## 6. 诚实剩余风险边界

形式化验证证明代码在有界数学与物理模型内满足其声明的规约；它无法消除基本的可计算性、网络或物理世界限制。依据 Gift 五大基本定律（`Law 1`–`Law 5`）与诚实边界（`HB-01`–`HB-08`），部署 D01 金融系统的运维方**必须**正视以下五项剩余风险边界：

1. **非线性算术与复杂金融模型（`Law 1` / `HB-01`）**：
   - 复式守恒、定标舍入检查与纪元边界位于可判定的线性整数算术（`QF_IDL` / `QF_LIA`）。相比之下，多腿外汇三角套算乘积、复利曲线、Black-Scholes/VaR 风险模型与动态抵押品折扣率可能进入不可判定的 `QF_NIA`。在确定性 `Op-Count`/`rlimit` 预算下，Wall 1 会失效即关闭（`Unknown` / `E-VER-NONLINEAR-UNPROVED`），而非假定为 `True`；此类公式需要显式定标整数重构、分段界限或无证明洗白的 `Dst` 属性测试。
2. **规约与监管及预言机漂移（`Law 3` / `HB-02`）**：
   - 经验证的账本无法发现被写错的业务规则（例如在某司法辖区法定要求 VAT 采用 `HalfUp` 时却编码为 `HalfEven`），也无法阻止静默的外部语义漂移（代理行改变 ISO 20022 `camt.053` 汇款语义、T+3 卡拒付或账外物理欺诈）。Gift 通过 `AntiTautologyWitness`（消除空洞规约）、`Untrusted<T>` 入口 Schema 金丝雀、`GFTREC01` 影子回放以及自动三方流式对账（`std.reconcile`）缓解此风险。剩余金融敞口仍受限于对账窗口长度与未建模的账外主体。
3. **分布式不可能性：CAP、FLP 与两军问题（`Law 5` / `HB-07`）**：
   - 在网络分区下，强一致（`Serializable`）账本提交与跨分片托管再平衡会牺牲可用性以保全守恒（CAP）。反之，CALM 本地分片预留仅在各分片预分配的 `local_quota_minor` 范围内于分区期间保持可用。对于归类为 `OpaqueFailClosed` 的外部支付通道，在途网络超时无法仅靠软件消解（两军问题），**必须**停机进入 `AmbiguousHalt` 隔离区，直至银行对账单对账或人工确认裁定投递状态。
4. **硬件、存储引擎与供应链 TCB（`Law 4` / `HB-03`、`HB-06`、`HB-08`）**：
   - Wall 2 保证不延伸至 DRAM 比特翻转、PostgreSQL 或 TigerBeetle 内部静默存储损坏、被攻破的 HSM 固件、OS 内核缺陷，或超出 `.text.gift_ct` 程序计数器模型的微架构瞬态执行侧信道（如 Spectre）。生产部署**必须**将 Gift 的 `GFCBOR1` 校验和与可复现构建同 ECC 内存、经认证的数据库复制、硬件安全模块（HSM）以及 CPU 数据无关定时指令（`FEAT_DIT` / `DOITM` / `Zkt`）结合使用。
5. **`v0.2.0` 基线的实现边界**：
   - 如 `OPEN_GAPS.md` 所追踪，跨 Gates 2–4 的完整源码契约 VC 降级（`GAP-V3-01`）、`gift-ops` 的实时持久化后端（`GAP-V3-04`），以及可执行编译器与验证器 crate 的机械化 Level 3 / T3 Rust-to-Lean 提取均属于正在推进的工程里程碑，而非`v0.2.0` 已完成的保证。在 `GAP-V3-01` 闭合前，基于 `v0.2.0` 的生产金融部署**必须**将 Wall 2 Gate 1 校验视为承诺验证，并与 `UpqVm` 差分测试及 `Dst` 仿真配合使用。当前签出版本的范围见[信任边界](../../../../../TRUST_BOUNDARY.md)和[开放工程缺口](../../../../../OPEN_GAPS.md)。

## 交叉引用与架构锚点

- **领域架构图谱（`D01`–`D10`）**：[领域架构图谱](README.md)
- **零关键字十大领域闭合契约**：[RFC-004：世界行业十大领域闭合](../../../../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)
- **MECE 概念边界宪法**：[RFC-005：MECE 概念边界宪法](../../../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- **十大领域可视化架构图**：[G29：世界十大行业领域](../../../../diagrams/mmd/G29_world_ten_industry_domains.mmd)
- **规范核心与验证边界**：[Clean Spec v1.0](../../../../../spec/README.md) · [信任边界](../../../../../TRUST_BOUNDARY.md) · [未决缺口](../../../../../OPEN_GAPS.md)
