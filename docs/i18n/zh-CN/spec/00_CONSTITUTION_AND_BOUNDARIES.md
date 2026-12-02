> **语言**: [English](../../../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) | **简体中文**
> *注：本文为英文规范性原件的非规范性简体中文参考译本；如有语义歧义，一律以英文规范性原件为准。*

# 00 · Gift Core v1.0 宪法、三层边界与不可突破硬墙

| 元数据项 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-CLEAN-SPEC-00` |
| **规范版本** | `Gift Core v1.0`（Clean Spec v1.0 唯一单一事实源 SSOT） |
| **规范状态** | `Normative`（最高规范效力的宪法性文档；全集 `01`–`09` 号文档与机器契约 `MUST` 与本文档保持零漂移一致） |
| **规范用语** | 本文档中的 `MUST`、`MUST NOT`、`REQUIRED`、`SHALL`、`SHALL NOT`、`SHOULD`、`SHOULD NOT`、`MAY` 按 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 解释 |

## 1. 核心哲学：Selective Control 与最小描述长度

Gift Core v1.0 以 **Selective Control（选择性控制）** 为最高设计原则：

1. **人类控制意图，编译器承担机械细节**：开发者 `MUST` 仅声明不可由机器自动推导的业务与安全意图（领域数据结构、状态迁移、不变量 `always`/`keep`/`never`、守恒律、信任域与 `port` 边界）；所有可机械化推导的系统工程细节（所有权与生命周期分析、MVS-2A 原位复用与写时复制、自动机器位宽与稳定线缆标签合成、区间与边界证明擦除、缓存行结构体布局、持久续体状态机切分、协调屏障插入、验证条件生成与求解器编排）均 `MUST` 下沉至编译器与验证后端（详参见 [`docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md`](../docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md)）。
2. **最小描述长度原则（MDL）**：表面语言的每一项语法或词法构造均 `MUST` 满足最小描述长度约束：
   $$\Delta L(G) + \Delta \sum_{p \in \mathcal{P}} L(p \mid G) < 0$$
   其中 $L(G)$ 为语法与规则集描述长度，$L(p \mid G)$ 为典型程序在该语法下的编码长度。任何仅为局部语法糖而引入、导致词汇熵上升或破坏 `LL(1)` 单遍确定性解析的扩展，`MUST NOT` 纳入核心语言。
3. **编译器本体零神经网络宪法（`zero_ai_inside_compiler = true`）**：编译器前端、类型/效应推断、IR、求解器、优化器、后端与 Wall 2 内部严禁包含任何神经网络权重或概率采样器；外部 AI/LLM 严格隔离于 `Wall 0`，仅经 `giftc mcp` 与语法掩码交互并受 Wall 2 零信任重验。
4. **零隐式控制税**：在核心决定域（$Z_A$）与受控编排域（$Z_B$）内，语言 `MUST NOT` 要求开发者手工标注生命周期参数、异步函数颜色或过程宏样板。所有被编译器吸收的底层机制均 `MUST` 受第 7 节“可观测性对称律”约束，保持完全可投影、可审查与可门控。

## 2. 4+1 正交母代数：$\lambda_{\text{GUA}}$

Gift Core v1.0 拒绝以零散特性补丁堆砌语言语义。全部 21 词表面语法经确定性去糖后，均 `MUST` 归约至由 **4 个正交计算维度 + 1 个世界边界代数** 构成的最小封闭母代数 $\lambda_{\text{GUA}}$（Gift Unified Algebra）：

| 维度 | 代数名称 | 数学结构 | 统一替代的传统补丁 |
| :--- | :--- | :--- | :--- |
| **D1** | 数据与精化代数 | 乘积/和代数数据类型 + 基数/重数半环 + 可判定精化谓词格（`QF_IDL` / 打包 Octagon / `EUF` / 2-Rule ADT / 物理 `unit` 量纲代数） | 割裂的空值检查、独立数组越界补丁、无单位数值混用 |
| **D2** | 资源、所有权与成本代数 | 静态值语义（MVS-2A）+ 三态单调 Perceus 原位复用 + 严格线性资源（$\Box_1$）与零 `Pin` `BufLease` + 静态成本界（`within` / AARA） | 手工生命周期标注、运行时 GC 停顿、`Pin` 自引用复杂性、未受控资源泄漏 |
| **D3** | 效果、失败与并发代数 | 一阶 `port` 效应行 + 四态结果代数（`Outcome4`: `OK`/`FAIL`/`CANCEL`/`HALT`）+ 5 轴挂起安全负能力格（Tier 2 `profile-distributed-ops` 挂载 CALM 与 Timed Affine MPST） | 异步函数染色、隐式异常逃逸、跨挂起点状态撕裂、无超时分布式死锁 |
| **D4** | 契约、证据与演化代数 | `always`/`keep`/`never`/`check` 契约 + 反洗白证据格（`Proven > Dst > Trust`）+ `#N` 永久线缆标签与 `#k: _` 墓碑演化法则 | 注释型文档契约、不可验证测试断言、停机式模式迁移 |
| **+1** | 世界与信任域边界代数 | 四元 `ZoneTag` 格（$Z_A \le_{\text{dep}} Z_B \le_{\text{dep}} Z_{C\text{-Safe}} \le_{\text{dep}} Z_{C\text{-UnsafeFFI}}$ 依赖投影、4D 乘积反链 $\mathcal{L}_{\text{Zone}}$ 与 `PolyZone` 参数多态）+ 五道语义反滑坡门控（`GATE-Z1`–`GATE-Z5`）+ `Untrusted<T>` + `Secret<T>` + 外部副作用三态对账边界 | 隐式不安全 FFI 信任穿透、明文机密日志泄漏、静默网络重试双扣 |

