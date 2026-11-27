# Gift 形式化验证工程（Lean 4.36.0）

本目录包含 Gift 语言、编译器、运行时及分布式与安全子系统的机械化形式证明，基于 Lean 4.36.0 内核完成类型检查与公理白名单审计。所有证明模块统一挂接于顶层伞形入口 [`lean4/Gift.lean`](lean4/Gift.lean)，全部模块的实时数量、逐模块定理计数、规范映射与 `sorry` 审计结果均以自动生成的单一事实源 [`THEOREM_INDEX.md`](./THEOREM_INDEX.md) 为准。

## 1. Top 10 皇冠定理速查表（特征 → 主定理符号 → 直达源码）

下表列出本证明套件的核心代表定理，供外部形式化方法研究者在 30 秒内定位关键机检结论与源码实现（完整模块列表与实时定理计数见 [`THEOREM_INDEX.md`](./THEOREM_INDEX.md)）：

| 编号 | 核心语言/系统特征 | 主定理符号 | 直达 `.lean` 源码 |
| :---: | :--- | :--- | :--- |
| `Gift01` | 核心演算 $\lambda_{\text{Gift}}$ 类型健全性（进展性与保持性） | `GiftCore.progress`、`GiftCore.preservation`、`GiftCore.multi_step_soundness` | [`Gift01_CoreSoundness.lean`](lean4/Gift/Core/Gift01_CoreSoundness.lean) |
| `Gift02` | Wall 2 三原语 GFC1 证明检查内核健全性与线性步长 | `GiftWall2Gfc1.verifyProof_sound`、`verifyProof_unsat_sound`、`verifyProof_linear_steps` | [`Gift02_Wall2Gfc1Kernel.lean`](lean4/Gift/Wall2/Gift02_Wall2Gfc1Kernel.lean) |
| `Gift05` | 持久化 CPS 崩溃恢复双模拟与 Outbox/Saga 原子性 | `crash_recovery_bisimulation`、`outbox_atomic_invariant`、`saga_compensation_restores_state` | [`Gift05_PersistedCpsCrashBisim.lean`](lean4/Gift/Semantics/Gift05_PersistedCpsCrashBisim.lean) |
| `Gift07` | 信息流控制（IFC/TINI）与恒定时间执行等价性 | `Gift.Security.Mode3.tini_noninterference`、`constant_time_trace_equiv` | [`Gift07_SecurityIfcTiniConstantTime.lean`](lean4/Gift/Security/Gift07_SecurityIfcTiniConstantTime.lean) |
| `Gift14` | 完整 44 产生式 LL(1) 文法预测分析表无冲突性 | `Gift14.Complete44LL1Grammar.grammar_ll1_predict_unique`、`ll1_predict_table_at_most_one` | [`Gift14_Complete44LL1Grammar.lean`](lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean) |
| `Gift28` | Maranget 模式匹配矩阵完备性与决策树编译等价性 | `Gift28.maranget_exhaustiveness_sound`、`dtree_compilation_equiv`、`dtree_exhaustive_never_fails` | [`Gift28_MarangetPatternMatrixSoundness.lean`](lean4/Gift/Frontend/Gift28_MarangetPatternMatrixSoundness.lean) |
| `Gift42` | 分布式系统第五定律（CAP、BFT $3f+1$ 下界与 FLP 不可能性） | `Gift42.CapTheoremAndBft3fPlus1Law5.cap_theorem_impossibility`、`bft_safety_no_conflicting_commits`、`flp_async_consensus_impossible` | [`Gift42_CapTheoremAndBft3fPlus1Law5.lean`](lean4/Gift/Distributed/Gift42_CapTheoremAndBft3fPlus1Law5.lean) |
| `Gift48` | `G-17` 端到端全栈保义融合主定理及非空具体实例化 | `Gift48.gift_whole_stack_end_to_end_theorem`、`Gift48.concrete_stack_end_to_end_safe` | [`Gift48_EndToEndWholeStackFusion.lean`](lean4/Gift/Integration/Gift48_EndToEndWholeStackFusion.lean) |
| `Gift64` | 16 单元四跳全链与无限空间 $\forall L$ 全域 Pareto 联合主定理 | `Gift.Grand16Cell.grand_16cell_full_chain_and_pareto_master`、`grand_full_boundary_and_self_hosting_closure` | [`Gift64_Grand16CellAndParetoMasterTheorem.lean`](lean4/Gift/Integration/Gift64_Grand16CellAndParetoMasterTheorem.lean) |
| `Gift65` | `Rust-0` 零开销运行时速度无限空间全域 Pareto 最优性 | `Gift.Rust0SpeedPareto.rust0_speed_pareto_master`、`universal_rust0_speed_pareto_undominated` | [`Gift65_Rust0SpeedPareto.lean`](lean4/Gift/Integration/Gift65_Rust0SpeedPareto.lean) |
| `Gift66` | 优化器 / LSP / DMA / ABI 联合健全性（扩展槽位） | *待并入（当前工作树尚未提交 `Gift66*.lean`）* | 见 [`THEOREM_INDEX.md`](./THEOREM_INDEX.md) 实时索引 |

