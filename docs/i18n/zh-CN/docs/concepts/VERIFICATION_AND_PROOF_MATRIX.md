> **语言**: [English](../../../../concepts/VERIFICATION_AND_PROOF_MATRIX.md) | **简体中文**

# 验证架构、可判定性定律与 16 单元证明矩阵

> **Diátaxis 概念阐释** — 将 Gift 的可计算性极限（`Law 1`–`Law 5`）、诚实边界（`HB-01`–`HB-08`）、`T0`–`T3` 证据层级诚实原则、双调节器可观测性、双污点格（`CryptoSecret` 与 `PrivacyPhi`）、代数格、30 条计算机科学基础工程约束，以及 4 跳 × 4 公理的 16 单元证明闭环（`G-01`–`G-20`）统一到一条端到端因果验证主干上（与 [`LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md`](LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md)、[`TRUST_BOUNDARY.md`](../../../../../TRUST_BOUNDARY.md) 和 [`THEOREM_INDEX.md`](../../../../../proofs/THEOREM_INDEX.md) 配套）。编译器侧机械化分诊与规范 `HIR-01`–`HIR-09` 表位于 [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](../architecture/RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md)。

## 1. 统一因果验证主干：数学定律 -> 诚实边界 -> 缓解机制

每一行都从一条具名的数学或物理极限出发；诚实边界列与红线列之间为多对多关系。

