---
spec_id: SPEC-HB-01
id: SPEC-HB-01
title: Gift 诚实边界、五大不可突破定律与统一可判定性宪法
version: v1.0
status: frozen
canonical_owner: docs/spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md
cell: I1,I3,I4->O1,O3/Honest-Boundary+Decidability
discipline: Formal-Methods/Decidability
axis: Honest-Boundary-Constitution
owns_goals: []
covers_goals: []
---

# Gift 诚实边界、五大不可突破定律与统一可判定性宪法（`SPEC-HB-01`）

本规范是 Gift 语言体系在 Layer 1 的权威理论划界宪法，承担三项规范职责：（1）统一裁决 [`PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md) 中 $\mathcal{T}_{10}$ 与 [`Gift59_ParetoOptimalityFoundations.lean`](../../proofs/lean4/Gift/Core/Gift59_ParetoOptimalityFoundations.lean) 中 `Law1`–`Law5` 的历史分类差异，确立全仓唯一的五大基本不可突破定律体系；（2）将此前散落于 Layer 2 自动投影表 [`MASTER_STATUS_TABLE.md`](../MASTER_STATUS_TABLE.md) 的八条诚实边界（`HB-01`–`HB-08`）正式固化为 Layer 1 规范条文；（3）建立覆盖编译器、验证器、优化器与语义反编译器（Semantic Lifter，详见 [`SEMANTIC_LIFTER_BOUNDARY_SPEC.md`](./SEMANTIC_LIFTER_BOUNDARY_SPEC.md)）的统一可判定性与计算复杂度总矩阵，明确每项能力的复杂度类别与失效封闭（fail-closed）升级路径。

## 1. 范围、元公理与上位宪法关系

1. **上位隶属与零复写原则**：本规范隶属 [`00_CONSTITUTION_AND_NUMBERS.md`](./00_CONSTITUTION_AND_NUMBERS.md)（`SPEC-CONST-00`），不复写冻结主数值总账，不重复声明 `G-01`–`G-20` 目标归属（`owns_goals: []`，`covers_goals: []`），不复写 `T-01`–`T-30` 或 `LLM-1`–`LLM-10` 主表。
2. **完备二分公理（可证区 $\sqcup$ 显式边界）**：对于任意程序输入、运行环境与验证查询，Gift 系统全空间严格划分为静态可证区、诚实理论/物理边界与显式生态委派契约之无交并：

   $$\mathcal{U}_{\text{Gift}} = \mathcal{V}_{\text{Decidable}} \;\sqcup\; \mathcal{B}_{\text{HB-01..08}} \;\sqcup\; \mathcal{D}_{\text{DEL-01..10}}$$

   任何超出 $\mathcal{V}_{\text{Decidable}}$ 的问题**必须**确定性落入具名边界（`HB-*`）或显式外部生态委派契约（`DEL-*`），禁止以静默放行、启发式猜测或虚高证据等级掩盖理论限制。
3. **诚实升级与证据格单调性公理**：面向不可判定性、资源上限或外部不确定性，系统唯一合法行为是依据四级证据格 `Draft ⊑ Guarded ⊑ Dst ⊑ Proven` 的下确界交运算（$\sqcap$）与四态恢复格 `Ok ⊑ Fail ⊑ Cancel ⊑ Halt` 的上确界并运算（$\sqcup$）显式降级，由独立最小可信计算基（Wall 2，见 [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](./RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)）拦截任何证据越级提升（`E-VER-PROOF-LAUNDERING`）。
4. **字典序第一优先级刚性约束**：本规范确立的五大定律与八条诚实边界构成统一字典序帕累托优化的第一优先级硬可行域底线（Hard Ground）；任何违背 `Law 1`–`Law 5` 或越界宣称突破 `HB-01`–`HB-08` 的设计方案均属于不可行解，不得以软指标收益进行补偿置换。

## 2. 五大基本不可突破定律统一宪法与分类冲突裁决

### 2.1 历史分类冲突说明与唯一裁决原则

在历史演进中，仓内曾存在两套编号不同但本质同源的五定律划分：

- **$\mathcal{T}_{10}$ 工程失效面视图**（[`PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md) §6）：按失效来源列举为（1）停机/Rice/`QF_NIA`、（2）规约–意图鸿沟、（3）外部预言机漂移、（4）硬件/`rustc` TCB、（5）CAP/FLP/两将军。
- **`Gift59` 无限可行空间视图**（[`Gift59_ParetoOptimalityFoundations.lean`](../../proofs/lean4/Gift/Core/Gift59_ParetoOptimalityFoundations.lean) `FeasibleUniverse`）：按全称量化帕累托约束形式化为 `Law1_Undecidability`、`Law2_MDL_And_LL1`、`Law3_TCB_Decoupling`、`Law4_SelectiveControl_Memory`、`Law5_Distributed_CAP_FLP_BFT`。

本规范作出唯一权威裁决：**以五大数学与物理不可能性定律（`Law 1`–`Law 5`）作为全仓统一规范主索引**。其中：`Law 1` 与 `Law 5` 在两套视图中保持一一对应；`Law 2` 正式确立 Gödel 不完备与 `Gift59::Law2_MDL_And_LL1` 的信息论/语法下界；`Law 3` 合并 $\mathcal{T}_{10}$ 的“规约–意图鸿沟”与“外部预言机漂移”，以零循环信任 AI CEGIS 为工程闸门；`Law 4` 统一收口 `Gift59::Law3_TCB_Decoupling`、`Gift59::Law4_SelectiveControl_Memory` 与 $\mathcal{T}_{10}$ 的硬件/编译器 TCB 边界。

### 2.2 五大基本不可突破定律唯一权威对照表

