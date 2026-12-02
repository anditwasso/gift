> **语言**: [English](../../../../adr/ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md) | **简体中文**

---
id: ADR-075
title: "三区可弹出 Rust-0 单一发射主干、TargetProfile / EntrypointDescriptor 契约与 SEME-Result 语义外提"
status: accepted
date: 2026-11-29
generation: "Gen 6"
spec_domain: "Rust0-Codegen/Three-Zone-Workspace/Semantic-Outlining"
supersedes: []
superseded_by: []
depends_on:
  - ADR-065
  - ADR-072
  - ADR-073
  - ADR-074
---

# ADR-075：三区可弹出 Rust-0 单一发射主干、TargetProfile / EntrypointDescriptor 契约与 SEME-Result 语义外提

- **状态**：`已采纳（Accepted）`
- **日期**：2026-11-29
- **裁决范围**：[`docs/spec/M4_SEMANTICS_TYPES_PROOFS.md`](../archive/README.md#v01-corpus-disposition)、[`docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md`](../archive/README.md#v01-corpus-disposition)、[`docs/spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](../archive/README.md#v01-corpus-disposition)、[`docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md`](../archive/README.md#v01-corpus-disposition)、[`docs/architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../archive/README.md#v01-corpus-disposition)、[`docs/architecture/LIFETIME_SPEED_PARETO_AND_EJECTABLE_RUST.md`](../archive/README.md#v01-corpus-disposition)、[Rust-0 代码生成标准](../architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md)
- **前序承接关系**：直接承接 [`ADR-065`](ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md)（Zone A/B/C 三区边界）、[`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)（P-1 零重载 22 关键字与单主干架构）、[`ADR-073`](ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)（`EB-2` 三区边界与词典序帕累托约束）、[`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)（人/AI/LSP 三方帕累托与生态迁移边界）

## 1. 背景与问题

在将已通过 Wall 2 形式化核验的 Gift 程序降级（Lower）为可直接由 `rustc --edition 2024` 独立编译的 Rust-0 产物时，既有代码生成管线面临三项亟待固化的结构性工程问题：

1. **发射主干分叉与三区耦合漂移风险**：单文件 `SingleCrate` 发射路径与三区六边形工作区（`ThreeZoneHexagonalWorkspace`）若缺乏统一的**单一发射主干（Single Emission Spine）**及强类型 `TargetProfile` / `EntrypointDescriptor` 契约，极易在 `Zone A`（纯领域核）与 `Zone B/C`（工作流/宿主效应）之间出现重复降级逻辑、隐式依赖渗透或目标配置漂移；
2. **大型函数与状态机变迁臂的代码膨胀与不可读性**：长流程业务逻辑或复杂 `design` 状态机在直接内联展开后，会生成数百行的单一 Rust-0 函数体，不仅破坏人类审查与 AI 增量推理的局部性，还会导致局部寄存器/栈槽压力膨胀；
3. **朴素行号切片（LOC-based Splitting）的语义破坏性**：任意行数切分可能割裂控制流支配边界、改变共享可变状态的借用方式，并破坏目标栈预算及双向源码追溯。

为此，本裁决正式锁定 **Single Emission Spine + 3-Zone Rust-0 工作区架构**、**`TargetProfile` / `EntrypointDescriptor` 契约**，以及基于 **SEME-Result CFG 支配树割集（Dominator-Tree Cutset）的自动语义外提与确定性机械命名规范**。

## 2. 裁决方案

### 2.1 单一发射主干（Single Emission Spine）与三区可弹出工作区（3-Zone Workspace）

1. **单一发射主干**：全部 Rust-0 代码生成路径 **MUST** 收敛于 Stage 6A 单一主干，禁止维护语义分叉的并行发射器。主干依据模块依赖图（`O(V + E)` Tarjan SCC 凝聚无环 DAG）确定性路由为 `SingleCrate`（纯 Zone A）或 `ThreeZoneHexagonalWorkspace`（三区工作区）。
2. **严格无环三区隔离（`Zone C -> Zone B -> Zone A`）**：可弹出 Rust 2024 工作区 **MUST** 物理隔离为以下三区，且由静态验证门禁保证零逆向依赖与 100% `#![forbid(unsafe_code)]`：
   - **Zone A（`core_domain`）**：纯 `#![no_std]` + `#![forbid(unsafe_code)]` 领域内核，**MUST** 保持严格零外部 Cargo 依赖（0 第三方 crate），仅包含 `types`、`error`、`state`、`logic` 模块及确定性不变量集成测试；
   - **Zone B（`app_workflow`）**：端口特质（Port Traits）与应用编排工作流，**MUST** 仅依赖 `core_domain`，禁止直接依赖 Zone C 具体适配器或宿主 IO crate；
   - **Zone C（`host_runtime`）**：唯一装配根与效应宿主适配器，依赖 `core_domain`、`app_workflow` 及严格依据 `active_effects` 裁剪的最小轮子集（零多余外部依赖，零对 Gift 编译器内部 crate 的厂商锁定）。

### 2.2 `TargetProfile` 与 `EntrypointDescriptor` 契约

1. **`TargetProfile` 强类型目标画像**：发射主干 **MUST** 显式受单一 `TargetProfile`（`Server` / `Wasm` / `Embedded` / `Dst`）约束：
   - `Embedded`（`#![no_std]`）与 `Wasm` 受目标派生栈预算 `max_step_stack_bytes <= target.thread_stack_bytes / 4`（配置源 `gift.toml [limits.core_m0]`）刚性约束；
   - `Dst`（确定性仿真测试）自动将全部 Zone C 宿主端口切换为确定性内存/种子仿真适配器，消除非确定性时钟与 OS IO。
2. **`EntrypointDescriptor` 显式入口描述符**：工作区单一装配根的入口绑定 **MUST** 由 `EntrypointDescriptor` 显式声明（承载入口模块、入口函数/`design` 引擎、绑定 `TargetProfile`、激活 `port` 能力集与目标栈/燃料预算），严格遵守 `HIR-09`（禁止在缺失显式架构声明时静默猜测宏观入口）。

### 2.3 SEME-Result CFG / 支配树割集语义外提（Semantic Outlining）

自动语义外提器实现于 [`rust0_semantic_outliner.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/rust0/rust0_semantic_outliner.rs)（状态封装于 `OutlinePassCtx<'a>`，全部辅助函数参数严格 `<= 4`），**MUST** 满足以下数学与工程约束：

1. **SEME-Result 割集合法性判据**：对过程内控制流图（CFG）计算精确前向支配集 `dom` 与后向后支配集 `pdom`。候选区域 $C$ 锚定于 `(entry, merge)` 为合法 SEME-Result 割集，当且仅当：
   - **单入口不变量（Single Entry）**：`entry` 支配全部 $u \in C$，且 $C \setminus \{\text{entry}\}$ 不存在来自 $C$ 外部的前驱边；
   - **Result 出口一致性（Uniform Result-Exit）**：$C$ 对外部的正常控制流出口至多收敛于唯一合并节点 `merge`（且在无早退分支时 `merge` 严格后支配 `entry`），其余外向边仅允许为结构化 `FallibleExit` 早退/守卫失败边。
2. **目标成本策略**：先证明候选区域的控制流、所有权、效果顺序和异常出口保持，再根据目标的调用开销、参数及返回值布局和实测收益选择候选。语句权重、入口参数数、活出值数与名称显示长度属于成本及可读性参数。资源上限按目标合同核验。
3. **无锁无克隆借用优先 ABI（`ParamPassMode` & `ReturnAbi`）**：
   - 入口参数传递严格依据活跃性与读写分析分为四态：`ParamPassMode::{ByValueCopy, BySharedRef, ByMutRef, ByValueMove}`；
   - 严格 **禁止** 生成 `RefCell`、**禁止** `unsafe`、**禁止** 隐式 `.clone()`（末次使用且非 `Copy` 的只读绑定直接触发 `ByValueMove`，持久只读绑定使用 `&T` `BySharedRef`，原地更新使用 `&mut T` `ByMutRef`）；
   - 返回 ABI 确定性分类为 `ReturnAbi::{Unit, SingleValue, Tuple, Fallible}`。

### 2.4 六级优先语义角色（`OutlineRole`）与确定性机械命名

当多个互不相交的 SEME-Result 割集竞争时，按严格优先级 `1..=6` 贪心无重叠选取，并使用下表唯一确定性模板生成纯 ASCII `snake_case` 函数名：

| 优先级 | `OutlineRole` 变体 | 精确命名模板 | 语义归属 |
| :---: | :--- | :--- | :--- |
| `1` | `DesignTransitionArm` | `apply_{design}_{cmd}` | `design` 状态机指令变迁臂 |
| `2` | `InvariantCheck` | `verify_{type_name}_invariants` | 实体/记录不变式核验块 |
| `3` | `GuardBlock` | `validate_{parent}_guards` | 前置条件与早退守卫块 |
| `4` | `MatchDispatch` | `dispatch_{parent}_{scrutinee}` | 穷尽 `match` 分发核 |
| `5` | `BoundedLoopKernel` | `compute_{parent}_{loop_var}_step` | 有界 `for` 循环计算核 |
| `6` | `PurePhase` | `{parent}_phase_{label}` | 顺序纯阶段计算块 |

命名规范化还 **MUST** 强制执行以下三条守卫：
1. **Rust 2024 关键字守卫**：命中全部 53 个 Rust 2024 严格/保留/弱关键字（显式包含 `gen`）时，确定性追加 `_fn` 后缀（同时保证总字节数 `<= 48`）；
2. **唯一零噪音原则（Zero-Noise）**：若归一化后的主干名在作用域 `used_idents: BTreeSet<String>` 中唯一，**MUST** 直接使用纯净语义名，严禁附加任何随机或哈希后缀；
3. **确定性 FNV-1a-64 碰撞消解**：仅当发生命名碰撞时，截取前 `<= 43` 字节主干并基于语义键计算 FNV-1a-64 折叠 4 位十六进制后缀 `_<hex4>`，配合确定性线性探测（`wrapping_add(probe)`）直至 `used_idents` 无冲突（全过程仅使用 `BTreeMap`/`BTreeSet`，零 `HashMap`/`HashSet`）。

### 2.5 单层外提与目标派生栈预算

语义外提 **MUST** 保持严格单层扁平（Flat Single-Level）：
- 原函数 `depth == 0`，被外提的辅助函数标记为 `nesting_depth == 1`；
- 外提器 **MUST NOT** 对已外提的辅助函数（`already_outlined == true`）执行二次嵌套外提（触发 `ERR_OUTLINE_REENTRY_FORBIDDEN` 确定性拒绝）；
- 一次外提至多在单个被替换区域增加一层调用。跨函数调用链可经过多个各自外提的区域，因此整个调用图的深度可增加多层。对最终调用图按目标重新累计栈字节，并用 [`stack_bound.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/analysis/security/stack_bound.rs) 的目标派生预算 `<= target.thread_stack_bytes / 4` 验证。资源无法证明时，该外提方案没有发布资格。AST 模型结果和机器栈结果分别保存证据。

### 2.6 `GFTSPAN2` 双向源码追溯与局部变量重映射

外提保留原始来源、变换后的符号和局部变量到参数及返回槽的结构化关联。最终发射器记录准确的生成字节范围。可持久化的跨度表须按 [线协议规范](../archive/README.md#v01-corpus-disposition) 编码为 GFTSPAN2 并绑定对应产物。早期注释仅记录调试信息。只有编码器、独立解码器和实际 DAP/LSP 消费者对同一产物完成往返，才可以验收端到端追溯。

## 3. 被否决方案与反例

1. **按任意行数上限（如 `> 40 LOC`）机械切分函数**：
   - **否决依据**：与 [`docs/DOMAIN_OWNERSHIP.toml`](../archive/README.md#v01-corpus-disposition) `[code_layout].forbid_loc_based_splitting = true` 及 Parnas 变更轴原则相悖；在 Gift 中已证反例为：跨循环内部早退边机械截断会导致局部可变借用生命期逃逸，迫使代码生成器退化为 `Rc<RefCell<_>>` 或 `.clone()`，同时生成 `helper_1`、`helper_2` 等破坏 AI/人类可读性的无意义符号。
2. **多级递归嵌套外提（Multi-Level Outlining）**：
   - **否决依据**：多级外提使栈帧深度增量不可预测（`+k` 随代码结构增长），在 `Embedded`（64 KiB 线程栈 -> 16 KiB `core_m0` 步预算）等受限目标上可能突破 `thread_stack_bytes / 4` 硬边界，且增加冷热指令跳转惩罚。
3. **无条件在所有外提函数名后追加哈希后缀**：
   - **否决依据**：无碰撞时追加 `_a3f1` 属于典型的信息熵噪音，直接劣化 [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 锁定的人类审查可读性与 LSP 联想友好度；仅在确定性碰撞时启用 FNV-1a-64 `_<hex4>` 线性探测方可兼顾唯一性与零噪音。

## 4. 权衡、影响与边界

- **设计目标**：两种拓扑消费同一发射计划。通过合法区域识别、所有权验证和目标资源验收外提函数。生成代码使用可读的语义名称，来源关联经 GFTSPAN2 传递。实现状态由 [开放缺口台账](../../OPEN_GAPS.md) 记录。
- **结构性代价**：编译器 Stage 6A 需维护过程内 CFG 支配/后支配分析及 `OutlineSpanRecord` / `LocalRemapEntry` 索引状态；对参数超过 `6` 个或活出变量超过 `4` 个的极端高耦合代码块，外提器选择诚实跳过而非强行打包状态结构体，保留原有内联形态。
- **诚实边界**：本裁决定义的 SEME-Result 外提工作于经过前期类型、借用与 Wall 2 核验的 IR 之上，不替代前端 MVS-2A 所有权检查；跨 Zone C FFI 的不安全边界与未闭环项仍严格受 [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) 与 [`OPEN_GAPS.md`](../../OPEN_GAPS.md) 约束。

## 5. 知识图谱关联边

- **前序承接**：[`ADR-065`](ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md) · [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) · [`ADR-073`](ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) · [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)
- **约束规范**：[`docs/spec/M4_SEMANTICS_TYPES_PROOFS.md`](../archive/README.md#v01-corpus-disposition) · [`docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md`](../archive/README.md#v01-corpus-disposition) · [`docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md`](../archive/README.md#v01-corpus-disposition) · [`docs/architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../archive/README.md#v01-corpus-disposition) · [`docs/architecture/LIFETIME_SPEED_PARETO_AND_EJECTABLE_RUST.md`](../archive/README.md#v01-corpus-disposition)
- **实现锚点**：[`crates/gift-v1-frontend/src/codegen/rust0/rust0_semantic_outliner.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/rust0/rust0_semantic_outliner.rs) · [`crates/gift-v1-frontend/src/codegen/rust0/rust0_workspace_emitter.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/rust0/rust0_workspace_emitter.rs) · [`crates/gift-v1-frontend/src/analysis/security/stack_bound.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/analysis/security/stack_bound.rs)
## 6. MECE Reconciliation Note (Current Clean Spec v1.0 Authority)

This historical decision record is preserved verbatim above for provenance. Under the current Gift Core v1.0 normative specifications, the following boundaries reconcile and supersede legacy v0.1 clauses:

- **Physical Zone C Bifurcation (`ZoneC-Safe` vs. `ZoneC-UnsafeFFI`)**: The uniform `#![forbid(unsafe_code)]` Zone C clause in §2.1 is refined into two disjoint crate tiers governed by [`spec/rust2024_zone_abc_matrix.json`](../../../../../spec/rust2024_zone_abc_matrix.json) (12 categories, 107 normative rules), [`docs/reference/RUST_2024_ZONE_PARTITION.md`](../reference/RUST_2024_ZONE_PARTITION.md), and [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) (§4):
  - **`ZoneC-Safe` (`host_runtime`)**: Unconditionally enforces `#![forbid(unsafe_code)]` for CLI, configuration, capability gating, `Untrusted<T>` ingress sanitization, `Secret<T>` zeroization, port implementations, and panic-containment coordination.
  - **`ZoneC-UnsafeFFI` (`host_ffi_quarantine`)**: Emitted only when FFI, inline assembly, GPU, or `PtrInt` effects are declared; enforces `#![deny(unsafe_code)]`, `#![forbid(unsafe_op_in_unsafe_fn)]`, `#![forbid(undocumented_unsafe_blocks)]`, per-block `// SAFETY:` proofs, `Untrusted<T>` output wrapping, and `MXCSR`/`FPCR` save/restore.
- **Panic-Firewall Mode Exclusivity**: Ejected workspaces MUST select either `InProcessUnwindFirewall` (`panic = "unwind"`, `catch_unwind` confined solely to `run_panic_firewall`) or `OutOfProcessSandbox` (`panic = "abort"`, zero `catch_unwind`, `Wasm-Det`/RLBox or OS-process isolation).
- **Direct-IR Primary Spine**: Under [`spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`](../../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md), three-zone Rust-0 emission serves as the optional zero-lock-in ejection and FFI bindgen lane alongside the primary zero-`rustc` Direct-IR backends.
