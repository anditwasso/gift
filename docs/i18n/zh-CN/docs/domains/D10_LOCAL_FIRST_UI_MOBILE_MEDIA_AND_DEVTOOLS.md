> **语言**: [English](../../../../domains/D10_LOCAL_FIRST_UI_MOBILE_MEDIA_AND_DEVTOOLS.md) | **简体中文**

# D10：本地优先协同应用、响应式 UI/WebAssembly、移动/边缘、媒体管线与开发者工具链

| 元数据 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-DOMAIN-D10-2026` |
| **语言对齐** | Gift Core v1.0（冻结 21 关键字 LL(1) 表层、`v0.2.0` 27-Crate 工作区） |
| **状态** | 规范性域架构说明书 |
| **表层与 TCB 预算** | `+0` 全局关键字 · `+0` Wall-2 TCB SLOC（复用 `gift-tcb-core`、`gift-mk-mach-wasm`、`gift-mk-epoch-lens`、`gift-mk-memir`、`gift-mk-src-za`） |
| **规范性约定** | `MUST`、`MUST NOT`、`SHALL`、`SHOULD`、`MAY` 依 RFC 2119 与 RFC 8174 解释 |
| **仓库锚点** | [`llms-spec.txt`](../../../../../llms-spec.txt) · [`ARCHITECTURE.md`](../../ARCHITECTURE.md) · [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) · [`OPEN_GAPS.md`](../../OPEN_GAPS.md) · [`std/dist/ui.gift`](../../../../../std/dist/ui.gift) · [`std/sys/wasm.gift`](../../../../../std/sys/wasm.gift) · [`crates/gift-codegen/src/wasm_emit.rs`](../../../../../crates/gift-codegen/src/wasm_emit.rs) · [`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`](../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) |
| **域与宪法链接** | [域总览（`D01`–`D10`）](README.md) · [`RFC-004`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) · [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) · [`G29` 十域图谱](../../../../diagrams/mmd/G29_world_ten_industry_domains.mmd) |

## 1. 域范围与 MECE 子域分类

域 D10 统辖客户端、边缘常驻、交互式、媒体密集型及编译器工具链软件，这类软件以低延迟、间歇性断网、严格二进制/内存预算以及跨平台宿主边界为主导约束。该域划分为五个共享同一确定性核心与线协议纪律的互斥且穷尽（MECE）子域。

### 1.1 D10.1 本地优先与离线优先协同软件

本地优先软件将客户端本地副本视为主要读写权威，并在不可靠网络上异步协调状态。

- **代数 CRDT 原语**：
  - **LWW-Element-Set 与 LWW-Register**：基于状态与基于增量的寄存器和集合，按确定性 `(hlc_ts: I64, replica_id: I64)` 混合逻辑时钟元组排序，零浮点与零随机哈希表熵。
  - **RGA / Yjs 级别富文本序列**：以全局唯一不可变操作 ID `(replica_id, seq_no)` 与 `origin_left` / `origin_right` 因果链接寻址的因果字符/块序列，在无中心定序器的前提下保证并发插入的全序确定性。
  - **Merkle-CRDT 反熵同步**：内容寻址因果 DAG 在 `CAUSAL-M64\0` BLAKE3 域下哈希（`spec/07` §2），并以规范 `GFCBOR1`（RFC 8949 CDE）增量帧交换。副本先交换根哈希并仅拉取缺失因果子图，在脆弱移动网络与离线链路下极小化带宽。
- **CALM 收敛边界**：
  - **单调区（免协调）**：并半格合并（`join(a, b)`）、加法计数器与只追加 Merkle-DAG 摄入逻辑上单调，可在 Zone A 本地零网络协调执行。
  - **非单调区（显式屏障）**：墓碑垃圾回收、访问控制吊销、文档封存与乐观并发重基（`StaleSnapshot<E>` / `OccHandle<E>`）均属非单调操作，`MUST` 在 Zone B 跨越显式纪元屏障（`EpochId` + `fence_token`）。

### 1.2 D10.2 响应式 UI 与浏览器 WebAssembly

交互式用户界面要求可预测的帧步调、极小下载体积，以及应用逻辑与宿主渲染引擎之间的严格隔离。

- **签名因果 DAG UI（`std.ui`）**：基于 `std/dist/ui.gift`（`UiNode`、`UiViewport`、`UiPatch`、`UiPort`、`apply_causal_patch`、`clamp_scroll_y`），每次 UI 变更单调递增节点的 `causal_clock`（`+1`）并附带 Pass-5 签名校验（`signature_valid == 1`）。增量视图推导采用 Z-set 因果投影（有限整数权重配零权重裁剪与增量 distinct/join 维护），使更新仅触及受影响键而非重绘整棵树。
- **`< 16 KiB` 确定性 Wasm 客户端预算**：`crates/gift-codegen/src/wasm_emit.rs` 对经 `wasm-encoder` 发射并经 `wasmparser::validate` 校验的客户端校验与 UI 内核 `.wasm` 产物强制 `WASM_CLIENT_BUDGET_BYTES = 16_384`。线性内存硬封顶于 `WASM_DEFAULT_MAX_PAGES = 256`（`16 MiB`），与 Wall-2 `gift-mk-mach-wasm` 微内核及 32 位 `PTR = 4` 栈界（`MAX_STEP_STACK_BYTES = 16_384`）对齐。
- **`O(viewport)` 虚拟列表**：大型协同文档、日志与表格在 Zone A 纯粹依据 `UiViewport` 几何参数（`scroll_y`、`height_px`、`content_height_px`、`row_height_px`）计算可见索引切片 `[first_idx, last_idx)`。每帧布局与差分工作量随可见行数（`O(viewport)`）而非总数据集基数（`O(N)`）缩放。
- **WebAssembly 组件模型（WIT）绑定**：`giftc bindgen --lang wit` 将 `GFI2-GUA` 模块接口与 `GFABI1` 布局（`ZERO-PAD-INVARIANT`、24 字节 `Outcome4`、Panic 防火墙）投影为由浏览器宿主（`jco`）、Wasmtime 与边缘运行时消费的规范 WIT 接口。

### 1.3 D10.3 移动与边缘应用

移动与边缘客户端运行于严苛的操作系统生命周期回收、受限电量/热包络以及本地关系持久化之下。

- **经由 `PersistedCPS` 的 OS 挂起/恢复**：长生命周期同步工作流、多步引导向导与后台上传协调器编译为 `PersistedCPS` 状态机，跨每个挂起点的活跃局部变量 `MUST` 满足 `Persisted(T) => Codec(T) && Send(T)` 能力格规则（`E-CAP-NOT-PERSISTED` 失败关闭）。在 OS 挂起（iOS `BGTaskScheduler` 到期、Android `onStop`/进程被杀）前，Zone B 提交经认证的 `GSP2` 快照（64 字节 LE 头 + `GFCBOR1` 状态载荷 + `"GSP2-MAC\0"` 域下 32 字节尾部 `BLAKE3_keyed` MAC）。恢复时先执行恒定时间 MAC 校验再解码。
- **电量与热预算**：前后台任务声明显式 `within` 资源作用域，降级至冻结 24 字节 `S2 BudgetEntryV1` 接缝（`CPU_FUEL`、`HEAP_BYTES`、`IO_OPS`、`IO_BYTES`、`LOGICAL_TIME_NS`，及自定义 `0x8000..=0xFFFF` 热节流与耗电预算）。调用后校验单调强制 `consumed_before <= consumed_after <= limit`。
- **嵌入式 SQLite 本地优先存储**：本地持久化委托给位于 Zone C `std.sql`（带污点防御的参数化查询）与 Zone B `std.tx`（线性 `Db.Tx` 事务作用域）之后的 WAL 模式嵌入式 SQLite。应用更新时的模式升级通过纯 `EpochLens<V1, V2>` 原子 CAS 迁移执行。

### 1.4 D10.4 媒体与文档管线

媒体转码、PDF 解析/渲染与图像编解码器因不可信二进制容器与解压炸弹而构成客户端设备上风险最高的攻击面。

- **边界检查的帧封装与解析**：容器头解析（MP4 box、PNG/WebP chunk、PDF 交叉引用表）在 Zone A 基于 `std.slice` 与 `std.bounded` 视图运行，其中 `range_cert.rs`（`VerifiedRange`）与 `repr_synth.rs` 收窄整数界并消除经证安全的边界检查，同时对未守卫偏移保留失败关闭 `ArithFault::BoundsFault (0x0015)`。
- **流式零 Pin 缓冲**：解码帧与字节块流经 Zone B 线性 `BufLease<S, N>` 完成式 I/O（`std.async_io`）与无等待 `std.ring` 缓冲区，防止无界缓冲与写时拷贝帧复制（热解码循环中强制 `never: CowClone`）。
- **沙箱化编解码器隔离**：第三方原生编解码器（FFmpeg、PDFium、libwebp、平台硬件解码器）严格驻留于 `S1 GFPORT1`（96 字节规范端口描述符）之后的 Zone C，并可选包裹于 `std.wasm`（`Wasm-Det`）或 RLBox 沙箱中，配备 `WasmFuel` 指令计量、`MAX_DEPTH = 64` 结构递归上限与每解码帧 `MAX_ALLOC_BYTES = 16 MiB` 分配上限。

### 1.5 D10.5 开发者工具链、编译器、LSP 与 MCP 2.0

开发者工具要求亚 50 ms 增量编辑延迟、确定性构建可复现性，以及同时服务人类与编码智能体的无损机器可读诊断。

- **Salsa 风格 `GFI2-GUA` 早截断**：每个模块导出 256 字节 `GFI2-GUA` 摘要（`nominal_slot_root_sha256`、`abi_layout_root_sha256`、`proof_contract_root_sha256`、`dep_closure_sha256`）。名义引用在深度 1 处打断循环并按字典序排序槽键，保证函数体变更而公有签名/契约不变时实现 0/1 跳早截断。
- **端到端 `GFTSPAN1` 可追溯性**：每个词元、IR 节点（`UpqNode`）、Perceus 复用/CoW 决策、位宽收窄、求解器反例与 MARCO MUS/MCS 核均通过 `GFTSPAN1` 与离线 `gift.causal_quadruple.v1` JSONL 导出映射回精确 32 位字节偏移（`u32::MAX`，4 GiB 上限）与 UTF-16 LSP 坐标。
- **统一 CLI、LSP 3.17 与 MCP 2.0 接口面**：`gift-lsp` 从单一事实源同时服务 IDE 编辑器（LSP 3.17）与 AI 智能体（8 工具 MCP 2.0 stdio JSON-RPC 契约：`gift.check_document`、`gift.gfi2_summary`、`gift.hover_symbol`、`gift.goto_definition`、`gift.solve_decide_hole`、`gift.inlay_hints`、`gift.export_causal_quadruple`、`gift.apply_patch_preview`），共享 `--llm-compact` 管道分隔诊断并强制 `SpecImmutableGuard`，确保自动修复永不静默弱化 `always`/`keep`/`never`/`check` 契约。

## 2. 向 Gift 核心原语的精确映射

Gift 强制严格三区单调隔离（`Zone A <: Zone B <: Zone C`）。Zone C 与 Zone B 可调用 Zone A；Zone B 仅可通过类型化 `port` 边界调用 Zone C；Zone A `MUST NOT` 调用或捕获 Zone B/C 效应、`PtrInt`、`port Atomic` 或 `TestOnly` 模块（`E-ZONE-BOUNDARY`、`E-ZONE-CAPTURE-VIOLATION`）。

```text
+------------------------------------------------------------------------------+
|  ZONE A: Pure Bounded Core (`core_m0`, `#![no_std]`, `never: CowClone`)      |
|  - CRDT Join-Semilattice Algebra (LWW, RGA ordering, Merkle hash checks)     |
|  - Reactive UI State, `std.ui` Causal Patch Math, `O(viewport)` Windowing    |
|  - Media Header Bounds Validators & `GFI2-GUA` / `GFTSPAN1` Pure Reducers    |
|  Evidence: Proven (Wall 2 `GFC3-v1` + `gift-mk-src-za` + `gift-mk-memir`)    |
+--------------------------------------+---------------------------------------+
                                       | pure value call (MVS-2A, 0 lifetimes)
