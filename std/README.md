# Gift 0.1.0 标准库 `std/`（34 模块完整总览）

本目录存放 **Gift 0.1.0**（[`ADR-074`](../docs/adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)）的 P-1 `.gift` 标准库源码，全部 **34 个**模块统一采用 `// Gift 0.1.0 Standard Library — std.<module_name>` 顶部版本头，并与 [`std_prelude_registry.rs`](../crates/gift-v1-frontend/src/workspace/std_prelude_registry.rs) 注册表（30 个规范模块 `CANONICAL_STD_MODULES` + 2 个辅助模块 `HELPER_STD_MODULES`：`std.ffi`、`std.test` + 2 个基础内核模块 `CORE_KERNEL_STD_MODULES`：`std.core`、`std.security`，共计 **34/34**）以及 [`docs/spec/ref/stdlib.sig`](../docs/spec/ref/stdlib.sig) 达成 **1:1 严格对齐**。

按 [`ADR-073`](../docs/adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) `EB-3` 三阶段工程切线（`classify_std_module_tier`），34 个模块划分为 **`v0.1` 垂直主干 10 模块**、**`v0.5` 生产核心 13 模块** 与 **`v1.0` 全生态扩展 11 模块**（10 + 13 + 11 = 34）。全部源码严格遵循 [`tokens.json`](../docs/spec/ref/tokens.json) 与 [`grammar.ebnf`](../docs/spec/ref/grammar.ebnf) 锁定的 **P-1 零重载 22 关键字表层语法**（16 全局 + 4 上下文 + 2 循环域；0 分号 `;`、0 `@` 属性、0 `/*` 块注释、0 `?.` 可选链、0 已淘汰关键字 `pub`/`let`/`var`/`if`/`while`/`return`/`as`/`decreases`/`with_lease`）。

## 1. 34 模块完整目录（按 `EB-3` 阶段切线与注册表分组）

### 1.1 `v0.1` 垂直主干（`V01VerticalSpine`，10 模块）

| 序号 | 模块文件 | 模块路径 | 注册表分组 | 核心职责与关键边界机制 |
| :---: | :--- | :--- | :--- | :--- |
| 01 | [`core.gift`](./core.gift) | `std.core` | Core Kernel | 纯代数基础类型（`Ordering`、`Option<T>`、`Result<T, E>`）、四态 `Outcome` 权限单调收缩格（`Ok <= Fail <= Cancel <= Halt`）、`BoundedSlice<T>` 与单调游标 `BoundedCursor` |
| 02 | [`mem.gift`](./mem.gift) | `std.mem` | Canonical | 零堆静态区域 `StaticArena` 单调分配、固定容量 `FixedSlab` 槽位守恒（`used_slots + free_slots == capacity_slots`）、2 次幂对齐与不相交切片校验 |
| 03 | [`collections.gift`](./collections.gift) | `std.collections` | Canonical | 零堆确定性纯值集合与定界容量不变量（`BoundedVec`、`BoundedMap`、`BoundedSet`、`RingBuf`） |
| 04 | [`math.gift`](./math.gift) | `std.math` | Canonical | 精确整数检查/饱和算术原语（`abs`、`min`、`max`、`clamp`、`checked_add/sub/mul/div`）与零 NaN 定点缩放运算 |
| 05 | [`decimal.gift`](./decimal.gift) | `std.decimal` | Canonical | `scale` 合法区间 `0..=18` 精确十进制算术、`round(expr, mode)` 确定性舍入、双录借贷零漂移守恒 `ZeroDriftLedger` 与 Hamilton 无损分摊 |
| 06 | [`units.gift`](./units.gift) | `std.units` | Canonical | 编译期 $\mathbb{Z}^k$ SI 物理量纲（`Meter`、`Second`、`Millis`）与金融基点/货币单位（`BasisPoints`、`Cents`）换算契约 |
| 07 | [`text.gift`](./text.gift) | `std.text` | Canonical | UTF-8 NFC 规范化不可变有界文本切片、长度界限与零 Bidi 控制符校验 |
| 08 | [`bytes.gift`](./bytes.gift) | `std.bytes` | Canonical | 不可变有界字节缓冲、显式大端/小端整数编解码、单调游标推进与常量时间字节比较 |
| 09 | [`codec.gift`](./codec.gift) | `std.codec` | Canonical | `GFCBOR1` 规范确定性线缆编解码、`SchemaWireManifest` 校验、JCS Canonical JSON 与深度/长度防 DoS 限制 |
| 10 | [`test.gift`](./test.gift) | `std.test` | Helper | 确定性仿真测试驱动、固定种子契约 `DstSeed`、四点故障注入与断言契约 |

