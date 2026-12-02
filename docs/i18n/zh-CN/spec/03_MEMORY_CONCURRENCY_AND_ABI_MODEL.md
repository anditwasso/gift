> **语言**: [English](../../../../spec/03_MEMORY_CONCURRENCY_AND_ABI_MODEL.md) | **简体中文**
> *注：本文为英文规范性原件的非规范性简体中文参考译本；如有语义歧义，一律以英文规范性原件为准。*

# Gift Core v1.0 —— 内存、并发、区域隔离与 ABI 模型

> **语言 / Language**：中文（简体）| [English (Normative)](../../../../spec/03_MEMORY_CONCURRENCY_AND_ABI_MODEL.md)
> **说明**：本中文文档为**非规范性中文参考译本**，一切规范性定义以[英文原件](../../../../spec/03_MEMORY_CONCURRENCY_AND_ABI_MODEL.md)为准。

| 字段 | 值 |
| :--- | :--- |
| **文档编号** | `GIFT-SPEC-03-MEMORY-CONCURRENCY-ABI` |
| **版本** | `Gift Core v1.0` |
| **状态** | `Normative / Frozen (ABI)` |
| **规范用语** | 本文档中的 `MUST`、`MUST NOT`、`REQUIRED`、`SHALL`、`SHALL NOT`、`SHOULD`、`SHOULD NOT` 与 `MAY` 均按 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 与 [RFC 8174](https://datatracker.ietf.org/doc/html/rfc8174) 解释。 |

## 1. MVS-2a 内存模型、正交律与五态 Perceus LTS

Gift Core v1.0 强制执行 **MVS-2a（Mutable Value Semantics — 2-Alias）**：
1. 每个复合值（显式 $\Box_1$ 线性资源与受控句柄除外）在语义上均表现为独立值。
2. 跨别名的隐式共享可变性 MUST NOT 在语言层面暴露。
3. 只要静态唯一性与冻结不变量成立，编译器 MUST 将逻辑值更新降级为 $O(1)$ 原地写入与 Perceus 复用。

所有权、存在性、数据基数与运行时别名受**四轴正交律**（互斥且完备）管辖：

| 正交轴 | 值域 | 检查时机 | 规范类型 / IR | 独立性不变量 |
| :--- | :--- | :--- | :--- | :--- |
| **1. 值存在性** | `{Absent, Present}` / `{OK, FAIL, CANCEL, HALT}` | 类型与穷尽性检查 | `T?`, `Outcome4` | 独立于堆引用计数与容器容量 |
| **2. 数据基数** | `0 <= len <= N` | 静态 `const N` + 运行时容量检查 | `BoundedVec<T,N>`, `BoundedMap<K,V,N>`, `BoundedSet<T,N>`, `BoundedStr<N>` | 独立于资源重数 $q$ |
| **3. 资源重数（$q$）** | 半环 $\mathcal{Q} = \{0, 1, \omega\}$ | 静态（`typeck` + `PlaceTrie` + Wall-2 Gate 2） | `Erased` ($0$), `Linear` ($1$, $\Box_1$), `Unrestricted` ($\omega$) | $q = 1$ 资源静态唯一，永不经 RC 共享 |
| **4. 物理别名（`rc_word`）** | 五态 Perceus 运行时 LTS | 静态唯一性 $\mathcal{U}$ + 运行时 `PerceusHeader` | 有符号 `rc_word: I64/I32` + `scoped_freeze_cnt: U16` | 仅适用于堆承载的 $q = \omega$ 值 |

### 1.1 对象头布局

每个由 Perceus 管理的堆对象均以固定头部起始：
- **64-bit 目标（16 B）**：`rc_word: I64 @0..8`、`scoped_freeze_cnt: U16 @8..10`、`hdr_flags: U16 @10..12`、`type_tag_or_vwt_idx: U32 @12..16`。
- **32-bit / `Wasm-Det` 目标（8 B）**：`rc_word: I32 @0..4`、`scoped_freeze_cnt: U16 @4..6`、`hdr_flags: U16 @6..8`。

### 1.2 五态单调 Perceus LTS、32-Bit 饱和与 `FrozenShared`

令每个活跃堆头部状态为 $(r, f) \in \mathbb{Z} \times [0, 2^{16}-1]$，其中 $r = \mathtt{rc\_word}$，$f = \mathtt{scoped\_freeze\_cnt}$。定义原子饱和上限 **`RC_ATOMIC_SAT_LIMIT_32 = I32::MIN / 2 = -1_073_741_824`**（32-bit / `Wasm-Det`）与 **`RC_ATOMIC_SAT_LIMIT_64 = I64::MIN / 2`**（64-bit），记为统一形式 $R_{\text{sat}} = \lfloor I_{\min} / 2 \rfloor$。每个 Perceus 堆对象在任意时刻处于**恰好一个**互斥且完备的运行时状态中：

1. **`LocalUniqueUnfrozen`**：$r = 1 \land f = 0$（唯一允许原地修改与 `reuse` 的状态）。
2. **`LocalSharedOrFrozen`**（当 $f > 0$ 时包含 **`FrozenShared`**）：$r \ge 1 \land (r > 1 \lor f > 0)$（线程局部非原子 RC；禁止原地写入与 `reuse`；当且仅当 $f = 0$ 时允许 `escape_atomic` 与 `freeze_perm`）。
3. **`EscapedAtomic`**：$R_{\text{sat}} \le r \le -1 \land f = 0$（跨线程原子 RC，$\mathrm{ref\_count} = -r$；`freeze_enter`/`freeze_exit` 为空操作；永不返回 $r > 0$；永不迁移至 `PureFrozen`）。
4. **`PureFrozen`**：$r = 0 \land f = 0$（要求满足 `PureFrozen(T)` 的吸收型永生状态；所有 dup/drop/freeze 均为零开销空操作；所有写入、`reuse` 与释放均触发陷阱）。
5. **`Freed`（$\bot_{\text{freed}}$）**：终态已回收状态（后续任何操作均触发 `Outcome4::HALT` 陷阱）。

所有合法迁移与显式陷阱规则受以下标记迁移系统（LTS）约束：

$$\frac{0 < r < I_{\max}}{(r, f) \xrightarrow{\mathrm{inc\_local}} (r + 1, f)} \;\textsc{(RC-IncLocal)} \qquad \frac{r > 1}{(r, f) \xrightarrow{\mathrm{dec\_local}} (r - 1, f)} \;\textsc{(RC-DecLocal)}$$

$$\frac{r = 1 \qquad f = 0}{(r, f) \xrightarrow{\mathrm{reuse}} (1, 0)} \;\textsc{(RC-Reuse)} \qquad \frac{r = 1 \qquad f = 0}{(r, f) \xrightarrow{\mathrm{free\_local}} \bot_{\text{freed}}} \;\textsc{(RC-FreeLocal)}$$

$$\frac{r > 0 \qquad f < 2^{16} - 1 \qquad \neg\mathrm{HasInteriorMut}(T)}{(r, f) \xrightarrow{\mathrm{freeze\_enter}} (r, f + 1)} \;\textsc{(RC-FreezeEnter)} \qquad \frac{r > 0 \qquad f > 0}{(r, f) \xrightarrow{\mathrm{freeze\_exit}} (r, f - 1)} \;\textsc{(RC-FreezeExit)}$$

$$\frac{r > 0 \qquad f = 0 \qquad \mathrm{Send}(T)}{(r, f) \xrightarrow{\mathrm{escape\_atomic}} (-r, 0)} \;\textsc{(RC-Escape)} \qquad \frac{r > 0 \qquad f = 0 \qquad \mathrm{PureFrozen}(T)}{(r, f) \xrightarrow{\mathrm{freeze\_perm}} (0, 0)} \;\textsc{(RC-PermFreeze)}$$

$$\frac{r < 0 \qquad r > R_{\text{sat}} \qquad f = 0}{(r, f) \xrightarrow{\mathrm{inc\_atomic}\;(\mathrm{Relaxed})} (r - 1, 0)} \;\textsc{(RC-IncAtomic)} \qquad \frac{r < -1 \qquad f = 0}{(r, f) \xrightarrow{\mathrm{dec\_atomic}\;(\mathrm{Release})} (r + 1, 0)} \;\textsc{(RC-DecAtomic)}$$

$$\frac{r = -1 \qquad f = 0}{(r, f) \xrightarrow{\mathrm{dec\_atomic}\;(\mathrm{Release});\;\mathrm{fence}(\mathrm{Acquire})} \bot_{\text{freed}}} \;\textsc{(RC-FreeAtomic)} \qquad \frac{r = 0 \qquad f = 0}{(0, 0) \xrightarrow{\mathrm{dup/drop/freeze}} (0, 0)} \;\textsc{(RC-Immortal)}$$

$$\frac{r = 1 \qquad f > 0}{(r, f) \xrightarrow{\mathrm{dec\_local/reuse/write}} \mathrm{HALT}} \;\textsc{(RC-DropWhileFrozen)} \qquad \frac{r > 0 \qquad f > 0}{(r, f) \xrightarrow{\mathrm{escape\_atomic/freeze\_perm}} \mathrm{HALT}} \;\textsc{(RC-EscapeWhileFrozen)}$$

$$\frac{r = R_{\text{sat}} \qquad f = 0}{(r, f) \xrightarrow{\mathrm{inc\_atomic}} \mathrm{HALT}} \;\textsc{(RC-AtomicSatHalt)} \qquad \frac{r = I_{\max} \qquad (\neg\mathrm{PureFrozen}(T) \lor f > 0)}{(r, f) \xrightarrow{\mathrm{inc\_local}} \mathrm{HALT}} \;\textsc{(RC-LocalSatHalt)}$$

**规范性禁令与饱和规则**：
1. **严格单调性**：实现 MUST NOT 从 $r < 0$ 迁移至 $r > 0$，MUST NOT 从 $r < 0$ 直接迁移至 `PureFrozen`（$r = 0$）——原子饱和 MUST 触发陷阱而非永生化——且除非 $r = 1 \land f = 0$，否则 MUST NOT 执行原地修改或 `reuse`。
2. **饱和与下溢陷阱**：在 $f = 2^{16}-1$ 时尝试 `RC-FreezeEnter`、在 $f = 0$（$r > 0$）时尝试 `RC-FreezeExit`、在 $r = R_{\text{sat}}$ 时尝试 `RC-IncAtomic`、在 $r = I_{\max}$（$\neg\mathrm{PureFrozen}(T) \lor f > 0$）时尝试 `RC-IncLocal`，或对 $\bot_{\text{freed}}$ 执行任意操作，均 MUST 确定性地触发 `Outcome4::HALT` 陷阱。有符号回绕与永久冻结饱和均被严格禁止。
3. **二等公民 `FrozenView<T>`**：`FrozenView<T>` 要求 `!HasInteriorMut(T)`（`E-MEM-FROZENVIEW-INTERIORMUT`），且 MUST NOT 逃逸出其词法 NLL 借用区域进入堆容器、静态存储、持久化 CPS 帧或返回值（`E-MEM-VIEW-ESCAPE`）。对于 $r \le 0$，freeze enter/exit 为空操作。经 Place Trie 证明互斥的内联结构体字段可绕过整对象 `scoped_freeze_cnt` 阻塞。
4. **`PureFrozen(T)` 闭包**：`PureFrozen(T)` 成立当且仅当 $\mathrm{Send}(T) \land \neg\mathrm{HasLinear}(T) \land \neg\mathrm{HasArena}(T) \land \neg\mathrm{HasInteriorMut}(T) \land \neg\mathrm{HasFinalizer}(T)$（`E-MEM-PUREFROZEN-VIOLATION`）。

### 1.3 唯一性格 $\mathcal{U}$ 与深度唯一性零提升律

定义唯一性格 $\mathcal{U} = \{\bot, \mathbf{Unique}_1, \mathbf{Shared}_\omega\}$，其中 $\bot \sqsubseteq \mathbf{Unique}_1 \sqsubseteq \mathbf{Shared}_\omega$。对任意投影路径 $p = x.f_1.\dots.f_k$：

$$\mathcal{U}_{\text{eff}}(p) \;=\; \bigsqcup_{i=0}^{k} \mathcal{U}(x.f_1.\dots.f_i)$$

当 `never: CowClone`（等价于 `within CowClone(0)`）生效时——在 $Z_A$ 中为强制要求——若 $\mathcal{U}_{\text{eff}}(p) = \mathbf{Shared}_\omega$，编译器 MUST NOT 合成 `CowClone`，且 MUST 以 `E-MEM-PROMOTE-FORBIDDEN` 拒绝编译。

### 1.4 严格线性（$\Box_1$）展开层级、五态 `InitState` / `PlaceTrie` 与 Brandner NLL

| 展开层级 | `UpqNode.meta.UnwindTier` | 适用区域 | 早退与清理义务 |
| :--- | :---: | :--- | :--- |
| **`Tier L-Strict`** | `00 (NoUnwind)` | $Z_A$ 默认；`never: EarlyExit` 块 | 携带未消费活跃 $\Box_1$ 的早退（`?`/`break`/`continue`）将被拒绝（`E-MEM-LINEAR-EARLY-EXIT`）。 |
| **`Tier L-Iso`** | `01 (TypedErr)` | $Z_A$ 允许 / $Z_B$ 同步 | 所有活跃 $\Box_1$ MUST 提供全值、同步、零阻塞、零分配、零 I/O 的 LIFO 清理。 |
| **`Tier L-Adj`** | `10 (BoundedAbort)` | $Z_B$ 持久化 / $Z_C$ 异步 | 清理降级为伴随补偿帧，压入 `CausalFrame` 并按严格 LIFO 顺序排空。 |
| **FFI 防火墙** | `11 (HostPanic)` | 仅限 $Z_C$ 边界 | 捕获外部 panic/展开并折叠为 `Outcome4::HALT`。 |

**完整五态 `InitState` 表示（2-Bit 格 + 正交结构分解）**：
每个 `PlaceTrie` 节点 $p$（含数组投影 `a[*]` 与枚举载荷 `e@Tag.f`）追踪两个严格正交的属性：2-bit 初始化格 $(I_{\text{may}}, U_{\text{may}}) \in \{0,1\}^2$（按位或并；位编码 `I_may = bit 0 (0b01)`，`U_may = bit 1 (0b10)`）以及布尔标志 `partial_moved`（当且仅当子节点非空且异构时为真）。二者共同构成五个互斥且完备的节点状态：
1. **`BOTTOM (0b00, partial_moved=false)`**：不可达 CFG 状态（精确格单位元 $\bot \sqcup x = x$）。
2. **`INIT (0b01, partial_moved=false)`**：确定已初始化（$I_{\text{may}}=1, U_{\text{may}}=0$）。
3. **`UNINIT (0b10, partial_moved=false)`**：确定未初始化或已移出（$I_{\text{may}}=0, U_{\text{may}}=1$）；诊断溯源 `UninitReason { NeverInitialized, MovedOut }` 在格并之外独立追踪，使 `UNINIT(NeverInitialized) ⊔ UNINIT(MovedOut) = UNINIT`（永不误拓宽为 `PARTIAL_MOVED`）。
4. **`MAYBE (0b11, partial_moved=false)`**：控制流分裂态（$I_{\text{may}}=1, U_{\text{may}}=1$）。在 `Tier L-Strict` 与 $Z_A$ $\Box_1$ 资源下，并入 `MAYBE` MUST 以 `E-MEM-LINEAR-SPLIT-STATE` 失败；在 `Tier L-Iso`/`L-Adj` 下，`MAYBE` 分配 1-bit 栈析构标志。
5. **`PARTIAL_MOVED (0b11, partial_moved=true)`**：具有异构子节点的结构分解聚合体；析构递归分解至存活叶节点。

| `a \ b` | `BOTTOM (00)` | `INIT (01)` | `UNINIT (10)` | `MAYBE (11)` |
| :--- | :---: | :---: | :---: | :---: |
| **`BOTTOM (00)`** | `BOTTOM` | `INIT` | `UNINIT` | `MAYBE` |
| **`INIT (01)`** | `INIT` | `INIT` | `MAYBE` | `MAYBE` |
| **`UNINIT (10)`** | `UNINIT` | `MAYBE` | `UNINIT` | `MAYBE` |
| **`MAYBE (11)`** | `MAYBE` | `MAYBE` | `MAYBE` | `MAYBE` |

**耦合 Brandner 64-Loan NLL 数据流与确定性溢出规则**：
- 全局 CFG NLL 是借用冲突检查的唯一事实源（禁止块局部重复检查器）。
- 快路径活跃借用使用 64-bit 位集 `LoanSet::Fast(u64)`（`0..64` 借用，$O(1)$ 位运算），在 `64..1024` 借用时确定性溢出至内联零分配 128 B 位集 `LoanSet::Spilled([u64; 16])`，硬上限 **`MAX_LOANS_PER_FN = 1024`**（`E-MEM-LOAN-LIMIT`）。
- `BorrowKind` 划分为三类互斥枚举 `{Shared, Mut, FrozenView}`。移动或覆写借用持有局部变量时，MUST 在 `LoanKill(s)` 中终止其持有的借用：

$$\mathrm{LoanLiveIn}(s) = \mathrm{LoanGen}(s) \cup (\mathrm{LoanLiveOut}(s) \setminus \mathrm{LoanKill}(s)), \qquad \mathrm{InitIn}(s, p) = \bigsqcup_{r \in \mathrm{pred}(s)} \mathrm{InitOut}(r, p)$$

- 若活跃借用 $\ell$ 借用了 $q$ 且 $p$ 与 $q$ 重叠，则 $\mathrm{InitIn}(s, q) = \mathrm{INIT}$ MUST 成立，且 $s$ MUST NOT 将 $p$ 迁移至 `UNINIT`（`E-MEM-MOVE-WHILE-BORROWED`）。互斥性判定失败报 `E-MEM-DISJOINT-FAIL`。
- 禁止在无即时替换的情况下从抽象数组投影 `ProjElem::Index`（`a[*]`）中移出元素（防止静默兄弟泄漏）。循环回边计算最小不动点（`E-MEM-PARTIAL-LOOP`、`E-MEM-LOOP-BORROW-CONFLICT`）。
- **关键边分裂**：在插入 Perceus `Dec`/`Drop` 前，每条 CFG 关键边 $u \to v$（$\mathrm{out\_deg}(u) > 1 \land \mathrm{in\_deg}(v) > 1$）MUST 分裂为 $u \to w \to v$。
- **两层借用分析边界**：Tier 1 Brandner NLL（`Fast(u64)` + `Spilled([u64; 16])`）在 v1.0 中为规范性标准。未来任何 Tier 2 路径敏感精化（Polonius 风格子集流）仅可作为条件返回假阳性冲突上的更宽松回退，且须保持 Tier 1 健全性与 `MAX_LOANS_PER_FN = 1024`。

**五类析构义务、静态叶析构集与外壳回收**：
在任意清理点 $s$（包括对 `PARTIAL_MOVED` 位置执行显式 `OpCode::Drop` / `OpCode::DropReuse`，此时 MUST 析构存活叶节点并将该位置迁移至 `UNINIT`），每个节点精确产生五类互斥析构义务之一：`NoOp`、`Static`、`Conditional`（1-bit 标志，或在归并不同枚举变体 `e@Tag0` 与 `e@Tag1` 时采用判别式检查的 `EnumDiscriminant`）、`PartialDecomposed`（按 LIFO 析构存活子节点后对 Perceus 堆外壳执行 `FreeShell`），或 `RejectFrozen`（若 `scoped_freeze_cnt > 0` 则触发 `HALT`）。

$$R(s, p) = \begin{cases} \varnothing & \text{if } \mathrm{Init}(s, p) \in \{\mathrm{UNINIT}, \mathrm{BOTTOM}\} \land \neg\mathrm{PartialMoved}(s, p) \\ \{p\} & \text{if } \mathrm{Init}(s, p) = \mathrm{INIT} \land \neg\mathrm{PartialMoved}(s, p) \\ \mathrm{cond\_drop}(\mathrm{flag}(p), p) & \text{if } \mathrm{Init}(s, p) = \mathrm{MAYBE} \land \neg\mathrm{PartialMoved}(s, p) \\ \bigcup_{f \in \mathrm{fields}(p)} R(s, p.f) \;\Vert\; [\mathrm{FreeShell}(p)\text{ if heap shell}] & \text{if } \mathrm{PartialMoved}(s, p) \end{cases}$$

$R(s, p)$ 中的存活叶节点 MUST 按逆声明（LIFO）顺序析构后再调用 `perceus_free_shell(p)`。LIFO 清理期间抛出的次级错误 MUST NOT 覆盖主错误 $E_{\text{primary}}$；它们 MUST 记录于头钉扎 `SuppressedCleanupRing<4>`（前 4 个条目永久钉扎；后续溢出饱和递增 `overflow_count: U32`）。

### 1.5 四域 MECE 分配分类法

Gift Core v1.0 中的每次内存分配均归属**恰好一个**互斥域：
1. **域 1 —— 内联栈（`BoundedVec<T,N>`、`BoundedMap<K,V,N>`、`BoundedSet<T,N>`、`BoundedStr<N>`、标量/结构体）**：零堆分配；允许于 $Z_A$/$Z_B$/$Z_C$；受 Zone A 16 KiB 栈上限约束（§1.6）。`Bounded*` 越界 `insert` MUST 失败关闭返回错误（严禁静默截断/钳位），`try_extend` 在遇 `CapacityError` 时 MUST 保持原子性，且包含 `HasLinear(T)` 元素的 `Bounded*` MUST 禁止隐式 drop-on-clear。
2. **域 2 —— Perceus 托管堆**：值语义引用计数堆（§1.2）；仅 $Z_B$/$Z_C$ 允许分配（`OpCode::Alloc` 与 `CowClone`；$Z_A$ 仅允许对静态 `Unique` 传入值原地修改）。当栈预算充足时，$Z_B$ MAY 将可证不逃逸的词法分配降级为扁平多栈快路径。
3. **域 3 —— 代际 / 拓扑冻结竞技场（`GenerationalArena` / `FrozenTopologyArena`）**：面向 $Z_B$/$Z_C$ 图/ECS/并行负载的非机密句柄寻址竞技场（严禁在此存储 `Secret<T>`）。代数达到 `U32::MAX` 的空闲槽位 MUST 永久退役，而不得阻塞后续分配。
4. **域 4 —— 恒定时间机密池（`SecretArena`）**：全区域中唯一合法的 `Secret<T>` 堆容器（§2.2）。

### 1.6 Zone A 16 KiB 静态栈上限

定义 $\mathrm{ZONE\_A\_STACK\_CEILING} = \min(16{,}384,\; \mathrm{target.thread\_stack\_bytes} / 4)$（嵌入式与 $Z_A$ 默认为 `16 KiB`），并计入保守 ABI 序言/保存寄存器开销 $\mathrm{FRAME\_OVERHEAD} = 64\text{ B}$：

$$\mathrm{FrameBytes}(f) = \mathrm{FRAME\_OVERHEAD} + \sum_{s \in \mathrm{StackSlots}(f)} \mathrm{align\_up}(\mathrm{size\_of}(T_s),\; \mathrm{align\_of}(T_s))$$

$$\mathrm{CumStack}(f) = \mathrm{FrameBytes}(f) + \max_{g \in \mathrm{Callees}(f)} \mathrm{CumStack}(g)$$

对每个 $Z_A$ 函数 $f$：
1. $\mathrm{CumStack}(f) \le \mathrm{ZONE\_A\_STACK\_CEILING}$ MUST 静态成立；违者 MUST 编译失败并报 **`E-MEM-STACK-BOUND`**。
2. 任何未获证尾调用消除（`OpCode::TailCall`）的 $Z_A$ 调用图环路 MUST 以 **`E-MEM-STACK-BOUND`**（及 **`E-EFF-NONTERM`**）失败。
3. 全部四类 ZST（§4.1）在内部贡献精确 `0 B`（`size_of == 0`）。

## 2. 严格 Zone A / B / C 隔离公理与 `SecretArena` 静默

程序执行域构成严格子区域偏序 $Z_A <: Z_B <: Z_C$。

### 2.1 形式化隔离公理

1. **单向依赖公理**：
   $$\frac{\mathrm{Zone}(f) = z_1 \qquad \mathrm{Zone}(g) = z_2 \qquad f \text{ calls } g}{z_2 <: z_1} \;\textsc{(Z-CallOrder)}$$
   $Z_C$ 与 $Z_B$ MAY 调用 $Z_A$；$Z_B$ 仅可通过显式 `port` 契约调用 $Z_C$。$Z_A$ MUST NOT 依赖、调用或捕获任何 $Z_B$ 或 $Z_C$ 效应、`PtrInt`、`port Atomic` 或 `TestOnly` 端口（`E-ZONE-BOUNDARY`、`E-ZONE-PTRINT-FORBIDDEN`）。
2. **非可信入口公理**：
   $$\frac{\mathrm{Zone}(f) = Z_C \qquad \mathrm{Zone}(\text{caller}) \in \{Z_A, Z_B\}}{\mathrm{ReturnType}_{\text{visible}}(f) = \mathrm{Untrusted}\langle T \rangle} \;\textsc{(Z-TaintIngress)}$$
   解包 `Untrusted<T>` 需要显式解析与校验。
3. **机密性与 CT 路由公理**：
   任何签名提及 `Secret<T>` 或函数体调用 `.expose_scoped` 的函数 MUST 唯一路由至恒定时间原生后端（`.text.gift_ct`），MUST NOT 内联进非 CT 调用方，MUST NOT 调用间接函数指针/端口（`E-CT-INDIRECT-CALL`），且 MUST 仅在 `SecretArena`（§2.2）中存储堆分配机密。
4. **演绎完备性闭包（消除未分类态 $\mathbf{U}$）**：
   跨全部 8 个正交系统维度（24 条子轴）的每条计算边界均由全函数 $\tau : \mathcal{B}_{24} \to \{\mathbf{I}, \mathbf{M}, \mathbf{B}\}$ 分类（内部闭环 $\mathbf{I}$、显式缓解 $\mathbf{M}$、硬数学/物理边界 $\mathbf{B}$）：
   - *浮点与单位*：离散/十进制与 SI 单位为 $\mathbf{I}$；IEEE-754 误差包络为 $\mathbf{M}$；实数不可计算性为 $\mathbf{B}$。
   - *侧信道*：指令级 PC/分支恒定时间为 $\mathbf{I}$；微架构瞬态与物理 DPA 为 $\mathbf{M}/\mathbf{B}$。
   - *AI 与概率*：`Untrusted<T>` 与 Belnap 冲突门控为 $\mathbf{M}$；外部模型校准与规范到意图对齐为 $\mathbf{B}$。
   - *弱内存序与实时*：受限 RC11 `{Acquire, Release, AcqRel, SeqCst}` 为 $\mathbf{I}$；硬件 WCET 为 $\mathbf{M}$。
   - *热升级与开放世界 FFI*：双纪元 `EpochLens` / `Wasm-Det` 排空为 $\mathbf{I}$；Zone C 开放世界 FFI 别名/UB 为 $\mathbf{M}/\mathbf{B}$。
   - *对抗性 DoS 与多智能体博弈论（MEV）*：单契约守恒与有界解析/证明配额为 $\mathbf{I}/\mathbf{M}$；无界跨池 MEV 可达性与多智能体机制设计激励相容性显式归类为**硬边界 $\mathbf{B}$**。

### 2.2 `SecretArena` 逐槽位静默状态机与防 DSE 清零

`SecretArena` 通过代际句柄 **`SecretSlotId { index, generation: U64 }`**、逐槽位 `used_len` 追踪（防止尾部零填充泄漏）、逐槽位 `slot_readers` 与全局 `ACTIVE_CT_LEASES` 静默计数器，彻底消除 ABA 写后读与关停 TOCTOU 竞态。每个槽位精确处于四种状态之一：

| 槽位状态 | `in_use` | `slot_readers` | 合法迁移与守卫 |
| :--- | :---: | :---: | :--- |
| **`Free(gen)`** | `false` | `0` | `alloc_secret`（MUST **在竞技场锁内**检查 `!shutting_down` 且 `gen < U64::MAX`）$\to$ `Live(gen + 1, used_len)` |
| **`Live(gen, len)`** | `true` | `0` | `enter_ct_read(id)`（MUST 校验 `in_use && generation == id.generation`）$\to$ `Reading(gen, len, 1)`；`zeroize_slot(id)` $\to$ `Free(gen)`；`quiesce_and_zeroize_all` $\to$ `ShutdownZeroed` |
| **`Reading(gen, len, k > 0)`** | `true` | `k` | `enter_ct_read` $\to$ `Reading(gen, len, k + 1)`；守卫析构 $\to$ `Reading(k - 1)` 或 `Live`；`zeroize_slot` 返回 `ActiveCtReaders(k)` 而不饥饿无关槽位 |
| **`ShutdownZeroed`** | `false` | `0` | 吸收终态：等待全局 `ACTIVE_CT_LEASES == 0`，清零全部槽位，并对后续所有 `alloc_secret` / `enter_ct_read` 调用失败关闭拒绝 |

**防 DSE 清零契约**：
- **原生 `.text.gift_ct` 后端**：MUST 通过易失性存储（`write_volatile`）+ `OpaqueMemoryBarrier()` 清零完整槽位页，辅以 `mlock` / `MADV_DONTDUMP` / `PROT_NONE` 保护页，并在 `_exit(0)` 前完成静默与清零。
- **Safe-Rust VM / 托管运行时（`#![forbid(unsafe_code)]`）**：MUST 清零完整槽位缓冲区、将整个可变切片传入 `black_box(&mut *slice)` 并执行 `compiler_fence(Ordering::SeqCst)` 以抑制死存储消除；规范 MUST 显式区分该 Safe-Rust 屏障与原生 `.text.gift_ct` 硬件辅助清零。

## 3. CALM 单调区域与线性租约并发语义

### 3.1 CALM 单调区域分类（Tier 2 `profile-distributed-ops`）

基于 **CALM 定理**（Hellerstein et al., CACM 2020）与 **有界 Escrow CRDT**（Balegas et al., EuroSys 2015），分布式效应切片划分为三层协调等级：

| 层级 | 静态条件 | 协调下界 | 失败模式 / 升级路径 |
| :--- | :--- | :---: | :--- |
| **Tier 1（单调）** | 效应切片内的每次迁移均静态证明单调（ACI 半格并） | `0 RTT`（无协调） | 任意非单调读/写保守升级至 Tier 3。 |
| **Tier 2（Escrow 有界）** | 非单调数值递减严格保持在本地预分配的 escrow 配额内 | `0 RTT`（配额内） | 动态 escrow 耗尽触发同步 `>= 1 RTT` 补充屏障。 |
| **Tier 3（非单调）** | 一般非单调状态更新或全局不变量检查 | `>= 1 RTT`（显式屏障） | 受 CAP/FLP 分区极限约束（`within` 预算超时 $\to \mathrm{CANCEL}$）。 |

### 3.2 零 `Pin` 线性完成式 I/O（`BufLease<S, N>` 四态 DMA 生命周期）

所有基于完成队列的异步 I/O（`io_uring` / `IOCP`）通过严格线性（$\Box_1$）类型 `BufLease<S, N>`（$S \in \{\mathrm{Idle}, \mathrm{Submitted}, \mathrm{Completed}\}$，静态容量 $N : U_{64}$）彻底消除 `Pin` 与自引用 Future。每个 DMA 缓冲区占据**恰好一个**互斥且完备的生命周期状态：

| DMA 生命周期状态 | 类型 / 运行时表示 | 独占归属者 | 合法迁移 |
| :--- | :--- | :--- | :--- |
| **1. `Owned`** | `BufLease<Idle, N>` 或 `BufLease<Completed, N>` | 用户态（$q = 1$） | 安全读/写、重置为 `Idle`、归还池，或 `submit` $\to$ `InFlight` |
| **2. `InFlight`** | `IoFlight<N>`（持有 `BufLease<Submitted, N>`） | 内核 DMA（仅限 `Tier L-Adj`） | 零用户态指针/切片；终态 CQE $\to$ `Owned`（`Completed`）；取消/超时 $\to$ `Orphaned` |
| **3. `Orphaned`** | `OrphanDmaTable`（$\mathcal{O}$）中的 `(op_token, meta)` | 内核异步取消托管 | 禁止释放；以 $O(1)$ 向 `IORING_OP_ASYNC_CANCEL`/`CancelIoEx` 注册使被取消任务确定性退出；终态 CQE $\to$ `Reclaimed` |
| **4. `Reclaimed`** | 从 $\mathcal{O}$ 移除并归还 Perceus 池（或内核 `do_exit()` 排空） | 缓冲池 / OS 内核 | 终态；仅在观察到终态 CQE（且清除 `IORING_CQE_F_MORE`）或 `SIGTERM` + `_exit(0)` 内核 DMA 排空时进入 |

$$\frac{b :_1 \mathrm{BufLease}\langle \mathrm{Idle}, N \rangle \qquad \mathrm{UnwindTier} = \mathrm{L\text{-}Adj}}{\mathrm{submit}(b) \xrightarrow{\mathrm{io\_submit}(op)} \mathrm{IoFlight}\langle N \rangle\;\text{(}\mathrm{Owned} \to \mathrm{InFlight}\text{)}} \;\textsc{(IO-Submit)}$$

$$\frac{f :_1 \mathrm{IoFlight}\langle N \rangle \qquad \mathrm{CQE}_{\text{terminal}}(op)\;\text{(no } \mathtt{IORING\_CQE\_F\_MORE}\text{)}}{(f, \mathrm{CQE}) \xrightarrow{\mathrm{io\_complete}(op)} \mathrm{BufLease}\langle \mathrm{Completed}, N \rangle\;\text{(}\mathrm{InFlight} \to \mathrm{Owned}\text{)}} \;\textsc{(IO-Complete)}$$

$$\frac{f :_1 \mathrm{IoFlight}\langle N \rangle \qquad \mathrm{cancel}(f)}{\langle f, \mathcal{O} \rangle \xrightarrow{\mathrm{io\_async\_cancel}(op)} \langle \mathrm{CANCEL}, \mathcal{O} \cup \{(op, \mathrm{meta}(f))\} \rangle\;\text{(}\mathrm{InFlight} \to \mathrm{Orphaned}\text{)}} \;\textsc{(IO-OrphanCancel)}$$

$$\frac{(op, m) \in \mathcal{O} \qquad \mathrm{CQE}_{\text{terminal}}(op)}{\langle \mathcal{O}, \mathrm{CQE} \rangle \xrightarrow{\mathrm{reclaim}(m)} \mathcal{O} \setminus \{(op, m)\}\;\text{(}\mathrm{Orphaned} \to \mathrm{Reclaimed}\text{)}} \;\textsc{(IO-OrphanReclaim)}$$

**规范性要求**：
1. 在 `Tier L-Strict` 内持有 `InFlight` `IoFlight<N>` MUST 被拒绝（`E-MEM-DMA-TIER-VIOLATION`）。
2. 当缓冲区处于 `InFlight` 或 `Orphaned` 状态时，用户态不得持有任何指向该缓冲区的裸指针或切片。
3. 发生取消或超时时，运行时 MUST NOT 释放该缓冲区；它 MUST 在 $O(1)$ 时间内将 $(op, \mathrm{meta})$ 注册至 `OrphanDmaTable`（$\mathcal{O}$），且仅在观测到终态 CQE 后迁移至 `Reclaimed`。

### 3.3 `Disjoint Fork-Join`、弱内存序与 `PCT-d` 调度

1. **Octagon 互斥性**：对于访问数组 $A$ 切片 $[l_i, r_i)$ 的 $m$ 个并行分支，编译器 MUST 证明 $0 \le l_i \le r_i \le \mathrm{len}(A)$ 且 $\forall i \neq j.\; (r_i \le l_j) \lor (r_j \le l_i)$（`E-MEM-DISJOINT-FAIL`）。每核累加器 MUST 对齐至 `CACHE_LINE_SIZE`（64B / 128B；跨分支共享发出 `W-MEM-FALSE-SHARING`）。
2. **确定性归并与线性清理**：并行区域 MUST NOT 按值捕获标量 $q=1$ 资源（`E-MEM-PAR-LINEAR-CAPTURE`），且 MUST 插入协作式安全点（禁止在 $Z_C$ 中调用不可中断阻塞 FFI，`E-MEM-FORK-UNINTERRUPTIBLE-FFI`）。当所有 $m$ 个分支汇合后，结果按 $\mathrm{HALT}(3) > \mathrm{CANCEL}(2) > \mathrm{FAIL}(1) > \mathrm{OK}(0)$ 归并，以最小分支索引作为 $E_{\text{primary}}$，其余错误追加至 `SuppressedCleanupRing<4>`，`OK` 兄弟分支的线性载荷按逆索引序 $m-1 \dots 0$ 清理（返回不可恢复的 `Tier L-Strict` `ZstLinear` 须证明所有兄弟分支均无 `FAIL`/`CANCEL`/`HALT`，否则报 `E-MEM-FORK-LINEAR-UNRECOVERABLE`）。
3. **Zone A 确定性归约**：$Z_A$ 中的并行浮点归约 MUST 遵循按输入位置索引的固定平衡二叉树拓扑，保证与核心数 $P$ 无关的逐比特一致结果。
4. **弱内存序边界（RC11 子集）**：
   - $Z_A$ MUST NOT 包含裸原子操作或内存屏障（`E-MEM-ATOMIC-ZONE`）。
   - $Z_B$ 仅允许通过 `port Atomic` 使用原子操作，且内存序严格限定为 $\{ \mathrm{Acquire}, \mathrm{Release}, \mathrm{AcqRel}, \mathrm{SeqCst} \}$（遵循 RC11 的无数据竞争 release-acquire/SC 子集；Lahav et al., PLDI 2017）。永久禁止 `Consume` 与裸 `Relaxed` 同步（`E-MEM-ORDERING-ILLEGAL`）。
5. **`PCT-d` 确定性并发测试**：在 `port Sim` 下，调度器采用 **PCT-$d$**（Burckhardt et al., ASPLOS 2010；默认深度 $d = 3$），为 $n$ 个线程、$k$ 个调度点与深度 $\le d$ 的并发缺陷提供 $\ge 1 / (n \cdot k^{d-1})$ 的理论缺陷检出概率下界。

## 4. `GFABI1` 二进制布局与 C-ABI 跨边界契约

`GFABI1` 与接缝 `S1`–`S4` 中的所有定宽多字节整数字段 MUST 采用**小端（Little-Endian）**字节序。

### 4.1 布局稳定性、`ZERO-PAD-INVARIANT` 与四分 MECE ZST 分区

1. **按声明顺序布局**：通过 `GFABI1` 导出的结构体 MUST 严格按声明顺序与自然 C 对齐布局。跨 `GFABI1` 严禁字段重排与 niche 压缩。
2. **`ZERO-PAD-INVARIANT`**：在任一方向跨越 `GFABI1` 前，每个对齐填充字节与非活跃联合体载荷字节 MUST 显式清零（`0x00`）。
3. **四分 MECE ZST 分区**：零大小类型按重数 $q$ 与 `HasFinalizer` 完备划分为四类：

| ZST 类别 | 重数 $q$ | `HasFinalizer` | 内部栈大小 | `GFABI1` 边界规则 | 擦除阶段 |
| :--- | :---: | :---: | :---: | :--- | :--- |
| **`ZstErased`** | $0$ | `false` | `0 B` | **禁止**（`E-ABI-LINEAR-ZST-FORBIDDEN`） | 早期（Wall-2 Gate 2 之后） |
| **`ZstImmortal`** | $\omega$ | `false` | `0 B` | 1 B `0x00` 哨兵（`size=1, align=1`）+ 空操作 `VWT_v1` | 早期（内部后端） |
| **`ZstFinalized`** | $\omega$ / Affine | `true` | `0 B` | 1 B `0x00` 哨兵（`size=1, align=1`）+ `VWT_v1` 中真实 `drop_fn` | 晚期（LIFO 析构降级之后） |
| **`ZstLinear`** | $1$ ($\Box_1$) | 任意 | `0 B` | **禁止**（`E-ABI-LINEAR-ZST-FORBIDDEN`，含透明包装器） | **晚期擦除**（NLL + `PlaceTrie` + `Tier L-*` + Gate 2 之后） |

4. **Panic 防火墙与 Wasm WIT**：每个 `GFABI1` 入口与出口 MUST 将执行包裹在不可绕过的 Panic 防火墙中，捕获任何外部展开/异常并返回 `Outcome4::HALT`。`GFABI1` 确定性投影至 Wasm Component Model WIT / Canonical ABI。

### 4.2 冻结二进制布局（`Outcome4`、`VWT_v1`、`PWT_v1`）

#### `Outcome4`（24 B，`align = 8`）
所有可失败 `GFABI1` 函数 MUST 通过调用方提供的显式 `OutPtr` 写入 `Outcome4`。入站 `tag >= 4` 或非零 `pad0` MUST 失败关闭为 `HALT(3)`。

| 偏移 | 大小 | 字段 | 类型 / 约束 |
| :---: | :---: | :--- | :--- |
| `0x00` | 1 B | `tag` | `u8`：`0=OK`、`1=FAIL`、`2=CANCEL`、`3=HALT`（`>=4` 非法 $\to$ `HALT`） |
| `0x01` | 7 B | `pad0` | `[u8; 7]`：MUST 全为 `0x00` |
| `0x08` | 8 B | `code_or_meta` | `u64`：错误码 / `ArithFault` 码（`0x0010..0x0015`）或元数据 |
| `0x10` | 8 B | `payload_or_ptr` | `u64`：内联标量载荷或指针 |

#### `VWT_v1` —— 值见证表（64 B，`align = 8`）
跨 `.so`/`.dll` 边界导出的泛型 MUST 降级为显式 `(VWT_v1*, PWT_v1*)` 字典参数。

| 偏移 | 大小 | 字段 | 类型 / 约束 |
| :---: | :---: | :--- | :--- |
| `0x00` | 2 B | `abi_version` | `u16`：MUST 为 `1` |
| `0x02` | 2 B | `cap_flags` | `u16`：Bit0 `IS_SEND`、Bit1 `IS_PURE_FROZEN`、Bit2 `IS_TRIVIAL_COPY`、Bit3 `IS_ZST_IMMORTAL`、Bit4 `HAS_LINEAR`（**跨 `GFABI1` MUST 为 `0`**）、Bit5 `HAS_ARENA`、Bit6 `HAS_INTERIOR_MUT`、Bit7 `HAS_FINALIZER`；Bits 8..15 MUST 为 `0` |
| `0x04` | 4 B | `align` | `u32`：2 的幂对齐值 |
| `0x08` | 8 B | `size` | `u64`：字节大小 |
| `0x10` | 8 B | `stride` | `u64`：数组元素步长 |
| `0x18` | 8 B | `type_id` | `u64`：名义类型指纹 |
| `0x20` | 8 B | `clone_fn` | `u64`：函数指针（`!Copy` 时为空 / `ZstImmortal` 为空操作） |
| `0x28` | 8 B | `drop_fn` | `u64`：函数指针 |
| `0x30` | 8 B | `move_fn` | `u64`：函数指针 |
| `0x38` | 8 B | `zero_pad_fn` | `u64`：强制执行 `ZERO-PAD-INVARIANT` 的函数指针 |

#### `PWT_v1` —— 协议见证表（48 B，`align = 8`）

| 偏移 | 大小 | 字段 | 类型 / 约束 |
| :---: | :---: | :--- | :--- |
| `0x00` | 2 B | `abi_version` | `u16`：MUST 为 `1` |
| `0x02` | 2 B | `flags` | `u16`：MUST 为 `0` |
| `0x04` | 4 B | `method_count` | `u32` |
| `0x08` | 4 B | `super_pwt_count` | `u32` |
| `0x0C` | 4 B | `reserved_zero` | `u32`：MUST 为 `0` |
| `0x10` | 8 B | `trait_id` | `u64` |
| `0x18` | 8 B | `vwt_ptr` | `u64`（`*const VWT_v1`） |
| `0x20` | 8 B | `methods_ptr` | `u64`（`*const fn()`） |
| `0x28` | 8 B | `super_pwts_ptr` | `u64`（`*const *const PWT_v1`） |

### 4.3 冻结核心-扩展 ABI 接缝（`S1`–`S4`）

| 接缝 | 结构 | 大小 / 对齐 | 冻结契约摘要 |
| :---: | :--- | :---: | :--- |
| **`S1`** | **`GFPORT1`** | 96 B / `align=8` | `magic("GFP1")@0`, `version(1)@4`, `op_flags@6`（Bit0 `IDEMPOTENT_RETRY`, Bit1 `READ_ONLY`, Bit2 `DETERMINISTIC_REPLAY`; Bits 3..15 `=0`）, `port_id@8`, `op_id@12`, `req_ptr@16`, `req_len@24`, `resp_cap@28`, `resp_ptr@32`, `resp_len@40`, `budget_count@44`, `budget_ptr@48`, `causal_seq@56`, `outcome(Outcome4)@64..88`, `reserved_zero@88..96=0`。载荷采用置于 Panic 防火墙之后的 `GFCBOR1`。 |
| **`S2`** | **`BudgetEntryV1`** | 24 B / `align=8` | `resource_kind@0`（`1..8` 核心，`0x8000..0xFFFF` 自定义）, `flags@2`（Bits 0..3; Bits 4..15 `=0`）, `pad0@4=0`, `limit@8`, `consumed@16`。核心在返回时 MUST 校验 `resource_kind`、`flags`、`limit` 未变、`pad0 == 0` 且 $\mathrm{consumed}_{\text{before}} \le \mathrm{consumed}_{\text{after}} \le \mathrm{limit}$。 |
| **`S3`** | **`GFC3 EXT_CALL`** | `0b110` 帧 | 通过注入的 `&[ExtCheckerFn]` 分发（空表失败关闭）；步数计入 $16 \cdot (48 + \mathrm{payload\_len})$ 配额；向裁决多路复用器上报 `invoked_ext_mask: u16`。 |
| **`S4`** | **`UpqViewV1`** | 208 B / `align=8` | 只读零拷贝 `#[repr(C)]` 视图（`magic("UPQV")@0`, `version(1)@4`, `flags(0)@6`, `struct_size(208)@8`, `reserved_zero@12=0`, `spine_epoch@16`, `fn_def_id@24`, `32..192` 处 10 × 16B `UpqSliceRef`, `reserved_ext@192..208=0`）。 |

## 5. 失效模式、威胁模型与非目标

1. **开放世界 Zone C 内存破坏**：`GFABI1` 强制保证布局稳定性、零填充、panic 隔离与 `Untrusted<T>` 污点标记，但 $Z_C$ 中未经沙盒隔离的 C/C++ 库仍可能破坏任意进程内存。生产部署 MUST 通过 `RLBox`/`Wasm-Det`（或 `profile-hw-isolation` 下的硬件 `MPK+Seccomp`/`CHERI`）隔离不可信 $Z_C$ 库。
2. **恶意内核 / DMA 硬件故障**：`BufLease<S, N>` 与 `OrphanDmaTable` 在假定操作系统内核（`io_uring`/`IOCP`）合规的前提下防止用户态 DMA 释放后使用。无 IOMMU 隔离的恶意或故障 DMA 硬件位于语言威胁模型之外（硬边界 $\mathbf{B}$）。
3. **弱内存序完备性**：将 $Z_B$ 限制在 `{Acquire, Release, AcqRel, SeqCst}` 避免了凭空值（C++11/RC11 中的 out-of-thin-air 问题），代价是禁止在 $Z_C$ 之外使用纯 `Relaxed` 无锁微优化。
4. **网络分区与精确一次投递**：CALM 分类与 `IdempotencyKey`（MUST NOT 依赖 `code_epoch`）可缓解重试问题，但无法克服有损网络上的两军问题不可能性（硬边界 $\mathbf{B}$）。

## 6. 规范性参考文献

- **Balegas, V., et al.** (2015). *Putting Consistency Back into Eventual Consistency* (Escrow CRDTs). EuroSys 2015.
- **Burckhardt, S., Kothari, P., Musuvathi, M., & Nagarakatte, S.** (2010). *A Randomized Scheduler with Probabilistic Guarantees of Finding Bugs* (PCT-$d$). ASPLOS 2010.
- **Hellerstein, J. M., & Alvaro, P.** (2020). *Keeping CALM: When Distributed Consistency is Easy*. Communications of the ACM 63(9).
- **Lahav, O., Vafeiadis, V., Kang, J., Hur, C.-K., & Dreyer, D.** (2017). *Repairing Sequential Consistency in C/C++11* (RC11). PLDI 2017.
- **Reinking, A., Xie, N., de Moura, L., & Leijen, D.** (2021). *Perceus: Garbage Free Reference Counting with Reuse*. PLDI 2021.
