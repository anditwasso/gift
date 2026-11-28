# Gift 开放缺口与诚实成熟度账本（Open Gaps & Honest Maturity Ledger）

> **`[Temporal Axis: As-Is Open Gaps & Honest Maturity Ledger]`**
> 本文件为 Gift 仓库**唯一权威的开放缺口与工程边界披露账本**，与实时状态快照 [PROJECT_STATUS.md](PROJECT_STATUS.md) 共同定义 **As-Is（当前实测态 `v0.1.0`）**；前瞻规划与阶段切线归属 [ROADMAP.md](ROADMAP.md)（To-Be），安全与信任边界审计入口见 [TRUST_BOUNDARY.md](TRUST_BOUNDARY.md)。

## 1. As-Is（当前实测态 `v0.1.0`）vs Open Gaps（开放缺口）

| 维度 | As-Is（当前实测态 `v0.1.0`） | Open Gaps（当前未闭环或受限项） | 权威真源 / 跟踪入口 |
| :--- | :--- | :--- | :--- |
| **语言表层与 LL(1) 文法** | P-1 22 关键字（`16` 全局 + `4` 上下文 + `2` 循环域）、80 词元、150 条 0 冲突 LL(1) 产生式已按 `ADR-072`/`ADR-074` 冻结 | `GAP-01` 表层量纲数值字面量端到端贯通尚未完全接入原生统一前端 | [docs/spec/ref/tokens.json](docs/spec/ref/tokens.json)、[docs/spec/ref/grammar.ebnf](docs/spec/ref/grammar.ebnf) |
| **单主干编译器与类型检查** | 11 个 Rust 2024 活跃 Crate、`gift.toml [limits.*]` 12 表、6 阶段单主干管线与 9 遍 Rust-0 代码生成已落地 | `GAP-02` 原生 HIR→`FinalParadigmChecker` 适配层与 `GAP-03` 多文件“文件即模块”工作区装配仍在收口 | [BOUNDARY_MANIFEST.json](BOUNDARY_MANIFEST.json)、下文 §2 |
| **独立 Wall 2 TCB** | `crates/gift-verifier` 严格锁定 `{syn, sha2}` 两依赖（纯 SHA-256，禁 `blake3`，零 LOC 上限），实现 `GFC1 v2` 22 操作码 | 无功能阻断缺口；跨版本 `GFC1`/`GFI1`/`GFTSPAN2`/`GSP2` 线协议在 `v1.0.0` 前仍属实验态 | [STABILITY.md](STABILITY.md)、[TRUST_BOUNDARY.md](TRUST_BOUNDARY.md) |
| **内存安全与 `unsafe` 边界** | 全部 11 个活跃 Crate 在非 `wasm32` 目标上强制 `#![forbid(unsafe_code)]` | `crates/gift-client-wasm` 在单线程 `wasm32` 目标存在局部 C-ABI `unsafe` 例外 | 下文 §3.1、[TRUST_BOUNDARY.md](TRUST_BOUNDARY.md) |
| **Lean 4 形式化证明** | `proofs/lean4/Gift/` 下 68 个叶证明模块（实时定理数见只读快照）静态审计保持 `0 sorry` / `0 admit` / `0 custom axiom` | 未安装 `lean`（Lean 4.36.0）二进制的宿主仅能执行静态核验，活体 `lake build` 与内核公理检查须在完整工具链主机复核 | 下文 §3.2、[docs/generated/SSOT_METRICS_SNAPSHOT.md](docs/generated/SSOT_METRICS_SNAPSHOT.md) |
| **诊断注册表覆盖率** | 单一权威四合一诊断注册表共登记 220 条诊断码（`136` 条 `implemented`、`4` 条 `deprecated`） | `80` 条 `status == "pending"` 诊断码为规范预留项，尚未全部由编译器源码发射 | 下文 §3.3、[docs/spec/ref/diagnostics.json](docs/spec/ref/diagnostics.json) |

## 2. 活跃开放缺口明细（`GAP-01`–`GAP-03`）