| 统一宪法定律 | 数学/物理不可能性内核 | $\mathcal{T}_{10}$ 历史条目映射 | `Gift59` 谓词映射 | 机械化 Lean 4 证明锚点 | 关联诚实边界与工程缓解 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`Law 1` · 可计算性与对角线不可判定律** | 停机问题、Rice 非平凡语义性质不可判定性、Lawvere 不动点定理、Cantor 对角线论证与 `QF_NIA` 不可判定性 | $\mathcal{T}_{10}(1)$ 停机 / Rice / `QF_NIA` | `Law1_Undecidability`（`honestEscalation = true`） | [`Gift41_HaltingRiceDiagonalizationLaw1.lean`](../../proofs/lean4/Gift/Core/Gift41_HaltingRiceDiagonalizationLaw1.lean)（`lawvere_fixed_point`、`cantor_no_surjection`、`halting_undecidable`、`rice_theorem`、`three_valued_verifier_must_return_unknown`、`gift_fundamental_law_1`） | `HB-01`、`HB-04`、`HB-05`；两相解耦验证、良基递减测度、`decide("reason")` 与显式 `Unknown` 截断 |
| **`Law 2` · Gödel 不完备与 MDL / LL(1) 信息论下界律** | Gödel 第一/第二不完备定理、Kraft–McMillan 前缀码界、最小描述长度下界 $L(G)+\sum L(p\mid G)$ 与确定性流式解析前瞻下界 $k \ge 1$ | 跨 $\mathcal{T}_1/\mathcal{T}_3/\mathcal{T}_{10}$ 隐含编码与形式系统界 | `Law2_MDL_And_LL1`（`minLookahead ≤ parseLookahead ∧ minGrammarMdl + minCorpusMdl ≤ totalMdl`） | [`Gift59_ParetoOptimalityFoundations.lean`](../../proofs/lean4/Gift/Core/Gift59_ParetoOptimalityFoundations.lean)（`Law2_MDL_And_LL1`、`giftOptimal_universal_pareto_optimal`、`amortized_kl_tax_dominated_by_permanent_structural_gain`） | `HB-08`；P-1 零重载 22 关键字（`16+4+2`）拐点、0 冲突 LL(1) 文法与 `rowan` 无损容错 CST |
| **`Law 3` · 规约–意图鸿沟与外部预言机漂移律** | 形式规约与人类真实业务意图之间不存在自动形式等价检验；外部 API/账本/时钟/物理世界可独立于形式规约发生语义漂移 | $\mathcal{T}_{10}(2)$ 规约–意图鸿沟 + $\mathcal{T}_{10}(3)$ 外部预言机漂移 | 对应外部意图界与 `Law3_TCB_Decoupling`（零循环信任侧） | [`Gift21_AiAgentUntrustedPolicyGate.lean`](../../proofs/lean4/Gift/Security/Gift21_AiAgentUntrustedPolicyGate.lean)（`Untrusted`、`PolicyGate`、`ai_zero_bypass_policy`、`ai_zero_bypass_under_prompt_injection`、`ai_hitl_mandatory_above_threshold`） | `HB-02`、`HB-07`；零循环信任 AI CEGIS（LLM 提案一律标注 `Untrusted<Proposal>`，须过 Zone A 策略闸门与 HITL/Shadow Oracle 对账） |
| **`Law 4` · 物理内存局部性、选择性控制与硬件/编译器 TCB 边界律** | 可变引用型变不变性（`Sub (ref A) (ref B) ↔ A = B`）、独立证明复验非零最小 TCB 下界、确定性零 GC 内存局部性与宿主机硅片/OS/`rustc` 物理信任根 | $\mathcal{T}_{10}(4)$ 硬件 / `rustc` TCB | `Law3_TCB_Decoupling`（Wall-1/Wall-2 解耦 + 证据格 $\sqcap$）+ `Law4_SelectiveControl_Memory`（选择性控制 + 确定性执行） | [`Gift37_VarianceSubtypingInvariance.lean`](../../proofs/lean4/Gift/Core/Gift37_VarianceSubtypingInvariance.lean)（`ref_strictly_invariant`、`ref_sub_iff`）与 [`Gift02_Wall2Gfc1Kernel.lean`](../../proofs/lean4/Gift/Wall2/Gift02_Wall2Gfc1Kernel.lean)（`model_consistent`、`rule_farkasAdd_sound`、`rule_mapSelectSame_sound`） | `HB-03`、`HB-05`、`HB-06`；Wall 1/Wall 2 物理分离、Zone A/B/C 三区隔离、Perceus 原地复用、三路 DDC 与 SLSA 溯源 |
| **`Law 5` · 分布式物理极限律（CAP / FLP / 两将军 / BFT $3f+1$）** | 异步分区网络下线性一致性与可用性不可兼得（CAP）、单崩溃异步共识不可能（FLP）、不可靠信道有限轮共同知识不可能（两将军）及拜占庭容错节点数紧界 $N \ge 3f+1$ | $\mathcal{T}_{10}(5)$ CAP / FLP / 两将军 | `Law5_Distributed_CAP_FLP_BFT`（`minOutcomeAlgebra ≤ outcomeAlgebraCard ∧ distributedSound = true`） | [`Gift42_CapTheoremAndBft3fPlus1Law5.lean`](../../proofs/lean4/Gift/Distributed/Gift42_CapTheoremAndBft3fPlus1Law5.lean)（`cap_theorem_impossibility`、`bft_3f_tightness_counterexample`、`bft_liveness_honest_quorum_exists`、`flp_async_consensus_impossible`） | `HB-07`；四态恢复格 `Outcome<T, E>`（`Cancel`/`Halt` 禁自动重试）、CALM 单调无协调分区、线性租约与 `within d` 有界超时 |

### 2.3 五大定律的规范化条文要点

