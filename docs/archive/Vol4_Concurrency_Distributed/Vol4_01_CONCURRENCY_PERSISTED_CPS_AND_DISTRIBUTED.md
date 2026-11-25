# Gift v1.0 统一语言标准 · 第四卷：并发、持久化 CPS 与分布式系统规范

> **文档编号**：`Vol4_01_CONCURRENCY_PERSISTED_CPS_AND_DISTRIBUTED`  
> **标准版本**：Gift v1.0 Unified Standard（纯设计规范 / Pure Design Specification）  
> **上游规范依赖**：Core $\lambda_{\text{Gift}}$ v2、三区隔离架构（Zone A `core_m0` / Zone B `dist_m2` / Zone C `host_rt`）、`GSP2` / `GFCBOR1` / `GFTREC01` / `GFI1 v2` 线协议规范、Lean 4.36.0 机检定理库（`Gift05`、`Gift06`、`Gift11`、`Gift17`、`Gift24`、`Gift25`、`Gift29`、`Gift30`、`Gift33`、`Gift42`、`Gift43`）  
> **语法与 TCB 零膨胀承诺**：+0 全局关键字（冻结于 30 个）、+0 Wall 2 (`gift-verifier`) TCB 代码行；全部运维上限参数化于 `gift.toml [limits.*]`，仅线协议与代数不变量为 Class 1 冻结常量。

---

## 1. 结构化并发与确定性仿真测试（Structured Concurrency & DST）

Gift v1.0 将并发控制与可观测故障仿真作为一等代数效应（`effect Conc` 于 Zone C、`effect Durable` 于 Zone B），在 Zone A (`core_m0`) 中静态禁止任何并发原语或阻塞原语。所有并发执行均受词法作用域、线性资源分离与确定性调度三重约束。

### 1.1 Nursery 树与零孤儿任务保证（Zero-Orphan Guarantee）

任何并发分支只能派生于显式词法作用域 `ConcScope`（持久化场景下对应 `PersistedCps` 的 `GSP2` 作用域账本），不存在脱离父作用域的“游离/分离任务”（detached task）。在 `Gift17` 形式化模型中，任务集合构成递归作用域树 `NurseryTree`：

- **任务状态机**：`TaskState ::= Running | Completed | Cancelled`，每个任务 `Task { id: TaskId, state: TaskState, resources: List ResId }` 持有严格隔离的线性资源清单。
- **作用域退出不变量**：无论父作用域正常汇合（`joinAll` / `NurseryTree.joinTree`）还是因兄弟失败/外部取消触发级联中止（`cancelNursery` / `NurseryTree.cancelTree`），作用域在返回控制权之前**必须**等待全部子任务及后代子树进入终态 `{Completed, Cancelled}` 并完成全部资源释放：
  - `Gift17.nursery_zero_orphan_tasks` 与 `Gift17.nurseryTree_joinTree_zero_orphans`：正常汇合后，`AllTerminated (joinTree t)` 恒成立，零孤儿任务残留。
  - `Gift17.cancelNursery_zero_orphan_tasks` 与 `Gift17.nurseryTree_cancelTree_zero_orphans`：取消传播后，子树中全部节点均进入终态，不存在后台悬挂协程。
  - `Gift17.cancelNursery_preserves_child_count` 与 `Gift17.joinAll_preserves_child_count`：作用域操作不丢弃任何已派生任务句柄，保证全量清点。

### 1.2 `parallel` / `race` / `timeout` 取消安全性与线性清理（`Gift17`）

并发组合子 `parallel { ... }`、`race { ... }` 与 `timeout(d)` 在编译期（`P2.0`/`P2.5`）与运行期同时强制执行以下四条取消安全契约：

| 并发原语 | Zone C (`effect Conc`, `std.conc`) | Zone B (`effect Durable`, `std.durable`) | 降级帧 / 作用域表示 |
| :--- | :--- | :--- | :--- |
| **全量并行汇合** | `Conc.join` / `parallel { ... }` | `Durable.join` / `parallel { ... }` | `ConcScope` / 扁平内联 `JoinFrame<F1, F2>` |
| **竞速单胜者** | `Conc.race` / `race { ... }` | `Durable.race` / `race { ... }` | `ConcScope` / `RaceFrame<F1, F2>` + `scope_winner` CAS |
| **有界超时** | `Conc.timeout(d)` | `Durable.timeout(d)` | `TimeoutFrame<F>`（持久化绝对 `deadline_at`） |
| **有界并发池** | `Conc.pool(max_workers, queue_cap, policy)` | `Durable.fanout_bounded(max_inflight, queue_cap, policy)` | 确定性 FIFO `VecDeque` / `BoundedFanoutFrame<F, K, B>` |

1. **不相交线性所有权分离（Disjoint Linear Ownership）**：同一 `parallel` / `race` 的任意两个兄弟分支上下文必须满足 $\Gamma_1 \bowtie \Gamma_2$（静态拒绝共享 `&mut` 或重复捕获线性令牌，诊断码 `E-MEM-LINEAR-SPLIT`）。
   - `Db.Tx` 为 `!CPS`，静态禁止跨 `parallel`/`race`/`timeout`/`pool` 边界存活（`E-EFF-TX-CONC` / `E-EFF-CPS-IN-NONCPS`）。
   - `SyncPinLease` 静态标记为 `!Send + !CPS + !ConcSplit`，禁止被并发分支捕获（`E-MEM-PIN-CONC`）；仅拥有所有权的 `AsyncDmaLease<T>` 可跨 Zone C 异步边界并在取消时由 L4 CQE 回收。
2. **协作式取消点与有界屏蔽清理（Cooperative Cancellation & Masked Cleanup）**：
   - 运行态配置表示为五元组 $\langle e, \sigma, \kappa, \mu, \theta \rangle$，其中 $\mu \in \{\text{Unmasked}, \text{Masked}(b)\}$ 为取消屏蔽态及确定性清理预算 $b = (\text{deadline}, \text{fuel})$，$\theta \in \{\text{None}, \text{PendingCancel}(\text{tid}, r)\}$ 为单调取消闩锁。
   - **核心小步语义律**：
     - `[E-PURE-NO-CANCEL]`：纯计算步 $\langle e, \sigma \rangle \longrightarrow_{\text{pure}} \langle e', \sigma' \rangle$ 严格忽略 $\theta$，不因外部取消信号撕裂内存不变式。
     - `[E-YIELD-CANCEL]`：当 $\mu = \text{Unmasked}$ 且 $\theta = \text{PendingCancel}(\text{tid}, r)$ 时，仅在显式效应挂起点（yield / I/O / 通道收发 / 定时器）立即将当前求值折叠为终态 `Cancel(tid, r)`。
     - `[E-MASKED-CLEANUP]`：进入 `defer` / `on_err` / 线性令牌撤销帧时自动切入 $\mu = \text{Masked}(b)$，以逆词法 LIFO 顺序执行不可失败清理（`! Never`），防止嵌套取消打断资源回收；若耗尽清理预算 $b$ 则确定性升级为 `Halt(CleanupBudgetExceeded)`。
   - `OneShotLease<Cap>` 在取消路径上必须通过撤销分支产出 `RevokedLease<Cap>`，杜绝句柄泄漏与双重消费。
3. **`race` 败者强制排空（Mandatory Loser Drain）**：
   - 胜者 `winnerId` 确立后，`race` **严禁**立即返回结果；作用域必须先将全部败者分支 $j \neq \text{winnerId}$ 置为 `Cancelling`，等待其完成本地 `defer` 清理（Zone C）或持久化 `compensate` 回滚（Zone B）并全部进入终态，方可向父续体返回值。
   - `Gift17` 机检定理：`race_winner_completed`、`race_cancels_losers`、`race_zero_orphan_tasks`、`race_releases_all_resources`。
4. **线性资源守恒与零双重释放**：
   - `Gift17.cancel_releases_all_resources` 与 `Gift17.nurseryTree_cancelTree_releases_all` 证明取消后无残留句柄。
   - `Gift17.cancelNursery_resource_count_conservation` 与 `Gift17.cancelNursery_every_held_released` 证明释放总数严格等于分支原持有资源总数。
   - `Gift17.disjoint_cancel_no_double_release` 证明在不相交前提 `NoDup (allChildResources n.children)` 下，释放列表无重复（`NoDup`），从数学上根除 double-free 与双重撤销。

### 1.3 四元结果格（4-Way Outcome Lattice）与八条恢复公理（R1–R8）

Zone B/C 中所有计算的终态均落入严格全序的四元结果格：
$$\text{Ok}(v) \sqsubseteq \text{Fail}(e) \sqsubseteq \text{Cancel}(\text{tid}, r) \sqsubseteq \text{Halt}(h)$$

| 格元素 | 语义类别 | 是否可被 `catch` 捕获 | `defer` 执行 | `on_err` 执行 | `compensate` 执行 | 并发汇合支配律（Join $\sqcup$） |
| :--- | :--- | :---: | :---: | :---: | :---: | :--- |
| **`Ok(v)`** | 正常域值返回 | 不适用 | 是（LIFO） | 否 | 否（帧并入父栈） | 单位元：$\text{Ok} \sqcup x = x$ |
| **`Fail(e)`** | 类型化业务/协议错误（`-> T ! E`） | **是**（`Fail -> Ok`） | 是（LIFO） | **是**（观测不吞错） | **是**（逆序 LIFO） | 低于 `Cancel` / `Halt` |
| **`Cancel(tid, r)`** | 结构化取消 / 超时 / 败者淘汰 | **否**（`E-REC-CATCH-HALT`） | 是（LIFO） | 否 | **是**（逆序 LIFO） | 支配 `Ok` 与 `Fail` |
| **`Halt(h)`** | 致命不可恢复中断（`AMBIGUOUS_HALT`、隔离违规、配额/不变量崩溃） | **绝不可捕获**（`E-REC-CATCH-HALT`） | 仅同步非阻塞最小清理 | 否 | **冻结**（交由运维/对账处理） | 吸收元：$\text{Halt} \sqcup x = \text{Halt}$ |

