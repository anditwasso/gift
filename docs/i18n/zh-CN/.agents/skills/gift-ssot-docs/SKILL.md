> **语言**: [English](../../../../../../.agents/skills/gift-ssot-docs/SKILL.md) | **简体中文**

---
name: gift-ssot-docs
description: 维护 Gift 文档、五平面 SSOT 架构注册表、`[spines]` 关系唯一性、Clean Spec 与 Diátaxis 知识库、ADR 以及确定性投影。
---

# gift-ssot-docs

1. 遵循 [ADR-077](../../../docs/adr/ADR-077_FIVE_PLANE_SSOT_DOCUMENTATION_ARCHITECTURE.md)、[DOCS_ARCHITECTURE.md](../../../docs/governance/DOCS_ARCHITECTURE.md) 以及 [docs/ARCHITECTURE.toml](../../../../../ARCHITECTURE.toml) 中的 `[ownership]` 与 `[spines]`。浏览入口从 [docs/README.md](../../../docs/README.md) 与 [Clean Spec](../../../spec/README.md) 开始。
2. 进行分类时，明确实体键、有限范围与归属规则。遵循[关系与 MECE 规则](../../../docs/governance/DOCS_ARCHITECTURE.md#2-关系建模与-mece-评审)检查成员关系、独立轴与归属表。在做出语义声明前核实来源与缺口证据。使用 `[spines]` 表达横切关系，使用已声明的 `partitions` 保证精确清单覆盖。
3. 使用 `just docs-sync`（`python -B scripts/sync_docs.py`）重新生成测量事实。在[历史溯源](../../../docs/archive/README.md)下记录精确修订号与路径，将适用设计路由至当前归属者，并将未完成验收项记入[开放缺口](../../../OPEN_GAPS.md)。
4. 结束前务必运行 `just docs-check`（`python -B scripts/test_check_documentation.py` + `python -B scripts/check_documentation.py`）、`python -B scripts/verify_v02_world_standard.py`、`python -B spec/machine/check_clean_spec.py` 与 `git diff --check`。在适用时分别报告实时 Lean 或 Rust 检查结果。

领域归属者列表位于 [AGENTS.md](../../../AGENTS.md)；规范性 RFC/ADR 模板位于 [rfcs/0000-template.md](../../../rfcs/0000-template.md) 与 [ADR-000_TEMPLATE.md](../../../docs/adr/ADR-000_TEMPLATE.md)。