| 定律与物理极限 | 精炼计算机科学理论基础 | 强制诚实边界（`HB-01..08`） | 受保护的意图红线 | 失效封闭缓解机制与格 / 检查器规则 | 主要 Lean 4 锚点 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`Law 1` 不可判定性**<br>停机问题、莱斯定理、Lawvere 不动点、Matiyasevich `QF_NIA` | **Tarski 层级**（`always`/`keep`/`never` 内的纯全谓词）；**Galois 连接**（单调可靠的过近似）；**Birkhoff** 证据下确界（$\sqcap$：`Trust ⊑ Dst ⊑ Proven`） | **`HB-01`** 超出区间/八边形边界的非线性算术与一般终止性<br>**`HB-04`** 多态递归环<br>**`HB-05`** 无界常量求值 / Zone A 调用栈 | `HIR-02`、`HIR-05` | 确定性求解器预算（`Op-Count`/`rlimit`）；未知的 `VerifiedRange` 失效封闭退化为 `checked_*`；`E-TYP-POLY-RECURSION` 静态拒绝多态递归环；`E-MEM-STACK-BOUND` 强制 16 KiB Zone A 栈上限；`decide("reason")` 通过 $\sqcap$ 单调将调用方证据降级为 `Trust`（杜绝证明洗白）。 | [`Gift41`](../../../../../proofs/lean4/Gift/Core/Gift41_HaltingRiceDiagonalizationLaw1.lean)、[`Gift22`](../../../../../proofs/lean4/Gift/Wall2/Gift22_NonlinearPolyConeIntervalCert.lean) |
| **`Law 2` 信息论与 LL(1) 下界**<br>Gödel 不完备性、Kraft–McMillan MDL、$k \ge 1$ 流式前瞻下限 | **Shannon** 零熵语法商空间（`Gift68`）；**Landauer/Kahneman** 视觉风险标记（`port`、`within`、`decide`、`?`）；**von Neumann** 自举不动点（`compiler/`） | **`HB-08`** *（词法半区）* Bidi 隐蔽字符与未恢复的 CST `ErrorNode` 片段 | `HIR-01`、`HIR-05` | 零重载 21 词 LL(1) 文法、严格 $O(N)$ 词法/语法解析（`gift-syntax`）、在降级/代码生成前硬拒绝 CST 错误、确定性 `GFI2-GUA` 0/1 跳缓存失效（`gift-lsp`），以及跨全部 10 大工业领域的 `+0` 全局关键字覆盖（`docs/domains/D01..D10`）。 | [`Gift56`](../../../../../proofs/lean4/Gift/Frontend/Gift56_Complete44LL1AndShannonProof.lean)、[`Gift59`](../../../../../proofs/lean4/Gift/Core/Gift59_ParetoOptimalityFoundations.lean)、[`Gift60`](../../../../../proofs/lean4/Gift/Frontend/Gift60_Hop1_SurfaceSyntaxParetoAndFullChain.lean) |
| **`Law 3` 规范—意图鸿沟与预言机漂移**<br>形式化证明检验规范一致性，而非隐性人类目标、物理损耗或第三方宿主 API | **Noether 对称性**（精确守恒律 `keep` 与合法转账）；非循环 CEGIS 分离；双调节器可观测性 | **`HB-02`** Zone C 不透明 FFI（`ZoneC-UnsafeFFI`）、物理世界分歧及形式模型之外的宿主运行时 | `HIR-01`..`04`、`HIR-07`..`09` | Wall 1 产出候选证据；Wall 2 独立执行 Gate 1（`GFC3-v1`），而 Gate 2–4 端到端接线追踪于 [`OPEN_GAPS.md`](../../../../../OPEN_GAPS.md)。`Untrusted<T>`（`GATE-Z2`）、`ZoneC-Safe`/`ZoneC-UnsafeFFI` 分离、`std.reconcile` 三方 Saga 与 `GFTREC01` 回放守护外部边界（[信任边界](../../../../../TRUST_BOUNDARY.md)）。 | [`Gift21`](../../../../../proofs/lean4/Gift/Security/Gift21_AiAgentUntrustedPolicyGate.lean)、[`Gift20`](../../../../../proofs/lean4/Gift/Security/Gift20_ZoneCFfiPanicFirewall.lean) |
| **`Law 4` 物理局部性、型变与 TCB 下界**<br>可变引用不变性、非零独立检查器 TCB、硅片物理极限 | **Girard 线性逻辑**（精确一次 $\Box_1$ / `BufLease` 租约）；**Reynolds/分离逻辑**帧隔离；独立 Wall 2 微内核硬安全不变量（`0` 外部依赖、`#![no_std]`、`#![forbid(unsafe_code)]`）；双污点格（`CryptoSecret` 与 `PrivacyPhi`） | **`HB-03`** 物理硅片错误 / 宇宙射线比特翻转<br>**`HB-06`** 未测量的 CPU 微架构纳秒延迟<br>**`HB-08`** *（二进制半区）* `.text.gift_ct` 机器校验之外的侧信道 | `HIR-03`、`HIR-06`、`HIR-08` | 严格不变的可变引用、MVS-2A + 五态 Perceus 复用（`gift-mem`）、`#![forbid(unsafe_code)]`、依赖隔离的 Wall 2 库与独立验证器 CLI（[系统快照](../generated/SYSTEM_SNAPSHOT.md#workspace-topology)）、面向 `CryptoSecret` 的 `.text.gift_ct` + `SecretArena` 静默清零、面向 `PrivacyPhi` 的按目的脱敏/审计、硬件 DIT 门控（`E-CT-NO-HW-DIT`），以及失效封闭的 `Outcome4::HALT`。 | [`Gift37`](../../../../../proofs/lean4/Gift/Core/Gift37_VarianceSubtypingInvariance.lean)、[`Gift02`](../../../../../proofs/lean4/Gift/Wall2/Gift02_Wall2Gfc1Kernel.lean)、[`Gift07`](../../../../../proofs/lean4/Gift/Security/Gift07_SecurityIfcTiniConstantTime.lean) |
| **`Law 5` 分布式物理极限**<br>异步分区下的 CAP、FLP 不可能性、两军问题、BFT $N \ge 3f + 1$ | **Birkhoff** 恢复上确界（$\sqcup$：`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`）；CALM 单调性与有界托管 CRDT；Noether 帧原子性 | **`HB-07`** 网络 RTT 漂移、环境挂钟偏移、异步分区 | `HIR-04`、`HIR-07`、`HIR-09` | 纯 Zone A/B 逻辑禁止读取环境挂钟（`E-TIME-WALL-IN-DEADLINE`）；仅允许在干净的 `Fail` 上自动重试（绝不对 `Cancel` 或 `Halt` 重试）；三层 CALM RTT 分类（`persisted_cps.rs`）、`std.outbox` 单调栅栏、Wing–Gong 线性一致性 + `PCT-d` 确定性仿真测试（`gift-runtime`）。 | [`Gift42`](../../../../../proofs/lean4/Gift/Distributed/Gift42_CapTheoremAndBft3fPlus1Law5.lean)、[`Gift06`](../../../../../proofs/lean4/Gift/Distributed/Gift06_DistributedCalmMpstLocks.lean)、[`Gift17`](../../../../../proofs/lean4/Gift/Distributed/Gift17_StructuredConcurrencyCancelDst.lean) |

## 2. 四级证据分类法（`T0`–`T3`）、双调节器可观测性与 16 单元闭环

Gift 在四个互斥的证据层级之间执行严格隔离（[`PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md`](../../../../contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md)）：

| 层级 | 名称 | 精确保证 | 诚实非目标 / 边界 |
| :---: | :--- | :--- | :--- |
| **`T0`** | **常量 / 模式一致性** | 自动逐字节交叉检查 Rust TCB crate 与 Lean/JSON 之间的线协议常量、操作码、位掩码与域分离标签。 | 不证明可执行验证器逻辑的语义精化或翻译验证。 |
| **`T1`** | **抽象机械化模型** | 针对抽象语言、IR、区域（`ZoneA`/`ZoneB`/`ZoneC`/`PolyZone`）与协议模型的机器校验 Lean 4 证明（`0 sorry`、`0` 自定义公理）。 | 仅确立抽象设计一致性，不证明 Rust 实现无缺陷。 |
| **`T2`** | **独立证书校验** | 每次编译导出的 `GFC3-v1` 证书由气隙隔离的 Wall 2（`gift-verifier`）独立验证，辅以 `UpqVm` 差分预言机与 `PCT-d` 确定性仿真测试。 | 可靠性以 Wall 2 内核实现及显式威胁模型边界为前提。 |
| **`T3`** | **经认证的实现精化** | 机械化 Rust-to-Lean 提取（如 Charon/Aeneas）或将可执行 Rust/机器码链接到源语义的机器校验端到端精化。 | **`v0.2.0` 中不宣称**；作为未决工作追踪于 [`OPEN_GAPS.md`](../../../../../OPEN_GAPS.md)。 |

**双调节器可观测性保证**：生产源码隐藏机械降级细节（Perceus 复用、位宽收窄、CPS 栈帧、CALM 屏障），而审计与训练管线在不削弱 `Secret<T>`（`CryptoSecret`）或 `PrivacyPhi` 机密性边界的前提下，消费以 `GFTSPAN1` 锚定的确定性 `gift.causal_quadruple.v1` 导出（`giftc inspect --export-causal-quadruple`）及 LSP/MCP 投影。

Lean 4 形式化套件（[定理索引](../../../../../proofs/THEOREM_INDEX.md)）对连续四跳管线 **意图（$I$）$\xrightarrow{f_1}$ 表层（$S$）$\xrightarrow{f_2}$ 静态（$T$）$\xrightarrow{f_3}$ IR/分布式（$C$）$\xrightarrow{f_4}$ 机器/TCB（$M$）** 建模，并沿唯一性、可靠性、完备性与帕累托最优性四个维度（`G-01`..`G-16`）以及全栈元闭环（`G-17`..`G-20`）加以评估：

| 跃迁跳 | 模型范围 | 目标 ID | 主要 Lean 模型（`T1`） | 当前实现证据（`T0`/`T2`） |
| :--- | :--- | :---: | :--- | :--- |
| **表层** | 意图至 21 词 LL(1) 文法与表层模型 | `G-01`–`G-04` | [`Gift60`](../../../../../proofs/lean4/Gift/Frontend/Gift60_Hop1_SurfaceSyntaxParetoAndFullChain.lean) | 文法门控与解析器测试覆盖其声明输入。 |
| **静态语义** | 表层至静态类型/效应/区域契约 | `G-05`–`G-08` | [`Gift61`](../../../../../proofs/lean4/Gift/Semantics/Gift61_Hop2_StaticSemanticsParetoAndFullChain.lean) | CLI 检查包含 `ZoneA`/`ZoneB`/`ZoneC`/`PolyZone` 的降级模块（[编译器管线](../architecture/README.md)）。 |
| **降级与分布式** | 静态契约至 GPQ-SSA IR 与分布式模型 | `G-09`–`G-12` | [`Gift62`](../../../../../proofs/lean4/Gift/Distributed/Gift62_Hop3_LoweringDistributedParetoAndFullChain.lean) | `UpqVm` 差分预言机覆盖优化状态；完整 `T3` 遍精化仍开放。 |
| **机器与 Wall 2** | IR 至机器目标与独立 Wall 2 验证器 | `G-13`–`G-16` | [`Gift63`](../../../../../proofs/lean4/Gift/Wall2/Gift63_Hop4_MachineWall2ParetoAndFullChain.lean) | Gate 1 校验、`T0` 线协议常量一致性与微内核夹具已验证；端到端 Gate 2–4 接线仍开放（[信任边界](../../../../../TRUST_BOUNDARY.md)）。 |
| **组合闭环** | 全栈组合与全域帕累托界限 | `G-17`–`G-20` | [`Gift64`](../../../../../proofs/lean4/Gift/Integration/Gift64_Grand16CellAndParetoMasterTheorem.lean) | Lean CI 任务（[`ci.yml`](../../../../../.github/workflows/ci.yml)）与 [`AxiomCheck.lean`](../../../../../proofs/lean4/Audit/AxiomCheck.lean) 审计全部注册声明。 |

评估每一跳时按顺序检验四项性质。在表层，检查分派与往返一致、保语义精细化、获准文法的表达覆盖以及解析或编码成本（`G-01`–`G-04`）。在静态语义层，检查主类型推导、类型保持与证据单调性、获准可判定片段上的完备性以及经论证的表示权衡（`G-05`–`G-08`）。在降级层，检查规范序列化与模式透镜、含恢复在内的模拟关系、既定假设下的终止性与精确一次清理，以及优化前后结果与效应的等价性（`G-09`–`G-12`）。在机器边界，检查回放可复现性、绑定产物的验证与所有权可靠性、燃料与目标栈上限，以及声明成本模型下的性能（`G-13`–`G-16`）。

组合层具有独立的退出条件：`G-17` 检查连接各跳的模拟关系（含非平凡见证）；`G-18` 区分自举一致性、增量等价与源码映射往返；`G-19` 检查溯源以及对不可信提议、未决 `decide` 选择与反例的处置；`G-20` 将最优性宣称严格限定于其模型中的值域、备选方案与假设：对比有限实现集合只能检验该集合内的支配关系，而全域宣称必须依赖全称量化定理与经核验的前提。

### 理论基础及其工程应用

| 编号 | 核心概念 | 工程追问 |
| :--- | :--- | :--- |
| `T-01`–`T-06` | Curry–Howard 同构、预测 LL(1)、Hindley–Milner 与最一般合一子、精化类型、逻辑关系与正规化、参数多态性 | 哪些性质具有类型化证明、选择哪条文法入口、哪个类型是主类型、什么谓词收窄值域、什么保证终止，以及哪些性质在所有类型上一致成立？ |
| `T-07`–`T-12` | 代数效应（Algebraic Effects）与处理器、线性或仿射逻辑、分离逻辑、Perceus 复用、模式决策矩阵、前向与后向模拟 | 哪些效应被处理、谁拥有资源、哪部分上下文不受影响、何时复用合法、命中哪条模式分支，以及源行为与目标行为如何对应？ |
| `T-13`–`T-18` | 抽象解释、不动点与假设—保证推理、最小不可满足子集（MUS）、不完备性与不可判定性、熵与前缀编码、描述长度 | 哪些事实构成可靠抽象、什么闭合模块组合、最小冲突集合是什么、求解器必须在何处停止，以及什么成本模型论证了该编码？ |
| `T-19`–`T-23` | 守恒律、量纲代数、无干扰性（`CryptoSecret`/`PrivacyPhi`）、常量时间、Merkle 承诺与供应链溯源 | 哪个量保持守恒、单位是否兼容、谁能观测哪个值、哪些物理观测在威胁范围内，以及精确绑定了哪些输入与输出？ |
| `T-24`–`T-27` | CAP、FLP 与拜占庭容错、CALM 单调性、多方会话类型、逻辑时钟/向量时钟与公平性 | 在何种故障与时序模型下一致性、活性与进展成立、哪些工作需要协调、何种消息顺序合法，以及什么允许重排？ |
| `T-28`–`T-30` | DBSP 有符号增量、双向透镜定律、增量记忆化与早截断 | 增量结果是否等于全量重算、跨模式版本的读写是否相干，以及哪个变更依赖必须令缓存结果失效？ |

## 3. 工程生命周期与证据权威

信息流控制（IFC）与格推理作用于互补的验证平面。[`Gift07`](../../../../../proofs/lean4/Gift/Security/Gift07_SecurityIfcTiniConstantTime.lean) 对无干扰性建模，而 [`crates/gift-tcb-core/src/lib.rs`](../../../../../crates/gift-tcb-core/src/lib.rs) 定义了已实现的 `EvidenceLevel` 偏序。诊断信息、LSP 提示与语言模型建议等咨询性输出可用于辅助编辑，而规范性宣称必须取得对应范围归属门控的实证。

验证生命周期遵循四个带有明确入口与出口证据的阶段：意图与区域划分、证据底线评审、未决 `decide` 空洞的有界整改，以及事故或审计反馈。当前本地发布就绪门控编目于 [`scripts/README.md`](../../../../../scripts/README.md)，CLI 调用方式见 [`CLI_REFERENCE.md`](../../../../reference/CLI_REFERENCE.md)，端到端证明边界见 [`TRUST_BOUNDARY.md`](../../../../../TRUST_BOUNDARY.md)。

将每条需求绑定到其声明与受检约束，再将该约束追踪至其证据与受影响的依赖方。在评估结果前先设定每条边界的最低可接受证据，为每项未决 `decide` 选择记录原因与责任人，并在声明、契约、环境或外部预言机（策略版本、时区数据库、汇率源、供应商契约）发生变更时重新核验下游证据（[文档架构](../governance/DOCS_ARCHITECTURE.md#knowledge-changes) · [安全运维](../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md#4-生产恢复与优雅停机签收)）。

生命周期演进状态（`Designed`、`Implemented`、`LocallyVerified`、`GateCertified`、`Released`）独立于证据层级（`T0`–`T3`）追踪成熟度。资格认证按顺序经过需求识别（`Q0`）、文法与类型有效性（`Q1`–`Q2`）、Wall 1 推理与 Wall 2 独立验证（`Q3`–`Q4`）、确定性仿真与账本对账（`Q5`–`Q6`）以及生产准入（`Q7`），未决边界项追踪于 [`OPEN_GAPS.md`](../../../../../OPEN_GAPS.md#historical-obligation-routing)。

## 4. 控制面设计不变量

下表将每条基础运行时不变量（归档溯源见 [`docs/archive/README.md`](../../../../archive/README.md)）连接到其当前的评审与证据归属方：

<a id="runtime-design-invariants"></a>

| 键 | 必需性质 | 证据或未决范围 |
| :--- | :--- | :--- |
| `SEC-INV-1` | 每项事实及其验证状态均存在单一机器可读权威。 | [文档归属架构](../governance/DOCS_ARCHITECTURE.md)将该原则应用于仓库知识与证据宣称。 |
| `SEC-INV-2` | 长周期状态机与账本迁移必须具备幂等回放与崩溃前像恢复能力。 | [持久化与运维缺口](../../../../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10)规定了真实存储签收要求。 |
| `SEC-INV-3` | 纪元（epoch）、租约与外部派发操作通过单调令牌栅栏阻断陈旧写入。 | [线协议与 ABI 接缝](../../../../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md)定义了边界契约；应用层栅栏需提供消费者持久化实证。 |
| `SEC-INV-4` | 缺失绑定、证据不足或预算耗尽均返回类型化拒绝。 | [信任边界](../../../../../TRUST_BOUNDARY.md)与[开放缺口](../../../../../OPEN_GAPS.md)标明了当前受检路径与更广泛的集成工作。 |
| `SEC-INV-5` | 仅在转移全部适用不变量并确认无活跃消费者后方可退役组件。 | [历史溯源](../../../../archive/README.md)保留退役引用；替代决策与消费者检查确立退役完成。 |
