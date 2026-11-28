# Gift 使用指南与原理导读索引（`docs/guides/`）

本目录按 **Diátaxis 四象限**（**Tutorial** 学习导向 / **How-To** 任务导向 / **Explanation** 理解导向 / **Reference** 参考指向）组织全部现存指南，作为 Thin View 导航层面向人类开发者、AI 编码代理与语言研究者提供无歧义的阅读路径。

> **权威边界说明**：本目录侧重上手教程、工程实操与原理解析，不作为文法、诊断码或架构拓扑的最终裁决源。规范性定义以 [`docs/DOMAIN_OWNERSHIP.toml`](../DOMAIN_OWNERSHIP.toml) 登记的 12 个 Core 权威域为准（核心入口：[`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md)、[`docs/adr/README.md`](../adr/README.md)、[`docs/architecture/README.md`](../architecture/README.md)）。

## 1. Tutorial · 学习导向（从零上手与成品直觉，2 份）

面向首次接触 Gift 的开发者，建议按以下顺序完成从 5 分钟闭环到真实系统内核代码生成的直觉建立：

1. **第一步 · 5 分钟快速上手**：[`QUICKSTART_HUMAN_5MIN.md`](./QUICKSTART_HUMAN_5MIN.md)
   - 涵盖 `giftc 0.1.0` 安装构建与零编译静态预检、物理量纲与纯函数、Zone A 可验证状态实体（`type` / `always` / `keep`）、四阶段闭环命令流（`spec-trace` → `evidence-gate` → `build` → `feedback-ingest`）、Zone B 单一装配根（`port` + `gift.toml` `[bind]`）及常驻 LSP 体验。
2. **第二步 · 端到端成品对照（Gift P-1 → 零开销 Rust 2024）**：[`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](./FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md)
   - 以**三大非金融系统内核**直观对照 Gift P-1 22 词表层源码经单主干 6 阶段编译器默认热路径生成的零开销 Rust 2024 成品代码：
     - **场景一 · 无人机 PID 姿态看门狗**（`#![no_std]` 零堆分配 + `Millis`/`MilliDeg` 物理量纲 + Wall 2 证明擦除）；
     - **场景二 · 有界 HTTP/1.1 零拷贝帧解析器**（零拷贝切片安全 + `#[repr(u8)]` 1 字节状态枚举）；
     - **场景三 · LSM 页分配器守恒核**（页预算守恒不变量 + 证明擦除无分支算术）。

## 2. How-To · 任务导向（存量迁移、大仓提升、AI 编码与运维，4 份 + 1 份根入口）

面向具体工程交付目标的任务手册，按场景按需查阅：

| 指南文档 | 适用任务与核心内容 |
| :--- | :--- |
| [`ROSETTA_STONE_MIGRATION_GUIDE.md`](./ROSETTA_STONE_MIGRATION_GUIDE.md) | **多语言概念对照与渐进迁移策略**：提供 Rust / Go / TypeScript / Python / C/C++ 与 Gift P-1 的七大核心工程概念对照总表、绞杀者模式（Strangler Fig）四步渐进迁移路径、五语言技术硬边界与上线前六项核验门禁。 |
| [`EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK.md`](./EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK.md) | **外部大仓语义提升、双轨差分对拍与跨领域基准实操**：系统展开 `giftc lift-repo` 三层提升管线与 `decide("...")` 保守留洞、`giftc compare-repo` 双轨影子差分对拍、`giftc smt-check` 外部 SMT 桥接、`giftc remap-trace` 生产堆栈回映射，以及 Raft 共识、HTTP/1.1 帧解析、无人机 PID 飞控与 LSM 页分配器四类非金融系统核心的横向基准对照。 |
| [`../../llms.txt`](../../llms.txt) → [`AI_AGENT_ZERO_SHOT_COOKBOOK.md`](./AI_AGENT_ZERO_SHOT_COOKBOOK.md) | **AI 编码代理零样本编写与自愈闭环**：先加载根目录精简上下文入口 `llms.txt`，再按本手册执行两层最小上下文注入（`llms.txt` + `giftc ai-skeleton`）、查用 P-1 22 词速查卡与 8 个标准模板、规避十大跨语言高频幻觉并运行单轮 JSON 诊断自愈闭环。 |
| [`ARCHITECTURE_RUNBOOK.md`](./ARCHITECTURE_RUNBOOK.md) | **日常验证与生产运维操作**：涵盖全量静态与编译校验、受限容器 `--serial` 串行模式、`giftc` 与 `gift-verifier` 核心二进制入口、Day-2 `gift-ops` SRE 灾备原语及 `SPEC-M6` `< 16 KiB` Wasm 客户端集成。 |

