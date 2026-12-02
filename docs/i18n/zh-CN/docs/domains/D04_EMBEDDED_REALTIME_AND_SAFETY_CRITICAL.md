> **语言**: [English](../../../../domains/D04_EMBEDDED_REALTIME_AND_SAFETY_CRITICAL.md) | **简体中文**

# 领域架构规范：嵌入式、实时系统、汽车电子、航空航天与机器人（安全关键）

> **状态**：规范性领域架构蓝图（`Gift Core v1.0` / 设计基线 `v0.2.0`）
> **表层预算**：`+0` 全局关键字（严格处于 [`llms-spec.txt`](../../../../../llms-spec.txt) 冻结的 21 词 LL(1) 文法内）
> **Wall 2 TCB 预算**：`+0` 新 Wall 2 crate 与 `+0` SLOC 膨胀（复用 `tcb/` 中现有的 `#![no_std]` `#![forbid(unsafe_code)]` 微内核）
> **保证诚实原则**：明确区分 Level 1 Lean 4 抽象模型、Level 2 Wall 2 产物检查（`GFC3-v1`）以及尚未规划的 Level 3 经认证机器码精化（[`TRUST_BOUNDARY.md`](../../../../../TRUST_BOUNDARY.md)）

## 1. 领域作用域与 MECE 子域划分

安全关键信息物理系统——汽车 ECU、航空电子飞控计算机、工业 PLC 与自主机器人执行器——要求确定性的执行时间、有界静态内存、无损坏的硬件寄存器访问、无死锁抢占式调度以及可审计的认证产物。本规范将该领域划分为六个互斥且穷尽（MECE）的子域，并将每个子域绑定到 Gift 现有的语言原语与 Wall 2 可信计算基（TCB）。

| 子域 | 运行职责 | 硬实时 / 安全不变量 | 主要 Gift 机制 |
| :--- | :--- | :--- | :--- |
| **1.1 裸机 MCU 与 RTOS 执行** | 在 ARM Cortex-M/R 与 RISC-V 上以 `#![no_std]`、零动态堆分配运行 | 零堆调用、有界静态栈、无 panic 的 Zone A 核心、Zone C 中的确定性故障复位 | Zone A `StaticDoubleBuf<State>` / 原地步进、`gift-mk-src-za`、`gift-mk-memir` |
| **1.2 MMIO 寄存器安全** | 内存映射外设配置与状态轮询（定时器、ADC、PWM、CAN、GPIO） | 互不相交的寄存器地址、自然对齐、精确总线位宽（`1/2/4/8` B）、RO/WO/RW 策略强制执行 | 锚定 `gift.lock` 的 SVD 摘要 + `gift-mk-mmio-svd`（`MK_ID` Bit 9） |
| **1.3 优先级天花板 / SRP 可调度性** | 单栈 MCU 上的抢占式中断驱动与周期性任务调度 | 精确 SRP 优先级天花板、无环嵌套锁图、最坏响应时间 $R_i \le D_i \le T_i$ | `gift-mk-rtic-srp`（`MK_ID` Bit 10）+ 响应时间分析（RTA） |
| **1.4 硬实时控制回路** | 100 Hz–20 kHz 下的闭环 PID、模型预测控制（MPC）与卡尔曼传感器融合 | 有界 WCET 与抖动、量纲单位可靠性、饱和/受检算术、零 `CowFallback` | `within` 成本预算（AARA/Calf）、`std.unit`、`never: CowClone`、`Outcome4` |
| **1.5 安全关键总线分帧** | CAN-FD、ARINC-429、MAVLink v2 与 ROS 2 DDS（CDR）的线协议编解码 | 零拷贝有界解析、`Untrusted<T>` 入口污点标记、显式线协议标签 `#N`、CRC/序列号校验 | `std.bounded`、`std.ring`、`std.cbor`、`Untrusted<T>` 污点门控、`port` 适配器 |
| **1.6 认证证据打包** | 面向 ISO 26262 ASIL-D、DO-178C DAL-A 与 IEC 61508 SIL-4 的资格认证与审计追踪 | 需求到二进制的双向可追溯性、防篡改证明收据、诚实的残余风险定界 | `GFTSPAN1`、`gift.causal_quadruple.v1`、`GFC3-v1`、`gift-verdict-mux`、`gift-verifier` |

### 1.1 裸机 MCU 与 RTOS 执行（`#![no_std]`、零堆分配）

目标指令集架构包括 `thumbv6m-none-eabi`（Cortex-M0/M0+）、`thumbv7em-none-eabihf`（Cortex-M4F/M7）、`thumbv8m.main-none-eabihf`（Cortex-M33）、ARM Cortex-R5/R52 以及 `riscv32imac-unknown-none-elf` / `riscv64-elf64`。

1. **裸机上的三区制划分**：
   - **Zone A（核心控制与决策）**：编译为纯全函数、零分配、无 panic 代码（`#![no_std]`、`#![forbid(unsafe_code)]`）。状态转移既可通过 `.bss` 常驻的 `StaticDoubleBuf<State>` 执行（在 `Outcome4.FAIL` 时保持原子回滚），也可在超低 SRAM MCU（16–32 KiB SRAM）上通过原地状态更新执行——前提是所有守卫与 `always`/`keep` 义务均在第一次状态变更前完成解除。
   - **Zone B（确定性调度与协议状态）**：使用 `std.bounded` 与 `std.ring` 协调有界帧队列、看门狗纪元与模式转移，仅通过类型化 `port` 能力调用硬件。
   - **Zone C（硬件抽象与 BSP 驱动）**：将 `embedded-hal` 1.0 trait、Embassy/RTIC 执行器、DMA 控制器与 MMIO volatile 写入封装在 `port` 边界之后。所有原始传感器读数均以 `Untrusted<T>` 包装进入 Zone B/A，且必须在影响控制输出前通过确定性校验。
