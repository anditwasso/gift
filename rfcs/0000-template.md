> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/rfcs/0000-template.md)

# RFC 0000: <Concise, Descriptive Title>

- **Feature Name**: `<short_snake_case_identifier>`
- **Start Date**: `YYYY-MM-DD`
- **RFC PR**: `https://github.com/sec-platform/gift/pull/0000`
- **Tracking Issue**: `https://github.com/sec-platform/gift/issues/0000`
- **Status**: `Draft` (`Draft` | `FCP` | `Accepted` | `Implemented` | `Postponed` | `Rejected` | `Superseded`)
- **Affected Surface(s)**: `<Clean Spec Grammar | Compiler IR | Wall 2 TCB | Lean 4 Proofs | CLI / LSP | Wire ABI | Governance>`
- **Stability Tier**: `<Frozen | Experimental>` (per [`STABILITY.md`](../STABILITY.md))

## 1. Summary

Provide a concise 1–2 paragraph summary of the proposed change and its observable outcome.

## 2. Motivation and Problem Statement

- What concrete engineering, verification, or ergonomic problem does this RFC solve?
- Why can the problem not be solved cleanly using existing Clean Spec constructs, standard library modules, or backend passes without changing frozen surfaces?
- What concrete use cases or failure modes motivate this proposal?

## 3. Guide-Level Explanation

Explain the proposal clearly with minimal valid Gift examples showing before-and-after behavior and interaction with `always`/`keep`/`never`, `unit` dimensions, `port` boundaries, or `Outcome4`.

## 4. Reference-Level Specification

- **Lexical & Grammar Changes**: Exact deltas to [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) and [`spec/machine/grammar_21word.ebnf`](../spec/machine/grammar_21word.ebnf), or explicitly state "None".
- **Static Semantics & IR**: Typing, effect/zone, MVS-2A memory rules, or `UpqNode` IR changes ([`spec/machine/upq_spine_v1.json`](../spec/machine/upq_spine_v1.json)).
- **Codegen & Runtime Behavior**: Direct emitter, Cranelift, Rust-0, and `UpqVm` execution impact.
- **Diagnostics**: Additions or updates in [`spec/machine/diagnostics_v1.json`](../spec/machine/diagnostics_v1.json).

## 5. Clean Spec Keyword-Budget and LL(1) Grammar Impact

> **Mandatory Gate 1** — Reference: [`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../spec/00_CONSTITUTION_AND_BOUNDARIES.md), [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md), [`spec/machine/grammar_21word.ebnf`](../spec/machine/grammar_21word.ebnf).

| Metric | Current Baseline (`v0.2.0`) | Proposed Delta | Resulting Total |
| :--- | :--- | :--- | :--- |
| Global reserved keywords | `17` | `+0` | `17` |
| Contextual keywords | `2` (`in`, `by`) | `+0` | `2` |
| Loop-only keywords | `2` (`break`, `continue`) | `+0` | `2` |
| Total Clean Spec v1.0 keywords | `21` | `+0` | `21` |
| Forbidden lexemes (`;`, `?.`, `@`, `/*`) | `0` | `+0` | `0` |
| LL(1) grammar conflicts | `0` | `+0` | `0` |

- [ ] Confirms `python -B spec/machine/check_clean_spec.py` and `just spec-check` pass with zero LL(1) conflicts.
- [ ] Justifies any non-zero syntax delta against orthogonal absorption.

## 6. Wall 2 TCB and Security Boundary Impact

> **Mandatory Gate 2** — Reference: [`TRUST_BOUNDARY.md`](../TRUST_BOUNDARY.md), [`BOUNDARY_MANIFEST.json`](../BOUNDARY_MANIFEST.json), [`STABILITY.md`](../STABILITY.md).

- **Isolated TCB (`crates/gift-tcb-core/`, `tcb/`, `bin/gift-verifier/`) Impact**: State exact changes to verification rules, microkernels, or SLOC headroom (or explicitly state "Zero Wall 2 TCB impact").
- **Unsafe & Dependency Policy**: Confirm `#![forbid(unsafe_code)]` across all 27 crates and `0` third-party crates on Wall 2 (`just dag`, `just sloc`).
- **Evidence Lattice & Zone Isolation**: Confirm `Trust ⊑ Dst ⊑ Proven` monotonicity (`crates/gift-tcb-core::EvidenceLevel`) and Zone A/B/C isolation.

- [ ] `crates/gift-tcb-core/`, `tcb/`, and `bin/gift-verifier/` SLOC budgets and zero-external-dep isolation preserved.
- [ ] `#![forbid(unsafe_code)]` preserved across all crates.
- [ ] Zone A/B/C isolation preserved; no ambient I/O or nondeterministic state enters pure verification paths.

## 7. Lean 4 Soundness Obligation

> **Mandatory Gate 3** — Reference: [`proofs/README.md`](../proofs/README.md), [`proofs/lean4/Audit/AxiomCheck.lean`](../proofs/lean4/Audit/AxiomCheck.lean), [`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../spec/06_VERIFICATION_AND_WALL2_TCB.md).

- **Affected Lean Domains / Modules**: Identify affected domain(s) under `proofs/lean4/Gift/` and update [`spec/machine/proof_registry_v1.json`](../spec/machine/proof_registry_v1.json).
- **Decidability Classification**: Classify static checks as decidable, fuel-bounded with honest halting (`decide`), or outside static decidability.

- [ ] Required Lean 4.36.0 theorems identified and registered.
- [ ] `0 sorry`, `0 admit`, and standard axioms only verified via `just proofs`.

## 8. Backward-Compatibility and Edition Analysis

> **Mandatory Gate 4** — Reference: [`STABILITY.md`](../STABILITY.md), [`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`](../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md).

- **SemVer & Edition Classification**: Patch (`0.2.z`), Minor (`0.y.0`), Major, or Edition-gated change.
- **Wire & Tooling Compatibility**: Impact on `GFC3-v1`, `GFI2`, `GFTSPAN1`, `GFABI1`, `GFTREC01`, `giftc`, `gift-verifier`, `gift-ops`, LSP/MCP.
- **Deprecation & Migration**: Warnings and `giftc fix` migration plan if breaking.
- **Rollout and recovery**: Identify affected consumers, data and compatibility fixtures. Specify the rollout signal, rollback trigger, and evidence that the prior state and interfaces remain usable after rollback.

## 9. Drawbacks, Alternatives, and Prior Art

- Maintenance, complexity, compile-time, or cognitive tradeoffs.
- Serious alternatives considered and why they were rejected.
- Relevant prior art (Rust, Lean 4, Dafny, Verus, Koka, SPARK, etc.).

## 10. Unresolved Questions and Implementation Plan

- Open questions to resolve before FCP.
- Name the actual consumer, the positive and negative acceptance cases, and the observable evidence needed for closure. Where deployment is part of the claim, state the production feedback and observation window.
- Concrete closure steps across [`spec/`](../spec/README.md), [`docs/adr/`](../docs/adr/README.md), `proofs/lean4/`, Rust crates, [`PROJECT_STATUS.md`](../PROJECT_STATUS.md), [`OPEN_GAPS.md`](../OPEN_GAPS.md), `just docs-sync`, and `just gates`.
