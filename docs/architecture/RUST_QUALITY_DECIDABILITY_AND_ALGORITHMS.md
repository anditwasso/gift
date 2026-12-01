# Rust 代码质量的形式化可计算性与算法边界规范（`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS`）

- **文档标识**：`GIFT-ARCH-RUST-DECIDABILITY-2026` · **Version `v1.0.0`**
- **信息架构定位**：正交四层信息架构中的**工程实现蓝图（`docs/architecture/`）** —— 从可计算性理论（图灵停机问题、Rice 定理与非线性整数算术不可判定性）与编译器算法第一性原理出发，严格界定“Rust 代码质量问题是否均可由机器判定与自动优化”，建立三层可判定性谱系，并明确从文本级正则窥孔向 SSA/CFG/E-Graph 编译器算法优化演进的工程路线。
- **遵循标准**：ISO/IEC/IEEE 42010:2022、RFC 2119 / RFC 8174（`MUST`、`MUST NOT`、`SHALL`、`SHOULD`、`MAY`）
- **SSOT 权威交叉索引**：
  - **终态 Rust-0 代码生成标准与 9 遍管线**：[`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](./RUST0_MASTERPIECE_CODEGEN_STANDARD.md)
  - **全语言 50 维机械完备性全景矩阵**：[`COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md`](./COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md)
  - **端到端旗舰成品代码对照指南**：[`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](../guides/FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md)
  - **编译器渐近复杂度与代码生成质量规范**：[`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](./COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md)
  - **单主干编译器架构与 Wall 2 宪法**：[`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) · [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](../spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)
  - **诚实边界、五大定律与九条人类意图红线（`SPEC-HB-01`）**：[`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](../spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md)
  - **语言设计认识论与意图边界**：[`DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md`](../guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md)

## 1. 核心命题与诚实结论：并非所有 Rust 代码质量问题皆可机判

针对核心架构问题——**“所有 Rust 代码质量问题是否均可由机器静态判定并自动优化至最优？”**——可计算性理论与计算机体系结构给出**严格否定的回答**。将不可判定或非封闭物理问题伪装为“静态规则全自动解决”，只会导致编译器在边界场景中悄然引入误编译、脆弱启发式或虚假安全感。

### 1.1 三项不可逾越的理论与物理下界

1. **Rice 定理（语义性质不可判定性）**：对任意图灵完备语言（包括 Rust 2024 安全子集）而言，凡涉及程序外延语义 $\llbracket P \rrbracket$ 的任意非平凡性质 $\mathcal{P}$（即至少存在一个满足 $\mathcal{P}$ 的程序和一个不满足 $\mathcal{P}$ 的程序），判定“给定程序 $P$ 是否满足 $\mathcal{P}$”均不可归约至停机问题之外，因而不存在对所有输入在有限步内停机且同时满足可靠性（Soundness）与完备性（Completeness）的通用判定算法。例如“某循环是否必然终止”“某无界算术表达式在所有运行期输入下是否永不溢出”“两段任意 Rust 实现是否语义等价”均落入 Rice 定理禁区。
2. **非线性算术不可判定性（Matiyasevich-Robinson-Davis-Putnam 定理）**：带乘法与整数约束的丢番图方程可满足性（对应 SMT 理论中的 `QF_NIA`）不可判定。由此直接推得：一般情形下的非线性数组下标安全、动态乘法溢出边界与复杂数据依赖循环不变量，不存在多项式时间或通用完备静态求解器。
3. **开放微架构与分布式物理非封闭性**：即便限定于有限状态子集，真实 CPU 的乱序执行窗口、多级组相联缓存替换策略、硬件预取器、TAGE 分支预测器历史表、NUMA 互联争用以及分布式网络中的非对称分区与时钟漂移，均属于依赖具体硬件步进与线上流量分布的开放物理过程，无法仅从静态源码或抽象 IR 中完备推演。

### 1.2 Gift 的工程应对原则

Gift 编译器拒绝“以单层静态规则包打天下”的虚幻承诺，而是依据问题本身的可计算性结构实施**三层分层闭环（Stratified Closure）**：

- 对**第一层精确可判定子问题**，**MUST** 采用多项式时间、确定性且语义保真的编译器算法（SSA/CFG/E-Graph/抽象解释/图划分）彻底求解，绝不用脆弱的文本正则替代；
- 对**第二层一般情形不可判定子问题**，**MUST** 通过“有界形式化证书 + 失效封闭（Fail-Closed）回退 + 真实硬件与并发动态预言机”构成工程闭环；
- 对**第三层人类与 AI 可读性及领域品位问题**，**SHOULD** 通过极简正交文法与标杆示范在源头压缩表达方差，避免事后机械润色。

## 2. Rust 代码质量的三层可判定性谱系（Rice 定理边界）

下表界定 Rust 代码质量全谱系的三层边界、理论类别与 Gift 对应工程闭环机制：

| 层级 | 可计算性类别 | 典型 Rust 代码质量属性 | 理论边界与极限 | Gift 工程闭环机制 |
| :---: | :--- | :--- | :--- | :--- |
| **第一层（Tier 1）** | 精确可判定 / 多项式时间算法（$O(N)$ 至 $O(N \log N)$ 或有界燃料收敛） | 词法/语法良构性、强类型与量纲检查、MVS-2A 借用与活性、零 `unsafe`、确定性容器、零告警；代数等价化简、支配树与移动降级、线性区间边界外提、缓存行亲和打包、分支与跳转表布局 | 严格受限于静态可观测结构与显式格/燃料上界；保证 Soundness 与逐字节确定性 | Stage 1–4 静态前端 + Stage 6A 9 遍管线（[`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](./RUST0_MASTERPIECE_CODEGEN_STANDARD.md)）+ 五大 SSA/CFG/E-Graph 算法优化模块 |
| **第二层（Tier 2）** | 一般情形不可判定（Rice 定理 / `QF_NIA`）或开放物理系统 | 非线性算术溢出边界、真实硬件 L1/L2/L3 缓存命中与分支预测率、后端优化等价性、高并发吞吐与分布式长尾延迟（P99/P99.9） | 不存在完备静态判定器；静态模型仅能给出保守上界或代理指标 | Wall 2 有界证明与失效封闭擦除 + 两段 PGO/BOLT 真实采样（`#28`）+ 三路逐比特差分预言机（`#45`）+ Jepsen 非对称分区与线性一致性核验（`#46`） |
| **第三层（Tier 3）** | 非形式化语用与认知设计问题（无客观真值判定器） | 标识符命名语义、领域边界与聚合根划分、抽象层次克制、人类与 AI 协同阅读的最小心智负担 | 高度依赖业务上下文与认知经济学，属于多目标帕累托权衡而非布尔判定 | P-1 22 词零重载正交文法 + [`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](../guides/FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md) 旗舰对照指南 + 快速上手教程 + AI 零样本手册协同保障 |

### 2.1 第一层：精确可判定属性与多项式时间编译器算法

第一层涵盖所有可在静态编译期以确定性算法精确判定或保守可靠优化的质量属性，分为**静态合规基线**与**五项核心编译器算法优化**两部分。

#### 2.1.1 静态合规与零开销基线（精确可判定）

以下属性在语法树、类型环境、控制流图与词元流上具备严格多项式时间判定算法（复杂度合约详见 [`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](./COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) 第 1.2 节）：

