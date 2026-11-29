# Gift 文档导航总枢纽（Thin 3-View）

本目录遵循 **Thin 3-View** 单仓信息架构（单一所有权登记见 [`DOMAIN_OWNERSHIP.toml`](./DOMAIN_OWNERSHIP.toml)），将全仓文档严格划分为 **Core（12 域权威规范）**、**Thin Views（极薄入口与指南）** 与 **In-Repo Projections（确定性只读投影）** 三层，零重复抄写、2 次点击直达。

### 首屏核心契约直达

| 关键锚点 | 路径 | 角色 |
| :--- | :--- | :--- |
| **12 域单一所有权注册表** | [`docs/DOMAIN_OWNERSHIP.toml`](./DOMAIN_OWNERSHIP.toml) | Thin 3-View 架构模型与 12 个 Core 权威域主权映射 |
| **信任边界与安全红线** | [`TRUST_BOUNDARY.md`](../TRUST_BOUNDARY.md) | 编译器 TCB、Wall 2 独立验证核与 Zone A/B/C 信任边界 |
| **公开缺口与演进清单** | [`OPEN_GAPS.md`](../OPEN_GAPS.md) | 当前版本已知边界、诚实限制与后续版本演进项 |
| **机读诊断码单一真源** | [`spec/ref/diagnostics.json`](./spec/ref/diagnostics.json) | 编译器、LSP 与文档共用的唯一规范诊断码基准 |
| **全仓实时指标快照** | [`generated/SSOT_METRICS_SNAPSHOT.md`](./generated/SSOT_METRICS_SNAPSHOT.md) | 自动生成的规范、代码与 Lean 4 证明实时统计（替代硬编码计数） |

> **语言与合规约定**：规范、ADR、架构与指南采用正式简体中文；开源法律合规与治理文件（`LICENSE`、`NOTICE`、`CITATION.cff`、`GOVERNANCE.md`、`TRADEMARK.md`、`MAINTAINERS.md`、`STABILITY.md`、`rfcs/`、`.github/SECURITY.md`、`.github/CODE_OF_CONDUCT.md`）保持英文。

## 1. Core · 权威规范层（Normative Single-Sovereignty，12 域）

本层承载唯一规范性定义与绑定的机读 SSOT（完整域映射以 [`DOMAIN_OWNERSHIP.toml`](./DOMAIN_OWNERSHIP.toml) 为准）：

| 权威域分组 | 规范入口与核心文件 | 覆盖范围 |
| :--- | :--- | :--- |
| **语言宪法、文法与语义** | [`spec/README.md`](./spec/README.md) · [`00_CONSTITUTION_AND_NUMBERS.md`](./spec/00_CONSTITUTION_AND_NUMBERS.md) · [`M2_SYNTAX_CST_FMT.md`](./spec/M2_SYNTAX_CST_FMT.md) · [`M4_SEMANTICS_TYPES_PROOFS.md`](./spec/M4_SEMANTICS_TYPES_PROOFS.md) · [`M5_TOOLCHAIN_CLI_LSP_PARETO.md`](./spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md) | 冻结语言宪法与数值总账、LL(1) 词法文法、类型/效应/模块语义、LSP 与工具链规范（含 `docs/spec/ref/` 机读基准）。 |
| **Wall 2、证明与互操作边界** | [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](./spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md) · [`PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](./spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md) · [`SEMANTIC_LIFTER_BOUNDARY_SPEC.md`](./spec/SEMANTIC_LIFTER_BOUNDARY_SPEC.md) · [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](./spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md) | Rust-0 目标子集与 Wall 2 宪法、16 格证明矩阵与 30 条理论、外部仓提升边界规范及四阶段闭环软件工程主循环。 |
| **系统与单主干编译器架构** | [`architecture/README.md`](./architecture/README.md) · [`ARCHITECTURE_STANDARD.md`](./architecture/ARCHITECTURE_STANDARD.md) · [`SINGLE_SPINE_COMPILER_SPEC.md`](./architecture/SINGLE_SPINE_COMPILER_SPEC.md) · [`WAVE37_39_CLOSEOUT_DECISIONS.md`](./architecture/WAVE37_39_CLOSEOUT_DECISIONS.md) | ISO/IEC/IEEE 42010 系统蓝图、工作区 Crate 拓扑、三区隔离、单主干编译管线与 Wave 37–39 收敛裁决。 |
| **命令行与运行时参考** | [`reference/CLI_REFERENCE.md`](./reference/CLI_REFERENCE.md)（分册：[`core_commands.md`](./reference/cli/core_commands.md) · [`workspace_and_ops.md`](./reference/cli/workspace_and_ops.md) · [`analysis_and_interop.md`](./reference/cli/analysis_and_interop.md)） · [`CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](./reference/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md) | `giftc` 全部子命令、退出码、JSON/SARIF 输出契约及核心运行时不变量。 |
| **决策谱系与治理宪章** | [`adr/README.md`](./adr/README.md) · [`adr/ADR_LINEAGE_MASTER.md`](./adr/ADR_LINEAGE_MASTER.md) · [`GOVERNANCE.md`](../GOVERNANCE.md) · [`docs/GOVERNANCE.md`](./GOVERNANCE.md) | 现役与已取代 ADR 决策全谱系、开源治理宪章及仓内 SSOT 写入准入规则。 |
| **合规、门禁与追溯台账** | [`LOCAL_VERIFICATION_CHECKLIST.md`](./governance/LOCAL_VERIFICATION_CHECKLIST.md) · [`REQUIREMENTS_TRACEABILITY_MATRIX.md`](./governance/REQUIREMENTS_TRACEABILITY_MATRIX.md) · [`ENGINEERING_ROADMAP_45_CLOSURE.md`](./governance/ENGINEERING_ROADMAP_45_CLOSURE.md) · [`WORLD_STANDARDS_COMPLIANCE_MATRIX.md`](./governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md) | 本地静态门禁验证清单、需求追溯矩阵、工程闭环台账与国际标准合规矩阵。 |

