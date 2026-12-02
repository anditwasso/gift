> **语言**: [English](../../../../spec/06_VERIFICATION_AND_WALL2_TCB.md) | **简体中文**
> *注：本文为英文规范性原件的非规范性简体中文参考译本；如有语义歧义，一律以英文规范性原件为准。*

# 06 · 形式化验证引擎、证据格与四门十二微核 Wall 2 TCB 规范

| 元数据项 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-CLEAN-SPEC-06` |
| **规范版本** | `Gift Core v1.0`（Clean Spec v1.0 SSOT） |
| **规范状态** | `Normative` |
| **适用范围** | 五平面信任边界、证明层级（`T0..T3`）、证据格、双见证反空真、Wall 1 求解器与成本桥、`GFC3-v1 Raw`、Wall 2 12+3 微核与 `VerdictMux`、Lean 4 三公理边界及 `Wall 2C v2` |
| **规范用语** | 本文档中的 `MUST`、`MUST NOT`、`REQUIRED`、`SHALL`、`SHOULD`、`MAY` 按 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 解释 |

## 1. 五平面信任边界、证明层级与证据格宪法

### 1.1 五平面所在边界（严格互斥完备划分）

整个 Gift 验证与执行生态 `MUST` 划分为五个严格不相交的信任平面，任意组件、文件与检查逻辑仅归属唯一平面：

| 平面 | 信任属性 | 依赖方向与允许职责 | 绝对禁令 |
| :--- | :---: | :--- | :--- |
| **Plane 0 · Wall 0（外部 AI / 人类提议层）** | 非可信（`Unproved`） | 仅经 CLI/MCP 提议源码、契约、引理、`decide` 候选与人类签章 | 严禁进入编译器、求解器或 Wall 2 TCB 内部 |
| **Plane 1 · Wall 1（非可信生产层：`giftc`、`gift-verify`、求解器、优化器）** | 非可信（`0 TCB`） | 可在白名单特性下调用 `z3`/`cvc5`/`carcara`/`cranelift`/`egg`；**零依赖边指向 Wall 2**（`E-STAR11-COUPLING`） | `MUST NOT` 自签 `Proven`（`E-TCB-SELF-CERT`）、伪造 `GateReport` 或以布尔摘要替代 Wall 2 原始字节重解析 <!-- lint-ignore: PROF-JARGON --> |
| **Plane 2 · Wall 2（物理隔离验真根：15 个 TCB Crate）** | 独立可信验真根 | `#![no_std]` 库、`#![forbid(unsafe_code)]`、字面 **0 外部依赖**、DAG 深度 `<= 2`、全员 `deny(indexing_slicing, unwrap_used, expect_used, panic, unreachable)` | `MUST NOT` 运行 SMT 搜索、LP 求解、回溯、墙钟计时（`E-VER-WALLCLOCK-BANNED`）、读取 `.gift_cache` 或盲信 Wall 1 摘要结构 |
| **Plane 3 · Lean 4 形式化证明平面（`proofs/lean4/`）** | 元理论与提取预言机 | 仅允许 Lean 4 标准三公理（`propext`, `Classical.choice`, `Quot.sound`）；`0 sorry`、`0` 自定义 `axiom`、`0 unsafe`、`0 partial` | `MUST NOT` 混同 `T0`/`T1` 与 `T2.5`/`T3`，或遗留未被 `AxiomCheck` 覆盖的孤立 `.lean` 文件 |
| **Plane 4 · 运行期与硬件执行平面（`gift-runtime`、Zone A/B/C、CPU/OS）** | 运行期/仿真保障 | 执行 `Outcome4` 陷阱、`checked_*`、`within` 配额、`SecretArena`、`DIT`/`DOITM` 与 DST 仿真 | `MUST NOT` 将 `Runtime`/`Dst`/`Trust` 洗白为 `Proven`（`E-VER-EVIDENCE-LAUNDERING`、`E-VER-LAUNDER`） |

### 1.2 统一证明层级梯（`T0..T3` 与 `L2.5` 严格绑定）与正交命名空间

为彻底消除 `L0..L4` 跨轴碰撞，规范将四套正交命名空间永久隔离：证明层级使用 **`T`** 前缀（`T0 / T1 / T2 / T2.5 / T3`），因果四元组流水线层使用 **`CQ`** 前缀（`CQ0..CQ3`），架构分层使用 **`ARCH`** 前缀（`ARCH-0..ARCH-7`），供应链溯源等级使用 **`SLSA`** 前缀（`SLSA-L1..SLSA-L4`）。

