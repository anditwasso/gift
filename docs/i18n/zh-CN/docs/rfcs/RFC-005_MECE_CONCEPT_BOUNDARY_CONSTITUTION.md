> **语言**: [English](../../../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) | **简体中文**

# RFC-005：双轴 MECE 概念边界宪法

| 元数据 | 值 |
| :--- | :--- |
| **RFC 编号** | `RFC-005` |
| **状态** | 规范性宪法（`Gift Core v1.0`） |
| **适用范围** | 全部 10 大架构支柱（`spec/`、`spec/machine/`、`crates/`、`tcb/`、`bin/`、`proofs/lean4/`、`docs/`） |
| **规范性用语** | `MUST`、`MUST NOT`、`SHALL`、`SHOULD` 与 `MAY` 均按 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 解释 |
| **可视化架构图** | [`G30：双轴 MECE 概念边界宪法`](../../../../diagrams/mmd/G30_mece_boundary_constitution.mmd) · [`架构图目录（L0–L2）`](../diagrams/DIAGRAM_CATALOG_L0_L2.md) |

## 1. 宗旨与宪法总则

编程语言规范或编译器工作区中的每一项架构缺陷，归根结底都源于两类边界失效之一：同级概念之间的归属重叠，或单一概念内部存在未封闭的边界情形。本 RFC 将 Gift 永久性的**双轴 MECE（相互独立、完全穷尽）概念边界宪法**确立为所有规范、IR 模式、运行时契约、验证器内核及文档的强制验收门禁。十大支柱边界划分的可视化参见 [`G30_mece_boundary_constitution.mmd`](../../../../diagrams/mmd/G30_mece_boundary_constitution.mmd)。

### 1.1 双轴 MECE 定律

1. **A 轴 — 外延包容边界（同级划分）**：在每一架构层级，同级概念 `MUST` 对其外层领域构成两两不相交、完全穷尽的划分。双重归属（两套机制对同一输入主张权威）与孤立结构（合法输入落在全部已声明类别之外）均属宪法级缺陷。
2. **B 轴 — 内涵封闭边界（内部完备）**：在每一个独立概念内部，其内部状态、变体、格元素、转移关系、错误模式与资源上限 `MUST` 相互排斥、全定义且默认失败关闭（fail-closed）。禁止隐式贯穿、未文档化边界条件与静默降级。
3. **单一机器可读权威**：当某一概念同时存在机器可读注册表（`spec/machine/*.json`、`spec/machine/grammar_21word.ebnf`、`Cargo.toml`、`std/MANIFEST.json`）与自然语言正文时，机器可读产物为唯一事实来源；正文 `MUST` 引用而非复制规范注册表。

## 2. 支柱 1：表面语法、21 词关键字划分与命名空间不相交性

### 2.1 外延包容边界

- **单一词法器 SSOT**：所有前端消费者（解析器、`gift fmt`、`gift doc`、`gift lint`、模块加载器）均 `MUST` 消费同一规范词法器输出（`<= u32::MAX` 字节、合法 UTF-8、零 NUL `U+0000`、全部 12 个 Bidi 控制码点以 `E-LEX-BIDI` 拒绝、`\r\n` 规范化为 `\n`、孤立 `\r` 以 `E-LEX-CR` 拒绝）。
- **规范 21 词关键字划分（`17 + 2 + 2 = 21`）**：所有 ASCII 小写单词词元划分为五个互不相交的集合：
  1. `GlobalReserved`（17）：`type`、`fn`、`port`、`unit`、`bind`、`always`、`keep`、`never`、`when`、`else`、`check`、`match`、`for`、`decide`、`true`、`false`、`within`。
  2. `ContextualKeyword`（2）：`in`（`for Pat in Expr`）、`by`（派生、效应子句、能力约束）。
  3. `LoopOnlyKeyword`（2）：`break`、`continue`（仅在 `for` 内合法，跨越 `fn`、Lambda 与 `check` 体时重置；违规报 `E-SYN-LOOP-CTRL-OUTSIDE`）。
  4. `ForbiddenLegacyKeyword`：不可抑制硬拒绝词元（`unsafe`、`usize`、`isize`、`let`、`mut`、`var`、`if`、`while`、`return`、`async`、`await`、`pub`、`export`、`use`、`as`）。
  5. `LowerIdent`：其余所有 `[a-z][A-Za-z0-9_]*` 与 `_[a-z0-9][A-Za-z0-9_]*` 标识符。
