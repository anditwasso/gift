---
id: SPEC-M7
spec_id: SPEC-M7
title: Gift Rust-0 目标语言语法边界、编译栈损耗审计与 Wall 2 验证器规范
status: frozen
cell: I4,I5->O3,O4/Rust0-TCB+Zero-Alloc
discipline: Compilation/Formal-TCB
axis: Rust0-Wall2-Constitution
owns_goals: [G-13, G-14, G-15, G-16, G-19]
covers_goals: [G-06, G-12, G-13, G-14, G-15, G-16, G-19]
---

# Gift `Rust-0` 目标语言语法边界、编译栈损耗审计与 Wall 2 验证器规范（`SPEC-M7`）

> 隶属 [总纲](./00_CONSTITUTION_AND_NUMBERS.md)。主责第 4 跳 $C \to M$ 全四公理 `G-13`–`G-16` 与人机零信任闭环 `G-19`，协覆盖 `G-06`（Wall 2 无环信任子域）与 `G-12`（零开销效应与内存最优侧）。目标唯一归属契约见 [`SPEC-M8` §2.1](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)。
> **规范定位**：本规范定义 Gift 编译管线的 `Rust-0`（确定性 Rust 2024 受限子集）语法边界、剪除复杂性后的底层补偿与十项工程权衡、8 层编译栈信息损耗审计、Zone C 原生边界准入矩阵与零污染防火墙，以及全仓唯一独立最小可信计算基 **Wall 2 验证器**（`crates/gift-verifier/`）的校验协议。

## 1. 双墙信任隔离架构（Two-Wall Trust Architecture）

Gift 采用“认证翻译器（Certifying Translator）”信任模型，将复杂的编译优化与自动定理证明从可信计算基（TCB）中剥离：

- **Wall 1（非可信前端与求解层，`crates/gift-v1-frontend/`）**：承担词法/语法分析、行多态效应推导、内存所有权变换（`L1-MemIR`）、`M0-ANF` 规范化、SMT/CHC 求解与 `Rust-0` 代码生成。Wall 1 在安全模型中被视为**不可信组件**。
- **Wall 2（全仓唯一独立最小可信计算基，`crates/gift-verifier/`）**：全仓 Wall 2 TCB 严格统一收口至独立 Crate `crates/gift-verifier/`，其 `Cargo.toml` 仅允许 `{syn, sha2}` 三个底层依赖（严禁 `serde`、`tokio`、`clap`、`anyhow` 等外围依赖），对 Wall 1 输出的最终 `.rs` 目标源码与 `GFC1 v2` 二进制证明证书执行独立、确定性、失效封闭（fail-closed）的复核，直接阻断 Wall 1 的误编译或证明伪造。任何历史文档中指向旧核或 2 依赖子集的散落表述均以 `crates/gift-verifier/`（`{syn, sha2}`）为唯一权威。

## 2. `Rust-0` 精确语法边界（白名单与禁用黑名单）

### 2.1 允许白名单

- **模块与属性**：`#![forbid(unsafe_code)]`、`#![no_std]`（`core_m0` 强制）、`#![deny(clippy::indexing_slicing)]`、`#[repr(C)]`、无 panic 内置宏白名单（`matches!`、`cfg!`、`stringify!`）。
- **值语义与双缓冲 ABI**：栈上值传递、显式所有权转移、单层匿名借用（`&T` / `&mut T`）及 `core_m0` 五参数双缓冲步进 ABI。
- **受限控制流与代数类型**：`pub fn`/`fn`、扁平 `M0-ANF` 局部绑定、`if`/`else`、静态有界 `for` 循环、`struct`/`enum`、完备 `match`、常量泛型与确定性零分配集合（`DetIndexMap`、`BoundedSet`、`BoundedVec`、`BoundedStr`）、`Result`/`Option`、`checked_*`/`saturating_*` 与 `Decimal<S>`。
- **`SH-3` 经认证边界擦除唯一原语（`core_m0::verified_index`）**：`Rust-0` 永久禁止裸下标 `arr[i]` 与用户侧 `unsafe`；当 Phase 2 依据 `SH-3` 静态证明 `0 <= i < arr.len()` 时，Wall 1 不得发射裸 `arr[i]` 或裸 `get_unchecked`，而必须统一降级为单一经 Wall 2 认证的受控原语调用 **`core_m0::verified_index(&arr, i, proof_witness)`**。Wall 2 逐调用点核验该原语与 `GFC1 v2` 证书中对应区间证明义务的哈希绑定，证书缺失或区间义务不匹配即失效封闭拒绝，从而在不破坏 `#![forbid(unsafe_code)]` 与零裸索引边界的前提下实现零越界检查开销。

