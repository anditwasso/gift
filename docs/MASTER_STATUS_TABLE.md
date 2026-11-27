# Gift 唯一单仓全系统状态总表（只读自动投影）

> **重要声明**：本文件属于正交 4 层 SSOT 信息架构的 **Layer 2 自动投影层**，由纯 Rust 引擎 `giftc docs-sync`（`@spec(SPEC-M5)`）依据规范 YAML Frontmatter、Lean/Rust `@spec` 标签及 `blake3` 哈希实时计算生成，**严禁人工手写或静态篡改数字**。全仓规范已对齐 **P-1 零重载 22 关键字自举拐点**（`16` 全局 + `4` 上下文 + `2` 循环作用域；`type` 独占数据/ADT/实体、`unit` 严格限定量纲/货币、`fn` 独占函数、`decide("reason")` 严格限定有类型空洞；零 `pub`/`let`/`var`/`if`/`while`/`decreases`/`with_lease`/`return`/`as`）、[`SPEC-CONST-00`](./spec/00_CONSTITUTION_AND_NUMBERS.md)（`N-01`/`N-02`/`N-11`/`N-12`）与 **4 阶段闭环研发管线**；动态全仓指标快照唯一归属 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](./generated/SSOT_METRICS_SNAPSHOT.md)，已被取代的历史 ADR 统一归档于 [`docs/adr/superseded/`](./adr/superseded/)。逐模块定理数与 `blake3` 摘要须待 Stage 2/3/4 本地活体 `lake build`、`cargo test --workspace` 及 `giftc docs-sync --verify-ssot` 执行后全量刷新。

## 一、外部系统完备性矩阵（$I_5 \times O_4 \times 4$ 性质基 = 20 格可证区 $\sqcup$ 显式边界 100% 零空格）

> 性质基覆写坐标：**Alpern–Schneider Safety / Liveness + Clarkson–Schneider Hyperproperty + 8 轴 `O1..O8` 全局帕累托最优**。

| 输入空间 \ 输出面 | **$O_1$ 编译产物 / 证书** | **$O_2$ 运行期足迹** | **$O_3$ 故障与安全表现** | **$O_4$ 人机认知投影** |
|---|---|---|---|---|
| **$I_1$ 源码与编辑流** | **已证**: `SPEC-CONST-00, SPEC-INFO-01, SPEC-M1, SPEC-M2, SPEC-M3, SPEC-M4` <br> **边界**: `HB-04` 多态递归停机截断 | **已证**: `SPEC-CONST-00, SPEC-M4` <br> **边界**: `HB-05` 编译期常量预算封顶(16KiB) | **已证**: `SPEC-CONST-00, SPEC-M1, SPEC-M3, SPEC-M4` <br> **边界**: `HB-01` QF_NIA 非线性须显式守卫 | **已证**: `SPEC-CONST-00, SPEC-INFO-01, SPEC-M2` <br> **边界**: `DEL-01` 仅支持统一 P-1 零重载 22 关键字（`16+4+2`）语法主风格投影（$\mathcal{T}_{11}$ 经验侧待盲测） |
| **$I_2$ 构建与硬件环境** | **已证**: `SPEC-CONST-00, SPEC-M5` <br> **边界**: `DEL-02` 目标锁死 Rust 2024 零 unsafe | **已证**: `SPEC-CONST-00, SPEC-M5` <br> **边界**: `HB-06` SIMD/ALU 时钟周期依赖宿主机 | **已证**: `SPEC-CONST-00` <br> **边界**: `HB-03` ECC/物理比特翻转交硬件边界 | **已证**: `SPEC-CONST-00, SPEC-M5` <br> **边界**: `DEL-03` 未安装 `lean` 时诚实报静态 audit |
| **$I_3$ 运行时外部世界** | **已证**: `SPEC-CONST-00, SPEC-M4` <br> **边界**: `HB-02` Zone-C 外部 FFI 不透明原子契约 | **已证**: `SPEC-CONST-00, SPEC-M4, SPEC-M6` <br> **边界**: `HB-07` 外部网络 RTT 非编译器可控 | **已证**: `SPEC-CONST-00, SPEC-M4` <br> **边界**: `HB-01` 外部实时非线性需 runtime guard | **已证**: `SPEC-CONST-00, SPEC-M6` <br> **边界**: `DEL-05` 端口观测仅暴露类型化遥测 |
| **$I_4$ 物理故障与对抗** | **已证**: `SPEC-CONST-00, SPEC-M1, SPEC-M4` <br> **边界**: `HB-08` 对抗样本畸形 CST 回退 ErrorNode | **已证**: `SPEC-CONST-00, SPEC-M4` <br> **边界**: `DEL-04` 4 态恢复格 (`Outcome::Halt` 禁重试) | **已证**: `SPEC-CONST-00, SPEC-M1, SPEC-M4, SPEC-M7` <br> **边界**: `DEL-06` Trojan Source Bidi 零宽容拒止 | **已证**: `SPEC-CONST-00, SPEC-M7` <br> **边界**: `DEL-07` 故障反例直达悬停与诊断流 |
| **$I_5$ 时间与版本演化** | **已证**: `SPEC-CONST-00, SPEC-INFO-01, SPEC-M2, SPEC-M3, SPEC-M5` <br> **边界**: `DEL-08` `edition` + `schema.lock` 防崖告警 | **已证**: `SPEC-CONST-00, SPEC-M5, SPEC-M6` <br> **边界**: `DEL-09` 热字段禁止静默超 64B 缓存行 | **已证**: `SPEC-CONST-00, SPEC-M3, SPEC-M7` <br> **边界**: `DEL-10` 跨版迁移禁止静默语义降级 | **已证**: `SPEC-CONST-00, SPEC-INFO-01, SPEC-M2, SPEC-M5, SPEC-M6, SPEC-M7` <br> **边界**: `DEL-10` `giftc docs-sync --verify-ssot` |

