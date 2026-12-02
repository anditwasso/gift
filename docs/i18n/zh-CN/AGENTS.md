> **语言**: [English](../../../AGENTS.md) | **简体中文**

# Gift 单体仓库智能体操作索引

> **非规范性中文参考译本**：本文件对应规范性英文原件 [`AGENTS.md`](../../../AGENTS.md)。如存在表述差异，以规范性英文原件为准。

请从 [docs/README.md](../../README.md)（Diátaxis 与五平面文档中心）、[docs/ARCHITECTURE.toml](../../ARCHITECTURE.toml)（单一归属注册表）、[llms.txt](../../../llms.txt)（机器索引）以及 [llms-spec.txt](../../../llms-spec.txt)（权威 Gift Core v1.0 LLM 语法与交互契约）入手。规范语义位于 [Clean Spec v1.0](../../../spec/README.md)；实时指标与定理索引自动生成于 [SYSTEM_SNAPSHOT.md](../../generated/SYSTEM_SNAPSHOT.md) 与 [THEOREM_INDEX.md](../../../proofs/THEOREM_INDEX.md)。切勿从正文中猜测易变计数，也勿跨平面重复记录事实。

作为每次变更的一部分，须将每一项有价值的知识增量整合进其当前仓库归属者。语义提取、保留、证据与退役均须遵循[知识变更规则](../../governance/DOCS_ARCHITECTURE.md#knowledge-changes)。

## 当前仓库地图

| 板块 | 入口 | 权威范围 |
| :--- | :--- | :--- |
| **LLM 语言契约** | [llms-spec.txt](../../../llms-spec.txt) | 冻结的 21 关键字 LL(1) EBNF 文法、18 级 Pratt 优先级、MVS-2a/三区规则、`--llm-compact` 线格式以及 MCP 2.0 契约 |
| **规范性标准** | [spec/README.md](../../../spec/README.md) | Clean Spec v1.0 各章（`00`–`09`）、附录以及 `spec/machine/` 下的机器注册表（`grammar_21word.ebnf`、`upq_spine_v1.json`、`wire_protocols_v1.json`、`diagnostics_v1.json`、`redteam_64_manifest.json`） |
| **行业领域图谱（`D01`–`D10`）** | [docs/domains/README.md](../../domains/README.md) | 十个互斥且完备（MECE）的垂直领域蓝图（`D01` 金融至 `D10` 本地优先/UI/边缘），全部降级至冻结的 Gift Core v1.0 原语 |
| **现行架构 RFC** | [RFC-001](../../rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md) · [RFC-002](../../rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md) · [RFC-003](../../rfcs/RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) · [RFC-004](../../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) · [RFC-005](../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) | 编码前架构契约，覆盖后端整合、独立 Wall-2 验证、零漏洞 C-ABI/SSOT、零关键字领域闭合与 MECE 概念边界 |
| **可视化架构图** | [docs/diagrams/README.md](../../diagrams/README.md) | 28 张受源码版本控制的 Mermaid 架构图（`G01`–`G28`）与双主题 SVG 投影 |
| **诊断与 CLI 参考** | [ERROR_CODE_ENCYCLOPEDIA.md](../../reference/ERROR_CODE_ENCYCLOPEDIA.md) · [CLI_REFERENCE.md](../../reference/CLI_REFERENCE.md) | 与 `diagnostics_v1.json` 1:1 同步的 `E-*`/`W-*` 诊断百科全书与规范 CLI 命令表面 |

## 宪法级架构不变量

1. **零关键字与零 TCB 膨胀的领域闭合（[RFC-004](../../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)）**：跨越 `D01`–`D10` 的新领域能力必须（MUST）严格通过冻结的 21 关键字表面（`17` 个全局、`2` 个上下文相关 `in`/`by`、`2` 个仅限循环 `break`/`continue`）、标准库类型/端口（`std/MANIFEST.json`）以及既有 Zone A/B/C 边界来表达——保持 `+0` 新增全局关键字与 `+0` Wall-2 TCB SLOC 或外部依赖。
2. **MECE 概念边界宪法（[RFC-005](../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)）**：每一项架构概念（证明层级 `T0`–`T3`、五级证据半格 `Unproved < Trust < Runtime < Dst < Proven`、双重污点格 `Secret<T>` vs. `Untrusted<T>`、二进制接缝 `ABI-S1`–`ABI-S4` 与语义闸门 `GATE-Z1`–`GATE-Z5`）都必须（MUST）具备唯一权威归属者、无重叠内部状态划分，以及对保留位或未注册诊断码的故障关闭拒绝。
3. **Wall-2 可信计算基（TCB）隔离与安全**：工作区每个 crate 都必须（MUST）保持 `#![forbid(unsafe_code)]`；Wall 2（`crates/gift-tcb-core`、`tcb/`、`bin/gift-verifier`）必须（MUST）保持 `0` 第三方依赖、`0` 来自 Wall 1 的入边、库 crate 全量 `#![no_std]`，且 `rustfmt` 后的 SLOC 在宪法上限之内（`just dag`、`just sloc`）。Wall 1 第三方依赖策略受 [GOVERNANCE.md](../../../GOVERNANCE.md#43-constitutional-floor-non-waivable-invariants) 治理。

## 领域归属与技能入口

| 领域任务 | 技能入口 | 权威工作区归属 |
| :--- | :--- | :--- |
| 编写或检查 Gift 程序 | [gift-author](../../../.agents/skills/gift-author/SKILL.md) | [llms-spec.txt](../../../llms-spec.txt) · [Clean Spec 文法](../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [examples/](../../../examples/README.md) · [std/](../../../std/MANIFEST.json) |
| 修改编译器、运行时、CLI 或 Wall-2 TCB | [gift-compiler-tcb](../../../.agents/skills/gift-compiler-tcb/SKILL.md) | [ARCHITECTURE.md](ARCHITECTURE.md) · [TRUST_BOUNDARY.md](TRUST_BOUNDARY.md) · [Cargo.toml](../../../Cargo.toml) · [CLI_REFERENCE.md](../../reference/CLI_REFERENCE.md) |
| 开展 Lean 4 证明与公理审计 | [gift-formal-proofs](../../../.agents/skills/gift-formal-proofs/SKILL.md) | [proofs/README.md](../../../proofs/README.md) · [proofs/lean4/README.md](../../../proofs/lean4/README.md) · [AxiomCheck.lean](../../../proofs/lean4/Audit/AxiomCheck.lean) |
| 迁移代码或生成 FFI 绑定 | [gift-polyglot-migration](../../../.agents/skills/gift-polyglot-migration/SKILL.md) | [contracts/](../../../contracts/README.md) · [TOOLCHAIN.md](../../reference/TOOLCHAIN.md) · [OPEN_GAPS.md](OPEN_GAPS.md) |
| 维护文档、规范或 ADR | [gift-ssot-docs](../../../.agents/skills/gift-ssot-docs/SKILL.md) | [docs/README.md](../../README.md) · [docs/ARCHITECTURE.toml](../../ARCHITECTURE.toml) · `just docs-sync` · `just docs-check` |
| 审计或执行私有发布 | [gift-release-audit](../../../.agents/skills/gift-release-audit/SKILL.md) | [REPOSITORY_HYGIENE.md](../../governance/REPOSITORY_HYGIENE.md#release-procedure) · [release.yml](../../../.github/workflows/release.yml) |

所有技能工作流均位于上述 6 个受维护的 `SKILL.md` 入口中；权威参考、模板与闸门位于 `docs/`、[rfcs/0000-template.md](../../../rfcs/0000-template.md)、[docs/adr/ADR-000_TEMPLATE.md](../../adr/ADR-000_TEMPLATE.md)、`spec/` 与 `scripts/`。

## 不可妥协的机械闸门

[justfile](../../../justfile) 与 [ci.yml](../../../.github/workflows/ci.yml) 定义了全部构建与 CI 入口。请始终在仓库根目录以 `python -B` 调用独立 Python 验证脚本（参见 [scripts/README.md](../../../scripts/README.md)）：

| 验证脚本 / 命令 | 强制执行的机械不变量 |
| :--- | :--- |
| `python -B spec/machine/check_clean_spec.py` | Clean Spec v1.0 章节完整性、零冲突 LL(1) 文法、101 个操作码、线协议布局、`diagnostics_v1.json` 及 64 个红队向量 |
| `python -B scripts/render_and_verify_diagrams.py --check` | 静态 Mermaid 语法、零行话检查、双主题 SVG 边界及 `docs/diagrams/` 下的文档挂载验证 |
| `python -B scripts/check_rust2024_zone_matrix.py` | `spec/rust2024_zone_abc_matrix.json` 中的结构完整性、类别/规则计数与 RFC 2119 裁决 |
| `python -B scripts/verify_l25_tcb_equivalence.py` | Rust 到 Lean TCB 的线协议常量、操作码、位掩码与域分离标签机械一致性（`T0` / `T2.5` 桥接） |
| `python -B scripts/check_professionalism_and_hygiene.py` | 零日记体/宣传性行话、零泄露本地路径、`spec/SSOT_LOCK.json` 完整性、测试与源码物理分离以及 Rustdoc 完备性 |
| `python -B scripts/verify_v02_world_standard.py` | 统一预检卫生、零遗留僵尸标识符与宪法级仓库闸门检查 |
| `just dag` · `just sloc` · `just spec-check` · `just proofs` · `just docs-sync` · `just docs-check` | 工作区 DAG 无环性、Wall-2 硬安全不变量与 SLOC 遥测、红队套件、Lean 4 零 `sorry` 公理审计、快照生成以及文档链接/可达性验证 |
