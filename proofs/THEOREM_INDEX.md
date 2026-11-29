<!-- AUTO-GENERATED HEADER & COUNTS by scripts/gen_ssot_projections.py — DO NOT EDIT COUNTS MANUALLY -->
# Gift 形式化定理与规范追溯索引

> **自动生成统计头（SSOT 投影）**：本索引的模块计数与逐模块定理数由 `python3 scripts/gen_ssot_projections.py` 从 `proofs/lean4/Gift/` 实时自动统计刷新。当前共索引 **71** 个 Lean 4 叶子证明模块、**1546** 条形式化定理/引理（`1546` `theorem` / `0` `lemma`，`sorry` 计数：**0**）。

本索引建立 `proofs/lean4/` 下全部 71 个 Lean 4.36.0 证明模块（顶层入口 [`lean4/Gift.lean`](lean4/Gift.lean)，公理审计入口 [`lean4/Audit/AxiomCheck.lean`](lean4/Audit/AxiomCheck.lean)）与七大验证域（Core / Frontend / Semantics / Distributed / Security / Wall2 / Integration）及规范体系（`SPEC-M1` 至 `SPEC-M8`、`SPEC-CONST-00`）之间的一一追溯映射。其中 `Gift59`–`Gift64` 的主要定理均在无限可行语言设计空间（$\forall L$）上基于形式化不可能性下界与选择性控制（Selective Control）约束证明，主定理不包含有限比较评分表。

## 域分布汇总

| 验证域 | 聚合模块 | 模块数量 | 定理数 | 覆盖规范范围 |
| :--- | :--- | :---: | :---: | :--- |
| Core | [`Gift/Core.lean`](lean4/Gift/Core.lean) | 14 | 327 | `SPEC-M1`, `SPEC-M2`, `SPEC-M4`, `SPEC-M5`, `SPEC-M6`, `SPEC-CONST-00` |
| Frontend | [`Gift/Frontend.lean`](lean4/Gift/Frontend.lean) | 10 | 273 | `SPEC-M1`, `SPEC-M6`, `SPEC-M7`, `SPEC-CONST-00` |
| Semantics | [`Gift/Semantics.lean`](lean4/Gift/Semantics.lean) | 13 | 259 | `SPEC-M1`, `SPEC-M2`, `SPEC-M3`, `SPEC-M4`, `SPEC-M5`, `SPEC-M6`, `SPEC-CONST-00` |
| Distributed | [`Gift/Distributed.lean`](lean4/Gift/Distributed.lean) | 9 | 224 | `SPEC-M4`, `SPEC-M6`, `SPEC-CONST-00` |
| Security | [`Gift/Security.lean`](lean4/Gift/Security.lean) | 8 | 121 | `SPEC-M2`, `SPEC-M5`, `SPEC-M6` |
| Wall2 | [`Gift/Wall2.lean`](lean4/Gift/Wall2.lean) | 8 | 176 | `SPEC-M6`, `SPEC-M8`, `SPEC-CONST-00` |
| Integration | [`Gift/Integration.lean`](lean4/Gift/Integration.lean) | 9 | 166 | `SPEC-M1..M8`, `SPEC-CONST-00` |
| **合计** | [`Gift.lean`](lean4/Gift.lean) | **71** | **1546** | **全规范闭环覆盖** |

## 1. Core（核心演算、所有权与类型论基础，14 模块，327 定理）