$\lambda_{\text{GUA}}$ 的编译与验证管线遵循单向语义保持链：

$$\text{21-Word LL(1) Surface} \xrightarrow{\text{desugar}} \text{GPQ-SSA } (\lambda_{\text{GUA}}) \xrightarrow{\text{Wall 1 (0 TCB)}} \begin{cases} \text{GFC3-v1 Raw Cert} \xrightarrow{\text{Wall 2 (4-Tier Microkernel)}} \text{ProfileVerdict} \\ \text{0-rustc Direct-IR Backends (6 Lanes)} \end{cases}$$

## 3. Tier 0 / Tier 1 / Tier 2 三层治理红线与 12+4 学习曲线预算

为防止语言随生态演进发生词汇膨胀与语义腐化，Gift Core v1.0 实施严格的三层治理架构：

### 3.1 三层治理红线

| 层级 | 管辖范围 | 演进与变更红线（RFC-2119） |
| :--- | :--- | :--- |
| **Tier 0 · 不可变核心语言层** | 21 词冻结文法（17 全局 + 2 上下文 + 2 循环）、$\lambda_{\text{GUA}}$ 核心演算、四元 `ZoneTag` 隔离与 `GATE-Z1`–`GATE-Z5` 门控法则、5 轴负能力格、16B `UpqNode`、5 个纯值 `by` 协议（`Eq, Ord, Hash, Debug, Codec`）、4 条永久冻结二进制 ABI 接缝（`ABI-S1`–`ABI-S4`）、`gift-tcb-core`（`<= 2,000 SLOC`） | 在 v1.x 周期内 `MUST NOT` 破坏向后兼容或新增任何词法关键字；人类学习曲线预算严格锁定为 **12 核心概念 + 4 边界概念 = 16 个学习概念** |
| **Tier 1 · 标准库与工程工具链层** | `std.*` 商用免费轮子封装（`< 3,000 LOC` 基础设施胶水）、`gift fmt`/`doc`/`lint`/`test`/`fix`/`lsp`/`pkg`、Salsa 2022 增量引擎、12 个独立领域微核与 `gift-verdict-mux`、`GFCAS2-Pkg`/`Build` | 新能力 `MUST` 优先以库类型、`port` 签名或内置 `by` 协议提供；`MUST NOT` 引入 `@` 注解、`;`、宏系统、`build.rs` 或 `rustc` 主路径依赖 |
| **Tier 2 · 6 个正交垂直扩展 Profile** | `profile-embedded`（`port Mmio` + RTIC/SRP）、`profile-compute`（VLA-SIMD + GPU SPIR-V/WGSL）、`profile-hw-isolation`（`MPK+Seccomp` / `CHERI`）、`profile-distributed-ops`（`EpochLens` 热升级 + `Wasm-Det` 冷排空）、`profile-superopt-fuzz`（离线 `egglog` + `GpqCovPass`/`LibAFL`）、`profile-crypto-ct`（`Direct CT` + `Wall 2C v2`） | `MUST` 仅通过 `ABI-S1`–`ABI-S4` 冻结二进制接缝与按需微核插拔挂载；`MUST NOT` 污染 Tier 0 语法、语义或默认 TCB，且 `MUST` 遵守开源许可白名单 |

> **命名消歧约定**：本节定义的 `Tier 0/1/2` 专指**语言演进治理层级**；`06` 号规范中的 Wall 1 求解分级（Solver Tier 1–3）与 Wall 2 微核分层（TCB Tier 0–3），以及 `08` 号规范中的 FFI 隔离分级，均带有明确前缀语境，互不混用。二进制核心扩展接缝统一命名空间为 **`ABI-S1`–`ABI-S4`**，语义反滑坡隔离门控统一命名空间为 **`GATE-Z1`–`GATE-Z5`**，彻底消除历史文档中 `S1`–`S4` 与 `S1`–`S5` 的同名歧义。

### 3.2 12+4 人类学习曲线概念预算与 21 词冻结词表分工

为避免混淆“学习概念数量”与“词法保留字数量”，本宪法明确区分两项独立硬预算：

1. **12+4 = 16 个学习曲线概念预算**：
   - **12 个核心编程概念**：模块导入与绑定（`bind`）、代数类型与线缆演化（`type`/`#N`）、函数与管道（`fn`/`|>`）、模式匹配与条件（`when`/`else`/`match`）、有界迭代与早退（`for`/`in`/`break`/`continue`）、值语义与原位复用（MVS-2A）、错误与四态结果（`?`/`??`/`Outcome4`）、显式定宽算术与 `unit` 量纲、一阶效应接口（`port`）、封闭协议派生（`by`）、泛型与调用点 `.<T>`、结构化并发与零 `Pin` 异步。
   - **4 个边界与验证概念**：3-Zone 选择性隔离（`ZoneA`/`ZoneB`/`ZoneC-Safe`/`ZoneC-UnsafeFFI` + `PolyZone`）、意图契约（`always`/`keep`/`never`/`check`）、资源/时间预算域（`within`）与未决决策洞（`decide`）。
2. **21 词冻结词法词表（详见 `01_LEXER_GRAMMAR_21WORD_AND_FMT.md`）**：
   - **17 个全局保留字**：`type`, `fn`, `port`, `unit`, `bind`, `always`, `keep`, `never`, `when`, `else`, `check`, `match`, `for`, `decide`, `true`, `false`, `within`。
   - **2 个上下文关键字**：`in`, `by`。
   - **2 个循环域关键字**：`break`, `continue`。
   - **永久零表面债务**：0 `@`、0 `;`、0 `/* */`（仅 `//`/`///`/`//!`）、0 `?.`、0 `unsafe`、0 `defer`、0 `var`/`let`/`mut`、0 `spec`/`forbid`、0 `use`/`pub`/`mod`/`export`、0 `as`/`round`、0 `usize`/`isize`、0 宏系统、0 通配导入 `*`。

