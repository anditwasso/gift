# Gift Ω 规范第 08 章：双墙形式化验证、de Bruijn 内核、诚实边界与零停机演进宪法

> **文档状态**：Pure Design Specification（Gift Ω 规范体系 · 第 08 章）  
> **适用范围**：`gift-verify`（Wall 1）、`gift-verifier`（Wall 2）、`gift-vm`（Comptime / 差分预言机）、`gift-pkg`（零 RCE 供应链与滚动演进）、`gift-diag`（正交诊断宪法）  
> **核心信条**：*绝不信任任何复杂求解器、AI 模型或构建脚本；仅信任极简、独立、无 `unsafe` 的证明核查内核；对数学与物理的五大根本不可能性保持绝对诚实。*

---

## 目录

1. [de Bruijn 准则与双墙验证架构（Dual-Wall Verification）](#1-de-bruijn-准则与双墙验证架构dual-wall-verification)
2. [五大根本不可能性与残余风险账本（Honest Boundary & Residual Risk Ledger）](#2-五大根本不可能性与残余风险账本honest-boundary--residual-risk-ledger)
3. [零停机滚动演进与零 RCE 供应链安全](#3-零停机滚动演进与零-rce-供应链安全)
4. [正交诊断宪法：从 466 个历史碎片到 8 前缀统一体系](#4-正交诊断宪法从-466-个历史碎片到-8-前缀统一体系)

---

## 1. de Bruijn 准则与双墙验证架构（Dual-Wall Verification）

现代形式化验证编译器（如 Dafny、F*、Verus）普遍面临一个结构性隐患：**信任基膨胀（TCB Bloat）**——一旦将数十万行 C++ SMT 求解器（Z3/cvc5）、启发式量词实例化器、甚至大语言模型（LLM）直接纳入可信计算基（Trusted Computing Base, TCB），求解器中的一个细微 Bug 或 AI 的一次幻觉就会导致假定理被静默放行。

Gift Ω 吸收 `ai_repo` Rule 34（零循环信任与编译器零内置 AI 铁律）与 `Vol3` 证明承载架构，确立 **de Bruijn 准则（de Bruijn Criterion）** 为最高验证宪法：

> **Gift Ω de Bruijn 准则**：证明的**搜索（Proof Search）**可以任意复杂、并行、启发式、甚至由外部人类或 AI 协助；但证明的**核查（Proof Checking）**必须由一个极简、独立、确定性、无 `unsafe`、无网络、无外部求解器依赖的内核完成。凡未经 Wall 2 内核独立核验通过的命题，永远不得获得 `Proven` 证据等级。

### 1.1 双墙总体架构图

```text
+======================================================================================+
|                    WALL 1: 不可信证明生产组合 (Untrusted Proof Producer)               |
|                    Crate: gift-verify (位于 TCB 之外，可任意扩展与并行)                 |
+======================================================================================+
|                                                                                      |
|  [外部用户态协同层 (External-User-Only, zero_ai_inside_compiler: true)]                |
|    • 人类工程师 / 外部 AI Agent 编辑源代码中的 `decide "..."` 类型化洞                  |
|    • 外部离线 CEGIS 辅助工具 (仅输出源码级 ghost 注解/引理，严禁改写 requires/ensures)   |
|                                         │ (仅写入 .gift 源码，经编译前端重新解析)       |
|                                         ▼                                            |
|  [Tier 1: 进程内纯 Rust 快速求解器 (< 5ms 硬上限, 覆盖 ~80-90% VC)]                    |
|    • simplify.rs: i128 常量折叠 + 单次线性等式 SSA 消元 (如守恒式直接折叠为 0 == 0)     |
|    • sat.rs:      有界 CDCL(T) (2-WL, 1-UIP, 原生 GFC1 RUP 记录, 冲突上限可配置)       |
|    • euf_adt.rs:  可回溯同余闭包 (CC 证明森林) + 双规则无环 ADT (Disjoint/Inject)      |
|    • idl.rs:      i128 差分逻辑 QF_IDL + 区间抽象解释 + 单变量欧氏收紧 (SPFA 负环->Farkas)|
|                                         │ Escalate(<0.1ms)                           |
|                                         ▼                                            |
|  [Tier 2: 持久化 SMT-LIB2 子进程工作池 (50ms LSP / 2s CLI, 零 C++ FFI)]                |
|    • 并行竞速: `z3 -in -smt2` (QF_LIA/QF_NIA/MARCO MUS/反例模型)                      |
|               `cvc5 --incremental --produce-proofs --proof-format-mode=alethe`       |
|    • 证明精化: `carcara` (位于 Wall 1 内部) 校验 Alethe 并降级为紧凑 `GFC1 v2` 字节码   |
|    • 进程卫生: 每 100 次查询自动回收；超时立即 SIGKILL，绝不拖垮 LSP/编译器进程         |
|                                         │ Async (CLI / CI)                           |
|                                         ▼                                            |
|  [Tier 3: Z3 Spacer CHC 异步不变量神谕 (5s-30s)]                                      |
|    • `(set-logic HORN)` / `:fp.engine spacer` 发现循环不变量与活性排名函数             |
|    • 候选不变量必须回灌 Tier 1/2 重新生成 4 条基态 Floyd-Hoare VC 的 `GFC1 v2` 证书     |
|                                         │ On `unknown`                               |
|                                         ▼                                            |
|  [Tier 3.5: 确定性仿真测试与反例证伪器 (DST + Fuzzing)]                                |
|    • `spec { simulate ... with Chaos }` + `proptest` / `bolero` 快速证伪假定理         |
|    • `ddmin_dst` 确定性最小化反例缩减，生成可直接运行的 `example` 复现用例              |
|                                                                                      |
+======================================================================================+
                                          │
                    仅通过不可变二进制契约传递：`GFC1 v2` 证书 + `PredAst` 哈希
                    (绝不传递 Z3 对象、AST 指针、缓存句柄或隐式信任标记)
                                          ▼
+======================================================================================+
|                    WALL 2: 极简独立可信核查内核 (Trusted Proof Checker)                |
|                    Crate: gift-verifier (唯一验证 TCB)                                |
+======================================================================================+
|  • 编译铁律: `#![forbid(unsafe_code)]`, 极简依赖集合 `{syn, sha2}` (无任意 LOC 上限)   |
|  • 物理隔离: 零 Z3/cvc5、零网络 I/O、零文件系统缓存读取、零 AI、零过程宏                |
|  • 核心职责:                                                                         |
|      1. 校验 `GFC1 v2` 头哈希与 `M0-ANF` `PredAst` 规范哈希逐字节绑定                  |
|      2. 逐步回放并核查操作码 `0x01..0x0B` (含 `0x08 EuclidScale`、`0x0B IntervalCert`) |
|      3. 强制核查非空真性见证 `AntiTautologyWitness` (`SAT(P) && SAT(!P)`)              |
|      4. 在 `--strict` / Zone A 发布态硬拒绝 `0xFF TrustedExternal` 与未闭合 `hole`     |
|  • 唯一输出: `ACCEPT(ProvenCertHash)` | `REJECT(VerifierError)`                      |
+======================================================================================+
```

### 1.2 Wall 1（不可信证明生产组合）设计细则

#### 1.2.1 编译器零内置 AI 铁律（Absorbing `ai_repo` Rule 34）

Gift Ω 在架构层面硬编码以下不可变元数据与安全边界：

```toml
# 编译器内部编译期常量契约（不可通过任何 CLI 标志覆盖）
zero_ai_inside_compiler = true
ai_role = "EXTERNAL_USER_ONLY"
```

1. **零模型、零权重、零网络**：`giftc`、`gift-verify`、`gift-verifier`、`gift-vm` 的二进制产物中绝对不包含任何神经网络权重、推理引擎、Prompt 模板或外部 LLM API 客户端。离线环境下的构建与验证结果在任意时间、任意机器上 100% 字节级确定。
2. **外部用户态协同（External-User-Only）**：无论是人类工程师还是外部 AI Agent，都处于完全相同的“外部用户”位置——通过编辑 `.gift` 源码中的 `decide "..."` 类型化洞（4 阶段生命周期：`Unresolved -> Proposed -> Checked -> Closed`）或运行独立于编译器之外的辅助命令（如外部 CEGIS 脚手架读取 `gift.diag.v1` JSON 诊断并写回 ghost 注解）参与开发。
3. **语法级防篡改闸门**：外部工具若尝试生成辅助引理，只能补充 `spec` 块中的 ghost 断言或归纳提示；任何对 `requires`/`ensures` 业务契约或可执行代码的修改都必须经过人类代码评审与完整的 Wall 1 -> Wall 2 重新验证。
4. **严格禁止发布态残留洞**：`decide "..."` 在开发态允许编译运行并在执行到该洞时触发显式 `Halt`；在 `gift build --strict` 或 Zone A 发布构建中，任何未闭合的 `decide` 洞直接触发 `E-VER-UNRESOLVED-HOLE` 编译失败。

#### 1.2.2 四级分层求解组合（Portfolio）

| 层级 | 引擎与实现 | 典型延迟预算（可于 `gift.toml [limits.*]` 配置） | 核心能力与覆盖域 | 证明输出路径 |
| :--- | :--- | :--- | :--- | :--- |
| **Tier 1** | 进程内纯 Rust (`simplify` + `sat` + `euf_adt` + `idl`) | `< 5ms`（同步 LSP） | 区间抽象解释、`QF_IDL`、单变量欧氏除法收紧、EUF、2-规则无环 ADT、SSA 守恒消元（覆盖约 80%–90% 切片边界、枚举状态机与资金守恒 VC） | 直接记录原生 `GFC1 v2`（`0x01` RUP、`0x03` CC、`0x04/0x05` ADT、`0x06` 单位权重 Farkas、`0x0B` IntervalCert） |
| **Tier 2** | 持久化 SMT-LIB2 工作池（`z3 -in -smt2` ∥ `cvc5 --produce-proofs=alethe`） | `50ms` LSP / `2s` CLI | 多变量 `QF_LIA`（单纯形 + 分支定界）、`QF_NIA`（McCormick / CAD）、`MARCO` MUS/MCS 最小不可满足核、反例模型提取 | `cvc5` Alethe 证明经 Wall 1 内 `carcara` 精化并降级为 `GFC1 v2`（`0x01..0x0B`）；开发态允许缓存 `z3` 结果为 `0xFF`（发布态禁用） |
| **Tier 3** | 异步 Z3 Spacer CHC（`:fp.engine spacer`） | `5s–30s`（异步 CLI / CI） | 循环不变量自动综合、归纳数据结构性质、有限活性/终止排名函数 | 仅作**不变量神谕**：生成的候选不变量必须构造 4 条基态 Floyd-Hoare VC（Init / Consecution / Post / Termination），回灌 Tier 1/2 输出 `GFC1 v2` |
| **Tier 3.5** | DST 与覆盖引导证伪（`simulate ... with Chaos` + `proptest` + `bolero`） | `200ms` LSP / `2s` CLI | 当求解器返回 `unknown` 时优先证伪假定理；执行分布式混沌注入、边界值收缩与状态空间探索 | 输出 `Dst` 级证据或经 `ddmin_dst` 最小化的可执行反例（永远无法提升为 `Proven`） |

### 1.3 Wall 2（`gift-verifier` 极简可信内核）与 `GFC1 v2` 证书规范

#### 1.3.1 TCB 卫生宪法（零任意行数上限，极简依赖面）

Gift Ω 废除拍脑袋的“硬编码行数上限”（Class 2 非物理限制），改以**结构性 TCB 最小化**作为 Class 1 不可变定律：

1. **零 `unsafe` 铁律**：`gift-verifier/src/lib.rs` 顶部强制 `#![forbid(unsafe_code)]`，禁止一切原始指针、FFI、内联汇编或 `transmute`。
2. **极简依赖集合**：`Cargo.toml` 仅允许依赖 `{syn, sha2}`（分别用于规范化 `PredAst` 语法校验与密码学哈希绑定），**严禁**引入 `z3`、`cvc5`、`carcara`、网络库、异步运行时、序列化框架或过程宏。
3. **零表面语法与编译期膨胀（+0 Wall 2 TCB）**：所有表面语法糖、`P3.75 const` 常量求值、`std.reflect` 结构反射、以及 `derive` 展开，全部在降级为极简核心 `M0-ANF` 之前完成。Wall 2 永远只看到规范化后的 `PredAst` 与 `GFC1 v2` 二进制流。
4. **纯函数接口**：`verify_cert(vc_pred_ast_bytes: &[u8], cert_bytes: &[u8], mode: VerifyMode) -> Result<ProvenDigest, VerifierError>` 无全局可变状态、无文件系统读写、无系统时钟读取。

#### 1.3.2 `GFC1 v2` 二进制证明证书格式与核心操作码

```text
+-----------------------------------------------------------------------------+
| GFC1 v2 Certificate Binary Layout (Little-Endian, Canonical Deterministic)  |
+------------------+----------+-----------------------------------------------+
| 字段             | 长度     | 说明                                          |
+------------------+----------+-----------------------------------------------+
| magic            | 4 bytes  | ASCII "GFC1" (0x47 0x46 0x43 0x31)            |
| version          | 1 byte   | 0x02 (GFC1 v2)                                |
| flags            | 1 byte   | bit0: STRICT_NO_FF; bit1: HAS_NON_VACUITY     |
| vc_ast_sha256    | 32 bytes | SHA-256("GIFT:VC:V2" || canonical_pred_ast)   |
| anti_taut_offset | 4 bytes  | 指向 Non-Vacuity Witness 段的字节偏移         |
| step_count       | 4 bytes  | 证明步骤总数 N (拓扑序，仅允许引用已推导 ID)   |
| steps[0..N]      | 变长     | [step_id: u32][opcode: u8][payload_len: u32][payload] |
| anti_taut_block  | 变长     | AntiTautologyWitness (SAT(P) 与 SAT(!P) 模型) |
| cert_sha256      | 32 bytes | 对上述全部字节的 SHA-256 完整性封印           |
+------------------+----------+-----------------------------------------------+
```

**`GFC1 v2` 完备操作码表（Wall 2 逐条独立核查）**：

| Opcode | 助记符 | 数学规则 / 核查算法（纯精确整数 `i128` / `BigInt` 算术，零浮点） | 典型应用场景 |
| :--- | :--- | :--- | :--- |
| `0x01` | `RUP` | Reverse Unit Propagation（逆向单位传播）：验证子句 $C$ 在当前子句集下加入 $\neg C$ 后经纯单位传播导出空子句 $\bot$ | Tier 1 CDCL / `cvc5` 布尔骨架 |
| `0x02` | `Resolution` | 二元归结：$(A \vee l) \wedge (B \vee \neg l) \vdash (A \vee B)$，检验枢轴文字 $l$ 精确互补 | Alethe 证明归结步骤 |
| `0x03` | `Congruence` | 同余闭包：$a_1=b_1 \wedge \dots \wedge a_k=b_k \vdash f(a_1,\dots,a_k)=f(b_1,\dots,b_k)$ 及自反/对称/传递链 | 纯函数等式、字段访问推理 |
| `0x04` | `AdtDisjoint` | 代数数据类型构造子互斥：$C_i(\vec{x}) \neq C_j(\vec{y})$（当 $i \neq j$） | 枚举状态机、`Option`/`Result` |
| `0x05` | `AdtInject` | 构造子单射：$C_i(x_1,\dots,x_k) = C_i(y_1,\dots,y_k) \vdash x_m = y_m$ | 模式匹配解构 |
| `0x06` | `Farkas` | Farkas 引理：给定非负整数/有理乘子 $\lambda_i > 0$，核验 $\sum \lambda_i (\vec{a}_i \cdot \vec{x} - b_i) = 0 \cdot \vec{x} + c$ 且 $c > 0$（矛盾） | `QF_IDL` 负环（$\lambda_i=1$）与 `QF_LIA` 线性不等式 |
| `0x07` | `BoundedMap` | 基态有限映射公理：Read-over-Write（`get(set(m,k,v), k) == v` 与 $k_1 \neq k_2$ 帧条件）及基数界 `len <= CAP` | Zone A `BoundedMap`、SoA 账本 |
| `0x08` | `EuclidScale` | **欧氏精确缩放公理**：校验定点数/汇率转换 $q = \lfloor (a \cdot r + \text{bias}) / 10^s \rfloor$ 满足 $0 \le (a \cdot r + \text{bias}) - q \cdot 10^s < 10^s$ 且无 `I256` 溢出 | `Decimal<S>`、`Money<C>`、`FxQuote`/`FxLeg` 跨币种守恒 |
| `0x09` | `BitVecExact` | 有界位向量精确等价 / 溢出界展开（`checked_add`/`checked_sub` 上下界语义与 `i128` 映射一致性） | 算术溢出证明、位掩码校验 |
| `0x0A` | `PolyCone` | 多项式锥 / 平方和（Positivstellensatz / McCormick 包络）：核验 $\sum c_i P_i(\vec{x}) + \sum d_j Q_j(\vec{x})^2 < 0$ 的符号多项式恒等式 | 非线性金融公式、费率乘积上界 |
| `0x0B` | `IntervalCert` | **有向舍入区间证书**：以纯精确整数上下界 $[L, U]$ 逐算子回放加/减/乘/除/截断规则，核验目标变量区间与否定目标区间交集为空（$[L_1, U_1] \cap [L_2, U_2] = \emptyset$） | Tier 1 区间抽象解释、非线性乘除安全边界快速封口 |
| `0xFF` | `TrustedExternal` | **外部占位标记（仅开发态 LSP 缓存 Z3 `unsat`）**：在 `VerifyMode::Strict` 或 Zone A 发布构建中 **Wall 2 无条件返回 `REJECT(E-VER-UNTRUSTED-OPCODE)`** | 仅限本地 `--dev` 快速迭代 |

#### 1.3.3 非空真性防线（Non-Vacuity / Anti-Tautology Check）

形式化验证中最隐蔽的灾难之一是**空真（Vacuous Truth）**：例如前置条件 `requires x > 10 && x < 5` 自相矛盾，或状态机某条迁移路径的守卫条件永假，此时任何荒谬的后置条件 `ensures balance == 999999999` 都能由 $\bot \Rightarrow P$ 完美“证明”通过。

Wall 2 `gift-verifier` 内置**非空真性核查闸门**：

1. **双向可满足见证（`AntiTautologyWitness`）**：对于每一个非平凡的 `spec` 前置条件 $R$、状态迁移守卫 $G$ 与 `verify()` 策略谓词 $P$，Wall 1 必须在 `GFC1 v2` 的 `anti_taut_block` 中附带两个具体的基态赋值模型：
   - **正向可达模型 $M^+$**：Wall 2 用确定性求值器（严格遵守 Gift `checked` 溢出语义，杜绝 SMT 无界整数与运行时溢出语义脱节）计算 $\text{eval}(P, M^+) = \text{Ok}(\text{true})$，证明规则不是恒假/空真。
   - **反向拦截模型 $M^-$**（适用于 `verify()` 策略谓词与安全不变量）：计算 $\text{eval}(P, M^-) = \text{Ok}(\text{false})$，证明策略不是恒真/摆设（如误写成 `x >= 0 || x < 0`）。
2. **可达性诊断**：若某条 `from A -> B` 状态迁移或 `requires` 子句不存在 $M^+$，编译器触发 `W-VER-VACUOUS-SPEC`（在 `--strict` 下升级为阻断错误 `E-VER-VACUOUS-SPEC`），并调用 `MARCO` MUS 指出导致前置条件矛盾的最小子句集合。

### 1.4 严格证据格（Strict Evidence Lattice：`Proven > Dst > Trust`）

并非所有工程属性都能或都应当用 SMT 证明（例如跨网络超时行为或第三方银行 API 的业务 SLA）。Gift Ω 将所有验证结论统一纳入一个**三层严格偏序证据格（Evidence Lattice）**，以彻底杜绝“证明洗白（Proof Laundering）”：

```text
                Proven   (最高等级：经 Wall 2 核查通过的 GFC1 v2 数学证明)
                  │
                  ▼  (严格偏序：Proven > Dst > Trust)
                 Dst     (中等级：经确定性仿真测试 simulate / Chaos / 属性测试覆盖)
                  │
                  ▼
                Trust    (最低等级：显式人工背书 `by trust`，含工单号/负责人/过期日)
```

#### 1.4.1 格代数与反洗白定律（Zero Proof Laundering）

设任意契约或引理 $A$ 的证据等级为 $\mathcal{E}(A) \in \{\text{Proven}, \text{Dst}, \text{Trust}\}$。若命题 $B$ 的推导依赖前提集合 $\{A_1, \dots, A_k\}$，则 $B$ 的最大可达证据等级受下确界（Meet, $\sqcap$）约束：

$$\mathcal{E}(B) \preceq \bigsqcap_{i=1}^{k} \mathcal{E}(A_i)$$

- **反洗白铁律（`E-VER-ASSUMPTION-WEAKER-THAN-PROOF`）**：若函数、引理或 `spec` 声明要求 `Proven` 等级，但其证明体或调用链中依赖了任何 `Dst` 或 `Trust` 等级的公理、外部假设或未验证边界，编译器立即拒绝并报错 `E-VER-ASSUMPTION-WEAKER-THAN-PROOF`，列出完整的依赖降级链。
- **`by trust` 显式治理与 `--emergency-hotfix` 隔离**：
  - 声明 `by trust` 必须在 `spec` 中显式给出审计元数据（如 `ticket`, `owner`, `expires`），该标记会自动传播至 `GFI1 v2` 接口摘要与发布清单（SBOM/Provenance），任何下游调用方一眼可见。
  - 线上紧急止血标志 `--emergency-hotfix` 允许在 CI 审计记录下临时放行带过期时间的 `Trust` 节点，但**绝对禁止**将其伪装或签发为 `Proven` 证书；其产出的二进制携带不可擦除的 `HOTFIX_UNPROVEN` 印记，超过 TTL 后 CI 自动熔断。

```gift
// Gift Ω 零-@ 语法示例：显式证据分层与反洗白边界
spec LedgerConservation {
    // 默认最高等级 Proven：必须产出 GFC1 v2 证书并过 Wall 2 核查
    invariant total_supply_conserved(before: Ledger, after: Ledger) {
        after.sum_balances() == before.sum_balances()
    }

    // 显式 Dst 等级：分布式混沌网络下的最终一致性属性
    simulate partition_recovery(cluster: Cluster) with Chaos {
        // 确定性注入分区、丢包、时钟偏移并验证账本最终收敛
        cluster.heal_and_reconcile()
        assert cluster.all_nodes_converged()
    }

    // 显式 Trust 等级：外部清算行物理对账窗口（绝不能被 Proven 引理引用）
    axiom bank_clearing_window(tx: WireTransfer) by trust(
        ticket: "SEC-2026-419",
        owner: "treasury-risk",
        expires: "2027-01-31"
    ) {
        tx.settled_within_hours <= 72
    }
}
```

---

## 2. 五大根本不可能性与残余风险账本（Honest Boundary & Residual Risk Ledger）

任何宣称“100% 消除一切 Bug 与风险”的语言或验证工具都在违背数学与物理定律。Gift Ω 的核心工程哲学是：**清晰划出可证明边界与不可跨越的数学/物理极限，对五大根本不可能性分别部署业界最优的纵深工程缓解方案，并把无法消除的残余风险白纸黑字记入风险账本。**

### 2.1 不可能性 1：停机问题、Rice 定理与 Hilbert 第十问题（`QF_NIA` 不可判定性）

- **不可跨越的极限**：对任意图灵完备程序，不存在全自动且完备的停机判定器（Turing 1936）、非平凡语义等价判定器（Rice 1953）或无约束非线性整数算术 `QF_NIA` 判定器（Matiyasevich 1970）。
- **Gift Ω 工程缓解策略**：
  1. **Zone A 有界全函数隔离（Bounded Totality）**：核心业务规则与资金内核运行在 Zone A（`core_m0`），强制无环 `M0-ANF`、字典序终止测度 `(rank(F), |B|)`、有界量词与无堆分配，将停机问题转化为可判定子集。
  2. **Zone B/C 显式让出与有限超时**：通用循环与长时工作流位于 Zone B/C，必须通过 `PersistedCps` 显式让出点与有限 `after(d)` 超时边界受控运行。
  3. **Wall 1 诚实失败闭环（Never Fake Proof）**：当 `QF_NIA` 或复杂推理超出 Wall 1 组合（Tier 1 -> Tier 2 `z3`/`cvc5` + `carcara` -> Tier 3 Spacer -> Tier 3.5 证伪器）的预算时，编译器**绝不伪造证明或静默降级**：
     - 开发态（`--dev`）：发出 `W-VER-SOLVER-LIMIT`，显式降级为运行时守卫并提示反例或 ghost 引理模板；
     - 严格态（`--strict` / Zone A 发布）：硬失败并返回 `E-VER-SOLVER-LIMIT` 或 `E-VER-UNRESOLVED-HOLE`，附上 `MARCO` MUS 与最小反例/边界见证，交由外部人类或外部 AI 补充代数切分或 ghost 引理。
- **残余风险边界**：Zone B/C 中的无界循环仍需依赖运行时超时/看门狗熔断；高度非线性的 `QF_NIA` 规范可能需要人工提供辅助代数引理或重述为 `EuclidScale`/`PolyCone` 形式。

### 2.2 不可能性 2：规范与真实意图鸿沟（Spec-to-Intent Gap）

- **不可跨越的极限**：形式化验证永远只能证明 $\text{Code} \models \text{Spec}$，永远无法数学证明 $\text{Spec} \models \text{HumanIntent}$。若业务规范本身写反、漏掉边界条件或存在空真，程序会“完美地实现一个错误意图”。
- **Gift Ω 工程缓解策略**：
  1. **Wall 2 非空真性核查**：强制校验 `AntiTautologyWitness`（`SAT(P) && SAT(!P)`），在编译期直接击毙恒真摆设与恒假空真规范。
  2. **三位一体可执行验证谱系**：在零-`@` `spec` 块中同时支持具体业务样例 `example`、性质测试 `property` 与确定性混沌仿真 `simulate ... with Chaos`；通过 `ddmin_dst` 自动缩减出人类一眼能看懂的最小反例。
  3. **规范变异测试（`gift verify --mutate-spec`）**：自动对 `spec` 谓词施加边界算子变异（如 `<=` 变为 `<`、`+` 变为 `-`），检验 `example` 与 `property` 套件能否杀死变异体，暴露薄弱或失真的规范。
  4. **最小不可满足核（`MARCO` MUS）与 `decide` 洞**：将抽象的逻辑冲突翻译回业务字段级最小矛盾集，配合人类/外部 AI 对 `decide "..."` 洞的逐步细化对齐意图。
- **残余风险边界**：若规范作者、业务需求文档与人工编写的 `example` 共享同一个错误的领域假设，工具无法凭空发现该业务认知错误。

### 2.3 不可能性 3：外部世界预言机漂移与物理副作用（External Oracle Drift）

- **不可跨越的极限**：进程边界之外的现实世界不受本机证明约束——支付网关（如 Stripe）可能静默变更字段语义、银行电汇可能在 3 天后发生退票、仓库物理库存可能被盗或人工误操作。
- **Gift Ω 工程缓解策略**：
  1. **入口污点隔离与契约金丝雀（Ingress Schema Canaries）**：一切外部输入强制包裹为 `Untrusted<T>`，必须经过显式 `verify()` 边界（`SyntaxValidated -> PolicyVerified`）方可进入内部核心；边界层部署 `jsonschema` 漂移金丝雀与 `Observe` 告警，第一时间捕获上游字段语义漂移。
  2. **三层 E2 外部副作用分级与 Outbox**：外部写操作在类型层面强制归类为 `IdempotentE2`、`ReconcilableE2`（重试前强制先查询对端状态）或 `OpaqueNonIdempotentE2`（超时即触发 `AMBIGUOUS_HALT` 闭环升级，禁止盲目重试）；配合 `DISPATCHING(epoch, fence_token)` CAS 防脑裂。
  3. **三方持久化对账 Saga（`std.reconcile`）**：内建流式对账引擎（支持 50GB+ 流式 CSV / MT940 / ISO20022 账单），定期将本地账本、外部通道回执与银行清算文件三方核对，自动触发差异工单或补偿事务。
  4. **黑匣子飞行记录仪与影子回放（`GFTREC01` Shadow Replay）**：生产态按采样或全量录制外部 I/O 边界事件至 `GFTREC01`，支持离线 `gift replay` 确定性影子回放与新版本回归比对。
- **残余风险边界**：物理世界偏差在下一个对账周期之前处于不可观测窗口；若外部 API 返回语法完全合法但业务数值错误的响应，需依赖下游对账与风控阈值拦截。

### 2.4 不可能性 4：*Trusting Trust*、硬件故障与编译器 TCB（Hardware / Compiler TCB）

- **不可跨越的极限**：软件层面的数学证明无法抵御 DRAM 宇宙射线位翻转、Rowhammer、Spectre/Meltdown 微架构侧信道，也无法独自证明底层 CPU 硅片、OS 内核或自举编译器（`rustc`/LLVM）未被植入 Ken Thompson 式的 *Trusting Trust* 后门。
- **Gift Ω 工程缓解策略**：
  1. **三路差分执行预言机（Practical Diverse Double-Compiling / DDC）**：`gift test --diff-backends` 对 `core_m0` 与 `simulate` 语料同时在三条独立路径执行并逐字节比对 `BLAKE3(GFCBOR1(StepDecision, State'))` 与 `GSP2` 检核点（任一差异立即报 `E-VER-DIFF-MISMATCH` 并缩减）：
     - 路径 A（生产后端）：`rustc` + LLVM；
     - 路径 B（异构代码生成后端）：`rustc` + `rustc_codegen_cranelift`（Linux x86_64 可选第 4 路 `gcc` 后端）；
     - 路径 C（零 `rustc` 独立解释器）：由独立固定自举链编译的 `gift-vm` 直接解释执行 `CirBody`——彻底打断共享 `rustc` 前端/MIR TCB。
     - 同时对 Wall 2 `gift-verifier` 本身执行 LLVM vs Cranelift 双后端编译，校验其对全部 `GFC1 v2` 证书与红队向量输出 100% 一致的 `ACCEPT/REJECT` 裁决。
  2. **跨 OS 封闭可复现构建与 SLSA L3/L4 溯源**：`gift build --verify-repro` 在两套独立构建镜像（如 Debian 与 Alpine/Nix）下以 `SOURCE_DATE_EPOCH=0`、`--remap-path-prefix`、`codegen-units=1` 与纯 `BTreeMap` 发射构建目标，强制要求 `{binary, gift_spans.bin, *.gfc1, *.gfi1}` 产出完全一致的 `BLAKE3` 哈希，并由隔离临时 CI 签发 `in-toto` + SLSA Provenance（Sigstore/Cosign 无密钥签名）。
  3. **存储/传输硬件防篡改与恒定时间审计**：热路径 `GFCBOR1` 帧与 WAL 页加挂硬件加速 `crc32c` 校验尾，`GSP2`/`GFTREC01`/因果链使用域分离 `BLAKE3`；密钥材料通过封闭 `SecretSink` 委托给 HSM/KMS 或机密计算（AWS Nitro Enclaves / Intel TDX / AMD SEV-SNP 远程证明释放），CI 通过 `BINSEC/Rel`（`cargo-checkct`）与裸机 `dudect-bencher` 审计二进制恒定时间属性与 `zeroize` 防优化擦除。
- **残余风险边界**：底层 CPU 硅片/微码后门、TEE 厂商根证书妥协、以及非 HSM 宿主机上的物理电磁/功耗侧信道攻击。

### 2.5 不可能性 5：分布式三大铁律（CAP、FLP、两军问题）

- **不可跨越的极限**：网络分区下无法同时保证强一致与高可用（CAP，Gilbert & Lynch）；异步网络下即使只有 1 个崩溃故障也不存在确定性共识协议（FLP，Fischer-Lynch-Paterson）；不可靠信道上若无接收方幂等性，永远无法实现严格精确一次投递（Two Generals）。
- **Gift Ω 工程缓解策略**：
  1. **CALM 定理分层（Consistency As Logical Monotonicity）**：单调交半格（ACI：结合律、交换律、幂等律）操作在类型系统标注下可无协调并发执行（AP）；非单调 Zone A 核心状态变更必须显式选择强一致屏障 `Quorum`（CP）或声明接受带水位线的最终一致 `Watermark`（AP）。
  2. **配额托管（`EscrowQuota`）**：针对库存扣减、限额支付等热点非单调资源，通过静态可验证的本地 Escrow 托管额度在分区期间安全保持有限可用性，彻底消除全局锁竞争。
  3. **栅栏令牌（`FencingToken`）与陈旧视图自动退化（`StaleView`）**：所有持久化租约与 Outbox 派发强制携带单调递增 `FencingToken` 由存储层原子检验；持久化实体 `D<S>` 跨越任何 `PersistedCps` 挂起/恢复点后，类型系统强制将其自动退化为 `StaleView<D<S>>`（`TS-CPS-1..3`，未在 `Db.tx` 内重新校验版本直接写入报 `E-OWN-STALE-ACROSS-YIELD`）。
  4. **限时仿射会话与 Jepsen 级 DST 混沌引擎**：通过强制有限超时 `after(d)` 与同步 `CancelSignal` 进入部分同步模型规避 FLP 死锁；内置确定性调度器支持单机复现 Jepsen 级混沌故障（非对称网络分区、包乱序/复制、时钟回拨、进程暂停、磁盘 fsync 撕裂写）。
- **残余风险边界**：网络分区期间 CP 路径必然牺牲可用性；不可幂等且不可查询对端状态的外部系统在飞行途中超时，仍需人工或离线对账介入。

### 2.6 残余风险总账本（Residual Risk Ledger）

| # | 根本不可能性 | 数学/物理根源 | Gift Ω 核心工程防线 | 不可消除的残余风险边界 | 运维/发布审计闸门 |
| :-: | :--- | :--- | :--- | :--- | :--- |
| **1** | 停机 / Rice / `QF_NIA` | 不可判定性定理 | Zone A 全函数有界化 + 四级求解组合 + `--strict` 诚实 `E-VER-SOLVER-LIMIT` 闭环 | Zone B/C 长循环超时依赖；极复杂 `QF_NIA` 需人工引理 | `gift build --strict` 禁运行时兜底与 `0xFF` |
| **2** | 规范-意图鸿沟 | $\text{Code}\models\text{Spec} \not\Rightarrow \text{Spec}\models\text{Intent}$ | Wall 2 `AntiTautologyWitness` + `example`/`property`/`simulate` + `--mutate-spec` + `MARCO` MUS | 规范与业务样例同源认知偏差 | PR 强制审查 `spec` 变异杀死率与 `example` 覆盖 |
| **3** | 外部预言机漂移 | 开放系统外部副作用 | `Untrusted<T>` 污点边界 + 金丝雀 + 3 级 E2 Outbox + `std.reconcile` 三方对账 + `GFTREC01` 影子回放 | 两次对账窗口间的物理世界延迟；语法合规但数值失真的远端响应 | `OpaqueNonIdempotentE2` 超时强制 `AMBIGUOUS_HALT` + 定时对账告警 |
| **4** | *Trusting Trust* / 硬件 TCB | 硅片/内核/自举链信任根 | 3 路差分预言机（LLVM / Cranelift / `gift-vm`）+ Wall 2 DDC + 跨 OS 复现 + SLSA L3/L4 + HSM/TEE + `BINSEC/Rel` | CPU 微码/硅片后门、TEE 根密钥泄漏、物理侧信道 | `gift build --verify-repro` 双人/双 OS 签名放行 |
| **5** | CAP / FLP / 两军问题 | 分布式信息论极限 | CALM 分层 + `EscrowQuota` + `FencingToken` + `StaleView` 跨挂起退化 + `after(d)` + Jepsen 级 DST | 分区下 CP 不可用；不透明非幂等远端调用飞行超时 | CI 强制通过 10,000+ 种子 DST 混沌回归 |

---

## 3. 零停机滚动演进与零 RCE 供应链安全

形式化正确性若不能伴随系统**在线升级**与**安全构建**，在生产环境中便毫无价值。Gift Ω 将跨版本二进制兼容（N-1 / N+1 Rolling Upgrade）与构建期零远程代码执行（Zero-RCE Supply Chain）直接提升为语言一等公民。

### 3.1 零停机滚动演进（N-1 / N+1 Schema & Typestate Evolution）

#### 3.1.1 内容寻址字段标识（`GIFT:FIELD:V2`）与 `#N` 线协议标签

在分布式与持久化系统中，源码级变量重命名绝不应破坏线上线协议或数据库反序列化。Gift Ω 采用**双轨稳定标识机制**：

1. **内容寻址字段 ID（默认）**：每个持久化类型字段的默认规范身份由域分离 `BLAKE3` 计算：
   $$\text{FieldId} = \text{BLAKE3}(\text{"GIFT:FIELD:V2"} \parallel \text{type\_wire\_name} \parallel \text{"\textbackslash 0"} \parallel \text{field\_wire\_name})[0..16]$$
   其中 `wire_name` 局部锁定在字段声明中，源码内部重构字段标识符不影响既有持久化数据。
2. **显式紧凑线标签 `#N` 与永久墓碑 `#N: _`**（Opt-In）：对高频 RPC、事件流与存储表结构，支持为字段与状态显式分配紧凑整数标签 `#N`；废弃字段时**严禁删除编号或复用给新类型**，必须声明为永久墓碑 `#N: _`，由编译器针对 `schema.lock` 硬校验（违规触发 `E-BND-SCHEMA-TAG-REUSE`）。

```gift
design PaymentOrder {
    #1 order_id: OrderId
    #2 amount: Money<Usd>
    #3: _                          // 永久墓碑：历史废弃字段，禁止任何版本复用 #3
    #4 idempotency_key: IdemKey    // EXPAND 阶段新增的可选/带默认值字段

    states {
        #1 Pending
        #2 Authorized
        #3: _                      // 废弃状态墓碑
        #4 Settled
        #5 Refunded
    }
}
```

#### 3.1.2 `schema.lock` 与 `GSP2` 挂起帧兼容校验

工作区根目录的 `schema.lock`（受版本控制，禁止手工篡改）以确定性格式锁定以下四类演进资产的密码学指纹：
- 所有持久化 `type` / `design` 字段的 `GIFT:FIELD:V2` 哈希、`#N` 编号与 `#N: _` 墓碑集；
- 所有 `states {}` 状态机节点的编号、合法迁移边集合与节点分裂/合并映射；
- 所有 `PersistedCps` 挂起点对应的 `GSP2` 延续帧结构指纹（确保 N-1 版本写入数据库的休眠协程，能被 N 版本无缝唤醒或通过显式版本迁移处理器平滑转换）；
- 所有外部暴露接口的 `X-Gift-Schema-FP` 契约指纹。

任何破坏 N-1 / N+1 双向兼容性的变更（如更改既有 `#N` 字段类型、删除仍存在未排空 `GSP2` 帧的挂起点、或将可选字段强改为无默认值必填字段）在编译期即被 `E-BND-SCHEMA-BREAK` 阻断。

#### 3.1.3 `EXPAND -> BACKFILL -> CONTRACT` 零锁三阶段迁移协议

Gift Ω 工具链（`gift migrate plan/verify`）将关系型存储（如 PostgreSQL）与状态机演进严格编排为无 `ACCESS EXCLUSIVE` 阻塞锁的三阶段流水线：

```text
Phase 1: EXPAND (N-1 与 N 节点并存)
  • 仅允许添加可空/带常量默认值列、新增状态节点、并发创建索引 (`CREATE INDEX CONCURRENTLY`)
  • 应用层双读（兼容旧列/新列）并开始双写新列；`schema.lock` 记录状态为 `Expanding`
        │
        ▼ (验证所有 N-1 副本已下线或双写生效)
Phase 2: BACKFILL (在线幂等回填)
  • 生成有界批量、幂等、可断点续传的后台回填任务（受限流与复制延迟水位保护）
  • `std.reconcile` 校验旧列与新列 100% 语义一致；`NOT VALID` 约束 -> `VALIDATE CONSTRAINT`（不锁读写）
        │
        ▼ (确认 0 条 N-1 遗留 `GSP2` 帧与 0 读流量命中旧列)
Phase 3: CONTRACT (安全收缩与立碑)
  • 将旧字段在 Gift 源码中转为 `#N: _` 墓碑并更新 `schema.lock` 为 `Contracted`
  • 延迟窗口后安全删除物理旧列，彻底消除零停机窗口内的反序列化崩溃
```

### 3.2 零 RCE 供应链与气隙编译期计算（Zero-RCE Supply Chain & Air-Gapped Comptime）

现代软件供应链攻击（npm `postinstall`、Cargo `build.rs` 与过程宏 proc-macro 投毒）的根源在于：**编译器在“解析/构建/IDE 索引”阶段便赋予了第三方依赖与宿主机同等的任意代码执行权限（RCE）**。Gift Ω 从语言设计上彻底封死这一攻击面：

1. **零 `build.rs`、零过程宏（Zero `build.rs`, Zero Proc-Macros）**：
   - Gift Ω 包管理器（`gift-pkg`）与编译器根本不支持任意构建脚本或编译期加载宿主动态库（`.so`/`.dylib`/`.dll`）。在 IDE 打开一个陌生仓库并运行 `gift check` 或 LSP 补全，**不可能**导致宿主机文件系统泄露、SSH 密钥窃取或反弹 Shell。
   - 底层 C/系统库绑定统一通过声明式 `extern "..." effect` 与受审计的 `host_rust` 隔离边界（Zone C）显式管理，且需在根项目 `gift.toml` 显式授权。
2. **气隙 `gift-vm` 编译期求值（Air-Gapped `P3.75 const`）**：
   - 所有编译期常量计算、表生成、静态正则/SQL 计划校验与结构化 `derive`（`std.reflect`），均在纯确定性的 `gift-vm`（`GFVM1` 字节码沙箱，Role 4）内执行。
   - **物理气隙约束**：`gift-vm` 编译期实例**零文件系统访问、零网络套接字、零环境变量读取、零系统时钟访问、零随机数、且受严格燃料（Fuel）与内存上限约束**，输出纯值/AST 节点，对 Wall 2 TCB 贡献 `+0` 代码。
3. **`gift.toml` 单调能力衰减（Monotonic Capability Attenuation）**：
   - 依赖包声明的所有外部副作用（`Net`, `Fs`, `Env`, `Clock`, `Ffi`, `Secret`）必须在父包的 `gift.toml` 中显式授权，且遵循严格单调衰减定律：
     $$\text{Cap}(\text{dep}) \subseteq \text{Grant}(\text{parent}, \text{dep}) \subseteq \text{Cap}(\text{parent})$$
   - 若一个原本纯计算的 JSON 解析库在升级小版本后偷偷引入了 `Net` 或 `Fs` 效应，无需运行代码，编译器在依赖解析阶段即刻触发 `E-SEC-CAP-ESCALATION` 硬拒绝！
   - 配合 4 产物锁定（`gift.lock` v2 三重 `BLAKE3` 哈希、`Cargo.lock --locked`、`std.gift_iface` `GFI1 v2` 摘要、离线 `sysroot` 校验）与 `cargo-deny`/`cargo-vet` 审计，构成端到端零 RCE 供应链闭环。

```toml
# gift.toml 示例：单调能力衰减声明
[package]
name = "treasury-core"
version = "1.4.0"

[capabilities]
# 本包自身允许的效应上界
allow = ["Db", "Net(hosts = ['api.clearing.example'])", "Clock"]

[dependencies]
# 默认能力集为空 (纯计算！该库若新增任何 Net/Fs/Env 效应直接编译失败)
fast-json = { version = "2.1.0", capabilities = [] }

# 显式授予严格衰减后的子集能力
clearing-sdk = { version = "1.2.0", capabilities = ["Net(hosts = ['api.clearing.example'])"] }
```

---

## 4. 正交诊断宪法：从 466 个历史碎片到 8 前缀统一体系

早期多轮演进与历史子系统曾累积出 **466 个分散、重叠、命名不统一的遗留错误码**（且常夹杂底层 Rust/LLVM 报错碎片）。Gift Ω 将其系统性压缩并重构为一套极简、正交、机器可直接修复的 **8 前缀统一诊断宪法**（核心约 72 个规范错误码 + 对应警告 `W-*`），实现**零 `.rs` 泄漏**与**人机共生自愈**。

### 4.1 压缩原理：466 历史码 -> 8 正交前缀（单一 Pass 归属）

压缩遵循三条正交原则：
1. **消除同义重复**：将原本按具体语法位置或具体标准库函数分别编号的数百条错误合并为统一的语义错误码（如 40+ 条各异的字段/变量/类型作用域报错统一归入 `E-TYP-*`，30+ 条各异的求解器超时/未知/溢出回退统一归入 `E-VER-*`），具体差异由结构化负载中的 `derivation_chain` 与 `witness` 精确承载。
2. **单一编译阶段归属（Single Pass Ownership）**：每个前缀唯一归属 1 个核心编译阶段（`P0`–`P8`），杜绝多阶段交叉报重复冗余错误。
3. **绝对零 `.rs` 泄漏铁律（Zero `.rs` Leakage）**：Rust 只是 Gift Ω 的底层代码生成目标（Rust-0）。任何编译错误都必须在 Gift 自己的前端/检查器/验证器中捕获；即便极端情况下底层 `rustc` 触发内部断言，诊断层也强制将其映射回 `GFTSPAN1` Gift 源码位置或归类为编译器内部缺陷（`ICE`），**严禁**向用户暴露 `.rs` 路径、Rust Trait 名、Lifetime `'a` 或 `rustc` 错误码（如 `E0382`）。

### 4.2 8 前缀正交诊断总表

| 规范前缀 | 负责领域 | 归属 Pass | 压缩前历史码数 | 压缩后规范码数 | 代表性规范错误码示例 |
| :--- | :--- | :---: | :---: | :---: | :--- |
| **`E-LEX`** | 词法、命名宪法、零-`@` 禁令、字面量编码 | `P0` Lexer | 34 | 6 | `E-LEX-NO-AT`、`E-LEX-CASE-VIOLATION`、`E-LEX-BAD-LITERAL` |
| **`E-SYN`** | 7 顶层构造、30 关键字、零 Turbofish、Call-site `var` | `P1` Parser | 68 | 9 | `E-SYN-UNEXPECTED-TOKEN`、`E-SYN-VAR-ARG-NOT-PLACE`、`E-SYN-RESERVED-KW` |
| **`E-TYP`** | 类型推导、泛型单态化、孤儿规则、穷尽性、精度/币种 | `P2` Typecheck | 92 | 12 | `E-TYP-MISMATCH`、`E-TYP-NON-EXHAUSTIVE`、`E-TYP-POLY-RECURSION`、`E-TYP-CURRENCY-MISMATCH` |
| **`E-EFF`** | 代数效应、3-Zone 隔离、4 态恢复代数、事务幂等边界 | `P3` Effect/Zone | 64 | 10 | `E-EFF-UNHANDLED`、`E-EFF-ZONE-VIOLATION`、`E-EFF-COMPENSATE-IN-TX` |
| **`E-OWN`** | MVS-2A 所有权、互斥切片、Typestate、跨挂起 `StaleView` | `P4` MemIR/State | 58 | 9 | `E-OWN-ALIAS-MUT`、`E-OWN-INVALID-TRANSITION`、`E-OWN-STALE-ACROSS-YIELD` |
| **`E-VER`** | Wall 1/2 证明、证据格反洗白、空真检查、求解器预算、`decide` 洞 | `P5/P6` Verify | 76 | 11 | `E-VER-ASSUMPTION-WEAKER-THAN-PROOF`、`E-VER-SOLVER-LIMIT`、`E-VER-VACUOUS-SPEC`、`E-VER-UNRESOLVED-HOLE`、`E-VER-DIFF-MISMATCH` |
| **`E-SEC`** | Mode 3 污点（`Untrusted`/`Secret`）、多租户 Rank-2 `'t`、能力衰减、CT | `P5` IFC/Sec | 42 | 8 | `E-SEC-TAINT-ESCAPE`、`E-SEC-SECRET-LEAK`、`E-SEC-TENANT-ESCAPE`、`E-SEC-CAP-ESCALATION` |
| **`E-BND`** | 零停机 Schema/`#N` 墓碑、`GSP2` 兼容、FFI/Wasm 边界、`gift.lock` | `P7/P8` Boundary | 32 | 7 | `E-BND-SCHEMA-TAG-REUSE`、`E-BND-SCHEMA-BREAK`、`E-BND-LOCK-MISMATCH`、`E-BND-STACK-OVERFLOW` |
| **合计** | **全语言正交覆盖（另配对应 `W-*` 警告家族）** | **`P0`–`P8`** | **466** | **72** | **100% 零 `.rs` 泄漏，100% 携带 `GFTSPAN1` 与机器可应用补丁** |

### 4.3 强制诊断载荷规范（`gift.diag.v1`）

每一条由 `gift check --json` 或 LSP 产出的诊断记录，**必须**包含以下四个不可省略的结构化支柱：

1. **`GFTSPAN1` 规范源码定位**：包含文件 `BLAKE3` 哈希、逻辑模块路径、UTF-8 字节起止偏移及行列号（确保跨重构、跨增量缓存与多文件派生精确锚定，绝无 `.rs` 影子坐标）。
2. **`derivation_chain`（因果推导链）**：按时间/逻辑顺序给出从根源声明到冲突点的有向推导链（如：`by trust` 公理 -> 引理 A -> `Proven` 函数 B，或 `Untrusted<Json>` 入口 -> 未经 `verify()` -> SQL 参数槽）。
3. **`witness`（精准反例 / 缺失模式 / `MARCO` MUS）**：
   - `E-VER-*` 违规：附带可求值最小反例模型（`sat` 赋值表或 `ddmin_dst` 缩减后的混沌事件序列）或 `MARCO` MUS（导致不可满足/空真的最小约束子集）；
   - `E-TYP-NON-EXHAUSTIVE`：附带具体缺失的模式见证（如 `OrderState.Refunded(reason: _)`）；
   - `E-OWN-*` / `E-SEC-*`：附带精确的状态迁移冲突边或污点传播路径。
4. **`patches`（`MachineApplicable` 结构化补丁）**：给出确定性、可直接由 `gift fix`、IDE Quick-Fix 或外部 AI Agent 自动应用的源码替换片段（明确标注 `applicability: "MachineApplicable" | "MaybeIncorrect" | "HasPlaceholders"`）。

#### `gift.diag.v1` 标准 JSON 示例

```json
{
  "schema": "gift.diag.v1",
  "code": "E-VER-ASSUMPTION-WEAKER-THAN-PROOF",
  "severity": "error",
  "pass": "P6-Verifier",
  "message": "Proven 级契约 `settle_batch` 依赖了 Trust 级公理 `bank_clearing_window`，违反严格证据格 (Proven > Dst > Trust)",
  "primary_span": {
    "format": "GFTSPAN1",
    "file": "src/treasury/settlement.gift",
    "file_blake3": "9f8c2a1e4d7b0356a12c8e90f4b71a2d",
    "byte_start": 1420,
    "byte_end": 1488,
    "line": 42,
    "col": 5
  },
  "derivation_chain": [
    {
      "step": 1,
      "kind": "target_requirement",
      "label": "函数 `settle_batch` 要求证据等级 `Proven` (Zone A 默认策略)",
      "span": "src/treasury/settlement.gift:38:1"
    },
    {
      "step": 2,
      "kind": "dependency_downgrade",
      "label": "调用前置假设 `LedgerConservation.bank_clearing_window`，其证据等级为 `Trust` (ticket: SEC-2026-419)",
      "span": "src/treasury/ledger.gift:21:5"
    },
    {
      "step": 3,
      "kind": "lattice_violation",
      "label": "证据下确界 Proven ⊓ Trust = Trust < Proven，禁止证明洗白",
      "span": "src/treasury/settlement.gift:42:5"
    }
  ],
  "witness": {
    "kind": "evidence_lattice_counterexample",
    "required_level": "Proven",
    "actual_meet_level": "Trust",
    "weakest_assumptions": ["LedgerConservation.bank_clearing_window"]
  },
  "patches": [
    {
      "title": "显式将外部清算窗口判断移至 Zone B 运行时对账守卫，或将当前契约降级为 `by trust`",
      "applicability": "MachineApplicable",
      "replacements": [
        {
          "file": "src/treasury/settlement.gift",
          "byte_start": 1420,
          "byte_end": 1488,
          "new_text": "reconcile_clearing_window(tx)?"
        }
      ]
    }
  ]
}
```

---

## 5. 本章合规性自检（Gift Ω 宪法对齐）

| 审计维度 | 约束核验 | 状态 |
| :--- | :--- | :---: |
| **de Bruijn 准则与双墙隔离** | Wall 1 全组合完全不可信；Wall 2 `#![forbid(unsafe_code)]`、`{syn, sha2}`、无 Z3/无网络/无缓存/无 AI | PASS |
| **编译器零内置 AI** | `zero_ai_inside_compiler: true`、`ai_role: "EXTERNAL_USER_ONLY"`，AI 仅作外部用户操作源码 `decide` 洞 | PASS |
| **`GFC1 v2` 与防空真** | 覆盖 `0x01..0x0B`（含 `0x08 EuclidScale` 与 `0x0B IntervalCert`）及 `AntiTautologyWitness` | PASS |
| **严格证据格** | `Proven > Dst > Trust`，硬阻断 `E-VER-ASSUMPTION-WEAKER-THAN-PROOF`，`--emergency-hotfix` 严格隔离 | PASS |
| **五大不可能性诚实账本** | 停机/Rice/`QF_NIA`、规范意图鸿沟、预言机漂移、*Trusting Trust*/硬件、CAP/FLP/两军全部给出工程防线与残余风险 | PASS |
| **零停机演进与零 RCE 供应链** | `GIFT:FIELD:V2`、`#N`/`#N: _`/`schema.lock`、`EXPAND -> BACKFILL -> CONTRACT`、零 `build.rs`/proc-macro、气隙 `gift-vm`、单调能力衰减 | PASS |
| **8 前缀诊断宪法** | 466 历史码压缩至 8 前缀 / 72 规范码，100% 携带 `GFTSPAN1` + 推导链 + 反例/缺失模式/MUS + `MachineApplicable` 补丁，零 `.rs` 泄漏 | PASS |
