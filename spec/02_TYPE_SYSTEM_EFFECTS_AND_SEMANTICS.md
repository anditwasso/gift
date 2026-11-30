# 02 · 类型系统、效应模块、跨架构确定性与负能力格

| 元数据项 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-CLEAN-SPEC-02` |
| **规范版本** | `Gift Core v1.0`（Clean Spec v1.0 SSOT） |
| **规范状态** | `Normative` |
| **规范用语** | 本文档中的 `MUST`、`MUST NOT`、`SHOULD`、`MAY` 按 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 解释 |

## 1. 范围与规范性约定

本规范定义 Gift Core v1.0 的静态语义内核：$\mathbf{JPI}_5$ 五维联合主推断与完备型变表、7 张正交模块依赖子图与 `GFI2-GUA` 名义断环、四级全序可见性格、RFC 2451 相干性与零用户特化、跨架构 100% 确定性算术/浮点/ZST 布局，以及 5 轴挂起/冻结安全负能力格与 6 大执行边界门禁。

## 2. $\mathbf{JPI}_5$ 五维联合主推断与型变完备表

### 2.1 $\mathbf{JPI}_5$ 五维联合主推断（Rank-1、零证明税）

编译器在单个约束求解不动点内联合推断每个表达式的五维静态元数据，严格维持 **Rank-1 多态** 与 **零证明税（Zero Proof Tax）**：

$$\Gamma \vdash e : (\tau,\; q,\; \varepsilon,\; \phi,\; \kappa)$$

| 维度 | 符号 | 数学域 / 求解器 | 推断职责与收敛约束 |
| :--- | :--- | :--- | :--- |
| **1. 值与多态类型** | $\tau$ | Rank-1 Hindley-Milner + 名义统一 | 推导具体类型与泛型实参 `.<T>`；仅允许顶层函数与局部 `bind` 进行 Rank-1 泛化，用户源码 `MUST NOT` 声明任意 Rank-N 类型 |
| **2. 资源重数** | $q$ | 三元重数半环 $\mathcal{Q} = \{0, 1, \omega\}$ | 自动推导每个绑定的使用重数：`0`（编译期擦除）、`1`（严格线性 $\Box_1$，如 `ZstLinear` 与 `BufLease`）、$\omega$（可共享/可复制值） |
| **3. 效应与错误行** | $\varepsilon = (\rho_{\text{port}}, \rho_{\text{err}})$ | 行多态集合格（Row Polymorphism） | 联合推断 `by PortA, PortB` 一阶效应行与错误传播行；无 `async`/`await` 函数染色 |
| **4. 索引精化与基数** | $\phi \in \mathcal{I}_{\text{Oct}}$ | 打包 Octagon 抽象域（$W_{\max}=16$）+ `QF_IDL` | 自动传播整数区间与切片长度关系（$0 \le i < \text{len}(a)$），消解冗余溢出与越界检查，`MUST NOT` 要求用户手写证明项 |
| **5. 负能力与区域** | $\kappa(\tau), \mathcal{Z}$ | 五轴布尔格 $\mathbb{B}^5$ + MVS-2A 借用域 | 自动合取推导 `Copy`/`Send`/`Codec`/`Persisted`/`PureFrozen` 能力向量与 Zone A/B/C 合规标签 |

**Rank-1 与受限 Rank-2 白名单**：
- 对任意无外部歧义的合法表达式，$\mathbf{JPI}_5$ `MUST` 收敛至唯一最一般主类型；无法确定时报告 `E-TYP-AMBIGUOUS`。
- 规范唯一允许的内置 Rank-2 签名入口为 `Secret<T>::expose_scoped`（见第 5.2 节 Gate 3）；用户代码 `MUST NOT` 声明高阶全称量词。

### 2.2 型变格与型变完备表

定义型变四元格 $\mathcal{V} = \{\mathbf{*}, \mathbf{+}, \mathbf{-}, \mathbf{=}\}$（双变、协变、逆变、不变），满足 $\mathbf{*} \sqsubseteq \mathbf{+} \sqsubseteq \mathbf{=}$、$\mathbf{*} \sqsubseteq \mathbf{-} \sqsubseteq \mathbf{=}$、$\mathbf{+} \sqcup \mathbf{-} = \mathbf{=}$。

| 类型构造子 | 类型参数 | 规范型变 | 静态健全性依据与强制约束 |
| :--- | :---: | :---: | :--- |
| **纯值 `View<T>` / `FrozenView<T>`** | `T` | **协变 (`+`)** | 只读不可变纯值视图，禁止写入；当且仅当 `T` 不含内部可变性时保持只读协变健全 |
| **纯值不可变容器**（`Array<T, N>`、`[T]`、`T?`、元组、纯值 `type`） | `T` | **按字段合并（纯读为 `+`）** | 任一字段含内部可变性或逆变位置时按格上确界 $\sqcup$ 自动收紧 |
| **含内部可变性容器**（`Cell<T>`、`Atomic<T>`、`Mutex<T>` 等） | `T` | **严格不变 (`=`)** | 同时支持读写；任何包含内部可变字段的复合类型对相应参数 `MUST` 降级为严格不变 |
| **`BufLease<S, N>`** | `S`, `N` | **双参严格不变 (`S: =`, `N: =`)** | `S` 不变防止状态机阶段混淆；`N` 不变防止容量界限被拓宽/缩窄导致 DMA 越界 |
| **`port P<T>`** | `T` | **双向不变 (`=`)** | 动态分发端口同时对外暴露消费与产出契约，对全部类型参数强制严格不变 |
| **函数类型 `(A) -> R by Eff`** | `A` / `R, Eff` | **`A: -`；`R, Eff: +`** | 参数逆变，返回值与效应行协变 |
| **`Secret<T>`** | `T` | **协变 (`+`)** | 仅允许在 `.expose_scoped` 内只读访问；保密性由负能力格与 `pc_secret` 独立保证 |
| **`Phantom<T>`** | `T` | **默认不变 (`=`)** | 显式阻断非预期协变 |

#### 2.2.1 `port P<T>` 对象安全静态限定

若 `port P<T>` 用于动态分发，编译器 `MUST` 强制校验（违者报 `E-PORT-NOT-OBJ-SAFE`）：
1. 禁止按值返回或在非接收者位置按值接收裸 `Self`；
2. 禁止动态分发方法携带独立方法级泛型参数 `<U>`；
3. 接收者 `MUST` 为受控视图或句柄，且 `MUST NOT` 要求 `Self: Copy`；
4. 效应行 `by Eff` `MUST` 在端口签名处静态闭合；
5. 对全部类型参数保持双向不变（`=`）。

## 3. 模块依赖拓扑、可见性格与相干性铁律

### 3.1 7 张正交模块依赖子图与 `GFI2-GUA` 名义断环

Gift Core v1.0 以文件路径直接映射模块（零 `mod` 关键字），并将编译器的全部跨单元依赖严格拆分为 **7 张正交有向子图**：

| 序号 | 子图名称 | 节点与边语义 | 环路约束 | 违规诊断 / 断环机制 |
| :---: | :--- | :--- | :--- | :--- |
| 1 | **`G_pkg`** | 包（Package）级依赖图 | **严格无环（DAG）** | 跨包循环依赖立即拒绝（`E-MOD-PKG-CYCLE`） |
| 2 | **`G_mod`** | 同包内文件/模块导入图 | **允许成环** | 同包模块可互引类型与函数签名，由全局符号收集统一解析 |
| 3 | **`G_layout`** | 复合类型物理内存布局依赖图 | **必须无环（DAG）** | 递归类型 `MUST` 通过间接边（堆句柄、`View<T>`、切片或区域索引）断环；无限值递归报 `E-LAY-INF-SIZE` |
| 4 | **`G_const`** | 编译期常量、数组长度与 `TypeDesc` 求值图 | **严格无环（DAG）** | 确保编译期常量折叠 100% 终止（`E-CONST-CYCLE`） |
| 5 | **`G_coh`** | `by` 协议实例相干性依赖图 | **严格无环（DAG）** | 禁止证据实例推导成环（`E-COH-CYCLE`） |
| 6 | **`G_eff`** | 函数调用、效应处理与终止秩图 | **Zone B/C 允许递归；Zone A 须良基** | Zone A 递归边 `MUST` 具备静态良基终止秩，否则报 `E-EFF-NONTERM` |
| 7 | **`G_abi`** | 跨模块名义接口指纹图（`GFI2-GUA`） | **名义断环（DAG 投影）** | 槽级深度 1 名义断环，保 **0/1-hop Early Cutoff** |

- **严禁通配导入 `*`**：文法层 `TopBindDecl` 永久封杀 `*` 通配导入（`E-SYN-WILDCARD-IMPORT`）。

### 3.2 四级全序可见性格

所有顶层声明归属于唯一四级全序可见性格（通过模块边界与清单导出规则控制，不新增 `pub`/`export` 词法关键字）：

$$\text{private(\_)} \;\sqsubset\; \text{pkg} \;\sqsubset\; \text{workspace} \;\sqsubset\; \text{public}$$

- **零关键字结构化可见性映射**（不新增 `pub`/`export` 词法保留字）：
  1. `private(_)`：文件内以单下划线 `_` 前缀命名的顶层声明（含 `_foo` 与 `_Foo` 类型/端口/单位）及结构体 `_field` 私有字段（跨文件访问或字面量构造报 `E-VIS-PRIVATE-FIELD`）；
  2. `pkg`：普通 `.gift` 文件内非 `_` 前缀的顶层声明，默认当前包内可见；
  3. `workspace`：纯声明式门面 `workspace.gift`（仅允许路径级 `TopBindDecl`）重导出的工作区内部 API；
  4. `public`：纯声明式门面 `lib.gift`（仅允许路径级 `TopBindDecl`）重导出的公共 API 符号。
- **单源门面（Single SSOT）与五条可见性铁律**：导出清单唯一真源为 `lib.gift` / `workspace.gift`（废除 TOML 导出清单双真源，构建期由编译器单向派生只读 `ExportManifest` 摘要）。（a）导出项签名中引用的所有类型与协议可见性 $v'$ `MUST` 满足 $v \sqsubseteq v'$（`E-VIS-LEAK`）；（b）私有字段不可跨模块读写（`E-VIS-PRIVATE-FIELD`）；（c）禁止跨模块访问未导出的私有顶层项（`E-VIS-PRIVATE-ITEM`）；（d）门面出现非路径重导出语句（如值绑定/解构）或重导出 `private(_)` 项报 `E-VIS-FACADE-NON-EXPORT`，同门面重名碰撞报 `E-VIS-EXPORT-COLLISION`；（e）派生 `ExportManifest` 与门面 AST 摘要漂移报 `E-VIS-MANIFEST-DRIFT`。

### 3.3 RFC 2451 Ordered Covered-Type 相干性与零用户特化铁律

1. **RFC 2451 Ordered Covered-Type 孤儿规则**：对有序类型序列 $[T_0, P_1, \dots, P_n]$，协议实例合法当且仅当协议归属当前包，或序列中存在本地类型 $T_k$ 且其之前位置 $[T_0, \dots, T_{k-1}]$ 不含未被本地类型覆盖的裸类型参数（违者报 `E-COH-ORPHAN`）。
2. **全局唯一与零用户特化**：整个链接闭包内针对同一协议与可统一类型组至多存在唯一 `by` 实例（重叠报 `E-COH-OVERLAP`）；永久禁止用户特化（`default`/`specialize`）。

### 3.4 Tier 0 仅 5 个纯值 `by` 协议与 `TypeDesc` 常量折叠反射

1. **Tier 0 仅 5 个纯值 `by` 协议**：`Eq`、`Ord`、`Hash`（跨架构 `DetHash`）、`Debug`、`Codec`（同时提供 `GFCBOR1` 与规范 JSON 编解码）；Tier 1 标准库另在 `TestOnly` 编译域提供内置 `by Arbitrary`（不进入生产产物）。
2. **`Secret<T>` 独立唯一 `by Debug`**：编译器为 `Secret<T>` 提供唯一不可覆盖的 `by Debug` 实例，恒定输出 `"Secret(<redacted>)"`；用户 `MUST NOT` 为 `Secret<T>` 自定义 `by Debug`/`Eq`/`Hash`/`Codec`（`E-SEC-FORBIDDEN-IMPL`）。
3. **`TypeDesc` 常量折叠反射**：`type_desc.<T>()` 在编译期沿 `G_const` 100% 折叠为静态只读结构元数据（名义路径、字段名、固定位宽、wire tag `#N` 及 `redacted` 标记），零运行时 RTTI，且 `MUST NOT` 绕过可见性或 `.expose_scoped`。

