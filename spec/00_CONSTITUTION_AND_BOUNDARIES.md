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
| **+1** | 世界与信任域边界代数 | 隔离偏序 $Z_A <: Z_B <: Z_C$ + 污点包装 `Untrusted<T>` + 机密非干涉 `Secret<T>` + 外部副作用三态对账边界 | 隐式不安全 FFI 信任穿透、明文机密日志泄漏、静默网络重试双扣 |

$\lambda_{\text{GUA}}$ 的编译与验证管线遵循单向语义保持链：

$$\text{21-Word LL(1) Surface} \xrightarrow{\text{desugar}} \text{GPQ-SSA } (\lambda_{\text{GUA}}) \xrightarrow{\text{Wall 1 (0 TCB)}} \begin{cases} \text{GFC3-v1 Raw Cert} \xrightarrow{\text{Wall 2 (4-Tier Microkernel)}} \text{ProfileVerdict} \\ \text{0-rustc Direct-IR Backends (6 Lanes)} \end{cases}$$

## 3. Tier 0 / Tier 1 / Tier 2 三层治理红线与 12+4 学习曲线预算

为防止语言随生态演进发生词汇膨胀与语义腐化，Gift Core v1.0 实施严格的三层治理架构：

### 3.1 三层治理红线

| 层级 | 管辖范围 | 演进与变更红线（RFC-2119） |
| :--- | :--- | :--- |
| **Tier 0 · 不可变核心语言层** | 21 词冻结文法（17 全局 + 2 上下文 + 2 循环）、$\lambda_{\text{GUA}}$ 核心演算、3-Zone 隔离法则、5 轴负能力格、16B `UpqNode`、5 个纯值 `by` 协议（`Eq, Ord, Hash, Debug, Codec`）、4 条永久冻结 ABI 接缝（`S1`–`S4`）、`gift-tcb-core`（`<= 2,000 SLOC`） | 在 v1.x 周期内 `MUST NOT` 破坏向后兼容或新增任何词法关键字；人类学习曲线预算严格锁定为 **12 核心概念 + 4 边界概念 = 16 个学习概念** |
| **Tier 1 · 标准库与工程工具链层** | `std.*` 商用免费轮子封装（`< 3,000 LOC` 基础设施胶水）、`gift fmt`/`doc`/`lint`/`test`/`fix`/`lsp`/`pkg`、Salsa 2022 增量引擎、12 个独立领域微核与 `gift-verdict-mux`、`GFCAS2-Pkg`/`Build` | 新能力 `MUST` 优先以库类型、`port` 签名或内置 `by` 协议提供；`MUST NOT` 引入 `@` 注解、`;`、宏系统、`build.rs` 或 `rustc` 主路径依赖 |
| **Tier 2 · 6 个正交垂直扩展 Profile** | `profile-embedded`（`port Mmio` + RTIC/SRP）、`profile-compute`（VLA-SIMD + GPU SPIR-V/WGSL）、`profile-hw-isolation`（`MPK+Seccomp` / `CHERI`）、`profile-distributed-ops`（`EpochLens` 热升级 + `Wasm-Det` 冷排空）、`profile-superopt-fuzz`（离线 `egglog` + `GpqCovPass`/`LibAFL`）、`profile-crypto-ct`（`Direct CT` + `Wall 2C v2`） | `MUST` 仅通过 `S1`–`S4` 冻结接缝与按需微核插拔挂载；`MUST NOT` 污染 Tier 0 语法、语义或默认 TCB，且 `MUST` 遵守开源许可白名单 |

> **命名消歧约定**：本节定义的 `Tier 0/1/2` 专指**语言演进治理层级**；`06` 号规范中的 Wall 1 求解分级（Solver Tier 1–3）与 Wall 2 微核分层（TCB Tier 0–3），以及 `08` 号规范中的 FFI 隔离分级，均带有明确前缀语境，互不混用。

### 3.2 12+4 人类学习曲线概念预算与 21 词冻结词表分工

