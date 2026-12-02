> **语言**: [English](../../../../adr/ADR-069_WORLD_STANDARD_UNIFICATION_AND_LEGACY_DISPOSITION.md) | **简体中文**

---
id: ADR-069
status: frozen
cell: I1..I5->O1..O4/SSOT
discipline: Meta/Standard-Unification
axis: Full-Convergence-And-Disposal
---

# ADR-069：全仓标准统一、单一主干收敛与遗留资产处置

- **状态**：`已接受（Gen 6 历史处置基线；物理退役已由 ADR-070 完成；Clean Spec v1.0 双墙架构已收敛于 ADR-076）`
- **日期**：2026-11-27
- **范围**：仓库目录卫生、单一主干编译器收敛、ISO/IEC/IEEE 42010 文档架构以及历史与冗余资产的最终处置

## 1. 统一单一主干编译器基线（Gen 6 历史记录）

在做出本决策时，Gift 收敛至单一的四层权威链与单一编译主干，以消除双轨文档与实现漂移：

1. **统一表层语法**：
   - 三个不可约简的意图原语（`Entity+Law`、`Causal Rule`、`World Boundary`）与六个正交意图槽位。
   - 单一 `{ ... }` 块定界符、零冲突 LL(1) 语法、纯绑定与显式状态转移分离，以及 Perceus `refcount == 1` 原地复用。（后续语法收敛经由 [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 推进，最终在 [`ADR-076`](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md) 锁定为冻结的 21 词 Clean Spec v1.0 语法。）
2. **单一编译主干与独立验真器**：
   - 单一前端流水线降级至统一 SSA/IR 主干与独立 Wall 2 验真，外部 OS/FFI 依赖隔离于 Zone C 防火墙（`catch_unwind` + `Untrusted<T>` + `within`）之后。
   - 确定性 Wasm 客户端边界（`< 16 KiB` 微客户端预算）与纯 Rust 运维控制面原语（`atomic_publish`、优雅排空、GDPR PITR 墓碑）。
   - 注：Gen 6 记录的早期 `{syn, sha2}` Wall 2 验真器与 `GFC1 v2` 证书基线，此后已被 [`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../../spec/06_VERIFICATION_AND_WALL2_TCB.md) 与 [`ADR-076`](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md) 所锁定的物理隔离 **零外部依赖 Wall 2 TCB** 与 **`GFC3-v1 Raw`** 协议取代。
3. **诚实演进边界**：
   - 遗留移除按 [`ADR-068`](superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md)（现已取代）跟踪的分阶段门禁推进，未闭环的实现缺口均明确记录而非掩盖。

## 2. 规范性资产处置矩阵

| 处置类别 | 资产路径 | 处理结果 | 依据与消费方验证 |
| :--- | :--- | :--- | :--- |
| **永久删除（冗余 / 缓存残留）** | `target/`、本地 IDE 缓存目录、过渡期集成清单以及重复的遗留 ADR 谱系表 | **物理删除** | 构建缓存、临时代理草稿日志与冗余索引，在构建与测试中零活跃消费方。 |
| **归档（历史治理与台账）** | 过渡期治理目录与收敛台账 | **只读归档** | 持久工程治理规则已提炼至全 ASCII 的 [`GOVERNANCE.md`](../../GOVERNANCE.md)，消除非 ASCII 活跃路径与台账漂移。 |
| **物理退役（遗留兼容内核与控制面）** | `legacy/`、`crates/gift-author-kernel/`、遗留非 ASCII 示例目录、`schema/` | **按 `ADR-070` 退役** | 在 100% 持久不变量被活跃 crate 与规范性文档吸收后，四个目录树均依据 [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) 从活跃工作树移除（保留于只读 Git 历史中），并由 [`BOUNDARY_MANIFEST.json`](../../../../../BOUNDARY_MANIFEST.json) 守卫。 |
| **活跃单一真实来源（SSOT）** | 规范性 `spec/` 目录树、`docs/adr/`（[`ADR_LINEAGE_MASTER.md`](ADR_LINEAGE_MASTER.md) 与 [`README.md`](README.md)）、[`GOVERNANCE.md`](../../GOVERNANCE.md)、`proofs/lean4/` 与 [`Cargo.toml`](../../../../../Cargo.toml) 工作区 crate | **活跃且受 CI 门控** | 由自动化零漂移、链接完整性、全 ASCII 路径与 Lean 公理审计 CI 门禁强制保障。 |

## MECE 与规范性交叉引用

- **十大行业领域闭合**：[`RFC-004：十大行业领域闭合`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)
- **双轴 MECE 宪法**：[`RFC-005：双轴 MECE 概念边界宪法`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- **规范性核心规范**：[`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../../spec/06_VERIFICATION_AND_WALL2_TCB.md) · [`spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md`](../../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md) · [`spec/09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md`](../../spec/09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md) · [`spec/README.md`](../../spec/README.md)