## 4. 跨架构 100% 确定性算术、浮点与 ZST 二分律

### 4.1 彻底废除用户态 `usize`/`isize` 与 Zone C `PtrInt`

1. 用户态永久禁止 `usize`/`isize`；所有长度、下标、偏移与计数器 `MUST` 使用显式定宽整型（`U8..U128`, `I8..I128`）。
2. 仅 Zone C 提供平台指针宽度整型 **`PtrInt`**，且内核永久绑定四重负能力 **`!Codec`、`!DetHash`、`!Persisted`、`!ZoneA`**（违规报 `E-ZONE-PTRINT-FORBIDDEN`）。

### 4.2 确定性整数算术与 `ArithFault` 冻结错误码（`0x0010..0x0015`）

裸 `/`、`%`、`-x`、越界切片及未静态证无溢出的 `+`/`-`/`*`/`<<`/`>>` 在全部架构上 `MUST NOT` 产生 UB，统一触发确定性陷阱 **`ArithFault`**（在 `GFABI1` 边界统一映射为 **`Outcome4 { tag: 3 (HALT), code_or_meta: 0x0010..0x0015 }`**；若需可恢复错误，调用 `.checked_*` 返回 `T?` 后经 `?` 转为 `Outcome4::FAIL`）：

| 冻结码 | 符号名称 | 触发条件 |
| :---: | :--- | :--- |
| **`0x0010`** | `ArithFault::Overflow` | 裸 `+`、`-`、`*` 超出目标固定位宽范围 |
| **`0x0011`** | `ArithFault::DivByZero` | 裸 `/` 右操作数为 `0` |
| **`0x0012`** | `ArithFault::RemByZero` | 裸 `%` 右操作数为 `0` |
| **`0x0013`** | `ArithFault::SignedMinOverflow` | 有符号最小负值触发 `-MIN`、`MIN / -1` 或 `MIN % -1` |
| **`0x0014`** | `ArithFault::ShiftOutOfRange` | 裸 `<<` 或 `>>` 的右操作数 $k \ge W$（$W$ 为左操作数位宽） |
| **`0x0015`** | `ArithFault::BoundsFault` | 切片/数组索引越界（未静态证明 $0 \le i < \text{len}$ 时运行期陷阱） |

