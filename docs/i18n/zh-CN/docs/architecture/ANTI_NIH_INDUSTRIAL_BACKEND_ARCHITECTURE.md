> **语言**: [English](../../../../architecture/ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md) | **简体中文**

# Gift 双轨反重复造轮子（Anti-NIH）工业级后端架构

> 本文档记录跨三二进制工具链（`giftc`、`gift-verifier`、`gift-ops`）的 4 层轮子隔离（4-Tier Wheel Quarantine）与双轨反重复造轮子（Anti-NIH）后端设计。当前 Feature 解析状态见[编译器清单](../../../../../bin/giftc/Cargo.toml)与[代码生成清单](../../../../../crates/gift-codegen/Cargo.toml)。禁用某个包的默认 Feature 不会自动禁用其依赖边的默认 Feature，除非对应依赖边显式关闭。证书与差分校验覆盖范围见[信任边界](../../TRUST_BOUNDARY.md)。

- **文档编号**：`GIFT-ARCH-DUAL-LANE-ANTI-NIH-2026` · **设计基线**：`v0.2.0`（4 层轮子隔离与双轨后端）
- **架构层级**：工程架构规范（`docs/architecture/`）
- **规范性词汇**：RFC 2119 / RFC 8174（`MUST`、`MUST NOT`、`SHALL`、`SHOULD`、`MAY`）
- **权威交叉引用**：
  - 工作区清单与 Crate 拓扑（SSOT）：[`Cargo.toml`](../../../../../Cargo.toml) · [`ARCHITECTURE.md`](../../ARCHITECTURE.md)
  - 核心宪法与直接 IR ABI：[`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [`spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`](../../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md)
  - 安全与 6 层运行时栈：[`SECURITY_AND_THREAT_MODEL.md`](../reference/SECURITY_AND_THREAT_MODEL.md)
  - 10 大行业零关键字域架构（`D01`–`D10`）：[`docs/domains/README.md`](../domains/README.md)
  - 编译器代数与多目标质量：[`UNIFIED_MINIMAL_COMPILER_ALGEBRA.md`](UNIFIED_MINIMAL_COMPILER_ALGEBRA.md) · [`MULTI_TARGET_CODEGEN_STANDARD.md`](MULTI_TARGET_CODEGEN_STANDARD.md)
  - Rust-0 代码生成与弹射 Zone C 轮子：[Rust-0 代码生成标准](RUST0_MASTERPIECE_CODEGEN_STANDARD.md) · [`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) · [`CODEGEN_AND_TARGETS.md`](../guides/CODEGEN_AND_TARGETS.md)

## 1. 架构动因：4 层轮子隔离与双墙分离

构建生产级编译器面临一对结构性张力：

1. **可审计性与验证独立性**要求一个极小、零依赖、`#![no_std]`、`#![forbid(unsafe_code)]` 的可信计算基（TCB），能够在物理隔离（air-gapped）环境中独立核验产物，而不信任任何外部 Crate 或编译器后端。
2. **工业级代码生成、工具链与生态质量**依赖于数十年生产锤炼的工程沉淀，包括指令选择（`ISLE`）、寄存器分配（`regalloc2`）、Wasm 二进制编码与校验、等式饱和（E-Graph）、密码学哈希、LSP 协议类型、CLI 体验以及运行时生态 Crate。

在 Gift 内部从零重写 LLVM、Cranelift、`egg`、`wasm-encoder` 或 `lsp-types` 违背反重复造轮子（Anti-NIH）纪律并导致维护面膨胀；反之，若任由外部 Crate 渗入 Wall-2 独立验证器，则会摧毁物理隔离可审计性并撑大 TCB。

