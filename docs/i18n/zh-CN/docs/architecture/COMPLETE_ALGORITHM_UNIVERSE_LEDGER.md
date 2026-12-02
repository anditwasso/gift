> **语言**: [English](../../../../architecture/COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md) | **简体中文**

# Gift 算法与实现总账（Algorithm & Implementation Catalog）

本精选总账保留架构文档与 Lean 4 引用所锚定的全部算法编号。每条记录可对应一项算法、一项库能力或一个驱动入口，其集成状态与证据等级以归属源码为准。[编译器路径](README.md) · [代数视图](UNIFIED_MINIMAL_COMPILER_ALGEBRA.md) · [十大行业域总图](../domains/README.md) · [安全与 6 层运行时参考](../reference/SECURITY_AND_THREAT_MODEL.md)
**范围**：覆盖 Domain 1–7 全部已实现算法的规范主账（`#001–#095`）。
独立核验与统一 `T0`–`T3` 证据层级定义见[信任边界](../../TRUST_BOUNDARY.md)，当前 4 层依赖档位归属[工具链参考](../reference/TOOLCHAIN.md)。

## Domain 1：前端、词法、解析与格式化（`gift-syntax` —— 叶外壳 A）

覆盖冻结的 21 词（`17 全局 + 2 上下文 + 2 循环域`）表层语言、无损 CST 构造、规范格式化、静态卫生检查、文档提取、v0-to-v1 迁移以及 GPQ-SSA 降级。

| # | 算法 | Crate / 模块 | 复杂度 | 确定性与健全性守卫 |
| :---: | :--- | :--- | :--- | :--- |
| **001** | **21 词 32 槽完美哈希函数（PHF）**（`kw_phf_lookup`） | `gift-syntax::token` | 最坏 $O(1)$（单次查表 + 精确字节切片校验） | 冻结 21 词词表上的零冲突 32 槽静态表；严格 ASCII 标识符校验器拒绝 `__*`（`E-LEX-DOUBLE-UNDERSCORE`）及非 ASCII 标识符。 |
| **002** | **单趟 SWAR 加速无损词法分析器**（`lex`） | `gift-syntax::lexer` | $O(N)$ 字节（8 字节 `u64::from_ne_bytes` 字扫描） | `#![forbid(unsafe_code)]`；将所有空白与注释无损保留为紧凑 12 字节 `Token` 记录中的 Trivia；确定性错误恢复且零回溯。 |
| **003** | **`DelimStack` 换行感知 ASI Mealy 状态机**（`AsiMachine`、`DelimStack`） | `gift-syntax::asi` | $O(N)$ 词元，$O(D)$ 栈深度 | 有界定界符栈（`Paren`、`Bracket`、`Brace`）；在 `()` / `[]` 内及确定性续行词元处抑制虚拟 `;`，无前瞻黑魔法消除文法歧义。 |
| **004** | **18 级 Pratt 表达式 + `BreakNoBlock` LL(1) 解析器**（`parse`、`parse_tokens`） | `gift-syntax::parser` | $O(N)$ 词元，有界递归深度 | 确定性 LL(1) 语句/声明分发，配合 `BreakNoBlock` 模式消除控制流头部 `{ ... }` 块歧义；18 级优先级表配显式 `Assoc` 规则与结构化错误同步。 |
| **005** | **无损事件流 CST 与双汇重放**（`CstSink`、`UpqSink`、`replay_events`） | `gift-syntax::cst` | $O(N)$ 事件 | 单一扁平 `ParseEvent` 流可无损重放为不可变 `CstNode` 树（`CstSink`）或直接流入 IR 汇（`UpqSink`）；字节区间精确拼接恒等于原始 UTF-8 输入。 |
| **006** | **Wadler-Lindig `WillBreak` 规范格式化器与三重门禁校验器**（`format_source`、`verify_triple_gate`） | `gift-syntax::fmt` | $O(N)$ 文档节点 | `WillBreak` 传播防止行注释被吞没；机械三重门禁强制验证（1）CST 结构等价、（2）幂等性（`fmt(fmt(s)) == fmt(s)`）、（3）零注释丢失。 |
| **007** | **保留语义形参名与无标签线标签综合的 CST-to-UPQ 降级**（`lower_source_file`） | `gift-syntax::lower` | $O(N)$ CST 节点 | 在 `IrFnSig::param_names` 中保留原始形参标识符以供惯用 Rust-0/SDK 发射；将无标签结构体/枚举线标签综合委托给 `gift-ir::repr_synth`（域隔离确定性哈希）。 |
| **008** | **静态卫生检查器与 OASIS SARIF 2.1.0 发射器**（`LintEngine::check`、`findings_to_sarif`） | `gift-syntax::lint` | $O(N)$ CST 节点 | 检测局部遮蔽、未使用绑定与风格违规并追踪经文档化的抑制项；零外部序列化器发射确定性排序的 SARIF 2.1.0 JSON。 |
| **009** | **5 模式 Doctest 与 Markdown 文档提取器**（`extract_docs`、`generate_markdown_doc`） | `gift-syntax::doc` | $O(N)$ 词元 | 严格区分 `///` / `//!` 文档注释与 `////+` 普通注释；确定性 5 模式 Doctest 信息串解析（`run`、`no_run`、`compile_fail`、`ignore`、`text`）。 |
| **010** | **确定性 `migrate-v1` 历史源码重写器**（`migrate_v0_to_v1_with_options`） | `gift-syntax::migrate` | $O(N)$ 字节 | 词法感知重写，自动跳过字符串字面量与 `//` 注释；按排序无重叠 `MigrationEdit` 应用，保证逐字节可复现迁移。 |

## Domain 2：类型、内存、效应与验证系统（`gift-typeck`、`gift-mem`、`gift-effect`、`gift-verify`、`gift-tcb-core`、12 `tcb/gift-mk-*`、`tcb/gift-verdict-mux`）

覆盖零证明税主类型推断、能力/可见性/三区格、量纲算术、借用与所有权安全、结构化并发、CALM RTT 综合、SMT/AARA/八边形验证以及零依赖 Wall-2 TCB 微内核套件。

### 2A. 类型系统、能力格与模块图（`gift-typeck`）

