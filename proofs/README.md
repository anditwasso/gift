> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/proofs/README.md)

# Gift Formal Proofs (`proofs/`)

The [`lean4/`](lean4/README.md) project houses all mechanized **Level 1 (L1) abstract formal models** under [`proofs/lean4/Gift/`](lean4/Gift.lean). The live generated catalog of every `.lean` module, theorem count, line count, and pinned axiom audit baseline lives in [THEOREM_INDEX.md](THEOREM_INDEX.md) (regenerated via `just docs-sync` / `python -B scripts/sync_docs.py`).

## Running Live Kernel & Axiom Verification

Use the pinned Lean toolchain recorded in [`lean4/lean-toolchain`](lean4/lean-toolchain):

```sh
just proofs
# Equivalent inside proofs/lean4/:
cd proofs/lean4 && lake build && lake exe axiom-check
```

- **Axiom & Kernel Gate**: [`lean4/Audit/AxiomCheck.lean`](lean4/Audit/AxiomCheck.lean) verifies declarations across active modules allow only standard axioms (`propext`, `Classical.choice`, `Quot.sound`) with zero `sorry` or `admit`.
- **Static Registry Consistency**: `python -B spec/machine/check_clean_spec.py` verifies `spec/machine/proof_registry_v1.json` and `Gift/V1/*.lean` header invariants (`autoImplicit false`). Static checks do **not** substitute for `lake build`.
- **Golden Vectors & Evidence Boundary**: [`lean4/Audit/GoldenVectors.lean`](lean4/Audit/GoldenVectors.lean) and [`crates/gift-tcb-core/tests/gfc3_golden.rs`](../crates/gift-tcb-core/tests/gfc3_golden.rs) test aligned golden vectors across Lean and Rust. See [TRUST_BOUNDARY.md](../TRUST_BOUNDARY.md#3-honest-assurance-matrix-verified-today-vs-tested-vs-open-t0t3) and [OPEN_GAPS.md](../OPEN_GAPS.md) for L1 vs L2/L3 assurance boundaries.

## Acyclic Domain Architecture & Proof Intake Contract

Modules under `proofs/lean4/Gift/` follow a strict acyclic layer order imported at [`lean4/Gift.lean`](lean4/Gift.lean):

- **Layer hierarchy**: `Core` (halting/Rice, MVS-2A, separation logic, Pareto foundations) -> `Frontend` (21-word LL(1), Shannon bounds, Maranget, bidirectional unification) -> `Semantics` (effects, `PersistedCps`, `Decimal`/units, incremental cache) -> `Distributed` (CALM, MPST, structured cancel/DST, CAP/BFT `3f+1`) -> `Security` (TINI/`@ct`, Zone C firewall, ReBAC, capability/time-travel) -> `Wall2` (`GFC1`/`GFC3`, poly-cones, MARCO MUS, CHC) -> `Integration` (16-cell closure & end-to-end fusion), paired with the distilled Clean Spec v1.0 core (`V1`) and mechanical audit gate (`Audit`). Never introduce upward or cyclic imports back into `Core` or `Wall2`.
- **New theorem module requirements**:
  1. Declare `set_option autoImplicit false` (mechanically enforced on `Gift/V1/*.lean` by `check_clean_spec.py`) and explicitly map `Theorem -> Target Model -> Concrete Rust Correspondence` in the module header.
  2. Supply a constructive **non-vacuousness witness** (`example` or satisfiability lemma) whenever a theorem takes nontrivial hypotheses, proving the premises are jointly satisfiable.
  3. Maintain zero `sorry`, `admit`, `native_decide`, `unsafe`, and custom `axiom` declarations (`scripts/verify_lean_zero_sorry.sh`).

Record a theorem's objects, assumptions, scope, and implementation correspondence explicitly. Identify which sources are imported into the Lean model, which external tools generate independent evidence, and which papers contribute a design technique. Use the actual import graph and axiom audit to report kernel dependencies; implementation refinement requires an additional correspondence relation and its own evidence.
