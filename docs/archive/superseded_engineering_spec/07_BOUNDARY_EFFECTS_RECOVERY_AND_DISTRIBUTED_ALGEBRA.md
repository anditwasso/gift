# Gift Ω 规范 07：世界边界（`port` / `bind`）、恢复代数与分布式/UI 统一架构

> **文档编号**：`GIFT-Ω-SPEC-07`  
> **定位**：原语 3（`port` 世界边界与 `bind` 挂载）完整系统与分布式架构规范  
> **一致性基线**：与 Track 1–6（三原语内核、`entity`/`always` 不变量、MVS-2A 内存模型、3-Zone 隔离、Mode 3 IFC 与 `gift-verifier` Wall 2 零膨胀约束）100% 严格对齐  
> **核心铁律**：**0 LOC 外部 I/O 轮子进入 Zone A `core_m0` 或 Wall 2 `gift-verifier`**；所有外部交互严格经由 `port` 边界受控通行。

---

## 0. 总体架构定位：为什么用 `port` & `bind` 统一一切边界

在传统工程语言与分布式栈中，与外部世界打交道的能力被割裂为四套互不兼容的抽象：
1. **代数效应 / 依赖注入**（`effect` / `handle` / Trait Object）
2. **外部函数接口**（`extern "C"` / FFI / Host Call）
3. **模块与微服务边界**（RPC / HTTP / MQ / DB 驱动）
4. **测试替身与混沌注入**（Mock 框架、`#[cfg(test)]` 条件编译、外部 Docker 测试环境）

Gift Ω 将上述四者彻底坍缩为唯一原语——**原语 3：`port`（世界边界契约）与 `bind`（边界挂载器）**。

```
┌──────────────────────────────────────────────────────────────────────────────┐
│                 Pure Causal Reality (Zone A core_m0 + Zone B dist_m2)        │
│  • 确定性求值 / 零隐式 I/O / 零全局可变状态                                      │
│  • Entity + always 不变量 + |> RelPlan + 4-Way Outcome + PersistedCps        │
└───────────────────────────────┬──────────────────────────────▲───────────────┘
                                │ Egress: Secret<T> TINI 闸门   │ Ingress: 自动包装 Untrusted<T>
                                │ (禁流向 Observe/未授权 Sink)  │ (Search/OLAP 为 StaleView<Untrusted<T>>)
════════════════════════════════▼══════════════════════════════╧════════════════
                         port 契约边界 (唯一合法出入口)
════════════════════════════════╤══════════════════════════════╤════════════════
              bind (Production) │                              │ bind (Tier 2 DST)
                                ▼                              ▼
┌───────────────────────────────────────────┐  ┌───────────────────────────────────────────┐
│  Zone C Rust 生产适配器 (Wheel-First)      │  │  确定性仿真替身 (Zero-Infra DST)           │
│  • sqlx / tokio-postgres / Citus / CRDB   │  │  • SimDb (内存 MVCC + 快照隔离)             │
│  • reqwest + jsonschema 漂移哨兵           │  │  • SimClock (LogicalMono 虚拟单调钟)        │
│  • rdkafka / async-nats / pgoutput CDC    │  │  • SimNet (NetMesh 分区/丢包/乱序/重放)     │
│  • tantivy / meilisearch / opensearch     │  │  • SimSearch (RamDirectory + 确定性 RRF)    │
│  • duckdb / arrow / parquet / clickhouse  │  │  • SimAnalytics (内存 duckdb + MemCas)      │
│  • tokio + gift_host_firewall (隔离防火墙)  │  │  • SimLlm (GFTREC01 录制回放 / 确定性桩)    │
└───────────────────────────────────────────┘  └───────────────────────────────────────────┘
```

---

## 1. 原语 3：`port` 与 `bind` —— 统一效应、外部接口与安全闸门

### 1.1 语法与统一语义

`port` 定义**纯粹因果现实**向**不可控外部世界**提出请求的契约；`bind` 在词法作用域或应用入口将抽象 `port` 绑定到具体实现。

```gift
// 定义一个支付网关外部端口（融合了原 effect + extern + 幂等/契约/安全元信息）
port PaymentGateway {
    // 每个端口操作必须显式标注幂等性等级与错误并集
    fn charge(
        idempotency_key: IdemKey,
        amount: Money<Usd>,
        card_token: Secret<CardToken>,          // 仅授权端口可接收 Secret<T>
    ) -> Untrusted<ChargeReceipt> ! NetErr | DeclinedErr
      idempotency: IdempotentE2                 // 幂等性格声明
      contract: "stripe_v2026.openapi.json#charges.create"
      drift_policy: FailClosed;

    fn refund(
        idempotency_key: IdemKey,
        charge_id: ChargeId,
        amount: Money<Usd>,
    ) -> Untrusted<RefundReceipt> ! NetErr | RefundErr
      idempotency: IdempotentE2;
}

// Coherent Port：统一“无 Trait 多态”（对应原 coherent effect + Orphan Rule）
coherent port Currency<C> {
    const CODE: Text;
    const SCALE: u8;
}
```

**统一映射关系（零概念冗余）**：

| 传统概念 | Gift Ω 原语 3 统一表达 | 编译期保障 |
|---|---|---|
| 代数效应 `effect` | `port` 声明 | 无色（colorless）行多态，自动跨函数传播，Rust-0 零 vtable 单态化 |
| 处理器 `handle` | `bind P = Impl in { ... }` | 严格词法作用域，支持分层嵌套（`Observe > Db > Durable`） |
| 外部函数 `extern` / FFI | Zone C `port` 适配器 | 强制过 `gift_host_firewall`（`catch_unwind` + `QuarantineGuard` + `TenantQuota`）与 3 级 `UnsafeCap` |
| Typeclass / Trait | `coherent port` + `coherent bind` | Ordered Covered-Type 孤儿规则，禁止局部覆盖破坏 `Eq`/`Ord`/`Hash` 一致性 |
| 模块 / 微服务边界 | 跨边界 `port` 契约 | 携带 `@contract` JSON Schema 漂移检测与 `GFI1 v2` 4-Hash 接口防火墙 |