| # | 算法 | Crate / 模块 | 复杂度 | 确定性与健全性守卫 |
| :---: | :--- | :--- | :--- | :--- |
| **011** | **`Jpi5Solver` 与零证明税主类型推断（`λ_GUA` #5 LIVE）**（`Jpi5Solver`、`Multiplicity::{Zero, One, Omega}`、`PrincipalJudgment`、`infer_zero_tax_principal`） | `gift-typeck::jpi5` | 近线性 $O(N \cdot \alpha(N))$ 合一 + 有界精化/AARA 耦合 | 由 `gift-ir::unified_kernel::UnionFind` 支撑；统一 Hindley-Milner 类型、`{0, 1, ω}` 资源重数、紧致八边形/Liquid 精化与 AARA 代价约束，内置出现检查、结构深度上限、秘密污点传播（`contains_secret`）与确定性 `BTreeMap` 替换顺序。 |
| **012** | **5 轴负向能力布尔格（$\mathbb{B}^5$）**（`CapLattice`、`CapMask`） | `gift-typeck::lattice` | $O(1)$ 位运算格操作；聚合体推导 $O(F)$ | 跨结构体、枚举与函数强制 `(Copy, Send, Codec, Persisted, PureFrozen)` 闭包；通过 `check_secret_bound` 阻断 `Secret<T>` 经 `Codec`/`Persisted`/`Copy` 约束泄漏。 |
| **013** | **精确 `Decimal<S<=18>` 与 SI 7 维 `unit` 代数**（`Decimal`、`Dimension`、`UnitExpr`） | `gift-typeck::decimal_unit` | $O(1)$ `i128` 定标算术与 7 元组指数算术 | 零 IEEE-754 浮点使用；显式 `RoundingMode`、带检溢出与标度上限（`S <= 18`），编译期拒绝名义货币与 SI 量纲不匹配。 |
| **014** | **Maranget 模式匹配穷举性与有用性矩阵**（`check_match_exhaustiveness`） | `gift-typeck::exhaustiveness` | 典型 $O(R \cdot C)$（`ConstructorSet` 矩阵特化） | 实现 Luc Maranget JFP 2007 有用性算法，覆盖通配符、布尔、整数区间、元组与 ADT；生成最小具体缺失模式见证与死分支警告。 |
| **015** | **零关键字可见性格与单一 SSOT 门面校验器**（`VisibilityTable`、`ExportManifest`） | `gift-typeck::visibility` | $O(D)$ 声明 | 基于标识符命名规则（`_` 文件私有）派生四级 `Priv < Pkg < Workspace < Pub` 格；拒绝公有签名中泄漏私有类型（`check_signature_leak`）并通过 SHA-256 摘要防门面导出漂移。 |
| **016** | **无环 `ModuleGraph`（Tarjan SCC / 拓扑排序）与 `IncrementalDb`**（`ModuleGraph`、`IncrementalDb`） | `gift-typeck::module_graph` | $O(V + E)$ | 确定性字典序 Tarjan SCC 环路检测（`E-MOD-CYCLE`）与 Kahn/DFS 拓扑排序；三层 `GFI2-GUA` / `GFI2-PRIV` / `GFI2-SRC` 摘要比对实现精确早截断失效。 |
| **017** | **GPQ-SSA 模块类型检查驱动**（`check_upq_module`） | `gift-typeck::driver` | $O(|N| + |T|)$ | 在 Layer 2 Pass 运行前，依据三区隔离规则（`ZoneA <= ZoneB <= ZoneC`）校验全部 `IrTypeInfo`、`IrFnSig` 与 `UpqFunctionArena` 操作码。 |

### 2B. 内存、所有权与零堆集合（`gift-mem`）

| # | 算法 | Crate / 模块 | 复杂度 | 确定性与健全性守卫 |
| :---: | :--- | :--- | :--- | :--- |
| **018** | **分层 `PlaceTrie` 部分移动与 LIFO 析构计划综合器**（`PlaceTrie`、`drop_plan`） | `gift-mem::place_trie`、`gift-mem::lib` | $O(P \cdot d)$（$d$ = 投影深度） | 跨字段/索引/下转型/解引用投影精确追踪确切初始化状态（`InitState`），保守汇合 CFG 分支，综合确定性逆声明序 LIFO 析构计划。 |
| **019** | **Brandner 64-借用位集非词法生命周期（NLL）检查器**（`BorrowCfg`、`LoanSet`） | `gift-mem::nll`、`gift-mem::driver` | $O(|B| \cdot |S|)$ 位集数据流（每 64 借用字 $O(1)$） | `PlaceTrie` 路径上的不动点反向活跃性与前向借用传播；`places_conflict` 强制 XOR 可变性（`&mut` 独占）并在精确末次使用点终止借用。 |
| **020** | **3 态 Perceus RC / Drop-Reuse 与嵌套 `FrozenView` 模型**（`PerceusObject`、`FrozenViewToken`、`ReuseToken`） | `gift-mem::perceus` | 每次状态跃迁 $O(1)$ | 建模 `Unique` / `Shared(u32)` / `Frozen { active_views }` 状态；仅在 `Unique` 且零活跃 `FrozenView` 守卫时允许原地复用（`drop_reuse`），杜绝嵌套作用域冻结下的别名 UB。 |
| **021** | **Zone A 固定容量零堆集合**（`BoundedVec`、`BoundedMap`、`BoundedSet`） | `gift-mem::bounded` | 压入/弹出 $O(1)$；有界查找 $O(\log N)$ 或 $O(N)$ | 静态有界栈/内联存储（`N`）；溢出时确定性返回 `Err(CapacityError)`，绝不 Panic 或调用堆分配器。 |

### 2C. 效应、完成式 I/O 与恢复代数（`gift-effect`）

| # | 算法 | Crate / 模块 | 复杂度 | 确定性与健全性守卫 |
| :---: | :--- | :--- | :--- | :--- |
| **022** | **行多态代数效应检查器与 CPS 边界门禁**（`EffectRow`、`discharge_handler`、`subeffect_check`、`check_upq_function_effects`） | `gift-effect::row_effects`、`gift-effect::driver` | 每次行操作 $O(|E| \log |E|)$（`BTreeSet` 支撑） | 强制协变子效应、处理器消解（`with A + B`），并拒绝非 CPS 帧内的挂起型 CPS 效应（`E-EFF-CPS-IN-NONCPS`）。 |
| **023** | **零 `Pin` 线性完成式 I/O（`BufLease`、`OrphanDmaTable`）与 `DisjointPartition`**（`BufLease`、`OrphanDmaTable`） | `gift-effect::buf_lease` | 租约跃迁 $O(1)$；区间不相交检查 $O(K \log K)$ | 跨异步 SQE/CQE 提交无 `Pin` 强制 DMA 缓冲线性所有权；取消或回滚时的在途孤儿缓冲暂存于 `OrphanDmaTable` 直至内核 CQE 完成，杜绝 DMA 释放后使用。 |
| **024** | **`Outcome4<T, E>` 四态结构化并发与 LIFO 线性回滚（Linear Unwind）**（`Outcome4`、`merge_all_outcomes`、`SuppressedCleanupRing`） | `gift-effect::outcome4`、`gift-effect::lib` | 格汇合 $O(1)$；LIFO 清理回滚 $O(R)$ | 规范四态退出（`Ok` / `Fail` / `Cancel` / `Halt`）配确定性严重度全序；严格 LIFO 回滚 `Box1` 线性义务并由有界 `SuppressedCleanupRing` 记录（零丢弃清理错误）。 |
| **025** | **恢复代数 `R1–R8` 静态校验器与 6×6 嵌套矩阵**（`validate_retry`、`validate_compensate`、`validate_timeout`、`validate_nesting`） | `gift-effect::recovery` | 每个组合子节点 $O(1)$ 格查找 | 5 级 `IdempotencyKind` 格静态拒绝非幂等重试、非法嵌套的 `retry`/`timeout`/`compensate`/`circuit_breaker`/`bulkhead`/`hedge` 组合及违反 `R1–R8` 定律的用法。 |
| **026** | **持久 CPS 帧编解码、栅栏令牌 CAS 与 CALM 3 级自动 RTT 下界综合（`λ_GUA` #4 LIVE）**（`PersistedFrame`、`FenceTokenAuthority`、`IdempotencyKey`、`CalmRttTier`、`classify_effect_label_tier`、`synthesize_calm_rtt_tier`） | `gift-effect::persisted_cps` | 帧字节 $O(|F|)$；操作分级 $O(|O|)$ | 单调 `FenceTokenAuthority::commit_cas` 杜绝僵尸工作节点脑裂写入；`synthesize_calm_rtt_tier` 将分布式操作归类至最优 RTT 层级（`0 RTT` 单调 / `0 RTT` Escrow 有界 / `>= 1 RTT` 协调屏障）并校验热升级 `GSP2` 快照兼容性。 |

### 2D. 形式化验证、SMT 与证明证书（`gift-verify`、`gift-tcb-core`）

