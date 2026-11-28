---
spec_id: SPEC-WORKFLOW-01
id: SPEC-WORKFLOW-01
title: Gift 四阶段闭环软件工程主循环规范
status: active
version: 0.1.0
canonical_owner: docs/spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md
cell: I2,I5->O1,O4/Closed-Loop-Workflow
discipline: Software-Engineering/Workflow
axis: Closed-Loop-Verification
owns_goals: []
covers_goals: []
---

# Gift 四阶段闭环软件工程主循环规范（SPEC-WORKFLOW-01）

- **规范标识**：`@spec(SPEC-CLOSED-LOOP-ENGINEERING-WORKFLOW)`
- **文档层级**：Layer 2（规范性工程工作流契约）
- **上位索引**：[`docs/README.md`](../README.md) · [`docs/spec/README.md`](./README.md) · [`00_CONSTITUTION_AND_NUMBERS.md`](./00_CONSTITUTION_AND_NUMBERS.md)

> **术语约定**：本文中的「必须（MUST）」「严禁（MUST NOT）」「应当（SHOULD）」「可以（MAY）」按 RFC 2119 规范性条款解释。

## 1. 范围、开环与闭环工程范式对照及主循环拓扑

本规范定义 Gift 面向生产软件生命周期的**四阶段闭环软件工程主循环（Four-Stage Closed-Loop Engineering Workflow）**，规定需求约束化、确定性证据闸门、三区人机协同实现以及运行态故障反馈回写的端到端规范性契约。本规范与 [`00_CONSTITUTION_AND_NUMBERS.md`](./00_CONSTITUTION_AND_NUMBERS.md) 中的四阶段编译器自举研发管线保持同构，并将闭环控制延伸至所有基于 Gift 构建的业务与系统工程。

### 1.1 传统开环工程流程与 Gift 四阶段闭环主循环对照

传统软件工程通常表现为**开环流水线（Open-Loop Pipeline）**：自然语言需求在设计评审后即与代码脱节，测试与代码审查仅能对有限路径做抽样检查，AI 编码助手缺乏形式化约束边界，生产故障往往通过临时热修（hotfix）与工单关闭，而未将故障根因回写为机器可执行的长期不变量。Gift 通过四阶段闭环主循环消除上述结构性断裂：

| 工程维度 | 传统开环软件工程流程 | Gift 四阶段闭环软件工程主循环 |
| :--- | :--- | :--- |
| **需求与约束表达** | 自然语言 PRD/Wiki，与代码静态脱节，变更后迅速过期 | **Stage 1**：`type`/`unit`/`port` + `always`/`keep`/`never` + `decide("...")` + `gift.toml` 资源/SLO 预算 + `RequirementId -> ConstraintId` 机读追踪（`giftc spec-trace`） |
| **合入与发布准入** | 人工 Code Review + 覆盖率阈值 + 非确定性集成测试 | **Stage 2**：静态类型/效应/MVS-2A + Wall 2（`GFC1` + `rust0_ast_verifier`）+ SMT + `gift-vm`/DST；以四级证据格 `Draft ⊑ Guarded ⊑ Dst ⊑ Proven` 作为唯一合入与发布闸门（`giftc evidence-gate`） |
| **实现与人机分工** | 人类与 AI 混写同一代码面，安全边界依赖约定与人工审计 | **Stage 3**：三区物理隔离（Zone A 自动降级零分配 Rust-0、Zone B 编排/事务、Zone C `HostPortAdapter` 防火墙）+ 6 个可执行仓内 Agent Skill + `decide` 空洞显式收敛 |
| **运行态故障与演进** | 日志排障、人工复现、临时热修，历史缺陷反复回归 | **Stage 4**：`GFTREC01` 确定性回放、`compare-repo` 影子分歧、契约漂移（Oracle Drift）、SLO 违例与自动回滚，经 `giftc feedback-ingest` 自动产出最小复现用例、候选约束补丁与 `decide("INCIDENT-...")` 洞，闭环回流 Stage 1 |
| **AI 信任边界** | 将 LLM 输出视为半可信代码，易发生静默语义漂移 | 严格遵循认知权与规范权分离：AI 处于编译器 TCB 之外，所有产出必须经 Stage 2 确定性核验与人类主权审批 |

### 1.2 四阶段闭环控制拓扑