- **命名空间不相交性**：`UpperIdent`（`TypeNS`）、`LowerIdent`（`ValueNS ⊎ ModNS`）与 `Underscore`（`_`）在词法上互不相交；在任意词法作用域 $S$ 内满足 $\text{ModNS}(S) \cap \text{ValueNS}(S) = \emptyset$（`E-RES-MOD-VAL-COLLISION`），且双下划线 `__*` 全局拒绝（`E-LEX-DOUBLE-UNDERSCORE`）。

### 2.2 内涵封闭边界

- **字面量封闭（7 类）**：`IntLit`、`DecLit`（按上下文解析为精确十进制 `Decimal<S>` 或 IEEE 浮点）、`FloatLit`（科学计数法 `e`/`E` 至 IEEE 754-2019）、`UnitLit`（整数或十进制数值加单位后缀）、`StringLit`、`InterpString`（`\{Expr}`，具备独立 `StringStart`/`StringMid`/`StringEnd` 词元）与 `BoolLit`。
- **ASI 与 Pratt 封闭**：ASI Mealy 状态机在 `(Start | CanTerm) × DelimStack(Paren | Bracket | Brace)` 上运行，拥有精确的 10 词元续行集合 $T_{\text{cont}} = \{ \texttt{.}, \texttt{|>}, \texttt{??}, \texttt{else}, \texttt{by}, \texttt{->}, \texttt{||}, \texttt{\&\&}, \texttt{==>}, \texttt{<==>} \}$（排除 `-`、`|`、`+`、`*`、`/`、`(`、`[`）及解析器驱动的泛型 `>`/`>>` 终结。表达式解析冻结为 18 级 Pratt 优先级（`bp 1..35`），仅允许左值赋值（`E-SYN-CHAIN-ASSIGN`）并支持 `|>` 尾部 `?` 自动提升。
- **零关键字可见性格**：$\text{private(\_)} \sqsubset \text{pkg} \sqsubset \text{workspace} \;(\texttt{workspace.gift}) \sqsubset \text{public} \;(\texttt{lib.gift})$。`_` 前缀的顶层项与记录字段为模块私有（`E-VIS-PRIVATE-ITEM`、`E-VIS-PRIVATE-FIELD`）；禁止 `_` 前缀的和类型变体与 `port` 方法，以确保外部穷尽性检查与端口满足性完备。

## 3. 支柱 2：类型系统（`GiftTy`）、`CapVec5`、多重性 `{0, 1, ω}` vs `Affine` 与双污点格

### 3.1 外延包容边界

- **封闭 `GiftTy` 类型宇宙**：每个类型唯一归属于以下类别之一：定宽整数（`U8..U128`、`I8..I128`；无 `usize`/`isize`）、IEEE 754-2019 浮点（`F32`、`F64`）、精确固定小数位 `Decimal<S>`、`Bool`、`Unit`、UTF-8 `Str`、定长数组 `Array<T, N>`、切片 `[T]`、可选类型 `T?`、元组、带 `#N` 线协议标签与 `#k: _` 墓碑的名义记录/和类型、函数类型、对象安全 `port` 接口（`E-PORT-NOT-OBJ-SAFE`），以及 Zone C `PtrInt`（`E-ZONE-PTRINT-FORBIDDEN`）。
- **5 轴能力向量（`CapVec5`）**：每个类型携带 5 位布尔向量 `k(T) = (Copy, Send, Codec, Persisted, PureFrozen)`，满足蕴含不变量 $\text{Persisted}(T) \implies \text{Codec}(T) \land \text{Send}(T)$。`JPI_5` 一阶主类型推导在确定性复杂度预算内推导 `(type, multiplicity, effect_row, octagon_refinement, cap_vec)`（`E-TYP-BUDGET-EXCEEDED`），并拒绝多态递归（`E-TYP-POLY-RECURSION`）与孤儿/重叠一致性冲突（`E-COH-ORPHAN`、`E-COH-OVERLAP`）。

### 3.2 内涵封闭边界

