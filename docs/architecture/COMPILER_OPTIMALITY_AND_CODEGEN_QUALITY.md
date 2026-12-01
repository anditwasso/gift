# Gift 编译器渐近复杂度、零开销代码生成质量与生态轮子接入架构规范（`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY`）

- **文档标识**：`GIFT-ARCH-COMPILER-OPT-2026` · **Version `v1.0`**
- **信息架构定位**：正交四层信息架构中的**工程实现蓝图（`docs/architecture/`）** —— 规范 Gift 单主干编译器全阶段的渐近时间与空间复杂度合约、Rust-0 零开销代码生成质量标准、`sota-wheels` 特性组 21/21 外部 Rust Crate 接入矩阵，以及 Zone C 宿主适配器的 Panic 隔离与污点净化契约。
- **遵循标准**：ISO/IEC/IEEE 42010:2022、RFC 2119 / RFC 8174（`MUST`、`MUST NOT`、`SHALL`、`SHOULD`、`MAY`）
- **SSOT 权威交叉索引**：
  - **工作区依赖清单**：根目录 [`Cargo.toml`](../../Cargo.toml)
  - **单主干编译器与系统拓扑规范**：[`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) · [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md)
  - **轮子优先生态与证明复用宪法**：[`WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md`](./WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md)
  - **语言宪法、语义规范与 Wall 2 宪法**：[`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md) · [`docs/spec/M1_LEXER_PHYSICAL.md`](../spec/M1_LEXER_PHYSICAL.md) · [`docs/spec/M2_SYNTAX_CST_FMT.md`](../spec/M2_SYNTAX_CST_FMT.md) · [`docs/spec/M4_SEMANTICS_TYPES_PROOFS.md`](../spec/M4_SEMANTICS_TYPES_PROOFS.md) · [`docs/spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](../spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)
  - **关键架构决策记录**：[`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) · [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)
  - **核心实现参考源码**：[`perf_zero_alloc_codegen.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/opt/perf_zero_alloc_codegen.rs) · `idiomatic_rust_optimizer.rs` *(superseded & removed)* · [`proof_erased_codegen.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/opt/proof_erased_codegen.rs) · [`mir_ssa_optimizer.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/opt/mir_ssa_optimizer.rs) · [`rust_codegen_quality_auditor.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/opt/rust_codegen_quality_auditor.rs) · [`zone_c_ffi_gate.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/analysis/security/zone_c_ffi_gate.rs) · [`zone_c_firewall.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-security/src/zone_c_firewall.rs) · [`det_collections.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-runtime-ledger/src/collections/det_collections.rs)

---

## 1. 编译器全阶段渐近时间与空间复杂度合约

Gift 单主干编译器（Stage 0–6）以**逐字节确定性**与**可预测的渐近上界**为基本工程约束。全管线禁止在分析热路径使用随机种子哈希容器（`HashMap` / `HashSet` / `RandomState`），所有有序符号表、支配树映射与基本块索引统一采用确定性 `BTreeMap` / `BTreeSet` 或稠密句柄数组（`Vec<T>` 按 `u32` 索引访问）。

### 1.1 符号与规模参数定义

- $N$：单编译单元或单模块经脱糖后的源码字节长度、词元数或等价 IR 节点规模（各阶段之间保持线性比例 $|V_{\text{HIR}}| = \Theta(N)$，$|V_{\text{MIR}}| = \Theta(N)$）。
- $M$：单个 `match` 表达式的模式矩阵行数（分支数）。
- $K$：单个 `match` 表达式的模式矩阵有效列数（审查元组宽度或构造子最大元数乘以嵌套层数）。
- $D$：类型或模式的最大嵌套深度（受静态单态化与多态递归检查约束，在良构程序中为有界常数）。

### 1.2 全阶段渐近复杂度合约表

| 编译阶段 / 核心基础设施 | 对应模块路径 | 时间复杂度上界 | 空间复杂度上界 | 算法机制与复杂度退化防线 |
| :--- | :--- | :---: | :---: | :--- |
| **词法扫描（Lexer）** | `frontend/p1_canonical.rs`、`frontend/v1_lexer.rs` | $O(N)$ | $O(N)$ | 确定性有限自动机（DFA）单遍前向扫描；严禁回溯与正则指数级匹配；按字节偏移直接切片并记录 `GFTSPAN1` 跨度。 |
| **LL(1) 无损 CST 构建** | `frontend/error_recovering_cst.rs`、`frontend/pratt_parser.rs` | $O(N)$ | $O(N)$ | 基于 `ADR-072` 冻结的 0 冲突 LL(1) 预测表 + 表达式 Pratt 优先级爬升；单词元前瞻，零回溯；错误恢复仅向前同步至界定符集合，确保同步总步数线性有界。 |
| **符号驻留与 Arena 分配（`StringInterner` / `TypedArena`）** | `frontend/ir_core.rs`、`spine/single_spine_hir.rs` | 均摊 $O(1)$（单次插入/索引读取） | $O(N)$（总存储） | 标识符与字面量统一驻留为 32 位稠密句柄 `SymId(u32)`；HIR/THIR/MIR 节点在连续分块 `TypedArena` 中线性分配并以 `NodeId(u32)` 索引。跨阶段传递仅拷贝 `Copy` 句柄，消除重复 `String` 堆分配与指针追踪开销。 |
| **THIR 类型/效应推导 + MVS-2A NLL 借用与活性检查** | `spine/spine_stage3_thir.rs`、`analysis/type_inference_engine.rs`、`analysis/effect_row_solver.rs`、`analysis/cfg_dataflow_ownership.rs` | $O(N \log N)$ | $O(N)$ | 双向 Hindley-Milner 类型推导结合路径压缩并查集（近似 $O(N \alpha(N))$）与 `BTreeMap` 确定性符号查找（$O(\log N)$）；MVS-2A 非词法生命周期（NLL）与 CFG 活性分析采用稀疏工作表（Worklist）迭代，每条数据流边单调收敛；禁止无界多态递归（`E-COH-*`）。 |
| **Maranget 最优决策树编译** | `analysis/pattern_decision_tree.rs`、`analysis/maranget_matrix.rs` | $O(M \cdot K)$ | $O(M \cdot K)$ | 按必要性列启发式（Necessity / Constructor-Count Heuristic）特化模式矩阵并构造 DAG 共享决策节点；在编译期同步判定穷尽性（附极小缺失见证）与冗余分支（`E-PAT-*`），规避朴素展开的指数级代码膨胀。 |
| **MIR SSA 优化（SCCP / GVN / LICM / DCE / 逃逸分析）** | `spine/spine_stage4_mir.rs`、`codegen/mir_ssa_optimizer.rs`、`spine/spine_deadcode_hygiene_pass.rs` | $O(N \log N)$ | $O(N)$ | 基于 Cooper-Harvey-Kennedy 支配树与稀疏条件常量传播（SCCP）、哈希/规范键全局值编号（GVN）、循环不变量外提（LICM）、反向活性死代码消除（DCE）与局部逃逸分析；确定性 `BTreeMap`/`BTreeSet` 索引引入对数因子 $\log N$，且工作表迭代受格高度常数上界约束。 |
| **Proof-Erased Rust-0 代码生成** | `spine/spine_stage6_rust0.rs`、`spine/p1_rust0_pass.rs`、`codegen/proof_erased_codegen.rs`、`codegen/perf_zero_alloc_codegen.rs` | $O(N \log N)$ | $O(N)$ | 单遍遍历经 Stage 5 认证的 `VerifiedProofErasedMir`，按 `BTreeMap` 查询 Wall 2 `VerifiedRange` 区间证书（单次 $O(\log N)$）与类型布局元数据，将证明擦除与零填充结构体发射线性写入预分配输出缓冲区。 |

### 1.3 复杂度边界与外部求解器隔离声明

1. **增量编译剪枝边界**：在多文件工作区与 LSP 场景下，`spine_incremental_salsa_bridge` 依托按需查询图与 `GFI1` 内容指纹执行早停（Early Cutoff），仅对受修改影响的子图重新运行上述复杂度合约，而非全仓重算。
2. **Stage 5 外部 SMT 搜索的诚实边界**：第 1.2 节多项式复杂度合约严格适用于**编译器确定性主干（Stage 0–4 与 Stage 6）**及 **Wall 2 `GFC1` 独立证明核验器**（后者对已给定证明 DAG 的核验时间与证书规模线性相关）。Stage 5 中调用的外部 SMT 求解器（`z3` / `cvc5`）用于非线性算术或复杂不变式的证明搜索，其最坏情况理论复杂度不属于多项式时间；编译器通过独立子进程池、显式超时与燃料预算（`within` 约束）对其进行硬截断，且求解失败时失效封闭返回 `E-VER-*` 诊断，严禁阻塞确定性编译主干或引入 `GfcRule::TrustHole`。

---

## 2. 生成 Rust-0 零开销代码质量标准

经由 Stage 5 Wall 2 核验后，Stage 6A（`spine_stage6_rust0`、`p1_rust0_pass`、`perf_zero_alloc_codegen`、`idiomatic_rust_optimizer`）产出的 Rust-0 目标代码 **MUST** 同时满足语义等价与底层系统级零开销标准，并通过 [`rust_codegen_quality_auditor.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/opt/rust_codegen_quality_auditor.rs) 的 8 项静态质量门禁（满分 `10,000 bps`，每项 `1,250 bps`）。

