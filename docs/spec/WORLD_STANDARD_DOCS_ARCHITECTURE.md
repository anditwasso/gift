---
id: SPEC-INFO-02
spec_id: SPEC-INFO-02
title: Gift 单仓信息架构与零漂移文档规范
status: frozen
cell: I1..I5->O4/ISO42010-SSOT
discipline: Information-Architecture
axis: 6Dim-Zero-Drift
owns_goals: []
covers_goals: []
---

# Gift 单仓信息架构与零漂移文档规范（SPEC-INFO-02）

> **术语约定**：本文中的「必须（MUST）」「禁止（MUST NOT）」「应当（SHOULD）」「可以（MAY）」按 RFC 2119 解释。

本规范依据 [`00_CONSTITUTION_AND_NUMBERS.md`](./00_CONSTITUTION_AND_NUMBERS.md) §1.7–§1.8 确立的**大一统商纤维截面定理**（$\mathcal{X} \cong \mathcal{I} \rtimes_\partial \prod \mathcal{M}_k$）与**全仓决策三条第一性元判断律**，定义 Gift 单仓文档体系的 **Thin 3-View + In-Repo Deterministic Projections** 权威模型、12 域单一主权注册表锚定、单仓零丢失原则、ISO/IEC/IEEE 42010:2022 视点映射以及零断链与零漂移强制规范。

## 1. Thin 3-View + In-Repo Deterministic Projections 权威模型

> **历史编号废除声明（词典序棘轮清理）**：原与 [`docs/GOVERNANCE.md`](../GOVERNANCE.md) 存在层级编号冲突的旧 **Layer 0–3** 编号体系（尤其是将机生目录 `docs/generated/` 错划入人工编写规范层 Layer 1 的历史缺陷）即日起**彻底废除**。全仓统一采用 **Thin 3-View + In-Repo Deterministic Projections** 单向权威模型，严格落实条件熵入库律（$H(x \mid \mathcal{I}, \partial) = 0$ 的确定性产物严禁手写、严禁混入人工编写规范视图）。