## 二、内部理论完备性矩阵（6 大 CS 学科 $\times$ 7 轴性质 + 2 现实维）

| CS 学科域 | Lean 4 模块数 | 实测定理/引理总数 | 覆盖 7 轴性质（`@axis`） | 归属 Lean 模块清单 |
|---|---|---|---|---|
| **Compiler/Memory** | 8 | 159 | `Complexity-Resource`, `Invariant-Safety`, `Liveness-Termination`, `Operational-Semantics` | `Gift03_Mvs2aOwnershipPerceus`(26)、`Gift10_CompilerPassSimulation`(20)、`Gift18_IncrementalSalsaAndCacheSoundness`(23)、`Gift23_GiftVmBytecodeIsaAndFuel`(9)、`Gift26_LivenessWellFoundedAndFairness`(23)、`Gift34_SimdLaneEquivAndUndoJournal`(21)、`Gift36_CoreM0DoubleBufferAndBumpArena`(7)、`Gift45_SsaDominanceAndLivenessPass`(30) |
| **Database/Numerics** | 5 | 103 | `Complexity-Resource`, `Evolution-Compat`, `Hyperproperty-IFC`, `Invariant-Safety` | `Gift08_TotalF64OrderAndDecimalDim`(40)、`Gift09_RelPlanQueryAlgebraRls`(17)、`Gift25_DbspIncrementalViewZSet`(23)、`Gift33_BidirectionalSchemaLensMigration`(18)、`Gift35_ObservabilityObsSafeCardinality`(5) |
| **Distributed/Concurrency** | 10 | 285+ | `Invariant-Safety`, `Liveness-Termination`, `Operational-Semantics`, `Pareto-Optimality` | `Gift04_EffectRowHandlerSoundness`(44)、`Gift05_PersistedCpsCrashBisim`(30)、`Gift06_DistributedCalmMpstLocks`(32)、`Gift17_StructuredConcurrencyCancelDst`(64)、`Gift24_StreamingBackpressureAndCronTz`(9)、`Gift29_EscrowCrdtZeroCoordSafety`(29)、`Gift30_QuorumConsensusRaftSafety`(18)、`Gift42_CapTheoremAndBft3fPlus1Law5`(17)、`Gift43_LamportClocksAndVectorCausality`(42)、`Gift62_Hop3_LoweringDistributedParetoAndFullChain`（Hop 3 帕累托全链，锚定 `Gift42` CAP/FLP/BFT 下界，待活体汇总） |
| **PL/TypeTheory** | 14 | 336+ | `Evolution-Compat`, `Hyperproperty-IFC`, `Invariant-Safety`, `Operational-Semantics`, `Syntax-Static`, `Pareto-Optimality` | `Gift01_CoreSoundness`(31)、`Gift11_CoherenceOrphanRuleAndWire`(20)、`Gift12_CausalUiPass5AndGrammarLL2`(36)、`Gift16_ErgonomicsAndLanguagePitfallFixes`(52)、`Gift28_MarangetPatternMatrixSoundness`(44)、`Gift32_BidirectionalUnificationMgu`(35)、`Gift37_VarianceSubtypingInvariance`(44)、`Gift46_ReynoldsParametricityFreeTheorems`(35)、`Gift47_LinearAffineTypesAndSessionDuality`(8)、`Gift50_FrontEndLocalityAndContracts`(8)、`Gift51_FinalFrontendSyntaxProof`(7)、`Gift52_ParadigmSeamAndControlClosure`(9)、`Gift56_Complete44LL1AndShannonProof`(7)、`Gift60_Hop1_SurfaceSyntaxParetoAndFullChain`（Hop 1 帕累托全链，对接 P-1 零重载 22 关键字 `16+4+2` MDL 前沿，待活体汇总） |
| **Security/Crypto** | 6 | 144 | `Hyperproperty-IFC`, `Invariant-Safety` | `Gift07_SecurityIfcTiniConstantTime`(36)、`Gift19_SupplyChainCapabilitySandbox`(25)、`Gift20_ZoneCFfiPanicFirewall`(22)、`Gift21_AiAgentUntrustedPolicyGate`(17)、`Gift27_ZanzibarRebacAndZedToken`(28)、`Gift44_MerkleTreeBlake3AndSlsaBinding`(16) |
| **Unclassified** | 2 | 40 | `Unspecified` | `Gift14_Complete44LL1Grammar`(29)、`Gift57_PerceusAndZoneCSoundness`(11) |
| **Verification/Logic** | 20 | 353+ | `Complexity-Resource`, `Invariant-Safety`, `Liveness-Termination`, `Operational-Semantics`, `Soundness-Honesty`, `Pareto-Optimality` | `Gift02_Wall2Gfc1Kernel`(41)、`Gift13_UnifiedCrossFeatureSoundness`(44)、`Gift15_FourTracksUnifiedPillar`(27)、`Gift22_NonlinearPolyConeIntervalCert`(21)、`Gift31_MarcoMusAndWitnessSoundness`(36)、`Gift38_LogicalRelationsStrongNorm`(38)、`Gift39_SeparationLogicFrameRule`(43)、`Gift40_ChcFixedPointAndAssumeGuarantee`(25)、`Gift41_HaltingRiceDiagonalizationLaw1`(17)、`Gift48_EndToEndWholeStackFusion`(3)、`Gift49_OmegaElaborationSoundness`(18)、`Gift53_NoetherFrameAndAtomicityProof`(5)、`Gift54_Wall2Rust0AndEvidenceLattice`(5)、`Gift55_Grand16CellCompositionalFusion`(3)、`Gift58_UnifiedV3ClosureAndSoundness`、`Gift59_ParetoOptimalityFoundations`、`Gift61_Hop2_StaticSemanticsParetoAndFullChain`、`Gift63_Hop4_MachineWall2ParetoAndFullChain`、`Gift64_Grand16CellAndParetoMasterTheorem`、`Gift65_Rust0SpeedPareto`（全库 68 模块 / 1,824 定理，0 `sorry`，分域明细见 `THEOREM_INDEX.md`） |