+--------------------------------------v---------------------------------------+
|  ZONE B: Orchestration, Sync & Lifecycle (`app_workflow`, MVS-2A + CoW)      |
|  - Merkle-CRDT Anti-Entropy Sync, Epoch Compaction & `OccHandle` Rebasing    |
|  - Mobile OS Suspend/Resume (`PersistedCPS` + `GSP2` MAC + `EpochLens`)      |
|  - Streaming `BufLease<S, N>` Media Pipelines & `WasmFuel` Codec Metering    |
|  - Incremental Salsa Query Cache, `decide` Solver & `GFTREC01` Replay        |
|  Evidence: Proven or Gated Dst (`by Sim` / `by Prop`)                        |
+--------------------------------------+---------------------------------------+
                                       | typed `port` over `S1 GFPORT1` / WIT
                                       | + `S2 BudgetEntryV1` + Panic Firewall
+--------------------------------------v---------------------------------------+
|  ZONE C: Capability-Gated Platform Hosts (`host_runtime`, `Untrusted<T>`)    |
|  - Browser: DOM, Canvas/WebGPU, IndexedDB, WebSocket/WebRTC (`jco` + Wasm)   |
|  - Mobile/Desktop: SwiftUI/Metal, Compose/Vulkan, BGTask/WorkManager         |
|  - Local Storage & Media: SQLite WAL (`std.sql`), FFmpeg/PDFium/Wasm-Det     |
|  Evidence: Trust (Fail-Closed `Untrusted<T>` Ingress + `Outcome4.HALT` Trap) |
+------------------------------------------------------------------------------+
```

| 子域 | Zone A 原语（纯有界内核） | Zone B 原语（效应、同步与生命周期） | Zone C 原语（`port` 宿主绑定） |
| :--- | :--- | :--- | :--- |
| **D10.1 本地优先 CRDT** | LWW-Element-Set `join`、RGA 因果比较器、BLAKE3 Merkle-DAG 校验、墓碑阈值谓词（`BoundedVec`、`always`/`keep`） | 反熵 Merkle 差分循环、纪元压缩屏障（`EpochLens`）、`StaleSnapshot<E>` / `OccHandle<E>` 重基、`GFTREC01` 同步重放 | WebSocket / WebRTC / QUIC 传输（`std.net`、`AllowNet`）、本地操作日志持久化（`std.sql` / IndexedDB） |
| **D10.2 响应式 UI 与 Wasm** | `std.ui` `apply_causal_patch`、`clamp_scroll_y`、`O(viewport)` 可见切片数学、Z-set 增量权重、`< 16 KiB` `wasm_emit` 校验器 | 因果 DAG 拓扑调度器、`within LogicalTimeNs` 下帧步调控制、乐观 UI 草稿状态机 | 浏览器 DOM 补丁应用器、WebGPU/Canvas2D 渲染器、WIT/Canonical ABI（`jco`）、桌面/移动原生视图树 |
| **D10.3 移动与边缘** | 状态跃迁守卫、电量/热策略阈值、`EpochLens<V1, V2>` 纯状态变换器 | `PersistedCPS` 挂起/恢复、`GSP2` MAC 检查点、线性 `std.tx`（`Db.Tx`）提交作用域、`S2 BudgetEntryV1` 强制 | iOS `BGTaskScheduler`/Keychain、Android `WorkManager`/Keystore、嵌入式 SQLite WAL（`std.sql`）、OS 时钟（`std.time`、`AllowClock`） |
| **D10.4 媒体与文档** | 容器头解析器（MP4/PNG/PDF）、`VerifiedRange` 边界/溢出证明、定容 `std.ring` 帧描述符 | 零 Pin `BufLease<S, N>` 流式传输（`std.async_io`）、`std.wasm` `WasmFuel` 编解码编排、背压队列（`std.queue`） | 位于 `S1 GFPORT1` + RLBox/Wasm-Det 之后的 FFmpeg、PDFium、libwebp/zune 解码器、VideoToolbox/MediaCodec 硬件加速器 |
| **D10.5 开发工具、LSP 与 MCP** | `GFI2-GUA` 256B 接口哈希归约器、`GFTSPAN1` UTF-16 Span 映射器、`--llm-compact` 规范诊断格式化器 | Salsa 风格记忆化查询图、`decide` 四态求解器（`Unique`/`Ambiguous`/`Unsat`/`FuelExhausted`）、`SpecImmutableGuard` | Stdio/Socket LSP 3.17 与 MCP 2.0 传输（`gift-lsp`）、文件系统监视器（`std.fs`、`AllowFs`）、VS Code 扩展宿主 |

## 3. 压力测试与零关键字缺口闭合

域 D10 以三类历史上棘手的客户端/分布式系统难题对 Gift 冻结的 21 关键字表层与零依赖 Wall-2 验证器进行压力测试。以下每项缺口均以**零新增全局关键字**与**零 Wall-2 TCB 扩张**闭合。

### 3.1 压力测试 1：直接以 Gift `always`/`keep` 契约证明 CRDT 半格定律

**挑战**：基于状态的 CRDT 收敛性取决于合并算子 `join(a, b)` 构成有界并半格：

1. **交换律**：`join(a, b) == join(b, a)`
2. **幂等律**：`join(a, a) == a`
3. **结合律**：`join(a, join(b, c)) == join(join(a, b), c)`

许多语言要么依赖特设宏/类型类注解（`#[crdt]`），要么依赖与可执行代码脱节的外部证明助手。