- **多重性半环 `{0, 1, ω}` 与 IR `MultGrade`（`Affine`）**：
  - 在源码/类型检查半环层，绑定携带 $\{0 \text{（Zero/擦除）}, 1 \text{（Linear，精确一次）}, \omega \text{（Unrestricted）}\}$ 级别。
  - 在 GPQ-SSA 中间表示层（`UpqNode.meta.MultGrade`，2 位），级别划分为四个不相交状态：`Zero(0)`、`Linear(1)`（必须在每条路径上消费，禁止隐式丢弃）、`Affine(2)`（至多一次移动，允许编译器插入确定性 `Drop`）与 `Unrestricted(3)`（可自由复制/共享）。将 `Linear` 与 `Affine` 分离可确保携带义务的句柄（`TxScope`、`BufLease`）不会在提前退出时被静默丢弃（`E-MEM-LINEAR-EARLY-EXIT`）。
- **双正交污点格**：
  - **完整性轴**（`Validated ⊑ StaleCache/StaleView ⊑ Untrusted`）：外部入口（`Untrusted<T>`）与最终一致性投影（`StaleCache<T>`、`StaleView<T>`）未经显式校验或权威事务重读，`MUST NOT` 授权 Zone A 状态转移。
  - **机密性轴**（`Public ⊑ Secret`）：`Secret<T>` 强制无干扰（`E-OBS-SECRET-LEAK`），禁止派生 `Debug`/`Eq`/`Hash`/`Codec`（`E-SEC-FORBIDDEN-IMPL`），禁止跨越 CPS 挂起（`E-SEC-EXPOSE-CPS`、`E-SEC-PC-PERSIST`），并禁止跨越公共/FFI ABI（`E-ABI-SECRET-EXPORT`）。

## 4. 支柱 3：三区制选择性控制（`ZoneA`/`B`/`C`/`PolyZone`）与规范 `S1–S4` 接缝

### 4.1 外延包容边界

- **4 标签区域划分（`UpqNode.meta.ZoneTag`，2 位）**：
  - `ZoneA`（硬实时/零分配核区）：纯函数、必停机（`E-EFF-NONTERM`）、有界栈（`E-MEM-STACK-OVERFLOW`）、默认禁止 `CowClone`，以 `Proven` 为证据目标。
  - `ZoneB`（常规应用托管区）：含代数效应工作流（`by ...`）、`PersistedCPS`、结构化并发，证据等级为 `Proven` 或受控 `Dst`。
  - `ZoneC`（显式不安全/FFI 边界区）：受能力门控的宿主适配器与外部绑定，证据等级恒为 `Trust`。
  - `PolyZone`（区域多态纯工具）：无效应纯泛型辅助函数，按调用方所在区域实例化且不提升调用方权限。
- **Zone C 内部划分**：Zone C 严格切分为 **`ZoneC-Safe`**（`#![forbid(unsafe_code)]` 的安全 Rust 宿主适配器，实现 `port` 契约）与 **`ZoneC-UnsafeFFI`**（被隔离在 Panic Firewall 与 Wasm-Det/RLBox 沙箱之后的外部 C/C++/OS/MMIO 代码）。
- **单调调用定律**：`ZoneA <: ZoneB <: ZoneC`；高权限区可调用低权限区，而低权限区 `MUST NOT` 调用或捕获高权限区句柄（`E-ZONE-BOUNDARY`、`E-ZONE-CAPTURE-VIOLATION`）。

### 4.2 内涵封闭边界（规范 `S1–S4` 跨区接缝）

| 接缝 | 方向 | 强制机械契约 |
| :--- | :--- | :--- |
| **`S1` 入口接缝** | `ZoneC -> ZoneB` | 将全部外部载荷封装为 `Untrusted<T>`，强制有界分帧/解码上限，并经 Panic Firewall 将宿主 panic 转换为 `Outcome4.HALT`。 |
| **`S2` 校验接缝** | `ZoneB -> ZoneA` | 仅经全函数校验剥离 `Untrusted<T>`，向 Zone A 内核传递纯净有界值，并保持证据下确界传递而禁止洗白（`E-VER-LAUNDER`）。 |
| **`S3` 效应派发接缝** | `ZoneB -> ZoneC-Safe` | 仅经类型化 `port` 接口派发，受显式 `OsRuntime` 能力位、`within` 预算与租户/栅栏见证门控。 |
| **`S4` 外部隔离接缝** | `ZoneC-Safe -> ZoneC-UnsafeFFI` | 经 `GFABI1`/`GFPORT1` 跨越边界，禁止零大小线性类型（`E-ABI-LINEAR-ZST-FORBIDDEN`）与 `Secret<T>` 导出（`E-ABI-SECRET-EXPORT`），并隔离 `PtrInt`。 |

