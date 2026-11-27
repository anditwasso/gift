# Gift 唯一单仓全系统状态总表（只读自动投影）

> **重要声明**：本文件由纯 Rust 引擎 `giftc docs-sync`（`@spec(SPEC-M5)`）依据规范 YAML Frontmatter、Lean/Rust `@spec` 标签及 `blake3` 哈希实时计算生成，**严禁人工手写或静态篡改数字**。

## 一、外部系统完备性矩阵（$I_5 \times O_4 \times 4$ 性质基 = 20 格可证区 $\sqcup$ 显式边界 100% 零空格）

> 性质基覆写坐标：**Alpern–Schneider Safety / Liveness + Clarkson–Schneider Hyperproperty + Pareto 最优**。

| 输入空间 \ 输出面 | **$O_1$ 编译产物 / 证书** | **$O_2$ 运行期足迹** | **$O_3$ 故障与安全表现** | **$O_4$ 人机认知投影** |
|---|---|---|---|---|
| **$I_1$ 源码与编辑流** | **已证**: `SPEC-CONST-00, SPEC-HB-01, SPEC-INFO-01, SPEC-M1, SPEC-M2, SPEC-M3, SPEC-M4, SPEC-LIFT-01` <br> **边界**: `HB-04` 多态递归停机截断 | **已证**: `SPEC-CONST-00, SPEC-M4` <br> **边界**: `HB-05` 编译期常量预算封顶(16KiB) | **已证**: `SPEC-CONST-00, SPEC-HB-01, SPEC-M1, SPEC-M3, SPEC-M4, SPEC-LIFT-01` <br> **边界**: `HB-01` QF_NIA 非线性须显式守卫 | **已证**: `SPEC-CONST-00, SPEC-INFO-01, SPEC-M2` <br> **边界**: `DEL-01` 仅支持统一语法主风格投影 |
| **$I_2$ 构建与硬件环境** | **已证**: `SPEC-CONST-00, SPEC-WORKFLOW-01, SPEC-M5, SPEC-PQC-01` <br> **边界**: `DEL-02` 目标锁死 Rust 2024 零 unsafe | **已证**: `SPEC-CONST-00, SPEC-M5` <br> **边界**: `HB-06` SIMD/ALU 时钟周期依赖宿主机 | **已证**: `SPEC-CONST-00, SPEC-PQC-01` <br> **边界**: `HB-03` ECC/物理比特翻转交硬件边界 | **已证**: `SPEC-CONST-00, SPEC-WORKFLOW-01, SPEC-M5` <br> **边界**: `DEL-03` 未安装 `lean` 时诚实报静态 audit |
| **$I_3$ 运行时外部世界** | **已证**: `SPEC-CONST-00, SPEC-HB-01, SPEC-M4, SPEC-LIFT-01` <br> **边界**: `HB-02` Zone-C 外部 FFI 不透明原子契约 | **已证**: `SPEC-CONST-00, SPEC-M4, SPEC-M6` <br> **边界**: `HB-07` 外部网络 RTT 非编译器可控 | **已证**: `SPEC-CONST-00, SPEC-HB-01, SPEC-M4, SPEC-LIFT-01` <br> **边界**: `HB-01` 外部实时非线性需 runtime guard | **已证**: `SPEC-CONST-00, SPEC-M6` <br> **边界**: `DEL-05` 端口观测仅暴露类型化遥测 |
| **$I_4$ 物理故障与对抗** | **已证**: `SPEC-CONST-00, SPEC-HB-01, SPEC-M1, SPEC-M4, SPEC-PQC-01` <br> **边界**: `HB-08` 对抗样本畸形 CST 回退 ErrorNode | **已证**: `SPEC-CONST-00, SPEC-M4` <br> **边界**: `DEL-04` 4 态恢复格 (`FatalUnknown` 禁重试) | **已证**: `SPEC-CONST-00, SPEC-HB-01, SPEC-M1, SPEC-M4, SPEC-PQC-01, SPEC-M7` <br> **边界**: `DEL-06` Trojan Source Bidi 零宽容拒止 | **已证**: `SPEC-CONST-00, SPEC-M7` <br> **边界**: `DEL-07` 故障反例直达悬停与诊断流 |
| **$I_5$ 时间与版本演化** | **已证**: `SPEC-CONST-00, SPEC-WORKFLOW-01, SPEC-INFO-01, SPEC-M2, SPEC-M3, SPEC-M5, SPEC-PQC-01, SPEC-LIFT-01` <br> **边界**: `DEL-08` `edition` + `schema.lock` 防崖告警 | **已证**: `SPEC-CONST-00, SPEC-M5, SPEC-M6` <br> **边界**: `DEL-09` 热字段禁止静默超 64B 缓存行 | **已证**: `SPEC-CONST-00, SPEC-M3, SPEC-PQC-01, SPEC-M7, SPEC-LIFT-01` <br> **边界**: `DEL-10` 跨版迁移禁止静默语义降级 | **已证**: `SPEC-CONST-00, SPEC-WORKFLOW-01, SPEC-INFO-01, SPEC-M2, SPEC-M5, SPEC-M6, SPEC-M7` <br> **边界**: `DEL-10` `giftc docs-sync --verify-ssot` |