> **两份迁移手册的分工界限**：
> - 阅读 [`ROSETTA_STONE_MIGRATION_GUIDE.md`](./ROSETTA_STONE_MIGRATION_GUIDE.md) 解决**“语法概念怎么映射、团队如何按绞杀者模式分阶段引入 Gift、各源语言的适用边界在哪里”**（语言级对照与架构演进策略）。
> - 阅读 [`EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK.md`](./EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK.md) 解决**“如何对真实外部大仓执行 `lift-repo` / `compare-repo` / `smt-check` / `remap-trace` 自动化工具链闭环，并评估非金融系统核心的实测基准”**（仓库级工具链流水线与基准手册）。

## 3. Explanation · 理解导向（设计认识论、意图边界与历史考古，3 份）

面向希望深入理解 Gift 语法最小性、形式化证明纪律与跨行业建模能力的读者，建议按以下顺序阅读：

1. **第一步 · 设计认识论与意图边界**：[`DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md`](./DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md)
   - 阐释二元本体论与四阶段工程闭环的同构关系、核心人类意图与边缘问题的严格二分（`EB-1` / `EB-2` / `EB-3`）、不迁就大模型先验法则（Anti-LLM-Capitulation Law）以及无限空间词典序帕累托证明纪律。
2. **第二步 · 全球 10 大意图域与语法全景图谱**：[`GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md`](./GLOBAL_10_DOMAIN_INTENT_AND_SYNTAX_ATLAS.md)
   - 系统展示全球 10 大互斥穷尽意图域在 P-1 22 词表层下的 `+0` 新关键字压测结果、四个物理不可约维度与诚实边界、编译器 8 类自动推导合约以及低延迟常驻 LSP 设计准则。
3. **第三步 · 编程语言历史考古与选择性控制**：[`PL_HISTORICAL_ARCHAEOLOGY_AND_SELECTIVE_CONTROL.md`](./PL_HISTORICAL_ARCHAEOLOGY_AND_SELECTIVE_CONTROL.md)
   - 从第一性原理回溯 1957–2025 主流编程语言在语法、内存模型、并发与验证机制上的历史演化沉积，阐明“选择性控制（人只控制必要意图）”如何以最小必要语义基替代历史惯性负担。

## 4. Reference · 参考指向（版本发布基线与 Core 权威规范直达）

- **版本发布说明（本目录，1 份）**：[`RELEASE_NOTES_v0.1.0.md`](./RELEASE_NOTES_v0.1.0.md) — `v0.1.0` 公开开源正式发布说明（中英双语摘要、完整交付面清单、工具链基线与诚实边界声明）。
- **Core 语言规范与机读基准**：[`docs/spec/README.md`](../spec/README.md) · [`00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md) · [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](../spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md) · [`tokens.json`](../spec/ref/tokens.json) · [`grammar.ebnf`](../spec/ref/grammar.ebnf) · [`diagnostics.json`](../spec/ref/diagnostics.json)
- **CLI 与运行时参考**：[`docs/reference/CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)（分册：[`core_commands.md`](../reference/cli/core_commands.md) · [`workspace_and_ops.md`](../reference/cli/workspace_and_ops.md) · [`analysis_and_interop.md`](../reference/cli/analysis_and_interop.md)） · [`CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](../reference/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md)
- **架构、ADR 与示例入口**：[`docs/architecture/README.md`](../architecture/README.md) · [`docs/adr/README.md`](../adr/README.md) · [`examples/README.md`](../../examples/README.md) · 返回文档总枢纽 [`docs/README.md`](../README.md)
