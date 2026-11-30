# Gift 公开路线图（Roadmap）

> **`[Temporal Axis: Stage Cutlines & To-Be Evolution]`**
> **重要声明**：本文件定义 Gift 语言与工具链自当前公开基线 **`v0.2.0`** 迈向 `v0.3.0` 与长期支持正式版 `v1.0.0` 的阶段切线与前瞻演进规划（To-Be）。任何 To-Be 条目在对应版本实机 CI 全量门禁通过前均不得视为已实现；当前仓库的 **As-Is 实时实现状态**与**开放缺口/受限边界**统一以 [`PROJECT_STATUS.md`](./PROJECT_STATUS.md) 与 [`OPEN_GAPS.md`](./OPEN_GAPS.md) 为准。

## 里程碑总览

| 版本 | 阶段定位 | 核心交付目标 | 关键验收门禁 |
| :--- | :--- | :--- | :--- |
| **`v0.2.0`** | **当前公开基线（As-Is 见 `PROJECT_STATUS.md`）** | 21 词 Clean Spec v1.0、**27-Crate Star-11 零外部依赖工作区**（11 `crates/gift-*` + 12 `tcb/gift-mk-*` + `tcb/gift-verdict-mux` + 3 `bin/*`）、**0-`rustc` 6 通道 Direct-IR**（ELF64、Windows PE32+ `.exe`、Wasm-Det、RV64、A64、SPIR-V）+ 可选 `giftc bindgen --lang rust`、Wall 2 `#![no_std]` TCB（`gift-tcb-core` `1,695/2,000 SLOC`）、**93 份 Lean 4.36.0 文件（1,736 条公开定理、`0 sorry`）**、**58 个 `std.*` 模块**、**9 份 `compiler/zone_*/*.gift`** 与 **64/64 Red-Team 向量** | `just wave0-gate` 全量机械门禁通过（`dag`、`sloc`、`spec-check`、`proofs`、`test`）；剩余边界透明登记于 [`OPEN_GAPS.md`](./OPEN_GAPS.md) |
| **`v0.3.0`** | **To-Be：SMT 实机放电、寄存器分配器深化与 Stage-2 自举** | 接入外部 Z3/cvc5 实机 CI 证明放电、完善 6 通道 Direct-IR 的全量图着色/线性扫描寄存器分配器、完成 `compiler/zone_*/*.gift` 的 Stage-2 独立自举编译闭环、扩展端到端性能回归基准 | Z3/cvc5 CI 放电闭环通过；Stage-2 自举产物通过 4-Gate `bin/gift-verifier` 独立核验；6 通道 Direct-IR 性能基准纳入 CI 门禁 |
| **`v1.0.0`** | **To-Be：长期支持（LTS）正式版** | 21 词 Clean Spec 语法与 `GFC3-v1`/`GFI2`/`GFTSPAN2` 线缆 ABI 永久冻结、全目标 0-`rustc` 生产级代码生成、托管 HSM/Sigstore 供应链签名与公开包注册表（Public Package Registry） | 语法与线缆 ABI 永久冻结（见 [`STABILITY.md`](./STABILITY.md)）；可复现 `gift.lock`、6 通道 DDC 与公开包注册表全量上线 |

## `v0.2.0` — 当前公开基线切线（As-Is Baseline）

本版本为 Gift 首个 27-Crate Star-11 零外部依赖公开基线（实测现状见 [`PROJECT_STATUS.md`](./PROJECT_STATUS.md)，变更记录见 [`CHANGELOG.md`](./CHANGELOG.md)）：

