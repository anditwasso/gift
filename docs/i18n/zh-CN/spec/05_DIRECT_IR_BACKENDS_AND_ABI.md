> **语言**: [English](../../../../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md) | **简体中文**
> *注：本文为英文规范性原件的非规范性简体中文参考译本；如有语义歧义，一律以英文规范性原件为准。*

# 05 · 零 rustc Direct-IR 后端矩阵、语义红线与底层运行时

| 元数据项 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-CLEAN-SPEC-05` |
| **规范版本** | `Gift Core v1.0`（Clean Spec v1.0 SSOT） |
| **规范状态** | `Normative` |
| **适用范围** | 3 轴正交 Direct-IR 后端矩阵、语义等价红线 `R-01`..`R-04`、寄存器分配分层边界、`G_CT` 恒定时间向下闭包、目标硬件加固策略、Polyglot Bindgen 与 4 级 Anti-NIH 轮子隔离架构 |
| **规范用语** | 本文档中的 `MUST`、`MUST NOT`、`SHALL`、`SHOULD`、`MAY` 按 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 解释 |

## 1. 零 `rustc` 主路径原则与 `Rust-0` 降级定位

1. **零 `rustc` 主编译路径**：Gift Core v1.0 编译器 `MUST` 直接从 `GPQ-SSA` / MemIR 降级至目标后端 IR 或机器码，主编译、优化、链接与验证路径 `MUST NOT` 依赖 `rustc` 或 `cargo`。
2. **`Rust-0` 降级定位**：`Rust-0` `SHALL NOT` 作为 Core 编译后端，仅降级为可选 Zone C FFI 胶水生成器（`gift bindgen --lang rust`）及显式可选弹射目标（`giftc eject` / `--target rust0`），用于桥接既有 Rust 生态库或导出可读三区 Rust 2024 源码。`Rust-0` 发射器 `MUST` 在 Release 模式下对全部三区（`Zone A`/`Zone B`/`Zone C`）执行强制静态审计（禁止仅依赖会被裁剪的 `debug_assert!`），在 Zone C 宿主胶水中插入编译期 `#[cfg(panic = "abort")] compile_error!(...)` 守卫以防外部工作区静默破坏 Panic 防火墙，对含 `Secret<T>` 函数体运算的模块失败关闭拒绝（`E-OBS-SECRET-LEAK`），并覆盖完整定宽整数算术矩阵（含 `Neg`、`DivU`、`RemU`、`Shl`、`ShrS`、`ShrU` 及 `I8..I128`/`U8..U128`）。
3. **单一语义真源与可观测性对称**：全部主路径后端 `MUST` 在 `R-01`..`R-04` 语义红线下保持可观测行为逐比特等价；所有隐式插入的检查与转换 `MUST` 经 `DebugSideTable` 精确映射回 `GFTSPAN1` 源码跨度。

## 2. 正交三轴 MECE 后端矩阵与目标硬件加固策略

编译器目标按三条正交 MECE 轴严格划分：**`ExecutionLane`（执行车道） × `TargetTriple`（ISA 与 OS 三元组） × `OutputContainer`（目标容器）**，严禁将执行引擎、目标架构、二进制容器与 Tier 2 Profile 混入单一平面枚举。

### 2.1 `ExecutionLane` 正交矩阵（6 核心车道 + 1 降级弹射 + 2 Tier 2 Profile）

