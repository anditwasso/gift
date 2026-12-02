> **语言**: [English](../../../../spec/01_FORMAL_TYPE_AND_EFFECT_SYSTEM.md) | **简体中文**
> *注：本文为英文规范性原件的非规范性简体中文参考译本；如有语义歧义，一律以英文规范性原件为准。*

# Gift Core v1.0 — 形式化类型与效应系统（$\lambda_{\text{GUA}}$）

> **非规范性中文参考译本**：本文件对应规范性英文原件 [`spec/01_FORMAL_TYPE_AND_EFFECT_SYSTEM.md`](../../../../spec/01_FORMAL_TYPE_AND_EFFECT_SYSTEM.md)。如存在表述差异，以规范性英文原件为准。

| 字段 | 值 |
| :--- | :--- |
| **文档编号** | `GIFT-SPEC-01-TYPES` |
| **版本** | `Gift Core v1.0` |
| **状态** | `Normative` |
| **规范用语** | 关键词 `MUST`、`MUST NOT`、`REQUIRED`、`SHALL`、`SHALL NOT`、`SHOULD`、`SHOULD NOT` 与 `MAY` 按 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 和 [RFC 8174](https://datatracker.ietf.org/doc/html/rfc8174) 解释。 |

## 1. 适用范围与基础架构

本规范定义了 **Gift Core v1.0** 的静态语义。所有表层语法均确定性地去糖（desugar）为 **$\lambda_{\text{GUA}}$（Gift Unified Algebra）** —— 一种在模式纪元（schema epochs）、代数效应（Algebraic Effects）行以及双重机密性/隐私污点格上建立索引的量化依赖 Call-by-Push-Value（CBPV）演算（Levy, *Call-By-Push-Value*, 2003; Orchard, Liepelt & Eades, ICFP 2019; Atkey, LICS 2018）。

### 1.1 4+1 最小正交基

Gift Core v1.0 的每一项静态机制都必须（MUST）归约到以下 **4+1 不可约正交基**：

$$\mathbf{Basis}(\lambda_{\text{GUA}}) \;=\; \mathcal{Q}_{\text{comonad}} \;\perp\; \mathcal{I}_{\text{Oct}} \;\perp\; \mathcal{E}_{(\le_k, \le_t)} \;\perp\; \mathcal{T}_{\text{epoch}} \;\oplus\; \mathbf{Ref}_{\mathcal{K}, \pi}$$

| 基轴 | 变性 / 角色 | 数学结构 | 核心职责 |
| :--- | :--- | :--- | :--- |
| **$\mathcal{Q}_{\text{comonad}}$** | 逆变资源量化 | 4 元有序半环 $\mathcal{Q}_4 = \{0, 1, \mathbf{a}, \omega\}$ 上的量化指数余单子 $\Box_q A$ | 统一基数、重数（$0$ 擦除、$1$ 严格线性、$\mathbf{a}$ 仿射 $0..1$、$\omega$ 无限制）、唯一性与资源预算（`within`）。 |
| **$\mathcal{I}_{\text{Oct}}$** | 协变索引精化 | 升级格：`ClosedInterval` $\to$ 紧凑八角形（$\pm x \pm y \le c$, $W_{\max}=16$；Miné, HOSC 2006）$\to$ $n \ge 3$ Karr 仿射 $\otimes$ 模板多面体 + `QF_IDL` + 2-Rule ADT + 统一量纲单位群 $\mathcal{U} = \mathbb{Z}^7 \times \mathbb{Z}^{(\mathcal{N})}$ | 精化类型 $\{v : B \mid \phi\}$、容器长度、切片边界（$0 \le i < \mathrm{len}(a)$）、$N$ 元守恒收窄、溢出擦除与 SI/货币量纲分析（`unit`）。 |
| **$\mathcal{E}_{(\le_k, \le_t)}$** | 协变效应与真值双格 | Belnap 四值双格 $\mathcal{B}_4 = (\{\bot, \mathbf{f}, \mathbf{t}, \top\}, \le_k, \le_t)$（Belnap, 1977）上的一阶效应/错误行 $\varepsilon = (\rho_{\text{port}}, \rho_{\text{err}})$ | 代数 `port` 效应、四态 `Outcome4` 四态结果模型半格、结构化并发以及显式过约束/欠约束契约诊断。 |
| **$\mathcal{T}_{\text{epoch}}$** | 纪元索引纤维化基 | 为线协议模式与持久化状态机编索的离散单调偏序集 $(\mathbb{N}, \le)$ | 永久线协议字段标签（`#N`）、墓碑（`#k: _`）与纪元索引透镜（`EpochLens<V1, V2>`）。 |
| **$\mathbf{Ref}_{\mathcal{K}, \pi}$** | 元层精化与投影 | 证明证据格 $\mathcal{K} = (\text{Trust} < \text{Dst} < \text{Proven})$、信任区偏序 $Z_A <: Z_B <: Z_C$、双重污点格 $\mathcal{L}_{\text{taint}} = \mathcal{L}_{\text{CT}} \times \mathcal{L}_{\text{PHI}}$ 与确定性源码投影 $\pi$（`GFTSPAN1`） | 信任区隔离、防洗白证据复合、Wall-2 证书检查（`GFC3-v1 Raw`）、常量时间与隐私污点隔离以及可观测性对称性。 |

### 1.2 证明保证分类法（T0–T3）

为在规范与机械化产物间保持严格的术语保真度，本规范中的所有形式化声明均遵循四层保证分类法：

- **T0（常量 / 模式一致性）**：对规范与实现之间的线协议常量、标签与位掩码进行的机械字节级核验。
- **T1（抽象机械化模型）**：在抽象语义模型之上构建的独立机械化证明（如 Lean 4），用于确立设计一致性。T1 证明**不**确立实现精化。
- **T2（独立证书检查 / 转译验证）**：每次编译导出由独立可信检查器验证的机器可检证书（`GFC3-v1 Raw`）（Wall 2；参见 Pnueli, Siegel & Singerman, TACAS 1998; Necula, PLDI 2000）。
- **T3（认证实现精化）**：将可执行编译器/验证器代码或生成的机器码与源码语义相连的端到端机械化语义精化（例如通过 Charon/Aeneas 提取；Ho & Protzenko, ICFP 2022，或 CompCert 风格的已验证编译；Leroy, CACM 2009）。

## 2. 核心语法、封闭 `GiftTy` 全集与代数结构

### 2.1 $\lambda_{\text{GUA}}$ 的抽象语法

遵循 CBPV，类型划分为**值类型** $A, B$ 与**计算类型** $\underline{C}$，项划分为**值** $V$ 与**计算** $M$：

```bnf
(* Grades & Resource Semiring Q_4 *)
q ::= 0 | 1 | a | ω | q1 + q2 | q1 · q2 | q1 ⊔ q2 | Φ(ι)

(* Index Terms I_Oct & Constraints φ *)
ι ::= n | x | ι1 + ι2 | ι1 - ι2 | c · ι | len(V)
φ ::= ⊤ | ⊥ | ±ι1 ± ι2 ≤ c | ι1 = ι2 | ι1 ≠ ι2 | φ1 ∧ φ2

(* Zones, Profiles, Epochs & Dual Taint *)
z ::= Z_A | Z_B | Z_C
t ::= n ∈ ℕ
τ_taint ::= (pc_ct ∈ 𝔹, π_phi ∈ {Public, Regulated})

(* Effects & Error Rows E *)
ε ::= ∅ | ⟨ℓ : A ⇝ B⟩ | ε1 ∪ ε2 | ρ

(* Value Types A, B *)
A, B ::= Unit | Never | LinearToken(id)
       | Bool | I_w | U_w | F_32 | F_64
       | Q26_6 | ScaledI64<S> | Decimal<P, S> | Q63_64 | Qty<B, u>
       | { v : B | φ }                        (* Octagonal refinement *)
       | □_q A                                (* Graded resource comonad *)
       | U_z C                                (* Suspended thunk in zone z *)
       | Σ(x :_q A). B                        (* Dependent pair *)
       | Array<A, ι> | Slice<A, ι> | StrUtf8  (* Indexed containers & UTF-8 *)
       | Tuple(A_1, ..., A_n)                 (* Structural product *)
       | Adt_t(c_1: A_1, ..., c_k: A_k)       (* Epoch-indexed Struct/Enum *)
       | Option<A> | Outcome4<A, E>           (* Optionality vs 4-way outcome *)
       | View<A> | FrozenView<A>              (* Scoped read-only views *)
       | BufLease<S, ι> | PortObj<P>          (* Linear I/O lease & port object *)
       | Secret<A> | PrivacyPhi<A>            (* Dual taint modalities *)
       | Untrusted<A> | PtrInt                (* Ingress taint & Zone C pointer *)

(* Computation Types C *)
C ::= F_{ε, t} A                              (* Returner producing A with effects ε at epoch t *)
    | Π(x :_q A). C                           (* Dependent function computation *)
    | C_1 & C_2                               (* Lazy product / port dispatch *)

(* Values V *)
V ::= x | () | lit | box_q(V) | thunk(M) | (V_1, V_2) | inj_i(V) | pack(ι, V)

(* Computations M *)
M ::= return V | force V | λ(x :_q A). M | M V
    | let x = M_1 in M_2 | let box_q(x) = V in M
    | match V { c_i(x_i) => M_i }
    | perform ℓ(V) | handle M with H
    | within B_res { M }                      (* Resource/cost budget scope *)
    | expose_scoped(V, λp. M)                 (* Built-in Rank-2 Secret scope *)
    | migrate_{t1 → t2}(L, V)                 (* EpochLens migration *)
```

### 2.2 封闭 `GiftTy` 代数全集（7 个互斥分层）

编译器 IR（`GiftTy`）与类型检查器中的每个静态类型都必须（MUST）栖居于以下七个互斥且完备（MECE）分层中的**恰好一个**，并具备从单态表层/推导类型到 `GiftTy` 的全定义规范降级态射。同一语义类型的重复表示（例如与 `Outcome4<T, E>` 并存的 `GenericInst("Outcome4", [T, E])`，或与 `ByteSlice` 并存的 `GenericInst("Slice", [U8])`）必须（MUST）在判等、哈希或单态化之前规范化。

| 分层 | 精确变体（两两互斥） | 内部 vs. `GFABI1` 布局与区域规则 |
| :--- | :--- | :--- |
| **1. 零大小与底类型** | `Unit`（`ZstImmortal`）、`Never`（`!`、空类型）、`LinearToken(id)`（`ZstLinear`） | 内部：`0B`。`GFABI1`：`Unit` 具化为 `1B 0x00`（`ScalarU8`，在 `GFCBOR1` 中为 `0xF6`）；`LinearToken` 跨 `GFABI1` 必须（MUST）被拒绝（`E-ABI-LINEAR-ZST-FORBIDDEN`）。 |
| **2. 定宽原语** | `Bool`（`1B`）、`Int(Sign, Width)`（`I8..I128`、`U8..U128`）、`Float(Width)`（`F32Total`、`F64Total`） | 2 的幂次大小/对齐；禁止 `usize`/`isize`/`f16`/`f128`。在默认 `profile-core` 下，$Z_A$/$Z_B$ 中禁止 `F32Total`/`F64Total`（`E-ZONE-BOUNDARY`）；在 `profile-compute` 下允许，采用 IEEE 754-2019 RNE、规范 qNaN 与 `CORE-MATH`。 |
| **3. 精确定点与量纲** | `Q26_6`（`4B, align 4`）、`ScaledI64<S>`（`8B, align 8`）、`Decimal<P, S>`（`16B, align 8`）、`Q63_64`（`16B, align 8`）、`Qty<B, u>` | `Decimal<P, S>`（简写 `Decimal<S> ≡ Decimal<38, S>`）必须（MUST）满足 $1 \le P \le 38$ 且 $0 \le S \le \min(P, 18)$，其 `GFABI1` 表示为 `{ lo: u64, hi: i64 }`（`align 8`）。`Qty<B, u>` 对 `B` 布局透明（`0B` 单位开销）。 |
| **4. 视图与胖指针** | `StrUtf8`、`Slice<A, ι>`（将 `ByteSlice ≡ Slice<U8>` 规范化）、`View<A>`、`FrozenView<A>` | `StrUtf8` 与 `Slice`：`16B` `FatPtr2x64` `{ ptr, len }`。`View<A>`/`FrozenView<A>`：当 `A` 定长时为 `8B` `Ptr64`，当 `A` 不定长（`StrUtf8`/`Slice`）时为 `16B` `FatPtr2x64`。禁止对 `StrUtf8` 进行原始字节切片（`E-STR-RAW-SLICE`）。 |
| **5. 代数复合类型** | `FixedArray<A, ι>`、`Tuple`、名义 `Struct`、名义带标签 `Enum`、`Option<T>`、`Outcome4<T, E>` | `Option<T>` 是独立的 2 变体值级枚举（`None \| Some(T)`，内部生态位折叠；`GFABI1` 下为 `{ tag: U8, pad, payload }`）。`Outcome4<T, E>` 是独立的 4 变体计算半格（`GFABI1` 下为 `24B`）。`Option<T>` 通过 `.ok_or_unit()` 或 `?` 显式提升为 `Outcome4<T, Unit>`，绝不通过布局别名。 |
| **6. 模态与边界** | `Secret<A>`、`PrivacyPhi<A>`、`Untrusted<A>`、`BufLease<S, ι>`、`PtrInt`、`PortObj<P>` | `Secret<A>`：仅限 CT，禁止跨越 `GFABI1`（`E-ABI-SECRET-EXPORT`）。`PrivacyPhi<A>`：隐私受控，与 `G_CT` 正交。`PtrInt`：仅限 $Z_C$（`8B`，在 $Z_C$ 之外触发 `E-ZONE-PTRINT-FORBIDDEN`）。`PortObj<P>`：`16B` `{ data, vtable }`。 |
| **7. 计算、类型变量与毒化** | `Fn(A) ->_{ε} R`、`GenericParam(id)`（仅单态化前）、`Ty::Error`（仅降级前毒化） | `Fn`：`8B` 函数指针（非捕获）或闭包环境结构体。`GenericParam` 携带三值 Zone A 合法性 `{Legal, Illegal, ConditionalOnParams}`。`Ty::Error` 在推导期间具有吸收性（`unify`/`subtype` 成功、`CapMask::TOP`、级 `1`）以防止级联错误，且在 IR/代码生成发射前必须（MUST）不存在。 |

**统一自由阿贝尔单位群（$\mathcal{U}$）**：`Qty<B, u>` 中的每个单位标签 $u$ 均为 $(d, \nu) \in \mathbb{Z}^7 \times \mathbb{Z}^{(\mathcal{N})}$ 的元素，其中 $d \in [-128, 127]^7$ 为受检 SI 指数向量，$\nu : \mathcal{N} \to \mathbb{Z} \setminus \{0\}$ 为名义原子（ISO-4217 货币码 `Currency([u8; 3])` 与 `Custom(u64)`）上的规范稀疏映射。加减法要求 $(d_1, \nu_1) = (d_2, \nu_2)$；乘法逐分量相加指数（裁剪零项），除法相减指数，乘方按 $k$ 缩放，从而支持 `USD / EUR`、`USD / s` 与 `USD / kg` 等复合量纲。

**MECE 定点舍入模式**：所有定点转换（`Decimal<P, S>`、`ScaledI64<S>`、`Q26_6`、`Q63_64`）必须（MUST）区分六种互斥舍入模式：`Trunc`（向 $0$）、`Floor`（向 $-\infty$）、`Ceil`（向 $+\infty$）、`HalfEven`（四舍六入五成双）、`HalfAwayFromZero`（五入远离 $0$，如 $-1.5 \to -2$）与 `HalfUp`（数学上五向 $+\infty$，如 $-1.5 \to -1$）。

**ABI 健全的单态化 `ShapeKey`**：在去重单态实例时，`ShapeKey` 必须（MUST）区分寄存器类（`I64_GPR`、`U64_GPR`、`F64_FP` 绝不可合并）、ZST 类（`ZST_IMMORTAL` vs. `ZST_NEVER` vs. `ZST_LINEAR`）、指针宽度（`THIN_PTR_64` vs. `FAT_PTR_2X64`）以及密码学污点（`Secret<T>` 与 `View<Secret<T>>` 上必须保留 `CT(...)`）。

### 2.3 资源量化半环 $\mathcal{Q}_4 = \{0, 1, \mathbf{a}, \omega\}$

资源重数载体是 **4 元偏序半环** $\mathcal{Q}_4 = \{0, 1, \mathbf{a}, \omega\}$，在与 AARA 耦合时扩展为非负代价势能 $\mathbb{Q}_{\ge 0}$（见 `02_OPERATIONAL_AND_COST_SEMANTICS.md`）。实现绝不可（MUST NOT）将 $\mathcal{Q}_4$ 坍缩为三元全序 $\{0 < 1 < \omega\}$：

- **纯使用级（`{0, 1, ω}`）vs. 仿射槽级（`a`）**：
  - `$0$`（擦除 / 幽灵）：零运行时消耗；执行前擦除。
  - `$1$`（严格线性）：在每条控制流路径上**恰好消耗一次**。
  - `$\omega$`（无限制）：消耗零次、一次或多次。
  - `$\mathbf{a}$`（仿射 $0..1$）：**至多消耗一次**（可变或可选槽位状态）。关键在于，$0$ 与 $1$ **不可比较**（$0 \not\sqsubseteq 1$，$1 \not\sqsubseteq 0$），它们在互斥控制流分支上的最小上界为 $\mathbf{a}$（$0 \sqcup 1 = \mathbf{a}$）。

| 偏序 $\sqsubseteq$ | $0$ | $1$ | $\mathbf{a}$ | $\omega$ | | 并 $\sqcup$（分支） | $0$ | $1$ | $\mathbf{a}$ | $\omega$ | | 加 $+$（顺序） | $0$ | $1$ | $\mathbf{a}$ | $\omega$ | | 乘 $\cdot$（嵌套） | $0$ | $1$ | $\mathbf{a}$ | $\omega$ |
| :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| **$0$** | `T` | `F` | `T` | `T` | | **$0$** | $0$ | $\mathbf{a}$ | $\mathbf{a}$ | $\omega$ | | **$0$** | $0$ | $1$ | $\mathbf{a}$ | $\omega$ | | **$0$** | $0$ | $0$ | $0$ | $0$ |
| **$1$** | `F` | `T` | `T` | `T` | | **$1$** | $\mathbf{a}$ | $1$ | $\mathbf{a}$ | $\omega$ | | **$1$** | $1$ | $\omega$ | $\omega$ | $\omega$ | | **$1$** | $0$ | $1$ | $\mathbf{a}$ | $\omega$ |
| **$\mathbf{a}$** | `F` | `F` | `T` | `T` | | **$\mathbf{a}$** | $\mathbf{a}$ | $\mathbf{a}$ | $\mathbf{a}$ | $\omega$ | | **$\mathbf{a}$** | $\mathbf{a}$ | $\omega$ | $\omega$ | $\omega$ | | **$\mathbf{a}$** | $0$ | $\mathbf{a}$ | $\mathbf{a}$ | $\omega$ |
| **$\omega$** | `F` | `F` | `F` | `T` | | **$\omega$** | $\omega$ | $\omega$ | $\omega$ | $\omega$ | | **$\omega$** | $\omega$ | $\omega$ | $\omega$ | $\omega$ | | **$\omega$** | $0$ | $\omega$ | $\omega$ | $\omega$ |

**对称分支合并与线性守恒强制**：
1. 合并互斥分支上下文 $\Gamma_{\text{then}}$ 与 $\Gamma_{\text{else}}$ 时，任一分支中缺席的变量在该分支中默认为级 $0$，从而得到 $q_{\text{merged}}(x) = q_{\text{then}}(x) \sqcup q_{\text{else}}(x)$。
2. 对每个严格线性绑定（`Box_1` / `BufLease` / `ZstLinear`），无论是函数参数还是局部绑定：
   - 合并级 `0` 必须（MUST）以 `E-MEM-LINEAR-EARLY-EXIT` 拒绝。
   - 合并级 `a`（单分支分裂状态丢弃）或 `ω`（双重使用）必须（MUST）以 `E-MEM-LINEAR-SPLIT-STATE` 拒绝。
3. **处理器栈帧缩放**：在 `handle M with H` 中，若处理器 `H` 以重数 $m \in \{1, \mathbf{a}, \omega\}$ 调用续体 `k`，则跨越挂起点的每个活跃变量 $x :_q A$ 都必须（MUST）满足 $(m \cdot q_{\text{use}}) \sqsubseteq q$；在 $m \in \{\mathbf{a}, \omega\}$ 下捕获 $q = 1$ 线性绑定必须（MUST）以 `E-EFF-LINEAR-MULTISHOT` 拒绝。

**上下文运算**：定型上下文 $\Gamma$ 将变量映射至量化假设 $x :_q A$。上下文加法 $\Gamma_1 +_{\mathcal{Q}} \Gamma_2$ 在匹配类型上逐点定义为 $q_1 + q_2$，标量乘法 $q \cdot \Gamma$ 将 $\Gamma$ 中的每个级乘以 $q$。上下文子使用 $\Gamma' \sqsubseteq \Gamma$ 在级上逐点成立。

**余单子法则**：$\Box_q$ 必须在定义等价下满足量化余单子法则：
1. 余单位（提取）：$\varepsilon_A : \Box_1 A \to A$。
2. 余乘法（拆分）：$\delta_{q,r,A} : \Box_{q \cdot r} A \to \Box_q (\Box_r A)$。
3. 子量化（近似）：$q \sqsubseteq r \implies \mathrm{approx}_{q,r} : \Box_r A \to \Box_q A$。

### 2.4 Belnap 效应双格 $\mathcal{E}_{(\le_k, \le_t)}$ 与 `Outcome4`

每个验证谓词与效应状态观测均栖居于 Belnap 双格 $\mathcal{B}_4 = \{\bot, \mathbf{f}, \mathbf{t}, \top\}$：

- **知识序（$\le_k$）**：$\bot \le_k \mathbf{f} \le_k \top$ 且 $\bot \le_k \mathbf{t} \le_k \top$，配共识 $\otimes$ 与轻信 $\oplus$。
  - $\bot$：未知 / 预算耗尽（`Unknown`，在 `--strict` 下触发故障关闭）。
  - $\mathbf{t}$：已验证可满足 / 已证明。
  - $\mathbf{f}$：已反驳并附带反例。
  - $\top$：过约束 / 空洞矛盾（由 `AntiTautologyWitness` 捕获并通过 MARCO MUS 诊断）。
- **真值序（$\le_t$）**：$\mathbf{f} \le_t \bot \le_t \mathbf{t}$ 且 $\mathbf{f} \le_t \top \le_t \mathbf{t}$，配逻辑交 $\wedge$ 与并 $\vee$。

运行时终止结果构成全序四态半格 **`Outcome4`**：

$$\mathrm{OK}(0) \;\sqsubset\; \mathrm{FAIL}(1) \;\sqsubset\; \mathrm{CANCEL}(2) \;\sqsubset\; \mathrm{HALT}(3)$$

可恢复错误（`T?` 与 `?`）必须（MUST）映射至 $\mathrm{FAIL}(1)$；不可恢复的确定性陷阱（`ArithFault 0x0010..0x0015`）必须（MUST）映射至 $\mathrm{HALT}(3)$。

## 3. 三条规范桥接律

$\mathcal{Q}_{\text{comonad}}$、$\mathcal{I}_{\text{Oct}}$、$\mathcal{E}_{(\le_k, \le_t)}$ 与 $\mathcal{T}_{\text{epoch}}$ 之间的所有跨轴交互都必须（MUST）排他性地通过以下**三条规范桥接律**进行，严禁在这些法则之外进行临时跨轴耦合。

### 3.1 桥接律 1：势能桥（$\Phi : \mathcal{I}_{\text{Oct}} \to \mathcal{Q}_{\text{comonad}}$）

势能桥将协变索引精化（例如容器长度或循环界限 $\iota \in \mathcal{I}_{\text{Oct}}$）映射为 $\mathcal{Q}_{\text{comonad}}$ 中的逆变资源级/势能（Hoffmann, Aehlig & Hofmann, TOPLAS 2012）：

$$\Phi : \mathcal{I}_{\text{Oct}} \longrightarrow \mathcal{Q}_{\text{comonad}}, \qquad \Phi(\iota) = \sum_{k=0}^{d} c_k \binom{\iota}{k} \quad (c_k \in \mathbb{Q}_{\ge 0},\; d \le 2)$$

**规范性不变量**：
1. **单调性**：$\mathcal{I}_{\text{Oct}} \models \iota_1 \le \iota_2 \implies \Phi(\iota_1) \sqsubseteq_{\mathcal{Q}} \Phi(\iota_2)$。
2. **移位律（Pascal 恒等式）**：对每个归纳步 $\iota' = \iota + 1$，
   $$\binom{\iota + 1}{k} = \binom{\iota}{k} + \binom{\iota}{k - 1}$$
   使编译器无需非线性算术（`QF_NIA`）即可通过线性规划消解线性与二次资源界限。
3. **零索引擦除**：$\mathcal{I}_{\text{Oct}} \models (\iota = 0) \implies \Phi(\iota) = c_0$（仅常数基础势能）。

### 3.2 桥接律 2：模态分配律（$\lambda_{q,e} : \Box_q \mathbb{T}_e \to \mathbb{T}_{q \cdot e} \Box_q$）

模态分配律治理量化资源模态 $\Box_q$ 如何与带效应的计算单子 $\mathbb{T}_\varepsilon$（表示 $U_z(F_{\varepsilon, t} -)$）可交换：

$$\lambda_{q,\varepsilon} : \Box_q \mathbb{T}_\varepsilon A \longrightarrow \mathbb{T}_{q \odot \varepsilon} (\Box_q A)$$

其中级-效应缩放作用 $q \odot \varepsilon$ 定义为：

$$q \odot \varepsilon \;=\; \begin{cases} \emptyset & \text{if } q = 0 \quad \text{(幽灵效应擦除)} \\ \varepsilon & \text{if } q = 1 \quad \text{(线性效应保持)} \\ \varepsilon \cup \{\mathrm{MaySkip}\} & \text{if } q = \mathbf{a} \quad \text{(仿射可选性)} \\ \varepsilon^{\star} & \text{if } q = \omega \land \mathrm{Reentrant}(\varepsilon) \quad \text{(无限制重放)} \end{cases}$$

**规范性要求**：
1. **幽灵效应擦除（$0 \odot \varepsilon = \emptyset$）**：级 $q = 0$（规范/幽灵项）下的计算必须在运行时执行前擦除，且绝不可（MUST NOT）发出可观测副作用。
2. **不可重入效应拒绝**：若 $q = \omega$ 且 $\neg \mathrm{Reentrant}(\varepsilon)$（例如一次性续体或线性 DMA `BufLease` 提交），则 $\lambda_{\omega, \varepsilon}$ 未定义，类型检查器必须（MUST）以 `E-EFF-NON-REENTRANT`（或针对线性处理器捕获的 `E-EFF-LINEAR-MULTISHOT`）拒绝程序。
3. **一致性**：$\lambda$ 必须（MUST）满足与 $\varepsilon_A$、$\delta_{q,r,A}$ 及单子 `return`/`bind` 的单子-余单子分配兼容图（Power & Watanabe, TCS 2002）。

### 3.3 桥接律 3：单调棘轮桥（$V_t : \mathcal{S} \to (\mathbb{N}, \ge)$）

棘轮桥将 $Z_A$ 中的良基终止秩、$\mathcal{T}_{\text{epoch}}$ 中的单调模式纪元推进与 $\mathcal{K}$ 中的防洗白证据复合统一起来：

$$V_t : \mathcal{S}_{\text{state}} \longrightarrow (\mathbb{N}, >) \times (\mathcal{T}_{\text{epoch}}, \le) \times (\mathcal{K}, \ge)$$

对于良基 $Z_A$ 计算中的任意递归迁移 $(s_1, t_1, k_1) \to (s_2, t_2, k_2)$：
1. **终止下降**：在 $(\mathbb{N}, <)$（或有限字典序积 $\mathbb{N}^m$）中满足 $\mathrm{rank}(s_2) < \mathrm{rank}(s_1)$。
2. **纪元单调性**：$t_1 \le t_2$（持久化状态纪元绝不可回退）。
3. **证据下确界（防洗白）**：对任意复合 $A \circ B$，
   $$\mathrm{ev}(A \circ B) = \min_{\mathcal{K}}(\mathrm{ev}(A), \mathrm{ev}(B))$$
   实现绝不可（MUST NOT）跨任何包装器、效应处理器或裁决多路复用器将 `Trust` 或 `Dst` 证据提升为 `Proven`（`E-VER-EVIDENCE-LAUNDERING`）。

## 4. 形式化定型判断与自然演绎规则

### 4.1 判断形式

静态语义在量化上下文 $\Gamma$、八角形路径约束 $\Phi \in \mathcal{I}_{\text{Oct}}$、当前信任区 $z \in \{Z_A, Z_B, Z_C\}$、当前纪元 $t \in \mathcal{T}_{\text{epoch}}$ 与双重污点状态 $\tau_{\text{taint}} = (pc_{\text{ct}}, \pi_{\text{phi}}) \in \mathcal{L}_{\text{CT}} \times \mathcal{L}_{\text{PHI}}$ 下采用两种互递归判断形式：

- **值判断**：$\Gamma;\; \Phi;\; z;\; t \vdash_{\text{val}} V : A \;\mid\; \kappa$
- **计算判断**：$\Gamma;\; \Phi;\; z;\; t;\; (pc_{\text{ct}}, \pi_{\text{phi}}) \vdash_{\text{comp}} M : \underline{C} \;\mid\; \varepsilon;\; \phi;\; \kappa$

其中 $\kappa \in \mathcal{L}_{26} \subset \mathbb{B}^5$ 为归一化的五轴类型能力向量（第 5.1 节）。

### 4.2 结构、变量与资源规则

$$\frac{0 \cdot \Gamma_1 +_{\mathcal{Q}} (x :_1 A) +_{\mathcal{Q}} 0 \cdot \Gamma_2 \sqsubseteq \Gamma \qquad \Gamma;\; \Phi \vdash A \;\mathrm{wf}}{\Gamma;\; \Phi;\; z;\; t \vdash_{\text{val}} x : A \;\mid\; \kappa(A)} \;\textsc{(T-Var)}$$

$$\frac{\Gamma';\; \Phi;\; z;\; t \vdash_{\text{val}} V : A \;\mid\; \kappa \qquad \Gamma = q \cdot \Gamma'}{\Gamma;\; \Phi;\; z;\; t \vdash_{\text{val}} \mathrm{box}_q(V) : \Box_q A \;\mid\; \kappa(\Box_q A)} \;\textsc{(T-BoxIntro)}$$

$$\frac{\Gamma_1;\; \Phi;\; z;\; t \vdash_{\text{val}} V : \Box_q A \;\mid\; \kappa_1 \qquad \Gamma_2, x :_{q \cdot r} A;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} M : \underline{C} \;\mid\; \varepsilon;\; \phi;\; \kappa_2 \qquad \Gamma = r \cdot \Gamma_1 +_{\mathcal{Q}} \Gamma_2}{\Gamma;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} \mathrm{let}\;\mathrm{box}_q(x) = V\;\mathrm{in}\;M : \underline{C} \;\mid\; \varepsilon;\; \phi;\; \kappa_2} \;\textsc{(T-BoxElim)}$$

