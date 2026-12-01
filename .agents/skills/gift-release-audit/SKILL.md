---
name: gift-release-audit
description: Audit Gift release sources, artifact provenance, checksums, and the private GitHub release contract when a task involves release verification or publication.
---

# gift-release-audit

1. Start with the [private release procedure](../../../docs/governance/REPOSITORY_HYGIENE.md#release-procedure), [release workflow](../../../.github/workflows/release.yml), and [release contract](../../../scripts/gift_release.py). Verify the requested tag, exact revision, and available build evidence through their owners.
2. Use `python -B scripts/test_gift_release.py` to verify the local release contract. Use `python -B scripts/check_repository_hygiene.py` for action pins and preserved refs when authenticated access is available. Follow the [repository gates](../../../scripts/README.md) for verification evidence.
3. Check that publication, artifact signing and immutability claims match provider readback and the release procedure. Publishing and any external changes require authorization for the specific operation.

Routine documentation changes belong to [gift-ssot-docs](../gift-ssot-docs/SKILL.md). The earlier dual-archive scripts and [gate matrix](references/release-gate-matrix.md) are historical.