Gift 通过与三二进制切分（`giftc` Wall-1 编译器/LSP/MCP、`gift-verifier` Wall-2 独立验证器、`gift-ops` Wall-1 SRE/供应链控制面）对齐的 **4 层轮子隔离（4-Tier Wheel Quarantine）** 化解这一张力：Tier 0 Wall-2 零依赖 TCB、Tier 1 物理隔离直接自举发射器、Tier 2 默认启用的 Wall-1 工业级编译与工具链轮子、Tier 3 Zone C `21/21` 效应裁剪弹射运行时轮子。解析后的精简构建档位记录于[工具链参考](../reference/TOOLCHAIN.md)。Wall-2 严格保持零第三方依赖、全库 `#![no_std]`、`#![forbid(unsafe_code)]` 以及 `src/` 下零内联 `#[cfg(test)]` 代码。

```text
   +-----------------------------------------------------------------------+
   | Wall 1 Tooling & Front-End (Tier 2 Default Industrial Wheels)         |
   | gift-lsp:   lsp-types + serde_json + serde (LSP 3.17 & 8-tool MCP)    |
   | gift-ops:   serde + toml (6-Way DDC, PITR, SPDX/CDX SBOM, Probes)     |
   | giftc CLI:  clap + miette (3-way exit codes 0/1/2, --llm-compact)     |
   +-----------------------------------+-----------------------------------+
                                       |
                                       v
   +-----------------------------------------------------------------------+
   | Unified Single-Entry Middle-End (gift-ir::pass_manager::PassManager)  |
   | Deterministic BTreeMap-only pipeline + UW PLSE `egg` E-Graph + `blake3`|
   +-------------------+---------------------------+-----------------------+
                       |                           |                       |
                       v                           v                       v
   +--------------------------+  +------------------------------+  +---------------------------+
   | TIER 1: Bootstrap Lane   |  | TIER 2A: Industrial Wheels   |  | TIER 2B + TIER 3: Rust-0  |
   | (direct target emitters) |  | (Enabled by Default)         |  | (giftc eject -> Rust 2024)|
   |                          |  | • Native multi-arch:         |  | • range_cert + structurizer|
   | gift-codegen in-house:   |  |   cranelift-{codegen,        |  |   + rust0_masterpiece     |
   | x86_64, aarch64,         |  |   frontend,module,object} +  |  |   (10,000 bps R01-R16)    |
   | riscv64, wasm_emit,      |  |   target-lexicon + object    |  | • rustc -C opt-level=3    |
   | spirv_emit               |  |   (ISLE + regalloc2)         |  | • Tier 3 Zone C runtime:  |
   |                          |  | • Wasm32 lane:               |  |   21/21 effect-pruned     |
   |                          |  |   wasm-encoder + wasmparser  |  |   Zone C runtime wheels   |
   |                          |  |   (footprints: BENCHMARKS)   |  |                           |
   +-------------+------------+  +--------------+---------------+  +-------------+-------------+
                 |                              |                                |
                 +------------------------------+--------------------------------+
                                                | (untrusted artifact + GFC3-v1 cert)
  ══════════════════════════════════════════════╪════════ WALL 1 / WALL 2 BOUNDARY ═════════════
                                                v
   +-----------------------------------------------------------------------+
   | TIER 0: Air-Gapped Wall 2 TCB (0 External Deps, Air-Gapped)           |
   | gift-tcb-core (0 ext deps, #![no_std], #![forbid(unsafe_code)])      |
   | + 12 tcb/gift-mk-* micro-kernels + tcb/gift-verdict-mux               |
   | + bin/gift-verifier (standalone binary; footprints in BENCHMARKS.md)  |
   | Checks Tier 1, Tier 2A, and Tier 2B outputs identically               |
   +-----------------------------------------------------------------------+
```

**核心分离原则。** Gift 自有前端、IR、优化契约、直接发射器、Rust-0 极简可审计子集综合器、6 层运行时栈与独立 Wall-2 核验器；选定后端与工具通过 Wall-1 Feature 门禁复用生态组件。当前依赖闭包见[构建档位](../reference/TOOLCHAIN.md)，十大行业（`D01`–`D10`）如何在零新增全局关键字的前提下穿越这四层编译见[`docs/domains/README.md`](../domains/README.md)。

## 2. Tier 0：物理隔离 Wall-2 独立可信计算基（`gift-tcb-core` + `tcb/` + `gift-verifier`）

