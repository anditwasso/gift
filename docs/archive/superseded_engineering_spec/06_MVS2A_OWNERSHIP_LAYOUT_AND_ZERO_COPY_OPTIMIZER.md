# Gift Ω 编译器优化与 Rust 2024 代码生成理论规范

**文档编号**：`GIFT-OMEGA-SPEC-06`  
**主题**：MVS-2A + Perceus 零生命周期所有权综合、全程序优化与零拷贝 `#![forbid(unsafe_code)]` Rust 2024 代码生成  
**目标水准**：PLDI / CGO 级编译器优化与后端理论规范（纯设计规范，可直接映射至实现）  
**状态**：Architectural Lock（与 Gift Ω 3-Zone、`core_m0` 双缓冲 ABI、Wall 2 `GFC1 v2` 及 `gift-vm` 双后端完全对齐）

---

## 0. 核心命题与设计哲学

> **核心命题**：一门对用户完全隐藏生命周期标注（`'a`）、借用语法（`&` / `&mut`）、`Box`/`Rc`/`Arc` 与内存布局控制权的**零控制高层值语义语言（Gift Ω）**，如何编译为最优的、零 `#[allow(...)]`、100% 通过 `rustc --edition 2024 -C opt-level=3 -D warnings` 且带 `#![forbid(unsafe_code)]` 的 Rust 2024 机器级高效代码？

传统方案在“高层值语义”与“Rust 级零开销”之间存在三重鸿沟：
1. **所有权鸿沟**：朴素值语义翻译处处插入 `.clone()` 与 `Arc::new()`，触发灾难性的堆分配、原子引用计数抖动与缓存失效。
2. **借用检查鸿沟**：自动生成的 `&` / `&mut` 代码极易触发 `rustc` NLL（Non-Lexical Lifetimes）借用冲突（如双阶段借用、匹配分支重叠借用、容器 `Entry` 生命周期延长、闭包捕获冲突），迫使编译器退回到 `.clone()` 或引入 `unsafe`。
3. **抽象惩罚鸿沟**：代数效应（`with [E]`）、高阶管道（`|>`）、边界安全检查与泛型多态若按动态派发或中间容器朴素翻译，会产生 `Box<dyn ...>` 虚表、中间 `Vec` 分配与大量冗余分支。

Gift Ω 的答案不是“事后启发式修补”，而是**六阶段目标无关解耦 IR 管线 + MVS-2A/Perceus 形式化所有权综合 + 四大跨过程全程序优化 Pass（Pass A–D）**。其核心不变量如下：
- **值语义观察等价性（Observational Value-Semantics Equivalence）**：任何所有权降级（`&T`、`&mut T`、就地复用、`CowArc`、`split_at_mut`）均不改变源程序的值语义可观察行为。
- **NLL 可接受性定理（NLL Acceptability Theorem）**：经 MVS-2A + 规范化变换 $\mathcal{T}_a$–$\mathcal{T}_e$ 降级后的 Rust 2024 代码，在**标准 `rustc` NLL（无需 Polonius、无需 `unsafe`）**下 100% 通过借用检查。
- **零证明运行时开销（Zero-Overhead Proof Erasure）**：Wall 2（`gift-verifier`）在 MIR/M0-ANF 层完成独立验证后彻底擦除所有幽灵变量与证明见证，同时将已被证明的区间/非零/边界事实喂给后端消除运行时检查。

---

## 1. 六阶段目标无关编译器管线（解耦 IR 架构）

Gift Ω 编译器采用严格单向、无环、跨阶段契约清晰的六阶段管线。各阶段通过 Salsa 2022 增量查询防火墙隔离；**任何 Rust 语法细节不得泄漏至 Stage 1–3，任何 LLVM/VM 机器细节不得泄漏至 Stage 1–5**。

```text
Stage 1: Gift Ω Surface (AST + Sidecar TriviaMap)
   │  LL(1) 解析、8 构式、零生命周期标注、无损注释保留
   ▼
Stage 2: Canonical Causal Core (HIR)
   │  脱糖 |> / on_err / decide、Maranget DecisionTree、DefId 解析、区域边界标记
   ▼
Stage 3: Inferred & Proof-Annotated THIR
   │  双向 HM + Leijen Scoped Row Effects、Zone 子类型 (Z_A <: Z_B <: Z_C)、
   │  P1.5 多态递归终止检查、CoherenceIndex、SMT 契约/不变式附着
   ▼
Stage 4: Ownership & Layout MIR (MVS-2A + Perceus + Pass A/B/C/D)
   │  Pass A: 跨过程区间/差分边界抽象解释
   │  Pass C: |> 管道融合 (Zero-Alloc BoundedFold)
   │  MVS-2A + Perceus: 零生命周期所有权、借用、就地复用与 Split-Borrow 综合
   │  Pass B: SoA/AoS 与 64B 缓存行布局优化 + 双缓冲 step ABI + <=16 KiB 栈界 DP
   │  Pass D: 静态单态化 + Koka 静态证据传递 + 全程序死代码与警告清理
   ▼
Stage 5: Verified MIR (Wall 2 GFC1 v2 + Proof Erasure)
   │  Zone A 规范化为 5-Shape 无环 M0-ANF → 导出 VC + GFC1 v2 证书
   │  独立 Wall 2 (gift-verifier, <=2,200 LOC TCB) 复验 → 幽灵与证明擦除
   ▼
Stage 6: Dual Backend (目标分支)
   ├── Path A: Optimal Rust 2024 Backend (#![forbid(unsafe_code)], -C opt-level=3 -D warnings)
   └── Path B/C: Deterministic gift-vm Backend (GFVM1 16B 定长寄存器字节码 + GFPLG1 + DDC Oracle)
```

### 1.1 各阶段核心 IR 数据结构与解耦契约

```rust
// ============================================================
// Stage 2: Canonical Causal Core (HIR) — 脱糖但未类型推导
// ============================================================
pub struct HirModule {
    pub pkg_id: PkgId,
    pub items: Vec<HirItem>,
    pub causal_edges: Vec<CausalDep>, // 跨设计 Assume-Guarantee 无环依赖
}

pub enum HirExpr {
    Lit(ConstVal),
    Local(LocalId),
    Call { callee: DefId, type_args: Vec<HirTy>, args: Vec<HirExpr> },
    Let { pat: HirPat, init: Box<HirExpr>, body: Box<HirExpr> },
    Match { scrutinee: Box<HirExpr>, tree: DecisionTree<HirExpr> }, // Maranget 编译产物
    Handle { effect: EffectId, handler: HandlerDef, body: Box<HirExpr> },
    Pipeline { src: Box<HirExpr>, stages: Vec<PipeOp> }, // 保留至 Pass C 融合
    BoundedFold { iter: Box<HirExpr>, cap: ConstCap, init: Box<HirExpr>, step: Box<HirExpr> },
    Decide { auth: Box<HirExpr>, guards: Vec<Guard>, commit: Box<HirExpr>, post: Vec<Pred> },
}

// ============================================================
// Stage 3: Inferred & Proof-Annotated THIR — 全类型/效应/证明标注
// ============================================================
pub struct ThirFn {
    pub def_id: DefId,
    pub zone: Zone,                    // ZoneA (core_m0) | ZoneB (app) | ZoneC (host)
    pub params: Vec<(LocalId, Ty)>,
    pub ret_ty: Ty,
    pub eff_row: EffRow,               // Leijen 有序行多态效应 [E1, E2, ..e]
    pub preconditions: Vec<FormulaId>, // 指向共享无环 Term DAG
    pub postconditions: Vec<FormulaId>,
    pub conservation: Vec<ConservationRule>,
    pub body: ThirExpr,
}

// ============================================================
// Stage 4: Ownership & Layout MIR (MVS-2A + Perceus)
// ============================================================
pub struct MirBody {
    pub def_id: DefId,
    pub zone: Zone,
    pub locals: IndexVec<LocalId, LocalDecl>,
    pub blocks: IndexVec<BasicBlock, BasicBlockData>,
    pub evidence_params: Vec<EvidenceParam>, // Pass D Koka 静态证据参数
    pub layout_plan: LayoutPlan,             // Pass B SoA/AoS 与对齐决策
    pub stack_bound_bytes: u32,              // Pass B 静态栈上界 (Zone A <= 16_384)
}

pub struct LocalDecl {
    pub ty: Ty,
    pub mode: PassMode,                // ByValCopy | ByRef | ByMutRef | ByMove | CowArc
    pub interval: IntervalFact,        // Pass A 跨过程区间事实 [lo, hi]
    pub live_range: RegionSpan,        // MVS-2A 词法/非词法借用区间
    pub is_ghost: bool,                // Stage 5 证明擦除标记
}

pub enum MirStmt {
    Assign(Place, Rvalue),
    // MVS-2A 显式借用与 Split-Borrow 指令
    Borrow { dst: LocalId, kind: BorrowKind, place: Place },
    SplitBorrowSlice { left: LocalId, right: LocalId, base: Place, mid: Operand, proof: ProofToken },
    SplitBorrowFields { bindings: Vec<(LocalId, FieldIdx)>, base: Place },
    EndBorrow(LocalId),                // 显式结束借用，映射为 drop/作用域闭合
    // Perceus 显式所有权与就地复用指令
    Dup(LocalId),                      // 仅对 CowArc/堆句柄生效；Copy 类型无指令
    Drop(LocalId),                     // 确定性 LIFO 释放
    ReuseToken { token: LocalId, src: LocalId }, // 死变量内存槽位就地复用令牌
    CowMakeMut { dst: LocalId, src: LocalId, in_loop: bool }, // 触发 W-MEM-COW-QUADRATIC 检查
    // 证明与检查节点（Stage 5 可擦除或降级）
    CheckedOp { dst: LocalId, op: ArithOp, lhs: Operand, rhs: Operand, elided: Option<ProofToken> },
    GhostAssert(FormulaId),            // Stage 5 擦除
}
```

