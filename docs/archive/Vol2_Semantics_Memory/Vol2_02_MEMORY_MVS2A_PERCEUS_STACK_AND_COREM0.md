# Vol2-02: 内存模型、MVS-2A、Perceus、静态栈上界与 `core_m0` 规范

- **Document ID**: `GIFT-STD-V1.0-VOL2-02`
- **Status**: Normative Specification (Pure Design)
- **Normative Cross-References**: `Gift03`, `Gift12`, `Gift15`, `Gift34`, `Gift36`
- **Compiler & Runtime Scope**: `gift-memir` (`Pass 4.1–4.6`, `verify.rs`), `gift-check` (`type_layout.rs`), `gift-core-axioms`, `core_m0`, `gift-vm` (`SafeBumpSlab`), `gift-verifier` (Wall 2)

---

## 1. 三区内存架构（Zone A / B / C）与六层所有权映射（L0–L5）

Gift 的内存安全、确定性与零拷贝性能建立在两条正交架构原则之上：**按风险分层的三区选择性控制（3-Zone Selective Control）**与**零泄露的六层细节所有权映射（6-Layer Ownership Map）**。语言表层（L0）彻底移除 `'a`、`mut`、`take`、`out`、`var` 等低层内存修饰符，所有借用生命周期、别名不相交性、`CowArc` 提升、Perceus 复用与静态栈上界均由编译器在 L1 自动推导并在 L3/L5 独立闭环校验。

### 1.1 三区选择性控制架构（$Z_A <: Z_B <: Z_C$）

三区构成严格的偏序子类型层次 $Z_A <: Z_B <: Z_C$（权限递增、验证与分配约束递减），贯彻“不该控制的不要必须控制”原则：

| 维度 | Zone A（必须强控 / `core_m0`） | Zone B（按需可控 / `data_m1`, `dist_m2`） | Zone C（绝不强控 / `frontier_m3`） |
| :--- | :--- | :--- | :--- |
| **触发条件** | 5 个不可约触发器（见下） | 显式选择加入（`must?`/`forbid?`、`@saga`、`@deterministic`、MPST、`ScaledI64`） | 默认自由计算（算法、数据变换、`E0` 读、`Observe`、UI 布局、`f64`/SIMD/GPU 张量） |
| **分配策略** | 严格零堆分配（`#![no_std] -F unsafe_code`） | 自动 MVS-2A + 按需 `CowArc` + 堆集合 | 原生 `-O3` Rust 堆/栈/SIMD/GPU 内存 |
| **集合降级** | `BoundedMap`/`BoundedSet`/`BoundedVec`/`BoundedStr`（强制 `@cap(N)`） | `BTreeMap`/`BTreeSet`/`Vec`/`String` | `BTreeMap`/`Vec`/`String`（`HashMap` opt-in） |
| **数值与栈约束** | 禁用 `Float64`；静态栈上界 $\le 16,384\text{ B}$ | 确定性算术可选；常规宿主栈 | 完整 IEEE-754 `f64`/SIMD；无静态栈上限 |
| **验证与持久化开销** | Tier 1–3 SMT / Wall 2 强制证明；`E2` 持久 Outbox | Tier 4 运行时守卫 / Bolero / DST | 0 ms SMT；0 Outbox 写入 |

**Zone A 的 5 个不可约触发器（Irreducible Triggers）**：
1. **`E2` 不可逆外部副作用**：必须经由持久化 Outbox 与幂等键协议提交。
2. **`R5` 权限边界**：线性不可伪造能力令牌（`linear` no-mint `Cap`）。
3. **Tier-0 `@redline` 不变量**：不可降级为 `?` 运行时检查的硬性红线约束。
4. **`Untrusted<T> -> State` 外部/AI 入口**：必须经过显式 `verify()` 污点屏障。
5. **跨 Epoch Schema 割接**：服从 Axiom A2 的有界排空与状态迁移协议。

**五条跨区接缝规则（Seam Rules S1–S5）**：
- **S1（符号隔离与快速边界）**：Zone A 调用 Zone C 纯计算时，在 `Guard_A` 证明上下文中将其返回值抽象为无约束符号变量；依据 `S1-A2`，允许在快速 Zone C 调用期间暂存（vault）`Cap`，前提是 `Ok`/`Err` 双路径均消费或补偿，但严禁跨 `> 50 ms` 延迟或 `std.oracle` 持有 `Db.Tx`。
- **S2（粘性污点门控）**：Zone C 返回至 Zone A 的数据携带粘性 `Untrusted<T>` 类型包装，必须经 `verify()` 校验后方可写入 `State`；依据 `S1-D2`，`verify()` 后的内联见证 `W` 不得超过 `4 KiB`（超出者改存 `CasStore` 并传递 `CasRef`）。
- **S3（零能力隔离）**：Zone C 代码绝不持有任何 `Cap` 权威令牌，只能构造并提交不可变 `Proposal` 交由 Zone A 仲裁。
- **S4（零拷贝只读视图）**：Zone A 向 Zone C（如 `std.ui`）暴露状态时，通过二等不可变借用 `view[T]`（降级为 `&T`）传递，零克隆、零写穿透。
- **S5（单调棘轮）**：数据一旦进入更高控制区或被标记为受控不变量，不得未经显式审计屏障回退至低控制区。

### 1.2 六层细节所有权映射（6-Layer Ownership Map: L0–L5）

| 层级 | 名称与组件 | 用户书写 | 内存与所有权职责 |
| :--- | :--- | :--- | :--- |
| **L0** | Pure Gift Surface（8 正交 LL(1) 构造：`use`/`type`/`design`/`fn`/`effect`/`handle`/`rule`/`decide`） | `YES` / `OPT-IN` | 仅声明值语义逻辑与可选注解（`@cap(N)`、`@in_place`、`@no_alloc`、`@repr(C)`），零显式生命周期与可变性标注 |
| **L1** | Compiler Automatic Inference（`gift-check`, `gift-memir` Pass 4.1–4.6） | `NEVER` | 双向类型推导、MVS-2A NLL 借用与不相交性、`QF_LIA` `split_at_mut`、Last-Use Move + `CowArc`、Perceus-Lite、静态栈上界 DP |
| **L2** | Stdlib & Profiles（`std.mem`, `std.ffi`, `std.ui`, `std.db`, `std.simd`） | `OPT-IN` | 提供显式有环 `Arena<T>`/`Key<T>`、分离式 FFI 租约（`SyncPinLease`/`AsyncDmaLease<T>`）、`ScaledI64` 与便携 SIMD 类型 |
| **L3** | Generated Rust（`core_m0`, `data_m1`, `dist_m2`, `frontier_m3`） | `NEVER` | 生成 `#![no_std] -F unsafe_code` 的 7 阶段 `core_m0`、零成本 `&T`/`&mut T`、双缓冲 `StepScratch`、sidecar `SpanTable` |
| **L4** | Swappable Host Drivers（`app_host`, `DstHttp`, `MemWal`, LMAX SPSC Ring） | `OPT-IN` (`handle`) | 宿主堆双缓冲 `Box<MaybeUninit<State>>` 管理、异步 DMA 完成表（CQE）、无锁 SPSC 环与可切换生产/DST 驱动 |
| **L5** | Wall 2 Verifier & Sovereignty（`gift-verifier`, `flex_cert`, ~1,580 LOC TCB） | `NEVER` | 独立复核 `core_m0` 规范 ABI、静态 16 KB 栈上界（~85 LOC）、`@in_place` 撤销日志双射公理与 GFC1 证明证书 |

