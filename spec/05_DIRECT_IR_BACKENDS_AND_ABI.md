# 05 · 零 rustc Direct-IR 后端矩阵、语义红线与底层运行时

| 元数据项 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-CLEAN-SPEC-05` |
| **规范版本** | `Gift Core v1.0`（Clean Spec v1.0 SSOT） |
| **规范状态** | `Normative` |
| **适用范围** | 6 车道 Direct-IR 后端矩阵、语义等价红线 `R-01`..`R-04`、Wheel-First 基础设施（`< 3,000 LOC` 胶水）、OS 生存语义、Tier 2 垂直后端挂载点与 `v0.2.0` Star-11 Wave 8–12 实装优化/发射/差分验证矩阵 |
| **规范用语** | 本文档中的 `MUST`、`MUST NOT`、`SHALL`、`SHOULD`、`MAY` 按 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 解释 |

## 1. 零 `rustc` 主路径原则与 `Rust-0` 降级定位

1. **零 `rustc` 主编译路径**：Gift Core v1.0 编译器 `MUST` 直接从 `GPQ-SSA` / MemIR 降级至目标后端 IR 或机器码，主编译、优化、链接与验证路径 `MUST NOT` 依赖 `rustc` 或 `cargo`。
2. **`Rust-0` 降级定位**：`Rust-0` `SHALL NOT` 作为 Core 编译后端，仅降级为可选 Zone C FFI 胶水生成器（`gift bindgen --rust-ffi`）及显式可选弹射目标（`crates/gift-codegen/src/rust0_masterpiece.rs`），用于桥接既有 Rust 生态库或导出可读三区 Rust 2024 源码，并强制受 Zone C 污点边界与 Panic 防火墙约束。
3. **单一语义真源与可观测性对称**：全部 6 个主路径后端 `MUST` 在 `R-01`..`R-04` 语义红线下保持可观测行为逐比特等价；所有隐式插入的检查与转换 `MUST` 经 `DebugSideTable` 精确映射回 `GFTSPAN1` 源码跨度。

## 2. 零 `rustc` 主路径 Direct-IR 多车道后端矩阵

| 后端车道 | 目标定位与适用域 | 输入与降级路径 | 关键契约与限制 |
| :--- | :--- | :--- | :--- |
| **`GFVM1`** | 字节码 VM / 确定性仿真（`port Sim`） / 差分预言机 | `GPQ-SSA` → 16B 寄存器字节码 | 强制 Fuel 计量与确定性调度；作为 6 端差分参考预言机（配合 `crates/gift-runtime/src/diff_oracle.rs`）；严禁运行生产 `Secret<T>`（`R-01`） |
| **`Cranelift CLIF`** | v1.0 默认 Dev 后端（本地开发与增量构建） | `GPQ-SSA` → [Cranelift](https://cranelift.dev/) CLIF → `cranelift-object` | 支持可选 **[`TPDE`](https://arxiv.org/html/2505.22610v1)** 亚 10ms 热重载车道；二者均严禁处理 `Secret<T>`（`R-01`） |
| **`Direct LLVM IR`** | Prod 生产优化后端 | `GPQ-SSA` → Safe-LLVM IR → 目标机器码 | `MUST` 严格遵守 2.1 节 6 条 Safe-LLVM 硬契约；严禁处理 `Secret<T>`（`R-01`） |
| **`Direct Wasm-Det`** | Tiny / Zone A / 确定性沙盒与冷排空后端 | `GPQ-SSA` → Wasm 2.0 确定性子集（`crates/gift-codegen/src/wasm_emit.rs`） | 锁死 Wasm 2.0 `trunc_sat`、规范 Quiet NaN、禁松弛 SIMD；全模式（含 AOT/JIT）严禁 `Secret<T>`（`R-01`） |
| **`Direct RV64IMAC`** | Zone A 嵌入式与形式化认证后端 | `GPQ-SSA` → RV64IMAC 机器码（`crates/gift-codegen/src/riscv64.rs`） | 无 `Zicclsm` 强制逐字节非对齐读写、无 FPU 强制 `SoftFloat-Det`（`R-02`）；极低代码生成复杂度 |
| **`Direct x86_64-CT` / `AArch64-CT` / `RV64-CT`** | 密码学与机密计算专用车道 | `GPQ-SSA`（`Secret<T>` 域）→ 恒定时间机器码 / 受审 CT 汇编核 | 唯一允许处理生产 `Secret<T>` 的原生执行车道（配合 `gift-mk-crypto-ct` `Wall 2C v2` `G-CT-1..4` 门禁） |
| **`Rust-0`（降级/可选弹射）** | 可选 Zone C FFI 胶水（`rust_bindgen.rs`）与 9 遍 3-Zone 可弹射源码（`rust0_masterpiece.rs`） | 接口清单 / `UpqModule` → Zone B/C 边界绑定或三区 Rust 2024 | 非 Core 后端；受 Zone C Panic 防火墙与污点约束 |

### 2.1 `Direct LLVM IR` 的 6 条 Safe-LLVM 硬契约（`SL-01`..`SL-06`）

1. **`SL-01`（零 `undef`/`poison` 传播）**：所有局部变量、填充字节与控制流汇合值 `MUST` 显式零初始化或经 `freeze` 固化；未经静态证明无溢出时 `MUST NOT` 附加 `nsw`/`nuw`/`exact`。
2. **`SL-02`（严格所有权别名）**：禁用激进 C/C++ TBAA 重排；`noalias` 仅标注于经 MVS-2A 静态证明独占的指针参数。
3. **`SL-03`（确定性浮点与数学库锁定）**：禁用 `fast`/`nnan`/`ninf`/`nsz`/`arcp`/`contract`/`afn`/`reassoc`；禁止隐式 FMA 融合；超越函数统一路由至 `gift-libm`。
4. **`SL-04`（前向进展与屏障保活）**：禁止依赖 `mustprogress` 静默删除轮询循环；`OpaqueBarrier` 降级为不可被 LICM/GVN/DSE 移除的受保护语义屏障。
5. **`SL-05`（零 UB 算术与移位前置守卫）**：进入 LLVM IR 前完成 `/` `%` `-x` 移位与浮点转整数全路径守卫（见 `R-03`）。
6. **`SL-06`（机密数据隔离与清零防消除）**：管线入口硬拒一切用户态 `Secret<T>` 域；非 `Secret<T>` 显式擦除及运行时 `SecretArena` 裸页回收 `MUST` 降级为 `llvm.memset.p0(..., isvolatile = true)` 紧跟 `OpaqueMemoryBarrier()`，严禁仅依赖可能被 LTO 内联消除的 `explicit_bzero`。

## 3. 6 后端语义等价性硬禁行红线（`R-01`..`R-04`）

### 3.1 `R-01`：密码学机密类型（`Secret<T>`）路由红线

- **永久硬禁**：`Secret<T>` 及任何含 `Secret<T>` 的复合类型、切片或闭包环境，`MUST NOT` 进入 `TPDE`、`Cranelift CLIF`、`Direct LLVM IR`、`Direct Wasm-Det`（含 AOT/JIT 全部模式）或生产环境 `GFVM1`。
- **唯一合法路径、内联隔离与 CT 闭包闭环**：凡签名含 `Secret<T>` 或函数体内调用 `.expose_scoped` 的函数自动标记为 CT 污点单元，强制路由至 `Direct x86_64-CT` / `AArch64-CT` / `RV64-CT`（落入独立 `.text.gift_ct` 节），严禁内联进非 CT 调用方；CT 污点单元内直接调用的一切纯辅助例程 `MUST` 自动执行 CT 单态化克隆并落入 `.text.gift_ct` 接受 `Wall 2C v2` 审计，且**严禁在 CT 单元内发起不透明间接调用或 `port`/函数指针分发（`E-CT-INDIRECT-CALL`）**。
- **测试仿真限定**：仅在非生产 `port Sim` / `port Test` 编译域下，`GFVM1` `MAY` 以功能仿真桩执行 `Secret<T>` 逻辑，任何生产构建目标 `MUST` 硬阻断该模式。

### 3.2 `R-02`：非对齐访存、软浮点与确定性数学库红线

- `RV64IMAC` 未声明 `Zicclsm` 时，所有无法静态证自然对齐的访存 `MUST` 降级为逐字节非对齐读写序列；无 FPU 目标强制走 `SoftFloat-Det`。
- 自 v0.1 起，全部 6 端统一链接基于 [CORE-MATH](https://gitlab.inria.fr/core-math/core-math)（MIT，$\le 0.5\text{ ULP}$）的 `gift-libm`，并严格遵循 [IEEE 754-2019](https://standards.ieee.org/standard/754-2019.html) 确定性子集（`roundTiesToEven`、仅在可观测位边界 `to_bits`/`is_sign_negative`/`is_sign_positive`/`signum`/`copysign`（规范化 `y` 与 NaN 结果）/`total_cmp`/`Display`/`Debug`/`GFABI1`/`GFCBOR1` 规范化 Quiet NaN 为 `0x7FC0_0000`/`0x7FF8_0000_0000_0000` 而不污染热循环、`min`/`max` 统一 IEEE `minimum`/`maximum`、禁用隐式 FMA 与 FTZ/DAZ，并在 Zone C FFI 边界保存/恢复 `MXCSR`/`FPCR`）。

### 3.3 `R-03`：零 UB 算术、移位与截断转换红线

- 裸 `/` `%` `-x`、移位及越界切片全路径守卫，统一触发 `ArithFault (0x0010..0x0015)` 确定性陷阱（含 `SL-05` `SliceIndexOutOfBounds`，跨越 `GFABI1` 统一映射为 `Outcome4::HALT`），零硬件分歧。
- 128-bit 双字移位实现 `MUST` 对 **`k == 0`** 与 `k == 64` 显式守卫，杜绝 `64 - 0 = 64` 移位 UB。
- `Direct Wasm-Det` 锁死 Wasm 2.0 `trunc_sat` 指令族；全部 6 端浮点饱和转整数保持 `NaN -> 0` 逐比特等价。

### 3.4 `R-04`：`Outcome4`、ZST、`DetRng` 与 `OpaqueBarrier` 红线

1. **`Outcome4` 24B 显式 `OutPtr` + 全 6 端 `ZERO-PAD-INVARIANT`**：`Outcome4` 固定 24B（`align = 8`），所有返回 `Outcome4` 的跨 `GFABI1` 及可失败边界函数统一经调用方传入的显式 `OutPtr` 写回（内部纯值函数允许寄存器直接返回）；全部 6 端对所有跨 `GFABI1` 或可按字节观测的结构体/枚举填充字节均强制显式清零。
2. **ZST 内部擦除 + `GFABI1` 1B 哨兵与独立 no-op `VWT`**：仅限内部 Gift ABI 路径在后端代码生成前擦除 ZST 物理槽位（`ZstLinear` 遵循晚期擦除）；凡跨越 `GFABI1` 边界（含独立参/返及 `GFABI1` 导出结构体内部 ZST 字段）均与 `07` §3.3.3 保持一致，实体化为 1B 哨兵 `0x00`（`size=1, align=1`）并绑定唯一静态只读 no-op `VWT`。
3. **`DetRng` 全局唯一 `ChaCha12`**：全部 6 端与运行时 `port DetRng` 唯一锁定 12 轮 `ChaCha12`，严禁替换为 OS `rand()` 或硬件随机指令。
4. **全 6 端 `OpaqueBarrier` 规约**：全部 6 端提供统一的 `OpaqueBarrier(val)` 与 `OpaqueMemoryBarrier()`，阻止跨屏障常量传播、CSE、DSE 与重排。

## 4. Wheel-First 基础设施 TCO（`< 3,000 LOC` 胶水）与 `.text` 全等门禁

| 基础设施层级 | 强制复用成熟轮子 | 职责边界 |
| :--- | :--- | :--- |
| 目标文件封装 | `cranelift-object` | 统一输出 ELF / Mach-O / COFF 可重定位对象文件 |
| 底层内建原语 | `compiler-builtins` | 128-bit 乘除余、`SoftFloat-Det` 与栈探测 |
| 确定性数学库 | [CORE-MATH](https://gitlab.inria.fr/core-math/core-math)（MIT） | `gift-libm` 0.5 ULP 正确舍入超越函数 |
| 链接器 | [LLVM `lld`](https://lld.llvm.org/)（Prod） / [`wild`](https://github.com/wild-linker/wild)（Linux Dev） | 生产确定性链接 + Linux 开发态极速链接 |
| 轻量 Sysroot | [`musl`](https://musl.libc.org/about.html) / `libSystem.tbd` / Win32 `.def` | 零专有 SDK 依赖，100% 商用免费跨平台密封链接 |
| 调试与因果展开 | [`gimli`](https://github.com/gimli-rs/gimli) + `DebugSideTable` + `.gift_causal_unwind` | DWARF 5 行号表 + SFrame v3 风格无帧指针异步信号安全栈展开 |

- **胶水总量红线**：基础设施胶水源码总计严格 **`< 3,000 LOC`**。
- **CI 剥离前后 `.text` 字节全等门禁**：同一源码分别构建“完整调试信息版”与 `--strip-debug` 版，其 `.text` 与 `.rodata` 段 SHA-256 摘要 `MUST` 100% 逐字节全等。

## 5. OS 生存语义与底层运行时契约

1. **显式可失败分配（`TryAlloc` / `allocator-api2`）**：所有堆分配入口暴露显式错误返回，`MUST NOT` 默认 `abort()` 崩溃。
2. **栈溢出防护（`sigaltstack` + Guard Page）**：每线程栈底映射至少 1 页不可读写 Guard Page，并注册独立 `sigaltstack`（建议 $\ge 64\text{ KiB}$）；捕获栈溢出后仅用异步信号安全原语结合 `.gift_causal_unwind` 输出诊断并退出。
3. **`SIGTERM` 信号协调线程、`ACTIVE_CT_LEASES` 静默屏障与先零化无损退出**：物理隔离业务环 **`Ring_Biz`** 与日志持久化环 **`Ring_Wal`**。进程启动时在派生任何工作线程前，主线程 `MUST` 调用 `pthread_sigmask(SIG_BLOCK, ...)` 屏蔽 `SIGTERM`/`SIGINT`（由子线程继承），并由专用非阻塞信号协调线程（`signalfd` / `kqueue EVFILT_SIGNAL` / `sigwait`）接收 `SIGTERM`，立即停止 `Ring_Biz` 新请求并取消可取消业务任务，**严禁中断位于 `NoCancelRegion` 内的 `Ring_Wal` 刷盘**；在全局静态固定槽池 **`SECRET_ARENA_REGISTRY`**（运行期池化复用、**严禁运行期 `munmap`**）上先等待 **`ACTIVE_CT_LEASES == 0` 静默屏障**（防止清零运行中的 CT 线程明文），再逐字节不可消除写零 + `OpaqueMemoryBarrier()` + `munlock` 后调用 `_exit(0)`（`SecretArena` 永久免疫 `LEAK_ON_EXIT`）。在 `SIGSEGV`/`SIGBUS` 紧急 `sigaltstack` 处理器内仅执行纯 async-signal-safe 写零 + `OpaqueMemoryBarrier()` + `_exit`（不调用非 AS-safe 的 `munlock`）。
4. **机密内存 OS 防护**：运行时为 `Secret<T>` 分配独立页对齐 `SecretArena`（默认 64 KiB，登记入 `SECRET_ARENA_REGISTRY`），施加 `MADV_DONTDUMP`、`MADV_WIPEONFORK`（macOS/BSD 用 `minherit(..., INHERIT_ZERO)` 防 `fork()` 继承明文）、`mlock` 与防消除 `zeroize`；若 `mlock` 返回 `ENOMEM`/`EPERM`，生产严格模式 Fail-Closed，非严格开发模式输出结构化审计告警。

## 6. Tier 2 垂直后端挂载点（Profile 隔离）

以下后端挂载点严格归属 Tier 2 Profile，`MUST NOT` 污染 Tier 0 Core：
1. **`profile-compute`（VLA-SIMD / GPU SPIR-V & WGSL）**：面向 ARM SVE/RVV 的向量宽度无关降级，以及基于 `naga` / 零依赖 `crates/gift-codegen/src/spirv_emit.rs` 的 SPIR-V 1.6 / WGSL GPU 计算核降级（无动态堆分配、禁传 `Secret<T>`）。
2. **`profile-embedded`（`port Mmio` + [`RTIC`](https://rtic.rs/)/SRP）**：类型化内存映射 I/O 端口（精确位宽、不可合并、硬件屏障保护）与基于堆栈资源协议（SRP）的单栈静态优先级抢占调度。

## 7. `v0.2.0` Star-11 实装优化管线、多目标原生发射器与差分验证矩阵（Wave 8–12）

在 `v0.2.0` Star-11（27 Crates，`MSRV 1.100`，`resolver = "3"`，0 外部 Cargo 依赖，`#![forbid(unsafe_code)]`，配合 `93` 个 Lean 4.36.0 证明文件 / `1,736` 条定理 / `0 sorry`）中，Direct-IR 中端优化、多目标 0-`rustc` 代码生成、Wall 2 证明擦除与 3 路逐比特差分预言机已按以下模块实装，详细质量标准见 [`docs/architecture/MULTI_TARGET_GOD_TIER_CODEGEN_STANDARD.md`](../docs/architecture/MULTI_TARGET_GOD_TIER_CODEGEN_STANDARD.md) 与 [`docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md`](../docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md)：

