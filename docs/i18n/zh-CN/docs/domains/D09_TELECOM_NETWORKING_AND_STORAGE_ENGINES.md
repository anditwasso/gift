> **语言**: [English](../../../../domains/D09_TELECOM_NETWORKING_AND_STORAGE_ENGINES.md) | **简体中文**

# 领域 D09：电信、5G/NFV、高速网络、OS/eBPF 与存储引擎

| 元数据 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-DOMAIN-D09` |
| **规范基线** | `Gift Core v1.0`（21 关键字冻结 LL(1) 文法、3-Zone 选择性控制、4 层 Wall 2 独立可信计算基（TCB）） |
| **规范用语** | RFC 2119（`MUST`、`MUST NOT`、`REQUIRED`、`SHALL`、`SHOULD`、`MAY`） |
| **语言与 TCB 增量** | **+0 全局关键字**、**+0 Wall 2 Crate**、**+0 Wall 2 SLOC**（100% 映射到既有原语） |
| **规范交叉引用** | [`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../../../../spec/00_CONSTITUTION_AND_BOUNDARIES.md)、[`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../../../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md)、[`spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md`](../../../../../spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md)、[`spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`](../../../../../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md)、[`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../../../../../spec/06_VERIFICATION_AND_WALL2_TCB.md)、[`TRUST_BOUNDARY.md`](../../../../../TRUST_BOUNDARY.md)、[`docs/reference/RUST_2024_ZONE_PARTITION.md`](../../../../reference/RUST_2024_ZONE_PARTITION.md) |
| **领域与宪法链接** | [领域图谱（`D01`–`D10`）](../../../../domains/README.md) · [`RFC-004`](../../../../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) · [`RFC-005`](../../../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) · [`G29` 十大领域架构图](../../../../diagrams/mmd/G29_world_ten_industry_domains.mmd) |

## 1. 领域作用域与 MECE 子域架构

领域 D09 统辖延迟敏感的报文平面、持久化存储引擎、容错共识系统以及硬件隔离的内核/VMM 数据路径。该领域中的每项工作负载都对内存所有权、有界尾延迟、崩溃持久性与故障遏制施加硬性不变量。

为避免抽象重叠或未验证的信任缺口，领域 D09 清晰地划分为四个**互斥且穷尽（MECE）**的子域：

### 1.1 线速报文处理与电信数据平面（L2–L7 代理、5G UPF/NFV、DPDK/XDP/eBPF）

本子域涵盖单机 10–400 Gbps 运行的高吞吐网络功能：L2/L3 转发器、L4/L7 负载均衡与代理、5G 核心网用户面功能（UPF、GTP-U 封装/解封装、PFCP 会话强制、QoS 策略监管），以及内核旁路或内核内报文过滤器（DPDK、AF_XDP、eBPF/XDP）。

- **零拷贝报文平面**：入站帧抵达预先分配、缓存行对齐的描述符环（`BufLease<S, N>` 与不可逃逸的 `FrozenView<T>`）。报文解析与包头改写在 MVS-2A 唯一性（`never: CowClone` / `within CowClone(0) { ... }`）下原地执行，杜绝热路径上的隐式堆分配或载荷拷贝。
- **有界循环与零 Panic 不变量**：协议头链（以太网、多层 802.1Q VLAN、IPv4 选项、IPv6 扩展头、GTP-U 扩展、HTTP/2/QUIC 帧）`MUST` 遍历有界定步范围，或携带经 Gate 0（`gift-mk-src-za`）校验的严格递减自然数终止度量。除法、取模与切片索引 `MUST` 通过 `always`/`check` 余量谓词静态保护，使 Zone A 中不存在任何 panic 路径（`core::panicking::*`）。
- **每核缓存行卫生**：每流计数器、令牌桶与路由表 `MUST` 通过 `Disjoint Fork-Join`（八边形不相交性证明）与 64 字节/128 字节 `CACHE_LINE_SIZE` 对齐跨核分区（在严格模式下对 `W-MEM-FALSE-SHARING` 实施失效封闭）。
- **密码学控制面与用户面**：TLS 1.3、IPsec、QUIC 与 5G NAS/UPF 完整性/加密密钥 `MUST` 类型化为 `Secret<T>`，并在 `Wall 2C v2`（`gift-mk-crypto-ct`、`G-CT-1..4`）下专有路由至 `.text.gift_ct`（`Direct x86_64-CT` / `AArch64-CT` / `RV64-CT`），绝不进入标准 JIT/LLVM/Wasm 通道（`R-01`）。

### 1.2 存储引擎与数据库（页对齐 `O_DIRECT`/`io_uring`、WAL/B+Tree/LSM/MVCC）

本子域涵盖嵌入式与分布式存储引擎：事务型键值存储、关系型页管理器、预写日志（WAL）、B+Tree、日志结构合并树（LSM）以及多版本并发控制（MVCC）快照引擎。

