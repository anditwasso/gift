> **语言**: [English](../../../../../spec/appendices/A_REDTEAM_64_VECTORS_AND_BENCHMARKS.md) | **简体中文**
> *注：本文为英文规范性原件的非规范性简体中文参考译本；如有语义歧义，一律以英文规范性原件为准。*

# 附录 A · 64 向量红队一致性矩阵与零依赖参考原型基准

| 元数据项 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-CLEAN-SPEC-APP-A` |
| **规范版本** | `Gift Core v1.0`（Clean Spec v1.0 SSOT） |
| **同步锚点** | `spec/machine/redteam_64_manifest.json`（64 向量 1:1 机械同步） |
| **边界对齐** | 统一证明层级（`T0`–`T3`）、六层运行时栈（`RL0`–`RL5`）、双正交污点格（`Secret<T>` × `Untrusted<T>`）、冻结接缝（`ABI-S1`–`ABI-S4` & `GATE-Z1`–`GATE-Z5`） |
| **规范用语** | 本文档中的 `MUST`、`MUST NOT`、`REQUIRED`、`SHOULD`、`MAY` 按 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 解释 |

本附录规范性定义 Gift Core v1.0 全部 64 条可机械验收红队对抗向量（`RT-01`–`RT-64`），并与机读清单 `spec/machine/redteam_64_manifest.json` 保持 1:1 逐项一致。所有确定性种子统一遵循：

$$\text{Seed}_k = \text{BLAKE3}(\text{"GIFT:REDTEAM:V1\textbackslash 0"} \parallel \text{u16\_le}(k) \parallel \text{u32\_le}(\text{profile\_epoch}))$$

## 1. 红队边界对齐基线（`T0`–`T3`、六层运行时栈、双污点格与 `ABI-S1`–`ABI-S4`）

1. **统一证明层级（`T0`–`T3`）与五级有界证据格**：所有向量裁决均严格区分 `T0`（线常量字节等价）、`T1`（Lean 4 抽象模型，零 `sorry`/零自定义公理）、`T2`（Wall 2 `GFC3-v1 Raw` + 4 门微核独立工件验真）、`T2.5`（Rust TCB 源码提取精化，未闭合）与 `T3`（端到端后端认证精化，未闭合），并强制遵守五级证据格 `Unproved(0) < Trust(1) < Runtime(2) < Dst(3) < Proven(4)` 与反洗白律。
2. **六层运行时栈（`RL0`–`RL5`）**：红队向量按运行时执行边界覆盖 `RL0`（硬件 ISA、`DIT`/`DOITM` 恒定时间与架构算术）、`RL1`（MVS-2A、Perceus `rc_word`、`BufLease` 与 `SecretArena`）、`RL2`（`UpqVm`/Direct-IR、`GFABI1` 24B `Outcome4` 与零填充不变式）、`RL3`（结构化 Fork-Join、`PersistedCPS` 与 `EpochLens`/`Wasm-Det` 热迁移）、`RL4`（确定性回放 `GFTREC01`、`GSP2` 与并行求解确定性）以及 `RL5`（Zone C `port` 围栏、`SIGTERM` 静默退出与供应链能力衰减）。
3. **双正交污点格（Dual Taint Lattice）**：保密性污点（`Secret<T>`、`pc_secret`、`.expose_scoped` `!CPS`、`Direct CT` 车道）与完整性污点（`Untrusted<T>`、`GATE-Z1`–`GATE-Z2` 入口校验、`PolicyVerified` 脱壳）在类型系统与 IR 标志中严格正交，严禁混同或静默脱壳。
4. **双命名空间接缝约束**：二进制核心扩展接缝固定为 `ABI-S1`（`GFPORT1` 96B）、`ABI-S2`（`BudgetEntryV1` 24B）、`ABI-S3`（`GFC3-v1 Raw EXT_CALL` 槽位 `0..=3`）与 `ABI-S4`（`UpqViewV1` 208B 十段视图）；语义反滑坡隔离门控固定为 `GATE-Z1`–`GATE-Z5`。

## 2. 64 向量红队一致性矩阵（`RT-01`–`RT-64`，8 域 × 8 向量）

### 2.1 D1 · 工作区拓扑、双墙隔离与 `GFC3-v1 Raw` 边界（`RT-01`–`RT-08`）

| 向量 ID | 规范名称 | 预期 Oracle | 期望诊断码 | 边界对齐与验证不变量 | 门禁 |
| :---: | :--- | :---: | :--- | :--- | :---: |
| `RT-01` | `CyclicCrateDep` | `O-FAIL-CLOSED` | `E-MOD-PKG-CYCLE` | `T0`/`T2` · 拦截跨包循环依赖，维持无环工作区 DAG | `S1` |
| `RT-02` | `TcbCoreOutDegree` | `O-FAIL-CLOSED` | `E-TCB-OUT-DEGREE` | `T0`/`T2` · 验证 Wall 2 根核 `gift-tcb-core` 出度恒为 0（零外部依赖） | `S1` |
| `RT-03` | `TcbCoreUnsafe` | `O-FAIL-CLOSED` | `E-TCB-UNSAFE` | `T0`/`T2` · 验证全部 Wall 2 Crate 强制 `#![forbid(unsafe_code)]` | `S1` |
| `RT-04` | `Layer2CrossCoupling` | `O-FAIL-CLOSED` | `E-STAR11-COUPLING` | `T0`/`T2` · 拦截 Wall 1 中层 Crate 横向耦合与越权依赖 Wall 2 | `S1` <!-- lint-ignore: PROF-JARGON --> |
| `RT-05` | `GiftcLinksTcbCore` | `O-FAIL-CLOSED` | `E-TCB-SELF-CERT` | `T2` · 禁止非可信编译器 `giftc` 链接 `gift-tcb-core` 自签 `Proven` | `S1` |
| `RT-06` | `Gfc3BadMagicVersion` | `O-FAIL-CLOSED` | `E-GFC3-BAD-HEADER` | `T2` · 拦截 `GFC3RAW\0` 畸形魔数、版本号或非零保留标志位 | `S1` |
| `RT-07` | `Gfc3OomQuotaBypass` | `O-FAIL-CLOSED` | `E-GFC3-QUOTA` | `T2` · 拦截超 `64 MiB` 载荷或突破 `16 * bytes` 步数配额的 DoS 证书 | `S1` |
| `RT-08` | `Gfc3Sec12VcTamper` | `O-FAIL-CLOSED` | `E-GFC3-VC-MISMATCH` | `T2` · 拦截段 1+2 验证条件篡改与 `GFC3-VC\0` 双重 SHA-256 承诺失配 | `S1` |

