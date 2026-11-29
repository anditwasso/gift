# Gift 开放缺口与诚实成熟度账本（Open Gaps & Honest Maturity Ledger）

> **`[Temporal Axis: As-Is Open Gaps & Honest Maturity Ledger]`**
> 本文件为 Gift 仓库**唯一权威的开放缺口与工程边界披露账本**，与实时状态快照 [PROJECT_STATUS.md](PROJECT_STATUS.md) 共同定义 **As-Is（当前实测态 `v0.1.0`）**；前瞻规划与阶段切线归属 [ROADMAP.md](ROADMAP.md)（To-Be），安全与信任边界审计入口见 [TRUST_BOUNDARY.md](TRUST_BOUNDARY.md)，代码布局与十支柱工程标准见 [docs/architecture/ARCHITECTURE_STANDARD.md](docs/architecture/ARCHITECTURE_STANDARD.md) 第 13–14 节与 [docs/DOMAIN_OWNERSHIP.toml](docs/DOMAIN_OWNERSHIP.toml)。

## 1. As-Is（当前实测态 `v0.1.0`）vs Open Gaps（开放缺口）

| 维度 | As-Is（当前实测态 `v0.1.0`） | Open Gaps（当前未闭环或受限项） | 权威真源 / 跟踪入口 |
| :--- | :--- | :--- | :--- |
| **语言表层与 LL(1) 文法** | P-1 22 关键字（`16` 全局 + `4` 上下文 + `2` 循环域）、80 词元、150 条 0 冲突 LL(1) 产生式已按 `ADR-072`/`ADR-074` 冻结；支持一等函数类型 `Fn(A) -> B`（`CstType`）；Wave 1 已落盘 `\|\|` 无参 Lambda 上下文前缀解析与 `LL1_PIPE_DISAMBIGUATION_TABLE`；`GAP-01` 表层量纲数值字面量已端到端贯通 | `\|\|` 上下文消歧与 CST 回归已落盘，待单线程终极验收链实跑（`GIFT-GAP-SEMANTICS`）；`GAP-01` 已闭合见下文 §2 | [docs/spec/ref/tokens.json](docs/spec/ref/tokens.json)、[docs/spec/ref/grammar.ebnf](docs/spec/ref/grammar.ebnf) |
| **单主干编译器与类型检查** | 14 个 Rust 2024 活跃 Crate（11 核心/产品 Crate + 迁出 `gift-diagrams`/`gift-fuzzers`/`gift-interop` 叶子 Crate，保留 6 阶段高内聚与 `ir_view` 只读边界）、`gift.toml [limits.*]` 12 表、6 阶段单主干管线与 9 遍 Rust-0 代码生成已落地；Wave 1–3 已落盘 R1 双发射器 `GiftFault`/`GiftFailure<E>` 与 `E-CGN-ARITH-UNPROVEN`、R2 canonical `Program`（`Type::Fn`/成员/默认值/不变量）与 THIR/MIR/Stage 5 透传、19 模块 VM/Rust-0 标准库双端实现与 58 模块差分测试、以及 `three_zone/mod.rs:97-105` 真实消费 `outlining.outlined_program` 与 `+1` 栈深校验；`GAP-02` 与 `GAP-03` 已闭合 | `GIFT-GAP-OUTLINING` 已同步为待验证（代码已落盘：`three_zone/mod.rs:97-105` 已真实消费 `outlining.outlined_program` 并校验 `+1` 栈深，待终极验收链实跑）；Wave 1–3 全部落盘项待单线程终极验收链同树实跑 | [BOUNDARY_MANIFEST.json](BOUNDARY_MANIFEST.json)、[docs/architecture/ARCHITECTURE_STANDARD.md](docs/architecture/ARCHITECTURE_STANDARD.md) 第 13–14 节、[docs/architecture/WAVE37_39_CLOSEOUT_DECISIONS.md](docs/architecture/WAVE37_39_CLOSEOUT_DECISIONS.md) |
| **独立 Wall 2 TCB** | `crates/gift-verifier` 严格锁定 `{syn, sha2}` 两依赖（纯 SHA-256，禁 `blake3`，零 LOC 上限），实现 `GFC1 v2` 22 操作码；Wave 1–2 已落盘跨 crate 模块树解析、Tarjan SCC 环检与逆拓扑栈界分析（`cross_crate.rs`）、Alethe→GFC1 翻译器（`alethe_to_gfc1.rs`）以及 `GFTSPAN2` 单一生产编码与 DAP/LSP 消费 | 跨版本 `GFC1`/`GFI1`/`GFTSPAN2`/`GSP2` 在 `v1.0.0` 前仍属实验态；Wave 1–2 跨 crate Wall 2 验证、Alethe 验签与 `GFTSPAN2` 黄金向量三方对拍已落盘，待单线程终极验收链实跑 | [STABILITY.md](STABILITY.md)、[TRUST_BOUNDARY.md](TRUST_BOUNDARY.md)、[docs/architecture/WAVE37_39_CLOSEOUT_DECISIONS.md](docs/architecture/WAVE37_39_CLOSEOUT_DECISIONS.md) |
| **内存安全与确定性门禁** | 全部 14 个活跃 Crate 在非 `wasm32` 目标上强制 `#![forbid(unsafe_code)]`；全部活跃 Crate 非测试构建强制零 panic Clippy deny 门禁，配合根 [Cargo.toml](Cargo.toml) `[workspace.lints.clippy]`、[deny.toml](deny.toml) 与 [scripts/check_ssot.py](scripts/check_ssot.py) **`45/45`** 机械化 SSOT 工程宪法门禁；历史基线全工作区实测 **`2,076+`** 项 Rust 测试 `0` 失败 | `crates/gift-client-wasm` 在单线程 `wasm32` 目标存在局部 C-ABI `unsafe` 例外；Wave 1–3 新增与拆分代码后的全量 `cargo test`/`clippy` 待单线程终极验收链复跑 | 下文 §3.1、[TRUST_BOUNDARY.md](TRUST_BOUNDARY.md)、[docs/DOMAIN_OWNERSHIP.toml](docs/DOMAIN_OWNERSHIP.toml) |
| **Lean 4 形式化证明** | `proofs/lean4/Gift/` 下 **71** 个叶证明模块、**1,546** 条 theorem/lemma；历史基线已用 Lean 4.36.0 完成 `lake build`（165 个目标）和 `Audit.AxiomCheck`，静态审计为 `0 sorry` / `0 admit` / `0 custom axiom` | 未安装 Lean 4.36.0 的其他宿主仍只能执行静态审计（DEL-03）；Wave 2 更新后的 `Gift70` 同树 `lake build` 与公理复核归属 `GIFT-GAP-PROOFS` 待验证 | 下文 §3.2、[docs/generated/SSOT_METRICS_SNAPSHOT.md](docs/generated/SSOT_METRICS_SNAPSHOT.md) |
| **诊断注册表覆盖率** | 单一权威四合一诊断注册表共登记 231 条诊断码（`227` 条 `implemented`、`0` 条 `pending`、`4` 条 `deprecated`），由 [scripts/check_ssot.py](scripts/check_ssot.py) Check 26 强制门禁；Wave 1 已在 CLI 诊断结构补齐 `DiagnosticSpan` | 无待实现诊断码缺口（`0 pending`）；新增 `E-CGN-ARITH-UNPROVEN` 与结构化 span 回归待单线程终极验收链实跑 | 下文 §3.3、[docs/spec/ref/diagnostics.json](docs/spec/ref/diagnostics.json) |
| **供应链构建溯源与 PQC 托管** | 已有域分离 SHA-256 Merkle、SLSA Provenance v1.0、DSSE、CycloneDX、PQC `AlgId`、`zeroize` 与静态门禁 | 真实 KMS/HSM、发布签名链与 Sigstore/Rekor 透明日志、ARM/RISC-V 实机及 Windows MSVC / Linux musl 构建机归属**具名外部阻塞**（见 §3.8） | 下文 §3.4 & §3.8、[ROADMAP.md](ROADMAP.md)、[TRUST_BOUNDARY.md](TRUST_BOUNDARY.md) |

