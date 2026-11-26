# Gift

Gift 是一门面向确定性执行与形式化可验证系统的编程语言及其编译器工具链。当前公共代码库暂保留于 [`https://github.com/sec-platform/sec`](https://github.com/sec-platform/sec)，后续计划更名为 `gift`。

## 核心构成

- **语言与编译管线**：依据 [ADR-068](docs/adr/superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md) 采用单一统一表层语法，定义 14 个全局关键字与零 `@` 属性，由 6 阶段单主干编译器完成前端解析、核验与目标生成。
- **Rust 2024 工作区**：包含 11 个活跃 crate，全工作区强制启用 `#![forbid(unsafe_code)]`，涵盖数值核、编解码、安全边界、内核检查器、虚拟机、运行时账本、前端、独立 3 依赖 Wall 2 验证器（`gift-verifier`）、运维组件、`no_std` WebAssembly 客户端（`gift-client-wasm`，体积预算 `< 16 KiB`）以及命令行入口 `giftc`（`gift-cli`）。
- **形式化证明**：[`proofs/lean4/`](proofs/README.md) 包含 57 个 Lean 4.36.0 模块，保持 `0 sorry`、`0 admit` 与 `0 custom axiom`，配备 Lake 构建与公理审计配置（`proofs/lean4/lakefile.toml`、`proofs/lean4/lean-toolchain`、`proofs/lean4/Gift.lean`、`proofs/lean4/Audit/AxiomCheck.lean`）。

## 项目状态概览

仓库严格区分已验证实现、规范文本与开放缺口（详见 [PROJECT_STATUS.md](PROJECT_STATUS.md) 与 [docs/MASTER_STATUS_TABLE.md](docs/MASTER_STATUS_TABLE.md)）：

- **已实现并验证**：11 个活跃 Rust 2024 crate、`proofs/lean4/` 下 57 个 Lean 4.36.0 模块，以及 13 项静态 SSOT 门禁。
- **已规范**：语言表层、核心语义、数字约束与架构决策记录于 [`docs/spec/`](docs/spec/00_CONSTITUTION_AND_NUMBERS.md) 与 [`docs/adr/`](docs/adr/README.md)。
- **已知开放缺口**：`ADR-068` 所登记的 `GAP-01..03` 尚未完成闭环，具体范围与状态以总状态表为准。

## 本地验证

```bash
# 快速静态 SSOT 审计（文档、清单与状态一致性检查）
python3 scripts/check_ssot.py

# 一键全量本地验证（静态 SSOT + Rust 工作区 + Wasm 体积门禁 + Lean 4 证明与公理检查）
just verify
```

完整分步说明见 [docs/governance/LOCAL_VERIFICATION_CHECKLIST.md](docs/governance/LOCAL_VERIFICATION_CHECKLIST.md)。

## 文档与工程索引

| 路径 | 说明 |
| :--- | :--- |
| [ARCHITECTURE.md](ARCHITECTURE.md) | 单页架构概览与 11-crate 边界说明 |
| [PROJECT_STATUS.md](PROJECT_STATUS.md) | 实施、规范与开放缺口摘要指针 |
| [docs/README.md](docs/README.md) | 仓库文档总目录 |
| [docs/MASTER_STATUS_TABLE.md](docs/MASTER_STATUS_TABLE.md) | 单一事实来源（SSOT）总状态表 |
| [docs/spec/00_CONSTITUTION_AND_NUMBERS.md](docs/spec/00_CONSTITUTION_AND_NUMBERS.md) | 语言宪法与冻结核心数值总账 |
| [docs/adr/README.md](docs/adr/README.md) | 架构决策记录（ADR）索引 |
| [docs/architecture/ARCHITECTURE_STANDARD.md](docs/architecture/ARCHITECTURE_STANDARD.md) | 详细架构标准 |
| [docs/guides/ARCHITECTURE_RUNBOOK.md](docs/guides/ARCHITECTURE_RUNBOOK.md) | 工程构建、验证与运维手册 |
| [docs/reference/CLI_REFERENCE.md](docs/reference/CLI_REFERENCE.md) | `giftc` 命令行参考手册 |
| [docs/generated/README.md](docs/generated/README.md) | 自动生成的只读工程投影与视图索引 |
| [contracts/README.md](contracts/README.md) | 跨语言契约与目标接口绑定索引 |
| [proofs/README.md](proofs/README.md) | Lean 4.36.0 形式化验证工程与定理索引 |
| [BOUNDARY_MANIFEST.json](BOUNDARY_MANIFEST.json) | 机读模块边界与依赖约束清单 |

## 治理、协作与安全

- **项目治理与协作**：请参阅 [docs/GOVERNANCE.md](docs/GOVERNANCE.md)、[CONTRIBUTING.md](CONTRIBUTING.md)、[AGENTS.md](AGENTS.md) 与 [CHANGELOG.md](CHANGELOG.md)。
- **安全披露**：安全漏洞报告流程见 [.github/SECURITY.md](.github/SECURITY.md)。
- **行为准则与支持**：社区准则与支持渠道见 [.github/CODE_OF_CONDUCT.md](.github/CODE_OF_CONDUCT.md) 与 [.github/SUPPORT.md](.github/SUPPORT.md)。