**零关键字闭合**：
- Gift 直接在 Zone A 使用既有 `fn`、`always` 与 `keep` 关键字在符号域记录（例如具有定宽 `I64` 时间戳、`replica_id`、`tombstone` 与 `value` 的 `LwwCell`）上表达全部三条半格定律。
- 因 `LwwCell` 相等性与全序 `(hlc_ts, replica_id)` 严格归约至线性整数算术（`QF_LIA`）、带未解释函数等式（`EUF`）以及 2 规则代数数据类型（`ADT_DISJOINT` / `ADT_INJECT`），Wall-1 将三条定律函数降级为可判定验证条件，并使用既有 Wall-2 操作码（`FARKAS_I256`、`EQ_CHAIN`、`ADT_RULE`、`RUP_ADD`、`ANTI_TAUT`）发射标准 `GFC3-v1` 证书。
- **Wall-2 增量**：`0` 个新操作码、`0` 个新微内核、`gift-tcb-core` 新增 `0` SLOC。
- **无界序列纪律**：对于任意长度 RGA 富文本序列，成对因果序传递性、反对称性与确定性兄弟节点决胜（`(origin_left, causal_id)`）直接作为 Zone A `always`/`keep` 契约消解（Level 2 `Proven`）。任意编辑调度下的整文档多副本收敛性通过 Zone B `by Sim` / `by Prop` 确定性仿真（`std.test`）配 `GFTREC01` 收缩验证，并显式标注 `Dst` 证据（`Proven > Dst > Trust`，零证明洗白）。