### 2.2 禁用黑名单

| 禁用构件 | 拦截门禁与诊断码 | 架构禁用原因 |
| :--- | :--- | :--- |
| `unsafe`、裸指针、`extern "C"`、`union` | `rustc -F unsafe_code` + `E-W2-UNSAFE-FORBIDDEN` | 破坏内存安全公理；外部 FFI 必须隔离于 Zone C |
| 自定义 `macro_rules!` 与过程宏 | `E-W2-MACRO-FORBIDDEN` | 破坏源码级最小 TCB 审计边界 |
| 显式生命周期 `'a` 与 `for<'a>` | `E-W2-LIFETIME-FORBIDDEN` | 阻断 `PersistedCps` 跨机持久化序列化 |
| `dyn Trait` 与虚表动态分发 | `E-W2-DYN-TRAIT-FORBIDDEN` | 破坏静态调用图闭包与 16 KiB 静态栈界可判定性 |
| `HashMap`、`HashSet`、`RandomState` | `E-COL-NONDETERMINISTIC` | 破坏分布式共识与 DST 按位重放 |
| `async`/`await`、`Future`、`Pin` | `E-W2-ASYNC-FORBIDDEN` | 引发函数染色与不可序列化状态机 |
| 裸索引 `arr[i]` 与 `unwrap`/`expect`/`panic!` | `E-W2-INDEXING-FORBIDDEN` / `E-W2-PANIC-CALL-FORBIDDEN` | 破坏全函数语义与线性令牌消费证明（已证索引须经 `core_m0::verified_index`） |
| `core_m0` 堆分配、`while`/`loop` 无界循环与函数/方法递归环 | `E-W2-HEAP-ALLOC` / `E-W2-UNBOUNDED-LOOP` / `E-W2-CALL-CYCLE` | 破坏零分配、全函数停机性与 16 KiB 静态栈上界 |

## 3. 剪除 Rust 复杂性后的底层补偿机制与十项工程权衡

### 3.1 六项核心底层补偿机制

| 编号 | 剪除特性 | Gift 底层补偿机制 |
| :---: | :--- | :--- |
| 1 | `'a` 生命周期与可变别名 | **Perceus `refcount == 1` 就地复用**（`Gift57` 机械证明）+ `core_m0` 双缓冲稀疏 `clone_from` |
| 2 | `HashMap` 与 `core_m0` 堆分配 | **`DetIndexMap` SoA 零分配集合**（紧凑布局、可失败 `try_insert`） |
| 3 | `&'a [T]` 结构体字段 | **`SliceRef { base_id, offset, len }`** + 大载荷 `CasRef` 内容寻址溢出 |
| 4 | `async`/`await` 协程 | **无染色 `PersistedCps<S>` 显式状态机** + Tokio / Embassy / DST 三后端桥 |
| 5 | `unsafe` 与直接 FFI | **Zone C 自动隔离防火墙**（`Untrusted<T>` + `catch_unwind` + `QuarantineGuard`） |
| 6 | 异常展开与裸 `panic!` | **四路恢复代数**（`Ok ⊑ Fail ⊑ Cancel ⊑ Halt` + 5 级幂等格 + 恢复律 R1–R8） |

### 3.2 十项诚实工程权衡

