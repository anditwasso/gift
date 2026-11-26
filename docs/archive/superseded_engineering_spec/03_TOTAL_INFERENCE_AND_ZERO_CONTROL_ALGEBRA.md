# Gift Ω 形式化规范（三）：全自动编译器计算引擎与零控制代数
## Total Inference & Zero-Control Algebra (POPL / PLDI Formal Specification)

> **文档定位**：本规范定义 Gift Ω 编译器前端至中端（`gift-check` $\to$ `gift-verify` $\to$ `gift-memir` $\to$ `gift-codegen-rust`）的**全自动计算引擎（Total Compiler-Calculation Engine）**。其核心定理证明：当人类开发者仅编写纯粹的领域语义与声明式契约（`always` 不变量、`when` 守卫、公开 `port` 契约与 `decide` 类型洞），彻底放弃手动类型标注、位宽强转、溢出运算符、效应/错误标注与 `async`/`await` 着色时，编译器如何通过五大可判定、可认证的代数算法，自动计算出**等价于或严于专家手写 Rust 2024** 的机器表示、证明承载擦除（Proof-Carrying Erasure）与并发状态机。

---

## 0. 全计算引擎架构总览（Architecture of Total Compiler Calculation）

### 0.1 零控制公理（The Zero-Control Axiom）

传统系统语言将五类正交的机械负担强加给程序员：
1. 内部规则的显式类型参数与返回类型（`: Int`, `<T>`）；
2. 手动机器整数宽度选择与无休止的强转（`u8`/`u16`/`usize`, `as usize`）；
3. 显式溢出检查运算符噪声（`+?`, `-?`, `*?`, `/?`, `%?` 或 `.checked_add()?`）；
4. 显式效应与错误传播样板（`perform`, `with Eff`, `! E1 | E2`）；
5. 传染性的函数着色（`async`/`await` 与手动 `tokio::join!`）。

Gift Ω 确立**零控制公理**：**人类仅在模块/外部边界（`port`）声明语义契约，在域模型中声明 `always` 律与 `when` 守卫；上述五类机械属性在模块内部全部由编译器作为最小不动点（Least Fixed Point）或证明义务自动计算。**

### 0.2 五大算法的数据流与不动点耦合管线

```text
  Gift Ω Surface AST (Zero internal annotations, math Int, pure +,-,*,/,%, no async/perform)
         │
         ▼
  ┌────────────────────────────────────────────────────────────────────────────┐
  │ Algorithm 1: Bidirectional HM + Refinement/Interval Type Inference         │
  │   Γ ⊢ e ⇒ τ | Φ   (Internal: full inference; `port`: explicit GFI1 wall)   │
  │   + `decide "..."` Typed Hole Snapshot H = (τ_exp, Γ_live, Φ_path, L_req)  │
  └──────────────────────────────────┬─────────────────────────────────────────┘
                                     │ Typed + Refinement-Annotated IR
                                     ▼
  ┌────────────────────────────────────────────────────────────────────────────┐
  │ Algorithm 2: Optimal Bit-Width & Machine Representation Synthesis          │
  │   Lattice I = [L, U] ──▶ R([L, U], Zone) ∈ {u8..u128, i8..i128, BigInt}   │
  │   (Zero `as usize`, Zero 8× array bloat; `port` exact wire-width hatch)    │
  └──────────────────────────────────┬─────────────────────────────────────────┘
                                     │ Narrowed Machine Domain + VC Obligations
                                     ▼
  ┌────────────────────────────────────────────────────────────────────────────┐
  │ Algorithm 3: Flow-SMT Arithmetic Proof & Runtime-Check Erasure             │
  │   Tier 0 (Interval) → Tier 1 (QF_IDL <5ms) → Tier 2 (QF_LIA / cvc5 Alethe) │
  │   • Case 1 (Proven): emit `0x0B IntervalCert` to Wall 2 → raw hw op        │
  │   • Case 2 (Unproven, Zone A): compile error + min counterexample + fix    │
  │   • Case 3 (Fallible, Zone B): inject `Overflow`/`DivByZero` into ErrSet   │
  └──────────────────────────────────┬─────────────────────────────────────────┘
                                     │ Verified Ops + Inferred Arithmetic Errors
                                     ▼
  ┌────────────────────────────────────────────────────────────────────────────┐
  │ Algorithm 4: Whole-Graph Effect Row & ACI Error Union Closure              │
  │   Tarjan SCC DAG Least Fixed Point over (P(E_cap), ∪) × (P(E_err), ∪)      │
  │   (Zero `perform`/`with`/`! E` internally; `port` boundary containment)    │
  └──────────────────────────────────┬─────────────────────────────────────────┘
                                     │ Effect-Annotated SSA / PDG
                                     ▼
  ┌────────────────────────────────────────────────────────────────────────────┐
  │ Algorithm 5: Data-Dependence Auto-Concurrency & Zero-Coloring CPS          │
  │   • Pure pipelines        ──▶ Zone A `BoundedFold` (zero-alloc fusion)     │
  │   • Independent RO ports  ──▶ Structured `Nursery` (deterministic cancel)  │
  │   • Cross-suspend/Durable ──▶ `PersistedCps<S>` (flat trampoline, no async)│
  └──────────────────────────────────┬─────────────────────────────────────────┘
                                     ▼
                   Rust 2024 Target + Wall 2 GFC1 Proof Bundle
```

> **模块化防火墙定理（Modular Compilation Firewall）**：全程序分析仅限于单个模块/包内部的私有规则调用图；跨越公开 `port` 边界时，编译器仅读取跨度擦除的 `GFI1`（Gift Interface v1）显式契约，确保 Salsa 2022 增量早停（Early-Cutoff）与 $O(1)$ 跨包接口校验。

---

## 1. 算法 1：双向 Hindley-Milner + 精化/区间类型推理（$\Gamma \vdash e \Rightarrow \tau \mid \Phi$）

### 1.1 表面核心演算与类型宇宙

定义 Gift Ω 的核心表达语言 $\lambda_{\Omega}$：

