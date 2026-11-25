# Gift 语言规范 v1.0 — 卷二第 1 章：静态语义、类型系统、代数效应与型变

| 元数据项 | 规范锁定值 |
| :--- | :--- |
| **文档编号** | `GIFT-STD-V1.0-VOL2-01`（Normative / 规范性标准） |
| **适用阶段** | `P1.0` 类型推导、`P1.5` 一致性与多态递归、`P2.0` 效应与能力检查、`P2.5` 状态机与时态、`P3.0` 安全流、`P3.5` 单态化 |
| **形式化基石** | Core $\lambda_{\text{Gift}}$ v2（严格左至右按值调用 CBV + 行多态代数效应 + MVS-2A 价值语义） |
| **Lean 4 机械化锚点** | `Gift01` / `Gift04` / `Gift08` / `Gift11` / `Gift15` / `Gift28` / `Gift32` / `Gift37` / `Gift47`（0 `sorry` / 0 外部公理） |
| **设计定位** | 纯语言语义规范（Pure Design Specification），完全独立于特定宿主实现未定义行为 |

> **记号约定**：$\Gamma$ 表示项级变量类型环境；$\Delta$ 表示类型/常量/行变量与约束环境；$\Sigma$ 表示全局名义类型、构造子与一致性实现签名表；$\varepsilon$ 表示效应行（Effect Row）；$\mathcal{C}$ 表示待解一阶合一约束集；$\sigma$ 表示类型代换（Substitution）；$e \Rightarrow \tau$ 表示综合（Synthesis）判断，$e \Leftarrow \tau$ 表示校验（Checking）判断；$T_1 <: T_2$ 表示子类型关系；$e \longrightarrow e'$ 表示小步操作语义归约。

---

## §1 核心演算 $\lambda_{\text{Gift}}$ 类型系统（Core Type System）

### 1.1 Kind 系统、三域分层与核心类型文法

Gift 的核心演算 $\lambda_{\text{Gift}}$ 采用多类（Multi-Kinded）静态类型系统，在 `P1.0` 阶段严格区分值类型、常量自然数、十进制标度、物理量纲、效应标签、效应行、执行域、角色与租户品牌。所有 Kind 在编译期完全静态消解且零运行时表示（Zero-RTTI）：

$$\begin{aligned}
\kappa &::= \mathsf{Type} \mid \mathsf{Nat} \mid \mathsf{Scale} \mid \mathsf{Dim} \mid \mathsf{Eff} \mid \mathsf{Row} \mid \mathsf{Zone} \mid \mathsf{Role} \mid \mathsf{Brand} \\
z &::= Z_A \mid Z_B \mid Z_C \qquad (Z_A <: Z_B <: Z_C)
\end{aligned}$$

**Kind 良构判断（$\Delta \vdash \tau :: \kappa$）**：

$$\frac{}{\Delta \vdash \text{PrimTy} :: \mathsf{Type}}\;\text{[K-Prim]} \qquad \frac{\Delta \vdash T :: \mathsf{Type} \qquad \Delta \vdash N :: \mathsf{Nat}}{\Delta \vdash [T;\, N] :: \mathsf{Type}}\;\text{[K-Arr]} \qquad \frac{\Delta \vdash N :: \mathsf{Nat}}{\Delta \vdash \text{Str}\langle N \rangle :: \mathsf{Type}}\;\text{[K-Str]}$$

$$\frac{\Delta \vdash D :: \mathsf{Dim} \qquad \Delta \vdash S :: \mathsf{Scale} \qquad 0 \le S \le 18}{\Delta \vdash \text{Qty}\langle D, S \rangle :: \mathsf{Type}}\;\text{[K-Qty]} \qquad \frac{\Delta \vdash S :: \mathsf{Scale} \qquad 0 \le S \le 18}{\Delta \vdash \text{Decimal}\langle S \rangle :: \mathsf{Type}}\;\text{[K-Dec]}$$

$$\frac{\Delta \vdash T :: \mathsf{Type} \qquad \Delta, \text{self}: T \vdash_{Z_A} P \Leftarrow \text{Bool} \mid []}{\Delta \vdash (\text{type } T \text{ when } P) :: \mathsf{Type}}\;\text{[K-Refine]} \qquad \frac{\Delta \vdash A :: \mathsf{Type} \quad \Delta \vdash R :: \mathsf{Type} \quad \Delta \vdash \varepsilon :: \mathsf{Row}}{\Delta \vdash (A \to R \;\text{with}\; \varepsilon) :: \mathsf{Type}}\;\text{[K-Fn]}$$

**三域分层（3-Zone Stratification）**：
- **$Z_A$（`core_m0` 确定性无堆核心域）**：仅允许纯确定性计算与受控 0-Shot 错误 `Fail<E>`，禁止动态堆分配、系统时钟、随机数、网络/数据库 I/O 与可变全局状态。
- **$Z_B$（`dist_m2` 分布式协作域）**：支持 `PersistedCps` 持久化挂起、代数效应处理器、`Db`/`Db.Tx`/`Clock`/`Tenant<'t>` 与有界堆容器。
- **$Z_C$（`host_rt` 宿主边界域）**：允许 FFI、外部系统调用与非确定性 I/O；任何从 $Z_C$ 进入 $Z_A$ 的数据必须经由边界契约包装为 `Untrusted<T>`，并在 `TaintGate` 核验后方能进入 $Z_A$。违反域分层约束时，`P3.0` 静态抛出 `E-EFF-ZONE-A-VIOLATION`。

Core $\lambda_{\text{Gift}}$ 规范类型文法如下：

```ebnf
Ty ::= PrimTy
     | "Never"                                           (* 底部空类型 ⊥ *)
     | "Unit" | "()"                                     (* 单位类型 *)
     | "(" Ty { "," Ty } ")"                             (* 匿名积类型 / 元组 *)
     | "{" FieldName ":" Ty { "," FieldName ":" Ty } "}" (* 记录积类型 *)
     | NominalId [ "<" TypeArg { "," TypeArg } ">" ]     (* 名义和/积/状态机类型 D<S> *)
     | Ty "|" Ty                                         (* 错误和并集，ACI 规范化 *)
     | "type" Ident "=" Ty "when" Pred                   (* 精化类型 { x : T | P(x) } *)
     | "[" Ty ";" NatExpr "]"                            (* 长度索引定长数组 [T; N] *)
     | "Str" "<" NatExpr ">"                             (* 长度索引 UTF-8 定长字符串 Str<N> *)
     | "Qty" "<" DimExpr "," ScaleExpr ">"               (* 物理量纲定点数 Qty<D, S> *)
     | "Decimal" "<" ScaleExpr ">"                       (* 金融十进制精确数 Decimal<S> *)
     | "Money" "<" CurrencyTy ">"                        (* 币种隔离货币 Money<C: Currency> *)
     | "TotalF64"                                        (* 规范化全序 IEEE-754 浮点 *)
     | "Verified" "<" Ty ">"                             (* 经 TaintGate/证明核验的纯净值 *)
     | "Untrusted" "<" Ty ">"                            (* 来自外部边界的污染值 *)
     | "Secret" "<" Ty ">"                               (* 高机密信息流封装值 *)
     | "StaleView" "<" Ty ">"                            (* 跨 PersistedCps 挂起点退化快照 *)
     | "Ref" "<" Ty ">"                                  (* 可变借用/逻辑引用，严格不变 *)
     | "fn" "(" ParamList ")" "->" Ty [ "!" ErrTy ] [ "with" EffRow ]
     | "Cont" "<" Ty "," Ty ">"                          (* 一次性线性延续，受 Gift47 约束 *)
```

### 1.2 原语类型、`Never`（$\bot$）与代数和/积类型

1. **原语类型（Primitive Types）**：包括 `Bool`、定宽有符号整数 `I8`/`I16`/`I32`/`I64`/`I128`、定宽无符号整数 `U8`/`U16`/`U32`/`U64`/`U128`、Unicode 标量 `Char` 及单位类型 `Unit`（唯一规范值 `()`）。所有原语整数遵循全三域一致的检查溢出语义（Checked Overflow）；在 Zone A 中，未附带显式检查算子（`+?`/`-?`/`*?`）、显式截断/饱和模式或 `P6` 无溢出证明的算术运算在 `P1.0` 触发 `E-TYP-UNCHECKED-OVERFLOW`。
2. **空类型 `Never`（$\bot$）**：`Never` 无任何值构造子。由 `Gift01` 机械化定理 `GiftCore.never_uninhabited` 保证：不存在值 $v$ 满足 $\emptyset \vdash v : \text{Never} \mid \varepsilon$。`Never` 作为子类型格底元素满足 $\forall T.\; \text{Never} <: T$，配备无条件爆炸消除规则（Ex Falso Quodlibet）：
   $$\frac{\Gamma \vdash e : \text{Never} \mid \varepsilon}{\Gamma \vdash \text{absurd}(e) : T \mid \varepsilon}\;\text{[T-Absurd]}$$
   `fail e`、显式死循环及对 `Never` 的空 `match` 表达式均具有类型 `Never`。
