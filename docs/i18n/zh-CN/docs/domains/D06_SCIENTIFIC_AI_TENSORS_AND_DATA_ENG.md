> **语言**: [English](../../../../domains/D06_SCIENTIFIC_AI_TENSORS_AND_DATA_ENG.md) | **简体中文**

# 行业域 D06：科学计算、AI/ML 张量系统与流式数据工程

| 元数据 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-DOMAIN-D06` |
| **语言基线** | Gift Core v1.0（冻结 21 关键字严格 LL(1) 表层语法） |
| **信任边界策略** | 零新增全局关键字 · 零 Wall 2 TCB 膨胀 |
| **规范性用语** | `MUST`、`MUST NOT`、`SHOULD` 与 `MAY` 依据 RFC 2119 解释 |
| **关联规范** | `spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`、`spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`、`spec/06_VERIFICATION_AND_WALL2_TCB.md`、`TRUST_BOUNDARY.md`、`OPEN_GAPS.md` |

## 1. 架构宪章与选择性控制原则

科学仿真、以张量为中心的机器学习、自主 AI 智能体编排、GPU/SIMD 内核编译以及高吞吐流式数据工程面临共同的结构性风险：它们将高风险的数学或运维不变量与本质上非确定性、对浮点敏感或不可信的庞大外部计算生态耦合在一起。传统语言迫使开发者在“保证薄弱的慢速纯解释器”与“需要手动编写生命周期、并发及 FFI 胶水的不安全系统语言”之间做出非此即彼的艰难抉择。

Gift 通过跨越三区制（Zone A / B / C）架构（`Zone A <: Zone B <: Zone C`）的**选择性控制**化解这一张力：在冻结的 21 词表层词汇（`type`、`fn`、`port`、`unit`、`bind`、`always`、`keep`、`never`、`when`、`else`、`check`、`match`、`for`、`decide`、`true`、`false`、`within`；上下文关键字 `in`、`by`；循环专用 `break`、`continue`）之外不增加任何关键字，也不扩展零依赖的 Wall 2 独立可信计算基（TCB）。开发者只需声明领域意图——量纲定律、张量形状与广播不变量、误差界包围、AI 策略/预算门禁以及增量视图守恒——而由编译器处理 MVS-2a 可变值语义内存模型的值复用内存管理、`JPI_5` 精化类型推导、仿射 SLP/SPIR-V 降级以及 Zone C 外部库隔离。

## 2. 域范围与 MECE 子域划分

行业域 D06 划分为五个互斥且联合完备（MECE）的子域。每个子域拥有独立的数学抽象与运行时执行边界，同时基于共享的 Gift Core v1.0 原语干净组合。

| 子域 | 核心抽象 | 主要区域切分 | 规范仓库锚点 |
| :--- | :--- | :--- | :--- |
| **D06.1 数值与物理仿真** | `TotalF64`、SI `SiDim` ($\mathbb{Z}^7$)、`Decimal<S>`、区间/仿射误差证书 | Zone A 内核；Zone B 时间步进 | `std/core/unit.gift`、`std/core/math.gift`、`std/core/decimal.gift` |
| **D06.2 编译期形状类型化张量** | 常量泛型 `Array<T, N>`、`Shape<R>`、`TensorView<T, R>`、`JPI_5` 八边形精化 | Zone A 形状/步幅契约；Zone B/C 缓冲区 | `spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`（`G_const`, $\mathcal{I}_{\text{Oct}}$） |
| **D06.3 AI/ML 推理与智能体编排** | `Untrusted<AgentProposal>`、`AiPort`、`AiBudget`、4 层 Zone A 门禁、`SimLlm` | Zone A 策略门禁；Zone B CPS/重放；Zone C 推理 | `std/dist/ai.gift`、`GFTREC01` 重放、`PersistedCps` |
| **D06.4 GPU 与 SIMD 计算** | `UpqModule` -> SPIR-V 1.6（`spirv_emit`）+ `gift-mk-gpu-spirv`；仿射 SLP -> AVX2/NEON | Zone A 纯内核；Wall 2 `MkId(8)` 审计；Zone C 驱动 | `crates/gift-codegen/src/spirv_emit.rs`、`tcb/gift-mk-gpu-spirv/src/lib.rs`、`crates/gift-ir/src/polyhedral_vec.rs`、`crates/gift-codegen/src/simd_native.rs` |
| **D06.5 流式与批处理数据工程** | DBSP Z-Set $(Z(A), +, 0, -)$、CALM 单调性、Arrow/Parquet 零拷贝 `BufLease<S, N>` | Zone A 增量代数；Zone B DAG/水位线；Zone C 引擎 | `std/sys/async_io.gift`、`std/dist/events.gift`、`std/dist/reconcile.gift`、`GFABI1` |

### 2.1 D06.1：数值与物理仿真

物理仿真与金融工程仿真要求逐比特可重现的轨迹、免受量纲单位混淆影响，以及可审计的数值误差界。

1. **NaN 规范化的确定性浮点（`TotalF64` / `F32` / `F64`）**：
   - 基础浮点算术遵循 IEEE 754-2019 偶数舍入（RNE）语义，并采用单一规范静默 NaN 位模式（`F64` 为 `0x7FF8_0000_0000_0000`，`F32` 为 `0x7FC0_0000`），从而消除 x86-64、AArch64、RISC-V 64 与 WebAssembly 之间的信号 NaN 陷阱及架构分歧的 NaN 载荷传播。
   - `TotalF64` 以 IEEE 754 `totalOrder` 语义（`by Eq, Ord, Hash, Codec`）包装 `F64`，支持无需哈希熵的确定性排序、`std.map` 键控与规范 `GFCBOR1` 序列化。
   - 超越函数运算（`sin`、`cos`、`exp`、`log`、`pow`）链接至源自 CORE-MATH 的单一正确舍入 `gift-libm` 基线（$\le 0.5\text{ ULP}$），保证跨操作系统与宿主机 C 库的逐比特一致结果。
   - 饱和浮点转整数转换（`.to_i64_sat()`）将 `NaN -> 0`、正溢出锁定至 `MAX`、负溢出锁定至 `MIN`（无符号类型则为 `0`），有限值向零截断。

2. **SI 量纲代数（`std.unit` / `unit`）**：
   - Gift 的 `unit` 声明与 `std/core/unit.gift` 通过 `SiDim` 和 `Quantity`，将物理量纲建模为七个 SI 基本指数 `(m, kg, s, amp, kelvin, mol, cd)` 上的自由阿贝尔群 $\mathbb{Z}^7$。
   - 加减法（`quantity_add`）通过 `always` 前置条件强制逐分量指数相等，而乘法（`dim_mul`）、除法（`dim_div`）与整数次幂（`dim_pow`）则对应向量加减与标量乘法。量纲检查在 `G_const` 中静态折叠或经由 `QF_LIA` 线性算术消解，在 Zone A 内核中擦除后实现零运行时开销。

3. **区间与仿射误差界证书**：
   - 为在不向 Wall 2 引入不可判定非线性实数算术（`QF_NRA`）的前提下认证数值稳定性，仿真将有界不确定量表示为显式区间记录 `Interval64 { #1 lo: I64, #2 hi: I64 }`（定标定点 / `Decimal<S>`）或向外舍入的 `TotalF64` 包围盒，并可配对仿射噪声项 $\hat{x} = x_0 + \sum_{k=1}^{m} x_k \epsilon_k$（$\epsilon_k \in [-1, 1]$）以追踪一阶误差相关性并抑制区间膨胀。
   - 包含不变量（`always valid_interval: x.lo <= x.hi`、`keep enclosed: next.lo >= safe_min && next.hi <= safe_max`）直接降级至可判定线性算术（`QF_LIA` / 八边形 $\mathcal{I}_{\text{Oct}}$），无需向 Wall 2 添加浮点求解器即可生成标准 `GFC3-v1` 证书。

### 2.2 D06.2：编译期形状类型化张量

深度学习与科学计算数组代码常在运行时因静默广播缺陷、轴转置错误或步幅越界而失效。Gift 在不引入依赖类型、类型级图灵完备性或无界单态化膨胀的前提下，提供编译期形状与广播安全。

1. **常量泛型固定形状（`G_const` DAG）**：
   - 小型静态张量与分块微内核使用固定大小的 `Array<T, N>` 与整数类型实参（`TypeArg ::= TypeExpr | IntLit`），严格在无环 `G_const` 依赖图上求值（`E-CONST-CYCLE` 阻止非终止类型级计算）。
   - Rank-1 主类型推导（`JPI_5`）通过紧致八边形抽象域（$\mathcal{I}_{\text{Oct}}$，$W_{\max}=16$）与 `QF_IDL` 差分逻辑传播已知长度与步幅，静态消解索引边界（$0 \le i < D_k$），消除热内层循环上的运行时 `ArithFault::BoundsFault`（`0x0015`）陷阱。

2. **精化检查的动态范围张量（`TensorView<T, R>`）**：
   - 大型或可变批次张量仅对元素类型 `T` 与静态秩 `R` 参数化（例如矩阵 `R = 2`，NCHW/NHWC 特征图 `R = 4`），在 `Array<U64, R>` 中携带运行时维度长度与步幅，并辅以内联 `always` / `keep` 形状与广播契约（例如 `always matmul_inner: a.dims[1] == b.dims[0]`、`always broadcast_ok: a.dims[k] == b.dims[k] || a.dims[k] == 1 || b.dims[k] == 1`）。
   - 由于 `TensorView<T, R>` 是连续内存上的只读纯值视图（`View<T>` / `FrozenView<T>`），当 `T` 不含内部可变性时它在 `T` 上协变（`+`），且零拷贝切片无需生命周期标注即可保持 MVS-2a 值语义。

### 2.3 D06.3：AI/ML 推理与智能体编排

自主 LLM 智能体与 ML 推理流水线引入了对抗性不可信输入（提示词注入、投毒检索片段、恶意工具模式）及随机输出。Gift 强制执行严格的 **Zone C -> Zone A -> Zone B 气闸（Airlock）**。

1. **强制粘性污点边界（`Untrusted<T>`）**：
   - 跨越 Zone C 推理或检索端口的每一项输出——结构化补全（`Untrusted<AgentProposal>`）、RAG 上下文片段、嵌入分数以及模型上下文协议（MCP）工具目录/结果——均以 `Untrusted<T>` 包装进入。
   - 污点具有粘性：将不可信上下文与系统提示词拼接仍产生 `Untrusted<AgentProposal>`。推理端口（`std/dist/ai.gift` 中的 `port AiPort`）**MUST NOT** 持有带副作用的 Zone B/C 能力（数据库写入、支付、邮件、Shell）。

2. **四层 Zone A 策略门禁**：
   - 任何智能体提案在触发外部效应前，MUST 通过纯 Zone A 门禁函数（由 `std/dist/ai.gift` 中的 `is_proposal_trusted`、`has_budget`、`consume_budget`、`requires_human_gate` 与 `evaluate_proposal` 示范）：
     1. **模式与结构净化**：严格的 `Codec` / RFC 8259 JSON 解码至封闭代数类型（`type ... = { | #1 ... }`），附带显式边界与 `Safe<Sink>` 校验。
     2. **守恒验证的预算与速率上限**：单调的 token 与微美元预算记账（`used_tokens + req_tokens <= max_tokens`、`used_cost_micros + req_cost_micros <= max_cost_micros`），通过定宽 `I64` / `Decimal<S>` 中的 `always`/`keep`/`never` 契约验证。
     3. **主体绑定的权限校验**：独立于模型生成参数检查调用方提供的租户与行为主体作用域（`std.auth`），防止混淆代理人（confused-deputy）提权。
     4. **风险分级人机协同（HITL）**：低于 `auto_approve_bps` 或涉及高风险动作的提案返回结构化裁决，以零常驻 RAM 挂起 Zone B `PersistedCps` 工作流，直至收到匹配该提案摘要的签名批准。获批调用通过 `std.outbox` 幂等键（`BLAKE3(session_id || step_seq || proposal_digest)`）派发。

3. **Zone C 推理接缝（ONNX Runtime、GGUF、vLLM）**：
   - 模型执行严格驻留在 Zone C 的类型化 `port` 声明之后。本地运行时（ONNX Runtime、`llama.cpp` GGUF、Candle/Burn）与远程 HTTP/gRPC 服务（vLLM、TensorRT-LLM、前沿模型 API）运行在 `InProcessUnwindFirewall`（宿主 release 构建中采用 `panic = "unwind"` 配合 `catch_unwind`）或 `OutOfProcessSandbox`（`--profile release-sandbox` 配合 `panic = "abort"`）之后，其中 `Secret<ApiKey>` 仅通过 `.expose_scoped`（`!CPS`、`!Codec`、`!Debug`）在传输头边界注入。

4. **确定性 `SimLlm` 重放与对抗性确定性仿真测试（DST）**：
   - 在 `by Sim` / `by Fuzz`（`TestOnly`，经由 `E-TEST-DOMAIN-LEAK` 静态禁止进入 Zone A）下，`port AiPort` 绑定至三种模式的 `SimLlm`：
     - **磁带重放（`GFTREC01`）**：按 `request_digest = BLAKE3(provider || model || canonical_prompt_gfcbor1 || schema_fingerprint)` 记录与重放规范请求/响应对，执行无 `@pii` 脱敏且零密钥材料落盘。
     - **对抗性 `FuzzLlm`**：注入确定性提示词注入载荷、模式违规、工具参数走私与预算耗尽循环，并交织超时、崩溃与重复批准故障。
     - **脚本化桩（Scripted Stubs）**：以零推理成本对 Zone A 策略门禁进行纯确定性单元测试。

### 2.4 D06.4：GPU 与 SIMD 计算

高吞吐数值与张量内核既需要 CPU 向量化，也需要 GPU 计算卸载，同时必须保持确定性语义与 fail-closed 安全性。

1. **SPIR-V 1.6 计算代码生成（`spirv_emit`）与 Wall 2 验证（`gift-mk-gpu-spirv`）**：
   - `crates/gift-codegen/src/spirv_emit.rs` 将 `UpqModule` 直接编译为确定性小端序 SPIR-V 1.6（`.spv`）计算着色器（`ExecutionModel::GLCompute`、`MemoryModel::GLSL450`、`Capability::Shader`、`Capability::Int64`），零外部 crate 依赖。
   - 独立的 Wall 2 微内核 `tcb/gift-mk-gpu-spirv/src/lib.rs`（`MkId(8)`、`#![no_std]`、`#![forbid(unsafe_code)]`、0 外部依赖、硬上限 `<= 450` SLOC）在签发 `CoreReceipt`（`GIFT-MK-GPU-SPIRV-V1\0`）前审计生成的 `.spv` 字流。它验证：
     - 合法魔数（`0x0723_0203`）、版本号、非零 ID 上界、零 schema 以及有界指令字数。
     - 完整结构化控制流：每条 `OpBranchConditional`（250）与 `OpSwitch`（251）**MUST** 紧随 `OpLoopMerge`（246）或 `OpSelectionMerge`（247）之后，否则以 `SpirvError::UnstructuredDivergentBranch` 拒绝。
     - **一致性栅栏安全**：每条 `OpControlBarrier`（224）**MUST** 在合并栈深度 `mlen == 0` 处执行，否则以 `SpirvError::NonUniformBarrier` 拒绝。
     - **无环调用图**：遍历全部 `OpFunctionCall`（57）边的 DFS 拒绝递归（`SpirvError::RecursiveCallDetected`）与未知被调函数（`SpirvError::UnknownCallee`）。
     - **有界工作组共享内存**：使用检查算术 `u64` 对全部 `STORAGE_CLASS_WORKGROUP`（4）变量求和，若超过 `SpirvLimits::max_workgroup_bytes`（默认 32 KiB）则以 `SpirvError::WorkgroupMemoryExceeded` 拒绝。

2. **仿射循环依赖分析与 AVX2 / NEON SLP 向量化**：
   - `crates/gift-ir/src/polyhedral_vec.rs` 在仿射下标表达式（`AffineExpr`）与闭整数 `LoopBound` 区间上执行精确 `i128` 欧几里得 GCD 与 Banerjee 不等式依赖测试，使用严格确定性的 `BTreeMap`/`BTreeSet` 结构发射 `SlpPack` 向量化计划。
   - `crates/gift-codegen/src/simd_native.rs` 将 `SlpPack` 计划直接降级为 VEX 编码的 x86-64 AVX2/SSE2（`YmmReg`/`XmmReg`）及 AArch64 128 位 NEON 机器码，用于通道精确的整数/位运算（`IAdd`、`ISub`、`IMul`、`BitAnd`、`BitOr`、`BitXor`），不触发未经验证的浮点重结合。

### 2.5 D06.5：流式与批处理数据工程

现代数据流水线融合了实时增量视图维护与列式分析批处理。Gift 将两者统一奠基于代数闭包与线性零拷贝缓冲区所有权。

1. **DBSP Z-Set 与增量视图维护（IVM）**：
   - 流元素是一个 **Z-Set**——从规范 `Codec + Ord` 记录到有符号整数权重（`I64`）的有限映射 $f : A \to \mathbb{Z}$，其中正权重表示插入，负权重表示撤回。Z-Set 在逐点权重加法与零权重裁剪下构成阿贝尔群 $(Z(A), +, 0, -)$。
   - 线性算子（选择 $\sigma$、投影 $\pi$、并集、分组求和）具有自增量性（$\Delta(\mathcal{L}(s)) = \mathcal{L}(\Delta s)$），而双线性等值连接则通过 $\Delta(a \bowtie b) = (\Delta a \bowtie b) + (a \bowtie \Delta b) + (\Delta a \bowtie \Delta b)$ 精确增量化。
   - **CALM 对齐**：单调 Z-Set 累积（仅插入半格合并）在 Zone B 分片中无协调运行。非单调算子（撤回、top-$k$、精确窗口聚合、全局连接）需要通过 `Watermark`（Zone B 中的 AP 可用性）或 `seal(Quorum)`（进入 Zone A 账本状态前的 CP 一致性）执行显式纪元闭合。

2. **零拷贝 Arrow 与 Parquet 流水线（`GFABI1` + `BufLease<S, N>`）**：
   - 列式 Arrow IPC 批次与 Parquet 行组通过由线性 `BufLease<S, N>` 句柄（双不变参数 `S: =`、`N: =`、重数 $q = 1$、晚期擦除的 `ZstLinear` 状态见证）支撑的 `port` 适配器跨越 Zone C -> Zone B 边界。
   - 由于 `BufLease<S, N>` 满足 `!Persisted` 且严格线性，流水线无法在跨越 `PersistedCps` 让出点时泄漏、双重释放或意外序列化原始 DMA/mmap Arrow 缓冲区（`E-CAP-NOT-PERSISTED`、`E-MEM-LINEAR-EARLY-EXIT`）。经校验的批次元数据与 Z-Set 摘要保持 `PureFrozen` 与 `Codec` 安全，用于检查点保存与确定性重放。

## 3. 向 Gift 核心原语的精确映射（Zone A、B 与 C）

所有 D06 工作负载 **MUST** 遵守调用方向律（`Zone C/B -> Zone A`；`Zone B -> Zone C` 仅通过 `port`；`Zone A` **MUST NOT** 调用或捕获 Zone B/C、`PtrInt`、`port Atomic` 或 `TestOnly`）。

| 架构层级 | 允许的原语与契约 | D06 职责 | 证据与内存制度 |
| :--- | :--- | :--- | :--- |
| **Zone A（硬实时/零分配核区）**（核心裁决与纯数学） | `type`、`unit`、`fn`、`always`、`keep`、`never`、`check`、`within`、`TotalF64`、`Decimal<S>`、`SiDim`、`Array<T, N>`、`TensorView<T, R>`、`Outcome4` | 纯物理步进内核；区间/仿射误差包围检查；张量形状/广播校验器；4 层 AI 提案与 `AiBudget` 策略门禁；DBSP Z-Set 增量代数与守恒律 | 默认 `Proven`（`--strict` fail-closed）；全良基终止；默认 `never: CowClone`；零 `PtrInt`；可通过 `rust0` 弹射为 `#![no_std]` |
| **Zone B（常规应用托管区）**（编排与数据流） | `port` 派发、`PersistedCPS`、`for` 有界循环、`std.sync` 不相交 Fork-Join、`std.outbox`、`std.reconcile`、`BufLease<S, N>`、`SimLlm`（`TestOnly`） | 带检查点的多步 PDE/ODE 时间积分器；带 HITL 挂起的智能体工具循环；DBSP 流式 DAG 调度与水位线/法定人数封口；Arrow 批次生命周期与 `GFTREC01` 重放 | `Proven` 或门控 `Dst`；MVS-2a + Perceus 复用（`CowFallback` 可观测）；CPS 让出点满足 `Persisted(T) => Codec(T) && Send(T)` |
| **Zone C（显式不安全/FFI 边界区）**（外部生态轮子与加速器） | `port` 实现、`PtrInt`、`Untrusted<T>` 输出包装器、`Secret<T>.expose_scoped`、`InProcessUnwindFirewall` / `OutOfProcessSandbox` | OpenBLAS / BLIS / LAPACK；CUDA / Vulkan / WebGPU 着色器派发；ONNX Runtime / `llama.cpp` GGUF / vLLM HTTP/gRPC 客户端；DuckDB / Apache Arrow / Parquet / DataFusion / Qdrant / pgvector | 恒为 `Trust`；panic 防火墙隔离；所有返回载荷均标记为 `Untrusted<T>`，直至经 Zone A 校验 |

## 4. 压力测试分析与零关键字缺口闭合

每一项关键 D06 失效模式均仅使用冻结的 21 关键字语法与现有 Wall 1 / Wall 2 基础设施予以闭合。

### 4.1 浮点非结合律对逐比特可重现性

- **风险**：IEEE 754 浮点加法与乘法不满足结合律：$(a + b) + c \ne a + (b + c)$。编译器 FMA 收缩、向量通道重排或动态工作窃取并行归约会在不同 CPU、线程数与优化级别下产生比特分歧的轨迹，破坏确定性仿真与 `GFTREC01` 重放。
- **零关键字闭合**：
  1. **Zone A 严格禁止重结合**：`gift-ir` 与 `gift-codegen`（`simd_native`、`spirv_emit`、原生后端）**MUST NOT** 发射 `-ffast-math` 重结合或未经请求的 FMA 收缩。SLP 向量化（`polyhedral_vec.rs`）仅对由精确 `i128` GCD + Banerjee 测试证明严格独立的通道进行打包，不重排水平归约。
  2. **规范归约拓扑**：Zone A 归约采用固定顺序、基于固定大小 `Array<TotalF64, N>` 的确定性二叉树、补偿 Kahan/Neumaier 求和，或精确 `Decimal<S>` / `I128` 定点累加器。
  3. **显式 Zone C 快速数学边界**：当应用将十亿参数级 GEMM 委托给硬件累加顺序可变的 Zone C BLAS 或 GPU Tensor Core 时，该调用跨越 `port` 边界，其返回值类型为 `Untrusted<T>`（证据等级 `Trust`）。Zone A **MAY** 仅通过校验廉价的数学残差或区间包围（例如在确定性 Zone A 算术中检查 $\|Ax - b\|_\infty \le \epsilon$）来重新建立 `Proven` 界，从而防止证明洗白（`E-VER-LAUNDER`）。

### 4.2 张量形状多态对单态化预算

- **风险**：朴素的常量泛型张量类型（`Tensor<F64, B, C, H, W>`）会触发组合单态化爆炸，导致编译时间、二进制体积与指令缓存占用急剧膨胀。反之，完全依赖类型则会破坏 Rank-1 `JPI_5` 主类型推导并给用户带来证明税。
- **零关键字闭合**：
  1. **双层表示**：热路径固定分块内核（例如 $4 \times 4$ 变换矩阵、$8 \times 8$ SIMD 分块）使用在 `G_const` 上检查的常量泛型 `Array<T, N>`。通用张量使用按秩索引的 `TensorView<T, R>`（仅对小静态秩 `R` $\in \{1..8\}$ 与元素类型 `T` 单态化），携带运行时 `dims: Array<U64, R>` 与 `strides: Array<U64, R>`。
  2. **基于 `always`/`keep` 的符号形状契约**：形状相等与 NumPy 风格广播规则写为针对 `dims[k]` 的普通 `always`/`keep` 前置条件，由 `JPI_5` 的八边形/IDL 求解器消解，无需为每个批次大小生成不同机器码。
  3. **确定性合一上限**：病态泛型嵌套由编译器的确定性 `type_ops` 预算（`E-TYP-BUDGET-EXCEEDED`）限制，保证可预测的编译延迟与零 Wall 2 改动。

### 4.3 GPU 一致性栅栏安全

- **风险**：在线程分歧控制流内部执行工作组栅栏（`OpControlBarrier`）会导致永久性 GPU warp 死锁或静默内存损坏。许多着色器工具链将其留作未定义行为或依赖临时驱动启发式。
- **零关键字闭合**：
  1. **结构化控制流降级**：Gift 表层语法没有 `goto` 或非结构化跳转——仅有结构化的 `when`/`else`、`match` 与 `for`（`break`/`continue`）。`spirv_emit` 将其直接降级为带 `OpSelectionMerge` 与 `OpLoopMerge` 标注的 SPIR-V 结构化控制流。
  2. **独立 Wall 2 审计（`gift-mk-gpu-spirv`）**：Wall 2 微内核 `MkId(8)` 在固定容量栈（`ms[32]`）上追踪活跃合并块，拒绝任何在 `mlen > 0` 时遇到的 `OpControlBarrier`（操作码 224）（`SpirvError::NonUniformBarrier`）、任何缺少前置合并指令的条件/分支跳转（`UnstructuredDivergentBranch`）、任何递归调用环（`RecursiveCallDetected`），以及任何超过 `SpirvLimits::max_workgroup_bytes` 的工作组内存分配（`WorkgroupMemoryExceeded`）。无需新增关键字，也无需额外 Wall 2 SLOC。

### 4.4 LLM 非确定性与提示词注入隔离

- **风险**：即使在 `temperature = 0` 下，远程 LLM API 仍表现出批处理非确定性、静默模型更新，以及对检索文档或外部 MCP 工具描述中间接提示词注入的脆弱性。
- **零关键字闭合**：
  1. **类型级污点隔离**：所有推理与检索结果均从 Zone C `port` 声明返回 `Untrusted<T>`。由于 Zone A 策略门禁接收 `Untrusted<AgentProposal>`，且仅在校验模式、`AiBudget` 守恒、主体 RBAC 与 HITL 阈值后才发射 `PolicyVerified` 授权，被劫持的 LLM 无法绕过支出上限或跨租户边界。
  2. **无需新语法的确定性重放**：测试使用 Gift 的零 `@` 测试效应（`by Sim`、`by Fuzz`），将 Zone C HTTP 适配器替换为基于 `GFTREC01` 磁带（以 `BLAKE3` 索引规范 CBOR 请求）与 `FuzzLlm` 注入语料库的 `SimLlm`，实现 100% 可复现的 CI 与反例缩减。

## 5. 规范性惯用 Gift v1.0 代码蓝图

以下蓝图严格遵循 Gift Core v1.0 词法与 LL(1) 语法规则（冻结 21 关键字、零 `@`、零 `;`、零 `/* */`、零 `unsafe`、显式定宽整数、带线格式标签的 `type` 声明、`->` match 分支以及 `port` 能力边界）。

```gift
//! Domain D06 integrated blueprint: SI physics enclosure, shape-safe tensor
//! contraction guard, AI agent policy airlock, and DBSP Z-Set delta step.

bind std.unit.{SiDim, Quantity, dim_mul, dim_div, dim_meter, dim_second}
bind std.ai.{AiBudget, AgentProposal, AiDecision, evaluate_proposal, consume_budget}
bind std.outcome4.{Outcome4}

// ---------------------------------------------------------------------------
// 1. Zone A: SI-Dimensional Interval Physics Kernel (Total, Zero-Alloc)
// ---------------------------------------------------------------------------

/// Fixed-point scaled interval [lo, hi] in micro-units (scale 10^-6).
type ScaledInterval {
  #1 lo: I64
  #2 hi: I64
  #3 dim: SiDim
} by Eq, Debug, Codec

/// Advances position interval x' = x + v * dt while preserving SI dimensions
/// and proving interval well-formedness (lo <= hi) in linear arithmetic.
fn step_kinematics(
  pos: ScaledInterval,
  vel: ScaledInterval,
  dt_micros: I64
) -> ScaledInterval {
  always pos_ordered: pos.lo <= pos.hi
  always vel_ordered: vel.lo <= vel.hi
  always non_neg_dt: dt_micros >= 0
  always pos_is_length: pos.dim.m == 1 && pos.dim.s == 0
  always vel_is_speed: vel.dim.m == 1 && vel.dim.s == -1
  never inverted_step: dt_micros < 0

  bind dx_lo = (vel.lo * dt_micros) / 1000000
  bind dx_hi = (vel.hi * dt_micros) / 1000000
  bind next = ScaledInterval {
    lo: pos.lo + dx_lo,
    hi: pos.hi + dx_hi,
    dim: pos.dim
  }
  keep next_ordered: next.lo <= next.hi
  keep dim_preserved: next.dim.m == 1 && next.dim.s == 0
  next
}

// ---------------------------------------------------------------------------
// 2. Zone A: Rank-2 Tensor Shape and Broadcast Guard (Zero Monomorph Bloat)
// ---------------------------------------------------------------------------

type MatrixShape {
  #1 rows: U64
  #2 cols: U64
} by Eq, Debug, Codec

/// Validates matrix multiplication compatibility (M x K) * (K x N) -> (M x N)
/// and returns the certified output shape with static overflow protection.
fn certify_matmul_shape(lhs: MatrixShape, rhs: MatrixShape) -> MatrixShape? {
  always non_zero_lhs: lhs.rows > 0 && lhs.cols > 0
  always non_zero_rhs: rhs.rows > 0 && rhs.cols > 0
  when lhs.cols != rhs.rows {
    Option.None
  } else {
    bind _elems = lhs.rows.checked_mul(rhs.cols)?
    bind out = MatrixShape { rows: lhs.rows, cols: rhs.cols }
    keep rows_match: out.rows == lhs.rows
    keep cols_match: out.cols == rhs.cols
    Option.Some(out)
  }
}

// ---------------------------------------------------------------------------
// 3. Zone A/B/C: Untrusted AI Agent Airlock and Deterministic Replay Seam
// ---------------------------------------------------------------------------

type ToolAction = {
  | #1 RunSimulation(I64)
  | #2 DispatchBatch(U64)
  | #3 RejectProposal(I64)
} by Eq, Debug, Codec

type UntrustedProposal {
  #1 raw: AgentProposal
  #2 requested_steps: I64
  #3 estimated_cost_micros: I64
} by Eq, Debug, Codec

/// Zone C inference seam (bound to vLLM/ONNX in production, SimLlm in DST).
port InferencePort {
  fn propose_action(session_id: I64, prompt_digest: I64) -> UntrustedProposal
}

/// Zone C compute/storage seam (bound to Vulkan/Arrow/DuckDB in production).
port ComputePort {
  fn launch_kernel(steps: I64) -> Outcome4
}

/// Zone A pure policy gate: validates untrusted proposal against confidence
/// floor, token/cost budget conservation, and step bounds before Zone B dispatch.
fn gate_agent_action(
  u: UntrustedProposal,
  budget: AiBudget,
  min_conf_bps: I64,
  max_steps: I64
) -> (ToolAction, AiBudget) {
  always valid_conf: min_conf_bps >= 0 && min_conf_bps <= 10000
  always valid_steps: max_steps > 0
  always valid_budget: budget.used_tokens >= 0 && budget.used_tokens <= budget.max_tokens

  bind decision: AiDecision = evaluate_proposal(
    u.raw,
    budget,
    min_conf_bps,
    u.estimated_cost_micros
  )
  when !decision.allowed {
    (ToolAction.RejectProposal(decision.reason_code), budget)
  } else when u.requested_steps <= 0 || u.requested_steps > max_steps {
    (ToolAction.RejectProposal(3), budget)
  } else {
    bind next_budget = consume_budget(budget, u.raw.token_cost, u.estimated_cost_micros)
    keep budget_safe: next_budget.used_tokens <= next_budget.max_tokens
    (ToolAction.RunSimulation(u.requested_steps), next_budget)
  }
}

/// Zone B orchestrator: pulls from InferencePort, filters through Zone A gate,
/// and dispatches bounded compute with explicit gas/time budget.
fn run_guarded_agent_step(
  session_id: I64,
  prompt_digest: I64,
  budget: AiBudget,
  ai: InferencePort,
  gpu: ComputePort
) -> Outcome4 by InferencePort, ComputePort {
  within GasBudget(10000) {
    bind proposal = ai.propose_action(session_id, prompt_digest)
    bind (action, _next_budget) = gate_agent_action(proposal, budget, 8500, 1024)
    match action {
      ToolAction.RunSimulation(steps) -> gpu.launch_kernel(steps)
      ToolAction.DispatchBatch(_) -> Outcome4.OK
      ToolAction.RejectProposal(_) -> Outcome4.FAIL
    }
  }
}

// ---------------------------------------------------------------------------
// 4. Zone A: DBSP Z-Set Incremental Delta Conservation Kernel
// ---------------------------------------------------------------------------

type ZSetDelta {
  #1 key_hash: U64
  #2 weight: I64
  #3 metric_value: I64
} by Eq, Debug, Codec

/// Applies a signed Z-Set delta (+weight insertion, -weight retraction) to an
/// aggregate accumulator with exact checked arithmetic and conservation witness.
fn apply_zset_delta(current_sum: I64, d: ZSetDelta) -> I64? {
  bind contrib = d.weight.checked_mul(d.metric_value)?
  bind updated = current_sum.checked_add(contrib)?
  keep linear_delta: updated - current_sum == contrib
  Option.Some(updated)
}
```

## 6. 验证与可复现性矩阵

下表记录 `v0.2.0` 基线及该修订当时使用的形式化证明层级（L1/T1 抽象 Lean 4 模型、L2/T0 线格式/制品检查器与常量一致性、L3/T3 规划中的机械式 Rust 到 Lean 提取）。当前证据和交付状态见[信任边界](../../../../../TRUST_BOUNDARY.md)与[开放工程缺口](../../../../../OPEN_GAPS.md)。

| 子域能力 | 验证机制 | 证据等级 | `v0.2.0` 已记录的仓库状态 | 可复现性保证 |
| :--- | :--- | :---: | :--- | :--- |
| **SI 量纲代数（`std.unit`）** | `always`/`keep` 线性指数检查（`SiDim`、`Quantity`） | `Proven`（Zone A） | 已在 `std/core/unit.gift` 实现；完整 VC 降级追踪于 `GAP-V3-01` | 跨全部目标逐比特一致（整数 $\mathbb{Z}^7$ 指数） |
| **确定性浮点（`TotalF64` / `CORE-MATH`）** | IEEE 754-2019 RNE + 规范 qNaN + `gift-libm`（$\le 0.5\text{ ULP}$） | `Proven`（规范）/ `Dst`（跨目标） | 已在 `spec/02` 规范化；标量/非 `I64` 后端一致性追踪于 `OPEN_GAPS.md` | Zone A 中跨 x86-64、AArch64、RV64、Wasm32 逐比特一致 |
| **张量形状与步幅安全** | `G_const` DAG + `JPI_5` 八边形（$\mathcal{I}_{\text{Oct}}$）+ `always`/`keep` | `Proven`（Zone A） | `G_const` 与类型检查基础位于 `gift-typeck`；完整 VC 消解于 `GAP-V3-01` | 在 `type_ops` 预算下具备确定性编译期边界 |
| **AI 策略与预算门禁（`std.ai`）** | Zone A 守恒（`AiBudget`）、粘性 `Untrusted<T>`、`GFTREC01` 重放 | `Proven`（门禁）/ `Dst`（`SimLlm`）/ `Trust`（LLM） | `std/dist/ai.gift` 已实现；`GFTREC01` 重放位于 `gift-ops`；实时 OTLP/存储追踪于 `GAP-V3-04` | 在 `SimLlm` 磁带与 `FuzzLlm` 种子下 100% 可复现 |
| **SPIR-V 计算与一致性栅栏** | `spirv_emit` + Wall 2 `gift-mk-gpu-spirv`（`MkId(8)`、`<= 450` SLOC、0 依赖） | `Proven`（L2/T0 结构与栅栏审计） | `spirv_emit.rs` 与 `tcb/gift-mk-gpu-spirv` 均已上线并测试；端到端 `giftc` Gate 2-4 接线于 `GAP-V3-01` | 逐比特一致的 `.spv` 发射；硬件执行随 GPU 驱动而异 |
| **CPU SIMD SLP 向量化** | 精确 `i128` GCD + Banerjee 测试（`polyhedral_vec.rs`）-> `simd_native.rs` | `Proven`（依赖）/ `Dst`（差分预言机） | 已在 `gift-ir` 与 `gift-codegen` 上线（AVX2/SSE2 + NEON）；L3/T3 发射器提取于 `GAP-V3-03` | 整数/位运算 SLP 包具备逐比特精确通道语义 |
| **DBSP Z-Set 与 Arrow/Parquet 流水线** | Zone A 增量守恒 + 线性 `BufLease<S, N>` + `std.reconcile` | `Proven`（增量）/ `Trust`（Zone C 引擎） | `BufLease`（`std.async_io`）与 `std.reconcile` 位于 `std/`；Zone C Arrow/DuckDB 生态轮子位于 `port` 之后 | 在规范 `GFCBOR1` 事件日志下实现逐比特一致 Z-Set 重放 |

## 7. 诚实残余风险边界

形式化方法与确定性编译器无法推翻数学不可判定性或物理硬件现实。行业域 D06 系统的每一次部署 **MUST** 计入以下显式残余风险：

1. **非线性算术（`QF_NIA` / `QF_NRA`）的不可判定性与超越函数紧致度**：
   - 任意非线性整数算术（`QF_NIA`，希尔伯特第十问题）与混合超越实数不变量在一般情形下不可判定。在确定性 `rlimit` 预算下，Wall 1 求解器会返回 `Unknown` 并 fail-closed，而非假定为真。复杂的非线性物理不变量（例如湍流 Navier-Stokes 收敛性或高阶 Lyapunov 稳定性）需要用户提供线性/区间包围、幽灵引理或 Zone B/C 数值验证（`Dst` / `Trust`）。
   - 朴素区间算术受困于依赖性问题（在长时域上过度高估宽度）；仿射算术可缓解一阶相关性，但在无周期性细分的情况下对强非线性动力学仍会退化。

2. **GPU 厂商驱动与硅片确定性**：
   - `gift-mk-gpu-spirv` 保证 SPIR-V 结构合法性、无环调用图、有界工作组内存以及一致性栅栏放置，且 `spirv_emit` 生成逐比特一致的 `.spv` 二进制。然而，下游 Vulkan、CUDA、ROCm 与 Metal 厂商驱动执行专有的 JIT 编译、寄存器调度、warp 执行交错以及 FP16/BF16 Tensor Core 累加，Gift 无法控制或验证这些环节。
   - **不宣称**跨不同 GPU 厂商或驱动版本的逐比特可复现性。要求跨机器逐比特一致性的应用 **MUST** 在 Zone A CPU/Wasm 通道执行，或针对确定性 Zone A 残差检查校验 GPU 结果。

3. **外部 AI 模型与数据湖预言机漂移**：
   - 托管 LLM 端点可能在保持模型标识符不变的情况下静默更改模型权重、量化方式或分词器行为；上游 Parquet/Arrow 数据湖可能遭遇静默模式或语义漂移。
   - Gift 的 `Untrusted<T>` 气闸与 Zone A 门禁保证*安全性不变量*（模式合规、预算上限、租户隔离、HITL 门控），而非*语义最优性*。被提示词注入或发生漂移的模型若发射出语法合法、预算内且经授权但商业判断有细微缺陷的工具调用，仍属于残余风险，仅能通过 HITL 审查、`std.reconcile` 事后审计与 `SimLlm` 回归套件予以缓解。

4. **规范与意图差距及硬件/编译器信任根**：
   - 形式化验证证明代码满足其所写的 `always`/`keep`/`never` 契约，但从不证明这些契约符合客观物理现实或人类真实意图（例如物理模型中遗漏了阻力项仍可通过验证）。
   - 软件证明无法防止长期运行的 HPC 集群中的 DRAM 位翻转、宇宙射线单粒子翻转，或被攻陷的宿主机 OS 内核/编译器。高保证科学计算与 AI 部署仍依赖于 ECC 内存、硬件远程证明、可复现构建（`--locked`、`SOURCE_DATE_EPOCH=0`）以及未来的 Level 3 / T3 认证编译器提取（`GAP-V3-01`、`GAP-V3-03`）。

## 交叉引用与治理锚点

- **行业域总图**：[`docs/domains/README.md`](../../../../domains/README.md) — 十大行业 MECE 划分、原语复用矩阵与共享库路线图
- **十大行业零关键字闭合**：[`RFC-004`](../../../../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) — 双污点格（`CryptoSecret` 对 `PrivacyPhi`）与零关键字库扩展
- **MECE 概念边界宪法**：[`RFC-005`](../../../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) — 外包边界与内禀边界双轴规则
- **架构图**：[`G29_world_ten_industry_domains.mmd`](../../../../diagrams/mmd/G29_world_ten_industry_domains.mmd) — `D01`–`D10` 向三区制选择性控制与 Wall 2 TCB 的可视化映射