2. **故障与 Panic 策略**：Zone A 绝不得发射任何可 panic 路径；算术采用受检或饱和运算（`Outcome4.HALT` 错误码 `0x0010`–`0x0015` 静态解除或通过 `T?` 显式处理）。Zone C 板级支持包将致命硬件故障绑定到 `panic-reset` / `panic-halt`，并配合外部或窗口硬件看门狗定时器（WDT）及电气锁存的失效安全 GPIO 状态。

### 1.2 MMIO 寄存器安全（`gift-mk-mmio-svd`）

Gift 禁止直接将指针强转为外设地址（`E-SYN-NO-UNSAFE`）。硬件寄存器改由厂商 CMSIS-SVD 描述符声明，其规范 SHA-256 摘要（`GIFT-MK-MMIO-SVD-MAP-V1`）固定在 `gift.lock` 中。

Wall 2 微内核 `tcb/gift-mk-mmio-svd`（`MK_ID` Bit 9、`#![no_std]`、`#![forbid(unsafe_code)]`、硬上限 `<= 450` SLOC）通过 `verify_mmio_locked` 审计每份 `SvdRegister { base, offset, width, access }` 映射与每条记录的 `MmioAccess { addr, width, kind }`：

- **锁文件锚定完整性**：拒绝摘要与 `gift.lock` 不一致的任何寄存器映射（`MmioError::SvdDigestMismatch`）。
- **互斥性与地址边界**：拒绝空映射（`EmptyRegisterMap`）、`u64` base+offset+width 回绕（`AddressOverflow`），以及任何重叠字节区间 `[s1, e1) ∩ [s2, e2) != ∅`（`OverlappingRegisters`）。
- **总线位宽与对齐**：将寄存器与访问位宽严格限制在 `{1, 2, 4, 8}` 字节（`InvalidRegisterWidth`、`InvalidAccessWidth`），并要求自然对齐 `addr % width == 0`（`UnalignedRegister`、`UnalignedAccess`）。
- **精确匹配与访问策略**：拒绝未映射地址（`OutOfRangeAccess`）、部分或错位宽寄存器事务（`WidthMismatch`），以及对 `ReadOnly` 的写入或对 `WriteOnly` 的读取（`PermissionDenied`）。
- **密码学证明**：在 `EvidenceLevel::Proven` 下，将已接受的映射与访问日志封装为 `GIFT-MK-MMIO-VERDICT-V1` 下的 `CoreReceipt`。

### 1.3 优先级天花板与栈资源策略可调度性（`gift-mk-rtic-srp`）

运行在单栈 MCU 上的硬实时系统（RTIC 或配置了 SRP 的 RTOS 内核）依赖 Baker 的栈资源策略（SRP），在共享单一系统栈的同时消除优先级反转与死锁。

Wall 2 微内核 `tcb/gift-mk-rtic-srp`（`MK_ID` Bit 10、`#![no_std]`、`#![forbid(unsafe_code)]`、硬上限 `<= 450` SLOC）通过 `verify_srp` 验证 `SrpSystem { tasks, resources, lock_edges }`：

- **静态容量与参数良构性**：在零分配定长数组中支持最多 `MAX_RESOURCES = 64` 个共享资源；强制任务/资源 ID 唯一、优先级/WCET/周期/截止期限非零、受限截止期限 `deadline <= period`（`InvalidTaskParams`）以及 `hold_time <= task.wcet`（`HoldTimeExceedsWcet`）。
- **精确优先级天花板验证**：验证每个 `SharedResource.declared_ceiling` 均等于访问该资源的所有任务的最大优先级，同时拒绝低估（`UnderEstimatedCeiling`，会破坏互斥）与高估（`OverEstimatedCeiling`，会放大低优先级阻塞时间）。
- **锁图无环性**：使用 64 位位图在 `LockEdge { task_id, held_resource, acquired_resource }` 上运行 Kahn 拓扑排序，对自环、未声明访问（`UndeclaredEdgeAccess`）或环路（`CircularLockDependency`）实施失效封闭拒绝。
- **不动点响应时间分析（RTA）**：使用受检整数算术计算单阻塞因子 SRP 干扰 $R_i^{(k+1)} = C_i + B_i + \sum_{j \neq i, P_j \ge P_i} \lceil R_i^{(k)} / T_j \rceil C_j$（上限 `MAX_RTA_ITERATIONS = 1024`），在发生 `ArithmeticOverflow`、`DeadlineMiss`（$R_i > D_i$）或 `RtaDidNotConverge` 时失效封闭拒绝。

### 1.4 硬实时控制回路（PID、MPC、卡尔曼传感器融合）

控制算法运行在严格的采样频率（$f_s$，单位 Hz）、最大释放到驱动抖动与最坏执行时间（WCET）约束之下：

- **成本感知验证（AARA / Calf）**：每个 Zone A 控制步均包含在 `within CycleBudget(N) { ... }`（或 `within GasBudget(N)` / `within CowClone(0)`）中。Wall 1 在全函数、无环的 Zone A 控制流（仅限静态有界范围上的 `for` 循环，无无界 `while` 或递归）上，使用摊还自动资源分析（AARA）/ Calf 风格成本单子降级循环界限与调用图指令成本。
- **确定性数值计算**：定点控制律使用 `I64` 缩放整数或带显式舍入（`HalfEven`/`Floor`/`Trunc`）的 `Decimal<S>`（`std.decimal`）。浮点卡尔曼/MPC 滤波器使用符合 IEEE 754-2019 RNE 的 `F32`/`F64`、规范 qNaN、误差 `<= 0.5` ULP 的 CORE-MATH 初等函数以及饱和整数转换（`.to_i64_sat()`，将 `NaN -> 0`）。
- **量纲安全**：物理信号通过 `unit` 声明与 `std.unit`（`SiDim` $\mathbb{Z}^7$ 向量 `(m, kg, s, A, K, mol, cd)`）携带 SI 量纲，在驱动执行前消除单位混淆故障（例如混用 `m/s` 与 `ft/s` 或 `N·m` 与 `lbf·ft`）。