- **27-Crate Star-11 无环工作区（0 外部依赖）**：按 [`Cargo.toml`](./Cargo.toml) 与 [`BOUNDARY_MANIFEST.json`](./BOUNDARY_MANIFEST.json) 严格划分为 11 个 `crates/gift-*`、12 个 `tcb/gift-mk-*`、`tcb/gift-verdict-mux` 与 3 个独立二进制 `bin/{giftc,gift-verifier,gift-ops}`，全部 `27/27` 强制 `#![forbid(unsafe_code)]`，`0` 循环依赖、`0` Layer-2 横向边、`0` 第三方 Crate 依赖。
- **0-`rustc` 主路径 6 通道 Direct-IR + 可选 Rust 2024 互操作**：[`crates/gift-codegen`](./crates/gift-codegen) 从 `UpqModule` 直接发射 **Linux ELF64、Windows PE32+ `.exe`、Wasm-Det、RV64、A64、SPIR-V** 6 条 Direct-IR 通道，并通过可选 `giftc bindgen --lang rust` 提供 Rust 2024 宿主互操作绑定；[`crates/gift-runtime`](./crates/gift-runtime) 提供确定性 `UpqVm` 与默认拒绝的 `CapabilityGate`。
- **Wall 2 独立最小 TCB**：`crates/gift-tcb-core`（`1,695 / 2,000 SLOC`，`#![no_std]`，`0` 依赖）、`tcb/gift-verdict-mux`（`158 / 220 SLOC`，`#![no_std]`）、`bin/gift-verifier`（`315 / 400 SLOC`）与 12 个 `#![no_std]` 微内核（每核 `<= 450 SLOC`），与 Wall 1 物理隔离（见 [`TRUST_BOUNDARY.md`](./TRUST_BOUNDARY.md)）。
- **形式化证明、标准库、自举与红队基线**：**93 份 Lean 4.36.0 证明文件**（**1,736 条公开定理**，`0 sorry` / `0 admit` / `0 custom axiom`）、**58 个 `std.*` 嵌入式标准库模块**、**9 份 `compiler/zone_*/*.gift` 三区自举源码**以及 **64/64 Red-Team 对抗向量**。

## `v0.3.0` — SMT 实机放电、原生优化与 Stage-2 自举（To-Be）

- **外部 SMT 求解器 CI 放电**：将 `crates/gift-verify` 与外部 Z3/cvc5 求解器接入持续集成流水线，实现复杂非线性和不变量证明义务的实机自动放电并输出 `GFC3-v1` 证书。
- **6 通道 Direct-IR 后端优化与寄存器分配**：完善图着色/线性扫描寄存器分配器、SIMD/向量化指令选择与指令调度，进一步提升 ELF64、Windows PE32+ `.exe`、RV64、A64、Wasm-Det 与 SPIR-V 的原生执行性能。
- **Stage-2 自举编译闭环**：使用 `bin/giftc` 将 9 份 `compiler/zone_*/*.gift` 源码编译为原生可执行编译器并完成双代产物一致性与 `bin/gift-verifier` 4-Gate 独立核验。
- **编辑器与开发者生态深化**：扩展 `crates/gift-lsp` 的增量语义诊断、MCP 协议能力与多编辑器插件打包发布。

## `v1.0.0` — LTS 语法/ABI 冻结与公开生态（To-Be）

- **LTS 语法与线缆 ABI 冻结**：永久冻结 21 词 Clean Spec 表面语法、`bin/giftc` / `bin/gift-verifier` / `bin/gift-ops` 稳定 CLI 契约与 `GFC3-v1`/`GFI2`/`GFTSPAN2` 线缆二进制格式，后续演进严格遵循 [语义化版本 2.0.0](https://semver.org/) 与 `edition` 迁移窗口（见 [`STABILITY.md`](./STABILITY.md)）。
- **托管供应链与公开包注册表**：基于 `bin/gift-ops`（MVS 解析、SPDX/CycloneDX SBOM、6 通道 DDC 与 PITR）上线公开包注册表，集成硬件 HSM/Sigstore 透明日志签名与可复现 `gift.lock` 校验。

## 版本策略与参与方式

- **诚实演进原则**：本文件为 To-Be 演进路线图，每项里程碑仅在实机 CI 全量门禁通过后转入 [`PROJECT_STATUS.md`](./PROJECT_STATUS.md) 与 [`CHANGELOG.md`](./CHANGELOG.md)。
- **反馈与贡献**：欢迎通过 [`CONTRIBUTING.md`](./CONTRIBUTING.md) 与 [`GOVERNANCE.md`](./GOVERNANCE.md) 参与规范评审、编译器实现或形式化证明贡献。