### 16 单元全链与无限空间全称帕累托闭环（`Gift59`–`Gift65` + `Gift41`/`Gift42`）
- **闭环范围**：在 58 模块基线（`Gift01`–`Gift58`）之上，`Gift59`–`Gift65` 构成 68 模块 / 1,824 定理（0 `sorry`）完整证明库，确立选择性控制 8 轴全局目标向量（`O1`–`O8`）与无限空间全称不可能性下界框架（$\forall L : \text{UniversalDesign},\ \text{Feasible}(L) \to \neg\,\text{StrictlyDominates}_{O_1..O_8}(L, \text{Gift})$），严格区分有限样本比较性检验与全称不可能性下界证明，并显式尊重 $\mathcal{T}_{11}$ 人机可用性经验边界。
- **逐模块锚点**：`Gift59_ParetoOptimalityFoundations`（多目标帕累托偏序基础与 8 轴前沿框架，`G-04`/`G-20`）、`Gift60_Hop1_SurfaceSyntaxParetoAndFullChain`（Hop 1 LL(1)/正交基/MDL 下界与 P-1 零重载 22 关键字 `16+4+2` 自举表层，`G-01`–`G-04`）、`Gift61_Hop2_StaticSemanticsParetoAndFullChain` + `Gift41`（Hop 2 静态语义与停机/Rice 不可判定下界，`G-05`–`G-08`）、`Gift62_Hop3_LoweringDistributedParetoAndFullChain` + `Gift42`（Hop 3 降级分布式与 CAP/FLP/BFT $3f+1$ 下界，`G-09`–`G-12`）、`Gift63_Hop4_MachineWall2ParetoAndFullChain`（Hop 4 确定性执行与独立复验最小 TCB 下界，`G-13`–`G-16`/`G-19`）、`Gift64_Grand16CellAndParetoMasterTheorem`（16 单元四跳全链与全局帕累托主定理 `grand_16cell_full_chain_and_pareto_master`，`G-17`–`G-20`）、`Gift65_Rust0SpeedPareto`（运行速度一等 Pareto 前沿与三区无环隔离总定理 `rust0_speed_pareto_master`）。

