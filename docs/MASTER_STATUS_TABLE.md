# Gift 唯一单仓全系统状态总表（只读自动投影）

> **重要声明**：本文件由纯 Rust 引擎 `giftc docs-sync`（`@spec(SPEC-M5)`）依据规范 YAML Frontmatter、Lean/Rust `@spec` 标签及 `blake3` 哈希实时计算生成，**严禁人工手写或静态篡改数字**。

## 一、外部系统完备性矩阵（$I_5 \times O_4 \times 4$ 性质基 = 20 格可证区 $\sqcup$ 显式边界 100% 零空格）

> 性质基覆写坐标：**Alpern–Schneider Safety / Liveness + Clarkson–Schneider Hyperproperty + Pareto 最优**。

| 输入空间 \ 输出面 | **$O_1$ 编译产物 / 证书** | **$O_2$ 运行期足迹** | **$O_3$ 故障与安全表现** | **$O_4$ 人机认知投影** |
|---|---|---|---|---|
| **$I_1$ 源码与编辑流** | **已证**: `SPEC-CONST-00, SPEC-M1, SPEC-M2, SPEC-M3, SPEC-M4` <br> **边界**: `HB-04` 多态递归停机截断 | **已证**: `SPEC-CONST-00, SPEC-M4` <br> **边界**: `HB-05` 编译期常量预算封顶(16KiB) | **已证**: `SPEC-CONST-00, SPEC-M1, SPEC-M3, SPEC-M4` <br> **边界**: `HB-01` QF_NIA 非线性须显式守卫 | **已证**: `SPEC-CONST-00, SPEC-M2` <br> **边界**: `DEL-01` 仅支持统一语法主风格投影 |
| **$I_2$ 构建与硬件环境** | **已证**: `SPEC-CONST-00, SPEC-M5` <br> **边界**: `DEL-02` 目标锁死 Rust 2024 零 unsafe | **已证**: `SPEC-CONST-00, SPEC-M5` <br> **边界**: `HB-06` SIMD/ALU 时钟周期依赖宿主机 | **已证**: `SPEC-CONST-00` <br> **边界**: `HB-03` ECC/物理比特翻转交硬件边界 | **已证**: `SPEC-CONST-00, SPEC-M5` <br> **边界**: `DEL-03` 未安装 `lean` 时诚实报静态 audit |
| **$I_3$ 运行时外部世界** | **已证**: `SPEC-CONST-00, SPEC-M4` <br> **边界**: `HB-02` Zone-C 外部 FFI 不透明原子契约 | **已证**: `SPEC-CONST-00, SPEC-M4` <br> **边界**: `HB-07` 外部网络 RTT 非编译器可控 | **已证**: `SPEC-CONST-00, SPEC-M4` <br> **边界**: `HB-01` 外部实时非线性需 runtime guard | **已证**: `SPEC-CONST-00` <br> **边界**: `DEL-05` 端口观测仅暴露类型化遥测 |
| **$I_4$ 物理故障与对抗** | **已证**: `SPEC-CONST-00, SPEC-M1, SPEC-M4` <br> **边界**: `HB-08` 对抗样本畸形 CST 回退 ErrorNode | **已证**: `SPEC-CONST-00, SPEC-M4` <br> **边界**: `DEL-04` 4 态恢复格 (`FatalUnknown` 禁重试) | **已证**: `SPEC-CONST-00, SPEC-M1, SPEC-M4` <br> **边界**: `DEL-06` Trojan Source Bidi 零宽容拒止 | **已证**: `SPEC-CONST-00` <br> **边界**: `DEL-07` 故障反例直达悬停与诊断流 |
| **$I_5$ 时间与版本演化** | **已证**: `SPEC-CONST-00, SPEC-M2, SPEC-M3, SPEC-M5` <br> **边界**: `DEL-08` `edition` + `schema.lock` 防崖告警 | **已证**: `SPEC-CONST-00, SPEC-M5` <br> **边界**: `DEL-09` 热字段禁止静默超 64B 缓存行 | **已证**: `SPEC-CONST-00, SPEC-M3` <br> **边界**: `DEL-10` 跨版迁移禁止静默语义降级 | **已证**: `SPEC-CONST-00, SPEC-M2, SPEC-M5` <br> **边界**: `DEL-10` `giftc docs-sync --verify-ssot` |

## 二、内部理论完备性矩阵（6 大 CS 学科 $\times$ 7 轴性质 + 2 现实维）

