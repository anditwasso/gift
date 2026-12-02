> **语言**: [English](../../../../reference/GLOSSARY_AND_TERMINOLOGY_CONSTITUTION.md) | **简体中文**

# Gift 术语表与术语宪章

> **规范状态**：唯一权威术语标准  
> **适用范围**：规范证明层级体系（`T0`–`T3`）、形式化模拟与等价定义、A–Z 技术术语表以及全仓库禁用行话强制规则。  
> **RFC 2119 约定**：本文中的 **MUST**、**MUST NOT**、**REQUIRED**、**SHOULD**、**SHOULD NOT** 与 **MAY** 依 RFC 2119 及 RFC 8174 解释。

## 1. 证明层级宪章（`T0 / T1 / T2 / T2.5 / T3` 与历史 `L1 / L2 / L2.5 / L3` 统一）

### 1.1 历史 `L2.5` 术语漂移的消解

早期仓库文档曾包含三种互不兼容的 `L2.5` 定义：(a) 通过 Aeneas 执行的机械 Rust 到 Lean 源码提取，(b) 翻译验证，以及 (c) Rust 与 Lean 之间 28 个线常量的逐字节比对。将字面常量检查称为 `L2.5` 或“翻译验证”属于术语虚高，**严格禁止**。

所有规范、Lean 4 模块头（`[Evidence: ...]`）、Rustdoc 注释与状态台账 **MUST** 使用由[核验与证明矩阵](../concepts/VERIFICATION_AND_PROOF_MATRIX.md)统管的统一学术保证分类体系。若因交叉引用出现历史 `L*` 标签，**MUST** 严格遵守如下映射：

- 层级 `T0` —— **常量与模式一致性**（历史别名 `L0-Parity`，*绝非 `L2.5`*）：自动化脚本逐字节检查 Rust 源码（`gift-tcb-core`、`gift-verdict-mux`）与 Lean 规范（`TcbWireConstants.lean`）之间线常量、操作码、位掩码及域分离标签的一致性。它确立字面常量零漂移；并**不**证明任何 Rust 函数的语义精化、功能正确性、内存安全或翻译验证。状态：**Active**（已核验 28/28 线常量）。
- 层级 `T1` —— **抽象机械化模型**（历史别名 `L1`）：对抽象语言、类型/效应、内存、IR 或协议模型的独立 Lean 4 形式化，要求零 `sorry`、零 `admit`，仅使用标准 Lean 公理（`propext`、`Classical.choice`、`Quot.sound`）。它确立*设计模型*自身的内在数学一致性与健全性；并**不**证明 Rust 编译器、运行时或 TCB 实现精化该 Lean 模型。状态：**Active**（机械化 Lean 4 证明库）。
- 层级 `T2` —— **独立证书核验**（历史别名 `L2`）：从 Wall 1 机械导出逐产物证明证书（`GFC3-v1 Raw`）或线级见证，并由气隙隔离的 Wall 2 微内核（`gift-verifier` + `gift-verdict-mux`）故障关闭地独立核验。它确立*每个受检产物*验证条件相对于 Wall 2 核验器 TCB 的健全性；并**不**核验 Wall 1 编译器自身或证明未经认证的编译遍之间的全链语义保持。状态：**Partial**（Gate 1 GFC3 核心已在线；Gates 2–4 端到端接线追踪于 `OPEN_GAPS.md`）。
- 层级 `T2.5` —— **机械化源码到证明提取**（历史别名 `L2.5`，*严格保留*）：将具体可执行 Rust MIR（如经由 Charon/Aeneas）机械翻译为纯函数式 Lean 4 定义，并附带针对 `T1` 规范的机检精化证明。它确立*实际 Rust 实现*（如 `gift-tcb-core`）相对于 Lean 规范的机检功能正确性；并**不**核验 `rustc`/LLVM 从 Rust MIR 到目标机器码的降级。状态：**OPEN — 尚未宣称**。
- 层级 `T3` —— **认证编译 / 机检翻译验证**（历史别名 `L3`）：从 `.gift` 源码操作语义经由全部优化遍直至发射目标机器码的端到端机检语义精化（CompCert / CakeML / 已验证翻译验证标准）。它确立完整源码到二进制语义保持（以硬件与 ISA 模型假设为前提）；并**不**消除硬件侧信道、物理故障或未形式化的人类意图错误。状态：**OPEN — 尚未宣称**。