| 编号 | 模块名称 | 定理数 | 核心证明对象 | 对应规范 |
| :---: | :--- | :---: | :--- | :--- |
| 01 | [`Gift01_CoreSoundness`](lean4/Gift/Core/Gift01_CoreSoundness.lean) | 34 | 核心演算 $\lambda_{\text{Gift}}$ 进展性、保持性、类型健全性与 `SharedCoreParityAnchor` Rust–Lean 契约锚定 | `SPEC-M1`, `SPEC-CONST-00` |
| 03 | [`Gift03_Mvs2aOwnershipPerceus`](lean4/Gift/Core/Gift03_Mvs2aOwnershipPerceus.lean) | 25 | MVS-2A 非词法借用所有权与 Perceus 引用计数复用安全 | `SPEC-M2` |
| 11 | [`Gift11_CoherenceOrphanRuleAndWire`](lean4/Gift/Core/Gift11_CoherenceOrphanRuleAndWire.lean) | 20 | 协议实现一致性、孤儿规则与线格式确定性 | `SPEC-M1`, `SPEC-M6` |
| 16 | [`Gift16_ErgonomicsAndLanguagePitfallFixes`](lean4/Gift/Core/Gift16_ErgonomicsAndLanguagePitfallFixes.lean) | 37 | 语言人机工程不变量与已知语言陷阱消除证明 | `SPEC-M1`, `SPEC-CONST-00` |
| 36 | [`Gift36_CoreM0DoubleBufferAndBumpArena`](lean4/Gift/Core/Gift36_CoreM0DoubleBufferAndBumpArena.lean) | 6 | `core_m0` 双缓冲切换安全与 Bump Arena 区域内存释放 | `SPEC-M2` |
| 37 | [`Gift37_VarianceSubtypingInvariance`](lean4/Gift/Core/Gift37_VarianceSubtypingInvariance.lean) | 35 | 型变规则、可变引用不变性及协变引用不健全反例 | `SPEC-M1` |
| 38 | [`Gift38_LogicalRelationsStrongNorm`](lean4/Gift/Core/Gift38_LogicalRelationsStrongNorm.lean) | 36 | Tait/Girard 逻辑关系与纯片段强规范化定理 | `SPEC-M1` |
| 39 | [`Gift39_SeparationLogicFrameRule`](lean4/Gift/Core/Gift39_SeparationLogicFrameRule.lean) | 36 | 分离逻辑框架规则（Frame Rule）与堆局部性 | `SPEC-M2` |
| 41 | [`Gift41_HaltingRiceDiagonalizationLaw1`](lean4/Gift/Core/Gift41_HaltingRiceDiagonalizationLaw1.lean) | 11 | 停机不可判定性、Rice 定理与对角化界限（第一定律） | `SPEC-CONST-00` |
| 46 | [`Gift46_ReynoldsParametricityFreeTheorems`](lean4/Gift/Core/Gift46_ReynoldsParametricityFreeTheorems.lean) | 22 | Reynolds 参数多态性与 Wadler 自由定理 | `SPEC-M1` |
| 47 | [`Gift47_LinearAffineTypesAndSessionDuality`](lean4/Gift/Core/Gift47_LinearAffineTypesAndSessionDuality.lean) | 8 | 线性/仿射资源精确消费与会话类型对偶性 | `SPEC-M2`, `SPEC-M4` |
| 57 | [`Gift57_PerceusAndZoneCSoundness`](lean4/Gift/Core/Gift57_PerceusAndZoneCSoundness.lean) | 9 | Perceus 内存管理与 Zone C 边界交互联合健全性 | `SPEC-M2`, `SPEC-M5` |
| 59 | [`Gift59_ParetoOptimalityFoundations`](lean4/Gift/Core/Gift59_ParetoOptimalityFoundations.lean) | 18 | `G-20` 多目标 Pareto 偏序理论、选择性控制（Selective Control）约束下的无限可行设计空间全域 Pareto 最优性（`giftOptimal_universal_pareto_optimal`）与无可行支配者定理（`giftOptimal_no_feasible_dominator`） | `SPEC-M1..M8`, `SPEC-CONST-00` |
| -- | [`SharedKernelIr`](lean4/Gift/Core/SharedKernelIr.lean) | 30 | `SharedKernelIr` 形式化证明模块 | `SPEC-M1..M8` |

## 2. Frontend（前端文法、推断与局部性契约，10 模块，273 定理）

| 编号 | 模块名称 | 定理数 | 核心证明对象 | 对应规范 |
| :---: | :--- | :---: | :--- | :--- |
| 12 | [`Gift12_CausalUiPass5AndGrammarLL2`](lean4/Gift/Frontend/Gift12_CausalUiPass5AndGrammarLL2.lean) | 27 | Pass-5 因果 UI 投影与 LL(2) 语法片段无歧义性 | `SPEC-M6`, `SPEC-M7` |
| 14 | [`Gift14_Complete44LL1Grammar`](lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean) | 23 | 完整 44 产生式 LL(1) 文法预测分析表无冲突性 | `SPEC-M7` |
| 28 | [`Gift28_MarangetPatternMatrixSoundness`](lean4/Gift/Frontend/Gift28_MarangetPatternMatrixSoundness.lean) | 44 | Maranget 模式匹配矩阵完备性与冗余分支判定健全性 | `SPEC-M1`, `SPEC-M7` |
| 32 | [`Gift32_BidirectionalUnificationMgu`](lean4/Gift/Frontend/Gift32_BidirectionalUnificationMgu.lean) | 24 | 双向类型检查与 Robinson 最一般合一子（MGU）正确性 | `SPEC-M1`, `SPEC-M7` |
| 49 | [`Gift49_OmegaElaborationSoundness`](lean4/Gift/Frontend/Gift49_OmegaElaborationSoundness.lean) | 14 | 表面语法至核心演算繁化（Elaboration）保义性 | `SPEC-M7` |
| 50 | [`Gift50_FrontEndLocalityAndContracts`](lean4/Gift/Frontend/Gift50_FrontEndLocalityAndContracts.lean) | 5 | 前端词法/模块局部性与接口契约归约正确性 | `SPEC-M7`, `SPEC-CONST-00` |
| 51 | [`Gift51_FinalFrontendSyntaxProof`](lean4/Gift/Frontend/Gift51_FinalFrontendSyntaxProof.lean) | 10 | 冻结前端语法闭环与无损格式化往返定理 | `SPEC-M7` |
| 56 | [`Gift56_Complete44LL1AndShannonProof`](lean4/Gift/Frontend/Gift56_Complete44LL1AndShannonProof.lean) | 23 | 44 产生式 LL(1) 完备性与语法编码 Shannon 熵下界 | `SPEC-M7`, `SPEC-CONST-00` |
| 60 | [`Gift60_Hop1_SurfaceSyntaxParetoAndFullChain`](lean4/Gift/Frontend/Gift60_Hop1_SurfaceSyntaxParetoAndFullChain.lean) | 35 | Hop 1 表面语法全链（`G-01` LL(1) 唯一性、`G-02` 繁化保义与作用域卫生、`G-03` 六构造基底不可约完备性、`G-04` 基于 LL(1) 预测与正交基底维度下界的全域 $\forall L$ Pareto 最优性 `hop1_g04_pareto_optimal`） | `SPEC-M7`, `SPEC-CONST-00` |
| 68 | [`Gift68_TargetDerivedSyntaxQuotient`](lean4/Gift/Frontend/Gift68_TargetDerivedSyntaxQuotient.lean) | 68 | `Gift68_TargetDerivedSyntaxQuotient` 形式化证明模块 | `SPEC-M1..M8` |