### 1.2 `v0.5` 生产核心（`V05ProductionCore`，13 模块）

| 序号 | 模块文件 | 模块路径 | 注册表分组 | 核心职责与关键边界机制 |
| :---: | :--- | :--- | :--- | :--- |
| 11 | [`security.gift`](./security.gift) | `std.security` | Core Kernel | 机密性 $\times$ 完整性安全格 `Qual<T, C, I>`（`Secret<T>`、`Untrusted<T>`、`Verified<T>`）、`Principal`、`AuthzProof` 与 `InformationFlowGuard` 防降级无干扰校验 |
| 12 | [`sync.gift`](./sync.gift) | `std.sync` | Canonical | 确定性有界通道 `BoundedChannel`、租约锁、单调栅栏令牌与信号量许可守恒 |
| 13 | [`task.gift`](./task.gift) | `std.task` | Canonical | 基于四态 `Outcome` 格的结构化并发 `TaskHandle`、`NurseryScope`、取消传播与 `within` 截止期 |
| 14 | [`stream.gift`](./stream.gift) | `std.stream` | Canonical | 拉取式有界背压流 `StreamChunk`、信用额度守恒与单调分区消费水位 `Watermark` |
| 15 | [`time.gift`](./time.gift) | `std.time` | Canonical | 单调时刻 `Instant`、非负时长 `Duration` 与确定性单调时钟端口 `MonotonicClock` |
| 16 | [`db.gift`](./db.gift) | `std.db` | Canonical | 事务性数据库 `port Db`、行级租户隔离强制启用（`always rls_enforced == true`）、OCC 版本校验、幂等提交键与 `within` 预算 |
| 17 | [`net.gift`](./net.gift) | `std.net` | Canonical | Zone B/C 外部网络 `port HttpClient` / `port RpcClient` 隔离、`within` 超时预算与载荷上界约束、非可信响应 `Untrusted<HttpResponse>` 封装 |
| 18 | [`http.gift`](./http.gift) | `std.http` | Canonical | 强类型 HTTP 请求/响应契约、强制幂等键、状态码域约束与载荷上界防护 |
| 19 | [`auth.gift`](./auth.gift) | `std.auth` | Canonical | 默认拒绝不变量（`always default_deny == true`）、RBAC/ABAC/ReBAC 最小权限联合裁决核 `LeastPrivilegeKernel` 与 Zanzibar `ZedToken` 新鲜度校验 |
| 20 | [`crypto.gift`](./crypto.gift) | `std.crypto` | Canonical | 域分离 SHA-256 / BLAKE3 摘要、HMAC、Ed25519 签名验签、AEAD、常量时间相等校验与 `Secret` 密钥边界隔离 |
| 21 | [`observe.gift`](./observe.gift) | `std.observe` | Canonical | 结构化 `TraceSpan`、W3C 链路追踪上下文、确定性基数受限指标与自动 PII 脱敏可观测性边界 |
| 22 | [`env.gift`](./env.gift) | `std.env` | Canonical | 能力受限宿主配置与密钥读取端口 `EnvPort`、环境层级隔离与敏感配置防泄漏约束 |
| 23 | [`ffi.gift`](./ffi.gift) | `std.ffi` | Helper | Zone C 强类型宿主适配器契约、入口污点防火墙、ABI 长度校验与 Panic 隔离边界 |