> **核心不变量（Zero `rustc` Borrow-Checker Leakage）**：`L1-MemIR` 必须相对于 Rust 借用检查器保持**构造即正确（Correct-by-Construction）**。所有 5 类潜在借用陷阱均由 `gift-memir/src/verify.rs` 在 P7 代码生成前拦截并以 Gift 原生诊断报告（精确指向 Gift 绑定与行号），绝不向用户泄露针对合成符号（`CowArc`、`__cps_state_*`）的 `rustc` 错误（`E0382`/`E0499`/`E0502`/`E0505`/`E0507`/`E0509`/`E0515`/`E0597`）。

---

## 2. MVS-2A 编译器推导 NLL 借用模型（`Gift03`, `Gift15`）

Gift 在 L0 呈现纯可变值语义（Mutable Value Semantics, MVS），并在 L1 (`gift-memir` Pass 4.1–4.3) 通过 **MVS-2A（Two-Phase Alias-Aware MVS）** 将值语义程序静态降级为满足标准 `rustc` 非词法生命周期（NLL）的零开销借用代码。

### 2.1 权限代数（Permission Algebra）与抽象状态

定义静态访问权限全序格 $(\mathcal{P}, \le)$：

$$\mathcal{P} = \{ \mathsf{None} < \mathsf{Shr} < \mathsf{Mut} < \mathsf{Own} \}$$

| 当前权限 $\Omega(p)$ | `Read` | `Write` | `Move` / `Drop` | `BorrowShr` ($\rho$) | `BorrowMut` ($\rho$) |
| :--- | :---: | :---: | :---: | :--- | :--- |
| **`Own`** | 允许 | 允许 | 允许（$\to \mathsf{None}$） | 允许（祖先冻结至 $\mathsf{Shr}$） | 允许（冲突前缀冻结至 $\mathsf{None}$） |
| **`Mut`** | 允许 | 允许 | 禁止 | 允许（$p$ 临时降至 $\mathsf{Shr}$） | 允许（显式重借用 `&mut *p`） |
| **`Shr`** | 允许 | 禁止 | 禁止 | 允许（自由复制共享借用） | 禁止 |
| **`None`** | 禁止 | 禁止 | 禁止 | 禁止 | 禁止 |

Pass 4.1 依据最小必要权限格自动推导形参传递模式：
$$\mathsf{CopyVal} \prec \mathsf{Borrow} \;(\&T) \prec \mathsf{MutBorrow} \;(\&\text{mut } T) \prec \mathsf{Own} \;(T)$$

在控制流图（CFG）的每个程序点 $\ell$，MVS-2A 维护抽象状态五元组：
$$\Delta_\ell = (\Gamma, \Omega_\ell, \Lambda_\ell, \mathcal{A}_\ell, \mathcal{D}_\ell)$$
- $\Gamma : \mathsf{Var} \rightharpoonup \mathsf{Ty}$：静态类型环境。
- $\Omega_\ell : \mathsf{Path} \to \mathcal{P}$：路径权限映射（位置路径 $p ::= x \mid p.f \mid p[i] \mid *p$）。
- $\Lambda_\ell \subseteq \mathsf{Loan} = \{ \langle \kappa, p, \rho \rangle \mid \kappa \in \{\mathsf{Shr}, \mathsf{Mut}\} \}$：当前活跃借用集合，记录借用种类、源路径与区域 $\rho$。
- $\mathcal{A}_\ell$：路径前缀与投影不相交树（`PlaceTree`），追踪父子路径冻结关系与 `CowArc` 共享状态。
- $\mathcal{D}_\ell$：确定性 LIFO 析构栈与显式 `MemOp::EndBorrow(\rho)` 队列。

**权限分裂与回收代数律（Split / Reclaim Transition Rules）**：

```text
[Split-Shr]   Ω(p) ≥ Shr   ⇒   Ω' = freeze_ancestors(Ω, p, Shr),  Λ' = Λ ∪ {⟨Shr, p, ρ⟩}
[Split-Mut]   Ω(p) ≥ Mut   ⇒   Ω' = freeze_conflicts(Ω, p, None), Λ' = Λ ∪ {⟨Mut, p, ρ⟩}
[Last-Move]   Ω(x) = Own ∧ x ∉ LiveOut(ℓ) ∧ ¬has_loan(Λ, x)
                           ⇒   Ω' = Ω[x ↦ None]   (零拷贝直接移交，跳过 CowArc)
[End-Borrow]  ⟨κ, p, ρ⟩ ∈ Λ ∧ ρ ∉ LiveOut(ℓ)
                           ⇒   Λ' = Λ \ {⟨κ, p, ρ⟩},  Ω' = restore_permission(Ω, Λ', p)
```

### 2.2 别名不相交性（Aliasing Disjointness）与四大不变量（I1–I4）

定义两位置路径 $p_1, p_2$ 的静态不相交判定 $p_1 \perp p_2$：
- **不同根绑定**：$\mathrm{root}(p_1) \neq \mathrm{root}(p_2) \implies p_1 \perp p_2$。
- **结构体字段投影**：$p.f_1 \perp p.f_2 \iff f_1 \neq f_2$（无条件静态成立，允许同时派生多个字段的 `&mut`）。
- **数组/切片索引投影**：$p[e_1] \perp p[e_2]$ 由 L1 调用 `R6`-有界 `QF_LIA` 求解器证明 $\Gamma_\ell \models e_1 \neq e_2 \land 0 \le e_1, e_2 < \mathrm{len}(p)$。证明成功时降级为零开销 `split_at_mut`；若超出 `R6` 燃料或不可证：
  - 常规代码（Zone B/C）降级为运行时安全检查 `get_disjoint_mut`；
  - `@no_alloc` 或 `@deterministic` 模式下直接在 L1 报编译错误（严禁静默动态退化）。

