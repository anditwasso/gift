> **语言**: [English](../../../OPEN_GAPS.md) | **简体中文**

# 开放缺口与诚实 `v0.3 -> v1.0` 验收台账

> **非规范性中文参考译本**：本文件对应规范性英文原件 [`OPEN_GAPS.md`](../../../OPEN_GAPS.md)。如存在表述差异，以规范性英文原件为准。

本文档是 `v0.2.0` 中**未完成工程与验证缺口**、**近期已闭合架构缺口**及其机械闭合标准的唯一权威台账。已交付子系统状态见 [`PROJECT_STATUS.md`](PROJECT_STATUS.md)；里程碑切线见 [`ROADMAP.md`](ROADMAP.md)；静态信任边界见 [`TRUST_BOUNDARY.md`](TRUST_BOUNDARY.md)。

## 1. 活跃工程与验证缺口（`v0.3` 至 `v1.0`）

<a id="1-active-engineering-gaps-v03---v10"></a>

| 缺口 ID | 严重级别 | 归属 RFC | 目标版本 | 当前 `v0.2.0` 状态 | 具体闭合验收标准 |
| :--- | :---: | :--- | :---: | :--- | :--- |
| **`GAP-V3-01`** Charon/Aeneas `L2.5` TCB 提取、`L3` 认证后端与托管 `lean4` CI 执行 | **P0** | [RFC-002](../../rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md) | `v0.3` | **已在本地部分实现（`L2.5`/`L3` 与托管 CI 仍开放）**：`T0` Rust/Lean 常量一致性通过（`verify_l25_tcb_equivalence.py`）；`L1`/`L2` 抽象与线协议/IR 精化 Lean 4 模型在本地通过 `cd proofs/lean4 && lake build && lake exe axiom-check` 验证，实现 **0 sorry / 0 自定义公理**（覆盖 **88** 个受审模块中的 `28,601` 条受审声明、**97** 个 `.lean` 文件、**1,789** 条公开定理）——具体而言，[`BackendBisimulation.lean`](../../../proofs/lean4/Gift/Refinement/BackendBisimulation.lean) 为 **`T1`/`L1`–`L2` 抽象参数化 LTS 模型**（非具体机器码后端双模拟），[`Gfc3L3Refinement.lean`](../../../proofs/lean4/Gift/Refinement/Gfc3L3Refinement.lean) 为手写 Lean 4 **`T2.5` 桥接规范**（非机械提取的完整 `L3` Aeneas 认证编译器）；`crates/gift-tcb-core/` 静态 `L2.5` 提取就绪检查通过（`scripts/verify_l3_aeneas_bridge.py`：**0** 个阻塞项、**13/13** 个 TCB 声明）。[`.github/workflows/lean4-and-mece-ci.yml`](../../../.github/workflows/lean4-and-mece-ci.yml) 与 [`ci.yml`](../../../.github/workflows/ci.yml) 当前仅运行**静态就绪检查** `python3 -B scripts/verify_l3_aeneas_bridge.py`（未启用 `--run-charon-aeneas`，且未安装 `charon`/`aeneas`）。**仍开放**：（1）在托管 Linux CI 中安装并实跑 `charon` + `aeneas` 机械化 `L2.5` 提取（`--run-charon-aeneas`）；（2）在托管 Linux CI 上绿色通过 `lake build && lake exe axiom-check`；（3）完成面向具体后端发射器（`elf64`/`wasm32`/`rust0`）的真正 `L3` 认证精化双模拟证明。 | 安装 `charon`/`aeneas` 并在托管 Linux CI 中绿色运行 `.github/workflows/lean4-and-mece-ci.yml`（覆盖 100% `.lean` 文件执行 `verify_l3_aeneas_bridge.py --run-charon-aeneas`、`lake build` 与 `lake exe axiom-check`），并完成具体后端的 `L3` 认证双模拟证明。 |
| **`GAP-V3-02`** 后端整合清理 *（自举目标：**已收口 / 由 [ADR-078](docs/adr/ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md) 替代为非目标**）* | **P2** | [RFC-001](../../rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md) · [ADR-078](docs/adr/ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md) | `v0.3` | **自举范围已由 [`ADR-078`](docs/adr/ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md) 正式收口为永久非目标**（Rust `giftc` 为永久正式编译器；`compiler/*.gift` 正式重定义为**语言表达力、Stage-0 确定性与四目标执行一致性基准套件**）。**已交付**：纯意图表层语法 + 完整**非标量原生代码生成与单态化**（`IrCompoundLayout`、结构体/嵌套、借由 `EnumNew`/`EnumTag`/`EnumPayload` 的载荷枚举、借由 `ArrayNew`/`IndexAddr`/`SliceNew`/`SliceLen`/`SliceGet`/`SliceSet` 的数组/切片、记忆化泛型合一）跨 `UpqVm`、`Cranelift`、`Wasm32`、`x86_64`、`aarch64`、`riscv64` 与 `#![no_std]` `rust0/`（`GiftSlice<T>`）；**63/63** `std/` 模块（含 5 个 Phase A 模块）；全部 **7** 个消费者上 **101/101** `OpCode` 完备覆盖（`scripts/check_semantic_mece.py`）；以及 Stage-0 确定性与四目标执行一致性（`scripts/verify_bootstrap.py`：`elf64`/`pe64`/`wasm`/`gfc3`/`rust0` 上 Pass 1 == Pass 2 位精确 SHA-256 一致、一致退出裁决 `79`、`gift-verifier` ACCEPTED）。**仍开放**：后端整合清理（退役重复遗留汇编代码生成路径）。 | 完成剩余 Wall-1 后端整合清理（退役重复遗留汇编路径，同时保持多后端差分一致性）。 |
| **`GAP-V3-04`** 真实外部 Zone C 提供者（`D01`–`D10`）与生产级 `gift-ops` 持久化存储 | **P1** | [RFC-004](../../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) | `v0.4` | **已实现**：`DOMAIN_EXTENSION_CATALOG`（7 项 RFC-004 抽象）、CRLF 帧封装 DAP 服务器（`giftc debug --dap` + `--self-test`）、LSP 3.17（`documentSymbol`、`signatureHelp`、UTF-16 跨度）、**63/63** 纯意图 `std/` 模块，以及 **10/10** `examples/product_showcase/` 应用。**仍开放**：将 `gift-ops`（`ddc`、`pkg`、`publish`、`pitr`、`sbom`、`telemetry`、`chaos`、`calibrate`、`replay`）与 `D01`–`D10` Zone C 适配器接入真实外部 PostgreSQL、`io_uring`、TLS/PQC、FHIR/MMIO、`tantivy`/`duckdb`/`pgoutput` 以及 OTLP/Prometheus 采集器，外加 `GFTREC01` 反向回放调试。 | 为 `D01`–`D10` 接入生产级 Zone C 运行时绑定，将 `gift-ops` 连接至真实持久化存储与 OTLP/Prometheus 采集器并配备端到端集成测试，同时为 `giftc debug --dap` 增加 `GFTREC01` 反向回放调试。 |
| **`GAP-V1-01`** 原生 macOS ARM64、Windows x86-64 与嵌入式 HIL 执行运行器 | **P1** | [RFC-001](../../rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md) · [RFC-002](../../rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md) | `v1.0` | **AArch64 ELF64（7/7）** 与 **RISC-V 64 ELF64（7/7）** 示范二进制文件在 `qemu-aarch64` / `qemu-riscv64` 7.2.22 下实时执行，与 `x86_64`、`wasm32`、`aarch64`、`riscv64`、`cranelift-exe`、`rust0` 及 `UpqVm` 保持位精确一致；`examples/langsec_http1_framer/http1_framer_spec.gift` 通过 `giftc check --verify`。**仍开放**：Mach-O64（带临时 SHA-256 `LC_CODE_SIGNATURE`）与 PE32+ 在 Linux x86-64 宿主上仅完成了结构化验证，原生 macOS ARM64、原生 Windows x86-64 与物理嵌入式 HIL 硬件执行仍待 `v1.0` 闭合。 | 在 `v1.0.0` 之前，在原生 macOS ARM64、原生 Windows x86-64、裸机 Linux AArch64/RISC-V 64 宿主与物理嵌入式 HIL 硬件上运行持续端到端原生执行与 Gate 3 机器码微内核验证（`gift-mk-mach-*`）。 |
| **`GAP-V1-02`** 托管 SLSA 来源证明与 `v1.0` 线协议冻结 | **P2** | [RFC-003](../../rfcs/RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) | `v1.0` | **已实现**：`RUSTDOC-API` 已清零、VS Code 文法/代码片段已对齐 21 词语法、实时 Wasm32 Playground（`playground/gift_wasm_client_bg.wasm`）、三级全信息分形 MECE（`S1`–`S6`）验证器（`scripts/check_mece_blueprint.py` + `scripts/check_semantic_mece.py`）、[`.github/workflows/lean4-and-mece-ci.yml`](../../../.github/workflows/lean4-and-mece-ci.yml)，以及产出 `SHA256SUMS` 与 CycloneDX SBOM 的[发布工作流](../../../.github/workflows/release.yml)。**仍开放**：托管 SLSA v1.0 DSSE 来源证明、`cargo-deny`/`cargo-audit` CI 强制检查以及永久性 `v1.0` 线协议冻结。 | 启用托管 SLSA v1.0 DSSE 来源证明与 `cargo-deny`/`cargo-audit` CI 强制检查，并依据 [`STABILITY.md`](../../../STABILITY.md) 冻结 `GFC3-v1`、`GFI2`、`GFTSPAN1`、`GFABI1` 及 CLI 契约。 |