| # | 算法 | Crate / 模块 | 复杂度 | 确定性与健全性守卫 |
| :---: | :--- | :--- | :--- | :--- |
| **027** | **Nelson-Oppen 理论组合器（EUF + QF_IDL + Fourier-Motzkin LIA）与定次 $d$ AARA 二项式基 LP 代价语义（`λ_GUA` #3 LIVE）**（`BuiltinDecisionEngine`、`NelsonOppenCombiner`、`AaraBinomialPotential`、`AaraCostConstraint`、`verify_aara_binomial_cost_bound`） | `gift-verify::smtlib`、`gift-verify::congruence_euf_arith` | QF_IDL Bellman-Ford $O(V \cdot E)$；EUF $O(N \log N)$（`unified_kernel::UnionFind`）；$d$ 次多项式 AARA LP 检查 | 零外部依赖；严格 `VerifyBudget`（仅计 `op_count`，永不用挂钟）；以二项式基势能证书（`AaraCostCertificate`）验证多项式资源/燃料代价语义并与凸 Nelson-Oppen 等式传播协同；预算耗尽或遇 `QF_NIA` 失败关闭返回 `Unknown`。 |
| **028** | **MARCO MUS / MSS 枚举器与 QuickXplain 核收缩器**（`MarcoEnumerator::enumerate`、`quickxplain`） | `gift-verify::marco_mus` | 每次 MUS 收缩 $O(K \log(N/K))$（QuickXplain） | 跨映射 SAT 搜索、种子扩张与核收缩保持确定性 `ConstraintId(u32)` 排序；产出精确极小不可满足子集以生成可操作证明失败诊断。 |
| **029** | **多引擎 SMT `SolverPortfolio` 与 Alethe 证明桥**（`SolverPortfolio::verify_validity`、`prove_unsat`） | `gift-verify::portfolio` | 受确定性 `rlimit` / `op_count` 预算约束 | 编排内置 Tier 1 引擎与可选外部 `cvc5`/`z3` + `carcara` Alethe 核验器；未经证明重放或独立 Wall-2 `GFC3-v1 Raw` 核验绝不信任外部 `UNSAT`。 |
| **030** | **`VerifiedRange` `i128` + 按需局部 CEGAR 紧致八边形（`±x ± y <= c`）域提升（`λ_GUA` #2 LIVE）**（`derive_verified_ranges`、`OctagonZone`、`lift_cegar_octagon_refinement`、`verify_range_bundle_soundness`） | `gift-verify::range_cert` | 区间 $O(|N| \cdot W)$；证明失败时触发燃料封顶 `DEFAULT_OCTAGON_FUEL` DBM 闭包 | `derive_verified_ranges` 采用有界区间与八边形分析；`verify_range_bundle_soundness` 为独立 Wall-1 重放操作，摘要标识区间元数据。见[当前 Rust-0 证据边界](RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary)。 |
| **031** | **`GFC3-v1 Raw` 二进制证明发射器与模块化假设-保证组合器**（`Gfc3Emitter`、`ContractBundle`、`emit_verified_rup_certificate`、`emit_verified_farkas_certificate`） | `gift-verify::gfc3_emit`、`gift-verify::e2e_bridge` | $O(|T| + |C| + |P|)$（DAG 项 + 子句 + 证明步） | 发射精确三段式（`TermDag`、`InputClauses`、`ProofSteps`）二进制证书，采用 `PrefixVarint4` 帧封装与 `i256` Farkas 权重，由 `gift-tcb-core` 逐字节核验（`T2`）。 |
| **032** | **Wall-2 零依赖 `GFC3-v1 Raw` 核验器、`I256` 精确算术与 FIPS 180-4 SHA-256（`T2`）**（`verify_gfc3`、`verify_gfc3_with_ext`、`I256`、`Sha256`） | `gift-tcb-core::gfc3`、`gift-tcb-core::i256`、`gift-tcb-core::sha256` | $O(|P|)$ 线性证明步重放；$O(1)$ 256 位有符号运算 | 使用 SHA-256 与精确 `I256` 算术核验受支持的证明步与承诺，入口返回 `Gfc3Verdict`。见[运行时范围](../../TRUST_BOUNDARY.md)。 |

### 2E. Wall-2 独立可信计算基微内核与裁决多路复用器（12 `tcb/gift-mk-*` + `tcb/gift-verdict-mux`，`T2`）

| # | 算法 | Crate / 模块 | 复杂度 | 确定性与健全性守卫 |
| :---: | :--- | :--- | :--- | :--- |
| **033** | **Gate 2 Zone A 跃迁检查**（`verify_zone_a`） | `tcb/gift-mk-src-za`（`gift_mk_src_za`） | $O(N)$ 源码字节 | 核验结构化 `ZoneATransition`（含传入源码字节与跃迁元数据），注册于 Gate 2。 |
| **034** | **Gate 2 L1-MemIR 线性/别名/栈/Perceus 核验器**（`verify_memir`） | `tcb/gift-mk-memir`（`gift_mk_memir`） | $O(|P| + |B|)$ CFG 路径与借用 | 独立核验每项 `Box1` 线性资源跨所有 CFG 路径的使用计数精确 `== 1`、借用无别名冲突、栈界与 Perceus 复用令牌唯一性。 |
| **035** | **Gate 3 RV64IMAC 机器码流核验器**（`verify_rv64_stream`） | `tcb/gift-mk-mach-rv64`（`gift_mk_mach_rv64`） | $O(W)$ 32 位/16 位指令字 | 线性解码定长/压缩 RISC-V 指令流，依 `Rv64Policy` 拒绝特权/ECALL/未对齐/越界分支指令。 |
| **036** | **Gate 3 AArch64 机器码与 BTI 核验器**（`verify_a64_stream`） | `tcb/gift-mk-mach-a64`（`gift_mk_mach_a64`） | $O(W)$ 32 位 ARMv8 指令字 | 强制 `BTI c` 着陆垫、核准指令白名单、栈指针 16 字节对齐纪律以及 `A64Policy` 有界分支目标。 |
| **037** | **Gate 3 x86-64 机器码与 CET `endbr64` 核验器**（`verify_x86_64`） | `tcb/gift-mk-mach-x86`（`gift_mk_mach_x86`） | $O(B)$ 指令字节 | 强制 CET `endbr64`（`F3 0F 1E FA`）入口序言，解码 x86-64 指令边界并拒绝未授权系统调用、间接 Gadget 与重叠跳转目标。 |
| **038** | **Gate 3 Wasm-Det 二进制档位核验器**（`verify_wasm_det`） | `tcb/gift-mk-mach-wasm`（`gift_mk_mach_wasm`） | $O(B)$ 二进制字节 | 校验 `\0asm` v1 魔数、无溢出 LEB128 段帧封装、有界内存/表上限，并禁用线程/共享内存/原子指令（`0xFE`）以保证逐比特确定性。 |
| **039** | **Gate 4 Epoch 迁移与双向透镜守恒核验器**（`verify_epoch_lens`） | `tcb/gift-mk-epoch-lens`（`gift_mk_epoch_lens`） | $O(|T|)$ 线标签跃迁 | 在热升级提交前证明跨 `WireTag` 模式纪元的双射与守恒（无静默字段丢弃、标签冲突或不可逆降级）。 |
| **040** | **Gate 4 SPIR-V 结构化 CFG 与屏障一致性核验器**（`verify_spirv`） | `tcb/gift-mk-gpu-spirv`（`gift_mk_gpu_spirv`） | $O(W)$ 32 位 SPIR-V 字 | 校验 `0x07230203` 魔数头、段序、结构化汇合/循环头、有界工作组资源与一致控制屏障可达性。 |
| **041** | **Gate 4 锁锚定 SVD 摘要 MMIO 核验器**（`verify_mmio_locked`、`svd_map_digest`） | `tcb/gift-mk-mmio-svd`（`gift_mk_mmio_svd`） | $O(|A| \log |R|)$ 访问 × 寄存器 | 通过 SHA-256 `svd_map_digest` 锚定硬件寄存器映射，拒绝越界 MMIO 地址、非法访问宽度及 RO/WO 权限违规。 |
| **042** | **Gate 4 RTIC/SRP 优先级天花板与单栈无死锁核验器**（`verify_srp`） | `tcb/gift-mk-rtic-srp`（`gift_mk_rtic_srp`） | $O(|T| + |R| + |E|)$ 任务/资源/锁边 | 校验栈资源策略（SRP）天花板单调性与锁图无环性，保证有界单栈执行且零优先级反转与零死锁。 |
| **043** | **Gate 3 Intel MPK（`WRPKRU` / `XRSTOR`）二进制 Gadget 扫描器**（`verify_mpk_binary`） | `tcb/gift-mk-mpk-x86`（`gift_mk_mpk_x86`） | $O(B)$ 可执行字节 | 扫描原始可执行字节流（含非对齐偏移），拦截缺少有效前置 PKRU 域检查的裸 `0F 01 EF`（`WRPKRU`）与 `XRSTOR` 序列。 |
| **044** | **Gate 3 恒定时间 `.text.gift_ct` 核验器**（`verify_ct_module`） | `tcb/gift-mk-crypto-ct`（`gift_mk_crypto_ct`） | $O(|I|)$ CT 指令 | 强制 `G-CT-1..G-CT-4`：禁止秘密相关分支、秘密索引内存读写、变延迟指令（除/余/变延迟乘）及未清零尾声溢出槽。 |
| **045** | **失败关闭多门禁裁决多路复用器**（`VerdictMux::record`、`finalize`） | `tcb/gift-verdict-mux`（`gift_verdict_mux`） | 有界报告集 | `VerdictMux` 将传入门禁报告绑定至见证摘要与必需位掩码；缺失或被拒门禁一律产出 `OverallVerdict::Rejected`。 |

