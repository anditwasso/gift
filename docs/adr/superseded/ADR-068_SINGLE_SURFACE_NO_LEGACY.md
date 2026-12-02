> **Language**: **English** | [简体中文](../../i18n/zh-CN/docs/adr/superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md)

---
id: ADR-068
status: superseded
cell: I1,I4->O1,O3/Safety+Pareto
discipline: Compiler/Surface-Consolidation
axis: Single-Surface-No-Legacy
---

# ADR-068: Single-Surface End State — Retiring the 30-Keyword Legacy Surface & `v27_*` Parallel Implementations

- **Status**: `Superseded (single-surface consolidation and normative GAP-01..03 closure are now governed by ADR-072 / ADR-074)`
- **Date**: 2026-11-26 (2026-11-27 calibration of integration tests and `v27_*` inventory; historical pointers unify onto [`ADR-072`](../ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)/[`ADR-074`](../ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md))
- **Decision**: Gift's **sole surface** is the native minimal orthogonal syntax (`unit` / `decide` / `port` / `bind` / `always` / `keep` / `never` / `check` / `for` / `match` / `when`, exclusive `{ ... }` blocks, separated `=` and `<-`). All three asset classes below **must be completely absent in the end state**:
  1. **The 30-keyword legacy surface** (`module` / `type` / `fn` / `let` / `effect` / `spec` / `design` / `use` / `pub`, etc.) and its parsing, lowering, and formatting paths;
  2. **The `--legacy-ir` escape hatch** (`is_legacy_ir_source` rejection prompt and `cmd_check_legacy` branch);
  3. **`v27_*` parallel implementations** (the second pipeline and auxiliary exporter modules used during convergence to verify native semantics, which must be renamed and merged into the Single-Spine naming).

## 1. Why Immediate One-Shot Deletion Is Infeasible

Deletion is an **action**, not a **decision**. Measured dependency footprint:

| Dependency Target | Count | Description |
| :--- | :---: | :--- |
| Domain integration test suite | **16** files (`crates/gift-cli/tests/integration/*.rs`) | Single CLI test harness `main.rs` plus 15 domain integration test modules covering CLI, DST, differential checks, fuzzing, and conformance evidence (some cases still exercise the compatibility surface) |
| Positive example programs | **17** files (`examples/{basics,blueprints,workspaces}/**/*.gift`) | `basics/` (8), `blueprints/` (6), `workspaces/vault_ledger/` (3); negative cases from historical `examples/v1_0_*` were moved to `tests/` under positive/negative separation |
| Legacy-only frontend modules | **5** core modules (`error_recovering_cst.rs`, `omega_lexer.rs`, `omega_elaborator.rs`, `omega_fmt.rs`, `formatter.rs` under `crates/gift-v1-frontend/src/frontend/`) | Plus 2 historical `omega_*` helper modules in `codegen/` and 2 in `fuzzers/` still referenced by existing regression suites |
| `v27_*` module files | **9** files (all under `crates/gift-v1-frontend/src/`) | `frontend/` (3: `v27_unified_lexer.rs`, `v27_unified_cst.rs`, `v27_unified_direct_lower.rs`), `codegen/` (4: `v27_interp.rs`, `v27_lean_exporter.rs`, `v27_polyglot_sdk_bindgen.rs`, `v27_quint_exporter.rs`), `fuzzers/` (2: `v27_backend_compiles_tests.rs`, `v27_final_paradigm_checker.rs`); zero `v27_*` dispatch files remain in `gift-cli` |

Deleting them outright would turn existing gates in `crates/gift-cli/tests/integration/*.rs` and multi-file fixtures red simultaneously—equivalent to **deleting evidence instead of paying down debt**. Because that directly violates the "never weaken assertions, never skip tests" red line, the end state must be reached in phases, with **the entire test suite green at the end of every phase**.

## 2. Three-Phase Execution & Machine-Checkable Acceptance Criteria

**Key Fact (Basis for This ADR Revision)**: The complete native pipeline (`v27_unified_lexer` → `v27_unified_cst` → `v27_unified_direct_lower` → `emit_rust0`) **already executes all three self-hosting Crucible programs end to end**—verified `crucible_01_lexer_fsm_end_to_end`, `crucible_02_ledger_transition_end_to_end`, `crucible_03_rule_engine_timeout_and_check`, plus 6 negative cases totaling **9 passed / 0 failed**. Therefore, the end state does **not** require backporting native capabilities into the legacy `unified_direct_lower`—doing so would duplicate already completed work.

Only one real engineering gap remains: **migrating the remaining integration tests and workspace examples off the legacy surface, then renaming and merging the 9 `v27_*` modules into the Single-Spine**.

| Phase | Objective | Machine-Checkable Completion Criteria |
| :---: | :--- | :--- |
| **P1 · Default Pipeline Cutover (Completed)** | `check` defaults to the native pipeline; legacy 30-keyword surface requires `--legacy-ir` via `is_legacy_ir_source`; v1.0-unified surface remains available as `cmd_check_unified` for existing gates rather than the CLI default | Verified: all `tests/conformance/crucible/` cases pass under default `giftc check`; legacy source returns `E-IR-LEGACY-REQUIRES-FLAG` by default and `OK` with `--legacy-ir`; full suite green |
| **P2 · Surface Migration** | Incrementally migrate remaining legacy-dependent cases across `crates/gift-cli/tests/integration/*.rs` (16 files) and `examples/` (17 positive `.gift` files), classifying each as "equivalent rewrite" or "retained lexical-rejection negative test" | Full suite green; `grep -rl '^module \|^fn \|^effect ' examples/ crates/gift-cli/tests/integration/` matches only explicitly marked `--legacy-ir` compatibility cases; every negative case asserts lexical/syntactic rejection |
| **P3 · Deletion & Spine Unification** | Delete v1.0-unified parse/lowering paths (legacy branches of `unified_direct_lower`, `error_recovering_cst`, `omega_*`, `formatter`) and all `--legacy-ir` branches; rename and merge all 9 `v27_*` modules under `crates/gift-v1-frontend/src/` into canonical Single-Spine names | Full suite green; `grep -rn "legacy-ir\|v27_unified\|omega_lexer\|error_recovering_cst" crates/` returns 0 hits; `docs-sync --verify-ssot` returns `IN_SYNC` |

