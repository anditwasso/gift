> **语言**: [English](../../../../adr/ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) | **简体中文**

---
id: ADR-070
status: frozen
cell: I1..I5->O1..O4/SSOT
discipline: Meta/Legacy-Retirement
axis: Zero-Residue-Dev-Readiness
---

# ADR-070：`gift-author-kernel` 退役、遗留目录树移除与开发就绪门禁

- **状态**：`已接受（Gen 6 开发前净空基线；后续表层语法与双墙收敛见 ADR-072 / ADR-074 / ADR-076）`
- **日期**：2026-11-27
- **范围**：`Cargo.toml`、`crates/gift-author-kernel/`、`schema/`、`legacy/`、`examples/`、`config/`、`scripts/`、`docs/adr/`

## 1. 完整不变量吸收验证（先吸收、后退役）

在物理移除之前，剩余遗留设计资产中的全部持久工程不变量均已吸收至活跃规范性文档与纯 Rust crate 中：

| 遗留资产来源 | 已吸收的持久不变量 | 活跃目标位置 |
| :--- | :--- | :--- |
| `crates/gift-author-kernel/`（51 个源文件 / 32.1K LOC） | `core_closure_lock`、`merkle_slsa`、`dbsp_zset`、`escrow_crdt`、`epoch_migration_4d`、`pass5_causal_ui`、`lean_exporter`、`quint_exporter`、`bitemporal_chisholm` | 吸收至活跃编译器、安全、运行时与验证 crate |
| `schema/`（72 个文件 / 908 KB） | 局部重规划契约、两阶段绑定选择/锁定、显式目标配置文件、结构化需求可追溯槽位 | 提炼至归档规范（[`docs/archive/README.md`](../archive/README.md#v01-corpus-disposition)）与规范性 Clean Spec v1.0 |
| `examples/reference-workspace/`（3 个 YAML 文件） | 受控人工豁免 TTL 逃生口契约（签发者、作用域、TTL、审计依据、复核） | 提炼至治理与验证边界规范 |
| `config/external-capabilities/` 与已退役验证脚本 | 外部能力边界注册表与串行低内存验证流程 | [`BOUNDARY_MANIFEST.json`](../../../../../BOUNDARY_MANIFEST.json) 与活跃 CI 验证脚本 |

## 2. 物理退役清单（零活跃消费方）

全仓引用审计确认对 `crates/gift-author-kernel/` 的跨 crate 依赖为零（`gift_author_kernel` 引用数 = `0`），其内部的 `tests/reader.rs` 是 `schema/`、遗留非 ASCII 示例目录与 `legacy/` 的唯一剩余消费方。据此执行了以下原子退役操作：

- **物理移除**：`crates/gift-author-kernel/`、`schema/`（72 个文件）、遗留非 ASCII 示例目录（11 个文件，消除了活跃目录树中最后一处非 ASCII 路径）、`legacy/`（4 个文件）、`examples/reference-workspace/`（3 个文件）、`config/external-capabilities/`、`config/verification/`、遗留 TypeScript 隔离与过渡期打包脚本，以及重复生成的 ADR 注册表。
- **稳态命名**：将 ADR 谱系跟踪整合至 [`ADR_LINEAGE_MASTER.md`](ADR_LINEAGE_MASTER.md)，覆盖完整 ADR 序列且不带版本化文件名后缀。
- **无损历史保存**：所有被裁剪和退役的目录树均可在只读 Git 历史中永久检索。

## 3. 净空工作区基线与谱系延续

遗留目录树退役后，工作区以 100% `#![forbid(unsafe_code)]` Rust 2024 crate、零非 ASCII 活跃路径以及与 [`Cargo.toml`](../../../../../Cargo.toml) 对齐的零 `sorry` Lean `4.36.0` 证明进入主干开发。

- **后续谱系**：在此零残留基线之上，[`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 推进了表层语法与 `Outcome4` 收敛（关闭了此前在已取代 [`ADR-068`](superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md) 中记录的缺口），最终汇聚为 [`ADR-076`](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md) 与 [`ADR-077`](ADR-077_FIVE_PLANE_SSOT_DOCUMENTATION_ARCHITECTURE.md) 锁定的 27-crate 双墙 Clean Spec v1.0 架构。

## MECE 与规范性交叉引用

- **十大行业领域闭合**：[`RFC-004：十大行业领域闭合`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)
- **双轴 MECE 宪法**：[`RFC-005：双轴 MECE 概念边界宪法`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- **规范性核心规范**：[`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [`spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md`](../../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md) · [`spec/09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md`](../../spec/09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md) · [`spec/README.md`](../../spec/README.md)