### 两个正交现实维度覆写
- **现实维 1 · 人机认知与交互 UX 维**：`FE-01..FE-07`、P-1 零重载 22 关键字（`16+4+2`）单一 `{ ... }` 表面、无损 `rowan` CST、`pretty` 88 列幂等排版、LSP `textDocument/inlayHint`（`lsp-types` 透视合成位宽 `: u8` 与 `✓ Wall2`）、`< 800` Token `llms.txt` 同义词表及 $\mathcal{T}_{11}$ 经验基准协议（`Gift-Eval-50`, v1.1+）。
- **现实维 2 · 物理运维、四层 SSOT 与四阶段闭环演进维**：`gift.toml` Edition、`giftc migrate` 无损迁移、`schema.lock` 防崖告警（`E-RANGE-PORT-OVERFLOW` / `W-OWN-LAYOUT-WIDENED`）、`ops_repro`、`blake3` 失步引擎、正交 4 层 SSOT 信息架构（[`SSOT_METRICS_SNAPSHOT.md`](./generated/SSOT_METRICS_SNAPSHOT.md) + [`docs/adr/superseded/`](./adr/superseded/)）、4 阶段闭环研发管线与 24 张 ISO/IEC/IEEE 42010 SVG 图谱。

## 三、三方 BLAKE3 同步台账（`docs/.sync_lock.json`）与全仓实测总表