| 证明层级 | 规范枚举 ID | 历史别名边界 | 证明对象 | 机械验证工件 | 当前状态 |
| :---: | :--- | :--- | :--- | :--- | :--- |
| **`T0`** | `T0_ConstantParity` | *严禁称为 `L2.5`* | Rust TCB 与 Lean 间线协议常量、操作码、位掩码与域分离标签字面相等 | 自动化字节级常量等价校验 + Lean 线常量模块 | **已验证**（28 项线常量） |
| **`T1`** | `T1_AbstractModel` | `L1` | 语言语义、MVS-2A、分布式协议与 Wall 2 抽象模型的内部自洽性 | `proofs/lean4/Gift/**/*.lean`（`0 sorry`、`0` 自定义公理） | **已验证**（抽象模型层） |
| **`T2`** | `T2_ArtifactCert` | `L2` | 经物理隔离 Wall 2 独立验真的单工件契约、IR、内存与机器码属性 | `GFC3-v1 Raw` + 4 门 `VerdictMux` 捆绑验证 | **部分就绪**（Gate 1 就绪；Gates 2–4 推进中） |
| **`T2.5`** | `T2_5_ExtractedTcb` | **`L2.5`（唯一专用）** | 真实 Rust Wall 2 实现（`gift-tcb-core`、`gift-verdict-mux`）经 Charon/Aeneas 提取后的功能精化等价 | Charon LLBC + Aeneas Lean 4 提取精化定理 | **未闭合（0%）** |
| **`T3`** | `T3_CertifiedCodegen` | `L3` | 从 `.gift` 源语义经优化 IR 至目标机器码的端到端双模拟或翻译验证 | 后端具体小步双模拟精化证明 | **未闭合（0%）** |

### 1.3 统一有界证据格与正交门禁状态

所有静态、运行期、仿真与 Wall 2 验真结论 `MUST` 归属于同一有界交半格 $(\mathcal{E}_5, \sqcap, \bot, \top)$，复合裁决 `MUST` 取必选子项下确界 `meet(a, b) = min(a, b)`，空集合归约 `MUST` 返回底元 `Unproved`（$\bot$），严禁任何证据洗白（`E-VER-EVIDENCE-LAUNDERING`、`E-VER-LAUNDER`）：

$$\bot = \mathbf{Unproved}\;(0) \;\prec\; \mathbf{Trust}\;(1) \;\prec\; \mathbf{Runtime}\;(2) \;\prec\; \mathbf{Dst}\;(3) \;\prec\; \mathbf{Proven}\;(4) = \top$$

| 编码 | 规范等级 | 语义边界与别名映射 | 唯一合法产出平面 | 适用 Zone 基线 |
| :---: | :--- | :--- | :--- | :--- |
| `0` | **`Unproved`**（$\bot$） | 被拒、畸形、预算耗尽、未检查或空聚合结果 | 任意失败或空聚合 | 严格/生产模式一律拒绝 |
| `1` | **`Trust`**（亦称 `Trusted` 显式豁免） | 经显式审计签署的外部假设（Zone C FFI、`allow_legacy_cpu_ct = true`、签章豁免） | Plane 0 / Plane 4 显式豁免 | 仅限 Zone C 或显式豁免配置 |
| `2` | **`Runtime`** | 由确定性运行期防线强制兜底（`checked_*`、`within` 配额、`Outcome4::HALT`） | Plane 4 运行期 | Zone B/C（严格 Zone A 禁止静默降级） |
| `3` | **`Dst`** | 经锁定种子的确定性仿真与故障注入测试（`GFTREC01`）验证 | Plane 4 DST 引擎 | Zone B（需满足覆盖门禁） |
| `4` | **`Proven`**（$\top$） | 经物理隔离 Wall 2 TCB 失败关闭验真通过（`GFC3-v1` + Gates 1–4） | **仅限 Plane 2（Wall 2）** | Zone A/B/C 严格模式默认目标 |

**门禁极性与证据强度严格正交**：`VerdictMux` 门禁状态 `GateStatus ::= Passed (1) | Refuted (2) | Malformed (3) | Inconclusive (4)` 仅表达通过/反驳/畸形/未决四态极性，`MUST NOT` 复用 `Proven` 作为通过标记；任何 `Refuted`、`Malformed` 或 `Inconclusive` 门禁 `MUST` 将最终 `OverallVerdict` 置为拒绝并将聚合证据钳位至 `EvidenceLevel::Unproved`（`0`）。

## 2. 卫生逐义务双见证反空真、Wall 1 求解器与成本桥

### 2.1 与 21 词词法宪法对齐的 MECE 契约分类

