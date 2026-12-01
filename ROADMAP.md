# Gift 公开路线图（Roadmap）

> **`[Temporal Axis: Stage Cutlines & To-Be Evolution — Post-Wave 24–25]`**
> **重要声明**：本文件定义 Gift 语言与工具链自当前 **`v0.2.0`（Wave 24–25 基线）** 迈向 `v0.3.0` 与长期支持正式版 `v1.0.0` 的阶段切线与前瞻演进规划（To-Be）。任何 To-Be 条目在对应版本实机 CI 全量门禁通过前均不得视为已实现；当前仓库的 **As-Is 实时实现状态**与**开放缺口/诚实边界**统一以 [`PROJECT_STATUS.md`](./PROJECT_STATUS.md) 与 [`OPEN_GAPS.md`](./OPEN_GAPS.md) 为准。

## 里程碑总览

| 版本 | 阶段定位 | 核心交付目标 | 关键验收门禁 |
| :--- | :--- | :--- | :--- |
| **`v0.2.0` (Wave 24–25)** | **当前公开基线（As-Is 见 `PROJECT_STATUS.md`）** | 21 词 Clean Spec v1.0、27-Crate Star-11 工作区（Wall 1 默认启用 Anti-NIH 工业轮子 `Cranelift`/`wasm-encoder`/`egg`/`blake3`/`lsp-types`，Wall 2 TCB 严格 0 外部依赖与物理隔离）、Wave 24 全量 P0/P1 红队清零（`GFC3-CERT-v1` + 12 个真实 `#![no_std]` 微内核、4/4 ELF64/Cranelift/Wasm32/Rust-0 语义等价、真实 Type/Mem/Effect/VCGen、ICU4X 清零）、Wave 25 多文件 `std.*` 链接、OS/Async/Arena 运行时、Mach-O64 CodeSign + PE64 + Wasm32 Node.js 实机等价、完整 LSP 3.17、Stage-1/2 自举接入、Lean 4 L1+L2 细化证明、Day-2 SRE、VS Code 扩展、v1.0 Playground 与 `06_crypto_ledger_e2e.gift` 端到端旗舰示例 | `just wave0-gate` 全量门禁、`64/64` Red-Team 向量、Linux ELF64 + Node.js Wasm32 + `UpqVm` 三路实机等价、Lean 4 `0 sorry / 0 custom axiom`；剩余边界诚实登记于 [`OPEN_GAPS.md`](./OPEN_GAPS.md) |
| **`v0.3.0`** | **To-Be：跨平台实机 CI、外部 SMT 实机放电与 Stage-2/3 不动点自举** | 在真实 **macOS ARM64** 与 **Windows x86-64** 宿主 CI Runner 上实机运行发射的 Mach-O64 与 PE64 二进制；接入外部 Z3/cvc5 实机 CI 证明放电；完成 `compiler/zone_*/*.gift` 的 Stage-2 vs. Stage-3 逐字节不动点自举（`gift-ops ddc`） | macOS/Windows 原生 CI 实机运行全绿；Z3/cvc5 CI 放电闭环通过 `bin/gift-verifier` 独立核验；Stage-2/3 逐字节不动点收敛 |
| **`v1.0.0`** | **To-Be：L3 机械提取、LTS 语法/ABI 冻结与公开生态** | 面向 `gift-tcb-core` / 编译器实现层的 **L3 机械 Rust->Lean 提取**（如 Charon/Aeneas）与端到端翻译验证；21 词 Clean Spec 语法与 `GFC3-CERT-v1`/`UpqNode`/`GFTREC01` 线缆 ABI 永久冻结；托管 KMS/HSM + Sigstore/Rekor 供应链签名与公开包注册表 | L3 机械提取与翻译验证闭环；语法与线缆 ABI 永久冻结（见 [`STABILITY.md`](./STABILITY.md)）；托管供应链签名与公开包注册表全量上线 |

## `v0.2.0`（Wave 24–25）— 当前公开基线切线（As-Is Baseline）