### 1.2 Stage 5 与 Stage 6 的严格边界

| 阶段 | 输入 | 核心产物 | 硬性不变量 |
| :--- | :--- | :--- | :--- |
| **Stage 5 (Verified MIR)** | 优化后 `MirBody` + `GFC1 v2` 证书 | 擦除幽灵后的 `VerifiedMir`（Zone A 为 5-Shape 无环 `M0-ANF`） | 1. Wall 2 独立重提取 VC 并校验 `GFC1 v2`（TCB $\le 2,200$ LOC）<br>2. 所有 `elided: Some(ProofToken)` 必须有对应的 `GFC1 v2` 见证<br>3. `is_ghost == true` 的全部局部变量与 `GhostAssert` 100% 擦除 |
| **Stage 6A (Rust 2024)** | `VerifiedMir` | `#![forbid(unsafe_code)]` Rust 2024 crate（`core_m0` 为 `#![no_std]`） | 1. 零 `#[allow(...)]`、零 `unsafe`、零 `Box<dyn ...>`<br>2. `rustc --edition 2024 -C opt-level=3 -D warnings` 0 警告<br>3. 100% 满足标准 NLL 借用检查 |
| **Stage 6B (`gift-vm`)** | `VerifiedMir` | `GFPLG1` 字节码模块（`GFVM1` 16B 定长寄存器指令） | 1. 与 Path A 共享 `gift-core-axioms::kernels`，数值/集合零语义漂移<br>2. 每基本块入口插入 `ChargeFuel`，静态 `WCF_upper` 保证不中途 OOF<br>3. Path C DDC 差分预言机逐位比对 `GFCBOR1` 输出与 `BLAKE3` 轨迹 |

---

## 2. MVS-2A + Perceus 零生命周期所有权综合

Gift Ω 表面语言遵循**纯可变值语义（Mutable Value Semantics, MVS）**：逻辑上每次赋值、传参、返回都是独立值的传递。**MVS-2A（Two-Phase Alias-Aware Mutable Value Semantics）** 联合 **Perceus 引用计数与就地复用演算（Reinking et al., PLDI 2021）**，在 MIR 阶段自动综合出零生命周期标注、借用优先的 Rust 2024 所有权计划。

### 2.1 形式化抽象状态与四大不变量

在 MIR 的每个程序点 $\ell$，MVS-2A 维护五元组抽象状态：

$$\Delta_\ell = (\Gamma,\ \Omega_\ell,\ \Lambda_\ell,\ \mathcal{A}_\ell,\ \mathcal{D}_\ell)$$

- $\Gamma : \text{LocalId} \to \text{Ty}$：静态类型环境。
- $\Omega_\ell : \text{Place} \to \{\text{OwnedUnique},\ \text{OwnedShared},\ \text{Moved},\ \text{PartiallyMoved}(F),\ \text{CopyVal}\}$：所有权与唯一性状态。
- $\Lambda_\ell : \text{LoanId} \to (\text{Place},\ \text{MutKind},\ \text{Region})$：活跃借用集合（$\text{MutKind} \in \{\text{Shared}, \text{Unique}\}$）。
- $\mathcal{A}_\ell : \text{LocalId} \to \mathcal{P}(\text{Place})$：可能别名与投影路径前缀集合。
- $\mathcal{D}_\ell : \text{Stack}(\text{LocalId})$：确定性 LIFO 析构栈。

**强制不变量（I1–I4）**：
- **I1（Aliasing XOR Mutability）**：对任意两个活跃借用 $(\pi_1, k_1), (\pi_2, k_2) \in \Lambda_\ell$，若路径前缀相交（$\pi_1 \not\perp \pi_2$），则必有 $k_1 = k_2 = \text{Shared}$。
- **I2（Ancestor/Descendant Freeze）**：若 $\pi$ 存在活跃借用，则在 `EndBorrow` 前禁止对 $\pi$ 的任何祖先或后代执行写操作或移动（`Moved`）。
- **I3（Linear Lease & `!CPS` Pin Discipline）**：`OneShotLease<Cap>` 在每条控制流路径上**恰好消耗一次**（转化为 `RevokedLease<Cap>`），且任何借用引用不得跨越 Zone B `PersistedCps` 的 `yield` 挂起点。
- **I4（Deterministic LIFO Drop & Explicit `EndBorrow`）**：所有非 `Copy` 局部值按逆声明序释放；借用在最后使用点立即插入 `EndBorrow`，确保词法/非词法区间最小化。

### 2.2 完整数据流综合算法（5 阶段不动点）

MVS-2A + Perceus 综合器在函数调用图的逆拓扑序（Callee 先于 Caller）上执行 5 个子步骤，保证过程间签名推断与过程内借用降级一次收敛。

#### 子步骤 1：类型属性分类（`Copy` vs `HeapHandle` vs `LargeValue`）

定义编译期布局阈值常数 `COPY_CACHELINE_LIMIT = 128` 字节（恰好 **2 条 64B 缓存行**，与 `core_m0` `LARGE_VAL_THRESHOLD = 128` 锁定一致）：

$$\text{is\_small\_copy}(T) \iff \text{no\_heap\_handles}(T) \land \neg\text{is\_linear}(T) \land \text{sizeof}(T) \le 128$$

- 满足 $\text{is\_small\_copy}(T)$ 的纯值记录自动标注 `#[derive(Copy, Clone)]`，按值传递与 `*x` 返回，**0 `.clone()`、0 引用计数、0 堆分配**。
- 超过 128B 的无堆记录（如 Zone A `State`、大型 `BoundedMap`）归类为 `LargeValue`，禁止隐式按值拷贝，优先借用（`&T`/`&mut T`）或稀疏 `clone_from`。
- 含动态堆句柄的类型（Zone B/C `Vec`/`String`/`BTreeMap` 或大型嵌套 ADT）归类为 `HeapHandle`，按唯一性决定 `OwnedUnique`（直接 `T`/`&mut T`）或 `OwnedShared`（`CowArc<T>`）。

#### 子步骤 2：过程间逃逸与只读分析（Backward + Summary Fixpoint）