## 5. 支柱 4：内存模型（`InitState`、Perceus 饱和、`PlaceTrie` 与 NLL 64 借用上限）

### 5.1 外延包容边界

内存安全建立在 **MVS-2a 可变值语义内存模型**（自动 Perceus 引用计数且零用户可见生命周期标注）之上。所有权、借用、复用与栈界划分为四项互不重叠的分析：初始化追踪（`InitState`）、词法/非词法借用不相交性（`PlaceTrie` + NLL）、Perceus 复用插入与静态栈帧界定（`E-MEM-STACK-BOUND`）。

### 5.2 内涵封闭边界

- **`InitState` 5 态格**：每个局部位置唯一处于五个不相交状态之一：`{Uninit, Moved, PartialInit, Live, Frozen}`。控制流合流计算单调格并（join）；跨分支呈现混合状态的线性值默认失败关闭（`E-MEM-LINEAR-SPLIT-STATE`），循环内的部分移动要求完整重新初始化（`E-MEM-PARTIAL-LOOP`）。
- **Perceus 引用计数饱和**：堆值维护确定性引用计数：`rc == 1` 允许原地复用修改（`DropReuse`/`ReuseConstruct`）；`rc > 1` 触发可观测 `CowCheck` 写时复制（在 `never: CowClone` 作用域内被拒绝）；`rc == RC_SATURATED` 永久饱和为不朽只读态，消除计数回绕与双重释放漏洞。
- **`PlaceTrie` 与 NLL 64 借用上限**：同时借用在字段与索引粒度的 `PlaceTrie` 上检查（`E-MEM-DISJOINT-FAIL`、`E-MEM-MOVE-WHILE-BORROWED`、`E-MEM-VIEW-ESCAPE`、`E-MEM-PROMOTE-FORBIDDEN`）。活跃借用深度确定性封顶为 `64`（`E-MEM-LOAN-LIMIT`），保障可预测编译耗时与有界借用集内存。

## 6. 支柱 5：代数效应、`Outcome4` vs `UnwindTier`、6×6 恢复矩阵、5 级幂等性与 CALM/`PersistedCPS`

### 6.1 外延包容边界

- **`Outcome4` 与 `UnwindTier` 正交性**：
  - `Outcome4` 四态结果模型（`OK(0) ⊑ FAIL(1) ⊑ CANCEL(2) ⊑ HALT(3)`，24B `GFABI1`）是跨函数与服务边界返回的**语义领域结果半格**。
  - `UnwindTier`（`NoUnwind(0)`、`TypedErr(1)`、`BoundedAbort(2)`、`HostPanic(3)`，位于 `UpqNode.meta` 2 位）是代码生成发射的**机械控制流展开协议**。
  - 二者互不包含：`NoUnwind` 函数仍可按值返回 `Outcome4.FAIL`，而 `HostPanic` 在 `S1` 被捕获并映射为 `Outcome4.HALT`。
- **CALM 三层单调性**：分布式操作划分为 **Tier 0**（免协调单调膨胀半格）、**Tier 1**（因果/水位有界读）与 **Tier 2**（需要事务或共识屏障的非单调操作）。

### 6.2 内涵封闭边界