**八条恢复代数公理（Recovery Laws R1–R8）**：
- **R1（格支配律）**：`parallel` 汇合结果取各分支结果的上确界 $\bigsqcup_i o_i$；`Halt` 立即冻结作用域内所有未执行补偿栈。
- **R2（`catch` 严格封闭性）**：`catch` 仅作用于 `Fail(e)`，静态禁止拦截 `Cancel` 或 `Halt`（`E-REC-CATCH-HALT`）。
- **R3（重试幂等门槛）**：`Retry.*` 包装体的推断幂等阶必须满足 $\iota(e) \sqsubseteq_{\mathcal{I}} \text{Reconcilable}$（违规触发 `E-REC-RETRY-NON-IDEMPOTENT`）。
- **R4（对冲严格幂等门槛）**：`Hedge.after` 并发发出的推测请求体必须满足 $\iota(e) \sqsubseteq_{\mathcal{I}} \text{Idempotent}$，禁止包装 `Reconcilable`、`Db.tx` 或 `compensate`。
- **R5（补偿幂等与有界性）**：`compensate { undo }` 块本身必须满足 $\iota(\text{undo}) \sqsubseteq_{\mathcal{I}} \text{Reconcilable}$ 且受补偿预算约束（`E-REC-COMPENSATE-NON-IDEMPOTENT`、`E-REC-COMPENSATE-EXCEEDS-BUDGET`）。
- **R6（事务 `!CPS` 隔离律）**：`Db.tx` 内严禁注册 `compensate` 或嵌套 `Retry`/`timeout`（`E-REC-COMPENSATE-IN-TX`、`E-EFF-CPS-IN-NONCPS`）；正确嵌套顺序恒为 `Retry` 包裹 `Db.tx`，而非相反。
- **R7（逆序确定性回滚律）**：同一作用域内已提交步骤的 `CompensateFrame` 严格按源序逆序（LIFO）回滚；`parallel` 成功时按词法分支序合并补偿栈 $\Sigma_{\text{parent}} \mathbin{++} \Sigma_0 \mathbin{++} \cdots \mathbin{++} \Sigma_{k-1}$。
- **R8（歧义升级律）**：补偿重试耗尽或遇到 `OpaqueNonIdem` 外部状态不明时，严禁静默吞错或继续向后盲目回滚，必须确定性升级为 `Halt(AMBIGUOUS_HALT)` 并写入审计日志 `GFAUDIT1`。

**6×6 恢复原语合法嵌套矩阵（外层 $\backslash$ 内层）**：

| 外层 $\backslash$ 内层 | `Db.tx` | `Retry` | `Hedge` | `timeout` | `compensate` | `catch` |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| **`Db.tx`** | 扁平化（Savepoint） | **禁止** (`E-EFF-CPS-IN-NONCPS`) | **禁止** (`!CPS`) | **禁止** (`!CPS`) | **禁止** (`E-REC-COMPENSATE-IN-TX`) | 允许（仅 `Fail`） |
| **`Retry`** | **规范组合**（须带 `idempotency:`） | 允许（合并上限） | 允许（若 $\sqsubseteq$ `Idem`） | **规范组合**（单次超时） | 允许（按步骤注册） | 允许 |
| **`Hedge`** | **禁止**（`E-REC-RETRY-NON-IDEMPOTENT`） | 允许（若 $\sqsubseteq$ `Idem`） | 允许 | **规范组合** | **禁止**（不可推测补偿） | 允许 |
| **`timeout`** | 允许（外层总期限） | **规范组合**（总期限） | **规范组合** | 允许（取小值） | 允许（超时触发回滚） | 允许 |
| **`compensate`** | 允许（独立补偿事务） | 允许（受预算限制） | **禁止** | 允许 | 禁止自嵌套 | 允许（不可吞 `Halt`） |
| **`catch`** | 允许 | 允许 | 允许 | 允许 | 允许（恢复后不回滚） | 允许 |

### 1.4 五级幂等格（5-Level Idempotency Lattice）

Pass `P3.0`（`gift-check` 恢复与幂等检查器）为每个表达式与效应操作静态推断幂等阶 $\iota(e)$，构成五级全序格：
$$\text{Pure} \sqsubseteq_{\mathcal{I}} \text{ReadOnly} \sqsubseteq_{\mathcal{I}} \text{Idempotent} \sqsubseteq_{\mathcal{I}} \text{Reconcilable} \sqsubseteq_{\mathcal{I}} \text{OpaqueNonIdem}$$

| 幂等阶 | 定义与代表操作 | 允许 `Hedge` | 允许 `Retry` | 允许 `compensate` | `DISPATCHING` 崩溃恢复策略 |
| :--- | :--- | :---: | :---: | :---: | :--- |
| **L0 `Pure`** | Zone A 无副作用纯函数、`core_m0` 算子 | 是 | 是 | 是 | 直接重算 |
| **L1 `ReadOnly`** | 只读查询、`StaleView` 快照读取 | 是 | 是 | 是 | 直接重试 |
| **L2 `Idempotent`** | 携带确定性 `Idempotency-Key` 的 `IdempotentE2`、`with Db.tx(idempotency: k)` | **是** | **是** | **是** | 复用相同幂等键自动重试 |
| **L3 `Reconcilable`** | 无原生幂等键但提供 `reconcile(client_ref)` 查询端点的 `ReconcilableE2` | **否** | **是**（先探测后重试） | **是** | 先调用 `reconcile`；仅确认 `NotFound` 时重发 |
| **L4 `OpaqueNonIdem`** | 既无幂等键亦无对账查询的外部副作用（`OpaqueNonIdempotentE2`） | **否** | **否**（`E-REC-RETRY-NON-IDEMPOTENT`） | **否**（`E-REC-COMPENSATE-NON-IDEMPOTENT`） | Zone A 默认 At-Most-Once，直接进入 `AMBIGUOUS_HALT` |

顺序组合遵循上确界法则 $\iota(e_1; e_2) = \iota(e_1) \sqcup_{\mathcal{I}} \iota(e_2)$；持久化上下文中遗漏 `Db.tx(idempotency: ...)` 时触发编译器告警 `W-IDEMP-MISSING`。

### 1.5 位精确种子化确定性仿真测试（Bit-Exact Seeded DST）

`spec simulate "..." with Chaos { ... }` 将未修改的生产业务代码（`design` 状态机、`PersistedCps<S>` 工作流、`Db.tx` 与 `E2.Outbox`）运行在单线程确定性仿真核 `SimRuntime` 之上，确保跨架构、跨操作系统给定相同 64 位根种子 `seed: u64` 产生**位精确一致**的执行轨迹与状态哈希（`Gift17.dst_seed_determinism`、`dst_seed_determinism_fields`、`pickNext_deterministic`）。

| 仿真子系统 | 生产运行时 (`rt-prod`) | 仿真运行时 (`rt-sim`) | 位精确确定性机制 |
| :--- | :--- | :--- | :--- |
| **`SimRuntime`** | 多线程工作窃取 / Tokio | 单线程优先队列 `EventPQ` | 键为四元组 `(virtual_time_ns, priority, node_id, seq_no)`；固定词法轮询序 `(0, 1, ..., k-1)`，彻底禁用随机分支选择；`ChaCha8Rng` 按 `(node_id, fault_kind)` 层次派生子流 |
| **`SimClock`** | `CLOCK_MONOTONIC` / 系统 UTC | 虚拟 `MonoTime` + `WallTime` | 仅在 `EventPQ` 出队时单调推进（`Gift17.dstStep_vtime_strict_mono`、`vtime_trace_monotone`、`seqNo_monotone`）；支持独立节点 `WallTime` 偏移/回拨以测试租约过期与夏令时 |
| **`SimNet`** | TCP / QUIC / `reqwest` | 虚拟消息通道矩阵 | 精确注入非对称分区（`partition`）、丢包（`drop_rate`）、乱序、重复投递（`duplicate_rate`）、网络抖动及 **`commit_ack_drop`**（服务端提交成功但响应包丢失） |
| **`SimDb`** | PostgreSQL (`sqlx`) | 同步 `MemDb` + `SimFs` (`MemWal`) | 强制相同的 `ORDER BY entity_id ASC FOR UPDATE`、`REPEATABLE READ` 与 `Tenant` RLS；显式建模易失 `DirtyPageCache` 与持久 `DurableDiskImage`，支持 `fsync` 前乱序部分刷盘与 `SIGKILL` 瞬间清空脏页缓存 |
| **`SimLlm`** | 外部模型网关 / MCP | `GFTREC01` 录制回放 + 注入模糊器 | 基于 `GFTREC01` 确定性回放模型响应（零网络抖动），并对 Zone A `TaintGate` 空气闸注入对抗性提示词与畸形 `Untrusted<AgentProposal>` 载荷 |