## 2. 近期已解决缺口

<a id="2-recently-resolved-gaps"></a>

以下架构、验证工具链、安全加固与文档缺口均已闭合，并对照各自归属规范完成验证：

| 已闭合 ID | 已解决范围 | 闭合证据与权威锚点 |
| :--- | :--- | :--- |
| **`CLOSED-01`** | **SMT 求解组合（`z3` + `cvc5`）与 Wall-2 `GFC3-v1` 加固（`L2`）** | `crates/gift-verify/src/portfolio.rs` 与 `smtlib.rs` 中实现持久化 SMT-LIB2 `SolverPortfolio`（实时 `z3 4.8.12` 与 `cvc5 1.0.3`，配备确定性 `rlimit` 与 `random_seed = 0`），并在 `crates/gift-tcb-core/src/gfc3.rs` 中配对双见证 `OP_ANTI_TAUT`、独热 `OP_RES_CONS` 与故障关闭 `require_sort`。 |
| **`CLOSED-02`** | **Rustdoc 失效文档内链接与 API 契约卫生（`RUSTDOC-API`）** | 失效文档内链接与 `RUSTDOC-API` 告警全部清零，并通过 `RUSTDOCFLAGS="-D warnings -D rustdoc::broken_intra_doc_links" cargo doc --workspace --no-deps` 与 [`docs/contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md`](../../contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md) 强制执行。 |
| **`CLOSED-03`** | **三级全信息分形 MECE（`S1`–`S6`）、101/101 OpCode 完备性与 CI 闸门** | 经由 [`RFC-005`](../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) 批准，锁定于 [`docs/architecture/MECE_HARD_PROOF_MASTER_BLUEPRINT.md`](../../architecture/MECE_HARD_PROOF_MASTER_BLUEPRINT.md)，并由 `scripts/check_mece_blueprint.py`（`unowned == 0`、`multi_owned == 0`、30 张图 `G01`–`G30`）、`scripts/check_semantic_mece.py`（全部 **7** 个消费者上 **101/101** `OpCode` 完备覆盖）与 [`.github/workflows/lean4-and-mece-ci.yml`](../../../.github/workflows/lean4-and-mece-ci.yml) 机械强制执行。 |
| **`CLOSED-04`** | **十大行业零关键字垂直架构（`D01`–`D10`）** | 在 [`RFC-004`](../../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) 与 [`docs/domains/README.md`](../../domains/README.md)（`D01`–`D10`）中完成，实现 `+0` 全局关键字与 `+0` Wall-2 TCB crate，形式化分离 `CryptoSecret` 与 `PrivacyPhi`，并由 `DOMAIN_EXTENSION_CATALOG`（7 项 RFC-004 抽象）支撑。 |
| **`CLOSED-05`** | **Diátaxis 五平面文档结构与物理测试分离宪法（`TEST-SEP`）** | 建立于 [`docs/README.md`](../../README.md)、[`docs/ARCHITECTURE.toml`](../../ARCHITECTURE.toml) 与 [`docs/contributing/TEST_CODE_SEPARATION_CONSTITUTION.md`](../../contributing/TEST_CODE_SEPARATION_CONSTITUTION.md)；`TEST-SEP` 清零（`wall2_tcb_violations: 0`、`wall1_inline_files: 0`、`whitebox_sloc_violations` 清零）。 |
| **`CLOSED-06`** | **运行时、C-ABI、OS、`SecretArena` 与微内核加固（`GAP-V3-03` — 已闭合）** | 依据 [`RFC-003`](../../rfcs/RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) 实现：`verify_zone_a_raw_bytes`、`SecretArena` 析构清零 + `compiler_fence`、`run_panic_firewall`、路径遍历拒绝 + RFC 2104 `hmac_sha256`、故障关闭宿主桥接，以及全部 **12** 个 Wall-2 微内核的 `.get()` / `checked_*` 越界检查算术。 |
| **`CLOSED-07`** | **纯意图表层语法、标准库打磨与产品级示范应用** | 实现纯意图表层语法（`.Variant`、`A \| B` 或模式、`{ ..base, ... }` 展开、`{ x, .. }` 剩余模式、匿名契约、可选 `#1..#N` 线标签、可选 `fn` 参数/返回、`fn f(x) = expr`、一元 `-`、多态 `print(...)`、lambda + 管道优先级）、规范 `giftc fmt`、**63/63** 纯意图 `std/**/*.gift` 模块（58 个基线模块 + 5 个 Phase A 纯 Zone A 模块）、**7/7** 纯意图 `examples/v1_showcase/*.gift` 应用、**10/10** 纯意图 `compiler/` 夹具模块，以及 `examples/product_showcase/` 下 **10/10** 真实产品级示范应用（`01..10`）。 |
| **`CLOSED-08`** | **实时 Wasm32 Playground、LSP 3.17、CRLF DAP 与模块化 `rust0/` 代码生成** | 交付实时 Wasm32 Playground（`playground/gift_wasm_client_bg.wasm`），将 **LSP 3.17**（`crates/gift-lsp`）升级至完整 UTF-16 诊断/定义跨度、`textDocument/documentSymbol` 与 `textDocument/signatureHelp`，实现 CRLF 帧封装 **DAP** 服务器（`giftc debug --dap` + `--self-test`），并将 `rust0_masterpiece.rs` 分解为 **6 子模块**的 `crates/gift-codegen/src/rust0/` 架构。 |
| **`CLOSED-09`** | **永久 Rust `giftc` 编译器与非自举架构裁决（`GAP-V3-02` 自举范围已替代）** | 锁定于 [`ADR-078`](docs/adr/ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md)：Rust `giftc` 为永久正式编译器，Stage-1/2/3 自举显式声明为永久非目标（以 Wall-2 TCB 零循环信任 + 多后端差分一致性 + 反重复造轮子零维护税替代），并将 `compiler/*.gift` 正式重定位为**语言表达力、Stage-0 确定性与四目标执行一致性基准套件**（`scripts/verify_bootstrap.py`）。 |