- **6×6 恢复矩阵**：将 6 类故障源（`DomainFail`、`BudgetExceeded`、`StructuredCancel`、`DeterministicTrap`、`ZoneCPanic`、`AmbiguousDispatch`）与 6 种恢复动作（`Propagate`、`BoundedRetry`、`LifoCompensate`、`SupervisorRestart`、`CircuitBreak`、`FencedOperatorHalt`）正交交叉，强制一条不变量：仅允许对 `Outcome4.FAIL`（`DomainFail` / 瞬时 `BudgetExceeded`）自动重试；`CANCEL` 执行 LIFO Saga 线性回滚（Linear Unwind）补偿而不重试；`HALT`（`DeterministicTrap` / `ZoneCPanic` / `AmbiguousDispatch`）默认失败关闭并冻结执行，交由监督者或带栅栏的运维操作处置。
- **5 级幂等性划分**：`L0 Pure`（引用透明）-> `L1 Natural-Key Idempotent`（覆盖/集合并）-> `L2 Deduplicated Inbox`（事务性去重账本）-> `L3 Reconcilable`（外部回读状态对账）-> `L4 Opaque Non-Idempotent`（派发期崩溃直接升级为 `AMBIGUOUS_HALT`）。
- **`PersistedCPS`（`GSP2`）硬上限**：跨越挂起点的活跃局部变量 `MUST` 满足 `Persisted(T)`（`E-CAP-NOT-PERSISTED`）且 `MUST NOT` 包含 `Secret<T>`（`E-SEC-PC-PERSIST`）。检查点强制硬上限：`256 KiB` 帧字节、`16` 层递归深度、`256` 帧补偿栈、单次运行 `10,000` 检查点，以及 `4 KiB` 租户加盐 `CasRef` 自动卸载。

## 7. 支柱 6：单一主干 IR（`UpqNode`、101 操作码、17 线协议格式与 12 哈希域）

### 7.1 外延包容边界

所有前端降级、优化、验证、VM 执行与代码生成共享同一规范的 128 位 GPQ-SSA 中间表示主干（`spec/machine/upq_spine_v1.json`）与同一规范线协议注册表（`spec/machine/wire_protocols_v1.json`）。

### 7.2 内涵封闭边界

- **128 位 `UpqNode` 精确位划分（`repr(C, align(16))`，16B）**：`op:8`（`101` 已用 / `155` 保留）、`meta.ZoneTag:2`、`meta.UnwindTier:2`、`meta.MultGrade:2`、`meta.OperandEnc:2`（`Inline3 | Imm64 | ExtSlice | VecDesc`）、`flags:16`（含 `IS_CFG_PINNED` 在内的 `15` 个已定义标志位，第 15 位 `RESERVED_ZERO`），以及三个 `u32` 载荷槽 `a`、`b`、`c`（`0..128` 位连续无空洞），配套 9 张 SoA 旁表（3 热、2 温、4 冷）。
- **跨越 8 个不相交族的 101 个操作码**：`ControlFlowAndSSA`（12）、`ConstAndScalarCast`（12）、`ArithBitwiseCmp`（24）、`MemoryBorrowPerceus`（16）、`AdtAndSlice`（12）、`EffectsAndCps`（10）、`ProofCostInfoFlow`（9）与 `VectorAndAggregate`（6）。
- **17+ 规范线协议格式**：每个二进制头部（`GFC3_v1_Raw_header` 48B、`GFUPQ1_header` 64B、`GFI2_GUA` 256B、`GFI2_PRIV_header` 48B、`Outcome4` 24B、`VWT_v1` 64B、`PWT_v1` 48B、`GFTREC01` 32B/48B、`GSP2` 64B/32B、`GFPORT1` 96B、`BudgetEntryV1` 24B、`UpqSliceRef` 16B、`UpqViewV1` 208B 等）均具机械验证的连续偏移量与显式版本/魔数字节。
- **12 个密码学哈希域**：每项承诺使用独立的空字符结尾域标签（`GIFT:<SUBSYSTEM>:<KIND>:V<N>\0`），覆盖 12 个互不重叠的域（证书、IR 模块、接口摘要、私有缓存、回放帧、CPS 快照、CAS 块、线协议清单、锁文件、定时任务实例、运维审计与决策账本）；其中 SHA-256 严格保留给 Wall 2 TCB/证书承诺，BLAKE3 用于 Wall 1 缓存、锁文件与运行时内容寻址。

## 8. 支柱 7：多目标后端、寄存器分配器层级与 4 级轮子隔离

### 8.1 外延包容边界

