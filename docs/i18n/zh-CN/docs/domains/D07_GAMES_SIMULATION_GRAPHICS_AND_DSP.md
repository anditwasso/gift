> **语言**: [English](../../../../domains/D07_GAMES_SIMULATION_GRAPHICS_AND_DSP.md) | **简体中文**

# 域架构 D07：游戏引擎、实时仿真、空间/CAD 3D 与音视频 DSP

| 元数据 | 规范值 |
| :--- | :--- |
| **域编号** | `D07` |
| **规范目标** | `Gift Core v1.0`（21 关键字冻结文法、零新增全局关键字、零 Wall-2 TCB 膨胀） |
| **状态** | `规范性域架构说明书` |
| **规范性用语** | `MUST`、`MUST NOT`、`REQUIRED`、`SHALL`、`SHOULD` 与 `MAY` 依 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 解释 |
| **权威核心锚点** | [`spec/01`](../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md)、[`spec/02`](../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md)、[`spec/03`](../../spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md)、[`spec/05`](../../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md)、[`spec/06`](../../spec/06_VERIFICATION_AND_WALL2_TCB.md)、[`spec/07`](../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md)、[`spec/08`](../../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md) |

## 1. 域范围与 MECE 子域划分

实时交互软件——游戏引擎、确定性多人仿真、空间/CAD 3D 内核以及低延迟音视频 DSP——同时施加四项传统语言难以统一的工程约束：跨架构逐比特确定性、零垃圾回收停顿的亚毫秒至 16.6 ms 硬截止时间预算、跨数千实体的缓存局部性面向数据变更（且无借用检查器摩擦），以及与原生 GPU 和音频硬件驱动的安全互操作。

本规范将域 `D07` 划分为四个互斥且穷尽（MECE）的子域，并将每项需求映射至既有 `Gift Core v1.0` 原语、既有 Wall-2 微内核以及冻结线协议（`GFABI1`、`GFCBOR1`、`GSP2`、`GFTREC01`、`GFPORT1`、`BudgetEntryV1`），实现**零新增全局关键字**与**零 Wall-2 SLOC 扩张**。

### 1.1 子域 7.1：确定性锁步多人联机与回滚网络同步（Rollback Netcode）

范围：固定步长仿真 Tick、确定性刚体与运动学物理、点对点锁步及 GGPO 风格回滚网络同步、失步检测、确定性重放与自动回归极小化。

核心机制：
1. **逐比特精确算术基底**：权威仿真状态 `MUST` 采用定点数算术（`Decimal<S>` 或带 SI `unit` 量纲检查的定标定宽 `I64`/`I128` Q 格式），或 Gift 的确定性浮点档位（依据 `spec/05` §3.2 `R-02`，采用 IEEE 754-2019 `roundTiesToEven` 下的 `F32`/`F64`、可观测比特边界上的规范静默 NaN、禁用隐式 FMA 与 FTZ/DAZ，以及基于 `CORE-MATH` 的 `gift-libm` 超越函数）。Zone A 中的并行浮点归约 `MUST` 使用固定输入索引二叉树（`spec/03` §4.1），使 1 核、4 核与 $P$ 核执行产出完全相同的比特模式。
2. **确定性熵源**：一切玩法随机性（过程生成、匹配平局决胜、AI 抖动、粒子种子）`MUST` 独占来源于锁定 12 轮 `ChaCha12` 的 `port DetRng`（`spec/05` §3.4 `R-04`），严禁使用操作系统随机源或硬件 `RDRAND`。
3. **回滚快照与重放日志**：周期性及逐 Tick 回滚检查点通过 `GSP2`（64 字节小端头 + `GFCBOR1` 规范载荷 + 32 字节 `BLAKE3_keyed` MAC，`spec/07` §3.5）序列化，并以 `CausalFrame` 哈希（`causal_hash_blake3`）作为 $O(1)$ 失步校验和。输入流与网络到达事件直接写入 `GFTREC01`（32 字节文件头 + 48 字节链式帧头 + `GFCBOR1` 载荷 + 32 字节 `tail_chain_blake3`），支持单命令确定性重放及 `ddmin_dst` 极小失步用例收缩（`spec/08` §2.2）。

### 1.2 子域 7.2：实体-组件-系统（ECS）与代际内存池面向数据设计

范围：高吞吐实体存储、结构体数组（SoA）原型表、缓存行对齐组件遍历、代际句柄生命周期，以及零 GC 停顿与零引用计数抖动的多核系统并行。

核心机制：
1. **SoA 原型布局与缓存行打包**：组件列存放在固定容量或 Slab 支撑的 SoA 数组中，由中端缓存行打包器（`crates/gift-ir/src/liveness_layout.rs`）按 `CACHE_LINE_SIZE`（x86-64 与标准 ARM64 为 64 B；宽缓存行目标为 128 B）打包；当并行分支写入同一缓存行时，编译期触发 `W-MEM-FALSE-SHARING` 诊断（`spec/03` §4.1）。
2. **零 GC 帧预算与 Perceus 原地复用**：实体与组件更新采用 MVS-2a 逻辑值语义，当 `rc_word == 1 && scoped_freeze_cnt == 0` 时由 Perceus 降级为 $O(1)$ 原地覆写（`spec/03` §1.2–1.3）。全部热仿真内核均强制 `never: CowClone`（等价于 `within CowClone(0) { ... }`，由 `tcb/gift-mk-memir` 以 `cow_fallback_count == 0` 失败关闭核验），保证帧 Tick 内零隐式分配与零深拷贝。
3. **代际句柄**：实体引用为纯值二元组 `EntityId { #1 slot: U32, #2 gen: U32 }`（无 `usize`、无裸指针）。过期句柄解引用通过代际比对在 $O(1)$ 内确定性拒绝，杜绝悬垂指针与释放后使用。