$$
\begin{aligned}
e &::= x \mid n \in \mathbb{Z} \mid b \in \mathbb{B} \mid \lambda x.\ e \mid e_1\ e_2 \mid \mathbf{let}\ x = e_1\ \mathbf{in}\ e_2 \\
  &\mid \{ \ell_1 = e_1, \dots, \ell_k = e_k \} \mid e.\ell \mid \{ e \mid \ell = e' \} \\
  &\mid C(\vec{e}) \mid \mathbf{match}\ e\ \{ C_i(\vec{x}_i) \Rightarrow e_i \}_{i=1}^m \mid \mathbf{when}\ p\ \mathbf{then}\ e_1\ \mathbf{else}\ e_2 \\
  &\mid e_1 \oplus e_2 \quad (\oplus \in \{+, -, *, /, \%\}) \mid \mathbf{decide}\ \text{"msg"}
\end{aligned}
$$

类型、精化谓词与约束语言定义如下：

$$
\begin{aligned}
B &::= \mathsf{Int} \mid \mathsf{Bool} \mid \mathsf{Bytes} \mid \mathsf{T}\langle \vec{\tau} \rangle \mid \{ \vec{\ell : \tau} \mid r \} \quad \text{(基类型与行多态记录)} \\
\tau &::= \alpha \mid \{ \nu : B \mid \phi(\nu) \} \mid \tau_1 \xrightarrow{\rho / \mathcal{U}} \tau_2 \quad \text{(单态精化类型)} \\
\sigma &::= \forall \vec{\alpha}, \vec{r}, \vec{\varepsilon}.\ \tau \quad \text{(多态类型方案)} \\
\phi &::= \top \mid \bot \mid t_1 \bowtie t_2 \mid \nu = C(\vec{x}) \mid \phi_1 \land \phi_2 \mid \phi_1 \lor \phi_2 \mid \neg \phi \\
\Phi &::= (\mathcal{C}_{\text{eq}},\ \mathcal{C}_{\text{row}},\ \mathcal{C}_{\text{ref}}) \quad \text{(类型等式、行缺省/扩展约束、精化蕴涵约束)}
\end{aligned}
$$

其中 $\nu$ 为精化自指变量（Value Variable）；类型环境 $\Gamma$ 同时携带变量绑定 $x : \sigma$ 与路径逻辑事实 $\Pi$（来自外层 `when` 守卫、`match` 分支与 `always` 不变量）。记 $\mathsf{base}(\{\nu:B\mid\phi\}) = B$，$\mathsf{plain}(B) = \{\nu:B\mid\top\}$。

### 1.2 双向类型推理与约束生成规则

我们采用双向判断：
- **合成模式（Synthesis）**：$\Gamma \vdash e \Rightarrow \tau \mid \Phi$（自底向上推导 $e$ 的类型 $\tau$ 并生成约束 $\Phi$）；
- **检查模式（Checking）**：$\Gamma \vdash e \Leftarrow \tau \mid \Phi$（自顶向下用已知期望类型 $\tau$ 指导推理，消除匿名函数与多态构造的冗余标注）。

#### 核心推理规则

$$
\frac{x : \forall \vec{\alpha}.\ \tau \in \Gamma \quad \vec{\beta}\ \text{fresh}}{\Gamma \vdash x \Rightarrow [\vec{\beta}/\vec{\alpha}]\tau \mid \emptyset} \;\; (\textsc{Syn-Var})
\qquad
\frac{n \in \mathbb{Z}}{\Gamma \vdash n \Rightarrow \{\nu : \mathsf{Int} \mid \nu = n\} \mid \emptyset} \;\; (\textsc{Syn-Int})
$$

$$
\frac{\alpha\ \text{fresh} \quad \Gamma, x : \alpha \vdash e \Rightarrow \tau \mid \Phi}{\Gamma \vdash \lambda x.\ e \Rightarrow \alpha \to \tau \mid \Phi} \;\; (\textsc{Syn-Lam})
\qquad
\frac{\Gamma, x : \tau_1 \vdash e \Leftarrow \tau_2 \mid \Phi}{\Gamma \vdash \lambda x.\ e \Leftarrow \tau_1 \to \tau_2 \mid \Phi} \;\; (\textsc{Chk-Lam})
$$

$$
\frac{\Gamma \vdash e_1 \Rightarrow \tau_1 \mid \Phi_1 \quad \Gamma \vdash e_2 \Rightarrow \tau_2 \mid \Phi_2 \quad \beta\ \text{fresh}}{\Gamma \vdash e_1\ e_2 \Rightarrow \beta \mid \Phi_1 \cup \Phi_2 \cup \{ \tau_1 \doteq \tau_2 \to \beta \}} \;\; (\textsc{Syn-App})
$$

$$
\frac{\Gamma \vdash e_1 \Rightarrow \tau_1 \mid \Phi_1 \quad \theta = \mathsf{Unify}(\Phi_1) \quad \sigma = \mathsf{Gen}(\theta\Gamma, \theta\tau_1) \quad \Gamma, x : \sigma \vdash e_2 \Rightarrow \tau_2 \mid \Phi_2}{\Gamma \vdash \mathbf{let}\ x = e_1\ \mathbf{in}\ e_2 \Rightarrow \tau_2 \mid \theta\Phi_1 \cup \Phi_2} \;\; (\textsc{Syn-Let})
$$

> 注：`Syn-Let` 结合标准值限制（Value Restriction）：仅当 $e_1$ 为语法值或纯无效应表达式（由算法 4 确认 $\mathrm{Eff}(e_1) = \emptyset$）时允许对类型变量 $\vec{\alpha}$ 泛化，防止可变引用/效应泄漏破坏类型安全。

#### 泛型记录（行多态）与载荷 ADT 规则

$$
\frac{\Gamma \vdash e \Rightarrow \tau \mid \Phi \quad \alpha, r\ \text{fresh}}{\Gamma \vdash e.\ell \Rightarrow \alpha \mid \Phi \cup \{ \mathsf{base}(\tau) \doteq \{\ell : \alpha \mid r\} \} \cup \{ \ell \notin r \}} \;\; (\textsc{Syn-Proj})
$$

$$
\frac{\Gamma \vdash e \Rightarrow \tau \mid \Phi_1 \quad \Gamma \vdash e' \Rightarrow \tau' \mid \Phi_2 \quad \alpha, r\ \text{fresh}}{\Gamma \vdash \{e \mid \ell = e'\} \Rightarrow \{\nu : \{\ell : \tau' \mid r\} \mid \mathsf{Law}(R, \nu)\} \mid \Phi_1 \cup \Phi_2 \cup \{ \mathsf{base}(\tau) \doteq \{\ell : \alpha \mid r\},\ \ell \notin r \}} \;\; (\textsc{Syn-RecUpd})
$$

对于声明了 `always P(self)` 的记录类型 $R$，记录构造与更新规则自动生成精化验证约束：
$$\mathcal{C}_{\text{ref}} \mathrel{+}= \big(\Pi(\Gamma) \implies P(\nu)\big)$$

对于载荷 ADT 构造子 $C : \forall \vec{\alpha}.\ (\tau_1, \dots, \tau_k) \to D\langle \vec{\alpha} \rangle$ 与模式匹配：

$$
\frac{C : \forall \vec{\alpha}.\ (\vec{\tau}) \to D\langle \vec{\alpha} \rangle \quad \vec{\beta}\ \text{fresh} \quad \Gamma \vdash e_j \Leftarrow [\vec{\beta}/\vec{\alpha}]\tau_j \mid \Phi_j}{\Gamma \vdash C(\vec{e}) \Rightarrow \{\nu : D\langle \vec{\beta} \rangle \mid \nu = C(\vec{e})\} \mid \bigcup_j \Phi_j} \;\; (\textsc{Syn-Ctor})
$$

$$
\frac{
\begin{array}{c}
\Gamma \vdash e \Rightarrow \tau_d \mid \Phi_0 \quad \mathsf{Exhaustive}(\tau_d, \{C_i\}_{i=1}^m) \\
\forall i:\ \Gamma, \vec{x}_i : \vec{\tau}_i, (e = C_i(\vec{x}_i)) \vdash e_i \Leftarrow \tau_{\text{res}} \mid \Phi_i
\end{array}
}{\Gamma \vdash \mathbf{match}\ e\ \{ C_i(\vec{x}_i) \Rightarrow e_i \}_{i=1}^m \Leftarrow \tau_{\text{res}} \mid \Phi_0 \cup \bigcup_i \Phi_i} \;\; (\textsc{Chk-Match})
$$

#### 路径敏感 `when` 守卫精化规则

$$
\frac{\Gamma \vdash p \Leftarrow \mathsf{Bool} \mid \Phi_p \quad \Gamma, \llbracket p \rrbracket \vdash e_1 \Leftarrow \tau \mid \Phi_1 \quad \Gamma, \neg\llbracket p \rrbracket \vdash e_2 \Leftarrow \tau \mid \Phi_2}{\Gamma \vdash \mathbf{when}\ p\ \mathbf{then}\ e_1\ \mathbf{else}\ e_2 \Leftarrow \tau \mid \Phi_p \cup \Phi_1 \cup \Phi_2} \;\; (\textsc{Chk-When})
$$

若合成模式下两分支产生不同精化谓词 $\{\nu:B\mid \phi_1\}$ 与 $\{\nu:B\mid \phi_2\}$，则自动合并为析取精化：
$$\tau_{\text{join}} = \{\nu : B \mid (\llbracket p \rrbracket \land \phi_1(\nu)) \lor (\neg\llbracket p \rrbracket \land \phi_2(\nu))\}$$

#### 公开 `port` 边界与 `GFI1` 模块化契约规则

$$
\frac{\mathsf{Explicit}(\sigma_{\text{port}}, \rho_{\text{port}}, \mathcal{U}_{\text{port}}, \Phi_{\text{pre}}, \Phi_{\text{post}}) \quad \Gamma, \Phi_{\text{pre}} \vdash e_{\text{body}} \Leftarrow \tau_{\text{port}} \mid \Phi_{\text{body}} \quad \Phi_{\text{body}} \models \Phi_{\text{post}}}{\Gamma \vdash \mathbf{port}\ f : \sigma_{\text{port}}\ \mathbf{with}\ \rho_{\text{port}}\ !\ \mathcal{U}_{\text{port}} = e_{\text{body}} \;\; \mathsf{ok} \;\; \hookrightarrow \mathsf{EmitGFI1}(f)} \;\; (\textsc{Mod-Port})
$$

- **内部 `rule`（零标注）**：同一模块内所有私有 `rule` 按调用图强连通分量（SCC）联合执行 `Syn`/`Chk` 约束收集与合一，自动泛化未逃逸类型变量，因此人类几乎永远不写 `: Int`、`<T>` 或返回类型。
- **公开 `port`（显式契约）**：强制标注参数/返回类型、精确位宽/精化律与效应能力，编译产物仅向调用方暴露跨度擦除的 `GFI1` 签名。
- **多态递归拦截**：若同一 SCC 内递归调用 $f$ 实例化了与当前单态假设 $\tau_f$ 不一致的类型参数（即 $\exists \alpha.\ \alpha$ 被实例化为含 $\alpha$ 的复合类型），在无显式签名时立即触发编译期错误 `E-TYP-POLY-RECURSION`，阻断不可判定循环。

### 1.3 `decide "..."` 类型洞计算（Typed Hole Synthesis）