### 3.2 压力测试 2：限制长生命周期 CRDT 文档的墓碑内存增长

**挑战**：在朴素 LWW-Element-Set 与 RGA 实现中，已删除元素会作为墓碑永久保留以防延迟网络包导致复活。经过数月协同编辑，墓碑占比常超过文档内存的 `90%`，击穿 `16 MiB` Wasm 线性内存上限（`WASM_DEFAULT_MAX_PAGES = 256`）并恶化移动端电量与冷启动时间。

**零关键字闭合（三层有界压缩）**：
1. **Zone A 确定性压缩谓词**：每个 CRDT 文档块将 `live_count`、`tombstone_count` 与 `max_tombstones` 追踪为显式 `I64` 不变量。Zone A 强制 `always valid_counts: live_count >= 0 && tombstone_count >= 0`，并在 `tombstone_count > live_count` 或 `tombstone_count >= max_tombstones` 时求值纯压缩决策（`CompactionDecision.Hold` vs `CompactionDecision.CompactEpoch`）。任意活跃纪元内的内存增长受 `within HeapBytes(limit)`（`S2 BudgetEntryV1`）严格约束。
2. **Zone B CALM 纪元屏障（`EpochLens<V1, V2>`）**：墓碑清理非单调，因此禁止在免协调 Zone A 合并中执行。当 Zone A 发出 `CompactEpoch` 信号时，Zone B 跨当前 `epoch_id` 内所有活跃副本计算因果稳定水位 `stable_clock = min(peer_acked_clocks)`，在原子 `(epoch_id, fence_token)` CAS 下递增 `epoch_id`，剥离 `hlc_ts <= stable_clock` 的墓碑，并提交新的 `GSP2` 认证基线快照。
3. **迟到节点快照重基**：若设备离线数周后唤醒且 `local_epoch < remote_epoch`，Zone B 在尝试任何合并前通过 `GSP2.epoch_id` 检测纪元缺口。Zone B 不再重放可能复活已清理项的过期删除操作，而是拉取当前已压缩的 `GSP2` 快照作为 `StaleSnapshot<E>` 合并基线，并仅在压缩基线之上确定性重放该设备未确认的本地操作。