## 2. 7 域严格无环分层架构（DAG）

证明套件位于 `proofs/lean4/Gift/`，按三层依赖方向划分为 7 个正交验证域，满足严格无环分层关系：

`Core` $\leftarrow$ `{ Frontend, Semantics, Distributed, Security, Wall2 }` $\leftarrow$ `Integration`

> **零跨域循环保证**：全域 Pareto 偏序与选择性控制基础模块 [`Gift59_ParetoOptimalityFoundations.lean`](lean4/Gift/Core/Gift59_ParetoOptimalityFoundations.lean) 归置于 `Core/` 基础层，中层 5 域仅单向依赖 `Core/`，顶层 `Integration/` 仅单向汇聚中层与基础层，从而在结构上保证 7 个验证域之间 0 循环依赖。

| 分层 | 验证域 | 域聚合入口 | 核心证明范围 | 实时模块与定理数 |
| :---: | :--- | :--- | :--- | :--- |
| L0 基础层 | **Core** | [`Gift/Core.lean`](lean4/Gift/Core.lean) | 核心演算类型健全性、MVS-2A 非词法借用与 Perceus 复用、协议一致性、逻辑关系强规范化、分离逻辑框架规则、停机/Rice 不可判定性（`Gift41`）、参数多态性、线性/仿射会话对偶，以及 `G-20` 无限空间全域 Pareto 偏序基础（[`Gift59`](lean4/Gift/Core/Gift59_ParetoOptimalityFoundations.lean)，保证 7 域零环依赖） | 见 [`THEOREM_INDEX.md`](./THEOREM_INDEX.md#域分布汇总) |
| L1 专题层 | **Frontend** | [`Gift/Frontend.lean`](lean4/Gift/Frontend.lean) | 44 产生式 LL(1)/LL(2) 文法无歧义性、Maranget 模式矩阵完备性、双向类型统一（MGU）、表面语法繁化、Shannon 编码下界，以及 Hop 1 全域 $\forall L$ Pareto 最优性（`Gift60`） | 见 [`THEOREM_INDEX.md`](./THEOREM_INDEX.md#域分布汇总) |
| L1 专题层 | **Semantics** | [`Gift/Semantics.lean`](lean4/Gift/Semantics.lean) | 代数效应行多态与处理器安全、持久化 CPS 崩溃双模拟、`TotalF64` 与定点数/量纲安全、`RelPlan` 与 DBSP 增量视图、编译遍模拟与 SSA、Salsa 缓存等价、`gift-vm` 燃料终止性，以及 Hop 2 全域 $\forall L$ Pareto 最优性（`Gift61`） | 见 [`THEOREM_INDEX.md`](./THEOREM_INDEX.md#域分布汇总) |
| L1 专题层 | **Distributed** | [`Gift/Distributed.lean`](lean4/Gift/Distributed.lean) | CALM/MPST 与分布式锁、结构化并发取消与 DST、良基活性与公平性、Escrow/CRDT 零协调安全、Raft 法定人数安全、CAP/BFT/FLP 下界（`Gift42`）、逻辑/向量时钟与原子守恒，以及 Hop 3 全域 $\forall L$ Pareto 最优性（`Gift62`） | 见 [`THEOREM_INDEX.md`](./THEOREM_INDEX.md#域分布汇总) |
| L1 专题层 | **Security** | [`Gift/Security.lean`](lean4/Gift/Security.lean) | 信息流控制（IFC/TINI）与恒定时间执行、供应链能力沙箱、Zone C FFI 防火墙、AI 代理策略门禁、Zanzibar ReBAC、`ObsSafe` 可观测性防泄露与 BLAKE3 Merkle/SLSA 绑定 | 见 [`THEOREM_INDEX.md`](./THEOREM_INDEX.md#域分布汇总) |
| L1 专题层 | **Wall2** | [`Gift/Wall2.lean`](lean4/Gift/Wall2.lean) | Wall 2 三原语 GFC1 证明检查内核、非线性多面体锥与区间证书、MARCO MUS、Knaster-Tarski CHC 不动点、`Rust-0` 证据格单调性，以及 Hop 4 机器执行与双墙 TCB 分离全域 $\forall L$ Pareto 最优性（`Gift63`） | 见 [`THEOREM_INDEX.md`](./THEOREM_INDEX.md#域分布汇总) |
| L2 集成层 | **Integration** | [`Gift/Integration.lean`](lean4/Gift/Integration.lean) | 跨特性正交兼容、四轨道统一支柱、范式边界闭环、16 单元组合融合、`G-17` 端到端全栈保义（`Gift48`）、`G-18` ADR-071 统一 v3 闭环（`Gift58`）、16 单元四跳全链与全域 Pareto 联合主定理（`Gift64`）以及 `Rust-0` 速度全域 Pareto 最优性（`Gift65`） | 见 [`THEOREM_INDEX.md`](./THEOREM_INDEX.md#域分布汇总) |

## 3. 全域 Pareto 证明方法论与可信计算基（TCB）

1. **无限空间全域量化（$\forall L$）而非有限评分表**：`Gift59`–`Gift65` 的核心 Pareto 定理均以选择性控制（Selective Control，即人类仅声明必要领域意图与不变式，编译器自动推断内存、并发、持久化与证明搜索等机械细节）及形式化不可能性定理为可行域约束，证明在全部可行语言设计空间中不存在严格 Pareto 支配者；主定理不依赖有限竞品集合的手工评分表。
2. **形式化结论与实证假设的严格区分**：本套件机械化证明的范畴严格限定为给定形式化公理与不可能性下界下的逻辑健全性、可判定边界及多目标前沿非支配性；涉及人类认知负荷、工程迁移成本或大语言模型生成准确率等经验性指标，均需通过独立实证基准评估，不作为形式证明前提。
3. **最小 TCB 与公理白名单审计**：本工程的最小可信计算基限定为 Lean 4.36.0 校验内核及三项标准公理：`propext`、`Classical.choice` 与 `Quot.sound`。[`lean4/lakefile.toml`](lean4/lakefile.toml) 全局启用 `autoImplicit = false`、`relaxedAutoImplicit = false` 与 `warningAsError = true`，严禁任何 `sorry`、`admit`、`unsafe`、`partial` 或自定义 `axiom`。公理审计入口 [`lean4/Audit/AxiomCheck.lean`](lean4/Audit/AxiomCheck.lean) 对全部证明模块中的所有声明执行传递公理白名单扫描，并对以下顶层主定理显式输出 `#print axioms`：
   - `Gift.Pareto.giftOptimal_universal_pareto_optimal` 与 `Gift.Pareto.giftOptimal_no_feasible_dominator`（`G-20` 全域 Pareto 前沿）
   - `Gift.Hop1.hop1_g04_pareto_optimal`、`Gift.Hop2.hop2_g08_pareto_optimal`、`Gift.Hop3.hop3_g12_pareto_optimal` 与 `Gift.Hop4.hop4_g16_pareto_optimal`（四跳全域 Pareto 最优性）
   - `Gift48.gift_whole_stack_end_to_end_theorem`、`Gift48.concrete_stack_end_to_end_safe`（`G-17` 全栈融合）与 `Gift58_UnifiedV3ClosureAndSoundness.*`（`G-18` v3 闭环）
   - `Gift.Grand16Cell.grand_16cell_full_chain_and_pareto_master`（`Gift64` 16 单元四跳全链与全域 Pareto 联合主定理）
   - `Gift.Rust0SpeedPareto.rust0_speed_pareto_master` 与 `Gift.Rust0SpeedPareto.universal_rust0_speed_pareto_undominated`（`Gift65` `Rust-0` 运行时速度全域 Pareto 主定理）

## 4. 经典形式化理论对标矩阵（零外部依赖纯 Lean 4 独立内核）（Standing on Giants / Zero-Reinvention Proof Policy）

Gift 形式化验证工程遵循“零重复造轮子（Zero-Reinvention Proof Policy）”原则：凡通用数学结构、SMT 证明核验协议、编译语义仿真范式、分离逻辑框架、分布式共识验证架构与增量计算代数中已有权威机检成果，本工程均直接引用或承接其理论边界，仅在 `proofs/lean4/Gift/` 内对 **Gift 独有的语言边界、双墙 TCB 约束与无限设计空间全域 Pareto 定理** 实施机检证明。

| 外部体系 / 经典成果 | 上游来源 | 复用理论与工程基础 | Gift 独有边界机检范围 | 对应 Gift 模块 |
| --- | --- | --- | --- | --- |
| **Mathlib4**（含 **Batteries**） | [leanprover-community/mathlib4](https://github.com/leanprover-community/mathlib4)、[`Mathlib.Order.Minimal`](https://leanprover-community.github.io/mathlib4_docs/Mathlib/Order/Minimal.html)、[leanprover-community/batteries](https://github.com/leanprover-community/batteries) | 偏序（`PartialOrder`）、格论（`Lattice`）、极小/极大元（`Order.Minimal`）与通用 Lean 4 数据结构及证明策略基础 | 仅机检 Gift 选择性控制可行域建模、五项不可能性下界耦合与无限空间 $\forall L$ Pareto 非支配性定理，不重复形式化通用序论与格论库 | [`Gift59`](lean4/Gift/Core/Gift59_ParetoOptimalityFoundations.lean)–[`Gift64`](lean4/Gift/Integration/Gift64_Grand16CellAndParetoMasterTheorem.lean) |
| **lean-smt** & **Carcara** | [ufmg-smite/lean-smt](https://github.com/ufmg-smite/lean-smt)、[ufmg-smite/carcara](https://github.com/ufmg-smite/carcara) | Lean 4 至 SMT 求解器的目标卸载与证明重构策略（`lean-smt`），以及独立 Rust 实现的 Alethe SMT 证明核验与细化器（`Carcara`） | 复用 Alethe 证书格式与外部校验器分离架构，仅对 Wall 2 三原语 GFC1 校验内核健全性、证据格单调防伪升及 Zone C 防火墙边界进行机检 | [`Gift02`](lean4/Gift/Wall2/Gift02_Wall2Gfc1Kernel.lean)、[`Gift63`](lean4/Gift/Wall2/Gift63_Hop4_MachineWall2ParetoAndFullChain.lean) |
| **CompCert** / **Vellvm** | [CompCert](https://compcert.org/)（[absint/compcert](https://github.com/absint/compcert)）、[Vellvm](https://vellvm.github.io/vellvm/)（[vellvm/vellvm](https://github.com/vellvm/vellvm)） | 编译遍前向/后向语义保持仿真（Simulation Diagram）框架与 IR 操作语义形式化方法 | 沿用经典编译器仿真证明结构，仅对 Gift 多遍降级流水线、SSA 支配树与活跃性分析保义及六层端到端全栈融合定理进行机检 | [`Gift10`](lean4/Gift/Semantics/Gift10_CompilerPassSimulation.lean)、[`Gift45`](lean4/Gift/Semantics/Gift45_SsaDominanceAndLivenessPass.lean)、[`Gift48`](lean4/Gift/Integration/Gift48_EndToEndWholeStackFusion.lean) |
| **Iris** | [Iris Project](https://iris-project.org/) | 高阶并发分离逻辑、资源代数与框架规则（Frame Rule）所有权推理体系 | 承接分离逻辑局部性公理框架，仅对 Gift MVS-2A 非词法借用、Perceus 内存复用与堆局部性边界进行机检 | [`Gift39`](lean4/Gift/Core/Gift39_SeparationLogicFrameRule.lean) |
| **IronFleet** / **Verdi** | [IronFleet](https://github.com/microsoft/Ironclad/blob/main/ironfleet/README.md)、[Verdi](https://github.com/uwplse/verdi)（[verdi-raft](https://github.com/uwplse/verdi-raft)） | 分布式状态机精化、网络故障变换（Verified System Transformers）及 Raft/共识安全与 FLP/CAP 不可行性归约架构 | 复用分布式状态机与分区归约范式，仅对 Gift 多数派法定人数交集、CAP/BFT $3f+1$ 下界、`Outcome4` 重试安全与 Hop 3 Pareto 边界进行机检 | [`Gift30`](lean4/Gift/Distributed/Gift30_QuorumConsensusRaftSafety.lean)、[`Gift42`](lean4/Gift/Distributed/Gift42_CapTheoremAndBft3fPlus1Law5.lean)、[`Gift62`](lean4/Gift/Distributed/Gift62_Hop3_LoweringDistributedParetoAndFullChain.lean) |
| **DBSP** | [DBSP (VLDB 2023)](https://www.vldb.org/pvldb/vol16/p1601-budiu.pdf)、[Feldera](https://github.com/feldera/feldera) | 流式增量视图维护（IVM）理论、$\mathbb{Z}$-Set 交换群代数与离散微分/积分互逆定理 | 直接承接 $\mathbb{Z}$-Set 群同态代数定义，仅对 Gift 关系查询计划与增量视图维护算子在 Gift 类型语义下的同态边界进行机检 | [`Gift25`](lean4/Gift/Semantics/Gift25_DbspIncrementalViewZSet.lean) |

**工具链与离线构建对齐策略**：

1. **工具链版本锁定**：[`lean4/lean-toolchain`](lean4/lean-toolchain) 统一锁定为 `leanprover/lean4:v4.36.0`（上游发布见 [leanprover/lean4/releases](https://github.com/leanprover/lean4/releases)）；`Batteries`、`Mathlib4` 与 `lean-smt` 的上游仓库地址与版本锚点以规范注释登记于 [`lean4/lakefile.toml`](lean4/lakefile.toml)。
2. **核心离线构建与外部桥接分离**：为保持全部核心证明模块与 `Audit.AxiomCheck` 的最小内核 TCB、离线零下载快速构建及 `scripts/check_pareto_16cell.py` 静态导入门禁稳定，[`lean4/lakefile.toml`](lean4/lakefile.toml) 默认仅激活独立的 `Gift` 与 `Audit` 目标，不向核心 `.lean` 文件引入外部网络依赖；外部 Rust 校验器（如 `Carcara`）通过 Wall 2 证书文件接口在进程外桥接，不进入 Lean 4 内核 TCB。

## 5. 构建与全量审计命令

```bash
# 构建全部证明模块
cd proofs/lean4 && lake build

# 运行内核公理白名单审计与关键主定理公理打印
cd proofs/lean4 && lake exe axiom-check

# 执行仓库级零 sorry 门禁脚本（scripts/verify_lean_zero_sorry.sh）
bash scripts/verify_lean_zero_sorry.sh
```

## 形式化证明边界与验证范围

为确保外部评审者与工程团队对本证明套件的保障边界有清晰、诚实的认知，以下明确区分 **当前 68 模块 Lean 4 套件已机检证明的结论** 与 **尚未覆盖的后续工作**：

- **当前已机检证明的范围（68 模块 Lean 4.36.0 套件）**：
  - **抽象语言元理论与类型/效应健全性**：覆盖核心演算 $\lambda_{\text{Gift}}$ 进展性与保持性（`Gift01`）、MVS-2A 非词法借用与 Perceus/分离逻辑框架、代数效应行多态与处理器安全、LL(1)/LL(2) 文法无歧义性与 Maranget 模式矩阵完备性等抽象语义性质。
  - **Wall 2、安全与分布式代数健全性**：覆盖 Wall 2 三原语 GFC1 校验内核与证据格单调性（`Gift02`、`Gift63`、`Gift67`）、IFC/TINI 与隔离边界、分布式一致性的代数与不可能性结论（CALM/MPST、Raft 法定人数、CAP/BFT $3f+1$/FLP 下界、DBSP $\mathbb{Z}$-Set）以及无限空间 $\forall L$ 选择性控制 Pareto 非支配性（`Gift59`–`Gift65`）。
  - **零逃逸门禁与最小 TCB**：全部 68 个模块均满足 `0 sorry`、`0 admit`、`0 unsafe`、`0 partial` 与 `0` 自定义 `axiom`，传递公理严格限定于 Lean 4 标准 TCB（`propext`、`Classical.choice`、`Quot.sound`），并由 `Audit.AxiomCheck`（含声明数下限守卫）强制验证。
- **尚未覆盖的边界与后续路线（Future Work）**：
  - **62 个独立专题模块的单一共享 IR 统一**：当前套件中 62 个专题模块采用各自自包含的抽象语法与状态机定义以保持证明解耦，尚未全部归并到单一共享中间表示（Single Shared IR）之上；跨层性质目前通过集成模块（如 `Gift48`、`Gift58`、`Gift64`）在抽象接口层面桥接。
  - **编译器二进制与运行时的 Rust 级提取 / 翻译验证**：Lean 4 证明刻画的是抽象语义模型（例如 `Gift23` 采用无界 `Int` 与 `Nat` 寄存器索引），尚未对 `crates/` 中的 Rust 编译器二进制或运行时实现（如 `crates/gift-vm` 额外实施的有界 `i128` 溢出检查 `VmOutcome::ArithmeticOverflow` 与 `u16` 寄存器边界）完成代码提取（Extraction）或逐遍翻译验证（Translation Validation）；Rust 实现与形式规范之间的对齐目前依赖测试套件、属性模糊测试与 CI 静态门禁保障。

## 6. Lean 4 ↔ Rust 机械化黄金测试向量桥接契约

为在抽象形式化证明与具体 Rust 运行时实现之间建立可重复审计的确定性对齐桥接，本仓库在 `Audit/` 审计层与 conformance 测试集之间约定了如下黄金测试向量契约：

- **Lean 4 权威向量定义与导出**：[`lean4/Audit/GoldenVectors.lean`](lean4/Audit/GoldenVectors.lean)（位于 `Audit/` 目录而非 `Gift/` 叶子库，零 `sorry`、零自定义 `axiom`）基于 `Gift23`（VM 算术、控制流、燃料耗尽与 PC 越界）、`SharedKernelIr`（有界 `i128::MAX`/`i128::MIN` 溢出与截断除法/取余边界）及 `Gift02`（Wall 2 GFC1 合法与非法演绎步）定义 30 组标准黄金向量，并通过 `Gift.Audit.GoldenVectors.renderGoldenVectorsJson : String` 导出规范 JSON。
- **确定性黄金向量载荷**：[`../tests/conformance/lean_rust_golden_vectors.json`](../tests/conformance/lean_rust_golden_vectors.json) 存储与 `Audit/GoldenVectors.lean` 逐字段一致的 30 组向量（`GV-01`–`GV-30`），每条包含 `vector_id`、`lean_module`、`init_fuel`、`program`、`wall2_step`、`expected_outcome`、`expected_value`（128 位十进制字符串以防精度损失）与 `expected_steps`。
- **Rust `gift-vm` 端到端一致性校验**：[`../crates/gift-vm/tests/lean_golden_parity_e2e.rs`](../crates/gift-vm/tests/lean_golden_parity_e2e.rs)（`#![forbid(unsafe_code)]`，零 `HashMap`/`HashSet`，零 `#[allow(...)]`）读取该 JSON 载荷，对每组向量执行 `GFVM1` 二进制往返编解码、`gift_vm::vm_run` 实际执行及 Wall 2 演绎步一致性校验，断言实际结果与步数同 Lean 黄金向量 100% 一致。