Wall 1 验证条件生成器 `MUST` 通过单一类型化前端路径降级源码契约，严禁引入 21 词冻结词法之外的非法关键字（禁止 `require`/`ensure`），并严格区分声明式契约与控制流守卫：

| 关键字 | 规范类别 | 形式化验证义务 $(P, G)$ | 卫生前提作用域（禁止自假设） |
| :--- | :--- | :--- | :--- |
| **`always`** | 单态类型/模块不变式 $I(s)$ | 奠基 $\text{Init}(s_0) \implies I(s_0)$；归纳步 $I(s) \land \text{Trans}(s, s') \implies I(s')$ | 仅包含前置状态与先序不变式，`MUST NOT` 将待证目标 $I$ 自注入为自身前提 $P$ |
| **`keep`** | 跨转移关系/守恒律 $R(s, s')$ | $I(s) \land \text{Trans}(s, s') \implies R(s, s')$ | 前置不变式 $I(s)$ 与转移关系 $\text{Trans}(s, s')$ |
| **`never`** | 禁止状态谓词 $F(s)$（`always` 对偶） | $I(s) \land \text{Trans}(s, s') \implies \neg F(s')$ | 同 `always`，证明目标为 $G = \neg F$ |
| **`check`** | 控制流早退守卫（非声明式不变式） | 运行期或静态区间消解（`Outcome4`） | 局部控制流路径条件 |

### 2.2 逐义务卫生双见证反空真（`w_sat` + `w_viol`）

对任意验证义务 $(P, G)$，三项布尔可满足性判定 $(\text{SAT}(P),\; \text{SAT}(\neg G),\; \text{UNSAT}(P \land \neg G))$ 构成五类严格互斥完备的裁决划分：

1. **`ValidNonVacuous`**：$\text{SAT}(P) \land \text{SAT}(\neg G) \land \text{UNSAT}(P \land \neg G)$——唯一允许签发 `Proven` 证书的类别，必须同时携带前提可满足见证 **`w_sat`**（$w_{\text{sat}} \models P$）、目标非恒真见证 **`w_viol`**（$w_{\text{viol}} \models \neg G$）以及 $P \land \neg G$ 的真实 `GFC3-v1 Raw` 反驳证明（严禁使用伪造互补子句对绕过求解）。
2. **`VacuousPremise`**：$\text{UNSAT}(P)$——前提矛盾导致空真，失败关闭拒绝（`E-GFC3-MISSING-ANTI-TAUT`）。
3. **`TautologicalGoal`**：$\text{SAT}(P) \land \text{UNSAT}(\neg G)$——目标本身恒真导致契约退化，失败关闭拒绝（`E-GFC3-MISSING-ANTI-TAUT`）。
4. **`Refuted`**：$\text{SAT}(P \land \neg G)$——存在反例模型 $w_{\text{cex}} \models P \land \neg G$（同时见证 `w_sat` 与 `w_viol`），失败关闭拒绝并经 `GFTSPAN1` 投影具体反例。
5. **`Inconclusive`**：三项查询任一返回 `Unknown`（预算耗尽、理论不完备或基础设施中止）——一律失败关闭，严禁将 `Unknown` 混同为 `Unsat` 或 `VacuousPremise`。

### 2.3 Wall 1 非信任求解器引擎与确定性预算铁律

1. **严禁墙钟超时铁律**：Wall 1 全链路（Tier 1 进程内求解器、Tier 2/3 常驻子进程池与 MUS 诊断器）`MUST NOT` 使用系统墙钟时间作为终止或回退判据（`E-VER-WALLCLOCK-BANNED`）。Tier 1 仅以确定性 `Op-Count` 为硬上限；Tier 2/3 外部求解器（`z3`/`cvc5`）显式锁定 `rlimit` 与 `random_seed = 0` 并回读真实 `rlimit` 扣费；宿主管家对死锁子进程发送 `SIGKILL` 后 `MUST` 立即短路返回 `InfraAbort`，严禁静默回退至内置求解器或写入缓存。
2. **五分互斥 `UnknownReason`**：求解器未决原因 `MUST` 严格划分为五类互斥枚举：`BudgetExhausted`（确定性 `Op-Count`/`rlimit` 耗尽）、`IncompleteTheory`（超出片段如 `QF_NIA`/量词）、`BackendUnavailable`（外部求解器未安装）、`ProofVerificationFailed`（外部 `unsat` 缺少有效 `carcara`/`GFC3` 证书或外部 `sat` 模型未通过原始未化简 VC 求值核验）、`InfraAbort`（宿主强杀僵死子进程）。严格模式 `MUST NOT` 接受无证书的裸外部 `unsat`。
3. **默认调度与 `decide` / MARCO 健全性**：组合求解器默认按 `Tier1 -> External` 顺序执行；`range_cert` 区间综合器归属 Wall 1（`0 TCB`），打包 Octagon 分量硬锁 **$W_{\max} = 16$**，其区间消解结论 `MUST` 降级为 `GFC3-v1` `FARKAS_I256` 步交由 Wall 2 核验。`decide` 求解第二阶段（唯一性检查 `?h != M1`）遇 `Unknown` 时 `MUST` 失败关闭返回 `E-DECIDE-FUEL-EXHAUSTED`（严禁将 `Unknown` 升级为 `Unique`）；MARCO 枚举器预言机 `MUST` 为三值（`Sat | Unsat | Unknown`），遇 `Unknown` 立即中止而不得将其视为 `Unsat`。

