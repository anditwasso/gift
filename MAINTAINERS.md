# Maintainers

This document defines subsystem ownership, review responsibilities, and governance escalation for the Gift Star-11 monorepo (**`v0.2.0`**). Automated pull-request code ownership is enforced via [`.github/CODEOWNERS`](./.github/CODEOWNERS).

## Subsystem Ownership

All active subsystems are currently maintained by `@gift-lang/maintainers` in alignment with [`.github/CODEOWNERS`](./.github/CODEOWNERS).

| Subsystem | Owner Team | Covered Paths & Components | Primary Responsibilities |
| :--- | :--- | :--- | :--- |
| **Compiler & Frontend** | `@gift-lang/maintainers` | [`crates/gift-ir/`](./crates/gift-ir/), [`crates/gift-syntax/`](./crates/gift-syntax/), [`crates/gift-typeck/`](./crates/gift-typeck/), [`crates/gift-mem/`](./crates/gift-mem/), [`crates/gift-effect/`](./crates/gift-effect/), [`crates/gift-verify/`](./crates/gift-verify/), [`crates/gift-codegen/`](./crates/gift-codegen/), [`crates/gift-lsp/`](./crates/gift-lsp/), [`bin/giftc/`](./bin/giftc/), [`compiler/`](./compiler/README.md) | 21-keyword LL(1) lexer/parser, UPQ SSA IR & optimizer, type/borrow/effect checking, GFC3 proof emission, 0-`rustc` native ELF64/PE64 codegen, linear-scan register allocation, Rust 2024 `GFABI1` bindgen, `giftc` CLI, and stdio LSP/MCP servers. |
| **Formal Proofs** | `@gift-lang/maintainers` | [`proofs/`](./proofs/README.md) (`proofs/lean4/` — 93 Lean 4 files, 1,736 theorems, [`proofs/lean4/Audit/AxiomCheck.lean`](./proofs/lean4/Audit/AxiomCheck.lean)) | Lean 4 specifications, mechanized theorems, zero-`sorry` / zero-`admit` / zero-custom-axiom enforcement, and acyclic domain structure. |
| **Security / Independent TCB** | `@gift-lang/maintainers` | [`crates/gift-tcb-core/`](./crates/gift-tcb-core/), [`crates/gift-verdict-mux/`](./crates/gift-verdict-mux/), [`tcb/`](./tcb/), [`bin/gift-verifier/`](./bin/gift-verifier/), [`BOUNDARY_MANIFEST.json`](./BOUNDARY_MANIFEST.json), [`SECURITY.md`](./SECURITY.md) | Zero-dependency `#![no_std]` TCB island (`gift-tcb-core <= 2,000 SLOC`, `gift-verdict-mux <= 220 SLOC`, 12 `tcb/gift-mk-* <= 450 SLOC`, `gift-verifier <= 400 SLOC`), `#![forbid(unsafe_code)]`, `GFC3-v1` proof verification, and vulnerability triage. |
| **Runtime, Stdlib & Ops** | `@gift-lang/maintainers` | [`crates/gift-runtime/`](./crates/gift-runtime/), [`crates/gift-ops-core/`](./crates/gift-ops-core/), [`bin/gift-ops/`](./bin/gift-ops/), [`std/`](./std/README.md), [`contracts/`](./contracts/README.md), [`scripts/`](./scripts/), [`.github/`](./.github/workflows/ci.yml) | Deterministic `UpqVm` execution, `SimRuntime` / `GFTREC01`, `SecretArena`, 58 `std/*/*.gift` capability-gated modules, `gift-ops` SRE/MVS/DDC/SBOM tooling, constitutional CI gates, and release automation. |
| **Docs, Research & Specs** | `@gift-lang/maintainers` | [`docs/spec/`](./docs/spec/), [`docs/adr/`](./docs/adr/README.md), [`docs/architecture/`](./docs/architecture/README.md), [`docs/guides/`](./docs/guides/), [`examples/v1_showcase/`](./examples/v1_showcase/), root governance files | Clean Spec v1.0 specifications, ADRs, preserved architecture research papers, positive 21-keyword examples, and governance documentation. |

## Review & Merge Policy

1. **Codeowner Approval**: Every pull request modifying a covered path requires review approval from `@gift-lang/maintainers` as configured in [`.github/CODEOWNERS`](./.github/CODEOWNERS).
2. **Mandatory Static & Toolchain Gates**: Changes must pass all Star-11 constitutional gates (`python3 scripts/verify_v02_world_standard.py`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`), plus Lean 4 axiom verification when touching `proofs/`.
3. **Cross-Layer Closure**: Per [`GOVERNANCE.md`](./GOVERNANCE.md), changes to language syntax, compiler semantics, or boundary constraints must update corresponding tests, specifications/ADRs, and [`docs/MASTER_STATUS_TABLE.md`](./docs/MASTER_STATUS_TABLE.md) in the same change set.
4. **TCB & Proof-Surface Escalation**: Any change touching `crates/gift-tcb-core/`, `crates/gift-verdict-mux/`, `tcb/`, `bin/gift-verifier/`, `BOUNDARY_MANIFEST.json`, or `proofs/lean4/Audit/AxiomCheck.lean` requires explicit stability and security sign-off against [`STABILITY.md`](./STABILITY.md).

## Security & Community Contacts

- **Security Vulnerabilities**: Report privately through the GitHub Security Advisory flow described in [`SECURITY.md`](./SECURITY.md). Do not open public issues for undisclosed vulnerabilities.
- **Contributions & Governance**: See [`CONTRIBUTING.md`](./CONTRIBUTING.md), [`GOVERNANCE.md`](./GOVERNANCE.md), [`docs/GOVERNANCE.md`](./docs/GOVERNANCE.md), and [`STABILITY.md`](./STABILITY.md).
- **Code of Conduct**: Community standards and enforcement are governed by [`.github/CODE_OF_CONDUCT.md`](./.github/CODE_OF_CONDUCT.md).
