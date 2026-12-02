> **语言**: [English](../../../../spec/README.md) | **简体中文**
> *注：本文为英文规范性原件的非规范性简体中文参考译本；如有语义歧义，一律以英文规范性原件为准。*

# Gift Core v1.0 — 规范性标准总导航

本目录是 **Gift Core v1.0** 语言、语义、IR、验证、线格式与工具链规范性标准的唯一权威归属地。下方每一份文档均占据相互独立、完全穷尽（MECE）的归属边界。

关于实时实现状态与活跃工程缺口，请参阅[项目状态](../../../../PROJECT_STATUS.md)与[开放缺口](../../../../OPEN_GAPS.md)。关于实践指南与概念阐释，请参阅[文档门户（Diátaxis）](../../../README.md)。关于零关键字工业领域架构（`D01`–`D10`），请参阅[全球十大行业领域](../../../domains/README.md)。关于机械化 Lean 4 抽象模型与公理审计，请参阅[Lean 4 证明套件](../../../../proofs/lean4/README.md)。关于紧凑单文件 AI 编写契约，请参阅 [`llms-spec.txt`](../../../../llms-spec.txt)。

## 1. 核心语言与架构规范（`00`–`09`）

以下十份规范定义了 Gift 表面语言、静态分析、编译器 IR、后端、独立 Wall 2 验证器、二进制线格式、工具链与双墙工作区拓扑的规范性工程契约。

| 章节 | 规范文档 | 权威范围与不重叠职责 |
| :---: | :--- | :--- |
| **00** | [宪法与边界](../../../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) | 选择性控制哲学、4+1 $\lambda_{\text{GUA}}$ 基、Tier 0/1/2 治理、四元 `ZoneTag` 格（`ZoneA`/`ZoneB`/`ZoneC-Safe`/`ZoneC-UnsafeFFI`/`PolyZone`）、互斥的 `ABI-S1`–`ABI-S4` 与 `GATE-Z1`–`GATE-Z5` 接缝、许可证白名单、证明层级诚实原则（`L1`/`L2`/`L3`）、可观测性对称律、8 道硬墙、8 项 Pareto 权衡以及 10 行业零关键字覆盖宪法。 |
| **01** | [词法、21 词文法与格式化器](../../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) | UTF-8 词法规则、Bidi 拒绝、冻结 21 词严格 LL(1) 文法（`17 + 2 + 2`）、18 级 Pratt 运算符优先级、换行 ASI Mealy 自动机与无损规范格式化（`gift fmt`）。 |
| **02** | [类型系统、效应与语义](../../../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) | $\mathbf{JPI}_5$ 五维主类型推断、型变规则、无用户特化的无 trait 一致性、一阶 `port` 效应行、五轴负向能力格以及模块/包可见性。 |
| **03** | [内存、MVS-2a、线性性与并发](../../../../spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md) | MVS-2a 可变值语义内存模型、三态 Perceus `rc_word`、不可逃逸 `FrozenView<T>`、`never: CowClone`、三层线性回滚（Linear Unwind：`L-Strict`/`L-Iso`/`L-Adj`）、Place Trie + Brandner 64 借用 NLL、零 `Pin` `BufLease<S, N>`、`Disjoint Fork-Join`、`CausalFrame` 与 `PCT-d` 确定性调度。 |
| **04** | [GPQ-SSA 中间表示与核心算法](../../../../spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md) | 128 位 `UpqNode` SSA IR（101 个操作码、16 个标志位）、燃料有界 E-Graph、SCCP/GVN/LICM、全局代码移动、活跃度与 64B 缓存行布局、IPO 内联、CFG 结构化以及自动位宽/线标签综合。 |
| **05** | [直出 IR 后端与 ABI](../../../../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md) | 面向 x86-64（ELF64/PE32+）、AArch64（ELF64/Mach-O64）、RISC-V 64（ELF64）、Wasm-Det 与 SPIR-V 1.6 的零 `rustc` 直出代码生成、可选三区 Rust-0 极简可审计子集弹出、多语言绑定（`rust`、`ts`、`py`、`wit`）及 `GFABI1` 调用约定。 |
| **06** | [验证引擎与 Wall 2 TCB](../../../../spec/06_VERIFICATION_AND_WALL2_TCB.md) | 确定性 Wall 1 求解器分层（进程内八角形/`QF_IDL`、Z3/cvc5 + `carcara`、Spacer CHC、QuickXplain/MARCO MUS）与隔离的四层 Wall 2 微核 TCB（`gift-tcb-core`、12 个零依赖领域微核、`gift-verdict-mux` 与 `Wall 2C v2` 恒定时间门禁）。 |
| **07** | [线格式协议与 ABI 接缝](../../../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) | `GFC3-v1 Raw`、`GFCBOR1`、`GFABI1`、`GFI2-GUA`、`GSP2`、`GFTREC01`、`GFTSPAN1`、`GFCAS2` 的字节级精确布局、域分离摘要与不变量，以及四道冻结二进制核心扩展接缝（`ABI-S1`–`ABI-S4`）。 |
| **08** | [工具链、测试、LSP 与包安全](../../../../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md) | CLI、LSP 3.17 与 MCP 2.0 契约、零 `@` 测试/DST/模糊/基准发现、Salsa 2022 增量编译、`GFCAS2-Pkg` 零 RCE 供应链安全与分级 Zone C FFI 隔离。 |
| **09** | [工作区拓扑与执行计划](../../../../spec/09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md) | 无环双墙工作区 crate 拓扑、严格 Wall 1 / Wall 2 依赖隔离、三二进制打包切分、6 路跨架构多元双重编译（DDC）与发布验收门禁。 |