## 3. 验证与环境边界

- **严格保证格（`T0` 实时 · `L1`/`L2` 本地实时 · `L2.5`/`L3` 开放）**：
  - **`T0`**：实时 Rust/Lean 常量与线协议一致性（`verify_l25_tcb_equivalence.py`）。
  - **`L1` 与 `L2`（抽象与线协议/IR 模型）**：**97** 个 `.lean` 文件（**1,789** 条公开定理、`0 sorry`、`0` 自定义 `axiom`，锁定 Lean 4.36.0）已在本地通过 `lake build && lake exe axiom-check` 实时验证（覆盖 **88** 个受审模块中的 `28,601` 条受审声明），遵守三公理白名单（`propext`、`Classical.choice`、`Quot.sound`）。具体而言，`BackendBisimulation.lean` 为 **`T1`/`L1`–`L2` 抽象参数化 LTS 模型**，`Gfc3L3Refinement.lean` 为手写 **`T2.5` 桥接规范**——二者均不构成完整的 `L3` Aeneas 认证编译器。
  - **`L2`（实时求解器与 Wall-2）**：实时 **`z3 4.8.12`** + **`cvc5 1.0.3`** `SolverPortfolio` 与加固的 Wall-2 `GFC3-v1` 验证器（`gift-verifier`）。
  - **`L2.5` 与 `L3`（开放 — `GAP-V3-01`）**：`crates/gift-tcb-core/` 静态 Aeneas 就绪性在本地与 CI 中通过 `python3 -B scripts/verify_l3_aeneas_bridge.py` 检查（**0** 个阻塞项、**13/13** 个声明）；实时 `charon`/`aeneas` 二进制提取（`--run-charon-aeneas`）**尚未在 CI 中执行**（[`.github/workflows/ci.yml`](../../../.github/workflows/ci.yml)、[`.github/workflows/lean4-and-mece-ci.yml`](../../../.github/workflows/lean4-and-mece-ci.yml)），且具体后端的 `L3` 认证双模拟仍处于**开放**状态。
