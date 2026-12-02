> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md)

---
id: ADR-065
title: "Gift v2.7 Full 45-Item Convergence, Rust-0 Six-Mechanism Absorption, Zone C Firewall Boundary, Independent Wall-2 Verifier, SPEC-M6 Four Lifelines, and Pure-Rust gift-ops Control Plane"
status: accepted
generation: "Gen 6"
date: 2026-11-26
version: "v2.7"
authors:
  - "Gift Language & Architecture Decision Record Lead"
supersedes:
  - "Legacy Dual-Frontend Grammar & TS SEC Control Plane"
related:
  - ADR-063
  - ADR-064
  - ADR-066
  - ADR-068
  - ADR-070
  - ADR-072
  - ADR-074
  - SPEC-M6
  - Gift14_Complete44LL1Grammar
  - Gift57_PerceusAndZoneCSoundness
---

# ADR-065: Gift v2.7 Full 45-Item Convergence and Zone C Firewall Boundary Lock

- **Status**: `Accepted (Gen 6 architectural convergence baseline; unified v1.0 surface syntax and Outcome4 lattice formally succeeded by ADR-072 / ADR-074)`
- **Date**: 2026-11-26 (aligned on 2026-11-27 with the 11-crate baseline, zero-`@` lexical surface, and `ADR-072`/`ADR-074` lineage)
- **Successors**: Unified v1.0 minimal orthogonal surface (`16+4+2=22` words), single `Outcome4<T, E>` recovery lattice, and 16-cell closed proof convergence are defined in [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) and [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)

## 1. Context

During Gift's repository-wide convergence from v2.4 to v2.7, the codebase and specification suite confronted six structural tensions:

1. **Frontend Syntax & Dual-Track Redundancy**: Historically, the monolithic `crates/gift-v1-frontend/` mixed compiler core, diagram projection, combinatorial fuzzers, and legacy dual-track frontend files, while the earlier `crates/gift-author-kernel/` coexisted in the workspace (later physically retired per [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md)), causing high peak link memory in constrained containers and cognitive drift.
2. **Surface Minimalism vs. Low-Level Performance**: Gift v2.4+ froze the surface syntax to `14` global keywords (later converged by [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) to `16+4+2=22` words), single `{ ... }` blocks, zero `'a` lifetimes, zero `async/await` function coloring, zero `unsafe`, and zero mutating receiver methods; yet the runtime still requires zero-heap `core_m0`, in-place reuse, structured concurrency, and target-derived static stack bounds (`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`).
3. **Native Ecosystem Interop vs. Zero Contamination**: Production systems inevitably call Rust crates, C/Zig FFI, inline assembly, or CUDA kernels (Zone C), yet panics, unvalidated payloads, or `Secret<T>` leaks from foreign code must never contaminate `core_m0` (Zone A) or `dist_m2` (Zone B).
4. **Verification Trusted Computing Base (TCB) Bloat Risk**: If the Wall-2 TCB verifier shares heavy dependencies (`serde`/`tokio`/`clap`/`anyhow`) with the main compiler or executes in-process, compiler defects could simultaneously bypass self-verification.
5. **Frontend–Backend Contract Drift vs. Wheel Reinvention**: Clients require same-source validation, optimistic concurrency anti-resubmission, and incremental state projection, yet Gift must not reinvent CSS, the DOM, or UI view frameworks (Anti-NIH).
6. **Split Bilingual Control Plane**: The legacy TypeScript control plane forced a Node/TS runtime dependency, obstructing pure-Rust atomic publishing, Git worktree isolated settlement, 5-phase graceful drain, and GDPR anti-resurrection PITR.

This ADR formally locks the full 45-item (`#1`–`#45`) architectural convergence constraints for Gift v2.7 as an authoritative decision record for domain integration acceptance (consolidated under `crates/gift-cli/tests/integration/`) and long-term evolution; the unified v1.0 surface syntax, canonical `Outcome4<T, E>` recovery lattice, and 16-cell proof closure are formally succeeded by [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) and [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md).

