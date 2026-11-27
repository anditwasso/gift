# Gift 文档索引与导航

本目录严格遵循 **Diátaxis** 信息架构，将**人工编写规范层**与**自动生成只读投影层**物理隔离。

> **语言与合规约定**：所有规范、ADR、架构参考与指南均采用正式简体中文；法律合规文件（`LICENSE`、`NOTICE`、`CITATION.cff`、`.github/SECURITY.md`、`.github/CODE_OF_CONDUCT.md`）保持英文。

## 1. 人工编写权威层（Hand-Authored Normative Layer）

| 文档域 | 入口路径 | 职责范围 |
| :--- | :--- | :--- |
| **语言与系统规范** | [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](./spec/00_CONSTITUTION_AND_NUMBERS.md)<br>[`docs/spec/PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md`](./spec/PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md) | 12 份冻结规范（`SPEC-CONST-00`、`SPEC-M1..M8`、`SPEC-INFO-01/02`、`PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT`）与机读基准 `docs/spec/ref/`。 |
| **架构决策记录** | [`docs/adr/README.md`](./adr/README.md)<br>[`docs/adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md`](./adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) | 现役 ADR（`ADR-056..ADR-074`，含 `ADR-074` 全局语法精炼与人机 LSP 帕累托裁决）、模板 [`ADR-000_TEMPLATE.md`](./adr/ADR-000_TEMPLATE.md) 与全谱系 [`ADR_LINEAGE_MASTER.md`](./adr/ADR_LINEAGE_MASTER.md)。 |
| **系统与编译器架构** | [`docs/architecture/ARCHITECTURE_STANDARD.md`](./architecture/ARCHITECTURE_STANDARD.md)<br>[`docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md`](./architecture/SINGLE_SPINE_COMPILER_SPEC.md)<br>[`docs/architecture/WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md`](./architecture/WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md)<br>[`docs/architecture/COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](./architecture/COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md)<br>[`docs/architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](./architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md)<br>[`docs/architecture/COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md`](./architecture/COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md)<br>[`docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](./architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md)<br>[`docs/architecture/RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](./architecture/RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md)<br>[`docs/architecture/LIFETIME_SPEED_PARETO_AND_EJECTABLE_RUST.md`](./architecture/LIFETIME_SPEED_PARETO_AND_EJECTABLE_RUST.md)<br>[`docs/architecture/PLANETARY_SCALE_AND_FULL_COMPILER_AUTOMATION.md`](./architecture/PLANETARY_SCALE_AND_FULL_COMPILER_AUTOMATION.md)<br>[`docs/architecture/V01_VERTICAL_SPINE_CHECKLIST.md`](./architecture/V01_VERTICAL_SPINE_CHECKLIST.md) | 11-Crate 工作区拓扑标准、v0.1 垂直脊柱逐项验收清单、6 阶段单主干编译器架构规范、轮子优先生态与证明复用宪法、编译器渐近复杂度与 `sota-wheels` 21/21 接入/Zone C 隔离规范、单一装配根（`gift.toml` `[bind]` + 34 项默认最优轮子）与 24 种工程图零漂移投影规范，以及全语言 10 维机械完备性全景矩阵（Gate 7）。 |
| **接口与不变量参考** | [`docs/reference/CLI_REFERENCE.md`](./reference/CLI_REFERENCE.md)<br>[`docs/reference/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](./reference/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md) | `giftc` 命令行完整参考与核心产品/运行时不变量规范。 |
| **指南与原理解析（Guides / Explanation）** | [`docs/guides/ARCHITECTURE_RUNBOOK.md`](./guides/ARCHITECTURE_RUNBOOK.md)<br>[`docs/guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md`](./guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md)<br>[`docs/guides/GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md`](./guides/GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md)<br>[`docs/guides/QUICKSTART_HUMAN_5MIN.md`](./guides/QUICKSTART_HUMAN_5MIN.md)<br>[`docs/guides/AI_AGENT_ZERO_SHOT_COOKBOOK.md`](./guides/AI_AGENT_ZERO_SHOT_COOKBOOK.md)<br>[`docs/guides/ROSETTA_STONE_MIGRATION_GUIDE.md`](./guides/ROSETTA_STONE_MIGRATION_GUIDE.md)<br>[`docs/guides/FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](./guides/FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md) | 全量校验、受限容器串行模式、Day-2 灾备与 Wasm 集成操作指南；二元本体论、意图边界锁定（`EB-1`/`EB-2`/`EB-3`）、不迁就大模型先验法则与无限空间帕雷托证明纪律；以及覆盖十个工程领域的全局意图建模与 P-1 语法参考图谱。 |
| **治理、状态与追溯** | [`docs/GOVERNANCE.md`](./GOVERNANCE.md)<br>[`docs/MASTER_STATUS_TABLE.md`](./MASTER_STATUS_TABLE.md)<br>[`docs/governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md`](./governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md)<br>[`docs/governance/REQUIREMENTS_TRACEABILITY_MATRIX.md`](./governance/REQUIREMENTS_TRACEABILITY_MATRIX.md)<br>[`docs/governance/ENGINEERING_ROADMAP_45_CLOSURE.md`](./governance/ENGINEERING_ROADMAP_45_CLOSURE.md)<br>[`docs/governance/LOCAL_VERIFICATION_CHECKLIST.md`](./governance/LOCAL_VERIFICATION_CHECKLIST.md)<br>[`ROADMAP.md`](../ROADMAP.md) | 四层权威链、写入准入、全仓状态总表、14 项国际标准合规矩阵、需求追溯矩阵、45 项闭环台账、本地验证清单（含 8 项静态门禁）与公开演进路线图。 |

## 2. 独立关联目录与只读投影层

- **自动生成只读投影**：[`docs/generated/README.md`](./generated/README.md)（ISO 42010 视图与元数据清单，标记 `linguist-generated=true`）。
- **多语言契约源码**：[`contracts/README.md`](../contracts/README.md)（OpenAPI、Protobuf、WIT、TS/Python/no_std 绑定）。
- **形式化证明工程**：[`proofs/README.md`](../proofs/README.md)（65 个分域 Lean 4.36.0 模块 / 1,741 条定理、0 `sorry`，详见 [`THEOREM_INDEX.md`](../proofs/THEOREM_INDEX.md)）。
- **标准库源码**：[`std/README.md`](../std/README.md)（P-1 零重载 22 词语法编写的核心 7 模块标准库）。
- **混合自举编译器源码**：[`compiler/README.md`](../compiler/README.md)（遵循 `EB-2` 三区切分的 `.gift` 混合自举前端与核验源码）。
- **正向示例、测试与评测套件**：[`examples/README.md`](../examples/README.md)、[`tests/README.md`](../tests/README.md) 与 [`tests/eval/README.md`](../tests/eval/README.md)（含 `Gift-Eval-50` 评测套件）。
- **历史只读归档**：[`docs/archive/00_ARCHIVE_INDEX.md`](./archive/00_ARCHIVE_INDEX.md)。
