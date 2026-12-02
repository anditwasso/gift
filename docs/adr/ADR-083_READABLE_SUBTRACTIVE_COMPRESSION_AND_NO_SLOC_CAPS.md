> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-083_READABLE_SUBTRACTIVE_COMPRESSION_AND_NO_SLOC_CAPS.md)

---
id: ADR-083
title: "Readable Subtractive Compression and Permanent Abolition of Arbitrary File/SLOC Caps"
status: accepted
date: 2026-12-03
generation: "Gen 6"
spec_domain: "Engineering-Standards/Code-Quality/Wall2-TCB"
supersedes: []
superseded_by: []
depends_on:
  - ADR-065
  - ADR-075
  - ADR-077
  - ADR-078
---

# ADR-083: Readable Subtractive Compression and Permanent Abolition of Arbitrary File/SLOC Caps

- **Status**: `Accepted`
- **Date**: 2026-12-03
- **Decision Scope**: [`scripts/check_tcb_sloc.py`](../../scripts/check_tcb_sloc.py), [`scripts/check_professionalism_and_hygiene.py`](../../scripts/check_professionalism_and_hygiene.py), [`docs/architecture/BOOTSTRAP_AND_TRUST_BOUNDARY_STRATEGY.md`](../architecture/BOOTSTRAP_AND_TRUST_BOUNDARY_STRATEGY.md)
- **Preceding Lineage**: Builds on [`ADR-065`](ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md) (Three-Zone isolation), [`ADR-075`](ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md) (Three-Zone Rust-0 spine), [`ADR-077`](ADR-077_FIVE_PLANE_SSOT_DOCUMENTATION_ARCHITECTURE.md) (Five-Plane SSOT documentation), and [`ADR-078`](ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md) (permanent Rust compiler and Wall-2 trust boundary).

## 1. Context and Problem

Legacy engineering guidelines in earlier stages of the repository enforced arbitrary per-file line limits (such as 350-line or 500-line hard split caps) and blocking SLOC ceilings. Under Goodhart's Law, treating raw line count as a hard compliance target degrades software quality rather than improving auditability:

1. **Artificial fragmentation**: Forcing cohesive state machines, parsers, or proof modules to split at an arbitrary line boundary scatters tightly coupled invariants across multiple files, breaks local reasoning, and widens internal `pub(crate)` visibility surfaces.
2. **Synthetic abstraction layers**: Mechanical compliance with line caps incentivizes pass-through wrapper types, boilerplate re-export shims, and contrived helper files that increase cognitive load while leaving true algorithmic complexity unchanged.
3. **Formatting-cramping pathologies**: Punitive SLOC caps encourage collapsing multi-line `match` arms, struct initializers, or Lean 4 `cases` branches onto dense single lines. That practice destroys human auditability and diff clarity to game a mechanical counter.

## 2. Decision

### 2.1 Permanent Abolition of Arbitrary File and SLOC Caps

All legacy arbitrary per-file line-count caps (including 350-line and 500-line hard split rules) and all blocking SLOC ceilings across Wall-1 compiler crates, runtime/LSP crates, Lean 4 proof modules, and documentation are **permanently abolished**.

- Codebase health MUST NOT be gated on arbitrary per-file line counts.
- Production SLOC and test SLOC reported by [`scripts/check_tcb_sloc.py`](../../scripts/check_tcb_sloc.py) are permanently designated as **non-blocking advisory audit metrics**, measured strictly *after* canonical formatting (`cargo fmt --all -- --check`).

### 2.2 Readable Subtractive Compression Standard

Gift adopts **Readable Subtractive Compression** as its permanent code and proof simplification standard:

