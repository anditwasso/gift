> **语言**: [English](../../../../domains/D02_CLOUD_BACKEND_SAAS_AND_DISTRIBUTED.md) | **简体中文**

# 领域 D02：云后端、SaaS、分布式微服务、搜索、OLAP 与 CDC

> **规范性领域架构说明** —— 定义 Gift Core v1.0 中面向多租户云后端、分布式 SaaS 微服务、事件驱动工作流、搜索、列式分析（OLAP）与变更数据捕获（CDC）的互斥且完备（MECE）架构。本领域的所有能力均严格在冻结的 **21 词 LL(1) 语法**（`+0` 全局关键字）内表达，并对隔离的 Wall-2 独立可信计算基（TCB）（`gift-tcb-core`、`gift-mk-*`、`gift-verdict-mux`、`gift-verifier`）保持 **`+0` SLOC** 增量。

## 1. 领域范围与 MECE 子域分解

本规范将云后端与分布式系统工程划分为六个互不重叠的子域。每个运行时关注点都精确映射到唯一主子域、显式的 Gift 执行分区以及具体的标准库模块（已存在于 `std/MANIFEST.json` 中，或作为下文所述的增量 Zone B/C 库扩展）。

| 子域 | 业务范围 | 现有 `std.*` 模块 | 增量三元组模块 | 主分区与能力 |
| :--- | :--- | :--- | :--- | :--- |
| **2.1 多租户 SaaS API** | HTTP/1.1-2-3、基于 HTTP/2 的 gRPC、WebSocket 成帧、TLS 1.3 终结、入口资源上限、优雅 SIGTERM 排空 | `std.http`、`std.tls`、`std.net`、`std.signal`、`std.json`、`std.cbor`、`std.observe` | 无 | Zone B 编排 + Zone C `port`（`AllowNet`、`AllowEnv`） |
| **2.2 认证、授权与 ReBAC** | 令牌校验、密封 `TenantCap`、RBAC/ABAC 策略谓词、带 `ZedToken` 因果性的 Zanzibar ReBAC、RLS 纵深防御 | `std.auth`、`std.crypto`、`std.secret`、`std.sql` | 无 | Zone A 纯策略 + Zone B/C `AuthPort`（`AllowNet`） |
| **2.3 事件驱动收/发件箱与 Saga（`R1`–`R8`）** | 事务性发件箱/收件箱、带栅栏的单写者派发、CloudEvents/`GFCBOR1` 信封、LIFO Saga 补偿、三方对账 | `std.events`、`std.outbox`、`std.tx`、`std.reconcile`、`std.outcome4` | 无 | Zone A 转移内核 + Zone B/C `OutboxPort`/`EventsPort`/`TxPort`（`AllowNet`、`AllowFs`） |
| **2.4 缓存、限流与特性开关** | 带 `StaleCache<T>` 污点隔离的有界 TTL/SWR 缓存、令牌桶/GCRA 限流器、纪元固定的特性开关与熔断开关 | `std.cache`、`std.ratelimit`、`std.flags` | 无 | Zone A 准入/求值算术 + Zone B/C 端口（`AllowNet`、`AllowClock`、`AllowEnv`） |
| **2.5 民用 Cron 与持久化工作流** | 基于固定 IANA `TzDb` 的时区感知民用周期调度、夏令时消歧、精确一次 CAS 触发、`PersistedCPS`（`GSP2`）检查点 | `std.cron`、`std.tz`、`std.time`、`std.duration`、`std.uuid` | 无 | Zone A 周期/步进算术 + Zone B/C `CronPort`（`AllowClock`） |
| **2.6 搜索、OLAP 与 CDC 三元组** | 混合 BM25 + 向量 RRF 搜索、基于 `GFCAS2` 的 Arrow/Parquet 列式 OLAP、带 `GFENV1` GDPR 密码粉碎墓碑的双通道 CDC | `std.cbor`、`std.hash`、`std.secret`、`std.tx` | `std.search`、`std.analytics`、`std.cdc` | Zone A RRF/栅栏算术 + Zone B/C 现成库优先适配器（`AllowNet`、`AllowFs`、`AllowClock`） |

### 1.1 子域 2.1：多租户 SaaS API（HTTP、gRPC、WebSocket）

多租户 SaaS 入口在 Zone C 适配器（`std.http`、`std.net`）内部完成 TLS 1.3 终结（`std.tls`），以及结构化 HTTP/1.1-2-3、gRPC（HTTP/2 成帧配合 Zone C 编解码器背后的 `GFCBOR1` 或 Protobuf 载荷）与 WebSocket 流处理。

1. **有界入口信封**：每个入站帧**必须**先通过 `is_request_within_limits(req, lim)`（`std.http`），方能进入 Zone B 业务编排。头部数量（`max_headers`）、载荷长度（`max_body_bytes`）与单请求截止时间（`timeout_ms`）均被确定性校验；超限或畸形载荷直接在 Zone C 外围拒绝，绝不触及事务性数据库连接池。
2. **非可信入口包装**：所有经网络解码的载荷从 Zone C 跨越进入 Zone B 时均包装为 `Untrusted<T>`。Zone A 核心状态机**严禁**直接接收 `Untrusted<T>`；Zone B 必须在构造已校验的 Zone A 输入前完成结构与语义约束校验。
3. **优雅排空（`std.signal`）**：收到 `SIGTERM` 时，专用的 `control_plane_rt` 将 `/readyz` 标记为未就绪，停止接收新连接，并执行有界注水式排空（`GIFT_SHUTDOWN_GRACE_MS = 25_000`），将未耗尽的入口排空时间动态让渡给活跃的 `E2` 外部效应结算，使滚动部署最大限度减少未决派发状态。

### 1.2 子域 2.2：认证、授权与 ReBAC（`TenantCap`、Zanzibar / `ZedToken`）

授权机制严格分离**认证**（在 Zone C 外围校验密码学令牌）、**粗粒度租户与角色门控**（Zone A 纯决策逻辑）以及**细粒度基于关系的访问控制（ReBAC）**（带因果新鲜度令牌的 Zone C Zanzibar 图查询）。