```text
  +-----------------------------------------------------------------------------------+
  |                                                                                   |
  |   [Stage 1: Intent & Constraint Rules]                                            |
  |   type / unit / port + always / keep / never + decide("...")                      |
  |   + gift.toml 资源/SLO 预算 + giftc spec-trace (RequirementId -> ConstraintId)     |
  |                                        |                                          |
  |                                        v                                          |
  |   [Stage 2: Deterministic Guarantees & Evidence Gate]                             |
  |   Static Types/Effects/MVS-2A -> Wall 2 (GFC1 + rust0_ast_verifier)               |
  |   -> SMT Portfolio -> gift-vm / DST                                               |
  |   Gate: giftc evidence-gate (Draft ⊑ Guarded ⊑ Dst ⊑ Proven)                      |
  |         Zone A: Proven | Zone B: Dst | Zone C: Guarded                            |
  |                                        |                                          |
  |                                        v                                          |
  |   [Stage 3: Zone-Isolated & AI-Assisted Implementation]                           |
  |   Zone A: Zero-Alloc Rust-0 | Zone B: CPS/Tx | Zone C: HostPortAdapter            |
  |   + 6 In-Repo Agent Skills + decide("...") Convergence                            |
  |                                        |                                          |
  |                                        v                                          |
  |   [Stage 4: Runtime Feedback, Rollback & Constraint Patching]                     |
  |   GFTREC01 Replay + compare-repo Divergence + Oracle Drift + SLO Rollback         |
  |   -> giftc feedback-ingest:                                                       |
  |      (a) Minimal tests/ui or @dst reproducer                                      |
  |      (b) Candidate always/never constraint patch                                  |
  |      (c) Human-approval decide("INCIDENT-...") hole                               |
  |                                        |                                          |
  +----------------------------------------+------------------------------------------+
                     (闭环回写至 Stage 1，并强制重新通过 Stage 2 证据闸门)
```

任何跳过 Stage 2 证据闸门直接发布 Stage 3 产物，或在 Stage 4 发生故障后仅做运行期热修而不向 Stage 1 回写约束与回归用例的流程，均属于违规开环操作，**MUST** 被 CI 与发布门禁阻断。

## 2. Stage 1：意图与约束规则（Intent & Constraint Rules）

Stage 1 负责将业务需求、系统不变量、物理量纲与非功能性预算编码为编译器可解析、可追溯的机器契约，严格遵循 P-1 零重载 22 关键字词表与选择性控制公理（详见 [`00_CONSTITUTION_AND_NUMBERS.md`](./00_CONSTITUTION_AND_NUMBERS.md)）。

### 2.1 声明式意图原语与契约载体

1. **领域类型、量纲与外部边界（`type` / `unit` / `port`）**：
   - `type` **MUST** 独占积类型记录、和类型 ADT 与有状态领域实体定义；
   - `unit` **MUST** 严格限定编译期可消去的物理量纲（$\mathbb{Z}^k$）与 ISO-4217 货币单位，静态禁止跨量纲或跨币种隐式混算；
   - `port` **MUST** 显式声明一切外部 I/O、持久化、网络与跨语言调用边界，禁止副作用穿透纯计算内核。
2. **形式化状态不变量（`always` / `keep` / `never`）**：
   - 领域实体与状态跃迁 **MUST** 使用 `always`（全局状态不变式）、`keep`（跃迁前后守恒/单调约束）与 `never`（不可达状态或禁止行为）显式表达安全性质；
   - 凡涉及资金守恒、访问控制、状态机合法迁移或安全边界的核心需求，**MUST NOT** 仅以注释形式留存，必须提升为编译器可校验的约束子句。
3. **显式主权空洞（`decide("...")`）**：
   - 面对需求欠约束、歧义边界、尚未裁决的策略分支或外部提升器无法静态确证的逻辑片段，作者或代理 **MUST** 发射带唯一标识与原因说明的 `decide("<ID>: <reason>")` 类型化空洞，**MUST NOT** 静默省略边界条件或臆测业务规则；
   - 任何包含未闭合 `decide("...")` 空洞的模块自动处于 `Draft` 证据等级。
4. **`gift.toml` 资源与 SLO 预算声明**：
   - 工作区清单 `gift.toml` **MUST** 集中声明静态资源预算（如 Zone A 调用图栈深上限 `<= target.thread_stack_bytes / 4`，嵌入式 64 KiB 目标默认 `16 KiB`、有界集合容量上界、外部依赖与效应能力白名单）以及运行期 SLO 预算（尾延迟分位上限、错误率阈值、吞吐下界与回滚触发窗口）；
   - 资源与 SLO 预算 **MUST** 采用整数定点数或显式时长字面量表达，确保跨平台确定性解析。

### 2.2 `RequirementId -> ConstraintId` 双向追踪（`giftc spec-trace`）

依据 [`INFORMATION_REPRESENTATION_STANDARD.md`](./INFORMATION_REPRESENTATION_STANDARD.md)，需求条目与可执行约束之间必须建立确定性、可审计的双向映射：

1. **追踪图不变式**：每一项纳入基线的规范性需求 `RequirementId`（例如 `REQ-LEDGER-001`）**MUST** 经由 `giftc spec-trace` 映射至至少一个机读 `ConstraintId`，合法目标包括：
   - 语言级不变式约束（`CST-ALWAYS-*`、`CST-KEEP-*`、`CST-NEVER-*`）；
   - 清单级资源/SLO 预算项（`CST-BUDGET-*`、`CST-SLO-*`）；
   - 显式挂起的主权空洞（`DECIDE-REQ-*`）。