- **Wave 24 红队 P0/P1 全量清零**：真实 `GFC3-CERT-v1` 证书校验与 12 个 `#![no_std]` Wall 2 微内核落地；ELF64 / Cranelift / Wasm32 / Masterpiece Rust-0 四路语义等价闭环；真实类型/内存/效应/VCGen 检查上线；`egg`/`blake3`/`wasm-encoder` 实装运行；ICU4X 依赖彻底清除；58 个 `std.*` 与 9 份 `compiler/` 源码全面升级。
- **Wave 25 生产就绪与开发者生态**：
  - **语言与运行时**：多文件 `std.*` 模块链接；`crates/gift-runtime` 新增 OS 运行时（`os_runtime`）、协作式异步调度器（`async_sched`）与区域内存池（`arena`）。
  - **多目标与校验**：Mach-O64 补齐 ad-hoc `LC_CODE_SIGNATURE` 签名段，PE64 与 Wasm32 Node.js 运行时等价验证闭环；新增端到端旗舰示例 `examples/v1_showcase/06_crypto_ledger_e2e.gift`（结构体 + `match` + 有界 `for` 循环 + `always`/`keep`/`never` 契约 + 恒定时间 256-bit MAC 校验）。
  - **形式化、自举与工具链**：Lean 4.36.0 扩展至 L1 抽象元理论 + L2 细化证明桥；Stage-1/2 自举接入；完整 LSP 3.17 与 VS Code 扩展；Day-2 SRE 运维观测能力；离线浏览器 Playground（`playground/`）同步升级至 21 词 Clean Spec v1.0 与 5 份实机验证预设。

## `v0.3.0` — 跨平台实机 CI、SMT 实机放电与 Stage-2/3 不动点（To-Be）

- **原生 macOS ARM64 & Windows x86-64 CI Runner**：补齐当前 Linux 宿主 CI 无法直接执行 Mach-O64 / PE64 产物的边界，在物理/托管 Apple Silicon 与 Windows MSVC Runner 上执行端到端二进制回归与签名核验（含 ARM64 / RV64 实机或 QEMU 矩阵）。
- **外部 SMT 求解器实机 CI**：将 `crates/gift-verify` 与固定版本的 Z3/cvc5 接入 CI，对非线性与量化证明义务生成可由 `bin/gift-verifier` 独立重验的证明证书。
- **Stage-2 vs. Stage-3 逐字节不动点自举**：实现不依赖宿主 Rust 回退的完全自举编译闭环，并通过 `gift-ops ddc` 逐字节一致性验证。

## `v1.0.0` — L3 机械提取、LTS 冻结与公开生态（To-Be）

- **L3 机械 Rust 提取与认证编译边界闭合**：当前证明处于 **L1（抽象元理论）+ L2（每构建独立证书与细化桥）**；`v1.0.0` 目标推进面向真实 Rust TCB 源码的机械提取（Charon/Aeneas）与端到端翻译验证。
- **LTS 语法与线缆 ABI 冻结**：永久冻结 21 词 Clean Spec v1.0 语法、`bin/giftc` / `bin/gift-verifier` / `bin/gift-ops` 稳定契约与 `GFC3-CERT-v1`/`GFTREC01` 二进制协议，遵循 [语义化版本 2.0.0](https://semver.org/) 与 [`STABILITY.md`](./STABILITY.md)。
- **托管供应链与公开包注册表**：接入硬件 HSM/KMS 与 Sigstore/Rekor 透明日志签名，上线可复现 `gift.lock` 公开包注册表。

## 诚实演进原则与参与方式

- **诚实边界**：本文件为 To-Be 演进路线图；未在实机 CI 通过的 L3 机械提取与 macOS/Windows 宿主实机运行绝不提前宣称完成，统一在 [`OPEN_GAPS.md`](./OPEN_GAPS.md) 中透明追踪。
- **反馈与贡献**：欢迎通过 [`CONTRIBUTING.md`](./CONTRIBUTING.md) 与 [`GOVERNANCE.md`](./GOVERNANCE.md) 参与规范评审、编译器实现或形式化证明贡献。