1. **密封能力见证（`std.auth`）**：`AuthPort.verify_token` 生成 `AuthToken`，`AuthPort.issue_tenant_cap` 生成 `TenantCap { tenant_id, required_role_bit, min_issued_at_ms }`。`TenantCap` 构造器被密封在 `std.auth` 内部，应用代码无法从裸整数伪造租户能力。
2. **编译期授权门控**：编译器在受认证的服务表层强制执行四项静态诊断：
   - `E-AUTH-UNCHECKED-ENDPOINT`：接收外部 `HttpPort` 流量的处理器缺少显式的 `AuthPort` 或 `PublicEndpoint` 能力边界。
   - `E-AUTH-MISSING-TENANT-CAP`：调用租户作用域的 `SqlPort`、`CachePort`、`SearchPort` 或 `AnalyticsPort` 时作用域内缺少有效的 `TenantCap` 见证。
   - `E-AUTH-CROSS-TENANT-MIX`：在单个 `TxScope` 内混用两个不同的 `TenantCap` 值（或带不同租户见证标记的记录）而缺少显式跨租户管理能力。
   - `E-AUTH-MISSING-PROOF`：到达特权状态转移时缺少证明 `granted == true` 的 `AuthVerdict` 见证。
3. **Zone A 纯策略求值**：`authorize_principal(tok, cap, now_ms) -> AuthVerdict` 在 Zone A 中运行，附带经 SMT 校验的契约（`valid_window`、`non_neg_mask`、`pos_role_bit`），产出确定性原因码（`0 = Granted`、`1 = ExpiredOrRevoked`、`2 = TenantMismatch`、`3 = MissingRole`）。
4. **Zanzibar ReBAC 与 `ZedToken` 因果性**：细粒度文档/资源 ACL 委托给 `AuthPort` 背后的 Zone C Zanzibar 引擎（基于 gRPC 的 SpiceDB 或 OpenFGA）。每次权限变更均返回随资源版本持久化的单调 `ZedToken`。后续授权检查传入 `at_least_as_fresh(zed_token)`，彻底杜绝**新敌问题（New Enemy Problem）**（权限撤销后陈旧 ACL 读仍放行访问）。
5. **数据库纵深防御**：即便 Zone B 持有合法的 `TenantCap`，Zone C `SqlPort` 适配器仍会在每个 `TxScope` 内针对受 `FORCE ROW LEVEL SECURITY` 保护的 PostgreSQL 表绑定 `SET LOCAL app.tenant_id = $1`。

### 1.3 子域 2.3：事件驱动收/发件箱与 Saga（`R1`–`R8`）

分布式状态变更绝不向数据库与消息代理执行双写。所有跨服务副作用与多步 Saga 均遵循八项规范性可靠性不变量（`R1`–`R8`）：

| 不变量 | 名称 | 规范性规则与机制 |
| :--- | :--- | :--- |
| **`R1`** | **原子状态 + 发件箱提交** | 领域状态更新与 `OutboxPort.enqueue` 在完全相同的线性 `TxScope`（`std.tx`）内执行，保证崩溃时零事件丢失。 |
| **`R2`** | **对称事务性收件箱** | 消费者在与 Zone A 状态转移相同的 `TxScope` 内通过 `ON CONFLICT DO NOTHING` 将 `(source_id, event_id)` 记入 `event_inbox`，将至少一次投递转化为精确一次状态变更。 |
| **`R3`** | **单调带栅栏派发** | 中继器通过 `claim_record(rec, fence)`（`std.outbox`）将发件箱行从 `Pending(0)` 推进至 `Dispatching(1)`，要求 `fence.worker_epoch >= rec.fence_epoch`。过期工作节点在 `complete_delivery` 时失败（`never stale_worker: rec.fence_epoch != worker_epoch`）。 |
| **`R4`** | **连续分区/键水位线** | 有序消费者校验 `validate_delivery(ev, cursor, max_payload_bytes)`（`std.events`）并严格单调推进 `EventCursor`（`ev.sequence_no == cursor.last_sequence_no + 1`）。大载荷（> 4 KiB）使用 `GFCAS2` 认领凭据引用，避免消息代理帧膨胀。 |
| **`R5`** | **有界重试与非阻塞死信队（DLT）** | 失败派发通过 `fail_or_dead_letter` 递增 `attempt_count`。超过 `max_attempts`（默认 `24`）或 `MAX_OUTBOX_AGE_SECS`（`21_600` s / 6 h）后，记录转移至冷存储（`e2_dlq`）的 `DeadLettered(3)`，绝不阻塞无关主键。 |
| **`R6`** | **有界 LIFO Saga 补偿** | 多步持久化工作流在有界 LIFO 栈（`MAX_COMPENSATE_FRAMES = 256`，在外部派发前检查）上注册补偿动作。遇到 `Outcome4.FAIL` 或 `Outcome4.CANCEL` 时，按逆序以幂等键执行补偿。 |
| **`R7`** | **三路 E2 派发分类** | 每个外部副作用（`E2`）均被静态分类为 `IdempotentE2`（可安全重试直至 `DLQ_RETRY_EXHAUSTED`）、`ReconcilableE2`（路由至回查状态 `DLQ_RECONCILE_PENDING`）或 `OpaqueNonIdempotentE2`（`DISPATCHING` 期间崩溃立即升级为 `AMBIGUOUS_HALT`，绝不自动重试）。 |
| **`R8`** | **三方账本对账** | 周期性 `std.reconcile` Saga 在有界 RAM 中流式比对内部账本快照、发件箱回执与外部交易对手对账单（CSV/MT940/ISO20022），捕获静默预言机漂移并生成可审计差异工单。 |

### 1.4 子域 2.4：缓存、限流与特性开关