## 4. 四元 `ZoneTag` 格、Zone C 双子域切分与双命名空间接缝宪法

### 4.1 两条正交序：依赖投影（$\le_{\text{dep}}$）与四维乘积反链（$\mathcal{L}_{\text{Zone}}$）

Gift Core v1.0 明确区分**代码调用依赖投影**与**四维安全权限反链**，严禁以无下标的单维符号混同计算表达力与权限升级：

1. **调用依赖与计算表达力投影序（$\le_{\text{dep}}$）**：
   $$Z_A \le_{\text{dep}} Z_B \le_{\text{dep}} Z_{C\text{-Safe}} \le_{\text{dep}} Z_{C\text{-UnsafeFFI}}$$
   直接非 `port` 调用 `MUST` 满足 $\text{callee} \le_{\text{dep}} \text{caller}$；$Z_B \to Z_C$ 跨区调用 `MUST` 仅经显式声明的 `port` 效应与 `ZoneBridge` 边界通行。
2. **四维乘积格三元反链（$\mathcal{L}_{\text{Zone}}$）**：在四维乘积偏序 $\mathcal{L}_{\text{Zone}} = (\text{Compute} \times \text{Sovereignty} \times \text{Verification} \times \text{BlastRadius})$ 中，三个逻辑执行区 $(Z_A, Z_B, Z_C)$ 构成**两两不可比的三元反链**——虽然计算表达力满足 $Z_A \prec_{\text{comp}} Z_B \prec_{\text{comp}} Z_C$，但主权能力所有权（`linear Cap`）、静态验证置信度（`EvidenceLevel`）与不可逆爆炸半径收敛性均严格反向满足 $Z_C \prec Z_B \prec Z_A$。因此 $Z_C$ 绝非“更高特权区”，而是“零主权受控外围区”。
3. **四元 `ZoneTag` 编码与 `PolyZone` 参数多态**：`UpqNode` 中的 2-bit `ZoneTag` 严格定义为 `{ZoneA = 0b00, ZoneB = 0b01, ZoneC = 0b10, PolyZone = 0b11}`：
   - **`PolyZone`（参数区域多态 $\alpha_z$）**：仅允许存在于单态化之前（`PreMono` 阶段），用于区域多态纯辅助函数与容器组合子；其函数体 `MUST` 满足最严格的具体区 $Z_A$ 约束（全函数、无副作用、`forbid_cow_clone = true`、仅限 `NoUnwind` 或 `TypedErr`），仅允许以绑定区变量 $\alpha_z$ 调用参数回调。单态化之后（`PostMono`、后端发射与 Wall 2 核验），任何残留的 `PolyZone` 节点或函数签名均 `MUST` 失败关闭并报告 `E-ZONE-BOUNDARY`。
   - **Zone C 物理双子域切分（`ZoneC-Safe` vs `ZoneC-UnsafeFFI`）**：在弹射工作区与安全审计中，逻辑 `ZoneC` 物理切分为两个正交子域——**`ZoneC-Safe`**（`host_runtime`，强制 `#![forbid(unsafe_code)]`，承载纯安全宿主适配器与运行时胶水）与 **`ZoneC-UnsafeFFI`**（可选 `host_ffi_quarantine`，强制 `#![deny(unsafe_code)]` + `#![forbid(unsafe_op_in_unsafe_fn)]` + 逐块 `// SAFETY:` 证明，隔离 `extern "C"`/汇编/`PtrInt`/底层硬件 FFI）。

| 逻辑区 / 子域 | 物理弹射 Crate | `UpqNode` `ZoneTag` | 终止性与资源界 | `forbid_cow_clone` 与内存 | 合法 `UnwindTier` | 并发与 `unsafe` 策略 | 默认证据门槛 |
| :--- | :--- | :---: | :--- | :--- | :--- | :--- | :--- |
| **Zone A（$Z_A$）** | `core_domain` | `ZoneA (0b00)` | `MUST` 全函数、良基终止、静态栈界、零隐式堆分配 | **强制 `true`**（涵盖 `NoUnwind` 与 `TypedErr` 全部 $Z_A$ 函数；默认 `never: CowClone` / `within CowClone(0) { ... }`） | `NoUnwind`（默认）、`TypedErr` | Octagon `Disjoint Fork-Join` 与固定二叉树浮点归约；禁裸原子；`#![forbid(unsafe_code)]` | `Proven`（`--strict` 失败关闭） |
| **Zone B（$Z_B$）** | `app_workflow` | `ZoneB (0b01)` | 允许有界循环与 `Persisted` 续体，强制有限预算 `within` | 默认 `false`（可观测 `CowFallback` 投影；块级 `within CowClone(0) { ... }` 可选开启） | `NoUnwind`、`TypedErr`（默认）、`BoundedAbort` | 允许 `port Atomic`（仅 `{Acquire, Release, AcqRel, SeqCst}`，禁 `Consume`/裸 `Relaxed` 同步）；`#![forbid(unsafe_code)]` | `Proven` 或覆盖门控 `Dst` |
| **Zone C-Safe（$Z_{C\text{-Safe}}$）** | `host_runtime` | `ZoneC (0b10)`（`!has_ffi`） | 无静态终止保证；依赖看门狗、超时与故障围栏 | 默认 `false`（安全 Rust 宿主容器与缓冲区） | `NoUnwind`、`TypedErr`、`BoundedAbort`、`HostPanic`（仅限 Panic 防火墙） | 安全 OS 适配器；跨界返回前 `MUST` 经污点包装与 Panic 防火墙；`#![forbid(unsafe_code)]` | 恒为 `Trust` |
| **Zone C-UnsafeFFI（$Z_{C\text{-UnsafeFFI}}$）** | `host_ffi_quarantine`（按需生成） | `ZoneC (0b10)`（`has_ffi`） | 无静态终止保证；`RLBox`/`Wasm-Det` 或硬件沙盒隔离 | 允许 `PtrInt`（`E-ZONE-PTRINT-FORBIDDEN` 限制仅限 $Z_C$）与裸缓冲（强制隔离于 `port` 内） | 全集（跨 `extern "C"` 严禁栈展开逃逸，强制截断或沙盒隔离） | 底层 FFI/驱动/原生原语；`#![deny(unsafe_code)]` + `#![forbid(unsafe_op_in_unsafe_fn)]` | 恒为 `Trust` + 沙盒 |
| **PolyZone（$\alpha_z$）** | *(单态化消除)* | `PolyZone (0b11)`（仅 `PreMono`） | 函数体 `MUST` 满足 $Z_A$ 全函数约束 | **强制 `true`**（与 $Z_A$ 同级） | `NoUnwind`、`TypedErr` | 仅可调用 $Z_A$ / `PolyZone` 或参数化回调；`PostMono` 残留报 `E-ZONE-BOUNDARY` | 随实例化目标区继承 |

