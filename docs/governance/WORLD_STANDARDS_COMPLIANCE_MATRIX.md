---
doc_id: GIFT-GOV-STANDARDS-MATRIX-010
id: GIFT-GOV-STANDARDS-MATRIX-010
title: Gift 0.1.0 国际工程、语言、安全、形式化方法与 AI 协议标准合规总纲矩阵（8 大域 · 43 项标准）
status: active
version: 0.1.0
canonical_owner: docs/governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md
---

# Gift `0.1.0` 国际工程、语言、安全、形式化方法与 AI 协议标准合规总纲矩阵

- **文档标识**：`GIFT-GOV-STANDARDS-MATRIX-010`
- **评估基线**：Gift `0.1.0`（对齐定稿 **10-Pillar World-Optimal Standard**，以根目录 [`Cargo.toml`](../../Cargo.toml) 与只读指标快照 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md) 为单一真源：**11/11** 零 Panic Cargo Workspace Crate、**68 个** Lean 4.36.0 叶模块 / **1,434 条**实质性机械化定理（移除 `-35.6%` 冗余膨胀，`0 sorry` / `0 admit` / `0 axiom`）、**26/26** GitHub Actions 工作流引用 40 位提交 SHA 固定、**28/28** `scripts/check_ssot.py` 可证伪静态门禁（含 `Check 27` 代码布局/落位/无时效命名 + `Check 28` `WS-43` 零垃圾测试与全链路一致性门禁）、`WS-39` 历史代号棘轮锁定 **`0/0`**、`100%` 特性门控 `fuzzers`/`diagrams`/`experimental-passes`）
- **规范性约定**：本文中大写关键词 **MUST**、**MUST NOT**、**SHOULD**、**MAY** 按 RFC 2119 与 RFC 8174 解释。

## 1. 评估范围、8 大正交域划分与三态诚实边界声明

本矩阵将 Gift `0.1.0` 仓库内可核验的规范、源码、测试、CI/发布工作流与形式化证明，按 **8 大正交域** 逐项对照 **43 项国际黄金标准（`WS-01..WS-43`）** 进行客观基准评估，并与 [`docs/spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md`](../spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md)（`SPEC-RULEBOOK-01`）建立双向可追溯映射。

