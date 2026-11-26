# Gift 形式化定理与规范追溯索引

本索引建立 `proofs/lean4/` 下全部 64 个 Lean 4.36.0 证明模块（顶层入口 [`lean4/Gift.lean`](lean4/Gift.lean)，公理审计入口 [`lean4/Audit/AxiomCheck.lean`](lean4/Audit/AxiomCheck.lean)）与七大验证域（Core / Frontend / Semantics / Distributed / Security / Wall2 / Integration）及规范体系（`SPEC-M1` 至 `SPEC-M8`、`SPEC-CONST-00`）之间的一一追溯映射。

## 域分布汇总

| 验证域 | 聚合模块 | 模块数量 | 覆盖规范范围 |
| :--- | :--- | :---: | :--- |
| Core | [`Gift/Core.lean`](lean4/Gift/Core.lean) | 12 | `SPEC-M1`, `SPEC-M2`, `SPEC-M4`, `SPEC-M5`, `SPEC-M6`, `SPEC-CONST-00` |
| Frontend | [`Gift/Frontend.lean`](lean4/Gift/Frontend.lean) | 9 | `SPEC-M1`, `SPEC-M6`, `SPEC-M7`, `SPEC-CONST-00` |
| Semantics | [`Gift/Semantics.lean`](lean4/Gift/Semantics.lean) | 13 | `SPEC-M1`, `SPEC-M2`, `SPEC-M3`, `SPEC-M4`, `SPEC-M5`, `SPEC-M6`, `SPEC-CONST-00` |
| Distributed | [`Gift/Distributed.lean`](lean4/Gift/Distributed.lean) | 9 | `SPEC-M4`, `SPEC-M6`, `SPEC-CONST-00` |
| Security | [`Gift/Security.lean`](lean4/Gift/Security.lean) | 7 | `SPEC-M2`, `SPEC-M5`, `SPEC-M6` |
| Wall2 | [`Gift/Wall2.lean`](lean4/Gift/Wall2.lean) | 6 | `SPEC-M6`, `SPEC-M8`, `SPEC-CONST-00` |
| Integration | [`Gift/Integration.lean`](lean4/Gift/Integration.lean) | 8 | `SPEC-M1..M8`, `SPEC-CONST-00` |
| **合计** | [`Gift.lean`](lean4/Gift.lean) | **64** | **全规范闭环覆盖** |

## 1. Core（核心演算、所有权与类型论基础，12 模块）

| 编号 | 模块名称 | 核心证明对象 | 对应规范 |
| :---: | :--- | :--- | :--- |
| 01 | [`Gift01_CoreSoundness`](lean4/Gift/Core/Gift01_CoreSoundness.lean) | 核心演算 $\lambda_{\text{Gift}}$ 进展性、保持性与类型健全性 | `SPEC-M1`, `SPEC-CONST-00` |
| 03 | [`Gift03_Mvs2aOwnershipPerceus`](lean4/Gift/Core/Gift03_Mvs2aOwnershipPerceus.lean) | MVS-2A 非词法借用所有权与 Perceus 引用计数复用安全 | `SPEC-M2` |
| 11 | [`Gift11_CoherenceOrphanRuleAndWire`](lean4/Gift/Core/Gift11_CoherenceOrphanRuleAndWire.lean) | 协议实现一致性、孤儿规则与线格式确定性 | `SPEC-M1`, `SPEC-M6` |
| 16 | [`Gift16_ErgonomicsAndLanguagePitfallFixes`](lean4/Gift/Core/Gift16_ErgonomicsAndLanguagePitfallFixes.lean) | 语言人机工程不变量与已知语言陷阱消除证明 | `SPEC-M1`, `SPEC-CONST-00` |
| 36 | [`Gift36_CoreM0DoubleBufferAndBumpArena`](lean4/Gift/Core/Gift36_CoreM0DoubleBufferAndBumpArena.lean) | `core_m0` 双缓冲切换安全与 Bump Arena 区域内存释放 | `SPEC-M2` |
| 37 | [`Gift37_VarianceSubtypingInvariance`](lean4/Gift/Core/Gift37_VarianceSubtypingInvariance.lean) | 型变规则、可变引用不变性及协变引用不健全反例 | `SPEC-M1` |
| 38 | [`Gift38_LogicalRelationsStrongNorm`](lean4/Gift/Core/Gift38_LogicalRelationsStrongNorm.lean) | Tait/Girard 逻辑关系与纯片段强规范化定理 | `SPEC-M1` |
| 39 | [`Gift39_SeparationLogicFrameRule`](lean4/Gift/Core/Gift39_SeparationLogicFrameRule.lean) | 分离逻辑框架规则（Frame Rule）与堆局部性 | `SPEC-M2` |
| 41 | [`Gift41_HaltingRiceDiagonalizationLaw1`](lean4/Gift/Core/Gift41_HaltingRiceDiagonalizationLaw1.lean) | 停机不可判定性、Rice 定理与对角化界限（第一定律） | `SPEC-CONST-00` |
| 46 | [`Gift46_ReynoldsParametricityFreeTheorems`](lean4/Gift/Core/Gift46_ReynoldsParametricityFreeTheorems.lean) | Reynolds 参数多态性与 Wadler 自由定理 | `SPEC-M1` |
| 47 | [`Gift47_LinearAffineTypesAndSessionDuality`](lean4/Gift/Core/Gift47_LinearAffineTypesAndSessionDuality.lean) | 线性/仿射资源精确消费与会话类型对偶性 | `SPEC-M2`, `SPEC-M4` |
| 57 | [`Gift57_PerceusAndZoneCSoundness`](lean4/Gift/Core/Gift57_PerceusAndZoneCSoundness.lean) | Perceus 内存管理与 Zone C 边界交互联合健全性 | `SPEC-M2`, `SPEC-M5` |