**跨区单向依赖与边界铁律**：
- 允许调用方向：$Z_C$ 与 $Z_B$ `MAY` 直接调用 $Z_A$；$Z_B$ `MAY` 通过显式声明的 `port` 契约调用 $Z_C$；任何区在单态化前 `MAY` 调用 `PolyZone` 函数。
- 禁止调用方向：$Z_A$（及 `PolyZone` 函数体）`MUST NOT` 直接依赖、调用或隐式捕获任何 $Z_B$ 或 $Z_C$ 效果（含 `TestOnly !ZoneA` 与 `PtrInt !ZoneA`，违者报 `E-ZONE-BOUNDARY` / `E-ZONE-CAPTURE-VIOLATION`）。
- 机密非干涉律：标记为 `Secret<T>` 的数据 `MUST NOT` 流入日志、普通后端或持久化快照，释放时 `MUST` 执行不可消除零化（`zeroize`），并受 `R-01` 路由红线强制约束。

### 4.2 双正交接缝注册表：冻结二进制 ABI 接缝（`ABI-S1`–`ABI-S4`）与语义反滑坡门控（`GATE-Z1`–`GATE-Z5`）

为彻底根除历史文档中二进制 ABI 接缝（4 条）与语义反滑坡安全门控（5 道）共用 `S1`–`S5` 前缀的同名冲突，本宪法永久划分两套严格不相交的注册表：

| 二进制接缝编号 | 冻结结构体 / 操作码 | 字节与对齐 | 宪法职责与内在不变式 |
| :--- | :--- | :--- | :--- |
| **`ABI-S1`** | `GFPORT1` | `96 B`, `align = 8` | 跨区 `port` 调用统一信封，承载 24B `Outcome4`（`OK`/`FAIL`/`CANCEL`/`HALT`）与 `GFCBOR1` 载荷，并统一涵盖 `GFABI1` 宿主桥接帧（不再设冗余第 5 条二进制 ABI 接缝） |
| **`ABI-S2`** | `BudgetEntryV1` | `24 B`, `align = 8` | 单调资源预算记账条目；`HARD_LIMIT` 与 `SOFT_TELEMETRY_ONLY` 标志严格互斥，且 `EXT_CUSTOM <==> (resource_kind >= 0x8000)` |
| **`ABI-S3`** | `GFC3-v1 Raw EXT_CALL` | 操作码 `0b110`（槽位 `0..=15`） | Wall 2 只读扩展核验调度口，内部消耗确定性 `fuel` 且禁止绕过主证书承诺 |
| **`ABI-S4`** | `UpqViewV1` | `208 B`, `align = 8` | 只读零拷贝 10 段 GPQ-SSA 视图，强校验 10 段固定元素步长与非空指针合法性 |

| 语义门控编号 | 门控名称 | 强制执行边界（RFC-2119） |
| :--- | :--- | :--- |
| **`GATE-Z1`** | 不可信返回破坏假设（Untrusted Return Havoc） | 任何自 $Z_C$ 返回至 $Z_B$/$Z_A$ 的值在通过显式校验前在抽象域中视为任意未约束值 |
| **`GATE-Z2`** | 污点入口门控（`Untrusted<T>` Taint Ingress） | 一切自 $Z_C$ 流入 $Z_B$/$Z_A$ 的外部数据 `MUST` 强制包装为 `Untrusted<T>`，经显式解析与策略校验后方可脱壳 |
| **`GATE-Z3`** | 零主权线性能力门控（`linear Cap` / `Proposal`） | $Z_A$ 线性能力令牌携带负能力 `!ZoneB` 与 `!ZoneC`；$Z_B$/$Z_C$ 仅能提交纯值 `Proposal`，严禁直接持有或伪造主权令牌 |
| **`GATE-Z4`** | 只读零拷贝视图门控（`FrozenView<T>`） | $Z_A \to Z_B$/$Z_C$ 跨区共享只读数据 `MUST` 经二等非逃逸 `FrozenView<T>`（`!Escape`, `!Mutate`），禁止逃逸至堆或持久续体 |
| **`GATE-Z5`** | 单向契约棘轮门控（`gift.contract.lock`） | 禁止在未经显式签名批准的情况下将 $Z_A$ 的 `always`/`keep`/`never` 静态义务静默降级为 $Z_B$ 运行时检查 |

## 5. 100% 商用免费开源许可白名单

