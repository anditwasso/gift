# Gift Monorepo Agent Operating Index

Start from [docs/README.md](docs/README.md) (5-Plane + Diátaxis portal) and [docs/ARCHITECTURE.toml](docs/ARCHITECTURE.toml) (single-owner registry). Normative semantics live in [Clean Spec v1.0](spec/README.md); live metrics and theorem indices are generated in [SYSTEM_SNAPSHOT.md](docs/generated/SYSTEM_SNAPSHOT.md) and [THEOREM_INDEX.md](proofs/THEOREM_INDEX.md). Never guess volatile counts from prose or duplicate facts across planes.

Integrate every useful knowledge increment into its current repository owner as part of the change. Apply the [knowledge change rules](docs/governance/DOCS_ARCHITECTURE.md#knowledge-changes) for semantic extraction, preservation, evidence and retirement.

## Domain Ownership & Skill Entrypoints

| Domain Task | Skill Entrypoint | Authoritative Workspace Owners |
| --- | --- | --- |
| Author or check Gift programs | [gift-author](.agents/skills/gift-author/SKILL.md) | [Clean Spec Grammar](spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [examples/](examples/README.md) · [std/](std/MANIFEST.json) |
| Modify compiler, runtime, CLI, or Wall 2 TCB | [gift-compiler-tcb](.agents/skills/gift-compiler-tcb/SKILL.md) | [ARCHITECTURE.md](ARCHITECTURE.md) · [TRUST_BOUNDARY.md](TRUST_BOUNDARY.md) · [Cargo.toml](Cargo.toml) · [CLI_REFERENCE.md](docs/reference/CLI_REFERENCE.md) |
| Work on Lean 4 proofs & axiom audit | [gift-formal-proofs](.agents/skills/gift-formal-proofs/SKILL.md) | [proofs/README.md](proofs/README.md) · [proofs/lean4/README.md](proofs/lean4/README.md) · [AxiomCheck.lean](proofs/lean4/Audit/AxiomCheck.lean) |
| Migrate code or generate FFI bindings | [gift-polyglot-migration](.agents/skills/gift-polyglot-migration/SKILL.md) | [contracts/](contracts/README.md) · [TOOLCHAIN.md](docs/reference/TOOLCHAIN.md) · [OPEN_GAPS.md](OPEN_GAPS.md) |
| Maintain docs, specs, or ADRs | [gift-ssot-docs](.agents/skills/gift-ssot-docs/SKILL.md) | [docs/README.md](docs/README.md) · [docs/ARCHITECTURE.toml](docs/ARCHITECTURE.toml) · `just docs-sync` · `just docs-check` |
| Audit or execute private releases | [gift-release-audit](.agents/skills/gift-release-audit/SKILL.md) | [REPOSITORY_HYGIENE.md](docs/governance/REPOSITORY_HYGIENE.md#release-procedure) · [release.yml](.github/workflows/release.yml) |

All skill workflows live in the 6 maintained `SKILL.md` entrypoints above; authoritative references, templates, and gates live in `docs/`, `rfcs/0000-template.md`, `docs/adr/ADR-000_TEMPLATE.md`, `spec/`, and `scripts/`.

## Non-Negotiable Mechanical Gates

[justfile](justfile) and [ci.yml](.github/workflows/ci.yml) define all verification entrypoints. Use `python -B` for standalone Python invocations:

- **Wall 2 TCB & Safety**: Every workspace crate MUST keep `#![forbid(unsafe_code)]`; Wall 2 (`crates/gift-tcb-core`, `tcb/`, `bin/gift-verifier`) MUST keep `0` third-party dependencies, `0` Wall 1 incoming edges, and SLOC within budget (`just dag`, `just sloc`). Wall 1 third-party dependency policy is governed by [GOVERNANCE.md](GOVERNANCE.md#43-constitutional-floor-non-waivable-invariants).
- **Spec, Proofs & Docs**: Run `just spec-check` for Clean Spec + 64 Red-Team vectors, `just proofs` for Lean kernel build + axiom check, `just docs-sync` to refresh generated snapshots, `just docs-check` for link/reachability/registry/parity verification, and `just wave0-gate` for the complete gate suite. See [scripts/README.md](scripts/README.md).