## 2. 已闭合历史缺口归档（`GAP-01`–`GAP-03`）

以下三项缺口最早登记于历史归档文档 [docs/adr/superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md](docs/adr/superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md) §5，其规范层由现役 [ADR-072](docs/adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [ADR-074](docs/adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) 正式闭合，实现层亦已全部合入单主干编译器并通过端到端验证。三项缺口已在 [BOUNDARY_MANIFEST.json](BOUNDARY_MANIFEST.json) 中移出活跃 `open_gaps` 并归档至 `closed_gaps`。

### `GAP-01`（已闭合）：表层量纲数值字面量端到端贯通

- **状态**：**已闭合（Closed / Implemented）**
- **规范与 ADR 锚点**：[ADR-072](docs/adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)、[ADR-074](docs/adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)、[docs/spec/00_CONSTITUTION_AND_NUMBERS.md](docs/spec/00_CONSTITUTION_AND_NUMBERS.md)、[docs/adr/superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md](docs/adr/superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md) §5。
- **已落地源码锚点**：
  - 量纲解析与 $\mathbb{Z}^7$ 标度对齐算术引擎：[crates/gift-v1-frontend/src/analysis/lowering/decimal_units_lowering.rs](crates/gift-v1-frontend/src/analysis/lowering/decimal_units_lowering.rs)（`ParsedUnitLiteral`、`parse_unit_literal`、`unit_dim_for_suffix`、`align_scales_i128`、`check_same_unit`、`checked_unit_add`/`sub`/`cmp`/`mul`/`div`/`rem`、`format_decimal_value`、`ERR_NUM_UNIT_MISMATCH`）；
  - 原生统一词法、CST 与直接降级路径：[crates/gift-v1-frontend/src/frontend/unified_lexer.rs](crates/gift-v1-frontend/src/frontend/unified_lexer.rs)（`lex_bytes`、`lex_bytes_strict_p1`）、[crates/gift-v1-frontend/src/frontend/unified_cst/mod.rs](crates/gift-v1-frontend/src/frontend/unified_cst/mod.rs)（`parse_cst_unit_literal`）、[crates/gift-v1-frontend/src/frontend/unified_direct_lower/mod.rs](crates/gift-v1-frontend/src/frontend/unified_direct_lower/mod.rs)；
  - 解释器同步落地：[crates/gift-v1-frontend/src/codegen/targets/interp.rs](crates/gift-v1-frontend/src/codegen/targets/interp.rs)。
- **闭合结论**：表层带单位后缀与小数点量纲字面量（如 `100USD`、`10.50d`）已实现词法切分 → CST/HIR `Decimal<C, scale>` 表示 → `i128` 标度对齐 `checked` 算术与同名单位加减比较校验（跨单位返回 `E-NUM-UNIT-MISMATCH`）→ 解释器同步执行的全链路贯通。

### `GAP-02`（已闭合）：原生主干管线 HIR 范式类型检查器完整接线

- **状态**：**已闭合（Closed / Implemented）**
- **规范与 ADR 锚点**：[ADR-072](docs/adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)、[ADR-074](docs/adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)、[docs/spec/M4_SEMANTICS_TYPES_PROOFS.md](docs/spec/M4_SEMANTICS_TYPES_PROOFS.md)、[docs/adr/superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md](docs/adr/superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md) §5。
- **已落地源码锚点**：
  - 原生 HIR→范式检查器桥接：[crates/gift-v1-frontend/src/analysis/dst/unified_paradigm_checker/mod.rs](crates/gift-v1-frontend/src/analysis/dst/unified_paradigm_checker/mod.rs)（`check_hir_with_final_paradigm`、`FinalParadigmChecker`）；
  - CLI 检查入口、统一检查管线与 THIR 阶段接线：[crates/gift-cli/src/cmd/core_cmds.rs](crates/gift-cli/src/cmd/core_cmds.rs)、[crates/gift-v1-frontend/src/frontend/unified_check_pipeline/mod.rs](crates/gift-v1-frontend/src/frontend/unified_check_pipeline/mod.rs)（`guard_legacy_ir_mode`）、[crates/gift-v1-frontend/src/spine/stages/spine_stage3_thir/mod.rs](crates/gift-v1-frontend/src/spine/stages/spine_stage3_thir/mod.rs)。
- **闭合结论**：原生 HIR（`crate::Program`）已通过 `check_hir_with_final_paradigm` 默认接入 `unified_check_pipeline/mod.rs` 与 `spine_stage3_thir/mod.rs`，默认 `giftc check` 单主干全量执行 `E-PAR-*` / `E-TYP-*` 范式语义校验，消除独立 AST 双轨验证路径。

### `GAP-03`（已闭合）：原生多文件模块与工作区装配层完备化

- **状态**：**已闭合（Closed / Implemented）**
- **规范与 ADR 锚点**：[docs/spec/M3_SCOPE_MODULE_EDITION.md](docs/spec/M3_SCOPE_MODULE_EDITION.md) §2、[ADR-072](docs/adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)、[ADR-074](docs/adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)、[docs/adr/superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md](docs/adr/superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md) §5。
- **已落地源码锚点**：
  - 文件即模块解析与通配导入门禁：[crates/gift-v1-frontend/src/frontend/module_resolver.rs](crates/gift-v1-frontend/src/frontend/module_resolver.rs)（`derive_module_name_from_path`、`is_private_ident`、`is_companion_test_file`、`validate_no_wildcard_import`、`ERR_MOD_WILDCARD_IMPORT_FORBIDDEN`）；
  - 跨模块严格链接与可见性/DAG 校验：[crates/gift-v1-frontend/src/workspace/cross_module_linker.rs](crates/gift-v1-frontend/src/workspace/cross_module_linker.rs)（`link_modules_strict`、`check_visibility_escapes`、`ERR_VIS_ESCAPE`、`check_wildcard_imports`、`validate_package_dependency_dag`、`ERR_PKG_CYCLIC_DEPENDENCY`、`validate_diamond_dependencies`、`PackageDepPin`）；
  - 工作区发现、清单编排与单主干多文件编译：[crates/gift-v1-frontend/src/workspace/workspace_manifest/mod.rs](crates/gift-v1-frontend/src/workspace/workspace_manifest/mod.rs)、[crates/gift-v1-frontend/src/workspace/workspace_builder/mod.rs](crates/gift-v1-frontend/src/workspace/workspace_builder/mod.rs)（`discover_workspace_from_manifest_dir`、`DiscoveredWorkspace`）、[crates/gift-v1-frontend/src/spine/stages/spine_workspace_compiler/mod.rs](crates/gift-v1-frontend/src/spine/stages/spine_workspace_compiler/mod.rs)（`compile_workspace_from_manifest_dir`、`run_workspace_from_manifest_dir_on_vm`）；
  - 多文件夹具：[examples/workspaces/vault_ledger](examples/workspaces/vault_ledger)。
- **闭合结论**：原生单主干编译器已可直接从 `gift.toml` 入口完成多文件模块发现、可见性逃逸与通配符导入拒绝、依赖 DAG / 菱形依赖校验及跨文件单主干编译与 VM 执行。

## 3. 诚实工程边界与受限核验披露（当前唯一活跃边界）

### 3.1 `wasm32` `unsafe` 局部例外

- **全量非 `wasm32` 目标**：全部 14 个活跃 Rust Crate 强制执行 `#![forbid(unsafe_code)]`，不存在任何原生多线程未定义行为入口。
- **`wasm32` 局部受控例外**：在单线程 `wasm32-unknown-unknown`（且 `not(target_feature = "atomics")`）编译目标下，[crates/gift-client-wasm/src/lib.rs](crates/gift-client-wasm/src/lib.rs) 通过条件属性将 Crate 根切换为 `#![deny(unsafe_code)]`，并将窄作用域 `#[allow(unsafe_code)]` 严格限定于 [crates/gift-client-wasm/src/wasm_abi.rs](crates/gift-client-wasm/src/wasm_abi.rs) 的 C-ABI 线性内存导出薄垫片（`WasmLinearBuf` 的 `unsafe impl Sync` 与 `#[unsafe(no_mangle)]` 导出函数）；核心校验与状态机模块（[crates/gift-client-wasm/src/validator.rs](crates/gift-client-wasm/src/validator.rs)、[crates/gift-client-wasm/src/stale_view.rs](crates/gift-client-wasm/src/stale_view.rs)）保持 100% 安全 Rust。
- **审计入口**：完整的信任边界划分、TCB 依赖审计与 `unsafe` 审查清单见 [TRUST_BOUNDARY.md](TRUST_BOUNDARY.md)。

### 3.2 Lean 4 缺席宿主的静态零 `sorry` 核验边界

- **当前工作树实机证据**：已安装并锁定 Lean 4.36.0；新增 `Gift70_OutliningAnd3ZoneClosure.lean` 已进入七域 Integration DAG，历史基线 `lake build` 全部 **165** 个目标通过。`audit_lean_quality.py` 扫描 71 个叶模块、1,546 条定理且报告零 `sorry`/`admit`/自定义公理；`check_lean_rust_parity.py` 的 7 轴对齐检查通过。
- **静态审计覆盖范围**：在未安装 `lean` 二进制的其他宿主机或受限 CI 环境中，`scripts/check_ssot.py`、`scripts/check_lean_rust_parity.py` 与 `giftc docs-sync` 只执行文本与结构级审计；它们不能替代 Lean 内核对当前证明的类型检查。历史 69 模块 / 1,503 定理提交 `5d7f1f52` 的旧构建数据只作为历史基线，不作为本工作树证据。
- **不可替代边界（`DEL-03`）**：静态零 `sorry` 审计**不等同于** Lean 4 内核类型检查通过。任何后续涉及形式化证明或公理白名单的变更，仍须在具备 Lean 4.36.0 工具链的主机上实机执行 `lake build` 与 [proofs/lean4/Audit/AxiomCheck.lean](proofs/lean4/Audit/AxiomCheck.lean) 复核（步骤见 [docs/governance/LOCAL_VERIFICATION_CHECKLIST.md](docs/governance/LOCAL_VERIFICATION_CHECKLIST.md)）。

### 3.3 `docs/spec/ref/diagnostics.json` 诊断码实现覆盖率（已清零 `pending`）

- **唯一权威注册表**：[docs/spec/ref/diagnostics.json](docs/spec/ref/diagnostics.json)（`schema: "gift.diagnostics/1"`，四合一收敛后的全工具链唯一诊断注册表）当前共登记 **231** 条诊断码：
  - `implemented`：**227** 条（Check 26 全量实测命中）；
  - `pending`：**0** 条（已全量清零，由 [scripts/check_ssot.py](scripts/check_ssot.py) Check 26（`45/45` 门禁之一）强制门禁零回流）；
  - `deprecated`：**4** 条（历史退役诊断码）。
- **核验与跟踪规则**：源码中的双引号诊断码字面量是实现状态的唯一判据；任何新增规范诊断码须同步在编译器源码发射并通过 Check 26 校验，不再维护任何独立的 pending 分表。

### 3.4 `ROADMAP.md` 前瞻边界（构建溯源、PQC 签发与线协议稳定化）

- **构建溯源和 PQC 托管边界**：仓库提供溯源数据结构与校验原语。现行等级验收和外部签发责任见 [TRUST_BOUNDARY.md](TRUST_BOUNDARY.md) 的 Step 4。
- **线协议版本稳定性**：`GFC1` / `GFI1` / `GFTSPAN2` / `GSP2` 在 `v1.0.0` 正式冻结前仍属实验态（详见 [STABILITY.md](STABILITY.md)）。

### 3.5 可执行子集边界：集合字面量、下标与循环控制（Wave 20 已闭合）

- **状态**：**已闭合（Closed in Wave 20）**
- **As-Is**：Stage-6 参考解释器（`gift-vm`）与 Rust-0 代码生成（`spine/passes/rust0_pass`）已完整覆盖集合字面量（`__list`/`__map`/`__set`）、经 `core_m0::verified_index` 边界核验的安全下标读写与 `break`/`continue` 有界循环控制；[examples/basics/00_hello_console.gift](examples/basics/00_hello_console.gift) 同步补充显式 Zone C `std.console.Console` 能力入口。
- **保留诚实边界**：Wall 2 仍对非字面量动态循环界与未经 `core_m0::verified_index` 核验的裸下标保持失败关闭（`E-CGN-P1-UNSUPPORTED-LOOP-BOUND` 等），且内置 `58` 个 `std/*.gift`（`std.*`）模块中的 Zone C 外部端口在运行态须通过 `giftc run` 真实强制执行的 Deno 风格 `--allow-*` 能力标志或显式 `impl <Name>Effect` 宿主适配器授权，不得静默绕过 `port` 边界。

### 3.6 MVS-2A 语义范式检查器接入 P-1 Stage 3（Wave 20 已闭合）

- **状态**：**已闭合（Closed in Wave 20）**
- **As-Is**：`analysis/dst/unified_paradigm_checker` 已补齐全部四项 P-1 IR 归一化视图（`Ok(x)` 与 `Outcome<...>` 统一、名义 `unit` 的 `i128` 擦除视图比较、泛型参数统一、以及有界循环外声明/循环内累加 `bind` 槽位识别），正式接入 P-1 Stage 3（`check_p1_program_to_thir`）。
- **单一真源去重**：已移除 `spine/stages/spine_driver/surface_checks.rs` 中的临时重复兜底规则，消除 MVS-2A 约束双轨真相，正负两侧继续由 [examples/](examples/) 全量正例与 [tests/ui/fail/reject_immutable_rebind.gift](tests/ui/fail/reject_immutable_rebind.gift) 回归钉住。

### 3.7 执行闭环、真实调试/REPL、国际标准升级与 `sota-wheels` CI 验证（已闭合）

- **状态**：**已闭合（Closed / Implemented）**
- **嵌入式 `std.*` 解析、VM 分派与 Rust-0 宿主适配器**：`surface_checks.rs` 与 `program_lower.rs` 已完成真实 `bind std.*` 内置标准库解析与链接；`gift-vm` 已落地 `VmOp::CallStdIntrinsic` 内建指令分派；Rust-0 代码生成已支持 `std.*` 发射与具体 `impl <Name>Effect` 宿主适配器；`giftc run` 对 Deno 风格 `--allow-*` 能力标志执行真实运行态拦截与授权校验。
- **真实字节码调试与 REPL**：`giftc debug --dap` 已接入 `gift-vm::debug::VmSession` 真实字节码单步执行与 `K=256` 检查点时间旅行，并提供 Mode B 原生 `lldb-dap` / `gdb -i=dap` `GFTSPAN2` 源码映射代理；`giftc repl` 支持真实求值结果输出、真实 `:type` / `:ir` 检视与 `:save` / `:load` 绑定持久化；CLI 提供两级 `--help` / `--help-all` 视图。
- **旗舰应用端到端核验与国际标准升级**：`examples/showcase/` 下全部 4 个 100% Gift 旗舰应用（`01_logfmt_cli`、`02_ledger_api_service`、`03_wasm_form_validator`、`04_embedded_pid_controller`）已在 `conformance_e2e.rs` 中经完整 `spine_p1_check_source` 核验；CI 已启用 `sota-wheels` 特性验证；标准库与编解码核已升级覆盖 `RFC 3339`、`ISO 8601`、`RFC 9557`、45+ `ISO 4217`、`IEEE 1788`、`BigInt`、`RFC 6902`、`RFC 4180`、`RFC 8259`/`7493`、`SPDX`、`PURL` 与 `RFC 9839`；形式化证明库当前含 **71** 个 Lean 4 叶模块。
- **保留诚实边界**：`HB-01..08` 理论/物理边界、`v1.0.0` 前实验态线协议、外部 HSM/KMS 与 Sigstore/Rekor 托管边界以及 `DEL-03` 均维持不变。

### 3.8 历史义务的现行状态与验收边界（Wave 2 Track 10 + Wave 3 Track 5 精准回写）

2026-11-30 的 Wave 2 Track 10（Phase L）与 Wave 3 Track 5 深度文档审计覆盖提交 `e25fdf2ddec9631b24502afb98f68ac2ebda59f1`（Wave 1）及工作树内并行落盘的 Wave 2–3 代码与测试资产，将 71 项历史义务（`H45×45` + `W37×10` + `W38×10` + `W39×6`）与 14 个架构缺口 ID 100% 绑定至 [需求追踪矩阵 §3](docs/governance/REQUIREMENTS_TRACEABILITY_MATRIX.md#3-历史工程义务与现行消费者映射wave-2-track-10-精准回写) 及 [全系统状态总表 §四](docs/MASTER_STATUS_TABLE.md#四wave-2-track-10-历史义务架构缺口与具名外部阻塞状态总览phase-l-精准回写)。§2 的 `GAP-01`–`GAP-03` 和 §3.5–3.7 的已闭合记录保留原有范围和历史证据，新输入、后端、目标与协议组合按下表重新验收。

> **严格停止条件铁律**：本轮严格执行纯文档/清单/脚本同步，**未运行任何编译或测试验收链**（未运行 `cargo` / `rustc` / `lake` / `python3` 验收脚本），因此**绝不虚假签发任何「已验证」条目（`已验证 = 0`）**。凡已在 Wave 1–3 完成代码落盘与单元测试编写者，严格标注为「**待验证（代码已落盘，待单线程终极验收链实跑）**」并绑定精确 `file:line` 证据；凡受限于外部硬件、构建机、密钥服务或发布凭据者，准确标注为「**具名外部阻塞**」并逐项写明缺失资源与已完成本地部分。**全仓残余「待实现」与「状态不明」行均已彻底清零（`0`）**。

#### 3.8.1 14 个架构缺口（`GIFT-GAP-*`）精准状态表

| 义务 ID | 当前状态 | 精确 `file:line` 已落盘证据 / 残余缺口 / 具名外部阻塞明细 | 关闭所需证据 |
| :--- | :--- | :--- | :--- |
| `GIFT-GAP-HISTORY` | 待验证（代码已落盘，待单线程终极验收链实跑） | 71 项历史义务与 14 个 Gap ID 已在 `docs/governance/REQUIREMENTS_TRACEABILITY_MATRIX.md` §3 完成 100% 逐行落位，基线对齐 `e25fdf2ddec9631b24502afb98f68ac2ebda59f1`（全部本地 refs 1,585 提交 / HEAD 376 提交）；旧入口引用闭包与逐提交行为审查记录待终极验收链复核 | 终极验收链复跑 `docs-sync --verify-ssot` 与全 refs 提交映射归档，退役项引用闭包归零 |
| `GIFT-GAP-SEMANTICS` | 待验证（代码已落盘，待单线程终极验收链实跑） | **已落盘（R1 双发射器统一失败通道 + R2 canonical `Program` 成员/不变量贯通 + `\|\|` CST 消歧）**：① R1：`rust0_pass/mod.rs:63,89-109`、`rust0_pass/ir_emit.rs:633,677,882,956,2248`、`rust0_pass/layout.rs:1085,1123,1884-1897`、`rust0_pass/surface_emit.rs:110,1468,1703`、`rust0_pass/tests.rs:120-155,744-753,1677`、`spine_stage6_rust0/mod.rs:55,313-357`、`expr_emit.rs:34,549,665`；② R2：`ir_core.rs:432-463`、`program_lower.rs:214,390-396,2430-2433,2759-2840`、`spine_stage3_thir/type_members.rs:26-139`、`spine_stage4_mir/type_members.rs:24-209`、`spine_stage5_verify/type_invariants.rs:36-63`；③ `\|\|` 消歧：`unified_cst/expr_parser.rs:502,645`、`static_checks.rs:805-918` | 终极验收链同树通过 WF-02/10/12、三向溢出/语义差分与构造点 `__check_invariants` 正负回归 |
| `GIFT-GAP-WALL2` | 待验证（代码已落盘，待单线程终极验收链实跑） | **已落盘**：`crates/gift-verifier/src/rust0_ast_verifier/cross_crate.rs:42,99,186-219,243-366,488,1095-1223,2349-2422`（`verify_rust0_workspace`、跨 crate 模块树解析、`tarjan_scc` / `verify_acyclic_tarjan` 环检、逆拓扑帧与调用栈累计 `StackBoundEvidence`、目标 ABI 布局 `AbiMetrics` / `TypeLayout`）；主验证器接线 `rust0_ast_verifier.rs:1076-1077`、`tree_stack.rs`、`error_codes.rs`；`{syn, sha2}` 纯 SHA-256 锁定未变 | 终极验收链实跑 `gift-verifier` 全量跨 crate 单测与 `giftc build` 产物独立验证，凭据与最终源码/产物绑定 |
| `GIFT-GAP-OUTLINING` | 待验证（代码已落盘：`three_zone/mod.rs:97-105` 已真实消费 `outlining.outlined_program` 并校验 `+1` 栈深，待终极验收链实跑） | **已落盘**：`crates/gift-v1-frontend/src/codegen/rust0/rust0_semantic_outliner.rs:628`（`outline_program`）与 `crates/gift-v1-frontend/src/codegen/rust0/three_zone/mod.rs:97-105` 已真实消费 `outlining.outlined_program`（传入 `emit_partitioned_rust0_items`）并强制校验 `outlining.max_stack_depth_delta <= 1`（`ERR_OUTLINE_STACK_DEPTH_EXCEEDED`），待单线程终极验收链实跑 | 终极验收链实跑外提消费路径，验证支配/活跃性、早退/效果/借用保持及重算后调用图 `+1` 栈界 |
| `GIFT-GAP-PROOFS` | 待验证（代码已落盘，待单线程终极验收链实跑） | **已落盘**：`proofs/lean4/Gift/Integration/Gift70_OutliningAnd3ZoneClosure.lean:56-479`（全仓 71 叶模块 / 1,546 定理 / 0 sorry）；独立 Alethe→GFC1 翻译器 `crates/gift-verifier/src/alethe_to_gfc1.rs:24-180,452-457,1506,1569`；SMT 有界进程池 `crates/gift-verifier/src/smt_worker_pool/pool.rs:34-220`、`in_memory.rs:204-222` | 终极验收链实跑 Lean 4.36.0 `lake build`、`Audit.AxiomCheck`、`check_lean_rust_parity.py` 同树向量与伪证书拒绝实测 |
| `GIFT-GAP-STDLIB` | 待验证（代码已落盘，待单线程终极验收链实跑） | **已落盘**：VM 侧 19 模块单一 `StdBinding` 表与执行器 `crates/gift-vm/src/stdlib/mod.rs:152-200,454-595`、`data.rs`、`numerics.rs`、`systems.rs`、`tests.rs`；Rust-0 侧 19 模块按需裁剪垫片 `crates/gift-v1-frontend/src/codegen/rust0/std_shims.rs:47-128,1500-1562`；58 模块差分测试 `crates/gift-v1-frontend/tests/std_58_differential_oracle.rs:55-604`；PubGrub `crates/gift-ops/src/pkg_resolver/pubgrub_bridge.rs:27-216`；9 项编解码标准 `crates/gift-codec/src/standards/mod.rs`、`ucum.rs`、`hkdf_hmac_rfc5869.rs`、`http_sig_rfc9421.rs`、`unicode_standards.rs` | 终极验收链实跑 58 模块差分 Oracle、19 内建 VM/Rust-0 对拍与 `sota-wheels` 特性矩阵 |
| `GIFT-GAP-CAPABILITIES` | 待验证（代码已落盘，待单线程终极验收链实跑） | **已落盘**：Zone C 生产适配器与防火墙 `crates/gift-runtime-ledger/src/distributed/zone_c_host_adapters/sota_production_adapters.rs:30-465`（`run_firewalled`、`JiffClockAdapter`、`RustDecimalAdapter`、`SotaCryptoAdapter`、`ReqwestHttpAdapter`）；能力策略与单调衰减 `crates/gift-security/src/capability_policy.rs`、`zone_c_firewall.rs`；结构化并发桥 `crates/gift-runtime-ledger/src/distributed/cps_async_bridge.rs:1122-1197`（`TokioCpsFuture`、`EmbassyCpsTask`） | 终极验收链实跑默认拒绝、子作用域衰减、真实参数化 SQL/TLS/RPC/租户隔离与 FFI panic 防火墙正负回归 |
| `GIFT-GAP-PERSISTENCE` | 待验证（代码已落盘，待单线程终极验收链实跑） | **已落盘**：WAL 提交边界故障注入与前缀恢复 `crates/gift-runtime-ledger/src/distributed/wal_recovery.rs:31-86,242`（`DurableWal`、`CommitBoundaryFault`、`recover_wal_prefix`）；持久 CPS `crates/gift-runtime-ledger/src/distributed/cps_async_bridge.rs:15-62,947-1197`；DST 1000 种子与 `ddmin` 缩例 `crates/gift-runtime-ledger/src/distributed/dst_1000_harness.rs:37-386,739-921`；`GFTREC01` 回放测试 `crates/gift-runtime-ledger/src/distributed/gftrec01_replay/tests.rs` | 终极验收链实跑 WAL 逐提交边界断电恢复、持久 CPS 重启前缀、DST+`ddmin` 同种子最小复现与 `GFTREC01` 对拍 |
| `GIFT-GAP-TOOLS` | 待验证（代码已落盘，待单线程终极验收链实跑） | **已落盘（R3 诊断 span + GFTSPAN2 单一线协议）**：`crates/gift-cli/src/lib.rs:107-123`（`CheckDiagnostic.span`）、`crates/gift-cli/src/tools/cli_envelope.rs:117-123`（`CliDiagnosticEntry.span`）、`core_pipeline.rs`、`surface_checks.rs`、`hir_bridge.rs`；`crates/gift-codec/src/wire_types.rs:33-39`（`MAGIC_GFTSPAN2`）、`crates/gift-v1-frontend/src/workspace/wire_contracts.rs:170,228-233,328-404`、`workspace_builder/pipeline.rs:17,416`；DAP/LSP/REPL/Watch 消费 `native_dap_proxy.rs:92,627-701`、`dap_server.rs`、`lsp/server/mod.rs:42,271-402,744`、`repl/session.rs`、`cmd/watch_cmds.rs` | 终极验收链实跑 WF-05/06/07/08/12、`GFTSPAN2` 生产者/解码器/黄金向量三方逐字节一致、100K LOC 基准与跨进程缓存失效回归 |
| `GIFT-GAP-TARGETS` | 具名外部阻塞 | **缺失外部设备/构建机**：① ARM Cortex-M / RISC-V 物理实机或锁定硬件仿真器（`H45-33` 真实机器栈与 ELF 实机执行）；② Windows MSVC（`x86_64-pc-windows-msvc`）、Linux musl（`x86_64-unknown-linux-musl`）与 ARM64 独立构建机（`H45-38`）。**已完成本地部分**：`crates/gift-client-wasm/src/{lib.rs,wasm_abi.rs,validator.rs,stale_view.rs}`、`tests/wasm_abi_live_e2e.rs`、`crates/gift-v1-frontend/src/spine/passes/multitarget_codegen/{nostd_backend.rs,wasm_wit_backend.rs}`、`crates/gift-verifier/src/rust0_ast_verifier/cross_crate.rs:42-219`（本地 Wasm/GFPLG1 部分待终极验收链复跑） | 获取 ARM/RISC-V 实机及 Windows MSVC / Linux musl / ARM64 锁定构建机后产出 ELF/机器栈与跨平台执行报告 |
| `GIFT-GAP-VERIFICATION` | 待验证（代码已落盘，待单线程终极验收链实跑） | **已落盘**：12 条实时工作流验收脚本与 WF-12 零 `pending_actions` + `GFTSPAN2` 魔数断言 `scripts/verify_all_workflows.py:75,417-1270`；58 模块标准库差分 Oracle `crates/gift-v1-frontend/tests/std_58_differential_oracle.rs:55-604`；WF-11 控制平面修复 `crates/gift-ops/src/control_plane_rt.rs`（`cb8c0b00`）；45/45 SSOT 门禁 `scripts/check_ssot.py`、`scripts/verify_all.sh` | 终极验收链单线程实跑 `just check`（45/45）、WF-01..12（12/12 全绿）、`rustfmt --check`、`docs-sync --verify-ssot` 与 fuzz/长时 DST 结算 |
| `GIFT-GAP-TOPOLOGY` | 待验证（代码已落盘，待单线程终极验收链实跑） | **已落盘（Wave 3 11-crate → 14-crate 物理拆分治理同步）**：只读稳定值类型 IR 视图 `crates/gift-v1-frontend/src/ir_view.rs:21-450`（`ProgramView`、`RecordView`、`EnumView`、`FunctionView`）；14-crate 拓扑登记（迁出 `gift-diagrams`/`gift-fuzzers`/`gift-interop`，`gift-fuzzers` 排除在 `default-members` 之外）与动态 SSOT 门禁已同步至 `BOUNDARY_MANIFEST.json`、`docs/DOMAIN_OWNERSHIP.toml`、`scripts/check_ssot.py`（Checks 1/2/18/25/35a）、`docs/architecture/WAVE37_39_CLOSEOUT_DECISIONS.md` 裁决 #3 | 终极验收链输出 14-crate Cargo 解析与 feature 闭包、无环实测、`default-members` 排除校验及 45/45 SSOT 实跑 |
| `GIFT-GAP-SUPPLYCHAIN` | 具名外部阻塞 | **缺失外部服务/凭据/硬件**：① 真实发布签名私钥/OIDC 凭据与透明日志服务（Sigstore / Fulcio / Rekor，阻塞 `H45-35`、`W39-S6`）；② 跨环境独立引导重建宿主（阻塞 `H45-27` 跨环境 DDC）；③ 物理隔离目标硬件 `dudect` 实测机（阻塞 `H45-28`）。**已完成本地部分**：`zeroize` 与常量时间比较（`crates/gift-security/src/lib.rs:242-314,661-694`、`hkdf_hmac_rfc5869.rs:96-133`、`merkle_slsa.rs`）、`repro_build_cache.rs`、`spine_repro_determinism_verifier.rs`、SLSA/DSSE/CycloneDX 静态结构与 `playground/index.html` 原型 | 获取发布签名凭据/透明日志服务、独立重建宿主与 `dudect` 物理目标机后产出独立重建摘要、签名读回与常量时间实测报告 |
| `GIFT-GAP-EXTERNAL` | 具名外部阻塞 | **缺失外部设备/凭据/服务**：真实外部 KMS / HSM 硬件或云托管密钥服务及有效访问凭据（AWS KMS / GCP KMS / PKCS#11 HSM，阻塞 `H45-42`）。**已完成本地部分**：本地 `SecretBuf` 零化、HKDF/HMAC-SHA256 与加密信封原语（`crates/gift-security/src/lib.rs:242-314,661-694`、`hkdf_hmac_rfc5869.rs:96-133`、`wheel_bridges.rs`） | 接入真实 KMS/HSM provider 与凭据后产出密钥生命周期、销毁后读回失败与审计轨迹证据 |

#### 3.8.2 状态分布统计汇总（零状态不明、零虚假签发）

| 账本维度 | 总数 | 已验证 | 待验证（代码已落盘，待单线程终极验收链实跑） | 待实现（明确残余缺口） | 具名外部阻塞 | 状态不明 |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: |
| **14 个架构缺口（`GIFT-GAP-*`）** | **14** | **0** | **11** | **0** | **3** (`TARGETS`, `SUPPLYCHAIN`, `EXTERNAL`) | **0** |
| **71 项历史义务（详见 RTM §3）** | **71** | **0** | **64** | **0** | **7** (`H45-27/28/33/35/38/42`, `W39-S6`) | **0** |

本次表中没有新签发的「已验证」条目。每次实现完成后先保持待验证，单线程终极验收链（`just check` → 12/12 工作流 → `lake build` + `Audit.AxiomCheck` → `rustfmt --check` / `git diff --check` → `docs-sync --verify-ssot`）产生与准确输入和产物绑定的结果后，再更新对应行状态、证据位置和仍开放的子范围。若同一 ID 中仍有未完成消费者，该 ID 持续开放。

## 4. 关联权威文档

- [PROJECT_STATUS.md](PROJECT_STATUS.md) — As-Is 实时状态快照（当前已实现与已验证能力）。
- [TRUST_BOUNDARY.md](TRUST_BOUNDARY.md) — TCB 信任边界、Wall 2 `{syn, sha2}` 与 `wasm32` `unsafe` 局部例外审计入口。
- [docs/architecture/ARCHITECTURE_STANDARD.md](docs/architecture/ARCHITECTURE_STANDARD.md) — 系统架构标准（含第 13–14 节代码布局、命名规范与十支柱工程标准）。
- [docs/DOMAIN_OWNERSHIP.toml](docs/DOMAIN_OWNERSHIP.toml) — Thin 3-View 12 域主权与 `[code_layout]` 机读真源。
- [ROADMAP.md](ROADMAP.md) — Stage Cutlines 与 To-Be 演进路线图（非当前已交付功能）。
- [STABILITY.md](STABILITY.md) — `v0.1.0` 稳定性分层与版次演进契约。
- [docs/generated/SSOT_METRICS_SNAPSHOT.md](docs/generated/SSOT_METRICS_SNAPSHOT.md) — 自动生成的只读实测度量快照。
