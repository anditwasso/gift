> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md)

# ADR-076: Clean Spec v1.0 21-Word Closure, 27-Crate Dual-Wall Topology, and Dual-Lane Anti-NIH Architecture

- **Status**: `accepted` (`v0.2.0` baseline)
- **Date**: `2026-12-01`
- **Supersedes / Builds On**: [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md), [`ADR-073`](ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md), [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md), [`ADR-075`](ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md)
- **Authoritative Anchors**: [`Clean Spec v1.0`](../../spec/README.md) · [`Cargo.toml`](../../Cargo.toml) · [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) · [`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`](../architecture/ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md) · [`Domain Atlas`](../domains/README.md) · [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)

## 1. Context and Motivation

Early `v0.1` prototypes used an exploratory 11/14-crate layout and a 22-keyword vocabulary while mixing legacy internal naming across frontend drafts and documentation. Once the 128-bit `UpqNode` GPQ-SSA compiler spine, twelve `#![no_std]` domain verification microkernels, and multi-target native/Cranelift industrial backends stabilized, the workspace, language specification, trust boundary, and domain extension model required a single orthogonal convergence under the [Dual-Axis MECE Concept Boundary Constitution (`RFC-005`)](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md).

## 2. Core Architectural Decisions

1. **Frozen Clean Spec v1.0 Surface (`21` Keywords, `17 + 2 + 2`)**:
   - Promote `within` to the 17th global keyword to eliminate LL(1) lookahead ambiguity in `within (...) { ... }` blocks; retain `in`/`by` as 2 contextual keywords and `break`/`continue` as 2 loop-only keywords.
   - Lower rounding modes and domain-specific abstractions into types and standard library modules, yielding `202` expanded grammar productions with **0 LL(1) conflicts**.
   - Consolidate all normative specifications and machine-readable manifests under [`spec/`](../../spec/README.md) and [`spec/machine/`](../../spec/machine/).
2. **27-Crate Dual-Wall Topology (`Wall 1 ⊥ Wall 2`) and 3-Binary Split**:
   - **Wall 1 (`12` Crates)**: `crates/gift-{ir,syntax,typeck,mem,effect,verify,codegen,runtime,lsp,ops-core}` and `bin/{giftc,gift-ops}`. Industrial dependencies (Cranelift, `wasm-encoder`/`wasmparser`, `egg`, `blake3`, `clap`, `miette`, `lsp-types`, `serde`, `toml`) are gated behind explicit Cargo features under the 4-tier Anti-NIH wheel quarantine, while preserving a `--no-default-features` zero-third-party bootstrap path.
   - **Wall 2 (`15` Crates, Wall-2 hard security invariants)**: `crates/gift-tcb-core` (out-degree `0`), `12` domain microkernels `tcb/gift-mk-*`, `tcb/gift-verdict-mux`, and `bin/gift-verifier` enforce strictly `0` external dependencies, `#![no_std]` across all 14 Wall 2 library crates, `#![forbid(unsafe_code)]` across all 27 crate roots, and `0` inline tests in `src/` (zero arbitrary LOC/SLOC caps).
   - **3-Binary Responsibility Split**: `giftc` (compile, check, format, LSP/MCP), `gift-verifier` (physically independent Wall 2 certificate and differential checker), and `gift-ops` (deployment, compliance, and operational tooling), mechanically enforced by the [workspace DAG checker](../../scripts/check_star11_dag.py) (`just dag`) and [`scripts/check_tcb_sloc.py`](../../scripts/check_tcb_sloc.py) (`just sloc`).
3. **Zero-Keyword 10-Industry Domain Closure**:
   - All ten vertical industry architectures (`D01`–`D10`) compose directly over the frozen 21-word core, `std.*` modules, and Zone A/B/C boundaries without adding global keywords or expanding Wall 2 TCB surface, cataloged in the [Domain Atlas](../domains/README.md) and [`RFC-004`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md).
4. **Unified Proof Tiers (`T0`–`T3`) and Honest Gap Ledger**:
   - Proof claims follow the unified `T0`–`T3` hierarchy defined in [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) and [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md): 96 Lean 4 modules (`0 sorry`, `0` custom axioms) establish abstract soundness, while `gift-verifier` Gate 1 and `--verify-diff` provide the active mechanical check path.
   - Unclosed work—including end-to-end source-to-GFC3 lowering, Gate 2–4 wiring, Stage-2 self-hosting, and durable `gift-ops` persistence—is tracked transparently in [`OPEN_GAPS.md`](../../OPEN_GAPS.md).
5. **Five-Plane SSOT & Diátaxis Alignment**:
   - Documentation ownership, machine-projected workspace facts, and Diátaxis navigation are governed by [`ADR-077`](ADR-077_FIVE_PLANE_SSOT_DOCUMENTATION_ARCHITECTURE.md) and [`DOCS_ARCHITECTURE.md`](../governance/DOCS_ARCHITECTURE.md).

## 3. Consequences and Enforcement Gates

- Any commit that reintroduces retired `v0.1` naming, weakens the Wall 2 zero-external-dependency boundary, violates MECE concept-boundary ownership, or overclaims unclosed capabilities is rejected by [`scripts/verify_v02_world_standard.py`](../../scripts/verify_v02_world_standard.py), `just dag`, `just sloc`, `just spec-check`, and `just docs-check`.
