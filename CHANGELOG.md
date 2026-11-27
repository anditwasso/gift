# 变更日志

本文件记录 Gift 仓库的所有显著变更。格式遵循 [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/)，版本号遵循 [语义化版本 2.0.0](https://semver.org/)。全部核心度量指标以自动生成的只读快照 [docs/generated/SSOT_METRICS_SNAPSHOT.md](docs/generated/SSOT_METRICS_SNAPSHOT.md) 与根目录 [Cargo.toml](Cargo.toml) 为单一真源。

## [Unreleased]

### Planned

- 在具备完整本地 Rust 2024 与 Lean 4.36.0 工具链的发布主机上完成 `v1.0.0-rc.1` 全量实机 `cargo test`、`clippy::pedantic`、Wasm `< 16 KiB` 体积门禁与 Lean 4 公理审计复核（清单见 [docs/governance/LOCAL_VERIFICATION_CHECKLIST.md](docs/governance/LOCAL_VERIFICATION_CHECKLIST.md)）。
- 推进 [docs/MASTER_STATUS_TABLE.md](docs/MASTER_STATUS_TABLE.md) 中登记的开放演进项并向 `v1.0.0` 正式版收口。

## [1.0.0-rc.1] - 2026-11-27

首个公开候选发布版本（First Public Release Candidate）。本版本标志着 Gift P-1 语言表层、Lean 4 形式化证明库、11-Crate Rust 2024 单主干编译器工作区、21/21 外部生态轮子锁定、50 维正交完备性体系、9 遍终态 Rust-0 代码生成管线与 8 项 CI 静态门禁的全面收敛。

### Added

- **P-1 22 词零重载 LL(1) 冻结语法与词法体系**：
  - 锁定 `ADR-072` / `ADR-073` / `ADR-074` 确立的 **22 关键字**表层预算（16 个全局关键字 + 4 个上下文关键字 + 2 个循环域关键字）、**80 项**词元定义与 **150 条** 0 冲突 LL(1) EBNF 产生式（73 个唯一终结符，硬禁 `;`、`?.`、`@`、`/*`），机读真源固化于 [docs/spec/ref/tokens.json](docs/spec/ref/tokens.json) 与 [docs/spec/ref/grammar.ebnf](docs/spec/ref/grammar.ebnf)。
  - 词法器对齐全部 7 类字面量（`0x`、`0b`、`0o`、`SciLit`、`RawStrLit`、`ByteStrLit`、`TripleStrLit`）并内置 Unicode 16 NFC 与 Bidi 控制字符安全守卫。
- **Lean 4.36.0 形式化证明库（64 模块 / 1,714 定理 / 0 `sorry`）**：
  - 在 `proofs/lean4/Gift/` 完成 7 大领域共 **64 个叶子证明模块**、**1,714 条机械化定理**（Core 12/332、Frontend 9/234、Semantics 13/344、Distributed 9/293、Security 7/149、Wall2 6/180、Integration 8/182，合计 38,571 行 Lean 代码），保持 `0 sorry`、`0 admit`、`0 custom axiom`（索引见 [proofs/THEOREM_INDEX.md](proofs/THEOREM_INDEX.md)）。
- **11-Crate Rust 2024 无 `unsafe` 工作区与 21/21 SOTA 生态轮子**：
  - 保持全部 **11 个活跃 Crate**（`gift-numerics`、`gift-codec`、`gift-security`、`gift-kernel-checker`、`gift-vm`、`gift-runtime-ledger`、`gift-v1-frontend`、`gift-verifier`、`gift-ops`、`gift-client-wasm`、`gift-cli`）全量启用 `#![forbid(unsafe_code)]`，并维持 Tier 0 极小 TCB 与 Tier 1 `< 16 KiB` `no_std` Wasm 客户端红线。
  - 在根目录 [Cargo.toml](Cargo.toml) `[workspace.dependencies]` 完成 **21/21 `sota-wheels` 生态轮子**版本与特性锁定（`logos`、`rowan`、`salsa`、`lsp-server`、`lsp-types`、`miette`、`clap`、`toml`、`pubgrub`、`blake3`、`subtle`、`ciborium`、`rust_decimal`、`jiff`、`tokio`、`reqwest`、`tonic`、`sqlx`、`rustls`、`jsonwebtoken`、`proptest`），配合四层依赖隔离与 Zone C FFI/Panic/污点防火墙（规范见 [docs/architecture/WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md](docs/architecture/WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md) 与 [docs/architecture/COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md](docs/architecture/COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md)）。
- **50 维正交工程完备性体系（+0 新增表层关键字）**：
  - 在 Gate 7 已封板的 10 项核心编译器与工具链维度（`#1–#10`：全 8 类物理类型选型、迭代器融合与闭包最小捕获、统一诊断与 1-Step Fix-It、无损幂等格式化、排列无关可复现缓存、跨代 `PersistedCps` 迁移、IFC 污点格与常量时间守卫、有界内存常驻 LSP、单一装配根与 24 图零漂移投影、核心模块确定性纪律）基础上，扩展落地 10 组共 40 项全生命周期正交维度（`#11–#50`：结构化并发与锁序、缓存行/SoA/DMA 布局、深水区类型系统与递归 ADT 装箱、弹性容错与优雅停机、DWARF/PGO/可观测性、供应链 SLSA 与混合后量子密码、跨语言反升与影子双跑、极速编链与 Monorepo、变异/三路差分/混沌测试、20 年多代演化与 Unicode 守卫），全景矩阵见 [docs/architecture/COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md](docs/architecture/COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md)。
- **9 遍终态 Rust-0 零开销代码生成管线与 16 条输出契约**：
  - 新增规范文档 [docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md](docs/architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md)，系统定义接入 [spine_driver.rs](crates/gift-v1-frontend/src/spine/spine_driver.rs) 的 9 遍代码生成管线（`p1_rust0_borrow_elision`、`p1_rust0_branchless_arith`、`p1_rust0_iter_fusion_emit`、`p1_rust0_match_niche_emit`、`p1_rust0_zero_heap_types`、`p1_rust0_const_eval_emit`、`p1_rust0_error_ergonomics`、`p1_rust0_clippy_pedantic_gate`、`p1_rust0_crate_emitter`）及 16 条 Clippy Pedantic + `rustc -D warnings` 终态契约（覆盖 `#![forbid(unsafe_code)]`、零 `unsafe`、零 `#[allow(...)]`、零 `.unwrap()`/`.expect()`、零 `HashMap`/`HashSet`、零中间 `Vec`、`#[repr(u8)]`/`NonZero*` 空位优化、`const fn` 提升与 `core::error::Error` `#![no_std]` 错误枚举）。
  - 配套端到端源码对照指南 [docs/guides/FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md](docs/guides/FLAGSHIP_GIFT_TO_RUST0_SHOWCASE.md)。
- **8 项零外部依赖 CI 静态门禁全量接入**：
  - 在 [.github/workflows/rust-lean-ci.yml](.github/workflows/rust-lean-ci.yml) 的 `ssot-and-p1-static-gates` 阶段固化 8 项纯 Python 3.11+ 静态阻断门禁：
    1. [scripts/gen_ssot_projections.py](scripts/gen_ssot_projections.py)（SSOT 实时度量快照投影）；
    2. [scripts/check_ll1_grammar.py](scripts/check_ll1_grammar.py)（0 冲突 LL(1) 文法校验）；
    3. [scripts/check_pareto_16cell.py](scripts/check_pareto_16cell.py)（16 格 Pareto 封闭性核验）；
    4. [scripts/check_examples_p1.py](scripts/check_examples_p1.py)（P-1 正例语料合法性核验）；
    5. [scripts/check_ssot.py](scripts/check_ssot.py)（13 项全仓 SSOT、零断链、零本机路径泄漏与公开文风卫生门禁）；
    6. [scripts/check_rust0_codegen_quality.py](scripts/check_rust0_codegen_quality.py)（Gate 6：词法 7 字面量、主干接线、Rust-0 质量标记、核心零哈希/零线性扫描与正例零残留）；
    7. [scripts/check_language_completeness_matrix.py](scripts/check_language_completeness_matrix.py)（Gate 7：全语言 10 维机械完备性）；
    8. [scripts/check_50dim_completeness_matrix.py](scripts/check_50dim_completeness_matrix.py)（Gate 8：50 维正交完备性）。

## [0.9.0] - 2026-11-27

公开候选版本发布前的内部单仓收敛基线（Pre-Release Internal Monorepo Consolidation Baseline）。

### Added

- **仓库内代理技能体系**：在 `.agents/skills/` 下新增标准代理技能，并通过 [AGENTS.md](AGENTS.md) 确立统一触发边界与单写者纪律。
- **13 项静态 SSOT 与发布卫生门禁**：将 [scripts/check_ssot.py](scripts/check_ssot.py) 扩展至 13 项无外部依赖静态校验，覆盖工作区 11-Crate 一致性、零断链、零本机路径泄漏、100% Rust `@spec(...)` 追溯、正负示例隔离、分域目录树防扁平化、Diataxis 与 `docs/generated` 隔离、模块命名卫生与 `main.rs` 体积预算。
- **统一任务运行器与本地实机执行指南**：提供根目录 [justfile](justfile)（含 `ssot`、`docs-sync`、`test-serial`、`test`、`lint`、`proofs`、`verify`）及编号式本地执行指南 [docs/governance/LOCAL_VERIFICATION_CHECKLIST.md](docs/governance/LOCAL_VERIFICATION_CHECKLIST.md)。

### Changed

- **Diataxis 文档分层与只读投影隔离**：退役原工程混杂目录，物理分离手工权威文档（`docs/architecture/`、`docs/reference/`、`docs/guides/`、`docs/governance/`）、自动生成只读投影（`docs/generated/`）与多语言契约源码（`contracts/`）；将 `docs/spec/ref/` 机读规范统一命名为 `grammar.ebnf`、`stdlib.sig` 与 `ast.schema.json`。
- **分域源码树与正负夹具分离**：按领域子目录重组 `gift-v1-frontend`、`gift-runtime-ledger`、`gift-cli` 及 `proofs/lean4/Gift/` 模块树；将用户面向示例收敛至 `examples/` 纯正例，负向诊断与自举压力夹具迁入 `tests/ui/fail/` 与 `tests/conformance/crucible/`。
- **CLI 模块化与单一领域集成测试入口**：将 `crates/gift-cli/src/main.rs` 拆分为 `src/cmd/` 子模块并收敛至 160 行内，清理版本后缀模块名，将全部 CLI 端到端门禁整合为按领域命名的单一集成测试二进制（`crates/gift-cli/tests/integration/main.rs`）并补充 fuzz-harness 门禁。
- **CI 与入口文档收口**：对齐 [.github/workflows/rust-lean-ci.yml](.github/workflows/rust-lean-ci.yml)、[justfile](justfile)、[llms.txt](llms.txt)、[README.md](README.md) 与治理矩阵至 11-Crate 与 `docs/generated` 基线。

## [0.1.0-preview] - 2026-11-27

早期预发布历史基线（Initial Pre-Release Baseline）。

### Added

- **语言与编译器基线**：确立早期单一统一表层规范（零 `@` 属性）及 6 阶段单主干编译器架构，并完成旧前端与兼容核（`ADR-070` 退役项）的清理路线设计。
- **Rust 2024 工作区**：建立 11 个全量启用 `#![forbid(unsafe_code)]` 的活跃 Crate（`gift-numerics`、`gift-codec`、`gift-security`、`gift-kernel-checker`、`gift-vm`、`gift-runtime-ledger`、`gift-v1-frontend`、`gift-verifier`、`gift-ops`、`gift-client-wasm`、`gift-cli`），包含独立极小依赖 Wall 2 验证器、`no_std` `< 16 KiB` Wasm 客户端与 `giftc` 命令行工具。
- **Lean 4 形式化证明初版基线**：在 `proofs/lean4/` 纳入首批 57 个 Lean 4.36.0 模块（`0 sorry`、`0 admit`、`0 custom axiom`）及 Lake 构建与公理审计配置（`lakefile.toml`、`lean-toolchain`、`Gift.lean`、`Audit/AxiomCheck.lean`）。
- **文档、边界与验证门禁**：建立 `docs/spec/`、`docs/adr/`、[docs/MASTER_STATUS_TABLE.md](docs/MASTER_STATUS_TABLE.md)、[BOUNDARY_MANIFEST.json](BOUNDARY_MANIFEST.json)、快速静态 SSOT 审计（[scripts/check_ssot.py](scripts/check_ssot.py)）与全量本地验证入口（[scripts/verify_all.sh](scripts/verify_all.sh)）。