定义逃逸格（Escape Lattice）：
$$\text{NoEscape} \sqsubset \text{ReturnAlias} \sqsubset \text{StoreEscape}$$

对函数 $f(p_1, \dots, p_n) \to R$ 的每个形参 $p_i$，计算摘要 $\text{ParamSummary}(f, i) = (\text{mutated}, \text{escape}, \text{consumed})$：

```rust
pub struct ParamSummary {
    pub mutated: bool,      // 函数体内是否对 p_i（或其投影）执行写操作
    pub escape: EscapeKind, // NoEscape | ReturnAlias | StoreEscape
    pub consumed: bool,     // 是否作为所有权移交给另一 StoreEscape 位置或返回
}

pub fn synthesize_param_mode(ty: &Ty, sum: &ParamSummary, zone: Zone) -> PassMode {
    if ty.is_linear_lease() {
        return PassMode::ByMove; // OneShotLease<Cap> 必须按值线性移交
    }
    // 规则 1: 小型纯值 Copy 记录 (<= 128B) 且不修改 -> 按值 Copy，0 .clone()
    if is_small_copy(ty) && !sum.mutated {
        return PassMode::ByValCopy;
    }
    // 规则 2: 只读且不逃逸 -> 借用优先 (&T / &str / &[u8] / &[E])
    if !sum.mutated && sum.escape == EscapeKind::NoEscape {
        return PassMode::ByRef(specialize_ref_view(ty));
        // Text -> &str, Bytes -> &[u8], List<E>/BoundedVec<E,N> -> &[E], T -> &T
    }
    // 规则 3: 被修改且满足就地复用返回模式 (x = update(x)) -> &mut T 就地修改
    if sum.mutated && sum.escape == EscapeKind::ReturnAlias && !ty.is_cow_forced() {
        return PassMode::ByMutRef;
    }
    // 规则 4: 逃逸且可能共享的大值 (Zone B/C) -> CowArc<T>
    if !is_small_copy(ty) && sum.escape == EscapeKind::StoreEscape && zone != Zone::ZoneA {
        return PassMode::CowArc;
    }
    // 规则 5: 其余按所有权移动 (Zone A 大结构体若需返回则降级为 out: &mut T)
    if zone == Zone::ZoneA && ty.sizeof() > 128 {
        PassMode::ByOutMutRef
    } else {
        PassMode::ByMove
    }
}
```

#### 子步骤 3：精确活跃性分析与 Perceus 就地复用（`x = update(x)` → `&mut T`）

在过程内 CFG 上执行标准后向精确活跃性分析（Place-Sensitive Liveness）：

$$\text{LiveOut}(B) = \bigcup_{S \in \text{succ}(B)} \text{LiveIn}(S), \qquad \text{LiveIn}(B) = \text{Use}(B) \cup (\text{LiveOut}(B) \setminus \text{Def}(B))$$

当遇到赋值语句 `x = f(y, ...)`（或结构更新 `x = x with { field: v }`）时，**Perceus 就地复用判定条件**如下：

1. **实参死亡性（Dead-After-Call）**：$y \notin \text{LiveOut}(\text{call})$（调用点之后再无对 $y$ 或其别名的读取）。
2. **静态唯一性（Static Uniqueness）**：$\Omega_\ell(y) = \text{OwnedUnique}$ 且无活跃借用冻结 $y$（$\nexists \lambda \in \Lambda_\ell.\ \lambda.\text{place} \not\perp y$）。
3. **形状/类型兼容**：$f$ 的形参模式为 `ByMutRef`（或针对构造器重用，新旧变体字节大小与对齐兼容）。

**降级效果**：
- **若 $x$ 与 $y$ 同变量（`x = update(x)`）**：直接改写为 `update(&mut x)`，**0 分配、0 `.clone()`、0 `memcpy`**。
- **若 $x \neq y$ 且 $y$ 已死**：改写为 `let mut x = y; update(&mut x);`（所有权零开销移交 + 就地修改）。
- **若 $y \in \text{LiveOut}(\text{call})$（调用后仍活跃）**：
  - 若 `is_small_copy(T)`：直接拷贝 1–2 个缓存行到新局部 `let mut x = y; update(&mut x);`。
  - 若为 `HeapHandle`：自动升级为 `CowArc<T>`，在最后使用点前共享只读指针，写时调用 `CowArc::make_mut`（若运行时引用计数为 1，依然退化为 **O(1) 就地修改**）。
  - 若为 Zone A `State`：按双缓冲 ABI 在 Stage 6 执行稀疏 `out.next_state.clone_from(state)`，且**跳过被完全覆写的字段**。

#### 子步骤 4：共享大值写时复制与 `W-MEM-COW-QUADRATIC` 静态检测器

在 Zone B/C 中，当大值以 `CowArc<T>` 共享并在多处引用时，如果在循环体内反复对其进行 `CowArc::make_mut` 且循环外（或循环跨迭代）仍持有该句柄的另一份克隆，将退化为 $O(N^2)$ 深拷贝。

**精确检测算法（`detect_cow_quadratic`）**：
1. 对 MIR CFG 运行 Tarjan 强连通分量（SCC）分解并构建自然循环树 $\mathcal{L}$（包含 `loop`、`BoundedFold` 与尾递归/互递归函数 SCC）。
2. 收集所有位于循环深度 $\text{depth}(B) \ge 1$ 内的 `CowMakeMut { dst, src, .. }` 语句。
3. 对每个 `src` 执行**循环内别名计数与逃逸判定**：
   - 若 `src` 是循环不变量（定义于循环外）且满足以下任一条件：
     - (a) `src` 在循环出口后仍活跃（`src ∈ LiveOut(loop_exit)`）；
     - (b) 循环体内存在将 `src` 克隆并存入集合/闭包/日志的 `Dup(src)`（如 `history.push(state)` 后继续修改 `state`）；
     - (c) `src` 来自函数形参且调用方存在未证明唯一的实参（$\Omega(\text{src}) = \text{OwnedShared}$）。
   - 则每次迭代 `Arc::strong_count > 1` 均会触发完整深拷贝！
4. 立即发射编译期诊断 **`W-MEM-COW-QUADRATIC`**，附带精确的循环体 span、导致引用计数 $>1$ 的竞争持有者 span（如 `history.push(...)` 行），以及自动修复建议（如：移出循环外快照、改用局部可变累加器、或仅克隆变更字段）。

```rust
// 伪代码：W-MEM-COW-QUADRATIC 静态分析器
pub fn check_cow_quadratic(mir: &MirBody, loops: &LoopTree, liveness: &Liveness) -> Vec<Diagnostic> {
    let mut diags = Vec::new();
    for lp in loops.iter_all() {
        let mut retained_dups: HashSet<LocalId> = HashSet::new();
        for &bb in &lp.blocks {
            for stmt in &mir.blocks[bb].stmts {
                if let MirStmt::Dup(v) = stmt {
                    if dup_escapes_iteration(mir, lp, bb, *v) {
                        retained_dups.insert(*v);
                    }
                }
            }
        }
        for &bb in &lp.blocks {
            for stmt in &mir.blocks[bb].stmts {
                if let MirStmt::CowMakeMut { src, .. } = stmt {
                    let shared_at_header = mir.locals[*src].ownership_at(lp.header) == Ownership::OwnedShared;
                    let live_after_loop = lp.exits.iter().any(|e| liveness.live_in[*e].contains(src));
                    if shared_at_header || live_after_loop || retained_dups.contains(src) {
                        diags.push(Diagnostic::warn("W-MEM-COW-QUADRATIC", *src, lp.header));
                    }
                }
            }
        }
    }
    diags
}
```

#### 子步骤 5：自动 Split-Borrow 降级（结构体不相交字段 + 切片不相交元素）

当同一基础容器 `base` 在同一表达式或语句块内需要多个同时活跃的借用（至少一个为 `&mut`）时，MVS-2A 执行两级精确拆分：