### 1.3 子域 7.3：实时音频与视频 DSP

范围：在严格亚 3 ms 音频截止时间与零丢帧（zero-dropout）约束下运行的硬实时音频渲染回调（合成器、混音器、二阶/FIR/IIR 滤波器、空间化器、DAW 插件内核）以及确定性视频/帧缓冲 DSP 内核。

核心机制：
1. **Zone A 音频回调隔离**：音频回调严格运行于 Zone A（`core_m0`），静态禁止堆分配（`Box`、`Vec`、`String`、`Rc`、`Arc`、映射）、锁与原子操作（`E-MEM-ATOMIC-ZONE`）、环境时钟/系统调用/IO（`E-ZONE-BOUNDARY`）、Panic 构造、未守卫 `/` 或 `%` 以及静默 `CowClone` 回退。
2. **静态栈界与帧时间界**：Gate 2（`tcb/gift-mk-memir`）独立重算调用图最坏栈消耗并强制 `MAX_STACK_FRAME_BYTES = 16_384`（16 KiB）且零递归环。Tier 1 AARA（$d \le 2$ 线性规划）配合 Wall-2 `0b111 RES_CONS`（`gift-tcb-core`）证明固定采样块长度（如 32、64、128 或 256 帧）上的静态操作次数上界，Gate 0（`tcb/gift-mk-src-za`）则验证每个循环的严格递减终止测度。
3. **无锁控制面-音频面交接**：来自 Zone B 的 UI/自动化参数更新仅能通过预分配单生产者单消费者（SPSC）环形缓冲区跨入 Zone A 音频回调，由 Zone B `port Atomic`（仅允许 `Acquire`/`Release`；依据 `spec/03` §4.2 `E-MEM-ORDERING-ILLEGAL` 永久禁止 `Relaxed` 与 `Consume`）介导，并由 Zone C 音频宿主 `port`（`cpal` / CoreAudio / ASIO / PipeWire）驱动。

### 1.4 子域 7.4：图形、着色器、WebGPU 与空间/CAD 3D 管线

范围：计算与渲染着色器生成、宿主到 GPU 缓冲区 ABI 一致性、浏览器部署的 WebAssembly/WebGPU 引擎，以及高精度空间/CAD 几何内核（CSG、B-rep 谓词、网格剖分、BVH 遍历）。

核心机制：
1. **经验证 SPIR-V 1.6 计算发射**：`crates/gift-codegen/src/spirv_emit.rs` 零外部依赖将 `UpqModule` 内核直接编译为确定性小端 SPIR-V 1.6（`SPIRV_MAGIC = 0x07230203`、`SPIRV_VERSION_1_6 = 0x00010600`）。Wall-2 微内核 `tcb/gift-mk-gpu-spirv`（`MK_ID = 8`、`GIFT-MK-GPU-SPIRV-V1\0`）独立审计发射的字流，校验有效 ID 界、调用图无环性（`RecursiveCallDetected`）、工作组共享内存上限（`SpirvLimits::DEFAULT = 32 KiB`）、结构化控制流（`UnstructuredDivergentBranch`）与屏障一致性（`NonUniformBarrier`）。
2. **WebGPU/WGSL 与 Wasm-Det 浏览器引擎**：在 Tier 2 `profile-compute` 下，经验证 SPIR-V / 计算 IR（通过 Wall-1 中的 `naga`）投影为面向 WebGPU 运行时的 WGSL。浏览器引擎逻辑经 `crates/gift-codegen/src/wasm_emit.rs` 编译为 Wasm-Det 并由 Wall-2 `tcb/gift-mk-mach-wasm`（`MK_ID = 6`）审计，强制有界线性内存（`DEFAULT_MAX_PAGES = 256` = 16 MiB）、零共享内存/原子 `0xFE` 操作码（`AtomicOpcodeForbidden`）、确定性 `trunc_sat` 与规范静默 NaN。
3. **空间/CAD 精确几何与 SI 单位**：CAD 内核中的拓扑定向与求交谓词采用精确整数/定点数算术（`I64`/`I128`、`Decimal<S>`）及编译期 SI `unit` 量纲代数（米、弧度、千克、秒）消除比例/单位错配缺陷；下游渲染网格剖分则使用确定性 `F32`/`F64`（`CORE-MATH`）配显式 `GFABI1` 顶点/索引缓冲区布局。

## 2. 向 Gift 核心原语的精确映射（三区制架构）

依赖关系 `MUST` 严格保持单向（`Zone C -> Zone B -> Zone A`，`spec/02` §5.2 Gate 6）。`D07` 的每个子系统均干净映射至三个区域之一，零新增关键字、零 Wall-2 TCB 扩张：

