# Gift Ω 规范 04：统一实体、类型状态与法则演算（Unified Entity, Typestate & Law Calculus）

> **文档编号**：`GIFT-OMEGA-SPEC-04`  
> **覆盖原语**：Primitive 1（统一因果实体与类型状态 / Unified Causal Entity & Typestate）+ Primitive 2（零仪式内嵌法则与次协调验证 / Zero-Ceremony Embedded Laws & Paraconsistent Verification）  
> **上下游对齐**：与 Track 1（核心哲学、极简控制原语与三区架构 $Z_A \mathrel{<:} Z_B \mathrel{<:} Z_C$）、Track 2（零 `@` 极简语法与 30 冻结关键字 LL(1) 文法）、Track 3（核心 $\lambda_{\text{Gift}}$ 类型系统、行多态效应与 MVS-2A 所有权）100% 对齐；完整吸收 `ai_repo` Rule 34（M0 五原语控制骨架、边界公理 A1–A5、不可约规则 R1–R6、Belnap–Dunn 四值双格与 MARCO MUS/MCS 归因）及 Wall 2（`gift-verifier` 极小独立复验核 `GFC1 v2` / de Bruijn 准则）。  
> **性质**：纯形式化语言规范与元理论证明（Pure Design Specification）。

---

## 1. 大统一本体论：将 `type` + `design` + `spec` + `states` 收敛为单一数学对象（Causal Entity）

传统编程语言与形式化工具链将**数据结构**（`struct`/`enum`）、**有状态领域模型**（`class`/`actor`/`design`）、**生命周期协议**（`states`/typestate）与**形式化规约**（`spec`/contract）割裂为四套互不兼容的语法与语义系统，导致严重的同步漂移、重复声明与 $O(K^2)$ 交互复杂度。

Gift Ω 通过**控制结构闭合、领域内容开放**（Rule 34）的第一性原理，将上述四个概念彻底收敛为**唯一核心数学对象——因果实体（Causal Entity, $\mathcal{E}$）**。在表面语法上，所有数据、状态机、协议与法则均统一在单一实体声明之下（零 `@` 属性，零冗余重复声明）。

### 1.1 因果实体（Causal Entity）的十元组形式化定义

一个良构的因果实体 $\mathcal{E}$ 定义为如下十元组：

$$\mathcal{E} \;\triangleq\; \langle \mathsf{Name},\; \vec{\alpha},\; \mathsf{Zone},\; \mathsf{Stor},\; \Sigma,\; \mathcal{V},\; \mathcal{S},\; \Phi_{\text{field}},\; \mathcal{T},\; \mathcal{L} \rangle$$

其中各分量具有严格正交的数学语义：

| 分量 | 数学定义 | 语义说明 |
| :--- | :--- | :--- |
| $\mathsf{Name}$ | $\mathsf{UpperIdent}$ | 实体全局唯一限定名 |
| $\vec{\alpha}$ | $(\alpha_1 : \kappa_1, \dots, \alpha_n : \kappa_n)$ | 类型参数与常量尺度参数（如 `T`、`C: Currency`、`const S: u8`） |
| $\mathsf{Zone}$ | $\{Z_A, Z_B, Z_C\}$ | 所属三区层级（核心确定区 / 持久业务编排区 / 系统边界区），满足 $Z_A \mathrel{<:} Z_B \mathrel{<:} Z_C$ |
| $\mathsf{Stor}$ | $\mathsf{Val} \;\mid\; \mathsf{Db}(\tau_{\text{key}})$ | 存储语义：纯值实体（栈/值语义）或持久化实体（`in Db`，绑定主键与租户隔离） |
| $\Sigma$ | $\{f_1 : \tau_1^{\mu_1}, \dots, f_k : \tau_k^{\mu_k}\}$ | 公共字段记录（$\mu_i \in \{\mathsf{imm}, \mathsf{mut}\}$ 表示不可变或可变） |
| $\mathcal{V}$ | $\{C_1(\vec{\tau}_1), \dots, C_m(\vec{\tau}_m)\}$ | 代数标签变体集合（用于 Sum / Payload ADT）；非 ADT 实体 $\mathcal{V} = \emptyset$ |
| $\mathcal{S}$ | $(S_{\text{set}}, s_0, E_{\text{state}}, \mathsf{tag})$ | 有限显式状态图：$S_{\text{set}}$ 为状态集，$s_0 \in S_{\text{set}}$ 为初态，$E_{\text{state}} \subseteq S_{\text{set}} \times S_{\text{set}}$ 为合法拓扑边，$\mathsf{tag}: S_{\text{set}} \hookrightarrow \mathbb{Z}_{16}$ 为固定线协议标签 |
| $\Phi_{\text{field}}$ | $S_{\text{set}} \to \mathsf{RecTy}$ | 状态专属字段投影函数：为每个显式状态 $s \in S_{\text{set}}$ 映射其独有字段记录 |
| $\mathcal{T}$ | $\{\tau_1, \dots, \tau_r\}$ | 因果变迁集合，每条变迁为 $\mathsf{op}(\vec{x}:\vec{\tau}) : S_{\text{from}} \to S_{\text{to}} \;\mathsf{when}\; G \;\{\; e_{\text{body}} \;\} \;\mathsf{with}\; \varepsilon$ |
| $\mathcal{L}$ | $(\mathcal{L}_{\text{always}}, \mathcal{L}_{\text{keep}}, \mathcal{L}_{\text{never}}, \mathcal{L}_{\text{live}})$ | 内嵌法则族：不变式、守恒律、禁态律与有界活性律 |

**实体构型空间（Configuration Space）**：给定实体 $\mathcal{E}$，其运行时状态空间 $\mathsf{Conf}(\mathcal{E})$ 统一定义为：

$$\mathsf{Conf}(\mathcal{E}) \;\triangleq\; \begin{cases} \llbracket \Sigma \rrbracket \times \biguplus_{C_j(\vec{\tau}_j) \in \mathcal{V}} \llbracket \vec{\tau}_j \rrbracket & \text{若 } \mathcal{V} \neq \emptyset \land \mathcal{S} = \emptyset \\ \biguplus_{s \in S_{\text{set}}} \big(\{s\} \times \llbracket \Sigma \rrbracket \times \llbracket \Phi_{\text{field}}(s) \rrbracket\big) & \text{若 } \mathcal{S} \neq \emptyset \land \mathcal{V} = \emptyset \\ \llbracket \Sigma \rrbracket & \text{若 } \mathcal{V} = \emptyset \land \mathcal{S} = \emptyset \end{cases}$$

**正交良构约束（`WF-ENT-ORTHO`）**：单个实体不可同时声明非空代数变体 $\mathcal{V}$ 与非空状态机 $\mathcal{S}$（即 $\mathcal{V} = \emptyset \lor \mathcal{S} = \emptyset$），因为二者共享同一底层判别标签位（discriminant tag）；状态机实体可通过字段组合任意 ADT 实体。

---

### 1.2 四大传统概念作为 $\mathcal{E}$ 的严格退化特例（Unification Isomorphism）

下表精确刻画了历史上割裂的 4 类语言概念如何作为 $\mathcal{E}$ 的严格子集自然退化：

| 传统概念 | $\mathsf{Stor}$ | $\mathcal{V}$ | $\mathcal{S}$ | $\mathcal{T}$ | $\mathcal{L}$ | 编译期零开销降级目标 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **1. 纯积类型（Record）** | $\mathsf{Val}$ | $\emptyset$ | $\emptyset$ | $\emptyset$ | 可选 `always` | Rust `struct` + 构造期精化验证 |
| **2. 和类型 / 递归 ADT** | $\mathsf{Val}$ | $\neq \emptyset$ | $\emptyset$ | $\emptyset$ | 可选 `always` | Rust `enum` + 自动最小 `Box<T>` (Zone B) / `ArenaIdx<E, N>` (Zone A) |
| **3. 有状态因果机（Machine）** | $\mathsf{Val}$ 或 $\mathsf{Db}$ | $\emptyset$ | $\{\bullet\}$ | $\neq \emptyset$ | `always`/`keep`/`never`/`eventually` | `core_m0::step` 纯状态转移核 + 可选 `SqlxAdapter` |
| **4. 类型状态协议（Typestate）** | $\mathsf{Val}$ 或 $\mathsf{Db}$ | $\emptyset$ | $|S_{\text{set}}| \ge 2$ | $\neq \emptyset$ | 全法则族 + 状态拓扑守卫 | 幽灵状态标记 `E<S>` + 状态专属字段静态投影 + `SMALLINT` CAS |

#### 特例 1：纯积类型（Pure Product / Record）

纯记录是无变体、无状态迁移、仅含公共字段与可选 `always` 精化法则的实体：

```gift
entity MoneyRange {
    min: Decimal<2>
    max: Decimal<2>

    always min >= 0.00
    always min <= max
}
```