### 2.1 Wall 2 证明擦除（Proof-Driven Check Erasure）

1. **精确 `i128` 区间算术判定**：[`proof_erased_codegen.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/opt/proof_erased_codegen.rs) 接收 Stage 5 Wall 2 签发的 `VerifiedRange { var, min, max, proof_cert_id }` 集合，在编译期使用无损 `i128` 区间算术计算二元运算（`Add`、`Sub`、`Mul`）的精确闭区间 $[L, U]$。
2. **条件降级与失效封闭**：
   - 当且仅当 $[L, U] \subseteq [\text{i64::MIN}, \text{i64::MAX}]$ 且输入区间非倒置（$\text{min} \le \text{max}$）时，发射器 **SHALL** 将受检算术降级为无分支的 `wrapping_add` / `wrapping_sub` / `wrapping_mul`，并在生成代码中附带内联 `proof_cert_id` 审计注释。
   - 若操作数缺乏 Wall 2 证书、区间上界越出目标位宽或 `i128` 边界计算本身溢出，发射器 **MUST** 失效封闭保留 `checked_add` / `checked_sub` / `checked_mul` 与显式错误返回，严禁凭启发式猜测省略运行期检查。
3. **零 `unsafe` 擦除红线**：所有算术与边界检查擦除 **MUST** 保持在 `#![forbid(unsafe_code)]` 安全子集内；严禁生成 `get_unchecked` 或 `unreachable_unchecked` 等不安全原语以换取微基准增益。

### 2.2 结构体按对齐降序零填充布局

为消除跨字段内存空洞并提升缓存行利用率，Rust-0 发射器对所有用户记录类型（`record`）与状态机状态结构体（`design`）实施以下确定性布局合约：

1. **自然对齐降序重排**：对具有固定大小的纯值字段集合，按目标架构自然对齐值 $\text{align}(T)$ 严格降序排列（典型顺序：`i128`/`u128`（16 B）$\to$ `i64`/`u64`/`f64`/`usize`（8 B）$\to$ `i32`/`u32`/`f32`（4 B）$\to$ `i16`/`u16`（2 B）$\to$ `i8`/`u8`/`bool`（1 B））。
2. **确定性平局消解**：对齐值相同的字段按源码声明顺序稳定保序，确保不同构建主机上生成完全一致的结构体定义与字段偏移。
3. **状态机缓存行对齐**：所有 `design` 状态结构体 **MUST** 标注 `#[repr(C)]` 与 `#[repr(align(64))]`（由 `rust_codegen_quality_auditor.rs` 第 7 项门禁强制核验），既锁定跨 FFI / 审计工具的确定性内存布局，又防止多核工作线程间的缓存行伪共享（False Sharing）。

### 2.3 `Copy` 自动推断与借用优先签名重写

1. **`Copy` 闭包自动推断**：当记录或枚举类型的所有字段递归满足标量原语或已闭合推导为 `Copy` 的定长值类型、不包含堆所有权集合或独占线性句柄、且单实例体积不超过寄存器/栈拷贝阈值时，发射器 **SHALL** 自动派生 `#[derive(Debug, Clone, Copy, PartialEq, Eq)]` 并采用按值传参，消除无谓的指针间接寻址。
2. **非 `Copy` 参数借用优先重写**：依据 `idiomatic_rust_optimizer.rs` *(superseded & removed)*，对所有未在函数体内发生写变异（`mutated == false`）的只读非 `Copy` 形参，发射器 **MUST** 执行零拷贝签名重写（`String` $\to$ `&str`、`Vec<T>` $\to$ `&[T]`、自有结构体 `T` $\to$ `&T`），并同步消除函数体内多余的 `.clone()` 调用。
3. **返回值使用强制提示**：所有纯函数及返回 `Result` 的非单元函数 **MUST** 标注 `#[must_use]`，配合实机 `rustc --edition 2024 -C opt-level=3 -D warnings` 阻断静默丢弃计算结果或错误值。

### 2.4 内联与冷热分支提示策略（`#[inline]` / `#[inline(always)]` / `#[cold]`）

发射器严格按函数语义与执行频率分层施加 LLVM/rustc 优化提示，禁止滥用强制内联导致指令缓存（I-Cache）膨胀：

| 属性提示 | 适用目标与静态触发条件 | 工程目标与约束 |
| :--- | :--- | :--- |
| **`#[inline]`** | 跨模块可见的小体量纯辅助函数（`idiomatic_rust_optimizer.rs` *(superseded & removed)* 约束：`is_pure && body_lines.len() <= 8`） | 允许跨 Crate 边界内联，同时保留后端在代码体积受限时的决策权。 |
| **`#[inline(always)]`** | Zone A 热路径单步转移入口（`step_in_place`）与低指令数算术叶子核（[`perf_zero_alloc_codegen.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/opt/perf_zero_alloc_codegen.rs) 约束：`inline_leaf_threshold = 12`） | 消除高频状态机循环中的调用帧开销，暴露更多跨过程常量传播与寄存器分配机会。 |
| **`#[cold]`** | 算术溢出/除零陷阱构造器、Wall 2 运行期守卫拒绝分支、Maranget 异常回退与 Zone C `HostFailure` 错误转换路径 | 指示后端将低概率错误处理块移出热路径指令流，降低分支预测失误率并缩小热循环指令足迹。 |

### 2.5 Zone A 零堆分配 `&mut StepScratch` ABI 与八项质量审计门禁

1. **双缓冲零回滚 ABI**：Zone A（`core_m0`）状态机执行引擎遵循 [`det_collections.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-runtime-ledger/src/collections/det_collections.rs) 与 [`perf_zero_alloc_codegen.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/opt/perf_zero_alloc_codegen.rs) 定义的双缓冲 ABI：
   - 状态转移签名为 `step_in_place(&mut self, ev: Event, scratch: &mut StepScratch)`（通用双缓冲执行器为 `DoubleBufferedRunner::execute_step`），只读暴露当前已提交状态 `&S`，所有候选状态变更与出站事件写入预分配的 `&mut StepScratch`。
   - 转移决议为 `Commit` 或 `Park` 时以 $O(1)$ 指针/值交换提交；决议为 `Reject` 时仅重置 `scratch` 计数，实现**零堆分配、零回滚深拷贝**。
2. **静态栈帧红线**：Zone A 单次调用链静态栈占用 **MUST** 满足 `<= 16,384` 字节（16 KiB，定义于 `p1_mir_pass.rs::P1_MIR_MAX_STACK_BYTES`）且最大调用深度受限。
3. **八项静态质量门禁（`10,000 bps`）**：所有生成的 Rust-0 Crate **MUST** 在 [`rust_codegen_quality_auditor.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/opt/rust_codegen_quality_auditor.rs) 中全部通过以下八项硬不变量（缺一即阻断发布）：
   1. 存在 Crate 级 `#![forbid(unsafe_code)]`；
   2. 全文零 `unsafe` 词元；
   3. 热路径零堆分配原语（禁用 `Box::new`、`Vec::new`、`Vec::with_capacity`、`String::new`、`String::from`、`.to_string()`、`.to_owned()`、`format!`、`vec![`）且只读字符串参数采用 `&str`；
   4. 热路径零冗余 `.clone()`；
   5. 零 `dyn` 特征对象动态分派；
   6. 零非确定性哈希集合（禁用 `HashMap`、`HashSet`、`RandomState`）；
   7. 所有 `design` 状态结构体具备 `#[repr(C)]` 与 `#[repr(align(64))]`；
   8. 生成的 `[profile.release]` 配置为 `opt-level = 3`、`lto = "fat"`、`codegen-units = 1`。

### 2.6 `unit` 量纲零开销新类型生成契约与线性量纲零元推导规则

Gift 的物理与金融量纲类型（`unit`）在编译期提供强名义量纲安全，并在 Stage 6 Rust-0 降级中保持严格零运行期开销：

1. **零开销 `#[repr(transparent)]` 新类型生成契约**：
   - 每个 `unit` 声明（如 `unit USD = Dec`、`unit Ms = Int`、`unit Meter = Dec`）**MUST** 降级为单字段 `#[repr(transparent)]` 包装新类型（例如 `#[repr(transparent)] #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)] pub struct Usd(pub i64);` 或对应标量底层表示），确保 `size_of::<UnitT>() == size_of::<Inner>()` 且 `align_of::<UnitT>() == align_of::<Inner>()`，零堆分配、零标签字节、零额外内存填充，并直接按底层标量 ABI 穿透寄存器传递。
   - 不同量纲之间由名义新类型在 Rust 类型层彻底隔离，杜绝隐式混算；合法的同量纲加减、标量倍乘与量纲比较方法均标注 `#[must_use]` 与 `#[inline]`，并在满足 Wall 2 `VerifiedRange` 证书条件时执行无分支算术擦除。
2. **线性量纲零元 `0` 上下文自动推导规则**：
   - 针对**线性量纲**（满足 $0 \cdot u = 0$、原点重合的比率标度，如货币金额、时长、字节数、长度、质量等），在期望类型为线性量纲 `U` 的双向类型检查上下文（变量绑定、记录字段初始化、函数实参、`return`、比较运算 `x > 0` / `x == 0`、加减运算 `x + 0`）中，裸零字面量 `0`（及 `0.0`）**SHALL** 由 Stage 3 THIR 自动推导并特化为 `U(0)`，避免开发者在每个零值后重复粘贴单位后缀。
   - **严禁非零裸数混算红线**：上下文自动推导 **MUST** 严格限定于字面量零元 `0`（及静态精确求值为零的线性零常量）。任何**非零裸数字面量**（如 `balance + 1`、`amount >= 100`、`timeout = 500`）与带量纲值混用时，编译器 **MUST** 在 Stage 3 THIR 立即拒绝并输出量纲不匹配诊断，强制显式书写带单位字面量，彻底阻断隐式单位提升引发的量纲混算故障。
   - 针对**仿射量纲**（原点非零的相对标度，如摄氏度/华氏度温标），裸 `0` **MUST NOT** 触发自动推导，必须显式标注单位。

### 2.7 Rust-0 顶级代码质量清单与 CI Gate 6 门禁锚点

为将生成的 Rust-0 代码锁定在系统级零开销基线，全仓除运行期/单元级审计器 [`rust_codegen_quality_auditor.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/opt/rust_codegen_quality_auditor.rs) 外，另在 CI 快速静态门禁中建立 **CI Gate 6**，强制核验以下七项顶级代码质量不变量：

| 质量维度 | 强制规范要求（RFC 2119） | 工程目的与退化防线 |
| :--- | :--- | :--- |
| **`#[must_use]` 返回值约束** | 所有纯函数、构造器、`unit` 量纲运算方法及返回 `Result` 的非单元函数 **MUST** 标注 `#[must_use]`。 | 配合 `-D warnings` 阻断静默丢弃纯计算结果或错误通道。 |
| **`#[inline]` / `#[cold]` 分层提示** | 跨模块短小纯函数标 `#[inline]`，Zone A 热路径叶子核与 `step_in_place` 标 `#[inline(always)]`，溢出/守卫拒绝/Zone C 失败分支标 `#[cold]`。 | 消除热循环调用开销并将低概率错误块移出热路径指令缓存（I-Cache）。 |
| **Wall 2 证明擦除** | 仅当 Stage 5 `VerifiedRange` 经无损 `i128` 区间算术证明不溢出时降级为 `wrapping_*` 并附 `proof_cert_id` 注释；否则失效封闭保留 `checked_*`。 | 在 `#![forbid(unsafe_code)]` 红线内消除冗余运行期溢出分支。 |
| **零填充对齐布局** | 记录与状态机结构体按字段自然对齐降序重排（同对齐保持声明序）；`design` 状态机强制 `#[repr(C)]` + `#[repr(align(64))]`；`unit` 强制 `#[repr(transparent)]`。 | 消除结构体内部对齐空洞与多核缓存行伪共享，锁定确定性内存布局。 |
| **`0 #[allow(...)]` 零告警豁免** | 生成的 Rust-0 代码与目标 Crate **MUST NOT** 出现任何 `#[allow(...)]` 或 `#![allow(...)]` 告警抑制属性。 | 确保生成代码在 `rustc --edition 2024 -C opt-level=3 -D warnings` 下原生零告警通过，禁止掩盖死代码或潜在缺陷。 |
| **`0 HashMap` 零随机哈希容器** | 生成代码与编译器确定性分析热路径 **MUST NOT** 使用 `HashMap`、`HashSet` 或 `RandomState`。 | 统一采用确定性 `BTreeMap` / `BTreeSet` 或稠密句柄表，保障跨平台逐字节确定性。 |
| **`0 线性扫描` 零热路径退化** | 热路径状态分发、符号查找、模式匹配与证书检索 **MUST NOT** 退化为无界线性扫描（如热循环 `iter().find(...)` / 朴素 `if-else` 链）。 | 强制降级为 `match` 跳表、Maranget 最优决策树、稠密 `u32` 索引表或 $O(\log N)$ `BTreeMap`/二分查找。 |

#### CI Gate 6 门禁锚点

- **工作流与任务锚点**：[`.github/workflows/rust-lean-ci.yml`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/.github/workflows/rust-lean-ci.yml) $	o$ `jobs.ssot-and-p1-static-gates`（快速静态门禁任务）第 6 项门禁步骤 **`Run Rust-0 codegen quality static gate (Gate 6)`**。
- **执行入口**：`python3 scripts/check_rust0_codegen_quality.py`（紧随 `gen_ssot_projections.py`、`check_ll1_grammar.py`、`check_pareto_16cell.py`、`check_examples_p1.py`、`check_ssot.py` 之后执行）。
- **阻断语义**：Gate 6 属于前置快速阻断门禁；任一上述 7 项代码质量不变量违规即直接失败并阻断下游 `rust-workspace` 与 `lean4-proofs` 任务执行，与内建 [`rust_codegen_quality_auditor.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/opt/rust_codegen_quality_auditor.rs) 共同构成静态与编译期双层防线。

---

## 3. `sota-wheels` 21/21 外部 Rust 生态轮子接入矩阵与 Zone C 隔离契约

Gift 严格执行轮子优先（Wheel-First）与四层依赖隔离纪律（总则见 [`WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md`](./WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md)）。根目录 [`Cargo.toml`](../../Cargo.toml) 的 `[workspace.dependencies]` 共锁定 **24 项**外部生态依赖：其中 3 项（`serde`、`serde_json`、`sha2`）为跨工作区常驻基础序列化与标准摘要原语（连同 `gift-verifier` 独享的受限 `syn` 与前端 Unicode/排版库 `pretty`/`unicode-*`）；其余 **21 项**成熟生态 Crate 统一收口于 **`sota-wheels` 特性组**，用于在不破坏默认离线极简核心构建、极小 TCB（Tier 0）与 `< 16 KiB` 共享 Wasm 红线的前提下，按需启用全栈工业级能力。

### 3.1 `sota-wheels` 特性组 21/21 外部 Crate 接入矩阵

下表精确映射根目录 [`Cargo.toml`](../../Cargo.toml) `[workspace.dependencies]` 中的全部 21 项 `sota-wheels` 外部 Crate、版本锁定、目标接入子 Crate、所属依赖隔离层及特性边界：

| # | 生态 Crate 与锁定版本 | 功能域 | 目标接入 Crate | 依赖隔离层 | `sota-wheels` 特性边界与工程职责 |
| :-: | :--- | :--- | :--- | :---: | :--- |
| 1 | `logos = "0.14"` | 编译器前端 | `gift-v1-frontend` | Tier 2 | 确定性 DFA 词法扫描加速引擎，与 P-1 22 词表及零 `@`/`;`/`/*` 禁令对齐。 |
| 2 | `rowan = "0.15"` | 编译器前端 | `gift-v1-frontend` | Tier 2 | 不可变红绿无损具体语法树（CST），保留空白、注释与错误恢复节点。 |
| 3 | `salsa = "0.18"` | 增量编译 | `gift-v1-frontend` | Tier 2 | 按需增量查询数据库与早停（Early Cutoff）缓存图，支撑工作区与 LSP。 |
| 4 | `lsp-server = "0.7"` | 语言服务器 | `gift-cli` | Tier 2 | 标准 JSON-RPC 2.0 `stdio` 传输骨架与并发消息调度。 |
| 5 | `lsp-types = "0.97"` | 语言服务器 | `gift-cli` | Tier 2 | LSP 3.17 协议类型定义，消除手写协议结构漂移。 |
| 6 | `miette = "7"` | 编译诊断 | `gift-cli` | Tier 2 | 多文件、多跨度终端诊断高亮与修复建议渲染。 |
| 7 | `clap = "4"` | 命令行接口 | `gift-cli` | Tier 2 | `giftc` 全部子命令参数解析、校验与帮助文档生成。 |
| 8 | `toml = "0.8"` | 清单解析 | `gift-cli`、`gift-ops` | Tier 2 | `gift.toml` 工作区清单与 `gift.lock` 锁文件确定性读写。 |
| 9 | `pubgrub = "0.2"` | 包版本求解 | `gift-ops` | Tier 2 | CDCL 冲突驱动依赖版本求解器与可读冲突溯源。 |
| 10 | `blake3 = "1.5"` | 内容寻址哈希 | `gift-cli`、`gift-ops`、`gift-verifier` | Tier 0 / Tier 2 | 源码指纹、`GFI1` 缓存键、`gift.lock` 哈希与可复现构建摘要。 |
| 11 | `subtle = "2.6"` | 侧信道防护 | `gift-security` | Tier 1 / Tier 3 | 编译器不可优化消除的常量时间比较与条件选择，支撑 Mode 3 IFC。 |
| 12 | `ciborium = "0.2"` | 规范线编码 | `gift-codec`（宿主桥接） | Tier 3 | 成熟 CBOR 编解码器，外包 `GFCBOR1` 规范键序与 `CodecLimits` DoS 上界守卫。 |
| 13 | `rust_decimal = "1.36"` | 金融数值互操作 | `gift-numerics`（宿主桥接） | Tier 3 | Zone B/C 宿主十进制互操作适配（核心纯语义仍由零依赖 `gift-numerics` 承接）。 |
| 14 | `jiff = "0.1"` | 时区与日历 | `gift-ops` | Tier 3 | IANA 时区数据库与 RFC 9557 日历算术，杜绝手写夏令时/闰秒逻辑。 |
| 15 | `tokio = "1"` | Zone C 异步运行时 | `gift-ops` / Zone C 宿主 | Tier 3 | 仅启用 `rt-multi-thread`、`macros`、`sync`、`time`；受静态效应行裁剪，严禁渗入 Zone A/B。 |
| 16 | `reqwest = "0.12"` | Zone C HTTP 传输 | Zone C 宿主适配器 | Tier 3 | 强制 `default-features = false`，仅启用 `rustls-tls`、`json`，杜绝隐式 OpenSSL C 依赖。 |
| 17 | `tonic = "0.12"` | Zone C gRPC 传输 | Zone C 宿主适配器 | Tier 3 | 异步 HTTP/2 gRPC 客户端/服务端传输，严格位于 Zone C 防火墙外侧。 |
| 18 | `sqlx = "0.8"` | Zone C 关系存储 | Zone C 宿主适配器 | Tier 3 | 强制 `default-features = false`，仅启用 `runtime-tokio`、`postgres`，配合 `RelPlan` 参数化查询。 |
| 19 | `rustls = "0.23"` | Zone C TLS 传输安全 | Zone C 宿主适配器 | Tier 3 | 纯 Rust TLS 1.2/1.3 协议栈，避免 C 语言密码库内存安全面。 |
| 20 | `jsonwebtoken = "9"` | Zone C 身份认证 | Zone C 宿主适配器 | Tier 3 | 标准 JWT 签名与声明核验，产出必须经 `Untrusted<T>::validate` 脱污后方可入核。 |
| 21 | `proptest = "1.5"` | 属性与收缩测试 | Workspace `dev-dependencies` | Dev / Test | 结构化用例生成与极小反例收缩引擎，严禁进入发布构建依赖树。 |

> **依赖隔离红线重申**：Tier 0 独立核验器 `gift-verifier` **MUST NOT** 启用 `sota-wheels` 中的非 TCB 依赖（仅允许 `syn`、`sha2`、`blake3`）；Tier 1 `gift-client-wasm` **MUST** 保持零外部依赖，确保 `--profile gift-wasm-client` 产物严格 `< 16 KiB`。

### 3.2 Zone C 宿主适配器 Panic 隔离与污点净化契约

所有落位于 Tier 3（Zone C）的外部生态轮子（含第 15–20 项异步网络/存储/TLS/认证 Crate 及任意外部 C/Zig/Rust/GPU FFI 后端）**MUST** 经由编译期门禁（[`zone_c_ffi_gate.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/analysis/security/zone_c_ffi_gate.rs)）与运行期防火墙（[`zone_c_firewall.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-security/src/zone_c_firewall.rs)）双层隔离，满足以下四项刚性契约：

#### 1. 静态跨区准入与零裸指针门禁（`HostAdapterContract`）

`zone_c_ffi_gate.rs` 在 Stage 3 THIR 对每份 `HostAdapterContract` 执行静态核验，任何违规立即发射规范诊断码并阻断代码生成：

| 违规枚举（`ZoneCViolation`） | 规范诊断码 | 触发条件与阻断规则 |
| :--- | :--- | :--- |
| `DirectZoneAToFfi` | `E-ZON-FFI-IN-ZONE-A` | `ZoneACoreM0` 尝试直接调用任何外部 FFI 或 Zone C 宿主适配器。 |
| `DirectZoneBToFfi` | `E-ZON-FFI-IN-ZONE-B` | `ZoneBDistM2` 未经受控效应端口尝试直接调用 Zone C 宿主适配器。 |
| `UnsanitizedIngressTaint` | `E-TYP-UNTRUSTED-BYPASS` | 存在 `TaintState::TaintedIngress` 入参但适配器未声明边界净化器（`has_sanitizer == false`）。 |
| `UncontainedPanicBoundary` | `E-TCB-PANIC-UNCONTAINED` | 宿主适配器未声明确定性 `catch_unwind` Panic 隔离边界（`panic_contained == false`）。 |
| `RawPointerInSurfaceAbi` | `E-TYP-HOST-LEAK` | 表层 ABI 暴露裸指针（`*const` / `*mut`）或标记 `uses_raw_ptr == true`。 |
| `ForbiddenUnsafeBlock` | `E-ZON-FORBIDDEN-UNSAFE` | 契约或表层生成代码中出现非法 `unsafe` 块或 `unsafe` ABI 词元。 |

#### 2. 确定性 Panic 隔离与脱敏分类（Panic Containment）

1. **强制展开截断**：所有跨 Zone C 边界的宿主调用（覆盖 `NativeBackendKind` 的 `RustCrate`、`CFfi`、`ZigFfi`、`InlineAsm`、`CudaKernel` 五类后端）**MUST** 包裹于 `std::panic::catch_unwind(AssertUnwindSafe(...))` 防火墙之内，禁止任何外部 Crate 的 `panic!` 跨边界展开至 `core_m0` 或 `dist_m2` 调用栈。
2. **脱敏载荷归约**：防火墙 **MUST NOT** 将外部 panic 的原始动态字符串（`&str` / `String`）透传至上游状态机或外部日志，以防止外部库在格式化断言消息时意外泄露 `Secret<T>` 机密。所有捕获载荷必须收敛映射为封闭枚举 `PanicKind`（`AssertionFailed`、`IndexOutOfBounds`、`ArithmeticOverflow`、`ExplicitPanic`、`ForeignAbort`、`UnknownNonStringPayload`）并封装为定长无堆结构体：
   - `HostPanicErr { adapter_id: u32, op_id: u32, span_id: u64, backend: NativeBackendKind, panic_kind: PanicKind }`
3. **统一失败代数类型**：Panic、超时、燃料耗尽、污点拒绝与适配器业务错误统一收敛为 `HostFailure` 枚举（`Panic`、`Timeout`、`FuelExhausted`、`TaintRejected`、`AdapterError`），供上层效应处理器以确定性代数方式处理。

#### 3. 污点隔离与单向类型见证净化（Ingress Taint Quarantine）

1. **强制污点封装**：Zone C 宿主适配器返回的任意数据 **MUST** 封装于私有内部字段的 `Untrusted<T> { inner, origin, taint_id }` 容器中；`Untrusted<T>` 不提供无条件解包方法，在类型系统层面阻断外部字节流直接进入核心状态机。
2. **唯一合法脱污通道**：消费方 **MUST** 调用 `Untrusted::validate<F, E>(self, validator: F) -> Result<Validated<T>, E>` 执行显式边界校验（长度上界、字符集、数值区间、签名/schema 校验），仅校验通过后方可构造密封类型 `Validated<T>`。
3. **分区入核见证（Zero Contamination）**：仅 `Validated<T>` 允许调用 `into_core_m0() -> CoreM0Ingress<T>` 或 `into_dist_m2() -> DistM2Ingress<T>` 生成分区准入见证；`core_m0` 与 `dist_m2` 入口仅接受对应见证类型，从而在编译期与运行期同时保证 Zone C 外部生态的异常、非确定性及未校验输入对核心计算层的零污染。
