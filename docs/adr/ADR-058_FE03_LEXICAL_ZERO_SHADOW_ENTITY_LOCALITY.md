> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-058_FE03_LEXICAL_ZERO_SHADOW_ENTITY_LOCALITY.md)

---
id: ADR-058
status: frozen
cell: I1->O1,O3/Safety
discipline: Compiler/Modularity
axis: Referential-Locality
---

# ADR-058: `FE-03` Lexical Zero-Field-Shadowing & Entity-Local Mutability

- **Status**: Accepted & Locked
- **Refined Spec**: [SPEC-M3](../archive/README.md#v01-corpus-disposition) · Machine-checked theorems in `proofs/lean4/Gift/Frontend/Gift50_FrontEndLocalityAndContracts.lean`

## Context & Core Conflict

Omitting repetitive `self.` prefixes greatly improves the readability of dense invariants such as `always buyer + seller == total`. However, if parameters or local bindings inside an entity block can shadow field names, or if external functions can mutate shared references arbitrarily, programs suffer silent field shadowing and cross-function aliasing hazards.

## Decision

1. **Lexical Zero-Field-Shadowing (`E-SCOPE-FIELD-SHADOW`)**: Parameter names and local bindings inside an entity block are statically forbidden from colliding with any field name of the enclosing entity.
2. **Entity-Local State Transitions Only**: Only rules owned by the entity may mutate its own fields via `+=`, `-=`, or assignment; external inputs and standalone functions remain referentially transparent values.

## Rejected Alternatives & Minimal Counterexamples

- **Rejected Alternative A (Mandatory `self.` prefix everywhere)**: Adds heavy syntactic repetition across `always`/`keep` domain laws.
- **Rejected Alternative B (Allowing silent field shadowing)**: Minimal counterexample `deposit(buyer: Int) { buyer += 10 }` — intends to update the `buyer` account field, but silently mutates the local parameter instead while leaving ledger state unchanged.

## Pareto Rationale & Honest Boundary

Simultaneously achieves zero `self.` noise, zero silent field shadowing, and zero cross-function alias mutation, lowering cleanly into MVS-2A alias-free ownership (`Gift03`, `Gift50`). Honest trade-off: parameters inside entity transitions must use distinct names (e.g., `delta`, `recv_buyer`).

## Knowledge Graph Edges

- `[refines]` -> [SPEC-M3](../archive/README.md#v01-corpus-disposition)
- `[proves]` -> `proofs/lean4/Gift/Frontend/Gift50_FrontEndLocalityAndContracts.lean`
- `[refines]` -> `crates/gift-v1-frontend/src/unified_direct_lower.rs`

## MECE & Normative Cross-References

- **Normative Namespace & Memory Rules**: [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [`spec/03_MEMORY_CONCURRENCY_AND_ABI_MODEL.md`](../../spec/03_MEMORY_CONCURRENCY_AND_ABI_MODEL.md)
- **MECE Boundary Constitution**: [`RFC-005` §2.1 (Namespace Disjointness) & §5 (MVS-2A Memory Model)](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
