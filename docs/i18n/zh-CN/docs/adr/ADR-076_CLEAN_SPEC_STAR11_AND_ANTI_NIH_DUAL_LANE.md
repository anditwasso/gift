> **语言**: [English](../../../../adr/ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md) | **简体中文**

# ADR-076：Clean Spec v1.0 21 词闭合、27-Crate 双墙拓扑与双轨 Anti-NIH 架构

- **状态**：`accepted`（`v0.2.0` 基线）
- **日期**：`2026-12-01`
- **取代 / 承接**：[`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)、[`ADR-073`](ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)、[`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)、[`ADR-075`](ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md)
- **权威锚点**：[`Clean Spec v1.0`](../../spec/README.md) · [`Cargo.toml`](../../../../../Cargo.toml) · [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) · [`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`](../architecture/ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md) · [`Domain Atlas`](../domains/README.md) · [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)

## 1. 背景与动机

早期的 `v0.1` 原型采用探索性的 11/14-crate 布局与 22 关键字词表，同时在前端草案与文档中混用了遗留内部命名。当 128-bit `UpqNode` GPQ-SSA 编译器主干、十二个 `#![no_std]` 领域验证微核以及多目标原生/Cranelift 工业后端趋于稳定后，工作区、语言规范、信任边界与领域扩展模型亟需在 [双轴 MECE 概念边界宪法（`RFC-005`）](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) 下完成一次正交收敛。

## 2. 核心架构决策

1. **已冻结的 Clean Spec v1.0 表层语法（`21` 个关键字，`17 + 2 + 2`）**：
   - 将 `within` 提升为第 17 个全局关键字，消除 `within (...) { ... }` 块中的 LL(1) 前瞻歧义；保留 `in`/`by` 为 2 个上下文关键字、`break`/`continue` 为 2 个仅限循环关键字。
   - 将舍入模式与领域专用抽象下沉为类型与标准库模块，得到 `202` 条扩展语法产生式且 **0 个 LL(1) 冲突**。
   - 将所有规范性说明与机读清单整合至 [`spec/`](../../spec/README.md) 与 [`spec/machine/`](../../../../../spec/machine/)。
2. **27-Crate 双墙拓扑（`Wall 1 ⊥ Wall 2`）与三二进制职责划分**：
   - **Wall 1（`12` 个 Crate）**：`crates/gift-{ir,syntax,typeck,mem,effect,verify,codegen,runtime,lsp,ops-core}` 与 `bin/{giftc,gift-ops}`。工业级依赖（Cranelift、`wasm-encoder`/`wasmparser`、`egg`、`blake3`、`clap`、`miette`、`lsp-types`、`serde`、`toml`）在 4 层 Anti-NIH 轮子隔离机制下置于显式 Cargo feature 之后，同时保留 `--no-default-features` 零第三方依赖自举路径。
   - **Wall 2（`15` 个 Crate，Wall-2 硬安全不变量）**：`crates/gift-tcb-core`（出度 `0`）、`12` 个领域微核 `tcb/gift-mk-*`、`tcb/gift-verdict-mux` 与 `bin/gift-verifier` 严格强制执行 `0` 外部依赖、全部 14 个 Wall 2 库 crate 启用 `#![no_std]`、全部 27 个 crate 根启用 `#![forbid(unsafe_code)]`，以及 `src/` 内 `0` 内联测试（零任意 LOC/SLOC 上限）。
   - **三二进制职责拆分**：`giftc`（编译、检查、格式化、LSP/MCP）、`gift-verifier`（物理独立的 Wall 2 证书与差分检查器）以及 `gift-ops`（部署、合规与运维工具），由 [工作区 DAG 检查器](../../../../../scripts/check_star11_dag.py)（`just dag`）与 [`scripts/check_tcb_sloc.py`](../../../../../scripts/check_tcb_sloc.py)（`just sloc`）机械强制执行。
3. **零关键字十大行业领域闭合**：
   - 所有十个垂直行业架构（`D01`–`D10`）均直接在已冻结的 21 词核心、`std.*` 模块与 Zone A/B/C 边界上组合构建，不新增全局关键字，也不扩大 Wall 2 TCB 表面，详见 [领域图谱](../domains/README.md) 与 [`RFC-004`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)。
4. **统一证明层级（`T0`–`T3`）与诚实缺口台账**：
   - 证明声明遵循 [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) 与 [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) 定义的统一 `T0`–`T3` 体系：96 个 Lean 4 模块（`0 sorry`、`0` 自定义公理）确立抽象健全性，而 `gift-verifier` Gate 1 与 `--verify-diff` 提供活跃的机械检查路径。
   - 未闭环工作——包括端到端源码到 GFC3 降级、Gate 2–4 接线、Stage-2 自举与持久化 `gift-ops` 存储——透明地追踪于 [`OPEN_GAPS.md`](../../OPEN_GAPS.md)。
5. **五平面 SSOT 与 Diátaxis 对齐**：
   - 文档归属权、机算工作区事实投影与 Diátaxis 导航由 [`ADR-077`](ADR-077_FIVE_PLANE_SSOT_DOCUMENTATION_ARCHITECTURE.md) 与 [`DOCS_ARCHITECTURE.md`](../governance/DOCS_ARCHITECTURE.md) 规范。

## 3. 后果与强制门禁

- 任何重新引入已退役 `v0.1` 命名、削弱 Wall 2 零外部依赖边界、违反 MECE 概念边界归属权或夸大未闭环能力的提交，均会被 [`scripts/verify_v02_world_standard.py`](../../../../../scripts/verify_v02_world_standard.py)、`just dag`、`just sloc`、`just spec-check` 与 `just docs-check` 拒绝。