以下三项缺口最早登记于历史归档文档 [docs/adr/superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md](docs/adr/superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md) §5，其规范层均已由现役 [ADR-072](docs/adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [ADR-074](docs/adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 正式闭合，并在 [BOUNDARY_MANIFEST.json](BOUNDARY_MANIFEST.json) `single_surface_convergence.open_gaps` 中显式跟踪；**规范文本的闭合不代表实现层已全量交付**。

### `GAP-01`：表层量纲数值字面量端到端贯通

- **规范与 ADR 锚点**：[ADR-072](docs/adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)、[ADR-074](docs/adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)、[docs/spec/00_CONSTITUTION_AND_NUMBERS.md](docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[docs/adr/superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md](docs/adr/superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md) §5。
- **源码锚点**：
  - 量纲降级与 $\mathbb{Z}^7$ 阿贝尔校验引擎：[crates/gift-v1-frontend/src/analysis/decimal_units_lowering.rs](crates/gift-v1-frontend/src/analysis/decimal_units_lowering.rs)（`UnitDim`、`UnitDimZ7`）；
  - 原生统一词法、CST 与直接降级路径：[crates/gift-v1-frontend/src/frontend/v27_unified_lexer.rs](crates/gift-v1-frontend/src/frontend/v27_unified_lexer.rs)、[crates/gift-v1-frontend/src/frontend/v27_unified_cst.rs](crates/gift-v1-frontend/src/frontend/v27_unified_cst.rs)、[crates/gift-v1-frontend/src/frontend/v27_unified_direct_lower.rs](crates/gift-v1-frontend/src/frontend/v27_unified_direct_lower.rs)；
  - 解释器同步目标：[crates/gift-v1-frontend/src/codegen/v27_interp.rs](crates/gift-v1-frontend/src/codegen/v27_interp.rs)。
- **当前实测现状**：后端 `decimal_units_lowering.rs` 已具备量纲代数与降级基础设施，但原生统一词法器与 HIR 尚未将带单位后缀的量纲字面量（如 `100USD`、`10.50d`）全链路贯通至 `Decimal<C, scale>` 及 `i128` 标度对齐的 `checked` 运算；`examples/basics/` 中部分金额字段当前仍以 `Int` 过渡。
- **闭合验收条件**：词法支持单位后缀 → `CstType`/`HirType` 接入 `Decimal<C, scale>` → 发射标度对齐 `i128` `checked` 算术并同步解释器 → 强制同名单位加减比较与标度对齐校验。

### `GAP-02`：原生主干管线 HIR 范式类型检查器完整接线

- **规范与 ADR 锚点**：[ADR-072](docs/adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)、[ADR-074](docs/adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)、[docs/spec/M4_SEMANTICS_TYPES_PROOFS.md](docs/spec/M4_SEMANTICS_TYPES_PROOFS.md)、[docs/adr/superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md](docs/adr/superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md) §5。
- **源码锚点**：
  - CLI 检查入口与统一检查管线：[crates/gift-cli/src/cmd/core_cmds.rs](crates/gift-cli/src/cmd/core_cmds.rs)、[crates/gift-v1-frontend/src/frontend/unified_check_pipeline.rs](crates/gift-v1-frontend/src/frontend/unified_check_pipeline.rs)；
  - 单主干 THIR 阶段：[crates/gift-v1-frontend/src/spine/spine_stage3_thir.rs](crates/gift-v1-frontend/src/spine/spine_stage3_thir.rs)；
  - 范式检查器独立实现：[crates/gift-v1-frontend/src/fuzzers/v27_final_paradigm_checker.rs](crates/gift-v1-frontend/src/fuzzers/v27_final_paradigm_checker.rs)（`FinalParadigmChecker`）。
- **当前实测现状**：`FinalParadigmChecker` 已实现独立的 `E-PAR-*` / `E-TYP-*` 族语义规则，但尚未通过原生 HIR→范式检查器适配层完整接入默认 `giftc check` 主干；当前默认管线以各降级阶段的静态义务（操作数相容、未知类型名、未绑定变量、空集合歧义与非穷尽匹配）兜底覆盖常见错误。
- **闭合验收条件**：补齐原生 HIR→`FinalParadigmChecker` 桥接并在 `unified_check_pipeline.rs` 与 `spine_stage3_thir.rs` 中默认启用，消除独立 AST 双轨验证路径。

### `GAP-03`：原生多文件模块与工作区装配层完备化

- **规范与 ADR 锚点**：[docs/spec/M3_SCOPE_MODULE_EDITION.md](docs/spec/M3_SCOPE_MODULE_EDITION.md) §2、[ADR-072](docs/adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)、[ADR-074](docs/adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)、[docs/adr/superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md](docs/adr/superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md) §5。
- **源码锚点**：
  - 模块解析与跨模块链接：[crates/gift-v1-frontend/src/frontend/module_resolver.rs](crates/gift-v1-frontend/src/frontend/module_resolver.rs)、[crates/gift-v1-frontend/src/workspace/cross_module_linker.rs](crates/gift-v1-frontend/src/workspace/cross_module_linker.rs)；
  - 工作区清单与构建编排：[crates/gift-v1-frontend/src/workspace/workspace_manifest.rs](crates/gift-v1-frontend/src/workspace/workspace_manifest.rs)、[crates/gift-v1-frontend/src/workspace/workspace_builder.rs](crates/gift-v1-frontend/src/workspace/workspace_builder.rs)、[crates/gift-v1-frontend/src/spine/spine_workspace_compiler.rs](crates/gift-v1-frontend/src/spine/spine_workspace_compiler.rs)；
  - 多文件夹具：[examples/workspaces/vault_ledger](examples/workspaces/vault_ledger)。
- **当前实测现状**：`gift.toml`（含 12 张 `[limits.*]` 配置表）与工作区构建模块已具备独立结构，但原生单主干前端对多文件“文件即模块”解析与跨文件符号装配的端到端接线尚未完全合一；`examples/workspaces/vault_ledger` 当前保留为多文件兼容夹具。
- **闭合验收条件**：原生单主干编译器直接从 `gift.toml` 入口完成多文件模块图解析、可见性校验与跨文件单主干编译，`examples/workspaces/vault_ledger` 经默认主干全量通过。

## 3. 诚实工程边界与受限核验披露

### 3.1 `wasm32` `unsafe` 局部例外

- **全量非 `wasm32` 目标**：全部 11 个活跃 Rust Crate 强制执行 `#![forbid(unsafe_code)]`，不存在任何原生多线程未定义行为入口。
- **`wasm32` 局部受控例外**：在单线程 `wasm32-unknown-unknown`（且 `not(target_feature = "atomics")`）编译目标下，[crates/gift-client-wasm/src/lib.rs](crates/gift-client-wasm/src/lib.rs) 通过条件属性将 Crate 根切换为 `#![deny(unsafe_code)]`，并将窄作用域 `#[allow(unsafe_code)]` 严格限定于 [crates/gift-client-wasm/src/wasm_abi.rs](crates/gift-client-wasm/src/wasm_abi.rs) 的 C-ABI 线性内存导出薄垫片（`WasmLinearBuf` 的 `unsafe impl Sync` 与 `#[unsafe(no_mangle)]` 导出函数）；核心校验与状态机模块（[crates/gift-client-wasm/src/validator.rs](crates/gift-client-wasm/src/validator.rs)、[crates/gift-client-wasm/src/stale_view.rs](crates/gift-client-wasm/src/stale_view.rs)）保持 100% 安全 Rust。
- **审计入口**：完整的信任边界划分、TCB 依赖审计与 `unsafe` 审查清单见 [TRUST_BOUNDARY.md](TRUST_BOUNDARY.md)。

### 3.2 Lean 4 本机未安装时的静态零 `sorry` 核验边界

- **静态审计覆盖范围**：在未安装 `lean`（Lean 4.36.0，版本锁定于 [proofs/lean4/lean-toolchain](proofs/lean4/lean-toolchain)）二进制的宿主机或受限 CI 环境中，`scripts/check_ssot.py`、`scripts/check_lean_rust_parity.py` 与 `giftc docs-sync` 仅执行文本与结构级静态审计（验证 68 个叶证明模块非注释区 `0 sorry`、`0 admit`、`0 custom axiom`、7 域无环导入 DAG 与关键定理签名对齐）。
- **不可替代边界（`DEL-03`）**：静态零 `sorry` 审计**不等同于** Lean 4 内核类型检查通过。任何涉及形式化证明或公理白名单的正式发布结论，必须在具备 Lean 4.36.0 工具链的主机上实机执行 `lake build` 与 [proofs/lean4/Audit/AxiomCheck.lean](proofs/lean4/Audit/AxiomCheck.lean) 复核（步骤见 [docs/governance/LOCAL_VERIFICATION_CHECKLIST.md](docs/governance/LOCAL_VERIFICATION_CHECKLIST.md)）。

### 3.3 `docs/spec/ref/diagnostics.json` 中 `status == "pending"` 诊断码跟踪入口

- **唯一权威注册表**：[docs/spec/ref/diagnostics.json](docs/spec/ref/diagnostics.json)（`schema: "gift.diagnostics/1"`，四合一收敛后的全工具链唯一诊断注册表）当前共登记 **220** 条诊断码：
  - `implemented`：**136** 条（源码双引号字面量已实测命中）；
  - `pending`：**80** 条（规范已预留但编译器前端/后端尚未发射）；
  - `deprecated`：**4** 条（历史退役诊断码）。
- **核验与跟踪规则**：源码中的双引号诊断码字面量是实现状态的唯一判据。检索全部待实现诊断码时，直接以 [docs/spec/ref/diagnostics.json](docs/spec/ref/diagnostics.json) 中 `"status": "pending"` 过滤为准，不再维护任何独立的 pending 分表。

## 4. 关联权威文档

- [PROJECT_STATUS.md](PROJECT_STATUS.md) — As-Is 实时状态快照（当前已实现与已验证能力）。
- [TRUST_BOUNDARY.md](TRUST_BOUNDARY.md) — TCB 信任边界、Wall 2 `{syn, sha2}` 与 `wasm32` `unsafe` 局部例外审计入口。
- [ROADMAP.md](ROADMAP.md) — Stage Cutlines 与 To-Be 演进路线图（非当前已交付功能）。
- [STABILITY.md](STABILITY.md) — `v0.1.0` 稳定性分层与版次演进契约。
- [docs/generated/SSOT_METRICS_SNAPSHOT.md](docs/generated/SSOT_METRICS_SNAPSHOT.md) — 自动生成的只读实测度量快照。