为避免混淆“学习概念数量”与“词法保留字数量”，本宪法明确区分两项独立硬预算：

1. **12+4 = 16 个学习曲线概念预算**：
   - **12 个核心编程概念**：模块导入与绑定（`bind`）、代数类型与线缆演化（`type`/`#N`）、函数与管道（`fn`/`|>`）、模式匹配与条件（`when`/`else`/`match`）、有界迭代与早退（`for`/`in`/`break`/`continue`）、值语义与原位复用（MVS-2A）、错误与四态结果（`?`/`??`/`Outcome4`）、显式定宽算术与 `unit` 量纲、一阶效应接口（`port`）、封闭协议派生（`by`）、泛型与调用点 `.<T>`、结构化并发与零 `Pin` 异步。
   - **4 个边界与验证概念**：3-Zone 隔离（$Z_A <: Z_B <: Z_C$）、意图契约（`always`/`keep`/`never`/`check`）、资源/时间预算域（`within`）与未决决策洞（`decide`）。
2. **21 词冻结词法词表（详见 `01_LEXER_GRAMMAR_21WORD_AND_FMT.md`）**：
   - **17 个全局保留字**：`type`, `fn`, `port`, `unit`, `bind`, `always`, `keep`, `never`, `when`, `else`, `check`, `match`, `for`, `decide`, `true`, `false`, `within`。
   - **2 个上下文关键字**：`in`, `by`。
   - **2 个循环域关键字**：`break`, `continue`。
   - **永久零表面债务**：0 `@`、0 `;`、0 `/* */`（仅 `//`/`///`/`//!`）、0 `?.`、0 `unsafe`、0 `defer`、0 `var`/`let`/`mut`、0 `spec`/`forbid`、0 `use`/`pub`/`mod`/`export`、0 `as`/`round`、0 `usize`/`isize`、0 宏系统、0 通配导入 `*`。

## 4. 3-Zone 隔离法则（$Z_A <: Z_B <: Z_C$）

Gift Core v1.0 将程序执行域划分为三个严格偏序的隔离区：

$$Z_A <: Z_B <: Z_C$$

| 维度 | Zone A（$Z_A$ · 核心决定域） | Zone B（$Z_B$ · 受控编排域） | Zone C（$Z_C$ · 外部边界域） |
| :--- | :--- | :--- | :--- |
| **核心定位** | 业务内核、资金/状态守恒、安全策略与认证算法 | 服务编排、持久工作流、网络/存储协调与并发 | OS 系统调用、`RLBox`/`Wasm-Det` FFI、硬件驱动与外部 SDK |
| **终止性与资源界** | `MUST` 全函数、良基终止、静态栈界与零隐式堆分配 | 允许有界循环与持久续体（`Persisted`），强制显式有限预算 `within` | 无静态终止保证；依赖运行时看门狗、沙盒与故障围栏 |
| **内存与复用** | 严格 MVS-2A，默认 `never: CowClone`（块级预算语法 `within CowClone(0) { ... }`） | 自动 MVS-2A + 可观测 `CowFallback` 投影 | 允许 `PtrInt` 与外部裸缓冲（强制隔离于 `port` 内） |
| **并发与原子序** | 仅允许 Octagon 证明的 `Disjoint Fork-Join` 与固定二叉树浮点归约；禁裸原子 | 允许 `port Atomic`（仅 `{Acquire, Release, AcqRel, SeqCst}`，禁 `Consume`/裸 `Relaxed` 同步） | 允许底层 OS 原语，跨界返回前 `MUST` 经污点校验与 Panic 防火墙 |
| **默认证据门槛** | `Proven`（`--strict` 下 `MUST` 失败关闭） | `Proven` 或经覆盖门控的 `Dst` | 恒为 `Trust` |

