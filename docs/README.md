# Gift `v0.2.0` 文档导航总枢纽（Star-11 27-Crate · Clean Spec v1.0）

本目录是 **Gift `v0.2.0`**（**Star-11 27-Crate 零外部依赖工作区 · 21 词 Clean Spec v1.0**）的文档索引与演进导航入口。

> **唯一规范事实源（Single Source of Truth, SSOT）**：
> - **`v0.2.0` 现行规范唯一真源**：位于仓库根目录的 [**`spec/`**](../spec/00_CONSTITUTION_AND_BOUNDARIES.md)（Clean Spec v1.0，10 份核心规范 + 3 份附录 + 12 份机读清单，由 [`spec/SSOT_LOCK.json`](../spec/SSOT_LOCK.json) 与 [`spec/machine/check_clean_spec.py`](../spec/machine/check_clean_spec.py) 机械锁定）。
> - **可执行真源优先**：[`Cargo.toml`](../Cargo.toml)（27 个 Rust 2024 Crate，0 外部依赖）、[`justfile`](../justfile)（Star-11 机械门禁）、[`proofs/lean4/`](../proofs/lean4/)（93 个 Lean 4.36.0 证明模块，1,736 条公开定理，`0 sorry`）与 `spec/` 共同构成最高裁决基线。
> - **历史 `v0.1` 演进背景**：`docs/adr/` 下的全部 ADR 及 `docs/spec/`、`docs/architecture/`、`docs/reference/`、`docs/guides/` 中遗留的 `v0.1` 文档仅保留为**历史演进背景与只读参考**；凡与根目录 `spec/` 或 `v0.2.0` Star-11 27-Crate 代码事实冲突之处，一律以 `spec/` 与可执行真源为准。
> - **语言与合规约定**：文档与技术规范采用正式简体中文；开源法律合规与治理文件（`LICENSE`、`NOTICE`、`CITATION.cff`、`GOVERNANCE.md`、`TRADEMARK.md`、`MAINTAINERS.md`、`STABILITY.md`、`SECURITY.md`、`rfcs/`）保持英文。

## 1. `v0.2.0` Clean Spec v1.0 唯一权威规范（`spec/` SSOT）

