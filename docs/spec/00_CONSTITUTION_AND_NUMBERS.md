---
spec_id: SPEC-CONST-00
title: Gift 语言宪法与冻结数值总账
version: v2.4 Final
status: frozen
canonical_owner: docs/spec/00_CONSTITUTION_AND_NUMBERS.md
---

# Gift 语言宪法与冻结数值总账（SPEC-CONST-00）

本文档为 Gift 语言的唯一宪政级规范文件，确立工程元原则、M0 封闭控制边界、4 跳 × 4 公理证明总纲索引及 v2.4 Final 冻结主数值总账。除机器可读清单（如根目录 [`Cargo.toml`](../../Cargo.toml)、形式化 EBNF 及 Lake 工程配置）外，本文档在所有文档规范中具有最高裁决优先级；其余规范文档不得复写本总账数值，而应当通过相对链接引用本文档。

## 1. 工程元原则与核心封闭边界

### 1.1 认知权与规范权分离

- **编译核零外部推理依赖**：大语言模型（LLM）与各类启发式认知代理仅作为编译器外部的用户或源码生成方运行，不得进入确定性编译热路径、类型推导、语义规约或可信计算基（TCB）。
- **确定性规范主权**：语言的合法性、等价性与安全性质的最终裁决权唯一归属于形式化语法、确定性静态分析与验证内核，以及经显式门控审查的人类工程主权。

### 1.2 单一用户表面（`SPEC-M1..M3`）

- **后端吸收复杂度**：语法设计坚持最小不可约原语集合，将表达力、推理负担与优化复杂度下沉至编译器与求解器后端，禁止通过堆砌语法糖或引入平行方言来迎合外部模型的统计先验。
- **表面唯一性**：任何外部生态桥接、运行时适配或底层目标代码生成均不得污染用户层语法，亦不得绕过 `SPEC-M1..M3` 形成第二套用户规范。

### 1.3 M0 五项不可约控制原语与封闭控制脊柱

M0 抽象机在架构上遵循“控制结构封闭、领域内容开放”的边界公理：内核仅对五项不可约控制原语实施封闭约束，所有具体业务语义、数据结构与外部协议均保持在内核之外。

1. **状态与不变式（State & Invariant）**：以离散、有限可判定的状态空间及其全局不变式约束作为演化的唯一事实载体。
2. **迁移与效应边界（Transition & Effect Boundary）**：所有状态演化必须通过显式声明的迁移与代数效应边界发生，禁止隐式副作用穿透纯计算内核。
3. **冲突保留与归责（Conflict Preservation & Blame）**：采用 Belnap–Dunn 四值双格语义保留矛盾信息而非静默覆盖，并结合最小不可满足子集（MUS）与最小修正子集（MCS）提供可追溯的确定性归责。
4. **因果依赖与传递失效（Causal Dependency & Transitive Invalidation）**：通过正负依赖闭包与单调墓碑维护增量推导的因果一致性，确保上游变更触发完备的传递失效。
5. **诚实停机与主权升级（Honest Halting & Sovereignty Escalation）**：面对不可判定性、欠约束输入或求解资源耗尽时，系统必须以未决空洞（`UnresolvedHole`）、资源上限（`ResourceLimit`）及五态封闭裁决（`Verdict`）诚实停机，并将决策权显式升级至外部主权方。

### 1.4 复用优先与双墙验证体系

- **复用优先（Wheel-First Anti-NIH）**：优先评估并复用成熟、经过充分检验的基础组件（`syn`、`salsa`、`z3`/`cvc5`、`petgraph`、`clap`、`rowan`），所有外部库调用与 FFI 封装于 `Port` 与 Zone C 边界之内。
- **双墙验证与严格证据格**：Wall 1（非可信前端与求解层）与 Wall 2（独立最小 TCB 内核校验层，见 [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](./RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)）物理隔离；系统强制执行 `Proven > Dst > Trust` 严格偏序证据等级，严禁以低等级证据替代形式化证明结论。
- **零停机演进与干净退役**：通过显式线缆标签、单调墓碑与双向模式透镜支持无停机演化；历史组件在全部有效不变量被吸收且确认零活跃消费者后予以物理退役（如 [`ADR-070`](../adr/ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md)）。