## 2. Frontend（前端文法、推断与局部性契约，9 模块）

| 编号 | 模块名称 | 核心证明对象 | 对应规范 |
| :---: | :--- | :--- | :--- |
| 12 | [`Gift12_CausalUiPass5AndGrammarLL2`](lean4/Gift/Frontend/Gift12_CausalUiPass5AndGrammarLL2.lean) | Pass-5 因果 UI 投影与 LL(2) 语法片段无歧义性 | `SPEC-M6`, `SPEC-M7` |
| 14 | [`Gift14_Complete44LL1Grammar`](lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean) | 完整 44 产生式 LL(1) 文法预测分析表无冲突性 | `SPEC-M7` |
| 28 | [`Gift28_MarangetPatternMatrixSoundness`](lean4/Gift/Frontend/Gift28_MarangetPatternMatrixSoundness.lean) | Maranget 模式匹配矩阵完备性与冗余分支判定健全性 | `SPEC-M1`, `SPEC-M7` |
| 32 | [`Gift32_BidirectionalUnificationMgu`](lean4/Gift/Frontend/Gift32_BidirectionalUnificationMgu.lean) | 双向类型检查与 Robinson 最一般合一子（MGU）正确性 | `SPEC-M1`, `SPEC-M7` |
| 49 | [`Gift49_OmegaElaborationSoundness`](lean4/Gift/Frontend/Gift49_OmegaElaborationSoundness.lean) | 表面语法至核心演算繁化（Elaboration）保义性 | `SPEC-M7` |
| 50 | [`Gift50_FrontEndLocalityAndContracts`](lean4/Gift/Frontend/Gift50_FrontEndLocalityAndContracts.lean) | 前端词法/模块局部性与接口契约归约正确性 | `SPEC-M7`, `SPEC-CONST-00` |
| 51 | [`Gift51_FinalFrontendSyntaxProof`](lean4/Gift/Frontend/Gift51_FinalFrontendSyntaxProof.lean) | 冻结前端语法闭环与无损格式化往返定理 | `SPEC-M7` |
| 56 | [`Gift56_Complete44LL1AndShannonProof`](lean4/Gift/Frontend/Gift56_Complete44LL1AndShannonProof.lean) | 44 产生式 LL(1) 完备性与语法编码 Shannon 熵下界 | `SPEC-M7`, `SPEC-CONST-00` |
| 60 | [`Gift60_Hop1_SurfaceSyntaxParetoAndFullChain`](lean4/Gift/Frontend/Gift60_Hop1_SurfaceSyntaxParetoAndFullChain.lean) | Hop 1 表面语法 Pareto 最优性与全链保义保持定理 | `SPEC-M7`, `SPEC-CONST-00` |

## 3. Semantics（效应、数据代数与编译降级语义，13 模块）

