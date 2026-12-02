> **语言**: [English](../../../../../docs/adr/ADR-082_PROOF_TIER_HONESTY_AND_EPISTEMIC_BOUNDARIES.md) | **简体中文**（非规范性中文参考译本；以规范性英文原件为准）

# ADR-082：证明层级诚实性与认识论边界宪法

- **状态**：`accepted`（`v0.3.0` 宪法基线）
- **日期**：`2026-12-03`
- **承接自**：[`ADR-076`](../../../../adr/ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md)、[`ADR-077`](../../../../adr/ADR-077_FIVE_PLANE_SSOT_DOCUMENTATION_ARCHITECTURE.md)、[`RFC-005`](../../../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- **权威锚点**：[`TRUST_BOUNDARY.md`](../../../../../TRUST_BOUNDARY.md) · [`OPEN_GAPS.md`](../../../../../OPEN_GAPS.md) · [`VERIFICATION_AND_PROOF_MATRIX.md`](../../../../concepts/VERIFICATION_AND_PROOF_MATRIX.md) · [`WHEN_NOT_TO_USE_GIFT.md`](../../../../concepts/WHEN_NOT_TO_USE_GIFT.md) · [`PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md`](../../../../contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md)

## 1. 背景与立宪动机

形式化方法工具链通常会以两种可预见的方式丧失工程公信力：其一，模糊抽象手写或机器化模型与可执行生产二进制机械抽取证明之间的界限；其二，暗示静态验证能够克服数学不可判定性、分布式系统不可能性定理或硬件故障。

Gift 的双墙架构（`Wall 1 ⊥ Wall 2`）与选择性控制模型之所以具有工程价值，恰恰在于其保证声明范围清晰、可证伪且可机械审计。本 ADR 将**证明层级诚实原则**与**认识论边界**从风格指南升格为覆盖全部规范、证明、脚本、文档与 Pull Request 的不可违背架构宪法。

本文档中的关键词 **MUST**（必须）、**MUST NOT**（严禁）、**REQUIRED**（必需）、**SHALL**（须）、**SHOULD**（应当）与 **MAY**（可以）按 RFC 2119 与 RFC 8174 解释。

## 2. 严格证明阶梯（`T0 < L1 < L2 < L2.5 < L3`）

Gift 仓库中的每一项形式化保证声明 **MUST** 严格归类为以下五个有序且互斥的层级之一。**MUST NOT** 通过修辞包装或局部就绪检查脚本将低层级证据伪装为高层级证据。

| 层级 | 规范名称 | 必需准入证据 | 显式非目标（不证明什么） |
| :--- | :--- | :--- | :--- |
| **`T0`** | **常量与线格式一致性** | 自动化跨语言检查（`scripts/verify_tcb_constant_parity.py`），验证 Rust 源码与 Lean/JSON 规范之间的线格式常量、操作码、位掩码与域分离标签逐字节相等。 | **不**证明可执行 Rust 验证器逻辑的语义精化、内存安全或行为正确性。 |
| **`L1`** | **抽象机器化模型（`T1`）** | 基于抽象语言、IR、内存或协议模型的 Lean 4 机器检查定理，在 `lake exe axiom-check` 下无错误编译，满足 `0 sorry`、`0` 自定义公理、`0 unsafe`、`0 partial` 与 `0 native_decide`。 | 仅建立*抽象模型*的数学一致性；**不**证明 Rust 编译器或验证器实现精化了该模型。 |
| **`L2`** | **独立制品认证（`T2`）** | 每次编译导出 `GFC3-v1` 证明证书与域微内核回执，由物理隔离、零外部依赖的 Wall-2 独立可信计算基（TCB）`gift-verifier` 独立验真，并辅以差分预言机（`UpqVm` 对各后端）与确定性仿真测试（DST）。 | 可靠性以 Wall 2 Rust 实现、宿主机工具链及显式威胁模型假设为前提。 |
| **`L2.5`** | **机械抽取 TCB 精化（`T2.5`）** | 对可执行 Wall 2 TCB crate（`gift-tcb-core`、`gift-verdict-mux`、`tcb/gift-mk-*`）进行机械式 Rust 到 Lean 抽取（如 Charon/Aeneas），并配齐在 CI 中无错误编译的功能精化证明。 | 仅覆盖被抽取的 Wall 2 验证器内核；**不**认证 Wall 1 编译器优化或原生机器码发射。 |
| **`L3`** | **端到端认证代码生成（`T3`）** | 经机器检查的端到端精化或翻译验证（如 Aeneas 抽取或 CompCert 风格的具体后端双模拟），在 CI 中将 `.gift` 源码操作语义经由 `GPQ-SSA` 中间表示链接至最终发射的机器码/Rust-0 极简可审计子集代码。 | 仍受限于硬件/OS 信任根、外部预言机漂移及规范与意图鸿沟（§3）。 |

### 2.1 禁止证明层级洗白与错标

1. **严禁模型冒充二进制认证**：手写抽象 Lean 4 模型（`L1`）、常量一致性检查脚本（`T0`）、差分测试套件（`L2`）或静态 Charon/Aeneas 就绪检查，**MUST NOT** 标注为 `L2.5` 或 `L3`。在机械抽取与具体精化证明以零 `sorry`、零自定义公理于 CI 中编译通过之前，**MUST NOT** 宣称已达成 `L2.5` 或 `L3` 闭环。
2. **证据下确界格（`ev(A ∘ B) = min(ev(A), ev(B))`）**：将 `Proven` 级 Zone A 内核与 `Dst` 或 `Trust` 级 Zone B/C 组件组合时，复合证据等级严格取二者的下确界（`E-VER-LAUNDER` 拒绝向上洗白）。
3. **模拟与双模拟的精确区分**：单向模拟证明 **MUST** 命名为 `ForwardSimulation` 或 `BackwardSimulation`。除非机械证明了对称双向步进关系（或具体源到目标语义等价），否则 **MUST NOT** 使用 `Bisimulation` 一词。

### 2.2 禁止空洞与重言式定理

1. **严禁将待证结论作为假设**：Lean 4 定理与 `.gift` `always`/`keep`/`never` 验证条件均 **MAY** 不得将目标结论（或等价编码假设）直接作为前提引入。任何形如 `∀ x, P x → P x` 或等价的空洞蕴含定理 **MUST** 作为证明完整性缺陷予以拒收。
2. **双反重言式见证**：契约与 `verify()` 门禁在适用处 **MUST** 要求提供可满足性与反例双见证（`w_sat` 与 `w_viol`），防止不可满足前提或空真谓词静默通过。
3. **零内核逃生通道**：核心 `lean_lib Gift` 模块 **MUST** 维持 `0 sorry`、`0 admit`、`0` 自定义 `axiom`、`0 unsafe`、`0 partial` 与 `0 native_decide`，由 `Audit.AxiomCheck` 机械验证。

## 3. 五大数学与物理不可逾越边界

形式化验证证明的是 `code |= spec`；它无法废除可计算性理论、分布式系统不可能性定理或硬件物理规律。每一份 Gift 规范、行业域架构（`D01`–`D10`）与部署指南 **MUST** 尊重并如实披露以下五条不可逾越边界：

| 边界维度 | 数学 / 物理定律 | Gift 工程缓解上限 | 不可消除的残余风险 |
| :--- | :--- | :--- | :--- |
| **1. 不可判定性** | 停机问题、Rice 定理以及一般非线性整数/实数算术（`QF_NIA` / `QF_NRA`）的不可判定性。 | Zone A 将自动证明限制在可判定的 `QF_LIA`、八边形（$\mathcal{I}_{\text{Oct}}$）与 EUF 片段；Wall 1 求解器执行确定性 `rlimit` 预算并在 `Unknown` 时 fail-closed；`within GasBudget(N)` 约束循环迭代；Zone B/C 采用 `DST` 与残差校验。 | 任意非线性或超越函数不变量无法自动判定；开发者必须提供线性/区间包围、幽灵引理，或接受 `Dst`/`Trust` 证据等级。 |
| **2. 规范与真实意图鸿沟** | 证明 `code |= spec` 永远不等于证明 `spec |= human_intent`；不完整或错误的规范同样能通过验证。 | 双反重言式见证（`w_sat` + `w_viol`）阻断空真契约；冻结的 21 关键字表层保持契约简洁以便领域专家审计；`DST` 与 `GFTREC01` 影子重放对照真实场景验证规范行为。 | 遗漏业务规则、错误物理假设或误解法律条文始终属于人类规范层风险。 |
| **3. 外部世界与预言机漂移** | 软件无法验证外部银行、ERP、LLM、传感器或物理仓库的内部状态。 | 粘性 `Untrusted<T>` 入口污点门禁；固定模式契约金丝雀；三层 E2 `std.outbox` 幂等分级；三方 `std.reconcile` Saga；`SimLlm` 磁带回归套件。 | 语法合法但语义错误的外部响应，以及物理与数字账面偏差（如未记录的实物损耗），仍需运营对账闭环。 |
| **4. 硬件、OS 与编译器底层 TCB** | 软件证明无法阻挡 DRAM 位翻转、宇宙射线单粒子翻转、微架构侧信道（如 Spectre）或被攻陷的宿主机 OS/工具链。 | 物理隔离的 Wall 2 `gift-verifier`（`#![no_std]`、`#![forbid(unsafe_code)]`、`0` 外部依赖）；三路差分编译（`UpqVm` / Cranelift / Rust-0）；可复现构建（`--locked`、`SOURCE_DATE_EPOCH=0`）；`L2.5`/`L3` 机械抽取路线图。 | 高保证部署仍依赖 ECC 内存、硬件远程证明、操作系统加固，以及持续收口 `L2.5`/`L3` 抽取缺口。 |
| **5. 分布式系统不可能性** | CAP 定理、异步网络下的 FLP 共识不可能性以及两将军问题。 | CALM 无协调单调分片与托管计数器；单调 `OutboxFence` 租约；`Outcome4` 显式 `Halt`/歧义升级；Jepsen 风格 `SimRuntime` 分区/乱序 DST。 | 网络分区期间必须在暂时不可用（CP fail-closed）与有界分歧（AP）之间权衡；不透明非幂等外部调用的在途超时仍需人工或对账介入。 |

## 4. 审查与 CI 强制条款（P0 合并阻断）

以下强制条款对全体贡献者、自动化智能体与发布流程具有约束力：

1. **夸大证明层级视为 P0 缺陷**：任何文档页面、ADR、RFC、基准表格、脚本输出或 Pull Request，若宣称尚未达成的证明层级（例如将 `T0`/`L1`/`L2` 检查标注为 `L2.5` 或 `L3`）、省略必需的 `Scope and Non-Goals` 章节，或隐藏不可消除的残余风险，**SHALL** 判定为 **P0 宪法级缺陷** 并 **MUST** 直接阻断合并。
2. **空洞证明视为 P0 缺陷**：任何 Lean 4 定理或契约检查，若将待证结论直接作为假设、引入 `sorry`/`admit`/自定义 `axiom`/`native_decide`，或绕过反重言式检查，**SHALL** 作为 **P0 缺陷** 直接阻断合并。
3. **强制自动化门禁**：任何涉及规范、证明或文档的 PR **MUST** 全部通过：
   - `scripts/check_professionalism_and_hygiene.py`（`PROF-JARGON`、`HYGIENE-PATH`、`SSOT-LOCK`、`TEST-SEP`、`RUSTDOC-API`），阻断宣传式最高级形容词与开发日记行话；
   - `lake exe axiom-check`（确认 `lean_lib Gift` 全量 `0 sorry`、`0` 自定义公理）；
   - `scripts/check_i18n_sync.py`（确认 EN/zh-CN 零漂移同构，防止认识论免责边界跨语种失真）；
   - 强制 MECE 边界审查（`docs/contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md` §2），核验单调证明层级诚实原则。

## 5. 架构影响与合规验证

- **正面收益**：外部审计方、形式化方法研究者与强监管行业评估者可在数分钟内核验任意 Gift 声明的精确证据层级（`T0`–`L3`）与非目标边界，无需担心隐性前提或夸大证明。
- **工程权衡**：贡献者不能借助捷径声明或占位引理虚增验证指标；在 `T0 < L1 < L2 < L2.5 < L3` 阶梯上的每一次跃升，均须具备经 CI 编译通过的具体证据并登记于 [`TRUST_BOUNDARY.md`](../../../../../TRUST_BOUNDARY.md) 与 [`OPEN_GAPS.md`](../../../../../OPEN_GAPS.md)。
