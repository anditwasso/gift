---
name: gift-ssot-docs
description: Maintain Gift documentation, Clean Spec and machine-reference documentation, ADR and RFC navigation, project status and trust-boundary prose, and historical projections.
---

# gift-ssot-docs

1. Start at the [documentation index](../../../docs/README.md). Follow [Clean Spec](../../../spec/README.md) for normative behavior and the Cargo, CLI, and CI sources referenced there for current implementation. Record discrepancies in [open gaps](../../../OPEN_GAPS.md).
2. Keep user-facing instructions tied to the current implementation. Retain older decisions and generated snapshots with provenance. Link retired sources to the verified Git revision. Use the [current RFC template](../../../rfcs/0000-template.md) for new proposals.
3. Run `python -B scripts/check_documentation.py` for repository-local links and navigation. Run `python -B spec/machine/check_clean_spec.py` for affected specifications. Run `git diff --check`. Report Lean or Rust checks separately when the change requires live evidence. These static Python commands require Python 3.11 or later.

Compiler implementation, Gift source, proofs, and releases have separate owners in [AGENTS.md](../../../AGENTS.md). The former [ownership matrix](references/ssot-ownership-matrix.md) and projection synchronization wrapper belong to the legacy snapshot.