$$\frac{\Gamma_1;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} M : \underline{C} \;\mid\; \varepsilon;\; \phi;\; \kappa \qquad \Gamma \sqsubseteq \Gamma_1 \qquad \Phi \models \Phi_1 \qquad \varepsilon \subseteq \varepsilon'}{\Gamma;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} M : \underline{C} \;\mid\; \varepsilon';\; \phi;\; \kappa} \;\textsc{(T-Sub)}$$

### 4.3 CBPV 返回、顺序执行、Thunk 与应用规则

$$\frac{\Gamma;\; \Phi;\; z;\; t \vdash_{\text{val}} V : A \;\mid\; \kappa}{\Gamma;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} \mathrm{return}\;V : F_{\emptyset, t} A \;\mid\; \emptyset;\; \Phi;\; \kappa} \;\textsc{(T-Return)}$$

$$\frac{\Gamma_1;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} M_1 : F_{\varepsilon_1, t} A \;\mid\; \varepsilon_1;\; \Phi_1;\; \kappa_1 \qquad \Gamma_2, x :_1 A;\; \Phi_1;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} M_2 : F_{\varepsilon_2, t} B \;\mid\; \varepsilon_2;\; \Phi_2;\; \kappa_2 \qquad \Gamma = \Gamma_1 +_{\mathcal{Q}} \Gamma_2}{\Gamma;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} \mathrm{let}\;x = M_1\;\mathrm{in}\;M_2 : F_{\varepsilon_1 \cup \varepsilon_2, t} B \;\mid\; \varepsilon_1 \cup \varepsilon_2;\; \Phi_2;\; \kappa_2} \;\textsc{(T-Let)}$$

