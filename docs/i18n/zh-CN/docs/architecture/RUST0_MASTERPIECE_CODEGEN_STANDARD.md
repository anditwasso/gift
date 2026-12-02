> **语言**: [English](../../../../architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md) | **简体中文**

# Gift 终态 Rust-0 零开销代码生成与 3-Zone 可弹射标准（Rust-0 Codegen Standard）

> **Normative Plane 3 Architecture Specification** (`GIFT-ARCH-RUST0-CODEGEN-STD-2026` · `v0.2.0` 27-Crate Workspace · ISO 42010 / RFC 2119) — Specifies `crates/gift-codegen/src/rust0_masterpiece.rs` 9-pass Rust-0 lowering, `'a`-free borrow elimination, the **`R01`–`R16` + `ZA01`–`ZC02` `10,000 bps` audit contract**, and 3-zone acyclic workspace ejection (`giftc eject`). Paired with [Clean Spec §05](../../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md), [`MULTI_TARGET_CODEGEN_STANDARD.md`](MULTI_TARGET_CODEGEN_STANDARD.md), [`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md), [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md), [`docs/domains/README.md`](../domains/README.md), [`Gift65`](../../../../../proofs/lean4/Gift/Integration/Gift65_Rust0SpeedPareto.lean), and [`range_cert.rs`](../../../../../crates/gift-verify/src/range_cert.rs).

## 1. 设计原则与四条不可妥协红线

Gift Clean Spec v1.0（21 词表面语法，覆盖 [`D01`–`D10` 全部 10 大行业域](../domains/README.md) 且 `+0` 全局关键词）经 `gift-syntax` → `gift-ir`（128-bit `UpqModule` + 优化管线）→ `gift-typeck` / `gift-mem` / `gift-effect` / `gift-verify` 后，经 `emit_single_crate_rust0`（`--target rust0`）或 `emit_masterpiece_rust0`（`giftc eject`）发射为人类可读且可直接用原生 `rustc` 编译的 Rust 2024 代码：

1. **安全子集零妥协**：所有生成模块与工作区根目录 **MUST** 声明 `#![forbid(unsafe_code)]`，禁止 `unsafe`、裸指针强转或 `core::mem::transmute`。
2. **零告警与零抑制属性**：生成的 Rust 2024 代码 **MUST NOT** 插入 `#[allow(...)]` 或 `#![allow(...)]` 告警豁免，在 `rustc --edition 2024 -C opt-level=3 -D warnings` 下原生通过。
3. **逐字节确定性**：代码生成器与审计器 **MUST NOT** 使用 `HashMap`/`HashSet`/`RandomState` 或墙钟时间；所有符号映射与文件树按 `BTreeMap` / `BTreeSet` 字典序输出。
4. **失效封闭（Fail-Closed）算术擦除**：仅当 [`crates/gift-verify/src/range_cert.rs`](../../../../../crates/gift-verify/src/range_cert.rs) 提供的 `VerifiedRange` 经无损 `i128` 区间算术静态证成不溢出时，才可省略检查路径；欠约束时 **MUST** 回退至安全受检算术。

## 2. 终态 9 遍 Rust-0 代码生成与 `'a`-Free 消除

### 2.1 9 遍发射与审计管线（`rust0_masterpiece.rs` + 上游 `gift-ir` / `gift-verify`）

下图是发射设计中的职责分解。各项能力的实际调用、质量审计和独立验真范围见[当前入口与证据](#rust0-evidence-boundary)。

```text
[UpqModule + optimizer + compiler-derived range records]
        |
        +--> Pass 1: Borrow Elision & Ownership Moves (MVS-2A -> &T / &str / &[T] / Copy / move)
        +--> Pass 2: Range-based arithmetic emission (i128 range -> checked or wrapping operation)
        +--> Pass 3: Zero-Intermediate-Vec Iterator & Pipeline Fusion
        +--> Pass 4: Exhaustive Pattern, #[repr(u8)] & NonZero* Niche Lowering
        +--> Pass 5: Zero-Heap Zone A Types, Descending-Alignment Zero-Pad Structs & #[repr(transparent)] unit
        +--> Pass 6: Gated const fn Promotion (private pure fns or explicitly const public contracts; HIR-08 safe)
        +--> Pass 7: #![no_std] Compact Error Enums + #[cold] Rejection Paths (preserving HIR-07 failure visibility)
        +--> Pass 8: audit_rust0_masterpiece / audit_rust0_for_zone (16 Base + 7 Zone Rules, 10,000 bps Gate)
        +--> Pass 9: Deterministic 3-Zone Workspace Emission (core_domain / app_workflow / host_runtime + Cargo.toml)
```

### 2.2 五类底层借用陷阱的自动消除与零 `'a` 哲学

Gift 表层不暴露 `'a` 生命周期参数（由 MVS-2A 值/仿射语义承接），同时通过结构化发射消除直接翻译到 Rust 时常见的五类借用陷阱：
- **多输入返回消歧**：对需返回局部视图的辅助模式收敛为值语义、切片视图或静态句柄，保证核心领域与持久化边界零 `'a` 泄漏；
- **ANF 求值序提升**：避免同一路径的读写借用重叠（先求值只读子表达式，再进入可变接收者）；
- **不交字段投影**：静态不交字段采用显式模式拆借而非整结构体独占可变借用；
- **零自引用结构**：使用索引句柄或相对偏移视图代替同一聚合根内的自引用指针，保持结构自由可移动（`Unpin`）；
- **`PersistedCps` `'static` 边界**：跨挂起状态帧严格保持拥有值字段，确保状态帧可确定性持久化与恢复。

### 2.3 `giftc eject` 三区无环工作区拓扑 & 意图红线

执行 `giftc eject <file.gift> [-o <dir>]`（含可选 Tier 3 Zone C 轮子注入开关）时，编译器生成三区 Cargo 工作区。以下描述其依赖设计，检查边界见[当前入口与证据](#rust0-evidence-boundary)。
- **`core_domain/`（Zone A）**：`#![no_std]` + `#![forbid(unsafe_code)]`，零外部依赖，承接纯领域类型、不变量与算术核；
- **`app_workflow/`（Zone B）**：单向依赖 `core_domain`，承接 `Outcome4` 状态编排与托管工作流；
- **`host_runtime/`（Zone C）**：单向依赖 `app_workflow` / `core_domain`，接入 6 层运行时隔离边界（[`SECURITY_AND_THREAT_MODEL.md`](../reference/SECURITY_AND_THREAT_MODEL.md)）并隔离宿主 I/O、FFI 与按效应裁剪的 Tier 3 外部依赖（启用 Zone C 轮子注入时经 [`crates/gift-codegen/src/sota_wheels_synth.rs`](../../../../../crates/gift-codegen/src/sota_wheels_synth.rs) 从 [21/21 Zone C 轮子权威矩阵](COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) 按效应写入 `host_runtime/Cargo.toml`）。

所有 9 遍变换强制受 [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) 确立的三级机械化分诊与九条人类意图红线（`HIR-01`–`HIR-09`）约束：严禁盲目 `align(64)` 膨胀（`HIR-06`）、严禁吞并可观测失败点（`HIR-07`）、严禁静默提升公开导出函数为 `pub const fn`（`HIR-08`）。

## 3. 16 条 Clippy Pedantic 与 `rustc -D warnings` 终态输出契约

`audit_rust0_masterpiece` 对传入的 Rust 源码执行 [`AUDIT_RULES`](../../../../../crates/gift-codegen/src/rust0/mod.rs)（`R01`–`R16`），`audit_rust0_for_zone` 在其基础上按三区隔离档案追加 `ZONE_A_RULES`（`ZA01`–`ZA03`）、`ZONE_B_RULES`（`ZB01`–`ZB02`）或 `ZONE_C_RULES`（`ZC01`–`ZC02`）并报告规则违规。入口决定传入哪些文件。

<a id="rust0-audit-rules"></a>

| 规则编号 | 诊断码（`rust0_masterpiece.rs`） | 契约维度与 RFC 2119 强制要求 |
| :-: | :--- | :--- |
| **`R01`** | `E-CGN-P1-UNSAFE` | 生成模块与 Crate 根 **MUST** 声明 `#![forbid(unsafe_code)]`。 |
| **`R02`** | `E-CGN-P1-UNSAFE-BLOCK` | 输出代码 **MUST NOT** 包含任何 `unsafe` 词元。 |
| **`R03`** | `E-CGN-P1-SUPPRESSED-WARNING` | 输出代码 **MUST NOT** 包含 `#[allow(...)]` 或 `#![allow(...)]`。 |
| **`R04`** | `E-CGN-P1-UNWRAP-PANIC` | 输出代码 **MUST NOT** 包含 `.unwrap(` 或 `.expect(`。 |
| **`R05`** | `E-CGN-P1-INCOMPLETE-STUB` | 输出代码 **MUST NOT** 包含 `todo!(`、`unimplemented!(`、`panic!(` 或 `unreachable!(`。 |
| **`R06`** | `E-CGN-P1-TRANSMUTE` | 输出代码 **MUST NOT** 包含 `transmute` 或动态分发 `dyn` 词元。 |
| **`R07`** | `E-CGN-P1-NONDET-HASH` | 输出代码 **MUST NOT** 引用 `HashMap`、`HashSet` 或 `RandomState`。 |
| **`R08`** | `E-CGN-P1-INTERMEDIATE-VEC` | 迭代器管道 **MUST NOT** 残留 `.collect::<Vec<` 中间堆分配。 |
| **`R09`** | `E-CGN-P1-LINEAR-SCAN` | 热路径 **MUST NOT** 残留 `.iter().find(` 无界线性扫描。 |
| **`R10`** | `E-CGN-P1-REDUNDANT-CLONE` | 只读参数优先借用，**MUST NOT** 生成 `.iter().cloned()`。 |
| **`R11`** | `E-CGN-P1-ENUM-REPR` | 无载荷枚举 **MUST** 携带 `#[repr(u8)]` 表示（可配合 `NonZero*` 空位压缩）。 |
| **`R12`** | `E-CGN-P1-LAYOUT-CONTRACT` | `unit` 新类型 **MUST** 标 `#[repr(transparent)]`；`design` 状态根 **MUST** 标 `#[repr(C, align(64))]`（私有记录自然对齐降序零填充）。 |
| **`R13`** | `E-CGN-P1-CONST-FN-MISSED` | 纯零参构造 `pub fn new(`（守 `HIR-08`）**MUST** 提升为 `pub const fn new(`。 |
| **`R14`** | `E-CGN-P1-ERROR-NOSTD` | 错误枚举 **MUST** 实现 `core::error::Error` + `core::fmt::Display` 并标注 `#[cold]` 拒绝路径。 |
| **`R15`** | `E-CGN-P1-PEDANTIC-ATTR` | 纯函数 / `Result` 函数 **MUST** 标注 `#[must_use]`，`pub const fn new()` **MUST** 配对 `impl Default`。 |
| **`R16`** | `E-CGN-P1-UNBALANCED-RUST` | 检查传入源码的定界符平衡和尾部空白。生成清单的发布配置由工作区发射测试单独检查。 |
| **`ZA01`** | `E-W2-NOSTD-REQUIRED` | Zone A（`core_domain`）Crate 根 **MUST** 声明 `#![no_std]`。 |
| **`ZA02`** | `E-W2-STD-FORBIDDEN` | Zone A（`core_domain`）源码 **MUST NOT** 引用 `std::` 或 `extern crate std` / `extern crate alloc`。 |
| **`ZA03`** | `E-W2-UNWIND-FORBIDDEN` | Zone A（`core_domain`）源码 **MUST NOT** 使用 `catch_unwind` 或 `AssertUnwindSafe`。 |
| **`ZB01`** | `E-W2-UNWIND-FORBIDDEN` | Zone B（`app_workflow`）源码 **MUST NOT** 使用 `catch_unwind` 或 `AssertUnwindSafe`。 |
| **`ZB02`** | `E-W2-STD-IO-FORBIDDEN` | Zone B（`app_workflow`）源码 **MUST NOT** 直接调用 `std::{process, fs, net, env}`。 |
| **`ZC01`** | `E-CGN-ZONEC-UNWIND-POLICY` | Zone C（`host_runtime`）若使用 `catch_unwind`，**MUST** 封装于 `run_panic_firewall`、显式声明 `InProcessUnwindFirewall` / `panic = "unwind"` 策略，且 **MUST NOT** 与 `panic = "abort"` 共存。 |
| **`ZC02`** | `E-CGN-ZONEC-TAINT-BOUNDARY` | Zone C（`host_runtime`）包含 `fn main` 入口时，**MUST** 声明 `Untrusted<T>` 入口污点隔离边界。 |

## 4. 验证闭环与统一 `T0`–`T3` 实机复核边界

<a id="rust0-evidence-boundary"></a>

| 路径 | 当前证据与限制（`T0`–`T3` 边界） |
| --- | --- |
| 区间分析与发射 | [CLI](../../../../../bin/giftc/src/main.rs)（`giftc`，Wall 1）从 `derive_verified_ranges` 取区间记录。发射器用这些记录决定算术路径。当前调用链没有独立接收并验证最终产物的 Wall 2 步骤。 |
| `giftc build --target rust0` | 走单文件发射入口。`R01`–`R16` 由相关源码测试覆盖（`T2` 静态门禁）。CLI 此路径直接发射。 |
| `giftc eject` | 写入前审计 `core_domain/src/lib.rs`。三区依赖拓扑和生成清单的 `lto` 由 [codegen 测试](../../../../../crates/gift-codegen/src/rust0/mod.rs) 单独核对。 |
| 独立验真（`gift-verifier`） | [信任边界](../../TRUST_BOUNDARY.md) 定义独立 Wall 2 证书入口（`T0`/`T2`）。真实构建产物的绑定、完整 Gates 2–4 管线与 `T3` 认证提取见 [GAP-V3-01](../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10)。 |

生成源码中的 `proof_cert` 注释记录发射器使用的区间记录标识。独立 Wall 2 结论由 `gift-verifier` 校验的证书和对应输入绑定产生。

可弹射验收应由独立 Rust 消费工作区使用产物，固定目标、工具链、优化配置和输入，对照 Gift 的成功、拒绝及可见效果。区间、借用与复用的成本结论应写明具体假设，例如所有权与别名条件、元素与分配模型、目标 ABI 与栈限制。按所声明的成本模型取得静态证据或实测，并把资源预算与行为等价分别验收。[目标实机验收](../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10)

本地验证入口。

```sh
cargo test --locked -p gift-codegen
cargo run --locked -p giftc -- build examples/v1_showcase/02_fib_compute.gift --target rust0 -o target/fib_rust0.rs
cargo run --locked -p giftc -- eject examples/v1_showcase/01_payment_ledger.gift -o target/ejected_ledger
rustc --edition 2024 --crate-type lib -C opt-level=3 -D warnings target/fib_rust0.rs -o target/libfib_rust0.rlib
```