**事件优先级全序、八算子 `Chaos` 故障代数与缩减引擎**：
- **优先级全序与超时公平律（`TF-1`）**：`EventPQ` 锁定五级严格优先级 `P_CANCEL(0) < P_COMPLETION(1) < P_TIMER(2) < P_SPAWN(3) < P_POOL_WAKE(4)`。`Gift17.dst_cancel_highest_priority` 保证取消事件最高优先；`Gift17.dst_completion_beats_timer` 保证在精确截止时刻 $t = t_0 + d$ 时，任务完成确定性地胜过超时。
- **八算子 `Chaos` 故障代数**：(1) 网络分区 `Chaos.partition(nodes, dur)`；(2) 丢包/乱序/重发 `drop_rate` / `duplicate_rate` / `jitter`；(3) 数据库提交确认丢失 `db_commit_ack_drop_rate`（`MemDb` 已提交却返回 `DbErr.ConnectionLost`）；(4) 任意步 `SIGKILL` / `Halt` 注入 `halt_probability` 与进程冻结 `pause_node`；(5) 虚拟时钟漂移与墙钟跳变 `clock_skew_max` / `jump_wall_clock`；(6) 发件箱与 CPS 唤醒抖动 `outbox_delay` / `cps_resume_jitter`；(7) 对抗性 `Untrusted<T>` 与 `SimLlm` 提示词注入 `fuzz_untrusted`；(8) 磁盘满/I/O 错误与锁竞争 `disk_full_rate` / `lock_contention_delay`。
- **持续安全检验、静默期活性与 `ddmin_dst`**：每执行单步 `EventPQ` 调度后即时验证全部活跃 `spec` 安全律（`must` / `forbid` / `conserves` / `unique`）；故障愈合（`Chaos.heal_all()`）并排空队列进入静默期（Quiescence）后验证 `eventually ... within Duration` 活性律。所有跃迁按 RFC 8949 `GFCBOR1` 折叠为 `BLAKE3` `CausalHash` 写入 `GFTREC01` 供 `gift replay` 时光倒流；一旦触发反例，自动运行 `ddmin_dst` 缩减出 1-minimal 故障序列。

---

## 2. 持久化执行（`PersistedCps`）与事务型工作流

Zone B (`effect Durable`) 的长周期工作流通过编译器 `P4` Pass 降级为无堆递归的扁平状态机 `PersistedCps<S>`（配合 Tarjan SCC 仅对互递归环插入 `Box`），将执行上下文持久化为自包含的 `GSP2` 帧，从而在任意节点崩溃、重启或滚动升级后保持精确语义等价。

### 2.1 `PersistedCps<S>` 状态帧与 `GSP2` 线格式

- **版本化持久化信封**：每个检查点严格携带元信息：
  `PersistedCps<S> { epoch: u64, schema_hash: [u8; 32], fence_token: u64, payload: S }`
  状态枚举采用显式命名标签编码（`v_state` / `data`），严禁依赖位置整数判别式，确保跨版本抗错位。
- **`GSP2` 二进制帧冻结布局（Class 1 不可变线契约）**：

```text
+-----------------------------------------------------------------------------+
| Region 1: CpsTenantHeader (精确 160 字节, 大端序 / 零填充漂移)               |
|  [0x00..0x04] magic = "GSP2" | [0x04] version = 2 | [0x05] flags            |
|               flags bit 3 (0x08) = HAS_CONC_SCOPE_LEDGER; bits 4..7 = 0     |
|  [0x06..0x08] reserved_u16 = 0                                              |
|  [0x08..0x18] tenant_id[16]  | [0x18..0x28] workflow_id[16]                 |
|  [0x28..0x30] epoch: u64     | [0x30..0x38] fence_token: u64                |
|  [0x38..0x58] schema_hash[32] (GFI1 SchemaCompatHash)                       |
|  [0x58..0x78] tenant_mac[32] = BLAKE3-KEYED("GIFT:CPS:MAC:V1\0" || hdr||r2) |
|  [0x78..0x9C] payload_len: u32, region2_crc32c: u32, reserved[28] = 0       |
|  [0x9C..0xA0] header_crc32c: u32                                            |
+-----------------------------------------------------------------------------+
| Region 2: GFCBOR1 确定性载荷映射 (顶层整数键)                                |
|  0 => v_state (命名状态标签) | 1 => data (挂起局部变量与已提交步骤结果)       |
|  2 => comp_stack (CompensateFrame 列表)                                      |
|  6 => active_scope_ref (仅当 flags & 0x08 != 0 存在, 指向 gift_cps_scopes)   |
+-----------------------------------------------------------------------------+
```

- **保留位严格校验与跨挂起点状态衰减（`TS-CPS-1..3`）**：若 `flags` 保留位非零则立即拒绝加载（`E-RT-GSP2-RESERVED-FLAGS`）；任何持久化实体类型状态 `D<S>` 跨越 `PersistedCps` 挂起点后自动衰减为 `StaleView<D<S>>`（直接读写触发 `E-STATE-STALE-ACROSS-YIELD`），必须重新进入 `with Db.tx(...)` 并经由 `(state_tag, version)` 乐观锁验证（`D.reenter<S>`）方可恢复强类型状态见证。

### 2.2 WAL 检查点与任意步崩溃弱双模拟（`Gift05`）

在 `Gift05` 形式化语义中，持久化节点状态建模为 `DurableState { wal: List StepRecord, db: List DbEntry, outbox: List OutboxEntry, ram: RamFrame }`，其中 `wal`、`db`、`outbox` 位于非易失存储，`ram` 为易失执行栈帧。

- **WAL 同步不变量（`RamSynced`）**：定义 `RamSynced s := (s.ram = replayWal s.wal)`，其中 `replayWal` 从 `initRam` 顺序折叠 `wal` 中的全部 `StepRecord`（`replayWal_nil`、`replayWal_append_singleton`）。
- **崩溃与恢复算子**：
  - `crash s` 瞬时抹除 `s.ram`（重置为 `initRam`），保持 `(wal, db, outbox)` 不变。
  - `recover s` 扫描持久化 `s.wal` 执行 `replayWal s.wal` 重建 `ram`，由 `Gift05.ramSynced_recover` 保证恢复后恒满足 `RamSynced (recover s)`。
  - `Gift05.recover_after_crash_exact`：若崩溃前满足 `RamSynced s`，则 `recover (crash s) = s` 逐字段完全还原。
- **理想执行与故障执行的弱双模拟（Weak Bisimulation）**：
  - 定义可观测投影 `observable s := { wal := s.wal, db := s.db, outbox := s.outbox }`，崩溃与恢复对外部观测均为静默 $\tau$-迁移（`observable_crash`、`observable_recover`）。
  - 定义弱双模拟关系 `CrashEquiv sf si := observable sf = observable si ∧ RamSynced si`（`sf` 为可遭遇任意次数 `SIGKILL` 崩溃、恢复与重复步骤提交的故障轨迹状态 `FaultyTrace`，`si` 为无崩溃理想轨迹状态 `IdealTrace`）。
  - `Gift05.weak_bisim_forward`、`weak_bisim_backward`、`weak_bisim_trace` 与主定理 **`Gift05.crash_recovery_bisimulation`** 证明：对于任意包含无限多任意位置崩溃、恢复与重复重试的故障执行路径 `FaultyTrace initState sf`，必然存在一条无崩溃理想路径 `IdealTrace initState si`，使得 `observable sf = observable si` 且 `recover sf = si`。

### 2.3 幂等步骤重放与防“免费套利”墓碑状态机

1. **原子步骤提交与重放幂等（`Gift05`）**：
   - `atomicCommit s step` 首先检验 `stepCommitted s.wal step.id`；若已提交则执行无操作（`Gift05.atomicCommit_noop_of_committed`），否则在单一 ACID 事务中原子追加 `wal`、`db` 与 `outbox` 并同步更新 `ram`（`ramSynced_atomicCommit`）。
   - `Gift05.idempotent_replay`、`idempotent_replay_after_commit` 与 `idempotent_replay_after_crash_recover` 共同证明：无论在同一进程内重放还是在任意次 `crash -> recover` 后重放，同一 `StepId` 永不产生二次状态变更或重复外发事件。
2. **确定性键派生与截止时间持久化**：
   - 并发作用域标识 `scope_id`、分支前向步骤幂等键 `k_branch_step` 及补偿幂等键 `k_comp` 均由 `BLAKE3` 域分离哈希确定性计算：
     - `k_branch_step = BLAKE3("GIFT:CPS:STEP:KEY:V1\0" || workflow_id[16] || scope_id[32] || le16(branch_idx) || le32(step_seq))`
     - `k_comp = BLAKE3("GIFT:CPS:COMP:KEY:V1\0" || workflow_id[16] || scope_id[32] || le16(branch_idx) || le32(comp_step))`
   - 若节点在插入 `gift_cps_scopes` 后、更新父 `GSP2` 检查点前崩溃，重启后重算出的 `scope_id` 完全一致，经由 `INSERT ... ON CONFLICT DO NOTHING` 无缝挂载既有分支账本。
   - `timeout(d)` 编译为索引为 $k = \text{num\_value\_branches}$ 的虚拟分支，其绝对唤醒时刻 `deadline_at = scope_created_at + d` 在作用域创建时持久化，崩溃重启后绝不以当前 `now()` 重算，避免无限续期。