**A. 结构体不相交字段拆分（Disjoint Struct-Field Split）**  
定义投影路径前缀不相交关系 $\pi_1 \perp \pi_2$：当且仅当 $\pi_1$ 与 $\pi_2$ 存在首个分歧点，且该分歧点为同一 `struct` 或 `tuple` 的不同字段索引 $f_1 \neq f_2$。
- 若所有冲突借用对均满足 $\pi_i \perp \pi_j$：
  - Rust 2024 对直接字段路径（`&mut s.a`, `&mut s.b`）原生支持拆分借用；
  - 若 `base` 经由解引用（如 `CowArc::make_mut` 或自定义包装器）或跨方法调用（`self.update_a(&self.b)`），编译器自动在作用域顶层插入**结构体解构绑定**：
    ```rust
    let State { accounts: _s1, fees: _s2, .. } = state;
    update_accounts(_s1, _s2); // &mut Accounts, &Fees — 100% NLL 安全
    ```

**B. 切片/定长数组不相交元素拆分（Disjoint Slice-Element Split）**  
典型场景：账本转账 `accounts[from].bal -= amt; accounts[to].bal += amt;` 或排序交换 `arr[i]` 与 `arr[j]`。在 `#![forbid(unsafe_code)]` Rust 中无法同时获取 `&mut slice[i]` 与 `&mut slice[j]`。

MVS-2A 向 **Pass A（区间/差分边界抽象解释器）** 查询索引关系 $R(i, j)$：
1. **情形 1：静态证明 $i < j$（或 $j < i$）**  
   自动降级为单次 `split_at_mut`，零运行时分支、零 `unsafe`：
   ```rust
   // Pass A 证明: 0 <= i < j < slice.len()
   let (_left, _right) = slice.split_at_mut(j);
   let _elem_i = &mut _left[i];
   let _elem_j = &mut _right[0]; // 索引重映射: j - j == 0
   ```
2. **情形 2：静态证明 $i \neq j$（如前置守卫 `when from != to`），但大小顺序未知**  
   自动合成极简分支 `split_at_mut` 模板（仅 1 次整数比较，LLVM 优化为 `cmov`）：
   ```rust
   let (_elem_i, _elem_j) = if i < j {
       let (_l, _r) = slice.split_at_mut(j);
       (&mut _l[i], &mut _r[0])
   } else {
       let (_l, _r) = slice.split_at_mut(i);
       (&mut _r[0], &mut _l[j])
   };
   ```
3. **情形 3：$k > 2$ 个不相交索引（$i_1 < i_2 < \dots < i_k$）**  
   生成级联 `split_at_mut` 流水线（每步偏移增量 $\Delta_m = i_m - i_{m-1}$）：
   ```rust
   let (_s0, _rem1) = slice.split_at_mut(i1);
   let (_s1, _rem2) = _rem1.split_at_mut(i2 - i1);
   // 访问 _s0[i0], _s1[0], _rem2[0] ...
   ```
4. **情形 4：无法证明 $i \neq j$（存在自转账别名 `from == to` 可能）**  
   自动降级为先判定 `if i == j { /* 单借用自更新路径 */ } else { /* split_at_mut 路径 */ }`，避免运行期 panic，同时保留 `@conservation` 守恒性证明（Wall 2 无需 `QF_ALIA` 即可在 Tier 1 $<0.5\text{ms}$ 验证）。

### 2.3 `rustc` NLL 借用检查 100% 保持变换（$\mathcal{T}_a$–$\mathcal{T}_e$）

为保证生成的 Rust 2024 代码永不撞上 `rustc` NLL 限制（无需开启不稳定 Polonius），代码生成前在 MIR 上强制执行 5 项保持语义的规范化变换：

| 变换编号 | 针对的 `rustc` NLL 陷阱 | 具体 MIR → Rust 2024 规范化规则 |
| :--- | :--- | :--- |
| **$\mathcal{T}_a$ Value-First ANF Hoisting** | 同时可变/不可变借用（如 `list.push(list.len())`） | 所有接收 `&mut self` 的调用，其全部实参必须按从左到右求值顺序提前提升为独立 SSA 临时量：`let _s1 = list.len(); list.push(_s1);`。 |
| **$\mathcal{T}_b$ Two-Phase `DecisionTree`** | `match` 守卫与绑定混合导致借用冲突 | Maranget 决策树非叶节点**严格只读借用**判别标签与守卫条件；仅在到达唯一确定 `Leaf` 后才执行原子移动/解构或 `&mut` 绑定。 |
| **$\mathcal{T}_c$ Scoped `make_mut` & Polonius-Guard `Entry`** | 条件分支早返回引用导致整个函数体借用锁死（NLL Problem Case #3） | (1) 每次 `CowArc::make_mut` 严格包裹在最小词法块 `{ let _m = CowArc::make_mut(&mut x); ... }` 内；<br>(2) `map.get(k)` 命中即返回、未命中则 `insert` 的经典 Polonius 陷阱，统一降级为 `match map.entry(k)` 或先查索引 `usize` 再二次索引（借助 Pass A 消除二次边界检查）。 |
| **$\mathcal{T}_d$ `FnMut(&mut E)` & `E_FN_ONCE_IN_LOOP`** | 高阶函数在循环中消费捕获环境 | 捕获外部可变状态的高阶闭包一律以显式环境结构体 `&mut Env` 传递（单态化后内联）；在循环内消费线性/一次捕获变量直接于 Stage 3 报错 `E_FN_ONCE_IN_LOOP`。 |
| **$\mathcal{T}_e$ SSA `_sN` Non-Shadowing & Explicit Re-Borrow** | 变量遮蔽延迟 `Drop` 顺序引发借用重叠 | 禁止 Rust 侧同名变量遮蔽；全部临时量采用单调递增唯一命名 `_s0, _s1, ...`；`&mut T` 多次传参前显式插入 `&mut *_sN` 重借用，并在借用最后使用点插入显式 `EndBorrow`（作用域结束或 `drop`）。 |

---

## 3. 全程序优化 Pass（超越局部启发式）

局部窥孔优化无法消除跨函数边界的溢出检查、缓存行抖动、管道中间分配与效应虚表开销。Gift Ω 在 Stage 4 MIR 上按精确依赖序执行四大跨过程全程序优化 Pass：**Pass A → Pass C → MVS-2A/Perceus → Pass B → Pass D**。

---

### 3.1 Pass A：跨过程区间与范围抽象解释（Interprocedural Interval & Range AI）

#### 3.1.1 抽象域定义

Pass A 在每个程序点维护**约化乘积抽象域（Reduced Product Domain）** $\mathcal{A} = \mathcal{I} \times \mathcal{D}_{\text{diff}} \times \mathcal{L}_{\text{len}}$：

1. **区间域 $\mathcal{I}$**：对每个整数局部 $v$，记录 $[l_v, u_v] \in (\mathbb{Z} \cup \{-\infty\}) \times (\mathbb{Z} \cup \{+\infty\})$，满足 $l_v \le u_v$（$\bot$ 表示不可达）。
2. **轻量差分边界域 $\mathcal{D}_{\text{diff}}$（QF\_IDL 子集）**：记录关键索引对的线性差分约束 $v_i - v_j \le c$（例如 `i - len <= -1` 即 $i < \text{len}$，或 `from - to <= -1`）。底层直接复用 `gift-verify` Tier 1 的增量 SPFA 引擎。
3. **集合长度与非零域 $\mathcal{L}_{\text{len}}$**：将 `BoundedVec<T, N>` / `BoundedMap<K, V, N>` / `&[T]` 的长度绑定为幽灵整数变量 $\text{len}(c) \in [0, N]$，并与索引变量建立差分边。

#### 3.1.2 跨过程 1-CFA 不动点算法

