# Gift 文档索引与导航

本目录遵循 **Diátaxis** 四象限信息架构，将**人工编写权威层**与**自动生成只读投影层**物理隔离，确保所有规范、架构文档与操作指南均可在 2 次点击内直达。

> **语言与合规约定**：所有规范、ADR、架构参考与指南均采用正式简体中文；法律合规与社区治理文件（`LICENSE`、`NOTICE`、`CITATION.cff`、`GOVERNANCE.md`、`TRADEMARK.md`、`MAINTAINERS.md`、`STABILITY.md`、`rfcs/`、`.github/SECURITY.md`、`.github/CODE_OF_CONDUCT.md`）保持英文。

## 1. 双通道快速入口

| 读者角色 | 推荐入口 | 适用场景 |
| :--- | :--- | :--- |
| **人类开发者** | [`QUICKSTART_HUMAN_5MIN.md`](./guides/QUICKSTART_HUMAN_5MIN.md) | 5 分钟完成环境校验、运行首个示例并理解基本核验工作流。 |
| **AI 编码代理** | [`llms.txt`](../llms.txt) · [`AI_AGENT_ZERO_SHOT_COOKBOOK.md`](./guides/AI_AGENT_ZERO_SHOT_COOKBOOK.md) | 获取最小权威上下文路由，并按零样本编写手册生成合规代码。 |

## 2. Diátaxis 四象限主导航

| 象限 | 导向 | 核心入口 | 覆盖范围 |
| :--- | :--- | :--- | :--- |
| **学（Tutorials）** | 面向学习 | [`guides/README.md`](./guides/README.md) · [`QUICKSTART_HUMAN_5MIN.md`](./guides/QUICKSTART_HUMAN_5MIN.md) · [`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](./guides/FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md) | 指南总索引、5 分钟快速上手教程与端到端 Gift-to-Rust-0 旗舰示例。 |
| **做（How-to Guides）** | 面向任务 | [`ROSETTA_STONE_MIGRATION_GUIDE.md`](./guides/ROSETTA_STONE_MIGRATION_GUIDE.md) · [`ARCHITECTURE_RUNBOOK.md`](./guides/ARCHITECTURE_RUNBOOK.md) · [`CLOSED_LOOP_PLAYBOOK_EN.md`](./guides/CLOSED_LOOP_PLAYBOOK_EN.md) · [`MIGRATION_EN.md`](./guides/MIGRATION_EN.md) · [`LOCAL_VERIFICATION_CHECKLIST.md`](./governance/LOCAL_VERIFICATION_CHECKLIST.md) | 跨语言迁移指南、日常校验与受限容器串行运行手册、英文四阶段闭环与多语言仓迁移操作手册、本地静态门禁与验证清单。 |
| **查（Reference & Normative Specs）** | 面向查阅 | [`spec/README.md`](./spec/README.md) · [`spec/00_CONSTITUTION_AND_NUMBERS.md`](./spec/00_CONSTITUTION_AND_NUMBERS.md) · [`spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](./spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md) · [`spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md`](./spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md) · [`spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](./spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md) · [`spec/SEMANTIC_LIFTER_BOUNDARY_SPEC.md`](./spec/SEMANTIC_LIFTER_BOUNDARY_SPEC.md) · [`reference/CLI_REFERENCE.md`](./reference/CLI_REFERENCE.md)（分册：[`core_commands.md`](./reference/cli/core_commands.md) · [`workspace_and_ops.md`](./reference/cli/workspace_and_ops.md) · [`analysis_and_interop.md`](./reference/cli/analysis_and_interop.md)） · [`reference/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](./reference/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md) | 规范总索引、冻结语言与系统规范（含 `docs/spec/ref/` 机读基准）、四阶段闭环软件工程主循环规范、全域规则总册与机械强控矩阵、诚实边界与可判定性宪法、语义提升器边界规范、`giftc` 命令行参考（总纲与 3 份聚焦分册）及核心运行时不变量。 |
| **懂（Explanation & Architecture）** | 面向理解 | [`architecture/README.md`](./architecture/README.md) · [`adr/README.md`](./adr/README.md) · [`DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md`](./guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md) | 编译器与系统架构总索引、现役 ADR 决策全谱系，以及二元本体论与意图边界解析。 |

