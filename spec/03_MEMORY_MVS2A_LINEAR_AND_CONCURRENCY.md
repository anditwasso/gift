# 03 · 内存模型、MVS-2A、线性展开与多核异步并发

| 元数据项 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-CLEAN-SPEC-03` |
| **规范版本** | `Gift Core v1.0`（Clean Spec v1.0 SSOT） |
| **规范状态** | `Normative` |
| **适用范围** | 编译器中端（MemIR / Brandner 64-Loan NLL / Place Trie / Octagon）、Perceus / Arena / `OrphanDmaTable` 运行时、多核并行原语与 `PCT-d` 确定性并发调度器 |
| **规范用语** | 本文档中的 `MUST`、`MUST NOT`、`REQUIRED`、`SHALL`、`SHOULD`、`MAY` 按 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 解释 |

## 1. MVS-2A 内存模型与三态单调 Perceus 运行时

### 1.1 MVS-2A 语义基础

Gift Core v1.0 采用 **MVS-2A（Mutable Value Semantics — 2-Alias）** 作为统一内存模型：
1. **逻辑值语义**：除显式严格线性资源（$\Box_1$）与受控句柄外，所有复合数据结构在表面语义上表现为独立的值。
2. **物理零拷贝复用**：编译器 `MUST` 通过静态唯一性分析与 Perceus `reuse`，在保持逻辑值语义的前提下将逻辑值更新降级为 $O(1)$ 原位覆写与内存块就地复用。
3. **禁止隐式共享可变性**：语言层 `MUST NOT` 暴露跨别名的隐式共享可变引用。

### 1.2 三态单调 Perceus `rc_word` 与 `PureFrozen(T)`

每个 Perceus 托管堆对象头固定为 **64-bit 目标 16 字节**（`rc_word: I64 @0..8` + `scoped_freeze_cnt: U16 @8..10` + `hdr_flags: U16 @10..12` + `type_tag_or_vwt_idx: U32 @12..16`）及 **32-bit / `Wasm-Det` 目标 8 字节**（`rc_word: I32 @0..4` + `scoped_freeze_cnt: U16 @4..6` + `hdr_flags: U16 @6..8`）。`rc_word` 构成严格单调的三态状态机：

| 状态区间 | 语义名称 | 并发与原子性规则 | 允许的原位操作 |
| :--- | :--- | :--- | :--- |
| **`rc_word > 0`** | **线程本地非原子 RC** | 仅归属创建线程；递增/递减 `MUST` 使用非原子普通算术指令。`rc_word == 1` 表示物理唯一 | 当 `rc_word == 1 && scoped_freeze_cnt == 0` 时允许原位修改与 `reuse` |
| **`rc_word == 0`** | **不可变深度冻结态（`PureFrozen`）** | 跨线程永久只读共享；克隆与丢弃均为零开销 No-Op，严禁执行任何原子 RMW | **禁止一切写入与释放**；生命周期由只读段或静态纪元托管 |
| **`rc_word < 0`** | **逃逸原子 RC** | 已跨线程共享；真实计数 `ref_count = -rc_word`。克隆执行 `fetch_sub(1, Relaxed)`（使负数绝对值增大），丢弃执行 `fetch_add(1, Release)` 并在归零（`-1 -> 0`）前执行 `Acquire` 栅栏后释放内存 | 仅当原子观测 `-1 -> 0` 时执行 `Acquire` 栅栏并释放内存；**严禁对 `rc_word < 0` 执行原位修改/`reuse` 或回退至 `rc_word > 0`** |

- **单调状态转移律与冻结阻塞**：仅允许 `(>0) -> (<0)`（仅当 `scoped_freeze_cnt == 0` 时合法）与 `(>0) -> (==0)`；`(<0)` `MUST NOT` 回退至 `(>0)`；`(==0)` 为永久吸收终态且禁止直接由 `(<0)` 吸收（杜绝 `(<0)->(==0)` 并发 UAF 竞态）。
- **`PureFrozen(T)` 静态封闭定理**：对应 `02` §5.1 第 5 能力轴，`PureFrozen(T)` 成立当且仅当 **`Send(T) ∧ !HasLinear(T) ∧ !HasArena(T) ∧ !HasInteriorMut(T) ∧ !HasFinalizer(T)`**；泛型路径在单态化前与跨 `.so` VWT 边界 `MUST` 要求 `T by PureFrozen`，违者报告 **`E-MEM-PUREFROZEN-VIOLATION`**。
- **`rc_word` 原子饱和溢出保护**：在 32-bit（含 `Wasm-Det`）与 64-bit 目标上，设定 **`RC_ATOMIC_SAT_LIMIT = I_MIN / 2`**；非原子段触达 `I_MAX` 时若满足 `PureFrozen(T)` 且 `scoped_freeze_cnt == 0` 则转入 `== 0`，否则确定性触发 `Outcome4::HALT`；原子负区间触达 `RC_ATOMIC_SAT_LIMIT` 一律直接触发 `Outcome4::HALT`，严禁有符号回绕翻转状态。

### 1.3 作用域只读共享：`FrozenView<T>` 与饱和 `scoped_freeze_cnt`

1. **二等非逃逸性**：`FrozenView<T>` 受词法作用域与 NLL 借用区域严格约束，`MUST NOT` 存入堆容器、静态存储、持久续体帧或作为返回值逃逸（违者报告 **`E-MEM-VIEW-ESCAPE`**）。
2. **饱和作用域冻结计数 `scoped_freeze_cnt: U16`（杜绝嵌套/非 LIFO NLL 提前解冻）**：`FrozenView<T>` 构造 `MUST` 满足 `!HasInteriorMut(T)`（违者报 `E-MEM-FROZENVIEW-INTERIORMUT`），且跨线程 `Fork-Join` 借用额外要求 `Send(T)`。对 `rc_word > 0` 对象创建 `FrozenView<T>` 时，`scoped_freeze_cnt` 递增 `+1`，NLL 借用终止点递减 `-1`（达 `U16::MAX` 确定性触发 `Outcome4::HALT`）；Perceus 原位写与 `reuse` 判定严格限定为 **`rc_word == 1 && scoped_freeze_cnt == 0`**（`rc_word < 0` 一律禁止 `reuse`）。跨 `Fork-Join` 只读共享时：若 `rc_word > 0`，由父线程在 fork 前持有 `scoped_freeze_cnt >= 1`（因此禁止 `(>0)->(<0)`），子线程严禁写对象头；若已处于 `rc_word <= 0`（`PureFrozen` 或逃逸原子共享态），递增/递减为编译期/运行期 no-op，安全由 NLL 只读不可变与“禁止 `reuse`”联合保证。不相连内联子字段写（如对 `x.a` 取 `FrozenView` 同时独占可变写 `x.b`）由 Place Trie 静态证明不相交，绕过整对象 `scoped_freeze_cnt` 阻塞。

### 1.4 `never: CowClone`、唯一性格 $\mathcal{U}$ 与深度唯一零升级律

1. **零静默副本契约**：模块或函数可声明 **`never: CowClone`**（等价于 **`within CowClone(0) { ... }`**）；Zone A 默认隐式强制生效。
2. **唯一性抽象格 $\mathcal{U}$**：$\mathcal{U} = \{\bot, \mathbf{Unique}_1, \mathbf{Shared}_\omega\}$，$\bot \sqsubseteq \mathbf{Unique}_1 \sqsubseteq \mathbf{Shared}_\omega$。
3. **深度唯一零升级律**：路径 $p = x.f_1.\dots.f_k$ 的有效唯一性为 $\mathcal{U}_{\text{eff}}(p) = \bigsqcup_{i=0}^{k} \mathcal{U}(x.f_1.\dots.f_i)$。当 $\mathcal{U}_{\text{eff}}(p) = \mathbf{Shared}_\omega$ 且受 `never: CowClone` 约束时，编译器 `MUST NOT` 自动插入 `CowClone` 将共享升级为唯一，而 `MUST` 拒绝编译并报告 **`E-MEM-PROMOTE-FORBIDDEN`**。

## 2. 严格线性资源（$\Box_1$）、早退分层与 NLL 静态展开

### 2.1 严格线性资源（$\Box_1$）三层早退展开分层

| 分层 | 适用区域 | 早退合法性 | 清理/回滚约束与静态证明义务 |
| :--- | :--- | :--- | :--- |
| **`Tier L-Strict`** | Zone A 默认核心区；声明 `never: EarlyExit` 的关键协议块 | **严禁任何早退** | 存在活跃未消费 $\Box_1$ 资源时，任何未先显式消费该资源的早退路径（`?` / `break` / `continue`）均 `MUST` 编译期拒绝（**`E-MEM-LINEAR-EARLY-EXIT`**） |
| **`Tier L-Iso`** | Zone A 同步许可区；Zone B 同步纯逻辑区 | 允许同步早退 | 所有在途 $\Box_1$ 资源 `MUST` 提供经静态验证的**全函数、同步、零阻塞、零堆分配、零外部 I/O** 清理原语；编译器静态生成确定性 LIFO 清理块 |
| **`Tier L-Adj`** | Zone B 持久化效应区；Zone C 异步/并发区 | 允许异步早退与取消 | 跨越异步挂起点或外部副作用的资源清理降级为伴随补偿帧压入 `CausalFrame`；早退或取消时 `MUST` 按严格 LIFO 顺序执行补偿回滚并排空 |

> **与 `04` 号规范 `UpqNode.meta.UnwindTier` 精确映射**：`Tier L-Strict` $\leftrightarrow$ `NoUnwind (00)`、`Tier L-Iso` $\leftrightarrow$ `TypedErr (01)`、`Tier L-Adj` $\leftrightarrow$ `BoundedAbort (10)`（伴随 `UnwindEdge` 侧表）、Zone C FFI 防火墙 $\leftrightarrow$ `HostPanic (11)`。

### 2.2 Place Trie 2-bit 位图格 `(I_may, U_may)` 与 Brandner 64-Loan NLL 耦合方程

1. **Place Trie 2-bit 位图格与非致命 `(1,1)` Drop Flag 规则**：对每个程序点上的位置前缀树节点（含数组投影 `a[*]` 与枚举载荷投影 `e@Tag.f` 抽象节点）维护 $(I_{\text{may}}, U_{\text{may}}) \in \{0,1\}^2$：`(0,0)` 不可达、`(1,0)` 必然已初始化、`(0,1)` 必然未初始化/已移出、`(1,1)` 可能已初始化（按位或汇合）。对 `Tier L-Strict` 与 Zone A 严格 $\Box_1$ 资源，任何汇合出 `(1,1)` 状态分裂均 `MUST` 报 **`E-MEM-LINEAR-SPLIT-STATE`**；对普通值及 Zone B/C `Tier L-Iso`/`L-Adj` $\Box_1$ 资源汇合出 `(1,1)` 时，编译器为其分配 1-bit 栈上 Drop Flag 并在运行期条件析构；NLL 关键边（Critical Edge）上发射 Perceus `Dec`/`Drop` 前 `MUST` 自动切分基本块以防误析构未入支路径。
2. **Brandner 64-Loan NLL 耦合方程**：
   - 函数体内活跃借用集合快路径采用单字 64-bit 位图（$O(1)$ 位运算）；当并发活跃借用超过 64 时确定性溢出至分段 `[u64; K]` 稀疏位集，上限 `MAX_LOANS_PER_FN = 1024`（超限报 `E-MEM-LOAN-LIMIT`）；
   - $\text{LoanLiveIn}(s) = \text{LoanGen}(s) \cup (\text{LoanLiveOut}(s) \setminus \text{LoanKill}(s))$，$\text{InitIn}(s, p) = \bigsqcup_{r \in \text{pred}(s)} \text{InitOut}(r, p)$；
   - 若活跃借用 $\ell$ 借用路径 $q$ 且 $p$ 与 $q$ 前缀重叠，则 `MUST` 满足 $\text{InitIn}(s, q) = (1,0)$ 且 $s$ `MUST NOT` 将 $p$ 迁移至 `(0,1)`（**`E-MEM-MOVE-WHILE-BORROWED`**）；
   - **部分移动与重建**：移出子路径 $p.f$ 将其置 `(0,1)` 并标记祖先 Partial-Moved，兄弟子路径 $p.g$ 保持 `(1,0)` 可独立使用；写入 $p.f$ 后恢复 `(1,0)`，全部直接子节点恢复 `(1,0)` 时清除祖先 Partial-Moved；
   - **循环回边**：沿回边 $u \to h$ 求最小不动点，若移出后在回边未重建且被后续读取或属 $\Box_1$ 则报 **`E-MEM-PARTIAL-LOOP`**；若借用跨迭代与写/移冲突则报 **`E-MEM-LOOP-BORROW-CONFLICT`**。

### 2.3 静态叶子析构集 $R(s, p)$ 与 `perceus_free_shell`

在任意清理点 $s$，递归计算静态待析构叶子集：

$$R(s, p) = \begin{cases} \varnothing & \text{if } \text{Init}(s, p) \in \{(0,1),(0,0)\} \\ \{p\} & \text{if } \text{Init}(s, p) = (1,0) \land \neg\text{PartialMoved}(s, p) \\ \text{cond\_drop}(\text{flag}(p), p) & \text{if } \text{Init}(s, p) = (1,1) \land \neg\text{PartialMoved}(s, p) \\ \bigcup_{f \in \text{fields}(p)} R(s, p.f) & \text{if } \text{PartialMoved}(s, p) \end{cases}$$

部分移出 Perceus 堆容器前 `MUST` 保证对象处于非冻结唯一态（`never: CowClone` 下静态 $\mathcal{U}_{\text{eff}}(p)=\mathbf{Unique}_1$，Zone B/C 可经动态唯一性检查 + `CowClone` 分离外壳）；析构时编译器 `MUST` 先按逆词法顺序析构 $R(s, p)$ 中存活叶子，再发射 **`perceus_free_shell(p)`**——当 `rc_word == 1 && scoped_freeze_cnt == 0` 或 `rc_word == -1`（先执行 `Acquire` 栅栏）时安全回收外壳内存块，`MUST NOT` 二次析构已移出字段。

### 2.4 100% 确定性 LIFO 析构全序与 `SuppressedCleanupRing<4>`

- 同块局部绑定与聚合体字段 `MUST` 严格按初始化/声明逆序（LIFO）析构。
- 当主路径已携带主错误 $E_{\text{primary}}$ 而 LIFO 清理链产生次级错误时，运行时 `MUST NOT` 覆盖主错误或触发 Abort，而 `MUST` 将次级错误写入挂载于 `CausalFrame` 的 **`SuppressedCleanupRing<4>`**（Head-Pinned 头钉固策略：前 4 条次级错误永久钉固于 `entries[0..4]`，后续仅饱和递增 `overflow_count: U32`）。

## 3. 零 `Pin` 线性完成型异步 I/O（`BufLease<S, N>`）

Gift Core v1.0 彻底废除 `Pin` 与自引用状态机。所有完成型异步 I/O（Linux `io_uring` / Windows `IOCP`）使用严格线性类型（$\Box_1$）**`BufLease<S, N>`**（其中 `N: U64` 为编译期静态容量边界，`S ∈ {Idle, Submitted, Completed}` 为类型级状态标记）：

1. **`Submit` 排他移交内核（严禁进入 `Tier L-Strict`）**：提交原语按值消费 `BufLease<Idle, N>` 并返回持有 `BufLease<Submitted, N>` 的 `IoFlight<N>`，其效应行强制归属 `Tier L-Adj`（禁止在 `Tier L-Strict`/`NoUnwind` 块内持有在途 `IoFlight<N>`，违者报 `E-MEM-DMA-TIER-VIOLATION`）；飞行期间用户态不持有任何底层缓冲区指针或切片。
2. **`OrphanDmaTable` 取消托管**：任务取消或超时时，`MUST NOT` 释放飞行中缓冲区；运行时 `MUST` 在 $O(1)$ 时间将 `op_token` 与缓冲区元数据登记入 **`OrphanDmaTable`**，并提交内核异步取消（`IORING_OP_ASYNC_CANCEL` / `CancelIoEx`），被取消任务随即确定性退出。
3. **终态 CQE 唯一归还律**：仅当事件循环收割到对应 `op_token` 的终态 CQE（无 `IORING_CQE_F_MORE` 且内核已完全释放 DMA 引用）后，方可解除托管——正常路径交付 `BufLease<Completed, N>`，孤儿路径从 `OrphanDmaTable` 移除并安全归还 Perceus 缓冲池。在 `SIGTERM` 退出路径中（见 `05` §5.3），`Ring_Wal` 完成 `fdatasync` 后调用 `_exit(0)` 进入内核 `do_exit()`，由操作系统内核同步取消并等待进程全部在途 `io_uring`/IOCP DMA 结束后再回收页表，因此与 `LEAK_ON_EXIT + _exit(0)` 完全兼容，零 DMA UAF 风险。

## 4. 真多核 `Disjoint Fork-Join` 与弱内存序硬件硬界

### 4.1 Octagon 不相交证明、缓存行对齐与 `Arena` 拓扑冻结

1. **Octagon 不相交证明**：对 $m$ 个并行分支访问切片区间 $[l_i, r_i)$，编译器利用 Octagon 域静态证明边界安全 $0 \le l_i \le r_i \le \text{len}(A)$ 与两两不相交 $(r_i \le l_j) \lor (r_j \le l_i)$；失败报 **`E-MEM-DISJOINT-FAIL`**。
2. **缓存行对齐防伪共享**：每核累积器与分片元数据 `MUST` 对齐 `CACHE_LINE_SIZE`（x86_64/标准 ARM64 为 64B，大行宽平台为 128B）；若静态检测到跨分支写入同一缓存行，发射 **`W-MEM-FALSE-SHARING`**。
3. **`Arena` 拓扑冻结**：进入并行区域前施加词法作用域 `FrozenTopologyArena<T>`（期间禁止 `alloc`/`free`/`grow`），提供 **`split_slots_mut`**（连续区间不相交切分）与 **`with_disjoint_mut`**（离散句柄唯一性校验后同时授予独占可变借用）。
4. **Zone A 固定二叉树浮点归约**：并行 `F32`/`F64` 归约 `MUST` 按输入下标决定固定平衡二叉树结合拓扑，保证在任意核心数（1 核、4 核、$P$ 核）下逐比特完全一致。
5. **Fork-Join 确定性 `Outcome4` 归并格、安全点协作取消与线性载荷清理**：并行区域禁止按值捕获外部标量 $q=1$ 资源，亦禁止跨多分支切分同一 `BufLease<S, N>` 飞行句柄（`E-MEM-PAR-LINEAR-CAPTURE`）；且所有 Fork-Join 子任务 `MUST` 插入协作式安全点轮询并在 Zone C 禁止调用不可中断阻塞 FFI（`E-MEM-FORK-UNINTERRUPTIBLE-FFI`），杜绝任意分支触发 `HALT` 后父线程等待归队永久死锁。全部 $m$ 个分支在安全点归队（并将所有在途 `IoFlight<N>` 移交 `OrphanDmaTable` 再解开父栈帧）后，按静态分支下标 `0..m-1` 依严格偏序 `HALT(3) > CANCEL(2) > FAIL(1) > OK(0)` 归并，同级取最小下标为 `E_primary`，其余非 `OK` 错误按分支下标升序写入 `SuppressedCleanupRing<4>`；若整体非 `OK`，编译器 `MUST` 按逆分支下标 `m-1..0` 生成所有 `OK` 兄弟分支线性返回载荷的确定性清理（若任意分支返回无清理原语的 `Tier L-Strict` `ZstLinear`，则所有兄弟分支 `MUST` 静态证无 `FAIL`、`CANCEL` 与运行期 `HALT` 陷阱，违者报 `E-MEM-FORK-LINEAR-UNRECOVERABLE`）。

### 4.2 弱内存序硬件硬界

- **Zone A 严禁裸原子操作**：Zone A `MUST NOT` 包含任何裸原子变量、原子 RMW 或内存栅栏（违者报 **`E-MEM-ATOMIC-ZONE`**）。
- **Zone B `port Atomic` 最小合法序集**：跨线程原子操作仅允许经 `port Atomic` 执行，合法内存序严格限定为 **`{Acquire, Release, AcqRel, SeqCst}`**。
- **硬性禁令**：永久禁止 `Consume` 内存序，永久禁止向语言层暴露裸 `Relaxed` 内存序用于跨线程同步（违者报 **`E-MEM-ORDERING-ILLEGAL`**）。

## 5. `CausalFrame` 单步纯转移方程与 `PCT-d` 确定性并发

### 5.1 `CausalFrame` 单步纯转移方程

所有 Zone B/C 结构化并发任务均在可序列化的 `CausalFrame` 上下文中推进，单步执行遵循确定性纯函数转移方程：

$$\text{step} : (\text{CausalFrame},\; \text{Event}) \longrightarrow (\text{CausalFrame}',\; [\text{EffectCmd}],\; \text{Outcome4})$$

每帧携带 `task_id: U64`、`epoch_id: U64`、`logical_clock: U64`、`rng_state: ChaCha12State`、`suppressed: SuppressedCleanupRing<4>` 与 32B `causal_hash_blake3`。任何两台机器从同一 `GSP2` 快照出发按同一 `GFTREC01` 事件序列执行 $\text{step}$，其输出 `CausalFrame'` 与 `causal_hash_blake3` `MUST` 逐比特全等。

### 5.2 `PCT-d` 确定性并发测试调度

在 `port Sim` 确定性仿真模式下，并发调度器默认采用基于优先级变更深度 $d$ 的 **`PCT-d`（Probabilistic Concurrency Testing）** 算法：
- 给定确定性种子与深度参数 $d$（默认 $d = 3$），调度器为每个任务分配确定性初始优先级，并在 $d-1$ 个随机选定的调度点降低当前最高优先级任务的优先级；
- 保证对深度不超过 $d$ 的并发缺陷具有可量化理论发现下界 $\ge 1 / (n \cdot k^{d-1})$，且任意发现的并发死锁或竞态均可通过 `ddmin_dst` 自动缩减并落盘为 `tests/regressions/*.gftr`。