3. **代数积类型（Algebraic Products）**：元组 `(T1, ..., Tn)` 与名义记录 `type Rec = { f1: T1, ..., fn: Tn }` 按声明顺序左至右求值；名义记录采用名义相等（Nominal Equality），结构相同但名称不同的两个名义类型不互为子类型。
| 原语类型 | 值域与位宽规范 | 溢出 / 合法性不变量 | 所属域支持 |
| :--- | :--- | :--- | :---: |
| `Bool` | `{false, true}`（1 字节规范编码 `0x00`/`0x01`） | 仅允许布尔逻辑运算，禁止隐式整型转换 | $Z_A / Z_B / Z_C$ |
| `I8` .. `I128` | 二进制补码 $[-2^{w-1}, 2^{w-1}-1]$，$w \in \{8,16,32,64,128\}$ | 全三域统一检查溢出；Zone A 须 `+?`/`-?`/`*?` 或 `P6` 证明 | $Z_A / Z_B / Z_C$ |
| `U8` .. `U128` | 无符号整数 $[0, 2^{w}-1]$，$w \in \{8,16,32,64,128\}$ | 下溢/上溢统一检查，禁止静默回绕 | $Z_A / Z_B / Z_C$ |
| `Char` | Unicode 标量值 $[0, 	ext{0xD7FF}] \cup [	ext{0xE000}, 	ext{0x10FFFF}]$ | 排除 UTF-16 代理码位，确保 UTF-8 编码双射 | $Z_A / Z_B / Z_C$ |
| `Unit` (`()`) | 单元素集合 `{()}`（零字节表示） | 无副作用语句与过程式块的标准返回类型 | $Z_A / Z_B / Z_C$ |
| `Never` ($ot$) | 空集合 $\emptyset$（不可居住，无规范值） | 子类型底元素 $orall T.\; 	ext{Never} <: T$（`Gift01.never_uninhabited`） | $Z_A / Z_B / Z_C$ |

4. **代数和类型（Algebraic Sums）**：名义标记联合（含标准库 `Option<T>` 与 `Result<T, E>`）由互不相交的构造子标签集 $\{C_1, \dots, C_m\}$ 构成；构造子满足单射性（`ADT-Inj`：$C(\vec{x}) = C(\vec{y}) \implies \vec{x} = \vec{y}$）与标签互斥性（`ADT-Disj`：$i \ne j \implies C_i(\vec{x}) \ne C_j(\vec{y})$）。所有针对代数和类型的 `match` 必须通过 §5.2 Maranget 矩阵穷尽性校验（`E-TYP-EXHAUSTIVENESS`）。

### 1.3 精化类型与长度索引数组/字符串

1. **精化类型（`type T when P`）**：声明 `type PosI64 = I64 when self > 0` 定义依赖子集类型 $\{x : T \mid P(x)\}$。由 `[K-Refine]` 强制要求：谓词 $P$ 必须属于 Zone A 纯确定性片段（`with []`、无浮点非确定性、无递归发散），确保可直接翻译至 `M0-ANF` 与 Wall 2 `GFC1` 证明内核。
   - **静态构造义务**：将值 $e : T$ 构造为精化类型 $T_{\text{ref}}$ 时，在 `P6` 生成证明义务 $\Gamma \models P(e)$；`--strict` 模式下必须由 Wall 2 核验通过 `GFC1` 证书，否则可通过运行时构造器 `T.try_from(e) -> Result<T_ref, RefineErr>` 显式验证。
   - **子类型与蕴含**：任意精化类型无条件满足 `(type T when P) <: T`；若静态可证 $\forall x : T.\; P_1(x) \implies P_2(x)$，则 `(type T when P1) <: (type T when P2)`。
2. **长度索引数组 `[T; N]`**：其中 `N : Nat` 为编译期常量自然数。索引表达式 `arr[i]` 静态要求索引满足精化条件 `0 <= i < N`（由 `P6` 证明或经显式边界检查分支细化），从而在编译期消除越界陷阱（参见 `Gift15` Track C `zero_cost_erasure_equivalence`）。Zone A 中所有定长集合（`BoundedVec<T, N>`、`BoundedMap<K, V, N>`）均建立在 `[Option<T>; N]` 之上，满足严格静态栈内存上界。
3. **长度索引字符串 `Str<N>`**：表示最大字节容量为编译期常量 `N : Nat`、且始终保持合法 UTF-8 编码的定长字符串缓冲区（底层对应 `BoundedStr<N>`）。`Str<N>` 传递至只读视图函数时可零拷贝借用为不可变字节/文本切片，但不同容量 `Str<M>` 与 `Str<N>`（$M \ne N$）之间不构成隐式子类型，防止静默截断；容量转换必须显式调用 `widen<M>()`（要求 `N <= M`）或 `try_truncate<M>()`。

### 1.4 物理量纲、金融定点数与规范全序浮点（锚定 `Gift08`）

| 类型构造子 | 内部表示与参数约束 | 代数定律与编译期静态保证 | Lean 4 机械化锚点 |
| :--- | :--- | :--- | :--- |
| `Qty<D, S>` | 底层 `I128` 尾数；`D : Dim` 为 7 维 SI 指数向量 $\mathbb{Z}^7$；`S : Scale` 满足 $0 \le S \le 18$ | 量纲构成阿贝尔群 $(\mathbb{Z}^7, +, \vec{0})$：加减要求 $D_1 = D_2 \land S_1 = S_2$；乘法输出 `Qty<D1 + D2, S_out>`；除法输出 `Qty<D1 - D2, S_out>`；异量纲混算静态报 `E-TYP-MISMATCH` | `Gift08.dim_abelian_group`、`dim_mul_assoc`、`dim_div_mul_cancel` |
| `Decimal<S>` | 底层 `I128` 尾数乘 $10^{-S}$，硬约束 $0 \le S \le 18$ | 加法构成交换幺半群；跨标度乘除必须显式调用 `mul_quantize<S_out>(RoundMode)` / `div_quantize<S_out>(RoundMode)`，以 `I256` 单次舍入计算，满足多账户精确守恒 | `Gift08.decimal_add_comm`、`decimal_transfer_conservation`、`decimal_multi_entry_ledger_conservation` |
| `Money<C>` | 幽灵币种 `C: Currency` 绑定关联常量 `C::SCALE` | `Money<Usd> + Money<Eur>` 在 `P1.0` 静态拒绝，报 `E-TYP-CURRENCY-MISMATCH`；`C::SCALE` 在 `P3.5` 折叠为常量 `U8` | `Gift08` + `P3.5` 常量折叠 |
| `TotalF64` | 64 位规范位模式（`-0.0` 归一化为 `+0.0`，全 NaN 归一化为唯一 `CANON_QNAN = 0x7FF8_0000_0000_0000`） | 经 `totalOrderKey` 双射映射为 `UInt64` 严格全序；`Eq`/`Ord`/`Hash` 三者完全一致，可安全作为 `BTreeMap` 键与确定性重放（DST）数据负载 | `Gift08.neg_zero_eq_pos_zero`、`nan_unique`、`totalF64_eq_ord_hash_coherent` |

### 1.5 Mode-3 安全信息流与时态快照类型

Gift 将完整性、机密性与持久化时态一致性提升为类型系统的原生构造子。信息流安全遵循机密性格 $\mathcal{C} = \{\text{Public} \sqsubseteq_C \text{Secret}\}$ 与完整性格 $\mathcal{I} = \{\text{Verified} \sqsubseteq_I \text{Untrusted}\}$ 的双维度乘积格 $\mathcal{L} = \mathcal{C} \times \mathcal{I}$：

$$(c_1, \iota_1) \le_{\text{flow}} (c_2, \iota_2) \iff c_1 \sqsubseteq_C c_2 \;\land\; \iota_2 \sqsubseteq_I \iota_1$$

1. **`Untrusted<T>` 与 `Verified<T>`**：所有来自 Zone C 宿主边界、HTTP/RPC 入参或外部反序列化的数据在进入类型系统时强制具有 `Untrusted<T>` 类型。直接将 `Untrusted<T>` 传入 SQL 查询参数、Zone A 状态转移或权限判断点触发 `E-SEC-UNTRUSTED-SINK`。唯一合法的脱污路径是通过声明式 `TaintGate` 核验函数 `validate : Untrusted<T> -> Result<Verified<T>, GateErr>`，其输出承载 `Verified<T>` 静态凭证。
2. **`Secret<T>` 与递归机密传染谓词**：高机密数据（密钥、令牌、PII）由 `Secret<T>` 封装。类型系统递归定义结构传染谓词 $\mathrm{contains\_secret}(T)$：
   $$\begin{aligned}
   \mathrm{contains\_secret}(\text{Secret}\langle T \rangle) &= \mathsf{true} \\
   \mathrm{contains\_secret}(F(T_1, \dots, T_n)) &= \bigvee_{i=1}^{n} \mathrm{contains\_secret}(T_i) \qquad (F \in \{\text{Tuple}, \text{Record}, \text{Sum}, \text{Array}, \text{List}, \dots\}) \\
   \mathrm{contains\_secret}(\text{PrimTy}) &= \mathsf{false}
   \end{aligned}$$
   - **禁止隐式泄露（`E-IFC-SECRET-LEAK`）**：凡满足 $\mathrm{contains\_secret}(T)$ 的类型，静态禁止实现 `Display`、`Codec`、`Persist` 与未脱敏 `ObsSafe`（`derive(ObsSafe)` 自动覆写为 `"[REDACTED]"`），并禁止在 `std.crypto.ct` 之外调用 `size_of` / `layout_of`。
   - **禁止机密控制流（`E-SEC-SECRET-BRANCH`）**：禁止以 `Secret<Bool>` 作为 `if`/`match` 分支条件或以 `Secret<Int>` 作为数组索引，所有密文比较必须经恒定时间原语 `std.crypto.ct` 执行，满足终止不敏感非干涉性（TINI）。