1. **污点隔离缓存（`std.cache`）**：缓存读取返回 `StaleCache<T>`（密封的 Zone B 包装器）。类型系统禁止在未于 `TxScope` 内重读权威状态的情况下将 `StaleCache<T>` 传入 Zone A 权威变更（`E2` 写入或余额检查）。`classify_entry(entry, now_ms)` 在严格 `CacheQuota` 界限（`admit_quota`）下将条目确定性分类为 `Fresh(1)`、`StaleUsable(2)` 或 `Expired(3)`。Zone C 适配器将本地有界 `moka` 缓存与分布式 Redis/Valkey、singleflight 请求合并以及 $O(1)$ 标签代际失效结合。
2. **混合 GCRA 与令牌桶限流（`std.ratelimit`）**：`refill_tokens`/`check_allow` 与 `gcra_allow`/`gcra_advance` 均为经验证的 Zone A 算术内核，强制单调时钟（`never clock_regression`）与非负余额（`keep non_neg_remaining`）。Zone C 适配器将进程内本地限流器（`governor`）与原子 Valkey/Redis GCRA 脚本及显式失效模式（安全/计费端点采用 `FailClosed`；非关键只读 API 采用 `DegradeToLocal`）结合。
3. **纪元固定特性开关（`std.flags`）**：`evaluate_flag(rule, ctx)` 计算 `[0, 9999]` 内的确定性基点分桶（`compute_bucket_bps`），具有显式 `kill_switch` 优先级（`reason_code = 1`）与最低应用版本门控（`reason_code = 2`）。对于长周期持久化工作流，`FlagsPort.pin_epoch(tenant_id)` 将开关求值纪元捕获至工作流的 `PersistedCPS` 头部，使灰度比例调整时飞行中重放永不分叉。

### 1.5 子域 2.5：民用 Cron 与持久化工作流

1. **静态禁止 UTC 锚定周期调度（`E-CRON-UTC-RECURRENCE`）**：向 UTC 时间戳累加固定 86,400 秒偏移量会在夏令时（DST）切换时出错。Gift 拒绝基于裸 UTC 算术计算的周期性民用调度，要求在固定 IANA `TzDb`（`std.tz`、`std.cron`）上对持久化的 `(CivilRecurrence, TzId, Disambiguation, OverlapPolicy, MisfirePolicy)` 求值。
2. **精确一次触发**：每次调度触发派生确定性 BLAKE3 `occurrence_id = blake3("GIFT:CRON:OCC:V1\0" || tenant_id || job_id || civil_slot)`，并在调用 `advance_schedule` 前通过原子 `TxScope` CAS 认领执行权。错过的时钟滴答会被确定性计数（`count_missed_ticks`）并按 `MisfirePolicy`（`Skip`、`CoalesceOne`、`CatchUpBounded`）处理。
3. **持久化工作流（`PersistedCPS`）**：长周期编排在跨越 `Net`、`Clock` 或人工审批边界时，将活跃局部变量序列化为规范 `GSP2` 检查点。所有跨越挂起点的活跃值**必须**满足 `Persisted(T) => Codec(T) && Send(T)`（`E-CAP-NOT-PERSISTED`）。

### 1.6 子域 2.6：缺失的 `std.search` / `std.analytics` / `std.cdc` 三元组

`std/MANIFEST.json` 当前收录了 58 个模块，尚未包含 `std.search`、`std.analytics` 或 `std.cdc`。这三个模块以**零新增关键字**与**零 Wall 2 变更**作为 Zone B/C 纯库扩展补齐云后端三元组，并遵守一条不可妥协的隔离律：

> **零 OLTP / Zone A 污染不变量**：Zone A 纯内核与事务性 OLTP 数据库（`TxScope`）**绝不能**执行倒排全文扫描、列式 OLAP 聚合或近似最近邻（ANN）向量检索。`std.search` 或 `std.analytics` 返回的每条记录均双重包装为 `StaleView<Untrusted<T>>`（密封构造器）。若要基于搜索命中或分析结果变更权威状态，Zone B **必须**提取实体标识符，在有效 `TenantCap` 下于 `TxScope` 内重读权威聚合，并运行 Zone A 转移内核。

1. **`std.search`（全文检索与混合 BM25 + 向量 RRF）**：
   - 暴露强类型 AST 查询（`SearchQuery`、`HybridQuery`），零原始查询字符串拼接（彻底消除 Lucene/DSL 注入）并强制下推 `TenantCap` 过滤条件。
   - Zone C 适配器在 `SearchPort` 之后封装现成库优先引擎（嵌入式单节点采用 `tantivy`，容错 SaaS 搜索采用 `meilisearch-sdk`，多 TB 集群采用 `opensearch`，ANN 向量采用 `pgvector`/`qdrant-client`）。
   - **确定性混合 RRF 融合（Zone A）**：并发 Zone B 扇出取回排序后的 BM25 与向量候选列表，随后调用使用定标 `I64`（`ScaledI64`，精度 $10^9$）倒数排序融合（Reciprocal Rank Fusion）的 Zone A 纯融合内核：
     $$\text{RRF}(d) = \sum_{r \in \{\text{bm25}, \text{vec}\}} \left\lfloor \frac{w_r \cdot 10^9}{k + \text{rank}_r(d)} \right\rfloor, \quad k = 60$$
     同分按 `(rrf_score_desc, doc_id_asc)` 规范打破平局，确保搜索排序在不同架构与重放间逐位一致。
   - 可选通过 `SearchPort.wait_watermark(tenant_cap, tx_lsn, deadline_ms) -> Outcome4<Bool, SearchErr>` 获得有界读己之写（read-your-writes）新鲜度。
2. **`std.analytics`（基于 `GFCAS2` Arrow/Parquet 的列式 OLAP）**：
   - 暴露强类型关系/Substrait 兼容 `AnalyticsQuery` 计划，强制 `TenantCap` 作用域与有界内存/行数预算（`within MemBudget(...)`）。
   - Zone C 适配器封装 `duckdb` + `arrow` + `parquet`（在 $O(1)$ 宿主 RAM 中直接流式读取内容寻址 `GFCAS2` `CasStreamRef` 对象）与 `clickhouse`（`RowBinary`/`ArrowStream`、`ReplacingMergeTree(lsn)`），以及可选的 `dbsp` 增量流式汇总。
   - 大型导出返回 `StaleView<CasStreamRef>`，而非在 Zone B 堆内存中缓冲结果集。