| CS 学科域 | Lean 4 模块数 | 实测定理/引理总数 | 覆盖 7 轴性质（`@axis`） | 归属 Lean 模块清单 |
|---|---|---|---|---|
| **Compiler/Memory** | 8 | 159 | `Complexity-Resource`, `Invariant-Safety`, `Liveness-Termination`, `Operational-Semantics` | `Gift03_Mvs2aOwnershipPerceus`(26)、`Gift10_CompilerPassSimulation`(20)、`Gift18_IncrementalSalsaAndCacheSoundness`(23)、`Gift23_GiftVmBytecodeIsaAndFuel`(9)、`Gift26_LivenessWellFoundedAndFairness`(23)、`Gift34_SimdLaneEquivAndUndoJournal`(21)、`Gift36_CoreM0DoubleBufferAndBumpArena`(7)、`Gift45_SsaDominanceAndLivenessPass`(30) |
| **Database/Numerics** | 5 | 103 | `Complexity-Resource`, `Evolution-Compat`, `Hyperproperty-IFC`, `Invariant-Safety` | `Gift08_TotalF64OrderAndDecimalDim`(40)、`Gift09_RelPlanQueryAlgebraRls`(17)、`Gift25_DbspIncrementalViewZSet`(23)、`Gift33_BidirectionalSchemaLensMigration`(18)、`Gift35_ObservabilityObsSafeCardinality`(5) |
| **Distributed/Concurrency** | 9 | 285 | `Invariant-Safety`, `Liveness-Termination`, `Operational-Semantics` | `Gift04_EffectRowHandlerSoundness`(44)、`Gift05_PersistedCpsCrashBisim`(30)、`Gift06_DistributedCalmMpstLocks`(32)、`Gift17_StructuredConcurrencyCancelDst`(64)、`Gift24_StreamingBackpressureAndCronTz`(9)、`Gift29_EscrowCrdtZeroCoordSafety`(29)、`Gift30_QuorumConsensusRaftSafety`(18)、`Gift42_CapTheoremAndBft3fPlus1Law5`(17)、`Gift43_LamportClocksAndVectorCausality`(42) |
| **PL/TypeTheory** | 11 | 357 | `Evolution-Compat`, `Hyperproperty-IFC`, `Invariant-Safety`, `Operational-Semantics`, `Syntax-Static` | `Gift01_CoreSoundness`(31)、`Gift11_CoherenceOrphanRuleAndWire`(20)、`Gift12_CausalUiPass5AndGrammarLL2`(36)、`Gift14_Omega48_LL1MachineCheck`(44)、`Gift16_ErgonomicsAndLanguagePitfallFixes`(52)、`Gift28_MarangetPatternMatrixSoundness`(44)、`Gift32_BidirectionalUnificationMgu`(35)、`Gift37_VarianceSubtypingInvariance`(44)、`Gift46_ReynoldsParametricityFreeTheorems`(35)、`Gift47_LinearAffineTypesAndSessionDuality`(8)、`Gift50_FrontEndLocalityAndContracts`(8) |
| **Security/Crypto** | 6 | 144 | `Hyperproperty-IFC`, `Invariant-Safety` | `Gift07_SecurityIfcTiniConstantTime`(36)、`Gift19_SupplyChainCapabilitySandbox`(25)、`Gift20_ZoneCFfiPanicFirewall`(22)、`Gift21_AiAgentUntrustedPolicyGate`(17)、`Gift27_ZanzibarRebacAndZedToken`(28)、`Gift44_MerkleTreeBlake3AndSlsaBinding`(16) |
| **Verification/Logic** | 11 | 313 | `Complexity-Resource`, `Invariant-Safety`, `Liveness-Termination`, `Operational-Semantics` | `Gift02_Wall2Gfc1Kernel`(41)、`Gift13_UnifiedCrossFeatureSoundness`(44)、`Gift15_FourTracksUnifiedPillar`(27)、`Gift22_NonlinearPolyConeIntervalCert`(21)、`Gift31_MarcoMusAndWitnessSoundness`(36)、`Gift38_LogicalRelationsStrongNorm`(38)、`Gift39_SeparationLogicFrameRule`(43)、`Gift40_ChcFixedPointAndAssumeGuarantee`(25)、`Gift41_HaltingRiceDiagonalizationLaw1`(17)、`Gift48_EndToEndWholeStackFusion`(3)、`Gift49_OmegaElaborationSoundness`(18) |

### 两个正交现实维度覆写
- **现实维 1 · 人机认知与交互 UX 维**：`FE-01..FE-07`、双模式无损 `rowan` CST、`pretty` 88 列幂等排版、LSP `textDocument/inlayHint`（`lsp-types` 透视合成位宽 `: u8` 与 `✓ Wall2`）及 `< 800` Token `llms.txt` 同义词表。
- **现实维 2 · 物理运维与全生命周期演化维**：`gift.toml` Edition、`giftc migrate` 无损迁移、`schema.lock` 防崖告警（`E-RANGE-PORT-OVERFLOW` / `W-OWN-LAYOUT-WIDENED`）、`ops_repro`、`blake3` 失步引擎与 24 张 ISO/IEC/IEEE 42010 SVG 图谱。