- **页对齐零拷贝 DMA**：所有块 I/O 均使用 `O_DIRECT` 配合 4096 字节页对齐的线性缓冲区（`BufLease<S, 4096>`），通过基于完成通知的异步环（Linux 上为 `io_uring`，Windows 上为 `IOCP`）提交。在飞期间缓冲区所有权排他性移交内核，仅在收割终态 CQE 后归还。
- **WAL 优先与崩溃一致性纪律**：页变更 `MUST` 保持预写顺序（在驱逐脏页前满足日志序列号 `page_lsn <= flushed_wal_lsn`）。B+Tree 分裂/合并、LSM 压缩清单以及 MVCC 可见性区间（`xmin`/`xmax` 或混合逻辑时间戳）均表达为带有显式 `always`/`keep`/`never` 不变量的纯 Zone A 状态转移。
- **带校验和的页帧与撕裂写恢复**：每个落盘 WAL 记录与 4096 字节页帧 `MUST` 携带显式完整性摘要（CRC-32C 或 BLAKE3），在 Zone A 解释前于 `Untrusted<PageFrame>` 入口接缝处校验。撕裂写（跨越 4096 字节页边界的部分 512 字节扇区刷盘）在恢复时被确定性检出，并通过双写缓冲区或带校验和的 WAL redo/undo 回放修复。

### 1.3 共识与复制引擎（Raft、Paxos、视图stamped 复制）

本子域涵盖强一致复制状态机（RSM）：Raft、Multi-Paxos、视图stamped 复制（VR）与元数据协调服务。

- **纯确定性状态机**：核心共识转移（任期/选票单调性、每任期投票唯一性、日志匹配前缀归纳、多数派交集 `2 * ack_count > cluster_size`、提交索引单调性）在 Zone A 中作为全函数、确定性函数执行，零环境时钟读取且零隐藏 I/O。
- **确定性仿真测试（DST）与线性一致性**：Zone B 在可串行化 `CausalFrame` 步骤（`step: (CausalFrame, Event) -> (CausalFrame', [EffectCmd], Outcome4)`）内编排复制 RPC、心跳与持久化日志写入。在配有 `DetRng`（`ChaCha12`）与 `PCT-d` 优先级有界调度的 `port Sim` 下，Jepsen 级故障注入器引入对称/非对称网络分区、报文乱序、时钟漂移与崩溃-重启循环，校验线性一致性并通过 `ddmin_dst` 将任何违例缩减为可重放的 `GFTREC01`（`*.gftr`）回归用例。
- **部分同步与有界租约**：选举超时、领导者租约与客户端请求预算 `MUST` 通过 `within` 在单调时钟滴答上限定作用域（严禁环境挂钟时间，`E-TIME-WALL-IN-DEADLINE`）。在 Tier 2 `profile-distributed-ops` 下，单调流言/反熵路径无协调运行（CALM），而非单调共识状态转移则需要显式多数派屏障。

### 1.4 内核、VMM 与 Hypervisor 隔离（`gift-mk-mpk-x86`、内存安全驱动）

本子域涵盖针对不可信 C/C++ 网络/存储协议栈的进程内硬件隔离、轻量级虚拟机监控器（VMM）、virtio/VFIO 设备后端以及内存安全硬件驱动。

- **硬件强制的进程内隔离**：原生 Zone C 库（如 DPDK PMD、遗留压缩/编解码库或存储 SDK）默认采用 Tier 0 `Wasm-Det` SFI 隔离。当零拷贝线速性能必须采用原生执行时，系统选择启用由 `tcb/gift-mk-mpk-x86`（`mk_mask` 中 Bit 11）审计的 Tier 1a `MPK+Seccomp`（x86-64 Intel/AMD PKU）或 Tier 1b CHERI 硬件能力。ARM MTE / Apple EMTE 在宪法上严格限定仅作纵深防御缺陷发现工具，`MUST NOT` 依赖其作为隔离边界（`E-FFI-MTE-NOT-ISOLATION`）。
- **内存安全设备与虚拟化驱动**：Virtio-net、virtio-blk、NVMe 队列对驱动与 SR-IOV/VFIO 控制器将寄存器/MMIO 访问隔离在 `profile-embedded` `port Mmio`（由 `gift-mk-mmio-svd` 对照 `gift.lock` 锁定的 SVD 摘要审计）之后，并将原始指针/DMA 描述符环构建隔离在带有强制 `// SAFETY:` 证明与 `Untrusted<T>` 入口包装的 Zone C-FFI（`host_ffi_quarantine`）内部。

## 2. 到 Gift 核心原语的精确映射（`Zone A <: Zone B <: Zone C`）

领域 D09 遵守 Gift 严格的单向依赖 DAG（`Zone C -> Zone B -> Zone A`），并强制**零新全局关键字**与**零 Wall 2 膨胀**。每项子域职责均直接映射到既有 Gift v1.0 构造：

