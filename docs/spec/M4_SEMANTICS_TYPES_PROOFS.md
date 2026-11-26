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

> 隶属 [总纲](./00_CONSTITUTION_AND_NUMBERS.md)。主责第 2 跳 $S \to T$ 全四公理 `G-05`–`G-08` 与第 3 跳 `G-10`、`G-11`，协覆盖 `G-14`（`Perceus`/Zone C 健全性语义侧）、`G-15`（策略闸门）、`G-19`（`decide` 待决洞类型）。标的唯一归属契约见 [`SPEC-M8` §2.1](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)。

## 1. 两相严格解耦、边界防火墙与参数自由定理
1. **Phase 1（零 SMT 可判定结构合一）**：双向 Rank-1 HM + 效应行 + 结构纯能力约束 `T: { ... }`（与脏 `port` 彻底解耦）+ 禁多态递归 + 禁运行期 `Any`/反射（`E-TYP-NO-RUNTIME-TYPE-INSPECT`，保全雷诺兹免费定理），绝不调用 SMT，保证亚 50ms 响应。
2. **Phase 2（伽罗瓦抽象解释 + Wall 1/2）**：在 Phase 1 定型后的单态 MIR 上运行 `Karr ⊗ Octagon ⊗ Interval`、依赖区间索引擦除（`E-VER-INDEX-UNPROVED`）与 `GFC1 v2` 证明。
3. **`FE-04` 错误半径 $= 1$**：`port` 与导出实体公开签名强制显式类型（`E-TYPE-BOUNDARY-SIGNATURE-REQUIRED`）；唯一变体错误由 `?` 自动上抬，零 `From` 样板。

## 2. 跨特性安全防线（5 大有界半格闭合）

### 2.1 五套属性的有界格公理（`TR-27`）

多分支汇合（`when`/`match`）的类型、可见性与安全级别**禁止**依赖书写顺序，因此语言内 5 套属性全部公理化为满足交换律、结合律、幂等律的有界格 $(L, \sqcup, \sqcap, \bot, \top)$：

| 格 | 元素链 | 汇合算子 $\sqcup$ | 判据 / 失败面 |
| :--- | :--- | :--- | :--- |
| **分区格** | $Z_A \sqsubset Z_B \sqsubset Z_C$ | 取上界（更宽分区） | 分区提升必须显式标注；隐式跨界报 `E-ZON-FFI-IN-ZONE-A` / `E-ZON-FFI-IN-ZONE-B` |
| **可见性格** | `private` $\sqsubset$ `pkg` $\sqsubset$ `workspace` $\sqsubset$ `public` | 取上界 | 前导 `_` 与 `gift.toml [exports]` 推导；越权访问报 `E-VIS-PRIVATE` |
| **证据格** | `Draft` $\sqsubset$ `Guarded` $\sqsubset$ `Dst` $\sqsubset$ `Proven` | 取上界 | `decide` 待决洞只能降级证据，不得越级伪造（`SH`-族 `TR-09` 防空洞证明（Anti-Vacuity）） |
| **恢复格** | `Ok` $\sqsubset$ `DomainErr` $\sqsubset$ `Retryable` $\sqsubset$ `FatalUnknown` | 取上界（更不确定） | `within d { ... }` 的静态结果类型即其具体化 `Outcome4<T, E>`；断连未知态落 `FatalUnknown` 并静态禁自动重试 |
| **安全乘积格** | $\mathcal{C} \times \mathcal{I}$（保密性 × 完整性） | 分量各自取上界 | 污点传播与 `Untrusted<T>` 上抬按乘积格计算，禁跨分量抵消 |

**实现现状（诚实边界）**：`Outcome4` 在 `crates/gift-v1-frontend/src/analysis/recovery_algebra.rs` 与 `crates/gift-v1-frontend/src/analysis/structured_concurrency_lowering.rs` 中**各有一份定义**，属重复实现，必须合并为单一权威类型后本节才算机检可用。

### 2.1.1 `Outcome4` 四态的定序证明（为什么是 `Ok ⊑ Fail ⊑ Cancel ⊑ Halt`）

四态的先后**不是审美偏好**，由一条可判据的语义规则唯一确定：**合并不得增加许可**。

设 $\text{Perm}(s)$ 为结果 $s$ 下调用方被允许的动作集。并运算 $\sqcup$ 必须满足：