$$\frac{\Gamma;\; \Phi;\; z';\; t;\; (\mathrm{false}, \mathrm{Public}) \vdash_{\text{comp}} M : \underline{C} \;\mid\; \varepsilon;\; \phi;\; \kappa \qquad \forall y \in \mathrm{FV}(M).\; \mathrm{Zone}(\tau_y) \sqsubseteq z'}{\Gamma;\; \Phi;\; z;\; t \vdash_{\text{val}} \mathrm{thunk}(M) : U_{z'} \underline{C} \;\mid\; \kappa(U_{z'} \underline{C})} \;\textsc{(T-Thunk)}$$

$$\frac{\Gamma;\; \Phi;\; z;\; t \vdash_{\text{val}} V : U_{z'} \underline{C} \;\mid\; \kappa \qquad z' <: z}{\Gamma;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} \mathrm{force}\;V : \underline{C} \;\mid\; \mathrm{eff}(\underline{C});\; \Phi;\; \kappa} \;\textsc{(T-Force)}$$

$$\frac{\Gamma, x :_q A;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} M : \underline{C} \;\mid\; \varepsilon;\; \phi;\; \kappa}{\Gamma;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} \lambda(x :_q A).\,M : \Pi(x :_q A).\,\underline{C} \;\mid\; \emptyset;\; \Phi;\; \kappa} \;\textsc{(T-Abs)}$$

