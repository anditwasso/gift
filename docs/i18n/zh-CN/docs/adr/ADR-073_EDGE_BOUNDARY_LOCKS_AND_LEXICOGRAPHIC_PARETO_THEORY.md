> **语言**: [English](../../../../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) | **简体中文**

---
id: ADR-073
status: accepted
date: 2026-11-27
generation: "Gen 6"
spec_domain: "Pareto-Theory/Edge-Boundaries/Self-Hosting/Roadmap"
cell: I1..I5->O1..O4/Lexicographic-Pareto-Edge-Locks
discipline: PL/Formal-Methods-Optimization/Systems-Engineering
axis: Lexicographic-Pareto-MDL-Dual-Semicircle-EB1-EB2-EB3
supersedes: []
superseded_by: []
depends_on:
  - ADR-062
  - ADR-063
  - ADR-064
  - ADR-065
  - ADR-067
  - ADR-072
---

# ADR-073：词典序约束多目标帕累托统一理论、双半圆证伪闭环与三大边缘边界锁定（EB-1 / EB-2 / EB-3）

- **状态**：`已采纳（Accepted）`
- **日期**：2026-11-27
- **裁决范围**：[`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../archive/README.md#v01-corpus-disposition)、[`docs/spec/M1_LEXER_PHYSICAL.md`](../archive/README.md#v01-corpus-disposition)、[`docs/spec/M2_SYNTAX_CST_FMT.md`](../archive/README.md#v01-corpus-disposition)、[`docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md`](../archive/README.md#v01-corpus-disposition)、[`docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](../archive/README.md#v01-corpus-disposition)、[`docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md`](../archive/README.md#v01-corpus-disposition)、[`docs/architecture/ARCHITECTURE_STANDARD.md`](../archive/README.md#v01-corpus-disposition)、[`llms.txt`](../../../../../llms.txt)
- **前序承接关系**：直接承接 [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)（P-1 零重载 22 关键字自举拐点、8 轴目标向量 `O1`–`O8` 与无限空间全局帕累托框架）、[`ADR-067`](ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md)（语法帕累托拐点与 `P-1`/`P-3` 原则）、[`ADR-065`](ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md)（Zone A/B/C 三区边界）与 [`ADR-064`](ADR-064_SHANNON_INTENT_SLOTS_AND_20_PROOF_GOALS.md)（香农意图槽位模型）

## 1. 背景与待解边缘问题

[`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 已锁定 Gift 的第一性原理核心基座：以选择性控制（人只控制必要意图）为公理，确立 P-1 零重载 `16 + 4 + 2 = 22` 关键字自举拐点、8 轴目标向量 $\mathbf{O}(L) = (O_1, \dots, O_8)$、正交四层零漂移信息架构及无限可行空间上的全局帕累托最优证明框架。然而，在核心硬约束集合 $F$ 确定之后，编译器与语言生态的工程落地仍存在三项典型的**边缘边界（Edge Boundary, EB）权衡问题**，若不以统一数学框架显式锁定，极易在实现阶段诱发目标漂移或范围失控：

1. **硬约束基座与边缘帕累托权衡的理论统一问题**：形式化不可能性硬约束（如 LL(1) 无歧义、停机与 Rice 边界诚实性、最小 TCB）与连续/离散工程权衡（如 LLM 先验适配成本、自举覆盖比例、分阶段交付切线）之间缺乏显式的层级耦合定义，容易导致“用工程妥协侵蚀硬约束”或“用僵化教条阻塞工程落地”两类极端偏差。
2. **EB-1（原生最优语法 vs 通用 LLM 预训练先验）**：通用大语言模型在海量历史语料上对 `if`、`let`、`var`、`pub`、`use`、`while` 等传统语法具有更强的零样本先验概率；是否应当为迎合既有预训练分布而放宽 `ADR-072` 的 22 关键字 P-1 零重载表层，必须给出渐近信息论判据。
3. **EB-2（编译器混合自举三区切分）**：Gift 自身编译器的自举应当覆盖至何种边界——纯 100% Zone A 自举是否可行，若采用三区混合自举，Zone A / Zone B / Zone C 的职责比例与接口切线应如何量化锁定。
4. **EB-3（分阶段工程切线）**：在单主干 6 阶段编译管线框架下，`v0.1`、`v0.5` 与 `v1.0` 之间必须确立不可逾越的交付切线，避免在早期验证阶段过早引入增量查询缓存、完整 LSP 或多目标生态而拖垮核心验证闭环。

本裁决提出**词典序约束多目标帕累托统一理论**与**双半圆证伪闭环**，并据此正式锁定 **EB-1、EB-2、EB-3** 三大边缘边界。

## 2. 统一理论综合：词典序约束多目标优化、香农率失真/MDL 与双半圆证伪闭环

### 2.1 词典序约束多目标优化：硬约束可行域 $F$ 作为 Priority-1 特例

设 $\mathcal{U}$ 为全部可能语言与工具链设计的无限空间。将约束违背度量定义为非负标量泛函 $V_1 : \mathcal{U} \to \mathbb{R}_{\ge 0}$，其中 $V_1(L) = 0$ 当且仅当设计 $L$ 严格满足全部第一优先级数学与物理硬约束（即 $L \in F$，涵盖选择性控制零非必要控制税、LL(1) $k=1$ 零冲突、P-1 零语义重载、Phase 1 可判定停机与 `QF_NIA` 诚实边界、四态恢复格 `Outcome4`、Wall 1 / Wall 2 独立 TCB 分离以及 Zone A/B/C 物理隔离）。设 $\mathbf{J}_2(L) \in \mathbb{R}^m$ 为第二优先级边缘工程代价向量（待极小化，涵盖语料结构描述长度、先验适配成本、自举复杂度与分阶段交付风险）。

定义如下**两级词典序约束多目标优化问题（Lexicographic Constrained Multi-Objective Optimization）**：

$$\operatorname{lex-min}_{L \in \mathcal{U}} \Big( V_1(L),\ \mathbf{J}_2(L) \Big)$$

其中词典序支配关系 $L' \prec_{\text{lex}} L$ 成立，当且仅当满足以下二条件之一：

1. **Priority-1 严格占优**：$V_1(L') < V_1(L)$（无论 $\mathbf{J}_2$ 如何变化，更接近或进入硬约束可行域 $F$ 的设计严格支配违背硬约束的设计）；
2. **Priority-2 帕累托占优**：$V_1(L') = V_1(L) = 0$（即 $L', L \in F$），且对全部边缘目标维度 $i \in \{1,\dots,m\}$ 有 $J_{2,i}(L') \le J_{2,i}(L)$，并至少存在一个维度 $k$ 使得 $J_{2,k}(L') < J_{2,k}(L)$。

**命题 2.1（硬约束基座特例定理）**：硬约束可行域 $F = \{ L \in \mathcal{U} \mid V_1(L) = 0 \}$ 是词典序多目标帕累托优化在 Priority-1 层级上的精确特例。任何通过牺牲 $V_1(L) = 0$（即退出可行域 $F$）来换取 $\mathbf{J}_2(L)$ 局部改善的方案，在词典序下必然被任一 $L^* \in F$ 严格支配。因此，硬约束基座与边缘帕累托优化并非对立范式，而是同一词典序偏序结构上的连续分层：Priority-1 划定不可退让的数学边界 $F$，Priority-2 在 $F$ 的边界流形上求解无支配边缘权衡点。

### 2.2 香农率失真理论（Rate-Distortion）与最小描述长度（MDL）统一解释

将源程序意图分布记为随机变量 $X \sim P_{\text{intent}}$，经语言文法 $G$ 编码为表层文本 $S = E_G(X)$，并由编译器或语言模型解码为语义重构 $\hat{X} = D_G(S)$。引入香农率失真函数（Rate-Distortion Function）：

$$R(D) = \min_{p(\hat{x} \mid x) :\, \mathbb{E}[d(x, \hat{x})] \le D} I(X; \hat{X})$$

其中失真度 $d(x, \hat{x})$ 度量意图到机器执行语义的偏差（包含歧义解析、隐式语义重载、未声明效应泄漏与伪验证）。结合 [`ADR-064`](ADR-064_SHANNON_INTENT_SLOTS_AND_20_PROOF_GOALS.md) 与 [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 的 MDL 准则：

1. **Priority-1 对应零语义失真约束（$D_{\text{sem}} = 0$）**：在可行域 $F$ 内，语言编码必须对声明意图保持无损可逆（`OverloadEntropy(G) = 0`、LL(1) 唯一解析树与声称证据格无空洞），此时所需最小信息率下界为香农意图熵 $H(X)$。
2. **Priority-2 对应零失真流形上的 MDL + 先验散度总码长极小化**：在 $D_{\text{sem}} = 0$ 的约束流形 $F$ 上，给定包含 $|\mathcal{C}|$ 份程序的长期语料 $\mathcal{C}$ 及外部通用模型先验分布 $P_{\text{LLM}}$，系统全生命周期总编码代价可精确分解为两项：

$$L_{\text{life}}(G, \mathcal{C}) = \underbrace{L(G) + L_{\text{adapter}}(G, P_{\text{LLM}})}_{\text{一次性 / 摊销 } O(1) \text{ 文法与先验适配开销}} + \underbrace{\sum_{p \in \mathcal{C}} L(p \mid G)}_{\text{永久 } O(|\mathcal{C}|) \text{ 语料结构编码开销}}$$

该分解直接给出边缘裁决的量化标尺：凡仅增加有界 $O(1)$ 适配开销而严格降低永久 $O(|\mathcal{C}|)$ 结构税的原生设计，在语料规模增长下必然渐近支配迎合外部先验的妥协设计。

### 2.3 双半圆证伪闭环（Dual-Semicircle Falsification Loop）

为确保每一项边缘边界锁定都既根植于第一性原理，又经受可复现反例的严格检验，本裁决将边缘边界推导规范化为**双半圆证伪闭环**：

```text
                [ 上半圆：正向推演（Deduction） ]
   核心人类意图（Selective Control / Priority-1 基座 F）
         |                                          ^
         | 1. 由不可能性定理与零失真约束导出 F       | 4. 经证实的新反例或实证遥测
         v                                          |    结构化回流至 Stage 1
   边缘帕累托权衡空间（Priority-2 自由度：EB-1/2/3） |
         |                                          |
         | 2. 施加渐近 MDL、三区物理约束与反例证伪   |
         v                                          |
   精确边缘边界锁定（EB-1 / EB-2 / EB-3 规范切线）--+
                [ 下半圆：反向证伪（Falsification） ]
```

- **上半圆（Core Human Intent $\to$ Edge Pareto Trade-off）**：从选择性控制公理与 `O1`–`O8` 硬约束出发，先锁定 Priority-1 可行域 $F$，再识别 $F$ 上尚未被硬约束唯一决定的 Priority-2 工程自由度（形成边缘权衡候选集）。
- **下半圆（Edge Pareto Trade-off $\to$ Precise Boundary）**：对候选集施加四类可证伪压力测试——（a）渐近码长 $O(1)$ vs $O(|\mathcal{C}|)$ 支配性检验、（b）三区物理资源与递归数据结构反例、（c）最小可行纵向闭环依赖拓扑分析、（d）Stage 4 实证基准（`Gift-Eval-50`）遥测。凡被反例证伪或被严格支配的候选方案立即剔除，余下的非支配前沿即锁定为精确边缘边界，并将新发现的边界反例回流至 [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) §4 的四阶段闭环管线。

## 3. 边缘边界锁定 EB-1：原生最优语法 vs 通用 LLM 预训练先验

### 3.1 渐近代价分析：摊销 $O(1)$ KL 先验税 vs 永久 $O(|\mathcal{C}|)$ 结构税

在通用大语言模型（LLM）辅助生成 Gift 代码的场景中，核心权衡发生在两类不同量级的信息论代价之间：

1. **原生最优语法的摊销 $O(1)$ KL 散度税**：由于通用 LLM 的预训练分布 $P_{\text{LLM}}$ 偏向 C/Rust/Python 历史语法，初次生成 Gift 源码时存在先验分布偏移 $D_{\text{KL}}(P_{\text{Gift}} \| P_{\text{LLM}}) > 0$。然而，该偏移可由两项固定长度的外部机制在会话级一次摊销：
   - **紧凑上下文协议 `llms.txt`（严格 $< 450$ Token）**：以结构化极简规格注入 22 关键字表、核心产生式与零重载约束，使条件先验分布 $P_{\text{LLM}}(\cdot \mid H_{\text{llms}})$ 快速收敛至 $P_{\text{Gift}}$；
   - **单步确定性 JSON 修复回路（1-step JSON Repair）**：借助 [`SPEC-M5`](../archive/README.md#v01-corpus-disposition) 的 `giftc check --json` / `--llm-compact` 机器可应用修复补丁（`MachineApplicable` span edits），在 0 冲突 LL(1) 文法保障下将偶发词法/句法先验滑移在常数步（$\le 1$ 步）内确定性收敛。
   - **渐近复杂度**：由于 $|H_{\text{llms}}| < 450$ Token 与单步修复补丁长度均与仓库总规模 $|\mathcal{C}|$ 无关，其全语料总开销为 $O(1)$（按单文件或单函数摊销为 $O(1 / |\mathcal{C}|) \to 0$）。
2. **迎合预训练先验的永久 $O(|\mathcal{C}|)$ 结构税**：若为降低零样本先验偏移而引入 `if`/`let`/`var`/`pub`/`use`/`while` 等历史样板词，或允许 `type`/`unit`/`fn`/`decide` 跨语义域重载，则每份源文件、每条声明与每条分支均须永久支付额外的词元编码长度、解析歧义消解开销与认知重载熵。该代价随语料规模呈线性永久累积，总开销为 $\Omega(|\mathcal{C}|)$，无法通过工具或后训练消除。

### 3.2 EB-1 正式裁决

依据词典序 Priority-1 零重载约束及上述渐近主导关系，本裁决正式锁定 **EB-1**：

1. **必须保持 `ADR-072` 的 22 关键字 P-1 零重载表层（`16 + 4 + 2`）**：严禁为迎合通用 LLM 历史预训练先验而引入任何 Class B 机械样板词或同义关键字（`let`、`var`、`mut`、`pub`、`use`、`entity`、`if`、`while`、`return`、`async`、`await`）。
2. **必须保持 `type` / `unit` / `fn` / `decide` 四元严格零重载**：四项顶层声明与未决洞原语在 LL(1) 首词元位置两两正交，保持 `OverloadEntropy(G) = 0`。
3. **必须保留 `when` 与 `bind` 以获取永久 $O(|\mathcal{C}|)$ 结构收益**：
   - 保留 `when` 统一承担条件分支与 `match` 守卫，消除 `if` / `when` / `unless` 同义分裂，在全语料中维持单一条件语义槽位；
   - 保留 `bind` 专职显式、无通配符的模块导入绑定，与不可变局部绑定 `x = expr` 及状态跃迁 `<-` 在词法与语义上严格隔离，避免 `use`/`import` 的隐式命名空间污染与依赖图模糊。
4. **先验适配必须通过外部 $O(1)$ 边界承担**：仓库根目录 [`llms.txt`](../../../../../llms.txt) 必须维持精炼体积（规范上限 `< 450` Token，现行文件为 227 词，满足预算红线），并配合确定性 1-step JSON 诊断修复协议吸收全部通用 LLM 先验税。

| 维度 | 方案 A（采纳）：原生 22 词 P-1 表层 + `< 450`-Token `llms.txt` + 1-step JSON 修复 | 方案 B（否决）：迎合 LLM 先验的 C/Rust 风格扩张表层 |
| :--- | :--- | :--- |
| **Priority-1 硬约束 $V_1(L)$** | $V_1 = 0$（零重载、0 机械冗余、0 LL(1) 冲突） | 破坏零机械冗余或引入同义/重载熵 |
| **LLM 先验适配开销** | 摊销 $O(1)$（`< 450`-Token 上下文前缀 + 1 步 JSON 补丁） | 初始略低，但仍需注入领域语义与不变式规则 |
| **语料全生命周期结构税** | 极小化 MDL（`when`/`bind` 锁定永久结构净收益） | 永久 $\Omega(|\mathcal{C}|)$ 样板词与语义重载税 |
| **长期后训练演化趋势** | 随着 Gift 语料与微调模型增长，KL 税趋近于 $0$ | 结构税永久锁死于语言规范，不可逆 |

**$\mathcal{T}_{11}$ 经验诚实声明**：上述 $O(1)$ vs $O(|\mathcal{C}|)$ 支配关系为信息论渐近定理；特定商用 LLM 在真实任务上的零样本 `pass@1` 与 1-step JSON 修复收敛率属于经验命题，须在 Stage 4 的 `Gift-Eval-50` 实证基准中独立测量，不得以理论推导替代实测数据。

## 4. 边缘边界锁定 EB-2：混合自举三区切分（Hybrid Self-Hosting Zone Split）

### 4.1 极端方案证伪

在 Gift 编译器自举架构设计中，两类极端方案均在下半圆证伪中被反例否定：

- **反例 1（否定“100% Zone A 纯核自举”）**：Zone A（`core_m0`）强制零堆分配、目标派生静态栈界（`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`）、零 FFI 与有界停机。编译器的无损 CST/AST 递归树构造、Salsa 风格增量依赖图（`memo` 缓存表）、任意规模多文件错误恢复诊断渲染，以及与操作系统文件系统、LSP JSON-RPC 管道、外部 SMT 求解器（`z3`/`cvc5`）和 LLVM/`rustc` 子进程的交互，本质上依赖动态堆内存或不可避免的外部 I/O 效应。强行将其压入 Zone A 只会迫使编译器构造人工定长数组模拟堆分配器，既破坏代码清晰度又形成虚假静态安全感。
- **反例 2（否定“100% Zone C 宿主实现 / 放弃自举”）**：若将词法分析、LL(1) 语法解析、静态类型/效应检查与独立 Wall 2 证明复验全部滞留在非受控外部宿主语言环境中，则无法对编译器最关键的确定性判定与信任根施加 Gift 自身的零 `unsafe`、无原始浮点、守恒不变式与确定性验证约束，削弱语言自身在核心系统验证领域的自洽性。

### 4.2 EB-2 正式裁决：60% / 30% / 10% 三区混合自举拓扑

本裁决正式锁定 Gift 编译器的**混合自举三区切分（Hybrid Self-Hosting Zone Split）**，将编译器源码严格按物理计算属性与可信边界划分为三个正交区域：

| 自举分区 | 对应三区模型 | 目标代码占比（规模参考） | 归属编译器子系统 | 物理与形式化约束 |
| :--- | :--- | :---: | :--- | :--- |
| **Zone A（纯核自举层）** | `core_m0` | **~60%** | 词法分析器（`M1`）、LL(1) 解析核与规范格式化核（`M2`）、双向类型/效应行/IFC/守恒静态检查器（`M3`/`M4`）、独立 Wall 2 `GFC1` 证明复验内核 | 纯函数确定性、零原始浮点、零 FFI、无 `unsafe`、显式有界资源与静态不变式自证；构成编译器最高可信度与自举主体。 |
| **Zone B（托管增量层）** | `dist_m2` | **~30%** | 递归 CST/AST/HIR/MIR 内存池与图遍（Passes）、Salsa 风格增量记忆化查询引擎、错误恢复与多文件结构化诊断渲染（含 JSON 修复补丁合成） | 允许托管堆分配与受控有界递归，严禁直接触碰 OS/FFI；全部外部数据经不可变快照输入，保证增量计算与全量重算的确定性等价。 |
| **Zone C（薄宿主边界层）** | `app_host` | **~10%** | OS 文件系统与 CLI 参数 I/O、LSP JSON-RPC 通信传输、外部 SMT 求解器（`z3`/`cvc5`）进程桥接、LLVM / `rustc` 原生代码生成后端调用 | 严格封装于显式 `port` 外部边界与 FFI panic 防火墙之后；全部外部返回结果标注 `Untrusted<T>`，禁止向 Zone A/B 泄漏非确定性或未校验状态。 |

**边界不变量**：
1. 依赖方向必须严格单向：Zone C（`app_host`）调度 Zone B（`dist_m2`）并注入显式 `port` 句柄，Zone B 调用 Zone A（`core_m0`）纯核；**禁止** Zone A 反向依赖 Zone B/C，**禁止** Zone B 直接发起未声明的 OS/网络/子进程系统调用。
2. 上述 `~60% / ~30% / ~10%` 为架构配比锚点（依据子系统职责边界划定，而非人为僵化行号配额），其核心门禁在于**职责零越界**：凡属纯语法/语义判定与 Wall 2 核验的逻辑必须下沉至 Zone A，凡属外部进程与 OS 交互的逻辑必须隔离在 Zone C 的薄适配层中。

## 5. 边缘边界锁定 EB-3：分阶段工程切线（Phased Engineering Cutline）

为防止单主干编译器在早期研发阶段陷入“横向特性蔓延导致纵向闭环迟迟无法跑通”的工程失效，本裁决结合 [`SINGLE_SPINE_COMPILER_SPEC.md`](../archive/README.md#v01-corpus-disposition) 的 6 阶段单主干管线与 [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) §4 的四阶段闭环研发管线，正式锁定 **EB-3 三阶段工程切线**：

| 里程碑阶段 | 阶段定位 | 必须闭合的交付范围（In-Scope Cutline） | 显式延后边界（Explicitly Deferred） | 强制退出门禁（Exit Gate） |
| :--- | :--- | :--- | :--- | :--- |
| **`v0.1`** | **五目标纵向主干（5-Target Vertical Spine）** | 1. **目标 1（前端词法/解析）**：P-1 22 词词法器、0 冲突 LL(1) 解析器与幂等格式化器；<br>2. **目标 2（静态语义）**：HIR 降级与 Phase 1 双向类型 + 效应行检查器；<br>3. **目标 3（中间表示）**：最小 MIR 构造与所有权/活跃度分析；<br>4. **目标 4（核验与原生发射）**：活体 Wall 2 `GFC1` 证书复验 + 最小 `#![no_std]` 零 `unsafe` Rust-0 发射；<br>5. **目标 5（执行与 AI 诊断闭环）**：确定性 VM 与 `giftc check \| build \| run`，配套 `< 450`-Token `llms.txt` 与 1-step JSON 诊断修复契约。 | 延后 Salsa 增量查询缓存、完整 LSP 服务、多引擎 SMT 组合求解、多目标 WASM/多语言 SDK 及编译器自举。 | 5 项纵向目标端到端打通；`check_ll1_grammar.py`、`check_ssot.py`、工作区单元测试及 Wall 2 零 `TrustHole` 校验通过。 |
| **`v0.5`** | **生产核心（Production Core）** | 1. 完整 Zone A/B/C 三区隔离、`port` 边界与 FFI panic 防火墙；<br>2. Phase 2 可判定区间/线性/守恒 SMT 核验及 `QF_NIA` 诚实 `HB-01` 降级；<br>3. Zone B Salsa 增量查询引擎、错误恢复无损 CST 与核心 LSP（诊断、跳转、内嵌提示）；<br>4. 确定性仿真测试（DST）逐比特重放等价性；<br>5. **Zone A（`core_m0`）核心子系统首批自举**（词法、LL(1) 解析核、静态检查核与 Wall 2 复验核）。 | 延后全量 Zone B 自举、Pass-5 完整客户端 UI 生态、跨语言多目标 SDK 及 `1.0` 线协议永久冻结。 | 生产级多文件项目编译通过；DST 三路差分逐比特一致；Zone A 自举双阶段（Stage 0/Stage 1）输出逐比特一致。 |
| **`v1.0`** | **完整生态（Full Ecosystem）** | 1. 完整 **EB-2 混合自举闭环**（Zone A ~60% + Zone B ~30% + Zone C ~10%）；<br>2. 全量多目标发射（`wasm32-wasip2` WIT、`#![no_std]` 嵌入式与多语言绑定 SDK）；<br>3. 零停机 `edition` 演化与双向模式透镜迁移；<br>4. Pass-5 因果 UI 边界与完整工具链生态；<br>5. 冻结稳定 `1.0` ABI 与 `GFC1`/`GFI1` 线协议，并完成 Stage 4 `Gift-Eval-50` 实证基准闭环。 | 无核心语言/编译器债务；后续演进按 `edition` 轨道受控推进。 | 全部 16 单元证明与 `G-17`–`G-20` 门禁闭合；`giftc docs-sync --verify-ssot` 零漂移；`v1.0` 兼容性与实证基准报告归档。 |

**切线纪律**：在 `v0.1` 五目标纵向主干未全部通过强制退出门禁前，**禁止**向主干合入任何 `v0.5` 或 `v1.0` 的横向扩张代码（如增量缓存层、完整 LSP 传输层或外部多目标发射器），以确保单主干架构在最小复杂度下率先闭合全链路正确性。

## 6. 被否决方案、权衡与诚实边界

### 6.1 被否决方案汇总

| 编号 | 被否决方案 | 否决依据与反例 |
| :--- | :--- | :--- |
| **R-1** | 平面加权标量化（对硬约束与工程偏好赋予固定线性权重 $w_i$ 求和） | 存在权重敏感性缺陷：任意有限权重均可被极端工程指标补偿，导致允许破坏 LL(1) 或 Wall 2 健全性的不可行解胜出；被词典序 Priority-1 / Priority-2 分层取代。 |
| **R-2** | 为提升通用 LLM 零样本 `pass@1` 而恢复 `if`/`let`/`var`/`pub`/`use` | 违反 `ADR-072` `P-1` 零机械冗余约束，引入永久 $\Omega(|\mathcal{C}|)$ 结构税，严格劣于 `< 450`-Token `llms.txt` + 1-step JSON 修复的 $O(1)$ 摊销方案。 |
| **R-3** | 100% Zone A 纯核自举（将递归 AST、增量缓存与 OS/SMT I/O 全部塞入 `core_m0`） | 违背 Zone A 零堆/目标派生静态栈界/零 FFI 物理红线，导致人工定长缓冲区与状态机过度复杂化，无法支撑现代增量编译与 LSP 交互。 |
| **R-4** | 首版（`v0.1`）并行开发完整 LSP、Salsa、多引擎 SMT 与多目标 WASM | 违背纵向闭环优先原则，在核心类型检查与 Wall 2 复验尚未稳定前放大跨模块耦合，显著拉长首次端到端验证周期。 |

### 6.2 诚实边界与现行状态说明

1. **形式化与实证边界**：词典序约束支配结构、$O(1)$ vs $O(|\mathcal{C}|)$ 渐近 MDL 分解与三区单向依赖拓扑属于形式化架构约束；而 LLM 在 `< 450`-Token `llms.txt` 下的实际 `pass@1` 提升幅度、`60% / 30% / 10%` 的实际代码行分布波动及 `v0.1`–`v1.0` 工程工期属于经验度量，须在后续各阶段实测校准。
2. **现行仓库同步状态**：本裁决在 Layer 1 规范与决策层完成理论统一与 EB-1/EB-2/EB-3 锁定；具体编译器代码实现、Lean 4 词典序辅助引理扩展及 `v0.1` 五目标纵向主干实测验收将在后续受控构建阶段（启用本地 `cargo` 与 `lake` 工具链时）逐步闭合。

## 7. 知识图谱关联边（Knowledge Graph Edges）

- `[refines]` $\to$ [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)（将无限空间帕累托框架统一为词典序约束多目标优化与双半圆证伪闭环，并锁定 EB-1/EB-2/EB-3）
- `[refines]` $\to$ [`ADR-067`](ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md)（以 $O(1)$ KL 税 vs $O(|\mathcal{C}|)$ 结构税深化 `P-1`/`P-3` 语法拐点论证）
- `[refines]` $\to$ [`ADR-065`](ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md)（将 Zone A/B/C 边界具体化为编译器混合自举 60% / 30% / 10% 切分）
- `[refines]` $\to$ [`ADR-064`](ADR-064_SHANNON_INTENT_SLOTS_AND_20_PROOF_GOALS.md)（将香农意图槽位与率失真/MDL 码长分解统一耦合）
- `[governs]` $\to$ [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`docs/architecture/ARCHITECTURE_STANDARD.md`](../archive/README.md#v01-corpus-disposition)
- `[governs]` $\to$ [`llms.txt`](../../../../../llms.txt)
- `[verified_by]` $\to$ [`scripts/check_ssot.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ssot.py)

## 8. MECE Reconciliation Note (Gift Core v1.0 Alignment)

This historical decision record is preserved verbatim for provenance. Its lexicographic Pareto boundary locks (`EB-1` native zero-overload syntax, `EB-2` three-zone hybrid self-hosting, and `EB-3` phased cutlines) are reconciled with the current normative **Gift Core v1.0** baseline as follows:

- **Frozen 21-Word LL(1) Surface Grammar**: `EB-1`'s zero-mechanical-bloat lock converges on the active **21-word** frozen grammar (`17` global + `2` contextual `in`/`by` + `2` loop-only `break`/`continue`) specified in [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md), preserving the amortized $O(1)$ `llms.txt` + `llms-spec.txt` context boundary and zero-keyword-bloat discipline.
- **Ten-Industry Zero-Keyword Closure**: [`RFC-004`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) and [`docs/domains/README.md`](../domains/README.md) confirm that the `14+3+2` / 21-word Pareto knee closes all ten modern computing industries (`D01`–`D10`) with **`+0` global keywords** and **`+0` Wall 2 TCB SLOC**, delegating domain abstractions (`Bitemporal<T>`, `HoldLease<Q>`, `Phi<T, Purpose>`, `Tensor<T, Shape>`, `Crdt<S>`, `PageLease<4096>`, `std.search`/`std.analytics`/`std.cdc`) to pure library layers.
- **Active Cutline & MECE Boundary Authority**: Live engineering cutlines and open verification gaps (`GAP-V3-01` through `GAP-V1-02`) are tracked in [`OPEN_GAPS.md`](../../OPEN_GAPS.md) under the Dual-Axis MECE Constitution in [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md).