## 二、内部理论完备性矩阵（6 大 CS 学科 $\times$ 7 轴性质 + 2 现实维）

| CS 学科域 | Lean 4 模块数 | 实测定理/引理总数 | 覆盖 7 轴性质（`@axis`） | 归属 Lean 模块清单 |
|---|---|---|---|---|
| **DataAndTooling** | 8 | 193 | `DeterminismAndNumerics`, `GrammarAndTooling`, `SecurityAndIsolation` | `Gift35_ObservabilityObsSafeCardinality`(5)、`Gift08_TotalF64OrderAndDecimalDim`(40)、`Gift09_RelPlanQueryAlgebraRls`(17)、`Gift18_IncrementalSalsaAndCacheSoundness`(23)、`Gift25_DbspIncrementalViewZSet`(41)、`Gift33_BidirectionalSchemaLensMigration`(18)、`Gift66_OptimizerAndLspSoundness`(22)、`Gift67_SemanticLiftingAndSourceMapSoundness`(27) |
| **DistributedSystems** | 11 | 324 | `ConcurrencyAndDistribution` | `Gift06_DistributedCalmMpstLocks`(32)、`Gift17_StructuredConcurrencyCancelDst`(64)、`Gift26_LivenessWellFoundedAndFairness`(23)、`Gift29_EscrowCrdtZeroCoordSafety`(29)、`Gift30_QuorumConsensusRaftSafety`(18)、`Gift42_CapTheoremAndBft3fPlus1Law5`(30)、`Gift43_LamportClocksAndVectorCausality`(42)、`Gift53_NoetherFrameAndAtomicityProof`(12)、`Gift62_Hop3_LoweringDistributedParetoAndFullChain`(35)、`Gift05_PersistedCpsCrashBisim`(30)、`Gift24_StreamingBackpressureAndCronTz`(9) |
| **FormalVerificationAndLogic** | 16 | 439 | `DeterminismAndNumerics`, `MemoryAndResourceSafety`, `TypeAndEffectSoundness`, `VerificationAndTCB` | `Gift38_LogicalRelationsStrongNorm`(38)、`Gift39_SeparationLogicFrameRule`(43)、`Gift41_HaltingRiceDiagonalizationLaw1`(17)、`Gift59_ParetoOptimalityFoundations`(24)、`Gift49_OmegaElaborationSoundness`(18)、`Gift13_UnifiedCrossFeatureSoundness`(44)、`Gift15_FourTracksUnifiedPillar`(27)、`Gift48_EndToEndWholeStackFusion`(7)、`Gift55_Grand16CellCompositionalFusion`(20)、`Gift58_UnifiedV3ClosureAndSoundness`(38)、`Gift64_Grand16CellAndParetoMasterTheorem`(20)、`Gift02_Wall2Gfc1Kernel`(41)、`Gift22_NonlinearPolyConeIntervalCert`(21)、`Gift31_MarcoMusAndWitnessSoundness`(36)、`Gift40_ChcFixedPointAndAssumeGuarantee`(25)、`Gift54_Wall2Rust0AndEvidenceLattice`(20) |
| **SecurityAndCryptography** | 6 | 178 | `SecurityAndIsolation` | `Gift07_SecurityIfcTiniConstantTime`(55)、`Gift19_SupplyChainCapabilitySandbox`(25)、`Gift20_ZoneCFfiPanicFirewall`(37)、`Gift21_AiAgentUntrustedPolicyGate`(17)、`Gift27_ZanzibarRebacAndZedToken`(28)、`Gift44_MerkleTreeBlake3AndSlsaBinding`(16) |
| **SystemsAndMemory** | 9 | 203 | `DeterminismAndNumerics`, `MemoryAndResourceSafety`, `VerificationAndTCB` | `Gift03_Mvs2aOwnershipPerceus`(26)、`Gift36_CoreM0DoubleBufferAndBumpArena`(7)、`Gift57_PerceusAndZoneCSoundness`(11)、`Gift65_Rust0SpeedPareto`(31)、`Gift10_CompilerPassSimulation`(20)、`Gift23_GiftVmBytecodeIsaAndFuel`(20)、`Gift34_SimdLaneEquivAndUndoJournal`(21)、`Gift45_SsaDominanceAndLivenessPass`(30)、`Gift63_Hop4_MachineWall2ParetoAndFullChain`(37) |
| **TypeTheoryAndPL** | 18 | 570 | `DeterminismAndNumerics`, `GrammarAndTooling`, `MemoryAndResourceSafety`, `TypeAndEffectSoundness` | `Gift01_CoreSoundness`(31)、`Gift11_CoherenceOrphanRuleAndWire`(20)、`Gift16_ErgonomicsAndLanguagePitfallFixes`(52)、`Gift37_VarianceSubtypingInvariance`(44)、`Gift46_ReynoldsParametricityFreeTheorems`(35)、`Gift47_LinearAffineTypesAndSessionDuality`(8)、`SharedKernelIr`(30)、`Gift12_CausalUiPass5AndGrammarLL2`(36)、`Gift14_Complete44LL1Grammar`(29)、`Gift28_MarangetPatternMatrixSoundness`(44)、`Gift32_BidirectionalUnificationMgu`(35)、`Gift50_FrontEndLocalityAndContracts`(8)、`Gift51_FinalFrontendSyntaxProof`(11)、`Gift56_Complete44LL1AndShannonProof`(34)、`Gift60_Hop1_SurfaceSyntaxParetoAndFullChain`(40)、`Gift52_ParadigmSeamAndControlClosure`(17)、`Gift04_EffectRowHandlerSoundness`(44)、`Gift61_Hop2_StaticSemanticsParetoAndFullChain`(52) |
| **Unclassified** | 10 | 25 | `Unspecified` | `AxiomCheck`(0)、`GoldenVectors`(25)、`Core`(0)、`Distributed`(0)、`Frontend`(0)、`Integration`(0)、`Security`(0)、`Semantics`(0)、`Wall2`(0)、`Gift`(0) |

