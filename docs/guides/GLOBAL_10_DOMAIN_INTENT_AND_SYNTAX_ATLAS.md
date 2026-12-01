---
doc_id: GUIDE-ATLAS-10DOMAIN-01
title: 全球 10 大意图域、编译器自动推导与持续运行 LSP 全景指南
diataxis_quadrant: explanation
layer: Layer 1 (Authored Normative & Explanation)
status: active
date: 2026-11-27
---

# 全球 10 大意图域、编译器自动推导与持续运行 LSP 全景指南

> **文档定位（Diátaxis Explanation / Guide）**：本文位于正交四层信息架构的 **Layer 1 解释与方法论层**（参见 [`SPEC-INFO-02`](../spec/WORLD_STANDARD_DOCS_ARCHITECTURE.md) 与 [`GUIDE-EPISTEMOLOGY-01`](./DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md)），系统汇总 Gift 在全球 10 大互斥穷尽软件意图域上的 P-1 22 词语法压测结论、跨领域物理不可约维度与外部领地边界、编译器 8 类自动推导与安全默认值合约，以及持续运行 LSP 的实时联想与有界内存设计准则。本文不复写 Layer 0 机器契约或规范主表；所有冻结词表、语法产生式与数值总账以 [`SPEC-CONST-00`](../spec/00_CONSTITUTION_AND_NUMBERS.md)、[`tokens.json`](../spec/ref/tokens.json)、[`grammar.ebnf`](../spec/ref/grammar.ebnf)、[`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)、[`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) 及 [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 为唯一权威事实源。

## 1. 全球 10 大互斥穷尽意图域的 P-1 22 词压测总表与帕雷托裁决（+0 新关键字）

为检验 [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 所锁定的 **P-1 零重载 22 关键字表层**（`16` 全局关键字 `type`/`fn`/`port`/`unit`/`bind`/`always`/`keep`/`never`/`when`/`else`/`check`/`match`/`for`/`decide`/`true`/`false` + `4` 上下文关键字 `in`/`by`/`within`/`round` + `2` 循环作用域控制词 `break`/`continue`）是否具备跨行业通用表达完备性，本轮按软件工程全谱系划分为 **10 个互斥且穷尽（MECE）的意图域**，逐域施加真实生产负载压测，显式记录暴露的工程摩擦点，并依据统一词典序帕雷托框架（[`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)）与三方帕雷托化简裁决（[`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)）作出归属裁决。

### 1.1 10 大意图域压测总表

| 编号与意图域 | 核心领域意图与代表负载 | P-1 22 词原生表达映射 | 压测暴露的真实摩擦点 | 帕雷托归属裁决（+0 新关键字） |
| :--- | :--- | :--- | :--- | :--- |
| **D01 · 金融清结算、账本与风控** | 双分录借贷守恒、多币种托管清算、精确舍入与余数分摊、实时风控禁令（参见 `escrow_clearing_noether.gift`） | `unit USD` 名义货币与 `Decimal<C, S>`；`type Escrow { ... }` 封装账户状态；`always`/`keep(old(...))`/`never` 表达守恒与风控禁令；`round(e, mode)` 显式双参舍入；`within` 界定结算超时并返 `Outcome<T, E>` | 多方按比例分账时的最小货币单位余数归属；非线性费率乘积触及 `QF_NIA` 不可判定边界；跨币种汇率时效验证 | **Zone A 核 + `std.decimal`**：余数守恒由 `std.decimal` Hamilton 分摊库函数承担；非线性算术经 `HB-01`（[`ADR-060`](../adr/ADR-060_FE05_NARY_CONSERVATION_BITWIDTH_AND_QFNIA_HONESTY.md)）诚实降级或经 `by Path` 拆分引理；汇率来源经 `port` + `FxRate<C1, C2>` 见证接入。**+0 关键字**。 |
| **D02 · 分布式系统、共识与长事务编排** | 跨服务 Saga 编排、幂等 Outbox、租约围栏、网络分区恢复与确定性故障重放（参见 `workspace_governance.gift`） | `port` 声明远程 RPC/存储效应；`within 3s { ... }` 静态收敛为四态 `Outcome<T, E>`；`match` 穷尽处理 `Ok`/`Fail`/`Cancel`/`Halt`；`std.lease.with_lease` 管理线性租约；`for _ in 0..max_steps` 有界状态推进 | 网络超时落入 Belnap `UnknownDisconnect(⊥)` 时易诱发盲目重试或自动冲正；跨挂起 `port` 调用后的本地状态陈旧（TOCTOU） | **Zone B（`dist_m2`）+ 恢复格/DST**：`Outcome<T, E>` 静态禁止对 `Cancel`/`Halt` 绑定自动重试（`E-REC-FORBIDDEN-AUTO-RETRY`）；跨挂起自动衰减为 `StaleSnapshot<E>`；并发竞态由 `GFTREC01` 时间旅行回放闭环验证。**+0 关键字**。 |
| **D03 · AI Agent 编排与不可信推理护栏** | 多步工具调用编排、不可信模型输出校验、预算/步数上限控制、敏感信息防泄漏与人机协同审批（HITL） | `port` 封装外部 LLM/MCP 工具调用；模型返回强制包裹 `Untrusted<T>`（`Qual<T, Public, Untrusted>`）；`check ... else .Variant` 与 `always`/`never` 构成确定性策略闸门；`for cond by rank` 与 `within` 强制步数与时间上界；`decide("reason")` 承载未决审批空洞 | 提示注入导致不可信文本混入指令或日志；模型输出结构漂移；长程多轮工具调用陷入死循环或超支 | **Zone A 策略闸门 + Zone B 编排 + Zone C `port`**：安全乘积格 `Qual<T, C, I>` 静态阻断 `Secret<T>` 进入插值并强制 `Untrusted<T>::validate` 脱污；步数与经费预算由 `always` 与 `for` 静态封顶；外部推理引擎隔离于 Zone C。**+0 关键字**。 |
| **D04 · 嵌入式与硬实时控制** | 工业 PLC/飞控状态机、物理量纲守恒、无堆确定性周期调度、16 KiB 静态栈红线与外设总线交互 | `unit Meter`/`unit Second`/`unit Speed = Meter / Second` 承载 $\mathbb{Z}^7$ SI 量纲；`type Controller { ... }` 承载定长状态机；`for pat in xs` / `for cond by rank` 保证有界最坏执行时间（WCET）；`always` 守护控制输出物理限幅 | 裸硬件 MMIO 寄存器读写、中断向量表、DMA 环形缓冲与极低层位域操作涉及硬件副作用与 `unsafe` 内存映射 | **Zone A `#![no_std]` + Zone C HAL 隔离**：控制律与状态机编译为 `#![no_std]`、`#![forbid(unsafe_code)]` 且静态栈 $\le 16\ \text{KiB}$ 的 Rust-0 代码（[`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) §3.1）；MMIO/中断经 `port` 委托至 Zone C `embedded-hal`/`embassy-executor` 适配器。**+0 关键字**。 |
| **D05 · 游戏引擎状态机与实时图形管线** | 确定性帧同步逻辑（Lockstep）、实体状态机与碰撞规则、批量场景数据更新、GPU 渲染与着色器管线 | `type` 定义定长游戏世界快照与事件 ADT；`fn` 纯函数与 `<-`/`+=`/`-=` 局部跃迁保证逐比特确定性帧步进；`m[i, j]` 表达多维网格索引；`match` 穷尽处理输入事件；`always` 守护生命值/资源非负等玩法不变量 | 高密度实体组件系统（ECS）的缓存友好批处理、SIMD 物理碰撞求解、GPU 渲染管线与着色器编写（WGSL/HLSL/GLSL） | **Zone A 确定性玩法核 + Zone C 图形/物理引擎**：核心规则与帧同步状态机运行于 Zone A 双缓冲零分配内核；GPU 着色器、窗口系统与物理引擎留在外部原生生态，通过 `port` 接收渲染命令与输入帧。**+0 关键字**。 |
| **D06 · 前端 UI 与客户端状态同步** | 跨端表单同源校验、弱网幂等提交、乐观并发冲突合并与服务端事件流增量视图投影 | `type` 实体与 `always`/`keep` 律法作为唯一真源，编译期经 `GFI1` `SchemaWireManifest` 派生 Polyglot SDK 与 `< 16 KiB` `gift-client-wasm` 校验器；`StaleSnapshot<E>` 与 4 态 `OccHandle<E>` 表达乐观并发写句柄 | DOM/CSS 布局、动效、手势事件循环与宿主组件树（React/SwiftUI/Compose）高度异构且依赖平台原生渲染 | **四条边界生命线 + 宿主视图框架**：依据 [`SPEC-M6`](../spec/M6_UI_CLIENT_BOUNDARY_PASS5.md)，Gift 绝不重造 DOM/CSS/组件框架，仅输出强指纹 SDK、`< 16 KiB` 同源 Wasm 校验、`OccHandle<E>` 4 态恢复机与 Pass-5 DBSP $O(|\Delta|)$ 增量补丁。**+0 关键字**。 |
| **D07 · 系统内核、协议解析与密码学** | 二进制线协议无越界解析、独立证明核验内核（`wall2_gfc1_verifier.gift`）、常量时间密码学比较、零拷贝游标与内存隔离 | `type ByteCursor { buf: Bytes, pos: Int = 0, always ... }` 表达安全字节游标（`SH-6`）；依赖区间索引擦除（`SH-3`）实现零越界切片；`Qual<T, Secret, _>` 守护密钥与防侧信道常量时间流；`for` 保证协议解析线性停机 | 操作系统页表切换、内联汇编加密指令（AES-NI/SHA-NI）、裸指针 DMA 与内核态 `unsafe` 同步原语 | **Zone A 纯解析/核验核 + Zone C 系统原语**：协议解析、策略判定与 Wall 2 核验留在 `#![forbid(unsafe_code)]` Zone A；密码学常量时间底层复用 `subtle`/`sha2`/`blake3`，硬件指令与内核态 `unsafe` 严格隔离于 Zone C 防火墙外侧。**+0 关键字**。 |
| **D08 · 科学计算、定量仿真与高频交易（HFT）** | 量纲一致性数值模拟、确定性订单簿撮合、零堆分配微秒级热路径、双缓冲无回滚状态推进与回溯日志 | `unit` 实现编译期零开销 SI 量纲检错；`m[i, j]` 表达多维矩阵/网格读写；Zone A `&mut StepScratch` 双缓冲 ABI 与 `#[repr(C, align(64))]` 实现热路径零堆分配与防伪共享；Wall 2 证明擦除将受检算术降级为无分支 `wrapping_*` | IEEE-754 浮点稠密矩阵/张量运算（BLAS/CUDA）、非确定性浮点归约与高阶偏微分方程数值求解 | **Zone A 撮合/量纲控制核 + Zone C 算力内核**：HFT 订单簿撮合、风控与量纲编排运行于 Zone A 零分配 Rust-0 核；IEEE-754 全序值通过 `std.float.TotalF64` 显式构造，CUDA/BLAS/SIMD 极限数值内核通过 Zone C `NativeBackendKind` 适配。**+0 关键字**。 |
| **D09 · 企业 ERP、多级审批与合规工作流** | 多角色审批状态机、库存/财务单据守恒、行级权限（RLS）与可审计合规追溯、长期 Schema 演进 | `type` 有状态实体建模审批流与单据状态；`always`/`keep`/`never` 表达四眼原则、额度红线与状态单调性；`fn` 显式声明角色与权限前置条件；`giftc migrate` 依托 HoTT 双向透镜支持零停机 Schema 演进 | 运行期业务人员动态配置复杂规则、跨部门历史单据格式演进、复杂多表报表 SQL 聚合 | **Zone B 工作流核 + `RelPlan`/宿主配置**：核心审批不变量与状态迁移以 P-1 静态锁死；动态参数化策略作为受验数据输入（非动态代码执行）；复杂 OLAP 查询经 Zone C `sqlx` + `RelPlan` 参数化 RLS 下推执行。**+0 关键字**。 |
| **D10 · 形式化验证、SecOps 与基础设施即代码（IaC）** | 策略即代码（RBAC/ReBAC/零信任访问控制）、供应链能力预算审计、声明式资源收敛状态机与独立证书核验 | `always`/`never` 直接声明安全禁令与不变量（零德摩根取反）；`port` 与 `gift.toml [capabilities]` 强制传递能力子集律 $\text{Cap}(Q) \subseteq \text{Budget}(P)$；`by Path` 证据槽桥接外部高阶证明；`decide("reason")` 阻断未完成规约的证明伪升 | 交互式高阶数学证明策略脚本、异构公有云 API 的瞬态漂移调谐与一次性应急运维脚本 | **Zone A/B 策略核 + Lean 4 / Zone C 云适配器**：可自动判定策略与能力预算由 Gift 编译器与 Wall 2 闭环验证；高阶证明经 `by` 槽委托 Lean 4，云厂商 API 调用隔离于 Zone C 适配器，一次性运维脚本交由 Shell/Python。**+0 关键字**。 |

### 1.2 为何 10 域压测的统一帕雷托裁决为“+0 新关键字”

在 [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) 的两级词典序约束框架下，任何拟议新增关键字都必须同时满足硬约束 $V_1(L) = 0$（`OverloadEntropy(G) = 0` 且 0 冲突 LL(1) $k=1$）与全语料最小描述长度净收益（$\Delta L_{\text{total}}(G, \mathcal{C}) < 0$）。对上述 10 大意图域的逐一压测表明：

1. **零语法表达缺口**：10 大域中所有属于可验证工程意图的建模需求——代数记录与和类型、实体状态与单/双态不变式、直接禁令、物理量纲与名义货币、有界循环与良基停机、截止预算与四态恢复、外部效应边界与未决空洞——均已由 `16 + 4 + 2 = 22` 个零重载词元完整覆盖，并与 [`SPEC-M2`](../spec/M2_SYNTAX_CST_FMT.md) §5 的 `SH-1`–`SH-20` 自举验证修正集及 [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) §2 的 6 项零关键字三方化简（`S-1`–`S-6`）完全闭合。
2. **摩擦点的正交消解机制**：压测中暴露的全部真实摩擦点均不源于表层词元不足，而是严格归属于四类已有机制：（a）`std.*` 标准库组合子（如 `std.lease.with_lease`、`std.decimal`、`std.bounded`、`.rev()`/`.step()`/`.indexed()`）；（b）静态语义格与编译期门禁（`Outcome<T, E>`、`Qual<T, C, I>`、`StaleSnapshot<E>`、`HB-01`）；（c）Zone C `port` + `HostAdapterContract` 硬件/生态防火墙；（d）明确划归外部专用工具链的诚实非目标领地。因此，引入任何行业专属关键字均会在词典序下被现有 22 词设计严格支配。

## 2. 为什么无需按行业列举加语法：四个物理不可约维度与四块诚实放手的领地

传统语言演化史中反复出现一种结构性误区：每当面对一个新行业（金融、分布式、AI、嵌入式、安全运维），便向语言表层追加一组行业专有关键字（如 `transaction`、`workflow`、`agent`、`shader`、`policy`）。此类“按行业列举加语法”的做法违背正交基分解原则——行业标签只是表象组合，其底层对应的计算机科学与物理约束在数学上高度收敛。

### 2.1 四个跨领域物理不可约维度

跨上述 10 大意图域剥离行业术语后，任何需要人类显式声明、且编译器能够独立核验的工程意图，最终均投影至以下 **4 个两两正交、物理上不可再约简的核心维度**：

| 不可约维度 | 物理与数学本质 | 对应 P-1 表层与静态语义锚点 | 跨行业覆盖范例 |
| :--- | :--- | :--- | :--- |
| **维度一：纯值不变量与状态守恒** | 离散状态空间的合法子集约束、双态跃迁的守恒律（诺特定理式不变式）与构造即正确原子性 | `type`、`always`、`keep`（`old(...)` 精确足迹快照）、`never`、`SH-16` 构造门禁 | 金融双分录守恒（D01）、游戏资源非负（D05）、字节游标边界（D07）、ERP 审批单调性（D09）、SecOps 访问禁令（D10） |
| **维度二：物理量纲与有限时空界** | 物理世界的量纲齐次性（$\mathbb{Z}^7$ 阿贝尔群）、计算资源的有界停机（良基偏序）、确定性内存栈界与实时截止期限 | `unit`、`Decimal<C, S>`、`round`、`for pat in xs`、`for cond by rank`、`within Expr`、16 KiB 栈红线 | 货币币种隔离（D01）、AI 推理步数/预算封顶（D03）、嵌入式 SI 量纲与 WCET（D04）、HFT 零堆延迟（D08） |
| **维度三：外部副作用与污点边界** | 确定性纯计算核与非确定性外部世界之间的因果隔离、信息流保密性与完整性无干涉（IFC / TINI） | `port`、Zone A/B/C 三区隔离、扁平交换安全乘积格 `Qual<T, C, I>`（`Secret<T>`/`Untrusted<T>`）、`HostAdapterContract` | 外部支付网关（D01）、LLM 提示注入隔离（D03）、HAL/MMIO 防火墙（D04）、JWT 脱污与常量时间密码学（D07）、云 API 边界（D10） |
| **维度四：四态 `Outcome` 部分失败格** | 分布式与物理系统中由 FLP/CAP 与 Ashby 必要多样性下界决定的四类本质结果态及许可单调收缩律 | `Outcome<T, E>`（`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`）、`within`、许可收缩公理 $\text{Perm}(a \sqcup b) \subseteq \text{Perm}(a) \cap \text{Perm}(b)$ | 结算超时对账（D01）、Saga 分区与 Belnap 断连（D02）、工具调用取消（D03）、客户端弱网重试（D06） |

只要语言表层以零重载方式精确正交地覆写了这 4 个物理不可约维度，任意既有或未来新兴行业的核心逻辑均可通过正交组合直接表达，无需为行业名词追加新关键字。

### 2.2 诚实放手的四块外部领地

依据选择性控制公理与 [`GUIDE-EPISTEMOLOGY-01`](./DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md) §5 的谱系分工纪律，Gift 拒绝将自身膨胀为“包办一切的巨石语言”，而是明确划定并**诚实放手以下 4 块外部领地**，仅在边界处保留可审计、类型安全的接口契约：

1. **Lean 4 高阶数学定理证明与依赖类型元理论**
   - **放手原因**：受停机问题与 Rice 第一定律（[`Gift41_HaltingRiceDiagonalizationLaw1.lean`](../../proofs/lean4/Gift/Core/Gift41_HaltingRiceDiagonalizationLaw1.lean)）及高阶非线性算术不可判定性制约，将交互式策略语言与全依赖类型宇宙强行塞入工程语言表层，会破坏 LL(1) 流式解析与亚 50 ms 开发体验。
   - **边界接口**：Gift 专注全部可自动判定证明（类型/效应/MVS-2A/Maranget/16 KiB 栈/线性与有界算术 SMT + Wall 2）；超出自动判定边界的高阶定理与元理论经 `by Path` 证据槽外包至 Lean 4 核验，两者正交分工、互不膨胀。
2. **Shell / Python 一次性脏脚本与探索性胶水**
   - **放手原因**：一次性数据清洗、临时故障排查与探索性原型依赖动态弱类型与即时 REPL 试错，其核心诉求是“跳过静态完备性以换取分钟级一次性执行”，与 Gift“先锁契约与不变式再演化生产系统”的目标正交。
   - **边界接口**：探索期自由使用 Shell/Python；当脚本沉淀为长期运行的生产控制面、财务/审批核或安全策略时，再迁入 Gift 工程主干并享受静态验证与 `GFTREC01` 回放。
3. **React / SwiftUI / WGSL 客户端视图框架与图形着色器**
   - **放手原因**：浏览器 DOM/CSS 布局引擎、移动端原生声明式 UI（SwiftUI / Jetpack Compose）与 GPU 并行着色器（WGSL / HLSL / GLSL）具有高度平台特化的渲染管线与生态资产，重造视图层既违背轮子优先原则，又无助于后端核心正确性。
   - **边界接口**：依据 [`SPEC-M6`](../spec/M6_UI_CLIENT_BOUNDARY_PASS5.md)，Gift 通过 4 条生命线（Polyglot SDK 零漂移、`< 16 KiB` `gift-client-wasm` 同源校验、`StaleSnapshot<E>`/`OccHandle<E>` 4 态乐观并发、Pass-5 DBSP $O(|\Delta|)$ 增量视图补丁）与外部视图层衔接，着色器与渲染树完全交由原生框架。
4. **Zone C 硬件内核、CUDA / BLAS / SIMD 极限算力与裸 `unsafe` 算子**
   - **放手原因**：操作系统页表、裸机中断控制器、CUDA 核函数、BLAS/LAPACK 稠密矩阵及手写汇编微优化本质上依赖平台特化硬件语义与 `unsafe` 内存操作，强行在安全纯核内开放裸指针会彻底摧毁 `#![forbid(unsafe_code)]` 与确定性重放基线。
   - **边界接口**：全部极限算力与底层硬件算子隔离于 Zone C（[`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](../architecture/COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) §3.2 定义的 `RustCrate`/`CFfi`/`ZigFfi`/`InlineAsm`/`CudaKernel` 五类 `NativeBackendKind`），经 `port` 与 `HostAdapterContract`（强制 `catch_unwind` 脱敏 Panic 防火墙、零裸指针表层 ABI、`Untrusted<T>::validate` 脱污见证）安全接入。

## 3. 编译器全部 8 类自动推导与安全默认值合约表

在“人只控制必要意图（Selective Control）”的架构范式下，表层 22 词的极简性并非以牺牲底层性能、内存安全或分布式可靠性为代价，而是通过将 8 类纯机械、可确定性求解的工程决策全面下沉至单主干编译器（[`SINGLE_SPINE_COMPILER_SPEC.md`](../architecture/SINGLE_SPINE_COMPILER_SPEC.md)）与装配根（[`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md)）来实现。

每类自动推导均遵循**确定性算法、可审计输出与失效封闭（Fail-Closed）安全默认值**三项合约：

| 编号与自动推导/默认值类别 | 人类免写机械样板 | 编译器确定性推导机制与复杂度/触发条件 | 安全默认值与失效封闭（Fail-Closed）行为 | 权威规范与实现锚点 |
| :--- | :--- | :--- | :--- | :--- |
| **1. 局部变量类型推导** | 零 `let` 关键字，函数体内免写冗余局部类型标注 | Stage 3 采用双向 Rank-1 Hindley-Milner 类型推导结合路径压缩并查集与确定性 `BTreeMap` 符号表（$O(N \log N)$）；同时配合 `FE-04` 边界防火墙要求公开签名显式标注，将类型错误传播半径严格锁死为 `1`。 | 无法唯一确定类型时（如无上下文约束的空映射 `[:]` 或空列表 `[]`）绝不隐式猜测为 `Any`/动态类型，立即失效封闭报错并提示显式局部标注；函数返回值强制标注 `#[must_use]`。 | [`SPEC-M4`](../spec/M4_SEMANTICS_TYPES_PROOFS.md) §1；[`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](../architecture/COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) §1.2 |
| **2. MVS-2A / NLL 借用与 `Copy` 自动推导** | 零 `&`/`&mut`、零 `'a` 生命周期标注、零手工 `.clone()` | 基于 MVS-2A 非词法生命周期（NLL）与 CFG 活性工作表分析：所有只读非 `Copy` 形参自动重写为零拷贝借用（`String` $\to$ `&str`、`Vec<T>` $\to$ `&[T]`、`T` $\to$ `&T`）；唯一所有权下的 `<-`/`+=`/`-=` 经 Perceus 原地复用；递归定长值类型且未超寄存器阈值时自动闭包派生 `Copy` 按值传参。 | 默认按不可变借用与纯值语义处理，严禁外部只读入参被修改（违反报 `E-MUT-EXTERNAL-PARAM-FORBIDDEN`）；无法证明唯一所有权时安全退化为显式值复制而非引入悬垂引用或 `unsafe`。 | [`SPEC-M2`](../spec/M2_SYNTAX_CST_FMT.md) `SH-1`/`SH-7`；[`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](../architecture/COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) §2.3 |
| **3. 零填充对齐布局与 16 KiB 静态栈分配** | 零手工字段重排、零缓存行填充宏、零手工栈帧预算 | 发射器按自然对齐 $\text{align}(T)$（16 B $\to$ 8 B $\to$ 4 B $\to$ 2 B $\to$ 1 B）严格降序重排纯值字段（同对齐按声明序稳定保序）；所有状态机结构体自动标注 `#[repr(C)]` 与 `#[repr(align(64))]`；Zone A 默认采用 `&mut StepScratch` 双缓冲零堆分配 ABI，并按 32 位指针模型（`PTR=4`）执行传递调用图静态栈界估算。 | Zone A 默认零堆分配且静态栈界硬限 `<= 16,384` B；一旦超限（`ERR_MEM_STACK_EXCEEDED`）、检出静态调用环（`ERR_MEM_STACK_CYCLE`）或热路径出现堆分配原语（8 项质量门禁 `10,000 bps`），立即阻断发射。 | [`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](../architecture/COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) §2.2/§2.5；[`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) §3.1 |
| **4. `_private` 词法可见性推导** | 零 `pub` 关键字，免写重复模块访问修饰符 | 词法与作用域阶段直接依据标识符首字符构建四级可见性格 `private ⊏ pkg ⊏ workspace ⊏ public`：前导 `_UpperIdent`/`_LowerIdent` 归类为 `private`（仅本模块及同目录伴生 `*.test.gift`/`*.dst.gift` 白盒可见）；无前导 `_` 默认 `pkg`；跨包导出统一收口于 `gift.toml [exports]`。 | 默认最小暴露面（不自动导出至外部包）；跨模块访问 `_` 项静态拒止（`E-VIS-PRIVATE`），公开签名泄露私有类型静态拒止（`E-VIS-ESCAPE`），发布构建物理剔除 `*.test.gift`/`*.dst.gift`。 | [`SPEC-M3`](../spec/M3_SCOPE_MODULE_EDITION.md) §1–§2 |
| **5. 零染色（Colorless）异步与持久 CPS 降级** | 零 `async`/`await` 函数染色、零手工检查点状态机 | Stage 3 经由 Rémy 代数效应行推理静态判定每个调用路径是否触及可挂起 `port`；仅对含挂起效应的 Zone B 路径自动降级为可崩溃恢复的 `PersistedCps<S>` 状态机，并在跨挂起边界自动将实体绑定衰减为只读 `StaleSnapshot<E>`。 | 纯 Zone A 路径默认零状态机、零异步运行时（`.gift-build/Cargo.toml` 零 `tokio`）；跨挂起盲写静态拒绝（`E-TYP-STALE-AFTER-SUSPEND`）；所有外部效应受 `within` 与四态 `Outcome<T, E>` 封界。 | [`SPEC-M4`](../spec/M4_SEMANTICS_TYPES_PROOFS.md) §2.4；[`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) §1.4 |
| **6. Wall 2 证明驱动的检查擦除** | 零 `unsafe`、`get_unchecked` 或手工溢出位运算 | Stage 6 接收 Stage 5 独立 Wall 2 签发的 `VerifiedRange { var, min, max, proof_cert_id }`，以无损 `i128` 区间算术判定 `[L, U] ⊆ [i64::MIN, i64::MAX]` 且非倒置时，将受检算术降级为无分支 `wrapping_add`/`sub`/`mul`（内联 `proof_cert_id` 审计注释），并擦除已证索引边界检查与 `old(...)` 快照。 | 严格维持 `#![forbid(unsafe_code)]`；若缺乏 Wall 2 证书、区间越界或 `i128` 边界计算溢出，失效封闭保留 `checked_*` 受检算术与运行期守卫，绝不凭启发式猜测擦除检查。 | [`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](../architecture/COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) §2.1；[`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](../spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md) |
| **7. 三层自动 SMT 证明与 Assume-Guarantee 摘要** | 零手工证明策略样板，免去跨模块全程序单块公式构造 | Tier 1（微秒级内置区间/八角形/线性守恒核）$\to$ Tier 2（毫秒级常驻 `z3`/`cvc5` Portfolio 进程池，锁定 `random_seed = 0` 并提取 Alethe 证明与 MARCO MUS 极小反例）$\to$ Tier 3（离线深度核验并转 `GFC1 v2` 交独立 Wall 2 复核）；模块边界自动抽取 `(Assume, Guarantee)` 摘要并哈希入 `GFI1` `proof_hash`。 | 外部求解器物理隔离于 Tier 0 TCB 之外并受硬超时/内存上限截断；非线性不可判定（`QF_NIA`、`HB-01`）或超预算时失效封闭返回 `SmtQueryResult::Unknown` / `E-VER-*`，无条件拒绝 `GfcRule::TrustHole` 与证据伪升（`E-VER-PROOF-LAUNDERING`）。 | [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) §3.3；[`SPEC-M4`](../spec/M4_SEMANTICS_TYPES_PROOFS.md) §3–§4 |
| **8. 单一装配根与 34 项 `One-Best-Default` 轮子绑定** | 零手写底层 `Cargo.toml` 依赖矩阵、零生态选型分裂 | 业务代码仅面向抽象 `port` 与 `std.*`；未在 `gift.toml [bind]` 显式覆写的 34 项通用基础设施域自动继承 `One-Best-Default` 默认最优轮子（24 项工作区物理锁定 `[Locked-24]` + 10 项扩展宿主/工具链 `[Ext-10]`）；经编译期 Coherence 唯一性门禁、单版本 MVS 菱形隔离与效应驱动特性裁剪单向生成隐藏 `.gift-build/Cargo.toml`。 | 全部外部 Crate 强制 `default-features = false` 并按静态效应行最小注入；禁止孤儿覆写（`E-COH-*`）、禁止 `build.rs` 任意代码执行（`ERR_PKG_RCE_FORBIDDEN`）、超能力预算即阻断（`E-CAP-BUDGET-EXCEEDED`），Zone C 轮子强制经 `catch_unwind` 防火墙与 `Untrusted<T>` 隔离。 | [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) §1；[`WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md`](../architecture/WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md) §2 |

## 4. 持续运行 LSP 实时联想与低延迟编辑设计准则

在大型多文件工作区中，语言服务器（[`crates/gift-cli/src/lsp/server.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-cli/src/lsp/server/mod.rs)，协议规范见 [`SPEC-M5`](../spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md)、[`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) §2 与 [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) §3.2）不是一次性批处理程序，而是需要持续运行数小时乃至数日、并在高频击键与未闭合语法态下稳定维持亚 50 ms 交互响应的常驻增量引擎。其核心架构建立在三项相互咬合的设计准则之上。

### 4.1 锚点关键字与 `{}` 平衡块错误恢复

1. **利用 P-1 零重载锚点实现 $O(N)$ 线性同步**：由于 Gift 物理移除 `;` 终结符与缩进敏感块，全语言唯一采用 `{ ... }` 块定界且顶层构造严格由 5 个零重载关键字（`type`、`fn`、`port`、`unit`、`bind`）引导，词法与语法器（[`error_recovering_cst.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/frontend/error_recovering_cst.rs)）在遭遇任意不完整输入时均不回溯、不崩溃（0-panic），而是构建 `rowan` 红绿无损 CST 并向前线性同步至最近的顶层锚点关键字、实体内部子句锚点（`always`、`keep`、`never`、`fn`）或闭合 `}`。
2. **`{}` 嵌套平衡隔离单函数体错误**：在块级解析中，恢复器维护显式 `{` / `}` 嵌套深度计数器与最大递归深度兜底阈值；单个正在编辑中的未闭合表达式或残缺 `match`/`when` 分支被严格限定在当前 `{ ... }` 作用域内部作为 `ErrorNode` 包裹，绝不级联破坏同一文件后续函数或类型的符号抽取（`recovered_symbols`），确保文件下半区的跳转定义、悬停提示与内联提示持续有效。
3. **事务快照隔离（Last-Known-Good Preservation）**：依据 [`SpineIncrementalSession::check_workspace_incremental`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/stages/spine_incremental_salsa_bridge.rs)，每次编辑试算均在克隆快照 `next_db` 上执行；若当前文件尚处于语法残缺状态，LSP 仅发布局部恢复诊断与修复建议，**严禁**破坏最近一次通过类型/效应检查的基准语义状态 `last_report`，从而保证正在输入的表达式仍可查询到完整的模块导出签名与实体字段表。

### 4.2 `.` 与 `else .` 精确类型驱动补全

1. **`.` 成员、纯值方法与路径补全**：当光标紧随 `.` 触发联想时，LSP 结合无损 CST 的残缺接收者节点与 `last_report` 的局部类型环境，执行确定性类型过滤而非全局词袋模糊匹配：
   - **字段与可见性精确过滤**：若接收者为记录或有状态实体 `type T`，列出其公开字段；若光标位于 `T` 定义模块或其同目录伴生测试文件（`*.test.gift` / `*.dst.gift`）内，同时补全前导 `_` 私有字段，跨模块则严格隐藏。
   - **100% 纯值方法与标准库组合子**：仅呈现合法的纯值方法与容器组合子（含 [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) `S-6` 冻结的 `.rev()`、`.step()`、`.indexed()` 及 `.all(...)`/`.any(...)`/`.map_err(...)`），并在候选详情中直接标注返回类型与效应行；由于全语言不设可变方法，补全列表天然排除一切隐式变异噪音。
   - **端口与模块路径联想**：当接收者为 `port` 实例或 `bind` 模块路径前缀时，仅列出该边界声明的合法操作或可见导出符号，杜绝未声明效应穿透。
2. **`else .` 与 `else` 期望类型收窄补全**：利用 LL(1) 预测表在 `else` 关键字后的精确句法归属，将补全空间按期望类型（Expected Type）硬性收窄：
   - **`check c else .Variant` 精确错误变体联想（[`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) `S-2`）**：当用户在守卫语句 `check cond else .` 键入点号时，LSP 依据当前外层函数签名中的返回错误和类型（`Result<_, E>` 或 `Outcome<_, E>`）瞬时枚举全部合法错误构造变体及其载荷参数骨架，零无关候选项；在 `check cond else { ... }` 块上下文中，则仅优先推荐静态类型为 `Never`（$\bot$）的合法发散构造（`Err(...)?`、`Fail(...)?`、`Cancel?`、`Halt?`、循环内 `break`/`continue`、`decide("reason")`），静态避免推荐会触发 `E-TYP-GUARD-MUST-BE-NEVER` 的非发散值。
   - **值级 `when ... else` 对称类型补全**：在值级 `when` 的 `else` 分支中，LSP 直接读取对称 `then` 分支推导出的目标类型 $T$：若 $T$ 为和类型 ADT 或标准四态恢复格 `Outcome<T, E>` / `Result<T, E>` / `Option<T>`，优先将目标类型的合法构造变体（如 `Ok`、`Fail`、`Cancel`、`Halt`）与同类型局部变量置顶；若位于 `match` 分支内，则同步结合 Maranget 模式矩阵提示尚未覆盖的缺失变体，辅助单次击键闭合穷尽性。

### 4.3 持续运行下的有界内存淘汰与早停隔离

为杜绝常驻 LSP 进程在长周期编辑会话中发生内存单调膨胀或后台求解器失控，服务端执行三层有界资源治理：

1. **函数体级 `GFI1 v2` 四哈希 Early-Cutoff**：每次增量编辑仅重新计算当前文件的 `ast_hash`、`sig_hash`、`effect_hash` 与 `proof_hash`。当仅修改函数体内部实现时，后三项接口指纹保持不变，Salsa 增量图立即在模块边界触发 Early-Cutoff，所有下游传递依赖模块的重检与重证明数量严格为 `0`，从源头削减内存分配与 CPU 峰值。
2. **分层有界缓存与确定性淘汰（Bounded Eviction）**：
   - **冷文件重型 IR 回收**：对已收到 `textDocument/didClose` 或超过活跃窗口未编辑的后台模块，采用有界容量 LRU / 修订代际策略主动淘汰重型无损 CST、HIR/MIR Arena 与中间诊断快照，仅常驻体积紧凑的 `GFI1` 接口摘要与符号表，确保多万行工作区的常驻内存随“活跃编辑文件数”而非“历史编辑总次数”有界收敛。
   - **Phase 1 / Phase 2 算力分层**：击键热路径仅运行无 SMT 的 Phase 1（词法/CST/类型/效应/MVS-2A，亚 50 ms）；Tier 2 外部 SMT 证明搜索异步解耦于独立常驻进程池（`z3`/`cvc5`），每个工作进程强制绑定 `memory_limit_mb`、`timeout_ms` 与并发槽位上限，触发上限立即终止并干净重启，防止求解器堆碎片累积。
3. **修订版本号即时取消（Revision-Based Cancellation）**：每次 `textDocument/didChange` 单调递增文档修订号，立即向在途的旧修订增量检查与异步 SMT 查询广播取消信号，避免陈旧击键任务堆积占用队列与内存。

## 5. 知识图谱关联边

- `[complements]` $\to$ [`GUIDE-EPISTEMOLOGY-01`](./DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md)
- `[grounded_in]` $\to$ [`SPEC-CONST-00`](../spec/00_CONSTITUTION_AND_NUMBERS.md)
- `[grounded_in]` $\to$ [`ADR-060`](../adr/ADR-060_FE05_NARY_CONSERVATION_BITWIDTH_AND_QFNIA_HONESTY.md)
- `[grounded_in]` $\to$ [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)
- `[grounded_in]` $\to$ [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)
- `[grounded_in]` $\to$ [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)
- `[references]` $\to$ [`SPEC-INFO-02`](../spec/WORLD_STANDARD_DOCS_ARCHITECTURE.md)
- `[references]` $\to$ [`SPEC-M2`](../spec/M2_SYNTAX_CST_FMT.md)
- `[references]` $\to$ [`SPEC-M3`](../spec/M3_SCOPE_MODULE_EDITION.md)
- `[references]` $\to$ [`SPEC-M4`](../spec/M4_SEMANTICS_TYPES_PROOFS.md)
- `[references]` $\to$ [`SPEC-M5`](../spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md)
- `[references]` $\to$ [`SPEC-M6`](../spec/M6_UI_CLIENT_BOUNDARY_PASS5.md)
- `[references]` $\to$ [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](../spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)
- `[references]` $\to$ [`tokens.json`](../spec/ref/tokens.json)
- `[references]` $\to$ [`grammar.ebnf`](../spec/ref/grammar.ebnf)
- `[references]` $\to$ [`SINGLE_SPINE_COMPILER_SPEC.md`](../architecture/SINGLE_SPINE_COMPILER_SPEC.md)
- `[references]` $\to$ [`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](../architecture/COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md)
- `[references]` $\to$ [`WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md`](../architecture/WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md)
- `[references]` $\to$ [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md)
- `[references]` $\to$ [`Gift41_HaltingRiceDiagonalizationLaw1.lean`](../../proofs/lean4/Gift/Core/Gift41_HaltingRiceDiagonalizationLaw1.lean)
- `[references]` $\to$ [`error_recovering_cst.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/frontend/error_recovering_cst.rs)
- `[references]` $\to$ [`spine_incremental_salsa_bridge.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/stages/spine_incremental_salsa_bridge.rs)
- `[references]` $\to$ [`server.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-cli/src/lsp/server/mod.rs)
