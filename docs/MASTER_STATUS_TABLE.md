# Gift `v0.2.0` 全系统状态总表（Star-11 27-Crate · Clean Spec v1.0）

> **权威口径声明**：本状态总表严格对齐 **Gift `v0.2.0` Star-11 27-Crate · Clean Spec v1.0** 现行基线，唯一规范事实源为根目录 [**`spec/`**](../spec/00_CONSTITUTION_AND_BOUNDARIES.md)（锁定于 [`spec/SSOT_LOCK.json`](../spec/SSOT_LOCK.json)），实时工程状态与开放缺口分别以 [`PROJECT_STATUS.md`](../PROJECT_STATUS.md) 和 [`OPEN_GAPS.md`](../OPEN_GAPS.md) 为准。所有数值均可通过 [`justfile`](../justfile) 中的机械门禁离线复验。`docs/adr/` 下的 `v0.1` ADR 与 `docs/spec/` 历史文档仅作为历史演进背景保留，不再作为 `v0.2.0` 现行裁决源。

## 一、`v0.2.0` 全仓实测基线与机械门禁总览

| 核验维度 | `v0.2.0` 实测状态 | 唯一真源 / 机械门禁 |
| :--- | :--- | :--- |
| **工作区 Crate 拓扑** | **27 个 Rust 2024 Crate**（`MSRV 1.100`，`resolver = "3"`，**0 外部 Cargo 依赖**）：`11` 个 Core（`crates/`）+ `13` 个 Wall 2 TCB（`tcb/`）+ `3` 个 CLI 二进制（`bin/`）；`0` 环路、`0` Layer-2 横向边、非 TCB 侧完全不可达 TCB 孤岛；全仓 27 Crate 强制 `#![forbid(unsafe_code)]`。 | [`Cargo.toml`](../Cargo.toml) · `just dag`（[`scripts/check_star11_dag.py`](../scripts/check_star11_dag.py)） |
| **Waves 14–18 架构收敛与共享内核** | `crates+bin` Rust 源码累计净减码 **`121,597 -> 81,962` LOC**（净减 **`-39,635` LOC / `-32.6%`**），Wall 2 `tcb/` 孤岛未触动；**Wave 19（`wave19/batch-42file-sweep`）批量清扫进行中**。共享 **`gift-ir::unified_kernel`**（`501` LOC）统一 `UnionFind`、`MonotoneLattice`（`Lattice` + `solve_monotone_fixed_point`）、`ClosedInterval` 与 `node_operand_ids`，覆盖 `egraph`、`sccp_gvn_licm`、`alias_escape_sroa`、`liveness_layout`、`structurizer`、`sea_of_nodes_gcm`、`loop_opt`、`ipo_inliner`、`polyhedral_vec`、`persisted_cps_emit`、`jpi5` 与 `congruence_euf_arith` 等 12+ 模块；**`λ_GUA` 5/5 下界饱和最优算法全部实装并通过 Rust 2024 单元测试**。 | [`UNIFIED_MINIMAL_COMPILER_ALGEBRA.md`](./architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md) · [`COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md`](./architecture/COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md) · [`crates/gift-ir/src/unified_kernel.rs`](../crates/gift-ir/src/unified_kernel.rs) |
| **Clean Spec v1.0 规范集** | **25 份锁定文件**：`10` 份核心规范（`00`–`09`）+ `3` 份附录（`A`–`C`）+ `12` 份机读清单；**21 词**严格 LL(1) 文法（`202` 条展开 BNF 规则，`0` 冲突）、**128-bit `UpqNode`**（`101` 条操作码）、`17` 个字节精确线结构、`98` 条诊断码。 | [`spec/SSOT_LOCK.json`](../spec/SSOT_LOCK.json) · `just spec-check`（[`spec/machine/check_clean_spec.py`](../spec/machine/check_clean_spec.py)） |
| **Wall 2 TCB 硬 SLOC 上限** | `crates/gift-tcb-core`：**`1,695 / 2,000 SLOC`**（`#![no_std]`，出度 `0`）；`tcb/gift-verdict-mux`：**`158 / 220 SLOC`**；`bin/gift-verifier`：**`315 / 400 SLOC`**；12 个 `#![no_std]` 微核（`tcb/gift-mk-*`）全部 **`<= 450 SLOC`**（实测 `182`–`349 SLOC`）。 | `just sloc`（[`scripts/check_tcb_sloc.py`](../scripts/check_tcb_sloc.py)） |
| **0-`rustc` 代码生成与运行时** | [`crates/gift-codegen`](../crates/gift-codegen) 直接从 `UpqModule` 发射 **Linux x86-64 ELF64**（`x86_64.rs` + `elf64.rs`）、**Windows x86-64 PE32+ (`.exe`)**（`pe64.rs`）、**AArch64 ELF64 / macOS ARM64 Mach-O64**（`aarch64.rs` + `macho64.rs`）、**RISC-V 64 ELF64**（`riscv64.rs`）、**Wasm-Det**（`wasm_emit.rs`）与 **SPIR-V 1.6**（`spirv_emit.rs`），配备 **SSA 弦图 `O(|V|+|E|)` LexBFS-PEO 精确着色 + George-Appel IRC**（`ssa_graph_color.rs`）、AVX2/NEON 原生 SIMD、`GFCPS1`+Axiom A2 持久续体、9 遍 3-Zone Rust-0 弹射与 TS/Python/WIT/Rust 绑定；[`crates/gift-runtime`](../crates/gift-runtime) 提供确定性 `UpqVm`、`SimRuntime`（`GFTREC01`）、默认拒绝 `CapabilityGate`（`--allow-*`）及 3 路逐比特差分预言机与 `ddmin`（`diff_oracle.rs`）。 | [`crates/gift-codegen`](../crates/gift-codegen) · [`crates/gift-runtime`](../crates/gift-runtime) · [`bin/giftc`](../bin/giftc) |
| **诚实证明层级（`L1` / `L2` / `L3`）** | **`L1`（抽象模型证明）**：**93 个 Lean 4.36.0 模块**，**1,736 条公开定理**，**`0 sorry` / `0 admit` / `0 custom axiom`**；**`L2`（独立检查器与差分预言机）**：Wall 2 `GFC3-v1` + 12 微核 + `VerdictMux` + `VerifiedRange`/CEGAR 八角形证书 + 3 路逐比特 `UpqVm` 差分 + `ddmin`；**`L3`（端到端认证编译器双模拟）**：**`v0.2.0` 尚未宣称**，严禁将 `L1`/`L2` 包装为 `L3`。 | `just proofs` · [`proofs/lean4/`](../proofs/lean4/) · [`proofs/THEOREM_INDEX.md`](../proofs/THEOREM_INDEX.md) |
| **红队对抗、标准库与自举** | **64/64** 红队对抗向量（[`tests/redteam/manifest_check.rs`](../tests/redteam/manifest_check.rs)）、**58 个**嵌入式标准库模块（[`std/`](../std/)）与 **9 份**三区自举编译器源码（[`compiler/`](../compiler/)：`zone_a`/`zone_b`/`zone_c`）。 | `just test` · [`tests/redteam/`](../tests/redteam/) · [`std/`](../std/) · [`compiler/`](../compiler/) |

