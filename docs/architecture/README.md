# Gift 系统与编译器架构文档索引（`docs/architecture/`）

本目录属于 Gift 正交四层信息架构中的**工程实现蓝图层（Engineering Architecture Layer）**，依据 ISO/IEC/IEEE 42010:2022 体系结构描述标准组织。为避免多头真源（Multi-SSOT）造成的导航歧义与权威冲突，本索引严格区分 **3 份核心权威主文**与 **8 份专题深度规范**的职责边界：

- **上游约束**：语言表层词表、文法与冻结数值由 [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md) 与机读基准 [`docs/spec/ref/tokens.json`](../spec/ref/tokens.json)、[`docs/spec/ref/grammar.ebnf`](../spec/ref/grammar.ebnf) 唯一定义；架构决策依据见 [`docs/adr/README.md`](../adr/README.md)；工作区成员定义以根目录 [`Cargo.toml`](../../Cargo.toml) 为机器可读真源。
- **主次裁决原则**：当专题深度规范与核心权威主文在全局拓扑、阶段划分或门禁索引上存在表述细化时，全局结构与边界口径以**核心权威主文**为准，专题文档仅在其划定的单一纵深议题内展开细化契约。

## 1. 核心权威主文（3 份）

初次阅读 Gift 架构体系或需要核对全局工程基线时，应按以下顺序阅读三份核心主文：

| 序号 | 核心主文 | 文档标识 | 唯一权威管辖范围 |
| :---: | :--- | :--- | :--- |
| 1 | [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) | `GIFT-STD-ARCH-42010-2026` | **系统全局工程蓝图**：11-Crate `#![forbid(unsafe_code)]` Rust 2024 工作区 DAG 拓扑、单主干类型化 HIR（`SemanticProjectIR`）、Zone A / B / C 三区安全边界与 `EB-2` 混合自举分区、6 轴 24 图正交投影矩阵及线协议规范。 |
| 2 | [`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) | `GIFT-SPEC-SPINE-2026` | **6 阶段单主干编译器规范**：强制不可旁路的 6 阶段编译管线数据流、零兜底降级不变量、诊断变异审计、文法引导模糊测试与 `rustc` 差分预言机、统一默认 CLI 路由与加固构建门禁。 |
| 3 | [`COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md`](./COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md) | `GIFT-ARCH-COMPLETENESS-MATRIX-2026` | **50 维完备性总索引**：涵盖基础 10 维机械完备性矩阵（Gate 7）与全生命周期 40 维正交扩展矩阵（#11–#50，Gate 8），将编译器、运行时、安全边界与工具链契约统一映射至静态 CI 校验门禁。 |

## 2. 专题深度规范（8 份）

以下 8 份专题文档分别承接核心主文中的单一纵深子域。各文档严格遵守单一职责边界，不重复声明工作区 Crate 总表或表层文法定义：

| 专题归类 | 文档链接 | 专属职责与分工边界（杜绝多头 SSOT 误读） | 关联主文 |
| :--- | :--- | :--- | :--- |
| **代码生成与优化管线** | [`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](./RUST0_MASTERPIECE_CODEGEN_STANDARD.md) | 专责 Stage 6A 终态 9 遍 Rust-0 代码生成优化管线（`spine_driver.rs` 编排拓扑）、16 条 Clippy Pedantic 与 `rustc -D warnings` 输出契约及 Wall 2 闭环边界；不涵盖前端语法或工作区拓扑。 | [`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) |
| **可计算性与算法边界** | [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](./RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) | 专责从图灵停机问题、Rice 定理与非线性整数算术不可判定性出发，界定 Rust 代码质量的三层可判定性谱系，以及从文本级窥孔向 SSA/CFG/E-Graph 算法优化演进的理论边界。 | [`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) |
| **生命周期、性能与可弹射性** | [`LIFETIME_SPEED_PARETO_AND_EJECTABLE_RUST.md`](./LIFETIME_SPEED_PARETO_AND_EJECTABLE_RUST.md) | 专责表层零 `'a` 生命周期消除策略、将原生运行速度纳入一等帕累托前沿的 Lean 4 量化代价模型，以及三区无环可弹射 Rust 2024 工程组织规范。 | [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) |
| **复杂度合约与生态轮子接入** | [`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](./COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) | 专责编译器全阶段渐近时间/空间复杂度合约、Rust-0 零开销代码质量指标、`sota-wheels` 21/21 外部 Rust Crate 接入矩阵与 Zone C 宿主隔离契约。 | [`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) |
| **生态复用与形式化证明边界** | [`WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md`](./WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md) | 专责零历史包袱纪律、全栈成熟开源依赖复用矩阵（映射根目录 `Cargo.toml` 锁定依赖）、核心自研边界，以及上游形式化证明复用与 Gift 独有定理的界定。 | [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) |
| **装配根与工程图零漂移投影** | [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](./SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) | 专责单一装配根机制（`gift.toml` `[bind]`、默认轮子与编译期 Coherence 门禁）、Code-as-SSOT 下的 24 种工程图零漂移投影、全目标后端闭环、增量 LSP 与 `GFTREC01` 回放。 | [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) |
| **超大规模工程与编译期自动化** | [`PLANETARY_SCALE_AND_FULL_COMPILER_AUTOMATION.md`](./PLANETARY_SCALE_AND_FULL_COMPILER_AUTOMATION.md) | 专责从 10 LOC 到 10M–100M LOC 的任意规模工程支持、零样板编译器自动化策略，以及隐私、能耗与可解释性编译期审计护栏（`p1_world_betterment_audit.rs`）。 | [`COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md`](./COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md) |
| **阶段性纵贯验收清单** | [`V01_VERTICAL_SPINE_CHECKLIST.md`](./V01_VERTICAL_SPINE_CHECKLIST.md) | 专责 `v0.1` 最小活体纵贯闭环（`EB-3`）的五项可证伪验收目标、逐文件对齐契约与静态/实机核验命令；属于阶段性实施验收账本，不替代常设架构规范。 | [`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) |

## 3. 关联导航

- 返回文档总枢纽：[`docs/README.md`](../README.md)
- 文档治理与四层权威链：[`docs/GOVERNANCE.md`](../GOVERNANCE.md)
- 全仓实现与验证状态总表：[`docs/MASTER_STATUS_TABLE.md`](../MASTER_STATUS_TABLE.md)
- 命令行接口与运维操作指南：[`docs/reference/CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md) · [`docs/guides/README.md`](../guides/README.md)
