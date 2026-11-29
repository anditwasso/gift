# Gift 开放缺口与诚实成熟度账本（Open Gaps & Honest Maturity Ledger）

> **`[Temporal Axis: As-Is Open Gaps & Honest Maturity Ledger]`**
> 本文件为 Gift 仓库**唯一权威的开放缺口与工程边界披露账本**，与实时状态快照 [PROJECT_STATUS.md](PROJECT_STATUS.md) 共同定义 **As-Is（当前实测态 `v0.1.0`）**；前瞻规划与阶段切线归属 [ROADMAP.md](ROADMAP.md)（To-Be），安全与信任边界审计入口见 [TRUST_BOUNDARY.md](TRUST_BOUNDARY.md)，代码布局与十支柱工程标准见 [docs/architecture/ARCHITECTURE_STANDARD.md](docs/architecture/ARCHITECTURE_STANDARD.md) 第 13–14 节与 [docs/DOMAIN_OWNERSHIP.toml](docs/DOMAIN_OWNERSHIP.toml)。

## 1. As-Is（当前实测态 `v0.1.0`）vs Open Gaps（开放缺口）

| 维度 | As-Is（当前实测态 `v0.1.0`） | Open Gaps（当前未闭环或受限项） | 权威真源 / 跟踪入口 |
| :--- | :--- | :--- | :--- |
| **语言表层与 LL(1) 文法** | P-1 22 关键字（`16` 全局 + `4` 上下文 + `2` 循环域）、80 词元、150 条 0 冲突 LL(1) 产生式已按 `ADR-072`/`ADR-074` 冻结；支持一等函数类型 `Fn(A) -> B`（`CstType`）；`GAP-01` 表层量纲数值字面量已端到端贯通 | 无活跃表层缺口（`GAP-01` 已闭合，见下文 §2） | [docs/spec/ref/tokens.json](docs/spec/ref/tokens.json)、[docs/spec/ref/grammar.ebnf](docs/spec/ref/grammar.ebnf) |
| **单主干编译器与类型检查** | 11 个 Rust 2024 活跃 Crate、`gift.toml [limits.*]` 12 表、6 阶段单主干管线与 9 遍 Rust-0 代码生成已落地；`100%` 特性门控隔离（`fuzzers`/`diagrams`/`experimental-passes`）与 `WS-39 = 0/0` 命名规范生效；`GAP-02`（原生 HIR→`FinalParadigmChecker` 接线）与 `GAP-03`（原生多文件“文件即模块”工作区装配）已闭合 | 无活跃核心管线缺口（`GAP-02` / `GAP-03` 已闭合，见下文 §2） | [BOUNDARY_MANIFEST.json](BOUNDARY_MANIFEST.json)、[docs/architecture/ARCHITECTURE_STANDARD.md](docs/architecture/ARCHITECTURE_STANDARD.md) 第 13–14 节、下文 §2 |
| **独立 Wall 2 TCB** | `crates/gift-verifier` 严格锁定 `{syn, sha2}` 两依赖（纯 SHA-256，禁 `blake3`，零 LOC 上限），实现 `GFC1 v2` 22 操作码 | 无功能阻断缺口；跨版本 `GFC1`/`GFI1`/`GFTSPAN2`/`GSP2` 线协议在 `v1.0.0` 前仍属实验态 | [STABILITY.md](STABILITY.md)、[TRUST_BOUNDARY.md](TRUST_BOUNDARY.md) |
| **内存安全与确定性门禁** | 全部 11 个活跃 Crate 在非 `wasm32` 目标上强制 `#![forbid(unsafe_code)]`；全部 `11/11` 活跃 Crate 非测试构建强制 `deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)`，配合根 [Cargo.toml](Cargo.toml) `[workspace.lints.clippy]`、[deny.toml](deny.toml) 与 [scripts/check_ssot.py](scripts/check_ssot.py) **`45/45`** 机械化 SSOT 工程宪法门禁（Checks 1–45，Zero-LOC-Cap 合规，5 类零硬编码字面量铁律：`raw_err=0`、`wire=0`、`cfg=0`、`crypto=0`、`buf=0`）；全工作区实测 **`2,076+`** 项 Rust 测试 `0` 失败（`11/11` crates）且 `cargo clippy --workspace --all-targets -- -D warnings` 零告警 | `crates/gift-client-wasm` 在单线程 `wasm32` 目标存在局部 C-ABI `unsafe` 例外 | 下文 §3.1、[TRUST_BOUNDARY.md](TRUST_BOUNDARY.md)、[docs/DOMAIN_OWNERSHIP.toml](docs/DOMAIN_OWNERSHIP.toml) |
| **Lean 4 形式化证明** | `proofs/lean4/Gift/` 下 **70** 个叶证明模块（含新增 `Gift69_CapabilityAndTimeTravel.lean`，基线 69 模块 / **1,503** 条实质性定理已在 `5d7f1f52` 完成 Lean `4.36.0` 实机 `lake build` 与 `21,021` 条声明内核公理核验），静态与实机审计均保持 `0 sorry` / `0 admit` / `0 custom axiom` | 未安装 `lean`（Lean 4.36.0）二进制的宿主仅能执行静态核验（`DEL-03`），含 `Gift69_CapabilityAndTimeTravel.lean` 在内的后续证明改动须在完整工具链主机复核 `lake build` 与内核公理检查 | 下文 §3.2、[docs/generated/SSOT_METRICS_SNAPSHOT.md](docs/generated/SSOT_METRICS_SNAPSHOT.md) |
| **诊断注册表覆盖率** | 单一权威四合一诊断注册表共登记 228 条诊断码（`224` 条 `implemented`、`0` 条 `pending`、`4` 条 `deprecated`），由 [scripts/check_ssot.py](scripts/check_ssot.py) Check 26（`45/45` 门禁之一）强制门禁 | 无待实现诊断码缺口（`0 pending`） | 下文 §3.3、[docs/spec/ref/diagnostics.json](docs/spec/ref/diagnostics.json) |
| **供应链 SLSA L4 与 PQC 托管** | 确定性域分离 SHA-256 Merkle、SLSA L4 / DSSE / CycloneDX 校验原语、PQC `AlgId` 敏捷信封与 [deny.toml](deny.toml) 静态门禁已落地 | 外部硬件 HSM/KMS、在线 Sigstore/Cosign 签发与 Rekor 透明日志托管属 To-Be 规划项，不在本仓库内托管 | 下文 §3.4、[ROADMAP.md](ROADMAP.md)、[TRUST_BOUNDARY.md](TRUST_BOUNDARY.md) |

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