## 3. Semantics（效应、数据代数与编译降级语义，13 模块，259 定理）

| 编号 | 模块名称 | 定理数 | 核心证明对象 | 对应规范 |
| :---: | :--- | :---: | :--- | :--- |
| 04 | [`Gift04_EffectRowHandlerSoundness`](lean4/Gift/Semantics/Gift04_EffectRowHandlerSoundness.lean) | 30 | 代数效应行多态与处理器（Handler）进展与保持 | `SPEC-M3` |
| 05 | [`Gift05_PersistedCpsCrashBisim`](lean4/Gift/Semantics/Gift05_PersistedCpsCrashBisim.lean) | 20 | 持久化 CPS 变换与崩溃恢复双模拟等价性 | `SPEC-M3`, `SPEC-M4` |
| 08 | [`Gift08_TotalF64OrderAndDecimalDim`](lean4/Gift/Semantics/Gift08_TotalF64OrderAndDecimalDim.lean) | 25 | 全序 `TotalF64`、定点数 `Decimal` 运算与物理量纲安全 | `SPEC-M1`, `SPEC-M3` |
| 09 | [`Gift09_RelPlanQueryAlgebraRls`](lean4/Gift/Semantics/Gift09_RelPlanQueryAlgebraRls.lean) | 15 | 关系查询代数 `RelPlan` 等价重写与行级安全（RLS） | `SPEC-M3`, `SPEC-M5` |
| 10 | [`Gift10_CompilerPassSimulation`](lean4/Gift/Semantics/Gift10_CompilerPassSimulation.lean) | 19 | 编译器多遍降级前向/后向语义模拟定理 | `SPEC-M6` |
| 18 | [`Gift18_IncrementalSalsaAndCacheSoundness`](lean4/Gift/Semantics/Gift18_IncrementalSalsaAndCacheSoundness.lean) | 24 | Salsa 增量查询与构建缓存等价性（From-Scratch 等价） | `SPEC-M6` |
| 23 | [`Gift23_GiftVmBytecodeIsaAndFuel`](lean4/Gift/Semantics/Gift23_GiftVmBytecodeIsaAndFuel.lean) | 12 | `gift-vm` 字节码指令集小步语义与燃料（Fuel）终止性 | `SPEC-M6` |
| 24 | [`Gift24_StreamingBackpressureAndCronTz`](lean4/Gift/Semantics/Gift24_StreamingBackpressureAndCronTz.lean) | 8 | 流式背压守恒与 Cron/时区调度确定性 | `SPEC-M3`, `SPEC-M4` |
| 25 | [`Gift25_DbspIncrementalViewZSet`](lean4/Gift/Semantics/Gift25_DbspIncrementalViewZSet.lean) | 24 | DBSP 增量视图维护与 $\mathbb{Z}$-Set 群同态性 | `SPEC-M3` |
| 33 | [`Gift33_BidirectionalSchemaLensMigration`](lean4/Gift/Semantics/Gift33_BidirectionalSchemaLensMigration.lean) | 11 | 双向模式透镜（Schema Lens）零停机迁移往返定律 | `SPEC-M3`, `SPEC-M6` |
| 34 | [`Gift34_SimdLaneEquivAndUndoJournal`](lean4/Gift/Semantics/Gift34_SimdLaneEquivAndUndoJournal.lean) | 13 | SIMD 通道语义等价与撤销日志（Undo Journal）原子回滚 | `SPEC-M2`, `SPEC-M6` |
| 45 | [`Gift45_SsaDominanceAndLivenessPass`](lean4/Gift/Semantics/Gift45_SsaDominanceAndLivenessPass.lean) | 22 | SSA 支配树、活跃性分析与寄存器分配保义性 | `SPEC-M6` |
| 61 | [`Gift61_Hop2_StaticSemanticsParetoAndFullChain`](lean4/Gift/Semantics/Gift61_Hop2_StaticSemanticsParetoAndFullChain.lean) | 36 | Hop 2 静态语义全链（`G-05` 封闭名义协议与 RFC-2451 唯一性、`G-06` 证据格反空洞防伪升与 `Qual` 非干涉、`G-07` 两阶段可判定验证与 `HB-01` 诚实边界、`G-08` 基于 Rice/停机不可判定性下界的全域 $\forall L$ Pareto 最优性 `hop2_g08_pareto_optimal`） | `SPEC-M1`, `SPEC-M2`, `SPEC-M3`, `SPEC-CONST-00` |