### 1.5 安全关键总线分帧（CAN-FD、ARINC-429、MAVLink v2、ROS 2 DDS）

所有现场总线与航电帧均以 `Untrusted<T>` 原始字节切片形式经由 Zone C `port` 驱动进入系统，并在无堆分配的前提下解码为定容 Zone A/B 结构：

| 协议 | 帧上限 | 字节序与完整性 | Gift 零拷贝映射 |
| :--- | :--- | :--- | :--- |
| **CAN-FD（ISO 11898-1）** | 64 字节载荷，11/29 位 ID | 硬件 CRC-17/21 + DLC 校验 | `Array<U8, 64>` + `BoundedSlice<U8>` + 带 `#N` 线协议标签的解码结构体 |
| **ARINC-429** | 32 位字（8 位标号、2 位 SDI、19 位数据、2 位 SSM、1 位奇校验） | 奇校验 + 符号/状态矩阵（SSM）检查 | 通过受检移位（`<<`/`>>` 配合 `U32` 右操作数）提取 `U32` 位域至 `SiDim` 类型化 `Quantity` |
| **MAVLink v2** | 最大 280 字节（10 B 帧头 + `<= 255` B 载荷 + 2 B CRC + 13 B 可选签名） | X.25 CRC-16 + `CRC_EXTRA` 种子 + 单调序列号 | `BoundedVec<U8>`（`cap = 280`）、严格序列号间隙检测器、`Untrusted<T>` 污点门控 |
| **ROS 2 DDS（RTPS / CDR）** | 有界主题样本（如 `<= 1024` B） | CDR 对齐 + `GFCBOR1` / `schema_fp` 匹配 | 带 `#N` 标签 + `#k: _` 演进墓碑的静态主题结构体；零无界序列 |

### 1.6 认证证据打包（ISO 26262、DO-178C、IEC 61508）

安全标准要求可复现、可独立验证的证据，而非开发者主观断言。Gift 围绕四门控 Wall 2 管线（`gift-verifier` + `gift-verdict-mux`）组织认证输出，将源码跨度（`GFTSPAN1`）、因果四元组（`gift.causal_quadruple.v1`）与证明证书（`GFC3-v1`）绑定到已编译产物的 SHA-256 摘要。

## 2. 到 Gift 核心原语的精确映射

每项安全关键需求均直接映射到 Gift 现有的 21 词表层语法、5 轴能力格、MVS-2A 内存模型与 Wall 2 微内核——无需新增全局关键字，也无需增加 Wall 2 TCB SLOC。

| 安全关键需求 | Gift 核心原语 | 精确静态 / Wall 2 强制执行 |
| :--- | :--- | :--- |
| **零动态堆分配** | Zone A 纯度（`never: CowClone`、`std.bounded`、`std.ring`） | `gift-mk-src-za`（`MK_ID` Bit 1）独立词法扫描原始 UTF-8 源码字节，拒绝 `alloc`、`Box`、`Vec`、`String`、`Rc`、`Arc`、`BTreeMap`、`HashMap`、`unsafe`、`panic`、`unwrap` 以及未受保护的 `/` 或 `%`（`ZoneARejectReason::ForbiddenHeapAlloc`、`ForbiddenPanickingOrUnguardedDiv`）。 |
| **16 KiB 硬栈上限** | Zone A 无环调用图 + MemIR 栈帧证书 | `gift-mk-memir`（`MK_ID` Bit 2）在最多 `MAX_CALL_GRAPH_FRAMES = 64` 个函数上强制执行 `MAX_STACK_FRAME_BYTES = 16_384`，根据 `local_slot_bytes`、`spill_slots * 8`、`borrow_count * 8` 与 `FRAME_PROLOGUE_BYTES = 16` 独立重算栈帧字节数，同时拒绝溢出（`StackFrameExceedsBound`）、篡改声明（`TamperedStackFrameBound`）与递归环（`RecursiveCallCycle`）。针对特定目标的更紧预算（如 32 位 `PTR = 4` MCU 上的 2 KiB 或 4 KiB）在 `gift.toml` 中配置，并在 CI 中通过 `-Z emit-stack-sizes` / `cargo-call-stack` 与硬件 `flip-link` 交叉核验。 |
| **零隐式拷贝 / 克隆** | MVS-2A Perceus 复用（`DropReuse`/`ReuseConstruct`）+ `within CowClone(0)` | `gift-mk-memir` 校验每条 `ReuseTokenCheck` 满足精确的 `source_size_bytes == target_size_bytes` 与 `source_align_bytes == target_align_bytes`（`ReuseTokenMismatch`），若 `cow_fallback_count > 0` 则失效封闭拒绝（`ForbiddenCowFallback`）。 |
| **定容容器** | `std.bounded.BoundedVec<T>`、`BoundedSlice<T>`、`std.ring.RingBuffer<T>` | 携带 `always`/`keep`/`never` 不变量（`0 <= len <= cap`、`0 <= write_seq - read_seq <= cap`）的 Zone A 类型，零分配器依赖并附带高水位线遥测。 |
| **SI 量纲安全** | `unit` 关键字 + `std.unit.{SiDim, Quantity}` | 物理量（`m/s` = `m^1 s^-1`、`rad/s²` = `s^-2`、`N·m` = `m^2 kg^1 s^-2`、带显式偏移转换的 `K`/`°C` = `kelvin^1`）在编译期通过 `SiDim` 指数相等性检查（`quantity_add` 强制 $\mathbb{Z}^7$ 指数一致），在 Zone A 中擦除后零运行时标签开销。 |
| **硬件 MMIO 与 SRP 审计** | `gift-mk-mmio-svd`（Bit 9）+ `gift-mk-rtic-srp`（Bit 10） | 作为 Gate 4 领域微内核调用；其收据由 `gift-verdict-mux`（`verdict_mux_accept` + 下确界 `aggregate_evidence`）与 Gate 1（`GFC3-v1`）、Gate 2（`src-za` + `memir`）、Gate 3（`mach-*`）聚合，禁止证据洗白（`Trust < Dst < Proven`）。 |