3. **`std.cdc`（双通道 CDC 与 `GFENV1` GDPR 密码粉碎）**：
   - **通道 1（事务性 `e2_outbox` 中继，默认）**：Zone C 中继器尾部跟踪 `e2_outbox`（`LISTEN gift_cdc` + `FOR UPDATE SKIP LOCKED` 键集游标），将规范的 `GFCBOR1` `CdcRecord { tenant_id, schema_fp, lsn, op, subject_id, pii_envelope_ref }` 流式推送至搜索/OLAP 汇或可选的 Kafka/Redpanda/NATS 代理。
   - **通道 2（逻辑复制，高 TPS）**：Zone C `pgoutput` 复制消费者或 Debezium Postgres 连接器从专用复制槽流式读取 WAL 变更。下游汇以单调 `lsn` 为键幂等应用更新（ClickHouse 中使用 `ReplacingMergeTree(lsn)`；OpenSearch 中使用 `version_type=external`）。
   - **GDPR 密码粉碎墓碑管线**：
     - 编译期无 `@pii` 静态字段分类（通过 `std.secret` 中的 `Secret<T>` / `PiiField<T>` 包装类型，若任何 PII 类型列被投影至搜索或 OLAP Schema 却缺少 `subject_id` 键或 `Redact` 投影，则触发 `E-CDC-PII-UNSHREDDABLE`）。
     - 主体擦除销毁每主体独立的 `GFENV1` 数据加密密钥（DEK），并原子地向 `e2_outbox` 发射 `CdcOp.ShredSubject { tenant_id, subject_id, shred_lsn }`。
     - 下游汇物理清除已删除分段（Tantivy 分段合并、OpenSearch `_forcemerge?only_expunge_deletes=true`、ClickHouse `DELETE` + `OPTIMIZE TABLE FINAL`、`GFCAS2` Parquet 行组重写 + Merkle GC），并返回由持久化 Saga 追踪的签名 `ShredReceipt`。
     - 每个汇按 `(tenant_id, subject_id)` 维护单调 `shred_lsn` 栅栏，丢弃任何 `rec.lsn < shred_lsn` 的延迟或重放 `CdcRecord`，防止僵尸 PII 复活。

## 2. 向 Gift 核心原语的精确映射

领域 D02 中的每项架构关注点均平滑降级至 Gift 既有的核心原语，无需增加任何语言表层语法。

### 2.1 三区隔离与效应行

在 Gift Core v1.0 中，Zone B 函数通过上下文 `by` 子句声明其效应行（例如 `by Db, Net, Auth, Clock`），在类型与效应系统（`JPI_5`）中表示语义效应行 `! Db, Net, Auth, Clock`。

| 层级 | 分区 | 效应行（`by ...`） | 允许的原语 | 禁止的操作 |
| :--- | :--- | :--- | :--- | :--- |
| **纯策略与状态机** | **Zone A** | 空（纯函数） | `always`、`keep`、`never`、`within`、`I64..I128`、`Decimal<S>`、`BoundedVec/Map`、`Outcome4`、`GFCBOR1` 线协议类型 | 任何 `port` I/O、`Clock`、`Net`、`Db`、`Auth`、未经校验的 `Untrusted<T>`、`StaleCache<T>`、`StaleView<T>`、`CowClone`（默认 `never: CowClone`） |
| **工作流与服务编排** | **Zone B** | `by Db, Net, Auth, Clock`（按函数取子集） | `port` 调用、`TxScope`、`PersistedCPS` 挂起、结构化并发、`std.events`/`outbox`/`cache`/`ratelimit`/`flags`/`cron`/`search`/`analytics`/`cdc` | 裸指针（`PtrInt`）、`unsafe`、无 `Clock` 的环境墙上时钟、未受保护的 `Secret<T>` 持久化 |
| **宿主与外部适配器** | **Zone C** | 受能力门控的宿主 `port`（`AllowNet`、`AllowFs`、`AllowClock`、`AllowEnv`） | `gift_host_firewall`（`catch_unwind` + `QuarantineGuard` + `TenantQuota`）背后的现成库优先 Rust/FFI crate（`sqlx`、`tonic`、`rdkafka`、`tantivy`、`duckdb`、`jiff`、`moka`、`governor`） | 直接访问 Wall 2 TCB；在入口绕过 `Untrusted<T>` 包装 |

### 2.2 CALM 三层单调性分类

立足于 CALM 定理（一致性即逻辑单调性，已在 `proofs/lean4/Gift/Distributed/Gift06_DistributedCalmMpstLocks.lean` 中形式化），Gift 将每个分布式操作划分为三个协调层级，使编译器与运行时仅在非单调性确实需要时才插入共识或事务屏障：

| CALM 层级 | 代数性质 | 协调要求 | 领域 D02 示例 |
| :--- | :--- | :--- | :--- |
| **Tier 0（单调）** | 膨胀并半格（$x \sqsubseteq x \sqcup y$），对顺序与重复不敏感 | **零协调**（0 RTT）；可安全本地执行、异步扇出与并行合并 | `event_inbox` 去重插入、只追加审计日志、`shred_lsn` 墓碑水位线、`Outcome4` 严重度并（`OK ⊑ FAIL ⊑ CANCEL ⊑ HALT`）、单调指标计数器 |
| **Tier 1（因果 / 有界）** | 相对于因果前沿或读水位线单调 | **有界因果令牌**（0–1 RTT）；无全局锁 | Zanzibar ReBAC `at_least_as_fresh(zed_token)`、`SearchPort.wait_watermark(tx_lsn, deadline_ms)`、`FlagContext.pinned_epoch`、`EventCursor` 单分区连续水位线 |
| **Tier 2（非单调）** | 读取否定/缺失或强制全局守恒/排他性 | **强制协调屏障**（`TxScope` Serializable / 带栅栏 CAS / Raft 法定人数） | 账本扣款（`l.from_bal >= amt`）、`claim_record` `DISPATCHING` 租约获取、`CronPort` 触发 CAS 认领、`TenantQuota` 硬上限检查、`Privacy.shred_subject` DEK 销毁 |

### 2.3 `PersistedCPS`（`GSP2`）与五轴能力格

持久化工作流编译为显式状态机，其挂起帧序列化为规范 `GSP2`（`GFCBOR1` 载荷 + Schema 指纹 + 固定特性开关/认证纪元）。

