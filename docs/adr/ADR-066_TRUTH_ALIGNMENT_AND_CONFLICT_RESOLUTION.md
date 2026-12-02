> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-066_TRUTH_ALIGNMENT_AND_CONFLICT_RESOLUTION.md)

---
id: ADR-066
status: frozen
cell: I1..I5->O1..O4/Pareto
discipline: Meta/Truth-Alignment
axis: Conflict-Resolution
---

# ADR-066: Repository Truth Alignment, Design Conflict Resolution, and Legacy Asset Disposition

- **Status**: `Accepted (Historical Gen 6 baseline; workspace retirement completed by ADR-070, surface syntax converged by ADR-072 / ADR-074 / ADR-076)`
- **Date**: 2026-11-26 (updated 2026-11-27 for workspace alignment with `ADR-070`/`ADR-072`/`ADR-074`)
- **Scope**: `docs/`, `crates/`, `proofs/lean4/`, `.github/`, `config/`, `BOUNDARY_MANIFEST.json` (historical `legacy/` and `schema/` trees were physically retired under [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md))

## Context

After consolidating the pure Rust and Lean `4.36.0` repository into the main workspace, multiple historical generations of conflicting counts and legacy artifacts coexisted: earlier `v2.0` documentation claims (`12` keywords, `48` LL(1) productions, dual-mode `:` indentation, `9` crates), superseded language drafts, and parallel TypeScript vs. Rust control-plane primitives.

Following a repository-wide line-level audit, the five design-conflict resolutions below were locked and reconciled with the archived constitution ([`docs/archive/README.md`](../archive/README.md#v01-corpus-disposition)) and [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md).

## Design Conflict Resolutions

### Conflict 1: Surface Grammar Baseline (`12+3` / `48` LL(1) / Dual-Mode `:` vs. `14+3+2` / `<=44` LL(1) / Single `{ ... }`)
- **Conflict Source**: Early `v2.0` engineering documents and duplicate Lean drafts claimed `12+3` keywords, `48` LL(1) productions, and dual-mode `{ ... }` / `:` indentation blocks.
- **Verified Implementation Reality**: The live frontend and [`Gift14_Complete44LL1Grammar.lean`](../../proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean) locked `14` global + `3` contextual + `2` loop-only (`19` total) keywords, single `{ ... }` block delimiters, `<-` state transitions, and `<= 44` strict LL(1) productions (`ll1ConflictCount = 0`).
- **Decision**: Treat the executable implementation and machine-checked Lean `4.36.0` proofs as authoritative, remove stale duplicate Lean bridge files, and resolve contradictory counts across generated documentation. Subsequent surface convergence was carried forward by [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md), [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md), and ultimately frozen at **21 keywords** (`17 + 2 + 2`) in [`ADR-076`](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md).

### Conflict 2: Workspace Crate Count and Topology
- **Conflict Source**: Earlier architecture docs listed `9` crates, transitional manifests listed planned crates as shipped, and the initial consolidation briefly retained a twelfth frozen compatibility crate (`gift-author-kernel`).
- **Verified Reality**: At the time of this decision, [`Cargo.toml`](../../Cargo.toml) contained `11` active pure Rust 2024 crates (`gift-numerics`, `gift-codec`, `gift-security`, `gift-verifier`, `gift-ops`, `gift-kernel-checker`, `gift-vm`, `gift-runtime-ledger`, `gift-v1-frontend`, `gift-client-wasm`, `gift-cli`), while `gift-author-kernel`, `schema/`, and `legacy/` were retired under [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) (preserved in read-only Git history).
- **Decision**: Align all workspace documentation strictly to [`Cargo.toml`](../../Cargo.toml) without reporting unshipped splits as live. (The active `v0.2.0` Dual-Wall workspace has since evolved to **27 crates** as recorded in [`ADR-076`](ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md) and [`PROJECT_STATUS.md`](../../PROJECT_STATUS.md).)

### Conflict 3: Legacy TypeScript Assets and Pure Rust Migration Scope
- **Audit Finding**: Legacy TypeScript sources split into (1) language frontend/semantics/doc scripts fully superseded by the pure Rust workspace and Lean `4.36.0` proof suite, and (2) control-plane primitives (`atomic_publish`, `worktree_settle`, `control_plane_rt`, `pitr_gdpr`) ported into the Rust operations crate.
- **Decision**: Maintain a 100% pure Rust and Lean active working tree. Retire the isolated `legacy/` directory under [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) after extracting enduring invariants into [`docs/archive/README.md`](../archive/README.md), and restrict `.github/workflows/` to pure Rust and Lean CI with zero Bun/TypeScript execution.

### Conflict 4: Single-Spine Frontend Boundary (`gift-author-kernel` Retirement)
- **Decision**: Enforce a single active compilation and Wall 2 verification spine. Once all enduring invariants from the frozen compatibility crate `gift-author-kernel` and `schema/` were absorbed into active crates and normative specs, both were physically retired under [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md).

### Conflict 5: Legacy Archive Pruning vs. Lossless Knowledge Compression
- **Decision**: Compress all enduring engineering invariants (7-layer cognitive separation, 6-state model, hard-before-soft method selection, interval uncertainty propagation, quantitative error contracts, workflow bindings, and path hygiene) into archived reference summaries ([`docs/archive/README.md`](../archive/README.md#v01-corpus-disposition)) and prune superseded multi-volume drafts while preserving full history in Git.

## Consequences

1. Active specifications, ADRs, Lean proofs, and [`Cargo.toml`](../../Cargo.toml) share a single verified source of truth with zero cross-document numeric contradictions.
2. Automated SSOT and link checks enforce zero broken active Markdown links and pure-ASCII active repository paths.
3. Retiring `gift-author-kernel`, `schema/`, and `legacy/` eliminated dual-spine drift while preserving complete historical traceability in Git.

## MECE & Normative Cross-References

- **Ten-Domain Industrial Closure**: [`RFC-004: Ten-Domain Industrial Closure`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)
- **Dual-Axis MECE Constitution**: [`RFC-005: Dual-Axis MECE Concept Boundary Constitution`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- **Normative Core Specifications**: [`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md) · [`spec/09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md`](../../spec/09_STAR11_WORKSPACE_AND_EXECUTION_PLAN.md) · [`spec/README.md`](../../spec/README.md)