| 架构分区 | 角色定位与数学对应 | 权威载体与路径 | 写准入与单向权威约束 |
| :--- | :--- | :--- | :--- |
| **View 1 · Executable Ground Truth** | 机器可执行真值源（$\mathcal{I}_{\text{exec}}$） | `Cargo.toml`、`lakefile.toml`、`BOUNDARY_MANIFEST.json`、`crates/`、`proofs/lean4/`、`docs/spec/ref/*`（EBNF/JSON/Schema）、`examples/`、`tests/` | 最高仲裁视图；由 Rust 编译器、Lean 4 内核与 Schema 验证器直接强制执行，一切人工叙述必须服从本视图实测结果。 |
| **View 2 · Authored Normative & Governance Intent** | 人工编写规范与治理意图（$\mathcal{I}_{\text{norm}}$，$H > 0$） | `docs/spec/`、`docs/adr/`（含只读归档 `docs/adr/superseded/`）、`docs/architecture/`、`docs/reference/`、`docs/guides/`、[`GOVERNANCE.md`](../../GOVERNANCE.md)、[`docs/GOVERNANCE.md`](../GOVERNANCE.md)、`docs/DOMAIN_OWNERSHIP.toml`、`TRUST_BOUNDARY.md`、`OPEN_GAPS.md` | 仅准许写入不可约的人类设计意图、契约与决策权衡；每个概念在全仓仅允许唯一主权所有者（Single Owner），禁止硬编码易失统计计数，**严禁将 `docs/generated/` 划入本视图**。 |
| **View 3 · Thin Entry & Navigation** | 薄入口与人类/工具导览层（Thin Entry） | [`README.md`](../../README.md)、[`ARCHITECTURE.md`](../../ARCHITECTURE.md)、[`PROJECT_STATUS.md`](../../PROJECT_STATUS.md)、[`docs/README.md`](../README.md)、[`docs/adr/README.md`](../adr/README.md) | 轻量级路由与阅读入口；只承担导航与摘要指向职责，必须以相对路径超链接指向 View 1/View 2 权威载体，禁止复制规范正文或形成平行真源。 |
| **In-Repo Deterministic Projections** | 仓内确定性派生投影（$\prod \mathcal{M}_k$，$H(x \mid \mathcal{I}, \partial) = 0$） | `docs/generated/`（含 [`SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md)、`engineering_manifest.json`、`contracts/`、`views/` 下全部 24 张 SVG 工程视图）、[`docs/MASTER_STATUS_TABLE.md`](../MASTER_STATUS_TABLE.md)、[`llms.txt`](../../llms.txt)、`docs/.sync_lock.json` | 纯确定性自动投影纤维；由 `giftc docs-sync` 结合 BLAKE3 摘要锁从 View 1/View 2 实时派生生成，**禁止人工直接编辑，可随时销毁重建，严禁被 View 1/View 2 反向依赖**。 |

## 2. 12 域单一主权注册表、信任边界与单仓零丢失原则

### 2.1 三大核心治理与诚实边界锚点

为落实纤维正交与诚实边界律（Wall 1 $\perp$ Wall 2、严禁证据洗白），全仓文档与工程主权显式锚定以下三份核心权威契约：

1. **`docs/DOMAIN_OWNERSHIP.toml`（12 域单一主权注册表）**：以机器可读 TOML 唯一声明全仓 12 个正交信息域的权威所有者路径、职责边界与允许引用方；任何新增规范或修改主权归属必须先更新该注册表，严禁多文件争抢同一概念所有权。
2. **`TRUST_BOUNDARY.md`（信任边界与双墙隔离声明）**：集中锚定 Wall 1（非可信前端、类型推导与求解纤维）与 Wall 2（独立最小 TCB `crates/gift-verifier/`，硬依赖边界 `{syn, sha2}` 纯 SHA-256、零 LOC 上限）以及 Zone A/B/C 三区物理隔离边界，作为安全审计与证据等级判定的显式对照基准。
3. **`OPEN_GAPS.md`（已知开放缺口与诚实边界台账）**：唯一集中登记全仓所有未闭环实现缺口、已规范未实现条款及不可判定边界，严格区分「已实现并验证」「已冻结规范」与「已知开放缺口」，严禁在规范、入口文档或状态摘要中掩盖缺口或实施证据洗白。

### 2.2 单仓零丢失原则（Single-Monorepo Zero-Loss Principle）

Gift 坚持**单仓零丢失原则**：全仓所有规范、形式化证明、决策谱系与确定性可视化投影均必须完整保留在同一 Git 单体仓库内，支持完全离线复现与独立审计，禁止外迁至不可版本化的外部 Wiki 或在架构重构中静默丢弃高价值资产：

- **24 张仓内 SVG 确定性工程视图**：完整保留于 `docs/generated/views/`（覆盖 `01_architecture`、`02_behavior_and_protocols`、`03_data_security_and_proofs`、`04_industrial_mbse_and_ops`、`05_enterprise_views` 五个视点目录），作为 In-Repo Deterministic Projections 随仓版本化并由确定性同步管线维护。
- **68 个 Lean 4 形式化证明叶模块**：完整保留于 `proofs/lean4/` 的 7 域无环 DAG 体系内（`0 sorry / 0 custom axiom`，可独立离线复验；实时模块与定理统计同步投影于 [`SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md)）。
- **全部规范与 ADR 决策谱系**：`docs/spec/` 全部冻结规范、`docs/adr/` 全部活跃决策记录以及 [`docs/adr/superseded/`](../adr/superseded/) 全部历史取代归档均完整保留在单仓内，确保每一条设计约束均可双向追溯至原始权衡与退役依据。

## 3. 六维正交信息表征

Gift 单仓在 Thin 3-View + In-Repo Deterministic Projections 架构下，将全部信息按六个正交维度解耦存储（载体细则以 [`SPEC-INFO-01`](./INFORMATION_REPRESENTATION_STANDARD.md) 为唯一权威定义）：

