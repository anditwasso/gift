# 架构总入口（Gift v0.2.0）

> **文档定位（Thin 3-View · `thin_view`）**：本文档是根目录极薄架构导航入口，映射 Gift **`v0.2.0`** 的 **27-Crate Star-11 零外部依赖工作区**、**0-`rustc` 6 通道 Direct-IR 原生代码生成**（含可选 `giftc bindgen --lang rust` Rust 2024 互操作）与 **Wall 2 独立最小 TCB** 实态。全仓文档主权由 [`GOVERNANCE.md`](./GOVERNANCE.md) 与 [`docs/DOMAIN_OWNERSHIP.toml`](./docs/DOMAIN_OWNERSHIP.toml) 统一治理。

## Star-11 27-Crate 架构总览（0 外部依赖）

全仓锁定 Rust 2024 Edition（`rust-version = "1.100"`，`resolver = "3"`，`MPL-2.0`），全部 **27 个 Crate** 强制 `#![forbid(unsafe_code)]` 且工作区外部依赖数为 **`0`**，严格分层并消除循环依赖与 Layer-2 横向依赖：

| 层级 | Crate 集合 | 数量 | 信任边界与核心职责 |
| :--- | :--- | :-: | :--- |
| **Wall 2 TCB 根核（Layer 0）** | `crates/gift-tcb-core` | 1 | **Trusted TCB**（`1,695 / 2,000 SLOC`，`#![no_std]`，`#![forbid(unsafe_code)]`，出度 `0` / `0` 依赖）：`GFC3-v1` 证明证书核验与纯 SHA-256 承诺内核 |
| **Wall 1 IR 枢纽（Layer 1）** | `crates/gift-ir` | 1 | **Untrusted**：`128-bit` `UpqNode` 统一中间表示（`101` 操作码）、线缆编解码与跨阶段契约 |
| **Wall 1 正交编译器/运行时/工具链（Layer 2）** | `crates/gift-syntax`、`crates/gift-typeck`、`crates/gift-mem`、`crates/gift-effect`、`crates/gift-verify`、`crates/gift-codegen`、`crates/gift-runtime`、`crates/gift-lsp`、`crates/gift-ops-core` | 9 | **Untrusted**（`0` 横向边，与 TCB 岛零可达）：21 词 Clean Spec v1.0 解析、类型/内存/效应检查、证明生成、**0-`rustc` 6 通道 Direct-IR 发射**（ELF64、Windows PE32+ `.exe`、Wasm-Det、RV64、A64、SPIR-V）+ 可选 `giftc bindgen --lang rust`、确定性 `UpqVm` + `CapabilityGate`、LSP/MCP 与 SRE 运维核心 |
| **Wall 2 独立微内核（Gate 2–4）** | `tcb/gift-mk-src-za`、`tcb/gift-mk-memir`、`tcb/gift-mk-mach-rv64`、`tcb/gift-mk-mach-a64`、`tcb/gift-mk-mach-x86`、`tcb/gift-mk-mach-wasm`、`tcb/gift-mk-epoch-lens`、`tcb/gift-mk-gpu-spirv`、`tcb/gift-mk-mmio-svd`、`tcb/gift-mk-rtic-srp`、`tcb/gift-mk-mpk-x86`、`tcb/gift-mk-crypto-ct` | 12 | **Trusted TCB**（每核 `<= 450 SLOC`，`#![no_std]`，`#![forbid(unsafe_code)]`，仅依赖 `gift-tcb-core`）：覆盖源码 Zone A、MemIR、4 架构机器码、MPK/常量时间密码与 Epoch/SPIR-V/MMIO/RTIC 领域门禁 |
| **Wall 2 裁决汇聚器** | `tcb/gift-verdict-mux` | 1 | **Trusted TCB**（`158 / 220 SLOC`，`#![no_std]`，`#![forbid(unsafe_code)]`，仅依赖 `gift-tcb-core`）：4 门禁 fail-closed 裁决汇聚 |
| **CLI 可执行二进制（Binaries）** | `bin/giftc`（Untrusted）、`bin/gift-verifier`（Trusted TCB，`315 / 400 SLOC`）、`bin/gift-ops`（Untrusted） | 3 | 物理隔离：`bin/giftc` 与 `bin/gift-ops` 零路径可达任何 TCB Crate；`bin/gift-verifier` 为独立 Wall 2 4-Gate 核验入口 |

## 核心架构权威直链

| 维度 | 唯一权威入口 | 覆盖范围 |
| :--- | :--- | :--- |
| **系统架构蓝图** | [`docs/architecture/ARCHITECTURE_STANDARD.md`](./docs/architecture/ARCHITECTURE_STANDARD.md) | `system_architecture` 域权威：ISO/IEC/IEEE 42010 视点、27-Crate Star-11 拓扑、Zone A/B/C 三区隔离与 `GFC3-v1`/`GFI2`/`GFTSPAN2` 线协议 |
| **单主干编译器规范** | [`docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md`](./docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md) | `compiler_pipeline` 域权威：0-`rustc` 6 通道 Direct-IR 管线（ELF64 / PE32+ `.exe` / Wasm-Det / RV64 / A64 / SPIR-V）、可选 `giftc bindgen --lang rust` 与 9 份 `compiler/zone_*/*.gift` 自举源码 |
| **信任边界与安全隔离** | [`TRUST_BOUNDARY.md`](./TRUST_BOUNDARY.md) | Wall 1 / Wall 2 双墙隔离、27/27 `#![forbid(unsafe_code)]`、TCB 硬 SLOC 上限与 93 份 Lean 4.36.0 证明核验手册 |
| **12 域单一主权注册表** | [`docs/DOMAIN_OWNERSHIP.toml`](./docs/DOMAIN_OWNERSHIP.toml) | Thin 3-View（`core` / `thin_view` / `in_repo_projection`）全仓 12 域主权与机读 SSOT 绑定 |

## 双核真源与配套导航

- **可执行机器真源**：[`Cargo.toml`](./Cargo.toml)（Rust 2024 27-Crate Star-11 零外部依赖工作区）、[`BOUNDARY_MANIFEST.json`](./BOUNDARY_MANIFEST.json)（27-Crate 层级与 TCB 边界契约清单）、[`spec/`](./spec/)（21 词 Clean Spec v1.0 与 `spec/machine/check_clean_spec.py`）。
- **形式化证明真源**：[`proofs/lean4/`](./proofs/lean4/)、[`proofs/README.md`](./proofs/README.md) 与 [`proofs/THEOREM_INDEX.md`](./proofs/THEOREM_INDEX.md)（**93 份 Lean 4.36.0 文件**，**1,736 条公开定理**，`0 sorry` / `0 admit` / `0 custom axiom`）。
- **标准库、自举与红队资产**：[`std/`](./std/)（**58 个 `std.*` 模块**）、[`compiler/`](./compiler/)（**9 个 `compiler/zone_*/*.gift` 自举文件**）、[`tests/redteam/`](./tests/redteam/)（**64/64 Red-Team 对抗向量**）。
- **实时现状与路线图**：[`PROJECT_STATUS.md`](./PROJECT_STATUS.md)、[`OPEN_GAPS.md`](./OPEN_GAPS.md)、[`ROADMAP.md`](./ROADMAP.md) 与 [`STABILITY.md`](./STABILITY.md)。