2. **门禁判定规则**：
   - 存在未映射至任何 `ConstraintId` 或 `decide` 空洞的活跃 `RequirementId`（孤儿需求）时，`giftc spec-trace` **MUST** 返回非零退出码；
   - 存在指向已删除需求的悬空 `ConstraintId` 时，`giftc spec-trace` **MUST** 报告追踪失效并阻断基线同步；
   - `giftc spec-trace` 输出的追踪矩阵与 JSON 报告 **MUST** 按有序键（`BTreeMap`）确定性序列化，零非确定性字段。

## 3. Stage 2：确定性保证与证据闸门（Deterministic Guarantees & Evidence Gate）

Stage 2 是 Gift 闭环主循环的唯一真值仲裁器。所有由人类或 AI 在 Stage 1 与 Stage 3 产出的源码、配置与补丁，**MUST** 经过四层确定性验证管线，并按统一四级证据格通过 `giftc evidence-gate` 裁决。

### 3.1 四层确定性验证管线

1. **静态类型、量纲、效应与 MVS-2A 核验**：
   - 前端依据 [`M4_SEMANTICS_TYPES_PROOFS.md`](./M4_SEMANTICS_TYPES_PROOFS.md) 执行确定性类型检查、量纲代数组合检查、代数效应闭包检查以及 MVS-2A 值语义所有权与借用推断，静态拦截空指针、量纲失配、未声明副作用与悬垂引用。
2. **Wall 2 独立极小 TCB 核验（`GFC1` + `rust0_ast_verifier`）**：
   - 依据 [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](./RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)，独立验证器 `crates/gift-verifier/` 直接校验前端产出的 `GFC1` 证明证书与生成的 Rust-0 `.rs` 文本，将前端、优化器与外部求解器移出可信计算基（TCB）；
   - `rust0_ast_verifier` **MUST** 静态拦截 `unsafe`、无界 `while`/`loop`、递归调用环、`HashMap`/`HashSet`、自定义宏、显式生命周期 `'a`、`dyn Trait`、裸下标索引及 `unwrap`/`expect`/`panic!`，并沿无环调用图验证最坏栈深严格满足目标派生栈界（未知外部类型失效封闭报 `E-W2-UNKNOWN-TYPE-SIZE`）。
3. **SMT 求解器组合核验（SMT Portfolio）**：
   - 对 `always`/`keep`/`never` 不变量、算术防溢出条件与循环秩终止证明，调用内置轻量可判定求解器及外部 SMT-LIB2 求解器（Z3/cvc5）执行验证；
   - 求解器给出的反例模型经双向 SourceMap 拉回为源码级反例诊断（可靠性锚定于 `Gift67`），求解超时或不可判定实例 **MUST** 诚实降级并报告 `ResourceLimit` / 未知结果，**MUST NOT** 静默放行。
4. **`gift-vm` 确定性执行与确定性仿真测试（DST / `@dst`）**：
   - 对含并发调度、网络分区、消息重排、时钟偏斜与节点崩溃的 Zone B 状态机，在 `gift-vm` 与确定性事件优先队列调度器中运行多随机种子故障注入仿真，并支持 `GFTREC01` 轨迹逐比特复现。

### 3.2 四级证据格与 `giftc evidence-gate` 强制准入矩阵

全系统唯一采用偏序证据格（详见 [`00_CONSTITUTION_AND_NUMBERS.md`](./00_CONSTITUTION_AND_NUMBERS.md) §1.4）：

$$\texttt{Draft} \sqsubseteq \texttt{Guarded} \sqsubseteq \texttt{Dst} \sqsubseteq \texttt{Proven}$$

任意编译单元、函数或服务的有效证据等级由自身证据与其静态/动态调用闭包内所有依赖证据的下确界（meet, $\sqcap$）确定：

$$\text{Ev}(f) = \text{SelfEv}(f) \sqcap \bigsqcap_{g \in \text{callees}(f)} \text{Ev}(g)$$

工具链、报告生成器与 CI 门禁 **MUST NOT** 将低等级证据伪升为高等级证据（违者静态触发 `E-VER-PROOF-LAUNDERING`）。`giftc evidence-gate` 作为合入受保护主干与生产发布的**唯一闸门**，按分区强制执行以下准入底线：

