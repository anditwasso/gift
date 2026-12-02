> **Language**: **English** | [简体中文](../../../docs/i18n/zh-CN/.agents/skills/gift-release-audit/SKILL.md)

---
name: gift-release-audit
description: Audit Gift release sources, artifact provenance, checksums, and the private GitHub release contract when a task involves release verification or publication.
---

# gift-release-audit

1. Start with the [private release procedure](../../../docs/governance/REPOSITORY_HYGIENE.md#release-procedure), [security ops & supply-chain guide](../../../docs/guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md), [release workflow](../../../.github/workflows/release.yml), and [release contract](../../../scripts/gift_release.py).
2. Run `python -B scripts/test_gift_release.py` to test the local release contract and `python -B scripts/check_repository_hygiene.py` (when authenticated `gh` CLI access is available) for action SHA pins and preserved refs. Follow [scripts/README.md](../../../scripts/README.md) for gate scope.
3. Verify release publication, checksum (`SHA256SUMS`), and CycloneDX SBOM claims against provider readback. Do not confuse `gift-ops` built-in sample exercises (`GAP-V3-04`) with live release artifacts. Publishing or external mutations require explicit user authorization.

Documentation changes belong to [gift-ssot-docs](../gift-ssot-docs/SKILL.md). Gate triggers and release procedures live in [scripts/README.md](../../../scripts/README.md) and [REPOSITORY_HYGIENE.md](../../../docs/governance/REPOSITORY_HYGIENE.md).