| 规范分类 | 权威文件（`spec/`） | 覆盖范围 |
| :--- | :--- | :--- |
| **宪法与文法** | [`00_CONSTITUTION_AND_BOUNDARIES.md`](../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [`01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) | Clean Spec v1.0 宪法不变量、信任与可判定边界、21 词严格 LL(1) 文法（202 条展开规则，0 冲突）与格式化规范。 |
| **类型、内存与并发** | [`02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`](../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [`03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md`](../spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md) | 类型/效应系统与语义规则、MVS-2A 所有权、线性资源、结构化并发与确定性隔离。 |
| **IR 与 0-`rustc` 后端** | [`04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md`](../spec/04_GPQ_SSA_IR_AND_CORE_ALGORITHMS.md) · [`05_DIRECT_IR_BACKENDS_AND_ABI.md`](../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md) | 128-bit `UpqNode` / `GPQ-SSA` IR（101 条操作码）、0-`rustc` 原生代码生成（Linux ELF64、Windows PE32+ `.exe`、Wasm-Det）与 ABI。 |
| **Wall 2 TCB 与线协议** | [`06_VERIFICATION_AND_WALL2_TCB.md`](../spec/06_VERIFICATION_AND_WALL2_TCB.md) · [`07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`](../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) | `gift-tcb-core`（`<= 2,000 SLOC`）+ 12 个 `#![no_std]` 微核 + `gift-verdict-mux` 四门禁独立验真与 17 个字节精确线结构（`GFC3-v1`、`GFTREC01` 等）。 |
| **工具链与 Star-11 拓扑** | [`08_TOOLCHAIN_TESTING_LSP_AND_PKG.md`](../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md) · [`09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md`](../spec/09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md) | `giftc` / `gift-verifier` / `gift-ops` 三进制切分、LSP/包管理规范与 Star-11 27-Crate 无环拓扑。 |
| **规范附录（A–C）** | [`A_REDTEAM_64_VECTORS_AND_BENCHMARKS.md`](../spec/appendices/A_REDTEAM_64_VECTORS_AND_BENCHMARKS.md) · [`B_EXTENSION_24_ALGORITHMS_AND_DECIDE.md`](../spec/appendices/B_EXTENSION_24_ALGORITHMS_AND_DECIDE.md) · [`C_REPO_REALITY_DELTA_94D27B90.md`](../spec/appendices/C_REPO_REALITY_DELTA_94D27B90.md) | 64 向量红队对抗矩阵、24 项扩展算法与 `decide` 生命周期、仓内现实差距锚点。 |
| **机读 SSOT 清单** | [`SSOT_LOCK.json`](../spec/SSOT_LOCK.json) · [`check_clean_spec.py`](../spec/machine/check_clean_spec.py) · [`grammar_21word.ebnf`](../spec/machine/grammar_21word.ebnf) · [`diagnostics_v1.json`](../spec/machine/diagnostics_v1.json) · [`upq_spine_v1.json`](../spec/machine/upq_spine_v1.json) · [`wire_protocols_v1.json`](../spec/machine/wire_protocols_v1.json) · [`proof_registry_v1.json`](../spec/machine/proof_registry_v1.json) · [`redteam_64_manifest.json`](../spec/machine/redteam_64_manifest.json) | Clean Spec v1.0 全部机读基准（98 诊断码、202 BNF 规则、101 操作码、17 线结构、64 红队向量与证明注册表）。 |

## 2. `v0.2.0` Star-11 工作区、状态、治理与子系统入口

- **顶层总览与状态**：[`README.md`](../README.md) · [`PROJECT_STATUS.md`](../PROJECT_STATUS.md) · [`MASTER_STATUS_TABLE.md`](./MASTER_STATUS_TABLE.md) · [`OPEN_GAPS.md`](../OPEN_GAPS.md) · [`CHANGELOG.md`](../CHANGELOG.md) · [`ROADMAP.md`](../ROADMAP.md) · [`ARCHITECTURE.md`](../ARCHITECTURE.md)
- **安全边界与治理**：[`TRUST_BOUNDARY.md`](../TRUST_BOUNDARY.md) · [`SECURITY.md`](../SECURITY.md) · [`GOVERNANCE.md`](../GOVERNANCE.md) · [`docs/GOVERNANCE.md`](./GOVERNANCE.md) · [`MAINTAINERS.md`](../MAINTAINERS.md) · [`STABILITY.md`](../STABILITY.md) · [`TRADEMARK.md`](../TRADEMARK.md) · [`CONTRIBUTING.md`](../CONTRIBUTING.md) · [`rfcs/README.md`](../rfcs/README.md)
- **工作区与机械门禁**：[`Cargo.toml`](../Cargo.toml) · [`justfile`](../justfile) · [`scripts/check_star11_dag.py`](../scripts/check_star11_dag.py) · [`scripts/check_tcb_sloc.py`](../scripts/check_tcb_sloc.py) · [`tests/redteam/manifest_check.rs`](../tests/redteam/manifest_check.rs)
- **形式证明、自举、标准库与示例**：[`proofs/README.md`](../proofs/README.md) · [`proofs/THEOREM_INDEX.md`](../proofs/THEOREM_INDEX.md) · [`compiler/README.md`](../compiler/README.md) · [`std/README.md`](../std/README.md) · [`examples/README.md`](../examples/README.md) · [`playground/README.md`](../playground/README.md)
- **AI 代理与开发入口**：[`llms.txt`](../llms.txt) · [`AGENTS.md`](../AGENTS.md)

## 3. 历史 `v0.1` 演进背景与只读归档（Historical v0.1 Evolution Context）

> **历史标记**：以下 `docs/` 子目录记录了 Gift 从 `v0.1` 11-Crate Rust-0 架构演进至 `v0.2.0` Star-11 27-Crate Clean Spec v1.0 的设计决策与历史脉络，**仅作历史演进背景查阅，不再作为 `v0.2.0` 现行规范裁决源**。

- **历史 `v0.1` ADR 决策谱系（`docs/adr/`）**：[`adr/README.md`](./adr/README.md) · [`adr/ADR_LINEAGE_MASTER.md`](./adr/ADR_LINEAGE_MASTER.md)（完整保留 `ADR-056..075` 与 `superseded/` 作为 `v0.1` 历史设计演进证据）
- **历史 `v0.1` 规范与架构文档**：[`docs/spec/README.md`](./spec/README.md) · [`docs/architecture/README.md`](./architecture/README.md) · [`docs/reference/CLI_REFERENCE.md`](./reference/CLI_REFERENCE.md) · [`docs/DOMAIN_OWNERSHIP.toml`](./DOMAIN_OWNERSHIP.toml)
- **历史指南与治理台账**：[仓库收口记录](./governance/REPOSITORY_HYGIENE.md) · [`docs/guides/README.md`](./guides/README.md) · [`docs/guides/RELEASE_NOTES_v0.1.0.md`](./guides/RELEASE_NOTES_v0.1.0.md) · [`docs/governance/LOCAL_VERIFICATION_CHECKLIST.md`](./governance/LOCAL_VERIFICATION_CHECKLIST.md) · [`docs/governance/REQUIREMENTS_TRACEABILITY_MATRIX.md`](./governance/REQUIREMENTS_TRACEABILITY_MATRIX.md) · [`docs/governance/ENGINEERING_ROADMAP_45_CLOSURE.md`](./governance/ENGINEERING_ROADMAP_45_CLOSURE.md) · [`docs/governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md`](./governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md)
- **历史投影与只读归档**：[`docs/generated/README.md`](./generated/README.md) · [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](./generated/SSOT_METRICS_SNAPSHOT.md) · [`contracts/README.md`](../contracts/README.md) · [`docs/archive/00_ARCHIVE_INDEX.md`](./archive/00_ARCHIVE_INDEX.md)