| 子域 | Zone A（`core_domain`，`#![no_std]`、`#![forbid(unsafe_code)]`、`Proven`） | Zone B（`app_workflow`，`#![forbid(unsafe_code)]`、`Proven` / `Dst`） | Zone C（`host_runtime` C-Safe + `host_ffi_quarantine` C-FFI，`Trust`） |
| :--- | :--- | :--- | :--- |
| **1. 线速报文处理** | 零分配 L2–L7 与 GTP-U 包头解析器、ACL/NAT/QoS 策略求值器、定宽校验和（`I64`/`U64`/`U32`/`U8`）、余量受检算术、`never: CowClone` | 流表编排、`BufLease<S, N>` Rx/Tx 批量环、`Disjoint Fork-Join` RSS 工作线程分片、`within` 每包延迟/燃料预算、`Outcome4` 丢弃/转发/停机路由 | DPDK（`rte_eth_rx_burst`/`tx_burst`）、AF_XDP / eBPF 映射与 ringbuf 桥接、NIC 硬件卸载适配器、`Untrusted<RawFrame>` 入口接缝、Panic 防火墙 |
| **2. 存储引擎与数据库** | B+Tree 节点分裂/合并/键序不变量、LSM 压缩合并谓词、MVCC 快照可见性规则、WAL 记录分帧与页头校验和验证 | 页对齐 `BufLease<S, 4096>` `io_uring` 提交/完成循环（`Tier L-Adj`）、`Ring_Wal`（`NoCancelRegion`）与 `Ring_Biz` 分离、`OrphanDmaTable` 取消排空、崩溃一致性 DST（`port Sim`） | Linux `io_uring` / Windows `IOCP` 原始 fd 环、POSIX `O_DIRECT` / `fdatasync` / `fsync` 系统调用、NVMe SPDK/直通 FFI 桥接、对齐 DMA slab 分配器 |
| **3. 共识与复制** | Raft/Paxos/VR 状态机步进转移、任期/选票与提交索引单调性、多数派交集（`2 * votes > n`）、日志匹配归纳谓词 | `CausalFrame` 步进循环、`within` 选举/心跳/租约截止期限、`port Atomic`（`{Acquire, Release, AcqRel, SeqCst}`）、Jepsen DST（`port Sim`、`PCT-d`、`GFTREC01`、`ddmin_dst`）、`EpochLens` 滚动升级 | TCP/UDP/QUIC 传输套接字、`SO_REUSEPORT` 监听器、单调时钟（`CLOCK_BOOTTIME` / `CLOCK_MONOTONIC`）、`Untrusted<RpcPayload>` 分帧 |
| **4. 内核、VMM 与 Hypervisor** | Virtio/NVMe 描述符环状态机不变量、MMIO 寄存器位域编码器、页表权限格检查、能力衰减规则 | VMM vCPU/virtqueue 编排（`Outcome4`）、有界设备模拟循环、`SIGTERM` 优雅刷盘与 `SecretArena` 清零定序 | `MPK+Seccomp`（由 `gift-mk-mpk-x86` 审计的 `WRPKRU` 跳板）、KVM/VFIO `ioctl` 包装、`port Mmio`（`gift-mk-mmio-svd`）、`host_ffi_quarantine`（`#![deny(unsafe_code)]`） |

### 2.1 D09 的区域边界强制规则

1. **零 `usize` 线协议确定性**：Zone A 与 Zone B 中的网络报文偏移、页号、LSN 与 Raft 日志索引 `MUST` 使用显式定宽类型（`U32`、`U64`、`I64`）。指针宽度的 `PtrInt`（`usize`/`isize`）严格限定于 Zone C 切片/FFI 桥接（`T-02`）。
2. **Zone A 禁止原始原子操作**：无锁环形索引（`sq_head`/`sq_tail`、DPDK 描述符尾指针）`MUST` 驻留在 Zone B 中受 `{Acquire, Release, AcqRel, SeqCst}` 约束的 `port Atomic` 之后（`E-MEM-ATOMIC-ZONE`、`E-MEM-ORDERING-ILLEGAL`）。永久禁止裸 `Relaxed` 同步与 `Consume` 内存序。
3. **强制入口污点标记**：来自 NIC、AF_XDP 套接字、`io_uring` 读完成、NVMe 队列或 virtio 环的每个字节缓冲区 `MUST` 以 `Untrusted<T>` 包装进入 Zone B/A。Zone A 解析器通过显式边界与校验和检查消费 `Untrusted<T>`，随后才产出已验证的领域类型。
4. **Panic 防火墙模式选择**：高速宿主守护进程 `MUST` 按 `RUST_2024_ZONE_PARTITION.md`（`P0-1`）显式选择 `InProcessUnwindFirewall`（`panic = "unwind"`，`catch_unwind` 仅限于 Zone C `run_panic_firewall`）或 `OutOfProcessSandbox`（`panic = "abort"`，零 `catch_unwind`，C-FFI 隔离在 `Wasm-Det`/RLBox 或独立 OS 进程中）。

## 3. 压力测试与零关键字缺口闭环

领域 D09 针对三项历史上棘手的系统工程故障模式——异步 DMA 取消、断电存储重排以及 eBPF 级内核安全验证——对 Gift Core v1.0 进行压力测试，且不引入任何新关键字或扩展 Wall 2 TCB。

### 3.1 跨越 `io_uring` 提交、完成与取消孤儿排空的页对齐 `BufLease<S, 4096>` 所有权

