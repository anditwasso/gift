> **语言**: [English](../../../../../../.agents/skills/gift-release-audit/SKILL.md) | **简体中文**

---
name: gift-release-audit
description: 在任务涉及发布验证或发布执行时，审计 Gift 发布源码、工件溯源、校验和与私有 GitHub 发布契约。
---

# gift-release-audit

1. 从[私有发布规程](../../../docs/governance/REPOSITORY_HYGIENE.md#release-procedure)、[安全运维与供应链指南](../../../docs/guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md)、[发布工作流](../../../../../../.github/workflows/release.yml)与[发布契约](../../../../../../scripts/gift_release.py)开始。
2. 运行 `python -B scripts/test_gift_release.py` 测试本地发布契约，并在具备已认证 `gh` CLI 访问权限时运行 `python -B scripts/check_repository_hygiene.py` 检查 Action SHA 固定与保留引用。门禁范围遵循 [scripts/README.md](../../../scripts/README.md)。
3. 依据提供方回读结果核实发布状态、校验和（`SHA256SUMS`）与 CycloneDX SBOM 声明。切勿将 `gift-ops` 内置示例演练（`GAP-V3-04`）与真实发布工件混淆。执行发布或外部变更必须获得用户的明确授权。

文档变更归属 [gift-ssot-docs](../gift-ssot-docs/SKILL.md)。门禁触发条件与发布规程位于 [scripts/README.md](../../../scripts/README.md) 与 [REPOSITORY_HYGIENE.md](../../../docs/governance/REPOSITORY_HYGIENE.md)。
