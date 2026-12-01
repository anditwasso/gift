# Gift Monorepo Agent Operating Index

Use the [documentation index](docs/README.md) to find the current owners. The [Clean Spec](spec/README.md) defines normative behavior. [Cargo.toml](Cargo.toml), member manifests and CLI dispatch define the checkout. [Trust boundary](TRUST_BOUNDARY.md) and [open gaps](OPEN_GAPS.md) explain the scope of evidence.

## Working by domain

| Task | Current owners |
| --- | --- |
| Write or check Gift source | [gift-author](.agents/skills/gift-author/SKILL.md), [Clean Spec grammar](spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md), [showcase examples](examples/README.md) |
| Change compiler, runtime, or verifier | [gift-compiler-tcb](.agents/skills/gift-compiler-tcb/SKILL.md), [architecture](ARCHITECTURE.md), [trust boundary](TRUST_BOUNDARY.md) |
| Work on Lean proofs | [gift-formal-proofs](.agents/skills/gift-formal-proofs/SKILL.md), [Lean project](proofs/lean4/README.md), [axiom audit](proofs/lean4/Audit/AxiomCheck.lean) |
| Migrate existing code or generate language bindings | [gift-polyglot-migration](.agents/skills/gift-polyglot-migration/SKILL.md), [contracts](contracts/README.md), [toolchain](docs/reference/TOOLCHAIN.md) |
| Maintain docs or specs | [gift-ssot-docs](.agents/skills/gift-ssot-docs/SKILL.md), [documentation index](docs/README.md), `just docs-check` |
| Verify or publish release artifacts | [gift-release-audit](.agents/skills/gift-release-audit/SKILL.md), [private release procedure](docs/governance/REPOSITORY_HYGIENE.md#release-procedure), [release workflow](.github/workflows/release.yml) |

The linked `SKILL.md` files are the current skill entrypoints. Their bundled legacy helpers and references retain the assumptions of their original snapshots. The [prior skill texts](https://github.com/sec-platform/gift/tree/b7aface05e46c96a46e43a36a5a80bfc287d09b0/.agents/skills) are preserved in Git.

## Mechanical checks

[justfile](justfile) and [CI](.github/workflows/ci.yml) define check entrypoints. Use `just dag` and `just sloc` for Wall 2 boundaries. Keep all workspace crate entry points under `#![forbid(unsafe_code)]`. The Wall 2 island must remain independent and free of third-party crate dependencies. The policy for new dependencies is in [GOVERNANCE.md](GOVERNANCE.md#43-constitutional-floor-non-waivable-invariants).

Use `just spec-check` for normative manifests and red-team inventory, `just proofs` for the Lean workflow, and `just wave0-gate` for the combined gate. See [scripts/README.md](scripts/README.md) for standalone checks and their evidence. Use `python -B` for standalone Python commands.