## 3. 对抗性压力测试与零关键字缺口闭环

现实嵌入式故障多聚集在软硬件边界：中断并发、DMA 缓存一致性、看门狗活性以及认证可追溯性。下文给出四条最高严重度压力测试向量及其零关键字、零 Wall 2 膨胀闭环。

### 3.1 ISR 到任务的无锁 SPSC 环形缓冲区边界

**危害**：当中断服务例程（ISR）写入 ADC 或 CAN-FD 样本而控制任务同时读取时，若使用自旋锁或全局关中断（`PRIMASK` 屏蔽）保护，可能导致撕裂读、更新丢失，或因超出抖动预算而引发优先级反转。

**零关键字闭环**：
1. **结构分离**：物理环形存储与原子索引字位于 Zone C 的 `port SpscRxPort<T>` 能力之后（`gift.toml` 将 `cap` 固定为 2 的幂）。Zone A/B 仅操作纯 `std.ring.RingBuffer<T>` 序列状态（`read_seq`、`write_seq`、`mask`、`cap`）。
2. **无等待内存序**：Zone C ISR 生产者将载荷写入 `slots[write_seq & mask]`，并以 `Ordering::Release` 发布 `write_seq + 1`（Gift 的 `port Atomic` 显式禁止 `Ordering::Relaxed`）。Zone B/A 消费者以 `Ordering::Acquire` 加载 `write_seq`，通过 `BoundedSlice<T>` 读取最多 `ring_len(r)` 项，并以 `Ordering::Release` 发布 `read_seq + count`。
3. **确定性溢出策略**：由于 ISR 不能阻塞，当 `ring_free(r) == 0` 时，Zone C 适配器丢弃新到达的样本（或仅在显式配置为最新样本遥测邮箱时覆写最旧槽位），并递增暴露在 `StepCtx` 中的饱和计数器 `overrun_count: U32`。Zone A 将 `overrun_count > 0` 作为模式监督器的确定性故障输入。
4. **SRP 集成**：由于 SPSC 环形缓冲区无等待且单生产/单消费，它向 `gift-mk-rtic-srp` 的响应时间分析引入的临界区阻塞时间为零（$B_i = 0$）。

### 3.2 DMA `BufLease` 缓存一致性与对齐（ARM Cortex-M/R 与 RISC-V）

**危害**：在带缓存的 MCU（ARM Cortex-M7、Cortex-R5/R52、带 L1 D-cache 的 RISC-V 核心）上，若在 CPU 仍持有脏缓存行时将缓冲区交给 DMA 控制器——或在陈旧缓存行仍有效时读取 DMA RX 缓冲区——会静默损坏传感器数据或执行器帧。并发的 CPU 与 DMA 访问同样违反内存别名安全。

**零关键字闭环**：
1. **通过 `BufLease<S, N>`（`q = 1`）实现线性所有权**：DMA 缓冲区租约是线性资源（MemIR 中的 `Box1`）。将 `BufLease<TxReady, 64>` 传入 `port DmaPort.submit_tx(lease)` 会线性消费该租约。在 DMA 完成前尝试读取、修改或丢弃缓冲区，会在 Wall 1 触发 `E-MEM-LINEAR-EARLY-EXIT` 或 `E-MEM-LINEAR-SPLIT-STATE`，并在 `gift-mk-memir` 触发 `LinearResourceLeak` / `LinearResourceDoubleUse` / `MutableAliasing`。
2. **缓存行对齐**：静态 DMA 缓冲区分配在专用链接段（`.dma_bss`，在可用时通过 ARM MPU 或 RISC-V PMP 配置为不可缓存/可共享），并填充对齐至目标缓存行粒度（Cortex-M7/R5 为 `32` 字节；Cortex-R52 与 RISC-V `Zicbom` 为 `64` 字节）。缓冲区大小 `N` 受 `always aligned_dma: N % CACHE_LINE_BYTES == 0` 约束（在 Zone A 中通过受检位掩码 `(N & (CACHE_LINE_BYTES - 1)) == 0` 表达，避免使用原始 `%`）。
3. **封装的缓存维护**：当硬件要求使用带缓存的 SRAM 进行 DMA 时，Zone C `port DmaPort` 实现在线性状态转移期间原子执行架构规定的维护序列：
   - **TX（`CpuOwned -> DmaInFlight`）**：在写入 DMA 描述符地址（受 `gift-mk-mmio-svd` 审计）前，依次执行数据内存屏障（ARM 上的 `DSB` / RISC-V 上的 `fence rw, o`）与按地址清理缓存（`DCCMVAC` / `cbo.clean`）。
   - **RX（`DmaComplete -> CpuOwned`）**：在 DMA 完成中断后，先执行按地址无效化缓存（`DCIMVAC` / `cbo.inval`），再执行 `DSB` / `fence i, r`，随后将 `Untrusted<BufLease<RxReady, N>>` 返回给 Zone B/A。