$$\frac{\Gamma_1;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} M : \Pi(x :_q A).\,\underline{C} \;\mid\; \varepsilon_1;\; \Phi_1;\; \kappa_1 \qquad \Gamma_2;\; \Phi_1;\; z;\; t \vdash_{\text{val}} V : A \;\mid\; \kappa_2 \qquad \Gamma = \Gamma_1 +_{\mathcal{Q}} q \cdot \Gamma_2}{\Gamma;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} M\;V : \underline{C}[V/x] \;\mid\; \varepsilon_1 \cup \mathrm{eff}(\underline{C}[V/x]);\; \Phi_1;\; \kappa(\underline{C}[V/x])} \;\textsc{(T-App)}$$

**跨区回调单调捕获**：在 `T-Thunk` 与闭包构造中，处于区 $\zeta_{\text{fn}}$ 的回调内部被传给处于区 $\zeta_{\text{callee}}$ 的被调用方时，每个被捕获变量 $y : \tau_y$ 都必须（MUST）满足 $\mathrm{Zone}(\tau_y) \sqsubseteq \zeta_{\text{fn}} \sqsubseteq \zeta_{\text{callee}}$；违例必须（MUST）以 `E-ZONE-CAPTURE-VIOLATION` 故障关闭。

### 4.4 索引精化（$\mathcal{I}_{\text{Oct}}$）与势能桥规则