3. **`gift_idempotency` 四态生命周期与防重放墓碑（`IDEMP-1..3`）**：
   - 业务事务 `with Db.tx(idempotency: k)` 在 `gift_idempotency` 表维护四态：`CommittedOk`、`CommittedFail`、`Compensated`、`Halted`。
   - 当 Saga 补偿撤销某笔已提交事务时，补偿事务在同一 `Db.tx` 内使用派生键 `k_comp` 将原幂等记录原子翻转 **`CommittedOk -> Compensated`**。此后即使过期客户端重放原请求 `k`，系统识别墓碑态 `Compensated` 而直接拒绝二次扣款/放款，彻底封闭“补偿后重放原幂等键”的免费套利漏洞（Free-Money Exploit）。

### 2.4 `E2` 事务型收件箱+发件箱原子性（Transactional Inbox + Outbox）

Gift 严禁双写（Dual-Write）与分布式 2PC/XA，全部跨服务事件与外部效应通过对称的事务型发件箱（Producer）与收件箱（Consumer）实现精确一次语义（Effectively-Once）：

- **锁步原子不变量（`Gift05`）**：
  - 定义 `OutboxDbLockstep s := (s.outbox.map (·.ev) = s.db.map (·.ev))` 与 `OutboxAtomicInvariant s`（数据库提交记录与发件箱事件一一对应且无幽灵事件/漏发事件）。
  - `Gift05.outboxDbLockstep_atomicCommit`、`outboxDbLockstep_reachable` 与 **`Gift05.outbox_atomic_invariant`** 证明：在任意故障轨迹下，发件箱与领域数据库严格保持原子锁步，永不出现“库已提交而消息丢失”或“消息已发出而库回滚”。

| 持久化系统表 | 唯一主键 / 冲突约束 | 状态迁移与围栏契约 | 清理与容量治理 |
| :--- | :--- | :--- | :--- |
| **`event_outbox`** | `UNIQUE (tenant_id, aggregate_id, seq)` | `PENDING -> DISPATCHING(fence_token) -> ACKED \| CANCELLED \| AMBIGUOUS_HALT` | `ACKED` 行按时间分区归档或 `DROP PARTITION` |
| **`event_inbox`** | `UNIQUE (tenant_id, consumer_group, event_id)` | `ON CONFLICT DO NOTHING RETURNING event_id`；正常记 `APPLIED`，毒丸记 `DLQ` | 按 `received_at` 日/周分区，$O(1)$ `DROP PARTITION`（保留 $\ge 2\times$ 主题保留期） |
| **`gift_idempotency`** | `UNIQUE (tenant_id, idempotency_key)` | `CommittedOk -> Compensated`（补偿同事务原子墓碑）；`CommittedFail` / `Halted` 终态锁定 | 业务保留窗口内不可物理删除 |

- **三阶段发件箱与预发送围栏（Pre-Send `DISPATCHING` Fence）**：
  1. **单事务入队**：领域表变更与 `event_outbox` 行（状态 `PENDING`）在同一 `Db.tx` 中原子提交。
  2. **发送前持牌占位**：中继器在触碰任何网络套接字之前，必须先经由单调递增存储围栏令牌 `fence_token` 将行原子更新并持久化为 `DISPATCHING(fence_token)`，按聚合 `seq` 严格升序投递。
  3. **围栏 CAS 确认**：外部确认后仅执行 `WHERE id = $1 AND fence_token = $2` 原子转为 `ACKED`；若中继器在 `DISPATCHING` 态崩溃，恢复流程依据五级幂等格分类处置（`IdempotentE2` 自动以原键重试；`ReconcilableE2` 先调 `reconcile` 确认未落地再重试；`OpaqueNonIdempotentE2` 立即转入 `AMBIGUOUS_HALT`）。
- **规范线信封与对称收件箱去重（`std.events`）**：
  - 确定性事件标识：`event_id = BLAKE3("GFEVT1" || tenant_id || topic || aggregate_id || le_u64(seq))`，分区键 `partition_key = BLAKE3(tenant_id || aggregate_id)`，封装于 CloudEvents 1.0 + `GFCBOR1` 头部（含 `X-Gift-Schema-FP`、`X-Gift-Epoch`、`X-Gift-Tenant-Id`）。大载荷自动启用 Claim-Check 卸载至内容寻址存储 `GFCAS1`（`> 4 KiB` / `> 256 KiB` SQS）或分块流 `GFCAS2`（`> 16 MiB`）。
  - 消费端在单一 `Db.tx` 内先执行 `INSERT INTO event_inbox ... ON CONFLICT DO NOTHING RETURNING event_id`：返回 0 行即重复消息，直接确认 Broker 位点且不触发 `core_m0::step()`；返回 1 行则锁定聚合执行状态跃迁并写入下游 `event_outbox`，提交事务后再推进 Broker 位点。

### 2.5 逆序 Saga 补偿与并发分支回滚（`Gift05`）

- **代数逆元与逆序恢复定理（`Gift05`）**：
  - 每个持久化步骤抽象为 `SagaStep α { forward: α → α, compensate: α → α, inv: ∀ s, compensate (forward s) = s }`。
  - `runForward` 按正向列表顺序折叠，`runCompensations` 按严格逆序（LIFO）折叠。
  - `Gift05.runCompensations_runForward`、`saga_compensation_restores_state` 与 `saga_indexed_compensation_restores_state` 证明：无论工作流在第 $k$ 步因业务失败还是取消中止，对已提交前缀 `saga.take k` 执行逆序补偿必然将系统精确还原至初始一致性状态 $s_0$。
- **并发作用域账本状态机与持久化补偿栈**：
  - 每个持久化并发分支在 `gift_cps_branches` 中严格沿 `Running -> Committed | Failed | Cancelling -> Cancelled | Compensating -> Compensated | Halted` 单向演进；已提交步骤向本分支补偿栈 $\Sigma_i$ 压入自包含帧 `CompensateFrame { epoch, action_id, args_bytes }`，跨版本升迁后仍通过保留的 L4 `CompensateRegistry` 精确执行。
  - **`parallel` 兄弟失败与崩溃重启**：若 `branch_a` 已 `Committed` 而 `branch_b` 返回 `Fail`，作用域切换为 `Compensating`，对所有已提交分支（先内层嵌套作用域、后外层前驱步骤）严格逆序 LIFO 在独立 `Db.tx` 中执行补偿并翻转墓碑；即使在补偿中途 `SIGKILL`，重启后仍以同一 `k_comp` 幂等重放。
  - **`race` 胜者提交前崩溃与败者在途请求对账**：胜者确立依赖单次原子 CAS `scope_winner = w`，作用域随之进入 `DrainingLosers`：所有败者 `PENDING` 发件箱行原子标为 `CANCELLED`；所有败者 `DISPATCHING` 行强制先围栏对账，若确认外部请求已落地则自动执行败者 `compensate` 栈，直至全部败者 $j \neq w$ 达至 `{Cancelled, Compensated}` 方才将胜者结果交付父续体；若任一分支触及 `Halt`，立即按 Law R8 冻结全部剩余补偿。

---

## 3. 分布式一致性、协调与共识

Gift v1.0 依据 CAP 与 FLP 不可能性边界（宪法 Law 11），将分布式操作显式划分为**无协调单调区（CALM / Escrow / CRDT）**与**显式协调共识区（MPST / 规范锁序 / 围栏令牌 / Raft & BFT Quorum）**，避免隐式全局锁或伪强一致承诺。

### 3.1 CALM 单调性与并半格收敛（`Gift06`）

依据 CALM 定理（Consistency As Logical Monotonicity），当且仅当分布式程序是逻辑单调的，它才可以在无全局协调的异步网络中实现最终一致性。

- **并半格代数结构（`Gift06.JoinSemilattice`）**：
  - 状态域 $\alpha$ 装备满足结合律（`join_assoc`）、交换律（`join_comm`）与幂等律（`join_idem`）的二元并算子 $\sqcup$（ACI），诱导出偏序 $a \le b \iff a \sqcup b = b$（`join_le_refl`、`join_le_antisymm`、`join_le_trans`、`join_lub`）。
  - 标准库 `std.calm` 提供预证的封闭 ACI 组合子（`Max`、`Min`、`SetUnion`、`MapUnion`、`Product`、带逻辑时钟的 `Lww`），自定义类型需经 L1 SMT 证明 ACI 或通过强制 DST 性质检验。
- **乱序、重复与重放收敛定理（`Gift06`）**：
  - 对任意消息流累积算子 `mergeAll init msgs`，`Gift06` 机检证明：
    - `calm_convergence_same_set`：只要两个副本收到的消息集合相同，无论顺序与重复次数如何，合并终态必然严格相等。
    - `calm_perm_convergence`、`calm_duplicate_convergence`、`calm_replay_convergence`：对消息任意置换（`ListPerm`）、局部重复或全量重放，并半格状态严格不变。
- **CAP 显式有界屏障 `stream.seal(...)`**：
  - 凡涉及非单调读取（`negate`、`exact_count`、`threshold_below`）必须在流上插入显式有界屏障，返回 `Result<Sealed<T, Precision>, SealTimeout<T>>`：
    - `SealMode::Quorum(quorum, deadline) -> Sealed<T, GlobalExact>`：**CP 语义**，分区超时即闭环失败并返回携带单调下界快照的 `SealTimeout::Partitioned { partial_lattice_snapshot }`，为 Zone A 非单调 `must` 与 `E2` 强制要求。
    - `SealMode::Watermark(epoch, grace_deadline, late_policy) -> Sealed<T, WindowedApprox>`：**AP / 有界陈旧语义**，仅限 Zone B/C 使用。
  - **单调 `E2` 逃生通道**：仅当 L1 静态证明谓词 `pred` 为单调且目标副作用为 `IdempotentE2` 时，允许在开放单调流 `Stream<T, Monotone>` 上免 `seal` 调用 `stream.on_monotone_threshold(pred, idempotent_e2)`。

