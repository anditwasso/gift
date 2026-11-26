# Gift 形式化定理与规范追溯索引

本索引建立 `proofs/lean4/` 下全部 57 个 Lean 4.36.0 证明模块与七大验证域（Core / Frontend / Semantics / Distributed / Security / Wall2 / Integration）及规范体系（`SPEC-M1` 至 `SPEC-M8`、`SPEC-CONST-00`）之间的一一追溯映射。

## 域分布汇总

| 验证域 | 模块数量 | 覆盖规范范围 |
| :--- | :---: | :--- |
| Core | 12 | `SPEC-M1`, `SPEC-M2`, `SPEC-M4`, `SPEC-M5`, `SPEC-M6`, `SPEC-CONST-00` |
| Frontend | 8 | `SPEC-M1`, `SPEC-M6`, `SPEC-M7`, `SPEC-CONST-00` |
| Semantics | 12 | `SPEC-M1`, `SPEC-M2`, `SPEC-M3`, `SPEC-M4`, `SPEC-M5`, `SPEC-M6` |
| Distributed | 8 | `SPEC-M4`, `SPEC-CONST-00` |
| Security | 7 | `SPEC-M2`, `SPEC-M5`, `SPEC-M6` |
| Wall2 | 5 | `SPEC-M6`, `SPEC-M8`, `SPEC-CONST-00` |
| Integration | 5 | `SPEC-M1..M8`, `SPEC-CONST-00` |
| **合计** | **57** | **全规范闭环覆盖** |

## 1. Core（核心演算、所有权与类型论基础，12 模块）

| 编号 | 模块名称 | 核心证明对象 | 对应规范 |
| :---: | :--- | :--- | :--- |
| 01 | `Gift01_CoreSoundness` | 核心演算 $\lambda_{\text{Gift}}$ 进展性、保持性与类型健全性 | `SPEC-M1`, `SPEC-CONST-00` |
| 03 | `Gift03_Mvs2aOwnershipPerceus` | MVS-2A 非词法借用所有权与 Perceus 引用计数复用安全 | `SPEC-M2` |
| 11 | `Gift11_CoherenceOrphanRuleAndWire` | 协议实现一致性、孤儿规则与线格式确定性 | `SPEC-M1`, `SPEC-M6` |
| 16 | `Gift16_ErgonomicsAndLanguagePitfallFixes` | 语言人机工程不变量与已知语言陷阱消除证明 | `SPEC-M1`, `SPEC-CONST-00` |
| 36 | `Gift36_CoreM0DoubleBufferAndBumpArena` | `core_m0` 双缓冲切换安全与 Bump Arena 区域内存释放 | `SPEC-M2` |
| 37 | `Gift37_VarianceSubtypingInvariance` | 型变规则、可变引用不变性及协变引用不健全反例 | `SPEC-M1` |
| 38 | `Gift38_LogicalRelationsStrongNorm` | Tait/Girard 逻辑关系与纯片段强规范化定理 | `SPEC-M1` |
| 39 | `Gift39_SeparationLogicFrameRule` | 分离逻辑框架规则（Frame Rule）与堆局部性 | `SPEC-M2` |
| 41 | `Gift41_HaltingRiceDiagonalizationLaw1` | 停机不可判定性、Rice 定理与对角化界限（第一定律） | `SPEC-CONST-00` |
| 46 | `Gift46_ReynoldsParametricityFreeTheorems` | Reynolds 参数多态性与 Wadler 自由定理 | `SPEC-M1` |
| 47 | `Gift47_LinearAffineTypesAndSessionDuality` | 线性/仿射资源精确消费与会话类型对偶性 | `SPEC-M2`, `SPEC-M4` |
| 57 | `Gift57_PerceusAndZoneCSoundness` | Perceus 内存管理与 Zone C 边界交互联合健全性 | `SPEC-M2`, `SPEC-M5` |

## 2. Frontend（前端文法、推断与局部性契约，8 模块）