`decide "prompt"` 是 Gift Ω 的一等公民未决占位符（支持人机协同与 AI 渐进补全），其双向规则**绝不中止类型检查**，而是精确提取洞点上下文快照：

$$
\frac{\mathcal{H} = \Big(\tau_{\text{exp}},\ \Gamma_{\text{live}} = \mathsf{RestrictLive}(\Gamma),\ \Phi_{\text{path}} = \Pi(\Gamma),\ \mathcal{L}_{\text{req}} = \mathsf{ExtractLaws}(\tau_{\text{exp}}),\ \rho_{\text{avail}}\Big)}{\Gamma \vdash \mathbf{decide}\ \text{"msg"} \Leftarrow \tau_{\text{exp}} \mid \{ \mathsf{Hole}(\text{"msg"}, \mathcal{H}) \}} \;\; (\textsc{Chk-Decide})
$$

$$
\frac{\alpha_h\ \text{fresh} \quad \mathcal{H} = \Big(\alpha_h,\ \mathsf{RestrictLive}(\Gamma),\ \Pi(\Gamma),\ \mathsf{DeferredLaws}(\alpha_h),\ \rho_{\text{avail}}\Big)}{\Gamma \vdash \mathbf{decide}\ \text{"msg"} \Rightarrow \alpha_h \mid \{ \mathsf{Hole}(\text{"msg"}, \mathcal{H}) \}} \;\; (\textsc{Syn-Decide})
$$

当整条约束集 $\Phi$ 完成合一替换 $\theta$ 后，编译器对所有洞快照执行回填（Back-Substitution）：
$$\theta(\mathcal{H}) = \big(\theta(\tau_{\text{exp}}),\ \theta(\Gamma_{\text{live}}),\ \theta(\Phi_{\text{path}}),\ \theta(\mathcal{L}_{\text{req}}),\ \rho_{\text{avail}}\big)$$
从而向 IDE/LSP 与 AI 综合器输出精确的：
1. **期望类型** $\theta(\tau_{\text{exp}})$（含推断出的位宽区间与泛型实参）；
2. **活跃变量环境** $\theta(\Gamma_{\text{live}})$（含每个变量当前的路径精化谓词）；
3. **必须满足的律** $\theta(\mathcal{L}_{\text{req}})$（目标记录的 `always` 律及外层后置条件）；
4. **允许使用的效应/错误预算** $\rho_{\text{avail}}$。

### 1.4 正确性、复杂度与可判定性边界

- **定理 1.1（可靠性与主类型性）**：若 $\Gamma \vdash e \Rightarrow \tau \mid \Phi$ 且 $\theta = \mathsf{Unify}(\mathcal{C}_{\text{eq}} \cup \mathcal{C}_{\text{row}})$ 成功，同时算法 3 证明 $\theta(\mathcal{C}_{\text{ref}})$ 有效，则 $\theta\Gamma \vdash e : \theta\tau$ 在操作语义下满足进展性（Progress）与保持性（Preservation），且在基础类型层面上 $\theta\tau$ 为主类型（Principal Type）。
- **复杂度边界**：
  - **典型复杂度**：在模块内无病态嵌套 `let`-多态时，基于并查集（Union-Find）的一阶合一与行约束求解为准线性 $O(N \cdot \alpha(N))$（$N$ 为 AST 节点数，$\alpha$ 为反阿克曼函数）。
  - **最坏复杂度**：Damas-Milner `let`-多态在人为构造的指数嵌套多态函数链下为 **EXPTIME-complete**（Kfoury-Tiuryn-Urzyczyn 定理）；精化蕴涵验证 $\mathcal{C}_{\text{ref}}$ 委托给算法 3。
- **可判定性边界**：
  - 无标注的高阶多态（System F）与无标注多态递归（Polymorphic Recursion）类型推理是**不可判定的**（Wells 1999; Henglein 1993）。
  - Gift Ω 通过两条硬边界将其锁死在可判定片段内：（1）跨模块边界由 `port` 显式标注；（2）内部 SCC 禁止无标注多态递归（`E-TYP-POLY-RECURSION`）。

---

## 2. 算法 2：自动最优位宽与机器表示合成（Optimal Bit-Width & Machine Representation Synthesis）

### 2.1 问题动机：终结“全员 64-bit”与 `as usize` 强转地狱

在 Gift Ω 表面语法中，所有整数统一为无界数学整数 $\mathbb{Z}$（`Int`），开发者通过声明式 `always` 律表达领域约束（如 `always 0 <= age <= 150`、`always 0 <= port <= 65535`、`always 0 <= pixel <= 255`）。算法 2 的使命是：**在编译期为每个结构体字段、数组元素和局部变量计算出最紧可证区间 $[L, U]$，自动将其降级为最小无损 Rust 机器类型**，从而：
1. 彻底消除 `i32`/`u16`/`usize` 心智负担与 `as usize` 人工强转；
2. 彻底消除传统“全员 `i64`”在百万级数组（如 `Array<Pixel>`、`Array<Port>`）中造成的 **8× 内存浪费与缓存行污染**。

### 2.2 精确区间抽象域与格代数（Interval Abstract Domain）

定义带正负无穷的完备整数区间格 $\mathcal{I}$：

$$\mathcal{I} = \{\bot\} \cup \big\{ [L, U] \;\big|\; L \in \mathbb{Z} \cup \{-\infty\},\ U \in \mathbb{Z} \cup \{+\infty\},\ L \le U \big\}$$

格序与基本算子定义如下：
- **偏序**：$\bot \sqsubseteq I$；$[L_1, U_1] \sqsubseteq [L_2, U_2] \iff L_2 \le L_1 \land U_1 \le U_2$；
- **上确界（Join）**：$[L_1, U_1] \sqcup [L_2, U_2] = [\min(L_1, L_2),\ \max(U_1, U_2)]$；
- **下确界（Meet）**：$[L_1, U_1] \sqcap [L_2, U_2] = [\max(L_1, L_2),\ \min(U_1, U_2)]$（若左界大于右界则为 $\bot$）；
- **具体化函数（Galois 连接）**：$\gamma(\bot) = \emptyset$，$\gamma([L, U]) = \{ z \in \mathbb{Z} \mid L \le z \le U \}$。

#### 抽象算术转移函数（Sound Abstract Transformers）

对任意 $I_1 = [a, b]$，$I_2 = [c, d]$：
$$
\begin{aligned}
I_1 \hat{+} I_2 &= [a + c,\ b + d] \\
I_1 \hat{-} I_2 &= [a - d,\ b - c] \\
I_1 \hat{\times} I_2 &= [\min S,\ \max S], \quad S = \{ac, ad, bc, bd\} \\
I_1 \hat{/} I_2 &= \begin{cases}
[\min S_/, \max S_/], & 0 \notin [c, d],\ S_/ = \{a/c, a/d, b/c, b/d\} \\
(I_1 \hat{/} [c, -1]) \sqcup (I_1 \hat{/} [1, d]), & c < 0 < d \quad (\text{剔除 } 0 \text{ 后分段求并})
\end{cases} \\
I_1 \hat{\%} I_2 &= \begin{cases}
[0,\ \max(|c|, |d|) - 1], & a \ge 0 \land 0 \notin [c, d] \\
[-(\max(|c|, |d|) - 1),\ \max(|c|, |d|) - 1], & 0 \notin [c, d]
\end{cases}
\end{aligned}
$$

#### 阈值加宽（Widening with Thresholds $\nabla_T$）与窄化（Narrowing $\Delta$）

为保证循环与递归不动点在有限步内终止且不丢失机器位宽边界，定义有限阈值集合：
$$T = T_{\text{hw}} \cup T_{\text{ast}}$$
其中：
- $T_{\text{hw}} = \{ -\infty, -2^{127}, -2^{63}, -2^{31}, -2^{15}, -2^7, -1, 0, 1, 2^7-1, 2^8-1, 2^{15}-1, 2^{16}-1, 2^{31}-1, 2^{32}-1, 2^{63}-1, 2^{64}-1, 2^{127}-1, 2^{128}-1, +\infty \}$；
- $T_{\text{ast}}$ 为当前函数/模块中所有 `always` 律、`when` 守卫与数组长度常量的有限集合。

加宽算子 $[a, b] \nabla_T [c, d] = [L', U']$：
$$
L' = \begin{cases} a & \text{if } c \ge a \\ \max \{ t \in T \mid t \le c \} & \text{if } c < a \end{cases}
\qquad
U' = \begin{cases} b & \text{if } d \le b \\ \min \{ t \in T \mid t \ge d \} & \text{if } d > b \end{cases}
$$

### 2.3 全程序紧致域合成与最优 Rust 类型降级算法