| 证据等级 | 语义定义与必要证据载体 | Zone A 准入裁决 | Zone B 准入裁决 | Zone C 准入裁决 |
| :--- | :--- | :--- | :--- | :--- |
| **`Draft`** | 含至少一个未闭合 `decide("...")` 空洞、未通过静态检查或仅完成草稿编写 | **拒绝（FAIL）** | **拒绝（FAIL）** | **拒绝（FAIL）** |
| **`Guarded`** | 通过静态类型/边界检查，且具备运行期边界守卫、`Untrusted<T>` 校验、`FfiErrorCode` / `catch_unwind` 防火墙与 TCB 登记 | **拒绝（FAIL）** | **拒绝（FAIL）** | **强制最低底线（PASS）** |
| **`Dst`** | 在 `Guarded` 之上，0 个未闭合 `decide()` 空洞，且通过确定性仿真测试（`@dst` / `gift-vm` 故障注入或双轨差分影子对拍） | **拒绝（FAIL）** | **强制最低底线（PASS）** | 允许（PASS，不降级） |
| **`Proven`** | 0 个未闭合 `decide()` 空洞，全部不变式经静态/SMT 证明放电，且独立通过 Wall 2（`GFC1` + `rust0_ast_verifier`）全量核验 | **强制最低底线（PASS）** | 允许（PASS） | 允许（PASS） |

1. **Zone A 强制 `Proven`**：所有归属 Zone A（`core_m0` 确定性纯核）的模块在合入与发布时 **MUST** 达到 `Proven`，且禁止直接调用证据等级低于 `Proven` 的函数（默认需求覆盖率门槛 `10000` bps / 100.00%）。
2. **Zone B 强制 `Dst`**：所有归属 Zone B（效应编排、持久 CPS 与事务协调）的模块 **MUST** 达到至少 `Dst`（默认需求覆盖率门槛 `8000` bps / 80.00%），其中被 Zone B 调用的 Zone A 纯核子模块仍须独立满足 `Proven`，且生产发布构建中 **MUST** 保持 0 个未闭合 `decide()` 空洞。
3. **Zone C 强制 `Guarded`**：所有归属 Zone C（外部 FFI、系统驱动与不透明生态适配器）的模块 **MUST** 达到至少 `Guarded`（默认需求覆盖率门槛 `5000` bps / 50.00%），并在 TCB 审计清单中显式登记信任边界；除非另有形式化证明支撑，**MUST NOT** 标注为 `Proven` 或 `Dst`。
4. **唯一闸门原则**：`giftc evidence-gate` 的确定性退出码与签名证据清单构成代码合入（Merge Gate）与版本发布（Release Gate）的唯一必要充分技术闸门；任何人工审批均 **MUST NOT** 绕过 Zone A/B/C 的最低证据格底线。

## 4. Stage 3：分区实现与人机协同（Zone-Isolated & AI-Assisted Implementation）

Stage 3 规定三区架构下的代码实现分工、仓内可执行 Agent Skill 的确定性协作协议，以及 `decide("...")` 空洞向可验证实现的收敛机制。

### 4.1 三区隔离实现模型

1. **Zone A（编译器自动降级零分配 Rust-0）**：
   - 人类与 AI 在 Zone A 中仅编写声明式领域意图（`type`/`unit`/`fn` 与 `always`/`keep`/`never`），**MUST NOT** 手写内存生命周期标注、显式堆分配或 `unsafe` 代码；
   - 编译器自动完成 MVS-2A 所有权推断、Perceus 原地复用、受检算术（`checked_*`）与单主干降级，生成满足 `#![forbid(unsafe_code)]`、零堆分配、零 Panic、满足目标派生静态栈界的 Rust-0 目标代码，并交由 Wall 2 独立复验。
2. **Zone B（效应编排、持久 CPS 与事务恢复）**：
   - 负责跨 `port` 编排、异步/持久 CPS 状态机降级与分布式事务协调；
   - 统一采用四态恢复结果格 `Outcome<T, E>`（`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`）与 Belnap 四值断连语义（在 `UnknownDisconnect` 态下 **MUST NOT** 执行盲目自动冲正或重复扣款，仅允许只读探针收敛状态）。
3. **Zone C（`HostPortAdapter` 单一装配根隔离）**：
   - 所有外部依赖、数据库驱动、网络协议栈与 C/C++ FFI 实现 **MUST** 隔离于 Zone C 适配器内，经由 `gift.toml` `[bind]` 声明与 `giftc compose-root` 生成的单一装配根（`.gift-build/Cargo.toml` 与 `host_bind.rs`）注入 `HostPortAdapter`（详见 [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md)）；
   - 跨区入参 **MUST** 经 `Untrusted<T>` 污点类型校验，跨区异常 **MUST** 被 `catch_unwind` 与 `FfiErrorCode` 防火墙拦截，严禁外部 Panic 或未定义行为穿透至 Zone A/B。

### 4.2 6 个可执行仓内 Agent Skill 与职责边界

为防止 AI 编码代理在不同工程子域间越权修改或产生规范漂移，仓库在 `.agents/skills/` 下固化 6 个互斥作用域的可执行 Agent Skill。AI 代理执行对应任务时 **MUST** 加载对应 Skill 并遵守其负向排除条款与静态自检脚本：