MVS-2A 在全程序点强制维持四条核心不变量：
- **I1（Aliasing XOR Mutability）**：$\forall \langle \kappa_1, p_1, \rho_1 \rangle, \langle \kappa_2, p_2, \rho_2 \rangle \in \Lambda_\ell$，若 $\neg(p_1 \perp p_2)$，则必有 $\kappa_1 = \kappa_2 = \mathsf{Shr}$。
- **I2（Ancestor/Descendant Freeze）**：若子路径 $p.f$ 持有活跃借用 $\langle \kappa, p.f, \rho \rangle$，则其所有祖先路径 $p$ 禁止被移动或写入（$\kappa = \mathsf{Shr}$ 时 $p$ 降至 $\mathsf{Shr}$；$\kappa = \mathsf{Mut}$ 时 $p$ 冻结为 $\mathsf{None}$）。
- **I3（1-Shot Linear Lease & `!CPS` Pin Discipline）**：线性能力令牌（`OneShotLease<StepCap>`）在每条路径上精确消费一次；任何活跃借用（`&T`/`&mut T`）或 `SyncPinLease` 严禁跨越 CPS yield 挂起点或逃逸至存储闭包。
- **I4（Deterministic LIFO Drop & Explicit `EndBorrow`）**：作用域变量严格按声明逆序析构；`verify.rs` 强制冲突借用区间 `[def, last_use]` 严格不相交（违者报 `E_BORROW_OVERLAP`），并在含 `Drop` 句柄的末次使用后插入 `MemOp::EndBorrow` $\to$ `core::mem::drop(_sN)`，打破 dropck 作用域尾延长。

### 2.3 五项 NLL 规范化降级（$\mathcal{T}_a$–$\mathcal{T}_e$）与零开销擦除定理（`Gift03`, `Gift15`）

为保证降级后的 L3 Rust 代码始终被**标准 `rustc` NLL（无需 Polonius）**接受，L1-MemIR（Pass 4.2）强制执行五项语义保持变换：

1. **$\mathcal{T}_a$（Value-First ANF Hoisting，消除 `E0502`/`E0499`）**：绝不依赖 Rust 的 autoref 两阶段借用糖。在任何函数调用或 `CowArc::make_mut` 之前，先将所有非 `MutBorrow` 参数及嵌套可变子表达式求值至独立 ANF 临时量（`_s_arg`）；同位置串行变更（如 `list.push(list.pop())`）先执行参数变更再取接收者 `&mut`。同根同时 `&mut` + `&` 在 Zone A/B 触发克隆（循环内报 `W-MEM-001`），在 `@in_place`/`@no_alloc` 报 `E_ALIASING_MUT_BORROW`。
2. **$\mathcal{T}_b$（Two-Phase `DecisionTree` 与原子叶提交，消除 `E0382`/`E0505`/`E0507`/`E0509`）**：所有非叶决策节点（`SwitchTag`/`SwitchInt`/`DerefBox`/`Guard`）严格仅以共享 `&T` 运行（守卫失败回溯时被匹配值完好无损）。所有权提取仅发生在守卫通过后的 `Leaf` 节点：对无 `@` 重叠的 `!Drop` `Own` 值发射单次原子解构（`Box<T>` 经 `let _s_u = *_s_box;` 一次性拆箱）；存在 `@whole` + `Own` 字段重叠时拷贝 `CopyVal` / 克隆非 `Copy` 字段（`@in_place`/`@no_alloc` 报 `E_PARTIAL_MOVE_CONFLICT`）。用户 Gift `type` 结构体永不生成自定义 `Drop` 实现，彻底消除 `E0509`。
3. **$\mathcal{T}_c$（局部借用界定与 Polonius-Free NLL Case #3 守卫，消除 `E0499`/`E0505`/`E0515`）**：
   - 返回的 `&'a T`/`&'a mut T` 只能派生自借用形参 `'a`，严禁派生自局部变量或按值 `Own`/`CowArc` 形参（`E_BORROW_ESCAPES_LOCAL`）。
   - 构造包含 `x` 与由 `m = CowArc::make_mut(&mut x)` 计算所得值的元组/结构体时，将 `m` 封闭于独立词法块内先产出 `_s_val`，结束借用后再移动 `x`。
   - 严禁生成“条件早退返回 `&'a mut` 后紧跟兄弟分支再次可变借用同一形参”的 NLL Case #3 模式；查找-或-插入统一降级为 `Entry` API（不可降级者由 `verify.rs` 报 `E_CONDITIONAL_BORROW_RETURN`）。
4. **$\mathcal{T}_d$（`CirClosureEnv` `&mut E` 约定，消除 `E0382`/`E0495`/`E0502`）**：单态高阶函数对 `FnMut` 接收 `env: &mut E`，`FnCopy` 接收 `&E`，仅 `FnOnce` 按值接收 `E`；嵌套适配器通过 `{ x: &mut *env.x }` 构造重借用环境。禁止将捕获 `MutBorrow` 的环境外提跨越访问同一 `Place` 的循环/语句（`E_CLOSURE_CAPTURE_ALIAS`）；禁止在循环内调用外部 `FnOnce`（`E_FN_ONCE_IN_LOOP`）以及 `FnMut` 返回指向 `&mut` 捕获的借用（`E_FN_MUT_ESCAPES_CAPTURE_BORROW`）。捕获 `MutBorrow` 的可重入 `handle` 子句仅在被证明为尾恢复（tail-resumptive）时合法。
5. **$\mathcal{T}_e$（SSA 零遮蔽与显式重借用，消除 `E0382`/`E0597`）**：全局发射唯一 SSA 名称（`_s0`, `_s1`, ...），永不遮蔽；对非末次使用的 `&mut T` 实参强制发射显式重借用 `&mut *_sN`（防止 `&mut T` 被按值移入泛型 `U`）；所有 `match`/`if let` 被匹配表达式先绑定至 ANF 局部量，消除临时量作用域延长。

