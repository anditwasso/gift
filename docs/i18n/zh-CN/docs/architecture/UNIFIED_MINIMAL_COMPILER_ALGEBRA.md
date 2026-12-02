> **语言**: [English](../../../../architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md) | **简体中文**

# 统一极简编译器代数：五核收束架构

本文从代数视角阐述[当前编译路径](README.md)、[算法目录](../../../../architecture/COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md)与[十大行业零关键字领域图谱](../../../../domains/README.md)。[Clean Spec](../../../../../spec/README.md) 掌握规范性契约，具体路径实际调用的算子以源码为准。

## 0. 第一性原理代数宪章（`λ_GUA` 4+1 母代数）

如下模型将资源、数值约束、效应、纪元与精化彼此正交分离。具名算子作为设计参考，其在具体编译路径中的覆盖度须以实现证据为准。

1. **单一母代数（`λ_GUA` 4+1 不可约正交基）：**
   $$
   \operatorname{Basis}(\lambda_{\mathrm{GUA}}) = Q_{\text{comonad}} \;\perp\; I_{\text{Oct}} \;\perp\; E_{(\le k, \le t)} \;\perp\; T_{\text{epoch}} \;\oplus\; \operatorname{Ref}_{(K,\pi)}
   $$
   - $Q_{\text{comonad}}$：逆变资源 / 线性 / 重数余单子（`{0, 1, ω}`、Perceus/MVS-2a）。
   - $I_{\text{Oct}}$：协变索引与数值约束域（区间 $\to$ 紧致八边形 $\to$ 局部多面体）。
   - $E_{(\le k, \le t)}$：协变效应与恢复双格（`Outcome4`、效应行、定时仿射 MPST）。
   - $T_{\text{epoch}}$：纪元纤维化（公理 A2 零停机模式 / 类型状态 / CPS 迁移）。
   - $\operatorname{Ref}_{(K,\pi)}$：元层级精化与投影（`GFC3-v1` 证明证书与 `GFTSPAN1`/`GFTDEC01` 可观测性）。
   - **严格 3 条规范桥接律**：势能桥 $\Phi : I \to Q$（AARA 代价语义）、模态分配律 $\lambda_{q,e}$（资源-效应交互）以及单调纪元棘轮 $V_t$。

2. **五类带库实现的代表性算法族**：其结论依赖所述模型与适用输入，端到端使用及硬件性能须由独立证据证实。
   1. **SSA 弦图 $O(|V| + |E|)$ LexBFS-PEO 精确着色 —— 已实装（`crates/gift-codegen/src/ssa_graph_color.rs`）**：实现 `lex_bfs_peo`、`is_perfect_elimination_order` 与 `color_chordal_ssa_peo`，在弦图 SSA 冲突图上执行线性时间精确着色，并与 George-Appel 迭代寄存器合并（`allocate_registers_irc`、`verify_irc_coloring`）协同作为通用 CFG 主力。
   2. **按需局部 CEGAR 紧致八边形（`±x ± y <= c`）域提升 —— 已实装（`crates/gift-verify/src/range_cert.rs`）**：实现 `OctagonZone`（`DEFAULT_OCTAGON_FUEL`）与 `lift_cegar_octagon_refinement`，仅在区间证明失败时局部提升精度（`ClosedInterval` $\to$ `Packed Octagon`），避免付出全局关系域开销。
   3. **定次 $d$ AARA 二项式基 LP 代价语义 —— 已实装（`crates/gift-verify/src/smtlib.rs`）**：实现 `AaraBinomialPotential`、`AaraCostConstraint`、`AaraCostCertificate` 与 `verify_aara_binomial_cost_bound`，经由二项式基线性规划势能函数核验多项式资源/燃料代价上界。
   4. **CALM 三级自动 RTT 下界合成 —— 已实装（`crates/gift-effect/src/persisted_cps.rs`）**：实现 `CalmRttTier`、`classify_effect_label_tier`、`CalmSynthesisVerdict` 与 `synthesize_calm_rtt_tier`，饱和信息论 RTT 下界（`0 RTT` 单调 / `0 RTT` Escrow 有界 / `>= 1 RTT` 协调屏障）。
   5. **零证明税主类型推导 —— 已实装（`crates/gift-typeck/src/jpi5.rs`）**：实现 `Multiplicity::{Zero, One, Omega}`、`PrincipalJudgment` 与 `infer_zero_tax_principal`，统一 Hindley-Milner + `{0, 1, ω}` 重数 + 紧致八边形/液态精化 + AARA LP，使人类作者无需承担标注税即可声明纯意图。

