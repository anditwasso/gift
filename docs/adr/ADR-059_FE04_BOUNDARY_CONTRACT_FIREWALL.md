> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-059_FE04_BOUNDARY_CONTRACT_FIREWALL.md)

---
id: ADR-059
status: frozen
cell: I1,I5->O1,O4/Safety+Pareto
discipline: Verification/TypeTheory
axis: Soundness-Honesty
---

# ADR-059: `FE-04` Boundary Contract Firewall & Zero-Annotation Private Inference

- **Status**: Accepted & Locked
- **Refined Spec**: [SPEC-M4](../archive/README.md#v01-corpus-disposition) · Machine-checked theorems in `proofs/lean4/Gift/Frontend/Gift32_BidirectionalUnificationMgu.lean` and `proofs/lean4/Gift/Frontend/Gift50_FrontEndLocalityAndContracts.lean`

## Context & Core Conflict

Unbounded whole-program Hindley–Milner inference suffers two severe engineering drawbacks: minor edits inside private helpers cause type-error locations to drift across distant call sites, and cross-module signature instability invalidates incremental compilation early-cutoff caches (`sig_hash`). Conversely, forcing full explicit annotations on every private helper degrades conciseness.

## Decision

Establish an asymmetric **Boundary Contract Firewall**:
1. **Explicit Contracts Required at Public & Port Boundaries (`E-TYPE-BOUNDARY-SIGNATURE-REQUIRED`)**: All `port` signatures and exported public transitions/functions must declare explicit parameter types and non-unit return types.
2. **Zero-Annotation Private Rules**: Private internal helpers run Rank-1 Hindley–Milner + bidirectional inference under deterministic complexity budgets while statically rejecting polymorphic recursion (`E-TYP-POLY-RECURSION`).

## Rejected Alternatives & Minimal Counterexamples

- **Rejected Alternative A (Omitting signatures on exported items)**: Downstream modules become coupled to private bodies, widening error-reporting blast radius across module boundaries and causing full-workspace recompilation cascades on every edit.
- **Rejected Alternative B (Requiring full type and bitwidth annotations on all helpers)**: Inflates helper boilerplate and degrades readability and token efficiency.

## Pareto Rationale & Honest Boundary

`Gift50` (bridging `Gift32` MGU) locks cross-boundary error radius to `1`, combining sub-50 ms incremental cache cutoffs with concise private helpers. Honest boundary (`HB-01`): polymorphic recursion is rejected statically because it cannot close under bounded monomorphization.

## Knowledge Graph Edges

- `[refines]` -> [SPEC-M4](../archive/README.md#v01-corpus-disposition)
- `[proves]` -> `proofs/lean4/Gift/Frontend/Gift50_FrontEndLocalityAndContracts.lean`
- `[depends_on]` -> `proofs/lean4/Gift/Frontend/Gift32_BidirectionalUnificationMgu.lean`

## MECE & Normative Cross-References

- **Normative Type & Inference Spec**: [`spec/01_FORMAL_TYPE_AND_EFFECT_SYSTEM.md`](../../spec/01_FORMAL_TYPE_AND_EFFECT_SYSTEM.md) · [`spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`](../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md)
- **MECE Boundary Constitution**: [`RFC-005` §3 (Type System, `CapVec5` & `JPI_5` Principal Inference)](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