| 层级 | 组成引擎 | 确定性硬界与证书桥接 |
| :--- | :--- | :--- |
| **Tier 1（进程内 `<5ms`）** | 预归约器 + `QF_IDL` + 打包 Octagon（**$W_{\max} = 16$**）+ EUF + 2-Rule ADT + AARA $d \le 2$ LP | 遇 `QF_NIA`、量词或超限分量立即 `Escalate`；反例 `Sat` `MUST` 在原始未化简 VC 上具体求值核验；成功直接输出 `GFC3-v1 Raw` |
| **Tier 2（常驻子进程池）** | `z3 -in -smt2` / `cvc5 --incremental --lang smt2` + **`carcara`** 证明细化器 | 零 C++ FFI 链接；`cvc5` 导出 Alethe 证明经 `carcara` 细化为 `GFC3-v1 Raw`；严格模式禁止裸 `unsat` |
| **Tier 3（异步 CLI/CI）** | Z3 Spacer CHC 归纳不变式与活性属性合成 | 合成不变式 `MUST` 回填为显式验证条件并导出 `GFC3-v1 Raw` 方可进入 Wall 2 |
| **MUS 诊断器** | `QuickXplain`（单 MUS）+ `MARCO`（多 MUS/MCS） | 硬上限 **`max_mus = 3`**，三值预言机，受独立确定性 `Op-Count`/`rlimit` 预算约束 |

### 2.4 五维成本幺半群分解与 Wall 1 -> Wall 2 成本证书桥

为确保 AARA 势能守恒的代数健全性，五维成本幺半群 `MUST` 拆分为加法子幺半群与高水位子幺半群的直积：

$$\mathbb{C} \;=\; \underbrace{(\mathbb{N}^4,\; \mathbf{0},\; +)}_{\mathbb{C}_{\text{add}} = (\kappa_{\text{steps}}, \kappa_{\text{alloc}}, \kappa_{\text{cow}}, \kappa_{\text{io}})} \;\times\; \underbrace{(\mathbb{N},\; 0,\; \max)}_{\mathbb{C}_{\max} = (\kappa_{\text{stack}})}$$

- **加法成本 $\mathbb{C}_{\text{add}}$**：由 Wall 1 求解定阶 $d \le 2$ 有理线性规划，将对偶 Farkas 见证降级为 `GFC3-v1 Raw` 中的 `FARKAS_I256` 与独立单比特 `RES_CONS` 步交由 Gate 1 线性时间验真（无法放电时报告 `E-COST-BOUND-UNPROVABLE`）；其中 $\kappa_{\text{cow}} = 0$ 同时受 Gate 2（`gift-mk-memir`）审计。
- **高水位栈成本 $\mathbb{C}_{\max}$**：不混入 AARA 势能加法，由 Gate 2（`gift-mk-memir`）对静态调用图 DAG 求解最长路径并强制验证 `max_stack <= 16_384`（`E-MEM-STACK-OVERFLOW`）。

## 3. Wall 2 12+3 零依赖微核拓扑与 `GFC3-v1 Raw` 契约

### 3.1 Tier 0：`gift-tcb-core` 与 `GFC3-v1 Raw` 冻结线协议

