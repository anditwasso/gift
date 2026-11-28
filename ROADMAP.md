# Gift 公开路线图（Roadmap）

> **`[Temporal Axis: Stage Cutlines & To-Be Evolution]`**
> **重要声明**：本文件仅定义 Gift 语言与工具链的**阶段切线与前瞻演进规划（To-Be）**，**不代表当前已交付功能**。任何条目在对应版本实机 CI 全量门禁通过前均不得视为已实现；当前仓库的 **As-Is 实时实现状态**与**开放缺口/受限边界**统一以 [`PROJECT_STATUS.md`](./PROJECT_STATUS.md) 与 [`OPEN_GAPS.md`](./OPEN_GAPS.md) 为准。

本文件为 Gift 语言及其编译器工具链的**单一权威前瞻路线图**，定义从当前公开基线 `v0.1.0` 经 `v0.2.0` 至长期支持正式版 `v1.0.0` 的演进里程碑与退出门禁。数字约束以 [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](./docs/spec/00_CONSTITUTION_AND_NUMBERS.md) 为准，实时实测指标见 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](./docs/generated/SSOT_METRICS_SNAPSHOT.md) 与 [`docs/MASTER_STATUS_TABLE.md`](./docs/MASTER_STATUS_TABLE.md)，历史 45 项工程收口条目台账归档于 [`docs/governance/ENGINEERING_ROADMAP_45_CLOSURE.md`](./docs/governance/ENGINEERING_ROADMAP_45_CLOSURE.md)。

## 里程碑总览

| 版本 | 阶段定位 | 核心交付目标 | 关键验收门禁 |
| :--- | :--- | :--- | :--- |
| **`v0.1.0`** | **当前公开基线（As-Is 见 `PROJECT_STATUS.md`）** | P-1 22 词 LL(1) 语言核心（`ADR-072`/`ADR-074`）、68 个 Lean 4 模块（实时定理数见 `SSOT_METRICS_SNAPSHOT.md`）、11-Crate Rust 2024 工作区、Wall 2 `{syn, sha2}` + `GFC1 v2` 22 操作码、`gift.toml [limits.*]` 12 表、50 维正交完备性、静态门禁体系 | `just gates` 全量静态门禁通过；实机工具链按 [`LOCAL_VERIFICATION_CHECKLIST.md`](./docs/governance/LOCAL_VERIFICATION_CHECKLIST.md) 复核；未闭环项登记于 [`OPEN_GAPS.md`](./OPEN_GAPS.md) |
| **`v0.2.0`** | **To-Be：缺口闭合、工具链深化、三区生产适配与性能门禁** | 闭合 [`OPEN_GAPS.md`](./OPEN_GAPS.md) 登记的 `GAP-01..03`、`sota-wheels` 默认依赖实机锁定、完整 LSP 3.17 服务与 VS Code 扩展上架、Zone A/B/C 三区生产宿主适配器、Criterion 零开销基准 CI 门禁（`<= 1.05x`） | `GAP-01..03` 全量端到端验收通过；21/21 生态轮子默认启用并通过离线/在线 `cargo test --locked`；LSP 3.17 全功能集成测试与三区 I/O 隔离验证通过；Rust-0 产物相对手写惯用 Rust 基线运行时开销 `<= 1.05x` |
| **`v1.0.0`** | **To-Be：长期支持（LTS）正式版** | P-1 语法与 `GFC1`/`GFI1`/`GFTSPAN2`/`GSP2` 线缆 ABI 长期冻结、完整 `EB-2` 混合自举闭环、多目标发射与公开包注册表（Public Package Registry） | P-1 语法与线缆协议永久冻结（见 [`STABILITY.md`](./STABILITY.md)）；可复现 `gift.lock`、内容寻址与供应链签名校验全量上线 |

## `v0.1.0` — 当前公开基线切线（Baseline Cutline）