$$\forall a, b:\ \text{Perm}(a \sqcup b) \subseteq \text{Perm}(a) \cap \text{Perm}(b)$$

否则合并两个分支就会"凭空解锁"某个在任一分支下都不被允许的动作——这是健全性缺口，不是风格问题。

三项目关键许可的定义与四态取值：

| 结果 | 可当作成功 | 可自动重试 | 可对账后重发 | 语义依据 |
| :--- | :---: | :---: | :---: | :--- |
| `Ok` | ✔ | ✔ | ✔ | 已提交，状态已知 |
| `Fail` | ✘ | ✔ | ✔ | 业务拒绝，**未写入**，状态已知；幂等前提下重试安全 |
| `Cancel` | ✘ | ✘ | ✔ | 超时/竞速失败/兄弟失败：**可能已部分提交**，直接重试会重复扣款 |
| `Halt` | ✘ | ✘ | ✘ | 不变式破坏，只可中止与上报 |

许可集严格单调收缩：$\text{Perm}(\texttt{Halt}) \subsetneq \text{Perm}(\texttt{Cancel}) \subsetneq \text{Perm}(\texttt{Fail}) \subsetneq \text{Perm}(\texttt{Ok})$，故格序为

$$\texttt{Ok} \sqsubset \texttt{Fail} \sqsubset \texttt{Cancel} \sqsubset \texttt{Halt}$$

**被否决的另一种序**（$\texttt{Ok} < \texttt{Cancel} < \texttt{Fail} < \texttt{Halt}$）为何错误：若 `Cancel ⊏ Fail`，则 $\texttt{Fail} \sqcup \texttt{Cancel} = \texttt{Fail}$，合并结果宣称"可安全重试"，**丢弃了"某分支超时、可能已提交"这一事实** → 下游自动重试造成重复提交/重复扣款。这是健全性损失，不是可接受的取舍。

**与四态恢复格的映射**（二者是同一格的不同呈现）：

| `Outcome4` | 恢复格 | 合并语义 |
| :--- | :--- | :--- |
| `Ok` | `Ok` | 唯一可直接前进的态 |
| `Fail` | `DomainErr` | 与 `Retryable` 合并取 `Retryable` |
| `Cancel` | `Retryable` | 与 `DomainErr` 合并仍为 `Retryable` |
| `Halt` | `FatalUnknown` | 吸收一切；锁定膜，禁自动回滚 |

**与 R1 的关系（曾被误读为矛盾）**：`recovery_algebra` R1 规定"仅 `Fail` 允许在单次调用链内自动重试"，这是**许可规则**；本节给出的是**严重度序**。二者不冲突：`Cancel` 在格上高于 `Fail`（义务更重），但重试许可更低——恰恰因为义务更重。

**唯一 owner 约束**：`recovery_algebra` 是该 4 态代数的唯一 owner（8 条律 R1–R8、`join`/`meet`、`#[repr(u8)]` 的声明序即权威序）。`structured_concurrency_lowering::Outcome4<T, E>` 是**消费方**，其 `severity_rank()` 只允许投影同一序，不得另立；跨类型 4×4 穷举一致性由 `outcome4_lattice_conformance_tests` 守门。

### 2.2 五条跨特性防线

- **作用域闭包非逃逸**：捕获局部 `port`/`bind` 的闭包严禁逃逸出作用域（`E-EFF-CLOSURE-ESCAPE`）；
- **跨挂起 `StaleView` 衰减**：跨越可挂起 `port` 的实体绑定自动衰减为 `StaleView<E>`（`E-TYP-STALE-AFTER-SUSPEND`）；
- **插值污点同态**：`Secret<T>` 严禁进入字符串插值（`E-SEC-SECRET-IN-INTERP`）；`Untrusted<T>` 插值结果自动染毒为 `Untrusted<Text>`；
- **事务不变式原子性与帧规则**：实体变迁一旦开始字段跃迁，在不变式闭合前静态禁绝可观察外部 `port` 与重入调用（`E-VER-INVARIANT-BROKEN-AT-CALL`）；仅重验写足迹相交律法（分离逻辑帧规则）；
- **`match` 守卫只读借用**：`when` 守卫内绑定变量仅授予共享不可变借用，杜绝部分移动。

### 2.3 `old(...)` 足迹快照与 `?` 唯一变体上抬（`SH-17` / `SH-8`）

