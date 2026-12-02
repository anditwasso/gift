> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-060_FE05_NARY_CONSERVATION_BITWIDTH_AND_QFNIA_HONESTY.md)

---
id: ADR-060
status: frozen
cell: I2,I3,I4->O1,O2,O3/Safety+Pareto
discipline: Compilers/Memory-Numerals
axis: Soundness-Honesty
---

# ADR-060: `FE-05` $N$-Ary Conservation Bitwidth Narrowing, Cliff Sentinels & Honest `QF_NIA` Boundary

- **Status**: Accepted & Locked
- **Refined Spec**: [SPEC-M4](../archive/README.md#v01-corpus-disposition) · Machine-checked theorems in `proofs/lean4/Gift/Frontend/Gift49_OmegaElaborationSoundness.lean`

## Context & Core Conflict

1. Classic single-variable interval analysis degrades to `[0, +∞)` on 3-party or 4-party conservation laws (`keep a + b + c <= 250`), forcing structs to widen unnecessarily to `I64`/`I128`.
2. Silent automatic bitwidth narrowing risks breaking `port` wire-protocol compatibility or crossing 64 B cache-line boundaries if a later edit widens a field.
3. Nonlinear variable multiplication and division (`QF_NIA`) are undecidable in general; the compiler must never pretend to provide complete overflow proofs for unguarded nonlinear arithmetic.

## Decision

1. **$N$-Ary ($n \ge 3$) Affine $\otimes$ Template-Polyhedra $\otimes$ Octagon Narrowing**: Combine non-negativity preconditions with $n$-ary linear `keep` conservation equalities/inequalities in `omega_stage6_bitwidth_bridge.rs` to infer tight upper bounds and synthesize compact `#[repr(C)]` layouts (`u8`/`u16`/`u32`/`u64`/`i128`).
2. **Dual Cliff-Sentinel Guardrails**:
   - Crossing a `port` field width ceiling triggers a hard error (`E-RANGE-PORT-OVERFLOW`).
   - Widening an internal hot struct relative to `schema.lock` emits an explicit layout-widening warning (`W-OWN-LAYOUT-WIDENED`).
3. **Honest Nonlinear Rejection**: Nonlinear integer arithmetic lacking explicit precondition guards, explicit rounding, or an explicit `decide "..."` hole fails closed (`E-VER-NONLINEAR-UNPROVED`, classified under `HB-01`).

## Rejected Alternatives & Minimal Counterexamples

- **Rejected Alternative A (Binary `a + b` bounds only)**: Minimal counterexample — 3-party `Escrow(buyer, seller, fee)` with `keep buyer + seller + fee == 200` and non-negative fields. A two-variable analyzer cannot narrow the fields to `3 × u8`, inflating struct memory footprint by 6–12x.

## Pareto Rationale & Honest Boundary

`Gift49` formalizes $n \ge 3$ conservation narrowing (including 3-party `u8` and 4-party `u16` theorems), yielding substantial memory savings while preventing silent ABI drift and false nonlinear overflow claims.

## Knowledge Graph Edges

- `[refines]` -> [SPEC-M4](../archive/README.md#v01-corpus-disposition)
- `[proves]` -> `proofs/lean4/Gift/Frontend/Gift49_OmegaElaborationSoundness.lean`
- `[refines]` -> `crates/gift-v1-frontend/src/omega_stage6_bitwidth_bridge.rs`

## MECE & Normative Cross-References

- **Normative Type, Range & Verification Specs**: [`spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md`](../../spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md) · [`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../../spec/06_VERIFICATION_AND_WALL2_TCB.md)
- **MECE Boundary Constitution**: [`RFC-005` §3 (Type System) & §9 (Verification & `T0–T3` Tiers)](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
