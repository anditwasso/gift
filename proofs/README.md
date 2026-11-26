# Gift 形式化验证工程（Lean 4.36.0）

本目录包含 Gift 语言、编译器、运行时及分布式与安全子系统的机械化形式证明，基于 Lean 4.36.0 内核完成类型检查与公理白名单审计。

## 1. 验证范围与证明体系

证明套件位于 `proofs/lean4/Gift/`，由按七大验证域分目录组织的 64 个 Lean 4 模块（`Gift/{Core,Frontend,Semantics,Distributed,Security,Wall2,Integration}/`）、7 个域聚合模块与顶层伞形入口 [`lean4/Gift.lean`](lean4/Gift.lean) 构成，涵盖 `Gift01`–`Gift58` 全栈健全性证明及 `Gift59`–`Gift64` 16 单元四跳全链与无限可行设计空间全域 Pareto 前沿证明（完整 64 模块源码链接、规范追溯与 `G-01`–`G-20` 定理符号映射见 [THEOREM_INDEX.md](THEOREM_INDEX.md)）：

- **[Core](lean4/Gift/Core.lean)（12 模块）**：核心演算类型健全性、MVS-2A 非词法借用与 Perceus 内存复用、协议一致性、逻辑关系强规范化、分离逻辑框架规则、停机/Rice 不可判定性（`Gift41`）与参数多态性。
- **[Frontend](lean4/Gift/Frontend.lean)（9 模块）**：44 条产生式 LL(1)/LL(2) 文法无歧义性、Maranget 模式矩阵完备性、双向类型统一（MGU）、表面语法繁化、信息论编码下界，以及 Hop 1 表面语法全链与基于 LL(1)/基底维度下界的全域 $\forall L$ Pareto 最优性证明（`Gift60`）。
- **[Semantics](lean4/Gift/Semantics.lean)（13 模块）**：代数效应行多态与处理器安全、持久化 CPS 崩溃双模拟、全序 `TotalF64` 与定点数/量纲安全、关系查询代数 `RelPlan`、编译遍模拟、Salsa 增量缓存等价、`gift-vm` 燃料终止性，以及 Hop 2 静态语义全链与基于 Rice/停机不可判定性下界的全域 $\forall L$ Pareto 最优性证明（`Gift61`）。
- **[Distributed](lean4/Gift/Distributed.lean)（9 模块）**：CALM/MPST 与分布式锁、结构化并发取消与 DST、良基活性与公平性、Escrow/CRDT 零协调安全、Raft 法定人数安全、CAP/BFT 下界（`Gift42`），以及 Hop 3 降级与分布式语义全链与基于 CAP/FLP 不可能性下界的全域 $\forall L$ Pareto 最优性证明（`Gift62`）。
- **[Security](lean4/Gift/Security.lean)（7 模块）**：信息流控制（IFC/TINI）与恒定时间执行、供应链能力沙箱、Zone C FFI 防火墙、AI 代理策略门禁、Zanzibar ReBAC 与 BLAKE3 Merkle/SLSA 绑定。
- **[Wall2](lean4/Gift/Wall2.lean)（6 模块）**：Wall 2 三原语 GFC1 证明检查内核、非线性多面体锥与区间证书、MARCO MUS、CHC 不动点、`Rust-0` 证据格单调性，以及 Hop 4 机器执行与 Wall 2 全链与基于双墙 TCB 分离下界的全域 $\forall L$ Pareto 最优性证明（`Gift63`）。
- **[Integration](lean4/Gift/Integration.lean)（8 模块）**：跨特性正交兼容、四轨道统一支柱、范式边界闭环、16 单元组合融合、`G-17` 端到端全栈保义定理（`Gift48`）、`G-18` ADR-071 统一 v3 闭环（`Gift58`）、`G-20` 无限可行设计空间全域 Pareto 最优性（`Gift59`），以及将 `G-01`–`G-16`、`G-17`、`G-18` 与 `G-20` 统一归约的顶层主定理 `Gift.Grand16Cell.grand_16cell_full_chain_and_pareto_master`（`Gift64`）。

## 2. 全域 Pareto 证明方法论与边界声明

1. **无限空间全域量化（$\forall L$）而非有限评分表**：`Gift59`–`Gift64` 的核心 Pareto 定理均以选择性控制（Selective Control，即人类仅声明必要领域意图与不变式，编译器自动推断内存、并发、持久化与证明搜索等机械细节）及形式化不可能性定理为可行域约束，证明在全部可行语言设计空间中不存在严格 Pareto 支配者；主定理不依赖有限竞品集合的手工评分表。
2. **形式化结论与实证假设的严格区分**：本套件机械化证明的范畴严格限定为给定形式化公理与不可能性下界下的逻辑健全性、可判定边界及多目标前沿非支配性；涉及人类认知负荷、工程迁移成本或大语言模型生成准确率等经验性指标，均需通过独立实证基准评估，不作为形式证明前提。