#### 三阶段合成流程

1. **阶段 A（声明式律收紧 — Law-Seeded Domain Extraction）**：
   对每个数据类型 $D$ 的每个整数字段 $f$，解析其 `always` 律合取式中的单变量线性界与差分界，初始化全局字段域 $\mathcal{D}_0(D.f) = [L_0, U_0]$。例如：
   - `always 0 <= age <= 150` $\implies \mathcal{D}_0(\text{User.age}) = [0, 150]$；
   - `always 0 <= port <= 65535` $\implies \mathcal{D}_0(\text{Endpoint.port}) = [0, 65535]$；
   - `Array<Int>` 配合 `always forall x in pixels: 0 <= x <= 255` $\implies \mathcal{D}_0(\text{pixels}[*]) = [0, 255]$。
2. **阶段 B（前向-后向流敏感不动点 + 差分约束耦合）**：
   - **前向传播**：沿 CFG 支配树执行区间抽象解释，在 `when` 守卫真/假分支处用守卫区间执行 $\sqcap$ 收紧（例如 `when x < 100` 将 $x$ 收紧为 $I(x) \sqcap [-\infty, 99]$），并在循环头应用 $\nabla_T$ 后执行 2 轮窄化 $\Delta$ 恢复上界（如 `i < arr.len`）。
   - **关系增强**：对于依赖数组长度的索引 $i$，同步将差分约束 $0 \le i \land i - \text{len}(a) \le -1$ 提交给算法 3 的 Tier 1 `QF_IDL`，若数组长度有静态上界 $N$，则回传 $I(i) \sqsubseteq [0, N-1]$。
   - **字段聚合**：对未声明 `always` 律的私有记录字段，取模块内所有写入点（构造与更新）区间的上确界 $\bigsqcup_{w \in \text{Writes}(D.f)} I(w)$。
3. **阶段 C（最优机器表示映射函数 $\mathcal{R}([L, U], z)$）**：

定义确定性最优表示映射 $\mathcal{R} : \mathcal{I} \times \{\text{Zone A}, \text{Zone B}, \text{Zone C}\} \to \mathsf{RustType}$：

| 最紧可证区间 $[L, U]$ | 满足条件（按优先级自上而下首次匹配） | 自动降级 Rust 2024 类型 | 内存占用（vs 64-bit） |
| :--- | :--- | :--- | :--- |
| $[L, U] = [c, c]$（单点常量） | 零尺寸常量（私有局部/非 ABI 字段） | 编译期常量折叠 / `()`（0 字节） | **0×（完全消除）** |
| $0 \le L \land U \le 2^8 - 1$ | 无符号 8-bit 容纳 | `u8` | **1/8×（节省 87.5%）** |
| $-2^7 \le L \land U \le 2^7 - 1$ | 有符号 8-bit 容纳 | `i8` | **1/8×** |
| $0 \le L \land U \le 2^{16} - 1$ | 无符号 16-bit 容纳 | `u16` | **1/4×（节省 75%）** |
| $-2^{15} \le L \land U \le 2^{15} - 1$ | 有符号 16-bit 容纳 | `i16` | **1/4×** |
| $0 \le L \land U \le 2^{32} - 1$ | 无符号 32-bit 容纳 | `u32` | **1/2×（节省 50%）** |
| $-2^{31} \le L \land U \le 2^{31} - 1$ | 有符号 32-bit 容纳 | `i32` | **1/2×** |
| $0 \le L \land U \le 2^{64} - 1$ | 无符号 64-bit 容纳 | `u64` | 1× |
| $-2^{63} \le L \land U \le 2^{63} - 1$ | 有符号 64-bit 容纳 | `i64` | 1× |
| $0 \le L \land U \le 2^{128} - 1$ | 无符号 128-bit 容纳 | `u128` | 2× |
| $-2^{127} \le L \land U \le 2^{127} - 1$ | 有符号 128-bit 容纳 | `i128` | 2× |
| 无界（$L=-\infty \lor U=+\infty$）或超 128 位 | **Zone A (`core_m0`)**：禁止堆分配 | 编译报错 `E-REP-UNBOUNDED-INT`（提示补全 `always` 界） | — |
| 无界或超 128 位 | **Zone B / Zone C**：托管运行时 | `gift_runtime::BigInt`（带小整数内联优化 + 算术检查） | 动态 |

> **零 `as usize` 强转机制**：
> 1. **隐式无损拓宽（Lossless Widening）**：当两个不同合成宽度的整数（如 `age: u8` 与 `port: u16`）参与运算 `age + port` 时，编译器先计算运算结果的联合目标区间 $[0, 65685] \mapsto \texttt{u32}$，再在代码生成层自动插入无损扩展 `u32::from(age) + u32::from(port)`，永不发生静默截断。
> 2. **数组索引零强转**：对于 `arr[i]`，若 $0 \le i < \text{len}(arr)$ 由算法 3 证明且目标平台指针宽度为 64 位（或已证明 $U(i) \le \texttt{usize::MAX}$），编译器自动生成 `arr[i as usize]`（并可结合边界证明消除边界检查 panic），人类代码里永远只写 `arr[i]`。

### 2.4 显式线缆与二进制 `port` 边界逃生舱（Exact Wire / ABI Layout）

内部类型的自动最优位宽合成允许编译器随代码演化自由收紧内存布局（例如某私有计数器的最大可能值从 200 增长到 300 时自动从 `u8` 升级为 `u16`）。但在**网络协议、磁盘格式与 FFI `port` 边界**上，位宽必须字节级锁定、严禁漂移。

Gift Ω 在 `port` 边界提供精确宽度契约作为逃生舱：
- **精确区间契约**：在 `port` 声明中书写精确半开区间 `0..256`（精确锁定 1 字节 `u8`）、`0..65536`（精确锁定 2 字节 `u16`）、`-2147483648..2147483648`（精确锁定 4 字节 `i32`）或定长字节切片 `Bytes<N>`；
- **ABI 双射校验（Bijective Wire Check）**：编译器检查边界类型的位宽声明是否为 $2^k$（$k \in \{8, 16, 32, 64\}$）精确满域，并自动绑定端序（默认网络大端 `BigEndian` 或显式标注 `LittleEndian`），生成 `#[repr(C)]` 与零拷贝编解码器；
- **跨边界转换**：当内部更窄的类型（如 `age: [0, 150] -> u8`）流出到 `port` 边界的 `0..256` 字段时，因为 $[0, 150] \subseteq [0, 255]$，零开销直接透传；当外部 `0..256` 流入内部要求 `always 0 <= age <= 150` 的领域类型时，编译器强制在 `port` 入口插入一次边界验证（`<= 150`），入口之后内部全部免检。

### 2.5 正确性、复杂度与可判定性边界

- **定理 2.1（表示可靠性与零截断定理）**：对任意程序变量 $x$ 及任意可达执行状态 $\sigma$，若算法 2 合成区间 $I(x) = [L, U]$ 且映射为机器类型 $T = \mathcal{R}([L, U], z)$，则 $\sigma(x) \in \gamma(I(x)) \subseteq \mathrm{Dom}(T)$，即机器编码与数学整数 $\mathbb{Z}$ 在该变量所有可达值上构成**单射同态**，绝不发生静默截断或符号翻转。
- **复杂度边界**：
  - 单个函数 CFG（节点数 $|V|$、边数 $|E|$、阈值数 $|T|$）：由于每个变量在每条边上最多沿有限阈值链 $T$ 上升 $|T|$ 次，加宽不动点必在 $O(|V| \cdot |E| \cdot |T|)$ 步内终止（多项式时间；实际因每个变量仅关联少量常量，近乎线性 $O(|V| \cdot |E|)$）。
  - 跨过程字段域收集：模块内调用图上做上下文不敏感（Context-Insensitive）不动点，复杂度为 $O(|\text{Fields}| \cdot |E_{\text{call}}| \cdot |T|)$。
- **可判定性边界**：
  - 求任意图灵完备程序变量**理论上最紧的精确值域**（Exact Minimal Interval $[\inf \sigma(x), \sup \sigma(x)]$）是**不可判定的**（直接归约自停机问题 / Rice 定理）。
  - 因此算法 2 保证的是**可判定、多项式时间、声音的过近似（Sound Over-Approximation）**：在常见线性/常量/律约束场景下达到精确最优位宽；在复杂非线性循环无法收敛出有界区间时，按 Zone A 报错要求显式 `always` 界、Zone B 自动回退至 `BigInt`，绝不产生不安全的窄化。

---

## 3. 算法 3：流敏感 SMT 算术证明与运行时检查擦除（Flow-SMT Arithmetic Proof & Erasure）

### 3.1 彻底消除 `+?` / `-?` / `*?` / `/?` / `%?` 语法噪声

