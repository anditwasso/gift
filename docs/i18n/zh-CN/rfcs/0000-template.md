> **语言**: [English](../../../../rfcs/0000-template.md) | **简体中文**

# RFC 0000：`<简明、描述性标题>`

- **特性名称（Feature Name）**：`<short_snake_case_identifier>`
- **开始日期（Start Date）**：`YYYY-MM-DD`
- **RFC PR**：`https://github.com/sec-platform/gift/pull/0000`
- **跟踪议题（Tracking Issue）**：`https://github.com/sec-platform/gift/issues/0000`
- **状态（Status）**：`Draft`（`Draft` | `FCP` | `Accepted` | `Implemented` | `Postponed` | `Rejected` | `Superseded`）
- **受影响接口面（Affected Surface(s)）**：`<Clean Spec Grammar | Compiler IR | Wall 2 TCB | Lean 4 Proofs | CLI / LSP | Wire ABI | Governance>`
- **稳定性层级（Stability Tier）**：`<Frozen | Experimental>`（依据 [`STABILITY.md`](../STABILITY.md)）

## 1. 摘要

用 1–2 个简明段落概括拟议变更及其可观测结果。

## 2. 动机与问题陈述

- 本 RFC 解决何种具体的工程、验证或人机工学问题？
- 为何无法在不修改冻结接口面的前提下，通过现有 Clean Spec 语法结构、标准库模块或后端 Pass 干净地解决该问题？
- 哪些具体用例或失效模式驱动了本提案？

## 3. 指南级说明

通过最小合法的 Gift 示例清晰阐述本提案，展示变更前后的行为差异，以及与 `always`/`keep`/`never`、`unit` 量纲、`port` 边界或 `Outcome4` 四态结果模型的交互方式。

## 4. 参考级规范

- **词法与文法变更**：对 [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) 与 [`spec/machine/grammar_21word.ebnf`](../../../../spec/machine/grammar_21word.ebnf) 的精确增量，或明确声明“无”。
- **静态语义与 IR**：类型、效应/区域、MVS-2a 可变值语义内存模型规则或 `UpqNode` IR 变更（[`spec/machine/upq_spine_v1.json`](../../../../spec/machine/upq_spine_v1.json)）。
- **代码生成与运行时行为**：对直接发射器、Cranelift、Rust-0 极简可审计子集与 `UpqVm` 确定性虚拟机执行的影响。
- **诊断信息**：在 [`spec/machine/diagnostics_v1.json`](../../../../spec/machine/diagnostics_v1.json) 中的新增或更新项。

## 5. Clean Spec 关键字预算与 LL(1) 文法影响

> **强制门禁 1** — 参考：[`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../spec/00_CONSTITUTION_AND_BOUNDARIES.md)、[`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md)、[`spec/machine/grammar_21word.ebnf`](../../../../spec/machine/grammar_21word.ebnf)。

| 指标 | 当前基线（`v0.2.0`） | 拟议增量 | 变更后总计 |
| :--- | :--- | :--- | :--- |
| 全局保留关键字 | `17` | `+0` | `17` |
| 上下文关键字 | `2`（`in`、`by`） | `+0` | `2` |
| 仅限循环关键字 | `2`（`break`、`continue`） | `+0` | `2` |
| Clean Spec v1.0 关键字总计 | `21` | `+0` | `21` |
| 禁用词素（`;`、`?.`、`@`、`/*`） | `0` | `+0` | `0` |
| LL(1) 文法冲突 | `0` | `+0` | `0` |

- [ ] 确认 `python -B spec/machine/check_clean_spec.py` 与 `just spec-check` 在零 LL(1) 冲突下通过。
- [ ] 对任何非零语法增量给出针对正交吸收原则的充分论证。

## 6. Wall-2 独立可信计算基（TCB）与安全边界影响