## 4. Distributed（分布式共识、并发与因果一致，9 模块，224 定理）

| 编号 | 模块名称 | 定理数 | 核心证明对象 | 对应规范 |
| :---: | :--- | :---: | :--- | :--- |
| 06 | [`Gift06_DistributedCalmMpstLocks`](lean4/Gift/Distributed/Gift06_DistributedCalmMpstLocks.lean) | 29 | CALM 单调性、多方会话类型（MPST）与分布式锁安全 | `SPEC-M4` |
| 17 | [`Gift17_StructuredConcurrencyCancelDst`](lean4/Gift/Distributed/Gift17_StructuredConcurrencyCancelDst.lean) | 47 | 结构化并发、协作取消与确定性模拟测试（DST）复现 | `SPEC-M4` |
| 26 | [`Gift26_LivenessWellFoundedAndFairness`](lean4/Gift/Distributed/Gift26_LivenessWellFoundedAndFairness.lean) | 19 | 良基归纳活性（Liveness）与弱/强公平性调度 | `SPEC-M4` |
| 29 | [`Gift29_EscrowCrdtZeroCoordSafety`](lean4/Gift/Distributed/Gift29_EscrowCrdtZeroCoordSafety.lean) | 33 | 托管（Escrow）配额分配与 CRDT 零协调不变量 | `SPEC-M4` |
| 30 | [`Gift30_QuorumConsensusRaftSafety`](lean4/Gift/Distributed/Gift30_QuorumConsensusRaftSafety.lean) | 15 | 多数派法定人数交集与 Raft 日志匹配安全性 | `SPEC-M4` |
| 42 | [`Gift42_CapTheoremAndBft3fPlus1Law5`](lean4/Gift/Distributed/Gift42_CapTheoremAndBft3fPlus1Law5.lean) | 26 | Gilbert-Lynch CAP 不可能性与 BFT $3f+1$ 下界（第五定律） | `SPEC-M4`, `SPEC-CONST-00` |
| 43 | [`Gift43_LamportClocksAndVectorCausality`](lean4/Gift/Distributed/Gift43_LamportClocksAndVectorCausality.lean) | 20 | Lamport 逻辑时钟与向量时钟因果偏序同构 | `SPEC-M4` |
| 53 | [`Gift53_NoetherFrameAndAtomicityProof`](lean4/Gift/Distributed/Gift53_NoetherFrameAndAtomicityProof.lean) | 10 | Noether 守恒框架与分布式事务原子性证明 | `SPEC-M4`, `SPEC-CONST-00` |
| 62 | [`Gift62_Hop3_LoweringDistributedParetoAndFullChain`](lean4/Gift/Distributed/Gift62_Hop3_LoweringDistributedParetoAndFullChain.lean) | 25 | Hop 3 降级与分布式语义全链（`G-09` 规范线格式单射、`G-10` `Outcome4` 重试安全与崩溃检查点往返、`G-11` 良基终止与 `with_lease` 精确一次清理、`G-12` 基于 CAP/FLP/两将军不可能性下界的全域 $\forall L$ Pareto 最优性 `hop3_g12_pareto_optimal`） | `SPEC-M4`, `SPEC-M6`, `SPEC-CONST-00` |

## 5. Security（信息流、沙箱、策略与溯源安全，8 模块，121 定理）

