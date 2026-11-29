# Gift 唯一单仓全系统状态总表（只读自动投影）

> **重要声明**：本文件一至三节由纯 Rust 引擎 `giftc docs-sync`（`@spec(SPEC-M5)`）依据规范 YAML Frontmatter、Lean/Rust `@spec` 标签及 `blake3` 哈希实时计算生成，**严禁人工手写或静态篡改数字**；第四节为 Wave 2 Track 10（Phase L）同步自 [OPEN_GAPS.md](../OPEN_GAPS.md#38-历史义务的现行状态与验收边界wave-2-track-10-精准回写) 与 [REQUIREMENTS_TRACEABILITY_MATRIX.md](governance/REQUIREMENTS_TRACEABILITY_MATRIX.md#3-历史工程义务与现行消费者映射wave-2-track-10-精准回写) 的历史义务、架构缺口与具名外部阻塞总览。

## 一、外部系统完备性矩阵（$I_5 \times O_4 \times 4$ 性质基 = 20 格可证区 $\sqcup$ 显式边界 100% 零空格）

> 性质基覆写坐标：**Alpern–Schneider Safety / Liveness + Clarkson–Schneider Hyperproperty + Pareto 最优**。

| 输入空间 \ 输出面 | **$O_1$ 编译产物 / 证书** | **$O_2$ 运行期足迹** | **$O_3$ 故障与安全表现** | **$O_4$ 人机认知投影** |
|---|---|---|---|---|
| **$I_1$ 源码与编辑流** | **已证**: `SPEC-CONST-00, SPEC-HB-01, SPEC-INFO-01, SPEC-M1, SPEC-M2, SPEC-M3, SPEC-M4, SPEC-RULEBOOK-01, SPEC-M8, SPEC-LIFT-01` <br> **边界**: `HB-04` 多态递归停机截断 | **已证**: `SPEC-CONST-00, SPEC-M4, SPEC-RULEBOOK-01, SPEC-M8` <br> **边界**: `HB-05` 编译期常量与目标派生栈界(<=thread_stack/4) | **已证**: `SPEC-CONST-00, SPEC-HB-01, SPEC-M1, SPEC-M3, SPEC-M4, SPEC-RULEBOOK-01, SPEC-M8, SPEC-LIFT-01` <br> **边界**: `HB-01` QF_NIA 非线性须显式守卫 | **已证**: `SPEC-CONST-00, SPEC-INFO-01, SPEC-M2, SPEC-RULEBOOK-01, SPEC-M8, SPEC-INDEX-00, SPEC-INFO-02` <br> **边界**: `DEL-01` 仅支持统一语法主风格投影 |
| **$I_2$ 构建与硬件环境** | **已证**: `SPEC-CONST-00, SPEC-WORKFLOW-01, SPEC-M5, SPEC-RULEBOOK-01, SPEC-PQC-01, SPEC-M8` <br> **边界**: `DEL-02` 目标锁死 Rust 2024 零 unsafe | **已证**: `SPEC-CONST-00, SPEC-M5, SPEC-RULEBOOK-01, SPEC-M8` <br> **边界**: `HB-06` SIMD/ALU 时钟周期依赖宿主机 | **已证**: `SPEC-CONST-00, SPEC-RULEBOOK-01, SPEC-PQC-01, SPEC-M8` <br> **边界**: `HB-03` ECC/物理比特翻转交硬件边界 | **已证**: `SPEC-CONST-00, SPEC-WORKFLOW-01, SPEC-M5, SPEC-RULEBOOK-01, SPEC-M8, SPEC-INDEX-00, SPEC-INFO-02` <br> **边界**: `DEL-03` 未安装 `lean` 时诚实报静态 audit |
| **$I_3$ 运行时外部世界** | **已证**: `SPEC-CONST-00, SPEC-HB-01, SPEC-M4, SPEC-RULEBOOK-01, SPEC-M8, SPEC-LIFT-01` <br> **边界**: `HB-02` Zone-C 外部 FFI 不透明原子契约 | **已证**: `SPEC-CONST-00, SPEC-M4, SPEC-M6, SPEC-RULEBOOK-01, SPEC-M8` <br> **边界**: `HB-07` 外部网络 RTT 非编译器可控 | **已证**: `SPEC-CONST-00, SPEC-HB-01, SPEC-M4, SPEC-RULEBOOK-01, SPEC-M8, SPEC-LIFT-01` <br> **边界**: `HB-01` 外部实时非线性需 runtime guard | **已证**: `SPEC-CONST-00, SPEC-M6, SPEC-RULEBOOK-01, SPEC-M8, SPEC-INDEX-00, SPEC-INFO-02` <br> **边界**: `DEL-05` 端口观测仅暴露类型化遥测 |
| **$I_4$ 物理故障与对抗** | **已证**: `SPEC-CONST-00, SPEC-HB-01, SPEC-M1, SPEC-M4, SPEC-RULEBOOK-01, SPEC-PQC-01, SPEC-M8` <br> **边界**: `HB-08` 对抗样本畸形 CST 回退 ErrorNode | **已证**: `SPEC-CONST-00, SPEC-M4, SPEC-RULEBOOK-01, SPEC-M8` <br> **边界**: `DEL-04` 4 态恢复格 (`FatalUnknown` 禁重试) | **已证**: `SPEC-CONST-00, SPEC-HB-01, SPEC-M1, SPEC-M4, SPEC-RULEBOOK-01, SPEC-PQC-01, SPEC-M8, SPEC-M7` <br> **边界**: `DEL-06` Trojan Source Bidi 零宽容拒止 | **已证**: `SPEC-CONST-00, SPEC-RULEBOOK-01, SPEC-M8, SPEC-INDEX-00, SPEC-M7, SPEC-INFO-02` <br> **边界**: `DEL-07` 故障反例直达悬停与诊断流 |
| **$I_5$ 时间与版本演化** | **已证**: `SPEC-CONST-00, SPEC-WORKFLOW-01, SPEC-INFO-01, SPEC-M2, SPEC-M3, SPEC-M5, SPEC-RULEBOOK-01, SPEC-PQC-01, SPEC-M8, SPEC-LIFT-01` <br> **边界**: `DEL-08` `edition` + `schema.lock` 防崖告警 | **已证**: `SPEC-CONST-00, SPEC-M5, SPEC-M6, SPEC-RULEBOOK-01, SPEC-M8` <br> **边界**: `DEL-09` 热字段禁止静默超 64B 缓存行 | **已证**: `SPEC-CONST-00, SPEC-M3, SPEC-RULEBOOK-01, SPEC-PQC-01, SPEC-M8, SPEC-M7, SPEC-LIFT-01` <br> **边界**: `DEL-10` 跨版迁移禁止静默语义降级 | **已证**: `SPEC-CONST-00, SPEC-WORKFLOW-01, SPEC-INFO-01, SPEC-M2, SPEC-M5, SPEC-M6, SPEC-RULEBOOK-01, SPEC-M8, SPEC-INDEX-00, SPEC-M7, SPEC-INFO-02` <br> **边界**: `DEL-10` `giftc docs-sync --verify-ssot` |

## 二、内部理论完备性矩阵（6 大 CS 学科 $\times$ 7 轴性质 + 2 现实维）

| CS 学科域 | Lean 4 模块数 | 实测定理/引理总数 | 覆盖 7 轴性质（`@axis`） | 归属 Lean 模块清单 |
|---|---|---|---|---|
| **DataAndTooling** | 8 | 136 | `DeterminismAndNumerics`, `GrammarAndTooling`, `SecurityAndIsolation` | `Gift35_ObservabilityObsSafeCardinality`(5)、`Gift08_TotalF64OrderAndDecimalDim`(25)、`Gift09_RelPlanQueryAlgebraRls`(15)、`Gift18_IncrementalSalsaAndCacheSoundness`(24)、`Gift25_DbspIncrementalViewZSet`(24)、`Gift33_BidirectionalSchemaLensMigration`(11)、`Gift66_OptimizerAndLspSoundness`(14)、`Gift67_SemanticLiftingAndSourceMapSoundness`(18) |
| **DistributedSystems** | 11 | 252 | `ConcurrencyAndDistribution` | `Gift06_DistributedCalmMpstLocks`(29)、`Gift17_StructuredConcurrencyCancelDst`(47)、`Gift26_LivenessWellFoundedAndFairness`(19)、`Gift29_EscrowCrdtZeroCoordSafety`(33)、`Gift30_QuorumConsensusRaftSafety`(15)、`Gift42_CapTheoremAndBft3fPlus1Law5`(26)、`Gift43_LamportClocksAndVectorCausality`(20)、`Gift53_NoetherFrameAndAtomicityProof`(10)、`Gift62_Hop3_LoweringDistributedParetoAndFullChain`(25)、`Gift05_PersistedCpsCrashBisim`(20)、`Gift24_StreamingBackpressureAndCronTz`(8) |
| **FormalVerificationAndLogic** | 16 | 331 | `DeterminismAndNumerics`, `MemoryAndResourceSafety`, `TypeAndEffectSoundness`, `VerificationAndTCB` | `Gift38_LogicalRelationsStrongNorm`(36)、`Gift39_SeparationLogicFrameRule`(36)、`Gift41_HaltingRiceDiagonalizationLaw1`(11)、`Gift59_ParetoOptimalityFoundations`(18)、`Gift49_OmegaElaborationSoundness`(14)、`Gift13_UnifiedCrossFeatureSoundness`(41)、`Gift15_FourTracksUnifiedPillar`(21)、`Gift48_EndToEndWholeStackFusion`(5)、`Gift55_Grand16CellCompositionalFusion`(9)、`Gift58_UnifiedV3ClosureAndSoundness`(15)、`Gift64_Grand16CellAndParetoMasterTheorem`(11)、`Gift02_Wall2Gfc1Kernel`(32)、`Gift22_NonlinearPolyConeIntervalCert`(19)、`Gift31_MarcoMusAndWitnessSoundness`(27)、`Gift40_ChcFixedPointAndAssumeGuarantee`(21)、`Gift54_Wall2Rust0AndEvidenceLattice`(15) |
| **SecurityAndCryptography** | 7 | 116 | `SecurityAndIsolation` | `Gift07_SecurityIfcTiniConstantTime`(32)、`Gift19_SupplyChainCapabilitySandbox`(17)、`Gift20_ZoneCFfiPanicFirewall`(20)、`Gift21_AiAgentUntrustedPolicyGate`(13)、`Gift27_ZanzibarRebacAndZedToken`(11)、`Gift44_MerkleTreeBlake3AndSlsaBinding`(14)、`Gift69_CapabilityAndTimeTravel`(9) |
| **SystemsAndMemory** | 10 | 186 | `DeterminismAndNumerics`, `MemoryAndResourceSafety`, `SecurityAndIsolation`, `VerificationAndTCB` | `Gift03_Mvs2aOwnershipPerceus`(25)、`Gift36_CoreM0DoubleBufferAndBumpArena`(6)、`Gift57_PerceusAndZoneCSoundness`(9)、`Gift65_Rust0SpeedPareto`(16)、`Gift70_OutliningAnd3ZoneClosure`(34)、`Gift10_CompilerPassSimulation`(19)、`Gift23_GiftVmBytecodeIsaAndFuel`(12)、`Gift34_SimdLaneEquivAndUndoJournal`(13)、`Gift45_SsaDominanceAndLivenessPass`(22)、`Gift63_Hop4_MachineWall2ParetoAndFullChain`(30) |
| **TypeTheoryAndPL** | 19 | 525 | `DeterminismAndNumerics`, `GrammarAndTooling`, `MemoryAndResourceSafety`, `TypeAndEffectSoundness` | `Gift01_CoreSoundness`(34)、`Gift11_CoherenceOrphanRuleAndWire`(20)、`Gift16_ErgonomicsAndLanguagePitfallFixes`(37)、`Gift37_VarianceSubtypingInvariance`(35)、`Gift46_ReynoldsParametricityFreeTheorems`(22)、`Gift47_LinearAffineTypesAndSessionDuality`(8)、`SharedKernelIr`(30)、`Gift12_CausalUiPass5AndGrammarLL2`(27)、`Gift14_Complete44LL1Grammar`(23)、`Gift28_MarangetPatternMatrixSoundness`(44)、`Gift32_BidirectionalUnificationMgu`(24)、`Gift50_FrontEndLocalityAndContracts`(5)、`Gift51_FinalFrontendSyntaxProof`(10)、`Gift56_Complete44LL1AndShannonProof`(23)、`Gift60_Hop1_SurfaceSyntaxParetoAndFullChain`(35)、`Gift68_TargetDerivedSyntaxQuotient`(68)、`Gift52_ParadigmSeamAndControlClosure`(14)、`Gift04_EffectRowHandlerSoundness`(30)、`Gift61_Hop2_StaticSemanticsParetoAndFullChain`(36) |

### 两个正交现实维度覆写
- **现实维 1 · 人机认知与交互 UX 维**：`FE-01..FE-07`、双模式无损 `rowan` CST、`pretty` 88 列幂等排版、LSP `textDocument/inlayHint`（`lsp-types` 透视合成位宽 `: u8` 与 `✓ Wall2`）及 `< 800` Token `llms.txt` 同义词表。
- **现实维 2 · 物理运维与全生命周期演化维**：`gift.toml` Edition、`giftc migrate` 无损迁移、`schema.lock` 防崖告警（`E-RANGE-PORT-OVERFLOW` / `W-OWN-LAYOUT-WIDENED`）、`ops_repro`、`blake3` 失步引擎与 24 张 ISO/IEC/IEEE 42010 SVG 图谱。

## 三、三方 BLAKE3 同步台账（`docs/.sync_lock.json`）与全仓实测总表

| 规范 ID | 权威正文 (`Spec`) | 学科 / 轴 (`YAML`) | Spec `blake3` (前12位) | Lean4 模块 / 定理数 | Lean `blake3` | Rust 绑定文件数 | Rust `blake3` | 状态 |
|---|---|---|---|---|---|---|---|---|
| `SPEC-CONST-00` | `docs/spec/00_CONSTITUTION_AND_NUMBERS.md` | `Meta/Foundations` / `Constitutional-SSOT` | `4b2be448d80b` | 6 模块 / **167** 定理 | `8da0bb058b19` | 8 | `b3b898e0f1f2` | `IN_SYNC` |
| `SPEC-HB-01` | `docs/spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md` | `Formal-Methods/Decidability` / `Honest-Boundary-Constitution` | `07a6c4d592e2` | 1 模块 / **15** 定理 | `7fab3147f5dd` | 1 | `45d1aa063b2b` | `IN_SYNC` |
| `SPEC-INDEX-00` | `docs/spec/README.md` | `Meta/Information-Org` / `Canonical-Spec-Index` | `56726c4863e1` | 1 模块 / **15** 定理 | `7fab3147f5dd` | 1 | `86245c6661d0` | `IN_SYNC` |
| `SPEC-INFO-01` | `docs/spec/INFORMATION_REPRESENTATION_STANDARD.md` | `Meta/Information-Org` / `Zero-Drift-Projection` | `04e4e9521f58` | 1 模块 / **9** 定理 | `2a134b701588` | 1 | `729ae864182e` | `IN_SYNC` |
| `SPEC-INFO-02` | `docs/spec/WORLD_STANDARD_DOCS_ARCHITECTURE.md` | `Information-Architecture` / `6Dim-Zero-Drift` | `2ad4b6fc6903` | 2 模块 / **91** 定理 | `470e2d81fcfe` | 1 | `729ae864182e` | `IN_SYNC` |
| `SPEC-LIFT-01` | `docs/spec/SEMANTIC_LIFTER_BOUNDARY_SPEC.md` | `Compiler/Interop-Lifting` / `Differential-Lifter-Boundary` | `8203460d1b99` | 1 模块 / **15** 定理 | `7fab3147f5dd` | 1 | `f264f4384a8f` | `IN_SYNC` |
| `SPEC-M1` | `docs/spec/M1_LEXER_PHYSICAL.md` | `PL/Lexing-Security` / `Physical-Determinism` | `edfe9b5c0b0a` | 4 模块 / **138** 定理 | `1b9e9b98b788` | 16 | `0b332b731839` | `IN_SYNC` |
| `SPEC-M2` | `docs/spec/M2_SYNTAX_CST_FMT.md` | `PL/Grammar-CST` / `Orthogonal-Syntax` | `43006919748c` | 11 模块 / **298** 定理 | `6a710bafbdd8` | 55 | `1e1a55c6cbc1` | `IN_SYNC` |
| `SPEC-M3` | `docs/spec/M3_SCOPE_MODULE_EDITION.md` | `Compiler/Modularity` / `Referential-Locality` | `e6f54b1166fa` | 8 模块 / **111** 定理 | `2d8b112a0f2a` | 57 | `8368b13b9293` | `IN_SYNC` |
| `SPEC-M4` | `docs/spec/M4_SEMANTICS_TYPES_PROOFS.md` | `Verification/TypeTheory-Numerics-Security` / `Soundness-Honesty` | `f515d972b5a6` | 50 模块 / **1089** 定理 | `2df0b47eca98` | 242 | `f88a283f38dc` | `IN_SYNC` |
| `SPEC-M5` | `docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md` | `Toolchain/Systems-UX` / `Zero-Drift-Projection` | `f457194d9d6e` | 9 模块 / **141** 定理 | `22b5de8fdc18` | 124 | `10f56bd5ad10` | `IN_SYNC` |
| `SPEC-M6` | `docs/spec/M6_UI_CLIENT_BOUNDARY_PASS5.md` | `Client-Boundary/Incremental-DBSP` / `Wasm-StaleView-Projection` | `2ecca89b20cf` | 1 模块 / **27** 定理 | `2668103712a1` | 25 | `740cc849b9d7` | `IN_SYNC` |
| `SPEC-M7` | `docs/spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md` | `Compilation/Formal-TCB` / `Rust0-Wall2-Constitution` | `9d682318d995` | 4 模块 / **77** 定理 | `e6faba2df9c5` | 8 | `950e2fda5b7d` | `IN_SYNC` |
| `SPEC-M8` | `docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md` | `Formal-Methods/Info-Theory` / `4Hop-4Axiom-Completeness` | `7ba888bdaefb` | 5 模块 / **58** 定理 | `36eec163024e` | 2 | `de76c68a9afe` | `IN_SYNC` |
| `SPEC-PQC-01` | `docs/spec/PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md` | `Security/Supply-Chain-Crypto` / `SLSA-PQC-Agility` | `c8d88a15b35e` | 1 模块 / **15** 定理 | `7fab3147f5dd` | 1 | `829e0b6cde58` | `IN_SYNC` |
| `SPEC-RULEBOOK-01` | `docs/spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md` | `Governance/Verification` / `Rulebook-Enforcement-Matrix` | `e1e515fb3dfa` | 1 模块 / **15** 定理 | `7fab3147f5dd` | 3 | `af3377cb73bf` | `IN_SYNC` |
| `SPEC-WORKFLOW-01` | `docs/spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md` | `Software-Engineering/Workflow` / `Closed-Loop-Verification` | `882826c0c10f` | 1 模块 / **15** 定理 | `7fab3147f5dd` | 1 | `45d1aa063b2b` | `IN_SYNC` |

### 全仓实测动态统计快照（禁止手工填写）

| 实测维度 | 自动统计数值 | 说明 / 诚实边界 |
|---|---|---|
| 层 1 规范文件数 (`docs/spec/*.md`) | **17** | 全部携带冻结 YAML Frontmatter 并受 BLAKE3 锁定 |
| 层 1 架构裁决记录 (`docs/adr/`) | **20** | 16 Active (`ADR-056..074`) + 3 Superseded = 19 ADRs（不含 `ADR-000` 模板） |
| 层 2 Lean 4 叶证明模块数 (`proofs/lean4/Gift/<Domain>/*.lean`) | **71** | 与 `proofs/THEOREM_INDEX.md` 一致；LL(1) 产生式数单独由 SSOT_METRICS_SNAPSHOT.md 管理 |
| 层 2 实测 `theorem`/`lemma` 总数 | **1546** | 非注释代码区实测 `0 sorry / 0 admit / 0 axiom` |
| 宿主机 Lean 4.36.0 工具链实测状态 | **在位可用** | `已探测到 `lean` 可执行文件，可执行实机 typecheck` |
| 层 3 Rust 工作区 Crate 数 (`crates/*/Cargo.toml`) | **11** | 全工作区强制 `#![forbid(unsafe_code)]` 与世界轮子复用 |
| 层 3 集成门禁测试套件 (`gate*.rs` / `integration/*_e2e.rs`) | **16** | 覆盖 E2E、DST、`rustc -O3`、LSP、`docs-sync` |
| ISO/IEC/IEEE 42010 SVG 图谱 (`docs/generated/`) | **24** | 由 `giftc docs-sync --out` 生成的全套工程视图 |
| Wall-2 `GFC1 v2` RAM 压缩参考收益 | **7500–9375 bps** | 依据 `Gift49` 3方 `u8` / 4方 `u16` 定理与 `rustc -O3` 实测差量 |
| 历史只读归档区 (`docs/archive/`) | **1** 文件 | 含 `Vol0–9`、原 `sec` 正文 (0) 与替代草案 (0) |

## 四、Wave 2 Track 10 历史义务、架构缺口与具名外部阻塞状态总览（Phase L 精准回写）

> **停止条件铁律**：本节基于提交 `e25fdf2ddec9631b24502afb98f68ac2ebda59f1` 及工作树内 Wave 2 落盘资产的纯文档审计回写，**未执行任何编译或测试验收链**，因此**不签发任何「已验证」条目（`已验证 = 0`）**，且**彻底清零全部状态不明项（`状态不明 = 0`）**。权威明细见 [OPEN_GAPS.md §3.8](../OPEN_GAPS.md#38-历史义务的现行状态与验收边界wave-2-track-10-精准回写) 与 [REQUIREMENTS_TRACEABILITY_MATRIX.md §3](governance/REQUIREMENTS_TRACEABILITY_MATRIX.md#3-历史工程义务与现行消费者映射wave-2-track-10-精准回写)。

### 4.1 14 个架构缺口（`GIFT-GAP-*`）状态分布

| 状态分类 | 数量 | 覆盖 ID 清单 |
| :--- | :---: | :--- |
| **已验证** | **0** | （无；待单线程终极验收链同树实跑后按结果签发） |
| **待验证（代码已落盘，待单线程终极验收链实跑）** | **10** | `GIFT-GAP-HISTORY`、`GIFT-GAP-SEMANTICS`、`GIFT-GAP-WALL2`、`GIFT-GAP-PROOFS`、`GIFT-GAP-STDLIB`、`GIFT-GAP-CAPABILITIES`、`GIFT-GAP-PERSISTENCE`、`GIFT-GAP-TOOLS`、`GIFT-GAP-VERIFICATION`、`GIFT-GAP-TOPOLOGY` |
| **待实现（明确源码残余缺口）** | **1** | `GIFT-GAP-OUTLINING`（`three_zone/mod.rs:97-98` 尚未消费 `outlining.outlined_program`） |
| **具名外部阻塞** | **3** | `GIFT-GAP-TARGETS`、`GIFT-GAP-SUPPLYCHAIN`、`GIFT-GAP-EXTERNAL` |
| **状态不明** | **0** | （已 100% 清零） |
| **合计** | **14** | 100% 明确落位 |

### 4.2 71 项历史义务（`H45×45` + `W37×10` + `W38×10` + `W39×6`）状态分布

| 义务分组 | 总数 | 已验证 | 待验证（代码已落盘，待单线程终极验收链实跑） | 待实现 | 具名外部阻塞 | 状态不明 |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| **`H45`（`H45-01`–`H45-45`）** | **45** | **0** | **39** | **0** | **6** (`H45-27/28/33/35/38/42`) | **0** |
| **`W37`（`W37-T1`–`W37-T10`）** | **10** | **0** | **9** | **1** (`W37-T3`) | **0** | **0** |
| **`W38`（`W38-T1`–`W38-T10`）** | **10** | **0** | **10** | **0** | **0** | **0** |
| **`W39`（`W39-S1`–`W39-S6`）** | **6** | **0** | **5** | **0** | **1** (`W39-S6`) | **0** |
| **合计** | **71** | **0** | **63** | **1** | **7** | **0** |

### 4.3 具名外部阻塞清单（7 项义务 / 3 个架构缺口）

| 阻塞项 | 关联义务 / Gap ID | 缺失的外部设备 / 凭据 / 服务 | 已完成的本地部分 |
| :--- | :--- | :--- | :--- |
| **真实 KMS / HSM 服务** | `H45-42` / `GIFT-GAP-EXTERNAL` | 真实外部 KMS/HSM 硬件或云托管密钥服务及有效凭据（AWS/GCP KMS、PKCS#11 HSM） | `SecretBuf` 零化、常量时间比较、HKDF/HMAC-SHA256 与加密信封原语（`crates/gift-security/src/lib.rs:242-314`、`hkdf_hmac_rfc5869.rs:96-133`） |
| **签名链与透明日志** | `H45-35`、`W39-S6` / `GIFT-GAP-SUPPLYCHAIN` | 发布签名私钥/OIDC 凭据、Sigstore/Fulcio/Rekor 透明日志与公网 Playground/分发托管 | SLSA/DSSE/CycloneDX 结构（`merkle_slsa.rs`）、`ops_repro.rs`、`playground/index.html`、`scripts/verify_all_workflows.py` |
| **独立重建机与 `dudect` 硬件** | `H45-27`、`H45-28` / `GIFT-GAP-SUPPLYCHAIN` | 跨环境独立引导重建宿主与物理隔离目标硬件 `dudect` 实测机 | `repro_build_cache.rs`、`spine_repro_determinism_verifier.rs`、`zeroize` 擦除实现 |
| **ARM / RISC-V 物理实机** | `H45-33` / `GIFT-GAP-TARGETS` | ARM Cortex-M / RISC-V 物理实机或锁定硬件仿真器 | `#![no_std]` 后端发射（`nostd_backend.rs`）与跨 crate 栈界静态模型（`cross_crate.rs:42-219`） |
| **多平台独立构建机** | `H45-38` / `GIFT-GAP-TARGETS` | Windows MSVC（`x86_64-pc-windows-msvc`）、Linux musl（`x86_64-unknown-linux-musl`）与 ARM64 独立构建机 | Linux x86_64 GNU 锁定构建配置与 CI 工作流定义（`.github/workflows/rust-lean-ci.yml`、`Cargo.lock`） |
