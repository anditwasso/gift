# RFC 0000: <Concise, Descriptive Title>

- **Feature Name**: `<short_snake_case_identifier>`
- **Start Date**: `YYYY-MM-DD`
- **RFC PR**: `https://github.com/sec-platform/gift/pull/0000` (leave placeholder until PR is opened)
- **Tracking Issue**: `https://github.com/sec-platform/gift/issues/0000` (assigned upon acceptance)
- **Status**: `Draft` (`Draft` | `FCP` | `Accepted` | `Implemented` | `Postponed` | `Rejected` | `Superseded`)
- **Affected Surface(s)**: `<P-1 Syntax | Compiler | Wall 2 TCB | Lean 4 Proofs | CLI / LSP | Wire ABI | Governance>`
- **Stability Tier**: `<Frozen | Experimental>` (per [`STABILITY.md`](../STABILITY.md))

## 1. Summary

Provide a concise, factual 1–2 paragraph summary of the proposed change and its observable outcome.

## 2. Motivation and Problem Statement

- What concrete engineering, verification, or ergonomic problem does this RFC solve?
- Why can the problem not be solved cleanly using existing P-1 constructs, standard library modules, or compiler backend passes without changing the surface or architecture?
- What concrete use cases or failure modes motivate this proposal?

## 3. Guide-Level Explanation

Explain the proposal as if documenting it for Gift developers and formal-methods reviewers:

- Introduce any new concepts, syntax, diagnostics, or workflows clearly.
- Provide minimal, valid P-1 code examples showing before-and-after behavior where applicable.
- Explain how this interacts with existing features (such as `always`/`keep`/`never` invariants, `unit` dimensions, `port` boundaries, or `Outcome<T, E>`).

## 4. Reference-Level Specification

Specify the exact technical mechanics with sufficient precision for independent implementation and verification:

- **Lexical and Grammar Changes**: Exact additions or modifications to [`docs/spec/ref/tokens.json`](../docs/spec/ref/tokens.json) and [`docs/spec/ref/grammar.ebnf`](../docs/spec/ref/grammar.ebnf), or explicitly state "None".
- **Static Semantics**: Typing rules, effect/zone rules, scoping, and well-formedness checks.
- **Operational Semantics and Codegen**: Runtime behavior, deterministic execution guarantees, and Rust 2024 (`#![forbid(unsafe_code)]`) lowering impact.
- **Diagnostics**: New or updated error codes and structured `--json` diagnostic contracts.

## 5. P-1 Keyword-Budget and LL(1) Grammar Impact

> **Mandatory Gate 1** — Reference: [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../docs/spec/00_CONSTITUTION_AND_NUMBERS.md), [`docs/spec/ref/tokens.json`](../docs/spec/ref/tokens.json), [`docs/spec/ref/grammar.ebnf`](../docs/spec/ref/grammar.ebnf).

| Metric | Current Baseline (`v0.1.0`) | Proposed Delta | Resulting Total |
| :--- | :--- | :--- | :--- |
| Global reserved keywords | `16` | `+0` | `16` |
| Contextual keywords | `4` (`by`, `within`, `round`, `in`) | `+0` | `4` |
| Loop-domain keywords | `2` (`break`, `continue`) | `+0` | `2` |
| Total P-1 keywords | `22` | `+0` | `22` |
| Forbidden lexemes (`;`, `?.`, `@`, `/*`) | `0` | `+0` | `0` |
| LL(1) grammar conflicts | `0` | `+0` | `0` |

- [ ] **Zero-Overload Preservation**: Confirms no keyword or construct introduces ambiguous semantic overloading.
- [ ] **LL(1) Determinism**: Confirms `python3 scripts/check_ll1_grammar.py` passes with zero FIRST/FOLLOW conflicts.
- [ ] **Edge Boundary `EB-1` Compliance**: Explains why the proposal does not add surface syntax solely to accommodate legacy language or LLM pretraining priors.
- [ ] **Keyword Delta Justification** *(required if any delta is non-zero)*: Provide a formal minimality justification showing why backend absorption or library-level expression is infeasible.

## 6. Wall 2 TCB and Security Boundary Impact

> **Mandatory Gate 2** — Reference: [`BOUNDARY_MANIFEST.json`](../BOUNDARY_MANIFEST.json), [`STABILITY.md`](../STABILITY.md), [`MAINTAINERS.md`](../MAINTAINERS.md).

