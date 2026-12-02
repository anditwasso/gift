> **语言**: [English](../../../../rfcs/README.md) | **简体中文**

# Gift 语言与架构 RFC 流程

征求意见稿（RFC）流程为 Gift 语言、编译器架构、Wall-2 独立可信计算基（TCB）、形式化证明义务、线协议格式、领域闭环标准库及治理规则的重大变更提供结构化的提案、评审与共识达成路径。

本流程在 [GOVERNANCE.md](../GOVERNANCE.md) 框架下运行，并强制执行 [STABILITY.md](../STABILITY.md)、[Clean Spec v1.0](../spec/00_CONSTITUTION_AND_BOUNDARIES.md) 与 [MECE 概念边界宪法（`RFC-005`）](../docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) 所定义的不变量。

## 1. 何时必须提交 RFC

任何涉及以下范围的变更，在合并实现代码之前**必须**先通过 RFC：

- 修改 **21 关键字 Clean Spec v1.0 表面语法**（`17` 个全局关键字 + `2` 个上下文关键字 `in`/`by` + `2` 个仅限循环关键字 `break`/`continue`）、禁用词素（`;`、`?.`、`@`、`/*`），或 [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) 与 [`spec/machine/grammar_21word.ebnf`](../../../../spec/machine/grammar_21word.ebnf) 中的 LL(1) 文法产生式。
- 变更 **Wall-2 独立可信计算基（TCB）边界**（`crates/gift-tcb-core`、`tcb/*`、`bin/gift-verifier`）、[`BOUNDARY_MANIFEST.json`](../../../../BOUNDARY_MANIFEST.json)、Wall 2 零外部依赖/SLOC 约束、三区制（Zone A / B / C）隔离或证据格（`Trust ⊑ Dst ⊑ Proven`）。
- 变更 **Lean 4.36.0 可靠性证明义务**、公理审计规则（[`AxiomCheck.lean`](../../../../proofs/lean4/Audit/AxiomCheck.lean)）或 [`proofs/README.md`](../proofs/README.md) 中的证明领域 DAG。
- 修改**冻结接口面**、**MECE 概念边界**（[`RFC-005`](../docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)），或 [`STABILITY.md`](../STABILITY.md) 界定的**源码破坏性 / Edition 门控变更**。
- 变更已稳定化的公共**线协议或证书 ABI**（`GFC3-v1`、`GFI2`、`GFTSPAN1`、`GFABI1`、`GFTREC01`），或引入重大的 `giftc` / `gift-verifier` / `gift-ops` 架构契约。
- 修订 [`GOVERNANCE.md`](../GOVERNANCE.md) 或本 RFC 流程本身。

以下情形**无需** RFC：恢复规范一致性的缺陷修复、保持语义与 Wall 2 边界不变的内部优化、强化既有不变量的正向示例/基准/定理，以及非规范性文档澄清。

## 2. RFC 生命周期