### 1.2 Mode 3 IFC 双向信息流闸门（自动污染与非干扰）

Gift Ω 在类型检查阶段（`P1`/`P2`）与 Wall 2 `gift-verifier`（`taint_gate`）共同强制执行 **Mode 3 信息流控制（IFC）**，无需开发者手工编写安全检查模板：

#### A. Ingress 自动污染：`Untrusted<T>` -> Entity `always` -> `Verified<T>`
1. **自动封装**：凡跨越 `port` 进入 Zone A/B 的外部返回值，编译器强制其返回类型为 `Untrusted<T>`（若来源于异步检索/分析引擎如 `Search`/`Analytics`，则进一步双层封装为 `StaleView<Untrusted<T>>`）。`Untrusted` 与 `StaleView` 的构造器在 `gift-core-axioms` 中为 `pub(crate)` 密封，任何用户代码无法伪造或强转剥离。
2. **唯一合法洗白路径（`always` 定律）**：外部值只能通过构造目标 **Entity** 并经由其 `always` 不变量验证（或显式调用声明式 `verify()`），方可晋升为 `Verified<Entity>`。
   - 对于字段级自由文本（如用户备注），允许在 `PolicyVerified<Rec>` 内部保留字段级 `Untrusted<Text>` 持久化，仅在流入危险 Sink（SQL/HTML/Shell）时要求 `Safe<Sink>` 编码证明。
3. **入站契约漂移哨兵（Contract-Drift Canary）**：
   - 标注 `contract:` 的 `port` 在构建期通过 `openapiv3`/`jsonschema` 预编译验证器至 `OnceLock`。
   - 外部响应先经 `Validator::iter_errors`：Zone A / 金融路径默认 `FailClosed`（立即返回 `Fail(ContractDrift)` 并触发熔断）；Zone B 可选 `QuarantineAndShadow`（记录 `Observe` 统计漂移，转储脱敏载荷至 `GFTREC01` 环形缓冲区）。

```gift
entity ChargeRecord {
    charge_id: ChargeId,
    settled_amount: Money<Usd>,
    status: ChargeStatus,

    always {
        settled_amount.minor > 0,
        charge_id.is_canonical_prefix("ch_"),
    }
}

fn process_charge(raw: Untrusted<ChargeReceipt>) -> Verified<ChargeRecord> ! ValidationErr {
    // 唯一合法洗白路径：经 Entity 的 always 定律校验，无法绕过
    ChargeRecord.verify(raw)
}
```

#### B. Egress 非干扰：`Secret<T>`（TINI — 零意外日志泄露）
1. **递归污染传播**：编译器静态计算 `contains_secret(T)`。任何结构体、枚举、泛型容器只要包含 `Secret<U>`，即被视为含密类型；禁止对其调用 `size_of`、`Debug`、`Display` 或反射遍历（触发 `E-IFC-SECRET-SIZE-LEAK`）。
2. **TINI（终止不敏感非干扰）约束**：
   - `Secret<T>: !ObsSafe`：静态禁止任何含密值流入 `Observe`（日志、Span 属性、Metrics 标签）、错误消息格式化、普通 `Http` Body 或 `Llm` 提示词（编译报错 `E-IFC-SECRET-LEAK`）。
   - 仅允许传递给在其 `port` 签名中**显式声明接收 `Secret<T>`** 的授权边界（如支付网关认证头、KMS、或 `GFENV1` 加密存储信封），且在进入 Zone C 适配器时强制走恒定时间比较（Constant-Time Boundary）与内存清零（`zeroize`）。

### 1.3 `bind` 双模无色挂载：生产轮子 vs. Tier 2 DST 零修改切换

业务函数仅声明所需 `port` 集合（`with [Db, PaymentGateway, Clock, Observe]`），完全不感知底层是真实基础设施还是内存确定性仿真器：

```gift
// 同一段核心业务逻辑，零修改、零条件编译
fn capture_order(order_id: OrderId, card: Secret<CardToken>) -> Receipt ! OrderErr
  with [Db, PaymentGateway, Clock, Observe]
{ ... }

// 1. 生产入口（Zone C Wheel-First 生产适配器挂载）
fn main_prod(cfg: ProdConfig) {
    bind Observe        = OtelObserveAdapter.new(cfg.otel)
    bind Clock          = SystemBoottimeClock.new()
    bind Db             = SqlxPostgresAdapter.connect(cfg.pg_url)
    bind PaymentGateway = ReqwestStripeAdapter.new(cfg.stripe_key)
    in {
        HttpServer.serve(cfg.addr, capture_order)
    }
}

// 2. 确定性仿真测试入口（Tier 2 DST，零外部依赖，< 5ms 完成千次混沌迭代）
dst "chaos_payment_split_brain" (seed: u64) {
    let sim = SimRuntime.seeded(seed)            // 单一 ChaCha8Rng 种子
    bind Observe        = sim.observe_recorder() // 录制 GFTREC01 飞行记录
    bind Clock          = sim.clock()            // LogicalMono 虚拟时钟 + SIGSTOP 注入
    bind Db             = sim.db()               // 内存 MVCC + 乐观锁 + 崩盘快照
    bind PaymentGateway = sim.faulty_oracle(     // 注入 504 静默提交 / TCP RST / 漂移
        silent_commit_rate: 0.15,
        net_partition_ms: 60_000,
    )
    in {
        sim.run_scenario(capture_order)
    }
}
```