**Forbidden Ordering Violation**: P3 must not precede P2. Deleting legacy paths before P2 completes leaves existing integration tests and workspace fixtures without a runnable surface—substituting evidence deletion for debt retirement in violation of the non-weakening red line.

**Deprecated Early P1 Plan**: An earlier draft proposed backporting native capabilities into the 3,359-line legacy `unified_direct_lower` before deleting `v27_*`; that plan duplicated 15 native construct implementations and is formally deprecated in favor of this three-phase plan.

## 3. End-State Architectural Constraints

1. **Single Pipeline**: `unified_lexer` → `unified_cst` → `unified_direct_lower` → `emit_rust0`; any second parsing path constitutes architectural debt.
2. **Single Surface**: [`docs/spec/M2_SYNTAX_CST_FMT.md`](../../archive/README.md#v01-corpus-disposition) and `ADR-071` (`docs/adr/superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md`) form the authoritative surface grammar definition; the `SPEC-M1` ban list (`fn`/`let`/`module`/`@`/`;`/`:`-indentation/manual bitwidths/trailing closures) is enforced via **lexical-level rejection** in the end state rather than post-parse lowering errors.
3. **Role of Negative Tests**: Tests verifying that the legacy surface is rejected remain in the end state, but their assertions shift from "runs after demotion" to "rejected directly at the lexical/syntactic stage" under canonical lexical ban codes (such as `E-LEX-NO-FN-KW`, `E-LEX-NO-MODULE-KW`, `E-LEX-NO-MANUAL-BITWIDTH`).
4. **Evidentiary Obligation Before Deletion**: Every deletion must be preceded by a counterfactual check—whether the removed unit has independent value, live consumers, or failure-recovery cost—and followed by readback verification via `docs-sync --verify-ssot`, `scripts/check_ssot.py`, and the full test suite.

## 4. Relationship to Prior Decisions & `ADR-071`

- This ADR governs **how many parsing paths may coexist in the implementation**; surface syntax is established by `SPEC-M2` and `ADR-063`/`ADR-064`/`ADR-066`/`ADR-067`, and formally closed at the specification layer by **`ADR-071` (`docs/adr/superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md`)** covering the minimal orthogonal surface, 16-cell proof closure, and `GAP-01..03`.
- Dual-mode `:`, trailing closures, and manual bitwidths rejected in `ADR-067` §2.2/§2.3/§2.4 are backed by direct lexical rejection in this ADR's end state, eliminating intermediate "error-after-lowering" states.

## 5. Known Language-Level Gaps (Normatively Closed by `ADR-071`, Implementation Wiring Tracker)

This section registers items formally closed at the specification layer by `ADR-071` (`docs/adr/superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md`) whose full end-to-end compiler-spine wiring remained pending. Until wiring completes and passes integration tests, **release notes and external claims must not assert runtime availability**:

| ID | Gap | Normative Closure Status | Current Implementation Evidence & Required End-to-End Wiring |
| :---: | :--- | :--- | :--- |
| **GAP-01** | Surface entry for dimensional quantities (`100USD`, `10.50d`) | **Spec Closed** (`ADR-071`: `docs/adr/superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md`) | Native lexer currently emits only `IntLit`/`FloatLit`/`DurationLit` (suffixes `ns/us/ms/s/m`); `HirType` covers only `Int`/`Float`/`Duration`; `decimal_units_lowering.rs` (`UnitDim`/`QuantityType`/`SurfaceQtyExpr`→`ErasedI128Expr`) lacks a surface entrypoint. Wiring requires: lexer unit suffixes → `Decimal<C, scale>` in `CstType`/`HirType` → scale-aligned checked `i128` emission → `v27_interp` sync → new obligations (same-unit addition/subtraction/comparison and scale alignment). Amounts in `examples/basics/` currently use `Int` as a transitional measure |
| **GAP-02** | HIR type-checker wiring on the native pipeline | **Spec Closed** (`ADR-071`: `docs/adr/superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md`) | `cmd_check` currently runs only lex→parse→lower; `v27_final_paradigm_checker` has an independent AST and `E-PAR-*`/`E-TYP-*` families not yet wired to HIR. Wiring requires an HIR-to-checker adapter layer; lowering-stage obligations (operand compatibility, unknown type names, unbound variables, ambiguous empty collections, non-exhaustive matches) currently backstop common errors |
| **GAP-03** | Multi-file module assembly wiring | **Spec Closed** (`ADR-071`: `docs/adr/superseded/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md` & [`SPEC-M3`](../../archive/README.md#v01-corpus-disposition) §2) | Native top-level items currently cover only `unit`/`port`/`decide`/invariants/`bind`; the multi-file layout of `examples/workspaces/vault_ledger` awaits file-as-module and `gift.toml` workspace-assembly wiring in the native pipeline; until then, multi-file examples remain compatibility fixtures |

> **Historical Pointer Note**: The body of this file is retained as a historical archive; the sole current surface and normative closure are governed by [`ADR-072`](../ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) and [`ADR-074`](../ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md).