## 二、Star-11 27-Crate 工作区拓扑与 TCB 隔离台账

### 2.1 Core Star-11（`crates/`，11 Crates）

| 分层 | Crate | 路径 | 核心职责与隔离约束 |
| :---: | :--- | :--- | :--- |
| **Layer 0 (TCB)** | `gift-tcb-core` | [`crates/gift-tcb-core`](../crates/gift-tcb-core) | 独立 `L2` 验真核（`1,695 / 2,000 SLOC`，`#![no_std]`，出度 `0`，`GFC3-v1` + 内联 SHA-256） |
| **Layer 1 (IR)** | `gift-ir` | [`crates/gift-ir`](../crates/gift-ir) | 128-bit `UpqNode` / `GPQ-SSA` IR、共享 `unified_kernel`（`UnionFind` / `MonotoneLattice` / `ClosedInterval` / `node_operand_ids`）、线结构、统一诊断模型与中端优化/表示合成管线（`egraph`、`sccp_gvn_licm`、`alias_escape_sroa`、`sea_of_nodes_gcm`、`loop_opt`、`liveness_layout`、`polyhedral_vec`、`ipo_inliner`、`structurizer`、`repr_synth`） |
| **Layer 2** | `gift-syntax` | [`crates/gift-syntax`](../crates/gift-syntax) | 21 词词法/LL(1) 解析器、无损 CST、`fmt`/`doc`/`lint`（Layer-2 横向依赖 = 0） |
| **Layer 2** | `gift-typeck` | [`crates/gift-typeck`](../crates/gift-typeck) | **零证明税主类型推断**（`jpi5.rs`：HM + `{0, 1, ω}` 多重性 + 精化/AARA 联合推断）、相干性、3-Zone 边界与负能力格检查 |
| **Layer 2** | `gift-mem` | [`crates/gift-mem`](../crates/gift-mem) | MVS-2A 所有权、线性资源、借用与静态内存分析 |
| **Layer 2** | `gift-effect` | [`crates/gift-effect`](../crates/gift-effect) | 效应行/处理器、持久续体、**CALM 三层自动 RTT 下界合成**（`persisted_cps.rs`）与因果帧降级 |
| **Layer 2** | `gift-verify` | [`crates/gift-verify`](../crates/gift-verify) | Wall 1 求解器组合、**固定次数 `d` AARA 二项式基底 LP 代价语义**（`smtlib.rs`）、EUF 同余闭包（`congruence_euf_arith.rs`）、`GFC3-v1` 证书导出与 **按需局部 CEGAR 紧致八角形（`±x ± y <= c`）域提升**（`range_cert.rs`） |
| **Layer 2** | `gift-codegen` | [`crates/gift-codegen`](../crates/gift-codegen) | 0-`rustc` 全目标原生代码生成（x86-64 ELF64/PE32+、AArch64 ELF64/Mach-O64、RV64 ELF64、Wasm-Det、SPIR-V 1.6）、**SSA 弦图 `O(|V|+|E|)` LexBFS-PEO 精确着色 + George-Appel IRC**（`ssa_graph_color.rs`）、AVX2/NEON SIMD、`GFCPS1`+Axiom A2 续体、9 遍 3-Zone Rust-0 弹射与 Rust/TS/Python/WIT 绑定 |
| **Layer 2** | `gift-runtime` | [`crates/gift-runtime`](../crates/gift-runtime) | 确定性 `UpqVm`、`SimRuntime`（`GFTREC01`）、`CapabilityGate` 与 `L2` 3 路逐比特差分预言机 + `ddmin`（`diff_oracle.rs`） |
| **Layer 2** | `gift-lsp` | [`crates/gift-lsp`](../crates/gift-lsp) | 增量分析库、LSP 3.17 与 `gift fix` |
| **Layer 2** | `gift-ops-core` | [`crates/gift-ops-core`](../crates/gift-ops-core) | 包管理、密封 Sysroot、DDC、SBOM、混沌测试与遥测核心 |