### 3.2 托管配额（Escrow Reservations）与 PN-Counter CRDT 无协调安全（`Gift29`）

对于库存扣减、账户余额非负等带数值下界不变量（`GlobalNonNeg`）的分布式聚合，传统方案必须跨区域走强一致锁。Gift 通过 `EscrowQuota` 将全局配额切分为副本本地独占权限，在零跨节点协调下严格守恒全局非负性。

- **托管状态与局部不变量（`Gift29`）**：
  - `EscrowState { rights: List Nat, spent: List Nat }`，其中副本 $r$ 的本地可用余额为 $\text{localAvail}(s, r) = \text{rights}[r] - \text{spent}[r]$，全局净余额为 $\text{globalBalance}(s) = \sum_r \text{rights}[r] - \sum_r \text{spent}[r]$。
  - 局部不变量 $\text{EscrowInv}(s) \triangleq (|\text{rights}| = |\text{spent}|) \land (\forall r,\ \text{spent}[r] \le \text{rights}[r])$。
  - `Gift29.escrow_inv_implies_global_nonneg`：局部不变量蕴含全局非负 $\sum_r \text{spent}[r] \le \sum_r \text{rights}[r]$（`globalBalance s ≥ 0`）。
- **零协调本地操作与权属划转（`Gift29`）**：
  - `localSpend s r amt`：当且仅当 $\text{amt} \le \text{localAvail}(s, r)$ 时本地更新 $\text{spent}[r] \mathrel{+}= \text{amt}$，零网络往返（`escrow_local_spend_preserves_nonneg`）。
  - `localDeposit s r amt`：本地更新 $\text{rights}[r] \mathrel{+}= \text{amt}$，恒保非负（`escrow_local_deposit_preserves_nonneg`）。
  - `transferRight s r₁ r₂ amt`：当 $\text{amt} \le \text{localAvail}(s, r_1)$ 时令 $\text{rights}[r_1] \mathrel{-}= \text{amt},\ \text{rights}[r_2] \mathrel{+}= \text{amt}$，严格守恒总权属 `totalRights`（`escrow_transfer_preserves_total_rights`）。
  - **`Gift29.escrow_trace_zero_coord_safety`**：从任意合法初始分配出发，任意长度的本地扣减、存入与权属划转混合操作序列均永久保持 `EscrowInv` 与 `GlobalNonNeg`。
- **与 G-Counter / PN-Counter CRDT 融合（`Gift29`）**：
  - `GCounter = Nat → Nat`（逐分量取 $\max$ 合并，`gcounter_merge_comm`/`assoc`/`idem`/`lub`）与 `PNCounter { pos: GCounter, neg: GCounter }` 构成标准状态型 CRDT（`pncounter_merge_comm`/`assoc`/`idem`），净值定义为 $\text{value}(n, \text{pn}) = \sum_{r<n} \text{pos}(r) - \sum_{r<n} \text{neg}(r)$。
  - 当各副本仅在满足 $\text{neg}(r) \le \text{pos}(r)$ 的托管许可内自增 $\text{neg}(r)$ 时，`Gift29.escrow_crdt_merge_preserves_nonneg` 与 **`Gift29.pncounter_escrow_merge_nonneg`** 证明：任意异步反熵合并 `PNCounter.merge a b` 均严格保持全局净值非负，无需任何分布式共识。

### 3.3 多方会话类型（MPST）对偶进展与定时仿射通道（`Gift06`）

分布式协议交互由会话类型 `SessionTy T` 静态刻画，保证通信双方零协议错配、零消息遗漏与零协议级死锁：

- **对偶代数与协议安全（`Gift06`）**：
  - `SessionTy T ::= end | send T (SessionTy T) | recv T (SessionTy T) | offer (SessionTy T) (SessionTy T) | select (SessionTy T) (SessionTy T)`。
  - 对偶函数 `dual` 互换 `send`/`recv` 与 `offer`/`select`，满足严格对合律 `Gift06.dual_involutive : dual (dual s) = s` 与对称性 `isDual_symm`。
  - **`Gift06.dual_session_preservation`**：任意合法单步通信 `SessionStep (s₁, s₂) (s₁', s₂')` 均保持后续协议对偶 `IsDual s₁' s₂'`。
  - **`Gift06.dual_session_progress`**：只要 `IsDual s₁ s₂`，则要么双方同时终止（`BothTerminated`），要么必然存在至少一步可推进通信，永不出现协议卡死。
  - **`Gift06.dual_session_termination`**：任意有限对偶会话在有限步内必然归约至 `(end, end)`。
- **定时仿射通道与 Saga 接缝**：
  - `Chan<S>` 在编译期为 L1 线性义务（正常路径必须消耗至 `End` 或显式 `abort(reason)`），在展开/取消路径为仿射安全（`R-Affine-Drop`）。
  - 每次分布式 `Recv`/`Branch` 均强制绑定截止期限 `D`，降级为 `Result<(Msg, Chan<Cont>), SessionAbort>`，防止对端宕机导致无限挂起。
  - 当 `S != End` 时，`Chan::drop` 严禁执行任何异步 I/O，而是同步非阻塞入队取消信号 `CancelSignal`（如 QUIC `RESET_STREAM`），通知所有 $k$ 个参与角色无死锁退出；会话内触发的 `E2` 副作用必须在 `send`/`recv` 边界之前注册 `compensate` 帧，`SessionAbort` 由外层 `Durable` 作用域触发逆序 Saga 补偿，绝不在 `Drop` 内执行异步回滚。

### 3.4 规范锁序无死锁（Canonical Lock-Ordering Deadlock Freedom，`Gift06`）

多实体更新（如多账户转账与分片批处理 `step_slice`）通过编译器与运行期联合强制**全序规范加锁**彻底消除循环等待：

- **等待图严格递增不变量**：在 `Gift06` 中，等待图 `WaitGraph` 若满足 `CanonicalOrdered G := ∀ l₁ l₂, G.edge l₁ l₂ → l₁ < l₂`，则任意多跳等待路径均严格递增（`Gift06.waitPath_strict_lt : WaitPath G l₁ l₂ → l₁ < l₂`）。
- **无环无死锁主定理**：
  - **`Gift06.canonical_lock_deadlock_freedom`**：`¬ WaitPath G l l`，等待图严格无自环与任意长度环路（同时具备非对称性 `canonical_lock_waitPath_asymmetric`）。
  - **`Gift06.thread_system_deadlock_freedom`**：若线程锁系统 `ThreadLockSystem` 遵循 `CanonicalDiscipline`（线程持有锁 `l₁` 时仅可申请满足 `l₁ < l₂` 的锁 `l₂`），则系统全局无死锁。
- **工程落地**：`step_slice` 在进入 `Db.tx` 之前对所有目标实体键去重并强制按主键字典序升序排序，生成确定性 SQL `ORDER BY entity_id ASC FOR UPDATE`；`SimDb` 以完全一致的加锁序校验并发事务。

### 3.5 纪元围栏令牌（Epoch Fencing Tokens，`Gift06`）

在异步网络与 GC/进程冻结（`pause_node`）场景下，仅靠租约超时无法防止“僵尸主节点（Zombie Leader）”在恢复后向存储写入过期数据。Gift 在存储层与 `E2` 发件箱层统一强制单调围栏令牌：

- **围栏存储模型（`Gift06`）**：`FencedStorage Val { maxEpoch: Epoch, data: Val }` 处理写请求 `WriteReq Val { epoch: Epoch, val: Val }` 的语义为：当且仅当 `w.epoch ≥ s.maxEpoch` 时接受写入并更新 `maxEpoch := w.epoch`（`applyWrite_accept`），否则拒绝写入且保持原数据丝毫不改（`applyWrite_reject`）。
- **安全与单调性定理**：
  - `Gift06.fence_monotonic_step` 与 `fence_monotonic_trace`：存储水位 `maxEpoch` 跨任意写序列单调不减。
  - **`Gift06.epoch_fencing_token_safety`** 与 **`stale_leader_cannot_overwrite_data`**：一旦新任主节点以更高纪元 $e_2 > e_1$ 写入成功，此后任何持有旧令牌 $e_1$ 的僵尸主节点请求（即便中间穿插任意其他合法写入）均被存储层确定性拒绝，绝不覆盖新主节点数据。

### 3.6 法定人数交集、CAP 边界与 Raft / BFT $3f+1$ 共识（`Gift30`、`Gift42`）

Gift v1.0 的 Class A 存储抽象底层支持可插拔的 Class B 共识引擎（单区域 PostgreSQL+Patroni/Raft、Multi-Raft、VSR 及拜占庭容错集群），其安全边界由 `Gift30` 与 `Gift42` 机检锁定：

1. **多数派法定人数交集与 Raft 安全（`Gift30`）**：
   - 定义多数派法定人数 `Quorum Q := Q.Nodup ∧ 2 * Q.length > N`。
   - **`Gift30.quorum_intersection`**：由鸽巢原理（`nodup_fin_length_le`），任意两个多数派 $Q_1, Q_2$ 必然存在至少一个公共诚实节点 $v \in Q_1 \cap Q_2$。
   - **选举安全（`Gift30.raft_election_safety`）**：因每个节点在单一任期 `Term` 至多投出一票（`VoteRecord`），同一任期内至多只能产生一名当选 Leader（`WonElection votes c₁ t ∧ WonElection votes c₂ t → c₁ = c₂`）。
   - **日志匹配（`Gift30.raft_reachable_safety`）**：通过 `ValidAppendEntries` 与 `PrevLogMatches` 前置校验，`log_matching_preserved_append` 与 `log_matching_preserved_leader_append` 保证任意可达集群状态 `RaftReachable s` 均满足全局 `ClusterLogMatching`——若两个节点的日志在索引 $i$ 处具有相同任期，则其在 $[0, i]$ 区间内的全部前缀条目逐一完全相同。