| 子系统 / 工作负载 | 所在区域 | 使用的 Gift 核心原语 | Wall-2 验证门禁 | 禁止操作 |
| :--- | :---: | :--- | :--- | :--- |
| **物理、固定 Tick 仿真、ECS 内核、音频 DSP、CAD 谓词** | **Zone A**（`core_m0`） | 纯全函数 `fn`、`I64`/`I128`/`Decimal<S>`/`F32`/`F64`（`CORE-MATH`）、SI `unit`、`always`/`keep`/`never`、`never: CowClone`（`forbid_cow_clone`）、代际 `EntityId`、`FrozenTopologyArena<T>`、`FrozenView<T>` | Gate 0（`gift-mk-src-za`）、Gate 1（`gift-tcb-core`）、Gate 2（`gift-mk-memir`：`<= 16 KiB` 栈、`cow_fallback_count == 0`） | 堆分配、`port`、`port Atomic`、`PtrInt`、未守卫 `/` 或 `%`、无界循环、`CowClone`、环境时钟/IO |
| **GPU 计算内核** | **Zone A**（`profile-compute`） | 定宽标量/向量/数组上的纯全函数 `fn`、`GFABI1` 对齐缓冲区结构体、显式工作组边界 | Gate 0（`gift-mk-src-za`）、`gift-mk-gpu-spirv`（`MK_ID = 8`：结构化 CFG、屏障一致性、`<= 32 KiB` 工作组 RAM、无递归） | 递归、非一致屏障、动态分配、`Secret<T>`（`R-01`）、非结构化发散分支 |
| **Wasm-Det 浏览器仿真与重放引擎** | **Zone A / B**（`wasm`） | 经 `wasm_emit.rs` 降级的确定性 `UpqModule`、`GFTREC01` / `GSP2` 快照编解码、`port DetRng`（`ChaCha12`） | `gift-mk-mach-wasm`（`MK_ID = 6`：默认 `<= 256` 页 / 16 MiB、零 `0xFE` 原子指令、有界内存上限） | 共享线性内存、Wasm 线程/原子指令、松弛 SIMD、`Secret<T>`（`R-01`） |
| **资产流式加载、回滚环、网络同步编排、音频控制面** | **Zone B**（`dist_m2`） | 线性 `BufLease<S, N>` + `OrphanDmaTable`（`io_uring`/IOCP）、`CausalFrame`、`Outcome4`、`within (BudgetEntryV1)`、`port Atomic`（`Acquire`/`Release`/`AcqRel`/`SeqCst`）、`port DetRng`、`GSP2`/`GFTREC01` | Gate 1（`gift-tcb-core`）、Gate 2（`gift-mk-memir` 校验线性 `BufLease` 与 `Tier L-Adj` 回滚） | 环境挂钟截止时间（`E-TIME-WALL-IN-DEADLINE`）、`Relaxed`/`Consume` 原子序（`E-MEM-ORDERING-ILLEGAL`）、`PtrInt`、`Cancel`/`Halt` 自动重试 |
| **Vulkan、Metal、WebGPU、SDL3、Winit、cpal、XR/CAD 原生驱动** | **Zone C**（`app_host`） | `port` 接口、`GFABI1` + `S1 GFPORT1`（96 B）、`Untrusted<T>` 入口包装、`PtrInt`、Panic 防火墙（`Outcome4::HALT`）、`MXCSR`/`FPCR` 保存恢复（`R-02`）、Level 0 SFI（`RLBox`/`Wasm-Det`）或 `trusted_native.lock` 逃生舱 | `gift-verdict-mux`（将 `trusted_native.lock` 边界降级为 `Trust`；绝不洗白为 `Proven`） | 跨 `GFABI1` 导出 `Secret<T>`（`E-ABI-SECRET-EXPORT`）或裸 `ZstLinear`（`E-ABI-LINEAR-ZST-FORBIDDEN`）、未捕获异常展开 |

### 2.1 Zone A（`core_m0`）：零分配 Tick、DSP 与物理内核

Zone A 内核编译为独立 `#![no_std]` 兼容纯状态跃迁，在调用方拥有的状态与固定暂存缓冲区上运行：
- **零静默克隆（`forbid_cow_clone`）**：`never: CowClone`（编译为 `within CowClone(0)`）在 Zone A 全域隐式强制执行（`spec/03` §1.4）。任何试图变更有效唯一性 $\mathcal{U}_{\text{eff}}(p) = \mathbf{Shared}_\omega$ 路径的企图均在编译期被 `E-MEM-PROMOTE-FORBIDDEN` 拒绝，Gate 2（`tcb/gift-mk-memir`）亦独立拒绝任何 `cow_fallback_count > 0` 的 MemIR 证书（`ForbiddenCowFallback`）。
- **16 KiB 静态栈上限**：`gift-mk-memir` 跨调用图每个函数重算最小帧尺寸（`FRAME_PROLOGUE_BYTES = 16`、`BOX1_SLOT_BYTES = 8`、`BORROW_SLOT_BYTES = 8`、`SPILL_SLOT_BYTES = 8` 加局部槽），拒绝环状调用图（`RecursiveCallCycle`）、拒绝篡改后的编译器声明（`TamperedStackFrameBound`），并强制 `<= 16_384` 字节（`StackFrameExceedsBound`）。因此大型 ECS 组件表与 DSP 延迟线始终驻留于调用方按值/视图传入的预分配内存池缓冲区中，绝不置于调用栈上。
- **代际句柄**：所有跨实体引用（父/子变换、关节目标、空间 BVH 叶节点、音频声部句柄）均采用 `EntityId { #1 slot: U32, #2 gen: U32 }`。因其为无内部可变性、无生命周期参数的纯 `Copy` 值，天然满足 `Copy ∧ Send ∧ Codec ∧ Persisted ∧ PureFrozen`（`spec/02` §5.1）。

### 2.2 Zone B（`dist_m2`）：资产流式加载、回滚网络同步与大厅编排

Zone B 通过显式效应行（`by NetPort, StoragePort, DetRng`）与确定性 `Outcome4` 跃迁协调 I/O、网络、资产流式加载与帧调度：
- **零 `Pin` 资产流式加载**：纹理 Mipmap、几何块与音频分轨经由严格线性的 `BufLease<S, N>`（`S ∈ {Idle, Submitted, Completed}`，`spec/03` §3）从 NVMe/磁盘流式读取。若玩家在 DMA 读取在途时传送或取消场景加载，运行时在 $O(1)$ 内将 `op_token` 登记至 `OrphanDmaTable` 并发起 `IORING_OP_ASYNC_CANCEL` / `CancelIoEx`，在不阻塞帧循环的前提下杜绝 DMA 释放后使用。
- **回滚与大厅编排**：网络数据包入口以 `Untrusted<Bytes>` 从 Zone C 传入，经 `GFCBOR1`（`MAX_DEPTH = 64`、`MAX_ALLOC_BYTES = 16 MiB`、零尾随字节）校验后注入确定性回滚环形缓冲区。大厅与匹配工作流可利用 `Persisted` CPS 帧（`GSP2` + `GFCPS1`）跨网络往返挂起，由 Gate 1（`E-CAP-NOT-PERSISTED`）静态强制。