### 2.2 Wall 2 TCB 微核与裁决复用器（`tcb/`，13 Crates，`#![no_std]`，`L2`）

| 门禁分组 | Crate（全部 `#![forbid(unsafe_code)]`、0 外部依赖） | 实测 SLOC / 上限 |
| :--- | :--- | :---: |
| **Gate 2（源码/内存）** | [`gift-mk-src-za`](../tcb/gift-mk-src-za)（`251/450`） · [`gift-mk-memir`](../tcb/gift-mk-memir)（`293/450`） | `<= 450` |
| **Gate 3（机器码/安全）** | [`gift-mk-mach-rv64`](../tcb/gift-mk-mach-rv64)（`332/450`） · [`gift-mk-mach-a64`](../tcb/gift-mk-mach-a64)（`182/450`） · [`gift-mk-mach-x86`](../tcb/gift-mk-mach-x86)（`324/450`） · [`gift-mk-mach-wasm`](../tcb/gift-mk-mach-wasm)（`322/450`） · [`gift-mk-mpk-x86`](../tcb/gift-mk-mpk-x86)（`241/450`） · [`gift-mk-crypto-ct`](../tcb/gift-mk-crypto-ct)（`343/450`） | `<= 450` |
| **Gate 4（领域硬件/协议）** | [`gift-mk-epoch-lens`](../tcb/gift-mk-epoch-lens)（`272/450`） · [`gift-mk-gpu-spirv`](../tcb/gift-mk-gpu-spirv)（`349/450`） · [`gift-mk-mmio-svd`](../tcb/gift-mk-mmio-svd)（`259/450`） · [`gift-mk-rtic-srp`](../tcb/gift-mk-rtic-srp)（`336/450`） | `<= 450` |
| **裁决复用器** | [`gift-verdict-mux`](../tcb/gift-verdict-mux) | `158 / 220` |