- **全量非 `wasm32` 目标**：全部 11 个活跃 Rust Crate 强制执行 `#![forbid(unsafe_code)]`，不存在任何原生多线程未定义行为入口。
- **`wasm32` 局部受控例外**：在单线程 `wasm32-unknown-unknown`（且 `not(target_feature = "atomics")`）编译目标下，[crates/gift-client-wasm/src/lib.rs](crates/gift-client-wasm/src/lib.rs) 通过条件属性将 Crate 根切换为 `#![deny(unsafe_code)]`，并将窄作用域 `#[allow(unsafe_code)]` 严格限定于 [crates/gift-client-wasm/src/wasm_abi.rs](crates/gift-client-wasm/src/wasm_abi.rs) 的 C-ABI 线性内存导出薄垫片（`WasmLinearBuf` 的 `unsafe impl Sync` 与 `#[unsafe(no_mangle)]` 导出函数）；核心校验与状态机模块（[crates/gift-client-wasm/src/validator.rs](crates/gift-client-wasm/src/validator.rs)、[crates/gift-client-wasm/src/stale_view.rs](crates/gift-client-wasm/src/stale_view.rs)）保持 100% 安全 Rust。
- **审计入口**：完整的信任边界划分、TCB 依赖审计与 `unsafe` 审查清单见 [TRUST_BOUNDARY.md](TRUST_BOUNDARY.md)。

### 3.2 Lean 4 本机未安装时的静态零 `sorry` 核验边界

- **静态审计覆盖范围**：在未安装 `lean`（Lean 4.36.0，版本锁定于 [proofs/lean4/lean-toolchain](proofs/lean4/lean-toolchain)）二进制的宿主机或受限 CI 环境中，`scripts/check_ssot.py`、`scripts/check_lean_rust_parity.py` 与 `giftc docs-sync` 仅执行文本与结构级静态审计（验证 70 个叶证明模块含 `Gift69_CapabilityAndTimeTravel.lean` 的非注释区 `0 sorry`、`0 admit`、`0 custom axiom`、7 域无环导入 DAG 与关键定理签名对齐；基线 69 模块 / 1,503 定理提交 `5d7f1f52` 已实机通过 Lean `4.36.0` 全量构建与 `21,021` 条声明内核公理审计）。
- **不可替代边界（`DEL-03`）**：静态零 `sorry` 审计**不等同于** Lean 4 内核类型检查通过。任何涉及形式化证明或公理白名单的正式发布结论，必须在具备 Lean 4.36.0 工具链的主机上实机执行 `lake build` 与 [proofs/lean4/Audit/AxiomCheck.lean](proofs/lean4/Audit/AxiomCheck.lean) 复核（步骤见 [docs/governance/LOCAL_VERIFICATION_CHECKLIST.md](docs/governance/LOCAL_VERIFICATION_CHECKLIST.md)）。