**跨区单向依赖与边界铁律**：
- 允许调用方向：$Z_C$ 与 $Z_B$ `MAY` 调用 $Z_A$；$Z_B$ `MAY` 通过显式声明的 `port` 契约调用 $Z_C$。
- 禁止调用方向：$Z_A$ `MUST NOT` 直接依赖、调用或隐式捕获任何 $Z_B$ 或 $Z_C$ 效果（含 `TestOnly !ZoneA` 与 `PtrInt !ZoneA`）。
- 污点入口律：一切由 $Z_C$ 返回至 $Z_B$ 或 $Z_A$ 的外部数据 `MUST` 强制包装为 `Untrusted<T>`，经显式解析与策略校验后方可脱壳。
- 机密非干涉律：标记为 `Secret<T>` 的数据 `MUST NOT` 流入日志、普通后端或持久化快照，释放时 `MUST` 执行不可消除零化（`zeroize`），并受 `R-01` 路由红线强制约束。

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
- **严禁证明洗白**：任何调用 `Trust` 或 `Dst` 的路径，`MUST NOT` 通过包装函数或 `gift-verdict-mux` 向上伪装为 `Proven`。

## 7. 可观测性对称律

凡由编译器或运行时依据 Selective Control 原则向人类隐藏的自动化机制，均 `MUST` 具备确定性的、`GFTSPAN1` 源码位置精确映射的可观测投影（CLI / LSP / SARIF 2.1.0），并支持在 `--strict` 模式下将非预期降级转为编译期错误：

| 编译器隐藏机制 | 默认自动行为 | 强制确定性投影视图 | 严格模式门控能力 |
| :--- | :--- | :--- | :--- |
| **MVS-2A 就地复用与写时复制** | 静态唯一性判定后原位覆写，共享时退化为 `CowFallback` | 逐表达式标注 `ReuseHit` / `CowFallback` 及拷贝字节估算 | $Z_A$ 默认 `never: CowClone`，强制编译期硬拒绝 |
| **整数范围、位宽合成与证明擦除** | `VerifiedRange` 精确 `i128` 区间证明（`crates/gift-verify/src/range_cert.rs`）与自动位宽/线缆标签合成（`crates/gift-ir/src/repr_synth.rs`）消除冗余溢出与越界检查 | 逐算术节点标注推导区间 `[lo, hi]`、合成位宽与残留 `ArithFault` 检查点 | 支持要求零运行时溢出检查断言 |
| **持久续体与挂起帧切分** | 将长程编排函数降级为可序列化 `GSP2` / `GFCPS1`（`crates/gift-codegen/src/persisted_cps_emit.rs`）零堆状态机与 Axiom A2 跨纪元迁移透镜 | 投影全部挂起点、5 轴负能力检查结果与单帧字节上界 | 违反 `Persisted` 或挂起帧超限时编译失败 |
| **CALM 无协调与定时仿射会话（Tier 2）** | 挂载于 Tier 2 `profile-distributed-ops`：单调 ACI 操作无锁执行，非单调区插入同步屏障；Timed Affine MPST 护航会话 | 投影无协调区 vs 屏障切点与超时孤儿清理帧 | 支持禁止热路径隐式跨区同步屏障 |
| **求解预算与 MUS 诊断** | 自动归约至 Tier 1/2 求解器并在确定性 `Op-Count`/`rlimit` 下收敛 | 投影收窄边界；失败时输出 `QuickXplain`/`MARCO` MUS（`max_mus=3`） | `--strict` 下预算耗尽 `MUST` 失败关闭 |
| **污点、机密与能力预算** | 追踪 `Untrusted<T>`、`Secret<T>` 与 `EffectManifest` 衰减 | 投影跨 $Z_C \leftrightarrow Z_B \leftrightarrow Z_A$ 审计图与未授权 `port` 链路 | 未经校验脱壳、机密路由违规或越权能力一律阻断 |

## 8. 8 层 × 4 评估域 = 32 格完备性矩阵摘要

