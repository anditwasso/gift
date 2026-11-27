# Maintainers

This document defines subsystem ownership, review responsibilities, and governance escalation for the Gift monorepo (`v0.1.0`). Automated pull-request code ownership is enforced via [`.github/CODEOWNERS`](./.github/CODEOWNERS).

## Subsystem Ownership

All active subsystems are currently maintained by `@gift-lang/maintainers` in alignment with [`.github/CODEOWNERS`](./.github/CODEOWNERS).

| Subsystem | Owner Team | Covered Paths & Components | Primary Responsibilities |
| :--- | :--- | :--- | :--- |
| **Compiler** | `@gift-lang/maintainers` | [`crates/gift-v1-frontend/`](./crates/gift-v1-frontend/), [`crates/gift-kernel-checker/`](./crates/gift-kernel-checker/), [`crates/gift-cli/`](./crates/gift-cli/), [`compiler/`](./compiler/README.md) | P-1 LL(1) lexer/parser, type/effect/invariant checking, Rust-0 codegen, `giftc` CLI, and LSP integration. |
| **Formal Proofs** | `@gift-lang/maintainers` | [`proofs/`](./proofs/README.md) (`proofs/lean4/Gift/` — 67 modules across 7 acyclic domains, [`proofs/lean4/Audit/AxiomCheck.lean`](./proofs/lean4/Audit/AxiomCheck.lean)) | Lean 4.36.0 specifications, mechanized theorems (1,794 theorems), zero-`sorry` / zero-`admit` / zero-custom-axiom enforcement, and 7-domain DAG acyclicity. |
| **Security / TCB** | `@gift-lang/maintainers` | [`crates/gift-verifier/`](./crates/gift-verifier/), [`crates/gift-security/`](./crates/gift-security/), [`crates/gift-codec/`](./crates/gift-codec/), [`BOUNDARY_MANIFEST.json`](./BOUNDARY_MANIFEST.json), [`deny.toml`](./deny.toml), [`.github/SECURITY.md`](./.github/SECURITY.md) | Independent Wall 2 verifier (3-dependency TCB budget), `#![forbid(unsafe_code)]` enforcement, Zone A/B/C isolation, cryptographic/wire integrity, and vulnerability triage. |
| **Runtime / Ops** | `@gift-lang/maintainers` | [`crates/gift-vm/`](./crates/gift-vm/), [`crates/gift-numerics/`](./crates/gift-numerics/), [`crates/gift-runtime-ledger/`](./crates/gift-runtime-ledger/), [`crates/gift-ops/`](./crates/gift-ops/), [`crates/gift-client-wasm/`](./crates/gift-client-wasm/), [`std/`](./std/README.md), [`contracts/`](./contracts/README.md), [`scripts/`](./scripts/), [`.github/`](./.github/CODEOWNERS) | Deterministic VM execution, exact numerics, `< 16 KiB` `no_std` Wasm client budget, host adapters, static CI gates (`just gates` / `just gates-all`), and release automation. |
| **Docs & Specs** | `@gift-lang/maintainers` | [`docs/spec/`](./docs/spec/00_CONSTITUTION_AND_NUMBERS.md), [`docs/adr/`](./docs/adr/README.md), [`docs/architecture/`](./docs/architecture/README.md), [`docs/reference/`](./docs/reference/CLI_REFERENCE.md), [`docs/guides/`](./docs/guides/QUICKSTART_HUMAN_5MIN.md), [`docs/governance/`](./docs/governance/LOCAL_VERIFICATION_CHECKLIST.md), [`examples/`](./examples/README.md), root governance files | Four-layer SSOT authority compliance, RFC-2119 specifications, ADRs, Diátaxis documentation reachability, and positive P-1 example hygiene. |

## Review & Merge Policy

1. **Codeowner Approval**: Every pull request modifying a covered path requires review approval from `@gift-lang/maintainers` as configured in [`.github/CODEOWNERS`](./.github/CODEOWNERS).
2. **Mandatory Static & Toolchain Gates**: Changes must pass the 5 core zero-dependency static gates (`just gates`, including `python3 scripts/check_ssot.py`)—and `just gates-all` (all 8 gates including the 3 legacy completeness/Pareto audits) when running full CI preflight—plus, where applicable, Rust 2024 workspace tests/Clippy and Lean 4.36.0 axiom verification per [`docs/governance/LOCAL_VERIFICATION_CHECKLIST.md`](./docs/governance/LOCAL_VERIFICATION_CHECKLIST.md).
3. **Cross-Layer Closure**: Per [`docs/GOVERNANCE.md`](./docs/GOVERNANCE.md), changes to language syntax, compiler semantics, or boundary constraints must update corresponding tests, specifications/ADRs, and [`docs/MASTER_STATUS_TABLE.md`](./docs/MASTER_STATUS_TABLE.md) in the same change set.
4. **TCB & Proof-Surface Escalation**: Any change touching `crates/gift-verifier/`, `BOUNDARY_MANIFEST.json`, `docs/spec/ref/tokens.json`, `docs/spec/ref/grammar.ebnf`, or `proofs/lean4/Audit/AxiomCheck.lean` requires explicit stability and security sign-off against [`STABILITY.md`](./STABILITY.md).

## Security & Community Contacts

- **Security Vulnerabilities**: Report privately through the GitHub Security Advisory flow described in [`.github/SECURITY.md`](./.github/SECURITY.md). Do not open public issues for undisclosed vulnerabilities.
- **Contributions & Governance**: See [`CONTRIBUTING.md`](./CONTRIBUTING.md), [`GOVERNANCE.md`](./GOVERNANCE.md), [`docs/GOVERNANCE.md`](./docs/GOVERNANCE.md), and [`STABILITY.md`](./STABILITY.md).
- **Code of Conduct**: Community standards and enforcement are governed by [`.github/CODE_OF_CONDUCT.md`](./.github/CODE_OF_CONDUCT.md).