| 编号 | 模块名称 | 核心证明对象 | 对应规范 |
| :---: | :--- | :--- | :--- |
| 04 | [`Gift04_EffectRowHandlerSoundness`](lean4/Gift/Semantics/Gift04_EffectRowHandlerSoundness.lean) | 代数效应行多态与处理器（Handler）进展与保持 | `SPEC-M3` |
| 05 | [`Gift05_PersistedCpsCrashBisim`](lean4/Gift/Semantics/Gift05_PersistedCpsCrashBisim.lean) | 持久化 CPS 变换与崩溃恢复双模拟等价性 | `SPEC-M3`, `SPEC-M4` |
| 08 | [`Gift08_TotalF64OrderAndDecimalDim`](lean4/Gift/Semantics/Gift08_TotalF64OrderAndDecimalDim.lean) | 全序 `TotalF64`、定点数 `Decimal` 运算与物理量纲安全 | `SPEC-M1`, `SPEC-M3` |
| 09 | [`Gift09_RelPlanQueryAlgebraRls`](lean4/Gift/Semantics/Gift09_RelPlanQueryAlgebraRls.lean) | 关系查询代数 `RelPlan` 等价重写与行级安全（RLS） | `SPEC-M3`, `SPEC-M5` |
| 10 | [`Gift10_CompilerPassSimulation`](lean4/Gift/Semantics/Gift10_CompilerPassSimulation.lean) | 编译器多遍降级前向/后向语义模拟定理 | `SPEC-M6` |
| 18 | [`Gift18_IncrementalSalsaAndCacheSoundness`](lean4/Gift/Semantics/Gift18_IncrementalSalsaAndCacheSoundness.lean) | Salsa 增量查询与构建缓存等价性（From-Scratch 等价） | `SPEC-M6` |
| 23 | [`Gift23_GiftVmBytecodeIsaAndFuel`](lean4/Gift/Semantics/Gift23_GiftVmBytecodeIsaAndFuel.lean) | `gift-vm` 字节码指令集小步语义与燃料（Fuel）终止性 | `SPEC-M6` |
| 24 | [`Gift24_StreamingBackpressureAndCronTz`](lean4/Gift/Semantics/Gift24_StreamingBackpressureAndCronTz.lean) | 流式背压守恒与 Cron/时区调度确定性 | `SPEC-M3`, `SPEC-M4` |
| 25 | [`Gift25_DbspIncrementalViewZSet`](lean4/Gift/Semantics/Gift25_DbspIncrementalViewZSet.lean) | DBSP 增量视图维护与 $\mathbb{Z}$-Set 群同态性 | `SPEC-M3` |
| 33 | [`Gift33_BidirectionalSchemaLensMigration`](lean4/Gift/Semantics/Gift33_BidirectionalSchemaLensMigration.lean) | 双向模式透镜（Schema Lens）零停机迁移往返定律 | `SPEC-M3`, `SPEC-M6` |
| 34 | [`Gift34_SimdLaneEquivAndUndoJournal`](lean4/Gift/Semantics/Gift34_SimdLaneEquivAndUndoJournal.lean) | SIMD 通道语义等价与撤销日志（Undo Journal）原子回滚 | `SPEC-M2`, `SPEC-M6` |
| 45 | [`Gift45_SsaDominanceAndLivenessPass`](lean4/Gift/Semantics/Gift45_SsaDominanceAndLivenessPass.lean) | SSA 支配树、活跃性分析与寄存器分配保义性 | `SPEC-M6` |
| 61 | [`Gift61_Hop2_StaticSemanticsParetoAndFullChain`](lean4/Gift/Semantics/Gift61_Hop2_StaticSemanticsParetoAndFullChain.lean) | Hop 2 静态语义（类型、效应与所有权）Pareto 最优性与全链保持定理 | `SPEC-M1`, `SPEC-M2`, `SPEC-M3`, `SPEC-CONST-00` |

## 4. Distributed（分布式共识、并发与因果一致，9 模块）