## Domain 3：中端 SSA/CFG/循环/别名/多面体优化器（`gift-ir`）

覆盖冻结的 16 字节 `UpqNode` GPQ-SSA 主干、共享 `gift-ir::unified_kernel`、支配/SSA 构造、别名/逃逸/SROA 分析、格/E-Graph/Sea-of-Nodes 优化、循环/多面体向量化、IPO、排布/决策树规划、结构化重建与纯意图表达综合。

| # | 算法 | Crate / 模块 | 复杂度 | 确定性与健全性守卫 |
| :---: | :--- | :--- | :--- | :--- |
| **046** | **冻结 16 字节 `UpqNode` 9 表 SoA 主干、`UpqViewV1`（208B）与共享 `unified_kernel`**（`UpqFunctionArena`、`UpqModule`、`UnionFind`、`Lattice`、`solve_monotone_fixed_point`、`ClosedInterval`、`node_operand_ids`） | `gift-ir::upq`、`gift-ir::module`、`gift-ir::unified_kernel` | $O(1)$ 稠密 `NodeId`/`BlockId` 索引；$O(N \cdot \alpha(N))$ UF | 稠密整数索引 SoA 消除指针标识非确定性；`unified_kernel`（`501` LOC）向 12+ 编译器 Pass 共享 `UnionFind`、`MonotoneLattice`（`Lattice` + `solve_monotone_fixed_point`）、`ClosedInterval` 与 `node_operand_ids`。 |
| **047** | **`GFTSPAN1` / `GFTDEC01` Span、域隔离 SHA-256、线协议编解码与 SARIF 2.1.0**（`LineIndex`、`domain_hash`、`wire`、`DiagnosticBag`） | `gift-ir::span`、`gift-ir::hash`、`gift-ir::wire`、`gift-ir::diag` | $O(\log L)$ UTF-8/UTF-16 行查表；$O(B)$ 线编解码/哈希 | 冻结长度前缀域隔离 FIPS 180-4 SHA-256（`HashDomain`）；严格线解码器（`Outcome4::decode_strict`、`Gfc3RawHeader::decode`）拒绝尾随或畸形字节。 |
| **048** | **`Hybrid-SemiNCA-BLT` 支配树与自然循环发现器**（`DomTree::compute`） | `gift-ir::dom` | $O((V + E)\alpha(E, V))$（`|B| > 4096` BLT）；`|B| <= 4096` 快速 Semi-NCA | 在 `|B| = 4096` 处自动切换 Georgiadis Semi-NCA 与平衡 Lengauer-Tarjan；整数排序邻接/RPO/支配子表保证跨运行支配树完全一致。 |
| **049** | **Cytron 支配边界、极小 SSA 构造与并行拷贝退出 SSA**（`DomTree::dominance_frontier`、`construct_minimal_ssa`、`sequentialize_parallel_copies`） | `gift-ir::dom`、`gift-ir::cytron_ssa` | 基于 CFG 与支配边界的放置与重命名 | Cytron SSA 模块实现 Phi 放置、变量重命名与并行拷贝的确定性串行化。 |
| **050** | **Steensgaard 近似线性指向别名、逃逸分析与 SROA**（`SteensgaardAlias`、`analyze_escape`、`run_sroa`） | `gift-ir::alias_escape_sroa` | $O(N \cdot \alpha(N))$ 并查集指向；$O(N)$ 逃逸与标量提升 | 由 `unified_kernel::UnionFind`（`min(NodeId)` 决胜）支撑；SROA 仅提升未逃逸、静态索引且无取址别名的聚合体。 |
| **051** | **过程内常量折叠与可达性 DCE 门面**（`optimize_function`、`optimize_module`） | `gift-ir::opt` | 每趟 $O(|N|)$ | 压缩（`1,396 -> 344` LOC）为与 `sccp_gvn_licm` + `egraph` 并行的薄兼容门面；带检整数折叠拒绝折叠溢出算术或除零陷阱。 |
| **052** | **Wegman-Zadeck SCCP + 支配树 GVN + 闭区间 LICM**（`run_sccp`、`run_gvn`、`analyze_intervals_and_licm`） | `gift-ir::sccp_gvn_licm` | SCCP $O(|N| + |E|)$；作用域 GVN $O(|N| \log |N|)$；区间 LICM $O(|N| \cdot W)$ | 由 `unified_kernel::{ClosedInterval, Lattice, node_operand_ids}` 支撑；扁平常量格仅沿可执行边求值 `Phi`；GVN 按支配树前序规范化可交换 `GvnKey`；LICM 仅外提纯、支配且不陷阱的循环不变量。 |
| **053** | **燃料有界 E-Graph 等式饱和与同余闭合**（`EGraph`、`saturate`） | `gift-ir::egraph` | 受确定性 `fuel` / `node_limit` / `iter_limit` 约束 | 由 `unified_kernel::UnionFind` 支撑；在纯整数/位运算/代数恒等式上消除编译器阶段顺序难题，配合固定 `CostModel` 提取且零挂钟超时。 |
| **054** | **Cliff Click Sea-of-Nodes 全局代码移动（GCM）**（`run_gcm`、`schedule_gcm`、`verify_gcm_dominance_soundness`） | `gift-ir::sea_of_nodes_gcm` | $O(|N| \cdot \text{depth}(DomTree))$ | 由 `unified_kernel::node_operand_ids` 支撑；经 `dom_lca` 执行早调度 + 晚调度 + 最小循环深度放置；钉住节点永不漂移；后置 `verify_gcm_dominance_soundness` 核验每个定义支配所有使用。 |
| **055** | **Wu-Larus 静态分支概率 + SCEV / LSR + 有界展开 + 尾调用优化（TCO）**（`compute_wu_larus_probs`、`analyze_scev_lsr`、`unroll_bounded_loops`、`eliminate_tail_calls`） | `gift-ir::loop_opt` | 分支概率 $O(|B| + |E|)$；SCEV/LSR 与展开 $O(|L|)$；TCO $O(|N|)$ | 由 `unified_kernel::node_operand_ids` 支撑；定点整数/有理数 Wu-Larus 启发式（零浮点漂移）；SCEV 加法递推强度削减保持带检溢出语义；有界展开遵守 L1i 字节上限；TCO 仅在线性清理栈为空时重写自尾调用。 |
| **056** | **多面体 `i128` GCD + Banerjee 依赖检验与 SLP 自动向量化规划器**（`affine_dependence_test`、`plan_slp_vectorization`、`analyze_module_slp`） | `gift-ir::polyhedral_vec` | 每循环嵌套 $O(d)$ GCD/Banerjee；同构种子打包 $O(|B| \cdot W)$ | 由 `unified_kernel::node_operand_ids` 支撑；无损 `i128` 丢番图 GCD 与 Banerjee 不等式边界证明循环携带无关性；SLP 仅在 `SlpCostDelta` 严格盈利时将同构纯标量链打包为 `SlpWidth`（`128b`/`256b`）。 |
| **057** | **Tarjan 调用图 SCC + 32 KiB L1i 预算 IPO 内联器 + 死函数消除**（`CallGraph::compute_call_sccs`、`inline_small_callees`、`eliminate_dead_functions`） | `gift-ir::ipo_inliner` | Tarjan SCC 与可达性 $O(|F| + |C|)$；受 32 KiB L1i 预算约束 | 由 `unified_kernel::node_operand_ids` 支撑；自底向上逆 SCC 内联拒绝递归 SCC 环并强制 32 KiB L1i 代码体积上限（`IpoConfig`）；DFE 确定性保留全部公有/入口根函数。 |
| **058** | **稀疏反向活跃性、Pettis-Hansen 链合并与 64B/128B 缓存行亲和打包器**（`compute_liveness_and_last_uses`、`plan_pettis_hansen_layout`、`pack_record_layout`） | `gift-ir::liveness_layout` | 活跃性 $O(|B| \cdot |V|)$；Pettis-Hansen $O(|E| \log |E|)$；打包 $O(F \log F)$ | 由 `unified_kernel::{UnionFind, node_operand_ids}` 支撑；精确 `.clone() -> move` 降级排除跨循环回边活跃值；Pettis-Hansen 将冷 `Trap`/`Unreachable` 块下沉至尾部；结构体打包器将热字段聚簇进 64B 缓存行并将 `concurrent_write` 字段隔离于 128B 边界。 |
| **059** | **Maranget 决策树与跳转表密度规划器**（`plan_switch_lowering`、`compile_decision_tree`） | `gift-ir::jump_table_match` | 决策树编译 $O(R \cdot C)$；稠密区间聚类 $O(K \log K)$ | 库同时提供决策树编译与基于密度的 `switch` 布局规划器；具体目标是否采用属集成声明。 |
| **060** | **Hammock / 自然循环 CFG-to-结构化 AST 重建器**（`structurize_function`） | `gift-ir::structurizer` | 基于 `DomTree` 与直接后支配树的 $O(|B| + |E|)$ | 由 `unified_kernel::node_operand_ids` 支撑；从扁平 GPQ-SSA CFG 恢复整洁的 `if`/`else`、`while`/`loop`、`break`/`continue` AST（`StructuredStmt`）；遇不可约 CFG 干净回退至经校验的状态机循环。 |
| **061** | **纯意图 `ReprSynth`（位宽收窄与自动线标签综合）**（`synthesize_struct_repr`、`synthesize_wire_tags`） | `gift-ir::repr_synth` | 字段数 $O(F \log F)$ | 严格依据经证闭意图区间收窄整数存储宽度（`u8`/`i8`/`u16`/`i16`/`u32`/`i32`/`u64`/`i64`）；从规范字段名综合无冲突确定性线标签并失败关闭检测重复。 |

