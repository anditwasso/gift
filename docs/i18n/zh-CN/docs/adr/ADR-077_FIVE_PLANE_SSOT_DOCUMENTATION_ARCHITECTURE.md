> **语言**: [English](../../../../adr/ADR-077_FIVE_PLANE_SSOT_DOCUMENTATION_ARCHITECTURE.md) | **简体中文**

# ADR-077：五平面正交 SSOT、因果主干统一与 Diátaxis 文档架构

- **状态**：`accepted`（`v0.2.0` 基线）
- **日期**：`2026-12-01`
- **承接**：[`ADR-062`](ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md)、[`ADR-066`](ADR-066_TRUTH_ALIGNMENT_AND_CONFLICT_RESOLUTION.md)、[`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)、[`ADR-076`](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md)
- **权威锚点**：[`DOCS_ARCHITECTURE.md`](../governance/DOCS_ARCHITECTURE.md) · [`ARCHITECTURE.toml`](../../../../ARCHITECTURE.toml) · [`Domain Atlas`](../domains/README.md) · [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)

## 1. 背景与根因分析

仓库文档的早期迭代存在三项结构性缺陷：

1. **跨代际漂移与事实重复**：`v0.1` 草案笔记（22 关键字 / 14-crate 原型）、遗留设计宣言与 `v0.2.0` 27-crate 工作区清单在缺乏明确权威的情况下共存，导致相同事实（crate 数量、外部依赖、Wall 2 安全不变量、CLI 目标、轮子清单与诊断注册表）在十余个文件中被手工维护。
2. **折叠反模式**：将根指南与子系统 README 折叠为指向单一总索引的一行重定向存根——或将未经整理的草案倾倒至静态归档目录——会破坏导航并掩埋核心设计依据。
3. **水平表碎片化**：受严格一对多或因果关系约束的实体被拆分到互不连通的平面表格中（例如将 crate 依赖矩阵与 Wall 2 安全不变量检查分离、将验证命令表分散在四个文件中，或将状态、缺口与基准跟踪分散而缺少单一单向台账）。

## 2. 核心架构决策

依据 [五平面 SSOT 架构](../governance/DOCS_ARCHITECTURE.md) 与 [双轴 MECE 概念边界宪法（`RFC-005`）](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)，按**用途、权威性与 MECE 边界**对每份文档进行划分：

1. **五个正交权威平面**：
   - **规范性标准（`spec/`、`docs/rfcs/`）**：冻结的语言、类型/效应、线协议、运行时与宪法契约（`Clean Spec v1.0`、`RFC-001`–`RFC-005`）。
   - **可执行实现与机器投影（`crates/`、`tcb/`、`bin/`、`scripts/sync_docs.py`）**：计算得出的工作区指标、crate 依赖图与清单均由机器投影生成，而非手工抄录。
   - **架构决策（`docs/adr/`、`docs/ARCHITECTURE.toml`）**：不可变决策记录（`ADR-*`）以及映射页面归属、关系归属与有限枚举集的机检注册表。
   - **领域架构图谱（`docs/domains/`）**：十大行业零关键字领域图谱（[`docs/domains/README.md`](../domains/README.md)，`D01`–`D10`，与 [`RFC-004`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) 对齐），作为垂直领域映射的唯一规范归属，不重复核心语言规则。
   - **Diátaxis 导航与运营证据（`docs/tutorials/`、`docs/how-to/`、`docs/reference/`、`docs/architecture/`、`OPEN_GAPS.md`）**：面向读者的教程、任务指南、参考手册与 ISO/IEC/IEEE 42010 架构视图，配合诚实且可复现的缺口台账。
2. **以实体为中心的关系建模**：将同一实体的属性收敛到单一稳定主键表中，以显式超链接或已注册关系表达跨实体链接，并强制跨平面零重复散文归属。
3. **溯源与诚实缺口跟踪**：将计算类工作区事实委托给 [`scripts/sync_docs.py`](../../../../../scripts/sync_docs.py)，在 [`docs/ARCHITECTURE.toml`](../../../../ARCHITECTURE.toml) 中注册页面归属与有限集合，通过 [精确 Git 溯源](../archive/README.md) 保存退役历史文档，并在 [`OPEN_GAPS.md`](../../OPEN_GAPS.md) 中跟踪所有未闭环需求。

## 3. 后果与强制执行

- `just docs-check` 机械验证 [`docs/ARCHITECTURE.toml`](../../../../ARCHITECTURE.toml) 中声明的已注册归属权、关系链接与覆盖率不变量。
- 引入新分类、历史义务或跨平面事实归属的变更，必须通过 [`DOCS_ARCHITECTURE.md`](../governance/DOCS_ARCHITECTURE.md#2-关系建模与-mece-评审) 中的语义、证据与范围检查表，并遵守 [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)。