### 3.3 `docs/spec/ref/diagnostics.json` 诊断码实现覆盖率（已清零 `pending`）

- **唯一权威注册表**：[docs/spec/ref/diagnostics.json](docs/spec/ref/diagnostics.json)（`schema: "gift.diagnostics/1"`，四合一收敛后的全工具链唯一诊断注册表）当前共登记 **228** 条诊断码：
  - `implemented`：**224** 条（Check 26 全量实测命中）；
  - `pending`：**0** 条（已全量清零，由 [scripts/check_ssot.py](scripts/check_ssot.py) Check 26（`45/45` 门禁之一）强制门禁零回流）；
  - `deprecated`：**4** 条（历史退役诊断码）。
- **核验与跟踪规则**：源码中的双引号诊断码字面量是实现状态的唯一判据；任何新增规范诊断码须同步在编译器源码发射并通过 Check 26 校验，不再维护任何独立的 pending 分表。

### 3.4 `ROADMAP.md` To-Be 前瞻边界（SLSA L4 / PQC 线上签发与 `v1.0.0` 前线协议稳定化）

- **SLSA L4 与 PQC 托管边界**：仓库代码层已交付域分离 SHA-256 Merkle、SLSA L4 / DSSE / CycloneDX 校验原语、PQC `AlgId` 敏捷信封格式及 [deny.toml](deny.toml) 静态门禁，但**不托管**外部硬件 HSM/KMS、在线 Sigstore/Cosign 签发服务或 Rekor 透明日志节点（详见 [TRUST_BOUNDARY.md](TRUST_BOUNDARY.md) Step 4 与 [ROADMAP.md](ROADMAP.md)）。
- **线协议版本稳定性**：`GFC1` / `GFI1` / `GFTSPAN2` / `GSP2` 在 `v1.0.0` 正式冻结前仍属实验态（详见 [STABILITY.md](STABILITY.md)）。

### 3.5 可执行子集边界：集合字面量、下标与循环控制（Wave 20 已闭合）

- **状态**：**已闭合（Closed in Wave 20）**
- **As-Is**：Stage-6 参考解释器（`gift-vm`）与 Rust-0 代码生成（`spine/passes/rust0_pass`）已完整覆盖集合字面量（`__list`/`__map`/`__set`）、经 `core_m0::verified_index` 边界核验的安全下标读写与 `break`/`continue` 有界循环控制；[examples/basics/00_hello_console.gift](examples/basics/00_hello_console.gift) 同步补充显式 Zone C `std.console.Console` 能力入口。
- **保留诚实边界**：Wall 2 仍对非字面量动态循环界与未经 `core_m0::verified_index` 核验的裸下标保持失败关闭（`E-CGN-P1-UNSUPPORTED-LOOP-BOUND` 等），且内置 `58` 个 `std/*.gift`（`std.*`）模块（含 `std.datetime`、`std.ulid`、`std.csv`、`std.json_patch`、`std.trace`、`std.cloudevents`、`std.http_link`、`std.unicode_guard` 与 58 模块 `StdBindingKind` 执行绑定表）中的 Zone C 外部端口在运行态须通过 `giftc run` 真实强制执行的 Deno 风格 `--allow-*` 能力标志或显式 `impl <Name>Effect` 宿主适配器授权，不得静默绕过 `port` 边界。

### 3.6 MVS-2A 语义范式检查器接入 P-1 Stage 3（Wave 20 已闭合）