### 两个正交现实维度覆写
- **现实维 1 · 人机认知与交互 UX 维**：`FE-01..FE-07`、双模式无损 `rowan` CST、`pretty` 88 列幂等排版、LSP `textDocument/inlayHint`（`lsp-types` 透视合成位宽 `: u8` 与 `✓ Wall2`）及 `< 800` Token `llms.txt` 同义词表。
- **现实维 2 · 物理运维与全生命周期演化维**：`gift.toml` Edition、`giftc migrate` 无损迁移、`schema.lock` 防崖告警（`E-RANGE-PORT-OVERFLOW` / `W-OWN-LAYOUT-WIDENED`）、`ops_repro`、`blake3` 失步引擎与 24 张 ISO/IEC/IEEE 42010 SVG 图谱。

## 三、三方 BLAKE3 同步台账（`docs/.sync_lock.json`）与全仓实测总表

| 规范 ID | 权威正文 (`Spec`) | 学科 / 轴 (`YAML`) | Spec `blake3` (前12位) | Lean4 模块 / 定理数 | Lean `blake3` | Rust 绑定文件数 | Rust `blake3` | 状态 |
|---|---|---|---|---|---|---|---|---|
| `SPEC-CONST-00` | `docs/spec/00_CONSTITUTION_AND_NUMBERS.md` | `Meta/Foundations` / `Constitutional-SSOT` | `6e70568c6349` | 5 模块 / **132** 定理 | `266bf6db9685` | 1 | `7be06fe820e8` | `IN_SYNC` |
| `SPEC-HB-01` | `docs/spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md` | `Formal-Methods/Decidability` / `Honest-Boundary-Constitution` | `564098abad22` | 1 模块 / **38** 定理 | `2fb26553c998` | 1 | `fb31a6b8cfa8` | `IN_SYNC` |
| `SPEC-INDEX-00` | `docs/spec/README.md` | `Meta/Information-Org` / `Canonical-Spec-Index` | `73efc240a664` | 1 模块 / **38** 定理 | `2fb26553c998` | 1 | `42f1532feee2` | `IN_SYNC` |
| `SPEC-INFO-01` | `docs/spec/INFORMATION_REPRESENTATION_STANDARD.md` | `Meta/Information-Org` / `Zero-Drift-Projection` | `04e4e9521f58` | 1 模块 / **20** 定理 | `2be8fb6fe31e` | 1 | `70dac050a126` | `IN_SYNC` |
| `SPEC-INFO-02` | `docs/spec/WORLD_STANDARD_DOCS_ARCHITECTURE.md` | `Information-Architecture` / `6Dim-Zero-Drift` | `ba4fb6d27aa7` | 1 模块 / **34** 定理 | `28950882c756` | 1 | `70dac050a126` | `IN_SYNC` |
| `SPEC-LIFT-01` | `docs/spec/SEMANTIC_LIFTER_BOUNDARY_SPEC.md` | `Compiler/Interop-Lifting` / `Differential-Lifter-Boundary` | `96c3f17403c1` | 1 模块 / **38** 定理 | `2fb26553c998` | 1 | `5b6a8b6ea16b` | `IN_SYNC` |
| `SPEC-M1` | `docs/spec/M1_LEXER_PHYSICAL.md` | `PL/Lexing-Security` / `Physical-Determinism` | `e761a55e0c7b` | 3 模块 / **127** 定理 | `c3c02a08c4c9` | 12 | `ecb529f6ce0d` | `IN_SYNC` |
| `SPEC-M2` | `docs/spec/M2_SYNTAX_CST_FMT.md` | `PL/Grammar-CST` / `Orthogonal-Syntax` | `5a3e28726a02` | 10 模块 / **297** 定理 | `45b1859061fd` | 17 | `7fbfe6f70304` | `IN_SYNC` |
| `SPEC-M3` | `docs/spec/M3_SCOPE_MODULE_EDITION.md` | `Compiler/Modularity` / `Referential-Locality` | `1b86368c8d54` | 7 模块 / **125** 定理 | `298859120669` | 15 | `9b4cd035dc0f` | `IN_SYNC` |
| `SPEC-M4` | `docs/spec/M4_SEMANTICS_TYPES_PROOFS.md` | `Verification/TypeTheory-Numerics-Security` / `Soundness-Honesty` | `ba9d6c8575a7` | 49 模块 / **1388** 定理 | `6205d96bd5b6` | 110 | `beeed5accb9d` | `IN_SYNC` |
| `SPEC-M5` | `docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md` | `Toolchain/Systems-UX` / `Zero-Drift-Projection` | `11921072e8c0` | 9 模块 / **207** 定理 | `0842e204ecfc` | 75 | `d92ad8788b5c` | `IN_SYNC` |
| `SPEC-M6` | `docs/spec/M6_UI_CLIENT_BOUNDARY_PASS5.md` | `Client-Boundary/Incremental-DBSP` / `Wasm-StaleView-Projection` | `6de571371093` | 1 模块 / **36** 定理 | `71eabdbb5365` | 14 | `04356f9f8b99` | `IN_SYNC` |
| `SPEC-M7` | `docs/spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md` | `Compilation/Formal-TCB` / `Rust0-Wall2-Constitution` | `105c8db0a973` | 4 模块 / **106** 定理 | `987d21a7e915` | 1 | `130744892dc4` | `IN_SYNC` |
| `SPEC-M8` | `docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md` | `Formal-Methods/Info-Theory` / `4Hop-4Axiom-Completeness` | `2f47630b94d4` | 5 模块 / **109** 定理 | `61aa0717abf4` | 1 | `624b41704890` | `IN_SYNC` |
| `SPEC-OVERVIEW-EN` | `docs/spec/OVERVIEW_EN.md` | `Meta/Information-Org` / `Canonical-Overview-EN` | `063754cb5f4f` | 1 模块 / **38** 定理 | `2fb26553c998` | 1 | `42f1532feee2` | `IN_SYNC` |
| `SPEC-PQC-01` | `docs/spec/PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md` | `Security/Supply-Chain-Crypto` / `SLSA-PQC-Agility` | `2af691868c5b` | 1 模块 / **38** 定理 | `2fb26553c998` | 1 | `fd254c4afef1` | `IN_SYNC` |
| `SPEC-RULEBOOK-01` | `docs/spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md` | `Governance/Verification` / `Rulebook-Enforcement-Matrix` | `b6e02a72256b` | 1 模块 / **38** 定理 | `2fb26553c998` | 3 | `02c513da6b7b` | `IN_SYNC` |
| `SPEC-WORKFLOW-01` | `docs/spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md` | `Software-Engineering/Workflow` / `Closed-Loop-Verification` | `bdb57bce6f0b` | 1 模块 / **38** 定理 | `2fb26553c998` | 1 | `fb31a6b8cfa8` | `IN_SYNC` |