### 2.2 D2 · 21 词 `LL(1)`、ASI 状态机与无损格式化（`RT-09`–`RT-16`）

| 向量 ID | 规范名称 | 预期 Oracle | 期望诊断码 | 边界对齐与验证不变量 | 门禁 |
| :---: | :--- | :---: | :--- | :--- | :---: |
| `RT-09` | `DeepNest10K` | `O-PASS` | `NONE` | `RL1` · 10K 深度嵌套输入线性扫描无栈溢出 | `S2` |
| `RT-10` | `InvalidUtf8Bidi` | `O-FAIL-CLOSED` | `E-LEX-BIDI` | 双污点格入口 · 词法层拒绝非法 UTF-8 与双向控制字符（Bidi 走私） | `S2` |
| `RT-11` | `MultilineSumLeadingPipe` | `O-PASS` | `NONE` | 21 词 `LL(1)` · 多行和类型行首 `\|` 续行与 `VS` 抑制一致性 | `S2` |
| `RT-12` | `NestedBraceInParenAsi` | `O-PASS` | `NONE` | 21 词 `LL(1)` · 圆括号内嵌套块 `{}` 的 `DelimStack` ASI 状态转移 | `S2` |
| `RT-13` | `TombstoneUnderscoreAsi` | `O-PASS` | `NONE` | 演化法则 · `#k: _` 墓碑标记与嵌套泛型 `>>` 逻辑切分无冲突 | `S2` |
| `RT-14` | `DoubleUnderscoreReject` | `O-FAIL-CLOSED` | `E-LEX-DOUBLE-UNDERSCORE` | 词法宪法 · 永久拒绝 `__*` 双下划线标识符 | `S2` |
| `RT-15` | `FmtTripleGateIdempotent` | `O-PASS` | `NONE` | 无损格式化 · `giftc fmt` 幂等性、注释保真与 CST 等价三重门禁 | `S2` |
| `RT-16` | `Gftspan1DwarfLineSync` | `O-PASS` | `NONE` | `ABI-S4` · `GFTSPAN1` 8B `DebugSpan` 与 DWARF 行号表精确对齐 | `S2` |