- **6+ 后端通道**：直接原生发射器（`x86_64` ELF64/PE32+/Mach-O64、`aarch64` ELF64、`riscv64` ELF64）、确定性 `wasm32`（`Wasm-Det`）、GPU 计算 `spirv`、Cranelift 目标文件发射（`cranelift-exe`），以及零锁定的 `#![no_std]` `#![forbid(unsafe_code)]` Rust-0 极简可审计子集 / 三区 Cargo 工作区弹出（`giftc eject`），并配套多语言 `giftc bindgen`（`rust`、`ts`、`py`、`wit`）。
- **4 级轮子隔离（Anti-NIH）**：
  - **Tier 0（Wall-2 独立可信计算基）**：`0` 外部 crate 依赖、`#![no_std]` 库、`#![forbid(unsafe_code)]`。
  - **Tier 1（Wall 1 编译器核心）**：受 feature 门控、商业友好开源许可的 crate（`cranelift`、`wasm-encoder`、`egg`、`blake3`、`clap`、`lsp-types` 等），受许可证策略检查（`E-LIC-FORBIDDEN`）。
  - **Tier 2（Zone C 标准适配器）**：工业级生态轮子（`sqlx`、`tonic`、`rdkafka`、`tantivy`、`duckdb`、`jiff`、`moka`、`governor`），严格位于 `port` + Panic Firewall 之后。
  - **Tier 3（不可信外部/FFI 代码）**：经 OS 进程、Wasm-Det 或 RLBox 沙箱隔离的组件。

### 8.2 内涵封闭边界

- **寄存器分配器层级**：**Tier 0**（确定性 `UpqVm` 虚拟寄存器/栈求值器）、**Tier 1**（面向直接发射器的快速线性扫描分配器）与 **Tier 2**（Cranelift `regalloc2` 优化分配器）。三层均保持一致的 `GFABI1` 调用约定、`ArithFault` 陷阱语义（`0x0010..0x0015`）及优化前后差分等价性（`--verify-diff`）。

## 9. 支柱 8：形式化验证（`T0–T3` 层级、证据格、Wall 2 `12+3` Crate 与 Lean 4 三公理上限）

### 9.1 外延包容边界

- **双墙工作区隔离**：27 个工作区 crate 划分为 **Wall 1**（`12` 个不可信编译器/运行时/运维 crate）与 **Wall 2**（`15` 个隔离 TCB crate = `12` 个 `#![no_std]` 领域微内核 `tcb/gift-mk-*` + `3` 个核心验证器 crate `crates/gift-tcb-core`、`tcb/gift-verdict-mux`、`bin/gift-verifier`）。禁止任何依赖边从 Wall 1 指向 Wall 2（由工作区 DAG 门禁机械强制），且 `gift-tcb-core` 出度为 `0`（`E-TCB-OUT-DEGREE`）。
- **统一 `T0–T3` 证明层级划分**：
  - **`T0`（线协议常量与结构等价）**：Rust TCB 常量/操作码/位掩码与 Lean 4 定义之间的自动化逐字节等价核验。
  - **`T1`（抽象形式化模型）**：证明设计一致性的机械化 Lean 4 规范（不宣称 Rust 二进制精化）。
  - **`T2`（独立产物验证与 DST）**：独立 Wall 2 `gift-verifier`（`GFC3-v1` + 四门禁微内核）配合 `UpqVm` 差分与确定性仿真测试套件。
  - **`T3`（认证编译器精化 — 规划中）**：从源码语义到发射机器码的机械化 Rust 到 Lean 提取与翻译验证；明确绝不与 `T1` 或 `T2` 混淆。

### 9.2 内涵封闭边界

- **证据格**：`Trust ⊑ Dst ⊑ Proven` 满足单调复合 `ev(A ∘ B) = min(ev(A), ev(B))`。`Proven` 要求具备 `AntiTautologyWitness`（`E-GFC3-MISSING-ANTI-TAUT`）；未经独立 Wall 2 回执提升证据等级将被拒绝（`E-VER-LAUNDER`、`E-VER-EVIDENCE-LAUNDERING`、`E-TCB-SELF-CERT`）。
- **Wall 2 SLOC 与位掩码封闭**：`gift-tcb-core <= 2,000` SLOC、`gift-verdict-mux <= 220` SLOC、`gift-verifier <= 400` SLOC、每个 `gift-mk-* <= 450` SLOC（经 `rustfmt` 后计量）。`mk_mask` 绑定第 `0..12` 位（1 核心 + 12 微内核）且保留位 `0xE000` 必须为零；`ext_mask` 绑定第 `0..3` 位且保留位 `0xFFF0` 必须为零（`E-MUX-EXT-MASK`）。
- **Lean 4 三公理上限**：整个形式化证明套件仅允许 Lean 内核标准三公理（`propext`、`Classical.choice`、`Quot.sound`）；禁止 `sorry`、`admit`、自定义 `axiom`、`unsafe`、`partial` 与 `native_decide`，并由 `Audit/AxiomCheck.lean` 机械审计。