4. **零 Wall 2 膨胀**：`gift-mk-memir` 已在所有 CFG 路径上强制精确 `q = 1` 消费与零可变别名；`gift-mk-mmio-svd` 已强制 DMA 控制器寄存器地址、位宽与权限安全。无需新增微内核。

### 3.3 确定性看门狗与失效安全降级模式转移

**危害**：朴素固件在周期性定时器 ISR 中喂硬件看门狗，掩盖了死锁或活锁的控制任务；反之，缺乏协调的故障处理可能在传感器掉线或总线关闭事件期间使执行器保持带电的不安全状态。

**零关键字闭环**：
1. **显式模式格**：系统运行模式构成严格有序的和类型（`Nominal -> Degraded -> SafeHalt`），配有线协议标签 `#1..#3`。进入 `SafeHalt` 的转移为单调锁存（`never: prev == Mode.SafeHalt && next != Mode.SafeHalt`），仅能通过受控的上电/复位序列清除。
2. **看门狗刷新的端到端活性证明**：硬件窗口看门狗（WWDG）刷新寄存器仅通过 Zone C `port WatchdogPort.pet(token: CycleToken)` 能力暴露。`CycleToken` 是线性值，仅当经过验证的 Zone A 控制步在 `within CycleBudget(N)` 窗口内返回 `Outcome4.OK` 且观测到新鲜单调传感器时间戳（`now_us - sample_us <= max_age_us`）时才可在出口签发。定时器 ISR 不持有 `WatchdogPort` 能力，因此无法喂狗。
3. **硬件锁存的失效安全驱动**：当发生 `Outcome4.FAIL`、连续传感器陈旧或突破 `overrun_count` 阈值时，Zone A 转移至 `Degraded`（钳制扭矩/速度包络）或 `SafeHalt`（指令中性执行器状态：零扭矩、抱闸吸合、PWM 输出禁用）。若 Zone B/C 停滞或陷入陷阱（`Outcome4.HALT`），未被喂狗的硬件 WWDG 将超时并拉动外部安全继电器 / MCU 复位线进入电气定义的安稳状态。

### 3.4 从 `GFTSPAN1` + `GFC3` 到 DO-178C 与 ISO 26262 产物的可追溯性

**危害**：认证审计员（DER / TÜV 评估师）会拒绝验证输出无法从高层安全需求确定性追溯到精确源码行、编译器 IR 义务及链接后机器码产物的工具。

**零关键字闭环**：
Gift 利用既有线协议格式与 CLI 子命令生成不可变、哈希链关联的证据包：

1. **源码到需求锚定（`GFTSPAN1`）**：每条 `always`、`keep`、`never` 与 `check` 契约均携带确定性 `GFTSPAN1` 字节跨度（`file_id`、`b<start>..<end>`、UTF-16 行/列号）与外层文档注释（`/// REQ-SYS-042: ...`）。
2. **因果义务导出（`gift.causal_quadruple.v1`）**：`giftc inspect <file.gift> --export-causal-quadruple bundle.jsonl --with-proofs --strict-span-audit` 发射以 SHA-256 标识的四元组，将 `(source_span, contract_ast, solver_witness_or_unsat_core, target_symbol)` 链接在一起。
3. **独立证明与领域证明（`GFC3-v1` + `MuxAttestation`）**：`gift-verifier --verify-gfc3 <cert> --artifact <bin>` 校验 Gate 1（`GFC3-v1`，禁止 `GfcRule::TrustHole` 并强制 `AntiTautologyWitness` 以防空洞契约蒙混过关）、Gate 2（`gift-mk-src-za` + `gift-mk-memir`）、Gate 3（目标机器检查）以及 Gate 4（`gift-mk-mmio-svd` + `gift-mk-rtic-srp`）。`VerdictMux::strict_all_gates_for_artifact` 将所有门控报告绑定到单一非零 `artifact_sha256` 并生成 `MuxAttestation` SHA-256 摘要。
4. **标准产物映射**：
   - **DO-178C（DAL-A）/ DO-333（形式化方法补充）**：高层需求（HLR）通过 `REQ-*` ID 追溯至 `always`/`keep`/`never` 契约；低层需求（LLR）追溯至 Zone A 函数签名与 `within` 预算；源码到目标码可追溯性使用 `GFTSPAN1` + `--verify-repro` 确定性构建 + `UpqVm` `--verify-diff` 预言机日志；形式化方法验证学分（DO-333 Table FM.A-7）由 `GFC3-v1` + `MuxAttestation` 收据支撑。
   - **ISO 26262-6（ASIL-D）**：软件架构设计（第 7 条）映射到三区制隔离 + `SrpSystem` + `SvdRegister` 锁文件；软件单元设计与实现（第 8 条）映射到 `gift-mk-src-za` MISRA 超集纯度（无 `unsafe`、无动态内存、无未受检除法、无递归）；软件单元验证（第 9 条）映射到 `GFC3-v1` 证明 + `giftc test`（`by Sim`/`Prop`）；免于干扰（FFI，第 6 部分附录 D）映射到 `gift-mk-mmio-svd` 空间隔离与 `gift-mk-rtic-srp` 时间隔离。
   - **IEC 61508-3（SIL-4）**：Table A.3（语言子集）与 Table A.4（形式化方法、防御性编程、有界执行）直接映射到 Zone A + Wall 2 失效封闭门控。

## 4. 规范地道 Gift v1.0 代码蓝图