## 3. 可信计算基（TCB）与公理审计

本工程的最小可信计算基限定为 Lean 4.36.0 校验内核及三项标准公理：`propext`、`Classical.choice` 与 `Quot.sound`。[`lean4/lakefile.toml`](lean4/lakefile.toml) 全局启用 `autoImplicit = false`、`relaxedAutoImplicit = false` 与 `warningAsError = true`，严禁任何 `sorry`、`admit`、`unsafe`、`partial` 或自定义 `axiom`。

公理审计入口 [`lean4/Audit/AxiomCheck.lean`](lean4/Audit/AxiomCheck.lean) 对全部 64 个模块中的所有声明执行传递公理白名单扫描，并对以下核心顶层定理显式输出 `#print axioms`：

- `Gift.Pareto.giftOptimal_universal_pareto_optimal` 与 `Gift.Pareto.giftOptimal_no_feasible_dominator`（`G-20` 全域 Pareto 前沿）
- `Gift.Hop1.hop1_g04_pareto_optimal`、`Gift.Hop2.hop2_g08_pareto_optimal`、`Gift.Hop3.hop3_g12_pareto_optimal` 与 `Gift.Hop4.hop4_g16_pareto_optimal`（四跳全域 Pareto 最优性）
- `Gift48.gift_whole_stack_end_to_end_theorem`、`Gift48.concrete_stack_end_to_end_safe`（`G-17` 全栈融合）与 `Gift58_UnifiedV3ClosureAndSoundness.*`（`G-18` v3 闭环）
- `Gift.Grand16Cell.grand_16cell_full_chain_and_pareto_master`（`Gift64` 16 单元四跳全链与全域 Pareto 联合主定理）

## 4. 外部机检证明与经典理论复用矩阵（Standing on Giants / Zero-Reinvention Proof Policy）

Gift 形式化验证工程遵循“零重复造轮子（Zero-Reinvention Proof Policy）”原则：凡通用数学结构、SMT 证明核验协议、编译语义仿真范式、分离逻辑框架、分布式共识验证架构与增量计算代数中已有权威机检成果，本工程均直接引用或承接其理论边界，仅在 `proofs/lean4/Gift/` 内对 **Gift 独有的语言边界、双墙 TCB 约束与无限设计空间全域 Pareto 定理** 实施机检证明。