### 1.2 证明层级声明的硬规范规则

1. **零常量一致性虚高**：任何执行跨语言常量比对的文件、脚本或注释 **MUST** 标注为 `[Evidence: T0 Constant Parity]`，**MUST NOT** 描述为 `L2.5`、`Translation Validation` 或 `Rust-to-Lean Semantic Equivalence`。
2. **强制 Lean 模块头标签**：`proofs/lean4/` 中的每个 `.lean` 模块 **MUST** 在其 `/-! ... -/` 头部声明显式证据标签（如 `[Evidence: T1 Abstract Model]` 或 `[Evidence: T0 Constant Parity]`），并包含列出*未证明事项*的 `## Non-Goals` 章节。
3. **证据格与反洗白律**：保证层级构成严格全序：
   $$\text{Proven} \;>\; \text{Dst} \;>\; \text{Trust}$$
   任何组件 **MUST NOT** 将 `Dst`（确定性仿真测试）或 `Trust`（未核验/FFI）裁决私自升级为 `Proven`（`E-VER-LAUNDER`）。

## 2. 形式化模拟与等价关系分类体系

为防止规范、Lean 4 证明与编译器文档混用本质迥异的语义关系，作者 **MUST** 严格区分源标记迁移系统 $S = (\Sigma_S, s_0, \to_S)$ 与目标系统 $T = (\Sigma_T, t_0, \to_T)$ 之间的如下六种关系：

| 关系 | 形式化定义 | 方向性 | 可观测范围 | 强制命名 | 禁止误用 |
| :--- | :--- | :---: | :--- | :--- | :--- |
| **前向模拟**（`ForwardSim`） | $\exists \mathcal{R} \subseteq \Sigma_S \times \Sigma_T$ 使得 $(s_0, t_0) \in \mathcal{R}$ 且 $\forall s, s', t, e.\; s \mathcal{R} t \land s \xrightarrow{e}_S s' \implies \exists t'.\; t \xrightarrow{e}^*_T t' \land s' \mathcal{R} t'$（外加终态保持）。 | 单向（$S \to T$） | 可观测事件 $e$ 与退出码 | `ForwardSimulation` / `ForwardSim` | **MUST NOT** 命名为 `Bisimulation` 或 `Equivalence`。（注：在 `DeterministicLts T` 下，`ForwardSim` 经 Leroy 2009 §2.1 蕴含后向轨迹包含，但 **MUST** 显式声明为导出推论。） |
| **后向模拟**（`BackwardSim`） | $\exists \mathcal{R}$ 使得来自关联状态的目标每一步 $t \xrightarrow{e}_T t'$ 均可由源端推导 $s \xrightarrow{e}^*_S s'$ 匹配（附带接收性/进展条件）。 | 单向（$T \to S$） | 可观测事件 $e$ 与退出码 | `BackwardSimulation` / `BackwardSim` | 目标非确定时 **MUST NOT** 与 `ForwardSim` 混为一谈。 |
| **双模拟**（`Bisim`） | 关系 $\mathcal{R}$ 同时满足：$\mathcal{R}$ 是前向模拟（$S \to T$）**且** $\mathcal{R}^{-1}$ 是后向模拟（$T \to S$）。 | 双向（$S \leftrightarrow T$） | 完整分支与可观测轨迹结构 | `Bisimulation` / `WeakBisimulation` | 除非在具体语义上同时显式证明了前向与后向转移义务，否则 **MUST NOT** 使用。 |
| **值等价** | 对所有终止输入 $x$，$\text{eval}_S(x) = v \iff \text{eval}_T(x) = v$。 | 外延 | 仅最终返回值 | `ValueEquivalence` | **MUST NOT** 宣称其保持副作用、陷阱、非终止或时序/泄漏轨迹。 |
| **可观测轨迹等价** | 在全部外部 I/O、陷阱与效应事件（含发散轨迹）上 $\text{Traces}(S) = \text{Traces}(T)$。 | 双向 | 外部 I/O、陷阱与效应事件 | `TraceEquivalence` | 除非轨迹字母表包含 `(pc, mem_addr, branch)` 泄漏事件，否则 **MUST NOT** 与恒定时间泄漏等价混淆。 |
| **代价等价 vs. 代价精化** | **代价等价**：$\text{cost}_T(x) = \text{cost}_S(x)$（精确刻/分配恒等）。**代价精化**：$\text{cost}_T(x) \le \text{cost}_S(x)$（单调上界，Calf/AARA 意义）。 | 等式 vs. 偏序（$\le$） | 刻数、燃料、堆分配或泄漏画像 | `CostEquivalence` vs. `CostRefinement` | 优化遍确立的是**代价精化**（$\le$）而非代价等价（$=$）。恒定时间单元要求**泄漏轨迹等价**（对公开等价输入 $\text{Leak}(x_1) = \text{Leak}(x_2)$），而非仅值等价。 |