2. **Gilbert-Lynch CAP 不可能性证明（`Gift42`）**：
   - 在两分区节点模型 `CapNode ::= A | B` 下，`Gift42.partition_indistinguishability` 证明分区期间节点 A 的写操作对节点 B 完全不可观测（`execE1_eq_execE0_at_nodeB`）。
   - **`Gift42.cap_theorem_impossibility`**：任何异步分区容错寄存器协议不可能同时满足 `Available`（每次读写均返回响应）与 `Linearizable`（线性一致性）；Gift 由此强制区分 `cpProtocol`（`cpProtocol_linearizable`）与 `apProtocol`（`apProtocol_available`），对应 `SealMode::Quorum` 与 `SealMode::Watermark`。
3. **拜占庭容错 $N \ge 3f+1$ 紧界与安全活性（`Gift42`）**：
   - 在至多 $f$ 个拜占庭故障节点的 $N$ 节点集群中，定义 BFT 法定人数 `BftQuorum f Q := Q.Nodup ∧ Q.length ≥ N - f`。
   - **诚实交集定理（`Gift42.bft_quorum_intersection_size`、`bft_quorum_honest_intersection`）**：当 $N \ge 3f + 1$ 时，任意两个 BFT 法定人数 $Q_1, Q_2$ 的交集大小满足 $|Q_1 \cap Q_2| \ge N - 2f \ge f + 1$，从而必然包含至少一个诚实节点。
   - **安全性与活性**：结合诚实节点单一视图单签名律（`HonestSingleSign`），**`Gift42.bft_safety_no_conflicting_commits`** 证明同一视图 `View` 内绝不可能对两个冲突值同时形成合法法定人数证书（`HasBftQuorumCert`）；**`Gift42.bft_liveness_honest_quorum_exists`** 证明即便全部 $f$ 个拜占庭节点沉默，剩余至少 $N - f$ 个诚实节点仍构成法定人数以维持活性。
   - **紧界反例（`Gift42.bft_3f_tightness_counterexample`）**：当 $N = 3, f = 1$（即 $N = 3f$）时，存在两个规模为 $N - f = 2$ 的法定人数 $\{0, 2\}$ 与 $\{1, 2\}$，其唯一交集为拜占庭节点 `2`，可双向 equivocate 导致双花提交，证明 $3f+1$ 为不可削弱的下界。

| 共识/复制模型 | 故障模型 | 最小集群规模 | 法定人数规模 | 核心安全不变量 | 对应 Gift 场景 |
| :--- | :--- | :---: | :---: | :--- | :--- |
| **Raft / VSR / Multi-Raft** | 崩溃容错 (CFT) | $2f + 1$ | $\ge f + 1$ | 单任期唯一主 + `ClusterLogMatching` (`Gift30`) | `std.db` / `PersistedCps` 强一致存储 |
| **BFT (HotStuff / PBFT)** | 拜占庭容错 (BFT) | $3f + 1$ | $\ge 2f + 1$ | 单视图无冲突 QC + 诚实节点交集 (`Gift42`) | 跨信任域清算与多机构审计账本 |
| **CALM / Escrow / CRDT** | 异步无协调 (AP) | 任意 $N$ | $1$（本地） | ACI 并半格收敛 / `GlobalNonNeg` (`Gift06`, `Gift29`) | 全球多活配额、计数与单调流聚合 |

### 3.7 Lamport 时钟与向量时钟因果同构（`Gift43`）

在无全局物理同步时钟的分布式系统中，`Gift43` 严格刻画事件图 `EventGraph N E` 上的先行发生关系 `HappensBefore`（$\to$）与并发关系 `Concurrent`（$\parallel$）：

- **Lamport 逻辑时钟（`LC = Nat`）**：本地自增 `lcTick c = c + 1`，消息接收合并 `lcMerge c₁ c₂ = max c₁ c₂ + 1`。**`Gift43.lamport_clock_condition`** 证明弱时钟条件：$e_1 \to e_2 \implies L(e_1) < L(e_2)$，并由此推出因果关系严格反自反无环（`happensBefore_irrefl_of_lamport`）；但反向不成立（无法区分因果与并发）。
- **向量时钟（`VC N = Fin N → Nat`）**：
  - 装备逐分量偏序 `vcLe`、严格偏序 `vcLt`、并半格合并 `vcJoin`（满足 `vcJoin_comm`/`assoc`/`idem`/`lub`）、本地递进 `vcTick p v` 与接收合并 `vcRecv p local msg = vcTick p (vcJoin local msg)`（满足 `vcRecv_gt_local` 与 `vcRecv_gt_msg`）。
  - **可靠性与并发检测**：`Gift43.vector_clock_soundness`（$e_1 \to e_2 \implies V(e_1) < V(e_2)$）与 `vector_clock_concurrent_detection`（$V(e_1) \parallel V(e_2) \implies e_1 \parallel e_2$）。
  - **Mattern-Fidge 精确同构主定理**：对于规范向量时钟赋值 `CanonicalVectorClock G`，`Gift43.mattern_fidge_coord_test`（单分量坐标检验 $V(e_1)[\text{proc}(e_1)] \le V(e_2)[\text{proc}(e_1)]$）、`mattern_fidge_completeness`、**`Gift43.mattern_fidge_isomorphism`**（$e_1 \to e_2 \iff V(e_1) < V(e_2)$）与 **`Gift43.mattern_fidge_concurrency_iff`**（$e_1 \parallel e_2 \iff V(e_1) \parallel V(e_2)$）证明向量时钟精确刻画分布式因果偏序。
  - **自然投影**：向量时钟分量和 `vcSum v` 严格单调（`vcSum_strict_mono`），构成合法的 Lamport 时钟（`lamportOfVectorClock`）。

---

## 4. 在线演进、流式背压、时区调度与分片账本分析

生产级有状态后端必须支持 7×24 零停机滚动升级、海量数据增量物化视图、严格有界内存背压、跨夏令时精确调度与全局账本守恒。

### 4.1 双向 `@schema_lens` 与 N-1 / N+1 零停机滚动升级（`Gift33`）

在灰度发布与滚动升级期间，旧版本节点（Epoch $N$ / `SchemaV1`）与新版本节点（Epoch $N+1$ / `SchemaV2`）并发读写同一数据库表与消息队列。Gift 使用双向透镜（Bidirectional Lens）与三阶段 DDL 保证零停机且零新字段丢失。

- **良态双向透镜公理（`Gift33.VeryWellBehaved`）**：
  - 透镜 `Lens S V { get: S → V, put: S → V → S }` 必须同时满足三条 Put-Get 律：
    - `GetPut`：$\forall s,\ \text{put}\ s\ (\text{get}\ s) = s$（读后原样写回无损）。
    - `PutGet`：$\forall s\ v,\ \text{get}\ (\text{put}\ s\ v) = v$（写后再读精确可见）。
    - `PutPut`：$\forall s\ v_1\ v_2,\ \text{put}\ (\text{put}\ s\ v_1)\ v_2 = \text{put}\ s\ v_2$（后写覆盖前写，无历史泄漏）。
  - **组合封闭性（`Gift33`）**：恒等透镜 `idLens_vwb`、扩展字段透镜 `extLens_vwb`、双射同构透镜 `isoLens_vwb` 均良态；任意两个良态透镜复合 `compLens L₁ L₂` 仍为良态（`compLens_vwb`）且满足范畴结合律与单位律（`compLens_assoc`、`compLens_id_left`、`compLens_id_right`）。
- **多版本滚动升级无损定理（`Gift33`）**：
  - 当旧版节点 $V_1$ 通过 `lensModify v2ToV1Lens f s` 修改新版记录 $s \in \text{SchemaV2}$ 时：
    - **`Gift33.zero_downtime_no_new_field_loss`** 与 `zero_downtime_put_preserves_extraField`：旧节点修改仅作用于 $V_1$ 投影视图，新版独有字段 `extraField` 逐位完好保留，绝不被覆写或截断。
    - **`Gift33.rolling_upgrade_noninterference`**：新节点更新 `extraField` 与旧节点更新公共字段满足严格可交换非干扰性。
    - **`Gift33.rolling_v1_batch_preserves_extraField`** 与 `zero_downtime_v3_no_new_field_loss`：批量旧版操作及跨三代复合透镜 `v3ToV1Lens = compLens v3ToV2Lens v2ToV1Lens` 均保持良态无损。
- **Axiom A2 跨纪元 `PersistedCps` 三级分类与三阶段无锁 DDL**：