```rust
pub struct CallSiteSummary {
    pub arg_intervals: Vec<Interval>,
    pub arg_diffs: DiffGraph,
    pub ret_interval: Interval,
    pub post_facts: Vec<Fact>,
}

pub fn run_pass_a_interprocedural(program: &mut MirProgram) {
    // 1. 构建调用图并按 Tarjan SCC 分解
    let sccs = program.call_graph().tarjan_sccs();
    // 2. 阈值集合 T: 收集所有 @cap(N)、字面量边界与位宽极值，防止 Widening 过度发散
    let thresholds = collect_thresholds(program); // {0, 1, N-1, N, i32::MAX, ...}

    // 3. 自顶向下（Caller -> Callee）传播实参区间，自底向上回传返回值区间，最多迭代 K=4 轮
    let mut worklist: VecDeque<DefId> = sccs.topo_order().into_iter().collect();
    while let Some(fn_id) = worklist.pop_front() {
        let entry_state = join_all_callsites_1cfa(program, fn_id);
        let (out_summary, block_states) = analyze_fn_intraproc(
            &program.bodies[fn_id],
            entry_state,
            &thresholds,
            /* widen_after = */ 2,
            /* narrow_iters = */ 2,
        );
        if program.summaries[fn_id].update(out_summary) {
            for caller in program.call_graph().callers(fn_id) {
                worklist.push_back(caller);
            }
        }
        program.interval_facts.insert(fn_id, block_states);
    }
    // 4. 基于收敛后的不变式执行消除与缩窄改写
    apply_check_elision_and_narrowing(program);
}
```

- **分支条件精化（Condition Refinement）**：进入 `if x < y` 的 `then` 分支时，立即将 $x - y \le -1$ 与 $u_x \leftarrow \min(u_x, u_y - 1)$ 注入抽象状态；进入 `else` 分支时注入 $y - x \le 0$。同理处理 `when` 守卫与 `@cap(N)` 长度不变式。
- **带阈值的 Widening（$\nabla_T$）与 Narrowing（$\Delta$）**：循环头前 2 次迭代执行精确并集 $\sqcup$，第 3 次起跳至阈值集 $T$ 中最近上界（保证有限步终止），收敛后再执行 2 轮 Narrowing 恢复循环边界（如 `0 <= i < N`）。

#### 3.1.3 四大代码生成收益（带 Wall 2 证明闭合）

1. **溢出检查消除（Checked Arithmetic Elision）**：若抽象解释证明 $l_a + l_b \ge T::\text{MIN} \land u_a + u_b \le T::\text{MAX}$，则将 `a.checked_add(b)` 标记为 `elided: Some(ProofToken)`（在 Zone A 附带 `GFC1 v2` 线性不等式见证），Rust 2024 后端直接生成 `a.wrapping_add(b)`（无 panic 分支、无 `Option` 解包、LLVM 直接发射单条 `add` 指令并解锁自动向量化）。
2. **数组/切片边界检查消除（Bounds-Check Elision）**：当 $0 \le l_i \land u_i < \text{len}(s)$（或差分图包含 $i - \text{len}(s) \le -1$）：
   - 在 `BoundedFold` 循环中直接改写为迭代器切片遍历 `for item in &slice[0..len]`（LLVM 100% 消除边界检查，零 `unsafe`）。
   - 在随机访问中结合 `slice[..cap]` 切片切片化提示（`assert!(idx < slice.len())` 仅在入口外提，热循环内 0 检查），同时为 MVS-2A 的 `split_at_mut` 提供 $i < j$ 证明。
3. **除零检查消除（Div-Zero Elision）**：当 $0 \notin [l_d, u_d]$（例如 `l_d >= 1`），消除 `d == 0` 校验分支；若 `d` 为 2 的幂常数，直接强度削减为位移/掩码。
4. **整数位宽缩窄（Integer Width Narrowing）**：Gift Ω 表面语言默认使用 `Int`（64 位安全整数）或 `Decimal<S>`（`i128`）。对不逃逸出模块边界的局部计数器、数组索引与小型状态枚举字段，若全程值域满足 $[l_v, u_v] \subseteq [0, 65535]$，自动缩窄为 `u16`（或 `u32`），显著降低寄存器压力与缓存占用（注：对外公开 ABI 签名保持原位宽以维持接口稳定）。

---

### 3.2 Pass B：SoA vs AoS 与缓存行布局优化器

Pass B 解决高层结构体与定长集合在现代 CPU L1/L2 缓存与栈空间上的物理效率问题，特别面向 Zone A `core_m0` 亚微秒级状态机。

#### 3.2.1 量化缓存行代价模型（AoS vs SoA 自动决策）

对每个集合字段 $C = \text{Collection}\langle R, N \rangle$（元素记录 $R$ 包含字段 $f_1, \dots, f_m$），构建**字段共访图 $G_{\text{co}}(R) = (V, E, w)$**：
- 节点权重 $w_{\text{acc}}(f_k)$：静态估算循环/热路径中对字段 $f_k$ 的访问频次（循环嵌套深度 $d$ 赋予权重 $10^d$）。
- 边权重 $w_{\text{co}}(f_a, f_b)$：在同一遍历/查找步中同时访问 $f_a$ 与 $f_b$ 的频次。

定义单次扫描（或二分查找）触碰的 64B 缓存行期望代价：

$$\text{Cost}_{\text{AoS}}(C) = \sum_{p \in \text{Loops}(C)} w_p \cdot \left\lceil \frac{N_p \cdot \text{sizeof}(R)}{64} \right\rceil, \qquad \text{Cost}_{\text{SoA}}(C) = \sum_{p \in \text{Loops}(C)} w_p \cdot \sum_{f \in \text{Used}(p)} \left\lceil \frac{N_p \cdot \text{sizeof}(f)}{64} \right\rceil$$

**决策规则**：
- 若 $\text{Cost}_{\text{SoA}}(C) < 0.75 \cdot \text{Cost}_{\text{AoS}}(C)$ 且 `sizeof(R) >= 32`：自动采用 **SoA（Structure of Arrays）** 布局。
- 特别是 Zone A 核心容器 **`BoundedMap<K, V, const N: usize>`**，默认锁定为**零 `unsafe` SoA 布局**：
  ```rust
  #[repr(C)]
  #[repr(align(64))]
  pub struct BoundedMap<K: Ord, V, const N: usize> {
      keys: [Option<K>; N],          // 紧凑键数组：二分查找仅加载 keys 缓存行，命中数 ~2x 提升
      vals: [Option<V>; N],          // 值数组：仅在命中索引 idx 后单次触碰 vals[idx]
      len_plus_one: core::num::NonZeroU16, // 免费 niche 优化，支持 Option<BoundedMap> 零开销
  }
  ```
  使用 Rust 1.79+ `[const { None }; N]` 安全常量初始化（无 `Copy`/`Default` 约束、100% `#![forbid(unsafe_code)]`）。
- 对单结构体 `State`，按 $w_{\text{acc}}(f_k)$ 降序聚类热/冷字段并重排内部字段序（消除对齐空洞 padding），关键高频状态结构体标注 `#[repr(C)] #[repr(align(64))]`，避免跨缓存行撕裂（cache-line split）与多核伪共享（false sharing）。

#### 3.2.2 Zone A `core_m0` 双缓冲 `step` ABI（0 堆分配、0 `Reject` 拷贝）

为彻底消除“大 `State` 按值返回爆栈”与“校验失败时浪费 `memcpy`”的双重缺陷，Pass B 为每个 Zone A `core_m0` 状态机生成**双缓冲宿主堆 ABI**：

```rust
#[repr(C)]
#[repr(align(64))]
pub struct StepScratch<S, const MAX_OUTBOX: usize> {
    pub next_state: S,
    pub outbox: BoundedVec<OutboxMsg, MAX_OUTBOX>,
}

#[repr(C)]
pub enum StepDecision { // 严格 <= 64B，单缓存行寄存器/栈返回
    Commit { revoked: RevokedLease<StepCap>, outbox_len: u16 },
    Park   { revoked: RevokedLease<StepCap>, wait_key: WaitKey, outbox_len: u16 },
    Reject { revoked: RevokedLease<StepCap>, err: StepError },
}

// 规范化 Zone A 入口签名（#![no_std] #![forbid(unsafe_code)]）
pub fn step(
    state: &State,
    event: &Event,
    lease: OneShotLease<StepCap>,
    out: &mut StepScratch<State, MAX_OUTBOX>,
) -> StepDecision
```

