> **语言**: [English](../../../ROADMAP.md) | **简体中文**

# Gift 路线图

> **非规范性中文参考译本**：本文件对应规范性英文原件 [`ROADMAP.md`](../../../ROADMAP.md)。如存在表述差异，以规范性英文原件为准。

本路线图治理 [`PROJECT_STATUS.md`](PROJECT_STATUS.md)、[`docs/generated/SYSTEM_SNAPSHOT.md`](../../generated/SYSTEM_SNAPSHOT.md) 与 [`CHANGELOG.md`](../../../CHANGELOG.md) 所记录的实时基线之后的后续发布切线。每一道发布闸门均确定性地映射到 [`OPEN_GAPS.md`](OPEN_GAPS.md) 中的验收标准、规范性架构 RFC（`RFC-001` 至 `RFC-005`）、三级全信息分形 MECE（`S1`–`S6`）主蓝图（[`docs/architecture/MECE_HARD_PROOF_MASTER_BLUEPRINT.md`](../../architecture/MECE_HARD_PROOF_MASTER_BLUEPRINT.md)）以及 [`STABILITY.md`](../../../STABILITY.md) 中的兼容性冻结策略。

## 1. 永久性宪法不变量

从 `v0.2.x` 到 `v1.0.0`，每一项规划中的编译器阶段、验证闸门与标准库扩展都必须（MUST）满足四项不可妥协的上限约束（[`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../../spec/00_CONSTITUTION_AND_BOUNDARIES.md)、[`RFC-004`](../../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)、[`RFC-005`](../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)）：

1. **零新增全局关键字（`+0` 关键字）**：所有语言、验证与行业垂直能力都必须（MUST）降级到冻结的 21 词 LL(1) 文法（`17` 个全局、`2` 个上下文相关 `in`/`by`、`2` 个仅限循环 `break`/`continue`），保持零 `@` 属性、零 `;` 分隔符、零 `/* */` 块注释与零宏。
2. **零 Wall-2 可信计算基（TCB）膨胀（`+0` Crate、`0` 外部依赖、`#![no_std]`、`#![forbid(unsafe_code)]`、`0` 内联测试）**：不得向气隙隔离的 15-crate Wall-2 可信计算基（[`TRUST_BOUNDARY.md`](TRUST_BOUNDARY.md)）添加任何领域专用验证器逻辑。所有新增领域与标准库不变量必须（MUST）通过既有 Wall-2 原语（`gift-tcb-core`、`gift-verdict-mux` 及 12 个领域微内核）消解，并受 `scripts/check_tcb_sloc.py` 强制执行的硬性安全不变量与中性 SLOC 遥测约束。
3. **三级全信息分形 MECE 边界纪律（`RFC-005`）**：每份规范、IR 模式、线协议格式与运行时接缝都必须（MUST）同时满足包含边界 MECE（`S1`–`S6` 单一权威归属，由 `scripts/check_mece_blueprint.py` 验证）与内禀边界 MECE（全部 **7** 个消费者上的 **101/101** `OpCode` 完备覆盖，由 `scripts/check_semantic_mece.py` 验证）。
4. **证明层级诚实原则（`T0` / `L1` / `L2` / `L2.5` / `L3`）**：各版本发布必须（MUST）严格区分 `T0` 线协议常量一致性（**LIVE**）、`L1`/`L2` Lean 4 抽象元理论与线协议/IR 精化模型（**本地实时 `lake build && lake exe axiom-check`**，97 个文件 / 1,789 条公开定理 / 28,601 条受审声明——其中 `BackendBisimulation.lean` 为 `T1`/`L1`–`L2` 抽象参数化 LTS 模型，`Gfc3L3Refinement.lean` 为手写 `T2.5` 桥接规范，非完整 `L3` Aeneas 认证编译器）、`L2` 实时 `z3 + cvc5` 求解组合与 Wall-2 `GFC3-v1` 检查（**LIVE / PASS**），以及 `L2.5` Charon/Aeneas 机械提取（CI 当前仅运行静态就绪检查 `verify_l3_aeneas_bridge.py`，未启用 `--run-charon-aeneas`）与具体 `L3` 认证后端双模拟（在 `GAP-V3-01` 下**开放**），绝不混同层级。

## 2. 发布序列、RFC 对齐与闭合切线

| 发布版本 | 主题、RFC 范围与冻结标准 | 需闭合的 `OPEN_GAPS` | 治理与验证闸门 |
| :--- | :--- | :--- | :--- |
| **`v0.2.x`** *（维护与加固线 — 已交付）* | 维护 [`PROJECT_STATUS.md`](PROJECT_STATUS.md) 与 [`docs/generated/SYSTEM_SNAPSHOT.md`](../../generated/SYSTEM_SNAPSHOT.md) 追踪的已验证实时基线：纯意图表层语法（`.Variant`、`A \| B` 或模式、`{ ..base, ... }` 展开、`{ x, .. }` 剩余模式、匿名契约、可选 `#1..#N` 线标签、可选 `fn` 参数/返回类型、`fn f(x) = expr`、一元 `-`、多态 `print(...)`）、`L2` 实时 `z3 + cvc5` 求解组合与加固的 Wall-2 `GFC3-v1`、[`RFC-003`](../../rfcs/RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) 运行时/C-ABI/`SecretArena`/微内核加固（**`GAP-V3-03` 已闭合**）、**63/63** 纯意图 `std.*` 模块（58 个基线模块 + 5 个 Phase A 纯 Zone A 模块）、**10/10** `examples/product_showcase/` 应用 + **7/7** `examples/v1_showcase/` 应用、**10/10** 纯意图 `compiler/` 夹具模块（Stage-0 确定性与四目标执行一致性）、**30** 张 Mermaid 架构图（`G01`–`G30`）、解耦为 **6 个子模块**的 `crates/gift-codegen/src/rust0/`、实时 Wasm32 Playground（`playground/gift_wasm_client_bg.wasm`）、**LSP 3.17**（`documentSymbol`/`signatureHelp`/UTF-16 跨度）、CRLF **DAP**（`giftc debug --dap`）、三级全信息分形 MECE（`S1`–`S6` + `scripts/check_semantic_mece.py` 101/101 `OpCode` 完备性）以及 [`.github/workflows/lean4-and-mece-ci.yml`](../../../.github/workflows/lean4-and-mece-ci.yml)。 | 基线维护、**`GAP-V3-03` 已闭合**与 [`CLOSED-01`..`CLOSED-08`](OPEN_GAPS.md#2-recently-resolved-gaps) | [`STABILITY.md`](../../../STABILITY.md) · [`SECURITY.md`](../../../SECURITY.md) · `scripts/check_mece_blueprint.py` · `scripts/check_semantic_mece.py` · [`.github/workflows/lean4-and-mece-ci.yml`](../../../.github/workflows/lean4-and-mece-ci.yml) |
| **`v0.3.0`** *（全非标量代码生成、`L2.5`/`L3` 提取与托管 Lean 4 CI — 进行中）* | **已交付**：[`RFC-001`](../../rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md) **全非标量原生代码生成与单态化**（结构体、载荷枚举、切片、数组）、[`RFC-004`](../../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) Phase A 纯 Zone A 标准库扩展（**63/63** `std.*`）、永久 Rust `giftc` 非自举架构裁决（[`ADR-078`](docs/adr/ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md)，将 `compiler/*.gift` 重定位为基准套件）以及 `bootstrap_driver.gift` 的 Stage-0 确定性与四目标执行一致性。**仍待闭合**：[`RFC-002`](../../rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md) **托管 `lean4` CI 执行**（`.github/workflows/lean4-and-mece-ci.yml` 对全部 **1,789** 条公开定理运行 `lake build && lake exe axiom-check`），加上 `gift-tcb-core` 的实时 Charon/Aeneas **`L2.5`** 机械化 Rust 到 Lean 提取（`--run-charon-aeneas`）与具体 **`L3`** 认证后端双模拟；以及剩余 Wall-1 后端整合清理。 | **`GAP-V3-01`** · **`GAP-V3-02`** *（仅余后端清理；自举按 `ADR-078` 为非目标）* | [验证闸门](../../../scripts/README.md) · 托管 `lean4` CI · 实时 `--run-charon-aeneas` · `verify_bootstrap.py` 基准套件 · [`RFC-005`](../../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) MECE 检查 |
| **`v0.4.0`** *（生产运维、反向回放 DAP 与云/存储库三元组）* | 将 Day-2 SRE `gift-ops`（`ddc`、`pkg`、`publish`、`pitr`、`sbom`、`telemetry`、`chaos`、`calibrate`、`replay`）接入真实外部持久化存储、多仓库构建树与 OTLP/Prometheus 采集器；为已实现的 CRLF `giftc debug --dap` 服务器扩展 `GFTREC01` 反向回放调试；按 [`RFC-004`](../../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) 落地 Phase B Zone B/C 流处理、搜索、分析、CDC 与页对齐 `io_uring` 存储库并配备 `GFTREC01` DST 套件。 | **`GAP-V3-04`** | 持久化存储集成测试 · 反向回放 DAP 测试 · `GFTREC01` 确定性回放套件 |
| **`v1.0.0`** *（永久核心、线协议与 ABI 冻结）* | 完成 **macOS ARM64**、**Windows x86-64** 与 **Linux AArch64 / RISC-V 64** 硬件在环（HIL）运行器上的持续原生执行；启用托管 SLSA v1.0 DSSE 来源证明与 `cargo-deny`/`cargo-audit` CI 强制检查；永久冻结 Clean Spec v1.0、17 个线协议结构体与 `S1`–`S4` 接缝（[`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`](../../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md)）、12 个密码学哈希域以及 CLI/ABI 兼容性。 | **`GAP-V1-01`** · **`GAP-V1-02`** | [RFC 流程](../../../rfcs/README.md) · [`GOVERNANCE.md`](../../../GOVERNANCE.md) · [`STABILITY.md`](../../../STABILITY.md) |

## 3. 十大计算行业（`D01`–`D10`）标准库分阶段推进

当前已交付的 63 个 `std.*` 模块索引于 [`docs/reference/STDLIB_CATALOG.md`](../../reference/STDLIB_CATALOG.md) 与 [`std/MANIFEST.json`](../../../std/MANIFEST.json)。在此基线（含为 `v0.3.0` 交付的全部 5 个 Phase A 纯 Zone A 模块）之上，[`RFC-004`](../../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) 与[十行业架构图谱](../../domains/README.md)按三个顺次阶段排布零关键字、零 Wall-2 膨胀的标准库扩展：

### Phase A（`v0.3.0` — 已交付）— 纯 Zone A 代数与隐私库（`+0` 关键字，`+0` Wall-2 Crates）

作为纯 `#![no_std]` `.gift` 模块直接叠建于 `RFC-001` 泛型与 `RFC-002` 类型化契约降级之上（累计已交付 `63` 个 `std.*` 模块）：

- **`std.data.bitemporal`（`Bitemporal<T>`）**：半开 `[valid_from, valid_to) x [tx_from, tx_to)` 非重叠区间代数与仅追加审计重述，服务 [D01 金融](../../domains/D01_FINANCE_PAYMENTS_AND_CLEARING.md)、[D05 电商与 ERP](../../domains/D05_ECOMMERCE_SUPPLY_CHAIN_AND_ENTERPRISE.md) 与 [D08 医疗健康](../../domains/D08_HEALTHCARE_MEDTECH_AND_LIFE_SCIENCES.md)。
- **`std.data.hold`（`HoldLease<Q>`）与精确 `Dec128`**：线性（`q = 1`）库存/托管预留令牌与显式舍入十进制守恒，服务 [D01 金融](../../domains/D01_FINANCE_PAYMENTS_AND_CLEARING.md)、[D05 电商与 ERP](../../domains/D05_ECOMMERCE_SUPPLY_CHAIN_AND_ENTERPRISE.md) 与 [D09 电信与存储](../../domains/D09_TELECOM_NETWORKING_AND_STORAGE_ENGINES.md)。
- **`std.sys.privacy`（`Phi<T, Purpose>`）**：受监管的个人/临床隐私包装器，实现双重污点格的 `PrivacyPhi` 分支（与 `.text.gift_ct` `CryptoSecret` 严格解耦），服务 [D08 医疗健康](../../domains/D08_HEALTHCARE_MEDTECH_AND_LIFE_SCIENCES.md)、[D02 云 SaaS](../../domains/D02_CLOUD_BACKEND_SAAS_AND_DISTRIBUTED.md) 与 [D03 安全与 LangSec](../../domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md)。
- **`std.math.tensor`（`Tensor<T, Shape>` / `TensorView<T, R>`）**：静态定形、八角形（Octagon）越界检查的确定性张量视图（`profile-compute`、VLA-SIMD、SPIR-V 1.6），服务 [D06 科学计算与 AI](../../domains/D06_SCIENTIFIC_AI_TENSORS_AND_DATA_ENG.md)、[D04 嵌入式与实时](../../domains/D04_EMBEDDED_REALTIME_AND_SAFETY_CRITICAL.md) 与 [D07 游戏与 DSP](../../domains/D07_GAMES_SIMULATION_GRAPHICS_AND_DSP.md)。
- **`std.data.crdt`（`Crdt<S>`）**：纯并半格 CRDT（LWW、RGA、Merkle-CRDT）配确定性 HLC 偏序，实现无协调 CALM 收敛，服务 [D10 本地优先与 UI](../../domains/D10_LOCAL_FIRST_UI_MOBILE_MEDIA_AND_DEVTOOLS.md)、[D02 云 SaaS](../../domains/D02_CLOUD_BACKEND_SAAS_AND_DISTRIBUTED.md) 与 [D09 电信与存储](../../domains/D09_TELECOM_NETWORKING_AND_STORAGE_ENGINES.md)。

### Phase B（`v0.4.0`）— Zone B/C 云、流处理与存储三元组（`+0` 关键字，`+0` Wall-2 Crates）

遵循反重复造轮子（Anti-NIH）的 Zone C 提供者，绑定于 `S1 GFPORT1`、`Untrusted<T>` / `StaleView<T>` 气闸与 `port Sim` DST 套件之后：

- **`std.dist.search`、`std.dist.analytics` 与 `std.dist.cdc`**：混合 BM25/向量检索（`Untrusted<SearchHit>`）、增量 DBSP/Arrow/Parquet 流式聚合，以及带单调 LSN 围栏与 GDPR 密码粉碎墓碑的双通道 CDC，服务 [D02 云 SaaS](../../domains/D02_CLOUD_BACKEND_SAAS_AND_DISTRIBUTED.md)、[D01 金融](../../domains/D01_FINANCE_PAYMENTS_AND_CLEARING.md)、[D05 电商与 ERP](../../domains/D05_ECOMMERCE_SUPPLY_CHAIN_AND_ENTERPRISE.md) 与 [D06 科学计算与 AI](../../domains/D06_SCIENTIFIC_AI_TENSORS_AND_DATA_ENG.md)。
- **`PageLease<4096>`（`BufLease<S, 4096>`）与掉电崩溃预言机**：页对齐 `O_DIRECT`/`io_uring` 线性 DMA 租约，配 `OrphanDmaTable` 取消排空与对抗性撕裂写 `port Sim` 恢复测试，服务 [D09 电信与存储](../../domains/D09_TELECOM_NETWORKING_AND_STORAGE_ENGINES.md)、[D07 游戏与 DSP](../../domains/D07_GAMES_SIMULATION_GRAPHICS_AND_DSP.md) 与 [D10 本地优先与 UI](../../domains/D10_LOCAL_FIRST_UI_MOBILE_MEDIA_AND_DEVTOOLS.md)。

### Phase C（`v1.0.0`）— 硬件在环认证与永久冻结

完成 macOS ARM64、Windows x86-64 与 Linux AArch64/RISC-V 64 上的原生多架构执行（`GAP-V1-01`），补齐 [D03 安全](../../domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md)、[D04 嵌入式](../../domains/D04_EMBEDDED_REALTIME_AND_SAFETY_CRITICAL.md) 与 [D08 医疗健康](../../domains/D08_HEALTHCARE_MEDTECH_AND_LIFE_SCIENCES.md) 的安全关键/受监管打包证据，并锁定永久性的 `v1.0.0` 核心、线协议与 ABI 契约（`GAP-V1-02`）。
