> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md)

---
id: ADR-075
title: "Three-Zone Ejectable Rust-0 Single Emission Spine, TargetProfile / EntrypointDescriptor Contracts & SEME-Result Semantic Outlining"
status: accepted
date: 2026-11-29
generation: "Gen 6"
spec_domain: "Rust0-Codegen/Three-Zone-Workspace/Semantic-Outlining"
supersedes: []
superseded_by: []
depends_on:
  - ADR-065
  - ADR-072
  - ADR-073
  - ADR-074
---

# ADR-075: Three-Zone Ejectable Rust-0 Single Emission Spine, TargetProfile / EntrypointDescriptor Contracts & SEME-Result Semantic Outlining

- **Status**: `Accepted`
- **Date**: 2026-11-29
- **Decision Scope**: [`docs/spec/M4_SEMANTICS_TYPES_PROOFS.md`](../archive/README.md#v01-corpus-disposition), [`docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md`](../archive/README.md#v01-corpus-disposition), [`docs/spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](../archive/README.md#v01-corpus-disposition), [`docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md`](../archive/README.md#v01-corpus-disposition), [`docs/architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../archive/README.md#v01-corpus-disposition), [`docs/architecture/LIFETIME_SPEED_PARETO_AND_EJECTABLE_RUST.md`](../archive/README.md#v01-corpus-disposition), [Rust-0 Codegen Standard](../architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md)
- **Preceding Lineage**: Directly builds upon [`ADR-065`](ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md) (Three-Zone Zone A/B/C boundaries), [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) (P-1 zero-overload 22-keyword surface and Single-Spine architecture), [`ADR-073`](ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) (`EB-2` Three-Zone boundary and lexicographic Pareto constraints), and [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) (tripartite human/AI/LSP Pareto and ecosystem migration boundaries)

## 1. Context & Problem

When lowering Gift programs that have passed Wall-2 formal verification into standalone Rust-0 artifacts directly compilable by `rustc --edition 2024`, the existing code-generation pipeline faced three structural engineering problems requiring formal resolution:

1. **Emission-Spine Forking & Three-Zone Coupling Drift**: Without a unified **Single Emission Spine** and strongly typed `TargetProfile` / `EntrypointDescriptor` contracts, the `SingleCrate` path and the `ThreeZoneHexagonalWorkspace` path risked duplicated lowering logic, implicit dependency leakage between `Zone A` (pure domain core) and `Zone B/C` (workflow/host effects), and target-configuration drift;
2. **Code Bloat & Unreadability in Large Functions and State-Machine Transition Arms**: Direct inline expansion of long business workflows or complex `design` state machines produced monolithic Rust-0 function bodies spanning hundreds of lines, degrading both human reviewability and incremental AI reasoning locality while inflating local register and stack-slot pressure;
3. **Semantic Destruction from Naive LOC-Based Splitting**: Arbitrary line-count splitting can sever control-flow dominance boundaries, alter shared/mutable borrowing patterns, and break target stack budgets and bidirectional source traceability.

Accordingly, this decision formally locks the **Single Emission Spine + Three-Zone Rust-0 Workspace Architecture**, the **`TargetProfile` / `EntrypointDescriptor` contracts**, and **automatic SEME-Result CFG Dominator-Tree Cutset Semantic Outlining with deterministic mechanical naming**.

## 2. Decision

### 2.1 Single Emission Spine & Three-Zone Ejectable Workspace

1. **Single Emission Spine**: All Rust-0 code-generation paths **MUST** converge on the Stage 6A Single Emission Spine; maintaining semantically forked parallel emitters is forbidden. The spine deterministically routes emission based on the module dependency graph (`O(V + E)` Tarjan SCC condensation acyclic DAG) to either `SingleCrate` (pure Zone A) or `ThreeZoneHexagonalWorkspace` (Three-Zone workspace).
2. **Strict Acyclic Three-Zone Isolation (`Zone C -> Zone B -> Zone A`)**: Ejected Rust 2024 workspaces **MUST** be physically isolated into the following three zones, with static verification gates enforcing zero reverse dependencies and 100% `#![forbid(unsafe_code)]`:
   - **Zone A (`core_domain`)**: Pure `#![no_std]` + `#![forbid(unsafe_code)]` domain kernel that **MUST** maintain strictly zero external Cargo dependencies (0 third-party crates), containing only `types`, `error`, `state`, and `logic` modules plus deterministic invariant integration tests;
   - **Zone B (`app_workflow`)**: Port traits and application orchestration workflows that **MUST** depend solely on `core_domain`, forbidden from directly depending on concrete Zone C adapters or host I/O crates;
   - **Zone C (`host_runtime`)**: Sole composition root and effect host adapters, depending on `core_domain`, `app_workflow`, and the minimal wheel set pruned strictly by `active_effects` (zero extraneous external dependencies and zero vendor lock-in to internal Gift compiler crates).

### 2.2 `TargetProfile` & `EntrypointDescriptor` Contracts

1. **Strongly Typed `TargetProfile`**: The emission spine **MUST** be constrained explicitly by a single `TargetProfile` (`Server` / `Wasm` / `Embedded` / `Dst`):
   - `Embedded` (`#![no_std]`) and `Wasm` are hard-constrained by the target-derived stack budget `max_step_stack_bytes <= target.thread_stack_bytes / 4` (configured in `gift.toml [limits.core_m0]`);
   - `Dst` (Deterministic Simulation Testing) automatically switches all Zone C host ports to deterministic in-memory / seeded simulation adapters, eliminating non-deterministic clocks and OS I/O.
2. **Explicit `EntrypointDescriptor`**: Entrypoint bindings at the workspace's single composition root **MUST** be declared explicitly via `EntrypointDescriptor` (carrying the entry module, entry function / `design` engine, bound `TargetProfile`, active `port` capability set, and target stack/fuel budgets), strictly obeying `HIR-09` (forbidding silent guessing of macroscopic entrypoints when explicit architectural declarations are absent).

### 2.3 SEME-Result CFG / Dominator-Tree Cutset Semantic Outlining

The automatic semantic outliner implemented in [`rust0_semantic_outliner.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/rust0/rust0_semantic_outliner.rs) (state encapsulated in `OutlinePassCtx<'a>`, all helper functions strictly `<= 4` parameters) **MUST** satisfy the following mathematical and engineering constraints:

1. **SEME-Result Cutset Legality Criterion**: Compute exact forward dominator sets `dom` and reverse post-dominator sets `pdom` over the intra-procedural CFG. A candidate region $C$ anchored at `(entry, merge)` is a legal SEME-Result cutset if and only if:
   - **Single-Entry Invariant**: `entry` dominates all $u \in C$, and $C \setminus \{\text{entry}\}$ has no incoming predecessor edges from outside $C$;
   - **Uniform Result-Exit Invariant**: Normal control-flow exits from $C$ converge to at most one unique merge node `merge` (where `merge` strictly post-dominates `entry` in the absence of early exits), and all other outgoing edges are strictly structured `FallibleExit` early-return / guard-failure edges.
2. **Target Cost Policy**: Prove preservation of control flow, ownership, effect ordering, and exceptional exits first, then select candidates according to target call overhead, parameter/return layout, and measured benefit. Statement weight, live-in parameter count, live-out value count, and display-name length are cost and readability parameters. Resource ceilings are verified against target contracts.
3. **Lock-Free, Clone-Free Borrow-First ABI (`ParamPassMode` & `ReturnAbi`)**:
   - Live-in parameter passing is classified strictly from liveness and read/write analysis into four modes: `ParamPassMode::{ByValueCopy, BySharedRef, ByMutRef, ByValueMove}`;
   - Generation of `RefCell`, `unsafe`, or implicit `.clone()` is strictly **forbidden** (last-use non-`Copy` read-only bindings trigger `ByValueMove` directly, persistent read-only bindings pass `&T` via `BySharedRef`, and in-place updates pass `&mut T` via `ByMutRef`);
   - Return ABIs are deterministically classified as `ReturnAbi::{Unit, SingleValue, Tuple, Fallible}`.

### 2.4 Six-Level Semantic Priority Roles (`OutlineRole`) & Deterministic Mechanical Naming

When multiple disjoint SEME-Result cutsets compete, non-overlapping regions are greedily selected in strict priority order `1..=6`, generating pure-ASCII `snake_case` function names via the unique deterministic templates below:

| Priority | `OutlineRole` Variant | Exact Naming Template | Semantic Role |
| :---: | :--- | :--- | :--- |
| `1` | `DesignTransitionArm` | `apply_{design}_{cmd}` | `design` state-machine command transition arm |
| `2` | `InvariantCheck` | `verify_{type_name}_invariants` | Entity/record invariant verification block |
| `3` | `GuardBlock` | `validate_{parent}_guards` | Precondition and early-exit guard block |
| `4` | `MatchDispatch` | `dispatch_{parent}_{scrutinee}` | Exhaustive `match` dispatch core |
| `5` | `BoundedLoopKernel` | `compute_{parent}_{loop_var}_step` | Bounded `for`-loop computational kernel |
| `6` | `PurePhase` | `{parent}_phase_{label}` | Sequential pure-phase computation block |

Name normalization **MUST** additionally enforce three guards:
1. **Rust 2024 Keyword Guard**: Whenever a generated identifier matches any of the 53 Rust 2024 strict/reserved/weak keywords (explicitly including `gen`), deterministically append `_fn` (while keeping total byte length `<= 48`);
2. **Zero-Noise Uniqueness Principle**: If the normalized stem is unique in the scoped `used_idents: BTreeSet<String>`, the emitter **MUST** use the clean semantic name verbatim without appending any random or hash suffix;
3. **Deterministic FNV-1a-64 Collision Resolution**: Only upon an actual naming collision, truncate the stem to `<= 43` bytes and append a 4-hex-digit FNV-1a-64 folded suffix `_<hex4>` derived from the semantic key, with deterministic linear probing (`wrapping_add(probe)`) until unique in `used_idents` (exclusively using `BTreeMap`/`BTreeSet`, zero `HashMap`/`HashSet`).

### 2.5 Flat Single-Level Outlining & Target-Derived Stack Budgets

Semantic Outlining **MUST** remain strictly flat single-level:
- The original function has `depth == 0`, and each outlined helper is marked `nesting_depth == 1`;
- The outliner **MUST NOT** recursively re-outline an already outlined helper (`already_outlined == true`), deterministically rejecting reentry with `ERR_OUTLINE_REENTRY_FORBIDDEN`;
- A single outline adds at most one call frame at its replaced region. Because cross-function call chains may traverse multiple independently outlined regions, overall call-graph depth can grow by multiple frames. Total stack bytes are re-accumulated across the final call graph for the target and verified against the target-derived budget `<= target.thread_stack_bytes / 4` in [`stack_bound.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/analysis/security/stack_bound.rs). If resource bounds cannot be proved, the outlining plan is ineligible for release. AST-model results and machine-stack results are archived as separate evidence.

### 2.6 `GFTSPAN2` Bidirectional Source Traceability & Local-Variable Remapping

Outlining preserves structured links between original source spans, transformed symbols, and remappings from local variables to parameters and return slots. The final emitter records exact generated byte ranges. Persistent span tables must be encoded as `GFTSPAN2` per the [Wire Protocol Specification](../archive/README.md#v01-corpus-disposition) and bound to their corresponding artifacts. Early-stage comments carry debug metadata only. End-to-end traceability is accepted only after the encoder, an independent decoder, and real DAP/LSP consumers round-trip the same artifact.

## 3. Rejected Alternatives & Counterexamples

1. **Mechanical Function Splitting by Arbitrary Line-Count Thresholds (e.g., `> 40 LOC`)**:
   - **Rejection Basis**: Directly contradicts [`docs/DOMAIN_OWNERSHIP.toml`](../archive/README.md#v01-corpus-disposition) `[code_layout].forbid_loc_based_splitting = true` and Parnas's axis-of-change principle. Demonstrated counterexample in Gift: splitting across an inner-loop early-exit edge forces local mutable borrow lifetimes to escape, degrading codegen to `Rc<RefCell<_>>` or `.clone()` while emitting meaningless symbols like `helper_1` and `helper_2` that harm human and AI readability.
2. **Multi-Level Recursive Outlining**:
   - **Rejection Basis**: Produces unpredictable stack-frame depth growth (`+k` scaling with code structure), risking breaches of the `thread_stack_bytes / 4` hard ceiling on constrained targets such as `Embedded` (64 KiB thread stack -> 16 KiB `core_m0` step budget) while adding hot/cold branch overhead.
3. **Unconditionally Appending Hash Suffixes to All Outlined Function Names**:
   - **Rejection Basis**: Appending `_a3f1` in the absence of collisions is pure entropy noise that degrades human reviewability and LSP completion ergonomics locked by [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md); invoking FNV-1a-64 `_<hex4>` linear probing strictly on collision achieves both uniqueness and zero noise.

## 4. Trade-Offs, Impact & Boundaries

- **Design Goal**: Both workspace topologies consume the same emission plan. Outlining operates through legal region identification, ownership verification, and target resource acceptance. Generated code uses readable semantic names, and provenance flows through `GFTSPAN2`. Implementation status is tracked in the [Open Gaps Ledger](../../OPEN_GAPS.md).
- **Structural Cost**: Compiler Stage 6A must maintain intra-procedural CFG dominator/post-dominator analyses along with `OutlineSpanRecord` / `LocalRemapEntry` index state; for highly coupled code blocks with more than `6` live-in parameters or more than `4` live-out variables, the outliner honestly skips outlining rather than synthesizing ad-hoc state structs, preserving the original inline form.
- **Honesty Boundary**: The SEME-Result outlining specified here operates on IR already validated by type, borrow, and Wall-2 checks and does not replace frontend MVS-2a ownership checking; unsafe boundaries across Zone C FFI and remaining open items remain strictly governed by [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) and [`OPEN_GAPS.md`](../../OPEN_GAPS.md).

## 5. Knowledge Graph Edges

- **Preceding Lineage**: [`ADR-065`](ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md) · [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) · [`ADR-073`](ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) · [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)
- **Governing Specifications**: [`docs/spec/M4_SEMANTICS_TYPES_PROOFS.md`](../archive/README.md#v01-corpus-disposition) · [`docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md`](../archive/README.md#v01-corpus-disposition) · [`docs/architecture/SINGLE_SPINE_COMPILER_SPEC.md`](../archive/README.md#v01-corpus-disposition) · [`docs/architecture/SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](../archive/README.md#v01-corpus-disposition) · [`docs/architecture/LIFETIME_SPEED_PARETO_AND_EJECTABLE_RUST.md`](../archive/README.md#v01-corpus-disposition)
- **Implementation Anchors**: [`crates/gift-v1-frontend/src/codegen/rust0/rust0_semantic_outliner.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/rust0/rust0_semantic_outliner.rs) · [`crates/gift-v1-frontend/src/codegen/rust0/rust0_workspace_emitter.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/rust0/rust0_workspace_emitter.rs) · [`crates/gift-v1-frontend/src/analysis/security/stack_bound.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/analysis/security/stack_bound.rs)
## 6. MECE Reconciliation Note (Current Clean Spec v1.0 Authority)

This historical decision record is preserved verbatim above for provenance. Under the current Gift Core v1.0 normative specifications, the following boundaries reconcile and supersede legacy v0.1 clauses:

- **Physical Zone C Bifurcation (`ZoneC-Safe` vs. `ZoneC-UnsafeFFI`)**: The uniform `#![forbid(unsafe_code)]` Zone C clause in §2.1 is refined into two disjoint crate tiers governed by [`spec/rust2024_zone_abc_matrix.json`](../../spec/rust2024_zone_abc_matrix.json) (12 categories, 107 normative rules), [`docs/reference/RUST_2024_ZONE_PARTITION.md`](../reference/RUST_2024_ZONE_PARTITION.md), and [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) (§4):
  - **`ZoneC-Safe` (`host_runtime`)**: Unconditionally enforces `#![forbid(unsafe_code)]` for CLI, configuration, capability gating, `Untrusted<T>` ingress sanitization, `Secret<T>` zeroization, port implementations, and panic-containment coordination.
  - **`ZoneC-UnsafeFFI` (`host_ffi_quarantine`)**: Emitted only when FFI, inline assembly, GPU, or `PtrInt` effects are declared; enforces `#![deny(unsafe_code)]`, `#![forbid(unsafe_op_in_unsafe_fn)]`, `#![forbid(undocumented_unsafe_blocks)]`, per-block `// SAFETY:` proofs, `Untrusted<T>` output wrapping, and `MXCSR`/`FPCR` save/restore.
- **Panic-Firewall Mode Exclusivity**: Ejected workspaces MUST select either `InProcessUnwindFirewall` (`panic = "unwind"`, `catch_unwind` confined solely to `run_panic_firewall`) or `OutOfProcessSandbox` (`panic = "abort"`, zero `catch_unwind`, `Wasm-Det`/RLBox or OS-process isolation).
- **Direct-IR Primary Spine**: Under [`spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`](../../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md), three-zone Rust-0 emission serves as the optional zero-lock-in ejection and FFI bindgen lane alongside the primary zero-`rustc` Direct-IR backends.
