# 项目状态

> **`[Temporal Axis: As-Is Live Snapshot]`**
> 本文件仅记录当前版本（`v0.1.0`）的 **As-Is 实时已交付与已验证状态**，不包含未来规划。
> 唯一开放缺口与受限核验边界见 [OPEN_GAPS.md](OPEN_GAPS.md)；TCB 与安全审计入口见 [TRUST_BOUNDARY.md](TRUST_BOUNDARY.md)；代码布局与十支柱工程标准见 [docs/architecture/ARCHITECTURE_STANDARD.md](docs/architecture/ARCHITECTURE_STANDARD.md) 第 13–14 节与 [docs/DOMAIN_OWNERSHIP.toml](docs/DOMAIN_OWNERSHIP.toml)；前瞻阶段切线与 To-Be 演进见 [ROADMAP.md](ROADMAP.md)；历史变更记录见 [CHANGELOG.md](CHANGELOG.md)；冻结数值总账见 [docs/spec/00_CONSTITUTION_AND_NUMBERS.md](docs/spec/00_CONSTITUTION_AND_NUMBERS.md)；细粒度只读自动投影见 [docs/MASTER_STATUS_TABLE.md](docs/MASTER_STATUS_TABLE.md) 与 [docs/generated/SSOT_METRICS_SNAPSHOT.md](docs/generated/SSOT_METRICS_SNAPSHOT.md)。

## 状态划分

### 已实现并验证（`v0.1.0` As-Is 基线）

- **Rust 2024 工作区（`0.1.0`，MSRV `1.100`）与 `11/11` 零 Panic/越界硬门禁**：11 个活跃 Crate（清单见 [Cargo.toml](Cargo.toml)），全量非 `wasm32` 目标强制 `#![forbid(unsafe_code)]`（`wasm32` 单线程 C-ABI 局部例外透明披露于 [TRUST_BOUNDARY.md](TRUST_BOUNDARY.md) 与 [OPEN_GAPS.md](OPEN_GAPS.md)）。根 [Cargo.toml](Cargo.toml) 落地 `[workspace.lints.clippy]` 基线（`undocumented_unsafe_blocks`、`todo`、`unimplemented`、`dbg_macro`、`mem_forget` 全量 `deny`）与根 [deny.toml](deny.toml) 依赖来源/许可证硬门禁；全部 **`11/11`** 活跃 Crate 在非测试构建中统一强制零 Panic 与零越界切片硬门禁（`deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)`），并实现 **`100%`** 特性门控隔离（`fuzzers`、`diagrams`、`experimental-passes`）与 **`WS-39 = 0/0`** 永恒语义命名规范。
- **单主干表层、范式类型检查与多文件工作区闭环**：`GAP-01`（表层量纲数值字面量端到端贯通）、`GAP-02`（原生 HIR→`FinalParadigmChecker` 范式类型检查器接线）与 `GAP-03`（原生多文件“文件即模块”工作区装配）均已在单主干编译器实现闭合，精确源码锚点归档于 [OPEN_GAPS.md](OPEN_GAPS.md) 与 [BOUNDARY_MANIFEST.json](BOUNDARY_MANIFEST.json)。
- **独立 Wall 2 TCB 与线协议**：[crates/gift-verifier/Cargo.toml](crates/gift-verifier/Cargo.toml) 严格锁定 **2 依赖 `{syn, sha2}`**（纯 SHA-256、TCB 内禁 `blake3`、零人为 LOC 上限），实现 `GFC1 v2` 完整 22 操作码，配合 `GFTSPAN2` 双向源码映射与 `GSP2` 持久 CPS 快照（真源见 [docs/spec/ref/wire_formats.schema.json](docs/spec/ref/wire_formats.schema.json)）。
- **目标派生栈界与工程上限体系**：Zone A `core_m0` 保守静态栈界按目标派生（`<= target.thread_stack_bytes / 4`），并通过 [crates/gift-v1-frontend/src/workspace/workspace_manifest/mod.rs](crates/gift-v1-frontend/src/workspace/workspace_manifest/mod.rs) 落地 12 张 `gift.toml [limits.*]` 配置表；`gift-client-wasm` 维持 `no_std` 客户端产物体积预算（规范 `N-09`）。
- **形式化证明**：`proofs/lean4/Gift/` 下 **69 个 Lean 4.36.0 叶证明模块**（含 `proofs/lean4/Gift/Frontend/Gift68_TargetDerivedSyntaxQuotient.lean` — `Target-Language-Derived Quotient & Zero-Conditional-Entropy Syntax Optimality`；实时定理数以 [docs/generated/SSOT_METRICS_SNAPSHOT.md](docs/generated/SSOT_METRICS_SNAPSHOT.md) 与 [proofs/THEOREM_INDEX.md](proofs/THEOREM_INDEX.md) 为准），静态审计保持 `0 sorry`、`0 admit`、`0 custom axiom`（缺本地 `lean` 工具链时的核验边界见 [OPEN_GAPS.md](OPEN_GAPS.md)）。
- **单一诊断表与 `29/29` 自动化 SSOT 门禁**：唯一四合一诊断注册表固化于 [docs/spec/ref/diagnostics.json](docs/spec/ref/diagnostics.json)（220 条：**216 `implemented` / 0 `pending` / 4 `deprecated`**）；静态 SSOT 门禁入口 [scripts/check_ssot.py](scripts/check_ssot.py) 执行全量 **`29/29`** 项机械化校验（含 Check 25 全工作区零 Panic 与 `deny.toml` / `[workspace.lints.clippy]` 强约束门禁、Check 26 诊断注册表零 `pending` 覆盖率棘轮、**Check 27** 代码布局/永恒命名与特性门控隔离、**Check 28** WS-43/合规性检查、**Check 29** 依赖治理与 27 项最新稳定依赖 `100%` 工作区继承），全量本地实机验证入口见 [scripts/verify_all.sh](scripts/verify_all.sh) 与 [docs/governance/LOCAL_VERIFICATION_CHECKLIST.md](docs/governance/LOCAL_VERIFICATION_CHECKLIST.md)。