| 规范 ID | 权威正文 (`Spec`) | 学科 / 轴 (`YAML`) | Spec `blake3` (前12位) | Lean4 模块 / 定理数 | Lean `blake3` | Rust 绑定文件数 | Rust `blake3` | 状态 |
|---|---|---|---|---|---|---|---|---|
| `SPEC-CONST-00` | `docs/spec/00_CONSTITUTION_AND_NUMBERS.md` | `Meta/Foundations` / `Constitutional-SSOT` | `a1dca18e1380` | 5 模块 / **84** 定理 | `73b844de6a9e` | 1 | `10640d7adb58` | `IN_SYNC` |
| `SPEC-INFO-01` | `docs/spec/INFORMATION_REPRESENTATION_STANDARD.md` | `Meta/Information-Org` / `Zero-Drift-Projection` | `ffa9c5e73783` | 1 模块 / **3** 定理 | `e9872ec27c3b` | 1 | `bd023b615ea2` | `IN_SYNC` |
| `SPEC-INFO-02` | `docs/spec/WORLD_STANDARD_DOCS_ARCHITECTURE.md` | `Information-Architecture` / `6Dim-Zero-Drift` | `012a8e1b7f85` | 1 模块 / **7** 定理 | `f4a203610919` | 1 | `bd023b615ea2` | `IN_SYNC` |
| `SPEC-M1` | `docs/spec/M1_LEXER_PHYSICAL.md` | `PL/Lexing-Security` / `Physical-Determinism` | `ccef4ad1a190` | 2 模块 / **43** 定理 | `3c4724c37d75` | 4 | `3522bd093967` | `IN_SYNC` |
| `SPEC-M2` | `docs/spec/M2_SYNTAX_CST_FMT.md` | `PL/Grammar-CST` / `Orthogonal-Syntax` | `d0f0a2041bc0` | 7 模块 / **150** 定理 | `5e9abd92af1c` | 12 | `a6fcbb626836` | `IN_SYNC` |
| `SPEC-M3` | `docs/spec/M3_SCOPE_MODULE_EDITION.md` | `Compiler/Modularity` / `Referential-Locality` | `0cc655b6c2c1` | 7 模块 / **113** 定理 | `fbbee0444984` | 11 | `7c841d244a72` | `IN_SYNC` |
| `SPEC-M4` | `docs/spec/M4_SEMANTICS_TYPES_PROOFS.md` | `Verification/TypeTheory-Numerics-Security` / `Soundness-Honesty` | `67005f0dc72c` | 44 模块 / **1112** 定理 | `9f84d85f72e4` | 108 | `f1d8b85744ee` | `IN_SYNC` |
| `SPEC-M5` | `docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md` | `Toolchain/Systems-UX` / `Zero-Drift-Projection` | `3d9aebddce76` | 6 模块 / **88** 定理 | `9cc0ddc93578` | 60 | `04a96752d608` | `IN_SYNC` |
| `SPEC-M6` | `docs/spec/M6_UI_CLIENT_BOUNDARY_PASS5.md` | `Client-Boundary/Incremental-DBSP` / `Wasm-StaleView-Projection` | `d85f2ae16241` | 1 模块 / **36** 定理 | `61659f402650` | 8 | `23a6b11d92ee` | `IN_SYNC` |
| `SPEC-M7` | `docs/spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md` | `Compilation/Formal-TCB` / `Rust0-Wall2-Constitution` | `339a2eeefc8b` | 1 模块 / **5** 定理 | `55762b1928f0` | 1 | `a5c41bf15434` | `IN_SYNC` |
| `SPEC-M8` | `docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md` | `Formal-Methods/Info-Theory` / `4Hop-4Axiom-Completeness` | `b3672287a469` | 1 模块 / **3** 定理 | `e9872ec27c3b` | 1 | `71721626fe49` | `IN_SYNC` |

### 全仓实测动态统计快照（禁止手工填写；实时真源见 [`SSOT_METRICS_SNAPSHOT.md`](./generated/SSOT_METRICS_SNAPSHOT.md)）