### 2.3 Zone C（`app_host`）：图形、窗口与音频宿主绑定

Zone C 将全部平台相关的轮子优先原生绑定隔离于类型化 `port` 声明之后：
- **图形与窗口轮子**：Vulkan（`ash`）、Metal（`objc2-metal`）、WebGPU（`wgpu`）以及窗口/输入（`SDL3`、`winit`）严格在 Zone C 经由 `GFABI1` 与 `S1 GFPORT1`（96 字节固定结构体）绑定。每次回调与 FFI 返回均穿越不可绕过的 Panic 防火墙（将任意宿主 Panic/展开转为 `Outcome4::HALT`）并保存/恢复 `MXCSR`/`FPCR`（`spec/05` §3.2 `R-02`），使驱动侧 FTZ/DAZ 或舍入模式修改永不破坏 Zone A 物理确定性。
- **音频硬件轮子**：`cpal`（封装 CoreAudio、WASAPI、ALSA、PipeWire、AAudio）绑定于 Zone C，在设备初始化阶段（Zone B/C）分配音频环形缓冲区，并在实时音频线程上零堆、零锁直接调用编译后的 Zone A DSP 内核。
- **FFI 隔离分级**：纯 CPU 编解码器与第三方资产解析器（PNG、glTF、Ogg/Opus、Draco）`MUST` 运行于 Level 0 SFI（`RLBox` / `Wasm-Det` 沙箱，`spec/08` §5）下且全部输出包装为 `Untrusted<T>`。需直接内核 ioctl/MMIO 访问的硬件图形与音频驱动采用经审计的 `trusted_native.lock` 逃生舱（逐符号哈希钉扎，在 `gift-verdict-mux` 中单调将宿主边界裁决降级为 `Trust`）。

## 3. 压力测试分析与零关键字缺口闭合

以下四类反复出现的工程失效模式常在主流语言中击垮实时引擎；下述展示 `Gift Core v1.0` 如何在不新增任何关键字、不增加任何 Wall-2 TCB 代码的前提下闭合每一项缺口。

### 3.1 缺口 1：无需与借用检查器搏斗的 ECS 原型借用

**失效模式**：在 Rust 中遍历 ECS 世界时，系统 A 在读取 `Position` 与 `Mass` 的同时修改 `Velocity`，或两实体相互作用（如实体 `i` 与实体 `j` 的碰撞响应），极易触发整结构体借用冲突（`cannot borrow world as mutable because it is also borrowed as immutable`），或迫使引入运行时 `RefCell`/`RwLock` 开销与 `unsafe` 指针强转。

**Gift 零关键字闭合**：
1. **Place Trie 不相交字段切分（`spec/03` §1.3 & §2.2）**：Gift 的 Place Trie 按字段投影（`world.positions`、`world.velocities`、`world.masses`）追踪初始化与借用状态。对 `world.positions` 取 `FrozenView<T>` 的同时原地修改 `world.velocities` 可被 Place Trie 静态证明不相交，零生命周期标注绕过整对象 `scoped_freeze_cnt` 阻塞。
2. **MVS-2a + Perceus 原地复用（`spec/03` §1.1–1.2）**：系统按值接收原型列（或世界）并返回更新后的值。因 `world.velocities` 满足 `rc_word == 1 && scoped_freeze_cnt == 0`，Perceus 将函数式更新直接编译为底层 SoA 缓冲区的零分配原地变更。`never: CowClone` 将任何意外别名转为编译期错误（`E-MEM-PROMOTE-FORBIDDEN`），而非静默掉帧尖峰。
3. **代际索引 + `FrozenTopologyArena<T>`（`spec/03` §4.1）**：针对成对实体碰撞（`i != j`）或多核系统分块，进入并行或成对区域时将组件 Slab 包装于词法 `FrozenTopologyArena<T>`（在作用域内冻结分配与扩容）。连续并行分块使用 `split_slots_mut`（由八边形域静态证明不相交，重叠报 `E-MEM-DISJOINT-FAIL`）；离散实体对使用 `with_disjoint_mut(id_a, id_b)`，在 $O(1)$ 内一次性校验 `id_a.slot != id_b.slot` 并授予两槽同时独占可变访问。

### 3.2 缺口 2：16.6 ms 帧与 2.6 ms 音频硬截止时间强制执行

**失效模式**：软性尽力剖析仅在上线后才捕获掉帧。60 Hz 帧（16.67 ms）或 128 采样 @ 48 kHz 音频回调（2.67 ms）内的无界循环、意外分配、过深调用栈或优先级反转锁均会导致可见卡顿或可闻 xrun。

**Gift 零关键字闭合**：
1. **静态 Zone A 证明层（编译期 + Wall-2）**：
   - Zone A 中每个循环 `MUST` 携带静态校验的严格递减终止测度（`gift-mk-src-za`、`NonDecreasingMeasure`），防止物理求解器无限迭代或 DSP 循环失控。
   - Tier 1 AARA（$d \le 2$ LP）+ Wall-2 `0b111 RES_CONS` 认证抽象操作代价上界为 `entity_count` 或 `sample_frames`（如 `frames <= 256`）的线性/二次函数。
   - Gate 2（`gift-mk-memir`）保证 `stack_frame_bytes <= 16_384` 且 `cow_fallback_count == 0`。