**生产轮子与 DST 替身 1:1 映射表**：

| 逻辑 `port` | 生产 Zone C Rust 轮子（Wheel-First） | Tier 2 DST 确定性替身 | 仿真保真度 |
|---|---|---|---|
| `Db` | `sqlx` / `tokio-postgres`（Postgres/Citus/CRDB） | `SimDb`（内存 MVCC + RLS + `e2_outbox`） | 严格可串行化 / `REPEATABLE READ` + 掉电恢复 |
| `Clock` | `CLOCK_BOOTTIME` + NTP 漂移守护 | `SimClock`（`LogicalMono` + 时钟跳变/冻结） | 支持 `SIGSTOP` 60s 冻结与 `CLOCK_REALTIME` ±1h 跳变 |
| `Http` / `Rpc` | `reqwest` + `jsonschema` 哨兵 | `SimNet`（`NetMesh`）+ `FaultyExternalOracle` | 丢包、乱序、分区、提交后 TCP RST、契约漂移 |
| `EventBus` / `Cdc` | `rdkafka` / `async-nats` / `pgoutput` | `SimEventBus` / `SimCdc`（`EventPQ`） | 延迟、重复重放、中途崩溃、`GFENV1` 粉碎测试 |
| `Search` | `tantivy` / `meilisearch` / `opensearch` | `SimSearch`（`tantivy::RamDirectory` + 确定性 RRF） | 真实倒排索引 + `ScaledI64` RRF + Pre-RRF 租户隔离 |
| `Analytics` | `duckdb` / `arrow` / `parquet` / `clickhouse` | `SimAnalytics`（内存 `duckdb` + `MemCasStream`） | 真实列式计划执行 + $O(1)$ 内存流式扫描 |
| `Llm` / `Ai` | `std.ai` 气闸适配器（HTTP/gRPC） | `SimLlm`（`GFTREC01` 影子回放 / 确定性桩） | 支持 1 命令 `gift replay` 复现线上幻觉与格式漂移 |

---

## 2. 四元结果格（4-Way Outcome Lattice）与 8 条恢复定律（R1–R8）

### 2.1 四元结果格：`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`

Gift Ω 摒弃传统语言“异常（Exception）与返回值（Result）混战、取消靠伪装成错误”的混乱模型，在内核层建立严格的 **4 元结果全序格** $(\mathcal{O}, \sqsubseteq, \sqcup)$：

```
        Halt(HaltCause)         ← 顶元素 ⊤：吸收一切后续组合与并行分支（Fail-Closed）
             ▲
       Cancel(CancelReason)     ← 协作式结构化取消（不可静默吞噬，触发清理与补偿）
             ▲
         Fail(E_aci)            ← 类型化 ACI 错误并集（可预期、可恢复、可精确匹配）
             ▲
           Ok(V)                ← 底元素 ⊥：正常因果推进
```

**形式化语义与组合律**：
1. **顺序组合（Bind `>>=`）**：
   - `Ok(v) >>= f  ≡  f(v)`
   - `Fail(e) >>= f  ≡  Fail(e)`（可通过 `?` 向上传播或 `on_err` 拦截恢复为 `Ok`）
   - `Cancel(r) >>= f  ≡  Cancel(r)`（跳过正常续体，但沿调用栈依次执行注册的 `defer` / `Abort(Cont)` / Saga `compensate`）
   - `Halt(h) >>= f  ≡  Halt(h)`（**绝对吸收**：不执行任何业务逻辑续体，立即冻结当前工作流帧并写入取证审计日志）
2. **并行组合（`parallel(a, b)`）**：两个分支的结果标签按格上确界 $\text{tag}(a) \sqcup \text{tag}(b)$ 合并——若一侧 `Halt`，整体立即 `Halt`；若一侧 `Cancel` 且另一侧 `Ok`/`Fail`，整体 `Cancel`；若均为 `Fail`，合并为 ACI 错误并集。
3. **ACI 错误并集**：`Fail` 载荷构成结合（Associative）、交换（Commutative）、幂等（Idempotent）的类型集合 `E1 | E2 | ..SubErr`，`E | E ≡ E`、`E1 | E2 ≡ E2 | E1`，零手工 `From` 样板代码。

### 2.2 幂等性层次格与静态编译拒绝

所有 `port` 方法在声明时必须归入四级**幂等性全序格**：

$$\texttt{Pure} \;<\; \texttt{Idempotent} \;<\; \texttt{Compensatable} \;<\; \texttt{NonIdempotent}$$

组合操作的幂等性由编译器按子调用上确界自动推导：$\text{idem}(f \circ g) = \text{idem}(f) \sqcup \text{idem}(g)$。

| 幂等性等级 | 数学与工程语义 | 允许 `retry`? | 允许 `compensate`? | 对应分布式 E2 契约 |
|---|---|---|---|---|
| `Pure` | 无副作用、引用透明、可任意重算或消除 | **允许** | 无需 | 本地计算 / 只读快照 |
| `Idempotent` | $f(k, x) \circ f(k, x) \equiv f(k, x)$；携带确定性幂等键与 `payload_hash` 守护 | **允许** | 可选 | `IdempotentE2`（~85–95%） |
| `Compensatable` | 不可直接盲目重试，但存在语义逆操作 $f^{-1}$ 且可对账确认状态 | **禁止盲目重试**（须经对账） | **允许**（配对 `compensate`） | `ReconcilableE2`（~4.9–14.9%） |
| `NonIdempotent` | 不可重试且无安全逆操作（如不可撤回的外部电汇、物理发信） | **静态拒绝** `E-REC-RETRY-NON-IDEMPOTENT` | **静态拒绝** `E-REC-COMPENSATE-NON-IDEMPOTENT` | `OpaqueNonIdempotentE2`（<0.1% 尾迹 -> `AmbiguousHalt`） |