- **`old(...)` 只读足迹**：`keep φ(old(x))` 中 `old(·)` 的**自由变量足迹**决定快照范围——仅保存被 `old` 直接引用的字段（标量按值、大容器按共享只读视图），验证通过后在 Release 构建中彻底擦除，运行期 0 字节拷贝。`old` 内**禁止**出现副作用调用、`<-`/`+=`/`-=` 或跨挂起 `port`。
- **`?` 唯一变体上抬**：`expr?` 仅在目标错误类型存在**唯一一个单载荷变体**承载源错误类型时自动上抬；匹配变体数为 0 或 $\ge 2$ 时静态拒绝并要求显式 `match`，杜绝隐式歧义与 `From` 样板。


## 3. 数值、量纲、$N$ 元守恒布局与 `QF_NIA` 诚实边界
- $\mathbb{Z}^k$ 量纲编译期消去；`Decimal` 强制 `I256` 单舍入 `round` 与显式分账余数守恒；
- $N$ 元（$n \ge 3$）守恒自动合成 `u8..i128`，按对齐降序排列实现零内部填充最小 `#[repr(C)]` 体积；Zone A 相对 `schema.lock` 位宽拓宽在 `--strict` 下硬拦截（`E-OWN-LAYOUT-WIDENED`）；
- 非线性越界触发 `HB-01`（`E-VER-NONLINEAR-UNPROVED`），绝不伪造证明。

## 4. `decide` 防空洞证明（Anti-Vacuity）与独立 Wall 2 审验最终 `.rs`
- 证据格单调交 $\text{Ev}(f) = \text{SelfEv}(f) \sqcap \bigsqcap \text{Ev}(g)$ 封死传递 `decide` 空洞证明规避（`E-VER-PROOF-LAUNDERING`）；
- 独立极小 Wall 2 验证器（`crates/gift-kernel-checker/src/rust0_ast_verifier.rs`）直接核验最终生成的 Rust-0 `.rs` 文本与 `GFC1 v2` 证书，将前端彻底移出 TCB。

## 5. 跨特性形式化不变量与范式边界约束（Tracks A–T & `SH` 语义切片）

本节固化跨词法、类型、效应、验证、增量与内存模型的二阶/三阶形式化不变量，并确立消除纯函数式与状态编程接缝冲突的**统一范式边界约束公理**。

### 5.1 词法、控制流与实体原子性不变量（Tracks A–J）

1. **零词法黑客与 ASI 悬挂前缀免疫**：词法器与符号表完全解耦；换行后紧接 `(`、`[`、`{`、`-`、`!` 时 100% 确定性终结上一语句（仅行尾二元符或下行首 `|>` 续行）。
2. **4D 链式不等式 ANF 等价**：`e_1 ⋈_1 e_2 ⋈_2 e_3` 降级为 ANF 保证：① 每个操作数求值 $\le 1$ 次；② 严格左到右短路；③ 量纲齐次（$\mathbb{Z}^k$）；④ 真分支自动注入流敏感区间约束。
3. **扁平守卫 `check c else { e }` 发散健全律**：`else` 块必须具备底类型 `Never`（$\bot$，否则报 `E-TYP-GUARD-MUST-BE-NEVER`）；`Err(e)?` 天然具有 `Never` 类型，允许 `for`/`match` 内零新词早退。
4. **实体跃迁不变量挂起与防重入**：实体变迁启动首个 `<-`/`+=`/`-=` 后至不变量重新闭合前，静态禁止任何可观察当前状态的外部 `port` 或重入调用（`E-VER-INVARIANT-BROKEN-AT-CALL`），外部观察者永不可见半成品破损态。
5. **严格两相解耦**：Phase 1（双向 Rank-1 HM + 效应行 + 结构纯约束，**零 SMT 调用**，必停机）与 Phase 2（Galois 区间/Octagon 抽象解释 + Wall 2 证明）严格单向分层，保住亚 50ms 交互红线。
6. **Maranget 守卫与 BHK/MUS 忠实性**：`when` 守卫保守计入覆盖且仅授予只读借用（禁部分移动）；或模式强制绑定变量集与类型全等（`E-TYP-OR-PAT-BINDING-MISMATCH`）；静态拒绝必附合法域 BHK 反例见证与 1-极小 MARCO MUS，零内部 IR 泄漏。
7. **Salsa 零闪烁 `SyncSet` 与单调 `version` 围栏**：`SyncSet` 将语法残缺爆炸半径锁定在单个 `{ ... }` 块内；高频编辑下由单调 `version` 围栏防止旧验证结果倒流覆盖。