Gift Core v1.0 实施**默认拒绝（Deny-by-Default）**的许可白名单治理，并强制 **0 `rustc` 主编译路径**：

1. **允许的许可白名单**：`MIT`、`Apache-2.0`（含 `Apache-2.0 WITH LLVM-exception`）、`BSD-3-Clause`（及更宽松且显式登记的 `BSD-2-Clause`、`ISC`、`Zlib`）、`MPL-2.0`（文件级弱著佐权，发行包 `MUST` 随附源码披露清单）与 **`Unicode-3.0`**（仅限 Unicode 数据表与 ICU4X 标准库组件）。
2. **绝对禁止名单（零容忍）**：`MUST NOT` 引入任何 `GPL-*`、`AGPL-*`、`SSPL`、`BSL`、非商用限制许可（`CC-BY-NC-*`）或 CompCert 等受限认证组件。
3. **进程外隔离与 CI 强门控**：官方发行版与静态/动态链接依赖树 `MUST` 100% 命中白名单；可选离线 CI 外部黑盒审计工具（如 `06` §5 的 `BINSEC/Rel`）`MUST NOT` 进入源码树、构建依赖或发行包；流水线 `MUST` 执行 SPDX 依赖树扫描并阻断违规传递依赖。

## 6. 证明分级诚实律与证据格

### 6.1 三级证明诚实分级（L1 / L2 / L3）

| 级别 | 定义 | 证明对象 | 诚实披露义务（RFC-2119） |
| :--- | :--- | :--- | :--- |
| **L1 · 抽象模型证明** | 在 Lean 4 中对 $\lambda_{\text{GUA}}$ 抽象语义、类型健全性、隔离法则与帕累托边界完成零 `sorry` 机械化证明 | 语言设计的逻辑自洽性 | `MUST` 显式披露 Model-Code Drift——L1 不等价于编译器实现代码无缺陷 |
| **L2 · 构建期导出 VC 与独立核验** | Wall 1 从真实 IR 导出验证条件与 `GFC3-v1 Raw` 证书，由四层微核 Wall 2（`gift-tcb-core <= 2,000 SLOC`）独立核验（`L2.5` 进一步涵盖 `gift-tcb-core` 经 Aeneas/Lean 4 的源码级机械提取证明） | 具体用户程序满足其声明契约 | `MUST` 披露验证仅覆盖已声明契约且依赖 Wall 2 与后端代码生成的正确性 |
| **L3 · 认证精化与翻译验证** | 对目标机器码/字节码建立从核心 IR 语义到可执行产物的机械化精化或逐编译翻译验证 | 编译器后端翻译语义保持 | 在完全机械化覆盖目标后端前，`MUST NOT` 将 L1 或 L2/L2.5 成果宣称为 L3 |

### 6.2 证据格与反洗白律

验证置信度构成严格全序格：

$$\text{Proven} > \text{Dst} > \text{Trust}$$

- **组合下确界律**：对于任意依赖组合 $A \circ B$，其有效证据等级 `MUST` 满足 $\text{ev}(A \circ B) = \min(\text{ev}(A), \text{ev}(B))$。
- **反重言式门控**：`Proven` 级契约在 Wall 2 核验时 `MUST` 附带 `AntiTautologyWitness` 见证，防止空真契约通过检查。
- **严禁证明洗白**：任何调用 `Trust` 或 `Dst` 的路径，`MUST NOT` 通过包装函数或 `gift-verdict-mux` 向上伪装为 `Proven`（违者报 `E-VER-LAUNDER`）。

## 7. 可观测性对称律

凡由编译器或运行时依据 Selective Control 原则向人类隐藏的自动化机制，均 `MUST` 具备确定性的、`GFTSPAN1` 源码位置精确映射的可观测投影（CLI / LSP / SARIF 2.1.0），并支持在 `--strict` 模式下将非预期降级转为编译期错误：

| 编译器隐藏机制 | 默认自动行为 | 强制确定性投影视图 | 严格模式门控能力 |
| :--- | :--- | :--- | :--- |
| **MVS-2A 就地复用与写时复制** | 静态唯一性判定后原位覆写，共享时退化为 `CowFallback` | 逐表达式标注 `ReuseHit` / `CowFallback` 及拷贝字节估算 | $Z_A$ 与 `PolyZone` 默认 `never: CowClone`，强制编译期硬拒绝 |
| **整数范围、位宽合成与证明擦除** | `VerifiedRange` 精确 `i128` 区间证明（`crates/gift-verify/src/range_cert.rs`）与自动位宽/线缆标签合成（`crates/gift-ir/src/repr_synth.rs`）消除冗余溢出与越界检查 | 逐算术节点标注推导区间 `[lo, hi]`、合成位宽与残留 `ArithFault` 检查点 | 支持要求零运行时溢出检查断言 |
| **持久续体与挂起帧切分** | 将长程编排函数降级为可序列化 `GSP2` / `GFCPS1`（`crates/gift-codegen/src/persisted_cps_emit.rs`）零堆状态机与 Axiom A2 跨纪元迁移透镜 | 投影全部挂起点、5 轴负能力检查结果与单帧字节上界 | 违反 `Persisted` 或挂起帧超限时编译失败 |
| **CALM 无协调与定时仿射会话（Tier 2）** | 挂载于 Tier 2 `profile-distributed-ops`：单调 ACI 操作无锁执行，非单调区插入同步屏障；Timed Affine MPST 护航会话 | 投影无协调区 vs 屏障切点与超时孤儿清理帧 | 支持禁止热路径隐式跨区同步屏障 |
| **求解预算与 MUS 诊断** | 自动归约至 Tier 1/2 求解器并在确定性 `Op-Count`/`rlimit` 下收敛 | 投影收窄边界；失败时输出 `QuickXplain`/`MARCO` MUS（`max_mus=3`） | `--strict` 下预算耗尽 `MUST` 失败关闭 |
| **污点、机密与能力预算** | 追踪 `Untrusted<T>`、`Secret<T>` 与 `EffectManifest` 衰减 | 投影跨 $Z_C \leftrightarrow Z_B \leftrightarrow Z_A$ 审计图与未授权 `port` 链路 | 未经校验脱壳、机密路由违规或越权能力一律阻断 |

