# Gift 终态 Rust-0 零开销代码生成标准与 9 遍优化管线规范（`RUST0_MASTERPIECE_CODEGEN_STANDARD`）

- **文档标识**：`GIFT-ARCH-RUST0-CODEGEN-STD-2026` · **Version `v1.0.0-rc1`**
- **信息架构定位**：正交四层信息架构中的**工程实现蓝图（`docs/architecture/`）** —— 规范 Gift 单主干编译器 Stage 6A 终态 9 遍 Rust-0 代码生成优化管线在 [`spine_driver.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/stages/spine_driver/mod.rs) 中的编排拓扑、各遍输入输出不变量、16 条 Clippy Pedantic 与 `rustc -D warnings` 终态输出契约，以及与 Wall 2 独立核验器的双层闭环边界。
- **遵循标准**：ISO/IEC/IEEE 42010:2022、RFC 2119 / RFC 8174（`MUST`、`MUST NOT`、`SHALL`、`SHOULD`、`MAY`）
- **SSOT 权威交叉索引**：
  - **50 维正交完备性矩阵**：[`COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md`](./COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md)
  - **编译器复杂度、代码生成质量与生态轮子规范**：[`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](./COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md)
  - **端到端成品代码对照指南**：[`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](../guides/FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md)
  - **单主干编译器架构与 Wall 2 宪法**：[`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) · [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](../spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)
  - **诚实边界与九条人类意图红线（`SPEC-HB-01`）**：[`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](../spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md)
  - **Rust 代码质量可判定性与三级机械化分诊标准**：[`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](./RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md)
  - **核心驱动与静态门禁源码**：[`spine_driver.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/stages/spine_driver/mod.rs) · [`p1_rust0_pass.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/passes/rust0_pass/mod.rs) · [`check_rust0_codegen_quality.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_rust0_codegen_quality.py)

## 1. 范围、设计原则与管线定位

本标准定义 Gift P-1 22 词零重载表层源码经由 Stage 1–5 静态类型/效应推导、MVS-2A 非词法生命周期检查、Maranget 决策树编译及 Stage 5 Wall 2 证明核验后，进入 **Stage 6A 终态 Rust-0 代码生成管线**的完整工程契约。

1. **安全子集零妥协**：所有生成代码 **MUST** 严格落位于 `#![forbid(unsafe_code)]` 的 Rust 2024 安全子集内，严禁通过 `unsafe`、`core::mem::transmute` 或未检查裸指针换取微基准增益。
2. **零告警与零抑制红线**：默认编译产出的每个目标模块与自包含 Crate **MUST** 在 `rustc --edition 2024 -C opt-level=3 -D warnings` 与 `clippy::pedantic` 下原生零告警通过，严禁注入任何 `#[allow(...)]` 或 `#![allow(...)]` 抑制属性。
3. **逐字节确定性**：全部 9 遍优化与发射器 **MUST NOT** 引入 `HashMap`、`HashSet`、`RandomState` 或墙钟时间戳，所有符号表、类型映射与模块输出均采用确定性 `BTreeMap` / `BTreeSet` 与词典序遍历。
4. **失效封闭（Fail-Closed）**：若任一优化前提（如 Wall 2 `VerifiedRange` 区间证书、栈帧 16 KiB 上界、常量求值纯度）无法静态证成，对应遍 **MUST** 回退至安全受检形态或发射 `E-CGN-P1-*` 规范诊断阻断产出，不得依赖启发式假设省略运行期保护。

## 2. 9 遍终态 Rust-0 代码生成管线（`spine_driver.rs` 编排拓扑）

Stage 6A 终态管线由 **9 个职责正交、顺序确定的编译遍**组成，统一由 [`spine_driver.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/stages/spine_driver/mod.rs) 在默认热路径中串联执行，承接 Stage 5 产出的 `VerifiedProofErasedMir` 与 `P1ErasureAndLayoutPlan`：

```text
[Stage 5: VerifiedProofErasedMir + Wall 2 VerifiedRange + P1ErasureAndLayoutPlan]
        |
        v
  Pass 1: p1_rust0_borrow_elision       (借用优先签名重写与冗余拷贝消除)
        |
        v
  Pass 2: p1_rust0_branchless_arith     (Wall 2 证明驱动无分支算术与位宽降级)
        |
        v
  Pass 3: p1_rust0_iter_fusion_emit     (零中间 Vec 迭代器流式融合发射)
        |
        v
  Pass 4: p1_rust0_match_niche_emit     (Maranget 决策树、#[repr(u8)] 与 NonZero* 空位优化)
        |
        v
  Pass 5: p1_rust0_zero_heap_types      (全 8 类零堆物理表示与零填充对齐布局发射)
        |
        v
  Pass 6: p1_rust0_const_eval_emit      (纯函数 const fn 提升与静态常量折叠发射)
        |
        v
  Pass 7: p1_rust0_error_ergonomics     (#![no_std] core::error::Error 紧凑错误枚举与 #[cold] 路径)
        |
        v
  Pass 8: p1_rust0_clippy_pedantic_gate (16 条 Clippy Pedantic + -D warnings 终态硬门禁)
        |
        v
  Pass 9: p1_rust0_crate_emitter        (自包含 Rust 2024 Crate 打包、Profile 锁定与 GFTSPAN1 追溯)
        |
        v
[Stage 6B / Wall 2: 独立 gift-verifier AST 复核 & 可复现 Rust 2024 Crate 产物]
```

> **编排顺序说明**：`p1_rust0_clippy_pedantic_gate` 作为不可旁路的终态代码质量门禁，在全部 7 项语义/表示/常量/错误降级遍（Pass 1–7）完成源码合成之后、`p1_rust0_crate_emitter` 落盘打包之前执行；`spine_driver.rs` 在门禁返回任一违规时立即中止构建并返回结构化 `UnifiedDiagnostic`。

### 2.1 9 遍管线职责与不变量总表

| 序号 | 遍模块标识 | 所属子阶段 | 机械化分级（委托 [`§2.4`](./RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md)） | 核心变换与生成职责 | 强制不变量（RFC 2119） |
| :-: | :--- | :---: | :---: | :--- | :--- |
| **1** | `p1_rust0_borrow_elision` | Stage 6A-1 | `AUTO_MECHANIZE`（私有） / `GATED_MECHANIZE`（导出边界） | 分析 MVS-2A 只读形参与值传递大小，将未变异非 `Copy` 形参降级为借用签名（`String` → `&str`、`Vec<T>` → `&[T]`、`T` → `&T`），对小体量纯值记录自动派生 `Copy` 并剪除死 `.clone()`。 | **MUST** 保持参数生命周期与调用点语义严格等价；热路径 **MUST NOT** 残留无副作用的 `.clone()` 或 `.to_owned()`，且不得破坏公开签名稳定（`HIR-08`）。 |
| **2** | `p1_rust0_branchless_arith` | Stage 6A-2 | `GATED_MECHANIZE` | 消费 Stage 5 Wall 2 `VerifiedRange` 证书，经无损 `i128` 区间算术判定不溢出后，将受检算术降级为无分支 `wrapping_add` / `wrapping_sub` / `wrapping_mul` 并附内联 `proof_cert_id` 注释；对分支条件选择执行无分支化降级。 | 仅当静态区间闭合证明无溢出时 **SHALL** 擦除检查；缺乏证书或边界不可证时 **MUST** 失效封闭保留 `checked_*` 或 `saturating_*`，且 **MUST NOT** 引入 `unsafe`。 |
| **3** | `p1_rust0_iter_fusion_emit` | Stage 6A-3 | `AUTO_MECHANIZE` | 将 `filter`、`map`、`fold`、`zip` 与管道 `|>` 组合融合为单遍惰性迭代器链或紧致循环，同时在窥孔清理阶段消除 `.collect::<Vec<_>>().into_iter()` 与冗余 `.iter().cloned()`。 | 管道中间阶段 **MUST NOT** 分配临时 `Vec`；集合转换额外空间复杂度 **MUST** 由 $O(kN)$ 收敛至 $O(1)$；热路径 **MUST NOT** 退化为 `.iter().find(`，且不得静默改写失败点可见性（`HIR-07`）。 |
| **4** | `p1_rust0_match_niche_emit` | Stage 6A-4 | `AUTO_MECHANIZE`（决策树） / `GATED_MECHANIZE`（`NonZero*`） | 将 Maranget 最优决策树降级为无回溯 `match` 或单臂 `matches!(...)`；对无载荷枚举标注 `#[repr(u8)]`；对静态证成非零区间类型在满足 `HIR-08` 前提下映射 `core::num::NonZero*` 以触发 `Option<T>` 空位优化。 | 枚举判别式布局 **MUST** 最小化（无载荷 `<= 256` 变体强制 `#[repr(u8)]`）；模式分支 **MUST** 100% 穷尽且零死分支、零 `unreachable!()` 占位。 |
| **5** | `p1_rust0_zero_heap_types` | Stage 6A-5 | `AUTO_MECHANIZE`（私有零填充） / `GATED_MECHANIZE`（对齐与亲和打包） | 依据全 8 类物理表示选型表发射零堆或最小堆类型：`#[repr(transparent)]` 量纲新类型、`BoundedStr<N>`（`<= 24B`）、`ScaledI64` 定点十进制、`SmallLinearMap<K, V, N>`（`N <= 16`）、自然对齐降序零填充私有 `record`、显式 `design` 状态机根及 Zone B 环边 `Box<T>`。 | Zone A 类型与状态转移 **MUST** 严格零堆分配且静态栈帧 `<= 16,384` 字节；私有记录按自然对齐降序重排，公开 ABI 与访问模式受 `§2.3` 红线硬约束。 |
| **6** | `p1_rust0_const_eval_emit` | Stage 6A-6 | `GATED_MECHANIZE` | 对静态判定为纯函数、无堆分配、无外部效应且仅含 `const`-兼容运算的私有内部函数或显式声明 `const` 的公开接口提升为 `const fn`；将编译期可折叠表达式与不可变表提升为 `const` 与 `&'static str`。 | 仅对满足 Rust 2024 `const fn` 规则且不违反 `HIR-08` 公开 SemVer 稳定性的纯函数 **SHALL** 施加 `const` 修饰，**MUST NOT** 对公开 API 静默施加 `pub const fn` 或产生非法常量求值错误。 |
| **7** | `p1_rust0_error_ergonomics` | Stage 6A-7 | `AUTO_MECHANIZE` | 为领域错误与效应失败通道生成紧凑的 `#![no_std]` 兼容错误枚举（默认 `#[repr(u8)]` 或定长无堆变体），自动派生 `Debug`/`Clone`/`Copy`/`PartialEq`/`Eq`，实现 `core::fmt::Display` 与 `core::error::Error` 及零分配 `From` 转换。 | 所有错误构造器与拒绝分支 **MUST** 标注 `#[cold]`；错误类型实现 **MUST** 仅依赖 `core`（兼容 `#![no_std]`），严禁使用 `format!` 构造动态错误字符串或隐藏失败点（`HIR-07`）。 |
| **8** | `p1_rust0_clippy_pedantic_gate` | Stage 6A-Post | `AUTO_MECHANIZE` | 在剥离注释与字符串字面量后的源码视图上执行全部 **16 条** Clippy Pedantic 与 `rustc -D warnings` 终态契约审查，替代早期 9 项基础不变量成为发布前强制阻断闸门。 | 16 条契约 **MUST** 全部通过（`16/16`）；任一违规 **MUST** 阻断产出并返回精确 `E-CGN-P1-*` 错误码与行列定位。 |
| **9** | `p1_rust0_crate_emitter` | Stage 6A-Emit | `AUTO_MECHANIZE` | 将通过门禁的模块源码、确定性 `Cargo.toml`（Rust 2024、`opt-level = 3`、`lto = "fat"`、`codegen-units = 1`）、`#![no_std]` 特性开关、`GFTSPAN1` 源码映射与 Wall 2 摘要清单确定性写入输出目录。 | 生成 Crate **MUST** 满足排列无关的逐字节可复现性，且在目标机离线编译时零外部未锁定依赖泄漏。 |

### 2.2 各遍与既有核心架构规范的协同关系

- **与全 8 类物理选型及 50 维完备性矩阵的映射**：Pass 1–5 直接落地 [`COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md`](./COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md) 中的维度 `#1`（全 8 类物理选型）、`#2`（迭代器融合与闭包最小捕获）、`#15–#18`（缓存行对齐、SoA 与 16 KiB 栈上界）以及 `#19–#20`（单态化与递归 ADT SCC 装箱）。
- **与编译器复杂度与代码生成质量的映射**：全部 9 遍均严格遵守 [`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](./COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) 第 1.2 节 $O(N \log N)$ 时间 / $O(N)$ 空间复杂度上界与第 2 节 8 项运行期质量门禁（`10,000 bps`）。
- **端到端代码对照**：三类典型业务场景（Zone A 金融双式清结算、Zone B 弹性订单状态机、高吞吐流式管道）的 Gift P-1 源码与生成 Rust 2024 成品对照见 [`FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md`](../guides/FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md)。

### 2.3 9 遍管线的意图红线与越界阻断边界（委托 SSOT）

全部 9 遍代码生成均严格服从 [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](./RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) `§2.4` 三级机械化分诊标准、`§2.5` 编程范式/GoF 模式/架构风格确定性三分类及 [`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](../spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md) `§6` 九条人类意图红线（`HIR-01`–`HIR-09`，不复写主表）。针对 Rust-0 发射器最易发生越界机械化的四类高风险变换，本标准确立以下刚性禁令：

1. **禁止盲目 `align(64)` 填充（`HIR-06` / `HIR-08`）**：Pass 5 **MUST NOT** 对一般 `record`、值对象或公开 `#[repr(C)]` ABI 结构体盲目施加 `#[repr(C, align(64))]` 或 128B 填充；64B 缓存行对齐仅限显式声明的 `design` 状态机根或满足 `gift.toml [limits.rust0_mechanization]` 与 PGO `#28` 门禁的私有热点类型。
2. **禁止全量盲目 `#[inline]`（`EXPLICIT_HUMAN_CHOICE_OR_LLVM` · `DEL-01`/`DEL-08`）**：Pass 1 与 Pass 8 **MUST NOT** 对任意函数批量施加无差别 `#[inline]` 或 `#[inline(always)]` 覆盖 LLVM 内联代价模型；仅明确界定的极短无分支纯辅助函数与热点 `step_in_place` 入口点可按门禁标注，其余内联决策全权委派 `rustc`/LLVM。
3. **禁止静默提升 `pub const fn`（`HIR-08`）**：Pass 6 **MUST NOT** 对未显式声明 `const` 契约的公开导出 `pub`/`port` 函数静默添加 `pub const fn`（避免形成不可逆的 SemVer 破坏性锁死）；自动 `const fn` 提升严格限定于模块私有内部纯函数。
4. **禁止静默 `AoS → SoA` 与 SIMD 分块重写（`HIR-06` / `HIR-07`）**：Pass 3 与 Pass 5 **MUST NOT** 在无显式人类布局声明或 PGO 门禁授权时，静默将集合/结构体由 `AoS` 转置为 `SoA`、插入改变访问局部性的 SIMD 手工分块，或为追求吞吐而吞并、重排源码中的可观测失败点（`HIR-07`）。

### 2.4 生成态 Rust 架构组织合成器（`codegen/arch/` 六大机制）

在 Pass 1–9 完成指令级与表示级代码生成之外，生成态 Rust 2024 工程的模块分层、类型边界与演进兼容性由 `crates/gift-v1-frontend/src/codegen/arch/` 下的六大架构组织机制统一合成，本标准不复写机制明细表，全部规范定义与配置门禁委托以下唯一真源：

- **六大机制权威清单与确定性分类**：唯一归属 [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](./RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) `§2.5`（覆盖 `topology_planner.rs`、`parse_dont_validate.rs`、`typestate_synth.rs`、`dispatch_synth.rs`、`semver_evolution.rs`、`macro_skeletons.rs`）。
- **配置开关与失效封闭门禁**：所有可调架构合成参数唯一收口于项目级 `gift.toml [limits.rust0_architecture]`（对应 `Rust0ArchitectureLimits`），并强制服从 [`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](../spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md) `§6` 九条人类意图红线（`HIR-01`–`HIR-09`）及本标准 `§3` 全部 16 条 Clippy Pedantic 终态契约（`R01`–`R16`）。

## 3. 16 条 Clippy Pedantic 与 `rustc -D warnings` 终态输出契约

`p1_rust0_clippy_pedantic_gate` 在 [`spine_driver.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/stages/spine_driver/mod.rs) 中作为不可旁路的 Stage 6A-Post 门禁运行，强制验证生成的 Rust-0 源码满足以下 **16 条硬契约（`R01`–`R16`）**。全部规则在 `rustc --edition 2024 -C opt-level=3 -D warnings` 与 `cargo clippy -- -W clippy::pedantic -D warnings` 语义下保持一致：

| 规则编号 | 契约维度 | RFC 2119 强制要求 | 责任遍 | 违规诊断码 | 机械核验方式 |
| :-: | :--- | :--- | :--- | :--- | :--- |
| **R01** | **Crate 级禁不安全头** | 每个生成模块/Crate 顶部 **MUST** 声明 `#![forbid(unsafe_code)]`。 | `p1_rust0_crate_emitter` | `E-CGN-P1-UNSAFE` | 源码头部属性精确匹配。 |
| **R02** | **全文零 `unsafe` 词元** | 剥离注释与字面量后，生成代码 **MUST NOT** 包含任何 `unsafe` 关键字（含块、函数、trait 与 impl）。 | 全管线 / `p1_rust0_clippy_pedantic_gate` | `E-CGN-P1-UNSAFE-BLOCK` | 词边界精确扫描（`has_word("unsafe")`）。 |
| **R03** | **零告警豁免属性** | 生成代码 **MUST NOT** 出现任何 `#[allow(...)]` 或 `#![allow(...)]` 告警抑制属性。 | `p1_rust0_clippy_pedantic_gate` | `E-CGN-P1-SUPPRESSED-WARNING` | 属性词元扫描（含内外部属性）。 |
| **R04** | **零 Panic 解包调用** | 生成代码 **MUST NOT** 包含 `.unwrap()`、`.expect(...)` 或隐式越界下标解包。 | `p1_rust0_error_ergonomics` | `E-CGN-P1-UNWRAP-PANIC` | 调用点扫描（`.unwrap(` / `.expect(`）。 |
| **R05** | **零未完成与崩溃桩** | 生成代码 **MUST NOT** 包含 `todo!(`、`unimplemented!(`、`panic!(` 或 `unreachable!(` 占位宏。 | 全管线 / `p1_rust0_match_niche_emit` | `E-CGN-P1-INCOMPLETE-STUB` | 宏调用词元扫描。 |
| **R06** | **零 `transmute` 强转** | 生成代码 **MUST NOT** 引用 `transmute` 或裸指针转换原语。 | `p1_rust0_zero_heap_types` | `E-CGN-P1-TRANSMUTE` | 词边界精确扫描（`has_word("transmute")`）。 |
| **R07** | **零非确定性哈希集合** | 生成代码 **MUST NOT** 使用 `HashMap`、`HashSet` 或 `RandomState`，有序关联容器 **MUST** 使用 `SmallLinearMap` 或 `BTreeMap`/`BTreeSet`。 | `p1_rust0_zero_heap_types` | `E-CGN-P1-NONDET-HASH` | 词边界扫描（`HashMap` / `HashSet` / `RandomState`）。 |
| **R08** | **零中间 `Vec` 堆分配** | 流式管道与迭代器降级 **MUST NOT** 产生 `.collect::<Vec<_>>().into_iter()` 等中间 `Vec` 分配或 Zone A 热路径堆构造。 | `p1_rust0_iter_fusion_emit` | `E-CGN-P1-INTERMEDIATE-VEC` | 迭代链模式匹配与 Zone A 堆原语扫描。 |
| **R09** | **零线性扫描退化** | 生成代码热路径 **MUST NOT** 包含 `.iter().find(` 无界线性扫描。 | `p1_rust0_iter_fusion_emit` | `E-CGN-P1-LINEAR-SCAN` | 方法链模式扫描（`.iter().find(`）。 |
| **R10** | **借用优先与零冗余克隆** | 非变异引用参数 **MUST** 采用 `&str` / `&[T]` / `&T` 借用签名，**MUST NOT** 残留 `.iter().cloned()` 对 `Copy` 元素的冗余克隆或无意义 `.clone()`。 | `p1_rust0_borrow_elision` | `E-CGN-P1-REDUNDANT-CLONE` | 签名与方法链静态模式核验。 |
| **R11** | **`#[repr(u8)]` 与 `NonZero*` 空位优化** | 无载荷枚举 **MUST** 标注 `#[repr(u8)]`；静态证成非零区间字段 **SHOULD** 映射至 `core::num::NonZero*` 以启用 `Option` 空位优化。 | `p1_rust0_match_niche_emit` | `E-CGN-P1-ENUM-REPR` | 枚举属性检查与非零类型发射核验。 |
| **R12** | **零填充与零开销量纲布局** | `unit` 新类型 **MUST** 标注 `#[repr(transparent)]`；`design` 状态机结构体 **MUST** 标注 `#[repr(C, align(64))]`；`record` 字段按对齐降序排列。 | `p1_rust0_zero_heap_types` | `E-CGN-P1-LAYOUT-CONTRACT` | 结构体属性与字段对齐单调性核验。 |
| **R13** | **`const fn` 常量求值提升** | 满足纯度与 `const`-兼容条件的构造器与纯辅助函数 **SHALL** 提升为 `pub const fn`，消除运行期常量初始化开销。 | `p1_rust0_const_eval_emit` | `E-CGN-P1-CONST-FN-MISSED` | 纯函数签名 `const fn` 覆盖率与合法性核验。 |
| **R14** | **`core::error::Error` `#![no_std]` 错误枚举** | 领域错误枚举 **MUST** 实现 `core::fmt::Display` 与 `core::error::Error`（不依赖 `std::error::Error`），且错误构造与拒绝路径 **MUST** 标注 `#[cold]`。 | `p1_rust0_error_ergonomics` | `E-CGN-P1-ERROR-NOSTD` | `impl core::error::Error`、`#![no_std]` 兼容与 `#[cold]` 标注核验。 |
| **R15** | **`#[must_use]`、`impl Default` 与内联分级** | 所有纯函数、构造器与 `Result` 返回函数 **MUST** 标注 `#[must_use]`；具备无参 `new()` 的类型 **MUST** 配对 `impl Default`（消除 `clippy::new_without_default`）；短小纯函数标 `#[inline]`、热路径 `step_in_place` 标 `#[inline(always)]`。 | `p1_rust0_borrow_elision` / `p1_rust0_clippy_pedantic_gate` | `E-CGN-P1-PEDANTIC-ATTR` | 函数/结构体属性与 `new()`/`Default` 配对检查。 |
| **R16** | **定界符平衡与规范排版卫生** | 输出源码 **MUST** 满足 `()`/`[]`/`{}` 严格平衡、零行尾空白、无连续空行堆积，且具备 `[profile.release]`（`opt-level = 3`、`lto = "fat"`、`codegen-units = 1`）。 | `p1_rust0_clippy_pedantic_gate` / `p1_rust0_crate_emitter` | `E-CGN-P1-UNBALANCED-RUST` | 栈式括号匹配、空白规范与清单字段校验。 |

## 4. Wall 2 核验闭环、诚实工程边界与本地复核命令

### 4.1 静态门禁与实机编译的分层互补

1. **双层防线**：`p1_rust0_clippy_pedantic_gate` 负责在代码生成侧即时阻断 16 条契约违规；独立可信计算基 [`gift-verifier`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-verifier/src/rust0_ast_verifier.rs) 在编译完成后基于受限 `syn` 解析器独立复核生成 `Rust-0` AST，二者互不信任、失效封闭。
2. **诚实边界声明**：仓内零外部依赖的 Python 静态门禁（[`scripts/check_rust0_codegen_quality.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_rust0_codegen_quality.py) 等 8 项静态门禁）用于高速阻断结构、接线、确定性与文本契约退化，**不能替代**目标主机上的实机 `rustc`、`clippy::pedantic` 与 Lean 4.36.0 定理编译校验。

### 4.2 本地实机复核命令

```bash
# 1. 运行仓库静态 Rust-0 代码生成质量门禁（Gate 6）与 SSOT 卫生检查（Gate 5）
python3 scripts/check_rust0_codegen_quality.py
python3 scripts/check_ssot.py

# 2. 在具备 Rust 2024 工具链的本地主机运行全工作区单测与 Clippy 零告警核验
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -W clippy::pedantic -D warnings

# 3. 对单个生成的 Rust-0 产物执行实机 rustc -O3 -D warnings 编译复核
rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings <generated_module>.rs
```