```gift
port LegacyWirePort {
    fn send_irrevocable_wire(req: Verified<WireReq>) -> Untrusted<WireAck> ! NetErr
      idempotency: NonIdempotent;
}

fn bad_retry(req: Verified<WireReq>) -> Untrusted<WireAck> ! NetErr with [LegacyWirePort] {
    // 编译期静态拒绝！
    // error[E-REC-RETRY-NON-IDEMPOTENT]: cannot apply `retry` to port call
    //   `LegacyWirePort.send_irrevocable_wire` with idempotency class `NonIdempotent`.
    //   help: wrap with a deterministic idempotency key (`IdempotentE2`) or handle
    //         ambiguity via `ReconcilableE2` / fail-closed `AmbiguousHalt`.
    retry(max_attempts: 3, backoff: FullJitter) {
        LegacyWirePort.send_irrevocable_wire(req)
    }
}
```

### 2.3 八条恢复定律（Recovery Laws R1–R8）

Gift Ω 的编译器（`P1`/`P2`/`P3`）、运行时（`dist_m2`）与存储引擎共同维护以下 8 条正交恢复定律：

| 编号 | 定律名称 | 形式化约束与系统机制 | 违规拦截 / 错误码 |
|---|---|---|---|
| **R1** | **结果格吸收与单调性律** | $O \in \{\texttt{Ok} \sqsubseteq \texttt{Fail} \sqsubseteq \texttt{Cancel} \sqsubseteq \texttt{Halt}\}$。`Halt` 绝对吸收所有顺次与并行续体；`Cancel` 严禁被 `on_err` 降级为 `Ok` 或静默吞噬。 | `E-REC-SWALLOW-CANCEL`<br>`E-REC-CATCH-HALT` |
| **R2** | **幂等门控重试律** | `retry` 仅接受 $\text{idem}(e) \le \texttt{Idempotent}$。对 `IdempotentE2` 强制绑定确定性键 `gft1:<tenant>:<wf>:<epoch>:<step>:<group>` 并在重试前校验 `payload_hash` 一致性。 | `E-REC-RETRY-NON-IDEMPOTENT`<br>`E-REC-IDEM-PAYLOAD-MISMATCH` |
| **R3** | **事务边界纯净律** | `Db.tx` 块内严格满足 `!CPS`（禁止挂起持久化）、禁止调用 `>50ms` 外部网络/`std.oracle`、禁止注册或触发 Saga `compensate`。严格执行分层挂载偏序：外层 `Observe > Db > Durable`，内层 `Observe > Db.Tx > E2.Outbox`。 | `E-REC-YIELD-IN-TX`<br>`E-REC-COMPENSATE-IN-TX`<br>`E-ZONE-EXTERNAL-IN-TX` |
| **R4** | **事务性 Outbox 原子耦合律** | 所有跨 DB 与外部系统的写副作用必须通过同一 `Db.tx` 原子提交领域状态变更与 `e2_outbox` 记录（预写 `DISPATCHING(fence)` 并落盘 fsync），彻底消除双写不一致（Dual-Write）。 | `E-REC-UNCOUPLED-DUAL-WRITE` |
| **R5** | **LIFO 独立事务补偿律** | Saga 遭遇 `Fail` 或 `Cancel` 时，已成功提交的 `Compensatable` 步骤按严格 **LIFO 逆序**执行补偿；每个 `CompensateFrame` 必须在**全新独立的 `Db.tx`** 中执行，且补偿体自身必须为 `Idempotent`。 | `E-REC-NON-IDEMPOTENT-COMP` |
| **R6** | **防“免费午餐”原子墓碑律** | `gift_idempotency` 表维护 4 态有限状态机：`CommittedOk \| CommittedFail \| Compensated \| Halted`。Saga 补偿执行时，在同一事务内原子将原记录从 `CommittedOk -> Compensated` 翻转为不可逆墓碑；重放旧幂等键将收到 `Compensated` 而非缓存的 `CommittedOk`，彻底关闭 Free-Money 套利漏洞。 | `IDEMP-1..3` 运行时原子 CAS + 静态检查 |
| **R7** | **跨挂起陈旧视图衰变律** | 任何持久化实体 `D<S>` 跨越 `PersistedCps` 挂起边界后，类型系统自动将其衰变为 `StaleView<D<S>>`，禁止直接用于状态迁移 `on`；必须在新 `Db.tx` 内重新加载并通过 `(state_tag, version)` 乐观锁校验。 | `E-STATE-STALE-ACROSS-YIELD` |
| **R8** | **歧义停机与有栅栏裁决律** | 面对 Two Generals 不可判定尾迹（`OpaqueNonIdempotentE2` 断连/超时，或 `ReconcilableE2` 经 `gift-reconciler` 轮询超出 `reconcile_ttl` 仍未决），严禁盲目重试或自动回滚；强制跃迁至 `Halt(AmbiguousHalt)`，固化 `GFTREC01` 取证包与 `fence_token`，仅允许带 `--expect-fence` 的 `gift ops resolve-halt` 人工/双控裁决并写入哈希链 `e2_halt_audit_log`。 | `Halt(AmbiguousHalt)` + `FencedOut` 保护 |

### 2.4 Transactional Saga、Outbox 与原子墓碑端到端范式