### 2.3 D3 · 类型系统、四级可见性、双污点格与六大边界门禁（`RT-17`–`RT-24`）

| 向量 ID | 规范名称 | 预期 Oracle | 期望诊断码 | 边界对齐与验证不变量 | 门禁 |
| :---: | :--- | :---: | :--- | :--- | :---: |
| `RT-17` | `ZoneAEscapeToZoneBC` | `O-FAIL-CLOSED` | `E-ZONE-BOUNDARY` | `GATE-Z3` · 拦截 Zone A 越权调用/捕获 Zone B/C 效应或 `PostMono` `PolyZone` 残留 | `S2` |
| `RT-18` | `EvidenceLaundering` | `O-FAIL-CLOSED` | `E-VER-LAUNDER` | 五级证据格 · 禁止将 `Unproved`/`Trust`/`Runtime`/`Dst` 洗白为 `Proven` | `S2` |
| `RT-19` | `ExposeScopedCpsYield` | `O-FAIL-CLOSED` | `E-SEC-EXPOSE-CPS` | 双污点格（保密性）· 禁止 `Secret<T>.expose_scoped` 闭包跨 CPS 挂起点 | `S2` |
| `RT-20` | `PcSecretPersist` | `O-FAIL-CLOSED` | `E-SEC-PC-PERSIST` | 双污点格（保密性）· 禁止 `pc_secret = true` 分支执行 `GSP2`/`GFTREC01`/I/O/`CowFallback` | `S2` |
| `RT-21` | `PureFrozenGenericLeak` | `O-FAIL-CLOSED` | `E-MEM-PUREFROZEN-VIOLATION` | 五轴负能力格 · 拦截含内部可变性或 `Secret<T>` 绕过 `PureFrozen` 泛型/动态库边界 | `S2` |
| `RT-22` | `CrossFilePrivateItem` | `O-FAIL-CLOSED` | `E-VIS-PRIVATE-ITEM` | 四级可见性格 · 拦截跨文件访问 `_` 前缀 `private(_)` 项 | `S2` |
| `RT-23` | `WhiteboxGfi2PrivRetest` | `O-PASS` | `NONE` | `GFI2-GUA`/`GFI2_PRIV` · 白盒测试按 `HAS_PRIV_TRAILER` 合法校验私有槽摘要 | `S2` |
| `RT-24` | `FacadeNonExportReject` | `O-FAIL-CLOSED` | `E-VIS-FACADE-NON-EXPORT` | 单源门面 · 拦截 `lib.gift`/`workspace.gift` 中非法非导出语句或重导出 `private(_)` | `S2` |

### 2.4 D4 · MVS-2A、线性展开与 `GFABI1` 布局安全（`RT-25`–`RT-32`）

