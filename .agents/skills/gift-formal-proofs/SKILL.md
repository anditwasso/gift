---
name: gift-formal-proofs
description: Author, refactor, or audit mechanized Lean proofs in the Gift repository, including production theorem registration and the axiom audit.
---

# gift-formal-proofs

1. Read the [Lean project](../../../proofs/lean4/README.md), [module entry](../../../proofs/lean4/Gift.lean), and [axiom audit](../../../proofs/lean4/Audit/AxiomCheck.lean). Follow module ownership and imports, keep theorem assumptions explicit, and avoid proof holes or custom axioms.
2. Update the relevant proof imports, audit and [proof registry](../../../spec/machine/proof_registry_v1.json) with the change. Update [golden vectors](../../../proofs/lean4/Audit/GoldenVectors.lean) when the affected contract includes them.
3. Run `python -B spec/machine/check_clean_spec.py` for static registry and source consistency. Use the pinned `lake build` and `lake exe axiom-check` commands for kernel and axiom evidence, and state their actual results separately.

Use [gift-compiler-tcb](../gift-compiler-tcb/SKILL.md) for Rust or a runtime claim. The bundled Lean scan is supplementary and uses its own enumeration and theorem counting conventions.