```gift
fn checkout_saga(
    idem_key: IdemKey,
    order_id: OrderId,
    amount: Money<Usd>,
    card: Secret<CardToken>,
) -> Verified<OrderConfirmed> ! CheckoutErr
  with [Db, Durable, PaymentGateway, InventoryPort, Observe]
{
    // 步骤 1：本地事务 + Outbox 原子耦合（遵循 R3, R4, R6）
    // gift_idempotency 记录在此事务内写入 CommittedOk
    let reservation = bind Db.tx(idempotency: idem_key) in {
        let inv = Inventory.reserve_local(order_id)?
        E2.Outbox.enqueue("inventory.reserved", inv.to_event())?
        Ok(inv)
    }
    // 注册 LIFO 补偿帧（R3: 位于 Db.tx 之外；R5: 触发时开启独立新 Db.tx；R6: 原子翻转墓碑）
    compensate |res| {
        bind Db.tx(tombstone_transition: (idem_key, CommittedOk -> Compensated)) in {
            Inventory.release_idempotent(res.reservation_id)?
            E2.Outbox.enqueue("inventory.released", res.to_release_event())?
            Ok(())
        }
    };

    // 步骤 2：持久化挂起跨越外部支付端口（R2: IdempotentE2 确定性键）
    let charge_key = Durable.derive_step_key(idem_key, step: "charge")
    let raw_receipt = retry(max_attempts: 4, backoff: FullJitter) {
        PaymentGateway.charge(charge_key, amount, card)
    }
    compensate |receipt| {
        let refund_key = Durable.derive_step_key(idem_key, step: "refund")
        retry(max_attempts: 5, backoff: FullJitter) {
            PaymentGateway.refund(refund_key, receipt.charge_id, amount)
        }
    };

    // 模式 3 IFC 洗白：Untrusted<ChargeReceipt> -> Verified<ChargeRecord>
    let verified_charge = ChargeRecord.verify(raw_receipt)?

    // 步骤 3：跨挂起后在新事务内重读权威实体（遵循 R7，杜绝陈旧状态）
    bind Db.tx(idempotency: Durable.derive_step_key(idem_key, step: "confirm")) in {
        let fresh_order = Db.reload_checked(order_id, expected_state: Pending)?
        let confirmed = fresh_order.confirm(verified_charge)?
        Db.save(confirmed)?
        Ok(confirmed)
    }
}
```

---

## 3. 零仪式多租户能力流与统一 `|>` `RelPlan` 查询代数

### 3.1 Rank-2 `'t` `Session + Tenant` 零仪式多租户隔离

传统多租户后端最致命的漏洞源是遗漏某个查询中的 `WHERE tenant_id = ?`。Gift Ω 通过 **Rank-2 存在量化生命周期 `'t`** 与 `bind` 能力流，在**入站 `port` 一次性安装租户上下文**，全链路自动强制隔离：

```gift
// 入站 HTTP/gRPC 网关端口：唯一安装 Session + Tenant<'t> 的位置
fn handle_request(req: Untrusted<HttpRequest>) -> HttpResponse with [AuthPort, Db, Search, Analytics] {
    let auth = AuthPort.authenticate(req)?   // 验证 JWT/mTLS，签发存在量化生命周期 't
    // Rank-2 闭包确保 Tenant<'t> 不可逃逸出本次请求作用域（含 impersonate 非逃逸）
    auth.with_scoped_tenant |session: Session<out Role>, tenant: Tenant<'t>| {
        bind Session = session
        bind Tenant  = tenant
        in {
            // 业务路由与所有下游查询：零手工传递 tenant_id！
            dispatch_route(req)
        }
    }
}
```

**跨并发与跨挂起的多租户安全铁律（`TEN-PAR-1` / `TEN-REL-2` / `TEN-CPS-3`）**：
1. **并发安全共享（`TEN-PAR-1`）**：同一作用域内的 `parallel` / `race` 子任务可安全借用同一不可变 `Tenant<'t>`，严禁在子任务中通过 `impersonate` 提权并将新租户能力逃逸至外层或全局静态槽。
2. **4 后端强制前置下推（`TEN-REL-2`）**：编译器与 Zone C 适配器对 4 类存储后端强制自动注入当前 `Tenant<'t>` 隔离谓词：
   - **PostgreSQL / CockroachDB**：事务开启时自动执行 `SET LOCAL app.tenant_id = $1` 激活数据库原生 RLS（Row-Level Security），同时在生成的 `RelPlan` SQL AST 中双重注入 `AND tenant_id = $1`。
   - **DuckDB / ClickHouse（OLAP）**：`AnalyticsQuery`（Substrait / `sea-query`）自动改写表扫描节点注入 `tenant_id` 分区裁剪，并校对 `GFCAS2` 对象存储租户前缀。
   - **Tantivy / Meilisearch / OpenSearch（Search + Hybrid Vector）**：**强制 Pre-RRF 下推**——在 BM25 词项召回与 ANN 向量近邻检索**之前**即下推 `ActorTenant` 过滤条件，再进入确定性 `ScaledI64` 倒数排名融合（RRF，$\sum \frac{w_r}{k + \text{rank}_r}, k=60$）。严禁“全局 Top-K 后过滤”（杜绝跨租户 IDF 侧信道泄露与结果集被其他租户挤空）。
   - **EventBus / CDC / `GFENV1`**：每条 `CdcRecord` 绑定 `tenant_id` 与租户级加密信封 `GFENV1` DEK；`Privacy.shred_subject` 销毁 DEK 并广播带 `shred_lsn` 栅栏的 `ShredSubject` 墓碑，各 Sink 物理擦除并拦截 `event.lsn < shred_lsn` 的迟到重放，彻底消除僵尸 PII。
3. **跨 CPS 持久化挂起的租户完整性（`TEN-CPS-3`）**：`PersistedCps` 序列化帧头嵌入经 HMAC 签名的 `CpsTenantHeader`；恢复执行前 `DurableLease.reverify()` 校验租户未停用且租户签名未被篡改，否则立即 `Halt(TenantIntegrityViolation)`。

### 3.2 统一 `|>` `RelPlan` 查询代数：内存与外部存储同构