## Domain 4：后端、寄存器分配、指令调度与 SIMD（`gift-codegen`）

覆盖零 `rustc` 6 通道直接 IR 原生编译管线、弦图 LexBFS-PEO + IRC 寄存器分配、指令选择与调度、PGO/BOLT 布局反馈、原生 SIMD 发射、恒定时间闭包与稳定 `GFABI1` 内存布局。

| # | 算法 | Crate / 模块 | 复杂度 | 确定性与健全性守卫 |
| :---: | :--- | :--- | :--- | :--- |
| **062** | **线性扫描兼容垫片**（`compute_live_intervals`、`allocate_registers`） | `gift-codegen::regalloc` | 排序区间扫描 $O(N \log N)$ | 压缩（`924 -> 249` LOC）为薄兼容垫片；原生分配主干由 `ssa_graph_color.rs`（`#063`）承接。 |
| **063** | **SSA 弦图 $O(\|V\|+\|E\|)$ LexBFS-PEO 精确着色（`λ_GUA` #1 LIVE）与 George-Appel IRC**（`lex_bfs_peo`、`is_perfect_elimination_order`、`color_chordal_ssa_peo`、`build_interference_graph`、`allocate_registers_irc`、`verify_irc_coloring`） | `gift-codegen::ssa_graph_color` | 精确 LexBFS-PEO 弦图着色 $O(\|V\| + \|E\|)$；每轮 IRC $O(V + E)$ | 基于稀疏反向 CFG 活跃性构造精确 SSA 干涉图；弦图 SSA 线性时间精确着色配合保守 Briggs & George 移动合并 IRC；后置 `verify_irc_coloring` 核验零相邻颜色冲突。 |
| **064** | **最大吞噬指令选择（LEA / MADD 融合）与关键路径延迟列表调度器**（`select_instructions_maximal_munch`、`schedule_critical_path`） | `gift-codegen::isel_sched` | 自底向上 DAG 覆盖 $O(|N|)$；就绪队列列表调度 $O(|N| \log |N|)$ | 由 `unified_kernel::node_operand_ids` 支撑；确定性最长瓦片优先级在不改变溢出陷阱语义的前提下融合 x86-64 变址 `LEA` 与 AArch64 `MADD`/`MSUB`；关键路径优先级按 `NodeId` 决胜。 |
| **065** | **2 阶段 PGO / BOLT C3 调用链聚类与冷代码外提**（`plan_c3_function_layout`、`plan_cold_outlining`） | `gift-codegen::pgo_bolt_layout` | 调用图排序与聚类 | 根据给定剖面信息计算热函数排布与冷外提方案；生产剖面采集与应用需另行集成证据。 |
| **066** | **原生 x86-64 AVX2/SSE2（VEX）与 AArch64 NEON 128 位 SIMD 发射器 + SLP 桥**（`X86SimdAsm`、`A64NeonAsm`、SLP 包降级器） | `gift-codegen::simd_native` | SLP 包数 $O(|P|)$ | 直接由经校验 `SlpPack` 计划编码精确 VEX 前缀 AVX2（`vpaddq`、`vpsubq`、`vpaddd`、`vpmulld`、`vpand`/`vpor`/`vpxor`、`vmovdqu`、`vzeroupper`）与 AArch64 NEON 向量指令。 |
| **067** | **6 通道零 `rustc` 直接 IR 路由器与原生 ISA 微编码器**（`BackendLane`、`CodegenConfig`、`Rv64Encoder`、`A64Encoder`、`X86Encoder`） | `gift-codegen::lanes`、`gift-codegen::native_isa` | 每条指令编码 $O(1)$ | 跨全部 6 通道统一强制语义不变量 `R-01..R-03`（`OverflowPolicy`、`TrapCode`）；发射 CET `endbr64`（x86-64）与 `BTI c`（AArch64）控制流完整性序言。 |
| **068** | **Lane 1 & 2：直接 x86-64 机器码编译器 + Linux ELF64 与 Windows PE32+ 发射器**（`X86Asm`、`compile_upq_to_linux_elf64`、`compile_upq_to_windows_pe64`） | `gift-codegen::x86_64`、`gift-codegen::elf64`、`gift-codegen::pe64` | 代码生成 $O(|N|)$ + `Rel32Fixup` 修补 $O(|L|)$ | 支持 System V AMD64 与 Win64 ABI；发射确定性、零时间戳 ELF64（`PT_LOAD` RX `0x401000` + `PT_GNU_STACK` RW）与 Windows CUI PE32+（`.exe`）可执行文件，可由 `gift-mk-mach-x86` 核验。 |
| **069** | **Lane 3：直接 AArch64 机器码编译器 + Linux ELF64 与 Apple Silicon Mach-O 64 位发射器**（`A64Emitter`、`emit_macho64_aarch64`、`validate_macho64`） | `gift-codegen::aarch64`、`gift-codegen::macho64` | 定长 32 位指令发射 $O(|N|)$ | 发射 ARMv8-A ELF64 与 16 KiB（`0x4000`）页对齐 macOS ARM64 `MH_EXECUTE` Mach-O 二进制，附带结构自检（`validate_macho64`）并符合 `gift-mk-mach-a64`。 |
| **070** | **Lane 4：直接 RISC-V 64（`RV64IM`）编译器 + Linux ELF64 发射器与校验器**（`Rv64Asm`、`CompiledRv64`） | `gift-codegen::riscv64` | 定长 32 位指令发射 $O(|N|)$ | 发射确定性小端 `RV64IM` ELF64 可执行文件，含 PC 相对 `auipc`/`jal`/`b*` 修补与结构化 `Rv64ElfInfo` 校验，兼容 `gift-mk-mach-rv64`。 |
| **071** | **Lane 5：直接 WebAssembly 1.0（`Wasm32 < 16 KiB`）二进制编译器与校验器**（`compile_module_wasm32`、`validate_wasm_binary`、`WasmDetEmitter`） | `gift-codegen::wasm_emit`（薄门面 `wasm_spirv`，`159` LOC） | 单趟 LEB128 段发射 $O(|N|)$ | 发射极简 `< 16 KiB` 确定性 `\0asm` v1 模块，零运行时膨胀、零线程/原子指令、带检 LEB128 编码，与 `gift-mk-mach-wasm` 逐字节对齐。 |
| **072** | **Lane 6：直接 SPIR-V 1.6 计算着色器编译器与校验器**（`compile_module_spirv`、`validate_spirv_binary`、`SpirvEmitter`） | `gift-codegen::spirv_emit`（薄门面 `wasm_spirv`，`159` LOC） | 32 位字流发射 $O(|N|)$ | 发射规范排序的 SPIR-V 1.6（`0x07230203`）二进制计算模块，具结构化控制流与一致屏障放置，可由 `gift-mk-gpu-spirv` 核验。 |
| **073** | **恒定时间 `.text.gift_ct` 向下克隆闭包**（`run_ct_closure_pass`） | `gift-codegen::ct_closure` | 调用图闭包 $O(|F| + |I|)$ | 将从秘密处理根可达的全部被调函数传递向下克隆至隔离 `.text.gift_ct` 段，同时强制 `G-CT-1..G-CT-4`（无秘密分支、无秘密内存索引、无变延迟操作）。 |
| **074** | **`GFABI1` 稳定内存布局与 `VWT_v1`/`PWT_v1` 描述符引擎**（`compute_struct_layout`、`outcome4_canonical_layout`、`build_vwt`） | `gift-codegen::abi_gfabi1` | 字段数 $O(F)$ | 零字段重排、零空位压缩、`ZERO-PAD-INVARIANT`、规范 24 字节 `Outcome4`、1 字节 ZST 哨兵，以及面向跨语言 FFI 边界的稳定值/协议见证表。 |

