> **语言**: [English](../../../../architecture/MULTI_TARGET_CODEGEN_STANDARD.md) | **简体中文**

# Gift v0.2.0 多目标代码生成质量规范（`MULTI_TARGET_CODEGEN_STANDARD`）

- **文档编号**：`GIFT-ARCH-MULTI-TARGET-CODEGEN-STD-2026` · **版本 `v0.2.0`**
- **架构范围**：面向[当前工作区](../generated/SYSTEM_SNAPSHOT.md#workspace-topology)中三二进制工具链（`giftc`、`gift-verifier`、`gift-ops`）与四层轮子隔离体系（[`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`](../../../../architecture/ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md)）的多目标代码生成设计。[工具链配置文件](../../../../reference/TOOLCHAIN.md)定义包特性，[信任边界](../../../../../TRUST_BOUNDARY.md)定义输出产物的统一 `T0`–`T3` 保证层级，[`SECURITY_AND_THREAT_MODEL.md`](../../../../reference/SECURITY_AND_THREAT_MODEL.md) 定义 6 层运行时纵深防御栈，[`docs/domains/README.md`](../../../../domains/README.md) 在零新增全局关键字的前提下将全部十大计算行业（`D01`–`D10`）映射至上述目标。
- **规范用语**：遵循 RFC 2119 / RFC 8174（`MUST`、`MUST NOT`、`SHALL`、`SHOULD`、`MAY`）。
- **范围与诚实轴**：下文列出的每一处 crate 路径、类型名称、常量、算法及 Wall-2 独立可信计算基（TCB）微内核均锚定于当前 27-crate 活体工作区树（规划中的扩展均在行内明确标注；不虚构运行时基准数据）。

## 0. 六大目标共享的架构不变量

Gift 的全部六个编译目标均消费同一规范 SSA 中间表示——`UpqModule` 与 `UpqFunctionArena`（`crates/gift-ir/src/module.rs`、`crates/gift-ir/src/upq.rs`：定长 128-bit `UpqNode`、`101` 个操作码 `0x00..=0x64`）——并强制执行五项跨目标不变量：

1. **零 `rustc` 主路径（`crates/gift-codegen/src/lanes.rs`）**：全部六条 `BackendLane`（`CraneliftDev`、`LlvmRelease`、`WasmDet`、`Rv64Native`、`A64Native`、`SpirvGpu`）均将 `uses_rustc = false`。Rust 2024 弹出（目标 2）属于显式可选目标（`giftc build --target rust0`），绝非原生、Wasm 或 SPIR-V 构建的隐式依赖。
2. **逐比特确定性**：每一处 IR 遍、代码发射器、绑定生成器及 TCB 微内核 **MUST** 使用确定性有序集合（`BTreeMap`、`BTreeSet`、稠密 `u32` Arena），**MUST NOT** 依赖 `HashMap`、`HashSet`、`RandomState` 或挂钟时间。
3. **跨目标语义定律（`crates/gift-codegen/src/lanes.rs` 中的 `R-01..R-03`）**：
   - **R-01（`OverflowPolicy`）**：设计区分陷阱溢出、饱和运算与显式回绕。[Rust-0 证据边界](RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary)说明当前编译器在何处消费范围信息。
   - **R-02（确定性 NaN 规范化）**：可观测 IEEE-754 比特边界 **MUST** 将任意 NaN 规范化为 `CANONICAL_F64_NAN_BITS = 0x7FF8_0000_0000_0000`（`canonicalize_f64_bits`）与 `CANONICAL_F32_NAN_BITS = 0x7FC0_0000`（`canonicalize_f32_bits`）。
   - **R-03（`TrapCode`）**：规范陷阱码 `0x0010..=0x0015`（`IntOverflow = 0x0010`、`DivByZero = 0x0011`、`NullOrUninit = 0x0012`、`StackOverflow = 0x0013`、`ContractViolation = 0x0014`、`BoundsFault = 0x0015`）。
4. **独立核验（`T0`–`T3` 证明层级）**：各目标产物均配置对应的 Wall-2 微内核核验（`T2`）。当前独立 `gift-verifier` CLI 执行 Gate 1；完整 Gate 2–4 绑定与 `T3` 机械提取追踪于 [GAP-V3-01](../../../../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10)。
5. **分区与恒定时间隔离**：优化遍 **MUST NOT** 非法跨越 `ZoneTag` 边界、上浮固定/带副作用或秘密污点操作，或破坏 `.text.gift_ct` 恒定时间隔离。

## 1. 目标 1 —— 原生机器码（`x86-64` ELF64/PE64、`AArch64` ELF64/Mach-O64、`RISC-V 64` ELF64）

### 1.1 支持的目标与工作区发射模块

| 目标三元组 / 容器 | `giftc` 参数（`bin/giftc/src/main.rs`） | 发射模块（`crates/gift-codegen/src/`） | 容器 / ABI 常量 | Wall-2 TCB 门禁（`tcb/`） |
| :--- | :--- | :--- | :--- | :--- |
| **Linux x86-64 ELF64** | `--target elf64` / `linux-x86_64` | `x86_64.rs`、`elf64.rs`、`native_isa.rs` | `ELF64_TEXT_VADDR = 0x0040_1000`、`ELF64_PAGE_ALIGN = 0x1000`、SysV AMD64 ABI | `tcb/gift-mk-mach-x86`、`tcb/gift-mk-mpk-x86`、`tcb/gift-mk-crypto-ct` |
| **Windows x86-64 PE32+** | `--target pe64` / `win64` | `x86_64.rs`、`pe64.rs` | `PE64_IMAGE_BASE = 0x0000_0001_4000_0000`、`IMAGE_FILE_MACHINE_AMD64 = 0x8664`、`PE32PLUS_MAGIC = 0x020B`、Win64 ABI + `kernel32.dll` IAT（`ExitProcess`、`GetStdHandle`、`WriteFile`） | `tcb/gift-mk-mach-x86`、`tcb/gift-mk-crypto-ct` |
| **Linux AArch64 ELF64** | `--target aarch64-elf64` / `linux-aarch64` | `aarch64.rs`、`native_isa.rs` | `EM_AARCH64 = 183`、`ELF64_A64_TEXT_VADDR = 0x0040_1000`、`SVC #0`（`SYS_write = 64`、`SYS_exit = 93`） | `tcb/gift-mk-mach-a64`、`tcb/gift-mk-crypto-ct` |
| **macOS ARM64 Mach-O64** | `--target aarch64-macho64` / `macho64` / `macos-arm64` | `aarch64.rs`、`macho64.rs` | `MH_MAGIC_64 = 0xFEED_FACF`、`CPU_TYPE_ARM64 = 0x0100_000C`、`MACHO_PAGE_SIZE = 0x4000`、`MACHO_TEXT_VMADDR = 0x0000_0001_0000_0000`、`SVC #0x80`（`SYS_exit = 1`、`SYS_write = 4`） | `tcb/gift-mk-mach-a64`、`tcb/gift-mk-crypto-ct` |
| **Linux RISC-V 64 ELF64** | `--target riscv64-elf64` / `riscv64` / `rv64` | `riscv64.rs`、`native_isa.rs` | `EM_RISCV = 243`、`EF_RISCV_FLOAT_ABI_DOUBLE = 0x0000_0004`、`RV64IM`、`ECALL`（`a7 = 64` 写、`a7 = 93` 退出） | `tcb/gift-mk-mach-rv64`、`tcb/gift-mk-crypto-ct` |

### 1.2 完整 8 阶段原生优化与代码生成主干

每次原生发布构建 **SHALL** 在二进制容器发射前于 `UpqModule` 上执行如下确定性优化与代码生成主干：

```text
UpqModule (GPQ-SSA)
  │
  ├─► [1] IPO Inliner (32 KiB L1i code-size budget)         [Planned Extension]
  ├─► [2] SCCP / GVN / LICM + Constant Fold & DCE           [Implemented: gift-ir/src/{sccp_gvn_licm,opt}.rs]
  ├─► [3] E-Graph Equality Saturation (fuel-bounded)        [Implemented: gift-ir/src/egraph.rs]
  ├─► [4] Click Global Code Motion (GCM)                    [Implemented: gift-ir/src/sea_of_nodes_gcm.rs]
  ├─► [5] Polyhedral GCD/Banerjee + SLP Auto-Vectorization  [Implemented: gift-ir/src/polyhedral_vec.rs]
  ├─► [6] Pettis-Hansen Hot Fall-Through Block Layout       [Implemented: gift-ir/src/liveness_layout.rs]
  ├─► [7] George-Appel IRC Graph-Coloring Register Alloc    [Implemented: gift-codegen/src/ssa_graph_color.rs]
  └─► [8] Native ISA + AVX2/NEON SIMD + CET/BTI + CT Closure [Implemented: x86_64/aarch64/riscv64/ct_closure.rs; AVX2/NEON lowering Planned Extension]
```

#### 阶段 1 —— 过程间内联器（`32 KiB` L1i 预算）`[规划扩展]`
- **契约**：按确定性自底向上调用图序（经由 `crates/gift-ir/src/dom.rs::compute_sccs`）对小型、热点、非递归被调函数执行内联，受单热点区域 `32 KiB`（`32_768` 字节）L1 指令缓存硬预算约束。
- **不变量**：
  - **MUST NOT** 在未先克隆并按 `G-CT-1..G-CT-4` 核验被调函数的情况下，将非 CT 被调函数内联至 `.text.gift_ct` 调用方。
  - **MUST NOT** 跨越 `ZoneTag` 安全边界（`ZoneA` <-> `ZoneC`）或 `PersistedCps` 挂起边界执行内联。
  - **MUST** 保持精确的 `SpanId` 溯源与确定性节点 ID 顺序。

#### 阶段 2 —— `SCCP / GVN / LICM` + 局部窥孔 / 死代码消除（`crates/gift-ir/src/sccp_gvn_licm.rs`、`opt.rs`）`[已实现]`
- **SCCP（`run_sccp`）**：基于 `SccpVal` 格（`Top`、`Constant`、`Overdefined`）的 Wegman-Zadeck 稀疏条件常量传播，裁剪不可达 CFG 边并折叠死分支。
- **GVN（`run_gvn`）**：在确定性 `BTreeMap` 作用域内按规范 `GvnKey` 执行支配树作用域全局值编号，消除被支配基本块中的冗余纯表达式。
- **区间分析与 LICM（`analyze_intervals_and_licm`）**：计算 `IntervalBounds`（`BTreeMap<u32, (i128, i128)>`），识别循环不变纯节点 `LicmCandidate` 并外提至 `crates/gift-ir/src/dom.rs::compute_loops` 发现的自然循环之外。
- **入口**：先运行 `optimize_module_sccp_gvn`，再执行 `crates/gift-ir/src/opt.rs::optimize_module` 完成别名压缩与死纯节点消除。

#### 阶段 3 —— 燃料有界 E-Graph 等价饱和（`crates/gift-ir/src/egraph.rs`）`[已实现]`
- **算法**：将纯 `UpqNode` 子图提升至 `EGraph`（`EClass`、`ENode`），在 `EGraph::saturate` 中应用健全代数重写规则（结合律、交换律、强度削减、移位/掩码恒等式、无分支 `Select`/`CtSelect` 规范化），并通过 `EGraph::extract(&CostModel)` 提取最小代价表达式。
- **故障关闭边界**：饱和过程受 `EGraphConfig` 迭代与节点上限严格约束；耗尽燃料时平滑停止而不中止编译。带副作用、可能陷阱及带 `CtSecret` 污点的节点均排除于不健全代数重写之外。

#### 阶段 4 —— Click 全局代码移动 GCM（`crates/gift-ir/src/sea_of_nodes_gcm.rs`）`[已实现]`
- **算法**：经由 `is_pinned` 分类每个 `UpqNode`（固定内存操作、调用、陷阱、`CtSecret` 标记操作、回滚边及 CFG 固定节点）。通过 `dom.rs::DomTree`（超过 `SEMI_NCA_THRESHOLD = 4096` 自动切换至 Semi-NCA）计算 `ScheduleEarly`（输入的最深支配节点）与 `ScheduleLate`（所有使用点的 `dom_lca`），并在早晚区间内选择自然循环深度最小（`compute_natural_loop_depths`）的基本块。
- **机械健全性自检**：继续前 `verify_gcm_dominance_soundness(arena, &plan)` **MUST** 返回 `true`，证明每个浮动节点均支配其全部使用点且被其全部输入支配。

#### 阶段 5 —— 多面体 GCD/Banerjee 依赖测试 + SLP 自动向量化（`crates/gift-ir/src/polyhedral_vec.rs`）`[已实现]`
- **依赖证明器**：将跨循环数组/切片下标建模为 `LoopBound` 上的 `AffineExpr`。在 `affine_dependence_test` 中依次执行精确 `i128` `gcd_dependence_test` 与 `banerjee_dependence_test`（`banerjee_bounds` 使用正负部 $a^+ = \max(a, 0)$、$a^- = \max(-a, 0)$）。仅当数学上证明无别名时才输出 `DependenceVerdict::Independent`。
- **SLP 向量化器（`plan_slp_vectorization`）**：扫描基本块中的同构通道并行标量操作（`is_slp_vectorizable_op`），评估 `SlpCostDelta`，仅在严格盈利时发射 `SlpPack` 描述符（`SlpWidth`）。

#### 阶段 6 —— Pettis-Hansen 热点直落块布局（`crates/gift-ir/src/liveness_layout.rs`）`[已实现]`
- **算法**：`plan_pettis_hansen_layout` 按边权降序贪心串联基本块（`WEIGHT_LOOP_BACK_EDGE = 1_000`、`WEIGHT_LIKELY_BRANCH_EDGE = 80`、`WEIGHT_UNCONDITIONAL_EDGE = 50`、`WEIGHT_NORMAL_BRANCH_EDGE = 20`、`WEIGHT_COLD_EDGE = 1`），最大化直线直落并把 `#[cold]` 陷阱/错误块移出热点指令足迹。
- **缓存行数据布局**：`pack_record_layout` 按需强制执行 `CACHE_LINE_BYTES = 64` 对齐与 `FALSE_SHARING_ISOLATION_BYTES = 128` 伪共享隔离。

#### 阶段 7 —— George-Appel IRC 图着色寄存器分配器（`crates/gift-codegen/src/ssa_graph_color.rs`）`[已实现]`
- **算法**：基于稀疏反向 CFG 活性分析（`liveness_layout::compute_liveness_and_last_uses`）与传送亲和边（`Phi`、`Select`/`CtSelect`、标量转换）构建 `InterferenceGraph`，执行完整的五阶段 George-Appel 迭代寄存器合并工作表（`allocate_registers_irc`）：
  1. **Simplify**：移除低度数（$\deg < K$）非传送相关节点。
  2. **Coalesce**：按 Briggs/George 判据保守合并无冲突的传送相关节点对。
  3. **Freeze**：当 Simplify/Coalesce 停滞时放弃低度数传送相关节点的合并。
  4. **PotentialSpill**：将溢出代价最小（$\text{use\_count} / \deg$）的节点压入选择栈。
  5. **Select**：按 LIFO 顺序出栈，分配最小无冲突寄存器颜色，饱和时退化为 `Location::SpillSlot`。
- **跨调用被调者保存寄存器**：跨越 `Call` 调用点的活跃值 **MUST** 约束至 `CALLEE_SAVED_REGS`（`[3, 12, 13, 14, 15]`——x86-64 上为 `rbx`、`r12`–`r15`；AArch64 上为 `x19`–`x28`；RV64 上为 `s0`–`s11`），并确定性记录于 `IrcAllocPlan::used_callee_saved` 以实现最小序言/尾声保存恢复。
- **机械验证**：`verify_irc_coloring(&graph, &plan)` **MUST** 返回 `true`（零冲突节点对共享物理寄存器）。

#### 阶段 8 —— 原生发射、AVX2/NEON SIMD、CET/BTI 与 `.text.gift_ct` 闭包
- **原生机器码与容器发射**（`[已实现]`）：在 `x86_64.rs`（`elf64.rs`、`pe64.rs`）、`aarch64.rs`（`macho64.rs`）与 `riscv64.rs` 中直接编码机器指令。
- **原生 AVX2 / NEON SIMD 降级**（`[规划扩展]`）：将阶段 5 盈利的 `SlpPack` 节点降级为 x86-64 AVX2（`ymm0`–`ymm15`，256-bit `vpaddq`/`vpmullq`/`vaddpd`）与 AArch64 NEON（`v0`–`v31`，128-bit `add.2d`/`fadd.2d`），在可观测边界保持 R-02 NaN 规范化。
- **硬件控制流完整性（CET / BTI）**：
  - 当 `X86VerifyPolicy::require_cet_endbr64` 启用时，x86-64 间接/入口着陆垫 **MUST** 发射 `endbr64`（`ENDBR64_BYTES = [0xF3, 0x0F, 0x1E, 0xFA]`）。
  - 当 `A64Policy::require_bti` 启用时，AArch64 函数入口 **MUST** 发射 `bti c`（`0xD503_245F`）或 `bti jc`（`0xD503_24DF`）。
- **恒定时间 `.text.gift_ct` 闭包（`crates/gift-codegen/src/ct_closure.rs`）**（`[已实现]`）：`run_ct_closure_pass` 计算所有秘密处理函数的传递向下调用闭包并归入 `.text.gift_ct`，拒绝以下任意违规：
  - **`G-CT-1`**：秘密污点条件分支（`CtOp::Branch { cond_secret: true }`——**MUST** 降级为无分支 `cmov`/`csel`）。
  - **`G-CT-2`**：秘密索引内存访问（`CtOp::Load { index_secret: true }`）。
  - **`G-CT-3`**：秘密操作数上的变延迟除法/取余（`CtOp::DivRem { operand_secret: true }`，同时在机器字节层由 `gift-mk-mach-{x86,a64,rv64}` `ct_mode` 强制检查）。
  - **`G-CT-4`**：`.text.gift_ct` 内的动态间接 `port` / 函数指针调用（`CtOp::IndirectPortCall`）。

### 1.3 原生机械验证门禁
1. `verify_gcm_dominance_soundness`（`crates/gift-ir/src/sea_of_nodes_gcm.rs`）== `true`。
2. `verify_irc_coloring`（`crates/gift-codegen/src/ssa_graph_color.rs`）== `true`。
3. `run_ct_closure_pass`（`crates/gift-codegen/src/ct_closure.rs`）返回 `violations.is_empty()`。
4. 结构容器验证器：`validate_macho64`（`macho64.rs`）、`validate_elf64_riscv64`（`riscv64.rs`）、ELF64/PE64 头部检查（`crates/gift-codegen/tests/e2e_native_exec.rs`）。
5. Wall-2 TCB 微内核：`gift-mk-mach-x86::verify_x86_64`、`gift-mk-mach-a64::verify_a64_stream`、`gift-mk-mach-rv64::verify_rv64_stream`、`gift-mk-crypto-ct::verify_ct_module`、`gift-mk-mpk-x86::verify_mpk_binary`。

## 2. 目标 2 —— 可弹出零开销 Rust 2024（单 Crate 与三区无环工作区）

### 2.1 惯用代码标准与模块架构

目标 2（`giftc build --target rust0`、`crates/gift-codegen/src/rust0_masterpiece.rs`）生成人工可维护、零依赖的 Rust 2024 代码，支持两种打包拓扑：
- **单 Crate 弹出**（`emit_single_crate_rust0`）：自包含的 `#![forbid(unsafe_code)]` Rust 2024 模块。
- **三区无环工作区弹出**（`emit_masterpiece_rust0` -> `EjectedWorkspace`）：
  1. `core_domain`（Zone A）：兼容 `#![no_std]` 的纯领域逻辑，**0 个外部 crate 依赖**。
  2. `app_workflow`（Zone B）：纯工作流与 `Outcome4` 编排，**仅**依赖 `core_domain`。
  3. `host_runtime`（Zone C）：入口污点校验、panic 隔离防火墙与 CLI/IO 边界，依赖 `core_domain` 与 `app_workflow`。
  - 无环性与严格分区依赖隔离由 `verify_three_zone_acyclic_deps(&workspace)` 机械强制。

### 2.2 惯用代码重构与优化遍

1. **结构化控制流重建（`structurizer.rs`）** `[规划扩展；基线直线与 CFG 降级已实现于 rust0_masterpiece.rs]`：
   - 利用支配树（`dom.rs::DomTree`）、后支配树与自然循环森林（`dom.rs::compute_loops`）从 `UpqFunctionArena` 重建结构化 `if`/`else`、`while` 与 `loop`/`break`/`continue` AST。
   - **硬门禁**：可规约 CFG **MUST** 发射 **零个** `match __pc` 状态机分发循环。仅真正不可规约的多入口循环允许退化为显式最小分发器。
2. **单次使用常量与表达式内联**：
   - 单次使用的纯 SSA 临时值与常量 **MUST** 直接内联至消费表达式中，禁止发射冗余的 `let v_12: i64 = 42;` 链条。
   - 死变量、未使用参数与不可达样板代码 **MUST** 在发射前剥离（`collect_used_node_ids`、`collect_used_param_indices`）。
3. **编译器侧 `VerifiedRange` 溢出检查消除（`crates/gift-verify/src/range_cert.rs` + `rust0_masterpiece.rs`）**：当前发射器消费 Wall-1 推导的范围材料；独立核验与产出绑定追踪于 `GAP-V3-01`。
   - `derive_verified_ranges` 传播精确 `i128` 闭区间（`[I64_MIN_I128, I64_MAX_I128]`）并签发内容寻址 `VerifiedRange` 证书，其 `proof_cert_id` 格式为 `GFC3-RNG-<32-hex>`。
   - 仅当 `i128` 结果区间经证明处于边界内时，`can_erase_overflow` + `emit_arith_expr` 才将带检查算术降级为带行内 `/* GFC3-RNG-<hex> */` 审计注释的无分支 `wrapping_add` / `wrapping_sub` / `wrapping_mul`。缺失或越界证明 **MUST** 故障关闭回退至带 `#[cold]` 错误路径的 `checked_*`。
4. **自动位宽收窄与表示合成（`repr_synth.rs`）** `[规划扩展；unit/record/design 布局已实现于 rust0_masterpiece.rs::pass5_zero_heap_types]`：
   - 消费私有字段与局部变量上的已证 `VerifiedRange` 区间，在不改变可观测 `GFABI1` 公共签名的前提下，将 `i64` 收窄为最小精确整数类型（`u8`、`i8`、`u16`、`i16`、`u32`、`i32`、`NonZeroU8`..`NonZeroU64`）。
   - 对 `unit` 新类型强制 `#[repr(transparent)]`，对私有 `record` 采用自然对齐降序零填充字段排布，对无载荷枚举强制 `#[repr(u8)]`，对 `design` 状态机根节点强制 `#[repr(C, align(64))]`。
5. **借用优先签名与 `const fn` / 错误人体工学（`rust0_masterpiece.rs`）** `[已实现]`：
   - 只读非 `Copy` 参数重写为 `&str` / `&[T]` / `&T`（`pass1_borrow_elision`）。
   - 纯构造函数提升为 `pub const fn new(...)` 并配对 `impl Default`。
   - 领域错误实现 `core::fmt::Display` + `core::error::Error`（`#![no_std]` 洁净）并附 `#[cold]` 拒绝构造函数（`pass7_error_ergonomics`）。

### 2.3 `10,000 bps` `R01–R16` Rust-0 审计门禁（`audit_rust0_masterpiece`）

每个弹出的 Rust-0 crate **MUST** 在 `crates/gift-codegen/src/rust0_masterpiece.rs::audit_rust0_masterpiece`（剥离注释与字符串字面量后的扫描）中取得 **`10,000 / 10,000 bps`（`16 / 16` 条规则全部通过）**。**`R01`–`R16`**（`E-CGN-P1-UNSAFE` 至 `E-CGN-P1-UNBALANCED-RUST`）的逐条规范唯一维护于：[Rust-0 代码生成标准 §3](RUST0_MASTERPIECE_CODEGEN_STANDARD.md#3-16-条-clippy-pedantic-与-rustc--d-warnings-终态输出契约)。

### 2.4 Rust-0 机械验证门禁
1. `audit_rust0_masterpiece(src).score_bps == 10_000`（`16/16` 条规则，`violations.is_empty()`）。
2. `verify_three_zone_acyclic_deps(&workspace) == true`（针对三区工作区）。
3. `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings <file>.rs`（零警告）。
4. 在弹出的三区工作区上运行 `cargo clippy --all-targets -- -D warnings`（零警告、零 `#[allow(...)]`）。

## 3. 目标 3 —— 确定性 Wasm32 1.0 + Component Model WIT（`wasm_emit.rs` + `polyglot_bindgen.rs`）

### 3.1 二进制与接口架构（`[已实现]`）
- **Wasm 1.0 直接二进制编译器（`crates/gift-codegen/src/wasm_emit.rs`、`wasm_spirv.rs`）**：
  - 通过确定性无符号/有符号 LEB128 编码器（`encode_uleb128`、`encode_sleb128_i32`、`encode_sleb128_i64`）或默认启用的 `wasm-encoder` + `wasmparser` 发射标准 WebAssembly 1.0 二进制流（`WASM_MAGIC = *b"\0asm"`、`WASM_VERSION = 1`）。
  - 规范节顺序：Section 1（`Type`：去重的 `(i64*) -> i64` 签名）、Section 3（`Function`）、Section 7（`Export`：`main` 与全部具名函数）、Section 10（`Code`：`i64` SSA 局部变量与确定性结构化控制流）。
- **Component Model WIT 发射器（`crates/gift-codegen/src/polyglot_bindgen.rs::emit_wit_interface`）**：
  - 使用 `sanitize_wit_kebab_ident` 直接从 `UpqModule` 发射确定性 `.wit` 接口文件，无模式漂移地映射 `Outcome4` 与模块 `IrTypeInfo` 记录。

### 3.2 确定性与体积硬不变量
1. **`< 16 KiB` 客户端预算**：`compile_module_wasm32` **MUST** 拒绝编码字节长度达到或超过 `WASM_CLIENT_BUDGET_BYTES = 16_384` 的任何客户端 Wasm 模块（故障关闭 `WasmEmitError`）。
2. **零分配线性确定性**：Zone A 客户端模块 **MUST NOT** 导入环境宿主分配器、时钟或随机数源；线性内存增长严格受 `WasmDetPolicy::max_pages` 上限约束（`tcb/gift-mk-mach-wasm` 中 `DEFAULT_MAX_PAGES = 256` 页 = `16 MiB` 上限）。
3. **NaN 规范化（R-02）**：跨越可观测比特边界的浮点运算 **MUST** 将 NaN 载荷规范化为 `CANONICAL_F64_NAN_BITS`（`0x7FF8_0000_0000_0000`）/ `CANONICAL_F32_NAN_BITS`（`0x7FC0_0000`）。
4. **禁用非确定性提案**：`WasmDet` 模式下 **MUST NOT** 发射 Relaxed SIMD、线程/原子指令或非确定性宿主导入。

### 3.3 Wasm 机械验证门禁
1. `validate_wasm_binary(&bytes)`（`crates/gift-codegen/src/wasm_emit.rs`）成功且报告 `within_client_budget == true`（`total_bytes < 16_384`）。
2. Wall-2 TCB 微内核 `tcb/gift-mk-mach-wasm::verify_wasm_det(&bytes, WasmDetPolicy { max_pages })` 返回 `Ok(WasmVerdict)`，验证魔数、版本 `1`、严格递增的已知节 ID 与有界内存页数。
3. 配套 WIT 接口满足 `has_balanced_delimiters(&wit_src, "//") == true`。

## 4. 目标 4 —— SPIR-V 1.6 计算 GPU（`spirv_emit.rs`）

### 4.1 逻辑 GLSL450 计算着色器布局（`[已实现]`）
`crates/gift-codegen/src/spirv_emit.rs::compile_module_spirv` 直接从 `UpqModule` 发射符合规范顺序的小端序 SPIR-V 1.6 字流：

1. **5 字头部**：
   - Word 0：`SPIRV_MAGIC = 0x0723_0203`
   - Word 1：`SPIRV_VERSION_1_6 = 0x0001_0600`
   - Word 2：`SPIRV_GENERATOR_GIFT = 0x4749_4654`（`"GIFT"`）
   - Word 3：`bound`（`max_id + 1`，严格 `> 0`）
   - Word 4：`schema = 0`
2. **能力与内存模型**：`OpCapability Shader`、`OpCapability Int64`，后接 `OpMemoryModel Logical GLSL450`（`ADDRESSING_MODEL_LOGICAL`、`MEMORY_MODEL_GLSL450 = 1`）。
3. **入口点与执行模式**：`OpEntryPoint GLCompute %main_entry "main"` 与 `OpExecutionMode %main_entry LocalSize 1 1 1`。
4. **结构化控制流**：每个条件分支与循环 **MUST** 携带结构化合并指令（`OpSelectionMerge` / `OpLoopMerge`），确保 SIMT GPU 硬件上的无分歧重收敛；`Logical` 寻址模式下禁止原始指针、递归与动态堆分配。

### 4.2 SPIR-V 机械验证门禁
1. `validate_spirv_binary(&bytes)`（`crates/gift-codegen/src/spirv_emit.rs`）**MUST** 验证 4 字节对齐、`SPIRV_MAGIC`、`SPIRV_VERSION_1_6`、非零 `bound`、精确指令字数帧界，以及每个 `<id>` 操作数严格落在 `1..bound` 内。
2. Wall-2 TCB 微内核 `tcb/gift-mk-gpu-spirv::verify_spirv(&words, SpirvLimits { max_workgroup_bytes })` **MUST** 接受该字流并验证工作组共享内存边界。

## 5. 目标 5 —— 多语言惯用 SDK（`polyglot_bindgen.rs` 与 `rust_bindgen.rs`）

全部多语言 SDK 均直接从单一 `UpqModule`（`IrTypeInfo`、`IrFnSig`）按确定性 `BTreeMap` 顺序零外部依赖合成（`[已实现]`）：

| 目标生态 | 发射函数与模块 | `Outcome4` 表示 | 不可变性与类型安全契约 | 卫生门禁 |
| :--- | :--- | :--- | :--- | :--- |
| **TypeScript（`.d.ts`）** | `emit_typescript_dts`（`crates/gift-codegen/src/polyglot_bindgen.rs`） | 基于 `Outcome4Tag = "ok" \| "fail" \| "cancel" \| "halt"` 的可辨识联合 `Outcome4<T, E = Outcome4Error>` | 每个接口字段与联合分支 **MUST** 为 `readonly`；标识符经 `sanitize_ts_type_ident` / `sanitize_ts_camel_ident` 清洗 | `has_balanced_delimiters(src, "//")` |
| **Python 3.11+（`.py`）** | `emit_python_typing`（`crates/gift-codegen/src/polyglot_bindgen.rs`） | `Outcome4Tag = Literal["ok", "fail", "cancel", "halt"]`、`TypedDict` `Outcome4Error`、`@dataclass(frozen=True)` 变体、`Outcome4[T, E]` 别名 | 全部领域结构体 **MUST** 为 `@dataclass(frozen=True)`；宿主适配器 **MUST** 为 `@runtime_checkable` `Protocol` 类；标识符经 `sanitize_py_type_ident` / `sanitize_py_snake_ident` 清洗 | `has_balanced_delimiters(src, "#")` |
| **Rust 2024 `GFABI1`（`.rs`）** | `emit_rust_2024_interop`（`crates/gift-codegen/src/rust_bindgen.rs`）+ `abi_gfabi1.rs` | `#[repr(u8)] pub enum Outcome4Tag` + 24 字节 `#[repr(C)] pub struct Outcome4Abi`（`OUTCOME4_BYTES = 24`） | `#![forbid(unsafe_code)]`、声明序 `#[repr(C)]` 布局（零重排、零 niche 压缩）、`ZERO-PAD-INVARIANT`、1 字节 ZST 哨兵、`VwtDescriptor` / `PwtDescriptor` | `has_balanced_braces(src)`、`rustc --edition 2024 -D warnings` |

- **零漂移模式一致性**：由于 TypeScript、Python、WIT 与 Rust `GFABI1` 绑定均由同一份 `UpqModule` IR 单遍投影生成，字段名、标签判别值（`ok`/`fail`/`cancel`/`halt`）与函数元数不会在跨语言间发生漂移。

## 6. 目标 6 —— 零开销 `PersistedCps` 可恢复状态机（`persisted_cps.rs` + `persisted_cps_emit.rs`）

### 6.1 最小跨挂起活跃 `#[repr(C)]` 零填充帧
- **活性驱动的帧最小化**（`crates/gift-codegen/src/persisted_cps_emit.rs` 中的 `[规划扩展]`，消费 `[已实现]` 的 `crates/gift-ir/src/liveness_layout.rs::compute_liveness_and_last_uses` 与 `pack_record_layout`）：
  - 在每个 CPS 挂起点（`yield` / `await` / `park`），仅严格跨挂起边界活跃的 SSA 值会被捕获进状态帧。
  - 捕获字段按自然对齐降序打包进 `#[repr(C)]` 零填充帧结构体，消除冗余检查点字节并保证确定性字节布局。
  - 非 CPS 上下文静态禁止调用 CPS 效应（`crates/gift-effect/src/row_effects.rs::check_cps_boundary`，诊断码 `E-EFF-CPS-IN-NONCPS`）。

### 6.2 `GFCPS1` 检查点编解码与纪元卫生（`crates/gift-effect/src/persisted_cps.rs` `[已实现]`）
- **线协议编解码（`PersistedFrame` / `GSP2_MAGIC` / `GFCPS1` 帧契约）**：
  - 按严格递增标签顺序存储永久 `#N` 线标字段 `(permanent_tag, encoded_bytes)`（非递增标签故障关闭拒绝）。
  - 强制 DoS 硬上界：`MAX_PERSISTED_PAYLOAD_BYTES = 16 MiB`（`16 * 1024 * 1024`）与 `MAX_PERSISTED_FIELDS = 65_536`。
- **围栏令牌单调性**：`FenceTokenAuthority` 拒绝任何过期恢复令牌（`PersistedCpsError::StaleFenceToken { previous, observed }`），防止脑裂僵尸恢复。
- **幂等键纪元卫生**：`IdempotencyKeySchema` **MUST NOT** 嵌入 `code_epoch`（违者以 `E-UPG-IDEMPOTENCY-EPOCH` / `DiagCode::EUpgIdempotencyEpoch` 故障关闭），确保跨滚动升级的重试精确去重。

### 6.3 公理 A2 跨纪元迁移透镜（`crates/gift-effect/src/persisted_cps.rs` + `tcb/gift-mk-epoch-lens` `[已实现]`）
- **兼容性分类**：`EpochCompatClassifier` 将每次状态机模式演化（`StateMachineSchema` V1 -> V2）分类为 `EpochCompatClass` 并选择安全的 `UpgradeStrategy`。
- **Wall-2 TCB 透镜审计（`tcb/gift-mk-epoch-lens::verify_epoch_lens`）**：
  - 审计携带 `TagTransition::Map { from, to }` 与 `TagTransition::Tombstone { tag }` 的 `EpochLens<V1, V2>`。
  - 对 `NonMonotonicEpoch`、`EmptyConservationHash`、`ConservationHashMismatch`、`DuplicateV1Tag`、`DuplicateV2Tag`、`TombstoneReused`、`TombstoneDropped`、`UnmappedV1Tag`、`DuplicateTransition`、`UnknownV1SourceTag`、`UnknownV2TargetTag`、`DuplicateV2TargetTag` 或 `MissingV2Tombstone` 一律故障关闭拒绝。
  - 返回由 `gift_tcb_core::CoreReceipt` 封印的见证 `EpochLensVerdict`（`mk_mask` 第 7 位）。

## 7. 统一三路逐比特差分预言机（`crates/gift-runtime/src/diff_oracle.rs`）

### 7.1 逐比特语义等价包络（`L5` 测试平面）
为确保任何优化遍或后端降级均不引入误编译，Gift 运行统一差分预言机（`crates/gift-runtime/src/diff_oracle.rs`），通过 `OracleOutcome::bit_exact_eq` 比对规范 `OracleOutcome { terminal: LaneTerminal (Return | Trap), step_count: u64, audit_digest: [u8; 32] }` 记录（确保陷阱与正常返回的分歧绝不静默通过）：

```text
                       ┌──► [Lane A] Unoptimized UpqVm (crates/gift-runtime/src/vm.rs)
                       │
  UpqModule ───────────┼──► [Lane B] Full-Opt UpqVm (SCCP/GVN/LICM + E-Graph + GCM)
                       │
                       ├──► [Lane C] Native Machine Code (ELF64 / Mach-O64 / PE64)
                       │
                       └──► [Lane D] Ejected Rust-0 compiled with `rustc --edition 2024 -O3`
                                              │
                                              ▼
                       compare_outcomes() -> DifferentialReport (Bit-Exact Parity)
                                              │ (on divergence)
                                              ▼
                       ddmin_minimize_bounded(..., DDMIN_MAX_ITERATIONS = 4_096)
```

### 7.2 预言机契约与自动见证最小化
1. **`run_vm_differential`**：在 `UpqVm`（`DEFAULT_MAX_STEPS = 1_000_000`）上执行未优化 `UpqModule`，克隆并运行完整 `gift-ir` 优化管线后再次在 `UpqVm` 执行，经由 `compare_outcomes` 比对 `Return` 与 `Trap` 终态（并支持接入第三路原生 / Rust-0 `OracleOutcome` 实现完整三路与四路验证）。
2. **失败报告**：终态、`exit_code`、`stdout` 或审计摘要的任何不匹配均生成定位精确分歧通道对的 `DifferentialReport`；误编译一律视为 P0 发布阻断项。
3. **确定性增量调试（`ddmin_minimize` / `ddmin_minimize_bounded`）**：在确定性迭代上限（`DDMIN_MAX_ITERATIONS = 4_096`）内自动将任意失败输入或 IR 节点序列缩减为 1-最小复现见证。

## 8. 统一机械验证门禁矩阵

| 目标 / 子系统 | 主工作区 Crate | Wall-2 TCB 微内核（`tcb/`） | 自动化验证命令（在宿主工具链本地运行） |
| :--- | :--- | :--- | :--- |
| **目标 1：原生（`x86-64`、`AArch64`、`RV64`）** | `crates/gift-ir`、`crates/gift-codegen` | `gift-mk-mach-{x86,a64,rv64}`、`gift-mk-mpk-x86`、`gift-mk-crypto-ct`、`gift-verdict-mux` | `cargo test -p gift-ir -p gift-codegen --tests` |
| **目标 2：可弹出 Rust 2024（`rust0`）** | `crates/gift-codegen`、`crates/gift-verify` | `gift-mk-src-za`、`gift-mk-memir`、`gift-tcb-core` | `cargo test -p gift-codegen rust0_masterpiece`; `rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings <out>.rs`; `cargo clippy --all-targets -- -D warnings` |
| **目标 3：Wasm32 1.0 + WIT** | `crates/gift-codegen`（`wasm_emit.rs`、`polyglot_bindgen.rs`） | `gift-mk-mach-wasm` | `cargo test -p gift-codegen wasm_emit`; `cargo test -p gift-mk-mach-wasm` |
| **目标 4：SPIR-V 1.6 GPU** | `crates/gift-codegen`（`spirv_emit.rs`） | `gift-mk-gpu-spirv` | `cargo test -p gift-codegen spirv_emit`; `cargo test -p gift-mk-gpu-spirv` |
| **目标 5：多语言 SDK（TS / Py / Rust `GFABI1`）** | `crates/gift-codegen`（`polyglot_bindgen.rs`、`rust_bindgen.rs`、`abi_gfabi1.rs`） | `gift-tcb-core` | `cargo test -p gift-codegen polyglot_bindgen rust_bindgen abi_gfabi1` |
| **目标 6：`PersistedCps` 与公理 A2** | `crates/gift-effect`（`persisted_cps.rs`）、`crates/gift-ir`（`liveness_layout.rs`） | `gift-mk-epoch-lens`、`gift-verdict-mux` | `cargo test -p gift-effect persisted_cps`; `cargo test -p gift-mk-epoch-lens` |
| **三路差分预言机** | `crates/gift-runtime`（`diff_oracle.rs`、`vm.rs`） | `gift-verdict-mux` | `cargo test -p gift-runtime diff_oracle` |
| **工作区 DAG 与 TCB 安全不变量** | 全部 27 个工作区 crate | `bin/gift-verifier`（`--self-test`） | `just dag && just sloc && cargo test --workspace --locked` |
