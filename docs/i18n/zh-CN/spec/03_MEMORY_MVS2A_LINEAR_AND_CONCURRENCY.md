> **语言**: [English](../../../../spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md) | **简体中文**
> *注：本文为英文规范性原件的非规范性简体中文参考译本；如有语义歧义，一律以英文规范性原件为准。*

# 03 · 内存模型、MVS-2A、线性展开与多核异步并发

| 元数据项 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-CLEAN-SPEC-03` |
| **规范版本** | `Gift Core v1.0`（Clean Spec v1.0 SSOT） |
| **规范状态** | `Normative` |
| **适用范围** | 编译器中端（MemIR / Brandner 64-Loan NLL / Place Trie / Octagon）、Perceus / Arena / `SecretArena` / `OrphanDmaTable` 运行时、多核并行原语与 `PCT-d` 确定性并发调度器 |
| **规范用语** | 本文档中的 `MUST`、`MUST NOT`、`REQUIRED`、`SHALL`、`SHOULD`、`MAY` 按 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 解释 |

## 1. MVS-2A 内存模型、四轴正交律与五态 Perceus 运行时

### 1.1 MVS-2A 语义基础与四轴正交律

Gift Core v1.0 采用 **MVS-2A（Mutable Value Semantics — 2-Alias）** 作为统一内存模型：
1. **逻辑值语义**：除显式严格线性资源（$\Box_1$）与受控句柄外，所有复合数据结构在表面语义上表现为独立的值。
2. **物理零拷贝复用**：编译器 `MUST` 通过静态唯一性分析与 Perceus `reuse`，在保持逻辑值语义的前提下将逻辑值更新降级为 $O(1)$ 原位覆写与内存块就地复用。
3. **禁止隐式共享可变性**：语言层 `MUST NOT` 暴露跨别名的隐式共享可变引用。

所有权、存在性、基数与物理别名严格遵循 **四轴正交律**（互不重叠、联合完备）：

| 正交轴 | 值域 | 检查阶段 | 规范类型 / IR | 独立性约束 |
| :--- | :--- | :--- | :--- | :--- |
| **1. 值存在性** | `{Absent, Present}` / `{OK, FAIL, CANCEL, HALT}` | 类型与模式穷尽性 | `T?`、`Outcome4` | 独立于堆引用计数与容器容量 |
| **2. 数据基数** | `0 <= len <= N` | 编译期常量 `N` + 运行期容量检查 | `BoundedVec<T,N>`、`BoundedMap<K,V,N>`、`BoundedSet<T,N>`、`BoundedStr<N>` | 独立于资源重数 $q$ |
| **3. 资源重数 ($q$)** | 半环 $\mathcal{Q} = \{0, 1, \omega\}$ | 静态（类型系统 + `PlaceTrie` + Wall 2 Gate 2） | `Erased`($0$)、`Linear`($1$, $\Box_1$)、`Unrestricted`($\omega$) | $q=1$ 资源静态唯一，绝不进入共享 RC |
| **4. 物理别名 (`rc_word`)** | 5 态 Perceus 状态机 | 静态唯一性格 $\mathcal{U}$ + 运行期 `PerceusHeader` | 有符号 `rc_word: I64/I32` + `scoped_freeze_cnt: U16` | 仅适用于堆分配的 $q = \omega$ 对象 |

### 1.2 五态单调 Perceus 状态机、32-bit 饱和律与 `FrozenShared`

每个 Perceus 托管堆对象头固定为 **64-bit 目标 16 字节**（`rc_word: I64 @0..8` + `scoped_freeze_cnt: U16 @8..10` + `hdr_flags: U16 @10..12` + `type_tag_or_vwt_idx: U32 @12..16`）及 **32-bit / `Wasm-Det` 目标 8 字节**（`rc_word: I32 @0..4` + `scoped_freeze_cnt: U16 @4..6` + `hdr_flags: U16 @6..8`）。所有 Perceus 堆对象在任意运行期时刻 `MUST` 处于以下 **5 个互斥且穷尽的状态** 之一：

| 状态名称 | 头字段谓词 | 并发与原子性规则 | 允许的原位写 / `reuse` / 转移 |
| :--- | :--- | :--- | :--- |
| **1. `LocalUniqueUnfrozen`** | `rc_word == 1 && scoped_freeze_cnt == 0` | 仅归属创建线程；非原子算术指令 | **唯一**允许原位修改与 `reuse` 的状态；可 `free_local -> Freed`、`inc_local`、`freeze_enter`、`escape_atomic`、`freeze_perm` |
| **2. `LocalSharedOrFrozen`（含 `FrozenShared`）** | `rc_word >= 1 && (rc_word > 1 \|\| scoped_freeze_cnt > 0)` | 仅归属创建线程；非原子算术指令。当 `scoped_freeze_cnt > 0` 时处于 `FrozenShared` 子态 | **禁止**原位修改与 `reuse`；`escape_atomic` 与 `freeze_perm` 仅当 `scoped_freeze_cnt == 0` 合法；`rc_word == 1 && scoped_freeze_cnt > 0` 时执行 `dec_local` `MUST` 触发 `Outcome4::HALT` |
| **3. `EscapedAtomic`** | `RC_ATOMIC_SAT_LIMIT <= rc_word <= -1 && scoped_freeze_cnt == 0` | 已跨线程共享；真实计数 `ref_count = -rc_word`。克隆 `fetch_sub(1, Relaxed)`，丢弃 `fetch_add(1, Release)` 并在 `-1 -> 0` 前执行 `Acquire` 栅栏后释放 | **禁止**原位修改、`reuse`、回退至 `rc_word > 0` 或直接吸收为 `PureFrozen`；`freeze_enter`/`freeze_exit` 为 no-op |
| **4. `PureFrozen`** | `rc_word == 0 && scoped_freeze_cnt == 0` | 永久只读吸收终态；克隆、丢弃、冻结进出均为零开销 No-Op | **禁止**一切写入、`reuse` 与释放（违者 `Outcome4::HALT`） |
| **5. `Freed`（$\bot_{\text{freed}}$）** | 已回收终态 | 不可访问内存块 | 任何后续操作均属 `UseAfterDrop` / `DoubleDrop`，`MUST` 触发 `Outcome4::HALT` |

- **单调转移律与冻结阻塞**：仅允许 `(>0, f=0) -> (<0, 0)`（要求 `Send(T)`）与 `(>0, f=0) -> (==0, 0)`（要求 `PureFrozen(T)`）。在 `scoped_freeze_cnt > 0` 时尝试 `escape_atomic`、`dec_local(r=1)`、`write` 或 `reuse` `MUST` 确定性触发 `Outcome4::HALT`。`(<0)` `MUST NOT` 回退至 `(>0)` 或转入 `(==0)`（杜绝并发 UAF）。
- **`PureFrozen(T)` 静态封闭定理**：对应 `02` §5.1 第 5 能力轴，`PureFrozen(T)` 成立当且仅当 **`Send(T) ∧ !HasLinear(T) ∧ !HasArena(T) ∧ !HasInteriorMut(T) ∧ !HasFinalizer(T)`**；泛型路径在单态化前与跨 `.so` VWT 边界 `MUST` 要求 `T by PureFrozen`，违者报告 **`E-MEM-PUREFROZEN-VIOLATION`**。
- **32-bit 与 64-bit 饱和溢出保护（禁止静默回绕与原子永生化）**：
  - 定义 **`RC_ATOMIC_SAT_LIMIT_32 = I32::MIN / 2 = -1_073_741_824`**（32-bit / `Wasm-Det`）与 **`RC_ATOMIC_SAT_LIMIT_64 = I64::MIN / 2`**（64-bit）。
  - 非原子本地段触达 `I_MAX` 时：若满足 `PureFrozen(T) && scoped_freeze_cnt == 0` 则转入 `PureFrozen (0, 0)`；否则确定性触发 `Outcome4::HALT`。
  - 原子负区间触达 `RC_ATOMIC_SAT_LIMIT` 时：`MUST` 直接触发 `Outcome4::HALT`，严禁回绕，严禁将饱和的 `EscapedAtomic` 对象降级为 `PureFrozen` 永生化。
  - `scoped_freeze_cnt` 触达 `U16::MAX` 继续 `freeze_enter`，或在 `0` 上执行 `freeze_exit`：`MUST` 确定性触发 `Outcome4::HALT`（严禁在 `U16::MAX` 饱和为永久冻结）。

### 1.3 作用域只读共享：`FrozenView<T>` 与饱和 `scoped_freeze_cnt`

1. **二等非逃逸性**：`FrozenView<T>` 受词法作用域与 NLL 借用区域严格约束，`MUST NOT` 存入堆容器、静态存储、持久续体帧或作为返回值逃逸（违者报告 **`E-MEM-VIEW-ESCAPE`**）。
2. **饱和作用域冻结计数 `scoped_freeze_cnt: U16`**：`FrozenView<T>` 构造 `MUST` 满足 `!HasInteriorMut(T)`（违者报 **`E-MEM-FROZENVIEW-INTERIORMUT`**），跨线程 `Fork-Join` 借用额外要求 `Send(T)`。对 `rc_word > 0` 对象创建 `FrozenView<T>` 时，`scoped_freeze_cnt` 递增 `+1`（进入 `FrozenShared` 态），NLL 借用终止点递减 `-1`。跨 `Fork-Join` 只读共享时：若 `rc_word > 0`，由父线程在 fork 前持有 `scoped_freeze_cnt >= 1`（因此禁止 `(>0)->(<0)`），子线程严禁写对象头；若已处于 `rc_word <= 0`，递增/递减为 no-op。不相交内联子字段写（如对 `x.a` 取 `FrozenView` 同时独占可变写 `x.b`）由 Place Trie 静态证明不相交，绕过整对象 `scoped_freeze_cnt` 阻塞。

### 1.4 `never: CowClone`、唯一性格 $\mathcal{U}$ 与深度唯一零升级律

1. **零静默副本契约**：模块或函数可声明 **`never: CowClone`**（等价于 **`within CowClone(0) { ... }`**）；Zone A 默认隐式强制生效。Zone A 仅允许对外部传入且静态唯一的 Perceus 值执行原位写，严禁在 Zone A 内执行堆分配（`OpCode::Alloc`）或隐式 `CowClone`。
2. **唯一性抽象格 $\mathcal{U}$**：$\mathcal{U} = \{\bot, \mathbf{Unique}_1, \mathbf{Shared}_\omega\}$，$\bot \sqsubseteq \mathbf{Unique}_1 \sqsubseteq \mathbf{Shared}_\omega$。
3. **深度唯一零升级律**：路径 $p = x.f_1.\dots.f_k$ 的有效唯一性为 $\mathcal{U}_{\text{eff}}(p) = \bigsqcup_{i=0}^{k} \mathcal{U}(x.f_1.\dots.f_i)$。当 $\mathcal{U}_{\text{eff}}(p) = \mathbf{Shared}_\omega$ 且受 `never: CowClone` 约束时，编译器 `MUST NOT` 自动插入 `CowClone` 将共享升级为唯一，而 `MUST` 拒绝编译并报告 **`E-MEM-PROMOTE-FORBIDDEN`**。

### 1.5 四域互斥内存分配分类与 Zone A 16 KiB 静态栈上限

Gift Core v1.0 中每一次内存分配 `MUST` 归属以下 **4 个互斥且穷尽的分配域** 之一：

1. **域 1 — 内联栈域（`BoundedVec<T,N>`、`BoundedMap<K,V,N>`、`BoundedSet<T,N>`、`BoundedStr<N>`、标量与聚合体）**：零堆分配；允许用于 Zone A/B/C。`Bounded*` 越界插入 `MUST` 失败关闭返回错误（严禁静默夹紧下标），批量追加失败 `MUST` 保持原子无部分修改。含线性元素（`HasLinear(T)`）的 `Bounded*` 严禁通过隐式 `clear`/`truncate` 静默丢弃元素，必须通过显式线性消费接口排空。
2. **域 2 — Perceus 托管堆域**：遵循 §1.2 五态 `rc_word` 状态机；堆分配仅限 Zone B/C（Zone B 可在逃逸分析证明词法非逃逸且满足栈预算时启用零堆分配的词法栈上快路径作为语义等价优化）。
3. **域 3 — 世代与拓扑冻结竞技场域（`GenerationalArena` / `FrozenTopologyArena`）**：仅限非机密数据（严禁承载 `Secret<T>`），用于 Zone B/C 句柄寻址图/ECS/并行计算；空闲槽世代触达 `U32::MAX` 时 `MUST` 永久退役该槽位而非阻塞空闲链表；进入 `Disjoint Fork-Join` 前通过词法 `FrozenTopologyArena` 冻结拓扑。
4. **域 4 — 常量时间机密内存池（`SecretArena`）**：全区域中 `Secret<T>` 堆存储的**唯一合法容器**（见 §4.3）。

**Zone A 16 KiB 静态栈上限（`E-MEM-STACK-BOUND`）**：
定义 Zone A 静态栈上限 $\mathrm{ZONE\_A\_STACK\_CEILING} = \min(16{,}384,\; \text{target.thread\_stack\_bytes} / 4)$（嵌入式与默认 Zone A 上限为 `16 KiB`，保守栈帧头开销 $\mathrm{FRAME\_OVERHEAD} = 64\text{ B}$）：

$$\mathrm{FrameBytes}(f) = \mathrm{FRAME\_OVERHEAD} + \sum_{s \in \mathrm{StackSlots}(f)} \mathrm{align\_up}(\mathrm{size\_of}(T_s),\; \mathrm{align\_of}(T_s))$$

$$\mathrm{CumStack}(f) = \mathrm{FrameBytes}(f) + \max_{g \in \mathrm{Callees}(f)} \mathrm{CumStack}(g)$$

对任意 Zone A 函数 $f$：
- `MUST` 静态满足 $\mathrm{CumStack}(f) \le \mathrm{ZONE\_A\_STACK\_CEILING}$，否则编译失败并报告 **`E-MEM-STACK-BOUND`**；
- 未经证明尾调用消除（`OpCode::TailCall`）的 Zone A 调用图环路 `MUST` 报告 **`E-MEM-STACK-BOUND`**（及结构终止错误 **`E-EFF-NONTERM`**）；
- 所有零大小类型（`ZstErased`、`ZstImmortal`、`ZstFinalized`、`ZstLinear`）在内部栈帧计费中 `MUST` 精确贡献 **`0 B`**。

## 2. 严格线性资源（$\Box_1$）、早退分层与 NLL 静态展开

### 2.1 严格线性资源（$\Box_1$）三层早退展开分层

| 分层 | 适用区域 | 早退合法性 | 清理/回滚约束与静态证明义务 |
| :--- | :--- | :--- | :--- |
| **`Tier L-Strict`** | Zone A 默认核心区；声明 `never: EarlyExit` 的关键协议块 | **严禁任何早退** | 存在活跃未消费 $\Box_1$ 资源时，任何未先显式消费该资源的早退路径（`?` / `break` / `continue`）均 `MUST` 编译期拒绝（**`E-MEM-LINEAR-EARLY-EXIT`**） |
| **`Tier L-Iso`** | Zone A 同步许可区；Zone B 同步纯逻辑区 | 允许同步早退 | 所有在途 $\Box_1$ 资源 `MUST` 提供经静态验证的**全函数、同步、零阻塞、零堆分配、零外部 I/O** 清理原语；编译器静态生成确定性 LIFO 清理块 |
| **`Tier L-Adj`** | Zone B 持久化效应区；Zone C 异步/并发区 | 允许异步早退与取消 | 跨越异步挂起点或外部副作用的资源清理降级为伴随补偿帧压入 `CausalFrame`；早退或取消时 `MUST` 按严格 LIFO 顺序执行补偿回滚并排空 |

> **与 `04` 号规范 `UpqNode.meta.UnwindTier` 精确映射**：`Tier L-Strict` $\leftrightarrow$ `NoUnwind (00)`、`Tier L-Iso` $\leftrightarrow$ `TypedErr (01)`、`Tier L-Adj` $\leftrightarrow$ `BoundedAbort (10)`（伴随 `UnwindEdge` 侧表）、Zone C FFI 防火墙 $\leftrightarrow$ `HostPanic (11)`。

### 2.2 完整 5 态 `InitState` 格、`PlaceTrie` 与 Brandner 64-Loan NLL 溢出规则

1. **完整 5 态 `InitState`（2-bit 格 + 正交结构分解轴）**：
   每个 `PlaceTrie` 节点维护两项严格正交的状态：2-bit 初始化格 $(I_{\text{may}}, U_{\text{may}}) \in \{0,1\}^2$（按位或汇合，位序 `I_may = bit 0 (0b01)`、`U_may = bit 1 (0b10)`）与布尔结构分解标志 `partial_moved: Bool`（仅当存在非空异构子节点时为真），共同构成 **5 个互斥且完备的可观测节点状态**：
   - **`BOTTOM (0b00, partial_moved=false)`**：不可达控制流态（格汇合单位元，满足 $\bot \sqcup x = x$，杜绝 `Trap`/`Return` 死路径污染汇合）；
   - **`INIT (0b01, partial_moved=false)`**：必然已初始化（$I_{\text{may}}=1, U_{\text{may}}=0$）；
   - **`UNINIT (0b10, partial_moved=false)`**：必然未初始化或已整体移出（$I_{\text{may}}=0, U_{\text{may}}=1$）；诊断溯源 `UninitReason { NeverInitialized, MovedOut }` 独立于格运算保存，因此 `UNINIT(NeverInitialized) ⊔ UNINIT(MovedOut) == UNINIT`（绝不误升格为部分移出）；
   - **`MAYBE (0b11, partial_moved=false)`**：控制流分叉导致的条件初始化态（$I_{\text{may}}=1, U_{\text{may}}=1$）；对 `Tier L-Strict` 与 Zone A 严格 $\Box_1$ 资源 `MUST` 报 **`E-MEM-LINEAR-SPLIT-STATE`**，对普通值及 `Tier L-Iso`/`L-Adj` $\Box_1$ 分配 1-bit 栈上 Drop Flag；
   - **`PARTIAL_MOVED (0b11, partial_moved=true)`**：聚合体存在异构子节点（至少一个子字段已初始化且至少一个子字段未初始化/已移出），其析构 `MUST` 递归展开至叶子节点。

   | `a \ b` | `BOTTOM (00)` | `INIT (01)` | `UNINIT (10)` | `MAYBE (11)` |
   | :--- | :---: | :---: | :---: | :---: |
   | **`BOTTOM (00)`** | `BOTTOM` | `INIT` | `UNINIT` | `MAYBE` |
   | **`INIT (01)`** | `INIT` | `INIT` | `MAYBE` | `MAYBE` |
   | **`UNINIT (10)`** | `UNINIT` | `MAYBE` | `UNINIT` | `MAYBE` |
   | **`MAYBE (11)`** | `MAYBE` | `MAYBE` | `MAYBE` | `MAYBE` |

2. **Brandner 64-Loan NLL 快路径与 1024-Loan 确定性溢出规则**：
   - **唯一借用检查器**：函数级全局 CFG 数据流 NLL 是所有借用冲突与预算检查的唯一真相来源，严禁并存按基本块重置的重复局部检查器。
   - **64-Loan 快路径与 `[u64; 16]` 内联溢出**：活跃借用集 `LoanSet` 在 `0..64` 活跃借用区间采用单字 64-bit 位图 `Fast(u64)`（$O(1)$ 位运算）；超过 64 时确定性溢出至零堆分配的固定内联 128B 位集 `Spilled([u64; 16])`，单函数硬上限 **`MAX_LOANS_PER_FN = 1024`**（超限报 **`E-MEM-LOAN-LIMIT`**）。
   - **三类互斥借用与持有者移出击杀**：`BorrowKind` 严格划分为 `{Shared, Mut, FrozenView}`；移动或覆盖持有借用的局部变量 `MUST` 将其所持借用纳入 `LoanKill(s)`。
   - **数据流耦合方程**：
     $$\text{LoanLiveIn}(s) = \text{LoanGen}(s) \cup (\text{LoanLiveOut}(s) \setminus \text{LoanKill}(s)), \qquad \text{InitIn}(s, p) = \bigsqcup_{r \in \text{pred}(s)} \text{InitOut}(r, p)$$
     若活跃借用 $\ell$ 借用路径 $q$ 且 $p$ 与 $q$ 前缀重叠，则 `MUST` 满足 $\text{InitIn}(s, q) = \text{INIT}$ 且 $s$ `MUST NOT` 将 $p$ 迁移至 `UNINIT`（**`E-MEM-MOVE-WHILE-BORROWED`**）；不相交借用失败报 **`E-MEM-DISJOINT-FAIL`**。
   - **关键边切分（Critical Edge Splitting）**：发射 Perceus `Dec`/`Drop` 前，对任意满足 `out_deg(u) > 1 && in_deg(v) > 1` 的关键边 $u \to v$，`MUST` 自动切分插入合成空基本块 $u \to w \to v$，防止在未入支路径上误析构。
   - **部分移动、索引禁移与循环回边**：
     - 移出结构体子路径 $p.f$ 将其置 `UNINIT(MovedOut)` 并触发祖先重算（若所有兄弟均为 `UNINIT`/`BOTTOM` 则祖先降为 `UNINIT`，否则置 `partial_moved = true`）；写入 $p.f$ 后恢复 `INIT`，全部直接子节点恢复 `INIT` 时清除 `partial_moved`。
     - **禁止抽象索引移出**：严禁对数组抽象投影 `ProjElem::Index`（`a[*]`）执行不带替换的移出（避免误标其余元素 `a[1..n]` 为已移出导致内存/线性资源泄漏）。
     - **循环回边**：沿回边 $u \to h$ 求最小不动点，若移出后在回边未重建且被后续读取或属 $\Box_1$ 则报 **`E-MEM-PARTIAL-LOOP`**；若借用跨迭代与写/移冲突则报 **`E-MEM-LOOP-BORROW-CONFLICT`**。
   - **两层借用分析分层**：Tier 1 Brandner NLL（`Fast(u64)` + `Spilled([u64; 16])`）为 v1.0 规范必选；未来 Tier 2 路径敏感细化（Polonius 风格）仅可作为更宽松的回退，严禁削弱 Tier 1 健全性或突破 `MAX_LOANS_PER_FN = 1024` 上限。

### 2.3 五类析构义务、静态叶子析构集 $R(s, p)$ 与 `perceus_free_shell`

在任意清理点 $s$（含显式 `OpCode::Drop` / `OpCode::DropReuse` 作用于 `PARTIAL_MOVED` 位置时，必须先释放存活叶子再将位置置 `UNINIT`，严禁将显式 `Drop` 误判为非法读取），每个 `PlaceTrie` 节点产生以下 **5 类互斥析构义务** 之一：
1. **`NoOp`**：`state ∈ {BOTTOM, UNINIT}` 且 `!partial_moved`；
2. **`Static`**：`state == INIT` 且 `!partial_moved`（整体析构 `p`）；
3. **`Conditional`**：`state == MAYBE` 且 `!partial_moved`（1-bit 栈 Drop Flag 条件析构；枚举多变体载荷汇合 `e@Tag0` vs `e@Tag1` `MUST` 发射基于判别式的 **`EnumDiscriminant`** 析构而非两个独立标志）；
4. **`PartialDecomposed`**：`partial_moved == true`，递归按逆声明序（LIFO）发射所有存活子节点的析构义务，若 `p` 为 Perceus 堆容器外壳则紧随其后发射 **`FreeShell`（`perceus_free_shell(p)`）**；
5. **`RejectFrozen`**：当 `state.i_may()` 且目标对象 `scoped_freeze_cnt > 0` 时拒绝释放（运行期触发 `Outcome4::HALT`）。

$$R(s, p) = \begin{cases} \varnothing & \text{if } \text{Init}(s, p) \in \{\text{UNINIT},\text{BOTTOM}\} \land \neg\text{PartialMoved}(s, p) \\ \{p\} & \text{if } \text{Init}(s, p) = \text{INIT} \land \neg\text{PartialMoved}(s, p) \\ \text{cond\_drop}(\text{flag}(p), p) & \text{if } \text{Init}(s, p) = \text{MAYBE} \land \neg\text{PartialMoved}(s, p) \\ \bigcup_{f \in \text{fields}(p)} R(s, p.f) \;\Vert\; [\text{FreeShell}(p)\text{ if heap shell}] & \text{if } \text{PartialMoved}(s, p) \end{cases}$$

部分移出 Perceus 堆容器前 `MUST` 保证对象处于 `LocalUniqueUnfrozen` 态（`never: CowClone` 下静态 $\mathcal{U}_{\text{eff}}(p)=\mathbf{Unique}_1$，Zone B/C 可经动态唯一性检查 + `CowClone` 分离外壳）；`perceus_free_shell(p)` 仅当 `rc_word == 1 && scoped_freeze_cnt == 0` 或 `rc_word == -1`（先执行 `Acquire` 栅栏）时安全回收外壳内存块，`MUST NOT` 二次析构已移出字段。

### 2.4 100% 确定性 LIFO 析构全序与 `SuppressedCleanupRing<4>`

- 同块局部绑定与聚合体字段 `MUST` 严格按初始化/声明逆序（LIFO）析构。
- 当主路径已携带主错误 $E_{\text{primary}}$ 而 LIFO 清理链产生次级错误时，运行时 `MUST NOT` 覆盖主错误或触发 Abort，而 `MUST` 将次级错误写入挂载于 `CausalFrame` 的 **`SuppressedCleanupRing<4>`**（Head-Pinned 头钉固策略：前 4 条次级错误永久钉固于 `entries[0..4]`，后续仅饱和递增 `overflow_count: U32`）。

## 3. 零 `Pin` 线性完成型异步 I/O（`BufLease<S, N>` 四态 DMA 生命周期）

Gift Core v1.0 彻底废除 `Pin` 与自引用状态机。所有完成型异步 I/O（Linux `io_uring` / Windows `IOCP`）使用严格线性类型（$\Box_1$）**`BufLease<S, N>`**（静态容量边界 `N: U64`，类型级状态 `S ∈ {Idle, Submitted, Completed}`），其物理 DMA 缓冲遵循 **4 个互斥且穷尽的生命周期状态**：

| DMA 生命周期态 | 对应类型 / 运行时结构 | 所有权归属 | 允许的操作与合法转移 |
| :--- | :--- | :--- | :--- |
| **1. `Owned`** | `BufLease<Idle, N>` 或 `BufLease<Completed, N>` | 用户态排他线性所有（$q=1$） | 可安全读写缓冲、重置为 `Idle`、归还缓冲池，或经 `submit` 转移至 `InFlight` |
| **2. `InFlight`** | `IoFlight<N>`（内部封装 `BufLease<Submitted, N>`） | 内核 DMA 排他所有（仅限 `Tier L-Adj`） | 用户态零原始指针/切片访问；正常收割终态 CQE -> `Owned`（`Completed`）；取消/超时 -> `Orphaned` |
| **3. `Orphaned`** | `OrphanDmaTable` 中的 `(op_token, meta)` 条目 | 内核取消在途托管 | 严禁释放缓冲；任务在 $O(1)$ 登记并提交内核异步取消（`IORING_OP_ASYNC_CANCEL` / `CancelIoEx`）后确定性退出；仅收割终态 CQE -> `Reclaimed` |
| **4. `Reclaimed`** | 已脱管并归还 Perceus 缓冲池（或内核退出回收） | 缓冲池 / OS 内核 | 终态（仅在观测到无 `IORING_CQE_F_MORE` 的终态 CQE，或 `SIGTERM` 经 `_exit(0)` 由内核 `do_exit()` 同步排空全部在途 DMA 后进入） |

1. **`Submit` 排他移交内核（严禁进入 `Tier L-Strict`）**：提交原语按值消费 `BufLease<Idle, N>` 并返回 `IoFlight<N>`，其效应行强制归属 `Tier L-Adj`（禁止在 `Tier L-Strict`/`NoUnwind` 块内持有在途 `IoFlight<N>`，违者报 **`E-MEM-DMA-TIER-VIOLATION`**）。
2. **`OrphanDmaTable` 取消托管**：任务取消或超时时，`MUST NOT` 释放飞行中缓冲区；运行时 `MUST` 在 $O(1)$ 时间将 `(op_token, meta)` 登记入 **`OrphanDmaTable`** 并提交内核异步取消，被取消任务随即确定性退出。
3. **终态 CQE 唯一归还律**：仅当事件循环收割到对应 `op_token` 的终态 CQE（无 `IORING_CQE_F_MORE` 且内核已完全释放 DMA 引用）后，方可离开 `InFlight` / `Orphaned` 状态。在 `SIGTERM` 退出路径中（见 `05` §5.3），`Ring_Wal` 完成 `fdatasync` 后调用 `_exit(0)` 进入内核 `do_exit()`，由操作系统内核同步取消并等待进程全部在途 `io_uring`/IOCP DMA 结束后再回收页表，与 `LEAK_ON_EXIT + _exit(0)` 完全兼容，零 DMA UAF 风险。

## 4. 真多核 `Disjoint Fork-Join`、弱内存序与 `SecretArena` 静默清零

### 4.1 Octagon 不相交证明、缓存行对齐与 `Arena` 拓扑冻结

1. **Octagon 不相交证明**：对 $m$ 个并行分支访问切片区间 $[l_i, r_i)$，编译器利用 Octagon 域静态证明边界安全 $0 \le l_i \le r_i \le \text{len}(A)$ 与两两不相交 $(r_i \le l_j) \lor (r_j \le l_i)$；失败报 **`E-MEM-DISJOINT-FAIL`**。
2. **缓存行对齐防伪共享**：每核累积器与分片元数据 `MUST` 对齐 `CACHE_LINE_SIZE`（x86_64/标准 ARM64 为 64B，大行宽平台为 128B）；若静态检测到跨分支写入同一缓存行，发射 **`W-MEM-FALSE-SHARING`**。
3. **`Arena` 拓扑冻结**：进入并行区域前施加词法作用域 `FrozenTopologyArena<T>`（期间禁止 `alloc`/`dealloc`/`reset`），提供 **`split_slots_mut`**（连续区间不相交切分）与 **`with_disjoint_mut`**（离散句柄槽位唯一性校验后同时授予独占可变借用）。
4. **Zone A 固定二叉树浮点归约**：并行 `F32`/`F64` 归约 `MUST` 按输入下标决定固定平衡二叉树结合拓扑，保证在任意核心数下逐比特完全一致。
5. **Fork-Join 确定性 `Outcome4` 归并格、安全点协作取消与线性载荷清理**：并行区域禁止按值捕获外部标量 $q=1$ 资源或跨分支切分同一 `BufLease<S, N>`（**`E-MEM-PAR-LINEAR-CAPTURE`**）；所有子任务 `MUST` 插入协作式安全点轮询并在 Zone C 禁止不可中断阻塞 FFI（**`E-MEM-FORK-UNINTERRUPTIBLE-FFI`**）。全部 $m$ 个分支归队（并将所有在途 `IoFlight<N>` 移交 `OrphanDmaTable`）后，按静态分支下标 `0..m-1` 依严格偏序 `HALT(3) > CANCEL(2) > FAIL(1) > OK(0)` 归并，同级取最小下标为 `E_primary`，其余非 `OK` 错误写入 `SuppressedCleanupRing<4>`；若整体非 `OK`，按逆下标 `m-1..0` 清理所有 `OK` 分支线性返回载荷（若任意分支返回无清理原语的 `Tier L-Strict` `ZstLinear`，则所有兄弟分支 `MUST` 静态证无 `FAIL`/`CANCEL`/`HALT`，违者报 **`E-MEM-FORK-LINEAR-UNRECOVERABLE`**）。

### 4.2 弱内存序硬件硬界

- **Zone A 严禁裸原子操作**：Zone A `MUST NOT` 包含任何裸原子变量、原子 RMW 或内存栅栏（违者报 **`E-MEM-ATOMIC-ZONE`**）。
- **Zone B `port Atomic` 最小合法序集**：跨线程原子操作仅允许经 `port Atomic` 执行，合法内存序严格限定为 **`{Acquire, Release, AcqRel, SeqCst}`**。
- **硬性禁令**：永久禁止 `Consume` 内存序，永久禁止向语言层暴露裸 `Relaxed` 内存序用于跨线程同步（违者报 **`E-MEM-ORDERING-ILLEGAL`**）。

### 4.3 `SecretArena` 四态静默栅栏与抗死存储消除（Anti-DSE）清零

`SecretArena` 是 `Secret<T>` 堆缓冲的唯一合法容器（`GenerationalArena` 严禁承载机密数据）。每个机密槽位使用带 64-bit 世代计数器的句柄 **`SecretSlotId { index, generation }`** 防范 ABA 与清零后误读，并记录精确有效长度 `used_len`（杜绝末尾零填充泄漏）与槽位级读计数 `slot_readers`，严格遵循 **4 态槽位状态机**：

| 槽位状态 | `in_use` | `slot_readers` | 合法转移与拒绝条件 |
| :--- | :---: | :---: | :--- |
| **`Free(gen)`** | `false` | `0` | `alloc_secret`（**须在互斥锁内检查 `!shutting_down` 且 `gen < U64::MAX`**）-> `Live(gen + 1, used_len)` |
| **`Live(gen, len)`** | `true` | `0` | `enter_ct_read(id)`（须校验 `in_use && generation == id.generation`）-> `Reading(gen, len, 1)`；`zeroize_slot(id)` -> `Free(gen)`；`quiesce_and_zeroize_all` -> `ShutdownZeroed` |
| **`Reading(gen, len, k > 0)`** | `true` | `k` | `enter_ct_read` -> `Reading(gen, len, k + 1)`；读守卫析构 -> `Reading(k - 1)` 或 `Live`；`zeroize_slot` 返回活跃读拒绝错误（不阻塞无关槽位） |
| **`ShutdownZeroed`** | `false` | `0` | 吸收终态：先等待全局 `ACTIVE_CT_LEASES == 0` 静默栅栏并清零全部槽位，此后一切 `alloc_secret`/`enter_ct_read` 均失败关闭 |

**抗 DSE 清零保真律**：
- **原生 `.text.gift_ct` 后端**：`MUST` 使用挥发写入（`write_volatile`）逐字节覆写全槽缓冲并紧随 `OpaqueMemoryBarrier()`，配合 `mlock` / `MADV_DONTDUMP` / `PROT_NONE` 保护页，且在进程退出 `_exit(0)` 前等待 `ACTIVE_CT_LEASES == 0` 完成全池清零。
- **安全 Rust 托管运行时（`#![forbid(unsafe_code)]`）**：在覆写全槽后 `MUST` 对整个可变切片施加 `black_box(&mut *slice)` 并紧随 `compiler_fence(Ordering::SeqCst)`，以阻止编译期死存储消除；规范明确区分该软件级清零与原生 `.text.gift_ct` 硬件级保护的边界。