3. **`StaleView<T>`**：当持久化状态机实例 `D<S>` 跨越 `PersistedCps` 的 `yield` / `await` 挂起点时，`P2.5` 自动将其在恢复点环境中的类型衰减为 `StaleView<D<S>>`。`StaleView<T>` 仅支持不可变字段投影，禁止作为状态转移接收者 `D.on_m(var x, ...)` 或写入汇点（触发 `E-STATE-STALE-ACROSS-YIELD` / `E-SEC-UNTRUSTED-SINK`），必须重新在 `Db.tx` 中经乐观锁 `(state_tag, version)` 校验刷新后方可恢复活跃 `D<S>`。

| 源类型 | 目标类型 / 汇点 | 合法性 | 强制机制 / 静态诊断码 |
| :--- | :--- | :---: | :--- |
| `Untrusted<T>` | `Verified<T>` | **仅经 `TaintGate`** | 必须通过声明式校验返回 `Result<Verified<T>, GateErr>` |
| `Untrusted<T>` | Zone A / SQL 汇点 | **禁止** | `E-SEC-UNTRUSTED-SINK` |
| `Secret<T>` | `Display` / `Codec` / `Persist` / `size_of` | **禁止** | `E-IFC-SECRET-LEAK`（含递归 `contains_secret(T)` 传染） |
| `Secret<Bool>` / `Secret<Int>` | `if` 条件 / `match` / 数组索引 | **禁止** | `E-SEC-SECRET-BRANCH`（须经 `std.crypto.ct` 恒定时间原语） |
| `D<S>` 跨 `PersistedCps` 挂起点 | `StaleView<D<S>>` | **自动衰减** | 挂起恢复后调用 `D.on_m` 报 `E-STATE-STALE-ACROSS-YIELD` |

---

## §2 双向类型推导与 Robinson MGU 合一

### 2.1 双向类型判断形式（Synth vs Check）

Gift 采用**局部双向类型推导（Local Bidirectional Type Inference）**结合**延迟一阶约束求解**，在保持线性时间复杂度与精准源码定位的同时，彻底消除 Hindley-Milner 全局隐式泛化导致的不可预测类型推断：

- **综合判断（Synthesis）**：$\Gamma; \Delta \vdash e \Rightarrow \tau \mid \varepsilon \mid \mathcal{C}$，在无外部期望类型时，自底向上综合表达式 $e$ 的主类型 $\tau$、效应行 $\varepsilon$ 与约束集 $\mathcal{C}$。
- **校验判断（Checking）**：$\Gamma; \Delta \vdash e \Leftarrow \tau_{\text{exp}} \mid \varepsilon \mid \mathcal{C}$，将外部期望类型 $\tau_{\text{exp}}$ 自顶向下推入表达式 $e$（穿透 `if`/`match` 分支、无标注闭包参数、`Ok`/`Err`/`Some`、`?` 操作符与管道 `|>`）。

### 2.2 核心双向推导规则

以下给出关键推导规则（省略透传的环境 $\Delta$，以 $\varepsilon_1 \oplus \varepsilon_2$ 表示效应行并集）：

$$\frac{x : \forall \vec{\alpha}.\;\tau \in \Gamma \qquad \vec{\beta}\;\text{fresh}}{\Gamma \vdash x \Rightarrow \tau[\vec{\beta}/\vec{\alpha}] \mid [] \mid \emptyset}\;\text{[S-Var]} \qquad \frac{\Gamma \vdash e \Leftarrow \tau \mid \varepsilon \mid \mathcal{C}}{\Gamma \vdash (e : \tau) \Rightarrow \tau \mid \varepsilon \mid \mathcal{C}}\;\text{[S-Anno]}$$

$$\frac{\Gamma \vdash e_1 \Rightarrow \tau_f \mid \varepsilon_1 \mid \mathcal{C}_1 \qquad \Gamma \vdash e_2 \Rightarrow \tau_a \mid \varepsilon_2 \mid \mathcal{C}_2 \qquad \alpha_r, \rho_f\;\text{fresh}}{\Gamma \vdash e_1(e_2) \Rightarrow \alpha_r \mid \varepsilon_1 \oplus \varepsilon_2 \oplus \rho_f \mid \mathcal{C}_1 \cup \mathcal{C}_2 \cup \{ \tau_f \doteq (\tau_a \to \alpha_r \;\text{with}\; \rho_f) \}}\;\text{[S-App]}$$

$$\frac{\Gamma \vdash f \Rightarrow \forall \vec{\alpha}.\;\tau \mid \varepsilon \mid \mathcal{C} \qquad |\vec{T}| = |\vec{\alpha}| \quad (\text{通配符 } \_ \text{ 分配新鲜变元 } \beta_i)}{\Gamma \vdash f.\langle \vec{T} \rangle \Rightarrow \tau[\vec{T}/\vec{\alpha}] \mid \varepsilon \mid \mathcal{C}}\;\text{[S-TypeApp]}$$

$$\frac{\Gamma \vdash e \Rightarrow \text{Result}\langle \tau_{\text{ok}}, \tau_{\text{err}} \rangle \mid \varepsilon \mid \mathcal{C} \qquad E_{\text{out}}\;\text{为当前函数声明错误类型}}{\Gamma \vdash e\;? \Rightarrow \tau_{\text{ok}} \mid \varepsilon \oplus [\text{Fail}\langle E_{\text{out}} \rangle] \mid \mathcal{C} \cup \{ \text{Into}\langle \tau_{\text{err}}, E_{\text{out}} \rangle \}}\;\text{[S-Try]}$$

$$\frac{\Gamma, x : \tau_1 \vdash e \Leftarrow \tau_2 \mid \varepsilon_b \mid \mathcal{C} \qquad \varepsilon_b \sqsubseteq \varepsilon_f}{\Gamma \vdash (x \Rightarrow e) \Leftarrow (\tau_1 \to \tau_2 \;\text{with}\; \varepsilon_f) \mid [] \mid \mathcal{C}}\;\text{[C-Lam]}$$

$$\frac{\Gamma \vdash e_c \Leftarrow \text{Bool} \mid \varepsilon_0 \mid \mathcal{C}_0 \qquad \Gamma \vdash e_1 \Leftarrow \tau \mid \varepsilon_1 \mid \mathcal{C}_1 \qquad \Gamma \vdash e_2 \Leftarrow \tau \mid \varepsilon_2 \mid \mathcal{C}_2}{\Gamma \vdash \text{if}\; e_c \;\{ e_1 \}\; \text{else}\; \{ e_2 \} \Leftarrow \tau \mid \varepsilon_0 \oplus \varepsilon_1 \oplus \varepsilon_2 \mid \mathcal{C}_0 \cup \mathcal{C}_1 \cup \mathcal{C}_2}\;\text{[C-If]}$$

$$\frac{\Gamma \vdash e \Rightarrow \tau_{\text{inf}} \mid \varepsilon \mid \mathcal{C} \qquad \tau_{\text{inf}} <: \tau_{\text{exp}}}{\Gamma \vdash e \Leftarrow \tau_{\text{exp}} \mid \varepsilon \mid \mathcal{C} \cup \{ \tau_{\text{inf}} <: \tau_{\text{exp}} \}}\;\text{[C-Sub]}$$

$$\frac{\Gamma \vdash e_1 \Rightarrow \tau_1 \mid \varepsilon_1 \mid \mathcal{C}_1 \qquad \Gamma, x : \tau_1 \vdash e_2 \Leftarrow \tau_2 \mid \varepsilon_2 \mid \mathcal{C}_2}{\Gamma \vdash \text{let}\; x = e_1 \;\text{in}\; e_2 \Leftarrow \tau_2 \mid \varepsilon_1 \oplus \varepsilon_2 \mid \mathcal{C}_1 \cup \mathcal{C}_2}\;\text{[C-Let]}$$

$$\frac{\Gamma \vdash e_i \Rightarrow \tau_i \mid \varepsilon_i \mid \mathcal{C}_i \quad (i = 1..n)}{\Gamma \vdash (e_1, \dots, e_n) \Rightarrow (\tau_1, \dots, \tau_n) \mid \bigoplus_{i=1}^n \varepsilon_i \mid \bigcup_{i=1}^n \mathcal{C}_i}\;\text{[S-Tuple]} \qquad \frac{\Gamma \vdash e_i \Rightarrow \tau_i \mid \varepsilon_i \mid \mathcal{C}_i \quad (i = 1..n)}{\Gamma \vdash \{ f_1: e_1, \dots, f_n: e_n \} \Rightarrow \{ f_1: \tau_1, \dots, f_n: \tau_n \} \mid \bigoplus_{i=1}^n \varepsilon_i \mid \bigcup_{i=1}^n \mathcal{C}_i}\;\text{[S-Record]}$$

$$\frac{\Gamma \vdash e_s \Rightarrow \tau_s \mid \varepsilon_0 \mid \mathcal{C}_0 \qquad \forall i \in 1..m.\; \text{patBind}(p_i, \tau_s) = \Gamma_i \land \Gamma, \Gamma_i \vdash e_i \Leftarrow \tau \mid \varepsilon_i \mid \mathcal{C}_i \qquad \mathcal{U}([p_1; \dots; p_m], [\_]) = \mathsf{false}}{\Gamma \vdash \text{match}\; e_s \;\{ p_1 \Rightarrow e_1, \dots, p_m \Rightarrow e_m \} \Leftarrow \tau \mid \varepsilon_0 \oplus \bigoplus_{i=1}^m \varepsilon_i \mid \mathcal{C}_0 \cup \bigcup_{i=1}^m \mathcal{C}_i}\;\text{[C-Match]}$$

