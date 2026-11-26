# Gift 标准库 `std/`（E-07 · `v0.5` 核心 7 模块与 `EB-3` 演进映射）

本目录存放 Gift 语言的真实 P-1 `.gift` 标准库源码，对应工程路线图 `E-07` 与 [`ADR-073`](../docs/adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) 锁定的 `EB-3` 分阶段交付切线。所有源码严格遵循 [`tokens.json`](../docs/spec/ref/tokens.json) 与 [`grammar.ebnf`](../docs/spec/ref/grammar.ebnf) 确立的 **P-1 零重载 22 关键字表层语法**（16 全局 + 4 上下文 + 2 循环域；0 分号 `;`、0 `@` 属性、0 `/*` 块注释、0 `?.` 可选链、0 已淘汰关键字 `pub`/`let`/`var`/`if`/`while`/`return`/`as`/`decreases`/`with_lease`）。

## 1. `v0.5` 核心 7 模块总览

在 `EB-3` 三阶段切线（[`V01_VERTICAL_SPINE_CHECKLIST.md`](../docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md) 与 [`ENGINEERING_ROADMAP_45_CLOSURE.md`](../docs/governance/ENGINEERING_ROADMAP_45_CLOSURE.md)）中，`v0.5` 生产核心阶段率先落地 7 个关键语义与边界契约模块，覆盖纯代数基础类型、零漂移定点金融算术、信息流安全格、网络/数据库/事件 `port` 边界及统一权限裁决核：

| 模块文件 | 模块路径 | 核心类型与契约 | 关键不变量 / 边界机制 |
| :--- | :--- | :--- | :--- |
| [`core.gift`](./core.gift) | `std.core` | `Ordering`、`Option<T>`、`Result<T, E>`、`Outcome<T, E>`、`BoundedSlice<T>`、`BoundedCursor` | 四态 `Outcome` 权限单调收缩格（`Ok <= Fail <= Cancel <= Halt`）；切片边界 `offset + len <= cap`；游标单调前移 `keep pos >= old(pos)` |
| [`decimal.gift`](./decimal.gift) | `std.decimal` | `Decimal`、`RoundMode`、`DecimalPair`、`ZeroDriftLedger` | `scale` 合法区间 `0..=18`；显式 `round(expr, mode)` 确定性舍入；双录借贷零漂移守恒 `keep total_debit - total_credit == old(total_debit) - old(total_credit)` 与 Hamilton 无损分摊 |
| [`security.gift`](./security.gift) | `std.security` | `ConfLevel`、`IntegLevel`、`Qual<T, C, I>`、`Secret<T>`、`Untrusted<T>`、`Verified<T>`、`Principal`、`AuthzProof`、`InformationFlowGuard` | 机密性 $\times$ 完整性安全格无干扰校验（防降级不变量）；`AuthzProof` 有效期下界 `expires_at_ms > issued_at_ms`；高水位与脱敏审计单调记录 |
| [`net.gift`](./net.gift) | `std.net` | `HttpMethod`、`HttpRequest`、`HttpResponse`、`RpcRequest`、`RpcResponse`、`port HttpClient`、`port RpcClient` | Zone B/C 外部网络 `port` 隔离；所有外部调用强制受 `within 5s` / `within 2s` 超时预算与载荷上界约束；非可信响应以 `Untrusted<HttpResponse>` 隔离 |
| [`db.gift`](./db.gift) | `std.db` | `IsolationLevel`、`TxStatus`、`TenantContext`、`OccVersion`、`IdempotencyToken`、`TxHandle`、`CommitReceipt`、`TxLedger`、`port Db` | 行级租户隔离强制启用（`always rls_enforced == true`）；OCC 版本校验、幂等提交键与可串行化事务 `within` 预算 |
| [`events.gift`](./events.gift) | `std.events` | `DeliveryStatus`、`EventEnvelope`、`DeadLetterRecord`、`MonotonicWatermark`、`port Outbox`、`port Inbox` | 事务性 Outbox/Inbox 边界；分区高水位严格单调递增（`keep high_watermark >= old(high_watermark)`）；超限消息死信隔离不变量 `attempts >= max_attempts` |
| [`auth.gift`](./auth.gift) | `std.auth` | `Role`、`Permission`、`AuthDecision`、`AbacContext`、`RebacTuple`、`AccessRequest`、`LeastPrivilegeKernel`、`port RelationStore` | 默认拒绝不变量（`always default_deny == true`）；RBAC 最小权限（审计员只读）、ABAC 租户隔离与 MFA、ReBAC 关系与 Zanzibar `ZedToken` 新鲜度联合裁决 |