1. **五轴能力强制执行**：跨越挂起点存活的每个局部变量**必须**满足 `Persisted(T)`，它蕴含 `Codec(T) && Send(T)`。不可序列化句柄（`TxScope`、打开的套接字、`BufLease`）与 `Secret<T>` 明文在跨越挂起点时被静态拒绝（`E-CAP-NOT-PERSISTED`、`E-SEC-PC-PERSIST`）。
2. **确定性资源上限**：
   - `MAX_CPS_FRAME_BYTES = 262_144`（256 KiB；达到 `65_536` 字节时通过 `W-DUR-FRAME-LARGE` 发出警告）。
   - `MAX_CPS_RECURSION_DEPTH = 16`（保证 `16 * 3 = 48 < GFCBOR1 MAX_DECODE_DEPTH(64)`，确保持久化帧绝不会反序列化失败）。
   - 每次工作流运行 `MAX_COMPENSATE_FRAMES = 256`。
   - 每次运行 `MAX_CPS_CHECKPOINTS = 10_000`（无界循环**必须**调用 `continue_as_new` 以避免 $O(N^2)$ WAL 放大）。
   - **租户作用域 `CasRef` 自动卸载**：超过 `4_096` 字节的载荷或补偿参数自动卸载至以 `(tenant_id, blake3("GIFT:CAS:BLOB:V1\0" || tenant_id || cbor_bytes))` 为键的 `GFCAS2`，在保持 WAL 行紧凑的同时防止跨租户去重侧信道（上限：每帧 `64` 个 blob、单 blob `16 MiB`、单工作流 `64 MiB`）。

### 2.4 `Outcome4` 四态恢复半格

所有分布式调用均返回 `Outcome4<T, E>`（`OK(0) ⊑ FAIL(1) ⊑ CANCEL(2) ⊑ HALT(3)`）：

- **`OK(0)`**：转移成功；推进游标或检查点。
- **`FAIL(1)`**：可恢复的领域错误或瞬态传输错误（`408`/`429`/`5xx`）。可参与有界重试、熔断器计数或 Saga 补偿。
- **`CANCEL(2)`**：结构化并发取消或停机截止时间。**严禁**自动重试；按序干净地回滚已注册的 LIFO Saga 补偿。
- **`HALT(3)`**：确定性故障（算术陷阱、契约违背、panic 防火墙触发，或 `OpaqueNonIdempotentE2` 崩溃导致的 `AMBIGUOUS_HALT`）。**严禁**自动重试；冻结工作流等待带栅栏的运维裁决（`resolve-halt --fence <tok>`）并记入不可变审计日志。

### 2.5 Jepsen 与确定性仿真测试（DST）对等性

领域 D02 中的每个 Zone C `port` 均配备一个在 `UpqVm` 上运行的确定性内存孪生体，使用带种子的伪随机数生成器（`ChaCha8Rng`）、离散事件优先队列（`EventPQ`）与 `GFTREC01` 回放轨迹记录：

- `SimNet` + `SimDb`：模拟非对称网络分区、数据包乱序/丢包/重复、带撕裂未提交状态的崩溃恢复，以及 Wing-Gong 线性一致性检查（Jepsen 等价的对抗矩阵）。
- `SimAuthzGraph`：模拟 Zanzibar 元组传播延迟，并验证 `ZedToken` 可杜绝新敌问题违规。
- `SimEventBus` + `SimCdc`：注入重复投递、乱序延迟、代理重启与粉碎中途崩溃，验证零重复状态变更与零僵尸 PII 复活。
- `SimSearch` + `SimAnalytics`：在内存中运行 `tantivy::RamDirectory` + 确定性 `ScaledI64` RRF 与基于 `MemCasStream` 的内存 `duckdb`，无需外部基础设施即可在 5 ms 内完成端到端搜索/OLAP/粉碎对等测试。
- `SimClock`：在 100 ms 内跨越春季前拨与秋季回拨夏令时边界推进 13 个月的虚拟民用日历。

## 3. 压力测试与零关键字缺口闭合

以下高危云端故障模式均严格使用现有 21 个关键字、Zone A/B/C 隔离以及库级 `type`/`port` 抽象闭合（`+0` 关键字、`+0` Wall 2 SLOC）。

### 3.1 防范多租户 IDOR

- **威胁**：租户 A 的已认证用户猜测或重放属于租户 B 的实体 ID、缓存键、搜索过滤器或 CAS blob 哈希（不安全直接对象引用）。
- **闭合方案**：
  1. `AuthPort.issue_tenant_cap` 是 `TenantCap` 的唯一构造器；Zone B 无法从非可信请求参数铸造 `TenantCap`。
  2. 每个数据访问 `port`（`SqlPort`、`CachePort`、`SearchPort`、`AnalyticsPort`、`OutboxPort`）均将 `cap: TenantCap` 作为显式参数，且 `SqlQuery` 拒绝未参数化的原始字符串拼接（`is_taint_clean(q)`）。
  3. Zone A `authorize_principal` 证明 `tok.tenant_id == cap.tenant_id`（不匹配时 `reason_code = 2`）。
  4. Zone C 强制执行绑定 `cap.tenant_id` 的 PostgreSQL `FORCE ROW LEVEL SECURITY`、搜索/OLAP AST 上的无条件 `tenant_id` 过滤下推，以及带租户盐值的 `CasKey` 哈希。

### 3.2 热点分区背压与吵闹邻居隔离

- **威胁**：单个突发租户打满入口线程、Postgres 连接池、发件箱中继器或搜索集群，导致同宿租户饿死。
- **闭合方案**：
  1. **入口准入**：HTTP/gRPC 边缘按租户执行 GCRA（`gcra_allow`），在开启任何 `TxScope` 前以 `429` + `Retry-After` 丢弃超额流量。
  2. **舱壁运行时池**：在 `control_plane_rt`（健康检查/指标/排空）、`ingress_io_rt`（`max_db_conns_per_tenant <= 0.25 * pool_size`、`statement_timeout = 5s`、`lock_timeout = 1s`）与 `cpu_blocking_pool`（编解码/FFI）之间实施物理线程隔离。
  3. **DRR 公平认领**：发件箱与工作流认领器采用两级赤字轮询（Deficit Round-Robin）调度，在竞争时将任意单租户上限限制为 `MAX_SINGLE_TENANT_WORKER_SHARE = 0.50`，空闲时保持工作守恒。
  4. **有界发件箱与两级熔断器**：硬准入上限（单租户-端点 `5,000` 待处理；全局 `50,000`）在 WAL 膨胀前以 `503` 拒绝新入口。全局端点熔断器仅在传输失败、`5xx` 或防火墙 panic 时跳闸；租户-端点熔断器在 `401`/`403`/`429` 时跳闸；客户端 `400`/`404`/`422` 错误绝不触发熔断。`HalfOpen` 探测（最多 `3` 次）仅放行 `IdempotentE2` 或只读对账请求，绝不放行 `OpaqueNonIdempotentE2`。
  5. **协作式循环燃料**：Zone B 循环通过 `within` 预算强制执行有界切片燃料（`100,000` 滴答 / `50 ms`），使任何租户都无法饿死协作式调度器。