### 3.3 压力测试 3：在单一 `std.ui` + WIT 契约下统一浏览器 Wasm-Det、移动原生与桌面端

**挑战**：为协同状态机、输入校验与视口数学平行维护 TypeScript（Web）、Swift（iOS）与 Kotlin（Android）三套实现会导致静默行为漂移、整数溢出分歧（`Number.MAX_SAFE_INTEGER` vs 64 位有符号整数）与三倍维护成本。

**零关键字闭合（一个核心、一条 WIT/GFABI1 接缝、三个薄宿主）**：
- **共享 Zone A/B 核心**：所有 CRDT 合并、校验契约、Z-set 投影、`O(viewport)` 窗口计算与 `std.ui` `UiPatch` 生成均由单一 `.gift` 代码库编译而来。
- **规范线协议与 ABI 契约**：`giftc bindgen --lang wit` 发射与 `GFABI1` 逐字节对齐的单一 WIT 组件契约（24 字节 `Outcome4`、`ZERO-PAD-INVARIANT`、JavaScript 边界处超过 `2^53 - 1` 的 `I64` 值显式十进制/字符串编码、`GFCBOR1` 二进制增量，以及出站 DTO 中只写省略 `Secret<T>`）。
- **无语义分叉的目标专属发射**：
  - **浏览器**：`giftc build --target wasm`（`crates/gift-codegen/src/wasm_emit.rs`，`< 16 KiB` 客户端内核，`gift-mk-mach-wasm` 核验）经 `jco` 转译为 ES 模块 + `.d.ts`，驱动极简 DOM/WebGPU 补丁应用器。
  - **移动与桌面原生**：`giftc build --target aarch64-macho64` / `aarch64-elf64` / `elf64` / `pe64` 或 `giftc eject`（`#![no_std]` Rust-0 库）配合 `giftc bindgen` 原生垫片驱动 SwiftUI/Metal（iOS/macOS）、Jetpack Compose/Vulkan（Android）或原生桌面宿主。
- **跨平台逐比特一致**：因 Gift 禁用 `usize`/`isize`（`PtrInt` 限缩于 Zone C）、强制 IEEE 754-2019 RNE + 规范静默 NaN 浮点，并采用确定性有序映射（`std.map`）而非随机哈希表，同一份 `GFTREC01` 用户输入与同步轨迹在浏览器 Wasm、iOS、Android 与桌面端均产出完全相同的 `UiPatch` 序列与 `BLAKE3` Merkle 根。

## 4. 规范惯用 Gift v1.0 代码蓝图

以下自包含 Gift Core v1.0 蓝图严格遵循冻结 21 词 LL(1) 文法（`llms-spec.txt`），演示：(1) 带编译期半格定律契约的 Zone A LWW-Element-Set 单元，(2) 有界墓碑压缩守卫与 `O(viewport)` 虚拟列表窗口内核，以及 (3) Zone B 本地优先同步、`std.ui` 因果补丁与移动端 `PersistedCPS` 检查点协调器。