| Axiom A2 演进分级 | 变更特征 | 编译器 L1 要求与运行期策略 | 滚动部署与 DDL 协同 |
| :--- | :--- | :--- | :--- |
| **Tier I（增量数据）** | 末尾新增带默认值字段或不可达新状态变体；CFG 与 `must` 不变 | 自动合成 `From<State_N> for State_N1` 零停机上转型 | `EXPAND` 阶段新增可空/默认列，零表锁 |
| **Tier II（破坏性数据 / 同割点）** | 字段重命名或结构重组，但控制流挂起点集合一致 | 必须提供纯全函数 `@epoch_migrate(N -> N+1)` 透镜（无 `E2`，保 Zone A `must`） | `EXPAND -> BACKFILL` 双写回填，由 `@schema_lens` 双向护航 |
| **Tier III（控制流 / 不变量 / 补偿割点）** | 新增/重排 `E2` 步骤、修改 `compensate` 或强化 Zone A `must` | 有界版本钉住排空（`drain_ttl`）；`@long_lived` 工作流强制提供 `@epoch_cutover(N -> N+1) -> MigrateOutcome<State_N1>`（`Upcast` / `CompensateAndRestart` / `Quarantine`） | Worker 在租约中通告 `supported_epochs`，旧节点绝不认领 `epoch > N`；全部排空后执行 `CONTRACT` 收缩旧列 |

- **三阶段零锁 DDL 护栏（`EXPAND -> BACKFILL -> CONTRACT`）**：
  1. **`EXPAND`**：仅允许增量操作（`ADD COLUMN ... NULL/DEFAULT`、`CREATE INDEX CONCURRENTLY`、`ADD CONSTRAINT ... NOT VALID`），保持与 N-1 节点完全兼容。
  2. **`BACKFILL`**：N+1 节点上线，通过 `@schema_lens` 同步维护新旧视图并按分批游标幂等回填历史行，全过程无 `ACCESS EXCLUSIVE` 长锁。
  3. **`CONTRACT`**：仅当集群内所有 N-1 实例下线且全部 Epoch $N$ 的 `GSP2` 帧已排空或完成 `@epoch_cutover` 后，方可收缩废弃列并将对应标签写入墓碑。

### 4.2 Wire-Tag 墓碑演进与确定性 `GFCBOR1` 编码（`Gift11`）

- **规范无歧义二进制编码（`Gift11`）**：
  - `GFCBOR1` 对布尔、有符号整数、字节串与序列采用确定性变长前缀编码，由 `Gift11.gfcbor1_roundtrip`（`decode (encode v) = some v`）、**`gfcbor1_injective`**（单射，语义相等当且仅当字节串逐位相等）与 **`gfcbor1_prefix_free`**（无前缀歧义，支持零分隔符流式拼接）机检保证。
- **永久墓碑不变量与前向兼容解码（`Gift11`）**：
  - 记录模式 `RecordSchema { fields: List FieldDef, tombstones: List Nat }` 满足良构性 `RecordSchema.WellFormed`：活跃字段标签互异、活跃标签与墓碑集合严格不相交。
  - 字段废弃必须调用 `retireTag` 将其整数标签 `#N` 永久迁入 `tombstones` 并锁定于 `schema.lock`：
    - **`Gift11.tombstone_non_reuse`**：任何已进入墓碑的标签永远不得被新字段复用。
    - **`Gift11.schema_retire_preserves_wellformed`** 与 `schema_tombstone_disjoint_preserved`：添加可选字段或废弃旧字段均保持模式良构与墓碑隔离。
    - **`Gift11.schema_forward_compat_decode`**：新增可选字段后，旧版编码的 `WireRecord` 仍可被新版模式无错解码，未知新字段对旧解码器透明跳过。
- **预事务 `SchemaGate` 与非阻塞毒丸隔离（DLT）**：
  - 消费端在进入 `Db.tx` 前由 `SchemaGate` 核验 `X-Gift-Schema-FP`（`GFI1` `SchemaWireManifest` 32 字节指纹）与 `X-Gift-Epoch`：精确匹配则直接解码；相邻滚动纪元经 `@schema_lens` 转换；未知未来纪元（`epoch > local_max_epoch`）触发有界分区暂停退避（`ROLLING_SKEW_PAUSE_MAX_SECS = 120s`）；畸形字节、污点拒收或永久领域错误则封装为 `DeadLetterEnvelope` 路由至死信主题 `<topic>.dlq.<consumer_group>` 并在 `event_inbox` 记为 `status='DLQ'` 后推进位点，杜绝毒丸消息引发队头阻塞（Head-of-Line Blocking）。

### 4.3 DBSP $\mathbb{Z}$-Set 增量物化视图（`Gift25`）

`std.analytics` 与实时衍生视图基于 DBSP（Database Stream Processor）代数构建，将批量全量重算精确等价地转化为增量差分计算：

- **$\mathbb{Z}$-Set 阿贝尔群与 $\mathbb{Z}$-模（`Gift25`）**：
  - 将带权多重集定义为函数 `ZSet K := K → Int`（正权重表插入、负权重表删除、零权重表缺席），在逐点加法 `zAdd`、零元 `zZero`、取反 `zNeg` 与数乘 `zScale` 下构成阿贝尔群与 $\mathbb{Z}$-模（`Gift25.zset_abelian_group`、`zset_module_laws`）。
- **离散流微积分基本定理（`Gift25`）**：
  - 在离散流 `Stream α := Nat → α` 上定义单步延迟 `delay z s`（$z^{-1}$）、差分算子 `diff s := s - delay 0 s`（$\mathcal{D}$）与积分算子 `integ s`（$\mathcal{I}$，前缀和）。
  - **`Gift25.integ_diff_inverse`** 与 **`diff_integ_inverse`**：$\mathcal{I}(\mathcal{D}(s)) = s$ 且 $\mathcal{D}(\mathcal{I}(s)) = s$，差分与积分互为严格代数逆元。
- **线性算子增量等价定理（`Gift25`）**：
  - 若查询算子 $Q : \text{ZSet}\ K \to \text{ZSet}\ V$ 满足 `IsLinear Q`（保持零元与加法，自动保持取反与减法 `linear_preserves_neg`/`sub`），则其增量形式 $Q^\Delta := \mathcal{D} \circ Q \circ \mathcal{I}$ 恒等于 $Q$ 本身：
    - **`Gift25.linear_operator_incremental_equiv`**：$\forall \Delta s,\ (\mathcal{D} \circ Q \circ \mathcal{I})(\Delta s) = Q(\Delta s)$。
    - **`Gift25.linear_ivm_end_to_end`**：$\mathcal{I}(Q(\mathcal{D}(s))) = Q(s)$，即仅对每步变更集 $\Delta s_t$ 执行 $Q$ 并累加结果，与在全量快照 $s_t$ 上重跑 $Q$ 逐键位精确一致。
    - **`Gift25.linear_pipeline_incremental_equiv`**：线性算子复合封闭（`linear_comp`）；过滤 `zFilter`、投影映射 `zMap` 与缩放 `zScale` 均已机检证线性（`zFilter_isLinear`、`zMap_isLinear`、`zScale_isLinear`）。

### 4.4 有界流式背压（Bounded Streaming Backpressure，`Gift24`）

为彻底消除异步流处理中的无界队列 OOM 风险，`std.stream` 与 `std.events` 在所有队列边界强制施加显式容量上限与端到端背压传播：

- **有界队列容量不变量（`Gift24`）**：
  - `BoundedQueue α cap` 封装容量不变量 `items.length ≤ cap`；`tryPush` 在满队列时返回 `PushResult.full q`（拒绝无界扩容），`tryPop` 按 FIFO 弹出。
  - **`Gift24.boundedQueue_trace_preserves_cap`** 与 **`boundedQueue_push_backpressure_at_cap`**：任意长度的 `push`/`pop` 操作序列均严格保持队列长度不超过 `cap`，到达上限时确定性产生背压信号。
- **有序并发与高低水位反压**：
  - 支持 `OrderMode::PerPartition`（每分区单 Worker）与 `OrderMode::PerKey { max_key_concurrency: K }`（按 `BLAKE3(partition_key) % K` 路由至严格 FIFO 车道，配合 `WatermarkTracker` 仅提交连续高水位 `hwm`）。
  - `PartitionQueue` 内存配额从租户预算 `TenantQuota.max_tenant_mem_bytes` 实时扣减，并在 **80% 高水位**向底层适配器传播暂停拉取（`rdkafka::pause_partitions`、NATS JetStream `PullConsumer` 停拉、SQS 轮询暂停），回落至 **40% 低水位**恢复。在分区再平衡（`Revoke`）或 `SIGTERM`（`ShutdownCoordinator` 优雅窗口）期间，停止拉取、丢弃未启动队列项、排空在途 `Db.tx` 后提交连续 `hwm`。

### 4.5 民用时区 `std.cron` 精确一次触发（`Gift24`）

定时调度器 `std.cron` 原生区分单调时钟 `MonoTime` 与 IANA 时区数据库（TZDB）民用日历时间，解决分布式多副本重复触发与夏令时（DST）跳变歧义：

- **去重键与精确一次触发定理（`Gift24`）**：
  - 每次计划触发由三元组 `OccurrenceKey { jobId, slotUtc, tzEpoch }` 唯一标识（绑定具体任务、解析后的确定性槽位与 TZDB 版本号）。
  - `tryFire log key` 原子检查 `key ∈ log`；**`Gift24.cron_effectively_once`** 证明对同一 `OccurrenceKey` 第二次调用 `tryFire` 恒返回 `false` 且日志不变；`cron_log_nodup` 保持已触发日志全局无重复；`cron_distinct_keys_independent` 保证不同任务或不同槽位互不阻塞。
