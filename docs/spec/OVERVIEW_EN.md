---
id: SPEC-OVERVIEW-EN
spec_id: SPEC-OVERVIEW-EN
title: "Gift 0.1.0 English Specification & Architecture Overview"
status: active
version: 0.1.0
canonical_owner: docs/spec/OVERVIEW_EN.md
cell: I1..I5->O4/English-Overview
discipline: Meta/Information-Org
axis: Canonical-Overview-EN
owns_goals: []
covers_goals: []
---

# Gift 0.1.0 — English Specification & Architecture Overview

> **Document Class**: Layer 2 Canonical Overview (English Entry) | **Version**: `0.1.0` | **License**: `MPL-2.0` / `CC-BY-4.0`

## 1. Design Philosophy: Selective Control

Gift is built around **Selective Control**: humans declare only irreducible domain intent (types, state invariants via `always`/`keep`/`never`, capability boundaries via `port`, and explicit unresolved decisions via `decide("...")`), while the compiler automates mechanical plumbing (MVS-2A borrow inference, effect evidence passing, deterministic simulation, and proof-erased Rust-0 emission).

## 2. Frozen P-1 22-Keyword LL(1) Surface

The surface grammar (`docs/spec/ref/tokens.json` and `docs/spec/ref/grammar.ebnf`) is closed with **0 LL(1) conflicts**, **150 productions**, **73 unique terminals**, and **22 keywords** (`16` global + `4` contextual + `2` loop-domain):

* **Global (16)**: `type`, `fn`, `port`, `unit`, `bind`, `always`, `keep`, `never`, `when`, `else`, `check`, `match`, `for`, `decide`, `true`, `false`
* **Contextual (4)**: `in`, `by`, `within`, `round`
* **Loop-Domain (2)**: `break`, `continue`

Forbidden surface constructs (rejected in the lexer/CST with bounded `MAX_PARSE_DEPTH = 128` and 16 MiB input cap): `;`, `/* */`, `@`, `?.`, Trojan Source Bidi controls, chained comparisons, and Zone A raw floating-point literals.

## 3. Three-Zone Architecture & Four-Tier Evidence Lattice

| Zone | Role | Mandatory Minimum Evidence | Runtime Properties |
| :--- | :--- | :--- | :--- |
| **Zone A** | Pure deterministic domain core (`unit`, `always`, `keep`, `never`) | `Proven` | `#![forbid(unsafe_code)]`, zero heap allocation, bounded stack (`<= 16 KiB`), total termination |
| **Zone B** | Stateful orchestration, algebraic effects, sagas, retries | `Dst` | Deterministic simulation (`GFTREC01`), idempotent recovery (`Outcome<T, E>` 4-state lattice) |
| **Zone C** | External host FFI, HTTP/SQL/KMS adapters (`port`) | `Guarded` | Typed `HostPortAdapter`, `Untrusted<T>` (`IngressTainted<T>` -> `VerifiedIngress<T>`), `panic = "unwind"` firewall |

Evidence levels form a strict total order: `Draft ⊑ Guarded ⊑ Dst ⊑ Proven`. Proof laundering is forbidden.

## 4. Four-Stage Closed-Loop Engineering Workflow

Unlike open-loop software workflows where requirements drift from code and incidents only trigger ad-hoc hotfixes, Gift enforces a continuous four-stage loop (normative spec: [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](./CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md)):

1. **Intent & Constraint Rules** (`giftc spec-trace`): Trace requirements (`@req(...)`) to executable `always`/`keep`/`never` invariants and explicit `decide` holes.
2. **Deterministic Guarantees & Evidence Gate** (`giftc check`, `giftc evidence-gate`, `gift-verifier`): Verify types, effects, MVS-2A ownership, Wall 2 AST/GFC1 contracts, and DST invariants.
3. **Zone-Isolated Implementation** (`giftc build`, `giftc lift-repo`, 6 executable `.agents/skills/`): Emit proof-erased Rust-0 for Zone A/B and typed host adapters for Zone C.
4. **Runtime Feedback -> Constraint Patch** (`giftc feedback-ingest`): Convert production replay traces (`GFTREC01`), shadow divergences (`compare-repo`), contract drift, or rollbacks into minimal `.gift` regression tests, candidate `always`/`never` patches, and `decide("INCIDENT-...")` review holes feeding directly back into Stage 1.

## 5. Honest Verification Boundaries

* **Lean 4.36.0 Proof Suite**: `proofs/lean4/` contains **68** leaf modules (**1,923** theorems, `0 sorry`, `0` custom axioms, 7-domain acyclic DAG) plus mechanical golden test vectors (`proofs/lean4/Audit/GoldenVectors.lean` <-> `tests/conformance/lean_rust_golden_vectors.json` <-> `crates/gift-vm/tests/lean_golden_parity_e2e.rs`). Abstract metatheory modules are explicitly distinguished from mechanically extracted certified compilation.
* **Canonical Machine Registries**: Authoritative counts and schemas live in `docs/spec/ref/` (`tokens.json`, `grammar.ebnf`, `diagnostics.json`, `wire_formats.schema.json`, `stdlib.sig`) and `docs/generated/SSOT_METRICS_SNAPSHOT.md`.

## 知识图谱关联边

- `->` [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](./CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md)
- `->` [`00_CONSTITUTION_AND_NUMBERS.md`](./00_CONSTITUTION_AND_NUMBERS.md)
- `->` [`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](./HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md)
- `->` [`../guides/QUICKSTART_EN.md`](../guides/QUICKSTART_EN.md)