```gift
//! D10 Canonical Blueprint: Local-First CRDT, O(viewport) UI, and Mobile Sync.
//! Conforms strictly to Gift Core v1.0 (21-word LL(1) surface, 0 legacy tokens).

bind std.outcome4.{Outcome4}
bind std.ui.{UiNode, UiViewport, UiPatch, UiPort, apply_causal_patch, clamp_scroll_y}

/// Zone A LWW-Element-Set cell with deterministic (hlc_ts, replica_id) ordering.
type LwwCell {
  #1 key_id: I64
  #2 value: I64
  #3 hlc_ts: I64
  #4 replica_id: I64
  #5 tombstone: I64
} by Eq, Codec

/// Zone A tombstone budget state for bounded long-lived CRDT documents.
type CompactionState {
  #1 epoch_id: I64
  #2 live_count: I64
  #3 tombstone_count: I64
  #4 max_tombstones: I64
} by Eq, Codec

/// Zone A compaction decision emitted without non-monotone side effects.
type CompactionAction = {
  | #1 Hold
  | #2 CompactEpoch(I64)
} by Eq, Codec

/// Zone A O(viewport) virtual list slice descriptor [first_idx, last_idx).
type VirtualWindow {
  #1 first_idx: I64
  #2 last_idx: I64
  #3 clamped_scroll_y: I64
} by Eq, Codec

/// Zone C local embedded SQLite WAL persistence port (capability-gated).
port LocalSqlitePort {
  fn load_cell(key_id: I64) -> LwwCell
  fn commit_cell(epoch_id: I64, cell: LwwCell) -> Outcome4
  fn commit_gsp2_checkpoint(epoch_id: I64, fence_token: I64, root_hash: I64) -> Outcome4
}

/// Zone C network anti-entropy Merkle-CRDT sync port (capability-gated).
port MerkleSyncPort {
  fn fetch_remote_cell(key_id: I64) -> LwwCell
  fn publish_epoch_root(epoch_id: I64, root_hash: I64) -> Outcome4
}

/// Returns true iff `a` strictly dominates `b` under total order (hlc_ts, replica_id, tombstone, value).
fn lww_dominates(a: LwwCell, b: LwwCell) -> Bool {
  when a.hlc_ts != b.hlc_ts {
    a.hlc_ts > b.hlc_ts
  } else when a.replica_id != b.replica_id {
    a.replica_id > b.replica_id
  } else when a.tombstone != b.tombstone {
    // Delete-wins tie-break when identical (hlc_ts, replica_id) collides.
    a.tombstone > b.tombstone
  } else {
    a.value >= b.value
  }
}

/// Zone A join-semilattice merge for LWW-Element-Set cells (coordination-free CALM).
fn lww_join(a: LwwCell, b: LwwCell) -> LwwCell {
  always same_key: a.key_id == b.key_id
  always valid_flags_a: a.tombstone == 0 || a.tombstone == 1
  always valid_flags_b: b.tombstone == 0 || b.tombstone == 1
  bind merged = when lww_dominates(a, b) {
    a
  } else {
    b
  }
  keep preserves_key: merged.key_id == a.key_id
  keep monotonic_hlc: merged.hlc_ts >= a.hlc_ts && merged.hlc_ts >= b.hlc_ts
  merged
}

/// Compile-time Wall 2 contract proof of LWW commutativity: join(a, b) == join(b, a).
fn prove_lww_commutativity(a: LwwCell, b: LwwCell) -> Bool {
  always same_key: a.key_id == b.key_id
  always valid_a: a.tombstone == 0 || a.tombstone == 1
  always valid_b: b.tombstone == 0 || b.tombstone == 1
  bind ab = lww_join(a, b)
  bind ba = lww_join(b, a)
  keep comm_eq: ab == ba
  ab == ba
}

/// Compile-time Wall 2 contract proof of LWW idempotence: join(a, a) == a.
fn prove_lww_idempotence(a: LwwCell) -> Bool {
  always valid_a: a.tombstone == 0 || a.tombstone == 1
  bind aa = lww_join(a, a)
  keep idem_eq: aa == a
  aa == a
}

/// Compile-time Wall 2 contract proof of LWW associativity: join(a, join(b, c)) == join(join(a, b), c).
fn prove_lww_associativity(a: LwwCell, b: LwwCell, c: LwwCell) -> Bool {
  always same_ab: a.key_id == b.key_id
  always same_bc: b.key_id == c.key_id
  always valid_a: a.tombstone == 0 || a.tombstone == 1
  always valid_b: b.tombstone == 0 || b.tombstone == 1
  always valid_c: c.tombstone == 0 || c.tombstone == 1
  bind lhs = lww_join(a, lww_join(b, c))
  bind rhs = lww_join(lww_join(a, b), c)
  keep assoc_eq: lhs == rhs
  lhs == rhs
}

/// Zone A bounded tombstone compaction guard preventing unbounded CRDT memory growth.
fn evaluate_compaction(st: CompactionState) -> CompactionAction {
  always valid_epoch: st.epoch_id >= 0
  always non_neg_live: st.live_count >= 0
  always non_neg_tomb: st.tombstone_count >= 0
  always pos_cap: st.max_tombstones > 0
  when st.tombstone_count >= st.max_tombstones || st.tombstone_count > st.live_count {
    CompactionAction.CompactEpoch(st.epoch_id + 1)
  } else {
    CompactionAction.Hold
  }
}

/// Zone A O(viewport) virtual list window calculation with proven index bounds.
fn compute_virtual_window(vp: UiViewport, desired_y: I64, row_height_px: I64, total_rows: I64) -> VirtualWindow {
  always pos_vp_h: vp.height_px > 0
  always non_neg_content: vp.content_height_px >= 0
  always pos_row_h: row_height_px > 0
  always non_neg_rows: total_rows >= 0
  bind clamped_y = clamp_scroll_y(vp, desired_y)
  bind raw_first = clamped_y / row_height_px
  bind visible_rows = (vp.height_px / row_height_px) + 2
  bind first_idx = when raw_first > total_rows {
    total_rows
  } else {
    raw_first
  }
  bind raw_last = first_idx + visible_rows
  bind last_idx = when raw_last > total_rows {
    total_rows
  } else {
    raw_last
  }
  keep ordered_window: first_idx >= 0 && first_idx <= last_idx
  keep bounded_window: last_idx <= total_rows
  VirtualWindow {
    first_idx: first_idx,
    last_idx: last_idx,
    clamped_scroll_y: clamped_y
  }
}

/// Zone B local-first sync, std.ui causal patch projection, and mobile GSP2 suspend checkpoint.
fn sync_and_checkpoint_frame(
  node: UiNode,
  st: CompactionState,
  fence_token: I64,
  key_id: I64,
  db: LocalSqlitePort,
  sync: MerkleSyncPort,
  ui: UiPort
) -> Outcome4 by LocalSqlitePort, MerkleSyncPort, UiPort {
  always verified_ui: node.signature_valid == 1
  always non_neg_clock: node.causal_clock >= 0
  always pos_fence: fence_token > 0
  within CpuFuel(50000) {
    bind local_cell = db.load_cell(key_id)
    bind remote_cell = sync.fetch_remote_cell(key_id)
    bind merged = lww_join(local_cell, remote_cell)
    bind next_epoch = match evaluate_compaction(st) {
      CompactionAction.Hold -> st.epoch_id
      CompactionAction.CompactEpoch(e) -> e
    }
    bind db_res = db.commit_cell(next_epoch, merged)
    match db_res {
      Outcome4.OK -> {
        bind patch = UiPatch {
          target_node_id: node.node_id,
          expected_clock: node.causal_clock,
          next_clock: node.causal_clock + 1,
          op_code: 1
        }
        bind next_node = apply_causal_patch(node, patch)
        bind _ = ui.apply_patch(patch)
        // Commit authenticated GSP2 checkpoint safe for mobile OS suspend/resume.
        db.commit_gsp2_checkpoint(next_epoch, fence_token, next_node.causal_clock)
      }
      _ -> db_res
    }
  }
}
```