在 Gift Ω 中，人类永远只写数学算术运算符 `+`, `-`, `*`, `/`, `%`。它们在语义上均定义为精确的 $\mathbb{Z}$ 运算（无静默回绕）。算法 3 沿着 `when` 守卫与 `always` 律对每一个算术节点执行路径敏感的 SMT 证明，并依据证明结果与所在执行区域（Zone A vs Zone B）执行**三路分流决策**。

### 3.2 路径敏感验证条件生成（Path-Sensitive VC Generation）

对控制流图中的算术求值点 $\ell : r = e_1 \oplus e_2$（由算法 2 确定的目标机器类型 $T$ 的可表示域为 $[L_T, U_T]$），沿支配路径收集逻辑前提（Path Condition）：
$$\Pi_\ell \triangleq \Big(\bigwedge_{g \in \mathsf{DomGuards}(\ell)} \llbracket g \rrbracket\Big) \land \Big(\bigwedge_{x \in \mathsf{FV}(\ell)} \mathsf{AlwaysLaw}(x) \land L_{I(x)} \le x \le U_{I(x)}\Big)$$

生成对应的算术安全验证条件（Verification Conditions）：
1. **无溢出义务（Overflow Safety）**：
   $$\mathrm{VC}_{\text{ovf}}(\ell) \triangleq \Pi_\ell \implies \big(L_T \le \llbracket e_1 \rrbracket \oplus_{\mathbb{Z}} \llbracket e_2 \rrbracket \le U_T\big)$$
2. **非零除数义务（Division / Modulo Safety，针对 `/` 与 `%`）**：
   $$\mathrm{VC}_{\text{div}}(\ell) \triangleq \Pi_\ell \implies \big(\llbracket e_2 \rrbracket \neq 0\big)$$
3. **有符号最小负值除法保护（针对有符号 `/` 与 `%`）**：
   $$\mathrm{VC}_{\text{min}}(\ell) \triangleq \Pi_\ell \implies \neg\big(\llbracket e_1 \rrbracket = L_T \land \llbracket e_2 \rrbracket = -1\big)$$

将总义务 $\mathrm{VC}(\ell) = \mathrm{VC}_{\text{ovf}}(\ell) \land \mathrm{VC}_{\text{div}}(\ell) \land \mathrm{VC}_{\text{min}}(\ell)$ 取反，求解 $\neg \mathrm{VC}(\ell) \equiv \Pi_\ell \land \neg \mathsf{Safe}(\ell)$ 的不可满足性（`UNSAT` 即证明安全）。

### 3.3 分层求解管线（Tier 0 $\to$ Tier 1 $\to$ Tier 2）

为兼顾 IDE 毫秒级响应与 Zone A 零信任认证（Wall 2），采用三级递增求解管线：

1. **Tier 0 — 区间算术秒判（$< 0.01\text{ms}$）**：
   直接利用算法 2 的区间转移结果：若 $I(e_1) \hat{\oplus} I(e_2) \sqsubseteq [L_T, U_T]$（且对除法有 $0 \notin I(e_2)$），立即证毕，直接构造 `0x0B IntervalCert`。覆盖约 60%–70% 的常规算术节点。
2. **Tier 1 — 进程内 `QF_IDL` + EUF/ADT + Capped CDCL(T)（$< 5\text{ms}$ 硬上限）**：
   - 将差分约束 $x - y \le c$ 建图，运行增量 SPFA 寻负环 $\sum w_i < 0$；负环直接映射为全单位权重（$\lambda_i = 1$）的 `0x06 Farkas` 证明步，无需外部进程；
   - 支持单变量线性不等式欧几里得收紧（$a \cdot x \le b \implies x \le \lfloor b/a \rfloor$）与 SSA 单次使用线性代换（秒解守恒律 `a' + b' == a + b`）；
   - 冲突数超 256 或时间超 `5ms` 立即零猜测上报 Tier 2。
3. **Tier 2 — 持久 SMT-LIB2 子进程池（`cvc5` / `z3`，`QF_LIA` & `QF_NIA` 包络）**：
   - 求解一般多变量线性整数算术（`QF_LIA`，Simplex + Branch-and-Bound）；
   - 在 `--strict` / Zone A 发布模式下，调用 `cvc5 --produce-proofs --proof-format=alethe`，将 Alethe 证明中的 `la_generic` 有理数 Farkas 乘子经最小公倍数（LCM）整数化为精确 `I256` 乘子，打包为 Wall 2 可校验的 `GFC1` 证书（`0x01..0x09` + `0x0B IntervalCert`，严禁 `0xFF TrustedExternal`）。

### 3.4 三路分流决策代数（The 3-Way Proof-or-Fallback Calculus）

$$
\mathsf{LowerArith}(\ell, z) = \begin{cases}
\textbf{Case 1 (Proven Safe):} & \text{if } \mathsf{Solve}(\neg\mathrm{VC}(\ell)) = \mathsf{UNSAT}(\pi) \\
\textbf{Case 2 (Zone A Reject):} & \text{if } z = \text{Zone A} \land \mathsf{Solve}(\neg\mathrm{VC}(\ell)) \in \{\mathsf{SAT}(M), \mathsf{Unknown}\} \\
\textbf{Case 3 (Zone B Lift):} & \text{if } z = \text{Zone B} \land \mathsf{Solve}(\neg\mathrm{VC}(\ell)) \in \{\mathsf{SAT}(M), \mathsf{Unknown}\}
\end{cases}
$$

#### Case 1：证明安全（Proven Safe $\implies$ `0x0B IntervalCert` + 裸硬件指令擦除）
- 编译器向 Wall 2（`gift-verifier`）发射 **`0x0B IntervalCert`**（记录操作点哈希、输入区间/Farkas 链、输出目标区间 $[L_T, U_T]$）。
- **Rust 2024 零检查降级（兼容 `-F unsafe_code`）**：
  - 对于 `+`, `-`, `*`：由于 `0x0B IntervalCert` 已在数学上证明 $\llbracket e_1 \rrbracket \oplus_{\mathbb{Z}} \llbracket e_2 \rrbracket \in [L_T, U_T]$，数学精确值与模 $2^W$ 回绕值完全重合！因此编译器直接降级为安全 Rust 的 **`wrapping_add` / `wrapping_sub` / `wrapping_mul`**——它在 LLVM 中精确编译为单条裸硬件 `add` / `sub` / `mul` 指令，**零 panic 分支、零溢出标志跳转、且 100% 无需 `unsafe`**。
  - 对于 `/` 与 `%`：利用 `0x0B` 证明的 $d \neq 0$，降级为受控非零类型或直接除法（在 Zone A 可经由 Wall 2 审计通过的极小认证原语或 `NonZero<T>` 消除除零分支）。

#### Case 2：Zone A (`core_m0`) 未证明（编译期报错 + 最小反例 + 机器可应用修复）
- Zone A 严禁隐式运行时溢出异常。若求解器返回 `SAT(M)`：
  1. **模型实证校验**：在编译器内用精确大整数对模型 $M$ 求值，确认 $\mathsf{eval}(\Pi_\ell \land \neg\mathsf{Safe}(\ell), M) = \mathsf{true}$；
  2. **最小反例压缩**：通过目标函数最小化（或二分收缩）求得人类最易理解的边界反例。例如：
     ```text
     error[E-ARITH-UNPROVEN]: potential underflow in `buyer - amt` (Zone A requires proof)
       --> ledger.gift:14:18
        |
     14 |   { buyer = buyer - amt, seller = seller + amt }
        |             ^^^^^^^^^^^ counterexample: `buyer = 100, amt = 101`
        |                         violates `always buyer >= 0` (result = -1)
        |
     help: add a guarding `when` clause (MachineApplicable):
        |
     13 +   when buyer >= amt
        |
     ```
  3. **Abduction 最弱前置条件合成**：对 $\mathrm{VC}$ 执行单步最弱前置条件反推 $\mathsf{WP}(r = e_1 \oplus e_2,\ L_T \le r \le U_T)$，结合 `always` 律生成精确缺失的 `when` 守卫，直接作为 LSP `MachineApplicable` Quick-Fix 输出。

#### Case 3：Zone B 可失败域（零 `+?` 噪声，自动注入 ACI 错误并集）
- 在 Zone B（业务编排/IO 逻辑层），人类**无需**把 `+` 改成 `+?` 或把 `/` 改成 `/?`。
- 编译器自动执行两步变换：
  1. 将该算术节点降级为安全检查操作：`e1.checked_add(e2).ok_or(Err::Overflow)?`（或对除法检查除零返回 `Err::DivByZero`）；
  2. 向当前规则的局部错误集合自动注入 `Overflow` 或 `DivByZero`，并无缝交由**算法 4**向上传播并归并入 ACI 错误并集（或由外层 `on_err` 处理器捕获消解）。

