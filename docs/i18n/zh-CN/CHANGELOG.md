> **语言**: [English](../../../CHANGELOG.md) | **简体中文**

# 变更日志（Changelog）

本文档记录 Gift 的所有重要变更。

格式遵循 [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/) 与 [Semantic Versioning 2.0.0](https://semver.org/)。各版本条目记录当时的变更内容。当前签出状态参见[项目状态](../../../PROJECT_STATUS.md)，发布状态参见[发布流程](../../governance/REPOSITORY_HYGIENE.md#release-procedure)。

## [0.3.0] - 技术预览版

本版提供复合值代码生成与泛型实例化、63 个标准库模块、双语文档，以及新增的核验器与运行时检查。技术发布说明记录可用证据、许可范围和仍待解决的问题。[Gift v0.3.0 技术发布说明](docs/releases/v0.3.0.md)

## 0.2.0 之后的工程基线

本节记录早期开发基线。当前裁决及验证范围见 0.3.0 条目。

### 新增（Added）

- **Lean 4.36.0 L2 线协议/IR 精化（`95` 个模块 / `1,820` 条定理）**：
  - 新增 `proofs/lean4/Gift/Refinement/Gfc3WireRefinement.lean` 与 `proofs/lean4/Gift/Refinement/BackendBisimulation.lean`，使经过验证的 Lean 4.36.0 证明库达到 **95** 个模块与 **1,820** 条定理（**1,771** 条公开 + **49** 条私有；`lake build` **193** 项任务，`lake exe axiom-check` **27,337** 条声明，`0 sorry`、`0` 自定义 `axiom`），覆盖 **L1 抽象模型** + **L2 线协议/IR 精化**（L3 机械化 Rust 提取仍记录为未闭合项，见 [OPEN_GAPS.md](../../../OPEN_GAPS.md)）。
- **6/6 实时跨目标展示矩阵（`61/61` 项检查全部通过）**：
  - 将 `examples/v1_showcase/` 扩展至 **6** 个程序（`01_payment_ledger`、`02_fib_compute`、`03_outcome4_async`、`04_ct_mac`、链接 `std.core.{math,num}` 并完成 `9/17` 摇树裁剪的 `05_multifile_stdlib_app`、`06_crypto_ledger_e2e`），由 [`scripts/verify_cross_target_live.py`](../../../scripts/verify_cross_target_live.py) 验证：在 x86_64 ELF64 实机、Node Wasm32 实机、`rustc -O3 -D warnings` Rust-0 实机、Cranelift、AArch64、RISC-V 64、Mach-O64 即席 SHA-256 `LC_CODE_SIGNATURE`、PE32+ 及 Wall-2 GFC3（`10,168/10,168` 穷举单比特篡改拒绝）上 **61/61** 项实时检查全部通过。
- **Stage-1/Stage-2 自举（Self-Hosting）引导（`10/10` `compiler/**/*.gift`）**：
  - 新增 `compiler/bootstrap_driver.gift` 与 [`scripts/verify_bootstrap.py`](../../../scripts/verify_bootstrap.py)：全部 **10/10** 个 `compiler/**/*.gift` 模块均通过 `giftc check`，在 `elf64`、`wasm`、`gfc3` 与 `rust0` 四个目标上产出一致的确定性裁决 `108` 及逐比特等价的 Pass 1 == Pass 2 SHA-256（替换 Rust `giftc` 的完整编译器自编译仍记录于 `GAP-V3-02`）。
- **运行时、标准库、Wall-2 TCB、SRE 运维、LSP 与编辑器闭环**：
  - 交付 **58/58** 个真实 `std/*/*.gift` 领域模块、强制执行硬安全不变量的 **Wall-2 TCB**（`0` 外部依赖、`#![no_std]`、`#![forbid(unsafe_code)]`、`0` 内联测试；零任意 LOC/SLOC 上限），并在 `gift-verifier --self-test` 中接入全部 12 个真实微核。
  - 新增 `gift-runtime` 生产原语（`GenerationalArena`、`OsIoHost`、`StructuredScheduler`）、**Day-2 SRE `gift-ops`**（`GFTREC01`、`/metrics`、`/livez`/`/readyz`、`doctor`）、**多语言 `Secret` 脱敏**、完整 **LSP 3.17** IDE 套件及 **VS Code 扩展 v1.0**。

## [0.2.0] - 2026-11-30

### 新增（Added）

- **全部 5/5 项 `λ_GUA` 下界饱和最优算法（Rust 2024 实装并通过单元测试）**：
  1. **SSA 弦图 `O(|V| + |E|)` LexBFS-PEO 精确着色**（`crates/gift-codegen/src/ssa_graph_color.rs`：`lex_bfs_peo`、`is_perfect_elimination_order`、`color_chordal_ssa_peo`，搭配 George-Appel IRC `allocate_registers_irc` 与 `verify_irc_coloring`）。
  2. **按需局部 CEGAR 打包 Octagon（`±x ± y <= c`）域提升**（`crates/gift-verify/src/range_cert.rs`：`OctagonZone`、`DEFAULT_OCTAGON_FUEL`、`lift_cegar_octagon_refinement`）。
  3. **固定阶数 `d` AARA 二项式基 LP 成本语义**（`crates/gift-verify/src/smtlib.rs`：`AaraBinomialPotential`、`AaraCostConstraint`、`AaraCostCertificate`、`verify_aara_binomial_cost_bound`）。
  4. **CALM 三层自动 RTT 下界综合**（`crates/gift-effect/src/persisted_cps.rs`：`CalmRttTier`、`classify_effect_label_tier`、`CalmSynthesisVerdict`、`synthesize_calm_rtt_tier`，覆盖 `0 RTT` 单调 / `0 RTT` Escrow 有界 / `>= 1 RTT` 协调屏障）。
  5. **零证明税主类型推断**（`crates/gift-typeck/src/jpi5.rs`：`Multiplicity::{Zero, One, Omega}`、`PrincipalJudgment`、`infer_zero_tax_principal`）。
- **共享 `gift-ir::unified_kernel`（`crates/gift-ir/src/unified_kernel.rs`，`501` LOC）**：
  - 在 `egraph`、`sccp_gvn_licm`、`alias_escape_sroa`、`liveness_layout`、`structurizer`、`sea_of_nodes_gcm`、`loop_opt`、`ipo_inliner`、`polyhedral_vec`、`persisted_cps_emit`、`jpi5` 与 `congruence_euf_arith`（以及 `isel_sched` 与 `range_cert`）之间统一复用 `UnionFind`、`MonotoneLattice`（`Lattice` + `solve_monotone_fixed_point` / `FixedPointOutcome`）、`ClosedInterval` 与 `node_operand_ids`。
- **横跨 27 个 Crate 的双墙 Clean Spec v1.0 全面重构**：
  - 将工作区重构为 27 个 Rust 2024 crate（`MSRV 1.100`、`resolver = "3"`、`#![forbid(unsafe_code)]`，采用确定性 `BTreeMap`/`BTreeSet` 数据结构，零 `HashMap`/`RandomState`），将严格零外部依赖的 Wall-2 TCB（`15` 个 crate）与 Wall 1（`12` 个 crate，同时支持 `--no-default-features` 自包含构建以及 `Cargo.lock` 中受特性门控的 Cranelift/Wasm/CLI 库）物理隔离：
    - **11 个核心 Crate（`crates/`）**：`gift-tcb-core`、`gift-ir`、`gift-syntax`、`gift-typeck`、`gift-mem`、`gift-effect`、`gift-verify`、`gift-codegen`、`gift-runtime`、`gift-lsp` 与 `gift-ops-core`。
    - **13 个 Wall-2 TCB Crate（`tcb/`）**：12 个 `#![no_std]` 微核（`gift-mk-src-za`、`gift-mk-memir`、`gift-mk-mach-rv64`、`gift-mk-mach-a64`、`gift-mk-mach-x86`、`gift-mk-mach-wasm`、`gift-mk-epoch-lens`、`gift-mk-gpu-spirv`、`gift-mk-mmio-svd`、`gift-mk-rtic-srp`、`gift-mk-mpk-x86`、`gift-mk-crypto-ct`）加 `gift-verdict-mux`。
    - **3 个 CLI 二进制（`bin/`）**：`giftc`、`gift-verifier` 与 `gift-ops`。
  - 锁定 21 词 Clean Spec v1.0（`202` 条展开 BNF 规则、`0` 个 LL(1) 冲突、`128-bit` `UpqNode` IR 含 `101` 个操作码、`17` 个逐字节线协议结构、`98` 条诊断码，以及 `tests/redteam/manifest_check.rs` 中的 `64/64` 对抗红队向量），由 [spec/machine/check_clean_spec.py](../../../spec/machine/check_clean_spec.py) 与 [scripts/verify_v02_world_standard.py](../../../scripts/verify_v02_world_standard.py) 机械验证。
  - 发布架构标准文档：[docs/architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md](../../architecture/UNIFIED_MINIMAL_COMPILER_ALGEBRA.md)、[docs/architecture/COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md](../../architecture/COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md)、[docs/architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md](../../architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md) 与 [docs/architecture/MULTI_TARGET_CODEGEN_STANDARD.md](../../architecture/MULTI_TARGET_CODEGEN_STANDARD.md)。
- **零 `rustc` 8 目标原生、Wasm32、SPIR-V 与手写级 Rust-0 后端（`crates/gift-codegen`）**：
  - 不调用 `rustc` 直接从 `UpqModule` 发射机器码、字节码与 Rust-0 源码（基于 `examples/v1_showcase/02_fib_compute.gift` 实测）：
    - **Linux x86-64 ELF64**（`--target elf64`，`4,513 B`，`crates/gift-codegen/src/elf64.rs` + `x86_64.rs`）
    - **Windows x86-64 PE32+ `.exe`**（`--target pe64`，`2,048 B`，`crates/gift-codegen/src/pe64.rs`）
    - **Linux AArch64 ELF64**（`--target aarch64-elf64`，`4,608 B`，`crates/gift-codegen/src/aarch64.rs`）
    - **macOS ARM64 Mach-O64**（`--target aarch64-macho64`，`49,152 B`，`crates/gift-codegen/src/macho64.rs`）
    - **Linux RISC-V 64 ELF64**（`--target riscv64-elf64`，`4,700 B`，`crates/gift-codegen/src/riscv64.rs`）
    - **确定性 WebAssembly 32（`Wasm-Det`）**（`--target wasm`，`252 B`，`crates/gift-codegen/src/wasm_emit.rs`）
    - **SPIR-V GPU 字节码**（`--target spirv`，`876 B`，`crates/gift-codegen/src/spirv_emit.rs`）
    - **手写级 Rust-0（Rust 2024）**（`--target rust0`，`2,843 B`，附带 `2` 份 `VerifiedRange` 证书与真实参数名，`crates/gift-codegen/src/rust0_masterpiece.rs`）
- **完整 12 趟优化与表示合成管线（`crates/gift-ir`、`crates/gift-verify`、`crates/gift-effect`、`crates/gift-codegen`）**：
  - 贯通确定性 12 趟管线：`IPO L1i Inliner -> SCCP/GVN/LICM -> E-Graph -> Click GCM -> Polyhedral GCD/Banerjee + SLP -> Pettis-Hansen -> LexBFS-PEO Chordal & George-Appel IRC -> ReprSynth -> VerifiedRange/CEGAR Octagon Proof Erasure -> Native AVX2/NEON + PersistedCps/CALM + Handcrafted Rust-0`。
- **三区可弹射 Rust 2024 工作区（`giftc eject`）与 4 语言多语绑定生成（`giftc bindgen`）**：
  - 新增 `giftc eject`，支持生成三区可弹射 Rust 2024 工作区并执行自动健全性审计（`crates/gift-codegen/src/rust0_masterpiece.rs` 中的 `emit_masterpiece_rust0`、`emit_single_crate_rust0`、`audit_rust0_masterpiece`），具备 `VerifiedRange` 证明擦除并保留真实参数名。
  - 新增 `giftc bindgen --lang rust|ts|python|wit` 4 语言 FFI 绑定生成（`crates/gift-codegen/src/rust_bindgen.rs`、`crates/gift-codegen/src/polyglot_bindgen.rs`）。
- **表示检视（`giftc inspect`）与差分预言机验证（`--verify-diff`）**：
  - 新增 `giftc inspect <file.gift>`，按可观测性对称律检视编译器合成的表示（`ReprSynth`）、`VerifiedRange` 证明擦除证书及优化趟信息。
  - 在 `giftc build` 中新增 `--verify-diff`，对照确定性 `UpqVm` 预言机交叉核验编译产物的语义等价性（`crates/gift-runtime/src/diff_oracle.rs`）。
- **Wall-2 零依赖 TCB（`L2`）与 93 个 Lean 4.36.0 证明模块（`L1`）**：
  - 交付 `crates/gift-tcb-core`（`1,695 / 2,000 SLOC`、`#![no_std]`、出度 `0`、`GFC3-v1` 证明证书验真器 + SHA-256 微核）、`tcb/gift-verdict-mux`（`158 / 220 SLOC`）、`bin/gift-verifier`（`315 / 400 SLOC`）以及全部 12 个 `#![no_std]` `tcb/gift-mk-*` 微核（每个 `182–349 / 450 SLOC`），由 [scripts/check_tcb_sloc.py](../../../scripts/check_tcb_sloc.py) 与 [scripts/check_star11_dag.py](../../../scripts/check_star11_dag.py) 机械化强制校验。
  - 将 `proofs/lean4/` 下的 Lean 4.36.0 形式化证明库扩展至 **93 个模块 / 1,736 条公开定理 / `0 sorry` / `0 admit` / `0` 自定义 `axiom`**（`L1` 抽象模型证明；后续随 L2 线协议/IR 精化扩展至 95 个模块 / 1,820 条定理）。
- **确定性 `UpqVm`、`58` 个 `std.*` 模块、`9` 份自举源码与 `4` 个展示程序**：
  - 在 `crates/gift-runtime` 中新增确定性 `UpqVm` 执行、`SimRuntime`（`GFTREC01`）及默认拒绝的 `CapabilityGate` 标志（`--allow-net`、`--allow-fs`、`--allow-clock`、`--allow-env`、`--allow-ai`）。
  - 填充 `std/` 下 `58` 个标准库模块、`compiler/` 下 `9` 份三区自举编译器文件（`zone_a`、`zone_b`、`zone_c`）以及 `examples/v1_showcase/` 下 `4` 个展示程序（`01_payment_ledger.gift`、`02_fib_compute.gift`、`03_outcome4_async.gift`、`04_ct_mac.gift`）。
  - 接通统一开发与运维 CLI：`giftc`（含 `--verify-diff` 的 `build`、`check`、`run`、`verify`、`inspect`、`eject`、`doctor`、`test`、`fmt`、`doc`、`lint`、`fix`、`lsp`、`pkg`、`compat-check`、`bindgen`、`mcp`）、`gift-verifier`（`--gates`、`--self-test`、`--verify-gfc3`）与 `gift-ops`（`pkg`、`sysroot`、`ddc`、`publish`、`pitr`、`chaos`、`telemetry`、`sbom`、`calibrate`）。

### 变更（Changed）

- **累计净代码缩减（`crates+bin` 从 `121,597` 降至 `81,962` LOC，净减 `-39,635` LOC，`-32.6%`）**：
  - 将重复的格求解、并查集、区间与操作数提取路径统一收敛至 `gift-ir::unified_kernel`；将 `opt.rs`（`1,396 -> 344` LOC）、`regalloc.rs`（`924 -> 249` LOC）与 `wasm_spirv.rs`（`610 -> 159` LOC）压缩为薄兼容门面；对 `rust0_masterpiece.rs` 去重（`5,106 -> 3,654` LOC）；并实施表驱动 ISA/前端压缩，同时保持 Wall-2 `tcb/` 原封不动。
- 将 Wall 2（`crates/gift-tcb-core`、`tcb/*`、`bin/gift-verifier`）隔离为 `0` 外部 Cargo 依赖，同时在 Wall 1（`Cargo.toml`、`Cargo.lock`）中通过特性门控启用第三方库（Cranelift、Wasm 编解码器、`egg`、`blake3`、`clap`、`miette`、`lsp-types`、`serde`、`toml`）。
- 将仓库文档整合至[五平面文档架构](../../governance/DOCS_ARCHITECTURE.md)，配合确定性投影与[退役材料的 Git 溯源记录](../../archive/README.md)。
- 将预检门禁统一整合至 [scripts/verify_v02_world_standard.py](../../../scripts/verify_v02_world_standard.py) 与 [justfile](../../../justfile)。

### 移除 / 归档（Removed / Archived）

- 将前代 14-crate 工作区快照（`94d27b90`）归档于 Git 溯源记录，并从活跃的 `v0.2.0` 工作区中移除已替代的旧教程目录及退役 CI 工作流（`.github/workflows/rust-lean-ci.yml`）。

## [0.1.0] - 2026-11-27

首个公开候选发布版本，确立了初始 Gift P-1 表层语法、11-crate Rust 2024 工作区、21 项 `sota-wheels` 生态依赖、9 趟 Rust-0 代码生成管线、`{syn, sha2}` Wall-2 验真器、67 个 Lean 4.36.0 证明模块（`1,794` 条定理、`0 sorry`）及 8 门 CI 预检。

### 新增（Added）

- **P-1 LL(1) 表层语法**：冻结 22 词表层语法（`ADR-072`/`ADR-074`）、80 个词法单元、150 条无冲突 LL(1) 产生式、7 种字面量形式以及 Unicode NFC / Bidi 安全守卫。
- **11-Crate Rust 2024 工作区**：初始 `#![forbid(unsafe_code)]` 工作区（`gift-numerics`、`gift-codec`、`gift-security`、`gift-kernel-checker`、`gift-vm`、`gift-runtime-ledger`、`gift-v1-frontend`、`gift-verifier`、`gift-ops`、`gift-client-wasm`、`gift-cli`），配备 `21/21` `sota-wheels` 依赖与 9 趟 Rust-0 代码生成。
- **Lean 4.36.0 形式化证明库（初始发布）**：横跨 7 个领域的 67 个叶证明模块（`0 sorry`、`0 admit`、`0` 自定义 `axiom`）。
- **CI 静态门禁与 Diátaxis 治理**：8 个 Python 预检门禁、单一诊断注册表以及手工文档与生成投影的分离机制。

## [0.1.0-preview] - 2026-11-27

初始预发布基线，确立了单一主干（Single-Spine）编译器架构、11-crate Rust 2024 工作区、首批 57 个 Lean 4.36.0 证明模块以及静态 SSOT 校验脚本。