## Domain 5：可弹射 Rust-0 极简可审计子集与多语言生态（`gift-codegen`）

覆盖零锁定可弹射 Rust 2024 源码生成器、静态质量审计器、架构综合引擎、可恢复 CPS 状态机代码生成与零漂移多语言 SDK 生成器。

| # | 算法 | Crate / 模块 | 复杂度 | 确定性与健全性守卫 |
| :---: | :--- | :--- | :--- | :--- |
| **075** | **9 趟可弹射 Rust-0 发射器**（`emit_masterpiece_rust0`、`emit_single_crate_rust0`、`can_erase_overflow`） | `gift-codegen::rust0_masterpiece` | 9 趟线性扫描 $O(|M|)$ 模块 IR 节点 | 去重压缩（`5,106 -> 3,654` LOC）；发射 `#![forbid(unsafe_code)]`、零 `#[allow]`、确定性 `BTreeMap`/`BTreeSet` 排序的 Rust 2024 代码；*仅*在具备经校验 `VerifiedRangeCert`（`i128` 闭区间 / 局部 CEGAR 八边形）时擦除 `checked_*` 溢出守卫；自动转义 Rust 2024 保留字（含 `gen`）。 |
| **076** | **`R01–R16` 10,000 bps 静态质量审计器与三区制无环工作区校验器**（`audit_rust0_masterpiece`、`verify_three_zone_acyclic_deps`） | `gift-codegen::rust0_masterpiece` | 生成行数 $O(L)$ + 工作区 Crate 数 $O(C)$ | 按 16 项硬性 Clippy Pedantic 与 Rust-0 规则（`R01–R16`）在确定性 `10,000 bps` 尺度上评分，并强制三区制工作区严格无环依赖分层（`core_domain` ← `app_workflow` ← `host_runtime`）。 |
| **077** | **6 大架构综合引擎**（`arch_synth`：CQRS/事件溯源、Outbox/Saga、六边形端口-适配器、类型状态机/Typestate、Actor/监督树、零拷贝帧管线） | `gift-codegen::arch_synth` | 领域实体与状态跃迁 $O(|E| + |S|)$ | 直接由 `UpqModule` 契约与效应行综合纯意图架构为可弹射 Zone A/B/C Rust-0 模块；零隐式运行时魔法、确定性 `BTreeMap` 文件/符号发射与严格 `#![forbid(unsafe_code)]`。 |
| **078** | **零开销 `PersistedCps` 可恢复状态机与公理 A2 检查点发射器**（`analyze_live_across_yield`、`emit_persisted_cps_rust`） | `gift-codegen::persisted_cps_emit` | 跨挂起点活跃性分析 $O(|B| \cdot |V|)$ + 状态枚举发射 $O(|S|)$ | 由 `unified_kernel::node_operand_ids` 支撑；通过跨 `EffPerform`/`EpochBarrier` 挂起点的精确活跃性分析最小化检查点帧体积；发射满足公理 A2 跨纪元双模拟的 `GFCPS1` 线标签可恢复枚举并做括号平衡自检。 |
| **079** | **Zone B/C Rust 2024 `GFABI1` 宿主互操作绑定生成器**（`emit_rust_2024_interop`） | `gift-codegen::rust_bindgen` | 类型与导出函数 $O(|T| + |F|)$ | 生成 `#![forbid(unsafe_code)]`、`rustfmt` 整洁、通过 `clippy -D warnings` 的 Rust 2024 宿主绑定，精确匹配 `GFABI1` 布局与 `Outcome4` 错误面。 |
| **080** | **零漂移多语言 SDK 绑定生成器（`TypeScript`、`Python`、`WIT`）**（`emit_typescript_dts`、`emit_python_typing`、`emit_wit_interface`） | `gift-codegen::polyglot_bindgen` | 每目标语言 $O(|T| + |F|)$ | 直接由 `UpqModule` 单一事实源发射 TypeScript `.d.ts`、Python `typing`/dataclass 与 WASI Component Model `.wit` 接口，具确定性标识符规范化（`PascalCase`/`camelCase`/`snake_case`/`kebab-case`）与定界符平衡自检。 |

## Domain 6：6 层确定性运行时、差分预言机与分布式验证（`gift-runtime`）

覆盖 6 层无环运行时栈（[`SECURITY_AND_THREAT_MODEL.md`](../reference/SECURITY_AND_THREAT_MODEL.md)）：L0 隔离 OS 原语、L1 单一所有权资源内核、L2 统一 13 位能力沙箱、L3 `StdHostBridge`、L4 `UpqVm` 与 `NativeHostRuntime` 以及 L5 DST/Jepsen/差分预言机测试夹具。