1. **`Law 1`（停机 / Rice / Lawvere / Cantor）**：由 `Gift41` 定理 `sound_verifier_not_complete` 与 `three_valued_verifier_must_return_unknown` 可知，任何健全的静态验证器面对非平凡外延语义性质必然不完备，三值验证器必存在返回 `Unknown` 的输入。因此，静态分析器不得以“无反例”推断“恒成立”，亦不得静默跳过超时义务。
2. **`Law 2`（Gödel / MDL / LL(1)）**：任意足够强的一致形式系统必含不可判定真命题；确定性无回溯流式解析至少需要 $k \ge 1$ 词元前瞻，且总描述长度受香农/MDL 耦合下界制约。Gift 以 P-1 零重载 22 关键字（`16+4+2`）与 0 冲突 LL(1) 文法锚定可行前沿，不追求以词法重载或二义文法换取虚假精简。
3. **`Law 3`（规约–意图鸿沟 / 外部预言机漂移 / 零循环信任 AI CEGIS）**：形式验证仅能证明实现满足已书写的规约，无法证明规约本身忠实于人类隐性意图或外部物理世界不发生漂移。大语言模型与外部推理代理参与规约起草、引理合成或代码修复时，必须严格遵循**零循环信任反例引导归纳合成（Zero-Circular-Trust AI CEGIS）**：
   - 所有模型输出（规约补丁、辅助引理、反编译候选或业务提案）在类型层强制封装为 `Untrusted<T>`（或 `Untrusted<AgentProposal>`），不得绕过编译前端与策略闸门直接提升证据等级；
   - 模型仅承担“提案生成（Proposer）”角色，提案合法性唯一由确定性静态检查器、独立 Wall 2 核验内核（`GFC1 v2`）及超阈值人类审批令牌（`HumanApprovalToken`）单向裁决（见 `Gift21` 定理 `ai_zero_bypass_policy` 与 `ai_zero_bypass_under_prompt_injection`）；
   - 外部接口、汇率、时钟与第三方账本的漂移通过 `port` 显式边界、Shadow Oracle 对账与 `Outcome::Cancel`/`Outcome::Halt` 暴露，不宣称静态证明可冻结外部物理世界。
4. **`Law 4`（内存局部性 / 选择性控制 / 硬件与编译器 TCB）**：依据 `Gift37` 定理 `ref_strictly_invariant`，可变引用在子类型关系下必然严格不变（协变或逆变均破坏类型健全性）；依据 `Gift02` 与 `Gift59`，独立证明复验核（Wall 2）存在非零最小 TCB 下界，且软件形式证明最终以硬件指令集、操作系统内核与宿主编译器（`rustc`/LLVM）为物理信任根。工程上通过最小 Wall 2 内核、Zone A/B/C 三区物理隔离、Perceus `rc == 1` 原地复用、三路多样化双重编译（DDC）与 SLSA 溯源持续收敛而非伪称消除 TCB。
5. **`Law 5`（CAP / FLP / 两将军 / BFT $3f+1$）**：由 `Gift42` 定理 `cap_theorem_impossibility`、`flp_async_consensus_impossible` 与 `bft_3f_tightness_counterexample` 可知，网络分区下的线性一致性与可用性、异步单崩溃共识、不可靠信道共同知识与 $N \le 3f$ 拜占庭安全均存在数学不可能性。Gift 将不确定提交态显式编码为 `Outcome::Cancel` 并静态禁止对其自动重试（`E-REC-FORBIDDEN-AUTO-RETRY`），仅在满足 CALM 单调性的子域允许无协调执行。

## 3. 八条诚实边界规范定义（`HB-01`–`HB-08`）

本节正式确立 `HB-01`–`HB-08` 的 Layer 1 规范定义。Layer 2 投影表（[`MASTER_STATUS_TABLE.md`](../MASTER_STATUS_TABLE.md)）及所有架构视图、指南与诊断目录引用 `HB-01`–`HB-08` 时，语义必须与本节逐条一致。

### 3.1 `HB-01`–`HB-08` 规范总表