## 8. 8 层 × 4 评估域 = 32 格完备性矩阵摘要

| 架构层 | A1 · 语法与静态语义 | A2 · 形式化验证与证据 | A3 · 运行时、成本与确定性 | A4 · 工具链、可观测性与治理 |
| :--- | :--- | :--- | :--- | :--- |
| **L0 · 词法与表面语法** | 21 词（17+2+2）严格 `LL(1)`、0 `@`/`;`/`/* */`、18 级 Pratt 与 ASI Mealy | 0 LL(1) 冲突机械校验 | SWAR 8B 单遍解析、`Vec<ParseEvent>` 双宿前端 | `rowan` 无损 `gift fmt`（三重门禁）、`gift doc`、`gift lint` |
| **L1 · 母代数与类型系统** | $\mathbf{JPI}_5$ 五维主推断、型变完备表、7 张模块子图、`GFI2-GUA` | RFC 2451 相干性、零用户特化、5 轴负能力格 | 废 `usize`/`isize`、`ArithFault 0x0010..0x0015`、`CORE-MATH` | `TypeDesc` 常量折叠反射、SARIF 2.1.0 诊断 |
| **L2 · 内存与线性资源** | MVS-2A、三态 `rc_word`、`FrozenView<T>`、`Tier L-Strict/Iso/Adj` | Place Trie `(I_may, U_may)` × Brandner 64-Loan NLL | 确定性 LIFO、`perceus_free_shell`、`SuppressedCleanupRing<4>` | `ReuseHit`/`CowFallback` 逐行 LSP 投影、`never: CowClone` |
| **L3 · 并发与完成型 I/O** | 零 `Pin` 线性 `BufLease<S, N>`、`Disjoint Fork-Join`、`port Atomic` | Octagon 不相交证明、Zone A 禁裸原子与固定二叉树归约 | `OrphanDmaTable` 终态 CQE 归还、缓存行对齐、`PCT-d` | 并发屏障投影、伪共享告警 `W-MEM-FALSE-SHARING` |
| **L4 · 持久续体与演化** | `#N` 永久标签与 `#k: _` 墓碑、`GFCBOR1`、`GSP2`、`GFTREC01` | `gift compat-check`、`EpochLens` 原子 CAS、`IdempotencyKey` 禁 `code_epoch` | `Wasm-Det` 按需冷加载排空、`GFCBOR1` 1B ZST `0xF6` 防放大 | 飞行记录仪重放、`ddmin_dst` 自动落盘 `*.gftr` |
| **L5 · 3-Zone 与 FFI 隔离** | 四元 `ZoneTag`（`ZoneA`/`ZoneB`/`ZoneC-Safe`/`ZoneC-UnsafeFFI`/`PolyZone`）、`PtrInt` 四重负能力、`Secret<T>` 唯一 `by Debug` | `GATE-Z1`–`GATE-Z5` 反滑坡门控、`R-01` 路由红线、`pc_secret` 持久化禁令、`.expose_scoped` Rank-2 `!CPS` | `RLBox`/`Wasm-Det` 默认隔离、`MPK+Seccomp`/`CHERI`、Panic 防火墙 | `GFCAS2-Pkg` 四元 `BLAKE3`、零执行 `EffectManifest` 衰减 |
| **L6 · IR、后端与 Wall 2** | 16B `UpqNode`、`GFABI1` 24B `Outcome4`、4 条冻结二进制接缝 `ABI-S1`–`ABI-S4` | 4 层可插拔微核 Wall 2（`gift-tcb-core <= 2,000 SLOC`）、零循环深度=2 | 0-`rustc` 6 后端、`R-01..04`、3 大融合引擎、`CausalFrame-M64` | 剥离前后 `.text` 全等门禁、6 路跨架构 DDC |
| **L7 · 工程规模与合规** | 双墙无环工作区拓扑、3-Binary 切分、双正交测试发现 | 64 向量红队矩阵、`L2.5→L3` Aeneas/Lean 4 提取认证 | 1M LOC Salsa 2022、`fst` + 64B `IdentBloom`、`<3,000 LOC` 胶水 | SPDX 商用白名单门禁、4 项 P2 实测标定清单 |

## 9. 8 条不可突破的数学与物理硬墙

1. **硬墙 1 — 停机问题、Rice 定理与 Hilbert 第十问题（`QF_NIA` 不可判定性）**：$Z_A$ 限定良基核心与可判定理论；全链路采用确定性 `Op-Count`/`rlimit` 预算并禁用墙钟超时，`--strict` 失败关闭。
2. **硬墙 2 — 规范到意图鸿沟（Spec-to-Intent Gap）**：强制 `AntiTautologyWitness`、`QuickXplain`/`MARCO` MUS（`max_mus=3`）与 `port Sim`/`Prop`/`Fuzz` 缩减回归。
3. **硬墙 3 — 静态别名分析不可判定性（Landi / Ramalingam）**：采用 MVS-2A + 唯一性格 $\mathcal{U}$ + 深度唯一零升级律，`Zone A` 与 `PolyZone` 默认 `never: CowClone`。
4. **硬墙 4 — 分布式一致性与异步容错极限（CAP / FLP / Tier 2 CALM）**：在 Tier 2 `profile-distributed-ops` 中区分单调无协调区与显式屏障，并配合有限预算 `within`。
5. **硬墙 5 — 不可靠网络上的精确一次交付不可能性（Two Generals）**：强制幂等键（严禁含 `code_epoch`）+ 对账/不确定挂起失败关闭。
6. **硬墙 6 — 外部世界预言机与物理状态漂移**：`Untrusted<T>` 边界校验、`GFTREC01` 阴影回放与周期对账。
7. **硬墙 7 — 硬件故障、微架构侧信道与编译器自举信任根（Trusting Trust）**：极简 `gift-tcb-core`（0 外部依赖）、`Wall 2C v2` 恒定时间门禁与 6 路跨架构 DDC。
8. **硬墙 8 — 物理热力学、信息论与有限资源极限**：静态栈界、`TryAlloc` 显式可失败分配、有界队列与 `SIGTERM` 双环无损退出。