**定理 2.1（Zero-Cost Static Check Erasure & Standard `rustc` NLL Acceptance, `Gift03`, `Gift15`）**：
设程序 $P$ 通过 `gift-memir`（Pass 4.1–4.3 + `verify.rs`）满足不变量 I1–I4，且经 $\mathcal{T}_a$–$\mathcal{T}_e$ 降级为 $R = \llbracket P \rrbracket_{\text{L3}}$。则：
1. **零开销静态擦除**：权限映射 $\Omega_\ell$、活跃借用集 $\Lambda_\ell$ 与抽象 `EndBorrow` 标记在代码生成后完全擦除，运行时占 0 字节、0 条检查指令。
2. **标准 `rustc` NLL 完备接受**：$R$ 必然通过稳定版 `rustc` NLL 检查（无需 Polonius），且 `core_m0` 保持 `#![no_std] -F unsafe_code`。
3. **锁步语义等价**：$P$ 在 MVS 纯值语义下的每一步归约与 $R$ 在 Rust 借用内存模型下的执行保持锁步双模拟等价，且严格无别名未定义行为（Zero Aliasing UB）。

### 2.4 无色单态化 `@no_alloc`、`@in_place` 与循环提升 CoW / `W-MEM-001`

- **无色单态化 `@no_alloc`（Colorless Monomorphized Check）**：`@no_alloc` **不给泛型或标准库签名染色**。L1 将所有堆分配（`Box::new`、集合扩容、`CowArc::make_mut` 克隆路径、Perceus malloc 回退）建模为隐藏 IR 操作 `HeapAlloc`，对 `@no_alloc` 根函数的**单态化调用图传递闭包**做静态可达性分析；预分配缓冲读写与 `push_within_capacity` 合法放行。仅跨类型擦除边界（`dyn Trait` / 函数指针）要求显式 `@no_alloc` 约束。
- **`@in_place` 硬保证**：禁用 `CowArc` 回退；强制 L1 通过末次使用移动或 `split_at_mut` 证明唯一所有权（`Own`/`MutBorrow`），失败则在 L1 以精确活跃度归因（liveness blame）报错。
- **循环提升 CoW（Loop-Hoisted CoW）与 `W-MEM-001` 循环悬崖诊断**：
  - **循环前别名（Pre-loop Aliasing）**：若绑定 $x$ 入循环前可能共享（`rc > 1`），但循环体内不再创建新外部别名，L1 将 `CowArc::make_mut(&mut x)` **外提至循环预头块（preheader）**，使循环体以唯一 `&mut T` 零引用计数检查运行：
    ```rust
    // L1 Loop-Hoisted CoW (preheader): 仅执行一次唯一性解耦
    let _s_buf_mut: &mut Vec<Item> = CowArc::make_mut(&mut _s_buf);
    for _s_i in 0.._s_n {
        _s_buf_mut.push(_s_items[_s_i]); // 零 rc 检查，零克隆
    }
    ```
  - **循环内重别名（In-loop Re-aliasing，$O(N^2)$ 性能悬崖）**：若循环体每轮迭代都将正在修改的 `CowArc` 转存至快照或逃逸容器（如 `snapshots.push(CowArc::clone(&buf))`）导致反复触发深拷贝，L1 发射诊断 **`W-MEM-001`**：在 Zone A/B 为警告，在 Zone C、`@in_place` 或 `@deterministic` 中为**硬错误**；诊断精确定位别名产生行并提示三种修复方式：`view[T]`、`@in_place` 或显式 `.clone()`。

---

## 3. Perceus 精确引用计数与 `rc == 1` 就地复用（`Gift03`）

当 MVS-2A 检测到不可避免的非词法多路径共享时，Zone B/C 降级至基于 **Perceus 精确引用计数**的 `CowArc<T>`，并在 Pass 4.4 启用 **Perceus-Lite `rc == 1` 就地复用（FBIP: Functional But In-Place）**。

### 3.1 静态 `dup`/`drop` 插入与线性资源守恒（Pass 4.3）

Perceus 在 L1-MemIR 中以线性类型推导插入 `dup`（原子递增 `rc`）与 `drop`（原子递减并在 `rc == 0` 时级联释放）：

```text
[Perceus-Unused]  x ∉ FV(e)                     ⇒  drop(x); e
[Perceus-Share]   x ∈ FV(e₁) ∩ FV(e₂)           ⇒  dup(x); let y = e₁ in e₂
[Perceus-Last]    x ∈ FV(e₁) ∧ x ∉ FV(e₂)       ⇒  let y = e₁ in e₂         (零 dup 直接消费)
[Perceus-Tail]    tail_call f(a₁..aₙ), d dead   ⇒  drop(d); tail_call f(a₁..aₙ)
```

1. **未共享零税**：单所有权绑定绝不进入 `CowArc`，无引用计数字段与原子操作开销。
2. **分支入口即时释放（Prompt Drop）**：某 `match` / `if` 分支不再使用的变量立即在分支首指令 `drop`，消除跨控制流滞留垃圾。
3. **尾调用常量空间**：所有死绑定在尾调用跳转前释放，保证尾递归算法具备常量堆驻留空间。

### 3.2 Reuse Token 配对与 `rc == 1` 就地复用（Pass 4.4）

Pass 4.4 实施收敛作用域的 **Perceus-Lite** 复用配对：
- **严格支配与精确布局条件**：仅在同一基本块或严格支配路径（dominator path）内，对满足 `size(T_old) == size(T_new) && align(T_old) == align(T_new)` 的解构与构造节点配对；绝不将跨复杂控制流的投机复用作为渐近复杂度保证。
- **两原语操作语义**：
  - `tok := drop_reuse(x)`：
    - 若 `rc(x) == 1`：对不再使用的子字段执行 `drop`，**保留底层堆块不归还分配器**，返回 `ReuseToken::Valid(ptr)`；
    - 若 `rc(x) > 1`：原子递减 `rc(x)`，返回 `ReuseToken::Null`。
  - `y := alloc_reuse(tok, Ctor(v_1, ..., v_n))`：
    - 若 `tok == ReuseToken::Valid(ptr)`：原地覆写 `ptr` 并置 `rc = 1`（**0 次分配器调用、0 字节新分配**）；
    - 若 `tok == ReuseToken::Null`：回退至常规堆分配（标记隐藏 IR 操作 `HeapAlloc`）。
- **典型树节点更新降级模式（FBIP）**：
  ```text
  match node {
      Node(l, k, r) => {
          let tok = drop_reuse(node);                  // rc == 1 ⇒ 原地剥离并保槽
          let k2  = transform(k);                      // l, r 零 dup 直接转移
          alloc_reuse(tok, Node(l, k2, r))             // 零分配就地写回
      }
  }
  ```