Gift Ω 用同一套声明式关系管道语法 `|>` 统一操作 **Zone A 内存 `BoundedMap`** 与 **SQL / OLAP / Search 外部 `port`**。编译器在 `P1`/`P3` 阶段将管道降级为类型化的 **`RelPlan` 关系代数 IR**，按数据源特性执行下推或零分配融合：

```gift
// 同构关系查询：无论数据源是内存 BoundedMap 还是 Postgres / DuckDB / Tantivy
fn top_active_invoices(min_total: Money<Usd>)
  -> StaleView<Untrusted<List<InvoiceSummary>>> ! DbErr
  with [Db, Tenant]
{
    // Db.table(Invoice) 自动携带当前 Tenant<'t> 过滤谓词
    Db.table(Invoice)
      |> filter(|inv| inv.status == Open && inv.total >= min_total)
      |> join(Db.table(Customer), on: |inv, c| inv.customer_id == c.id)
      |> order_by(|(inv, _)| desc(inv.total), asc(inv.id))
      |> limit(50)
      |> select(|(inv, c)| InvoiceSummary { id: inv.id, customer: c.name, total: inv.total })
      |> execute()
}

// 完全相同的 |> 管道作用于 Zone A 内存 BoundedMap（编译为单遍零分配循环，无 SQL、无 Untrusted）
fn filter_local_cache(cache: BoundedMap<InvoiceId, Invoice, 1024>, min_total: Money<Usd>)
  -> List<InvoiceId>
{
    cache.values()
      |> filter(|inv| inv.status == Open && inv.total >= min_total)
      |> order_by(|inv| desc(inv.total), asc(inv.id))
      |> take(50)
      |> map(|inv| inv.id)
      |> collect()
}
```

**`RelPlan` 多后端下推矩阵**：

| 数据源 | `RelPlan` 编译目标 | 租户隔离位置 | 返回类型封装 | 关键编译期保障 |
|---|---|---|---|---|
| Zone A `BoundedMap` / SoA | 融合循环（Loop Fusion，0 中间分配） | 作用域内存隔离 | 精确本地类型 `T` | 静态有界容量 + `QF_LIA` 边界证明 |
| `Db`（Postgres / CRDB） | 参数化 SQL AST（`sea-query`） | `SET LOCAL` RLS + SQL AST 双重下推 | `Db.tx` 内为权威 `Verified<T>`；只读快照为 `StaleView<T>` | 零 SQL 注入、`spec unique` 索引校验 |
| `Analytics`（DuckDB / CH） | Substrait / 列式执行计划 | 分区裁剪 + `GFCAS2` 租户前缀 | `StaleView<Untrusted<Row>>` | $O(1)$ 内存流式扫描 50GB+ Parquet |
| `Search`（Tantivy / OS） | `SearchQuery` / `HybridQuery` | **Pre-RRF** 强制过滤下推 | `StaleView<Untrusted<SearchHit<Doc>>>` | 确定性 `ScaledI64` RRF + 规范 `(score_desc, doc_id_asc)` 决胜 |

---

## 4. 分布式系统代数与因果 UI 统一

### 4.1 应对 CAP / FLP / Two Generals 的三层协调漏斗

Gift Ω 诚实面对分布式物理定律（Fundamental Law #5），不隐藏网络分区与共识开销，而是提供编译期可验证的 **3 层协调漏斗**：

```
                   所有分布式状态操作
                          │
        ┌─────────────────┼─────────────────┐
        ▼                 ▼                 ▼
 Tier 0: std.calm   Tier 1: EscrowQuota   Tier 2: LocalHome<R>
  (0 WAN RTT)       (~99.5% 0 WAN RTT)    (本地0 RTT / 跨区显式)
  • Join-Semilattice • O'Neil 托管切分      • 幽灵类型区域归属分片
  • GFC1 ACI 证明    • S = E_0 + Σ E_r     • FencingToken(u64)
  • 非单调读强制      • 全局 @conservation   • CLOCK_BOOTTIME 租约
    seal/Watermark   • 异步低水位调拨 Saga   • 复用 PG/etcd/CRDB/FDB
```

#### 1. Tier 0：CALM 单调性与零协调聚合（`std.calm`）
- 依据 **CALM 定理（Consistency As Logical Monotonicity）**：凡逻辑单调的程序皆可在无全局协调下达成最终一致性。
- `std.calm` 内置格类型：`Max`、`Min`、`SetUnion`、`MapUnion`、`GCounter`、`Lww<T, Hlc>`，由编译器生成 GFC1 自组合 ACI 证明，本地直接合并并通过 CDC/NATS 异步反熵。
- **非单调读取边界**：任何非单调操作（如统计总数封口、判定“不存在”）必须显式声明封口模式：
  - Zone A 强一致（CP）：`stream.seal(SealMode.Quorum)`
  - Zone B/C 高可用（AP）：`stream.seal(SealMode.Watermark(lag))` 或单调阈值触发 `on_monotone_threshold`

#### 2. Tier 1：`EscrowQuota<R, C>` 零协调守恒分片
- 针对高频扣减且必须满足全局守恒律（`@conservation`：库存、配额、预算余额不可超卖）的场景，采用 **O'Neil Escrow / Demarcation 协议**：
  $$S = E_0 + \sum_{r \in \text{Regions}} E_r, \quad \forall r: E_r \ge 0$$
- 本地扣减仅在本地 `Db.Tx<LocalHome<R>>` 中验证 `available >= delta`，**0 WAN RTT**，即便发生跨洲际 WAN 分区，全局总量守恒仍无条件成立。
- 当 $E_r < \text{low\_watermark}$ 时，异步触发带 `FencingToken` 的跨区调拨 Saga（严格守恒 $E_{\text{src}}' + E_{\text{dst}}' = E_{\text{src}} + E_{\text{dst}}$）；若突发耗尽，按策略执行有界 `after(d)` 跨区借调（1 WAN RTT）或快速失败 `Fail(InsufficientLocalEscrow)`。