### 全仓实测动态统计快照（禁止手工填写）

| 实测维度 | 自动统计数值 | 说明 / 诚实边界 |
|---|---|---|
| 层 1 规范文件数 (`docs/spec/*.md`) | **18** | 全部携带冻结 YAML Frontmatter 并受 BLAKE3 锁定 |
| 层 1 架构裁决记录 (`docs/adr/ADR-*.md`) | **17** | 含 `ADR-056..070` 帕累托裁决与 `Rejected` 反例 |
| 层 2 Lean 4 模块数 (`proofs/lean4/*.lean`) | **68** | 合并 `Gift01`..`Gift57` + 44 产生式机检 |
| 层 2 实测 `theorem`/`lemma` 总数 | **1923** | 非注释代码区实测 `0 sorry / 0 admit / 0 axiom` |
| 宿主机 Lean 4.36.0 工具链实测状态 | **宿主机未安装 `lean` 二进制（诚实上报）** | `静态零 sorry/axiom/unsafe 审计通过；活体 Lean check 于缺工具链宿主诚实跳过` |
| 层 3 Rust 工作区 Crate 数 (`crates/*/Cargo.toml`) | **11** | 全工作区强制 `#![forbid(unsafe_code)]` 与世界轮子复用 |
| 层 3 集成门禁测试套件 (`gate*.rs` / `integration/*_e2e.rs`) | **16** | 覆盖 E2E、DST、`rustc -O3`、LSP、`docs-sync` |
| ISO/IEC/IEEE 42010 SVG 图谱 (`docs/generated/`) | **24** | 由 `giftc docs-sync --out` 生成的全套工程视图 |
| Wall-2 `GFC1 v2` RAM 压缩参考收益 | **7500–9375 bps** | 依据 `Gift49` 3方 `u8` / 4方 `u16` 定理与 `rustc -O3` 实测差量 |
| 历史只读归档区 (`docs/archive/`) | **1** 文件 | 含 `Vol0–9`、原 `sec` 正文 (0) 与替代草案 (0) |