## 2. `EB-3` 分阶段切线与 `v1.0` 30 模块演进映射

[`stdlib.sig`](../docs/spec/ref/stdlib.sig) 定义了 Gift 完整标准库的 **30 个模块**签名规范（7 个 `v1.0 Core` 基础模块 + 23 个 `v1.1+` 领域与 Zone C 扩展模块）。依据 `EB-3` 分阶段工程切线，下表给出本目录 `v0.5` 7 大核心实现向完整 30 模块目录的演进映射关系：

| 序号 | 标准库模块（[`stdlib.sig`](../docs/spec/ref/stdlib.sig)） | 分层定位 | `EB-3` 落地阶段 | 当前 `std/` 状态与演进说明 |
| :---: | :--- | :--- | :--- | :--- |
| 01 | `std.core` | Core | **`v0.5` 已落地** | 对应 [`core.gift`](./core.gift)；`v1.0` 补齐 `StaleSnapshot<E>` 与 `OccHandle<E>` 完整并发句柄签名 |
| 02 | `std.text` | Core | `v1.0` 扩展 | UTF-8 NFC 规范化不可变文本与零 Bidi 控制符纯值方法 |
| 03 | `std.bytes` | Core | `v1.0` 扩展 | 零拷贝不可变字节缓冲、`ByteCursor` 与常量时间比较 `eq_ct` |
| 04 | `std.collections` | Core | `v1.0` 扩展 | 确定性纯值持久化集合（`List`、BTree 规范序 `Map`/`Set`） |
| 05 | `std.bounded` | Core · Zone A | `v1.0` 扩展 | 编译期定界零分配容器（`BoundedVec`/`BoundedMap`/`BoundedSet`/`BoundedArena`） |
| 06 | `std.decimal` | Core | **`v0.5` 已落地** | 对应 [`decimal.gift`](./decimal.gift)；`v1.0` 接入名义币种/量纲参数 `Decimal<C, S>` 与 `I256` 中间算术 |
| 07 | `std.time` | Core | `v1.0` 扩展 | 确定性单调/墙钟 `port Clock`、`Instant` 与 `Duration` 算术 |
| 08 | `std.units` | Domain Extension | `v1.0` / `v1.1+` | 编译期 $\mathbb{Z}^k$ SI 物理量纲与 ISO-4217 货币单位 |
| 09 | `std.math` | Domain Extension | `v1.0` / `v1.1+` | 精确整数与有界有理数辅助函数（`clamp`/`gcd`/`lcm`/`checked_pow`） |
| 10 | `std.float` | Zone C Extension | `v1.0` / `v1.1+` | 严格隔离于 Zone C 的 IEEE-754 `totalOrder` 规范化浮点 `TotalF64` |
| 11 | `std.security` | Domain Extension | **`v0.5` 已落地** | 对应 [`security.gift`](./security.gift)；`v1.0` 补齐底层 `ct_eq` 与 `zeroize` 运行时原语 |
| 12 | `std.crypto` | Domain Extension | `v1.0` / `v1.1+` | 确定性密码学原语（BLAKE3、SHA-256、HMAC、Ed25519、AEAD） |
| 13 | `std.codec` | Domain Extension | `v1.0` / `v1.1+` | 规范线协议编解码（`GFCBOR1`、JCS Canonical JSON、严格 UTF-8 NFC） |
| 14 | `std.task` | Domain Extension | `v1.0` / `v1.1+` | 基于四态 `Outcome` 格的结构化并发（`parallel`/`race`/`CancellationToken`） |
| 15 | `std.stream` | Domain Extension | `v1.0` / `v1.1+` | 拉取式融合流 `Stream<T>`、有界通道与背压映射 |
| 16 | `std.io` | Zone C Extension | `v1.0` / `v1.1+` | 宿主外部 I/O 边界端口（`port FileSystem`、`port Console`） |
| 17 | `std.net` | Zone C Extension | **`v0.5` 已落地** | 对应 [`net.gift`](./net.gift)；`v1.0` 补齐 `port HttpServer` 与 `port Tcp` |
| 18 | `std.db` | Domain Extension | **`v0.5` 已落地** | 对应 [`db.gift`](./db.gift)；`v1.0` 补齐类型化关系查询管道 `RelPlan` 与 `OccHandle<E>` |
| 19 | `std.cache` | Domain Extension | `v1.0` / `v1.1+` | 基于 `StaleSnapshot<T>` 的防穿透缓存、`singleflight` 与 GCRA 限流 |
| 20 | `std.events` | Domain Extension | **`v0.5` 已落地** | 对应 [`events.gift`](./events.gift)；`v1.0` 补齐 CDC 墓碑与多分区幂等派发 |
| 21 | `std.ledger` | Domain Extension | `v1.0` / `v1.1+` | 分布式状态与演化原语（`BelnapVoucher`、`EscrowCrdt`、`DbspZSet`、`EpochMigration4D`） |
| 22 | `std.governance` | Domain Extension | `v1.0` / `v1.1+` | 写租约与工作区验证治理（`LeaseManager`、`WriteLease`、`ImpactGraph`、`RecoveryReceipt`） |
| 23 | `std.auth` | Domain Extension | **`v0.5` 已落地** | 对应 [`auth.gift`](./auth.gift)；`v1.0` 补齐 `Session<Role>` 类型状态会话与完整租户路由 |
| 24 | `std.flags` | Domain Extension | `v1.0` / `v1.1+` | `StepCtx` 锚定确定性特性开关与 `KillSwitch` 重放 |
| 25 | `std.cron` | Domain Extension | `v1.0` / `v1.1+` | 时区感知确定性计划任务求值 `CronSchedule` |
| 26 | `std.search` | Domain Extension | `v1.0` / `v1.1+` | 混合检索（BM25+Vector RRF）返回安全限定快照 `StaleSnapshot<Qual<SearchHit, Public, Untrusted>>` |
| 27 | `std.analytics` | Zone C Extension | `v1.0` / `v1.1+` | Arrow/Parquet `GFCAS2` 列式流聚合（严格隔离于 Zone C） |
| 28 | `std.obs` | Domain Extension | `v1.0` / `v1.1+` | 基数受限可观测性（W3C `TraceContext`、`ObsSafe` 与 `Secret` 自动脱敏） |
| 29 | `std.test` | Domain Extension | `v1.0` / `v1.1+` | 确定性仿真测试（`SimClock`、`SimNet`、`SimDb`、SplitMix64 种子驱动器） |
| 30 | `std.ai` | Zone C Extension | `v1.0` / `v1.1+` | 外部 AI 代理边界隔离（`Untrusted<AgentProposal>`、`PolicyGate`、`GFTREC01` 重放） |

## 3. 权威规范与参考示例

- **词法与文法真源**：[`docs/spec/ref/tokens.json`](../docs/spec/ref/tokens.json)、[`docs/spec/ref/grammar.ebnf`](../docs/spec/ref/grammar.ebnf)、[`docs/spec/ref/stdlib.sig`](../docs/spec/ref/stdlib.sig)
- **宪政与语义规范**：[`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[`docs/spec/M4_SEMANTICS_TYPES_PROOFS.md`](../docs/spec/M4_SEMANTICS_TYPES_PROOFS.md)
- **架构裁决与阶段切线**：[`ADR-072`](../docs/adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)、[`ADR-073`](../docs/adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)、[`V01_VERTICAL_SPINE_CHECKLIST.md`](../docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md)
- **P-1 表层参考示例**：[`examples/basics/01_ledger_transfer.gift`](../examples/basics/01_ledger_transfer.gift)、[`examples/basics/03_port_boundary_audit.gift`](../examples/basics/03_port_boundary_audit.gift)
