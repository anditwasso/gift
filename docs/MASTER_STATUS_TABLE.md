# Gift 唯一单仓全系统状态总表（只读自动投影）

> **重要声明**：本文件由纯 Rust 引擎 `giftc docs-sync`（`@spec(SPEC-M5)`）依据规范 YAML Frontmatter、Lean/Rust `@spec` 标签及 `blake3` 哈希实时计算生成，并对齐定稿 **10-Pillar World-Optimal Standard** 基线（`28/28` SSOT 门禁、`11/11` 零 Panic Crate、`WS-39` `0/0` 棘轮、`100%` 特性门控 `fuzzers`/`diagrams`/`experimental-passes`、Lean 4 `68` 叶模块 / `1,434` 实质性定理）。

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

| CS 学科域 | Lean 4 模块数 | 实测实质性定理总数 | 覆盖 7 轴性质（`@axis`） | 归属 Lean 模块清单 |
|---|---|---|---|---|
| **DataAndTooling** | 8 | 136 | `DeterminismAndNumerics`, `GrammarAndTooling`, `SecurityAndIsolation` | `Gift35_ObservabilityObsSafeCardinality`(5)、`Gift08_TotalF64OrderAndDecimalDim`(25)、`Gift09_RelPlanQueryAlgebraRls`(15)、`Gift18_IncrementalSalsaAndCacheSoundness`(24)、`Gift25_DbspIncrementalViewZSet`(24)、`Gift33_BidirectionalSchemaLensMigration`(11)、`Gift66_OptimizerAndLspSoundness`(14)、`Gift67_SemanticLiftingAndSourceMapSoundness`(18) |
| **DistributedSystems** | 11 | 252 | `ConcurrencyAndDistribution` | `Gift06_DistributedCalmMpstLocks`(29)、`Gift17_StructuredConcurrencyCancelDst`(47)、`Gift26_LivenessWellFoundedAndFairness`(19)、`Gift29_EscrowCrdtZeroCoordSafety`(33)、`Gift30_QuorumConsensusRaftSafety`(15)、`Gift42_CapTheoremAndBft3fPlus1Law5`(26)、`Gift43_LamportClocksAndVectorCausality`(20)、`Gift53_NoetherFrameAndAtomicityProof`(10)、`Gift62_Hop3_LoweringDistributedParetoAndFullChain`(25)、`Gift05_PersistedCpsCrashBisim`(20)、`Gift24_StreamingBackpressureAndCronTz`(8) |
| **FormalVerificationAndLogic** | 16 | 330 | `DeterminismAndNumerics`, `MemoryAndResourceSafety`, `TypeAndEffectSoundness`, `VerificationAndTCB` | `Gift38_LogicalRelationsStrongNorm`(36)、`Gift39_SeparationLogicFrameRule`(36)、`Gift41_HaltingRiceDiagonalizationLaw1`(11)、`Gift59_ParetoOptimalityFoundations`(18)、`Gift49_OmegaElaborationSoundness`(14)、`Gift13_UnifiedCrossFeatureSoundness`(41)、`Gift15_FourTracksUnifiedPillar`(21)、`Gift48_EndToEndWholeStackFusion`(5)、`Gift55_Grand16CellCompositionalFusion`(9)、`Gift58_UnifiedV3ClosureAndSoundness`(15)、`Gift64_Grand16CellAndParetoMasterTheorem`(10)、`Gift02_Wall2Gfc1Kernel`(32)、`Gift22_NonlinearPolyConeIntervalCert`(19)、`Gift31_MarcoMusAndWitnessSoundness`(27)、`Gift40_ChcFixedPointAndAssumeGuarantee`(21)、`Gift54_Wall2Rust0AndEvidenceLattice`(15) |
| **SecurityAndCryptography** | 6 | 107 | `SecurityAndIsolation` | `Gift07_SecurityIfcTiniConstantTime`(32)、`Gift19_SupplyChainCapabilitySandbox`(17)、`Gift20_ZoneCFfiPanicFirewall`(20)、`Gift21_AiAgentUntrustedPolicyGate`(13)、`Gift27_ZanzibarRebacAndZedToken`(11)、`Gift44_MerkleTreeBlake3AndSlsaBinding`(14) |
| **SystemsAndMemory** | 9 | 152 | `DeterminismAndNumerics`, `MemoryAndResourceSafety`, `VerificationAndTCB` | `Gift03_Mvs2aOwnershipPerceus`(25)、`Gift36_CoreM0DoubleBufferAndBumpArena`(6)、`Gift57_PerceusAndZoneCSoundness`(9)、`Gift65_Rust0SpeedPareto`(16)、`Gift10_CompilerPassSimulation`(19)、`Gift23_GiftVmBytecodeIsaAndFuel`(12)、`Gift34_SimdLaneEquivAndUndoJournal`(13)、`Gift45_SsaDominanceAndLivenessPass`(22)、`Gift63_Hop4_MachineWall2ParetoAndFullChain`(30) |
| **TypeTheoryAndPL** | 18 | 457 | `DeterminismAndNumerics`, `GrammarAndTooling`, `MemoryAndResourceSafety`, `TypeAndEffectSoundness` | `Gift01_CoreSoundness`(34)、`Gift11_CoherenceOrphanRuleAndWire`(20)、`Gift16_ErgonomicsAndLanguagePitfallFixes`(37)、`Gift37_VarianceSubtypingInvariance`(35)、`Gift46_ReynoldsParametricityFreeTheorems`(22)、`Gift47_LinearAffineTypesAndSessionDuality`(8)、`SharedKernelIr`(30)、`Gift12_CausalUiPass5AndGrammarLL2`(27)、`Gift14_Complete44LL1Grammar`(23)、`Gift28_MarangetPatternMatrixSoundness`(44)、`Gift32_BidirectionalUnificationMgu`(24)、`Gift50_FrontEndLocalityAndContracts`(5)、`Gift51_FinalFrontendSyntaxProof`(10)、`Gift56_Complete44LL1AndShannonProof`(23)、`Gift60_Hop1_SurfaceSyntaxParetoAndFullChain`(35)、`Gift52_ParadigmSeamAndControlClosure`(14)、`Gift04_EffectRowHandlerSoundness`(30)、`Gift61_Hop2_StaticSemanticsParetoAndFullChain`(36) |