3. **统一证明层级诚实律（`T0`–`T3`）：**
   - **`T0`（线常量一致性）**：自动化逐字节比对 Rust 与 Lean 间的线协议常量、操作码、位掩码与域标签。
   - **`T1`（抽象模型）**：抽象 IR/演算模型上的机械化 Lean 4 证明（实时数量与 `0 sorry` 状态见 [`THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md)）。
   - **`T2`（核验器 / 差分预言机）**：独立 Wall-2 证书核验与 `--verify-diff` 验证；范围与当前证据追踪于[信任边界](../../../../../TRUST_BOUNDARY.md)。
   - **`T2.5`（交叉提取 TCB 等价性）**：机械化 Lean 到 Rust 的 TCB 常量与谓词对应（`TcbRustEquivalence.lean`）。
   - **`T3`（认证编译器端到端双模拟）**：从源码 AST 到输出机器字节的机检端到端等价性（CompCert/CakeML 标准）——**在当前保证模型中仍为开放项**。[开放工程缺口](../../../../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10)。
   - **宪章铁律**：严禁将 `T1` 抽象模型或 `T2` 差分检查包装为 `T3` 认证编译器双模拟。

## 1. 实现的代数视图

五类复现视图组织了整体设计。单个编译遍既可复用多个视图，也可保留在共享辅助之外（如语法、线协议或目标编码器）。[共享算子](../../../../../crates/gift-ir/src/unified_kernel.rs)

- **`UnionFind`**：按 `min(Id)` 代表元打破平局的确定性路径压缩并查集。
- **`MonotoneLattice`**（`Lattice` 特质 + `solve_monotone_fixed_point` / `FixedPointOutcome`）：带显式扩宽的燃料有界 Jacobi 风格单调不动点求解器。
- **`ClosedInterval`**：支持凸包并、交运算与有界阈值扩宽的无损 `i128` 闭区间域。
- **`node_operand_ids`**：规范零重复 `UpqNode` 操作数提取辅助（被中端与代码生成模块广泛复用，包括 `egraph`、`sccp_gvn_licm`、`alias_escape_sroa`、`liveness_layout`、`structurizer`、`sea_of_nodes_gcm`、`loop_opt`、`ipo_inliner`、`polyhedral_vec`、`persisted_cps_emit`、`jpi5`、`congruence_euf_arith`、`isel_sched` 与 `range_cert`）。

### 算子角色与适用声明

下表将算子族关联至选定目录条目。请结合各算子自身前提解读复杂度上界；视图归属描述组合关系，彼此允许交叠。

| 视图 | 数学算子 | 关联目录条目 | 模型代价 |
| :---: | :--- | :--- | :--- |
| **K1** | **单调格不动点引擎**（带 $\nabla / \Delta$ 的 $x = \bigsqcup F(x)$） | SCCP、闭区间抽象解释、`VerifiedRange` `i128` + 按需 CEGAR 紧致八边形（`±x ± y <= c`）、`ReprSynth` 位宽收窄、逃逸/污点/能力/效应行/NLL 数据流（`#012`、`#018–#019`、`#022`、`#025`、`#030`、`#051–#052`、`#061`） | $O((\|N\| + \|E\|) \cdot h)$ 或带有限扩宽 $W$ 的 $O(\|N\| \cdot W)$ |
| **K2** | **同余闭包并查集引擎**（$\langle U, \text{find}, \text{union}, \text{canon}, \text{rebuild} \rangle$） | E-Graph 等价饱和、GVN、EUF 同余闭包、Steensgaard 指向别名、HM + 零证明税主类型推导（`jpi5.rs`）、Pettis-Hansen 链合并、PGO/BOLT C3 聚类（`#011`、`#027`、`#050`、`#052–#053`、`#058`、`#065`） | 基础并查集 $O(N \cdot \alpha(N))$；同余重建 $O(N \log N)$ |
| **K3** | **支配树结构主干**（$\langle \text{idom}, \text{DF}, \text{LCA}, \text{LoopTree}, \text{ipdom} \rangle$） | `Hybrid-SemiNCA-BLT`、Cytron 最小 SSA / 出 SSA、Click Sea-of-Nodes GCM、自然循环 / LICM / SCEV / LSR / 展开 / TCO、Hammock/循环 CFG 到 AST 结构化器（`#048–#049`、`#054–#055`、`#060`） | 构建 $O((V + E)\alpha(E, V))$；查询 $O(1)$–$O(\log V)$ |
| **K4** | **冲突与依赖 DAG 引擎**（$\langle G_{\text{live}}, G_{\text{int}}, D_{\text{dep}} \rangle$） | 稀疏反向活性、跨挂起 CPS 最小化 + CALM 三级 RTT 合成、SSA 弦图 $O(\|V\|+\|E\|)$ LexBFS-PEO + George-Appel IRC 图着色（涵括线性扫描）、最大吞噬 ISel、关键路径列表调度、SLP 同构打包发现（`#026`、`#056`、`#058`、`#062–#064`、`#066`、`#078`） | 活性 $O(\|B\| \cdot \|V\|)$；LexBFS-PEO / IRC 轮次 $O(\|V\|+\|E\|)$；列表调度 $O(\|N\| \log \|N\|)$ |
| **K5** | **健全性、差分预言机与四层轮子边界**（$\text{Verify} \circ \text{Emit}$、$\text{Oracle}_3$、$\text{Prune}_{\text{eff}}$） | Wall-2 `GFC3-v1` + 12 微内核 + `VerdictMux`、Nelson-Oppen + 定次 $d$ AARA 二项式基 LP（`smtlib.rs`）、MARCO MUS / QuickXplain、6 层运行时栈与三路逐比特差分预言机（`ddmin`）、Wing-Gong 线性一致性 + Jepsen 混沌、四层轮子隔离（21/21 Zone C 按效应裁剪 crate）（`#027–#032`、`#033–#045`、`#081–#088`、`#091–#095`） | 线性 $O(\|P\|)$ Wall-2 TCB 核验；确定性 `op_count` / `fuel` 上界 |

[Clean Spec 可观测性契约](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md)要求推导选择经由 `GFTSPAN1` 与 `GFTDEC01` 保持可追溯。当前 `giftc inspect` 报告聚合计数，应将精确的源码到产物报告与聚合计数明确区分。

## 2. 内核 1 —— 单调格不动点引擎

### 2.1 代数规范

当数据流问题具备单调传递函数与恰当并运算时，适用如下格模型；具体求解器依其定义域选取有限预算或扩宽算子。

$$
x^{(0)} = \bot, \qquad
x^{(k+1)} = \begin{cases}
x^{(k)} \sqcup F(x^{(k)}) & \text{if } h(L) < \infty \text{ or } k < W_{\text{delay}}, \\
x^{(k)} \nabla F(x^{(k)}) & \text{if } h(L) = \infty \text{ and } k \ge W_{\text{delay}},
\end{cases}
\qquad
x^* = \operatorname{lfp}(F) \text{ satisfies } x^* = \bigsqcup F(x^*).
$$

在扩宽下抵达后不动点 $x^{\text{post}} \sqsupseteq F(x^{\text{post}})$ 之后，至多执行 $N_{\text{narrow}}$ 轮收窄迭代 $y^{(k+1)} = y^{(k)} \Delta F(y^{(k)})$，在不牺牲健全性（$x^* \sqsubseteq y^{(k)} \sqsubseteq x^{\text{post}}$）的前提下恢复分支守卫精度。

### 2.2 确定性与终止性不变量

1. **确定性工作表序**：引擎 MUST 使用稠密 `BlockId` / `NodeId` 位集支撑的优先工作表——前向遍按逆后序（RPO）、后向遍按后序（PO）排序；严禁哈希随机化工作表。
2. **燃料有界收敛**：无限高域（`ClosedInterval`）MUST 强制确定性扩宽阈值 $W_{\text{delay}}$ 与硬迭代上限 `max_iters`（绝不用挂钟计时器），预算耗尽时健全回退至 $\top$。
3. **零浮点算术**：全部数值区间与紧致八边形（`±x ± y <= c`）采用无损有符号 `i128` 算术（`[lo, hi]`，其中 $\bot = \emptyset$、$\top = [-\infty, +\infty]$），防止抽象解释期间发生 64 位边界回绕。

### 2.3 统一特质接口与域实例化

活体 `gift-ir::unified_kernel` 模块（`crates/gift-ir/src/unified_kernel.rs`）提供共享的 `MonotoneLattice` 契约（`Lattice` 特质 + `solve_monotone_fixed_point` + `ClosedInterval`）：

```rust
pub trait Lattice: Clone + Eq {
    fn bottom() -> Self;
    fn join(&self, other: &Self) -> Self;
    fn widen(&self, next: &Self, iter: usize) -> Self;
}
```

| 涵括的编译遍 | 格载体 $L$ | 并运算 $\sqcup$ | 扩宽算子 $\nabla$ | 传递函数与输出投影 |
| :--- | :--- | :--- | :--- | :--- |
| **Wegman-Zadeck SCCP**（`sccp_gvn_licm.rs`，涵括 `opt.rs`） | 平坦常量格 $\bot < c < \top$ × 可执行边位 | 常量一致则保留；冲突 $\to \top$ | 无（高度 $h = 2$） | 严格在可执行边上求值 `Phi`；折叠纯操作并裁剪不可达分支。 |
| **闭区间抽象解释与 LICM**（`sccp_gvn_licm.rs`） | `unified_kernel::ClosedInterval`（$\mathcal{I}_{128}$） | 凸包 $[\min(a_1,a_2), \max(b_1,b_2)]$ | 阈值扩宽至 $\{0, \pm 2^k - 1, \pm\infty\}$ | 在外提前证明循环不变表达式不触发陷阱（除数非零、索引在界内）。 |
| **`VerifiedRange` `i128` + 按需 CEGAR 紧致八边形**（`range_cert.rs`） | `ClosedInterval` $\to$ 证明失败时局部升级至 `OctagonZone`（`±x ± y <= c`） | 凸包 + 守卫交 $\sqcap$ + 局部 DBM 闭包 | 有界阈值扩宽 + 燃料受限 `DEFAULT_OCTAGON_FUEL` | 签发 SHA-256 绑定的 `RangeCertBundle`；在消除 `checked_*` 溢出陷阱前经 `lift_cegar_octagon_refinement` 局部恢复关系界。 |
| **`ReprSynth` 位宽收窄**（`repr_synth.rs`） | 最小包络机器位宽 $\{u8, i8, \dots, i128\}$ | 最小包络有符号/无符号整数 | 无（高度 $h = 8$） | 在保持精确 `i128` 语义的前提下将抽象 `Int` 意图类型收窄至最优寄存器/存储位宽。 |
| **逃逸 / 污点 / 能力 / 效应行 / NLL**（`alias_escape_sroa.rs`、`lattice.rs`、`row_effects.rs`、`nll.rs`） | $\text{Escape}(\text{None} < \text{Arg} < \text{Global})$、$\mathbb{B}^5$ `CapMask`、$\mathcal{P}_{\text{fin}}(\text{Eff})$、`LoanSet(u64)` | 格 $\max$、按位 `\|` / `&`、`BTreeSet::union` | 无（有限高） | 驱动 SROA 标量提升、`Secret<T>` 泄漏阻断、效应行消解与非词法借用冲突检查。 |

### 2.4 诚实可判定性边界

受 Rice 定理与 `QF_NIA` 不可判定性（希尔伯特第十问题）制约，任何有限时间扩宽或局部 CEGAR 算子均无法判定全部非线性算术边界。当 $\nabla$ 或 `OctagonZone` 燃料耗尽将非线性递推过近似为 $\top$ 时，内核 1 MUST 故障关闭：`ReprSynth` 保留最宽安全存储类型，`VerifiedRange` 保留带检查溢出守卫，绝不投机放行。

## 3. 内核 2 —— 同余闭包并查集引擎

### 3.1 代数规范

优化、类型推导、别名分析与二进制代码布局中的等价推理，均由有限稠密整数 ID 集合 $U = \{0, \dots, n-1\}$ 上的单一**同余封闭等价关系** $\equiv$ 统管：

1. **等价公理**：自反性（$a \equiv a$）、对称性（$a \equiv b \Rightarrow b \equiv a$）、传递性（$a \equiv b \land b \equiv c \Rightarrow a \equiv c$）。
2. **同余公理**：对任意 $k$ 元算子 $f$ 与参数 $\vec{a}, \vec{b}$，
   $$
   (\forall i \in [1, k],\; a_i \equiv b_i) \implies f(a_1, \dots, a_k) \equiv f(b_1, \dots, b_k).
   $$
3. **确定性规范化律**：路径压缩 `find(x)` 与按最小 ID 合并 MUST 严格按 `min(Id)` 打破平局（绝不依赖内存地址或哈希序），确保所有构建宿主产出完全一致的规范等价类代表元。

### 3.2 统一引擎与涵括的编译遍

共享的 `gift-ir::unified_kernel::UnionFind` 取代了六大核心领域中各自独立的并查集实现：

| 涵括的编译遍 | 论域 $U$ | 等价合并规则 | 同余 / 代价载荷 |
| :--- | :--- | :--- | :--- |
| **E-Graph 等价饱和**（`egraph.rs`） | 纯 `UpqNode` e-node 上的 `EClassId(u32)` | 燃料有界代数重写规则（$x + 0 \equiv x$、$x \cdot 2 \equiv x \ll 1$、结合律/交换律） | 哈希共享表（`BTreeMap<ENode, EClassId>`）+ 恢复同余的工作表 `rebuild()` + 确定性 `CostModel` 提取。 |
| **支配树作用域 GVN**（`sccp_gvn_licm.rs`） | 纯 SSA `NodeId(u32)` | 支配树前序遍历中的规范 `(Opcode, canon(args...))` 查找 | 同余闭包的零重写特化：以 $O(\|N\| \log \|N\|)$ 合并支配路径上的相同纯计算。 |
| **EUF 同余闭包**（`congruence_euf_arith.rs`、`smtlib.rs`） | SMT `TermId(u32)` | 断言等式 $t_1 = t_2$ + Nelson-Oppen 接口等式 | 签名表 + 父使用链 + 不等式冲突检查（$t_1 \neq t_2 \land \text{find}(t_1) = \text{find}(t_2) \Rightarrow \text{UNSAT}$）+ 面向 `GFC3-v1` 的证明森林解释。 |
| **Steensgaard 指向别名**（`alias_escape_sroa.rs`） | 抽象内存位置 `LocId(u32)` | 指针赋值/解引用合一（`*p = q` 合并 $\text{pts}(p)$ 与 $q$） | 近似线性 $O(N \cdot \alpha(N))$ 流不敏感指向图，按 `min(NodeId)` 打破平局，为 SROA 与内存依赖边提供输入。 |
| **零证明税主类型推导与 HM 合一**（`jpi5.rs`） | 类型变量 `TyVar(u32)` | 带出现检查的结构合一 + `{0, 1, ω}` 重数 + 精化/AARA 耦合 | `infer_zero_tax_principal` 结合 `unified_kernel::UnionFind` 产出统一 HM 类型、`Multiplicity`、紧致八边形/液态精化与 AARA 代价约束的 `PrincipalJudgment`。 |
| **Pettis-Hansen 链合并与 PGO/BOLT C3 调用链聚类**（`liveness_layout.rs`、`pgo_bolt_layout.rs`） | 基本块链 / 调用图函数簇 | 按边权降序贪心合并（`BTreeMap` 有序） | 在遵守页/大小上限的前提下，将热点直落基本块（Pettis-Hansen）与热点调用-被调函数（C3）合并为连续 I-cache 链。 |

### 3.3 为何 E-Graph + GVN 涵括临时窥孔遍

在 `crates/gift-ir/src/opt.rs`（原 `1,396` SLOC，现压缩至 `344` LOC）中，代数恒等式（`x + 0`、`x * 1`、`x ^ x`、双重取反）最初以顺序、阶段序敏感的 AST/IR 重写实现。在内核 2 架构下，纯代数恒等式归入燃料有界 E-Graph（`egraph.rs`）与 `sccp_gvn_licm.rs`，而 `opt.rs` 作为薄兼容门面保留，并经由显式 `fuel`、`node_limit` 与 `iter_limit` 计数器保证确定性终止。

## 4. 内核 3 —— 支配树结构主干

### 4.1 代数规范

SSA 构建、全局代码移动、循环优化与结构化源码恢复中的控制流结构，完全由控制流图 $G = (B, E, b_{\text{entry}}, b_{\text{exit}})$ 上的**支配格** $(B, \text{dom})$ 及其对偶**后支配格** $(B, \text{pdom})$ 决定：

- **直接支配者（`idom`）**：距 $b$ 最近的唯一严格支配节点，构成以欧拉序 / DFS 时间戳 $(\text{tin}[b], \text{tout}[b])$ 标注的有根树 $T_{\text{dom}}$，支持 $O(1)$ 支配查询：
  $$
  a \;\text{dom}\; b \iff \text{tin}[a] \le \text{tin}[b] \le \text{tout}[b].
  $$
- **支配边界（`DF`）**：$\text{DF}(b) = \{ y \in B \mid (\exists p \in \text{pred}(y),\; b \;\text{dom}\; p) \land \neg(b \;\text{sdom}\; y) \}$。
- **最近公共支配祖先（`dom_lca`）**：某值全部使用点的最深公共支配节点，界定合法的最晚放置位置。
- **自然循环嵌套（`LoopTree`）**：每条满足 $h \;\text{dom}\; u$ 的回边 $(u \to h)$ 唯一定义循环头为 $h$、嵌套深度为 $\text{depth}(b)$ 的自然循环 $L(h, u) = \{b \mid b \text{ 不经 } h \text{ 可达 } u\} \cup \{h\}$。

### 4.2 统一结构主干与涵括的编译遍

单一缓存 `DomTree` 主干与共享的 `unified_kernel::node_operand_ids` 为全部五类结构消费者供数：

| 涵括的编译遍 | 消费的 `DomSpine` 原语 | 健全性不变量 |
| :--- | :--- | :--- |
| **`Hybrid-SemiNCA-BLT`**（`dom.rs`） | 计算 `idom`、`dom_children`、`(tin, tout)`、`rpo` | 在 $\|B\| = 4096$ 处确定性切换 Georgiadis Semi-NCA（低常数快路径）与平衡 Lengauer-Tarjan（针对对抗性 CFG 提供 $O((V+E)\alpha(E,V))$ 最坏情况保障）。 |
| **Cytron 最小 SSA 与并行拷贝出 SSA**（`cytron_ssa.rs`） | 迭代 `DF(b)` + `dom_children` 前序重命名 | 放置最小 `Phi` 节点；出 SSA 以单个暂存寄存器打破并行拷贝交换环，消除丢拷贝与交换冒险。 |
| **Cliff Click Sea-of-Nodes GCM**（`sea_of_nodes_gcm.rs`） | `idom`、`dom_lca`、`loop_depth`、`node_operand_ids` | Schedule-Early 将纯节点置于最高合法支配块；Schedule-Late 置于全部使用点的 `dom_lca`；沿支配链选择 `loop_depth` 最小的基本块。固定节点（陷阱、副作用、`Phi`、终结指令）永不上浮；后检验证明每个定义支配其全部使用。 |
| **自然循环 / LICM / SCEV / LSR / 有界展开 / TCO**（`loop_opt.rs`） | `LoopTree`、回边、前导头、Wu-Larus 边权、`node_operand_ids` | 将纯无陷阱不变量外提至前导头；经带检查强度削减化简仿射归纳递推（`{base, +, step}`）；按 L1i 字节预算限制展开；仅在线性清理义务为空时降级自尾调用。 |
| **Hammock / 自然循环 CFG 到 AST 结构化器**（`structurizer.rs`） | `idom` + 对偶 `ipdom` + `LoopTree`、`node_operand_ids` | 直接从 GPQ-SSA 恢复结构化 `if`/`else`、`while`/`loop`、`break`/`continue` AST 以服务惯用 Rust-0 发射与 SPIR-V 结构化合并头；对不可规约 CFG 确定性回退至已验证状态机循环。 |

## 5. 内核 4 —— 冲突与依赖 DAG 引擎

### 5.1 代数规范

后端降级、寄存器分配、指令选择、调度与 SIMD 打包均可归约为 SSA 值与机器指令上的两类对偶图视图：

1. **稀疏活性与冲突图 $G_{\text{int}} = (V, E_{\text{int}}, E_{\text{move}})$：**
   - 精确后向 CFG 活性在稠密 `NodeId` 索引上通过位集不动点计算 $\text{LiveIn}(b)$ 与 $\text{LiveOut}(b)$。
   - 两个虚拟寄存器 $u \neq v$ 冲突（$(u, v) \in E_{\text{int}}$）当且仅当 $u$ 在 $v$ 的定义点处活跃（反之亦然），同时排除生命期无其他重叠的传送相关对 $(u, v) \in E_{\text{move}}$。
2. **指令依赖 DAG $D_{\text{dep}} = (I, E_{\text{data}} \cup E_{\text{mem}} \cup E_{\text{ctrl}})$：**
   - 按基本块/轨迹编码真数据依赖、经 Steensgaard 过滤的内存序边以及效应/陷阱控制屏障的有向无环图。

### 5.2 涵括线性扫描：SSA 弦图 LexBFS-PEO + George-Appel IRC

收束前，`gift-codegen` 曾并行维护两套完整寄存器分配器（`924` LOC 的 `regalloc.rs` 与 `1,430` LOC 的 `ssa_graph_color.rs`）。对于 SSA 形态 IR，合并前的冲突图天然是**弦图**，允许经由字典序广度优先搜索完美消除序（`lex_bfs_peo`、`is_perfect_elimination_order`、`color_chordal_ssa_peo`）在 $O(|V| + |E|)$ 时间内完成精确着色，并由 George-Appel 迭代寄存器合并（`allocate_registers_irc`、`verify_irc_coloring`）提供传送/Phi 合并与通用 CFG 回退。

**`crates/gift-codegen/src/ssa_graph_color.rs`** 提供活体 $O(|V| + |E|)$ LexBFS-PEO 精确着色引擎与 George-Appel IRC，而 **`crates/gift-codegen/src/regalloc.rs`** 则作为 `249` LOC 的薄兼容门面委托至统一着色主干。

### 5.3 统一引擎与涵括的编译遍

| 涵括的编译遍 | 图视图 | 确定性算法与健全性守卫 |
| :--- | :--- | :--- |
| **稀疏反向活性与末次使用 `.clone() -> move`**（`liveness_layout.rs`） | $G_{\text{live}}$（`node_operand_ids`） | 识别精确末次使用点将 `.clone()` 降级为 move；排除跨循环回边活跃的值。 |
| **跨挂起 CPS 最小化与 CALM 三级 RTT**（`persisted_cps_emit.rs`、`persisted_cps.rs`） | 限定于 `EffPerform` / `EpochBarrier` 的 $G_{\text{live}}$ | 将序列化 `GFCPS1` 检查点状态最小化为跨挂起活跃变量（公理 A2）；`synthesize_calm_rtt_tier` 将分布式操作分类为 `0 RTT` 单调、`0 RTT` Escrow 有界或 `>= 1 RTT` 协调屏障。 |
| **SSA 弦图 $O(\|V\|+\|E\|)$ LexBFS-PEO 与 George-Appel IRC**（`ssa_graph_color.rs`，`regalloc.rs` 委托） | $G_{\text{int}} = (V, E_{\text{int}}, E_{\text{move}})$ | 精确 $O(\|V\|+\|E\|)$ LexBFS-PEO 弦图着色 + Simplify / Coalesce（Briggs & George）/ Freeze / Potential-Spill / Select IRC；按 `NodeId` 确定性打破平局；机械化 `verify_irc_coloring` 后验检查。 |
| **最大吞噬指令选择（Maximal-Munch ISel）**（`isel_sched.rs`） | $D_{\text{dep}}$（`node_operand_ids`） | 自底向上最长瓦片匹配，融合 x86-64 缩放索引 `LEA` 与 AArch64 `MADD`/`MSUB`，同时保持带检查溢出陷阱语义（`R-01..R-03`）。 |
| **关键路径延迟列表调度**（`isel_sched.rs`） | $D_{\text{dep}}$（基本块 DAG） | 就绪队列按至汇点最长延迟路径排序并按 `NodeId` 打破平局；严格遵守内存与陷阱屏障边。 |
| **SLP 同构打包发现与原生 SIMD 桥**（`polyhedral_vec.rs`、`simd_native.rs`） | $D_{\text{dep}}$ + `i128` GCD/Banerjee 依赖测试 | 仅当 `SlpCostDelta > 0` 时将同构独立标量链分组为 `128b`/`256b` `SlpPack`，直接降级至 AVX2 VEX 与 AArch64 NEON。 |

## 6. 内核 5 —— 健全性、差分预言机、6 层运行时与四层轮子边界

该视图将待核验算法、其生产者以及跨三二进制拆分（`giftc`、`gift-verifier`、`gift-ops`）的独立或对比证据彼此关联，各边界严格分离。

- **独立核验器（`gift-verifier`，Wall-2）**：[信任边界](../../../../../TRUST_BOUNDARY.md)统管核验模式、回执、依赖与范围；当前 SLOC 统计见[工作区快照](../generated/SYSTEM_SNAPSHOT.md#workspace-topology)。
- **编译器侧推理（`giftc`，Wall-1）**：[范围分析与求解器库](../../../../../crates/gift-verify)运行于 Wall-1 内；[Rust-0 证据边界](RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary)记录消费推导区间的具体路径。
- **6 层运行时栈与差分检查（`gift-runtime`）**：[安全参考](../../../../reference/SECURITY_AND_THREAT_MODEL.md)统管 L0–L5 无环运行时栈。[当前 CLI](../../../../reference/CLI_REFERENCE.md#giftc-commands) 通过 `--verify-diff` 比对两路 VM 执行；原生一致性与生产集成证据追踪于[开放缺口台账](../../../../../OPEN_GAPS.md)。

### 6.2 四层反重复造轮子（Anti-NIH）隔离边界（`21/21` 按效应裁剪目录）

详见[四层轮子隔离与 Zone C 目录](COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md)；工作区构建配置与特性选择见[工具链参考](../../../../reference/TOOLCHAIN.md)。

## 7. 通过五核视图阅读算法目录

请在[算法目录](../../../../architecture/COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md)中保持条目编号。各视图标签允许交叠，因其回答不同维度的问题：例如范围分析（`#030`）既使用格迭代又承载证据，值编号（`#052`）结合传播与等价类合并。这些关系用于指导架构阅读；针对具体条目的任何声明仍须各自具备源码与可执行证据。

## 8. 代数统一期间的宪章不可妥协项

算法收束 MUST NEVER 削弱 [`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) 中的任何宪章保证（实时 SLOC 指标与安全不变量见 [`SYSTEM_SNAPSHOT.md`](../generated/SYSTEM_SNAPSHOT.md#workspace-topology)）：

1. **Wall-2 TCB 气隙不可触碰**：`gift-tcb-core`、`12` 个 `tcb/gift-mk-*` 微内核与 `tcb/gift-verdict-mux` MUST 严格维持零外部依赖、`#![no_std]`、`#![forbid(unsafe_code)]`、`src/` 中 `0` 行内 `#[cfg(test)]`，且 MUST NEVER 依赖内核 1–4 或与 Wall-1 共享可变优化器代码。
2. **依赖边界**：严格零外部依赖适用于 Wall-2；Wall-1 特性与可选弹出的 Tier 3 依赖各有独立归属。[工具链](../../../../reference/TOOLCHAIN.md) · [Zone C](COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md)
3. **行为证据**：运行[工程门禁](../../../../../scripts/README.md)与适用的[Rust-0 实检](RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary)。涉及目标执行的声明除 VM 差分证据外还须提供真实目标运行证据。
4. **可观测性对称性零回归**：将编译遍收束至内核 1–4 时，MUST 为每一项范围证明、位宽合成、寄存器溢出及效应行轮子裁剪决策保留 `GFTSPAN1` / `GFTDEC01` 溯源与 `giftc inspect` 可见性。
