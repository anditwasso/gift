# Gift 知识与工程文档枢纽（`docs/README.md`）

按读者要做的事进入教程、指南、参考或原理。信息归属和验证要求由[文档架构规范](governance/DOCS_ARCHITECTURE.md)及[注册表](ARCHITECTURE.toml)维护。交付状态和计划见[项目状态](../PROJECT_STATUS.md)、[开放缺口](../OPEN_GAPS.md)和[路线图](../ROADMAP.md)。

## 一、Diátaxis 四象限导航

| 阅读目的 | 目标 | 入口 |
| :--- | :--- | :--- |
| **Q1 · 教程（Tutorials）** | 从零构建并跑通第一个闭环 | • [`QUICKSTART.md`](tutorials/QUICKSTART.md) — 构建 `v0.2.0`、运行 Clean Spec 示例、`inspect`、多目标编译、`gift-verifier` Gate 1 核验 |
| **Q2 · 操作指南（How-To）** | 解决特定工程任务 | [编写 Gift](guides/AUTHORING_IDIOMATIC_GIFT.md) · [代码生成](guides/CODEGEN_AND_TARGETS.md) · [测试与诊断](guides/TESTING_AND_DIAGNOSTICS.md) · [跨语言迁移](guides/POLYGLOT_MIGRATION.md) · [安全运维与供应链](guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md) |
| **Q3 · 技术参考（Reference）** | 查询规格和当前工具用法 | [Clean Spec](../spec/README.md) · [CLI](reference/CLI_REFERENCE.md) · [工具链](reference/TOOLCHAIN.md) · [工程门禁](../scripts/README.md) |
| **Q4 · 原理与架构（Explanation）** | 理解设计约束、实现边界与证据 | [语言设计与选择性控制](concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md) · [理论限制、验证目标与证据范围](concepts/VERIFICATION_AND_PROOF_MATRIX.md) · [编译、执行、独立验证与架构视点](architecture/README.md) · [架构决策](adr/README.md) |

## 二、按工程关切进入

下表以角色和关切提供导航。同一读者可以使用多条路径。 [视点设计依据](governance/DOCS_ARCHITECTURE.md#4-foundations-and-engineering-references)

| 角色 / 关切 | 首选路径 |
| :--- | :--- |
| **首次上手的开发者** | [`QUICKSTART.md`](tutorials/QUICKSTART.md) -> [`AUTHORING_IDIOMATIC_GIFT.md`](guides/AUTHORING_IDIOMATIC_GIFT.md) -> [示例目录](../examples/README.md) |
| **语言设计与形式化研究者** | [Clean Spec v1.0](../spec/README.md) -> [`VERIFICATION_AND_PROOF_MATRIX.md`](concepts/VERIFICATION_AND_PROOF_MATRIX.md) -> [`THEOREM_INDEX.md`](../proofs/THEOREM_INDEX.md) |
| **编译器 / 代码生成 / TCB 工程师** | [`ARCHITECTURE.md`](../ARCHITECTURE.md) -> [**`docs/architecture/` 管线总图**](architecture/README.md) -> [`TRUST_BOUNDARY.md`](../TRUST_BOUNDARY.md) |
| **安全审计员与 SRE 运维** | [`TRUST_BOUNDARY.md`](../TRUST_BOUNDARY.md) -> [`PROJECT_STATUS.md`](../PROJECT_STATUS.md) -> [`OPEN_GAPS.md`](../OPEN_GAPS.md) -> [`SECURITY_OPS_AND_SUPPLY_CHAIN.md`](guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md) |
| **文档治理、历史档案与智能体** | [`DOCS_ARCHITECTURE.md`](governance/DOCS_ARCHITECTURE.md) · [`ARCHITECTURE.toml`](ARCHITECTURE.toml) · [`docs/generated/`](generated/README.md) · [`docs/archive/`](archive/README.md) · [`AGENTS.md`](../AGENTS.md) · [`llms.txt`](../llms.txt) |