### 3.5 正确性、复杂度与可判定性边界

- **定理 3.1（Proof-Carrying Erasure Soundness）**：若 Wall 2（`gift-verifier`）验收 `0x0B IntervalCert`（及依赖的 `0x06 Farkas` 证书）通过，则 Rust 2024 中使用 `wrapping_add`/`wrapping_sub`/`wrapping_mul` 擦除检查后的机器求值结果，与无界数学整数 $\mathbb{Z}$ 上的语义**逐位严格等价**。
- **复杂度边界**：
  - Tier 0 区间：$O(1)$ / 节点；
  - Tier 1 `QF_IDL`：单合取路径 SPFA 为 $O(|V_{\text{var}}| \cdot |E_{\text{ineq}}|)$ 多项式时间；含析取布尔结构为 NP-complete，但在 256-conflict / `5ms` 预算下严格有界；
  - Tier 2 `QF_LIA`：**NP-complete**（一般线性整数规划），完全可判定；实务中通过增量 `(push)/(pop)` 子进程池均摊在 $3\text{–}8\text{ms}$。
- **可判定性边界**：
  - 含双变量乘除法（如 `x * y <= z`）属于无量词非线性整数算术 **`QF_NIA`**，由 Matiyasevich 定理（Hilbert 第十问题）证明为**不可判定（Undecidable）**。
  - Gift Ω 对 `QF_NIA` 采用诚实边界策略：先尝试 Tier 0 区间乘法与 McCormick 凸包络近似；若无法在预算内证毕，在 Zone A 报错（要求补充中间界或线性化引理），在 Zone B 自动安全回退至 Case 3（注入 `Overflow` 错误并保留 `checked_mul`），**绝不产生不安全的检查擦除**。

---

## 4. 算法 4：全图效应行与 ACI 错误并集闭包（Whole-Graph Effect Row & ACI Error Union Closure）

### 4.1 零内部效应标注与 `port` 单点契约

Gift Ω 在模块内部规则中彻底消灭 `perform`、`with Eff` 以及 `! E1 | E2` 错误声明：
- **效应源（Effect Sources）**：仅来源于调用外部 `port`（如 `Db.Read`, `Db.Write`, `Http.Get`, `Clock.Now`, `Durable.Sleep`）；
- **错误源（Error Sources）**：来源于外部 `port` 返回的声明错误、显式 `fail E` 表达式、以及**算法 3 Case 3**在 Zone B 自动推导出的 `Overflow` / `DivByZero`；
- **内部规则**：完全不写效应与错误签名，由编译器对调用图求最小不动点；
- **公开 `port` 边界**：只需声明一次允许的能力与错误契约，作为模块防火墙。

### 4.2 代数结构：作用域效应行与 ACI 错误并集半格

#### 1. 作用域效应行（Scoped Effect Row）
定义效应行 $\rho$ 为 Leijen 风格的行多态结构：
$$\rho ::= \langle \rangle \mid \langle E \mid \rho \rangle \mid \varepsilon$$
在模块内部一阶调用图（无自由行变量逃逸）上，效应行满足交换律与幂等律（对同能力读/写标签合并），退化为有限幂集并半格：
$$\mathcal{L}_{\text{eff}} = (\mathcal{P}(\mathcal{E}_{\text{cap}}),\ \subseteq,\ \cup,\ \emptyset)$$
对于高阶多态规则（如 `map(f, xs)`），其推导签名为：
$$\mathsf{map} : \forall \alpha, \beta, \varepsilon, \upsilon.\ (\alpha \xrightarrow{\varepsilon / \upsilon} \beta) \to \mathsf{Array}\langle\alpha\rangle \xrightarrow{\varepsilon / \upsilon} \mathsf{Array}\langle\beta\rangle$$
自动将回调 $f$ 的效应行变量 $\varepsilon$ 与错误变量 $\upsilon$ 透传至调用点，无需任何人工标注。

#### 2. ACI 错误并集（Associative-Commutative-Idempotent Error Union）
定义错误并集代数 $(\mathcal{P}(\mathcal{E}_{\text{err}}),\ \mid,\ \bot)$，满足严格 **ACI 公理**：
$$
\begin{aligned}
\text{(结合律 Associativity)} &\quad (E_1 \mid E_2) \mid E_3 = E_1 \mid (E_2 \mid E_3) \\
\text{(交换律 Commutativity)} &\quad E_1 \mid E_2 = E_2 \mid E_1 \\
\text{(幂等律 Idempotence)} &\quad E \mid E = E \\
\text{(单位元 Identity)} &\quad E \mid \bot = E \quad (\bot \triangleq \emptyset,\ \text{表示永不失败})
\end{aligned}
$$
在 Rust 2024 后端降级时，每个推导出的规范化有序 ACI 错误集 $\{E_1, \dots, E_k\}$（按类型规范哈希字典序排序）映射为唯一去重的匿名/模块内 `enum __GiftErr_<hash>`，若 $\mathcal{U} = \emptyset$ 则直接消除 `Result` 包装，返回裸值 `T`（零 `Result` 标签开销）。

### 4.3 调用图 SCC 上的最小不动点闭包算法

给定模块内所有规则集合 $V$，构建调用图 $G_{\text{call}} = (V, E_{\text{call}})$（对于通过局部参数传递的高阶函数，先运行 0-CFA 闭包含集分析补充间接调用边）：

1. **Tarjan 强连通分量缩点**：将 $G_{\text{call}}$ 分解为强连通分量有向无环图 $\mathrm{DAG}_{\text{SCC}} = (S_1, S_2, \dots, S_m)$，按**逆拓扑序**（先被调用者、后调用者）排列。
2. **单调数据流传递方程**：对每个规则 $f \in V$，定义传递算子 $\mathcal{F}$：
   $$
   \begin{aligned}
   \mathrm{Eff}^{(k+1)}(f) &= \mathrm{Eff}_{\text{local}}(f) \cup \bigcup_{(f \to g, H) \in E_{\text{call}}} \big(\mathrm{Eff}^{(k)}(g) \setminus \mathrm{HandledEff}(H)\big) \\
   \mathrm{Err}^{(k+1)}(f) &= \Big(\mathrm{Err}_{\text{local}}(f) \cup \mathrm{Err}_{\text{arith}}(f) \cup \bigcup_{(f \to g, H) \in E_{\text{call}}} \mathrm{Err}^{(k)}(g)\Big) \setminus \mathrm{HandledErr}(f)
   \end{aligned}
   $$
   其中：
   - $\mathrm{Eff}_{\text{local}}(f)$ 为 $f$ 直接调用的外部 `port` 能力集合；
   - $\mathrm{Err}_{\text{arith}}(f)$ 为算法 3 Case 3 注入的算术错误（`Overflow` / `DivByZero`）；
   - $\mathrm{HandledErr}(f)$ 为 $f$ 中 `on_err` / `match` 分支已穷尽捕获并恢复的错误变体集合。
3. **SCC 内 Kleene 迭代**：
   - 若 $|S_i| = 1$ 且无自环（非递归规则）：**单趟 $O(1)$ 计算即收敛**；
   - 若 $|S_i| > 1$ 或有自环（相互递归规则）：使用 64-bit 位向量（BitSet）在 $S_i$ 内部迭代直至 $\mathrm{Eff}^{(k+1)} = \mathrm{Eff}^{(k)}$ 且 $\mathrm{Err}^{(k+1)} = \mathrm{Err}^{(k)}$；
   - **递归效应行检查**：在高阶行变量合一阶段强制执行 occurs-check，若出现 $\varepsilon \doteq \langle E \mid \varepsilon \rangle$ 则报错 `E_RECURSIVE_EFFECT_ROW`。
4. **边界与区域校验（Boundary & Zone Containment）**：
   - 若 $f$ 为公开 `port`：强制验证 $\mathrm{Eff}^*(f) \subseteq \mathrm{DeclEff}(f)$ 且 $\mathrm{Err}^*(f) \subseteq \mathrm{DeclErr}(f)$，违者精准报告缺失的效应/错误来源调用链；
   - 若 $f$ 标记为 Zone A（`core_m0`）：强制验证 $\mathrm{Eff}^*(f) = \emptyset$（绝对纯函数，零 IO/持久效应）。

### 4.4 正确性、复杂度与可判定性边界