基于完成通知的异步 I/O（`io_uring` / `IOCP`）会打破栈借用异步模型，因为在内核仍持有 DMA 指针时取消 future 会导致静默内存损坏（DMA 释放后使用）。Gift 通过按类型级状态 `S in {Idle, Submitted, Completed}` 与静态容量 `N`（标准 `O_DIRECT` 存储页为 `4096`）参数化的线性（$\Box_1$）类型 `BufLease<S, N>`，彻底消除了 `Pin` 与自引用 future（`spec/03` §3）。

#### 对齐与所有权状态机

1. **页对齐池分配（Zone C）**：Zone C `O_DIRECT` 缓冲池分配 4096 字节对齐的后备 slab（`align >= 4096`、`size % 4096 == 0`，兼容 512B/4096B NVMe LBA 格式）并分发 `BufLease<Idle, 4096>` 令牌。Zone A/B 在提交前通过 `always` 契约强制 `offset % 4096 == 0` 与 `len == 4096`（或精确页倍数）。
2. **提交时排他所有权转移（`Idle -> Submitted`）**：调用 `uring.submit_write(lease, lba)` 按值消费 `BufLease<Idle, 4096>` 并返回携带 `BufLease<Submitted, 4096>` 的 `IoFlight<4096>` 令牌。在飞期间，用户态不持有指向后备页的任何指针或切片。由于 `IoFlight<4096>` 跨越异步内核边界，其效应行被静态锁定为 `Tier L-Adj`；试图在 `Tier L-Strict`（`NoUnwind`）块内持有在飞 `IoFlight<4096>` 会在编译期失效封闭拒绝（`E-MEM-DMA-TIER-VIOLATION`）。
3. **正常完成（`Submitted -> Completed -> Idle`）**：收割终态 CQE（确认不含 `IORING_CQE_F_MORE`）会消费 `IoFlight<4096>`，产出 `BufLease<Completed, 4096>` 及内核字节计数与状态（`Outcome4`）。调用方校验入站数据（若是读操作）并显式重置或将租约归还至 `Idle`。
4. **取消与超时孤儿排空（`OrphanDmaTable`）**：若外层 `within` 截止期限到期或 `Fork-Join` 兄弟分支触发 `CANCEL`/`HALT`，运行时 `MUST NOT` 释放或复用在飞的 4096 字节页。相反，`Tier L-Adj` LIFO 补偿帧执行 $O(1)$ 移交：
   - 在运行时 `OrphanDmaTable` 中登记 `(op_token, page_slab_id, alignment_meta)`。
   - 为 `op_token` 提交 `IORING_OP_ASYNC_CANCEL`（或 Windows `CancelIoEx`）。
   - 允许被取消的 Zone B 任务确定性回滚并退出，而不在慢速或卡死的存储设备上阻塞。
   - 仅当事件循环随后收割到 `op_token` 的终态 CQE（确认内核/DMA 控制器已释放全部物理页引用）时，运行时才从 `OrphanDmaTable` 移除该条目，并将 4096 字节页回收至 Perceus/slab 池。
5. **优雅 `SIGTERM` 与 `Ring_Wal` 免疫**：按 `spec/05` §5.3，业务流量运行在 `Ring_Biz` 上，而持久性刷盘运行在物理独立的 `Ring_Wal` 上。收到 `SIGTERM` 时，信号协调器停止接收新的 `Ring_Biz` 入口请求并通过 `OrphanDmaTable` 排空可取消的在飞请求，而 `Ring_Wal` 在 `NoCancelRegion` 内执行直至其最后一个 `fdatasync` CQE 完成。随后的 `_exit(0)` 进入内核 `do_exit()`，由内核在回收进程页表前同步取消并等待所有剩余在飞 `io_uring` DMA——即使在 `LEAK_ON_EXIT` 下也能保证零 DMA UAF。

### 3.2 断电崩溃一致性预言机（`fsync`/屏障排序与撕裂写恢复）

存储引擎的正确性不仅取决于内存不变量，还取决于在任意指令处遭遇瞬时断电后可达的状态集合。Gift 通过在 Zone B `port Sim` DST 中对存储持久性建模，以零新语法闭合这一缺口：

#### 强制屏障排序协议

D09 存储引擎中的每次持久化提交 `MUST` 强制执行四阶段因果屏障序列，并由 Zone A LSN 不变量与 Zone B `port UringStorage` 验证：

1. **阶段 1 — 带校验和的 WAL 帧写入**：在 `BufLease<Idle, 4096>` 中构造包含单调 `lsn`、载荷长度与 CRC-32C/BLAKE3 校验和的 WAL 记录，随后通过 `Ring_Wal` 提交。
2. **阶段 2 — WAL 持久性屏障（`IORING_OP_FSYNC`）**：提交 `fdatasync`（并在新建或重命名 WAL 段文件时对父目录执行 `fsync`）。在终态屏障 CQE 成功之前，事务 `MUST NOT` 向客户端确认 `Outcome4::Ok` 或推进 `flushed_wal_lsn`。
3. **阶段 3 — WAL 门控的数据页驱逐**：在将任何脏 B+Tree 或 LSM 页提交回写之前，Zone A 校验预写前置条件 `always wal_ahead: page.lsn <= engine.flushed_wal_lsn`。违规在任何 SQE 入队前即失效封闭拒绝。
4. **阶段 4 — 检查点清单原子交换**：在截至 `checkpoint_lsn` 的全部脏页通过其 `fdatasync` 屏障后，写入新的带校验和清单文件、`fsync` 该清单、执行原子 `rename` 并 `fsync` 父目录。