1. **红线与密码学**：`gift-tcb-core` 保持 `#![no_std]`、`#![forbid(unsafe_code)]`、字面 **0 外部依赖**、内联纯 Rust FIPS 180-4 SHA-256，`src/` 零内联 `#[cfg(test)]`、零任意 LOC/SLOC 上限（SLOC 仅作实时遥测）。
2. **48 字节固定小端头与防篡改摘要绑定**：
   - `0x00..0x08` `magic = "GFC3RAW\0"`；`0x08..0x0A` `version = 1`；`0x0A..0x0C` `flags`（Bit 0 `REQ_ANTI_TAUT = 0x0001` 强制 `w_sat`，Bit 1 `REQ_DUAL_WITNESS = 0x0002` 强制 `w_sat` 且 `w_viol`，Bits 2..15 保留全 `0` 即掩码 `0xFFFC`，非零报 `E-GFC3-BAD-HEADER`）；`0x0C..0x10` `payload_len`（硬上限 `64 MiB`）；`0x10..0x30` `cert_sha256`（32B）。
   - **完整头+VC+证明流防篡改承诺**：`vc_sha256 = SHA-256("GFC3-VC\0" || u64_le(|sec1|) || sec1 || u64_le(|sec2|) || sec2)`；头部 `cert_sha256` `MUST` 校验匹配 `SHA-256("GFC3-CERT-v1\0" || artifact_sha256 || header[0..16] || vc_sha256 || u64_le(|sec3|) || sec3)`（同时防 `flags` 与段 3 可塑性篡改；不匹配报 `E-GFC3-VC-MISMATCH`）。
3. **三段无间隙载荷与调用方工作区**：
   - **段 1**（`term_count: PrefixVarint-4` + 拓扑序 Term DAG，`child_id < node_id`，上限 `262_144`）；
   - **段 2**（`input_clause_count: PrefixVarint-4` + `[clause_flags:u8][lit_count:PV4][lit:PV4; lit_count]`，上限 `131_072`）：`clause_flags` 严格 MECE 三值 `{0x00 = 否定目标 !G, 0x01 = IS_PREMISE (P), 0x02 = IS_GOAL (G)}`（同时置位 `0x03` 或高位 `0xFC` 非零一律拒绝，报 `E-GFC3-BAD-HEADER`）；
   - **段 3**（8 操作码线性证明步流，上限 `524_288`，末尾 `remaining == 0 && derived_empty_clause == true`）。
   - **确定性 `u64` 配额与 `#![no_std]` 工作区**：总步数配额 `16u64 * (48u64 + payload_len as u64)`，每次 `FARKAS_I256` 乘加、每次 `EQ_CHAIN` 跳转与 `S3 EXT_CALL` 内部步均扣费，超限报 `E-GFC3-QUOTA`；为在不引入堆分配的前提下覆盖完整规范容量，`gift-tcb-core` `SHOULD` 通过调用方提供的 `#![no_std]` 切片工作区 `Gfc3Workspace<'w>` 运行。
4. **MECE 8 操作码 × `sub5` 严格分区（彻底封杀 `RES_CONS` 位掩码洗白）**：

| 操作码 (`tag[7:5]`) | 名称 | 合法 `sub5`（严格互斥） | 非法/保留 `sub5` 处理 | 产出子句 | 可导出空子句 `[]` |
| :---: | :--- | :--- | :--- | :---: | :---: |
| `0b000` | `RUP_ADD` | `0`（Hinted-RUP LRAT） | `1..=31` 拒绝（`E-GFC3-BAD-HEADER`） | 是 | `lit_count == 0` 时 |
| `0b001` | `EQ_CHAIN` | `0`（传递 `TRANS`）、`1`（同余 `CONG`） | `2..=31` 拒绝（`E-GFC3-BAD-HEADER`） | 是 | 否 |
| `0b010` | `ADT_RULE` | `0`（`ADT_DISJOINT`）、`1`（`ADT_INJECT`） | `2..=31` 拒绝（`E-GFC3-BAD-HEADER`） | 是 | 否 |
| `0b011` | `FARKAS_I256` | `0`（导出 `[]`）、`1`（导出 `Le`） | `2..=31` 拒绝（`E-GFC3-FARKAS-SIGN` / `E-GFC3-BAD-HEADER`） | 是 | `sub5 == 0` 时 |
| `0b100` | `ANTI_TAUT` | `0`（`w_sat` 核验所有 `IS_PREMISE` 为真）、`1`（`w_viol` 核验至少一条 `IS_GOAL` 为假，含 `ADT_PROJ` 求值） | `2..=31` 拒绝（`E-GFC3-MISSING-ANTI-TAUT`） | 否 | 否 |
| `0b101` | `DEL` | `0`（显式释放子句槽） | `1..=31` 拒绝（`E-GFC3-BAD-HEADER`） | 否 | 否 |
| `0b110` | `EXT_CALL` | `0..=3`（与 `invoked_ext_mask` 4 槽 `0x000F` 严格对齐：`0=ext-interval-pade`, `1=ext-polycone-sos`, `2=ext-lyapunov-cbf`, `3=ext-aara-log`） | `4..=31` 拒绝（`E-MUX-EXT-MASK`） | 是 | `out_lit_count == 0` 时 |
| `0b111` | `RES_CONS` | **严格单比特互斥选择子**：`0x01`（非负下界）、`0x02`（转移线性守恒）、`0x04`（预算闭合） | `0x00`、复合位掩码（`0x03`/`0x05`/`0x06`/`0x07`）及 `8..=31` 一律拒绝（`E-GFC3-RES-CONS`） | 是 | 否 |