以下蓝图实现了一个 1 kHz（1,000 us 周期）Zone A 安全关键执行器扭矩与热管理控制器，包含 CAN-FD 帧解码、SI 量纲单位、有界环形遥测、线性 DMA 租约移交、看门狗活性门控以及确定性 `Nominal -> Degraded -> SafeHalt` 模式转移。它严格遵守冻结的 21 词 LL(1) 文法（零 `@`、`;`、`if`、`let`、`mut`、`unsafe`、`usize` 或未受检的 `/` 与 `%`）。

```gift
//! Safety-critical 1 kHz actuator torque and thermal controller (Zone A).
//! REQ-ACT-001: Torque output must remain within physical envelope and thermal derating.
//! REQ-ACT-002: Stale sensors or ring overruns must transition deterministically to Degraded/SafeHalt.

bind std.unit.{SiDim, Quantity, dim_mul, quantity_add}
bind std.ring.{RingBuffer, ring_len, ring_free, ring_publish}
bind std.outcome4.{Outcome4}

/// SI derived units: velocity (m/s), angular accel (rad/s^2), torque (N*m), temperature (mK).
unit MilliMetersPerSec = I64 by Eq, Ord, Codec
unit MilliRadPerSecSq = I64 by Eq, Ord, Codec
unit MilliNewtonMeter = I64 by Eq, Ord, Codec
unit MilliKelvin = I64 by Eq, Ord, Codec

/// Operating mode lattice: SafeHalt is a monotonic latch until hardware reset.
type SafetyMode = {
  | #1 Nominal
  | #2 Degraded
  | #3 SafeHalt
  | #4: _
} by Eq, Debug, Codec

/// Decoded CAN-FD sensor frame (validated from Untrusted<Array<U8, 64>> at Zone C/B boundary).
type SensorFrame {
  #1 seq: U32
  #2 timestamp_us: U64
  #3 velocity_mm_s: MilliMetersPerSec
  #4 accel_mrad_s2: MilliRadPerSecSq
  #5 temp_mk: MilliKelvin
  #6 isr_overruns: U32
} by Eq, Codec

/// Persistent static controller state hosted in .bss StaticDoubleBuf<ControllerState>.
type ControllerState {
  #1 mode: SafetyMode
  #2 integral_err: I64
  #3 last_seq: U32
  #4 last_sample_us: U64
  #5 fault_streak: U32
  #6 telemetry_ring: RingBuffer<MilliNewtonMeter>
} by Eq, Codec

/// Actuator command emitted to Zone C PWM/CAN-FD DMA driver.
type ActuatorCmd {
  #1 mode: SafetyMode
  #2 torque_mnm: MilliNewtonMeter
  #3 brake_engaged: Bool
} by Eq, Codec

/// Linear DMA transmit lease (q = 1, audited by gift-mk-memir).
type DmaTxLease {
  #1 buf_id: U32
  #2 len_bytes: U32
}

/// Linear liveness token minted only upon verified control cycle completion.
type CycleToken {
  #1 cycle_us: U64
}

/// Hardware ports implemented in Zone C BSP (invoked from Zone B scheduler).
port ActuatorDmaPort {
  fn submit_tx(lease: DmaTxLease, cmd: ActuatorCmd) -> Outcome4
}

port WatchdogPort {
  fn pet(token: CycleToken) -> Outcome4
}

/// SI dimension vector for torque (N*m = m^2 * kg^1 * s^-2).
fn dim_newton_meter() -> SiDim {
  SiDim { m: 2, kg: 1, s: -2, amp: 0, kelvin: 0, mol: 0, cd: 0 }
}

/// Clamps signed 64-bit value into [lo, hi] without branching faults.
fn clamp_i64(val: I64, lo: I64, hi: I64) -> I64 {
  always valid_bounds: lo <= hi
  bind out = when val < lo {
    lo
  } else when val > hi {
    hi
  } else {
    val
  }
  keep in_range: out >= lo && out <= hi
  out
}

/// Computes next safety mode; SafeHalt is strictly monotonic.
fn next_safety_mode(prev: SafetyMode, stale: Bool, over_temp: Bool, overruns: U32, streak: U32) -> SafetyMode {
  bind next = match prev {
    SafetyMode.SafeHalt -> SafetyMode.SafeHalt
    _ -> when over_temp || streak >= 3 {
      SafetyMode.SafeHalt
    } else when stale || overruns > 0 {
      SafetyMode.Degraded
    } else {
      SafetyMode.Nominal
    }
  }
  never leave_safe_halt: prev == SafetyMode.SafeHalt && next != SafetyMode.SafeHalt
  next
}

/// Deterministic 1 kHz Zone A control step: zero heap, zero CowClone, bounded WCET.
fn control_step(
  state: ControllerState,
  frame: SensorFrame,
  target_vel_mm_s: MilliMetersPerSec,
  now_us: U64,
) -> (ControllerState, ActuatorCmd, Outcome4) {
  always monotonic_clock: now_us >= state.last_sample_us
  always valid_ring_seq: state.telemetry_ring.write_seq >= state.telemetry_ring.read_seq
  never cow_in_control_loop: CowClone

  within CycleBudget(2500) {
    // 1. Freshness and thermal envelope checks (max sensor age: 2,000 us; max temp: 378,150 mK = 105 C).
    bind age_us = now_us - frame.timestamp_us
    bind is_stale = age_us > 2000 || frame.seq <= state.last_seq
    bind is_over_temp = frame.temp_mk > 378150
    bind next_streak = when is_stale || frame.isr_overruns > 0 {
      state.fault_streak + 1
    } else {
      0
    }
    bind mode = next_safety_mode(state.mode, is_stale, is_over_temp, frame.isr_overruns, next_streak)

    // 2. Fixed-point PI torque law with anti-windup and checked scaling (avoid raw '/').
    bind vel_err = target_vel_mm_s - frame.velocity_mm_s
    bind next_int = clamp_i64(state.integral_err + vel_err, -50000, 50000)
    bind p_term = vel_err * 12
    bind i_term = next_int >> 4
    bind raw_torque = p_term + i_term

    // 3. Dimensional torque verification and mode-based envelope clamping.
    bind torque_q = Quantity { value: raw_torque, dim: dim_newton_meter() }
    bind zero_q = Quantity { value: 0, dim: dim_newton_meter() }
    bind verified_q = quantity_add(torque_q, zero_q)

    bind cmd_torque = match mode {
      SafetyMode.Nominal -> clamp_i64(verified_q.value, -40000, 40000)
      SafetyMode.Degraded -> clamp_i64(verified_q.value, -10000, 10000)
      SafetyMode.SafeHalt -> 0
    }
    bind engage_brake = mode == SafetyMode.SafeHalt

    // 4. Wait-free telemetry ring accounting (saturate without trap if full).
    bind next_ring = when ring_free(state.telemetry_ring) > 0 {
      ring_publish(state.telemetry_ring, 1)
    } else {
      state.telemetry_ring
    }

    bind next_state = ControllerState {
      mode: mode,
      integral_err: when engage_brake { 0 } else { next_int },
      last_seq: frame.seq,
      last_sample_us: now_us,
      fault_streak: next_streak,
      telemetry_ring: next_ring
    }
    bind cmd = ActuatorCmd {
      mode: mode,
      torque_mnm: cmd_torque,
      brake_engaged: engage_brake
    }
    bind status = when mode == SafetyMode.SafeHalt {
      Outcome4.FAIL
    } else {
      Outcome4.OK
    }

    keep safe_halt_zero_torque: cmd.mode != SafetyMode.SafeHalt || (cmd.torque_mnm == 0 && cmd.brake_engaged)
    keep bounded_torque: cmd.torque_mnm >= -40000 && cmd.torque_mnm <= 40000
    (next_state, cmd, status)
  }
}

/// Zone B cycle harness: executes Zone A step, transfers linear DMA lease, and pets WWDG only on OK.
fn run_control_cycle(
  state: ControllerState,
  frame: SensorFrame,
  target_vel: MilliMetersPerSec,
  now_us: U64,
  tx_lease: DmaTxLease,
  dma: ActuatorDmaPort,
  wdt: WatchdogPort,
) -> (ControllerState, Outcome4) by ActuatorDmaPort, WatchdogPort {
  bind (next_state, cmd, step_status) = control_step(state, frame, target_vel, now_us)
  bind dma_status = dma.submit_tx(tx_lease, cmd)
  bind final_status = when step_status == Outcome4.OK && dma_status == Outcome4.OK {
    wdt.pet(CycleToken { cycle_us: now_us })
  } else {
    Outcome4.FAIL
  }
  (next_state, final_status)
}
```