| 架构层 | A1 · 语法与静态语义 | A2 · 形式化验证与证据 | A3 · 运行时、成本与确定性 | A4 · 工具链、可观测性与治理 |
| :--- | :--- | :--- | :--- | :--- |
| **L0 · 词法与表面语法** | 21 词（17+2+2）严格 `LL(1)`、0 `@`/`;`/`/* */`、18 级 Pratt 与 ASI Mealy | 0 LL(1) 冲突机械校验 | SWAR 8B 单遍解析、`Vec<ParseEvent>` 双宿前端 | `rowan` 无损 `gift fmt`（三重门禁）、`gift doc`、`gift lint` |
| **L1 · 母代数与类型系统** | $\mathbf{JPI}_5$ 五维主推断、型变完备表、7 张模块子图、`GFI2-GUA` | RFC 2451 相干性、零用户特化、5 轴负能力格 | 废 `usize`/`isize`、`ArithFault 0x0010..15`、`CORE-MATH` | `TypeDesc` 常量折叠反射、SARIF 2.1.0 诊断 |
| **L2 · 内存与线性资源** | MVS-2A、三态 `rc_word`、`FrozenView<T>`、`Tier L-Strict/Iso/Adj` | Place Trie `(I_may, U_may)` × Brandner 64-Loan NLL | 确定性 LIFO、`perceus_free_shell`、`SuppressedCleanupRing<4>` | `ReuseHit`/`CowFallback` 逐行 LSP 投影、`never: CowClone` |
| **L3 · 并发与完成型 I/O** | 零 `Pin` 线性 `BufLease<S, N>`、`Disjoint Fork-Join`、`port Atomic` | Octagon 不相交证明、Zone A 禁裸原子与固定二叉树归约 | `OrphanDmaTable` 终态 CQE 归还、缓存行对齐、`PCT-d` | 并发屏障投影、伪共享告警 `W-MEM-FALSE-SHARING` |
| **L4 · 持久续体与演化** | `#N` 永久标签与 `#k: _` 墓碑、`GFCBOR1`、`GSP2`、`GFTREC01` | `gift compat-check`、`EpochLens` 原子 CAS、`IdempotencyKey` 禁 `code_epoch` | `Wasm-Det` 按需冷加载排空、`GFCBOR1` 1B ZST `0xF6` 防放大 | 飞行记录仪重放、`ddmin_dst` 自动落盘 `*.gftr` |
| **L5 · 3-Zone 与 FFI 隔离** | $Z_A <: Z_B <: Z_C$、`PtrInt` 四重负能力、`Secret<T>` 唯一 `by Debug` | `R-01` 路由红线、`pc_secret` 持久化禁令、`.expose_scoped` Rank-2 `!CPS` | `RLBox`/`Wasm-Det` 默认隔离、`MPK+Seccomp`/`CHERI`、Panic 防火墙 | `GFCAS2-Pkg` 四元 `BLAKE3`、零执行 `EffectManifest` 衰减 |
| **L6 · IR、后端与 Wall 2** | 16B `UpqNode`、`GFABI1` 24B `Outcome4`、4 条冻结接缝 `S1`–`S4` | 4 层可插拔微核 Wall 2（`gift-tcb-core <= 2,000 SLOC`）、零循环深度=2 | 0-`rustc` 6 后端、`R-01..04`、3 大融合引擎、`CausalFrame-M64` | 剥离前后 `.text` 全等门禁、6 路跨架构 DDC |
| **L7 · 工程规模与合规** | `Star-11` 无环拓扑、3-Binary 切分、双正交测试发现 | 64 向量红队矩阵、`L2.5→L3` Aeneas/Lean 4 提取认证 | 1M LOC Salsa 2022、`fst` + 64B `IdentBloom`、`<3,000 LOC` 胶水 | SPDX 商用白名单门禁、4 项 P2 实测标定清单 |

## 9. 8 条不可突破的数学与物理硬墙

1. **硬墙 1 — 停机问题、Rice 定理与 Hilbert 第十问题（`QF_NIA` 不可判定性）**：$Z_A$ 限定良基核心与可判定理论；全链路采用确定性 `Op-Count`/`rlimit` 预算并禁用墙钟超时，`--strict` 失败关闭。
2. **硬墙 2 — 规范到意图鸿沟（Spec-to-Intent Gap）**：强制 `AntiTautologyWitness`、`QuickXplain`/`MARCO` MUS（`max_mus=3`）与 `port Sim`/`Prop`/`Fuzz` 缩减回归。
3. **硬墙 3 — 静态别名分析不可判定性（Landi / Ramalingam）**：采用 MVS-2A + 唯一性格 $\mathcal{U}$ + 深度唯一零升级律，`Zone A` 默认 `never: CowClone`。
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