## 2. 形式化语义与 AI 可观测性规范（`01`–`04`）

以下四份形式化规范提供了面向机械化证明的数学定义（类型判断、操作/成本规则、内存/ABI 状态迁移与因果可观测性协议），与 `proofs/lean4/` 直接对齐。

| 编号 | 规范文档 | 权威数学与协议范围 |
| :---: | :--- | :--- |
| **F-01** | [形式化类型与效应系统（$\lambda_{\text{GUA}}$）](../../../../spec/01_FORMAL_TYPE_AND_EFFECT_SYSTEM.md) | 基于 4+1 不可约基（$\mathcal{Q}_{\text{comonad}} \perp \mathcal{I}_{\text{Oct}} \perp \mathcal{E}_{(\le_k, \le_t)} \perp \mathcal{T}_{\text{epoch}} \oplus \mathbf{Ref}_{\mathcal{K}, \pi}$）的分级依赖按值推送调用（CBPV）静态语义、类型/子类型/效应判断以及进展性与保持性基础。 |
| **F-02** | [操作语义与成本语义](../../../../spec/02_OPERATIONAL_AND_COST_SEMANTICS.md) | 小步与大步 CBPV 操作语义、Calf/AARA 五维成本幺半群、将观测等价性与成本等价性解耦的 Perceus FBIP 复用成本互模拟，以及恢复/新生代/CPS 动态执行规则。 |
| **F-03** | [内存、并发与 ABI 模型](../../../../spec/03_MEMORY_CONCURRENCY_AND_ABI_MODEL.md) | 四轴内存正交律（值存在性、数据基数、资源重数、物理别名）、五态 Perceus 运行时 LTS、弱内存并发规则、分区隔离不变量与冻结 ABI 形式化。 |
| **F-04** | [双轨调节器与跨层因果四元组规范](../../../../spec/04_DUAL_REGULATOR_CAUSAL_QUADRUPLE_SPEC.md) | 生产硬隐藏与全量 X-Ray 可观测性对称律、`gift.causal_quadruple.v1` 四层离线训练/审计协议、`--llm-compact` 诊断线格式与 MCP 2.0 工具契约。 |

## 3. 规范性附录（`spec/appendices/`）