为严守 [`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](../spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md) 的诚实工程边界，本矩阵严格采用三态分级，禁止越级宣称：

- **`已落地`**：对应标准的核心条款、机读真源、代码强控或静态门禁已在当前 `0.1.0` 仓库完整落地并可通过相对路径直接核验。
- **`部分落地`**：核心数据模型、线协议、策略检查器、子集实现或工作流定义已落地，但全协议覆盖、托管 CI 首次实机发布、外部密码原语或独立第三方认证尚未闭环。
- **`0.2.0+ 规划`**：属于 `0.2.0` 及后续版本的明确工程目标与合规演进项，在 `0.1.0` 中仅留接口/契约定位，不作达标宣称。

### 1.1 八大正交域分布总览（`WS-01..WS-43`）

| 域编号 | 正交标准域 | 标准编号区间 | 项数 | `已落地` | `部分落地` | `0.2.0+ 规划` |
| :---: | :--- | :---: | :---: | :---: | :---: | :---: |
| **域 1** | 语言文法、数值、时间与线协议标准 | `WS-01`–`WS-07` | 7 | 3 | 4 | 0 |
| **域 2** | 架构、质量模型与规范文档工程标准 | `WS-08`–`WS-12` | 5 | 3 | 2 | 0 |
| **域 3** | 形式化方法、认证编译与高安全保证标准 | `WS-13`–`WS-17` | 5 | 0 | 4 | 1 |
| **域 4** | 应用安全、密码学与漏洞交换标准 | `WS-18`–`WS-23` | 6 | 1 | 4 | 1 |
| **域 5** | 软件供应链、开源治理与合规标准 | `WS-24`–`WS-29` | 6 | 1 | 5 | 0 |
| **域 6** | 软件工程生命周期、测试、交付与可观测性标准 | `WS-30`–`WS-34` | 5 | 0 | 4 | 1 |
| **域 7** | 开发者工具链与 AI 原生智能体协议标准 | `WS-35`–`WS-38` | 4 | 1 | 3 | 0 |
| **域 8** | 工程卫生、测试分层、MSRV、资源预算与反表演门禁标准 | `WS-39`–`WS-43` | 5 | 2 | 3 | 0 |
| **合计** | **8 大正交域** | **`WS-01`–`WS-43`** | **43** | **11** | **29** | **3** |

## 2. 域 1：语言文法、数值、时间与线协议标准（`WS-01..WS-07`）

| 编号 | 国际标准 | 核心规范映射与仓库证据 | `0.1.0` 状态 | 仓库对应文件锚点 | `0.2.0+` 剩余演进 |
| :---: | :--- | :--- | :---: | :--- | :--- |
| **`WS-01`** | **ISO/IEC 14977 (EBNF)** | 正式机读 EBNF 文法固化 150 条产生式、73 个唯一终结符与 22 词零重载词表（`16+4+2`），机械验证 0 FIRST/FIRST 与 0 FIRST/FOLLOW 冲突。 | `已落地` | [`grammar.ebnf`](../spec/ref/grammar.ebnf)、[`tokens.json`](../spec/ref/tokens.json)、[`check_ll1_grammar.py`](../../scripts/check_ll1_grammar.py) | 持续随语言 Edition（`E2026 -> E2029`）保持 EBNF 与解析器机械等价校验。 |
| **`WS-02`** | **Unicode 16 / Bidi**（UAX #15 / UAX #31 & CVE-2021-42574） | 词法物理层强制 UTF-8 NFC（UAX #15）、Stream-Safe（$K \le 30$）、纯 ASCII 标识符子集（UAX #31 确定性边界）与全部 12 个 CVE-2021-42574 Bidi 控制符零宽容拒止。 | `已落地` | [`M1_LEXER_PHYSICAL.md`](../spec/M1_LEXER_PHYSICAL.md)、[`evolution_doctest_unicode.rs`](../../crates/gift-v1-frontend/src/frontend/evolution_doctest_unicode.rs)、[`reject_bidi_trojan.gift`](../../tests/ui/fail/reject_bidi_trojan.gift) | 引入官方 Unicode 16 `NormalizationTest.txt` 全量向量与可选 UTS #39 混淆字符注释审计。 |
| **`WS-03`** | **IEEE 754-2019** | Zone A/B 禁绝原始二进制浮点字面量，统一使用十进制 `Decimal<S>` 与显式 `round(...)`；Zone C 经 `TotalF64` 提供 IEEE 754-2019 `totalOrder` 全序浮点语义并由 Lean 4 定理机械刻画。 | `部分落地` | [`gift-numerics/src/lib.rs`](../../crates/gift-numerics/src/lib.rs)、[`std/decimal.gift`](../../std/decimal.gift)、[`Gift08_TotalF64OrderAndDecimalDim.lean`](../../proofs/lean4/Gift/Semantics/Gift08_TotalF64OrderAndDecimalDim.lean) | 补齐 IEEE 754-2019 十进制浮点边界测试向量与硬件 FPU 舍入模式跨平台对拍。 |
| **`WS-04`** | **ISO 80000 / ISO 4217** | `unit` 原语内置 $\mathbb{Z}^7$ SI 量纲代数（覆盖 ISO 80000 基本物理量）与显式货币单位类型安全（ISO 4217 隔离禁止跨币种隐式相加），时长后缀以 `min` 规避与米制 `m` 冲突。 | `部分落地` | [`std/units.gift`](../../std/units.gift)、[`gift-numerics/src/lib.rs`](../../crates/gift-numerics/src/lib.rs)、[`Gift08_TotalF64OrderAndDecimalDim.lean`](../../proofs/lean4/Gift/Semantics/Gift08_TotalF64OrderAndDecimalDim.lean) | 补全完整 ISO 4217 活跃币种注册表与 ISO 80000 导出单位标准库目录。 |
| **`WS-05`** | **IANA `tzdb` / RFC 9557 / RFC 3339** | 实现 `ExplicitTzdbTime` 与 `TzdbError`，强制显式 IANA 时区标识、`tzdb` 版本标签（`YYYY[a-z]`）及纯整数 RFC 3339 规范输出，零隐式宿主墙钟读取；根目录锁定 `jiff` 作为 Zone C 外部依赖。 | `部分落地` | [`evolution_doctest_unicode.rs`](../../crates/gift-v1-frontend/src/frontend/evolution_doctest_unicode.rs)、[`std/time.gift`](../../std/time.gift)、[`Cargo.toml`](../../Cargo.toml) | 扩展至完整 RFC 9557 后缀（`[Asia/Singapore][u-ca=iso8601]`）及 `port Clock` 运行时 `jiff` 接线与夏令时歧义回放测试。 |
| **`WS-06`** | **RFC 8949 §4.2 (CDE CBOR)** | `GFCBOR1\0` 实现 RFC 8949 Section 4.2 规范确定性编码（CDE CBOR），附 48B 帧头、有界嵌套与长度 DoS 上限、禁止重复键与非规范变长编码，并配备 `wire_codec` 模糊测试目标。 | `已落地` | [`gift-codec/src/lib.rs`](../../crates/gift-codec/src/lib.rs)、[`wire_formats.schema.json`](../spec/ref/wire_formats.schema.json)、[`wire_codec.rs`](../../fuzz/fuzz_targets/wire_codec.rs) | 在 CI 中引入跨语言 RFC 8949 附录 A 官方测试向量互操作回归。 |
| **`WS-07`** | **Wasm Core 2.0 / WIT** | `gift-client-wasm` 定义 `< 16 KiB` 体积配额、无界宿主隔离 ABI 与 `StaleView<E>` 模型，并在 `contracts/component.wit` 固化 Wasm Component Model WIT 接口契约。 | `部分落地` | [`wasm_abi.rs`](../../crates/gift-client-wasm/src/wasm_abi.rs)、[`component.wit`](../../contracts/component.wit)、[`wasm_policy.json`](../generated/contracts/wasm_policy.json) | 完成 `wasm32-wasip2` 实机 Component 构建、宿主 Wasmtime 端到端集成测试与体积回归门禁。 |

## 3. 域 2：架构、质量模型与规范文档工程标准（`WS-08..WS-12`）

| 编号 | 国际标准 | 核心规范映射与仓库证据 | `0.1.0` 状态 | 仓库对应文件锚点 | `0.2.0+` 剩余演进 |
| :---: | :--- | :--- | :---: | :--- | :--- |
| **`WS-08`** | **ISO/IEC/IEEE 42010:2022** | 确立四层权威文档链、利益相关方关注点、架构视点与 24 类只读工程视图投影规约，物理隔离手写规范与 `docs/generated/` 只读投影层。 | `已落地` | [`ARCHITECTURE_STANDARD.md`](../architecture/ARCHITECTURE_STANDARD.md)、[`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md)、[`WORLD_STANDARD_DOCS_ARCHITECTURE.md`](../spec/WORLD_STANDARD_DOCS_ARCHITECTURE.md) | 补全跨视点一致性规则（correspondence rules）自动核验及机读元模型导出包。 |
| **`WS-09`** | **ISO/IEC 25010:2023** | 将软件产品质量九大特性（功能完备性、性能效率、兼容性、交互能力、可靠性、安全性、可维护性、灵活性、安全保障 Safety）映射至 3-Zone 架构、`11/11` 零 Panic Crate、Wall 2 16 KiB 栈红线、性能对拍与 45 条强制规则。 | `部分落地` | [`MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md`](../spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md)、[`perf_parity.md`](../generated/contracts/perf_parity.md)、[`REQUIREMENTS_TRACEABILITY_MATRIX.md`](./REQUIREMENTS_TRACEABILITY_MATRIX.md) | 建立按 ISO/IEC 25010:2023 九大子特性量化的版本发布质量评分卡与回归阈值门禁。 |
| **`WS-10`** | **RFC 2119 & RFC 8174** | 核心治理、架构与规范文档显式声明大写关键词 **MUST** / **MUST NOT** / **SHOULD** / **MAY** 按 RFC 2119 & RFC 8174 解释，并建立 `GIFT-REQ-*` 追溯台账。 | `已落地` | [`docs/GOVERNANCE.md`](../GOVERNANCE.md)、[`ARCHITECTURE_STANDARD.md`](../architecture/ARCHITECTURE_STANDARD.md)、[`REQUIREMENTS_TRACEABILITY_MATRIX.md`](./REQUIREMENTS_TRACEABILITY_MATRIX.md) | 为早期未显式引用 RFC 8174 的文档补齐大小写限定声明，并增加规范条款 linter。 |
| **`WS-11`** | **Diátaxis** | 全仓文档严格按 Diátaxis 四象限（Tutorial/Quickstart 归 `docs/guides/`、How-to/Runbook 归 `docs/guides/`、Reference 归 `docs/reference/` 与 `docs/spec/`、Explanation 归 `docs/architecture/` 与 `docs/adr/`）组织，由 `check_ssot.py` Check 12 机械巡检。 | `已落地` | [`docs/README.md`](../README.md)、[`docs/GOVERNANCE.md`](../GOVERNANCE.md)、[`check_ssot.py`](../../scripts/check_ssot.py) | 持续为新增用户指南补齐交互式 Playground 示例与双语导航一致性检查。 |
| **`WS-12`** | **JSON Schema Draft 2020-12** | `docs/spec/ref/` 下已提供机读 `wire_formats.schema.json`、`ast.schema.json`、`diagnostics.json` 与 `tokens.json`，但尚未全部声明标准 `$schema: "https://json-schema.org/draft/2020-12/schema"` 元模式及独立 Schema 校验作业。 | `部分落地` | [`wire_formats.schema.json`](../spec/ref/wire_formats.schema.json)、[`ast.schema.json`](../spec/ref/ast.schema.json)、[`diagnostics.json`](../spec/ref/diagnostics.json) | 补齐 Draft 2020-12 元模式声明，并在 `preflight.py` 与 CI 中接入自动 Schema 校验。 |

