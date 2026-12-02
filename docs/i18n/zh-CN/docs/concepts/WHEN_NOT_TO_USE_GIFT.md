> **语言**: [English](../../../../../docs/concepts/WHEN_NOT_TO_USE_GIFT.md) | **简体中文**（非规范性中文参考译本；以规范性英文原件为准）

# 何时不该用 Gift——以及诚实的技术对比

> **架构诚实声明** — 对标 SQLite《*Appropriate Uses*》与 Zig《*Why Zig*》的坦诚标准，本文直面说明 Gift 不适用的场景、其不可替代的架构优势、与主流严肃工具不带偏见的实事求是对比，以及任何编程语言都无法突破的数学与物理极限。依据 [`TRUST_BOUNDARY.md`](../../../../../TRUST_BOUNDARY.md)、[`OPEN_GAPS.md`](../../../../../OPEN_GAPS.md)、[`ADR-076`](../../../../adr/ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md) 与[验证与证明矩阵](../../../../concepts/VERIFICATION_AND_PROOF_MATRIX.md)编写。

每一种编程语言都代表着特定的工程权衡。Gift 围绕**选择性控制**，专为**高保证业务逻辑、协议解析、金融清算与安全关键内核**而优化：冻结的 21 关键字 LL(1) 表层语法、编译器推导的 MVS-2a 可变值语义内存模型、显式的三区制（Zone A / B / C）隔离，以及物理隔离的 Wall-2 独立可信计算基（TCB）（`gift-verifier`）。当正确性失效代价高昂时，这套设计会带来巨大收益；反之，当正确性不是首要瓶颈时，它只会增加不必要的仪式感。

## 1. 何时不该用 Gift

以下五类场景**不应当**选择 Gift：

1. **快速原型验证、一次性脚本与探索式数据分析**：
   - 如果你正在用周末时间验证产品假设、处理临时 CSV 数据，或在需求每小时都在变化的探索式笔记本中画图，Gift 的静态效应行、显式 `Untrusted<T>` 入口边界与契约约束只会拖慢你的迭代节奏而无法产生对等回报。
   - **更优替代**：Python、TypeScript、Ruby 或 Julia。
2. **重 UI 消费级应用、游戏引擎与多媒体管线**：
   - Gift 不自带原生 GUI 框架、游戏引擎、音视频处理图或移动端 SDK 生态。其 Zone A/B/C 模型服务于确定性内核与可审计服务边界，而非 60 FPS 场景图或高频迭代的设计系统。
   - **更优替代**：Swift、Kotlin、TypeScript/React、C#，或拥有成熟图形与游戏生态的 C++/Rust。
3. **当下即要求 `1.0` ABI 稳定与庞大第三方包生态的生产系统（`v0.3.0` 现实）**：
   - 必须清醒认识当前成熟度：Gift 目前处于 **`v0.3.0`** 阶段。尽管 27-Crate Rust 2024 编译器/验证器工作区、12 个 Wall 2 域微内核、多目标后端以及 96+ 个 Lean 4 抽象模型（`0 sorry`、`0` 自定义公理）均已实现并通过测试，但 Gift 尚不具备 `crates.io` 或 npm 那样沉淀十年的公共包生态，端到端 `T3` 认证机器码提取也仍在推进中（所有未闭环缺口均透明记录于 [`OPEN_GAPS.md`](../../../../../OPEN_GAPS.md)）。
   - **更优替代**：若团队当下即需要长期 `1.0` 生态稳定性与开箱即用的海量第三方库，请选择 Rust、Go、Java/Kotlin 或 Ada/SPARK。
4. **无约束非线性科学探索与即兴 GPU 着色器研发**：
   - 任意非线性整数/实数算术（`QF_NIA` / `QF_NRA`）以及探索式深度学习模型训练超出可判定 SMT 验证边界。尽管 Gift 的 Zone C 端口可封装 CUDA/ONNX/BLAS、Zone A 可校验残差界或策略门禁，但在不变量尚不明确的科研探索期直接用 Gift 编写训练循环并无优势。
   - **更优替代**：Python/PyTorch、JAX、Julia 或 C++/CUDA——仅在生产部署前端按需加装一层轻量的 Gift Zone A 安全/预算气闸。