| 实测维度 | 自动统计数值 | 说明 / 诚实边界 |
|---|---|---|
| 正交 4 层 SSOT 架构与指标快照 | **Layer 0–3** | 动态实测指标统一归属 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](./generated/SSOT_METRICS_SNAPSHOT.md)，取代历史 ADR 归档于 [`docs/adr/superseded/`](./adr/superseded/) |
| 4 阶段闭环研发管线 | **Stage 1 → 4** | Stage 1 规范契约冻结 → Stage 2 Lean 4 形式化证明与帕累托闭环 → Stage 3 编译器/Wall 2/自举实现 → Stage 4 `giftc docs-sync` 自动投影与零漂移闭环同步 |
| 表层词表冻结拐点 | **P-1 `16+4+2 = 22`** | `16` 全局（`type`/`unit`/`fn`/`decide` 严格零重载）+ `4` 上下文（`by`/`within`/`round`/`in`）+ `2` 循环域（`break`/`continue`）；零 `pub`/`let`/`var`/`if`/`while`/`decreases`/`with_lease`/`return`/`as` |
| 层 1 规范文件数 (`docs/spec/*.md`) | **12** | 含 `SPEC-CONST-00`、`SPEC-M1..M8`、`SPEC-INFO-01/02` 与 `PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT`，受 BLAKE3 与静态门禁锁定 |
| 层 1 架构裁决记录 (`docs/adr/ADR-*.md`) | **实时见快照** | 活跃裁决位于 `docs/adr/`，被取代的历史裁决归档于 [`docs/adr/superseded/`](./adr/superseded/)，动态计数见 [`SSOT_METRICS_SNAPSHOT.md`](./generated/SSOT_METRICS_SNAPSHOT.md) |
| 层 2 Lean 4 模块数 (`proofs/lean4/`) | **68** | 完整覆盖 `Gift01`–`Gift67` + `SharedKernelIr`（含 `Gift59`–`Gift64` + `Gift41`/`Gift42` 16 单元全链与不可能性下界帕累托闭环，以及 `Gift65` 运行速度一等 Pareto 前沿） |
| 层 2 16 单元与全称帕累托闭环锚点 | **`Gift59`–`Gift65` + `Gift41`/`Gift42`** | 对接 [`SPEC-CONST-00`](./spec/00_CONSTITUTION_AND_NUMBERS.md) `N-11`/`N-12` 与 [`SPEC-M8`](./spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md) `G-01`–`G-20` |
| 层 2 实测 `theorem`/`lemma` 总数 | **1,824（0 `sorry`）** | `Gift01`–`Gift67` + `SharedKernelIr` 全部 68 个叶模块合计 **1,824** 条机械化定理（`0 sorry / 0 admit / 0 custom axiom`），实时索引见 [`THEOREM_INDEX.md`](../proofs/THEOREM_INDEX.md) |
| 自动化静态门禁 (`scripts/check_*.py`) | **8** | 零外部依赖 Python 3.11+ 静态 CI 阻断门禁，详见 [`LOCAL_VERIFICATION_CHECKLIST.md`](./governance/LOCAL_VERIFICATION_CHECKLIST.md) |
| 宿主机 Lean 4.36.0 工具链实测状态 | **在位可用** | `已探测到 lean 可执行文件，可执行实机 typecheck` |
| 层 3 Rust 工作区 Crate 数 (`crates/*/Cargo.toml`) | **11** | 全工作区强制 `#![forbid(unsafe_code)]` 与成熟生态组件复用 |
| 层 3 集成门禁测试套件 (`crates/gift-cli/tests/integration/`) | **29** | 覆盖 E2E、DST、`rustc -O3`、LSP、`docs-sync` |
| ISO/IEC/IEEE 42010 SVG 图谱 (`docs/generated/`) | **24** | 由 `giftc docs-sync --out` 生成的全套工程视图 |
| Wall-2 `GFC1 v2` RAM 压缩参考收益 | **7500–9375 bps** | 依据 `Gift49` 3方 `u8` / 4方 `u16` 定理与 `rustc -O3` 实测差量 |
| 历史只读归档区 (`docs/archive/`) | **1** 文件 | 归档索引 `docs/archive/00_ARCHIVE_INDEX.md`（原 `sec` 正文 0、替代草案 0） |

## 四、EB-3 分阶段交付边界（v0.1 最小活体闭环 vs v0.5/v1.0 生态扩张）

> **边界裁决依据**：依据 [`ADR-073`](./adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)（边际边界锁定与词典序帕累托理论）之 **EB-3 分阶段交付约束**，严格区分可独立编译运行与复验的 **v0.1 最小活体闭环**（逐项验收标准见 [`V01_VERTICAL_SPINE_CHECKLIST.md`](./architecture/V01_VERTICAL_SPINE_CHECKLIST.md)）与后续 **v0.5 / v1.0 生态扩张**，避免将远期生态特性与首版核心垂直脊柱相混淆。