#### 3. Tier 2：`LocalHome<R>`、`FencingToken(u64)` 与 `CLOCK_BOOTTIME` 看门狗租约
- **Wheel-First 共识**：严禁自研元数据共识；租约与单调栅栏直接复用 Postgres（`BIGSERIAL` / Patroni Raft）、etcd（`ModRevision` + `Lease`）、CockroachDB（`SERIALIZABLE`）或 FoundationDB（versionstamp）。
- **强制 `FencingToken(u64)`**：每次状态落盘、`e2_outbox` `DISPATCHING` 抢占及外部 Sink 写入必须原子校验 `incoming_fence > high_water_fence`（或 `WHERE fence_token = $expected`）；过期脑裂 Worker 收到 `Halt(FencedOut)` 并立即中止。
- **`CLOCK_BOOTTIME` 自适应看门狗租约（对抗 VM 冻结与时钟回拨）**：
  - 本地租约倒计时**严禁使用 `CLOCK_REALTIME`**，强制使用计入 VM 挂起/冻结时间的单调钟 `CLOCK_BOOTTIME`。
  - Worker 本地自栅栏（Self-Fence）截止时间：
    $$T_{\text{self\_fence}} = T_{\text{acq}} + \frac{L}{1 + \rho_{\max}} - \delta_{\text{guard}}$$
    其中 $\rho_{\max}$ 为最大时钟漂移上界，$\delta_{\text{guard}}$ 为安全保护带；存储端仅以自身单调/Raft 时钟裁定租约过期。
  - 心跳周期 $h = L / 3$，租约时长 $L$ 按 `EWMA + 4*MAD` 自适应收放于 $[L_{\min}, L_{\max}]$；争用退避采用 `ChaCha8Rng` 驱动的 **Full-Jitter Backoff** $\text{sleep} \sim \mathcal{U}(0, \min(\text{cap}, \text{base}\cdot 2^{\text{attempt}}))$ 打破 FLP 活锁。

### 4.2 `PersistedCps` Axiom A2：跨纪元无停机热迁移

长周期工作流（`@long_lived` / `PersistedCps<S>`）的续体状态被编译为自描述、带类型指纹的 **`GSP2`（Gift Snapshot Protocol v2）** 二进制帧持久化存储。当业务代码发布从纪元 $e$ 升级至 $e+1$ 时，**Axiom A2（跨纪元双模拟与演进公理）** 保证在途工作流零丢失、零停机平滑迁移：

$$\forall \sigma_e \in \text{Frame}_e,\quad \text{Step}_{e+1}(\text{Cutover}_{e \to e+1}(\sigma_e)) \;\approx_{\text{obs}}\; \text{ExpectedEvolution}(\sigma_e)$$

**强制演进三要素**：
1. **`drain_ttl` 排空窗口**：旧纪元 Worker 在 `drain_ttl` 内优先耗尽短生命周期帧。
2. **强制 `@epoch_cutover` 策略**（对所有 `@long_lived` 工作流，缺省编译报错 `E-MIG-MISSING-EPOCH-CUTOVER`）：
   - `Upcast(lens_fn)`：纯函数状态透镜将旧 `GSP2` 帧无损升维至新纪元状态机节点（配合 `design` 字段 `#N` 编号与 `states {}` 节点分裂/合并映射）。
   - `CompensateAndRestart`：触发 R5/R6 LIFO 补偿与原子墓碑翻转，随后在新纪元以同一业务意图安全重放。
   - `Quarantine`：将不兼容的在途帧置入隔离队列，触发运维告警，待人工校验或定向切流后恢复。
3. **N-1 / N+1 零锁滚动部署**：数据库模式演进严格遵循 `EXPAND -> BACKFILL -> CONTRACT` 三阶段零锁 DDL，确保旧版本与新版本实例在灰度期间并发读写同一 `GSP2` 与表结构零冲突。

### 4.3 Pass-5 签名因果 UI DAG：Entity + DBSP/Z-Set 增量响应式统一

在 Gift Ω 中，**UI 不是游离于领域模型之外的另一套前端状态机**——响应式 UI 状态本质上就是一个标准 **Entity**，所有派生界面视图都是对该 Entity 的纯查询，由 **Pass-5 签名因果 UI DAG** 结合 **DBSP（Database Stream Processing）/ Z-Set 增量代数** 驱动局部重算：

```
  用户交互 (Click/Input)
          │ 跨越 UI Port (Untrusted<UiIntent>)
          ▼
   Proposal.patch(domain_rev) ──► 乐观本地草稿 (带 domain_rev 版本戳)
          │                                      │
          ▼                                      ▼
   权威 Entity 状态变更 ΔS (Z-Set)        后端/Zone A 裁决返回
          │                              ProposalAck(KeepDraft | Revert)
          ▼
   Pass-5 静态因果 DAG (字段路径 PosRead + Arena 每槽 (gen, ver) 戳)
          │
          ▼  DBSP 增量算子: Δ(Q(S)) = Q^Δ(S, ΔS)
   O(|Δ|) 局部 DOM / GPU 渲染指令 + 键绑定 ScrollAnchor 虚拟列表
```