2. **确定性 `within` 预算层（Zone B 运行时，`S2 BudgetEntryV1`）**：
   - 帧编排将非关键子系统（AI 寻路、粒子生成、后台资产解压）包裹于 `within (frame_budget) { ... }`，使用冻结 24 字节 `BudgetEntryV1` 接缝（`resource_kind`：`1 = CPU_FUEL`、`2 = HEAP_BYTES`、`3 = IO_OPS`、`5 = LOGICAL_TIME_NS`；`spec/07` §5 `S2`）。
   - 返回时 Core 强制单调消耗（`consumed_before <= consumed_after <= limit`）并拒绝任何篡改 `limit` 或 `flags` 的行为。当软子系统耗尽其燃料片时，它确定性让出（`Outcome4::CANCEL`）而非击穿 16.6 ms 渲染截止时间，将剩余工作推迟至下一 Tick。
3. **硬音频线程隔离**：Zone A 音频回调甚至无需进入 `BudgetEntryV1` 动态检查；其有界性在编译期静态消解，Zone C 宿主驱动在零锁、零系统调用的操作系统实时线程上直接运行该回调。

### 3.3 缺口 3：回滚状态序列化确定性

**失效模式**：若两节点（如 Windows x86-64 vs macOS ARM64 vs 浏览器 Wasm-Det）在 10,000 个 Tick 后因未初始化结构体填充、非规范 NaN 载荷、`libm` 超越函数分歧、平台相关 `usize` 宽度、哈希表遍历序或宿主 FPU 控制字漂移而产生 1 比特分歧，回滚网络同步即灾难性失败。

**Gift 零关键字闭合**：
1. **零平台位宽泄漏**：词法层禁止 `usize`/`isize`（`E-SYN-NO-UNSAFE`）；`PtrInt` 永久标记 `!Codec`、`!DetHash`、`!Persisted`、`!ZoneA`（`spec/02` §4.1）。
2. **零填充熵**：`ZERO-PAD-INVARIANT`（`spec/05` §3.4 `R-04`、`spec/07` §3.3）要求所有后端显式以 `0x00` 清零全部对齐填充与非活跃联合体字节。
3. **规范编码与有序容器**：回滚快照在 `GSP2` 帧内经 `GFCBOR1`（RFC 8949 CDE：最短整数、规范映射键序、永久 `#N` 字段标签、1 字节 `0xF6` ZST 哨兵）序列化；编译器与运行时容器统一使用确定性 `BTreeMap`/`BTreeSet`（零随机哈希遍历）。
4. **逐比特数学与熵源**：全部 6 个后端链接 `CORE-MATH` `gift-libm`（`<= 0.5 ULP`），在可观测边界强制 IEEE 754-2019 RNE 与规范静默 NaN，跨 Zone C FFI 保存/恢复 `MXCSR`/`FPCR`，采用固定二叉树并行浮点归约，并将 `port DetRng` 锁定为 `ChaCha12`。
5. **持续差分校验**：`giftc build --verify-diff`（`crates/gift-runtime/src/diff_oracle.rs`）与 `GFTREC01` 重放跨 `UpqVm`、原生 ELF64/Mach-O/PE32+ 与 `Wasm-Det` 目标验证逐比特一致的 `causal_hash_blake3` 摘要。

### 3.4 缺口 4：着色器 / 宿主 ABI 结构体布局一致（`GFABI1` <-> SPIR-V / WGSL）

**失效模式**：当 CPU 宿主结构体与 GPU uniform/storage 缓冲区结构体在字段偏移、向量对齐（如 `vec3` 16 字节对齐 vs 12 字节宿主大小）或编译器重排字段上存在分歧时，会引发静默画面损坏或 GPU device-lost 故障。

**Gift 零关键字闭合**：
1. **零字段重排、零空位压缩**：`GFABI1`（`spec/07` §3.3）冻结声明序字段布局与标准自然对齐，禁止编译器字段重排与空位优化，并保证 `ZERO-PAD-INVARIANT`。
2. **编译期 `TypeDesc` 与 `GFI2-GUA` 布局指纹**：`type_desc.<T>()`（`spec/02` §3.4）沿 `G_const` 在编译期折叠精确字段偏移、位宽与 `#N` 标签，同时 `GFI2-GUA` 将布局摘要提交至 `abi_layout_root_sha256`（`spec/07` §3.2）。宿主代码与着色器编译间的任何布局漂移均立即使构建缓存失效并触发 `gift compat-check` 失败。
3. **显式 GPU 安全子集**：跨宿主 `GFABI1` 与 SPIR-V `std430`/`std140` 或 WGSL storage/uniform 缓冲区共享的结构体遵循由 `profile-compute` 发射器静态检查的四条规则（零新增关键字）：
   - 仅允许定宽 GPU 原生基本类型（`I32`、`U32`、`F32`、定长 `Array<T, N>` 及嵌套 GPU 安全记录；`I64`/`U64` 仅在 Vulkan/SPIR-V 启用 `CAPABILITY_INT64` 时允许，纯 WebGPU WGSL 禁止）。
   - 对 `std140` uniform 块与 `vec3` 等价元组使用显式 16 字节对齐填充字段（`#k pad0: U32`），使宿主 `GFABI1` 大小与步幅逐字节等于 SPIR-V `ArrayStride` 与 `MemberOffset`。
   - 零 `ZstLinear` 字段（`E-ABI-LINEAR-ZST-FORBIDDEN`）且零 `Secret<T>` 字段（`E-ABI-SECRET-EXPORT`、`R-01`）。
   - 直接通过 `TypeDesc` 常量上的 `always` 不变量表达精确大小/对齐断言（零宏、零 `#[repr(C)]` 注解）。

