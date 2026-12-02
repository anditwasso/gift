> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/generated/README.md)

# Gift Generated Projections

This guide is the entry point for the generated files below. Regenerate them with `just docs-sync` and verify content with `just docs-check`. The checker validates the projection inventory against the generator. [Git provenance](../archive/README.md) records retired static views.

## Live Auto-Synced Projections

| Projection | Generator Command | Verified Source Scope |
| :--- | :--- | :--- |
| [**`SYSTEM_SNAPSHOT.md`**](SYSTEM_SNAPSHOT.md) | `just docs-sync` (`sync_docs.py`) | Workspace topology, lockfile counts, features, measured SLOC and CLI inventory from manifests and source. |
| [**`proofs/THEOREM_INDEX.md`**](../../proofs/THEOREM_INDEX.md) | `just docs-sync` (`sync_docs.py`) | Theorem and module inventory from Lean source. The [proof gate](../../proofs/README.md) defines kernel and axiom evidence. |

- **Live Polyglot & `GFABI1` Interchange Contracts**: Maintained authoritatively in [`contracts/README.md`](../../contracts/README.md) (Plane 1/2), not duplicated here.
