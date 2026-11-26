---
spec_id: SPEC-CONST-00
title: Gift 语言宪法与冻结数值总账
version: v3.0 (ADR-071 Unified)
status: frozen
canonical_owner: docs/spec/00_CONSTITUTION_AND_NUMBERS.md
---

# Gift 语言宪法与冻结数值总账（SPEC-CONST-00）

本文档为 Gift 语言的唯一宪政级规范文件，确立工程元原则、M0 封闭控制边界、`ADR-071` 六构造正交语言核心、四级证据格交汇律、4 跳 × 4 公理证明总纲索引及冻结主数值总账。除机器可读清单（如根目录 [`Cargo.toml`](../../Cargo.toml)、[`tokens.json`](./ref/tokens.json)、[`stdlib.sig`](./ref/stdlib.sig)、[`grammar.ebnf`](./ref/grammar.ebnf) 及 Lake 工程配置）外，本文档在所有文档规范中具有最高裁决优先级；其余规范文档不得复写本总账数值，而应当通过相对链接引用本文档。

## 1. 工程元原则与核心封闭边界

### 1.1 认知权与规范权分离

- **编译核零外部推理依赖**：大语言模型（LLM）与各类启发式认知代理仅作为编译器外部的用户或源码生成方运行，不得进入确定性编译热路径、类型推导、语义规约或可信计算基（TCB）。
- **确定性规范主权**：语言的合法性、等价性与安全性质的最终裁决权唯一归属于形式化语法、确定性静态分析与验证内核，以及经显式门控审查的人类工程主权。

### 1.2 `ADR-071` 六构造正交核心与单一用户表面

- **六构造正交核**：根据 `ADR-071` 统一设计契约，Gift 取消历史上人为设定的原语数、关键字数与产生式数表面配额，确立由六项正交顶层构造组成的单一语言核心：
  1. **`type`**：代数数据类型（和类型 `|`、积类型记录与名义新类型）。
  2. **`entity`**：携带状态字段、`always`/`keep` 不变式与原子状态跃迁的状态实体。
  3. **`fn`**：纯函数与显式效应标注函数。
  4. **`port`**：外部能力与 Zone C FFI 隔离边界。
  5. **`unit`**：编译期可消去的物理量纲（$\mathbb{Z}^k$）与 ISO-4217 货币单位。
  6. **`use`**：显式词法作用域模块引入。
- **词法与数值正交律**：标识符限定为纯 ASCII（`UpperIdent`、`LowerIdent` 以及用于模块私有的前导下划线 `_UpperIdent`、`_LowerIdent`）；Zone A/B 严格禁绝原始二进制浮点字面量，统一使用精确十进制 `DecLit`、`SciLit` 及进制整数（`HexLit`、`BinLit`、`OctLit`），时长字面量 `DurationLit` 固定采用 `ns|us|ms|s|min|h`（以 `min` 规避与 SI 米制 `m` 的冲突）；词法层物理移除 `;` 与 `@` 记号，采用唯一 `{ ... }` 块定界与纯值方法配唯一 `<-`/`+=`/`-=` 状态跃迁。
- **后端吸收复杂度**：语法设计坚持结构正交与可判定性，将类型推导、Perceus 原地复用与形式化证明负担下沉至编译器与求解器后端，禁止引入平行方言或绕过 `SPEC-M1..M3` 形成第二套用户规范。

### 1.3 M0 五项不可约控制原语与封闭控制脊柱

M0 抽象机在架构上遵循“控制结构封闭、领域内容开放”的边界公理：内核仅对五项不可约控制原语实施封闭约束，所有具体业务语义、数据结构与外部协议均保持在内核之外。