本版本为首个公开候选基线，已完成语言核心规范、形式化证明树、单主干编译器工作区与静态门禁体系的收敛（实测现状与未闭环项详见 [`PROJECT_STATUS.md`](./PROJECT_STATUS.md) 与 [`OPEN_GAPS.md`](./OPEN_GAPS.md)，变更记录见 [`CHANGELOG.md`](./CHANGELOG.md)）：

- **P-1 22 关键字零重载 LL(1) 核心**：按 [`ADR-072`](./docs/adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-074`](./docs/adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 锁定 22 个表层关键字（16 全局 + 4 上下文 + 2 循环域）、80 项词元与 150 条 0 冲突 LL(1) 产生式，机读真源固化于 [`docs/spec/ref/tokens.json`](./docs/spec/ref/tokens.json) 与 [`docs/spec/ref/grammar.ebnf`](./docs/spec/ref/grammar.ebnf)。
- **Lean 4.36.0 形式化证明库**：`proofs/lean4/Gift/` 下涵盖 **68 个叶证明模块**（含目标派生栈界定理 `traceStackBytes_le_target_bound` 与 `wall2_stack_soundness_target_derived`，实时定理总数唯一投影于 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](./docs/generated/SSOT_METRICS_SNAPSHOT.md)），静态审计保持 `0 sorry`、`0 admit`、`0 custom axiom`（索引见 [`proofs/THEOREM_INDEX.md`](./proofs/THEOREM_INDEX.md)）。
- **11-Crate Rust 2024 工作区与 Wall 2 `{syn, sha2}`**：全部 11 个活跃 Crate 在非 `wasm32` 目标强制 `#![forbid(unsafe_code)]`（`wasm32` 局部 C-ABI 例外见 [`TRUST_BOUNDARY.md`](./TRUST_BOUNDARY.md)），包含严格 2 依赖 `{syn, sha2}` 纯 SHA-256 的独立 Wall 2 核验器 `gift-verifier`（零 LOC 上限、`GFC1 v2` 22 操作码）、目标派生栈界 `<= target.thread_stack_bytes / 4`（`gift.toml [limits.*]` 12 表）、`no_std` Wasm 客户端 `gift-client-wasm` 与命令行工具 `giftc`（清单见 [`Cargo.toml`](./Cargo.toml)）。
- **50 维正交完备性体系**：以 `+0` 新增表层关键字覆盖 Gate 7（10 维核心编译器与工具链）与 Gate 8（40 维全生命周期工程维度），规范矩阵见 [`COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md`](./docs/architecture/COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md)。
- **零外部依赖静态门禁**：覆盖 SSOT 快照投影、LL(1) 文法、16 格 Pareto、P-1 正例、仓库卫生与零断链、Wall 2 `{syn, sha2}` 闭环、单语与单一诊断表、Lean–Rust 栈界对拍与信息组织门禁，可通过 `just gates` 一键执行。

> **工程边界说明**：在无本地 Rust 2024 / Lean 4.36.0 工具链的环境中仅执行静态 Python 门禁；完整工作区测试、Wasm 体积门禁与 Lean 4 内核公理审计须在具备完整工具链的主机或 CI 环境中按 [`docs/governance/LOCAL_VERIFICATION_CHECKLIST.md`](./docs/governance/LOCAL_VERIFICATION_CHECKLIST.md) 执行。

## `v0.2.0` — 缺口闭合、生态轮子锁定、LSP 3.17 与三区生产适配（To-Be）

聚焦闭合 `v0.1.0` 遗留开放缺口、开发体验闭环、外部生态依赖默认启用、生产系统边界隔离与可证伪的性能基准验证：

- **闭合 `GAP-01`–`GAP-03` 与 `pending` 诊断码收口**：按 [`OPEN_GAPS.md`](./OPEN_GAPS.md) 的验收条件贯通表层量纲字面量、原生 HIR→`FinalParadigmChecker` 接线与多文件工作区装配，并推进 [`docs/spec/ref/diagnostics.json`](./docs/spec/ref/diagnostics.json) 中 `status == "pending"` 诊断码的源码实装。
- **`sota-wheels` 实机默认锁定**：将根目录 [`Cargo.toml`](./Cargo.toml) `[workspace.dependencies]` 中已声明的 21/21 外部生态依赖（`logos`、`rowan`、`salsa`、`lsp-server`、`lsp-types`、`miette`、`clap`、`pubgrub`、`blake3`、`ciborium`、`rust_decimal`、`jiff`、`proptest` 等）从特性开关推进至默认构建路径，并在 CI 中验证离线与在线双模式可复现锁定（架构规范见 [`WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md`](./docs/architecture/WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md)）。
- **完整 LSP 3.17 语言服务器与编辑器上架**：基于 `salsa` 增量查询与 `lsp-server`/`lsp-types` 落地完整 LSP 3.17 能力（增量语法与语义诊断、1-Step Fix-It 快速修复、悬停类型与不变量提示、跳转定义、引用查找与文档格式化），并将 `editors/vscode-gift/` 扩展发布至 VS Code Marketplace 与 Open VSX。
- **Zone A/B/C 三区生产宿主适配器**：围绕 Zone A（纯确定性内核）、Zone B（受控状态编排）与 Zone C（外部 I/O 边界防火墙）交付生产级 Rust 宿主适配器，覆盖 PostgreSQL（`sqlx`）、HTTP/gRPC（`reqwest`/`tonic`）、TLS/JWT（`rustls`/`jsonwebtoken`）与幂等事务 Outbox 桥接，确保外部不可信输入严格经由 `Untrusted<T>` 与 `port` 契约进入系统。
- **Criterion 零开销 `<= 1.05x` CI 门禁**：在工作区建立 Criterion 微基准与端到端吞吐测试套件（`just bench`），将编译器默认生成的 Rust-0 产物与等价手写惯用 Rust 实现进行持续对比，在 CI 中强制执行运行时开销 `<= 1.05x`（及零隐式堆分配）的回归阻断门禁（算法与质量标准见 [`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](./docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md) 与 [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](./docs/architecture/RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md)）。

## `v1.0.0` — LTS 语法/ABI 冻结与公开生态（To-Be）

聚焦长期稳定性承诺、自举闭环与开放生态治理：

- **LTS 语法与 ABI 冻结**：冻结 P-1 22 关键字表层语法、核心语义、`giftc` 稳定命令行契约以及 `GFC1`/`GFI1`/`GFTSPAN2`/`GSP2` 证明证书与线缆二进制 ABI；后续演进严格遵循 [语义化版本 2.0.0](https://semver.org/) 与跨版次 `edition` 兼容迁移窗口（详见 [`STABILITY.md`](./STABILITY.md)）。
- **完整 `EB-2` 混合自举与多目标发射**：闭合 Zone A/B/C 混合自举验证与多目标代码发射（`wasm32-wasip2` WIT、`#![no_std]` 与跨语言宿主绑定），归档端到端实证基准。
- **公开包注册表（Public Package Registry）**：上线面向公共社区的 Gift 包注册表服务，集成基于 `pubgrub` 的确定性依赖求解、可复现 `gift.lock` 锁文件、内容寻址校验（`blake3`）、供应链签名与最小权限效应预算审计。

## 版本策略与参与方式

- **诚实演进原则**：本文件为 To-Be 演进路线图，规范条目或里程碑规划的存在不代表对应功能已进入当前实现；每项里程碑仅在实机 CI 全部门禁通过后转入 [`PROJECT_STATUS.md`](./PROJECT_STATUS.md) 与 [`CHANGELOG.md`](./CHANGELOG.md)。
- **历史台账溯源**：早期 45 项工程收口条目的历史记录与归属映射见 [`docs/governance/ENGINEERING_ROADMAP_45_CLOSURE.md`](./docs/governance/ENGINEERING_ROADMAP_45_CLOSURE.md)。
- **反馈与贡献**：欢迎通过 [`CONTRIBUTING.md`](./CONTRIBUTING.md) 与 [`docs/GOVERNANCE.md`](./docs/GOVERNANCE.md) 参与规范评审、编译器实现或形式化证明贡献。