## 11. `v0.2.0` Star-11 实现锚点映射（Wave 8–12 算法与规范闭环）

为保证 Clean Spec v1.0 宪法与 `v0.2.0` Star-11 27-Crate（`MSRV 1.100`，`resolver = "3"`，0 外部 Cargo 依赖，`#![forbid(unsafe_code)]`）活体实现零漂移对齐，Wave 8–12 已实装的核心算法与研究规范映射如下：

| 归属 Crate / 规范层 | 仓内实装路径 | 宪法职责与可验证契约 |
| :--- | :--- | :--- |
| **`gift-ir`** | `crates/gift-ir/src/{egraph,sccp_gvn_licm,sea_of_nodes_gcm,liveness_layout,polyhedral_vec,ipo_inliner,structurizer,repr_synth}.rs` | Fuel-Bounded E-Graph、SCCP/GVN/LICM、Cliff Click GCM、稀疏活跃度 + Pettis-Hansen + 64B 缓存行紧排、GCD/Banerjee + SLP、Tarjan SCC + 32 KiB L1i IPO、CFG-to-AST 结构化、自动位宽与稳定线缆标签合成 |
| **`gift-codegen`** | `crates/gift-codegen/src/{regalloc,ssa_graph_color,simd_native,persisted_cps_emit,x86_64,elf64,pe64,aarch64,macho64,riscv64,wasm_emit,spirv_emit,rust0_masterpiece,rust_bindgen,polyglot_bindgen}.rs` | Linear-Scan 与 George-Appel IRC 寄存器分配、AVX2/NEON 原生 SIMD、`GFCPS1`+Axiom A2 持久续体、0-`rustc` x86-64（ELF64/PE32+）/ AArch64（ELF64/Mach-O64）/ RV64（ELF64）/ Wasm-Det / SPIR-V 1.6 发射器、可选 9 遍 3-Zone Rust-0 弹射与 Rust/TS/Python/WIT 绑定 |
| **`gift-verify`** | `crates/gift-verify/src/range_cert.rs` | Wall 2 `VerifiedRange` 精确 `i128` 区间证书合成与核验（支撑证明驱动的溢出/越界检查擦除） |
| **`gift-runtime`** | `crates/gift-runtime/src/diff_oracle.rs` | 3 路逐比特差分等价预言机（未优化 `UpqVm` / 优化 `UpqVm` / 外部原生车道）+ 确定性 `ddmin` 缩减 |
| **Wave 11 架构研究规范** | [`docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md`](../docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md) · [`docs/architecture/MULTI_TARGET_GOD_TIER_CODEGEN_STANDARD.md`](../docs/architecture/MULTI_TARGET_GOD_TIER_CODEGEN_STANDARD.md) | 详述 Selective Control 纯意图与表示分离定律及六目标 0-`rustc` 代码生成质量标准（统一索引于 [`docs/architecture/README.md`](../docs/architecture/README.md)） |

> **全量机器索引锚点**：完整诊断码注册表见 `machine/diagnostics_v1.json`，原仓深度融合资产见 `machine/repo_fused/`，统一可构建 Lean 4.36.0 证明工程（原仓融合 81 模块 / 1,545 条定理［含 4 个融合适配补丁文件及 `GV-31..GV-38`］ + Clean Spec v1.0 核心 12 模块 / 191 条定理，共 **93 个 Lean 4 文件 / 1,736 条定理 / `0 sorry`**，`lake build` 与 `axiom-check` 26,731 条声明 / 83 个模块实机全绿）见 `proofs/lean4/` 与 `machine/proof_registry_v1.json`。
