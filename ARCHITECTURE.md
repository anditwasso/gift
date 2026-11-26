# 架构概览

本文档提供 Gift 编译器与形式化验证仓库的单页架构索引。完整架构规范、运行手册、工作区清单与机读边界定义分别位于 [docs/engineering/ARCHITECTURE_STANDARD.md](docs/engineering/ARCHITECTURE_STANDARD.md)、[docs/engineering/ARCHITECTURE_RUNBOOK.md](docs/engineering/ARCHITECTURE_RUNBOOK.md)、[Cargo.toml](Cargo.toml) 与 [BOUNDARY_MANIFEST.json](BOUNDARY_MANIFEST.json)。

## 编译模型与语言表层

- **统一语言表层**：遵循 [ADR-068](docs/adr/ADR-068_SINGLE_SURFACE_NO_LEGACY.md)，采用单一统一表层语法，包含 14 个全局关键字与零 `@` 属性，核心数字与不变量定义于 [docs/spec/00_CONSTITUTION_AND_NUMBERS.md](docs/spec/00_CONSTITUTION_AND_NUMBERS.md)。
- **6 阶段单主干编译器**：前端解析、类型与内核核验、验证制品生成及运行时执行沿单主干管线推进，避免多套并行语义分支；命令行接口说明见 [docs/engineering/CLI_REFERENCE.md](docs/engineering/CLI_REFERENCE.md)。
- **内存安全约束**：全部 Rust 代码遵循 Rust 2024 Edition，并统一启用 `#![forbid(unsafe_code)]`。

## Rust 2024 工作区（11 个活跃 Crate）

工作区成员定义以 [Cargo.toml](Cargo.toml) 为准：

| Crate | 职责与关键约束 |
| :--- | :--- |
| `gift-numerics` | 确定性数值原语与受控算术运算 |
| `gift-codec` | 规范化二进制编解码与线格式读写 |
| `gift-security` | 安全原语、签名校验与信任边界封装 |
| `gift-kernel-checker` | 编译器内核级静态核验与不变量检查 |
| `gift-vm` | 确定性虚拟机执行引擎 |
| `gift-runtime-ledger` | 运行时状态账本与执行记录管理 |
| `gift-v1-frontend` | Gift 单一统一表层词法、语法与前端降级 |
| `gift-verifier` | 独立 Wall 2 验证器，严格限定为 3 个依赖 |
| `gift-ops` | 运维诊断、审计辅助与发布支持组件 |
| `gift-client-wasm` | `no_std` WebAssembly 客户端，产物体积预算 `< 16 KiB` |
| `gift-cli` | 命令行工具入口，构建 `giftc` 可执行文件 |

## 形式化证明层（Lean 4.36.0）

[`proofs/lean4/`](proofs/README.md) 目录承载与编译器核心性质对应的机械化形式证明：

- **规模与公理纪律**：共 57 个 Lean 4.36.0 模块，严格维持 `0 sorry`、`0 admit`、`0 custom axiom`。
- **构建与审计入口**：由 `proofs/lean4/lakefile.toml`、`proofs/lean4/lean-toolchain`、`proofs/lean4/Gift.lean` 定义构建拓扑，并由 `proofs/lean4/Audit/AxiomCheck.lean` 执行公理依赖审计。

## 决策记录与边界验证

所有架构演进均记录于 [docs/adr/README.md](docs/adr/README.md)。依赖拓扑、边界预算及文档一致性由 `python3 scripts/check_ssot.py` 与 `bash scripts/verify_all.sh` 统一校验。