**推导死角消除与单错误闭包 `?` 缺省律**：
1. **显式类型应用与通配符**：采用 LL(1) 无歧义后缀类型应用（`Json.decode.<Order>(raw)?` 或 `Json.decode<Order>(raw)?`；禁用 Rust `::<`，触发 `E-SYN-NO-TURBOFISH`）。`_` 占位符在 `let`、闭包返回标注与类型参数中分配新鲜合一变元，并接受外层校验类型反向约束。
2. **单错误闭包 `?` 回退**：若无标注闭包的返回错误变元 `?E` 在局部约束求解后仍未绑定，且闭包内所有 `?` 源错误均合一为单一具体类型 `E1`，则经反射律 `Into<E1, E1>` 默认闭合 `?E = E1`；若存在两个及以上不可合一的具体错误类型，立即报 `E-TYP-AMBIGUOUS-ERR`。

### 2.3 Robinson MGU 一阶合一与 Occurs-Check（锚定 `Gift32`）

约束集 $\mathcal{C} = [(\tau_1, \tau'_1), \dots, (\tau_m, \tau'_m)]$ 由一阶 Robinson 合一算法按序求解，定义 $\mathrm{unify}(\tau_1, \tau_2) \to \text{Option}\langle \sigma \rangle$：

$$\begin{aligned}
\mathrm{unify}(\tau, \tau) &= \mathrm{some}(\mathrm{id}) \\
\mathrm{unify}(\alpha, \tau) &= \text{if}\; \mathrm{occurs}(\alpha, \tau) \;\text{then}\; \mathrm{none} \;\text{else}\; \mathrm{some}([\alpha \mapsto \tau]) \\
\mathrm{unify}(\tau, \alpha) &= \mathrm{unify}(\alpha, \tau) \\
\mathrm{unify}(F(\vec{\tau}), F(\vec{\tau}')) &= \mathrm{unifyConstraints}(\mathrm{zip}(\vec{\tau}, \vec{\tau}')) \\
\mathrm{unify}(F(\vec{\tau}), G(\vec{\tau}')) &= \mathrm{none} \qquad (F \ne G)
\end{aligned}$$

列表约束求解 $\mathrm{unifyConstraints}((\tau_1, \tau_2) :: \mathcal{C}_{\text{rest}})$ 先计算 $\sigma_1 = \mathrm{unify}(\tau_1, \tau_2)$，再对剩余约束应用 $\sigma_1$ 递归求解得 $\sigma_2$，最终返回复合代换 $\sigma_2 \circ \sigma_1$。

`Gift32`（`Gift32_BidirectionalUnificationMgu.lean`）已机械化证明以下全套元定理：
- **Occurs-Check 不可满足性（`Gift32.occurs_check_unsat`）**：若 $\alpha$ 严格出现在 $\tau$ 内部，则对任意代换 $\sigma$ 必有 $|\sigma(\alpha)| < |\sigma(\tau)|$（`Gift32.occurs_strict_size_lt`），不存在任何有限类型合一子；算法必返回 `none`（`Gift32.unify_occurs_none`）。对于效应行变元 $\rho = [E \mid \rho]$，静定报 `E-EFF-RECURSIVE-ROW`。
- **可靠性与最一般性（`Gift32.unify_sound` / `Gift32.unify_mgu` / `Gift32.unifyConstraints_mgu`）**：若 $\mathrm{unifyConstraints}(\mathcal{C}) = \mathrm{some}\;\sigma$，则 $\sigma$ 合一 $\mathcal{C}$ 全部等式，且对任意其他合一子 $\sigma'$ 均存在残余代换 $\theta$ 使得 $\sigma' = \theta \circ \sigma$（在变元重命名意义下唯一，见 `Gift32.mgu_unique_up_to_instantiation`）。
- **双向应用可靠性（`Gift32.bidir_app_unify_sound`）**：将 MGU 代换 $\sigma$ 回填至 `[S-App]` 推导树后，所得具体化项严格满足核心声明式类型判断 `HasType`。

### 2.4 静态多态递归拒绝（`P1.5`, `E-TYP-POLY-RECURSION`）

为保证 `P3.5` 全量单态化必然终止，且在未调用的库函数中提前捕获无限实例化炸弹，`P1.5` 执行全局静态多态递归检测：

1. **调用图与 SCC 分解**：在所有泛型函数、`design` 方法、`coherent handle` 方法及提升闭包上构造单态化调用图 $G_{\text{mono}}$，以确定性 Tarjan 算法分解为强连通分量（SCC）。
2. **参数流图 $G_{\text{param}}(C)$ 构造**：对每个含环 SCC $C$，以二元组 `(fn_id, param_idx)` 为顶点，对环内每一次调用 $f\langle\alpha_1,\dots,\alpha_m\rangle \to g\langle\tau_1,\dots,\tau_k\rangle$ 建立带权有向边 $(f, i) \xrightarrow{w} (g, j)$：
   - $\tau_j$ 为闭/基类型（不含 $\alpha_i$）：不加边；
   - $\tau_j = \alpha_i$（恒等传递）：$w = 0$；
   - $\alpha_i$ 严格嵌套在构造子 $F(\dots, \alpha_i, \dots)$ 中（例如 `fn bad<T>(x: T) = bad(Some(x))`）：$w = +1$；
   - 通过一致性效应分发将 $E\langle C(T) \rangle$ 归约至 $E\langle T \rangle$（结构严格缩小）：$w = -1$；
   - **常量泛型漂移规则**：环内任意对常量泛型参数 `N` 的非恒等变换（如 `N + 1`、`N - 1`）一律视为不可静定边界漂移，直接静态拒绝。
| 调用实参形态 $\tau_j$（针对形参 $\alpha_i$） | $G_{\text{param}}(C)$ 边权 $w$ | 语义含义与典型样例 |
| :--- | :---: | :--- |
| 闭类型 / 基类型（不含 $\alpha_i$） | 无边 | 切断泛型深度增长（如 `f<I64>(x)`） |
| 恒等传递 $\tau_j = \alpha_i$ | $0$ | 单态递归（如 `fn id<T>(x: T) = id(x)`），合法 |
| 构造子嵌套 $F(\dots, \alpha_i, \dots)$ | $+1$ | 类型深度严格扩张（如 `bad(Some(x))`），成环即报 `E-TYP-POLY-RECURSION` |
| 一致性效应归约 $E\langle C(T) \rangle \to E\langle T \rangle$ | $-1$ | 结构严格递减（如 `Eq<List<T>>` 委派至 `Eq<T>`），合法 |
| 常量泛型非恒等变换（`N + 1` / `N - 1`） | 立即拒绝 | 常量边界漂移，环内一律静定报 `E-TYP-POLY-RECURSION` |

3. **正环判定与终止上界**：若 $G_{\text{param}}(C)$ 存在总权重严格大于 $0$ 的有向环（无负边时用嵌套 Tarjan $O(|V|+|E|)$ 检测；含 $-1$ 边时用 Bellman-Ford 检测），编译器立即抛出 `E-TYP-POLY-RECURSION`。无正环严格保证单态化深度受限于 $D_{\max} \le D_{\text{root}} + |V_C| \cdot D_{\text{ast}}$；`P3.5` 同时保留 `MAX_MONO_DEPTH = 32` 作为非环指数级链式展开的安全熔断器。

### 2.5 错误和类型 ACI 并集推导（`-> T ! E` 与 `| ..SubErr`）

Gift 将可恢复业务错误统一为代数和与 0-Shot 效应行：函数签名 `fn f(x: A) -> B ! E` 在 Core $\lambda_{\text{Gift}}$ 中脱糖为携带零次恢复效应 `Fail<E>` 的函数类型 $A \to B \;\text{with}\; [\text{Fail}\langle E \rangle, \dots]$。

1. **错误和展开与 ACI 规范化**：开放子错误展开语法 `type AppErr = Timeout | ..DbErr | ..AuthErr` 在 `P1.0` 扁平化为成员构造子集合的规范并集，严格满足**结合律（A）、交换律（C）与幂等律（I）**：
   $$(E_1 \mid E_2) \mid E_3 \equiv E_1 \mid (E_2 \mid E_3), \qquad E_1 \mid E_2 \equiv E_2 \mid E_1, \qquad E \mid E \equiv E$$
   若展开后的并集中存在同名异载构造子冲突，编译器静态报 `E-TYP-OVERLAP` 并要求显式限定别名。
2. **自动单射提升与精准减法**：若错误和集合满足 $E_{\text{sub}} \subseteq E_{\text{super}}$，编译器自动合成单射提升 `Into<E_sub, E_super>`，使 `[S-Try]` 中的 `?` 操作符零样板地将子错误提升至外层错误和；`on_err |pat| ...` 块对捕获的构造子子集 $E_{\text{handled}}$ 执行精准集合减法，使残余错误类型为 $E_{\text{in}} \setminus E_{\text{handled}}$。

---

## §3 子类型化与型变矩阵（Subtyping & Variance Table）

### 3.1 子类型偏序规则与极性复合代数

子类型关系 $T_1 <: T_2$ 是类型集合上的自反、传递预序，由以下核心公理生成：

$$\frac{}{T <: T}\;\text{[Sub-Refl]} \qquad \frac{T_1 <: T_2 \qquad T_2 <: T_3}{T_1 <: T_3}\;\text{[Sub-Trans]} \qquad \frac{}{\text{Never} <: T}\;\text{[Sub-Bot]}$$

$$\frac{}{( \text{type } T \text{ when } P ) <: T}\;\text{[Sub-Refined]} \qquad \frac{A = B}{\text{Ref}\langle A \rangle <: \text{Ref}\langle B \rangle}\;\text{[Sub-Ref]}$$

$$\frac{A_2 <: A_1 \qquad R_1 <: R_2 \qquad E_1 \subseteq E_2 \qquad \varepsilon_1 \sqsubseteq \varepsilon_2}{(A_1 \to R_1 \;!\; E_1 \;\text{with}\; \varepsilon_1) <: (A_2 \to R_2 \;!\; E_2 \;\text{with}\; \varepsilon_2)}\;\text{[Sub-Fn]}$$

$$\frac{\text{Attenuates}(C_1, C_2)}{C_1 <: C_2}\;\text{[Sub-Cap]} \qquad \frac{\text{Role}_1 <: \text{Role}_2}{\text{Session}\langle \text{Role}_1 \rangle <: \text{Session}\langle \text{Role}_2 \rangle}\;\text{[Sub-Role]}$$

**型变极性复合代数**：定义极性格 $\mathcal{V} = \{ \text{Cov}\;(\texttt{out}/+), \; \text{Contra}\;(\texttt{in}/-), \; \text{Inv}\;(\pm), \; \text{Bivar}\;(\emptyset) \}$，极性复合运算 $\otimes$ 满足：
- $\text{Cov} \otimes v = v$；
- $\text{Contra} \otimes \text{Cov} = \text{Contra}$，$\text{Contra} \otimes \text{Contra} = \text{Cov}$；
- $\text{Inv} \otimes v = \text{Inv}$（对所有 $v \neq \text{Bivar}$）；$\text{Bivar} \otimes v = \text{Bivar}$。

| $\otimes$（外层 \ 内层） | `Cov` (`+`) | `Contra` (`-`) | `Inv` (`±`) | `Bivar` (`∅`) |
| :--- | :---: | :---: | :---: | :---: |
| **`Cov` (`+`)** | `Cov` | `Contra` | `Inv` | `Bivar` |
| **`Contra` (`-`)** | `Contra` | `Cov` | `Inv` | `Bivar` |
| **`Inv` (`±`)** | `Inv` | `Inv` | `Inv` | `Bivar` |
| **`Bivar` (`∅`)** | `Bivar` | `Bivar` | `Bivar` | `Bivar` |

当名义类型声明显式型变注解（如 `Session<out Role: RoleSpec>`）时，`P1.0` 对类型定义体中该参数的每一次出现计算路径累积极性 $\bigotimes_i v_i$；若 `out` 参数出现在逆变或不变位置（如函数参数或 `Ref<T>` 内部），立即报 `E-VAR-POSITION-VIOLATION`。

### 3.2 全类型构造子型变矩阵

| 类型构造子 | 类型参数位置 | 型变极性 | 子类型方向与语义锁定说明 | 锚定定理 / 诊断码 |
| :--- | :--- | :---: | :--- | :--- |
| `fn(A) -> R ! E with ε` | 参数 `A` | **逆变（Contra）** | $A_2 <: A_1$（可安全接受更宽输入） | `Gift37.fn_contravariant_arg_covariant_ret` |
| `fn(A) -> R ! E with ε` | 返回 `R` / 错误 `E` / 行 `ε` | **协变（Cov）** | $R_1 <: R_2 \land E_1 \subseteq E_2 \land \varepsilon_1 \sqsubseteq \varepsilon_2$ | `Gift04.rowSub_trans` |
| `(A, B)` / 不可变 `Record` | 字段 `A`, `B` | **协变（Cov）** | $(A_1, B_1) <: (A_2, B_2)$ 当 $A_1 <: A_2 \land B_1 <: B_2$ | `Gift37.pair_covariant` |
| `Option<T>` / `Result<T, E>` | `T`, `E` | **协变（Cov）** | 不可变代数和构造子，保持各分量协变 | `Gift37.subsumption_preserves_safety` |
| `[T; N]` / `List<T>`（值语义） | 元素 `T`（`N` 严格相等） | **协变（Cov）** | 仅不可变值传递；数组长度常量 `N` 严格不变 | MVS-2A 值语义 |
| `Str<N>` | 容量常量 `N` | **严格不变（Inv）** | `Str<M> <: Str<N>` $\iff M = N$，防静默截断 | §1.3 显式 `widen` |
| **`Ref<T>` / `var T` 可变位置** | 被引用类型 `T` | **严格不变（Inv）** | `Ref<A> <: Ref<B>` $\iff A = B$（读写双通道锁定） | **`Gift37.ref_strictly_invariant`** |
| `Session<out Role>` | 角色 `Role` | **协变（Cov）** | `SystemAdmin <: OrgAdmin <: Member <: Viewer` | `E-EFF-ROLE-ESCALATION` |
| **`Db.Tx` / `Db` 能力句柄** | 能力格位置 | **衰减子类型** | `Db.Tx <: Db`（写事务单向衰减为只读查询能力） | **`Gift04.dbTx_attenuates_dbRead`** |
| `Verified<T>` / `Untrusted<T>` | 负载 `T` | **协变（Cov）** | 壳内协变，但 `Untrusted<T>` 与 `Verified<T>` 永不互为子类型 | `E-SEC-UNTRUSTED-SINK` |
| `Secret<T>` | 机密负载 `T` | **协变（Cov）** | 仅在 `Secret` 壳内协变，绝不可隐式脱壳为 `T` | `E-IFC-SECRET-LEAK` |
| `StaleView<T>` | 快照负载 `T` | **协变（Cov）** | 只读快照协变，且绝不可回升为活跃 `T` | `E-STATE-STALE-ACROSS-YIELD` |
| `Qty<D, S>` / `Decimal<S>` | 常量 `D`, `S` | **严格不变（Inv）** | 量纲与标度严格一致，转换须显式调用 `quantize` | `Gift08.dim_abelian_group` |
| `Money<C: Currency>` | 幽灵币种 `C` | **严格不变（Inv）** | 不同币种绝不可隐式协变或混算 | `E-TYP-CURRENCY-MISMATCH` |
| `Cont<A, B>`（1-Shot 延续） | 恢复输入 `A` / 结果 `B` | **A 逆变 / B 协变** | 与线性函数 $A \multimap B$ 极性一致，且受线性约束 | `Gift47` / `Gift04` |

### 3.3 `Ref<T>` 严格不变性锁定（锚定 `Gift37`）

在任何支持可变写入（`var` 借用与 `Ref<T>` 逻辑引用）的类型系统中，赋予可变引用协变或逆变均会立即破坏内存与精化类型安全。Gift 通过 `Gift37`（`Gift37_VarianceSubtypingInvariance.lean`）永久锁定 `Ref<T>` 的严格不变性：

1. **双侧不变充要定理（`Gift37.ref_strictly_invariant` / `Gift37.ref_sub_iff`）**：
   $$\text{Ref}\langle A \rangle <: \text{Ref}\langle B \rangle \iff A = B$$
   推论：`Ref<PosInt>` 与 `Ref<Int>` 既无协变子类型（`Gift37.sub_ref_posInt_int_false`），亦无逆变子类型（`Gift37.sub_ref_int_posInt_false`）。
2. **协变引用不安全反例（`Gift37.covariant_ref_unsound_counterexample`）**：假设错误地将 `Ref` 设为协变（$A <: B \implies \text{Ref}\langle A \rangle <: \text{Ref}\langle B \rangle$），即可构造如下别名破坏程序：
   - 分配 `r : Ref<PosInt> = new_ref(1)`；
   - 经协变子类型提升产生别名 `alias : Ref<Int> = r`；
   - 通过 `alias` 写入 `*alias := -5`（在 `Ref<Int>` 类型下完全合法）；
   - 通过原引用读取 `*r`，静态类型为 `PosInt`，运行时却求值出 `-5`，直接击穿精化不变量（`Gift37.posInt_eval_positive`）。
   在 Gift 规范类型系统中，该构造被 `Gift37.bad_alias_rejected_by_sound_typing` 静态拒绝；结合 `Gift37.subsumption_preserves_safety`，所有合法子类型提升均严格保持堆/存储类型良构性（Store Typing Preservation）。

### 3.4 能力衰减子类型 `Db.Tx <: Db` 与防提权定律（锚定 `Gift04`）

Gift 将外部能力建模为有限有向无环衰减偏序格（Capability Attenuation Poset），每个能力 $c$ 配备严格递减的权限秩 $\mathrm{capRank}(c) \in \mathbb{N}$ 与允许效应集 $\mathrm{capEffs}(c)$：

1. **单向衰减定律（`Gift04.dbTx_attenuates_dbRead` / `Gift04.fullNet_attenuates_allowlistNet`）**：
   $$\mathrm{Db.Tx} <: \mathrm{Db} \quad (\mathrm{Attenuates}(\mathrm{dbTx}, \mathrm{dbRead})), \qquad \mathrm{FullNet} <: \mathrm{AllowlistNet}$$
   持有事务写能力 `Db.Tx` 的调用方可直接调用仅要求只读查询能力 `with Db` 的子程序，编译器自动执行零开销静态衰减，且衰减过程严格保持效应集合单调包含（`Gift04.attenuation_sound_effRow`）。
```text
能力衰减偏序格（capRank 严格递减，仅允许自上而下子类型衰减）：
  Db.Tx (rank=2) ──▶ Db (rank=1) ──▶ None (rank=0)
  FullNet (rank=2) ──▶ AllowlistNet (rank=1) ──▶ None (rank=0)
  Session<SystemAdmin> <: Session<OrgAdmin> <: Session<Member> <: Session<Viewer>
```

2. **严格反提权定理（`Gift04.capability_no_escalation` / `Gift04.not_attenuates_dbRead_dbTx`）**：
   $$\forall c_1, c_2.\; \mathrm{Attenuates}(c_1, c_2) \land c_1 \neq c_2 \implies \mathrm{capRank}(c_2) < \mathrm{capRank}(c_1)$$
   因此绝不存在 `Db <: Db.Tx`、`AllowlistNet <: FullNet` 或 `None <: Db` 的提权路径（`not_attenuates_none_dbRead`）。同理，对协变角色会话 `Session<out Role>`，试图将 `Session<Member>` 宽化为 `Session<OrgAdmin>` 在 `P2.0` 静态触发 `E-EFF-ROLE-ESCALATION`。

---

## §4 行多态代数效应与零染色（Row-Polymorphic Algebraic Effects & Zero-Coloring）

### 4.1 效应行代数（Effect Row Algebra）

Gift 采用 Leijen 有序作用域效应行（Scoped Effect Rows），文法为：

$$\varepsilon ::= [] \;\mid\; [E_1, \dots, E_k] \;\mid\; [E_1, \dots, E_k \mid \rho]$$

其中 $E_i : \mathsf{Eff}$ 为具体效应构造子（如 `Db`、`Db.Tx`、`Clock`、`Fail<E>`、`Tenant<'t>`、`PersistedCps`），$\rho : \mathsf{Row}$ 为行尾多态变元。

$$\frac{}{[] \equiv_{\text{row}} []}\;\text{[Row-Refl]} \qquad \frac{E_1 \ne E_2}{[E_1, E_2 \mid \varepsilon] \equiv_{\text{row}} [E_2, E_1 \mid \varepsilon]}\;\text{[Row-Swap]} \qquad \frac{}{[E, E \mid \varepsilon] \equiv_{\text{row}} [E \mid \varepsilon]}\;\text{[Row-Idem]}$$

1. **集合等价与 ACI 代数（`Gift04`）**：基于成员谓词 `MemEff e R`、子行包含 `RowSub R1 R2` 与行等价 `RowEquiv R1 R2`，`Gift04` 机械化证明了 `rowUnion` 在 `RowEquiv` 下构成交换幂等幺半群（`rowUnion_comm_equiv`、`rowUnion_assoc_equiv`、`rowUnion_idem_equiv`、`rowUnion_empty_left_equiv`），空行 `[]` 为唯一底元素（`rowEmpty_sub`）。
2. **行差消除（`rowDiff`）与作用域遮蔽**：处理器捕获效应 $E$ 时执行行差 $R \setminus \{E\}$，满足 `not_memEff_rowDiff_self`（$E \notin R \setminus \{E\}$）与 `rowDiff_sub`（$R \setminus \{E\} \sqsubseteq R$）。若同行中存在同名作用域嵌套，内层处理器严格按最近词法栈帧消除最外层同名标签，外层同名标签保持原样继续向上传递。
3. **循环行禁止（`E-EFF-RECURSIVE-ROW`）**：行合一期间若生成自指约束 $\rho \doteq [E \mid \rho]$，触发 Occurs-Check 静态报 `E-EFF-RECURSIVE-ROW`。

### 4.2 隐式效应多态与零染色（Zero-Coloring）

传统 `async`/`await` 模型将函数空间永久撕裂为“同步”与“异步”两种互不兼容的颜色。Gift 通过**隐式行多态**彻底实现零染色（Zero-Coloring）：

1. **高阶函数默认行多态展开**：若高阶函数声明未显式书写 `with [...]` 子句（例如 `fn map<A, B>(xs: List<A>, f: fn(A) -> B) -> List<B>`），`P1.0` 自动细化为：
   $$\forall A, B, E, \rho.\; (\text{List}\langle A \rangle,\; A \to B \;!\; E \;\text{with}\; \rho) \to \text{List}\langle B \rangle \;!\; E \;\text{with}\; \rho$$
   回调 `f` 无论为纯计算、数据库查询、还是触发 `PersistedCps` 挂起，均可直接复用于同一 `map` 定义，无需维护 `map` / `map_async` / `try_map` 冗余变体。
2. **显式封闭规则**：若外层函数显式标注 `with [...]`（例如 `fn pure_fold(...) with []`），则其内部未标注 `with` 的回调参数默认封闭为纯函数 `with []`，阻止副作用渗入 Zone A 核心或纯算法。顶层函数不允许出现未在任何回调参数中出现的孤立行变元 `[..rho]`。
3. **`!CPS` 事务屏障与 Rank-2 租户品牌**：
   - 带有 `!CPS` 约束的同步原子域（典型为 `Db.tx`）静态禁止内部调用任何可挂起/可重试 CPS 效应（`Retry`、`timeout`、`yield`），违者报 `E-EFF-CPS-IN-NONCPS`，确保数据库事务连接绝不跨越网络等待挂起。
   - 多租户效应 `Tenant<'t>` 携带 Rank-2 存在型品牌 `'t`：禁止在已有 `Tenant` 环境内静默覆盖嵌套（`E-EFF-SHADOWED-TENANT`），并禁止携带 `'t` 的资源句柄逃逸出认证作用域（`E-EFF-TENANT-BRAND-MISMATCH`）。

### 4.3 作用域处理器（`with A + B`）与效应消除定律

函数签名通过 `with A + B` 声明所需效应行 $[A, B]$，并在词法边界经 `handle` 块安装处理器以消除效应：

```gift
handle Db with PostgresPool(cfg) + Clock with SystemClock in {
  transfer_funds(req)
}
```

1. **复合消除静态规则**：
   $$\frac{\Gamma \vdash e : \tau \;\text{with}\; \varepsilon_e \qquad \Gamma \vdash h : \text{Handler}(E, \tau, \varepsilon_h)}{\Gamma \vdash \text{handle}\; E \;\text{with}\; h \;\text{in}\; e : \tau \;\text{with}\; (\varepsilon_e \setminus \{E\}) \oplus \varepsilon_h}\;\text{[T-Handle]}$$
   复合处理器 `with A + B` 按从右到左的嵌套脱糖为 `handle A ... in (handle B ... in e)`，允许内部处理器 `B` 合法调用外部处理器 `A` 提供的能力。
2. **效应完全消除定理（`Gift04.handle_discharges_effect` / `Gift04.handle_sole_effect_pure`）**：若计算 $c$ 仅使用效应集 $R$，处理器 $h$ 仅使用 $R_h$，则 `handleEff e h c` 仅使用 $(R \setminus \{e\}) \cup R_h$；当 $R = \{e\}$ 且 $R_h = []$ 时，处理后的计算完全纯净（`UsesOnly ... []`），运行时绝不触发任何未处理效应操作（`Gift04.pure_comp_never_performs`）。若顶层入口 `main` 仍残留未消除的自定义效应，则报 `E-EFF-UNHANDLED`。

### 4.4 一次性延续线性度（One-Shot Continuation Linearity，锚定 `Gift47` & `Gift04`）

为同时保证 `PersistedCps` 崩溃恢复与 MVS-2A 无 GC 确定性析构（LIFO Drop），Gift 处理器**永久禁止多触发延续（Multi-Shot Continuations）**，所有捕获的延续 `k : Cont<A, B>` 必须遵守**精确一次性（Linear / 1-Shot）或零次取消（Affine + Mandatory Abort）**语义：

1. **小步捕获与恢复语义**：
   $$\begin{aligned}
   \text{handle}\; E \;\text{with}\; h \;\text{in}\; E_{\text{ctx}}[\text{perform}\; E.\text{op}(v)] &\longrightarrow h.\text{op}(v,\; k) \qquad \text{其中}\; k = \lambda x.\;\text{handle}\; E \;\text{with}\; h \;\text{in}\; E_{\text{ctx}}[x] \\
   \text{resume}(k, v_{\text{res}}) &\longrightarrow k(v_{\text{res}}) \qquad (\text{消费线性句柄 } k \text{，不可二次调用})
   \end{aligned}$$
2. **线性上下文严格分裂（`Gift47.Split`）**：延续句柄 `k` 位于线性上下文 $\Gamma_{\text{lin}}$ 中；复合表达式必须将 $\Gamma_{\text{lin}}$ 不相交分裂为 $\Gamma_1 \uplus \Gamma_2$（`Split Γ Γ₁ Γ₂`），禁止在两个分支或两个顺序子项中重复使用同一延续 `k`（违者报 `E-MEM-LINEAR-SPLIT`）。
3. **机械化线性安全定理**：
   - `Gift47.linear_exact_once_no_leak_no_double_use`：任意良类型线性表达式的执行轨迹中，每个线性资源恰好消费 $1$ 次（`countRes r trace = 1`）。
   - `Gift47.linear_double_use_rejected` 与 `Gift04.multishot_rejected`：同一处理器路径中两次调用 `resume(k, ...)` 在编译期即被静态拒绝，杜绝栈帧重复释放与状态分叉。
   - `Gift47.linear_leak_rejected`：若处理器路径不调用 `resume(k, v)`（提前中止、超时或错误短路），编译器自动在作用域退出前插入强制 `Abort(k)` 取消终结器，按精确 LIFO 顺序触发挂起帧内局部资源的析构与 Saga 补偿。
   - `Gift04.oneshot_handler_full_soundness`：联合证明一次性处理器同时满足效应消除、线性使用上界（$\le 1$）与纯计算无逃逸。

### 4.5 静态证据传递单态化（Evidence-Passing Monomorphization，锚定 `Gift15` Track D）

为彻底消除代数效应的运行时处理器栈线性遍历与堆闭包分配开销，`P3.5` 与 `P7` 执行**静态证据传递（Static Evidence Passing）**与**全量单态化**：

1. **证据传递变换（$\llbracket e \rrbracket_{\text{ev}}$）**：编译器将动态处理器栈 `stk : HandlerStack` 经 `compileEvidence(stk)` 静态折叠为固定映射表 `ev : StaticEvidence`：
   $$\begin{aligned}
   \llbracket \text{perform}\; E.\text{op}(v) \rrbracket_{\text{ev}} &= \text{ev}[E].\text{op}(\llbracket v \rrbracket_{\text{ev}}) \\
   \llbracket \text{handle}\; E \;\text{with}\; h \;\text{in}\; e \rrbracket_{\text{ev}} &= \llbracket e \rrbracket_{\text{ev}[E \mapsto h]}
   \end{aligned}$$
   `Gift15` 定理 `evidence_passing_equivalence` 证明动态栈求值 `evalDynHandler` 与静态证据求值 `evalStaticEvidence` 在所有程序上逐位等价。
2. **全量单态化与零动态分发定理**：`P3.5` 将静态证据表 `ev` 特化内联至目标函数体，生成纯表达式 `monomorphize(ev, p) : PureExpr`。`Gift15` 机械化证明：
   - `monomorphize_eq_static_evidence` / `monomorphize_zero_dispatch_equivalence`：单态化后的纯表达式与动态处理器栈语义严格等价；
   - `monomorphize_zero_dynamic_dispatch`：`pureDynamicDispatchCount (monomorphize ev p) = 0`，实现**零虚表（Zero-Vtable）、零动态分发、零运行时效应栈查找**。
3. **3 层零 `unsafe` 常量泛型去重**：为防 `[T; N]`、`Str<N>` 与 `Decimal<S>` 引起代码膨胀，`P3.5` 实施三层安全去重：(1) `Bounded*<..., N>` 经薄内联壳转为 `&[T]`/`&mut [T]` 委派至 `N`-擦除内部函数；(2) `Decimal<S>` / `Money<C>` 擦除幽灵币种与标度至单态核心算子；(3) 超过 40 个 SSA 操作的用户函数自动拆分为薄泛型壳与单态体，单函数实例超过 32 份时发 `W-CODEGEN-MONO-BLOAT`。

---

## §5 无 Trait 一致性多态、模式穷尽性与精确求值序

### 5.1 无 Trait 一致性多态与 RFC-2451 孤儿规则（锚定 `Gift11`）

Gift 彻底移除 `trait` / `impl` / `where` 独立语法机制，将类型类（Typeclass）与代数效应统一为**一致性效应（`coherent effect`）**及其全局唯一处理器 **`coherent handle`**。

| 维度 | `coherent effect` + `coherent handle`（纯数据代数） | 普通能力 `effect` + `handle ... in`（I/O 与权限） |
| :--- | :--- | :--- |
| **典型示例** | `Eq`, `Ord`, `Hash`, `Codec`, `Display`, `Default`, `Into<Src, Dst>`, `Currency` | `Db`, `Db.Tx`, `Clock`, `Http`, `Tenant<'t>`, `PersistedCps` |
| **孤儿与重叠检查** | **严格强制**（`E-TYP-ORPHAN`、`E-TYP-OVERLAP`） | **豁免**（支持测试替身与多实例词法注入） |
| **局部 `with` 覆盖** | **永久禁止**（`E-COH-LOCAL-ONLY` / `E-COH-NO-LOCAL-SHADOW`） | **核心机制**（词法作用域动态绑定） |
| **纯度要求** | 严格 `with []` 且 `!CPS`（`Codec` 允许 0-Shot `! CodecErr`） | 允许 I/O、异步挂起或 `!CPS` 事务屏障 |

1. **Per-`PkgId` RFC-2451 有序覆盖类型孤儿规则（`E-TYP-ORPHAN`）**：在展开所有类型别名后（关联类型与 `opaque type` 视为未覆盖），包 $P$ 中声明的 `coherent handle<α₁..αₘ> for E<T₁, ..., Tₙ>` 满足 `OrderedCoveredValid(G, d)` 当且仅当：
   $$\mathrm{owner}(E) = P \;\lor\; \exists k \in \{1, \dots, n\}.\; \Big(\mathrm{is\_local}(P, T_k) \;\land\; \forall j < k.\; \neg\mathrm{has\_uncovered\_param}(T_j)\Big)$$
   其中 $\mathrm{is\_local}(P, T_k)$ 当且仅当 $T_k$ 的头构造子为包 $P$ 拥有的名义 `type`；所有数据容器（`Option`/`List`/`Result`/`Box`）均**非** 基础透明类型（`fundamental`）。

   | 声明示例（位于下游包 `pkg_b`） | 判定结果 | 规则依据 / 诊断码 |
   | :--- | :---: | :--- |
   | `coherent handle for Eq<MyOrder>` | **合法** | $k=1$ 为本地类型 `MyOrder` |
   | `coherent handle for Into<DepErr, MyErr>` | **合法** | $T_1 = \text{DepErr}$ 无未覆盖类型参数，$T_2 = \text{MyErr}$ 为本地类型 |
   | `coherent handle<T> for Into<T, MyErr>` | **拒绝** | $T_1 = T$ 为未覆盖类型参数（`E-TYP-ORPHAN`） |
   | `coherent handle<T: Display> for Into<T, MyErr>` | **拒绝** | 与 `std.prim` 的 `Into<T, T>` 在忽略约束下合一重叠（`E-TYP-OVERLAP`） |

2. **开放世界重叠检查（`E-TYP-OVERLAP`）与全局唯一性（`Gift11`）**：`P1.5` 汇总所有传递依赖的 `.gift_iface` 一致性索引，对同一效应下任意两份 `coherent handle` 的规范参数元组 $(T_1, \dots, T_n)$ 执行**忽略所有泛型约束（Bound-Ignoring）的纯一阶 Robinson 合一**；只要存在合一子即报错 `E-TYP-OVERLAP`。`Gift11` 定理 `orphan_rule_global_coherence`、`ordered_covered_type_coherence` 与 `global_impl_uniqueness` 机械化证明：在任意无环包依赖图中，任何两包独立通过本地一致性与有序覆盖孤儿规则后，其并集永不冲突且解析全局唯一。
3. **单一 `Into<Src, Dst>` 与零特化宪章**：`std.prim` 仅提供单一反射通配实现 `coherent handle<T> for Into<T, T>`（无 `From`/`Into` 双重镜像），并**永久禁止特化（Zero Specialization）**。
4. **结构化 `derive` 与 Bootstrap 一致性**：`derive(Eq, Ord, Hash, Codec, Display, Default, ObsSafe)` 在 `P3.75` 经 `const` + `std.reflect` 脱糖为标准 `CoherentImplItem` 并进入同一一致性索引。`derive(Ord)` / `derive(Hash)` 强制要求同类型使用 `derive(Eq)` 以锁定 `Eq`/`Ord`/`Hash` 三者不变量一致（违者报 `E-TYP-DRV-SUPER-MISMATCH`）；标准库中所有可派生效应禁止声明通配实现（`E-TYP-DERIVABLE-BLANKET`），确保永不与用户本地名义类型重叠。

### 5.2 Maranget 模式矩阵穷尽性与冗余性判定（锚定 `Gift28`）

对任意 `match scrutinee { p₁ => e₁, ..., pₘ => eₘ }` 表达式，`P1.0` 将各分支组织为 $m \times 1$ 模式矩阵 $P$，通过 Maranget 有用性算法 $\mathcal{U}(P, \vec{q})$（对应 `Gift28.useful`）执行静态穷尽性与冗余性判定：

1. **特化矩阵 $\mathcal{S}(c, P)$ 与缺省矩阵 $\mathcal{D}(P)$**：对构造子 $c$（元数 $a = \mathrm{arity}(c)$），逐行变换定义如下：
   $$\mathrm{specializeRow}(c, [p_1, p_2, \dots, p_n]) = \begin{cases} \mathrm{some}([r_1, \dots, r_a, p_2, \dots, p_n]) & \text{若 } p_1 = c(r_1, \dots, r_a) \\ \mathrm{some}([\underbrace{\_, \dots, \_}_{a}, p_2, \dots, p_n]) & \text{若 } p_1 = \_ \\ \mathrm{none} & \text{若 } p_1 = c'(\dots) \land c' \ne c \end{cases}$$
   缺省矩阵 $\mathcal{D}(P)$ 仅保留首列为 `_` 的行并删除首列。
2. **有用性递归定义 $\mathcal{U}(P, \vec{q})$**：
   - 基例：若 $\vec{q} = []$，当且仅当 $P$ 为空（0 行）时返回 $\mathsf{true}$；
   - 构造子头：若 $q_1 = c(r_1, \dots, r_a)$，返回 $\mathcal{U}(\mathcal{S}(c, P), [r_1, \dots, r_a, q_2, \dots, q_n])$；
   - 通配符头：若 $q_1 = \_$，当 $P$ 首列覆盖目标类型的完整构造子签名 $\Sigma$（`isCompleteSignature`）时返回 $\bigvee_{c \in \Sigma} \mathcal{U}(\mathcal{S}(c, P), [\underbrace{\_, \dots, \_}_{\mathrm{arity}(c)}, q_2, \dots, q_n])$；否则返回 $\mathcal{U}(\mathcal{D}(P), [q_2, \dots, q_n])$。
   - 递归严格沿字典序测度 $(\mathrm{matrixCtorCount}(P), |\vec{q}|)$ 良基下降，必然终止。
   - **判定示例**：设三构造子代数和 `type Status = Pending | Active(I64) | Closed`，若 `match s { Pending => ..., Active(n) => ... }` 缺失 `Closed` 分支，则 $\mathcal{S}(\text{Closed}, P) = []$（空矩阵），从而 $\mathcal{U}(P, [\_]) = \mathcal{U}(\mathcal{S}(\text{Closed}, P), []) = \mathsf{true}$，编译器报 `E-TYP-EXHAUSTIVENESS` 并精确构造反例模式 `Closed`；反之若在全覆盖后追加 `_ => ...`，因 $\mathcal{U}(P_{<3}, [\_]) = \mathsf{false}$，立即标记为不可达冗余分支。

3. **机械化穷尽性、冗余性与决策树编译定理（`Gift28`）**：
   - **穷尽性（`E-TYP-EXHAUSTIVENESS`）**：模式列表穷尽当且仅当 $\mathcal{U}(P, [\_]) = \mathsf{false}$。`Gift28.maranget_exhaustiveness_sound` 保证穷尽时对所有良类型值必存在匹配分支；`Gift28.maranget_exhaustiveness_complete` 保证不穷尽时必可构造真实反例值并在诊断中打印精确缺失模式。
   - **冗余臂检测**：第 $i$ 条分支冗余当且仅当 $\mathcal{U}(P_{<i}, [p_i]) = \mathsf{false}$。`Gift28.maranget_redundancy_never_reached` 保证被判冗余的分支在任意合法输入下永不可达。
   - **决策树编译等价（`Gift28.dtree_compilation_equiv` / `Gift28.dtree_exhaustive_never_fails`）**：`compileDTree` 生成的扁平决策树 `DTree` 在所有良类型值上与按序扫描 `firstMatch` 严格等价，且穷尽决策树永不触发匹配失败。

### 5.3 精确求值序与小步操作语义（Strict Left-to-Right CBV，锚定 `Gift01`）

为保证确定性重放（DST）、MVS-2A 借用安全与效应触发顺序的跨平台唯一性，Gift 严格锁定**从左到右按值调用（Strict Left-to-Right Call-by-Value）**求值序，杜绝一切未指明求值顺序（Unspecified Evaluation Order）：

1. **规范值文法（`GiftCore.IsValue`）**：字面量、`()`、闭包 `fn(x) => e`、全为值的元组 `(v₁, ..., vₙ)`、全为值的记录 `{ f₁: v₁, ..., fₙ: vₙ }` 与全为值的构造子应用 `C(v₁, ..., vₙ)`。规范值不可再归约（`GiftCore.val_irreducible`）。
2. **求值上下文 $E[\cdot]$ 与核心小步归约规则**：
   $$\begin{aligned}
   E[\cdot] &::= [\cdot] \;\mid\; E(e_2) \;\mid\; v_1(E) \;\mid\; E \;\text{op}\; e_2 \;\mid\; v_1 \;\text{op}\; E \\
            &\mid\; (v_1, \dots, v_{i-1}, E, e_{i+1}, \dots, e_n) \;\mid\; \{ f_1: v_1, \dots, f_i: E, \dots \} \\
            &\mid\; \text{let}\; x = E \;\text{in}\; e \;\mid\; \text{if}\; E \;\{ e_1 \}\; \text{else}\; \{ e_2 \} \;\mid\; \text{match}\; E \;\{ \text{arms} \} \\
            &\mid\; E\;? \;\mid\; \text{handle}\; \text{Eff}\; \text{with}\; h \;\text{in}\; E
   \end{aligned}$$
   $$\frac{e \longrightarrow e'}{E[e] \longrightarrow E[e']}\;\text{[E-Cong]} \qquad \frac{}{\text{(fn(}x\text{) => }e\text{)}(v) \longrightarrow e[v/x]}\;\text{[E-Beta]} \qquad \frac{}{\text{let } x = v \text{ in } e \longrightarrow e[v/x]}\;\text{[E-Let]}$$
   $$\frac{}{\text{Ok}(v)\;? \longrightarrow v}\;\text{[E-TryOk]} \qquad \frac{}{\text{Err}(v)\;? \longrightarrow \text{perform}\; \text{Fail}.\text{raise}(\text{into}(v))}\;\text{[E-TryErr]}$$
   - **函数调用与管道**：先求值被调函数，再严格按源码顺序自左向右依次求值所有实参（含 call-site `var` 路径）；管道 `e1 |> f(e2)` 等价脱糖为 `let __t = e1; f(__t, e2)`，保证上游先于下游实参求值。
   - **逻辑短路与块析构序**：`&&` 与 `||` 为唯一惰性二元操作符；块表达式 `{ s₁; ...; sₙ }` 严格顺序求值；离开任意词法作用域时，局部绑定按初始化逆序执行严格 **LIFO** 析构。
3. **核心安全元定理（`Gift01` 机械化锁定）**：
   - **单步确定性（`GiftCore.step_deterministic`）**：纯核心归约中若 $e \longrightarrow e_1$ 且 $e \longrightarrow e_2$，则 $e_1 = e_2$。
   - **进展性（`GiftCore.progress`）**：若 $\emptyset \vdash e : T \mid \varepsilon$，则 $e$ 要么是规范值、要么是已触发效应/失败信号 `fail k`、要么存在唯一一步归约 $e \longrightarrow e'$。
   - **保型性（`GiftCore.preservation` / `GiftCore.multi_step_soundness`）**：若 $\emptyset \vdash e : T \mid \varepsilon$ 且 $e \longrightarrow^* e'$，则 $\emptyset \vdash e' : T \mid \varepsilon$ 且永不卡死；当 $\varepsilon = []$ 时，程序永不触发未捕获失败（`GiftCore.pure_never_fails`）。

---

## §6 静态语义诊断码与 Lean 4 机械化定理总索引

| 规范条款 | 关键诊断码 | 所属 Pass | Lean 4 机械化模块与核心定理 |
| :--- | :--- | :---: | :--- |
| §1.2 `Never` 与核心安全 | `E-TYP-UNCHECKED-OVERFLOW` | `P1.0` | `Gift01`: `never_uninhabited`, `step_deterministic`, `progress`, `preservation`, `pure_never_fails` |
| §1.4 量纲/定点/全序浮点 | `E-TYP-CURRENCY-MISMATCH` | `P1.0` | `Gift08`: `dim_abelian_group`, `decimal_transfer_conservation`, `totalF64_eq_ord_hash_coherent` |
| §1.5 Mode-3 安全与时态 | `E-SEC-UNTRUSTED-SINK` / `E-IFC-SECRET-LEAK` / `E-SEC-SECRET-BRANCH` / `E-STATE-STALE-ACROSS-YIELD` | `P2.5` / `P3.0` | `Gift07`（TINI/CT）与 `Gift05`（`PersistedCps` 弱双模拟） |
| §2.2–§2.3 双向推导与 MGU | `E-SYN-NO-TURBOFISH` / `E-TYP-AMBIGUOUS-ERR` | `P1.0` | `Gift32`: `unify_sound`, `unify_mgu`, `occurs_check_unsat`, `bidir_app_unify_sound` |
| §2.4 静态多态递归拒绝 | `E-TYP-POLY-RECURSION` | `P1.5` | $G_{\text{param}}(C)$ 正环检测 + `MAX_MONO_DEPTH = 32` 熔断 |
| §3.2–§3.3 `Ref<T>` 严格不变性 | `E-VAR-POSITION-VIOLATION` | `P1.0` | `Gift37`: `ref_strictly_invariant`, `covariant_ref_unsound_counterexample`, `subsumption_preserves_safety` |
| §3.4 能力衰减 `Db.Tx <: Db` | `E-EFF-ROLE-ESCALATION` | `P2.0` | `Gift04`: `dbTx_attenuates_dbRead`, `capability_no_escalation`, `attenuation_sound_effRow` |
| §4.1–§4.4 行多态效应与线性度 | `E-EFF-UNHANDLED` / `E-EFF-CPS-IN-NONCPS` / `E-EFF-RECURSIVE-ROW` / `E-MEM-LINEAR-SPLIT` | `P2.0` / `P4` | `Gift04`: `handle_discharges_effect`, `oneshot_handler_full_soundness`; `Gift47`: `linear_exact_once_no_leak_no_double_use` |
| §4.5 静态证据传递单态化 | `W-CODEGEN-MONO-BLOAT` | `P3.5` | `Gift15`: `evidence_passing_equivalence`, `monomorphize_zero_dispatch_equivalence`, `monomorphize_zero_dynamic_dispatch` |
| §5.1 一致性与 RFC-2451 孤儿规则 | `E-TYP-ORPHAN` / `E-TYP-OVERLAP` / `E-TYP-DRV-SUPER-MISMATCH` / `E-TYP-DERIVABLE-BLANKET` | `P1.5` | `Gift11`: `orphan_rule_global_coherence`, `ordered_covered_type_coherence`, `global_impl_uniqueness` |
| §5.2 Maranget 模式穷尽性 | `E-TYP-EXHAUSTIVENESS` | `P1.0` | `Gift28`: `maranget_exhaustiveness_sound`, `maranget_exhaustiveness_complete`, `maranget_redundancy_never_reached`, `dtree_compilation_equiv` |