| 编号 | 模块名称 | 核心证明对象 | 对应规范 |
| :---: | :--- | :--- | :--- |
| 06 | [`Gift06_DistributedCalmMpstLocks`](lean4/Gift/Distributed/Gift06_DistributedCalmMpstLocks.lean) | CALM 单调性、多方会话类型（MPST）与分布式锁安全 | `SPEC-M4` |
| 17 | [`Gift17_StructuredConcurrencyCancelDst`](lean4/Gift/Distributed/Gift17_StructuredConcurrencyCancelDst.lean) | 结构化并发、协作取消与确定性模拟测试（DST）复现 | `SPEC-M4` |
| 26 | [`Gift26_LivenessWellFoundedAndFairness`](lean4/Gift/Distributed/Gift26_LivenessWellFoundedAndFairness.lean) | 良基归纳活性（Liveness）与弱/强公平性调度 | `SPEC-M4` |
| 29 | [`Gift29_EscrowCrdtZeroCoordSafety`](lean4/Gift/Distributed/Gift29_EscrowCrdtZeroCoordSafety.lean) | 托管（Escrow）配额分配与 CRDT 零协调不变量 | `SPEC-M4` |
| 30 | [`Gift30_QuorumConsensusRaftSafety`](lean4/Gift/Distributed/Gift30_QuorumConsensusRaftSafety.lean) | 多数派法定人数交集与 Raft 日志匹配安全性 | `SPEC-M4` |
| 42 | [`Gift42_CapTheoremAndBft3fPlus1Law5`](lean4/Gift/Distributed/Gift42_CapTheoremAndBft3fPlus1Law5.lean) | Gilbert-Lynch CAP 不可能性与 BFT $3f+1$ 下界（第五定律） | `SPEC-M4`, `SPEC-CONST-00` |
| 43 | [`Gift43_LamportClocksAndVectorCausality`](lean4/Gift/Distributed/Gift43_LamportClocksAndVectorCausality.lean) | Lamport 逻辑时钟与向量时钟因果偏序同构 | `SPEC-M4` |
| 53 | [`Gift53_NoetherFrameAndAtomicityProof`](lean4/Gift/Distributed/Gift53_NoetherFrameAndAtomicityProof.lean) | Noether 守恒框架与分布式事务原子性证明 | `SPEC-M4`, `SPEC-CONST-00` |
| 62 | [`Gift62_Hop3_LoweringDistributedParetoAndFullChain`](lean4/Gift/Distributed/Gift62_Hop3_LoweringDistributedParetoAndFullChain.lean) | Hop 3 降级与分布式语义 Pareto 最优性及全链保持定理 | `SPEC-M4`, `SPEC-M6`, `SPEC-CONST-00` |

## 5. Security（信息流、沙箱、策略与溯源安全，7 模块）

| 编号 | 模块名称 | 核心证明对象 | 对应规范 |
| :---: | :--- | :--- | :--- |
| 07 | [`Gift07_SecurityIfcTiniConstantTime`](lean4/Gift/Security/Gift07_SecurityIfcTiniConstantTime.lean) | 信息流控制（IFC）、终止不敏感非干涉（TINI）与恒定时间 | `SPEC-M5` |
| 19 | [`Gift19_SupplyChainCapabilitySandbox`](lean4/Gift/Security/Gift19_SupplyChainCapabilitySandbox.lean) | 供应链最小权限能力沙箱与依赖权限隔离 | `SPEC-M5` |
| 20 | [`Gift20_ZoneCFfiPanicFirewall`](lean4/Gift/Security/Gift20_ZoneCFfiPanicFirewall.lean) | Zone C 外部函数接口（FFI）边界隔离与 Panic 防火墙 | `SPEC-M2`, `SPEC-M5` |
| 21 | [`Gift21_AiAgentUntrustedPolicyGate`](lean4/Gift/Security/Gift21_AiAgentUntrustedPolicyGate.lean) | AI 代理不可信输入隔离与策略门禁（Policy Gate） | `SPEC-M5` |
| 27 | [`Gift27_ZanzibarRebacAndZedToken`](lean4/Gift/Security/Gift27_ZanzibarRebacAndZedToken.lean) | Zanzibar 关系型访问控制（ReBAC）与 ZedToken 因果一致 | `SPEC-M5` |
| 35 | [`Gift35_ObservabilityObsSafeCardinality`](lean4/Gift/Security/Gift35_ObservabilityObsSafeCardinality.lean) | 可观测性 `ObsSafe` 防泄露属性与指标基数有界性 | `SPEC-M5` |
| 44 | [`Gift44_MerkleTreeBlake3AndSlsaBinding`](lean4/Gift/Security/Gift44_MerkleTreeBlake3AndSlsaBinding.lean) | BLAKE3 Merkle 树抗碰撞承诺与 SLSA 构建溯源绑定 | `SPEC-M5`, `SPEC-M6` |

## 6. Wall2（证明承载内核与自动验证证书，6 模块）

