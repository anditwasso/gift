# Gift 生命周期哲学、运行速度一等 Pareto 前沿与三区可弹射 Rust 2024 工程宪法（`LIFETIME_SPEED_PARETO_AND_EJECTABLE_RUST`）

- **文档标识**：`GIFT-ARCH-LIFETIME-SPEED-EJECT-2026` · **Version `v1.0.0`**
- **信息架构定位**：正交四层信息架构中的**工程实现蓝图（`docs/architecture/`）** —— 统一规范 Gift 编译器在三个深水区工程维度的第一性原理与实现契约：(1) 表层零 `'a` 生命周期哲学与底层全自动消除 5 大 Rust 借用陷阱；(2) 将原生运行速度纳入与内存安全、确定性、可弹射性并列的一等 Pareto 前沿（含 Lean 4 机检定理与量化代价模型）；(3) 三区无环可弹射 Rust 2024 工程组织宪法与零供应商锁定标准。
- **遵循标准**：ISO/IEC/IEEE 42010:2022、RFC 2119 / RFC 8174（`MUST`、`MUST NOT`、`SHALL`、`SHOULD`、`MAY`）
- **SSOT 权威交叉索引**：
  - **Rust 代码质量可判定性与算法边界**：[`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](./RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md)
  - **终态 Rust-0 代码生成标准与 9 遍管线**：[`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](./RUST0_MASTERPIECE_CODEGEN_STANDARD.md)
  - **全语言 50 维机械完备性全景矩阵**：[`COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md`](./COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md)
  - **运行速度一等 Pareto Lean 4 形式化定理**：[`Gift65_Rust0SpeedPareto.lean`](../../proofs/lean4/Gift/Integration/Gift65_Rust0SpeedPareto.lean)
  - **单一装配根与零漂移投影规范**：[`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](./SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md)
  - **编译器复杂度、架构标准与 Wall 2 宪法**：[`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](./COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) · [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) · [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](../spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)
  - **核心实现承载源码**：[`p1_rust0_lifetime_elision.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/rust0/rust0_lifetime_elision.rs) · [`p1_runtime_speed_model.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/opt/runtime_speed_model.rs) · [`p1_rust0_simd_autovec.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/rust0/rust0_simd_autovec.rs) · [`p1_inline_l1i_budget.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/opt/inline_l1i_budget.rs) · [`p1_abi_register_opt.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/opt/abi_register_opt.rs) · [`p1_rust0_arena_lowering.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/rust0/rust0_arena_lowering.rs) · [`p1_rust0_workspace_emitter.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/rust0/rust0_workspace_emitter.rs) · [`p1_cross_crate_lto_plan.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/workspace/cross_crate_lto_plan.rs)

## 1. 生命周期哲学：表层零 `'a` 感染与底层全自动消除 5 大借用陷阱

### 1.1 为何 Gift 表层采用 MVS-2A 与 `ArenaIdx<T>`（零显式 `'a` 感染）

在传统 Rust 系统编程中，显式生命周期参数（`'a`、`for<'a>`、`T: 'a`）同时承担了两项相互耦合的职责：在局部控制流内验证借用不悬垂（内存安全），以及在类型签名与结构体定义中暴露物理内存归属拓扑（存储布局耦合）。当显式生命周期渗入领域建模层时，会引发四类系统性工程代价：