## 4. 域 3：形式化方法、认证编译与高安全保证标准（`WS-13..WS-17`）

| 编号 | 国际标准 | 核心规范映射与仓库证据 | `0.1.0` 状态 | 仓库对应文件锚点 | `0.2.0+` 剩余演进 |
| :---: | :--- | :--- | :---: | :--- | :--- |
| **`WS-13`** | **CompCert / CakeML**（认证编译与语义保持） | **68 个** Lean 4.36.0 叶模块（`Gift01`–`Gift67` + `SharedKernelIr.lean`）、**1,434 条**实质性机械化定理（移除 `-35.6%` 冗余膨胀，`0 sorry` / `0 axiom`）完成语言元理论、16 格帕累托与 Wall 2 三原语核机械化证明，并诚实界定“抽象元理论模型”与 CompCert/CakeML 式端到端机器码精化提取的边界。 | `部分落地` | [`THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md)、[`AxiomCheck.lean`](../../proofs/lean4/Audit/AxiomCheck.lean)、[`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](../spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md) | 推进核心 IR 降级遍的编译期翻译验证（translation validation）与 3-Way DDC 实机常态化对拍。 |
| **`WS-14`** | **seL4 精化与假设台账** | 借鉴 seL4 显式 TCB 与假设台账范式，物理隔离 2 依赖极简 Wall 2 核验器（`{syn, sha2}` 纯 SHA-256），以 `HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`（`HB-01`–`HB-08`）与 `AxiomCheck.lean` 三公理白名单显式登记全部可信假设。 | `部分落地` | [`gift-verifier/Cargo.toml`](../../crates/gift-verifier/Cargo.toml)、[`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](../spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md)、[`Gift54_Wall2Rust0AndEvidenceLattice.lean`](../../proofs/lean4/Gift/Wall2/Gift54_Wall2Rust0AndEvidenceLattice.lean) | 建立面向 `gift-verifier` 与硬件/LLVM 后端的机读 TCB 假设清单与精化映射核查表。 |
| **`WS-15`** | **RustBelt**（所有权、分离逻辑与安全抽象） | 全内核及 Zone A/B 生成 Rust-0 强制 `#![forbid(unsafe_code)]` 且全工作区 **11/11** Crate 零 Panic 静态门禁，结合 MVS-2A 所有权、Perceus 原地复用与 Lean 4 分离逻辑帧规则（`Gift39`）/ 逻辑关系（`Gift38`）及 Zone C `port` 防火墙（`Gift20`）隔离外部不安全边界。 | `部分落地` | [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](../spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)、[`rust0_ast_verifier.rs`](../../crates/gift-verifier/src/rust0_ast_verifier.rs)、[`Gift39_SeparationLogicFrameRule.lean`](../../proofs/lean4/Gift/Core/Gift39_SeparationLogicFrameRule.lean) | 对 Zone C `port` FFI 适配层建立系统化安全不变量审计清单与 Miri 回归验证。 |
| **`WS-16`** | **SMT-LIB 2.6/2.7 & Alethe** | 实现 Alethe 证明项到 `GFC1 v2` 三原语证书的桥接解析器（`alethe_to_gfc1.rs`）、外部 SMT 进程池（`smt_worker_pool.rs`）及专用 `alethe_sexpr` 模糊测试目标，严格拒绝 `TrustHole`。 | `部分落地` | [`alethe_to_gfc1.rs`](../../crates/gift-verifier/src/alethe_to_gfc1.rs)、[`smt_worker_pool.rs`](../../crates/gift-verifier/src/smt_worker_pool/mod.rs)、[`alethe_sexpr.rs`](../../fuzz/fuzz_targets/alethe_sexpr.rs) | 接入 `cvc5`/`Z3` 托管 CI 实机 SMT-LIB 2.6/2.7 证明生产与 Carcara/Alethe 独立交叉复验。 |
| **`WS-17`** | **DO-178C / DO-333 & ISO/IEC 15408**（高安全保证与通用准则） | 当前仅具备基础双向需求追溯（`GIFT-REQ-*`）、形式化补充证据（对应 DO-333 理念）与最小 TCB 隔离架构；尚未开展 DO-178C MC/DC 覆盖率取证、工具鉴定包（DO-330）或 ISO/IEC 15408 Common Criteria EAL 保护轮廓认证。 | `0.2.0+ 规划` | [`REQUIREMENTS_TRACEABILITY_MATRIX.md`](./REQUIREMENTS_TRACEABILITY_MATRIX.md)、[`Gift02_Wall2Gfc1Kernel.lean`](../../proofs/lean4/Gift/Wall2/Gift02_Wall2Gfc1Kernel.lean)、[`ROADMAP.md`](../../ROADMAP.md) | 面向航空/工业安全关键场景按需编制工具鉴定证据包（TQP/TQL-5）与安全目标（ST）文档。 |

## 5. 域 4：应用安全、密码学与漏洞交换标准（`WS-18..WS-23`）

| 编号 | 国际标准 | 核心规范映射与仓库证据 | `0.1.0` 状态 | 仓库对应文件锚点 | `0.2.0+` 剩余演进 |
| :---: | :--- | :--- | :---: | :--- | :--- |
| **`WS-18`** | **NIST SSDF (SP 800-218 & 218A)** | 覆盖 PO（治理与代码归属）、PS（保护源码与 SHA 固定工作流）、PW（安全设计、`11/11` 零 Panic Crate、Wall 2 静态复验、CodeQL、7 个 Fuzz 目标）与 RV（`SECURITY.md` 与 `rustsec/audit-check`）；SP 800-218A AI 安全开发控制通过 6 个仓内 Skill 与负边界约束落地原型。 | `部分落地` | [`SECURITY.md`](../../.github/SECURITY.md)、[`rust-lean-ci.yml`](../../.github/workflows/rust-lean-ci.yml)、[`codeql-analysis.yml`](../../.github/workflows/codeql-analysis.yml) | 编制完整的 NIST SP 800-218 / 218A 控制项逐条自评映射表并纳入发布前审计清单。 |
| **`WS-19`** | **MITRE CWE Top 25 映射** | 通过 `#![forbid(unsafe_code)]`（消除 CWE-119/787/416/125）、**11/11** 零 Panic Crate 门禁、禁裸索引（CWE-125）、`O_NOFOLLOW`/CWE-22 路径穿越硬拒止、参数化 `RelPlan`（CWE-89）、IFC 污点格（CWE-79/20/200）与输入字节/嵌套深度上限（CWE-400）系统性阻断高危缺陷类。 | `部分落地` | [`MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md`](../spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md)、[`ifc_ct_guard.rs`](../../crates/gift-security/src/ifc_ct_guard.rs)、[`rust0_ast_verifier.rs`](../../crates/gift-verifier/src/rust0_ast_verifier.rs) | 在 `diagnostics.json` 中为每条安全诊断码补充标准 `cwe` 编号字段以支持 SARIF 自动聚合。 |
| **`WS-20`** | **OWASP ASVS / Top 10 / SAMM** | 在语言与标准库层提供 `Secret<T>`/`Untrusted<T>` 信息流控制、ReBAC 鉴权模型（`Gift27`）、参数化查询与常量时间防护；尚未完成面向 Web/API 运行时的完整 OWASP ASVS L2/L3 核验清单与 SAMM 成熟度评估。 | `0.2.0+ 规划` | [`std/security.gift`](../../std/security.gift)、[`std/auth.gift`](../../std/auth.gift)、[`Gift27_ZanzibarRebacAndZedToken.lean`](../../proofs/lean4/Gift/Security/Gift27_ZanzibarRebacAndZedToken.lean) | 在 `0.2.0+` Zone C Web/RPC 适配器落地后建立 OWASP ASVS L2 自动化安全回归套与 SAMM 基准。 |
| **`WS-21`** | **NIST FIPS 203 & FIPS 204**（ML-KEM-768 / ML-DSA-65） | 固化 `GFTAGL01` 密码敏捷版本化信封与不可变 `AlgId`（`MlKem768X25519 = 0x0101`、`MlDsa65Ed25519 = 0x0201`）及防静默降级策略注册表；`0.1.0` 尚未接入真实后量子密码运算原语。 | `部分落地` | [`PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md`](../spec/PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md)、[`supply_chain_pqc.rs`](../../crates/gift-v1-frontend/src/analysis/security/supply_chain_pqc.rs)、[`std/security.gift`](../../std/security.gift) | 在 Zone C 集成经独立审计的 FIPS 203/204 密码库并通过 NIST ACVP KAT 已知答案测试。 |
| **`WS-22`** | **FIPS 180-4 (SHA-256) / BLAKE3 域分离** | 全仓冻结 **22 域密码分离注册表**（11 项 Wall 2 TCB `SHA-256` 域 + 11 项 Non-TCB `BLAKE3` 域），Merkle 树叶/内部节点严格采用 `0x00`/`0x01` 前缀域分离并由 Lean 4 定理证明抗二次原像与域碰撞。 | `已落地` | [`wire_codecs.rs`](../../crates/gift-kernel-checker/src/wire_codecs/mod.rs)、[`merkle_slsa.rs`](../../crates/gift-security/src/merkle_slsa.rs)、[`Gift44_MerkleTreeBlake3AndSlsaBinding.lean`](../../proofs/lean4/Gift/Security/Gift44_MerkleTreeBlake3AndSlsaBinding.lean) | 补充 NIST CAVP SHA-256 与官方 BLAKE3 测试向量至跨平台 CI 回归套件。 |
| **`WS-23`** | **SARIF 2.1.0 & CSAF / OpenVEX** | `giftc check --deep --sarif` 已输出结构化 SARIF 2.1.0 诊断报告并由集成测试覆盖；CSAF 2.0 安全通告与 OpenVEX 漏洞可利用性交换声明尚待发布流水线接入。 | `部分落地` | [`core_cmds.rs`](../../crates/gift-cli/src/cmd/core_cmds.rs)、[`codeql-analysis.yml`](../../.github/workflows/codeql-analysis.yml)、[`diagnostics.json`](../spec/ref/diagnostics.json) | 接入官方 OASIS SARIF 2.1.0 Schema 校验、GitHub Code Scanning 上传及发布期 OpenVEX/CSAF 文档生成。 |

## 6. 域 5：软件供应链、开源治理与合规标准（`WS-24..WS-29`）

| 编号 | 国际标准 | 核心规范映射与仓库证据 | `0.1.0` 状态 | 仓库对应文件锚点 | `0.2.0+` 剩余演进 |
| :---: | :--- | :--- | :---: | :--- | :--- |
| **`WS-24`** | **SLSA v1.0 & DSSE** | 实现 `SlsaProvenanceV1`、`DsseEnvelope`（`DSSEv1` PAE）与 Merkle 绑定证明；发布工作流已集成 `actions/attest-build-provenance`（SHA 固定）、Sigstore Cosign 无密钥签名与 `SHA256SUMS`，待首次托管实机发布验证。 | `部分落地` | [`supply_chain_pqc.rs`](../../crates/gift-v1-frontend/src/analysis/security/supply_chain_pqc.rs)、[`release.yml`](../../.github/workflows/release.yml)、[`PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md`](../spec/PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md) | 完成首次公开托管发布 SLSA L3 实机签发、Rekor 透明日志核验指引与双构建器比特级可复现校验（SLSA L4）。 |
| **`WS-25`** | **OpenSSF Scorecard 18 & Best Practices Badge** | 全部 3 个 GitHub Actions 工作流共计 **26/26** 处 `uses:` 引用均已固定为 40 位提交 SHA；配备 `CODEOWNERS`、`dependabot.yml`、`SECURITY.md`、`deny.toml`、CodeQL、`rustsec/audit-check` 与 7 个 `fuzz/` 目标。 | `部分落地` | [`codeql-analysis.yml`](../../.github/workflows/codeql-analysis.yml)、[`rust-lean-ci.yml`](../../.github/workflows/rust-lean-ci.yml)、[`release.yml`](../../.github/workflows/release.yml)、[`deny.toml`](../../deny.toml)、[`fuzz/Cargo.toml`](../../fuzz/Cargo.toml) | 在公开托管仓库启用分支保护规则、接入 `ossf/scorecard-action` 定期评分并申请 OpenSSF Best Practices Passing Badge。 |
| **`WS-26`** | **CycloneDX 1.5 / 1.6** | 编译器与工业投影模块内置 CycloneDX 1.5 JSON SBOM 生成器并在只读视图存档样例，发布工作流集成 `anchore/sbom-action`（SHA 固定）自动生成 `.cdx.json`。 | `部分落地` | [`cyclonedx_slsa_sbom.cdx.json`](../generated/views/04_industrial_mbse_and_ops/cyclonedx_slsa_sbom.cdx.json)、[`release.yml`](../../.github/workflows/release.yml)、[`supply_chain_pqc.rs`](../../crates/gift-v1-frontend/src/analysis/security/supply_chain_pqc.rs) | 升级至 CycloneDX 1.6、接入官方 Schema 校验并补齐传递依赖 PURL、哈希、许可与 VEX 关联字段。 |
| **`WS-27`** | **SPDX 2.3 / 3.0 & REUSE 3.2** | `REUSE.toml` 确立双许可策略：代码与机读真源（`docs/spec/ref/**`、`editors/vscode-gift/package.json` 及全部 11 Crate）为 `MPL-2.0`，文档与 `CITATION.cff`/`NOTICE` 为 `CC-BY-4.0`；CI 已集成 `fsfe/reuse-action`（SHA 固定），`deny.toml` 执行 SPDX 依赖白名单。 | `部分落地` | [`REUSE.toml`](../../REUSE.toml)、[`LICENSES/MPL-2.0.txt`](../../LICENSES/MPL-2.0.txt)、[`LICENSES/CC-BY-4.0.txt`](../../LICENSES/CC-BY-4.0.txt)、[`editors/vscode-gift/package.json`](../../editors/vscode-gift/package.json) | 在托管 CI 实机验证 `fsfe/reuse-action` 全绿，并在发布流水线同步产出 SPDX 2.3/3.0 清单。 |
| **`WS-28`** | **SemVer 2.0.0 & Keep a Changelog 1.1.0** | 根 `Cargo.toml`（11 Crate 继承）与 VS Code 扩展统一锁定诚实的 pre-1.0 基线 `0.1.0`；`CHANGELOG.md` 遵循 Keep a Changelog 1.1.0 结构并采用 ISO 8601 发布日期。 | `已落地` | [`Cargo.toml`](../../Cargo.toml)、[`CHANGELOG.md`](../../CHANGELOG.md)、[`STABILITY.md`](../../STABILITY.md) | 发布首版标签后补齐底部 Git 标签比较链接，并接入 `cargo-semver-checks` 自动化 API 兼容性检查。 |
| **`WS-29`** | **CFF 1.2.0 & Contributor Covenant 2.1 & RFC 9116 (`security.txt`)** | 根目录 `CITATION.cff` 已按 CFF 1.2.0 规范完备定义；配备英文 `CODE_OF_CONDUCT.md`（精简行为准则）、`SECURITY.md` 与 `GOVERNANCE.md`，尚未部署公网托管域名下的 `.well-known/security.txt`（RFC 9116）。 | `部分落地` | [`CITATION.cff`](../../CITATION.cff)、[`CODE_OF_CONDUCT.md`](../../.github/CODE_OF_CONDUCT.md)、[`SECURITY.md`](../../.github/SECURITY.md)、[`GOVERNANCE.md`](../../GOVERNANCE.md) | 评估对齐完整 Contributor Covenant 2.1 文本，并在官网上线时发布带 PGP 签名的 `/.well-known/security.txt`。 |

## 7. 域 6：软件工程生命周期、测试、交付与可观测性标准（`WS-30..WS-34`）

| 编号 | 国际标准 | 核心规范映射与仓库证据 | `0.1.0` 状态 | 仓库对应文件锚点 | `0.2.0+` 剩余演进 |
| :---: | :--- | :--- | :---: | :--- | :--- |
| **`WS-30`** | **DORA 四大指标**（部署频率 / 变更前置时间 / 变更失败率 / 恢复时间） | `CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md` 定义 Stage 4 `feedback-ingest` 事故回流与持续改进闭环，但 `0.1.0` 为开源首版前基线，尚未运行生产部署流水线遥测以采集真实 DORA 四大指标。 | `0.2.0+ 规划` | [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](../spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md)、[`ROADMAP.md`](../../ROADMAP.md) | 在 `0.2.0+` 托管发布与生产服务运行期接入自动 DORA 指标采集与发布健康看板。 |
| **`WS-31`** | **ISO/IEC/IEEE 29148**（需求工程） | `REQUIREMENTS_TRACEABILITY_MATRIX.md` 显式遵循 ISO/IEC/IEEE 29148:2018 建立 `GIFT-REQ-*` 正反向需求追溯，覆盖规范、ADR、Lean 4 定理、Rust 模块与集成验证门禁。 | `部分落地` | [`REQUIREMENTS_TRACEABILITY_MATRIX.md`](./REQUIREMENTS_TRACEABILITY_MATRIX.md)、[`00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md)、[`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](../spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md) | 引入 `giftc spec-trace` CI 阻断校验，确保新增需求、代码 `@spec(...)` 与测试覆盖率零漂移。 |
| **`WS-32`** | **ISO/IEC/IEEE 12207 & 29119**（软件生命周期与软件测试） | 四阶段闭环工程规范覆盖需求、实现、验证与反馈生命周期；测试体系由 `check_ssot.py` Check 28 强制执行 `WS-43` 零垃圾测试与全链路一致性门禁，禁止盲 `.is_err()` 与纯 `.contains()` 断言，`fuzzers`/`diagrams`/`experimental-passes` 实现 **`100%` 特性门控**，包含 18 份 `//~ ERROR` 负例、对抗单测、7 个 Fuzz 目标与单一预检入口 `preflight.py`。 | `部分落地` | [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](../spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md)、[`preflight.py`](../../scripts/preflight.py)、[`LOCAL_VERIFICATION_CHECKLIST.md`](./LOCAL_VERIFICATION_CHECKLIST.md) | 补齐结构化测试计划/测试完成报告模板与托管 CI 覆盖率/变异测试（`>= 85%` 击杀率）常态化门禁。 |
| **`WS-33`** | **W3C TraceContext & OpenTelemetry (OTLP)** | 实现零堆分配 24B `W3cTraceContext`（`traceparent` v00 严格解析与格式化）、36B `GFCP`/`GSP2` 挂起续体追踪头与静态高基数指标拦截；尚未完成 `tracestate` 全语义与 OTLP 运行时导出联调。 | `部分落地` | [`debug_pgo_observability.rs`](../../crates/gift-v1-frontend/src/analysis/security/debug_pgo_observability.rs)、[`std/observe.gift`](../../std/observe.gift)、[`MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md`](../spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md) | 补齐 W3C `tracestate` 多厂商键值裁剪/透传、W3C 官方一致性测试与 Zone C OTLP 导出管线。 |
| **`WS-34`** | **SRE SLO / Error Budget & DST**（确定性仿真测试） | 内置 `GFTREC01` 确定性回放事件日志、四态恢复格（`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`）、`within d` 有界超时与结构化并发取消 DST 定理（`Gift17`）；生产期 SLO Error Budget 燃烧率告警控制器规划于 `0.2.0+`。 | `部分落地` | [`gftrec01_replay.rs`](../../crates/gift-runtime-ledger/src/distributed/gftrec01_replay/mod.rs)、[`Gift17_StructuredConcurrencyCancelDst.lean`](../../proofs/lean4/Gift/Distributed/Gift17_StructuredConcurrencyCancelDst.lean)、[`ENGINEERING_ROADMAP_45_CLOSURE.md`](./ENGINEERING_ROADMAP_45_CLOSURE.md) | 落地 72h 持续 DST 故障注入浸泡套件、自动最小缩例（`ddmin`）及运行时 SLO Error Budget 熔断控制器。 |

## 8. 域 7：开发者工具链与 AI 原生智能体协议标准（`WS-35..WS-38`）

| 编号 | 国际标准 | 核心规范映射与仓库证据 | `0.1.0` 状态 | 仓库对应文件锚点 | `0.2.0+` 剩余演进 |
| :---: | :--- | :--- | :---: | :--- | :--- |
| **`WS-35`** | **LSP 3.17 & JSON-RPC 2.0** | `giftc lsp` 基于 `lsp-types` 与 `#![forbid(unsafe_code)]` 实现 stdio JSON-RPC 2.0 语言服务器，覆盖诊断、悬停、跳转、补全、内联提示与格式化，强制 16 MiB 单帧与 512 文档 LRU 有界内存控制，并附 `lsp_frame` 模糊测试目标。 | `部分落地` | [`server.rs`](../../crates/gift-cli/src/lsp/server/mod.rs)、[`editors/vscode-gift/package.json`](../../editors/vscode-gift/package.json)、[`lsp_frame.rs`](../../fuzz/fuzz_targets/lsp_frame.rs) | 补全增量文档同步、UTF-16 代理对精确映射、`semanticTokens`、`codeAction`（1-Step Fix-It）与重命名重构。 |
| **`WS-36`** | **DAP & POSIX / `clig.dev` CLI** | `giftc`（53 条子命令）与 `gift-verifier` 严格执行 POSIX 退出码契约（`0/1/2` vs `10/11/12`）、机读输出写 `stdout` / 人类错误写 `stderr` 与 `giftc explain <CODE>` 离线解释（贴合 `clig.dev` 指南）；Debug Adapter Protocol（DAP）规划于 `0.2.0+`。 | `部分落地` | [`gift-cli/src/main.rs`](../../crates/gift-cli/src/main.rs)、[`CLI_REFERENCE.md`](../reference/CLI_REFERENCE.md)、[`MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md`](../spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md) | 落地 `giftc dap`（基于 `GFTSPAN1` 双向源映射与 `GFTREC01` 时间旅行断点调试）并补齐 `NO_COLOR`/Shell 自动补全脚本。 |
| **`WS-37`** | **`agentskills.io` & `llms.txt`** | 根目录提供 `< 450` 词紧凑 `llms.txt` 语法契约与 `AGENTS.md` 操作索引；`.agents/skills/` 下交付 6 个正交可执行仓内 Agent Skill（渐进披露 `< 250` 行 + 负边界声明），由 `check_ssot.py` Check 11 强制校验。 | `已落地` | [`llms.txt`](../../llms.txt)、[`AGENTS.md`](../../AGENTS.md)、[`gift-author/SKILL.md`](../../.agents/skills/gift-author/SKILL.md)、[`check_ssot.py`](../../scripts/check_ssot.py) | 随 `agentskills.io` 规范演进补充自动化 Skill 元数据与触发准确率回归测试。 |
| **`WS-38`** | **OWASP LLM / Agentic Top 10 & MCP** | 语言与形式化层通过 `Gift21_AiAgentUntrustedPolicyGate.lean` 将 AI 输出强制归类为 `Untrusted<T>` 污点值并阻断未校验工具调用与证据伪升（应对 Prompt Injection / Excessive Agency）；`std/ai.gift` 定义智能体能力边界，MCP（Model Context Protocol）生产适配器规划于 `0.2.0+`。 | `部分落地` | [`Gift21_AiAgentUntrustedPolicyGate.lean`](../../proofs/lean4/Gift/Security/Gift21_AiAgentUntrustedPolicyGate.lean)、[`std/ai.gift`](../../std/ai.gift)、[`AI_AGENT_ZERO_SHOT_COOKBOOK.md`](../guides/AI_AGENT_ZERO_SHOT_COOKBOOK.md) | 在 Zone C 落地遵循 MCP 规范的只读/受限能力服务器，并建立 OWASP LLM & Agentic Top 10 对抗安全回归集。 |

## 9. 域 8：工程卫生、测试分层、MSRV、资源预算与反表演门禁标准（`WS-39..WS-43`）

| 编号 | 国际工程标准 | 核心规范映射与仓库证据 | `0.1.0` 状态 | 仓库对应文件锚点 | `0.2.0+` 剩余演进 |
| :---: | :--- | :--- | :---: | :--- | :--- |
| **`WS-39`** | **源码与测试命名卫生及去历史代号棘轮门禁**（Naming Hygiene & Anti-Legacy-Codename Ratchet） | **MUST NOT** 保留或新增任何带 `v27_`、`v28_`、`p1_`、`gate\d+`、`omega` 历史代号片段的 `.rs` 文件或测试，且 **MUST NOT** 新增含版本号前缀/片段的 crate 名；`check_ssot.py` Check 16 与 Check 27 将 `WS-39` 历史代号棘轮机械锁定在 **`0/0`**，同步强制代码布局、目录扇出上限、无时效领域语义命名及 **`100%` 特性门控**（`fuzzers`/`diagrams`/`experimental-passes`）。 | `已落地` | [`check_ssot.py`](../../scripts/check_ssot.py)（Check 13, Check 15, Check 16, Check 27）、[`MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md`](../spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md) | 持续保持 Check 16/27 `0/0` 历史代号棘轮与 `100%` 特性门控零回流，并在 `0.2.0+` 评估存量 `gift-v1-frontend`  crate 更名窗口。 |
| **`WS-40`** | **测试分层与快速反馈 SLA 门禁**（Test Tiering & Fast-Feedback SLA） | 默认单元测试层目标秒级反馈；所有拉起子进程 `spawn rustc` 的端到端验证及 50+ 用例重型 fuzzer **MUST** 通过 `#[ignore = "slow: ..."]` 与快测隔离，`conformance-fuzzers`/`diagrams`/`experimental-passes` `100%` 特性门控隔离，确保默认 `cargo test` 快速反馈且完整重型层可通过 `-- --ignored` / `-- --include-ignored` 一键全跑。 | `部分落地` | [`MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md`](../spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md)、[`LOCAL_VERIFICATION_CHECKLIST.md`](./LOCAL_VERIFICATION_CHECKLIST.md)、[`rust-lean-ci.yml`](../../.github/workflows/rust-lean-ci.yml) | 在 CI 中拆分 Fast-Unit（秒级 PR 必过）与 Slow-Crucible/Fuzz（`--ignored` 定时与发布必过）双层流水线并记录耗时基线。 |
| **`WS-41`** | **严格 MSRV 与零编译阻断门禁**（MSRV & Zero-Compile-Error Contract） | 根 `Cargo.toml` 显式锁定工作区 `rust-version` MSRV 声明并保持全工作区 **11/11** Crate 零 Panic 静态 lint 门禁与零编译告警；`check_ssot.py` Check 17 静态核验 MSRV 声明与跨版本语法兼容性，Check 25 强制 `11/11` 零 Panic Crate 与 `[workspace.lints.clippy]` 基线。 | `部分落地` | [`Cargo.toml`](../../Cargo.toml)、[`check_ssot.py`](../../scripts/check_ssot.py)（Check 17, Check 25）、[`MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md`](../spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md) | 在托管 CI 增加固定 MSRV 工具链实机编译与锁文件兼容验证作业。 |
| **`WS-42`** | **容器与 CI 资源预算治理门禁**（Build Resource Budget Governance） | 根 `Cargo.toml` **MUST** 在 `[profile.dev]` 与 `[profile.test]` 中显式关闭调试信息（`debug = 0` / `debug = false`），配合 `CARGO_TARGET_DIR` 仓外隔离、`CARGO_INCREMENTAL=0`、单线程安全运行模式（`-j 1` / `--test-threads=1`）及磁盘/内存红线监控，防止受限容器 OOM 或磁盘膨胀；`check_ssot.py` Check 17 静态强制核验低资源 profile 档位。 | `部分落地` | [`Cargo.toml`](../../Cargo.toml)、[`check_ssot.py`](../../scripts/check_ssot.py)（Check 17）、[`rust-lean-ci.yml`](../../.github/workflows/rust-lean-ci.yml) | 在托管 CI 与本地容器脚本中补充构建峰值 RSS 与 `CARGO_TARGET_DIR` 磁盘占用自动采集与超限告警。 |
| **`WS-43`** | **零垃圾测试与零表演式门禁铁律**（Zero-Junk-Test & Anti-Theatrical-Gate Contract） | **MUST NOT** 保留或新增仅做字符串表面扫描、空断言或永远返回 PASS 的表演式门禁与占位测试，**MUST NOT** 在废弃宽泛矩阵脚本中堆砌无实效检查；每条门禁 **MUST** 具备可证伪失败模式（falsifiable failure mode）与非空扫描守卫，每个测试 **MUST** 断言真实语义不变量或可执行结果；由 `check_ssot.py` 全量 **`28/28`** 静态门禁（含 **Check 27** 代码布局/落位/无时效命名 + **Check 28** `WS-43` 零垃圾测试与全链路一致性门禁）机械执行。 | `已落地` | [`check_ssot.py`](../../scripts/check_ssot.py)（`28/28` 可证伪审计，Check 27–28）、[`preflight.py`](../../scripts/preflight.py)、[`MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md`](../spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md)（`R-TEST-01`, `R-TEST-02`, `R-TEST-06`） | 持续在 PR 评审与 `mutation-gate` 变异测试中清查弱断言与冗余检查，归档或移除历史废弃矩阵脚本。 |

## 10. 核心核验基线同步声明（10-Pillar World-Optimal Standard）

1. **形式化证明规模同步**：本矩阵全部引用均与只读快照 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md) 及 [`proofs/THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md) 保持一致——当前仓库包含 **68 个** Lean 4.36.0 叶模块（`Gift01`–`Gift67` 与 `SharedKernelIr.lean`）、**1,434 条**实质性机械化定理（移除 `-35.6%` 冗余膨胀、`0 sorry`、`0 admit`、`0 axiom`）。
2. **CI 供应链固定核验**：[`.github/workflows/codeql-analysis.yml`](../../.github/workflows/codeql-analysis.yml)（4 处）、[`.github/workflows/rust-lean-ci.yml`](../../.github/workflows/rust-lean-ci.yml)（10 处）与 [`.github/workflows/release.yml`](../../.github/workflows/release.yml)（12 处）共计 **26/26** 处外部 Action 引用均已固定为 40 位提交 SHA。
3. **双许可策略同步**：[`REUSE.toml`](../../REUSE.toml) 明确界定全仓代码及 `docs/spec/ref/**` 适用 `MPL-2.0`，Markdown 文档、`docs/**`（`docs/spec/ref/**` 除外）、`NOTICE` 与 `CITATION.cff` 适用 `CC-BY-4.0`，与 [`MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md`](../spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md) `R-OSS-03` 保持完全一致。
4. **静态门禁 `28/28` 与 `10-Pillar World-Optimal Standard` 同步**：[`scripts/check_ssot.py`](../../scripts/check_ssot.py) 覆盖全量 **`28/28` 项可证伪静态门禁**，锁定 **`11/11` 零 Panic Crate**（Check 25）、**`WS-39` 历史代号棘轮 `0/0`**（Check 16）、**`100%` 特性门控 `fuzzers`/`diagrams`/`experimental-passes`** 与代码布局/落位/无时效命名（**Check 27**），以及 **`WS-43` 零垃圾测试与全链路一致性门禁**（**Check 28**），全部 28 项均具备非空扫描基数守卫与明确可证伪失败模式，并与 [`MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md`](../spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md) §7.4 保持双向映射。

## 知识图谱关联边

- `[aligned_with]` $\to$ [`MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md`](../spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md)
- `[references]` $\to$ [`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](../spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md)
- `[references]` $\to$ [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](../spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md)
- `[references]` $\to$ [`PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md`](../spec/PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md)
- `[references]` $\to$ [`ARCHITECTURE_STANDARD.md`](../architecture/ARCHITECTURE_STANDARD.md)
- `[references]` $\to$ [`REQUIREMENTS_TRACEABILITY_MATRIX.md`](./REQUIREMENTS_TRACEABILITY_MATRIX.md)
- `[references]` $\to$ [`LOCAL_VERIFICATION_CHECKLIST.md`](./LOCAL_VERIFICATION_CHECKLIST.md)
- `[references]` $\to$ [`SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md)
- `[enforced_by]` $\to$ [`check_ssot.py`](../../scripts/check_ssot.py)
- `[enforced_by]` $\to$ [`preflight.py`](../../scripts/preflight.py)
- `[proved_by]` $\to$ [`THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md)