1. **Cohesion-driven decomposition only**: A module MUST be split only when it is a genuine multi-responsibility monolith with distinct, cohesive domain boundaries—never to satisfy an arbitrary line threshold or to artificially partition files for parallel editing.
2. **True subtractive simplification**: Reducing code volume and cognitive load MUST come strictly from eliminating duplication, table-driven dispatch, shared helpers, dead-code or dead-lemma pruning, and algebraic or tactic simplification. Contributors MUST NOT game line counts by flattening readability, compressing control flow onto single lines, or omitting meaningful structure.
3. **Canonical formatting and column discipline**:
   - Every Rust source file MUST pass `cargo fmt --all -- --check` with the canonical 100-column line width.
   - Every Lean 4 proof module MUST maintain idiomatic multi-line indentation with single lines strictly `<= 100` characters, placing each `| branch =>` arm on its own indented line whenever multiple branches or non-trivial terms appear, while preserving all public theorem, lemma, and definition signatures verbatim.

### 2.3 Preserved Wall-2 TCB Hard Security Invariants

Abolishing arbitrary SLOC caps MUST NOT be conflated with relaxing trust-boundary security guarantees. All hard security invariants for the 15 Wall-2 TCB crates (`crates/gift-tcb-core`, `tcb/gift-verdict-mux`, the 12 micro-kernel crates under `tcb/gift-mk-*`, and `bin/gift-verifier`) remain **permanently mandatory and blocking**:

| Dimension | Policy Class | Normative Requirement |
| :--- | :--- | :--- |
| Per-file 350/500-line split rules | **Abolished** | Permanently removed; split only on genuine cohesion boundaries. |
| Production / test SLOC counts | **Advisory Only** | Reported post-`rustfmt` for audit visibility; never blocks CI. |
| `#![no_std]` on Wall-2 library crates | **Hard Invariant** | Mandatory on all 14 Wall-2 library crates (`gift-verifier` is the CLI binary). |
| `#![forbid(unsafe_code)]` | **Hard Invariant** | Mandatory in every Wall-2 crate root (`src/lib.rs` / `src/main.rs`). |
| Zero external dependencies | **Hard Invariant** | Wall-2 `[dependencies]` MUST contain zero third-party crates (local workspace `gift-*` crates only). |
| Physical test/code separation | **Hard Invariant** | Zero inline `#[cfg(test)]` modules inside `src/`; tests live strictly under `tests/`. |
| Zero panic paths in Wall-2 production code | **Hard Invariant** | Zero `unwrap()`, `expect()`, or `panic!()` in Wall-2 production verification paths; fail-closed structured verdicts only. |
| Isolated micro-kernel topology | **Hard Invariant** | Exactly 12 independent micro-kernel crates under `tcb/gift-mk-*`. |

## 3. Enforcement and Verification Gates

This decision is mechanically enforced by the repository's existing quality gates without introducing any arbitrary line-count blocker:

1. **Wall-2 Security & Advisory SLOC Gate**: [`scripts/check_tcb_sloc.py`](../../scripts/check_tcb_sloc.py) enforces `#![no_std]`, `#![forbid(unsafe_code)]`, zero external dependencies, and the 12 micro-kernel count as blocking checks, while reporting post-`rustfmt` SLOC strictly as advisory telemetry.
2. **Test/Code Separation & Hygiene Gate**: [`scripts/check_professionalism_and_hygiene.py`](../../scripts/check_professionalism_and_hygiene.py) enforces physical `src/` vs. `tests/` separation (`TEST-SEP`), rustdoc API hygiene (`RUSTDOC-API`), and neutral technical prose (`PROF-JARGON`).
3. **Formatting & Proof Kernel Gates**: `cargo fmt --all -- --check` enforces canonical Rust layout; Lean 4 CI enforces `<= 100`-character readable proofs with zero `sorry`, zero `admit`, zero custom `axiom`, and zero `native_decide`.

## 4. Consequences and Trade-Offs

- **Preserved local reasoning**: Cohesive compiler passes, wire-format decoders, and formal proofs stay together in self-contained modules instead of being fractured across arbitrary file boundaries.
- **Audit-grade diffs**: Eliminating line-count gaming guarantees that refactoring commits reduce real complexity (duplication, branching depth, and state coupling) rather than compacting whitespace.
- **Guardrail against monolith drift**: Without a mechanical line ceiling, code review MUST evaluate module boundaries by responsibility cohesion, dependency fan-out, and cyclomatic/cognitive complexity, splitting modules promptly whenever distinct domain responsibilities emerge.