## 10. 支柱 9：运行时安全（6 层纵深防御栈与 `OsRuntime` 能力位掩码）

### 10.1 外延包容边界

运行时安全划分为六个严格分层的零循环信任防御边界：

| 层级 | 边界范围 | 核心执行机制 |
| :--- | :--- | :--- |
| **L1 词法与结构层** | 源码文本摄取 | 单一词法器 SSOT、Bidi 木马拒绝（`E-LEX-BIDI`）、零 `unsafe`/宏 |
| **L2 静态语义层** | 类型、区域、污点与能力检查 | `ZoneA/B/C`、`CapVec5`、`Untrusted<T>`、`Secret<T>`、`TenantCap` |
| **L3 独立准入层** | 产物与证书验证 | Wall 2 `gift-verifier` 默认失败关闭的 `GFC3-v1` 与微内核多路复用器 |
| **L4 恒定时间与机密层** | 机密执行与内存卫生 | `.text.gift_ct`、`SecretArena` 清零、硬件 DIT/DOITM（`E-CT-NO-HW-DIT`、`E-CT-INDIRECT-CALL`） |
| **L5 能力门控宿主层** | 确定性 VM 与 Zone C 运行时 | `CapabilityGate::deny_all()`、Panic Firewall、`within` 预算、`TenantQuota` 舱壁隔离 |
| **L6 供应链与审计层** | 依赖、追踪与运维 | BLAKE3 `gift.lock`、`GFTREC01` 轨迹、签名 OCI 引用、`std.reconcile` |

### 10.2 内涵封闭边界（`OsRuntime` 能力位掩码）

宿主运行时通过正交能力位掩码强制默认拒绝权限：
`AllowNet`、`AllowFs`、`AllowClock`、`AllowEnv`、`AllowSubproc`、`AllowFfi` 与 `AllowAi`。每次宿主系统调用均检查其精确所需能力位；未声明的包能力在静态阶段失败（`E-PKG-CAP-EXCEEDED`、`E-PKG-CAP-ESCAPE`），且确定性截止时间或 Wall 2 验证器内的环境挂钟调用均无条件拒绝（`E-TIME-WALL-IN-DEADLINE`、`E-VER-WALLCLOCK-BANNED`）。

## 11. 支柱 10：工具链切分、双调节器跨层因果四元组与 Diátaxis 文档架构

### 11.1 外延包容边界

- **三二进制工具链划分**：
  1. **`giftc`**（Wall 1）：编译、检查、验证降级、VM 执行、格式化、静态 lint、文档生成、Rust-0 弹出、多语言 bindgen 及 LSP/MCP 服务。
  2. **`gift-verifier`**（Wall 2）：独立、零依赖、默认失败关闭的证书与微内核验证器。
  3. **`gift-ops`**（Wall 1 Day-2 运维）：可复现打包、PITR/粉碎回放门禁、DLQ/停机处置与混沌回放编排。
- **Diátaxis 四象限文档划分**：每篇手写文档唯一归属一个象限——**教程（Tutorials）**（面向学习）、**操作指南（How-To Guides）**（面向任务）、**参考手册（Reference）**（面向查阅，尽可能由机器生成）或**概念阐释（Explanation）**（面向理解）——并与自动生成快照（`docs/generated/`）及历史归档（`docs/archive/`）物理分离。

### 11.2 内涵封闭边界（双调节器跨层因果四元组）

每条编译器诊断、隐藏优化投影（Perceus 复用 vs `CowFallback`、位宽缩窄、冷路径外提）、反例见证、MARCO MUS/MCS 与 `decide` 洞消解，均发射同一规范的 **`gift.causal_quadruple.v1`** 记录：
`(ArtifactSpan [GFTSPAN1], ConstraintSet [MUS/MCS], EvidenceVerdict [Proven|Dst|Trust], MachinePatch [MachineApplicable|MaybeIncorrect])`。
人类 CLI 输出、`--llm-compact`、OASIS SARIF 2.1.0、LSP `inlayHint` 及 8 个 MCP 2.0 JSON-RPC 工具均为该单一四元组的严格投影，保证人类与 AI 开发者视图零漂移。
