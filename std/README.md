# Gift 标准库 `std/`（E-07 / E-11 · 34 模块完整分级总览）

本目录存放 Gift 语言的 P-1 `.gift` 标准库源码，覆盖 `v0.5` 核心 7 模块与 `v1.0` 全生态 27 模块（共计 **34 个**模块），与 [`std_prelude_registry.rs`](../crates/gift-v1-frontend/src/workspace/std_prelude_registry.rs) 注册的 30 个规范模块、2 个辅助模块（`std.ffi`、`std.test`）以及 2 个基础内核模块（`std.core`、`std.security`）达成 **34/34（100%）** 一一对齐，对应工程路线图 `E-07`、`E-11` 及 [`ADR-073`](../docs/adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) 确立的分阶段交付切线。全部源码遵循 [`tokens.json`](../docs/spec/ref/tokens.json) 与 [`grammar.ebnf`](../docs/spec/ref/grammar.ebnf) 锁定的 **P-1 零重载 22 关键字表层语法**（16 全局 + 4 上下文 + 2 循环域；0 分号 `;`、0 `@` 属性、0 `/*` 块注释、0 `?.` 可选链、0 已淘汰关键字 `pub`/`let`/`var`/`if`/`while`/`return`/`as`/`decreases`/`with_lease`）。

## 1. `v0.5` 核心 7 模块总览

在 `EB-3` 三阶段切线（[`V01_VERTICAL_SPINE_CHECKLIST.md`](../docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md) 与 [`ENGINEERING_ROADMAP_45_CLOSURE.md`](../docs/governance/ENGINEERING_ROADMAP_45_CLOSURE.md)）中，`v0.5` 生产核心阶段率先落地 7 个基础语义与边界契约模块，覆盖纯代数类型、零漂移定点金融算术、信息流安全格、网络/数据库/事件 `port` 边界及统一权限裁决核：

| 序号 | 模块文件 | 模块路径 | 核心类型与契约 | 关键不变量 / 边界机制 |
| :---: | :--- | :--- | :--- | :--- |
| 01 | [`core.gift`](./core.gift) | `std.core` | `Ordering`、`Option<T>`、`Result<T, E>`、`Outcome<T, E>`、`BoundedSlice<T>`、`BoundedCursor` | 四态 `Outcome` 权限单调收缩格（`Ok <= Fail <= Cancel <= Halt`）；切片边界 `offset + len <= cap`；游标单调前移 `keep pos >= old(pos)` |
| 02 | [`decimal.gift`](./decimal.gift) | `std.decimal` | `Decimal`、`RoundMode`、`DecimalPair`、`ZeroDriftLedger` | `scale` 合法区间 `0..=18`；显式 `round(expr, mode)` 确定性舍入；双录借贷零漂移守恒 `keep total_debit - total_credit == old(total_debit) - old(total_credit)` 与 Hamilton 无损分摊 |
| 03 | [`security.gift`](./security.gift) | `std.security` | `ConfLevel`、`IntegLevel`、`Qual<T, C, I>`、`Secret<T>`、`Untrusted<T>`、`Verified<T>`、`Principal`、`AuthzProof`、`InformationFlowGuard` | 机密性 $\times$ 完整性安全格无干扰校验（防降级不变量）；`AuthzProof` 有效期下界 `expires_at_ms > issued_at_ms`；高水位与脱敏审计单调记录 |
| 04 | [`net.gift`](./net.gift) | `std.net` | `HttpMethod`、`HttpRequest`、`HttpResponse`、`RpcRequest`、`RpcResponse`、`port HttpClient`、`port RpcClient` | Zone B/C 外部网络 `port` 隔离；所有外部调用受 `within 5s` / `within 2s` 超时预算与载荷上界约束；非可信响应以 `Untrusted<HttpResponse>` 隔离 |
| 05 | [`db.gift`](./db.gift) | `std.db` | `IsolationLevel`、`TxStatus`、`TenantContext`、`OccVersion`、`IdempotencyToken`、`TxHandle`、`CommitReceipt`、`TxLedger`、`port Db` | 行级租户隔离强制启用（`always rls_enforced == true`）；OCC 版本校验、幂等提交键与可串行化事务 `within` 预算 |
| 06 | [`events.gift`](./events.gift) | `std.events` | `DeliveryStatus`、`EventEnvelope`、`DeadLetterRecord`、`MonotonicWatermark`、`port Outbox`、`port Inbox` | 事务性 Outbox/Inbox 边界；分区高水位严格单调递增（`keep high_watermark >= old(high_watermark)`）；超限消息死信隔离不变量 `attempts >= max_attempts` |
| 07 | [`auth.gift`](./auth.gift) | `std.auth` | `Role`、`Permission`、`AuthDecision`、`AbacContext`、`RebacTuple`、`AccessRequest`、`LeastPrivilegeKernel`、`port RelationStore` | 默认拒绝不变量（`always default_deny == true`）；RBAC 最小权限（审计员只读）、ABAC 租户隔离与 MFA、ReBAC 关系与 Zanzibar `ZedToken` 新鲜度联合裁决 |