### 3.3 毒丸消息死信隔离

- **威胁**：畸形、Schema 不兼容或持续失败的事件阻塞 Kafka/NATS 分区，或在消费者间引发无限重试风暴。
- **闭合方案**：
  1. **入口 `SchemaGate`**：轮询到的每条 `EventEnvelope` 在开启 `TxScope` 前均经 `validate_delivery(ev, cursor, max_payload_bytes)` 检查。无效信封（`error_code = 1`）直接路由至 `EventsPort.dead_letter`，既不推进也不阻塞无关主键。
  2. **有界重试耗尽**：`OutboxRecord` 对照 `max_attempts` 与 `MAX_OUTBOX_AGE_SECS = 21_600` 追踪 `attempt_count`。`fail_or_dead_letter` 确定性地将耗尽记录移入 `DeadLettered(3)`（`e2_dlq`，每租户上限 `10,000` 行），同时继续推进健康队列。
  3. **受控恢复**：运维人员通过限速重放（`gift dlq replay --endpoint <id> --rate-limit <rps>`）检查并排空 `e2_dlq`，避免无节流重放风暴。

### 3.4 零停机 N-1 / N+1 Schema 演进与滚动升级

- **威胁**：在滚动部署期间，N-1 与 N+1 实例并发读写共享 Postgres 表、`GFCBOR1` 事件信封、`GSP2` `PersistedCPS` 检查点以及搜索/OLAP 索引。
- **闭合方案**：
  1. **永久线协议标签与墓碑**：每条持久化/线协议记录均使用显式 `#N` 标签（`#1`、`#2`、...），退役字段或变体**必须**保留永久 `#k: _` 墓碑，确保标签号永不复用。
  2. **增量扩展-收缩兼容性**：新增字段携带显式默认值或 `T?` 可选性；`GFCBOR1` 解码器在 N-1 读端忽略未知高编号标签，在 N+1 读端提供默认值。线协议兼容性记录于 `GFI1` `SCHEMA_WIRE_MANIFEST` 并在上线前于 CI 检查。
  3. **版本化 `PersistedCPS` 与蓝绿索引切换**：`GSP2` 帧内嵌 `schema_fp`；N+1 工作节点恢复 N-1 检查点时运行纯 Zone A 透镜升级。搜索与 OLAP Schema 采用由双通道 CDC 回填驱动的 `schema_fp` 键蓝绿别名切换。
  4. **部署安全排空**：`SIGTERM` 排空期间的 `ShutdownAborted` 结果不计入熔断器失败计数，防止滚动升级触发全集群误熔断。

### 3.5 零新关键字的模块化三元组边界

`std.search`、`std.analytics` 与 `std.cdc` 三元组无需任何解析器、词法器、IR 或 Wall 2 修改：
- **类型与线协议标签**：使用 `type` + `#N` 线协议标签 + `by Eq, Codec` 声明。
- **污点与陈旧度包装器**：普通密封泛型记录（`StaleView<T>`、`Untrusted<T>`），其构造器为模块私有（`_` 前缀），因此仅 `std.search`/`std.analytics`/`std.cdc` 可构造它们。
- **外部引擎**：使用 `port`（`SearchPort`、`AnalyticsPort`、`CdcPort`）声明，并通过效应子句（`by SearchPort, CdcPort`）连接至 Zone C 适配器。
- **不变量与预算**：使用 `always`、`keep`、`never` 与 `within`（例如 `within QueryBudget(500)`）表达。

## 4. 规范的地道 Gift v1.0 代码蓝图

下方蓝图展示了一条完整的、语法合法的 Gift Core v1.0 多租户 SaaS 管线，结合了 Zone A 纯策略/RRF/栅栏内核、Zone B 编排（`by AuthPort, RateLimitPort, TxPort, OutboxPort, SearchPort, CdcPort`）以及面向 `std.search`、`std.analytics` 与 `std.cdc` 三元组的 Zone C `port` 边界。全程严格使用冻结的 21 词语法（零 `@`、零 `;`、零 `/* */`、零 `if`、零 `let`、零 `async`/`await`）。