### 7.1 `gift-ir` GPQ-SSA 中端优化与表示合成管线（8 模块）

| 实装模块 | 算法与确定性契约 |
| :--- | :--- |
| `crates/gift-ir/src/egraph.rs` | **Fuel-Bounded E-Graph**：路径压缩 Union-Find + `BTreeMap` 哈希合并 + 同余闭包（`rebuild`），消除纯整数/位运算/比较表达式的阶段顺序问题 |
| `crates/gift-ir/src/sccp_gvn_licm.rs` | **SCCP / GVN / LICM**：Wegman-Zadeck 稀疏条件常量传播（溢出/除零 Fail-Closed）、全局值编号与循环不变量外提 |
| `crates/gift-ir/src/sea_of_nodes_gcm.rs` | **Click GCM**：Cliff Click Sea-of-Nodes 全局代码移动（支配树深度 + 自然循环深度下的 Schedule-Early / Schedule-Late / 最小循环深度放置） |
| `crates/gift-ir/src/liveness_layout.rs` | **Sparse Liveness + Pettis-Hansen + Cache-Line Packer**：稀疏逆向活跃度与 `.clone() -> move` 降级、Pettis-Hansen 基本块热路径布局与 64B 缓存行结构体紧排 |
| `crates/gift-ir/src/polyhedral_vec.rs` | **GCD / Banerjee + SLP**：精确 `i128` 欧几里得 GCD 与 Banerjee 不等式仿射循环依赖分析 + 确定性超字级并行（SLP）向量化规划 |
| `crates/gift-ir/src/ipo_inliner.rs` | **Tarjan SCC + 32 KiB L1i IPO**：确定性调用图 Tarjan 强连通分量检测（识别直接/互递归）与 32 KiB L1i 指令缓存预算内联器 |
| `crates/gift-ir/src/structurizer.rs` | **CFG-to-AST Structurizer**：基于支配树、后支配汇合点与自然循环的扁平 `GPQ-SSA` 基本块结构化重构 |
| `crates/gift-ir/src/repr_synth.rs` | **Auto Bit-Width & Wire-Tag Synthesis**：基于已证明闭区间 `[lo, hi]` 自动收窄最小健全机器整数位宽，并确定性合成稳定线缆标签 |

