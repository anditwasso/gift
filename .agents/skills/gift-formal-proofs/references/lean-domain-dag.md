# Lean 4.36.0 Seven-Domain DAG & Honest Boundary Specification

Grounded in `proofs/lean4/Gift.lean`, `proofs/lean4/Audit/AxiomCheck.lean`, `proofs/lean4/Gift/<Domain>/`, and [`docs/architecture/ARCHITECTURE_STANDARD.md`](../../../../docs/architecture/ARCHITECTURE_STANDARD.md) Sections 13–14 (`L1`–`L7` + 10-Pillar Constitution; `scripts/check_ssot.py` `28/28`, `Check 14 / 20 / 23 / 27–28`).

> **Finalized Streamlined Baseline**: **1,434 substantive theorems** (after `-35.6%` streamlining), **68 leaf modules**, **0 `sorry`**, audited under the 3 standard Lean 4 kernel axioms.

## 1. Seven-Domain Ownership & Acyclic Dependency Order

| Domain | Barrel File | Leaf Scope | Allowed Cross-Domain Imports |
|---|---|---|---|
| **1. Core** | `Gift/Core.lean` | Core $\lambda$-Gift soundness, MVS-2A/Perceus ownership, coherence/orphan rules, `SharedKernelIr`, double-buffer arena, variance, logical relations, separation logic, diagonalization, parametricity, linear/session duality, Pareto foundations | None (foundational sink) |
| **2. Frontend** | `Gift/Frontend.lean` | LL(1)/LL(2) grammar, Maranget pattern matrix, bidirectional unification MGU, Omega elaboration, locality contracts, Shannon/surface syntax Pareto | `Core` |
| **3. Semantics** | `Gift/Semantics.lean` | Effect rows/handlers, PersistedCps crash bisimulation, `TotalF64`/Decimal/Dim, RelPlan/RLS, compiler pass simulation, Salsa incremental cache, `gift-vm` ISA/fuel, streaming/cron, DBSP Z-Set, schema lenses, SIMD/undo journal, SSA dominance | `Core` |
| **4. Distributed** | `Gift/Distributed.lean` | CALM/MPST/locks, structured concurrency & DST, liveness/fairness, Escrow CRDT, Quorum/Raft, CAP & BFT $3f+1$, Lamport/vector clocks, Noether frame atomicity | `Core` |
| **5. Security** | `Gift/Security.lean` | IFC/TINI constant-time, supply-chain capability sandbox, Zone C FFI panic firewall, AI policy gate, Zanzibar ReBAC/ZedToken, ObsSafe cardinality, Merkle/BLAKE3/SLSA | `Core` |
| **6. Wall2** | `Gift/Wall2.lean` | Wall 2 `GFC1` kernel, nonlinear PolyCone/interval certs, MARCO MUS, CHC fixed-point/assume-guarantee, Wall 2 Rust-0 evidence lattice, optimizer/LSP soundness, semantic lifting & source maps | `Core` |
| **7. Integration** | `Gift/Integration.lean` | Cross-feature soundness, whole-stack fusion, paradigm seam closure, Grand 16-cell & Pareto master theorems, Rust-0 speed Pareto | `Core`, `Frontend`, `Semantics`, `Distributed`, `Security`, `Wall2` (never imported by any other domain) |

**Umbrella & Axiom Gate**: `proofs/lean4/Gift.lean` imports all 7 domain barrels. `proofs/lean4/Audit/AxiomCheck.lean` audits every declaration under `Gift.*` to enforce:
1. `0` custom `axiom` declarations,
2. `0` `unsafe` definitions,
3. transitive axioms strictly within `{propext, Classical.choice, Quot.sound}`, and
4. declaration cardinality `>= minCheckedDeclarations` (`1700`).

## 2. Honest Boundary Declaration Standard

Every Lean 4 module MUST open with a docblock declaring its exact verification tier so documentation and users never conflate abstract models with verified compiler extraction:

1. **Tier A — Abstract Metatheory**: Mechanizes idealized calculus/algebra properties (e.g., progress, preservation, noninterference, CAP/BFT bounds). Does *not* claim bit-exact Rust compiler equivalence.
2. **Tier B — Mechanized Pass / Kernel Model**: Formalizes an executable Lean model structurally aligned with a named Rust module (e.g., `crates/gift-verifier/src/gfc1_cert.rs` or `crates/gift-vm/src/lib.rs`). Cite the exact Rust file path and note any abstracted invariants.
3. **Tier C — Certified Compilation / Translation Validation**: Reserved strictly for end-to-end mechanized simulation or proof-checked certificate validation where the verified checker directly consumes compiler output.

## 3. De-Vacuousness Checklist

- Provide at least one concrete non-empty inhabitant/witness demonstrating that theorem preconditions are jointly satisfiable.
- Reject theorems whose conclusions hold trivially via contradictory hypotheses or degenerate zero-element domains.
- Keep `<= 3`-line trivial wrapper lemmas minimal; structure proofs around substantive inductive or algebraic steps.