**执行期 7 阶段零浪费语义**：
1. **Stage 1–5（鉴权、输入校验、策略、守卫）**：全程仅只读访问 `state: &State`。任意失败直接 `return StepDecision::Reject { revoked: lease.revoke(), err }`——**0 字节拷贝，天然原子回滚**。
2. **Stage 6（稀疏就地状态提交）**：仅当所有守卫通过后，执行编译器生成的字段级稀疏 `clone_from`：
   - 若字段 $f$ 在本次跃迁中被**完全覆写**，直接跳过 `clone_from`，就地写入 `out.next_state.f`；
   - 对 `Bounded*` 集合，自定义 `clone_from` 仅拷贝 `0..src.len` 活跃元素并清空 `src.len..old_len`，彻底避免 $O(N)$ 死槽位拷贝与栈临时变量。
3. **Stage 7（后置不变式与租约核销）**：在 `&out.next_state` 上校验（或由 Wall 2 静态消除）后置不变式并消耗 `lease`。
4. **宿主 `app_host` 零开销指针翻转**：`app_host` 在堆上持有 `curr: Box<State>` 与 `scratch: Box<StepScratch<State, MAX_OUTBOX>>`（通过 `Box::<MaybeUninit<State>>::new_uninit()` 字段级就地初始化，彻底杜绝 Debug 模式下 `Box::new(State::default())` 爆栈），`Commit` 后以 $O(1)$ `core::mem::swap` 交换指针。

#### 3.2.3 `-O0` 安全静态栈上界 DP（强制 $\le 16\text{ KiB}$）

为保证 `core_m0` 在 128 KiB musl 线程与 64 KiB Wasm 栈上永不栈溢出，Pass B（及 Wall 2 `stack_bound.rs` 独立复验器）在无环 Zone A 调用图与基本块 DAG 上运行保守静态栈上界动态规划：

$$\text{Frame}(f) = \text{ABI\_OVERHEAD}_{64} + \sum_{v \in \text{Locals}(f)} \text{align\_up}(\text{sizeof}(v), \text{alignof}(v)) + \max_{c \in \text{Calls}(f)} \text{ArgSpill}(c)$$

$$\text{MaxStack}(f) = \text{Frame}(f) + \max_{g \in \text{Callees}(f)} \text{MaxStack}(g)$$

- 因为 Zone A 为无环 `M0-ANF` DAG，该 DP 仅需 $O(|V| + |E|)$ 拓扑遍历即可给出精确且在 `-O0`（未开启 LLVM 栈槽复用）下依然成立的硬上界。
- **硬性门禁**：$\text{MaxStack}(\text{step}) > 12\text{ KiB}$ 触发警告 `W-MEM-STACK-HIGH`；$> 16\text{ KiB}$ 触发硬错误 **`E-MEM-STACK-OVERFLOW`**（同时 `sizeof(State) > 64 KiB` 警告 `W-MEM-002`，$> 256\text{ KiB}$ 错误 `E-MEM-STATE-TOO-LARGE`）。

---

### 3.3 Pass C：管道融合（`|>` → 单遍零分配 `BoundedFold`）

Gift Ω 鼓励声明式管道风格：
```gift
orders
  |> filter(|o| o.status == Open && o.qty > 0)
  |> map(|o| o.price * o.qty)
  |> take(64)
  |> fold(0, |acc, v| acc + v)
```
若按朴素值语义翻译，每步都会构造中间 `Vec` 或 `BoundedVec`，带来 $O(k \cdot N)$ 内存带宽浪费。Pass C 采用**代数流融合（Pull/Push 混合融合）**，在 MIR 阶段将整个 `|>` 链坍缩为**单遍零分配循环**。

#### 3.3.1 管道算子规范表示（Stream Algebra）

将所有标准库管道算子分类为三类：
- **Producer（源）**：`Slice(s)`、`Range(lo, hi)`、`BoundedMapIter(m)`、`Unfold(seed, step)`。
- **Transformer（中间算子，保持线性流）**：`Map(f)`、`Filter(p)`、`FilterMap(f)`、`Take(k)`、`Skip(k)`、`Enumerate`、`FlatMap(g)`、`Zip(s1, s2)`。
- **Consumer（终结归约）**：`Fold(init, step)`、`TryFold(init, step)`、`Any(p)`、`All(p)`、`Sum`、`Count`、`ToList(@cap(M))`、`ToMap(@cap(M))`。

#### 3.3.2 融合重写规则（单遍状态机合成）

给定管道 $P \triangleright T_1 \triangleright T_2 \triangleright \dots \triangleright T_m \triangleright C$，Pass C 自外向内将每个 $T_i$ 组合为消费者回调变换器 $\mathcal{F} \llbracket T_i \rrbracket (\text{step})$：

$$\begin{aligned}
\mathcal{F}\llbracket \text{Map}(f) \rrbracket(\text{step}) &= \lambda(\text{acc}, x).\ \text{step}(\text{acc}, f(x)) \\
\mathcal{F}\llbracket \text{Filter}(p) \rrbracket(\text{step}) &= \lambda(\text{acc}, x).\ \text{if } p(x) \text{ then } \text{step}(\text{acc}, x) \text{ else } \text{Continue}(\text{acc}) \\
\mathcal{F}\llbracket \text{Take}(k) \rrbracket(\text{step}) &= \lambda((\text{rem}, \text{acc}), x).\ \text{if } \text{rem} == 0 \text{ then } \text{Break}(\text{acc}) \text{ else } \text{step}'((\text{rem}-1, \text{acc}), x) \\
\mathcal{F}\llbracket \text{FlatMap}(g) \rrbracket(\text{step}) &= \lambda(\text{acc}, x).\ \text{BoundedFold}(g(x), \text{acc}, \text{step})
\end{aligned}$$

随后执行**$\beta$-归约内联**：将嵌套的 $\lambda$ 回调完全展开为扁平 MIR 基本块，并用 `core::ops::ControlFlow::{Continue, Break}` 统一承载 `Take`、`Any`/`All` 短路与 `on_err` 错误早退。

#### 3.3.3 融合结果示例（Rust 2024 零分配输出）

上述 5 步 `orders |> ...` 管道经 Pass C + Pass A + MVS-2A 降级后，生成如下零分配、零中间 `Vec`、零闭包的单遍 Rust 2024 循环：

```rust
let mut _s0_acc: i64 = 0;
let mut _s1_rem: usize = 64;
for _s2_o in orders.as_slice() {
    if _s1_rem == 0 {
        break;
    }
    if _s2_o.status == OrderStatus::Open && _s2_o.qty > 0 {
        // Pass A 若证明区间安全则降级为 wrapping_mul / wrapping_add
        let _s3_val = _s2_o.price.checked_mul(_s2_o.qty).ok_or(StepError::Overflow)?;
        _s0_acc = _s0_acc.checked_add(_s3_val).ok_or(StepError::Overflow)?;
        _s1_rem -= 1;
    }
}
```
在 Zone A 中，循环上界静态绑定至 `orders` 的 `@cap(N)`，同时为 `gift-vm` 提供精确的 `BoundedFold` 燃料上界 `WCF_upper`。

---

### 3.4 Pass D：静态单态化 + Koka 静态证据传递 + 全程序卫生清理

#### 3.4.1 静态单态化与 3 层安全代码体积去重

