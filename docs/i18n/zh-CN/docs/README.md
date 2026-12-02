> **语言**: [English](../../../README.md) | **简体中文**

# Gift 文档与工程导航中心

按你的角色、按 [Diátaxis](https://diataxis.fr/) 四象限任务模型，或直接通过规范性规格说明、十大行业领域架构图谱、28 图可视化系统与现行 RFC，快速浏览 Gift 文档。

文档权责与校验门禁定义于 [`DOCS_ARCHITECTURE.md`](../../../governance/DOCS_ARCHITECTURE.md) 与 [`ARCHITECTURE.toml`](../../../ARCHITECTURE.toml)。实时实现状态与未决工程项追踪于 [`PROJECT_STATUS.md`](../../../../PROJECT_STATUS.md)、[`OPEN_GAPS.md`](../../../../OPEN_GAPS.md) 与 [`ROADMAP.md`](../../../../ROADMAP.md)。

## 1. 按角色划分的阅读路径

选择与你目标匹配的递进路线，从快速入门平滑过渡到深度技术参考，避免不必要的绕路。

| 角色 | 递进阅读路径 |
| :--- | :--- |
| **新手 / 应用开发者** | [何时不该用 Gift 与诚实对比](../../../concepts/WHEN_NOT_TO_USE_GIFT.md) -> [浏览器 Wasm Playground](../../../../playground/index.html) -> [5 分钟快速上手](tutorials/01_five_minute_quickstart.md) -> [你的第一个可验证状态机](tutorials/02_your_first_verified_state_machine.md) -> [编写地道 Gift 代码](../../../guides/AUTHORING_IDIOMATIC_GIFT.md) -> [标准库目录](../../../reference/STDLIB_CATALOG.md) -> [示范示例](../examples/README.md) |
| **系统 / 安全工程师** | [`ARCHITECTURE.md`](../../../../ARCHITECTURE.md) -> [`TRUST_BOUNDARY.md`](../../../../TRUST_BOUNDARY.md) -> [在 Rust Cargo 项目中嵌入 Gift](how-to/embed_gift_in_rust_cargo.md) -> [Rust 2024 三区划分](../../../reference/RUST_2024_ZONE_PARTITION.md) -> [安全与威胁模型](../../../reference/SECURITY_AND_THREAT_MODEL.md) -> [威胁模型与信任边界](../../../reference/THREAT_MODEL_AND_TRUST_BOUNDARY.md) -> [安全运维与供应链](../../../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md) -> [领域架构图谱](../../../domains/README.md) |
| **编译器 / 形式化验证研究者** | [Clean Spec v1.0](../../../../spec/README.md) -> [形式化类型与效应系统](../../../../spec/01_FORMAL_TYPE_AND_EFFECT_SYSTEM.md) -> [验证与证明矩阵](../../../concepts/VERIFICATION_AND_PROOF_MATRIX.md) -> [编译器架构中心](architecture/README.md) -> [RFC-002（GFC3 与 Wall 2）](../../../rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md) -> [RFC-005（MECE 宪法）](../../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) -> [Lean 4 定理索引](../proofs/THEOREM_INDEX.md) |
| **AI 代理 / LLM 工具链** | [`llms.txt`](../../../../llms.txt) -> [`llms-spec.txt`](../../../../llms-spec.txt) -> [`AGENTS.md`](../../../../AGENTS.md) -> [双调节器跨层因果四元组](../../../../spec/04_DUAL_REGULATOR_CAUSAL_QUADRUPLE_SPEC.md) -> [`causal_quadruple.schema.json`](../../../../spec/causal_quadruple.schema.json) -> [CLI 参考](../../../reference/CLI_REFERENCE.md) -> [错误码百科](../../../reference/ERROR_CODE_ENCYCLOPEDIA.md) |

## 2. Diátaxis 四象限地图

请参阅顶层总览 [`README.md`](../../../../README.md#documentation--architecture-navigation)，或直接跳转至下方各象限：

- **教程（Tutorials）** *（面向学习——构建、检查、验证并运行你的首批端到端程序）*：[5 分钟快速上手](tutorials/01_five_minute_quickstart.md) · [你的第一个可验证状态机](tutorials/02_your_first_verified_state_machine.md) · [60 秒速通快速上手](tutorials/QUICKSTART.md) · [浏览器 Wasm Playground](../../../../playground/index.html) · [示范示例](../examples/README.md)
- **操作指南（How-To Guides）** *（面向任务——完成具体的工程、构建或运维任务）*：[在 Rust Cargo 项目中嵌入 Gift](how-to/embed_gift_in_rust_cargo.md) · [编写地道 Gift 代码](../../../guides/AUTHORING_IDIOMATIC_GIFT.md) · [代码生成与目标平台](../../../guides/CODEGEN_AND_TARGETS.md) · [测试与诊断](../../../guides/TESTING_AND_DIAGNOSTICS.md) · [多语言迁移指南](../../../guides/POLYGLOT_MIGRATION.md) · [安全运维与供应链](../../../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md)
- **原理说明（Explanation）** *（面向理解——深入语言设计哲学、编译器架构与证明边界）*：[何时不该用 Gift 与诚实对比](../../../concepts/WHEN_NOT_TO_USE_GIFT.md) · [语言哲学与选择性控制](../../../concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md) · [验证与证明矩阵](../../../concepts/VERIFICATION_AND_PROOF_MATRIX.md) · [编译器架构中心](architecture/README.md) · [多目标代码生成标准](../../../architecture/MULTI_TARGET_CODEGEN_STANDARD.md) · [意图与表示分离](../../../architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md) · [统一极简编译器代数](../../../architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md) · [自举与信任边界策略](../../../architecture/BOOTSTRAP_AND_TRUST_BOUNDARY_STRATEGY.md) · [WASM Playground G1 规范](../../../architecture/WASM_PLAYGROUND_G1_SPEC.md) · [MECE 硬证明总蓝图](../../../architecture/MECE_HARD_PROOF_MASTER_BLUEPRINT.md) · [ADR-078：永久 Rust 编译器与非自举裁决](../../../adr/ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md) · [架构决策记录（ADR）](../../../adr/README.md)
- **技术参考（Reference）** *（面向查阅——查询精确语言规则、CLI 标志、标准库 API、错误码与系统快照）*：[Clean Spec v1.0](../../../../spec/README.md) · [CLI 参考](../../../reference/CLI_REFERENCE.md) · [工具链参考](../../../reference/TOOLCHAIN.md) · [标准库目录](../../../reference/STDLIB_CATALOG.md) · [错误码百科](../../../reference/ERROR_CODE_ENCYCLOPEDIA.md) · [术语表与命名宪法](../../../reference/GLOSSARY_AND_TERMINOLOGY_CONSTITUTION.md) · [Rust 2024 三区划分](../../../reference/RUST_2024_ZONE_PARTITION.md) · [安全与威胁模型](../../../reference/SECURITY_AND_THREAT_MODEL.md) · [威胁模型与信任边界](../../../reference/THREAT_MODEL_AND_TRUST_BOUNDARY.md) · [四维可证伪基准协议](../../../benchmarks/FOUR_DIM_FALSIFIABLE_BENCHMARK_PROTOCOL.md) · [`v0.3.0` 发布说明](../../../releases/v0.3.0.md) · [实时系统快照](generated/SYSTEM_SNAPSHOT.md) · [校验脚本](../../../../scripts/README.md)

## 3. 规范与架构总图谱

### 3.1 规范性规格说明（`spec/`）与形式化证明（`proofs/`）

| 规范领域 | 权威文档与机器可读注册表 |
| :--- | :--- |
| **Clean Spec v1.0 索引与核心章节** | [规范总索引](../../../../spec/README.md) · [00 宪法与边界](../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [01 词法、21 词语法与格式化](../../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [02 类型系统与效应](../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [03 MVS-2A 与并发](../spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md) · [04 GPQ-SSA 中间表示与算法](../spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md) · [05 直连后端与 ABI](../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md) · [06 验证与 Wall 2 TCB](../spec/06_VERIFICATION_AND_WALL2_TCB.md) · [07 线协议与 ABI 接缝](../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) · [08 工具链、LSP 与包管理](../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md) |
| **形式化语义与因果模型** | [01 形式化类型与效应系统](../../../../spec/01_FORMAL_TYPE_AND_EFFECT_SYSTEM.md) · [02 操作语义与代价语义](../../../../spec/02_OPERATIONAL_AND_COST_SEMANTICS.md) · [03 内存、并发与 ABI 模型](../../../../spec/03_MEMORY_CONCURRENCY_AND_ABI_MODEL.md) · [04 双调节器跨层因果四元组](../../../../spec/04_DUAL_REGULATOR_CAUSAL_QUADRUPLE_SPEC.md) |
| **附录与机器可读 SSOT** | [附录 A：红队 64 向量与基准](../spec/appendices/A_REDTEAM_64_VECTORS_AND_BENCHMARKS.md) · [附录 B：24 算法与 `decide`](../spec/appendices/B_EXTENSION_24_ALGORITHMS_AND_DECIDE.md) · [`grammar_21word.ebnf`](../../../../spec/machine/grammar_21word.ebnf) · [`diagnostics_v1.json`](../../../../spec/machine/diagnostics_v1.json) · [`upq_spine_v1.json`](../../../../spec/machine/upq_spine_v1.json) · [`wire_protocols_v1.json`](../../../../spec/machine/wire_protocols_v1.json) · [`rust2024_zone_abc_matrix.json`](../../../../spec/rust2024_zone_abc_matrix.json) · [`SSOT_LOCK.json`](../../../../spec/SSOT_LOCK.json) |
| **Lean 4 形式化模型** | [证明总览](../../../../proofs/README.md) · [实时定理索引](../proofs/THEOREM_INDEX.md) |

### 3.2 十大行业领域架构图谱（`docs/domains/`）

请参阅规范的[领域架构图谱索引](../../../domains/README.md)，浏览覆盖全部十大生产领域（`D01–D10`）的跨领域综合设计：

- [D01 · 金融、支付与清算](../../../domains/D01_FINANCE_PAYMENTS_AND_CLEARING.md)
- [D02 · 云后端、SaaS 与分布式系统](../../../domains/D02_CLOUD_BACKEND_SAAS_AND_DISTRIBUTED.md)
- [D03 · 密码学、安全与语言安全（LangSec）](../../../domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md)
- [D04 · 嵌入式、实时与安全关键系统](../../../domains/D04_EMBEDDED_REALTIME_AND_SAFETY_CRITICAL.md)
- [D05 · 电商、供应链与企业应用](../../../domains/D05_ECOMMERCE_SUPPLY_CHAIN_AND_ENTERPRISE.md)
- [D06 · 科学计算、AI 张量与数据工程](../../../domains/D06_SCIENTIFIC_AI_TENSORS_AND_DATA_ENG.md)
- [D07 · 游戏、仿真、图形与数字信号处理（DSP）](../../../domains/D07_GAMES_SIMULATION_GRAPHICS_AND_DSP.md)
- [D08 · 医疗健康、医疗科技与生命科学](../../../domains/D08_HEALTHCARE_MEDTECH_AND_LIFE_SCIENCES.md)
- [D09 · 电信、网络与存储引擎](../../../domains/D09_TELECOM_NETWORKING_AND_STORAGE_ENGINES.md)
- [D10 · 本地优先 UI、移动端、媒体与开发工具](../../../domains/D10_LOCAL_FIRST_UI_MOBILE_MEDIA_AND_DEVTOOLS.md)

### 3.3 28 图可视化架构系统（`docs/diagrams/`）

全部 28 张 Mermaid 架构图均收录于 [28 图总索引](../../../diagrams/README.md) 与 [L0–L2 图谱目录](../../../diagrams/DIAGRAM_CATALOG_L0_L2.md)，由 [`scripts/render_and_verify_diagrams.py`](../../../../scripts/render_and_verify_diagrams.py) 自动校验（亦参见 [`ARCHITECTURE.md`](../../../../ARCHITECTURE.md)）：

- **L0 层 · 入口与心智模型（`G01–G04`）** —— 系统总览、选择性控制、认知税、开发者工作流：[G01](../../../diagrams/mmd/G01_hero_architecture.mmd) · [G02](../../../diagrams/mmd/G02_selective_control_tripartition.mmd) · [G03](../../../diagrams/mmd/G03_cognitive_tax_quadrant.mmd) · [G04](../../../diagrams/mmd/G04_quickstart_workflow.mmd)
- **L1 层 · 语言与核心代数（`G05–G09`）** —— `λ_GUA` 代数、三区接缝、可弹出 Rust 2024、21 词词法器、能力格：[G05](../../../diagrams/mmd/G05_lambda_gua_algebra.mmd) · [G06](../../../diagrams/mmd/G06_three_zone_antichain_seams.mmd) · [G07](../../../diagrams/mmd/G07_rust2024_ejectable_workspace.mmd) · [G08](../../../diagrams/mmd/G08_frozen_21word_lexer_cst.mmd) · [G09](../../../diagrams/mmd/G09_cap_lattice_outcome4.mmd)
- **L2 层 · 编译器主干与 Wall 2（`G10–G14`）** —— 单一主干管线、Wall 1/Wall 2 `GFC3-v1`、MVS-2A Perceus、K1–K5 内核、`GFTSPAN1`：[G10](../../../diagrams/mmd/G10_single_spine_pipeline.mmd) · [G11](../../../diagrams/mmd/G11_wall1_wall2_gfc3_dataflow.mmd) · [G12](../../../diagrams/mmd/G12_mvs2a_perceus_state_machine.mmd) · [G13](../../../diagrams/mmd/G13_five_kernel_algebra_map.mmd) · [G14](../../../diagrams/mmd/G14_ir_gftspan1_traceability.mmd)
- **L3 层 · 形式化证明与安全（`G15–G21`）** —— 证明层级阶梯、Lean 4 DAG、证据棘轮、16 格闭合、信任破环器、纵深防御、CALM/DDC：[G15](../../../diagrams/mmd/G15_proof_tier_ladder.mmd) · [G16](../../../diagrams/mmd/G16_lean4_dependency_dag.mmd) · [G17](../../../diagrams/mmd/G17_evidence_lattice_ratchet.mmd) · [G18](../../../diagrams/mmd/G18_sixteen_cell_proof_closure.mmd) · [G19](../../../diagrams/mmd/G19_trust_cycle_breakers.mmd) · [G20](../../../diagrams/mmd/G20_security_threat_defense_depth.mmd) · [G21](../../../diagrams/mmd/G21_calm_epoch_and_ddc_bootstrap.mmd)
- **L4 层 · AI 协同、基准与信息架构（`G22–G28`）** —— 跨层因果四元组、`decide` 空洞、四维基准、Salsa/`GFI2`、测试与代码分离、SRE、Diátaxis：[G22](../../../diagrams/mmd/G22_dual_track_causal_quadruple.mmd) · [G23](../../../diagrams/mmd/G23_decide_hole_workflow.mmd) · [G24](../../../diagrams/mmd/G24_four_dim_benchmarks.mmd) · [G25](../../../diagrams/mmd/G25_incremental_salsa_gfi2.mmd) · [G26](../../../diagrams/mmd/G26_test_code_separation_topology.mmd) · [G27](../../../diagrams/mmd/G27_sre_observability_and_strangler.mmd) · [G28](../../../diagrams/mmd/G28_diataxis_docs_map.mmd)

### 3.4 现行 RFC（`docs/rfcs/`）、ADR、治理与贡献指南

| 领域 | 权威文档 |
| :--- | :--- |
| **现行 RFC（`RFC-001`–`RFC-005`）** | [RFC-001：摆脱 `i64` 与后端整合](../../../rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md) · [RFC-002：真 `GFC3`、独立 Wall 2 与 Aeneas L3](../../../rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md) · [RFC-003：零漏洞运行时、C-ABI 与 SSOT](../../../rfcs/RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) · [RFC-004：十大行业领域闭合](../../../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) · [RFC-005：双轴 MECE 概念边界宪法](../../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) · [RFC 流程](../../../../rfcs/README.md) · [RFC 模板](../../../../rfcs/0000-template.md) |
| **架构决策记录（`docs/adr/`）** | [ADR 索引](../../../adr/README.md) · [ADR-078：永久 Rust 编译器与非自举裁决](../../../adr/ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md) · [ADR 谱系总表](../../../adr/ADR_LINEAGE_MASTER.md) · [ADR 模板](../../../adr/ADR-000_TEMPLATE.md) |
| **治理与规范（`docs/governance/`）** | [文档架构](../../../governance/DOCS_ARCHITECTURE.md) · [仓库整洁规范](../../../governance/REPOSITORY_HYGIENE.md) · [提炼原则与标准 SSOT](../../../governance/EXTRACTED_PRINCIPLES_AND_STANDARDS_SSOT.md) · [项目治理](../../../../GOVERNANCE.md) · [稳定性策略](../../../../STABILITY.md) · [安全策略](../../../../SECURITY.md) |
| **贡献、发布说明、快照与归档** | [`v0.3.0` 发布说明](../../../releases/v0.3.0.md) · [专业化与文档风格指南](../../../contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md) · [测试与代码分离宪法](../../../contributing/TEST_CODE_SEPARATION_CONSTITUTION.md) · [自动生成快照](../../../generated/README.md) · [历史归档](../../../archive/README.md) |