$$\frac{\Gamma;\; \Phi;\; z;\; t \vdash_{\text{val}} V : B \;\mid\; \kappa \qquad \Phi \models_{\mathcal{I}_{\text{Oct}}} \phi[V/v]}{\Gamma;\; \Phi;\; z;\; t \vdash_{\text{val}} V : \{v : B \mid \phi\} \;\mid\; \kappa} \;\textsc{(T-RefineIntro)}$$

$$\frac{\Gamma_1;\; \Phi;\; z;\; t \vdash_{\text{val}} V : \mathrm{Slice}\langle A, \iota_n \rangle \;\mid\; \kappa_1 \qquad \Gamma_2;\; \Phi;\; z;\; t \vdash_{\text{val}} I : \{v : U_{64} \mid 0 \le v \land v < \iota_n\} \;\mid\; \kappa_2 \qquad \Gamma = \Gamma_1 +_{\mathcal{Q}} \Gamma_2}{\Gamma;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} \mathrm{get}(V, I) : F_{\emptyset, t} A \;\mid\; \emptyset;\; \Phi;\; \kappa(A)} \;\textsc{(T-IndexErased)}$$

$$\frac{\Gamma;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} M : F_{\varepsilon, t} A \;\mid\; \varepsilon;\; \phi;\; \kappa \qquad \mathrm{Cost}(M) \le \Phi(\vec{\iota}) \le B_{\text{res}}}{\Gamma;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} \mathrm{within}\;B_{\text{res}}\;\{ M \} : F_{\varepsilon, t} A \;\mid\; \varepsilon;\; \phi;\; \kappa} \;\textsc{(T-Within)}$$

**精确边界算术**：定宽整数上的精化可满足性检查必须（MUST）使用精确 `i128` 算术计算上下界（禁止饱和 `i64::MAX + 1` 或 `i64::MIN - 1` 回绕），并为 `!=` 谓词维护显式排除集，使 `x > i64::MAX` 或 `x == c ∧ x != c` 等矛盾得到确定性反驳。

### 4.5 代数效应、模态分配、机密作用域与纪元迁移

每个效应 $\ell \in \varepsilon$ 都必须（MUST）属于四个互不相交的 **`EffectClass`** 划分之一：
1. `PureLocal`：在 $pc_{\text{ct}} = \mathrm{true}$ 与 `expose_scoped` 内部允许的局部确定性计算。
2. `ObservableIo`：外部 I/O、网络、日志、`GFTREC01` 追踪与 `CowFallback` 分配 —— 当 $pc_{\text{ct}} = \mathrm{true}$ 时禁止（`E-OBS-SECRET-LEAK`）。
3. `PersistOrCps`：`Cps`、`Yield`、`Persist` 与 `GSP2` 快照 —— 在 `expose_scoped` 内部（`E-SEC-EXPOSE-CPS`）以及每当 $pc_{\text{ct}} = \mathrm{true}$ 时（`E-SEC-PC-PERSIST`）均禁止。
4. `NonReentrantLinear`：一次性 DMA/租约提交 —— 在 $q = \omega$ 下禁止（`E-EFF-LINEAR-MULTISHOT` / `E-EFF-NON-REENTRANT`）。

$$\frac{\langle \ell : A \leadsto B \rangle \in \varepsilon \qquad \Gamma;\; \Phi;\; z;\; t \vdash_{\text{val}} V : A \;\mid\; \kappa \qquad (pc_{\text{ct}} = \mathrm{true} \implies \mathrm{class}(\ell) \notin \{\mathrm{ObservableIo}, \mathrm{PersistOrCps}\})}{\Gamma;\; \Phi;\; z;\; t;\; (pc_{\text{ct}}, \pi_{\text{phi}}) \vdash_{\text{comp}} \mathrm{perform}\;\ell(V) : F_{\varepsilon, t} B \;\mid\; \{\ell\};\; \Phi;\; \kappa(B)} \;\textsc{(T-Perform)}$$

$$\frac{\Gamma_1;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} M : F_{\varepsilon \cup \{\ell\}, t} A \;\mid\; \varepsilon \cup \{\ell\};\; \Phi_1;\; \kappa_1 \qquad \Gamma_2;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{hdl}} H : (\ell, A) \Rightarrow F_{\varepsilon, t} B \qquad \Gamma = \Gamma_1 +_{\mathcal{Q}} \Gamma_2}{\Gamma;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} \mathrm{handle}\;M\;\mathrm{with}\;H : F_{\varepsilon, t} B \;\mid\; \varepsilon;\; \Phi_1;\; \kappa(B)} \;\textsc{(T-Handle)}$$

$$\frac{\Gamma;\; \Phi;\; z;\; t \vdash_{\text{val}} V : \Box_q (U_z F_{\varepsilon, t} A) \;\mid\; \kappa \qquad (q = \omega \implies \mathrm{Reentrant}(\varepsilon))}{\Gamma;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} \mathrm{dist}_{q,\varepsilon}(V) : F_{q \odot \varepsilon, t} (\Box_q A) \;\mid\; q \odot \varepsilon;\; \Phi;\; \kappa(\Box_q A)} \;\textsc{(T-DistModal)}$$

$$\frac{\Gamma_1;\; \Phi;\; z;\; t \vdash_{\text{val}} V : \mathrm{Secret}\langle A \rangle \;\mid\; \kappa_1 \qquad \forall \alpha.\; (\Gamma_2, p :_{\mathbf{a}} \mathrm{View}_{\alpha}\langle A \rangle;\; \Phi;\; z;\; t;\; (\mathrm{true}, \pi_{\text{phi}}) \vdash_{\text{comp}} M : F_{\varepsilon, t} B \;\mid\; \varepsilon;\; \Phi_2;\; \kappa_2) \qquad \alpha \notin \mathrm{FTV}(B) \qquad \mathrm{PersistOrCps} \cap \varepsilon = \emptyset}{\Gamma_1 +_{\mathcal{Q}} \Gamma_2;\; \Phi;\; z;\; t;\; (pc_{\text{ct}}, \pi_{\text{phi}}) \vdash_{\text{comp}} \mathrm{expose\_scoped}(V, \lambda p.\,M) : F_{\varepsilon, t} B \;\mid\; \varepsilon;\; \Phi_2;\; \kappa_2} \;\textsc{(T-ExposeScoped)}$$

$$\frac{\Gamma_1;\; \Phi;\; z;\; t_1 \vdash_{\text{val}} V : \mathrm{Adt}_{t_1} \;\mid\; \kappa_1 \qquad \Gamma_2;\; \Phi;\; z;\; t_2 \vdash_{\text{val}} L : \mathrm{EpochLens}\langle \mathrm{Adt}_{t_1}, \mathrm{Adt}_{t_2} \rangle \;\mid\; \kappa_2 \qquad t_1 \le t_2}{\Gamma_1 +_{\mathcal{Q}} \Gamma_2;\; \Phi;\; z;\; t_2;\; \tau_{\text{taint}} \vdash_{\text{comp}} \mathrm{migrate}_{t_1 \to t_2}(L, V) : F_{\emptyset, t_2} \mathrm{Adt}_{t_2} \;\mid\; \emptyset;\; \Phi;\; \kappa(\mathrm{Adt}_{t_2})} \;\textsc{(T-EpochMigrate)}$$