1. **签名传染与抽象泄漏**：一旦某个内部数据结构持有 `&'a T` 字段，所有包裹它的外层领域结构体、函数签名与泛型 Trait 均须层层向上传播 `'a` 参数，使业务领域模型与底层内存驻留形态强耦合。
2. **持久化续延（`PersistedCps`）不可序列化**：显式借用 `&'a T` 指向当前进程栈帧或瞬时堆地址，本质上无法跨越进程重启、网络迁移或异构节点重放。因此，[`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](../spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md) 第 2.2 节通过 `E-W2-LIFETIME-FORBIDDEN` 在 Wall 2 核验边界强制禁止表层与持久化态显式 `'a` 声明。
3. **图与递归拓扑的借用冲突放大**：双向关联、有向图与父子回指结构在原生引用语义下极易演化为自引用结构体，被迫引入 `Pin`、`Rc<RefCell<T>>` 或 `unsafe` 裸指针，反而削弱静态可验证性与缓存局部性。
4. **人机协同认知负担过载**：显式生命周期约束在大型状态机与高阶组合子中产生高维类型错误信息，显著增加人类工程师与代码代理的推理成本。

为从第一性原理上解耦“逻辑值语义”与“底层零拷贝借用优化”，Gift 表层语言冻结采用 **MVS-2A（Mutable Value Semantics — Two-Phase / Affine）** 叠加 **代际强类型句柄索引 `ArenaIdx<T>`** 的双支柱模型：

- **逻辑层（`.gift` 表层源码）**：所有数据默认服从可变值语义与仿射所有权，表层语法 **MUST NOT** 暴露显式生命周期标注 `'a`；图状与递归引用统一使用具备 `Copy` 与 `'static` 性质的 `ArenaIdx<T>`（携带索引槽位、代际版本与类型幻影标记）表达。
- **物理层（Rust-0 发射与 MIR 优化）**：由 [`p1_ssa_liveness_moves.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/opt/ssa_liveness_moves.rs)、[`p1_rust0_borrow_elision.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/rust0/rust0_borrow_elision.rs) 与 [`p1_rust0_lifetime_elision.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/rust0/rust0_lifetime_elision.rs)（`@spec(RUST0-LIFETIME-AUTO-ELISION)`）在编译期基于 SSA 活跃性、支配树与字段读写集，自动将只读传参降级为匿名借用（`&T`/`&str`/`&[T]`）、将最后一次使用降级为所有权移动（`move`）、将单引用计数对象降级为 Perceus 就地复用，在不向开发者暴露 `'a` 的前提下保持与手写借用等价的零拷贝性能。

### 1.2 `p1_rust0_lifetime_elision.rs` 自动消除的 5 大 Rust 借用陷阱

即使 `.gift` 表层源码实现零 `'a` 书写，若后端直接朴素翻译为 Rust 2024 源码，仍会在调用点、返回点与挂起点撞上 `rustc` 借用检查器的经典陷阱。[`p1_rust0_lifetime_elision.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/rust0/rust0_lifetime_elision.rs) 在 Stage 6A 发射阶段通过五项确定性 IR 变换，在 `#![forbid(unsafe_code)]` 子集内全自动消除以下 5 大借用陷阱：

| 序号 | Rust 借用与生命周期陷阱 | 典型触发根因（`rustc` 报错形态） | `p1_rust0_lifetime_elision.rs` 确定性消除策略 | 强制不变量与诊断码 |
| :-: | :--- | :--- | :--- | :--- |
| **1** | **多输入返回生命周期推导** | 函数接收多个引用参数（如 `(&T, &T)`）或非 `self` 参数并返回借用切片/子引用时，Rust 三条生命周期省略规则无法唯一确定返回引用归属，触发 `E0106`（missing lifetime specifier）。 | 通过 `infer_fn_lifetimes` 在 MIR Def-Use 链上执行返回源溯源：(a) 当 Rust 三条省略规则充分时发射零显式生命周期签名；(b) 对跨多输入汇流的纯局部辅助函数，自动合成最小 `'a`/`'b` 及 `'b: 'a` 存活约束，或在 Wall 2 严苛子集内降级为 `ArenaIdx<T>` / `SliceRef { base_id, offset, len }` / 值返回。 | `.gift` 表层 **MUST NOT** 出现 `'a`；Wall 2 严苛持久化与 `core_domain` 边界保持零显式 `'a` 泄漏（`E-W2-LIFETIME-FORBIDDEN`）。 |
| **2** | **两阶段借用提升（Two-Phase Borrow Hoisting）** | 嵌套调用 `target.mutate(target.read_len())` 或双参数求值在同时生成 `&mut target` 与 `&target` 时超出 NLL 两阶段借用白名单范围，触发 `E0502`（cannot borrow as immutable because it is also borrowed as mutable）。 | 借助 `M0-ANF` 扁平化与求值序支配分析，在可变接收者或 `&mut` 形参激活前，将所有共享同一基址路径的只读子表达式严格提升为前置独立绑定（`let __hoist_0 = target.read_len(); target.mutate(__hoist_0);`），使不可变借用活性窗口在可变借用开始前自然终结。 | 提升变换 **MUST** 保持源程序从左到右求值序与效应顺序严格等价，且 **MUST NOT** 改变纯度或错误短路语义。 |
| **3** | **分离字段拆借（Disjoint Field Split-Borrowing）** | 对同一结构体的两个互斥字段调用方法（如 `self.update_a(&self.b)`）时，整结构体 `&mut self` 方法签名遮蔽了字段级不交性，触发 `E0499` / `E0502` 冲突。 | 执行字段敏感读写集分析（Field-Sensitive Read/Write Projection）：检测到同基址不交字段并发借用时，自动将内部方法重写为接收最小字段引用元组（`(&mut self.a, &self.b)`）的关联函数，或发射显式字段拆解绑定 `let State { a, b, .. } = state;`，向 `rustc` 显式暴露路径不交性。 | 拆借重写 **MUST** 仅作用于静态证明读写路径严格不交的字段集合；存在重叠写入时 **MUST** 失效封闭报错而非静默拷贝。 |
| **4** | **禁自引用结构（Self-Referential Prohibition）** | 结构体字段持有指向自身另一字段的引用或切片（如缓存已解析视图的 `&'a str` 指向同结构体的 `String` 缓冲区），导致值移动后指针悬垂，被迫引入 `Pin` 与 `unsafe`。 | 静态拦截一切结构体内部指向同一聚合根的引用构造，并协同 [`p1_rust0_arena_lowering.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/rust0/rust0_arena_lowering.rs) 将内部引用字段统一重写为相对偏移视图 `SliceRef { base_id, offset, len }` 或代际强类型 `ArenaIdx<T>` 句柄；访问时按需通过受检区间或 Arena 槽位投影，完整保留 `Unpin` 与按值移动能力。 | 所有生成结构体 **MUST** 为自由可移动类型（零自引用 `Pin` 依赖），并在 `#![forbid(unsafe_code)]` 下 100% 通过借用检查。 |
| **5** | **`PersistedCps` `'static` 边界守卫** | 工作流在跨越挂起点（异步效应暂停 / 检查点持久化）时，环境帧捕获了非 `'static` 局部借用，导致 `PersistedCps<S>` 无法序列化落盘或在恢复时形成悬垂引用。 | 计算每个 `PersistedCps` 挂起点的跨点活跃集合（Live-Across-Suspend Set）：(a) 对满足 `Copy` 或显式所有权转移边界的绑定，自动收敛为拥有值帧字段；(b) 对 Arena 内元素自动转为 `ArenaIdx<T>` 句柄；(c) 对无法合法转为 `'static` 拥有形态的裸借用，立即阻断代码生成并发射 **`E-LIFE-CPS-NON-STATIC`** 诊断与 1-Step Fix-It 补丁。 | 跨挂起点的 `PersistedCps<S>` 状态帧 **MUST** 严格满足 `S: 'static` 与确定性 `GFCBOR1` 可序列化契约；违规必由 **`E-LIFE-CPS-NON-STATIC`** 失效封闭拦截。 |

### 1.3 五项变换的编译期执行序与失效封闭契约

[`p1_rust0_lifetime_elision.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/rust0/rust0_lifetime_elision.rs) 在 Stage 6A 管线中紧随活跃性与借用分析遍执行，按以下不可逆顺序收敛：

1. **挂起点 `'static` 边界审查（先行阻断）**：优先检查所有 `PersistedCps` 跨挂起点活跃变量，违反 `'static` 拥有权边界即刻发射 `E-LIFE-CPS-NON-STATIC` 终止编译。
2. **自引用与 Arena 句柄重写**：将聚合内回指与图环边收口为 `ArenaIdx<T>` 或 `SliceRef`。
3. **两阶段借用 ANF 提升与分离字段拆借**：对所有嵌套调用与跨字段方法调用完成无冲突重排与最小字段投影。
4. **多输入返回生命周期消歧**：对剩余函数签名核验 Rust 2024 匿名省略规则闭合性，仅在局部纯辅助函数严格必要时合成最小存活约束，并保证表层与持久化边界零 `'a` 泄漏。

全部步骤采用确定性 `BTreeMap` / `BTreeSet` 数据结构（0 `HashMap` / 0 `HashSet`），保证跨平台输出逐字节一致；若任一结构无法在有限燃料内静态证成无冲突，编译器 **MUST** 失效封闭返回结构化诊断，**MUST NOT** 注入 `unsafe` 或跳过借用检查。

## 2. 运行速度进入一等 Pareto 前沿：Lean 4 机检定理与量化代价模型

### 2.1 安全、语义等价与极限运行速度的统一 Pareto 理论

传统系统语言设计常将“内存安全与形式化验证”与“底层原生执行速度”视为对立两极：要么接受运行时垃圾回收与边界检查税，要么退回人工管理裸指针与 `unsafe` 汇编。Gift 的核心架构论断在于：**在确定性安全子集（`#![forbid(unsafe_code)]`）内，通过将领域不变量、区间证明与微架构代价模型前移至编译期，运行速度可以与内存安全、确定性及工程可弹射性共同构成一等 Pareto 前沿（First-Class Runtime Speed Pareto Frontier）**。

遵循 [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](./RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) 确立的三层可判定性边界，Gift 的运行速度优化严格区分两类保证：

- **可形式化证成的静态一等前沿（Tier 1）**：通过 Lean 4 机检定理与确定性编译期整数代价模型，保证每一项优化遍严格满足语义等价、内存安全以及可组合代价单调非增；
- **面向开放硬件微架构的动态实测闭环（Tier 2）**：通过两段 PGO/BOLT 真实硬件采样（[`COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md`](./COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md) 维度 `#28`）与三路逐比特差分预言机（维度 `#45`）持续校验真实 CPU 流水线收益与零误编译。

### 2.2 Lean 4 机检定理体系（`Gift65_Rust0SpeedPareto.lean`）

运行速度一等 Pareto 理论的形式化底座定义于 [`proofs/lean4/Gift/Integration/Gift65_Rust0SpeedPareto.lean`](../../proofs/lean4/Gift/Integration/Gift65_Rust0SpeedPareto.lean)（严格遵循零 `sorry`、零自定义 `axiom` 与 `autoImplicit = false` 核验纪律）。该模块通过四组核心定理将安全、语义等价、内存布局、E-Graph 提取、三区无环隔离与四维速度 Pareto 前沿统一至单一总定理 `rust0_speed_pareto_master`：

1. **证明驱动擦除的语义等价与速度严格支配（`proof_erasure_semantic_eq_and_speed_dominance`、`proof_erasure_loop_speedup`）**：
   对受检算术与经 Wall 2 区间证明擦除后的无分支算术分别建模 `evalAdd` 与周期代价 `cycleCost`，机械证明当静态边界 $a + b < M$ 成立时，擦除后算术与受检形态求值结果**严格相等**，且单次与 $n$ 步循环（$n > 0$）执行周期代价严格降低。
2. **自然对齐降序零填充最小化（`descending_alignment_minimizes_padding`、`pow2_descending_alignment_minimizes_padding`）**：
   对任意结构体字段对齐序列（含 2 的幂次对齐规律 `pow2_dvd_of_le`），机械证明按自然对齐降序排列字段可使内部填充空洞 `internalPadding` 达到全局最小，且对违背降序的布局形成严格填充改进（`descending_alignment_strictly_less_padding`）。
3. **E-Graph 代价提取单调性与最大下界（`egraph_extraction_cost_monotone`、`egraph_extraction_greatest_lower_bound`）**：
   证明等价类代价提取函数 `minCost` 对候选集合扩展单调非增，且构成所有合法等价实现周期代价的最大下界，杜绝传统顺序窥孔的阶段顺序退化。
4. **三区无环隔离与四维一等 Pareto 不可支配总定理（`three_zone_acyclic_isolation`、`runtime_speed_pareto_undominated`、`giftRust0_strictly_dominates_suboptimal`、`rust0_speed_pareto_master`）**：
   定义四维目标向量 `paretoVector (d : Rust0LangDesign) : Fin 4 → Nat`，覆盖：
   $$\text{paretoVector}(d) = \big(\text{runtimeSpeedScore}(d),\; \text{memorySafetyScore}(d),\; \text{determinismScore}(d),\; \text{ejectabilityScore}(d)\big)$$
   机械证明 Gift Rust-0 设计点 `giftRust0Design` 在全部四维上不被任意其他候选设计严格支配（`runtime_speed_pareto_undominated`），对任一存在速度/安全/确定性/可弹射短板的次优设计形成严格 Pareto 支配（`giftRust0_strictly_dominates_suboptimal`），并与 `three_zone_acyclic_isolation` / `three_zone_strict_chain` 共同收束于总定理 `rust0_speed_pareto_master`。

### 2.3 五大运行速度引擎与量化代价模型协同矩阵

在编译器实现层，[`Gift65_Rust0SpeedPareto.lean`](../../proofs/lean4/Gift/Integration/Gift65_Rust0SpeedPareto.lean) 的形式化规约由以下五个正交模块共同落地，与 [`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](./RUST0_MASTERPIECE_CODEGEN_STANDARD.md) 的 9 遍基础管线无缝衔接：

| 模块标识 | 核心优化维度 | 量化代价模型与物理硬件锚点 | `#![forbid(unsafe_code)]` 安全落地方案 | 预期微架构收益与护栏 |
| :--- | :--- | :--- | :--- | :--- |
| **[`p1_runtime_speed_model.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/opt/runtime_speed_model.rs)** | **统一量化代价模型（`@spec(PARETO-RUNTIME-SPEED-MODEL)`）** | 全程采用精确整数与基点算术（`u64`/`i64`/`u128`/`i128`，`10_000 bps = 100%`），汇总算术周期、缓存层级访存、分支误预测、堆分配与跨调用栈溢出拷贝五类确定性代价。 | 零浮点平台漂移、零 `HashMap`（仅用 `BTreeMap`/`BTreeSet`/`Vec`），为下游所有速度优化遍提供统一的多目标 Pareto 评估函数。 | 消除经验性魔法数；任一变换仅在总代价严格下降且不违背 L1i/栈帧硬约束时触发。 |
| **[`p1_rust0_simd_autovec.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/rust0/rust0_simd_autovec.rs)** | **安全 SIMD 自动向量化形态发射（`@spec(RUST0-SIMD-AUTOVEC-SAFE)`）** | 评估循环行程计数、标量元素位宽、数据依赖距离与目标向量宽度（AVX2 / AVX-512 / ARM NEON），判定向量化吞吐收益。 | 严禁发射 `unsafe` 或内联汇编；通过前导块等长切片窄化（`let n = a.len().min(b.len()); let (a, b) = (&a[..n], &b[..n]);`）消除内层越界检查分支，配合固定宽度切片分块与 SoA 连续布局稳定触发 LLVM 自动向量化器。 | 在 100% 安全 Rust 2024 子集内稳定生成原生向量指令；不满足无别名或行程收益前提时回退标量安全循环。 |
| **[`p1_inline_l1i_budget.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/opt/inline_l1i_budget.rs)** | **L1i 指令缓存感知内联预算（`@spec(OPT-INLINE-L1I-BUDGET)`）** | 以默认 `32_768` 字节（32 KiB）L1 指令缓存容量为硬预算 $B_{\text{L1i}}$，基于纯整数收益-体积比求解速度与代码体积的 Pareto 最优分配。 | 先行将冷错误与拒绝分支划入 `ColdNever`（强制 `#[cold]` + `#[inline(never)]`），对热路径微函数标注 `#[inline(always)]`，对中等纯函数标注 `#[inline]`，阻断过度单态化引发的 L1i 抖动。 | 维持热循环体紧致驻留于 L1i，同时严格满足 `p1_rust0_clippy_pedantic_gate` 的 `R14`/`R15` 属性契约。 |
| **[`p1_abi_register_opt.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/opt/abi_register_opt.rs)** | **寄存器 ABI 打包与 `sret` 消除（`@spec(OPT-ABI-REGISTER-SRET)`）** | 锚定 `TargetAbi` 硬件寄存器天花板（System V AMD64 与 AAPCS64 双寄存器 16 B 返回窗口及整型参数寄存器上限）。 | 对落入寄存器上限的 `Copy` 值（如 `ScaledI64`、`ArenaIdx<T>`、`#[repr(transparent)]` 量纲新类型）按值寄存器传递；对超出寄存器上限的大返回值与参数消除隐藏 `sret` 指针与栈 `memcpy`，协同 `NonZero*` 空位优化压缩 `Option<T>`/`Result<T, E>` 布局。 | 消除热状态机循环中的隐藏栈返回拷贝，降低寄存器溢出（Register Spilling）。 |
| **[`p1_rust0_arena_lowering.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/rust0/rust0_arena_lowering.rs)** | **零分配代际 `ArenaIdx<T>` 与 `StaticArena<T, N>` 降级（`@spec(RUST0-ZERO-ALLOC-ARENA)`）** | 对比传统指针图（8B 指针 + 单节点堆头 + 随机访存 L1d/dTLB 缺失）与定长连续内存池（紧凑代际索引 + 连续数组槽位 + $O(1)$ 批量重置）的访存局部性代价。 | 为 Zone A 递归图与树结构发射 `#![no_std]` + `#![forbid(unsafe_code)]` 的 `StaticArena<T, N>` 与代际安全句柄 `ArenaIdx<T>`（Zone B 对应分段 `TypedArena<T>`），彻底消除节点级堆分配、`Rc`/`Arc` 原子计数争用与生命周期 `'a` 传染。 | 索引位宽减半、消除堆碎片与悬垂访问，同时天然满足第 1 节禁自引用与 `PersistedCps` 序列化约束。 |

### 2.4 与既有编译器算法及实机验证的闭环关系

1. **与 SSA/CFG/E-Graph 算法层的上下游协同**：`p1_egraph_optimizer.rs`（代数强度削减）、`p1_loop_bounds_hoist.rs`（前导块切片边界外提）、`p1_cache_affinity_pack.rs`（64B/128B 缓存行打包）与 `p1_branch_layout_opt.rs`（Pettis-Hansen 冷热基本块排布）共同为上述五个速度模块提供标准化的 MIR 与布局元数据（详见 [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](./RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) 第 2.1.2 节）。
2. **诚实边界声明**：静态代价模型 [`p1_runtime_speed_model.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/opt/runtime_speed_model.rs) 提供确定性、可移植的编译期上界与排序依据，不能替代特定 CPU 步进上的真实硬件计数器（`perf`）测量；因此，生产二进制性能闭环 **SHOULD** 结合维度 `#28` 的两段 PGO/BOLT 采样权重回灌进行校准。

## 3. 三区无环可弹射 Rust 2024 工程组织宪法

### 3.1 三区严格单向无环依赖拓扑（Strict Acyclic 3-Zone DAG）

当 Gift 工程编译为可独立交付或长期演进的 Rust 2024 代码库时，编译器 **MUST NOT** 将业务逻辑、工作流编排与外部宿主胶水混杂于单一平铺 Crate，而 **MUST** 强制组织为严格单向无环的三区 Cargo Workspace（该无环性由 [`Gift65_Rust0SpeedPareto.lean`](../../proofs/lean4/Gift/Integration/Gift65_Rust0SpeedPareto.lean) 中的 `three_zone_acyclic_isolation` 与 `zonePath_acyclic` 机械证成）：

```text
+-------------------------------------------------------------------------+
|  Zone C: host_runtime (单一装配根 / Composition Root / Bin & Adapters)   |
|  - 承载 gift.toml [bind] 具名实现、Tokio/SQLx/Reqwest/Axum/Embassy 宿主   |
|  - 强制入口 Untrusted<T> 脱污、catch_unwind 恐慌围堵与受审 FFI 防火墙      |
+------------------------------------+------------------------------------+
                                     | 单向依赖 (ONLY downward)
                                     v
+-------------------------------------------------------------------------+
|  Zone B: app_workflow (应用编排层 / dist_m2 / #![forbid(unsafe_code)])   |
|  - 承载 Saga/工作流状态机、PersistedCps<S>、TypedArena 与抽象 port Trait  |
|  - 严禁直接导入 Tokio/SQLx/Reqwest/OS 时钟/随机源或任何 unsafe 代码       |
+------------------------------------+------------------------------------+
                                     | 单向依赖 (ONLY downward)
                                     v
+-------------------------------------------------------------------------+
|  Zone A: core_domain (核心领域层 / core_m0 / #![no_std] 零外部依赖)      |
|  - #![no_std] + #![forbid(unsafe_code)] + 零第三方外部依赖 (0 deps)      |
|  - 模块划分: types / error / state / logic + invariants_and_determinism  |
|  - 零堆分配、静态栈帧 <= 16 KiB、全函数停机、逐字节确定性、Wall 2 证明绑定  |
+-------------------------------------------------------------------------+
```

| 分区 | 规范 Crate 名称 | 对应执行域 | 编译属性与依赖红线（RFC 2119） | 合法依赖方向 | 核心职责与标准模块组织 |
| :---: | :--- | :---: | :--- | :--- | :--- |
| **Zone A** | **`core_domain`** | `core_m0` | **MUST** 声明 `#![no_std]` 与 `#![forbid(unsafe_code)]`；**MUST** 保持严格零外部第三方依赖（0 external deps，仅依赖 Rust `core`）；**MUST** 满足零堆分配与 `<= 16 KiB` 静态栈上界。 | 无出边（拓扑汇点，零依赖） | 标准划分为 `types`、`error`、`state`、`logic` 四大模块，配不确定性免疫的集成测试套件 `tests/invariants_and_determinism.rs`；承载 `StaticArena<T, N>`、`ArenaIdx<T>`、`ScaledI64` 与纯状态跃迁核。 |
| **Zone B** | **`app_workflow`** | `dist_m2` | **MUST** 声明 `#![forbid(unsafe_code)]`；**MUST NOT** 引入具体网络、数据库、文件系统、墙钟或异步执行器实现；允许使用确定性 `alloc`（受控 `TypedArena` / `BTreeMap`）与 `PersistedCps<S>`。 | 仅允许 `app_workflow -> core_domain` | 跨步业务编排、四态恢复格（`Ok`/`Fail`/`Cancel`/`Halt`）、Saga 补偿协议、`PersistedCps` 快照状态机与纯抽象 `port` 接口定义。 |
| **Zone C** | **`host_runtime`** | `app_host` | 作为全工作区唯一装配根（[`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](./SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) 第 1 节），承载 `One-Best-Default` 生态轮子与协议适配；一切外部入口 **MUST** 经由 `Untrusted<T>` 脱污与 `catch_unwind` 围堵。 | 仅允许 `host_runtime -> app_workflow` 与 `host_runtime -> core_domain` | `main` 入口、CLI/HTTP/gRPC 路由、数据库/消息队列适配器、优雅停机（`SIGTERM`）、可观测性导出与受审 FFI/硬件边界。 |

> **绝对无环与单向禁令**：`core_domain` **MUST NOT** 依赖 `app_workflow` 或 `host_runtime`；`app_workflow` **MUST NOT** 依赖 `host_runtime`；任何反向依赖或同层循环依赖均由 [`p1_rust0_workspace_emitter.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/rust0/rust0_workspace_emitter.rs) 与 `cargo` 依赖图检查双层静态拒绝。

### 3.2 三区无环架构的 5 项不可约简工程目的

三区划分并非主观代码风格偏好，而是由以下 **5 项不可约简的工程目的**共同唯一决定的最小拓扑结构（少于三区则必然导致至少一项核心性质坍塌）：

1. **最小化可信计算基与形式化证明边界（Minimal TCB & Proof Isolation）**：
   只有将纯领域核心独立为 `#![no_std]` 且零外部依赖的 `core_domain`，Wall 2 独立验证器（`crates/gift-verifier/`）、静态 16 KiB 栈深动态规划与 Lean 4 / SMT 证明核验才能在可控代码规模内闭环运行，杜绝外围百万行网络与序列化库污染证明前提。
2. **零改码确定性仿真测试与多宿主切换（DST & Multi-Host Portability）**：
   由于 `core_domain` 与 `app_workflow` 彻底隔离了真实墙钟、熵源与底层 I/O 调度器，同一份业务与编排源码无需修改一行代码即可挂载至三种 `host_runtime` 后端：生产多线程 Tokio 宿主、嵌入式无堆 Embassy 宿主，以及注入非对称分区与时钟跳变的确定性混沌仿真宿主（DST / Jepsen，见 [`COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md`](./COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md) 维度 `#46`）。
3. **依赖稳定漏斗与极速增量编译（Stable Dependency Funnel & Fast Incremental Builds）**：
   业务演进中，最常变动的是外围协议、框架版本与运维适配（Zone C），最稳定的是核心金融/领域不变式（Zone A）。单向无环拓扑确保 Zone C 的任何修改绝不使 `core_domain` 或 `app_workflow` 的 `.rlib` 编译缓存与 Wall 2 证明证书失效，显著压缩日常开发迭代与 CI 增量构建延迟。
4. **物理级安全、污点与恐慌防火墙（Fault, Taint & Panic Containment）**：
   外部不可信字节流、第三方生态 Crate 内部潜在的 `panic!`、网络背压超时以及 1% 级别的受审 `unsafe`/FFI 硬件核，全部被物理隔离在 `host_runtime` 外壳之内；通过 `Untrusted<T>` 类型化净化门与 `catch_unwind` 边界，确保宿主层异常无法破坏 `core_domain` 不变式或撕裂 `app_workflow` 持久化状态。
5. **零供应商锁定与可独立弹射的长期可维护性（Zero Vendor Lock-In & Ejectability）**：
   所有生成产物严格遵循标准 Rust 2024 Cargo Workspace 组织与 16 条 Clippy Pedantic 零告警契约（[`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](./RUST0_MASTERPIECE_CODEGEN_STANDARD.md) 第 3 节）。任何采用 Gift 的工程团队均可在项目生命周期的任意节点执行**原生弹射（Eject）**，彻底脱离 Gift 编译器与专用工具链，直接以标准 `rustc` / `cargo` 接管全部三区源码持续演进，彻底消除语言与工具链供应商锁定风险。

### 3.3 零供应商锁定与跨 Crate 零开销实现（`p1_rust0_workspace_emitter.rs` + `p1_cross_crate_lto_plan.rs`）

为同时兑现“可独立弹射的零供应商锁定”与“三区物理分 Crate 后机器码零调用开销”两项硬指标，Stage 6A 后端由以下两个协同模块完成最终工作区组装与链接期优化规划：

1. **[`p1_rust0_workspace_emitter.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/rust0/rust0_workspace_emitter.rs)（三区标准 Cargo Workspace 确定性发射器，`@spec(RUST0-EJECTABLE-3ZONE-WORKSPACE)`）**：
   - **标准布局发射**：确定性生成符合 Rust 2024 惯例的独立工作区目录树（根 `Cargo.toml`、`crates/core_domain/{Cargo.toml,src/{lib,types,error,state,logic}.rs,tests/invariants_and_determinism.rs}`、`crates/app_workflow/`、`crates/host_runtime/`），严禁在生成产物中硬编码对 Gift 私有编译器内部 Crate 的运行时依赖。
   - **依赖白名单与门禁内嵌**：强制验证 `core_domain/Cargo.toml` 的 `[dependencies]` 段为空（0 外部依赖）且顶部注入 `#![no_std]` 与 `#![forbid(unsafe_code)]`；强制验证 `app_workflow/Cargo.toml` 仅引用 `core_domain` 且注入 `#![forbid(unsafe_code)]`；仅在 `host_runtime/Cargo.toml` 中按 `gift.toml` `[bind]` 效应裁剪写入锁定的 `One-Best-Default` 外部轮子。
   - **零供应商锁定验收标准（Ejection Acceptance Criteria）**：弹射后的独立目录 **MUST** 满足四项硬标准：(a) 不依赖 `giftc` 即可直接执行 `cargo build --workspace --release` 与 `cargo test --workspace`；(b) 全工作区在 `cargo clippy --workspace --all-targets -- -W clippy::pedantic -D warnings` 下零告警且 0 处 `#[allow(...)]`；(c) 不含任何专有宏黑盒或不可读的机器乱码标识符；(d) 全部生成文件按词典序确定性写出，不含绝对路径或墙钟时间戳。

2. **[`p1_cross_crate_lto_plan.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/workspace/cross_crate_lto_plan.rs)（跨 Crate `#[inline]` 边界与 Thin/Fat LTO 规划器，`@spec(OPT-CROSS-CRATE-LTO)`）**：
   - **消除非泛型 `pub fn` 跨 Crate 内联壁垒**：在 Rust 默认分 Crate 编译模式下，跨越 `host_runtime` → `app_workflow` → `core_domain` 边界的非泛型 `pub fn` 若未标注 `#[inline]` 且未开启 LTO，其 MIR 体不会导出至下游 Crate，导致额外的跨单元 `call` 指令并阻断常量传播。`p1_cross_crate_lto_plan.rs` 通过“跨边界热函数内联标注 + 链接期 LTO 档位规划”消除该壁垒：
     - **生产发布档位（`[profile.release]`）**：发射 `opt-level = 3`、`lto = "fat"`、`codegen-units = 1`、`panic = "abort"` 与 `strip = "symbols"`，授权 LLVM 在链接期跨全部三区 Crate 执行全程序内联（Cross-Crate Inlining）、跨边界常量传播与死代码彻底剥离；
     - **CI / 预发快速迭代档位（`[profile.release-thin]`）**：发射 `opt-level = 3`、`lto = "thin"` 与可控并行 `codegen-units`，在保留绝大部分跨 Crate 内联收益的同时将链接耗时压缩至开发与持续集成可接受区间；
     - **跨区热边界显式标注**：协同 [`p1_inline_l1i_budget.rs`](../../crates/gift-v1-frontend/src/spine/opt/inline_l1i_budget.rs) 对 `core_domain` 暴露给 `app_workflow` / `host_runtime` 的高频小体积步进函数（`step_in_place`、量纲算术构造器、`ArenaIdx` 索引器）自动附加 `#[inline]` 或 `#[inline(always)]`，同时对跨区错误映射分支附加 `#[cold]` + `#[inline(never)]`，实现**架构上三区严格隔离、机器码上零跨 Crate 调用税**。

## 4. 静态验证纪律与本地复核命令

本规范涉及的生命周期消除不变量、运行速度 Pareto 形式化定理以及三区无环可弹射工作区契约，遵循“静态门禁高速拦截 + 目标机实机工具链终态复核”的双层校验纪律：

- **诚实边界声明**：纯 Python 静态脚本负责检查文档零坏链、禁用词卫生、路径泄露、确定性容器红线与模块符号接线；静态脚本 **MUST NOT** 被视为目标主机实机 `rustc`、`clippy::pedantic`、`cargo test` 与 Lean 4 定理编译核验的替代品。
- **本地实机复核命令**：

```bash
# 1. 运行全仓 SSOT 卫生、零坏链与禁用词静态门禁（零外部依赖 Python 3.11+）
python3 scripts/check_ssot.py
python3 scripts/check_rust0_codegen_quality.py
python3 scripts/check_language_completeness_matrix.py

# 2. 在具备 Rust 2024 工具链的本地主机核验全工作区单测与 Clippy Pedantic 零告警
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -W clippy::pedantic -D warnings

# 3. 在具备 Lean 4 工具链的本地主机核验运行速度 Pareto 定理零 sorry 编译
lake build Gift.Integration.Gift65_Rust0SpeedPareto
```