### 7.2 `gift-codegen` 0-`rustc` 多目标代码生成、分配与绑定矩阵（15 模块）

| 实装模块 | 目标平台 / 算法与契约 |
| :--- | :--- |
| `crates/gift-codegen/src/regalloc.rs` | **Poletto-Sarkar Linear-Scan**：x86-64 9 个非 ABI/非暂存通用寄存器（`rbx`, `r12`–`r15`, `r8`–`r11`）线性扫描分配 |
| `crates/gift-codegen/src/ssa_graph_color.rs` | **George-Appel IRC**：基于稀疏逆向活跃度的精确 SSA 冲突图构建与五阶段迭代寄存器合并（Iterated Register Coalescing） |
| `crates/gift-codegen/src/simd_native.rs` | **x86 AVX2 / AArch64 NEON**：x86-64 SSE2 与 2B/3B VEX 编码 256-bit AVX2 + AArch64 NEON 128-bit 原生机器码发射及 `SlpPack` 直接降级桥 |
| `crates/gift-codegen/src/persisted_cps_emit.rs` | **`GFCPS1` + Axiom A2**：零堆 `#![no_std]` `PersistedCps` 可恢复状态机发射器，`b"GFCPS1\0\0"` 魔数 + 纪元标签 + IEEE CRC-32 + Axiom A2 跨纪元迁移透镜 |
| `crates/gift-codegen/src/x86_64.rs` + `elf64.rs` + `pe64.rs` | **x86-64 Native（Linux ELF64 / Windows PE32+）**：SysV AMD64 / Win64 汇编器与独立 ELF64、Windows CUI PE32+（`.exe`）可执行文件发射器 |
| `crates/gift-codegen/src/aarch64.rs` + `macho64.rs` | **AArch64 Native（Linux ELF64 / macOS ARM64 Mach-O64）**：ARMv8-A 32-bit 定宽指令发射器 + Linux ELF64 与 16 KiB 页对齐 Apple Silicon Mach-O64 发射器 |
| `crates/gift-codegen/src/riscv64.rs` | **RISC-V 64 Native（Linux ELF64）**：`RV64IM` 32-bit 定宽编码器、Linux RV64 ELF64 发射器与结构校验器 |
| `crates/gift-codegen/src/wasm_emit.rs` | **Wasm-Det（`.wasm`）**：零依赖确定性 WebAssembly 1.0 二进制模块编译器（Type/Function/Export/Code 节与确定性 Relooper） |
| `crates/gift-codegen/src/spirv_emit.rs` | **SPIR-V 1.6（`.spv`）**：零依赖确定性 SPIR-V 1.6（`0x07230203` / `0x00010600`）计算着色器编译器与结构校验器 |
| `crates/gift-codegen/src/rust0_masterpiece.rs` | **9-Pass 3-Zone Rust-0**：可选三区可弹射 Rust 2024 代码生成器、Wall 2 `VerifiedRange` 证明擦除集成与 `R01`–`R16`（`10,000 bps`）静态质量审计器 |
| `crates/gift-codegen/src/rust_bindgen.rs` | **Rust 2024 `GFABI1` Bindgen**：Zone B/C `#![forbid(unsafe_code)]` 宿主互操作绑定生成 |
| `crates/gift-codegen/src/polyglot_bindgen.rs` | **Polyglot Bindgen（TS / Python / WIT）**：确定性生成 TypeScript `.d.ts`、Python 3.11+ 类型模块 `.py` 与 Wasm Component Model `.wit` 接口 |

### 7.3 Wall 2 证明擦除与 3 路逐比特差分验证（2 模块）

| 实装模块 | 验证与差分契约 |
| :--- | :--- |
| `crates/gift-verify/src/range_cert.rs` | **Wall 2 `VerifiedRange` `i128` Proof Erasure**：在 `UpqFunctionArena` 上执行确定性 Fail-Closed 精确 `i128` 闭区间传播与分支守卫精化，生成可供后端安全擦除冗余溢出/越界检查的 `VerifiedRange` 证书 |
| `crates/gift-runtime/src/diff_oracle.rs` | **3-Way Bit-Exact Differential Oracle + `ddmin`**：跨未优化 `UpqVm`、优化后 `UpqVm` 与可选第三路外部原生执行车道（如 ELF64）逐比特比对 `exit_code` 与 `stdout`，并对任意分歧反例执行确定性 `ddmin` 最小化 |