**诚实建模规则**：在 Lean 4 中形式化机器或 ALU 语义时，按位运算（`ctXor`、`ctOr`、移位）**MUST** 在 `BitVec N` 上建模（或显式声明为未解释函数）。**禁止**用整数算术（`|a| - |b|` 或 `a + b`）近似按位运算。

## 3. 规范技术术语表（A–Z）

### A
- **AARA（自动摊还资源分析）**：基于定次（$d \le 2$）二项式基线性规划（Hoffmann, Aehlig & Hofmann, TOPLAS 2012）的势能法静态代价分析，用于推导堆分配或燃料刻的多项式上界。
- **Anti-Vacuity（反空真，`REQ_ANTI_TAUT` / `OP_ANTI_TAUT`）**：确保契约前置条件可满足的核验要求，防止 `false => P` 虚妄证明任意后置条件 `P`。
- **ASI（自动分号插入 —— 三律续行）**：无需显式 `;` 词元（`E-LEX-NO-SEMI`）、在 LF 边界插入虚拟分隔符（`VS`）的确定性词法规则，由三条 LL(1) 可判定续行律统管。

### B
- **`Bitemporal<T>`**：将**有效时间**（领域事实在现实世界成立的时间）与**事务/系统时间**（事实在单调 `epoch_id` 下被记录的时间）配对的不可变双时间线值包装器。支持确定性时点审计、不篡改已提交历史的追溯调整，以及跨受监管账本与临床记录的逐比特 `GSP2`/`GFTREC01` 重放。

### C
- **CALM 定理与 Escrow CRDT**：逻辑单调性即一致性定理（Hellerstein et al., CACM 2020）结合有界 Escrow CRDT（Balegas et al., EuroSys 2015），将分布式操作划分为 `0 RTT` 单调、`0 RTT` 有界托管或 `>= 1 RTT` 同步（`EpochBarrier`）层级。
- **跨层因果四元组（`gift.causal_quadruple.v1`）**：由 `giftc inspect --export-causal-quadruple` 导出的确定性内容寻址 JSONL 记录 `(L0 Intent AST/Span, L1 Mid-IR & Constraints, L2 Proof/MARCO-MUS Counterexample, L3 Physical Cost Profile)`，用于可观测性与训练管线。另见**双监管者因果四元组**。
- **恒定时间单元（`.text.gift_ct`）**：包含 `CryptoSecret`（`Secret<T>`）操作的已编译代码段，受 `G-CT-1..G-CT-7` 程序计数器、内存地址、陷阱预言机与余数非干扰检查（`gift-mk-crypto-ct`）、无分支 ALU 降级及 CI 关系核验（BINSEC/Rel、`dudect`）约束。
- **`Crdt<S>`**：由满足交换律、结合律与幂等律（$a \sqcup b = b \sqcup a$、$(a \sqcup b) \sqcup c = a \sqcup (b \sqcup c)$、$a \sqcup a = a$）的有界并半格状态 `S` 参数化的无冲突复制数据类型。依据 CALM 定理支持 `0 RTT` 无协调复制，并与 `HoldLease<Q>` 配对在无全局锁下维持有界托管不变量。
- **`CryptoSecret` vs. `PrivacyPhi`**：敏感数据域的 MECE 划分：
  - **`CryptoSecret`（`Secret<T>`）**：受硬件/微架构非干扰约束的底层密码密钥、MAC 密钥、随机数与令牌——局限在锁页、不可转储的 `SecretArena` 内存中，专属路由至 `DirectCtNative`（`.text.gift_ct`），禁止跨越 `GFABI1`（`E-ABI-SECRET-EXPORT`）与持久化（`E-SEC-PC-PERSIST`），并在析构时执行防优化擦除。
  - **`PrivacyPhi`**：受目的限制、同意/保留纪元、审计日志脱敏及信封加密碎纸约束的高层受监管个人、临床或支付数据（如 HIPAA PHI、GDPR PII、PCI-DSS）——在显式策略门禁下可持久化于加密 `GSP2` 存储中，无需对每个业务字段执行 `.text.gift_ct` 无分支 ALU 降级。