## 5. Wall 2 认证矩阵

每项安全关键危害均由气隙隔离、零依赖、`#![no_std]` `#![forbid(unsafe_code)]` 的 Wall 2 微内核把关，并由 `gift-verdict-mux` 进行失效封闭聚合。

| 危害类别 | Gift 原语 / 遍 | Wall 2 微内核（`MkId` / 上限） | 失效封闭拒绝条件 | `v0.2.0` 的证据层级 | 目标标准映射 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **堆分配、Panic、`unsafe`、未受检除法、无界循环** | Zone A 纯度 + 良基终止 | `gift-mk-src-za`（Bit 1，`<= 450` SLOC） | `ForbiddenHeapAlloc`、`ForbiddenUnsafe`、`ForbiddenPanickingOrUnguardedDiv`、`ForbiddenIoOrNetEffect`、`UnboundedLoopWithoutMeasure`、`NonDecreasingMeasure` | **L2**（独立原始源码扫描 + SHA-256 承诺） | ISO 26262-6 Table 1/6；DO-178C 6.3.4；IEC 61508-3 Table A.3 |
| **栈溢出、DMA 别名、线性租约泄漏、隐式 `CowClone`** | MVS-2A `BufLease`（`q = 1`）、`never: CowClone`、16 KiB 栈帧上限 | `gift-mk-memir`（Bit 2，`<= 450` SLOC） | `StackFrameExceedsBound`、`TamperedStackFrameBound`、`RecursiveCallCycle`、`LinearResourceLeak`、`LinearResourceDoubleUse`、`MutableAliasing`、`ReuseTokenMismatch`、`ForbiddenCowFallback` | **L2**（独立调用图栈重算 + 线性路径检查） | ISO 26262-6 Clause 8/9（内存与 FFI）；DO-178C 6.3.4f（资源使用） |
| **非法 MMIO 地址、位宽、对齐或 RO/WO 违规** | 锚定 `gift.lock` 的 SVD 映射 + `port` BSP 驱动 | `gift-mk-mmio-svd`（Bit 9，`<= 450` SLOC） | `SvdDigestMismatch`、`OverlappingRegisters`、`UnalignedRegister`、`UnalignedAccess`、`OutOfRangeAccess`、`WidthMismatch`、`PermissionDenied` | **L2**（锁锚定 SHA-256 映射 + 全访问日志审计） | ISO 26262-6 Annex D（空间 FFI）；IEC 61508-3 Table A.4 |
| **优先级反转、锁死锁、硬截止期限错失** | RTIC / SRP 单栈调度 + RTA | `gift-mk-rtic-srp`（Bit 10，`<= 450` SLOC） | `UnderEstimatedCeiling`、`OverEstimatedCeiling`、`CircularLockDependency`、`HoldTimeExceedsWcet`、`DeadlineMiss`、`RtaDidNotConverge` | **L2**（Kahn DAG 检查 + 精确 RTA 不动点） | ISO 26262-6 Annex D（时间 FFI）；DO-178C 6.3.4（时序/可调度性） |
| **空洞契约、证明洗白、缺失门控、产物失配** | `GFC3-v1` + `AntiTautologyWitness` + 4 门控 Mux | `gift-tcb-core`（`<= 2,000` SLOC）+ `gift-verdict-mux`（`<= 220` SLOC） | `GfcRule::TrustHole`、零/冲突 `artifact_sha256`、缺失 `required_gates` 或 `required_mk_mask` 位、证据降级至 `Trust` | **L2**（Gate 1 端到端接线；Gates 2–4 内核已测，完整 `giftc` 接线追踪于 `OPEN_GAPS.md`） | DO-333 FM.A-7；ISO 26262-8 Clause 11（工具置信度） |
| **核心语言与内存模型可靠性** | Lean 4 形式化规范（`proofs/lean4/`） | 离线 Lean 4 内核（`0 sorry`、`0` 自定义公理） | Lean 内核类型检查失败或 `AxiomCheck` 违规 | **L1**（抽象模型证明；不证明 Rust 编译器实现） | DO-333 形式化模型一致性 |