5. **需要处处手写指针算术、自定义分配器或内联汇编的裸机与内核开发**：
   - Gift 的**选择性控制**刻意将裸指针（`PtrInt`）、手动内存布局与 FFI 不安全接缝限制在 Zone C `port` 适配器内。如果你的整个项目本身就是操作系统内存管理器、手写 SIMD 内在函数库或裸机引导程序，裸指针是核心工作而非被隔离的边界，Gift 的安全护栏反而会束手束脚。
   - **更优替代**：Rust、Zig 或 C。

## 2. 何时 Gift 具有不可替代优势

Gift 专为“单次静默缺陷——整数溢出、浮点分币漂移、未校验外部载荷、租约泄漏或非确定性重试——即引发监管、资金或安全事故”的领域而生：

1. **金融清算、复式记账账本守恒与双时态企业系统**：
   - 定标精确 `Decimal<S>` 算术彻底消除二进制浮点漂移；内联 `always`/`keep`/`never` 守恒不变量（如 `sum_debits == sum_credits`、`available + held + committed == total_stock`）直接降级为可判定线性算术（`QF_LIA`）与 `GFC3-v1` 证明证书；`PersistedCPS`、单调 `OutboxFence` 派发与三方 `std.reconcile` Saga 在不新增语言关键字的前提下，使崩溃恢复与审计级双时态历史成为一等公民。
2. **协议解析器与安全边界（语言安全（LangSec））**：
   - 所有外部字节流进入 Zone C 时均强制包裹为粘性 `Untrusted<T>`，未经显式模式与域策略校验无法跨越至 Zone A/B 决策逻辑。结合有界 `within GasBudget(N)` 执行、fail-closed `GFCBOR1`/`GFC3-v1` 线格式编解码器以及 `#![forbid(unsafe_code)]` 的 Rust-0 极简可审计子集弹射，从根源消除解析器拒绝服务、内存破坏与混淆代理人漏洞。
3. **关键状态机与密码学常量时间内核**：
   - 编译器推导的 MVS-2a 线性重数（`q = 1`）无需 Rust 风格生命周期标注即可保证资源、库存预占与 DMA/缓冲租约（`BufLease<S, N>`）恰好消费一次——既不在早退路径泄漏，也不跨分支双重消费。无分支常量时间内核由 Wall 2 `gift-mk-crypto-ct` 微内核独立审计，Zone B 分布式逻辑则通过确定性仿真测试（DST）与 `GFTREC01` 逐比特重放加以锤炼。
4. **AI 辅助生成高可靠代码（零循环信任（Zero-Circular-Trust））**：
   - Gift 冻结的 21 关键字 LL(1) 语法（`0` 前瞻冲突）天然利于 LLM 一次通过率（pass@1），而双墙架构强制执行**零循环信任**：LLM（Wall 0）乃至编译器本身（Wall 1）均被视为*非受信任提议者*。唯有通过物理独立、零外部依赖的 Wall 2 `gift-verifier` 验真的产物才获得 `Proven` 证据——把 AI 生成代码从隐患转化为可机械审计的工程流水线。

## 3. 与 Rust / Dafny / Verus / SPARK Ada / Gleam 的诚实对比矩阵

下表中的每一种语言都是目标清晰、值得尊重的严肃工程工具。Gift 并不试图全面取代它们，而是占据设计帕累托前沿上的特定位置——以极小的独立证明检查 TCB 结合低认知负担的表层语法。

