# 架构决策谱系总览（ADR-056 .. ADR-077）

本页提供早期编号的来源，以及现存决策的演化线索。当前编号与记录查阅[决策目录](README.md)，现行语言契约见 [Clean Spec](../../spec/README.md)。

## 1. 历史编号与现存裁决

同一数字在早期研究和工程编号中可能有不同含义。引用时带上命名空间和 Git 版本。

| 编号命名空间 | 原始范围 | 查阅权威 |
| --- | --- | --- |
| `HIST-ADR` | 早期研究 `001–134` | [历史命名空间索引](https://github.com/sec-platform/gift/blob/c2c3374bfda5dc15207fe225610cc3b05104b138/docs/adr/ADR_LINEAGE.md)及其列出的研究治理卷。 |
| `ENG-ADR` | 早期工程 `001–055` | [工程裁决原始注册表](https://github.com/sec-platform/gift/blob/c2c3374bfda5dc15207fe225610cc3b05104b138/docs/engineering/00_constitution_and_adrs/ADR_REGISTRY.md)。 |
| `ADR` | 现存逐篇裁决 `056–077` | [当前决策目录](README.md#adr-catalog)，按条目查询状态和取代关系。 |

## 2. 已取代裁决清单（`superseded`）

各裁决的状态及取代去向见[决策目录](README.md#adr-catalog)。

## 3. 核心演化链（Gen 5 -> Gen 7）

- **表层语法与规范核心**：`ADR-056..058` -> `ADR-063` -> `ADR-067` -> `ADR-072` / `ADR-073` / `ADR-074` -> [**Clean Spec v1.0 & Star-11 (`ADR-076`)**](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md)
- **工作区拓扑、代码生成与 TCB**：`ADR-059` / `ADR-065` -> `ADR-075` -> [**Dual-Lane Anti-NIH & Wall 2 (`ADR-076`)**](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md)
- **信息架构与文档治理**：`ADR-062` / `ADR-066` / `ADR-069` / `ADR-070` / `ADR-072` -> [**五平面正交 SSOT 与 Diátaxis 架构 (`ADR-077`)**](ADR-077_FIVE_PLANE_SSOT_DOCUMENTATION_ARCHITECTURE.md)
