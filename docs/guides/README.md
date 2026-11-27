# Gift 使用指南与原理导读索引（`docs/guides/`）

本目录覆盖 Diátaxis 信息架构中的**教程（Tutorial）**、**操作指南（How-To）**与**原理解析（Explanation）**三个象限，面向三类典型读者提供无歧义的顺序阅读路径：人类开发者、AI 编码代理，以及关注语言设计哲学的架构研究者。

> **权威边界说明**：本目录侧重上手引导、工程实践与理论阐释，不作为文法或架构拓扑的最终裁决源。规范性定义以 [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md)、[`docs/adr/README.md`](../adr/README.md) 及 [`docs/architecture/README.md`](../architecture/README.md) 为准。

## 1. 人类开发者学习路径（5 份）

建议按以下五步顺序阅读，从 5 分钟入门逐步过渡到端到端代码生成对照、存量系统迁移与日常运维：

1. **第一步 · 快速入门**：[`QUICKSTART_HUMAN_5MIN.md`](./QUICKSTART_HUMAN_5MIN.md)
   - 涵盖 `giftc 0.1.0` 安装构建、量纲与纯函数、Zone A 可验证状态实体（`type` / `always` / `keep`）、Zone B 业务与单一装配根（`port` + `gift.toml` `[bind]`）及常驻 LSP 体验。
2. **第二步 · 端到端成品对照**：[`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](./FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md)
   - 通过金融双式清结算内核（Zone A）、弹性订单状态机（Zone B）与高吞吐流式管道三个完整案例，直观对照 Gift P-1 22 词源码经 6 阶段编译器生成的零开销 Rust 2024 代码。
3. **第三步 · 存量系统迁移**：[`ROSETTA_STONE_MIGRATION_GUIDE.md`](./ROSETTA_STONE_MIGRATION_GUIDE.md)
   - 提供 Rust / Go / TypeScript / Python 与 Gift P-1 的概念对照总表、绞杀者模式（Strangler Fig）四步渐进迁移法、适用边界判断准则及上线前六项核验门禁。
4. **第四步 · 外部大工程提升与跨领域对照**：[`EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK.md`](./EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK.md)
   - 介绍 `giftc lift-repo` / `compare-repo` / `smt-check` / `remap-trace` 闭环，并以 Raft 共识、HTTP/1.1 帧解析、无人机 PID 飞控与 LSM 页分配器四个非金融系统核心做横向对照。
5. **第五步 · 运行与运维操作**：[`ARCHITECTURE_RUNBOOK.md`](./ARCHITECTURE_RUNBOOK.md)
   - 面向日常工程验证与生产维护，涵盖全量校验、受限容器串行模式、`giftc` 与 `gift-verifier` 入口、Day-2 `gift-ops` SRE 灾备原语、`SPEC-M6` `< 16 KiB` Wasm 客户端集成及三区工作负载归属。

## 2. AI 编码代理路径（1 份根入口 + 1 份指南）

为最大限度降低上下文开销与跨语言语法幻觉，AI 编码代理应按以下两步加载上下文：

1. **第一步 · 最小上下文入口**：[`../../llms.txt`](../../llms.txt)
   - 位于仓库根目录的精简上下文摘要，供 AI 代理在首轮会话中快速建立 Gift P-1 22 关键字表层、核心约束与关键文档路径认知。
2. **第二步 · 零样本编写与自愈手册**：[`AI_AGENT_ZERO_SHOT_COOKBOOK.md`](./AI_AGENT_ZERO_SHOT_COOKBOOK.md)
   - 提供最小上下文注入清单、P-1 22 词速查卡、8 个标准模板、针对 Rust / Python / TypeScript 迁移习惯的十大高频幻觉防错表，以及基于单轮 JSON 诊断的自愈闭环（1-Step Fix-It）。

## 3. 语言设计哲学与全景图谱（3 份）

希望深入理解 Gift 语法边界、形式化证明纪律与跨行业建模能力的读者，建议按以下顺序阅读：

1. **第一步 · 设计认识论与意图边界**：[`DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md`](./DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md)
   - 阐释二元本体论与四阶段工程闭环的同构关系、核心人类意图与边缘问题的严格二分（`EB-1` / `EB-2` / `EB-3`）、不迁就大模型先验法则（Anti-LLM-Capitulation Law）以及历史设计考古与无限空间帕累托证明纪律。
2. **第二步 · 十领域意图与语法全景图谱**：[`GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md`](./GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md)
   - 系统展示全球 10 大互斥穷尽意图域在 P-1 22 词表层下的零新增关键字压测结果、四个物理不可约维度与四块诚实边界、编译器 8 类自动推导合约，以及低延迟常驻 LSP 设计准则。
3. **第三步 · 编程语言历史考古与选择性控制**：[`PL_HISTORICAL_ARCHAEOLOGY_AND_SELECTIVE_CONTROL.md`](./PL_HISTORICAL_ARCHAEOLOGY_AND_SELECTIVE_CONTROL.md)
   - 从第一性原理回溯主流编程语言在语法、内存模型、并发与验证机制上的历史演化成因，阐明“选择性控制（人只控制必要意图）”如何以最小必要语义基替代历史惯性负担。

## 4. 英文操作指南入口（Native English Guides，3 份）

- [`QUICKSTART_EN.md`](./QUICKSTART_EN.md) — Native English 5-minute quickstart for the four-stage closed-loop workflow
- [`CLOSED_LOOP_PLAYBOOK_EN.md`](./CLOSED_LOOP_PLAYBOOK_EN.md) — Native English end-to-end closed-loop playbook (`spec-trace` -> `evidence-gate` -> `build` -> `feedback-ingest` & rollback stop-loss)
- [`MIGRATION_EN.md`](./MIGRATION_EN.md) — Native English polyglot repository migration guide (`lift-repo` -> `holes-triage` -> `compare-repo` -> `sync-upstream` & honest boundaries)

## 5. 版本发布说明（Release Notes，1 份）

- [`RELEASE_NOTES_v0.1.0.md`](./RELEASE_NOTES_v0.1.0.md) — `v0.1.0` 公开开源正式发布说明（中英双语摘要、完整特性清单、安装与本地验证指南及诚实边界声明）

## 6. 关联导航

- 返回文档总枢纽：[`docs/README.md`](../README.md)
- 系统与编译器架构索引：[`docs/architecture/README.md`](../architecture/README.md)
- 命令行接口参考：[`docs/reference/CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)
- 正向示例代码库：[`examples/README.md`](../../examples/README.md)