### 2.3 三进制发布切分（`bin/`，3 Binaries）

| 二进制 | 路径 | 角色与物理隔离边界 |
| :--- | :--- | :--- |
| **`giftc`** | [`bin/giftc`](../bin/giftc) | 编译器、VM、0-`rustc` 构建、格式化与 LSP/MCP 宿主（严禁链接 TCB 微核） |
| **`gift-verifier`** | [`bin/gift-verifier`](../bin/gift-verifier) | 独立 Wall 2 四门禁离线终审器（`315 / 400 SLOC`，唯一链接 `tcb/` 微核的二进制） |
| **`gift-ops`** | [`bin/gift-ops`](../bin/gift-ops) | 供应链、Sysroot、DDC、SBOM、PITR 与混沌运维 CLI（严禁链接 TCB 微核） |

### 2.4 Wave 8–18 核心算法、共享内核与 5/5 `λ_GUA` 最优算法实装台账（`v0.2.0` 仓内实证）

| Crate | 实装模块路径 | 算法 / 规范职责（100% 对应仓内实装与 Rust 2024 单元测试） |
| :--- | :--- | :--- |
| **`gift-ir`** | [`crates/gift-ir/src/unified_kernel.rs`](../crates/gift-ir/src/unified_kernel.rs) | **共享代数微核（`501` LOC）**：统一 `UnionFind`、`MonotoneLattice`（`Lattice` + `solve_monotone_fixed_point`）、`ClosedInterval` 与 `node_operand_ids`，供 `egraph`、`sccp_gvn_licm`、`alias_escape_sroa`、`liveness_layout`、`structurizer`、`sea_of_nodes_gcm`、`loop_opt`、`ipo_inliner`、`polyhedral_vec`、`persisted_cps_emit`、`jpi5` 与 `congruence_euf_arith` 复用 |
| **`gift-ir`** | [`crates/gift-ir/src/egraph.rs`](../crates/gift-ir/src/egraph.rs) | Fuel-Bounded E-Graph 等式饱和与同余闭包优化器（接入 `unified_kernel::UnionFind`） |
| **`gift-ir`** | [`crates/gift-ir/src/sccp_gvn_licm.rs`](../crates/gift-ir/src/sccp_gvn_licm.rs) | Wegman-Zadeck SCCP 稀疏条件常量传播、GVN 全局值编号与 LICM 循环不变量外提（接入 `unified_kernel`） |
| **`gift-ir`** | [`crates/gift-ir/src/sea_of_nodes_gcm.rs`](../crates/gift-ir/src/sea_of_nodes_gcm.rs) | Cliff Click Sea-of-Nodes 全局代码移动（Schedule-Early / Schedule-Late / 最小循环深度放置） |
| **`gift-ir`** | [`crates/gift-ir/src/liveness_layout.rs`](../crates/gift-ir/src/liveness_layout.rs) | 稀疏逆向活跃度分析（`.clone() -> move` 降级）+ Pettis-Hansen 基本块布局 + 64B 缓存行结构体紧排 |
| **`gift-ir`** | [`crates/gift-ir/src/polyhedral_vec.rs`](../crates/gift-ir/src/polyhedral_vec.rs) | 精确 `i128` GCD / Banerjee 仿射循环依赖分析 + 确定性 SLP 超字级并行向量化规划器 |
| **`gift-ir`** | [`crates/gift-ir/src/ipo_inliner.rs`](../crates/gift-ir/src/ipo_inliner.rs) | 确定性调用图 Tarjan SCC 分析 + 32 KiB L1i 预算跨过程内联器（IPO） |
| **`gift-ir`** | [`crates/gift-ir/src/structurizer.rs`](../crates/gift-ir/src/structurizer.rs) | 基于支配树与自然循环的 CFG-to-Structured-AST 结构化重构器 |
| **`gift-ir`** | [`crates/gift-ir/src/repr_synth.rs`](../crates/gift-ir/src/repr_synth.rs) | 纯意图表示合成器：自动机器位宽收窄（`synthesize_int_repr`）与确定性稳定线缆标签合成 |
| **`gift-typeck`** | [`crates/gift-typeck/src/jpi5.rs`](../crates/gift-typeck/src/jpi5.rs) | **`λ_GUA` #5 零证明税主类型推断（LIVE）**：`Multiplicity::{Zero, One, Omega}`、`PrincipalJudgment`、`infer_zero_tax_principal`（统一 HM + 多重性 + 精化 + AARA，接入 `unified_kernel::UnionFind`） |
| **`gift-effect`** | [`crates/gift-effect/src/persisted_cps.rs`](../crates/gift-effect/src/persisted_cps.rs) | **`λ_GUA` #4 CALM 三层自动 RTT 下界合成（LIVE）**：`CalmRttTier`、`classify_effect_label_tier`、`synthesize_calm_rtt_tier`（`0 RTT` 单调 / `0 RTT` 托管有界 / `>= 1 RTT` 协调屏障）+ Fence-Token CAS |
| **`gift-verify`** | [`crates/gift-verify/src/range_cert.rs`](../crates/gift-verify/src/range_cert.rs) | **`λ_GUA` #2 按需局部 CEGAR 紧致八角形域提升（LIVE）**：`OctagonZone`（`±x ± y <= c`）、`lift_cegar_octagon_refinement` + Wall 2 `VerifiedRange` `i128` 闭区间证书合成与核验 |
| **`gift-verify`** | [`crates/gift-verify/src/smtlib.rs`](../crates/gift-verify/src/smtlib.rs) · [`congruence_euf_arith.rs`](../crates/gift-verify/src/congruence_euf_arith.rs) | **`λ_GUA` #3 固定次数 `d` AARA 二项式基底 LP 代价语义（LIVE）**：`AaraBinomialPotential`、`AaraCostConstraint`、`verify_aara_binomial_cost_bound` + Nelson-Oppen / EUF（接入 `unified_kernel::UnionFind`） |
| **`gift-codegen`** | [`crates/gift-codegen/src/ssa_graph_color.rs`](../crates/gift-codegen/src/ssa_graph_color.rs) | **`λ_GUA` #1 SSA 弦图 `O(|V|+|E|)` LexBFS-PEO 精确着色（LIVE）**：`lex_bfs_peo`、`is_perfect_elimination_order`、`color_chordal_ssa_peo` + George-Appel IRC 迭代寄存器合并图着色（`regalloc.rs` 已压缩为 `249` LOC 兼容薄层） |
| **`gift-codegen`** | [`crates/gift-codegen/src/simd_native.rs`](../crates/gift-codegen/src/simd_native.rs) | x86-64 SSE2/AVX2（2B/3B VEX 编码）与 AArch64 NEON 128-bit 原生 SIMD 发射器 + SLP 降级桥 |
| **`gift-codegen`** | [`crates/gift-codegen/src/persisted_cps_emit.rs`](../crates/gift-codegen/src/persisted_cps_emit.rs) | 零堆 `#![no_std]` `PersistedCps` 可恢复状态机发射器（`GFCPS1\0\0` 魔数 + CRC-32 + Axiom A2 跨纪元迁移透镜） |
| **`gift-codegen`** | [`crates/gift-codegen/src/x86_64.rs`](../crates/gift-codegen/src/x86_64.rs) · [`elf64.rs`](../crates/gift-codegen/src/elf64.rs) · [`pe64.rs`](../crates/gift-codegen/src/pe64.rs) | 0-`rustc` x86-64 SysV/Win64 汇编器 + Linux ELF64 与 Windows PE32+（`.exe`）独立可执行文件发射器 |
| **`gift-codegen`** | [`crates/gift-codegen/src/aarch64.rs`](../crates/gift-codegen/src/aarch64.rs) · [`macho64.rs`](../crates/gift-codegen/src/macho64.rs) | 0-`rustc` AArch64 ARMv8-A 机器码发射器 + Linux AArch64 ELF64 与 macOS ARM64 Mach-O64 发射器 |
| **`gift-codegen`** | [`crates/gift-codegen/src/riscv64.rs`](../crates/gift-codegen/src/riscv64.rs) | 0-`rustc` RISC-V 64（`RV64IM`）机器码编码器 + Linux RV64 ELF64 发射器与结构校验器 |
| **`gift-codegen`** | [`crates/gift-codegen/src/wasm_emit.rs`](../crates/gift-codegen/src/wasm_emit.rs) | 零依赖确定性 WebAssembly 1.0（`.wasm`）二进制编译器 |
| **`gift-codegen`** | [`crates/gift-codegen/src/spirv_emit.rs`](../crates/gift-codegen/src/spirv_emit.rs) | 零依赖确定性 SPIR-V 1.6（`.spv`）计算着色器编译器与结构校验器 |
| **`gift-codegen`** | [`crates/gift-codegen/src/rust0_masterpiece.rs`](../crates/gift-codegen/src/rust0_masterpiece.rs) | 可选 9 遍 3-Zone 可弹射 Rust-0 代码生成器（去重 `5,106 -> 3,654` LOC）、Wall 2 `VerifiedRange` 证明擦除与 `R01`–`R16`（`10,000 bps`）静态质量审计器 |
| **`gift-codegen`** | [`crates/gift-codegen/src/rust_bindgen.rs`](../crates/gift-codegen/src/rust_bindgen.rs) · [`polyglot_bindgen.rs`](../crates/gift-codegen/src/polyglot_bindgen.rs) | Zone B/C Rust 2024 `GFABI1` 绑定（`rust_bindgen.rs`）与多语言确定性绑定（TypeScript `.d.ts` / Python 3.11+ `.py` / Wasm Component Model `.wit`） |
| **`gift-runtime`** | [`crates/gift-runtime/src/diff_oracle.rs`](../crates/gift-runtime/src/diff_oracle.rs) | `L2` 3 路逐比特差分等价预言机（未优化 `UpqVm` / 优化 `UpqVm` / 外部原生车道）+ 确定性 `ddmin` 反例最小化器 |