## 5. `CausalFrame` 单步纯转移方程与 `PCT-d` 确定性并发

### 5.1 `CausalFrame` 单步纯转移方程

所有 Zone B/C 结构化并发任务均在可序列化的 `CausalFrame` 上下文中推进，单步执行遵循确定性纯函数转移方程：

$$\text{step} : (\text{CausalFrame},\; \text{Event}) \longrightarrow (\text{CausalFrame}',\; [\text{EffectCmd}],\; \text{Outcome4})$$

每帧携带 `task_id: U64`、`epoch_id: U64`、`logical_clock: U64`、`rng_state: ChaCha12State`、`suppressed: SuppressedCleanupRing<4>` 与 32B `causal_hash_blake3`。任何两台机器从同一 `GSP2` 快照出发按同一 `GFTREC01` 事件序列执行 $\text{step}$，其输出 `CausalFrame'` 与 `causal_hash_blake3` `MUST` 逐比特全等。

### 5.2 `PCT-d` 确定性并发测试调度

在 `port Sim` 确定性仿真模式下，并发调度器默认采用基于优先级变更深度 $d$ 的 **`PCT-d`（Probabilistic Concurrency Testing）** 算法：
- 给定确定性种子与深度参数 $d$（默认 $d = 3$），调度器为每个任务分配确定性初始优先级，并在 $d-1$ 个随机选定的调度点降低当前最高优先级任务的优先级；
- 保证对深度不超过 $d$ 的并发缺陷具有可量化理论发现下界 $\ge 1 / (n \cdot k^{d-1})$，且任意发现的并发死锁或竞态均可通过 `ddmin_dst` 自动缩减并落盘为 `tests/regressions/*.gftr`。