## 6. 诚实的残余风险边界

形式化验证与 Wall 2 微内核消除了整类软件缺陷，但无法超越物理定律、硅片可靠性或未经验证的工具链。基于 Gift 构建的安全论证必须显式界定并缓解软件证明包络之外的以下残余风险：

1. **硬件单粒子翻转（SEU）、宇宙射线与硅片故障**：
   - *边界*：软件证明假定 ISA 忠实执行且内存比特稳定。无论 Zone A 证明如何完备，α 粒子、中子、电磁干扰（EMI）、电压跌落与 Rowhammer 仍可能翻转 SRAM、Flash 或 CPU 流水线寄存器。
   - *必需系统缓解*：在 DAL-A/ASIL-D 系统中部署带 ECC 保护的 SRAM/Flash、双核锁步 MCU（如 ARM Cortex-R52、Infineon AURIX TriCore）或三模冗余（TMR）、独立外部电压/时钟监控器，以及由独立 WWDG 触发的硬件锁存失效安全继电器。
2. **编译器、链接器与汇编器资格认证（DO-330 / ISO 26262-8 Clause 11）**：
   - *边界*：Wall 1（`giftc`、Cranelift，或使用 `--target rust0` / `giftc eject` 时的 `rustc`/LLVM）不具备 TQL-1 代码生成信任学分。从 `.gift` 源语义到目标机器指令的 Level 3 机械化翻译验证**仍为 `GAP-V3-01` 的开放项**（[`TRUST_BOUNDARY.md`](../../../../../TRUST_BOUNDARY.md)）。
   - *必需系统缓解*：Wall 2（`gift-verifier` + 微内核）被设计为小型可审计验证工具（DO-330 TQL-5 / ISO 26262 TCL2–TCL3 缓解措施），用于独立检查源码、MemIR、SVD 与 SRP 性质。对于 DAL-A/ASIL-D 目标码，需将 Wall 2 检查与可复现构建（`--verify-repro`）、`UpqVm` 差分测试（`--verify-diff`）、在环目标（HIL/PIL）结构覆盖率（MC/DC）或经认证的下游 C/Rust 编译器工具链结合使用。
3. **微架构 WCET 与流水线时序异常**：
   - *边界*：AARA/Calf `within CycleBudget(N)` 约束的是抽象 IR 操作与循环迭代次数；它不对多主控 SoC 上的分支预测器、乱序流水线、缓存驱逐冲突或总线争用建模。
   - *必需系统缓解*：在具有确定性访问延迟的紧耦合内存（ITCM/DTCM）中执行 Zone A 控制回路，或将 `gift-mk-rtic-srp` WCET 参数与面向目标校准的静态时序分析工具（如 aiT、OTAWA）及最坏总线负载下的硬件周期计数器（DWT `CYCCNT` / `mcycle`）高水位实测相结合。
4. **规范—意图鸿沟与物理被控对象保真度**：
   - *边界*：`GFC3-v1` 与 `AntiTautologyWitness` 证明代码满足非空洞契约，并不证明控制律在未建模动力学、传感器偏置或机械磨损下能够稳定真实物理被控对象。
   - *必需系统缓解*：通过硬件在环（HIL）故障注入、确定性仿真（`by Sim` / `GFTREC01` 飞行记录仪回放）以及独立物理限位器（机械限位、熔断器、硬件电流钳位）验证控制律。

## 7. 规范性交叉引用

- **领域图谱索引**：[`docs/domains/README.md`](../../../../domains/README.md)
- **十大工业领域闭环**：[`RFC-004: Ten-Domain Industrial Closure`](../../../../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)
- **双轴 MECE 宪法**：[`RFC-005: Dual-Axis MECE Concept Boundary Constitution`](../../../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- **可视化架构图**：[`G29: Ten-Industry Domain Closure`](../../../../diagrams/mmd/G29_world_ten_industry_domains.mmd)
- **核心规范与信任边界**：[`TRUST_BOUNDARY.md`](../../../../../TRUST_BOUNDARY.md) · [`OPEN_GAPS.md`](../../../../../OPEN_GAPS.md) · [`spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`](../../../../../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md) · [`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../../../../../spec/06_VERIFICATION_AND_WALL2_TCB.md)