| 编号 | 模块名称 | 核心证明对象 | 对应规范 |
| :---: | :--- | :--- | :--- |
| 12 | `Gift12_CausalUiPass5AndGrammarLL2` | Pass-5 因果 UI 投影与 LL(2) 语法片段无歧义性 | `SPEC-M6`, `SPEC-M7` |
| 14 | `Gift14_Complete44LL1Grammar` | 完整 44 产生式 LL(1) 文法预测分析表无冲突性 | `SPEC-M7` |
| 28 | `Gift28_MarangetPatternMatrixSoundness` | Maranget 模式匹配矩阵完备性与冗余分支判定健全性 | `SPEC-M1`, `SPEC-M7` |
| 32 | `Gift32_BidirectionalUnificationMgu` | 双向类型检查与 Robinson 最一般合一子（MGU）正确性 | `SPEC-M1`, `SPEC-M7` |
| 49 | `Gift49_OmegaElaborationSoundness` | 表面语法至核心演算繁化（Elaboration）保义性 | `SPEC-M7` |
| 50 | `Gift50_FrontEndLocalityAndContracts` | 前端词法/模块局部性与接口契约归约正确性 | `SPEC-M7`, `SPEC-CONST-00` |
| 51 | `Gift51_FinalFrontendSyntaxProof` | 冻结前端语法闭环与无损格式化往返定理 | `SPEC-M7` |
| 56 | `Gift56_Complete44LL1AndShannonProof` | 44 产生式 LL(1) 完备性与语法编码 Shannon 熵下界 | `SPEC-M7`, `SPEC-CONST-00` |

## 3. Semantics（效应、数据代数与编译降级语义，12 模块）

| 编号 | 模块名称 | 核心证明对象 | 对应规范 |
| :---: | :--- | :--- | :--- |
| 04 | `Gift04_EffectRowHandlerSoundness` | 代数效应行多态与处理器（Handler）进展与保持 | `SPEC-M3` |
| 05 | `Gift05_PersistedCpsCrashBisim` | 持久化 CPS 变换与崩溃恢复双模拟等价性 | `SPEC-M3`, `SPEC-M4` |
| 08 | `Gift08_TotalF64OrderAndDecimalDim` | 全序 `TotalF64`、定点数 `Decimal` 运算与物理量纲安全 | `SPEC-M1`, `SPEC-M3` |
| 09 | `Gift09_RelPlanQueryAlgebraRls` | 关系查询代数 `RelPlan` 等价重写与行级安全（RLS） | `SPEC-M3`, `SPEC-M5` |
| 10 | `Gift10_CompilerPassSimulation` | 编译器多遍降级前向/后向语义模拟定理 | `SPEC-M6` |
| 18 | `Gift18_IncrementalSalsaAndCacheSoundness` | Salsa 增量查询与构建缓存等价性（From-Scratch 等价） | `SPEC-M6` |
| 23 | `Gift23_GiftVmBytecodeIsaAndFuel` | `gift-vm` 字节码指令集小步语义与燃料（Fuel）终止性 | `SPEC-M6` |
| 24 | `Gift24_StreamingBackpressureAndCronTz` | 流式背压守恒与 Cron/时区调度确定性 | `SPEC-M3`, `SPEC-M4` |
| 25 | `Gift25_DbspIncrementalViewZSet` | DBSP 增量视图维护与 $\mathbb{Z}$-Set 群同态性 | `SPEC-M3` |
| 33 | `Gift33_BidirectionalSchemaLensMigration` | 双向模式透镜（Schema Lens）零停机迁移往返定律 | `SPEC-M3`, `SPEC-M6` |
| 34 | `Gift34_SimdLaneEquivAndUndoJournal` | SIMD 通道语义等价与撤销日志（Undo Journal）原子回滚 | `SPEC-M2`, `SPEC-M6` |
| 45 | `Gift45_SsaDominanceAndLivenessPass` | SSA 支配树、活跃性分析与寄存器分配保义性 | `SPEC-M6` |

## 4. Distributed（分布式共识、并发与因果一致，8 模块）

| 编号 | 模块名称 | 核心证明对象 | 对应规范 |
| :---: | :--- | :--- | :--- |
| 06 | `Gift06_DistributedCalmMpstLocks` | CALM 单调性、多方会话类型（MPST）与分布式锁安全 | `SPEC-M4` |
| 17 | `Gift17_StructuredConcurrencyCancelDst` | 结构化并发、协作取消与确定性模拟测试（DST）复现 | `SPEC-M4` |
| 26 | `Gift26_LivenessWellFoundedAndFairness` | 良基归纳活性（Liveness）与弱/强公平性调度 | `SPEC-M4` |
| 29 | `Gift29_EscrowCrdtZeroCoordSafety` | 托管（Escrow）配额分配与 CRDT 零协调不变量 | `SPEC-M4` |
| 30 | `Gift30_QuorumConsensusRaftSafety` | 多数派法定人数交集与 Raft 日志匹配安全性 | `SPEC-M4` |
| 42 | `Gift42_CapTheoremAndBft3fPlus1Law5` | Gilbert-Lynch CAP 不可能性与 BFT $3f+1$ 下界（第五定律） | `SPEC-M4`, `SPEC-CONST-00` |
| 43 | `Gift43_LamportClocksAndVectorCausality` | Lamport 逻辑时钟与向量时钟因果偏序同构 | `SPEC-M4` |
| 53 | `Gift53_NoetherFrameAndAtomicityProof` | Noether 守恒框架与分布式事务原子性证明 | `SPEC-M4`, `SPEC-CONST-00` |