| 序号 | Agent Skill 名称 | 规范路径 | 负责工程阶段与核心职责 | 强制负向排除边界 |
| :--- | :--- | :--- | :--- | :--- |
| 1 | **`gift-author`** | [`.agents/skills/gift-author/SKILL.md`](../../.agents/skills/gift-author/SKILL.md) | Stage 1 / Stage 3：编写与重构 `.gift` 源码、标准库单元与 `tests/ui/fail/` 诊断夹具，并运行表层文法静态校验 | 严禁偏离 P-1 22 词表层或绕过诊断注册表 |
| 2 | **`gift-compiler-tcb`** | [`.agents/skills/gift-compiler-tcb/SKILL.md`](../../.agents/skills/gift-compiler-tcb/SKILL.md) | Stage 2 / Stage 3：维护 Rust 2024 编译器工作区、Wall 2（`gift-verifier`）、`gift-vm`、二进制线协议、`giftc` 与 `gift-lsp` | 严禁破坏 TCB 纯净度、确定性或单主干接线 |
| 3 | **`gift-formal-proofs`** | [`.agents/skills/gift-formal-proofs/SKILL.md`](../../.agents/skills/gift-formal-proofs/SKILL.md) | Stage 2：编写与审计 `proofs/lean4/Gift/` 形式化定理，守卫 `0 sorry / 0 custom axiom` 与 7 域严格无环 DAG | 严禁引入空洞定理或与编译器语义脱节的声明 |
| 4 | **`gift-polyglot-migration`** | [`.agents/skills/gift-polyglot-migration/SKILL.md`](../../.agents/skills/gift-polyglot-migration/SKILL.md) | Stage 3 / Stage 4：执行 `lift-repo`、`compare-repo`、`remap-trace`、`holes-triage`、`sync-upstream` 渐进迁移闭环 | 严禁用于从零编写原生 Gift、修改编译器内核或打包发布 |
| 5 | **`gift-ssot-docs`** | [`.agents/skills/gift-ssot-docs/SKILL.md`](../../.agents/skills/gift-ssot-docs/SKILL.md) | Stage 1 / 全程：维护 `docs/spec/`、`docs/adr/`、机读 Schema 与四层单向 SSOT 零漂移投影 | 严禁用于修改 Rust 编译器代码、Lean 证明或发版打包 |
| 6 | **`gift-release-audit`** | [`.agents/skills/gift-release-audit/SKILL.md`](../../.agents/skills/gift-release-audit/SKILL.md) | Stage 2 / 发布闸门：执行发布前全量预检、SPDX/REUSE/SHA 锁定扫描与可复现归档打包 | 严禁用于日常规范写作、跨语言迁移或内核开发 |

### 4.3 `decide("...")` 空洞收敛协议

`decide("...")` 空洞是人机协同的唯一结构化交接协议，遵循四步确定性收敛生命周期：

1. **发射（Emit）**：由人类在需求未明处手写，或由提升器（`decide("LIFT-HOLE ...")`）与故障回流管道（`decide("INCIDENT-...")`）自动注入。
2. **分诊（Triage）**：汇总所有活跃空洞并按分区（Zone A/B/C）、关联 `RequirementId` 及阻塞证据等级排序。
3. **候选合成与机验（Synthesize & Verify）**：AI 代理或人类工程师提出闭合实现及配套不变式补丁，必须立即进入 Stage 2 接受类型/效应、Wall 2、SMT 与 DST 全量校验；未通过核验的候选闭合 **MUST** 自动驳回并保留空洞。
4. **主权签核与定级（Approve & Promote）**：凡涉及业务语义裁决、信任边界调整或事故策略变更的空洞闭合，**MUST** 经人类工程主权显式审查签核，随后由 `giftc evidence-gate` 依据实际证据重新计算证据格等级。

## 5. Stage 4：运行态反馈、回滚与约束回写（Runtime Feedback, Rollback & Constraint Patching）

Stage 4 将生产运行与影子验证中暴露的所有真实世界偏差转化为可复现、可验证的工程输入，强制闭环回到 Stage 1，确保系统不变量随真实故障单调增强。

### 5.1 四类运行态反馈信号源

