# Gift 系统与编译器架构文档索引（`docs/architecture/`）

本目录属于 Gift 正交四层信息架构中的**工程实现蓝图层（Engineering Architecture Layer）**，依据 ISO/IEC/IEEE 42010:2022 体系结构描述标准组织。为避免多头真源（Multi-SSOT）造成的导航歧义与权威冲突，本索引严格区分 **3 份核心权威主文**与 **12 份专题深度规范**的职责边界：

- **上游约束**：`v0.2.0` Star-11 27-Crate 现行最高规范事实源为根目录 [**`spec/`**](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md)（[`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md)、[`spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`](../../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md) 与 [`spec/SSOT_LOCK.json`](../../spec/SSOT_LOCK.json)），形式化证明基线为 `93` 个 Lean 4.36.0 模块 / `1,736` 条定理 / `0 sorry`；工作区成员定义以根目录 [`Cargo.toml`](../../Cargo.toml)（27 个 Rust 2024 Crate、`MSRV 1.100`、`resolver = "3"`、0 外部 Cargo 依赖、`#![forbid(unsafe_code)]`）为机器可读真源；历史 `v0.1` 表层文法与决策溯源见 [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md) 与 [`docs/adr/README.md`](../adr/README.md)。
- **主次裁决原则**：当专题深度规范与核心权威主文在全局拓扑、阶段划分或门禁索引上存在表述细化时，全局结构与边界口径以根目录 `spec/` 及**核心权威主文**为准，专题文档仅在其划定的单一纵深议题内展开细化契约。

## 1. 核心权威主文（3 份）

初次阅读 Gift 架构体系或需要核对全局工程基线时，应按以下顺序阅读三份核心主文：

| 序号 | 核心主文 | 文档标识 | 唯一权威管辖范围 |
| :---: | :--- | :--- | :--- |
| 1 | [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) | `GIFT-STD-ARCH-42010-2026` | **系统全局工程蓝图**：`#![forbid(unsafe_code)]` Rust 2024 工作区 DAG 拓扑、单主干类型化 IR、Zone A / B / C 三区安全边界与 `EB-2` 混合自举分区、6 轴 24 图正交投影矩阵及线协议规范。 |
| 2 | [`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) | `GIFT-SPEC-SPINE-2026` | **6 阶段单主干编译器规范**：强制不可旁路的 6 阶段编译管线数据流、零兜底降级不变量、诊断变异审计、文法引导模糊测试与差分预言机、统一默认 CLI 路由与加固构建门禁。 |
| 3 | [`COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md`](./COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md) | `GIFT-ARCH-COMPLETENESS-MATRIX-2026` | **50 维完备性总索引**：涵盖基础 10 维机械完备性矩阵（Gate 7）与全生命周期 40 维正交扩展矩阵（#11–#50，Gate 8），将编译器、运行时、安全边界与工具链契约统一映射至静态 CI 校验门禁。 |

## 2. 专题深度规范（12 份）

以下 12 份专题文档分别承接核心主文与 `spec/` 中的单一纵深子域（含 Wave 11–14 新增的架构规范与减法统一宣言）。各文档严格遵守单一职责边界，不重复声明工作区 Crate 总表或表层文法定义：

| 专题归类 | 文档链接 | 专属职责与分工边界（杜绝多头 SSOT 误读） | 关联主文 / SSOT |
| :--- | :--- | :--- | :--- |
| **极简编译器代数与大一统减法宣言（Wave 14）** | [`UNIFIED_MINIMAL_COMPILER_ALGEBRA.md`](./UNIFIED_MINIMAL_COMPILER_ALGEBRA.md) | `GIFT-ARCH-UNIFIED-MINIMAL-ALGEBRA-2026`：专责从第一性原理证明 95 项算法坍缩为 5 个不可约代数核（单调格不动点引擎、同余闭包并查集、支配树结构脊柱、干涉与依赖 DAG、可靠性/差分预言机与 4-Tier `sota-wheels` 21/21 反 NIH 边界），并记录 Wave 14 减法账本（删除 `opt.rs`/`regalloc.rs`/`wasm_spirv.rs` 与 `rust0_masterpiece.rs` 去重）及 `< 25k LOC` 超密核心收口路线。 | [`COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md`](./COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md) · [`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) |
| **全仓 95 算法总账本（Wave 13）** | [`COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md`](./COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md) | 专责 27 个 Star-11 Crate 中全部 95 项已实现算法的七域总表、复杂度契约与确定性/可靠性不变量索引。 | [`spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md`](../../spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md) · [`UNIFIED_MINIMAL_COMPILER_ALGEBRA.md`](./UNIFIED_MINIMAL_COMPILER_ALGEBRA.md) |
| **纯意图与表示分离规范（Wave 11）** | [`PURE_INTENT_VS_REPRESENTATION_SEPARATION.md`](./PURE_INTENT_VS_REPRESENTATION_SEPARATION.md) | `GIFT-ARCH-PURE-INTENT-REPR-2026`：专责 Selective Control 公理下的纯人类意图与编译器自动表示分离、自动位宽与稳定线缆标签合成（`crates/gift-ir/src/repr_synth.rs`）、Wall 2 `VerifiedRange` `i128` 证明擦除（`crates/gift-verify/src/range_cert.rs`）、缓存行布局与活跃度分析（`crates/gift-ir/src/liveness_layout.rs`）、多面体/SLP 向量化（`crates/gift-ir/src/polyhedral_vec.rs`）及可观测性对称门禁。 | [`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [`LIFETIME_SPEED_PARETO_AND_EJECTABLE_RUST.md`](./LIFETIME_SPEED_PARETO_AND_EJECTABLE_RUST.md) |
| **多目标代码生成质量标准（Wave 11）** | [`MULTI_TARGET_GOD_TIER_CODEGEN_STANDARD.md`](./MULTI_TARGET_GOD_TIER_CODEGEN_STANDARD.md) | `GIFT-ARCH-MULTI-TARGET-CODEGEN-STD-2026`：专责 `v0.2.0` Star-11 六大目标 0-`rustc` 代码生成质量标准，完整锚定中端优化（`egraph.rs`、`sccp_gvn_licm.rs`、`sea_of_nodes_gcm.rs`、`liveness_layout.rs`、`polyhedral_vec.rs`、`ipo_inliner.rs`、`structurizer.rs`）、原生多目标发射与分配（`ssa_graph_color.rs`、`simd_native.rs`、`persisted_cps_emit.rs`、`x86_64.rs`+`elf64.rs`+`pe64.rs`、`aarch64.rs`+`macho64.rs`、`riscv64.rs`、`wasm_emit.rs`、`spirv_emit.rs`）、9 遍 3-Zone Rust-0（`rust0_masterpiece.rs`）、多语言绑定（`rust_bindgen.rs`、`polyglot_bindgen.rs`）及 3 路差分预言机 + `ddmin`（`crates/gift-runtime/src/diff_oracle.rs`）。 | [`spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`](../../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md) · [`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) |
| **代码生成与优化管线** | [`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](./RUST0_MASTERPIECE_CODEGEN_STANDARD.md) | 专责 Stage 6A 终态 9 遍 3-Zone 可弹射 Rust-0 代码生成优化管线（`crates/gift-codegen/src/rust0_masterpiece.rs`）、16 条静态质量审计规则（`R01`–`R16`、`10,000 bps`）与 Wall 2 闭环边界；不涵盖前端语法或工作区拓扑。 | [`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) |
| **可计算性与算法边界** | [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](./RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) | 专责从图灵停机问题、Rice 定理与非线性整数算术不可判定性出发，界定代码质量的三层可判定性谱系，以及从文本级窥孔向 SSA/CFG/E-Graph 算法优化演进的理论边界。 | [`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) |
| **生命周期、性能与可弹射性** | [`LIFETIME_SPEED_PARETO_AND_EJECTABLE_RUST.md`](./LIFETIME_SPEED_PARETO_AND_EJECTABLE_RUST.md) | 专责表层零 `'a` 生命周期消除策略、将原生运行速度纳入一等帕累托前沿的 Lean 4 量化代价模型，以及三区无环可弹射 Rust 2024 工程组织规范。 | [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) |
| **复杂度合约与生态轮子接入** | [`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](./COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) | 专责编译器全阶段渐近时间/空间复杂度合约、Rust-0 零开销代码质量指标、外部生态轮子接入矩阵与 Zone C 宿主隔离契约。 | [`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) |
| **生态复用与形式化证明边界** | [`WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md`](./WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md) | 专责零历史包袱纪律、全栈成熟开源依赖复用边界（映射根目录 `Cargo.toml` 零外部依赖核心约束）、核心自研边界，以及上游形式化证明复用与 Gift 独有定理的界定。 | [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) |
| **装配根与工程图零漂移投影** | [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](./SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) | 专责单一装配根机制（`gift.toml` `[bind]`、默认轮子与编译期 Coherence 门禁）、Code-as-SSOT 下的 24 种工程图零漂移投影、全目标后端闭环、增量 LSP 与 `GFTREC01` 回放。 | [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) |
| **超大规模工程与编译期自动化** | [`PLANETARY_SCALE_AND_FULL_COMPILER_AUTOMATION.md`](./PLANETARY_SCALE_AND_FULL_COMPILER_AUTOMATION.md) | 专责从 10 LOC 到 10M–100M LOC 的任意规模工程支持、零样板编译器自动化策略，以及隐私、能耗与可解释性编译期审计护栏。 | [`COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md`](./COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md) |
| **阶段性纵贯验收清单** | [`V01_VERTICAL_SPINE_CHECKLIST.md`](./V01_VERTICAL_SPINE_CHECKLIST.md) | 专责 `v0.1` 最小活体纵贯闭环（`EB-3`）的五项可证伪验收目标、逐文件对齐契约与静态/实机核验命令；属于阶段性实施验收账本，不替代常设架构规范。 | [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) |

## 3. 关联导航

- Clean Spec v1.0 核心宪法与后端规范：[`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [`spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`](../../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md)
- 返回文档总枢纽：[`docs/README.md`](../README.md)
- 文档治理与四层权威链：[`docs/GOVERNANCE.md`](../GOVERNANCE.md)
- 全仓实现与验证状态总表：[`docs/MASTER_STATUS_TABLE.md`](../MASTER_STATUS_TABLE.md)
- 命令行接口与运维操作指南：[`docs/reference/CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md) · [`docs/guides/README.md`](../guides/README.md)