| # | 算法 | Crate / 模块 | 复杂度 | 确定性与健全性守卫 |
| :---: | :--- | :--- | :--- | :--- |
| **081** | **进程内确定性 GPQ-SSA 虚拟机（`UpqVm`）**（`UpqVm::run_module`、`run_function`） | `gift-runtime::vm` | 执行指令数 $O(S)$（硬性 `step_budget` 上限） | 参考语义预言机，直接执行 `UpqModule`，具备带检整数算术（`ArithFault 0x0010..0x0015 -> HALT`）、确定性 `stdout` 捕获、失败关闭 `CapabilityPolicy` 且零隐式挂钟/OS 熵源访问。 |
| **082** | **带活跃 CT 读者静默屏障与易失清零的池化 `SecretArena`**（`SecretArena`、`CtReadGuard`、`quiesce_and_zeroize_all`） | `gift-runtime::secret_arena` | 分配/守卫 $O(1)$；易失/屏障擦除 $O(B)$ | 秘密字节唯一所有者；追踪每槽恒定时间读者计数、校验 `in_use` 槽、在读者排空前阻塞清零/关机，并通过 L0 `gift-secret-mem` 擦除秘密字节。 |
| **083** | **异步信号安全 `SignalCoordinator` 状态机**（`SignalCoordinator::handle_shutdown`） | `gift-runtime::signal_coord` | 活跃帧数 $O(F)$ | 建模专用 `signal-hook`/`signalfd` 协调线程，分离 `Ring_Biz` / `Ring_Wal` 并在触发 `SecretArena` 静默前强制有界 `ForceRevoked` 超时。 |
| **084** | **58 模块 `std.*` 注册表与统一 13 位 `CapSet` 策略**（`lookup_std_module`、`CapabilityPolicy`） | `gift-runtime::std_registry`、`gift-runtime::os_runtime` | 静态查表 $O(1)$ / $O(\log 58)$ | 覆盖全部 58 个 `std.*` 模块的默认拒绝正交 13 位能力矩阵，按 `StdZone`、`CapSet` 与三态 `DstClass`（`PureDet`、`SimMockedDet`、`NonDetExternal`）标注。 |
| **085** | **确定性集合（`DetMap`、`DetSet`）与种子化 `ChaCha12` PRNG（`DetRng`）**（`DetMap`、`DetSet`、`DetRng`） | `gift-runtime::det_collections` | 映射/集合 $O(\log N)$（`BTreeMap`/`BTreeSet`）；PRNG 步进 $O(1)$ | 消除 `HashMap` / `RandomState` 遍历顺序非确定性，在 `DetRng::next_range` 中采用无偏拒绝采样。 |
| **086** | **确定性仿真运行时（`SimRuntime`）与 `GFTREC01` 黑匣子记录器**（`SimRuntime::step`、`export_gftrec01`、`verify_replay_parity`） | `gift-runtime::dst_runtime` | 优先队列事件步进 $O(\log Q)$ | 按 `(virtual_timestamp_ns, monotonic_seq)` 全序虚拟时间推进，支持 4 轴 12 类故障注入；统一 `GFTREC01`（`FrameKind 0x0001..0x000C`）校验跨运行逐比特重放一致性。 |
| **087** | **差分比对与有界极小化（`ddmin`）**（`compare_outcomes`、`run_vm_differential`、`ddmin_minimize_bounded`） | `gift-runtime::diff_oracle` | 最坏 $O(N^2)$ / 典型 $O(N \log N)$（迭代有界） | 捕获跨通道 `Return` 与 `Trap` 终态以及步数/审计一致性；有界极小化器在配置预算内停机。 |
| **088** | **Wing-Gong / Porcupine 线性一致性检查器与 Jepsen 非对称分区混沌引擎**（`check_linearizability`、`JepsenChaosSchedule`） | `gift-runtime::jepsen_linearizability` | 最坏 $O(H!)$，由位集记忆化与调用/响应区间切分剪枝 | 支持未完成/崩溃在途操作（`return_time: Option<u64>`）及种子化故障调度工具；生产轨迹采集与重放需另行集成证据。 |

## Domain 7：增量工具链、三二进制切分与运维（`gift-lsp`、`gift-ops-core`、`bin/giftc`、`bin/gift-verifier`、`bin/gift-ops`）

覆盖百万行级增量 IDE/AI 工具链、确定性包解析、多元双重编译供应链核验、SBOM/SRE 运维、GDPR PITR 擦洗以及三二进制权限隔离（`giftc`、`gift-verifier`、`gift-ops`）。