## 5. 客户端预算与收敛矩阵

以下全部预算均与既有编译器常量（`crates/gift-codegen/src/wasm_emit.rs`、`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`、`TRUST_BOUNDARY.md` 与 `OPEN_GAPS.md`）对齐。

| 子域与工作负载 | 主目标通道 | 硬客户端 / 资源预算 | 收敛 / 失效模型 | 默认证据与门禁 |
| :--- | :--- | :--- | :--- | :--- |
| **D10.1 LWW / Merkle-CRDT 同步** | `wasm`（`wasm32`）· `aarch64-macho64` · `aarch64-elf64` · `rust0` | `GFCBOR1` `MAX_DEPTH = 64`、`MAX_ALLOC_BYTES = 16 MiB`；每纪元 `tombstone_count <= max_tombstones` | 合并走 CALM 免协调强最终一致性（SEC）；墓碑压缩走原子 `(epoch_id, fence_token)` CP 屏障 | `Proven`（Wall-2 `GFC3-v1` 证明 LWW/序定律）+ `Dst`（`by Sim` 验证多副本 RGA 调度） |
| **D10.2 响应式 UI 与浏览器 Wasm** | `wasm`（`wasm_emit.rs` + WIT / `jco`） | `< 16 KiB`（`16,384 B`）客户端校验/内核 `.wasm`；`<= 256` 页（`16 MiB`）线性内存；`<= 16 KiB` 步进栈；`16.6 ms`（60 Hz）/ `8.3 ms`（120 Hz）内 `O(viewport)` 计算 | Pass-5 单调 `causal_clock (+1)` DAG 补丁（`std.ui`）；增量 Z-set 增量投影 | `Proven`（`gift-mk-mach-wasm` + `gift-mk-memir` + `gift-tcb-core`）；宿主 DOM 应用器 `Trust` |
| **D10.3 移动与边缘应用** | `aarch64-macho64` · `aarch64-elf64` · `wasm32-wasip2` · `rust0` | `GSP2` 64B 头 + 32B `BLAKE3_keyed` MAC 开销；`S2 BudgetEntryV1` 单调 `CPU_FUEL`、`HEAP_BYTES` 及自定义热/电量上限 | 跨 OS 挂起/恢复的 `PersistedCPS` 已提交前缀恢复；`EpochLens<V1, V2>` 原子 CAS 模式升级 | `Proven`（`gift-mk-epoch-lens` + `gift-mk-src-za`）；OS 生命周期与 SQLite WAL 宿主 `Trust` |
| **D10.4 媒体与文档管线** | 原生（`elf64`/`macho64`/`pe64`）+ `std.wasm`（`Wasm-Det`）/ RLBox | 零拷贝 `BufLease<S, N>` 流式传输（Zone A 中 `never: CowClone`）；`WasmFuel` 指令上限；每解码帧 `MAX_ALLOC_BYTES = 16 MiB` | 有界拉/推流式传输，遇畸形容器或燃料耗尽触发确定性 `Outcome4.HALT` | `Proven`（Zone A `VerifiedRange` 边界检查）；原生/Wasm 编解码器主体 `Trust` |
| **D10.5 开发工具、LSP 与 MCP 2.0** | 原生宿主（`giftc`、`gift-lsp`） | 10 万行语料 `< 50 ms` 热增量检查目标；`--llm-compact` 缩减 `70%–85%` Token；4 GiB `GFTSPAN1` 文件上限 | `GFI2-GUA` 256B 深度-1 名义哈希 0/1 跳早截断；智能体修复受 `SpecImmutableGuard` 守卫 | Level 2 确定性 `GFI2` / `GFTSPAN1` 投影；遇未消解 `decide` 时 `gift-verifier` 失败关闭 |

