> **语言**: [English](../../../ARCHITECTURE.md) | **简体中文**

# Gift 系统架构

> **非规范性中文参考译本**：本文件对应规范性英文原件 [`ARCHITECTURE.md`](../../../ARCHITECTURE.md)。如存在表述差异，以规范性英文原件为准。

本文档定义了 Gift 工作区（[`Cargo.toml`](../../../Cargo.toml)）的编译器、运行时、验证与领域架构。各 crate 的实时依赖、锁文件包总数与 Wall-2 SLOC 计数由 [`docs/generated/SYSTEM_SNAPSHOT.md`](../../generated/SYSTEM_SNAPSHOT.md) 确定性投影生成，本文不再重复列举。

## 1. 双墙信任边界（Wall 1 vs. Wall 2）

Gift 将其 27 个 crate 的工作区物理划分为两道气隙隔离的信任墙，由 [`scripts/check_star11_dag.py`](../../../scripts/check_star11_dag.py)（`just dag`）与 [`scripts/check_tcb_sloc.py`](../../../scripts/check_tcb_sloc.py)（`just sloc`）机械强制执行：

- **Wall 1 — 不可信编译器、求解器、运行时与运维（`12` 个 crate）**：前端解析（`crates/gift-syntax`）、共享的 128 位 GPQ-SSA 中间表示 `UpqNode` IR 与优化遍（`crates/gift-ir`）、类型/内存/效应/SMT 验证降级（`crates/gift-typeck`、`crates/gift-mem`、`crates/gift-effect`、`crates/gift-verify`，含可选外部 SMT/Z3 求解器桥接）、多目标代码生成（`crates/gift-codegen`）、确定性虚拟机运行时（`crates/gift-runtime`）、LSP/MCP 服务器（`crates/gift-lsp`）、运维核心（`crates/gift-ops-core`）及开发者 CLI（`bin/giftc`、`bin/gift-ops`）。Wall 1 可在 [`Cargo.lock`](../../../Cargo.lock) 中经由显式 Cargo feature gate 启用经过审计的第三方依赖。
- **Wall 2 — 独立验证可信计算基（TCB）（`15` 个 crate，`0` 外部依赖）**：`crates/gift-tcb-core`（`#![no_std]`，依赖出度为 `0`，`GFC3-v1` 证明检查器）、`12` 个 `#![no_std]` 领域微内核（`tcb/gift-mk-*`）、`tcb/gift-verdict-mux`（`#![no_std]` 四门故障关闭多路复用器）以及独立 CLI `bin/gift-verifier`。Wall 2 不接受任何来自 Wall 1 的入边，不引入任何第三方 crate，强制 `#![forbid(unsafe_code)]`，且强制执行 `src/` 零内联 `#[cfg(test)]` 与零任意 LOC/SLOC 上限（[`TRUST_BOUNDARY.md`](TRUST_BOUNDARY.md)）。

```text
Wall 1 (Untrusted Compiler, SMT/Z3 & Runtime)     Wall 2 (Isolated TCB Island, 0 External Deps)
=============================================     =============================================
bin/giftc ──> crates/gift-{syntax,typeck,         bin/gift-verifier
               mem,effect,verify,codegen,            ├──> tcb/gift-verdict-mux (#![no_std])
               runtime,lsp} ──> gift-ir              ├──> 12 x tcb/gift-mk-*   (#![no_std])
bin/gift-ops ─> gift-ops-core ─> gift-ir             └──> crates/gift-tcb-core (#![no_std], out=0)
                     │                                                ▲
                     └──── Untrusted Artifact + GFC3-v1 Cert ─────────┘
                     (Zero Cargo dependency edges cross from Wall 1 into Wall 2)
```

## 2. 六层运行时栈

Wall 1 运行时（`crates/gift-runtime`）组织为严格无环的六层栈，将机密内存卫生、操作系统能力、标准库宿主桥接、执行引擎与确定性仿真解耦：