- **终态双见证门禁**：段 3 结束时若 `REQ_ANTI_TAUT` 置位而未见合法 `sub5 = 0`（`w_sat`），或 `REQ_DUAL_WITNESS` 置位而未同时见合法 `sub5 = 0`（`w_sat`）与 `sub5 = 1`（`w_viol`），`MUST` 立即拒绝并报 `E-GFC3-MISSING-ANTI-TAUT`。

### 3.2 四门十二微核规范划分（`mk_mask` 位 `0..12` + 保留位 `13..15`）

Wall 2 由 **15** 个零外部依赖 crate 构成：`gift-tcb-core`（Bit 0）、12 个彼此零横向依赖的领域微核（Bits 1..12，`#![no_std]`、`#![forbid(unsafe_code)]`、`0` 内联测试）、`gift-verdict-mux`（`#![no_std]`、`#![forbid(unsafe_code)]`）与 `bin/gift-verifier`（`#![forbid(unsafe_code)]`），不设任意 SLOC 上限。全部 12 个微核 `MUST` 仅从原始字节工件独立重解析验证，严禁导出占位 `verify_stub` 函数或信任 Wall 1 摘要布尔标志。

四个顶层门禁对 `MK_VALID_MASK = 0x1FFF`（Bits `0..12`）构成 **100% 互斥完备划分**（两两按位与恒为 `0`，四门按位或恒等于 `0x1FFF`；Bits `13..15` 即 `0xE000` 永久保留全 `0`）：

| 顶层门禁 | `GateId` 位图 | 专属 `allowed_mk_mask` | 归属微核（`mk_mask` 位号） | 核心原始字节审计职责 |
| :--- | :---: | :---: | :--- | :--- |
| **Gate 1 (`Gate1Gfc3`)** | `0x01` | `0x0001` | `gift-tcb-core`（Bit `0`） | 核验 `GFC3-v1 Raw` 证明流、双见证反空真、单比特 `RES_CONS` 及 `S3` 扩展调用（唯一允许非零 `invoked_ext_mask` 的门禁） |
| **Gate 2 (`Gate2SrcMem`)** | `0x02` | `0x0006` | `gift-mk-src-za`（Bit `1`）、`gift-mk-memir`（Bit `2`） | 物理独立解析磁盘原始 Zone A UTF-8 源码字节流；解码原始 `MEMIR1` 审计线性 $\Box_1$ 消费闭环、零 `CowFallback` 与 DAG 最大栈界 `<= 16_384` |
| **Gate 3 (`Gate3MachSec`)** | `0x04` | `0x1878` | `gift-mk-mach-rv64`（Bit `3`）、`gift-mk-mach-a64`（Bit `4`）、`gift-mk-mach-x86`（Bit `5`）、`gift-mk-mach-wasm`（Bit `6`）、`gift-mk-mpk-x86`（Bit `11`）、`gift-mk-crypto-ct`（Bit `12`） | 审计 RV64/AArch64/x86-64/Wasm 确定性机器码指令白名单与栈帧完整性；扫描可执行段杜绝未授权 `WRPKRU`/`XRSTOR`；审计 `.text.gift_ct` 原始机器码满足 `G-CT-1..4` |
| **Gate 4 (`Gate4Domain`)** | `0x08` | `0x0780` | `gift-mk-epoch-lens`（Bit `7`）、`gift-mk-gpu-spirv`（Bit `8`）、`gift-mk-mmio-svd`（Bit `9`）、`gift-mk-rtic-srp`（Bit `10`） | 审计纪元迁移双向守恒、SPIR-V 结构化控制流与屏障一致性、`gift.lock` 锚定 SVD 的 MMIO 寄存器权限、SRP 优先级天花板与单栈无死锁闭环 |
| **保留位校验** | `0xF0 = 0` | `0xE000 = 0` | Bits `13..15` 永久保留全 `0` | 任意保留位非零一律失败关闭拒绝（`E-MUX-EXT-MASK` / `E-GFC3-BAD-HEADER`） |

### 3.3 Tier 2：`gift-verdict-mux` 无状态四门裁决聚合器

