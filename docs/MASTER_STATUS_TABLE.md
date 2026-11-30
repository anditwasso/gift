# Gift `v0.2.0` 全系统状态总表（Star-11 27-Crate · Clean Spec v1.0）

> **权威口径声明**：本状态总表严格对齐 **Gift `v0.2.0` Star-11 27-Crate · Clean Spec v1.0** 现行基线，唯一规范事实源为根目录 [**`spec/`**](../spec/00_CONSTITUTION_AND_BOUNDARIES.md)（锁定于 [`spec/SSOT_LOCK.json`](../spec/SSOT_LOCK.json)），实时工程状态与开放缺口分别以 [`PROJECT_STATUS.md`](../PROJECT_STATUS.md) 和 [`OPEN_GAPS.md`](../OPEN_GAPS.md) 为准。所有数值均可通过 [`justfile`](../justfile) 中的机械门禁离线复验。`docs/adr/` 下的 `v0.1` ADR 与 `docs/spec/` 历史文档仅作为历史演进背景保留，不再作为 `v0.2.0` 现行裁决源。

## 一、`v0.2.0` 全仓实测基线与机械门禁总览

| 核验维度 | `v0.2.0` 实测状态 | 唯一真源 / 机械门禁 |
| :--- | :--- | :--- |
| **工作区 Crate 拓扑** | **27 个 Rust 2024 Crate**（`MSRV 1.100`，`resolver = "3"`，**0 外部 Cargo 依赖**）：`11` 个 Core（`crates/`）+ `13` 个 Wall 2 TCB（`tcb/`）+ `3` 个 CLI 二进制（`bin/`）；`0` 环路、`0` Layer-2 横向边、非 TCB 侧完全不可达 TCB 孤岛；全仓 27 Crate 强制 `#![forbid(unsafe_code)]`。 | [`Cargo.toml`](../Cargo.toml) · `just dag`（[`scripts/check_star11_dag.py`](../scripts/check_star11_dag.py)） |
| **Clean Spec v1.0 规范集** | **25 份锁定文件**：`10` 份核心规范（`00`–`09`）+ `3` 份附录（`A`–`C`）+ `12` 份机读清单；**21 词**严格 LL(1) 文法（`202` 条展开 BNF 规则，`0` 冲突）、**128-bit `UpqNode`**（`101` 条操作码）、`17` 个字节精确线结构、`98` 条诊断码。 | [`spec/SSOT_LOCK.json`](../spec/SSOT_LOCK.json) · `just spec-check`（[`spec/machine/check_clean_spec.py`](../spec/machine/check_clean_spec.py)） |
| **Wall 2 TCB 硬 SLOC 上限** | `crates/gift-tcb-core`：**`1,695 / 2,000 SLOC`**（`#![no_std]`，出度 `0`）；`tcb/gift-verdict-mux`：**`158 / 220 SLOC`**；`bin/gift-verifier`：**`315 / 400 SLOC`**；12 个 `#![no_std]` 微核（`tcb/gift-mk-*`）全部 **`<= 450 SLOC`**（实测 `182`–`349 SLOC`）。 | `just sloc`（[`scripts/check_tcb_sloc.py`](../scripts/check_tcb_sloc.py)） |
| **0-`rustc` 代码生成与运行时** | [`crates/gift-codegen`](../crates/gift-codegen) 直接从 `UpqModule` 发射 **Linux x86-64 ELF64**、**Windows x86-64 PE32+ (`.exe`)** 与 **Wasm-Det**；[`crates/gift-runtime`](../crates/gift-runtime) 提供确定性 `UpqVm`、`SimRuntime`（`GFTREC01`）与默认拒绝 `CapabilityGate`（`--allow-*`）。 | [`crates/gift-codegen`](../crates/gift-codegen) · [`crates/gift-runtime`](../crates/gift-runtime) · [`bin/giftc`](../bin/giftc) |
| **Lean 4.36.0 形式化证明** | **93 个 Lean 4.36.0 证明模块**，**1,736 条公开定理**，**`0 sorry` / `0 admit` / `0 custom axiom`**；`gift-verify` 导出 `GFC3-v1` 证书并由 `gift-tcb-core` / `bin/gift-verifier` 独立验真。 | `just proofs` · [`proofs/lean4/`](../proofs/lean4/) · [`proofs/THEOREM_INDEX.md`](../proofs/THEOREM_INDEX.md) |
| **红队对抗、标准库与自举** | **64/64** 红队对抗向量（[`tests/redteam/manifest_check.rs`](../tests/redteam/manifest_check.rs)）、**58 个**嵌入式标准库模块（[`std/`](../std/)）与 **9 份**三区自举编译器源码（[`compiler/`](../compiler/)：`zone_a`/`zone_b`/`zone_c`）。 | `just test` · [`tests/redteam/`](../tests/redteam/) · [`std/`](../std/) · [`compiler/`](../compiler/) |