| 附录 | 文档 | 权威范围 |
| :---: | :--- | :--- |
| **A** | [红队 64 向量与基准测试](../../../../spec/appendices/A_REDTEAM_64_VECTORS_AND_BENCHMARKS.md) | 64 条对抗安全、内存、类型与证书伪造测试向量及可复现基准测试方法论。 |
| **B** | [扩展 24 算法与 `decide`](../../../../spec/appendices/B_EXTENSION_24_ALGORITHMS_AND_DECIDE.md) | 24 项编译器、求解器与数值算法参考规范，以及一等四态 `decide` 类型化空洞求解生命周期。 |
| **C** | [仓库现实差异（先前基线）](../../../../spec/appendices/C_REPO_REALITY_DELTA_94D27B90.md) | 规范导入时记录的历史基线差异，对比规范目标与初始仓库实现状态。 |

## 4. 机器可读契约、模式与校验器

机器可读契约的权威优先级高于自然语言摘要。运行 `python -B spec/machine/check_clean_spec.py` 以机械校验 LL(1) 文法无冲突、`UpqNode` 与线结构精确字节布局、诊断码注册、Lean 4 定理/公理卫生以及零跨文件漂移。

| 产物 | 路径 | 契约角色 |
| :--- | :--- | :--- |
| **Rust 2024 分区矩阵** | [`rust2024_zone_abc_matrix.json`](../../../../spec/rust2024_zone_abc_matrix.json) | 覆盖 `ZoneA`、`ZoneB`、`ZoneC-Safe` 与 `ZoneC-UnsafeFFI` 的允许规则、lint 配置与 Wall 2 审计映射。 |
| **因果四元组模式** | [`causal_quadruple.schema.json`](../../../../spec/causal_quadruple.schema.json) | `gift.causal_quadruple.v1` JSONL 记录的 JSON Schema Draft 2020-12 契约。 |
| **规范溯源锁** | [`SSOT_LOCK.json`](../../../../spec/SSOT_LOCK.json) | 规范性标准包的内容哈希与导入溯源记录。 |
| **21 词 LL(1) EBNF 文法** | [`machine/grammar_21word.ebnf`](../../../../spec/machine/grammar_21word.ebnf) | 权威 LL(1) 文法，校验 0 个 FIRST/FOLLOW 冲突与零遗留记号。 |
| **诊断注册表** | [`machine/diagnostics_v1.json`](../../../../spec/machine/diagnostics_v1.json) | 全部规范错误与警告诊断码、严重度及归属子系统的穷举注册表。 |
| **UPQ 主干契约** | [`machine/upq_spine_v1.json`](../../../../spec/machine/upq_spine_v1.json) | 连续 128 位 `UpqNode` 位偏移、101 个操作码族、16 个标志位、21 个关键字与 Wall 2 微核位掩码。 |
| **线格式协议契约** | [`machine/wire_protocols_v1.json`](../../../../spec/machine/wire_protocols_v1.json) | 所有冻结二进制头部与 ABI 信封的字节精确字段偏移与结构大小。 |
| **证明注册表** | [`machine/proof_registry_v1.json`](../../../../spec/machine/proof_registry_v1.json) | 索引化的 Lean 4.36.0 模块、定理总数、构建状态与 `axiom-check` 审计元数据。 |
| **红队清单** | [`machine/redteam_64_manifest.json`](../../../../spec/machine/redteam_64_manifest.json) | 64 条对抗验证向量的机器可读目录。 |
| **零漂移检查器** | [`machine/check_clean_spec.py`](../../../../spec/machine/check_clean_spec.py) | 自动化静态校验器，强制跨规范、EBNF、线格式布局、诊断与 Lean 注册表一致性。 |
| **保留导入快照** | [`machine/repo_fused/`](../../../../spec/machine/repo_fused/) | 只读基线清单（`stdlib_58_manifest.json`、`contracts_index.json`、`repo_diagnostics_crosswalk.json`、`repo_governance_fusion.json`、`repo_extra_anchors.json`）。 |