| 编号 | 模块名称 | 定理数 | 核心证明对象 | 对应规范 |
| :---: | :--- | :---: | :--- | :--- |
| 07 | [`Gift07_SecurityIfcTiniConstantTime`](lean4/Gift/Security/Gift07_SecurityIfcTiniConstantTime.lean) | 32 | 信息流控制（IFC）、终止不敏感非干涉（TINI）与恒定时间 | `SPEC-M5` |
| 19 | [`Gift19_SupplyChainCapabilitySandbox`](lean4/Gift/Security/Gift19_SupplyChainCapabilitySandbox.lean) | 17 | 供应链最小权限能力沙箱与依赖权限隔离 | `SPEC-M5` |
| 20 | [`Gift20_ZoneCFfiPanicFirewall`](lean4/Gift/Security/Gift20_ZoneCFfiPanicFirewall.lean) | 20 | Zone C 外部函数接口（FFI）边界隔离与 Panic 防火墙 | `SPEC-M2`, `SPEC-M5` |
| 21 | [`Gift21_AiAgentUntrustedPolicyGate`](lean4/Gift/Security/Gift21_AiAgentUntrustedPolicyGate.lean) | 13 | AI 代理不可信输入隔离与策略门禁（Policy Gate） | `SPEC-M5` |
| 27 | [`Gift27_ZanzibarRebacAndZedToken`](lean4/Gift/Security/Gift27_ZanzibarRebacAndZedToken.lean) | 11 | Zanzibar 关系型访问控制（ReBAC）与 ZedToken 因果一致 | `SPEC-M5` |
| 35 | [`Gift35_ObservabilityObsSafeCardinality`](lean4/Gift/Security/Gift35_ObservabilityObsSafeCardinality.lean) | 5 | 可观测性 `ObsSafe` 防泄露属性与指标基数有界性 | `SPEC-M5` |
| 44 | [`Gift44_MerkleTreeBlake3AndSlsaBinding`](lean4/Gift/Security/Gift44_MerkleTreeBlake3AndSlsaBinding.lean) | 14 | BLAKE3 Merkle 树抗碰撞承诺与 SLSA 构建溯源绑定 | `SPEC-M5`, `SPEC-M6` |
| 69 | [`Gift69_CapabilityAndTimeTravel`](lean4/Gift/Security/Gift69_CapabilityAndTimeTravel.lean) | 9 | `Gift69_CapabilityAndTimeTravel` 形式化证明模块 | `SPEC-M1..M8` |

## 6. Wall2（证明承载内核与自动验证证书，8 模块，176 定理）

| 编号 | 模块名称 | 定理数 | 核心证明对象 | 对应规范 |
| :---: | :--- | :---: | :--- | :--- |
| 02 | [`Gift02_Wall2Gfc1Kernel`](lean4/Gift/Wall2/Gift02_Wall2Gfc1Kernel.lean) | 32 | Wall 2 三原语 GFC1 证明检查内核健全性 | `SPEC-M8`, `SPEC-CONST-00` |
| 22 | [`Gift22_NonlinearPolyConeIntervalCert`](lean4/Gift/Wall2/Gift22_NonlinearPolyConeIntervalCert.lean) | 19 | 非线性多面体锥与区间算术证书校验健全性 | `SPEC-M8` |
| 31 | [`Gift31_MarcoMusAndWitnessSoundness`](lean4/Gift/Wall2/Gift31_MarcoMusAndWitnessSoundness.lean) | 27 | MARCO 极小不可满足子集（MUS）与反例见证正确性 | `SPEC-M8` |
| 40 | [`Gift40_ChcFixedPointAndAssumeGuarantee`](lean4/Gift/Wall2/Gift40_ChcFixedPointAndAssumeGuarantee.lean) | 21 | Knaster-Tarski CHC 最小不动点与假设-保证循环归纳 | `SPEC-M8` |
| 54 | [`Gift54_Wall2Rust0AndEvidenceLattice`](lean4/Gift/Wall2/Gift54_Wall2Rust0AndEvidenceLattice.lean) | 15 | Wall 2 `Rust-0` 目标降级与证据格（Evidence Lattice）单调性 | `SPEC-M8`, `SPEC-M6` |
| 63 | [`Gift63_Hop4_MachineWall2ParetoAndFullChain`](lean4/Gift/Wall2/Gift63_Hop4_MachineWall2ParetoAndFullChain.lean) | 30 | Hop 4 机器执行与 Wall 2 全链（`G-13` 比特级确定性回放、`G-14` Wall 2 证书健全性与 Zone C 防火墙、`G-15` 加权燃料终止与 16 KiB 静态栈上界、`G-16` 基于双墙 TCB 分离下界的全域 $\forall L$ Pareto 最优性 `hop4_g16_pareto_optimal`） | `SPEC-M6`, `SPEC-M8`, `SPEC-CONST-00` |
| 66 | [`Gift66_OptimizerAndLspSoundness`](lean4/Gift/Wall2/Gift66_OptimizerAndLspSoundness.lean) | 14 | `Gift66_OptimizerAndLspSoundness` 形式化证明模块 | `SPEC-M1..M8` |
| 67 | [`Gift67_SemanticLiftingAndSourceMapSoundness`](lean4/Gift/Wall2/Gift67_SemanticLiftingAndSourceMapSoundness.lean) | 18 | `Gift67_SemanticLiftingAndSourceMapSoundness` 形式化证明模块 | `SPEC-M1..M8` |

## 7. Integration（跨特性与端到端全栈融合，9 模块，166 定理）