| 边界编号 | 规范名称 | 归属定律 | 不可判定 / 不可控物理根源 | 强制编译期或运行期契约（Fail-Closed） | 规范诊断 / 出口机制 |
| :---: | :--- | :---: | :--- | :--- | :--- |
| **`HB-01`** | 非线性整数算术与通用程序语义不可判定边界 | `Law 1` | 无界非线性整数算术（`QF_NIA`）与一般程序语义性质受 Gödel/Rice/Matiyasevich 定理制约，无完备总判定算法 | 超出线性/区间/八角形可判定片段且未在预算内证成时，验证器**必须**返回 `Unknown` 并拒绝静默放行，禁止降级为未检查算术或插入 `TrustHole` | `E-VER-NONLINEAR-UNPROVED`；要求补齐显式前置 `check` 守卫、显式 `round(...)`、引理拆分或 `decide("reason")`（证据格 $\sqcap$ 降级为 `Draft`/`Guarded`） |
| **`HB-02`** | Zone C 外部 FFI 不透明原子契约边界 | `Law 3`, `Law 4` | 外部 C/Rust 宿主管线、动态链接库与操作系统调用处于 Gift 形式化内核之外，其内部实现不可静态透视 | Zone A/B 禁止直接调用裸 FFI；所有外部互操作**必须**收口至 Zone C `port` 边界，经 panic 防火墙拦截异常并将外部返回值染毒为 `Untrusted<T>` | `E-ZON-FFI-IN-ZONE-A` / `E-ZON-FFI-IN-ZONE-B`；通过 `HostAdapterContract`、输入校验与 Shadow Oracle 对账约束残余风险 |
| **`HB-03`** | 硬件物理比特翻转与硅片/微架构故障边界 | `Law 4` | 宇宙射线导致的单粒子翻转（SEU）、内存 ECC 未纠正错误、硅片勘误与电源瞬断属物理硬件故障域，软件形式证明以底层指令集规范执行为前提 | 编译器不宣称软件层可免疫物理比特翻转；对关键持久化与传输状态，依托域分离 SHA-256/BLAKE3 完整性标签、SLSA 溯源与三路 DDC 缩小软件侧 TCB | 硬件 ECC / 冗余副本校验；软件线协议校验失败时确定性转入 `Outcome::Halt`，禁止静默继续执行 |
| **`HB-04`** | 多态递归静态单态化停机截断边界 | `Law 1` | 存在类型参数在递归调用中非均匀扩张的多态递归（Polymorphic Recursion）时，静态类型单态化展开与类型推导等价于停机问题，不可在编译期保证终止 | Phase 1 类型检查器**必须**在结构合一阶段静态检测并拒绝多态递归，以保障全程序零 SMT、亚 50 ms 确定性停机与有限单态代码生成 | `E-TYP-POLY-RECURSION`；要求改写为显式单态代数数据类型或显式装箱/有界状态机，并配合 `DEL-07` 宿主自举链边界 |
| **`HB-05`** | 编译期常量求值预算与静态栈深封顶边界 | `Law 1`, `Law 4` | 任意图灵完备编译期求值与无界递归数据结构无法保证有界资源消耗；Zone A 嵌入式与确定性内核须维持严格物理内存上限 | 编译期常量求值与求解查询受显式燃料/超时预算硬截断；Zone A 静态栈深严格封顶于目标派生静态栈界（`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`，嵌入式默认 `16 KiB` 仅作档位示例，含 `const N` 与外部类型计账），禁止无界递归 ADT | `E-ZON-RECURSIVE-ADT-ZONE-A` 与 `ResourceLimit`；超预算时诚实中止，要求显式收紧上界、迁至 Zone B 堆/竞技场分配或经 `decide("reason")` 标注未决 |
| **`HB-06`** | 宿主机微架构时钟周期与物理延迟不可控边界 | `Law 4` | SIMD 吞吐、ALU 流水线停顿、CPU 缓存未命中、分支预测与操作系统调度抢占取决于宿主机微架构与实时负载，非语言静态语义所能完全固定 | 编译器保证算法渐近复杂度、零分配内存布局、SIMD 通道语义等价与恒定时间（无秘密相关分支/访存）策略，不承诺跨硬件的绝对纳秒墙钟上界 | 借助 `dudect` / 实机微基准与 OS cgroups v2（`DEL-04`）实测校准；逻辑层禁止依赖墙钟执行顺序 |
| **`HB-07`** | 外部网络 RTT、物理时钟漂移与外部规则漂移边界 | `Law 3`, `Law 5` | 广域网往返时延（RTT）、数据包乱序/丢弃、NTP 晶振漂移及外部时区/法币汇率规则变更均属于外部异步物理世界，不受编译器静态控制 | 表层语言永久禁止隐式环境全局时钟调用；外部时间与网络交互唯一经 `port` 与显式 `within d` 因果超时边界进入，并将不确定终态显式暴露为 `Outcome::Cancel` | `Outcome<T, E>` 四态恢复格（`Cancel` 禁自动重试，须经对账）、版本锁定 `ICU4X`/`jiff` TZDB（`DEL-05`）与 Shadow Oracle 合约漂移监控 |
| **`HB-08`** | 对抗畸形输入容错回退与底层侧信道审计边界 | `Law 2`, `Law 4` | 面对对抗性截断、畸形字节流或任意非良构源码，解析器无法凭空恢复未写出的意图；面对底层机器码微架构侧信道，高层类型无法替代二进制级审计 | 物理预检 $\Phi$ 对 Trojan Source Bidi 实施零宽容拒止；语法残缺由 `rowan` 0-panic 确定性回退至 `ErrorNode` 并将错误半径锁入单 `{}` `SyncSet`；底层恒定时间与原子指令交由二进制级审计闭环 | `ErrorNode` 局部恢复、拒绝进入代码生成阶段；底层密码原语与 Zone C 原子操作经 `BINSEC/Rel` 审计（`DEL-10`）与 [`PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md`](./PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md) 约束 |

### 3.2 `HB-01`–`HB-08` 逐条禁止性宣称与合规判据

为便于自动化静态审计与外部文档复核，任何规范、注释或用户文档均不得作出违背以下八项红线的宣称：

1. **`HB-01` 合规判据**：不得宣称 SMT 或抽象解释对任意 `QF_NIA` 表达式完备；任何未证非线性表达式必须存在 `E-VER-NONLINEAR-UNPROVED`、`check` 守卫、`round(...)` 或 `decide("reason")` 四者之一。
2. **`HB-02` 合规判据**：不得宣称 Gift 形式证明可穿透未经建模的外部 C/Rust FFI 内部实现；所有跨越 Zone C 边界的返回值必须保留 `Untrusted<T>` 污点直至显式校验。
3. **`HB-03` 合规判据**：不得宣称纯软件类型系统可防止物理硬件比特翻转或硅片勘误；持久化与网络线协议须显式依赖域分离密码学校验和与 `Outcome::Halt` 失效停机。
4. **`HB-04` 合规判据**：不得在 Phase 1 引入无界多态递归以破坏零 SMT 停机承诺；单态化展开图必须静态无环。
5. **`HB-05` 合规判据**：不得允许无预算上限的编译期宏/常量求值或 Zone A 无界递归 ADT；所有 Zone A 目标函数必须通过目标派生静态栈界（`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`，嵌入式默认 `16 KiB` 仅作档位示例）静态栈深核验。
6. **`HB-06` 合规判据**：不得将算法渐近复杂度或 SIMD 通道等价性混淆为跨微架构绝对物理时延保证；实时硬延迟须结合目标硬件实测。
7. **`HB-07` 合规判据**：不得在纯实体逻辑中读取隐式墙钟或假定外部网络具备同步上界；任何跨 `port` 超时必须显式处理 `Outcome::Cancel`。
8. **`HB-08` 合规判据**：不得将 `rowan` `ErrorNode` 容错恢复产物送入代码生成或证明阶段；不得以源代码层 `Secret<T>` 替代目标二进制级的恒定时间侧信道审计。

### 3.3 `HB-01`–`HB-08` 与 `DEL-01`–`DEL-10` 的正交分工

