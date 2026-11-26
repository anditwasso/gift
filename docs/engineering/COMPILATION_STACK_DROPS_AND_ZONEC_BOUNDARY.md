# 编译栈信息损耗审计与 Zone C 原生边界架构

> **路径**：`docs/engineering/COMPILATION_STACK_DROPS_AND_ZONEC_BOUNDARY.md`
> **核心论点**：编译不是无损恒等变换，而是用高层数学不变量的**有向耗散**换取底层硬件确定性控制。严谨架构必须把每一层被剥离的机制明确分类为：**`[P]` 意外性能损耗**、**`[D]` 故意确定性/可验证性权衡** 或 **`[H]` 物理/安全隔离防火墙**。

---

## 一、8 层编译栈逐层信息损耗审计

| 跃迁层 | 被隐藏 / 剥离的机制 | 分类 | 性能影响 | 架构补偿机制 |
| :--- | :--- | :---: | :--- | :--- |
| **L0 人类意图 → L1 Gift 表层/CIR** | 无界递归、隐式墙钟与全局环境 I/O、可变有环图、回溯正则 | `[D]/[H]` | 负开销（净收益） | `M0-ANF`、`StepClock`、`Arena<T>`、`.rodata` `StaticDfa` |
| **L1 Gift CIR → L2 Rust-0** | SMT 精化与守恒证明（`GFC1`）、代数效应行、Rust `'a`/GAT/HRTB/过程宏/`unsafe` | `[D]` + 局部 `[P]` | 仅在触发 `CowArc` 时 `0%–15%` | `L1-MemIR` Perceus 原地复用、`@in_place`、Wall 2 侧车 `GFC1` |
| **L2 Rust-0 → L3 Full Rust / MIR** | 跨函数精化值域、栈展开 CFG 边、非 `#[repr(C)]` 自由内存布局 | `[P]/[D]` | `5%–20%` | `-C panic=abort`（`core_m0`）、`#[repr(C)]`、边界前置断言 |
| **L3 Rust MIR → L4 LLVM IR** | Tree/Stacked Borrows 细粒度别名、强 ADT 不变量、恒定时间安全语义 | `[P]/[H]` | `5%–30%`（别名阻塞 SIMD） | `-C lto=fat -C codegen-units=1`、`BINSEC/Rel` + `cargo-checkct` 二进制审计 |
| **L4 LLVM IR → L5 x86-64 / ARM64 ISA** | 无限虚拟 SSA 寄存器、目标 SIMD（`AVX2`/`AVX-512`/`NEON`）、细粒度硬件依赖序 | `[P]` | `20%–800%`（缺 SIMD 矢量化） | `-C target-cpu` / CPUID 多版本分发、`core::arch` |
| **L5 ISA → L6 CPU 微架构** | 乱序 ROB/PRF/端口争用、TAGE 分支预测、L1/L2/LLC 伪共享、store-to-load 转发、dTLB | `[P]/[H]` | `2×–50×`（缓存与伪共享） | SoA 布局、`#[repr(align(64))]`、PGO/BOLT、无分支热路径 |
| **L6 微架构 → L7 硅片与物理层** | RC 互连与 NUMA 跳距、DVFS 热降频、宇宙射线 SEU 位翻转、DPA/EMA 物理侧信道 | `[P]/[H]` | 长尾抖动与静默比特损坏 | NUMA 绑核、`CRC32C`+`BLAKE3`（`GFCBOR1`）、HSM/TEE `SecretSink` |

### 按工作负载选择最小损耗流水线
1. **高保证状态机（`core_m0`，Zone A）**：`Gift L1-CIR → M0-ANF + GFC1 → Rust-0 → rustc/LLVM (-O3, lto=fat, codegen-units=1, panic=abort)` + 三路 DDC（`LLVM` / `Cranelift` / `gift-vm`）。
2. **亚 50ms 开发环与沙盒插件**：`Gift CirBody → GFVM1（gift-vm 16B 寄存器虚拟机）`，共享确定性内核语义，严格 `FuelBudget` 计量。
3. **分布式工作流与 I/O 宿主（`dist_m2` + `app_host`，Zone B/C）**：`dist_m2` 编译为纯数据 `PersistedCps<S>`；Zone C 使用预编译非泛型 `gift-host-rt` 外观门面（`tokio`/`sqlx`/`hyper`）。
4. **极限算力 / 硬件核（Zone C 原生区）**：原生 Rust + `core::arch` / Zig / C / 内联汇编 / CUDA，通过零拷贝 `SyncPinLease` / `AsyncDmaLease<T>` 跨越边界。

---

## 二、原生 Rust 亦无法直接控制的 6 类硬件底层控制

