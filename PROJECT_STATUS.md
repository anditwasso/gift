# 项目状态

本文件为仓库根级状态摘要指针（当前版本：`v0.1.0`）；权威、细粒度的实现与验证矩阵以 [docs/MASTER_STATUS_TABLE.md](docs/MASTER_STATUS_TABLE.md) 为单一事实来源（SSOT），数字约束以 [docs/spec/00_CONSTITUTION_AND_NUMBERS.md](docs/spec/00_CONSTITUTION_AND_NUMBERS.md) 为准，公开演进计划见 [ROADMAP.md](ROADMAP.md) 与 [CHANGELOG.md](CHANGELOG.md)。

## 状态划分

### 已实现并验证（`v0.1.0` 基线）

- **Rust 2024 工作区（`0.1.0`）**：11 个活跃 crate（全量 `#![forbid(unsafe_code)]`），含独立 3 依赖 `gift-verifier`、`no_std` `< 16 KiB` 预算的 `gift-client-wasm` 及 `giftc`（`gift-cli`）。
- **形式化证明**：`proofs/lean4/` 下 **67 个 Lean 4.36.0 模块 / 1,794 条机械化定理**，配置 Lake 工程骨架与公理检查入口，保持 `0 sorry`、`0 admit`、`0 custom axiom`（索引见 [proofs/THEOREM_INDEX.md](proofs/THEOREM_INDEX.md)）。
- **自动化门禁**：8 项零外部依赖 Python 静态门禁（`just gates`，含静态 SSOT 审计 `python3 scripts/check_ssot.py`）与全量本地验证入口（`bash scripts/verify_all.sh` / `just verify`）。

### 已规范（尚未全部合入实现）

- 语言表层、核心语义、边界约束及架构决策文本均归档于 [`docs/spec/`](docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[docs/adr/README.md](docs/adr/README.md) 与 [BOUNDARY_MANIFEST.json](BOUNDARY_MANIFEST.json)。规范条目的存在不代表对应实现已交付。

### 已知开放缺口

- **`ADR-068` `GAP-01..03`**：单一统一表层与 6 阶段单主干编译器相关的已知缺口已显式登记为 `GAP-01..03`，其具体验收标准与进展统一在 [docs/MASTER_STATUS_TABLE.md](docs/MASTER_STATUS_TABLE.md) 中维护。

## 仓库标识说明

当前公开仓库地址为 [`https://github.com/sec-platform/sec`](https://github.com/sec-platform/sec)，后续计划更名为 `gift`（工作区元数据见 [Cargo.toml](Cargo.toml)）。
