---
id: SPEC-CONST-00
status: frozen
cell: I1-I5->O1-O4/All
discipline: Meta/Foundations
axis: Constitutional-SSOT
owns_goals: []
covers_goals: []
---

# Gift 统一工程宪法与冻结主数值总账（`GIFT-CONST-SSOT v2.4`）

> **权威定位**：统一 Gift 单仓的**层 1 唯一真理源（SSOT）**手写宪法、4×4 闭环证明总纲（`G-01`–`G-20`）与冻结主数值总账。  
> **严格单向层级**：层 1 设计规约（[`docs/spec/`](./M1_LEXER_PHYSICAL.md) + [`docs/spec/ref/`](./ref/grammar_44.ebnf) + [`docs/adr/`](../adr/README.md)）$\to$ 层 2 形式化证明（`proofs/lean4/`）$\to$ 层 3 编译器实现（`crates/`）$\to$ 层 0 只读自动投影（`llms.txt`、`docs/MASTER_STATUS_TABLE.md`）。

## 一、4 跳 × 4 公理封闭证明总纲（16 格 / `G-01`–`G-20`）

语言从人脑意图直达物理执行严格由 4 次不可约载体相变构成：
$$I \xrightarrow{f_1\;\text{编码}} S \xrightarrow{f_2\;\text{解析}} T \xrightarrow{f_3\;\text{语义/证明}} C \xrightarrow{f_4\;\text{编译/复验}} M$$
每一跳均受 3 条数学映射公理（**唯一性、保真性、完备性**）+ 1 条物理资源约束（**最优性**）封闭约束，首尾复合（`Gift55`）导出端到端终极保真总定理。

## 二、冻结主数值总账（Frozen Numbers Ledger · v2.4 Final）

| 规范维度 | 冻结精确值 | 规范构成与权威锚点 |
| :--- | :---: | :--- |
| **Felleisen 不可约顶层原语** | **3** | `Entity+Law`、`Causal Rule`、`World Boundary`（`port`/`bind`）— [SPEC-M2](./M2_SYNTAX_CST_FMT.md) |
| **正交意图槽位完备基** | **6** | 本体、因果、法则、量纲、边界/时间、未知洞 — [ADR-064](../adr/ADR-064_SHANNON_INTENT_SLOTS_AND_20_PROOF_GOALS.md) |
| **冻结全局关键字（一词一义）** | **14** | `always`, `keep`, `never`, `when`, `else`, `check`, `match`, `for`（仅有界）, `port`, `bind`, `unit`, `decide`, `true`, `false` — [SPEC-M1](./M1_LEXER_PHYSICAL.md) |
| **上下文与循环控制词** | **3 + 2** | 上下文：`by`, `within`, `round`；仅限 `for` 体内：`break`, `continue`（类型 `Never` $\bot$） |
| **块定界与严格 LL(1) 外层产生式** | **唯一 `{ ... }` / $\le 44$ 条** | 砍掉双模式 `:` 缩进块；圆括号具名构造 `Vault(k: v)` 与方括号映射 `[:]` 严格 LL(1) 正交 — [grammar_44.ebnf](./ref/grammar_44.ebnf) |
| **纯值方法与唯一状态跃迁公理** | **0 可变方法 / 唯一 `<-`** | 一切 `a.f(b)` 100% 纯值无副作用；状态变更唯一使用 `<-`/`+=`/`-=`，经 MVS-2A + Perceus 就地复用实现零拷贝原地更新 — [ADR-063](../adr/ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md) |
| **Pratt 表达式优先级** | **14 级** | 含 ANF 单次求值链式不等式、`O(N)` 零 Turbofish `<T>`、单实参至多 1 个 `_` 占位、永久封禁尾随闭包与 `?.` |
| **表层 `@` / 宏 / `unsafe` / 手写位宽** | **0** | 词法与前端硬拦截；位宽由 `always`/`keep` 经 `Karr ⊗ Octagon ⊗ Interval` 自动合成 `u8..i128` |
| **5 大有界半格** | **5** | 分区格（$Z_A < Z_B < Z_C$）、可见性格、证据格（`Draft < Guarded < Dst < Proven`）、4 态恢复格、安全乘积格（$\mathcal{C} \times \mathcal{I}$） |
| **Zone A 静态栈红线** | **$\le 16\text{ KiB}$ / 32 帧** | `#[repr(C, align(64))]` 按对齐降序零内部填充、热路径零堆分配 |
| **统一诊断域与独立 Wall 2 TCB** | **8 前缀 / 75+ 码 / 独立 `.rs` 复验** | [diagnostics_catalog.json](./ref/diagnostics_catalog.json)；独立 Wall 2 内核直接核验最终 Rust-0 `.rs` 源码 |
| **基准参考四件套（受 BLAKE3 锁）** | **4 份** | `grammar_44.ebnf`、`stdlib_30.sig`、`wire_formats.schema.json`、`diagnostics_catalog.json` |

## 知识图谱关联边（Knowledge Graph Edges）
- `[refines]` $\to$ [SPEC-M1 词法物理层](./M1_LEXER_PHYSICAL.md)
- `[refines]` $\to$ [SPEC-M2 句法与 CST 层](./M2_SYNTAX_CST_FMT.md)
- `[refines]` $\to$ [SPEC-M3 名称与模块层](./M3_SCOPE_MODULE_EDITION.md)
- `[refines]` $\to$ [SPEC-M4 静态语义与证明层](./M4_SEMANTICS_TYPES_PROOFS.md)
- `[refines]` $\to$ [SPEC-M5 工具链与投影层](./M5_TOOLCHAIN_CLI_LSP_PARETO.md)
- `[depends_on]` $\to$ [ADR 决策索引](../adr/README.md)
- `[supersedes]` $\to$ [ADR 不可变谱系总表](../adr/ADR_LINEAGE_MASTER_001_TO_065.md)（历史归档 `docs/archive/00_ARCHIVE_INDEX.md` 已物理隔离）