## 3. 治理、合规与自动投影层

- **开源项目治理、品牌、稳定与 RFC 流程**：[`GOVERNANCE.md`](../GOVERNANCE.md)（开源项目治理宪章）、[`TRADEMARK.md`](../TRADEMARK.md)（商标与品牌使用政策）、[`MAINTAINERS.md`](../MAINTAINERS.md)（子系统维护者与审查职责）、[`STABILITY.md`](../STABILITY.md)（语义化版本、冻结面与 Edition 演进承诺）、[`rfcs/README.md`](../rfcs/README.md)（社区语言与架构 RFC 提案流程）。
- **仓库内部 SSOT 治理与状态账本**：[`GOVERNANCE.md`](./GOVERNANCE.md)（四层权威链与写入准入）、[`MASTER_STATUS_TABLE.md`](./MASTER_STATUS_TABLE.md)（全仓状态总表）、[`governance/REQUIREMENTS_TRACEABILITY_MATRIX.md`](./governance/REQUIREMENTS_TRACEABILITY_MATRIX.md)（需求追溯矩阵）、[`governance/ENGINEERING_ROADMAP_45_CLOSURE.md`](./governance/ENGINEERING_ROADMAP_45_CLOSURE.md)（工程闭环台账）、[`governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md`](./governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md)（国际标准合规矩阵）。
- **只读自动投影与实时指标**：[`generated/README.md`](./generated/README.md)（ISO/IEC/IEEE 42010 视图与元数据清单，标记 `linguist-generated=true`）、[`generated/SSOT_METRICS_SNAPSHOT.md`](./generated/SSOT_METRICS_SNAPSHOT.md)（全仓规范、代码与形式化证明实时指标快照，取代人工硬编码计数）。
- **历史只读归档**：[`archive/00_ARCHIVE_INDEX.md`](./archive/00_ARCHIVE_INDEX.md)（已冻结的历史文档与演进追溯索引）。

## 4. 仓库顶级工程入口

- **版本发布说明与变更记录**：[`guides/RELEASE_NOTES_v0.1.0.md`](./guides/RELEASE_NOTES_v0.1.0.md)（`v0.1.0` 中英双语正式 Release Notes、完整特性清单与诚实边界声明） · [`CHANGELOG.md`](../CHANGELOG.md)
- **路线图与全景架构**：[`ROADMAP.md`](../ROADMAP.md) · [`ARCHITECTURE.md`](../ARCHITECTURE.md)
- **形式化证明工程**：[`proofs/README.md`](../proofs/README.md) · [`proofs/THEOREM_INDEX.md`](../proofs/THEOREM_INDEX.md)（实时模块数与定理统计详见 [`SSOT_METRICS_SNAPSHOT.md`](./generated/SSOT_METRICS_SNAPSHOT.md)）
- **编译器、标准库与多语言契约**：[`compiler/README.md`](../compiler/README.md) · [`std/README.md`](../std/README.md) · [`contracts/README.md`](../contracts/README.md)
- **演练场、示例、诊断与评测套件**：[`playground/README.md`](../playground/README.md) · [`examples/README.md`](../examples/README.md) · [`tests/README.md`](../tests/README.md) · [`tests/ui/README.md`](../tests/ui/README.md) · [`tests/eval/README.md`](../tests/eval/README.md)
- **Native English Entry Points**：[`guides/QUICKSTART_EN.md`](./guides/QUICKSTART_EN.md) · [`guides/CLOSED_LOOP_PLAYBOOK_EN.md`](./guides/CLOSED_LOOP_PLAYBOOK_EN.md) · [`guides/MIGRATION_EN.md`](./guides/MIGRATION_EN.md) · [`spec/OVERVIEW_EN.md`](./spec/OVERVIEW_EN.md) — Native English quickstart, closed-loop playbook, polyglot migration guide, and specification overview