#### 对抗性断电仿真预言机（`port Sim`）

在 `port Sim` 下，仿真块设备维护两个独立数组：`volatile_cache`（自上次屏障以来的待落盘写入）与 `durable_media`（已持久化扇区）。在每次由 `PCT-d` / `DetRng` 注入的仿真断电事件中：

- **任意重排**：未设屏障的 `volatile_cache` 块的任意子集 `MAY` 按任意顺序应用到 `durable_media`，其余未设屏障块则被丢弃。
- **撕裂 512 字节扇区写**：断电前尚未完成的任何在飞 4096 字节页写操作 `MAY` 仅持久化其八个 512 字节扇区的任意前缀或子集（混合新旧页字节）。
- **恢复预言机验证**：引擎仅从 `durable_media` 冷启动，执行校验和校验与 WAL redo/undo 恢复，并断言两条性质：（a）**前缀线性一致性**——恢复后的数据库状态精确等于已确认提交序列的一个前缀，零已确认事务丢失且零部分应用事务；以及（b）**结构不变量保持**——恢复镜像上满足全部 Zone A B+Tree/LSM/MVCC `always`/`keep` 不变量。任何违例均由 `ddmin_dst` 确定性缩减并输出为 `GFTREC01`（`*.gftr`）回归夹具。

### 3.3 eBPF 等价验证器到 `gift-mk-src-za` + `gift-mk-memir` 的映射

Linux eBPF 验证器强制执行严格的静态安全保证（有界执行、内存/边界安全、有界栈、无内核 panic、无泄漏引用），使不可信报文程序能够以线速安全运行。Gift 仅使用现有的 Wall 1 + Wall 2 微内核（`gift-mk-src-za` Gate 0、`gift-mk-memir` Gate 2、`gift-tcb-core` Gate 1 与 `gift-mk-mpk-x86` Gate 4）即提供同构且经密码学证明的验证保证，增加 **零** 个新 Wall 2 crate 且向 TCB 增加 **零** SLOC：

| eBPF 验证器安全性质 | Gift 等价机制（Wall 1 + Wall 2） | 精确 TCB 强制锚点与拒绝原因 |
| :--- | :--- | :--- |
| **1. DAG / 有界循环终止** | Zone A 禁止无界 `loop`/`while`，除非配对严格递减的自然数度量（`decreases`）；仅限有界 `for` 范围。 | `gift-mk-src-za`：拒绝 `UnboundedLoopWithoutMeasure` 与 `NonDecreasingMeasure { site_id }`（`tcb/gift-mk-src-za/src/lib.rs`）。 |
| **2. 报文边界与无越界访问** | `VerifiedRange` `i128` 区间证明 + `GFC3-v1` Farkas/Octagon 边界检查（`always off + len <= pkt_len`）；零原始指针算术（`PtrInt !ZoneA`）。 | `gift-tcb-core`（`GFC3-v1` `FARKAS_I256` + `AntiTautologyWitness`）与 `R-03` 切片守卫（`ArithFault`）。 |
| **3. 有界内核栈（eBPF `<= 512 B` / Zone A `<= 16 KiB`）** | 基于局部槽位、寄存器溢出与活跃借用的独立静态调用图 DAG 栈重算；拒绝循环调用图与篡改的编译器声明。 | `gift-mk-memir`：`verify_memir_with_frames` 强制 `MAX_STACK_FRAME_BYTES`（`16_384` B 硬上限；`<= 512` B eBPF 配置在 Wall 1 预算中强制），拒绝 `StackFrameExceedsBound`、`TamperedStackFrameBound` 与 `RecursiveCallCycle`。 |
| **4. 零 Panic 与零除零** | 在 Zone A 源码中禁止 `panic`、`unwrap`、`expect`、`unreachable`、`todo` 以及未受检的 `/` 或 `%` 运算符。 | `gift-mk-src-za`：独立原始 UTF-8 词法器拒绝 `ForbiddenPanickingOrUnguardedDiv` 与 `ForbiddenUnsafe`。 |
| **5. 无引用与套接字/映射泄漏** | 每个线性 $\Box_1$ 资源（`BufLease`、套接字/映射引用）在每条 CFG 路径上的精确消费计数 `MUST` 等于 `1`。 | `gift-mk-memir`：`check_linear_resources` 拒绝 `LinearResourceLeak`、`LinearResourceDoubleUse` 与 `UndeclaredLinearResource`。 |
| **6. 无可变别名 / 数据竞争** | MVS-2A 唯一性 + Brandner 64-Loan NLL + Zone A 零 `CowFallback`；Octagon 域证明不相交切片写入。 | `gift-mk-memir`：`check_borrows` 拒绝 `MutableAliasing` 与 `ForbiddenCowFallback`；`gift-mk-src-za` 拒绝 `ForbiddenHeapAlloc`。 |
| **7. 辅助函数 / 映射能力白名单** | Zone A 禁止环境 I/O/网络/FFI（`ForbiddenIoOrNetEffect`）；Zone B/C 访问要求受 `EffectManifest` 衰减的显式一阶 `port` 声明。 | `gift-mk-src-za`：拒绝 `ForbiddenIoOrNetEffect`；`gift-verdict-mux` 校验 `mk_mask` 与 `invoked_ext_mask`（`E-MUX-EXT-MASK`）。 |
| **8. 进程内原生隔离（XDP/DPDK C PMD）** | 当与已验证代码并行运行原生 C 报文/存储驱动时，采用硬件 MPK（`PKEY_ZONE_A`）+ `seccomp-bpf` + 链接后 `.text` 小工具扫描。 | `gift-mk-mpk-x86`（Bit 11）：拒绝 `RogueWrpkru`、`RogueXrstor`、`RogueSyscall`、`UnalignedTrampoline`、`MissingPkruCheck` 与 `OverlappingTrampolines`。 |

