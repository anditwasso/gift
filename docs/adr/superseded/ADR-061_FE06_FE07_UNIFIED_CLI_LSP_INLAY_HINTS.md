> **Language**: **English** | [简体中文](../../i18n/zh-CN/docs/adr/superseded/ADR-061_FE06_FE07_UNIFIED_CLI_LSP_INLAY_HINTS.md)

---
id: ADR-061
status: superseded
cell: I1,I5->O1,O4/Liveness+Pareto
discipline: Toolchain/Systems-UX
axis: Zero-Drift-Projection
---

> **Status Update (`ADR-068` superseded half of Decision 1)**: This ADR demoted the legacy 30-keyword IR to a `--legacy-ir` compatibility flag;
> `ADR-068` subsequently **removed** both that flag and the entire 30-keyword surface (sole rejection code `E-MIG-LEGACY-SURFACE-REMOVED`).
> This file preserves the original decision text as a historical record; current normative status is governed by [`ADR-072`](../ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)/[`ADR-074`](../ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) and [`SPEC-M5`](../../archive/README.md#v01-corpus-disposition).

# ADR-061: `FE-06` Unified `giftc` CLI & `FE-07` Native LSP `textDocument/inlayHint`

- **Status**: Accepted & Locked (Historically; Superseded)
- **Refined Specification**: [SPEC-M5](../../archive/README.md#v01-corpus-disposition)

## Context & Core Conflict
Maintaining both `giftc check` (legacy 30-keyword frontend) and `giftc omega` (unified 3-primitive frontend) forces human developers and AI models into a dual-track split over which surface is the official Gift language. Furthermore, once bitwidths and private type annotations are omitted from source code, reviewers must be able to see synthesized bitwidths and verification verdicts directly inside the editor.

## Decision
1. **Unified Single-Language CLI (`FE-06`)**: All primary commands (`giftc check`, `build`, `run`, `fmt`, `lsp`, `test`, `docs-sync`) default directly to the unified frontend (`unified_lexer` $\to$ `unified_cst` $\to$ `unified_direct_lower`); the legacy 30-keyword IR is demoted to an internal `--legacy-ir` compatibility flag, eliminating the `giftc omega` split.
2. **X-Ray Observability LSP (`FE-07`)**: `crates/gift-cli/src/lsp/server.rs` advertises `"inlayHintProvider": true` and serves `"textDocument/inlayHint"`, non-intrusively projecting inferred types, narrowed bitwidth ranges (e.g., `: u8 [0..=255]`), and `✓ Wall2` verification badges inline in the editor alongside hover counterexamples and one-click quick fixes.

## Rejected Alternatives & Minimal Counterexamples
- **Rejected Alternative A (Retaining parallel `giftc omega` entrypoint)**: Perpetually forces users, examples, and docs to port code manually between two surfaces.
- **Rejected Alternative B (Forcing `: u8` back into source code)**: Destroys zero-noise declarations and turns bitwidth adjustments into disruptive source rewrites.

## Pareto Optimality Rationale & Honesty Boundary
Achieves a single-language mental model, zero-boilerplate source code, zero-blind-spot IDE observability, and full compatibility across legacy `--legacy-ir` regression tests simultaneously.

## Knowledge Graph Edges
- `[refines]` $\to$ [SPEC-M5](../../archive/README.md#v01-corpus-disposition)
- `[refines]` $\to$ `crates/gift-cli/src/main.rs`
- `[refines]` $\to$ `crates/gift-cli/src/lsp/server.rs`

> **Historical Context Note (`ADR-072` / `ADR-074` Alignment)**: References to `Gift Ω` / `giftc omega` and the legacy 30-keyword surface in this ADR serve solely as historical context for retiring the split sub-brand; the sole current specification converged under [`ADR-072`](../ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)/[`ADR-074`](../ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) into a single Gift v1.0 surface (`16+4+2=22` keywords, single `{ ... }` blocks, `150` zero-conflict LL(1) productions).