## 2. `v1.0` 全生态 27 模块总览

在 `v0.5` 核心 7 模块之上，`v1.0` 全生态按五大领域批次扩展 27 个模块，覆盖纯值容器与量纲算术、结构化并发与分布式工作流、协议编解码与密码/观测/仿真测试、AI/UI/FFI/定时/检索边界，以及确定性分析、变更捕获、静态内存与定宽向量原语：

| 序号 | 模块文件 | 模块路径 | 所属层级 / 批次 | 核心职责与关键边界机制 |
| :---: | :--- | :--- | :--- | :--- |
| 08 | [`collections.gift`](./collections.gift) | `std.collections` | `v1.0` · 基础与纯值容器 | 确定性纯值集合与定界容量不变量（规范序映射/集合与有界缓冲区） |
| 09 | [`text.gift`](./text.gift) | `std.text` | `v1.0` · 基础与纯值容器 | UTF-8 NFC 规范化不可变文本、长度界限与零 Bidi 控制符校验 |
| 10 | [`bytes.gift`](./bytes.gift) | `std.bytes` | `v1.0` · 基础与纯值容器 | 不可变字节切片视图、单调游标推进与常量时间字节比较 |
| 11 | [`math.gift`](./math.gift) | `std.math` | `v1.0` · 基础与纯值容器 | 精确整数与有界算术辅助原语（`clamp`、`gcd`、`lcm` 与溢出检查） |
| 12 | [`units.gift`](./units.gift) | `std.units` | `v1.0` · 基础与纯值容器 | 编译期 $\mathbb{Z}^k$ SI 物理量纲与 ISO-4217 货币单位换算契约 |
| 13 | [`time.gift`](./time.gift) | `std.time` | `v1.0` · 基础与纯值容器 | 确定性单调时钟与墙钟 `port`、时间戳单调不变量与持续时间运算 |
| 14 | [`task.gift`](./task.gift) | `std.task` | `v1.0` · 并发与分布式工作流 | 基于四态 `Outcome` 格的结构化并发任务边界、取消传播与 `within` 截止期 |
| 15 | [`sync.gift`](./sync.gift) | `std.sync` | `v1.0` · 并发与分布式工作流 | 确定性租约锁、单调栅栏令牌与有界信号量许可守恒 |
| 16 | [`stream.gift`](./stream.gift) | `std.stream` | `v1.0` · 并发与分布式工作流 | 拉取式有界流处理、背压信用额度与单调消费水位 |
| 17 | [`cps.gift`](./cps.gift) | `std.cps` | `v1.0` · 并发与分布式工作流 | 持久化续延（Persisted CPS）检查点序列化与状态恢复不变量 |
| 18 | [`saga.gift`](./saga.gift) | `std.saga` | `v1.0` · 并发与分布式工作流 | 长事务 Saga 前向执行、逆向补偿幂等键与终态收敛契约 |
| 19 | [`reconcile.gift`](./reconcile.gift) | `std.reconcile` | `v1.0` · 并发与分布式工作流 | 声明式期望态与实际态差异对账、有界收敛步数与修复审计 |
| 20 | [`http.gift`](./http.gift) | `std.http` | `v1.0` · 协议、运行与验证 | 类型化 HTTP 路由、请求头校验、状态码域约束与载荷上界防护 |
| 21 | [`codec.gift`](./codec.gift) | `std.codec` | `v1.0` · 协议、运行与验证 | 规范确定性编解码（`GFCBOR1`、JCS Canonical JSON）与深度/长度防 DoS 限制 |
| 22 | [`crypto.gift`](./crypto.gift) | `std.crypto` | `v1.0` · 协议、运行与验证 | 确定性密码学摘要、MAC、签名验签与 `Secret` 密钥边界隔离 |
| 23 | [`env.gift`](./env.gift) | `std.env` | `v1.0` · 协议、运行与验证 | 宿主配置读取端口、环境层级隔离与敏感配置项防泄漏约束 |
| 24 | [`observe.gift`](./observe.gift) | `std.observe` | `v1.0` · 协议、运行与验证 | 基数受限指标、W3C 链路追踪上下文与自动脱敏可观测性边界 |
| 25 | [`test.gift`](./test.gift) | `std.test` | `v1.0` · 协议、运行与验证 | 确定性仿真测试驱动、固定种子伪随机与故障注入断言契约 |
| 26 | [`ai.gift`](./ai.gift) | `std.ai` | `v1.0` · AI、UI、FFI、定时与检索 | `UntrustedProposal` 污点隔离、Zone A 策略与守恒门禁、HITL 人工审批与确定性回放日志 |
| 27 | [`ui.gift`](./ui.gift) | `std.ui` | `v1.0` · AI、UI、FFI、定时与检索 | Pass-5 签名因果 DAG 视图投影、`VirtualViewport` 有界窗口与字段级确定性差分更新 |
| 28 | [`ffi.gift`](./ffi.gift) | `std.ffi` | `v1.0` · AI、UI、FFI、定时与检索 | Zone C 强类型宿主适配器契约、入口污点防火墙、ABI 长度校验与 Panic 隔离边界 |
| 29 | [`cron.gift`](./cron.gift) | `std.cron` | `v1.0` · AI、UI、FFI、定时与检索 | 确定性定时任务清单 `CronManifest`、租约护栏触发 `CronTick` 与单调防重入窗口 |
| 30 | [`search.gift`](./search.gift) | `std.search` | `v1.0` · AI、UI、FFI、定时与检索 | 有界全文/索引检索端口 `SearchIndex`、四级确定性平局决胜排序与查询代价预算上限 |
| 31 | [`analytics.gift`](./analytics.gift) | `std.analytics` | `v1.0` · 分析、变更捕获与底层确定性原语 | 确定性流式聚合窗口 `AggWindow`、精确整数直方图 `ExactHistogramWindow` 桶计数守恒与零浮点基点分位统计契约 |
| 32 | [`cdc.gift`](./cdc.gift) | `std.cdc` | `v1.0` · 分析、变更捕获与底层确定性原语 | 变更数据捕获 `CdcEvent` 污点入口校验、单调 LSN 水位线 `MonotonicLsnCursor`、幂等重放判定与下游表投影 `TableProjection` 契约 |
| 33 | [`mem.gift`](./mem.gift) | `std.mem` | `v1.0` · 分析、变更捕获与底层确定性原语 | 零堆静态区域 `StaticArena` 单调分配、固定容量 `FixedSlab` 槽位守恒（`used_slots + free_slots == capacity_slots`）、2 次幂对齐与不相交切片校验 |
| 34 | [`simd.gift`](./simd.gift) | `std.simd` | `v1.0` · 分析、变更捕获与底层确定性原语 | 定宽向量通道 `Lane4I64` / `Lane8I32`、固定二叉树确定性规约、掩码选择 `lane_select` 与无平台漂移 32 位饱和算术契约 |

## 3. 权威规范与参考示例

- **词法与文法真源**：[`docs/spec/ref/tokens.json`](../docs/spec/ref/tokens.json)、[`docs/spec/ref/grammar.ebnf`](../docs/spec/ref/grammar.ebnf)、[`docs/spec/ref/stdlib.sig`](../docs/spec/ref/stdlib.sig)
- **注册表真源**：[`crates/gift-v1-frontend/src/workspace/std_prelude_registry.rs`](../crates/gift-v1-frontend/src/workspace/std_prelude_registry.rs)
- **宪政与语义规范**：[`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[`docs/spec/M4_SEMANTICS_TYPES_PROOFS.md`](../docs/spec/M4_SEMANTICS_TYPES_PROOFS.md)
- **架构裁决与阶段切线**：[`ADR-072`](../docs/adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)、[`ADR-073`](../docs/adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)、[`V01_VERTICAL_SPINE_CHECKLIST.md`](../docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md)
- **P-1 表层参考示例**：[`examples/basics/01_ledger_transfer.gift`](../examples/basics/01_ledger_transfer.gift)、[`examples/basics/03_port_boundary_audit.gift`](../examples/basics/03_port_boundary_audit.gift)