## 4. 规范地道 Gift v1.0 代码蓝图

以下蓝图严格遵循冻结的 **21 关键字 LL(1) 文法**（`spec/01`），不使用任何 `@` 属性、`;` 分号、块注释、`unsafe` 或 `usize`/`isize` 类型。它展示了 Zone A 报文/页/共识内核如何与 Zone B `BufLease<Idle, 4096>` WAL 屏障管线及 Zone C `port` 边界组合。

```gift
//! Domain D09 canonical blueprint: Zone A packet, storage-page, and Raft kernels
//! paired with Zone B page-aligned BufLease<Idle, 4096> WAL durability orchestration.

unit Bytes = U64
unit Micros = U64

type DropReason = | TruncatedFrame | BadVersion | BadChecksum | WalNotFlushed | StaleTerm

type GtpuHeader {
  #1 version: U8
  #2 msg_type: U8
  #3 payload_len: U32
  #4 teid: U32
} by Eq, Debug, Codec

type PageHeader {
  #1 page_id: U64
  #2 page_lsn: U64
  #3 key_count: U32
  #4 checksum_crc32c: U32
} by Eq, Debug, Codec

type RaftNode {
  #1 current_term: U64
  #2 commit_index: U64
  #3 last_log_index: U64
  #4 cluster_size: U32
} by Eq, Debug, Codec

/// Zone A: zero-alloc, bounded, panic-free GTP-U header admission check.
fn validate_gtpu_frame(raw_len: U32, hdr: GtpuHeader) -> Outcome4<GtpuHeader, DropReason> {
  always min_header: raw_len >= 8
  never header_overflow: hdr.payload_len > 65535
  check hdr.version == 1 else Outcome4.Fail(DropReason.BadVersion)
  check raw_len >= 8 + hdr.payload_len else Outcome4.Fail(DropReason.TruncatedFrame)
  keep bounded_payload: hdr.payload_len <= raw_len - 8
  Outcome4.Ok(hdr)
}

/// Zone A: WAL-before-page-flush invariant for 4096-byte B+Tree pages.
fn authorize_page_flush(
  page: PageHeader,
  flushed_wal_lsn: U64,
  computed_crc: U32
) -> Outcome4<PageHeader, DropReason> {
  always positive_keys: page.key_count <= 512
  check page.checksum_crc32c == computed_crc else Outcome4.Fail(DropReason.BadChecksum)
  check page.page_lsn <= flushed_wal_lsn else Outcome4.Fail(DropReason.WalNotFlushed)
  keep wal_ahead_invariant: page.page_lsn <= flushed_wal_lsn
  Outcome4.Ok(page)
}

/// Zone A: Raft commit-index advancement enforcing strict majority quorum and monotonicity.
fn advance_raft_commit(
  node: RaftNode,
  proposed_index: U64,
  ack_votes: U32
) -> Outcome4<RaftNode, DropReason> {
  always valid_cluster: node.cluster_size >= 1
  always bounded_proposal: proposed_index <= node.last_log_index
  check proposed_index >= node.commit_index else Outcome4.Fail(DropReason.StaleTerm)
  check ack_votes * 2 > node.cluster_size else Outcome4.Fail(DropReason.StaleTerm)
  bind next = RaftNode {
    current_term: node.current_term,
    commit_index: proposed_index,
    last_log_index: node.last_log_index,
    cluster_size: node.cluster_size
  }
  keep monotonic_commit: next.commit_index >= node.commit_index
  keep bounded_commit: next.commit_index <= next.last_log_index
  Outcome4.Ok(next)
}

/// Zone C boundary contract: page-aligned O_DIRECT io_uring storage port.
port UringStorage {
  fn submit_wal_page(
    lease: BufLease<Idle, 4096>,
    lba_offset: U64
  ) -> Outcome4<IoFlight<4096>, DropReason> by Io

  fn await_cqe(
    flight: IoFlight<4096>
  ) -> Outcome4<BufLease<Completed, 4096>, DropReason> by Io

  fn fsync_wal_barrier(
    wal_lsn: U64
  ) -> Outcome4<U64, DropReason> by Io

  fn recycle_page(
    lease: BufLease<Completed, 4096>
  ) -> BufLease<Idle, 4096>
}

/// Zone B: page-aligned WAL append and durability barrier under bounded deadline.
/// If `within 5000us` cancels while `flight` is active, Tier L-Adj registers the
/// in-flight 4096-byte page in `OrphanDmaTable` until the terminal CQE arrives.
fn commit_wal_page_durable(
  storage: UringStorage,
  lease: BufLease<Idle, 4096>,
  lba_offset: U64,
  wal_lsn: U64
) -> Outcome4<U64, DropReason> by Io {
  always page_aligned_offset: lba_offset % 4096 == 0
  within 5000us {
    bind flight = storage.submit_wal_page(lease, lba_offset)?
    bind completed = storage.await_cqe(flight)?
    bind _recycled = storage.recycle_page(completed)
    bind durable_lsn = storage.fsync_wal_barrier(wal_lsn)?
    keep durable_order: durable_lsn >= wal_lsn
    Outcome4.Ok(durable_lsn)
  }
}
```