- **定理 4.1（最小不动点存在性、唯一性与单调收敛）**：有限集合上的幂集格 $\mathcal{L}_{\text{eff}} \times \mathcal{L}_{\text{err}}$ 具有有限高度 $H = |\mathcal{E}_{\text{cap}}| + |\mathcal{E}_{\text{err}}|$，且 $\mathcal{F}$ 在每条非捕获边上单调递增（捕获集 $\mathrm{Handled}$ 在语法上固定不变）。由 Knaster-Tarski 不动点定理，存在唯一最小不动点 $(\mathrm{Eff}^*, \mathrm{Err}^*)$，且 Kleene 迭代必在有限步内终止。
- **复杂度边界**：
  - **一阶调用图（含递归）**：Tarjan SCC 为 $O(|V| + |E|)$；使用位向量按逆拓扑序求解，每个 SCC 内部在最坏情况下收敛不超过 $O(|S_i| \cdot |E_{S_i}|)$，但采用工作表算法（Worklist）且利用位向量字长 $W=64$ 并行按位或，实际总复杂度为：
    $$O\Big((|V| + |E_{\text{call}}|) \cdot \Big\lceil \frac{|\mathcal{E}_{\text{cap}}| + |\mathcal{E}_{\text{err}}|}{64} \Big\rceil\Big)$$
  - **含高阶闭包的 0-CFA 扩展**：最坏多项式时间 $O(|V|^3)$（立方复杂度来自标准集合约束求解）。
- **可判定性边界**：
  - 一阶调用图与无递归行的多态效应推理**完全可判定**；
  - 对于带高阶函数值与动态分支的程序，判断某效应在运行时是否**真正被触发**（精确可达效应集）由 Rice 定理知**不可判定**；算法 4 通过路径不敏感/0-CFA 计算出**声音过近似（Sound Over-Approximation）**：凡运行时可能触发的效应或错误必定包含在 $(\mathrm{Eff}^*, \mathrm{Err}^*)$ 中，绝无漏报。

---

## 5. 算法 5：隐式数据依赖自动并发与零着色 CPS 降级（Implicit Data-Dependence Auto-Concurrency & Zero-Coloring CPS）

### 5.1 核心洞察：控制流是实现细节，依赖图才是语义

在 Gift Ω 中，人类只需像写同步顺序代码一样书写业务逻辑（无 `async`/`await`、无 `Future`、无手动 `join!`/`spawn`）。基于 Gift Ω 的**值语义（MVS-2A，无共享可变别名）**与**算法 4 推导出的精确静态读写效应**，编译器自动构建**效应标注程序依赖图（Effect-Annotated PDG）**，将代码按语义本质自动分流到三种最优执行模型。

### 5.2 静态读写效应与 Bernstein 依赖 DAG 构建

将规则体先降级为 A-Normal Form（ANF）的 SSA 序列 $s_1; s_2; \dots; s_n$。由算法 4 为每个原子语句节点 $u$ 赋予静态效应摘要：
$$\mathsf{Summary}(u) = \big(\mathrm{Pure}(u),\ \mathrm{R}(u),\ \mathrm{W}(u),\ \mathrm{PortRO}(u),\ \mathrm{OrderedIO}(u),\ \mathrm{Suspends}(u)\big)$$
其中 $\mathrm{R}(u), \mathrm{W}(u)$ 为访问的资源/状态槽位路径集合，$\mathrm{PortRO}(u)$ 表示标注为只读幂等的外部 `port` 调用，$\mathrm{OrderedIO}(u)$ 表示具有外部可见顺序副作用的写/发送调用，$\mathrm{Suspends}(u)$ 表示可能挂起或持久等待的效应（网络 I/O、定时器、数据库事务、Durable 节点）。

在任意基本块内，构建有向无环依赖图 $G_{\text{dep}} = (V_{\text{stmt}}, E_{\text{data}} \cup E_{\text{eff}} \cup E_{\text{ctrl}})$：
1. **真数据依赖边（RAW）**：$(u, v) \in E_{\text{data}}$ 当且仅当 $u$ 定义的 SSA 变量 $x$ 被 $v$ 使用；
2. **Bernstein 效应冲突边**：对满足词法序 $u \prec_{\text{lex}} v$ 的节点，$(u, v) \in E_{\text{eff}}$ 当且仅当满足以下任一冲突条件：
   $$
   \mathrm{Conflict}(u, v) \iff
   \underbrace{(\mathrm{W}(u) \cap \mathrm{R}(v) \neq \emptyset)}_{\text{RAW 效应}} \lor
   \underbrace{(\mathrm{R}(u) \cap \mathrm{W}(v) \neq \emptyset)}_{\text{WAR 效应}} \lor
   \underbrace{(\mathrm{W}(u) \cap \mathrm{W}(v) \neq \emptyset)}_{\text{WAW 效应}} \lor
   \underbrace{(\mathrm{OrderedIO}(u) \land \mathrm{OrderedIO}(v))}_{\text{外部顺序效应保序}}
   $$
3. **控制依赖边**：$(u, v) \in E_{\text{ctrl}}$ 当 $u$ 为支配 $v$ 的 `when` 守卫或 `match` 判别式，或 $u$ 可能产生未局部捕获的错误（若需严格保留首错短路语义；详见 5.3 变换 5B 的确定性归约规则）。

### 5.3 三重自动降级变换（Three-Tier Automatic Lowering）

#### 变换 5A：纯管线自动融合 $\to$ Zone A `BoundedFold`（零中间分配）
- **触发条件**：子图 $P \subseteq G_{\text{dep}}$ 中所有节点满足 $\mathrm{Pure}(u) = \mathsf{true}$（即 $\mathrm{Eff}^*(u) = \emptyset$），且构成集合算子链（如 `xs |> filter(p) |> map(f) |> fold(init, g)`）。
- **代数融合规则（Short-Cut Deforestation）**：
  $$\mathsf{fold}(g, z,\ \mathsf{map}(f,\ \mathsf{filter}(p,\ xs))) \;\leadsto\; \mathsf{BoundedFold}\Big(xs,\ z,\ \lambda(acc, x).\ \mathbf{if}\ p(x)\ \mathbf{then}\ g(acc, f(x))\ \mathbf{else}\ acc\Big)$$
- **编译结果**：完全消除所有中间 `Vec` / 迭代器堆分配，降级为 Zone A `M0-ANF` 允许的静态有界单趟 `for` 循环，满足零分配与确定性终结性。

#### 变换 5B：独立只读 `port` 调用自动并发 $\to$ 结构化 Nursery 取消
- **触发条件**：在 $G_{\text{dep}}$ 的同一控制支配层中，存在极大反链（Maximal Antichain）$A = \{u_1, u_2, \dots, u_k\}$（$k \ge 2$），使得：
  1. $\forall i \in [1, k],\ \mathrm{PortRO}(u_i) = \mathsf{true} \land \mathrm{W}(u_i) = \emptyset$；
  2. $\forall i \neq j,\ (u_i, u_j) \notin E_{\text{data}}^+ \cup E_{\text{eff}}^+$（彼此既无数据依赖，也无效应冲突）。
- **自动降级目标（Structured Nursery Scope）**：
  编译器自动将 $A$ 包装为结构化并发作用域 `Nursery::scope`（禁止孤儿任务逃逸出作用域）：
  - **并发发射**：$u_1, \dots, u_k$ 并发提交至调度器（在 DST 确定性仿真模式下按确定性虚拟时钟伪并发调度）；
  - **错误短路与结构化取消**：若任一 $u_i$ 返回错误 $e \in \mathcal{U}$，Nursery 立即向所有仍在执行的同级任务 $u_j$ 发送 `CancelSignal`（通过 Timed Affine MPST 有限超时通道回收，零泄漏）；
  - **词法序确定性结果归约**：若所有任务均成功，按原源代码词法序 $(r_1, \dots, r_k)$ 绑定回后续 SSA 节点；若多个任务同时失败，按**原源代码最先词法序**选取主导错误（保证并发不引入非确定性错误抖动，严格等价于串行语义）。