## 三、Clean Spec v1.0（`spec/`）权威规范清单

| 编号 | 权威文件（SSOT） | 核心主题 |
| :---: | :--- | :--- |
| `00` | [`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../spec/00_CONSTITUTION_AND_BOUNDARIES.md) | 宪法不变量、信任边界与诚实可判定性边界 |
| `01` | [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) | 21 词词法、LL(1) 文法与确定性格式化 |
| `02` | [`spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`](../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) | 类型系统、效应、相干性与静态语义 |
| `03` | [`spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md`](../spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md) | MVS-2A 内存模型、线性资源与结构化并发 |
| `04` | [`spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md`](../spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md) | 128-bit `UpqNode` / `GPQ-SSA` IR 与核心算法 |
| `05` | [`spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`](../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md) | 0-`rustc` Direct-IR 后端与目标平台 ABI |
| `06` | [`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../spec/06_VERIFICATION_AND_WALL2_TCB.md) | Wall 1/2 分层验证与 12 微核 TCB 架构 |
| `07` | [`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`](../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) | 17 项字节精确线协议与 ABI 接缝 |
| `08` | [`spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md`](../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md) | 工具链、测试、LSP 与零执行包管理 |
| `09` | [`spec/09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md`](../spec/09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md) | Star-11 工作区拓扑、性能预算与落地蓝图 |
| `A–C` | [`Appendix A`](../spec/appendices/A_REDTEAM_64_VECTORS_AND_BENCHMARKS.md) · [`Appendix B`](../spec/appendices/B_EXTENSION_24_ALGORITHMS_AND_DECIDE.md) · [`Appendix C`](../spec/appendices/C_REPO_REALITY_DELTA_94D27B90.md) | 64 向量红队清单、24 扩展算法、仓内实盘差距 |