形式化规约：$\mathcal{E}_{\text{MoneyRange}} = \langle \mathsf{MoneyRange}, \emptyset, Z_A, \mathsf{Val}, \{\text{min}, \text{max}\}, \emptyset, \emptyset, \emptyset, \emptyset, (\{\text{min} \ge 0, \text{min} \le \text{max}\}, \emptyset, \emptyset, \emptyset) \rangle$。所有构造点自动触发 `always` 证明义务，通过后在运行时擦除检查（零运行时开销）。

#### 特例 2：和类型 / 载荷 ADT 与零手工 `Box` 自动递归消解

和类型与递归树结构直接声明为带变体的实体，**开发者永远无需手写 `Box<T>` 或生命周期标注**：

```gift
entity Result<T, E> = Ok(T) | Err(E)

entity Tree<T> = Leaf(T) | Node(left: Tree<T>, right: Tree<T>)
```

##### 形式化自动递归环检测与最小间接化演算（Auto-Indirection Calculus）

设程序模块内所有实体构成类型包含有向图 $G_{\text{lay}} = (V_{\text{ent}}, E_{\text{lay}})$，其中每条带权边 $e = (A \xrightarrow{c, f} B) \in E_{\text{lay}}$ 表示实体 $A$ 的变体 $c$ 的字段 $f$ 直接按值包含实体 $B$（不经过显式堆容器如 `Vec`/`Map`）。

**定义 1.1（尺寸发散环 / Infinite-Size Cycle）**：实体 $A$ 具有无限栈布局当且仅当 $A$ 属于 $G_{\text{lay}}$ 的某个非平凡强连通分量（SCC）$K$（即 $|K| > 1$ 或存在自环 $A \to A$）。

**定义 1.2（确定性最小反馈边集 $\mathsf{MFES}(K)$）**：对每个非平凡 SCC $K$，编译器按如下确定性规则计算最小反馈边集 $F_K \subseteq E_{\text{lay}}|_K$，使 $(K, E_{\text{lay}}|_K \setminus F_K)$ 成为有向无环图（DAG）：
1. 优先选择使 $|F_K|$ 最小的边集（对单节点自环如 `Tree<T>` 的 `Node(left, right)`，所有自环边均须入选）；
2. 若存在多个等势最小集，按全序字典序 $(\mathsf{Name}(A), \mathsf{VariantIdx}(c), \mathsf{FieldIdx}(f))$ 确定性打破平局，确保跨编译器的 `schema_hash` 与 ABI 布局 100% 稳定。

**规则 `E-REC-INDIRECT-B`（Zone B 自动透明 `Box<T>` 插入）**与 **`E-REC-INDIRECT-A`（Zone A `core_m0` 有界竞技场降级）**：

$$
\frac{
  e = (A \xrightarrow{c, f} B) \in \mathsf{MFES}(K) \qquad \mathsf{Zone}(A) \in \{Z_B, Z_C\}
}{
  \mathsf{LowerField}(A, c, f : B) \;\leadsto\; f : \mathsf{AutoBox}\langle B \rangle
} \;\text{[E-REC-INDIRECT-B]}
$$

$$
\frac{
  e = (A \xrightarrow{c, f} B) \in \mathsf{MFES}(K) \qquad \mathsf{Zone}(A) = Z_A \qquad \mathsf{Cap}(A) = N \in \mathbb{N}^+
}{
  \mathsf{LowerField}(A, c, f : B) \;\leadsto\; f : \mathsf{ArenaIdx}\langle B, N \rangle
} \;\text{[E-REC-INDIRECT-A]}
$$

- **Zone B (`AutoBox<B>`)**：编译期降级为 Rust `Box<B>`，但在 Gift 表面语法、模式匹配（`match t { Node(Leaf(x), r) => ... }`）与 MVS-2A 借用检查中完全透明——编译器在 `DecisionTree` 降低阶段自动插入解引用投影，实现 **ZERO manual `Box`**。
- **Zone A (`core_m0` / `#![no_std]`)**：严禁动态堆分配。编译器自动生成定容竞技场 `BoundedArena<B, N>`（栈/静态内存上界满足 $\le 16\text{ KiB}$ 证明）并将递归边降级为世代校验索引 `ArenaIdx<B, N>`；所有 `Tree` 递归遍历自动受限于静态节点预算 $N$，保持全确定性与有界终止。

**规则 `E-REC-POLY-REJECT`（静态多态递归禁令 / `E-TYP-POLY-RECURSION`）**：

构造类型参数扩展图 $G_{\text{poly}}$：若存在依赖路径 $A\langle\vec{\alpha}\rangle \to^+ A\langle\vec{\tau}\rangle$ 且存在某个参数位置 $i$ 使得 $\tau_i$ 严格包含 $\alpha_i$ 作为真子项（例如 `Nested<T> = End | More(Nested<Vec<T>>)`），则单态化将无限发散：

$$
\frac{
  A\langle \vec{\alpha} \rangle \to^+_{\text{lay}} A\langle \vec{\tau} \rangle \qquad \exists i.\; \alpha_i \subsetneq \mathsf{SubTerms}(\tau_i)
}{
  \Gamma \vdash A \;\text{ill-formed}\; (\texttt{E-TYP-POLY-RECURSION})
} \;\text{[E-REC-POLY-REJECT]}
$$

> **定理 1.2（递归 ADT 自动最小间接化与双区有界性定理）**：对于任意通过 `E-REC-POLY-REJECT` 的实体集，经 `E-REC-INDIRECT-B` / `E-REC-INDIRECT-A` 降级后的布局依赖图 $G'_{\text{lay}}$ 严格无环，每个单态化实体具有有限编译期 `size_of`，Zone B 零手工 `Box` 且 MVS-2A 借用等价，Zone A 零堆分配且严格满足 `core_m0` 栈界。  
> *证明概要*：由 $\mathsf{MFES}$ 定义，移除 $F_K$ 后 $G'_{\text{lay}}$ 为 DAG；由无多态递归约束，单态化闭包有限；对 $G'_{\text{lay}}$ 按拓扑逆序归纳，每节点 `size_of` 为其子字段之和加上有限常数（`sizeof(usize)` 或 `sizeof(u32)`），故有限且可判定。$\blacksquare$

#### 特例 3：有状态因果机（Stateful Machine）

当实体声明可变字段、法则与因果变迁但无多阶段生命周期时（$\mathcal{S} = \{\bullet\}$），它即为纯有状态因果机（完整统一原 `design` + `spec`）：

```gift
entity Vault(id: VaultId) in Db {
    var balance: Money<Usd>
    var reserved: Money<Usd>
    var paid_out: Money<Usd>

    always balance >= 0.00
    always reserved >= 0.00
    keep balance + reserved + paid_out

    pay(amt: Money<Usd>) when amt > 0.00 && balance >= amt {
        balance = balance - amt
        paid_out = paid_out + amt
    }
}
```

#### 特例 4：类型状态协议机（Typestate Protocol）与静态状态专属字段投影

当实体显式声明多状态拓扑 $\mathcal{S}$ 时，状态专属字段直接附着在对应状态节点上，因果变迁直接声明源状态集与目标状态（`Draft -> Paid`）：

```gift
entity Order(id: OrderId) in Db {
    // 公共字段 Σ：所有状态均可访问
    buyer: AccountId
    amount: Money<Usd>

    // 显式状态机 S 与状态专属字段投影 Φ_field
    states {
        Draft     #1 -> Paid | Cancelled
        Paid      #2 { tx_id: TxId, paid_at: Timestamp } -> Shipped | Cancelled
        Shipped   #3 { tx_id: TxId, tracking: TrackingNo }
        Cancelled #4 { reason: Text }
    }

    always amount > 0.00

    pay(tx_id: TxId, now: Timestamp) Draft -> Paid when tx_id != "" {
        enter Paid { tx_id, paid_at: now }
    }

    ship(tracking: TrackingNo) Paid -> Shipped {
        // 此处静态保证 self.tx_id 存在且类型为 TxId
        enter Shipped { tx_id: self.tx_id, tracking }
    }

    cancel(reason: Text) Draft | Paid -> Cancelled {
        enter Cancelled { reason }
    }
}
```

##### 静态状态专属字段投影的形式化推理规则

定义实体 $\mathcal{E}$ 在状态集合 $U \subseteq S_{\text{set}}$（$U \neq \emptyset$）下的**静态可访问字段环境**：

$$\mathsf{VisFields}(\mathcal{E}, U) \;\triangleq\; \Sigma \;\uplus\; \bigcap_{s \in U} \Phi_{\text{field}}(s)$$

当实体处于精确单态 $U = \{s\}$ 时，$\mathsf{VisFields}(\mathcal{E}, \{s\}) = \Sigma \uplus \Phi_{\text{field}}(s)$；当实体处于联合态 $U = \{\text{Draft}, \text{Paid}\}$ 时，仅允许访问所有候选态的**字段交集**。