1. **物理寄存器钉扎与保证尾调用（`musttail`）**：稳定版 Rust 无法将虚拟机 `pc`/`sp`/`fuel` 钉死到 `r12`–`r15` 或强制尾部跳转 `jmp`；>100M ops/sec 调度器需在 Zone C 下沉至 `asm!` 或 Clang `__attribute__((musttail))`。
2. **显式 SIMD 端口交错与软件流水线**：越界与溢出检查易破坏编译器自动矢量化；密码/解析热核应使用 `core::arch` + 运行时 CPUID（`is_x86_feature_detected!`）。
3. **缓存预取、非时序存储（NT Store）与 NUMA**：`_mm_prefetch`/`PRFM`、`MOVNTDQ` 流式 WAL 写入、HugePages 与 64 核以上 `mbind`/`sched_setaffinity`。
4. **分支布局与强制无分支执行**：采用 PGO+BOLT 优化 `iTLB`/分支误预测，用 `black_box`/`asm!` + `BINSEC/Rel` 防止 LLVM 把恒定时间位掩码重新优化回条件分支。
5. **弱内存序硬件原语**：ARM64 需开启 `-C target-feature=+lse` 消除 LL/SC 活锁；`PREFETCHW` 避免 CAS 前共享态到独占态的双倍往返。
6. **特权指令集、裸中断服务（ISR）与 MMIO/DMA**：`read_volatile` 既非原子也非内存屏障，必须配合 `fence(Ordering::Release)` 与架构屏障，严禁跨 `extern "C"` 栈展开。

---

## 三、Zone C 原生边界准入矩阵

### 编写 Zone C 原生代码的 6 类合法触发器
| 触发器 | 类别 | 精确工程依据 |
| :---: | :--- | :--- |
| **M1** | **生态引力与零 FFI 税** | 直接复用成熟工业协议栈（`sqlx`、`hyper`、`reqwest`、`rustls`、Kafka、AWS KMS/Nitro），避免双运行时序列化税 |
| **M2** | **异步 I/O 与 OS 宿主控制** | `epoll`/`kqueue`/`io_uring` 事件循环、TCP 连接池、`CLOCK_BOOTTIME`、完整 `TzDb`、`SIGTERM` 五阶段排空 |
| **M3** | **极限计算热点核** | 实测占用 `>= 70%` CPU 的热点循环，需显式 SIMD、预取或 GPU 卸载（`BLAKE3`、`zstd`、向量检索） |
| **M4** | **硬实时、ISR 与硬件安全** | 微秒级中断、DMA 环（`AsyncDmaLease<T>`）、HSM `Pkcs11Sink`、Nitro Enclave `vsock` |
| **M5** | **合规验证旧库与行业 SDK** | FIPS 认证 OpenSSL/BoringSSL、SQLite/RocksDB、专有硬件厂商 SDK |
| **M6** | **异构加速器目标** | CUDA/PTX/ROCm/Triton GPU 内核或 FPGA/ASIC 卸载 |

### Zone C 内部语言选型
- **默认首选原生 Rust**：覆盖 M1/M2/M3 —— 与 `app_host` 无 FFI 边界开销，`unsafe` 被锁进最小受审孤岛，原生无缝集成 `catch_unwind`。
- **Zig / C**：覆盖 M4/M5 —— 裸机交叉编译、C ABI 头文件、`musttail` 与厂商 C/C++ 库封装。
- **内联汇编（`core::arch::asm!`）**：极窄外科手术式内核（恒定时间密码学、裸 ISR、寄存器钉扎 VM 循环）。
- **CUDA / PTX / Triton**：通过 `AsyncDmaLease<T>` 与有界 `within` 超时异步调用的专用并行张量核。

### 对 `core_m0` / `dist_m2` 的零污染防火墙保证
每一次跨越 Zone C 边界必须强制执行四重不可绕过门禁：
1. **`catch_unwind` Panic 截断墙**：将所有 panic 收敛为静态闭合枚举 `HostFailure::Panic(HostPanicErr)`（剥离动态字符串）并通过 `QuarantineGuard<R>` 隔离关闭受损资源；
2. **强制入站污点标记（`Untrusted<T>`）**：Zone C 返回的全部非单元值一律包裹为 `Untrusted<T>`，经 `TaintGate::validate()` 净化后方可进入 `core_m0`/`dist_m2`；
3. **有界截止时间（`within`）**：所有外部调用携带绑定取消令牌的物理/逻辑时限；
4. **确定性燃料计量（`FuelBudget`）**：插件与宿主调用严格计数，确保 Zone C 绝不使 `core_m0`/`dist_m2` 状态机饥饿或发散。