## 三、三方 BLAKE3 同步台账（`docs/.sync_lock.json`）与全仓实测总表

| 规范 ID | 权威正文 (`Spec`) | 学科 / 轴 (`YAML`) | Spec `blake3` (前12位) | Lean4 模块 / 定理数 | Lean `blake3` | Rust 绑定文件数 | Rust `blake3` | 状态 |
|---|---|---|---|---|---|---|---|---|
| `SPEC-CONST-00` | `docs/spec/00_CONSTITUTION_AND_NUMBERS.md` | `Meta/Foundations` / `Constitutional-SSOT` | `2f034fedc922` | 3 模块 / **74** 定理 | `930779d0be3a` | 1 | `9983c9e4fcc4` | `IN_SYNC` |
| `SPEC-M1` | `docs/spec/M1_LEXER_PHYSICAL.md` | `PL/Lexing-Security` / `Physical-Determinism` | `9f54a1cdabd7` | 2 模块 / **80** 定理 | `864db238d624` | 1 | `6fdc52f69a06` | `IN_SYNC` |
| `SPEC-M2` | `docs/spec/M2_SYNTAX_CST_FMT.md` | `PL/Grammar-CST` / `Orthogonal-Syntax` | `31922446c009` | 5 模块 / **171** 定理 | `7f80afb39235` | 2 | `a686b854e169` | `IN_SYNC` |
| `SPEC-M3` | `docs/spec/M3_SCOPE_MODULE_EDITION.md` | `Compiler/Modularity` / `Referential-Locality` | `0d7e1382f203` | 5 模块 / **97** 定理 | `701be7d27661` | 2 | `12875ab86537` | `IN_SYNC` |
| `SPEC-M4` | `docs/spec/M4_SEMANTICS_TYPES_PROOFS.md` | `Verification/TypeTheory-Numerics-Security` / `Soundness-Honesty` | `7a2c57dd33f1` | 40 模块 / **1086** 定理 | `fcb9cd644057` | 3 | `8f16319de6c2` | `IN_SYNC` |
| `SPEC-M5` | `docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md` | `Toolchain/Systems-UX` / `Zero-Drift-Projection` | `24c6aa21e13c` | 4 模块 / **80** 定理 | `a642b5adc975` | 4 | `de18ed596c77` | `IN_SYNC` |

### 全仓实测动态统计快照（禁止手工填写）

| 实测维度 | 自动统计数值 | 说明 / 诚实边界 |
|---|---|---|
| 层 1 规范文件数 (`docs/spec/*.md`) | **6** | 全部携带冻结 YAML Frontmatter 并受 BLAKE3 锁定 |
| 层 1 架构裁决记录 (`docs/adr/ADR-*.md`) | **7** | 含 `ADR-056..062` 帕累托裁决与 `Rejected` 反例 |
| 层 2 Lean 4 模块数 (`proofs/lean4/*.lean`) | **50** | 合并 `Gift01`..`Gift50` + 核心门禁 |
| 层 2 实测 `theorem`/`lemma` 总数 | **1361** | 非注释代码区实测 `0 sorry / 0 admit / 0 axiom` |
| 宿主机 Lean 4.36.0 工具链实测状态 | **宿主机未安装 `lean` 二进制（诚实上报）** | `静态零 sorry/axiom/unsafe 审计通过；活体 Lean check 于缺工具链宿主诚实跳过` |
| 层 3 Rust 工作区 Crate 数 (`crates/*/Cargo.toml`) | **9** | 全工作区强制 `#![forbid(unsafe_code)]` 与世界轮子复用 |
| 层 3 集成门禁测试套件 (`gate*.rs`) | **54** | 覆盖 E2E、DST、`rustc -O3`、LSP、`docs-sync` |
| ISO/IEC/IEEE 42010 SVG 图谱 (`docs/engineering/`) | **24** | 由 `giftc docs-sync --out` 生成的全套工程视图 |
| Wall-2 `GFC1 v2` RAM 压缩参考收益 | **7500–9375 bps** | 依据 `Gift49` 3方 `u8` / 4方 `u16` 定理与 `rustc -O3` 实测差量 |
| 历史只读归档区 (`docs/archive/`) | **446** 文件 | 含 `Vol0–9`、原 `sec` 正文 (278) 与替代草案 (109) |