1. **状态与不变式（State & Invariant）**：以离散、有限可判定的状态空间及其全局不变式约束（`always`、`keep`）作为演化的唯一事实载体。
2. **迁移与效应边界（Transition & Effect Boundary）**：所有状态演化必须通过显式声明的迁移与 `port` 代数效应边界发生，禁止隐式副作用穿透纯计算内核。
3. **冲突保留与归责（Conflict Preservation & Blame）**：采用 Belnap–Dunn 四值双格语义保留矛盾信息而非静默覆盖，并结合最小不可满足子集（MUS）与最小修正子集（MCS）提供可追溯的确定性归责。
4. **因果依赖与传递失效（Causal Dependency & Transitive Invalidation）**：通过正负依赖闭包与单调墓碑维护增量推导的因果一致性，确保上游变更触发完备的传递失效。
5. **诚实停机与主权升级（Honest Halting & Sovereignty Escalation）**：面对不可判定性、欠约束输入或求解资源耗尽时，系统必须以未决空洞（`decide` / `UnresolvedHole`）、资源上限（`ResourceLimit`）及统一四态结果格 `Outcome<T, E>`（`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`）诚实停机，并将决策权显式升级至外部主权方。

### 1.4 复用优先、双墙验证与统一四级证据格

- **复用优先（Wheel-First Anti-NIH）**：优先评估并复用成熟、经过检验的基础组件（`syn`、`salsa`、`z3`/`cvc5`、`petgraph`、`clap`、`rowan`），所有外部库调用与 FFI 封装于 `port` 与 Zone C 边界之内。
- **双墙验证体系**：Wall 1（非可信前端与求解层）与 Wall 2（独立最小 TCB 内核校验层，见 [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](./RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)）物理隔离。
- **统一四级证据格与交运算（Meet, $\sqcap$）**：全系统唯一采用四级偏序证据格：

  $$\texttt{Draft} \sqsubseteq \texttt{Guarded} \sqsubseteq \texttt{Dst} \sqsubseteq \texttt{Proven}$$

  任意模块、函数或组合验证单元的有效证据等级由其自身证据与调用闭包内全部依赖证据通过**下确界（meet, $\sqcap$）**聚合确定：

  $$\text{Ev}(f) = \text{SelfEv}(f) \sqcap \bigsqcap_{g \in \text{callees}(f)} \text{Ev}(g)$$

  任何包含 `decide` 未决空洞、运行期守卫（`Guarded`）或确定性模拟测试（`Dst`）的调用链均单调降级至最弱依赖等级，静态禁绝证据洗白（`E-VER-PROOF-LAUNDERING`）。
- **零停机演进与干净退役**：通过显式线缆标签、单调墓碑与双向模式透镜支持无停机演化；历史组件在全部有效不变量被吸收且确认零活跃消费者后予以物理退役（如 [`ADR-070`](../adr/ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md)）。

## 2. 4 跳 × 4 公理封闭证明总纲（索引）

Gift 的端到端形式化完备性采用“4 跳编译流水线 × 4 项核心公理”的二维正交结构进行组织，构成 16 格核心封闭证明矩阵，并结合 4 项跨层边界证明义务，共同组成 `G-01` 至 `G-20` 共 20 项证明目标，底层由 `T-01` 至 `T-30` 共 30 项形式化理论支撑，并由 64 模块 Lean 4 形式化证明库（`Gift01`–`Gift64`）承载机械化校验。

