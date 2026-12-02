> **语言**: [English](../../../../concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md) | **简体中文**

# Gift 语言哲学、认识论与选择性控制（`v0.2.0`）

> **Diátaxis 概念阐释** — 整合 Gift 的哲学基础、选择性控制三区制（Zone A / B / C）架构（`ZoneA`/`ZoneB`/`ZoneC-Safe`/`ZoneC-UnsafeFFI` + `PolyZone`）、双调节器可观测性（Dual-Regulator Observability）、双污点格（`CryptoSecret` 与 `PrivacyPhi`）、十行业零新增关键字覆盖，以及[纯意图与表示分离](../../../../architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md)，并与 [Clean Spec v1.0](../../../../../spec/README.md)（`21` 个冻结关键字）和机械化 Lean 4 核心（`Gift16`、`Gift37`、`Gift59`、`Gift60`、`Gift68`）对齐。归档溯源见 [`docs/archive/README.md`](../../../../archive/README.md)。

## 1. 二元本体论：硬边界基底 vs. 边缘帕累托前沿

Gift 的每一条语言与编译器规则都拒绝任意加权打分，转而采用**字典序约束优化**（[`Gift59_ParetoOptimalityFoundations.lean`](../../../../../proofs/lean4/Gift/Core/Gift59_ParetoOptimalityFoundations.lean)，$\operatorname{lex-min}_{L \in \mathcal{U}} (V_1(L), \mathbf{J}_2(L))$）：

| 字典序优先级 | 本体层级 | 决策准则 | 具体实例 |
| :---: | :--- | :--- | :--- |
| **优先级 1** | **硬边界基底（$F = \{L \mid V_1(L) = 0\}$）** | 经静态或形式化检验的不可妥协可行性不变量；任何便利性或基准测试收益都不得以 $V_1 > 0$ 为代价 | 无歧义 LL(1) 21 词语法解析、零关键字重载、`#![forbid(unsafe_code)]`、Wall 1 / Wall 2 独立可信计算基（TCB）气隙隔离、四态 `ZoneTag` 隔离（`ZoneA`、`ZoneB`、`ZoneC-Safe`/`ZoneC-UnsafeFFI`、`PolyZone`）、单调证据下确界（$\sqcap$） |
| **优先级 2** | **边缘帕累托前沿（$F$ 上的 $\mathbf{J}_2(L)$）** | 可行域边界上的多目标工程权衡，通过帕累托非支配性与经验可证伪性裁决 | 先验 LLM 熟悉度税 vs. 永久 $\Omega(N)$ 熵（`Gift59`）、单向自举区域切分（`EB-2`）、端到端纵向交付（`EB-3`） |

### 三项锁定边缘决策（`ADR-073`）

1. **`EB-1`（正交表层语法与训练先验）**：[`Gift59`](../../../../../proofs/lean4/Gift/Core/Gift59_ParetoOptimalityFoundations.lean) 对一次性适应成本有界而语言选择引入持续结构成本时的交叉点进行建模。所有经验宣称必须固定提示词或诊断预算、模型版本、样本集、评分规则与已接受的反例（[编写指南](../guides/AUTHORING_IDIOMATIC_GIFT.md)）。
2. **`EB-2`（单向自举切分）**：[`compiler/`](../../../../../compiler/README.md) 中的自举（Self-Hosting）模块强制单向依赖：**Zone A（`core_domain`）** 纯前端/TCB 检查 <- **Zone B（`app_workflow`）** 类型检查/MemIR/效应 <- **Zone C（`host_runtime`）** 代码生成/运行时/运维。
3. **`EB-3`（端到端纵向交付）**：交付以完整经验证的纵向切片为目标（[`PROJECT_STATUS.md`](../../../../../PROJECT_STATUS.md)、[`OPEN_GAPS.md`](../../../../../OPEN_GAPS.md)），而非未经验证的横向特性堆砌。

## 2. 选择性控制三区制（Zone A / B / C）架构、`PolyZone` 与 Zone C 双子域划分