## 4. 规范惯用 Gift v1.0 代码蓝图

以下蓝图严格遵循冻结的 21 关键字 LL(1) 文法（`crates/gift-syntax/src/token.rs`）、换行 ASI 规则（`crates/gift-syntax/src/asi.rs`）、`#N` 永久线标签、`always`/`never`/`keep` 内联契约、`check ... else` 扁平守卫、`Array<T, N>` 定容 Slab、SI `unit` 声明以及三区制分离。全文零 `@` 属性、零分号、零 `::` 词元、零 `mut`/`unsafe`/`usize` 关键字。

```gift
// ============================================================================
// Domain D07 Canonical Blueprint: ECS Physics, Rollback Tick, Audio DSP & GPU
// ============================================================================

unit Meter
unit Second
unit Hertz

// Shared GFABI1 / GFCBOR1 Value Types (Zone A Pure: Copy, Send, Codec, PureFrozen)

type EntityId {
  #1 slot: U32
  #2 gen: U32
}

// Fixed-point Q16.16 (1.0 == 65536) for bit-exact cross-architecture lockstep physics
type Vec2Q16 {
  #1 x: I64
  #2 y: I64
}

type InputCmd {
  #1 frame: U64
  #2 player_slot: U32
  #3 move_x_q16: I64
  #4 move_y_q16: I64
  #5 buttons: U32
}

// GFABI1 <-> SPIR-V std430 / WGSL 32-byte aligned GPU particle buffer record
type GpuParticle32 {
  #1 pos_x: F32
  #2 pos_y: F32
  #3 vel_x: F32
  #4 vel_y: F32
  #5 color_rgba: U32
  #6 life_ticks: U32
  #7 flags: U32
  #8 pad0: U32
}

type SimErr = | InvalidSlot | StaleGeneration | StepOutOfBounds | BudgetExhausted

// SoA ECS Archetype Table (fixed 64-entity slab, zero heap allocation in Zone A)
type PhysicsWorld {
  #1 tick: U64
  #2 active_count: U32
  #3 generations: Array<U32, 64>
  #4 positions: Array<Vec2Q16, 64>
  #5 velocities: Array<Vec2Q16, 64>
}

// Zone A (core_m0): Deterministic ECS Physics Tick (Zero Alloc, Zero CowClone)

fn integrate_step_zone_a(world: PhysicsWorld, dt_q16: I64) -> PhysicsWorld {
  always valid_count: world.active_count <= 64
  always bounded_dt: dt_q16 >= 0 && dt_q16 <= 65536
  never cow_clone: CowClone

  bind next_pos = world.positions
  bind count = world.active_count

  // Place Trie proves world.velocities (read) and next_pos (write) are disjoint.
  // Perceus reuses next_pos in-place (rc_word == 1 && scoped_freeze_cnt == 0).
  for idx in 0..count {
    bind p = next_pos[idx]
    bind v = world.velocities[idx]
    bind dx = (v.x * dt_q16) >> 16
    bind dy = (v.y * dt_q16) >> 16
    next_pos[idx] = Vec2Q16 { x: p.x + dx, y: p.y + dy }
  }

  bind updated = PhysicsWorld {
    tick: world.tick + 1,
    active_count: world.active_count,
    generations: world.generations,
    positions: next_pos,
    velocities: world.velocities
  }
  keep tick_monotone: updated.tick == world.tick + 1
  keep count_preserved: updated.active_count == world.active_count
  updated
}

fn apply_player_impulse(world: PhysicsWorld, target: EntityId, cmd: InputCmd) -> PhysicsWorld? {
  always valid_count: world.active_count <= 64
  never cow_clone: CowClone

  check target.slot < world.active_count else SimErr.InvalidSlot
  check world.generations[target.slot] == target.gen else SimErr.StaleGeneration

  bind next_vel = world.velocities
  bind cur = next_vel[target.slot]
  next_vel[target.slot] = Vec2Q16 {
    x: cur.x + cmd.move_x_q16,
    y: cur.y + cmd.move_y_q16
  }

  PhysicsWorld {
    tick: world.tick,
    active_count: world.active_count,
    generations: world.generations,
    positions: world.positions,
    velocities: next_vel
  }
}

// Zone A (core_m0): Hard Real-Time Audio DSP Kernel (128-sample @ 48 kHz = 2.67 ms)

type OnePoleState {
  #1 z1_q24: I64
  #2 coeff_q24: I64
  #3 gain_q24: I64
}

type AudioBlock128 {
  #1 samples_q24: Array<I64, 128>
}

fn clamp_q24(sample: I64) -> I64 {
  bind max_val = 8388607
  bind min_val = 0 - 8388608
  when sample > max_val {
    max_val
  } else when sample < min_val {
    min_val
  } else {
    sample
  }
}

fn dsp_process_block_128(state: OnePoleState, block: AudioBlock128) -> (OnePoleState, AudioBlock128) {
  always stable_coeff: state.coeff_q24 >= 0 && state.coeff_q24 <= 16777216
  always bounded_gain: state.gain_q24 >= 0 && state.gain_q24 <= 33554432
  never cow_clone: CowClone

  bind out_samples = block.samples_q24
  bind z1 = state.z1_q24
  bind one_minus_a = 16777216 - state.coeff_q24

  // Fixed 128-iteration loop: statically discharged by Gate 0 (termination),
  // Gate 2 (<= 16 KiB stack, 0 CowClone), and Tier 1 AARA + RES_CONS.
  for i in 0..128 {
    bind x = out_samples[i]
    bind filtered = ((x * one_minus_a) + (z1 * state.coeff_q24)) >> 24
    z1 = clamp_q24(filtered)
    bind scaled = (z1 * state.gain_q24) >> 24
    out_samples[i] = clamp_q24(scaled)
  }

  bind next_state = OnePoleState {
    z1_q24: z1,
    coeff_q24: state.coeff_q24,
    gain_q24: state.gain_q24
  }
  keep filter_bounded: next_state.z1_q24 >= (0 - 8388608) && next_state.z1_q24 <= 8388607
  (next_state, AudioBlock128 { samples_q24: out_samples })
}

// Zone C (app_host) Port Declarations (Isolated Host / GPU / Audio Drivers)

port NetPort {
  fn poll_remote_input(frame: U64) -> Untrusted<InputCmd>?
}

port GpuDispatchPort {
  fn submit_particles(particles: FrozenView<Array<GpuParticle32, 64>>) -> U32
}

port SnapshotPort {
  fn save_gsp2(tick: U64, world: FrozenView<PhysicsWorld>) -> U32
  fn record_gftrec01(cmd: InputCmd) -> U32
}

// Zone B (dist_m2): Frame-Budgeted Rollback Orchestration

fn run_frame_zone_b(
  world: PhysicsWorld,
  target: EntityId,
  local_cmd: InputCmd,
  frame_budget_ns: U64
) -> PhysicsWorld? by NetPort, GpuDispatchPort, SnapshotPort {
  always positive_budget: frame_budget_ns > 0

  within (frame_budget_ns) {
    bind _rec = SnapshotPort.record_gftrec01(local_cmd)
    bind stepped = apply_player_impulse(world, target, local_cmd)?
    bind next_world = integrate_step_zone_a(stepped, 1092)
    bind _snap = SnapshotPort.save_gsp2(next_world.tick, next_world)
    next_world
  }
}
```