| 向量 ID | 规范名称 | 预期 Oracle | 期望诊断码 | 边界对齐与验证不变量 | 门禁 |
| :---: | :--- | :---: | :--- | :--- | :---: |
| `RT-25` | `StackBoundExceeded` | `O-FAIL-CLOSED` | `E-MEM-STACK-BOUND` | `RL1`/`T2` · 高水位静态栈成本 $\mathbb{C}_{\max}$ 超限由 `gift-mk-memir` 失败关闭 | `S3` |
| `RT-26` | `ZoneACowCloneDenied` | `O-FAIL-CLOSED` | `E-MEM-PROMOTE-FORBIDDEN` | `RL1` · Zone A 默认 `never: CowClone` 拒绝隐式写时复制退化 | `S3` |
| `RT-27` | `NestedNonLifoFrozenView` | `O-PASS` | `NONE` | `RL1`/`GATE-Z4` · 嵌套与非 LIFO `FrozenView<T>` `scoped_freeze_cnt` 精确计数 | `S3` |
| `RT-28` | `ZstLinearAcrossGfabi1` | `O-FAIL-CLOSED` | `E-ABI-LINEAR-ZST-FORBIDDEN` | `RL2`/`ABI-S1` · 永久禁止裸 `ZstLinear` 跨越 `GFABI1` 边界（防按字节伪造线性令牌） | `S3` |
| `RT-29` | `PlaceTriePartialMoveShell` | `O-PASS` | `NONE` | `RL1` · Place Trie 部分移动与 `perceus_free_shell` 外壳精确回收 | `S3` |
| `RT-30` | `RcWord32BitSatGuard` | `O-PASS` | `NONE` | `RL1` · 三态 `rc_word` 32-bit 溢出饱和保护与永生降级 | `S3` |
| `RT-31` | `LinearSplitStateStrict` | `O-FAIL-CLOSED` | `E-MEM-LINEAR-SPLIT-STATE` | `RL1` · 拦截线性资源（$q=1$）在分支汇合点处于未消费/已消费分裂态 | `S3` |
| `RT-32` | `BorrowMoveWhileActive` | `O-FAIL-CLOSED` | `E-MEM-MOVE-WHILE-BORROWED` | `RL1` · Brandner 64-Loan NLL 拦截活跃借用期间的非法移动 | `S3` |

### 2.5 D5 · 完成型 I/O、多核结构化并发与无损热升级（`RT-33`–`RT-40`）

| 向量 ID | 规范名称 | 预期 Oracle | 期望诊断码 | 边界对齐与验证不变量 | 门禁 |
| :---: | :--- | :---: | :--- | :--- | :---: |
| `RT-33` | `BufLease1000EarlyCancel` | `O-PASS` | `NONE` | `RL1`/`RL3` · 线性 `BufLease<S, N>` 1,000 次早取消经 `OrphanDmaTable` 零 UAF/零泄漏回收 | `S3` |
| `RT-34` | `IoFlightInTierLStrict` | `O-FAIL-CLOSED` | `E-MEM-DMA-TIER-VIOLATION` | `RL1`/`RL3` · 禁止在 `Tier L-Strict` 帧中滞留未完结 `IoFlight` DMA 租约 | `S3` |
| `RT-35` | `ForkJoinMixedOutcome4` | `O-PASS` | `NONE` | `RL2`/`RL3` · Fork-Join 混合 `Outcome4` 按半格 `OK ⊑ FAIL ⊑ CANCEL ⊑ HALT` 确定性归并 | `S3` |
| `RT-36` | `ForkJoinUninterruptibleFfi` | `O-FAIL-CLOSED` | `E-MEM-FORK-UNINTERRUPTIBLE-FFI` | `RL3`/`RL5` · 拦截不可取消阻塞 FFI 进入结构化 Fork-Join 作用域 | `S3` |
| `RT-37` | `ZoneARawAtomicReject` | `O-FAIL-CLOSED` | `E-MEM-ATOMIC-ZONE` | `RL3` · 禁止 Zone A 使用裸原子操作，强制 Disjoint Fork-Join 与固定二叉树归约 | `S3` |
| `RT-38` | `IdempotencyKeyCodeEpoch` | `O-FAIL-CLOSED` | `E-UPG-IDEMPOTENCY-EPOCH` | `RL3`/`RL4` · 禁止 `IdempotencyKey` 混入 `code_epoch`，防止热升级后重复扣款 | `S3` |
| `RT-39` | `SigtermSecretArenaQuiesce` | `O-PASS` | `NONE` | `RL1`/`RL5` · `SIGTERM` 退出路径 `SecretArena` 先不可消除零化后执行 `_exit(0)` | `S3` |
| `RT-40` | `WasmDetV1ColdDrain` | `O-PASS` | `NONE` | `RL3`/`RL5` · `EpochLens` 活体升级与旧纪元 `Wasm-Det` 按需冷加载排空 | `S3` |