1. 共享对象（`refcount > 1`）下 Perceus 退化为深拷贝（配 `W-MEM-COW-QUADRATIC` 诊断）；
2. 无 `dyn Trait` 带来一定单态化体积开销，运行时插件需经 `gift-vm` 沙箱；
3. `core_m0` 需在编译期预估固定容量 `const N: usize`；
4. 复杂图算法须改写为显式有界工作栈或索引式 `Arena<T>`；
5. 无用户自定义宏，仅支持编译器内置非宏推导；
6. 异步 Rust 生态须经 Zone C 非泛型宿主门面桥接；
7. 未被 SMT 与 `core_m0::verified_index` 擦除的紧凑循环保留受检访问/算术分支开销；
8. 有序确定性集合查找复杂度为 $O(\log N)$ 而非均摊 $O(1)$；
9. `-O0` 保守静态栈分析存在一定误拒余量；
10. 底层硬件控制、SIMD 与驱动集中下沉至 Zone C。

## 4. 8 层编译栈信息损耗审计与硬件底层边界

损耗分类：`[P]` 偶然性能损耗、`[D]` 主动确定性/可验证性权衡、`[H]` 物理/安全隔离边界。

| 层级跃迁 | 被遮蔽或耗散的机制 | 类别 | 架构补偿与防护手段 |
| :--- | :--- | :---: | :--- |
| L0 意图 → L1 CIR | 无界递归、隐式挂钟、回溯正则 | `[D]/[H]` | `M0-ANF`、显式 `StepClock`、`StaticDfa` |
| L1 CIR → L2 `Rust-0` | SMT 证明、效应行、完整 Rust 特性 | `[D]+[P]` | Perceus 就地复用、`core_m0::verified_index`、Wall 2 侧车 `GFC1` 证书 |
| L2 `Rust-0` → L3 Rust MIR | 跨函数精化边界、非 `repr(C)` 布局 | `[P]/[D]` | `-C panic=abort`、`#[repr(C)]`、边界断言 |
| L3 MIR → L4 LLVM IR | 细粒度别名语义、恒定时间安全语义 | `[P]/[H]` | `lto=fat`、`BINSEC/Rel` + `cargo-checkct` |
| L4 LLVM IR → L5 ISA | 虚拟 SSA 寄存器、目标 SIMD | `[P]` | `-C target-cpu` / CPUID 多版本分发、`core::arch` |
| L5 ISA → L6 微架构 | 乱序端口、分支预测、缓存行伪共享、dTLB | `[P]/[H]` | SoA、`#[repr(align(64))]`、PGO/BOLT |
| L6 微架构 → L7 物理介质 | NUMA 距离、热节流、SEU 位翻转、侧信道 | `[P]/[H]` | NUMA 亲和、`CRC32C`+`BLAKE3`、HSM/TEE |

**原生 Rust 亦无法直接控制的六类底层硬件机制**：(1) 物理寄存器钉扎与强制尾调用 `musttail`；(2) 显式 SIMD 发射端口交错与软件流水线；(3) 硬件预取、非临时存储与 NUMA 拓扑控制；(4) 指令缓存布局与强制无分支密码学语义；(5) ARM64 `+lse` 与 x86 `PREFETCHW` 弱内存序微架构细节；(6) 特权指令、裸中断服务程序（ISR）与 MMIO/DMA 同步栅栏。

## 5. Zone C 原生边界准入矩阵与三层分工（90% / 9% / 1%）