### 两个正交现实维度覆写
- **现实维 1 · 人机认知与交互 UX 维**：`FE-01..FE-07`、双模式无损 `rowan` CST、`pretty` 88 列幂等排版、LSP `textDocument/inlayHint`（`lsp-types` 透视合成位宽 `: u8` 与 `✓ Wall2`）及 `< 800` Token `llms.txt` 同义词表。
- **现实维 2 · 物理运维与全生命周期演化维**：`gift.toml` Edition、`giftc migrate` 无损迁移、`schema.lock` 防崖告警（`E-RANGE-PORT-OVERFLOW` / `W-OWN-LAYOUT-WIDENED`）、`ops_repro`、`blake3` 失步引擎与 24 张 ISO/IEC/IEEE 42010 SVG 图谱。

## 三、三方 BLAKE3 同步台账（`docs/.sync_lock.json`）与全仓实测总表

| 规范 ID | 权威正文 (`Spec`) | 学科 / 轴 (`YAML`) | Spec `blake3` (前12位) | Lean4 模块 / 定理数 | Lean `blake3` | Rust 绑定文件数 | Rust `blake3` | 状态 |
|---|---|---|---|---|---|---|---|---|
| `SPEC-CONST-00` | `docs/spec/00_CONSTITUTION_AND_NUMBERS.md` | `Meta/Foundations` / `Constitutional-SSOT` | `02291c5f05e9` | 5 模块 / **132** 定理 | `b1f399c1b864` | 1 | `4efb0c12838c` | `IN_SYNC` |
| `SPEC-HB-01` | `docs/spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md` | `Formal-Methods/Decidability` / `Honest-Boundary-Constitution` | `f9fd8f38b43c` | 1 模块 / **38** 定理 | `71ae11f0f72b` | 1 | `41cc38d9bd81` | `IN_SYNC` |
| `SPEC-INDEX-00` | `docs/spec/README.md` | `Meta/Information-Org` / `Canonical-Spec-Index` | `56726c4863e1` | 1 模块 / **38** 定理 | `71ae11f0f72b` | 1 | `145612bdc3ea` | `IN_SYNC` |
| `SPEC-INFO-01` | `docs/spec/INFORMATION_REPRESENTATION_STANDARD.md` | `Meta/Information-Org` / `Zero-Drift-Projection` | `04e4e9521f58` | 1 模块 / **20** 定理 | `dcb97be96d6e` | 1 | `21b82f97ae32` | `IN_SYNC` |
| `SPEC-INFO-02` | `docs/spec/WORLD_STANDARD_DOCS_ARCHITECTURE.md` | `Information-Architecture` / `6Dim-Zero-Drift` | `2ad4b6fc6903` | 1 模块 / **34** 定理 | `5d1938d0b6c7` | 1 | `21b82f97ae32` | `IN_SYNC` |
| `SPEC-LIFT-01` | `docs/spec/SEMANTIC_LIFTER_BOUNDARY_SPEC.md` | `Compiler/Interop-Lifting` / `Differential-Lifter-Boundary` | `96c3f17403c1` | 1 模块 / **38** 定理 | `71ae11f0f72b` | 1 | `939a91233e57` | `IN_SYNC` |
| `SPEC-M1` | `docs/spec/M1_LEXER_PHYSICAL.md` | `PL/Lexing-Security` / `Physical-Determinism` | `e761a55e0c7b` | 3 模块 / **127** 定理 | `83911a841d0b` | 12 | `d433c7d301e7` | `IN_SYNC` |
| `SPEC-M2` | `docs/spec/M2_SYNTAX_CST_FMT.md` | `PL/Grammar-CST` / `Orthogonal-Syntax` | `5a3e28726a02` | 10 模块 / **297** 定理 | `17ae9f51a198` | 17 | `b5abab70209e` | `IN_SYNC` |
| `SPEC-M3` | `docs/spec/M3_SCOPE_MODULE_EDITION.md` | `Compiler/Modularity` / `Referential-Locality` | `ed176d9e9028` | 7 模块 / **126** 定理 | `59bd898d0da0` | 15 | `32642593ba9e` | `IN_SYNC` |
| `SPEC-M4` | `docs/spec/M4_SEMANTICS_TYPES_PROOFS.md` | `Verification/TypeTheory-Numerics-Security` / `Soundness-Honesty` | `7c1a52f35618` | 49 模块 / **1389** 定理 | `7cab9749cf76` | 110 | `c3c0967a80e5` | `IN_SYNC` |
| `SPEC-M5` | `docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md` | `Toolchain/Systems-UX` / `Zero-Drift-Projection` | `4160eebec349` | 9 模块 / **207** 定理 | `8430f120ad23` | 75 | `4b43ec28a74d` | `IN_SYNC` |
| `SPEC-M6` | `docs/spec/M6_UI_CLIENT_BOUNDARY_PASS5.md` | `Client-Boundary/Incremental-DBSP` / `Wasm-StaleView-Projection` | `2ecca89b20cf` | 1 模块 / **36** 定理 | `71eabdbb5365` | 14 | `61dcb85bc4a5` | `IN_SYNC` |
| `SPEC-M7` | `docs/spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md` | `Compilation/Formal-TCB` / `Rust0-Wall2-Constitution` | `9d682318d995` | 4 模块 / **107** 定理 | `5fb20672817f` | 1 | `68038ead31ca` | `IN_SYNC` |
| `SPEC-M8` | `docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md` | `Formal-Methods/Info-Theory` / `4Hop-4Axiom-Completeness` | `f635526ed4c7` | 5 模块 / **109** 定理 | `54128c9437bd` | 1 | `2f76ca7571e7` | `IN_SYNC` |
| `SPEC-PQC-01` | `docs/spec/PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md` | `Security/Supply-Chain-Crypto` / `SLSA-PQC-Agility` | `2af691868c5b` | 1 模块 / **38** 定理 | `71ae11f0f72b` | 1 | `ebe25f5d0bfc` | `IN_SYNC` |
| `SPEC-RULEBOOK-01` | `docs/spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md` | `Governance/Verification` / `Rulebook-Enforcement-Matrix` | `5c53b01395db` | 1 模块 / **38** 定理 | `71ae11f0f72b` | 3 | `a5b01c7e1270` | `IN_SYNC` |
| `SPEC-WORKFLOW-01` | `docs/spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md` | `Software-Engineering/Workflow` / `Closed-Loop-Verification` | `882826c0c10f` | 1 模块 / **38** 定理 | `71ae11f0f72b` | 1 | `41cc38d9bd81` | `IN_SYNC` |

