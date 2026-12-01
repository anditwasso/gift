# ADR-077：五平面正交 SSOT × 因果脊梁统一 × Diátaxis 文档架构

`accepted` · 2026-12-01 · Gen 7

承接 [`ADR-062`](ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md)、[`ADR-066`](ADR-066_TRUTH_ALIGNMENT_AND_CONFLICT_RESOLUTION.md)、[`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-076`](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md)。现行规则由[文档架构规范](../governance/DOCS_ARCHITECTURE.md)和[注册表](../ARCHITECTURE.toml)维护。

## 1. 背景与根因剖析

此前仓库文档长期暴露出三类结构性缺陷：

1. **三代际信息混杂与多头散落**：`v0.1`（22 词 / 14-Crate）草稿、`Wave 11–14` 架构宣言与 `v0.2.0` Star-11 清单混居，同一事实（Crate 数量、外部依赖、SLOC、CLI 目标、`R01–R16`、`21/21` 轮子、`HIR-01..09`）在十余份文件重复手写。
2. **错误收口反模式**：曾尝试将根文档与子系统 README 掏空成 1 行重定向桩全部塞入单一 `docs/README.md`，或未经提炼直接将整批早期文档塞入静态归档目录，既破坏可读性，又令宝贵原理陷入不可达冷宫。
3. **同物拆表（1D Horizontal Fragmentation）**：即使归入同一目录，原本存在严格因果或一对多映射关系的实体仍被拆成独立平铺小表（如 Crate 依赖表与 Wall 2 SLOC 表分离；`Law 1..5`、`HB-01..08`、`HIR-01..09`、`Tier 1..3`、`3-Tier Triage`、`GoF A/B/C`、`16-Cell G-01..20`、`30 理论` 各自成表；`PROJECT_STATUS`/`OPEN_GAPS`/`ROADMAP`/`BENCHMARKS` 缺乏单向追踪主表；`Verification Commands` 在 4 份文档各自平铺）。

## 2. 治本架构裁决

按用途和权威划分文档。决定如何维护每项信息时，先识别来自规范、已运行实现、历史裁决还是可复现的观测。把同一实体的属性收进一张有稳定键的表，把不同实体之间的联系保留为关系。采用 Diátaxis 导航，并参考 ISO/IEC/IEEE 42010 的关切与视点组织架构说明。现行规则及其依据见[文档架构规范](../governance/DOCS_ARCHITECTURE.md)。

将可计算的工作区事实交给[投影生成器](../../scripts/sync_docs.py)，将页归属、关系所有者和可机检的有限集合登记到[注册表](../ARCHITECTURE.toml)。历史文件通过[精确 Git 溯源](../archive/README.md)访问。仍适用的要求与未完成的验收由[缺口台账](../../OPEN_GAPS.md)跟踪。

## 3. 后果

`just docs-check` 校验已编码的归属、关系和覆盖要求。涉及新分类、历史义务或事实归属的变更还需按[审阅规则](../governance/DOCS_ARCHITECTURE.md#2-relations-and-mece-review)核对语义、证据及适用范围。
