> **Language**: **English** | [简体中文](../../../docs/i18n/zh-CN/.agents/skills/gift-ssot-docs/SKILL.md)

---
name: gift-ssot-docs
description: Maintain Gift documentation, 5-Plane SSOT architecture registry, [spines] relational uniqueness, Clean Spec and Diataxis knowledge base, ADRs, and deterministic projections.
---

# gift-ssot-docs

1. Follow [ADR-077](../../../docs/adr/ADR-077_FIVE_PLANE_SSOT_DOCUMENTATION_ARCHITECTURE.md), [DOCS_ARCHITECTURE.md](../../../docs/governance/DOCS_ARCHITECTURE.md), and both `[ownership]` and `[spines]` in [docs/ARCHITECTURE.toml](../../../docs/ARCHITECTURE.toml). Start browsing from [docs/README.md](../../../docs/README.md) and [Clean Spec](../../../spec/README.md).
2. For a classification, identify the entity key, finite scope, and assignment rule. Follow the [relation and MECE rules](../../../docs/governance/DOCS_ARCHITECTURE.md#2-relations-and-mece-review) for membership, independent axes and owner tables. Verify sources and gap evidence before making semantic claims. Use `[spines]` for cross-cutting relations and declared `partitions` for exact inventory coverage.
3. Regenerate measured facts with `just docs-sync` (`python -B scripts/sync_docs.py`). Record exact revisions and paths under [historical provenance](../../../docs/archive/README.md), route applicable design to current owners, and carry unfinished acceptance to [open gaps](../../../OPEN_GAPS.md).
4. Always run `just docs-check` (`python -B scripts/test_check_documentation.py` + `python -B scripts/check_documentation.py`), `python -B scripts/verify_v02_world_standard.py`, `python -B spec/machine/check_clean_spec.py`, and `git diff --check` before finishing. Report live Lean or Rust checks separately when applicable.

Domain owners live in [AGENTS.md](../../../AGENTS.md); canonical RFC/ADR templates live in [rfcs/0000-template.md](../../../rfcs/0000-template.md) and [ADR-000_TEMPLATE.md](../../../docs/adr/ADR-000_TEMPLATE.md).
