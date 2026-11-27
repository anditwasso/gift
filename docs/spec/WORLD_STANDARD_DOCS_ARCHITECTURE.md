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

本规范定义 Gift 单仓文档体系的权威层级、正交信息表征、ISO/IEC/IEEE 42010:2022 视点映射以及零断链与零漂移约束。

## 1. 四层严格单向权威链路

| 层级 | 名称 | 典型载体与路径 | 权威属性与变更约束 |
| :--- | :--- | :--- | :--- |
| **Layer 0** | 机器可执行单一事实源（Executable SSOT） | `Cargo.toml`、`lakefile.toml`、Lean 4 证明核源码、EBNF 文法、JSON Schema | 最高仲裁层；由编译器与 Schema 验证器强制执行。 |
| **Layer 1** | 人工编写规范层（Authored Normative Layer） | `docs/spec/`、`docs/adr/`、`docs/generated/`、`docs/GOVERNANCE.md` | 规范性文本层；每个概念仅允许唯一权威文件（Single Owner），禁止硬编码易失计数。 |
| **Layer 2** | 知识图谱与哈希投影层（BLAKE3 Projection Layer） | `docs/MASTER_STATUS_TABLE.md`、`llms.txt`、`docs/.sync_lock.json` | 自动派生层；由 `giftc docs-sync` 基于 BLAKE3 摘要生成，禁止人工直接编辑。 |
| **Layer 3** | 只读消费视图层（Generated Read-Only Views） | 自动生成的 SVG/DOT/MMD 工程图与 HTML 图谱 | 纯只读展示层；可随时销毁重建，严禁被上层反向依赖。 |

## 2. 六维正交信息表征

Gift 单仓将全部信息按六个正交维度解耦存储（载体细则以 [`SPEC-INFO-01`](./INFORMATION_REPRESENTATION_STANDARD.md) 为唯一权威定义）：语义规范维（`docs/spec/`）、决策演化维（`docs/adr/`）、工程契约维（`docs/generated/`）、形式化证据维（`proofs/lean4/`）、可执行例证维（`examples/` 与测试集）、拓扑与状态投影维（`ADR-062` 自动维护）。

## 3. ISO/IEC/IEEE 42010:2022 利益相关方与视点映射

| 利益相关方（Stakeholder） | 核心关切（Concerns） | 架构视点（Viewpoint） | 权威文档与载体归属 |
| :--- | :--- | :--- | :--- |
| 语言设计者与形式化研究者 | 语法最小性、类型完备性、防空洞证明与 TCB 最小化 | 形式化语义与文法视点 | `docs/spec/M2_SYNTAX_CST_FMT.md`、`docs/spec/M4_SEMANTICS_TYPES_PROOFS.md`、`proofs/lean4/` |
| 编译器与工具链工程师 | 单主干管线、增量查询、模块边界与无环 DAG | 编译器架构与工程视点 | `docs/architecture/ARCHITECTURE_STANDARD.md`、`docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md`、`docs/spec/M3_SCOPE_MODULE_EDITION.md` |
| 应用开发者与安全审计员 | CLI 契约、确定性诊断、可运行示例与诚实边界 | 接口契约与例证视点 | `docs/reference/CLI_REFERENCE.md`、`examples/`、`docs/spec/00_CONSTITUTION_AND_NUMBERS.md` |
| 仓库维护者与开源贡献者 | 单一所有权、ADR 流程、零漂移 CI 门禁 | 治理与信息架构视点 | `docs/GOVERNANCE.md`、`docs/adr/README.md` |
| 静态分析器与自动化代理 | 机器可读索引、BLAKE3 新鲜度校验、需求追溯槽位 | 知识图谱与机器检索视点 | `docs/spec/INFORMATION_REPRESENTATION_STANDARD.md`、`llms.txt` |

## 4. 六条零断链与零漂移强制规范

1. **单一所有权与禁止镜像复制**：每个概念定义或主表在全仓仅允许唯一权威文件，其余文档必须以相对路径超链接引用。
2. **纯 ASCII 路径与文件名稳定性**：所有活跃路径必须为纯 ASCII，禁止残留版本号后缀（如 `_V29`）。
3. **相对路径断链零容忍**：所有文档内部链接必须通过静态断链检查（`python3 scripts/check_ssot.py`）。
4. **BLAKE3 摘要防漂移门禁**：派生状态表与索引必须与上游源码保持 BLAKE3 哈希一致。
5. **编号连续性与尾部元数据隔离**：规范文档 H2 必须采用连续阿拉伯数字 `## 1.`..`## N.`，`## 知识图谱关联边` 固定置于文末且其后不得追加正文。
6. **手写规范与生成产物隔离及公共文风约束**：手写规范与机生视图分离；正文坚持冷静、精确、可证伪的学术工程语言。

## 知识图谱关联边

- `[depends_on]` $\to$ [`00_CONSTITUTION_AND_NUMBERS.md`](./00_CONSTITUTION_AND_NUMBERS.md)
- `[refines]` $\to$ [`INFORMATION_REPRESENTATION_STANDARD.md`](./INFORMATION_REPRESENTATION_STANDARD.md)
- `[realizes]` $\to$ [`ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md`](../adr/ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md)
- `[references]` $\to$ [`GOVERNANCE.md`](../GOVERNANCE.md)