- **CSpace（`CapHandle`）**：宿主运行时中受 seL4 启发、按 `(slot_idx: u32, generation: u32)` 索引的不可伪造能力表，在 C-ABI 边界替代调用方自述的能力位掩码。

### D
- **`decide` 空洞（`OpCode::DecideHole`）**：在 IR 中保留期望类型、词法绑定与支配 `path_constraints` 的一等类型化合成空洞。由求解器消解为四种状态（`Unique`、`Ambiguous`、带 MARCO MUS/MCS 的 `Unsat` 或 `FuelExhausted`）。生产构建故障关闭地拒绝全部未闭合 `DecideHole` 节点。
- **Direct-IR 双通道架构**：以直接从 `GPQ-SSA`（经由原生编码器、Cranelift 或 Wasm32）发射目标机器码为主执行路径、以 `Rust-0` 源码发射作为可选可审计弹出通道的编译策略。
- **确定性仿真测试（DST）**：使用虚拟单调时钟、确定性 PRNG 与故障注入对并发及分布式 Gift 程序进行种子受控执行，产出 `Dst` 级证据（`Proven > Dst > Trust`）。
- **双监管者因果四元组**：在 `gift.causal_quadruple.v1` 之上的扩展溯源契约，将两条正交监管平面合一进单条内容寻址记录：(1) **技术核验监管者**（`L0` 意图 AST/`GFTSPAN1`、`L1` 中间 IR 与 MVS-2a/效应约束、`L2` `GFC3-v1` 证明或 MARCO-MUS 反例、`L3` 物理 AARA/代价画像）；(2) **领域合规监管者**（策略见证、`GFTREC01` 执行轨迹、`Bitemporal<T>` 审计纪元与 `VerdictMux` 证据层级）。

### E
- **证据格**：严格保证偏序 `Proven > Dst > Trust`。违规触发 `E-VER-LAUNDER`。

### F
- **故障关闭（Fail-Closed）**：安全不变量，要求任何未识别操作码、保留标志位、截断帧、过期预算或缺失密码学签名一律立即拒绝，绝不静默降级或放行。

### G
- **`GFABI1`**：面向跨语言互操作的规范声明序结构体布局与 C-ABI 调用约定规范，强制 `ZERO-PAD-INVARIANT` 及 `ZstImmortal` 边界与内部字段的 1 字节 `0x00` 物化。
- **`GFC3-v1 Raw`**：冻结的二进制证明证书格式（48 字节小端头部、拓扑 Term DAG、显式长度输入子句，以及包含 Hinted-RUP、`EQ_CHAIN`、`FARKAS_I256`、`ANTI_TAUT` 与 `RES_CONS` 的 8 操作码线性证明流），由 `gift-tcb-core` 核验。
- **`GFCAS2-Pkg`**：钉扎精确源码摘要、依赖图与已声明效应上限的内容寻址包锁与能力清单格式。
- **`GFI2-GUA`**：对规范化公共函数签名、泛型参数、效应行、分区、契约及线标类型求哈希得到的规范公共接口摘要，用于支撑健全的 Salsa 风格增量早截断。
- **`GFTSPAN1`**：跨越优化遍保留并嵌入编译产物（`.gift_span`、`__GIFT,__span`、`.gftspan`、Wasm `"gift_span"`）的二进制源码跨度溯源表（`16B` 头部 + `N x 8B` 字节跨度 + 可选多文件索引）。
- **`GFTREC01`**：经认证的二进制飞行记录器与确定性回归轨迹帧格式（`32B` 文件头 + `48B` 链式帧头 + `GFCBOR1` 载荷 + `32B` `tail_chain_blake3`）。
- **`GPQ-SSA`（`UpqNode`）**：Gift 统一的 16 字节（`align(16)`）SSA 中间表示主干，在热节点中编码操作码、Zone、`UnwindTier`、重数等级与操作数索引，并配合冷 SoA 侧表。