在 `T-ExposeScoped` 中，刚性 Rank-2 Skolem 变量 $\alpha$ 绝不可（MUST NOT）出现在 $B$ 的任何位置（包括元组、结构体、枚举或闭包内部），从而防止结构化明文外泄（`E-OBS-SECRET-LEAK`）。

## 5. 主类型推导（$\mathbf{JPI}_5$）、能力、双重污点、型变与确定性

### 5.1 五轴类型能力格（`TypeCap5` $\mathcal{L}_{26}$）vs. 执行权限（`ExecAuth5`）

Gift 严格分离两个正交的五位格，使类型属性与区域权限永不碰撞：

1. **`TypeCap5`（$\kappa(\tau) \in \mathcal{L}_{26} \subset \mathbb{B}^5$）**：**值类型** $\tau$ 的结构能力，通过对所有字段取合取推导得出：
   $$\kappa(\tau) = (\mathrm{Copy},\; \mathrm{Send},\; \mathrm{Codec},\; \mathrm{Persisted},\; \mathrm{PureFrozen}) \in \mathcal{L}_{26}$$
2. **`ExecAuth5`（$\alpha(M) \in \mathbb{B}^5$）**：**计算 / 区域** $M$ 的环境执行权限：
   $$\alpha(M) = (\mathrm{IO},\; \mathrm{Alloc},\; \mathrm{Panic},\; \mathrm{NonDet},\; \mathrm{ZoneC})$$
   其中 $Z_A = \texttt{00000}$，$Z_B = \mathrm{IO} \mid \mathrm{Alloc} \mid \mathrm{NonDet}$（仅通过显式 `by Eff`），且 $Z_C = \texttt{11111}$。

**$\mathcal{L}_{26}$ 子格律与闭包**：在 $2^5 = 32$ 个位掩码中，有 6 个状态违反持久化蕴含律（$\mathrm{Persisted}(\tau) \implies \mathrm{Codec}(\tau) \land \mathrm{Send}(\tau)$）。合法载体 $\mathcal{L}_{26} = \{m \in \mathbb{B}^5 \mid m.\mathrm{Persisted} \implies m.\mathrm{Codec} \land m.\mathrm{Send}\}$ 是一个在逐位交 $\land$ 与并 $\lor$ 下封闭的 **26 元有界分配格**（$\bot = \emptyset$，$\top = \mathrm{ALL}$）：
- $\forall a, b \in \mathcal{L}_{26}: (a \land b).\mathrm{Persisted} = 1 \implies a.\mathrm{Persisted} = 1 \land b.\mathrm{Persisted} = 1 \implies (a \land b).\mathrm{Codec} = 1 \land (a \land b).\mathrm{Send} = 1$。
- $\forall a, b \in \mathcal{L}_{26}: (a \lor b).\mathrm{Persisted} = 1 \implies a.\mathrm{Persisted} = 1 \lor b.\mathrm{Persisted} = 1 \implies (a \lor b).\mathrm{Codec} = 1 \land (a \lor b).\mathrm{Send} = 1$。

所有 `TypeCap5` 构造器与修改器都必须（MUST）归一化到 $\mathcal{L}_{26}$（当缺少 `Codec` 或 `Send` 时清除 `Persisted`）。

**PureFrozen 闭包**：
$$\mathrm{PureFrozen}(\tau) \iff \mathrm{Send}(\tau) \land \neg\mathrm{HasLinear}(\tau) \land \neg\mathrm{HasArena}(\tau) \land \neg\mathrm{HasInteriorMut}(\tau) \land \neg\mathrm{HasFinalizer}(\tau) \land \neg\mathrm{IsSecret}(\tau) \land \neg\mathrm{IsPtrInt}(\tau) \land \neg\mathrm{IsFrozenView}(\tau)$$

**完整结构修饰符剥离表**（配对正交的 `DetHash` 与 `ZoneA` 谓词）：

| 结构修饰符 | 从 $\kappa(\tau) \in \mathcal{L}_{26}$ 剥离的位 | `DetHash` | `ZoneA` |
| :--- | :--- | :---: | :---: |
| `non_copy` | `Copy` | 不变 | 不变 |
| `non_send` | `Send \| Persisted \| PureFrozen` | 不变 | 不变 |
| `has_linear` | `Copy \| Codec \| Persisted \| PureFrozen` | `false` | 不变 |
| `has_arena` | `Send \| Codec \| Persisted \| PureFrozen` | `false` | `false` |
| `has_interior_mut` | `Copy \| Persisted \| PureFrozen` | `false` | `false` |
| `has_finalizer` | `Copy \| PureFrozen` | 不变 | 不变 |
| `is_secret`（`CryptoSecret`） | `Copy \| Codec \| Persisted \| PureFrozen` | `false` | 不变（仅 CT） |
| `is_privacy_phi`（`PrivacyPhi`） | `Codec \| Persisted`（除非信封封装） | 不变 | 不变（非 CT） |
| `is_ptr_int` | `Codec \| Persisted \| PureFrozen` | `false` | `false` |
| `is_frozen_view` | `Codec \| Persisted \| PureFrozen` | 不变 | 不变 |

### 5.2 双重污点格（`CryptoSecret` vs. `PrivacyPhi`）

为防止受监管商业/医疗数据触发误报的常量时间拒绝，同时保持严格的密码学侧信道隔离，Gift 将机密性划分为**双轴积格** $\mathcal{L}_{\text{taint}} = \mathcal{L}_{\text{CT}} \times \mathcal{L}_{\text{PHI}}$：

| 污点轴 | 表层模态 | 强制机制 | 分支与索引 | 日志 / 未封装导出 | 诊断边界 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`CryptoSecret`**（$\mathcal{L}_{\text{CT}}$） | `Secret<T>` | 置 $pc_{\text{ct}} = \mathrm{true}$；将外围函数路由至 `.text.gift_ct`，由 Wall-2 `gift-mk-crypto-ct`（`G-CT-1..4`）审计 | 在 $Z_A$ 中**禁止**（CT-TSNI：`E-OBS-SECRET-LEAK`）；$Z_B$ 中的有界循环发出 `W-SEC-TERMINATION-CHANNEL`（TINI）；禁止间接调用（`E-CT-INDIRECT-CALL`） | 无条件禁止（`!Observe`、`!Persist`、`!Codec`、`!GFABI1`） | `E-SEC-EXPOSE-CPS`、`E-SEC-PC-PERSIST`、`E-SEC-FORBIDDEN-IMPL`、`E-OBS-SECRET-LEAK`、`E-ABI-SECRET-EXPORT` |
| **`PrivacyPhi`**（$\mathcal{L}_{\text{PHI}}$） | `PrivacyPhi<T>` | 置 $\pi_{\text{phi}} = \mathrm{Regulated}$ 而不置 $pc_{\text{ct}}$；强制同意/用途作用域界定、脱敏与按主体 DEK 密码粉碎 | **允许**（常规 `when`/`match`、UTF-8 检查与字符串操作绝不触发误报的 `G_CT` 拒绝） | 禁止日志/遥测中的原始明文（`E-OBS-SECRET-LEAK`）与原始线协议导出（`E-CAP-NO-CODEC` / `E-ABI-SECRET-EXPORT`）；仅在授权脱敏或经认证的按主体 DEK 信封封装后允许 | `E-OBS-SECRET-LEAK`、`E-CAP-NO-CODEC`、`E-ABI-SECRET-EXPORT` |

**正交律**：`CryptoSecret` 与 `PrivacyPhi` 独立组合而不混同：$\mathrm{PrivacyPhi}\langle T \rangle \not\le \mathrm{Secret}\langle T \rangle$，且 $\mathrm{Secret}\langle T \rangle$ 绝不可（MUST NOT）降级为 $\mathrm{PrivacyPhi}\langle T \rangle$。

### 5.3 六道静态执行边界闸门

实现必须（MUST）强制执行以下六道故障关闭静态闸门：