**五大统一机制**：
1. **Z-Set 增量视图计算**：集合与状态被建模为整数权重映射 $S: K \to \mathbb{Z}$（插入为 $+1$，删除为 $-1$）。对于任何由 `|>` `RelPlan` 表达的 UI 派生视图 $Q$（过滤、排序、分组汇总、连接），编译器自动合成增量算子 $Q^{\Delta}$，当底层 Entity 产生变更集 $\Delta S$ 时，仅以 $O(|\Delta S|)$ 复杂度计算视图增量 $\Delta V = Q^{\Delta}(S, \Delta S)$，彻底消灭全量 Virtual DOM Diff。
2. **Pass-5 静态因果无环图与每槽 `(gen, ver)` 版本戳**：
   - 编译期 Pass-5 对 UI Entity 的字段读取路径（`PosRead`）构建静态无环因果 DAG（杜绝循环依赖与中间态闪烁 / Glitch-Free）。
   - 底层 64-slot 分页 CoW `Arena<T>` 为每个槽位维护 `(gen, ver)` 因果签名戳，任何未受 $\Delta S$ 影响的分支在 $O(1)$ 指针/版本比对后直接跳过。
3. **同步窗口化大列表（`Ui.virtual_list_with`）**：内置原生虚拟滚动支持（`Ui.virtual_list_with(data, ctx_fn, row_fn)`）与键绑定 `ScrollAnchor`，在十万级行数据高频更新下保持恒定帧时间与零滚动跳动。
4. **因果签名提案（`ProposalAck`）**：用户编辑草稿经 `Ui.field` / `Proposal.patch` 携带当前 `domain_rev` 提交；当并发后端推送或校验冲突发生时，系统返回显式 `ProposalAck(KeepDraft | Revert)`，由类型系统确定性决定保留用户未提交草稿或回滚至权威快照，彻底消除前后端状态撕裂。
5. **值语义流式布局构建**：UI 组件节点采用 `take self -> Self` 线性转移 + 紧凑位标志 `style_flags: u32` + `.apply()`/`.when()` 组合，零闭包堆分配，与 Zone A/B MVS-2A 内存模型无缝同构。

---

## 5. 编译期诊断码速查与跨 Track 一致性校验

### 5.1 核心诊断码（归属 `P1`–`P5` / `P8`，与 65/72-Code 宪法完全对齐）

| 诊断码 | 所属 Pass | 触发条件 |
|---|---|---|
| `E-IFC-SECRET-LEAK` | `P2` / `P8` | `Secret<T>` 流入 `Observe` 或未声明接受 `Secret<T>` 的外部 `port` |
| `E-IFC-SECRET-SIZE-LEAK` | `P2` | 对含 `Secret<T>` 的类型调用 `size_of` 或结构反射 |
| `E-REC-RETRY-NON-IDEMPOTENT` | `P1` / `P2` | 对 `NonIdempotent`（或未包装幂等键的 `Compensatable`）端口应用 `retry` |
| `E-REC-COMPENSATE-NON-IDEMPOTENT` | `P1` / `P2` | 对 `NonIdempotent` 端口注册自动 `compensate` |
| `E-REC-COMPENSATE-IN-TX` | `P2` / `P3` | 在 `Db.tx` 事务块内部注册或触发 Saga `compensate` |
| `E-REC-YIELD-IN-TX` | `P2` | 在 `Db.tx` 事务块内部发生 `PersistedCps` 持久化挂起（`!CPS` 违背） |
| `E-STATE-STALE-ACROSS-YIELD` | `P2` | 跨越 `PersistedCps` 挂起后直接对衰变的 `StaleView<D<S>>` 执行状态迁移 |
| `E-CDC-PII-UNSHREDDABLE` | `P2` / `P3` | 投影 `@pii` 字段至 Search/OLAP 但缺少 `subject_key` 或 `Redact` 策略 |
| `E-OBS-UNBOUNDED-CARDINALITY` | `P2` | 将无界高基数动态字符串注入 `Observe` 指标标签 |
| `E-MIG-MISSING-EPOCH-CUTOVER` | `P3` | `@long_lived` `PersistedCps` 工作流未声明 `@epoch_cutover` 迁移策略 |
| `E-SHD-PROD-URL-BLOCKED` | `L4` 运行时 | `gift replay --shadow-live` 试图向非白名单生产 URL 发包 |

### 5.2 与 Tracks 1–6 的全局一致性锁定清单

- **与 Track 1（三原语与极简语法）**：`effect`/`handle`/`extern`/模块边界 100% 坍缩为 `port` + `bind`，零新增冗余语法概念；`coherent port` 复用唯一的多态与孤儿规则。
- **与 Track 2（Entity 与 `always` 不变量）**：所有跨越 `port` 的入站值自动为 `Untrusted<T>`，严格经由 Entity 的 `always` 定律晋升为 `Verified<T>`；`StaleView` 跨挂起衰变与 `states {}` 乐观锁无缝衔接。
- **与 Track 3（MVS-2A 内存与 3-Zone 隔离）**：Zone A `core_m0` 保持 0 外部依赖与 0 堆分配；所有重型轮子（`sqlx`/`reqwest`/`rdkafka`/`tantivy`/`duckdb`）严格隔离于 Zone C `gift_host_firewall` 之后；UI 复用 64-slot 分页 CoW `Arena<T>`。
- **与 Track 4（Wall 2 TCB 极简验证器）**：`Untrusted`/`StaleView`/`Secret` 构造器密封于 `gift-core-axioms`；`taint_gate` 零外部轮子依赖，Wall 2 TCB 零膨胀（`+0 LOC`）。
- **与 Track 5（验证证据格与 DST 测试）**：`bind` 无色切换 `SimDb`/`SimClock`/`SimNet`/`SimSearch`/`SimAnalytics`/`SimLlm`，`ChaCha8Rng` 确定性混沌矩阵 + `ddmin_dst` 缩减 + `GFTREC01` 一键 `gift replay` 形成完整 Tier 2 DST 闭环。
- **与 Track 6（可观测性、Schema 演进与工程生态）**：`Observe` 遵守 `Secret<T>: !ObsSafe` 与静态基数约束；`GSP2` 帧与 `EXPAND -> BACKFILL -> CONTRACT` 零锁 DDL 保证百万行级单体仓库的 N-1/N+1 平滑演进。