### 5.2 跨特性安全、数值与迁移不变量（Tracks K–T）

| 机制 | 形式化不变量 | 违规错误码 |
| :--- | :--- | :--- |
| **词法作用域 `port`/`bind` 闭包** | 捕获局部端口的闭包为二等非逃逸值，禁存入实体字段或跨函数返回 | `E-EFF-CLOSURE-ESCAPE` |
| **跨挂起 `StaleView<E>` 衰减** | 跨越可挂起 `port` 边界后活跃实体自动衰减为只读 `StaleView<E>`，防 TOCTOU 盲写 | `E-TYP-STALE-AFTER-SUSPEND` |
| **`Secret<T>`/`Untrusted<T>` 插值同态** | `Secret<T>` 禁入字符串插值；`Untrusted<T>` 插值单调染毒为 `Untrusted<Text>` | `E-SEC-SECRET-IN-INTERP` |
| **原子记录更新 `{ ..base, f: v }`** | 右侧统一对修改前快照 `base` 求值，禁重复字段键，合成后整体原子验律 | `E-SYN-DUP-FIELD` |
| **Zone A/B 递归 ADT 分离** | Zone B 自动 `Box`/`Arena` 间接化；Zone A 静态禁无界递归 ADT | `E-ZON-RECURSIVE-ADT-ZONE-A` |
| **`decide` 证据格防证明空洞证明规避** | 有效证据等级取调用闭包下确界 $\text{Ev}(f) = \text{SelfEv}(f) \sqcap \bigsqcap \text{Ev}(g)$ | `E-VER-PROOF-LAUNDERING` |
| **`Z^k` 量纲与 `Decimal` 余数守恒** | `I256` 单舍入 `round(e, mode)` + 显式余数 / Hamilton 最大余数法保证 $\sum a_i + \rho = \text{total}$ | `E-NUM-UNIT-MISMATCH` |
| **拉取式 `|>` 融合与无损迁移** | `|>` 降级为拉取状态机（遇 `take(k)`/首错即停）；`giftc migrate` 自动补括号且满足 `CoreIR(after)==CoreIR(before)` | `E-MIG-SEMANTIC-DRIFT` |

### 5.3 统一范式边界约束公理（The Unified Paradigm Seam Welding Axiom · `SH-1`–`SH-20`）

1. **零可变方法公理**：全语言一切点号调用 `a.f(b)` 100% 为纯值函数，绝不暗改接收者 `a`。
2. **唯一状态槽跃迁算子**：所有状态变更唯一通过显式 `<-`/`+=`/`-=` 表达（统一覆盖实体字段与纯函数 `for` 内不逃逸的局部栈槽，保持外部引用透明）。
3. **Perceus `rc == 1` 零拷贝原地复用**：唯一拥有纯值更新（如 `visited <- visited.with(next)`）由 MVS-2A + Perceus 自动降级为原地 `BTreeSet::insert`（0 拷贝、0 分配）。
4. **依赖范围下标擦除**：`a[i]` 经 Phase 2 证明 `0 <= i < a.len()` 后擦除越界检查；未证明则静态报错 `E-VER-INDEX-UNPROVED`。
5. **无 `else` 的 `when` 完备性律**：`when c { body }` 允许省略 `else` 当且仅当 `body` 类型为 `()` 或 `Never`。
6. **唯一单载荷 `?` 错误提升**：仅当目标错误和类型存在唯一匹配单载荷变体时 `?` 自动提升，零隐式 `From` 样板。

## 知识图谱关联边
- `[depends_on]` $\to$ [SPEC-M3 名称与模块层](./M3_SCOPE_MODULE_EDITION.md)
- `[proves]` $\to$ `proofs/lean4/Gift/Integration/Gift52_ParadigmSeamAndControlClosure.lean`
- `[proves]` $\to$ `proofs/lean4/Gift/Distributed/Gift53_NoetherFrameAndAtomicityProof.lean`
- `[proves]` $\to$ `proofs/lean4/Gift/Wall2/Gift54_Wall2Rust0AndEvidenceLattice.lean`
- `[refines]` $\to$ `crates/gift-kernel-checker/src/rust0_ast_verifier.rs`
- `[refines]` $\to$ `crates/gift-v1-frontend/src/fuzzers/final_paradigm_checker.rs`
