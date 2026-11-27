---
id: SPEC-INFO-01
spec_id: SPEC-INFO-01
title: Gift 信息表征与需求追溯标准
status: frozen
cell: I1,I5->O1,O4/Pareto
discipline: Meta/Information-Org
axis: Zero-Drift-Projection
owns_goals: []
covers_goals: []
---

# Gift 信息表征与需求追溯标准（SPEC-INFO-01）

> **术语约定**：本文中的「必须（MUST）」「禁止（MUST NOT）」「应当（SHOULD）」「可以（MAY）」按 RFC 2119 解释。

本规范确立 Gift 单仓内六类正交信息载体的边界定义与校验机制，并规定规范性需求的结构化追溯槽位格式。

## 1. 六大正交信息载体标准

| 编号 | 信息载体类型 | 权威存放路径 | 验证机制 | 核心承载内容 |
| :--- | :--- | :--- | :--- | :--- |
| **C-1** | 机器可执行事实源 | `Cargo.toml`、`lakefile.toml`、`docs/spec/ref/*`、`proofs/lean4/` | 编译器、Schema 与 Lean 内核校验 | 工作区依赖图、封闭文法、诊断码注册表、形式化定理 |
| **C-2** | 规范文档 | `docs/spec/` | RFC-2119、连续阿拉伯数字 H2、`check_ssot.py` | 语言词法/语法、作用域、类型系统、证明义务、信息架构 |
| **C-3** | 架构决策记录（ADR） | `docs/adr/` | MADR 4.0 结构与谱系索引 | 不可逆架构权衡、被否决方案与遗留退役依据 |
| **C-4** | 工程契约与参考文档 | `docs/generated/` | 与源码/CLI 契约测试同步校验 | 单主干编译器管线、CLI 选项与退出码、运维手册 |
| **C-5** | 可执行例证与测试集 | `examples/`、`crates/*/tests/` | 编译、运行与诊断快照回归 | 正向可运行示例、负向诊断夹具与自举压力测试 |
| **C-6** | 只读派生投影与索引 | `docs/MASTER_STATUS_TABLE.md`、`llms.txt`、`docs/generated/01..06/` | `ADR-062` BLAKE3 摘要一致性门禁 | 状态矩阵、跨文档图谱、架构拓扑图、机器检索索引 |

## 2. 需求结构化追溯槽位

| 槽位名称 | 字段类型 | 必填性 | 语义定义与取值约束 |
| :--- | :--- | :--- | :--- |
| `req_id` | 字符串（全局唯一） | 必须 | 采用 `REQ-<SPEC>-<SEQ>` 或 `INV-<SPEC>-<SEQ>` 命名 |
| `normative_level` | 枚举 | 必须 | 严格限定为 `MUST`、`MUST NOT`、`SHOULD`、`MAY` |
| `authority_owner` | 相对路径 + 锚点 | 必须 | 指向定义该条款的唯一 Layer 1 规范文档与具体章节 |
| `verification_tier` | 枚举 | 必须 | 严格区分 `[Tier-A]`（Lean 4 机械证明或编译期静态强制）与 `[Tier-B]`（确定性集成测试或运行时哨兵） |
| `evidence_artifact` | 相对路径 / 符号名 | 必须 | 指向可执行的 Layer 0 或 C-5 验证证据；未实现项显式标注 `OPEN-GAP` |
| `adr_rationale` | ADR 编号列表 | 应当 | 指向该约束的设计决策依据（如 `ADR-062`、`ADR-070`） |

## 知识图谱关联边

- `[depends_on]` $\to$ [`WORLD_STANDARD_DOCS_ARCHITECTURE.md`](./WORLD_STANDARD_DOCS_ARCHITECTURE.md)
- `[depends_on]` $\to$ [`00_CONSTITUTION_AND_NUMBERS.md`](./00_CONSTITUTION_AND_NUMBERS.md)
- `[realizes]` $\to$ [`ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md`](../adr/ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md)
- `[references]` $\to$ [`GOVERNANCE.md`](../GOVERNANCE.md)
