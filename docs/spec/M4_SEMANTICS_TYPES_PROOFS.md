---
id: SPEC-M4
status: frozen
cell: I1,I3,I4->O1,O2,O3/Safety+Liveness+Hyperproperty
discipline: Verification/TypeTheory-Numerics-Security
axis: Soundness-Honesty
owns_goals: [G-05, G-06, G-07, G-08, G-10, G-11]
covers_goals: [G-05, G-06, G-07, G-08, G-10, G-11, G-14, G-15, G-19]
---

# M4 · 静态语义、两相证明、安全与独立 Wall 2 规约（$\text{HIR} \to \text{Verified CoreIR}$）

> 隶属 [总纲](./00_CONSTITUTION_AND_NUMBERS.md)。主责第 2 跳 $S \to T$ 全四公理 `G-05`–`G-08` 与第 3 跳 `G-10`、`G-11`，协覆盖 `G-14`（`Perceus`/Zone C 健全性语义侧）、`G-15`（策略闸门）、`G-19`（`decide` 待决洞类型）。标的唯一归属契约见 [`SPEC-M8` §2.1](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)。本规约按 [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 完成恢复格、证据格交运算、最小封闭名义协议、词法租约区域、扁平安全乘积格、名义货币与良基停机语义的统一收口。

## 1. 两相严格解耦、最小封闭名义协议与显式错误传播

1. **Phase 1（零 SMT 可判定结构合一与最小封闭名义协议）**：
   - 采用双向 Rank-1 Hindley-Milner 类型推导 + 代数效应行 + **最小封闭名义协议（Minimal Closed Nominal Protocols）**，绝不调用 SMT，保证亚 50ms 交互响应；
   - **最小封闭名义协议集**：语言内置且封闭的 5 项名义协议为 `Eq`、`Ord`、`Hash`、`Codec`、`Add`，替代无约束结构方法包承担容器有序性、等价性、哈希、线缆编解码与代数加法多态；
   - **RFC-2451 孤儿规则与全局一致性**：协议实现遵循 RFC-2451 有序覆盖类型孤儿规则（协议或目标类型中至少存在一个未被外部类型构造子覆盖的本包局部类型），结合 [`SPEC-M3`](./M3_SCOPE_MODULE_EDITION.md) 的单版本 MVS 依赖图，保证全程序任意类型至多存在唯一规范协议实例（杜绝 `BTreeMap` 比较器分裂等一致性破缺）；
   - 静态禁止多态递归（`E-TYP-POLY-RECURSION`）与运行期 `Any`/类型反射（`E-TYP-NO-RUNTIME-TYPE-INSPECT`），严格保全雷诺兹参数自由定理（Reynolds' Parametricity）。
2. **Phase 2（伽罗瓦抽象解释 + 良基停机 + Wall 1/2）**：
   - 在 Phase 1 定型后的单态 MIR 上运行 `Karr ⊗ Octagon ⊗ Interval` 抽象解释、依赖区间索引擦除（`E-VER-INDEX-UNPROVED`）、`while cond decreases m` 良基停机证明与 `GFC1 v2` 证书生成。
3. **纯意图目标函数原则（`lex-min(V1=0, J2)`）与 `FE-04` 外部 `port` 边界防火墙**：
   - **机器可派生工程约束全面提升至编译器目标函数**：依据 [`00_CONSTITUTION_AND_NUMBERS.md`](./00_CONSTITUTION_AND_NUMBERS.md) §1.9 与 [`M2_SYNTAX_CST_FMT.md`](./M2_SYNTAX_CST_FMT.md) §1.1，所有可由编译器确定性推导的工程要求——整型位宽（`u8..i128`）、生命周期（`'a`）、借用模式（`&`/`&mut`）、`async` 染色、Trait 约束、内部 `Param`/`Field`/`TypeFieldDecl` 上可推导的 `: Type` / `: Int` 标注（见 [`grammar.ebnf`](./ref/grammar.ebnf)），以及纯值或可推导内部路径上的冗余 `Outcome` / `Ok(...)` 机械包装——一律从人类表层语法提升至编译器的字典序目标函数 `lex-min(V1=0, J2)`，在满足硬可行域 $V_1 = 0$ 的前提下自动求解与合成；
   - **显式领域/量纲类型内部可选、外部 `port` 唯一强制**：显式领域类型与物理/货币量纲类型在内部 `Param`、`Field`、`TypeFieldDecl` 与局部绑定（`x = expr` / `bind x = expr` / `bind x: T = expr`）上保持**可选（Optional）**，仅供提升内部清晰度或锚定空集合/字面量推导；**仅在外部 `port`（Zone C / FFI）边界强制要求显式类型标注**（`E-TYPE-BOUNDARY-SIGNATURE-REQUIRED`），将跨区 FFI 类型错误传播半径锁定为 $1$；
   - **冗余 `Outcome`/`Ok(...)` 包装消去与四态边界守恒**：在无四态恢复歧义的内部函数中，编译器依据 `lex-min(V1=0, J2)` 消去强制手写的冗余 `Outcome`/`Ok(...)` 包装样板；一旦涉及 `within` 预算域或 Zone B/C 分布式恢复边界，仍严格保持完整四态恢复格 `Outcome<T, E>`（`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`）。
4. **显式 `?` 传播语义与显式错误映射（废止脆弱唯一变体隐式 `?`）**：
   - 废止早期"唯一单载荷变体由 `?` 自动隐式上抬"规则——该规则在上游枚举新增同载荷变体时会引发远距调用点静默失效；
   - `?` 仅对三类规范载体定义精确的同类型早退传播语义：
     - **`Result<T, E>?`**：对 `Ok(v)` 解包为 `v`；对 `Err(e)` 以相同错误类型 `E` 早退外层 `Result<_, E>` 函数；
     - **`Outcome<T, E>?`**：对 `Ok(v)` 解包为 `v`；对 `Fail(e)`、`Cancel`、`Halt` 保持原状态标签早退外层 `Outcome<_, E>` 函数，严禁将 `Cancel` 或 `Halt` 静默降格为 `Fail`；
     - **`Option<T>?`**：对 `Some(v)` 解包为 `v`；对 `None` 早退外层 `Option<_>` 函数；
   - 跨错误类型转换一律通过显式 `.map_err(...)` 或显式 `match` 完成（例如 `inner().map_err(OuterErr.Inner)?`），零隐式 `From` 魔术且重构完全局部化。

## 2. 跨特性安全防线与五套有界格公理

### 2.1 五套属性的有界格公理（`TR-27` & `ADR-072`/`ADR-074`）

多分支汇合（`when`/`match`）与调用组合的静态属性**禁止**依赖书写顺序，语言内 5 套核心属性全部公理化为满足交换律、结合律与幂等律的有界格 $(L, \sqcup, \sqcap, \bot, \top)$。需特别区分：**风险/边界/不确定性属性按上确界（$\sqcup$）汇合，而证据可信度属性严格按下确界（$\sqcap$）汇合**：

| 格 | 元素链 | 规范汇合算子 | 判据 / 失败面 |
| :--- | :--- | :---: | :--- |
| **分区格** | $Z_A \sqsubset Z_B \sqsubset Z_C$ | $\sqcup$（上确界，更宽分区） | 分区提升须显式标注；隐式跨界报 `E-ZON-FFI-IN-ZONE-A` / `E-ZON-FFI-IN-ZONE-B` |
| **可见性格** | `private` $\sqsubset$ `pkg` $\sqsubset$ `workspace` $\sqsubset$ `public` | $\sqcup$（上确界，见 [`SPEC-M3`](./M3_SCOPE_MODULE_EDITION.md)） | `_UpperIdent`/`_LowerIdent` 与 `gift.toml [exports]` 推导；越权报 `E-VIS-PRIVATE` / `E-VIS-ESCAPE` |
| **证据格** | `Draft` $\sqsubset$ `Guarded` $\sqsubset$ `Dst` $\sqsubset$ `Proven` | **$\sqcap$（下确界，严格保守）** | `decide` 待决洞与低证据依赖经 $\sqcap$ 单调下拉，封死空洞证明（`E-VER-PROOF-LAUNDERING`） |
| **恢复格** | `Ok` $\sqsubset$ `Fail` $\sqsubset$ `Cancel` $\sqsubset$ `Halt` | $\sqcup$（上确界，许可更窄） | 具体化为唯一规范类型 `Outcome<T, E>`；**仅 `Fail` 可自动重试**，`Cancel`/`Halt` 禁自动重试 |
| **安全乘积格** | `Qual<T, C, I>`（$\mathcal{C} \times \mathcal{I}$） | 分量各自取 $\sqcup$ | 扁平交换乘积律，彻底消除嵌套包装器爆炸，禁跨分量抵消 |

**实现现状（诚实边界）**：`Outcome4` 在 `crates/gift-v1-frontend/src/analysis/recovery_algebra.rs` 与 `crates/gift-v1-frontend/src/analysis/structured_concurrency_lowering.rs` 中仍存在两份历史定义；必须将其合并并收口至以 `recovery_algebra` 为唯一权威 owner 的规范类型 `Outcome<T, E>` 后，本节才算端到端机检闭合。

### 2.2 `Outcome<T, E>` 四态定序与重试许可定律（修正 `Retryable` 倒置）

按 `ADR-072`/`ADR-074`，废止旧版 `DomainErr`/`Retryable`/`FatalUnknown` 别名映射及其将 `Cancel` 错映为 `Retryable` 的倒置矛盾，全语言唯一锁定四态代数类型：

$$\texttt{Outcome<T, E>} ::= \texttt{Ok}(T) \mid \texttt{Fail}(E) \mid \texttt{Cancel} \mid \texttt{Halt}$$

四态偏序由可判据的**许可单调收缩公理**唯一确定——合并两个分支不得凭空增加调用方的操作许可：

$$\forall a, b:\ \text{Perm}(a \sqcup b) \subseteq \text{Perm}(a) \cap \text{Perm}(b)$$

| 结果态 | 可当作成功 | 允许自动重试 | 允许对账后重发 | 语义依据 |
| :--- | :---: | :---: | :---: | :--- |
| **`Ok(T)`** | ✔ | ✔ | ✔ | 已确定提交，结果已知 |
| **`Fail(E)`** | ✘ | ✔ | ✔ | 领域明确拒绝，**确认未写入**；在幂等前提下为**唯一允许自动重试的错误态** |
| **`Cancel`** | ✘ | ✘ | ✔ | 超时、竞速落败或兄弟任务中止：**可能已部分提交**，直接重试会导致重复扣款或双写 |
| **`Halt`** | ✘ | ✘ | ✘ | 不变式破坏或不可恢复故障，只允许中止并上报 |

由此许可集严格单调收缩 $\text{Perm}(\texttt{Halt}) \subsetneq \text{Perm}(\texttt{Cancel}) \subsetneq \text{Perm}(\texttt{Fail}) \subsetneq \text{Perm}(\texttt{Ok})$，唯一确立格序：

$$\texttt{Ok} \sqsubset \texttt{Fail} \sqsubset \texttt{Cancel} \sqsubset \texttt{Halt}$$

1. **自动重试门禁**：任何自动重试组合子或策略仅允许对 `Fail(E)` 触发；对 `Cancel` 或 `Halt` 绑定自动重试均静态拒绝（`E-REC-FORBIDDEN-AUTO-RETRY`）。
2. **并运算保守性**：$\texttt{Fail} \sqcup \texttt{Cancel} = \texttt{Cancel}$，保留"至少一条路径处于未知提交态"的事实，阻止下游误判为可安全重试；$\texttt{Halt}$ 作为顶元吸收一切状态。
3. **唯一 owner 约束**：`recovery_algebra` 为该四态代数及其 8 条律（R1–R8）的唯一规范 owner，`structured_concurrency_lowering` 仅允许投影消费，跨类型 4×4 穷举一致性由 `outcome4_lattice_conformance_tests` 守门。

### 2.3 扁平交换安全乘积格 `Qual<T, C, I>` 与词法 `with_lease` RAII 区域

1. **消除安全包装器爆炸——扁平交换乘积格 `Qual<T, C, I>`**：
   - 将保密性（$\mathcal{C}: \texttt{Public} \sqsubset \texttt{Secret}$）与完整性（$\mathcal{I}: \texttt{Trusted} \sqsubset \texttt{Untrusted}$）统一建模为单一扁平修饰类型 `Qual<T, C, I>`；
   - `Secret<T>` $\equiv$ `Qual<T, Secret, Trusted>` 与 `Untrusted<T>` $\equiv$ `Qual<T, Public, Untrusted>` 仅为规范类型别名；
   - 嵌套修饰按扁平交换乘积律自动规范化，彻底消除 `Secret<Untrusted<T>>` 与 `Untrusted<Secret<T>>` 的类型错配与嵌套拆包爆炸：

     $$\texttt{Qual}\langle\texttt{Qual}\langle T, c_1, i_1\rangle, c_2, i_2\rangle \equiv \texttt{Qual}\langle T, c_1 \sqcup c_2, i_1 \sqcup i_2\rangle$$

   - 字符串插值严格遵守乘积格同态：`C = Secret` 静态禁止进入插值（`E-SEC-SECRET-IN-INTERP`）；`I = Untrusted` 插值结果自动染毒为 `Qual<Text, Public, Untrusted>`。
2. **解决 `OneShotLease` 与早退冲突——词法 `with_lease` RAII 区域**：
   - 为避免裸线性租约句柄在 `?`、`check ... else`、`break` 等早退路径上发生泄漏或迫使调用方手工编写重复清理分支，语言锁定词法作用域区域原语：

     ```text
     with_lease(acquire_expr) { |lease| body }
     ```

   - **严格一次清理保证（Exact-Once Cleanup）**：编译器将 `with_lease` 降级为结构化作用域帧，保证在 `body` 的**全部退出边**——正常返回、`?` 早退（`Err`/`Fail`/`Cancel`/`Halt`/`None`）、`check ... else { Never }` 以及循环 `break`/`continue`——均确定性执行**有且仅有一次**租约释放/归还；
   - **非逃逸二等句柄**：绑定变量 `lease` 为作用域受限的二等值，严禁作为返回值传出、存入实体字段或被逃逸闭包捕获（违反报 `E-EFF-LEASE-ESCAPE`）。

### 2.4 五条跨特性防线与 `old(...)` 足迹快照

- **作用域闭包非逃逸**：捕获局部 `port`/`bind` 或 `with_lease` 句柄的闭包严禁逃逸出作用域（`E-EFF-CLOSURE-ESCAPE` / `E-EFF-LEASE-ESCAPE`）；
- **跨挂起 `StaleView<E>` 衰减**：跨越可挂起 `port` 的实体绑定自动衰减为只读 `StaleView<E>`，防止 TOCTOU 盲写（`E-TYP-STALE-AFTER-SUSPEND`）；
- **插值污点同态**：受 `Qual<T, C, I>` 乘积格统一约束，杜绝密文外泄与不可信数据静默漂白；
- **事务不变式原子性与帧规则**：实体变迁启动首个 `<-`/`+=`/`-=` 后，在不变式重新闭合前静态禁绝可观察外部 `port` 与重入调用（`E-VER-INVARIANT-BROKEN-AT-CALL`）；仅重验与写足迹相交的不变式（分离逻辑帧规则）；
- **`match` 守卫只读借用**：`when` 守卫内绑定变量仅授予共享不可变借用，杜绝部分移动；
- **`old(...)` 只读足迹快照（`SH-17`）**：`keep φ(old(x))` 仅按 `old(·)` 的自由变量足迹精准保存被引用字段（标量按值、大容器按共享只读视图），验证通过后在 Release 构建中彻底擦除（运行期 0 字节拷贝）；`old` 内严禁副作用调用、`<-`/`+=`/`-=` 或跨挂起 `port`。

### 2.5 一等函数值、无捕获 Lambda 与类型成员

> **落地门禁**：此节定义目标语义。只有当规范 Program/THIR/MIR、Stage 5 验证及 Stage 6 VM/Rust-0 消费路径都保留相同结构并通过端到端正向、负向和边界验证后，才算实现完成；CST/HIR 解析或 Rust 文本发射测试不单独构成语言支持。

- **结构化函数类型**：`Fn(A, B) -> C` 在 CST/HIR/THIR 中表示为参数类型序列与返回类型；函数指针在 Rust-0 中为 `Copy`。函数值调用先按此结构检查参数个数与类型，再进入 MIR / 后端。
- **Zone A 闭包边界**：`|x: A| expr` 与 `|| expr` 只产生无环境函数值；编译器按源位置及词法作用域生成确定性 Lambda 名称。自由局部变量捕获报 `E-OWN-CAPTURE-ZONE-A`，不得隐式分配闭包环境、克隆捕获值或改变所有权。更高执行区的环境闭包须另行定义布局、生命周期与效应合同。
- **Wall 2 有界调用图**：Zone A 函数指针必须能在验证前归约为有限静态目标集；无法证明有限目标集的间接调用按 `E-W2-INDIRECT-CALL` 拒绝。普通应用 VM 的可调用值不扩大独立 Wall 2 验证器的信任面。
- **类型成员 lowering**：实体方法的唯一语义形式是显式不可变接收者 `T__method(self: T, ...)`，Rust-0 投影为 `impl T { fn method(&self, ...) }`；方法体与普通函数共用类型、效应和诊断路径。字段默认值只填充构造器省略的字段；没有默认值的缺失字段仍报错。
- **实体不变量**：`always φ` 检查当前状态谓词，`never φ` 检查其否定，`keep φ` 检查旧/新状态关系。它们作为类型拥有的规格义务进入 Stage 5 证明和构造检查（不可证明时 fail closed，使用 `E-CONSTRUCT-INVARIANT`），不是仅生成运行时辅助函数。

## 3. 数值语义、SI 量纲与名义货币分离、良基停机及 v1.0 布局边界

1. **$\mathbb{Z}^7$ 物理量纲与名义货币 `Decimal<C, S>` 严格分离**：
   - **物理量纲（$\mathbb{Z}^7$）**：国际单位制七项基本量纲（长度、质量、时间、电流、热力学温度、物质的量、发光强度）构成阿贝尔群 $\mathbb{Z}^7$，在编译期完成齐次校验与指数消去（运行期零开销；量纲不匹配报 `E-NUM-UNIT-MISMATCH`）；
   - **名义货币（`Decimal<C, S>`）**：货币金额与物理量纲彻底解耦，采用名义幻影类型 `Decimal<C, S>`（`C` 为名义币种标签如 `USD`/`SGD`/`EUR`，`S` 为编译期定点标度）。仅允许同币种加减与无量纲标量数乘，禁止无语义的货币幂次运算（如 $\text{USD}^2$）；跨币种换算必须显式提供汇率见证 `FxRate<C1, C2>`；
   - **金融舍入与余数守恒**：`Decimal<C, S>` 运算强制经 `I256` 中间精度执行单次显式舍入 `round(e, mode)`，并配合显式余数项或 Hamilton 最大余数法保证分账守恒 $\sum a_i + \rho = \text{total}$。
2. **良基停机 `while cond decreases m`（替代静默燃料截断）**：
   - 彻底废止隐式循环燃料截断（静默截断会在大输入下引发不可察觉的语义截短缺陷）；
   - 除有界序列/区间遍历 `for x in xs` 外，一般条件循环统一采用显式良基测度语法 `while cond decreases m { body }`；
   - **良基证明义务**：测度表达式 $m$ 须落入良基偏序（非负整数 $\mathbb{N}$ 或有限字典序元组 $\mathbb{N}^k$）；Phase 2 静态核验循环入口 $m \ge 0$ 且每条回边严格满足 $m_{\text{next}} < m_{\text{prev}}$（未证明报 `E-VER-MEASURE-NOT-DECREASING`），在零静默截断前提下确保 100% 停机性。
3. **v1.0 受检 `i64`/`i128` 语义与 `FE-05` 延后至 v1.2**：
   - 依据纯意图目标函数原则（`lex-min(V1=0, J2)`），整型位宽选择（`u8..i128`）完全归属编译器后端目标函数而非人类表层语法；其中 `FE-05`（基于 $N$ 元守恒的自动位宽压缩 `u8..i128` 布局合成）明确**延后至 v1.2**，不在 v1.0 启用，以避免早期 ABI 位宽抖动与复杂度提前耦合；
   - **v1.0 数值语义**：整数运算统一采用受检 `i64`/`i128`（默认启用确定性溢出检查；仅当 Phase 2 区间/八角形抽象解释静态证明无溢出时擦除运行期检查）；
   - **`QF_NIA` 诚实边界**：非线性算术超出可判定片段时触发 `HB-01`（`E-VER-NONLINEAR-UNPROVED`），绝不伪造证明或静默回退为未检查算术。

## 4. 四级证据格交运算（Anti-Vacuity）与独立 Wall 2 审验

1. **严格下确界交运算（$\sqcap$）防空洞证明**：
   - 证据格 `Draft ⊏ Guarded ⊏ Dst ⊏ Proven` 在函数调用闭包与多分支汇合中**唯一允许使用下确界交运算 $\sqcap$**，严禁使用上确界 $\sqcup$：

     $$\text{Ev}(f) = \text{SelfEv}(f) \sqcap \bigsqcap_{g \in \text{Callee}(f)} \text{Ev}(g), \qquad \text{Ev}(b_1 \oplus b_2) = \text{Ev}(b_1) \sqcap \text{Ev}(b_2)$$

   - 任何声称 `Proven` 的目标若直接或间接依赖含 `decide` 待决洞（`Draft`）、仅运行期检查（`Guarded`）或仅仿真验证（`Dst`）的符号，均被 $\sqcap$ 强制降级并报 `E-VER-PROOF-LAUNDERING`，彻底阻断传递性空洞证明规避。
2. **独立极小 Wall 2 审验最终 `.rs`**：
   - 独立极小 Wall 2 验证器（`crates/gift-kernel-checker/src/rust0_ast_verifier.rs`）直接核验最终生成的 Rust-0 `.rs` 文本与 `GFC1 v2` 证书，将前端与求解器彻底移出可信计算基（TCB）。

## 5. 跨特性形式化不变量与范式边界约束（Tracks A–T & `SH` 语义切片）

本节固化跨词法、类型、效应、验证、增量与内存模型的二阶/三阶形式化不变量，并确立消除纯函数式与状态编程接缝冲突的**统一范式边界约束公理**。

### 5.1 词法、控制流与实体原子性不变量（Tracks A–J）

1. **零词法黑客与 ASI 悬挂前缀免疫**：词法器与符号表完全解耦；换行后紧接 `(`、`[`、`{`、`-`、`!` 时 100% 确定性终结上一语句（仅行尾二元符或下行首 `|>` 续行）。
2. **4D 链式不等式 ANF 等价**：`e_1 ⋈_1 e_2 ⋈_2 e_3` 降级为 ANF 保证：① 每个操作数求值 $\le 1$ 次；② 严格左到右短路；③ 物理量纲（$\mathbb{Z}^7$）或名义币种（`Decimal<C, S>`）齐次；④ 真分支自动注入流敏感区间约束。
3. **扁平守卫 `check c else { e }` 发散健全律**：`else` 块必须具备底类型 `Never`（$\bot$，否则报 `E-TYP-GUARD-MUST-BE-NEVER`）；同类型早退 `Err(e)?` 与循环内 `break` 天然具有 `Never` 类型，允许 `for`/`while`/`match` 内零新词早退。
4. **实体跃迁不变量挂起与防重入**：实体变迁启动首个 `<-`/`+=`/`-=` 后至不变量重新闭合前，静态禁止任何可观察当前状态的外部 `port` 或重入调用（`E-VER-INVARIANT-BROKEN-AT-CALL`），外部观察者永不可见半成品破损态。
5. **严格两相解耦**：Phase 1（双向 Rank-1 HM + 效应行 + 5 项最小封闭名义协议，**零 SMT 调用**，必停机）与 Phase 2（Galois 区间/Octagon 抽象解释 + 良基停机 + Wall 2 证明）严格单向分层，保住亚 50ms 交互红线。
6. **Maranget 守卫与 BHK/MUS 忠实性**：`when` 守卫保守计入覆盖且仅授予只读借用（禁部分移动）；静态拒绝必附合法域 BHK 反例见证与 1-极小 MARCO MUS，零内部 IR 泄漏。
7. **Salsa 零闪烁 `SyncSet` 与单调 `version` 围栏**：`SyncSet` 将语法残缺爆炸半径锁定在单个 `{ ... }` 块内；高频编辑下由单调 `version` 围栏防止旧验证结果倒流覆盖。

### 5.2 跨特性安全、数值、租约与迁移不变量（Tracks K–T）

| 机制 | 形式化不变量 | 违规错误码 |
| :--- | :--- | :--- |
| **词法 `with_lease` RAII 区域** | 正常路径与 `?`/`check`/`break` 早退路径均执行严格一次清理；租约句柄不可逃逸 | `E-EFF-LEASE-ESCAPE` |
| **词法作用域 `port`/`bind` 闭包** | 捕获局部端口的闭包为二等非逃逸值，禁存入实体字段或跨函数返回 | `E-EFF-CLOSURE-ESCAPE` |
| **跨挂起 `StaleView<E>` 衰减** | 跨越可挂起 `port` 边界后活跃实体自动衰减为只读 `StaleView<E>`，防 TOCTOU 盲写 | `E-TYP-STALE-AFTER-SUSPEND` |
| **扁平安全乘积格 `Qual<T, C, I>`** | 嵌套修饰按分量取 $\sqcup$ 扁平化；`C = Secret` 禁入字符串插值；`I = Untrusted` 单调染毒 | `E-SEC-SECRET-IN-INTERP` |
| **原子记录更新 `{ ..base, f: v }`** | 右侧统一对修改前快照 `base` 求值，禁重复字段键，合成后整体原子验律 | `E-SYN-DUP-FIELD` |
| **Zone A/B 递归 ADT 分离** | Zone B 自动 `Box`/`Arena` 间接化；Zone A 静态禁无界递归 ADT | `E-ZON-RECURSIVE-ADT-ZONE-A` |
| **四级证据格严格交运算 $\sqcap$** | 有效证据等级取调用闭包与分支下确界 $\text{Ev}(f) = \text{SelfEv}(f) \sqcap \bigsqcap \text{Ev}(g)$ | `E-VER-PROOF-LAUNDERING` |
| **$\mathbb{Z}^7$ 量纲与 `Decimal<C, S>` 分离** | 物理量纲编译期消去；名义货币强制 `FxRate` 换算、`I256` 单舍入与 $\sum a_i + \rho = \text{total}$ | `E-NUM-UNIT-MISMATCH` |
| **`while cond decreases m` 良基停机** | 测度 $m \in \mathbb{N}^k$ 入口非负且每条回边严格递减，取代静默燃料截断 | `E-VER-MEASURE-NOT-DECREASING` |
| **拉取式 `|>` 融合与无损迁移** | `|>` 降级为拉取状态机（遇 `take(k)`/首错即停）；`giftc migrate` 满足 `CoreIR(after)==CoreIR(before)` | `E-MIG-SEMANTIC-DRIFT` |

### 5.3 统一范式边界约束公理（The Unified Paradigm Seam Welding Axiom）

1. **零可变方法公理**：全语言一切点号调用 `a.f(b)` 100% 为纯值函数，绝不暗改接收者 `a`。
2. **唯一状态槽跃迁算子**：所有状态变更唯一通过显式 `<-`/`+=`/`-=` 表达（统一覆盖实体字段与纯函数循环内不逃逸的局部栈槽，保持外部引用透明）。
3. **Perceus `rc == 1` 零拷贝原地复用**：唯一拥有纯值更新（如 `visited <- visited.with(next)`）由 MVS-2A + Perceus 自动降级为原地 `BTreeSet::insert`（0 拷贝、0 分配）。
4. **依赖范围下标擦除**：`a[i]` 经 Phase 2 证明 `0 <= i < a.len()` 后擦除越界检查；未证明则静态报错 `E-VER-INDEX-UNPROVED`。
5. **无 `else` 的 `when` 完备性律**：`when c { body }` 允许省略 `else` 当且仅当 `body` 类型为 `()` 或 `Never`。
6. **显式 `?` 同类型传播与显式错误映射律**：`?` 仅对 `Result<T, E>`、`Outcome<T, E>`、`Option<T>` 执行同类型早退传播；跨错误类型转换须显式调用 `.map_err(...)` 或 `match`，废止脆弱的唯一变体隐式提升。
7. **词法租约与良基循环闭合律**：一次性租约统一经 `with_lease` RAII 区域保证全路径精确一次释放；一般循环统一经 `while cond decreases m` 证明良基停机。

## 知识图谱关联边
- `[depends_on]` $\to$ [SPEC-M2 句法结构与无损 CST](./M2_SYNTAX_CST_FMT.md)
- `[depends_on]` $\to$ [SPEC-M3 名称与模块层](./M3_SCOPE_MODULE_EDITION.md)
- `[references]` $\to$ [grammar.ebnf 机器可读文法](./ref/grammar.ebnf)
- `[proves]` $\to$ `proofs/lean4/Gift/Integration/Gift52_ParadigmSeamAndControlClosure.lean`
- `[proves]` $\to$ `proofs/lean4/Gift/Distributed/Gift53_NoetherFrameAndAtomicityProof.lean`
- `[proves]` $\to$ `proofs/lean4/Gift/Wall2/Gift54_Wall2Rust0AndEvidenceLattice.lean`
- `[refines]` $\to$ `crates/gift-kernel-checker/src/rust0_ast_verifier.rs`
- `[refines]` $\to$ `crates/gift-v1-frontend/src/fuzzers/final_paradigm_checker.rs`
