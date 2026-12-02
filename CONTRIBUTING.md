> **Language**: **English** | [简体中文](docs/i18n/zh-CN/CONTRIBUTING.md)

# Contributing to Gift

Thank you for contributing to Gift (`v0.2.0`). Before opening a pull request, read [GOVERNANCE.md](GOVERNANCE.md), [STABILITY.md](STABILITY.md), [`.github/CODE_OF_CONDUCT.md`](.github/CODE_OF_CONDUCT.md), and the engineering and style constitutions under `docs/contributing/`:

- [`docs/contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md`](docs/contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md) — Public-grade prose, terminology discipline, and documentation hygiene.
- [`docs/contributing/TEST_CODE_SEPARATION_CONSTITUTION.md`](docs/contributing/TEST_CODE_SEPARATION_CONSTITUTION.md) — Mandatory Wall 1 / Wall 2 test-code physical separation rules.
- [`docs/governance/WORLD_STANDARD_ENGINEERING_RULES.md`](docs/governance/WORLD_STANDARD_ENGINEERING_RULES.md) — Core Rust, Lean 4, commenting, and formatting standards.
- [`docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md`](docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) — Dual-Axis MECE concept boundary constitution across specs, IR, runtime, and docs.

To report a security vulnerability, **do not** open a public issue; follow [SECURITY.md](SECURITY.md) and [`docs/reference/SECURITY_AND_THREAT_MODEL.md`](docs/reference/SECURITY_AND_THREAT_MODEL.md) instead.

The [Rust toolchain](rust-toolchain.toml) and [Lean toolchain](proofs/lean4/lean-toolchain) are pinned in the repository. See [scripts/README.md](scripts/README.md#local-tool-setup) for local tool installation and the authoritative [Verification Commands](scripts/README.md#verification-commands) gate matrix.

Apply the [knowledge change rules](docs/governance/DOCS_ARCHITECTURE.md#knowledge-changes) when adding, rewriting, or retiring information. Integrate every useful increment into the current owning content in the same change.

## Hard Architectural Invariants (`ARCHITECTURE.md`, `TRUST_BOUNDARY.md`)

Pull requests are rejected by CI (`just dag`, `just sloc`, `just spec-check`, `just docs-check`) if they violate any constitutional invariant:

1. **27-Crate Acyclic Workspace DAG & Wall 2 Isolation**: Zero workspace cycles across the 27 crates ([Cargo.toml](Cargo.toml)); `gift-tcb-core` retains out-degree `0`; all 12 `tcb/gift-mk-*` microkernels depend solely on `gift-tcb-core`; Layer-2 crates (`gift-mem`, `gift-effect`, `gift-verify`) avoid lateral dependencies; Wall 1 crates have zero dependency paths into Wall 2; all 27 crates enforce `#![forbid(unsafe_code)]`; Wall 2 (`gift-tcb-core` `<= 2,000`, `gift-verdict-mux` `<= 220`, `gift-verifier` `<= 400`, each `gift-mk-*` `<= 450` SLOC) keeps **0** external dependencies, `#![no_std]` library compliance, and **0** inline `#[cfg(test)]` lines in `src/` ([`TEST_CODE_SEPARATION_CONSTITUTION.md`](docs/contributing/TEST_CODE_SEPARATION_CONSTITUTION.md)).
2. **Feature-Gated Wall 1 Libraries (`Cargo.lock`)**: Third-party crates inside Wall 1 (such as Cranelift and Wasm wheels) MUST be feature-gated per [GOVERNANCE.md](GOVERNANCE.md#43-constitutional-floor-non-waivable-invariants) while keeping `--no-default-features` bootstrap intact where supported.
3. **Deterministic Compilation, Path Hygiene & Doc Sync**: Compiler hot paths MUST use deterministic ordering (`BTreeMap`/`BTreeSet`, dense IDs — zero `HashMap`/`RandomState`). Active file paths MUST be pure ASCII, avoid Windows reserved device names (`CON`, `PRN`, `AUX`, `NUL`, etc.), keep `LF` (`\n`) line endings per [`.gitattributes`](.gitattributes), and exclude `target/`, `.gift_cache/`, `.DS_Store`, or local absolute paths. Generated snapshots ([SYSTEM_SNAPSHOT.md](docs/generated/SYSTEM_SNAPSHOT.md), [THEOREM_INDEX.md](proofs/THEOREM_INDEX.md)) MUST stay in sync via `just docs-sync` / `just docs-check`.

## Trunk-Based Development Workflow

1. **Branch from `main`**: Create one focused branch per change (e.g., `feat/codegen-macho64-reloc`, `fix/tcb-gfc3-bounds`, `proof/lean4-memir`, `docs/ssot-cleanup`). Rebase cleanly onto `main` before requesting review.
2. **Conventional Commits**: Format subjects as `<type>(<scope>): <subject>` (`feat`, `fix`, `proof`, `docs`, `refactor`, `test`, `ci`, `chore`) with a concrete scope.
3. **Cross-Layer Closure**: Land implementation, [Clean Spec](spec/README.md) or [OPEN_GAPS.md](OPEN_GAPS.md) updates, docs, and tests together, verifying locally via the full gate suite in [`scripts/README.md`](scripts/README.md#verification-commands) (`just dag`, `just sloc`, `just spec-check`, `just docs-check`, and `python -B scripts/verify_v02_world_standard.py` before final PR push) and linking any relevant [ADR](docs/adr/README.md), [RFC](rfcs/README.md), or `GAP-*` ID.

## RFC Process

Substantive changes to the 21-keyword Clean Spec v1.0 grammar, `UpqNode` IR, wire/ABI contracts (`GFC3-v1`, `GFI2`, `GFTSPAN1`, `GFABI1`), Wall 2 boundaries, Lean 4 soundness obligations, Dual-Axis MECE boundaries ([`RFC-005`](docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)), or frozen surfaces in [STABILITY.md](STABILITY.md) MUST follow [rfcs/README.md](rfcs/README.md) using [rfcs/0000-template.md](rfcs/0000-template.md).