`gift-verdict-mux`（0 外部依赖、`#![no_std]`、`#![forbid(unsafe_code)]`、0 内联测试、零任意 SLOC 上限）`MUST` 强制执行以下五条不可绕过的聚合不变量：

1. **门禁所有权防伪造**：每条 `GateReport` `MUST` 满足 `r.mk_mask != 0 && (r.mk_mask & !r.gate.allowed_mk_mask()) == 0`，杜绝低权限门禁越权伪造其他门禁位图。
2. **扩展掩码隔离**：仅 `Gate1Gfc3` 允许携带非零 `invoked_ext_mask`；非 Gate 1 报告若 `invoked_ext_mask != 0`，或任何报告置位 `0xFFF0` 保留位、或超出当前 Profile 允许子集，均报 `E-MUX-EXT-MASK` 并拒绝。
3. **`domain_tag` 白名单校验**：`VerdictMux::record` `MUST` 校验 `report.domain_tag` 严格匹配所属 `GateId` 或其名下合法微核标签，不得仅校验非空。
4. **受封回执构造**：`GateReport` 内部字段 `MUST` 封装为私有，仅允许通过 `CoreReceipt` 受封构造器 `GateReport::from_receipt(...)` 生成，防止非可信调用方伪造 `Proven` 报告（`E-TCB-SELF-CERT`）。
5. **全字段签章摘要**：`attestation_sha256` `MUST` 按确定性顺序覆盖完整安全字段 `(gate, status, evidence, mk_mask, invoked_ext_mask, domain_tag_len, domain_tag, witness_digest)`，杜绝不同 `EvidenceLevel` 或 `mk_mask` 碰撞出相同签章摘要。

## 4. 零循环信任链证明与六类隐蔽循环破环铁律

Wall 2 信任依赖图 $G_{\text{TCB}}$ 严格满足分层偏序 $E_{\text{TCB}} \subseteq (V_2 \times V_1) \cup (V_2 \times V_0) \cup (V_1 \times V_0)$，**零环路且最大路径深度严格等于 2**（超限报 `E-TCB-OUT-DEGREE`）；Plane 1（Wall 1）不存在任何来自 $V_{\text{TCB}}$ 的信任入边。

| 编号 | 隐蔽循环风险 | 强制破环铁律 |
| :--- | :--- | :--- |
| **AC-1** | 硬件 SVD 描述漂移循环 | SVD 文件内容 SHA-256 `MUST` 静态锚定于 `gift.lock`，拒绝运行期合成输入 |
| **AC-2** | 前端解析共谋循环 | `gift-mk-src-za`（Gate 2）物理独立读取磁盘原始 UTF-8 字节，零共享 Wall 1 前端 |
| **AC-3** | 自举 Trusting Trust 循环 | Wall 2 发布二进制 `MUST` 通过 3 路异构自举 DDC（并纳入跨架构 DDC CI，失配报 `E-DDC-HASH-MISMATCH`） |
| **AC-4** | 求解器与证明核共享代数库 | Wall 1 与 Wall 2 零共享 crate，仅通过 `GFC3-v1 Raw` 纯字节流通信 |
| **AC-5** | 证明缓存重放/投毒循环 | Wall 2 完全无状态，不读取 `.gift_cache`；所有输入均从原始工件重算 SHA-256 |
| **AC-6** | 证据格自举洗白循环 | `gift-verdict-mux` 按 5 级有界格下确界合成 `ProfileVerdict`，任何 `Unproved`/`Trust`/`Runtime`/`Dst` 门禁不可被覆盖为 `Proven`（`E-VER-EVIDENCE-LAUNDERING`） |

## 5. Lean 4 形式化证明平面与三公理边界

`proofs/lean4/` 承担 Plane 3 的形式化元理论与机械提取验证，其可信基与覆盖边界 `MUST` 满足以下四条铁律：