> **关于 `%` 的区域放置说明**：在 `commit_wal_page_durable`（Zone B）中，对齐前置条件 `lba_offset % 4096 == 0` 允许使用编译期非零常量除数 `4096`。在 Zone A 纯内核（`gift-mk-src-za`）内部，原始 `/` 与 `%` 词元在词法阶段即被拒绝；Zone A 中 `MUST` 使用位掩码对齐（`(lba_offset & 4095) == 0`）。

## 5. 崩溃一致性与线速验证矩阵

| 子域与性质 | 不变量 / 故障模式 | 区域与运行时机制 | 证据层级 | Wall 2 微内核 / 门控 | 目标预算 / 包络 | 失效封闭动作 / 诊断 |
| :--- | :--- | :--- | :---: | :--- | :--- | :--- |
| **报文平面：循环终止** | 畸形链式包头导致无限报文循环（DoS） | Zone A 有界 `for` / `decreases` 度量 | `Proven` (`L2`) | `gift-mk-src-za`（Gate 0） | `0` 个无界循环 | 拒绝 `UnboundedLoopWithoutMeasure` / `NonDecreasingMeasure` |
| **报文平面：零拷贝与零分配** | 100 Gbps Rx/Tx 热路径上出现隐式 `CowClone` 或堆分配 | Zone A `never: CowClone` + MVS-2A `ReuseHit` | `Proven` (`L2`) | `gift-mk-src-za` + `gift-mk-memir` | `0` 堆分配、`0` `CowFallback` | 拒绝 `E-MEM-PROMOTE-FORBIDDEN` / `ForbiddenCowFallback` |
| **报文平面：伪共享** | 流计数器上的跨核缓存行乒乓 | Zone A/B `Disjoint Fork-Join` + 64B/128B 对齐 | `Proven` (`L2`) | Wall 1 Octagon + `liveness_layout` | `0` 共享缓存行写入 | 发射 `W-MEM-FALSE-SHARING`（`--strict` 下报错） |
| **报文平面：密码学无干扰性** | TLS/IPsec/5G NAS MAC 校验中的时序泄漏 | Zone A `Secret<T>` -> `.text.gift_ct`（`R-01`） | `Proven` (`L2`) | `gift-mk-crypto-ct`（`Wall 2C v2`） | `0` 机密分支/加载 | 拒绝 `E-CT-INDIRECT-CALL` / `E-CT-NO-HW-DIT` |
| **存储：取消时 DMA UAF** | 任务超时在内核 DMA 仍活跃时释放 `io_uring` 缓冲区 | Zone B `BufLease<S, 4096>` + `OrphanDmaTable`（`Tier L-Adj`） | `Proven` (`L2`) | `gift-mk-memir`（Gate 2） | 每条 CFG 路径 `1` 次线性使用 | 拒绝 `E-MEM-DMA-TIER-VIOLATION` / `LinearResourceDoubleUse` |
| **存储：WAL 优先违规** | 脏 B+Tree 页在其 WAL 记录持久化之前刷盘 | Zone A `page.lsn <= flushed_wal_lsn` + `Ring_Wal` `NoCancelRegion` | `Proven` (`L2`) | `gift-tcb-core`（`GFC3-v1`） | `0` 未记日志脏页刷盘 | 拒绝 `E-VER-CONTRACT-VIOLATION` / `DropReason.WalNotFlushed` |
| **存储：撕裂写与重排** | 断电留下半写 4096B 页或重排扇区 | Zone B `port Sim` 对抗缓存 + CRC-32C/BLAKE3 + WAL redo | `Dst` | `ddmin_dst` + `GFTREC01`（`*.gftr`） | 100% 前缀线性一致性 | CI 门控失败；输出最小化 `*.gftr` 回放产物 |
| **共识：多数派与日志安全** | 脑裂双主或非单调提交索引 | Zone A 纯 Raft/Paxos/VR 转移 + `PCT-d` Jepsen DST | `Proven`（步）+ `Dst`（集群） | `gift-tcb-core` + `port Sim` | 深度 `d >= 3` 调度覆盖 | 拒绝 `E-VER-CONTRACT-VIOLATION`；通过 `ddmin_dst` 缩减轨迹 |
| **内核/VMM：原生 FFI 遏制** | 被攻陷的 C DPDK/NVMe 驱动破坏 Zone A 或 `Secret<T>` | Zone C Tier 1a `MPK+Seccomp`（或 Tier 0 `Wasm-Det`） | `Proven`（小工具扫描）+ `Trust`（C 代码） | `gift-mk-mpk-x86`（Bit 11） | `0` 非法 `WRPKRU`/`XRSTOR`/syscall | 拒绝 `RogueWrpkru` / `RogueXrstor` / `RogueSyscall` / `E-FFI-HW-FALLBACK-DENIED` |
| **内核/VMM：栈溢出** | 深层报文/驱动调用链溢出内核/eBPF 栈 | Zone A 静态调用图 DAG 栈重算 | `Proven` (`L2`) | `gift-mk-memir`（`verify_memir_with_frames`） | `<= 16,384` B（Zone A）/ `<= 512` B（eBPF） | 拒绝 `StackFrameExceedsBound` / `TamperedStackFrameBound` |