### H
- **`HoldLease<Q>`**：严格线性（$\Box_1$，重数 $q = 1$）的托管或预留能力令牌，由守恒量 `Q`（货币、库存、配额或有界托管 CRDT 切片）参数化。通过从可用余额原子扣减进入持有状态而创建，且 **MUST** 在每条 CFG 路径上通过 `commit` 或 `release` 精确消费一次，从而在无泄漏冻结与无双花下保证精确守恒（`E-MEM-LINEAR-EARLY-EXIT`）。

### J
- **$\mathbf{JPI}_5$（五元组联合主类型推导）**：在单次不动点内计算 $(\tau, q, \varepsilon, \phi, \kappa)$ 的 Rank-1 类型推导——单态类型、重数等级、效应/错误行、八边形精化后置条件与负能力向量。

### M
- **MARCO MUS / MCS**：在不可满足契约或 `decide` 空洞上枚举最小不可满足子集（MUS —— 不可约冲突约束）与最小修正子集（MCS —— 放宽后恢复可满足性的最小子句集）的算法（Liffiton et al., Constraints 2016）。
- **MVS-2a（双轴可变值语义）**：将写时复制值语义与 Perceus 引用计数复用及严格线性/仿射重数追踪结合的内存模型，消除垃圾回收停顿与显式生命周期语法。

### O
- **可观测性对称性**：架构定律，要求每一项编译器隐藏机制（Perceus `InPlaceReuse` vs. `CowFallback`、整数位宽收窄、结构体紧凑排布、冷路径外提、CALM 纪元屏障）均经由单一权威源通过 `GFTSPAN1` 确定性投影至 LSP `inlayHint`、MCP 工具及 CLI `--export-causal-quadruple`。
- **`Outcome4` vs. `UnwindTier`**：运行时结果值与编译期回滚机制的 MECE 分离：
  - **`Outcome4`**：运行时四态结果半格（`OK(0) ⊑ FAIL(1) ⊑ CANCEL(2) ⊑ HALT(3)`），跨 `GFABI1` 物化为经调用方 `OutPtr` 写入的固定 24 字节（`align = 8`）记录。编码操作返回了*什么*（`FAIL` 表示经 `?` 传播的可恢复类型化错误，`CANCEL` 表示协作取消/预算耗尽，`HALT` 表示 `ArithFault 0x0010..0x0015` 或 Zone C Panic Firewall 捕获的确定性陷阱）。
  - **`UnwindTier`**：编译期 2-bit IR 元数据字段（`UpqNode.meta.UnwindTier`），控制线性资源（$\Box_1$）与栈帧在早退时*如何*清理：`NoUnwind (00)` ↔ `Tier L-Strict`（Zone A 默认；携带活跃 $\Box_1$ 早退以 `E-MEM-LINEAR-EARLY-EXIT` 拒绝）、`TypedErr (01)` ↔ `Tier L-Iso`（同步零分配 LIFO 清理）、`BoundedAbort (10)` ↔ `Tier L-Adj`（`CausalFrame` 上带 `SuppressedCleanupRing<4>` 的异步/持久化 LIFO 补偿帧），以及 `HostPanic (11)` ↔ Zone C FFI Panic Firewall。

### P
- **`PageLease<4096>`**：`BufLease<S, 4096>`（`S ∈ {Idle, Submitted, Completed}`）的严格线性（$\Box_1$，重数 $q = 1$）特化，授予单个 4 KiB 页对齐 DMA/存储缓冲区的独占所有权。防止在途 `io_uring`/IOCP/NVMe 页 I/O 期间的用户态别名，并保证取消时由 `OrphanDmaTable` 托管直至终结完成事件归还该页。
- **Perceus 三态头**：堆对象元数据对 `(rc_word: i64, scoped_freeze_cnt: u16)`，仅允许严格单调状态转移：局部正引用计数（`r > 0`）、逃逸原子负引用计数（`r < 0`）与永久冻结吸收态（`r == 0`，仅当 `f == 0` 且类型为 `PureFrozen` 时合法）。原地复用合法当且仅当 `r == 1 && f == 0`。
- **`PlaceTrie`**：验证同步可变投影互不别名的层次化路径不相交静态分析器。
- **`PolyZone`**：分区多态签名，其有效执行分区解析为调用方分区与其实例化效应行端口的最小上界（$\sqcup$）（`Zone A <: Zone B <: Zone C`）。使纯泛型组合子与领域辅助函数在以空效应调用时运行于 Zone A（`core_m0`），而在传入带效应 `port` 参数时无缝提升至 Zone B/C，实现零代码重复与零新增关键字。
- **`PureFrozen`**：结构不可变性能力，保证类型满足 `Send(T) ∧ !HasLinear(T) ∧ !HasArena(T) ∧ !HasInteriorMut(T) ∧ !HasFinalizer(T)` 并可安全跃迁至永久共享态 `rc_word == 0`。

