# 项目状态

> **`[Temporal Axis: As-Is Live Snapshot]`**
> 本文件仅记录当前版本（`v0.1.0`）的 **As-Is 实时已交付与已验证状态**，不包含未来规划。
> 唯一开放缺口与受限核验边界见 [OPEN_GAPS.md](OPEN_GAPS.md)；TCB 与安全审计入口见 [TRUST_BOUNDARY.md](TRUST_BOUNDARY.md)；前瞻阶段切线与 To-Be 演进见 [ROADMAP.md](ROADMAP.md)；历史变更记录见 [CHANGELOG.md](CHANGELOG.md)；冻结数值总账见 [docs/spec/00_CONSTITUTION_AND_NUMBERS.md](docs/spec/00_CONSTITUTION_AND_NUMBERS.md)；细粒度只读自动投影见 [docs/MASTER_STATUS_TABLE.md](docs/MASTER_STATUS_TABLE.md) 与 [docs/generated/SSOT_METRICS_SNAPSHOT.md](docs/generated/SSOT_METRICS_SNAPSHOT.md)。

## 状态划分

### 已实现并验证（`v0.1.0` As-Is 基线）

- **Rust 2024 工作区（`0.1.0`，MSRV `1.100`）**：11 个活跃 Crate（清单见 [Cargo.toml](Cargo.toml)），全量非 `wasm32` 目标强制 `#![forbid(unsafe_code)]`（`wasm32` 单线程 C-ABI 局部例外透明披露于 [TRUST_BOUNDARY.md](TRUST_BOUNDARY.md) 与 [OPEN_GAPS.md](OPEN_GAPS.md)）。
- **独立 Wall 2 TCB 与线协议**：[crates/gift-verifier/Cargo.toml](crates/gift-verifier/Cargo.toml) 严格锁定 **2 依赖 `{syn, sha2}`**（纯 SHA-256、TCB 内禁 `blake3`、零人为 LOC 上限），实现 `GFC1 v2` 完整 22 操作码，配合 `GFTSPAN2` 双向源码映射与 `GSP2` 持久 CPS 快照（真源见 [docs/spec/ref/wire_formats.schema.json](docs/spec/ref/wire_formats.schema.json)）。
- **目标派生栈界与工程上限体系**：Zone A `core_m0` 保守静态栈界按目标派生（`<= target.thread_stack_bytes / 4`），并通过 [crates/gift-v1-frontend/src/workspace/workspace_manifest.rs](crates/gift-v1-frontend/src/workspace/workspace_manifest.rs) 落地 12 张 `gift.toml [limits.*]` 配置表；`gift-client-wasm` 维持 `no_std` 客户端产物体积预算（规范 `N-09`）。
- **形式化证明**：`proofs/lean4/Gift/` 下 **68 个 Lean 4.36.0 叶证明模块**（实时定理数以 [docs/generated/SSOT_METRICS_SNAPSHOT.md](docs/generated/SSOT_METRICS_SNAPSHOT.md) 与 [proofs/THEOREM_INDEX.md](proofs/THEOREM_INDEX.md) 为准，当前实测 1,925 条机械化定理），静态审计保持 `0 sorry`、`0 admit`、`0 custom axiom`（缺本地 `lean` 工具链时的核验边界见 [OPEN_GAPS.md](OPEN_GAPS.md)）。
- **单一诊断表与自动化门禁**：唯一四合一诊断注册表固化于 [docs/spec/ref/diagnostics.json](docs/spec/ref/diagnostics.json)（220 条：136 `implemented` / 80 `pending` / 4 `deprecated`）；静态 SSOT 门禁入口见 [scripts/check_ssot.py](scripts/check_ssot.py)，全量本地实机验证入口见 [scripts/verify_all.sh](scripts/verify_all.sh) 与 [docs/governance/LOCAL_VERIFICATION_CHECKLIST.md](docs/governance/LOCAL_VERIFICATION_CHECKLIST.md)。

### 已规范（尚未全部合入实现）

- 语言表层、核心语义、边界约束及架构决策文本归档于 [docs/spec/00_CONSTITUTION_AND_NUMBERS.md](docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[docs/adr/README.md](docs/adr/README.md) 与 [BOUNDARY_MANIFEST.json](BOUNDARY_MANIFEST.json)。规范条目的存在不代表对应实现已交付。

### 已知开放缺口与诚实边界

- 全部活跃开放缺口（`GAP-01` 表层量纲字面量、`GAP-02` HIR 范式类型检查器接线、`GAP-03` 多文件模块工作区装配）及其精确源码/ADR 锚点、`wasm32` `unsafe` 局部例外、Lean 4 静态核验边界与 `diagnostics.json` `pending` 跟踪入口统一维护于 **[OPEN_GAPS.md](OPEN_GAPS.md)**。
- 信任计算基（TCB）隔离、Wall 2 `{syn, sha2}` 纯化与安全审计入口直达 **[TRUST_BOUNDARY.md](TRUST_BOUNDARY.md)**。

## 仓库标识说明

当前公开仓库地址为 [`https://github.com/gift-lang/gift`](https://github.com/gift-lang/gift)（工作区元数据见 [Cargo.toml](Cargo.toml)）。