- **`@no_alloc` 边界交互**：在 `@no_alloc` 闭包中，`alloc_reuse` 的 `Null` 回退路径携带 `HeapAlloc` 标记，除非 L1 静态证明唯一所有权（直接走 `@in_place` 无 `CowArc` 路径），否则编译期拒绝。

### 3.3 与纯函数式分配的观测等价性定理（`Gift03`）

设 $\langle H, e \rangle \Downarrow_{\text{Pure}} \langle H', v \rangle$ 为纯不可变堆大步语义（每次构造均分配新鲜地址，永不原地修改），$\langle \Sigma, e \rangle \Downarrow_{\text{Perceus}} \langle \Sigma', v' \rangle$ 为带 `dup`/`drop`/`drop_reuse`/`alloc_reuse` 的 Perceus 堆语义。令 $\sim_{\text{val}}$ 表示展开指针地址后的值图结构同构关系。

**定理 3.1（Observational Equivalence to Pure Functional Allocation, `Gift03`）**：
对任意良类型、无不安全 FFI 指针地址观测的 Gift 表达式 $e$：
1. **独占复用不变式**：每当 `drop_reuse(x)` 返回 `ReuseToken::Valid(ptr)` 时，堆 $\Sigma$ 中指向 `ptr` 的活跃可达路径计数严格等于 $1$（$\mathrm{reachable\_count}(\Sigma, \mathrm{ptr}) = \mathrm{rc}(\Sigma, \mathrm{ptr}) = 1$），故后续 `alloc_reuse` 原地覆写对任何其他活跃绑定不可观测。
2. **双模拟观测等价**：$\langle H, e \rangle \Downarrow_{\text{Pure}} \langle H', v \rangle \iff \langle \Sigma, e \rangle \Downarrow_{\text{Perceus}} \langle \Sigma', v' \rangle$ 且 $v \sim_{\text{val}} v'$。
3. **内存安全闭环**：执行全程满足零悬垂指针（Zero UAF）、零重复释放（Zero Double-Free）以及无环对象图零内存泄漏（有环图由 §5.1 显式 `Arena<T>` 管理）。

---

## 4. 零分配 `core_m0`、16 KB 无环栈上界与 $O(1)$ 池化 Arena（`Gift36`）

Zone A 的状态机核心编译为独立 crate `core_m0`，强制 `#![no_std]` 与 `#![forbid(unsafe_code)]`，彻底剥离全局 `alloc`，确保确定性执行、可证明栈上界与零异常中止。

### 4.1 双缓冲宿主机堆 `step()` ABI（`Gift36`）

为根除“按值传大 `State` 导致栈溢出”与“`Reject` 路径冗余 `memcpy`”问题，`core_m0` 锁定规范**双缓冲宿主机堆 `step()` ABI**：

```rust
pub struct StepScratch<S, const MAX_OUTBOX: usize> {
    pub next_state: S,
    pub outbox:     BoundedVec<OutboxEntry, MAX_OUTBOX>,
}

pub enum StepDecision {
    Commit { revoked: RevokedLease<StepCap>, outbox_len: usize },
    Park   { revoked: RevokedLease<StepCap>, wait_key: WaitKey, outbox_len: usize },
    Reject { revoked: RevokedLease<StepCap>, err: StepError },
} // sizeof(StepDecision) <= 64 B

pub fn step(
    state: &State,
    event: &Event,
    lease: OneShotLease<StepCap>,
    out:   &mut StepScratch<State, MAX_OUTBOX>,
) -> StepDecision
```

**7 阶段 Sans-IO 流水线内存访问矩阵**：

| 阶段 | 职责 | 状态访问权限 | `Reject` 拷贝开销 | 原子回滚保证 |
| :--- | :--- | :---: | :---: | :--- |
| **Stage 1–5** | 权限校验、输入验证、策略判定、前置守卫 | 只读 `&State` | **0 B** | `state` 不可变，零脏写 |
| **Stage 6** | 稀疏 `out.next_state.clone_from(state)` + 就地变更 | 写 `&mut out.next_state` | 仅未覆写活跃项 | 原 `state` 完好无损 |
| **Stage 7** | 后置不变量校验（`old(state)`=`state`, `new(state)`=`out.next_state`）+ 吊销 `lease` | 只读 `&out.next_state` | 丢弃 `out` | `app_host` 拒绝 `swap` |

- **宿主机堆双缓冲初始化与交换（`app_host` / L4）**：
  - `app_host` 在堆上持有 `curr: Box<State>` 与 `next: Box<State>`，使用 `Box::<MaybeUninit<State>>::new_uninit()` 逐字段就地初始化，彻底杜绝 Debug 模式下 `Box::new(State::default())` 先在栈上构造临时值导致的栈溢出。
  - 仅在 `Commit`/`Park` 时执行 `core::mem::swap(&mut curr, &mut next)`（$O(1)$，~1 ns）。
- **状态体积与传参护栏**：`sizeof(State) > 64 KiB` 报 `W-MEM-002`；`sizeof(State) > 256 KiB` 报硬错误 `E-MEM-STATE-TOO-LARGE`（除非 `@allow_large_state`）。`core_m0` 内部辅助函数强制 `LARGE_VAL_THRESHOLD = 128 B`（超过 128 B 自动按 `&T`/`&mut T` 降级传递）。

### 4.2 无环 `M0-ANF` 调用图与 16 KB 静态栈上界证明

为确保 `core_m0` 在 **128 KiB 线程栈**（Alpine/musl 默认线程栈、Wasm 线性栈、嵌入式 RTOS 任务栈）上绝对不发生栈溢出（保留 112 KiB 供 L4 宿主框架、TLS 与信号帧使用），`gift-memir`（Pass 4.6）与 Wall 2 `gift-verifier`（~85 LOC 独立复核器）执行保守静态栈上界证明：

1. **无环 `M0-ANF` DAG**：Zone A 严禁直接/间接递归、严禁 `dyn Trait` 与函数指针间接调用，调用图 $G_{\text{call}} = (V, E)$ 严格无环。
2. **保守 `SizeAlign` 递归模型**（固定 `PTR = 8`）：
   - 结构体（按最坏 `repr(C)` 布局）：$\mathrm{off}_{i+1} = \mathrm{align}(\mathrm{off}_i, a_i) + s_i$，$\mathrm{size}(S) = \mathrm{align}(\mathrm{off}_k, \max_i a_i)$。
   - 枚举（忽略 Niche 优化）：$\mathrm{size}(E) = \mathrm{align}(\mathrm{disc\_size}(E) + \max_j \mathrm{size}(V_j), \max(\mathrm{disc\_align}, \max_j a_j))$。
   - 数组与 `Bounded*`：按容量 $N$ 与元素保守上界线性展开。