| 外部体系 / 经典成果 | 上游来源 | 复用理论与工程基础 | Gift 独有边界机检范围 | 对应 Gift 模块 |
| --- | --- | --- | --- | --- |
| **Mathlib4**（含 **Batteries**） | [leanprover-community/mathlib4](https://github.com/leanprover-community/mathlib4)、[`Mathlib.Order.Minimal`](https://leanprover-community.github.io/mathlib4_docs/Mathlib/Order/Minimal.html)、[leanprover-community/batteries](https://github.com/leanprover-community/batteries) | 偏序（`PartialOrder`）、格论（`Lattice`）、极小/极大元（`Order.Minimal`）与通用 Lean 4 数据结构及证明策略基础 | 仅机检 Gift 选择性控制可行域建模、五项不可能性下界耦合与无限空间 $\forall L$ Pareto 非支配性定理，不重复形式化通用序论与格论库 | [`Gift59`](lean4/Gift/Integration/Gift59_ParetoOptimalityFoundations.lean)–[`Gift64`](lean4/Gift/Integration/Gift64_Grand16CellAndParetoMasterTheorem.lean) |
| **lean-smt** & **Carcara** | [ufmg-smite/lean-smt](https://github.com/ufmg-smite/lean-smt)、[ufmg-smite/carcara](https://github.com/ufmg-smite/carcara) | Lean 4 至 SMT 求解器的目标卸载与证明重构策略（`lean-smt`），以及独立 Rust 实现的 Alethe SMT 证明核验与细化器（`Carcara`） | 复用 Alethe 证书格式与外部校验器分离架构，仅对 Wall 2 三原语 GFC1 校验内核健全性、证据格单调防伪升及 Zone C 防火墙边界进行机检 | [`Gift02`](lean4/Gift/Wall2/Gift02_Wall2Gfc1Kernel.lean)、[`Gift63`](lean4/Gift/Wall2/Gift63_Hop4_MachineWall2ParetoAndFullChain.lean) |
| **CompCert** / **Vellvm** | [CompCert](https://compcert.org/)（[absint/compcert](https://github.com/absint/compcert)）、[Vellvm](https://vellvm.github.io/vellvm/)（[vellvm/vellvm](https://github.com/vellvm/vellvm)） | 编译遍前向/后向语义保持仿真（Simulation Diagram）框架与 IR 操作语义形式化方法 | 沿用经典编译器仿真证明结构，仅对 Gift 多遍降级流水线、SSA 支配树与活跃性分析保义及六层端到端全栈融合定理进行机检 | [`Gift10`](lean4/Gift/Semantics/Gift10_CompilerPassSimulation.lean)、[`Gift45`](lean4/Gift/Semantics/Gift45_SsaDominanceAndLivenessPass.lean)、[`Gift48`](lean4/Gift/Integration/Gift48_EndToEndWholeStackFusion.lean) |
| **Iris** | [Iris Project](https://iris-project.org/) | 高阶并发分离逻辑、资源代数与框架规则（Frame Rule）所有权推理体系 | 承接分离逻辑局部性公理框架，仅对 Gift MVS-2A 非词法借用、Perceus 内存复用与堆局部性边界进行机检 | [`Gift39`](lean4/Gift/Core/Gift39_SeparationLogicFrameRule.lean) |
| **IronFleet** / **Verdi** | [IronFleet](https://github.com/microsoft/Ironclad/blob/main/ironfleet/README.md)、[Verdi](https://github.com/uwplse/verdi)（[verdi-raft](https://github.com/uwplse/verdi-raft)） | 分布式状态机精化、网络故障变换（Verified System Transformers）及 Raft/共识安全与 FLP/CAP 不可行性归约架构 | 复用分布式状态机与分区归约范式，仅对 Gift 多数派法定人数交集、CAP/BFT $3f+1$ 下界、`Outcome4` 重试安全与 Hop 3 Pareto 边界进行机检 | [`Gift30`](lean4/Gift/Distributed/Gift30_QuorumConsensusRaftSafety.lean)、[`Gift42`](lean4/Gift/Distributed/Gift42_CapTheoremAndBft3fPlus1Law5.lean)、[`Gift62`](lean4/Gift/Distributed/Gift62_Hop3_LoweringDistributedParetoAndFullChain.lean) |
| **DBSP** | [DBSP (VLDB 2023)](https://www.vldb.org/pvldb/vol16/p1601-budiu.pdf)、[Feldera](https://github.com/feldera/feldera) | 流式增量视图维护（IVM）理论、$\mathbb{Z}$-Set 交换群代数与离散微分/积分互逆定理 | 直接承接 $\mathbb{Z}$-Set 群同态代数定义，仅对 Gift 关系查询计划与增量视图维护算子在 Gift 类型语义下的同态边界进行机检 | [`Gift25`](lean4/Gift/Semantics/Gift25_DbspIncrementalViewZSet.lean) |

**工具链与离线构建对齐策略**：

1. **工具链版本锁定**：[`lean4/lean-toolchain`](lean4/lean-toolchain) 统一锁定为 `leanprover/lean4:v4.36.0`（上游发布见 [leanprover/lean4/releases](https://github.com/leanprover/lean4/releases)）；`Batteries`、`Mathlib4` 与 `lean-smt` 的上游仓库地址与版本锚点以规范注释登记于 [`lean4/lakefile.toml`](lean4/lakefile.toml)。
2. **核心离线构建与外部桥接分离**：为保持核心 64 模块与 `Audit.AxiomCheck` 的最小内核 TCB、离线零下载快速构建及 `scripts/check_pareto_16cell.py` 静态导入门禁稳定，[`lean4/lakefile.toml`](lean4/lakefile.toml) 默认仅激活独立的 `Gift` 与 `Audit` 目标，不向核心 `.lean` 文件引入外部网络依赖；外部 Rust 校验器（如 `Carcara`）通过 Wall 2 证书文件接口在进程外桥接，不进入 Lean 4 内核 TCB。

## 5. 构建与全量审计命令

```bash
# 构建全部 64 个证明模块
cd proofs/lean4 && lake build

# 运行内核公理白名单审计与关键主定理公理打印
cd proofs/lean4 && lake exe axiom-check

# 执行仓库级零 sorry 门禁脚本（scripts/verify_lean_zero_sorry.sh）
bash scripts/verify_lean_zero_sorry.sh
```