### 全仓实测动态统计快照（10-Pillar World-Optimal Standard 基线）

| 实测维度 | 自动统计数值 | 说明 / 诚实边界 |
|---|---|---|
| 层 1 规范文件数 (`docs/spec/*.md`) | **17** | 全部携带冻结 YAML Frontmatter 并受 BLAKE3 锁定 |
| 层 1 架构裁决记录 (`docs/adr/`) | **19** | 16 Active (`ADR-056..074`) + 3 Superseded = 19 ADRs（不含 `ADR-000` 模板） |
| 层 2 Lean 4 叶证明模块数 (`proofs/lean4/Gift/<Domain>/*.lean`) | **68** | 68 个叶证明模块 + 150 LL(1) 产生式机检（与 `SSOT_METRICS_SNAPSHOT.md` 一致） |
| 层 2 实测实质性 `theorem` 总数 | **1,434** | 移除 `-35.6%` 冗余膨胀；非注释代码区实测 `0 sorry` / `0 admit` / `0 axiom` |
| 宿主机 Lean 4.36.0 工具链实测状态 | **宿主机未安装 `lean` 二进制（诚实上报）** | `静态零 sorry/axiom/unsafe 审计通过；活体 Lean check 于缺工具链宿主诚实跳过` |
| 层 3 Rust 工作区 Crate 数 (`crates/*/Cargo.toml`) | **11/11 零 Panic** | 全工作区 **11/11** 非测试零 Panic 静态门禁、10/11 无条件 `#![forbid(unsafe_code)]`（`gift-client-wasm` 仅限单线程 `wasm32` 窄例外） |
| SSOT 机械化静态门禁 (`scripts/check_ssot.py`) | **28/28** | 含 `Check 27` 代码布局/落位/无时效命名 + `Check 28` `WS-43` 零垃圾测试与全链路一致性门禁 |
| `WS-39` 历史代号棘轮 (`crates/` 源码与测试) | **0/0** | 历史代号文件名彻底清零并由 `Check 16` / `Check 27` 机械锁定 |
| 可选子系统特性门控 (`fuzzers` / `diagrams` / `experimental-passes`) | **100%** | 全部可选子系统与核心编译主链完全特性隔离并由 `Check 27` 持续守卫 |
| 层 3 集成门禁测试套件 (`integration/*_e2e.rs`) | **16** | 覆盖 E2E、DST、`rustc -O3`、LSP、`docs-sync` |
| ISO/IEC/IEEE 42010 SVG 图谱 (`docs/generated/`) | **24** | 由 `giftc docs-sync --out` 生成的全套工程视图 |
| Wall-2 `GFC1 v2` RAM 压缩参考收益 | **7500–9375 bps** | 依据 `Gift49` 3方 `u8` / 4方 `u16` 定理与 `rustc -O3` 实测差量 |
| 历史只读归档区 (`docs/archive/`) | **1** 文件 | 含 `Vol0–9`、原历史正文 (0) 与替代草案 (0) |