1. **`GFTREC01` 故障回放轨迹**：生产黑匣子以冻结线格式 `GFTREC01`（魔数 `GFTREC01`、伪随机种子 `seed: u64`、全序事件流 `(vtime, prio, node, seq, payload)` 及 `BLAKE3` 摘要，真源见 [`wire_formats.schema.json`](./ref/wire_formats.schema.json)）录制异常会话，并支持本地单进程逐比特重放与 `ddmin` 增量缩例。
2. **`compare-repo` 影子分歧信号**：在存量迁移或灰度双跑期间，双轨差分影子对拍器（详见 [`SEMANTIC_LIFTER_BOUNDARY_SPEC.md`](./SEMANTIC_LIFTER_BOUNDARY_SPEC.md)）捕获任意未由规范静态缺陷拦截解释的 `BehavioralDivergence`（`verdict_pass = false`）。
3. **契约漂移（Oracle Drift）信号**：外部下游接口、第三方协议或物理世界观测违背 `port` 契约前置/后置条件，或触发 Zone C `Untrusted<T>` 边界校验失败（对应 [`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](./HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md) Law 3 外部世界漂移）。
4. **SLO 违例与自动回滚（SLO Breach & Rollback）**：生产观测指标突破 `gift.toml` 声明的延迟、错误率或资源预算阈值时，运维编排层 **MUST** 触发确定性自动回滚，切回最近一个通过 `giftc evidence-gate` 认证的稳定构件版本；回滚过程在网络分区或 `UnknownDisconnect` 状态下 **MUST NOT** 破坏幂等性与账本守恒。

### 5.2 `giftc feedback-ingest` 三产物自动回写契约

上述任一运行态异常信号进入 `giftc feedback-ingest` 后，工具链 **MUST** 以确定性流水线自动产出以下三类结构化闭环产物并回流至 Stage 1：

| 产物编号 | 产物名称 | 目标落盘位置与格式 | 规范性约束（RFC 2119） |
| :--- | :--- | :--- | :--- |
| **(a)** | **最小复现用例（Minimal Reproducer）** | 编译器/静态边界缺陷落盘至 `tests/ui/fail/`；并发/状态机/运行期轨迹经 `ddmin` 缩例后落盘为 `@dst` 确定性测试与脱敏 `GFTREC01` 夹具 | **MUST** 在未修复的基线版本上稳定复现该故障，并永久纳入 Stage 2 回归门禁，防止同类缺陷回归 |
| **(b)** | **候选约束补丁（Candidate Constraint Patch）** | 面向受影响 `.gift` 模块或 `gift.toml` 的结构化补丁，提出强化后的 `always`/`keep`/`never` 不变式、边界守卫或收紧的 SLO/资源预算 | **MUST** 仅以候选补丁（Proposal/PR）形态产出，**MUST NOT** 绕过人类审查或 `giftc evidence-gate` 自动合入主干 |
| **(c)** | **人工审批事故空洞（Incident Sovereignty Hole）** | 在受影响路径或追踪清单中注入显式 `decide("INCIDENT-<id>: <summary>")` 空洞，并与事件 `RequirementId` / `ConstraintId` 双向绑定 | **MUST** 将受影响模块证据等级立即降级至 `Draft`，阻断后续带病发布，直至人类主权方审定策略并完成 Stage 1 $\to$ Stage 2 重新认证 |

### 5.3 事故闭环终止条件

一起生产故障、影子分歧、契约漂移或 SLO 回滚事件，仅当同时满足以下四项条件时方可标记为闭环关闭：

1. `giftc feedback-ingest` 已完成全部 `(a)` / `(b)` / `(c)` 三类产物登记并建立 `RequirementId -> ConstraintId` 追踪；
2. 关联的 `decide("INCIDENT-...")` 空洞已由人类工程主权审定闭合，候选 `always`/`never` 约束补丁或 `port` 契约修订已并入 Stage 1 基线；
3. 新增的最小复现 `tests/ui` 或 `@dst` 用例在修复后全部通过；
4. `giftc evidence-gate` 对变更波及的调用闭包完成重新核验，并确认 Zone A（`Proven`）、Zone B（`Dst`）与 Zone C（`Guarded`）均满足最低证据格准入底线。

## 6. 诚实边界与实施状态定性

依据 [`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](./HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md)，本规范严格区分当前已落地的机械强控能力、规范演进中的 CLI 集成能力以及受数学与物理定律限制的不可自动化边界：

1. **当前已落地机械强控基线（`v0.1.0`）**：
   - 闭环工程三条核心 CLI 子命令已落地实现：`giftc spec-trace`（`RequirementId -> ConstraintId` 追踪矩阵与域分离 SHA-256 指纹）、`giftc evidence-gate`（三区证据格准入与回滚建议闸门）与 `giftc feedback-ingest`（运行态异常结构化回写最小回归用例、候选约束补丁与 `decide("INCIDENT-...")` 审批空洞），底层引擎见 `crates/gift-v1-frontend/src/analysis/p1_closed_loop_feedback.rs`；
   - Wall 2 独立验证器 `crates/gift-verifier/src/rust0_ast_verifier.rs` 与 `GFC1` 证书边界；
   - `GFTREC01` 线格式规范（[`wire_formats.schema.json`](./ref/wire_formats.schema.json)）、离线重放与双轨差分影子对拍原型（`compare-repo`）；
   - 单一装配根生成器（`compose-root` / `HostPortAdapter`）、6 个仓内可执行 Agent Skill（`.agents/skills/`）及 SSOT 静态门禁（`scripts/check_ssot.py`）。
