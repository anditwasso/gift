> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md)

---
id: ADR-063
status: frozen
superseded_in_surface_by: ADR-072, ADR-074
cell: I1,I5->O1,O4/Pareto
discipline: PL/Frontend-Paradigm
axis: Paradigm-Closure
---

# ADR-063: 4×4 Closed-Loop Proof Charter, Pure Value Methods + Unique `<-` Transitions, and `Never` Early-Exit Unification

- **Status**: Accepted & Locked (surface syntax further refined and converged by [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)/[`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md), `superseded_in_surface_by: ADR-072, ADR-074`)
- **Refines**: [Core Constitution](../archive/README.md#v01-corpus-disposition) · [SPEC-M2](../archive/README.md#v01-corpus-disposition) · [SPEC-M3](../archive/README.md#v01-corpus-disposition) · [SPEC-M4](../archive/README.md#v01-corpus-disposition)

## Context & Core Conflict
Self-hosting trials implementing the Wall-2 TCB verifier and `LeaseManager`/`ImpactGraph` BFS exposed a "half-functional / half-imperative" paradigm seam conflict in the surface syntax: local accumulators inside pure-function `for` loops, nested early exits, visual inconsistency between mutating collection methods like `.insert()` and `<-`, and unaligned boundaries for statement-level `when` without `else`.

## Decision (Single-Axiom Seam Closure)
1. **4 Hops × 4 Axioms (16-Cell / `G-01..G-20`) Closed Proof Charter**: The 4 irreducible phase transitions `Intent -> Source -> Syntax Tree -> Semantic Kernel -> Physical Execution` crossed with `{Uniqueness, Fidelity, Completeness, Optimality}` uniquely derive all 20 proof goals.
2. **Pure Value Methods + Unique `<-` Transition + Perceus In-Place Reuse**: Eliminate mutating methods language-wide (every `a.f(b)` is 100% pure value semantics with zero side effects); state transitions (including entity fields and bounded `for`-loop local slots inside pure functions) exclusively use `<-`/`+=`/`-=` (e.g., `visited <- visited.with(next)`), lowered by MVS-2a + Perceus to zero-copy in-place updates whenever reference count equals 1.
3. **`Never`($\bot$) and `()`($\top$) Unified Control Flow**: `check cond else { e }` mandates $e : \text{Never}$ (including `Err(...)?` and `break` inside bounded `for` loops); statement-level `when cond { ... }` omitting `else` is legal if and only if the branch type is `()` or `Never`.
4. **Single-Style `{ ... }` Blocks and Bracket Map Literal `[:]`**: Remove dual-mode `:` indentation blocks, achieving strict LL(1) orthogonality with parenthesized named construction `Vault(k: v)`.

## Knowledge Graph Edges
- `[refines]` $\to$ [SPEC-M2 Syntax & CST Layer](../archive/README.md#v01-corpus-disposition)
- `[proves]` $\to$ `proofs/lean4/Gift/Frontend/Gift51_FinalFrontendSyntaxProof.lean`

## MECE & Normative Cross-References

- **Current Frozen 21-Word Surface & Grammar**: [`../../llms-spec.txt`](../../llms-spec.txt) · [`../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md)
- **Unified Proof Tiers (`T0`–`T3`) & 16-Cell Closure**: [`../concepts/VERIFICATION_AND_PROOF_MATRIX.md`](../concepts/VERIFICATION_AND_PROOF_MATRIX.md) · [`../../spec/06_VERIFICATION_AND_WALL2_TCB.md`](../../spec/06_VERIFICATION_AND_WALL2_TCB.md)
- **MECE Concept Boundary Constitution**: [`../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