- **夏令时（DST）确定性策略与事务发射**：
  - **春季前跳（Spring-Forward，不存在的本地墙钟时刻，如 `02:30`）**：依据任务声明的显式策略 `GapPolicy`（`Skip` 跳过或 `ShiftForward` 顺延至跳变后首个有效时刻）确定性解析，禁止隐式漂移。
  - **秋季回拨（Fall-Back，重复出现的本地墙钟时刻）**：依据 `OverlapPolicy`（`FirstOccurrence` 首次出现、`SecondOccurrence` 二次出现或 `Both`）生成不同 `OccurrenceKey`，确保跨节点计算一致。
  - 持久化调度通过单 `Db.tx` 原子插入 `cron_fired_occurrences` 唯一键并写入 `event_outbox`（或启动 `PersistedCps` 工作流），在 `SimClock` 上与生产环境保持 1:1 位精确一致。

### 4.6 分片账本全局守恒（Sharded Ledger Global Conservation，`Gift24`）

为突破单行热点瓶颈（如百万级账户高频结算），Gift 将总账水平切分为 `ShardedLedger := List Int`，由 `step_slice` 结合规范锁序与 `spec conserves` 守恒证明保障全局资金零增发、零湮灭：

- **分片转账守恒主定理（`Gift24`）**：
  - 定义全局总供应量 `totalSupply L := Σ_k L[k]`；跨分片转账 `transferShard L i j amt` 原子对分片 `i` 施加 `-amt`、对分片 `j` 施加 `+amt`（$i, j < |L|$）。
  - **`Gift24.totalSupply_updateShard`**：单分片增量精确改变总量 `totalSupply (updateShard L idx delta) = totalSupply L + delta`。
  - **`Gift24.sharded_transfer_conserves_total`**：任意合法跨分片转账严格守恒全局总量 `totalSupply (transferShard L i j amt) = totalSupply L`。
  - **`Gift24.sharded_batch_conserves_total`**：任意长度的合法分片转账批处理 `applyTransfers L txs` 归纳保持全局总量严格守恒。
- **与分离逻辑帧规则及多币种的协同**：多账户切片更新通过 `ORDER BY entity_id ASC FOR UPDATE` 满足 `Gift06` 无死锁前提，并结合分离逻辑 Frame Rule（`Gift39`）证明未触及分片余额严格不变；多币种场景按币种维度 `Money<C>` 独立守恒，汇兑 leg 经由 `FxQuote` 显式配平。

---

## 5. 形式化验证定理与诊断码追溯总表

下表建立本卷全部核心设计机制、Lean 4.36.0 零公理机检定理与编译/运行期诊断码的完整闭环映射：

| 规范章节 | 核心机制与不变量 | Lean 4 机检模块与代表定理 | 关联诊断码 / 协议标记 |
| :--- | :--- | :--- | :--- |
| **§1.1–§1.2** | Nursery 树零孤儿、取消安全、`race` 排空、线性资源无双重释放 | `Gift17`：`nurseryTree_joinTree_zero_orphans`、`disjoint_cancel_no_double_release`、`race_cancels_losers`、`race_releases_all_resources` | `E-MEM-LINEAR-SPLIT`、`E-MEM-PIN-CONC`、`E-EFF-TX-CONC` |
| **§1.3–§1.4** | 四元结果格、R1–R8、6×6 嵌套矩阵、五级幂等格 | Core $\lambda_{\text{Gift}}$ v2 + `Gift17` 清理契约 | `E-REC-CATCH-HALT`、`E-REC-RETRY-NON-IDEMPOTENT`、`E-REC-COMPENSATE-IN-TX`、`W-IDEMP-MISSING` |
| **§1.5** | `SimRuntime` 位精确 DST、优先级全序、虚拟时钟单调、8 算子 `Chaos` | `Gift17`：`dst_seed_determinism`、`vtime_trace_monotone`、`dst_cancel_highest_priority`、`dst_completion_beats_timer` | `GFTREC01`、`E-DST-FUEL-EXHAUSTED` |
| **§2.1–§2.5** | `PersistedCps` 崩溃弱双模拟、幂等重放、E2 Outbox 原子性、逆序 Saga | `Gift05`：`crash_recovery_bisimulation`、`idempotent_replay_after_crash_recover`、`outbox_atomic_invariant`、`saga_compensation_restores_state` | `GSP2`、`E-STATE-STALE-ACROSS-YIELD`、`E-RT-GSP2-RESERVED-FLAGS` |
| **§3.1** | CALM 并半格收敛、`stream.seal` | `Gift06`：`calm_convergence_same_set`、`calm_perm_convergence`、`calm_replay_convergence` | `SealMode::Quorum` / `Watermark` |
| **§3.2** | Escrow 托管零协调安全、PN-Counter CRDT | `Gift29`：`escrow_trace_zero_coord_safety`、`pncounter_escrow_merge_nonneg` | `EscrowQuota` |
| **§3.3–§3.5** | MPST 对偶进展、规范锁序无死锁、纪元围栏令牌 | `Gift06`：`dual_session_progress`、`canonical_lock_deadlock_freedom`、`epoch_fencing_token_safety`、`stale_leader_cannot_overwrite_data` | `SessionAbort`、`fence_token` CAS |
| **§3.6** | 多数派交集、Raft 选举/日志匹配、CAP 边界、BFT $3f+1$ | `Gift30`：`quorum_intersection`、`raft_election_safety`、`raft_reachable_safety`；`Gift42`：`cap_theorem_impossibility`、`bft_safety_no_conflicting_commits`、`bft_3f_tightness_counterexample` | Class B 可插拔共识契约 |
| **§3.7** | Lamport 时钟与 Mattern-Fidge 向量时钟同构 | `Gift43`：`lamport_clock_condition`、`mattern_fidge_isomorphism`、`mattern_fidge_concurrency_iff` | `VC N`、`LC` |
| **§4.1** | 双向 `@schema_lens` N-1/N+1 滚动升级、Axiom A2、三阶段 DDL | `Gift33`：`compLens_vwb`、`zero_downtime_no_new_field_loss`、`rolling_upgrade_noninterference` | `@epoch_migrate`、`@epoch_cutover` |
| **§4.2** | `GFCBOR1` 单射/无前缀、Wire-Tag 墓碑演进 | `Gift11`：`gfcbor1_injective`、`gfcbor1_prefix_free`、`tombstone_non_reuse`、`schema_forward_compat_decode` | `X-Gift-Schema-FP`、`SchemaGate`、DLT |
| **§4.3** | DBSP $\mathbb{Z}$-Set 阿贝尔群与线性增量视图 | `Gift25`：`zset_abelian_group`、`integ_diff_inverse`、`linear_ivm_end_to_end` | `std.analytics` IVM |
| **§4.4–§4.6** | 有界背压、`std.cron` 民用时区去重、分片账本守恒 | `Gift24`：`boundedQueue_trace_preserves_cap`、`cron_effectively_once`、`sharded_batch_conserves_total` | `TenantQuota`、`OccurrenceKey`、`step_slice` |

---

## 6. Class 1 冻结协议常量与 Class 2 `gift.toml` 可调运维边界

遵循 Gift 宪法 Law 9（零魔法数字原则），本卷严格区分不可变线协议/代数边界（Class 1）与运行时可调配额参数（Class 2，统一收口于 `gift.toml`）：

| 边界分类 | 参数 / 常量名称 | 冻结值或配置节 | 语义说明与违背后果 |
| :--- | :--- | :--- | :--- |
| **Class 1（冻结）** | `GSP2` `CpsTenantHeader` 长度 | 精确 `160 bytes` | 变更即破坏跨版本 `PersistedCps` 帧解码兼容性 |
| **Class 1（冻结）** | `GSP2` 标志位 `HAS_CONC_SCOPE_LEDGER` | `bit 3 (0x08)`，`bits 4..7 = 0` | 保留位非零触发 `E-RT-GSP2-RESERVED-FLAGS` |
| **Class 1（冻结）** | `EventPQ` 调度优先级全序 | `P_CANCEL(0) < P_COMPLETION(1) < P_TIMER(2) < P_SPAWN(3) < P_POOL_WAKE(4)` | 锁定 `TF-1` 超时公平律与取消最高优先级（`Gift17`） |
| **Class 1（冻结）** | BFT 法定人数下界与 CFT 多数派下界 | $N \ge 3f+1$（BFT）、$2|Q| > N$（Raft） | 数学紧界，不可放宽（`Gift30`、`Gift42`） |
| **Class 1（冻结）** | 域分离哈希前缀 | `GIFT:CPS:STEP:KEY:V1\0`、`GIFT:CPS:COMP:KEY:V1\0`、`GIFT:CPS:MAC:V1\0`、`GFEVT1` | 防止跨子系统哈希碰撞与跨租户重放 |
| **Class 2（可调）** | 并发作用域上限与排空超时 | `[limits.durable]`：`max_parallel_branches`、`max_scope_nesting_depth`、`max_compensate_frames`、`loser_drain_timeout_secs`、`drain_ttl` | 超出即按确定性背压或 `Halt` 处置，零硬编码魔数 |
| **Class 2（可调）** | 流背压水位与租户内存配额 | `[limits.stream]`：`partition_queue_cap`、`high_watermark_pct` (默认 `80%`)、`low_watermark_pct` (默认 `40%`)、`TenantQuota.max_tenant_mem_bytes` | 防止多租户噪声邻居 OOM（`Gift24`） |
| **Class 2（可调）** | DST 燃料、静默期与滚动偏移窗口 | `[limits.dst]`：`inline_eval_fuel`、`quiescence_timeout`、`ROLLING_SKEW_PAUSE_MAX_SECS` (默认 `120s`) | 保障仿真与升级过程在有限时间内确定性终止 |