- **状态**：**已闭合（Closed in Wave 20）**
- **As-Is**：`analysis/dst/unified_paradigm_checker` 已补齐全部四项 P-1 IR 归一化视图（`Ok(x)` 与 `Outcome<...>` 统一、名义 `unit` 的 `i128` 擦除视图比较、泛型参数统一、以及有界循环外声明/循环内累加 `bind` 槽位识别），正式接入 P-1 Stage 3（`check_p1_program_to_thir`）。
- **单一真源去重**：已移除 `spine/stages/spine_driver/surface_checks.rs` 中的临时重复兜底规则，消除 MVS-2A 约束双轨真相，正负两侧继续由 [examples/](examples/) 全量正例与 [tests/ui/fail/reject_immutable_rebind.gift](tests/ui/fail/reject_immutable_rebind.gift) 回归钉住。

### 3.7 执行闭环、真实调试/REPL、国际标准升级与 `sota-wheels` CI 验证（已闭合）

- **状态**：**已闭合（Closed / Implemented）**
- **嵌入式 `std.*` 解析、VM 分派与 Rust-0 宿主适配器**：`surface_checks.rs` 与 `program_lower.rs` 已完成真实 `bind std.*` 内置标准库解析与链接；`gift-vm` 已落地 `VmOp::CallStdIntrinsic` 内建指令分派；Rust-0 代码生成已支持 `std.*` 发射与具体 `impl <Name>Effect` 宿主适配器；`giftc run` 对 Deno 风格 `--allow-*` 能力标志执行真实运行态拦截与授权校验。
- **真实字节码调试与 REPL**：`giftc debug --dap` 已接入 `gift-vm::debug::VmSession` 真实字节码单步执行与 `K=256` 检查点时间旅行，并提供 Mode B 原生 `lldb-dap` / `gdb -i=dap` `GFTSPAN1` 源码映射代理；`giftc repl` 支持真实求值结果输出、真实 `:type` / `:ir` 检视与 `:save` / `:load` 绑定持久化；CLI 提供两级 `--help` / `--help-all` 视图。
- **旗舰应用端到端核验与国际标准升级**：`examples/showcase/` 下全部 4 个 100% Gift 旗舰应用（`01_logfmt_cli`、`02_ledger_api_service`、`03_wasm_form_validator`、`04_embedded_pid_controller`）已在 `conformance_e2e.rs` 中经完整 `spine_p1_check_source` 核验；CI 已启用 `sota-wheels` 特性验证（`ciborium`、`rust_decimal`、`subtle`、`jsonwebtoken`、`rustls`、`jiff`）；标准库与编解码核已升级覆盖 `RFC 3339` 时区偏移、`ISO 8601` 时长、`RFC 9557` IXDTF、45+ `ISO 4217` 币种、`IEEE 1788` 区间除法与空区间、`BigInt`、`RFC 6902` `Move`/`Copy`/`Test`、多行 `RFC 4180` CSV、严格 `RFC 8259`/`7493` I-JSON、`SPDX`、`PURL` 与 `RFC 9839`；表层类型系统支持一等函数类型 `Fn(A) -> B`（`CstType`）；形式化证明库新增 `Gift69_CapabilityAndTimeTravel.lean`（总计 **70** 个 Lean 4 叶模块）。
- **保留诚实边界**：`HB-01..08` 理论/物理边界、`v1.0.0` 前实验态线协议、外部 HSM/KMS 与 Sigstore/Rekor 托管边界以及 `DEL-03`（新证明模块需在安装 Lean `4.36.0` 的主机复核 `lake build`）均维持不变。

## 4. 关联权威文档

- [PROJECT_STATUS.md](PROJECT_STATUS.md) — As-Is 实时状态快照（当前已实现与已验证能力）。
- [TRUST_BOUNDARY.md](TRUST_BOUNDARY.md) — TCB 信任边界、Wall 2 `{syn, sha2}` 与 `wasm32` `unsafe` 局部例外审计入口。
- [docs/architecture/ARCHITECTURE_STANDARD.md](docs/architecture/ARCHITECTURE_STANDARD.md) — 系统架构标准（含第 13–14 节代码布局、命名规范与十支柱工程标准）。
- [docs/DOMAIN_OWNERSHIP.toml](docs/DOMAIN_OWNERSHIP.toml) — Thin 3-View 12 域主权与 `[code_layout]` 机读真源。
- [ROADMAP.md](ROADMAP.md) — Stage Cutlines 与 To-Be 演进路线图（非当前已交付功能）。
- [STABILITY.md](STABILITY.md) — `v0.1.0` 稳定性分层与版次演进契约。
- [docs/generated/SSOT_METRICS_SNAPSHOT.md](docs/generated/SSOT_METRICS_SNAPSHOT.md) — 自动生成的只读实测度量快照。