- **`HB-01`–`HB-08`（诚实边界）**：表征受数学定理或物理定律制约、在任意未来版本中均**不可被软件算法消除**的硬性上限；所有工程机制仅能压缩其暴露面、提供可审计的失效封闭行为或显式升级路径。
- **`DEL-01`–`DEL-10`（显式生态委派）**：表征出于复用优先（Wheel-First）与最小 TCB 原则而刻意委派给成熟外部基础设施的工程职责（如 `rustc`/LLVM 后端、Sigstore/TUF、OS cgroups v2、`ICU4X`/`jiff`、`BINSEC/Rel`），其边界以显式契约版本锁定，不得与数学不可能性混为一谈。

## 4. 编译器 × 验证器 × 优化器 × 反编译器统一可判定性与复杂度总矩阵

### 4.1 四大引擎核心能力总矩阵

为杜绝各子系统边界模糊，下表统一规定 Gift 工具链四大引擎全部核心能力的理论可判定类别、渐近复杂度及超界时的 fail-closed 升级路径。外部仓库语义反编译与提升的详细分层边界见 [`SEMANTIC_LIFTER_BOUNDARY_SPEC.md`](./SEMANTIC_LIFTER_BOUNDARY_SPEC.md) 与 [`EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK.md`](../guides/EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK.md)。

| 子系统 | 核心能力 / 判定问题 | 可判定类别 | 理论复杂度 | 诚实边界与定律锚点 | Fail-Closed 升级路径 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **编译器 · 词法与解析** | 物理预检 $\Phi$、UTF-8/Bidi 检出、0 冲突 LL(1) + Pratt 无损 CST 构建与 88 列格式化 | 确定性线性可判定 | $O(n)$ | `Law 2`, `HB-08` | 非法 Bidi 零宽容拒止；语法畸形确定性收敛至 `ErrorNode`（单 `{}` `SyncSet`），禁止静默跳错进入语义降级 |
| **编译器 · Phase 1 类型与效应** | 双向 Rank-1 HM 合一（Robinson MGU）、效应行、`Qual<T, C, I>` 乘积格、5 项封闭名义协议（RFC-2451）与 `FE-04` 边界检查 | 确定性可判定（零 SMT） | 准线性至多项式 P（工程亚 50 ms；单态递归受限） | `Law 1`, `Law 4`, `HB-04` | 多态递归静态报 `E-TYP-POLY-RECURSION`；缺失边界签名报 `E-TYPE-BOUNDARY-SIGNATURE-REQUIRED`；跨区调用强制显式迁入 Zone B/C |
| **编译器 · 模式与控制流** | Maranget 模式穷尽/冗余矩阵、词法 `with_lease` 精确一次清理、跨挂起 `StaleView<E>` 衰减与增量 Salsa 早停 | 确定性可判定 | P（有界构造子集下实用多项式；最坏决策树指数） | `Law 4`, `HB-05` | 漏匹配输出最小 BHK 反例见证；`when` 守卫保守计入覆盖；租约/闭包逃逸静态拒止（`E-EFF-LEASE-ESCAPE`） |
| **验证器 · Tier 1 静态核** | 区间、`Karr` 仿射、八角形（Octagon）抽象解释、$\mathbb{Z}^7$ 量纲消去、依赖下标与 `QF_IDL`/EUF 校验 | 确定性可判定 | P（$O(n^3)$ 八角形 / 线性量纲与区间） | `Law 1`, `HB-01`, `HB-05` | 超出线性/八角形表达力时不下断言，确定性移交 Tier 2 外部 SMT 求解器 |
| **验证器 · 独立 Wall 2 核验** | `crates/gift-verifier/`（`{syn, sha2}` 纯 SHA-256）对 Rust-0 `.rs` AST、`GFC1 v2` 证明 DAG、证据格 $\sqcap$ 与目标派生静态栈界复验 | 确定性线性可判定 | $O(\lvert P \rvert + \lvert \pi \rvert)$ | `Law 4`, `HB-05` | 任何证书断链、非法指令、循环无界或证据伪升（`E-VER-PROOF-LAUNDERING`）一律硬拒止，零信任回退 |
| **验证器 · Tier 2/3 SMT 求解** | 布尔组合（SAT）、带数组/ADT/线性整数算术（`QF_LIA`/`QF_LRA`）与 Alethe 证书抽取 | NP-complete（SAT / `QF_LIA`） | 最坏指数时间（受硬超时与 `random_seed = 0` 约束） | `Law 1`, `HB-01`, `HB-05` | 超时或无解返回 `SmtQueryResult::Unknown`；要求拆解引理、补 `check` 守卫（降为 `Guarded`）或 `decide("reason")`（降为 `Draft`） |
| **验证器 · 诊断归责（MARCO MUS）** | 冲突约束集的 1-极小不可满足子集（MUS）与最小修正子集（MCS）枚举 | NP-hard（$\Sigma_2^P$ / 多次 NP 预言机调用） | 指数最坏（预算受限增量抽取） | `Law 1`, `HB-05` | 预算耗尽时返回已验证的最小冲突上界并标注截断标志，绝不输出伪反例或内部 IR 泄漏 |
| **验证器 · CHC / 循环不变式** | 约束霍恩子句（CHC）不动点合成、跨模块 Assume–Guarantee 归纳不变式与自动秩函数搜索 | 半可判定（递归可枚举，无停机保证） | 无统一时间上界 | `Law 1`, `HB-01`, `HB-05` | 受硬超时截断；未收敛时要求人类显式书写 `always`/`keep` 不变式、显式 `decreases m` 良基测度或转入外部 Lean 4 证明槽 |
| **验证器 · 非线性算术（`QF_NIA`）** | 一般无界整数多项式约束与非线性费率/乘积不变量判定 | 不可判定（Hilbert 第十问题 / Matiyasevich 定理） | 不可判定 | `Law 1`, `HB-01` | 强制报 `E-VER-NONLINEAR-UNPROVED`；通过有界区间收紧、显式 `round(...)`、运行期 `check` 守卫或 `decide("reason")` 显式升级 |
| **优化器 · 静态优化与布局** | Perceus `rc == 1` 原地复用、SSA 支配分析、死代码/溢出检查擦除、对齐降序 `#[repr(C)]` 与 `core_m0` 双缓冲 | 确定性可判定（保守充分条件） | P（线性至 $O(n \log n)$ / $O(n^2)$ 数据流不动点） | `Law 4`, `HB-06`, `HIR-06`–`HIR-08` | 遵循 [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](../architecture/RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) `§2.4` 三级机械化分诊；保守静态条件或红线门禁不满足时回退至安全拷贝、受检算术或标准布局，严禁破坏行为精化双模拟与 `§6` 人类意图红线 |
| **优化器 · 全局最优代码生成** | 任意程序在所有语义等价变换中的全局最短/最快指令序列与寄存器最优着色 | 寄存器着色为 NP-complete；全局语义等价最优为不可判定（Rice 定理） | NP-complete / 不可判定 | `Law 1`, `Law 4`, `HB-06`, `HIR-05`–`HIR-09` | 归入 [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](../architecture/RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) `§2.4`–`§2.5` `EXPLICIT_HUMAN_CHOICE_OR_LLVM`；算法/布局/ABI/宏观架构权衡留归人类显式选择（`§6`），底层寄存器着色/指令调度与 SIMD 委派宿主机 `rustc`/LLVM（`DEL-01`/`DEL-08`）并由三路 DDC 守门 |
| **反编译器 · 句法/控制流提升** | 外部源语言（Rust/Go/TS/Solidity 等）AST 解析、SSA 控制流重构与确定性机械语法映射 | 确定性可判定 | $O(n)$ 至 P | `Law 2`, `HB-08` | 遇到不可映射的动态反射、裸指针或未定义宏时，静态隔离至 Zone C `port` 封装壳或生成显式 `decide("lift: ...")` 待决洞 |
| **反编译器 · 通用语义等价提升** | 对任意图灵完备外部程序自动反编译为完全等价的纯 Zone A/B Gift 规约并恢复全部隐含业务不变式 | 不可判定（Rice 定理 + 规约–意图鸿沟） | 不可判定 | `Law 1`, `Law 3`, `HB-01`, `HB-02`, `HB-07` | **严禁宣称全自动无损语义反编译**：仅允许受限可判定子集自动提升；其余部分强制封装为 Zone C FFI + `Untrusted<T>`，并通过 `decide("reason")`、外部 SMT/Lean 证据槽与 Shadow Oracle 黑盒差分回放（`GFTREC01`）逐项收口 |