| 轴 1：`ExecutionLane` | 层级与定位 | 生产 `Secret<T>`（`R-01`） | 依赖 `rustc` | 允许的 `TargetTriple` × `OutputContainer` | Wall 2 Gate 3 验真微核 |
| :--- | :--- | :---: | :---: | :--- | :--- |
| **`Gfvm1Oracle`** | Core 1（字节码 VM / `port Sim` / 差分预言机） | **仅 `port Sim`/测试允许**（生产硬禁） | `false` | `gfvm1-bytecode` × `GFVM1` | `UpqVm` + `diff_oracle` |
| **`CraneliftNative`** | Core 2（默认 Dev/Prod 工业原生车道） | **硬禁** | `false` | `{x86_64,aarch64,riscv64}-{linux-gnu,linux-musl,windows-msvc,apple-darwin}` × `{Elf64Obj, CoffObj, Macho64Obj}` | `gift-mk-mach-{x86,a64,rv64}` |
| **`DirectLlvmProd`** | Core 3（特性门控 Safe-LLVM 生产优化车道） | **硬禁** | `false` | `{x86_64,aarch64,riscv64}-*` × `{Elf64, Pe64, Macho64}`（遵守 `SL-01..SL-06`） | `gift-mk-mach-{x86,a64,rv64}` |
| **`DirectWasmDet`** | Core 4（Zone A / 浏览器 / 边缘确定性沙盒） | **硬禁** | `false` | `wasm32-{micro-client,wasip2}` × `Wasm32Det` | `gift-mk-mach-wasm` |
| **`DirectRv64Cert`** | Core 5（极简嵌入式与形式化认证车道） | **硬禁**（转 `DirectCtNative`） | `false` | `riscv64imac-unknown-none-elf` × `Elf64Exec` | `gift-mk-mach-rv64` |
| **`DirectCtNative`** | Core 6（密码学与机密计算专用车道） | **唯一合法生产车道** | `false` | `{x86_64,aarch64,riscv64}-ct` × `.text.gift_ct`（`Elf64`/`Macho64`/`Coff`） | `gift-mk-crypto-ct` + `gift-mk-mach-*`（`ct_mode=true`） |
| **`Rust0Eject`** | 降级可选（3-Zone Rust 2024 弹射与互操作） | **硬禁**（仅允许不透明句柄） | `true`（下游） | `rust2024-{single-crate,three-zone}` × `RustSource` | `gift-mk-src-za` + 全三区静态审计 |
| **`SpirvCompute`** | Tier 2 Profile（`profile-compute`） | **硬禁** | `false` | `spirv1.6-vulkan1.3` × `SpirvBinary`（及 WGSL 投影） | `gift-mk-gpu-spirv` |
| **`EmbeddedMmio`** | Tier 2 Profile（`profile-embedded`） | **硬禁** | `false` | `{thumbv7em,riscv32imac,riscv64imac}-none` × `ElfObj` | `gift-mk-mmio-svd` + `gift-mk-rtic-srp` |

### 2.2 目标容器与硬件加固不变量（`TargetHardeningPolicy`）

1. **`CraneliftNative` 工业原生契约**：`object` 容器层 `MUST` 完整覆盖 `elf`、`macho` 与 `coff`（支持 `linux-gnu`、`linux-musl`、`windows-msvc` 与 `apple-darwin`）。后端 `MUST` 启用 `enable_probestack = true`、在 AArch64 上启用 `use_bti = true` 与 `sign_return_address = true`，覆盖完整 `ClifAbiTy`（含 `ZeroSized`、`I8..I128`、`F32`/`F64`、复合结构与 `IndirectSret`），严禁使用未做边界检查或非原子的全局静态 BSS 聚合缓冲区，且 `TailCall` `MUST` 降级为真尾调用或显式拒绝。
2. **x86-64 / AArch64 硬件 CFI（CET / BTI）**：x86-64 原生发射器与 `CraneliftNative` 在所有函数入口与间接跳转目标 `MUST` 支持发射 Intel CET `endbr64`（`F3 0F 1E FA`）；AArch64 `MUST` 支持发射 ARMv8.5-A `bti c` / `bti jc`。
3. **PE64（Windows）与 Mach-O64（macOS）安全容器契约**：
   - PE64 可执行文件 `MUST` 规划只读导入表（或 `IMAGE_DLLCHARACTERISTICS_GUARD_CF` `0x4000`）与 `.pdata` 结构化异常处理表（SEH），避免可写 IAT 劫持面；
   - Mach-O64（Apple Silicon 16 KiB 页对齐）`MUST` 携带 `LC_BUILD_VERSION`、`CS_RUNTIME` 代码签名标志，并强制校验 `LC_CODE_SIGNATURE` 满足 `dataoff + datasize == bytes.len()`。
4. **RV64IM / RV64IMAC 确定性收缩**：默认基线锁定为 `RV64IMAC` 软浮点（`EF_RISCV_FLOAT_ABI_SOFT` + `SoftFloat-Det`）；当目标未声明 `Zicclsm` 时，所有无法静态证自然对齐的访存 `MUST` 降级为逐字节非对齐读写序列。
5. **Wasm-Det 内存上界与双配置分化（`WasmProfile`）**：`DirectWasmDet` `MUST` 发射显式线性内存上限（`maximum: Some(max_pages)`，严禁 `maximum: None`）、拒绝 `Secret<T>`（`E-OBS-SECRET-LEAK`）、锁定 Wasm 2.0 `trunc_sat` 与规范 Quiet NaN、禁用原子 `0xFE` 与松弛 SIMD，并将体积约束显式拆分为 `WasmProfile::MicroClient { max_bytes: 16_384, max_pages }`（`< 16 KiB` 微客户端预算）与 `WasmProfile::StandardApp { max_pages }`（通用受界应用）。
6. **SPIR-V 1.6 计算着色器加固**：`SpirvCompute` 发射器 `MUST` 失败关闭拒绝 `Secret<T>`、动态堆分配与函数递归，并在所有分支/循环控制流汇合点发射结构化合并指令（`OpSelectionMerge` `247` / `OpLoopMerge` `246`），确保通过 `gift-mk-gpu-spirv` 结构化 CFG 与屏障一致性审计。