> **`Outcome4` 唯一权威偏序定义**：运行时与 `GFABI1` 边界统一承载四态结果半格 `OK(0) ⊑ FAIL(1) ⊑ CANCEL(2) ⊑ HALT(3)`；表面层可恢复错误经 `T?` / `?` 映射为 `Outcome4::FAIL`，不可恢复陷阱（含 `ArithFault 0x0010..0x0015`）映射为 `Outcome4::HALT`。

### 4.3 移位、饱和转换与 `CORE-MATH` 统一基线

1. **移位规范**：移位右操作数统一为 `U32`；裸移位检查 $k < W$（超界触发 `0x0014`）；`.wrapping_shl(k)` / `.wrapping_shr(k)` 在全架构严格锁死有效移位量为 `k & (W - 1)`。
2. **浮点饱和转换**：`.to_i64_sat()`（及同族有符号/无符号饱和方法）在全架构锁死 **`NaN -> 0`**、正上溢钳位 `MAX`、负下溢钳位 `MIN`（无符号为 `0`）、有限值向零截断。
3. **统一 `CORE-MATH` 基线**：`F32`/`F64` 基本运算遵循 [IEEE 754-2019](https://standards.ieee.org/standard/754-2019.html) RNE 舍入与 Canonical Quiet NaN；超越函数自 v0.1 起全端统一链接基于 [CORE-MATH](https://gitlab.inria.fr/core-math/core-math)（MIT，$\le 0.5\text{ ULP}$ 正确舍入）的 `gift-libm`。

### 4.4 `ZST` 正交二分律（`ZstImmortal` vs `ZstLinear` Late Erasure）

Gift Core v1.0 严禁在静态分析前盲目擦除全部零大小类型（ZST），强制执行 **ZST 正交二分律**：

| 类别 | 静态判定条件 | 擦除时机与线性/ABI 语义 |
| :--- | :--- | :--- |
| **`ZstImmortal`** | 无线性资源重数（$q = \omega$）且无析构副作用的纯值 ZST（如 `Unit`、纯标记型） | 内部 Gift ABI 早期擦除（占 0B）；跨越 `GFABI1` 跨语言边界（含独立参/返与 `GFABI1` 导出结构体字段）一律实体化为 1B 哨兵 `0x00`（`size=1, align=1`）+ 独立 no-op `VWT`；在 `GFCBOR1` 线上强制编码为 1B `0xF6` 防放大 |
| **`ZstLinear`** | 携带严格线性重数（$q = 1$, $\Box_1$）的能力令牌/证明见证/锁凭证 ZST | **Late Erasure（晚期擦除）**：在 NLL、Place Trie 部分移动、`Tier L-Strict/Iso/Adj` 闭环与 Wall 2 Gate 2 全部完成前保留完整 SSA 链与消费检查，仅在内部后端入口擦除；**严禁裸 `ZstLinear`（及含之透明结构体）跨越 `GFABI1` 边界**（`E-ABI-LINEAR-ZST-FORBIDDEN`，防止外部按字节复制伪造 $\Box_1$ 令牌） |

### 4.5 `Decimal<S>` 与 SI `unit` 量纲/名义代数（与附录 B §2 协同）

- **`Decimal<S>`（4 层定点数域）**：基于带缩放因子 `S: U32` 的定点整数（如 `Decimal<2>`），支持编译期静态对齐加减与显式舍入策略（`HalfEven` / `Floor` / `Trunc`）乘除，禁止隐式精度截断或与 IEEE 浮点的隐式互转。
- **SI `unit` 量纲代数**：`unit` 声明（`UnitDecl`）以指数向量 $(m, kg, s, A, K, mol, cd)$ 构成编译期阿贝尔群，支持同量纲零开销加减、乘除指数代数化简与显式换算因子校验，消除飞行与金融单位混用错误。

## 5. 5 轴挂起与冻结安全负能力格与 6 大执行边界门禁

### 5.1 5 轴负能力格 $\kappa(\tau)$ 与蕴含律

每个类型 $\tau$ 均由 $\mathbf{JPI}_5$ 自动合取推导其 5 轴负能力向量（含 `PureFrozen` 轴以支持单态化前与跨 `.so`/`.dll` VWT/PWT 静态校验）：

$$\kappa(\tau) = (\text{Copy},\; \text{Send},\; \text{Codec},\; \text{Persisted},\; \text{PureFrozen}) \in \mathbb{B}^5$$

满足 $\mathbf{PureFrozen}(\tau) \iff \mathbf{Send}(\tau) \land \neg\text{HasLinear}(\tau) \land \neg\text{HasArena}(\tau) \land \neg\text{HasInteriorMut}(\tau) \land \neg\text{HasFinalizer}(\tau)$，泛型边界写作 `T by PureFrozen`。

**核心蕴含公理（Persistence Implication Law）**：

$$\mathbf{Persisted}(\tau) \implies \mathbf{Codec}(\tau) \land \mathbf{Send}(\tau)$$

凡不满足 `Codec` 或 `Send` 的类型（包括但不限于 `PtrInt`、`FrozenView<T>`、`Secret<T>`、`BufLease<S, N>`、`Arena` 局部句柄、原始 OS 文件描述符与任意 `InteriorMut` 本地句柄），均自动被推导为 **`!Persisted`**；且 **`!PureFrozen(Secret<T>)`** 恒成立，禁止将 `Secret<T>` 用于 `T by PureFrozen` 约束（`E-SEC-FORBIDDEN-IMPL`）。

### 5.2 6 大执行边界静态门禁

编译器在跨越敏感控制流或执行边界时，`MUST` 强制校验以下 6 道静态门禁（违者一律编译期 fail-closed 拒绝）：

| 门禁编号 | 边界名称 | 强制静态检验条件 | 违规错误码 |
| :---: | :--- | :--- | :--- |
| **Gate 1** | **跨挂起点状态帧边界（`Persisted` CPS Yield）** | 所有跨越持久化续体挂起点存活的局部变量集合 $V_{\text{live}}$ `MUST` 逐一满足 `Persisted(tau)`（自动蕴含 `Codec ∧ Send`） | `E-CAP-NOT-PERSISTED` |
| **Gate 2** | **跨线程 / `Fork-Join` 任务派发边界** | 移交至子线程或跨核任务的闭包捕获环境 `MUST` 满足 `Send`；共享只读值 `MUST` 满足 `PureFrozen(T)` 或由父线程持有 `FrozenView<T>`（要求 `Send(T) ∧ !HasInteriorMut(T)`） | `E-CAP-NOT-SEND` / `E-MEM-PUREFROZEN-VIOLATION` / `E-MEM-FROZENVIEW-INTERIORMUT` |
| **Gate 3** | **`Secret<T>::expose_scoped` Rank-2 `!CPS` 与 CT 路由边界** | `.expose_scoped(\|plain\| ...)` 采用内置 Rank-2 生命周期隔离：明文视图 `plain` 不可逃逸出闭包，闭包体 `MUST` 满足 **`!CPS`**；包含 `.expose_scoped` 或持有 `Secret<T>` 的函数自动标记为 CT 污点单元，强制路由至 `Direct CT` 车道且严禁内联入非 CT 调用方 | `E-SEC-EXPOSE-CPS` |
| **Gate 4** | **`pc_secret` 持久化与外部观测禁令** | 当控制流程序计数器处于受 `Secret<T>` 污点影响的敏感分支上下文（`pc_secret = true`）时，作用域内 `MUST NOT` 执行持久化快照（`GSP2`）、飞行记录写入（`GFTREC01`）、网络/日志外发或 `CowFallback` 动态分配 | `E-SEC-PC-PERSIST` |
| **Gate 5** | **线缆编解码与哈希边界（`Codec` / `DetHash`）** | 传入 `GFCBOR1`/JSON 编解码器的值 `MUST` 满足 `Codec`；传入确定性哈希的值 `MUST` 满足 `DetHash`（硬拦截 `PtrInt` 与 `Secret<T>`） | `E-CAP-NO-CODEC` |
| **Gate 6** | **Zone 边界与 `TestOnly` 隔离门禁** | Zone A 入口 `MUST` 拒绝一切 `!ZoneA` 类型/端口（含 `PtrInt`、`port Atomic` 与 `TestOnly` 测试端口）；Zone C 出口返回值 `MUST` 强制包裹 `Untrusted<T>` | `E-ZONE-BOUNDARY` |