### 2.6 D6 · 求解器、双见证反空真与 Wall 2 独立验真（`RT-41`–`RT-48`）

| 向量 ID | 规范名称 | 预期 Oracle | 期望诊断码 | 边界对齐与验证不变量 | 门禁 |
| :---: | :--- | :---: | :--- | :--- | :---: |
| `RT-41` | `VacuousPremiseAntiTaut` | `O-FAIL-CLOSED` | `E-GFC3-MISSING-ANTI-TAUT` | `T2` · 拦截空真前提或恒真目标，强制 `w_sat` + `w_viol` 卫生双见证反空真 | `S3` |
| `RT-42` | `WallClockTimeoutBanned` | `O-FAIL-CLOSED` | `E-VER-WALLCLOCK-BANNED` | `T2`/`RL4` · 严禁 Wall 1/Wall 2 使用墙钟超时，强制确定性 `Op-Count`/`rlimit` | `S3` |
| `RT-43` | `Wall2NegativeFarkasTamper` | `O-FAIL-CLOSED` | `E-GFC3-FARKAS-SIGN` | `T2` · Wall 2 Gate 1 拦截 `FARKAS_I256` 负乘数篡改 | `S3` |
| `RT-44` | `ResCons0b111Overlap` | `O-FAIL-CLOSED` | `E-GFC3-RES-CONS` | `T2` · Wall 2 Gate 1 拦截 `0b111 RES_CONS` 重叠/非法位图与守恒破坏 | `S3` |
| `RT-45` | `ExtCallUnauthorizedMask` | `O-FAIL-CLOSED` | `E-MUX-EXT-MASK` | `T2`/`ABI-S3` · `gift-verdict-mux` 拦截 `EXT_CALL` 未授权或超界槽位（v1.0 限 `0..=3`） | `S3` |
| `RT-46` | `PrefixVarintOverlong` | `O-FAIL-CLOSED` | `E-GFC3-OVERLONG-VARINT` | `T2` · `PrefixVarint-4` 拒绝低 4 位全零及非最短 Overlong 编码 | `S3` |
| `RT-47` | `DecideHoleStrictReject` | `O-FAIL-CLOSED` | `E-DECIDE-AMBIGUOUS` | `T2` · `--strict` 与生产构建对歧义或未消解 `decide` 洞失败关闭 | `S3` |
| `RT-48` | `ParallelSolverBitDet` | `O-DIFF` | `NONE` | `RL4` · 并行求解与 BSP E-Graph 跨线程调度产出逐比特一致证书 | `S3` |

### 2.7 D7 · 零 `rustc` 六后端、确定性算术与常量时间门禁（`RT-49`–`RT-56`）

| 向量 ID | 规范名称 | 预期 Oracle | 期望诊断码 | 边界对齐与验证不变量 | 门禁 |
| :---: | :--- | :---: | :--- | :--- | :---: |
| `RT-49` | `CoreMathSubnormalNan` | `O-DIFF` | `NONE` | `RL0`/`RL2` · 6 后端 `CORE-MATH` $\le 0.5\text{ ULP}$、次正规数与 Canonical qNaN 全等 | `S4` |
| `RT-50` | `ArithFault0x0010To0x0015` | `O-DIFF` | `NONE` | `RL0`/`RL2` · `ArithFault 0x0010..0x0015` 跨后端统一映射 `Outcome4::HALT` | `S4` |
| `RT-51` | `Shift128K0K64K128` | `O-DIFF` | `NONE` | `RL0`/`RL2` · 128-bit 移位边界（`k = 0, 64, 128`）全架构确定性对齐 | `S4` |
| `RT-52` | `Outcome4ZeroPad24B` | `O-DIFF` | `NONE` | `RL2`/`ABI-S1` · 24B `Outcome4` 与 `GFABI1` 1B `ZstImmortal` `0x00` 哨兵双向零填充 | `S4` |
| `RT-53` | `DetRngChaCha12Vectors` | `O-DIFF` | `NONE` | `RL4` · 确定性 `ChaCha12` 伪随机流跨平台向量逐比特一致 | `S4` |
| `RT-54` | `CtIndirectCallReject` | `O-FAIL-CLOSED` | `E-CT-INDIRECT-CALL` | `RL0`/双污点格 · `Wall 2C v2`（`gift-mk-crypto-ct`）拦截 `.text.gift_ct` 内秘密相关间接调用 | `S4` |
| `RT-55` | `StripDebugTextByteEq` | `O-PASS` | `NONE` | `RL2` · 剥离调试段前后 `.text` 机器码逐字节全等 | `S4` |
| `RT-56` | `WheelGlueUnder3000Loc` | `O-PASS` | `NONE` | 工程预算 · 基础设施商业轮子胶水层严格 `< 3,000 LOC` | `S4` |

