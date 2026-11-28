# 架构总入口（Gift v0.1.0）

> **文档定位（Thin 3-View · `thin_view`）**：本文档是根目录极薄架构导航入口，不重复抄写规范正文、Crate 细节或易失计数；所有架构权威条款、边界预算与机读真源以下列核心文件为准。全仓文档主权由 [`GOVERNANCE.md`](./GOVERNANCE.md) 与 [`docs/DOMAIN_OWNERSHIP.toml`](./docs/DOMAIN_OWNERSHIP.toml) 统一治理。

## 核心架构权威直链

| 维度 | 唯一权威入口 | 覆盖范围 |
| :--- | :--- | :--- |
| **系统架构蓝图** | [`docs/architecture/ARCHITECTURE_STANDARD.md`](./docs/architecture/ARCHITECTURE_STANDARD.md) | `system_architecture` 域权威：ISO/IEC/IEEE 42010 视点、11-Crate 工作区拓扑、Zone A/B/C 三区隔离与 `GFI1`/`GFTSPAN2`/`GFC1` 线协议 |
| **单主干编译器规范** | [`docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md`](./docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md) | `compiler_pipeline` 域权威：6 阶段 `SemanticProjectIR` 管线、`EB-2` 混合自举映射、自举验证与编译门禁 |
| **信任边界与安全隔离** | [`TRUST_BOUNDARY.md`](./TRUST_BOUNDARY.md) | 三区单向依赖（`Zone C -> Zone B -> Zone A`）、目标派生栈界限、独立 2 依赖 Wall 2 验证器（`crates/gift-verifier/`）与 FFI 防火墙 |
| **12 域单一主权注册表** | [`docs/DOMAIN_OWNERSHIP.toml`](./docs/DOMAIN_OWNERSHIP.toml) | Thin 3-View（`core` / `thin_view` / `in_repo_projection`）全仓 12 域主权与机读 SSOT 绑定 |

## 双核真源与配套导航

- **可执行机器真源**：[`Cargo.toml`](./Cargo.toml)（Rust 2024 11-Crate 工作区）、[`BOUNDARY_MANIFEST.json`](./BOUNDARY_MANIFEST.json)（工作区与边界契约清单）、[`docs/spec/ref/grammar.ebnf`](./docs/spec/ref/grammar.ebnf)（P-1 22 词 LL(1) 文法）。
- **形式化证明真源**：[`proofs/README.md`](./proofs/README.md) 与 [`proofs/THEOREM_INDEX.md`](./proofs/THEOREM_INDEX.md)（Lean 4.36.0 七域无环证明，0 `sorry` / 0 `admit` / 0 自定义公理）。
- **语言宪法与决策谱系**：[`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](./docs/spec/00_CONSTITUTION_AND_NUMBERS.md) 与 [`docs/adr/ADR_LINEAGE_MASTER.md`](./docs/adr/ADR_LINEAGE_MASTER.md)。
- **架构子目录、运行手册与实时快照**：[`docs/architecture/README.md`](./docs/architecture/README.md)、[`docs/guides/ARCHITECTURE_RUNBOOK.md`](./docs/guides/ARCHITECTURE_RUNBOOK.md)、[`docs/generated/SSOT_METRICS_SNAPSHOT.md`](./docs/generated/SSOT_METRICS_SNAPSHOT.md) 与 [`docs/README.md`](./docs/README.md)。