| 语言 | 证明可信基（TCB）与验证模型 | 学习曲线 | 生态成熟度 | 编译器实现与当前状态 |
| :--- | :--- | :--- | :--- | :--- |
| **Gift（`v0.3.0`）** | **极小隔离 Wall 2 TCB**：15 个 `#![no_std]`、零外部依赖 crate（`gift-tcb-core` + 12 个 `gift-mk-*` 微内核 + `gift-verdict-mux` + `gift-verifier`）独立检查 `GFC3-v1` 证明（`T0`/`T1`/`T2` 已激活；`T2.5`/`T3` 推进中）。 | **低至中等**：21 个冻结关键字、编译器推导 MVS-2a 值语义（无 `'a` 生命周期标注）、内联 `always`/`keep`/`never` 契约。 | **早期（`v0.3.0`）**：63 模块 `std.*` + Zone C Rust/FFI 端口 + `#![no_std]` Rust-0 弹射；尚无大型公共包仓库。 | **Rust 2024** 27-Crate 双墙工作区（[`ADR-076`](../../../../adr/ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md)），具备 4 层反重复造轮子隔离与永久 Rust 编译器（非自举，见 [`ADR-078`](../../../../adr/ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md)）。 |
| **Rust** | **仅类型与内存安全**（无内置 SMT 验证器；形式化证明需借助 Kani、Verus、Prusti 等外部工具）。 | **陡峭**：显式借用检查器、生命周期参数（`'a`）、`Pin`、异步 trait 与宏复杂度。 | **庞大且经生产千锤百炼**：`crates.io`、成熟工具链（`cargo`、`clippy`、`miri`）、广泛工业采用。 | 自举 **Rust**（`rustc` + LLVM / Cranelift）；坚如磐石的 `1.0`+ 稳定性。 |
| **Dafny** | **较大 TCB**：需信任完整 Dafny 编译器、Boogie 中间验证器与 Z3 SMT 求解器（无独立极小证明检查器）。 | **中至陡峭**：语法直观，但手写循环不变量、幽灵状态与动态框架需要较深证明经验。 | **细分专业领域**：在学术界与 AWS 定向验证组件中表现强劲；通用基础库生态较小。 | **C# / .NET** 编译器，可编译至 C#、Go、Java、JS、Python；验证工具链成熟。 |
| **Verus** | **较大 TCB**：需信任 `rustc`、Verus VIR 转换器与 Z3 SMT 求解器。 | **陡峭**：叠加了 Rust 所有权/生命周期体系与 Verus 幽灵模式、证明块及 SMT 触发器调优。 | **继承 Rust 生态**：可直接与现有 Rust crate 及系统代码库互操作。 | 与 `rustc` 紧耦合的 **Rust** 验证器；在已验证 OS 内核与分布式系统领域快速成熟。 |
| **SPARK Ada** | **工业级 TCB**：GNATprove + Why3 + Alt-Ergo/Z3/CVC5；具备面向 DO-178C / EN 50128 / ISO 26262 的商业工具鉴定资质。 | **中至陡峭**：严谨的 Ada/SPARK 子集、数据流分析与显式契约标注。 | **在强监管安全关键行业根基深厚**（航空航天、轨道交通、国防）；主流 Web/云原生领域占比小。 | **Ada / C++**（基于 GCC 的 GNAT）；数十年飞行级工业验证成熟度。 |
| **Gleam** | **仅可靠静态类型系统**（Hindley-Milner 类型推导，无 SMT/契约验证器）。 | **非常平缓**：语法小巧一致，认知负担极低。 | **稳步成长且务实**：与 Erlang/OTP（BEAM）及 JavaScript 生态无缝互操作。 | **Rust** 实现的编译器（`gleam`）；面向容错并发服务的简洁 `1.0`+ 生产稳定性。 |

**如何诚实地做技术选型**：
- 当下即需要极致系统性能、底层控制与完整 `crates.io` 生态且不要求形式化证明时，选 **Rust**。
- 已有关键 Rust 系统代码库（如存储引擎或微内核）并希望留在 Rust 内部做 SMT 验证时，选 **Verus**。
- 项目当下就需要 DO-178C DAL-A 或 SIL-4 监管工具鉴定时，选 **SPARK Ada**。
- 需要成熟的多目标独立算法或云授权引擎验证工作台时，选 **Dafny**。
- 需要平易近人、稳定高效的 BEAM 并发服务语言且不需要形式化证明开销时，选 **Gleam**。
- 当你需要**携证代码（Proof-Carrying Code）的业务、协议或安全关键内核**，同时希望拥有**极小独立证明检查 TCB**、免除生命周期标注税、内建确定性仿真测试（DST）并可干净弹射 Rust-0 接入现有 Rust 工作区时，选 **Gift**。