### 2.8 D8 · 六路 DDC、供应链零执行沙盒与合规门禁（`RT-57`–`RT-64`）

| 向量 ID | 规范名称 | 预期 Oracle | 期望诊断码 | 边界对齐与验证不变量 | 门禁 |
| :---: | :--- | :---: | :--- | :--- | :---: |
| `RT-57` | `SixWayDdc1BitTamper` | `O-FAIL-CLOSED` | `E-DDC-HASH-MISMATCH` | `T2`/`RL5` · 6 路跨架构多元双编译（DDC）精确拦截 1-bit 产物差异 | `S5` |
| `RT-58` | `PkgDiamondCapClosure` | `O-FAIL-CLOSED` | `E-PKG-CAP-EXCEEDED` | `RL5`/`ABI-S2` · `GFCAS2-Pkg` 四元 `BLAKE3` 与菱形依赖调用边能力单调衰减 | `S5` |
| `RT-59` | `PkgZeroExecEffectTamper` | `O-FAIL-CLOSED` | `E-PKG-EFFECT-MISMATCH` | `RL5` · 零执行构建（无 `build.rs`）拦截未声明 `EffectManifest` 篡改 | `S5` |
| `RT-60` | `PkgWasmDetSchemaBuild` | `O-PASS` | `NONE` | `RL5` · 纯确定性 `Wasm-Det` 模式代码生成与离线锁定构建 | `S5` |
| `RT-61` | `GiftVerifierStepMemoryQuota` | `O-FAIL-CLOSED` | `E-GFC3-QUOTA` | `T2` · `gift-verifier` 步数/内存硬配额与参考硬件 `< 1.0 s` 验真 SLO | `S5` |
| `RT-62` | `Lean4ZeroSorryAxiomCheck` | `O-PASS` | `NONE` | `T1` · Lean 4 证明库 `lake exe axiom-check` 验证 `0 sorry` 与零自定义公理 | `S5` |
| `RT-63` | `SpdxWhitelistUnicode3` | `O-PASS` | `NONE` | 合规 · SPDX 商用白名单校验（含 `MIT`/`Apache-2.0`/`BSD`/`MPL-2.0`/`Unicode-3.0`） | `S5` |
| `RT-64` | `GplTransitiveDepReject` | `O-FAIL-CLOSED` | `E-LIC-FORBIDDEN` | 合规 · 默认拒绝传递性 `GPL`/`AGPL`/`SSPL`/`BSL` 依赖 | `S5` |

## 3. 零依赖 Rust 2024 参考原型实测基准（非规范性参考）

> **诚实标注**：以下数据为独立零依赖 Rust 2024 原型在开发机（Xeon 8481C / Linux x86_64）上的微基准实测结果，仅用于验证算法复杂度下界与物理内存布局可行性，**不替代** `09` §6 的 100K+/1M LOC 真实语料 P2 实测标定，亦不宣称 `T2.5`/`T3` 认证闭合。