## 6. 诚实的残余风险边界

遵循 Gift 的证明层级诚实定律（`spec/00` §6、§9 与 `TRUST_BOUNDARY.md`），领域 D09 明确划定软件验证所保证的范围，以及仅凭软件无法消除的物理、硬件与数学边界：

1. **存储固件欺骗（易失缓存与屏障虚报）**：消费级 SSD、配置错误的 RAID 控制器与虚拟化 Hypervisor 磁盘可能在仍将脏扇区保留在无掉电保护易失 DRAM 中时，就向上确认 `fdatasync`、`FLUSHCACHE` 或 NVMe `FUA`。当存储硬件违背自身屏障契约时，无论 `GFC3-v1` 证明还是 `port Sim` 崩溃预言机都无法阻止数据丢失。**缓解措施**：将端到端带校验和的 WAL/页恢复与企业级断电保护（PLP）NVMe 驱动器及跨独立供电/故障域的多节点共识复制相结合。
2. **静默介质比特衰减与 DRAM 比特翻转**：写入后 NAND 电荷衰减、静默扇区损坏、宇宙射线单粒子翻转与 DRAM Rowhammer 翻转均发生在 ISA 抽象层之下。**缓解措施**：对每次 `Untrusted<PageFrame>` 读取校验逐页 CRC-32C/BLAKE3 校验和、运行带多副本多数派读修复的定期后台擦洗器，并在存储与共识节点部署 ECC DRAM。
3. **DMA、IOMMU、内核与微架构信任根**：`BufLease<S, 4096>` 与 `OrphanDmaTable` 消除了用户态 DMA 释放后使用，`gift-mk-mpk-x86` 消除了 `.text` 中未经授权的 `WRPKRU`/`XRSTOR`/syscall 小工具，但被攻陷的 NIC/NVMe 固件、配置错误的硬件 IOMMU（VT-d / AMD-Vi）、有缺陷的 OS 内核或共享核心瞬态执行侧信道（Spectre、MDS、L1TF）均位于软件证明边界之外。**缓解措施**：为 DPDK/VFIO 队列强制硬件 IOMMU 隔离、将 MPK 与严格 `seccomp-bpf` 过滤器配对，并将根密码学密钥委派给外部硬件边界（`SecretSink` / HSM / 飞地）。
4. **分布式不可能性（CAP、FLP、两军问题）与有界 DST 覆盖**：线性一致共识引擎（`Raft`/`Paxos`/`VR`）仍受 CAP 约束——少数派分区 `MUST` 牺牲可用性而非违背安全性——并依赖部分同步（`within` 有界截止期限）绕过 FLP。此外，`PCT-d` 与 Jepsen 风格 DST 在已探索调度与故障模型上产出 `Dst` 证据，绝非无界异步执行上的 `Proven` 全域活性；`gift-verdict-mux` 严格保持这一区分而杜绝证明洗白（`Proven > Dst > Trust`）。
5. **L1/L2 验证 vs. L3 经认证编译**：当前形式化保证涵盖 Level 1 Lean 4 抽象模型（`0 sorry`、`0` 自定义公理）与 Level 2 独立 Wall 2 微内核检查（`gift-tcb-core`、`gift-mk-src-za`、`gift-mk-memir`、`gift-mk-mpk-x86`、`gift-verdict-mux`）。从 `.gift` 源码到发射的原生机器码的完整 Level 3 机械化提取与机器校验翻译验证尚未宣称，仍追踪于 [`OPEN_GAPS.md`](../../../../../OPEN_GAPS.md)。
