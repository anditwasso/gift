> **Language**: **English** | [简体中文](docs/i18n/zh-CN/MAINTAINERS.md)

# Maintainers

This document describes subsystem ownership, review responsibilities, and escalation for Gift. [`.github/CODEOWNERS`](.github/CODEOWNERS) records the active code owner; [GOVERNANCE.md](GOVERNANCE.md) defines review policy.

## Subsystem Ownership

All active subsystems are currently maintained by `@QzCrane` in alignment with [`.github/CODEOWNERS`](.github/CODEOWNERS). Live crate/theorem/module inventories live in [SYSTEM_SNAPSHOT.md](docs/generated/SYSTEM_SNAPSHOT.md) and [THEOREM_INDEX.md](proofs/THEOREM_INDEX.md).

| Subsystem | Owner | Covered Paths & Components | Primary Responsibilities |
| --- | --- | --- | --- |
| **Compiler, Runtime & CLIs (Wall 1)** | `@QzCrane` | [`crates/`](crates/) (excl. `gift-tcb-core`), [`bin/giftc/`](bin/giftc/), [`bin/gift-ops/`](bin/gift-ops/), [`compiler/`](compiler/README.md) | 21-keyword LL(1) frontend, `UpqNode` IR & optimizer, type/borrow/effect checking, direct & Cranelift codegen, `UpqVm`, `GFTREC01`, `giftc`/`gift-ops` CLIs, stdio LSP/MCP. |
| **Isolated Wall 2 TCB & Security** | `@QzCrane` | [`crates/gift-tcb-core/`](crates/gift-tcb-core/), [`tcb/`](tcb/), [`bin/gift-verifier/`](bin/gift-verifier/), [`BOUNDARY_MANIFEST.json`](BOUNDARY_MANIFEST.json), [`TRUST_BOUNDARY.md`](TRUST_BOUNDARY.md) | Zero-external-dep `#![no_std]` TCB island, zero arbitrary SLOC caps (live SLOC telemetry), `#![forbid(unsafe_code)]`, `GFC3-v1` verification, vulnerability triage ([SECURITY.md](SECURITY.md)). |
| **Formal Proofs (Lean 4)** | `@QzCrane` | [`proofs/`](proofs/README.md), [`proofs/lean4/Audit/AxiomCheck.lean`](proofs/lean4/Audit/AxiomCheck.lean), [`spec/machine/proof_registry_v1.json`](spec/machine/proof_registry_v1.json) | Lean 4.36.0 L1 abstract specifications, mechanized theorems, `0 sorry`/`0 admit`/standard-axiom audit, theorem index synchronization. |
| **Stdlib, Contracts, Editors & CI** | `@QzCrane` | [`std/`](std/README.md), [`contracts/`](contracts/README.md), [`editors/`](editors/vscode-gift/README.md), [`scripts/`](scripts/README.md), [`.github/`](.github/workflows/ci.yml) | Capability-gated `std/*` modules, cross-language `GFABI1` contracts, editor integration, DAG/SLOC/Spec/Docs/Release CI gates. |
| **Specs, ADRs & Knowledge Base** | `@QzCrane` | [Clean Spec](spec/README.md), [`docs/README.md`](docs/README.md), [`docs/ARCHITECTURE.toml`](docs/ARCHITECTURE.toml), [`docs/adr/`](docs/adr/README.md), [`examples/`](examples/README.md) | Clean Spec v1.0, ADRs, Diátaxis guides/reference, archive isolation, positive showcase examples, root charters. |

## Review & Merge Policy

1. **Codeowner Review**: Review and sole-maintainer self-review disclosure follow [GOVERNANCE.md](GOVERNANCE.md#41-routine-technical-changes) and [`.github/CODEOWNERS`](.github/CODEOWNERS).
2. **Mandatory Mechanical Gates**: Every PR must pass `just docs-check`, `python -B scripts/verify_v02_world_standard.py`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and `just proofs` when touching Lean models (or the combined end-to-end gate recipe in `justfile`).
3. **Cross-Layer Closure & TCB Escalation**: Changes touching semantics, specs, Wall 2 crates, `BOUNDARY_MANIFEST.json`, or `AxiomCheck.lean` require synchronized updates across code, specs, ADRs, [PROJECT_STATUS.md](PROJECT_STATUS.md), and [OPEN_GAPS.md](OPEN_GAPS.md) in the same change set.

## Community & Security Contacts

- **Security Vulnerabilities**: Follow private disclosure in [SECURITY.md](SECURITY.md).
- **Contributions & Conduct**: Follow [CONTRIBUTING.md](CONTRIBUTING.md), [GOVERNANCE.md](GOVERNANCE.md), and [`.github/CODE_OF_CONDUCT.md`](.github/CODE_OF_CONDUCT.md).
