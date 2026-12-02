> **语言**: [English](../../../../adr/ADR-066_TRUTH_ALIGNMENT_AND_CONFLICT_RESOLUTION.md) | **简体中文**

---
id: ADR-066
status: frozen
cell: I1..I5->O1..O4/Pareto
discipline: Meta/Truth-Alignment
axis: Conflict-Resolution
---

# ADR-066：仓库真实性对齐、设计冲突消解与遗留资产处置

- **状态**：`已接受（Gen 6 历史基线；工作区退役已由 ADR-070 完成，表层语法已由 ADR-072 / ADR-074 / ADR-076 收敛）`
- **日期**：2026-11-26（2026-11-27 更新，以对齐 `ADR-070`/`ADR-072`/`ADR-074` 工作区状态）
- **范围**：`docs/`、`crates/`、`proofs/lean4/`、`.github/`、`config/`、`BOUNDARY_MANIFEST.json`（历史 `legacy/` 与 `schema/` 目录树已依据 [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) 物理退役）

## 背景

在将纯 Rust 与 Lean `4.36.0` 仓库整合进主工作区之后，多个历史代次的冲突计数与遗留工件曾同时并存：早期 `v2.0` 文档声明（`12` 个关键字、`48` 条 LL(1) 产生式、双模式 `:` 缩进、`9` 个 crate）、已被取代的语言草案，以及并行的 TypeScript 与 Rust 控制面原语。

经过仓库级逐行审计，以下五项设计冲突裁决被锁定，并与归档宪章（[`docs/archive/README.md`](../../../../archive/README.md#v01-corpus-disposition)）及 [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) 对齐。

## 设计冲突裁决

### 冲突 1：表层语法基线（`12+3` / `48` LL(1) / 双模式 `:` 与 `14+3+2` / `<=44` LL(1) / 单一 `{ ... }`）
- **冲突来源**：早期 `v2.0` 工程文档与重复的 Lean 草案曾声称采用 `12+3` 关键字、`48` 条 LL(1) 产生式及 `{ ... }` / `:` 双模式缩进块。
- **已验证的实现现实**：活跃前端与 [`Gift14_Complete44LL1Grammar.lean`](../../../../../proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean) 锁定了 `14` 个全局 + `3` 个上下文 + `2` 个仅限循环（共 `19` 个）关键字、单一 `{ ... }` 块定界符、`<-` 状态转移以及 `<= 44` 条严格 LL(1) 产生式（`ll1ConflictCount = 0`）。
- **决策**：以可执行实现与机检 Lean `4.36.0` 证明为准，移除过时的重复 Lean 桥接文件，并消解生成文档中的矛盾计数。后续表层语法收敛由 [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)、[`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 推进，并最终在 [`ADR-076`](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md) 中冻结为 **21 个关键字**（`17 + 2 + 2`）。

### 冲突 2：工作区 Crate 数量与拓扑
- **冲突来源**：早期架构文档列出了 `9` 个 crate，过渡清单将计划中的 crate 标为已交付，初始整合期也曾短暂保留第十二个冻结兼容 crate（`gift-author-kernel`）。
- **已验证现实**：在做出本决策时，[`Cargo.toml`](../../../../../Cargo.toml) 包含 `11` 个活跃的纯 Rust 2024 crate（`gift-numerics`、`gift-codec`、`gift-security`、`gift-verifier`、`gift-ops`、`gift-kernel-checker`、`gift-vm`、`gift-runtime-ledger`、`gift-v1-frontend`、`gift-client-wasm`、`gift-cli`），而 `gift-author-kernel`、`schema/` 与 `legacy/` 已依据 [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) 退役（保留于只读 Git 历史中）。
- **决策**：使所有工作区文档严格对齐 [`Cargo.toml`](../../../../../Cargo.toml)，不将未交付的拆分报告为已上线。（活跃的 `v0.2.0` 双墙工作区现已演进至 **27 个 crate**，记录于 [`ADR-076`](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md) 与 [`PROJECT_STATUS.md`](../../PROJECT_STATUS.md)。）

### 冲突 3：遗留 TypeScript 资产与纯 Rust 迁移范围
- **审计发现**：遗留 TypeScript 源码分为两部分：（1）已被纯 Rust 工作区与 Lean `4.36.0` 证明套件完全取代的语言前端/语义/文档脚本；（2）已移植至 Rust 运维 crate 的控制面原语（`atomic_publish`、`worktree_settle`、`control_plane_rt`、`pitr_gdpr`）。
- **决策**：维持 100% 纯 Rust 与 Lean 的活跃工作树。在将持久不变量提取至 [`docs/archive/README.md`](../../../../archive/README.md) 后，依据 [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) 退役隔离的 `legacy/` 目录，并将 `.github/workflows/` 限制为纯 Rust 与 Lean CI，零 Bun/TypeScript 执行。

### 冲突 4：单一主干（Single-Spine）前端边界（`gift-author-kernel` 退役）
- **决策**：强制执行单一的活跃编译与 Wall 2 验真主干。一旦冻结兼容 crate `gift-author-kernel` 与 `schema/` 中的全部持久不变量被吸收到活跃 crate 与规范性文档中，两者即依据 [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) 物理退役。

### 冲突 5：遗留归档裁剪与无损知识压缩
- **决策**：将所有持久工程不变量（7 层认知分离、6 状态模型、先硬后软方法选择、区间不确定性传播、定量错误契约、工作流绑定与路径卫生）压缩至归档参考摘要（[`docs/archive/README.md`](../../../../archive/README.md#v01-corpus-disposition)），并裁剪被取代的多卷草案，同时在 Git 中保留完整历史。

## 后果

1. 活跃规范、ADR、Lean 证明与 [`Cargo.toml`](../../../../../Cargo.toml) 共享单一经验证的真实来源，零跨文档数值矛盾。
2. 自动化 SSOT 与链接检查强制保障活跃 Markdown 零断链以及活跃仓库路径全 ASCII 化。
3. 退役 `gift-author-kernel`、`schema/` 与 `legacy/` 消除了双主干漂移，同时在 Git 中保留了完整的历史可追溯性。

## MECE 与规范性交叉引用

- **十大行业领域闭合**：[`RFC-004：十大行业领域闭合`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)
- **双轴 MECE 宪法**：[`RFC-005：双轴 MECE 概念边界宪法`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- **规范性核心规范**：[`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../../../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [`spec/09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md`](../../spec/09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md) · [`spec/README.md`](../../../../../spec/README.md)