3. **Debug 安全（`-O0` 无槽位复用）单帧上界公式**：
   $$\mathrm{frame\_upper}(f) = \mathrm{align}_{16}\!\left(96 + \mathrm{params}(f) + \mathrm{ret}(f) + \left\lceil 1.25 \cdot \sum_{v \in \mathrm{Locals}(f)} \mathrm{size}(v) \right\rceil + 32 \cdot \mathrm{max\_call\_arity}(f)\right)$$
4. **$O(|V| + |E|)$ 拓扑 DP**：按 $G_{\text{call}}$ 逆拓扑序计算：
   $$\mathrm{stack\_upper}(f) = \mathrm{frame\_upper}(f) + \max_{(f, g) \in E} \mathrm{stack\_upper}(g)$$
   所有 `gift-core-axioms` 底层原语（`Bounded*::try_insert`、`clone_from`、`Ord::cmp`）均携带闭合参数化栈成本公式，并在 CI 中通过 `rustc -Z emit-stack-sizes` 实测校验。
5. **硬预算与诊断**：
   - `MAX_STEP_STACK_BYTES = 16_384`（16 KiB）：超限触发硬错误 **`E-MEM-STACK-OVERFLOW`**，输出最重调用链与 Top-3 局部变量；
   - `WARN_STEP_STACK_BYTES = 12_288`（12 KiB）：触发警告 **`W-MEM-STACK-HIGH`**；
   - `LARGE_LOCAL_THRESHOLD = 128 B`：超出 128 B 的局部临时缓冲须标注 `@scratch` 移至堆背书 `StepScratch`。

### 4.3 SoA `BoundedMap` / `BoundedSet` / `BoundedVec` / `BoundedStr` 零 `alloc` 集合

`gift-core-axioms` 在 `#![no_std] -F unsafe_code` 下实现四类定容集合，统一使用 Rust 1.79+ `[const { None }; N]` 初始化（无 `Copy`/`Default` 要求）：

| 集合类型 | 内部存储布局 | 查找与变更复杂度 | Niche 字段 |
| :--- | :--- | :--- | :--- |
| `BoundedMap<K: Ord, V, const N: usize>` | **SoA**：`keys: [Option<K>; N]`, `vals: [Option<V>; N]` | 稠密 `0..len` 按 `Ord` 升序；二分查找仅扫 `keys`（L1 局部性提升 2x–3x）；插删用 `rotate_right(1)`/`rotate_left(1)`（$O(1)$ 栈临时量） | `len_plus_one: NonZeroU16` ($N \le 65,534$) |
| `BoundedSet<T: Ord, const N: usize>` | `items: [Option<T>; N]` | 与 `BTreeSet` 语义完全一致的 `Ord` 升序迭代 | `len_plus_one: NonZeroU16` |
| `BoundedVec<T, const N: usize>` | `items: [Option<T>; N]` | 稠密 `0..len` 连续存储 | `len_plus_one: NonZeroU16` |
| `BoundedStr<const N: usize>` | 稠密 UTF-8 `bytes: [u8; N]` | 构造/追加期强制 UTF-8 合法性 | `len_plus_one: NonZeroU16` |

- **可失败变更与稀疏 `clone_from`**：`try_insert`/`try_push` 返回 `Result<_, CapacityError>`（零 `panic!`/`unwrap()`，经 `on_err` 降级为 `StepDecision::Reject(StepError::CapacityExceeded)` 除非 SMT 消解）。定制 `Clone::clone_from(&mut self, src: &Self)` 仅就地拷贝 `0..src.len` 活跃项并将 `src.len..old_len` 置 `None`，避免栈临时量与 $O(N)$ 死槽拷贝。
- **Zone A `@cap(N)` 强制规则与容量分级**：Zone A `State`/`Event`/`Outbox` 集合省略 `@cap(N)` 报 `E-ZON-UNBOUNDED-CAP`；容量护栏：$N \le 16$（微状态）、$16 < N \le 256$（最佳甜点：5–8 次探测 ~15–30 ns，平均移位 $\le 450\text{ ns}$）、$256 < N \le 1024$（报 `W-MEM-CAP-LARGE` 除非 `@allow_large_cap`）、$N > 1024$（迁移至 Zone B `BTreeMap` / `effect Db` 或分区聚合）。
- **区域感知布局图 $G_{\text{layout}}$（`gift-check/src/type_layout.rs`）**：Zone B/C 中 `List`/`Map`/`Set` 打断递归类型环；Zone A 中它们内联为定容数组并在 $G_{\text{layout}}$ 添加**内联包含边**，成环直接报 `E-RECURSIVE-TYPE-REQUIRES-ALLOC`（杜绝 `rustc E0072` 泄露）。
- **跨区接缝多态（P3.5 `PolyZone`）**：Zone B/C 进 `core_m0` 使用 `TryFrom<BTreeMap>`，出 `core_m0` 使用 `From<&BoundedMap>`；跨区复用纯函数按封闭特征 `GiftMapView`/`GiftSetView` 特化。

### 4.4 $O(1)$ 复位池化 Bump Arena（`SafeBumpSlab`, `Gift36`）

`gift-vm`（开发期 `<50 ms` 快速运行、多租户 `std.plugin` 热重载、Path C DDC 差分神谕）采用 100% 安全（`#![forbid(unsafe_code)]`）的池化 bump arena `SafeBumpSlab`：

```rust
pub struct SafeBumpSlab {
    bytes:   Vec<u8>,        // 字符串与原始字节 bump 区
    slots:   Vec<ValueSlot>, // 扁平 u32 寄存器窗口与容器槽位
    headers: Vec<ObjHeader>, // 对象元数据头表
    quota:   usize,          // 每实例硬内存配额
}
```

- **分配前配额校验**：超限立即返回确定性 `Trap::OutOfMemory`（无 OOM abort）。
- **$O(1)$ `ArenaMark` 瞬时回滚**：记录 `(b_off, s_off, h_off)` 三元组，在 `Return`/`Reject` 时通过 `.truncate()` 瞬时回收。
- **$O(1)$ `.clear()` 整块复位与池化**：单步结束 `.clear()` 重置长度（保留已提交内存，耗时 **~3 ns**）并归还 `crossbeam_queue::ArrayQueue` 实例池；多租户切换时按策略执行可选零化（zeroize）。