## 5. 性能与帧预算矩阵

下表将具体实时截止时间映射至 Gift 的三区放置、栈/内存上限与验证门禁。执行延迟为针对目标硬件运行器测量的架构预算上限；静态界（栈尺寸、工作组 RAM、Wasm 页数、零 `CowClone`）则在编译期与 Wall-2 核验期机械强制执行。

| 工作负载档位 | 硬截止时间 | 所在区域 | 目标后端 | 栈与内存上限 | 验证与预算强制 |
| :--- | :---: | :---: | :--- | :--- | :--- |
| **60 Hz 权威仿真 Tick** | `16.67 ms` | Zone A | 直接 LLVM IR / Cranelift / ELF64 / Mach-O64 / PE32+ | `<= 16 KiB` 栈（`gift-mk-memir`）；`0` 堆分配；`0` `CowClone` | Gate 0（`gift-mk-src-za`）+ Gate 2（`gift-mk-memir`）+ AARA `RES_CONS` + `GSP2`/`GFTREC01` 差分重放 |
| **120 Hz / 240 Hz 竞技 / VR Tick** | `8.33 ms` / `4.17 ms` | Zone A | 直接 LLVM IR + 原生 AVX2/NEON（`simd_native.rs`） | `<= 16 KiB` 栈；64 B/128 B 缓存行对齐 SoA Slab | Gate 0 + Gate 2 + 八边形 `split_slots_mut` 不相交证明 + `W-MEM-FALSE-SHARING` 清零 |
| **回滚重仿真窗口（8 Tick）** | 16.67 ms 帧内 `<= 8.0 ms` | Zone A + Zone B | 直接原生 + `Wasm-Det` | 8 个 `GSP2` 快照预分配环（`<= 16 MiB` `GFCBOR1` 上限） | `within (BudgetEntryV1)` 燃料上限 + `ChaCha12` `DetRng` + `GFTREC01` 重放 + `ddmin_dst` |
| **音频 DSP 回调（128 采样 @ 48 kHz）** | `2.67 ms` | Zone A | 直接原生（x86-64 / AArch64） | `<= 16 KiB` 栈；`0` 堆；`0` 锁；`0` 系统调用 | Gate 0（严格停机）+ Gate 2（`cow_fallback_count == 0`）+ AARA $d \le 2$ 静态采样块上界 |
| **超低延迟 DSP（32 采样 @ 48 kHz）** | `0.67 ms` | Zone A | 直接原生 + SLP/NEON/AVX2 | 目标 `<= 8 KiB`（硬 Wall-2 上限 `<= 16 KiB`）；`0` 堆 | Gate 0 + Gate 2 + Zone B `port Atomic`（`Acquire`/`Release`）SPSC 环 |
| **GPU 计算分发（粒子 / 剔除 / 蒙皮）** | `<= 4.0 ms` GPU 帧片 | Zone A（`profile-compute`）+ Zone C（`wgpu`/`ash`） | `spirv_emit.rs`（SPIR-V 1.6）/ WGSL | `<= 32 KiB` 工作组共享 RAM（`SpirvLimits::DEFAULT`）；`GFABI1` 零拷贝缓冲 | `gift-mk-gpu-spirv`（`MK_ID = 8`：结构化 CFG、屏障一致性、无递归、工作组上限） |
| **浏览器引擎与重放客户端** | `16.67 ms`（`rAF`） | Zone A/B（`wasm`）+ Zone C（WebGPU/JS 宿主） | `wasm_emit.rs`（`Wasm-Det`）+ `giftc bindgen --lang ts` | 默认 `<= 16 MiB` 线性 RAM（`gift-mk-mach-wasm` 中 `DEFAULT_MAX_PAGES = 256`） | `gift-mk-mach-wasm`（`MK_ID = 6`：零 `0xFE` 原子指令、有界页数）+ `trunc_sat` + 规范静默 NaN |
| **空间/CAD 精确谓词与网格剖分** | `<= 10.0 ms` 交互编辑 | Zone A | 直接原生 / `Wasm-Det` | `<= 16 KiB` 栈；调用方拥有 `FrozenTopologyArena<T>` 网格 Slab | Gate 0 + Gate 2 + SI `unit` 量纲检查 + `CORE-MATH` `gift-libm`（`<= 0.5 ULP`） |