## 2. Thin Views · 入口指南与导航视图层（Non-Normative）

本层面向不同读者提供薄入口、Diátaxis 指南与工程状态视图，所有规范性裁决均回链至 Core 层：

- **人类开发者与 AI 代理双通道**：[`guides/README.md`](./guides/README.md)（Diátaxis 四象限指南总索引） · [`QUICKSTART_HUMAN_5MIN.md`](./guides/QUICKSTART_HUMAN_5MIN.md)（5 分钟上手） · [`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](./guides/FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md)（三大非金融系统内核成品对照） · [`llms.txt`](../llms.txt) · [`AI_AGENT_ZERO_SHOT_COOKBOOK.md`](./guides/AI_AGENT_ZERO_SHOT_COOKBOOK.md) · [`AGENTS.md`](../AGENTS.md)
- **发布、状态与顶层路线**：[`MASTER_STATUS_TABLE.md`](./MASTER_STATUS_TABLE.md) · [`RELEASE_NOTES_v0.1.0.md`](./guides/RELEASE_NOTES_v0.1.0.md) · [`CHANGELOG.md`](../CHANGELOG.md) · [`ROADMAP.md`](../ROADMAP.md) · [`ARCHITECTURE.md`](../ARCHITECTURE.md)
- **开源社区与 RFC 入口**：[`MAINTAINERS.md`](../MAINTAINERS.md) · [`STABILITY.md`](../STABILITY.md) · [`TRADEMARK.md`](../TRADEMARK.md) · [`rfcs/README.md`](../rfcs/README.md)
- **代码、证明与测试子系统入口**：[`proofs/README.md`](../proofs/README.md) · [`proofs/THEOREM_INDEX.md`](../proofs/THEOREM_INDEX.md) · [`compiler/README.md`](../compiler/README.md) · [`std/README.md`](../std/README.md) · [`playground/README.md`](../playground/README.md) · [`examples/README.md`](../examples/README.md) · [`tests/README.md`](../tests/README.md) · [`tests/ui/README.md`](../tests/ui/README.md) · [`tests/eval/README.md`](../tests/eval/README.md)

## 3. In-Repo Projections · 仓内确定性只读投影与归档层

本层由构建与同步工具确定性生成并随单仓保留（禁止人工直接编辑），任何时候均可由 Core 层重建：

- **ISO/IEC/IEEE 42010 视图与实时快照**：[`generated/README.md`](./generated/README.md)（全部 24 张工程 SVG 视图、`engineering_manifest.json` 及契约投影，标记 `linguist-generated=true`） · [`generated/SSOT_METRICS_SNAPSHOT.md`](./generated/SSOT_METRICS_SNAPSHOT.md)
- **跨语言契约投影与同步锁**：[`contracts/README.md`](../contracts/README.md) · [`docs/.sync_lock.json`](./.sync_lock.json)
- **历史只读归档**：[`archive/00_ARCHIVE_INDEX.md`](./archive/00_ARCHIVE_INDEX.md)（已冻结的历史演进文档索引）