---

## 5. 分页 `Arena<T>`/`Key<T>`、FFI 租约、HFT `@in_place` 与 C ABI 布局规则

### 5.1 分页 `Arena<T>` / `Key<T>`（零 ABA 槽位邮戳，`Gift12`）

Gift 明确**废除隐式 SCC `SlotMap`（原 Pass 4.5）**：无环递归 `type` 降级为标准 `Box<T>`（完整结构化 `match`、零间接层税）；有环图结构显式使用 `std.mem.Arena<T>` + `Key<T>`：

```rust
pub struct Slot<T> {
    pub gen: NonZeroU32, // 释放时单调递增，彻底消除 ABA 句柄复用
    pub ver: u32,        // 每次原地修改递增，驱动 Pass-5 UI 细粒度早期截断
    pub val: Option<T>,
}

pub struct Chunk<T, const P: usize = 64> {
    pub slots: [Slot<T>; P],
}

pub struct Key<T> {
    chunk_idx: u16,
    slot_idx:  u8,          // 0..64
    gen:       NonZeroU32,  // 为 Option<Key<T>> 提供 0B niche
    _marker:   PhantomData<fn() -> T>,
}
```

1. **64 槽位分页 CoW**：底层存储为 `chunks: Vec<CowArc<Chunk<T, 64>>>`。存在共享快照时单槽写最多复制 **1 个 64-slot Chunk**（$O(1)$ 均摊）；唯一拥有时直接原地写入，零克隆。
2. **零 ABA 槽位邮戳与 Pass-5 UI 截断**：`Pass-5` UI 因果图将 `PosRead` 边精确绑定至 `(arena_id, key, slot.ver)`，实现 $O(1)$ Salsa 早期截断；通过 `S4 view[Arena<T>]`（`&Arena<T>`）零拷贝传入 `std.ui`。
3. **悬垂键安全分级**：全函数 `arena.get(k) -> Option<view[T]>`、`get_mut`、`disjoint_mut` 在 **Zone A 与 UI `Proposal` 中强制使用**；`arena[k]`（内存安全代数 panic）仅限 Mode 1 (`fn`)，在 Zone A / `@no_panic` 中禁止（除非 L1 证明存活）。

### 5.2 分离式 FFI 租约：`SyncPinLease` vs `AsyncDmaLease<T>`

在 `std.ffi` / `UnsafeCap` 边界，Gift 强制分离同步钉住与异步硬件/内核 DMA 租约，杜绝异步取消引发的 DMA Use-After-Free：

| 特性维度 | `SyncPinLease`（同步 FFI） | `AsyncDmaLease<T>` / `PinnedBuffer<T>`（异步 I/O / `io_uring` / GPU DMA） |
| :--- | :--- | :--- |
| **所有权模型** | 仿射 RAII 借用（正常退出与 `?` 早退均由 `Drop` 同步解钉） | 独占所有权转移（`take` 堆钉住缓冲交由 L4 托管） |
| **L1 静态冻结** | 活跃期间冻结 Move、Perceus 复用与 `CowArc::make_mut` | 移交后原绑定立即置 `None`，调用方不可再访问 |
| **CPS / `timeout` / `race`** | **严禁**跨越任何 CPS yield、`timeout(D)` 或 `race`（L1 硬错误） | 原生支持跨 CPS yield、`timeout(D)` 与 `race` |
| **取消与释放语义** | 同步栈退出确定性 `unpin`，无在途悬垂可能 | 遭遇 `timeout(D)` 或 `?` 取消时，`Drop` 向 L4 投递非阻塞取消并将缓冲移交 **L4 在途完成表**，仅在硬件/内核 CQE 返回后释放内存 |

### 5.3 HFT `< 1 µs` `@in_place(max_diffs = K)` 撤销日志模式（`Gift34`）

标准双缓冲 `clone_from` 在 16–64 KiB 活跃 `State` 下每次 `Commit` 拷贝 256–1024 条缓存行（~0.8–8 µs，且使 L1d 工作集翻倍）。面向亚微秒（`< 1 µs` p99、单核 `2M–5M ops/sec`）撮合与风控，Zone A 提供选择加入的 **`@in_place(max_diffs = K)` 撤销日志模式**：

```rust
pub struct InPlaceScratch<U, const MAX_DIFFS: usize, const MAX_OUTBOX: usize> {
    pub journal: BoundedVec<U, MAX_DIFFS>,        // sizeof(U) <= 256 B
    pub outbox:  BoundedVec<OutboxEntry, MAX_OUTBOX>,
}

// 编译器合成的封闭结构逆枚举示例（100% #![no_std] -F unsafe_code）
pub enum UndoEntry {
    SetScalar { field_id: u16, old_bits: u128 },
    MapInsertAt  { map_id: u16, idx: u16 },                   // 逆操作：remove_at(idx)
    MapRemoveAt  { map_id: u16, idx: u16, k: Key, v: Val },   // 逆操作：insert_at(idx, k, v)
    MapReplaceAt { map_id: u16, idx: u16, old_v: Val },       // 逆操作：vals[idx] = Some(old_v)
}

pub fn step_in_place(
    state: &mut State,
    event: &Event,
    lease: OneShotLease<StepCap>,
    out:   &mut InPlaceScratch<State::UndoEntry, MAX_DIFFS, MAX_OUTBOX>,
) -> StepDecision
```

- **结构逆日志与订单簿零移位**：集合插删以 1 条结构逆日志替代 $O(N)$ 移位记录；配合 `FixedSlab<T, N>` 与 tick-indexed array 实现 $O(1)$ 零移位订单簿档位。
- **亚微秒延迟**：`Commit` 仅置 `out.journal.len = 0`（**~0.3 ns，0 B 拷贝**）；`Reject` 逆序回放 `journal`（$O(k)$，~10–50 ns）；总耗时 **~15–45 ns**（16 KiB）/ **~25–80 ns**（64 KiB），提速 50x–200x。
- **验证与 Wall 2 校验**：首次 `&mut state` 写前将后置不变量引用的 `old(...)` 标量提升为 SSA 局部量（`@old_capture`）；Wall 2 校验 `record-before-mutate` 配对、`rollback-on-reject` 支配关系与 `gift-core-axioms` 双射逆公理（$\mathrm{undo}(\mathrm{op}(S)) \equiv S$）。

### 5.4 C ABI、结构体布局与 Niche 优化规则