1. **语法与类型良构性**：零回溯 LL(1) 无损 CST 构建（$O(N)$）、双向 Hindley-Milner 类型推导与量纲隔离（$O(N \log N)$）、Maranget 决策树穷尽性与死分支判定（$O(M \cdot K)$）。
2. **所有权与内存安全子集**：MVS-2A 非词法生命周期（NLL）借用分析与 Zone A 16 KiB 静态栈帧上界核验；强制 `#![forbid(unsafe_code)]` 且剥离注释/字面量后全文零 `unsafe` 与零 `transmute`。
3. **确定性与零告警卫生**：禁用 `HashMap`、`HashSet`、`RandomState`（统一使用 `BTreeMap`/`BTreeSet` 或 `SmallLinearMap`）；[`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](./RUST0_MASTERPIECE_CODEGEN_STANDARD.md) 第 3 节定义的 16 条 Clippy Pedantic 与 `rustc --edition 2024 -C opt-level=3 -D warnings` 终态契约零抑制（`0 #[allow(...)]`）通过，并由独立可信计算基 [`rust0_ast_verifier.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-verifier/src/rust0_ast_verifier.rs) 复核。

#### 2.1.2 五项核心 SSA/CFG/E-Graph 算法优化模块

真正的机器级代码质量提升不能停留在表面语法格式化，而 **MUST** 建立在可证明语义等价的 IR 算法之上。Gift 在单主干编译器的 MIR/Codegen 层规划并规范以下五项确定性编译器算法模块：

| 优化模块 | 理论基础与核心算法 | 解决的 Rust 质量问题 | 复杂度与确定性防线 |
| :--- | :--- | :--- | :--- |
| **`p1_egraph_optimizer.rs`** | **E-Graph 等式饱和（Equality Saturation）与同余闭包（Congruence Closure）** | 在单一等价类图结构中并行探索结合律、交换律、分配律、代数恒等式、位运算强度削减（如 2 的幂次乘除转位移）与常量折叠，通过确定性代价模型提取全局最优表达式，消除传统顺序重写遍的阶段顺序陷阱（Phase-Ordering Problem）。 | 施加显式最大 E-Node 预算与饱和迭代燃料上限；使用确定性 `BTreeMap`/`Vec` 句柄索引确保跨平台提取结果逐字节一致。 |
| **`p1_ssa_liveness_moves.rs`** | **Cooper-Harvey-Kennedy 迭代支配树 + 稀疏反向活跃性分析（Sparse Liveness）** | 在完整 SSA/CFG 上计算精确支配关系与变量活跃区间（Live-In / Live-Out），识别每个绑定值的最后一次使用（Last-Use）；将非活跃后的 `.clone()` 精确降级为所有权移动（`move`），将只读非 `Copy` 参数收敛为借用（`&T`/`&str`/`&[T]`），并同步执行死存储与不可达块消除。 | 逆后序（RPO）支配树迭代在实际 CFG 上近似 $O(V + E)$；稀疏活跃性沿 SSA Def-Use 链传播，杜绝全图 $O(V^2)$ 稠密位矩阵退化。 |
| **`p1_loop_bounds_hoist.rs`** | **整数闭区间抽象解释（Interval Abstract Interpretation）与循环不变量外提（LICM）** | 在闭区间格 $\mathcal{I} = \{\bot\} \cup \{[l, u]\}$ 上结合拓宽（Widening）与收窄（Narrowing）推导循环归纳变量与切片长度的静态上界；当循环体内访问范围被前导块（Preheader）切片长度静态支配时，将边界守卫与不变量计算外提至循环外，在 `#![forbid(unsafe_code)]` 安全子集内配合切片切分或单遍迭代器消除内层冗余分支。 | 格迭代受显式拓宽阈值约束保证有限步收敛；任一区间不可证或存在潜在整数环绕时失效封闭保留受检访问。 |
| **`p1_cache_affinity_pack.rs`** | **字段共现加权图构建与缓存行亲和图划分（Cache-Line Affinity Packing）** | 统计各热路径基本块内结构体字段的共现访问频次，构造无向加权亲和图 $G = (V, E, w)$；在满足自然对齐降序零填充约束（[`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](./COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) 第 2.2 节）的前提下，将高亲和热字段紧致打包至同一 64B 缓存行，将低频冷字段拆出，并对多核并发写字段施加 128B 隔离（协同 [`p1_cache_soa_dma_layout.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/opt/cache_soa_dma_layout.rs)）。 | 采用确定性贪心/谱启发式图划分并按字段声明序稳定消解平局；严格零 `HashMap` 与零随机种子，保证结构体布局跨主机逐字节可复现。 |
| **`p1_branch_layout_opt.rs`** | **Pettis-Hansen 基本块链合并（Chain Merging）与跳转表密度规划** | 依据静态分支概率启发式或 PGO 边权重构造加权控制流边集，按权重降序执行 Pettis-Hansen 链合并，使高频路径落为顺序直落（Fall-through）以降低指令缓存（I-Cache）缺失；对多臂 `match` 按判别式密度 $\rho = k / (\max - \min + 1)$ 在密集跳转表、平衡二分树与线性哨兵间进行代价规划，并将冷路径错误构造器隔离标注 `#[cold]`。 | 边排序时间复杂度 $O(E \log E)$，并查集链合并近似 $O(E \alpha(V))$；相等权重按基本块拓扑编号确定性决胜。 |

### 2.2 第二层：一般情形不可判定——有界近似与动态预言机闭环

对于跨越 Rice 定理边界或受制于真实物理硬件/网络环境的 Rust 代码质量属性，任何纯静态单次扫描均无法给出完备保证。Gift 通过四项正交机制将其闭合为可验证、可观测的工程闭环：

1. **非线性算术边界 → Wall 2 有界证明与失效封闭擦除**
   - **理论障碍**：通用整数乘法、模运算与复杂循环不变量的可满足性落入 `QF_NIA` 不可判定域，无法保证所有合法程序均能在有限时间内被自动证成。
   - **工程闭环**：Stage 5 在显式超时与燃料预算（`within`）下调用外部 SMT 求解器搜索证明，并仅将产出的 `GFC1` 证明证书交付独立小 TCB 核验器（[`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](../spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)）进行线性时间复核。[`proof_erased_codegen.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/opt/proof_erased_codegen.rs) 仅在无损 `i128` 区间算术确认 $[L, U] \subseteq [\text{T::MIN}, \text{T::MAX}]$ 时将算术降级为无分支 `wrapping_*` 并附 `proof_cert_id`；若超时或不可证，**MUST** 失效封闭保留 `checked_*` / `saturating_*`，绝不引入 `unsafe` 或跳过核验。
2. **真实硬件微架构缓存命中与分支预测 → 两段 PGO / BOLT 真实采样（`#28`）**
   - **理论障碍**：静态亲和图与静态分支概率启发式无法精确预测真实 CPU 的乱序执行冲突、硬件预取行为、多核缓存一致性抖动以及生产流量的长尾分布。
   - **工程闭环**：完备性矩阵维度 `#28`（[`p1_debug_pgo_observability.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/analysis/security/debug_pgo_observability.rs)，见 [`COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md`](./COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md) 第 5 节）定义两段真实采样闭环：首先在代表性工作负载下采集指令剖面（Profile-Guided Optimization, PGO）与机器码级基本块采样（BOLT），随后将实测权重回灌至内联阈值、冷热块分裂与 `p1_branch_layout_opt.rs` 的 Pettis-Hansen 排布中，以物理硬件实测取代静态臆测。
3. **优化语义等价性 → 三路逐比特差分预言机（`#45`）**
   - **理论障碍**：判定“经过多遍优化后的目标机器码与源程序在所有输入上语义等价”在一般情形下不可判定；编译器优化自身可能携带实现缺陷（Miscompilation）。
   - **工程闭环**：完备性矩阵维度 `#45`（[`p1_mutation_diff_jepsen.rs`](https://github.com/sec-platform/gift/blob/0c76c5d9ed936102d1040ff886584a94343d1bb4/crates/gift-v1-frontend/src/fuzzers/harness/mutation_diff_jepsen.rs)）建立三路逐比特差分预言机，对同一随机/变异生成的程序与确定性输入同步执行三路对照——参考解释器（VM）、本地 `rustc --edition 2024 -C opt-level=3` 原生二进制与 `wasm32` 目标产物。任一输出比特分歧即触发确定性 `ddmin` 反例缩减并固化至回归种子库，持续拦截优化遍引入的语义漂移。
4. **并发吞吐、调度公平性与长尾延迟 → Jepsen 故障注入与线性一致性核验（`#46`）**
   - **理论障碍**：多线程与分布式系统的状态交错空间随并发度呈指数增长，吞吐坍塌、活锁与 P99.9 尾延迟往往仅在非对称网络分区、时钟跳变或背压拥塞的罕见组合下暴露。
   - **工程闭环**：完备性矩阵维度 `#46`（[`p1_mutation_diff_jepsen.rs`](https://github.com/sec-platform/gift/blob/0c76c5d9ed936102d1040ff886584a94343d1bb4/crates/gift-v1-frontend/src/fuzzers/harness/mutation_diff_jepsen.rs)）将确定性仿真调度（DST）与 Jepsen 风格混沌注入（非对称分区、包丢弃/乱序、负向时钟跳变）结合，对并发与分布式执行历史执行机械线性一致性（Linearizability）核验与尾延迟回归门禁，以可复现的反例轨迹替代人工压测猜想。

### 2.3 第三层：人类与 AI 可读性及领域抽象品位

命名是否贴合业务语义、状态机是否切分在正确的领域边界、接口是否让人类工程师与 AI 代理在最小心智负担下一次理解——这类问题不属于形式语言的可判定谓词集合，也不应交由启发式打分器强行裁决。Gift 采用**四位一体源头协同保障**：

1. **P-1 22 词零重载正交文法**：冻结的 22 词极简表层语法消除了同义语法糖、隐式强制转换与上下文相关关键字重载（见 [`DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md`](../guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md)），从源头收敛人类作者与大模型输出的结构方差，使“清晰、直白、唯一规范排版”成为默认形态。
2. **旗舰对照指南锚定成品标杆**：[`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](../guides/FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md) 通过 Zone A 金融双式清结算、Zone B 弹性订单状态机与高吞吐流式管道三类端到端对照，将抽象品位具象化为可逐行审查的输入/输出契约（如 `unit` 量纲命名、零堆 `ScaledI64`、单遍 `|>` 流式管道与惯用 Rust 2024 借用签名）。
3. **快速上手教程建立人类建模直觉**：通过循序渐进的领域建模范式引导开发者在编写第一行代码时即正确区分 Zone A 纯状态核、Zone B 弹性数据层与 Zone C 宿主边界，防止“先写出臃肿面条代码、再指望优化器擦屁股”的反模式。
4. **AI 零样本手册与结构化自愈闭环**：配合面向编码代理的 AI 零样本手册、`giftc ai-skeleton` 按需符号骨架摘要（完备性矩阵 `#50`）以及统一结构化诊断与 1-Step Fix-It（维度 `#3`），使 AI 在零样本条件下即可稳定产出语义清晰、边界正交、一次通过编译与证明核验的高质量源码。

### 2.4 Rust-0 三级机械化分诊标准（3-Tier Rust-0 Mechanization Triage）

前文 `§2.1`–`§2.3` 回答的是“某类质量属性在理论上**能否**由机器判定”；面向编译器工程落地，本节进一步确立全仓唯一的 **Rust-0 三级机械化分诊标准（3-Tier Rust-0 Mechanization Triage）**，回答“给定一项具体的 Rust-0 优化或变换，编译器**应当**自动执行、持门禁有条件执行，还是严格拒绝对其静默机械化”。本标准与 [`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](../spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md) `§6`（九条人类意图红线 `HIR-01`–`HIR-09`）构成正交闭合，不复写红线主表。

| 机械化分级 | 准入判据（Entry Criterion） | 失效封闭与红线守卫（Fail-Closed Rule） | 归属 Rust-0 遍与 SSA/CFG/E-Graph 模块 |
| :--- | :--- | :--- | :--- |
| **`AUTO_MECHANIZE`**<br>（无条件确定性机械化） | 零条件熵可派生机械税（`Gift68::DerivableTax`）、多项式时间（$O(N)$ 至 $O(N \log N)$）、严格语义保真、不依赖外部证明/剖面且与 `HIR-01`–`HIR-09` 零冲突。 | 默认管线中确定性自动执行（严格 `BTreeMap`/`BTreeSet`）；合规性由 `p1_rust0_clippy_pedantic_gate`（`R01`–`R16`）硬阻断。 | Pass 1（私有/非 ABI 只读借用降级与死 `.clone()` 消除，`p1_ssa_liveness_moves.rs`）、Pass 3（零中间 `Vec` 迭代器融合）、Pass 4（Maranget 决策树与私有无载荷 `#[repr(u8)]`）、Pass 5（私有非 ABI 记录自然对齐降序与 `#[repr(transparent)]` 量纲新类型）、Pass 7（保留 `HIR-07` 失败点可见性的 `#![no_std]` 错误枚举与 `#[cold]`）、Pass 8–9（门禁与确定性打包）、`p1_egraph_optimizer.rs`（有界燃料纯代数恒等式）。 |
| **`GATED_MECHANIZE`**<br>（证明/剖面/契约门控机械化） | 仅当显式可验证前置门禁同时满足时方可触发：Wall 2 `VerifiedRange`/`GFC1 v2` 证书、Rust 2024 `const fn` 纯度与非公开 SemVer 约束、PGO/BOLT `#28` 实测权重，或 `gift.toml [limits.rust0_mechanization]` 显式授权。 | 门禁缺失、求解超时、燃料耗尽或触及 `HIR-06`–`HIR-08` 时，**MUST** 失效封闭回退至保守安全形态（保留 `checked_*`、标准布局或非 `const` 签名），绝不猜测或引入 `unsafe`。 | Pass 2（`p1_rust0_branchless_arith`：持 Wall 2 `VerifiedRange` 方可擦除 `checked_*`）、Pass 4（`NonZero*` 空位优化：持非零证明且不破 `HIR-08`）、Pass 5（`p1_cache_affinity_pack.rs` / 64B–128B 对齐打包：限于私有非 ABI 或显式声明/PGO `#28` 授权，严守 `HIR-06`/`HIR-08`）、Pass 6（`p1_rust0_const_eval_emit`：限于私有纯函数或显式 `const` 公开契约，严守 `HIR-08`）、`p1_loop_bounds_hoist.rs`（区间抽象解释支配证明门控）、`p1_branch_layout_opt.rs`（PGO `#28` 或确定性静态启发式门控）。 |
| **`EXPLICIT_HUMAN_CHOICE_OR_LLVM`**<br>（禁止静默机械化：人类显式抉择 / LLVM 后端委派） | **子轨 A（`EXPLICIT_HUMAN_CHOICE`）**：落入 [`SPEC-HB-01`](../spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md) `§6` 九条人类意图红线（`HIR-01`–`HIR-09`）的不可约领域、访问模式、失败可见性、公共 SemVer/ABI 与宏观架构拓扑抉择。<br>**子轨 B（`DELEGATE_TO_LLVM`）**：NP-complete/不可判定或高度依赖宿主机硅片微架构的底层代码生成（`DEL-01`/`DEL-08`、`HB-06`）。 | Gift 前中端与 Rust-0 发射器 **MUST NOT** 对任一子轨实施静默猜测或覆盖：子轨 A 须保留人类显式表层/契约接口；子轨 B 须保持干净惯用 Rust-0 语义并全权交由 `rustc`/LLVM 后端与三路 DDC 差分预言机闭环。 | **子轨 A**：`AoS <-> SoA` 与容器拓扑选型、盲目 `align(64)` 取舍（`HIR-06`）；失败点可见性（`HIR-07`）；公开 `pub`/`port` ABI 布局与 `pub const fn` SemVer 承诺（`HIR-08`）；宏观架构与演进拓扑（`HIR-09`，见 `§2.5`）；领域建模/舍入/效应/四态恢复/不可判定证明（`HIR-01`–`HIR-05`）。<br>**子轨 B**：寄存器着色与溢写、指令调度、SIMD 自动向量化与目标微架构内联启发式（含禁止滥用全量 `#[inline]`）、调用约定与 `lto = "fat"` 链接期优化（`DEL-01`/`DEL-08`）。 |

### 2.5 编程范式、GoF 设计模式与架构风格的确定性三分类

在 `§2.4` 三级机械化分诊标准之下，本节作为全仓唯一权威真源（其他文档仅链接委托、严禁复写），将主流编程范式、GoF 23 种设计模式及软件架构风格严格归入以下三类确定性工程边界：

| 确定性分类 | 对应分诊层级 | 覆盖范式 / GoF 模式 / 架构风格 | Gift 语言与 Rust-0 确定性落盘机制 |
| :--- | :---: | :--- | :--- |
| **A. 语言固有消融**<br>（零模式样板） | `AUTO_MECHANIZE` | **Strategy / Command / Template Method**；**Visitor**；**Iterator**；**Null Object**；**State**；**RAII / Guard**；**Builder**；**Singleton** | • **Strategy / Command / Template Method**：闭式代数枚举或一等函数经静态单态化内联，零 `dyn Trait` 虚表与堆装箱。<br>• **Visitor**：代数和类型配合穷尽 `match` + Maranget 最优决策树，消除双分派样板。<br>• **Iterator**：流式管道 `|>` 经纯度门控融合迭代器降级为单遍零中间 `Vec` 循环。<br>• **Null Object**：显式 `Option<T>` + 流敏感收窄 + 私有非零 `NonZero*` Niche 空位优化。<br>• **State**：`design` 类型状态机降级为 `step_in_place` 原地零分配状态转移。<br>• **RAII / Guard**：线性 `OneShotLease` 与词法 `with_lease` 精确一次清理，静态拒止资源逃逸。<br>• **Builder**：原生命名参数 + 默认值 + 结构展开更新，消除流式构造器样板类。<br>• **Singleton**：编译期永久禁止全局可变状态，强制以显式 `port` 静态依赖注入（Static DI）替代。 |
| **B. 确定性后端映射**<br>（编译器统一落盘） | `GATED_MECHANIZE` | **Hexagonal / Ports-and-Adapters（六边形架构）**；**Actor / CSP / Async 并发范式**；**封闭静态分发 vs 显式开放插件边界** | • **Hexagonal / Ports-and-Adapters**：由 `port` 与 `! Effect` 静态证据 trait 在类型与三区隔离层（Zone A/B/C）天然强制，适配器合约受 `HostAdapterContract` 静态门禁。<br>• **Actor / CSP / Async**：表层保持无红蓝染色同步直白逻辑与显式 `within d` 超时，由编译器按区域门控确定性降级为 Zone A 单写者状态机或 Zone B `PersistedCps` 可重放持久化状态机。<br>• **封闭静态分发 vs 显式开放插件边界**：默认对模块内/工作区内封闭枚举执行静态单态化零虚表分发；仅当人类显式声明 Zone C 开放插件 `port`/FFI 边界时，按 `HIR-08` 锁定稳定 ABI 封送层。 |
| **C. 不可机器化宏观权衡**<br>（人类显式架构主权） | `EXPLICIT_HUMAN_CHOICE`<br>（委托 [`SPEC-HB-01`](../spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md) `§6 HIR-09`） | **Event Sourcing vs CRUD**；**CQRS 读写分离**；**Saga 补偿拓扑**；**强一致 vs 最终一致（CAP）**；**同步直调 RPC vs 异步消息队列**；**单体静态部署 vs 独立微服务部署（Conway 边界）** | 受 `Law 3`、`Law 5` 与 [`SPEC-HB-01`](../spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md) `§6 HIR-09` 刚性保护：上述权衡直接耦合组织边界、故障域隔离、业务补偿语义与延迟/一致性物理上限，编译器 **MUST NOT** 静默猜测或自动切换，必须由人类在源码架构边界与 `port` 契约中显式锁定。 |

#### 生成态 Rust 六大架构组织机制（`codegen/arch/` · 受 `gift.toml [limits.rust0_architecture]` 管辖）

为将上述 `§2.5` A/B 类范式与架构边界确定性落地为高内聚、低耦合、可演进的生成态 Rust 2024 工程结构，编译器在 `crates/gift-v1-frontend/src/codegen/arch/` 下统一收口以下 **6 项架构组织合成机制**（所有阈值与开关均由 `gift.toml [limits.rust0_architecture]` / `Rust0ArchitectureLimits` 控制，默认遵循保守失效封闭策略，严禁越过 [`SPEC-HB-01`](../spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md) `§6 HIR-01`–`HIR-09`）：

| # | 合成模块（`codegen/arch/`） | 对应分诊层级 | 架构组织职责 | `[limits.rust0_architecture]` 与红线约束 |
| :-: | :--- | :---: | :--- | :--- |
| **1** | `topology_planner.rs` | `AUTO_MECHANIZE` / `GATED_MECHANIZE` | 依据模块依赖 DAG 与区域归属规划生成态 Crate/子模块分层拓扑、薄 `mod.rs` 路由门面与可见性收口（`pub(crate)` 优先），杜绝循环依赖与平铺膨胀。 | 受单目录模块扇出与分层策略上限约束；不得静默改变跨包部署/微服务边界（`HIR-09`）。 |
| **2** | `parse_dont_validate.rs` | `AUTO_MECHANIZE` | 将 `unit` 量纲、域不变量与入站 `Untrusted<T>` 校验合成零开销新类型（`#[repr(transparent)]`）与构造期解析入口，在边界处一次性完成合法性构造而非热路径重复校验。 | 私有内部构造自动收紧；对外 `port` 边界须保留显式校验错误与失败点可见性（`HIR-07`/`HIR-08`）。 |
| **3** | `typestate_synth.rs` | `AUTO_MECHANIZE` | 将 `design` 状态机与线性资源生命周期合成为编译期类型状态机（零大小状态标记 / `PhantomData` 或无载荷 `#[repr(u8)]` 状态枚举）与原地 `step_in_place` 转移方法。 | 非法状态跃迁静态不可表达；不得静默吞并状态警卫或改变显式业务跃迁语义（`HIR-01`/`HIR-07`）。 |
| **4** | `dispatch_synth.rs` | `AUTO_MECHANIZE`（封闭） / `GATED_MECHANIZE`（开放） | 默认将封闭代数变体与工作区内多态策略合成为静态单态化枚举分发（零 `dyn Trait` 虚表）；仅在显式声明开放插件 `port` 时生成受控边界适配分发壳。 | 默认禁止静默引入动态分发；开放插件 ABI 边界受 `HIR-08`/`HIR-09` 显式锁定。 |
| **5** | `semver_evolution.rs` | `GATED_MECHANIZE` | 针对导出 `pub`/`port` 类型与枚举自动合成 `#[non_exhaustive]`、受控构造器、字段访问器及与 `GFI1.sig_hash`/`GFCBOR1` 墓碑对齐的向后兼容演进防线。 | 严禁静默重排公开 `#[repr(C)]` 字段、变更枚举判别值或提升 `pub const fn`（`HIR-08`）。 |
| **6** | `macro_skeletons.rs` | `GATED_MECHANIZE` | 为合规样板（如确定性 `Display`/`Error`/新类型算术与 `port` 适配桩）生成零运行期开销的声明式骨架与最小 trait 实现，杜绝脆弱过程宏与 `#[allow(...)]` 抑制。 | 严格受 `[limits.rust0_architecture]` 生成开关与 `R01`–`R16` 零告警门禁约束，禁止生成隐藏控制流或隐式失败点（`HIR-07`）。 |

## 3. 文本级正则窥孔 vs. SSA/CFG/E-Graph 算法优化：本质差异与升级路线

在编译器与代码生成器的工程演进中，一类常见误区是将“基于字符串的正则替换/窥孔清理”误认为“编译器优化”。本节从理论与工程两方面严格区分二者的本质边界，并定义 Gift 的四阶段升级路线。

### 3.1 本质差异对比矩阵

| 对比维度 | 文本级正则窥孔（Regex / Text Peephole） | SSA/CFG/E-Graph 编译器算法优化 |
| :--- | :--- | :--- |
| **操作抽象层** | 原始字符流或扁平词元序列；无作用域、无类型、无控制流图。 | 类型化 SSA 静态单赋值 IR、完整 CFG 支配树、等价类图（E-Graph）与抽象解释格。 |
| **控制流与别名感知** | **盲视**：无法跨基本块追踪变量定义-使用链（Def-Use），无法判断循环回边、分支合流或变量是否仍活跃。 | **精确感知**：基于支配树、稀疏活跃性与逃逸分析精确掌握每个值的生命周期、修改点与支配边界。 |
| **语义等价保证** | **无保证**：极易受变量遮蔽、宏展开、类型推导变更或隐式 `Drop` 副作用干扰，导致误替换或编译失败。 | **可证等价（Sound）**：每条变换受前置不变量（如纯度、无溢出区间证书、活跃性边界）守卫，不满足即失效封闭回退。 |
| **阶段顺序敏感性** | **高度敏感**：规则按书写顺序串行触发，前一条正则替换可能破坏后一条模式，陷入局部最优或死循环风险。 | **低敏感或免疫**：E-Graph 等式饱和在等价类中并发保留所有等价形态并按全局代价统一提取，从结构上化解阶段顺序问题。 |
| **可组合性与维护成本** | 规则数增长后呈 $O(R^2)$ 隐式耦合，边界特例不断堆叠，形成脆弱的补丁墙。 | 各遍遵循正交 IR 契约与单调格收敛定理，可独立单元测试、形式化审计并与差分预言机联动验证。 |
| **在 Gift 中的唯一合法定位** | **仅限终态合规红线与卫生扫描**（如 `p1_rust0_clippy_pedantic_gate` 的 16 条禁用词元/属性审查），**MUST NOT** 承担核心语义重写。 | **全部语义等价变换、内存布局与性能代码生成的唯一权威载体**。 |

### 3.2 三类典型反例：为何正则窥孔必然失效

1. **反例一：跨分支 `.clone()` 消除**
   - 文本级窥孔若仅匹配 `let y = x.clone();` 并尝试删除 `.clone()`，无法判断 `x` 在后续 `if`/`match` 分支或外层循环的下一次迭代中是否被再次读取。盲目重写将直接触发 Rust 借用检查失败（use of moved value）；保守不删则导致热路径残留堆拷贝。
   - **算法正解**：`p1_ssa_liveness_moves.rs` 在 SSA/CFG 上计算精确支配树与反向活跃性；仅当 `x` 在当前语句点之后 `Live-Out` 集合为空（且不跨越循环回边活跃）时，才将其安全降级为所有权移动。
2. **反例二：复合代数与位运算化简**
   - 表达式 `(a * 2 + a * 2) / 4` 若依赖串行文本正则，可能先将 `* 2` 替换为 `<< 1`，从而错失提取公因式与 `/ 4` 抵消为 `a` 的全局最优解，甚至因无符号/有符号溢出语义差异引入错误。
   - **算法正解**：`p1_egraph_optimizer.rs` 结合 Wall 2 无溢出证书将等价形态同时并入 E-Graph，在有界饱和后由确定性代价函数直接提取最简安全表达式。
3. **反例三：循环内切片边界检查消除与热字段打包**
   - 正则无法理解 `for i in 0..n` 中 `n <= slice.len()` 在循环前导块已被支配，也无法统计跨函数热路径中哪些结构体字段在同一缓存行内高频共现。
   - **算法正解**：分别由 `p1_loop_bounds_hoist.rs` 的区间抽象解释与 `p1_cache_affinity_pack.rs` 的字段亲和图划分完成，语义与物理布局双重可证。

### 3.3 四阶段确定性升级路线

为确保演进过程全程可验证、零语义回退，Gift 的优化架构按以下四个严格有序阶段推进：

1. **Phase A（合规门禁与优化职责解耦）**：明确划分边界——文本/词元级扫描仅驻留于终态硬门禁（[`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](./RUST0_MASTERPIECE_CODEGEN_STANDARD.md) 第 3 节 `p1_rust0_clippy_pedantic_gate` 与 [`rust0_ast_verifier.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-verifier/src/rust0_ast_verifier.rs)），负责阻断 `unsafe`、`#[allow(...)]`、`HashMap`、`.unwrap()` 等确定性违规；所有语义级重写逐步迁离源码文本拼接层。
2. **Phase B（核心 SSA/CFG 与 E-Graph 前移）**：在既有 [`mir_ssa_optimizer.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/opt/mir_ssa_optimizer.rs)（SCCP/GVN/LICM/DCE）与 [`p1_rust0_pass.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/passes/rust0_pass/mod.rs) 基础上，接入 `p1_egraph_optimizer.rs` 与 `p1_ssa_liveness_moves.rs`，将代数化简、借用降级与死拷贝消除全部收口为基于 SSA/CFG 的语义保真变换。
3. **Phase C（抽象解释与微架构感知布局闭环）**：接入 `p1_loop_bounds_hoist.rs`、`p1_cache_affinity_pack.rs` 与 `p1_branch_layout_opt.rs`，消费 Stage 5 Wall 2 `VerifiedRange` 区间证书与 Stage 5D 布局规划元数据，在 `#![forbid(unsafe_code)]` 红线内打通循环边界外提、64B/128B 缓存行亲和重排与 Pettis-Hansen 分支/跳转表布局。
4. **Phase D（第二层动态预言机持续验证）**：将上述全部第一层算法遍纳入完备性矩阵 `#28`（PGO/BOLT 真实采样权重回灌）、`#45`（VM / `rustc -O3` / `wasm32` 三路逐比特差分预言机）与 `#46`（DST + Jepsen 线性一致性与尾延迟门禁）的持续回归闭环，确保每一项新增优化在真实硬件与并发压力下既语义无误又具备可复现性能收益。

## 4. 工程验证边界、确定性红线与本地复核命令

### 4.1 强制工程红线（RFC 2119）

1. **确定性容器与复杂度红线**：所有第一层算法优化模块 **MUST NOT** 使用 `HashMap`、`HashSet` 或 `RandomState`，**MUST NOT** 引入 `.iter().find(` 隐式 $O(N^2)$ 线性退化；所有图/格遍历 **MUST** 具备显式迭代或燃料上界。
2. **失效封闭（Fail-Closed）红线**：任何算法遍在遇到未知外部调用、不可证非线性边界或燃料耗尽时，**MUST** 保持原语义安全形态并保留受检算术/边界检查，**MUST NOT** 猜测或发射 `unsafe`。
3. **机械化分诊、范式分类与意图红线**：所有优化遍与代码生成变换 **MUST** 严格遵守 `§2.4` 三级机械化分诊标准、`§2.5` 编程范式/GoF 模式/架构风格确定性三分类及 [`SPEC-HB-01`](../spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md) `§6` 九条人类意图红线（`HIR-01`–`HIR-09`）；任何触及 `GATED_MECHANIZE` 未达门禁条件或 `EXPLICIT_HUMAN_CHOICE_OR_LLVM` 边界的优化 **MUST** 失效封闭保留原安全语义。
4. **诚实边界声明**：静态门禁脚本用于高速拦截结构、确定性、文档链接与规范漂移，**不能替代**目标主机上的实机 `rustc`、`clippy::pedantic`、Lean 4 定理编译校验以及真实硬件 PGO/BOLT 与 Jepsen 动态压测。

### 4.2 本地静动态复核命令

```bash
# 1. 运行全仓 SSOT 卫生、零坏链与禁用词静态检查（零外部依赖 Python 3.11+）
python3 scripts/check_ssot.py

# 2. 运行 Rust-0 代码生成质量门禁（Gate 6）与 50 维完备性矩阵门禁（Gate 7 & Gate 8）
python3 scripts/check_rust0_codegen_quality.py
python3 scripts/check_language_completeness_matrix.py
python3 scripts/check_50dim_completeness_matrix.py

# 3. 在具备 Rust 2024 工具链的目标主机运行全工作区单测与 Clippy Pedantic 零告警复核
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -W clippy::pedantic -D warnings
```