### 2.3 `DirectLlvmProd` 的 6 条 Safe-LLVM 硬契约（`SL-01`..`SL-06`）

1. **`SL-01`（零 `undef`/`poison` 传播）**：所有局部变量、填充字节与控制流汇合值 `MUST` 显式零初始化或经 `freeze` 固化；未经静态证明无溢出时 `MUST NOT` 附加 `nsw`/`nuw`/`exact`。
2. **`SL-02`（严格所有权别名）**：禁用激进 C/C++ TBAA 重排；`noalias` 仅标注于经 MVS-2A 静态证明独占的指针参数。
3. **`SL-03`（确定性浮点与数学库锁定）**：禁用 `fast`/`nnan`/`ninf`/`nsz`/`arcp`/`contract`/`afn`/`reassoc`；禁止隐式 FMA 融合；超越函数统一路由至 `gift-libm`。
4. **`SL-04`（前向进展与屏障保活）**：禁止依赖 `mustprogress` 静默删除轮询循环；`OpaqueBarrier` 降级为不可被 LICM/GVN/DSE 移除的受保护语义屏障。
5. **`SL-05`（零 UB 算术与移位前置守卫）**：进入 LLVM IR 前完成 `/` `%` `-x` 移位与浮点转整数全路径守卫（见 `R-03`）。
6. **`SL-06`（机密数据隔离与清零防消除）**：管线入口硬拒一切用户态 `Secret<T>` 域；非 `Secret<T>` 显式擦除及运行时 `SecretArena` 裸页回收 `MUST` 降级为 `llvm.memset.p0(..., isvolatile = true)` 紧跟 `OpaqueMemoryBarrier()`，严禁仅依赖可能被 LTO 内联消除的 `explicit_bzero`。

## 3. 语义等价性硬禁行红线（`R-01`..`R-04` 唯一权威编号）

以下 `R-01`..`R-04` 为全仓库唯一权威编号；编译器代码与架构文档 `MUST NOT` 将 `R-01`..`R-03` 重新绑定为 `{OverflowPolicy, NaN, TrapCode}` 或遗漏 `R-04`。

### 3.1 `R-01`：密码学机密类型（`Secret<T>`）路由红线与 `G_CT` 向下闭包（`G-CT-1`..`G-CT-7`）

- **永久硬禁**：`Secret<T>` 及任何含 `Secret<T>` 的复合类型、切片或闭包环境，`MUST NOT` 进入 `CraneliftNative`（含 `TPDE`）、`DirectLlvmProd`、`DirectWasmDet`（含 AOT/JIT 全部模式）、`SpirvCompute`、`Rust0Eject` 或生产环境 `Gfvm1Oracle`（违者报 `E-OBS-SECRET-LEAK`）。仅 `DirectCtNative` 允许生产执行 `Secret<T>`；`Gfvm1Oracle` 仅在非生产 `port Sim`/`Test` 域允许功能仿真桩。
- **跨函数向下单态化克隆与禁止向上内联**：编译器在任何后端发射前 `MUST` 对整个 `UpqModule` 计算 **`G_CT` 恒定时间向下闭包**（含跨过程 `secret_param_mask` 传播）：
  1. 凡签名含 `Secret<T>` 或体内调用 `.expose_scoped` 的函数自动标记为 CT 污点单元，强制落入独立 `.text.gift_ct` 节；
  2. 若纯辅助函数 `h` 同时被非 CT 调用方 `f` 与 CT 调用方 `g` 调用，编译器 `MUST` 保留 `.text` 中的 `h` 并向下单态化克隆 `h$ct` 落入 `.text.gift_ct` 接受 `Wall 2C v2` 审计；
  3. 严禁将 `.text.gift_ct` 中的任何 CT 单元向上内联进非 CT 调用方（`E-OBS-SECRET-LEAK`）。