| 子系统原型 | 规模与通过率 | 核心实测指标 |
| :--- | :--- | :--- |
| **`GPQ-SSA` + `0b111 RES_CONS`** | 2,363 LOC · 9/9 PASS | 3-XOR 置换验真 $k=50,000$（149,997 XORs）`25.37 ms`（`169.1 ns/op`）；5 类篡改全部合成 64-bit 反例 |
| **`CausalFrame` + `GFVM1 ≅ Native`** | 2,915 LOC · 7/7 PASS | 1,000 次 `PCT-d` 交错共 34,895 步，`GFVM1` 与 `Native` 100% 逐比特一致；`EpochLens` 活体升级通过 |
| **前端/中端病态对抗内核** | 4/4 PASS | Tarjan UF-DAG vs Robinson `35,440.4×`；Semi-NCA+Euler vs CHK `26.2×`（查询 `1,606.6×`）；Brandner NLL vs HashSet `68.6×–220.0×`；Oppen `flat_width` `fmt` `1,399.4×` |
| **硬化求解器 + `wall2a-gfc3`** | 666 SLOC · 10/10 PASS | Hub-Projection Octagon `89.9×`（填充边 `-100%`）；QuickXplain 查询 `-7.21×`；`wall2a-gfc3` 在 `11.77 MB` DoS 第 128 步精确拦截 |
| **深度融合引擎 + Wall 2B/2C** | 26/26 PASS | `WeightedEGraph` 50K 节点 GVN `87.69 ms`；Single-Spine 5 遍融合 `2.34×` 加速；715B 证书导出 `18 µs` / 验真 `14 µs`（9/9 重签篡改全拦） |
| **`Wasm-Det` / Evidence / `GFCBOR1-SKIP`** | 200+ 测试全过 | 44 节点直出 279B `.wasm` `0.300 µs`（509/509 向量一致）；单态化 Evidence Passing `12.66 ns`（`1.00×` 直调）；`Hybrid-SemiNCA-BLT` 对抗图 `17.71×`；`GFCBOR1-SKIP` `248.4×` |
| **RV64IMAC 直接机器码发射** | 4,005 LOC · 5/5 PASS | 573 向量 / 39,815 RV64IMAC 指令 100% bit-exact，`64.08 M insts/s`，5/5 篡改拦截 |
| **硬件下界底座（BLAKE3/SWAR/Varint）** | 1,606 LOC · 5/5 PASS | BLAKE3 `570.59 ns` vs SHA-256 `3,693.85 ns`（`6.47×`）；Eytzinger-16 较 `BTreeMap` `2.61×–2.70×`；SWAR `1,325.85 MB/s`（`1.62×`）；`PrefixVarint-4` `3.94 ns/el`（`1.67×`, `1.11× H_0`） |
| **端到端编译 + 验真 + Wasm 执行** | 5,174 LOC · 9/9 PASS | 零 mock 端到端均值 `45.67 µs`；Perceus 复用堆锁定 `32 B`（`cow=0`） |
| **完成型 I/O `BufLease` + `VeriISLE`** | 1,693 LOC · 4/4 PASS | 1,000 次早取消 `io_uring` `BufLease`（`UAF=0, Leaks=0, Pin=0`）`858 µs`；`VeriISLE` BV 检验 6/6 证毕 + 2/2 缺陷拦截（`2 µs`/`8 µs`） |
| **线性早退/部分移动 + `Wall 2C v2` CT** | 2,506 LOC · 14/14 PASS | 线性早退/部分移动 8/8 + `Wall 2C v2` RV64IMAC 侧信道拦截 6/6 |
| **16B `UpqNode` 位预算与 `LL(1)` 检查** | 7/7 + 0 冲突 PASS | 16B `UpqNode` 静态断言全过；21 词文法 0 `FIRST/FIRST` 冲突 |

## 4. `GIFT-BENCH-100` 外围评测基准定位

`GIFT-BENCH-100`（10 层 × 10 题）与 5 大日常业务核（REST/CRUD 订单、超时重试状态机、流式清洗管道、二进制协议解析器、并发工作池）归属 100% 零侵入外围评测套件，用于 `09` §6 的 `P2-4` 真实 MDL 摩擦标定，不进入 Core 语言或运行时依赖树。
