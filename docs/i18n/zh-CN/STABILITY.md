> **语言**: [English](../../../STABILITY.md) | **简体中文**

# 稳定性策略（Stability Policy）

本文档定义 Gift（`v0.2.0`）的稳定性保障与 Edition 演进契约。当前实现状态参见 [PROJECT_STATUS.md](../../../PROJECT_STATUS.md)；未闭合缺口参见 [OPEN_GAPS.md](../../../OPEN_GAPS.md)；后续演进切线参见 [ROADMAP.md](../../../ROADMAP.md)。

Gift 遵循 [Semantic Versioning 2.0.0](https://semver.org/)（`MAJOR.MINOR.PATCH`）。在 `v1.0.0` 发布之前，核心语言与 TCB 宪法边界保持冻结，而后端、CLI、线协议格式与标准库将随 `0.y.0` 次版本持续演进。

## 稳定性分级（`v0.2.0`）

| 表层 | 状态（`0.2.x`） | 范围与 SSOT 锚点 | 变更策略 |
| --- | --- | --- | --- |
| **21 词 Clean Spec v1.0 表层语法** | **已冻结（Frozen）** | 21 词无歧义 LL(1) 表层语法（`202` 条展开 BNF 规则、`0` 冲突）、`128`-bit `UpqNode` IR（`101` 个操作码）、`17` 个逐字节线协议结构、`98` 条诊断码与 `64` 项红队向量，由 [`spec/machine/check_clean_spec.py`](../../../spec/machine/check_clean_spec.py) 核验。 | 严禁未经预告的破坏性变更。须经过 RFC/ADR（[docs/adr/](../../adr/README.md)）、通过 `just spec-check` 并附带弃用期或 Edition 门控。 |
| **双墙工作区拓扑与 Wall-2 不变量** | **已冻结（Frozen）** | [Cargo.toml](../../../Cargo.toml)、[TRUST_BOUNDARY.md](../../../TRUST_BOUNDARY.md)、Wall 2 零外部依赖、严格 DAG 隔离与 `src/` 零内联测试（零任意 零任意 SLOC 上限）。 | 变更须遵循 [GOVERNANCE.md](GOVERNANCE.md#42-实质性语言tcb证明与架构变更) 及 §4.3。 |
| **代码生成目标与宿主互操作** | **实验性（Experimental）** | [`crates/gift-codegen`](../../../crates/gift-codegen/) 中的 `7` 个直出发射器（`elf64`、`pe64`、`aarch64-elf64`、`aarch64-macho64`、`riscv64-elf64`、`wasm`、`spirv`）、`rust0` 源码发射器（`--eject`）、`3` 个 Cranelift ELF 对象目标与 `giftc bindgen`（`rust`、`ts`、`python`、`wit`）。 | 在保持 Clean Spec 语义不变的前提下，代码生成布局、ABI 约定与生成绑定可在 `0.y.0` 版本间演进。 |
| **CLI 二进制（`giftc`、`gift-verifier`、`gift-ops`）** | **实验性（Experimental）** | [`bin/giftc`](../../../bin/giftc/)、[`bin/gift-verifier`](../../../bin/gift-verifier/) 与 [`bin/gift-ops`](../../../bin/gift-ops/) 中的子命令标志、JSON/可读输出格式与退出码。 | 在 `0.2.z` 补丁版本内保持稳定；可在 `0.y.0` 次版本中变更并在 [CHANGELOG.md](CHANGELOG.md) 中记录。 |
| **LSP/MCP 与编辑器工具** | **实验性（Experimental）** | [`crates/gift-lsp`](../../../crates/gift-lsp/) 中的 Stdio LSP/MCP 服务器及 [editors/vscode-gift/](../../../editors/vscode-gift/README.md) 中的编辑器打包。 | 在 `v1.0.0` 之前可随 `0.y.0` 版本演进。 |
| **线协议与证书格式（`GFC3-v1`、`GFI2`、`GFTSPAN1`、`GFTREC01`）** | **实验性（Experimental）** | 横跨 `crates/gift-tcb-core`、`crates/gift-ir` 与 [`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`](spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) 的二进制与结构化追踪格式。 | 在 `0.x` 期间可能调整模式定义，计划于 `v1.0.0` 冻结。 |
| **标准库（`std/*`）、自举（`compiler/`）与内部 Crate** | **实验性（Experimental）** | 标准库模块（[`std/MANIFEST.json`](../../../std/MANIFEST.json)）、9 份自举文件（[`compiler/`](compiler/README.md)）及内部 Rust crate API。 | 在 `v1.0.0` 之前不对外部 Rust 库消费方提供 SemVer 稳定性保证。 |

## `1.0.0` 之前的 SemVer 规则（`0.2.x`）

- **补丁版本（`0.2.z`）**：缺陷修复、安全补丁（[SECURITY.md](SECURITY.md)）、文档更新以及向后兼容的 Lean 证明或门禁。
- **次版本（`0.y.0`）**：可调整**实验性（Experimental）**表层，并在 [CHANGELOG.md](CHANGELOG.md) 中提供迁移说明。
- **最低支持工具链**：锁定于 [`rust-toolchain.toml`](../../../rust-toolchain.toml)（Rust `1.100.0`，Edition `2024`）与 [`proofs/lean4/lean-toolchain`](../../../proofs/lean4/lean-toolchain)（`leanprover/lean4:v4.36.0`）。

## Edition 演进保障（迈向 `v1.0.0`）

在 `v1.0.0`（[ROADMAP.md](../../../ROADMAP.md)）时，Gift 将冻结 Clean Spec v1.0 语法、核心操作语义、稳定 CLI 契约以及 `GFC3-v1`/`GFI2`/`GFTSPAN1`/`GFABI1` 线协议 ABI。`1.0.0` 之后的语言演进将通过显式选入的 `edition` 声明、跨 Edition `UpqNode`/`GFI2` 互操作，以及附带前置弃用告警的自动化 `giftc fix` 迁移完成。
