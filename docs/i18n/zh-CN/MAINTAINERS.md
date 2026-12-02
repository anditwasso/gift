> **语言**: [English](../../../MAINTAINERS.md) | **简体中文**

# 维护者名录（Maintainers）

本文档说明 Gift 的子系统归属、评审职责与升级路径。[`.github/CODEOWNERS`](../../../.github/CODEOWNERS) 记录当前活跃代码归属者；[GOVERNANCE.md](GOVERNANCE.md) 定义评审策略。

## 子系统归属

当前所有活跃子系统均由 `@QzCrane` 维护，与 [`.github/CODEOWNERS`](../../../.github/CODEOWNERS) 保持一致。实时 crate / 定理 / 模块清单维护于 [SYSTEM_SNAPSHOT.md](docs/generated/SYSTEM_SNAPSHOT.md) 与 [THEOREM_INDEX.md](proofs/THEOREM_INDEX.md)。

| 子系统 | 归属者 | 覆盖路径与组件 | 核心职责 |
| --- | --- | --- | --- |
| **编译器、运行时与 CLI（Wall 1）** | `@QzCrane` | [`crates/`](../../../crates/)（不含 `gift-tcb-core`）、[`bin/giftc/`](../../../bin/giftc/)、[`bin/gift-ops/`](../../../bin/gift-ops/)、[`compiler/`](compiler/README.md) | 21 词 LL(1) 前端、`UpqNode` IR 与优化器、类型/借用/效应检查、直出与 Cranelift 代码生成、`UpqVm`、`GFTREC01`、`giftc`/`gift-ops` CLI、stdio LSP/MCP。 |
| **独立 Wall-2 TCB 与安全** | `@QzCrane` | [`crates/gift-tcb-core/`](../../../crates/gift-tcb-core/)、[`tcb/`](../../../tcb/)、[`bin/gift-verifier/`](../../../bin/gift-verifier/)、[`BOUNDARY_MANIFEST.json`](../../../BOUNDARY_MANIFEST.json)、[`TRUST_BOUNDARY.md`](../../../TRUST_BOUNDARY.md) | 零外部依赖 `#![no_std]` TCB 孤岛、硬 零任意 SLOC 上限（实时 SLOC 遥测）、`#![forbid(unsafe_code)]`、`GFC3-v1` 验真、漏洞分流（[SECURITY.md](SECURITY.md)）。 |
| **形式化证明（Lean 4）** | `@QzCrane` | [`proofs/`](../../../proofs/README.md)、[`proofs/lean4/Audit/AxiomCheck.lean`](../../../proofs/lean4/Audit/AxiomCheck.lean)、[`spec/machine/proof_registry_v1.json`](../../../spec/machine/proof_registry_v1.json) | Lean 4.36.0 L1 抽象规范、机械化定理、`0 sorry`/`0 admit`/标准公理审计、定理索引同步。 |
| **标准库、契约、编辑器与 CI** | `@QzCrane` | [`std/`](../../../std/README.md)、[`contracts/`](../../../contracts/README.md)、[`editors/`](../../../editors/vscode-gift/README.md)、[`scripts/`](../../../scripts/README.md)、[`.github/`](../../../.github/workflows/ci.yml) | 能力门控的 `std/*` 模块、跨语言 `GFABI1` 契约、编辑器集成、DAG/SLOC/Spec/Docs/Release CI 门禁。 |
| **规范、ADR 与知识库** | `@QzCrane` | [Clean Spec](../../../spec/README.md)、[`docs/README.md`](../../README.md)、[`docs/ARCHITECTURE.toml`](../../ARCHITECTURE.toml)、[`docs/adr/`](../../adr/README.md)、[`examples/`](../../../examples/README.md) | Clean Spec v1.0、ADR、Diátaxis 指南与参考、归档隔离、正向展示用例、根宪章文档。 |

## 评审与合入策略

1. **代码归属者评审**：评审与单一维护者自审披露遵循 [GOVERNANCE.md](GOVERNANCE.md#41-常规技术变更) 与 [`.github/CODEOWNERS`](../../../.github/CODEOWNERS)。
2. **强制机械化门禁**：每个 PR 必须通过 `just docs-check`、`python -B scripts/verify_v02_world_standard.py`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`，以及在触及 Lean 模型时通过 `just proofs`（或 `justfile` 中的端到端组合门禁配方）。
3. **跨层闭环与 TCB 升级**：涉及语义、规范、Wall-2 crate、`BOUNDARY_MANIFEST.json` 或 `AxiomCheck.lean` 的变更，必须在同一次变更集中同步更新代码、规范、ADR、[PROJECT_STATUS.md](../../../PROJECT_STATUS.md) 与 [OPEN_GAPS.md](../../../OPEN_GAPS.md)。

## 社区与安全联系渠道

- **安全漏洞**：遵循 [SECURITY.md](SECURITY.md) 中的私密披露流程。
- **贡献与行为准则**：遵循 [CONTRIBUTING.md](CONTRIBUTING.md)、[GOVERNANCE.md](GOVERNANCE.md) 与 [`.github/CODE_OF_CONDUCT.md`](.github/CODE_OF_CONDUCT.md)。