- **Independent Verifier (`crates/gift-verifier/`) Impact**: State exact changes to dependencies, verification rules, or TCB surface area (or explicitly state "Zero Wall 2 TCB impact").
- **Unsafe Code Policy**: Confirm `#![forbid(unsafe_code)]` remains unbroken across all active workspace crates.
- **Evidence Lattice Integrity**: Confirm the four-tier evidence lattice (`Draft ⊑ Guarded ⊑ Dst ⊑ Proven`) and meet aggregation ($\sqcap$) remain monotonic with zero proof laundering (`E-VER-PROOF-LAUNDERING`).
- **Zone A / B / C Isolation**: Detail any effect on Zone A (`core_m0`), Zone B (`Outcome<T, E>` / CPS orchestration), or Zone C (`port` / `Untrusted<T>` / FFI firewall).
- **Wasm Client Budget**: If `crates/gift-client-wasm/` is affected, confirm the `< 16 KiB` `no_std` size budget is preserved.

Checklist:

- [ ] `crates/gift-verifier/` dependency budget preserved (`BOUNDARY_MANIFEST.json` compliant).
- [ ] `#![forbid(unsafe_code)]` preserved across all crates.
- [ ] Four-tier evidence lattice monotonicity preserved (no proof laundering).
- [ ] Zone A/B/C boundaries preserved; no non-deterministic or external LLM inference enters the compiler or TCB.

## 7. Lean 4 Soundness Obligation

> **Mandatory Gate 3** — Reference: [`proofs/README.md`](../proofs/README.md), [`proofs/lean4/Audit/AxiomCheck.lean`](../proofs/lean4/Audit/AxiomCheck.lean), [`docs/spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](../docs/spec/HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md).

- **Affected Proof Domains / Modules**: List which of the 7 acyclic Lean 4.36.0 domains (`proofs/lean4/Gift/`) require new theorems or updated proofs, or justify why no proof obligations change.
- **Required Soundness Theorems**: State the exact properties to be mechanized (e.g., preservation, progress, non-interference, proof-erasure soundness, or Pareto non-dominance).
- **Decidability Classification**: Classify every new static check as decidable, bounded-heuristic with honest halting (`decide("reason")` / `ResourceLimit`), or outside static decidability.
- **Axiom & Kernel Discipline**: Confirm strict adherence to `0 sorry`, `0 admit`, `0 custom axiom`, and 7-domain DAG acyclicity.

Checklist:

- [ ] Required Lean 4.36.0 theorems and target modules are explicitly identified.
- [ ] 7-domain proof DAG remains acyclic.
- [ ] `0 sorry`, `0 admit`, and `0 custom axiom` verified via `proofs/lean4/Audit/AxiomCheck.lean`.

## 8. Backward-Compatibility and Edition Analysis

> **Mandatory Gate 4** — Reference: [`STABILITY.md`](../STABILITY.md).

- **SemVer Classification**: Identify whether this change is a Patch (`0.1.z`), Minor (`0.y.0`), Major, or Edition-gated change.
- **Source Compatibility**: Will existing valid P-1 `.gift` programs (including all positive examples in `examples/`) continue to compile with identical semantics? If not, document exact breakage.
- **Wire, Certificate, and Tooling Compatibility**: Analyze impact on `GFC1` / `GFI1` encodings, `giftc --json` schemas, LSP capabilities, and host contracts.
- **Deprecation and Migration Path**: Specify deprecation warnings, release-line timeline, and automated migration support in `giftc` (required for any breaking change to frozen or post-`1.0.0` surfaces).

## 9. Drawbacks and Non-Goals

- What are the maintenance, complexity, compile-time, or cognitive costs of accepting this RFC?
- What related capabilities are explicitly out of scope?

## 10. Rationale and Rejected Alternatives

- Why is this design preferable to alternative approaches within the feasible design space?
- Summarize each serious alternative considered and the technical reasons for rejecting it.
- What is the impact of doing nothing?

## 11. Prior Art

Reference relevant prior art from other languages, proof assistants, or verification toolchains (for example, Rust, Lean 4, Dafny, Verus, Koka, or SPARK) and note concrete lessons or differences.

## 12. Unresolved Questions and Future Possibilities

- List open questions that MUST be resolved before FCP/merge.
- List follow-up questions that MAY be deferred to implementation or future RFCs.

## 13. Implementation and Verification Plan

Outline the concrete steps to close the RFC across all layers per [`docs/GOVERNANCE.md`](../docs/GOVERNANCE.md) and [`docs/governance/LOCAL_VERIFICATION_CHECKLIST.md`](../docs/governance/LOCAL_VERIFICATION_CHECKLIST.md):

1. Normative specification updates (`docs/spec/`) and corresponding ADR (`docs/adr/`).
2. Lean 4.36.0 theorem implementation and `AxiomCheck.lean` audit.
3. Rust 2024 compiler/runtime/verifier implementation and conformance tests.
4. Verification across the 5 core static gates (`just gates`), all 8 static gates including legacy audits (`just gates-all`), and full local toolchain checks (`just verify`).