### 1.3 `v1.0` 全生态扩展（`V10FullEcosystem`，11 模块）

| 序号 | 模块文件 | 模块路径 | 注册表分组 | 核心职责与关键边界机制 |
| :---: | :--- | :--- | :--- | :--- |
| 24 | [`simd.gift`](./simd.gift) | `std.simd` | Canonical | 定宽向量通道 `Lane4I64` / `Lane8I32`、固定二叉树确定性规约、掩码选择 `lane_select` 与无平台漂移 32 位饱和算术契约 |
| 25 | [`cron.gift`](./cron.gift) | `std.cron` | Canonical | 确定性定时任务清单 `CronManifest`、租约护栏触发 `CronTick` 与单调防重入窗口 |
| 26 | [`cps.gift`](./cps.gift) | `std.cps` | Canonical | 持久化续延 `PersistedCps` 状态快照、单调 `Epoch` 编号与检查点恢复不变量 |
| 27 | [`saga.gift`](./saga.gift) | `std.saga` | Canonical | 基于四态 `Outcome` 与 Belnap 凭证的长事务 Saga 状态机、CTD 补偿守卫与逆向补偿幂等键 |
| 28 | [`events.gift`](./events.gift) | `std.events` | Canonical | 事务性 `port Outbox` / `port Inbox`、事件信封 `EventEnvelope`、分区高水位严格单调递增与死信隔离不变量 `attempts >= max_attempts` |
| 29 | [`search.gift`](./search.gift) | `std.search` | Canonical | 有界全文/索引检索端口 `SearchIndex`、四级确定性平局决胜排序与查询代价预算上限 |
| 30 | [`analytics.gift`](./analytics.gift) | `std.analytics` | Canonical | 确定性流式聚合窗口 `AggWindow`、精确整数直方图 `ExactHistogramWindow` 桶计数守恒与零浮点基点分位统计契约 |
| 31 | [`cdc.gift`](./cdc.gift) | `std.cdc` | Canonical | 变更数据捕获 `CdcEvent` 污点入口校验、单调 LSN 水位线 `MonotonicLsnCursor`、幂等重放判定与下游表投影 `TableProjection` 契约 |
| 32 | [`reconcile.gift`](./reconcile.gift) | `std.reconcile` | Canonical | 三方账本对账状态机、漂移金丝雀检测、有界收敛步数与修复审计 |
| 33 | [`ai.gift`](./ai.gift) | `std.ai` | Canonical | `UntrustedProposal` 污点隔离、Zone A 策略与守恒门禁、HITL 人工审批与确定性回放日志 |
| 34 | [`ui.gift`](./ui.gift) | `std.ui` | Canonical | Pass-5 签名因果 DAG 视图投影、`VirtualViewport` 有界窗口与字段级确定性差分更新 |

## 2. 权威规范与参考示例

- **词法、文法与签名真源**：[`docs/spec/ref/tokens.json`](../docs/spec/ref/tokens.json)、[`docs/spec/ref/grammar.ebnf`](../docs/spec/ref/grammar.ebnf)、[`docs/spec/ref/stdlib.sig`](../docs/spec/ref/stdlib.sig)
- **编译器注册表真源**：[`crates/gift-v1-frontend/src/workspace/std_prelude_registry.rs`](../crates/gift-v1-frontend/src/workspace/std_prelude_registry.rs)
- **宪政与语义规范**：[`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[`docs/spec/M4_SEMANTICS_TYPES_PROOFS.md`](../docs/spec/M4_SEMANTICS_TYPES_PROOFS.md)
- **架构裁决与阶段切线**：[`ADR-072`](../docs/adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)、[`ADR-073`](../docs/adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)、[`ADR-074`](../docs/adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)、[`V01_VERTICAL_SPINE_CHECKLIST.md`](../docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md)
- **P-1 表层参考示例**：[`examples/basics/01_ledger_transfer.gift`](../examples/basics/01_ledger_transfer.gift)、[`examples/basics/03_port_boundary_audit.gift`](../examples/basics/03_port_boundary_audit.gift)