## 6. 诚实剩余风险边界

严格遵循 Gift 的证明层级诚实策略（`TRUST_BOUNDARY.md` 与 `OPEN_GAPS.md`），域 D10 清晰区分当前已核验机制、活跃工程缺口以及不可约的数学或物理极限。

### 6.1 活跃工程边界（`v0.2.0` 至 `v1.0`）

- **完整契约 VC 降级与 Level 3 提取（`GAP-V3-01`）**：Wall-2（`gift-tcb-core`、12 个 `tcb/gift-mk-*` 微内核、`gift-verdict-mux`）与 `gift-verifier` 已零外部依赖运行且与 Lean 4 保持自动化 T0 线常量一致，但将任意 `.gift` `always`/`keep`/`never` CRDT 与视口契约降级为完整 Gate 2–4 机器核验证书以及机械化 Level 3 Rust-to-Lean 提取仍在推进中。
- **原生移动、桌面与活体浏览器执行（`GAP-V3-03`、`GAP-V1-01`）**：`wasm_emit.rs`、`aarch64-macho64`、`aarch64-elf64` 与 `pe64` 代码生成通道已在 Linux x86-64 宿主上完成结构核验，而在 macOS ARM64、Windows x86-64、iOS/Android 硬件及真实浏览器引擎上的持续原生执行（真实 DOM/WIT 往返验收）仍须在 `v1.0` 前闭合。
- **编辑器 DAP 子命令**：`editors/vscode-gift/` 已交付完整 LSP 3.17 集成（`giftc lsp --stdio`），而 `giftc debug --dap` 尚未接入 `bin/giftc/src/main.rs`。

### 6.2 不可约的数学与物理极限

1. **句法收敛 vs 人类语义意图（规范-意图差距）**：证明 `join(a, b) == join(b, a)`、`join(a, a) == a` 与结合律保证所有副本收敛至*完全相同的比特级状态*，但不保证对同一句子或财务字段的并发人类编辑在*语义上合理*。解决语义意图冲突仍需应用层 UX（冲突标记、`StaleSnapshot<E>` 差异评审或显式业务规则）。
2. **内存界 vs 无限离线存活（物理时空权衡）**：通过纪元压缩限制墓碑内存与直接合并跨越已压缩纪元的长期离线副本增量在数学上互不相容——必须进行全量状态传输。超出纪元保留窗口的副本 `MUST` 接受全量 `GSP2` 快照重基并重放本地增量。
3. **宿主浏览器、OS、GPU、SQLite 与编解码器 TCB**：Gift 的 Wall-2 TCB 不核验 Chromium/V8、WebKit、iOS/Android 内核、Metal/Vulkan/WebGPU 驱动、SQLite C 内部实现或 FFmpeg 汇编。Gift 通过 `Untrusted<T>` 入口包装、`Wasm-Det` / RLBox 燃料计量沙箱、`S2 BudgetEntryV1` 上限与 `GFABI1` Panic 防火墙（`Outcome4.HALT`）缓解该边界，但被攻破的宿主内核、浏览器 JIT 或硅片微架构仍处于软件证明范围之外。
4. **复杂数据结构不变量的可判定性上限（Rice / 停机 / `QF_NIA`）**：尽管 LWW 寄存器、有界计数器、视口算术与成对 RGA 比较器落入可判定 `QF_LIA`/EUF/2 规则 ADT 片段，但无界动态指针/树图上的全局不变量或非线性媒体变换可能超出求解器 `rlimit` 预算并返回 `Unknown`（失败关闭）。此类性质须代数分解为有界 Zone A 引理或显式采用 `Dst`（`by Sim` / `by Prop`）验证，绝不洗白证明。
