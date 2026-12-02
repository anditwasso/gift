> **Language**: **English** | [简体中文](../../../docs/i18n/zh-CN/.agents/skills/gift-author/SKILL.md)

---
name: gift-author
description: Author, refactor, and validate Gift source, standard-library modules, showcase programs, and diagnostic fixtures against the current Clean Spec and checkout.
---

# gift-author

1. Read the [grammar and formatter specification](../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md), [type and effect semantics](../../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md), [diagnostic registry](../../../spec/machine/diagnostics_v1.json), and [authoring guide](../../../docs/guides/AUTHORING_IDIOMATIC_GIFT.md).
2. Start from a [checked-in showcase](../../../examples/README.md) or a module located by the [standard-library manifest](../../../std/MANIFEST.json). Keep negative fixtures with their owning test suite and assert the intended diagnostic.
3. Use `giftc check <file>` and the relevant tests when the compiler is available. In a static-only environment use `python -B spec/machine/check_clean_spec.py` for specification consistency and report the live source check as pending. See [TRUST_BOUNDARY.md](../../../TRUST_BOUNDARY.md) for certificate semantics.

Compiler or Rust changes belong to [gift-compiler-tcb](../gift-compiler-tcb/SKILL.md). Use [gift-formal-proofs](../gift-formal-proofs/SKILL.md) for Lean. Authoritative templates and fixtures live in [examples/v1_showcase/](../../../examples/README.md) and [spec/](../../../spec/README.md).