- **单一规范真源声明**：本文档仅保留上述总纲级索引，不重复列举 16 格矩阵明细或 `G-01`..`G-20` 逐项定理状态。完整的 16 格封闭矩阵、`G-01`..`G-20` 证明目标台账与 `T-01`..`T-30` 理论索引唯一归属并维护于 [`PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)。
- **帕累托最优与 16 单元全链闭环锚点（`Gift59`–`Gift64`）**：在 `Gift01`–`Gift58` 基线之上，新增 6 模块帕累托最优与四跳全链形式化闭环：`Gift59_ParetoOptimalityFoundations`（多目标支配偏序与 Gift v3.0 支配 v2.4）、`Gift60_Hop1_SurfaceSyntaxParetoAndFullChain`（Hop 1 表层语法）、`Gift61_Hop2_StaticSemanticsParetoAndFullChain`（Hop 2 静态语义）、`Gift62_Hop3_LoweringDistributedParetoAndFullChain`（Hop 3 降级与分布式语义）、`Gift63_Hop4_MachineWall2ParetoAndFullChain`（Hop 4 机器执行与 Wall 2 内核）及 `Gift64_Grand16CellAndParetoMasterTheorem`（16 单元全链与帕累托前沿主定理 `grand_16cell_full_chain_and_pareto_master`）；逐模块映射细则见 [`ADR-071`](../adr/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md) §5，帕累托拐点与否决方案登记见 [`ADR-067`](../adr/ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md)。

## 3. 冻结主数值总账（Frozen Numbers Ledger · ADR-071 Unified）

| 编号 | 冻结指标 | 冻结数值 | 范围与规范真源说明 |
| :--- | :--- | :--- | :--- |
| N-01 | 正交语言顶层构造（Orthogonal Core Constructs） | `6` | `ADR-071` 冻结六项正交构造：`type`、`entity`、`fn`、`port`、`unit`、`use` |
| N-02 | 词法关键字总数（Frozen Keywords） | `28` | 唯一机器可读真源见 [`tokens.json`](./ref/tokens.json)（零上下文歧义、零 `;`、零 `@`） |
| N-03 | `@` 与 `;` 词法记号数量 | `0` | 物理词法层完全移除 `@` 属性前缀与 `;` 语句终结符，统一由无分号续行律裁决 |
| N-04 | 证据格层级（Evidence Lattice Tiers） | `4` | `Draft ⊑ Guarded ⊑ Dst ⊑ Proven`，跨依赖聚合唯一采用下确界交运算（$\sqcap$） |
| N-05 | 恢复结果格状态数（`Outcome<T, E>`） | `4` | `Ok ⊑ Fail ⊑ Cancel ⊑ Halt`（无 `Retryable`），真源见 [`stdlib.sig`](./ref/stdlib.sig) |
| N-06 | 封闭证明矩阵与证明目标 | `16` 格 / `20` 项 | 4 跳 × 4 公理核心封闭矩阵，对应 `G-01`..`G-20`（详见 [`PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)） |
| N-07 | 支撑形式化理论数量 | `30` | `T-01`..`T-30` 完整形式化理论族（详见 [`PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)） |
| N-08 | 标准库分层模块数量 | `7` 核心 + `23` 扩展 | v1.0 核心 7 模块（`std.core`..`std.time`）+ v1.1+/Zone-C 23 扩展模块，真源见 [`stdlib.sig`](./ref/stdlib.sig) |
| N-09 | Wasm 客户端体积预算 | `< 16 KiB` | 面向客户端边界的 Wasm 产物硬性体积预算（详见 [`M6_UI_CLIENT_BOUNDARY_PASS5.md`](./M6_UI_CLIENT_BOUNDARY_PASS5.md)） |
| N-10 | 活跃 Rust 2024 Crates 数量 | `11` | 当前活跃工作区 crate 总数，以根目录 [`Cargo.toml`](../../Cargo.toml) 为唯一机器可读真源 |
| N-11 | Lean 4 形式化证明模块数 | `64` | `Gift01`–`Gift64` 完整形式化证明库，纳入 [`proofs/lean4/Gift.lean`](../../proofs/lean4/Gift.lean) 与 `proofs/lean4/` Lake 工程统一校验（`0 sorry / 0 custom axiom` 门禁） |
| N-12 | 帕累托最优与 16 单元全链闭环锚点 | `Gift59`–`Gift64` | `Gift59_ParetoOptimalityFoundations` 至 `Gift64_Grand16CellAndParetoMasterTheorem`（主定理 `grand_16cell_full_chain_and_pareto_master`），映射见 [`ADR-071`](../adr/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md) §5 与 [`ADR-067`](../adr/ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md) |

## 知识图谱关联边

- `[refines]` $\to$ [`PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)
- `[refines]` $\to$ [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](./RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)
- `[refines]` $\to$ [`M1_LEXER_PHYSICAL.md`](./M1_LEXER_PHYSICAL.md)
- `[refines]` $\to$ [`M6_UI_CLIENT_BOUNDARY_PASS5.md`](./M6_UI_CLIENT_BOUNDARY_PASS5.md)
- `[refines]` $\to$ [`tokens.json`](./ref/tokens.json)
- `[refines]` $\to$ [`stdlib.sig`](./ref/stdlib.sig)
- `[refines]` $\to$ [`Gift.lean`](../../proofs/lean4/Gift.lean)
- `[realizes]` $\to$ [`ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md`](../adr/ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md)
- `[realizes]` $\to$ [`ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md`](../adr/ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md)
- `[realizes]` $\to$ [`ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md`](../adr/ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md)
- `[realizes]` $\to$ [`ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md`](../adr/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md)