Gift Ω 禁止隐式运行时泛型字典与 `Box<dyn ...>` 虚表，所有泛型函数与数据结构在 Pass D 执行全程序静态单态化：
1. **终止性保证（P1.5 `E-TYP-POLY-RECURSION`）**：在 Stage 3 通过参数流图 $G_{\text{param}}$ 的 Tarjan SCC 权重检测（类型构造/常量增长 `+1`、置换 `0`、结构子项缩减 `-1`），任何正权环在编译期直接拒绝，保证单态化必终止。
2. **3 层零 `unsafe` 代码膨胀抑制**：
   - **层 1（`N`-擦除切片核）**：`BoundedVec<T, N>` / `BoundedMap<K, V, N>` 的二分查找、插入移位、序列化核心全部委托至 `gift-core-axioms::kernels` 中不带 `const N` 泛型的切片函数（`(&mut [Option<K>], &mut [Option<V>], &mut usize)`），不同容量 `N=16, 64, 256` 共享同一份机器码。
   - **层 2（0-泛型运行时缩放核）**：`Decimal<S>` 与 `ScaledI64<S>` 的 `I256` 乘除舍入核以 `scale: u8` 传参，零单态化重复。
   - **层 3（P3.5 幽灵参数擦除与 Wrapper/Inner 拆分）**：擦除仅用于类型级标记（如 `Unit`/`Tag`）的幽灵泛型参数；对超过 40 条 SSA 指令的泛型函数，自动拆分薄包装器与公共 `inner` 实现。

#### 3.4.2 Koka 静态证据传递（Zero `Box<dyn ...>` 代数效应编译）

Gift Ω 采用 Leijen Scoped Row Effects（`fn transfer(...) with [LedgerDb, Clock, ..e]`）。若用堆闭包 + `Box<dyn Effect>` 实现，将引入虚表间接跳转并阻断 LLVM 内联。Pass D 实现 **Koka 静态证据传递（Generalized Evidence Passing, Xie & Leijen ICFP 2020/2021）**：

1. **证据向量静态化**：对函数签名中的效应行 `with [E1, E2, ..e]`，由于单态化已将多态行尾 `..e` 实例化为具体的封闭有序效应列表 `[E1, E2, E3]`，编译器直接合成静态**证据参数列表**：
   ```rust
   // Gift Ω 源码:
   // fn debit(id: AccountId, amt: i64) with [LedgerDb, Clock] -> Result<(), Err>
   //
   // Pass D 静态证据降级（0 Box<dyn>, 0 vtable, 100% 静态派发）:
   pub fn debit<Ev0: LedgerDbEvidence, Ev1: ClockEvidence>(
       id: AccountId,
       amt: i64,
       _ev_0: &mut Ev0,
       _ev_1: &Ev1,
   ) -> Result<(), Err>
   ```
   更进一步，当调用图闭世界单态化确定每个调用点的具体 Handler 类型（如 `PgLedgerHandler`、`DstSimClock`）时，直接**具象化消除泛型参数**（`fn debit__PgLedger_DstClock(..., _ev_0: &mut PgLedgerHandler, _ev_1: &DstSimClock)`），使 LLVM 能够将效应操作完全内联为直接函数调用甚至单条指令。
2. **尾恢复（Tail-Resumptive）vs 挂起/持久化（Yielding / `PersistedCps`）双轨降级**：
   - **尾恢复效应**（99% 的读/写/日志/时钟/状态操作，Handler 尾部直接 `resume(val)`）：零 CPS 变换，直接降级为普通同步调用 `_ev.op(args)`，**0 分配、0 状态机开销**。
   - **非尾恢复 / 持久化挂起效应**（Zone B `Durable`、`Await`、Saga 补偿）：自动交由 `PersistedCps<S>` 降级为扁平 `loop { match __bb }` 状态机（`Option<T>` 槽位 + 仅在递归 SCC 处 `Box` + `GSP2` 无 span BLAKE3 schema hash），依然 **0 `async`/`BoxFuture` 堆分配**（无递归时全内联帧）。

#### 3.4.3 全程序死代码与警告卫生（Zero `#[allow(...)]`, `-D warnings` 100% Clean）

自动生成代码常见的坏味道是在文件头塞满 `#![allow(unused_variables, dead_code, unused_mut, clippy::all)]`。Gift Ω 将**零 `#[allow(...)]`** 设为硬性编译器不变量，通过四步全程序卫生 Pass 达成：

1. **根可达性剪枝（Whole-Program Reachability DCE）**：从显式入口根（`step`、`main`、公开 `pub` 导出、`@test`/`@dst` 入口）执行单态化调用图 BFS，彻底删除所有不可达函数、私有类型、枚举变体构造器与常量。
2. **精确 `mut` 推断**：扫描每个生成的 `LocalDecl` 是否有写/ `&mut` 使用；仅当存在实际可变使用时才发射 `let mut _sN`，否则严格发射不可变 `let _sN`。
3. **冗余绑定与括号消除**：折叠单次使用且无副作用的 trivial SSA 绑定；消除冗余 `return`、空块、死分支（由 Pass A 证明 $\bot$ 的不可达分支）与多余导入（`use` 列表按实际引用符号精确生成并排序）。
4. **CI 强制门禁**：生成的所有 Rust 2024 crate 均带 `#![forbid(unsafe_code)]` 且**禁止出现任何 `#[allow(...)]`**，并在 CI 中以 `rustc --edition 2024 -C opt-level=3 -D warnings` 零警告通过作为构建前置条件。

---

## 4. Stage 5 证明擦除与 Stage 6 双后端对齐

### 4.1 Wall 2（`GFC1 v2`）与零开销证明擦除

在 Stage 4 优化完成后、Stage 6 代码生成之前，Zone A 函数经由 **Stage 5（Verified MIR）**：
1. **5-Shape `M0-ANF` 规范化**：确保 Zone A MIR 仅由 5 种扁平三地址无环形状组成，消除隐式控制流与别名歧义。
2. **Wall 2 独立复验**：`gift-verifier`（$\le 2,200$ LOC 闭环 TCB，仅依赖 `syn` + `sha2`）独立重新提取验证条件（VC），利用 3 原语内核（RUP、`EqChain`+2-rule ADT、手写 65-LOC `I256` Farkas + 9 条 $O(1)$ `Bounded*` 集合公理模式）校验 `GFC1 v2` 证书，并复验 `stack_bound <= 16 KiB` 与 `OneShotLease` 线性消费。
3. **证明擦除（Proof Erasure）**：验证通过后，删除全部 `is_ghost == true` 的局部量、`GhostAssert` 语句与 `ProofToken` 元数据。被证明安全的算术与边界操作保留其 `elided` 标记，使后端直接发射无分支快路径。

### 4.2 双后端语义一致性（Rust 2024 vs `gift-vm`）

| 维度 | Path A：Optimal Rust 2024 后端 | Path B/C：Deterministic `gift-vm` 后端 |
| :--- | :--- | :--- |
| **定位** | 生产级 AOT 原生机器码（`-C opt-level=3`） | $\le 50\text{ms}$ 开发迭代、多租户热插拔插件（`GFPLG1`）、Path C DDC 差分预言机 |
| **安全属性** | `#![forbid(unsafe_code)]` + `#![no_std]` (`core_m0`) | `#![forbid(unsafe_code)]` + 线性字节码加载校验器 |
| **数值/集合核** | 直接调用 `gift-core-axioms::kernels` | 通过 `IntrinsicCall` 直接调用**同一份** `gift-core-axioms::kernels` |
| **所有权与复用** | MVS-2A `&T`/`&mut T`/Perceus 就地复用/`split_at_mut` | 扁平 `u32` 寄存器窗口 + `Move` 置 `ValueSlot::Moved` + `SafeBumpSlab` O(1) 复位 |
| **管道与循环** | Pass C 单遍 `for` / `BoundedFold` 循环 | 专用 `BoundedFold` 指令 + 静态 `WCF_upper` 块入口 `ChargeFuel` |
| **效应派发** | Pass D Koka 静态证据（零虚表全内联） | 静态表索引调用 / `YieldHostCall` 非阻塞能力跳板 |

因为双后端共享完全相同的 `VerifiedMir` 与 `gift-core-axioms::kernels`，Path C 差分测试（DDC）可在每次发布前对 `GFCBOR1` 状态输出与 `BLAKE3("GIFT:VM:TRACE:V1\0")` 宿主调用轨迹进行逐比特一致性校验，彻底封堵编译器优化引入语义漂移的风险。

---

## 5. 诚实性能包络分析：Gift Ω vs 手写 Unsafe Rust