| 编号 | 模块名称 | 定理数 | 核心证明对象 | 对应规范 |
| :---: | :--- | :---: | :--- | :--- |
| 13 | [`Gift13_UnifiedCrossFeatureSoundness`](lean4/Gift/Integration/Gift13_UnifiedCrossFeatureSoundness.lean) | 41 | 跨特性统一元理论（类型、所有权、效应与安全正交兼容） | `SPEC-M1..M8`, `SPEC-CONST-00` |
| 15 | [`Gift15_FourTracksUnifiedPillar`](lean4/Gift/Integration/Gift15_FourTracksUnifiedPillar.lean) | 21 | 语法、语义、分布式与验证四轨道统一支柱定理 | `SPEC-M1..M8` |
| 48 | [`Gift48_EndToEndWholeStackFusion`](lean4/Gift/Integration/Gift48_EndToEndWholeStackFusion.lean) | 5 | `G-17` 端到端全栈融合主定理及非空具体实例化（`gift_whole_stack_end_to_end_theorem`、`concrete_stack_end_to_end_safe`） | `SPEC-M1..M8`, `SPEC-CONST-00` |
| 52 | [`Gift52_ParadigmSeamAndControlClosure`](lean4/Gift/Integration/Gift52_ParadigmSeamAndControlClosure.lean) | 14 | 跨范式边界（命令式/函数式/分布式/验证）与控制流闭环 | `SPEC-M1..M8` |
| 55 | [`Gift55_Grand16CellCompositionalFusion`](lean4/Gift/Integration/Gift55_Grand16CellCompositionalFusion.lean) | 9 | 16 单元正交矩阵组合融合总定理 | `SPEC-M1..M8`, `SPEC-CONST-00` |
| 58 | [`Gift58_UnifiedV3ClosureAndSoundness`](lean4/Gift/Integration/Gift58_UnifiedV3ClosureAndSoundness.lean) | 15 | `G-18` ADR-071 统一 v3 闭环健全性（`Outcome4` 重试安全、`with_lease` 提前退出线性清理、`Qual` 安全格非干涉、名义货币与 SI 量纲隔离、`while ... decreases` 良基终止性） | `SPEC-M1`, `SPEC-M2`, `SPEC-M5`, `SPEC-M8` |
| 64 | [`Gift64_Grand16CellAndParetoMasterTheorem`](lean4/Gift/Integration/Gift64_Grand16CellAndParetoMasterTheorem.lean) | 11 | 16 单元四跳全链（`G-01`–`G-16`）+ `G-17`（`Gift48`）+ `G-18`（`Gift58`）+ `G-20`（`Gift59`）全域 Pareto 联合主定理（`all_16_cells_formally_proved`、`all_4_hops_and_global_pareto_optimal`、`grand_16cell_full_chain_and_pareto_master`） | `SPEC-M1..M8`, `SPEC-CONST-00` |
| 65 | [`Gift65_Rust0SpeedPareto`](lean4/Gift/Integration/Gift65_Rust0SpeedPareto.lean) | 16 | `Gift65_Rust0SpeedPareto` 形式化证明模块 | `SPEC-M1..M8` |
| 70 | [`Gift70_OutliningAnd3ZoneClosure`](lean4/Gift/Integration/Gift70_OutliningAnd3ZoneClosure.lean) | 34 | `Gift70_OutliningAnd3ZoneClosure` 形式化证明模块 | `SPEC-M1..M8` |

## 8. 16 单元四跳全链与全域 Pareto 主定理追溯表（`G-01`–`G-20`）

下表列出顶层主定理 `Gift.Grand16Cell.grand_16cell_full_chain_and_pareto_master` 直接组合的全部核心定理及其公理审计状态。主定理仅依赖不可逾越的数学与物理不可能性下界（LL(1) 预测与基底维度、Rice/停机不可判定性、CAP/FLP 分布式不可能性及双墙 TCB 分离），不引入任何有限样本评分表；关于人类与大语言模型工效学的经验假说则保留于实证基准测试范畴，不作为形式化公理。