Tier 0 是约束全部编译器与代码生成通道信任边界的独立核验孤岛。在 Wall-1 中默认启用工业级轮子栈 **MUST NOT** 改变 Tier 0 的任何一条依赖边。

### 2.1 硬性结构约束

`crates/gift-tcb-core`、全部 13 个 `tcb/*` Crate 以及 `bin/gift-verifier` **MUST** 满足以下每一项宪法级不变量（硬性上限维护于 [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md)；实时实测 SLOC 见 [`SYSTEM_SNAPSHOT.md`](../generated/SYSTEM_SNAPSHOT.md#workspace-topology)；实测二进制体积见 [`BENCHMARKS.md`](../../BENCHMARKS.md)）：

| 约束维度 | 宪法级要求 | 权威验证归属 |
| :--- | :--- | :--- |
| **外部依赖** | 全部 15 个 Wall-2 Crate 严格 `0` 外部依赖 | `just dag`（工作区 DAG 校验器） |
| **Wall 2 TCB 硬安全不变量** | 硬安全不变量（`0` 外部依赖、`#![no_std]` 库、`#![forbid(unsafe_code)]`、`0` 内联测试；零任意 SLOC 上限） | `just sloc`（`scripts/check_tcb_sloc.py`）· [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) |
| **测试与源码分离** | Wall-2 `src/` 内 `0` 行内联 `#[cfg(test)]`（所有测试隔离于 `tests/`） | [`spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md`](../../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md) |
| **验证器二进制体积** | 独立物理隔离 CLI（自 `giftc` 起 `0` 依赖路径） | [`BENCHMARKS.md`](../../BENCHMARKS.md) · [`bin/gift-verifier`](../../../../../bin/gift-verifier) |
| **标准库与安全性** | 所有库 Crate `#![no_std]` + 每个根模块 `#![forbid(unsafe_code)]` | `just dag` |
| **确定性** | 零挂钟、零随机源、零哈希加盐遍历（仅 `i256` 与 SHA-256） | [`crates/gift-tcb-core`](../../../../../crates/gift-tcb-core) |

### 2.2 后端无关核验与微内核拓扑

独立核验是与任何发射器解耦的边界。当前 `gift-verifier --verify-gfc3` 执行 Gate 1；`--gates` 列出核验器清单，`--self-test` 运行合成夹具。将 Gate 2–4 对外暴露并接入端到端发射产物追踪于 [GAP-V3-01](../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10)。详见[验证器参考](../reference/CLI_REFERENCE.md#gift-verifier-options)。

### 2.3 证据格与隔离规则

1. **严格证据全序**：`EvidenceLevel` 强制 `Trust (0) < Dst (1) < Proven (2)`。任何 Wall-1 发射器或轮子 **MAY** 不得擅自提升产物的证据等级；仅 Tier 0 独立核验可签发 `Proven`。
2. **无环依赖隔离**：任何 Wall-1 工业轮子（`cranelift-*`、`target-lexicon`、`object`、`wasm-encoder`、`wasmparser`、`egg`、`blake3`、`lsp-types`、`serde`、`serde_json`、`toml`、`clap`、`miette`）以及任何 Tier 3 Zone C 运行时轮子 Crate **MUST NOT** 出现在 `gift-tcb-core`、`tcb/*` 或 `bin/gift-verifier` 的传递依赖图中。

## 3. 统一单入口 `PassManager` 与中端轮子（`gift-ir`）

本架构在 `UpqModule` 与 `UpqFunctionArena` 上定义共享优化序列。[现行 CLI](../../../../../bin/giftc/src/main.rs) 通过统一优化驱动调用各优化阶段。下文 `PassManager` 模型描述目标调度接口与顺序约束。

### 3.1 中端与密码学轮子（默认启用）

`crates/gift-ir` 默认启用 `industrial-wheels`：

```toml
[features]
default = ["industrial-wheels"]
industrial-wheels = ["dep:egg", "dep:blake3"]
```

- **UW PLSE `egg`（`0.9`）**：驱动 Stage 4（`egraph`）中燃料有界的 E-Graph 等式饱和与代数重写提取，替代手工同余闭合，同时保持确定性代价提取。
- **`blake3`（`1.5`）**：在 Wall-1 内部为 IR 产物、增量缓存键和确定性摘要提供高吞吐密码学内容哈希（Wall-2 TCB 继续使用内部零依赖 `#![no_std]` SHA-256 实现）。
- **物理隔离回退**：使用 `--no-default-features` 构建 `gift-ir` 可干净关闭 `egg` 与 `blake3`，满足零依赖自举环境。

### 3.2 确定性规范管线

`PassManager` 严格使用 `BTreeMap` / `BTreeSet`（零 `HashMap` 遍历）按固定、燃料有界的顺序执行以下 Pass：

| 阶段 | 模块（`crates/gift-ir/src/`） | 核心职责 | 下游消费者 |
| :--- | :--- | :--- | :--- |
| 1 | `cytron_ssa` | 支配边界与极小 SSA 构造 | 全部通道 |
| 2 | `sccp_gvn_licm` | 稀疏条件常量传播、GVN、LICM | 全部通道 |
| 3 | `alias_escape_sroa` | 逃逸分析与聚合体标量替换（失败关闭 `SroaRejectReason`） | 全部通道 |
| 4 | `egraph` | 燃料有界等式饱和与代数化简（默认 `egg`） | 全部通道 |
| 5 | `loop_opt` | 自然循环规范化、循环外提（unswitching）与强度削减 | 全部通道 |
| 6 | `polyhedral_vec` | 多面体 / SLP 向量化规划 | Tier 1、Tier 2A |
| 7 | `sea_of_nodes_gcm` | 全局代码移动与早/晚调度放置 | 全部通道 |
| 8 | `ipo_inliner` | 有界代码体积预算下的过程间调用图内联 | 全部通道 |
| 9 | `jump_table_match` | 稠密 `match` 分支向跳转表降级 | 全部通道 |
| 10 | `liveness_layout` | 活跃区间与缓存行字段排布 | Tier 1、Tier 2B |
| 11 | `repr_synth` | 自动位宽与稳定线协议标签表征综合 | 全部通道 |
| 12 | `structurizer` | 基于支配/后支配树的 CFG-to-AST 结构化重建（`IfElse`、`WhileLoop`、失败关闭 `IrreducibleFallback`） | Tier 1（`wasm_emit`）、Tier 2A（`wasm-wheels`）、Tier 2B（`rust0_masterpiece`） |

### 3.3 可观测性对称与档位门禁

- 每个 Pass **MUST** 支持确定性 IR 快照发射与结构化 Pass 统计，使任意跨通道分歧均可二分定位至单个 Pass。
- `PassManager` 暴露显式优化档位（`O0` 诊断 / `O2` 均衡 / `O3` 发布），且不改变语义陷阱行为（`R-01..R-03`）。

## 4. Tier 1：直接发射器

直接发射器在产物生成阶段无需调用外部 Rust 编译器即可直接生成原生二进制、Wasm 与 SPIR-V。其自身构建期依赖闭包取决于选定的包 Feature。详见[直接发射器包档位](../reference/TOOLCHAIN.md#2-构建特性配置wall-1-双通道-vs-wall-2-零依赖)。

### 4.1 目标发射器与原生后端优化

- **原生 ISA 发射器**：`x86_64.rs`（通过 `elf64.rs` 生成 ELF64、通过 `pe64.rs` 生成 PE64）、`aarch64.rs`（ELF64 / 通过 `macho64.rs` 生成 Mach-O）、`riscv64.rs`（ELF64）。
- **可移植与 GPU 发射器**：`wasm_emit.rs`（Wasm32 1.0 二进制）、`spirv_emit.rs`（SPIR-V 计算/着色器二进制）。
- **共享降级**：`ssa_graph_color.rs`（LexBFS-PEO 弦图 SSA 寄存器分配）、`isel_sched.rs`、`simd_native.rs`。
- **机器级优化**：比较-分支融合（`cmp`+`jcc` / `CMP #imm12`+`B.cond` / RISC-V B-type）、短立即数与 `LEA` 三地址指令选择、条件选择降级（`CMOVcc` / `CSEL`）、尾调用消除（TCE）、叶函数栈帧省略以及 Wasm `local.tee` 栈机折叠。

### 4.2 经验证的紧凑度基线（`02_fib_compute.gift`）

基于 `examples/v1_showcase/02_fib_compute.gift`（递归斐波那契，逐比特一致退出码 `42`，由 `gift-codegen` 端到端一致性测试套件强制校验）：

| 目标平台 | 经验证输出体积 | 门禁 / 预算 | 显著缩减 |
| :--- | :--- | :--- | :--- |
| **Wasm32 1.0**（`wasm-encoder` + `wasmparser` / `wasm_emit.rs`） | **`163 B`** | `< 16 KiB`（严格门禁 `<= 252 B`） | `252 B -> 163 B`（`-35.3%`） |
| **Linux x86-64 ELF64**（`x86_64.rs`） | **`4,369 B`** | `<= 4,513 B`（`.text <= 417 B`） | `4,513 B -> 4,369 B`（`-144 B`，`.text -34.5%`） |
| **AArch64 ELF64**（`aarch64.rs`） | **`4,484 B`** | `< 6 KiB` | `4,608 B -> 4,484 B`（`-124 B`） |

### 4.3 Tier 1 的诚实工程上限

Tier 1 有意定位为紧凑、确定性的自举与边缘通道，**不**试图在极端寄存器压力下复制工业级寄存器合并、全量自动向量化或特定微架构调度表。生产负载默认走 Tier 2。

## 5. Tier 2 与 Tier 3：完整反重复造轮子（Anti-NIH）工业级轮子栈（默认启用）

双轨反重复造轮子（Anti-NIH）架构将完整工业级轮子栈在 Wall-1 Tier 2 编译器与工具链 Crate 中设为**默认启用**，同时将 Tier 3 Zone C 运行时依赖严格隔离于弹射后的 `host_runtime` 工作区，确保所有轮子严格位于 Wall-2 TCB 之外。

### 5.1 完整 4 层轮子清单

| 层级与子系统 | Crate 列表 | 默认 Feature | 默认启用的工业级轮子 |
| :--- | :--- | :--- | :--- |
| **Tier 0 · Wall-2 TCB（物理隔离）** | `gift-tcb-core`、12 个 `tcb/gift-mk-*`、`gift-verdict-mux`、`bin/gift-verifier` | *(无)* | **严格 `0` 外部依赖**（库 Crate 全量 `#![no_std]`，`src/` 内 `0` 内联测试） |
| **Tier 1 · 直接自举发射** | `crates/gift-codegen`（`--no-default-features`） | *(无)* | 自研直接发射器（`x86_64`、`aarch64`、`riscv64`、`wasm_emit`、`spirv_emit`） |
| **Tier 2A · 原生多架构后端** | `crates/gift-codegen` | `cranelift-backend` | Bytecode Alliance `cranelift-codegen`（`0.116`）、`cranelift-frontend`（`0.116`）、`cranelift-module`（`0.116`）、`cranelift-object`（`0.116`）、`target-lexicon`（`0.13`）、`object`（`0.36`） |
| **Tier 2A · Wasm32 通道** | `crates/gift-codegen` | `wasm-wheels` | Bytecode Alliance `wasm-encoder`（`0.225`）、`wasmparser`（`0.225`） |
| **Tier 2 · 中端与密码学哈希** | `crates/gift-ir` | `industrial-wheels` | UW PLSE `egg`（`0.9`）E-Graph、`blake3`（`1.5`） |
| **Tier 2 · LSP 协议与线格式** | `crates/gift-lsp` | `industrial-lsp` | `lsp-types`（`0.97`）、`serde_json`（`1`）、`serde`（`1`） |
| **Tier 2 · 运维与清单** | `crates/gift-ops-core` | `industrial-ops` | `serde`（`1`）、`toml`（`0.8`） |
| **Tier 2 · 编译器 CLI 与诊断** | `bin/giftc` | `industrial-cli` | `clap`（`4`, `derive`）、`miette`（`7`, `fancy`） |
| **Tier 3 · Zone C 弹射运行时** | `giftc eject`（`sota_wheels_synth.rs`） | Zone C 轮子注入 | `host_runtime/Cargo.toml` 中 **21/21** 效应裁剪 Zone C Crate |

### 5.2 Lane 2A：原生多架构后端 —— Bytecode Alliance Cranelift

`crates/gift-codegen` 默认同时启用 Cranelift 与 Wasm 工业级轮子：

```toml
[features]
default = ["cranelift-backend", "wasm-wheels"]
cranelift-backend = [
    "dep:cranelift-codegen",
    "dep:cranelift-frontend",
    "dep:cranelift-module",
    "dep:cranelift-object",
    "dep:target-lexicon",
    "dep:object",
]
wasm-wheels = ["dep:wasm-encoder", "dep:wasmparser"]
```

- **CLI 目标**：`--target cranelift`（x86-64）、`--target cranelift-aarch64`（AArch64）与 `--target cranelift-riscv64`（RISC-V 64）。
- **Cranelift + `object` 提供的核心能力**：
  - **ISLE**（Instruction Selection / Lowering Expressions）跨 `x86_64`、`aarch64`、`riscv64` 的项重写指令选择。
  - **`regalloc2`** 工业级 SSA 寄存器分配器，支持活跃区间切分、合并与溢出槽复用。
  - 通过 `cranelift-object`、`target-lexicon` 与 `object` 输出并检查标准可重定位目标文件，无需引入 LLVM C++ 工具链依赖。
- **降级边界**：消费经 `PassManager` 优化后的 `UpqModule` GPQ-SSA 函数，通过 `cranelift-frontend::FunctionBuilder` 将每个基本块降级为 CLIF IR，并通过 `cranelift-module` / `cranelift-object` 发射标准目标文件。
- **强制语义保持（`R-01..R-03`）**：
  - **R-01（整数溢出）**：将 `OverflowPolicy::TrapOnOverflow`、`Saturating` 与 `WrappingExplicit` 显式降级为精确的 CLIF 溢出检查或回绕指令，永不依赖未定义有符号溢出。
  - **R-02（规范 NaN）**：在可观测比特边界强制 IEEE-754 静默 NaN 规范化（`f64` 为 `0x7FF8_0000_0000_0000`，`f32` 为 `0x7FC0_0000`）。
  - **R-03（规范陷阱码）**：将 Gift `TrapCode`（`0x0010..=0x0015`）确定性映射至 CLIF `TrapCode::user(...)`，确保运行时陷阱诊断与 Tier 1 及 `UpqVm` 完全一致。

### 5.3 Wasm32 工业级轮子通道（`wasm-encoder` + `wasmparser`）

默认启用的 `wasm-wheels` Feature 将 Bytecode Alliance `wasm-encoder`（`0.225`）与 `wasmparser`（`0.225`）配对使用：

- **规范兼容编码**：直接通过 `wasm-encoder` 发射规范 Wasm32 1.0 段（type、function、export、code），消除手工 LEB128 与段帧漂移。
- **Wasm 结构校验。** 发射器调用其[结构校验器](../../../../../crates/gift-codegen/src/wasm_emit.rs)；启用 `wasm-wheels` 后该路径还会追加调用 `wasmparser::validate`。独立机器核验器拥有各自独立的证据边界。
- **经验证的紧凑度**：在 `examples/v1_showcase/02_fib_compute.gift` 上产出 **`163 B`** 经校验 Wasm32 模块。

### 5.4 工具链、LSP、运维与 CLI 轮子（`gift-lsp`、`gift-ops-core`、`giftc`）

- **`gift-lsp`（`industrial-lsp`，默认启用）**：使用 `lsp-types`（`0.97`）+ `serde_json`（`1`）+ `serde`（`1`）提供规范精确的 LSP 3.17 类型与 8 工具 MCP 2.0 JSON-RPC 序列化。
- **`gift-ops-core`（`industrial-ops`，默认启用）**：使用 `serde`（`1`）+ `toml`（`0.8`）支撑 MVS 包解析、6 路 DDC、GDPR PITR、SBOM 与 SRE 探针运维。
- **`bin/giftc`（`industrial-cli`，默认启用）**：使用 `clap`（`4`, `derive`）进行结构化 CLI 参数解析与帮助生成，使用 `miette`（`7`, `fancy`）输出带源码 Span 标注的富诊断，并与 `--llm-compact` 协同工作。

### 5.5 Lane 2B：可弹射 Rust-0 极简可审计子集（`giftc eject`）与 Tier 3 Zone C 运行时

Lane 2B 发射独立、人类可读的三区制无环 Rust 2024 工作区，并将最终原生优化（内联、SIMD 自动向量化、PGO/LTO、目标微架构调优）委托给 **`rustc -C opt-level=3`（LLVM）**。

Gift 的自研验证与降级 Pass 在调用 `rustc` *之前* 全部执行完毕：

1. **证明驱动区间综合（`crates/gift-verify/src/range_cert.rs`）**：
   - 在 `UpqFunctionArena` 上执行确定性、失败关闭的 `i128` 闭区间传播（由 `gift_ir::unified_kernel::ClosedInterval` 支撑）。
   - 仅当标量区间不足以消解关系边界时，按需触发局部 CEGAR 紧致八边形精化（`±x ± y <= c`，燃料上限 `DEFAULT_OCTAGON_FUEL = 4_096`，最多 `24` 个变量）。
   - 发射域隔离哈希（`GFC3-RNG-V1`）的 `VerifiedRange` 证书。
2. **结构化控制流重建（`crates/gift-ir/src/structurizer.rs`）**：
   - 基于 `DomTree` 支配树、直接后支配汇合点检测与自然循环分析，从扁平 GPQ-SSA CFG 重建惯用 `IfElse` 与 `WhileLoop` AST。
   - 遇不可约 CFG 时通过 `StructuredResult::IrreducibleFallback` 失败关闭，绝不发射不健全控制流。
3. **零开销 Rust-0 综合与证明擦除（`crates/gift-codegen/src/rust0_masterpiece.rs`）**：
   - 在 `#![forbid(unsafe_code)]`、零 `#[allow(...)]` 与确定性 `BTreeMap` 顺序下执行 9 趟三区制发射器。
   - **Rust 算术发射**遵循 [Rust-0 证据边界](RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary)。
   - **16 项静态质量门禁（`R01–R16`）**：`audit_rust0_masterpiece` 在落盘前强制达成 `10,000 bps`（`16/16` 规则），目标在 `rustc --edition 2024 -C opt-level=3 -D warnings` 与 `clippy::pedantic` 下实现 `0` 警告。
4. **Tier 3 效应裁剪 Zone C 运行时（`crates/gift-codegen/src/sota_wheels_synth.rs`）**：
   - 依据静态能力/效应行将 **21/21 效应裁剪 Zone C Crate** 严格注入 `host_runtime/Cargo.toml`（Zone C）——仅引入程序实际效应所需的 Crate——同时保持 `core_domain`（Zone A/B）零外部依赖与 `#![forbid(unsafe_code)]`。

## 6. 跨通道对比与选型矩阵

| 维度 | Tier 0：Wall-2 TCB | Tier 1：自举通道 | Tier 2A：Cranelift 与 Wasm 轮子 | Tier 2B + Tier 3：Rust-0（`giftc eject`） |
| :--- | :--- | :--- | :--- | :--- |
| **Crate / 入口** | `gift-tcb-core` + 12 `tcb/gift-mk-*` + `gift-verifier` | `gift-codegen --no-default-features` | `gift-codegen`（默认：`cranelift-backend` + `wasm-wheels`） | `giftc eject` -> `rustc`（LLVM） |
| **外部依赖** | 严格 **`0`**（`#![no_std]`，物理隔离） | **`0`**（物理隔离自举） | 6 个 Cranelift/`object` + 2 个 Wasm Bytecode Alliance Crate | `rustc`/LLVM + **21/21** 效应裁剪 Zone C Crate |
| **核心定位** | 独立验证孤岛 | 直接发射 ELF、PE、Mach-O、Wasm 与 SPIR-V | Cranelift 目标文件发射与特性门控 Wasm 校验 | 可审计 Rust 2024 弹射与宿主编译 |
| **代码生成引擎** | 不适用（仅核验器） | 自研发射器 + LexBFS-PEO | `ISLE` + `regalloc2` + `wasm-encoder` / `wasmparser` | `range_cert` + `structurizer` + `rust0_masterpiece` + LLVM `-O3` |
| **测量归属** | [TCB SLOC](../generated/SYSTEM_SNAPSHOT.md#workspace-topology) | [产物实测](../../BENCHMARKS.md) | [产物实测](../../BENCHMARKS.md) | 以锁定版本宿主 Rust 构建实测为准 |
| **当前核验范围** | [独立证书入口](../../TRUST_BOUNDARY.md) | [真实产物核验缺口](../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10) | [真实产物核验缺口](../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10) | [当前 Rust-0 检查](RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary) |

**差分等价律**：对于任意确定性 Zone A/B 程序，其执行结果（`Return` 与 `Trap` 终态）及规范陷阱码（`0x0010..=0x0015`）**MUST** 在 `UpqVm`、Tier 1、Tier 2A（Cranelift / Wasm32）与 Tier 2B（`rustc -C opt-level=3`）之间逐比特一致。任何分歧均属 P0 编译器缺陷。

## 7. 统一证明层级边界（`T0`–`T3`）与威胁模型

Gift 严格区分 **`T0` 线协议常量一致性**（自动化逐字节 Rust-to-Lean 常量校验）、**`T1` 抽象形式模型**（Lean 4）、**`T2` 单产物核验器与 `--verify-diff`**（Wall-2 与 `UpqVm`）、**`T2.5` 跨提取 TCB 等价性**，以及 **`T3` 机器核验端到端后端精化**（当前**未闭合**；绝不对 Tier 1、Cranelift `ISLE`/`regalloc2`、Wasm 或 `rustc`/LLVM 宣称 `T3`）。详见 [`VERIFICATION_AND_PROOF_MATRIX.md §2`](../concepts/VERIFICATION_AND_PROOF_MATRIX.md#2-四级证据分类法t0t3双调节器可观测性与-16-单元闭环)、[`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md)、[`SECURITY_AND_THREAT_MODEL.md`](../reference/SECURITY_AND_THREAT_MODEL.md) 与 [`OPEN_GAPS.md`](../../OPEN_GAPS.md)。

### 7.1 未经验证后端代码的显式威胁模型与缓解措施

由于 `T3` 认证精化尚未达成，`egg`、Tier 1、Cranelift（`ISLE`/`regalloc2`）或 LLVM（`rustc -C opt-level=3`）中的误编译或重写缺陷理论上仍可能破坏语义保持。Gift 通过纵深防御而非假装风险为零来缓解该威胁：

1. **独立核验。** `giftc build` 仅发射非可信产物；请使用独立的 `gift-verifier` 二进制执行 [§2.2](#22-后端无关核验与微内核拓扑) 中的证书核验路径。[信任边界](../../TRUST_BOUNDARY.md)定义了每类产物的证据要求。
2. **优化差分校验。** `--verify-diff` 在 `UpqVm` 中对比优化前后的模块执行结果；原生与跨后端对比需按 [GAP-V3-03](../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10) 执行独立目标运行。
3. **依赖隔离。** [Wall-2 Crate 依赖图与 SLOC 门禁](../../TRUST_BOUNDARY.md)独立于 Wall-1 Feature 选择强制守卫验证器的信任边界。