#### 变换 5C：跨挂起/持久化步骤自动降级 $\to$ `PersistedCps<S>`（零 `async`/`await` 着色）
- **触发条件**：由算法 4 判定规则 $f$ 满足 $\mathrm{Suspends}(\mathrm{Eff}^*(f)) = \mathsf{true}$（例如传递调用了网络 `port`、定时器或 `Durable` 持久化步）。
  - 若 $\mathrm{Suspends}(\mathrm{Eff}^*(f)) = \mathsf{false}$：编译为**普通同步 Rust 函数**，零状态机开销、零栈帧堆化；
  - 若 $\mathrm{Suspends}(\mathrm{Eff}^*(f)) = \mathsf{true}$：编译器自动执行 **CPS 状态机降级**，人类全程无需书写 `async` / `await`：
    1. **挂起点识别**：标记所有直接或间接包含挂起效应的调用点 $p_1, \dots, p_m$，在每个挂起点 $p_i$ 处将基本块切分为挂起前块与恢复块 $b_{\text{res}}(p_i)$；
    2. **最小活跃跨帧集合计算**：在 SSA CFG 上运行标准后向活性分析（Backward Liveness Analysis），计算跨越挂起点 $p_i$ 必须持久保存的最小局部变量集：
       $$\mathrm{frame\_locals}(p_i) = \mathrm{live\_in}^*\big(b_{\text{res}}(p_i)\big) \setminus \{ r_{p_i} \}$$
       （其中 $r_{p_i}$ 为挂起恢复后由运行时注入的返回值）；
    3. **扁平 Trampoline 状态机生成**：
       - 为规则生成 `enum Frame_<f> { Start(..), Wait_1 { locals, child: CalleeFrame }, ..., Done }`，所有非递归子状态机**直接内联（Zero-Heap Inline）**，仅在 Tarjan SCC 递归调用环上自动插入 `Box<CalleeFrame>` 打破无限类型大小；
       - 生成驱动函数 `impl PersistedCps<S> for Frame_<f>`，内部为单一扁平 `loop { match self.__bb { ... } }` 状态转移表，支持零成本暂停、RFC 8949 Deterministic CBOR 序列化快照落盘，以及崩溃后跨进程恢复；
    4. **零函数着色**：高阶多态函数（如 `map(f, xs)`）在单态化（Monomorphization）时，根据实参 $f$ 是否含挂起效应自动实例化为同步循环或 `PersistedCps` 状态机，彻底终结“红蓝函数分裂”。

### 5.4 正确性、复杂度与可判定性边界

- **定理 5.1（可串行化弱双模拟等价性）**：
  1. 对于变换 5A（`BoundedFold` 融合）与变换 5B（满足 Bernstein 无冲突条件与只读 `port` 契约的 `Nursery` 自动并发），并行/融合后的程序与原 Gift Ω 顺序操作语义之间存在**弱双模拟关系（Weak Bisimulation $\approx$）**：对所有终止与错误路径，二者产生完全一致的可观测状态与返回值。
  2. 对于变换 5C（`PersistedCps<S>` 降级），$\mathrm{frame\_locals}(p_i) = \mathrm{live\_in}^*[b_{\text{res}}(p_i)] \setminus \{r_{p_i}\}$ 是**声音且 CFG 最小的（Sound & CFG-Minimal）**状态集合，在任意挂起点崩溃重放（Crash-Recovery）下与无崩溃顺序执行弱双模拟等价。
- **复杂度边界**：
  - **PDG/DAG 构建与反链提取**：在单函数基本块内（语句数 $n$、效应位宽 $k$），构建依赖边为 $O(n^2 \cdot \lceil k/64 \rceil)$；极大独立反链调度采用贪心层级拓扑排序（ASAP Level Scheduling），复杂度为 $O(n + |E_{\text{dep}}|)$；
  - **纯管线融合（5A）**：单趟 AST 模式重写，线性时间 $O(|AST|)$；
  - **`PersistedCps<S>` 活性分析与状态机生成（5C）**：标准位向量后向数据流分析，$O(|B| \cdot |E_{\text{cfg}}| \cdot \lceil |Vars|/64 \rceil)$（多项式时间，实务中近线性）。
- **可判定性边界**：
  - 精确判定两个任意指针表达式是否指向同一内存地址（精确 May-Alias），或判定两个黑盒外部服务调用是否存在未声明的远端共享副作用，在理论上**不可判定**（Landi 1992；外部世界不可观测）。
  - Gift Ω 通过**值语义 + 契约声音性（Contract-Soundness）**划清边界：
    1. 模块内数据无共享可变引用（MVS-2A 值语义），彻底消除了指针别名不可判定性；
    2. 外部 `port` 默认视为具有 `OrderedIO` 冲突（**严禁自动并发重排**），仅当 `port` 显式声明 `@readonly` 契约时才允许变换 5B 自动并发。因此编译器绝不会因猜测而错误并发有副作用的外部操作。

---

## 6. 五大算法复杂度与可判定性全景矩阵（Master Complexity & Decidability Matrix）

| 算法模块 | 形式化输入 $\to$ 输出 | 典型复杂度 | 最坏理论复杂度 | 可判定性边界（Theoretical Boundary） | 不可判定 / 超预算时的 Fail-Closed 降级策略 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **Alg 1**：双向 HM + 精化/洞推理 | $\Gamma, e \to (\tau, \Phi, \mathcal{H})$ | $O(N \cdot \alpha(N))$（单模块 SCC 内准线性） | **EXPTIME-complete**（病态嵌套 `let`-多态） | 无标注 System F 与多态递归**不可判定**；约束至单态递归 + 显式 `port` 边界后**完全可判定** | 拦截无标注多态递归（`E-TYP-POLY-RECURSION`）；`port` 强制显式 `GFI1` 契约；`decide` 洞永远合成快照不崩溃 |
| **Alg 2**：最优位宽与机器表示合成 | $(\tau, \text{Laws}, \text{CFG}) \to ([L, U], \mathcal{R})$ | $O(|V| \cdot |E|)$（近线性） | $O(|V| \cdot |E| \cdot |T|)$（有限阈值多项式时间） | 求理论最紧精确值域**不可判定**（Rice 定理）；有限阈值加宽过近似**完全可判定且必终止** | 无法收敛有界区间时：Zone A 报错 `E-REP-UNBOUNDED-INT` 要求补充 `always` 界；Zone B 自动降级为托管 `BigInt` |
| **Alg 3**：Flow-SMT 算术证明与擦除 | $(\Pi_\ell, \oplus, [L_T, U_T]) \to \{\text{Cert}, \text{Err}, \text{Lift}\}$ | Tier 0: $O(1)$<br>Tier 1: $<5\text{ms}$<br>Tier 2: $3\text{–}8\text{ms}$ | Tier 1: $O(|V||E|)$ / 256-conf<br>Tier 2 (`QF_LIA`): **NP-complete** | `QF_IDL` / `QF_LIA` **完全可判定**；非线性整数 `QF_NIA` **不可判定**（Hilbert 第十问题） | Zone A：编译期报错 + 校验过的最小反例 + `MachineApplicable` `when` 守卫修复；Zone B：自动注入 `Overflow`/`DivByZero` 并保留 `checked_*` |
| **Alg 4**：全图效应行与 ACI 错误闭包 | $(G_{\text{call}}, \text{PortEff}, \text{Err}_{\text{arith}}) \to (\mathrm{Eff}^*, \mathrm{Err}^*)$ | $O((|V|+|E|) \cdot \lceil |\mathcal{E}|/64 \rceil)$（位向量准线性） | 一阶：多项式<br>高阶 0-CFA：$O(|V|^3)$ | 一阶与无递归行多态**完全可判定**；精确动态可达效应集**不可判定**（Rice 定理） | 严禁递归效应行（`E_RECURSIVE_EFFECT_ROW`）；高阶调用采用声音过近似（0-CFA），确保绝不漏报效应/错误 |
| **Alg 5**：依赖自动并发与零着色 CPS | $(G_{\text{dep}}, \mathrm{Eff}^*) \to (\text{Fold} \mid \text{Nursery} \mid \text{PersistedCps})$ | $O(|V| + |E|)$（单函数近线性） | PDG: $O(n^2 \cdot \lceil k/64 \rceil)$<br>CPS 活性: $O(|B||E|\lceil |Vars|/64 \rceil)$ | 任意指针别名与黑盒远端副作用**不可判定**；值语义 + 契约驱动依赖图**完全可判定** | 外部 `port` 默认保序（`OrderedIO`），仅对显式 `@readonly` 反链自动并发；递归状态机环自动 `Box` 打破无限尺寸 |

### 6.1 端到端不动点与增量编译闭环（End-to-End Convergence & Incremental Cutoff）

1. **阶段单调无环性**：五大算法之间构成严格有向无环管线（$\text{Alg 1} \to \text{Alg 2} \to \text{Alg 3} \to \text{Alg 4} \to \text{Alg 5}$），其中仅 $\text{Alg 2}$ 与 $\text{Alg 3}$ 之间存在有界单向精化反馈（最多 1 轮 Tier 1 `QF_IDL` 索引上界回传），因此**整个编译器计算引擎保证在多项式轮次内确定性终止，不存在跨阶段发散震荡**。
2. **Salsa 2022 跨模块早停**：由于所有公开 `port` 均在 `GFI1` 接口防火墙上显式锁定类型、精确线缆位宽、效应能力与错误契约，修改任意模块内部 `rule` 的实现体（即使改变了内部推断出的位宽、擦除状态或内部并发结构）**绝不触发下游模块的重新推理或重新验证**，从而在保持“模块内部零控制”的同时，完整保留了百万行级工程的毫秒级增量编译能力。