## 5. Security（信息流、沙箱、策略与溯源安全，7 模块）

| 编号 | 模块名称 | 核心证明对象 | 对应规范 |
| :---: | :--- | :--- | :--- |
| 07 | `Gift07_SecurityIfcTiniConstantTime` | 信息流控制（IFC）、终止不敏感非干涉（TINI）与恒定时间 | `SPEC-M5` |
| 19 | `Gift19_SupplyChainCapabilitySandbox` | 供应链最小权限能力沙箱与依赖权限隔离 | `SPEC-M5` |
| 20 | `Gift20_ZoneCFfiPanicFirewall` | Zone C 外部函数接口（FFI）边界隔离与 Panic 防火墙 | `SPEC-M2`, `SPEC-M5` |
| 21 | `Gift21_AiAgentUntrustedPolicyGate` | AI 代理不可信输入隔离与策略门禁（Policy Gate） | `SPEC-M5` |
| 27 | `Gift27_ZanzibarRebacAndZedToken` | Zanzibar 关系型访问控制（ReBAC）与 ZedToken 因果一致 | `SPEC-M5` |
| 35 | `Gift35_ObservabilityObsSafeCardinality` | 可观测性 `ObsSafe` 防泄露属性与指标基数有界性 | `SPEC-M5` |
| 44 | `Gift44_MerkleTreeBlake3AndSlsaBinding` | BLAKE3 Merkle 树抗碰撞承诺与 SLSA 构建溯源绑定 | `SPEC-M5`, `SPEC-M6` |

## 6. Wall2（证明承载内核与自动验证证书，5 模块）

| 编号 | 模块名称 | 核心证明对象 | 对应规范 |
| :---: | :--- | :--- | :--- |
| 02 | `Gift02_Wall2Gfc1Kernel` | Wall 2 三原语 GFC1 证明检查内核健全性 | `SPEC-M8`, `SPEC-CONST-00` |
| 22 | `Gift22_NonlinearPolyConeIntervalCert` | 非线性多面体锥与区间算术证书校验健全性 | `SPEC-M8` |
| 31 | `Gift31_MarcoMusAndWitnessSoundness` | MARCO 极小不可满足子集（MUS）与反例见证正确性 | `SPEC-M8` |
| 40 | `Gift40_ChcFixedPointAndAssumeGuarantee` | Knaster-Tarski CHC 最小不动点与假设-保证循环归纳 | `SPEC-M8` |
| 54 | `Gift54_Wall2Rust0AndEvidenceLattice` | Wall 2 `Rust-0` 目标降级与证据格（Evidence Lattice）单调性 | `SPEC-M8`, `SPEC-M6` |

## 7. Integration（跨特性与端到端全栈融合，5 模块）

| 编号 | 模块名称 | 核心证明对象 | 对应规范 |
| :---: | :--- | :--- | :--- |
| 13 | `Gift13_UnifiedCrossFeatureSoundness` | 跨特性统一元理论（类型、所有权、效应与安全正交兼容） | `SPEC-M1..M8`, `SPEC-CONST-00` |
| 15 | `Gift15_FourTracksUnifiedPillar` | 语法、语义、分布式与验证四轨道统一支柱定理 | `SPEC-M1..M8` |
| 48 | `Gift48_EndToEndWholeStackFusion` | 端到端全栈融合主定理（源码至运行时的保义闭环） | `SPEC-M1..M8`, `SPEC-CONST-00` |
| 52 | `Gift52_ParadigmSeamAndControlClosure` | 跨范式边界（命令式/函数式/分布式/验证）与控制流闭环 | `SPEC-M1..M8` |
| 55 | `Gift55_Grand16CellCompositionalFusion` | 16 单元正交矩阵组合融合总定理 | `SPEC-M1..M8`, `SPEC-CONST-00` |
