> **语言**: [English](../../../../architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md) | **简体中文**

# 纯人类意图与编译器表示权衡分离规范

| 元数据 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-ARCH-PURE-INTENT-REPR-2026` |
| **版本** | `Gift v0.2.0`（27-Crate 工作区 / Clean Spec v1.0） |
| **状态** | 架构阐述与设计证据 |
| **规范用语** | `MUST`、`MUST NOT`、`SHALL`、`SHOULD`、`MAY` 依 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 与 [RFC 8174](https://datatracker.ietf.org/doc/html/rfc8174) 解释 |
| **SSOT 交叉引用** | [`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../../../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [`spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`](../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [`LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md`](../../../../concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md) · [`SECURITY_AND_THREAT_MODEL.md`](../../../../reference/SECURITY_AND_THREAT_MODEL.md) · [`docs/domains/README.md`](../../../../domains/README.md) · [Rust-0 代码生成标准](RUST0_MASTERPIECE_CODEGEN_STANDARD.md) · [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) |
| **工作区实现锚点** | `crates/gift-ir/src/repr_synth.rs` · `crates/gift-ir/src/liveness_layout.rs` · `crates/gift-ir/src/polyhedral_vec.rs` · `crates/gift-verify/src/range_cert.rs` · `crates/gift-typeck/src/jpi5.rs` · `crates/gift-codegen/src/rust0_masterpiece.rs` · `crates/gift-codegen/src/ssa_graph_color.rs` |

## 1. 选择性控制（Selective Control）与可观测性对称性的工程实现

选择性控制将领域决策留给作者，并在输入已唯一决定实现细节之处由编译器自动推导——使全部十大计算行业（[`docs/domains/README.md`](../../../../domains/README.md)，`D01`–`D10`）得以在零新增全局关键字的前提下共享同一套冻结的 21 词表层文法。[意图红线](RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md)界定了必须由人类显式授权的决策。当前 `giftc inspect` 暴露聚合观测指标。[可观测性要求](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md)关注通过 `GFTSPAN1` 与 `GFTDEC01` 将每项推导决策回溯至其原始源码跨度。

> **架构红线**：一旦日常 Zone A/B 领域代码被迫书写底层表示细节（`'a`、`usize`、强制 `#1`、手工 `I64` 扩宽转型或手工 `#[repr(C)]` 填充），即已违背选择性控制原则。下文 `§2`–`§4` 规定了精确的合成管线与权衡台账。

## 2. 线标身份与模式演化

字段的线标身份在源码重排与布局变更中保持稳定。退役的标识须予以保留（墓碑化），以防后续字段继承旧编号。规范兼容性请遵循 [Clean Spec §07](../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md)，证据流程见[跨边界接缝指南](../../../../guides/POLYGLOT_MIGRATION.md)。

[标签分配器](../../../../../crates/gift-ir/src/repr_synth.rs)接收字段列表与先验标签映射，保留合法钉扎与墓碑并确定性分配空闲正整数标签。[当前前端](../../../../../crates/gift-syntax/src/lower.rs)从行内墓碑构造先验信息、调用标签校验后丢弃分配映射。[CLI 包锁](../../../../reference/CLI_REFERENCE.md#giftc-commands)记录清单哈希。跨构建持久化标签分配及真实跨版本消费者测试仍需进一步集成与证据闭环。[历史兼容性义务](../../../../../OPEN_GAPS.md#historical-obligation-routing)

## 3. 为何机器类型（`I64`）不得污染纯意图

### 3.1 机器整数位宽的抽象泄漏

`spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md` §4.1 已在用户代码中禁止平台相关的 `usize`/`isize`（将 `PtrInt` 严格限制于 Zone C 并标记 `!Codec`、`!DetHash`、`!Persisted`、`!ZoneA`），以保证 `x86_64`、`AArch64`、`RV64` 与 `Wasm-Det` 之间的跨架构确定性。

然而，即便是定宽机器类型（`I64`、`U32`、`U8`），本质上仍是**机器表示选择**而非领域意图：

- 百分比（`0..=100`）、重试次数（`0..=8`）或 RGB 通道值（`0..=255`）由其**数学领域不变量**定义，而非由 CPU 寄存器是 8 位还是 64 位决定。
- 强迫开发者处处选用 `I64` 会浪费 L1d 缓存带宽并膨胀结构体尺寸；而强迫开发者处处手工挑选 `U8`/`U16` 又会在每个中间表达式上制造手工扩宽转型以规避过早触发 `ArithFault::Overflow (0x0010)`。

### 3.2 三阶段“意图到机器”降级管线

Gift v0.2.0 通过一条确定性的携证（Proof-Carrying）三阶段管线将领域语义与机器位宽选择彻底解耦：

$$\text{Intent-Level Type + } \texttt{always}/\texttt{keep}/\texttt{never} \;\xrightarrow{\text{Stage 1–2 (}\texttt{range\_cert.rs}\text{)}}\; \texttt{VerifiedRange } [\text{min}, \text{max}] \;\xrightarrow{\text{Stage 3 (}\texttt{repr\_synth.rs}\text{)}}\; \text{Minimal Machine Width + Zero-Check Lowering}$$

#### 阶段 1：意图级领域类型与不变量

作者使用名义类型、`Decimal<S>`、SI `unit` 量纲（`crates/gift-typeck/src/decimal_unit.rs`）以及 `always`/`keep`/`never` 不变量（`spec/01` §2.4）声明领域含义：

```gift
type DiscountPct {
  value: Int
  always bounds: value >= 0 && value <= 100
}
```

#### 阶段 2：已证闭区间（`crates/gift-verify/src/range_cert.rs` 中的 `VerifiedRange`）

`crates/gift-verify/src/range_cert.rs` 在 `UpqModule` 的每个 `UpqFunctionArena` 上运行确定性、故障关闭的 `i128` 闭区间传播（`derive_verified_ranges`）：

- **追踪的 IR 语义**：常量、有界算术（`IAdd`、`ISub`、`IMul`、`IDivS`、`INeg`）、位掩码与移位（`BitAnd`、`BitOr`、`BitXor`、`Shl`、`ShrU`、`ShrS`）、`Select`、无环 `Phi` 汇合，以及路径敏感的 `Branch`/`ICmp`/`Assume` 守卫精化（`IntervalBounds::meet` / `IntervalEnv::join_all`）。
- **密码学绑定证书**：每个已证闭区间 `[min, max]` 落入 `[I64_MIN_I128, I64_MAX_I128]`（且对 `IDivS` 严格排除除 `0` 与 `i64::MIN / -1`）的算术节点（`IAdd`、`ISub`、`IMul`、`IDivS`），均获得一份 `VerifiedRange`，内含 `func_name`、`node_id`、精确 `i128` 边界 `(min, max)`、域分离的 `gift_ir::hash` 承诺（`HashDomain::Gfc3V1` + `GFC3-RNG-V1\0` 下的 `cert_hash`）以及规范 `proof_cert_id`（`"GFC3-RNG-<32-hex>"`）。
- **独立健全性复验**：`verify_range_bundle_soundness` 独立重新推导函数区间，以恒定时间比对摘要（`ct_eq_digest`），拒绝重复项、倒置区间与不安全除法，并验证健全包含关系 `[derived_min, derived_max] ⊆ [cert.min, cert.max]`。
- **故障关闭纪律**：无封闭守卫的未知参数、循环扩宽值、潜在溢出或可能为零的除数**不获得** `VerifiedRange` 证书，并保留确定性 `ArithFault (0x0010..0x0015)` 陷阱（`spec/02` §4.2）。

#### 阶段 3：自动机器位宽收窄与溢出消除（`crates/gift-ir/src/repr_synth.rs`）

消费阶段 2 签发的 `[min, max]` 认证区间后，`crates/gift-ir/src/repr_synth.rs::synthesize_int_repr` 选择最紧凑的原生机器表示并消除冗余运行时陷阱：

| 已证闭区间 `[min, max]` | 合成机器位宽（`synthesize_int_repr`） | 运行时溢出 / 陷阱降级 |
| :--- | :---: | :--- |
| `[0, 255]`（例如 `always x >= 0 && x <= 100`） | `u8`（1 B） | 零溢出检查；无分支算术 |
| `[-128, 127]` | `i8`（1 B） | 零溢出检查；无分支算术 |
| `[0, 65_535]` | `u16`（2 B） | 零溢出检查；无分支算术 |
| `[-32_768, 32_767]` | `i16`（2 B） | 零溢出检查；无分支算术 |
| `[0, 4_294_967_295]` | `u32`（4 B） | 零溢出检查；无分支算术 |
| `[-2_147_483_648, 2_147_483_647]` | `i32`（4 B） | 零溢出检查；无分支算术 |
| `[0, u64::MAX]` 或 `[i64::MIN, i64::MAX]`（已认证） | `u64` / `i64`（8 B） | 携证消除的无分支运算（Rust-0 中经 `crates/gift-codegen/src/rust0_masterpiece.rs` 的 `can_erase_overflow` 降级为 `wrapping_*`，并标注 `GFC3-RNG-*`） |
| 未证明 / 循环扩宽 / 无守卫 | 规范 `i64`（或扩宽中间值使用 `i128`） | 故障关闭带检查算术（`checked_*` -> `ArithFault 0x0010..0x0015` -> `Outcome4::HALT`） |

**端到端示例**：给定 `always x >= 0 && x <= 100` 与 `always y >= 0 && y <= 100`，`range_cert::derive_verified_ranges` 证明 `x, y ∈ [0, 100]` 且 `x + y ∈ [0, 200] ⊆ [0, 255]`。`repr_synth::synthesize_int_repr` 将 `x`、`y` 与 `x + y` 降级为零溢出检查的 `u8`，同时 `crates/gift-ir/src/liveness_layout.rs::pack_record_layout` 将相邻收窄字段紧凑排布进 64 字节缓存行。

**统一 `T0`–`T3` 证明层级诚实原则（`spec/00` §6.1）**：该管线提供由独立复验（`verify_range_bundle_soundness`）支撑的 **`T2`（单次构建 VC/证书）** 健全性。遵循第一道硬墙（`spec/00` §9，Rice/停机/`QF_NIA` 不可判定性），非线性或无守卫算术一律故障关闭保留带检查算术，绝不投机收窄位宽。

### 3.3 精确的双向类型推导边界（`crates/gift-typeck/src/jpi5.rs` 与三层 `GFI2`）

在逻辑内部隐藏机器类型，并**不**意味着处处放弃显式契约。Gift v0.2.0 在**私有实现内部**与**公共模块/ABI 边界**之间划定清晰界线：

| 作用域 | 类型与契约标注规则 | 编译器引擎与算法依据 |
| :--- | :--- | :--- |
| 函数体与私有辅助函数 | 在已实现范围内通过局部推导减少标注。 | [`jpi5.rs`](../../../../../crates/gift-typeck/src/jpi5.rs) 提供双向推导库。当前 CLI 前端在降级后的 IR 上调用 [`check_upq_module`](../../../../../crates/gift-typeck/src/driver.rs)。各入口分别定义其支持的推导范围。 |
| **公共模块签名（`pkg` / `workspace.gift` / `lib.gift`）、`port` 接口与 `GFABI1` 接缝** | **必须显式声明领域契约**（参数与返回领域类型、`by Eff` 效应行、`always`/`keep`/`never` 契约） | 1. **$O(1)$ 增量编译（0/1 跳早截断）**：三层 `GFI2`（`GFI2-GUA` / `GFI2-PRIV` / `GFI2-SRC`，`spec/07` §3.2、`spec/08` §3.1）计算深度为 1 的名义槽哈希（`nominal_slot_root_sha256`、`abi_layout_root_sha256`、`proof_contract_root_sha256`）。修改私有函数体或注释绝不改变 `gift-lsp`（Salsa 2022）中下游 `EdgeKind::PublicDep` 指纹。<br>2. **稳定跨边界 ABI（`GFABI1`）**：公共 FFI 与 `.so`/`.dll` 接缝（`spec/07` §3.3）禁止隐式布局重排或 niche 压缩，强制 `ZERO-PAD-INVARIANT` 与 `VWT_v1`/`PWT_v1` 稳定性。<br>3. **可审计性**：公共签名充当跨 $Z_A <: Z_B <: Z_C$ 的人类与核验器可读安全/领域边界。 |

### 3.4 下游客户端与 UI 边界（`v1.2+` 规划设计契约）

本节阐述下游客户端设计（本地优先与响应式 UI 负载详见 [`D10_LOCAL_FIRST_UI_MOBILE_MEDIA_AND_DEVTOOLS.md`](../../../../domains/D10_LOCAL_FIRST_UI_MOBILE_MEDIA_AND_DEVTOOLS.md)）。已交付生成目标见 [CLI 参考](../../../../reference/CLI_REFERENCE.md)，交付节奏追踪于[路线图](../../../../../ROADMAP.md)与[验收台账](../../../../../OPEN_GAPS.md#historical-obligation-routing)。

1. **客户端生成**：下游生成器消费同一规范模式与共享约束；渲染归属宿主 UI 框架。入口处校验模式版本或指纹，不匹配时在状态变更前拒绝，并确保秘密输入绝不进入生成响应。在文本与 JavaScript 接缝处，对超出安全范围的整数及定标十进制选用精确编码并验证宿主往返。[线协议与绑定检查](../../../../../contracts/README.md)
2. **共享校验器**：两端校验器由同一套受支持不变量派生，并在 UTF-8 字节长度、定点边界及跨字段条件上测试一致的接受/拒绝结果。客户端设计保留钉扎优化版 `wasm32-unknown-unknown` 校验器严格小于 `16,384` 字节的体积预算，并在真实二进制与宿主中复核 `no_std`、零分配与固定缓冲区假设。
3. **乐观写入**：只读 `StaleSnapshot<E>` 可作为合并基线。`OccHandle<E>` 携带实体标识、基线版本与模式标识。处于 `Submitting` 状态时，完全相同的命令复用已接受的幂等标识，不同命令被拒绝。提交必须推进版本号；过期冲突使先前尝试失效。恢复流程先基于较新快照变基草稿再发起新提交，并通过消费者覆盖确认、重复、冲突、过期与恢复全路径测试。
4. **因果投影**：Z-set 存储有限整数权重并移除零权重条目。增量连接覆盖 new-left/old-right、old-left/new-right 与 new-left/new-right 三项；增量去重追踪成员度从零跨越至正数及回落的边界，并相对全量重算验证（含删除与并发更新）。补丁消费者拒绝模式不匹配与回退的逻辑时钟，并幂等处理重复事务；工作量声明严格以受影响键、索引状态与产出规模为界。

## 4. 独立设计轴权衡台账

下表汇总 Gift v0.2.0（27-crate 工作区）中每一项核心表示与编译权衡，标明人类意图的边界、确定性编译器合成的接管点以及可观测性对称性的强制方式。

| 设计轴 | 作者掌控边界 | 设计方向 | 本地实现 | 核验依据 |
| :--- | :--- | :--- | :--- | :--- |
| **1. 显式类型 vs. 局部推导** | 公共签名与效应契约 | 局部推导 | [静态编译阶段](README.md) | 观察当前类型检查路径；结合推导库自身测试确认受支持形式。 |
| **2. 显式标签与合成线标身份** | 稳定身份、外部契约与墓碑 | 依托持久化先验映射的确定性分配 | [当前标签处理](#2-线标身份与模式演化) | 通过真实线协议消费者建立跨版本兼容性证据。 |
| **3. 机器整数位宽（`I64`）vs. 已证区间收窄** | 领域类型（`Decimal<S>`、SI `unit`、名义 `Int`）与 `always`/`keep`/`never` 范围不变量（零 `usize`/`isize`） | `i128` 闭区间传播（`VerifiedRange`）-> `synthesize_int_repr` 自动收窄（`u8`/`i8`/`u16`/`i16`/`u32`/`i32`/`u64`/`i64`） | `crates/gift-verify/src/range_cert.rs`、`crates/gift-ir/src/repr_synth.rs`、`crates/gift-typeck/src/decimal_unit.rs` | 经 `GFTSPAN1` 映射的合成位宽与区间 `[lo, hi]` 投影；无守卫输入故障关闭保宽 |
| **4. 带检查算术与基于范围的消除** | 数值契约与失败语义 | 仅消除适用范围规则下有证明支撑的检查 | [Rust-0 实现边界](RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary) | 观察编译器侧范围决策，并在必要处独立验证最终产物绑定。 |
| **5. 物理布局与外部 ABI** | 稳定外部表示 | 声明契约内的内部布局优化 | [ABI 规范](../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) 与 [布局库](../../../../../crates/gift-ir/src/liveness_layout.rs) | 实测偏移、填充与消费者布局；CLI 报告聚合编译器指标。 |
| **6. 显式 `'a` 生命周期 vs. MVS-2a 与 `ArenaIdx<T>` 合成** | 可变值语义（MVS-2a）、`.gift` 中零 `'a`、Zone A 中 `never: CowClone`（`within CowClone(0)`） | 稀疏反向活性与末次使用 `.clone() -> move` 降级、三态 Perceus-2 原地复用、自动消除 5 类 Rust 借用陷阱、`ArenaIdx<T>` / `StaticArena<T, N>` 降级、`PersistedCps` `'static` 帧约束 | `crates/gift-mem`、`crates/gift-ir/src/liveness_layout.rs`（`compute_liveness_and_last_uses`）、[Rust-0 代码生成标准 §2.2](RUST0_MASTERPIECE_CODEGEN_STANDARD.md#22-五类底层借用陷阱的自动消除与零-a-哲学) | 逐表达式 `ReuseHit` / `CowFallback` 投影及字节拷贝估算；$Z_A$ 硬拒绝 `never: CowClone`；`E-CAP-NOT-PERSISTED` / `E-LIFE-CPS-NON-STATIC` |
| **7. 手工寄存器/SIMD 编排 vs. 自动化后端调度** | 纯循环、有界切片与 `within` 代价预算 | 多面体循环/SIMD 自动向量化、Sea-of-Nodes GCM、SCCP/GVN/LICM、E-Graph 代价提取、Pettis-Hansen 热点/冷基本块串联、SSA 图着色寄存器分配 | `crates/gift-ir/src/polyhedral_vec.rs`、`crates/gift-ir/src/sea_of_nodes_gcm.rs`、`crates/gift-ir/src/sccp_gvn_licm.rs`、`crates/gift-ir/src/egraph.rs`、`crates/gift-codegen/src/ssa_graph_color.rs`、`crates/gift-codegen/src/regalloc.rs` | 确定性 IR/代价模型转储；6 条 Direct-IR 通道间零 UB `SL-01`..`SL-06` 与 `R-01`..`R-04` 一致性 |
| **8. 零 `rustc` Direct-IR vs. 可弹出 Rust-0 工作区** | 选择构建目标（原生/Wasm/SPIR-V/CT/FFI）或调用零锁定弹出（`giftc eject` / `giftc bindgen`） | 主路径将 `GPQ-SSA` 直接降级至原生/Cranelift/Wasm/SPIR-V；可选弹出路径发射带 `#![forbid(unsafe_code)]` 与 16 条规则（`R01`–`R16`）`10,000 bps` 审计的三区无环 Rust 2024 工作区（`core_domain` / `app_workflow` / `host_runtime`） | `crates/gift-codegen/src/{x86_64,aarch64,riscv64,wasm_emit,spirv_emit,rust0_masterpiece}.rs`、`spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`、[Rust-0 代码生成标准](RUST0_MASTERPIECE_CODEGEN_STANDARD.md) | 剥离版与调试版 `.text` SHA-256 字节等价门禁；6 路跨架构 DDC；弹出 Rust-0 的 16 条 Clippy Pedantic 零警告门禁 |

## 5. 规范性审计不变量

Gift 工作区中未来的每一项规范变更、编译遍或语言扩展 `MUST` 通过源自本宪章的四道架构门禁：

1. **零管道泄漏门禁**：任何 PR 均不得向 `.gift` 语法引入强制机器位宽标注（`usize`、`isize` 或冗余 `I64` 转型）、未钉扎领域结构体上的强制 `#N` 标签或表层 `'a` 生命周期标注（`spec/01` §1.2–1.3）。
2. **故障关闭合成**：表示收窄与算术检查消除必须具备充分的范围证据。线标身份遵循[标签契约](#2-线标身份与模式演化)，并由所属阶段验证其自身失败行为。
3. **可观测性对称性门禁**：每一项合成位宽、消除的检查、线标与布局决策 `MUST` 可在 `gift-lsp` 与 `giftc` 诊断中回溯投影至 `GFTSPAN1` / `GFTDEC01` 源码跨度。
4. **依赖边界**：[Wall-2 策略](../../../../../TRUST_BOUNDARY.md)统管独立核验及其依赖约束；[工具链配置文件](../../../../reference/TOOLCHAIN.md)描述所选 Wall-1 依赖闭包。