| 编号 | 模块名称 | 核心证明对象 | 对应规范 |
| :---: | :--- | :--- | :--- |
| 02 | [`Gift02_Wall2Gfc1Kernel`](lean4/Gift/Wall2/Gift02_Wall2Gfc1Kernel.lean) | Wall 2 三原语 GFC1 证明检查内核健全性 | `SPEC-M8`, `SPEC-CONST-00` |
| 22 | [`Gift22_NonlinearPolyConeIntervalCert`](lean4/Gift/Wall2/Gift22_NonlinearPolyConeIntervalCert.lean) | 非线性多面体锥与区间算术证书校验健全性 | `SPEC-M8` |
| 31 | [`Gift31_MarcoMusAndWitnessSoundness`](lean4/Gift/Wall2/Gift31_MarcoMusAndWitnessSoundness.lean) | MARCO 极小不可满足子集（MUS）与反例见证正确性 | `SPEC-M8` |
| 40 | [`Gift40_ChcFixedPointAndAssumeGuarantee`](lean4/Gift/Wall2/Gift40_ChcFixedPointAndAssumeGuarantee.lean) | Knaster-Tarski CHC 最小不动点与假设-保证循环归纳 | `SPEC-M8` |
| 54 | [`Gift54_Wall2Rust0AndEvidenceLattice`](lean4/Gift/Wall2/Gift54_Wall2Rust0AndEvidenceLattice.lean) | Wall 2 `Rust-0` 目标降级与证据格（Evidence Lattice）单调性 | `SPEC-M8`, `SPEC-M6` |
| 63 | [`Gift63_Hop4_MachineWall2ParetoAndFullChain`](lean4/Gift/Wall2/Gift63_Hop4_MachineWall2ParetoAndFullChain.lean) | Hop 4 机器执行与 Wall 2 证明内核 Pareto 最优性及全链保持定理 | `SPEC-M6`, `SPEC-M8`, `SPEC-CONST-00` |

## 7. Integration（跨特性与端到端全栈融合，8 模块）

| 编号 | 模块名称 | 核心证明对象 | 对应规范 |
| :---: | :--- | :--- | :--- |
| 13 | [`Gift13_UnifiedCrossFeatureSoundness`](lean4/Gift/Integration/Gift13_UnifiedCrossFeatureSoundness.lean) | 跨特性统一元理论（类型、所有权、效应与安全正交兼容） | `SPEC-M1..M8`, `SPEC-CONST-00` |
| 15 | [`Gift15_FourTracksUnifiedPillar`](lean4/Gift/Integration/Gift15_FourTracksUnifiedPillar.lean) | 语法、语义、分布式与验证四轨道统一支柱定理 | `SPEC-M1..M8` |
| 48 | [`Gift48_EndToEndWholeStackFusion`](lean4/Gift/Integration/Gift48_EndToEndWholeStackFusion.lean) | 端到端全栈融合主定理及具体实例化（`concreteGiftStack` 至运行时的保义闭环） | `SPEC-M1..M8`, `SPEC-CONST-00` |
| 52 | [`Gift52_ParadigmSeamAndControlClosure`](lean4/Gift/Integration/Gift52_ParadigmSeamAndControlClosure.lean) | 跨范式边界（命令式/函数式/分布式/验证）与控制流闭环 | `SPEC-M1..M8` |
| 55 | [`Gift55_Grand16CellCompositionalFusion`](lean4/Gift/Integration/Gift55_Grand16CellCompositionalFusion.lean) | 16 单元正交矩阵组合融合总定理 | `SPEC-M1..M8`, `SPEC-CONST-00` |
| 58 | [`Gift58_UnifiedV3ClosureAndSoundness`](lean4/Gift/Integration/Gift58_UnifiedV3ClosureAndSoundness.lean) | ADR-071 统一 v3 闭环健全性（`Outcome4` 重试安全、`with_lease` 提前退出线性清理、`Qual` 安全格非干涉、名义货币与 SI 量纲隔离、`while ... decreases` 良基终止性） | `SPEC-M1`, `SPEC-M2`, `SPEC-M5`, `SPEC-M8` |
| 59 | [`Gift59_ParetoOptimalityFoundations`](lean4/Gift/Integration/Gift59_ParetoOptimalityFoundations.lean) | 多目标 Pareto 支配关系基础、全局前沿最优性及 Gift v3.0 支配 v2.4 定理 | `SPEC-M1..M8`, `SPEC-CONST-00` |
| 64 | [`Gift64_Grand16CellAndParetoMasterTheorem`](lean4/Gift/Integration/Gift64_Grand16CellAndParetoMasterTheorem.lean) | 16 单元四跳全链融合与全局 Pareto 前沿主定理（`grand_16cell_full_chain_and_pareto_master`） | `SPEC-M1..M8`, `SPEC-CONST-00` |