### 已规范（前瞻 To-Be 项归属路线图）

- 语言表层、核心语义、边界约束及架构决策文本归档于 [docs/spec/00_CONSTITUTION_AND_NUMBERS.md](docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[docs/adr/README.md](docs/adr/README.md) 与 [BOUNDARY_MANIFEST.json](BOUNDARY_MANIFEST.json)。尚未托管或待 `v1.0.0` 稳定化的前瞻项（如外部硬件 HSM/Sigstore 线上 SLSA L4 签发、生产 PQC 密钥托管及线协议长期稳定契约）统一归属 [ROADMAP.md](ROADMAP.md) 与 [STABILITY.md](STABILITY.md)。

### 已知开放缺口与诚实边界

- 历史缺口 `GAP-01`–`GAP-03` 已全部实现闭合；当前剩余诚实工程边界（`crates/gift-client-wasm` 单线程 `wasm32` `unsafe` 局部垫片、离线宿主缺少 Lean 4.36.0 `lake build` 内核复核边界、以及 `ROADMAP.md` 中 SLSA/PQC 外部托管 To-Be 项）统一维护于 **[OPEN_GAPS.md](OPEN_GAPS.md)**。
- 信任计算基（TCB）隔离、Wall 2 `{syn, sha2}` 纯化、`11/11` 全工作区非测试零 panic/越界门禁与安全审计入口直达 **[TRUST_BOUNDARY.md](TRUST_BOUNDARY.md)**。

## 仓库标识说明

当前公开仓库地址为 [`https://github.com/gift-lang/gift`](https://github.com/gift-lang/gift)（工作区元数据见 [Cargo.toml](Cargo.toml)）。