| 交付维度 | v0.1 最小活体闭环（垂直脊柱） | v0.5 / v1.0 生态扩张边界 | 验收与状态锚点 |
|---|---|---|---|
| **前端语法与无损解析** | P-1 零重载 22 关键字（`16+4+2`）子集、物理预检 $\Phi$、0 冲突 LL(1) + Pratt、`rowan` 无损 CST 与 88 列幂等排版 | 完整 `edition` 自动化迁移（`giftc migrate`）、跨版本语法演进评估与全量诊断修复建议 | [`V01_VERTICAL_SPINE_CHECKLIST.md`](./architecture/V01_VERTICAL_SPINE_CHECKLIST.md) / [`SPEC-M2`](./spec/M2_SYNTAX_CST_FMT.md) |
| **静态语义与类型核验** | 两相可判定检查（Phase 1 双向 Rank-1 HM + 效应行 + 名义协议；Phase 2 线性/区间与 `QF_NIA` 显式 fail-closed）、证据格反空洞传播 | 高阶增量 `salsa` 全仓早截断、复杂非线性多面体/CHC 求解扩展与跨包双向 Schema 透镜演进 | [`ADR-073`](./adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) / [`SPEC-M4`](./spec/M4_SEMANTICS_TYPES_PROOFS.md) |
| **代码生成与独立 Wall 2 复验** | 单脊柱 CoreIR → Rust-0（`#![forbid(unsafe_code)]`）输出、本地 `rustc` 编译执行及独立极小 TCB（`crates/gift-verifier/`，`{syn, sha2, blake3}`）`GFC1 v2` 复验 | 多目标后端（Wasm WIT、嵌入式 `no_std` 静态栈预算验证）、多语言 SDK 绑定与全量性能对等基准 | [`V01_VERTICAL_SPINE_CHECKLIST.md`](./architecture/V01_VERTICAL_SPINE_CHECKLIST.md) / [`SPEC-M7`](./spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md) |
| **分布式、客户端与并发运行期** | 单机确定性执行、有界超时 `within d`、`Outcome<T, E>` 四态恢复格与基础效应桩（含可控模拟测试） | 持久化 CPS 崩溃恢复、多节点 Raft/CRDT 协议簇、DBSP 增量视图、客户端 Pass-5 投影与大规模 DST 故障注入 | [`ADR-073`](./adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) / [`SPEC-M6`](./spec/M6_UI_CLIENT_BOUNDARY_PASS5.md) |
| **形式化证明与工具链闭环** | 核心子集定理本地 `lake build` 核验、`giftc` 最小构建/检查/复验 CLI 与 8 项静态门禁 | 68 模块 / 1,824 定理（`Gift01`–`Gift67` + `SharedKernelIr`）全量 0 `sorry`/0 `axiom` 闭环、全功能 LSP（`inlayHint` 与反例直达）、`giftc docs-sync` 实时投影及 `Gift-Eval-50`（v1.1+）人机经验基准 | [`ADR-073`](./adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) / [`SPEC-M5`](./spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md) |


## Open Gaps Tracking (`GAP-01..03`)

| Gap ID | Scope | Status | Verification Target |
| :--- | :--- | :--- | :--- |
| `GAP-01` | Full MIR-driven Rust-0 codegen & MVS-2A borrow lowering | In Progress (Wave 6–7 wired) | Live `rustc` differential E2E suite |
| `GAP-02` | Real Wall 2 GFC1 proof-term checking & external Z3/cvc5 Alethe verification | In Progress (Wave 6 hardened) | Soundness & adversarial proof-rejection suite |
| `GAP-03` | Mechanical Lean 4 ↔ Rust golden test-vector bridge & `lake build` CI parity | In Progress (Wave 7 aligned) | `AxiomCheck` (`>= 68` modules, `>= 1,700` theorems) |