- **三层代码分工**：核心业务与编排层（**~90%**，Zone A/B 纯 Gift，零 `unsafe`）+ 宿主与协议适配层（**~9%**，Zone C 安全原生 Rust `app_host`）+ 底层硬件与异构核层（**~1%**，Zone C 受审 `unsafe`/`core::arch`/Zig/C/ASM/CUDA，锁定哈希）。
- **六项合法准入触发条件（M1–M6）**：M1 生态重力与零 FFI 税（`sqlx`/`hyper`/`rustls` 等）；M2 异步 I/O 与 OS 宿主；M3 火焰图确认 CPU `>= 70%` 的极致计算热核；M4 硬实时/DMA/HSM/TEE；M5 合规认证遗留 C/C++ 库；M6 GPU/FPGA 异构计算。
- **五类合法用途**：外部协议适配器、宿主调度与优雅停机驱动、受控密码学/计算核、物理设备与 TEE 桥接、三阶 `UnsafeCap` 封装存量库。
- **零污染防火墙**：`core_m0`/`dist_m2` 依赖图严禁引入 `tokio`/`sqlx`/`libc` 等宿主依赖；所有跨边界入口强制执行 `catch_unwind` 恐慌围堵、`Untrusted<T>` 入口污点标记、`within` 有界超时与 `FuelBudget` 燃料配额（`Gift57` 机械证明）。
- **L4–L8 后验证补丁**：L4 启用 `-C overflow-checks=on -C lto=fat` 与三路交叉编译（LLVM / Cranelift / `gift-vm`）；L5 接入 `BINSEC/Rel` / `cargo-checkct` 恒定时间审计；L6 施加缓存行对齐与 PGO/BOLT；L7/L8 以 `CRC32C`+`BLAKE3` 帧校验、SLSA 供应链证明与 HSM/TEE `SecretSink` 闭合端到端信任链。

## 6. 独立 Wall 2 验证器（`crates/gift-verifier/`）

Wall 2 验证器作为全仓唯一独立最小 TCB，严格限定在 `crates/gift-verifier/` 及其 `{syn, sha2}` 三个核心依赖内，对最终 `.rs` 与 `GFC1 v2` 证书执行四道失效封闭门禁：

1. **AST 白名单、循环有界性与零堆分配审计**：拒绝全部 §2.2 黑名单语法，**显式拦截所有 `while` 与 `loop` 无界循环语句**（`E-W2-UNBOUNDED-LOOP`，仅允许静态有界 `for`）；`core_m0` 启用 `strict_core_m0()` 拦截一切堆分配路径（`E-W2-HEAP-ALLOC`），并核验所有 `core_m0::verified_index` 调用均具合法 `GFC1 v2` 区间证明绑定。
2. **全调用图无环性校验（含方法递归）**：静态调用图必须同时覆盖自由函数、`impl` 固有方法及关联函数调用边，严格检验调用图为有向无环图，阻断一切直接递归、间接互递归与方法递归环（`E-W2-CALL-CYCLE` / `E-W2-RECURSION`）。
3. **保守静态栈界动态规划（含 `const N` 与外部类型计账）**：按 `-O0` 最坏路径累加栈帧，强制总栈深 `<= target.thread_stack_bytes / 4（由 `gift.toml [limits.core_m0]` 配置，嵌入式 64 KiB 目标默认 16 KiB）`（`E-MEM-STACK-OVERFLOW` / `E-W2-STACK-OVERFLOW`）。栈帧估算**强制纳入两类硬性计账**：
   - **`const N` 常量泛型展开计账**：对定长数组 `[T; N]` 及 `BoundedVec<T, N>`、`DetIndexMap<K, V, N>`、`BoundedSet<T, N>`、`BoundedStr<N>` 必须解析具体单态化常量 `N` 并按饱和乘法累加字节占用；未解析或溢出 `usize` 的常量表达式一律失效封闭拒绝；
   - **外部与导入类型计账**：禁止将外部或未定义在本模块的类型默认计为 0 字节；所有允许出现在栈帧中的外部类型必须命中经验证的已知布局表（或给出保守上界），未知外部类型一律失效封闭拒绝。
4. **`GFC1 v2` 双哈希与三原语证明核校验**：验证 144 字节证书头的 SHA-256 + BLAKE3 双哈希绑定、证据格无 `decide("reason")` 传递空洞证明规避，以及底层三原语证明步骤。

## 知识图谱关联边

- `[depends_on]` $\to$ [SPEC-00 语言宪法与冻结数值总账](./00_CONSTITUTION_AND_NUMBERS.md)
- `[depends_on]` $\to$ [SPEC-M4 静态语义、两相证明与安全规范](./M4_SEMANTICS_TYPES_PROOFS.md)
- `[realizes]` $\to$ [ADR-065 v2.7 全域收敛与 Zone C 边界](../adr/ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md)
- `[references]` $\to$ [架构标准](../architecture/ARCHITECTURE_STANDARD.md)