> **强制门禁 2** — 参考：[`TRUST_BOUNDARY.md`](../TRUST_BOUNDARY.md)、[`BOUNDARY_MANIFEST.json`](../../../../BOUNDARY_MANIFEST.json)、[`STABILITY.md`](../STABILITY.md)。

- **隔离 TCB（`crates/gift-tcb-core/`、`tcb/`、`bin/gift-verifier/`）影响**：说明对验证规则、微内核或 SLOC 余量的精确变更（或明确声明“零 Wall 2 TCB 影响”）。
- **Unsafe 与依赖策略**：确认全部 27 个 crate 均强制 `#![forbid(unsafe_code)]`，且 Wall 2 保持 `0` 第三方依赖（`just dag`、`just sloc`）。
- **证据格与区域隔离**：确认 `Trust ⊑ Dst ⊑ Proven` 单调性（`crates/gift-tcb-core::EvidenceLevel`）及三区制（Zone A / B / C）隔离。

- [ ] 保持 `crates/gift-tcb-core/`、`tcb/` 与 `bin/gift-verifier/` 的 SLOC 约束与零外部依赖隔离。
- [ ] 全部 crate 均保持 `#![forbid(unsafe_code)]`。
- [ ] 保持 Zone A / B / C 隔离；无隐式环境 I/O 或非确定性状态进入纯验证路径。

## 7. Lean 4 可靠性证明义务

> **强制门禁 3** — 参考：[`proofs/README.md`](../proofs/README.md)、[`proofs/lean4/Audit/AxiomCheck.lean`](../../../../proofs/lean4/Audit/AxiomCheck.lean)、[`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../spec/06_VERIFICATION_AND_WALL2_TCB.md)。

- **受影响的 Lean 领域/模块**：指出 `proofs/lean4/Gift/` 下受影响的领域，并更新 [`spec/machine/proof_registry_v1.json`](../../../../spec/machine/proof_registry_v1.json)。
- **可判定性分类**：将静态检查分类为可判定、带诚实停机（`decide`）的燃料有界判定，或超出静态可判定性边界。

- [ ] 已识别并登记所需的 Lean 4.36.0 定理。
- [ ] 已通过 `just proofs` 验证 `0 sorry`、`0 admit` 且仅使用标准公理。

## 8. 向后兼容性与 Edition 分析

> **强制门禁 4** — 参考：[`STABILITY.md`](../STABILITY.md)、[`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`](../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md)。

- **SemVer 与 Edition 分类**：补丁版（`0.2.z`）、次版本（`0.y.0`）、主版本或受 Edition 门控的变更。
- **线协议与工具链兼容性**：对 `GFC3-v1`、`GFI2`、`GFTSPAN1`、`GFABI1`、`GFTREC01`、`giftc`、`gift-verifier`、`gift-ops`、LSP/MCP 的影响。
- **弃用与迁移**：若具破坏性，给出告警策略与 `giftc fix` 迁移方案。
- **发布与回滚恢复**：指明受影响的消费者、数据与兼容性测试夹具；明确发布信号、回滚触发条件，以及回滚后旧状态与旧接口仍可用的证据。

## 9. 缺点、替代方案与既有工作

- 维护成本、复杂度、编译耗时或认知负担权衡。
- 曾认真评估的替代方案及否决理由。
- 相关既有工作（Rust、Lean 4、Dafny、Verus、Koka、SPARK 等）。

## 10. 未决问题与实施计划

- 进入 FCP 前需解决的开放问题。
- 指明实际消费者、正向与负向验收用例，以及闭环所需的可观测证据；若涉及部署声明，说明生产反馈与观测窗口。
- 跨越 [`spec/`](../spec/README.md)、[`docs/adr/`](../docs/adr/README.md)、`proofs/lean4/`、Rust crates、[`PROJECT_STATUS.md`](../PROJECT_STATUS.md)、[`OPEN_GAPS.md`](../OPEN_GAPS.md)、`just docs-sync` 与 `just gates` 的具体闭环步骤。