$$
\frac{
  \Gamma \vdash e : \mathcal{E}\langle U \rangle \qquad (f : \tau) \in \mathsf{VisFields}(\mathcal{E}, U)
}{
  \Gamma \vdash e.f : \tau
} \;\text{[TS-PROJ-OK]}
$$

$$
\frac{
  \Gamma \vdash e : \mathcal{E}\langle U \rangle \qquad f \notin \mathrm{dom}(\mathsf{VisFields}(\mathcal{E}, U))
}{
  \Gamma \vdash e.f \;\text{ill-typed}\; (\texttt{E-STATE-FIELD-UNAVAILABLE})
} \;\text{[TS-PROJ-ERR]}
$$

$$
\frac{
  \begin{array}{c}
    \Gamma \vdash e : \mathcal{E}\langle U \rangle \qquad \tau_{\text{op}} = \mathsf{op}(\vec{x}:\vec{\tau}) : S_{\text{from}} \to S_{\text{to}} \;\mathsf{when}\; G \in \mathcal{T}(\mathcal{E}) \\
    U \subseteq S_{\text{from}} \qquad \Gamma \vdash \vec{v} : \vec{\tau} \qquad \mathcal{E} \text{ 非 } \mathsf{StaleView}
  \end{array}
}{
  \Gamma \vdash e.\mathsf{op}(\vec{v}) : \mathcal{E}\langle S_{\text{to}} \rangle \;\text{!}\; \mathsf{TransErr} \;\mathsf{with}\; \varepsilon_{\text{op}}
} \;\text{[TS-TRANS-CALL]}
$$

$$
\frac{
  \Gamma \vdash e : \mathcal{E}\langle U \rangle \qquad \forall s \in U.\; \Gamma, x : \mathcal{E}\langle \{s\} \rangle \vdash b_s : \tau_{\text{res}}
}{
  \Gamma \vdash \mathsf{match}\; e\; \{\; s(x) \Rightarrow b_s \;\}_{s \in U} : \tau_{\text{res}}
} \;\text{[TS-MATCH-NARROW]}
$$

