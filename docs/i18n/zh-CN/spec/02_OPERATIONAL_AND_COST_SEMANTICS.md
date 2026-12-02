> **语言**: [English](../../../../spec/02_OPERATIONAL_AND_COST_SEMANTICS.md) | **简体中文**
> *注：本文为英文规范性原件的非规范性简体中文参考译本；如有语义歧义，一律以英文规范性原件为准。*

# Gift Core v1.0 —— 操作语义、成本语义与复用双模拟语义

> **语言 / Language**：中文（简体）| [English (Normative)](../../../../spec/02_OPERATIONAL_AND_COST_SEMANTICS.md)
> **说明**：本中文文档为**非规范性中文参考译本**，一切规范性定义以[英文原件](../../../../spec/02_OPERATIONAL_AND_COST_SEMANTICS.md)为准。

| 字段 | 值 |
| :--- | :--- |
| **文档编号** | `GIFT-SPEC-02-OPERATIONAL-COST` |
| **版本** | `Gift Core v1.0` |
| **状态** | `Normative` |
| **规范用语** | 本文档中的 `MUST`、`MUST NOT`、`REQUIRED`、`SHALL`、`SHALL NOT`、`SHOULD`、`SHOULD NOT` 与 `MAY` 均按 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 与 [RFC 8174](https://datatracker.ietf.org/doc/html/rfc8174) 解释。 |

## 1. 范围与语义分离原则

本规范在四个互斥且完备（MECE）的层次上定义 **Gift Core v1.0** 的动态语义：
1. **小步与大步操作语义**：覆盖 CBPV 计算、Perceus 托管堆、确定性算术陷阱、作用域效应处理器，以及带有头钉扎 `SuppressedCleanupRing<4>` 的正交 `Outcome4` / `UnwindTier` 退出展开。
2. **成本步进语义**：融合 **Calf**（Cost-Aware Logical Framework；Niu et al., POPL 2022）与 **AARA / RAML**（Automatic Amortized Resource Analysis；Hoffmann, Aehlig & Hofmann, TOPLAS 2012），严格区分协作式 `Cancel` 预算与硬 `Halt` 预算违例。
3. **Perceus 原地函数式（FBIP）复用成本双模拟**（Reinking et al., PLDI 2021）：显式分离**值（观测）等价性**与**成本等价性**，使静默退化为 $O(N)$ 写时复制（`CowFallback`）的变换在形式上无法被证明为保成本变换。
4. **动态执行边界**：覆盖恢复组合子（`R1..R8`）、结构化并发育儿室（nursery）聚合、CALM 三层执行以及 `PersistedCPS`（`GSP2`）纪元迁移。

## 2. 运行时配置与成本幺半群

### 2.1 成本幺半群 $(\mathbb{C}, \mathbf{0}, \oplus, \le_{\mathbb{C}})$

每一步执行都会累积一个多维确定性成本向量 $\kappa \in \mathbb{C} = \mathbb{N}^5$：

$$\kappa = (\kappa_{\text{steps}},\; \kappa_{\text{alloc}},\; \kappa_{\text{cow}},\; \kappa_{\text{stack}},\; \kappa_{\text{io}})$$

- $\kappa_{\text{steps}}$：抽象求值步数（确定性 `Op-Count`）。
- $\kappa_{\text{alloc}}$：新分配的堆字节总数。
- $\kappa_{\text{cow}}$：通过 `CowFallback` 复制的字节数（在 `never: CowClone` / $Z_A$ 下 MUST 恒为 $0$）。
- $\kappa_{\text{stack}}$：栈帧峰值高水位字节数（通过 $\max$ 更新，其余所有分量均通过 $+$ 累加）。
- $\kappa_{\text{io}}$：外部 `port` 效应调用次数。

逐分量偏序 $\kappa_1 \le_{\mathbb{C}} \kappa_2$ 成立当且仅当 $\kappa_1$ 的每个分量均 $\le$ $\kappa_2$ 的对应分量。

### 2.2 运行时堆与配置

运行时堆 $\sigma : \mathrm{Loc} \rightharpoonup \mathrm{Obj}$ 将堆地址 $\ell$ 映射为带头部标签的对象：

$$\mathrm{Obj} ::= \langle r \in \mathbb{Z},\; f \in [0, 2^{16}-1],\; \mathrm{tag},\; \vec{v} \rangle$$

其中 $r$ 为三态单调 Perceus `rc_word`，$f$ 为 `scoped_freeze_cnt`（在 `03_MEMORY_CONCURRENCY_AND_ABI_MODEL.md` 中形式化为标记迁移系统 LTS）。一个**配置（configuration）**为三元组 $\langle M, \sigma, \kappa \rangle$，其中 $M$ 为计算，$\sigma$ 为堆，$\kappa \in \mathbb{C}$ 为累计成本。

**求值上下文** $E$ 强制执行严格的从左到右确定性按值调用（call-by-value）子计算求值：

```bnf
E ::= [] | let x = E in M | E V | handle E with H | within B_res { E }
```

## 3. 小步操作语义（$\langle M, \sigma, \kappa \rangle \xrightarrow{\alpha} \langle M', \sigma', \kappa' \rangle$）

每一步小步迁移都会发出一个可观测轨迹标签 $\alpha \in \{\tau,\; \mathrm{eff}(\ell, V, V'),\; \mathrm{fault}(c),\; \mathrm{ct}(pc, \mathrm{op})\}$。

### 3.1 核心 CBPV 归约

$$\frac{}{\langle \mathrm{let}\;x = \mathrm{return}\;V\;\mathrm{in}\;M,\; \sigma,\; \kappa \rangle \xrightarrow{\tau} \langle M[V/x],\; \sigma,\; \kappa \oplus \mathbf{c}_{\text{let}} \rangle} \;\textsc{(S-LetVal)}$$

$$\frac{}{\langle \mathrm{force}(\mathrm{thunk}(M)),\; \sigma,\; \kappa \rangle \xrightarrow{\tau} \langle M,\; \sigma,\; \kappa \oplus \mathbf{c}_{\text{force}} \rangle} \;\textsc{(S-Force)}$$

$$\frac{}{\langle (\lambda(x :_q A).\,M)\;V,\; \sigma,\; \kappa \rangle \xrightarrow{\tau} \langle M[V/x],\; \sigma,\; \kappa \oplus \mathbf{c}_{\text{app}} \rangle} \;\textsc{(S-Beta)}$$

$$\frac{}{\langle \mathrm{let}\;\mathrm{box}_q(x) = \mathrm{box}_q(V)\;\mathrm{in}\;M,\; \sigma,\; \kappa \rangle \xrightarrow{\tau} \langle M[V/x],\; \sigma,\; \kappa \oplus \mathbf{c}_{\text{unbox}} \rangle} \;\textsc{(S-Unbox)}$$

$$\frac{\langle M, \sigma, \kappa \rangle \xrightarrow{\alpha} \langle M', \sigma', \kappa' \rangle}{\langle E[M], \sigma, \kappa \rangle \xrightarrow{\alpha} \langle E[M'], \sigma', \kappa' \rangle} \;\textsc{(S-Ctx)}$$

### 3.2 确定性算术、`Outcome4` 与 `UnwindTier` 以及 `SuppressedCleanupRing<4>`

设 $\mathrm{op} \in \{+, -, \times, /, \%, \ll, \gg\}$ 作用于定宽整数类型 $I_w$ 或 $U_w$。所有溢出、除零、有符号最小值除法、移位越界与边界违例 MUST 确定性地步进至 $\mathrm{HALT}(c)$，并携带冻结的 `ArithFault` 码 $c \in \{\mathtt{0x0010}..\mathtt{0x0015}\}$：

$$\frac{\mathrm{eval}_w(\mathrm{op}, v_1, v_2) = \mathrm{Ok}(v)}{\langle v_1 \;\mathrm{op}_w\; v_2,\; \sigma,\; \kappa \rangle \xrightarrow{\tau} \langle \mathrm{return}\;v,\; \sigma,\; \kappa \oplus \mathbf{c}_{\text{alu}} \rangle} \;\textsc{(S-ArithOk)}$$

$$\frac{\mathrm{eval}_w(\mathrm{op}, v_1, v_2) = \mathrm{Err}(c) \qquad c \in \{\mathtt{0x0010}..\mathtt{0x0015}\}}{\langle v_1 \;\mathrm{op}_w\; v_2,\; \sigma,\; \kappa \rangle \xrightarrow{\mathrm{fault}(c)} \langle \mathrm{HALT}(c),\; \sigma,\; \kappa \oplus \mathbf{c}_{\text{alu}} \rangle} \;\textsc{(S-ArithFault)}$$

动态退出与静态展开机制占据严格正交的两条轴：
- **动态退出半格（`Outcome4`）**：0 索引 $\mathrm{Ok}(0) \sqsubset \mathrm{Fail}(1) \sqsubset \mathrm{Cancel}(2) \sqsubset \mathrm{Halt}(3)$。`Halt` 原因包括 `ArithFault`（`0x0010..0x0015`）、`HardBudgetViolation` 与 `AmbiguousHalt`（用于超时的不透明非幂等外部调用）。
- **静态展开层级（`UnwindTier`，2-bit 帧元数据）**：
  - `Strict (00, NoUnwind)`：不允许动态展开；线性义务 MUST 正常消费（`E-MEM-LINEAR-EARLY-EXIT`）。
  - `Iso (01, TypedErr)`：仅在 `Fail` 路径执行 LIFO 清理。
  - `Adj (10, BoundedAbort)`：在 `Fail` 与 `Cancel` 路径执行 LIFO 清理，包括将 `BufLease` 移交至 `OrphanDmaTable`（若在 `Adj` 之外提交则报 `E-MEM-DMA-TIER-VIOLATION`）。
  - `HostPanic (11, Panic Firewall)`：Zone C FFI/宿主 panic 隔离防火墙，将外部 panic 折叠为 `Outcome4::Halt`。

在非 `Ok` LIFO 展开（`S-OutcomeAbort`）期间，次级非 `Ok` 清理失败记录于固定大小的**头钉扎 `SuppressedCleanupRing<4>`** 中：
1. 前 4 个被抑制的清理条目（`slots[0..4]`）按最老优先顺序永久钉扎；第 $i \ge 4$ 个条目 MUST NOT 覆盖 `slots[0..4]`，而是饱和递增 `overflow_count: u32`。
2. 每个被抑制条目均更新 `highest_suppressed = max_tag(highest_suppressed, entry.tag)`。
3. 有效展开结果跨所有严重度层级单调升级（$\omega_{\text{eff}} = \max_{\sqsubseteq}(\omega, \omega_{\text{clean}})$），因此 `Fail` 清理期间触发的 `Cancel` 或 `Halt` 会升级退出结果，而 `unwind_on_exit` MUST 拒绝将 `Ok` 作为输入触发器。

$$\frac{\omega \in \{\mathrm{FAIL}(c), \mathrm{CANCEL}(c), \mathrm{HALT}(c)\} \qquad E \neq [] \qquad \text{LIFO cleanup } (\sigma, \rho) \Downarrow_{\text{clean}} (\sigma', \rho', \omega_{\text{clean}})}{\langle E[\omega],\; \sigma,\; \kappa \rangle \xrightarrow{\tau} \langle \max_{\sqsubseteq}(\omega, \omega_{\text{clean}}),\; \sigma',\; \kappa \oplus \mathbf{c}_{\text{unwind}} \rangle} \;\textsc{(S-OutcomeAbort)}$$

### 3.3 代数效应处理、育儿室汇合（Nursery Join）与 `CausalFrame` 确定性步进

$$\frac{}{\langle \mathrm{handle}\;(\mathrm{return}\;V)\;\mathrm{with}\;H,\; \sigma,\; \kappa \rangle \xrightarrow{\tau} \langle H_{\text{ret}}(V),\; \sigma,\; \kappa \oplus \mathbf{c}_{\text{ret}} \rangle} \;\textsc{(S-HandleRet)}$$

$$\frac{\ell \notin \mathrm{handled}(E) \qquad H(\ell) = \lambda(x, k).\,M_h}{\langle \mathrm{handle}\;E[\mathrm{perform}\;\ell(V)]\;\mathrm{with}\;H,\; \sigma,\; \kappa \rangle \xrightarrow{\mathrm{eff}(\ell, V, \cdot)} \langle M_h[V/x,\; (\lambda y.\,\mathrm{handle}\;E[\mathrm{return}\;y]\;\mathrm{with}\;H)/k],\; \sigma,\; \kappa \oplus \mathbf{c}_{\text{hdl}} \rangle} \;\textsc{(S-HandleOp)}$$

处理器恢复重数（`AbortOnly`、`TailResumptive`、`OneShot`、`MultiShot`）与非重入性（`E-EFF-NON-REENTRANT`）在降级前静态强制校验：`TailResumptive` 执行时不分配 CPS 续体帧，`MultiShot` 禁止跨越活跃线性值（`E-EFF-LINEAR-MULTISHOT`），处理器消解严格限定在其词法 `handle` 区域内。

在结构化并发运行时边界上，每个 Zone B/C 任务均作为可序列化 `CausalFrame` 上的纯确定性迁移执行：

$$\mathrm{step} : (\mathrm{CausalFrame},\; \mathrm{Event}) \longrightarrow (\mathrm{CausalFrame}',\; [\mathrm{EffectCmd}],\; \mathrm{Outcome4})$$

给定相同的初始 `GSP2` 快照状态与相同的 `GFTREC01` 事件序列，所有受支持架构上的任何合规实现 MUST 产出逐比特一致的 `CausalFrame'` 与 32 字节 `causal_hash_blake3`。

**育儿室聚合与取消保留**：
1. **内生取消与外生取消等级**：在 `FailFast` / `CollectAll` / `RaceFirstOk` 下，育儿室结果归并采用全序 `Halt (4) > ExogenousCancel (3) > Fail (2) > DerivedSiblingCancel (1) > Ok (0)`。仅由对等任务 `Fail` 派生的兄弟任务取消（`SiblingFailed`）MUST 记录于 `SuppressedCleanupRing<4>`，且 MUST NOT 覆盖主 `Fail`。
2. **`Halt` 对步数上限的支配地位**：若任务在燃料或截止时间耗尽的同一步内以 `Outcome4::Halt` 结束，MUST 保留 `Halt` 而不得降级为 `Cancel`。
3. **协作式 `NoCancelRegion`**：当 `no_cancel_depth > 0` 时推迟待处理取消；一旦 `no_cancel_depth == 0`，任务在强制终止前将收到一次携带 `cancel_requested = true` 的协作式清理轮询。

### 3.4 堆分配、Perceus `DropReuse` 与 `CowFallback`

$$\frac{\ell \notin \mathrm{dom}(\sigma) \qquad s = \mathrm{sizeof}(c(\vec{v})) \qquad \sigma' = \sigma[\ell \mapsto \langle 1, 0, c, \vec{v} \rangle]}{\langle \mathrm{alloc}\;c(\vec{v}),\; \sigma,\; \kappa \rangle \xrightarrow{\tau} \langle \mathrm{return}\;\ell,\; \sigma',\; \kappa \oplus (1, s, 0, 0, 0) \rangle} \;\textsc{(S-Alloc)}$$

$$\frac{\sigma(\ell) = \langle 1, 0, c_{\text{old}}, \vec{v}_{\text{old}} \rangle \qquad \mathrm{sizeof}(c_{\text{old}}) = \mathrm{sizeof}(c_{\text{new}}) \qquad \sigma' = \sigma[\ell \mapsto \langle 1, 0, c_{\text{new}}, \vec{v}_{\text{new}} \rangle]}{\langle \mathrm{reuse}(\ell, c_{\text{new}}(\vec{v}_{\text{new}})),\; \sigma,\; \kappa \rangle \xrightarrow{\tau} \langle \mathrm{return}\;\ell,\; \sigma',\; \kappa \oplus (1, \mathbf{0}, \mathbf{0}, 0, 0) \rangle} \;\textsc{(S-ReuseHit)}$$

$$\frac{\sigma(\ell) = \langle r, f, c_{\text{old}}, \vec{v}_{\text{old}} \rangle \qquad (r \neq 1 \lor f > 0) \qquad \ell' \notin \mathrm{dom}(\sigma) \qquad s = \mathrm{sizeof}(c_{\text{new}}) \qquad \sigma' = \mathrm{dec}(\sigma, \ell)[\ell' \mapsto \langle 1, 0, c_{\text{new}}, \vec{v}_{\text{new}} \rangle]}{\langle \mathrm{reuse}(\ell, c_{\text{new}}(\vec{v}_{\text{new}})),\; \sigma,\; \kappa \rangle \xrightarrow{\tau} \langle \mathrm{return}\;\ell',\; \sigma',\; \kappa \oplus (1, s, s, 0, 0) \rangle} \;\textsc{(S-CowFallback)}$$

注意 `S-ReuseHit`（$\Delta\kappa_{\text{alloc}} = 0, \Delta\kappa_{\text{cow}} = 0$）与 `S-CowFallback`（$\Delta\kappa_{\text{alloc}} = s, \Delta\kappa_{\text{cow}} = s$）之间的精确成本分歧。在 `never: CowClone`（$Z_A$ 下强制）约束下，编译器 MUST 在每个复用点静态证明 $r = 1 \land f = 0$，使 `S-CowFallback` 静态不可达。

## 4. 大步成本步进语义（Calf + AARA / RAML）

### 4.1 大步求值判断与 MECE 预算划分

大步成本插桩判断 $\langle M, \sigma \rangle \Downarrow^{\kappa}_{\vec{\alpha}} \langle R, \sigma' \rangle$ 将计算 $M$ 与初始堆 $\sigma$ 关联至终态结果 $R \in \{\mathrm{return}\;V,\; \mathrm{FAIL}(c),\; \mathrm{CANCEL}(c),\; \mathrm{HALT}(c)\}$、终态堆 $\sigma'$、轨迹 $\vec{\alpha}$ 以及精确总成本 $\kappa \in \mathbb{C}$：

$$\frac{}{\langle \mathrm{return}\;V, \sigma \rangle \Downarrow^{\mathbf{0}}_{\epsilon} \langle \mathrm{return}\;V, \sigma \rangle} \;\textsc{(B-Ret)}$$

$$\frac{\langle M_1, \sigma \rangle \Downarrow^{\kappa_1}_{\vec{\alpha}_1} \langle \mathrm{return}\;V, \sigma_1 \rangle \qquad \langle M_2[V/x], \sigma_1 \rangle \Downarrow^{\kappa_2}_{\vec{\alpha}_2} \langle R, \sigma_2 \rangle}{\langle \mathrm{let}\;x = M_1\;\mathrm{in}\;M_2, \sigma \rangle \Downarrow^{\kappa_1 \oplus \kappa_2 \oplus \mathbf{c}_{\text{let}}}_{\vec{\alpha}_1 \cdot \vec{\alpha}_2} \langle R, \sigma_2 \rangle} \;\textsc{(B-Let)}$$

$$\frac{\langle M, \sigma \rangle \Downarrow^{\kappa}_{\vec{\alpha}} \langle R, \sigma' \rangle \qquad \kappa \le_{\mathbb{C}} B_{\text{res}}}{\langle \mathrm{within}\;B_{\text{res}}\;\{M\}, \sigma \rangle \Downarrow^{\kappa}_{\vec{\alpha}} \langle R, \sigma' \rangle} \;\textsc{(B-WithinOk)}$$

预算耗尽按执行模式严格划分，使协作超时与硬安全陷阱永不碰撞：

$$\frac{\langle M, \sigma \rangle \Downarrow^{\kappa}_{\vec{\alpha}} \langle R, \sigma' \rangle \qquad \kappa \not\le_{\mathbb{C}} B_{\text{res}} \qquad \mathrm{mode}(B_{\text{res}}) = \mathrm{Cooperative}}{\langle \mathrm{within}\;B_{\text{res}}\;\{M\}, \sigma \rangle \Downarrow^{B_{\text{res}}}_{\vec{\alpha}} \langle \mathrm{CANCEL}(\mathtt{BUDGET}), \sigma' \rangle} \;\textsc{(B-WithinCancel)}$$

$$\frac{\langle M, \sigma \rangle \Downarrow^{\kappa}_{\vec{\alpha}} \langle R, \sigma' \rangle \qquad \kappa \not\le_{\mathbb{C}} B_{\text{res}} \qquad \mathrm{mode}(B_{\text{res}}) = \mathrm{Hard}}{\langle \mathrm{within}\;B_{\text{res}}\;\{M\}, \sigma \rangle \Downarrow^{B_{\text{res}}}_{\vec{\alpha} \cdot \mathrm{fault}(\mathtt{BUDGET})} \langle \mathrm{HALT}(\mathtt{HardBudgetViolation}), \sigma' \rangle} \;\textsc{(B-WithinHalt)}$$

- **协作式 `within`（`B-WithinCancel`）**：Zone B 软截止时间、任务燃料配额与 `Timeout` 组合子（仅限单调时钟；使用墙钟报 `E-TIME-WALL-IN-DEADLINE`）以 `Outcome4::Cancel` 终止，允许 `Adj` 清理。
- **硬 `within`（`B-WithinHalt`）**：Zone A 静态有界内核、栈上限（`E-MEM-STACK-BOUND` / `E-MEM-STACK-OVERFLOW`）与硬 VM 沙盒上限以 `Outcome4::Halt(HardBudgetViolation)` 终止。

**命题 4.1（小步/大步等价性）**：*对任意可终止计算 $M$，$\langle M, \sigma \rangle \Downarrow^{\kappa}_{\vec{\alpha}} \langle R, \sigma' \rangle$ 当且仅当 $\langle M, \sigma, \mathbf{0} \rangle \xrightarrow{\vec{\alpha}}^{\ast} \langle R, \sigma', \kappa \rangle$。*

### 4.2 Calf 成本单子（`Step_c`）与相位分离

遵循 **Calf**（Niu, Sterling, Grodin & Harper, POPL 2022），每个含成本计算均表示在携带显式成本刻度 $c \in \mathbb{C}$ 的分级写入单子 $\mathsf{Step}_c(M)$ 中：

- **外延（值）相位**（$\bigcirc$）：擦除所有 `Step_c` 刻度以验证功能正确性（值的外延等价性）。
- **内涵（成本）相位**（$\bullet$）：原样保留所有 `Step_c` 刻度以验证上界与保成本优化。

实现 MUST NOT 在成本验证之前的任何优化趟中擦除 `CostTick`（`GPQ-SSA` 中 `op = 0x5A`）或 `PotentialShift`（`op = 0x5B`）。

### 4.3 AARA / RAML 二项式基势能类型系统

为在不要求用户手写证明项的前提下推导阶数 $d \le 2$ 的静态多项式资源上界，Gift Core v1.0 采用二项式基 $\left\{1,\; \binom{n}{1},\; \binom{n}{2}\right\}$ 上的**多元 AARA**（Hoffmann, Aehlig & Hofmann, TOPLAS 2012）。

令 $\Phi(\Gamma \mid \sigma)$ 表示上下文 $\Gamma$ 在堆 $\sigma$ 上存储的总势能；对于带有势能注解 $\vec{p} = (p_0, p_1, p_2) \in \mathbb{Q}_{\ge 0}^3$ 的长度为 $n$ 的索引容器 `Array<A, n>` 或递归列表，其定义为：

$$\Phi(\vec{p}; n) \;=\; p_0 \binom{n}{0} + p_1 \binom{n}{1} + p_2 \binom{n}{2}$$

AARA 成本注解类型判断 $\Gamma;\; q \vdash_{\text{AARA}} M : (A;\; q')$ 断言：以常数初始势能 $q$ 加上下文势能 $\Phi(\Gamma \mid \sigma)$ 执行 $M$，足以支付全部运行时成本 $\kappa$，并至少剩余 $q' + \Phi(A \mid v, \sigma')$：

$$\frac{\Gamma_1;\; q \vdash_{\text{AARA}} M_1 : (A;\; q_1) \qquad \Gamma_2, x : A;\; q_1 \vdash_{\text{AARA}} M_2 : (B;\; q') \qquad \Gamma \bigvee (\Gamma_1, \Gamma_2)}{\Gamma;\; q \vdash_{\text{AARA}} \mathrm{let}\;x = M_1\;\mathrm{in}\;M_2 : (B;\; q')} \;\textsc{(AARA-Let)}$$

$$\frac{\Gamma;\; q - c \vdash_{\text{AARA}} M : (A;\; q') \qquad q \ge c}{\Gamma;\; q \vdash_{\text{AARA}} \mathsf{Step}_c(M) : (A;\; q')} \;\textsc{(AARA-Tick)}$$

$$\frac{\Gamma, h : A, t : \mathrm{List}^{\triangleleft(\vec{p})}\langle A \rangle;\; q + p_1 \vdash_{\text{AARA}} M_{\text{cons}} : (B;\; q') \qquad \Gamma;\; q \vdash_{\text{AARA}} M_{\text{nil}} : (B;\; q')}{\Gamma, xs : \mathrm{List}^{\vec{p}}\langle A \rangle;\; q \vdash_{\text{AARA}} \mathrm{match}\;xs\;\{\mathrm{nil} \Rightarrow M_{\text{nil}} \mid h::t \Rightarrow M_{\text{cons}}\} : (B;\; q')} \;\textsc{(AARA-MatchList)}$$

其中加法移位算子 $\triangleleft(p_0, p_1, p_2) = (p_0, p_1 + p_2, p_2)$ 以未知系数 $\vec{p}$ 的线性形式编码了帕斯卡恒等式 $\binom{n+1}{k} = \binom{n}{k} + \binom{n}{k-1}$。

**定理 4.2（AARA 健全性 —— 规范目标）** `[目标保障级：T1 抽象模型；经由 GFC3-v1 Farkas 证书达 T2]`。
*若 $\Gamma;\; q \vdash_{\text{AARA}} M : (A;\; q')$ 且 $\langle M, \sigma \rangle \Downarrow^{\kappa}_{\vec{\alpha}} \langle \mathrm{return}\;V, \sigma' \rangle$，则：*

$$\kappa \;\le\; \Phi(\Gamma \mid \sigma) + q - \big(\Phi(A \mid V, \sigma') + q'\big)$$

**LP 推断、Wall-2 验真与成本模型边界**：
- **前提条件**：在固定阶数 $d \le 2$ 与固定数量的大小追踪变量上，使用精确有理单纯形法进行多项式时间 LP 推断（约束满足中禁止浮点舍入）。
- **证书导出**：Wall 1 MUST 导出对偶 Farkas 见证（经由 `GFC3-v1 Raw` 中的 `FARKAS_I256` / `RES_CONS`，受 `E-GFC3-FARKAS-SIGN` 与 `E-GFC3-RES-CONS` 审计），使 Wall 2 无需在 TCB 内嵌入 LP 求解器即可在线性时间内验真势能不等式。
- **Core AARA 之外的边界**：非多项式递推（如对数或指数递推）落在 Core `A09-Core` 之外，在 $Z_A$ 下失败关闭（`E-COST-BOUND-UNPROVABLE`）。物理墙钟延迟、缓存未命中惩罚与操作系统调度抖动严格位于 $\mathbb{C}$ 之外，MUST 通过特定目标的 WCET 分析或硬件看门狗约束。

## 5. Perceus FBIP 原地复用：值等价性 vs. 成本双模拟

### 5.1 值等价性与成本等价性的显式区分

仅证明内存复用或编译器优化趟保持**值等价性**对于系统与实时保障是远远不够的：将原地更新替换为 $O(N)$ 深拷贝（`CowFallback`）的优化趟在值观测上完全等价，却破坏了最坏情况分配与延迟上界。

因此，Gift Core v1.0 在源配置 $s_1 = \langle M_1, \sigma_1, \kappa_1 \rangle$ 与经变换（Perceus-FBIP）的配置 $s_2 = \langle M_2, \sigma_2, \kappa_2 \rangle$ 之间定义两个严格区分的关系：

1. **值（观测）等价性（$\approx_{\text{val}}$）**：
   关系 $\mathcal{R}_{\text{val}}$ 是*弱值双模拟*，当且仅当对任意 $(s_1, s_2) \in \mathcal{R}_{\text{val}}$：
   - 任意非成本可观测步 $s_1 \xrightarrow{\alpha} s_1'$ 均可由 $s_2 \xrightarrow{\hat{\alpha}}^{\ast} s_2'$ 匹配且满足 $(s_1', s_2') \in \mathcal{R}_{\text{val}}$（忽略 $\kappa_1, \kappa_2$），反之对 $s_2 \xrightarrow{\alpha} s_2'$ 对称成立。
   - 终态结果在堆同构意义下一致：$R_1 \cong_{\sigma_1,\sigma_2} R_2$。

2. **成本有界双模拟（$\preceq_{\text{cost}}$）与精确成本双模拟（$\approx_{\text{cost}}$）**：
   关系 $\mathcal{R}_{\text{cost}}$ 是*成本改进双模拟*（记作 $M_2 \preceq_{\text{cost}} M_1$），当且仅当 $\mathcal{R}_{\text{cost}}$ 是弱值双模拟**且**对从初始堆 $\sigma_1 \cong \sigma_2$ 出发的每段匹配执行前缀：
   $$\kappa_2.\mathrm{alloc} \;\le\; \kappa_1.\mathrm{alloc} \;\land\; \kappa_2.\mathrm{cow} \;\le\; \kappa_1.\mathrm{cow} \;\land\; \kappa_2.\mathrm{stack} \;\le\; \kappa_1.\mathrm{stack}$$
   精确成本双模拟（$M_2 \approx_{\text{cost}} M_1$）要求 $\kappa$ 的每个分量均相等。

**规范性禁令**：编译器证明或审计 MUST NOT 仅凭 $\approx_{\text{val}}$ 或无成本核算的单向 `ForwardSimulation` 宣称 FBIP 复用健全性。

### 5.2 Perceus FBIP 成本双模拟规范

令 $\llbracket M \rrbracket_{\text{FBIP}}$ 表示对良类型 $\lambda_{\text{GUA}}$ 计算 $M$ 应用 Perceus 引用计数与复用插入趟（Reinking et al., PLDI 2021）后的输出。

**规范 5.1（Perceus FBIP 值与成本精化）**。
*对每个良类型计算 $\Gamma;\; \Phi;\; z;\; t;\; pc \vdash_{\text{comp}} M : F_{\varepsilon, t} A$：*
1. **值双模拟**：$\llbracket M \rrbracket_{\text{FBIP}} \approx_{\text{val}} M$（在确定性求值序下，确定性目标语义下的前向模拟蕴含后向模拟；见 Leroy, CACM 2009, §2.1）。
2. **无垃圾精确核算**：$\llbracket M \rrbracket_{\text{FBIP}}$ 期间分配的每个堆单元，若其最终活跃性从返回值 $V$ 与堆根不可达，则其引用计数在返回前已递减至 $0$ 并被回收（正常路径与 `Outcome4` 展开路径均无内存泄漏）。
3. **零分配 FBIP 闭环（$\Delta\text{Alloc} = 0$）**：若 $M$ 中每对匹配的构造器释放与分配均满足静态唯一性 $\mathcal{U}_{\text{eff}}(p) = \mathbf{Unique}_1$、槽位大小相等 $\mathrm{sizeof}(c_{\text{old}}) = \mathrm{sizeof}(c_{\text{new}})$ 且 `scoped_freeze_cnt == 0`，则：
   $$\langle \llbracket M \rrbracket_{\text{FBIP}}, \sigma \rangle \Downarrow^{\kappa_{\text{FBIP}}}_{\vec{\alpha}} \langle R, \sigma' \rangle \implies \kappa_{\text{FBIP}}.\mathrm{alloc} = 0 \;\land\; \kappa_{\text{FBIP}}.\mathrm{cow} = 0$$
4. **AARA 上界保持**：在全部分区（$Z_A, Z_B, Z_C$）中，$\llbracket M \rrbracket_{\text{FBIP}} \preceq_{\text{cost}} M$，且总分配成本满足 $\kappa_{\text{FBIP}}.\mathrm{alloc} \le \Phi_{\text{AARA}}(\Gamma \mid \sigma) + q$。

### 5.3 复用的可观测性对称

对 `GPQ-SSA` 中的每个 `DropReuse` / `ReuseConstruct` 站点，编译器 MUST 发射映射至 `GFTSPAN1` 的确定性投影，将该站点分类为以下之一：
- `ReuseHit`（静态证明 $r = 1 \land f = 0$；$\Delta\kappa_{\text{alloc}} = 0$），或
- `CowFallback(estimated_bytes)`（需要动态唯一性检查；在 `never: CowClone` 下禁止并报诊断 `E-MEM-PROMOTE-FORBIDDEN`）。

## 6. 动态恢复、CALM 单调性与 `PersistedCPS` 迁移边界

1. **运行时恢复组合子（`R1..R8`）**：六个封闭恢复组合子（`Retry`、`Timeout`、`Compensate`、`Fallback`、`CircuitBreaker`、`Bulkhead`）严格作用于 `Outcome4::Fail`，且 MUST 原样透传 `Cancel` 与 `Halt`（`R3`）。在协调后的 6 级幂等序（`NonIdempotent < Reconcilable < Compensatable < KeyedIdempotent < NaturallyIdempotent < Pure`）下，`NonIdempotent` 外部调用发生飞行中超时时 MUST 升级为 `Outcome4::Halt(AmbiguousHalt)`；`Reconcilable`/`Compensatable` 调用转入对账或 LIFO 补偿；`KeyedIdempotent` 及以上调用使用纪元无关、长度前缀的幂等键执行有界退避重试（`E-UPG-IDEMPOTENCY-EPOCH`）。
2. **CALM 三层动态协调（`Tier 1 / Tier 2 / Tier 3`）**：`Tier 1`（`ZeroRttMonotone`）操作无协调执行；`Tier 2`（`ZeroRttEscrow`）操作按 `quota_id` 在 $\min(\text{local\_budget})$ 内累计扣减，本地托管额度耗尽时升级为 `Tier 3`（`CoordinationBarrier`）。
3. **`PersistedCPS`（`GSP2`）纪元加载**：跨版本恢复持久化续体时 MUST 将模式增量分类为 `Compat`（`DirectNative` / `AdditiveDefaultLoad`）、`Lens`（`VerifiedEpochLens` 或 `WasmDetBlueGreenDrain`）或 `Break`（任何墓碑复用、丢弃墓碑、自相矛盾墓碑、状态机重命名或纪元回退均判为 `RejectBreaking`）。`Break` 迁移 MUST 失败关闭，且 MUST NOT 降级为 `Lens`。

## 7. 失效模式、威胁模型与非目标

1. **动态碎片与分配器开销**：成本分量 $\kappa_{\text{alloc}}$ 度量向分配器请求的精确逻辑对象字节数。分配器内部碎片、OS 缺页延迟与硬件缓存未命中周期均位于 $\mathbb{C}$ 之外（硬物理边界）。
2. **异构复用与槽位匹配**：精确 $O(1)$ 原地复用（`S-ReuseHit`）要求 $\mathrm{sizeof}(c_{\text{old}}) = \mathrm{sizeof}(c_{\text{new}})$（或位于同一尺寸等级内）。$Z_A$ 中的跨尺寸等级复用需要静态 DSA ILP 槽位紧排；当 ILP 求解器超出 `rlimit` 时，编译器在 `--strict` 模式下 MUST 失败关闭，而非静默退化为 `CowFallback`。
3. **模拟与双模拟的诚实边界**：抽象 LTS 前向模拟引理（`T1`）不构成具体后端双模拟（`T3`）。在各目标 ISA（`x86_64`、`AArch64`、`RV64IMAC`、`Wasm-Det`）的指令级精化实现机械化之前，跨后端等价性通过三路逐比特差分测试（`diff_oracle`）与 `GFC3-v1` VC 检查（`T2`）进行实证审计。

## 8. 规范性参考文献

- **Hoffmann, J., Aehlig, K., & Hofmann, M.** (2012). *Multivariate Amortized Resource Analysis*. ACM TOPLAS 34(3).
- **Leroy, X.** (2009). *Formal Verification of a Realistic Compiler* (CompCert). Communications of the ACM 52(7).
- **Niu, Y., Sterling, J., Grodin, H., & Harper, R.** (2022). *A Cost-Aware Logical Framework* (Calf). POPL 2022.
- **Reinking, A., Xie, N., de Moura, L., & Leijen, D.** (2021). *Perceus: Garbage Free Reference Counting with Reuse*. PLDI 2021.