工程规范必须直面硬件现实，不夸大、不遮掩。以下是 Gift Ω（`#![forbid(unsafe_code)]` + Rust 2024 + LLVM `-C opt-level=3`）与手写底层 `unsafe` Rust 的诚实边界对比。

### 5.1 达到 100% 性能等价的领域（~1–2 ns/step，0 分配）

在以下核心业务与系统基础设施领域，Gift Ω 经由 Pass A–D 与 MVS-2A/Perceus 生成的 Rust 2024 代码，经 LLVM 优化后与手写惯用 Rust 产生**基本一致的 x86\_64 / ARM64 机器码**：

| 应用场景 | Gift Ω 关键编译优化链路 | 实测级性能包络（预期目标） | 与手写 Rust 对比 |
| :--- | :--- | :--- | :--- |
| **确定性核心状态机 (`core_m0`)** | 双缓冲 `step(&State, &mut StepScratch)` + 稀疏 `clone_from` + `<=64B` `StepDecision` 寄存器返回 | **~1–2 ns/step**（简单跃迁），**0 heap alloc**，Reject 路径 **0B memcpy** | **100% 等价** |
| **高并发金融账本 / 清算引擎** | `Decimal<S>` (`i128` 标量) + SoA `BoundedMap` + Pass A 消除溢出/边界检查 + `split_at_mut` 转账 | **~15–40 ns/tx**（含 SoA 二分查找），**0 alloc** | **100% 等价** |
| **API / 协议网关与路由** | 只读 `&str`/`&[u8]` 零拷贝借用 + Maranget 决策树跳转表 + Koka 静态证据零虚表 | 与手写 `match` + `&[u8]` 切片解析完全一致 | **100% 等价** |
| **二进制编解码器 (`GFCBOR1` / Wire)** | 区间分析消除索引检查 + `BoundedStr`/`BoundedVec` 栈/预分配缓冲 | 达内存带宽上限，**0 中间分配** | **100% 等价** |
| **风控规则引擎 / 流式 ETL** | Pass C `|>` 管道融合为单遍无分配循环 + 整数位宽缩窄 | 紧致内联循环，LLVM 自动向量化生效，**0 中间 `Vec`** | **100% 等价** |

**根本原因**：现代 LLVM 后端并不因为代码包含 `unsafe` 就运行得更快；`unsafe` 在上述场景中原本的唯一价值是跳过冗余边界/溢出检查与绕过借用检查器。当 Pass A 以数学证明安全消除检查、MVS-2A + Perceus 自动合成 `&mut`/就地复用/`split_at_mut`、Pass B 对齐缓存行、Pass D 消除虚表后，安全 Rust 2024 与手写 Rust 在 LLVM IR 层已无实质差异。

### 5.2 手写 Zone C `unsafe` Rust 仍具明确优势的领域

在以下 4 类极端底层系统场景中，手写 `unsafe` Rust 依然保有不可替代的性能或表达优势，Gift Ω **不试图在 Zone A/B 中强行替代它们**：

| 底层能力 | 手写 `unsafe` Rust 优势来源 | Gift Ω 诚实开销/限制 | Gift Ω 3-Zone 架构解法 |
| :--- | :--- | :--- | :--- |
| **自定义无锁原子数据结构** | 精细控制 `Ordering::Relaxed/Acquire/Release/AcqRel`、Hazard Pointers、Epoch 回收、ABA 标签指针 | 值语义与安全借用模型无法表达并发细粒度无锁内存序与裸指针 CAS | 下沉至 **Zone C (`host_rust`)**（如 LMAX Disruptor SPSC 环形队列作为 L4 驱动），通过能力接口暴露给 Zone A/B |
| **内联汇编 (`core::arch::asm!`)** | 恒定时间密码学汇编（抗侧信道攻击）、硬件特定指令（AES-NI、SHA-NI、CRC32C、RDTSC） | `#![forbid(unsafe_code)]` 禁止内联汇编 | 由 `gift-core-axioms` / Zone C 审计核封装为确定性加密/哈希原语 |
| **手工显式 SIMD 内联函数** | 手工排布 `_mm512_*` / `vld1q_*` 寄存器、非对齐掩码加载、跨通道 shuffle（超出 LLVM 自动向量化能力） | 依赖 LLVM 自动向量化或 Zone B/C 可移植 `std.simd`（对非规则数据流可能落后 1.5x–3x） | 热计算核以 Zone C FFI 封装，输入输出经 $\mathcal{T}_{\text{Boundary}}$ 值语义隔离 |
| **自定义分配器与侵入式数据结构** | 自定义 Slab/Arena、`IntrusiveList`、`Pin` 自引用零拷贝图结构、裸指针偏移压缩 | 安全 Rust 禁止自引用裸指针；复杂图结构需退化为索引 Arena（`Vec<Node>` + `u32` 句柄） | 业务图结构使用安全索引 Arena（零 `unsafe` 且缓存友好）；极端内核分配器保留在 Zone C |

### 5.3 3-Zone 边界的工程闭环

Gift Ω 不追求用单一安全子集“消灭所有 `unsafe`”，而是通过 **3-Zone 选择性控制** 将性能与安全解耦到各自的最优点：
- **Zone A（`core_m0`）**：100% `#![no_std]` + `#![forbid(unsafe_code)]` + Wall 2 形式化验证 + 100% 等价于手写 Rust 的状态机/账本/规则引擎性能。
- **Zone B（`app`）**：自动 MVS-2A + `CowArc` + `PersistedCps` 持久化工作流，消除 95% 业务胶水代码的生命周期心智负担。
- **Zone C（`host_rust` / FFI）**：专门承接上述 4 类必须使用 `unsafe` 的极端底层内核，并通过 `gift_host_firewall`（`catch_unwind` + `Untrusted<T>` 污点入口 + 确定性重放边界）与 Zone A/B 严格物理隔离，确保底层性能极限**永不污染核心正确性与 TCB**。

---

## 6. 编译器工程落地检查清单（Implementability Verification）

为确保本规范可直接转化为 `gift-memir`、`gift-opt` 与 `gift-codegen-rust` 的生产代码，以下模块与数据结构构成最小完备实现契约：

1. **`gift-opt/src/pass_a_interval.rs`**：实现 `IntervalFact` + `DiffGraph`（复用 `gift-verify` SPFA）+ 1-CFA 工作表不动点 + `Widen/Narrow` + `elided: Option<ProofToken>` 标注。
2. **`gift-opt/src/pass_c_fusion.rs`**：实现 `PipeOp` 代数融合重写器，支持 `ControlFlow` 短路与 `on_err` 透传，输出零中间 `Vec` 的 `BoundedFold` / `for` MIR。
3. **`gift-memir/src/mvs2a.rs`**：实现五元组状态 $\Delta_\ell$、过程间 `ParamSummary`、Place-Sensitive Liveness、Perceus 死变量就地复用、`W-MEM-COW-QUADRATIC` 环内别名检测、以及基于 Pass A 的 `SplitBorrowFields` / `SplitBorrowSlice`。
4. **`gift-memir/src/nll_normalize.rs`**：严格实现 $\mathcal{T}_a$–$\mathcal{T}_e$ 五项规范化变换，并通过 `TypedGen` 模糊测试器对随机生成的程序运行 `rustc --edition 2024 --emit=metadata -D warnings` 作为 100% NLL 借用检查预言机。
5. **`gift-opt/src/pass_b_layout.rs`**：实现字段共访图 $G_{\text{co}}$、SoA/AoS 缓存行代价模型、Zone A `step(&State, &mut StepScratch)` 稀疏 `clone_from` 合成与 `<= 16 KiB` 静态栈上界 DP。
6. **`gift-opt/src/pass_d_mono_ev.rs`**：实现全程序单态化、3 层代码去重、Koka 静态证据参数具象化以及零 `#[allow(...)]` 卫生清理器。
7. **`gift-codegen-rust/` & `gift-vm-compile/`**：严格消费经 Stage 5 擦除幽灵后的 `VerifiedMir`，并通过 Path C DDC 差分预言机验证 Rust 2024 与 `gift-vm` 逐比特语义等价。