## 4. 五大数学与物理边界（诚实边界）

形式化验证证明的是代码与其所写数学规范的一致性（`code |= spec`）。它无法推翻可计算性理论、分布式系统不可能性定理或硬件物理规律。每一次 Gift 部署都显式承认以下五条不可消除的边界：

| 边界维度 | 基本定律 / 极限 | Gift 工程缓解措施 | 不可消除的残余风险 |
| :--- | :--- | :--- | :--- |
| **1. 不可判定性** | 停机问题、莱斯定理以及不可判定的非线性算术（`QF_NIA` / `QF_NRA`）。 | Zone A 将证明限制在可判定的 `QF_LIA`/八边形/EUF 片段；Wall 1 求解器执行确定性 `rlimit` 预算并对 `Unknown` 采取 fail-closed；`within GasBudget(N)` 约束循环；Zone B/C 采用 `DST` 与残差检验。 | 复杂非线性不变量无法自动判定；用户必须提供线性/区间包围、幽灵引理，或接受 `Dst`/`Trust` 证据层级。 |
| **2. 规范与意图鸿沟** | 证明 `code |= spec` 从不等于证明 `spec |= human_intent`（有漏洞或不完整的规范照样能通过验证）。 | 双反重言式见证（`w_sat` + `w_viol`）拒绝空真契约；简洁的 21 词契约最大化领域专家可审阅性；`DST` 与 `GFTREC01` 影子重放对照真实流量验证行为。 | 遗漏业务规则、错误物理模型或误解法律条文仍属于人类与规范层风险。 |
| **3. 外部预言机漂移** | 软件无法验证第三方银行、ERP、LLM、传感器或物理仓库的内部状态。 | 粘性 `Untrusted<T>` 入口污点门禁；固定模式契约金丝雀；三层 E2 `std.outbox` 幂等分级；三方 `std.reconcile` Saga；`SimLlm` 回归磁带。 | 语法合法但语义错误的外部 API 响应，或物理与数字账面偏差（如仓库实物失窃），仍需运营对账闭环。 |
| **4. 硬件、OS 与编译器信任根** | 软件证明无法阻挡 DRAM 位翻转、宇宙射线单粒子翻转、微架构侧信道（Spectre）或被攻陷的宿主机 OS/工具链。 | 物理独立的 Wall 2 `gift-verifier`（`#![no_std]`、`#![forbid(unsafe_code)]`、0 外部依赖）；三路差分编译（`UpqVm` / Cranelift / Rust-0）；可复现构建；`T2.5`/`T3` 机械提取路线图。 | 高保证部署仍依赖 ECC 内存、硬件远程证明、操作系统加固，以及持续收口 `T2.5`/`T3` 提取缺口。 |
| **5. 分布式不可能性** | CAP 定理、异步网络下的 FLP 共识不可能性以及两军问题。 | CALM 无协调单调分片与托管计数器；单调 `OutboxFence` 租约；`Outcome4` 显式 `Halt`/歧义升级；Jepsen 级 `SimRuntime` 分区/乱序 DST。 | 网络分区期间系统必须在暂时不可用（CP fail-closed）与有界分歧（AP）之间权衡；不透明非幂等调用的在途超时仍需人工或对账介入。 |

## 5. 交叉引用

- **信任边界与证明层级（`T0`–`T3`）**：[`TRUST_BOUNDARY.md`](../../../../../TRUST_BOUNDARY.md)
- **开放缺口与路线台账**：[`OPEN_GAPS.md`](../../../../../OPEN_GAPS.md)
- **语言哲学与选择性控制**：[`LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md`](../../../../concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md)
- **验证架构与证明矩阵**：[`VERIFICATION_AND_PROOF_MATRIX.md`](../../../../concepts/VERIFICATION_AND_PROOF_MATRIX.md)
- **Clean Spec v1.0 与 27-Crate 双墙架构**：[`ADR-076`](../../../../adr/ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md)