### 4.2 复杂度分层与热路径隔离不变量

1. **交互热路径硬界（$O(n)$ 与多项式 P）**：词法、无损 CST、Phase 1 类型/效应检查与独立 Wall 2 证明复验必须全部落入确定性线性或低阶多项式可判定区，严禁在交互热路径中直接触发 NP-hard、半可判定或不可判定过程。
2. **证书生成与证书复验的非对称解耦**：NP-complete（SAT/`QF_LIA`）、NP-hard（MARCO MUS）与半可判定（CHC）搜索允许运行于受预算限制的非可信前端（Wall 1 / 外部 SMT 进程池），但其输出一律不得直接采信，必须转化为可由 Wall 2 在 $O(\lvert P \rvert + \lvert \pi \rvert)$ 线性时间内独立核验的 `GFC1 v2` 证书。

## 5. 失效封闭升级协议与证据格单调性约束

### 5.1 四级确定性升级阶梯

当任一验证、优化或反编译环节触及 `HB-01`–`HB-08` 或超出复杂度预算时，系统必须沿唯一合法阶梯逐级显式升级，严禁跨级隐匿：

1. **L1 · 显式未决洞（`decide("reason")`）**：将不可判定或欠约束子问题保留在源码中，经证据格交运算 $\sqcap$ 自动将所属单元及其全部传递调用者降级为 `Draft`，阻断任何 `Proven` 发布门禁。
2. **L2 · 显式运行期守卫（`check ... else` / `within d`）**：在无法静态消去非线性约束或外部不确定性时，插入显式运行期检查并映射至 `Outcome<T, E>` 四态恢复格，有效证据等级至多为 `Guarded`（经确定性仿真覆核后可至 `Dst`）。
3. **L3 · 隔离区与外部求解/证明槽（Zone C / 外部 SMT / Lean 4）**：将不透明 FFI、宿主机生态与高阶非平凡证明移出前端热路径与 Wall 2 TCB，分别由 Zone C 防火墙、硬超时外部 SMT（需产出 `GFC1 v2` 证书供 Wall 2 复验）或 Lean 4 机械化证明承接。
4. **L4 · 外部观测与阴影预言机（Shadow Oracle / `GFTREC01` 对账）**：针对 `Law 3` 外部世界漂移与不可判定反编译边界，以生产流量录制重放、多方账本对账与人工主权审批（HITL）兜底，并在审计台账中永久保留残余风险记录。

### 5.2 证据反伪升与零循环信任红线

- **禁止 `Unknown` 静默转 `Valid`**：任意 SMT 超时、CHC 不收敛、MARCO 预算截断或反编译未闭合均属于失效封闭终止态，必须产出对应诊断码并维持保守证据等级。
- **禁止 `Cancel`/`Halt` 降格重试**：受 `Law 5` 约束，`Outcome::Cancel`（可能已部分提交）与 `Outcome::Halt`（不可恢复故障）永久禁止自动重试或降格为 `Outcome::Fail`。
- **禁止循环信任证明闭环**：受 `Law 3` 与 `Law 4` 约束，任何由 LLM 或启发式代理生成的提案、引理或反编译结果均须独立通过 Wall 2 `GFC1 v2` 复验或人类显式审批，不得以生成方自检替代独立核验。

## 6. 九条人类意图红线宪法（Complete 9 Human-Intent Red Lines · `HIR-01`–`HIR-09`）