| 规则 | 侧信道类别 | `.text.gift_ct` 禁止操作 | 强制安全降级 |
| :--- | :--- | :--- | :--- |
| **`G-CT-1`** | 控制流时序 | 秘密污点 `Branch` / `Switch` / `JumpTable` | 无分支 `CtSelect`（`cmov`/`csel` 或带 `OpaqueBarrier` 的位掩码选择） |
| **`G-CT-2`** | 缓存与访存 | 秘密索引 `Load` **与 `Store`**；未跟踪的栈溢出槽污点洗白 | 常量地址线性扫描 + `CtSelect`；寄存器与栈槽联合 CFG 污点不动点 |
| **`G-CT-3`** | ALU / FPU 延迟 | 秘密参与 `Div`/`Rem`、一切浮点运算（`fdiv`/`fsqrt`/次正规数）或变周期 `Mul`/`Shift` | Barrett/Montgomery 恒定时间归约；`.text.gift_ct` 禁浮点 |
| **`G-CT-4`** | 间接分发 | `.text.gift_ct` 内不透明 `CallIndirect` / `port` / 函数指针调用（`E-CT-INDIRECT-CALL`） | 静态 `DirectCall` 至向下克隆的 `callee$ct` |
| **`G-CT-5`** | 陷阱/异常预言机 | 秘密依赖的溢出陷阱（如 `0 - i64::MIN`）、除零或越界陷阱 | 静态证明零陷阱的全函数无分支位运算 |
| **`G-CT-6`** | 调用图与内联 | CT 单元向上内联至非 CT 调用方，或秘密依赖深度的递归调用 | 硬 `#[inline(never)]` 节边界 `.text.gift_ct`；仅允许静态定界循环 |
| **`G-CT-7`** | 微架构残留 | 未清零秘密寄存器与栈溢出槽即返回 | 返回前执行不可消除 `memset` + `OpaqueMemoryBarrier()` 尾声清零 |

### 3.2 `R-02`：非对齐访存、软浮点与确定性数学库红线