| 闸门 | 边界 | 必需静态条件 | 诊断码 |
| :---: | :--- | :--- | :--- |
| **G1** | 持久化 CPS Yield | $\forall v \in V_{\text{live\_across\_yield}}.\; \mathrm{Persisted}(\tau_v)$ | `E-CAP-NOT-PERSISTED` |
| **G2** | Fork-Join / 线程派生 | 捕获环境满足 $\mathrm{Send}$；共享只读值满足 $\mathrm{PureFrozen}(T)$ 或父级持有的 `FrozenView<T>`（满足 $\mathrm{Send}(T) \land \neg\mathrm{HasInteriorMut}(T)$） | `E-CAP-NOT-SEND` / `E-MEM-PUREFROZEN-VIOLATION` |
| **G3** | `Secret<T>::expose_scoped` | 内置 Rank-2 非逃逸作用域（$\alpha \notin \mathrm{FTV}(B)$）；体满足 $\mathrm{PersistOrCps} \cap \varepsilon = \emptyset$；外围函数标记为 CT 污点并专有路由至 `.text.gift_ct` | `E-SEC-EXPOSE-CPS` / `E-CT-INDIRECT-CALL` |
| **G4** | $pc_{\text{ct}} = \mathrm{true}$ 上下文 | 作用域绝不可（MUST NOT）调用 `PersistOrCps`（`GSP2` 快照）或 `ObservableIo`（`GFTREC01` 追踪、外部 I/O、`CowFallback` 分配） | `E-SEC-PC-PERSIST` / `E-OBS-SECRET-LEAK` |
| **G5** | 线协议编解码、哈希与隐私导出 | 传入 `GFCBOR1`/JSON 的值必须（MUST）满足 $\mathrm{Codec}$；确定性哈希输入必须（MUST）满足 $\mathrm{DetHash}$；`PrivacyPhi<T>` 要求脱敏或加密信封 | `E-CAP-NO-CODEC` / `E-OBS-SECRET-LEAK` |
| **G6** | 区域与 `TestOnly` 边界 | $Z_A$ 必须（MUST）拒绝全部 `!ZoneA` 类型/端口（`PtrInt`、`Atomic`、`Mutex`、`Cell`、`BufLease`、`Arena`、`TestOnly`）；所有 $Z_C$ 返回值必须（MUST）包装为 `Untrusted<T>` | `E-ZONE-BOUNDARY` / `E-TEST-DOMAIN-LEAK` |

### 5.4 型变格 $\mathcal{V}$、有向子类型与端口对象安全性

型变在 $\{\mathbf{*}, \mathbf{+}, \mathbf{-}, \mathbf{=}\}$ 上构成四元格 $(\mathcal{V}, \sqsubseteq, \sqcup, \circ)$，满足 $\mathbf{*} \sqsubseteq \mathbf{+} \sqsubseteq \mathbf{=}$、$\mathbf{*} \sqsubseteq \mathbf{-} \sqsubseteq \mathbf{=}$、$\mathbf{+} \sqcup \mathbf{-} = \mathbf{=}$ 以及复合 `outer ∘ inner`（`xform`）：

| `outer \ inner` | `*`（双变） | `+`（协变） | `-`（逆变） | `=`（不变） |
| :---: | :---: | :---: | :---: | :---: |
| **`*`** | `*` | `*` | `*` | `*` |
| **`+`** | `*` | `+` | `-` | `=` |
| **`-`** | `*` | `-` | `+` | `=` |
| **`=`** | `*` | `=` | `=` | `=` |

**规范内置构造器型变**：
- `Secret<T>`、`PrivacyPhi<T>`、`Untrusted<T>`、`Option<T>`、`Slice<T>`、`Vec<T>`：对 `T` 协变（`+`）。
- `View<T>`、`FrozenView<T>`：当 $\neg\mathrm{HasInteriorMut}(T)$ 时对 `T` 协变（`+`）；当 `T` 为无约束类型参数或具有内部可变性时不变（`=`）（`E-MEM-FROZENVIEW-INTERIORMUT`）。
- `Outcome4<T, E>`：对 `T` 与 `E` 均协变（`+, +`）。
- `FixedArray<T, N>`、`Qty<B, u>`：对元素/基类型协变（`+`），对长度/单位不变（`=`）。
- `Box_q<A>`：对级 $q$ 逆变（`-`），对 `A` 协变（`+`）。
- `EpochLens<V1, V2>`：对 `V1` 逆变（`-`），对 `V2` 协变（`+`）。
- `Cell<T>`、`Atomic<T>`、`Mutex<T>`、`Phantom<T>`、`port P<T>`、`BufLease<S, N>`：严格不变（`=`）。
- 函数类型 $(A) \xrightarrow{\varepsilon} R$：对 $A$ 逆变（`-`）；对 $R$ 与效应行 $\varepsilon$（$\varepsilon_1 \subseteq \varepsilon_2$）协变（`+`）。

**有向子类型（`Never` 健全性）**：`Never <: T` 对每个类型 `T` 成立，而 `T <: Never` **仅当** `T == Never`（或 `T` 是合一至 `Never` 的未绑定推导变量）时成立；禁止 `Never` 与任意具体类型的对称合一。

通过 `port P<T>` 的动态派发必须（MUST）拒绝（`E-PORT-NOT-OBJ-SAFE`）任何符合以下任一条件的端口：其方法在非接收者位置按值接收或返回裸 `Self`、声明方法级类型参数、要求 `Self: Copy`，或保留开放的 `by Eff`。

### 5.5 Rank-1 主类型推导（$\mathbf{JPI}_5$）vs. 强制标注边界

1. **MECE 零税 vs. 强制标注划分**：

| 类别 | 精确语言位置（互斥且完备） | 静态规则 |
| :--- | :--- | :--- |
| **零税主类型推导** | 局部 `bind` 绑定、非逃逸闭包、单态或 Rank-1 内部函数、重数级 $q \in \mathcal{Q}_4$、能力向量 $\kappa \in \mathcal{L}_{26}$、八角形界限 $\phi \in \mathcal{I}_{\text{Oct}}$、单态调用点类型实参 | 在 `type_ops <= BUDGET` 内由 $\mathbf{JPI}_5$ 按 $\sqsubseteq$ 最小主类型推导（无需用户标注）。 |
| **强制显式标注** | （1）`lib.gift` / `workspace.gift` 导出的 `fn` 与 `port` 签名（`GFI2-GUA` 深度-1 提前截断），（2）多态递归（`E-TYP-POLY-RECURSION`），（3）未消解的重载 `by` 端口派发（`E-TYP-AMBIGUOUS`），（4）`mul`/`div` 中的非默认 `Decimal<P, S>` 目标刻度，（5）`TestOnly` 或显式区域边界覆写 | 若省略，编译器必须（MUST）以精确注册的诊断码故障关闭。 |

2. **主类型性与确定性复杂度预算**：除内置的单一 Rank-2 入口 `Secret<T>::expose_scoped` 外，用户代码必须（MUST）为 Rank-1 多态。由于嵌套 `let` 绑定下的 Rank-1 Hindley-Milner `let`-多态合一在最坏情况下是 **DEXPTIME-完全** 的（Mairson, POPL 1990; Kfoury, Tiuryn & Urzyczyn, POPL 1990），实现必须（MUST）使用确定性 `type_ops` 计数器限制合一操作，并以 `E-TYP-BUDGET-EXCEEDED` 故障关闭（绝不可使用挂钟超时）。
3. **静态多态递归检查**：必须（MUST）通过泛型调用图上结构类型深度增量的 Tarjan SCC + 负权边 Bellman-Ford（$O(|V| \cdot |E|)$）静态检测多态递归（`E-TYP-POLY-RECURSION`），并由二级单态化深度/数量上限（`E-MONO-LIMIT-EXCEEDED`）兜底。
4. **Maranget 模式完备性**：模式检查必须（MUST）将带守卫分支仅作可达性检查（绝不计入覆盖度）、使用 `i128` 表示整数区间（覆盖 `U64`/`I128`）、在标记变体存在前核验构造器元数、禁止浮点字面量模式，并强制确定性 `pat_ops` 步数预算（`E-TYP-BUDGET-EXCEEDED`）。
5. **RFC 2451 一致性与零特化**：协议 `P` 针对有序类型序列 $[T_0, P_1, \dots, P_n]$ 的实现合法，当且仅当 `P` 为本地协议，或存在本地类型 $T_k$ 且 $T_k$ 之前不存在裸未覆盖类型参数（`E-COH-ORPHAN`）。禁止重叠实例（`E-COH-OVERLAP`）与用户特化。
6. **七个正交模块子图**：`G_pkg`、`G_layout`、`G_const`、`G_coh` 与 `G_abi`（通过 `GFI2-GUA` 深度-1 截断）必须（MUST）严格无环（`E-MOD-PKG-CYCLE`、`E-LAY-INF-SIZE`、`E-CONST-CYCLE`、`E-COH-CYCLE`）；`G_mod` 允许包内循环；`G_eff` 在 $Z_A$ 中必须（MUST）良基（`E-EFF-NONTERM`）。禁止通配符导入（`*`）（`E-SYN-WILDCARD-IMPORT`）。
7. **四层可见性格**：顶层项栖居于严格全序 $\mathrm{private(\_)} \sqsubset \mathrm{pkg} \sqsubset \mathrm{workspace} \sqsubset \mathrm{public}$，以 `lib.gift`（`public`）与 `workspace.gift`（`workspace`，绝不提升为 `public`）作为唯一导出清单（`E-VIS-LEAK`）。
8. **ZST 正交二分**：
   - **`ZstImmortal`**（$q = \omega$，无析构副作用）：内部擦除为 0B；跨 `GFABI1` 具化为 1B `0x00` 哨兵（`size=1, align=1`），在 `GFCBOR1` 中具化为 1B `0xF6`。
   - **`ZstLinear`**（$q = 1$，$\Box_1$）：**延迟擦除** —— 必须（MUST）在 NLL、Place Trie 与 Wall-2 Gate 2 全程保留完整的 SSA def-use 与线性消耗验证，仅在内部后端降级时擦除。裸 `ZstLinear` 绝不可（MUST NOT）跨越 `GFABI1`（`E-ABI-LINEAR-ZST-FORBIDDEN`）。
