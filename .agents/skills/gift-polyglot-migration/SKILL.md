---
name: gift-polyglot-migration
description: Plan or verify a staged migration from an existing external repository to Gift, including boundary contracts, supported binding generation, and differential acceptance.
---

# gift-polyglot-migration

1. Inventory the existing interface, side effects and failure contract. Identify the execution boundary and the smallest independently verifiable migration slice. Read the [Clean Spec](../../../spec/README.md) and [open gaps](../../../OPEN_GAPS.md) before selecting mechanisms.
2. Consult the [actual CLI](../../../docs/reference/TOOLCHAIN.md) for build, run, and binding support, and the [contracts directory](../../../contracts/README.md) for interchange artifacts. Pin the input and compare real outputs and persistent effects before accepting a slice. Record unresolved ownership or semantic gaps.
3. The [historical migration guide](../../../docs/guides/ROSETTA_STONE_MIGRATION_GUIDE.md) can inform planning. For existing P-1 marker inventories, `python -B .agents/skills/gift-polyglot-migration/scripts/triage_lift_holes.py` reports markers in legacy inputs. Its result only describes those markers. Check the current CLI before relying on historical migration commands.

Use [gift-author](../gift-author/SKILL.md) for new standalone Gift programs. Use [gift-compiler-tcb](../gift-compiler-tcb/SKILL.md) for compiler changes.