本节确立全仓唯一的**九条人类意图红线（`HIR-01`–`HIR-09`）**规范真源，由 5 条既有核心意图红线（`HIR-01`–`HIR-05`）、3 条 Rust-0 工程红线（`HIR-06`–`HIR-08`）与 1 条宏观架构拓扑红线（`HIR-09`）共同构成。凡落入 `HIR-01`–`HIR-09` 的语义与权衡决策，均属于**不可由编译器静默机械化替代的人类主权边界**；所有架构与代码生成文档（含 [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](../architecture/RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) 与 [`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](../architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md)）均**必须**引用本节，不得另行复写红线主表。

### 6.1 规范定位与 `Gift68` 可派生机械税的对偶关系

在 [`Gift68_TargetDerivedSyntaxQuotient.lean`](../../proofs/lean4/Gift/Frontend/Gift68_TargetDerivedSyntaxQuotient.lean) 建立的观测商分解下，编译器机械化边界严格呈对偶闭合：

- **可消除机械税域（必须机械化）**：`Gift68` 形式化的 11 项零条件熵 `DerivableTax`（详见 [`ARCHITECTURE_STANDARD.md`](../architecture/ARCHITECTURE_STANDARD.md) `§1.4`），属于目标纤维冗余，编译器**必须**自动综合消除。
- **人类意图红线域（严禁静默机械化）**：`HIR-01`–`HIR-09` 覆盖不可约领域语义、物理访问权衡、失败可观测性、跨版本契约稳定性与宏观架构演化拓扑；若编译器在缺乏显式人类声明或可验证门禁的前提下擅自改写，即构成对 `Law 1`、`Law 3`、`Law 4` 或 `Law 5` 的实质违背。

### 6.2 九条人类意图红线唯一权威总表（`HIR-01`–`HIR-09`）

| 红线编号 | 规范名称 | 锁定分组 | 定律与诚实边界锚点 | 严禁静默机械化行为（MUST NOT） | 强制显式表层或契约出口（MUST） |
| :---: | :--- | :---: | :---: | :--- | :--- |
| **`HIR-01`** | **领域数据结构、状态跃迁与物理/货币量纲**（Domain Model, Transitions & Units） | 既有 5 条 | `Law 3`, `Gift68` | 严禁编译器擅自合并/改写领域类型边界、虚构状态机跃迁（`<-`/`+=`/`-=`）或抹平物理/货币量纲差异。 | 唯一由人类通过 `type`、`unit`、`design` 与显式状态跃迁声明。 |
| **`HIR-02`** | **领域不变式、守恒律与数值舍入策略**（Invariants, Conservation & Rounding Policy） | 既有 5 条 | `Law 1`, `Law 3`, `HB-01` | 严禁静默选定舍入模式（如默认向零/银行家舍入）、放宽 `always`/`keep`/`never` 或在无 Wall 2 证明时将受检算术降级为环绕/饱和。 | 须显式书写不变式、`round(x, mode)` 舍入策略或持有效 `VerifiedRange` 证书。 |
| **`HIR-03`** | **效应权限、三区隔离与安全/污点边界**（Effects, Zones & Security/Authority） | 既有 5 条 | `Law 3`, `Law 4`, `HB-02` | 严禁静默扩大 `! Effect` 权限集、跨 Zone A/B/C 自动迁移代码、剥离 `Untrusted<T>`/`Secret<T>` 污点或绕过 HITL 审批阈值。 | 须通过显式 `! Effect`、`port`、`HostAdapterContract` 与 `HumanApprovalToken` 声明。 |
| **`HIR-04`** | **分布式协调、超时与四态恢复语义**（Coordination, Timeouts & Outcome4 Recovery） | 既有 5 条 | `Law 5`, `HB-07` | 严禁对 `Outcome::Cancel`/`Halt` 静默自动重试、凭空捏造 `within d` 超时上界或注入隐式墙钟读取。 | 须显式声明 `within d` 因果超时，并对 `Outcome<T, E>` 四态分别编写对账或终止分支。 |
| **`HIR-05`** | **算法级语义等价替换与不可判定证明义务**（Algorithm Choice & Undecidable Proofs） | 既有 5 条 | `Law 1`, `HB-01`, `HB-04` | 严禁以不同渐近复杂度或行为特征的算法静默替换原实现，严禁擦除 `decide("reason")` 或将 `Unknown` 伪升为 `Proven`。 | 须由人类显式选择算法、拆解引理、保留 `decide("reason")` 或通过 `by` 槽委托 Lean 4 证明。 |
| **`HIR-06`** | **访问模式与内存布局权衡**（Access-Pattern / Layout Trade-off） | **Rust-0 3 条** | `Law 4`, `HB-06` | 严禁静默将 `AoS` 翻转为 `SoA`、静默变更容器/索引访问拓扑（如 `BTreeMap` / `SmallLinearMap` / 稠密数组互换）、静默执行改变内存占用与缓存带宽帕累托前沿的 SIMD 分块或盲目施加 `align(64)` 填充。 | 访问模式与缓存行权衡须由人类显式选择，或严格限定于满足 `[limits.rust0_mechanization]` 的私有非 ABI 类型并经 PGO/BOLT 门禁显式启用。 |
| **`HIR-07`** | **失败点可见性**（Failure-Point Visibility） | **Rust-0 3 条** | `Law 3`, `Law 5`, `HB-07` | 严禁静默吞并、重排、合并或隐藏源码中可观测的失败点、早退点、可失败分配或取消边界（`?`、`check ... else`、`within d`、`Outcome`），严禁将可失败操作降级为静默 panic/`.unwrap()`。 | 每个可观测失败点必须在生成代码与诊断跨度（`GFTSPAN2`）中保持一一可见，错误路径显式落入 `Result`/`Outcome` 并标注 `#[cold]`。 |
| **`HIR-08`** | **公共 SemVer 与 ABI 稳定性**（Public SemVer / ABI Stability） | **Rust-0 3 条** | `Law 3`, `Law 4`, `HB-02`, `DEL-01` | 严禁静默重排导出 `pub`/`port` 的 `#[repr(C)]` 字段顺序、变更公开枚举判别值（`#[repr(u8)]`）、静默将公开函数提升为 `pub const fn`（形成不可逆 SemVer 承诺）或漂移 `GFI1.sig_hash` / `GFCBOR1` 线协议标签与墓碑。 | 公共符号签名、ABI 布局、线协议标签与 `pub const fn` 承诺均须显式锁定于源码/`port` 契约与 `GFI1` 接口哈希，受 SemVer 兼容性门禁保护。 |
| **`HIR-09`** | **宏观架构与演进拓扑权衡**（Macro Architecture & Evolution Topology Trade-off） | **宏观架构锁定** | `Law 3`, `Law 5`, `HB-07` | 严禁编译器静默猜测或自动切换事件溯源（Event Sourcing）与 CRUD 持久化模型、CQRS 读写分离边界、Saga 补偿拓扑、同步 RPC 与异步消息代理、单体静态分发与开放动态插件 ABI，或擅自裁决 CAP/Conway 一致性与部署边界权衡。 | 宏观架构拓扑、部署边界与一致性模型须由人类显式通过 `port`、模块/包边界、`design`/Saga 显式补偿流与外部协议契约声明（详见 [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](../architecture/RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) `§2.5`）。 |

### 6.3 面向 Rust-0 代码生成与宏观架构的硬门禁（`HIR-06`–`HIR-09`）与 `[limits.rust0_mechanization]`

面向 Rust-0 代码生成后端与架构映射层（[`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](../architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md) 与 [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](../architecture/RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) `§2.4`–`§2.5`），`HIR-06`–`HIR-09` 实施以下不可旁路的 RFC 2119 工程门禁：

1. **访问模式与布局门禁（`HIR-06`）**：编译器 **MUST NOT** 在无显式人类声明或 PGO 门禁授权下，对结构体/集合静默实施 `AoS -> SoA` 转置、SIMD 分块重写或盲目 `#[repr(C, align(64))]` 膨胀；私有非 ABI 类型的受控缓存行重排 **MUST** 受 `gift.toml [limits.rust0_mechanization]` 预算与显式开关约束，并在超界时失效封闭回退至自然对齐降序布局。
2. **失败点可见性门禁（`HIR-07`）**：所有代码生成优化遍（含借用消除、迭代器融合、错误降级与常量折叠）**MUST** 保持全部可观测失败点、早退顺序与 `Outcome<T, E>` 变体语义不变，**MUST NOT** 静默吸收、重排或合并跨副作用边界的失败点。
3. **公共 SemVer/ABI 稳定性门禁（`HIR-08`）**：所有 `pub` / `port` 导出类型与函数 **MUST** 冻结其 ABI 布局与签名的语义承诺；编译器 **MUST NOT** 对公开导出函数静默添加 `pub const fn`（仅私有内部纯函数或显式声明的 `const` 公开接口允许提升），亦 **MUST NOT** 对公开 `#[repr(C)]` 结构体实施字段重排或对公开枚举静默变更判别式映射。
4. **宏观架构拓扑门禁（`HIR-09`）**：编译器 **MUST NOT** 在源码与 `port` 契约之外静默推断或重写 Event Sourcing / CRUD 形态、CQRS 读写模型切分、Saga 补偿路径、同步直调与异步队列边界、封闭静态分发与开放动态插件 ABI，或隐式弱化强一致性为最终一致性。
5. **机械化配置锚点（`gift.toml [limits.rust0_mechanization]`）**：所有属于 `GATED_MECHANIZE` 的可调预算与显式授权开关（如 `allow_private_cache_affinity_pack`、`max_align_padding_ratio`、`allow_private_const_fn_promotion`、`pgo_profile_required_for_soa`）**SHALL** 统一收口于项目级 `gift.toml [limits.rust0_mechanization]`（遵循零硬编码魔数原则），默认全部采用保守失效封闭值。

## 知识图谱关联边

- `[refines]` $\to$ [`00_CONSTITUTION_AND_NUMBERS.md`](./00_CONSTITUTION_AND_NUMBERS.md)
- `[refines]` $\to$ [`PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)
- `[refines]` $\to$ [`SEMANTIC_LIFTER_BOUNDARY_SPEC.md`](./SEMANTIC_LIFTER_BOUNDARY_SPEC.md)
- `[refines]` $\to$ [`M4_SEMANTICS_TYPES_PROOFS.md`](./M4_SEMANTICS_TYPES_PROOFS.md)
- `[refines]` $\to$ [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](./RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)
- `[refines]` $\to$ [`PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md`](./PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md)
- `[coordinates_with]` $\to$ [`EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK.md`](../guides/EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK.md)
- `[coordinates_with]` $\to$ [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](../architecture/RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md)
- `[coordinates_with]` $\to$ [`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](../architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md)
- `[projects_to]` $\to$ [`MASTER_STATUS_TABLE.md`](../MASTER_STATUS_TABLE.md)
- `[proved_by]` $\to$ [`Gift41_HaltingRiceDiagonalizationLaw1.lean`](../../proofs/lean4/Gift/Core/Gift41_HaltingRiceDiagonalizationLaw1.lean)
- `[proved_by]` $\to$ [`Gift59_ParetoOptimalityFoundations.lean`](../../proofs/lean4/Gift/Core/Gift59_ParetoOptimalityFoundations.lean)
- `[proved_by]` $\to$ [`Gift21_AiAgentUntrustedPolicyGate.lean`](../../proofs/lean4/Gift/Security/Gift21_AiAgentUntrustedPolicyGate.lean)
- `[proved_by]` $\to$ [`Gift37_VarianceSubtypingInvariance.lean`](../../proofs/lean4/Gift/Core/Gift37_VarianceSubtypingInvariance.lean)
- `[proved_by]` $\to$ [`Gift02_Wall2Gfc1Kernel.lean`](../../proofs/lean4/Gift/Wall2/Gift02_Wall2Gfc1Kernel.lean)
- `[proved_by]` $\to$ [`Gift42_CapTheoremAndBft3fPlus1Law5.lean`](../../proofs/lean4/Gift/Distributed/Gift42_CapTheoremAndBft3fPlus1Law5.lean)