9. **确定性算术**：禁止 `usize`/`isize`。未证明的算术溢出、零除/零余、有符号 `MIN / -1`、移位 $k \ge W$ 与越界索引必须（MUST）确定性地以 `ArithFault`（`0x0010`–`0x0015`，映射至 `Outcome4::HALT`）陷入陷阱。浮点运算（在 `profile-compute` 下启用时）遵循 IEEE 754-2019 RNE、规范静默 NaN 与 `CORE-MATH`（$\le 0.5\text{ ULP}$）超越函数。

## 6. 元理论：进展性与保持性

令 $\langle M, \sigma, \kappa_{\text{cost}} \rangle \xrightarrow{\alpha} \langle M', \sigma', \kappa'_{\text{cost}} \rangle$ 表示 `02_OPERATIONAL_AND_COST_SEMANTICS.md` 中定义的小步操作语义，其中 $\sigma$ 为运行时堆/存储（追踪 Perceus 引用计数与 `BufLease` 状态），$\kappa_{\text{cost}}$ 为代价累加器。

**定理 6.1（进展性 — 规范性目标）** `[目标保证：T1 机械化模型；T3 开放]`。
*若 $\emptyset;\; \Phi;\; z;\; t;\; \tau_{\text{taint}} \vdash_{\text{comp}} M : F_{\varepsilon, t} A \;\mid\; \varepsilon;\; \phi;\; \kappa$，$\sigma$ 在存储定型 $\Sigma$ 下良定（$\Sigma \vdash \sigma$），且 $\Phi$ 可满足，则以下四者恰好成立其一：*
1. *$M = \mathrm{return}\;V$，其中某值 $V$ 满足 $\Sigma \vdash_{\text{val}} V : A$；*
2. *$M$ 为确定性运行时结果 $M \in \{\mathrm{FAIL}(c), \mathrm{CANCEL}(c), \mathrm{HALT}(c)\}$（含 `ArithFault 0x0010..0x0015`）；*
3. *$M = E[\mathrm{perform}\;\ell(V)]$，对应某求值上下文 $E$ 与未处理效应 $\ell \in \varepsilon$；或*
4. *存在 $M', \sigma', \alpha, \kappa'_{\text{cost}}$ 使得 $\langle M, \sigma, \kappa_{\text{cost}} \rangle \xrightarrow{\alpha} \langle M', \sigma', \kappa'_{\text{cost}} \rangle$。*

**定理 6.2（保持性与资源记账 — 规范性目标）** `[目标保证：T1 机械化模型；T3 开放]`。
*若 $\Gamma;\; \Phi;\; z;\; t;\; (pc_{\text{ct}}, \pi_{\text{phi}}) \vdash_{\text{comp}} M : \underline{C} \;\mid\; \varepsilon;\; \phi;\; \kappa$，$\Sigma \vdash \sigma$，且 $\langle M, \sigma, \kappa_{\text{cost}} \rangle \xrightarrow{\alpha} \langle M', \sigma', \kappa'_{\text{cost}} \rangle$，则存在 $\Sigma' \supseteq \Sigma$、$\Phi'$ 与 $\varepsilon' \subseteq \varepsilon$ 使得：*
1. *$\Gamma';\; \Phi';\; z;\; t';\; (pc_{\text{ct}}, \pi_{\text{phi}}) \vdash_{\text{comp}} M' : \underline{C} \;\mid\; \varepsilon';\; \phi;\; \kappa$ 且 $t \le t'$（纪元单调性）；*
2. *$\Sigma' \vdash \sigma'$ 保持严格线性（$\Box_1$）守恒 —— 没有任何活跃的 $q=1$ 堆单元或 `BufLease` 被复制或泄露；*
3. *若 $z = Z_A$ 且 `never: CowClone` 成立，则 $\kappa'_{\text{cost}}.\mathrm{cow\_bytes} = \kappa_{\text{cost}}.\mathrm{cow\_bytes}$（零静默拷贝）；*
4. *若 $pc_{\text{ct}} = \mathrm{true}$，则 $\alpha$ 不含任何 `ObservableIo` 或 `PersistOrCps` 事件（$Z_A$ 中为 CT-TSNI；$Z_B$ 中为带 `W-SEC-TERMINATION-CHANNEL` 的 TINI）；*
5. *若 $\pi_{\text{phi}} = \mathrm{Regulated}$ 且 $pc_{\text{ct}} = \mathrm{false}$，则 $\alpha$ 在允许非 CT 控制流的同时不发出任何未脱敏/未加密的受监管明文。*

**定理 6.3（Zone A 强规范化）** `[目标保证：T1 机械化模型]`。
*每个具有 $\varepsilon = \emptyset$ 且具备合法桥接律 3 终止秩 $V_t$ 的良定封闭 $Z_A$ 计算均在以 $\Phi(\vec{\iota})$ 为上界的有限步数内终止。*

## 7. 失效模式、威胁模型与非目标

实现方与审计方必须（MUST）计及以下显式边界：

1. **按设计不完备的精化可判定性（Rice / `QF_NIA`）**：八角形约束（`±x ± y ≤ c`）与 `QF_IDL` 可在多项式时间内判定（全闭包 $O(k^3)$，增量闭包 $O(k^2)$，参见 Chawdhary, Robbins & King, VMCAI 2019），但非线性整数算术（`QF_NIA`）与任意全称量化不变量是不可判定的。当 `rlimit` 或 `type_ops` 耗尽时，求解器返回 Belnap $\bot$（`Unknown`），这在 $Z_A$ 与 `--strict` 模式下必须（MUST）故障关闭。
2. **模型-代码漂移（T1 vs. T3）**：在抽象 Lean 4 演算（T1）上证明定理 6.1–6.3 **并不**证明 $\mathbf{JPI}_5$ 或 `gift-typeck` 的 Rust 实现无缺陷。在 T3 机械化提取或逐次编译转译验证覆盖类型检查器与代码生成器之前，逐次构建的健全性依赖 Wall-2 证书检查（T2）。
3. **Gate 3 与 Gate 4 的侧信道范围**：$pc_{\text{ct}}$ 判断在 IR/语义层强制执行程序计数器与分配无干扰性。它**不**防御推测/瞬态微架构攻击（Spectre/Meltdown）、物理功耗/电磁侧信道（DPA），或缺乏数据无关指令时序（`DIT`/`DOITM`）的 CPU。

## 8. 规范性参考文献

- **Atkey, R.** (2018). *Syntax and Semantics of Quantitative Type Theory*. LICS 2018.
- **Belnap, N. D.** (1977). *A Useful Four-Valued Logic*. In *Modern Uses of Multiple-Valued Logic*, Reidel.
- **Chawdhary, A., Robbins, E., & King, A.** (2019). *Incrementally Closing Octagons*. VMCAI 2019.
- **Hoffmann, J., Aehlig, K., & Hofmann, M.** (2012). *Multivariate Amortized Resource Analysis*. ACM TOPLAS 34(3).
- **Kfoury, A. J., Tiuryn, J., & Urzyczyn, P.** (1990). *ML Typability is DEXPTIME-Complete*. CAAP / POPL 1990.
- **Levy, P. B.** (2003). *Call-By-Push-Value: A Functional/Imperative Synthesis*. Springer.
- **Mairson, H. G.** (1990). *Deciding ML Typability is Complete for Deterministic Exponential Time*. POPL 1990.
- **Miné, A.** (2006). *The Octagon Abstract Domain*. Higher-Order and Symbolic Computation 19(1).
- **Orchard, D., Liepelt, V.-B., & Eades, H.** (2019). *Quantitative Program Reasoning with Graded Modal Types* (Granule). ICFP 2019.
- **Power, J., & Watanabe, H.** (2002). *Combining a Monad and a Comonad*. Theoretical Computer Science 280(1–2).