> **定理 1.3（状态专属字段投影可靠性定理）**：若 $\Gamma \vdash P : \tau$，则在运行时对任意实体状态值 $v = (s, \sigma_{\Sigma}, \sigma_s)$，任何字段访问 $v.f$ 必然满足 $f \in \mathrm{dom}(\sigma_{\Sigma}) \cup \mathrm{dom}(\sigma_s)$。例如在 `Order<Draft>` 上访问 `order.tx_id` 必然触发 `E-STATE-FIELD-UNAVAILABLE`，运行时结构上不可能出现未定义字段解引用或空指针异常。  
> *证明概要*：由 `TS-PROJ-OK`、`TS-TRANS-CALL`（变迁 `enter s'` 强制构造完整记录 $\Phi_{\text{field}}(s')$）与 `TS-MATCH-NARROW`（精确精化分支绑定类型）对求值步数作数学归纳，保持不变式 $v = (s, \dots) \implies s \in U$，进而 $f \in \mathsf{VisFields}(\mathcal{E}, U) \subseteq \Sigma \uplus \Phi_{\text{field}}(s)$。$\blacksquare$

**线协议演化锚定（`TS-EVOL`）**：`states` 中每个状态显式或由 `schema.lock` 自动锁定不可复用的 `SMALLINT` 标签 `#N`；废弃状态必须以墓碑 `_ #N` 占位，严禁复用或静默删除（否则 `gift check --compat` 抛出 `E-WIRE-STATE-EVOLUTION-BREAK`）。

---

## 2. 类型状态 × `PersistedCps<S>` 跨挂起可靠性演算（`TS-CPS-1..3`）

在持久化工作流（`PersistedCps<S>`）中，一次外部端口调用、定时等待或人机审批会导致当前执行帧被序列化至持久存储（`GSP2`）并在数秒甚至数天后恢复。在此期间，数据库行锁早已释放，其他并发事务极可能已将实体从 `Paid` 推进至 `Cancelled`。若直接沿用挂起前的类型状态句柄 `Order<Paid>`，就会发生经典的 **TOCTOU（Time-of-Check to Time-of-Use）状态机绕过漏洞**。

Gift Ω 通过三条正交静态公理 **`TS-CPS-1..3`**，在类型系统层面彻底根除跨挂起 TOCTOU。

### 2.1 三条核心公理的形式化定义

#### 公理 `TS-CPS-1`：事务内强锁与原子乐观 CAS 耦合（In-Tx Row-Lock & Atomic CAS）

持久化实体（$\mathsf{Stor}(\mathcal{E}) = \mathsf{Db}(\tau_{\text{key}})$）的加载与可变变迁必须运行在 `!CPS`（禁止挂起）的 `with Db.tx` 作用域内：
1. **确定性排序加锁**：单实体 `E.load<S>(id)?` 执行 `SELECT ... FROM E WHERE tenant_id = $t AND id = $id FOR UPDATE`；多实体同时加载按主键字典序 `ORDER BY entity_id ASC FOR UPDATE` 消除死锁。加载成功后返回携带静态状态 $S$ 与运行时乐观版本号 $v \in \mathbb{N}$ 的活句柄 $\mathsf{Live}(\mathcal{E}\langle S \rangle, v)$。
2. **原子条件写回**：所有可变变迁降级为带状态与版本号双重谓词的原子 CAS：
   ```sql
   UPDATE orders
      SET state_tag = $to_tag, version = version + 1, ...
    WHERE tenant_id = $t
      AND id        = $id
      AND state_tag = ANY($from_tags)
      AND version   = $expected_v
   ```
   受影响行数为 `0` 时强制返回 `Fail(DbErr.StateConflict)`，确保即使绕过行锁（如外部 SQL 干预）亦无法破坏状态机拓扑。

#### 公理 `TS-CPS-2`：跨挂起自动衰减算子 $\mathsf{Decay}_{\text{CPS}}$（Automatic Stale Decay）

定义类型级同态衰减算子 $\mathsf{Decay} : \mathsf{Type} \to \mathsf{Type}$：

$$
\begin{aligned}
\mathsf{Decay}(\mathcal{E}\langle U \rangle) &\;\triangleq\; \begin{cases}
  \mathsf{StaleView}\langle \mathcal{E}\langle U \rangle \rangle & \text{若 } \mathsf{Stor}(\mathcal{E}) = \mathsf{Db}(\_) \\
  \mathcal{E}\langle U \rangle & \text{若 } \mathsf{Stor}(\mathcal{E}) = \mathsf{Val}
\end{cases} \\
\mathsf{Decay}(\mathsf{StaleView}\langle \tau \rangle) &\;\triangleq\; \mathsf{StaleView}\langle \tau \rangle \qquad \text{（幂等性）} \\
\mathsf{Decay}(\tau_1 \times \tau_2) &\;\triangleq\; \mathsf{Decay}(\tau_1) \times \mathsf{Decay}(\tau_2) \\
\mathsf{Decay}(F\langle \vec{\tau} \rangle) &\;\triangleq\; F\langle \overrightarrow{\mathsf{Decay}(\tau)} \rangle \qquad (F \in \{\mathsf{Vec}, \mathsf{Option}, \mathsf{Result}, \mathsf{Map}, \dots\}) \\
\mathsf{Decay}(\tau_{\text{prim}}) &\;\triangleq\; \tau_{\text{prim}}
\end{aligned}
$$

将其逐点提升至类型环境：$\mathsf{Decay}(\Gamma) \triangleq \{ x : \mathsf{Decay}(\tau) \mid (x : \tau) \in \Gamma \}$。

**核心推理规则 `TS-CPS-YIELD`（跨挂起环境衰减）**：当任意表达式 $e_{\text{susp}}$ 触发可持久挂起效应 $\varepsilon_{\text{cps}} \in \mathsf{CPS\_Effects}$（如端口调用 `Port`、`Durable.sleep`、`Channel.recv`）时，其续体 $e_{\text{cont}}$ 必须在**衰减后的环境** $\mathsf{Decay}(\Gamma)$ 下进行类型检查：

$$
\frac{
  \Gamma \vdash e_{\text{susp}} : \tau_1 \;\mathsf{with}\; \varepsilon_{\text{cps}} \qquad
  \mathsf{is\_cps}(\varepsilon_{\text{cps}}) \qquad
  \mathsf{Decay}(\Gamma),\; x : \mathsf{Decay}(\tau_1) \vdash e_{\text{cont}} : \tau_2 \;\mathsf{with}\; \varepsilon_2
}{
  \Gamma \vdash (\mathsf{let}\; x = e_{\text{susp}};\; e_{\text{cont}}) : \tau_2 \;\mathsf{with}\; (\varepsilon_{\text{cps}} + \varepsilon_2)
} \;\text{[TS-CPS-YIELD]}
$$

**`StaleView` 访问与变迁规则**：

$$
\frac{
  \Gamma \vdash s : \mathsf{StaleView}\langle \mathcal{E}\langle U \rangle \rangle \qquad (f : \tau) \in \mathsf{VisFields}(\mathcal{E}, U)
}{
  \Gamma \vdash s.f : \mathsf{Decay}(\tau) \quad \text{（只读历史快照投影）}
} \;\text{[TS-CPS-STALE-READ]}
$$

$$
\frac{
  \Gamma \vdash s : \mathsf{StaleView}\langle \mathcal{E}\langle U \rangle \rangle \qquad \mathsf{op} \in \mathcal{T}(\mathcal{E})
}{
  \Gamma \vdash s.\mathsf{op}(\vec{v}) \;\text{ill-typed}\; (\texttt{E-STATE-STALE-ACROSS-YIELD})
} \;\text{[TS-CPS-STALE-FORBID]}
$$

#### 公理 `TS-CPS-3`：显式重入与版本/状态重验证（`E.reenter(stale)`）

要从 `StaleView<E<U>>` 恢复可执行变迁的活句柄，唯一合法路径是在新的 `!CPS` `with Db.tx` 作用域内调用 `E.reenter(stale)`（或其状态收窄版本 `E.reenter<S>(stale)`）：

$$
\frac{
  \Gamma \vdash s : \mathsf{StaleView}\langle \mathcal{E}\langle U \rangle \rangle \qquad \mathsf{DbTx} \in \varepsilon \qquad \neg\mathsf{is\_cps}(\varepsilon)
}{
  \Gamma \vdash \mathcal{E}.\mathsf{reenter}(s) : \mathsf{Reenter}\langle \mathcal{E}, U \rangle \;\text{!}\; \mathsf{DbErr} \;\mathsf{with}\; \varepsilon
} \;\text{[TS-CPS-REENTER]}
$$

其中 $\mathsf{Reenter}\langle \mathcal{E}, U \rangle$ 定义为精准代数结果：

```gift
entity Reenter<E, U> =
    | Fresh(entity: E<U>)                  // 版本号与状态均未漂移，已重新加 FOR UPDATE 锁
    | Drifted(latest: E<AnyState>, old_ver: u64, new_ver: u64) // 世界已漂移，强制显式处理
```

便捷操作符 `E.reenter_strict(stale)?` 在 `Drifted` 时直接转化为 `Fail(DbErr.StateConflict)`，返回 `E<U>`。

**与 `GSP2` 租户隔离的协同**：在 `PersistedCps` 从快照恢复执行前，运行时先校验 `GSP2` 中的 MAC 认证 `CpsTenantHeader` 并运行 `DurableLease.reverify`（租户不匹配直接 `Halt(TenantIsolationViolation)`；租约撤销则触发 LIFO `compensate` 回滚），随后才开启新鲜的 Rank-2 租户品牌 $\exists\,'t_{\text{resumed}}$ 并允许 `E.reenter(stale)`。

### 2.2 小步操作语义与零 TOCTOU 主定理

令全局持久存储状态为 $\mathcal{D} : (\mathsf{TenantId} \times \mathsf{EntityId}) \rightharpoonup (s, \sigma, v)$，执行构型为 $\langle \mathcal{D}, \mathcal{K}, \rho, e \rangle$（其中 $\mathcal{K}$ 为事务锁集，$\rho$ 为局部环境）。

关键小步规则：

$$
\begin{aligned}
\text{[S-Suspend]} \quad & \langle \mathcal{D}, \emptyset, \rho, E[\mathsf{yield}(p)] \rangle \;\xrightarrow{\text{suspend}}\; \mathsf{Persisted}(\mathcal{D}, \mathsf{Freeze}(\rho), E[\bullet]) \\
\text{[S-Resume]} \quad & \mathsf{Persisted}(\mathcal{D}, \rho_{\text{frozen}}, E[\bullet]) \;\xrightarrow{\text{env } \mathcal{D} \rightsquigarrow \mathcal{D}',\; \text{res } v}\; \langle \mathcal{D}', \emptyset, \mathsf{MarkStale}(\rho_{\text{frozen}}), E[v] \rangle \\
\text{[S-Reenter-Fresh]} \quad & \frac{\mathcal{D}(t, id) = (s, \sigma, v) \quad s \in U \quad v = v_{\text{snap}}}{\langle \mathcal{D}, \mathcal{K}, \rho, \mathcal{E}.\mathsf{reenter}(\mathsf{Stale}(id, U, v_{\text{snap}})) \rangle \longrightarrow \langle \mathcal{D}, \mathcal{K} \cup \{(t, id)\}, \rho, \mathsf{Fresh}(\mathsf{Live}(id, s, \sigma, v)) \rangle} \\
\text{[S-Reenter-Drift]} \quad & \frac{\mathcal{D}(t, id) = (s', \sigma', v') \quad (s' \notin U \lor v' \neq v_{\text{snap}})}{\langle \mathcal{D}, \mathcal{K}, \rho, \mathcal{E}.\mathsf{reenter}(\mathsf{Stale}(id, U, v_{\text{snap}})) \rangle \longrightarrow \langle \mathcal{D}, \mathcal{K} \cup \{(t, id)\}, \rho, \mathsf{Drifted}(\mathsf{Live}(id, s', \sigma', v'), v_{\text{snap}}, v') \rangle}
\end{aligned}
$$

> **定理 2.1（`TS-CPS-1..3` 零 TOCTOU 状态机保持定理）**：对任意在核心演算下良类型的持久化工作流程序 $P$，以及任意外部并发环境漂移序列 $\mathcal{D}_0 \rightsquigarrow \mathcal{D}_1 \rightsquigarrow \dots \rightsquigarrow \mathcal{D}_k$，在任意可达执行步中，若执行体对持久化实体 $(t, id)$ 发起变迁 $\mathsf{op} : S_{\text{from}} \to S_{\text{to}}$，则必满足：
> 1. $(t, id) \in \mathcal{K}$（当前持有有效事务行锁，且处于 `!CPS` 边界内）；
> 2. 当前数据库真实状态 $\mathcal{D}_{\text{now}}(t, id) = (s_{\text{now}}, \sigma_{\text{now}}, v_{\text{now}})$ 精确满足 $s_{\text{now}} \in S_{\text{from}}$ 且 $v_{\text{now}} = v_{\text{handle}}$。
>
> *证明概要*：构造运行时-静态双不变式 $\mathcal{I}(\mathcal{D}, \mathcal{K}, \rho, \Gamma)$：对任意变量 $x$，若 $\Gamma(x) = \mathcal{E}\langle U \rangle$（非 `StaleView`），则 $\rho(x) = \mathsf{Live}(id, s, \sigma, v)$ 且 $(t, id) \in \mathcal{K}$ 且 $\mathcal{D}(t, id) = (s, \sigma, v)$ 且 $s \in U$。
> - 事务提交或 `S-Suspend` 释放 $\mathcal{K}$ 时，由于 `with Db.tx` 是 `!CPS` 屏障，事务内绝不会发生 `S-Suspend`；事务结束后若句柄逃逸至外层并跨越挂起点，`TS-CPS-YIELD` 强制将其静态类型重写为 $\mathsf{StaleView}\langle \mathcal{E}\langle U \rangle \rangle$，从而从活句柄集合中移出，不变式 $\mathcal{I}$ 保持成立。
> - `TS-CPS-STALE-FORBID` 阻止任何 `StaleView` 直接调用变迁。
> - 唯有经由 `S-Reenter-Fresh` 或 `E.load` 在新事务中重新加锁并比对 $\mathcal{D}_{\text{now}}(t, id)$ 后，才能重新引入活句柄类型 $\mathcal{E}\langle U \rangle$，直接恢复不变式 $\mathcal{I}$。
> 由归纳法，TOCTOU 状态绕过在所有可达轨迹上不可发生。$\blacksquare$

---

## 3. 零仪式法则自动化演算（Zero-Ceremony Law Automation）

传统形式化验证（如 Dafny/Coq/TLA+）要求开发者手写大量 `modifies` 帧条件、辅助循环不变量、归纳强化引理与量词触发器（triggers）。Gift Ω 将法则直接内嵌为实体的一等公民（Primitive 2），并通过**四大自动化机制**实现日常业务零仪式验证。

### 3.1 四类内嵌法则的精确逻辑语义

给定因果实体 $\mathcal{E}$，设其初始状态谓词为 $\mathsf{Init}_{\mathcal{E}}(\sigma_0)$，单步变迁关系为 $\mathsf{Step}_\tau(\sigma, \vec{a}, \sigma')$（包含守卫 $G_\tau(\sigma, \vec{a})$ 与确定性状态更新 $\llbracket e_{\text{body}} \rrbracket$），令全局不变式合取为 $I_{\text{all}}(\sigma) \triangleq \bigwedge_{P \in \mathcal{L}_{\text{always}}} P(\sigma) \land \bigwedge_{Q \in \mathcal{L}_{\text{never}}} \neg Q(\sigma)$。

1. **归纳不变式 `always P`**（生成 3 条验证义务，含防空洞检查）：
   - **初态保持（Initiation）**：$\models \forall \sigma_0.\; \mathsf{Init}_{\mathcal{E}}(\sigma_0) \implies P(\sigma_0)$
   - **归纳保持（Consecution）**：$\forall \tau \in \mathcal{T}.\; \models \forall \sigma, \vec{a}, \sigma'.\; I_{\text{all}}(\sigma) \land \mathsf{Step}_\tau(\sigma, \vec{a}, \sigma') \implies P(\sigma')$
   - **非空真性（Anti-Tautology / PTXLean4 准则）**：存在具体可满足初态证人 $w_0$ 使得 $\mathsf{Init}_{\mathcal{E}}(w_0) \land I_{\text{all}}(w_0) = \mathsf{True}$（交由 Wall 2 `AntiTautologyWitness` 按 `core_m0` 精确求值核验，防止矛盾前提导致所有性质空洞为真）。

2. **守恒律 `keep E`**（二元 `keep buyer + seller` 与任意 N 元 `keep a + b + c`）：
   - 无需手写 `old(...)` 样板，自动展开为双状态关系验证义务：
     $$\forall \tau \in \mathcal{T}.\; \models \forall \sigma, \vec{a}, \sigma'.\; I_{\text{all}}(\sigma) \land \mathsf{Step}_\tau(\sigma, \vec{a}, \sigma') \implies \llbracket E \rrbracket(\sigma') = \llbracket E \rrbracket(\sigma)$$
   - 对金融精度类型 `Decimal<S>`（底层 `i128` 缩放 $10^S$）涉及乘除分摊的场景，结合 `0x08 EuclidScale` 残差界（`Floor`/`Trunc` 下 $0 \le \rho \le n-1$，`HalfEven` 下 $|\rho| \le \lfloor n/2 \rfloor$），通过显式 `rounding_dust` 账户实现精确整数零误差守恒。

3. **禁态律 `never P`**：
   - 语义上严格归约为安全不变式 `always !P`，但在诊断报告与 MARCO 冲突归因中保留其原始否定极性标记（用于 Belnap–Dunn $\mathsf{False}$ 证据构建与人类可读反例解释）。

4. **有界活性律 `eventually P within D`**：
   - 语义：从任意满足 $I_{\text{all}}$ 的可达状态出发，在不超过有界步数或有界虚拟时间 $D$ 内，必然到达满足 $P$ 的状态：
     $$\forall \sigma_0 \models I_{\text{all}}.\; \forall \text{ fair/timed trace } \pi = \sigma_0 \to \sigma_1 \to \dots,\; \exists k \le D.\; \sigma_k \models P$$
   - 自动化放电双通道：
     - **秩函数下降（`by rank(r)`）**：自动验证 $r : \mathsf{Conf}(\mathcal{E}) \to \mathbb{N}$ 满足 $\neg P(\sigma) \implies (0 < r(\sigma) \le D \land r(\sigma') \le r(\sigma) - 1)$；
     - **定时强制推进（`Durable.timer` / Timed MPST `after(d)`）**：当协议边带有强制超时转移时，结合确定性仿真（DST, `by dst(seeds: N)`）或有限步 BMC 放电，证据等级按 Hoare 证据格精确记录。

### 3.2 自动结构框架律（Automatic Structural Frame Law）

为了彻底消除手写 `modifies` 帧清单，编译器对每条变迁 $\tau \in \mathcal{T}$ 执行静态精确路径写集分析（复用 Track 3 的 MVS-2A 路径表）：

$$\mathsf{WriteSet}(\tau) \;\triangleq\; \{ f \in \mathsf{Fields}(\mathcal{E}) \mid \tau \text{ 的控制流图中存在对 } \mathsf{self}.f \text{ 或其子路径的写/可变借用} \}$$

**规则 `LAW-FRAME-INJECT`（自动帧公理注入）**：

$$
\frac{
  \tau \in \mathcal{T}(\mathcal{E}) \qquad U_{\text{unchanged}} = \mathsf{Fields}(\mathcal{E}) \setminus \mathsf{WriteSet}(\tau)
}{
  \mathsf{Step}^{\text{framed}}_\tau(\sigma, \vec{a}, \sigma') \;\triangleq\; \mathsf{Step}_\tau(\sigma, \vec{a}, \sigma') \;\land\; \bigwedge_{f \in U_{\text{unchanged}}} (\sigma'.f = \sigma.f)
} \;\text{[LAW-FRAME-INJECT]}
$$

**规则 `LAW-FRAME-PRUNE`（$O(1)$ 帧无关静态切片消去）**：

$$
\frac{
  \Phi \in \mathcal{L}_{\text{always}} \cup \mathcal{L}_{\text{keep}} \cup \mathcal{L}_{\text{never}} \qquad
  \mathsf{fv}(\Phi) \cap \mathsf{WriteSet}(\tau) = \emptyset
}{
  \mathsf{VC}(\tau, \Phi) \;\leadsto\; \mathsf{TriviallyDischarged}(\text{FrameDisjoint})
} \;\text{[LAW-FRAME-PRUNE]}
$$

> **定理 3.1（自动结构框架律可靠性与切片完备性定理）**：在 MVS-2A 无别名共享（Aliasing XOR Mutability）保证下，任何不在 $\mathsf{WriteSet}(\tau)$ 中的字段在运行时严格保持原值；且当 $\mathsf{fv}(\Phi) \cap \mathsf{WriteSet}(\tau) = \emptyset$ 时，若前置状态满足 $\Phi$，则后置状态必然满足 $\Phi$（对 `keep E`，$\llbracket E \rrbracket(\sigma') = \llbracket E \rrbracket(\sigma)$ 恒成立）。因此 `LAW-FRAME-PRUNE` 与全状态 SMT 求解完全等价，零误报、零漏报。  
> *证明概要*：由 Track 3 MVS-2A 不变量 I1–I2（无悬垂/无别名可变引用），不存在通过其他字段别名间接修改 $f \notin \mathsf{WriteSet}(\tau)$ 的路径；故运行时 $\sigma'.f = \sigma.f$ 必然成立。对表达式结构归纳可得 $\llbracket \Phi \rrbracket(\sigma') = \llbracket \Phi \rrbracket(\sigma)$。$\blacksquare$

### 3.3 多步性质的 Spacer CHC 自动不变量合成与 Wall 2 独立复验

许多真实业务不变式（例如「累计退款总额永不超过已支付订单总额」）本身是**可达不变式**，但并非 **1-步归纳（1-Inductive）**——直接检查 $P(\sigma) \land \mathsf{Step} \implies P(\sigma')$ 会因缺少中间关系（如 `pending_refund <= paid`）而产生伪反例（Spurious CTI）。

Gift Ω 引入**两阶段自动强化流水线**，同时严格遵守 **de Bruijn 准则**（不可信合成器与极小复验核物理隔离）：

1. **CHC 自动编码**：当 Tier 1 1-步归纳检查返回伪反例时，编译器自动将实体状态机编码为线性约束 Horn 子句系统（Linear CHC）：
   $$
   \begin{aligned}
   \mathsf{Init}_{\mathcal{E}}(\vec{x}) &\implies \mathsf{Inv}(\vec{x}) \\
   \mathsf{Inv}(\vec{x}) \land \mathsf{Step}^{\text{framed}}_\tau(\vec{x}, \vec{a}, \vec{x}') &\implies \mathsf{Inv}(\vec{x}') \qquad (\forall \tau \in \mathcal{T}) \\
   \mathsf{Inv}(\vec{x}) \land \neg P(\vec{x}) &\implies \bot
   \end{aligned}
   $$
2. **有界 Spacer / PDR 合成（受 `R6` 预算严格约束）**：调用外部 CHC 引擎（Z3 Spacer）在严格资源预算 $B_{\text{CHC}}$（时间/冲突步数上限）内求解未知谓词 $\mathsf{Inv}$：
   - **情形 A（发现真反例轨迹）**：Spacer 返回有限步具体可达反例 $\sigma_0 \xrightarrow{\tau_1} \dots \xrightarrow{\tau_k} \sigma_k \models \neg P$，编译器直接输出可复现的 `Verdict::Counterexample(w)`；
   - **情形 B（合成强化不变式 $I^*$）**：Spacer 返回闭合无量词公式 $I^*(\vec{x})$ 满足 $I^* \implies P$。编译器**绝不直接信任 Spacer**，而是将 $I^*$ 作为候选不变式回填至 1-步归纳验证条件，生成纯 3-原语 `GFC1 v2` 证书（P1 `RUP` + P2 `EqChain`/ADT + P3 Checked `I256` `Farkas`），送入极小独立复验核 **Wall 2 (`gift-verifier`)** 验证；
   - **情形 C（预算耗尽）**：严格按 Rule 34 `R6` 诚实截断，返回 `Verdict::ResourceLimit(B_CHC)`，并提示用户可选择补充显式辅助 `always` 或切换 `by dst(...)`。

$$
\frac{
  \mathsf{Spacer}(\mathsf{CHC}(\mathcal{E}, P), B_{\text{CHC}}) = \mathsf{Model}(I^*) \qquad
  \mathsf{Wall2Verify}(\mathsf{GFC1}(\mathsf{Init} \Rightarrow I^*,\; I^* \land \mathsf{Step} \Rightarrow I^{*\prime},\; I^* \Rightarrow P)) = \mathsf{Accept}
}{
  \vdash_{\text{Wall2}} \mathcal{E} \models \mathsf{always}\; P \;\;[\mathsf{Proven}]
} \;\text{[LAW-CHC-DEBRUIJN]}
$$

> **定理 3.3（Spacer CHC + Wall 2 de Bruijn 独立复验可靠性定理）**：即使外部 Spacer 求解器存在任意实现缺陷，只要 Wall 2 极小复验核（`gift-verifier`）验收通过，则 $P$ 对 $\mathcal{E}$ 的所有可达状态必然成立，且不增加 Wall 2 任何一行 TCB 代码（`+0 LOC Wall 2 TCB`）。$\blacksquare$

### 3.4 集合级按币种 / 按键守恒（Per-Currency / Per-Key Conservation over Collections）

在真实账本与多币种金库中，资金分布于动态集合（`BoundedMap<AccountId, Account>` 或 `Db` 切片）中，守恒律需跨集合表达：

```gift
entity Ledger {
    var accounts: BoundedMap<AccountId, Account, 1024>

    // 全局求和守恒
    keep sum(accounts.balance)

    // 按币种分组守恒（等价于对每个币种 c 独立守恒）
    keep sum(accounts.balance) by currency

    transfer(from: AccountId, to: AccountId, amt: Money<Usd>)
        when from != to
          && accounts.contains(from)
          && accounts.contains(to)
          && accounts[from].currency == accounts[to].currency
          && accounts[from].balance >= amt
    {
        accounts[from].balance = accounts[from].balance - amt
        accounts[to].balance   = accounts[to].balance + amt
    }
}
```

#### 无量词增量求和公理化（Quantifier-Free Sum-Update Axiom Schema）

若将 `sum(m.balance) by g` 朴素翻译为一阶全称量词加高阶折叠，SMT 求解器极易陷入不可判定发散。Gift Ω 在编译器前端与 Wall 2 的 `BoundedMap` 地面公理模式（Ground Axiom Schema）中引入未解释聚合函数符号 $\mathsf{Sum}_g(m, c)$（表示映射 $m$ 中分组键 $g$ 等于 $c$ 的所有条目余额之和），并对每次基本集合操作生成**精确无量词差分恒等式**：

1. **同组更新（In-Group Update，$k \in \mathrm{dom}(m) \land g(v) = g(m[k])$）**：
   $$\forall c.\; \mathsf{Sum}_g(\mathsf{store}(m, k, v), c) = \mathsf{ite}\big(c = g(v),\; \mathsf{Sum}_g(m, c) - m[k].\text{bal} + v.\text{bal},\; \mathsf{Sum}_g(m, c)\big)$$
2. **跨组更新（Cross-Group Update，$k \in \mathrm{dom}(m) \land g(v) \neq g(m[k])$）**：
   $$\forall c.\; \mathsf{Sum}_g(\mathsf{store}(m, k, v), c) = \begin{cases} \mathsf{Sum}_g(m, c) - m[k].\text{bal} & \text{若 } c = g(m[k]) \\ \mathsf{Sum}_g(m, c) + v.\text{bal} & \text{若 } c = g(v) \\ \mathsf{Sum}_g(m, c) & \text{其他} \end{cases}$$
3. **插入新键（Insert，$k \notin \mathrm{dom}(m)$）与删除键（Remove，$k \in \mathrm{dom}(m)$）**：
   $$\mathsf{Sum}_g(\mathsf{insert}(m, k, v), c) = \mathsf{ite}\big(c = g(v),\; \mathsf{Sum}_g(m, c) + v.\text{bal},\; \mathsf{Sum}_g(m, c)\big)$$
   $$\mathsf{Sum}_g(\mathsf{remove}(m, k), c) = \mathsf{ite}\big(c = g(m[k]),\; \mathsf{Sum}_g(m, c) - m[k].\text{bal},\; \mathsf{Sum}_g(m, c)\big)$$

对上述 `transfer` 示例，编译器通过一次 SSA 线性代换（Skolem 化任意分组键 $c^*$）立即得到：

$$\mathsf{Sum}_{\text{cur}}(m'', c^*) = \big(\mathsf{Sum}_{\text{cur}}(m, c^*) - \text{amt}\big) + \text{amt} = \mathsf{Sum}_{\text{cur}}(m, c^*)$$

该证明义务完全落在 **`QF_LIA + EUF`** 可判定片段内，Tier 1 化简器在 $< 1\text{ ms}$ 内自动放电，并直接输出 `0x06 Farkas` 证书供 Wall 2 复验。对于批量转账循环（Zone A 自动降级为 `BoundedFold`），编译器自动合成循环差分不变量 $\mathsf{Sum}(m_i, c^*) + \mathsf{acc}_i = \mathsf{Sum}(m_0, c^*)$ 实现全自动证明。

### 3.5 Hoare 证据格与传递闭包约束（`EV-1..3`）

所有法则的验证证据落入三元全序格 $\mathcal{E}_{\text{ev}} = (\{\mathsf{Proven} \succ \mathsf{Dst} \succ \mathsf{Trust}\}, \min)$：
- **传递闭包律（`EV-1`）**：若法则 $\varphi$ 的证明依赖了假设集合 $\mathsf{Assump}(\varphi)$（包括同实体辅助函数、其他 `always` 或 `by trust` 豁免），则其有效证据等级为：
  $$\mathsf{eff\_lvl}(\varphi) \;=\; \min\!\Big(\mathsf{own}(\varphi),\; \min_{\psi \in \mathsf{Assump}(\varphi)} \mathsf{eff\_lvl}(\psi)\Big)$$
- 严禁弱假设污染强证明：若 `by smt` 声明的法则依赖了 `by trust` 或 `by dst` 的辅助条件，编译器直接拒绝（`E-VER-ASSUMPTION-WEAKER-THAN-PROOF`）。

---

## 4. Belnap–Dunn 四值冲突双格、MARCO MUS 归因与 `decide` 主权移交（吸收 `ai_repo` Rule 34）

传统逻辑验证器采用经典二值逻辑 $\{\mathsf{True}, \mathsf{False}\}$。一旦业务规范中出现相互矛盾的两条法则（例如多团队合入导致 `always x > 10` 与 `never x > 5` 同时存在），经典逻辑会触发**爆炸原理（Ex Falso Quodlibet, $A \land \neg A \vdash B$）**——导致后续所有安全性质、守恒律与边界检查全部“静默通过”，造成灾难性误判。

Gift Ω 完整吸收 `ai_repo` **Rule 34** 的核心公理（原语 3、原语 5、边界公理 A1–A5 与不可约规则 R1–R6），将验证器的底层语义域升级为 **Belnap–Dunn 四值双格**，配以 **MARCO MUS/MCS 最小冲突归因**与 **`decide "..."` 诚实停机主权移交机制**。

### 4.1 Belnap–Dunn 四值双格 $\mathcal{FOUR}$ 与 Rule 34 `R1` 不坍缩语义

定义 Belnap–Dunn 四值双格 $\mathcal{FOUR} \triangleq (\{\mathsf{None}, \mathsf{True}, \mathsf{False}, \mathsf{Both}\}, \le_t, \le_k)$，其中每个真值代表关于某命题的**正反证据集合** $\mathcal{P}(\{+, -\})$：

- $\mathsf{None} \equiv \emptyset$（未知 / 尚未裁决 / 预算或洞未填）
- $\mathsf{True} \equiv \{+\}$（仅有肯定证据，无冲突）
- $\mathsf{False} \equiv \{-\}$（仅有否定证据，无冲突）
- $\mathsf{Both} \equiv \{+, -\}$（正反证据同时存在——**显式冲突态，绝不坍缩**）

```text
       真值序 (≤_t)                        信息/知识序 (≤_k)
          True                                  Both
         /    \                                /    \
      None    Both                          True    False
         \    /                                \    /
         False                                  None
```

**双格代数运算**：
- **信息合并算子（Knowledge Join, $\oplus_k$）**：对应多条独立法则对同一状态空间的证据叠加，精确对应证据集并集：
  $$\mathsf{True} \oplus_k \mathsf{False} = \mathsf{Both}, \qquad \mathsf{None} \oplus_k v = v, \qquad \mathsf{Both} \oplus_k v = \mathsf{Both}$$
- **真值序合取/析取（$\land_t, \lor_t$）与强否定（$\neg$）**：$\neg\mathsf{True}=\mathsf{False},\; \neg\mathsf{False}=\mathsf{True},\; \neg\mathsf{None}=\mathsf{None},\; \neg\mathsf{Both}=\mathsf{Both}$。

**法则冲突的次协调求值规则（`BD-4VAL-EVAL`）**：

设实体 $\mathcal{E}$ 声明法则集 $C = \{c_1, \dots, c_m\}$（每条带唯一源锚点 `LawId`）。对于任意候选状态/谓词 $\phi$：
- 若存在法则子集 $U^+ \subseteq C$ 蕴含 $\phi$，赋予正证据 $+$；
- 若存在法则子集 $U^- \subseteq C$ 蕴含 $\neg \phi$，赋予负证据 $-$；
- 若法则集整体可满足空间 $\bigcap_{c \in C} \llbracket c \rrbracket = \emptyset$（例如 $L_1: \texttt{always x > 10}$ 与 $L_2: \texttt{never x > 5}$），则在信息序下合并产生：
  $$\llbracket L_1 \rrbracket \oplus_k \llbracket L_2 \rrbracket \;=\; \mathsf{Both} \;\implies\; \mathsf{Verdict} = \mathsf{Conflict}(\mathcal{M}_{\text{MUS}}, \mathcal{C}_{\text{MCS}})$$

**Rule 34 六条不可约规则在法则演算中的精确映射**：
- **`R1`（冲突永不坍缩）**：当 $\mathsf{Eval}(C) = \mathsf{Both}$ 时，编译器**严禁**将 $\mathsf{Both}$ 坍缩为 $\mathsf{True}$ 或 $\mathsf{False}$，并立即中止后续依赖 $C$ 的空洞推演，抛出硬诊断 `E-LAW-CONFLICT-BOTH`。
- **`R2`（局部覆盖不放大）**：实体 $\mathcal{E}_1$ 内部的 $\mathsf{Both}$ 冲突仅隔离于 $\mathcal{E}_1$ 及其直接依赖切片，绝不污染模块内无关实体 $\mathcal{E}_2$ 的独立验证。
- **`R3`（硬约束词典序绝对优先）**：`always` / `keep` / `never` 硬法则处于词典序最高层；任何软偏好或启发式优化目标永不可用于覆盖或补偿硬法则的不可满足性。
- **`R4`（正负传递依赖失效与单调墓碑）**：基于 Salsa 2022 增量查询图，法则或字段变更沿正负依赖闭包精确失效受影响证明义务，相同值更新免失效；废弃状态与历史判例采用单调墓碑保留。
- **`R5`（模态与权限正交）**：逻辑可证性（`Proven`）与外部副作用/主权授权（`Capability` / `host_grant`）严格正交。
- **`R6`（预算耗尽诚实截断）**：在 SMT、Spacer CHC、MARCO MUS/MCS 的所有子调用中，若资源预算 $B$ 耗尽，必须诚实截断并返回 `Verdict::ResourceLimit(b)`，绝不伪造 `Verified` 或不完整 MUS。

**五路封闭裁决输出（5-Way Closed `Verdict`）**：

$$\mathsf{Verdict} \;\triangleq\; \mathsf{Verified}(\pi_{\text{GFC1}}) \;\mid\; \mathsf{Counterexample}(w) \;\mid\; \mathsf{Conflict}(\mathcal{M}_{\text{MUS}}, \mathcal{C}_{\text{MCS}}, \mathcal{W}_{\text{near}}) \;\mid\; \mathsf{UnresolvedHole}(h) \;\mid\; \mathsf{ResourceLimit}(b)$$

### 4.2 MARCO MUS / MCS 精确冲突归因与具体边界证人

当检测到法则冲突（$\mathsf{UNSAT}(C)$，即 $\mathsf{Both}$）时，仅报告“约束不可满足”对工程师与外部 AI 毫无帮助。Gift Ω 内置受预算 `R6` 约束的 **MARCO 算法（Mapping Regions of Constraint Sets）**，同时枚举精确的**最小不可满足子集（MUS）**与**最小修正子集（MCS）**，并为每条冲突法则生成**具体边界证人（Concrete Counterexample Witnesses）**。

#### 形式化定义

给定不可满足约束集 $C = \{c_1, \dots, c_m\}$：
- **MUS（极小冲突核）**：$U \subseteq C$ 是 MUS 当且仅当
  $$\mathsf{UNSAT}(U) \;\land\; \forall c \in U.\; \mathsf{SAT}(U \setminus \{c\})$$
- **MCS（极小修复集）**：$M \subseteq C$ 是 MCS 当且仅当
  $$\mathsf{SAT}(C \setminus M) \;\land\; \forall c \in M.\; \mathsf{UNSAT}((C \setminus M) \cup \{c\})$$
- **Reiter 命中集对偶性**：$M$ 是 $C$ 的 MCS 当且仅当 $M$ 是 $C$ 所有 MUS 族的极小命中集（Minimal Hitting Set）。

#### 受预算门控的 MARCO 算法（Budgeted MARCO with Concrete Witness Extraction）

```text
Algorithm: BudgetedMARCO(C, Budget B) -> (MUS_set, MCS_set, Witnesses, Status)
  Map <- True   // 布尔变量 b_i 表示约束 c_i 是否被选中，维护幂集格 2^C 中未探索区域
  MUS_set <- ∅;  MCS_set <- ∅;  Witnesses <- ∅
  while B.remaining() > 0:
      seed <- MapSolver.get_unexplored_model(Map, bias=maximal)
      if seed == UNSAT:
          return (MUS_set, MCS_set, Witnesses, Complete)
      S <- { c_i ∈ C | seed[b_i] = True }
      (res, model) <- SMT_Check(S, B)
      if res == TIMEOUT:
          return (MUS_set, MCS_set, Witnesses, ResourceLimit(B))
      if res == SAT:
          // 极大化为 MSS（Maximal Satisfiable Subset），其补集即为 MCS
          MSS <- Grow(S, C, B)
          MCS <- C \ MSS
          MCS_set <- MCS_set ∪ { MCS }
          // 阻塞 MSS 的所有子集（它们必然均 SAT）
          Map <- Map ∧ (∨_{c_i ∈ MCS} b_i)
      else: // UNSAT
          // 极小化为 MUS，并同步提取每个 c ∈ MUS 的“删一可满足”边界证人
          (MUS, W_mus) <- ShrinkWithWitnesses(S, B)
          MUS_set <- MUS_set ∪ { MUS }
          Witnesses <- Witnesses ∪ W_mus
          // 阻塞 MUS 的所有超集（它们必然均 UNSAT）
          Map <- Map ∧ (∨_{c_i ∈ MUS} ¬b_i)
  return (MUS_set, MCS_set, Witnesses, ResourceLimit(B))
```

#### 端到端示例归因

考虑如下含冲突实体：

```gift
entity LimitPolicy {
    x: i64
    y: i64

    always x > 10   // L1
    never  x > 5    // L2（等价于 always x <= 5）
    always y >= 0   // L3（与冲突无关）
}
```

编译器执行 `BudgetedMARCO({L1, L2, L3}, B)`，精确输出：
1. **Belnap–Dunn 状态**：$\mathsf{Both}$（触发 `E-LAW-CONFLICT-BOTH`，绝不坍缩）；
2. **精确 MUS**：$\mathcal{M}_{\text{MUS}} = \{\{L_1, L_2\}\}$（**精准剥离无关法则 `L3`**）；
3. **精确 MCS（最小修复建议）**：$\mathcal{C}_{\text{MCS}} = \{\{L_1\}, \{L_2\}\}$（修改或放宽 `L1` 或 `L2` 之一即可恢复一致性）；
4. **具体边界证人（Concrete Counterexample Witnesses）**：
   - 撤除 `L2` 后的可行证人：$w_{-L_2} = \{x = 11,\; y = 0\}$（满足 `L1` 与 `L3`，违反 `L2`）；
   - 撤除 `L1` 后的可行证人：$w_{-L_1} = \{x = 5,\; y = 0\}$（满足 `L2` 与 `L3`，违反 `L1`）。

> **定理 4.1（Belnap–Dunn `R1` 次协调不坍缩与 MARCO MUS 最小性定理）**：
> 1. **不坍缩性**：若法则集 $C$ 不可满足，则求值器必然返回 $\mathsf{Conflict}$ 或 $\mathsf{ResourceLimit}$，永不返回 $\mathsf{Verified}$；
> 2. **MUS 极小性**：若 `BudgetedMARCO` 在预算内完成 `ShrinkWithWitnesses`，则每个输出 $U \in \mathcal{M}_{\text{MUS}}$ 严格满足不可满足极小性，且其附带的每个边界证人 $w_{-c}$ 均满足 $w_{-c} \models (U \setminus \{c\}) \land \neg c$。  
> *证明概要*：(1) 由入口抗空洞检查（`AntiTautologyWitness`）与四值合并规则，不可满足前提永不进入 `Verified` 构造器。(2) `ShrinkWithWitnesses` 对候选核心中每个 $c \in U$ 逐一测试 $U \setminus \{c\}$：若仍 UNSAT 则删除 $c$，否则保留 $c$ 并记录 SMT 返回的具体模型 $w_{-c} \models U \setminus \{c\}$；因为 $U$ 不可满足，必有 $w_{-c} \models \neg c$。$\blacksquare$

### 4.3 `decide "..."` 类型洞：诚实停机与主权移交（Honest Halting & Sovereignty Handoff）

依据 `ai_repo` Rule 34 边界公理 **`A3`（排除开放语用与 PSPACE/PPAD 价值博弈）**与**原语 5（诚实停机与主权移交）**，当业务逻辑面临无法通过纯数学推导解决的**规范性商业权衡（Normative Business Trade-off）**时（例如：“VIP 用户超过 30 天退款时，手续费由平台承担还是商家承担？”），编译器与外部 AI 绝不允许静默编造默认分支。

Gift Ω 提供一等类型洞原语 `decide "问题描述"`：

```gift
entity RefundCase(id: RefundId) in Db {
    amount: Money<Usd>
    days_since_purchase: u32
    is_vip: bool

    always amount > 0.00

    resolve_fee() -> Money<Usd> {
        if days_since_purchase <= 30 {
            0.00
        } else if is_vip {
            decide "VIP 用户超过 30 天退款，手续费应免除还是收取 5%？"
        } else {
            amount * 0.05
        }
    }
}
```

#### 类型推导与诚实停机规则

$$
\frac{
  \mathsf{ValidType}(\Gamma, \tau) \qquad \Phi_{\text{goal}} = \mathsf{Obligations}(\Gamma, \tau, \mathcal{L})
}{
  \Gamma \vdash (\mathsf{decide}\; \text{msg}) : \tau \;\leadsto\; \mathsf{EmitHole}\langle \text{msg}, \Gamma_{\text{live}}, \tau, \Phi_{\text{goal}} \rangle
} \;\text{[DECIDE-HOLE-TYPE]}
$$

$$
\frac{
  \mathsf{Holes}(P) \neq \emptyset \qquad \mathsf{Mode} = \texttt{--strict}
}{
  \mathsf{Compile}(P) \;\longrightarrow\; \mathsf{Verdict::UnresolvedHole}(\mathsf{HoleReport}(\mathsf{Holes}(P))) \quad (\texttt{E-HOLE-UNRESOLVED-STRICT})
} \;\text{[DECIDE-HALT-STRICT]}
$$

`HoleReport` 向人类决策者（与外部只读 AI 助手）输出结构化主权移交包：
- **精确位置与自然语言议题**（`msg`）；
- **活跃上下文变量与当前类型状态**（$\Gamma_{\text{live}}$ 与 $\mathcal{E}\langle U \rangle$）；
- **期望返回类型**（$\tau$）；
- **法则可行域约束**（$\Phi_{\text{goal}}$，即任何候选决策必须满足的 `always`/`keep`/`never` 上下界，例如 `0.00 <= result <= amount`）。

#### `decide` 四阶段主权生命周期（严格遵守 `A2` 与 `A4`）

| 阶段 | 名称 | 允许操作 | 权限与边界公理约束 |
| :--- | :--- | :--- | :--- |
| **Stage 1** | `Open` | 在探索模式（`gift check --allow-holes`）与测试中注入临时 mock 裁决 | `--strict` / 生产构建强制诚实停机（`E-HOLE-UNRESOLVED-STRICT`） |
| **Stage 2** | `Proposed` | 人类或外部 AI 提交候选实现代码 + 反例与 DST 压测报告 | 严格遵守 **`A4`**（主审物理分离）：外部 AI 永不可自铸批准签名 |
| **Stage 3** | `Ratified` | 人类主权方审查并签署，将洞替换为确定性 `.gift` 代码（或外部纪元切换的 `precedent` 规则） | 严格遵守 **`A2`**：规范立法仅发生于外部纪元切换，求值步内零开放本体突变 |
| **Stage 4** | `Verified` | 经由 Tier 1/2/3 与 Wall 2 (`GFC1 v2`) 复验通过，类型洞彻底消除 | `--strict` 构建放行，生成可复验确定性证书 |

> **定理 4.2（`decide` 类型洞诚实停机与主权隔离定理）**：在 `--strict` 模式下，任何包含未决 `decide` 洞的程序均必然停机于 `Verdict::UnresolvedHole`，绝不产生可执行生产字节码或 `GFC1` 认证；外部 AI 实体仅能将状态从 `Open` 推进至 `Proposed`，无法在无人类主权签名下跃迁至 `Ratified`/`Verified`。$\blacksquare$

---

## 5. 核心推理规则索引、诊断码与 Track 1–3 一致性核验矩阵

### 5.1 关键诊断码注册表

| 诊断码 | 级别 | 触发规则 | 语义说明 |
| :--- | :--- | :--- | :--- |
| `E-TYP-POLY-RECURSION` | Error | `E-REC-POLY-REJECT` | 检测到多态递归，单态化不可终止 |
| `E-STATE-FIELD-UNAVAILABLE` | Error | `TS-PROJ-ERR` | 在当前实体状态（或联合状态）下尝试访问不存在的状态专属字段 |
| `E-STATE-STALE-ACROSS-YIELD` | Error | `TS-CPS-STALE-FORBID` | 跨持久挂起后尝试直接对 `StaleView<E>` 执行状态变迁，须先 `E.reenter(stale)` |
| `E-WIRE-STATE-EVOLUTION-BREAK` | Error | `TS-EVOL` | 破坏性删除或复用 `schema.lock` 中已锚定的 `states` 标签 `#N` |
| `W-STATE-VACUOUS-TRANSITION` | Warning | `P6` 守卫 SAT | 变迁守卫 `when G` 在当前不变式下永假（死变迁） |
| `E-VER-ASSUMPTION-WEAKER-THAN-PROOF` | Error | `EV-1` | 强证明法则（`Proven`）依赖了弱证据假设（`Dst` 或 `Trust`） |
| `E-LAW-CONFLICT-BOTH` | Error | `BD-4VAL-EVAL` (`R1`) | 法则集在 Belnap–Dunn 格中落入 `Both` 冲突态，附带 MARCO MUS/MCS 与边界证人 |
| `E-HOLE-UNRESOLVED-STRICT` | Error | `DECIDE-HALT-STRICT` | `--strict` 模式下存在未决 `decide "..."` 类型洞，诚实停机移交主权 |
| `E-VER-BUDGET-EXCEEDED` | Error | `R6` | SMT / Spacer CHC / MARCO 子调用预算耗尽，诚实截断返回 `ResourceLimit` |

### 5.2 与 Track 1–3 及 `ai_repo` Rule 34 的 100% 一致性核验矩阵

| 架构约束维度 | Track 1–3 / Rule 34 宪法要求 | 本规范（Track 4）对齐实现 | 一致性状态 |
| :--- | :--- | :--- | :--- |
| **极简构造与零 `@`** | 零 `@` 属性，30 冻结关键字，LL(1) 确定性文法 | 统一 `entity` 融合 `type`/`design`/`spec`/`states`；零 `@`；`always`/`keep`/`never`/`eventually`/`states`/`enter` 均不破坏 LL(1) | **100% 对齐** |
| **三区隔离 ($Z_A \mathrel{<:} Z_B \mathrel{<:} Z_C$)** | Zone A 零堆分配与 $\le 16\text{ KiB}$ 栈界；Zone B 持久编排 | 递归 ADT 在 Zone A 自动降级 `ArenaIdx<E, N>`，Zone B 自动透明 `Box<T>`；`in Db` 与 `PersistedCps` 仅属 Zone B | **100% 对齐** |
| **MVS-2A 所有权协同** | 无别名可变借用，零 `unsafe` in `core_m0` | 自动结构框架律 `WriteSet` 复用 MVS-2A 路径表，保证帧公理零别名逃逸 | **100% 对齐** |
| **Wall 2 de Bruijn 隔离** | `gift-verifier` 极小独立复验核（`GFC1 v2`），`+0 LOC` 膨胀 | Spacer CHC 合成结果、`BoundedMap` 增量守恒、抗空洞证人均统一归约为 `GFC1 v2` 复验 | **100% 对齐** |
| **`ai_repo` Rule 34** | 五原语控制骨架、A1–A5、R1–R6、Belnap–Dunn、MARCO MUS | 四值双格 `R1` 不坍缩、5 路封闭 `Verdict`、预算门控 MARCO MUS/MCS 与 `decide` 四阶段主权移交全量落地 | **100% 对齐** |
