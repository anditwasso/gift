# Gift `v0.1.0` Release Notes（正式发布说明）

- **版本 / Version**：`v0.1.0`（2026-11-27）
- **许可证 / License**：[`MPL-2.0`](../../LICENSE)
- **代码仓库 / Repository**：[`https://github.com/gift-lang/gift`](https://github.com/gift-lang/gift)
- **工具链基线 / Toolchain Baseline**：Rust 2024 Edition（`rust-version = "1.100"`，[`rust-toolchain.toml`](../../rust-toolchain.toml)） · Lean `4.36.0`（[`proofs/lean4/lean-toolchain`](../../proofs/lean4/lean-toolchain)）
- **权威度量快照 / Live SSOT Metrics**：[`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md) · [`CHANGELOG.md`](../../CHANGELOG.md) · [`STABILITY.md`](../../STABILITY.md)

---

## 1. 中英双语摘要 / Bilingual Executive Summary

### 中文摘要

`Gift v0.1.0` 是 Gift 语言的**首个公开开源基线版本**。Gift 是一门面向确定性、可形式化验证的系统编程语言与 Rust 2024 编译器工具链，适用于分布式共识、协议解析、嵌入式控制、存储分配与有状态后端服务。

本版本收敛了以下核心交付面：

- **冻结语言表层**：P-1 零重载 22 关键字 LL(1) 文法（`16` 全局 + `4` 上下文 + `2` 循环域；`80` 词元、`150` 条无冲突产生式，硬禁 `;`、`?.`、`@`、`/*`）。
- **编译器与独立验证内核**：全量启用 `#![forbid(unsafe_code)]` 的 11-crate Rust 2024 工作区，包含独立极小依赖 Wall 2 验证器（`gift-verifier`）、`< 16 KiB` `#![no_std]` Wasm 客户端（`gift-client-wasm`）与 `58` 条 `giftc` 闭环 CLI 命令（含 `new`/`init`/`watch`/`repl`/`debug`，连同 `workspace` 双模式共 `59` 项）。
- **四阶段闭环软件工程工作流**：通过 `giftc spec-trace`、`giftc evidence-gate`、`giftc feedback-ingest` 与四级证据格（`Draft ⊑ Guarded ⊑ Dst ⊑ Proven`），将需求约束、确定性门禁、三区隔离实现与运行态故障回放连接为闭环。
- **二进制线协议与密码学域分离**：`docs/spec/ref/wire_formats.schema.json` 固化 `9` 种核心二进制 Wire Format（连同 `GSP2` 与 `GFENV1` 共 `11` 项注册格式）及 `22` 项域分离标签（`11` 项 TCB SHA-256 + `11` 项非 TCB BLAKE3）。
- **形式化证明与跨语言一致性**：`70` 个 Lean `4.36.0` 叶子模块（含新增 `Gift69_CapabilityAndTimeTravel.lean`，基线 69 模块 `1,503` 条机械化定理；`0 sorry` / `0 admit` / `0 custom axiom`）及 `36` 组 Lean–Rust 黄金测试向量。
- **开发者与代理工具链**：`6` 个可执行正交仓内 Agent Skill、零 npm 依赖的 VS Code stdio LSP 客户端、零 CDN 离线浏览器 Playground，以及全量 `29/29` Commit SHA 固定的 GitHub Actions CI、CycloneDX SBOM、Cosign 无密钥签名与 SLSA 构建溯源证明。

本版本为 `1.0.0` 前公开基线：P-1 语法与 Wall 2/TCB 不变量已冻结，CLI、LSP、Lifter、线协议编码与内部 crate API 处于实验态；完整的理论边界与已闭合历史缺口归档（`GAP-01..03` 均已闭合）见本文第 4 节。

### English Summary

`Gift v0.1.0` is the **first public open-source baseline release** of Gift, a deterministic, formally verifiable systems programming language and Rust 2024 compiler toolchain targeting distributed consensus, protocol parsers, embedded controllers, storage allocators, and stateful backend services.

This release delivers:

- **Frozen Language Surface**: The P-1 zero-overload 22-keyword LL(1) grammar (`16` global + `4` contextual + `2` loop-domain; `80` token definitions, `150` conflict-free productions; hard-forbidding `;`, `?.`, `@`, `/*`).
- **Compiler Workspace & Independent Verifier**: An 11-crate Rust 2024 workspace with `#![forbid(unsafe_code)]` across all crates, including the minimal-dependency Wall 2 verifier (`gift-verifier`), the `< 16 KiB` `#![no_std]` WebAssembly client (`gift-client-wasm`), and `58` `giftc` CLI subcommands (including `new`, `init`, `watch`, `repl`, `debug`; `59` command entries including dual-mode `workspace`).
- **Four-Stage Closed-Loop Engineering Workflow**: End-to-end traceability and gating via `giftc spec-trace`, `giftc evidence-gate`, `giftc feedback-ingest`, and the four-tier evidence lattice (`Draft ⊑ Guarded ⊑ Dst ⊑ Proven`).
- **Wire Formats & Cryptographic Domain Separation**: `9` core binary wire formats (`11` total registered formats in `docs/spec/ref/wire_formats.schema.json` including `GSP2` and `GFENV1`) backed by `22` domain separation tags (`11` TCB SHA-256 + `11` non-TCB BLAKE3).
- **Formal Proofs & Conformance Vectors**: `70` Lean `4.36.0` leaf modules (including `Gift69_CapabilityAndTimeTravel.lean`, building on the `1,503`-theorem baseline; `0 sorry`, `0 admit`, `0 custom axiom`) paired with `36` Lean–Rust golden test vectors.
- **Editor, Browser, Agent & Supply-Chain Tooling**: `6` orthogonal executable in-repo Agent Skills, a zero-npm-dependency VS Code stdio LSP client, a zero-CDN offline browser Playground, and `29/29` commit-SHA-pinned CI workflows with CycloneDX SBOM, keyless Cosign signatures, and SLSA build provenance attestations.

As a pre-`1.0.0` release, the P-1 surface syntax and Wall 2/TCB invariants are frozen while CLI flags, LSP endpoints, lifters, wire encodings, and internal crate APIs remain experimental. Honest theoretical boundaries and the closed historical gap archive (`GAP-01..03` all closed) are documented explicitly in Section 4.

---

## 2. 完整特性清单 / Feature Inventory

### 2.1 P-1 22 词冻结 LL(1) 语言表层

机读单一真源位于 [`docs/spec/ref/tokens.json`](../spec/ref/tokens.json)、[`docs/spec/ref/grammar.ebnf`](../spec/ref/grammar.ebnf) 与 [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md)：

- **22 关键字零重载词表（`16 + 4 + 2`）**：
  - `16` 个全局关键字：`type`、`fn`、`port`、`unit`、`bind`、`always`、`keep`、`never`、`when`、`else`、`check`、`match`、`for`、`decide`、`true`、`false`；
  - `4` 个上下文关键字：`in`、`by`、`within`、`round`；
  - `2` 个循环域控制词：`break`、`continue`（类型为 `Never`，仅限有界 `for` 循环体内）。
- **无冲突 LL(1) 文法**：`80` 项词元定义、`150` 条 0 冲突 LL(1) 产生式、`73` 个唯一终结符、3 种词法模式（`Normal`、`Str`、`Interp`），支持一等函数类型 `Fn(A) -> B`（`CstType`）；硬禁 `;`、`?.`、`@`、`/*`，采用单 `{ ... }` 块定界与状态跃迁算子（`<-`、`+=`、`-=`）。
- **扩展字面量与输入安全**：覆盖 `0x`/`0b`/`0o` 进制整数、精确十进制 `DecLit`、科学计数 `SciLit`、时长字面量（`ns|us|ms|s|min|h`）、量纲后缀字面量以及原始/字节/三引号/插值字符串；词法预检内置 Unicode 16 NFC 规范化与 Bidi 控制字符拦截。
- **标准库与正向示例**：内置 **`58` 个 `std/*.gift`（`std.*`）标准库模块**（在 `surface_checks.rs` 与 `program_lower.rs` 中完成真实 `bind std.*` 内置解析与链接，由 `gift-vm` `VmOp::CallStdIntrinsic` 分派并支持 Rust-0 `std.*` 发射与具体 `impl <Name>Effect` 宿主适配器；升级覆盖 `RFC 3339` 时区偏移、`ISO 8601` 时长、`RFC 9557` IXDTF、45+ `ISO 4217` 币种、`IEEE 1788` 区间除法与空区间、`BigInt`、`RFC 6902` `Move`/`Copy`/`Test`、多行 `RFC 4180` CSV、严格 `RFC 8259`/`7493` I-JSON、`SPDX`、`PURL` 与 `RFC 9839`，总览见 [`std/README.md`](../../std/README.md)），以及 `27` 个基础/系统/蓝图 `.gift` 示例（含 [`00_hello_console.gift`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/examples/basics/00_hello_console.gift)）和 `4` 个 100% Gift 端到端旗舰应用（`examples/showcase/{01_logfmt_cli,02_ledger_api_service,03_wasm_form_validator,04_embedded_pid_controller}`，全部在 `conformance_e2e.rs` 中经完整 `spine_p1_check_source` 核验，总览见 [`examples/README.md`](../../examples/README.md)）。

### 2.2 11-Crate Rust 2024 工作区

工作区清单以根目录 [`Cargo.toml`](../../Cargo.toml) 与 [`BOUNDARY_MANIFEST.json`](../../BOUNDARY_MANIFEST.json) 为真源，全部 `11` 个成员 crate 均启用 `edition = "2024"`、`rust-version = "1.100"` 与 `#![forbid(unsafe_code)]`：

| # | Crate | 路径 | 核心职责与边界 |
| :-: | :--- | :--- | :--- |
| 1 | `gift-numerics` | `crates/gift-numerics` | 精确十进制、定点数与量纲算术核（Zone A 零浮点语义） |
| 2 | `gift-codec` | `crates/gift-codec` | 确定性规范编解码（`GFCBOR1`、`BTreeMap`/`BTreeSet` 确定性序列化） |
| 3 | `gift-security` | `crates/gift-security` | 密码学原语、恒定时间比较、污点格与 Zone C FFI/Panic 防火墙 |
| 4 | `gift-kernel-checker` | `crates/gift-kernel-checker` | `GFC1 v2` 证明核验器与 `22` 项域分离线协议编解码 |
| 5 | `gift-vm` | `crates/gift-vm` | `GFVM1` 确定性寄存器字节码虚拟机与显式燃料计账执行器 |
| 6 | `gift-runtime-ledger` | `crates/gift-runtime-ledger` | 双时态账本、`GFTREC01` 确定性回放与四态恢复格运行时 |
| 7 | `gift-v1-frontend` | `crates/gift-v1-frontend` | 6 阶段单主干编译器前端（无损 CST、双向类型/效应、MVS-2A、Rust-0 发射与语义提升器） |
| 8 | `gift-verifier` | `crates/gift-verifier` | 独立 Wall 2 极小 TCB 验证器（严格限定 `{syn, sha2}` 两依赖、纯 SHA-256；校验 Rust-0 AST、`GFC1 v2` 与 `<= 16 KiB` 栈深） |
| 9 | `gift-ops` | `crates/gift-ops` | 运维控制面、SLO/灾备原语与可观测性桥接 |
| 10 | `gift-client-wasm` | `crates/gift-client-wasm` | `#![no_std]` `< 16 KiB` 体积预算浏览器/客户端 Wasm 校验核（独立 `[profile.gift-wasm-client]` 构建档位） |
| 11 | `gift-cli` | `crates/gift-cli` | `giftc` 命令行工具与 stdio JSON-RPC 2.0 / LSP 3.17 语言服务器 |

工作区根 `Cargo.toml` 集中锁定外部生态依赖（含 `logos`、`rowan`、`salsa`、`lsp-server`、`miette`、`pubgrub`、`blake3`、`sha2`、`subtle`、`ciborium`、`rust_decimal`、`jiff`、`jsonwebtoken`、`rustls`、`proptest` 及 Zone C 宿主适配器依赖，并在 CI 中启用 `sota-wheels` 特性验证），将非形式化宿主生态严格隔离在 Zone C `port` 边界之外。

### 2.3 58 条 `giftc` 闭环 CLI 命令

完整命令契约与退出码规范见 [`docs/reference/CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)（共 `58` 个独立子命令入口，含 `new`/`init`/`watch`/`repl`/`debug`，连同 `workspace` 双模式共 `59` 项）：

- **核心编译、校验与日常开发（[`core_commands.md`](../reference/cli/core_commands.md)）**：两级 `--help`/`--help-all`、`new`/`init`（5 套工程模板 + `.vscode` 配置）、`watch`（Salsa 增量 `GFI1` 监听）、`repl`（真实求值输出、真实 `:type`/`:ir` 检视、`:save`/`:load` 绑定持久化、原子回滚 + 13 条元命令）、`debug --dap`（`gift-vm::debug::VmSession` 真实字节码单步 + `K=256` 时间旅行 + Mode B 原生 `lldb-dap`/`gdb -i=dap` `GFTSPAN1` 源码映射代理）、`giftc run` 真实运行态强制执行的 Deno 风格 `--allow-*` 能力标志、4 级快速测试运行器（[`scripts/test_fast.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/test_fast.py)），以及 `check`、`run`、`build`、`fmt`、`doc`、`verify`、`doctor`、`test`、`lsp`、`migrate`、`spine`、`explain`。
- **工作区管理、多目标发射与运维（14 项，[`workspace_and_ops.md`](../reference/cli/workspace_and_ops.md)）**：`workspace`（清单校验 / 多文件单主干双模式）、`repro`、`project`、`docs-sync`、`bindgen`、`multitarget`、`pkg-resolve`、`compose-root`、`emit-targets`、`replay`、`dev-fast`、`fix-edition`、`eject-workspace`、`sync-upstream`。
- **分析、验证、互操作与闭环工程（27 项，[`analysis_and_interop.md`](../reference/cli/analysis_and_interop.md) 及主参考 §4）**：`lift`、`lift-repo`、`compare-repo`、`remap-trace`、`smt-verify`、`smt-check`、`dst`、`dst-1000`、`fuzz`、`audit`、`eval-50`、`mutation-gate`、`ai-skeleton`、`test-doc`、`hygiene`、`self-host`、`perf`、`nostd-check`、`cross-crate`、`bitwidth`、`pareto`、`p1-canonical`、`p1-atlas`、`holes-triage`、`feedback-ingest`、`spec-trace`、`evidence-gate`。
- **统一安全与输出契约**：`16 MiB`（`16,777,216` 字节）有界文件与 LSP 帧读取上限；路径穿越与符号链接拦截；`stdout` 结构化机器输出（JSON / SARIF 2.1.0 / `GiftCliJsonEnvelope`）与 `stderr` 人类错误流分离；标准退出码 `0`（通过）/ `1`（业务或门禁失败）/ `2`（参数或输入边界错误）。

### 2.4 四阶段闭环工程工作流

依据 [`docs/spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](../spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md)（`SPEC-WORKFLOW-01`）：

1. **Stage 1 · 意图与约束规则**：以 `type`/`unit`/`port`、`always`/`keep`/`never`、`decide("...")` 与 `gift.toml` 资源/SLO 预算编码需求，经 `giftc spec-trace` 建立 `// @req(...)` 到可执行约束的双向追踪矩阵。
2. **Stage 2 · 确定性保证与证据闸门**：串联静态类型/效应/MVS-2A、独立 Wall 2（`GFC1 v2` + `rust0_ast_verifier`）、SMT 求解组合与 `gift-vm`/DST；由 `giftc evidence-gate` 强制执行四级证据格 `Draft ⊑ Guarded ⊑ Dst ⊑ Proven` 交运算（$\sqcap$），静态阻断证据伪升与未闭合 `decide` 空洞。
3. **Stage 3 · 三区隔离与人机协同实现**：维持单向依赖 `Zone C (app_host) -> Zone B (dist_m2) -> Zone A (core_m0)`，结合仓内 Agent Skill 迭代实现并收敛未决空洞。
4. **Stage 4 · 运行态反馈、回放与约束回写**：围绕 `GFTREC01` 确定性回放、`compare-repo` 影子分歧、契约漂移与 SLO 违例，经 `giftc feedback-ingest` 确定性产出最小复现 `.gift` 回归用例、候选 `always`/`never` 约束补丁与 `decide("INCIDENT-...")` 审批洞，强制回流 Stage 1 并重新通过 Stage 2 门禁。

### 2.5 9 种核心 Wire Format（共 11 项注册格式）与 22 项密码学域分离

机读真源固化于 [`docs/spec/ref/wire_formats.schema.json`](../spec/ref/wire_formats.schema.json) 与 `crates/gift-kernel-checker/src/wire_codecs.rs`：

- **9 种核心二进制 Wire Format**：
  1. `GFC1_V2`（Magic: `GFC1`）：Wall 2 独立证明 DAG 证书；
  2. `GFI1_V2`（Magic: `GFI1`）：Salsa 增量模块接口摘要与早停防火墙；
  3. `GFTSPAN1`（Magic: `GFTSPAN1`）：表层 Gift ↔ CoreIR ↔ Rust-0 双向源映射跨度表；
  4. `GFCBOR1`（Magic: `GFCBOR1\0`）：RFC 8949 §4.2 CDE 确定性规范 CBOR（含嵌套与长度 DoS 上限）；
  5. `GFTREC01`（Magic: `GFTREC01`）：确定性影子回放与 DST 故障注入飞行记录日志；
  6. `GFCP`（Magic: `GFCP`）：W3C TraceContext 24B 自动传播帧；
  7. `GFTAGL01`（Magic: `GFTAGL01`）：后量子密码敏捷版本化线封装；
  8. `GFVM1`（Magic: `GFVM1`）：`gift-vm` 确定性寄存器字节码与静态燃料头；
  9. `GFCAS2`（Magic: `GFCAS2`）：Merkle/SLSA 确定性内容寻址产物绑定。
- **2 种扩展持久化与隐私封装**（同注册于 `wire_formats.schema.json`，合计 `11` 项）：`GSP2`（`PersistedCps<S>` 持久状态机快照）与 `GFENV1`（GDPR 加密销毁封装与 CDC 墓碑帧）。
- **22 项全局密码学域分离注册表**：严格划分为 **`11` 项 TCB 内 SHA-256 域标签**与 **`11` 项非 TCB BLAKE3 域标签**，防止跨协议哈希碰撞与证书重放。

### 2.6 70 个 Lean 4 模块（含 `Gift69_CapabilityAndTimeTravel.lean`）与 36 组黄金测试向量

- **Lean `4.36.0` 形式化证明库**（[`proofs/README.md`](../../proofs/README.md) · [`proofs/THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md)）：
  - 按 7 个无环领域组织，共 **`70` 个叶子模块**（在 `69` 模块 / `1,503` 条机械化定理 / `28,209` 行 Lean 基线上新增 `Gift69_CapabilityAndTimeTravel.lean`）；
  - 启用 `autoImplicit = false` 与 `warningAsError = true`，配置公理白名单审计入口（[`proofs/lean4/Audit/AxiomCheck.lean`](../../proofs/lean4/Audit/AxiomCheck.lean)），全库保持 **`0 sorry`、`0 admit`、`0 custom axiom`**。
- **36 组 Lean–Rust 黄金测试向量**：
  - 固化于 [`tests/conformance/lean_rust_golden_vectors.json`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/tests/conformance/lean_rust_golden_vectors.json)（`schema_version: "gift-lean-rust-golden-v1"`，共 `36` 组向量），与 `proofs/lean4/Audit/GoldenVectors.lean` 逐项对齐，用于交叉核验 VM 燃料执行、Wall 2 证明步骤、证据格单调性与 `Outcome` 语义等价性。

### 2.7 6 个可执行正交 Agent Skill

统一注册于 [`AGENTS.md`](../../AGENTS.md)，全部位于 `.agents/skills/` 下，遵循渐进式披露、显式负边界与单写者集成纪律：

| # | Skill | 职责域 | 可执行审计脚本 |
| :-: | :--- | :--- | :--- |
| 1 | [`gift-author`](../../.agents/skills/gift-author/SKILL.md) | 编写与调试 `.gift` 源码、`std/*.gift` 与 `tests/ui/` 夹具 | `.agents/skills/gift-author/scripts/check_gift_surface.py` |
| 2 | [`gift-compiler-tcb`](../../.agents/skills/gift-compiler-tcb/SKILL.md) | 修改与审计 11-crate 编译器、Wall 2、VM、线协议、CLI 与 LSP | `.agents/skills/gift-compiler-tcb/scripts/audit_rust_tcb.py` |
| 3 | [`gift-formal-proofs`](../../.agents/skills/gift-formal-proofs/SKILL.md) | 编写与审计 Lean 4 证明、7 域 DAG 与诚实边界 | `.agents/skills/gift-formal-proofs/scripts/audit_lean_quality.py` |
| 4 | [`gift-polyglot-migration`](../../.agents/skills/gift-polyglot-migration/SKILL.md) | 外部 Rust/Go/TS/Python/C 仓库语义提升与上游对账 | `.agents/skills/gift-polyglot-migration/scripts/triage_lift_holes.py` |
| 5 | [`gift-ssot-docs`](../../.agents/skills/gift-ssot-docs/SKILL.md) | 维护四层 SSOT 规范、ADR、RFC、机读模式与双语文档 | `.agents/skills/gift-ssot-docs/scripts/sync_and_verify_ssot.py` |
| 6 | [`gift-release-audit`](../../.agents/skills/gift-release-audit/SKILL.md) | 发布前预检、供应链/SPDX 审计与产物打包 | `.agents/skills/gift-release-audit/scripts/preflight_and_package.py` |

### 2.8 VS Code LSP 客户端与浏览器 Playground

- **VS Code 扩展（[`editors/vscode-gift/README.md`](../../editors/vscode-gift/README.md)）**：
  - 纯 CommonJS 零 npm 运行时依赖 stdio LSP 与 `gift-dap` 调试客户端（`editors/vscode-gift/extension.js`），直接拉起 `giftc lsp`（JSON-RPC 2.0 `Content-Length`）与 `giftc debug --dap`（Microsoft DAP 1.68 + `GFTREC01` 时间旅行）；
  - 支持诊断推送（`publishDiagnostics`）、Hover、Go to Definition、Completion、Document Formatting、Signature Help、Code Actions 及 `gift.lsp.restart` 命令；
  - 内置完整 P-1 22 关键字 TextMate 语法高亮（含 7 类字面量与禁用词法 `invalid.illegal` 实时标红）及 `{}` 缩进/注释配置。
- **离线浏览器 Playground（[`playground/README.md`](../../playground/README.md)）**：
  - 单文件零 CDN HTML+CSS+JS（`playground/index.html`），可直接通过 `file://` 离线运行或部署至静态托管；
  - 提供 P-1 22 词实时高亮、4 个跨领域系统预设（Raft 共识、无人机 PID 飞控、HTTP/1.1 帧解析、LSM 页分配器）、URL Hash 分享链接、Zone A/B/C 结构大纲与结构化 Rust-0 预览；支持与 `< 16 KiB` `gift-client-wasm` 搭配执行浏览器端确定性校验。

### 2.9 29/29 SHA 固定 CI 与 SLSA Provenance 供应链安全

全部 GitHub Actions 工作流（[`.github/workflows/rust-lean-ci.yml`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/.github/workflows/rust-lean-ci.yml)、[`.github/workflows/release.yml`](../../.github/workflows/release.yml)、[`.github/workflows/codeql-analysis.yml`](../../.github/workflows/codeql-analysis.yml)）严格落实供应链加固：

- **29/29 Commit SHA 固定**：全部 `29` 处第三方 Action `uses:` 引用均固定至完整 40 位 Git Commit SHA，无浮动标签引用。
- **静态门禁与依赖/许可证审计**：CI 运行 `5` 项零外部依赖核心 Python 静态门禁（`scripts/preflight.py`）、`EmbarkStudios/cargo-deny-action`、`rustsec/audit-check`、`fsfe/reuse-action`（SPDX/REUSE 合规）与 GitHub CodeQL 扫描。
- **跨平台发布与签名溯源**：`release.yml` 面向 `x86_64-unknown-linux-gnu`、`aarch64-unknown-linux-gnu`、`aarch64-apple-darwin` 与 `x86_64-pc-windows-msvc` 四个目标构建 `giftc` 与 `gift-verifier`；前置执行 `elan v4.2.4` SHA-256 校验与 Lean `4.36.0` `0 sorry` 门禁，并为全部发布压缩包生成 CycloneDX SBOM（`anchore/sbom-action`）、`SHA256SUMS`、Cosign 无密钥 OIDC 签名包（`sigstore/cosign-installer`）以及 SLSA 构建溯源证明（`actions/attest-build-provenance`）。

---

## 3. 安装与本地验证 / Installation & Local Verification

在已安装 Rust 2024 工具链（`rust-version = "1.100"`）的主机上安装 `giftc`：

```bash
# 方式一：使用仓库安装脚本
./scripts/install.sh

# 方式二：通过 Cargo 从源码安装
cargo install --path crates/gift-cli
```

在无 Rust/Lean 工具链的环境中，可先运行零外部依赖静态预检；在完整开发主机上执行全量测试与形式化证明校验（详细步骤与受限容器串行命令见 [`docs/governance/LOCAL_VERIFICATION_CHECKLIST.md`](../governance/LOCAL_VERIFICATION_CHECKLIST.md)）：

```bash
# 1. 零外部依赖核心静态门禁（5 项，仅需 Python 3.11+）
PYTHONDONTWRITEBYTECODE=1 python3 scripts/preflight.py

# 2. 完整本地验证（静态门禁 + 11-crate Rust 测试/Clippy + Wasm < 16 KiB 体积门禁 + Lean 4 公理审计）
just verify
```

---

## 4. 诚实边界与已知限制声明 / Honest Boundaries & Known Limitations

本版本严格区分**已静态核验资产**、**需完整主机实机复核项**、**理论不可逾越边界**与**已闭合历史缺口归档**，不作超出可验证事实的宣称：

1. **五大数学/物理定律与八条诚实边界（`Law 1`–`Law 5`，`HB-01`–`HB-08`）**：
   - 依据 [`docs/spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](../spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md)，Gift 不宣称对非线性整数算术（`QF_NIA`）或任意程序语义具备完备自动判定（`HB-01`），不宣称形式证明可穿透未经建模的 Zone C FFI 内部实现（`HB-02`），不宣称纯软件类型系统可免疫物理比特翻转或硬件勘误（`HB-03`），并在编译期显式拒绝多态递归（`HB-04`）与超出 `16 KiB` 栈深或燃料预算的计算（`HB-05`）。
   - 跨微架构绝对纳秒墙钟延迟（`HB-06`）、外部网络 RTT/时钟/规则漂移（`HB-07`）以及对抗畸形输入恢复与二进制级侧信道审计（`HB-08`）均采用显式失效封闭机制与外部契约委派，而非虚称静态消除。
2. **外部语义提升器边界**：
   - 依据 [`docs/spec/SEMANTIC_LIFTER_BOUNDARY_SPEC.md`](../spec/SEMANTIC_LIFTER_BOUNDARY_SPEC.md)，对任意外部仓库的全自动无损语义反编译在理论上不可判定；`giftc lift-repo` 仅对受限可判定子集执行机械提升，无法静态确证的动态逻辑强制隔离至 Zone C `port` 或发射显式 `decide("...")` 待决空洞，由 `holes-triage` 与 `compare-repo` 影子差分逐项收敛。
3. **浏览器 Playground 范围边界**：
   - `playground/index.html` 仅在浏览器端执行 P-1 词法/语法预检与结构化 Rust-0 预览降级，不执行完整 6 阶段编译、独立 Wall 2 核验或 SMT 证明；权威编译与形式化核验须在本地运行 `giftc check --json` / `giftc build` / `giftc verify`。
4. **已闭合历史缺口归档（`GAP-01..03`）**：
   - [`OPEN_GAPS.md`](../../OPEN_GAPS.md) §2 与 [`BOUNDARY_MANIFEST.json`](../../BOUNDARY_MANIFEST.json) 已将三项历史缺口全部移出活跃 `open_gaps` 并归档至 `closed_gaps`：`GAP-01`（表层量纲字面量端到端贯通）、`GAP-02`（原生主干管线 HIR 范式类型检查器完整接线）与 `GAP-03`（原生多文件模块与工作区装配完备化）均已闭合；当前唯一活跃工程边界披露见 [`OPEN_GAPS.md`](../../OPEN_GAPS.md) §3。
5. **实机验证与稳定性声明**：
   - 本版本已完成完整 6 阶段实机门禁（`verify_all.sh --full`，`EXIT=0`）：包含 Python 静态预检（**`45/45`** 机械化 SSOT 工程宪法门禁 Checks 1–45，Zero-LOC-Cap 合规，5 类零硬编码字面量铁律 `raw_err=0`/`wire=0`/`cfg=0`/`crypto=0`/`buf=0`；Check 26 诊断注册表 `224` implemented / `0` pending）、Rust `1.100.0` 全工作区 **`2,076+`** 项测试 `0` 失败（`11/11` crates）与 `cargo clippy --workspace --all-targets -- -D warnings` 零告警校验、`< 16 KiB` Wasm 体积门禁、旗舰示例 Live E2E（`gift-vm` 与 `rustc --edition 2024 -O -D warnings` 及 Wall 2 对拍）、`giftc doctor`/`docs-sync` 以及 Lean `4.36.0` 全量构建与 `lake exe axiom-check`（`69` 模块、`1,503` 定理、`21,021` 条声明、`0 sorry`）实机复核；多平台二进制产物打包、`cargo deny check`、CycloneDX SBOM、Cosign 与 SLSA 证明由 GitHub Actions `release.yml` 流水线执行。
   - 依据 [`STABILITY.md`](../../STABILITY.md)，`v0.1.0` 为 `1.0.0` 前基线：仅 P-1 22 词语法表层与 Wall 2/TCB 不变量处于冻结态，CLI 标志与输出格式、LSP 能力、Lifter、线协议二进制编码与内部 Rust crate API 在 `0.y.0` 次版本演进中可能调整。

---

## 5. 延伸导航 / Further Reading

- 文档总索引：[`docs/README.md`](../README.md) · 指南总索引：[`docs/guides/README.md`](./README.md)
- 快速上手：[`QUICKSTART_HUMAN_5MIN.md`](./QUICKSTART_HUMAN_5MIN.md)
- 规范与状态：[`00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md) · [`MASTER_STATUS_TABLE.md`](../MASTER_STATUS_TABLE.md) · [`PROJECT_STATUS.md`](../../PROJECT_STATUS.md) · [`ROADMAP.md`](../../ROADMAP.md)
- 安全与治理：[`GOVERNANCE.md`](../../GOVERNANCE.md) · [`MAINTAINERS.md`](../../MAINTAINERS.md) · [`.github/SECURITY.md`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/.github/SECURITY.md)