| 层级 | 职责 | 关键不变量 |
| :--- | :--- | :--- |
| **L0 — 机密内存与 FFI 边界** | 硬件对齐的机密缓冲区、易失性清零与外部 ABI 隔离 | 跨 FFI 零机密泄露（`E-ABI-SECRET-EXPORT`）；`Secret<T>` 与公共序列化隔离 |
| **L1 — 内存池、`SecretArena` 与结构化调度器** | Perceus/有界内存池、`SecretArena` 生命周期、结构化托儿所调度器（`FailFast`/`CollectAll`/`RaceFirstOk`）及 `SIGTERM` 静默协调器 | 确定性调度（`PCT-d`）、`NoCancelRegion` 保护与头部固定的 `SuppressedCleanupRing<4>` |
| **L2 — `OsKernelHost` 能力闸门** | 默认拒绝的宿主权限位掩码（`AllowNet`、`AllowFs`、`AllowClock`、`AllowEnv`、`AllowSubproc`、`AllowFfi`、`AllowAi`） | 未声明的包能力在静态检查即失败（`E-PKG-CAP-EXCEEDED`）；确定性截止时间中禁用挂钟时间 |
| **L3 — `StdHostBridge`（`std.*`）** | 支撑 [`std/MANIFEST.json`](../../../std/MANIFEST.json) 中 58 个模块的宿主服务实现 | 所有外部输出在入口接缝处均包装为 `Untrusted<T>` 返回 |
| **L4 — `UpqVm` 确定性虚拟机与原生宿主 ABI** | 确定性字节码/SSA 求值器与 `GFABI1` 原生宿主桥接 | 位精确的 `ArithFault`（`0x0010..0x0015`）与 `Outcome4` 四态结果模型（`Ok(0) < Fail(1) < Cancel(2) < Halt(3)`）语义 |
| **L5 — `SimHost`、确定性仿真测试（DST）与差分预言机** | 确定性仿真（`GFTREC01` 回放）、故障注入与 `--verify-diff` 优化前后等价验证 | 跨受支持目标架构的位一致 `CausalFrame` 与 `causal_hash_blake3` |

## 3. 三区制（Zone A / B / C）选择性控制与 Rust 2024 分区

Gift 强制执行**三区制（Zone A / B / C）选择性控制**（`ZoneA <: ZoneB <: ZoneC`，外加纯区多态 `PolyZone` 辅助函数），并在弹出的 Rust 2024 工作区中物理镜像呈现（[`docs/reference/RUST_2024_ZONE_PARTITION.md`](../../reference/RUST_2024_ZONE_PARTITION.md)）：

| 区域 | 弹出的 Crate / 角色 | 隔离、内存与验证契约 |
| :--- | :--- | :--- |
| **`Zone A`** | `core_domain/`（核心决策核） | `#![no_std]`、`#![forbid(unsafe_code)]`、`0` 外部依赖、全终止、有界栈（默认 `<= 16 KiB`）、`never: CowClone`、`Proven`（`T2`）目标 |
| **`Zone B`** | `app_workflow/`（托管编排层） | `#![forbid(unsafe_code)]`、代数效应（Algebraic Effects，`by ...`）、`PersistedCPS`（`GSP2`）、结构化并发、`Proven` 或受控 `Dst` 证据 |
| **`Zone C-Safe`** | `host_runtime/`（安全 Rust 宿主适配器） | `#![forbid(unsafe_code)]`、校验 `Untrusted<T>` 入口、强制 `CryptoSecret` 与 `PrivacyPhi` 双重污点分离、承载 `catch_unwind` Panic 防火墙 |
| **`Zone C-UnsafeFFI`** | 隔离的外部 / 硬件垫片 | 严格置于 `GFABI1`/`GFPORT1`（`S4`）或 Wasm-Det/RLBox 沙箱之后的隔离 C/C++/OS/MMIO 绑定；证据始终为 `Trust`（`T0`） |