## 2. Decision 1: v2.7 Full 45-Item Convergence and 11-Crate Acyclic DAG Architecture (#1–#45)

Gift v2.7 achieves complete `#1`–`#45` convergence across 13 parallel workstreams and 4 integration packages:

### 2.1 Frontend Syntax & Formal Alignment (#1–#18)

- **Historical 14 Frozen Global Keywords (#3, #10; converged to `22` words by `ADR-072`)**: The historical baseline comprised `always`, `keep`, `never`, `when`, `else`, `check`, `match`, `for`, `port`, `bind`, `unit`, `decide`, `true`, `false`, plus `3` contextual keywords (`by`, `within`, `round`) and `2` loop-scoped keywords (`break`, `continue`); the active unified v1.0 minimal orthogonal surface was formally converged to `16+4+2=22` words by [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) and [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md).
- **True LL(1) Single-Spine & Single `{ ... }` Blocks (#6, #11, #12)**: Strict single-token lookahead (zero backtracking, zero `peek2()`), `<= 44` CST productions, fully aligned with [`Gift14_Complete44LL1Grammar.lean`](../../proofs/lean4/Gift/Frontend/Gift14_Complete44LL1Grammar.lean) (Lean 4 Core with zero `sorry`/`admit`/custom `axiom`/`native_decide`); the lexer hard-rejects `?.` and `@` attribute prefixes (`N-04` zero-`@` syntax surface, carrying schema annotations, wire tags, and validation contracts strictly in zero-`@` schema metadata and manifests); `FE-04` distinguishes wildcard `_` from module-private identifiers `_helper` (lowered to `pub(crate)`).
- **Paradigm & Diagnostics Unification (#13–#16)**: Zero mutating receiver methods, MVS-2a slot transitions (`<-`/`+=`/`-=`), Maranget pattern-matrix exhaustiveness, bounded `for` termination, and `check ... else { Never }` divergence; unified 8-prefix diagnostic codes (`E-SYN`/`E-TYP`/`E-PAR`/`E-EFF`/`E-REC`/`E-INV`/`E-SEC`/`E-VER`), MARCO MUS minimal unsatisfiable subsets, and `--llm-compact` low-token output.
- **Lean 4 Mechanization & Multi-Target Export (#24–#26)**: Full Lean `4.36.0` zero-`sorry` modules (measured module and theorem counts in [`SSOT_METRICS_SNAPSHOT.md`](../archive/README.md#v01-corpus-disposition), including `Gift57_PerceusAndZoneCSoundness.lean`) and production HIR -> Lean 4 / Quint (TLA+) exporters.

### 2.2 Active 11-Crate Workspace Topology & Legacy Kernel Retirement (Aligned with `Cargo.toml` and `ADR-070`)

The workspace strictly converges to the **11 active pure-Rust 2024 crates** in an acyclic DAG locked by root [`Cargo.toml`](../../Cargo.toml) and [`00_CONSTITUTION_AND_NUMBERS.md`](../archive/README.md#v01-corpus-disposition) (`N-10`) (earlier draft standalone `gift-diagrams`/`gift-conformance` crates were not materialized as separate workspace members; diagram projection and conformance suites reside in domain subdirectories under `crates/gift-v1-frontend/src/` and `crates/gift-cli/tests/integration/`):

- **Tier 0–1 (Core Numerics, Codec, Security, Verifier, Kernel Checker, VM, Ledger, Wasm, and Ops Control Plane)**: `gift-numerics`, `gift-codec`, `gift-security`, `gift-verifier`, `gift-kernel-checker`, `gift-vm`, `gift-runtime-ledger`, `gift-client-wasm`, `gift-ops` (9 crates).
- **Tier 2 (Compiler Frontend & Internal Domain Submodules)**: `gift-v1-frontend` (isolating compiler frontend, analysis, codegen, and test helpers by domain subdirectory).
- **Tier 3 (CLI Entrypoint & Domain Integration Tests)**: `gift-cli` (single binary entrypoint and `crates/gift-cli/tests/integration/` domain integration suite).
- **Legacy Compatibility Kernel Retirement**: Legacy `crates/gift-author-kernel/` was physically retired per [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) after confirming zero active cross-crate consumers and full absorption of all valid invariants; dual-track frontend cleanup is governed by [`ADR-068`](superseded/ADR-068_SINGLE_SURFACE_NO_LEGACY.md) P1–P3.
- **Low-Memory Deterministic Builds**: `.cargo/config.toml` and `Cargo.toml` profiles lock `jobs = 1`, disable default DWARF debug info, and enforce deterministic link flags.

### 2.3 Toolchain Governance, Data Semantics & Wire Protocol Closure (#35–#45)

- **SSOT & Migration Tooling (#35–#38)**: `ssot_sync.rs` and `scripts/check_ssot.py` enforce fail-closed gates (100% Rust `@spec(...)` traceability, 0 broken doc links, 0-`sorry` across all Lean modules per [`SSOT_METRICS_SNAPSHOT.md`](../archive/README.md#v01-corpus-disposition), 4-file `docs/spec/ref/` bundle + `.sync_lock.json`, and `<= 800`-token `llms.txt`); `migrate_v24.rs` losslessly migrates v2.3 -> v2.4; `fmt_and_doctor.rs` provides zero-config 100-column / 2-space formatting (sidecar `TriviaMap`) and `giftc doctor`.
- **Bitemporal Data, Zero-`@` Schema Evolution & CALM (#39–#41)**: Append-only bitemporal ledgers + Belnap FOUR four-valued logic + Chisholm obligation tracking; **zero-`@` bidirectional schema lens metadata** (declaring field mappings, wire tags, and validation contracts via `gift.toml` and `GFI1` schema manifests without introducing any `@` token into Gift surface syntax) guarantees lossless N-1/N+1 mixed-cluster round-trips and non-blocking PostgreSQL DDL; static CALM monotonicity analysis automatically inserts minimal Epoch Seal barriers.
- **Wire Protocols & End-to-End Gates (#42–#45)**: Zero-`unsafe` byte-level codecs cover `GFC1` v2, `GFI1` v2, `GFTSPAN2`, `GSP2`, `GFCBOR1` (with 5-layer anti-DoS hard limits), and a 22-domain cryptographic domain-separation registry (11 Wall-2 SHA-256 + 11 non-TCB BLAKE3); the domain integration suite (`crates/gift-cli/tests/integration/`) and `scripts/verify_all.sh` form the end-to-end release gate.

## 3. Decision 2: Rust-0 Six-Mechanism Absorption

To preserve Gift's minimal pure-value surface syntax while delivering zero-overhead systems performance and static verifiability, the compiler absorbs the following 6 core mechanisms during HIR -> Rust-0 lowering and forbids leaking their complexity into Gift's surface syntax:

| # | Rust-0 Absorbed Mechanism | Core Implementation Module | Surface-Level Abstraction | Determinism & Safety Guarantee |
| :---: | :--- | :--- | :--- | :--- |
| 1 | MVS-2a value semantics + Perceus `refcount == 1` in-place reuse | `perceus_reuse_lower.rs`, `Gift57_PerceusAndZoneCSoundness.lean` | Users write only pure value transitions `<-` / `+=` / `-=`, zero mutable borrow annotations | Statically unique paths use `StaticInPlace` (0 clones, 0 RC); shared RC paths reuse in-place when `rc == 1`, else CoW; Lean 4 proves observational equivalence and 0 heap allocations |
| 2 | Zero-heap deterministic collections + double-buffered `step()` ABI | `det_collections.rs` | Users directly write `[k: v]` / `Set([...])` | `no_std` SoA `DetIndexMap`/`DetIndexSet`, deterministic FNV-1a+SplitMix64 hashing (`HashMap`/`RandomState` forbidden), worst-case fixed N-step probing, `&State` / `&mut StepScratch` zero heap allocation |
| 3 | Lifetime-free zero-copy views `SliceRef<T>` + `ContiguousArena` | `slice_ref.rs` | Zero `'a` lifetime parameters in top-level type system | 16-byte `'static + Copy` handle `{ arena_id, generation, offset, len }`, O(1) sub-slicing, cross-arena misuse prevention, and dangling-handle generational checks |
| 4 | Colorless straight-line CPS lowering + 3-target equivalence bridge | `cps_async_bridge.rs` | Users write straight-line code with `within`, zero `async/await` function coloring | `StraightLineExpr` lowers to an explicit `PersistedCps` state machine, pure-data `HostCall`/`HostReply` seam, bit-exact Tokio / Embassy `no_std` / DST parity, deterministic `GSP2` checkpoints and loser draining |
| 5 | 4-state `Outcome4<T, E>` lattice + 5-level idempotency lattice + R1–R8 recovery algebra & 6×6 matrix | `recovery_algebra.rs` | Declarative `within` / `check` / recovery policies | `Outcome4<T, E>` (`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`, unified with surface four-state semantics in [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)/[`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)) statically composed with `L0..L4`; only retryable states permit retry/fallback while `Cancel` and `Halt` strictly propagate; 6×6 matrix statically blocks CPS inside `!CPS` (`E-EFF-CPS-IN-NONCPS`) and non-idempotent retries (`E-REC-RETRY-NON-IDEMPOTENT`) |
| 6 | Deterministic zero-`unsafe` / zero-panic / target-derived static stack-bound `core_m0` backend | `rust0_ast_verifier.rs` | Users never manage stack frames or arithmetic overflow traps | Forbids `unsafe`, explicit lifetimes, `dyn`, non-whitelisted macros, `unwrap`/`expect`, and raw indexing; allows only `checked_*`, `.get()`, and `{matches!, cfg!, stringify!}`; static transitive call-graph stack depth strictly obeys target-derived bounds (`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`) |

## 4. Decision 3: Zone C Firewall Boundary

Zone C encompasses all non-formalized external native execution backends: `NativeBackendKind::{RustCrate, CFfi, ZigFfi, InlineAsm, CudaKernel}`. To prevent external defects from violating the mathematical invariants of Zone A (`core_m0`) and Zone B (`dist_m2`), this ADR enforces a four-layer firewall boundary (`crates/gift-security/src/zone_c_firewall.rs`):

1. **Mandatory Ingress Taint Sealing**: Every external return value from Zone C is automatically wrapped by the compiler in `Untrusted<T>` and cannot be directly unwrapped into `core_m0` or `dist_m2`. The sole legal sanitization path is explicitly invoking `Untrusted::validate(validator) -> Result<Validated<T>, E>`, then minting `CoreM0Ingress<T>` / `DistM2Ingress<T>` type witnesses via `Validated::into_core_m0()` / `into_dist_m2()`.
2. **Panic Containment & Zero `Secret<T>` Leakage**: Every cross-Zone-C call is contained by `catch_unwind(AssertUnwindSafe(...))`, mapping arbitrary unwind payloads into a closed, sanitized `PanicKind` (`AssertionFailed`, `IndexOutOfBounds`, `ArithmeticOverflow`, `ExplicitPanic`, `ForeignAbort`, `UnknownNonStringPayload`) wrapped in `HostPanicErr { adapter_id, op_id, span_id, backend, panic_kind }`, completely stripping dynamic user strings to block `Secret<T>` exfiltration through panic messages.
3. **Unified Failure Algebra & Deterministic Budgets**: All boundary faults converge to `HostFailure::{Panic, Timeout, FuelExhausted, TaintRejected, AdapterError}`; `within` deadlines execute against deterministic virtual clock `DeadlineBudget` and `FuelBudget` so host clock jitter never forks DST.
4. **Automatic Handle Quarantine (`QuarantineLedger`) & Mechanized Proof**: Upon Panic, Timeout, or FuelExhausted, the firewall records a `QuarantineEvent` and rolls back or quarantines compromised external handles. Part II of `Gift57_PerceusAndZoneCSoundness.lean` proves in the Lean 4 kernel with zero `sorry` that arbitrary Zone C failures impose strict Zero Contamination on `core_m0` state and invariants.

## 5. Decision 4: Independent `{syn, sha2}` Pure-SHA-256 Wall-2 Minimal TCB (`gift-verifier`)

To eliminate common-mode failure between the main compiler and safety acceptance, the independent Wall-2 TCB verifier `crates/gift-verifier` (#7, #22, #23) is locked as a standalone process and minimal-TCB binary:

1. **Two-Dependency Hard Redline (Pure-SHA-256 TCB)**: `crates/gift-verifier/Cargo.toml` permits only the following 2 direct dependencies and strictly forbids `blake3`, `serde`, `serde_json`, `tokio`, `clap`, `anyhow`, or any main compiler crate (`BLAKE3` belongs exclusively to the non-TCB toolchain):
   - `syn = { version = "2.0", default-features = false, features = ["full", "parsing", "visit"] }`
   - `sha2 = { version = "0.10", default-features = false, features = ["std"] }`
2. **Fail-Closed Build Gate**: After emitting `generated_core_m0.rs` and `generated_core_m0.gfc1` and before invoking `rustc --edition 2024`, `giftc build` must execute `gift-verifier --rust0 <rs> --cert <gfc1> --gift-src <gift> [--strict]` as an independent subprocess. On any non-zero exit code, the emitted `.rs` artifact is immediately deleted and `E-W2-GATE-DENIED` is returned.
3. **Dual-Track Static & Cryptographic Audit**:
   - **Rust-0 AST Audit (`rust0_ast_verifier.rs`)**: Three-pass inspection (type collection -> full AST rule checking -> per-function stack frame + call-graph transitive stack depth check), hard-blocking `E-W2-UNSAFE`, `E-W2-MACRO`, `E-W2-LIFETIME`, `E-W2-DYN`, `E-W2-HASH-COLL`, `E-W2-ASYNC`, `E-W2-INDEX`, `E-W2-PANIC`, and stack depth exceeding target-derived bounds (`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`).
   - **`GFC1` v2 Certificate Audit (`gfc1_cert.rs`)**: Constant-time verification of the trailing domain-separated SHA-256 digest, strictly ascending non-overlapping section directory, and pure-SHA-256 certificate binding (the non-TCB toolchain separately maintains BLAKE3 cache/index digests); `--strict` mode rejects `OPCODE_ASSUMED_TRUSTED (0xFF)` and requires proof chains to close with `OPCODE_EMPTY_CLAUSE (0x00)`.

## 6. Decision 5: SPEC-M6 Client Boundary and Four Lifelines (#9, #27, #28, #29)

SPEC-M6 draws a strict boundary between Gift and frontend ecosystems: Gift never reinvents CSS layout engines, DOM/Virtual DOM, or React/Vue/Svelte/SwiftUI/Compose. The deterministic backend state machine and arbitrary client view layers interact exclusively through 4 lifelines anchored to `GFI1 SchemaWireManifest` (64-bit FNV-1a fingerprint `schema_fp`):

1. **Lifeline 1 (#9) — Zero-Drift Polyglot SDK (`v27_polyglot_sdk_bindgen.rs`)**: Deterministically generates OpenAPI 3.1 YAML, strongly typed TypeScript fetch clients, and Wasm Component Model WIT from `SchemaWireManifest`. Requests automatically carry `X-Gift-Schema-FP: <16-hex>` (drift returns HTTP 409 `E-M6-SCHEMA-DRIFT`); `Secret<T>` is marked `writeOnly: true` and statically stripped from all Response DTOs; `i64`/`u64`/`ScaledI64` are encoded as decimal strings to prevent IEEE-754 precision loss.
2. **Lifeline 2 (#27) — `< 16 KiB` Shared Wasm Same-Source Validation (`crates/gift-client-wasm`)**: `#![cfg_attr(not(test), no_std)]`, zero `alloc`, zero external dependencies, `opt-level = "z"` + `lto = "fat"` + `panic = "abort"` + `strip = "symbols"`, enforcing a strict `< 16,384`-byte `wasm32-unknown-unknown` release artifact (`E-M6-WASM-BUDGET` on overflow) that executes 100% same-source field range, byte-length, ASCII alphanumeric, fixed-point bound, and `lhs <= rhs` cross-field invariant validation.
3. **Lifeline 3 (#28) — `StaleView<E>` 4-State Recovery & Anti-Resubmission**: Strictly bounded to `{Fresh, Submitting, StaleConflict, Recovered}`, deriving a 128-bit deterministic `IdempotencyToken` via dual-lane FNV-1a-64 over `(schema_fp, entity_id, base_version, command_fp, client_nonce)`; identical `command_fp` retries reuse the token, conflicting concurrent `command_fp` writes are rejected (`E-M6-INFLIGHT-CONFLICT`), and stale conflicts cannot blindly resubmit without `recover_with` (`E-M6-MUST-RECOVER`).
4. **Lifeline 4 (#29) — Pass-5 Causal UI & `DbspZSet<T>` Incremental Projection**: Implements linear operators, bilinear `join_delta`, `O(|Δ| log |S|)` `distinct_delta`, and inverse integration/differentiation over the finitely supported abelian group `DbspZSet<T>`; `Pass5CausalUiEngine` validates `CausalEpoch { logical_clock, causal_tx_id, schema_fp }` (rejecting regressions with `E-M6-CAUSAL-OUT-OF-ORDER`) and emits `O(|Δ|)` deterministic `UiPatchBatch<V>` to any host framework.

## 7. Decision 6: Pure-Rust `gift-ops` Replacing Legacy TypeScript Control Plane (#4, #32–#34)

The legacy TypeScript control plane was first isolated read-only during transition and subsequently physically retired from the active tree per [`ADR-070`](ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) (with full history retained in Git commits), replaced entirely by pure-Rust 2024, `#![forbid(unsafe_code)]` `crates/gift-ops` (depending only on `blake3`, `serde`, `serde_json`, `thiserror`) for Day-2 operations:

1. **Atomic Filesystem Publishing (`atomic_publish.rs`, #32)**: Executes "same-filesystem unique temp file -> `File::sync_all()` -> atomic `fs::rename` -> parent directory `fsync`", blocks absolute paths and `..` traversal, and emits a `BTreeMap`-ordered `PUBLISH_MANIFEST.json` signed with a constant-time-verified BLAKE3 keyed-MAC.
2. **Git Worktree Isolated Settlement (`worktree_settle.rs`, #33)**: Executes mutations on an isolated branch via RAII-managed `IsolatedWorktree`, enforcing fail-closed dirty-state rejection, policy prefix allow/deny lists, binary diff BLAKE3 digest verification, and concurrent baseline drift detection (`BaseRefDrifted`).
3. **Native Control-Plane Probes & 5-Phase Graceful Drain (`control_plane_rt.rs`, #34)**: Natively serves `/livez`, `/readyz`, Prometheus 0.0.4 `/metrics`, and OTLP/JSON `SpanRecorder`; `ShutdownCoordinator` executes strict 5-phase `SIGTERM` draining (`IngressFence (1)` -> `InFlightDrain (2)` -> `CheckpointLeaseRelease (3)` -> `OutboxSettle (4)` -> `ObserveFlush (5)`), exiting `0` on clean drain and `124` on grace-period timeout.
4. **GDPR-Safe PITR & Anti-Resurrection Gate (`pitr_gdpr.rs`, #34)**: Point-in-time recovery (PITR) mandates Merkle shred-ledger integrity verification, ordered replay of all `shred_tombstones`, and a post-restore anti-resurrection audit; any surviving shredded subject immediately triggers `GdprResurrectionDetected` and aborts publication.

## 8. Consequences & Verification

### 8.1 Positive Outcomes

- **Single Language & Single-Spine**: The compiler frontend, formal proofs, Wall-2 audit, Wasm client validation, and Day-2 control plane unify under zero-`unsafe` Rust 2024 (11 active crates) + Lean `4.36.0`, completely removing Node/TS runtime dependencies and dual-track syntax drift.
- **Provable Safety & Determinism**: Zone C Zero Contamination and Perceus in-place reuse are machine-checked in Lean 4; 1,000-seed Deterministic Simulation Testing (DST), 22-domain cryptographic domain separation, and the standalone 2-dependency `{syn, sha2}` pure-SHA-256 Wall-2 verifier establish defense in depth.
- **Smooth Evolution to the v1.0 Minimal Orthogonal Surface**: The underlying mechanisms and boundary contracts locked here carry seamlessly into the unified surface syntax, canonical `Outcome4<T, E>` lattice, and 16-cell proof closure of [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) and [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md).

### 8.2 Mandatory Domain Acceptance Gates (Consolidated in `crates/gift-cli/tests/integration/`)

- **Gate 1 (Self-Hosting & Wall-2)**: End-to-end compilation of 3 self-hosting Crucible `.gift` programs (`tests/conformance/crucible/`) + Wall-2 Verifier issuance and tamper rejection;
- **Gate 2 (Deterministic Simulation)**: 1,000-seed Deterministic Simulation Testing (DST) with zero cross-schedule divergence;
- **Gate 3 (Security & Firewall)**: Mode 3 Information-Flow Control (IFC) taint + Zone C panic-firewall zero-contamination stress tests;
- **Gate 4 (Zero-Heap & Stack Budgets)**: `DetIndexMap`/`SliceRef`/Perceus zero-heap verification and `no_std` target-derived stack bounds (`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`);
- **Gate 5 (Wasm Client)**: `SPEC-M6` Wasm `< 16 KiB` size budget and `StaleView<E>` 4-state idempotency verification;
- **Gate 6 (Ops & PITR)**: `gift-ops` atomic publish + GDPR PITR `shred_tombstones` anti-resurrection verification;
- **Gate 7 (Migration & SSOT)**: `giftc migrate` + `docs-sync --verify-ssot` and `scripts/check_ssot.py` 100% coverage and zero-dead-link gate;
- **Gate 8 (Bitemporal & Zero-`@` Schema Lens)**: Bitemporal Chisholm + zero-`@` schema lens metadata lossless N-1/N+1 round-trip verification.

This decision takes effect on 2026-11-26 as the authoritative architectural contract for Gift v2.7 full 45-item convergence and the Zone C firewall boundary, succeeded for the unified v1.0 surface and `Outcome4<T, E>` closure by [`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) and [`ADR-074`](ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md).

## MECE Reconciliation Note (`ZoneC-Safe` vs. `ZoneC-UnsafeFFI`)

While this historical record established the logical Zone C firewall boundary and early dependency baseline, the normative MECE architecture refines logical Zone C into two orthogonal physical sub-zones under [`../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) and [`../../spec/rust2024_zone_abc_matrix.json`](../../spec/rust2024_zone_abc_matrix.json):

- **`ZoneC-Safe` (`host_runtime`)**: Enforces `#![forbid(unsafe_code)]`, hosts safe external adapters and `InProcessUnwindFirewall` (`panic = "unwind"` with `catch_unwind` containment), and seals all outputs in `Untrusted<T>` (`GATE-Z1`/`GATE-Z2`).
- **`ZoneC-UnsafeFFI` (`host_ffi_quarantine`, optional)**: Isolates `extern "C"`, inline assembly, `PtrInt`, and hardware/driver FFI under `#![deny(unsafe_code)]`, `#![forbid(unsafe_op_in_unsafe_fn)]`, mandatory `// SAFETY:` proofs, and `OutOfProcessSandbox` / Wasm-Det / MPK containment.

Additionally, the isolated Wall 2 TCB (`crates/gift-tcb-core`, `tcb/*`, `bin/gift-verifier`) now enforces literally zero external dependencies (replacing the historical `{syn, sha2}` note above), as governed by [`../../TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md).

## MECE & Normative Cross-References

- **MECE Concept Boundary Constitution**: [`../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- **Rust 2024 Zone A/B/C Matrix & Partition**: [`../../spec/rust2024_zone_abc_matrix.json`](../../spec/rust2024_zone_abc_matrix.json) · [`../reference/RUST_2024_ZONE_PARTITION.md`](../reference/RUST_2024_ZONE_PARTITION.md)
- **Current Core Constitution & Trust Boundary**: [`../../spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [`../../TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md)