## 二、Star-11 27-Crate 工作区拓扑与 TCB 隔离台账

### 2.1 Core Star-11（`crates/`，11 Crates）

| 分层 | Crate | 路径 | 核心职责与隔离约束 |
| :---: | :--- | :--- | :--- |
| **Layer 0 (TCB)** | `gift-tcb-core` | [`crates/gift-tcb-core`](../crates/gift-tcb-core) | 独立验真核（`1,695 / 2,000 SLOC`，`#![no_std]`，出度 `0`，`GFC3-v1` + 内联 SHA-256） |
| **Layer 1 (IR)** | `gift-ir` | [`crates/gift-ir`](../crates/gift-ir) | 128-bit `UpqNode` / `GPQ-SSA` IR、线结构与统一诊断模型 |
| **Layer 2** | `gift-syntax` | [`crates/gift-syntax`](../crates/gift-syntax) | 21 词词法/LL(1) 解析器、无损 CST、`fmt`/`doc`/`lint`（Layer-2 横向依赖 = 0） |
| **Layer 2** | `gift-typeck` | [`crates/gift-typeck`](../crates/gift-typeck) | 类型推断、相干性、3-Zone 边界与负能力格检查 |
| **Layer 2** | `gift-mem` | [`crates/gift-mem`](../crates/gift-mem) | MVS-2A 所有权、线性资源、借用与静态内存分析 |
| **Layer 2** | `gift-effect` | [`crates/gift-effect`](../crates/gift-effect) | 效应行/处理器、持久续体与因果帧降级 |
| **Layer 2** | `gift-verify` | [`crates/gift-verify`](../crates/gift-verify) | Wall 1 求解器组合、SMT-LIB2 与 `GFC3-v1` 证书导出 |
| **Layer 2** | `gift-codegen` | [`crates/gift-codegen`](../crates/gift-codegen) | 0-`rustc` 原生 ELF64 / PE32+ / Wasm-Det 直接代码生成 |
| **Layer 2** | `gift-runtime` | [`crates/gift-runtime`](../crates/gift-runtime) | 确定性 `UpqVm`、`SimRuntime`（`GFTREC01`）与 `CapabilityGate` |
| **Layer 2** | `gift-lsp` | [`crates/gift-lsp`](../crates/gift-lsp) | 增量分析库、LSP 3.17 与 `gift fix` |
| **Layer 2** | `gift-ops-core` | [`crates/gift-ops-core`](../crates/gift-ops-core) | 包管理、密封 Sysroot、DDC、SBOM、混沌测试与遥测核心 |

### 2.2 Wall 2 TCB 微核与裁决复用器（`tcb/`，13 Crates，`#![no_std]`）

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

## 四、`v0.3 -> v1.0` 现行诚实缺口总览（同步自 `OPEN_GAPS.md`）

以下 6 项为 `v0.2.0` 之后的诚实演进缺口（完整细节与验证边界见 [`OPEN_GAPS.md`](../OPEN_GAPS.md)）：

| Gap ID | 目标版本 | 摘要 |
| :--- | :---: | :--- |
| **`GAP-V3-01`** | `v0.3` | CI 中接入真实锁定版本 Z3 / cvc5 外部求解器运行与 `gift-verifier` 端到端证书复验 |
| **`GAP-V3-02`** | `v0.3` | Stage-2 自举编译器编译（9 份 `compiler/zone_*/*.gift`）及 Stage-2 vs Stage-3 逐 bit 固定点复现 |
| **`GAP-V3-03`** | `v0.3` | 原生代码生成全量寄存器分配器（线性扫描/图着色）与指令调度优化（保持 `gift-mk-mach-*` 可检） |
| **`GAP-V3-04`** | `v0.4` | `bin/gift-ops` 全部 9 个子命令接入生产级持久化存储、注册表发布与实时遥测后端 |
| **`GAP-V1-01`** | `v1.0` | ARM64、RISC-V 64 与 Windows MSVC 实机/CI 交叉验证及原生 AArch64/RV64 发射器补齐 |
| **`GAP-V1-02`** | `v1.0` | 外部 KMS/HSM 签名、Sigstore/Rekor 透明日志接入与 `v1.0.0` 线协议冻结（[`STABILITY.md`](../STABILITY.md)） |

## 五、历史 `v0.1` 演进背景说明

本仓 [`docs/adr/`](./adr/README.md)（`ADR-056..075` 与 `superseded/`）、[`docs/spec/`](./spec/README.md) 及 [`docs/archive/`](./archive/00_ARCHIVE_INDEX.md) 完整保留了 Gift `v0.1` 时代（旧 11-Crate 外部依赖工作区与 Rust-0 单发射路径）的设计演进记录。上述历史资料**仅作演进溯源与决策背景参考**；所有已退役的 `v0.1` Crate 均已由本表第二节的 `v0.2.0` Star-11 27-Crate 工作区取代。