1. **前置讨论（Pre-RFC Discussion）**：在撰写完整提案前，先在 GitHub Issue 或 Discussion 中概述问题。
2. **起草（Drafting）**：将 [`0000-template.md`](0000-template.md) 复制为 `rfcs/0000-short-descriptive-name.md`（ASCII kebab-case），完成全部四项强制架构门禁（§3），并提交标题为 `RFC: <concise title>` 的 PR。
3. **技术评审（Technical Review）**：围绕规范极简性、正交性、MECE 边界纪律与 Wall 2 TCB 安全性回应评审意见。
4. **最终意见征询期（FCP）**：当评审收敛至**合并**、**关闭**或**暂缓**时，由维护者发起 **10 个自然日 FCP**（涉及治理或宪法底线不变量时依据 [GOVERNANCE.md](../GOVERNANCE.md#43-宪法底线不可豁免不变量) 为 **14 天**）。
5. **裁决与编号（Disposition & Numbering）**：获批提案分配顺序编号，移入 [`docs/rfcs/`](../docs/rfcs/) 规范目录，关联实现跟踪议题；若涉及规范更新，须在 [`docs/adr/`](../docs/adr/README.md) 配套新增 ADR。

## 3. 强制架构门禁

| 门禁 | 要求 | 权威参考 |
| :--- | :--- | :--- |
| **1. Clean Spec 关键字与 LL(1) 影响** | 声明精确关键字增量（`17 + 2 + 2 = 21`），保持零 LL(1) 冲突与禁用词素（`;`、`?.`、`@`、`/*`），并通过 `just spec-check` 验证。 | [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [`spec/machine/grammar_21word.ebnf`](../../../../spec/machine/grammar_21word.ebnf) |
| **2. Wall 2 TCB 与安全边界影响** | 声明对 `crates/gift-tcb-core/`、`tcb/`、`bin/gift-verifier/`、[`BOUNDARY_MANIFEST.json`](../../../../BOUNDARY_MANIFEST.json)、`#![forbid(unsafe_code)]`、Zone A / B / C 隔离与证据格的影响。 | [`TRUST_BOUNDARY.md`](../TRUST_BOUNDARY.md) · [`BOUNDARY_MANIFEST.json`](../../../../BOUNDARY_MANIFEST.json) |
| **3. Lean 4 可靠性证明义务** | 明确所需 Lean 4.36.0 模块与定理，保持 `0 sorry` / `0 admit` / 仅标准公理，并通过 `just proofs` 验证。 | [`proofs/README.md`](../proofs/README.md) · [`proofs/lean4/Audit/AxiomCheck.lean`](../../../../proofs/lean4/Audit/AxiomCheck.lean) |
| **4. 兼容性、MECE 与 Edition 分析** | 划分对冻结面与实验面的影响、MECE 概念边界、SemVer 规则、`GFC3-v1`/`GFI2`/`GFABI1` 兼容性及迁移支持。 | [`STABILITY.md`](../STABILITY.md) · [`RFC-005`](../docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) · [`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`](../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) |

## 4. RFC 与 ADR 的关系

- **提案工作区（`rfcs/`）**：存放标准提案模板（[`0000-template.md`](0000-template.md)）、流程规则与社区草案提案。
- **规范 RFC 目录（`docs/rfcs/`）**：存放已纳入文档单一事实来源（SSOT）的现行架构与宪法级 RFC 规范（`RFC-001` 至 `RFC-005`）。
- **架构决策记录（`docs/adr/`）**：由 [`docs/ARCHITECTURE.toml`](../../../ARCHITECTURE.toml) 引用的批准后规范决策记录。凡触及规范或冻结边界的已批准 RFC，必须配套新增 ADR 并通过 `just gates`。

## 5. RFC 索引

| RFC | 标题 | 状态 | 文件 |
| :--- | :--- | :--- | :--- |
| `0000` | 标准 RFC 提案模板 | 模板 | [`0000-template.md`](0000-template.md) |
| `RFC-001` | 摆脱 `I64` 标量宇宙与整合原生代码生成 | 规范性预实现规范 | [`../docs/rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md`](../docs/rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md) |
| `RFC-002` | 真正的 GFC3 契约降级、物理独立 Wall 2 验证与 Charon/Aeneas L3 提取 | 规范性预实现规范 | [`../docs/rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md`](../docs/rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md) |
| `RFC-003` | 零漏洞运行时、真 C-ABI 防火墙、侧信道消除与 SSOT 治理闭环 | 规范性预实现规范 | [`../docs/rfcs/RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md`](../docs/rfcs/RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) |
| `RFC-004` | 十大行业闭环、双污点格与零关键字标准库扩展 | 规范性架构与标准库闭环规范 | [`../docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md`](../docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) |
| `RFC-005` | 双轴 MECE 概念边界宪法 | 规范性宪法（`Gift Core v1.0`） | [`../docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md`](../docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) |
