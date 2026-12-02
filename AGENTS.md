> **Language**: **English** | [简体中文](docs/i18n/zh-CN/AGENTS.md)

# Gift Monorepo Agent Operating Index

Start from [docs/README.md](docs/README.md) (Diátaxis and 5-Plane hub), [docs/ARCHITECTURE.toml](docs/ARCHITECTURE.toml) (single-owner registry), [llms.txt](llms.txt) (machine index), and [llms-spec.txt](llms-spec.txt) (authoritative Gift Core v1.0 LLM syntax and interaction contract). Normative semantics live in [Clean Spec v1.0](spec/README.md); live metrics and theorem indices are generated in [SYSTEM_SNAPSHOT.md](docs/generated/SYSTEM_SNAPSHOT.md) and [THEOREM_INDEX.md](proofs/THEOREM_INDEX.md). Never guess volatile counts from prose or duplicate facts across planes.

Integrate every useful knowledge increment into its current repository owner as part of the change. Apply the [knowledge change rules](docs/governance/DOCS_ARCHITECTURE.md#knowledge-changes) for semantic extraction, preservation, evidence, and retirement.

## Current Repository Map

| Area | Entry Point | Authoritative Scope |
| :--- | :--- | :--- |
| **LLM Language Contract** | [llms-spec.txt](llms-spec.txt) | Frozen 21-keyword LL(1) EBNF grammar, 18-level Pratt precedence, MVS-2A/3-Zone rules, `--llm-compact` wire format, and MCP 2.0 contract |
| **Normative Specifications** | [spec/README.md](spec/README.md) | Clean Spec v1.0 chapters (`00`–`09`), appendices, and machine registries under `spec/machine/` (`grammar_21word.ebnf`, `upq_spine_v1.json`, `wire_protocols_v1.json`, `diagnostics_v1.json`, `redteam_64_manifest.json`) |
| **Industry Domain Atlas (`D01`–`D10`)** | [docs/domains/README.md](docs/domains/README.md) | Ten mutually exclusive, collectively exhaustive (MECE) vertical domain blueprints (`D01` Finance through `D10` Local-First/UI/Edge) lowering onto frozen Gift Core v1.0 primitives |
| **Active Architecture RFCs** | [RFC-001](docs/rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md) · [RFC-002](docs/rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md) · [RFC-003](docs/rfcs/RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) · [RFC-004](docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) · [RFC-005](docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) | Pre-code architectural contracts covering backend consolidation, independent Wall 2 verification, zero-vulnerability C-ABI/SSOT, zero-keyword domain closure, and MECE concept boundaries |
| **Visual Architecture Diagrams** | [docs/diagrams/README.md](docs/diagrams/README.md) | 28 source-controlled Mermaid architecture diagrams (`G01`–`G28`) and dual-theme SVG projections |
| **Diagnostics & CLI Reference** | [ERROR_CODE_ENCYCLOPEDIA.md](docs/reference/ERROR_CODE_ENCYCLOPEDIA.md) · [CLI_REFERENCE.md](docs/reference/CLI_REFERENCE.md) | 1:1 registry-synced `E-*`/`W-*` diagnostic encyclopedia (`diagnostics_v1.json`) and canonical CLI command surface |

## Constitutional Architectural Invariants

1. **Zero-Keyword & Zero-TCB-Bloat Domain Closure ([RFC-004](docs/rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md))**: New domain capabilities across `D01`–`D10` MUST be expressed strictly via the frozen 21-keyword surface (`17` global, `2` contextual `in`/`by`, `2` loop-only `break`/`continue`), standard-library types/ports (`std/MANIFEST.json`), and existing Zone A/B/C boundaries—with `+0` new global keywords and `+0` Wall 2 TCB SLOC or external dependencies.
2. **MECE Concept Boundary Constitution ([RFC-005](docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md))**: Every architectural concept (proof tiers `T0`–`T3`, five-level evidence semilattice `Unproved < Trust < Runtime < Dst < Proven`, Dual Taint Lattice `Secret<T>` vs. `Untrusted<T>`, binary seams `ABI-S1`–`ABI-S4`, and semantic gates `GATE-Z1`–`GATE-Z5`) MUST have one authoritative owner, non-overlapping internal state partitions, and fail-closed rejection on reserved bits or unregistered diagnostic codes.
3. **Wall 2 TCB Isolation & Safety**: Every workspace crate MUST keep `#![forbid(unsafe_code)]`; Wall 2 (`crates/gift-tcb-core`, `tcb/`, `bin/gift-verifier`) MUST keep `0` third-party dependencies, `0` Wall 1 incoming edges, `#![no_std]` on library crates, and `0` inline `#[cfg(test)]` in `src/` with zero arbitrary SLOC caps (`just dag`, `just sloc`). Wall 1 third-party dependency policy is governed by [GOVERNANCE.md](GOVERNANCE.md#43-constitutional-floor-non-waivable-invariants).

## Domain Ownership & Skill Entrypoints

| Domain Task | Skill Entrypoint | Authoritative Workspace Owners |
| :--- | :--- | :--- |
| Author or check Gift programs | [gift-author](.agents/skills/gift-author/SKILL.md) | [llms-spec.txt](llms-spec.txt) · [Clean Spec Grammar](spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [examples/](examples/README.md) · [std/](std/MANIFEST.json) |
| Modify compiler, runtime, CLI, or Wall 2 TCB | [gift-compiler-tcb](.agents/skills/gift-compiler-tcb/SKILL.md) | [ARCHITECTURE.md](ARCHITECTURE.md) · [TRUST_BOUNDARY.md](TRUST_BOUNDARY.md) · [Cargo.toml](Cargo.toml) · [CLI_REFERENCE.md](docs/reference/CLI_REFERENCE.md) |
| Work on Lean 4 proofs & axiom audit | [gift-formal-proofs](.agents/skills/gift-formal-proofs/SKILL.md) | [proofs/README.md](proofs/README.md) · [proofs/lean4/README.md](proofs/lean4/README.md) · [AxiomCheck.lean](proofs/lean4/Audit/AxiomCheck.lean) |
| Migrate code or generate FFI bindings | [gift-polyglot-migration](.agents/skills/gift-polyglot-migration/SKILL.md) | [contracts/](contracts/README.md) · [TOOLCHAIN.md](docs/reference/TOOLCHAIN.md) · [OPEN_GAPS.md](OPEN_GAPS.md) |
| Maintain docs, specs, or ADRs | [gift-ssot-docs](.agents/skills/gift-ssot-docs/SKILL.md) | [docs/README.md](docs/README.md) · [docs/ARCHITECTURE.toml](docs/ARCHITECTURE.toml) · `just docs-sync` · `just docs-check` |
| Audit or execute private releases | [gift-release-audit](.agents/skills/gift-release-audit/SKILL.md) | [REPOSITORY_HYGIENE.md](docs/governance/REPOSITORY_HYGIENE.md#release-procedure) · [release.yml](.github/workflows/release.yml) |

All skill workflows live in the 6 maintained `SKILL.md` entrypoints above; authoritative references, templates, and gates live in `docs/`, [rfcs/0000-template.md](rfcs/0000-template.md), [docs/adr/ADR-000_TEMPLATE.md](docs/adr/ADR-000_TEMPLATE.md), `spec/`, and `scripts/`.

## Non-Negotiable Mechanical Gates

[justfile](justfile) and [ci.yml](.github/workflows/ci.yml) define all build and CI entrypoints. Always invoke standalone Python verifiers with `python -B` from the repository root (see [scripts/README.md](scripts/README.md)):

| Verification Script / Command | Enforced Mechanical Invariant |
| :--- | :--- |
| `python -B spec/machine/check_clean_spec.py` | Clean Spec v1.0 chapter integrity, 0-conflict LL(1) grammar, 101 opcodes, wire layouts, `diagnostics_v1.json`, and 64 red-team vectors |
| `python -B scripts/render_and_verify_diagrams.py --check` | Static Mermaid syntax, zero-jargon linting, dual-theme SVG bounds, and documentation mount verification across `docs/diagrams/` |
| `python -B scripts/check_rust2024_zone_matrix.py` | Structural integrity, category/rule counts, and RFC 2119 verdicts in `spec/rust2024_zone_abc_matrix.json` |
| `python -B scripts/verify_l25_tcb_equivalence.py` | Mechanical Rust-to-Lean TCB wire-constant, opcode, bitmask, and domain-separation tag parity (`T0` / `T2.5` bridge) |
| `python -B scripts/check_professionalism_and_hygiene.py` | Zero diary/promotional jargon, zero leaked local paths, `spec/SSOT_LOCK.json` integrity, test/source physical separation, and Rustdoc completeness |
| `python -B scripts/verify_v02_world_standard.py` | Unified preflight hygiene, zero legacy zombie identifiers, and constitutional repository gate checks |
| `just dag` · `just sloc` · `just spec-check` · `just proofs` · `just docs-sync` · `just docs-check` | Workspace DAG acyclicity, Wall 2 hard security invariants & SLOC telemetry, red-team suite, Lean 4 zero-`sorry` axiom audit, snapshot generation, and doc link/reachability verification |