2. **持续演进中的生产生态集成面**：
   - 面向生产环境的可观测性遥测采集适配器、自动化流量切回编排器与全量跨仓追踪联动将随主干版本迭代逐步合入，上述 3 条核心 CLI 命令的输入输出契约与诊断码已由本规范与 `diagnostics.json` 冻结。
3. **不可突破的理论与物理边界**：
   - 受停机问题与 Rice 定理制约，Stage 2 无法对任意图灵完备程序或外部黑盒实现全自动等价判定；
   - 受 Law 3（外部世界与需求漂移）制约，形式化证明仅保证实现满足已声明的 Stage 1 约束，无法替代人类对业务目标演进与外部契约漂移的主权裁决；因此 Stage 4 的持续观测、自动回滚与 `decide("INCIDENT-...")` 人工审批环是永久必需的系统组件。

## 7. 端到端闭环操作手册与回滚止损协议（CLI 契约与实操示例）

所有闭环 CLI 子命令通过 `--json` 输出统一规范信封 `gift.cli.envelope.v1`，并遵循确定性进程退出码（完整命令行参数见 [`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)）：

| 退出码 | 常量 | 含义 |
| :---: | :--- | :--- |
| `0` | `GiftExitCode::Ok` | 命令执行成功，全部验证与证据门禁通过 |
| `1` | `GiftExitCode::Failure` | 领域校验、证据闸门阻断（`block`/`rollback_recommended`）或事件格式错误 |
| `2` | `GiftExitCode::UsageOrIo` | CLI 参数错误、文件不可读、超过 `16 MiB` 输入上限或非法输出路径/符号链接 |

### 7.1 Stage 1–3 实操示例（`vault.gift`：`spec-trace` → `evidence-gate` → `build`）

保存如下 Zone A 单元为 `vault.gift`：

```gift
// @req(REQ-VAULT-01)
// @evidence(proven)
type LedgerVault {
    balance: Int
    daily_limit: Int
    always balance >= 0
    always daily_limit >= 0
    never balance < 0

    fn withdraw(amount: Int) -> Outcome<Int, Text> {
        when amount <= 0 {
            .Fail("non_positive_amount")
        } else {
            when amount <= balance {
                .Ok(balance - amount)
            } else {
                .Fail("insufficient_balance")
            }
        }
    }
}
```

依次执行 Stage 1–3 闭环命令：

```bash
# Stage 1: 提取确定性 RequirementId -> Declaration -> Constraint -> DecideHole -> EvidenceLevel 矩阵
giftc spec-trace vault.gift --json

# Stage 2: 静态检查与三区证据闸门（Zone A 默认要求 proven 且 10000 bps 覆盖率、0 未决空洞）
giftc check vault.gift --json
giftc evidence-gate vault.gift --zone-a-min proven --json

# Stage 3: 发射 #![forbid(unsafe_code)] 零分配 Rust-0 Crate，并可选执行独立 Wall 2 核验与可复现构建证明
giftc build vault.gift --out ./build/vault_crate
giftc verify ./build/vault_crate/proof.gfc1.json
giftc repro ./build/vault_crate --epoch 1764200000
```

`giftc evidence-gate` 放行时的典型输出（退出码 `0`）：

```json
{
  "schema": "gift.cli.envelope.v1",
  "ok": true,
  "command": "evidence-gate",
  "data": {
    "source_name": "vault.gift",
    "zone": "zone_a",
    "decision": "allow",
    "passed": true,
    "achieved_evidence": "proven",
    "required_evidence": "proven",
    "open_hole_count": 0,
    "incident_hole_count": 0,
    "coverage_bps": 10000,
    "violations": [],
    "rollback_advice": {
      "should_rollback": false,
      "reason": "all zone evidence and zero-hole checks passed",
      "target_action": "proceed_with_release"
    }
  },
  "diagnostics": []
}
```

门禁失败（退出码 `1`）时，`data.violations` 与顶层 `diagnostics` 同步发射规范诊断码：`E-GATE-OPEN-DECIDE-HOLE`、`E-GATE-INCIDENT-HOLE-OPEN`、`E-GATE-EVIDENCE-INSUFFICIENT`、`E-GATE-COVERAGE-LOW`、`E-GATE-MISSING-REQ`。

### 7.2 Stage 4 `FeedbackEvent` 事件表、证据升级律与 `feedback-ingest` 示例

`giftc feedback-ingest` 支持 5 类结构化事件 `kind` 及对应诊断码与基线升级证据等级：

| `kind` | 规范诊断码 | 基线要求证据等级 |
| :--- | :--- | :---: |
| `incident_replay` | `E-LOOP-INCIDENT-REPLAY` | `dst` |
| `shadow_divergence` | `E-LOOP-SHADOW-DIVERGENCE` | `dst` |
| `contract_drift` | `E-LOOP-CONTRACT-DRIFT` | `dst` |
| `slo_breach` | `E-LOOP-SLO-BREACH` | `guarded` |
| `rollback_trigger` | `E-LOOP-ROLLBACK-TRIGGER` | `proven` |

> **证据单调升级律**：若事件的 `current_evidence` 已达到或高于基线等级，`feedback-ingest` 将目标证据等级上调一级（最高饱和于 `proven`）。

输入 `incident_2026_0042.json` 并执行回写：

```json
{
  "event_id": "2026-0042",
  "kind": "incident_replay",
  "target_unit": "LedgerVault",
  "target_symbol": "withdraw",
  "trigger_field": "amount",
  "observed_value": "500001",
  "expected_predicate": "amount <= daily_limit",
  "current_evidence": "dst",
  "requirement_id": "REQ-VAULT-01",
  "trace_seed": 42019,
  "summary": "Withdrawal exceeded daily_limit during replay seed 42019"
}
```

```bash
giftc feedback-ingest incident_2026_0042.json --out-dir ./feedback_out --json
```

命令退出码：`0`（事件校验通过、计算确定性 SHA-256 指纹并在 `--out-dir` 下安全写出 `<stem>_regression.gift` 与 `<stem>_constraint.patch.gift`）；`1`（非法 JSON 或字段校验失败 `E-LOOP-INVALID-EVENT`）；`2`（缺少 `<event.json>`、输入超 `16 MiB` 或 `--out-dir` 含 `..` 路径穿越/符号链接 `E-IO-PATH` / `E-IO-SYMLINK`）。

### 7.3 回滚止损协议（`rollback_recommended` 触发条件与恢复步骤）

对 `feedback-ingest` 生成的含 `decide("INCIDENT-...")` 回归文件运行 `giftc evidence-gate ./feedback_out/2026-0042_regression.gift --zone-a-min proven --json` 时，`evaluate_evidence_gate` 在满足以下任一条件时将裁决由 `block` 升级为 `rollback_recommended`（`should_rollback: true`，退出码 `1`）：

1. 存在至少一个未闭合的 `decide("INCIDENT-...")` 事故审批空洞（`incident_hole_count > 0`）；
2. Zone A 模块存在任意证据缺口（`achieved_evidence < required_evidence`，级差 `>= 1`）；
3. 任意分区存在两级及以上严重证据缺口（`required.rank() - achieved.rank() >= 2`）。

**五步止损恢复规程**：

1. **立即冻结前向发布**：CI 收到退出码 `1` 且 `decision: "rollback_recommended"` 时中止灰度与发布。
2. **执行 `rollback_advice.target_action`**：将生产流量回切至最近一个满足 `required_evidence` 的已认证版本（Zone A 为 `rollback_to_last_proven_verified_release`）。
3. **将约束补丁合入 Stage 1**：将 `always amount <= daily_limit` 与 `never amount == 500001` 并入 `vault.gift`，收紧 `withdraw` 守卫并归档回归用例。
4. **人工主权闭合审批空洞**：经工程评审签核不变式变更后，移除 `decide("INCIDENT-2026-0042: ...")`。
5. **重跑 Stage 1 → Stage 2 → Stage 3**：确认 `spec-trace` 达 `10000` bps 覆盖率、`evidence-gate` 返回 `decision: "allow"`（退出码 `0`）且 `build` 产出更新后的 Rust-0 Crate 后再重新发布。

## 知识图谱关联边

- `[indexed-by]` $\to$ [`docs/README.md`](../README.md)
- `[indexed-by]` $\to$ [`docs/spec/README.md`](./README.md)
- `[refines]` $\to$ [`00_CONSTITUTION_AND_NUMBERS.md`](./00_CONSTITUTION_AND_NUMBERS.md)
- `[refines]` $\to$ [`MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md`](./MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md)
- `[refines]` $\to$ [`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](./HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md)
- `[refines]` $\to$ [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](./RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)
- `[refines]` $\to$ [`SEMANTIC_LIFTER_BOUNDARY_SPEC.md`](./SEMANTIC_LIFTER_BOUNDARY_SPEC.md)
- `[refines]` $\to$ [`M4_SEMANTICS_TYPES_PROOFS.md`](./M4_SEMANTICS_TYPES_PROOFS.md)
- `[refines]` $\to$ [`M5_TOOLCHAIN_CLI_LSP_PARETO.md`](./M5_TOOLCHAIN_CLI_LSP_PARETO.md)
- `[refines]` $\to$ [`INFORMATION_REPRESENTATION_STANDARD.md`](./INFORMATION_REPRESENTATION_STANDARD.md)
- `[references]` $\to$ [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md)
- `[references]` $\to$ [`DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md`](../guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md)
- `[references]` -> [`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)
- `[references]` -> [`QUICKSTART_HUMAN_5MIN.md`](../guides/QUICKSTART_HUMAN_5MIN.md)