| 单元 | 所属层级 | Lean 4 定理符号 | 核心形式化命题 |
| :---: | :--- | :--- | :--- |
| `G-01` | Hop 1 表面语法 | `Gift.Hop1.hop1_g01_ll1_unique` | LL(1) 预测分析表无冲突与唯一产生式选择 |
| `G-02` | Hop 1 表面语法 | `Gift.Hop1.hop1_g02_elab_sound` | 表面语法至 HIR 繁化保义与词法作用域卫生 |
| `G-03` | Hop 1 表面语法 | `Gift.Hop1.hop1_g03_six_construct_basis_complete` | 六构造正交基底完备性与基数 $\le 5$ 不可约性 |
| `G-04` | Hop 1 表面语法 | `Gift.Hop1.hop1_g04_pareto_optimal` | 无限设计空间（$\forall L$）Hop-1 全域 Pareto 最优性 |
| `G-05` | Hop 2 静态语义 | `Gift.Hop2.hop2_g05_nominal_unique` | 封闭名义协议与 RFC-2451 孤儿规则唯一见证查找 |
| `G-06` | Hop 2 静态语义 | `Gift.Hop2.hop2_g06_soundness` | 四层证据格反空洞防伪升与 `Qual<T, C, I>` 非干涉 |
| `G-07` | Hop 2 静态语义 | `Gift.Hop2.hop2_g07_decidable_boundary` | 两阶段可判定验证流程与 `QF_NIA` 诚实边界 `HB-01` |
| `G-08` | Hop 2 静态语义 | `Gift.Hop2.hop2_g08_pareto_optimal` | 无限设计空间（$\forall L$）Hop-2 全域 Pareto 最优性 |
| `G-09` | Hop 3 降级与分布式 | `Gift.Hop3.hop3_g09_canonical_unique` | `Outcome4` 与 `GFCBOR1` 规范线格式标签单射性 |
| `G-10` | Hop 3 降级与分布式 | `Gift.Hop3.hop3_g10_outcome4_sound` | `Outcome4` 自动重试安全与崩溃检查点往返保真 |
| `G-11` | Hop 3 降级与分布式 | `Gift.Hop3.hop3_g11_wf_termination` | `while ... decreases` 良基终止上界与 `with_lease` 线性清理 |
| `G-12` | Hop 3 降级与分布式 | `Gift.Hop3.hop3_g12_pareto_optimal` | 无限设计空间（$\forall L$）Hop-3 全域 Pareto 最优性 |
| `G-13` | Hop 4 机器与 Wall 2 | `Gift.Hop4.hop4_g13_bit_exact_unique` | 确定性种子与输入迹下的比特级回放唯一性 |
| `G-14` | Hop 4 机器与 Wall 2 | `Gift.Hop4.hop4_g14_wall2_sound` | Wall 2 证书健全性、`verified_index` 零崩溃与 Zone C 防火墙 |
| `G-15` | Hop 4 机器与 Wall 2 | `Gift.Hop4.hop4_g15_fuel_stack_complete` | 加权燃料终止完备性与 16 KiB 静态栈上界健全性 |
| `G-16` | Hop 4 机器与 Wall 2 | `Gift.Hop4.hop4_g16_pareto_optimal` | 无限设计空间（$\forall L$）Hop-4 全域 Pareto 最优性 |
| `G-17` | Integration 全栈融合 | `Gift48.gift_whole_stack_end_to_end_theorem` 等 4 项 | 六层端到端保义闭环、AI 策略门禁与非空具体栈实例化 |
| `G-18` | Integration v3 闭环 | `Gift58_UnifiedV3ClosureAndSoundness.*`（14 项） | ADR-071 五大核心语言机制形式化健全性闭环 |
| `G-20` | Integration 全域前沿 | `Gift.Pareto.giftOptimal_universal_pareto_optimal` / `giftOptimal_no_feasible_dominator` | 无限可行语言设计空间全域 Pareto 前沿最优性与无可行支配者定理 |

## 9. Proof-Depth & Rust-Binding Classification Table（证明深度与 Rust 绑定分层审计表）

为诚实区分「与 Rust 编译器/内核存在契约锚定的核心不变量」与「无机械提取（No Mechanical Extraction）的抽象数学模型」，下表按 7 个 Lean 4 验证域给出绑定层级、证明深度分布（结构/良基归纳证明 vs 一步有限判定引理 `rfl`/`decide`/`simp`/`omega` vs 分类讨论与组合推导）及独立玩具模型收敛状态（全库 68 模块均维持 `0 sorry`、`0 admit`、`0 custom axiom`、`0 unsafe` 与 7 域无环 DAG）。