## 2. 4 跳 × 4 公理封闭证明总纲（索引）

Gift 的端到端形式化完备性采用“4 跳编译流水线 × 4 项核心公理”的二维正交结构进行组织，构成 16 格核心封闭证明矩阵，并结合 4 项跨层边界证明义务，共同组成 `G-01` 至 `G-20` 共 20 项证明目标，底层由 `T-01` 至 `T-30` 共 30 项形式化理论支撑。

- **单一规范真源声明**：本文档仅保留上述总纲级索引，不重复列举 16 格矩阵明细或 `G-01`..`G-20` 逐项定理状态。完整的 16 格封闭矩阵、`G-01`..`G-20` 证明目标台账与 `T-01`..`T-30` 理论索引唯一归属并维护于 [`PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)。

## 3. 冻结主数值总账（Frozen Numbers Ledger · v2.4 Final）

| 编号 | 冻结指标 | 冻结数值 | 范围与规范真源说明 |
| :--- | :--- | :--- | :--- |
| N-01 | 不可约语言原语（Irreducible Primitives） | `3` | 语言内核最小正交原语集合，构成 Wall 2 极小语义基 |
| N-02 | 关键字预算（Keywords） | `14 + 3 + 2` | `14` 个全局保留关键字 + `3` 个上下文关键字 + `2` 个循环关键字 |
| N-03 | LL(1) 文法产生式上限 | `<= 44` | 确定性单前瞻无回溯上下文无关文法产生式总数上限 |
| N-04 | `@` 词法记号数量 | `0` | 物理词法层完全移除 `@` 属性前缀记号，实行零 `@` 语法表面 |
| N-05 | Pratt 运算符优先级层级 | `14` | 表达式解析器冻结的 Pratt 绑定力层级总数 |
| N-06 | 封闭证明矩阵与证明目标 | `16` 格 / `20` 项 | 4 跳 × 4 公理核心封闭矩阵，对应 `G-01`..`G-20`（详见 [`PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)） |
| N-07 | 支撑形式化理论数量 | `30` | `T-01`..`T-30` 完整形式化理论族（详见 [`PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)） |
| N-08 | 标准库模块数量 | `30` | `std.*` 命名空间下冻结的标准库模块总数 |
| N-09 | Wasm 客户端体积预算 | `< 16 KiB` | 面向客户端边界的 Wasm 产物硬性体积预算（详见 [`M6_UI_CLIENT_BOUNDARY_PASS5.md`](./M6_UI_CLIENT_BOUNDARY_PASS5.md)） |
| N-10 | 活跃 Rust 2024 Crates 数量 | `11` | 当前活跃工作区 crate 总数，以根目录 [`Cargo.toml`](../../Cargo.toml) 为唯一机器可读真源 |
| N-11 | Lean 4.36.0 形式化验证模块数 | `57` | `proofs/lean4/` 下纳入 Lake 工程统一校验的 Lean 4.36.0 证明模块总数 |

## 知识图谱关联边

- `[refines]` $\to$ [`PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)
- `[refines]` $\to$ [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](./RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)
- `[refines]` $\to$ [`M1_LEXER_PHYSICAL.md`](./M1_LEXER_PHYSICAL.md)
- `[refines]` $\to$ [`M6_UI_CLIENT_BOUNDARY_PASS5.md`](./M6_UI_CLIENT_BOUNDARY_PASS5.md)
- `[realizes]` $\to$ [`ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md`](../adr/ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md)
- `[realizes]` $\to$ [`ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md`](../adr/ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md)