## 10. 8 条主动锁定的帕累托权衡

| 编号 | 主动选择的优势侧 | 主动放弃的代价侧 | 工程理由与补偿机制 |
| :--- | :--- | :--- | :--- |
| **PT-01** | **21 词冻结 `LL(1)` 表面与 12+4 学习预算** | 通用宏系统、过程宏、`@` 属性汤与隐式重载 | 将人类与 AI 认知及解析熵压至下界；以 $\lambda_{\text{GUA}}$、5 个纯值 `by` 与 `Wasm-Det` 纯生成器补偿 |
| **PT-02** | **MVS-2A 自动内存推理与零 `Pin` 线性异步** | $Z_A$/$Z_B$ 手工生命周期标注与裸指针操作 | 消除生命周期心智税与自引用状态机复杂度；通过 `ReuseHit`/`CowFallback` 投影、`never: CowClone` 与 `BufLease` 满足底层性能 |
| **PT-03** | **全链路确定性算术、浮点与 `Op-Count`/`rlimit`** | 依赖宿主 `libm`/指针宽度 `usize`/墙钟超时的临时捷径 | 保证 `x86_64`/`ARM64`/`RV64`/`Wasm` 逐比特一致与零抖动验证；自 v0.1 统一 `CORE-MATH` 与 `ArithFault` |
| **PT-04** | **双墙物理隔离与 4 层可插拔微核 Wall 2** | 单体编译验证一体化与零序列化开销 | 承担 `GFC3-v1 Raw` 编码成本，换取 `~1,480 SLOC`（`<= 2,000`）零依赖核心 TCB 与深度=2 零循环信任链 |
| **PT-05** | **零 `rustc` 6 后端 Direct-IR 与 3-Zone 硬隔离** | 复用 `rustc` 代码生成与无摩擦裸调 C 库 | 消除宿主编译器耦合与 FFI 内存腐化；以 `<3,000 LOC` Wheel-First 胶水与默认 `RLBox`/`Wasm-Det` 达成最优 TCO |
| **PT-06** | **100% 商用免费开源许可白名单** | 直接静态链接 GPL/AGPL 组件或受限认证工具链 | 承担少量自研与进程外桥接成本，换取企业与开源社区零传染性商用自由 |
| **PT-07** | **Rank-1 零特化与静态单态化上限** | 高阶类型（HKT/GAT/Rank-N）与用户特化 | 换取 $\mathbf{JPI}_5$ 唯一主推断、全局相干性与可控单态化体积（`Class 1` 协议硬界 vs `Class 2` `gift.toml [limits.*]` 可配预算分离） |
| **PT-08** | **`SIGTERM` `LEAK_ON_EXIT` 与硬件 `DIT` Fail-Closed** | 进程退出期运行普通全局析构器 / 老旧无 DIT CPU 静默运行密码学 | 换取确定性退出尾延迟（`SecretArena` 永久免疫先零化后 `_exit(0)`）与硬件侧信道零妥协 |

## 11. 十大工业领域零关键字覆盖宪法（`docs/domains/D01..D10`）

Gift Core v1.0 面向全球核心工业软件域实施**零表面膨胀覆盖铁律**：以下 10 个互斥且完备（MECE）的垂直领域架构规范（统一归档于 `docs/domains/D01..D10`）`MUST` 100% 基于 Tier 0 冻结 21 词语法、Tier 1 标准库与领域 `port` 契约、以及 Tier 2 正交 Profile 表达；任何领域扩展均 `MUST NOT` 新增全局关键字（`+0` 关键字），亦 `MUST NOT` 向 Wall 2 TCB（`gift-tcb-core`、`gift-verdict-mux` 与 12 个 `gift-mk-*` 微核）增加任何领域专属逻辑或外部依赖（`+0` Wall 2 SLOC 膨胀）。

