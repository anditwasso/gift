---
id: SPEC-INFO-01
status: frozen
cell: I1,I5->O1,O4/Pareto
discipline: Meta/Information-Org
axis: Zero-Drift-Projection
owns_goals: []
covers_goals: []
---

# Gift 全工程信息表示法宪法（6 大正交信息载体标准）

> **核心原则**：2D 矩阵（如 4 跳 × 4 公理 = 16 格证明矩阵）只适合表达**覆盖完备性**，强行把所有工程信息塞进表格会导致信息失真。Gift 单仓按信息本身的数学结构，严格采用 **6 种正交表示载体**：

| 载体类型 | 表达的信息本质 | 16 格证明矩阵为何表示不了 | 本仓唯一规范承载路径 |
| :--- | :--- | :--- | :--- |
| **1. 2D 完备性矩阵** | 静态覆盖与缺口定位（4 跳 × 4 公理 / $I_5 \times O_4$） | （本身即矩阵） | `docs/MASTER_STATUS_TABLE.md`、`docs/spec/00_CONSTITUTION_AND_NUMBERS.md` |
| **2. 有向知识图谱（DAG）** | 跨模块依赖、因果传播、影响闭包、证明归属边 | 表格无法自然表达传递依赖、环检测与局部子图 | Obsidian 强类型边（`[depends_on]`/`[refines]`/`[proves]`/`[mitigates]`）、`ImpactGraph`、Module DAG |
| **3. 不可变决策谱系（ADR）** | 时间演化、为何否决某方案、历史反例记忆 | 静态网格没有时间轴与“被否决原因”维度 | `docs/adr/ADR-*.md`、`docs/adr/ADR_LINEAGE_MASTER.md` |
| **4. 有限状态机与协议** | 并发时序、崩溃恢复、租约生命周期、会话对偶 | 表格无法直观表达合法/非法迁移边与挂起衰减 | `LeaseState`、`BelnapVoucherState`、`PersistedCps`、24 张 ISO 42010 SVG 图谱 |
| **5. 机器可读形式 Schema** | 文法产生式、标准库签名、二进制字节布局、诊断码表 | 自然语言表格无法被编译器与测试直接消费 | `docs/spec/ref/{grammar_44.ebnf, stdlib_30.sig, wire_formats.schema.json, diagnostics_catalog.json, diagnostics_pending.json}`、`BOUNDARY_MANIFEST.json` |
| **6. 密码学自动投影账本** | 实时实测数据、失步状态、可验证构建与发布收据 | 手写文档在提交瞬间即过期，必须由哈希自动投影 | `llms.txt`、`docs/.sync_lock.json`（BLAKE3 100% 生产 Rust 覆盖）、`Rust0VerificationReceipt`、`RecoveryReceipt` |

## 知识图谱关联边
- `[depends_on]` $\to$ [总纲 SPEC-CONST-00](./00_CONSTITUTION_AND_NUMBERS.md)
- `[refines]` $\to$ [ADR-062 知识图谱与纯 Rust BLAKE3 投影](../adr/ADR-062_KNOWLEDGE_GRAPH_BLAKE3_SSOT_PROJECTION.md)
- `[refines]` $\to$ `crates/gift-cli/src/ssot_sync.rs`

## 5. 需求结构化追溯槽位（Distilled from `requirement-structure`）

每条规范需求具备唯一稳定标识（`SPEC-*` / `G-*` / `ADR-*`）、显式层级依赖边与机器可核验的验收槽位，通过 `GFTSPAN1` 源码锚点、`// @spec(ID)` Rust 绑定、`-- @spec(ID)` Lean 4 绑定及 `GFC1 v2` 证书形成端到端双向追溯闭环。