1. **语义规范维**（View 2：`docs/spec/`）；
2. **决策演化维**（View 2：`docs/adr/` 及 `docs/adr/superseded/`）；
3. **治理与边界契约维**（View 2：`docs/GOVERNANCE.md`、`docs/DOMAIN_OWNERSHIP.toml`、`TRUST_BOUNDARY.md`、`OPEN_GAPS.md`）；
4. **形式化证据维**（View 1：`proofs/lean4/` 全部 68 个叶模块与 7 域 DAG）；
5. **可执行例证维**（View 1：`examples/` 正向例证与 `tests/` 负向/一致性测试集）；
6. **确定性拓扑与状态投影维**（In-Repo Deterministic Projections：`docs/generated/` 含 24 张仓内 SVG、`docs/MASTER_STATUS_TABLE.md`、`llms.txt` 与 `ADR-062` 自动同步锁）。

## 4. ISO/IEC/IEEE 42010:2022 利益相关方与视点映射

| 利益相关方（Stakeholder） | 核心关切（Concerns） | 架构视点（Viewpoint） | 权威文档与载体归属 |
| :--- | :--- | :--- | :--- |
| 语言设计者与形式化研究者 | 语法最小性、类型完备性、防空洞证明与 TCB 最小化 | 形式化语义与文法视点 | `docs/spec/M2_SYNTAX_CST_FMT.md`、`docs/spec/M4_SEMANTICS_TYPES_PROOFS.md`、`proofs/lean4/` |
| 编译器与工具链工程师 | 单主干管线、四纤维合成 $\Phi_T$、增量查询与无环 DAG | 编译器架构与工程视点 | `docs/architecture/ARCHITECTURE_STANDARD.md`、`docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md`、`docs/spec/M3_SCOPE_MODULE_EDITION.md` |
| 应用开发者与安全审计员 | CLI 契约、确定性诊断、双墙信任边界与开放缺口透明度 | 接口契约与诚实边界视点 | `docs/reference/CLI_REFERENCE.md`、`examples/`、`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`、`TRUST_BOUNDARY.md`、`OPEN_GAPS.md` |
| 仓库维护者与开源贡献者 | 12 域单一主权、ADR 流程、单仓零丢失与零漂移 CI 门禁 | 治理与信息架构视点 | `docs/GOVERNANCE.md`、`docs/DOMAIN_OWNERSHIP.toml`、`docs/adr/README.md` |
| 静态分析器与自动化代理 | 机器可读索引、BLAKE3 新鲜度校验、确定性投影与需求追溯槽位 | 知识图谱与机器检索视点 | `docs/spec/INFORMATION_REPRESENTATION_STANDARD.md`、`llms.txt`、`docs/generated/SSOT_METRICS_SNAPSHOT.md` |

## 5. 六条零断链与零漂移强制规范

1. **单一主权与条件熵入库强制**：每个概念定义或主表在全仓仅允许 `docs/DOMAIN_OWNERSHIP.toml` 指定的唯一权威文件；其余文档必须以相对路径超链接引用，严禁手写条件熵为零的统计数字或镜像复制整表。
2. **纯 ASCII 路径与文件名稳定性**：所有活跃路径必须为纯 ASCII，禁止残留版本号后缀（如 `_V29`）。
3. **相对路径断链零容忍**：所有文档内部链接必须通过静态断链检查（`python3 scripts/check_ssot.py`）。
4. **BLAKE3 摘要防漂移门禁**：全部仓内确定性投影（`docs/generated/`、`docs/MASTER_STATUS_TABLE.md`、`llms.txt`）必须与上游 View 1/View 2 真源保持 BLAKE3 哈希一致。
5. **编号连续性与尾部元数据隔离**：规范文档 H2 必须采用连续阿拉伯数字 `## 1.`..`## N.`，`## 知识图谱关联边` 固定置于文末且其后不得追加正文。
6. **手写规范与确定性投影物理隔离及公共文风约束**：人工编写规范（View 2）与机生投影（In-Repo Deterministic Projections）严格分离；正文坚持冷静、精确、可证伪的学术工程语言。

## 知识图谱关联边

- `[depends_on]` $\to$ [`00_CONSTITUTION_AND_NUMBERS.md`](./00_CONSTITUTION_AND_NUMBERS.md)
- `[refines]` $\to$ [`INFORMATION_REPRESENTATION_STANDARD.md`](./INFORMATION_REPRESENTATION_STANDARD.md)
- `[realizes]` $\to$ [`ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md`](../adr/ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md)
- `[references]` $\to$ [`GOVERNANCE.md`](../GOVERNANCE.md)