1. **布局与表示属性**：
   - **默认布局**：纯 Gift `record`/`enum` 允许 L3 Rust 自由重排字段并折叠判别式；但 Pass 4.6 与 Wall 2 静态栈上界证明统一采用 `repr(C)` 最坏顺序与无 niche 上界，保证跨平台、跨 `rustc` 版本保守成立。
   - **`@repr(C)`**：锁定 C ABI 字段序、自然对齐与尾部填充（用于 `std.ffi`、`GFVM1` 16B `Instr` 及硬件协议）。跨 `@repr(C)` 边界**禁止依赖未声明的 Niche 折叠**。
   - **`@repr(transparent)`**：限定单非零大小字段（及任意 ZST 幽灵标记），保持与底层类型完全相同的寄存器传递 ABI（如 `ScaledI64<S>`、`OneShotLease<C>`）。
   - **`@repr(u8 | u16 | u32 | u64)`**：锁定显式枚举判别式宽度；跨核无锁游标（如 L4 SPSC 环）强制 `#[repr(align(128))]` 消除 128B 伪共享。
2. **Niche 优化规则**：
   - **`Bounded*` 零字节 `Option` Niche**：所有 `Bounded*` 集合以 `len_plus_one: NonZeroU16` 存储长度（$N \le 65,534$），令 `0` 成为合法 Niche，实现 $\mathrm{size}(\text{Option}\langle \text{Bounded*} \rangle) = \mathrm{size}(\text{Bounded*})$。
   - **其他内置 Niche 源**：`Key<T>` 中的 `gen: NonZeroU32`、`NonZeroU64`、`bool`（`2..=255`）、非空引用 `&T`/`&mut T` 与 `Box<T>`。

---

## 6. 规范性诊断码与关键阈值速查表

| 诊断码 / 常量 | 级别 / 数值 | 触发条件与规范约束 |
| :--- | :--- | :--- |
| `W-MEM-001` | Warn (Zone A/B) / Error (Zone C, `@in_place`, `@deterministic`) | 循环内重别名触发 $O(N^2)$ `CowArc` 拷贝悬崖 |
| `W-MEM-002` / `E-MEM-STATE-TOO-LARGE` | `> 64 KiB` / `> 256 KiB` | `core_m0` `State` 体积超阈值（除非 `@allow_large_state`） |
| `W-MEM-STACK-HIGH` / `E-MEM-STACK-OVERFLOW` | `> 12_288 B` / `> 16_384 B` | 无环 `M0-ANF` 静态栈上界超限（保障 128 KiB musl 栈安全） |
| `E-ZON-UNBOUNDED-CAP` / `W-MEM-CAP-LARGE` | Error / `N > 256` | Zone A 集合缺失 `@cap(N)` 或容量超过最佳甜点区 |
| `E-RECURSIVE-TYPE-REQUIRES-ALLOC` | Error | Zone A 布局图 $G_{\text{layout}}$ 存在内联递归类型环 |
| `E_ALIASING_MUT_BORROW` / `E_PARTIAL_MOVE_CONFLICT` | Error (`@in_place`/`@no_alloc`) | 禁止克隆回退上下文中的并发别名或 `@whole` 部分移动冲突 |
| `E_BORROW_ESCAPES_LOCAL` / `E_CONDITIONAL_BORROW_RETURN` | Error (L1 `verify.rs`) | 借用逃逸局部帧或触发需 Polonius 的 NLL Case #3 模式 |
| `E_FN_ONCE_IN_LOOP` / `E_CLOSURE_CAPTURE_ALIAS` / `E_BORROW_OVERLAP` | Error (L1 `verify.rs`) | 循环消费 `FnOnce`、闭包捕获冲突或借用活跃区间重叠 |

### 6.2 端到端内存安全与 Wall 2 独立复核义务（Normative Verification Obligations）

在 L5（Wall 2 `gift-verifier`，总 TCB $\le 1,580\text{ LOC}$）与 L1（`gift-memir/src/verify.rs`）交界处，编译器与独立验证器强制履行以下可审计复核义务：

| 复核项 | 执行层 | 规范校验内容与失败语义 |
| :--- | :---: | :--- |
| **MVS-2A NLL 构造正确性** | L1 (`verify.rs`) | 校验 I1–I4、$\mathcal{T}_a$–$\mathcal{T}_e$ 规范形、借用区间不相交与 Polonius-Free Case #3 守卫；失败即阻断 P7，确保 `0%` `rustc` 借用错误泄露 |
| **`core_m0` 零分配与双缓冲 ABI** | L5 (`gift-verifier`) | 校验 `#![no_std] -F unsafe_code`、无 `alloc`/`extern crate alloc` 依赖、入口签名严格匹配 `(&State, &Event, OneShotLease<StepCap>, &mut StepScratch) -> StepDecision` |
| **16 KiB 无环静态栈上界** | L1 (Pass 4.6) + L5 (~85 LOC) | 独立重建 `M0-ANF` 调用 DAG、校验零递归/零间接调用、以保守 `repr(C)` + 非 niche `SizeAlign` 复算拓扑 DP 并断言 $\mathrm{stack\_upper}(\text{step}) \le 16,384\text{ B}$ |
| **`@in_place` 撤销日志双射性** | L5 (`gift-verifier`) | 校验每条 `&mut state` 写入前均受 `record-before-mutate` 支配、`Reject` 路径受 `rollback-on-reject` 支配、`@old_capture` 先于首次写执行，且集合逆操作满足 `gift-core-axioms` 双射公理 |
| **`Bounded*` 与 `GFCBOR1` 边界** | L1 + L5 (`gift-core-axioms`) | 校验 Zone A 集合均带 `@cap(N)` ($N \le 65,534$)、零 `panic!`/`unwrap()`、零 `Float64`，且 `GFCBOR1` 入口解码在 `core_m0` 保持 `MAX_ALLOC_BYTES = 0` |
| **FFI 租约与 CPS 隔离** | L1 (`verify.rs`) | 校验 `SyncPinLease` 活跃区间内无 CPS yield/`timeout`/`race` 与移动/CoW；校验 `AsyncDmaLease<T>` 取消路径必然将所有权移交 L4 在途完成表 |

> **规范闭环声明**：本卷所有内存规则（Zone A/B/C 分层、MVS-2A NLL 擦除、Perceus-Lite `rc == 1` 复用、`core_m0` 16 KiB 静态栈上界、分页 `Arena<T>`/`Key<T>`、分离式 FFI 租约、HFT `@in_place` 撤销日志及 C ABI/Niche 规则）均为纯语言与架构设计规范，不依赖任何特定宿主机运行时或未经验证的编译器启发式优化。