1. **三公理硬白名单**：`lake exe axiom-check`（`proofs/lean4/Audit/AxiomCheck.lean`）`MUST` 仅允许 Lean 4 内核三条标准公理——**`propext`**、**`Classical.choice`**、**`Quot.sound`**。任何声明或传递依赖引入 `sorryAx`、自定义 `axiom`、`unsafe`、`partial`、`native_decide`（`Lean.ofReduceBool` / `Lean.trustCompiler`）均立即判定审计失败（`E-TCB-UNSAFE`）。
2. **100% 磁盘至导入全覆盖**：CI `MUST` 枚举 `proofs/lean4/Gift/` 下全部 `.lean` 源文件并校验其 100% 处于 `Gift.lean` 传递导入闭包与 `AxiomCheck` 审计范围内（杜绝磁盘孤立文件绕过公理审计）。
3. **强制证明层级与非目标声明**：每个 Lean 证明模块 `MUST` 声明精确证据标签（`T0_ConstantParity`、`T1_AbstractModel`、`T2_5_ExtractedTcb` 或 `T3_CertifiedCodegen`）及 `Non-Goals` 边界说明。线常量等价模块严格归属 **`T0`**，抽象语言/算法/Wall 2 模型归属 **`T1`**，均不得宣称为 `T2.5`（`L2.5`）或 `T3`。
4. **模块分类基准（96 个 `.lean` 文件全覆盖）**：`T0` 线常量等价模块 `1` 个、`T1` 抽象形式化模型 `93` 个、审计套件 `2` 个（`AxiomCheck.lean`、`GoldenVectors.lean`），合计 `96` 个 `.lean` 文件；`T2.5`（Charon/Aeneas 真实 Rust TCB 提取）与 `T3`（端到端后端双模拟）当前均为 `0` 个模块并保持公开未闭合状态。

## 6. Tier 2 `profile-crypto-ct`：`Wall 2C v2` 恒定时间规范

面向 `Direct x86_64-CT` / `AArch64-CT` / `RV64-CT` 落入独立 `.text.gift_ct` 节的密码学机器码，`profile-crypto-ct` 激活 **`Wall 2C v2`** 四门禁（`G-CT-1..4`），其中 `gift-mk-crypto-ct`（Gate 3，Bit `12`）复用 `gift-mk-mach-*` 同一指令边界解码摘要并校验与 Gate 2 传递的 `ct_abi_taint_sha256` 严格一致（严禁 CT 与普通代码解码边界错位绕过）：

| 门禁 | 强制机器码审计规则 |
| :--- | :--- |
| **`G-CT-1`** | **禁秘密依赖地址、控制流与间接调用**：任何源自 `Secret<T>` 污点寄存器的值 `MUST NOT` 流入条件跳转条件码、间接跳转目标或任何访存指令基址/变址偏移（违规报 `E-OBS-SECRET-LEAK`）；`.text.gift_ct` 内严禁不透明间接调用（`E-CT-INDIRECT-CALL`） |
| **`G-CT-2`** | **白名单恒定延迟 ALU 指令集**：秘密污点寄存器仅允许参与目标架构经核准的恒定延迟整数/位运算与无分支条件选择（`cmov`/`csel`/RV64 `Zicond` 或掩码选择），严禁可变周期除法（`div`/`idiv`）与非恒定延迟乘法变体 |
| **`G-CT-3`** | **禁 Red Zone 与严格先清零后退栈顺序**：`Direct x86_64-CT` 强制禁用 Red Zone（`-mno-red-zone`）；CT 尾声 `MUST` 按严格顺序先用 `vpxor`/`eor` 清零触碰过的向量/SIMD（含 x86-64 `vzeroupper`、`AArch64` `V0..V7/V16..V31` 及 `V8..V15` 高 64 位）与 Caller-Saved 通用寄存器及条件标志（`RFLAGS`/`nzcv`），再覆写清零栈帧局部变量槽，最后恢复 Callee-Saved 寄存器并覆写其保存槽后退栈（`ret`） |
| **`G-CT-4`** | **分架构硬件恒定时间门控**：ARM64 [`FEAT_DIT`](https://support.arm.com/documentation/ddi0601/2026-09/AArch64-Registers/DIT--Data-Independent-Timing) 入口 Save-Enable、出口 Restore 旧 `PSTATE.DIT`；x86-64 启动期校验 Intel [`USER_DOITM`](https://www.intel.com/content/www/us/en/content-details/932747/user-doitm-and-sup-doitm-extensions-architecture-specification.html)/内核 `DOITM` 或 AMD 核准恒定延迟微架构白名单；RISC-V [`Zkt`](https://docs.riscv.org/reference/isa/v20260120/unpriv/scalar-crypto.html) 于启动期经 `riscv_hwprobe` 静态校验。缺乏硬件支持时严格模式失败关闭（`E-CT-NO-HW-DIT`），显式配置 `allow_legacy_cpu_ct = true` 则将门禁证据降级为 `Trust`（`GateStatus::Passed`, `EvidenceLevel::Trust`） |

- **纵深复核**：在 CI 离线纵深防御层，密码学内核指令选择规则 `SHOULD` 结合 [`VeriISLE`](https://cfallin.org/pubs/oopsla2025_arrival.pdf) 等价性验证与 [`BINSEC/Rel`](https://github.com/binsec/rel) 关系型符号执行进行二次独立复核（均归属 Plane 1/CI，不计入 Wall 2 TCB）。