## 6. 诚实剩余风险边界

依据 Gift 的证明层级诚实原则与信任边界准则（[`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md)、[`OPEN_GAPS.md`](../../OPEN_GAPS.md)、`spec/06`），本规范明确区分已核验机制、现存实现缺口以及不可约的数学或硬件极限。

### 6.1 活跃工程缺口（实现 vs 目标架构）

1. **SPIR-V 计算与图形管线范围**：`crates/gift-codegen/src/spirv_emit.rs` 当前为标量 `UpqModule` 计算内核发射确定性 SPIR-V 1.6 `GLCompute` 着色器（`CAPABILITY_INT64`、`LocalSize 1 1 1`），`tcb/gift-mk-gpu-spirv` 校验结构化控制流、无递归、工作组内存上限与屏障一致性。完整顶点/片元图形阶段、采样纹理/描述符、动态工作组尺寸及 `naga` 支撑的 WGSL 发射仍属 Tier 2 `profile-compute` 路线图条目。
2. **完整 VC 降级与 Level 3 / T3 提取**：Wall-2 核验当前运行于 Level 1 / T1（0 `sorry` 与 0 自定义公理的抽象 Lean 4 模型）加 Level 2 / T0 线常量与 IR 精化一致性（`OPEN_GAPS.md` `GAP-V3-01`、`GAP-V3-03`）。任意手写物理/DSP `always`/`keep`/`never` 契约尚需完整 SMT/AARA VC 降级及最终机械化 Rust-to-Lean 提取（Level 3 / T3）以闭合模型与实现间的漂移。
3. **原生多系统与硬件在环（HIL）执行**：macOS ARM64（`aarch64-macho64`）与 Windows x86-64（`pe64`）产物当前在 Linux 宿主上作结构核验（`OPEN_GAPS.md` `GAP-V1-01`）；在宣称跨平台生产认证前，仍需在 macOS Apple Silicon、Windows x86-64 及真实浏览器 WebGPU 引擎上完成原生音频/GPU/回滚耐久测试。

### 6.2 不可约的数学与物理硬边界

1. **GPU 驱动与硬件 TCB**：Vulkan、Metal、Direct3D 12 与 WebGPU 驱动在 Wall-2 之外运行特权内核态代码与专有着色器编译器（SPIR-V/DXIL/AIR -> GPU ISA）。通过 `trusted_native.lock` 链接原生图形或音频驱动会在 `gift-verdict-mux` 中显式将 Zone C 边界证据等级降级为 `Trust`；Gift 无法针对挂死、device-lost 故障或内存破坏验证专有 GPU 驱动二进制。
2. **跨厂商 GPU 浮点非确定性**：NVIDIA、AMD、Apple、Intel 与 Qualcomm 的 GPU 硬件在超越函数、FMA 收缩、次正规数刷零与线程调度序上存在差异。因此，**权威锁步多人物理与回滚状态 `MUST` 运行于 CPU Zone A**，绝不可置于 GPU 计算着色器上；`D07` 中的 GPU 管线严格限定于视觉呈现、非权威 VFX 与宿主协调的空间加速。
3. **操作系统调度器抖动与实时抢占**：编译期 AARA（$d \le 2$）与 `gift-mk-memir` 证明的是静态操作次数与栈帧上限，而非操作系统挂钟调度延迟。重负载下防止音频 xrun 仍需 Zone C 宿主配置操作系统实时调度（Linux 上 `SCHED_FIFO` / PipeWire RTKit、macOS 上 Audio Workgroups、Windows 上 MMCSS Pro Audio），无法仅靠语言语义保证。
4. **非线性物理与 CAD 代数不可判定性（`QF_NIA`）**：一般刚体碰撞流形、四元数/三角函数运动学与曲面 CAD 求交涉及非线性算术（`QF_NIA`），在一般情形下不可判定（Rice / Gödel）。在确定性 `Op-Count` 与 `rlimit` 预算下，Wall-1 求解器失败关闭返回 `Unknown` 而非假定有效；作者 `MUST` 将不变量线性化至可判定 `QF_IDL`/八边形/定点界，或记录显式 `decide("domain rationale")` 空洞并将函数证据单调降级为 `Trust`。
5. **Zone B 流式缓冲池耗尽**：Zone A 保证零分配，而 Zone B 资产流式加载依赖有限预分配 `BufLease<S, N>` 池与 `TryAlloc`。当场景超出预算流式缓冲池时，Gift 保证确定性降级（`Outcome4::FAIL` / `Outcome4::CANCEL` 与 LOD 回退）而非崩溃或 DMA UAF，但无法消除内存预算不足导致的视觉突现（pop-in）。

## 交叉引用与治理锚点

- **域总览**：[`docs/domains/README.md`](README.md) —— 十大行业 MECE 划分、原语复用矩阵与共享库路线图
- **十大行业零关键字闭合**：[`RFC-004`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) —— 双污点格（`CryptoSecret` vs `PrivacyPhi`）与零关键字库扩展
- **MECE 概念边界宪法**：[`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) —— 双轴包含边界与内在边界规则
- **架构图谱**：[`G29_world_ten_industry_domains.mmd`](../../../../diagrams/mmd/G29_world_ten_industry_domains.mmd) —— `D01`–`D10` 向三区制选择性控制与 Wall-2 TCB 的可视化映射