```gift
//! Domain D02 Reference Blueprint: Multi-Tenant SaaS Order, Hybrid Search & GDPR CDC.
bind std.auth.{AuthToken, TenantCap, AuthVerdict, AuthPort, authorize_principal}
bind std.outbox.{OutboxRecord, OutboxFence, OutboxPort, claim_record}
bind std.ratelimit.{GcraState, RateLimitPort, gcra_allow, gcra_advance}
bind std.tx.{TxScope, TxOutcome, TxPort, record_write, commit_scope}
bind std.outcome4.{Outcome4, outcome_ok, outcome_fail, outcome_halt}

/// Sealed staleness and untrusted boundary wrappers (Zone B/C isolation).
type Untrusted<T> {
  #1 _inner: T
  #2 _source_tag: I64
} by Eq, Codec

type StaleView<T> {
  #1 _value: T
  #2 _watermark_lsn: I64
} by Eq, Codec

/// Search, Analytics, and CDC domain records (additive triad, +0 keywords).
type SearchQuery {
  #1 tenant_id: I64
  #2 query_hash: I64
  #3 top_k: I64
  #4 min_lsn: I64
  #5: _
} by Eq, Codec

type RankedHit {
  #1 doc_id: I64
  #2 bm25_rank: I64
  #3 vec_rank: I64
  #4 rrf_score: I64
} by Eq, Codec

type AnalyticsQuery {
  #1 tenant_id: I64
  #2 plan_hash: I64
  #3 max_rows: I64
  #4 snapshot_lsn: I64
} by Eq, Codec

type CasStreamRef {
  #1 tenant_id: I64
  #2 blob_hash: I64
  #3 byte_len: I64
} by Eq, Codec

/// CdcOp tags: 1 = Upsert, 2 = Delete, 3 = ShredSubject (GFENV1 GDPR tombstone).
type CdcRecord {
  #1 tenant_id: I64
  #2 schema_fp: I64
  #3 lsn: I64
  #4 op: I64
  #5 subject_id: I64
  #6 pii_envelope_ref: I64
} by Eq, Codec

type ShredFence {
  #1 tenant_id: I64
  #2 subject_id: I64
  #3 shred_lsn: I64
} by Eq, Codec

/// Zone C capability-gated triad ports (wheel-first adapters behind Panic Firewall).
port SearchPort {
  fn hybrid_search(cap: TenantCap, q: SearchQuery) -> StaleView<Untrusted<RankedHit>>
  fn wait_watermark(cap: TenantCap, tx_lsn: I64, deadline_ms: I64) -> Bool
}

port AnalyticsPort {
  fn export_parquet(cap: TenantCap, q: AnalyticsQuery) -> StaleView<CasStreamRef>
}

port CdcPort {
  fn emit_tombstone(cap: TenantCap, rec: CdcRecord) -> Bool
  fn record_shred_fence(cap: TenantCap, fence: ShredFence) -> Bool
}

/// Zone A: Deterministic ScaledI64 Reciprocal Rank Fusion (k = 60, scale = 1_000_000_000).
fn fuse_rrf_score(bm25_rank: I64, vec_rank: I64, w_bm25: I64, w_vec: I64) -> I64 {
  always pos_bm25_rank: bm25_rank > 0
  always pos_vec_rank: vec_rank > 0
  always non_neg_w_bm25: w_bm25 >= 0
  always non_neg_w_vec: w_vec >= 0
  never zero_rank: bm25_rank == 0
  bind k = 60
  bind scale = 1000000000
  bind bm25_term = (w_bm25 * scale) / (k + bm25_rank)
  bind vec_term = (w_vec * scale) / (k + vec_rank)
  bind score = bm25_term + vec_term
  keep non_neg_score: score >= 0
  score
}

/// Zone A: Anti-resurrection GDPR fence — drops delayed CDC events older than `shred_lsn`.
fn should_apply_cdc(rec: CdcRecord, fence: ShredFence) -> Bool {
  always same_tenant: rec.tenant_id == fence.tenant_id
  always same_subject: rec.subject_id == fence.subject_id
  always pos_lsn: rec.lsn > 0
  always non_neg_shred: fence.shred_lsn >= 0
  when rec.op == 3 {
    true
  } else {
    rec.lsn >= fence.shred_lsn
  }
}

/// Zone B: Authorized, rate-limited, transactional order dispatch with Outbox R1/R3 fence.
fn admit_and_enqueue_order(
  tok: AuthToken,
  cap: TenantCap,
  gcra: GcraState,
  rec: OutboxRecord,
  fence: OutboxFence,
  now_ms: I64,
  tx_port: TxPort,
  outbox_port: OutboxPort
) -> Outcome4<TxOutcome, I64> by TxPort, OutboxPort {
  bind zero_out = TxOutcome { tx_id: 0, final_state: 2, writes_applied: 0 }
  bind verdict = authorize_principal(tok, cap, now_ms)
  when !verdict.granted {
    outcome_fail(zero_out, verdict.reason_code, 403)
  } else when !gcra_allow(gcra, now_ms) {
    outcome_fail(zero_out, 429, 429)
  } else {
    bind _next_gcra = gcra_advance(gcra, now_ms)
    bind tx0 = tx_port.begin_tx(3, now_ms + 5000)
    bind claimed = claim_record(rec, fence)
    bind ok_enq = outbox_port.enqueue(claimed)
    when ok_enq {
      bind tx1 = record_write(tx0, now_ms)
      bind committed = commit_scope(tx1, now_ms)
      outcome_ok(committed, 0)
    } else {
      outcome_halt(zero_out, 500, 500)
    }
  }
}

/// Zone B: Tenant-scoped GDPR subject erasure propagating GFENV1 tombstone + LSN fence.
fn shred_tenant_subject(
  tok: AuthToken,
  cap: TenantCap,
  subject_id: I64,
  shred_lsn: I64,
  schema_fp: I64,
  now_ms: I64,
  cdc: CdcPort
) -> Outcome4<Bool, I64> by CdcPort {
  always pos_subject: subject_id > 0
  always pos_lsn: shred_lsn > 0
  bind verdict = authorize_principal(tok, cap, now_ms)
  when !verdict.granted {
    outcome_fail(false, verdict.reason_code, 403)
  } else {
    bind tombstone = CdcRecord {
      tenant_id: cap.tenant_id,
      schema_fp: schema_fp,
      lsn: shred_lsn,
      op: 3,
      subject_id: subject_id,
      pii_envelope_ref: 0
    }
    bind fence = ShredFence {
      tenant_id: cap.tenant_id,
      subject_id: subject_id,
      shred_lsn: shred_lsn
    }
    bind emitted = cdc.emit_tombstone(cap, tombstone)
    bind fenced = cdc.record_shred_fence(cap, fence)
    when emitted && fenced {
      outcome_ok(true, 0)
    } else {
      outcome_halt(false, 503, 503)
    }
  }
}
```

## 5. 验证与 DST 证明层级矩阵

Gift 在抽象形式化模型（**L1 / T1**）、独立产物与静态编译器检查（**L2 / T0**）、确定性仿真测试（**Tier 2 DST**）与规划中的认证编译（**L3 / T3**，当前明确不作声称）之间恪守证明层级诚实原则。

