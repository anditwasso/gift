# 变更日志

> **`[Temporal Axis: Immutable Release & Closure History]`**
> 本文件按时间倒序记录 Gift 仓库的已合入变更与收口历史。当前实测状态见 [PROJECT_STATUS.md](PROJECT_STATUS.md)，开放缺口与受限核验边界见 [OPEN_GAPS.md](OPEN_GAPS.md)，前瞻演进切线见 [ROADMAP.md](ROADMAP.md)，稳定性与版次契约见 [STABILITY.md](STABILITY.md)。

本文件记录 Gift 仓库的所有显著变更。格式遵循 [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/)，版本号遵循 [语义化版本 2.0.0](https://semver.org/)。全部核心度量指标以自动生成的只读快照 [docs/generated/SSOT_METRICS_SNAPSHOT.md](docs/generated/SSOT_METRICS_SNAPSHOT.md) 与根目录 [Cargo.toml](Cargo.toml) 为单一真源。

## [Unreleased]

### Added

- **唯一开放缺口账本与时间演进轴 As-Is / To-Be 彻底分离**：
  - 新增根级权威账本 [OPEN_GAPS.md](OPEN_GAPS.md)，显式区分 As-Is 实测态与 Open Gaps，直接内联 `GAP-01`、`GAP-02`、`GAP-03` 及精确源码/ADR 锚点，并诚实披露 `wasm32` 单线程 C-ABI `unsafe` 局部例外（链向 [TRUST_BOUNDARY.md](TRUST_BOUNDARY.md)）、Lean 4 本机未安装时的静态零 `sorry` 核验边界与 [docs/spec/ref/diagnostics.json](docs/spec/ref/diagnostics.json) 中 `status == "pending"`（80 条）的跟踪入口。
  - 为 [PROJECT_STATUS.md](PROJECT_STATUS.md)、[ROADMAP.md](ROADMAP.md)、[STABILITY.md](STABILITY.md) 与本文件补齐时间轴显式声明，彻底分离实时快照、开放缺口、阶段切线、稳定契约与历史流水账。
- **`gift.toml [limits.*]` 12 表工程上限配置体系**：
  - 在 [crates/gift-v1-frontend/src/workspace/workspace_manifest.rs](crates/gift-v1-frontend/src/workspace/workspace_manifest/mod.rs) 落地 12 张结构化 `[limits.*]` 配置表（`core_m0`、`target`、`codec`、`wire`、`smt`、`compiler`、`lsp`、`vm`、`runtime`、`ops`、`resilience`、`observe`），将可配置工程默认上限与 Class 1 宪法级硬不变量彻底分层。
- **Lean 4 目标派生栈界定理与跨语言对拍脚本**：
  - 在 [proofs/lean4/Gift/Core/Gift03_Mvs2aOwnershipPerceus.lean](proofs/lean4/Gift/Core/Gift03_Mvs2aOwnershipPerceus.lean) 新增 `traceStackBytes_le_target_bound` 并在 [proofs/lean4/Gift/Wall2/Gift63_Hop4_MachineWall2ParetoAndFullChain.lean](proofs/lean4/Gift/Wall2/Gift63_Hop4_MachineWall2ParetoAndFullChain.lean) 新增 `wall2_stack_soundness_target_derived`，机械化证明 Zone A `core_m0` 目标派生静态栈界律（`<= target.thread_stack_bytes / 4`），使全库达到 68 个叶证明模块 / 1,925 条定理（`0 sorry`）。
  - 新增跨语言对拍脚本 [scripts/check_lean_rust_parity.py](scripts/check_lean_rust_parity.py)，自动核验 `GFC1 v2` 22 操作码、`TargetStackPolicy` 与 Lean 4 目标派生栈界定理的一致性。

### Changed

- **单语文档深融合（零双语镜像漂移）**：
  - 退役并删除 5 份冗余双语镜像（原 `README.zh-CN.md`、`docs/guides/QUICKSTART_EN.md`、`docs/guides/MIGRATION_EN.md`、`docs/guides/CLOSED_LOOP_PLAYBOOK_EN.md`、`docs/spec/OVERVIEW_EN.md`），将其有效内容深融合至唯一规范入口 [README.md](README.md)、[docs/guides/QUICKSTART_HUMAN_5MIN.md](docs/guides/QUICKSTART_HUMAN_5MIN.md)、[docs/guides/ROSETTA_STONE_MIGRATION_GUIDE.md](docs/guides/ROSETTA_STONE_MIGRATION_GUIDE.md) 与 [docs/spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md](docs/spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md)。
- **4 合 1 唯一权威诊断注册表**：
  - 退役 3 份分散诊断 JSON（原 `diagnostics_catalog.json`、`diagnostics_pending.json`、`error_codes.json`），收敛为单一权威注册表 [docs/spec/ref/diagnostics.json](docs/spec/ref/diagnostics.json)（`gift.diagnostics/1`，共 220 条诊断码：136 `implemented` / 80 `pending` / 4 `deprecated`）。
- **Wall 2 `{syn, sha2}` 纯化与 `GFC1 v2` 22 操作码闭环**：
  - 将 [crates/gift-verifier/Cargo.toml](crates/gift-verifier/Cargo.toml) 严格收口为 `{syn, sha2}` 两依赖（纯 SHA-256，TCB 内禁绝 `blake3`、零人为 LOC 上限），并在 [crates/gift-verifier/src/gfc1_cert.rs](crates/gift-verifier/src/gfc1_cert.rs) 补齐 `GFC1 v2` 完整 22 操作码（`0x01..0x0B`、`0x10..0x19`、`0xFF` 严格模式禁用的 `TrustHole` 哨兵）。
- **`GFTSPAN2` 双向源码映射线协议升级**：
  - 统一并对齐 `GFTSPAN2` 双向源码映射跨度表与 `GSP2` `PersistedCps<S>` 持久状态机快照线协议，同步更新 [docs/spec/ref/wire_formats.schema.json](docs/spec/ref/wire_formats.schema.json) 与 [crates/gift-codec/src/wire_types.rs](crates/gift-codec/src/wire_types.rs)。
- **24 项 SSOT 静态门禁全量收敛**：
  - 扩展 [scripts/check_ssot.py](scripts/check_ssot.py) 覆盖边界清单互斥、零 LOC 上限防回流、单仓零丢失棘轮、Wall 2 `{syn, sha2}` 闭环、单语与单一诊断注册表、Lean–Rust 栈界对拍及信息组织规范共 24 项 SSOT 门禁。
- **工具链与 MSRV 升级**：
  - 根目录 [rust-toolchain.toml](rust-toolchain.toml) 与 [Cargo.toml](Cargo.toml) 升级对齐至 Rust `1.100.0`（MSRV `1.100`，Rust 2024 Edition）与 Lean `4.36.0`。

### Planned

- 在具备完整本地 Rust 2024（`1.100.0`）与 Lean 4.36.0 工具链的发布主机上完成 `v0.1.0` 全量实机 `cargo test`、`clippy::pedantic`、Wasm `< 16 KiB` 体积门禁与 Lean 4 内核公理审计复核（清单见 [docs/governance/LOCAL_VERIFICATION_CHECKLIST.md](docs/governance/LOCAL_VERIFICATION_CHECKLIST.md)）。
- 闭合 [OPEN_GAPS.md](OPEN_GAPS.md) 中登记的 `GAP-01..03` 并按 [ROADMAP.md](ROADMAP.md) 推进 `v0.2.0` 与 `v1.0.0` 正式版收口。

## [0.1.0] - 2026-11-27

首个公开候选发布版本（First Public Release Candidate）。本版本标志着 Gift P-1 语言表层、Lean 4 形式化证明库、11-Crate Rust 2024 单主干编译器工作区、21/21 外部生态轮子锁定、50 维正交完备性体系、9 遍终态 Rust-0 代码生成管线、单仓 Diátaxis 治理与 8 项 CI 静态门禁的全面收敛。

### Added

- **P-1 22 词零重载 LL(1) 冻结语法与词法体系**：
  - 锁定 `ADR-072` / `ADR-073` / `ADR-074` 确立的 **22 关键字**表层预算（16 个全局关键字 + 4 个上下文关键字 + 2 个循环域关键字）、**80 项**词元定义与 **150 条** 0 冲突 LL(1) EBNF 产生式（73 个唯一终结符，硬禁 `;`、`?.`、`@`、`/*`），机读真源固化于 [docs/spec/ref/tokens.json](docs/spec/ref/tokens.json) 与 [docs/spec/ref/grammar.ebnf](docs/spec/ref/grammar.ebnf)。
  - 词法器对齐全部 7 类字面量（`0x`、`0b`、`0o`、`SciLit`、`RawStrLit`、`ByteStrLit`、`TripleStrLit`）并内置 Unicode 16 NFC 与 Bidi 控制字符安全守卫。
- **Lean 4.36.0 形式化证明库（67 模块 / 1,794 定理 / 0 `sorry`）**：
  - 在 `proofs/lean4/Gift/` 完成 7 大领域共 **67 个叶子证明模块**、**1,794 条机械化定理**（Core 13/356、Frontend 9/234、Semantics 13/344、Distributed 9/293、Security 7/149、Wall2 8/229、Integration 8/189，合计 40,212 行 Lean 代码），保持 `0 sorry`、`0 admit`、`0 custom axiom`（索引见 [proofs/THEOREM_INDEX.md](proofs/THEOREM_INDEX.md)）。
- **11-Crate Rust 2024 无 `unsafe` 工作区与 21/21 SOTA 生态轮子**：
  - 保持全部 **11 个活跃 Crate**（`gift-numerics`、`gift-codec`、`gift-security`、`gift-kernel-checker`、`gift-vm`、`gift-runtime-ledger`、`gift-v1-frontend`、`gift-verifier`、`gift-ops`、`gift-client-wasm`、`gift-cli`）全量启用 `#![forbid(unsafe_code)]`，并维持 Tier 0 极小 TCB 与 Tier 1 `< 16 KiB` `no_std` Wasm 客户端红线。
  - 在根目录 [Cargo.toml](Cargo.toml) `[workspace.dependencies]` 完成 **21/21 `sota-wheels` 生态轮子**版本与特性锁定（`logos`、`rowan`、`salsa`、`lsp-server`、`lsp-types`、`miette`、`clap`、`toml`、`pubgrub`、`blake3`、`subtle`、`ciborium`、`rust_decimal`、`jiff`、`tokio`、`reqwest`、`tonic`、`sqlx`、`rustls`、`jsonwebtoken`、`proptest`），配合四层依赖隔离与 Zone C FFI/Panic/污点防火墙（规范见 [docs/architecture/WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md](docs/architecture/WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md) 与 [docs/architecture/COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md](docs/architecture/COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md)）。
- **50 维正交工程完备性体系（+0 新增表层关键字）**：
  - 在 Gate 7 已封板的 10 项核心编译器与工具链维度（`#1–#10`：全 8 类物理类型选型、迭代器融合与闭包最小捕获、统一诊断与 1-Step Fix-It、无损幂等格式化、排列无关可复现缓存、跨代 `PersistedCps` 迁移、IFC 污点格与常量时间守卫、有界内存常驻 LSP、单一装配根与 24 图零漂移投影、核心模块确定性纪律）基础上，扩展落地 10 组共 40 项全生命周期正交维度（`#11–#50`：结构化并发与锁序、缓存行/SoA/DMA 布局、深水区类型系统与递归 ADT 装箱、弹性容错与优雅停机、DWARF/PGO/可观测性、供应链 SLSA 与混合后量子密码、跨语言反升与影子双跑、极速编链与 Monorepo、变异/三路差分/混沌测试、20 年多代演化与 Unicode 守卫），全景矩阵见 [docs/architecture/COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md](docs/architecture/COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md)。
- **9 遍终态 Rust-0 零开销代码生成管线与 16 条输出契约**：
  - 新增规范文档 [docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md](docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md)，系统定义接入 [spine_driver.rs](crates/gift-v1-frontend/src/spine/stages/spine_driver/mod.rs) 的 9 遍代码生成管线（`p1_rust0_borrow_elision`、`p1_rust0_branchless_arith`、`p1_rust0_iter_fusion_emit`、`p1_rust0_match_niche_emit`、`p1_rust0_zero_heap_types`、`p1_rust0_const_eval_emit`、`p1_rust0_error_ergonomics`、`p1_rust0_clippy_pedantic_gate`、`p1_rust0_crate_emitter`）及 16 条 Clippy Pedantic + `rustc -D warnings` 终态契约（覆盖 `#![forbid(unsafe_code)]`、零 `unsafe`、零 `#[allow(...)]`、零 `.unwrap()`/`.expect()`、零 `HashMap`/`HashSet`、零中间 `Vec`、`#[repr(u8)]`/`NonZero*` 空位优化、`const fn` 提升与 `core::error::Error` `#![no_std]` 错误枚举）。
  - 配套端到端源码对照指南 [docs/guides/FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md](docs/guides/FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md)。
- **8 项零外部依赖 CI 静态门禁全量接入（5 项核心 + 3 项遗留审计）**：
  - 在 [.github/workflows/rust-lean-ci.yml](.github/workflows/rust-lean-ci.yml) 的 `ssot-and-p1-static-gates` 阶段通过 `scripts/preflight.py --all` 固化 8 项纯 Python 3.11+ 静态阻断门禁（`just gates` 运行前 5 项核心门禁，`just gates-all` 运行全部 8 项）：
    1. [scripts/gen_ssot_projections.py](scripts/gen_ssot_projections.py)（SSOT 实时度量快照投影）；
    2. [scripts/check_ll1_grammar.py](scripts/check_ll1_grammar.py)（0 冲突 LL(1) 文法校验）；
    3. [scripts/check_pareto_16cell.py](scripts/check_pareto_16cell.py)（16 格 Pareto 封闭性核验，遗留审计）；
    4. [scripts/check_examples_p1.py](scripts/check_examples_p1.py)（73 个 P-1 正例语料合法性核验）；
    5. [scripts/check_ssot.py](scripts/check_ssot.py)（15 项全仓 SSOT、零断链、零本机路径泄漏与公开文风卫生门禁）；
    6. [scripts/check_rust0_codegen_quality.py](scripts/check_rust0_codegen_quality.py)（Gate 6：词法 7 字面量、主干接线、Rust-0 质量标记、核心零哈希/零线性扫描与正例零残留）；
    7. [scripts/check_language_completeness_matrix.py](scripts/check_language_completeness_matrix.py)（Gate 7：全语言 10 维机械完备性，遗留审计）；
    8. [scripts/check_50dim_completeness_matrix.py](scripts/check_50dim_completeness_matrix.py)（Gate 8：50 维正交完备性，遗留审计）。
- **仓库内代理技能体系与统一本地任务运行器**：
  - 在 `.agents/skills/` 下建立标准代理技能，并通过 [AGENTS.md](AGENTS.md) 确立统一触发边界与单写者纪律。
  - 提供根目录 [justfile](justfile)（含 `ssot`、`gates`、`gates-all`、`docs-sync`、`test-serial`、`test`、`lint`、`proofs`、`verify`）及编号式本地执行指南 [docs/governance/LOCAL_VERIFICATION_CHECKLIST.md](docs/governance/LOCAL_VERIFICATION_CHECKLIST.md)。

### Changed

- **Diátaxis 文档分层与只读投影隔离**：退役原工程混杂目录，物理分离手工权威文档（`docs/architecture/`、`docs/reference/`、`docs/guides/`、`docs/governance/`）、自动生成只读投影（`docs/generated/`）与多语言契约源码（`contracts/`）；将 `docs/spec/ref/` 机读规范统一命名为 `grammar.ebnf`、`stdlib.sig` 与 `ast.schema.json`。
- **分域源码树与正负夹具分离**：按领域子目录重组 `gift-v1-frontend`、`gift-runtime-ledger`、`gift-cli` 及 `proofs/lean4/Gift/` 模块树；将用户面向示例收敛至 `examples/` 纯正例，负向诊断与自举压力夹具迁入 `tests/ui/fail/` 与 `tests/conformance/crucible/`。
- **CLI 模块化与单一领域集成测试入口**：将 `crates/gift-cli/src/main.rs` 拆分为 `src/cmd/` 子模块并收敛至 160 行内，清理版本后缀模块名，将全部 CLI 端到端门禁整合为按领域命名的单一集成测试二进制（`crates/gift-cli/tests/integration/main.rs`）并补充 fuzz-harness 门禁。
- **CI 与入口文档收口**：对齐 [.github/workflows/rust-lean-ci.yml](.github/workflows/rust-lean-ci.yml)、[justfile](justfile)、[llms.txt](llms.txt)、[README.md](README.md) 与治理矩阵至 11-Crate、`gift-lang/gift` 公开标识与 `docs/generated` 基线。

## [0.1.0-preview] - 2026-11-27

早期预发布历史基线（Initial Pre-Release Baseline）。

### Added

- **语言与编译器基线**：确立早期单一统一表层规范（零 `@` 属性）及 6 阶段单主干编译器架构，并完成旧前端与兼容核（`ADR-070` 退役项）的清理路线设计。
- **Rust 2024 工作区**：建立 11 个全量启用 `#![forbid(unsafe_code)]` 的活跃 Crate（`gift-numerics`、`gift-codec`、`gift-security`、`gift-kernel-checker`、`gift-vm`、`gift-runtime-ledger`、`gift-v1-frontend`、`gift-verifier`、`gift-ops`、`gift-client-wasm`、`gift-cli`），包含独立极小依赖 Wall 2 验证器、`no_std` `< 16 KiB` Wasm 客户端与 `giftc` 命令行工具。
- **Lean 4 形式化证明初版基线**：在 `proofs/lean4/` 纳入首批 57 个 Lean 4.36.0 模块（`0 sorry`、`0 admit`、`0 custom axiom`）及 Lake 构建与公理审计配置（`lakefile.toml`、`lean-toolchain`、`Gift.lean`、`Audit/AxiomCheck.lean`）。
- **文档、边界与验证门禁**：建立 `docs/spec/`、`docs/adr/`、[docs/MASTER_STATUS_TABLE.md](docs/MASTER_STATUS_TABLE.md)、[BOUNDARY_MANIFEST.json](BOUNDARY_MANIFEST.json)、快速静态 SSOT 审计（[scripts/check_ssot.py](scripts/check_ssot.py)）与全量本地验证入口（[scripts/verify_all.sh](scripts/verify_all.sh)）。
