---
name: gift-author
description: Author, refactor, and validate Gift source, standard-library modules, showcase programs, and diagnostic fixtures against the current Clean Spec and checkout.
---

# gift-author

1. Read the [grammar and formatter specification](../../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md), [type and effect semantics](../../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md), and [diagnostic registry](../../../spec/machine/diagnostics_v1.json).
2. Start from a [checked-in showcase](../../../examples/README.md) or a module located by the [standard-library manifest](../../../std/MANIFEST.json). Keep negative fixtures with their owning test suite and assert the intended diagnostic.
3. Use the repository's `giftc check <file>` path and the relevant tests when the compiler is available. In a static-only environment use `python -B spec/machine/check_clean_spec.py` for specification consistency and report the source check as pending. See [trust boundary](../../../TRUST_BOUNDARY.md) for certificate semantics.

Compiler or Rust changes belong to [gift-compiler-tcb](../gift-compiler-tcb/SKILL.md). Use [gift-formal-proofs](../gift-formal-proofs/SKILL.md) for Lean. The [P-1 reference](references/p1-syntax-cheatsheet.md) and bundled surface checker are historical materials.