| # | 算法 | Crate / 模块 | 复杂度 | 确定性与健全性守卫 |
| :---: | :--- | :--- | :--- | :--- |
| **089** | **百万行级 Salsa 风格三层 `GFI2` 早截断工作区索引**（`WorkspaceIndex`） | `gift-lsp::workspace_index` | 早截断命中 $O(\Delta)$ 变更符号；UTF-16 映射 $O(\log L)$ | 完整 256 位 `GFI2-GUA` / `GFI2-PRIV` / `GFI2-SRC` 接口摘要在私有实现变更时短路下游 `EdgeKind::PublicDep` 重分析；支持悬停、跳转定义与受 `SpecImmutableGuard` 门控的 `MachineApplicable` 修复。 |
| **090** | **JSON-RPC 2.0 帧封装、LSP 3.17 与 8 工具 MCP 2.0 Stdio 服务器**（`parse_json`、`read_lsp_frame`、`serve_lsp`、`serve_mcp`、`handle_mcp_request`） | `gift-lsp::json_rpc`、`gift-lsp::stdio_servers`、`gift-lsp::mcp_bridge` | 帧字节 $O(B)$ | 严格 `Content-Length` 帧封装（LSP 3.17）与换行分隔 JSON-RPC 2.0（8 工具 `McpTool::ALL` MCP 2.0），共享单一 `WorkspaceIndex` SSOT 与确定性对象键序。 |
| **091** | **2 阶段极小版本选择（MVS）、`MajorCompat` 与 `GFCAS2-Pkg` 效应门禁**（`resolve_mvs`、`compute_gfcas2_lock_digest`） | `gift-ops-core::mvs_pkg` | 依赖图遍历 $O(|P| + |E|)$ | 确定性 2 阶段 MVS 配合 SemVer `0.x` `MajorCompat = (0, Minor)` 精确选定最低兼容版本；将 `(h_src, h_manifest, h_effect, h_gen)` 绑定为 256 位 `BLAKE3` `GFCAS2-Pkg` 摘要，拒绝未声明隐式效应。 |
| **092** | **6 路多元双重编译（DDC）一致性核验器与 Lean 4 义务桥（`T2` / `T2.5`）**（`verify_six_way_ddc`、`extract_l25_lean4_obligation`） | `gift-ops-core::ddc_audit` | 6 路摘要比对 $O(6)$ | 要求全部 6 条正交编译器/目标通道（`DirectX86_64`、`DirectAArch64`、`DirectRiscv64`、`CraneliftX86_64`、`WasmDet`、`ReferenceVm`）逐比特输出一致以抵御 Trusting-Trust 攻击（`T2`）；不宣称 `T3` 端到端双模拟。 |
| **093** | **SPDX 2.3 与 CycloneDX 1.5 SBOM、离线 Sysroot 与发布回执摘要**（`generate_spdx_json`、`generate_cyclonedx_json`、`SysrootManifest`、`build_publish_receipt`） | `gift-ops-core::sre_ops` | 排序包数 $O(|P| \log |P|)$ | 发射确定性 SBOM（`SOURCE_DATE_EPOCH`、`licenseDeclared`）及 sysroot/发布元数据；发布签名归属[发布流程](../governance/REPOSITORY_HYGIENE.md#release-procedure)。 |
| **094** | **GDPR PITR Merkle 擦洗与粉碎墓碑重放门禁**（`replay_pitr_scrub`、`verify_pitr_shred_tombstones`） | `gift-ops-core::sre_ops`、`gift-ops-core::ddc_audit` | 记录与墓碑 $O((R + T) \log R)$ | 核验 `GFTREC01` `ShredTombstone`（`0x0005`）帧并对任何复活主体 ID 失败关闭；生产恢复、存储与删除回读由[开放义务](../../OPEN_GAPS.md#historical-obligation-routing)覆盖。 |
| **095** | **三二进制权限切分（`giftc`、`gift-verifier`、`gift-ops`）** | `bin/giftc`、`bin/gift-verifier`、`bin/gift-ops` | 覆盖 Domain 1–7 的线性管线组合 | 互斥生命周期：`giftc`（Wall-1 编写/编译/LSP/MCP/本地 `pkg`）、`gift-verifier`（Wall-2 零依赖 4 门禁验证器，仅链接 `gift-tcb-core`、12 `tcb/gift-mk-*` 与 `gift-verdict-mux`）、`gift-ops`（Wall-1 DDC/PITR/SBOM/SRE 探针/重放）。 |

## 横切确定性、健全性与统一 `T0`–`T3` 证明层级不变量

1. **确定性可观测输出。** 在每个消费输出边界检查确定性排序；内部查找容器遵循各自实现契约。
2. **预算归属。** 内置算法在定义处使用计数器与燃料；[外部求解器组合](../../../../../crates/gift-verify/src/portfolio.rs)单独约束子进程生命周期。
3. **区间擦除与独立核验。** 现行 Rust-0 路径依据 Wall-1 推导的区间证据选择算术发射；将该决策绑定至独立核验的单产物证据属于 [GAP-V3-01](../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10)。当前验证器范围见[信任边界](../../TRUST_BOUNDARY.md)。
4. **统一 `T0`–`T3` 证据层级。** 依据[信任边界](../../TRUST_BOUNDARY.md#3-诚实保证矩阵当前已验证-vs-已测试-vs-仍开放t0t3)严格区分 `T0` 线常量一致、`T1` Lean 抽象模型、`T2` 单产物核验器/预言机、`T2.5` 跨提取 TCB 等价与 `T3` 认证编译器精化。
5. **检出实测观察。** [拓扑与 SLOC](../generated/SYSTEM_SNAPSHOT.md#workspace-topology)均由当前检出实测投影。

## 同态融合（Homomorphic Fusion）公理（F1–F4）与硬下界可追溯性

Domain 1–7 中的全部算法均在四项结构性融合公理下组合，以守卫单一主干简洁性、独立核验、跨目标逐比特一致与严格依赖隔离：

- **F1（单一主干归约）**：全部表层语法与纯意图人机工程（匿名契约、可选 `#1..#N` 线标签、`{ ..base, ... }` 记录展开、`{ x, .. }` 剩余模式、`.Variant`、`A | B` 匹配或模式、可选 `fn` 形参/返回类型、`fn f(x) = expr`、一元 `-`、多态 `print(...)` 以及 Lambda 与管道优先级）无损归约至冻结的 **101** 个 `UpqNode` 操作码（**12** 个 `OpCodeFamily` 划分）、`UpqModule`、`GFABI1` 与 `GFC3-v1`，由 [`scripts/check_semantic_mece.py`](../../../../../scripts/check_semantic_mece.py) 机械强制。
- **F2（零循环信任漏斗）**：Wall-1 启发式、优化器、SMT 求解器（`z3` + `cvc5`）与区间分析增加 **`0`** 个新 Wall-2 TCB 原语。任何验证声明均须经由物理隔离 Wall-2 内核（`gift-tcb-core` 的 **8** 项核心证明原语 + **12** 个 `#![no_std]` 领域微内核 + `gift-verdict-mux`）消解，由 [`scripts/check_tcb_sloc.py`](../../../../../scripts/check_tcb_sloc.py) 与 [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) 强制。
- **F3（语义可交换图）**：编译与执行在全部 **7** 个目标引擎（`UpqVm`、`Rust-0`、`Cranelift`、`Wasm32`、`x86_64`、`AArch64`、`RISC-V 64`）上可交换，满足逐比特可观测一致（`scripts/verify_cross_target_live.py`）与 Pass-1 == Pass-2 SHA-256 确定性复现（`scripts/verify_bootstrap.py`）。
- **F4（反重复造轮子护城河隔离）**：Wall-1 在清晰档位边界后复用生产级第三方库（Cranelift、`z3`/`cvc5`、`lld`、`clap`/`miette`、`lsp-types`，见 [`docs/reference/TOOLCHAIN.md`](../reference/TOOLCHAIN.md)），而 Wall-2（`crates/gift-tcb-core/`、`tcb/*`、`bin/gift-verifier/`）严格强制 **`0`** 外部依赖、`#![no_std]` 与 `#![forbid(unsafe_code)]`（[`scripts/check_star11_dag.py`](../../../../../scripts/check_star11_dag.py)）。

### 硬算法与信息论下界可追溯矩阵

| 下界 / 不可能性定理 | 架构互锁机制 | 现行 Crate 模块 | 机械验证门禁 |
| :--- | :--- | :--- | :--- |
| **解析下界（`LL(1) + Pratt Θ(n)`）** | 零回溯 21 词 PHF 词法器、有界 `DelimStack` ASI 与 18 级 Pratt 解析器保证线性时间无损 CST 构造。 | [`crates/gift-syntax/src/parser.rs`](../../../../../crates/gift-syntax/src/parser.rs) | `cargo test -p gift-syntax` · [`scripts/check_semantic_mece.py`](../../../../../scripts/check_semantic_mece.py) |
| **证明核验下界（`GFC3-v1 Θ(\|P\|) #![no_std]`）** | 在 `#![no_std]` / 零依赖 Wall-2 中以精确 `I256` 算术与 FIPS 180-4 SHA-256 线性单趟重放 `GFC3-v1` 证明步。 | [`crates/gift-tcb-core/src/gfc3.rs`](../../../../../crates/gift-tcb-core/src/gfc3.rs) | `gift-verifier --self-test` · [`scripts/check_tcb_sloc.py`](../../../../../scripts/check_tcb_sloc.py) |
| **内存布局下界（`repr_synth` 零填充自然对齐）** | 基于经证区间确定性收窄字段位宽，并生成无冲突 `GFABI1` 零填充自然对齐布局，零隐藏填充泄漏。 | [`crates/gift-ir/src/repr_synth.rs`](../../../../../crates/gift-ir/src/repr_synth.rs) | `cargo test -p gift-ir` · `cargo test -p gift-codegen` |
| **内存分配下界（Perceus `rc == 1` 零分配复用）** | 静态唯一性与 NLL 借用分析将唯一 `DropReuse` 变更降级为原地复用（`0` 堆分配），并由 `forbid_cow_clone` 失败关闭守卫。 | [`crates/gift-mem/src/perceus.rs`](../../../../../crates/gift-mem/src/perceus.rs) | `cargo test -p gift-mem` |
| **重放熵下界（`GFTREC01` 最小熵记录）** | 仅在虚拟时间全序下记录非确定性边界输入（`FrameKind 0x0001..0x000C`），实现逐比特确定性重放。 | [`crates/gift-runtime/src/dst_runtime.rs`](../../../../../crates/gift-runtime/src/dst_runtime.rs) | `giftc test` · `cargo test -p gift-runtime` |
| **不可判定 / Rice 与 `QF_NIA` 边界（失败关闭 `Unknown`）** | 有界 `op_count` / `rlimit` 求解预算与 `decide_hole` 将 `Unknown` 严格视为失败关闭——绝不静默放行未证义务。 | [`crates/gift-verify/src/decide_hole.rs`](../../../../../crates/gift-verify/src/decide_hole.rs) | `cargo test -p gift-verify` |
| **CAP / FLP 分布式下界（`Outcome4` + `FenceToken` + `CALM`）** | 显式四态退出（`Ok`/`Fail`/`Cancel`/`Halt`）、单调 `FenceTokenAuthority` CAS 与 CALM 3 级 RTT 综合（`0 RTT` 单调/Escrow vs `>= 1 RTT` 屏障）。 | [`crates/gift-effect/src/persisted_cps.rs`](../../../../../crates/gift-effect/src/persisted_cps.rs) | `cargo test -p gift-effect` |