| 属性 / 子系统 | L1 / T1（抽象 Lean 4 模型） | L2 / T0（静态检查与 Wall 2 TCB） | Tier 2 DST（Jepsen / `UpqVm` 对等） | L3 / T3（认证精化） |
| :--- | :--- | :--- | :--- | :--- |
| **Zone A 策略、限流、Cron 与 RRF 算术** | 在 `Gift61` / `Gift62` 中建模（精化与溢出可靠性，`0 sorry`） | `giftc verify` 契约检查 + Wall 2 Gate 1 `GFC3-v1` 承诺（`gift-verifier`）；完整 VC 降级追踪于 `OPEN_GAPS.md` | 基于 `UpqVm` 的属性与模糊测试套件（`--verify-diff`） | 规划中（机械化 Rust-to-Lean 提取尚未声称） |
| **三区隔离与污点（`Untrusted<T>`、`StaleView<T>`、`StaleCache<T>`）** | 在 `Gift20_ZoneCFfiPanicFirewall.lean` 与 `Gift21_AiAgentUntrustedPolicyGate.lean` 中建模 | 静态分区边界与密封构造器强制执行（`E-ZONE-BOUNDARY`、`E-AUTH-MISSING-TENANT-CAP`） | 负向编译失败与防火墙 panic 注入测试 | 规划中 |
| **CALM 三层单调性与结构化取消** | 在 `Gift06_DistributedCalmMpstLocks.lean` 与 `Gift17_StructuredConcurrencyCancelDst.lean` 中建模 | 效应行与 `Outcome4` 半格类型检查；跨越 `PersistedCPS` 挂起点的 `E-CAP-NOT-PERSISTED` | `SimNet` + `SimDb` 对抗套件（分区、杀进程、Wing-Gong 线性一致性） | 规划中 |
| **发件箱/收件箱（`R1`–`R8`）与 `DISPATCHING` 栅栏** | `Gift42_CapTheoremAndBft3fPlus1Law5.lean` 与 `Gift62` 恢复仿真 | 静态 `E2` 分类 + `GFCBOR1` 线协议常量 T0 字节一致性 | `SimEventBus` 重复/乱序/派发中崩溃 + `GFTREC01` 回放 | 规划中 |
| **GDPR 密码粉碎与防复活栅栏** | 无干扰性建模于 `Gift07_SecurityIfcTiniConstantTime.lean` | 编译期 `E-CDC-PII-UNSHREDDABLE` + `E-SEC-PC-PERSIST` | `SimCdc` + `SimSearch` + `SimAnalytics` 粉碎中途崩溃与延迟事件回放（`< 5 ms`） | 规划中 |
| **民用 Cron 夏令时安全** | 有界周期与单调性谓词 | 静态 `E-CRON-UTC-RECURRENCE` 禁令 + 固定 `TzDb` 摘要 | `SimClock` 跨越春秋夏令时的 13 个月虚拟日历（`< 100 ms`） | 规划中 |

## 6. 诚实剩余风险边界（CAP、FLP、两军问题与预言机漂移）

任何编程语言、类型系统或形式化证明都无法废除物理或数学不可能性定律（`Law 3` 与 `Law 5`、`HB-02` 与 `HB-07`）。Gift 将这些边界显式化并失效即关闭，而非加以掩盖：

1. **异步分区下的 CAP 定理（`Law 5`、`HB-07`）**：在网络分区期间，Tier 2 非单调操作（`TxScope` 扣款、`OutboxFence` 认领或 Zanzibar 写入）**必须**在可用性与线性一致性之间做出抉择。Gift 对 Tier 2 操作默认采用 **CP（失效即关闭一致性）**，并将分区引起的不可用显式呈现为 `Outcome4.FAIL` 或 `Outcome4.CANCEL`，同时允许显式类型的 Tier 0/1 读取（`StaleView<Untrusted<T>>`、`StaleCache<T>`）在有界陈旧度内保持可用。
2. **FLP 不可能性**：在哪怕存在一个未宣告崩溃故障的异步网络中，没有任何确定性共识协议能保证终止。Gift 通过显式 `within` / `deadline_ms` 预算约束等待时间，并将停滞操作转移为 `Outcome4.CANCEL` 或 `Outcome4.FAIL`，而非无限挂起。
3. **两军问题（`OpaqueNonIdempotentE2`）**：当工作节点在发出非幂等外部 HTTP/gRPC 请求之后、收到响应之前崩溃时，在物理上不可能获知远端是否已执行该请求。Gift 拒绝猜测或静默重试：`R7` 将工作流冻结在 `AMBIGUOUS_HALT`（`Outcome4.HALT`），通过派发前熔断器限制爆炸半径，并要求带栅栏的运维裁决或 `R8` 对账消解。
4. **预言机漂移与 Zone C 适配器保真度（`Law 3`、`HB-02`）**：外部引擎（`PostgreSQL`、`SpiceDB`、`Tantivy`、`DuckDB`、`ClickHouse`、`Kafka`、第三方支付或身份 API）在 Gift 的 Wall 2 TCB 之外运行并携带 `Trust` 证据。Schema 漂移、隐蔽引擎缺陷或外部策略变更无法仅靠 Zone A 证明防范；运维上通过 `Untrusted<T>` 入口校验、`gift_host_firewall` panic 围堵、`std.reconcile` 三方账本以及持续 `GFTREC01` 影子回放测试予以缓解。
5. **墙上时钟偏斜与时区数据库更新**：物理主机时钟会发生漂移，各国政府亦会调整夏令时规则。Gift 在 Zone A 中禁用环境墙上时钟，显式固定 IANA `TzDb` 版本，并在限流与 TTL 内核中强制单调时钟守卫（`always monotonic_clock`）；但 OS 层的物理 NTP 回拨仍是外部运维风险，将以强类型时钟故障错误而非静默数据损坏的形式暴露。

## 交叉引用与架构锚点

- **领域架构图谱（`D01`–`D10`）**：[领域架构图谱](README.md)
- **零关键字十大领域闭合契约**：[RFC-004：世界行业十大领域闭合](../../../../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)
- **MECE 概念边界宪法**：[RFC-005：MECE 概念边界宪法](../../../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- **十大领域可视化架构图**：[G29：世界十大行业领域](../../../../diagrams/mmd/G29_world_ten_industry_domains.mmd)
- **规范核心与验证边界**：[Clean Spec v1.0](../../../../../spec/README.md) · [信任边界](../../../../../TRUST_BOUNDARY.md) · [未决缺口](../../../../../OPEN_GAPS.md)