- `DirectRv64Cert` / `RV64IMAC` 未声明 `Zicclsm` 时，所有无法静态证自然对齐的访存 `MUST` 降级为逐字节非对齐读写序列；无 FPU 目标强制走 `SoftFloat-Det`。
- 全部主路径后端统一链接基于 [CORE-MATH](https://gitlab.inria.fr/core-math/core-math)（MIT，$\le 0.5\text{ ULP}$）的 `gift-libm`，并严格遵循 [IEEE 754-2019](https://standards.ieee.org/standard/754-2019.html) 确定性子集（`roundTiesToEven`、仅在可观测位边界 `to_bits`/`is_sign_negative`/`is_sign_positive`/`signum`/`copysign`/`total_cmp`/`Display`/`Debug`/`GFABI1`/`GFCBOR1` 规范化 Quiet NaN 为 `0x7FC0_0000`/`0x7FF8_0000_0000_0000` 而不污染热循环、`min`/`max` 统一 IEEE `minimum`/`maximum`、禁用隐式 FMA 与 FTZ/DAZ，并在 Zone C FFI 边界保存/恢复 `MXCSR`/`FPCR`）。

### 3.3 `R-03`：零 UB 算术、溢出陷阱策略与截断转换红线

- 全部后端 `MUST` 将 `OverflowPolicy::TrapOnOverflow` 贯彻到底（如 `CraneliftNative` 降级为 `sadd_overflow`/`ssub_overflow`/`smul_overflow` + `trapnz`，`DirectWasmDet` 与直接原生发射器发射显式溢出守卫），仅当存在 Wall 2 验真的 `VerifiedRange` 证书证明区间无溢出时方可擦除检查；严禁在无证明前提下静默回绕。
- 裸 `/`、`%`、`-x`、移位及越界切片全路径守卫，统一触发 `ArithFault (0x0010..0x0015)` 确定性陷阱（跨越 `GFABI1` 统一映射为 `Outcome4::HALT`），零硬件分歧；128-bit 双字移位 `MUST` 对 `k == 0` 与 `k == 64` 显式守卫。
- `DirectWasmDet` 锁死 Wasm 2.0 `trunc_sat` 指令族；全部后端浮点饱和转整数保持 `NaN -> 0` 逐比特等价。

### 3.4 `R-04`：`Outcome4`、ZST、`DetRng` 与 `OpaqueBarrier` 红线

1. **`Outcome4` 24B 显式 `OutPtr` + `ZERO-PAD-INVARIANT`**：`Outcome4` 固定 24B（`align = 8`），所有返回 `Outcome4` 的跨 `GFABI1` 及可失败边界函数统一经调用方显式 `OutPtr` 写回；全部后端对跨 `GFABI1` 或可按字节观测的结构体/枚举填充字节强制显式清零 `0x00`。
2. **ZST 内部擦除 + `GFABI1` 1B 哨兵（含导出结构体内部字段）**：仅限内部 Gift ABI 路径在后端代码生成前擦除 `ZstImmortal` 物理槽位（`ZstLinear` 遵循晚期擦除）；凡跨越 `GFABI1` 边界（含独立参/返及 **`GFABI1` 导出结构体内部 ZST 字段**）均 `MUST` 与 `07` §3.3.3 保持一致，实体化为 1B 哨兵 `0x00`（`size=1, align=1` 并纳入 `ZERO-PAD-INVARIANT` 清零区间）并绑定唯一静态只读 no-op `VWT`，严禁将结构体内部 ZST 字段折叠为 0 字节；裸 `ZstLinear` 永久禁止跨 `GFABI1`（`E-ABI-LINEAR-ZST-FORBIDDEN`）。
3. **`DetRng` 全局唯一 `ChaCha12`**：全部后端与运行时 `port DetRng` 唯一锁定 12 轮 `ChaCha12`，严禁替换为 OS `rand()` 或硬件随机指令。
4. **全端 `OpaqueBarrier` 规约**：全部后端提供统一的 `OpaqueBarrier(val)` 与 `OpaqueMemoryBarrier()`，阻止跨屏障常量传播、CSE、DSE 与重排。

## 4. 寄存器分配分层边界（Chordal LexBFS-PEO vs George-Appel IRC vs `regalloc2`）

编译器后端寄存器分配严格按执行车道分层，消除跨架构硬编码与调用破坏漏洞：

| 目标车道与架构 | 分配器引擎与回退策略 | `RegClass::Gpr` Callee-Saved | `RegClass::Gpr` Caller-Saved（非参数） | `RegClass::FpSimd` 寄存器组 | 跨调用存活约束（`live_across_call`） |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`CraneliftNative`** | 工业级 **`regalloc2`** | 目标 ABI 原生 | 目标 ABI 原生 | 目标 ABI 原生 | 原生 ABI 破坏掩码 |
| **`DirectCtNative` / `DirectRv64Cert`（x86-64 SysV）** | **Chordal LexBFS-PEO**（$\chi \le K$）→ **George-Appel IRC**（含溢出重写迭代） | `rbx, r12..r15`（5） | `r10, r11`（2）+ 暂存 `r8, r9` | `xmm0..xmm15` | `live_across_call` 强制限定为 `callee_saved` |
| **`DirectCtNative`（AArch64 AAPCS64）** | **Chordal LexBFS-PEO** → **George-Appel IRC** | `x19..x28`（10） | `x9..x15`（7） | `v8..v15`（callee），`v0..v7, v16..v31` | `live_across_call` 强制限定为 `x19..x28` / `v8..v15` |
| **`DirectCtNative` / `DirectRv64Cert`（RV64 LP64）** | **Chordal LexBFS-PEO** → **George-Appel IRC** | `s0..s11`（12） | `t0..t6`（7） | 无（`SoftFloat-Det`）/ `fs0..fs11` | `live_across_call` 强制限定为 `s0..s11` |

- **ISA 参数化铁律**：`crates/gift-codegen/src/regalloc.rs` 仅作为 `TargetRegFile` 参数化门面委派至 `ssa_graph_color.rs`（Chordal LexBFS-PEO + George-Appel IRC），严禁将 x86-64 寄存器编号数组复用于 AArch64 或 RV64。
- **寄存器类与调用破坏不变量**：`Location::Reg { class: RegClass, hw_id: u8 }` 强制区分 `Gpr` 与 `FpSimd`；干扰图构建阶段 `MUST` 记录所有跨越 `Call`/`CallIndirect` 存活的 SSA 节点集合 `live_across_call`，在着色与选择阶段禁止为其分配任何 Caller-Saved 寄存器；当图不可 $K$-着色时，IRC `MUST` 迭代执行溢出重写直至收敛。

## 5. Polyglot Bindgen 矩阵与 `Secret<T>` 双向传递失败关闭红线

### 5.1 规范绑定目标矩阵

| 目标（`giftc bindgen --lang`） | 实现模块 | 输出容器 / ABI | 基础类型覆盖 | `Secret<T>` 双向与传递闭包策略 | `Outcome4<T>` 投影 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`rust`** | `rust_bindgen.rs` | `GFABI1` `#[repr(C)]` | 全量定宽类型（`Unit`, `Bool`, `I8..I128`, `U8..U128`, `F32`/`F64`, `Str`, `Slice`/`Array` 等） | 失败关闭拦截导出参数与返回值中的直接及传递 `Secret<T>`（`E-ABI-SECRET-EXPORT`）；不透明句柄禁 `Copy`/`Clone`/`Debug`/`Eq`/`Hash`（`E-SEC-FORBIDDEN-IMPL`）并强制 `Drop` 不可消除清零 | `Result<T, Outcome4Abi>`（24B） |
| **`ts`** | `polyglot_bindgen.rs` | 只读 `.d.ts` | 全量定宽映射（`number`/`bigint`/`string`/`Uint8Array`） | 失败关闭拦截直接/传递 `Secret<T>` 参数与返回值；密文字段脱敏并禁用 `toJSON(): never` | `Outcome4<T, Outcome4Error>` |
| **`python`** | `polyglot_bindgen.rs` | Python 3.11+ `.py` | 全量定宽映射（`int`/`float`/`str`/`bytes`） | 失败关闭拦截直接/传递 `Secret<T>` 参数与返回值；密文字段访问抛出 `PermissionError` | `Outcome4[T, Outcome4Error]` |
| **`wit`** | `polyglot_bindgen.rs` | Component Model `.wit` | 全量定宽映射（`s8..u64`, `f32`/`f64`, `tuple<u64,u64>`） | 失败关闭拦截直接/传递 `Secret<T>` 参数与返回值；不透明 `resource secret-handle` | 按函数签名保留泛型 `result<T, outcome4-err>`（严禁擦除为 `list<u8>`） |
| **`c`** *(规划中)* | 未实现（延迟） | `GFABI1` C11 `.h` | `stdint.h` + `_Static_assert` | 文档与注释 `MUST NOT` 在实现前宣称支持 C `.h` 或 Swift 绑定 | `gift_outcome4_t`（24B） |

### 5.2 `Secret<T>` 双向传递闭包校验不变量

所有跨语言绑定生成器在输出前 `MUST` 在 `UpqModule` 类型图上执行环安全的传递闭包不动点计算（`compute_transitive_secret_types`）：凡 `is_secret == true` 或直接/间接包含密文字段/变体的复合类型均纳入 `secret_ids`。任何导出函数只要其**任一参数类型（`param_types`）或返回值类型（`ret_type`）**命中 `secret_ids`，均 `MUST` 失败关闭拒绝（`E-ABI-SECRET-EXPORT`），杜绝单向仅检返回值或浅层结构包装绕过。

## 6. 4 级 Anti-NIH 轮子隔离宪法（+ 非生产测试层）与基础胶水红线

全仓库及弹射产物统一采用以下 **4 级生产隔离 + 1 级非生产测试层** 分类，严禁两套并行层级编号，且所有第三方依赖 `MUST` 为 100% 商用免费开源许可（MIT / Apache-2.0 / Unicode-3.0，违者报 `E-LIC-FORBIDDEN`）并默认启用 `default-features = false`。

| 规范层级 | 适用域与信任边界 | 外部依赖上限 | `unsafe` 隔离策略 | `default-features` | 代表性受审轮子 |
| :--- | :--- | :---: | :---: | :---: | :--- |
| **`Tier0ZeroDep`** | **Wall 2 TCB**（`gift-tcb-core`、12 微核、`gift-verdict-mux`、`gift-verifier`）**+ 弹射 Zone A（`core_domain`）与 Zone B（`app_workflow`）** | **严格 `0`** | `#![forbid(unsafe_code)]`（`#![no_std]` 库） | 不适用（`0` 依赖） | 无（物理气隙零依赖岛） |
| **`Tier1AuditedPrimitive`** | **Zone C 纯密码学/内存/系统底层原语**与受审隔离桥接 crate | 仅限受审 `#![no_std]` / 极简原语 | 除受审秘密内存与 FFI 隔离桥外全员 `#![forbid(unsafe_code)]` | **`false`**（仅显式特性） | `blake3`, `subtle`, `zeroize`, `hmac`, `sha2`, `getrandom`, `crc32fast`, `compiler-builtins`, `allocator-api2`, [CORE-MATH](https://gitlab.inria.fr/core-math/core-math) |
| **`Tier2CompilerTooling`** | **Wall 1 编译器、后端、IR、LSP、CLI 与运维工具**（特性门控，保留 `--no-default-features` 自举退路） | 受审工业编译轮子；**严禁流入 Wall 2 及弹射 Zone A/B/C** | Gift 一方代码 `#![forbid(unsafe_code)]` | **`false`**（仅显式特性） | `cranelift-{codegen,frontend,module,object}`, `target-lexicon`, `object`, `wasm-encoder`, `wasmparser`, `egg`, `logos`, `rowan`, `salsa`, `lsp-server`, `lsp-types`, `serde`, `serde_json`, `toml`, `clap`, `miette`, `pubgrub`, [`gimli`](https://github.com/gimli-rs/gimli), [LLVM `lld`](https://lld.llvm.org/) / [`wild`](https://github.com/wild-linker/wild), [`musl`](https://musl.libc.org/about.html) |
| **`Tier3ZoneCRuntime`** | **弹射 Zone C（`host_runtime`）与 `gift-runtime` 宿主适配器** | 按静态 `EffectRow` 与类型信息精确裁剪；**严禁流入 Wall 2、Zone A、Zone B** | Gift 胶水 `#![forbid(unsafe_code)]`；受 Zone C 防火墙包裹 | **`false`**（仅显式特性） | `tokio`, `reqwest`, `tonic`, `sqlx`, `rustls`, `jsonwebtoken`, `ciborium`, `rust_decimal`, `jiff`, `cap-std`, `httparse`, `signal-hook` |
| **`Tier4DevTestOnly`** *(非生产)* | 仅限 `[dev-dependencies]`（属性测试、模糊测试、差分与 CT 基准） | **严禁进入任何生产 `[dependencies]`**；仅在显式声明 `Test` 效应时注入 | 不适用（仅测试） | 显式声明 | `proptest`, `dudect-bencher` |

- **类型驱动裁剪与胶水总量红线**：Zone C 轮子规划 `MUST` 基于 `IrTypeInfo`（如 `is_secret`、精确 `Decimal` 类型）与声明的 `EffectRow` 进行，严禁使用类型名子串启发式（如 `contains("secret")` 或 `contains("ledger")`）。基础设施胶水源码总计严格 **`< 3,000 LOC`**；同一源码的完整调试版与 `--strip-debug` 版的 `.text` 与 `.rodata` 段 SHA-256 摘要 `MUST` 100% 逐字节全等。

## 7. OS 生存语义与底层运行时契约

1. **显式可失败分配（`TryAlloc` / `allocator-api2`）**：所有堆分配入口暴露显式错误返回，`MUST NOT` 默认 `abort()` 崩溃。
2. **栈溢出防护（`sigaltstack` + Guard Page）**：每线程栈底映射至少 1 页不可读写 Guard Page，并注册独立 `sigaltstack`（建议 $\ge 64\text{ KiB}$）；捕获栈溢出后仅用异步信号安全原语结合 `.gift_causal_unwind` 输出诊断并退出；Zone A 静态栈帧超 16 KiB 报 `E-MEM-STACK-OVERFLOW`。
3. **`SIGTERM` 信号协调线程、`ACTIVE_CT_LEASES` 静默屏障与先零化无损退出**：物理隔离业务环 **`Ring_Biz`** 与日志持久化环 **`Ring_Wal`**。进程启动时在派生任何工作线程前，主线程 `MUST` 调用 `pthread_sigmask(SIG_BLOCK, ...)` 屏蔽 `SIGTERM`/`SIGINT`（由子线程继承），并由专用非阻塞信号协调线程（`signalfd` / `kqueue EVFILT_SIGNAL` / `sigwait`）接收 `SIGTERM`，立即停止 `Ring_Biz` 新请求并取消可取消业务任务，**严禁中断位于 `NoCancelRegion` 内的 `Ring_Wal` 刷盘**；在全局静态固定槽池 **`SECRET_ARENA_REGISTRY`**（运行期池化复用、**严禁运行期 `munmap`**）上先等待 **`ACTIVE_CT_LEASES == 0` 静默屏障**（防止清零运行中的 CT 线程明文），再逐字节不可消除写零 + `OpaqueMemoryBarrier()` + `munlock` 后调用 `_exit(0)`（`SecretArena` 永久免疫 `LEAK_ON_EXIT`）。在 `SIGSEGV`/`SIGBUS` 紧急 `sigaltstack` 处理器内仅执行纯 async-signal-safe 写零 + `OpaqueMemoryBarrier()` + `_exit`（不调用非 AS-safe 的 `munlock`）。
4. **机密内存 OS 防护**：运行时为 `Secret<T>` 分配独立页对齐 `SecretArena`（默认 64 KiB，登记入 `SECRET_ARENA_REGISTRY`），施加 `MADV_DONTDUMP`、`MADV_WIPEONFORK`（macOS/BSD 用 `minherit(..., INHERIT_ZERO)` 防 `fork()` 继承明文）、`mlock` 与防消除 `zeroize`；若 `mlock` 返回 `ENOMEM`/`EPERM`，生产严格模式 Fail-Closed，非严格开发模式输出结构化审计告警。

## 8. Tier 2 垂直后端挂载点（Profile 隔离）

以下后端挂载点严格归属 Tier 2 Profile，`MUST NOT` 污染 Tier 0 Core：
1. **`profile-compute`（VLA-SIMD / GPU SPIR-V & WGSL）**：面向 ARM SVE/RVV 的向量宽度无关降级，以及基于 `naga` / 零依赖 `crates/gift-codegen/src/spirv_emit.rs` 的 SPIR-V 1.6 / WGSL GPU 计算核降级（无动态堆分配、无递归、强制结构化 CFG 合并、禁传 `Secret<T>`）。
2. **`profile-embedded`（`port Mmio` + [`RTIC`](https://rtic.rs/)/SRP）**：类型化内存映射 I/O 端口（精确位宽、不可合并、硬件屏障保护）与基于堆栈资源协议（SRP）的单栈静态优先级抢占调度。

## 9. `v0.2.0` 实装优化管线、多目标发射器与差分验证矩阵

下表记录当前仓库中端优化、后端代码生成与差分验真的模块映射；当前命令和构建目标见[工具链参考](../docs/reference/TOOLCHAIN.md)，已接通的差分及证书范围见[信任边界](../TRUST_BOUNDARY.md)。

### 9.1 `gift-ir` GPQ-SSA 中端优化与表示合成管线（8 模块）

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

### 9.2 `gift-codegen` 0-`rustc` 多目标代码生成、分配与绑定矩阵

| 实装模块 | 目标平台 / 算法与契约 |
| :--- | :--- |
| `crates/gift-codegen/src/cranelift_backend.rs` | **`CraneliftNative`**：Cranelift CLIF + `regalloc2` + `object` 多目标原生对象发射 |
| `crates/gift-codegen/src/regalloc.rs` + `ssa_graph_color.rs` | **ISA 参数化 `TargetRegFile` 门面 + Chordal LexBFS-PEO / George-Appel IRC**：按目标寄存器文件与 `RegClass` 分配，强制 `live_across_call` 走 Callee-Saved |
| `crates/gift-codegen/src/ct_closure.rs` | **`G_CT` 恒定时间向下闭包**：执行 `G-CT-1..G-CT-7` 侧信道静态审计与双调用方 `callee$ct` 单态化克隆 |
| `crates/gift-codegen/src/simd_native.rs` | **x86 AVX2 / AArch64 NEON**：x86-64 SSE2 与 2B/3B VEX 编码 256-bit AVX2 + AArch64 NEON 128-bit 原生机器码发射及 `SlpPack` 直接降级桥 |
| `crates/gift-codegen/src/persisted_cps_emit.rs` | **`GFCPS1` + Axiom A2**：零堆 `#![no_std]` `PersistedCps` 可恢复状态机发射器，`b"GFCPS1\0\0"` 魔数 + 纪元标签 + IEEE CRC-32 + Axiom A2 跨纪元迁移透镜 |
| `crates/gift-codegen/src/x86_64.rs` + `elf64.rs` + `pe64.rs` | **x86-64 Native（Linux ELF64 / Windows PE32+）**：SysV AMD64 / Win64 汇编器与独立 ELF64、Windows CUI PE32+（`.exe`）发射器 |
| `crates/gift-codegen/src/aarch64.rs` + `macho64.rs` | **AArch64 Native（Linux ELF64 / macOS ARM64 Mach-O64）**：ARMv8-A 32-bit 定宽指令发射器 + Linux ELF64 与 16 KiB 页对齐 Apple Silicon Mach-O64 发射器 |
| `crates/gift-codegen/src/riscv64.rs` | **RISC-V 64 Native（Linux ELF64）**：`RV64IM`/`RV64IMAC` 32-bit 定宽编码器、Linux RV64 ELF64 发射器与结构校验器 |
| `crates/gift-codegen/src/wasm_emit.rs` | **Wasm-Det（`.wasm`）**：零依赖确定性 WebAssembly 二进制模块编译器（受界线性内存、确定性 Relooper 与 `WasmProfile` 双配置） |
| `crates/gift-codegen/src/spirv_emit.rs` | **SPIR-V 1.6（`.spv`）**：零依赖确定性 SPIR-V 1.6（`0x07230203` / `0x00010600`）计算着色器编译器与结构校验器 |
| `crates/gift-codegen/src/abi_gfabi1.rs` | **`GFABI1` 布局计算器**：无重排/无 niche 布局、内部与边界 ZST 1B `0x00` 哨兵及 `ZERO-PAD-INVARIANT` 清零区间 |
| `crates/gift-codegen`（`Rust-0` 3-Zone 弹射） | **降级可选 `Rust-0` 弹射器**：输出三区 Rust 2024 源码、集成 Wall 2 `VerifiedRange` 证明擦除与全三区 Release 静态审计 |
| `crates/gift-codegen/src/rust_bindgen.rs` | **Rust 2024 `GFABI1` Bindgen**：Zone B/C `#![forbid(unsafe_code)]` 宿主互操作绑定生成与 `Secret<T>` 双向传递校验 |
| `crates/gift-codegen/src/polyglot_bindgen.rs` | **Polyglot Bindgen（TS / Python / WIT）**：确定性生成 TypeScript `.d.ts`、Python 3.11+ `.py` 与带泛型 `result<T, outcome4-err>` 的 `.wit` 接口 |

### 9.3 Wall 2 证明擦除与 3 路逐比特差分验证（2 模块）

| 实装模块 | 验证与差分契约 |
| :--- | :--- |
| `crates/gift-verify/src/range_cert.rs` | **Wall 2 `VerifiedRange` `i128` Proof Erasure**：在 `UpqFunctionArena` 上执行确定性 Fail-Closed 精确 `i128` 闭区间传播与分支守卫精化，生成可供后端安全擦除冗余溢出/越界检查的 `VerifiedRange` 证书 |
| `crates/gift-runtime/src/diff_oracle.rs` | **3-Way Bit-Exact Differential Oracle + `ddmin`**：跨未优化 `UpqVm`、优化后 `UpqVm` 与可选第三路外部原生执行车道（如 ELF64）逐比特比对 `exit_code` 与 `stdout`，并对任意分歧反例执行确定性 `ddmin` 最小化 |