| 领域编号 | 工业领域范围 | Zone A / B / C 核心原语映射 | Wall 2 证明归约路径 |
| :--- | :--- | :--- | :--- |
| **`D01`** | 金融、支付、清算、资金管理与复式记账 | `std.decimal`/`Dec128` 守恒、`Outcome4`、`PersistedCPS`、`std.tx`/`std.outbox`/`std.reconcile`、CALM 托管分片 | `FARKAS_I256` + `RES_CONS` + `ANTI_TAUT` + `gift-mk-memir` + `gift-mk-crypto-ct` |
| **`D02`** | 分布式共识、数据库存储引擎与流式计算 | 确定性状态机、WAL/快照 `GSP2`、CALM 单调分片、Timed Affine MPST、线性 `BufLease` I/O | `gift-tcb-core` + `gift-mk-memir` + `gift-mk-epoch-lens` + `PCT-d` `Dst` |
| **`D03`** | 密码学、身份认证、零信任安全与隐私计算 | `Secret<T>` 非干涉、`std.crypto` `.text.gift_ct`、`std.auth` 能力证明、`Untrusted<T>` 边界校验 | `gift-mk-crypto-ct`（`Wall 2C v2` `G-CT-1..4`）+ `gift-mk-mpk-x86` |
| **`D04`** | 嵌入式系统、实时控制、机器人与信息物理安全 | `unit` 物理量纲、`within` 静态栈/燃料界、`profile-embedded`（`port Mmio` + RTIC/SRP）、无堆 `ZoneA` | `gift-mk-mmio-svd` + `gift-mk-rtic-srp` + `gift-mk-mach-{rv64,a64}` |
| **`D05`** | 云原生基础设施、网络协议栈、网关与服务网格 | 零拷贝字节解析、线性 `BufLease` 完成型网络 I/O、`std.ratelimit`、Panic 防火墙与 `Wasm-Det` 沙盒 | `gift-mk-src-za` + `gift-mk-memir` + `ABI-S1`/`ABI-S2` 预算门控 |
| **`D06`** | 高性能计算、数值仿真与 GPU/SIMD 异构计算 | `CORE-MATH` 确定性浮点、固定二叉树并行归约、`Disjoint Fork-Join`、`profile-compute`（VLA-SIMD/SPIR-V） | Octagon 不相交证明 + `gift-mk-gpu-spirv` + `gift-tcb-core` |
| **`D07`** | 编译器、静态分析、形式化验证与开发者工具链 | 不可变 SSA/CST、`GFI2-GUA` 增量边界、确定性 `Op-Count`/`rlimit`、`gift.causal_quadruple.v1` | `gift-tcb-core`（LRAT + `EQ_CHAIN` + `ADT_RULE`）+ 6 路 DDC |
| **`D08`** | AI/ML 编排、智能体治理与确定性评测 | `std.ai` `Untrusted<AgentProposal>` 隔离、`GATE-Z3` 零主权提案、`ZoneA` 策略门控、`GFTREC01` 回放 | `GATE-Z1`–`GATE-Z5` + `gift-verdict-mux` 证据格下确界（严禁洗白） |
| **`D09`** | 供应链、物流、电商、ERP 与长程业务工作流 | `PersistedCPS` 长程 Saga、`#N` 线缆演化与 `EpochLens`、`std.outbox` 围栏与双时态审计 | `gift-mk-epoch-lens` + `FARKAS_I256` 库存/配额守恒 |
| **`D10`** | 医疗健康、受监管合规审计与关键公共基础设施 | 不可变双时态审计日志、`Secret<T>` 隐私隔离、确定性 `GFTREC01` 取证回放、Fail-Closed 安全联锁 | `gift-tcb-core` + `gift-mk-src-za` + `gift-mk-crypto-ct` |

## 12. `v0.2.0` 工作区实现锚点映射

以下保留核心编译器算法与架构规范的仓内实现对应关系。当前工作区拓扑与实现证据见 [Cargo.toml](../../../../Cargo.toml)、[架构](../ARCHITECTURE.md) 和 [项目状态](../PROJECT_STATUS.md)。

| 归属 Crate / 规范层 | 仓内实装路径 | 宪法职责与可验证契约 |
| :--- | :--- | :--- |
| **`gift-ir`** | `crates/gift-ir/src/{egraph,sccp_gvn_licm,sea_of_nodes_gcm,liveness_layout,polyhedral_vec,ipo_inliner,structurizer,repr_synth}.rs` | Fuel-Bounded E-Graph、SCCP/GVN/LICM、Cliff Click GCM、稀疏活跃度 + Pettis-Hansen + 64B 缓存行紧排、GCD/Banerjee + SLP、Tarjan SCC + 32 KiB L1i IPO、CFG-to-AST 结构化、自动位宽与稳定线缆标签合成 |
| **`gift-codegen`** | `crates/gift-codegen/src/{regalloc,ssa_graph_color,simd_native,persisted_cps_emit,x86_64,elf64,pe64,aarch64,macho64,riscv64,wasm_emit,spirv_emit,rust0_masterpiece,rust_bindgen,polyglot_bindgen}.rs` | Linear-Scan 与 George-Appel IRC 寄存器分配、AVX2/NEON 原生 SIMD、`GFCPS1`+Axiom A2 持久续体、0-`rustc` x86-64（ELF64/PE32+）/ AArch64（ELF64/Mach-O64）/ RV64（ELF64）/ Wasm-Det / SPIR-V 1.6 发射器、可选 9 遍 3-Zone Rust-0 弹射与 Rust/TS/Python/WIT 绑定 |
| **`gift-verify`** | `crates/gift-verify/src/range_cert.rs` | Wall 2 `VerifiedRange` 精确 `i128` 区间证书合成与核验（支撑证明驱动的溢出/越界检查擦除） |
| **`gift-runtime`** | `crates/gift-runtime/src/diff_oracle.rs` | 3 路逐比特差分等价预言机（未优化 `UpqVm` / 优化 `UpqVm` / 外部原生车道）+ 确定性 `ddmin` 缩减 |
| **核心架构研究规范** | [`docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md`](../docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md) · [`docs/architecture/MULTI_TARGET_GOD_TIER_CODEGEN_STANDARD.md`](../docs/architecture/MULTI_TARGET_CODEGEN_STANDARD.md) | 详述 Selective Control 纯意图与表示分离定律及六目标 0-`rustc` 代码生成质量标准（统一索引于 [`docs/architecture/README.md`](../docs/architecture/README.md)） |

> **全量机器索引锚点**：完整诊断码注册表见 `machine/diagnostics_v1.json`，仓内融合资产见 `machine/repo_fused/`，统一可构建 Lean 4.36.0 证明工程见 `proofs/lean4/` 与 `machine/proof_registry_v1.json`。