- **实时工具链二进制文件**：`lld 14.0.6`、`z3 4.8.12`、`cvc5 1.0.3` 及 `qemu-aarch64` / `qemu-riscv64` 7.2.22 已安装并实时运行。
- **`1.0.0` 之前的实验性表面**：在 `v1.0.0` 之前，线协议模式（`GFC3-v1`、`GFI2`、`GFTREC01`）、内部 `UpqNode` 操作码与 CLI 子命令可能在 `0.y.0` 次版本之间演进（[`STABILITY.md`](../../../STABILITY.md)）。
- **编辑器与调试协议状态**：`editors/vscode-gift/` 已将其 TextMate 文法与代码片段对齐至 21 词语法，并集成了 **LSP 3.17**（`giftc lsp --stdio`，含 UTF-16 跨度、`documentSymbol` 与 `signatureHelp`）以及 CRLF 帧封装 **DAP**（`giftc debug --dap`），而 `GFTREC01` 反向回放调试仍开放（`GAP-V3-04`）。

## 4. 历史验收义务路由

每一行给出前序历史义务的当前审查入口与待核验的证据。原始措辞、原始归属与历史结论保留在[锁定需求矩阵](../../archive/README.md#1-immutable-git-object-retrieval--retired-trees)中。判断适用性须以完整源行为准；路由仅指派审查入口，当前闭合须以归属契约下的证据或显式替代决策为准。

<a id="historical-obligation-routing"></a>

| 原始 ID | 当前审查入口 | 验收证据或替代路径 |
| :--- | :--- | :--- |
| `H45-01` | [工作区与依赖边界](ARCHITECTURE.md) | 在沿用任何旧物理拆分之前，先审查当前依赖闭包与最小公共 IR API。 |
| `H45-02` | [Clean Spec 与编译器阶段](../../../spec/README.md) | 通过当前入口验证 check/build/run，并清点对已退役前端的引用。 |
| `H45-03` | [目标执行缺口](#1-active-engineering-gaps-v03---v10) | 在源码解析、虚拟机与生成的 Rust 之间运行正向、负向与边界一致性测试。 |
| `H45-04` | [生产运维缺口](#1-active-engineering-gaps-v03---v10) | 验证真实运维调用、退出状态、持久化回读以及相关 TypeScript 消费者的迁移。 |
| `H45-05` | [产物验证](#1-active-engineering-gaps-v03---v10) | 将早期验证器退役与当前入口上的正/负向证书检查区分开来。 |
| `H45-06` | [CLI 与诊断](../../guides/TESTING_AND_DIAGNOSTICS.md) | 在无效源码上验证精确的诊断码、源码跨度与退出行为。 |
| `H45-07` | [产物验证](#1-active-engineering-gaps-v03---v10) | 跨文件调用、符号身份与累积资源上独立验证最终产物。 |
| `H45-08` | [Clean Spec 与编译器阶段](../../../spec/README.md) | 验证所有权复用与索引边界检查消除保持值、效应与内存行为不变。 |
| `H45-09` | [规划中的下游客户端](../../architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md#34-downstream-client--ui-boundary-v12-planned-design-contract) | 验证锁定的 Wasm 校验器、宿主执行、边界夹具与 ABI 往返；客户端设计自持其二进制体积预算。 |
| `H45-10` | [证明证据](../../../proofs/README.md) | 将文法检查、Lean 内核重放与公理审计绑定至同一受检代码树。 |
| `H45-11` | [当前命令分发](../../reference/CLI_REFERENCE.md#giftc-commands) | 将历史紧凑修复输出与当前诊断对齐，核验诊断码、跨度、修复数据与退出状态。 |
| `H45-12` | [迁移工作流](../../guides/POLYGLOT_MIGRATION.md) | 验证遗留代码转译保留契约、值与效应，并拒绝歧义情形。 |
| `H45-13` | [Clean Spec 与编译器阶段](../../../spec/README.md) | 测试包别名、可见性、菱形依赖与依赖环拒绝。 |
| `H45-14` | [当前命令分发](../../reference/CLI_REFERENCE.md#giftc-commands) | 将当前清单哈希与可复现依赖解析、失效与运行时能力预算区分开来。 |
| `H45-15` | [文档注册表](../../ARCHITECTURE.toml) | 验证每个文法、符号、诊断与线协议消费者都读取其归属源并检测漂移。 |
| `H45-16` | [标准库](../../../std/README.md) | 将前序导出映射至当前标准库，并对比值结果或效应轨迹。 |
| `H45-17` | [运行时源码](../../../crates/gift-runtime/) | 跨重启与提交边界故障回读持久化提交，并验证 fsync 行为。 |
| `H45-18` | [生产恢复](../../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md#4-production-recovery-and-shutdown-acceptance) | 通过真实存储演练经认证的检查点、停机排空以及取消后的已提交前缀恢复。 |
| `H45-19` | [线协议与绑定](../../../contracts/README.md) | 测试真实跨进程语言消费者、畸形输入、超时与错误处理。 |
| `H45-20` | [编辑器验收](../../../editors/vscode-gift/README.md) | 在 100K-LOC 语料库上复现前序 `< 50 ms` 阈值，或记录同等范围的替代指标；在锁定机器与语料上保留冷/热延迟、p95、内存与清理数据。 |
| `H45-21` | [目标执行缺口](#1-active-engineering-gaps-v03---v10) | 在语料库上运行公共编译器入口，并对比可执行 Rust 的成功与失败语义。 |
| `H45-22` | [工作区与依赖边界](ARCHITECTURE.md) | 以当前零外部依赖的 Wall-2 策略取代前序已废止的依赖假设。 |
| `H45-23` | [文档注册表](../../ARCHITECTURE.toml) | 将生成的投影与权威工作区元数据（含依赖边与漂移响应）进行对比。 |
| `H45-24` | [Git 溯源](../../archive/README.md) | 保留精确原始路径，并将每条延续声明绑定至当前决策或证据。 |
| `H45-25` | [工程证据](../../../scripts/README.md) | 对照当前卫生策略核验受追踪路径、打包路径与公开产物内容。 |
| `H45-26` | [产物验证](#1-active-engineering-gaps-v03---v10) | 测试有界外部求解器进程与受支持的证明导入，包含拒绝用例。 |
| `H45-27` | [发布流程](../../governance/REPOSITORY_HYGIENE.md#release-procedure) | 使用重映射路径与输入/输出摘要验证独立自举与可复现性。 |
| `H45-28` | [安全运维](../../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md) | 验证目标输出中的机密擦除，并在真实硬件上以锁定参数测量时序。 |
| `H45-29` | [目标执行缺口](#1-active-engineering-gaps-v03---v10) | 确定前序插件格式的当前适用性，包括拒绝与资源耗尽情形。 |
| `H45-30` | [标准库](../../../std/README.md) | 在当前包契约承诺的范围内验证求解器集成、解释输出、离线 sysroot 与锁文件重放。 |
| `H45-31` | [CLI 与诊断](../../guides/TESTING_AND_DIAGNOSTICS.md) | 测试安装、文法与真实编辑器协议会话（包括 DAP 缺口）。 |
| `H45-32` | [运行时源码](../../../crates/gift-runtime/) | 通过确定性回放复现注入的故障，并在缩减后保留同一违例。 |
| `H45-33` | [目标执行缺口](#1-active-engineering-gaps-v03---v10) | 在指定嵌入式目标上获取栈证据与实测预算。 |
| `H45-34` | [生产运维缺口](#1-active-engineering-gaps-v03---v10) | 验证参数化提供者调用、租户隔离、拒绝访问与持久化状态回读。 |
| `H45-35` | [发布流程](../../governance/REPOSITORY_HYGIENE.md#release-procedure) | 验证当前打包与签名；真实浏览器消费者需要单独的可执行验收。 |
| `H45-36` | [运行时源码](../../../crates/gift-runtime/) | 测试生产环境录制、脱敏、回放与有序效应观测。 |
| `H45-37` | [Clean Spec 与编译器阶段](../../../spec/README.md) | 在每个公共入口验证一致的深度、展开与内存预算拒绝。 |
| `H45-38` | [目标执行缺口](#1-active-engineering-gaps-v03---v10) | 在历史指定的目标环境上运行锁定构建与原生执行。 |
| `H45-39` | [生产运维缺口](#1-active-engineering-gaps-v03---v10) | 测试真实运行时适配器、超时与取消、资源清理以及结果传播。 |
| `H45-40` | [生产恢复](../../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md#4-production-recovery-and-shutdown-acceptance) | 验证生成的持久化工作流对真实存储快照进行认证、在解码前拒绝无效状态，并在多次重启间仅重放已提交前缀。 |
| `H45-41` | [安全运维](../../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md) | 验证宿主故障、畸形输入与不可信值的边界拒绝。 |
| `H45-42` | [安全运维](../../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md) | 在真实 KMS 或 HSM 上验证密钥销毁后的回读、提供者授权与审计。 |
| `H45-43` | [CLI 与诊断](../../guides/TESTING_AND_DIAGNOSTICS.md) | 测试跨进程缓存复用、失效、修复与并发写入。 |
| `H45-44` | [工程证据](../../../scripts/README.md) | 为当前消费者运行模糊测试预算，并保留最小化回归用例。 |
| `H45-45` | [生产恢复](../../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md#4-production-recovery-and-shutdown-acceptance) | 运行独立于编译器的确定性浸泡测试并记录调度、事件与故障；除非显式替代，保留原 72 小时验收目标。 |
| `W37-T1` | [工作区与依赖边界](ARCHITECTURE.md) | 审查默认、精简与定向特性闭包以及链接器选择的可复现性。 |
| `W37-T2` | [目标执行缺口](#1-active-engineering-gaps-v03---v10) | 基于共享计划对比真实单 crate 与三区执行，保持受检算术与入口语义。 |
| `W37-T3` | [语义外提决策](../../adr/ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md) | 验证外提生成的辅助函数与重连调用、效应与提前返回保留，以及最终全图栈界。 |
| `W37-T4` | [证明证据](../../../proofs/README.md) | 验证当前相关定理、实现对应关系与线级一致性；按修订版解析历史模块名。 |
| `W37-T5` | [标准库](../../../std/README.md) | 以锁定特性与正/负向配置演练常规提供者入口。 |
| `W37-T6` | [标准库](../../../std/README.md) | 使用权威测试向量与真实消费者验证适用标准。 |
| `W37-T7` | [标准库](../../../std/README.md) | 在实际消费者入口演练受支持的 Unicode、密钥派生、HTTP 签名、量纲单位与遥测契约。 |
| `W37-T8` | [工程证据](../../../scripts/README.md) | 通过目标构建、可执行示例与库测试夹具运行构造与初始化用例。 |
| `W37-T9` | [CLI 与诊断](../../guides/TESTING_AND_DIAGNOSTICS.md) | 验证共享推导与真实调试，含反向单步、脱敏与失败单元原子性。 |
| `W37-T10` | [工程证据](../../../scripts/README.md) | 保留按工作流划分的验收条件，并将当前结果绑定至精确输入与产物。 |
| `W38-T1` | [Clean Spec 与编译器阶段](../../../spec/README.md) | 验证函数、lambda、方法、默认值与不变量语法，含错误恢复与冲突规则。 |
| `W38-T2` | [Clean Spec 与编译器阶段](../../../spec/README.md) | 验证函数类型、接收者检查、捕获规则、不变量义务与调用语义。 |
| `W38-T3` | [产物验证](#1-active-engineering-gaps-v03---v10) | 使用当前签名契约与最终验证器验证函数值与间接调用的一致降级。 |
| `W38-T4` | [运行时源码](../../../crates/gift-runtime/) | 验证函数帧与签名拒绝、单调能力衰减以及字节码版本边界。 |
| `W38-T5` | [标准库](../../../std/README.md) | 验证数学、文本、字节、浮点、路径、JSON 与正则的逐符号结果与燃料消耗。 |
| `W38-T6` | [标准库](../../../std/README.md) | 验证密码学、集合、CPS、内存、可观测性与恢复的逐符号结果与燃料消耗。 |
| `W38-T7` | [标准库](../../../std/README.md) | 验证精简与完整提供者配置、结果行为及解析后的依赖闭包。 |
| `W38-T8` | [工程证据](../../../scripts/README.md) | 验证全库的规范值序列化、效应轨迹与声明的后端支持。 |
| `W38-T9` | [CLI 与诊断](../../guides/TESTING_AND_DIAGNOSTICS.md) | 验证检查点界限、精确栈帧与变量、反向回放及脱敏。 |
| `W38-T10` | [生产运维缺口](#1-active-engineering-gaps-v03---v10) | 验证真实提供者注册、调用回读、默认拒绝行为、超时与取消。 |
| `W39-S1` | [工作区与依赖边界](ARCHITECTURE.md) | 在决定拆分前，先度量最小公共只读 API 与反向依赖方。 |
| `W39-S2` | [工作区与依赖边界](ARCHITECTURE.md) | 在决定独立拆 crate 前，证明图 API 消费者迁移与依赖闭包。 |
| `W39-S3` | [工程证据](../../../scripts/README.md) | 验证语料/测试消费者闭包、默认构建隔离与迁移度量。 |
| `W39-S4` | [线协议与绑定](../../../contracts/README.md) | 在决定拆分前，跨真实进程边界验证 FFI、提升器与绑定消费者。 |
| `W39-S5` | [工作区与依赖边界](ARCHITECTURE.md) | 在同一代码树上保持 Cargo、边界元数据、归属、锁文件与受影响闸门一致。 |
| `W39-S6` | [发布流程](../../governance/REPOSITORY_HYGIENE.md#release-procedure) | 验证完整验收、产物摘要、签名以及分发产物的回读。 |

## 5. 前序需求路由

锁定需求矩阵中的正向表包含 25 个分组行；下表将组合键展开为 32 个独立 ID。原始矩阵及其反向引用保留了每条前序陈述的原始上下文与证据。当前验收以所链接的归属方与所述范围为准。

<a id="historical-requirement-routing"></a>

| 原始需求 | 当前权威或验收路由 | 待验证范围或显式替代说明 |
| :--- | :--- | :--- |
| `GIFT-REQ-LEX-01` | [词法契约](../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) | 应用当前词法记号集，并通过词法分析器验证字节、归一化与控制字符处理；原 22 关键字与 Stream-Safe 限制保留为历史措辞。 |
| `GIFT-REQ-SYN-01` | [文法与语言表面](../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) | 对照机器文法核验当前产生式、冲突证据、块语法与解析器优先级。 |
| `GIFT-REQ-SYN-02` | [格式化器与测试工作流](../../guides/TESTING_AND_DIAGNOSTICS.md) | 使用有效、边界与可恢复输入核验注释保留与二次格式化精确幂等输出。 |
| `GIFT-REQ-SYN-03` | [模块与作用域](../../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [包管理](../../../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md) | 验证同树可见性与依赖环行为；任何内部算法或复杂度声明均须有当前实现及实测或证明支撑。 |
| `GIFT-REQ-SYN-04` | [ADR-074 决策理据](../../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) · [当前文法](../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) | 在决策历史中保留六项变更与七个反例；当前语法与负向用例遵循现行文法。 |
| `GIFT-REQ-TYP-01` | [类型与效应](../../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) | 跨真实导出边界与宿主边界验证类型推导与标注行为，含预期拒绝情形。 |
| `GIFT-REQ-TYP-02` | [类型与效应](../../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [IR](../../../spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md) | 通过实际降级与可观测结果核验完备性与守卫顺序。 |
| `GIFT-REQ-TYP-03` | [类型与效应](../../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [目标一致性](#1-active-engineering-gaps-v03---v10) | 验证布局复用、具体实例化以及对不支持的多态递归的拒绝。 |
| `GIFT-REQ-TYP-04` | [类型与效应](../../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [数值设计](../../../spec/appendices/B_EXTENSION_24_ALGORITHMS_AND_DECIDE.md) | 在受支持配置下分别测试量纲、舍入与资源或确定性控制。 |
| `GIFT-REQ-VER-01` | [验证契约](../../../spec/06_VERIFICATION_AND_WALL2_TCB.md) · [Rust-0 代码生成架构](../../architecture/README.md) | 区分 Wall 1 区间推导/优化与对最终产物的独立验收；参见 `GAP-V3-01`。 |
| `GIFT-REQ-VER-02` | [信任边界](TRUST_BOUNDARY.md) | 使用当前证书格式、闸门与依赖契约；早期协议、操作码与依赖选择仅描述前序设计。 |
| `GIFT-REQ-VER-03` | [诊断指南](../../guides/TESTING_AND_DIAGNOSTICS.md) · [遗留查找实现](../../../crates/gift-ir/src/diag.rs) | 验证发出的诊断码、脱敏与当前格式；在将查找别名视为等价前须对照其发射谓词进行核对（已知失配包括历史 Bidi 对应链式赋值、能力预算对应缺失编解码器以及栈溢出对应原子区使用）。 |
| `GIFT-REQ-MEM-01` | [后端与 ABI 契约](../../../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md) · [信任边界](TRUST_BOUNDARY.md) | 验证绑定至最终产物的编译器变换与证据；参见 `GAP-V3-01`。 |
| `GIFT-REQ-MEM-02` | [内存与并发](../../../spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md) | 在存储复用时核验别名、所有权转移与可观测行为。 |
| `GIFT-REQ-MEM-03` | [Rust-0 代码生成架构](../../architecture/README.md) | 要求指定目标、强制栈策略并在生成的调用上实测资源界限；参见 `H45-33`。 |
| `GIFT-REQ-BND-01` | [三区架构](../../adr/ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md) · [信任边界](TRUST_BOUNDARY.md) | 在真实边界上验证隔离性、机密性义务与恶意输入拒绝。 |
| `GIFT-REQ-BND-02` | [线协议与 ABI](../../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) · [生产恢复](../../guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md#4-production-recovery-and-shutdown-acceptance) | 使用真实读取方演练已提交前缀回放、四态结果处理与经认证的持久化；参见 `H45-18` 与 `H45-40`。 |
| `GIFT-REQ-BND-03` | [客户端设计](../../architecture/PURE_INTENT_VS_REPRESENTATION_SEPARATION.md) · [绑定](../../../contracts/README.md) | 将过期句柄与 Wasm 体积语义保留在已识别的客户端边界处，要求真实宿主与锁定目标测量；参见 `H45-09` 与 `H45-35`。 |
| `GIFT-REQ-INC-01` | [系统架构](ARCHITECTURE.md) · [编辑器](../../../editors/vscode-gift/README.md) | 验证当前接口、失效与过期结果处理；将性能绑定至精确源码身份与语料库。 |
| `GIFT-REQ-INC-02` | [线协议与 ABI](../../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) · [发布流程](../../governance/REPOSITORY_HYGIENE.md#release-procedure) | 验证匹配的源码映射与产物回读，以及当前格式下的独立可复现性；参见 `H45-27`。 |
| `GIFT-REQ-LSP-01` | [编辑器](../../../editors/vscode-gift/README.md) | 通过真实客户端验证不完整文件上的受支持操作、稳定诊断与有界资源；参见 `H45-20`。 |
| `GIFT-REQ-STD-01` | [标准库](../../../std/README.md) | 核验权威注册及其实际检查器、运行时与编辑器消费者；旧符号名用于定位前序条目。 |
| `GIFT-REQ-OPS-01` | [文档架构](../../governance/DOCS_ARCHITECTURE.md) · [架构视图](../../architecture/README.md) | 要求确定性当前投影并遵守现行归属模型；此前的 24 张 SVG 保留于 Git 历史中。 |
| `GIFT-REQ-OPS-02` | [Lean 证明证据](../../../proofs/README.md) | 使用当前注册表、内核构建与公理审计，配以精确的定理与假设。 |
| `GIFT-REQ-OPS-03` | [工程闸门](../../../scripts/README.md) · [发布流程](../../governance/REPOSITORY_HYGIENE.md#release-procedure) | 使用当前文档闸门，并单独建立独立构建等价性；参见 `H45-27`。 |
| `GIFT-REQ-CMP-01` | [组合归属](ARCHITECTURE.md) | 验证唯一且类型化的提供者解析，并拒绝未经批准的能力；前序绑定语法、默认提供者计数与生成清单路径保持版本化。 |
| `GIFT-REQ-CLS-01` | [目标与运维缺口](#1-active-engineering-gaps-v03---v10) | 要求可执行目标与 ABI 一致性、求解器消解证据与真实回放；参见 `GAP-V3-01`、`GAP-V3-02`、`CLOSED-06`（`GAP-V3-03`）与 `GAP-V3-04`。 |
| `GIFT-REQ-EPI-01` | [语言设计理据](../../concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md) · [证明](../../../proofs/README.md) | 保留硬性可行性约束与限定范围的定理前提；在锁定条件下检验经验性陈述。 |
| `GIFT-REQ-EB-01` | [语言设计理据](../../concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md) · [当前文法](../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) | 保持正交语言设计，并在推进历史 AI 学习假设前于指定语料库上度量编写成本。 |
| `GIFT-REQ-EB-02` | [三区架构](../../adr/ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md) · [自举缺口](#1-active-engineering-gaps-v03---v10) | 使用当前依赖与信任边界；历史百分比目标需具备各自的分母与验收标准；参见 `GAP-V3-02`。 |
| `GIFT-REQ-EB-03` | [当前路线图](ROADMAP.md) · [验收缺口](#1-active-engineering-gaps-v03---v10) | 保留跨阶段单调回归证据原则；早期日期、版本切线与固定目标组合保留为历史信息。 |
| `GIFT-REQ-CLO-01` | [Lean 证明证据](../../../proofs/README.md) · [信任边界](TRUST_BOUNDARY.md) | 验证所指明定理的量化范围与公理闭包，随后独立验证其与实际编译器阶段的任何声称对应关系。 |