### R
- **`Rust-0`**：由 16 条静态一致性规则统管、零 `#[allow(...)]` 抑制的 `#![no_std]` / `#![forbid(unsafe_code)]` Rust 2024 源码弹出目标。

### S
- **`S1–S4` 接缝**：隔离核心与扩展平面的四道永久冻结 ABI 接缝（`spec/07` §5）：
  - **`S1`（`GFPORT1`）**：96 字节（`align = 8`）端口调用帧，在 Panic Firewall 保护下携带 `op_flags`、`GFCBOR1` 载荷指针、`BudgetEntryV1` 切片指针、`causal_seq` 与 24 字节 `Outcome4`。
  - **`S2`（`BudgetEntryV1`）**：24 字节（`align = 8`）单调资源预算描述符（`resource_kind` `1..8` 覆盖 `CPU_FUEL`、`HEAP_BYTES`、`IO_OPS`、`IO_BYTES`、`LOGICAL_TIME_NS`、`PROOF_STEPS`、`SPAWN_TASKS`、`GFTREC_BYTES`，外加 `0x8000..=0xFFFF` 自定义项），在返回时由核心检查（`consumed_before <= consumed_after <= limit`）。
  - **`S3`（`GFC3-v1 Raw EXT_CALL`, `0b110`）**：只读依赖注入的扩展核验器切片（`&[ExtCheckerFn]`），对 `gift-tcb-core` 保持零反向依赖，按 `16 * (48 + payload_len)` 步数配额计费并经由 `invoked_ext_mask: u16` 审计（`E-MUX-EXT-MASK`）。
  - **`S4`（`UpqViewV1`）**：208 字节（`align = 8`）`#[repr(C)]` 只读零拷贝视图，跨动态库边界暴露 `GPQ-SSA` 模块的 10 个 SoA 切片。
- **`Secret<T>`**：`CryptoSecret` 的表层类型，将密码学材料局限在 `SecretArena`（受保护、锁页、不可转储内存）与 `.text.gift_ct` 恒定时间代码单元中。
- **选择性控制（Selective Control）**：语言设计原则，将面向人类的表层语法极简化（21 个冻结关键字）以表达意图、契约与边界，同时在可观测性对称性下将机械表示选择委托给编译器。

### T
- **`T0–T3` 证明层级**：第 1 节规范定义的统一四级（外加 `T2.5`）保证体系（`T0` 常量与模式一致性、`T1` 抽象机械化模型、`T2` 独立证书核验、`T2.5` 机械化源码到证明提取、`T3` 认证编译 / 翻译验证）。

### U
- **`UnwindTier`**：参见 **`Outcome4` vs. `UnwindTier`**。

### V
- **`VerdictMux`（`tcb/gift-verdict-mux`）**：气隙隔离的 Wall-2 聚合器，汇总来自全部 4 个核验门禁的 `SealedGateReport` 回执，强制统一的 `artifact_sha256` 绑定、互异的 `GateId` 覆盖及故障关闭的 `OverallVerdict` 计算。

### W
- **Wall 1（不受信任的生产者平面）**：编译器（`giftc`）、优化器、SMT/组合求解器、LSP/MCP 服务器、代码生成器与宿主运行时。允许在特性门控后使用经审计的第三方依赖；被 Wall 2 视为不受信任。
- **Wall 2（独立可信计算基 —— TCB）**：气隙隔离、零外部依赖、`#![no_std]`（库 crate）、`#![forbid(unsafe_code)]`、SLOC 受控的独立核验器（`gift-tcb-core`、`gift-verdict-mux`、`gift-verifier` 与 12 个领域微内核 `tcb/gift-mk-*`）。

