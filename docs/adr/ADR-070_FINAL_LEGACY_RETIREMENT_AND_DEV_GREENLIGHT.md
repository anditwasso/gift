---
id: ADR-070
status: frozen
cell: I1..I5->O1..O4/SSOT
discipline: Meta/Legacy-Retirement
axis: Zero-Residue-Dev-Readiness
---

# ADR-070：退役 `gift-author-kernel`、彻底清除 `schema/`/`legacy/`/`examples/第一层作者/` 与开发准入门禁

- **状态**：`已采纳（开发前全仓清零终态；v1.0 统一表层与 16 格封闭证明由 ADR-072 / ADR-074 正式承接）`
- **日期**：2026-11-27
- **裁决范围**：`Cargo.toml`、`crates/gift-author-kernel/`、`schema/`、`legacy/`、`examples/`、`config/`、`scripts/`、`docs/adr/`

---

## 1. 精华 100% 吸收核验（先吸收，后清零）

在执行最终物理清零前，全部剩余历史设计资产中的唯一工程精华均已吸收至现役权威规范与纯 Rust Crate：

| 历史资产来源 | 吸收的唯一核心精华 | 现役落位 |
| :--- | :--- | :--- |
| `crates/gift-author-kernel/`（51 源码 / 32.1K LOC） | `core_closure_lock`、`merkle_slsa`、`dbsp_zset`、`escrow_crdt`、`epoch_migration_4d`、`pass5_causal_ui`、`lean_exporter`、`quint_exporter`、`bitemporal_chisholm` | 已 100% 吸收入 `gift-kernel-checker`、`gift-security`、`gift-runtime-ledger`、`gift-v1-frontend` |
| `schema/`（72 文件 / 908 KB） | 局部重规划契约、两阶段绑定选型/锁定、显式目标画像、需求结构化追溯槽位 | [`SPEC-M3`](../archive/README.md#v01-corpus-disposition)（§4）与 [`SPEC-INFO-01`](../archive/README.md#v01-corpus-disposition)（§5） |
| `examples/reference-workspace/`（3 YAML） | 受控人工豁免 TTL 逃生舱契约（签发主体/作用范围/TTL/审计理由/复核） | [`SPEC-M3`](../archive/README.md#v01-corpus-disposition)（§4 第 4 项） |
| `config/external-capabilities/` & `scripts/verify_and_package_v27.sh` | 外部能力边界登记与串行低内存验证流程 | [`BOUNDARY_MANIFEST.json`](../../BOUNDARY_MANIFEST.json) 与 `scripts/verify_all.sh` |

## 2. 物理清零清单（零活跃消费者）

经全仓引用审计，`crates/gift-author-kernel/` 在工作区内无任何其他 Crate 依赖（`gift_author_kernel` 跨 Crate 引用数 = `0`），且其 `tests/reader.rs` 是锁死 `schema/`、`examples/第一层作者/` 与 `legacy/` 的唯一锚点。据此执行原子退役：

- **移除并物理删除**：`crates/gift-author-kernel/`、`schema/`（72 文件）、`examples/第一层作者/`（11 文件，消除全仓最后 1 个非 ASCII 路径）、`legacy/`（4 文件）、`examples/reference-workspace/`（3 文件）、`config/external-capabilities/`、`config/verification/`、`scripts/isolate_legacy_ts_control_plane.sh`、`scripts/verify_and_package_v27.sh`、`docs/generated/00_constitution_and_adrs/ADR_REGISTRY.md`。
- **稳态命名归一**：`docs/adr/ADR_LINEAGE_MASTER_001_TO_065.md` 更名为稳态 [`docs/adr/ADR_LINEAGE_MASTER.md`](ADR_LINEAGE_MASTER.md)（覆盖 `ADR-001`–`ADR-070`，并向后承接 `ADR-072`/`ADR-074`）；脚本收口为唯一 `scripts/verify_all.sh` + `scripts/verify_lean_zero_sorry.sh`。
- **无损历史锚点**：所有被剪枝/退役资产均完整保留于 Git 历史提交 `2157b750`、`1e1258e5` 与 `a691c990`，可随时只读检出。

## 3. 正式开发前工作区基线（11-Crate 纯净单仓）与 `ADR-072`/`ADR-074` 谱系承接

工作区收敛为 **11 个现役纯 Rust 2024 Crate**（全部 `#![forbid(unsafe_code)]`、100% 活跃源码 `@spec(...)` 覆盖、全仓 0 非 ASCII 路径、57 个 Lean `4.36.0` 模块 0 `sorry`），与 [`00_CONSTITUTION_AND_NUMBERS.md`](../archive/README.md#v01-corpus-disposition)（`N-10`）及根目录 [`Cargo.toml`](../../Cargo.toml) 完全一致，正式进入编译器主干开发阶段。

- **v1.0 统一表层与 16 格封闭证明后续承接**：在 `ADR-070` 确立的 11-Crate 零残留基线之上，由 **[`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)**（取代历史过渡稿 `ADR-071`）作为统一 v1.0 极简正交表层、单一 `Outcome4<T, E>` 恢复格与 16 格封闭证明收敛的正式后继决策，规范层闭合 [`ADR-068`](superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md) §5 登记的 `GAP-01..03`，指导后续按 [`ADR-068`](superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md) P2–P3 完成剩余兼容用例迁移与唯一主干归一。