跨区流量严格通过四条规范接缝（`S1` 入口接缝 `ZoneC -> ZoneB`、`S2` 校验接缝 `ZoneB -> ZoneA`、`S3` 效应派发接缝 `ZoneB -> ZoneC-Safe` 以及 `S4` 外部隔离接缝 `ZoneC-Safe -> ZoneC-UnsafeFFI`），防止逆向调用（`E-ZONE-BOUNDARY`）与证据洗白（`E-VER-LAUNDER`）。

## 4. 执行、编译与验证平面

| 子系统 | 角色 | 规范与源码归属 |
| :--- | :--- | :--- |
| **语法与核心 IR** | 冻结的 21 词 LL(1) 表层文法（`17` 个全局、`2` 个上下文相关、`2` 个仅限循环）与 128 位 `UpqNode` SSA 单一主干（`101` 个操作码），采用确定性 `BTreeMap`/`BTreeSet` 存储 | [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [`spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md`](../../../spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md) · [`crates/gift-ir`](../../../crates/gift-ir/) |
| **静态语义与代价** | `JPI_5` Rank-1 主类型推导、五轴 `CapVec5`、双重污点格（`Clean`、`Untrusted`、`PrivacyPhi`、`CryptoSecret`）、`Outcome4` vs. `UnwindTier`、6x6 恢复矩阵（`R1`–`R8`）、CALM 与 Calf/AARA 代价语义 | [`spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`](../../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [`spec/02_OPERATIONAL_AND_COST_SEMANTICS.md`](../../../spec/02_OPERATIONAL_AND_COST_SEMANTICS.md) · [`spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md`](../../../spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md) |
| **代码生成与互操作** | 直接原生/Wasm/SPIR-V/Rust-0 发射器、Cranelift ELF 目标文件后端、`giftc eject` 三区 Rust 2024 工作区以及 `giftc bindgen`（`rust`、`ts`、`py`、`wit`） | [`spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`](../../../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md) · [`docs/guides/CODEGEN_AND_TARGETS.md`](../../guides/CODEGEN_AND_TARGETS.md) · [`crates/gift-codegen`](../../../crates/gift-codegen/) |
| **独立验证（`T0`–`T3`）** | 统一的 `T0`（线协议一致性）、`T1`（Lean 4 抽象模型）、`T2`（Wall-2 `gift-verifier` 对 `GFC3-v1` + 四门微内核的检查）以及规划中的 `T3`（机械化编译器精化证明） | [`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../../../spec/06_VERIFICATION_AND_WALL2_TCB.md) · [`TRUST_BOUNDARY.md`](TRUST_BOUNDARY.md) |
| **AI 原生可观测性** | 单一事实源 `gift.causal_quadruple.v1`（`GFTSPAN1`、MARCO MUS/MCS、`decide` 消解），驱动 `--llm-compact`、SARIF、LSP 3.17 与 8 个 MCP 2.0 工具 | [`spec/causal_quadruple.schema.json`](../../../spec/causal_quadruple.schema.json) · [`llms-spec.txt`](../../../llms-spec.txt) · [`spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md`](../../../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md) |

### 装配、身份与失效机制

对于已配置的端口绑定，需对照声明的接口与能力预算验证唯一选定的提供者。装配决策应保留在其归属者处，并由此派生清单或依赖图。部署视图或架构图可以提议修改装配，但只能通过经过审查和验证的源码事务生效。真实提供者解析、拒绝与回读属于[生产验收](OPEN_GAPS.md#historical-obligation-routing)范围。

在投影与代码生成过程中须保留语义身份。摘要承诺于特定表示或修订版；因此身份、内容摘要与证据缓存键须携带相互独立的字段。缓存复用必须（MUST）绑定源码修订版、工具与策略版本、适用配置以及证据输入。依赖失效遵循消费者实际消费的接口事实，包括影响消费者的类型、效应或证明事实（[`docs/architecture/README.md`](../../architecture/README.md)）。

在审查移除或跨模块重构时，须依据经过检查的符号与依赖图。导出名称、外部符号以及持久化状态或解码器版本即使没有本地调用引用，也属于可达性根。修改权威源码前，须检查遮蔽与冲突、迁移依赖调用方，并验证类型、效应、持久化状态与 ABI 兼容性。对已发布边界的多文件修改需要原子集成或分阶段兼容过渡，且其中间未完成状态必须可恢复（[交付验收](OPEN_GAPS.md#historical-obligation-routing)）。

## 5. 零关键字十大行业领域架构（`D01`–`D10`）

Gift Core v1.0 覆盖十个互斥且完备（MECE）的工业领域——从金融/清算（`D01`）、云/SaaS（`D02`）、密码学/语言安全（`D03`）、安全关键嵌入式/汽车/航空（`D04`）与 ERP/供应链（`D05`），到科学计算/AI（`D06`）、游戏/DSP（`D07`）、医疗/医疗科技（`D08`）、电信/网络/存储（`D09`）与本地优先 UI/Wasm/开发者工具（`D10`）——实现 **`+0` 全局关键字**与 **`+0` Wall-2 TCB SLOC**。各领域不变量组合复用既有原语（`Decimal<S>`、`unit`、`Outcome4`、`CapVec5`、双重污点、`PersistedCPS`、`BufLease`、`CALM`、AARA/Calf 以及现有 Wall-2 微内核），详见 [`docs/domains/README.md`](../../domains/README.md) 与 [`docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md`](../../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)。

## 6. MECE 概念边界宪法与可视化架构图谱

- **MECE 概念边界宪法（[`RFC-005`](../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)）**：在**双轴 MECE 法则**下治理全部十大架构支柱——同级划分满足两两互斥且并集完备（包含边界），配合全定义且故障关闭的内部状态机与格结构（内禀边界），锚定于单一机器可读注册表（`spec/machine/*.json`、`Cargo.toml`、`std/MANIFEST.json`）。
- **可视化架构图谱（[`docs/diagrams/README.md`](../../diagrams/README.md)）**：提供 28 张受源码版本控制的双主题 Mermaid 架构图（`G01`–`G28`），覆盖入门心智模型（`L0`）、核心代数与分区（`L1`）、编译器单一主干与 Wall-2 数据流（`L2`）、证明层级与安全（`L3`）以及 AI 原生因果工具链与文档信息架构（`L4`）。

## 7. 构建配置与特性通道

Wall 1 包含直接发射器，并将选定目标委派给受 feature gate 控制的工业级后端。[工具链参考](../../reference/TOOLCHAIN.md#2-build-feature-profiles-wall-1-dual-lane-vs-wall-2-zero-dep)详述了包级特性选择与依赖闭包，[工作区快照](../../generated/SYSTEM_SNAPSHOT.md#workspace-topology)将每个特性映射到其声明清单。

## 8. 规范性参考

- 端到端编译流水线与 ISO 42010 架构视图：[`docs/architecture/README.md`](../../architecture/README.md)
- 双轴 MECE 概念边界宪法：[`docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md`](../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- 十行业领域闭合与双重污点格：[`docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md`](../../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) · [`docs/domains/README.md`](../../domains/README.md)
- Rust 2024 分区与弹出契约：[`docs/reference/RUST_2024_ZONE_PARTITION.md`](../../reference/RUST_2024_ZONE_PARTITION.md)
- 可视化架构图谱（`G01`–`G28`）：[`docs/diagrams/README.md`](../../diagrams/README.md)
- 规范性语言与虚拟机契约：[`spec/README.md`](../../../spec/README.md) · [`BOUNDARY_MANIFEST.json`](../../../BOUNDARY_MANIFEST.json)
- 架构决策记录（ADR）：[`docs/adr/README.md`](../../adr/README.md)
- 实时 crate、依赖、SLOC 与 CLI 清单：[`docs/generated/SYSTEM_SNAPSHOT.md`](../../generated/SYSTEM_SNAPSHOT.md)