> **架构深度研究与收敛文档**：[`docs/architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md`](./architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md)（`λ_GUA` 统一极简编译器代数与 Waves 14–19 减法收敛台账）、[`docs/architecture/COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md`](./architecture/COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md)（95 算法全宇宙台账）、[`docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md`](./architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md)（纯意图与编译器表示分离）与 [`docs/architecture/MULTI_TARGET_GOD_TIER_CODEGEN_STANDARD.md`](./architecture/MULTI_TARGET_GOD_TIER_CODEGEN_STANDARD.md)（多目标代码生成质量标准），统一索引于 [`docs/architecture/README.md`](./architecture/README.md)。

## 四、`v0.3 -> v1.0` 现行诚实缺口总览（同步自 `OPEN_GAPS.md`）

以下 6 项为 `v0.2.0` 之后的诚实演进缺口（完整细节与验证边界见 [`OPEN_GAPS.md`](../OPEN_GAPS.md)）：

| Gap ID | 目标版本 | 摘要 |
| :--- | :---: | :--- |
| **`GAP-V3-01`** | `v0.3` | CI 中接入真实锁定版本 Z3 / cvc5 外部求解器运行与 `gift-verifier` 端到端证书复验 |
| **`GAP-V3-02`** | `v0.3` | Stage-2 自举编译器编译（9 份 `compiler/zone_*/*.gift`）及 Stage-2 vs Stage-3 逐 bit 固定点复现 |
| **`GAP-V3-03`** | `v0.3` | 原生后端指令调度全量接通与多目标寄存器分配端到端集成（`ssa_graph_color.rs` LexBFS-PEO 精确着色与 George-Appel IRC 已在 `v0.2.0` 实装，`regalloc.rs` 保留兼容薄层，需保持 `gift-mk-mach-*` 可检） |
| **`GAP-V3-04`** | `v0.4` | `bin/gift-ops` 全部 9 个子命令接入生产级持久化存储、注册表发布与实时遥测后端 |
| **`GAP-V1-01`** | `v1.0` | ARM64、RISC-V 64 与 Windows MSVC 实机/CI 交叉验证（`aarch64.rs` + `macho64.rs`、`riscv64.rs`、`pe64.rs` 发射器已在 `v0.2.0` 实装，待跨平台实机 CI 覆盖） |
| **`GAP-V1-02`** | `v1.0` | 外部 KMS/HSM 签名、Sigstore/Rekor 透明日志接入与 `v1.0.0` 线协议冻结（[`STABILITY.md`](../STABILITY.md)） |

## 五、历史 `v0.1` 演进背景说明

本仓 [`docs/adr/`](./adr/README.md)（`ADR-056..075` 与 `superseded/`）、[`docs/spec/`](./spec/README.md) 及 [`docs/archive/`](./archive/00_ARCHIVE_INDEX.md) 完整保留了 Gift `v0.1` 时代的设计演进记录。上述历史资料**仅作演进溯源与决策背景参考**；所有已退役的 `v0.1` 组件均已由本表第二节的 `v0.2.0` Star-11 27-Crate 工作区取代。