Gift 将**调用依赖投影**（$Z_A \le_{\text{dep}} Z_B \le_{\text{dep}} Z_{C\text{-Safe}} \le_{\text{dep}} Z_{C\text{-UnsafeFFI}}$）与**四维安全反链** $\mathcal{L}_{\text{Zone}} = (\text{Compute} \times \text{Sovereignty} \times \text{Verification} \times \text{BlastRadius})$ 严格分离。Zone C 更高的计算自由度对应严格更低的能力主权与验证权威：Zone C 是零主权的外围边界，绝非更高特权环。

规范区域划分矩阵位于 [`ARCHITECTURE.md`](../../../../../ARCHITECTURE.md#3-three-zone-selective-control-and-rust-2024-zone-partition) 与 [`RUST_2024_ZONE_PARTITION.md`](../../../../reference/RUST_2024_ZONE_PARTITION.md)；各逻辑区域与子域强制执行不同的隔离保证：

- **Zone A（`core_domain`，`ZoneTag = 0b00`）**：纯全函数决策内核；良基终止、16 KiB 静态栈上限（`E-MEM-STACK-BOUND`）、零堆分配（`never: CowClone`）、`#![forbid(unsafe_code)]`，以及 `--strict` 模式下失效封闭的 `Proven` 证据。
- **Zone B（`app_workflow`，`ZoneTag = 0b01`）**：托管效应编排（`PersistedCPS`、`std.outbox`、`std.tx`、CALM 区域、覆盖 `{Acquire, Release, AcqRel, SeqCst}` 的 `port Atomic`）；显式 `by Eff` 效应行与有限 `within` 预算；`#![forbid(unsafe_code)]`。
- **Zone C-Safe（`host_runtime`，`ZoneTag = 0b10`，`!has_ffi`）**：安全宿主适配器、OS/网络/存储 `port` 实现与 Panic 防火墙；强制 `#![forbid(unsafe_code)]`；所有入站值均包装为 `Untrusted<T>` 离开（`GATE-Z2`）。
- **Zone C-UnsafeFFI（`host_ffi_quarantine`，`ZoneTag = 0b10`，`has_ffi`）**：可选的隔离 FFI/汇编/`PtrInt`/硬件边界；强制 `#![deny(unsafe_code)]` + `#![forbid(unsafe_op_in_unsafe_fn)]` + 逐块 `// SAFETY:` 证明；通过 `RLBox`/`Wasm-Det` 或硬件沙箱隔离。
- **PolyZone（$\alpha_z$，单态化时擦除，`ZoneTag = 0b11` `PreMono`）**：面向纯辅助组合子的参数化区域多态；函数体必须满足 Zone A 全函数性与 `forbid_cow_clone = true`；单态化后残留任何 `PolyZone` 均失效封闭拒绝（`E-ZONE-BOUNDARY`）。

跨区边界使用两套互不相交的注册表：冻结二进制 ABI 接缝 **`ABI-S1`–`ABI-S4`**（`GFPORT1`、`BudgetEntryV1`、`GFC3 EXT_CALL`、`UpqViewV1`）与语义防滑坡门控 **`GATE-Z1`–`GATE-Z5`**（不可信返回值污染破坏、`Untrusted<T>` 污点入口、零主权线性 `Cap`/`Proposal`、二等不可逃逸 `FrozenView<T>`，以及单向 `gift.contract.lock` 棘轮）。

## 3. 统一选择性控制、历史税消除与 `Gift68` 因果主干

划分 A 包含作者拥有的领域意图；划分 B 包含由输入及其边界决定的表示事实；划分 C 显式暴露不可判定与开放世界的选择。[`Gift68`](../../../../../proofs/lean4/Gift/Frontend/Gift68_TargetDerivedSyntaxQuotient.lean) 为其良构目标模型证明了唯一性，而具体编译器路径各自携带对应的实现证据。

| 选择性控制划分 | 历史偶然税（`1957–2025` / `Gift68` 商空间） | 已消除的根因 | Clean Spec v1.0 与 Gift 载体 | 编译器 / 优化推导 | Lean 4 与可判定性锚点 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **(A) 人类领域意图**<br>*（不可约简模型——跨 `10` 个行业冻结 `21` 个关键字）* | 按领域膨胀的关键字、隐式 `==` 强转、`NULL`/`nil` 陷阱 | 缺乏正交基的临时语法补丁 | `17` 全局 + `2` 上下文（`in`/`by`）+ `2` 循环（`break`/`continue`）词表；`Decimal<S>`、SI `unit`、`always`/`keep`/`never`、`within`、`#N` 模式标签、穷尽 `match` | 零重载 LL(1) 解析器（`gift-syntax`）；覆盖金融、共识、嵌入式、物流、密码学与 AI 需 `+0` 新关键字 | [`Gift14`](../../../../../proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean)、[`Gift16`](../../../../../proofs/lean4/Gift/Core/Gift16_ErgonomicsAndLanguagePitfallFixes.lean)、[`Gift37`](../../../../../proofs/lean4/Gift/Core/Gift37_VarianceSubtypingInvariance.lean)、[`Gift56`](../../../../../proofs/lean4/Gift/Frontend/Gift56_Complete44LL1AndShannonProof.lean) |
| **(B1) 零熵语法与推导税**<br>*（$H(x \mid \text{AST}, \partial) = 0$，内部自动推导）* | 显式内部类型标注、turbofish `::<T>`、`;` 终止符、`#define` 宏、样板 trait 实现 | 单遍遗留解析器与缺失 Rank-1 双向推导 | 仅公共模块导出、`port` 与 `GFABI1` 要求显式契约；私有 `_` 辅助函数保持简洁；确定性换行 ASI | 局部双向推导、确定性线协议标识与增量早截断（[意图与表示分离](../../../../architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md)） | [`Gift32`](../../../../../proofs/lean4/Gift/Frontend/Gift32_BidirectionalUnificationMgu.lean)、[`Gift18`](../../../../../proofs/lean4/Gift/Semantics/Gift18_IncrementalSalsaAndCacheSoundness.lean)、[`Gift68`](../../../../../proofs/lean4/Gift/Frontend/Gift68_TargetDerivedSyntaxQuotient.lean) |
| **(B2) 位宽、布局与陷阱擦除税**<br>*（证明后合成机器表示）* | 手工 `u8`/`i32`/`usize`/`isize` 强转、有符号溢出 UB、手工字段填充、伪共享猜测 | 固定寄存器位宽与 C 结构填充泄漏 | 定宽整数（`I8..I128`、`U8..U128`）、`Decimal<S>`、SI `unit`、`always`/`keep` 界限（零 `usize`/`isize`） | 区间推导（`VerifiedRange`）、表示收窄、缓存行布局与 ABI 边界检查（[Rust-0 标准](../architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary) · [线协议与 ABI](../../../../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md)） | [`Gift08`](../../../../../proofs/lean4/Gift/Semantics/Gift08_TotalF64OrderAndDecimalDim.lean)、[`Gift22`](../../../../../proofs/lean4/Gift/Wall2/Gift22_NonlinearPolyConeIntervalCert.lean)、[`Gift65`](../../../../../proofs/lean4/Gift/Integration/Gift65_Rust0SpeedPareto.lean) |
| **(B3) 内存、借用、异步与调度税**<br>*（生命周期、栈帧、函数染色、SIMD）* | 显式 `'a` 生命周期、手工 `&`/`&mut`、`async`/`await` 函数染色、手工栈帧管理、SIMD 提示 | 事后嫁接的局部借用语法与泄漏到表层类型的无栈协程 | 无 `'a` 的可变值语义（**MVS-2A**）、线性 `BufLease<S, N>`、无 `async`/`await` 染色的普通效应行（`by Eff`） | 稀疏反向活跃性分析、五态 Perceus 复用（`gift-mem`）、`PersistedCPS`（`GFCPS1`）、IR 优化 + 寄存器分配（`gift-ir`、`gift-codegen`） | [`Gift03`](../../../../../proofs/lean4/Gift/Core/Gift03_Mvs2aOwnershipPerceus.lean)、[`Gift04`](../../../../../proofs/lean4/Gift/Semantics/Gift04_EffectRowHandlerSoundness.lean)、[`Gift05`](../../../../../proofs/lean4/Gift/Semantics/Gift05_PersistedCpsCrashBisim.lean) |
| **(C) 不可判定与开放世界边界**<br>*（数学或 OS 阻断自动化之处保持显式）* | 静默整数回绕、未受检 FFI / 可空错误、隐藏的部分重试 | 无界 `QF_NIA`、环境 OS 时钟/FFI、CAP 网络分区 | 显式 `decide("reason")` 空洞（降级为 `Trust`）、显式 `port` + `Untrusted<T>` 污点、四态 `Outcome4`（`Ok` \| `Fail` \| `Cancel` \| `Halt`）+ `within` | 失效封闭证据下确界（$\sqcap$）、`Cancel`/`Halt` 零自动重试、Zone C Panic 防火墙、按效应裁剪的外部适配器 | [`Law 1`–`Law 5`, `HB-01..08`](VERIFICATION_AND_PROOF_MATRIX.md)、[`HIR-01..09`](../architecture/RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) |

## 4. 双调节器可观测性（生产硬隐藏 × 训练/审计全可见）

选择性控制将机械管道细节从人类编写的源码语法中隐藏，但若向审计员、SRE 或编译器验证管线隐藏决策，就会制造不可接受的黑盒。Gift 通过**双调节器可观测性**（[`spec/04_DUAL_REGULATOR_CAUSAL_QUADRUPLE_SPEC.md`](../../../../../spec/04_DUAL_REGULATOR_CAUSAL_QUADRUPLE_SPEC.md)）化解这一张力：

1. **生产调节器（硬隐藏）**：面向作者的 `.gift` 源码始终不含生命周期标注、Perceus 引用计数样板、位宽收窄强转、CPS 状态机样板与 CALM 屏障指令。运行时执行不发射未经授权的遥测或携带机密的日志（`Secret<T>: !ObsSafe`、`E-OBS-SECRET-LEAK`）。
2. **审计与训练调节器（全可见）**：每一项编译器隐藏决策——Perceus `ReuseHit` vs. `CowFallback`、`VerifiedRange` 区间界限、结构体打包、冷路径外提、`decide` 消解见证、MARCO MUS 冲突核以及区域跃迁——均携带精确的 `GFTSPAN1` 源码跨度，确定性地投影至 CLI（`giftc inspect --export-causal-quadruple` 输出 `gift.causal_quadruple.v1`）、LSP `inlayHint`、SARIF 2.1.0 与 MCP 2.0。在 `--strict` 模式下，任何非预期退化（如 Zone A 中的 `CowFallback`）都在编译期失效封闭报错。

## 5. 双污点格（`CryptoSecret` vs. `PrivacyPhi`）与十行业零关键字覆盖

企业级与安全关键系统面对两类本质迥异的机密性需求，而传统单比特污点系统往往将其混为一谈：

| 污点类别 | 威胁模型与规范载体 | 编译器与运行时强制执行 | 禁止操作 |
| :--- | :--- | :--- | :--- |
| **`CryptoSecret`**（`Secret<T>`） | 暴露于时序、内存转储或侧信道泄漏风险的密码学密钥、MAC、令牌与凭证 | 专有路由至 `.text.gift_ct` 常量时间后端；仅存于 `SecretArena`（代际 `SecretSlotId`、`ACTIVE_CT_LEASES == 0` 静默排空、防死存储消除清零）；Rank-2 `.expose_scoped`（`!CPS`） | 基于机密值的分支/索引、间接调用（`E-CT-INDIRECT-CALL`）、`GFABI1` 导出（`E-ABI-SECRET-EXPORT`）、持久化/日志记录（`E-SEC-PC-PERSIST`、`E-OBS-SECRET-LEAK`）、自定义 `Debug`/`Eq`/`Hash`/`Codec`（`E-SEC-FORBIDDEN-IMPL`） |
| **`PrivacyPhi`**（PII / PHI / 受监管记录） | 受 GDPR/HIPAA 保留期、目的限定与擦除权约束的个人健康记录、身份属性与金融客户数据 | 按目的限定的能力令牌（`std.auth`）、可观测性接收端的确定性字段脱敏（`std.observe`）、双时态审计谱系（`valid_time` × `transaction_time`），以及擦除时的信封加密粉碎墓碑 | 未经审计的跨租户读取、向外部遥测/分析接收端导出未脱敏原始数据，或破坏性篡改受监管审计日志 |

**十行业零关键字证明（`spec/00` §11，`docs/domains/D01..D10`）**：
四条正交语义轴——（1）离散值不变量与守恒律（`type`、`always`、`keep`、`never`）、（2）量纲齐次性与有界时空（`unit`、`Decimal<S>`、有界 `for`、`within`）、（3）外部能力与双污点隔离（`port`、`ZoneA`/`ZoneB`/`ZoneC-Safe`/`ZoneC-UnsafeFFI`、`Untrusted<T>`、`CryptoSecret`/`PrivacyPhi`），以及（4）四态部分故障格（`Outcome4`）——在冻结的 21 词语法之外以 **`+0` 新全局关键字**与 **`+0` Wall 2 TCB SLOC 膨胀**覆盖全部 10 大工业领域（从 `D01` 金融支付到 `D10` 医疗与受监管基础设施，涵盖供应链/ERP、嵌入式/机器人、云与网络、HPC/GPU、编译器、密码学、分布式存储及 AI 治理）。

## 6. 诚实的残余风险边界

形式化模型与静态检查仅证明实现符合已声明的规范（`code |= spec`），无法绕过数学不可判定性或物理现实。Gift 显式分类每一条不可约简边界（[`VERIFICATION_AND_PROOF_MATRIX.md`](VERIFICATION_AND_PROOF_MATRIX.md)、[`TRUST_BOUNDARY.md`](../../../../../TRUST_BOUNDARY.md)）：

- **停机问题、莱斯定理与 `QF_NIA`（`Law 1`）**：任意循环与无约束非线性整数算术不可判定。Zone A 在确定性 `Op-Count`/`rlimit` 预算下强制结构终止与可判定片段；求解器返回 `Unknown` 时失效封闭拒绝，绝不静默假定为 `True`。
- **CAP、FLP 与两军问题（`Law 5`）**：异步网络分区迫使在线性一致安全性与可用性之间抉择，不可靠网络下若无接收方幂等性则无法实现精确一次投递。Gift 将无需协调的 CALM 单调/托管区域与显式多数派屏障及幂等/可对账发件箱 Saga 严格分离。
- **外部预言机与物理世界漂移（`Law 3`）**：软件不变量无法阻止物理仓库损耗、第三方 API 语义漂移或静默银行冲正。缓解措施依赖 `Untrusted<T>` 入口校验、契约漂移金丝雀、三方 `std.reconcile` Saga 以及 `GFTREC01` 回放。
- **硬件、操作系统与编译器信任根（`Law 4`）**：软件证明无法阻止 DRAM 比特翻转、微架构瞬态执行（Spectre）、物理功耗侧信道或被篡改的芯片/自举工具链。缓解措施依赖气隙隔离的零依赖 Wall 2 验证器、带硬件 DIT 检查（`E-CT-NO-HW-DIT`）的 `.text.gift_ct` 程序计数器隔离、可复现构建以及多样化双重编译（`E-DDC-HASH-MISMATCH`）。