### Z
- **Zone A（纯确定性核心区）**：全函数、可终止、确定性、兼容 `#![no_std]` 的领域逻辑，零环境 I/O、零 `ptr2int`、严格 `decide`，具备完整 `GFC3-v1` 核验资格。
- **Zone B（托管应用与效应编排区）**：带有显式代数效应（`port`/`handle`）、结构化并发、有界 I/O 能力及 DST 核验的通用应用逻辑。
- **Zone C（隔离 FFI 与硬件适配器平面）**：严格隔离的边界层，划分为两个 MECE 子平面：
  - **`ZoneC-Safe`**：纯 `#![forbid(unsafe_code)]` Gift 或安全 Rust 2024 宿主胶水，强制 `Untrusted<T>` 入口校验、`CapHandle` 授权、`MXCSR`/`FPCR` 卫生与 `GFABI1` Panic Firewall（`Outcome4::HALT`）。
  - **`ZoneC-UnsafeFFI`**：经审计的 `unsafe` 原生 FFI、OS 系统调用、硬件 MMIO/DMA 与驱动绑定（如 `gift-secret-mem`、`gift-ffi-bridge` 或 `trusted_native.lock` 钉扎的原生库），局限在 Level 0 SFI（`RLBox`/`Wasm-Det`）、Level 1 硬件隔离（`MPK + Seccomp`/`CHERI`）或 `IsolatedPool` IPC 之后，并在 `VerdictMux` 中单调降级为 `Trust`。

## 4. 全仓库禁用行话与替换策略

所有活跃文档（`README.md`、除 `docs/archive/` 与 `docs/adr/superseded/` 外的 `docs/`、`spec/`、`proofs/` 及 `crates/`）**MUST** 通过自动化专业性 lint 检查（`PROF-01`–`PROF-14`）。活跃文件、文件名、公共符号与发射代码注释中 **禁止** 出现以下术语类别：

| 类别 | Lint 规则 | 禁用内容模式 | 批准的规范替换 |
| :--- | :---: | :--- | :--- |
| **内部冲刺与战役日记** | `PROF-01` | 编号冲刺/战役标识符、并行执行轨道 ID、内部评审轮次编号或按时间顺序的工作项标签 | 发布版本号（`v0.2.0`、`v1.0`）或具体子系统/不变量名称（如 `GPQ-SSA Optimization Tests`）。 |
| **过时代号与提交快照** | `PROF-01` | 已退役的内部工作区代号、旧数字测试套代号、临时草案版本标签或规范散文中的裸旧提交哈希 | `Dual-Wall Workspace DAG`（来自 `Cargo.toml` 的实际 crate 数）、`Conformance Suite` 或语义化发布标签。 |
| **营销与自封赞美词** | `PROF-02` | 自我吹嘘的质量形容词、炒作缩写、宏大宣言标题或非正式 crate 目录绰号 | 可证伪技术名称：`multi_target_codegen_spec`、`rust0_emitter`、`RUST0_AUDIT_MAX_BPS`、`audited_crate_catalog`、`compiler_algebra`。 |
| **非 RFC-2119 口语修辞** | `PROF-02` | 戏剧化或口语化祈使句、医疗/外科手术比喻或非正式俚语 | RFC 2119 规范用语：`MUST`、`MUST NOT`、`normative invariant`、`remediation target`、`split-brain fault`。 |
| **本地宿主 / 沙箱路径** | `PROF-03` | 开发者工作站绝对路径或临时容器工作区路径（用户主目录、CI 暂存根目录、构建沙箱前缀） | 仅使用仓库相对路径（`spec/06_VERIFICATION_AND_WALL2_TCB.md`）。 |
| **证明层级虚高** | `PROF-04` | 将跨语言常量一致性脚本标注为 `L2.5` 或 `Translation Validation` | `T0 (Constant & Schema Parity)`（`verify_tcb_constant_parity.py`）。将 `T2.5`/`L2.5` 严格保留给机械化 Rust 到 Lean 提取（当前未闭合）。 |
| **模拟关系误标** | `PROF-05` | 将单向 `ForwardSim` 模块命名为双模拟或完全等价 | `AbstractForwardSimulation`（并在未在具体后端实例化时显式说明）。 |
| **混合语言主干** | `PROF-06`, `PROF-07` | 在 `crates/**/*.rs`、`proofs/**/*.lean` 或规范英文 `docs/` 中混入非英文散文 | 规范主干保持纯技术英文；译本专属放置于 `docs/i18n/<locale>/`。 |
| **非 RFC-1574 Rustdoc 开头** | `PROF-10` | 祈使句或填充式 Rustdoc 开头（`/// This function computes ...`、`/// Compute ...`、`/// Decode ...`） | 第三人称单数动词短语：`/// Computes ...`、`/// Decodes ...`、`/// Verifies ...`。 |