| 验证域 | 绑定层级（Tier） | 模块数 | 定理数 | 结构/良基归纳证明 | 一步有限判定引理（`rfl`/`decide`/`simp`/`omega`） | 其余（分类讨论/组合推导） | Rust 绑定与提取状态 |
| :--- | :--- | :---: | :---: | :---: | :---: | :---: | :--- |
| `Core` | **Tier A**（Core Rust-Bound Invariants） | 14 | 391 | 72 | 31 | 288 | 通过 `Gift01_CoreSoundness`（Core $\lambda_{\text{Gift}}$）中的 `SharedCoreParityAnchor`（`surfaceKeywordCount = 22`、`gfc1OpcodeCount = 22`、`cryptoDomainCount = 22`、`stackBoundDivisor = 4`）及 `SharedKernelIr`（有界 `i128`）与 Rust 核心契约锚定 |
| `Wall2` | **Tier A**（Core Rust-Bound Invariants） | 8 | 230 | 38 | 19 | 173 | 与 `crates/gift-kernel-checker`、`crates/gift-verifier` 的 GFC1 22 操作码证明检查器及 `Rust-0` AST 校验不变量契约对齐 |
| `Frontend` | **Tier A**（Core Rust-Bound Invariants — Core 子集） | 9 | 255 | 71 | 44 | 140 | 核心前端模块（`Gift14`/`Gift28`/`Gift32`/`Gift49`/`Gift51`/`Gift56`）绑定 `crates/gift-v1-frontend`（22 冻结关键字、44 产生式 LL(1) 表、无损格式化）；`Gift60` 为设计空间 Pareto 界 |
| `Semantics` | **Tier B**（Abstract Mathematical Models） | 13 | 373 | 74 | 42 | 257 | 抽象语义与编译遍模型（效应行、CPS、DBSP $\mathbb{Z}$-Set、VM 燃料、SSA），**无机械 Lean→Rust 代码提取** |
| `Distributed` | **Tier B**（Abstract Mathematical Models） | 9 | 293 | 53 | 19 | 221 | 抽象分布式共识与并发协议模型（CALM、MPST、Raft、CAP/BFT $3f+1$、向量时钟），**无机械代码提取** |
| `Security` | **Tier B**（Abstract Mathematical Models） | 7 | 183 | 32 | 19 | 132 | 抽象安全边界与密码学承诺模型（IFC/TINI、Zone C 防火墙、ReBAC、BLAKE3 Merkle），**无机械代码提取** |
| `Integration` | **Tier B**（Abstract Mathematical Models） | 8 | 204 | 33 | 6 | 165 | 跨特性与 16 单元端到端组合融合定理，**无机械代码提取** |
| **合计** | **Tier A（31 模块 / 876 定理） + Tier B（37 模块 / 1053 定理）** | **68** | **1929** | **373** | **180** | **1376** | **Tier A 契约锚定 + Tier B 抽象规范模型（全库无机械提取，诚实披露）** |

### 诚实披露：证明深度与重复玩具模型收敛路线图

1. **证明深度诚实披露（One-Step Decision Lemmas vs Inductive Proofs）**：
   - 全库 1929 条定理中，约 **373 条（19.3%）** 使用显式结构归纳或良基归纳（`induction` / `termination_by`，例如 `Gift01_CoreSoundness` 的进展性/保持性/确定性、`Gift38` 逻辑关系强规范化、`Gift39` 分离逻辑框架规则、`Gift02` GFC1 内核、`Gift28` Maranget 矩阵、`Gift32` Robinson MGU、`Gift40` Knaster-Tarski CHC）。
   - 约 **180 条（9.3%）** 属于一步有限判定/定义等式引理（`rfl` / `decide` / `simp` / `omega`，用于冻结常量锁定、有限枚举表无冲突与基数核验），其余约 **1376 条（71.3%）** 为分类讨论（`cases` / `rcases`）与模块化组合推导。
   - **Rust 绑定边界**：Tier A 域（`Core`、`Wall2`、`Frontend` 核心）通过共享常量契约（`SharedCoreParityAnchor`）与规范测试向量和 Rust crate 保持零漂移对齐，而非由 Lean 自动提取 Rust 源码；Tier B 域（`Semantics`、`Distributed`、`Security`、`Integration`）为独立抽象数学模型，用于证明算法与协议层面的理论不变量，不构成对 Rust 实现的机械等价证明。

2. **重复玩具模型向 `Gift01_CoreSoundness`（Core $\lambda_{\text{Gift}}$）共享核心收敛路线图**：
   - **现状盘点**：当前约 10 个模块各自声明了局部简化 AST/类型玩具模型（如 `Gift37`、`Gift38`、`Gift02`、`Gift28`、`Gift32`、`Gift04`、`Gift61`、`Gift13` 中重复的 `inductive Ty/Expr/Val`，以及并行演进的 `SharedKernelIr`）。
   - **Phase 1（已完成 — 共享契约锚定）**：在 [`Gift01_CoreSoundness.lean`](lean4/Gift/Core/Gift01_CoreSoundness.lean)（Core $\lambda_{\text{Gift}}$ 主模块）落地 `GiftCore.SharedCoreParityAnchor`（锁定 `surfaceKeywordCount = 22`、`gfc1OpcodeCount = 22`、`cryptoDomainCount = 22`、`stackBoundDivisor = 4` 及唯一性/栈界构造性证明），并与 [`SharedKernelIr.lean`](lean4/Gift/Core/SharedKernelIr.lean) 共同构成唯一契约根。
   - **Phase 2（Tier A AST/IR 统一收敛）**：将 `Gift37`、`Gift38`、`Gift02`、`Gift28`、`Gift32`、`Gift49` 的局部 `Ty`/`Expr` 逐步迁移至导入 `Gift01_CoreSoundness` + `SharedKernelIr` 的共享定义，通过保守细化映射消除重复玩具语法，同时严格维持 7 域无环 DAG（`Core` 为最底层被依赖域）。
   - **Phase 3（Tier B 细化同态与 CI 校验闭环）**：为 Tier B 域模型补齐到共享核心的显式模拟/细化同态（Refinement Homomorphism），并在 CI 中持续将 `SharedCoreParityAnchor` 常量与 Rust 工作区及 `BOUNDARY_MANIFEST.json` 做自动化一致性交叉校验。
