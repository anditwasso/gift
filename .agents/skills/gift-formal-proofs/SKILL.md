---
name: gift-formal-proofs
description: Author, refactor, or audit mechanized Lean proofs in the Gift repository, including production theorem registration and the axiom audit.
---

# gift-formal-proofs

1. Read the [Lean project](../../../proofs/lean4/README.md), [theorem index](../../../proofs/THEOREM_INDEX.md), [verification & 16-cell proof matrix](../../../docs/concepts/VERIFICATION_AND_PROOF_MATRIX.md), [module entry](../../../proofs/lean4/Gift.lean), and [axiom audit](../../../proofs/lean4/Audit/AxiomCheck.lean). Follow module ownership and imports, keep theorem assumptions explicit (`autoImplicit false` for `Gift/V1/*`), and permit zero `sorry`, zero `admit`, and standard axioms only.
2. Update proof imports, [AxiomCheck](../../../proofs/lean4/Audit/AxiomCheck.lean), [proof registry](../../../spec/machine/proof_registry_v1.json), and regenerate `proofs/THEOREM_INDEX.md` via `just docs-sync` when modules or counts change. Update [golden vectors](../../../proofs/lean4/Audit/GoldenVectors.lean) when affected contracts include them.
3. Run `python -B spec/machine/check_clean_spec.py` for static registry consistency and `just proofs` (`lake build && lake exe axiom-check`) for live Lean kernel verification, reporting both results separately.

Use [gift-compiler-tcb](../gift-compiler-tcb/SKILL.md) for Rust or runtime claims; follow [proofs/lean4/README.md](../../../proofs/lean4/README.md) for module layout and axiom conventions.
