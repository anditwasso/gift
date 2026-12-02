> **Language**: **English** | [简体中文](../../../docs/i18n/zh-CN/.agents/skills/gift-polyglot-migration/SKILL.md)

---
name: gift-polyglot-migration
description: Plan or verify a staged migration from an existing external repository to Gift, including boundary contracts, supported binding generation, and differential acceptance.
---

# gift-polyglot-migration

1. Inventory the existing interface, side effects, and failure contract. Read [Clean Spec](../../../spec/README.md), [POLYGLOT_MIGRATION.md](../../../docs/guides/POLYGLOT_MIGRATION.md), and [OPEN_GAPS.md](../../../OPEN_GAPS.md) before selecting mechanisms or claiming semantic equivalence.
2. Consult [CLI_REFERENCE.md](../../../docs/reference/CLI_REFERENCE.md) and [TOOLCHAIN.md](../../../docs/reference/TOOLCHAIN.md) for live `giftc bindgen` (`rust|ts|python|wit`), `giftc eject`, `giftc compat-check`, and `--verify-diff` support, and [contracts/](../../../contracts/README.md) for checked-in interchange artifacts.
3. Keep unprovable dynamic external code isolated behind explicit `port` + `Untrusted<T>` Zone C boundaries rather than faking Zone A verification, checking live CLI flags in [CLI_REFERENCE.md](../../../docs/reference/CLI_REFERENCE.md).

Use [gift-author](../gift-author/SKILL.md) for new standalone Gift programs and [gift-compiler-tcb](../gift-compiler-tcb/SKILL.md) for compiler changes.
